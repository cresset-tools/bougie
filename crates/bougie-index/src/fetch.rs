//! Index root fetcher with `ETag`/`If-None-Match` revalidation
//! per CLI.md §7.1.
//!
//! The cache layout under `$BOUGIE_CACHE/index/<host>/` carries:
//!   - `index.json`         the last-fetched root bytes
//!   - `index.json.etag`    the matching `ETag` header value
//!   - `index.json.sig`     the matching signature sidecar

use crate::verify::Verifier;
use crate::wire::{Manifest, Root, Section, check_schema};
use bougie_errors::{BougieError, error_chain};
use eyre::{Result, WrapErr};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchOutcome {
    /// 200 OK; the root was re-downloaded and re-verified.
    Refreshed,
    /// 304 Not Modified; the cached root was reused.
    Cached,
}

#[derive(Debug)]
pub struct FetchedRoot {
    pub root: Root,
    pub outcome: FetchOutcome,
}

/// Fetch (or revalidate) the root index. On success, the cache is up
/// to date and the parsed root is returned.
///
/// `build_verifier` is invoked lazily — only when the server returns a
/// fresh body that needs to be verified. On a 304 the cached signed
/// bytes are reused as-is and no verifier is constructed. This matters
/// for callers that pay a non-trivial cost for verifier construction
/// (e.g. the production Sigstore Bundle verifier walks the public-good
/// TUF trust root over the network).
pub fn fetch_root<F>(
    client: &reqwest::blocking::Client,
    host_base_url: &str,
    cache_root: &Path,
    build_verifier: F,
) -> Result<FetchedRoot>
where
    F: FnOnce() -> Result<Box<dyn Verifier>>,
{
    fs::create_dir_all(cache_root)
        .wrap_err_with(|| format!("creating {}", cache_root.display()))?;

    let root_path = cache_root.join("index.json");
    let etag_path = cache_root.join("index.json.etag");
    let sig_path = cache_root.join("index.json.sig");

    let cached_etag = fs::read_to_string(&etag_path).ok();
    let url = format!("{}/index.json", host_base_url.trim_end_matches('/'));

    let mut req = client.get(&url);
    if let Some(etag) = cached_etag.as_deref().filter(|s| !s.is_empty()) {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag.trim());
    }
    let resp = req
        .send()
        .map_err(|e| net_io(format!("fetching {url}"), &e))?;

    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        let bytes = fs::read(&root_path)
            .wrap_err_with(|| format!("reading cached {}", root_path.display()))?;
        let root = parse_root(&bytes, "parsing cached index.json")?;
        return Ok(FetchedRoot {
            root,
            outcome: FetchOutcome::Cached,
        });
    }

    if !resp.status().is_success() {
        return Err(net_http(format!("GET {url}"), resp.status()).into());
    }
    let new_etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = resp
        .bytes()
        .map_err(|e| net_io(format!("reading body of {url}"), &e))?;

    let sig_url = format!("{url}.sig");
    let sig_resp = client
        .get(&sig_url)
        .send()
        .map_err(|e| net_io(format!("fetching {sig_url}"), &e))?;
    if !sig_resp.status().is_success() {
        return Err(net_http(format!("GET {sig_url}"), sig_resp.status()).into());
    }
    let sig_bytes = sig_resp
        .bytes()
        .map_err(|e| net_io(format!("reading signature body of {sig_url}"), &e))?;

    let verifier = build_verifier()?;
    verifier.verify(&url, &body, &sig_bytes)?;

    // Atomic writes (rename within cache_root, same FS).
    atomic_write(&root_path, &body)?;
    atomic_write(&sig_path, &sig_bytes)?;
    if let Some(etag) = new_etag.as_deref() {
        atomic_write(&etag_path, etag.as_bytes())?;
    }

    let root = parse_root(&body, "parsing fetched index.json")?;
    Ok(FetchedRoot {
        root,
        outcome: FetchOutcome::Refreshed,
    })
}

pub fn read_cached_root(cache_root: &Path) -> Result<Root> {
    let path = cache_root.join("index.json");
    let bytes = fs::read(&path).wrap_err_with(|| format!("reading cached {}", path.display()))?;
    parse_root(&bytes, "parsing cached index.json")
}

pub fn read_cached_section(cache_root: &Path, expected_sha256: &str) -> Result<Section> {
    let path = cache_root
        .join("sections")
        .join(format!("{expected_sha256}.json"));
    let bytes = fs::read(&path).wrap_err_with(|| format!("reading cached {}", path.display()))?;
    let actual = hex_sha256(&bytes);
    if actual != expected_sha256 {
        return Err(BougieError::ManifestHashMismatch {
            url: path.display().to_string(),
            expected: expected_sha256.to_owned(),
            actual,
        }
        .into());
    }
    parse_section(&bytes, "parsing cached section")
}

pub fn read_cached_manifest(cache_root: &Path, expected_sha256: &str) -> Result<Manifest> {
    let path = cache_root
        .join("manifests")
        .join(format!("{expected_sha256}.json"));
    let bytes = fs::read(&path).wrap_err_with(|| format!("reading cached {}", path.display()))?;
    let actual = hex_sha256(&bytes);
    if actual != expected_sha256 {
        return Err(BougieError::ManifestHashMismatch {
            url: path.display().to_string(),
            expected: expected_sha256.to_owned(),
            actual,
        }
        .into());
    }
    parse_manifest(&bytes, "parsing cached manifest")
}

/// Fetch a section file, verifying its sha256 against the value the
/// signed root advertised. Cached files are reused when their hash
/// matches the expected sha; mismatches force a refetch.
///
/// The section URL embeds the root's `version` per DISTRIBUTION.md
/// §Snapshot-consistency, so each publish lands at a fresh immutable
/// URL and a CDN cache of the old URL never collides with new content.
pub fn fetch_section(
    client: &reqwest::blocking::Client,
    host_base_url: &str,
    cache_root: &Path,
    publish_version: &str,
    target: &str,
    section_name: &str,
    expected_sha256: &str,
) -> Result<Section> {
    // Cache by content sha — the URL changes per publish but the body
    // identity is the sha. Sharing the cache key across versions means
    // a section that didn't change between publishes is reused.
    let cache_path = cache_root
        .join("sections")
        .join(format!("{expected_sha256}.json"));
    if let Ok(bytes) = fs::read(&cache_path)
        && hex_sha256(&bytes) == expected_sha256
    {
        return parse_section(&bytes, "parsing cached section");
    }
    let url = format!(
        "{}/versions/{}/targets/{}/sections/{}.json",
        host_base_url.trim_end_matches('/'),
        publish_version,
        target,
        section_name
    );
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| net_io(format!("fetching {url}"), &e))?;
    if !resp.status().is_success() {
        return Err(net_http(format!("GET {url}"), resp.status()).into());
    }
    let body = resp
        .bytes()
        .map_err(|e| net_io(format!("reading body of {url}"), &e))?;
    let actual = hex_sha256(&body);
    if actual != expected_sha256 {
        return Err(BougieError::ManifestHashMismatch {
            url: url.clone(),
            expected: expected_sha256.to_owned(),
            actual,
        }
        .into());
    }
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).wrap_err("creating section cache dir")?;
    }
    atomic_write(&cache_path, &body)?;
    parse_section(&body, "parsing fetched section")
}

/// Fetch a section from an earlier publish's snapshot,
/// `versions/<publish_version>/...`, without a pinned sha256.
///
/// Only the signed root of the *current* publish is served, so an older
/// snapshot's section hashes cannot be checked against a signature. This
/// is for locked installs, which use the section only to find the path of
/// a manifest whose sha256 the lock pins; the manifest is verified
/// against that digest, and it pins every blob. Not cached: it is the
/// fallback after the live index and the lock's recorded path.
pub fn fetch_snapshot_section(
    client: &reqwest::blocking::Client,
    host_base_url: &str,
    publish_version: &str,
    target: &str,
    section_name: &str,
) -> Result<Section> {
    let url = format!(
        "{}/versions/{}/targets/{}/sections/{}.json",
        host_base_url.trim_end_matches('/'),
        publish_version,
        target,
        section_name
    );
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| net_io(format!("fetching {url}"), &e))?;
    if !resp.status().is_success() {
        return Err(net_http(format!("GET {url}"), resp.status()).into());
    }
    let body = resp
        .bytes()
        .map_err(|e| net_io(format!("reading body of {url}"), &e))?;
    parse_section(&body, "parsing snapshot section")
}

/// Fetch a manifest body, cached by sha256.
///
/// `manifest_path` is the server-absolute path the section row carries
/// (e.g. `/targets/<target>/manifests/...`). Hostname-relative paths
/// dodge a class of URL-resolution bugs that bit relative `../../...`
/// references when section names contained `/`. See DISTRIBUTION.md
/// §Manifests-and-blobs ("Why absolute manifest paths").
pub fn fetch_manifest(
    client: &reqwest::blocking::Client,
    host_base_url: &str,
    cache_root: &Path,
    manifest_path: &str,
    expected_sha256: &str,
) -> Result<Manifest> {
    let cache_path = cache_root
        .join("manifests")
        .join(format!("{expected_sha256}.json"));
    if let Ok(bytes) = fs::read(&cache_path)
        && hex_sha256(&bytes) == expected_sha256
    {
        return parse_manifest(&bytes, "parsing cached manifest");
    }
    let url = format!(
        "{}{}",
        host_base_url.trim_end_matches('/'),
        // Path is server-absolute and starts with '/'. Defensive: a
        // publisher that forgets the leading slash still produces a
        // working URL via the format string below.
        if manifest_path.starts_with('/') {
            manifest_path.to_owned()
        } else {
            format!("/{manifest_path}")
        }
    );
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| net_io(format!("fetching manifest {url}"), &e))?;
    if !resp.status().is_success() {
        return Err(net_http(format!("GET {url}"), resp.status()).into());
    }
    let body = resp
        .bytes()
        .map_err(|e| net_io(format!("reading manifest body of {url}"), &e))?;
    let actual = hex_sha256(&body);
    if actual != expected_sha256 {
        return Err(BougieError::ManifestHashMismatch {
            url: url.clone(),
            expected: expected_sha256.to_owned(),
            actual,
        }
        .into());
    }
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).wrap_err("creating manifest cache dir")?;
    }
    atomic_write(&cache_path, &body)?;
    parse_manifest(&body, "parsing fetched manifest")
}

// Every index document goes through one of these, so the schema and
// feature gates (DISTRIBUTION.md §Schema-and-versioning) apply on the cached and
// the fetched path alike.

fn parse_root(bytes: &[u8], context: &'static str) -> Result<Root> {
    let root: Root = serde_json::from_slice(bytes).wrap_err(context)?;
    check_schema("root", root.schema)?;
    Ok(root)
}

fn parse_section(bytes: &[u8], context: &'static str) -> Result<Section> {
    let mut section: Section = serde_json::from_slice(bytes).wrap_err(context)?;
    section.retain_supported()?;
    Ok(section)
}

fn parse_manifest(bytes: &[u8], context: &'static str) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_slice(bytes).wrap_err(context)?;
    manifest.check_supported()?;
    Ok(manifest)
}

fn net_io(operation: String, e: &impl std::error::Error) -> BougieError {
    BougieError::Network {
        operation,
        detail: error_chain(e),
    }
}

fn net_http(operation: String, status: reqwest::StatusCode) -> BougieError {
    BougieError::Network {
        operation,
        detail: format!("server returned HTTP {status}"),
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn atomic_write(dest: &Path, bytes: &[u8]) -> Result<()> {
    bougie_fs::atomic::write(dest, bytes)
}
