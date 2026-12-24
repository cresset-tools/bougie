//! Framework-specific fixups that let a project generate correct absolute URLs
//! when it's served on a public `*.bougie.show` share host (or the local
//! `*.bougie.run` dev host) instead of the host baked into its stored config.
//!
//! Most frameworks (Laravel, Symfony, plain PHP) already build URLs from the
//! request (`Host` + `X-Forwarded-Proto`), so they need nothing. **`WordPress`**
//! stores absolute URLs (the `home`/`siteurl` options, Bedrock's `WP_HOME`, and
//! links saved in post content) and redirects to them; it gets a must-use
//! plugin, `bougie-share.php`, that swaps the local origin for the share origin
//! on share requests — see the plugin's own header for the mechanism.
//!
//! **Magento** builds absolute URLs from the configured `base_url`, not
//! the request — so a share of a Magento store would emit `bougie.run` links on
//! a `bougie.show` page. We fix that by installing a tiny Magento module
//! (`Bougie_Share`) whose plugin re-hosts `Store::getBaseUrl` onto the request,
//! gated to bougie-served hostnames.
//!
//! Why a module and not an `env.php`/DB write (the two approaches we rejected):
//! Magento's `ConfigChangeDetector` hashes the deployment config's
//! `system`/`scopes`/`themes` sections, so writing `base_url` into `env.php`'s
//! `system` block throws "the configuration file has changed" (HTTP 500); and
//! the `{{base_url}}` placeholder is *resolved and frozen* by the config cache
//! at warm time, so it can't be per-request. A plugin runs at request time,
//! after the config cache, touching no stored config at all — so it's
//! per-request, never trips the detector, and lets the config cache stay on.
//!
//! A second plugin lets the admin answer on bougie hosts: Magento matches the
//! admin host against the *configured* base URL, which the first plugin doesn't
//! reach, so the admin would 404 on a share.
//!
//! Installing or updating the module also clears the generated code that bakes
//! in the plugin list (see [`STALE_GENERATED`]); `cache:flush` alone leaves the
//! old interceptors in place and the plugins never run.
//!
//! The module is inert on any non-bougie host, so it's safe to leave installed;
//! we deploy it once (idempotent) and never tear it down.

use std::fs;
use std::path::{Path, PathBuf};

use eyre::{Result, WrapErr};

/// The bundled `Bougie_Share` module sources, embedded at build time and written
/// into `app/code/Bougie/Share/` on deploy.
const MODULE_FILES: &[(&str, &str)] = &[
    (
        "registration.php",
        include_str!("share_assets/magento/registration.php"),
    ),
    (
        "etc/module.xml",
        include_str!("share_assets/magento/etc/module.xml"),
    ),
    (
        "etc/di.xml",
        include_str!("share_assets/magento/etc/di.xml"),
    ),
    (
        "Model/BougieHost.php",
        include_str!("share_assets/magento/Model/BougieHost.php"),
    ),
    (
        "Plugin/RequestRelativeBaseUrl.php",
        include_str!("share_assets/magento/Plugin/RequestRelativeBaseUrl.php"),
    ),
    (
        "Plugin/BougieHostIsBackend.php",
        include_str!("share_assets/magento/Plugin/BougieHostIsBackend.php"),
    ),
];

/// Generated code that bakes in the plugin list, relative to the project
/// root: the compiled-plugin cache (Mage-OS ships
/// `creatuity/magento2-interceptors`, which writes it and generates
/// interceptors that call plugins directly) and the interceptors of the
/// classes `Bougie_Share` plugs into. `cache:flush` clears neither, so a
/// module installed after they were built never runs. Magento regenerates
/// them on the next request outside production mode.
const STALE_GENERATED: &[&str] = &[
    "generated/metadata/staticcache",
    "generated/code/Magento/Store/Model/Store",
    "generated/code/Magento/Backend/App/Area/FrontNameResolver",
];

/// The `WordPress` must-use plugin; written as `<mu-plugins>/bougie-share.php`.
const WORDPRESS_PLUGIN: &str = include_str!("share_assets/wordpress/bougie-share.php");

/// Directories a classic (non-Composer) `WordPress` install commonly lives in,
/// relative to the project root.
const WORDPRESS_ROOTS: &[&str] = &[
    ".",
    "web",
    "public",
    "htdocs",
    "public_html",
    "wordpress",
    "wp",
];

/// What `ensure` did, so the caller can log a one-liner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixupOutcome {
    /// The project needs no share fixup (neither Magento nor `WordPress`).
    NotApplicable,
    /// The fixup was already in place — nothing to do.
    AlreadyInstalled,
    /// The Magento `Bougie_Share` module was (re)deployed and the caches that
    /// would hide its plugins cleared. `warnings` says what still needs doing
    /// by hand, if anything.
    Installed { warnings: Vec<String> },
    /// The `WordPress` `bougie-share.php` must-use plugin was (re)written.
    InstalledWordPress,
}

/// Ensure `project` has whatever share fixup its framework needs. Idempotent.
///
/// Returns the [`FixupOutcome`]; deploying the Magento module writes files under
/// `app/code/Bougie/Share/`, enables it via the (gitignored) `app/etc/env.php`
/// `modules` map, and flushes the config cache once so the plugin is picked up.
pub fn ensure(project: &Path) -> Result<FixupOutcome> {
    if let Some(mu_plugins) = wordpress_mu_plugins_dir(project) {
        return ensure_wordpress(&mu_plugins);
    }
    if !is_magento(project) {
        return Ok(FixupOutcome::NotApplicable);
    }

    let files_changed = write_module_files(project)?;
    let enabled_now = enable_in_env_php(project)?;

    if files_changed || enabled_now {
        // The plugin lists Magento compiled (generated code, config cache)
        // predate the module or this version of it; clear them so the next
        // request rebuilds them with its plugins. Best-effort: a failure here
        // shouldn't sink the share, so it becomes a warning to act on.
        let mut warnings = Vec::new();
        if let Some(w) = clear_stale_generated(project) {
            warnings.push(w);
        }
        if let Err(e) = magento::cache_flush(project) {
            warnings.push(format!(
                "installed the Bougie_Share module but `bin/magento cache:flush` failed ({e:#}); \
                 if share URLs look wrong, run `bougie run -- bin/magento cache:flush`"
            ));
        }
        Ok(FixupOutcome::Installed { warnings })
    } else {
        Ok(FixupOutcome::AlreadyInstalled)
    }
}

/// Write `bougie-share.php` into `mu_plugins` unless it is already there
/// byte-for-byte. `WordPress` loads every top-level PHP file in that directory
/// on every request, so there is nothing to enable or flush.
fn ensure_wordpress(mu_plugins: &Path) -> Result<FixupOutcome> {
    let dest = mu_plugins.join("bougie-share.php");
    if fs::read_to_string(&dest).ok().as_deref() == Some(WORDPRESS_PLUGIN) {
        return Ok(FixupOutcome::AlreadyInstalled);
    }
    fs::create_dir_all(mu_plugins)
        .wrap_err_with(|| format!("creating {}", mu_plugins.display()))?;
    write_project_file(&dest, WORDPRESS_PLUGIN)?;
    Ok(FixupOutcome::InstalledWordPress)
}

/// Where this project's `WordPress` loads must-use plugins from, if it is a
/// `WordPress` project at all.
///
/// - **Composer-managed (Bedrock and similar):** `composer.json`'s
///   `extra.installer-paths` names the mu-plugins directory for
///   `type:wordpress-muplugin` (Bedrock: `web/app/mu-plugins/{$name}/`).
/// - **Classic:** a directory holding both `wp-settings.php` and `wp-content/`
///   — the core files and the content directory side by side.
fn wordpress_mu_plugins_dir(project: &Path) -> Option<PathBuf> {
    if let Some(dir) = composer_mu_plugins_dir(project) {
        return Some(dir);
    }
    WORDPRESS_ROOTS
        .iter()
        .map(|rel| project.join(rel))
        .find_map(|root| {
            (root.join("wp-settings.php").is_file() && root.join("wp-content").is_dir())
                .then(|| root.join("wp-content/mu-plugins"))
        })
}

fn composer_mu_plugins_dir(project: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(project.join("composer.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let paths = json.get("extra")?.get("installer-paths")?.as_object()?;
    paths.iter().find_map(|(path, matchers)| {
        let is_mu = matchers
            .as_array()?
            .iter()
            .any(|m| m.as_str() == Some("type:wordpress-muplugin"));
        // `web/app/mu-plugins/{$name}/` → `web/app/mu-plugins`
        let dir = path.split("{$name}").next()?.trim_end_matches('/');
        (is_mu && !dir.is_empty()).then(|| project.join(dir))
    })
}

/// Remove [`STALE_GENERATED`] so Magento regenerates it with the module's
/// plugins. Under a full `setup:di:compile` (production) Magento can't
/// regenerate missing classes, so leave it and say to recompile instead.
/// Returns a warning when something is left for the user to do.
fn clear_stale_generated(project: &Path) -> Option<String> {
    if project.join("generated/metadata/global.php").is_file() {
        return Some(
            "installed the Bougie_Share module, but this store runs compiled DI; run \
             `bougie run -- bin/magento setup:di:compile` for share URLs to work"
                .to_owned(),
        );
    }
    let mut failed = Vec::new();
    for rel in STALE_GENERATED {
        let path = project.join(rel);
        match fs::remove_dir_all(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => failed.push(format!("{} ({e})", path.display())),
        }
    }
    (!failed.is_empty()).then(|| {
        format!(
            "installed the Bougie_Share module but couldn't clear generated code: {}; \
             remove it by hand if share URLs look wrong",
            failed.join(", ")
        )
    })
}

/// A project is Magento if it ships the `bin/magento` CLI entrypoint.
fn is_magento(project: &Path) -> bool {
    project.join("bin/magento").is_file()
}

/// Write the bundled module sources under `app/code/Bougie/Share/`. Returns
/// `true` if any file was created or its contents changed (so the caller knows
/// whether a cache flush is warranted).
fn write_module_files(project: &Path) -> Result<bool> {
    let module_dir = project.join("app/code/Bougie/Share");
    let mut changed = false;
    for (rel, contents) in MODULE_FILES {
        let dest = module_dir.join(rel);
        if fs::read_to_string(&dest).ok().as_deref() == Some(*contents) {
            continue; // already byte-identical
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("creating {}", parent.display()))?;
        }
        write_project_file(&dest, contents)?;
        changed = true;
    }
    Ok(changed)
}

/// Enable `Bougie_Share` by adding it to the `modules` map in `app/etc/env.php`
/// (never `config.php`). `env.php` is the gitignored, environment-specific
/// deployment config; Magento merges its `modules` map over `config.php`, and
/// `modules` is not one of the `ConfigChangeDetector` sections — so this is a
/// zero-committed-footprint enable that never trips the detector. Returns `true`
/// if the file was modified.
fn enable_in_env_php(project: &Path) -> Result<bool> {
    let path = project.join("app/etc/env.php");
    let content = fs::read_to_string(&path)
        .wrap_err_with(|| format!("reading {} to enable Bougie_Share", path.display()))?;

    let Some(updated) = with_module_enabled(&content) else {
        return Ok(false); // already listed — leave the user's value untouched
    };
    write_project_file(&path, updated)?;
    Ok(true)
}

/// Replace a file in the served project atomically, keeping its mode.
/// The site is live while `share` runs: PHP reads `env.php`, the mu-plugin
/// and module files on every request, so an in-place truncate could serve
/// a request from an empty file, and a kill mid-write left the shop broken.
fn write_project_file(path: &Path, contents: impl AsRef<[u8]>) -> Result<()> {
    let opts = bougie_fs::atomic::Options {
        mode: bougie_fs::atomic::Mode::Preserve,
        sync: false,
    };
    bougie_fs::atomic::write_with(path, contents, opts)
}

/// Pure transform: return `env.php` contents with `'Bougie_Share' => 1` added to
/// the `modules` map, or `None` if the module is already listed (so we neither
/// duplicate the key nor override a user's explicit `=> 0`).
///
/// Magento writes `env.php` with `var_export`, so the `modules` map is
/// `'modules' => \n array ( ... )`. We insert our entry as the first element,
/// matching that formatting; if there's no `modules` map we append a fresh one
/// before the closing paren of the returned array.
fn with_module_enabled(content: &str) -> Option<String> {
    if content.contains("'Bougie_Share'") {
        return None;
    }

    // Locate the body of the existing `modules` map, if any. Magento writes
    // `env.php` with `var_export` (2 spaces/level), so a module entry — a
    // depth-2 element — is always four-space indented.
    if let Some(body_start) = modules_body_start(content) {
        let entry = "    'Bougie_Share' => 1,\n";
        let mut out = String::with_capacity(content.len() + entry.len());
        out.push_str(&content[..body_start]);
        out.push_str(entry);
        out.push_str(&content[body_start..]);
        return Some(out);
    }

    // No `modules` map at all: splice a fresh block in before the outer array's
    // closing `)`/`]` at end of file.
    let close = outer_array_close(content)?;
    let block = "  'modules' => \n  array (\n    'Bougie_Share' => 1,\n  ),\n";
    let mut out = String::with_capacity(content.len() + block.len());
    out.push_str(&content[..close]);
    out.push_str(block);
    out.push_str(&content[close..]);
    Some(out)
}

/// Byte offset just after the `array (` / `[` that opens the `modules` map's
/// body (i.e. the start of the first element's line), or `None` if there's no
/// `modules` key.
fn modules_body_start(content: &str) -> Option<usize> {
    let key = content.find("'modules'")?;
    let after = &content[key..];
    // The array opener following the key, whichever syntax the file uses.
    let (open_rel, open_len) = ["array (", "array(", "["]
        .iter()
        .filter_map(|tok| after.find(tok).map(|i| (i, tok.len())))
        .min_by_key(|(i, _)| *i)?;
    let open_end = key + open_rel + open_len;
    // Skip to just past the newline that follows the opener.
    let nl = content[open_end..].find('\n')?;
    Some(open_end + nl + 1)
}

/// Byte offset of the outer (returned) array's closing `)` or `]` — the last one
/// in the file, before any trailing `;`/whitespace.
fn outer_array_close(content: &str) -> Option<usize> {
    content.rfind([')', ']'])
}

mod magento {
    use std::path::Path;
    use std::process::Command;

    use eyre::{Result, WrapErr, eyre};

    use crate::commands::env;

    /// Run `bin/magento cache:flush` in the project environment, using the same
    /// resolved project PHP + env that `bougie run` would give a child (so the
    /// tenant's DB/cache service vars are present). Output is captured — only
    /// surfaced on failure — so it never clutters the share banner.
    pub fn cache_flush(project: &Path) -> Result<()> {
        let php = env::resolve_php_bin(project)
            .ok_or_else(|| eyre!("could not resolve the project PHP interpreter"))?;
        let out = Command::new(&php)
            .arg(project.join("bin/magento"))
            .arg("cache:flush")
            .current_dir(project)
            .envs(env::project_script_env(project, true))
            .output()
            .wrap_err("spawning bin/magento cache:flush")?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(eyre!(
                "bin/magento cache:flush {}: {}",
                out.status,
                stderr.trim()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    #[test]
    fn clears_generated_code_that_hides_the_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        let cached = p.join("generated/metadata/staticcache/global_compiled_plugins.php");
        let interceptor = p.join("generated/code/Magento/Store/Model/Store/Interceptor.php");
        let unrelated = p.join("generated/code/Magento/Catalog/Model/Product/Interceptor.php");
        for f in [&cached, &interceptor, &unrelated] {
            touch(f, "<?php");
        }
        assert_eq!(clear_stale_generated(p), None);
        assert!(!cached.exists() && !interceptor.exists());
        assert!(unrelated.exists(), "only the affected classes are cleared");
        // Nothing left to clear is fine too.
        assert_eq!(clear_stale_generated(p), None);
    }

    #[test]
    fn compiled_di_is_left_alone_with_a_warning() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        let interceptor = p.join("generated/code/Magento/Store/Model/Store/Interceptor.php");
        touch(&interceptor, "<?php");
        touch(&p.join("generated/metadata/global.php"), "<?php");
        let warning = clear_stale_generated(p).expect("a warning");
        assert!(warning.contains("setup:di:compile"), "{warning}");
        assert!(interceptor.exists(), "production can't regenerate it");
    }

    #[test]
    fn bedrock_uses_the_composer_mu_plugins_path() {
        let tmp = tempfile::tempdir().unwrap();
        touch(
            &tmp.path().join("composer.json"),
            r#"{"extra":{"installer-paths":{
                "web/app/mu-plugins/{$name}/":["type:wordpress-muplugin"],
                "web/app/plugins/{$name}/":["type:wordpress-plugin"]}}}"#,
        );
        assert_eq!(
            wordpress_mu_plugins_dir(tmp.path()),
            Some(tmp.path().join("web/app/mu-plugins"))
        );
    }

    #[test]
    fn classic_install_found_in_a_docroot_subdir() {
        let tmp = tempfile::tempdir().unwrap();
        touch(&tmp.path().join("public/wp-settings.php"), "<?php");
        fs::create_dir_all(tmp.path().join("public/wp-content")).unwrap();
        assert_eq!(
            wordpress_mu_plugins_dir(tmp.path()),
            Some(tmp.path().join("public/wp-content/mu-plugins"))
        );
    }

    #[test]
    fn non_wordpress_project_is_not_detected() {
        let tmp = tempfile::tempdir().unwrap();
        touch(
            &tmp.path().join("composer.json"),
            r#"{"require":{"laravel/framework":"^11"}}"#,
        );
        assert_eq!(wordpress_mu_plugins_dir(tmp.path()), None);
    }

    #[test]
    fn wordpress_plugin_install_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let mu = tmp.path().join("wp-content/mu-plugins");
        assert_eq!(
            ensure_wordpress(&mu).unwrap(),
            FixupOutcome::InstalledWordPress
        );
        assert_eq!(
            ensure_wordpress(&mu).unwrap(),
            FixupOutcome::AlreadyInstalled
        );
        assert_eq!(
            fs::read_to_string(mu.join("bougie-share.php")).unwrap(),
            WORDPRESS_PLUGIN
        );
    }

    // A trimmed but faithful Magento `env.php` (var_export formatting).
    const ENV_WITH_MODULES: &str = "<?php\nreturn array (\n  'backend' => \n  array (\n    'frontName' => 'admin',\n  ),\n  'modules' => \n  array (\n    'Magento_TwoFactorAuth' => 0,\n  ),\n);\n";

    const ENV_NO_MODULES: &str = "<?php\nreturn array (\n  'backend' => \n  array (\n    'frontName' => 'admin',\n  ),\n  'install' => \n  array (\n    'date' => 'x',\n  ),\n);\n";

    #[test]
    fn inserts_into_existing_modules_map() {
        let out = with_module_enabled(ENV_WITH_MODULES).expect("should modify");
        assert!(out.contains("'Bougie_Share' => 1,"));
        // Inserted as the first element of the modules map, four-space indented.
        assert!(
            out.contains("array (\n    'Bougie_Share' => 1,\n    'Magento_TwoFactorAuth' => 0,")
        );
        // Still valid: only the modules map grew.
        assert!(out.contains("'Magento_TwoFactorAuth' => 0,"));
    }

    #[test]
    fn adds_a_modules_map_when_absent() {
        let out = with_module_enabled(ENV_NO_MODULES).expect("should modify");
        assert!(out.contains("'modules' => \n  array (\n    'Bougie_Share' => 1,\n  ),"));
        // Spliced before the outer array close, so the file still ends `);`.
        assert!(out.trim_end().ends_with(");"));
    }

    #[test]
    fn idempotent_when_already_listed() {
        let already = ENV_WITH_MODULES.replace(
            "'Magento_TwoFactorAuth' => 0,",
            "'Magento_TwoFactorAuth' => 0,\n    'Bougie_Share' => 1,",
        );
        assert_eq!(with_module_enabled(&already), None);
    }

    #[test]
    fn respects_an_explicit_disable() {
        let disabled =
            ENV_WITH_MODULES.replace("'Magento_TwoFactorAuth' => 0,", "'Bougie_Share' => 0,");
        // Present (even as 0) → we don't touch it.
        assert_eq!(with_module_enabled(&disabled), None);
    }

    #[test]
    fn handles_short_array_syntax() {
        let short =
            "<?php\nreturn [\n  'modules' => [\n    'Magento_TwoFactorAuth' => 0,\n  ],\n];\n";
        let out = with_module_enabled(short).expect("should modify");
        assert!(out.contains("'Bougie_Share' => 1,"));
        assert!(out.contains("'Magento_TwoFactorAuth' => 0,"));
    }
}
