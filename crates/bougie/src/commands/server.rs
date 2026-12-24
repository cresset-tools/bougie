//! `bougie server` CLI glue (`SERVER_CLI_PLAN.md`).
//!
//! The server *engine* lives in the `bougie-server` crate; this module
//! is the binary-side dispatch for the reshaped surface. It maps the
//! `ServerArgs` tree onto engine entry points, resolves the
//! bougied-managed `server.toml` when `--config` is omitted, and
//! delegates `stop` / `logs` to the services layer.
//!
//! The default action (`bougie server`, no subcommand) is the project
//! verb: ensure the shared dev server hosts this project, print its
//! URL, and stream its log. On Unix it goes through bougied (the same
//! path as `bougie up server`); the standalone Windows fallback is
//! Phase 5 of the plan and is still a stub.

use bougie_cli::{OutputFormat, ServeArgs, ServerArgs, ServerCommand};
use eyre::Result;
use std::path::PathBuf;
use std::process::ExitCode;

/// Dispatch `bougie server [SUBCOMMAND]`. With no subcommand the
/// flattened [`ServeArgs`] drive the default project-serve action.
pub fn dispatch(format: OutputFormat, args: ServerArgs) -> Result<ExitCode> {
    match args.command {
        None => serve(format, &args.serve),
        Some(ServerCommand::Run {
            config,
            listen,
            log_format,
        }) => bougie_server::server::run::run(
            format,
            &config,
            listen.as_deref(),
            log_format.as_deref(),
        ),
        Some(ServerCommand::Status { config }) => status(format, config),
        Some(ServerCommand::Open { name }) => open(format, name),
        Some(ServerCommand::Stop) => stop(format),
        Some(ServerCommand::Logs { follow, lines }) => logs(format, follow, lines),
        Some(ServerCommand::Tls(cmd)) => tls(format, &cmd),
        Some(ServerCommand::Hosts(cmd)) => hosts(format, cmd),
    }
}

/// The version segment for the `server` service's per-instance state dir.
///
/// `server` is name-only (never version-fanned) and its catalog entry
/// pins `version = env!("CARGO_PKG_VERSION")` — the running bougie's own
/// version. We read that literal directly rather than through
/// `bougie_daemon::daemon::catalog::default_version` because this module
/// compiles on Windows, where `bougie-daemon` (Unix-only) isn't linked.
/// bougie and bougie-daemon are lockstep-versioned, so the value is
/// byte-identical to what the daemon writes.
pub(crate) fn server_state_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Resolve the `server.toml` to act on when `--config` is omitted: the
/// bougied-managed per-service config.
fn resolve_config(config: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = config {
        return Ok(path);
    }
    let paths = bougie_paths::Paths::from_env()?;
    Ok(paths
        .service_conf("server", server_state_version())
        .join("server.toml"))
}

/// `bougie server status` — host + pool view. Phase 1 reads the
/// configured hosts; the live control-socket enrichment lands in a
/// later phase.
fn status(format: OutputFormat, config: Option<PathBuf>) -> Result<ExitCode> {
    let path = resolve_config(config)?;
    bougie_server::server::helpers::list(format, &path)
}

/// Build a dev URL, dropping the port when it's the scheme default.
fn build_url(tls: bool, hostname: &str, port: u16) -> String {
    let (scheme, default_port) = if tls { ("https", 443) } else { ("http", 80) };
    if port == default_port {
        format!("{scheme}://{hostname}")
    } else {
        format!("{scheme}://{hostname}:{port}")
    }
}

/// Hostname for a tenant. Mirrors the daemon's
/// `provisioners::bougie_server::derive_hostname` (DNS labels can't
/// carry underscores, so the tenant's `_` become `-`).
pub(crate) fn derive_hostname(tenant: &str) -> String {
    format!("{}.bougie.run", tenant.replace('_', "-"))
}

/// Bound on how long the resolver check may hold up the serve banner.
/// Rebind-protecting resolvers answer fast (NXDOMAIN / SERVFAIL /
/// empty); only a resolver that silently drops the query hits this,
/// and then we stay quiet rather than guess.
const DNS_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);

/// What the system resolver said about a `*.bougie.run` dev hostname.
#[derive(Debug, PartialEq, Eq)]
enum DnsVerdict {
    /// At least one loopback answer — the printed URL reaches the
    /// local server.
    Loopback,
    /// Answers exist but none are loopback (e.g. a captive resolver
    /// rewriting the name); the URL points somewhere else entirely.
    Other(std::net::IpAddr),
    /// No answer at all — the shape DNS-rebinding protection takes,
    /// or simply no network. Either way only /etc/hosts will work.
    NoAnswer,
}

/// Classify a resolver result. Any loopback answer counts as working:
/// browsers try addresses in order, and the loopback one will connect.
fn dns_verdict<I: IntoIterator<Item = std::net::SocketAddr>>(
    result: std::io::Result<I>,
) -> DnsVerdict {
    let Ok(addrs) = result else {
        return DnsVerdict::NoAnswer;
    };
    let mut first_other = None;
    for addr in addrs {
        if addr.ip().is_loopback() {
            return DnsVerdict::Loopback;
        }
        first_other.get_or_insert(addr.ip());
    }
    first_other.map_or(DnsVerdict::NoAnswer, DnsVerdict::Other)
}

/// Resolve `hostname` through the system resolver — which consults
/// /etc/hosts before DNS, so an applied `hosts apply` override passes
/// — without letting a hung resolver stall the banner. `None` = timed
/// out, verdict unknown.
fn resolve_bounded(hostname: &str, port: u16) -> Option<DnsVerdict> {
    use std::net::ToSocketAddrs;

    let host = hostname.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(dns_verdict((host.as_str(), port).to_socket_addrs()));
    });
    rx.recv_timeout(DNS_CHECK_TIMEOUT).ok()
}

/// The warning for a hostname the resolver won't map to loopback, or
/// `None` when it resolves fine. `*.bougie.run` publicly answers
/// 127.0.0.1, but some resolvers (routers with "DNS rebinding
/// protection" — Fritz!Box, dnsmasq's stop-dns-rebind, some ISPs)
/// block loopback answers for public names, so the printed URL would
/// never reach the local server.
fn dns_warning(hostname: &str, verdict: &DnsVerdict) -> Option<String> {
    let observed = match verdict {
        DnsVerdict::Loopback => return None,
        DnsVerdict::Other(ip) => format!("it resolved to {ip} instead"),
        DnsVerdict::NoAnswer => "it did not resolve at all".to_string(),
    };
    Some(format!(
        "{hostname} should resolve to 127.0.0.1, but {observed}. Your DNS server is \
         probably blocking loopback answers for public names (\"DNS rebinding \
         protection\"), so the URL above won't work.\n\
         warning: to fix it, {}",
        hosts_fix_hint(hostname),
    ))
}

#[cfg(unix)]
fn hosts_fix_hint(_hostname: &str) -> String {
    // Deliberately no `sudo` prefix: the command escalates itself with
    // the absolute binary path and the user's resolved config, which a
    // typed `sudo bougie ...` would get wrong (secure_path rarely has
    // a user-installed bougie; root resolves a different BOUGIE_HOME).
    "pin the dev hostnames in /etc/hosts with: bougie server hosts apply \
     (prompts for sudo to write /etc/hosts)"
        .to_string()
}

/// `bougie server hosts` is Unix-only, so Windows gets the manual line.
#[cfg(not(unix))]
fn hosts_fix_hint(hostname: &str) -> String {
    format!(
        "add `127.0.0.1 {hostname}` to C:\\Windows\\System32\\drivers\\etc\\hosts \
         (as Administrator)"
    )
}

/// Warn on stderr when the system resolver won't map `hostname` to
/// loopback. Best-effort: a resolver that answers nothing within
/// [`DNS_CHECK_TIMEOUT`] stays silent rather than guess.
fn warn_if_dns_blocked(hostname: &str, port: u16) {
    if let Some(verdict) = resolve_bounded(hostname, port)
        && let Some(warning) = dns_warning(hostname, &verdict)
    {
        eprintln!("warning: {warning}");
    }
}

// Tenant derivation is shared with the `service up` path so both agree
// on a project's identity (DB name, vhost, `<tenant>.bougie.run`) — and
// so `server open`/`logs` re-derive the same name `up` provisioned. See
// `crate::commands::tenant`.
use crate::commands::tenant::{derive_default_tenant, sanitize_tenant};

/// Resolve the project's web root (relative to the project dir),
/// mirroring the daemon's `resolve_web_root`: an explicit `[server]
/// root` (bougie.toml / composer `extra.bougie.server.root`) wins,
/// otherwise auto-detect `pub` then `public`. Used by the standalone
/// (Windows) path, where there's no daemon provisioner to do it.
#[cfg_attr(unix, allow(dead_code))] // only the standalone path calls this
fn resolve_web_root(project_root: &std::path::Path, explicit: Option<&str>) -> Result<String> {
    if let Some(explicit) = explicit {
        if explicit.is_empty() {
            return Err(eyre::eyre!(
                "server.root is empty in the project config; remove the field or point it at a \
                 subdirectory like \"public\""
            ));
        }
        return Ok(explicit.to_string());
    }
    for candidate in ["pub", "public"] {
        if project_root.join(candidate).is_dir() {
            return Ok(candidate.to_string());
        }
    }
    Err(eyre::eyre!(
        "could not auto-detect a web root in {}: neither `pub` nor `public` exists. Set \
         `[server] root = \"<dir>\"` in bougie.toml or `extra.bougie.server.root` in composer.json.",
        project_root.display()
    ))
}

/// The port the shared server is listening on. bougied records the port it
/// actually bound in the server's `endpoint.json`, which differs from the
/// configured `listen` when that port was taken at start (the supervisor
/// moves to a free one and reuses it afterwards), so that comes first. Then
/// the `listen` address in the bougied-managed `server.toml`, then the
/// engine default.
pub(crate) fn server_listen_port(paths: &bougie_paths::Paths) -> u16 {
    bougie_daemon::daemon::endpoint::load_for(paths, "server", server_state_version())
        .map_or_else(|| configured_listen_port(paths), |ep| ep.primary)
}

/// The port in the server's configured `listen` address, or the engine
/// default when the config is unreadable.
fn configured_listen_port(paths: &bougie_paths::Paths) -> u16 {
    let cfg_path = paths
        .service_conf("server", server_state_version())
        .join("server.toml");
    bougie_server::server::config::load(&cfg_path)
        .ok()
        .and_then(|cfg| {
            cfg.server
                .listen
                .rsplit(':')
                .next()
                .and_then(|p| p.parse().ok())
        })
        .unwrap_or(7080)
}

/// Best-effort browser launch. Errors when the launcher can't start or
/// exits non-zero, so callers can say whether a browser opened; the URL is
/// printed regardless.
pub(crate) fn open_url(url: &str) -> Result<()> {
    let mut cmd;
    #[cfg(target_os = "macos")]
    {
        cmd = std::process::Command::new("open");
        cmd.arg(url);
    }
    #[cfg(target_os = "windows")]
    {
        // `cmd /C start "" <url>` — the empty quoted title is required
        // so `start` treats the URL as the target, not the window title.
        cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", ""]).arg(url);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        cmd = std::process::Command::new("xdg-open");
        cmd.arg(url);
    }
    // The launcher's own complaints ("no method available for opening")
    // would only clutter the output; a failure is reported by its status.
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let child = cmd.spawn()?;
    wait_for_launcher(child, std::time::Duration::from_secs(5))
}

/// Judge a browser launcher by how it exits: non-zero means nothing
/// opened (xdg-open with no browser, a `$BROWSER` that refused). One still
/// running after `grace` is taken to have opened the page, since some
/// launchers stay attached to the browser, and is left to run.
fn wait_for_launcher(mut child: std::process::Child, grace: std::time::Duration) -> Result<()> {
    let deadline = std::time::Instant::now() + grace;
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(eyre::eyre!("the browser launcher failed ({status})"))
            };
        }
        if std::time::Instant::now() >= deadline {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

use bougie_output::output::emit;

/// Walk up from cwd for a project root (`bougie.toml` / `composer.json`
/// / `vendor/bougie/`). Cross-platform mirror of
/// `service::config_mut::locate_project_root`, which lives in the
/// Unix-only services module.
pub(crate) fn locate_project_root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    for anc in cwd.ancestors() {
        if anc.join("bougie.toml").is_file()
            || anc.join("composer.json").is_file()
            || bougie_paths::project::is_root(anc)
        {
            return Ok(anc.to_path_buf());
        }
    }
    Err(eyre::Report::new(bougie_errors::BougieError::NoProject {
        detail: format!(
            "no bougie project found (no `composer.json`, `bougie.toml`, or `vendor/bougie/` in {} or any parent)",
            cwd.display()
        ),
    }))
}

#[derive(serde::Serialize)]
struct ServeResult {
    schema_version: u32,
    project: PathBuf,
    hostname: String,
    url: String,
    port: u16,
}

impl bougie_output::output::Render for ServeResult {
    fn render_text(&self, w: &mut dyn std::io::Write) -> std::io::Result<()> {
        writeln!(w, "serving {} at {}", self.project.display(), self.url)
    }
}

/// Default action: serve the current project through the shared dev
/// server. Equivalent to `bougie up server` scoped to this project,
/// plus a URL banner, optional browser launch, and a foreground log
/// attach that detaches (leaving the server running) on Ctrl-C.
#[cfg(unix)]
fn serve(format: OutputFormat, args: &ServeArgs) -> Result<ExitCode> {
    use crate::commands::service::client;
    use bougie_config::load_project;
    use bougie_paths::Paths;
    use serde_json::{Value, json};
    use std::io::IsTerminal;

    let project_root = locate_project_root()?;
    // Validate it's a real project (surfaces a bad composer.json early);
    // the tenant now comes from the dir name + ledger, not composer.
    load_project(&project_root)?;

    // The dev server routes PHP into this project, so it must be synced
    // (resolved PHP + conf.d + vendor) before it can serve. Matches the
    // implicit sync `bougie run` / `bougie make` perform.
    if !args.no_sync {
        let _ = crate::commands::sync::run(
            &project_root,
            format,
            false,
            crate::commands::locked_toolchain::LockPolicy::Update,
            false,
            None,
            None,
            bougie_cli::PhpPrefArgs::default(),
            bougie_composer_resolver::ResolutionStrategy::Highest,
            bougie_composer_resolver::PlatformIgnore::default(),
        )?;
    }

    // Provision this project as a `server` tenant. Unlike `bougie up`,
    // the server service need NOT be declared in the project — this is
    // the zero-config "serve where I'm standing" path, so we send the
    // daemon call directly rather than going through the declared-only
    // selection in `up::run`.
    let paths = Paths::from_env()?;
    let tenant = match &args.name {
        Some(name) => sanitize_tenant(name),
        None => derive_default_tenant(&project_root, &paths),
    };
    // `version` is required on the wire (`ServiceRequest`) since the
    // multi-instance up-IPC landed; omitting it makes the daemon reject the
    // call with "missing field `version`". For the name-only `server` the
    // value is fixed — its catalog default, i.e. the running bougie's own
    // version — and it must match what restore and `bougie up server` send
    // so every path keys the singleton by the same InstanceId.
    let call_args = json!({
        "project": project_root,
        "services": [{"name": "server", "version": server_state_version(), "tenant": tenant}],
    });
    let _: Value = client::call(&paths, "service.up", call_args)?;

    let hostname = derive_hostname(&tenant);
    let port = server_listen_port(&paths);
    let url = build_url(args.tls, &hostname, port);
    emit(
        format,
        &ServeResult {
            schema_version: 1,
            project: project_root,
            hostname: hostname.clone(),
            url: url.clone(),
            port,
        },
    )?;
    warn_if_dns_blocked(&hostname, port);

    if args.open {
        // Best-effort: a failed launch (headless, no opener) is not
        // fatal — the URL is already printed above.
        let _ = open_url(&url);
    }

    // Attach to the dev server's log, the way `bougie up` follows its
    // services. Gated to interactive text mode; a non-TTY run or
    // `--format json-v1` implicitly detaches, as does `-d`/`--detach`.
    // Ctrl-C only detaches the CLI; the shared server keeps running.
    let attach =
        !args.detach && matches!(format, OutputFormat::Text) && std::io::stdout().is_terminal();
    if attach {
        eprintln!(
            "attached to the dev server log — Ctrl-C to detach (server keeps running); \
             stop with `bougie server stop`"
        );
        // Scope the attach to this project's vhost so a shared server
        // hosting several projects doesn't interleave their requests.
        let log_args = json!({
            "service": "server",
            "lines": 10,
            "follow": true,
            "host": hostname,
        });
        client::call_streaming(&paths, "service.logs", log_args)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// `bougie server open [NAME]` — open a project's dev URL in a browser.
fn open(format: OutputFormat, name: Option<String>) -> Result<ExitCode> {
    use bougie_paths::Paths;

    let paths = Paths::from_env()?;
    let tenant = if let Some(name) = name {
        sanitize_tenant(&name)
    } else {
        let project_root = locate_project_root()?;
        derive_default_tenant(&project_root, &paths)
    };
    let hostname = derive_hostname(&tenant);
    let url = build_url(false, &hostname, server_listen_port(&paths));
    emit(
        format,
        &OpenResult {
            schema_version: 1,
            url: url.clone(),
        },
    )?;
    open_url(&url)?;
    Ok(ExitCode::SUCCESS)
}

#[derive(serde::Serialize)]
struct OpenResult {
    schema_version: u32,
    url: String,
}

impl bougie_output::output::Render for OpenResult {
    fn render_text(&self, w: &mut dyn std::io::Write) -> std::io::Result<()> {
        writeln!(w, "opening {}", self.url)
    }
}

#[cfg(unix)]
fn stop(format: OutputFormat) -> Result<ExitCode> {
    // Stopping the shared server == taking the `server` service down.
    super::service::down::run(format, vec!["server".to_string()], false)
}

/// The current project's dev-server vhost, or `None` when not in a
/// project (so `bougie server logs` outside a project shows everything).
#[cfg(unix)]
fn current_project_host() -> Option<String> {
    let project_root = locate_project_root().ok()?;
    let paths = bougie_paths::Paths::from_env().ok()?;
    let tenant = derive_default_tenant(&project_root, &paths);
    Some(derive_hostname(&tenant))
}

#[cfg(unix)]
fn logs(_format: OutputFormat, follow: bool, lines: usize) -> Result<ExitCode> {
    use crate::commands::service::client;
    use bougie_paths::Paths;
    use serde_json::json;

    let paths = Paths::from_env()?;
    let mut args = json!({"service": "server", "lines": lines, "follow": follow});
    // In a project, scope to this project's vhost; outside one, stream
    // the whole dev-server log.
    if let Some(host) = current_project_host() {
        args["host"] = json!(host);
    }
    client::call_streaming(&paths, "service.logs", args)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(unix)]
fn hosts(format: OutputFormat, cmd: bougie_cli::ServerHostsCommand) -> Result<ExitCode> {
    match cmd {
        bougie_cli::ServerHostsCommand::Apply { config } => {
            let path = resolve_config(config)?;
            bougie_server::server::hosts::apply(format, &path)
        }
    }
}

#[cfg(unix)]
fn tls(format: OutputFormat, cmd: &bougie_cli::ServerTlsCommand) -> Result<ExitCode> {
    match cmd {
        bougie_cli::ServerTlsCommand::Install => bougie_server::server::tls::install(format),
        bougie_cli::ServerTlsCommand::Uninstall => bougie_server::server::tls::uninstall(format),
    }
}

/// Windows standalone `serve` (no bougied): see [`serve_standalone`].
#[cfg(not(unix))]
fn serve(format: OutputFormat, args: &ServeArgs) -> Result<ExitCode> {
    serve_standalone(format, args)
}

/// Standalone (no-daemon) serve: synthesize a one-host `server.toml`
/// for the current project and run the server in the foreground.
/// Multi-tenant by `Host:` header on one port, exactly like the Unix
/// daemon-managed server — re-running for another project adds its
/// `[[host]]` to the same file. Ctrl-C stops the process (there's no
/// daemon to detach into).
///
/// Defined cross-platform so it type-checks on every host even though
/// only the non-Unix `serve` calls it (the Unix path goes through the
/// daemon instead).
#[cfg_attr(unix, allow(dead_code))]
fn serve_standalone(format: OutputFormat, args: &ServeArgs) -> Result<ExitCode> {
    use bougie_config::load_project;
    use bougie_paths::Paths;

    let project_root = locate_project_root()?;
    let project = load_project(&project_root)?;

    if !args.no_sync {
        let _ = crate::commands::sync::run(
            &project_root,
            format,
            false,
            crate::commands::locked_toolchain::LockPolicy::Update,
            false,
            None,
            None,
            bougie_cli::PhpPrefArgs::default(),
            bougie_composer_resolver::ResolutionStrategy::Highest,
            bougie_composer_resolver::PlatformIgnore::default(),
        )?;
    }

    let paths = Paths::from_env()?;
    let tenant = match &args.name {
        Some(name) => sanitize_tenant(name),
        None => derive_default_tenant(&project_root, &paths),
    };
    let hostname = derive_hostname(&tenant);
    let root = resolve_web_root(&project_root, project.bougie.server.root.as_deref())?;

    let cfg_path = paths
        .service_conf("server", server_state_version())
        .join("server.toml");
    if let Some(parent) = cfg_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Idempotent + seeds the file from a skeleton when missing.
    bougie_server::server::config::add_host_with_rewrites(
        &cfg_path,
        &hostname,
        &project_root,
        Some(&root),
        &[],
    )?;

    let port = server_listen_port(&paths);
    let url = build_url(args.tls, &hostname, port);
    emit(
        format,
        &ServeResult {
            schema_version: 1,
            project: project_root,
            hostname: hostname.clone(),
            url: url.clone(),
            port,
        },
    )?;
    warn_if_dns_blocked(&hostname, port);
    if args.open {
        let _ = open_url(&url);
    }

    // Foreground: blocks until Ctrl-C. `-d`/`--detach` has no effect here —
    // there's no background daemon to detach into.
    bougie_server::server::run::run(format, &cfg_path, None, None)
}

#[cfg(not(unix))]
fn stop(_format: OutputFormat) -> Result<ExitCode> {
    windows_unsupported("bougie server stop")
}

#[cfg(not(unix))]
fn logs(_format: OutputFormat, _follow: bool, _lines: usize) -> Result<ExitCode> {
    windows_unsupported("bougie server logs")
}

#[cfg(not(unix))]
fn hosts(_format: OutputFormat, _cmd: bougie_cli::ServerHostsCommand) -> Result<ExitCode> {
    windows_unsupported("bougie server hosts")
}

#[cfg(not(unix))]
fn tls(_format: OutputFormat, _cmd: &bougie_cli::ServerTlsCommand) -> Result<ExitCode> {
    windows_unsupported("bougie server tls")
}

#[cfg(not(unix))]
fn windows_unsupported(feature: &str) -> Result<ExitCode> {
    Err(eyre::eyre!(
        "{feature} is not supported on Windows yet — see SERVER.md."
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        DnsVerdict, build_url, derive_hostname, dns_verdict, dns_warning, resolve_web_root,
        sanitize_tenant,
    };
    use std::net::SocketAddr;

    /// Classify a successful resolution of the given addresses.
    fn verdict_of(strs: &[&str]) -> DnsVerdict {
        let addrs: Vec<SocketAddr> = strs.iter().map(|s| s.parse().unwrap()).collect();
        dns_verdict(std::io::Result::Ok(addrs))
    }

    #[cfg(unix)]
    #[test]
    fn launcher_exit_status_decides_whether_a_browser_opened() {
        use std::process::Command;
        use std::time::Duration;
        let run = |script: &str| {
            let child = Command::new("sh").args(["-c", script]).spawn().unwrap();
            super::wait_for_launcher(child, Duration::from_millis(500))
        };
        assert!(run("exit 0").is_ok());
        assert!(
            run("exit 3").is_err(),
            "a failed launcher is not an open browser"
        );
        assert!(
            run("sleep 5").is_ok(),
            "a launcher still running counts as opened"
        );
    }

    #[test]
    fn listen_port_prefers_the_recorded_endpoint() {
        // The supervisor moved the server off a busy 7080: the bound port
        // in endpoint.json wins over the default (and the config).
        use bougie_daemon::daemon::endpoint::ServiceEndpoint;
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = bougie_paths::Paths::new(tmp.path().join("home"), tmp.path().join("cache"));
        assert_eq!(super::server_listen_port(&paths), 7080, "nothing recorded");
        ServiceEndpoint::new(7082)
            .save(&paths.service_endpoint("server", super::server_state_version()))
            .unwrap();
        assert_eq!(super::server_listen_port(&paths), 7082);
    }

    #[test]
    fn dns_verdict_loopback_v4_and_v6() {
        assert_eq!(verdict_of(&["127.0.0.1:80"]), DnsVerdict::Loopback);
        assert_eq!(verdict_of(&["[::1]:80"]), DnsVerdict::Loopback);
    }

    #[test]
    fn dns_verdict_any_loopback_answer_wins() {
        // A mixed answer set still works — the browser reaches the
        // loopback address even if others are listed first.
        assert_eq!(
            verdict_of(&["93.184.216.34:80", "127.0.0.1:80"]),
            DnsVerdict::Loopback
        );
    }

    #[test]
    fn dns_verdict_non_loopback_reports_first_address() {
        assert_eq!(
            verdict_of(&["93.184.216.34:80", "0.0.0.0:80"]),
            DnsVerdict::Other("93.184.216.34".parse().unwrap())
        );
    }

    #[test]
    fn dns_verdict_failure_and_empty_are_no_answer() {
        assert_eq!(
            dns_verdict(Err::<Vec<SocketAddr>, _>(std::io::Error::other("nx"))),
            DnsVerdict::NoAnswer
        );
        assert_eq!(verdict_of(&[]), DnsVerdict::NoAnswer);
    }

    #[test]
    fn resolve_bounded_finds_loopback_via_hosts_file() {
        // `localhost` comes from /etc/hosts (the `files` nsswitch
        // source), the same path an applied `hosts apply` override
        // takes — so this also pins "override present → no warning".
        assert_eq!(
            super::resolve_bounded("localhost", 80),
            Some(DnsVerdict::Loopback)
        );
    }

    #[test]
    fn resolve_bounded_never_loopback_for_reserved_invalid_tld() {
        // RFC 2606 reserves `.invalid`; honest resolvers answer
        // NXDOMAIN (→ NoAnswer). Hijacking resolvers may substitute a
        // search-page IP (→ Other) and dropped queries time out
        // (→ None) — all of which must not read as working DNS.
        assert_ne!(
            super::resolve_bounded("no-such-host.invalid", 80),
            Some(DnsVerdict::Loopback)
        );
    }

    #[test]
    fn dns_warning_silent_on_loopback() {
        assert!(dns_warning("shop.bougie.run", &DnsVerdict::Loopback).is_none());
    }

    #[test]
    fn dns_warning_names_host_and_fix() {
        let w = dns_warning("shop.bougie.run", &DnsVerdict::NoAnswer).unwrap();
        assert!(w.contains("shop.bougie.run"));
        assert!(w.contains("did not resolve"));
        #[cfg(unix)]
        {
            assert!(w.contains("bougie server hosts apply"));
            // The hint must not tell the user to type sudo themselves:
            // secure_path and root's BOUGIE_HOME make that command
            // unreliable; `hosts apply` escalates itself instead.
            assert!(!w.contains("sudo bougie"));
        }
        #[cfg(not(unix))]
        assert!(w.contains("drivers\\etc\\hosts"));

        let w = dns_warning(
            "shop.bougie.run",
            &DnsVerdict::Other("93.184.216.34".parse().unwrap()),
        )
        .unwrap();
        assert!(w.contains("resolved to 93.184.216.34"));
    }

    #[test]
    fn hostname_swaps_underscores_for_hyphens() {
        assert_eq!(derive_hostname("acme_blog"), "acme-blog.bougie.run");
        assert_eq!(derive_hostname("shop"), "shop.bougie.run");
    }

    #[test]
    fn url_drops_default_port() {
        assert_eq!(build_url(false, "a.bougie.run", 80), "http://a.bougie.run");
        assert_eq!(
            build_url(false, "a.bougie.run", 7080),
            "http://a.bougie.run:7080"
        );
        assert_eq!(build_url(true, "a.bougie.run", 443), "https://a.bougie.run");
        assert_eq!(
            build_url(true, "a.bougie.run", 7443),
            "https://a.bougie.run:7443"
        );
    }

    #[test]
    fn sanitize_lowercases_and_replaces_non_alnum() {
        assert_eq!(sanitize_tenant("Acme/Blog"), "acme_blog");
        assert_eq!(sanitize_tenant("my-shop.local"), "my_shop_local");
    }

    #[test]
    fn web_root_prefers_explicit_then_errors_on_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(resolve_web_root(dir.path(), Some("web")).unwrap(), "web");
        assert!(resolve_web_root(dir.path(), Some("")).is_err());
    }

    #[test]
    fn web_root_autodetects_pub_before_public_else_errors() {
        let dir = tempfile::tempdir().unwrap();
        // Nothing present yet → error.
        assert!(resolve_web_root(dir.path(), None).is_err());
        // `public` only.
        std::fs::create_dir(dir.path().join("public")).unwrap();
        assert_eq!(resolve_web_root(dir.path(), None).unwrap(), "public");
        // `pub` takes precedence once it exists.
        std::fs::create_dir(dir.path().join("pub")).unwrap();
        assert_eq!(resolve_web_root(dir.path(), None).unwrap(), "pub");
    }

    // Tenant derivation (basename, reuse, collision) is tested in
    // `crate::commands::tenant`.
}
