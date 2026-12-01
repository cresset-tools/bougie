//! Shared filesystem-watch state.
//!
//! Two consumers mutate this concurrently:
//!
//! - [`super::watcher::start`] arms the initial conf.d / composer.json
//!   / bougie.toml / composer.lock watches and runs the dispatch loop
//!   that translates notify events into `ChangeKind` routings.
//! - [`super::autoloader_manager::AutoloaderManager`] arms additional
//!   per-project user-code roots dynamically on Cold → Warming. The
//!   ordering invariant ("watcher armed before scan starts") requires
//!   the manager to extend this map *before* spawning its bootstrap
//!   task.
//!
//! The notify callback runs on its own thread and consults the
//! `path_map` synchronously; we use `std::sync::RwLock` so reads from
//! the callback don't block on the tokio-side mutators (writes are
//! infrequent — one per Cold→Warming transition).

use notify::{RecursiveMode, Watcher as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex as StdMutex, RwLock};

/// A user-code scan root the manager tracks. Newtype around
/// `PathBuf` so the `classify` lookup table can distinguish it from
/// the project-root entry (which would otherwise be a longer-prefix
/// match for paths under the project that aren't autoload-relevant).
///
/// `armed` records whether an OS-level recursive watch is currently
/// attached. A root that doesn't exist yet (e.g. Magento's
/// `generated/code` before the first compile, or after a `cache:clean`
/// wipes the whole `generated/` tree) is still *recorded* — so
/// `classify` can match ancestor/descendant events against it — but
/// left unarmed until the directory appears. [`resync_user_code_arming`]
/// flips the bit and attaches/detaches the watch as the directory winks
/// in and out.
///
/// [`resync_user_code_arming`]: WatchRegistry::resync_user_code_arming
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserCodeRoot {
    pub project: PathBuf,
    pub root: PathBuf,
    pub armed: bool,
}

/// Every prefix the dispatch loop's `classify` consults to label
/// incoming events. Walk longest-prefix first — `<project>/vendor/bougie/
/// conf.d/` wins over `<project>/` when both match.
#[derive(Debug, Default)]
pub struct PathMap {
    pub confd: Vec<(PathBuf, PathBuf)>, // (prefix, project)
    pub version_input: Vec<PathBuf>,    // project root (filtered by basename)
    pub user_code: Vec<UserCodeRoot>,
}

impl PathMap {
    pub fn push_confd(&mut self, prefix: PathBuf, project: PathBuf) {
        self.confd.push((prefix, project));
    }
    pub fn push_version_input(&mut self, project: PathBuf) {
        self.version_input.push(project);
    }
    pub fn push_user_code_root(&mut self, project: PathBuf, root: PathBuf, armed: bool) {
        self.user_code.push(UserCodeRoot {
            project,
            root,
            armed,
        });
    }
    pub fn contains_user_code_root(&self, root: &Path) -> bool {
        self.user_code.iter().any(|u| u.root == root)
    }
    /// Whether the static (conf.d / version-input) watches for
    /// `project` have already been recorded.
    pub fn contains_project(&self, project: &Path) -> bool {
        self.version_input.iter().any(|p| p == project)
            || self.confd.iter().any(|(_, p)| p == project)
    }
}

/// Shared registry. Cloned (as an `Arc`) into both the watcher
/// dispatch loop and the autoloader manager so they observe the same
/// path map.
///
/// The notify watcher itself is wrapped in an `Option` so the
/// registry can be constructed *before* the watcher exists: the
/// callback closure handed to `notify::recommended_watcher` needs an
/// `Arc<WatchRegistry>` to consult `path_map`, but the watcher
/// can't exist until the callback is built. The startup sequence is:
///
/// 1. `WatchRegistry::new()` — both fields empty.
/// 2. Build `notify::recommended_watcher(|ev| consult registry)`.
/// 3. `registry.install_watcher(watcher)` — registry is fully populated.
/// 4. `arm_user_code_roots` becomes callable from the manager.
pub struct WatchRegistry {
    /// The notify watcher. `notify::RecommendedWatcher` is `Send` but
    /// its `watch` method is sync; we use a plain `std::sync::Mutex`.
    pub(crate) watcher: StdMutex<Option<notify::RecommendedWatcher>>,
    ///
    /// **Never hold this lock across a notify `watch` / `unwatch`.**
    /// Those calls hand the request to notify's event-loop thread and
    /// block until it answers, and that same thread runs
    /// `watcher::start`'s event callback, which takes this lock for
    /// reading. Holding it for writing across the call while the loop
    /// sits in the callback deadlocks both threads for good — and the
    /// autoloader slot the caller holds with them, so every later request
    /// to the project hangs (re-arming `generated/code` during
    /// `setup:di:compile`'s burst of events did exactly that). The
    /// `watcher` mutex is safe to hold across the call, since the
    /// callback never takes it, and it is what serialises arming.
    pub(crate) path_map: RwLock<PathMap>,
}

impl Default for WatchRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchRegistry {
    pub fn new() -> Self {
        Self {
            watcher: StdMutex::new(None),
            path_map: RwLock::new(PathMap::default()),
        }
    }

    /// Install the notify watcher once it's been constructed. Called
    /// from [`super::watcher::start`] after the initial static watches
    /// are armed; this hands ownership of the OS resources into the
    /// registry so subsequent `arm_user_code_roots` calls extend the
    /// same watcher.
    ///
    /// # Panics
    ///
    /// Panics if the watcher mutex is poisoned — i.e. a previous
    /// holder panicked.
    pub fn install_watcher(&self, watcher: notify::RecommendedWatcher) {
        *self.watcher.lock().expect("notify watcher poisoned") = Some(watcher);
    }

    /// Arm a project's user-code roots with the notify watcher and
    /// record them in the path map. Idempotent per `(project, root)`
    /// pair so a Lockfile re-bootstrap can call this without
    /// double-watching directories that were already armed.
    ///
    /// # Panics
    ///
    /// Panics if either the watcher mutex or the path-map `RwLock`
    /// is poisoned — i.e. a previous holder panicked. Bougie treats
    /// lock poisoning as unrecoverable since recovering would mean
    /// running with possibly-torn state.
    pub fn arm_user_code_roots(&self, project: &Path, roots: &[PathBuf]) -> notify::Result<()> {
        // Lock order: watcher, then (briefly) path map. The watcher guard
        // serialises every arming call, so the map can't change under us
        // between the snapshot and the record below; the map lock is never
        // held across a `watch` — see the `path_map` field.
        let mut watcher_guard = self.watcher.lock().expect("notify watcher poisoned");
        let new_roots: Vec<&PathBuf> = {
            let map = self.path_map.read().expect("path map poisoned");
            roots
                .iter()
                .filter(|r| !map.contains_user_code_root(r))
                .collect()
        };
        for root in new_roots {
            // Record every root, even one that doesn't exist yet, so
            // `classify` can match ancestor/descendant events against it
            // (e.g. Magento's `generated/code` before the first compile).
            // Only attach an OS watch when the directory exists; absent
            // roots stay unarmed and get armed later by
            // `resync_user_code_arming` once they appear. Tests construct
            // a registry without a real watcher (`watcher_guard` is None)
            // and drive FS events synthetically — record but leave unarmed.
            let armed = match watcher_guard.as_mut() {
                Some(watcher) if root.is_dir() => {
                    watcher.watch(root, RecursiveMode::Recursive)?;
                    true
                }
                _ => false,
            };
            self.path_map
                .write()
                .expect("path map poisoned")
                .push_user_code_root(project.to_path_buf(), root.clone(), armed);
        }
        Ok(())
    }

    /// Arm the static per-project watches — the conf.d prefixes
    /// (recursive) and the project root (non-recursive, for
    /// composer.json / bougie.toml / composer.lock) — and record them
    /// in the path map. Called from [`super::watcher::start`] for
    /// every project in `server.toml` at boot, and from the control
    /// socket's `reload-config` handler for projects that enter the
    /// host map while the server is running. Without the latter, a
    /// project registered mid-run would never get its conf.d /
    /// composer.json edits picked up — `bougie ext add` after
    /// `bougie server` would leave the running pool on the old
    /// extension set until it idled out.
    ///
    /// Idempotent per project: an already-recorded project returns an
    /// empty vec. conf.d prefixes that don't exist are skipped, same
    /// as at boot (`conf.d-local/` only appears on the first local
    /// `.so` install). A registry without an installed watcher (tests,
    /// or a server whose watcher failed to start) records paths
    /// without attaching OS watches.
    ///
    /// Returns the paths newly watched.
    ///
    /// # Panics
    ///
    /// Panics if the watcher mutex or the path-map `RwLock` is
    /// poisoned — i.e. a previous holder panicked.
    pub fn arm_project_watches(&self, project: &Path, confd_dirs: &[PathBuf]) -> Vec<PathBuf> {
        // Watcher first, path map only briefly and never across a
        // `watch` (see the `path_map` field).
        let mut watcher_guard = self.watcher.lock().expect("notify watcher poisoned");
        if self
            .path_map
            .read()
            .expect("path map poisoned")
            .contains_project(project)
        {
            return Vec::new();
        }
        let mut confd_watched: Vec<PathBuf> = Vec::new();
        for sub in confd_dirs {
            if !sub.is_dir() {
                continue;
            }
            if let Some(w) = watcher_guard.as_mut()
                && let Err(e) = w.watch(sub, RecursiveMode::Recursive)
            {
                eprintln!("bougie server: failed to watch {}: {e}", sub.display());
                continue;
            }
            confd_watched.push(sub.clone());
        }
        // Parent of composer.json / bougie.toml / composer.lock so
        // editors' write-and-rename doesn't invalidate the watch.
        let root_watch = match watcher_guard.as_mut() {
            Some(w) => match w.watch(project, RecursiveMode::NonRecursive) {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("bougie server: failed to watch {}: {e}", project.display());
                    false
                }
            },
            None => true,
        };
        let mut map = self.path_map.write().expect("path map poisoned");
        for sub in &confd_watched {
            map.push_confd(sub.clone(), project.to_path_buf());
        }
        let mut watched = confd_watched;
        if root_watch {
            map.push_version_input(project.to_path_buf());
            watched.push(project.to_path_buf());
        }
        watched
    }

    /// Re-evaluate every recorded user-code root for `project` against
    /// the current on-disk state, attaching a recursive watch to roots
    /// that have just appeared and detaching the watch from roots whose
    /// directory has vanished. Returns the roots whose armed state
    /// flipped — the caller (the autoloader manager) reconciles each via
    /// [`Autoloader::rescan_root`] so a freshly-created `generated/code`
    /// is scanned in (and a wiped one pruned) regardless of which leaf
    /// events the watcher delivered.
    ///
    /// Cheap (a handful of `is_dir` probes per project) and idempotent,
    /// so the manager can call it on every user-code batch.
    ///
    /// [`Autoloader::rescan_root`]: composer_autoload::Autoloader::rescan_root
    ///
    /// # Panics
    ///
    /// Panics if the watcher mutex or the path-map `RwLock` is poisoned.
    pub fn resync_user_code_arming(&self, project: &Path) -> Vec<PathBuf> {
        // Watcher first, path map only briefly and never across a
        // `watch` / `unwatch` (see the `path_map` field).
        let mut watcher_guard = self.watcher.lock().expect("notify watcher poisoned");
        let candidates: Vec<(PathBuf, bool)> = self
            .path_map
            .read()
            .expect("path map poisoned")
            .user_code
            .iter()
            .filter(|u| u.project == project)
            .map(|u| (u.root.clone(), u.armed))
            .collect();
        let mut flipped: Vec<(PathBuf, bool)> = Vec::new();
        for (root, armed) in candidates {
            let exists = root.is_dir();
            if exists && !armed {
                if let Some(watcher) = watcher_guard.as_mut()
                    && let Err(e) = watcher.watch(&root, RecursiveMode::Recursive)
                {
                    eprintln!(
                        "bougie server: failed to (re)arm watch on {}: {e}",
                        root.display()
                    );
                    continue;
                }
                flipped.push((root, true));
            } else if !exists && armed {
                // The tree was removed out-of-band. The OS watch may
                // already be gone (inotify drops it on delete); unwatch
                // is best-effort so a recreate re-arms cleanly.
                if let Some(watcher) = watcher_guard.as_mut() {
                    let _ = watcher.unwatch(&root);
                }
                flipped.push((root, false));
            }
        }
        if !flipped.is_empty() {
            let mut map = self.path_map.write().expect("path map poisoned");
            for (root, now_armed) in &flipped {
                for u in map
                    .user_code
                    .iter_mut()
                    .filter(|u| u.project == project && u.root == *root)
                {
                    u.armed = *now_armed;
                }
            }
        }
        flipped.into_iter().map(|(root, _)| root).collect()
    }

    /// Snapshot view for the dispatch loop's `classify`. Returns a
    /// read guard; callers should drop it promptly so concurrent
    /// `arm_user_code_roots` writers don't starve.
    ///
    /// # Panics
    ///
    /// Panics if the path-map `RwLock` is poisoned (see
    /// [`Self::arm_user_code_roots`] for the rationale).
    pub fn path_map(&self) -> std::sync::RwLockReadGuard<'_, PathMap> {
        self.path_map.read().expect("path map poisoned")
    }
}

impl std::fmt::Debug for WatchRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchRegistry").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arm_project_watches_records_existing_confd_and_root() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("myapp");
        let confd = project.join("vendor/bougie/conf.d");
        std::fs::create_dir_all(&confd).unwrap();
        let missing = project.join("vendor/bougie/conf.d-debug");

        let reg = WatchRegistry::new();
        let armed = reg.arm_project_watches(&project, &[confd.clone(), missing.clone()]);
        assert!(armed.contains(&confd));
        assert!(armed.contains(&project));
        assert!(!armed.contains(&missing));

        let map = reg.path_map();
        assert!(
            map.confd
                .iter()
                .any(|(p, proj)| p == &confd && proj == &project)
        );
        assert!(!map.confd.iter().any(|(p, _)| p == &missing));
        assert!(map.version_input.contains(&project));
        assert!(map.contains_project(&project));
    }

    /// Drive a real notify watcher whose callback reads the path map the
    /// way `watcher::start`'s does, park the event-loop thread inside
    /// that callback, then run `arm` on another thread. notify's
    /// `watch`/`unwatch` block until the event-loop thread acknowledges
    /// them, so an `arm` that holds the path-map write lock across the
    /// call deadlocks: the loop waits for the read lock, the arm waits
    /// for the loop. That wedged `bougie server` for good whenever
    /// `setup:di:compile` recreated `generated/code` during a burst of
    /// events — every later request queued behind the project's
    /// autoloader slot. Returns `arm`'s result, or panics after 10s.
    fn arm_while_callback_is_running<T, F>(arm: F) -> T
    where
        T: Send + 'static,
        F: FnOnce(&WatchRegistry, &Path) -> T + Send + 'static,
    {
        use std::sync::{Arc, mpsc};
        use std::time::Duration;

        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().canonicalize().unwrap().join("myapp");
        let src = project.join("src");
        std::fs::create_dir_all(&src).unwrap();

        let reg = Arc::new(WatchRegistry::new());
        let (entered_tx, entered_rx) = mpsc::channel::<()>();
        let reg_for_cb = Arc::clone(&reg);
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if res.is_err() {
                return;
            }
            let _ = entered_tx.send(());
            // Stay inside the callback long enough for `arm` to start,
            // then read the map like the production callback does.
            std::thread::sleep(Duration::from_millis(300));
            drop(reg_for_cb.path_map());
        })
        .unwrap();
        reg.install_watcher(watcher);
        reg.arm_user_code_roots(&project, std::slice::from_ref(&src))
            .unwrap();

        std::fs::write(src.join("A.php"), "<?php\n").unwrap();
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("notify callback never ran");

        let (done_tx, done_rx) = mpsc::channel();
        let reg_for_arm = Arc::clone(&reg);
        let project_for_arm = project.clone();
        std::thread::spawn(move || {
            let _ = done_tx.send(arm(&reg_for_arm, &project_for_arm));
        });
        let out = done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("arming deadlocked against the notify event-loop thread");
        drop(tmp);
        out
    }

    #[test]
    fn resync_rearm_does_not_deadlock_with_event_callback() {
        let flipped = arm_while_callback_is_running(|reg, project| {
            let root = project.join("generated/code");
            reg.arm_user_code_roots(project, std::slice::from_ref(&root))
                .unwrap();
            assert!(
                !reg.path_map()
                    .user_code
                    .iter()
                    .any(|u| u.root == root && u.armed)
            );
            std::fs::create_dir_all(&root).unwrap();
            let flipped = reg.resync_user_code_arming(project);
            (flipped, root)
        });
        assert_eq!(flipped.0, vec![flipped.1]);
    }

    #[test]
    fn resync_unarm_does_not_deadlock_with_event_callback() {
        let flipped = arm_while_callback_is_running(|reg, project| {
            std::fs::remove_dir_all(project.join("src")).unwrap();
            reg.resync_user_code_arming(project)
        });
        assert_eq!(flipped.len(), 1);
    }

    #[test]
    fn arm_user_code_roots_does_not_deadlock_with_event_callback() {
        arm_while_callback_is_running(|reg, project| {
            let lib = project.join("lib");
            std::fs::create_dir_all(&lib).unwrap();
            reg.arm_user_code_roots(project, std::slice::from_ref(&lib))
                .unwrap();
            assert!(
                reg.path_map()
                    .user_code
                    .iter()
                    .any(|u| u.root == lib && u.armed)
            );
        });
    }

    #[test]
    fn arm_project_watches_does_not_deadlock_with_event_callback() {
        let watched = arm_while_callback_is_running(|reg, project| {
            let confd = project.join("vendor/bougie/conf.d");
            std::fs::create_dir_all(&confd).unwrap();
            reg.arm_project_watches(project, &[confd])
        });
        assert_eq!(watched.len(), 2);
    }

    #[test]
    fn arm_project_watches_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("myapp");
        let confd = project.join("vendor/bougie/conf.d");
        std::fs::create_dir_all(&confd).unwrap();

        let reg = WatchRegistry::new();
        assert!(
            !reg.arm_project_watches(&project, std::slice::from_ref(&confd))
                .is_empty()
        );
        assert!(
            reg.arm_project_watches(&project, std::slice::from_ref(&confd))
                .is_empty()
        );

        let map = reg.path_map();
        assert_eq!(map.confd.iter().filter(|(_, p)| p == &project).count(), 1);
        assert_eq!(
            map.version_input.iter().filter(|p| *p == &project).count(),
            1
        );
    }
}
