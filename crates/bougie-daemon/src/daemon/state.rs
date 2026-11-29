//! Shared daemon state. Carries the shutdown channel + the
//! service-supervisor handle so every IPC connection can drive the
//! supervisor without re-resolving paths.
//!
//! The supervisor is Unix-only (it spawns through `bougie-babysit` and
//! `sandbox-run`), so on Windows the state holds just the paths and the
//! shutdown channel.

use super::ipc::ShutdownTx;
#[cfg(unix)]
use super::supervisor::{Shared as SupervisorHandle, Supervisor};
use bougie_paths::Paths;
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use tokio::sync::Mutex;

/// Long-lived state shared by every accepted IPC connection.
#[derive(Debug)]
pub struct DaemonState {
    pub paths: Paths,
    pub shutdown_tx: ShutdownTx,
    #[cfg(unix)]
    pub supervisor: SupervisorHandle,
}

impl DaemonState {
    pub fn new(paths: Paths, shutdown_tx: ShutdownTx) -> Self {
        #[cfg(unix)]
        let supervisor = Arc::new(Mutex::new(Supervisor::new(paths.clone())));
        Self {
            paths,
            shutdown_tx,
            #[cfg(unix)]
            supervisor,
        }
    }
}
