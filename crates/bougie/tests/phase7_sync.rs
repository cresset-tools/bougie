//! Phase 7: end-to-end `bougie sync` against a wiremock fake index.

use base64::Engine;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use sha2::{Digest, Sha256};
use sigstore::crypto::signing_key::ecdsa::{ECDSAKeys, EllipticCurve};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

mod common;
use common::TestEnv;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn build_php_tarball() -> (Vec<u8>, String) {
    build_php_tarball_saying(b"#!/bin/sh\necho fake-php\n")
}

fn build_php_tarball_saying(script: &[u8]) -> (Vec<u8>, String) {
    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        let mut header = tar::Header::new_gnu();
        header.set_path("bin/php").unwrap();
        header.set_size(script.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append(&header, script).unwrap();
        builder.finish().unwrap();
    }
    let zst = zstd::stream::encode_all(&tar_buf[..], 0).unwrap();
    let h = hex(&zst);
    (zst, h)
}

fn build_extension_tarball() -> (Vec<u8>, String) {
    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        let body = b"fake extension";
        let mut header = tar::Header::new_gnu();
        header.set_path("lib/extensions/redis.so").unwrap();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append(&header, &body[..]).unwrap();
        builder.finish().unwrap();
    }
    let zst = zstd::stream::encode_all(&tar_buf[..], 0).unwrap();
    let hash = hex(&zst);
    (zst, hash)
}

struct Fixture {
    server: MockServer,
    pub_pem: String,
    snapshot: String,
    target: String,
    /// A second target the index serves with the same artifacts, for
    /// `bougie lock --with-platform --all-targets`.
    other_target: String,
    manifest_sha: String,
    blob_sha: String,
    redis_manifest_sha: String,
    redis_blob_sha: String,
}

async fn build_fixture() -> Fixture {
    let keys = ECDSAKeys::new(EllipticCurve::P256).unwrap();
    let pub_pem = keys.as_inner().public_key_to_pem().unwrap();
    let signer = keys.to_sigstore_signer().unwrap();

    let server = MockServer::start().await;
    let target = bougie::Triple::detect().unwrap().to_string();

    let (blob_bytes, blob_sha) = build_php_tarball();
    let blob_url = format!("{}/blobs/{blob_sha}", server.uri());

    let manifest_path_abs =
        format!("/targets/{target}/manifests/php/8.3/php-8.3.12-{target}-nts.json");
    let manifest_json = serde_json::json!({
        "schema": 1,
        "kind": "interpreter",
        "name": "php",
        "tag": format!("php-8.3.12-{target}-nts"),
        "version": "8.3.12",
        "target": target,
        "flavor": "nts",
        "abi": {"php":"8.3","zend_module_api_no":"20230831","zend_extension_api_no":"420230831"},
        "libc": {"family":"gnu","min":"2.17"},
        "blob": {"url": blob_url, "sha256": blob_sha},
        "closure": [],
        "sapis": ["cli","fpm"]
    });
    let manifest_bytes = serde_json::to_vec(&manifest_json).unwrap();
    let manifest_sha = hex(&manifest_bytes);

    // An older patch release, so re-lock tests can tell "kept the pin"
    // from "resolved the newest".
    let old_manifest_path_abs =
        format!("/targets/{target}/manifests/php/8.3/php-8.3.11-{target}-nts.json");
    let mut old_manifest_json = manifest_json.clone();
    old_manifest_json["tag"] = format!("php-8.3.11-{target}-nts").into();
    old_manifest_json["version"] = "8.3.11".into();
    let old_manifest_bytes = serde_json::to_vec(&old_manifest_json).unwrap();
    let old_manifest_sha = hex(&old_manifest_bytes);

    let section_json = serde_json::json!({
        "schema": 1, "name": "php", "kind": "interpreter",
        "target": target,
        "artifacts": [{
            "tag": format!("php-8.3.11-{target}-nts"),
            "version": "8.3.11",
            "flavor": "nts",
            "manifest": {"path": old_manifest_path_abs, "sha256": old_manifest_sha},
            "yanked": false, "frozen": false
        }, {
            "tag": format!("php-8.3.12-{target}-nts"),
            "version": "8.3.12",
            "flavor": "nts",
            "manifest": {"path": manifest_path_abs, "sha256": manifest_sha},
            "yanked": false, "frozen": false
        }]
    });
    let section_bytes = serde_json::to_vec(&section_json).unwrap();
    let section_sha = hex(&section_bytes);

    let (redis_blob_bytes, redis_blob_sha) = build_extension_tarball();
    let redis_blob_url = format!("{}/blobs/{redis_blob_sha}", server.uri());
    let redis_manifest_path_abs =
        format!("/targets/{target}/manifests/ext/redis/6.0.0/redis-6.0.0+php83-{target}-nts.json");
    let redis_manifest_json = serde_json::json!({
        "schema": 1,
        "kind": "extension",
        "name": "redis",
        "tag": format!("redis-6.0.0+php83-{target}-nts"),
        "version": "6.0.0",
        "target": target,
        "flavor": "nts",
        "abi": {"php":"8.3","zend_module_api_no":"20230831","zend_extension_api_no":"420230831"},
        "libc": {"family":"gnu","min":"2.17"},
        "blob": {"url": redis_blob_url, "sha256": redis_blob_sha},
        "extension": {"path":"lib/extensions/redis.so","sha256":"unused"},
        "closure": []
    });
    let redis_manifest_bytes = serde_json::to_vec(&redis_manifest_json).unwrap();
    let redis_manifest_sha = hex(&redis_manifest_bytes);
    let redis_section_json = serde_json::json!({
        "schema": 1, "name": "redis", "kind": "extension",
        "target": target,
        "artifacts": [{
            "tag": format!("redis-6.0.0+php83-{target}-nts"),
            "version": "6.0.0",
            "flavor": "nts",
            "php_minor": "8.3",
            "manifest": {"path": redis_manifest_path_abs, "sha256": redis_manifest_sha},
            "yanked": false, "frozen": false
        }]
    });
    let redis_section_bytes = serde_json::to_vec(&redis_section_json).unwrap();
    let redis_section_sha = hex(&redis_section_bytes);

    let publish_version = "20260509T000000Z";
    let other_target = if target == "aarch64-apple-darwin" {
        "x86_64-unknown-linux-gnu".to_owned()
    } else {
        "aarch64-apple-darwin".to_owned()
    };
    let sections = serde_json::json!({
        "interpreter/php": {"sha256": section_sha, "size": section_bytes.len()},
        "extension/redis": {"sha256": redis_section_sha, "size": redis_section_bytes.len()}
    });
    let root = serde_json::json!({
        "schema": 1, "version": publish_version, "generated": "2026-05-09T00:00:00Z",
        "targets": {
            target.clone(): {"sections": sections.clone()},
            other_target.clone(): {"sections": sections}
        }
    });
    let root_bytes = serde_json::to_vec(&root).unwrap();
    let sig = signer.sign(&root_bytes).unwrap();
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(&sig);

    let manifest_path = manifest_path_abs.clone();
    let blob_path = format!("/blobs/{blob_sha}");
    let redis_blob_path = format!("/blobs/{redis_blob_sha}");

    Mock::given(method("GET"))
        .and(path("/index.json"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(root_bytes)
                .insert_header("etag", "\"v1\""),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/index.json.sig"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(sig_b64.into_bytes()))
        .mount(&server)
        .await;
    for section_target in [&target, &other_target] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/versions/{publish_version}/targets/{section_target}/sections/interpreter/php.json"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(section_bytes.clone()))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/versions/{publish_version}/targets/{section_target}/sections/extension/redis.json"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(redis_section_bytes.clone()))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(old_manifest_path_abs))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(old_manifest_bytes))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(manifest_path))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(manifest_bytes))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(blob_path))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(blob_bytes))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(redis_manifest_path_abs))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(redis_manifest_bytes))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(redis_blob_path))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(redis_blob_bytes))
        .mount(&server)
        .await;

    Fixture {
        server,
        pub_pem,
        snapshot: publish_version.into(),
        target,
        other_target,
        manifest_sha,
        blob_sha,
        redis_manifest_sha,
        redis_blob_sha,
    }
}

fn write_trust_root(env: &TestEnv, pem: &str) -> std::path::PathBuf {
    let p = env.home_path().join("test-trust-root.pub");
    std::fs::write(&p, pem).unwrap();
    p
}

#[test]
fn sync_installs_php_and_writes_state() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();

    // Init the project (composer.json with require.php = "8.3.12").
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .arg("--verbose")
        .arg("sync")
        .assert()
        .success()
        // The two-line uv-style summary is always present; the
        // interpreter detail is `--verbose`-only.
        .stdout(contains("Resolved"))
        .stdout(contains("php 8.3.12-nts"));

    let resolved = proj.path().join("vendor/bougie/state/resolved");
    assert!(resolved.is_file());
    let body = std::fs::read_to_string(&resolved).unwrap();
    assert_eq!(body.trim(), "8.3.12-nts");

    let php_link = proj.path().join("vendor/bougie/bin/php");
    assert!(php_link.symlink_metadata().is_ok());
    // The `composer` shim is still seeded — it now routes to bougie's
    // native Composer subcommands rather than a phar.
    let composer_link = proj.path().join("vendor/bougie/bin/composer");
    assert!(composer_link.symlink_metadata().is_ok());
}

fn disable_baseline(project: &std::path::Path) {
    let mut config = String::from("[extensions]\n");
    for name in bougie_installer::baseline::BASELINE_EXTENSIONS {
        use std::fmt::Write as _;
        let _ = writeln!(config, "{name} = false");
    }
    std::fs::write(project.join("bougie.toml"), config).unwrap();
}

fn write_toolchain_lock(project: &std::path::Path, fx: &Fixture, blob_sha: String) {
    use bougie_lock::{ArtifactDigest, PhpPin, TargetArtifacts, ToolchainLock};
    use std::collections::BTreeMap;
    ToolchainLock {
        version: bougie_lock::FORMAT_VERSION,
        snapshot: fx.snapshot.clone(),
        php: PhpPin {
            constraint: "8.3.12".into(),
            version: "8.3.12".into(),
            flavor: "nts".into(),
        },
        extensions: BTreeMap::new(),
        services: BTreeMap::new(),
        targets: BTreeMap::from([(
            fx.target.clone(),
            TargetArtifacts {
                php: ArtifactDigest {
                    manifest_sha256: fx.manifest_sha.clone(),
                    blob_sha256: blob_sha,
                    manifest: None,
                },
                extensions: BTreeMap::new(),
                services: BTreeMap::new(),
            },
        )]),
    }
    .write(project)
    .unwrap();
}

fn write_composer_lock(project: &std::path::Path) {
    let composer_json = std::fs::read(project.join("composer.json")).unwrap();
    let hash = bougie_composer::lockfile::content_hash(&composer_json).unwrap();
    std::fs::write(
        project.join("composer.lock"),
        format!(r#"{{"content-hash":"{hash}","packages":[],"packages-dev":[]}}"#),
    )
    .unwrap();
}

#[test]
fn sync_locked_requires_composer_lock() {
    let env = TestEnv::new();
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();

    env.bougie()
        .current_dir(proj.path())
        .args(["sync", "--locked"])
        .assert()
        .failure()
        .stderr(contains("composer.lock not found and --locked is set"));
}

#[test]
fn sync_locked_requires_toolchain_lock() {
    let env = TestEnv::new();
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    write_composer_lock(proj.path());

    env.bougie()
        .current_dir(proj.path())
        .args(["sync", "--locked"])
        .assert()
        .failure()
        .stderr(contains("bougie.lock not found and --locked is set"));
}

#[test]
fn sync_locked_rejects_stale_composer_lock() {
    let env = TestEnv::new();
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    std::fs::write(
        proj.path().join("composer.lock"),
        r#"{"content-hash":"stale","packages":[],"packages-dev":[]}"#,
    )
    .unwrap();

    env.bougie()
        .current_dir(proj.path())
        .args(["sync", "--locked"])
        .assert()
        .failure()
        .stderr(contains(
            "composer.lock is out of sync with composer.json and --locked is set",
        ));
}

#[test]
fn sync_installs_php_from_fresh_toolchain_lock() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["sync", "--locked"])
        .assert()
        .success();

    assert_eq!(
        std::fs::read_to_string(proj.path().join("vendor/bougie/state/resolved"))
            .unwrap()
            .trim(),
        "8.3.12-nts"
    );

    let requests_before = runtime
        .block_on(fx.server.received_requests())
        .unwrap()
        .len();
    std::fs::remove_dir_all(proj.path().join("vendor")).unwrap();
    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["sync", "--offline"])
        .assert()
        .success();
    let requests_after = runtime
        .block_on(fx.server.received_requests())
        .unwrap()
        .len();
    assert_eq!(
        requests_after, requests_before,
        "locked offline sync must use the verified index cache"
    );
}

#[test]
fn sync_rejects_blob_digest_drift_from_toolchain_lock() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_toolchain_lock(proj.path(), &fx, "0".repeat(64));

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .arg("sync")
        .assert()
        .failure()
        .stderr(contains("blob sha256 mismatch"));
    assert!(!proj.path().join("vendor/bougie/state/resolved").exists());
}

#[test]
fn stale_toolchain_lock_warns_and_falls_back_to_floating_resolution() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"^8.3"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .arg("sync")
        .assert()
        .success()
        .stderr(contains("bougie.lock is stale: php constraint changed"));
}

#[test]
fn sync_locked_rejects_stale_toolchain_lock_without_fallback() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"^8.3"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let before = std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap();

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["sync", "--locked"])
        .assert()
        .failure()
        .stderr(contains("bougie.lock is stale and --locked is set"))
        .stderr(contains("php constraint changed"));

    assert_eq!(
        std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap(),
        before
    );
    assert!(!proj.path().join("vendor/bougie/state/resolved").exists());
}

#[test]
fn sync_lazily_adds_missing_current_target_to_lock() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.targets.clear();
    lock.write(proj.path()).unwrap();

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .arg("sync")
        .assert()
        .success()
        .stderr(contains("added current target"));

    let lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    assert!(lock.targets.contains_key(&fx.target));
}

#[test]
fn sync_locked_rejects_missing_target_without_extending_lock() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.targets.clear();
    lock.write(proj.path()).unwrap();
    let before = std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap();

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["sync", "--locked"])
        .assert()
        .failure()
        .stderr(contains("current target"))
        .stderr(contains("is not covered"));

    assert_eq!(
        std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap(),
        before
    );
    assert!(
        runtime
            .block_on(fx.server.received_requests())
            .unwrap()
            .is_empty(),
        "--locked must not fetch index data to extend bougie.lock"
    );
}

#[cfg(unix)]
#[test]
fn sync_locked_rejects_missing_service_digest() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    let config = std::fs::read_to_string(proj.path().join("bougie.toml")).unwrap();
    std::fs::write(
        proj.path().join("bougie.toml"),
        format!("{config}\n[services]\nredis = \"8.6.3\"\n"),
    )
    .unwrap();
    write_composer_lock(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.services.insert(
        "redis".into(),
        bougie_lock::ServicePin {
            constraint: "8.6.3".into(),
            version: "8.6.3".into(),
        },
    );
    lock.write(proj.path()).unwrap();

    env.bougie()
        .current_dir(proj.path())
        .args(["sync", "--locked"])
        .assert()
        .failure()
        .stderr(contains("current target has no digest for service redis"));

    assert!(
        runtime
            .block_on(fx.server.received_requests())
            .unwrap()
            .is_empty(),
        "--locked must not fetch a missing service digest"
    );
}

#[test]
fn sync_installs_exact_locked_extension_with_verified_digests() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12","ext-redis":"6.0.0"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.extensions.insert(
        "redis".into(),
        bougie_lock::ExtensionPin {
            constraint: "6.0.0".into(),
            version: "6.0.0".into(),
            origin: bougie_lock::ExtensionOrigin::Declared,
        },
    );
    lock.targets.get_mut(&fx.target).unwrap().extensions.insert(
        "redis".into(),
        bougie_lock::ArtifactDigest {
            manifest_sha256: fx.redis_manifest_sha.clone(),
            blob_sha256: fx.redis_blob_sha.clone(),
            manifest: None,
        },
    );
    lock.write(proj.path()).unwrap();

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .arg("sync")
        .assert()
        .success();

    let fragment = proj.path().join("vendor/bougie/conf.d/20-redis.ini");
    assert!(fragment.is_file());
    assert!(
        std::fs::read_to_string(fragment)
            .unwrap()
            .contains("ext-redis-6.0.0+php83-nts-")
    );
}

#[test]
fn sync_dry_run_changes_nothing() {
    let env = TestEnv::new();
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();

    env.bougie()
        .current_dir(proj.path())
        .args(["sync", "--dry-run"])
        .assert()
        .success();

    assert!(!proj.path().join("vendor/bougie/state/resolved").exists());
    assert!(!proj.path().join("vendor/bougie/bin").exists());
}

/// A project that pins no PHP anywhere is not an error: with nothing
/// installed, sync takes the newest published interpreter (the fixture
/// publishes one, 8.3.12). A second unpinned project on the same
/// `BOUGIE_HOME` then reuses that install instead of re-resolving.
#[test]
fn sync_without_require_php_uses_newest_then_reuses_it() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(proj.path().join("composer.json"), r"{}").unwrap();

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["--verbose", "sync"])
        .assert()
        .success()
        .stderr(contains("no php constraint set and no php installed"));

    let resolved = proj.path().join("vendor/bougie/state/resolved");
    assert_eq!(
        std::fs::read_to_string(&resolved).unwrap().trim(),
        "8.3.12-nts"
    );

    let other = tempfile::TempDir::new().unwrap();
    std::fs::write(other.path().join("composer.json"), r"{}").unwrap();

    env.bougie()
        .current_dir(other.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["--verbose", "sync"])
        .assert()
        .success()
        .stderr(contains("using the highest installed php 8.3.12"));

    assert_eq!(
        std::fs::read_to_string(other.path().join("vendor/bougie/state/resolved"))
            .unwrap()
            .trim(),
        "8.3.12-nts"
    );
}

fn bougie_at(
    env: &TestEnv,
    fx: &Fixture,
    trust: &std::path::Path,
    dir: &std::path::Path,
) -> assert_cmd::Command {
    let mut cmd = env.bougie();
    cmd.current_dir(dir)
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", trust);
    cmd
}

#[test]
fn lock_with_platform_writes_current_target() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform"])
        .assert()
        .success()
        .stdout(contains("wrote"));

    let lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    assert_eq!(lock.php.version, "8.3.12");
    assert_eq!(lock.snapshot, fx.snapshot);
    assert_eq!(lock.targets.keys().collect::<Vec<_>>(), [&fx.target]);
    assert_eq!(lock.targets[&fx.target].php.blob_sha256, fx.blob_sha);
    assert_eq!(
        lock.targets[&fx.target].php.manifest.as_deref(),
        Some(
            format!(
                "/targets/{}/manifests/php/8.3/php-8.3.12-{}-nts.json",
                fx.target, fx.target
            )
            .as_str()
        ),
        "the lock records where the pinned manifest lives"
    );
}

#[test]
fn lock_with_platform_all_targets_records_every_target() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform", "--all-targets"])
        .assert()
        .success();

    let lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    assert!(lock.targets.contains_key(&fx.target));
    assert!(lock.targets.contains_key(&fx.other_target));
}

#[test]
fn relock_keeps_other_targets_when_pins_are_unchanged() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform", "--all-targets"])
        .assert()
        .success();
    let before = std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap();

    // A plain re-lock on this machine must not drop the other target's
    // digests: nothing moved, so the file is unchanged.
    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform"])
        .assert()
        .success();
    assert_eq!(
        std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap(),
        before
    );
}

#[test]
fn lock_dry_run_reports_toolchain_changes_without_writing() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.php.version = "8.3.11".into();
    lock.write(proj.path()).unwrap();
    let before = std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap();

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform", "--dry-run"])
        .assert()
        .success()
        .stdout(contains("php 8.3.11 (nts) -> 8.3.12 (nts)"))
        .stdout(contains("would write bougie.lock"));
    assert_eq!(
        std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap(),
        before
    );
}

/// Lock `^8.3` with PHP pinned at 8.3.11, though 8.3.12 is published.
fn project_locked_at_older_php(
    env: &TestEnv,
    fx: &Fixture,
    trust: &std::path::Path,
) -> tempfile::TempDir {
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"^8.3"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    bougie_at(env, fx, trust, proj.path())
        .args(["lock", "--with-platform", "--upgrade-package", "php"])
        .assert()
        .success();
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.php.version = "8.3.11".into();
    lock.targets.clear();
    lock.write(proj.path()).unwrap();
    proj
}

#[test]
fn relock_keeps_a_pin_that_still_satisfies_its_constraint() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = project_locked_at_older_php(&env, &fx, &trust);

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform"])
        .assert()
        .success();
    let lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    assert_eq!(lock.php.version, "8.3.11");
    assert!(lock.targets.contains_key(&fx.target));
}

#[test]
fn relock_upgrade_moves_pins_to_the_newest_allowed() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);

    for flags in [&["--upgrade"][..], &["--upgrade-package", "php"][..]] {
        let proj = project_locked_at_older_php(&env, &fx, &trust);
        bougie_at(&env, &fx, &trust, proj.path())
            .args(["lock", "--with-platform"])
            .args(flags)
            .assert()
            .success()
            .stdout(contains("php 8.3.11 (nts) -> 8.3.12 (nts)"));
    }

    // Naming something else leaves PHP where it was, and says the name
    // matched nothing.
    let proj = project_locked_at_older_php(&env, &fx, &trust);
    bougie_at(&env, &fx, &trust, proj.path())
        .args(["lock", "--with-platform", "-P", "ext-nope"])
        .assert()
        .success()
        .stderr(contains("--upgrade-package nope matches nothing"));
    let lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    assert_eq!(lock.php.version, "8.3.11");
}

#[test]
fn sync_frozen_installs_a_stale_lock_as_written() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    // The lock says 8.3.12 while composer.json moved to ^8.3: --frozen
    // installs the lock without the staleness check or a fallback.
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"^8.3"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["sync", "--frozen"])
        .assert()
        .success()
        .stderr(contains("stale").not());
    assert_eq!(
        std::fs::read_to_string(proj.path().join("vendor/bougie/state/resolved"))
            .unwrap()
            .trim(),
        "8.3.12-nts"
    );
}

#[test]
fn sync_frozen_rejects_missing_target_without_extending_lock() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    let mut lock = bougie_lock::ToolchainLock::read(proj.path())
        .unwrap()
        .unwrap();
    lock.targets.clear();
    lock.write(proj.path()).unwrap();
    let before = std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap();

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["sync", "--frozen"])
        .assert()
        .failure()
        .stderr(contains("--frozen is set"))
        .stderr(contains("is not covered"));
    assert_eq!(
        std::fs::read_to_string(proj.path().join("bougie.lock")).unwrap(),
        before
    );
}

#[test]
fn run_locked_rejects_stale_lock_even_when_environment_is_present() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    write_toolchain_lock(proj.path(), &fx, fx.blob_sha.clone());
    bougie_at(&env, &fx, &trust, proj.path())
        .args(["sync", "--locked"])
        .assert()
        .success();

    // Loosen the constraint after syncing: the environment is present,
    // but the lock no longer matches the project.
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"^8.3"}}"#,
    )
    .unwrap();
    write_composer_lock(proj.path());

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["run", "--locked", "php", "-v"])
        .assert()
        .failure()
        .stderr(contains("bougie.lock is stale and --locked is set"));
}

#[test]
fn run_installs_the_locked_php_on_first_use() {
    let runtime = rt();
    let fx = runtime.block_on(build_fixture());
    let env = TestEnv::new();
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    // A wrong digest proves `bougie run`'s implicit sync goes through the
    // lock instead of floating past it.
    write_toolchain_lock(proj.path(), &fx, "0".repeat(64));

    bougie_at(&env, &fx, &trust, proj.path())
        .args(["run", "php", "-v"])
        .assert()
        .failure()
        .stderr(contains("blob sha256 mismatch"));
}

/// An index whose PHP 8.3.12 tag was republished: snapshot `V1` served
/// build A, the live root (`V2`) serves build B under the same tag. Both
/// snapshots stay on the server, as the publish pipeline keeps them.
struct Republished {
    server: MockServer,
    pub_pem: String,
    target: String,
    v1: String,
    a_manifest_path: String,
    a_manifest_sha: String,
    a_blob_sha: String,
    b_blob_sha: String,
}

async fn build_republished_fixture() -> Republished {
    let keys = ECDSAKeys::new(EllipticCurve::P256).unwrap();
    let pub_pem = keys.as_inner().public_key_to_pem().unwrap();
    let signer = keys.to_sigstore_signer().unwrap();
    let server = MockServer::start().await;
    let target = bougie::Triple::detect().unwrap().to_string();
    let tag = format!("php-8.3.12-{target}-nts");
    let (v1, v2) = ("20260501T000000Z".to_owned(), "20260509T000000Z".to_owned());

    let mut builds = Vec::new();
    for (version, script) in [
        (&v1, &b"#!/bin/sh\necho build-a\n"[..]),
        (&v2, &b"#!/bin/sh\necho build-b\n"[..]),
    ] {
        let (blob_bytes, blob_sha) = build_php_tarball_saying(script);
        let manifest_path =
            format!("/versions/{version}/targets/{target}/manifests/php/8.3/{tag}.json");
        let manifest_bytes = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "kind": "interpreter", "name": "php",
            "tag": tag, "version": "8.3.12", "target": target, "flavor": "nts",
            "abi": {"php":"8.3","zend_module_api_no":"20230831","zend_extension_api_no":"420230831"},
            "libc": {"family":"gnu","min":"2.17"},
            "blob": {"url": format!("{}/blobs/{blob_sha}", server.uri()), "sha256": blob_sha},
            "closure": [], "sapis": ["cli","fpm"]
        }))
        .unwrap();
        let manifest_sha = hex(&manifest_bytes);
        let section_bytes = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "name": "php", "kind": "interpreter", "target": target,
            "artifacts": [{
                "tag": tag, "version": "8.3.12", "flavor": "nts",
                "manifest": {"path": manifest_path, "sha256": manifest_sha},
                "yanked": false, "frozen": false
            }]
        }))
        .unwrap();
        for (p, body) in [
            (
                format!("/versions/{version}/targets/{target}/sections/interpreter/php.json"),
                section_bytes.clone(),
            ),
            (manifest_path.clone(), manifest_bytes),
            (format!("/blobs/{blob_sha}"), blob_bytes),
        ] {
            Mock::given(method("GET"))
                .and(path(p))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
                .mount(&server)
                .await;
        }
        builds.push((manifest_path, manifest_sha, blob_sha, section_bytes));
    }

    let live_section = &builds[1].3;
    let root_bytes = serde_json::to_vec(&serde_json::json!({
        "schema": 1, "version": v2, "generated": "2026-05-09T00:00:00Z",
        "targets": { target.clone(): {"sections": {
            "interpreter/php": {"sha256": hex(live_section), "size": live_section.len()}
        }}}
    }))
    .unwrap();
    let sig_b64 =
        base64::engine::general_purpose::STANDARD.encode(signer.sign(&root_bytes).unwrap());
    Mock::given(method("GET"))
        .and(path("/index.json"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(root_bytes)
                .insert_header("etag", "\"v2\""),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/index.json.sig"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(sig_b64.into_bytes()))
        .mount(&server)
        .await;

    let (a, b) = (builds.remove(0), builds.remove(0));
    Republished {
        server,
        pub_pem,
        target,
        v1,
        a_manifest_path: a.0,
        a_manifest_sha: a.1,
        a_blob_sha: a.2,
        b_blob_sha: b.2,
    }
}

/// A lock made against snapshot V1 (build A), with or without the
/// manifest path that newer bougie records.
fn write_lock_on_build_a(project: &std::path::Path, fx: &Republished, with_path: bool) {
    use bougie_lock::{ArtifactDigest, PhpPin, TargetArtifacts, ToolchainLock};
    use std::collections::BTreeMap;
    ToolchainLock {
        version: bougie_lock::FORMAT_VERSION,
        snapshot: fx.v1.clone(),
        php: PhpPin {
            constraint: "8.3.12".into(),
            version: "8.3.12".into(),
            flavor: "nts".into(),
        },
        extensions: BTreeMap::new(),
        services: BTreeMap::new(),
        targets: BTreeMap::from([(
            fx.target.clone(),
            TargetArtifacts {
                php: ArtifactDigest {
                    manifest_sha256: fx.a_manifest_sha.clone(),
                    blob_sha256: fx.a_blob_sha.clone(),
                    manifest: with_path.then(|| fx.a_manifest_path.clone()),
                },
                extensions: BTreeMap::new(),
                services: BTreeMap::new(),
            },
        )]),
    }
    .write(project)
    .unwrap();
}

fn sync_locked_on_build_a(with_path: bool) {
    sync_locked_on_build_a_over(with_path, false);
}

/// `b_in_old_layout`: build B is already installed at
/// `installs/8.3.12-nts`, where a bougie from before per-build install
/// directories put every build of the version.
fn sync_locked_on_build_a_over(with_path: bool, b_in_old_layout: bool) {
    let runtime = rt();
    let fx = runtime.block_on(build_republished_fixture());
    let env = TestEnv::new();
    let old_layout = env.home_path().join("installs/8.3.12-nts");
    if b_in_old_layout {
        std::fs::create_dir_all(old_layout.join("bin")).unwrap();
        std::fs::write(old_layout.join("bin/php"), "#!/bin/sh\necho build-b\n").unwrap();
    }
    let trust = write_trust_root(&env, &fx.pub_pem);
    let proj = tempfile::TempDir::new().unwrap();
    std::fs::write(
        proj.path().join("composer.json"),
        r#"{"require":{"php":"8.3.12"}}"#,
    )
    .unwrap();
    disable_baseline(proj.path());
    write_composer_lock(proj.path());
    write_lock_on_build_a(proj.path(), &fx, with_path);

    env.bougie()
        .current_dir(proj.path())
        .env("BOUGIE_INDEX_URL", fx.server.uri())
        .env("BOUGIE_TRUST_ROOT_PATH", &trust)
        .args(["sync", "--locked"])
        .assert()
        .success();

    let fetched: Vec<String> = runtime
        .block_on(fx.server.received_requests())
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert!(
        fetched.contains(&format!("/blobs/{}", fx.a_blob_sha)),
        "installs the locked build: {fetched:?}"
    );
    assert!(
        !fetched.contains(&format!("/blobs/{}", fx.b_blob_sha)),
        "never fetches the republished build: {fetched:?}"
    );
    let build_dir = format!("8.3.12-nts-{}", &fx.a_blob_sha[..8]);
    let php = env
        .home_path()
        .join("installs")
        .join(&build_dir)
        .join("bin/php");
    let installed =
        std::fs::read_to_string(&php).unwrap_or_else(|e| panic!("reading {}: {e}", php.display()));
    assert!(installed.contains("build-a"), "{installed}");
    let marker =
        std::fs::read_to_string(proj.path().join("vendor/bougie/state/resolved-install")).unwrap();
    assert_eq!(
        marker.trim(),
        build_dir,
        "the project runs the locked build"
    );
    if b_in_old_layout {
        let other = std::fs::read_to_string(old_layout.join("bin/php")).unwrap();
        assert!(
            other.contains("build-b"),
            "the other build is left alone: {other}"
        );
    }
}

#[test]
fn locked_sync_installs_its_build_beside_another_build_of_the_version() {
    sync_locked_on_build_a_over(true, true);
}

#[test]
fn locked_sync_installs_the_pinned_build_after_its_tag_is_republished() {
    sync_locked_on_build_a(true);
}

#[test]
fn locked_sync_finds_a_republished_build_through_the_lock_snapshot() {
    // A lock written before `manifest` paths were recorded.
    sync_locked_on_build_a(false);
}
