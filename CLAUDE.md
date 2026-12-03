# bougie

A "uv for PHP": Composer-compatible package manager + PHP toolchain manager
+ dev server, written in Rust. Cross-platform (Linux / macOS / Windows).
Service supervision (bougied's supervisor + babysit + sandbox-run) is
Unix-only. bougied itself runs on Windows over a named pipe but answers
only the daemon-level methods (`service daemon status|stop|version`), and
`bougie server` runs on Windows via `php-cgi.exe`.

Repo: `cresset-tools/bougie`. Spec sibling: `cresset-tools/php-build-standalone`
(see `SERVER.md`, `DISTRIBUTION.md`, `SERVICES.md` upstream — they are the
contract for index format, server behavior, and service tarballs).

## Repo layout

- `crates/` — 28-member Cargo workspace (see below).
- `flake.nix` — Nix dev env with PHP, curl, bash, coreutils for running
  fixture-generation scripts. Does *not* provide the Rust toolchain (rustup
  handles that via `rust-toolchain.toml`).
- `rust-toolchain.toml` — Pinned Rust **1.100**, `rustfmt` + `clippy`.
- `release-please-config.json` / `.release-please-manifest.json` —
  release-please config. Single-component "bougie" package. Each
  `[package]` block inherits `[workspace.package].version` via
  `version.workspace = true`; the version literals release-please
  rewrites are all annotated with `# x-release-please-version` (the
  workspace version plus one per `[workspace.dependencies]` entry — see
  Release flow). All crates publish to crates.io on the `bougie-v<version>`
  tag.
- `.github/workflows/ci.yml` — Linux/macOS/Windows matrix. Windows builds
  only `-p bougie` (sandbox-run is Unix-only and `compile_error!`s elsewhere).
- `.github/workflows/release-please.yml` — Opens release PRs from
  conventional commits and refreshes `Cargo.lock` on the PR branch. On
  PR merge, release-please publishes the `bougie-v<version>` GitHub
  Release itself (creating the tag); dist (`bougie-release.yml`) runs
  with `create-release = false` and only uploads binaries onto it.
- `.cargo/config.toml` — Defines `cargo t` / `cargo test-all` aliases
  (both run `test --features test-fixtures`).
- `scripts/` — Fixture generators (Composer 2.8.12 phar driven). Run under
  `nix develop`.
- `*_PLAN.md` at repo root — In-flight design docs (see "Plan docs" below).
  Shipped plans get deleted, not archived.
- `website/` — VitePress site for bougie.tools (landing page + `/docs` +
  `/blog`). `docs/changelog.md` `@include`s the root `CHANGELOG.md`; the
  blog index + RSS feed are driven by `blog/posts.data.js` /
  `.vitepress/genFeed.ts`. Built + rsync-deployed by
  `.github/workflows/website.yml` (deploy is inert until
  `WEBSITE_DEPLOY_*` repo vars/secrets are set); the Rust CI matrix
  `paths-ignore`s it. Website commits use the `docs` type so
  release-please ignores them.
- `target/` — Standard Cargo build dir.

## Workspace crates

**Binary + CLI:**
- `bougie` — Main binary. Dispatch, `shim.rs` (argv[0] routing for
  `bougie-babysit`), `commands/` for subcommand impls.
- `bougie-cli` — clap derive types: `Cli`, `Command`, all subcommand enums.

**Composer ecosystem:**
- `bougie-composer` — re-exports the shared `composer.json` /
  `composer.lock` model (`composer-manifest`), plus inline metadata for
  single-file PHP scripts.
- `bougie-composer-resolver` — Native pubgrub-based Composer dep resolver +
  async metadata fetcher, plus `install/`, which runs `composer-install`
  with bougie's fetcher, cache dirs, `bougie login` credentials, progress
  bar and error types.
- `bougie-semver` — Composer-flavored semver (Version, Constraint, Stability)
  with ported composer/semver test cases.
- `bougie-version` — PHP version + Composer-constraint grammar (shared
  between CLI and resolver).

The Composer wire format and PHP-exact `json_encode` live in the shared
`composer-rs` workspace (crates.io: `composer-semver`, `composer-wire`,
`composer-php-json`), consumed by both bougie and sconce. `bougie-composer`
re-exports them (`bougie_composer::php_json`, `bougie_composer::metadata`).
The `composer.json` / `composer.lock` model, the native installer-plugin
ports, the autoloader generator, the patcher and the install-from-lock
engine come from the composer-client workspace (crates.io:
`composer-manifest`, `composer-installers`, `composer-autoload`,
`composer-patches`, `composer-install`), shared with magebuild.

**PHP toolchain / package management:**
- `bougie-backend` — Pluggable PHP-distribution backends (bougie index +
  windows.php.net).
- `bougie-index` — Index wire protocol + Sigstore TUF verifier.
- `bougie-fetch` — HTTP downloader with SHA-256 verification + tar.zst/zip
  extraction.
- `bougie-installer` — PHP runtime + extension installer; orchestrates
  download/extract into the install tree.
- `bougie-resolver` — PHP + extension manifest resolver (filters yanked,
  by flavor, picks highest matching).

**Platform / FS / process:**
- `bougie-platform` — Target triple, binfmt, ELF / Mach-O probing.
- `bougie-paths` — XDG / Windows path resolution (`BOUGIE_HOME`,
  `BOUGIE_CACHE`).
- `bougie-fs` — File locks, on-disk state, install-tree layout.
- `bougie-config` — `bougie.toml` / `composer.json` config model + merge.
- `bougie-output` — Text/JSON output channel + tables + progress.
- `bougie-errors` — Domain error taxonomy + exit-code map.

**Server / services:**
- `bougie-daemon` — `bougied` process supervisor: service lifecycle,
  health probes, restarts, provisioning (mariadb, redis, opensearch,
  rabbitmq, mailpit, mkcert, bougie-server). The IPC wire types,
  catalog, tenant ledger and credentials build everywhere; the runtime
  and supervisor modules (`supervisor`, `cgroup`, `sandbox`, `health`,
  `provisioners`, `migrate`, `store_fetch`, `ipc::service`) are
  `cfg(unix)`. On Windows `daemon/windows.rs` runs a named-pipe listener
  instead (`\\.\pipe\bougied-<hash of state dir>`, singleton lock on
  `bougied.lock`), started as `bougie __bougied` since Windows has no argv[0]
  override.
- `bougie-babysit` — Per-service babysitter shim spawned by bougied;
  owns the process group, proxies signals, reports exit via socketpair.
- `bougie-server` — Embedded HTTP/FastCGI dev server.
- `bougie-recipe` — Recipe DAG walker for `bougie make` task automation
  (Unix-only, freshness gating).

**Sandboxing (vendored):**
- `sandbox-run` — Cross-platform sandboxing: Linux Landlock (≥5.13)
  via `pre_exec`; macOS SBPL via `pre_exec`. Systemd-style options
  (`protect_system`, `read_only_paths`, `inaccessible_paths`, etc.).
- `macos-sandbox-sys` — FFI bindings for Apple's Sandbox framework
  (`sandbox_init_with_parameters`). Empty stub on non-macOS.

Both vendored (rather than path-dep'd) so the repo is self-contained for
build + audit. Both EUPL-1.2.

## CLI surface

Top-level subcommands (from `bougie-cli`):

- `init [--toml] [--name VENDOR/PACKAGE]` — Create a new project in the
  current directory.
- `new DIRECTORY [--toml] [--name VENDOR/PACKAGE]` — Create DIRECTORY under
  the cwd and scaffold a new project inside it.
- `ext {add,remove,list}` — Manage PHP extensions.
- `add <pkgs> [--dev] [--no-sync] [--frozen] [--resolution S]` /
  `remove <pkgs>` — uv-style top-level twins of `composer require`/`remove`.
  `add` uses the `@` supply syntax (`vendor/pkg@^1.0`) and a `>=X.Y`
  lower-bound default (vs `composer require`'s caret); shared engine,
  [`DefaultConstraint`] policy selects the default. `--frozen` = edit
  composer.json only; `--no-sync` = re-lock but don't install.
- `lock [--dry-run] [--resolution S] [--with-platform [--all-targets] [-U | -P NAME]]` —
  minimal `composer.lock` refresh
  (uv's `uv lock`): reconcile the lock with `composer.json`, holding each
  package at its locked version where still valid; re-resolve only what
  changed. Never bumps versions, never installs (use `bougie composer
  update` to pull newer). Content-hash match → offline no-op.
  `--with-platform` also writes the toolchain lock `bougie.lock` (PHP,
  extensions, services; per-target digests and manifest paths) and prints
  what moved. Locked installs fetch the recorded manifest by path and
  digest, never re-resolve the tag, so a republished tag cannot break them. Each
  build installs to its own `installs/<version>-<flavor>-<sha8>/` (blob
  sha256 prefix); `vendor/bougie/state/resolved-install` names the one a
  project runs, so projects locked to different builds of one version
  coexist. Unlocked installs reuse any installed build of the version,
  including an old-layout `installs/<version>-<flavor>/`. Re-locking
  keeps each pin that still satisfies its constraint (uv semantics);
  `--upgrade`/`-U` re-resolves all of them, `--upgrade-package`/`-P NAME`
  (`php`, an extension, a service) just one. When no pin moved, other targets'
  digests and the snapshot are kept. `--all-targets` records digests for
  every target the index serves instead of only this one.
- `--resolution {highest,lowest,lowest-direct}` (on `add`, `lock`, `sync`,
  `composer update`) is uv's version-preference knob: `highest` (default)
  picks newest in range, `lowest` picks oldest for every package,
  `lowest-direct` picks oldest for direct requires but newest for
  transitive. `composer require`/`composer update --prefer-lowest` map to
  `lowest`. Threaded into `bougie-composer-resolver`'s `ResolveProvider`
  (consumed in `choose_version`); recorded in the lock's `prefer-lowest`
  field when non-default.
- `tree [PACKAGE] [--no-dev]` — native dependency tree (uv's `uv tree`);
  delegates to the `composer show --tree` renderer.
- `outdated [pkgs] [--direct] [--major/minor/patch-only] [--strict]` —
  native outdated check; same engine as `composer outdated`.
- `version [VERSION] [--bump major|minor|patch] [--short] [--dry-run]` —
  Read or set the project's own version in `composer.json` (uv's `uv
  version`). Distinct from `self version` (the binary's version). Composer
  projects usually omit `version` (Packagist derives it from the tag), so a
  missing field is reported as a fact, not an error, and is only written
  when asked for. Set values are stored **verbatim** (`1.4.0`, not the
  normalized `1.4.0.0`); `--bump` zeroes the components to the right, drops
  any pre-release suffix, pads to three segments, and preserves a `v`
  prefix. A newly-added key is spliced after `description`/`name` rather
  than appended, so it doesn't land below `require`.
- `sync [--offline] [--locked | --frozen] [--dry-run]` — Install everything
  the project requires. `--locked` is the CI gate: require fresh
  `composer.lock` and `bougie.lock` files that already cover the current
  target, without changing either lock. `--frozen` installs both locks as
  written, skipping the staleness checks; it still needs digests for the
  current target and never writes either lock. A baseline extension a
  platform cannot build (gettext off Linux) is pinned in `bougie.lock` but
  carries no digest for that platform. On Windows, `[services]` is neither
  enforced nor treated as drift.
- `up [names...]` / `down [names...] [--purge]` — Start / stop declared
  services.
- `run [--with EXT=VER] [--no-sync] [--locked | --frozen] [--xdebug] -- ARGV...`
  — Run a command in the project env; supports ad-hoc extensions and xdebug
  overlay. The implicit sync installs from `bougie.lock` like `sync` does;
  `--locked` / `--frozen` check the locks even when no sync is needed.
- `php {install,uninstall,list,find,pin,upgrade,dir}` — Manage PHP
  interpreters.
- `composer {install,update,require,remove,show,why,why-not,outdated,audit,licenses,fund,status,validate,dump-autoload}`
  — Native, Composer-compatible command surface (the uv-pip model). bougie
  does **not** bundle or execute the Composer phar; every listed verb is a
  native reimplementation. An unrecognized subcommand
  (`create-project`, `archive`, `bump`, …) errors with a pointer to
  `bougie tool install composer/composer`. The `composer` shim symlink in
  `vendor/bougie/bin/` routes to these native subcommands, so `composer
  install` from a recipe or inside `bougie run` runs bougie's native
  installer. (bougie no longer seeds a global `composer` on the user's
  PATH — sync retires any stale one it previously placed.)
- `cache {clean,prune,dir,size}` — Cache management.
- `self {update,version}` — Manage the bougie binary.
- `skill {install,print}` — The coding-agent skill, in each agent's own
  convention. `--agent {claude,agents,cursor,copilot,gemini,plain}` selects
  the filename + frontmatter and is **repeatable** (`--agent a --agent b`
  or `--agent a,b`) — one run installs for as many agents as asked, so the
  result is always a list (`installs: [{agent, path, status}]`) and the
  text output is one line each. The prose is one asset
  (`commands/skill_assets/body.md`, plus `description.txt` for the
  frontmatter-bearing formats), `include_str!`'d rather than shipped
  alongside the binary so it can't drift from the CLI surface it
  describes. The per-agent layout is the `Target` table in
  `commands/skill.rs` — adding an agent is a `SkillAgent` variant plus a
  row.
  - **Location:** `--project` / `--user` (not every agent has a
    user-level file) / `--path DIR`, resolved **once** for the whole
    selection into a `Location`, which each agent then joins its own
    relative path onto. Every destination is resolved before anything is
    written, so a selection holding one agent the chosen scope can't
    serve fails outright instead of half-installing. With no location
    flag it prompts — which agents (multi-select, leading with any
    detected in the project), then where, offering only the scopes every
    selected agent supports — and errors naming the flags when stdin
    isn't a tty. `--agent` is the exception: unset and non-interactive,
    it defaults to `claude` rather than erroring, since a wrong *format*
    in a path you named is visible and cheap to redo, while a wrong
    *location* litters the disk.
  - **Ownership decides clobbering.** A dedicated file (`SKILL.md`,
    `bougie.mdc`, …) is bougie's whole file, so a differing one needs
    `--force` or a `y`; declining is `kept`, exit 0, not an error. A
    shared file (`AGENTS.md`, `GEMINI.md`) is the project's, so bougie
    splices only a `<!-- bougie:start -->` … `<!-- bougie:end -->` block
    and rewrites it unasked. Adding a block to a file that had none is
    `installed`, not `updated`.
  - Unit tests in `commands/skill.rs` pin the frontmatter shapes, the
    check-then-ask protocol, the verbs the body names, the splice's
    idempotence, and the multi-select answer parser; `tests/skill.rs`
    covers the per-agent and multi-agent install lifecycles.
- `server [NAME]` — Dev HTTP/FastCGI server. With no subcommand it's
  the project verb: register the current project with the shared
  bougied-managed server, print its `<name>.bougie.run` URL, and attach
  to its (host-scoped) log (Ctrl-C detaches). Subcommands: `run`
  (low-level primitive against an explicit `--config server.toml`, what
  bougied spawns), `status` (live host/pool table via control socket,
  `list` alias), `open`, `stop`, `logs`, `tls`, `hosts`. See
  `SERVER_CLI_PLAN.md`.
- `service {add,remove,list,catalog,exec,restart,status,credentials,logs,daemon}` —
  Dev services (`services` remains as a hidden alias). `exec` runs a
  service *client* tool (mariadb, mysqldump, redis-cli, rabbitmqctl, …)
  wired to the project's tenant; the curated
  clients are also linked into `vendor/bougie/bin/` at sync/`service
  add` time, so inside `bougie run` / recipes they resolve by bare name
  (argv[0] shim, connection injected from the tenant ledger — no daemon
  round-trip). `credentials` prints the project's tenant connection
  info — passwords included — for external clients (GUI DB tools);
  `--env` emits the exact `BOUGIE_SERVICE_*` lines `bougie run`
  injects (shared vocabulary: `bougie-daemon`'s `tenant_env`); offline,
  ledger-sourced, no daemon.
- `projects {list,purge}` — Cross-project tenant management (top-level).
  `projects list` lists every provisioned tenant across the shared
  services and the owning project (reads the on-disk tenant ledgers; no daemon);
  `projects purge` deprovisions tenants (orphaned-by-default, or `--project`/
  `--all`) — destructive, so it lists the targeted tenants and confirms
  unless `--yes`/`--dry-run`.
- `tool {install,run,list,upgrade,uninstall,inject,uninject,dir}` —
  uv-tool-style global PHP CLI tools (`crates/bougie-tool/`), each with
  its own vendor tree + pinned PHP under `$BOUGIE_LOCAL/tools/`. `tool
  run` (alias: the `bgx` binary, uvx-style) is the ephemeral lane; it
  derives PHP + extensions from the surrounding project (tool ∩
  project, tool wins; `--no-project` opts out) and layers a
  `cli-defaults/` `memory_limit=-1` ini into `PHP_INI_SCAN_DIR` so
  spawned child PHPs inherit it. See `TOOL_PLAN.md`.
- `make [task]` — Recipe DAG walker (`start` alias for `make start`).
- `format [ARGS...]` — Format the project's PHP, the way `uv format` runs
  ruff. bougie bundles no formatter: `commands/format.rs` downloads a
  *pinned* `wick` binary (cresset-tools/wick — unconfigurable, Laravel
  Pint-style), caches it under `<cache>/wick/<version>/`, and execs it
  with every arg forwarded verbatim (`--check`, `--diff`, paths, `-`).
  Pin via `BOUGIE_WICK_VERSION`; same mirror→GitHub + SHA-256 fetch as
  `self update`. Cross-platform (wick ships Windows binaries).

Global flags: `--quiet`, `--verbose`, `--format {text,json-v1}`.

## Build / test / lint conventions

- **Tests:** `cargo t` (alias for `cargo test --features test-fixtures`).
  The `test-fixtures` feature gates a `fake-redis` test bin; keeping it
  non-default avoids shipping test infra in installs.
- **Windows tests:** only `-p bougie --lib --test windows_smoke` plus
  `-p bougie-daemon --lib`. Most integration tests are Unix-only.
- **Lints:** `unsafe_code = "deny"`, `missing_debug_implementations = "warn"`,
  `clippy::pedantic = "warn"` with opt-outs `module_name_repetitions`,
  `must_use_candidate`, `missing_errors_doc`.
- **Unsafe policy:** two allowlisted `#[allow(unsafe_code)]` sites:
  `bougie-daemon/src/daemon/supervisor.rs` (pre_exec setup: `libc_dup2`
  for socket fd 3 + `sandbox_run::apply_sandbox`), and
  `bougie-platform/src/process.rs` (Windows-only `SetHandleInformation` so
  detached children such as bougied don't inherit the CLI's stdio; std's
  `inherit_handles` is still unstable). Adding any new allowlist requires
  explicit review.
- **Release profile:** `codegen-units = 1`, `lto = "fat"`,
  `panic = "abort"`, `strip = "symbols"`.
- **`profiling` profile:** inherits `release` with line tables, no strip.
- **Formatting is CI-enforced.** `rustfmt.toml` pins `style_edition =
  "2024"` and the `fmt` job in `ci.yml` runs `cargo fmt --all -- --check`
  on every push and PR. Run `cargo fmt --all` before committing. The pin
  matters: rustfmt *defaults* style_edition to the crate edition, so
  without it a toolchain bump silently reflows the tree — which is how it
  drifted to 312 unformatted files before the check existed. Note rustfmt
  is not always idempotent in one pass; if `--check` still complains after
  formatting, run it twice.
- **No Justfile / Makefile.** Plain Cargo + shell scripts.
- **Edition 2024**, MSRV 1.95.

## Release flow

Conventional commits (`feat:`, `fix:`, `chore:`, etc.) drive
release-please. On every push to `main`, release-please scans commits
since the last `bougie-v*` tag and opens/updates a release PR that
bumps every annotated version pin and prepends to `CHANGELOG.md`.
Merging the PR tags `bougie-v<version>`, which triggers
`bougie-release.yml` (cargo-dist) to build the binary matrix.

- **Single component, lockstep versioning.** `release-please-config.json`
  declares one package (`"."`, component `bougie`). Every workspace member
  inherits `workspace.package.version` (or is bumped via an explicit pin)
  on the same release cadence — the unified version isn't semantically
  meaningful, it just means a leaf-only `fix:` commit still drives a
  top-level release. This is the uv approach (their internal crates sit
  at `0.0.X` while `uv` is at `0.11.X`); bougie keeps everything at the
  bougie version.
- **Version literals are annotated, not avoided.** `[package]` blocks
  inherit `[workspace.package].version` via `version.workspace = true`,
  so they hold no literal. But every `[workspace.dependencies]` entry
  carries both `path` *and* a `version = "..."` requirement — cargo
  rejects a published crate whose normal deps lack a version, and there
  is no `version.workspace = true` for a dependency's version field. So
  each is a literal, tagged with `# x-release-please-version` so
  release-please bumps it in lockstep with the workspace version.
  `crates/bougie/Cargo.toml` is a release-please `extra-file` (alongside
  root `Cargo.toml`) so its inline literals get bumped too. If you add a
  new internal dep, annotate its `version`.
- **One `default-features = false` exception** in
  `crates/bougie/Cargo.toml` keeps an inline `bougie-index = { path =
  "...", version = "...", default-features = false }` block: cargo
  rejects member-level `default-features = false` overrides when the
  workspace entry has defaults on, so the bin bypasses workspace
  inheritance for that one dep. It carries its own annotated version
  literal.
- **Cargo.lock is refreshed in-workflow.** release-please doesn't
  understand `Cargo.lock`; the workflow runs `cargo update --workspace`
  on the PR branch and pushes the result so CI builds aren't
  broken by a stale lockfile.
- **Published to crates.io.** All 28 crates publish on the
  `bougie-v<version>` release via `.github/workflows/crates-publish.yml`
  (`cargo ws publish --publish-as-is`, topo-ordered, idempotent, and
  self-retrying past crates.io index-propagation lag). Auth is crates.io
  Trusted Publishing (OIDC) — no long-lived registry secret. cargo-dist
  (`bougie-release.yml`) independently owns the GitHub Release binaries
  on the same tag. Test fixtures are `exclude`d from the heavier crates
  (bougie-composer-resolver, the `bougie` bin) to
  keep packed crates lean.

**Use conventional commit prefixes** or release-please won't pick the
change up. Examples in `git log`: `feat(composer-resolver): ...`,
`fix(release): ...`, `perf(...)`, `refactor(...)`, `test(...)`,
`docs(...)`, `chore: ...`.

## Plan docs (in-flight)

- `RESOLVER_TEST_PLAN.md` — Resolver test architecture (composer/semver
  conformance, fixtures, cross-check, derivation snapshots). The native
  resolver itself shipped (its `RESOLVER_PLAN.md` was deleted on
  completion, incl. Phase D VCS/source support); this covers the test
  suite's remaining layer.
- `SERVER_CLI_PLAN.md` — `bougie server` CLI surface redesign: the
  project verb over the shared daemon + `status`/`open`/`stop`/`logs`,
  plus a standalone foreground fallback for Windows. All phases shipped
  (Windows path compile-verified, runtime pending CI); delete once CI
  confirms the Windows build.
- `TOOL_PLAN.md` — `bougie tool` (uv-tool-style globally-installed
  isolated PHP CLI tools). Phases 1–3 shipped (Unix
  install/uninstall/list, `--with`/inject, ephemeral `tool run` +
  `bgx`, project context for runs, CLI ini defaults); Windows +
  PATH-ergonomics phases pending.

When a plan ships, **delete** the file rather than archiving it. The repo
root is for current work; shipped plans live in git history.

## External specs

`cresset-tools/php-build-standalone` is the spec source for:
- **`SERVER.md`** — `bougie server` HTTP/FastCGI behavior.
- **`DISTRIBUTION.md`** — Index manifest shape, blob kinds, closure
  semantics.
- **`SERVICES.md`** — Service catalog model.

Bougie consumes those specs; changes that affect wire format need
coordinated PRs.

## Invariants and conventions

- **No Composer plugins.** Bougie never runs plugin install-time hooks.
  When users need a plugin's behavior (composer/installers paths, Symfony
  Flex recipes, Laravel package discovery), reimplement it natively. See
  `bougie-recipe` for the Flex-recipe lane and `composer-installers` (in
  composer-client) for the declarative-plugin ports.
- **Root `composer.json` scripts: opt-in, off by default.** Composer only
  ever runs scripts from the *root* package (never dependencies), so they
  are the project author's own commands. `bougie-scripts` runs them when
  enabled via `[scripts] run = true` / `--scripts` (parse → classify →
  dispatch). The default stays deterministic-native: scripts don't run,
  and bougie reproduces the effect of the ones it can (Laravel discovery
  via `composer-installers`). PHP-callback entries (`Class::method`) are
  warn-skipped except a small native allowlist. The resolver fires
  lifecycle hooks (`ScriptHooks`) during `install_from_lock`; the CLI
  (`commands/scripts.rs`) builds the `ScriptContext`.
- **Byte-equivalent Composer output where applicable.**
  `composer-autoload` matches Composer 2.8.12's `autoload_*.php`
  byte-for-byte across the fixture suite. `bougie-php-json` exists
  solely to match PHP's `json_encode` byte output for content hashing.
- **Conventional commits required** (see Release flow).
- **Sandbox-by-default for spawned services.** Anything bougied
  spawns goes through `bougie-babysit` + `sandbox-run`.
- **Vendored crates stay self-contained.** Don't replace `sandbox-run`
  / `macos-sandbox-sys` with path-deps to sibling repos.

## Where to look first

- New CLI flag: `crates/bougie-cli/src/lib.rs`.
- New subcommand impl: `crates/bougie/src/commands/`.
- Composer-side change: `crates/bougie-composer{,-resolver}/`.
- Autoloader or installer-plugin change: `composer-autoload` /
  `composer-installers` in composer-client (`products/mage/composer/composer-client`
  in the monorepo), whose `scripts/generate-autoload-fixtures.sh` regenerates
  fixtures if expected output shifts.
- Server / FastCGI: `crates/bougie-server/`.
- Service supervision / sandboxing: `crates/bougie-daemon/`,
  `crates/bougie-babysit/`, `crates/sandbox-run/`.
- Index / TUF: `crates/bougie-index/`, `crates/bougie-fetch/`.
