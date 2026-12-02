//! `BougieIndexBackend` — the legacy code path, now behind the
//! [`super::Backend`] trait.
//!
//! Talks to a bougie-format index (`index.bougie.tools` by default,
//! `$BOUGIE_INDEX_URL` to override) using the signed root → section →
//! manifest protocol from `DISTRIBUTION.md`. Sigstore-verifies the
//! root, then walks one level down at a time, ending with a `Manifest`
//! that gets translated into a [`super::PhpRecipe`].
//!
//! Construction is cheap: a `reqwest::blocking::Client`, a per-host
//! cache root path, and a target-triple string. Re-use the same
//! instance for back-to-back resolves to avoid re-fetching the root.

use super::{BlobRef, ClosureRef, ExtRecipe, LockedArtifact, PhpRecipe, build_http_client};
use bougie_errors::BougieError;
use bougie_fetch::ArchiveKind;
use bougie_index::host_to_dirname;
use bougie_index::wire::{Artifact, Manifest, Root, Section};
use bougie_index::{
    build_verifier,
    fetch::{
        fetch_manifest, fetch_root, fetch_section, fetch_snapshot_section, read_cached_manifest,
        read_cached_root, read_cached_section,
    },
};
use bougie_paths::Paths;
use bougie_resolver::{ResolveOptions, Selected, resolve_extension, resolve_php};
use bougie_version::request::{Flavor, VersionLike};
use bougie_version::version::{PartialVersion, Version};
use eyre::{Result, eyre};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const SECTION_NAME: &str = "interpreter/php";

#[derive(Debug)]
pub struct BougieIndexBackend {
    client: reqwest::blocking::Client,
    host: String,
    target: String,
    cache_root: PathBuf,
    /// Memoized signed root, populated on the first `resolve_*` call.
    /// `RefCell` because the `Backend` trait resolves through `&self`;
    /// the backend is single-threaded (never shared across threads —
    /// `select` hands back a plain `Box<dyn Backend>`).
    root_cache: RefCell<Option<Rc<Root>>>,
    offline: bool,
}

impl BougieIndexBackend {
    /// Build a backend pointing at `host`, caching index responses
    /// under `$BOUGIE_CACHE/index/<host>/`. The triple is captured at
    /// construction so each `resolve_*` call doesn't re-derive it.
    pub fn new(paths: &Paths, host: &str, target: &str) -> Result<Self> {
        let client = build_http_client("bougie index")?;
        let cache_root = paths.cache_index(&host_to_dirname(host));
        Ok(Self {
            client,
            host: host.to_owned(),
            target: target.to_owned(),
            cache_root,
            root_cache: RefCell::new(None),
            offline: false,
        })
    }

    pub fn new_offline(paths: &Paths, host: &str, target: &str) -> Result<Self> {
        let mut backend = Self::new(paths, host, target)?;
        backend.offline = true;
        Ok(backend)
    }

    /// Fetch the signed index root once and memoize it for the lifetime
    /// of this backend instance. The first call pays the network
    /// revalidation (`If-None-Match`, normally a 304); every later
    /// resolve on the same instance — e.g. each baseline extension in a
    /// single `bougie sync` — reuses the parsed root with no further
    /// I/O. This is what keeps a warm sync at one conditional GET
    /// instead of one per resolve. Build a fresh backend to force a
    /// re-fetch (a republished index bumps the root, and the next
    /// command's backend picks it up).
    fn root(&self) -> Result<Rc<Root>> {
        if let Some(root) = self.root_cache.borrow().as_ref() {
            return Ok(Rc::clone(root));
        }
        let root = if self.offline {
            Rc::new(read_cached_root(&self.cache_root)?)
        } else {
            let fetched = fetch_root(&self.client, &self.host, &self.cache_root, build_verifier)?;
            Rc::new(fetched.root)
        };
        *self.root_cache.borrow_mut() = Some(Rc::clone(&root));
        Ok(root)
    }
}

impl super::Backend for BougieIndexBackend {
    fn offline(&self) -> bool {
        self.offline
    }

    fn client(&self) -> &reqwest::blocking::Client {
        &self.client
    }

    fn resolve_php(
        &self,
        spec: &VersionLike,
        flavor: Flavor,
        opts: ResolveOptions,
    ) -> Result<PhpRecipe> {
        let root = self.root()?;
        let target_entry = root.targets.get(&self.target).ok_or_else(|| {
            let available: Vec<String> = root.targets.keys().cloned().collect();
            target_not_served(&self.host, &self.target, &available)
        })?;
        let section_ref =
            target_entry
                .sections
                .get(SECTION_NAME)
                .ok_or_else(|| BougieError::Resolution {
                    kind: "section".into(),
                    detail: format!(
                        "the index at {} has no `{SECTION_NAME}` section under target {}",
                        self.host, self.target,
                    ),
                })?;
        let section = if self.offline {
            read_cached_section(&self.cache_root, &section_ref.sha256)?
        } else {
            fetch_section(
                &self.client,
                &self.host,
                &self.cache_root,
                &root.version,
                &self.target,
                SECTION_NAME,
                &section_ref.sha256,
            )?
        };

        let selected: Selected<'_> = resolve_php(&section, spec, flavor, opts)?;
        let manifest = if self.offline {
            read_cached_manifest(&self.cache_root, &selected.artifact.manifest.sha256)?
        } else {
            fetch_manifest(
                &self.client,
                &self.host,
                &self.cache_root,
                &selected.artifact.manifest.path,
                &selected.artifact.manifest.sha256,
            )?
        };
        // sha256 only proves the bytes match the section row; structural
        // safety (absolute blob/closure URLs, hex shape, `link_into`
        // traversal) is enforced separately.
        manifest.validate()?;

        Ok(php_recipe(
            &manifest,
            selected.version,
            flavor,
            selected.frozen_warning,
            selected.yanked_warning,
            &selected.artifact.manifest.sha256,
        ))
    }

    fn resolve_php_locked(
        &self,
        _spec: &VersionLike,
        flavor: Flavor,
        locked: &LockedArtifact<'_>,
    ) -> Result<PhpRecipe> {
        let found = self.locate_locked(SECTION_NAME, locked)?;
        let version: Version = found.manifest.version.parse().map_err(|e| {
            eyre!(
                "manifest {} carries an unparseable version {:?}: {e}",
                found.manifest.tag,
                found.manifest.version
            )
        })?;
        Ok(php_recipe(
            &found.manifest,
            version,
            flavor,
            found.frozen,
            found.yanked,
            locked.manifest_sha256,
        ))
    }

    fn resolve_extension_locked(
        &self,
        name: &str,
        php_minor: PartialVersion,
        flavor: Flavor,
        _version_pin: &str,
        locked: &LockedArtifact<'_>,
    ) -> Result<ExtRecipe> {
        let found = self.locate_locked(&format!("extension/{name}"), locked)?;
        let version = found.manifest.version.clone();
        ext_recipe(
            &found.manifest,
            version,
            php_minor,
            flavor,
            found.frozen,
            found.yanked,
            locked.manifest_sha256,
        )
    }

    fn resolve_extension(
        &self,
        name: &str,
        php_minor: PartialVersion,
        flavor: Flavor,
        version_pin: Option<&str>,
        opts: ResolveOptions,
    ) -> Result<ExtRecipe> {
        let section_name = format!("extension/{name}");
        let root = self.root()?;
        let target_entry = root.targets.get(&self.target).ok_or_else(|| {
            let available: Vec<String> = root.targets.keys().cloned().collect();
            target_not_served(&self.host, &self.target, &available)
        })?;
        let section_ref =
            target_entry
                .sections
                .get(&section_name)
                .ok_or_else(|| BougieError::Resolution {
                    kind: "extension".into(),
                    detail: format!(
                        "the index at {} has no `{section_name}` section under target {} — \
                     run `bougie ext list --only-available` to see what's published",
                        self.host, self.target,
                    ),
                })?;
        let section = if self.offline {
            read_cached_section(&self.cache_root, &section_ref.sha256)?
        } else {
            fetch_section(
                &self.client,
                &self.host,
                &self.cache_root,
                &root.version,
                &self.target,
                &section_name,
                &section_ref.sha256,
            )?
        };

        let selected: Selected<'_> =
            resolve_extension(&section, php_minor, flavor, version_pin, opts)?;

        let manifest = if self.offline {
            read_cached_manifest(&self.cache_root, &selected.artifact.manifest.sha256)?
        } else {
            fetch_manifest(
                &self.client,
                &self.host,
                &self.cache_root,
                &selected.artifact.manifest.path,
                &selected.artifact.manifest.sha256,
            )?
        };
        manifest.validate()?;
        ext_recipe(
            &manifest,
            selected.artifact.version.clone(),
            php_minor,
            flavor,
            selected.frozen_warning,
            selected.yanked_warning,
            &selected.artifact.manifest.sha256,
        )
    }
}

/// The manifest a lock pins, plus the live index's flags for it (both
/// false when the live index no longer lists it).
struct LockedManifest {
    manifest: Manifest,
    frozen: bool,
    yanked: bool,
}

impl BougieIndexBackend {
    /// The live index's section `section_name` for this target.
    fn live_section(&self, section_name: &str) -> Result<Section> {
        let root = self.root()?;
        let section_ref = root
            .targets
            .get(&self.target)
            .and_then(|t| t.sections.get(section_name))
            .ok_or_else(|| {
                eyre!(
                    "the index at {} has no `{section_name}` section under target {}",
                    self.host,
                    self.target
                )
            })?;
        if self.offline {
            read_cached_section(&self.cache_root, &section_ref.sha256)
        } else {
            fetch_section(
                &self.client,
                &self.host,
                &self.cache_root,
                &root.version,
                &self.target,
                section_name,
                &section_ref.sha256,
            )
        }
    }

    /// Find the manifest whose sha256 a lock pins. In order: the local
    /// cache, the live index's row for that digest, the path the lock
    /// recorded, and the lock's snapshot of the section. The first
    /// manifest whose bytes hash to the pinned digest wins, so a path
    /// that now serves something else (a republished tag) is skipped.
    fn locate_locked(
        &self,
        section_name: &str,
        locked: &LockedArtifact<'_>,
    ) -> Result<LockedManifest> {
        let sha = locked.manifest_sha256;
        // The live row, if any, also says whether the artifact is yanked.
        let live_row: Option<Artifact> = self
            .live_section(section_name)
            .ok()
            .and_then(|s| s.artifacts.into_iter().find(|a| a.manifest.sha256 == sha));
        let flags = |manifest: Manifest| -> Result<LockedManifest> {
            manifest.validate()?;
            Ok(LockedManifest {
                manifest,
                frozen: live_row.as_ref().is_some_and(|a| a.frozen),
                yanked: live_row.as_ref().is_some_and(|a| a.yanked),
            })
        };

        if let Ok(manifest) = read_cached_manifest(&self.cache_root, sha) {
            return flags(manifest);
        }
        if self.offline {
            return Err(BougieError::Network {
                operation: format!("installing the locked `{section_name}` artifact offline"),
                detail: format!("manifest {sha} is not in the local index cache"),
            }
            .into());
        }

        let mut tried: Vec<String> = Vec::new();
        let mut candidates: Vec<String> = Vec::new();
        if let Some(row) = &live_row {
            candidates.push(row.manifest.path.clone());
        }
        if let Some(path) = locked.manifest_path {
            candidates.push(path.to_owned());
        }
        for path in &candidates {
            match fetch_manifest(&self.client, &self.host, &self.cache_root, path, sha) {
                Ok(manifest) => return flags(manifest),
                Err(e) => tried.push(format!("{path}: {e}")),
            }
        }
        if !locked.snapshot.is_empty() {
            match fetch_snapshot_section(
                &self.client,
                &self.host,
                locked.snapshot,
                &self.target,
                section_name,
            ) {
                Ok(section) => {
                    if let Some(row) = section.artifacts.iter().find(|a| a.manifest.sha256 == sha) {
                        match fetch_manifest(
                            &self.client,
                            &self.host,
                            &self.cache_root,
                            &row.manifest.path,
                            sha,
                        ) {
                            Ok(manifest) => return flags(manifest),
                            Err(e) => tried.push(format!("{}: {e}", row.manifest.path)),
                        }
                    } else {
                        tried.push(format!(
                            "snapshot {} does not list manifest {sha}",
                            locked.snapshot
                        ));
                    }
                }
                Err(e) => tried.push(format!("snapshot {}: {e}", locked.snapshot)),
            }
        }
        Err(BougieError::Resolution {
            kind: "locked artifact".into(),
            detail: format!(
                "bougie.lock pins `{section_name}` manifest {sha} for {}, but the index at {} \
                 no longer serves it ({}). Re-resolve with `bougie lock --with-platform`.",
                self.target,
                self.host,
                if tried.is_empty() {
                    "the live index does not list it and the lock records no path or snapshot"
                        .to_owned()
                } else {
                    tried.join("; ")
                }
            ),
        }
        .into())
    }
}

fn php_recipe(
    manifest: &Manifest,
    version: Version,
    flavor: Flavor,
    frozen_warning: bool,
    yanked_warning: bool,
    manifest_sha256: &str,
) -> PhpRecipe {
    PhpRecipe {
        version,
        flavor,
        blob: BlobRef {
            url: manifest.blob.url.clone(),
            sha256: manifest.blob.sha256.clone(),
            size: manifest.blob.size,
            archive: ArchiveKind::TarZst,
            // Interpreter tarballs wrap their contents in `install/`.
            strip_prefix: "install".to_owned(),
        },
        frozen_warning,
        yanked_warning,
        manifest_sha256: Some(manifest_sha256.to_owned()),
    }
}

fn ext_recipe(
    manifest: &Manifest,
    version: String,
    php_minor: PartialVersion,
    flavor: Flavor,
    frozen_warning: bool,
    yanked_warning: bool,
    manifest_sha256: &str,
) -> Result<ExtRecipe> {
    let ext_ref = manifest.extension.as_ref().ok_or_else(|| {
        eyre!(
            "manifest for {} is missing the `extension` field — \
                 publisher bug: an extension-kind manifest must declare its `.so` path",
            manifest.tag
        )
    })?;

    Ok(ExtRecipe {
        name: manifest.name.clone(),
        version,
        php_minor,
        flavor,
        blob: BlobRef {
            url: manifest.blob.url.clone(),
            sha256: manifest.blob.sha256.clone(),
            size: manifest.blob.size,
            archive: ArchiveKind::TarZst,
            // Per-extension tarballs ship `lib/extensions/<api>/<name>.so`
            // at the top level — no wrapping directory to strip.
            strip_prefix: String::new(),
        },
        artifact_rel: PathBuf::from(&ext_ref.path),
        load: ext_ref.load,
        closure: manifest.closure.iter().map(ClosureRef::from).collect(),
        requires: manifest.requires.clone(),
        // bougie-index extensions get their dep closure via
        // install_closure_peers + RPATH; no PATH augmentation
        // needed at run time.
        needs_store_on_path: false,
        frozen_warning,
        yanked_warning,
        manifest_sha256: Some(manifest_sha256.to_owned()),
    })
}

/// Build the error for a host target the index doesn't serve.
///
/// `available` is the list of targets the index root actually
/// advertises — passed in by the caller and never hardcoded, so the
/// message always reflects what this index currently provides. A
/// musl triple (e.g. Alpine Linux) gets an extra pointer, since "my
/// distro is Linux, why no build?" is the common surprise there.
fn target_not_served(host: &str, target: &str, available: &[String]) -> BougieError {
    let mut hint = String::new();
    if target.contains("musl") {
        hint.push_str(
            "this is a musl-libc platform (e.g. Alpine Linux), which bougie has no build for. ",
        );
    }
    hint.push_str(&format!(
        "Targets this index ({host}) provides: {}",
        available.join(", "),
    ));
    BougieError::UnknownTarget {
        triple: target.to_owned(),
        hint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint_of(err: &BougieError) -> String {
        match err {
            BougieError::UnknownTarget { hint, .. } => hint.clone(),
            other => panic!("expected UnknownTarget, got {other:?}"),
        }
    }

    #[test]
    fn musl_target_gets_an_alpine_pointer_and_the_dynamic_list() {
        let available = vec![
            "aarch64-apple-darwin".to_owned(),
            "x86_64-unknown-linux-gnu".to_owned(),
        ];
        let err = target_not_served(
            "https://index.bougie.tools",
            "x86_64-unknown-linux-musl",
            &available,
        );
        let hint = hint_of(&err);
        assert!(hint.contains("musl"), "{hint}");
        assert!(hint.contains("Alpine"), "{hint}");
        assert!(!hint.contains('—'), "no em dash in the hint: {hint}");
        // The available list is whatever the index advertised, not a
        // hardcoded set.
        assert!(hint.contains("x86_64-unknown-linux-gnu"), "{hint}");
        assert!(hint.contains("aarch64-apple-darwin"), "{hint}");
        match err {
            BougieError::UnknownTarget { triple, .. } => {
                assert_eq!(triple, "x86_64-unknown-linux-musl");
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn non_musl_target_lists_targets_without_the_alpine_pointer() {
        let available = vec!["x86_64-unknown-linux-gnu".to_owned()];
        let hint = hint_of(&target_not_served(
            "https://index.example",
            "powerpc64-unknown-linux-gnu",
            &available,
        ));
        assert!(!hint.contains("Alpine"), "{hint}");
        assert!(hint.contains("x86_64-unknown-linux-gnu"), "{hint}");
        assert!(hint.contains("https://index.example"), "{hint}");
    }
}
