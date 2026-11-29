//! `bougied` — the per-user service supervisor daemon.
//!
//! Same binary as `bougie`, dispatched via `argv[0] == "bougied"`
//! through `src/shim.rs`. The CLI auto-spawns the daemon on the first
//! `bougie service …` invocation; subsequent commands reuse the
//! running daemon over the Unix socket at
//! `$BOUGIE_HOME/state/bougied.sock` (mode 0600). On Windows the
//! role is selected with a hidden `__bougied` argument and the daemon
//! listens on a named pipe; see `daemon/windows.rs`.
//!
//! Phase 1 ships the listener, signal handling, singleton enforcement
//! via flock on `bougied.pid`, and the daemon-level IPC methods
//! (`status`, `daemon.version`, `daemon.shutdown`). Service
//! supervision lands in Phase 3.

// Portable core: IPC, the catalog, the tenant ledger and credentials.
// These build on every platform so the CLI can share their vocabulary
// and a Windows bougied can answer the daemon-level methods.
pub mod catalog;
pub mod credentials;
pub mod endpoint;
pub mod instance;
pub mod ipc;
pub mod logs;
pub mod ports;
mod state;
pub mod store_layout;
pub mod tenant_env;
pub mod tenants;

// Service supervision: spawning through bougie-babysit, cgroups /
// process groups, sandbox-run, health probes over Unix sockets, the
// per-service provisioners, and cross-version data migration.
// Unix-only until the Windows supervisor port (Job Objects + named
// pipes) lands.
#[cfg(unix)]
pub mod cgroup;
#[cfg(unix)]
pub mod health;
#[cfg(unix)]
pub mod migrate;
#[cfg(unix)]
pub mod provisioners;
#[cfg(unix)]
pub mod sandbox;
#[cfg(unix)]
pub mod store_fetch;
#[cfg(unix)]
pub mod supervisor;

/// Saturating conversion of a `Duration` to `u64` of milliseconds.
/// Used for tracing fields and IPC payloads; `Duration::as_millis()`
/// returns `u128`, but truncation is only theoretically reachable past
/// ~584 million years.
#[cfg(unix)]
#[inline]
fn duration_to_ms_u64(d: std::time::Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

// Windows runtime: a named-pipe listener answering the daemon-level
// methods only (no supervisor yet). See `daemon/windows.rs`.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run;

// The Unix runtime below: singleton flock, Unix-socket listener,
// supervisor tick, restore / drain.
#[cfg(unix)]
use bougie_paths::Paths;
#[cfg(unix)]
use eyre::{Result, WrapErr};
#[cfg(unix)]
use rustix::fs::{FlockOperation, flock};
#[cfg(unix)]
use std::fs::OpenOptions;
#[cfg(unix)]
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::process::ExitCode;
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use tokio::net::UnixListener;
#[cfg(unix)]
use tokio::sync::watch;

#[cfg(unix)]
use state::DaemonState;

#[cfg(unix)]
/// Entry point for the `bougied` argv[0] role. Called from `shim::exec`.
pub fn run(paths: Paths) -> Result<ExitCode> {
    // Detach into our own session before doing anything else.
    //
    // The CLI auto-spawns us as a plain child sharing its session and
    // foreground process group (see
    // commands/services/client.rs::spawn_daemon). Without `setsid`, a
    // Ctrl-C in the terminal that first ran `bougie server`/`bougie up`
    // delivers SIGINT to the *whole* foreground group — bougied, every
    // bougie-babysit, and the services they own — so detaching from a
    // log stream would tear the stack down. (Linux's PR_SET_PDEATHSIG
    // masks this in some flows; macOS has no equivalent, so it bites
    // there reliably.) `setsid` makes us a session + group leader with
    // no controlling terminal, so terminal-generated signals never
    // reach us. Best-effort: it returns EPERM when we're already a
    // group leader (e.g. `bougied` run straight from an interactive
    // shell, where job control already put us in our own group), which
    // is exactly the case where we're already detached enough — so a
    // failure here is benign and we carry on.
    let _ = rustix::process::setsid();

    std::fs::create_dir_all(paths.state())
        .wrap_err_with(|| format!("creating {}", paths.state().display()))?;

    // Anchor our cwd to the state root before we do anything else.
    //
    // bougied is long-lived and auto-spawned by the first `bougie
    // services …` call (see commands/services/client.rs::spawn_daemon),
    // so it inherits — and would otherwise keep forever — the cwd of
    // whatever directory that invocation ran from. When the operator
    // runs bougie from a throwaway project/temp dir and then deletes it,
    // the daemon is left holding an unlinked cwd. Every child we spawn
    // without an explicit current_dir (the rabbitmqctl / mariadb-client
    // provisioner probes especially) then inherits that dead cwd, and
    // any of them that does a `getcwd()` at startup — notably Erlang's
    // BEAM, which `rabbitmqctl` and `rabbitmq-server` both are — aborts
    // with `invalid_current_directory` ("getcwd: cannot access parent
    // directories: No such file or directory"). The supervisor already
    // pins individual services via `render_exec_cwd`, but the out-of-
    // band ctl probes don't go through it; fixing the daemon's own cwd
    // at the source covers them all. The state root is created just
    // above, is owned by us, and outlives any project dir, so it's the
    // stable, writable anchor — stray crash dumps (erl_crash.dump) land
    // somewhere sane instead of "/" or a vanished directory.
    std::env::set_current_dir(paths.state())
        .wrap_err_with(|| format!("anchoring daemon cwd to {}", paths.state().display()))?;

    // Singleton: an exclusive flock on bougied.pid blocks a second
    // daemon from starting. The fd is held for the full daemon
    // lifetime so the kernel keeps the lock; on exit (clean or
    // crash) the kernel releases it for the next contender.
    let pid_path = paths.bougied_pid();
    let pid_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&pid_path)
        .wrap_err_with(|| format!("opening {}", pid_path.display()))?;
    flock(&pid_file, FlockOperation::NonBlockingLockExclusive).map_err(|e| {
        eyre::eyre!(
            "another bougied is already running (could not flock {}: {})",
            pid_path.display(),
            e
        )
    })?;
    // Stamp our PID so external diagnostics (`bougie service daemon
    // status`, ps grep, etc.) can find us.
    pid_file.set_len(0).ok();
    writeln!(&pid_file, "{}", std::process::id()).ok();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("bougied")
        .build()
        .wrap_err("building tokio runtime")?;

    let exit = rt.block_on(serve(paths.clone()))?;

    // Best-effort socket cleanup; `serve` also removes a stale socket on
    // the next start, so either way is fine.
    let _ = std::fs::remove_file(paths.bougied_sock());
    // Deliberately do NOT unlink the pidfile. The flock singleton is keyed
    // on the pidfile's *inode*: unlinking it here opens a race where a
    // contender that already `open`ed the old inode flocks it (succeeding
    // once we drop our fd) while a third `open` on the same path creates a
    // *fresh* inode and flocks that independently — leaving two daemons
    // live at once. Leaving the pidfile in place means every contender
    // opens and flocks the same inode; dropping our fd releases the lock
    // for the next one, which truncates and rewrites the stale PID on
    // start (see the open-then-flock above).
    drop(pid_file); // release flock

    Ok(exit)
}

#[cfg(unix)]
/// Migrate pre-multi-instance service state into the version-keyed
/// layout: `state/services/<name>/{data,tenants.json,…}` becomes
/// `state/services/<name>/<default-version>/…`.
///
/// Idempotent — a service already in the new layout (its contents live
/// under a `<version>/` subdir, so no `data/`/`conf/`/`tenants.json`
/// directly under `<name>/`) is skipped. Best-effort + logged: a
/// migration hiccup must never wedge daemon startup, but it's loud so an
/// operator can intervene. `server` is exempt — it keeps name-only state
/// (it's a shared singleton, not versioned).
fn migrate_legacy_service_state(paths: &Paths) {
    for entry in catalog::CATALOG {
        if entry.name == "server" {
            continue;
        }
        let name_dir = paths.service_name_dir(entry.name);
        // Legacy marker: instance contents sit directly under the name
        // dir. The new layout has none of these directly under <name>/.
        let legacy = name_dir.join("tenants.json").is_file()
            || name_dir.join("data").is_dir()
            || name_dir.join("conf").is_dir();
        if !legacy {
            continue;
        }
        let target = name_dir.join(entry.version);
        if target.exists() {
            continue; // already migrated (or a version dir coexists)
        }
        // Whole-dir shuffle: <name> -> <name>.migrating, recreate empty
        // <name>, then <name>.migrating -> <name>/<version>. Rename is
        // atomic within one parent and avoids moving each child.
        let staging = paths
            .services_dir()
            .join(format!("{}.migrating", entry.name));
        let _ = std::fs::remove_dir_all(&staging); // clear a prior half-run
        if let Err(e) = std::fs::rename(&name_dir, &staging) {
            tracing::warn!(service = entry.name, error = %e, "migrate: staging rename failed");
            continue;
        }
        if let Err(e) = std::fs::create_dir_all(&name_dir) {
            tracing::warn!(service = entry.name, error = %e, "migrate: recreate name dir failed");
            let _ = std::fs::rename(&staging, &name_dir); // rollback
            continue;
        }
        if let Err(e) = std::fs::rename(&staging, &target) {
            tracing::warn!(service = entry.name, error = %e, "migrate: final rename failed");
            continue;
        }
        tracing::info!(
            service = entry.name,
            version = entry.version,
            "migrated legacy service state into version-keyed layout"
        );
    }
}

#[cfg(unix)]
async fn serve(paths: Paths) -> Result<ExitCode> {
    let sock_path = paths.bougied_sock();
    // Remove any stale socket from a previous run that exited
    // abnormally; the kernel doesn't auto-clean unix sockets the way
    // it does abstract ones.
    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path)
        .wrap_err_with(|| format!("binding {}", sock_path.display()))?;
    // Mode 0600: only the owning user may connect. Bougie is
    // per-user, so this is the entire authorization story.
    let perms = std::fs::Permissions::from_mode(0o600);
    std::fs::set_permissions(&sock_path, perms)
        .wrap_err_with(|| format!("chmod 0600 on {}", sock_path.display()))?;
    tracing::info!(socket = %sock_path.display(), "bougied: listening");

    // One-time migration of pre-multi-instance service state into the
    // version-keyed layout. Idempotent; runs before any service work.
    migrate_legacy_service_state(&paths);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let state = Arc::new(DaemonState::new(paths, shutdown_tx.clone()));

    // Reap leftover service cgroups from a previous bougied that died
    // without cleaning up. The flock singleton guarantees we're the only
    // live instance *for this home*, and the reap is scoped to this
    // home's namespaced cgroup dir — concurrent daemons with other
    // `BOUGIE_HOME`s in the same session keep theirs (#456). Done before
    // `restore_services` so re-spawns start from a clean slate. No-op
    // under the process-group backend.
    state.supervisor.lock().await.reap_stale_leaves().await;

    // SIGTERM / SIGINT flip the shutdown flag. The accept loop
    // observes the flag and exits.
    {
        let shutdown_tx = shutdown_tx.clone();
        tokio::spawn(async move {
            shutdown_signal().await;
            let _ = shutdown_tx.send(true);
        });
    }

    // 1-second supervisor tick. Reaps exited children, transitions
    // Running → Failed, and (Phase 5+) fires deadline-driven restarts.
    {
        let supervisor = Arc::clone(&state.supervisor);
        let paths = state.paths.clone();
        let mut tick_rx = shutdown_rx.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        // Reap exited children under the lock, then drive
                        // each due auto-restart off the lock: a service's
                        // health probe runs up to 90s and must not stall
                        // reaping or `status`. Detached (not awaited) so
                        // the ticker keeps reaping every second regardless
                        // of probe latency.
                        let due = supervisor.lock().await.check_all().await;
                        for inst in due {
                            let sup = Arc::clone(&supervisor);
                            tokio::spawn(async move {
                                if let Err(e) =
                                    crate::daemon::supervisor::start_service(&sup, &inst).await
                                {
                                    tracing::warn!(
                                        service = inst.name.as_str(),
                                        version = inst.version.as_str(),
                                        error = %e,
                                        "auto-restart failed; will retry on a later backoff tick"
                                    );
                                    sup.lock().await.note_restart_failure(&inst);
                                }
                            });
                        }

                        // Continuous health: re-probe live services whose
                        // probe is due, off the lock (same discipline as
                        // start — a probe can take seconds). On a sustained
                        // failure the service is torn down + rescheduled,
                        // so a wedged-but-alive process no longer hides as
                        // "Running". See `health::probe` and the
                        // `Supervisor::health_*` methods.
                        let health_due = supervisor.lock().await.health_due();
                        for inst in health_due {
                            let sup = Arc::clone(&supervisor);
                            let paths = paths.clone();
                            tokio::spawn(async move {
                                let ok = crate::daemon::health::probe(&inst.name, &inst.version, &paths)
                                    .await
                                    .is_ok();
                                let outcome = sup.lock().await.record_health(&inst, ok);
                                if outcome == crate::daemon::supervisor::HealthOutcome::Breach {
                                    sup.lock().await.fail_unhealthy(&inst).await;
                                }
                            });
                        }
                    }
                    _ = tick_rx.changed() => {
                        if *tick_rx.borrow() {
                            return;
                        }
                    }
                }
            }
        });
    }

    // Restore the services that were `up` before this daemon (re)started
    // so a restart — version upgrade, crash, or manual bounce — never
    // orphans them. Off the accept loop and best-effort: the daemon
    // serves immediately and services come back as they spin up.
    {
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            restore_services(&state).await;
        });
    }

    accept_loop(listener, Arc::clone(&state), shutdown_rx).await;

    // Drain: stop every running service in reverse start-order so
    // bougied exits with no orphans. Best-effort — surfacing errors
    // here doesn't help anyone since we're already exiting.
    drain(&state).await;

    // Drop our (now-empty) namespaced service-cgroup dir so short-lived
    // homes don't pile empty namespaces into the session scope until
    // logout. rmdir on a non-empty cgroup fails, which is the right
    // outcome if any leaf survived drain — the next startup's
    // `reap_stale_leaves` deals with it instead.
    state.supervisor.lock().await.remove_svc_root();

    Ok(ExitCode::SUCCESS)
}

#[cfg(unix)]
/// Re-spawn the services that were `up` before this daemon (re)started.
///
/// bougied holds its running-set in memory, so a restart — the CLI
/// shutting the old daemon down to autospawn a new one on a version
/// upgrade, a crash, or a manual bounce — would otherwise leave the
/// previously running services orphaned (their babysit children are
/// killed by [`drain`]) with nothing bringing them back. That strands
/// whatever depended on them (e.g. a half-installed Magento mid-recipe).
///
/// The tenant ledger is the persisted record of `up` intent: `bougie up`
/// appends a tenant; `bougie down` removes it and stops the service once
/// the last tenant is gone. So a user-facing service with ≥1 tenant is
/// one the user brought up and never took down — re-spawn it. The work
/// mirrors `dispatch_up`'s idempotent process bring-up (ensure tarball →
/// `pre_start` → `supervisor.start`), minus tenant provisioning (the
/// tenants already exist on disk). Best-effort: failures are logged,
/// never fatal.
async fn restore_services(state: &Arc<DaemonState>) {
    use crate::daemon::{catalog, instance::Instance, provisioners, store_fetch, supervisor};

    let wanted = wanted_services(&state.paths).await;
    if wanted.is_empty() {
        return;
    }
    // Dependency ordering is by service name; a service that's up at two
    // versions (mysql 8.0 + 8.4) shares one ordering slot and both
    // instances spawn under it.
    let mut names: Vec<&'static str> = Vec::new();
    for (name, _) in &wanted {
        if !names.contains(name) {
            names.push(name);
        }
    }
    let order = match supervisor::compute_start_order(&names) {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!(error = %e, "restore: cannot order services; skipping");
            return;
        }
    };
    tracing::info!(
        ?wanted,
        "restore: re-spawning services after daemon (re)start"
    );
    for name in order {
        let Some(entry) = catalog::find(name) else {
            continue;
        };
        // Re-spawn every wanted instance of this service (usually one; two
        // for a multi-version service with tenants on both).
        for (_, version) in wanted.iter().filter(|(n, _)| *n == name) {
            let inst = Instance::new(entry.name, version);
            if let Err(e) =
                store_fetch::ensure_tarball(&state.paths, entry, version.clone(), None, None).await
            {
                tracing::warn!(service = name, version = %version, error = format!("{e:#}"), "restore: tarball fetch");
                continue;
            }
            if let Err(e) = provisioners::pre_start(entry, &state.paths, version).await {
                tracing::warn!(service = name, version = %version, error = %e, "restore: pre_start");
                continue;
            }
            match supervisor::start_service(&state.supervisor, &inst).await {
                Ok(true) => {
                    tracing::info!(service = name, version = %version, "restore: re-spawned")
                }
                Ok(false) => {}
                Err(e) => {
                    tracing::warn!(service = name, version = %version, error = %e, "restore: start")
                }
            }
        }
    }
}

#[cfg(unix)]
/// User-facing catalog instances that still have ≥1 provisioned tenant —
/// the set the user has `up` and not `down`, as `(name, version)` pairs.
/// Scans every version's ledger so a multi-version service resurfaces all
/// its live instances after a daemon restart. See [`restore_services`].
async fn wanted_services(paths: &Paths) -> Vec<(&'static str, String)> {
    use crate::daemon::{catalog, tenants};

    let mut wanted = Vec::new();
    for entry in catalog::CATALOG {
        if !entry.user_facing {
            continue;
        }
        // `server` is a name-only singleton (see `Paths::service_dir`): all
        // versions collapse onto one state tree and one name-only tenant
        // ledger, so it must resolve to exactly ONE instance, keyed by the
        // catalog default version — the same id `service.up`/`bougie server`
        // use. Scanning `instance_versions` for it can yield a spurious
        // second entry: the "" from the name-only ledger *plus* a stray
        // `<version>/` dir a pre-name-only bougie wrote and the migration
        // deliberately leaves untouched. Two `(name, version)` pairs → two
        // InstanceIds → `restore_services` spawns the server twice, the
        // second relocating onto a fallback port (the duplicate-server /
        // moved-port bug on upgrade). Collapse to the canonical instance.
        if entry.name == "server" {
            let v = catalog::default_version("server");
            let n = tenants::load_all(&paths.service_tenants("server", v))
                .await
                .map_or(0, |t| t.len());
            if n > 0 {
                wanted.push(("server", v.to_string()));
            }
            continue;
        }
        for version in tenants::instance_versions(&paths.service_name_dir(entry.name)) {
            let tenants_path = paths.service_tenants(entry.name, &version);
            let n = tenants::load_all(&tenants_path)
                .await
                .map_or(0, |v| v.len());
            if n > 0 {
                wanted.push((entry.name, version));
            }
        }
    }
    wanted
}

#[cfg(unix)]
async fn drain(state: &Arc<DaemonState>) {
    use crate::daemon::{instance::Instance, supervisor::ServiceState};
    let running: Vec<Instance> = {
        let sup = state.supervisor.lock().await;
        sup.snapshot()
            .into_iter()
            .filter(|s| {
                matches!(
                    s.state,
                    ServiceState::Running
                        | ServiceState::Unhealthy
                        | ServiceState::HealthChecking
                        | ServiceState::Starting
                )
            })
            // The snapshot carries each instance's `(name, version)`, so
            // stop by the same identity it was spawned under.
            .map(|s| Instance::new(s.name, s.version))
            .collect()
    };
    for inst in running.iter().rev() {
        let mut sup = state.supervisor.lock().await;
        let _ = sup.stop(inst).await;
    }
}

#[cfg(unix)]
async fn accept_loop(
    listener: UnixListener,
    state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            // shutdown wins — drain immediately
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    tracing::info!("bougied: shutdown signaled, exiting accept loop");
                    return;
                }
            }
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, _addr)) => {
                        let state = Arc::clone(&state);
                        tokio::spawn(async move {
                            ipc::handle_connection(stream, state).await;
                        });
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "bougied: accept failed");
                        // Brief back-off: a persistent EAGAIN would
                        // otherwise pin a CPU here.
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }
                }
            }
        }
    }
}

#[cfg(unix)]
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut sigint = signal(SignalKind::interrupt()).expect("install SIGINT handler");
    let mut sigterm = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    tokio::select! {
        _ = sigint.recv() => tracing::info!("bougied: SIGINT received"),
        _ = sigterm.recv() => tracing::info!("bougied: SIGTERM received"),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::daemon::catalog;
    use crate::daemon::tenants::{self, Tenant};

    #[tokio::test]
    async fn wanted_services_tracks_tenanted_user_facing_services() {
        let home = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path().to_path_buf(), cache.path().to_path_buf());

        // Fresh state: nothing provisioned → nothing to restore.
        assert!(wanted_services(&paths).await.is_empty());

        // Provision a tenant for the first user-facing service (as
        // `bougie up` would). It should now be in the restore set.
        let svc = catalog::CATALOG
            .iter()
            .find(|e| e.user_facing)
            .expect("a user-facing service in the catalog")
            .name;
        let tenants_path = paths.service_tenants(svc, crate::daemon::catalog::default_version(svc));
        std::fs::create_dir_all(tenants_path.parent().unwrap()).unwrap();
        tenants::append(&tenants_path, &Tenant::new("acme", "/tmp/acme"))
            .await
            .unwrap();

        let wanted = wanted_services(&paths).await;
        assert!(
            wanted
                .iter()
                .any(|(n, v)| *n == svc && v == catalog::default_version(svc)),
            "expected {svc}@{} in {wanted:?}",
            catalog::default_version(svc)
        );
    }

    /// Regression: `server` is a name-only singleton. If its state dir holds
    /// both the canonical name-only ledger *and* a stray `<version>/` ledger
    /// (left by a pre-name-only bougie, which the startup migration
    /// deliberately doesn't touch), `wanted_services` must still yield
    /// exactly ONE server instance, keyed by the catalog default version.
    /// Before the collapse this returned two `(name, version)` pairs, so
    /// `restore_services` spawned the server twice and the second relocated
    /// onto a fallback port — the duplicate-server / moved-port bug seen on
    /// upgrade.
    #[tokio::test]
    async fn wanted_services_collapses_server_to_a_single_instance() {
        let home = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path().to_path_buf(), cache.path().to_path_buf());

        let default_v = catalog::default_version("server");

        // Canonical name-only ledger (what current `service.up` writes; the
        // version arg collapses away for the name-only server).
        let name_only = paths.service_tenants("server", default_v);
        std::fs::create_dir_all(name_only.parent().unwrap()).unwrap();
        tenants::append(&name_only, &Tenant::new("acme", "/tmp/acme"))
            .await
            .unwrap();

        // Stray version-keyed ledger from an older on-disk layout: a
        // `<version>/tenants.json` under the same name-only service dir —
        // exactly what makes `instance_versions` report a second entry.
        let stray = paths.service_name_dir("server").join("0.40.0");
        std::fs::create_dir_all(&stray).unwrap();
        tenants::append(
            &stray.join("tenants.json"),
            &Tenant::new("acme", "/tmp/acme"),
        )
        .await
        .unwrap();

        // Precondition: the raw scan really does see two versions here — the
        // divergence the collapse defends against.
        let raw = tenants::instance_versions(&paths.service_name_dir("server"));
        assert!(
            raw.len() >= 2,
            "test precondition: expected ≥2 raw server versions, got {raw:?}"
        );

        let wanted = wanted_services(&paths).await;
        let servers: Vec<_> = wanted.iter().filter(|(n, _)| *n == "server").collect();
        assert_eq!(
            servers.len(),
            1,
            "server must collapse to a single instance, got {servers:?}"
        );
        assert_eq!(
            servers[0].1, default_v,
            "the server instance must key on the catalog default version"
        );
    }

    #[test]
    fn migration_moves_legacy_state_into_version_dir_and_is_idempotent() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path().to_path_buf(), home.path().join("cache"));
        // Legacy layout: instance contents directly under services/redis/.
        let legacy = paths.service_name_dir("redis");
        std::fs::create_dir_all(legacy.join("data")).unwrap();
        std::fs::write(legacy.join("tenants.json"), "{}\n").unwrap();

        migrate_legacy_service_state(&paths);

        let v = catalog::default_version("redis");
        assert!(
            paths.service_tenants("redis", v).is_file(),
            "ledger moved under the version dir"
        );
        assert!(paths.service_data("redis", v).is_dir(), "data moved too");
        assert!(
            !legacy.join("tenants.json").exists(),
            "nothing left at the legacy depth"
        );

        // Idempotent — a second run is a no-op (target already exists).
        migrate_legacy_service_state(&paths);
        assert!(paths.service_tenants("redis", v).is_file());
    }

    #[test]
    fn migration_leaves_a_versioned_layout_untouched() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path().to_path_buf(), home.path().join("cache"));
        let v = catalog::default_version("mariadb");
        // Already version-keyed — no legacy marker directly under <name>/.
        std::fs::create_dir_all(paths.service_data("mariadb", v)).unwrap();
        std::fs::write(paths.service_tenants("mariadb", v), "{}\n").unwrap();

        migrate_legacy_service_state(&paths);

        assert!(paths.service_tenants("mariadb", v).is_file());
        assert!(
            !paths
                .service_name_dir("mariadb")
                .join("tenants.json")
                .exists(),
            "no ledger conjured at the legacy depth"
        );
    }
}
