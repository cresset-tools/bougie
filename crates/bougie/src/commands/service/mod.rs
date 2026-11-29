//! `bougie service …` — the client-side subcommands.
//!
//! Most of this surface is a thin IPC client over `bougied`. The
//! offline subcommands (`catalog`, `add`, `remove`, `list`) need no
//! running daemon.
//!
//! On Windows only `client` and `daemon` build: bougied runs there and
//! answers the daemon-level methods, but supervises no services yet, so
//! the rest of the surface stays Unix-only.

pub mod client;
pub mod daemon;

#[cfg(unix)]
pub mod add;
#[cfg(unix)]
pub mod catalog;
#[cfg(unix)]
pub mod config_mut;
#[cfg(unix)]
pub mod credentials;
#[cfg(unix)]
pub mod down;
#[cfg(unix)]
pub mod exec;
#[cfg(unix)]
pub mod ide;
#[cfg(unix)]
pub mod list;
#[cfg(unix)]
pub mod logs;
#[cfg(unix)]
pub mod projects;
#[cfg(unix)]
pub mod remove;
#[cfg(unix)]
pub mod restart;
#[cfg(unix)]
pub mod status;
#[cfg(unix)]
pub mod up;
#[cfg(unix)]
pub mod upgrade;

/// Bridge for `bougie-recipe`'s `set_service_env_provider` hook:
/// fetches the `BOUGIE_SERVICE_*` env for `project` from a running
/// `bougied`. Returns empty when bougied is down or the project has
/// no managed services — recipe steps run unenriched in that case.
#[cfg(unix)]
pub fn recipe_env_for_project(project: &std::path::Path) -> Vec<(String, String)> {
    use serde::Deserialize;
    #[derive(Deserialize)]
    struct EnvReply {
        #[serde(default)]
        vars: std::collections::BTreeMap<String, serde_json::Value>,
    }
    let Ok(paths) = bougie_paths::Paths::from_env() else {
        return Vec::new();
    };
    if !client::daemon_present(&paths) {
        return Vec::new();
    }
    let args = serde_json::json!({"project": project});
    match client::call::<EnvReply>(&paths, "service.env", args) {
        Ok(r) => r
            .vars
            .into_iter()
            .map(|(k, v)| {
                let s = match v {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                };
                (k, s)
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}
