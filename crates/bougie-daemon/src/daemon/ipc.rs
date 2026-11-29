//! Line-delimited JSON IPC for `bougied`.
//!
//! Wire format mirrors the existing `bougie server` control socket
//! (`src/commands/server/control.rs`) so the two daemons feel
//! consistent to operators:
//!
//! Request:  `{"v": 1, "method": "<name>", "args": {...}}\n`
//!
//! Response: zero or more `progress` / `download` frames followed by
//! exactly one `result` frame; all `\n`-terminated.
//!
//! ```jsonc
//! {"schema_version": 1, "type": "progress", "stream": "stderr", "data": "…"}
//! {"schema_version": 1, "type": "download", "pos": 12345, "total": 67890, "label": "opensearch-2.19.5"}
//! {"schema_version": 1, "type": "result",   "ok": true,  "result": {...}}
//! {"schema_version": 1, "type": "result",   "ok": false, "error": {"code": "...", "message": "..."}}
//! ```
//!
//! Schema version is `1` for v1 of the supervisor (SERVICES.md §7).
//! New methods may be added without bumping it; removed or
//! semantically-changed methods MUST bump it.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::watch;

use super::state::DaemonState;

#[cfg(unix)]
mod service;

/// Write side of an accepted IPC connection. Boxed so every frame
/// writer takes one concrete type whatever the transport is: a Unix
/// domain socket today, a named pipe on Windows.
pub(crate) type IpcWriter = Box<dyn AsyncWrite + Unpin + Send>;

/// Schema version stamped on every response frame. Bumped on
/// breaking changes to existing method shapes. v2: `service.up` requests
/// carry a per-service `version`, and the `status` response reports a
/// `version` per service instance (two versions of one service coexist).
pub const SCHEMA_VERSION: u32 = 2;

/// What `daemon.version` reports as the daemon's running version.
/// Honors `BOUGIE_VERSION_OVERRIDE` so the integration test suite
/// can stage a CLI-vs-daemon mismatch without rebuilding the binary;
/// production users would never set this.
fn daemon_version_string() -> String {
    std::env::var("BOUGIE_VERSION_OVERRIDE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// Max bytes a single request line may contain. Generous because
/// future `service.up` calls carry project paths and service lists.
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// How long a client may take to send its request line after connecting.
const REQUEST_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

// -------------------- Request side --------------------

/// Raw wire envelope: `{"v": 1, "method": "...", "args": {...}}`.
/// Method-specific args are pulled out of `args` after the method
/// string dispatches to a variant.
#[derive(Debug, Deserialize)]
pub struct RequestEnvelope {
    #[serde(rename = "v")]
    pub version: u32,
    pub method: String,
    #[serde(default)]
    pub args: Value,
}

/// Method-specific deserialized request. `Status` / `DaemonVersion` /
/// `DaemonShutdown` / `Catalog` carry no args; the others pull
/// their fields out of the envelope's `args` object.
#[derive(Debug)]
pub enum Request {
    Status,
    DaemonVersion,
    DaemonShutdown,
    ServiceUp(ServiceUpArgs),
    ServiceDown(ServiceDownArgs),
    /// Stop + start the named services without touching the tenant
    /// ledger. SERVICES.md §7.2.
    ServiceRestart(ServiceRestartArgs),
    /// Used by `bougie run` to pick up tenant-derived env vars to
    /// inject into the child PHP process. Idempotent + side-effect-free.
    ServiceEnv(ServiceEnvArgs),
    /// Tail (and optionally follow) a service's log.
    ServiceLogs(ServiceLogsArgs),
    /// Carry a project's service data from one instance version to
    /// another (`bougie service upgrade`). See `crate::daemon::migrate`
    /// (Unix-only).
    ServiceMigrate(ServiceMigrateArgs),
    /// Read-only: returns the in-binary catalog as JSON. Mirrors what
    /// `bougie service catalog` shows locally; exposed via IPC for
    /// external tooling.
    Catalog,
}

#[derive(Debug, Deserialize)]
pub struct ServiceUpArgs {
    pub project: std::path::PathBuf,
    pub services: Vec<ServiceRequest>,
}

#[derive(Debug, Deserialize)]
pub struct ServiceMigrateArgs {
    pub project: std::path::PathBuf,
    pub service: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub struct ServiceDownArgs {
    pub project: std::path::PathBuf,
    pub services: Vec<String>,
    #[serde(default)]
    pub purge: bool,
}

#[derive(Debug, Deserialize)]
pub struct ServiceRestartArgs {
    pub project: std::path::PathBuf,
    /// Same shape as `service.down`: a list of catalog names. Empty
    /// means "every declared service" — but the CLI resolves that
    /// against the project's config before the IPC call, so an empty
    /// vec on the daemon side is a no-op.
    pub services: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ServiceEnvArgs {
    pub project: std::path::PathBuf,
}

#[derive(Debug, Deserialize)]
pub struct ServiceLogsArgs {
    /// Single-service form (`bougie service logs <name>`). Mutually
    /// exclusive with `services`; if both are present `services` wins.
    #[serde(default)]
    pub service: Option<String>,
    /// Multi-service form (`bougie up`'s combined stream). When more
    /// than one name is present, each emitted line is prefixed with the
    /// service name so the streams stay distinguishable.
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default = "default_lines")]
    pub lines: usize,
    #[serde(default)]
    pub follow: bool,
    /// Colorize the per-service prefix in the multi-service stream with
    /// ANSI codes. The CLI sets this only when its own stdout is a TTY —
    /// the daemon can't tell, and we don't want escapes in a redirected
    /// or piped `bougie up`. No effect on the single-service form.
    #[serde(default)]
    pub color: bool,
    /// Restrict the stream to log lines containing this substring (the
    /// `<name>.bougie.run` vhost). Set by `bougie server` / `bougie
    /// server logs` to scope the shared dev-server log to one project.
    /// Honoured only by the single-service form; ignored for the
    /// multi-service combined stream.
    #[serde(default)]
    pub host: Option<String>,
}

impl ServiceLogsArgs {
    /// Normalise the single/multi forms into one ordered list. Prefers
    /// the explicit `services` array; otherwise the lone `service`.
    // Only the Unix log streamer calls this outside tests.
    #[cfg_attr(not(unix), allow(dead_code))]
    fn service_names(&self) -> Vec<String> {
        if self.services.is_empty() {
            self.service.clone().into_iter().collect()
        } else {
            self.services.clone()
        }
    }
}

fn default_lines() -> usize {
    50
}

#[derive(Debug, Deserialize)]
pub struct ServiceRequest {
    pub name: String,
    /// Concrete version the CLI resolved for this service from the
    /// project's `[services]` pin (never a range — the CLI resolves it via
    /// `resolve_service_version` before the call). With the catalog still
    /// single-version this is always the catalog default, but it travels
    /// on the wire so the daemon keys the instance by `(name, version)`.
    pub version: String,
    pub tenant: String,
    #[serde(default)]
    pub manifest_sha256: Option<String>,
    #[serde(default)]
    pub blob_sha256: Option<String>,
}

// -------------------- Response side --------------------

/// `progress` frame — streamed before the terminal `result`.
///
/// `stream` is `"stdout"` or `"stderr"` so the CLI can route the
/// bytes to the matching fd on its side.
#[derive(Debug, Serialize)]
pub struct ProgressFrame<'a> {
    pub schema_version: u32,
    #[serde(rename = "type")]
    pub typ: &'static str,
    pub stream: &'a str,
    pub data: &'a str,
}

impl<'a> ProgressFrame<'a> {
    pub fn new(stream: &'a str, data: &'a str) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            typ: "progress",
            stream,
            data,
        }
    }
}

/// `download` frame — streamed during `service.up` to surface tarball
/// fetch progress to the CLI. Carries the *aggregate* state of the
/// shared [`bougie_fetch::DownloadBar`] (planned total, bytes so far,
/// label of the artifact currently in flight) rather than per-byte
/// deltas, so the wire bandwidth is bounded by the daemon's emit
/// cadence (~50ms) regardless of how fast the underlying transfer is.
///
/// The CLI's mirror of this frame drives a local
/// `bougie_fetch::DownloadBar` so the user sees the exact same widget
/// they'd see from an in-process fetch (extension install, baseline
/// PHP fetch). Old CLIs that don't know this frame type fall over at
/// the version-skew check and trigger a daemon restart before they
/// ever see one.
#[derive(Debug, Serialize)]
pub struct DownloadFrame<'a> {
    pub schema_version: u32,
    #[serde(rename = "type")]
    pub typ: &'static str,
    pub pos: u64,
    pub total: u64,
    pub label: &'a str,
    /// `true` once the artifact in `label` has finished downloading and
    /// is being extracted. Lets the CLI's mirrored bar flip its prefix
    /// to `extracting` the same way an in-process bar does, instead of
    /// freezing at `N/N bytes` through the silent decompress. Defaults
    /// to `false` on the CLI side, so an older daemon that omits it
    /// degrades to the previous (download-only) labelling.
    pub extracting: bool,
}

impl<'a> DownloadFrame<'a> {
    pub fn new(pos: u64, total: u64, label: &'a str, extracting: bool) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            typ: "download",
            pos,
            total,
            label,
            extracting,
        }
    }
}

/// Terminal `result` frame — exactly one per request.
#[derive(Debug, Serialize)]
pub struct ResultFrame {
    pub schema_version: u32,
    #[serde(rename = "type")]
    pub typ: &'static str,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

impl ResultFrame {
    pub fn ok(result: Value) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            typ: "result",
            ok: true,
            result: Some(result),
            error: None,
        }
    }
    pub fn err(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            typ: "result",
            ok: false,
            result: None,
            error: Some(ErrorBody {
                code: code.into(),
                message: message.into(),
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

// -------------------- Connection handling --------------------

/// Read one request line, dispatch it, write the response frames,
/// flush, return. Errors here are connection-local: log and close.
///
/// Generic over the transport so the Unix-socket and named-pipe accept
/// loops share it; the write side is boxed into an [`IpcWriter`] so the
/// frame writers stay monomorphic.
pub async fn handle_connection<S>(stream: S, state: Arc<DaemonState>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (read_half, write_half) = tokio::io::split(stream);
    let mut write_half: IpcWriter = Box::new(write_half);
    let mut reader = BufReader::new(read_half).take(MAX_REQUEST_BYTES);
    let mut line = String::new();

    // Every client writes its one request line straight after connecting,
    // so a connection that stays silent is a stray (or hostile) opener.
    // Dropping it keeps it from holding a pipe instance or task forever.
    let read = match tokio::time::timeout(REQUEST_READ_TIMEOUT, reader.read_line(&mut line)).await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "bougied: reading request line");
            return;
        }
        Err(_) => {
            tracing::warn!("bougied: no request within {REQUEST_READ_TIMEOUT:?}; closing");
            return;
        }
    };
    if read == 0 {
        // Client closed before sending.
        return;
    }

    match parse_request(line.trim()) {
        // Streaming methods write their own progress frames + a
        // terminal frame (or, for `service.logs --follow`, no terminal
        // at all — the client closing the socket is the exit signal).
        #[cfg(unix)]
        Ok(Request::ServiceLogs(args)) => {
            service::dispatch_logs(&mut write_half, &state, args).await;
        }
        #[cfg(unix)]
        Ok(Request::ServiceUp(args)) => {
            service::dispatch_up_streaming(&mut write_half, &state, args).await;
        }
        // Streaming: a `stopping`/`starting` progress pair per service as
        // it cycles, then the terminal `result`.
        #[cfg(unix)]
        Ok(Request::ServiceRestart(args)) => {
            service::dispatch_restart_streaming(&mut write_half, &state, args.services).await;
        }
        // Streaming drain: a `progress` frame per service as it stops,
        // then the terminal `result`, then the daemon tears itself down.
        #[cfg(unix)]
        Ok(Request::DaemonShutdown) => {
            service::dispatch_shutdown_streaming(&mut write_half, &state).await;
        }
        // No supervisor on Windows yet, so there is nothing to drain: ack
        // with the same result shape and bring the daemon down.
        #[cfg(not(unix))]
        Ok(Request::DaemonShutdown) => {
            let frame = ResultFrame::ok(serde_json::json!({"ok": true, "stopped": []}));
            write_terminal(&mut write_half, &frame).await;
            let _ = state.shutdown_tx.send(true);
        }
        Ok(req) => {
            let frame = dispatch(req, &state).await;
            write_terminal(&mut write_half, &frame).await;
        }
        Err(e) => {
            let frame = ResultFrame::err("bad_request", e);
            write_terminal(&mut write_half, &frame).await;
        }
    }
}

async fn write_terminal(write_half: &mut IpcWriter, frame: &ResultFrame) {
    let bytes = match serde_json::to_vec(frame) {
        Ok(b) => b,
        Err(e) => {
            tracing::error!(error = %e, "bougied: serializing response");
            return;
        }
    };
    if let Err(e) = write_half.write_all(&bytes).await {
        tracing::warn!(error = %e, "bougied: writing response");
        return;
    }
    if let Err(e) = write_half.write_all(b"\n").await {
        tracing::warn!(error = %e, "bougied: writing response terminator");
        return;
    }
    let _ = write_half.flush().await;
}

fn parse_request(line: &str) -> Result<Request, String> {
    let env: RequestEnvelope =
        serde_json::from_str(line).map_err(|e| format!("malformed request envelope: {e}"))?;
    // Accept both v1 and v2. v2 added the per-service `version` on
    // `service.up`; the two control probes (`daemon.version`,
    // `daemon.shutdown`) still speak v1 so a *newer* CLI can query and
    // shut down an *older* v1-only daemon during a version upgrade — the
    // response version handshake restarts it before any v2-shaped call.
    if env.version != 1 && env.version != 2 {
        return Err(format!(
            "unsupported wire-protocol version `v={}` (expected 1 or 2)",
            env.version
        ));
    }
    match env.method.as_str() {
        "status" => Ok(Request::Status),
        "daemon.version" => Ok(Request::DaemonVersion),
        "daemon.shutdown" => Ok(Request::DaemonShutdown),
        "service.up" => serde_json::from_value::<ServiceUpArgs>(env.args)
            .map(Request::ServiceUp)
            .map_err(|e| format!("service.up args: {e}")),
        "service.down" => serde_json::from_value::<ServiceDownArgs>(env.args)
            .map(Request::ServiceDown)
            .map_err(|e| format!("service.down args: {e}")),
        "service.restart" => serde_json::from_value::<ServiceRestartArgs>(env.args)
            .map(Request::ServiceRestart)
            .map_err(|e| format!("service.restart args: {e}")),
        "service.migrate" => serde_json::from_value::<ServiceMigrateArgs>(env.args)
            .map(Request::ServiceMigrate)
            .map_err(|e| format!("service.migrate args: {e}")),
        "catalog" => Ok(Request::Catalog),
        "service.env" => serde_json::from_value::<ServiceEnvArgs>(env.args)
            .map(Request::ServiceEnv)
            .map_err(|e| format!("service.env args: {e}")),
        "service.logs" => serde_json::from_value::<ServiceLogsArgs>(env.args)
            .map(Request::ServiceLogs)
            .map_err(|e| format!("service.logs args: {e}")),
        other => Err(format!("unknown method `{other}`")),
    }
}

// `state` is only read by the Unix arms (the supervisor and tenant
// ledger); the Windows arms answer from static data.
#[cfg_attr(not(unix), allow(unused_variables, clippy::unused_async))]
async fn dispatch(req: Request, state: &Arc<DaemonState>) -> ResultFrame {
    match req {
        #[cfg(unix)]
        Request::Status => {
            let snap = state.supervisor.lock().await.snapshot();
            ResultFrame::ok(
                serde_json::to_value(serde_json::json!({"services": snap})).unwrap_or(Value::Null),
            )
        }
        // Same shape as the Unix answer, with no supervised services.
        #[cfg(not(unix))]
        Request::Status => ResultFrame::ok(serde_json::json!({"services": []})),
        Request::DaemonVersion => ResultFrame::ok(serde_json::json!({
            "version": daemon_version_string(),
            "build_hash": option_env!("BOUGIE_BUILD_HASH").unwrap_or(""),
        })),
        Request::DaemonShutdown => unreachable!("handled in handle_connection"),
        #[cfg(unix)]
        Request::ServiceUp(args) => {
            service::dispatch_up(state, args.project, args.services, None).await
        }
        #[cfg(unix)]
        Request::ServiceDown(args) => {
            service::dispatch_down(state, args.project, args.services, args.purge).await
        }
        #[cfg(unix)]
        Request::ServiceRestart(_) | Request::ServiceLogs(_) => {
            unreachable!("handled in handle_connection")
        }
        #[cfg(unix)]
        Request::ServiceEnv(args) => service::dispatch_env(state, args.project).await,
        #[cfg(unix)]
        Request::ServiceMigrate(args) => service::dispatch_migrate(state, args).await,
        #[cfg(not(unix))]
        Request::ServiceUp(_)
        | Request::ServiceDown(_)
        | Request::ServiceRestart(_)
        | Request::ServiceEnv(_)
        | Request::ServiceMigrate(_)
        | Request::ServiceLogs(_) => service_unsupported(),
        Request::Catalog => dispatch_catalog(),
    }
}

/// Error answer for a `service.*` method on a platform where the
/// supervisor isn't ported yet. A stable code so the CLI (and tests)
/// can tell it apart from a real service failure.
#[cfg(not(unix))]
fn service_unsupported() -> ResultFrame {
    ResultFrame::err(
        "service_unsupported_on_windows",
        "service supervision is not supported on Windows yet; \
         `service.*` methods are Unix-only for now",
    )
}

/// Render the in-binary catalog as a JSON value.
///
/// The CLI's `bougie service catalog` reads `catalog::CATALOG`
/// directly (it's a `const`) — auto-spawning bougied just to print
/// a static list would be terrible UX. This method exists for
/// external tooling consumers and SERVICES.md §7.2 spec compliance.
fn dispatch_catalog() -> ResultFrame {
    let entries = super::catalog::CATALOG;
    match serde_json::to_value(entries) {
        Ok(v) => ResultFrame::ok(serde_json::json!({"catalog": v})),
        Err(e) => ResultFrame::err("serialize", format!("catalog: {e}")),
    }
}

// Watch channel type re-exported for `DaemonState`.
pub(super) type ShutdownTx = watch::Sender<bool>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_request() {
        let r = parse_request(r#"{"v": 1, "method": "status"}"#).unwrap();
        assert!(matches!(r, Request::Status));
    }

    #[test]
    fn parses_daemon_version_request() {
        let r = parse_request(r#"{"v": 1, "method": "daemon.version"}"#).unwrap();
        assert!(matches!(r, Request::DaemonVersion));
    }

    #[test]
    fn parses_daemon_shutdown_request() {
        let r = parse_request(r#"{"v": 1, "method": "daemon.shutdown"}"#).unwrap();
        assert!(matches!(r, Request::DaemonShutdown));
    }

    #[test]
    fn accepts_both_supported_wire_versions() {
        // v1 (legacy control probes) and v2 (per-service `version`) both
        // parse; v2 is the current CLI default.
        assert!(parse_request(r#"{"v": 1, "method": "status"}"#).is_ok());
        assert!(parse_request(r#"{"v": 2, "method": "status"}"#).is_ok());
    }

    #[test]
    fn rejects_unknown_wire_version() {
        let err = parse_request(r#"{"v": 3, "method": "status"}"#).unwrap_err();
        assert!(err.contains("v=3"), "{err}");
    }

    #[test]
    fn rejects_unknown_method() {
        let err = parse_request(r#"{"v": 1, "method": "bogus"}"#).unwrap_err();
        assert!(err.contains("unknown method"), "{err}");
    }

    #[test]
    fn parses_service_up_request() {
        let r = parse_request(
            r#"{"v": 2, "method": "service.up", "args": {"project": "/p", "services": [{"name": "redis", "version": "8.6.3", "tenant": "acme"}]}}"#,
        )
        .unwrap();
        let Request::ServiceUp(args) = r else {
            panic!("expected ServiceUp");
        };
        assert_eq!(args.project, std::path::Path::new("/p"));
        assert_eq!(args.services.len(), 1);
        assert_eq!(args.services[0].name, "redis");
        assert_eq!(args.services[0].version, "8.6.3");
        assert_eq!(args.services[0].tenant, "acme");
    }

    #[test]
    fn parses_service_restart_request() {
        let r = parse_request(
            r#"{"v": 1, "method": "service.restart", "args": {"project": "/p", "services": ["redis", "mariadb"]}}"#,
        )
        .unwrap();
        let Request::ServiceRestart(args) = r else {
            panic!("expected ServiceRestart");
        };
        assert_eq!(args.project, std::path::Path::new("/p"));
        assert_eq!(
            args.services,
            vec!["redis".to_string(), "mariadb".to_string()]
        );
    }

    #[test]
    fn parses_catalog_request() {
        let r = parse_request(r#"{"v": 1, "method": "catalog"}"#).unwrap();
        assert!(matches!(r, Request::Catalog));
    }

    #[test]
    fn dispatch_catalog_returns_known_service_names() {
        let frame = dispatch_catalog();
        assert!(frame.ok);
        let val = frame.result.unwrap();
        let entries = val["catalog"].as_array().expect("catalog array");
        let names: Vec<&str> = entries.iter().filter_map(|e| e["name"].as_str()).collect();
        assert!(names.contains(&"redis"), "{names:?}");
        assert!(names.contains(&"mariadb"), "{names:?}");
        assert!(names.contains(&"rabbitmq"), "{names:?}");
    }

    #[test]
    fn parses_service_down_request_with_purge() {
        let r = parse_request(
            r#"{"v": 1, "method": "service.down", "args": {"project": "/p", "services": ["redis"], "purge": true}}"#,
        )
        .unwrap();
        let Request::ServiceDown(args) = r else {
            panic!("expected ServiceDown");
        };
        assert!(args.purge);
    }

    #[test]
    fn ok_frame_serializes_without_error_field() {
        let f = ResultFrame::ok(serde_json::json!({"a": 1}));
        let s = serde_json::to_string(&f).unwrap();
        assert!(s.contains(r#""schema_version":2"#));
        assert!(s.contains(r#""type":"result""#));
        assert!(s.contains(r#""ok":true"#));
        assert!(s.contains(r#""result":{"a":1}"#));
        assert!(!s.contains(r#""error":"#), "{s}");
    }

    #[test]
    fn err_frame_serializes_without_result_field() {
        let f = ResultFrame::err("redis_db_exhausted", "all 16 redis DB numbers in use");
        let s = serde_json::to_string(&f).unwrap();
        assert!(s.contains(r#""ok":false"#));
        assert!(s.contains(r#""code":"redis_db_exhausted""#));
        // Check for the FIELD "result", not the literal `"result"`
        // which also appears as the value of `"type"`.
        assert!(!s.contains(r#""result":"#), "{s}");
    }

    #[test]
    fn progress_frame_serializes() {
        let f = ProgressFrame::new("stderr", "downloading redis\n");
        let s = serde_json::to_string(&f).unwrap();
        assert!(s.contains(r#""type":"progress""#));
        assert!(s.contains(r#""stream":"stderr""#));
        assert!(s.contains("downloading redis"));
    }

    #[test]
    fn download_frame_carries_extracting_phase() {
        // The extracting flag rides on every download frame so the CLI's
        // mirrored bar can flip its prefix; assert both phases serialize.
        let dl = DownloadFrame::new(40, 100, "opensearch-2.19.5", false);
        let s = serde_json::to_string(&dl).unwrap();
        assert!(s.contains(r#""type":"download""#));
        assert!(s.contains(r#""extracting":false"#));

        let ex = DownloadFrame::new(100, 100, "jdk-21.0.11_10", true);
        let s = serde_json::to_string(&ex).unwrap();
        assert!(s.contains(r#""extracting":true"#));
    }

    #[test]
    fn service_logs_accepts_single_service_form() {
        let r = parse_request(
            r#"{"v": 1, "method": "service.logs", "args": {"service": "redis", "follow": true}}"#,
        )
        .unwrap();
        let Request::ServiceLogs(args) = r else {
            panic!("expected ServiceLogs");
        };
        assert_eq!(args.service_names(), vec!["redis".to_string()]);
        assert!(args.follow);
        // `lines` falls back to the default when omitted.
        assert_eq!(args.lines, default_lines());
    }

    #[test]
    fn service_logs_accepts_multi_service_form() {
        let r = parse_request(
            r#"{"v": 1, "method": "service.logs", "args": {"services": ["redis", "mariadb"], "lines": 10}}"#,
        )
        .unwrap();
        let Request::ServiceLogs(args) = r else {
            panic!("expected ServiceLogs");
        };
        assert_eq!(
            args.service_names(),
            vec!["redis".to_string(), "mariadb".to_string()]
        );
        assert_eq!(args.lines, 10);
    }

    #[test]
    fn service_logs_prefers_services_array_over_lone_service() {
        // Defensive: if a caller sends both, the explicit array wins.
        let args = ServiceLogsArgs {
            service: Some("redis".into()),
            services: vec!["mariadb".into()],
            lines: 50,
            follow: false,
            color: false,
            host: None,
        };
        assert_eq!(args.service_names(), vec!["mariadb".to_string()]);
    }
}
