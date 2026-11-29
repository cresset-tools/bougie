//! `bougied` on Windows: the daemon-level surface over a named pipe.
//!
//! The Unix daemon (`super::run`) also supervises services. Windows has
//! no supervisor yet (that needs Job Objects in place of process groups
//! and babysit), so this runtime only listens, answers the daemon-level
//! methods (`status`, `daemon.version`, `daemon.shutdown`, `catalog`),
//! and refuses `service.*` with `service_unsupported_on_windows` (see
//! `ipc::dispatch`).
//!
//! Differences from the Unix runtime, and why:
//!
//! - **Transport.** A named pipe, `Paths::bougied_pipe_name`, instead of
//!   `bougied.sock`. tokio's `NamedPipeServer` is one connection per
//!   instance, so the accept loop creates the next instance *before*
//!   handing the connected one off. Otherwise a client arriving in the
//!   gap gets "pipe not found" and concludes no daemon is running.
//! - **Singleton.** `first_pipe_instance(true)` makes a second daemon's
//!   pipe creation fail, and an exclusive lock on `bougied.lock` backs it
//!   up. The lock is on its own file, not the pid file, because Windows
//!   file locks are mandatory: locking `bougied.pid` would stop
//!   `bougie service daemon status` from reading it.
//! - **Detaching.** There is no `setsid`. The CLI spawns us with
//!   `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`, so we have a hidden
//!   console and Ctrl-C in the spawning terminal never reaches us.
//!   `daemon.shutdown` is the normal way to stop; Ctrl-C still works when
//!   `bougied` runs in the foreground (`bougie __bougied`), for debugging.
//! - **Access.** The pipe rejects remote clients. Its default DACL also
//!   lets other local users open it read-only; they can't send a request
//!   (no write access), and `ipc::handle_connection`'s request-read
//!   timeout stops an idle open from pinning an instance. A tighter DACL
//!   needs `unsafe` Win32 calls and is left for a later change.

use super::ipc;
use super::state::DaemonState;
use bougie_paths::Paths;
use eyre::{Result, WrapErr};
use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::watch;

/// Entry point for the `bougied` role on Windows. Called from
/// `shim::exec` when bougie is started as `bougie __bougied`.
pub fn run(paths: Paths) -> Result<ExitCode> {
    std::fs::create_dir_all(paths.state())
        .wrap_err_with(|| format!("creating {}", paths.state().display()))?;
    // Same reason as on Unix: don't pin whatever directory the spawning
    // CLI ran from (which would also stop it from being deleted).
    std::env::set_current_dir(paths.state())
        .wrap_err_with(|| format!("anchoring daemon cwd to {}", paths.state().display()))?;

    let lock_path = paths.bougied_lock();
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .wrap_err_with(|| format!("opening {}", lock_path.display()))?;
    lock.try_lock().map_err(|e| {
        eyre::eyre!(
            "another bougied is already running (could not lock {}: {e})",
            lock_path.display()
        )
    })?;

    // Unlocked, so `service daemon status` can read it while we run.
    let pid_path = paths.bougied_pid();
    if let Ok(mut f) = std::fs::File::create(&pid_path) {
        let _ = writeln!(f, "{}", std::process::id());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("bougied")
        .build()
        .wrap_err("building tokio runtime")?;
    let exit = rt.block_on(serve(paths));

    // The pid file is left in place, as on Unix; the next daemon
    // overwrites it. Dropping the handle releases the lock.
    drop(lock);
    exit
}

async fn serve(paths: Paths) -> Result<ExitCode> {
    let pipe_name = paths.bougied_pipe_name();
    let first = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&pipe_name)
        .wrap_err_with(|| format!("creating named pipe {pipe_name}"))?;
    tracing::info!(pipe = %pipe_name, "bougied: listening");

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let state = Arc::new(DaemonState::new(paths, shutdown_tx.clone()));

    // Only fires when bougied runs attached to a console in its own
    // process group, i.e. started by hand for debugging. A CLI-spawned
    // daemon is stopped with `daemon.shutdown`.
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            tracing::info!("bougied: Ctrl-C received");
            let _ = shutdown_tx.send(true);
        }
    });

    accept_loop(first, &pipe_name, state, shutdown_rx).await;
    tracing::info!("bougied: exiting");
    Ok(ExitCode::SUCCESS)
}

async fn accept_loop(
    first: NamedPipeServer,
    pipe_name: &str,
    state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut server = first;
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    tracing::info!("bougied: shutdown signaled, exiting accept loop");
                    return;
                }
            }
            res = server.connect() => {
                // Create the next instance first, so there is never a
                // moment with no listening instance (see module docs).
                let next = match ServerOptions::new()
                    .reject_remote_clients(true)
                    .create(pipe_name)
                {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::error!(error = %e, "bougied: creating next pipe instance failed");
                        return;
                    }
                };
                let connected = std::mem::replace(&mut server, next);
                match res {
                    Ok(()) => {
                        let state = Arc::clone(&state);
                        tokio::spawn(async move {
                            ipc::handle_connection(connected, state).await;
                        });
                    }
                    Err(e) => {
                        // A client that connected and vanished; drop the
                        // instance and keep serving on the new one.
                        tracing::warn!(error = %e, "bougied: pipe connect failed");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        }
    }
}
