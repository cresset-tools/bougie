use bougie_cli::OutputFormat;
use bougie_cli::PhpPrefArgs;
use bougie_composer_resolver::{
    InstallOptions, InstallSummary, PlatformIgnore, ResolutionStrategy,
};
use bougie_config::{ExtensionPin, ProjectConfig, load_project};
use bougie_errors::BougieError;
use bougie_fetch::DownloadBar;
use bougie_fs::state::{
    GlobalState, clear_project_resolved_php_path, write_project_resolved,
    write_project_resolved_php_path,
};
use bougie_fs::store::list_installed;
use bougie_installer::baseline::{self, BaselineFilter};
use bougie_installer::conf_d;
use bougie_installer::install::{
    ExpectedArtifact, InstalledExt, InstalledPhp, backend_for, backend_for_locked,
    install_baseline_into_with_backend, install_extension_with_backend_verified,
    install_extension_with_requires_bar, install_php_with_backend,
    install_php_with_backend_verified, preinstall_into_with_backend,
};
use bougie_lock::ToolchainLock;

pub use super::locked_toolchain::LockPolicy;
use bougie_output::changelog::{fmt_elapsed as fmt_ms, plural};
use bougie_output::output::{Render, emit};
use bougie_paths::Paths;
use bougie_php_discovery::{
    PhpPreference, Requirement, Selection, SelectionContext, SystemPhp, discover, probe, select,
};
use bougie_platform::target::Triple;
use bougie_resolver::{ResolveOptions, intersect_php};
use bougie_version::request::{Flavor, Request, VersionLike};
use bougie_version::version::{PartialVersion, Version};
use composer_semver::Constraint;
use eyre::{Result, WrapErr, eyre};
use serde::Serialize;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

/// How sync should choose the PHP interpreter — the resolved
/// preference (CLI flags over `[php] managed` config), whether
/// downloading a managed PHP is permitted, and the selection context
/// (project-configuring sync vs one-off `bougie run`).
#[derive(Debug, Clone, Copy)]
pub struct PhpResolution {
    pub preference: PhpPreference,
    pub downloads: bool,
    pub context: SelectionContext,
}

impl PhpResolution {
    /// Resolve from the shared `--managed-php`/`--no-managed-php`/
    /// `--no-php-downloads` flags, falling back to `[php] managed` /
    /// `[php] downloads` config. `context` is per entry point: the
    /// `bougie run` implicit syncs are one-off, everything else
    /// configures the project.
    pub fn from_args(
        args: PhpPrefArgs,
        project: &ProjectConfig,
        context: SelectionContext,
    ) -> Result<Self> {
        let cfg = &project.bougie.php;
        let preference =
            PhpPreference::resolve(args.managed_php, args.no_managed_php, cfg.managed)?;
        let downloads = if args.no_php_downloads {
            false
        } else {
            cfg.downloads.unwrap_or(true)
        };
        Ok(Self {
            preference,
            downloads,
            context,
        })
    }

    /// Force a bougie-managed PHP (installed or downloaded) — used by
    /// callers that must install bougie's ABI-controlled extensions
    /// (e.g. `bougie ext add`), which a foreign system build can't take.
    pub fn only_managed() -> Self {
        Self {
            preference: PhpPreference::OnlyManaged,
            downloads: true,
            context: SelectionContext::Project,
        }
    }
}

/// Whether sync selected a bougie-managed PHP or a system one.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PhpSourceKind {
    Managed,
    System,
}

#[derive(Debug, Serialize)]
pub struct SyncResult {
    pub schema_version: u32,
    /// Whether the resolved PHP is bougie-managed or a system install.
    pub php_source: PhpSourceKind,
    /// True when a one-off `bougie run` selected a system PHP for this
    /// invocation only: nothing was pinned into project state (no
    /// `resolved` / `resolved-php-path` markers). Serialized only when
    /// set, so the json-v1 shape is unchanged for every pinned sync.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub php_ephemeral: bool,
    pub php_version: String,
    pub php_flavor: String,
    pub install_path: PathBuf,
    pub resolved_path: PathBuf,
    pub shims_dir: PathBuf,
    /// Extensions auto-installed from `composer.json`'s `require.ext-*`
    /// — i.e. project-required extensions that weren't already provided
    /// by the core/baseline sets. Built-in (statically-linked) entries
    /// like `ext-pcre` are filtered out before this list is populated.
    pub installed_extensions: Vec<String>,
    /// Vendor packages freshly downloaded during this sync. `None` when
    /// the project has no `composer.lock` packages (empty project).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor_packages_installed: Option<u32>,
    /// Vendor packages that were already present in `vendor/` and
    /// matched the lock (incremental no-op). `None` same as above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor_packages_up_to_date: Option<u32>,
    /// Vendor packages removed (were present but no longer in lock).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor_packages_removed: Option<u32>,
    /// Total packages in the resolution (`composer.lock`). Drives the
    /// uv-style `Resolved N packages` line. Filled in by `run` /
    /// `run_with_default_fallback`; `ensure_synced` leaves it at 0.
    pub resolved_packages: usize,
    /// Wall-clock of the resolution phase (lock load / resolve), in
    /// milliseconds. Filled in by the entry points, 0 from `ensure_synced`.
    pub resolve_ms: f64,
    /// Wall-clock of the vendor materialize/audit phase, in milliseconds.
    pub audit_ms: f64,
}

impl Render for SyncResult {
    fn render_text(&self, w: &mut dyn Write) -> io::Result<()> {
        use bougie_output::list_format::writeln_dim;

        // uv-style summary, printed grey (dimmed): the resolution size,
        // then what materializing vendor/ actually did. The
        // PHP/composer/shims toolchain detail is demoted to `--verbose`
        // so a steady-state sync stays terse. Color degrades to plain
        // automatically on a non-color TTY or under `NO_COLOR`.
        writeln_dim(
            w,
            &format!(
                "Resolved {} {} in {}",
                self.resolved_packages,
                plural(self.resolved_packages as u64, "package", "packages"),
                fmt_ms(self.resolve_ms),
            ),
        )?;
        match (
            self.vendor_packages_installed,
            self.vendor_packages_up_to_date,
        ) {
            (Some(installed), _) if installed > 0 => {
                let removed = self.vendor_packages_removed.unwrap_or(0);
                let removed_s = if removed > 0 {
                    format!(", {removed} removed")
                } else {
                    String::new()
                };
                writeln_dim(
                    w,
                    &format!(
                        "Installed {installed} {} in {}{removed_s}",
                        plural(u64::from(installed), "package", "packages"),
                        fmt_ms(self.audit_ms),
                    ),
                )?;
            }
            (Some(_), Some(up_to_date)) if up_to_date > 0 => {
                writeln_dim(
                    w,
                    &format!(
                        "Audited {up_to_date} {} in {}",
                        plural(u64::from(up_to_date), "package", "packages"),
                        fmt_ms(self.audit_ms),
                    ),
                )?;
            }
            _ => {}
        }

        if bougie_output::output::verbose() {
            let label = match (self.php_source, self.php_ephemeral) {
                (PhpSourceKind::Managed, _) => "php",
                (PhpSourceKind::System, false) => "system php",
                (PhpSourceKind::System, true) => "system php (this run only)",
            };
            writeln_dim(
                w,
                &format!(
                    "  {label} {}-{} at {}",
                    self.php_version,
                    self.php_flavor,
                    self.install_path.display()
                ),
            )?;
            if !self.installed_extensions.is_empty() {
                writeln_dim(
                    w,
                    &format!(
                        "  extensions from composer.json: {}",
                        self.installed_extensions.join(", ")
                    ),
                )?;
            }
            writeln_dim(w, &format!("  shims at {}", self.shims_dir.display()))?;
        }
        Ok(())
    }
}

/// Ensure `composer.lock` exists before PHP inference runs. If the
/// lock is absent and `composer.json` has non-platform requires,
/// resolve and write the lock now. The lock must exist before
/// `resolve_php_inputs` so that `infer_php::infer()` can read it.
///
/// - `offline = true` + no lock → hard error.
/// - `offline = true` + lock exists → no-op (the lock is already
///   there, inference + install will use it).
/// - `dry_run = true` → report intent to stderr but skip the write.
fn ensure_lock(
    paths: &Paths,
    project_root: &std::path::Path,
    offline: bool,
    lock_mode: LockPolicy,
    dry_run: bool,
    resolution: ResolutionStrategy,
    ignore_platform: &PlatformIgnore,
) -> Result<()> {
    let lock_path = project_root.join("composer.lock");
    if lock_mode == LockPolicy::Frozen {
        // Use composer.lock as written, without the content-hash check.
        if lock_path.is_file() || !composer_json_has_external_requires(project_root) {
            return Ok(());
        }
        return Err(eyre!(
            "composer.lock not found and --frozen is set; run `bougie lock` and commit the result"
        ));
    }
    if lock_mode == LockPolicy::Locked {
        if !lock_path.is_file() {
            return Err(eyre!(
                "composer.lock not found and --locked is set; run `bougie lock` and commit the result"
            ));
        }
        let composer_json_path = project_root.join("composer.json");
        let composer_json_bytes = std::fs::read(&composer_json_path).map_err(|error| {
            eyre!(
                "{} not found and --locked is set: {error}",
                composer_json_path.display()
            )
        })?;
        let lock = bougie_composer::lockfile::Lock::read(&lock_path)?;
        let Some(expected) = lock.content_hash.as_deref() else {
            return Err(eyre!(
                "composer.lock has no content-hash, so --locked cannot prove it is up to date; run `bougie lock`"
            ));
        };
        let actual = bougie_composer::lockfile::content_hash(&composer_json_bytes)?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(eyre!(
                "composer.lock is out of sync with composer.json and --locked is set (content-hash {expected} -> {actual}); run `bougie lock` and commit the result"
            ));
        }
        return Ok(());
    }
    if lock_path.is_file() {
        return Ok(());
    }
    // No lock yet — check whether composer.json has any external
    // (non-platform) requires worth resolving.
    if !composer_json_has_external_requires(project_root) {
        return Ok(());
    }
    if offline {
        return Err(eyre!(
            "composer.lock not found and --offline is set; run `bougie sync` \
             online once to create it, or commit a composer.lock"
        ));
    }
    if dry_run {
        eprintln!(
            "would resolve composer.json and write composer.lock \
             (no lock file present)"
        );
        return Ok(());
    }
    eprintln!(
        "composer.lock not found; resolving composer.json \
         and writing a fresh composer.lock…"
    );
    super::composer_update::resolve_and_write_lock_partial(
        paths,
        project_root,
        None,
        resolution,
        ignore_platform,
    )?;
    Ok(())
}

/// Returns `true` when `composer.json` has at least one non-platform
/// require (i.e. a `vendor/package` dependency). Platform keys (`php`,
/// `ext-*`, `lib-*`, `composer-*`) don't trigger a resolve because the
/// resolver only handles real packages.
fn composer_json_has_external_requires(project_root: &std::path::Path) -> bool {
    let Ok(text) = std::fs::read_to_string(project_root.join("composer.json")) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let Some(require) = v.get("require").and_then(serde_json::Value::as_object) else {
        return false;
    };
    require.keys().any(|k| k.contains('/'))
}

/// Materialize `vendor/` from `composer.lock`. Returns `None` when
/// there is no lock file (project with no packages at all). `hooks` runs
/// opted-in root scripts during the install lifecycle (`None` = off).
fn install_vendor(
    paths: &Paths,
    project_root: &std::path::Path,
    hooks: Option<&dyn bougie_composer_resolver::ScriptHooks>,
    patches: Option<&composer_patches::PatchPlan>,
) -> Result<Option<InstallSummary>> {
    let lock_path = project_root.join("composer.lock");
    if !lock_path.is_file() {
        return Ok(None);
    }
    let summary = bougie_composer_resolver::install_from_lock_with_patches(
        paths,
        project_root,
        InstallOptions::default(),
        hooks,
        patches,
    )?;
    Ok(Some(summary))
}

/// Count the total number of packages in `composer.lock` (packages +
/// packages-dev). Returns 0 when the lock is absent or unparseable.
fn count_lock_packages(project_root: &std::path::Path) -> usize {
    let Ok(text) = std::fs::read_to_string(project_root.join("composer.lock")) else {
        return 0;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return 0;
    };
    let count_arr = |key: &str| -> usize {
        v.get(key)
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len)
    };
    count_arr("packages") + count_arr("packages-dev")
}

#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
pub fn run(
    project_root: &Path,
    format: OutputFormat,
    offline: bool,
    lock_mode: LockPolicy,
    dry_run: bool,
    scripts: Option<bool>,
    patches: Option<bool>,
    php_pref: PhpPrefArgs,
    pkg_resolution: ResolutionStrategy,
    ignore_platform: PlatformIgnore,
) -> Result<ExitCode> {
    let paths = Paths::from_env()?;
    // The toolchain is materialized under `<project_root>/vendor/bougie`.
    // Take the root from the caller (which walked up to find it) instead
    // of `current_dir()`, so running from a subdirectory — e.g. a Hyvä
    // theme's `web/tailwind/` — syncs the real project, not the cwd.
    let project_root = project_root.to_path_buf();

    // Team-mode self-heal: if this project is wired to a registry and its
    // repo-config overlay was wiped (`rm -rf vendor`), restore it before
    // resolution so private packages resolve. Best-effort; skipped when offline
    // (can't fetch) or on a dry run (writes nothing). `bougie start` inherits
    // this via its sync prologue.
    if !offline && !dry_run {
        crate::commands::team::heal_overlay(&project_root);
    }

    // Step 1 — ensure a composer.lock exists before PHP inference so
    // `infer()` / `infer_extensions()` can read it. This must happen
    // before `resolve_php_inputs` (which calls `infer()`). Timed as the
    // "resolution" phase: a no-op lock read when warm, a full resolve +
    // write when the lock is missing.
    let resolve_started = Instant::now();
    ensure_lock(
        &paths,
        &project_root,
        offline,
        lock_mode,
        dry_run,
        pkg_resolution,
        &ignore_platform,
    )?;
    let resolved_packages = count_lock_packages(&project_root);
    let resolve_ms = elapsed_ms(resolve_started);

    let project = load_project(&project_root)?;
    let (spec, flavor) = resolve_php_inputs(&project_root, &project)?;
    let resolution = PhpResolution::from_args(php_pref, &project, SelectionContext::Project)?;

    // A dry run still validates the lock under --locked / --frozen (both
    // are read-only); in update mode it skips the load, which may write.
    let toolchain_lock = if lock_mode != LockPolicy::Update || !dry_run {
        super::locked_toolchain::load_fresh(
            &project_root,
            &paths,
            &project,
            &spec,
            flavor,
            offline,
            lock_mode,
        )?
    } else {
        None
    };

    if dry_run {
        let lock_count = count_lock_packages(&project_root);
        eprintln!("Resolving…");
        eprintln!("would install php matching the resolved spec; flavor={flavor}");
        if lock_count > 0 {
            eprintln!("would materialize {lock_count} packages into vendor/");
        }
        return Ok(ExitCode::SUCCESS);
    }

    // Step 2 — toolchain (PHP + extensions + composer + shims).
    let result = ensure_synced_with_lock(
        &paths,
        &project_root,
        &project,
        spec,
        flavor,
        resolution,
        toolchain_lock.as_ref(),
        offline,
    )?;

    // Step 3 — materialize vendor/ from the lock, running opted-in root
    // scripts during the install lifecycle. The toolchain (incl. PHP) is
    // already synced above, so the resolved PHP binary is available.
    finish_with_vendor(
        &paths,
        &project_root,
        &project,
        result,
        resolved_packages,
        resolve_ms,
        scripts,
        patches,
        format,
    )?;
    Ok(ExitCode::SUCCESS)
}

/// Shared tail of every sync entry point: materialize `vendor/` from the
/// lock (firing opted-in root scripts), fold the vendor + timing stats
/// into `result`, then emit it. `scripts` is the CLI `--scripts` flag
/// (`None` on the implicit `bougie run` path, which is config-driven).
#[allow(clippy::too_many_arguments)]
fn finish_with_vendor(
    paths: &Paths,
    project_root: &std::path::Path,
    project: &ProjectConfig,
    mut result: SyncResult,
    resolved_packages: usize,
    resolve_ms: f64,
    scripts: Option<bool>,
    patches: Option<bool>,
    format: OutputFormat,
) -> Result<()> {
    let hooks = if super::scripts::enabled(scripts, project) {
        Some(super::scripts::LifecycleHooks::new(
            project_root,
            true,
            super::scripts::Lifecycle::Install,
        )?)
    } else {
        None
    };
    // Resolve + materialize the root patch set. `None` when patching is off
    // or nothing is declared.
    let patch_plan = super::patches::build_plan(paths, project_root, project, patches)?;
    let audit_started = Instant::now();
    let vendor_summary = install_vendor(
        paths,
        project_root,
        hooks
            .as_ref()
            .map(|h| h as &dyn bougie_composer_resolver::ScriptHooks),
        patch_plan.as_ref(),
    )?;
    result.audit_ms = elapsed_ms(audit_started);
    result.resolved_packages = resolved_packages;
    result.resolve_ms = resolve_ms;
    let mut perf_download_bytes = None;
    let mut perf_cache_hit_pct = None;
    let mut perf_autoload_ms = None;
    if let Some(s) = vendor_summary {
        // Soft preflight findings (skipped Composer plugins, a non-empty
        // `scripts` section, …) recur on every sync for a given project,
        // so they'd drown the two-line summary. Show them only under
        // `--verbose`.
        if bougie_output::output::verbose() {
            for warning in &s.warnings {
                eprintln!("warning: {warning}");
            }
        }
        perf_download_bytes = Some(s.download_bytes);
        perf_autoload_ms = Some(s.autoload_ms);
        perf_cache_hit_pct = bougie_telemetry::probe::cache_hit_pct(
            u64::from(s.packages_already_present),
            u64::from(s.packages_installed),
        );
        result.vendor_packages_installed = Some(s.packages_installed + s.packages_already_present);
        result.vendor_packages_up_to_date = Some(s.packages_up_to_date);
        result.vendor_packages_removed = Some(s.packages_removed);
    }

    // Telemetry enrichment (TELEMETRY.md): perf + ecosystem fields for
    // this invocation's command event. Names pass a closed vocabulary,
    // counts are bucketed, and the ecosystem set ships at most once
    // per project per week — the throttle marker lives under the
    // project's state dir, so the project hash never leaves the
    // machine. No-op unless telemetry is local/on.
    {
        use bougie_telemetry::probe;
        let mut extensions: Vec<String> = project.bougie.extensions.keys().cloned().collect();
        if let Some(composer) = &project.composer {
            extensions.extend(composer.require_extensions.iter().cloned());
        }
        extensions.extend(result.installed_extensions.iter().cloned());
        let services: Vec<String> = project.bougie.services.keys().cloned().collect();
        let direct_requires = project.composer.as_ref().map(|c| c.direct_requires);
        let marker = paths
            .project_state_dir(project_root)
            .join("telemetry-last-snapshot");
        probe::record(|p| {
            p.enrich.resolve_ms = Some(probe::ms(result.resolve_ms));
            p.enrich.vendor_ms = Some(probe::ms(result.audit_ms));
            p.enrich.autoload_ms = perf_autoload_ms;
            p.enrich.download_bytes = perf_download_bytes;
            p.enrich.cache_hit_pct = perf_cache_hit_pct;
            p.enrich.packages_installed = result.vendor_packages_installed;
            p.enrich.total_deps = Some(probe::bucket(result.resolved_packages));
            p.enrich.direct_deps = direct_requires.map(probe::bucket);
            p.enrich.php_version = probe::minor(&result.php_version);
            p.enrich.php_flavor = probe::vocab_token(&result.php_flavor);
            p.enrich.php_source = Some(match result.php_source {
                PhpSourceKind::Managed => "managed",
                PhpSourceKind::System => "system",
            });
            p.enrich.extensions = Some(probe::filter_vocab(extensions, probe::EXTENSION_VOCAB));
            p.enrich.services = Some(probe::filter_vocab(services, probe::SERVICE_VOCAB));
            p.ecosystem_marker = Some(marker);
        });
    }

    emit(format, &result)?;
    Ok(())
}

/// What the implicit `bougie run` syncs hand back to the caller beyond
/// success/failure.
#[derive(Debug, Default)]
pub struct ImplicitSyncOutcome {
    /// Absolute path to the system `php` selected for this invocation
    /// only (default preference, no installed managed PHP satisfied the
    /// request). Nothing was pinned into project state, so `bougie run`
    /// must hand the interpreter to the shims via the
    /// `BOUGIE_RUN_SYSTEM_PHP` env var rather than rely on the
    /// `resolved*` markers. `None` when the sync pinned a PHP as usual.
    pub ephemeral_system_php: Option<PathBuf>,
}

impl ImplicitSyncOutcome {
    fn from_result(result: &SyncResult) -> Self {
        Self {
            ephemeral_system_php: result.php_ephemeral.then(|| result.install_path.clone()),
        }
    }
}

/// Milliseconds elapsed since `started`, as the `f64` the uv-style
/// summary lines carry.
fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// Validate `composer.lock` and `bougie.lock` under `--locked` /
/// `--frozen` without installing anything. `bougie run` uses this when
/// the environment is already present and no sync is needed.
pub fn check_locks(project_root: &Path, lock_mode: LockPolicy) -> Result<()> {
    let paths = Paths::from_env()?;
    ensure_lock(
        &paths,
        project_root,
        false,
        lock_mode,
        true,
        ResolutionStrategy::Highest,
        &PlatformIgnore::default(),
    )?;
    let project = load_project(project_root)?;
    let (spec, flavor) = resolve_php_inputs(project_root, &project)?;
    super::locked_toolchain::load_fresh(
        project_root,
        &paths,
        &project,
        &spec,
        flavor,
        false,
        lock_mode,
    )?;
    Ok(())
}

/// Same as [`run`] but tuned for `bougie run`'s implicit sync: the PHP
/// selection is a one-off ([`SelectionContext::OneOff`]) rather than a
/// project configuration, the lock refresh never errors offline, and
/// root scripts stay config-driven (no CLI flag reaches here).
///
/// The unpinned-PHP fallback it used to own now lives in
/// [`resolve_php_inputs`], so every entry point shares it.
pub fn run_with_default_fallback(
    project_root: &Path,
    format: OutputFormat,
    dry_run: bool,
    lock_mode: LockPolicy,
    php_pref: PhpPrefArgs,
) -> Result<ImplicitSyncOutcome> {
    let paths = Paths::from_env()?;
    // See `run`: sync the caller-resolved root, never the bare cwd.
    let project_root = project_root.to_path_buf();

    // Ensure lock before PHP inference (same as `run`). Never errors
    // offline here: `bougie run` is forgiving by design.
    let resolve_started = Instant::now();
    ensure_lock(
        &paths,
        &project_root,
        false,
        lock_mode,
        dry_run,
        ResolutionStrategy::Highest,
        &PlatformIgnore::default(),
    )?;
    let resolved_packages = count_lock_packages(&project_root);
    let resolve_ms = elapsed_ms(resolve_started);

    let project = load_project(&project_root)?;
    let (spec, flavor) = resolve_php_inputs(&project_root, &project)?;
    let resolution = PhpResolution::from_args(php_pref, &project, SelectionContext::OneOff)?;

    if dry_run {
        eprintln!("Resolving…");
        eprintln!("would install php matching the resolved spec; flavor={flavor}");
        return Ok(ImplicitSyncOutcome::default());
    }

    // Toolchain sync. A committed bougie.lock binds `bougie run` exactly
    // as it binds `bougie sync`, so the first run on a fresh checkout
    // installs the locked toolchain rather than whatever is newest.
    let toolchain_lock = super::locked_toolchain::load_fresh(
        &project_root,
        &paths,
        &project,
        &spec,
        flavor,
        false,
        lock_mode,
    )?;
    let result = ensure_synced_with_lock(
        &paths,
        &project_root,
        &project,
        spec,
        flavor,
        resolution,
        toolchain_lock.as_ref(),
        false,
    )?;
    let outcome = ImplicitSyncOutcome::from_result(&result);

    // Vendor install. Root scripts are config-driven here (no CLI flag on
    // the `bougie run` implicit-sync path) — only `[scripts] run = true`
    // enables them.
    finish_with_vendor(
        &paths,
        &project_root,
        &project,
        result,
        resolved_packages,
        resolve_ms,
        None,
        None,
        format,
    )?;
    Ok(outcome)
}

/// Toolchain + vendor sync driven by an explicit `--php` request
/// (`bougie run --php <ver|constraint|path>`), overriding whatever PHP
/// the project would otherwise infer. The uv `--python` analog.
///
/// - A version or constraint (`8.3`, `~8.3`, `php8.3`, `8.3z`) overrides
///   the resolved spec/flavor and goes through the normal managed/system
///   selection (honoring `--managed-php`/`--no-managed-php`). As a
///   one-off ([`SelectionContext::OneOff`]), a system PHP selected under
///   the default preference is used ephemerally, never pinned.
/// - A path (`/opt/php/bin/php`, `~/php/bin/php`) is probed directly and
///   wired in as a system PHP, no download or install tree. The explicit
///   path **is** pinned (`resolved-php-path`), same as always.
/// - Full tags and bare PATH names are rejected with a pointer to the
///   supported forms.
pub fn run_with_php_request(
    project_root: &Path,
    format: OutputFormat,
    dry_run: bool,
    php_pref: PhpPrefArgs,
    request: &Request,
) -> Result<ImplicitSyncOutcome> {
    let paths = Paths::from_env()?;
    // See `run`: sync the caller-resolved root, never the bare cwd.
    let project_root = project_root.to_path_buf();

    let resolve_started = Instant::now();
    ensure_lock(
        &paths,
        &project_root,
        false,
        LockPolicy::Update,
        dry_run,
        ResolutionStrategy::Highest,
        &PlatformIgnore::default(),
    )?;
    let resolved_packages = count_lock_packages(&project_root);
    let resolve_ms = elapsed_ms(resolve_started);

    let project = load_project(&project_root)?;

    if dry_run {
        eprintln!("Resolving…");
        eprintln!("would install php matching --php {request:?}");
        return Ok(ImplicitSyncOutcome::default());
    }

    let result = match request {
        Request::VersionLike { spec, flavor } => {
            // A flavor carried by the request (`8.3z`) wins; otherwise
            // fall back to the project's configured flavor.
            let flavor = match flavor {
                Some(f) => *f,
                None => parse_flavor(project.bougie.php.flavor.as_deref())?,
            };
            let resolution =
                PhpResolution::from_args(php_pref, &project, SelectionContext::OneOff)?;
            ensure_synced_with(
                &paths,
                &project_root,
                &project,
                spec.clone(),
                flavor,
                resolution,
            )?
        }
        Request::Path(path) => {
            let expanded = expand_tilde(path);
            let system = probe(&expanded)
                .wrap_err_with(|| format!("probing the PHP binary at {}", expanded.display()))?;
            ensure_synced_system(&paths, &project_root, &system)?
        }
        Request::FullTag { .. } | Request::Name(_) => {
            return Err(eyre!(
                "`bougie run --php` accepts a version (`8.3`, `8.3.12`), a \
                 constraint (`~8.3`, `>=8.2,<8.4`), or a path to a `php` binary; \
                 full tags and bare PATH names are not supported here"
            ));
        }
    };

    let outcome = ImplicitSyncOutcome::from_result(&result);
    finish_with_vendor(
        &paths,
        &project_root,
        &project,
        result,
        resolved_packages,
        resolve_ms,
        None,
        None,
        format,
    )?;
    Ok(outcome)
}

/// Resolve + install a self-contained script's ephemeral environment
/// rooted at `slot` (`bougie run --script`). The slot already holds the
/// script's inline `composer.json`; this resolves a `composer.lock`,
/// selects + installs PHP and the declared `ext-*`, replicates conf.d,
/// and materializes `vendor/`.
///
/// Unlike [`run`] / [`run_with_default_fallback`], this never emits the
/// uv-style summary to **stdout** — a script owns its stdout, so any
/// progress belongs on stderr (handled by the lower-level installers via
/// the download bar). The caller skips this entirely on a cache hit.
///
/// `php_request` mirrors `bougie run --php`: a version/constraint or a
/// path to a `php` binary overrides the script's declared `require.php`.
pub fn sync_script_slot(
    paths: &Paths,
    slot: &std::path::Path,
    php_request: Option<&Request>,
    php_pref: PhpPrefArgs,
) -> Result<()> {
    // Resolve the inline composer.json into a lock before PHP inference,
    // same ordering as `run`. Never offline: a script run is forgiving.
    ensure_lock(
        paths,
        slot,
        false,
        LockPolicy::Update,
        false,
        ResolutionStrategy::Highest,
        &PlatformIgnore::default(),
    )?;

    let project = load_project(slot)?;
    // A `--script` run is a one-off invocation (like `bougie run`), not a
    // project being configured — mirror `run_with_php_request`'s context.
    let resolution = PhpResolution::from_args(php_pref, &project, SelectionContext::OneOff)?;

    match php_request {
        Some(Request::VersionLike { spec, flavor }) => {
            let flavor = match flavor {
                Some(f) => *f,
                None => parse_flavor(project.bougie.php.flavor.as_deref())?,
            };
            ensure_synced_with(paths, slot, &project, spec.clone(), flavor, resolution)?;
        }
        Some(Request::Path(path)) => {
            let expanded = expand_tilde(path);
            let system = probe(&expanded)
                .wrap_err_with(|| format!("probing the PHP binary at {}", expanded.display()))?;
            ensure_synced_system(paths, slot, &system)?;
        }
        Some(Request::FullTag { .. } | Request::Name(_)) => {
            return Err(eyre!(
                "`bougie run --script --php` accepts a version (`8.3`, `8.3.12`), a \
                 constraint (`~8.3`, `>=8.2,<8.4`), or a path to a `php` binary; \
                 full tags and bare PATH names are not supported here"
            ));
        }
        None => {
            // No `--php` override: drive PHP off the script's own
            // `require.php`. When the inline block pins nothing,
            // `resolve_php_inputs` falls back to the install state
            // (`default_php_spec`) rather than erroring.
            let (spec, flavor) = resolve_php_inputs(slot, &project)?;
            ensure_synced_with(paths, slot, &project, spec, flavor, resolution)?;
        }
    }

    // Materialize vendor/ from the resolved lock. No root scripts and no
    // patches: a self-contained script is not a project author's tree.
    install_vendor(paths, slot, None, None)?;
    Ok(())
}

/// Expand a leading `~` / `~/` to the user's home directory. Any other
/// path (including `~user`) is returned unchanged — `probe` will surface
/// a clear "can't execute" error if it doesn't resolve to a real binary.
fn expand_tilde(path: &std::path::Path) -> PathBuf {
    let Some(s) = path.to_str() else {
        return path.to_path_buf();
    };
    let Some(home) = std::env::var_os("HOME") else {
        return path.to_path_buf();
    };
    if s == "~" {
        PathBuf::from(home)
    } else if let Some(rest) = s.strip_prefix("~/") {
        PathBuf::from(home).join(rest)
    } else {
        path.to_path_buf()
    }
}

fn highest_installed(paths: &Paths, flavor: Flavor) -> Option<Version> {
    let want = flavor.as_str();
    list_installed(paths)
        .ok()?
        .into_iter()
        .filter(|(_, fl)| fl == want)
        .filter_map(|(v, _)| v.parse::<Version>().ok())
        .max()
}

fn parse_flavor(s: Option<&str>) -> Result<Flavor> {
    Ok(match s {
        Some("nts") | None => Flavor::Nts,
        Some("nts-debug") => Flavor::NtsDebug,
        Some("zts") => Flavor::Zts,
        Some("zts-debug") => Flavor::ZtsDebug,
        Some(other) => {
            return Err(BougieError::Resolution {
                kind: "flavor".into(),
                detail: format!(
                    "[php]flavor = {other:?} is not one of nts | nts-debug | zts | zts-debug"
                ),
            }
            .into());
        }
    })
}

/// The full sync pipeline minus argument parsing and result emission.
/// Used by `bougie sync` directly and by `bougie ext add/remove` for
/// the implicit-sync-on-demand behavior. Idempotent.
pub fn ensure_synced(
    paths: &Paths,
    project_root: &std::path::Path,
    project: &ProjectConfig,
    spec: VersionLike,
    flavor: Flavor,
) -> Result<SyncResult> {
    // Default callers (the implicit `ext add` sync) keep the historical
    // managed-only behavior; `bougie sync`/`bougie run` pass an explicit
    // resolution via `ensure_synced_with`.
    ensure_synced_with(
        paths,
        project_root,
        project,
        spec,
        flavor,
        PhpResolution::only_managed(),
    )
}

/// [`ensure_synced`] with an explicit [`PhpResolution`]: pick a
/// managed-installed, system, or to-be-downloaded PHP per the
/// preference, then sync that source.
pub fn ensure_synced_with(
    paths: &Paths,
    project_root: &std::path::Path,
    project: &ProjectConfig,
    spec: VersionLike,
    flavor: Flavor,
    resolution: PhpResolution,
) -> Result<SyncResult> {
    ensure_synced_with_lock(
        paths,
        project_root,
        project,
        spec,
        flavor,
        resolution,
        None,
        false,
    )
}

fn ensure_synced_with_lock(
    paths: &Paths,
    project_root: &std::path::Path,
    project: &ProjectConfig,
    spec: VersionLike,
    flavor: Flavor,
    resolution: PhpResolution,
    toolchain_lock: Option<&ToolchainLock>,
    offline: bool,
) -> Result<SyncResult> {
    let resolution = if toolchain_lock.is_some() {
        PhpResolution::only_managed()
    } else {
        resolution
    };
    migrate_legacy_layout(paths, project_root);
    let required_exts = required_ext_names(project);
    let managed_installed = gather_managed_installed(paths);
    // Probe system PHPs only when one could actually be selected: never
    // under OnlyManaged, never for the default (Managed) preference in a
    // project-configuring sync (which never picks a system PHP), and for
    // a one-off default run only when no installed managed PHP already
    // satisfies the request (managed-installed wins, so a warm managed
    // sync/run pays no `php` spawns).
    let need_system = match (resolution.preference, resolution.context) {
        (PhpPreference::OnlySystem, _) => true,
        (PhpPreference::OnlyManaged, _) | (PhpPreference::Managed, SelectionContext::Project) => {
            false
        }
        (PhpPreference::Managed, SelectionContext::OneOff) => !managed_installed
            .iter()
            .any(|(v, f)| *f == flavor && bougie_version::matches::version_satisfies(v, &spec)),
    };
    let system = if need_system {
        gather_system(resolution.preference)
    } else {
        Vec::new()
    };

    let requirement = Requirement {
        spec: Some(&spec),
        flavor,
        required_exts: &required_exts,
    };
    let selection = select(
        resolution.preference,
        resolution.downloads,
        resolution.context,
        requirement,
        &managed_installed,
        &system,
    )?;

    match selection {
        // A system PHP under the *default* preference is only ever
        // selected by a one-off run (`SelectionContext::OneOff`) and is
        // used ephemerally — nothing pinned into project state. The
        // explicit `OnlySystem` opt-in (`--no-managed-php` /
        // `[php] managed = false`, or a `--php <path>` request, which
        // pins via `ensure_synced_system` directly) keeps the pinning
        // behavior.
        Selection::System(system_php) => {
            if resolution.preference == PhpPreference::Managed {
                ensure_synced_system_ephemeral(paths, project_root, &system_php)
            } else {
                ensure_synced_system(paths, project_root, &system_php)
            }
        }
        // Both managed tiers go through the same install path:
        // `install_php_with_backend` reuses an installed match and
        // downloads otherwise (selection already enforced the download
        // gate, so this only downloads when permitted).
        Selection::ManagedInstalled { .. } | Selection::Download => ensure_synced_managed(
            paths,
            project_root,
            project,
            spec,
            flavor,
            toolchain_lock,
            offline,
        ),
    }
}

/// Sync against a **system** PHP: no download, no install tree, no
/// extension install (selection already guaranteed every required
/// `ext-*` is loaded). Write both resolved markers and the shims.
fn ensure_synced_system(
    paths: &Paths,
    project_root: &std::path::Path,
    system_php: &SystemPhp,
) -> Result<SyncResult> {
    // A prior managed sync may have populated `vendor/bougie/conf.d` with
    // baseline + extension fragments hard-coding managed `+php<minor>`
    // store `.so`s. A system interpreter ships its own extensions and is
    // (almost always) a different minor, so those fragments either
    // re-load what the system PHP already has built in ("Module already
    // loaded") or fail to `dlopen` outright (Zend ABI mismatch). The
    // managed branch wipes-and-replicates conf.d every sync; the system
    // branch has no replicate step, so reconcile here or the stale
    // fragments get force-loaded into the system PHP.
    let system_minor = PartialVersion {
        major: system_php.version.major,
        minor: Some(system_php.version.minor),
        patch: None,
    };
    reconcile_system_conf_d(project_root, system_minor)?;

    let resolved_path =
        write_project_resolved(project_root, system_php.version, system_php.flavor, None)?;
    write_project_resolved_php_path(project_root, &system_php.path)?;

    let shims_dir = write_shims(project_root)?;
    seed_global_shims(paths);

    let mut global = GlobalState::load(paths)?;
    global.host_target = Some(Triple::detect()?.to_string());
    global.touch_project(project_root);
    global.save(paths)?;

    Ok(SyncResult {
        schema_version: 3,
        php_source: PhpSourceKind::System,
        php_ephemeral: false,
        php_version: system_php.version.to_string(),
        php_flavor: system_php.flavor.to_string(),
        install_path: system_php.path.clone(),
        resolved_path,
        shims_dir,
        installed_extensions: Vec::new(),
        vendor_packages_installed: None,
        vendor_packages_up_to_date: None,
        vendor_packages_removed: None,
        resolved_packages: 0,
        resolve_ms: 0.0,
        audit_ms: 0.0,
    })
}

/// Sync for a system PHP selected by a **one-off run** under the
/// default preference: use it for this invocation only, configure
/// nothing. No `resolved`/`resolved-php-path` markers are written (a
/// pre-existing pin, e.g. a managed one, is left untouched), and the
/// project's conf.d is not reconciled — the interpreter never reads it,
/// because `bougie run` skips `PHP_INI_SCAN_DIR` for an ephemeral
/// system PHP. Only the shims are (re)written, so the child's PATH
/// lookup of `php` still routes through bougie, which execs the
/// interpreter handed over via the `BOUGIE_RUN_SYSTEM_PHP` env var
/// (see `shim::exec`).
fn ensure_synced_system_ephemeral(
    paths: &Paths,
    project_root: &std::path::Path,
    system_php: &SystemPhp,
) -> Result<SyncResult> {
    let shims_dir = write_shims(project_root)?;
    seed_global_shims(paths);

    let mut global = GlobalState::load(paths)?;
    global.host_target = Some(Triple::detect()?.to_string());
    global.touch_project(project_root);
    global.save(paths)?;

    Ok(SyncResult {
        schema_version: 3,
        php_source: PhpSourceKind::System,
        php_ephemeral: true,
        php_version: system_php.version.to_string(),
        php_flavor: system_php.flavor.to_string(),
        install_path: system_php.path.clone(),
        // The conventional marker location — deliberately NOT written
        // on this path (that is what "ephemeral" means).
        resolved_path: bougie_paths::project::resolved(project_root),
        shims_dir,
        installed_extensions: Vec::new(),
        vendor_packages_installed: None,
        vendor_packages_up_to_date: None,
        vendor_packages_removed: None,
        resolved_packages: 0,
        resolve_ms: 0.0,
        audit_ms: 0.0,
    })
}

fn ensure_synced_managed(
    paths: &Paths,
    project_root: &std::path::Path,
    project: &ProjectConfig,
    spec: VersionLike,
    flavor: Flavor,
    toolchain_lock: Option<&ToolchainLock>,
    offline: bool,
) -> Result<SyncResult> {
    // Drop any stale system-PHP marker so a project switching back to a
    // managed PHP stops resolving the old system binary in the shim.
    clear_project_resolved_php_path(project_root)?;
    let request = if let Some(lock) = toolchain_lock {
        let version = lock.php.version.parse::<Version>()?;
        Request::VersionLike {
            spec: VersionLike::Version(PartialVersion {
                major: version.major,
                minor: Some(version.minor),
                patch: Some(version.patch),
            }),
            flavor: Some(flavor),
        }
    } else {
        Request::VersionLike {
            spec,
            flavor: Some(flavor),
        }
    };
    // Build one backend for the whole toolchain phase. It memoizes the
    // signed index root on first use, so the interpreter, baseline, and
    // preinstall resolves below share a single conditional GET instead
    // of one per resolve — a warm sync used to stall on ~30 sequential
    // `If-None-Match` round-trips (the "stuck installing exif" symptom).
    let backend = if toolchain_lock.is_some() {
        backend_for_locked(paths, offline)?
    } else {
        backend_for(paths)?
    };
    let expected_php = toolchain_lock
        .map(|lock| {
            let target = Triple::detect()?.to_string();
            let digest = &lock
                .targets
                .get(&target)
                .ok_or_else(|| eyre!("bougie.lock has no digests for {target}"))?
                .php;
            Ok::<_, eyre::Report>(ExpectedArtifact {
                manifest_sha256: &digest.manifest_sha256,
                blob_sha256: &digest.blob_sha256,
                manifest_path: digest.manifest.as_deref(),
                snapshot: &lock.snapshot,
            })
        })
        .transpose()?;
    let installed: InstalledPhp = if toolchain_lock.is_some() {
        install_php_with_backend_verified(
            &*backend,
            paths,
            &request,
            Some(flavor),
            ResolveOptions { allow_yanked: true },
            expected_php,
        )?
    } else {
        install_php_with_backend(
            &*backend,
            paths,
            &request,
            Some(flavor),
            ResolveOptions::default(),
        )?
    };
    if installed.yanked_warning {
        eprintln!(
            "warning: bougie.lock selects yanked PHP {} for this project",
            installed.version
        );
    }

    // Ensure the baseline set is present on this interpreter. Idempotent:
    // already-installed extensions short-circuit at the blob fetch, and
    // overwriting `20-<name>.ini` is a no-op when the resolved version
    // hasn't moved. Failures here are non-fatal — they show up under
    // `baseline_failed` in `bougie php install --format json-v1` output,
    // and sync surfaces them as a warning so the project still moves
    // forward.
    let php_minor = PartialVersion {
        major: installed.version.major,
        minor: Some(installed.version.minor),
        patch: None,
    };
    if toolchain_lock.is_none() {
        let baseline_report = install_baseline_into_with_backend(
            &*backend,
            paths,
            &installed.install_path,
            php_minor,
            installed.flavor,
            &BaselineFilter::All,
            ResolveOptions::default(),
        );
        for (name, reason) in &baseline_report.failed {
            eprintln!("warning: baseline extension {name} not installed: {reason}");
        }
    }

    // Pre-download xdebug et al. into the store so the first
    // server-side debug request doesn't pay the download cost. No
    // conf.d fragment is written here — see
    // `bougie_installer::baseline::PREINSTALLED_EXTENSIONS`.
    if toolchain_lock.is_none() {
        let preinstall_report = preinstall_into_with_backend(
            &*backend,
            paths,
            &installed.install_path,
            php_minor,
            installed.flavor,
            ResolveOptions::default(),
        );
        for (name, reason) in &preinstall_report.failed {
            eprintln!("warning: pre-download of {name} failed: {reason}");
        }
    }

    let resolved_path = write_project_resolved(
        project_root,
        installed.version,
        installed.flavor,
        Some(&installed.install_path),
    )?;

    let mut opt_out = baseline_opt_outs(project);
    if toolchain_lock.is_some() {
        opt_out.extend(
            baseline::BASELINE_EXTENSIONS
                .iter()
                .map(|name| (*name).to_owned()),
        );
    }
    replicate_install_conf_d(&installed.install_path, project_root, &opt_out)?;

    let installed_extensions = if let Some(lock) = toolchain_lock {
        install_locked_extensions(
            &*backend,
            paths,
            project_root,
            lock,
            php_minor,
            installed.flavor,
        )?
    } else {
        install_required_extensions(paths, project_root, project, php_minor, installed.flavor)?
    };

    let shims_dir = write_shims(project_root)?;
    // Make the `bougie-run` shebang shim available on the user's PATH
    // (tool bin dir) so `#!/usr/bin/env bougie-run` works from any shell,
    // routed through bougie's project-aware argv[0] shim; also retire the
    // legacy global `composer` shim. Best-effort and collision-safe —
    // see `seed_global_shims`.
    seed_global_shims(paths);

    let mut global = GlobalState::load(paths)?;
    global.host_target = Some(Triple::detect()?.to_string());
    global.touch_project(project_root);
    global.save(paths)?;

    Ok(SyncResult {
        schema_version: 3,
        php_source: PhpSourceKind::Managed,
        php_ephemeral: false,
        php_version: installed.version.to_string(),
        php_flavor: installed.flavor.to_string(),
        install_path: installed.install_path,
        resolved_path,
        shims_dir,
        installed_extensions,
        // Vendor stats + resolution timing are filled in by the `run` /
        // `run_with_default_fallback` callers after they call
        // `install_vendor`. `ensure_synced` is reused by `ext add` which
        // does NOT touch vendor/, so we leave these zero/None here and
        // let the two entry-point functions set them.
        vendor_packages_installed: None,
        vendor_packages_up_to_date: None,
        vendor_packages_removed: None,
        resolved_packages: 0,
        resolve_ms: 0.0,
        audit_ms: 0.0,
    })
}

/// The project's declared `require.ext-*` short names (without the
/// `ext-` prefix) — the set a **system** PHP must already load to
/// qualify (the ext-gate). Inferred/baseline extensions are not part of
/// the gate: a system PHP can't take bougie's prebuilt `.so`, so the
/// honest contract is "the system PHP already has everything declared."
fn required_ext_names(project: &ProjectConfig) -> Vec<String> {
    project
        .composer
        .as_ref()
        .map(|c| c.require_extensions.iter().cloned().collect())
        .unwrap_or_default()
}

/// Installed managed `(version, flavor)` pairs, parsed from the
/// `installs/` directory layout.
fn gather_managed_installed(paths: &Paths) -> Vec<(Version, Flavor)> {
    list_installed(paths)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(v, f)| {
            let version = v.parse::<Version>().ok()?;
            let flavor = parse_flavor(Some(&f)).ok()?;
            Some((version, flavor))
        })
        .collect()
}

/// Discover + probe system PHPs. Skipped entirely under `OnlyManaged`
/// (no need to spawn `php` when system PHPs can never be chosen). Probe
/// failures (a non-PHP binary on PATH) are dropped silently.
fn gather_system(preference: PhpPreference) -> Vec<SystemPhp> {
    if preference == PhpPreference::OnlyManaged {
        return Vec::new();
    }
    discover().iter().filter_map(|p| probe(p).ok()).collect()
}

/// Install every `require.ext-*` from `composer.json` that isn't
/// already provided by the static PHP build (`ext-pcre`, `ext-spl`,
/// …), shipped in the install's `etc/php/conf.d/` (core), or
/// replicated from the install (baseline). Returns the names of
/// extensions that were actually installed and enabled here, ordered
/// by composer.json's iteration order.
///
/// Errors are fatal: if composer.json declares `ext-redis` and bougie
/// can't satisfy it, the project would `composer install` into a
/// broken state, so sync surfaces the resolution failure instead of
/// silently continuing.
fn install_required_extensions(
    paths: &Paths,
    project_root: &std::path::Path,
    project: &ProjectConfig,
    php_minor: PartialVersion,
    flavor: Flavor,
) -> Result<Vec<String>> {
    let Some(composer) = project.composer.as_ref() else {
        return Ok(Vec::new());
    };
    let project_conf_d = bougie_paths::project::confd(project_root);
    let mut installed_names = Vec::new();

    // Inferred extensions (Magento recommended set ∪ ext-* listed in
    // composer.lock) are added on top of whatever the project already
    // declared. User-declared entries always take precedence:
    //
    // - explicit `require.ext-*` in composer.json is honored as-is
    //   (the loop below picks up version pins from `[extensions]`);
    // - `[extensions] = false` opts a name out, so we filter inferred
    //   names against it.
    let (inferred_names, sources) = super::infer_php::infer_extensions(project_root);
    let inferred: BTreeSet<String> = inferred_names
        .into_iter()
        .filter(|n| !composer.require_extensions.contains(n))
        .filter(|n| {
            project
                .bougie
                .extensions
                .get(n)
                .is_none_or(|p| !p.is_disabled())
        })
        .collect();
    // Diagnostic only — the actual install outcome is reported by
    // `SyncResult.installed_extensions`. This line restates the *inferred*
    // set on every sync (even when all are already enabled), so gate it
    // behind `--verbose` to keep steady-state `run`/`make` quiet.
    if !inferred.is_empty() && bougie_output::output::verbose() {
        eprintln!(
            "adding inferred extensions from {}: {}",
            sources.join(" + "),
            inferred
                .iter()
                .filter(|n| !baseline::is_builtin(n))
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    let mut effective: BTreeSet<String> = composer.require_extensions.clone();
    effective.extend(inferred);

    // One shared bar across every composer-required extension so the
    // user sees a single combined download bar even when the project
    // pulls in several non-baseline extensions.
    let bar = DownloadBar::new("downloading");
    for name in &effective {
        if baseline::is_builtin(name) {
            continue;
        }
        // Baseline extensions that are static in this PHP minor (e.g.
        // opcache on 8.5+) have no downloadable artifact and are
        // already active — no conf.d fragment needed.
        if baseline::skip_for_php_minor(name, php_minor) {
            continue;
        }
        // Skip only when the ext is already enabled *and* its fragment
        // targets the active interpreter minor. A fragment left over from
        // a previous PHP pin points at an ABI-incompatible per-minor store
        // path, so re-resolve and rewrite it instead of skipping (the
        // `bougie sync` re-pin path — issue #360).
        if is_ext_enabled_in_project(&project_conf_d, name)
            && !ext_fragment_is_stale(&project_conf_d, name, php_minor)
        {
            continue;
        }
        // bougie.toml's `[extensions]` table can pin or disable an
        // ext. Disabled wins for baseline (sync filtered above), but
        // here composer.json *explicitly* requires it — treat
        // Disabled as "no pin," i.e. install at latest. We do not
        // error: composer.json is the project-state source of truth,
        // [extensions]=false is a hint, not a veto.
        let version_pin = project
            .bougie
            .extensions
            .get(name)
            .and_then(ExtensionPin::as_version);

        // The manifest's `requires` (redis → igbinary) come back alongside
        // the requested extension and get their own fragment, exactly as
        // if composer.json had listed them.
        let installed: Vec<InstalledExt> = install_extension_with_requires_bar(
            paths,
            name,
            version_pin,
            php_minor,
            flavor,
            ResolveOptions::default(),
            &bar,
        )?;
        for installed in installed {
            conf_d::write_ext_fragment(
                project_root,
                &installed.name,
                &installed.so_path,
                installed.load,
                &installed.path_extras,
            )?;
            if !installed_names.contains(&installed.name) {
                installed_names.push(installed.name);
            }
        }
    }
    bar.finish();
    Ok(installed_names)
}

fn install_locked_extensions(
    backend: &dyn bougie_backend::Backend,
    paths: &Paths,
    project_root: &std::path::Path,
    lock: &ToolchainLock,
    php_minor: PartialVersion,
    flavor: Flavor,
) -> Result<Vec<String>> {
    let target = Triple::detect()?.to_string();
    let target_artifacts = lock
        .targets
        .get(&target)
        .ok_or_else(|| eyre!("bougie.lock has no digests for {target}"))?;
    let bar = DownloadBar::new("downloading");
    let mut installed_names = Vec::with_capacity(lock.extensions.len());
    for (name, pin) in &lock.extensions {
        // A baseline extension this platform cannot build (gettext off
        // Linux) is pinned for the other targets only.
        if !super::platform_lock::extension_expected_on(name, pin.origin, &target) {
            continue;
        }
        let digest = target_artifacts
            .extensions
            .get(name)
            .ok_or_else(|| eyre!("bougie.lock has no {target} digest for extension {name}"))?;
        let installed = install_extension_with_backend_verified(
            backend,
            paths,
            name,
            &pin.version,
            php_minor,
            flavor,
            ExpectedArtifact {
                manifest_sha256: &digest.manifest_sha256,
                blob_sha256: &digest.blob_sha256,
                manifest_path: digest.manifest.as_deref(),
                snapshot: &lock.snapshot,
            },
            &bar,
        )?;
        conf_d::write_ext_fragment(
            project_root,
            &installed.name,
            &installed.so_path,
            installed.load,
            &installed.path_extras,
        )?;
        if installed.yanked_warning {
            eprintln!(
                "warning: bougie.lock selects yanked extension {} {}",
                installed.name, installed.version
            );
        }
        // A locked install only ever fetches what the lock pins, so a
        // required extension has to be pinned too (`bougie lock` records
        // it). Fail rather than leave an extension PHP refuses to load.
        if let Some(missing) = missing_locked_requirement(&installed.requires, &lock.extensions) {
            return Err(eyre!(
                "extension {} requires extension {missing}, which bougie.lock does not pin; \
                 run `bougie lock` to re-resolve",
                installed.name
            ));
        }
        installed_names.push(installed.name);
    }
    bar.finish();
    Ok(installed_names)
}

/// The first of `requires` that neither `locked` pins nor the interpreter
/// / baseline replication already provides.
fn missing_locked_requirement<'a, V>(
    requires: &'a [String],
    locked: &std::collections::BTreeMap<String, V>,
) -> Option<&'a str> {
    requires
        .iter()
        .find(|req| {
            !locked.contains_key(*req) && !baseline::is_builtin(req) && !baseline::is_baseline(req)
        })
        .map(String::as_str)
}

/// `true` if the project's `vendor/bougie/conf.d/` already has a fragment
/// that ends with `-<name>.ini` — i.e. core or baseline replication
/// already enabled it, OR a previous `bougie ext add` / sync wrote a
/// `20-<name>.ini` for it. Either way the auto-install step should
/// skip it.
///
/// Matches on the filename's trailing `-<name>` segment rather than
/// reading file contents — a `15-<name>.ini` user tunable would be a
/// false positive in theory, but `<name>` would have to *exactly*
/// match an extension that's also in `composer.json`, which would
/// itself be a configuration smell worth surfacing rather than
/// papering over.
fn is_ext_enabled_in_project(conf_d: &std::path::Path, name: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(conf_d) else {
        return false;
    };
    let target_suffix = format!("-{name}.ini");
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(fname) = fname.to_str() else {
            continue;
        };
        if fname.ends_with(&target_suffix) {
            return true;
        }
    }
    false
}

/// `true` if a conf.d fragment enabling `<name>` points at a per-PHP-minor
/// store path that doesn't match `php_minor`. Extension `.so`s are
/// ABI-specific per interpreter minor — the store dir is keyed
/// `…+php<major><minor>…` (see `install_extension_resolved`) — so a
/// fragment left behind by a previous PHP pin fails to `dlopen` on the
/// newly-active interpreter (Zend ABI mismatch). When that happens
/// `install_required_extensions` must re-resolve the ext against the
/// active minor and rewrite the fragment rather than skip it (issue #360).
///
/// Only fragments carrying a `+php<NN>` store token are flagged.
/// Baseline-replicated (`00-*`) fragments point into the install tree and
/// are regenerated every sync, and core fragments carry no such token —
/// both read as "not stale" and stay skipped.
fn ext_fragment_is_stale(conf_d: &std::path::Path, name: &str, php_minor: PartialVersion) -> bool {
    let want = format!("+php{}{}", php_minor.major, php_minor.minor.unwrap_or(0));
    let Ok(entries) = std::fs::read_dir(conf_d) else {
        return false;
    };
    let target_suffix = format!("-{name}.ini");
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(fname) = fname.to_str() else {
            continue;
        };
        if !fname.ends_with(&target_suffix) {
            continue;
        }
        let Ok(body) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in body.lines() {
            let line = line.trim();
            if !(line.starts_with("extension=") || line.starts_with("zend_extension=")) {
                continue;
            }
            if let Some(token) = php_minor_token(line)
                && token != want
            {
                return true;
            }
        }
    }
    false
}

/// Drop `vendor/bougie/conf.d` fragments that a previous *managed* sync
/// wrote but that don't belong under the now-resolved *system*
/// interpreter. Removes every bougie-managed fragment that is either a
/// baseline replication (`00-*`, a managed-interpreter artifact a system
/// PHP supplies itself) or carries a `+php<minor>` store token that
/// doesn't match `system_minor` (ABI-incompatible with the system PHP).
/// Hand-authored fragments — those lacking the `; managed by bougie`
/// header — are never touched. Managed ext fragments that *do* match the
/// system minor (e.g. a `bougie ext add` against this same system PHP)
/// are kept.
///
/// This is the system-branch counterpart to
/// [`replicate_install_conf_d`]'s replicate-and-prune: without it, a
/// project crossing from a managed interpreter to a system one keeps
/// loading the managed minor's `.so`s and PHP errors on startup.
fn reconcile_system_conf_d(
    project_root: &std::path::Path,
    system_minor: PartialVersion,
) -> Result<()> {
    let dir = bougie_paths::project::confd(project_root);
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(eyre!("reading {}: {e}", dir.display())),
    };
    let want = format!(
        "+php{}{}",
        system_minor.major,
        system_minor.minor.unwrap_or(0)
    );
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(fname) = fname.to_str() else {
            continue;
        };
        if std::path::Path::new(fname)
            .extension()
            .is_none_or(|e| e != "ini")
        {
            continue;
        }
        let path = entry.path();
        let Ok(body) = std::fs::read_to_string(&path) else {
            continue;
        };
        // Only ever remove bougie-managed fragments; both the baseline
        // replication and the `ext add` writer open with this header.
        if !body.trim_start().starts_with("; managed by bougie") {
            continue;
        }
        let is_baseline = fname.starts_with("00-");
        let stale_token = body.lines().any(|line| {
            let line = line.trim();
            (line.starts_with("extension=") || line.starts_with("zend_extension="))
                && php_minor_token(line).is_some_and(|t| t != want)
        });
        if is_baseline || stale_token {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(eyre!("removing {}: {e}", path.display())),
            }
        }
    }
    Ok(())
}

/// Extract the `+php<digits>` per-minor store token from an `extension=`
/// directive line, if present. Returns `None` for fragments whose `.so`
/// path carries no such token (core / baseline-replicated fragments).
fn php_minor_token(line: &str) -> Option<String> {
    let idx = line.find("+php")?;
    let digits: String = line[idx + "+php".len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        return None;
    }
    Some(format!("+php{digits}"))
}

/// Resolve the project's PHP inputs (constraint + flavor). Public so
/// callers like `ext add` can drive `ensure_synced` without re-parsing.
pub fn project_php_inputs(
    project_root: &std::path::Path,
    project: &ProjectConfig,
) -> Result<(VersionLike, Flavor)> {
    resolve_php_inputs(project_root, project)
}

fn resolve_php_inputs(
    project_root: &std::path::Path,
    project: &ProjectConfig,
) -> Result<(VersionLike, Flavor)> {
    let mut public = match project
        .composer
        .as_ref()
        .and_then(|c| c.require_php.clone())
    {
        Some(s) => {
            Some(Constraint::parse(&s).map_err(|e| eyre!("composer.json require.php {s:?}: {e}"))?)
        }
        None => None,
    };
    let override_spec = project
        .bougie
        .php
        .version
        .as_deref()
        .map(|v| -> Result<VersionLike> {
            // Allow either a bare version or a constraint via the same
            // request grammar.
            let r = bougie_version::request::parse_request(v)?;
            match r {
                Request::VersionLike { spec, .. } => Ok(spec),
                _ => Err(eyre!(
                    "[php]version must be a version or constraint, not a path/tag"
                )),
            }
        })
        .transpose()?;

    // When neither side pins PHP, try to infer a reasonable constraint
    // from on-disk signals (Magento recipe, then composer.lock). If
    // anything fires, treat it as the public constraint so the rest of
    // the pipeline behaves identically to a user-written `require.php`.
    if public.is_none() && override_spec.is_none() {
        if let Some((inferred, source)) = super::infer_php::infer(project_root) {
            // Diagnostic only; fires on every sync that infers PHP. Quiet
            // by default, shown with `--verbose`.
            if bougie_output::output::verbose() {
                eprintln!("inferred php constraint from {source}");
            }
            public = Some(inferred);
        }
    }

    let flavor = parse_flavor(project.bougie.php.flavor.as_deref())?;
    // Nothing written, nothing inferred: pick a PHP off the install
    // state rather than erroring. `intersect_php` still owns the
    // both-sides-set conflict check for every other combination.
    let spec = if public.is_none() && override_spec.is_none() {
        default_php_spec(&Paths::from_env()?, project_root, flavor)?
    } else {
        intersect_php(public.as_ref(), override_spec.as_ref())?
    };
    Ok((spec, flavor))
}

/// The PHP spec for a project that pins none: prefer what's already on
/// hand, and only reach for the network when there's nothing to reuse.
///
///   1. `bougie.lock`'s PHP pin, when one is committed for this flavor —
///      the project's own recorded resolution outranks install state, and
///      keeps `bougie sync --locked` a gate rather than a contradiction.
///   2. Else the highest already-installed interpreter of that flavor, so
///      repeat runs stay fast and offline.
///   3. Else `>=8.0`, which the resolver satisfies with the newest
///      published artifact — i.e. a fresh machine installs current PHP.
///
/// Steps 1 and 2 return exact pins; only step 3 is open-ended.
fn default_php_spec(
    paths: &Paths,
    project_root: &std::path::Path,
    flavor: Flavor,
) -> Result<VersionLike> {
    let verbose = bougie_output::output::verbose();
    if let Some(v) = locked_php(project_root, flavor) {
        if verbose {
            eprintln!("no php constraint set — using bougie.lock's php {v}");
        }
        return Ok(exact(v));
    }
    if let Some(v) = highest_installed(paths, flavor) {
        if verbose {
            eprintln!("no php constraint set — using the highest installed php {v}");
        }
        return Ok(exact(v));
    }
    if verbose {
        eprintln!("no php constraint set and no php installed — installing the newest php");
    }
    let c = Constraint::parse(">=8.0").map_err(|e| eyre!("default constraint: {e}"))?;
    Ok(VersionLike::Constraint(c))
}

/// The `bougie.lock` PHP pin, if the lock is readable and pins this
/// flavor. Best-effort: an unreadable or stale-format lock yields
/// `None` here and is reported properly by `locked_toolchain::load_fresh`.
fn locked_php(project_root: &std::path::Path, flavor: Flavor) -> Option<Version> {
    let lock = ToolchainLock::read(project_root).ok()??;
    (lock.php.flavor == flavor.to_string())
        .then(|| lock.php.version.parse::<Version>().ok())
        .flatten()
}

fn exact(v: Version) -> VersionLike {
    VersionLike::Version(PartialVersion {
        major: v.major,
        minor: Some(v.minor),
        patch: Some(v.patch),
    })
}

/// Copy `<install>/etc/php/conf.d/*.ini` into `<project>/vendor/bougie/conf.d/`
/// with a `00-` prefix per CLI.md §6.2 — `PHP_INI_SCAN_DIR` overrides
/// PHP's compiled-in scan dir, so without this step the always-shipped
/// extensions (`phar`, `mbstring`, `openssl`, `pdo_*`, ...) aren't
/// loaded inside the project. The `00-` prefix keeps user fragments
/// (10+ for opcache, 20+ for user extensions) loading after.
///
/// Baseline fragments listed in `baseline_opt_out` are skipped at copy
/// time — the install-root fragment stays in place so other projects
/// sharing this interpreter still see the extension; only this
/// project's view is filtered (CLI.md §3.5.1.1 / §3.3 step 4).
///
/// Idempotent: existing `00-*` files are overwritten so sync stays the
/// canonical source of truth for them. User tunables belong in their
/// own fragment file (e.g. `15-mytunables.ini`), not by editing
/// bougie-managed `00-*` files.
///
/// Runs on every sync, including the implicit one in `bougie run`, while
/// other PHP processes may be starting. So fragments are never deleted
/// ahead of being rewritten: each one is replaced atomically (and only
/// when its content changed), and only fragments the install no longer
/// ships are removed, after the new set is in place. Deleting first left
/// a window in which a starting PHP saw no `00-` fragments at all and
/// fataled for lack of `pdo_mysql`, `mbstring` and the rest.
fn replicate_install_conf_d(
    install: &std::path::Path,
    project_root: &std::path::Path,
    baseline_opt_out: &BTreeSet<String>,
) -> Result<()> {
    let src = install.join("etc").join("php").join("conf.d");
    if !src.is_dir() {
        return Ok(());
    }
    let dst = bougie_paths::project::confd(project_root);
    std::fs::create_dir_all(&dst).map_err(|e| eyre!("creating {}: {e}", dst.display()))?;

    let mut wanted: BTreeSet<String> = BTreeSet::new();
    for entry in std::fs::read_dir(&src).map_err(|e| eyre!("reading {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| eyre!("dir entry: {e}"))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if std::path::Path::new(name)
            .extension()
            .is_none_or(|e| e != "ini")
        {
            continue;
        }
        if let Some(ext_name) = ext_name_from_fragment(name)
            && baseline_opt_out.contains(ext_name)
        {
            continue;
        }
        let body = std::fs::read_to_string(entry.path())
            .map_err(|e| eyre!("reading {}: {e}", entry.path().display()))?;
        let dst_name = format!("00-{name}");
        let dst_path = dst.join(&dst_name);
        let with_header = format!("; managed by bougie — do not edit\n{body}");
        if std::fs::read_to_string(&dst_path).ok().as_deref() != Some(with_header.as_str()) {
            bougie_fs::atomic::write(&dst_path, with_header)
                .map_err(|e| eyre!("writing {}: {e:#}", dst_path.display()))?;
        }
        wanted.insert(dst_name);

        // If an earlier sync wrote a non-00 `<NN>-<ext>.ini` for this
        // ext (back when it wasn't in the install's baseline set), it
        // now shadows the replicated 00-fragment we just wrote: both
        // files load on every PHP invocation and the second loader hits
        // `Module "<ext>" is already loaded` — opcache's variant aborts
        // with `Cannot load Zend OPcache`. Identify bougie's own
        // composer-written fragments by their header and remove them;
        // leave user-authored fragments (no header) alone.
        if let Some(ext_name) = ext_name_only(name) {
            remove_stale_composer_write_fragment(&dst, ext_name)?;
        }
    }

    // Now that the current set is in place, drop 00- fragments for
    // extensions the install no longer ships (or this project opted out
    // of), so they don't linger.
    if let Ok(entries) = std::fs::read_dir(&dst) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with("00-")
                && std::path::Path::new(name)
                    .extension()
                    .is_some_and(|e| e == "ini")
                && !wanted.contains(name)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Ok(())
}

/// Remove any `<NN>-<name>.ini` fragment (other than the `00-` baseline
/// replication slot) whose first line marks it as written by bougie's
/// `conf_d::write_ext_fragment` path — i.e. an `ext add`/composer-require
/// fragment that pre-dates the ext joining the install's baseline set.
/// Files without that header (user tunables, hand-authored fragments)
/// are kept.
fn remove_stale_composer_write_fragment(dir: &std::path::Path, name: &str) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(eyre!("reading {}: {e}", dir.display())),
    };
    let target_suffix = format!("-{name}.ini");
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(fname_str) = fname.to_str() else {
            continue;
        };
        if !fname_str.ends_with(&target_suffix) {
            continue;
        }
        if fname_str.starts_with("00-") {
            // The 00-prefix slot is owned by replicate; we're about
            // to (re)write it and the cleanup loop above already
            // drops orphans there.
            continue;
        }
        let path = entry.path();
        let Ok(body) = std::fs::read_to_string(&path) else {
            continue;
        };
        // `write_ext_fragment` always emits the same header prefix; use
        // a substring that doesn't appear in [`replicate_install_conf_d`]'s
        // own `; managed by bougie — do not edit` header so the two are
        // distinguishable.
        if body.contains("regenerated by `bougie ext add") {
            let _ = std::fs::remove_file(&path);
        }
    }
    Ok(())
}

/// Same shape as [`ext_name_from_fragment`] but does NOT filter by
/// `baseline::is_baseline`. Used by the stale-composer-write cleanup
/// during replicate, where we want to find the ext name for any
/// `<NN>-<name>.ini` file regardless of baseline membership (older
/// installs shipped names that aren't in today's baseline; cleanup
/// must still hit those).
fn ext_name_only(filename: &str) -> Option<&str> {
    let stem = filename.strip_suffix(".ini")?;
    let dash = stem.find('-')?;
    let (prefix, rest) = stem.split_at(dash);
    if !prefix.chars().all(|c| c.is_ascii_digit()) || prefix.is_empty() {
        return None;
    }
    Some(&rest[1..])
}

/// Parse `20-mbstring.ini` → `Some("mbstring")`. Returns `None` for
/// filenames that don't match the `NN-<name>.ini` shape PBS uses; the
/// caller treats those as un-opt-outable (they're either core or an
/// unrecognized fragment, neither of which is in the baseline set).
fn ext_name_from_fragment(filename: &str) -> Option<&str> {
    let stem = filename.strip_suffix(".ini")?;
    // `20-mbstring` — strip leading digits + dash.
    let dash = stem.find('-')?;
    let (prefix, rest) = stem.split_at(dash);
    if !prefix.chars().all(|c| c.is_ascii_digit()) || prefix.is_empty() {
        return None;
    }
    let name = &rest[1..];
    if baseline::is_baseline(name) {
        Some(name)
    } else {
        None
    }
}

/// Collect baseline-extension names this project has opted out of via
/// the `false` sentinel in `[extensions]` / `extra.bougie.extensions`.
/// Non-baseline names (e.g. `redis = false`) are silently dropped here
/// — they would have no replicated fragment to suppress, and we don't
/// want to retroactively forbid `false` in unrelated slots.
fn baseline_opt_outs(project: &ProjectConfig) -> BTreeSet<String> {
    project
        .bougie
        .extensions
        .iter()
        .filter_map(|(name, pin)| match pin {
            ExtensionPin::Disabled(_) if baseline::is_baseline(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// Seed (or refresh) the global `bougie-run` entry in the tool bin dir
/// (`~/.local/bin` by default) so `#!/usr/bin/env bougie-run` script
/// shebangs work on systems whose `env` lacks `-S` (the portable
/// `#!/usr/bin/env -S bougie run --script` needs no shim). It routes
/// through the project-aware argv[0] shim (`shim::exec`).
///
/// `composer` is deliberately *not* seeded globally: bougie no longer
/// plants a `composer` on the user's PATH — the per-project
/// `vendor/bougie/bin/composer` shim still routes recipe / `bougie run`
/// invocations to the native subcommands. Any stale bougie-owned
/// `composer` symlink left by an older version is retired here so
/// upgrades converge.
///
/// Best-effort: a failure here must never fail `bougie sync`.
/// Collision-safe: only ever touches a symlink bougie itself placed
/// (one whose target is a `bougie` binary); a user's own file
/// (a real phar, or a symlink they made) is left untouched.
#[cfg(unix)]
fn seed_global_shims(paths: &Paths) {
    // Retire the global `composer` shim older versions seeded.
    if let Err(e) = remove_global_shim(paths, "composer") {
        eprintln!("warning: could not remove stale global `composer` shim: {e}");
    }
    if let Err(e) = try_seed_global_shim(paths, "bougie-run") {
        eprintln!("warning: could not seed global `bougie-run` shim: {e}");
    }
}

#[cfg(not(unix))]
fn seed_global_shims(_paths: &Paths) {}

/// True when `link` is a symlink bougie itself placed — one whose
/// target's file stem is `bougie`. Regular files, missing paths, and
/// foreign symlinks all return false, so callers can safely remove
/// only what bougie owns.
#[cfg(unix)]
fn is_bougie_owned_link(link: &std::path::Path) -> bool {
    link.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
        && std::fs::read_link(link).is_ok_and(|target| {
            target
                .file_stem()
                .is_some_and(|stem| stem.eq_ignore_ascii_case("bougie"))
        })
}

/// Remove a bougie-owned shim (a symlink bougie placed) for `name` from
/// the tool bin dir, retiring a global shim bougie no longer seeds
/// (currently `composer`). A user's own file or foreign symlink — and an
/// absent link — are left as-is (all make [`is_bougie_owned_link`]
/// return false), so this only ever deletes what bougie itself created.
#[cfg(unix)]
fn remove_global_shim(paths: &Paths, name: &str) -> Result<()> {
    remove_owned_shim_in(&paths.tool_bin_dir(), name)
}

/// Delete a bougie-owned `name` symlink from `bin_dir` when present; a
/// no-op for a foreign file/symlink or an absent link. Split from
/// [`remove_global_shim`] so it can be tested against an explicit dir
/// without touching process env.
#[cfg(unix)]
fn remove_owned_shim_in(bin_dir: &std::path::Path, name: &str) -> Result<()> {
    let link = bin_dir.join(name);
    if is_bougie_owned_link(&link) {
        std::fs::remove_file(&link)?;
    }
    Ok(())
}

#[cfg(unix)]
fn try_seed_global_shim(paths: &Paths, name: &str) -> Result<()> {
    let bin_dir = paths.tool_bin_dir();
    let link = bin_dir.join(name);
    if link.symlink_metadata().is_ok() {
        if !is_bougie_owned_link(&link) {
            // A benign condition (the user has their own binary of that
            // name on PATH) — keep it out of the steady-state summary;
            // surface it only under `--verbose`.
            if bougie_output::output::verbose() {
                eprintln!(
                    "warning: not seeding a global `{name}` — {} already exists \
                     and was not created by bougie",
                    link.display()
                );
            }
            return Ok(());
        }
        std::fs::remove_file(&link)?;
    }
    std::fs::create_dir_all(&bin_dir)?;
    let bougie_bin =
        std::env::current_exe().map_err(|e| eyre!("locating current executable: {e}"))?;
    std::os::unix::fs::symlink(&bougie_bin, &link)?;
    Ok(())
}

/// One-shot migration from the pre-vendor layout where the project
/// toolchain lived in a top-level `<root>/.bougie/`. Everything in that
/// tree is regenerated by this very sync under `vendor/bougie/`, with
/// one exception: `conf.d-local/` holds machine-local `--so` fragments
/// that aren't recorded anywhere else, and now lives under
/// `$BOUGIE_HOME`. Rescue it (if not already migrated), then drop the
/// stale top-level dir so project-root detection and tooling don't see
/// two layouts. Best-effort throughout — a failure to migrate leaves
/// the old dir untouched rather than risking data loss.
fn migrate_legacy_layout(paths: &Paths, project_root: &std::path::Path) {
    let legacy = project_root.join(".bougie");
    if !legacy.is_dir() {
        return;
    }
    let legacy_local = legacy.join("conf.d-local");
    let dest_local = paths.project_confd_local(project_root);
    // Whether conf.d-local is safely preserved (nothing to rescue, the
    // destination already holds it, or we copied it across just now).
    let rescued = if legacy_local.is_dir() {
        dest_local.exists() || copy_flat_dir(&legacy_local, &dest_local).is_ok()
    } else {
        true
    };
    if rescued && std::fs::remove_dir_all(&legacy).is_ok() {
        eprintln!("bougie: migrated project to vendor/bougie/ (removed legacy .bougie/)");
    }
}

/// Copy every regular file from a flat directory into `dst`, creating
/// `dst` (and parents). Used to move `conf.d-local/` across filesystems
/// where a plain rename would fail with `EXDEV`. The dir is flat (only
/// `<NN>-<name>.ini` fragments), so no recursion is needed.
fn copy_flat_dir(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dst).map_err(|e| eyre!("creating {}: {e}", dst.display()))?;
    for entry in std::fs::read_dir(src).map_err(|e| eyre!("reading {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| eyre!("reading entry in {}: {e}", src.display()))?;
        if entry.file_type().is_ok_and(|t| t.is_file()) {
            let to = dst.join(entry.file_name());
            std::fs::copy(entry.path(), &to)
                .map_err(|e| eyre!("copying {} → {}: {e}", entry.path().display(), to.display()))?;
        }
    }
    Ok(())
}

fn write_shims(project_root: &std::path::Path) -> Result<PathBuf> {
    let bin_dir = bougie_paths::project::bin_dir(project_root);
    std::fs::create_dir_all(&bin_dir)?;
    let bougie_bin =
        std::env::current_exe().map_err(|e| eyre!("locating current executable: {e}"))?;
    // On Windows the shim is an NTFS hard link, which can't cross
    // volumes — the bougie binary may live on a different drive from
    // the project (`bougie.exe` on `C:\`, project tempdir on `D:\` is
    // the common GH-Actions shape). Stage a same-volume copy first
    // and hard-link the four shim names to *that*, so the link
    // creation is always intra-volume. The copy is skipped when
    // bytes already match — bougie ships with a stable exe size, so
    // a re-sync of an unchanged binary is just four `metadata()`
    // calls. Unix doesn't need this (`symlink` is happy across
    // mounts).
    #[cfg(not(unix))]
    let bougie_bin = stage_local_bougie(&bin_dir, &bougie_bin)?;
    // `unzip` is here because Composer's ZipDownloader does a PATH
    // lookup for it and prefers it over PHP's ZipArchive (§3.7,
    // commands::unzip). Materialising it as a sibling shim keeps the
    // composer subprocess discovery path inside `vendor/bougie/bin/`.
    for name in ["php", "php-fpm", "composer", "unzip"] {
        // On Windows, PATH resolution wants `.exe`; on Unix the bare
        // name is what Composer's ExecutableFinder searches for.
        #[cfg(unix)]
        let link = bin_dir.join(name);
        #[cfg(not(unix))]
        let link = bin_dir.join(format!("{name}.exe"));
        // Replaced atomically on Unix: removing first left a moment with
        // no `vendor/bougie/bin/php`, in which a concurrent exec got
        // ENOENT or fell through to the system php, and two concurrent
        // syncs could trip over each other's remove/symlink.
        #[cfg(unix)]
        bougie_fs::atomic::symlink(&bougie_bin, &link)?;
        #[cfg(not(unix))]
        {
            if link.exists() || link.symlink_metadata().is_ok() {
                std::fs::remove_file(&link)?;
            }
            link_shim(&bougie_bin, &link)?;
        }
    }
    // Client tools of the project's declared services (mysqldump,
    // redis-cli, rabbitmqctl, …) ride alongside, so everything that
    // front-loads this dir on PATH — `bougie run`, composer scripts,
    // recipes — resolves the version-matched, tenant-wired client by
    // bare name. Unix-only, like the services stack itself.
    #[cfg(unix)]
    {
        let declared: BTreeSet<String> = bougie_config::load_project(project_root)
            .map(|p| p.bougie.services.keys().cloned().collect())
            .unwrap_or_default();
        write_client_shims(&bin_dir, &bougie_bin, &declared)?;
    }
    Ok(bin_dir)
}

/// Link every declared service's client tools into `bin_dir`; garbage-
/// collect links for services no longer declared. Removal only ever
/// touches bougie-owned symlinks (see [`is_bougie_owned_link`]);
/// creation replaces unconditionally, matching the php/composer shims
/// above — `vendor/bougie/` is bougie's own disposable tree.
#[cfg(unix)]
fn write_client_shims(
    bin_dir: &std::path::Path,
    bougie_bin: &std::path::Path,
    declared: &BTreeSet<String>,
) -> Result<()> {
    for entry in bougie_daemon::daemon::catalog::CATALOG {
        let wanted = declared.contains(entry.name);
        for client in entry.clients {
            let link = bin_dir.join(client.name);
            if wanted {
                bougie_fs::atomic::symlink(bougie_bin, &link)?;
            } else if is_bougie_owned_link(&link) {
                std::fs::remove_file(&link)?;
            }
        }
    }
    Ok(())
}

/// Refresh the client shims after a `bougie service add/remove`
/// edits the declarations, so the tools appear (or vanish) without
/// waiting for the next sync. Best-effort: a shim hiccup must never
/// fail the config edit that already happened.
#[cfg(unix)]
pub(crate) fn refresh_service_client_shims(project_root: &std::path::Path) {
    let inner = || -> Result<()> {
        let bin_dir = bougie_paths::project::bin_dir(project_root);
        std::fs::create_dir_all(&bin_dir)?;
        let bougie_bin =
            std::env::current_exe().map_err(|e| eyre!("locating current executable: {e}"))?;
        let declared: BTreeSet<String> = bougie_config::load_project(project_root)
            .map(|p| p.bougie.services.keys().cloned().collect())
            .unwrap_or_default();
        write_client_shims(&bin_dir, &bougie_bin, &declared)
    };
    if let Err(e) = inner() {
        eprintln!("warning: could not refresh service client shims: {e}");
    }
}

/// Copy `bougie.exe` into `<bin_dir>/_bougie-shim.exe` so the four
/// shim hard links land on the same volume as the staged binary
/// (cross-volume NTFS hard links fail with ERROR_NOT_SAME_DEVICE).
/// Returns the staged path; the four shim links point at that file.
///
/// Refreshes when either the size OR the mtime indicates the
/// canonical `bougie.exe` has moved on (`cargo install --force`,
/// `bougie self upgrade`, …). Size alone misses same-length
/// rebuilds — the symptom is `vendor/bougie/bin/unzip.EXE` running stale
/// code after a binary upgrade and Composer's `ZipDownloader`
/// reporting "the argument '--quiet' cannot be used multiple times"
/// because the older shim didn't strip `.EXE` case-insensitively.
/// `fs::copy` to the existing path truncates in place (CREATE_ALWAYS
/// on Windows preserves the inode), so the refresh propagates to
/// every hard link transparently.
#[cfg(not(unix))]
fn stage_local_bougie(bin_dir: &std::path::Path, bougie_bin: &std::path::Path) -> Result<PathBuf> {
    let staged = bin_dir.join("_bougie-shim.exe");
    let needs_copy = match (std::fs::metadata(&staged), std::fs::metadata(bougie_bin)) {
        (Ok(s), Ok(b)) => s.len() != b.len() || s.modified().ok() < b.modified().ok(),
        _ => true,
    };
    if needs_copy {
        std::fs::copy(bougie_bin, &staged)
            .map_err(|e| eyre!("copying bougie shim to {}: {e}", staged.display()))?;
    }
    Ok(staged)
}

/// Materialize a shim that re-enters the bougie binary under a
/// different `argv[0]` (see [`crate::shim`]).
///
/// Unix: symlink — cheap, role-detected from the link path's basename.
/// Windows: hard link — `std::os::windows::fs::symlink_file` requires
/// Developer Mode or admin, while NTFS hard links don't. The bougie
/// binary uses `std::env::args_os().next()` to recover `argv[0]`, and
/// Windows passes the invoked path (including `.exe`) verbatim — so
/// hardlinking `php.exe` to `bougie.exe` is enough for the shim
/// dispatcher to detect the `Role::Php` invocation.
#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_locked_requirement_ignores_pinned_builtin_and_baseline() {
        let locked: std::collections::BTreeMap<String, ()> =
            [("igbinary".to_owned(), ())].into_iter().collect();
        let reqs = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            missing_locked_requirement(&reqs(&["igbinary", "json", "sockets"]), &locked),
            None
        );
        assert_eq!(
            missing_locked_requirement(&reqs(&["igbinary", "msgpack"]), &locked),
            Some("msgpack")
        );
    }

    /// A `Paths` over a temp home, with `installs/<version>-<flavor>`
    /// dirs staged so `list_installed` sees them.
    fn paths_with_installs(home: &std::path::Path, installs: &[&str]) -> Paths {
        for name in installs {
            std::fs::create_dir_all(home.join("installs").join(name)).unwrap();
        }
        Paths::new(home.to_path_buf(), home.join("cache"))
    }

    fn write_toolchain_lock_php(project_root: &std::path::Path, version: &str, flavor: &str) {
        use bougie_lock::{FORMAT_VERSION, PhpPin};
        ToolchainLock {
            version: FORMAT_VERSION,
            snapshot: "20260101T000000Z".into(),
            php: PhpPin {
                constraint: "*".into(),
                version: version.into(),
                flavor: flavor.into(),
            },
            extensions: BTreeMap::new(),
            services: BTreeMap::new(),
            targets: BTreeMap::new(),
        }
        .write(project_root)
        .unwrap();
    }

    #[test]
    fn default_php_spec_pins_highest_installed_of_the_flavor() {
        let home = TempDir::new().unwrap();
        let project = TempDir::new().unwrap();
        // 8.5.0 is present but zts — the nts pin must not pick it up.
        let paths = paths_with_installs(home.path(), &["8.3.12-nts", "8.4.3-nts", "8.5.0-zts"]);

        let spec = default_php_spec(&paths, project.path(), Flavor::Nts).unwrap();
        assert!(
            matches!(spec, VersionLike::Version(pv) if pv == PartialVersion {
                major: 8,
                minor: Some(4),
                patch: Some(3),
            }),
            "expected an exact 8.4.3 pin, got {spec:?}"
        );
    }

    #[test]
    fn default_php_spec_falls_back_to_newest_when_nothing_installed() {
        let home = TempDir::new().unwrap();
        let project = TempDir::new().unwrap();
        let paths = paths_with_installs(home.path(), &[]);

        // An open lower bound, so the resolver takes the highest
        // published artifact — i.e. installs current PHP.
        let spec = default_php_spec(&paths, project.path(), Flavor::Nts).unwrap();
        let VersionLike::Constraint(c) = spec else {
            panic!("expected a constraint, got {spec:?}");
        };
        assert!(c.matches(&composer_semver::Version::parse("8.5.0").unwrap()));
        assert!(!c.matches(&composer_semver::Version::parse("7.4.33").unwrap()));
    }

    /// A committed `bougie.lock` outranks install state: it's the
    /// project's own recorded resolution, and `--locked` compares the
    /// resolved spec back against it.
    #[test]
    fn default_php_spec_prefers_the_toolchain_lock() {
        let home = TempDir::new().unwrap();
        let project = TempDir::new().unwrap();
        let paths = paths_with_installs(home.path(), &["8.4.3-nts"]);
        write_toolchain_lock_php(project.path(), "8.3.12", "nts");

        let spec = default_php_spec(&paths, project.path(), Flavor::Nts).unwrap();
        assert!(
            matches!(spec, VersionLike::Version(pv) if pv == PartialVersion {
                major: 8,
                minor: Some(3),
                patch: Some(12),
            }),
            "expected the locked 8.3.12, got {spec:?}"
        );

        // A lock for a different flavor doesn't apply — fall through to
        // the installed nts interpreter.
        write_toolchain_lock_php(project.path(), "8.3.12", "zts");
        let spec = default_php_spec(&paths, project.path(), Flavor::Nts).unwrap();
        assert!(
            matches!(spec, VersionLike::Version(pv) if pv.minor == Some(4)),
            "expected the installed 8.4.3, got {spec:?}"
        );
    }

    /// The whole point of the fallback: an unpinned project resolves
    /// instead of erroring out of `intersect_php`.
    #[test]
    fn resolve_php_inputs_without_any_pin_uses_the_install_state() {
        let project_root = TempDir::new().unwrap();
        let project = ProjectConfig {
            composer: None,
            bougie: BougieConfig::default(),
        };
        let (spec, flavor) = resolve_php_inputs(project_root.path(), &project)
            .expect("an unpinned project must still resolve");
        assert_eq!(flavor, Flavor::Nts);
        // Whatever this machine has installed, the spec is usable: an
        // exact pin or the open `>=8.0` lower bound, never an error.
        match spec {
            VersionLike::Version(pv) => assert!(pv.major >= 8),
            VersionLike::Constraint(c) => {
                assert!(c.matches(&composer_semver::Version::parse("8.5.0").unwrap()));
            }
        }
    }

    #[test]
    fn expand_tilde_rewrites_home_prefix_only() {
        use std::path::Path;
        // Absolute and relative paths pass through untouched (no HOME
        // dependency), as does `~user` — we don't resolve other users.
        assert_eq!(
            expand_tilde(Path::new("/opt/php/bin/php")),
            PathBuf::from("/opt/php/bin/php")
        );
        assert_eq!(
            expand_tilde(Path::new("~bob/php")),
            PathBuf::from("~bob/php")
        );
        // Reads ambient HOME rather than mutating it (which would race
        // other tests in this binary). CI always sets HOME.
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            assert_eq!(expand_tilde(Path::new("~")), home);
            assert_eq!(
                expand_tilde(Path::new("~/php8.3/bin/php")),
                home.join("php8.3/bin/php")
            );
        }
    }
    use bougie_config::BougieConfig;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    #[cfg(unix)]
    #[test]
    fn client_shims_follow_service_declarations() {
        let td = TempDir::new().unwrap();
        let bin_dir = td.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        // The stem must be `bougie` for the owned-link check.
        let bougie_bin = td.path().join("bougie");
        std::fs::write(&bougie_bin, "fake").unwrap();

        let is_link = |name: &str| {
            bin_dir
                .join(name)
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink())
        };

        // mariadb declared → its clients (and only its clients) appear.
        let declared: BTreeSet<String> = ["mariadb".to_string()].into();
        write_client_shims(&bin_dir, &bougie_bin, &declared).unwrap();
        assert!(is_link("mysqldump"));
        assert!(is_link("mariadb"));
        assert!(!is_link("redis-cli"));

        // Swap declarations → old links are garbage-collected, new
        // ones appear.
        let declared: BTreeSet<String> = ["redis".to_string()].into();
        write_client_shims(&bin_dir, &bougie_bin, &declared).unwrap();
        assert!(!is_link("mysqldump"));
        assert!(is_link("redis-cli"));

        // A foreign regular file squatting on a client name is never
        // garbage-collected.
        std::fs::write(bin_dir.join("mysqladmin"), "user file").unwrap();
        write_client_shims(&bin_dir, &bougie_bin, &declared).unwrap();
        assert_eq!(
            std::fs::read_to_string(bin_dir.join("mysqladmin")).unwrap(),
            "user file"
        );
    }

    #[cfg(unix)]
    #[test]
    fn retires_bougie_owned_composer_shim_but_spares_user_files() {
        use std::os::unix::fs::symlink;

        let td = TempDir::new().unwrap();
        let bin_dir = td.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        // Owned-link detection keys on the target's file stem being
        // `bougie`, so the fake binary must be named exactly that.
        let bougie_bin = td.path().join("bougie");
        std::fs::write(&bougie_bin, "fake").unwrap();
        let composer = bin_dir.join("composer");

        // A bougie-owned `composer` symlink is retired.
        symlink(&bougie_bin, &composer).unwrap();
        remove_owned_shim_in(&bin_dir, "composer").unwrap();
        assert!(composer.symlink_metadata().is_err());

        // A user's real `composer` (a regular file / phar) is left alone.
        std::fs::write(&composer, "real phar").unwrap();
        remove_owned_shim_in(&bin_dir, "composer").unwrap();
        assert_eq!(std::fs::read_to_string(&composer).unwrap(), "real phar");
        std::fs::remove_file(&composer).unwrap();

        // A foreign symlink (target isn't a `bougie` binary) is spared.
        let other = td.path().join("their-composer.phar");
        std::fs::write(&other, "x").unwrap();
        symlink(&other, &composer).unwrap();
        remove_owned_shim_in(&bin_dir, "composer").unwrap();
        assert!(composer.symlink_metadata().is_ok());
        std::fs::remove_file(&composer).unwrap();

        // An absent link is a no-op success.
        remove_owned_shim_in(&bin_dir, "composer").unwrap();
    }

    #[test]
    fn fragment_name_parsed_only_for_baseline_extensions() {
        // Only filenames in `<digits>-<name>.ini` shape with a name
        // that's in the baseline set return Some — core fragments
        // (statically built into bin/php — e.g. openssl) deliberately
        // return None so they can't be opted out via `ext-X = false`.
        assert_eq!(ext_name_from_fragment("20-readline.ini"), Some("readline"));
        assert_eq!(ext_name_from_fragment("20-ctype.ini"), Some("ctype"));
        assert_eq!(ext_name_from_fragment("20-mbstring.ini"), Some("mbstring"));
        assert_eq!(ext_name_from_fragment("20-openssl.ini"), None); // static core
        assert_eq!(ext_name_from_fragment("20-curl.ini"), Some("curl"));
        assert_eq!(ext_name_from_fragment("notfragment.txt"), None);
        assert_eq!(ext_name_from_fragment("custom.ini"), None);
    }

    #[test]
    fn baseline_opt_outs_filters_to_baseline_disabled_only() {
        let mut exts = BTreeMap::new();
        exts.insert("readline".into(), ExtensionPin::Disabled(false));
        exts.insert("redis".into(), ExtensionPin::Disabled(false)); // not baseline
        exts.insert("ctype".into(), ExtensionPin::Version("1.0".into())); // pinned, not disabled
        let project = ProjectConfig {
            composer: None,
            bougie: BougieConfig {
                extensions: exts,
                ..Default::default()
            },
        };
        let out = baseline_opt_outs(&project);
        assert!(out.contains("readline"));
        assert!(!out.contains("redis"));
        assert!(!out.contains("ctype"));
    }

    #[test]
    fn migrate_legacy_layout_rescues_conf_d_local_and_clears_old_dir() {
        let proj = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let paths = Paths::new(home.path().to_path_buf(), home.path().to_path_buf());

        // Old layout: a top-level `.bougie/` with a machine-local
        // fragment (the one thing that can't be regenerated) plus some
        // disposable state.
        let legacy_local = proj.path().join(".bougie").join("conf.d-local");
        std::fs::create_dir_all(&legacy_local).unwrap();
        std::fs::write(
            legacy_local.join("20-tideways.ini"),
            "extension=/x/tideways.so\n",
        )
        .unwrap();
        std::fs::create_dir_all(proj.path().join(".bougie").join("bin")).unwrap();

        migrate_legacy_layout(&paths, proj.path());

        // conf.d-local moved under $BOUGIE_HOME, keyed by project hash.
        let dest = paths.project_confd_local(proj.path());
        assert!(
            dest.join("20-tideways.ini").is_file(),
            "fragment must survive"
        );
        // The stale top-level dir is gone.
        assert!(
            !proj.path().join(".bougie").exists(),
            "legacy .bougie/ must be removed"
        );
    }

    #[test]
    fn migrate_legacy_layout_is_noop_without_old_dir() {
        let proj = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let paths = Paths::new(home.path().to_path_buf(), home.path().to_path_buf());
        // No top-level `.bougie/` → nothing happens, no panic.
        migrate_legacy_layout(&paths, proj.path());
        assert!(!paths.project_confd_local(proj.path()).exists());
    }

    #[test]
    fn is_ext_enabled_in_project_finds_replicated_and_user_fragments() {
        let td = TempDir::new().unwrap();
        let dir = td.path().join("vendor/bougie/conf.d");
        std::fs::create_dir_all(&dir).unwrap();
        // Replicated core fragment.
        std::fs::write(dir.join("00-20-openssl.ini"), "extension=openssl\n").unwrap();
        // Replicated baseline fragment.
        std::fs::write(dir.join("00-20-mbstring.ini"), "extension=mbstring\n").unwrap();
        // User-added via ext add.
        std::fs::write(dir.join("20-redis.ini"), "extension=redis\n").unwrap();

        assert!(is_ext_enabled_in_project(&dir, "openssl"));
        assert!(is_ext_enabled_in_project(&dir, "mbstring"));
        assert!(is_ext_enabled_in_project(&dir, "redis"));
        assert!(!is_ext_enabled_in_project(&dir, "xdebug"));
        assert!(!is_ext_enabled_in_project(&dir, "pdo_mysql"));
    }

    fn pv(major: u32, minor: u32) -> PartialVersion {
        PartialVersion {
            major,
            minor: Some(minor),
            patch: None,
        }
    }

    #[test]
    fn reconcile_system_conf_d_drops_stale_managed_keeps_matching_and_user() {
        // Mirrors the system-PHP switch bug: a project synced against
        // managed 8.5 left `+php85` fragments; resolving to a system 8.4
        // must drop the baseline managed fragments and the minor-mismatched
        // ext fragment, keep a matching-minor managed ext, and never touch a
        // hand-authored fragment.
        let td = TempDir::new().unwrap();
        let dir = bougie_paths::project::confd(td.path());
        std::fs::create_dir_all(&dir).unwrap();

        // Baseline managed fragment for the old managed minor — always wrong
        // under a system interpreter.
        std::fs::write(
            dir.join("00-20-ffi.ini"),
            "; managed by bougie — do not edit\n\
             extension=/s/ext-ffi-8.5.7+php85-nts-abc/ffi.so\n",
        )
        .unwrap();
        // Managed ext fragment at the old minor — ABI-incompatible with 8.4.
        std::fs::write(
            dir.join("35-pdo_mysql.ini"),
            "; managed by bougie — do not edit; regenerated by `bougie ext add pdo_mysql`\n\
             extension=/s/ext-pdo_mysql-8.5.6+php85-nts-def/pdo_mysql.so\n",
        )
        .unwrap();
        // Managed ext fragment already at the system minor — keep it.
        std::fs::write(
            dir.join("20-redis.ini"),
            "; managed by bougie — do not edit; regenerated by `bougie ext add redis`\n\
             extension=/s/ext-redis-6.1.0+php84-nts-ghi/redis.so\n",
        )
        .unwrap();
        // Hand-authored fragment — never touched.
        std::fs::write(dir.join("99-tune.ini"), "memory_limit=512M\n").unwrap();

        reconcile_system_conf_d(td.path(), pv(8, 4)).unwrap();

        assert!(
            !dir.join("00-20-ffi.ini").exists(),
            "baseline managed fragment should be dropped"
        );
        assert!(
            !dir.join("35-pdo_mysql.ini").exists(),
            "stale-minor managed ext should be dropped"
        );
        assert!(
            dir.join("20-redis.ini").exists(),
            "matching-minor managed ext should be kept"
        );
        assert!(
            dir.join("99-tune.ini").exists(),
            "user fragment must be left alone"
        );
    }

    #[test]
    fn reconcile_system_conf_d_handles_missing_dir() {
        let td = TempDir::new().unwrap();
        reconcile_system_conf_d(td.path(), pv(8, 4)).unwrap();
    }

    #[test]
    fn php_minor_token_extracts_store_label() {
        assert_eq!(
            php_minor_token("extension=/s/ext-protobuf-5.35.1+php85-nts-abc1234/protobuf.so"),
            Some("+php85".to_string())
        );
        assert_eq!(
            php_minor_token("zend_extension=/s/ext-xdebug-3.4.0+php81-nts-deadbeef/xdebug.so"),
            Some("+php81".to_string())
        );
        // Core / baseline-replicated fragments carry no store token.
        assert_eq!(php_minor_token("extension=protobuf"), None);
        assert_eq!(php_minor_token("extension=/install/etc/redis.so"), None);
    }

    #[test]
    fn ext_fragment_is_stale_detects_mismatched_minor() {
        // The #360 repro: a `20-protobuf.ini` written for php85 lingers
        // after the project repins to ~8.1 — its `.so` is ABI-incompatible
        // with the 8.1 interpreter and must be re-resolved.
        let td = TempDir::new().unwrap();
        let dir = td.path().to_path_buf();
        std::fs::write(
            dir.join("20-protobuf.ini"),
            "; managed by bougie\nextension=/s/ext-protobuf-5.35.1+php85-nts-abc1234/protobuf.so\n",
        )
        .unwrap();

        assert!(ext_fragment_is_stale(&dir, "protobuf", pv(8, 1)));
        // Same fragment is *not* stale against the minor it was built for.
        assert!(!ext_fragment_is_stale(&dir, "protobuf", pv(8, 5)));
    }

    #[test]
    fn ext_fragment_is_stale_ignores_tokenless_fragments() {
        // Baseline-replicated (`00-*`) and core fragments point into the
        // install tree with no `+php<NN>` token — they're regenerated each
        // sync, so they must never be flagged stale (which would force a
        // pointless re-resolve).
        let td = TempDir::new().unwrap();
        let dir = td.path().to_path_buf();
        std::fs::write(dir.join("00-20-mbstring.ini"), "extension=mbstring\n").unwrap();
        std::fs::write(
            dir.join("00-20-intl.ini"),
            "extension=/install/etc/intl.so\n",
        )
        .unwrap();

        assert!(!ext_fragment_is_stale(&dir, "mbstring", pv(8, 1)));
        assert!(!ext_fragment_is_stale(&dir, "intl", pv(8, 1)));
        // No fragment at all → not stale.
        assert!(!ext_fragment_is_stale(&dir, "redis", pv(8, 1)));
    }

    /// Regression for #106: bougie run -- composer update used to
    /// fail with `invalid patch version component: "*"` whenever a
    /// project's composer.json declared a Composer-style wildcard in
    /// `require.php`. `composer-semver`'s parser handles the full
    /// Composer grammar (wildcards, hyphen ranges, unions, ...), so
    /// these now parse and lower to a constraint the resolver can
    /// satisfy against bougie's exact-triple PHP versions.
    #[test]
    fn require_php_accepts_composer_wildcards_and_unions() {
        use bougie_config::ComposerJson;
        use std::collections::{BTreeMap, BTreeSet};
        for require_php in [
            "8.3.*",
            "8.*",
            "^8.0 || 8.*",
            ">=8.0",
            "^8.3",
            "7.4 - 8.4",
            ">=8.0,<9",
            "*",
        ] {
            let project = ProjectConfig {
                composer: Some(ComposerJson {
                    require_php: Some(require_php.to_string()),
                    require_extensions: BTreeSet::new(),
                    direct_requires: 0,
                    extra_bougie: None,
                    scripts: BTreeMap::new(),
                }),
                bougie: BougieConfig::default(),
            };
            let td = TempDir::new().unwrap();
            let (spec, _flavor) = resolve_php_inputs(td.path(), &project)
                .unwrap_or_else(|e| panic!("resolve_php_inputs({require_php:?}) failed: {e}"));
            // The wildcard cases must produce a Constraint, not a
            // bare-version VersionLike — they're ranges, not pins.
            assert!(
                matches!(spec, VersionLike::Constraint(_)),
                "{require_php:?} should produce a Constraint, got {spec:?}"
            );
        }
    }

    #[test]
    fn is_ext_enabled_handles_missing_conf_d_dir() {
        // Sync's auto-install step runs after replicate, which creates
        // the conf.d dir, but a malformed project (no .bougie dir) is
        // possible — must not panic.
        let td = TempDir::new().unwrap();
        assert!(!is_ext_enabled_in_project(
            &td.path().join("nonexistent"),
            "redis"
        ));
    }

    #[test]
    fn replicate_skips_opted_out_baseline_fragments() {
        let install = TempDir::new().unwrap();
        let project = TempDir::new().unwrap();
        let src = install.path().join("etc/php/conf.d");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("20-readline.ini"), "extension=readline\n").unwrap();
        std::fs::write(src.join("20-ctype.ini"), "extension=ctype\n").unwrap();
        std::fs::write(src.join("20-mbstring.ini"), "extension=mbstring\n").unwrap();

        let mut opt_out = BTreeSet::new();
        opt_out.insert("readline".into());
        replicate_install_conf_d(install.path(), project.path(), &opt_out).unwrap();

        let dst = project.path().join("vendor/bougie/conf.d");
        assert!(dst.join("00-20-ctype.ini").exists());
        // mbstring isn't baseline, so it can't be opted out via this
        // path — replicate copies it through. (User-added per-ext
        // fragments are out of scope for baseline opt-out.)
        assert!(dst.join("00-20-mbstring.ini").exists());
        assert!(!dst.join("00-20-readline.ini").exists());
    }

    /// Re-sync replaces in place rather than wiping first: an unchanged
    /// fragment is left untouched (same inode, so a PHP starting
    /// mid-sync always finds it), a changed one is replaced, and ones the
    /// install dropped, or the project opted out of, are pruned.
    #[cfg(unix)]
    #[test]
    fn replicate_updates_in_place_and_prunes_dropped_fragments() {
        use std::os::unix::fs::MetadataExt;
        let install = TempDir::new().unwrap();
        let project = TempDir::new().unwrap();
        let src = install.path().join("etc/php/conf.d");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("20-ctype.ini"), "extension=ctype\n").unwrap();
        std::fs::write(src.join("20-intl.ini"), "extension=intl\n").unwrap();
        std::fs::write(src.join("20-readline.ini"), "extension=readline\n").unwrap();
        std::fs::write(src.join("20-gone.ini"), "extension=gone\n").unwrap();
        replicate_install_conf_d(install.path(), project.path(), &BTreeSet::new()).unwrap();

        let dst = project.path().join("vendor/bougie/conf.d");
        let ino = |name: &str| std::fs::metadata(dst.join(name)).unwrap().ino();
        let ctype_ino = ino("00-20-ctype.ini");

        std::fs::remove_file(src.join("20-gone.ini")).unwrap();
        std::fs::write(src.join("20-intl.ini"), "extension=intl\nintl.x=1\n").unwrap();
        let opt_out: BTreeSet<String> = ["readline".to_owned()].into_iter().collect();
        replicate_install_conf_d(install.path(), project.path(), &opt_out).unwrap();

        assert_eq!(
            ino("00-20-ctype.ini"),
            ctype_ino,
            "unchanged fragment was rewritten"
        );
        assert!(
            std::fs::read_to_string(dst.join("00-20-intl.ini"))
                .unwrap()
                .ends_with("extension=intl\nintl.x=1\n")
        );
        assert!(
            !dst.join("00-20-gone.ini").exists(),
            "dropped fragment lingered"
        );
        assert!(
            !dst.join("00-20-readline.ini").exists(),
            "opted-out fragment lingered"
        );
        let names: Vec<String> = std::fs::read_dir(&dst)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert_eq!(names, Vec::<String>::new(), "temp files left behind");
    }

    /// Reproduces the `Module "<ext>" is already loaded` warning seen
    /// after an ext migrates from "composer-required, not in baseline"
    /// to "in the install's baseline set." Setup: a project that has a
    /// stale `20-ftp.ini` bougie wrote on an earlier sync (composer
    /// requires ftp, ftp not yet baseline). New sync replicates the
    /// install's `20-ftp.ini` to `00-20-ftp.ini`. Without the cleanup
    /// added in [`replicate_install_conf_d`], both load and PHP warns
    /// on every invocation. With the cleanup, the stale composer-write
    /// fragment is removed and only the baseline replication survives.
    #[test]
    fn replicate_drops_stale_composer_write_fragments() {
        let install = TempDir::new().unwrap();
        let project = TempDir::new().unwrap();
        let src = install.path().join("etc/php/conf.d");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("20-ftp.ini"), "extension=ftp\n").unwrap();
        std::fs::write(src.join("10-opcache.ini"), "zend_extension=opcache\n").unwrap();

        // Project state from an earlier sync: bougie's composer-write
        // path wrote 20-ftp.ini and 10-opcache.ini (both with the
        // `regenerated by` header) when neither was in the baseline.
        let dst = project.path().join("vendor/bougie/conf.d");
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(
            dst.join("20-ftp.ini"),
            "; managed by bougie — do not edit; regenerated by `bougie ext add ftp`\nextension=/path/to/ftp.so\n",
        )
        .unwrap();
        std::fs::write(
            dst.join("10-opcache.ini"),
            "; managed by bougie — do not edit; regenerated by `bougie ext add opcache`\nzend_extension=/path/to/opcache.so\n",
        )
        .unwrap();
        // A user-authored tunable for ftp at a different prefix —
        // must survive cleanup because it has no bougie header.
        std::fs::write(dst.join("25-ftp.ini"), "; user-authored\nftp.timeout=120\n").unwrap();

        replicate_install_conf_d(install.path(), project.path(), &BTreeSet::new()).unwrap();

        // Baseline replication ran for both names.
        assert!(dst.join("00-20-ftp.ini").exists());
        assert!(dst.join("00-10-opcache.ini").exists());
        // Stale bougie composer-write fragments cleaned up — no double
        // load on the next PHP invocation.
        assert!(!dst.join("20-ftp.ini").exists());
        assert!(!dst.join("10-opcache.ini").exists());
        // User-authored fragment at a different prefix is preserved.
        assert!(dst.join("25-ftp.ini").exists());
    }
}
#[cfg(not(unix))]
fn link_shim(target: &std::path::Path, link: &std::path::Path) -> io::Result<()> {
    std::fs::hard_link(target, link)
}
