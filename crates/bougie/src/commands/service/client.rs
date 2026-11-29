//! Synchronous IPC client for `bougied`.
//!
//! The rest of bougie's CLI is sync; using a blocking `UnixStream`
//! against the daemon's tokio listener works fine. Tokio reads each
//! `\n`-terminated frame as the client writes it, and the client reads
//! frames the same way.
//!
//! On `ConnectionRefused` or missing-socket, the client auto-spawns
//! the daemon by exec'ing `current_exe()` with `argv[0] = "bougied"`
//! (the shim role wired in `src/shim.rs`). Auto-spawn is silent on the
//! happy path; the CLI emits a single "(starting bougied …)" line on
//! stderr so users understand the pause.
//!
//! On Windows the daemon listens on a named pipe
//! (`Paths::bougied_pipe_name`) and the client opens it as a plain file:
//! a byte-mode pipe reads and writes like any other handle, which keeps
//! this client synchronous on both platforms. Three things differ:
//!
//! - Opening fails with `ERROR_PIPE_BUSY` while every pipe instance is
//!   taken (the daemon creates the next one right after accepting), so
//!   [`transport::connect`] retries busy for a short while. "Busy" means
//!   the daemon is up; only "not found" means it isn't.
//! - A pipe handle has no read/write timeouts, so the few calls that
//!   must not hang on a wedged daemon run through [`bounded`], which
//!   gives up after the deadline.
//! - There is no argv[0] override, so the daemon is started as
//!   `bougie __bougied` (see `shim::BOUGIED_ARG`).

use bougie_paths::Paths;
use eyre::{Result, WrapErr, eyre};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use transport::Stream;

/// Platform transport to bougied: a Unix domain socket, or a named
/// pipe opened as a file on Windows. Both modules expose the same
/// functions.
#[cfg(unix)]
mod transport {
    use bougie_paths::Paths;
    use std::io;
    use std::time::Duration;

    pub(super) type Stream = std::os::unix::net::UnixStream;

    /// Where bougied listens, for messages and `service daemon status`.
    pub(super) fn endpoint(paths: &Paths) -> String {
        paths.bougied_sock().display().to_string()
    }

    /// One connection attempt.
    pub(super) fn connect(paths: &Paths) -> io::Result<Stream> {
        Stream::connect(paths.bougied_sock())
    }

    /// Is a daemon listening? The socket file exists.
    pub(super) fn daemon_present(paths: &Paths) -> bool {
        paths.bougied_sock().exists()
    }

    /// Has the daemon gone away? Nothing accepts on the socket any more.
    pub(super) fn daemon_gone(paths: &Paths) -> bool {
        Stream::connect(paths.bougied_sock()).is_err()
    }

    /// Read/write timeouts for a probe connection.
    pub(super) fn set_timeouts(stream: &Stream, d: Duration) -> io::Result<()> {
        stream.set_read_timeout(Some(d))?;
        stream.set_write_timeout(Some(d))
    }
}

#[cfg(windows)]
mod transport {
    use bougie_paths::Paths;
    use std::io;
    use std::time::{Duration, Instant};

    pub(super) type Stream = std::fs::File;

    /// `ERROR_PIPE_BUSY`: the pipe exists but every instance is taken.
    const ERROR_PIPE_BUSY: i32 = 231;

    /// How long to keep retrying a busy pipe. The daemon creates the next
    /// instance right after accepting, so busy clears within
    /// milliseconds unless it's wedged.
    const BUSY_RETRY_FOR: Duration = Duration::from_secs(2);

    fn is_busy(e: &io::Error) -> bool {
        e.raw_os_error() == Some(ERROR_PIPE_BUSY)
    }

    fn open(paths: &Paths) -> io::Result<Stream> {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(paths.bougied_pipe_name())
    }

    /// Where bougied listens, for messages and `service daemon status`.
    pub(super) fn endpoint(paths: &Paths) -> String {
        paths.bougied_pipe_name()
    }

    /// Open the daemon's pipe, retrying while it's busy. "Not found"
    /// (no daemon) comes back as `ErrorKind::NotFound`, like a missing
    /// socket file on Unix, so callers treat both the same way.
    pub(super) fn connect(paths: &Paths) -> io::Result<Stream> {
        let deadline = Instant::now() + BUSY_RETRY_FOR;
        loop {
            match open(paths) {
                Err(e) if is_busy(&e) && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                other => return other,
            }
        }
    }

    /// Is a daemon listening? There is no file to look at, so this opens
    /// the pipe: busy counts as present, only "not found" as absent. The
    /// daemon sees the probe as a connection that closes without a
    /// request.
    pub(super) fn daemon_present(paths: &Paths) -> bool {
        match open(paths) {
            Ok(_) => true,
            Err(e) => is_busy(&e),
        }
    }

    /// Has the daemon gone away? Only "not found" counts: a busy or
    /// otherwise failing pipe still has a listener, and treating it as
    /// gone would respawn on top of it.
    pub(super) fn daemon_gone(paths: &Paths) -> bool {
        matches!(open(paths), Err(e) if e.kind() == io::ErrorKind::NotFound)
    }

    /// A pipe handle has no read/write timeouts; [`super::bounded`]
    /// covers them instead.
    #[allow(
        clippy::unnecessary_wraps,
        reason = "same signature as the Unix version"
    )]
    pub(super) fn set_timeouts(_stream: &Stream, _d: Duration) -> io::Result<()> {
        Ok(())
    }
}

/// Run `f`, giving up after `limit`. Unix probe connections already
/// carry socket timeouts, so there this just calls `f`. On Windows a
/// pipe handle can block forever on a wedged daemon, so `f` runs on a
/// helper thread and the caller stops waiting at the deadline (the
/// thread stays blocked; the CLI exits soon after anyway).
#[cfg(unix)]
fn bounded<T>(_limit: Duration, f: impl FnOnce() -> Option<T>) -> Option<T> {
    f()
}

#[cfg(windows)]
fn bounded<T: Send + 'static>(
    limit: Duration,
    f: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).ok().flatten()
}

/// Whether a bougied is listening right now. Never spawns one.
pub fn daemon_present(paths: &Paths) -> bool {
    transport::daemon_present(paths)
}

/// Where bougied listens: the socket path on Unix, the pipe name on
/// Windows.
pub fn endpoint(paths: &Paths) -> String {
    transport::endpoint(paths)
}

/// How long to wait for `bougied` to bind its socket after we spawn it.
const SPAWN_TIMEOUT: Duration = Duration::from_secs(5);
const SPAWN_POLL: Duration = Duration::from_millis(50);

/// How long to wait for a daemon that we asked to shut down to release
/// its socket. The accept loop wakes on the watch channel and drops
/// `DaemonState`, which removes the socket file; in practice this is
/// well under 1s, but services in graceful drain can stretch it.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);

/// Once-per-CLI-invocation memo: we've either confirmed the running
/// daemon matches our version, or we've already shut a mismatched one
/// down. Either way, subsequent calls in the same process can skip
/// the check.
static VERSION_CHECKED: OnceLock<()> = OnceLock::new();

/// CLI's own reported version. Honors `BOUGIE_VERSION_OVERRIDE` so
/// integration tests can simulate an "old daemon, new CLI" mismatch
/// without rebuilding the binary. Production callers don't set it.
fn cli_version() -> String {
    std::env::var("BOUGIE_VERSION_OVERRIDE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// Client-side mirror of the daemon's `ResultFrame`. The daemon's
/// type is `Serialize`-only; this one is `Deserialize`-only.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum ResponseFrame {
    Progress {
        #[serde(default)]
        stream: String,
        #[serde(default)]
        data: String,
    },
    /// Aggregate download progress, emitted by `service.up` while the
    /// daemon is fetching tarballs. Carries the bar's running snapshot
    /// (planned total, bytes downloaded so far, label of the artifact
    /// currently in flight); we mirror it onto a local
    /// [`bougie_fetch::DownloadBar`] so the user sees the same widget
    /// as for in-process fetches.
    Download {
        #[serde(default)]
        pos: u64,
        #[serde(default)]
        total: u64,
        #[serde(default)]
        label: String,
        /// `true` while the current artifact is being extracted (vs
        /// downloaded). `#[serde(default)]` so frames from an older
        /// daemon that predates the field still deserialize (as `false`,
        /// i.e. download-only labelling — the prior behaviour).
        #[serde(default)]
        extracting: bool,
    },
    Result {
        ok: bool,
        #[serde(default)]
        result: Option<Value>,
        #[serde(default)]
        error: Option<ErrorBody>,
    },
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: String,
    message: String,
}

/// Lift a daemon error frame into the typed taxonomy. The protocol's
/// `code` is its own closed vocabulary (`service_start_failed`,
/// `unknown_service`, …) — carrying it typed is what lets telemetry
/// and the exit-code map see daemon failures as `service` instead of
/// an uncategorizable string (the frame crosses the socket as text,
/// so no chain-walk can recover it downstream).
fn daemon_error(e: ErrorBody) -> eyre::Report {
    eyre::Report::new(bougie_errors::BougieError::Service {
        code: e.code,
        detail: e.message,
    })
}

/// Issue a request to `bougied` and return the deserialized payload
/// of the terminal `result` frame. Progress frames are forwarded to
/// the caller's stderr (or stdout, per the frame's `stream` field)
/// before the result is returned.
///
/// Auto-spawns `bougied` if the socket is missing or refusing
/// connections.
pub fn call<R: DeserializeOwned>(paths: &Paths, method: &str, args: Value) -> Result<R> {
    ensure_compatible_daemon(paths, method)?;
    let stream = connect_with_autospawn(paths)?;
    let request = serde_json::json!({"v": 2, "method": method, "args": args});
    issue(stream, &request)
}

/// Streaming variant of `call` for methods like `service.logs` where
/// the daemon emits indefinite progress frames (with no terminal
/// result, in follow mode). Forwards progress frames straight to
/// stdout/stderr and returns when the daemon either sends a terminal
/// frame or closes the connection. Auto-spawns the daemon.
pub fn call_streaming(paths: &Paths, method: &str, args: Value) -> Result<()> {
    ensure_compatible_daemon(paths, method)?;
    let stream = connect_with_autospawn(paths)?;
    let request = serde_json::json!({"v": 2, "method": method, "args": args});
    issue_streaming(stream, &request)
}

/// How long the non-spawning [`try_call`] may take end to end.
const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

/// Non-spawning variant of [`call`] for read-only observers (`bougie
/// diagnose`): connect only if the daemon is already up — never
/// auto-spawn, and never run the version handshake (it can shut a
/// mismatched daemon down, and a diagnostic tool must not mutate the
/// system it is reporting on). `None` when the socket is absent, not
/// accepting, or the round-trip fails; short timeouts keep a wedged
/// daemon from hanging the caller.
pub fn try_call<R: DeserializeOwned + Send + 'static>(
    paths: &Paths,
    method: &str,
    args: Value,
) -> Option<R> {
    let paths = paths.clone();
    let request = serde_json::json!({"v": 1, "method": method, "args": args});
    bounded(PROBE_TIMEOUT, move || {
        let stream = transport::connect(&paths).ok()?;
        transport::set_timeouts(&stream, PROBE_TIMEOUT).ok()?;
        issue(stream, &request).ok()
    })
}

/// Retries on a refusing socket before concluding the daemon is dead.
/// A live daemon whose accept backlog is momentarily full, or that is
/// mid-restart (bound but not yet `accept()`ing), also returns
/// `ConnectionRefused` — retrying avoids unlinking its socket and
/// spawning a duplicate.
#[cfg(unix)]
const REFUSED_RETRIES: u32 = 5;

fn connect_with_autospawn(paths: &Paths) -> Result<Stream> {
    let endpoint = transport::endpoint(paths);
    match transport::connect(paths) {
        Ok(s) => Ok(s),
        // A refusing socket is Unix-only: a named pipe either exists
        // (connected, or busy, which `transport::connect` retries) or is
        // not found.
        #[cfg(unix)]
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            // Don't immediately treat a refusing socket as stale — a
            // live-but-busy daemon refuses transiently. Retry a few
            // times before unlinking and respawning.
            for _ in 0..REFUSED_RETRIES {
                std::thread::sleep(SPAWN_POLL);
                if let Ok(s) = transport::connect(paths) {
                    return Ok(s);
                }
            }
            // Still refusing after retries → stale socket from a daemon
            // that exited abnormally without auto-cleaning. Remove it
            // before respawn.
            let _ = std::fs::remove_file(paths.bougied_sock());
            spawn_daemon()?;
            wait_for_daemon(paths, SPAWN_TIMEOUT)?;
            transport::connect(paths)
                .wrap_err_with(|| format!("connecting to bougied at {endpoint}"))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            // No socket file / pipe at all → the daemon isn't running.
            spawn_daemon()?;
            wait_for_daemon(paths, SPAWN_TIMEOUT)?;
            transport::connect(paths)
                .wrap_err_with(|| format!("connecting to bougied at {endpoint}"))
        }
        Err(e) => Err(eyre!("connecting to bougied at {endpoint}: {e}")),
    }
}

/// Ensure the running daemon's version matches this CLI's. On
/// mismatch, send `daemon.shutdown` and wait for the socket to go
/// away so the next `connect_with_autospawn` brings up a fresh
/// daemon at the new version. Cached for the duration of one CLI
/// invocation — we pay the round-trip at most once.
///
/// `caller_method` skips the check for the two daemon-control
/// methods themselves: `daemon.version` is the probe we'd otherwise
/// loop on, and `daemon.shutdown` shouldn't trigger a restart of
/// the very thing the user just asked to stop.
fn ensure_compatible_daemon(paths: &Paths, caller_method: &str) -> Result<()> {
    if matches!(caller_method, "daemon.version" | "daemon.shutdown") {
        return Ok(());
    }
    if VERSION_CHECKED.get().is_some() {
        return Ok(());
    }
    if !transport::daemon_present(paths) {
        // No daemon. The autospawn path will start one at our
        // current version — by definition compatible.
        VERSION_CHECKED.set(()).ok();
        return Ok(());
    }
    let want = cli_version();
    match probe_daemon_version(paths) {
        Some(daemon_ver) if daemon_ver == want => {
            VERSION_CHECKED.set(()).ok();
            Ok(())
        }
        Some(daemon_ver) => {
            eprintln!("(restarting bougied: running v{daemon_ver}, cli v{want})");
            send_shutdown(paths).wrap_err("asking bougied to shut down for version upgrade")?;
            wait_for_daemon_gone(paths, SHUTDOWN_TIMEOUT)?;
            VERSION_CHECKED.set(()).ok();
            Ok(())
        }
        None => {
            // Couldn't reach the daemon or couldn't parse its reply.
            // Don't second-guess: maybe it's mid-shutdown or mid-spawn.
            // The subsequent autospawn path will sort it out.
            Ok(())
        }
    }
}

/// One-shot daemon.version round-trip used by the upgrade check.
/// Returns `None` if the daemon can't be reached or doesn't reply
/// with a parseable terminal frame — the caller treats that as
/// "skip the check, let autospawn retry."
fn probe_daemon_version(paths: &Paths) -> Option<String> {
    const LIMIT: Duration = Duration::from_secs(2);
    let paths = paths.clone();
    bounded(LIMIT, move || {
        let stream = transport::connect(&paths).ok()?;
        transport::set_timeouts(&stream, LIMIT).ok()?;
        // Deliberately v1: this probe must be understood by an *older*,
        // v1-only daemon so the version handshake can detect the mismatch
        // and restart it. A v2 daemon accepts v1 too (see
        // `ipc::parse_request`).
        let req = serde_json::json!({"v": 1, "method": "daemon.version"});
        let payload = serde_json::to_vec(&req).ok()?;
        {
            let mut w = &stream;
            w.write_all(&payload).ok()?;
            w.write_all(b"\n").ok()?;
            w.flush().ok()?;
        }
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let frame: ResponseFrame = serde_json::from_str(line.trim()).ok()?;
        match frame {
            ResponseFrame::Result {
                ok: true,
                result: Some(v),
                ..
            } => v
                .get("version")
                .and_then(|x| x.as_str())
                .map(std::string::ToString::to_string),
            _ => None,
        }
    })
}

/// Send `daemon.shutdown` and best-effort read the reply. The
/// daemon may close the socket before flushing its terminal frame
/// on its way out — we don't surface that as an error.
fn send_shutdown(paths: &Paths) -> Result<()> {
    const LIMIT: Duration = Duration::from_secs(5);
    let endpoint = transport::endpoint(paths);
    let stream = transport::connect(paths)
        .wrap_err_with(|| format!("connecting to bougied at {endpoint} for shutdown"))?;
    transport::set_timeouts(&stream, LIMIT).wrap_err("setting timeouts on shutdown stream")?;
    // v1 for the same cross-version reason as the version probe: we may be
    // shutting down an older, v1-only daemon during an upgrade.
    let req = serde_json::json!({"v": 1, "method": "daemon.shutdown"});
    let payload = serde_json::to_vec(&req).wrap_err("serializing shutdown")?;
    {
        let mut w = &stream;
        w.write_all(&payload).wrap_err("writing shutdown request")?;
        w.write_all(b"\n").wrap_err("writing shutdown terminator")?;
        w.flush().wrap_err("flushing shutdown request")?;
    }
    // Best-effort, and bounded: the reply doesn't matter, and on
    // Windows the read has no socket timeout of its own.
    bounded(LIMIT, move || {
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line).ok()
    });
    Ok(())
}

/// Block until the daemon has fully exited after acking a shutdown.
///
/// `daemon.shutdown` streams its drain progress and returns a terminal
/// frame once every service is stopped, but the process still has to
/// exit and unlink its socket afterward. `service daemon stop` calls
/// this so it only returns once bougied is genuinely gone, not merely
/// signalled. Bounded by [`SHUTDOWN_TIMEOUT`].
pub fn wait_for_shutdown(paths: &Paths) -> Result<()> {
    wait_for_daemon_gone(paths, SHUTDOWN_TIMEOUT)
}

/// Block until the daemon stops accepting connections. We poll
/// because the daemon's exit (which unlinks the socket, or closes the
/// pipe) races with our shutdown reply.
fn wait_for_daemon_gone(paths: &Paths, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    while !transport::daemon_gone(paths) {
        if Instant::now() >= deadline {
            return Err(eyre!(
                "timed out waiting for bougied to release {} after {:?}",
                transport::endpoint(paths),
                timeout
            ));
        }
        std::thread::sleep(SPAWN_POLL);
    }
    Ok(())
}

fn spawn_daemon() -> Result<()> {
    let exe = std::env::current_exe().wrap_err("locating current bougie binary for auto-spawn")?;
    eprintln!("(starting bougied)");
    // Null stdin/stdout so the daemon doesn't write to the CLI's tty;
    // stderr goes to `state/bougied.log` so the daemon's tracing (the
    // bougied role defaults its filter to info — see `init_tracing`)
    // and panics survive the detach instead of vanishing. We
    // intentionally don't wait on the child: it outlives this CLI.
    let stderr = daemon_log_stdio().unwrap_or_else(std::process::Stdio::null);
    let mut cmd = std::process::Command::new(&exe);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(stderr);
    // arg0("bougied") triggers the shim role in `src/shim.rs`. When the
    // CLI exits, init reparents and reaps the daemon. It `setsid`s
    // itself at startup (see bougie_daemon::daemon::run) so it lands in
    // its own session, detached from this terminal's foreground group —
    // a Ctrl-C here (e.g. detaching from a log stream) then can't take
    // the daemon or its services down with it.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.arg0("bougied");
    }
    // No argv[0] override on Windows: the hidden first argument selects
    // the role instead. CREATE_NO_WINDOW gives the daemon a hidden
    // console (so console children it starts later don't pop windows),
    // and CREATE_NEW_PROCESS_GROUP keeps this terminal's Ctrl-C from
    // reaching it. Not DETACHED_PROCESS: that cancels CREATE_NO_WINDOW.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.arg(crate::shim::BOUGIED_ARG)
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    // The daemon outlives this CLI; it must not hold on to our stdio, or a
    // caller capturing our output (`$(bougie service daemon status)`, a
    // test harness) waits until the daemon exits. Matters on Windows,
    // where a child inherits every inheritable handle we have.
    bougie_platform::process::stop_stdio_inheritance();
    let _child = cmd
        .spawn()
        .wrap_err_with(|| format!("spawning bougied via {}", exe.display()))?;
    Ok(())
}

/// Matches the per-service log cap in `bougie_daemon::daemon::logs`.
const DAEMON_LOG_ROTATE_BYTES: u64 = 10 * 1024 * 1024;

/// Open `state/bougied.log` (append) for the daemon child's stderr,
/// rotating a grown log to `.1` first. Rotation only happens here —
/// the daemon appends for its whole lifetime, so the cap is enforced
/// per daemon generation, not continuously. `None` degrades the spawn
/// to null stderr: losing the log must never block the daemon.
fn daemon_log_stdio() -> Option<std::process::Stdio> {
    let path = Paths::from_env().ok()?.bougied_log();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > DAEMON_LOG_ROTATE_BYTES) {
        let _ = std::fs::rename(&path, path.with_extension("log.1"));
    }
    std::fs::create_dir_all(path.parent()?).ok()?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    Some(file.into())
}

/// Block until a freshly spawned daemon accepts connections. Probes
/// with a real connect: on Unix the socket file appears at `bind()`,
/// before the listener is accepting.
fn wait_for_daemon(paths: &Paths, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if transport::connect(paths).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(eyre!(
                "timed out waiting for bougied to bind {} (after {:?})",
                transport::endpoint(paths),
                timeout
            ));
        }
        std::thread::sleep(SPAWN_POLL);
    }
}

fn issue_streaming(stream: Stream, request: &Value) -> Result<()> {
    {
        let mut writer = &stream;
        let payload = serde_json::to_vec(request).wrap_err("serializing request")?;
        writer.write_all(&payload).wrap_err("writing request")?;
        writer.write_all(b"\n").wrap_err("writing terminator")?;
        writer.flush().wrap_err("flushing request")?;
    }
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .wrap_err("reading streaming response")?;
        if n == 0 {
            return Ok(());
        }
        let frame: ResponseFrame = serde_json::from_str(line.trim())
            .wrap_err_with(|| format!("parsing frame: {}", line.trim()))?;
        match frame {
            ResponseFrame::Progress { stream, data } => {
                if stream.as_str() == "stdout" {
                    let _ = std::io::stdout().write_all(data.as_bytes());
                    let _ = std::io::stdout().flush();
                } else {
                    let _ = std::io::stderr().write_all(data.as_bytes());
                    let _ = std::io::stderr().flush();
                }
            }
            // Streaming methods (today: `service.logs`) don't emit
            // download frames, but tolerate them so the wire schema
            // can grow without coupling unrelated commands.
            ResponseFrame::Download { .. } => {}
            ResponseFrame::Result { ok: true, .. } => return Ok(()),
            ResponseFrame::Result {
                ok: false, error, ..
            } => {
                let e = error.unwrap_or(ErrorBody {
                    code: "unknown".into(),
                    message: "bougied returned an error without a body".into(),
                });
                return Err(daemon_error(e));
            }
        }
    }
}

fn issue<R: DeserializeOwned>(stream: Stream, request: &Value) -> Result<R> {
    // Send: one request line.
    {
        let mut writer = &stream;
        let payload = serde_json::to_vec(request).wrap_err("serializing request")?;
        writer
            .write_all(&payload)
            .wrap_err("writing request to bougied")?;
        writer
            .write_all(b"\n")
            .wrap_err("writing request terminator")?;
        writer.flush().wrap_err("flushing request to bougied")?;
    }

    // Read frames until we hit a terminal `result` frame.
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    // Lazy-init: only construct the bar on first `download` frame so
    // requests that don't trigger a fetch (e.g. `service.up` against
    // tarballs already on disk) draw nothing.
    let mut download_bar: Option<bougie_fetch::DownloadBar> = None;
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .wrap_err("reading response from bougied")?;
        if n == 0 {
            if let Some(bar) = download_bar.take() {
                bar.finish();
            }
            return Err(eyre!(
                "bougied closed connection without sending a result frame"
            ));
        }
        let frame: ResponseFrame = serde_json::from_str(line.trim())
            .wrap_err_with(|| format!("parsing response frame from bougied: {}", line.trim()))?;
        match frame {
            ResponseFrame::Progress { stream, data } => {
                // Forward unchanged. The daemon escapes embedded
                // newlines in `data` so a one-frame-per-line model
                // is preserved on the wire.
                match stream.as_str() {
                    "stdout" => {
                        let _ = std::io::stdout().write_all(data.as_bytes());
                    }
                    _ => {
                        let _ = std::io::stderr().write_all(data.as_bytes());
                    }
                }
            }
            ResponseFrame::Download {
                pos,
                total,
                label,
                extracting,
            } => {
                let bar =
                    download_bar.get_or_insert_with(|| bougie_fetch::DownloadBar::new("service"));
                bar.set_progress(pos, total, &label, extracting);
            }
            ResponseFrame::Result {
                ok: true, result, ..
            } => {
                if let Some(bar) = download_bar.take() {
                    bar.finish();
                }
                let value = result.unwrap_or(Value::Null);
                return serde_json::from_value(value)
                    .wrap_err("deserializing daemon result payload");
            }
            ResponseFrame::Result {
                ok: false, error, ..
            } => {
                if let Some(bar) = download_bar.take() {
                    bar.finish();
                }
                let e = error.unwrap_or(ErrorBody {
                    code: "unknown".into(),
                    message: "bougied returned an error without a body".into(),
                });
                return Err(daemon_error(e));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ResponseFrame;

    #[test]
    fn download_frame_defaults_extracting_false_for_old_daemon() {
        // A daemon predating the `extracting` field omits it; the CLI
        // must still parse the frame and treat it as the download phase.
        let line = r#"{"type":"download","pos":10,"total":100,"label":"opensearch"}"#;
        match serde_json::from_str::<ResponseFrame>(line).unwrap() {
            ResponseFrame::Download {
                pos,
                total,
                label,
                extracting,
            } => {
                assert_eq!((pos, total), (10, 100));
                assert_eq!(label, "opensearch");
                assert!(!extracting, "missing field must default to false");
            }
            other => panic!("expected Download, got {other:?}"),
        }
    }

    #[test]
    fn download_frame_parses_extracting_true() {
        let line = r#"{"type":"download","pos":100,"total":100,"label":"jdk","extracting":true}"#;
        match serde_json::from_str::<ResponseFrame>(line).unwrap() {
            ResponseFrame::Download { extracting, .. } => assert!(extracting),
            other => panic!("expected Download, got {other:?}"),
        }
    }
}
