//! `bougie share` — expose the running project on a public `*.bougie.show` URL.
//!
//! Mirrors the `bougie server` project-verb (locate → sync → ensure the shared
//! dev server hosts this project as a `server` tenant), then opens an outbound
//! tunnel via [`bougie_tunnel`] and registers the relay-assigned
//! `<slug>.bougie.show` as a `[[host]]` on the running server. Because the
//! router matches by exact `Host`, the share exposes *only* that one hostname
//! — the unknown-host 404 containment still holds for everything else on
//! loopback. Ctrl-C tears the share (and its temporary host) down.
//!
//! v1 is foreground + single-connection (no auto-reconnect). The relay speaks
//! all HTTP; the client is a pure byte-splice (see [`bougie_tunnel`]). The share
//! inherits the tenant host's docroot + framework rewrites so static assets
//! resolve identically, and [`super::share_fixup`] makes framework-generated
//! absolute URLs request-relative (Magento needs a small injected module,
//! `WordPress` a must-use plugin; most
//! frameworks already honour `X-Forwarded-*`).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use bougie_cli::{OutputFormat, ShareArgs};
use bougie_tunnel::supervise::{self, Event};
use bougie_tunnel::{
    PasswordMode, RequestLog, Serving, ShareHandle, SlugNotGranted, TunnelClient, TunnelConfig,
};
use eyre::{Result, WrapErr, eyre};
use serde_json::{Value, json};

use crate::commands::server::{
    derive_hostname, locate_project_root, server_listen_port, server_state_version,
};
use crate::commands::share_fixup::{self, FixupOutcome};
use crate::commands::tenant::{derive_default_tenant, sanitize_tenant};

/// Relay the client dials. Tunnels share :443 with share viewers — the relay
/// routes on SNI (`tunnel.bougie.show`) — so `bougie share` works from
/// networks that only let HTTPS out. Override with `BOUGIE_SHARE_RELAY`
/// (`host:port`) + `BOUGIE_SHARE_RELAY_SNI` to point at a local or staging
/// `bougie-relay` (the example harness uses `127.0.0.1:8443` /
/// `tunnel.bougie.test`).
const DEFAULT_RELAY_ADDR: &str = "tunnel.bougie.show:443";
const DEFAULT_RELAY_SNI: &str = "tunnel.bougie.show";

/// Magento and `WordPress` build absolute URLs from stored config, not from
/// the request, so a share would otherwise emit (or redirect to) the dev
/// host's URLs. Deploy the framework's fixup (idempotent; inert off share
/// hosts). Best-effort — a fixup failure must never block the share.
fn apply_share_fixup(project_root: &Path) {
    match share_fixup::ensure(project_root) {
        Ok(FixupOutcome::Installed { warnings }) => {
            tracing::info!("installed the Bougie_Share request-relative base_url module");
            // Logging is off by default, so these go to stderr: they name a
            // step the user has to take for the share to work.
            for w in warnings {
                eprintln!("warning: {w}");
            }
        }
        Ok(FixupOutcome::InstalledWordPress) => {
            tracing::info!("installed the bougie-share.php WordPress must-use plugin");
        }
        Ok(FixupOutcome::AlreadyInstalled | FixupOutcome::NotApplicable) => {}
        Err(e) => eprintln!("warning: couldn't set up share URLs for this project: {e:#}"),
    }
}

fn relay_addr() -> String {
    std::env::var("BOUGIE_SHARE_RELAY").unwrap_or_else(|_| DEFAULT_RELAY_ADDR.to_owned())
}

fn relay_sni() -> String {
    std::env::var("BOUGIE_SHARE_RELAY_SNI").unwrap_or_else(|_| DEFAULT_RELAY_SNI.to_owned())
}

/// `bougie share [NAME]` — serve the project through the shared dev server,
/// then tunnel it out on a public URL until Ctrl-C.
pub fn run(format: OutputFormat, args: ShareArgs) -> Result<ExitCode> {
    use bougie_config::load_project;
    use bougie_paths::Paths;

    let ShareArgs {
        name,
        slug,
        public,
        password,
        no_sync,
    } = args;

    let project_root = locate_project_root()?;
    // Validate it's a real project early (surfaces a bad composer.json before
    // we touch the daemon or the relay).
    load_project(&project_root)?;

    // The dev server routes PHP into this project, so it must be synced before
    // it can serve — the same implicit sync `bougie server` performs.
    if !no_sync {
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

    apply_share_fixup(&project_root);

    let paths = Paths::from_env()?;
    let tenant = match &name {
        Some(name) => sanitize_tenant(name),
        None => derive_default_tenant(&project_root, &paths),
    };

    // Ensure the shared dev server hosts this project as a `server` tenant —
    // this provisions the `<tenant>.bougie.run` `[[host]]` and reloads. Same
    // daemon call the `server` project-verb makes; `version` is required on the
    // wire and fixed to the running bougie's own version for the singleton.
    let call_args = json!({
        "project": project_root,
        "services": [{"name": "server", "version": server_state_version(), "tenant": tenant}],
    });
    let _: Value = crate::commands::service::client::call(&paths, "service.up", call_args)?;

    let local_port = server_listen_port(&paths);
    let tenant_host = derive_hostname(&tenant);

    // Inherit the tenant host's docroot + framework rewrites so the shared URL
    // serves byte-identically (including Magento's `/static` rewrites).
    let server_toml = bougie_daemon::daemon::provisioners::bougie_server::server_toml_path(&paths);
    let cfg = bougie_server::server::config::load(&server_toml)?;
    let base = cfg
        .hosts
        .iter()
        .find(|h| h.hostname == tenant_host)
        .ok_or_else(|| {
            eyre!(
                "the dev server did not provision a host for {tenant_host} — is the server running?"
            )
        })?;
    let root = base.root.clone();
    let rewrites = base.rewrites.clone();

    // The bearer that authorises this share with the relay (which introspects
    // it against sconce). Anonymous shares send `None`; the relay reports
    // "run `bougie login`" if it requires auth.
    let token = resolve_token();

    let password_mode = if public {
        PasswordMode::None
    } else if password.is_some() {
        PasswordMode::Custom
    } else {
        PasswordMode::Auto
    };

    let (log_tx, requests) = tokio::sync::mpsc::unbounded_channel();
    let tunnel_cfg = TunnelConfig {
        relay_addr: relay_addr(),
        relay_sni: relay_sni(),
        local_port,
        project: tenant.clone(),
        token,
        slug,
        password_mode,
        password,
        resume: None,
        request_log: Some(log_tx),
    };

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let client = TunnelClient::new(tunnel_cfg);
        let (handle, serving) = open_first(&client).await?;

        // Register the relay-assigned `<slug>.bougie.show` as a `[[host]]`
        // mirroring the tenant (same project/root/rewrites), then reload the
        // live server so its router accepts the new Host.
        add_share_host(
            &server_toml,
            &handle.host,
            &project_root,
            &root,
            &rewrites,
            &paths,
        )
        .await?;
        banner(format, &project_root, &handle)?;

        let site = ShareSite {
            server_toml: &server_toml,
            project: &project_root,
            root: &root,
            rewrites: &rewrites,
            paths: &paths,
        };
        let (out, current) = serve_share(client, (handle, serving), &site, requests, format).await;

        // Always tear the temporary host back down, whatever ended the share.
        remove_share_host(&server_toml, &current, &paths).await;
        out
    })?;

    Ok(ExitCode::SUCCESS)
}

/// How long the first connect keeps retrying a `--slug` the relay hasn't
/// granted. The relay holds a dropped share's host for two minutes so its
/// owner can reconnect, which also blocks restarting the share right after
/// stopping it. It only frees an expired hold on its minute-long sweep, so
/// the slug can stay taken for up to about three minutes (178s measured
/// against bougie-relay bc15bf9). This outlasts that.
const SLUG_WAIT: Duration = Duration::from_secs(200);
/// Pause between those retries.
const SLUG_RETRY: Duration = Duration::from_secs(10);

/// Open the share. With `--slug`, a relay that assigns some other host is
/// retried until [`SLUG_WAIT`] runs out, then reported as an error. Serving on
/// another URL would look healthy while everything sent to the requested one
/// gets a 404.
async fn open_first(client: &TunnelClient) -> Result<(ShareHandle, Serving)> {
    let deadline = Instant::now() + SLUG_WAIT;
    loop {
        let err = match client.open().await {
            Ok(opened) => return Ok(opened),
            Err(e) => e,
        };
        let Some(not_granted) = err.downcast_ref::<SlugNotGranted>() else {
            return Err(err);
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if left < SLUG_RETRY {
            return Err(eyre!(
                "the relay would not give out the slug {} (it kept assigning a different URL for \
                 {}s). Another share is probably using it. Pick a different --slug, or leave it \
                 out for a random URL",
                not_granted.requested,
                SLUG_WAIT.as_secs()
            ));
        }
        eprintln!(
            "{not_granted}; a share that just ended may still be holding it. \
             Retrying in {}s ({}s left)…",
            SLUG_RETRY.as_secs(),
            left.as_secs()
        );
        tokio::time::sleep(SLUG_RETRY).await;
    }
}

/// Where the share's temporary `[[host]]` lives, for re-registering it when a
/// reconnect comes back with a different URL.
struct ShareSite<'a> {
    server_toml: &'a Path,
    project: &'a Path,
    root: &'a str,
    rewrites: &'a [bougie_server::server::config::RewriteRule],
    paths: &'a bougie_paths::Paths,
}

/// Serve until Ctrl-C, reconnecting whenever the connection drops. Only a
/// refusal from the relay (e.g. an expired login) ends it early. Returns how it
/// ended plus the share host in use at the end, for teardown.
async fn serve_share(
    client: TunnelClient,
    first: (ShareHandle, bougie_tunnel::Serving),
    site: &ShareSite<'_>,
    mut requests: tokio::sync::mpsc::UnboundedReceiver<RequestLog>,
    format: OutputFormat,
) -> (Result<()>, String) {
    if matches!(format, OutputFormat::Text) {
        println!("\nHTTP requests\n-------------");
    }
    let (ev_tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    let mut current = first.0.host.clone();
    let share = supervise::keep_up(client, first, move |ev| {
        let _ = ev_tx.send(ev);
        std::future::ready(())
    });
    tokio::pin!(share);
    let out = loop {
        tokio::select! {
            r = &mut share => break r,
            _ = tokio::signal::ctrl_c() => break Ok(()),
            Some(ev) = events.recv() => {
                if let Err(e) = on_share_event(ev, &mut current, site).await {
                    break Err(e);
                }
            }
            Some(req) = requests.recv() => print_request(&req, format),
        }
    };
    (out, current)
}

/// One line per proxied request, ngrok-style: method, path, status, time.
/// JSON output gets one object per line instead.
fn print_request(req: &RequestLog, format: OutputFormat) {
    let ms = req.duration.as_millis();
    if !matches!(format, OutputFormat::Text) {
        let line = json!({
            "event": "request",
            "method": req.method,
            "target": req.target,
            "status": req.status,
            "duration_ms": ms,
            "bytes": req.bytes,
        });
        println!("{line}");
        return;
    }
    // anstream strips the colour when stdout isn't a terminal or NO_COLOR is
    // set, like the rest of bougie's output.
    anstream::println!("{}", request_line(req, true));
}

/// The longest request target shown before it's cut short with `…`.
const TARGET_WIDTH: usize = 48;

fn request_line(req: &RequestLog, color: bool) -> String {
    let target = if req.target.chars().count() > TARGET_WIDTH {
        let cut: String = req.target.chars().take(TARGET_WIDTH - 1).collect();
        format!("{cut}…")
    } else {
        req.target.clone()
    };
    let status = match req.status {
        Some(code) => format!("{code} {}", req.reason),
        None => "—".to_owned(),
    };
    let status = format!("{status:<20}");
    let status = match (color, req.status) {
        (true, Some(code)) => {
            let ansi = match code {
                200..=299 => "32", // green
                300..=399 => "36", // cyan
                400..=499 => "33", // yellow
                _ => "31",         // red
            };
            format!("\x1b[{ansi}m{status}\x1b[0m")
        }
        _ => status,
    };
    format!(
        "{:<7} {target:<width$} {status} {:>6} ms",
        req.method,
        req.duration.as_millis(),
        width = TARGET_WIDTH
    )
}

/// Report a reconnect-supervisor event; if the relay could not resume the old
/// share, swap the dev server's share host for the new one.
async fn on_share_event(ev: Event, current: &mut String, site: &ShareSite<'_>) -> Result<()> {
    match ev {
        Event::Lost { reason } => {
            tracing::debug!("share connection ended: {reason}");
            eprintln!("connection to the relay lost; reconnecting…");
        }
        Event::Retrying {
            attempt,
            wait,
            error,
        } => {
            eprintln!(
                "  attempt {attempt} failed ({error}); retrying in {}s",
                wait.as_secs()
            );
        }
        Event::Reconnected(handle) if handle.host == *current => {
            anstream::eprintln!(
                "reconnected — still sharing at {}",
                bougie_output::link(&handle.url)
            );
        }
        Event::Reconnected(handle) => {
            remove_share_host(site.server_toml, current, site.paths).await;
            add_share_host(
                site.server_toml,
                &handle.host,
                site.project,
                site.root,
                site.rewrites,
                site.paths,
            )
            .await?;
            current.clone_from(&handle.host);
            eprintln!(
                "reconnected, but the relay couldn't keep the old URL — now sharing at {}",
                handle.url
            );
            if let Some(pw) = &handle.view_password {
                eprintln!("  view password: {pw}");
            }
        }
    }
    Ok(())
}

/// The login bearer that authorises the share with the relay.
/// `BOUGIE_SHARE_TOKEN` wins (scripting / testing); otherwise, when the user
/// has logged into exactly one registry, reuse that token. Ambiguous (several
/// logins) or absent → `None`.
fn resolve_token() -> Option<String> {
    if let Ok(tok) = std::env::var("BOUGIE_SHARE_TOKEN")
        && !tok.is_empty()
    {
        return Some(tok);
    }
    let creds = bougie_composer_resolver::update::read_bougie_auth_json().ok()?;
    let mut bearers = creds.values().filter_map(|c| match c {
        bougie_composer_resolver::metadata::AuthCredentials::Bearer { token } => {
            Some(token.clone())
        }
        _ => None,
    });
    let first = bearers.next()?;
    // Only auto-select when it's unambiguous.
    if bearers.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// Add `<slug>.bougie.show` to `server.toml` mirroring the tenant, then reload
/// the running server so it starts routing the new Host.
async fn add_share_host(
    server_toml: &Path,
    host: &str,
    project: &Path,
    root: &str,
    rewrites: &[bougie_server::server::config::RewriteRule],
    paths: &bougie_paths::Paths,
) -> Result<()> {
    bougie_server::server::config::add_host_with_rewrites(
        server_toml,
        host,
        project,
        Some(root),
        rewrites,
    )
    .wrap_err_with(|| format!("registering share host {host}"))?;
    bougie_daemon::daemon::provisioners::bougie_server::ping_reload_config(paths)
        .await
        .wrap_err("reloading the dev server after adding the share host")?;
    Ok(())
}

/// Best-effort teardown: drop the temporary `[[host]]` and reload. Failures are
/// logged, never fatal — the share is already over by the time we get here.
async fn remove_share_host(server_toml: &Path, host: &str, paths: &bougie_paths::Paths) {
    if let Err(e) = bougie_server::server::config::remove_host(server_toml, host) {
        tracing::warn!("failed to remove share host {host}: {e}");
    }
    if let Err(e) =
        bougie_daemon::daemon::provisioners::bougie_server::ping_reload_config(paths).await
    {
        tracing::warn!("failed to reload after removing share host {host}: {e}");
    }
}

#[derive(serde::Serialize)]
struct ShareResult {
    schema_version: u32,
    project: PathBuf,
    url: String,
    host: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    view_password: Option<String>,
}

impl bougie_output::output::Render for ShareResult {
    fn render_text(&self, w: &mut dyn std::io::Write) -> std::io::Result<()> {
        writeln!(
            w,
            "sharing {} at {}",
            self.project.display(),
            bougie_output::link(&self.url)
        )?;
        match &self.view_password {
            Some(pw) => writeln!(w, "  view password: {pw}")?,
            None => writeln!(
                w,
                "  \u{26a0} PUBLIC — no view password; anyone with the URL can view"
            )?,
        }
        writeln!(w, "  Ctrl-C to stop the share")
    }
}

fn banner(format: OutputFormat, project: &Path, handle: &ShareHandle) -> Result<()> {
    bougie_output::output::emit(
        format,
        &ShareResult {
            schema_version: 1,
            project: project.to_path_buf(),
            url: handle.url.clone(),
            host: handle.host.clone(),
            view_password: handle.view_password.clone(),
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The relay takes tunnels on :443, picked out by SNI; it keys on
    /// `BOUGIE_RELAY_TUNNEL_HOST`, which defaults to `tunnel.<domain>`.
    #[test]
    fn request_line_is_aligned_and_cuts_long_paths() {
        let req = RequestLog {
            method: "GET".into(),
            target: "/wp-admin/".into(),
            status: Some(200),
            reason: "OK".into(),
            duration: std::time::Duration::from_millis(48),
            bytes: 10,
        };
        assert_eq!(
            request_line(&req, false),
            format!("GET     {:<48} {:<20}     48 ms", "/wp-admin/", "200 OK")
        );
        let long = RequestLog {
            target: format!("/{}", "a".repeat(100)),
            ..req
        };
        let line = request_line(&long, false);
        assert!(line.contains('…'), "{line}");
        assert!(!line.contains(&"a".repeat(60)), "{line}");
    }

    #[test]
    fn default_relay_is_the_tunnel_host_on_443() {
        assert_eq!(DEFAULT_RELAY_ADDR, format!("{DEFAULT_RELAY_SNI}:443"));
    }
}
