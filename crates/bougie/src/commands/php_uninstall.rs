use bougie_cli::OutputFormat;
use bougie_errors::BougieError;
use bougie_fs::store::{install_dir, list_installs};
use bougie_output::output::{Render, emit};
use bougie_paths::Paths;
use bougie_version::request::{Flavor, Request, VersionLike, parse_request};
use eyre::{Result, eyre};
use serde::Serialize;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Serialize)]
pub struct UninstallResult {
    pub schema_version: u32,
    pub removed: Vec<RemovedEntry>,
}

#[derive(Debug, Serialize)]
pub struct RemovedEntry {
    pub path: PathBuf,
}

impl Render for UninstallResult {
    fn render_text(&self, w: &mut dyn Write) -> io::Result<()> {
        for entry in &self.removed {
            writeln!(w, "removed {}", entry.path.display())?;
        }
        Ok(())
    }
}

pub fn run(
    format: OutputFormat,
    request_strs: &[String],
    flavor_arg: Option<&str>,
) -> Result<ExitCode> {
    let paths = Paths::from_env()?;

    let mut targets = Vec::with_capacity(request_strs.len());
    for s in request_strs {
        let request = parse_request(s)?;
        targets.extend(locate_installs(&paths, &request, flavor_arg)?);
    }

    let mut removed = Vec::with_capacity(targets.len());
    for dest in targets {
        std::fs::remove_dir_all(&dest).map_err(|e| BougieError::Filesystem {
            operation: format!("removing {}", dest.display()),
            detail: e.to_string(),
        })?;
        removed.push(RemovedEntry { path: dest });
    }

    let result = UninstallResult {
        schema_version: 1,
        removed,
    };
    emit(format, &result)?;
    Ok(ExitCode::SUCCESS)
}

/// Every directory the request names: a path names one; a version names
/// all of its installed builds.
fn locate_installs(
    paths: &Paths,
    request: &Request,
    flavor_arg: Option<&str>,
) -> Result<Vec<PathBuf>> {
    if let Request::Path(p) = request {
        let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        if !canon.starts_with(paths.installs()) {
            return Err(eyre!(
                "path {} is not under {}",
                p.display(),
                paths.installs().display()
            ));
        }
        if !canon.exists() {
            return Err(no_install(&canon));
        }
        return Ok(vec![canon]);
    }
    let (version_pv, in_request_flavor) = match request {
        Request::VersionLike { spec, flavor } => match spec {
            VersionLike::Version(pv) if pv.is_exact() => (pv.pad(), *flavor),
            _ => {
                return Err(BougieError::Resolution {
                    kind: "uninstall".into(),
                    detail: "uninstall requires an exact version (e.g. `8.3.12`), not a constraint".into(),
                }
                .into())
            }
        },
        Request::FullTag { version, flavor, .. } if version.is_exact() => {
            (version.pad(), *flavor)
        }
        _ => {
            return Err(BougieError::Resolution {
                kind: "uninstall".into(),
                detail: "uninstall requires an exact (version, flavor) target — pass e.g. `bougie php uninstall 8.3.12 --flavor nts`".into(),
            }
            .into())
        }
    };
    let flavor = resolve_flavor(in_request_flavor, flavor_arg)?;
    let version = version_pv.to_string();
    let dirs: Vec<PathBuf> = list_installs(paths)
        .map_err(|e| eyre!("listing {}: {e}", paths.installs().display()))?
        .into_iter()
        .filter(|e| e.version == version && e.flavor == flavor.as_str())
        .map(|e| e.dir)
        .collect();
    if dirs.is_empty() {
        return Err(no_install(&install_dir(paths, version_pv, flavor)));
    }
    Ok(dirs)
}

fn no_install(dir: &std::path::Path) -> eyre::Report {
    BougieError::Resolution {
        kind: "uninstall".into(),
        detail: format!("no install directory at {}", dir.display()),
    }
    .into()
}

fn resolve_flavor(in_request: Option<Flavor>, flag: Option<&str>) -> Result<Flavor> {
    let parsed = match flag {
        Some(s) => Some(parse_flavor(s)?),
        None => None,
    };
    match (in_request, parsed) {
        (Some(a), Some(b)) if a != b => Err(eyre!("flavor mismatch")),
        (Some(f), _) | (None, Some(f)) => Ok(f),
        (None, None) => Ok(Flavor::Nts),
    }
}

fn parse_flavor(s: &str) -> Result<Flavor> {
    Ok(match s {
        "nts" => Flavor::Nts,
        "nts-debug" => Flavor::NtsDebug,
        "zts" => Flavor::Zts,
        "zts-debug" => Flavor::ZtsDebug,
        other => return Err(eyre!("unknown flavor: {other}")),
    })
}
