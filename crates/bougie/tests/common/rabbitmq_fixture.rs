//! Real-rabbitmq test fixture.
//!
//! Installs the catalog's default rabbitmq (4.2.9) the way bougied does —
//! through `store_fetch::ensure_tarball` against the live bougie index —
//! so the fixture resolves the same tags a user's `bougie start` does.
//! That matters: rabbitmq no longer bundles Erlang. Its manifest pins
//! `erlang-27.3.4.20` under `requires_tools[]`, which the installer lays
//! down as its own store entry (plus that entry's closure peers) and
//! links into `store/rabbitmq-4.2.9/erlang`. A fixture that unpacked one
//! hand-picked blob could not reproduce that layout, and — the reason it
//! was rewritten — kept passing after the index stopped serving the
//! version the catalog pinned.
//!
//! The install happens once per test process into a shared home under
//! `$HOME/.cache/bougie-test-fixtures/` (reused across runs), and each
//! test gets a copy of its `store/` entries, so the ~47 MB download
//! isn't repeated per test.

#![allow(dead_code)]

use bougie_daemon::daemon::catalog;
use bougie_daemon::daemon::store_fetch;
use bougie_paths::Paths;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Catalog version + tarball name. Must match `daemon::catalog`'s
/// rabbitmq default exactly so the supervisor's `binary_path` resolver
/// lands on the installed directory.
pub const RABBITMQ_VERSION: &str = "4.2.9";
pub const RABBITMQ_TARBALL: &str = "rabbitmq-4.2.9";

pub fn install_into(bougie_home: &Path) {
    let shared_store = shared_store();
    let store = bougie_home.join("store");
    fs::create_dir_all(&store).expect("mkdir test store");
    for entry in fs::read_dir(shared_store).expect("reading shared fixture store") {
        let entry = entry.expect("shared store entry");
        let copy = store.join(entry.file_name());
        if copy.symlink_metadata().is_ok() {
            continue;
        }
        // A real copy, not a symlink into the shared home: with store
        // entries resolving outside the test's BOUGIE_HOME, babysit
        // failed to start rabbitmq (the service sandbox is scoped to the
        // home). `cp -a` keeps the relative `erlang` / closure-peer
        // links the installer made.
        let status = std::process::Command::new("cp")
            .arg("-a")
            .arg(entry.path())
            .arg(&copy)
            .status()
            .expect("spawning cp");
        assert!(
            status.success(),
            "copying {} -> {}",
            entry.path().display(),
            copy.display()
        );
    }
    let dest = store.join(RABBITMQ_TARBALL);
    for rel in ["sbin/rabbitmq-server", "sbin/rabbitmqctl", "erlang/bin/erl"] {
        assert!(
            dest.join(rel).exists(),
            "expected {rel} under {} after the fixture install",
            dest.display()
        );
    }
}

/// `store/` of the shared fixture home, installed on first use.
fn shared_store() -> &'static Path {
    static STORE: OnceLock<PathBuf> = OnceLock::new();
    STORE.get_or_init(|| {
        let root = test_cache_root().join(format!("rabbitmq-home-{RABBITMQ_VERSION}"));
        let paths = Paths::new(root.join("home"), root.join("cache"));
        let entry = catalog::find("rabbitmq").expect("rabbitmq catalog entry");
        assert_eq!(
            entry.version, RABBITMQ_VERSION,
            "rabbitmq_fixture::RABBITMQ_VERSION is out of step with the catalog default"
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        rt.block_on(store_fetch::ensure_tarball(
            &paths,
            entry,
            RABBITMQ_VERSION.to_owned(),
            None,
            None,
        ))
        .unwrap_or_else(|e| panic!("installing {RABBITMQ_TARBALL} from the bougie index: {e:#}"));
        paths.store()
    })
}

fn test_cache_root() -> PathBuf {
    if let Ok(dir) = std::env::var("BOUGIE_TEST_FIXTURE_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".cache")
            .join("bougie-test-fixtures");
    }
    PathBuf::from("/tmp/bougie-test-fixtures")
}
