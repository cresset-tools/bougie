//! Helpers for the on-disk install + store layout (CLI.md §2.1).

use bougie_paths::Paths;
use bougie_version::request::Flavor;
use bougie_version::version::Version;
use std::path::PathBuf;

/// `$BOUGIE_HOME/store/<name>-<version>-<hash>/`.
pub fn store_dir(paths: &Paths, name: &str, version: &str, hash: &str) -> PathBuf {
    paths.store().join(format!("{name}-{version}-{hash}"))
}

/// `$BOUGIE_HOME/installs/<version>-<flavor>/`: the layout every
/// install had before builds got their own directory. Such a directory
/// holds whichever build of the version was live when it was installed,
/// and nothing records which one. bougie no longer creates them but keeps
/// using the ones on disk.
pub fn install_dir(paths: &Paths, version: Version, flavor: Flavor) -> PathBuf {
    paths.installs().join(format!("{version}-{flavor}"))
}

/// `$BOUGIE_HOME/installs/<version>-<flavor>-<sha8>/`, where `sha8` is the
/// first 8 hex characters of the interpreter blob's sha256. A republish
/// gives a version a new build, and each build gets its own directory, so
/// a project locked to one build keeps it while another moves on.
/// Extensions are content-addressed the same way (`ext-…-<sha8>`).
///
/// Falls back to [`install_dir`] for a blob without a sha256.
pub fn build_install_dir(
    paths: &Paths,
    version: Version,
    flavor: Flavor,
    blob_sha256: &str,
) -> PathBuf {
    match sha8(blob_sha256) {
        Some(short) => paths.installs().join(format!("{version}-{flavor}-{short}")),
        None => install_dir(paths, version, flavor),
    }
}

fn sha8(sha256: &str) -> Option<&str> {
    let short = sha256.get(..8)?;
    is_sha8(short).then_some(short)
}

fn is_sha8(s: &str) -> bool {
    s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

const FLAVORS: [&str; 4] = ["zts-debug", "nts-debug", "zts", "nts"];

/// One directory under `installs/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallEntry {
    pub version: String,
    pub flavor: String,
    /// The blob sha256 prefix for a per-build directory; `None` for a
    /// directory in the old `<version>-<flavor>` layout.
    pub build: Option<String>,
    pub dir: PathBuf,
}

/// Parse an `installs/` directory name into `(version, flavor, build)`.
fn parse_install_name(name: &str) -> Option<(String, String, Option<String>)> {
    let (version, rest) = name.split_once('-')?;
    if version.is_empty() {
        return None;
    }
    for flavor in FLAVORS {
        if rest == flavor {
            return Some((version.into(), flavor.into(), None));
        }
        if let Some(build) = rest
            .strip_prefix(flavor)
            .and_then(|r| r.strip_prefix('-'))
            .filter(|b| is_sha8(b))
        {
            return Some((version.into(), flavor.into(), Some(build.into())));
        }
    }
    None
}

/// Every interpreter directory under `installs/`, newest first within a
/// `(version, flavor)`: per-build directories by modification time, then
/// the old-layout directory.
pub fn list_installs(paths: &Paths) -> std::io::Result<Vec<InstallEntry>> {
    let dir = paths.installs();
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some((version, flavor, build)) = parse_install_name(&name) else {
            continue;
        };
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        out.push((
            InstallEntry {
                version,
                flavor,
                build,
                dir: entry.path(),
            },
            modified,
        ));
    }
    out.sort_by(|(a, at), (b, bt)| {
        (&a.version, &a.flavor)
            .cmp(&(&b.version, &b.flavor))
            .then(b.build.is_some().cmp(&a.build.is_some()))
            .then(bt.cmp(at))
            .then(a.dir.cmp(&b.dir))
    });
    Ok(out.into_iter().map(|(e, _)| e).collect())
}

/// List installed `(version, flavor)` pairs by scanning `installs/`, each
/// pair once however many builds of it are installed.
pub fn list_installed(paths: &Paths) -> std::io::Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = list_installs(paths)?
        .into_iter()
        .map(|e| (e.version, e.flavor))
        .collect();
    out.dedup();
    Ok(out)
}

/// The directory to use for `(version, flavor)` when no particular build
/// is asked for: the newest per-build directory, else the old-layout one.
/// `None` when no build of it is installed.
pub fn find_install(paths: &Paths, version: &str, flavor: &str) -> Option<PathBuf> {
    list_installs(paths)
        .ok()?
        .into_iter()
        .find(|e| e.version == version && e.flavor == flavor)
        .map(|e| e.dir)
}

/// The interpreter directory a synced project runs: the build its
/// `resolved-install` marker names, else (for a project synced before
/// builds had their own directories) the old-layout directory, else the
/// newest installed build of its `(version, flavor)`. The returned path
/// may not exist; callers check for the binary they need.
pub fn project_install_dir(
    paths: &Paths,
    project_root: &std::path::Path,
    version: &str,
    flavor: &str,
) -> PathBuf {
    if let Some(name) = crate::state::read_project_resolved_install(project_root)
        && matches!(
            parse_install_name(&name),
            Some((v, f, _)) if v == version && f == flavor
        )
    {
        return paths.installs().join(name);
    }
    let legacy = paths.installs().join(format!("{version}-{flavor}"));
    if legacy.exists() {
        return legacy;
    }
    find_install(paths, version, flavor).unwrap_or(legacy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn paths() -> Paths {
        Paths::new(PathBuf::from("/h"), PathBuf::from("/c"))
    }

    #[test]
    fn install_dir_is_versioned() {
        let p = install_dir(&paths(), Version::new(8, 3, 12), Flavor::Nts);
        assert_eq!(p, Path::new("/h/installs/8.3.12-nts"));
    }

    #[test]
    fn install_dir_with_zts_debug() {
        let p = install_dir(&paths(), Version::new(8, 3, 12), Flavor::ZtsDebug);
        assert_eq!(p, Path::new("/h/installs/8.3.12-zts-debug"));
    }

    #[test]
    fn store_dir_concatenates_components() {
        let p = store_dir(&paths(), "libffi", "3.4.6", "abcdef01");
        assert_eq!(p, Path::new("/h/store/libffi-3.4.6-abcdef01"));
    }

    #[test]
    fn list_installed_handles_missing_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let p = Paths::new(dir.path().to_path_buf(), PathBuf::from("/c"));
        // installs/ doesn't exist yet
        let installed = list_installed(&p).unwrap();
        assert!(installed.is_empty());
    }

    #[test]
    fn build_install_dir_appends_the_blob_sha8() {
        let p = build_install_dir(
            &paths(),
            Version::new(8, 3, 12),
            Flavor::NtsDebug,
            "1A2b3c4d99",
        );
        assert_eq!(p, Path::new("/h/installs/8.3.12-nts-debug-1A2b3c4d"));
        let p = build_install_dir(&paths(), Version::new(8, 3, 12), Flavor::Nts, "");
        assert_eq!(p, Path::new("/h/installs/8.3.12-nts"));
    }

    #[test]
    fn parses_old_and_per_build_names() {
        assert_eq!(
            parse_install_name("8.3.12-zts-debug"),
            Some(("8.3.12".into(), "zts-debug".into(), None))
        );
        assert_eq!(
            parse_install_name("8.3.12-zts-debug-0123abcd"),
            Some(("8.3.12".into(), "zts-debug".into(), Some("0123abcd".into())))
        );
        assert_eq!(
            parse_install_name("8.3.12-nts-0123abcd"),
            Some(("8.3.12".into(), "nts".into(), Some("0123abcd".into())))
        );
        assert_eq!(parse_install_name("8.3.12-nts-tmp"), None);
        assert_eq!(parse_install_name("8.3.12-nts-0123abc"), None);
        assert_eq!(parse_install_name("-nts"), None);
    }

    #[test]
    fn lists_each_pair_once_and_prefers_per_build_dirs() {
        let dir = tempfile::TempDir::new().unwrap();
        let p = Paths::new(dir.path().to_path_buf(), PathBuf::from("/c"));
        std::fs::create_dir_all(p.installs().join("8.3.12-nts")).unwrap();
        std::fs::create_dir_all(p.installs().join("8.3.12-nts-aaaaaaaa")).unwrap();
        std::fs::create_dir_all(p.installs().join("8.3.12-nts-bbbbbbbb")).unwrap();
        let newer = std::fs::File::open(p.installs().join("8.3.12-nts-bbbbbbbb")).unwrap();
        newer
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
            .unwrap();
        assert_eq!(
            list_installed(&p).unwrap(),
            vec![("8.3.12".to_string(), "nts".to_string())]
        );
        assert_eq!(
            find_install(&p, "8.3.12", "nts"),
            Some(p.installs().join("8.3.12-nts-bbbbbbbb"))
        );
        assert_eq!(find_install(&p, "8.3.12", "zts"), None);
    }

    #[test]
    fn project_install_dir_follows_the_marker_then_the_old_layout() {
        let home = tempfile::TempDir::new().unwrap();
        let proj = tempfile::TempDir::new().unwrap();
        let p = Paths::new(home.path().to_path_buf(), PathBuf::from("/c"));
        let installs = p.installs();
        std::fs::create_dir_all(installs.join("8.3.12-nts-bbbbbbbb")).unwrap();

        // No marker, no old-layout dir: the newest build.
        assert_eq!(
            project_install_dir(&p, proj.path(), "8.3.12", "nts"),
            installs.join("8.3.12-nts-bbbbbbbb")
        );
        // Synced before per-build dirs: the old-layout dir.
        std::fs::create_dir_all(installs.join("8.3.12-nts")).unwrap();
        assert_eq!(
            project_install_dir(&p, proj.path(), "8.3.12", "nts"),
            installs.join("8.3.12-nts")
        );
        // The marker wins, even for a build that is not installed.
        crate::state::write_project_resolved(
            proj.path(),
            Version::new(8, 3, 12),
            Flavor::Nts,
            Some(&installs.join("8.3.12-nts-aaaaaaaa")),
        )
        .unwrap();
        assert_eq!(
            project_install_dir(&p, proj.path(), "8.3.12", "nts"),
            installs.join("8.3.12-nts-aaaaaaaa")
        );
        // A marker left by a sync of another version is ignored.
        assert_eq!(
            project_install_dir(&p, proj.path(), "8.4.0", "nts"),
            installs.join("8.4.0-nts")
        );
    }

    #[test]
    fn list_installed_parses_names() {
        let dir = tempfile::TempDir::new().unwrap();
        let p = Paths::new(dir.path().to_path_buf(), PathBuf::from("/c"));
        std::fs::create_dir_all(p.installs().join("8.3.12-nts")).unwrap();
        std::fs::create_dir_all(p.installs().join("8.4.0-zts")).unwrap();
        std::fs::create_dir_all(p.installs().join("8.3.12-zts-debug")).unwrap();
        std::fs::create_dir_all(p.installs().join("not-a-version")).unwrap();
        std::fs::create_dir_all(p.installs().join("8.4.0-zts-0123abcd")).unwrap();
        let mut installed = list_installed(&p).unwrap();
        installed.sort();
        assert_eq!(
            installed,
            vec![
                ("8.3.12".into(), "nts".into()),
                ("8.3.12".into(), "zts-debug".into()),
                ("8.4.0".into(), "zts".into()),
            ]
        );
    }
}
