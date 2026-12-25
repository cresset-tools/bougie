# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.59.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.58.3...bougie-v0.59.0) (2026-12-25)


### Features

* **bougie:** make the sign-in and share URLs clickable ([6b41c4e](https://github.com/cresset-tools/bougie/commit/6b41c4e9181a8d44c6b6f9f7f3afaac806f12f44))


### Bug Fixes

* **bougie:** bump serde_json to 1.0.157 for RustSec advisories ([5c95913](https://github.com/cresset-tools/bougie/commit/5c959132bcf1f74c35b26a45ce30e1d8a4c658a3))
* **bougie:** decide virtual packages after the packages that require them ([c134531](https://github.com/cresset-tools/bougie/commit/c1345316543fdf0379b95a6869f4e06e34ae8334))
* **bougie:** don't claim the browser opened when the launcher failed ([b822e94](https://github.com/cresset-tools/bougie/commit/b822e9473999a9a0a66339d11ec8184f8e6a178e))
* **bougie:** don't re-resolve requires with a stability flag on every lock ([00104ef](https://github.com/cresset-tools/bougie/commit/00104ef522962fc93bf2dbbd1023ca6ffdab71ec))
* **bougie:** find packages from vcs and path repositories in bougie add ([e8bb439](https://github.com/cresset-tools/bougie/commit/e8bb4392afa2ee9b8ce1eaee462b65d305ad5307))
* **bougie:** make Magento shares work on Mage-OS and reach the admin ([ae94cbe](https://github.com/cresset-tools/bougie/commit/ae94cbed4c2ed2874da80839b4ab6efea7e4f1c8))
* **bougie:** share and server URLs use the port the server bound ([867dc05](https://github.com/cresset-tools/bougie/commit/867dc053853abf939b0e085f48828630eebb5a0a))

## [0.58.3](https://github.com/cresset-tools/bougie/compare/bougie-v0.58.2...bougie-v0.58.3) (2026-12-08)


### Bug Fixes

* **bougie:** install each PHP build in its own directory ([8ee06cc](https://github.com/cresset-tools/bougie/commit/8ee06cc2f2b23d5e63fe9900c75dce562ff469e9))
* **bougie:** locked installs fetch the pinned manifest, not the live tag ([64029c8](https://github.com/cresset-tools/bougie/commit/64029c8d643d898988213671c6942b95e93f199d))
* **bougie:** upgrade walkdir to 3 ([e45241d](https://github.com/cresset-tools/bougie/commit/e45241d4f12afb5b6ec517c9cedb92dde8f9329b))

## [0.58.2](https://github.com/cresset-tools/bougie/compare/bougie-v0.58.1...bougie-v0.58.2) (2026-12-01)


### Bug Fixes

* **bougie:** keep forwarding php-fpm output past a line cut mid-character ([3629500](https://github.com/cresset-tools/bougie/commit/362950019991533c2f65e7645e0053d41c3134bf))
* **bougie:** stop the dev server deadlocking when generated/code is re-armed ([53fc85a](https://github.com/cresset-tools/bougie/commit/53fc85a200c0fce45fb9d8f0af341bd2460ff430))

## [0.58.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.58.0...bougie-v0.58.1) (2026-12-01)


### Bug Fixes

* **bougie:** default rabbitmq to 4.2.9, the version the index publishes ([9ffed36](https://github.com/cresset-tools/bougie/commit/9ffed3628dfd7d6248280a0e06ba26a2138553b6))

## [0.58.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.57.2...bougie-v0.58.0) (2026-12-01)


### Features

* **bougie:** install extensions a manifest lists under requires ([9779f0f](https://github.com/cresset-tools/bougie/commit/9779f0f04c8048038faaa4dfa389e8aec29860c0))
* **bougie:** keep projects' OpenSearch data across version changes ([acabbd5](https://github.com/cresset-tools/bougie/commit/acabbd515626f5ac13ee3f5a4ae79bdd5a08fee4))
* **bougie:** offer OpenSearch 3.10.1 as a service version ([3a08092](https://github.com/cresset-tools/bougie/commit/3a080922ef764ffaf5f94204251fde1cb31f7676))


### Bug Fixes

* **daemon:** never publish or use a partial credential key ([8524263](https://github.com/cresset-tools/bougie/commit/8524263d1aa59893936d2184899b215bf410d773))
* **deps:** bump curve25519-dalek to 5.1.0 (RUSTSEC-2026-0620) ([6f122a7](https://github.com/cresset-tools/bougie/commit/6f122a78bb548325eb1d80caeb597a0c6f2f9ce3))
* **fs:** shared atomic-write helper with unique temp names ([e22bdd2](https://github.com/cresset-tools/bougie/commit/e22bdd27038264b4dc020829d2909450efc98305))
* replace in-place rewrites with atomic writes ([3c5530b](https://github.com/cresset-tools/bougie/commit/3c5530b4c880c37e87270df47ecbee6c015ca101))
* **service:** replace mariadb client option file atomically ([c15d492](https://github.com/cresset-tools/bougie/commit/c15d49256460f3b65bbb87610ce3f9115a7763bc))
* **shim:** lift CLI memory_limit via scan dir, not argv ([8d5f960](https://github.com/cresset-tools/bougie/commit/8d5f960d1945e132ad1fe1eb02ee2d206bdd9c80))

## [0.57.2](https://github.com/cresset-tools/bougie/compare/bougie-v0.57.1...bougie-v0.57.2) (2026-11-27)


### Bug Fixes

* **bougie:** bump url to 2.5.9 for RUSTSEC-2026-0592 ([bd7ca7b](https://github.com/cresset-tools/bougie/commit/bd7ca7bc2b4a365174cc075eab763687a24314e6))
* **bougie:** give redis 4096 databases and stop double-allocating them ([1f96a09](https://github.com/cresset-tools/bougie/commit/1f96a091c936134ddf834ac81093a24d2a5e98ba))
* **bougie:** stop `db refresh` reseeding after a skipped pull ([9149362](https://github.com/cresset-tools/bougie/commit/9149362ed6b0d60cea3d2ab4459b2221c1dceda7))
* **bougie:** use the redis cache adapter on Mage-OS 4 ([e8fbecb](https://github.com/cresset-tools/bougie/commit/e8fbecb2d5e17f36097a71e77936eee091529f52))

## [0.57.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.57.0...bougie-v0.57.1) (2026-11-19)


### Bug Fixes

* **bougie:** resolve extensions published as pre-releases ([c32d1a2](https://github.com/cresset-tools/bougie/commit/c32d1a2c2e86807436700c486d4ff3b014223ccd))
* **bougie:** stop retrying downloads that answer 401, 403 or 404 ([418b625](https://github.com/cresset-tools/bougie/commit/418b625cbd923e6a91f5dadedc5540ab735b4e30))

## [0.57.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.56.0...bougie-v0.57.0) (2026-11-19)


### Features

* **login:** sign in through the browser without typing a code ([ef3b940](https://github.com/cresset-tools/bougie/commit/ef3b940d5713ec7bb34188357a97d8d6d5f446f0))


### Bug Fixes

* **bougie:** build the service sandbox before fork, not in pre_exec ([3a9967b](https://github.com/cresset-tools/bougie/commit/3a9967bad41ae60e06ca74e39c431cc14fce2760))
* **bougie:** bump zip to 9 for the extract advisories ([9240f60](https://github.com/cresset-tools/bougie/commit/9240f60f82de8b2ee230b00936bd0d5556d59be1))
* **bougie:** don't report replaced requires as re-resolved in bougie lock ([fd259af](https://github.com/cresset-tools/bougie/commit/fd259af3f6076a1a0a1f9a7851bc19ba8e99713b))
* **bougie:** don't report success for a start already in flight ([e270fb8](https://github.com/cresset-tools/bougie/commit/e270fb8689a289fb3335aeade19705bf4aafc129))
* **bougie:** name bougie and its commands in install warnings and blockers ([4c42233](https://github.com/cresset-tools/bougie/commit/4c42233b3d0e86a41b34655ee342a3205b447fc4))
* **bougie:** print a notice when a package download is retried ([401addb](https://github.com/cresset-tools/bougie/commit/401addb0f2dcccf8c4de8951aa688341881372f9))
* **bougie:** refuse two packages that replace the same package ([af8b9f7](https://github.com/cresset-tools/bougie/commit/af8b9f75705fc20486c817afb75726b8cd86622d))
* **bougie:** ride out bursts of connection resets during the metadata prefetch ([cd072dc](https://github.com/cresset-tools/bougie/commit/cd072dc2f723085f48808dca58ce1061d53c2b92))
* **bougie:** take composer-client's funding, extra.map and glob fixes ([ff88149](https://github.com/cresset-tools/bougie/commit/ff881497349f4c0afa08fde63b42ceaa72469f6d))
* **bougie:** treat ext-zend-opcache as the built-in opcache ([b4eb8c4](https://github.com/cresset-tools/bougie/commit/b4eb8c446dd88c83da8d0588f89fa7246631a67d))
* **bougie:** update locked dependencies ([5cf2920](https://github.com/cresset-tools/bougie/commit/5cf29205883c92c1c06bd91a2e1fd2fd37105374))

## [0.56.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.55.0...bougie-v0.56.0) (2026-11-09)


### Features

* **lock:** finish bougie.lock — --frozen, --all-targets, --upgrade, portable locks ([53345d8](https://github.com/cresset-tools/bougie/commit/53345d82b96e3aec2e17c0bd24efc4d23d99c8fd))


### Bug Fixes

* **bougie:** give managed PHP the system CA bundle on NixOS ([3243d80](https://github.com/cresset-tools/bougie/commit/3243d80a00fab849e270d5549517de4750e366bc))

## [0.55.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.54.1...bougie-v0.55.0) (2026-11-04)


### Features

* **bougie:** prefetch a second binary out of a native-binary archive ([a8935b5](https://github.com/cresset-tools/bougie/commit/a8935b5a29bd90a52ea8c2c5bb8b62c445960fce))
* **cli:** bougie repo add/remove, to declare a Composer repository ([0795d0d](https://github.com/cresset-tools/bougie/commit/0795d0dcfd704bf6b9a05857503fb15e482a094b))


### Bug Fixes

* **bougie:** accept the `repo` verb in the telemetry command vocab ([a5e2524](https://github.com/cresset-tools/bougie/commit/a5e25249224b7ee3ba5cb854ac200332f9075115))
* **bougie:** name the conflict when a package's conflict blocks resolution ([f2489db](https://github.com/cresset-tools/bougie/commit/f2489db33d5a45e6b2cca121212712f2b39e1277))
* **bougie:** remove packages that left the lock even after an autoloader dump ([689ff76](https://github.com/cresset-tools/bougie/commit/689ff76096cda44c4a7a34527710a96e79d96513))
* **bougie:** resolve against config.platform.php and record platform-overrides ([d624b6c](https://github.com/cresset-tools/bougie/commit/d624b6cd7566f419ca08f01b3bb5c7335d30bac3))
* **bougie:** use free-space disk watermarks for OpenSearch ([d1498e4](https://github.com/cresset-tools/bougie/commit/d1498e4d1259afe261a8338ae065106dc127e756))
* **share:** never serve a --slug share on a different URL ([#574](https://github.com/cresset-tools/bougie/issues/574)) ([0401962](https://github.com/cresset-tools/bougie/commit/0401962875682a83bbe30e871ab2c6739c04f650))
* **share:** stop dropping shares after an hour ([c21ce6d](https://github.com/cresset-tools/bougie/commit/c21ce6d52ce4f1300a802aa306204e8fa213d65a))

## [0.54.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.54.0...bougie-v0.54.1) (2026-11-01)


### Miscellaneous Chores

* **release:** cut 0.54.1 to ship binaries ([#571](https://github.com/cresset-tools/bougie/issues/571)) ([01f76ed](https://github.com/cresset-tools/bougie/commit/01f76ede7c123b5080e39b1bb8ea66188694fd64))

## [0.54.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.53.0...bougie-v0.54.0) (2026-11-01)


### Features

* **cli:** add `bougie version` to read and set the project version ([7fe7d08](https://github.com/cresset-tools/bougie/commit/7fe7d08681785b13828f647b5ebbcab4f0a6529c))
* **share:** accept tunnels on :443, routed by SNI ([1408e7b](https://github.com/cresset-tools/bougie/commit/1408e7bc761605a580ea81b64343e3a2c3a588da))
* **share:** make WordPress shares serve on the public URL ([db54813](https://github.com/cresset-tools/bougie/commit/db548134c4c411f5ccd52727f034d5165e68f290))
* **share:** reconnect automatically when the connection drops ([680360d](https://github.com/cresset-tools/bougie/commit/680360dcae614406180c90eaf3b9a60756fa164b))
* **share:** show incoming requests while sharing, like ngrok ([e2615dd](https://github.com/cresset-tools/bougie/commit/e2615dd2cbbeee121025d959c4b7ac211825fcf1))
* **skill:** add `bougie skill` -- the agent skill, in every agent's shape ([cd427d5](https://github.com/cresset-tools/bougie/commit/cd427d5773e0874214fb1ea1f4419d12037d9cf1))
* **sync:** add strict --locked CI gate ([64c1941](https://github.com/cresset-tools/bougie/commit/64c1941c94b1962dd6c5b4704fba81cbc83be153))
* **sync:** phase 10 — run against the canonical store, one copy per host ([40496de](https://github.com/cresset-tools/bougie/commit/40496de98e3b2242a87e0f4488e94730d24a4790))


### Bug Fixes

* **backend:** accept windows.php.net's build-revision suffix ([#566](https://github.com/cresset-tools/bougie/issues/566)) ([44dc012](https://github.com/cresset-tools/bougie/commit/44dc0127bc12ca5dac1f59fcf37a1267c7d6ed82))
* **cli:** drop the diagnose pointer from self-explanatory errors ([8697302](https://github.com/cresset-tools/bougie/commit/86973023415e7f36ad8a67f1d4ac7a43cb555201))
* **daemon:** give rabbitmq its own erlang node name, and evict stale ones ([3c67630](https://github.com/cresset-tools/bougie/commit/3c67630bf3d862ab7d4eeab9534a783099cf9587))
* **doctor:** point the services checks at `bougie service up` ([69e5fde](https://github.com/cresset-tools/bougie/commit/69e5fded6ebc3c0a2f2b3bebef51ad4f276250f0))
* **server:** pass REQUEST_URI through as the client sent it ([af3c25a](https://github.com/cresset-tools/bougie/commit/af3c25a742d39f0eb0b417a7c3fcc65b2e5018a7))
* **server:** run a script with trailing path info ([6f3f673](https://github.com/cresset-tools/bougie/commit/6f3f67378be6f2281f4d7cb446b707ed9556f558))
* **server:** show php-fpm's stdout when a pool fails to start ([c943d25](https://github.com/cresset-tools/bougie/commit/c943d255706b1e93275734da0672e50c248affd0))
* **share:** name an HTTP reply instead of a 1.2 GB frame length ([29e92d0](https://github.com/cresset-tools/bougie/commit/29e92d01d4234eec2cad09c244a9a54b4c492176))
* **sync:** stop erroring when a project pins no php version ([66ed1de](https://github.com/cresset-tools/bougie/commit/66ed1de96ab0105deb77740653a21b7c7c071cf5))

## [0.53.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.52.0...bougie-v0.53.0) (2026-07-24)


### Features

* **composer-resolver:** alias version-like vcs branches to x-dev ([#551](https://github.com/cresset-tools/bougie/issues/551)) ([21469b6](https://github.com/cresset-tools/bougie/commit/21469b6f44695c0b15d516685a8536f713b6eb08))
* **composer-resolver:** warn when a declared repository is unsupported ([#553](https://github.com/cresset-tools/bougie/issues/553)) ([807df5b](https://github.com/cresset-tools/bougie/commit/807df5b949818ece9e784d364f1feacf2b404e0e))
* **login:** default `bougie login` (no URL) to Bougie Cloud ([#550](https://github.com/cresset-tools/bougie/issues/550)) ([dda7621](https://github.com/cresset-tools/bougie/commit/dda76211929a3eb6828462691f6b247d58ab9abe))
* **login:** discover the registry endpoint via a DNS SRV record ([#549](https://github.com/cresset-tools/bougie/issues/549)) ([5349f5c](https://github.com/cresset-tools/bougie/commit/5349f5cf2e078c68f567dff1e6c8356265bbe86b))
* **php:** render `php install` output like uv's `python install` ([#552](https://github.com/cresset-tools/bougie/issues/552)) ([c953309](https://github.com/cresset-tools/bougie/commit/c953309e0d86897332ccbb1074f7345dd95534ed))
* **tunnel:** extract the wire protocol into a shared bougie-tunnel-protocol crate ([#545](https://github.com/cresset-tools/bougie/issues/545)) ([102c402](https://github.com/cresset-tools/bougie/commit/102c402d20b8a55bd97e27414d7dc41fcc608937))

## [0.52.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.51.0...bougie-v0.52.0) (2026-07-21)


### Features

* add `bougie doctor` — team-aware setup checkup ([#529](https://github.com/cresset-tools/bougie/issues/529)) ([3ecfb20](https://github.com/cresset-tools/bougie/commit/3ecfb20a678d3802ce54af8c877b158be5d81395))
* **ci:** add `bougie ci init` — generate parity CI from the project ([#541](https://github.com/cresset-tools/bougie/issues/541)) ([21462be](https://github.com/cresset-tools/bougie/commit/21462be35b88bad0caa1f8c54732a0e553ca46b9))
* **composer-resolver:** install packages from a git source ([#538](https://github.com/cresset-tools/bougie/issues/538)) ([fe3dc0d](https://github.com/cresset-tools/bougie/commit/fe3dc0d6868f64dbc8445971ea1ce5e632a8538b))
* **composer-resolver:** resolve versions from a git (vcs) repository ([#540](https://github.com/cresset-tools/bougie/issues/540)) ([c24272d](https://github.com/cresset-tools/bougie/commit/c24272d627f393beb57b7a604de0782967dcee93))
* **composer-resolver:** typed, actionable errors for git (vcs) failures ([#543](https://github.com/cresset-tools/bougie/issues/543)) ([fef1934](https://github.com/cresset-tools/bougie/commit/fef19340b61c7ba588739aee36fc598e057de558))
* **login:** add `bougie login --ci` — zero-secret CI login via OIDC JWT ([#539](https://github.com/cresset-tools/bougie/issues/539)) ([d906d0e](https://github.com/cresset-tools/bougie/commit/d906d0ee4efedc936bb3f8131fb839664b133aca))
* **make:** fold team-shared recipe tasks from the manifest ([#536](https://github.com/cresset-tools/bougie/issues/536)) ([6c19493](https://github.com/cresset-tools/bougie/commit/6c194934028f4208460284fd50bfa2ce855b4dc9))
* **services:** relax dev MariaDB/MySQL durability by default ([#531](https://github.com/cresset-tools/bougie/issues/531)) ([ccee3bf](https://github.com/cresset-tools/bougie/commit/ccee3bf46cc656dcf9b49095a47b1d3a0d805aa3)), closes [#482](https://github.com/cresset-tools/bougie/issues/482)
* **share:** make Magento base_url request-relative via an injected module ([#542](https://github.com/cresset-tools/bougie/issues/542)) ([bce87b1](https://github.com/cresset-tools/bougie/commit/bce87b18d705468bfef4f0828c31813aaecc1ca3))


### Bug Fixes

* **server:** arm filesystem watches for projects registered while running ([#534](https://github.com/cresset-tools/bougie/issues/534)) ([6bd6ec4](https://github.com/cresset-tools/bougie/commit/6bd6ec48b843c8914fd92f567765f6c01a1f7f17))
* **sync:** stop seeding a global composer shim on PATH ([#544](https://github.com/cresset-tools/bougie/issues/544)) ([f605cc5](https://github.com/cresset-tools/bougie/commit/f605cc5561ec8ec4f60e0b2382fea4cdd4092137))

## [0.51.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.50.0...bougie-v0.51.0) (2026-07-18)


### Features

* **composer-resolver:** install native tar dists ([#523](https://github.com/cresset-tools/bougie/issues/523)) ([f5dfc7c](https://github.com/cresset-tools/bougie/commit/f5dfc7cd13673e810125e3bd57f74d2629471595)), closes [#420](https://github.com/cresset-tools/bougie/issues/420)
* **db:** snapshot-awareness guards — `db status` staleness + reseed confirm ([#526](https://github.com/cresset-tools/bougie/issues/526)) ([3858d37](https://github.com/cresset-tools/bougie/commit/3858d37543fc17f5994ad3c8149e0e80ff08030c))
* **server:** set opcache.revalidate_freq=0 in the dev pool ([#524](https://github.com/cresset-tools/bougie/issues/524)) ([73467fa](https://github.com/cresset-tools/bougie/commit/73467fac94fec1b1e092a4798f689dc48df7f487))
* **services:** grant mariadb tenants a scratch-database namespace ([#530](https://github.com/cresset-tools/bougie/issues/530)) ([2b7abc6](https://github.com/cresset-tools/bougie/commit/2b7abc6e9e3b13ed213273ec8e1b6b905e374694)), closes [#480](https://github.com/cresset-tools/bougie/issues/480)
* **share:** add bougie-tunnel outbound relay client ([#519](https://github.com/cresset-tools/bougie/issues/519)) ([884cf7a](https://github.com/cresset-tools/bougie/commit/884cf7a96a4392a15114bd8c06a77aa9a843ed7f))
* **share:** add the `bougie share` command ([#525](https://github.com/cresset-tools/bougie/issues/525)) ([3911ff5](https://github.com/cresset-tools/bougie/commit/3911ff5b165c657620d60355d62a22eb44c103bd))


### Bug Fixes

* **composer:** dump-autoloader inherits the installed tree's dev mode ([#528](https://github.com/cresset-tools/bougie/issues/528)) ([7329b4e](https://github.com/cresset-tools/bougie/commit/7329b4e0783dfb46f9b715ff608cc999db9fff83)), closes [#499](https://github.com/cresset-tools/bougie/issues/499)
* **patches:** defer patches sourced from a vendor package ([#527](https://github.com/cresset-tools/bougie/issues/527)) ([48fdce7](https://github.com/cresset-tools/bougie/commit/48fdce77a881bc03e6171027e9727892eeccc0e0)), closes [#421](https://github.com/cresset-tools/bougie/issues/421)

## [0.50.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.49.0...bougie-v0.50.0) (2026-07-18)


### Features

* **db:** add `--profile` to db pull/refresh — pick a data-profile snapshot ([#517](https://github.com/cresset-tools/bougie/issues/517)) ([afab667](https://github.com/cresset-tools/bougie/commit/afab667334b647f9b820eba8a7c12b2e513dec0a))
* **db:** add `bougie db get --source <name>` from the team manifest ([#509](https://github.com/cresset-tools/bougie/issues/509)) ([dd5d19e](https://github.com/cresset-tools/bougie/commit/dd5d19eb24b47b2446a7bf7c0e48bf4a52ea0fcc))
* **db:** add `bougie db get` — on-demand prod row-graph into the local DB ([#508](https://github.com/cresset-tools/bougie/issues/508)) ([3dc4c72](https://github.com/cresset-tools/bougie/commit/3dc4c72847a75c1ba3547537c7de693a05564de6))
* **recipe:** seed the DB from the team snapshot instead of setup:install ([#506](https://github.com/cresset-tools/bougie/issues/506)) ([54cf613](https://github.com/cresset-tools/bougie/commit/54cf6138975f639c84375e242ca368f7305b2485))
* **telemetry:** record a successful self-update as an `update` event ([#513](https://github.com/cresset-tools/bougie/issues/513)) ([a420843](https://github.com/cresset-tools/bougie/commit/a420843e1a66f8e9a03b5cb70628fc1795cdb31b))
* **tool:** let `bgx`/`tool run` select which bin to run ([#514](https://github.com/cresset-tools/bougie/issues/514)) ([0dc61e4](https://github.com/cresset-tools/bougie/commit/0dc61e4576b0e0b4b6cf0bb5528fed1b3c394fd8))


### Bug Fixes

* **daemon:** inherit bougied's PATH for rabbitmqctl probes on non-FHS hosts ([#511](https://github.com/cresset-tools/bougie/issues/511)) ([f5691fa](https://github.com/cresset-tools/bougie/commit/f5691fae4d9134abddee2b9a9c13dae719f70cf9))
* **patches:** accept cweagans array-of-strings patch format ([#520](https://github.com/cresset-tools/bougie/issues/520)) ([8dfcc0a](https://github.com/cresset-tools/bougie/commit/8dfcc0a6816bc1f6619ae53bed3595bc25a2bb15)), closes [#422](https://github.com/cresset-tools/bougie/issues/422)

## [0.49.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.48.0...bougie-v0.49.0) (2026-07-11)


### Features

* **db:** add `bougie db pull` to fetch prod-shaped snapshots from the registry ([#500](https://github.com/cresset-tools/bougie/issues/500)) ([8a1d969](https://github.com/cresset-tools/bougie/commit/8a1d9697a81acd716afb4745b019e49bc1881b4c))
* **db:** default `bougie db pull` target from the team manifest snapshot ([#502](https://github.com/cresset-tools/bougie/issues/502)) ([4c2b11c](https://github.com/cresset-tools/bougie/commit/4c2b11cdfa80af5911088dbc7c1bb8bcf215b7ab))
* **db:** make `bougie db seed` one-shot + add `bougie db refresh` ([#504](https://github.com/cresset-tools/bougie/issues/504)) ([37a3569](https://github.com/cresset-tools/bougie/commit/37a3569432224b954f22a0312135c318578037b4))
* **services:** multi-instance services + real multi-version mysql (integrate onto main) ([#492](https://github.com/cresset-tools/bougie/issues/492)) ([33948ec](https://github.com/cresset-tools/bougie/commit/33948ec02799ff6d907c9e6f5aa78eac0399b745))
* **service:** surface all catalog versions in `service catalog` ([#498](https://github.com/cresset-tools/bougie/issues/498)) ([fc24f27](https://github.com/cresset-tools/bougie/commit/fc24f2725f388b7b3df33f3db9802459d8136182))
* **sync:** source the repo overlay from the git-remote-keyed team manifest ([#495](https://github.com/cresset-tools/bougie/issues/495)) ([80bc69d](https://github.com/cresset-tools/bougie/commit/80bc69d499e0736f09e26727be71610cfb0635f9))
* **telemetry:** record clap parse failures as the usage outcome ([#494](https://github.com/cresset-tools/bougie/issues/494)) ([52e25e5](https://github.com/cresset-tools/bougie/commit/52e25e56780a0ba7cdbc942ce2d32b087cedf099))


### Bug Fixes

* **services:** stop restore from spawning the server twice on upgrade ([#503](https://github.com/cresset-tools/bougie/issues/503)) ([15f6683](https://github.com/cresset-tools/bougie/commit/15f6683d37c42ebdc24ccc8c361f3f35288f5a29))

## [0.48.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.47.0...bougie-v0.48.0) (2026-07-10)


### Features

* **composer:** install composer-plugin package files (hooks stay skipped) ([#491](https://github.com/cresset-tools/bougie/issues/491)) ([6b0f6b9](https://github.com/cresset-tools/bougie/commit/6b0f6b9f6b26ce681f1b0da7ffd40bea464895dc))
* **diagnose:** failure ring with repeat-collapsing replaces the single slot ([#490](https://github.com/cresset-tools/bougie/issues/490)) ([a42e49f](https://github.com/cresset-tools/bougie/commit/a42e49fca509a4ec03f858237d9c2fdfb507e962))


### Bug Fixes

* **composer:** accept the PHP empty-array form in PSR namespace maps ([#489](https://github.com/cresset-tools/bougie/issues/489)) ([59d9269](https://github.com/cresset-tools/bougie/commit/59d926972e75afcae6adcbef65cbf38abaf24004))

## [0.47.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.46.1...bougie-v0.47.0) (2026-07-09)


### Features

* **errors:** categorize command failures — chain-walk + typed no-project/config/service ([#485](https://github.com/cresset-tools/bougie/issues/485)) ([0f79c15](https://github.com/cresset-tools/bougie/commit/0f79c151))

## [0.46.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.46.0...bougie-v0.46.1) (2026-07-07)


### Bug Fixes

* **composer:** validate finds require-dev deps hoisted into prod lock section ([#474](https://github.com/cresset-tools/bougie/issues/474)) ([6983608](https://github.com/cresset-tools/bougie/commit/69836082da3ffad938305dcc68355947c5f63bfe))

## [0.46.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.45.0...bougie-v0.46.0) (2026-07-07)


### Features

* **diagnose:** service-aware reports reviewed in $EDITOR, markdown wire v2 ([#472](https://github.com/cresset-tools/bougie/issues/472)) ([68323cc](https://github.com/cresset-tools/bougie/commit/68323ccd1af802fd350610e4099d2a8839e3c5d2))

## [0.45.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.44.0...bougie-v0.45.0) (2026-07-06)


### Features

* **run:** lift CLI memory_limit to -1 for project PHP runs ([#471](https://github.com/cresset-tools/bougie/issues/471)) ([c813ab0](https://github.com/cresset-tools/bougie/commit/c813ab0ccc34156327ae612d2fb2bfeb6abf9acc))


### Bug Fixes

* **composer-resolver:** apply patches before the magento2-base deploy ([#468](https://github.com/cresset-tools/bougie/issues/468)) ([7f3bdec](https://github.com/cresset-tools/bougie/commit/7f3bdecdc3300a4e89da6909b0ee1f5633b57fe2))
* **patches:** declared patch files are skipped by the patches/ scan ([#470](https://github.com/cresset-tools/bougie/issues/470)) ([5e91f4f](https://github.com/cresset-tools/bougie/commit/5e91f4f2cd2b5efdca79a057a765477eb8dcc383))

## [0.44.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.43.2...bougie-v0.44.0) (2026-07-06)


### Features

* **server:** warn when DNS blocks *.bougie.run loopback answers ([#464](https://github.com/cresset-tools/bougie/issues/464)) ([5de12e2](https://github.com/cresset-tools/bougie/commit/5de12e2408d3180be13cc4ca39f13fc336728c71))
* **service:** credentials subcommand for tenant connection info ([#462](https://github.com/cresset-tools/bougie/issues/462)) ([b3aca75](https://github.com/cresset-tools/bougie/commit/b3aca7518764c9d3bcb4351a28b87c3104f6eb1a))
* **tool:** prefetch + Sigstore-verify native binaries via composer extra ([#467](https://github.com/cresset-tools/bougie/issues/467)) ([5a04bfb](https://github.com/cresset-tools/bougie/commit/5a04bfb4f9a01f64fa29b422636fda5fbc2e45a2))


### Bug Fixes

* **server:** self-escalate hosts apply instead of hinting sudo bougie ([#466](https://github.com/cresset-tools/bougie/issues/466)) ([b6ef2ac](https://github.com/cresset-tools/bougie/commit/b6ef2acf1bba96acdbd10de5870193946afb5999))
* **tool:** forward leading tool args past clap in tool-exec ([#465](https://github.com/cresset-tools/bougie/issues/465)) ([a92fca7](https://github.com/cresset-tools/bougie/commit/a92fca7fd27485564b1019015e5fcadd4c5a28be))

## [0.43.2](https://github.com/cresset-tools/bougie/compare/bougie-v0.43.1...bougie-v0.43.2) (2026-07-05)


### Bug Fixes

* **starter:** make `--starter laravel` work end-to-end ([#460](https://github.com/cresset-tools/bougie/issues/460)) ([e1442e7](https://github.com/cresset-tools/bougie/commit/e1442e7847482b7a4b002dee60ce64ec30c016b6))

## [0.43.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.43.0...bougie-v0.43.1) (2026-07-05)


### Bug Fixes

* **daemon:** namespace service cgroups by home so concurrent daemons don't reap each other's services ([#457](https://github.com/cresset-tools/bougie/issues/457)) ([a3d18c3](https://github.com/cresset-tools/bougie/commit/a3d18c3df9ce9e8e1be0b2024bdc297caa7a1de3)), closes [#456](https://github.com/cresset-tools/bougie/issues/456)
* **recipe:** skip rabbitmq + amqp wiring when the Amqp module is absent ([#459](https://github.com/cresset-tools/bougie/issues/459)) ([dc6ac52](https://github.com/cresset-tools/bougie/commit/dc6ac5227e2f529c194aa3b18cd413fe44d03e57))
* **services:** capture bougied stderr to state/bougied.log ([#455](https://github.com/cresset-tools/bougie/issues/455)) ([2bef601](https://github.com/cresset-tools/bougie/commit/2bef60130672ffe2b94e153b04c45d9c700d2f91))

## [0.43.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.42.0...bougie-v0.43.0) (2026-07-04)


### Features

* **cli:** rename 'bougie services' to 'bougie service' ([#453](https://github.com/cresset-tools/bougie/issues/453)) ([0d7e5d6](https://github.com/cresset-tools/bougie/commit/0d7e5d62928c51a0022f6f7d4e2474b1e199da3b))

## [0.42.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.41.0...bougie-v0.42.0) (2026-07-04)


### Features

* **script:** uv-style single-file PHP scripts with inline dependencies ([#429](https://github.com/cresset-tools/bougie/issues/429)) ([b8ea30a](https://github.com/cresset-tools/bougie/commit/b8ea30a289f897d50812279e988ac4fb9e94b71b))
* **tool:** project-aware bgx runs, derived extensions, CLI memory-limit lift ([#446](https://github.com/cresset-tools/bougie/issues/446)) ([a8fd293](https://github.com/cresset-tools/bougie/commit/a8fd2935c92f100aa230c5949f6c895fea0da90f))

## [0.41.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.40.0...bougie-v0.41.0) (2026-07-04)


### Features

* **telemetry:** close the plan's schema gaps; retire TELEMETRY_PLAN.md ([#449](https://github.com/cresset-tools/bougie/issues/449)) ([bb0ead3](https://github.com/cresset-tools/bougie/commit/bb0ead38841df03d94d0919ed8ed07242fe508ad))
* **telemetry:** docker images default BOUGIE_TELEMETRY=off (overridable) + Windows flush smoke ([#450](https://github.com/cresset-tools/bougie/issues/450)) ([6e2665b](https://github.com/cresset-tools/bougie/commit/6e2665bcb1a51c66e869ed6e9f98e7fb0cc50d4b))
* **telemetry:** opt-in anonymous telemetry, crash reports, and bougie diagnose ([#447](https://github.com/cresset-tools/bougie/issues/447)) ([8d094f1](https://github.com/cresset-tools/bougie/commit/8d094f19d4a23d2479708099df0081a4ccb84d00))
* **telemetry:** wire the perf fields — download_bytes, cache_hit_pct, autoload_ms ([#451](https://github.com/cresset-tools/bougie/issues/451)) ([acf2d23](https://github.com/cresset-tools/bougie/commit/acf2d23d0d1b59c9bb6ae5e4e22e21a37ddbe7be))

## [0.40.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.39.0...bougie-v0.40.0) (2026-07-03)


### Features

* **services:** protocol-aware health checks, at startup and continuously ([#415](https://github.com/cresset-tools/bougie/issues/415)) ([23e26fd](https://github.com/cresset-tools/bougie/commit/23e26fd8858a99af1de1ab080e48661a6fa43074))

## [0.39.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.38.1...bougie-v0.39.0) (2026-07-03)


### Features

* **services:** tenant-wired client tools (mysqldump, redis-cli, rabbitmqctl, …) ([#444](https://github.com/cresset-tools/bougie/issues/444)) ([9a7f260](https://github.com/cresset-tools/bougie/commit/9a7f260813a61d0504e5cc340e75847e05df0554))


### Bug Fixes

* **server:** tolerate slow opcache.preload at pool spawn ([#437](https://github.com/cresset-tools/bougie/issues/437)) ([61cc936](https://github.com/cresset-tools/bougie/commit/61cc936fd825a722cc0a528c8be26b4a8475010d))

## [0.38.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.38.0...bougie-v0.38.1) (2026-07-02)


### Bug Fixes

* four tier-1 correctness/safety bugs (extraction, autoloader, cache key, license) ([#432](https://github.com/cresset-tools/bougie/issues/432)) ([9a7c619](https://github.com/cresset-tools/bougie/commit/9a7c619209b1a200f3738e4d9c75c0ab15a8fffa))
* **server:** surface php-fpm startup errors and stop orphaning workers ([#438](https://github.com/cresset-tools/bougie/issues/438)) ([6bd9701](https://github.com/cresset-tools/bougie/commit/6bd9701a991cd3dea301bf97faeaf87c8a43c8ba))
* tier-2 service-supervision correctness (grace window, restart, rotation, sandbox, flock) ([#436](https://github.com/cresset-tools/bougie/issues/436)) ([d1b2abe](https://github.com/cresset-tools/bougie/commit/d1b2abecb43f33cc48ffda01530b69f2c77d4bff))

## [0.38.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.37.0...bougie-v0.38.0) (2026-07-02)


### Features

* **composer:** support repository dist mirrors (Private Packagist) ([#439](https://github.com/cresset-tools/bougie/issues/439)) ([7b0f2ff](https://github.com/cresset-tools/bougie/commit/7b0f2ff4c18562152dbb3144ae6f4e376d8394e3))

## [0.37.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.36.0...bougie-v0.37.0) (2026-07-02)


### Features

* **patches:** apply multi-package top-level patches at the project root ([#430](https://github.com/cresset-tools/bougie/issues/430)) ([33e1124](https://github.com/cresset-tools/bougie/commit/33e1124135afd172f83db4a093ac607d3e899a0c))
* **php-discovery:** only use system PHP for one-off runs by default ([#433](https://github.com/cresset-tools/bougie/issues/433)) ([a934e49](https://github.com/cresset-tools/bougie/commit/a934e49c893cc2281fac7df0ab2c2123df1adfcd))


### Bug Fixes

* **release:** auto-retry crates-publish past crates.io index lag ([#435](https://github.com/cresset-tools/bougie/issues/435)) ([be788bc](https://github.com/cresset-tools/bougie/commit/be788bc5059e146f639e96ca387cb25b535aed02)), closes [#424](https://github.com/cresset-tools/bougie/issues/424)

## [0.36.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.35.1...bougie-v0.36.0) (2026-06-28)


### Features

* **composer-resolver:** honor --ignore-platform-req(s) at resolve time ([#427](https://github.com/cresset-tools/bougie/issues/427)) ([c304b13](https://github.com/cresset-tools/bougie/commit/c304b13746abd69ea7796266f369f14617d02f2d))

## [0.35.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.35.0...bougie-v0.35.1) (2026-06-28)


### Bug Fixes

* **composer-resolver:** stop reporting satisfied `php` as missing from repos ([#425](https://github.com/cresset-tools/bougie/issues/425)) ([3efac2c](https://github.com/cresset-tools/bougie/commit/3efac2ce46869a0c27f3d2d586531af628661277))

## [0.35.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.34.0...bougie-v0.35.0) (2026-06-28)


### Features

* **patches:** add `patches create` to capture vendor edits as clean patches ([#417](https://github.com/cresset-tools/bougie/issues/417)) ([d087da6](https://github.com/cresset-tools/bougie/commit/d087da611ee725096d1998a98907837aeb57b6a5))


### Bug Fixes

* **sync:** sync the discovered project root, not the cwd ([#418](https://github.com/cresset-tools/bougie/issues/418)) ([faab201](https://github.com/cresset-tools/bougie/commit/faab201286b23df6e812c8630a7fbf9ecc6770af))

## [0.34.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.33.0...bougie-v0.34.0) (2026-06-23)


### Features

* **services:** show service binding in `services status` text output ([#412](https://github.com/cresset-tools/bougie/issues/412)) ([d68ddec](https://github.com/cresset-tools/bougie/commit/d68ddecc6ded532733d0ba3d75ca5810dbe293c1))
* **services:** warn on `up` when a service's TCP port is already in use ([#413](https://github.com/cresset-tools/bougie/issues/413)) ([1c520f6](https://github.com/cresset-tools/bougie/commit/1c520f6161aba99f4afdff792ef67a27fa7c7ebc))

## [0.33.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.32.2...bougie-v0.33.0) (2026-06-21)


### Features

* **recipe:** add localdev task to disable 2FA and set indexers realtime ([#409](https://github.com/cresset-tools/bougie/issues/409)) ([796e187](https://github.com/cresset-tools/bougie/commit/796e18765123ee04f6c5cf2f73768313ae7b28dd))
* **services:** integrate mailpit SMTP test server ([#408](https://github.com/cresset-tools/bougie/issues/408)) ([54f5682](https://github.com/cresset-tools/bougie/commit/54f5682bdb68a52d2c03f2ec0864647d164d2be6))
* **services:** warn on `up` when env.php DB user != provisioned tenant ([#411](https://github.com/cresset-tools/bougie/issues/411)) ([85f3c6c](https://github.com/cresset-tools/bougie/commit/85f3c6c7f28102d0e0c7e8e3a1f017eb4196f441))


### Bug Fixes

* **services:** persist tenant name so it can't drift across down/purge ([#407](https://github.com/cresset-tools/bougie/issues/407)) ([046521c](https://github.com/cresset-tools/bougie/commit/046521c2e6e276f42a5246ff1b916eb04b1f5667))

## [0.32.2](https://github.com/cresset-tools/bougie/compare/bougie-v0.32.1...bougie-v0.32.2) (2026-06-20)


### Bug Fixes

* **composer-resolver:** accept `{"packagist": false}` BC alias to disable Packagist ([#402](https://github.com/cresset-tools/bougie/issues/402)) ([5940298](https://github.com/cresset-tools/bougie/commit/5940298c5eacba3568a141a6371cef572f365882))
* **composer-resolver:** key repo auth by origin incl. port ([#404](https://github.com/cresset-tools/bougie/issues/404)) ([01e8e9b](https://github.com/cresset-tools/bougie/commit/01e8e9b46710cd248131ccc12dc0c508b98634cf))
* **daemon:** run service health probe off the Supervisor mutex ([#405](https://github.com/cresset-tools/bougie/issues/405)) ([9db5d61](https://github.com/cresset-tools/bougie/commit/9db5d614d5e816c587fb4f26eb7076ced696c730)), closes [#219](https://github.com/cresset-tools/bougie/issues/219)

## [0.32.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.32.0...bougie-v0.32.1) (2026-06-19)


### Bug Fixes

* **tree:** dedupe shared subtrees so `bougie tree` can't hang ([#399](https://github.com/cresset-tools/bougie/issues/399)) ([d2a2bff](https://github.com/cresset-tools/bougie/commit/d2a2bff2091e52bfc1437eefe3f10241d628fb7e))

## [0.32.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.31.1...bougie-v0.32.0) (2026-06-19)


### Features

* **cli:** luxury-themed help headline ([#396](https://github.com/cresset-tools/bougie/issues/396)) ([13af36c](https://github.com/cresset-tools/bougie/commit/13af36cc6f4502f7dfab0e8c5e29f7f9c6124b7e))

## [0.31.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.31.0...bougie-v0.31.1) (2026-06-18)


### Bug Fixes

* **php:** auto-sync on `php pin` and reconcile conf.d for system PHP ([#391](https://github.com/cresset-tools/bougie/issues/391)) ([ef2681b](https://github.com/cresset-tools/bougie/commit/ef2681b12dd8e949915181b1ec9a2ee37835302d))

## [0.31.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.30.0...bougie-v0.31.0) (2026-06-18)


### Features

* **starter:** prompt for private-repo auth secrets (e.g. Hyvä license key) ([#388](https://github.com/cresset-tools/bougie/issues/388)) ([bcb17d4](https://github.com/cresset-tools/bougie/commit/bcb17d48e1e482bf005d8a88f1481937aebde212))

## [0.30.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.29.0...bougie-v0.30.0) (2026-06-17)


### Features

* **composer-resolver:** support Composer `type: path` repositories ([#382](https://github.com/cresset-tools/bougie/issues/382)) ([c4fbb7f](https://github.com/cresset-tools/bougie/commit/c4fbb7fa63c19b4e4cdd19140ab55deaa0a2fbae))
* **init:** scaffold `--starter laravel` via the laravel installer ([#383](https://github.com/cresset-tools/bougie/issues/383)) ([7fa7c08](https://github.com/cresset-tools/bougie/commit/7fa7c083ac92f867e16879547351ee46eab027df))
* **patches:** native cweagans/composer-patches reimplementation ([#384](https://github.com/cresset-tools/bougie/issues/384)) ([85a3ec9](https://github.com/cresset-tools/bougie/commit/85a3ec995c7360bfc9d6116bab0ba56e94ecce88))
* **starter:** prompt for per-user placeholder tokens ([#385](https://github.com/cresset-tools/bougie/issues/385)) ([e236910](https://github.com/cresset-tools/bougie/commit/e23691063e54620a0cbb01014f2c6108906e6591))
* top-level `bougie projects` + uv-style `--resolution` ([#381](https://github.com/cresset-tools/bougie/issues/381)) ([09b0d5c](https://github.com/cresset-tools/bougie/commit/09b0d5cb08d0b7da37f2510584cf1e1cb964382b))


### Bug Fixes

* **init:** pass ResolutionStrategy to resolve_and_write_lock ([#387](https://github.com/cresset-tools/bougie/issues/387)) ([1d60930](https://github.com/cresset-tools/bougie/commit/1d60930d7f990bbc279f08295085e930e5729802))

## [0.29.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.28.0...bougie-v0.29.0) (2026-06-13)


### ⚠ BREAKING CHANGES

* **cli:** `bougie make` with no task argument now lists the available recipe tasks instead of running the `start` task. Use `bougie start` (or `bougie make start`) to bring the project up.

### Features

* **cli:** reorganize the CLI around start/stop, group --help ([#378](https://github.com/cresset-tools/bougie/issues/378)) ([a0c629b](https://github.com/cresset-tools/bougie/commit/a0c629bae9e68a801a5e8a57f607d6108374e40b))
* **tool:** forward bgx/tool-run args after the package without `--` ([#376](https://github.com/cresset-tools/bougie/issues/376)) ([41a99b4](https://github.com/cresset-tools/bougie/commit/41a99b46af45e5a2768e5e4d521ec99e20cf2331))


### Bug Fixes

* **autoloader:** emit root package autoload-dev when dev deps are included ([#380](https://github.com/cresset-tools/bougie/issues/380)) ([07eb2a1](https://github.com/cresset-tools/bougie/commit/07eb2a1db9cb3436f1455a482f75860cc6f460db))
* **sync:** re-resolve stale extensions after the active interpreter changes ([#379](https://github.com/cresset-tools/bougie/issues/379)) ([4b24785](https://github.com/cresset-tools/bougie/commit/4b24785311d2517e7a673e79d7e0ed6ac529838b))

## [0.28.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.27.0...bougie-v0.28.0) (2026-06-13)


### Features

* **node:** Node.js toolchain via nodejs.org + run PATH overlay ([#371](https://github.com/cresset-tools/bougie/issues/371)) ([72b0e4d](https://github.com/cresset-tools/bougie/commit/72b0e4d846568c208f32f47b1962e7a5e4638e4e))
* **paths:** move project toolchain into vendor/bougie; durable state under $BOUGIE_HOME ([#372](https://github.com/cresset-tools/bougie/issues/372)) ([2c92332](https://github.com/cresset-tools/bougie/commit/2c923323be730b8d9d7217e158917570dea04234))


### Bug Fixes

* **dist:** make installers prefer the origin mirror (hosting=[simple,github]) ([#374](https://github.com/cresset-tools/bougie/issues/374)) ([e627774](https://github.com/cresset-tools/bougie/commit/e6277743e7dd82b7996d975f74d5a30b5ee8a2a3))
* **format:** pin wick 0.2.3 ([#375](https://github.com/cresset-tools/bougie/issues/375)) ([55c73dc](https://github.com/cresset-tools/bougie/commit/55c73dc4a7306f3d03a226c28f6479fe94478a08))

## [0.27.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.26.0...bougie-v0.27.0) (2026-06-13)


### Features

* **format:** add `bougie format`, the `uv format` model for PHP ([#368](https://github.com/cresset-tools/bougie/issues/368)) ([2b0e567](https://github.com/cresset-tools/bougie/commit/2b0e567c4da6c6e20f4b07308bc902d2b3a1eca3))
* **run:** add `--php` to select the interpreter for one run ([#366](https://github.com/cresset-tools/bougie/issues/366)) ([bf47d59](https://github.com/cresset-tools/bougie/commit/bf47d59b47388efc1c35baedbfce545c0965f0d8))


### Bug Fixes

* **format:** pin wick 0.2.1 (0.2.0 shipped no binaries) ([#370](https://github.com/cresset-tools/bougie/issues/370)) ([f8808c5](https://github.com/cresset-tools/bougie/commit/f8808c525a1b31b0ebe2ee316d7339729b9bafea))

## [0.26.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.25.2...bougie-v0.26.0) (2026-06-13)


### Features

* **cli:** promote `services projects` to top-level `bougie projects` ([#365](https://github.com/cresset-tools/bougie/issues/365)) ([da52e1d](https://github.com/cresset-tools/bougie/commit/da52e1df7d61b178a67e53413e94024db6fa6af9))
* **server:** run the dev server against a system PHP ([#363](https://github.com/cresset-tools/bougie/issues/363)) ([9890626](https://github.com/cresset-tools/bougie/commit/98906264bdfccd27f59753ea935aa56d408e8dac))

## [0.25.2](https://github.com/cresset-tools/bougie/compare/bougie-v0.25.1...bougie-v0.25.2) (2026-06-12)


### Bug Fixes

* **daemon:** allow /tmp + /var/tmp RW so macOS bash heredocs work in sandbox ([#361](https://github.com/cresset-tools/bougie/issues/361)) ([fc8f421](https://github.com/cresset-tools/bougie/commit/fc8f421cd08377d46499e92bbb6f554daa5ce1e6))

## [0.25.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.25.0...bougie-v0.25.1) (2026-06-12)


### Bug Fixes

* **daemon:** set TMPDIR for opensearch so bash heredocs work under macOS sandbox ([#358](https://github.com/cresset-tools/bougie/issues/358)) ([40664e5](https://github.com/cresset-tools/bougie/commit/40664e54881d9048c6bcd1579b38d47f7e38fd75))
* **dist:** build linux-gnu at glibc 2.17 via custom in-container job ([#357](https://github.com/cresset-tools/bougie/issues/357)) ([6188e00](https://github.com/cresset-tools/bougie/commit/6188e00c4f540510d96d5b459600b63d2abbe63b))
* **self-update:** fall back to newest release with assets for the target ([#356](https://github.com/cresset-tools/bougie/issues/356)) ([47a1df2](https://github.com/cresset-tools/bougie/commit/47a1df2fc07da138605d8c7d40a987b25c40efec))

## [0.25.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.24.0...bougie-v0.25.0) (2026-06-12)


### ⚠ BREAKING CHANGES

* **composer:** bougie no longer bundles or runs the Composer phar. The `composer` argv[0] shim now dispatches to bougie's native subcommands, so `composer install` (recipes, PATH) runs the native installer. Unrecognized subcommands (create-project, archive, bump, …) error with a pointer to `bougie tool install composer/composer` — the deliberate escape hatch. Removed: bougie-composer fetch/request/resolve modules + install_composer; paths.composer_phar; the resolved-composer state file; the `[composer] version` config field; sync's phar fetch and SyncResult.composer_{version,path}.

### Features

* **cli:** add `bougie lock` — minimal lockfile refresh ([#351](https://github.com/cresset-tools/bougie/issues/351)) ([ca6056a](https://github.com/cresset-tools/bougie/commit/ca6056a18884b4e6b87e17b71b00dfb76c26f16f))
* **cli:** native uv-style verbs — add, remove, tree, outdated ([#350](https://github.com/cresset-tools/bougie/issues/350)) ([b74126f](https://github.com/cresset-tools/bougie/commit/b74126fb27b960ef8b92b57d54a7ae87501f9c4c))
* **composer:** native uv-pip Composer surface; drop the phar ([#348](https://github.com/cresset-tools/bougie/issues/348)) ([0d491f6](https://github.com/cresset-tools/bougie/commit/0d491f60853c3b0b1d32ec95afe51ecc4d6214c9))
* **dist:** build linux-gnu against glibc 2.17 in manylinux2014 ([#355](https://github.com/cresset-tools/bougie/issues/355)) ([4ce19eb](https://github.com/cresset-tools/bougie/commit/4ce19eb809a60c8e1c2c5bb6484d02b841fad933))
* **php:** system PHP support (uv's system-Python model) ([#354](https://github.com/cresset-tools/bougie/issues/354)) ([32eef2e](https://github.com/cresset-tools/bougie/commit/32eef2e612b3e6a3c8ee3c62d2ec17e626fa9b8e))


### Bug Fixes

* **composer:** `update` installs vendor/ + `upgrade`/`u` aliases ([#352](https://github.com/cresset-tools/bougie/issues/352)) ([a4ac00e](https://github.com/cresset-tools/bougie/commit/a4ac00e43f8cf4d1e62caa3f9002431d16d23351))

## [0.24.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.23.1...bougie-v0.24.0) (2026-06-10)


### Features

* **sync:** uv-style concise summary + skip redundant autoloader dump ([#347](https://github.com/cresset-tools/bougie/issues/347)) ([a845daa](https://github.com/cresset-tools/bougie/commit/a845daaf211dc194a13d65447c771e94df5e865a))


### Performance Improvements

* **installer:** fetch the index root once per sync, not per extension ([#345](https://github.com/cresset-tools/bougie/issues/345)) ([68c6b7b](https://github.com/cresset-tools/bougie/commit/68c6b7bf8df2fcedc72df4ec8ccc017a9de84e71))

## [0.23.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.23.0...bougie-v0.23.1) (2026-06-08)


### Bug Fixes

* **server:** respawn dead FPM pools instead of dispatching to a vanished socket ([#340](https://github.com/cresset-tools/bougie/issues/340)) ([24878fb](https://github.com/cresset-tools/bougie/commit/24878fb4e4cf895a8f3914cad6cb0bc3ffe75ece))

## [0.23.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.22.0...bougie-v0.23.0) (2026-06-07)


### Features

* **autoloader:** emit platform_check.php (Composer config.platform-check) ([#337](https://github.com/cresset-tools/bougie/issues/337)) ([d9bbb12](https://github.com/cresset-tools/bougie/commit/d9bbb1269b530efb4a5d10a5b04b876c6a0812c8))


### Bug Fixes

* **daemon:** setsid bougied so a terminal Ctrl-C can't kill it ([#339](https://github.com/cresset-tools/bougie/issues/339)) ([6021991](https://github.com/cresset-tools/bougie/commit/6021991736fa4818eddf8c741f8e0d25cccf75ea))

## [0.22.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.21.0...bougie-v0.22.0) (2026-06-07)


### Features

* **services:** stream stopping/starting progress on restart ([#335](https://github.com/cresset-tools/bougie/issues/335)) ([9bebd13](https://github.com/cresset-tools/bougie/commit/9bebd136a6e797da374e403b687749d807c281cd))
* **services:** write PhpStorm data source on `bougie up` ([#336](https://github.com/cresset-tools/bougie/issues/336)) ([126fec6](https://github.com/cresset-tools/bougie/commit/126fec67856d0e8e4ad39733e2d58d7e14a83642))


### Bug Fixes

* **autoloader:** exclude PSR-fallback volatile roots from the classmap ([#332](https://github.com/cresset-tools/bougie/issues/332)) ([346463b](https://github.com/cresset-tools/bougie/commit/346463b33009dc5c29b520f82a499eee934ad79b))
* **installer:** don't flash a progress bar when baseline extensions are all installed ([#334](https://github.com/cresset-tools/bougie/issues/334)) ([630a568](https://github.com/cresset-tools/bougie/commit/630a568f47c81aa44e99f9bb3f8b0b77a5209650))
* **self-update:** don't update to a release with no assets yet ([#331](https://github.com/cresset-tools/bougie/issues/331)) ([9664f49](https://github.com/cresset-tools/bougie/commit/9664f49a5b4960207d6f818536d79762a0026053))

## [0.21.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.20.0...bougie-v0.21.0) (2026-06-07)


### Features

* **composer:** distinguish -w and -W in partial update ([#330](https://github.com/cresset-tools/bougie/issues/330)) ([515a562](https://github.com/cresset-tools/bougie/commit/515a56278563f4a73111a57e6ac543b910920bcc))
* **composer:** partial update (composer update &lt;packages&gt;) ([#328](https://github.com/cresset-tools/bougie/issues/328)) ([bcf4ecd](https://github.com/cresset-tools/bougie/commit/bcf4ecde2d844ef0f25e2632315c4eee7d2b91c3))

## [0.20.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.19.0...bougie-v0.20.0) (2026-06-07)


### Features

* **starter:** make the manifest recipe load-bearing (+ detect modulargento) ([#326](https://github.com/cresset-tools/bougie/issues/326)) ([28453bc](https://github.com/cresset-tools/bougie/commit/28453bcd338703f19dcfb07541fa222d5a0865a3))

## [0.19.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.18.1...bougie-v0.19.0) (2026-06-06)


### Features

* **scripts:** opt-in root composer.json script execution ([#324](https://github.com/cresset-tools/bougie/issues/324)) ([b7637f3](https://github.com/cresset-tools/bougie/commit/b7637f31f8858f43d676d6957b6cf208b8f082a1))

## [0.18.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.18.0...bougie-v0.18.1) (2026-06-05)


### Bug Fixes

* **resolver:** validate php platform requires against the pinned PHP ([#322](https://github.com/cresset-tools/bougie/issues/322)) ([007d1db](https://github.com/cresset-tools/bougie/commit/007d1dbab36fcdbf8863b837833a0a47c68a41fc)), closes [#118](https://github.com/cresset-tools/bougie/issues/118)

## [0.18.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.17.0...bougie-v0.18.0) (2026-06-05)


### Features

* **server:** redesign `bougie server` as a project verb over the shared daemon ([#318](https://github.com/cresset-tools/bougie/issues/318)) ([131a4d5](https://github.com/cresset-tools/bougie/commit/131a4d512a6bb65ba12478438fe542aa756eeaf2))
* **services:** add `bougie services projects` (list provisioned tenants) + `purge` ([#320](https://github.com/cresset-tools/bougie/issues/320)) ([c66de18](https://github.com/cresset-tools/bougie/commit/c66de18e9f02e8ba212821b14046d8078a57f04c))


### Bug Fixes

* **autoloader:** widen PackageSorter weight to i64 to match Composer ([#319](https://github.com/cresset-tools/bougie/issues/319)) ([75fcb2f](https://github.com/cresset-tools/bougie/commit/75fcb2f375aa2934bf0ac4aebd4584620bc415c2))
* **cli:** make `bgx --version` work ([#311](https://github.com/cresset-tools/bougie/issues/311)) ([747a54d](https://github.com/cresset-tools/bougie/commit/747a54deb62860b6eb2dfba12b0977cd2f7724b8))
* **composer-resolver:** don't let a replaced original's back-edge break the solve ([#317](https://github.com/cresset-tools/bougie/issues/317)) ([abade97](https://github.com/cresset-tools/bougie/commit/abade97fa671249d7be347dc52309c9728871962))
* **sandbox:** enforce ProtectHome/inaccessible/read-only paths on Linux ([#208](https://github.com/cresset-tools/bougie/issues/208)) ([#316](https://github.com/cresset-tools/bougie/issues/316)) ([ff885a5](https://github.com/cresset-tools/bougie/commit/ff885a5aee6d2d773f06140e210d110ad404b30d))
* **services:** derive tenant from project dir, not composer name, to stop collisions ([#321](https://github.com/cresset-tools/bougie/issues/321)) ([32959c3](https://github.com/cresset-tools/bougie/commit/32959c3e2ca53e87e2a21ff747b79ec303080ce8))

## [0.17.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.16.0...bougie-v0.17.0) (2026-06-03)


### Features

* **docker:** publish container images via cargo-zigbuild ([#305](https://github.com/cresset-tools/bougie/issues/305)) ([3ea8f05](https://github.com/cresset-tools/bougie/commit/3ea8f05c6c2241aa93181561cfe9ef882b652a40))

## [0.16.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.15.0...bougie-v0.16.0) (2026-06-03)


### Features

* **services:** attach to combined log stream on `bougie up` ([#300](https://github.com/cresset-tools/bougie/issues/300)) ([8b90051](https://github.com/cresset-tools/bougie/commit/8b90051146a05ff099c8c84dcaa91c6229dd2723))


### Bug Fixes

* **composer:** warn instead of erroring on stale composer.lock ([#304](https://github.com/cresset-tools/bougie/issues/304)) ([0a9bfcf](https://github.com/cresset-tools/bougie/commit/0a9bfcff4a1efa72a5111001d18d8f81c43fbf87))
* **fetch:** build the step bar with its draw target to stop a stranded frame ([#303](https://github.com/cresset-tools/bougie/issues/303)) ([bc97eb8](https://github.com/cresset-tools/bougie/commit/bc97eb8e9de5ec818e4cc13e93927fec35330ed0))
* **recipe:** pin bougie on PATH for check scripts ([#301](https://github.com/cresset-tools/bougie/issues/301)) ([addbd4e](https://github.com/cresset-tools/bougie/commit/addbd4e75c2ad17c9a2b4a62207b3404d2bad3bd))

## [0.15.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.14.0...bougie-v0.15.0) (2026-06-03)


### Features

* **daemon:** graceful shutdown + opensearch jdk runtime dep ([#297](https://github.com/cresset-tools/bougie/issues/297)) ([a21a051](https://github.com/cresset-tools/bougie/commit/a21a051384a8a63d8291ae3e951bfd27cfb03cb7))
* **installer:** count progress for baseline extension install ([#296](https://github.com/cresset-tools/bougie/issues/296)) ([045fee6](https://github.com/cresset-tools/bougie/commit/045fee64207b98ed5bc8d441e3b892c6adfa6d42))
* SIGQUIT activity dump + shared resolver metadata cache ([#295](https://github.com/cresset-tools/bougie/issues/295)) ([fc7c3cb](https://github.com/cresset-tools/bougie/commit/fc7c3cb211b935afc0fb57f790d839f4cd4a51ae))


### Bug Fixes

* don't orphan rabbitmq when bougied gets a foreground Ctrl-C ([#299](https://github.com/cresset-tools/bougie/issues/299)) ([385f4e5](https://github.com/cresset-tools/bougie/commit/385f4e5db63dce9afdb8c1adb9a35dd9c180d5bf))

## [0.14.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.13.0...bougie-v0.14.0) (2026-06-02)


### Features

* **server:** default web (php-fpm) memory_limit to 1G ([#294](https://github.com/cresset-tools/bougie/issues/294)) ([cf61811](https://github.com/cresset-tools/bougie/commit/cf61811981ee3c10e68f4ec98e529837c4ba37ca))
* **shim:** default CLI php to memory_limit=-1 (FPM unchanged) ([#292](https://github.com/cresset-tools/bougie/issues/292)) ([94a04b5](https://github.com/cresset-tools/bougie/commit/94a04b55183a16e52e03c970ece95cebe822f69b))


### Bug Fixes

* **babysit:** don't tear down a healthy service when the sidecar exits benignly ([#291](https://github.com/cresset-tools/bougie/issues/291)) ([cd5bbf9](https://github.com/cresset-tools/bougie/commit/cd5bbf9d4ff80878d08f7b86043ecf2857da0d63))

## [0.13.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.12.0...bougie-v0.13.0) (2026-06-02)


### Features

* **babysit:** co-locate a service's helper daemon via --sidecar (epmd, macOS-correct) ([#285](https://github.com/cresset-tools/bougie/issues/285)) ([30486ad](https://github.com/cresset-tools/bougie/commit/30486ad063e0bdc6e80109a3fe0b5a8f271ca7b0))


### Bug Fixes

* **daemon:** anchor bougied cwd so provisioner probes survive a deleted launch dir ([#289](https://github.com/cresset-tools/bougie/issues/289)) ([a30a83c](https://github.com/cresset-tools/bougie/commit/a30a83c318cf6a0e6dc2ef560f50897abea699c5))
* **daemon:** derive mariadb passwords so they survive down/purge/re-provision ([#287](https://github.com/cresset-tools/bougie/issues/287)) ([4eee91f](https://github.com/cresset-tools/bougie/commit/4eee91fec043795eb58121f479ee9991c50b002d))
* **daemon:** derive rabbitmq passwords too (stable across re-provision) ([#290](https://github.com/cresset-tools/bougie/issues/290)) ([98d1025](https://github.com/cresset-tools/bougie/commit/98d10250c82994b8d9a7d61caf86b9aa359f12a8))
* **server:** keep generated/ classmap entries fresh instead of dangling ([#288](https://github.com/cresset-tools/bougie/issues/288)) ([dcbc3be](https://github.com/cresset-tools/bougie/commit/dcbc3be5cd9aa69316a07eb4b81ad3958365a188))

## [0.12.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.11.0...bougie-v0.12.0) (2026-06-02)


### ⚠ BREAKING CHANGES

* **composer:** `bougie composer {fetch,uninstall,list,find,pin,dir,upgrade}` are removed. Pin the composer version via bougie.toml instead.

### Features

* **composer:** trim surface to native ops; make Composer a default project-aware tool ([#277](https://github.com/cresset-tools/bougie/issues/277)) ([970c751](https://github.com/cresset-tools/bougie/commit/970c7512956d94ffd51aacd988df10e2ae5406e6))
* **daemon:** cgroup-v2 supervision backend — reap daemonized escapees (e.g. epmd) ([#283](https://github.com/cresset-tools/bougie/issues/283)) ([535e198](https://github.com/cresset-tools/bougie/commit/535e198a7e708a39a1db207963e3ae3c313fc226))
* **init:** add --name flag and a new &lt;directory&gt; command ([#284](https://github.com/cresset-tools/bougie/issues/284)) ([e184eb9](https://github.com/cresset-tools/bougie/commit/e184eb9360ee0a580226ae53beaf1d36b6a21861))
* **self-update:** only update a binary bougie's installer placed ([#279](https://github.com/cresset-tools/bougie/issues/279)) ([f929f26](https://github.com/cresset-tools/bougie/commit/f929f2676d2fcd6cabf13e45ef57baa0bb490cbe))


### Bug Fixes

* **babysit:** SIGKILL the service via PR_SET_PDEATHSIG if the babysit dies abnormally ([#282](https://github.com/cresset-tools/bougie/issues/282)) ([df48680](https://github.com/cresset-tools/bougie/commit/df486804303a1ae8e852ae56aa76852e020ead75))
* **backend:** clearer error for an unsupported host target (musl/Alpine) ([#274](https://github.com/cresset-tools/bougie/issues/274)) ([9c789cb](https://github.com/cresset-tools/bougie/commit/9c789cb66ce42bb513dd91a26356100f87e3db46))
* **release:** bump-minor-pre-major so pre-1.0 breaking changes stay pre-major ([#280](https://github.com/cresset-tools/bougie/issues/280)) ([fa36828](https://github.com/cresset-tools/bougie/commit/fa36828b127a1d6c7be418841cd152a25797cd6a))
* **server:** serve on-disk static assets before the front-controller rewrite ([#281](https://github.com/cresset-tools/bougie/issues/281)) ([43e4cd5](https://github.com/cresset-tools/bougie/commit/43e4cd585977003d3250a4008b5410e30572db8a))

## [0.11.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.10.1...bougie-v0.11.0) (2026-06-01)


### Features

* **daemon:** forward the extracting phase to the CLI's mirrored download bar ([#272](https://github.com/cresset-tools/bougie/issues/272)) ([ecbb147](https://github.com/cresset-tools/bougie/commit/ecbb147c076dc6435da6e1f573a356d947f9756e))

## [0.10.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.10.0...bougie-v0.10.1) (2026-06-01)


### Bug Fixes

* **daemon,recipe:** restore services on daemon restart; pin recipe bougie to current exe ([#267](https://github.com/cresset-tools/bougie/issues/267)) ([0988460](https://github.com/cresset-tools/bougie/commit/098846081dcb76b8c59b90b963e14a41df3b6d69))
* **daemon:** plan the whole tool tree up front so the download bar total is accurate ([#271](https://github.com/cresset-tools/bougie/issues/271)) ([819c1bc](https://github.com/cresset-tools/bougie/commit/819c1bcca456fed1b01d03d992b6e7f5004ad9e4))
* **fetch:** add stall timeout, retries with backoff, and extraction progress ([#270](https://github.com/cresset-tools/bougie/issues/270)) ([8245965](https://github.com/cresset-tools/bougie/commit/824596539b43551d0d3659a2d503af75b623c442))
* **resolver:** honor root composer.json wildcard `replace` ([#269](https://github.com/cresset-tools/bougie/issues/269)) ([e14720d](https://github.com/cresset-tools/bougie/commit/e14720d6fa17113b1849d600209d5652c8f900f3))

## [0.10.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.9.0...bougie-v0.10.0) (2026-05-31)


### Features

* **init:** treat --starter as a base URL, append /starter.json ([#265](https://github.com/cresset-tools/bougie/issues/265)) ([6a7b958](https://github.com/cresset-tools/bougie/commit/6a7b958e3686c38d136d2fc9a2c6ea80e5f6d005))

## [0.9.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.8.3...bougie-v0.9.0) (2026-05-31)


### Features

* **init:** bougie init --starter &lt;url|alias&gt; + --start ([#263](https://github.com/cresset-tools/bougie/issues/263)) ([bfb5bcd](https://github.com/cresset-tools/bougie/commit/bfb5bcdce03ca77f461d14a5afd2c636404fb94f))

## [0.8.3](https://github.com/cresset-tools/bougie/compare/bougie-v0.8.2...bougie-v0.8.3) (2026-05-31)


### Bug Fixes

* **release:** allow-dirty = ["ci"] so dist accepts the hand-edited trigger ([#261](https://github.com/cresset-tools/bougie/issues/261)) ([88be819](https://github.com/cresset-tools/bougie/commit/88be81911d47b4ef3a7f86b75a0ca08264ec1850))

## [0.8.2](https://github.com/cresset-tools/bougie/compare/bougie-v0.8.1...bougie-v0.8.2) (2026-05-31)


### Bug Fixes

* **release:** let release-please own the whole release; dist only uploads ([#260](https://github.com/cresset-tools/bougie/issues/260)) ([d404a11](https://github.com/cresset-tools/bougie/commit/d404a116e113e574a7d137f0e171d8057d6665b0))
* **release:** suppress the candidate PR on release-merge runs ([#258](https://github.com/cresset-tools/bougie/issues/258)) ([ed025ce](https://github.com/cresset-tools/bougie/commit/ed025ce8be971a25fba71b361f8f03af5d3fe8d9))

## [0.8.1](https://github.com/cresset-tools/bougie/compare/bougie-v0.8.0...bougie-v0.8.1) (2026-05-31)


### Bug Fixes

* **release:** move release-tag push into its own isolated job ([#253](https://github.com/cresset-tools/bougie/issues/253)) ([1570fc1](https://github.com/cresset-tools/bougie/commit/1570fc1e8d041cf82f305ee2818ff177371b08c1))

## [0.8.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.7.0...bougie-v0.8.0) (2026-05-30)


### Features

* **installers:** native Composer install-plugin support (Magento, composer/installers, Laravel) ([#248](https://github.com/cresset-tools/bougie/issues/248)) ([ebdf9c3](https://github.com/cresset-tools/bougie/commit/ebdf9c31be080a26ce00196c5b4ceefb27b5599e))


### Bug Fixes

* **recipe:** Mage-OS one-command bring-up — detect mage-os, redis-over-socket, lock re-stamp ([#251](https://github.com/cresset-tools/bougie/issues/251)) ([4d29004](https://github.com/cresset-tools/bougie/commit/4d2900418697defb4bc17ecfcac98c498b31b784))
* **release:** push the release tag (draft Releases don't auto-tag) ([#249](https://github.com/cresset-tools/bougie/issues/249)) ([469ee13](https://github.com/cresset-tools/bougie/commit/469ee1373c5b22b3b35e5336dc907b14138a57a9))

## [0.7.0](https://github.com/cresset-tools/bougie/compare/bougie-v0.6.4...bougie-v0.7.0) (2026-05-30)


### Features

* **cli:** uv-style --version with git sha, date, and target triple ([#243](https://github.com/cresset-tools/bougie/issues/243)) ([06293c3](https://github.com/cresset-tools/bougie/commit/06293c31da20d3b332a11de1687f7355eb771ed9))
* **self:** implement bougie self update ([#244](https://github.com/cresset-tools/bougie/issues/244)) ([3f0f200](https://github.com/cresset-tools/bougie/commit/3f0f200b5faee9a801f71e3183eb7148239cc889))
* **sync:** one-command install — create lock + vendor, learn PHP/exts from the lock ([#241](https://github.com/cresset-tools/bougie/issues/241)) ([7bd6a21](https://github.com/cresset-tools/bougie/commit/7bd6a21781fe26e422f709a87cc5bafe71458306))


### Bug Fixes

* **release:** jq key-access syntax for release-please-manifest ([#242](https://github.com/cresset-tools/bougie/issues/242)) ([7c0a5f4](https://github.com/cresset-tools/bougie/commit/7c0a5f408980e3cbc3962ff8208476c393c6863e))
* **release:** let release-please own the draft GitHub Release ([#245](https://github.com/cresset-tools/bougie/issues/245)) ([6b8ce18](https://github.com/cresset-tools/bougie/commit/6b8ce18395186d66963f96a2bb7e3056d2a9b0fe))

## [0.6.4](https://github.com/cresset-tools/bougie/compare/bougie-v0.6.3...bougie-v0.6.4) (2026-05-30)


### Bug Fixes

* **release:** let dist own the GitHub Release; release-please pushes tag only ([#238](https://github.com/cresset-tools/bougie/issues/238)) ([55ef8e5](https://github.com/cresset-tools/bougie/commit/55ef8e5d30a1d7e4bd2c5e79051a101c9973e135))
* resolve whole-project review findings ([#207](https://github.com/cresset-tools/bougie/issues/207)–[#231](https://github.com/cresset-tools/bougie/issues/231)) ([#234](https://github.com/cresset-tools/bougie/issues/234)) ([4f873e9](https://github.com/cresset-tools/bougie/commit/4f873e95dd96e62f4423b8cd0fe0f1a369038aab))

## [0.6.3](https://github.com/cresset-tools/bougie/compare/bougie-v0.6.2...bougie-v0.6.3) (2026-05-30)


### Bug Fixes

* **composer:** Mage-OS resolve fixes — caret ^0, self-replace, fetch retry ([#232](https://github.com/cresset-tools/bougie/issues/232)) ([96cef9e](https://github.com/cresset-tools/bougie/commit/96cef9ec36cb0d15d13f97a47e773f50244532e6))
* **release:** make release-please actually rewrite Cargo.toml ([#237](https://github.com/cresset-tools/bougie/issues/237)) ([ca40f63](https://github.com/cresset-tools/bougie/commit/ca40f63e432c7ddae1c491db0123fc8101ce1143))
* **release:** unblock musl + windows dist targets ([#233](https://github.com/cresset-tools/bougie/issues/233)) ([87705a9](https://github.com/cresset-tools/bougie/commit/87705a9ec70115f857bb84d9daa827dde5e58f15))

## [Unreleased]

## [0.4.0](https://github.com/cresset-tools/bougie/compare/v0.3.0...v0.4.0) - 2026-05-16

### Added

- *(up)* surface resolved tool dependencies in json-v1
- *(daemon)* warn on catalog vs requires_tools drift
- *(daemon)* recursively install requires_tools[] inner tools
- *(daemon)* walk closure[] when auto-fetching tool tarballs
- *(index)* add requires_tools to manifest schema
- *(services)* auto-detect supervised server docroot
- *(cli)* [**breaking**] promote `services up`/`services down` to top-level `up`/`down`
- *(services)* auto-fetch service tarballs on first `services up`
- *(services)* babysit shim for crash-safe process-group supervision
- *(services)* rabbitmq provisioner (Phase 10)
- *(services)* bougied self-restart on version mismatch (Phase 9)
- *(services)* bougie server as a managed service
- *(services)* opensearch provisioner with per-tenant index templates
- *(services)* mariadb provisioner + integration tests against real binary
- *(services)* log rotation + `bougie services logs [-f] [-n N]`
- *(services)* inject BOUGIE_SERVICE_* env into `bougie run`
- *(services)* redis provisioner + service.{up,down,status} IPC + CLI
- *(daemon)* supervisor state machine, sandbox compilation, tenants ledger
- *(services)* offline subcommands — add/remove/list/catalog
- *(services)* built-in catalog + [services] config schema
- *(services)* bougie services daemon {status,stop,version}
- *(daemon)* bougied entry point + JSON IPC dispatcher
- *(daemon)* vendor sandbox-run + wire bougied shim role and paths

### Fixed

- *(services)* re-sync rabbitmq password to broker after `bougie down` ([#31](https://github.com/cresset-tools/bougie/pull/31))
- *(babysit)* install SIGTERM handler before spawning the service
- *(opensearch)* pin OPENSEARCH_JAVA_HOME + detect early child exit in health probe
- *(services/mariadb)* pass --no-defaults to every mariadb invocation

### Other

- *(index)* drop RequiresTool.manifest_sha256
- [**breaking**] Debian-faithful baseline + --bare / --without flags
- *(services)* convert opensearch pre_start file I/O to tokio::fs
- *(services)* make opensearch provisioner async
- Merge remote-tracking branch 'origin/main' into feat/services-babysit
- Set default binary
- Merge pull request #14 from cresset-tools/feat/services-opensearch
- *(opensearch)* dump opensearch.log on services-up failure
- *(services/mariadb)* pick per-target tarball for the test fixture
- fix macOS-specific failures surfaced in PR #8 validation
- *(services)* end-to-end redis up/down/status integration tests
- *(services)* integration tests for bougied auto-spawn + IPC roundtrip
- [**breaking**] relicense from Apache-2.0 OR MIT to EUPL-1.2

## [0.3.0](https://github.com/cresset-tools/bougie/compare/v0.2.0...v0.3.0) - 2026-05-14

### Added

- *(composer)* add lts channel as a version request
- *(cli)* unify list commands with shared coloured renderer

### Other

- Merge pull request #7 from cresset-tools/worktree-unified-list

## [0.2.0](https://github.com/cresset-tools/bougie/compare/v0.1.0...v0.2.0) - 2026-05-14

### Added

- *(server)* colourise text-mode request log on TTY stderr

### Fixed

- *(ci)* switch release-plz to git_only mode

### Other

- *(release-plz)* authenticate via GitHub App instead of PR_BOT PAT
- refresh lockfile and bump sha2, md-5, anstream to latest majors
- prune stale per-project runtime dirs at startup + shutdown
- make `ext add`, `run --xdebug`, and server routing all work
- pre-download xdebug into the store without enabling it
- split conf.d into conf.d-debug; auto-activate xdebug on first request
- make project arg optional, auto-detect from composer.json
- warn on missing web root / missing index at add + run
- filter notify Access events in watcher to fix reload loop
- sudo-aware server.toml resolution
- canonicalize project path on `server add`
- phase 6 — control socket + live `server list`
- phase 5 — /etc/hosts auto-sync via manage_etc_hosts flag
- phase 4 — pool lifecycle (idle-out, LRU cap, watch reload)
- phase 3 — per-request xdebug pool routing
- phase 2 — FastCGI dispatch to per-project php-fpm pools
- phase 1 — foreground HTTP server with static-file dispatch
- phase 0 — config schema + add/remove/list helpers
- phased build order for bougie server
- one aggregate progress bar per orchestrator call
- strip storeName prefix on closure tarballs, link store/ peer
- walk manifest closure + fix conf.d prefix ordering
- Improve wording
- auto-install composer.json's require.ext-* (CLI.md §3.3 step 4(c))
- install and auto-enable a default extension set per CLI.md §3.5.1.1
- ext list: --only-available keeps the `installed` marker visible
- honor config.sort-packages when editing require maps
- ext add/remove: drop composer subprocess; do the work ourselves
- manifest LoadDirective + install_extension + conf.d fragment writer
- lockfile + composer.json IO and editing primitives
- byte-exact PHP json_encode + Locker::getContentHash port
- add unzip role so composer's ZipDownloader prefers our extractor
- php list: colorize output uv-style, honoring NO_COLOR and pagers
- release v0.1.0
- use PR_BOT PAT for release-plz so it can open PRs and fan out

## [0.1.0](https://github.com/cresset-tools/bougie/releases/tag/v0.1.0) - 2026-05-10

### Other

- use PR_BOT PAT for release-plz so it can open PRs and fan out
- add release-plz for tag + GitHub release automation
- drop the release-mode matrix axis
- run cargo test across {ubuntu, macos} × {debug, release}
- gate BOUGIE_TRUST_ROOT_PATH on a Cargo feature, not debug_assertions
- phase4 — pass `fetch_root` a verifier factory
- ext list: implement filter flags and fix status taxonomy
- php list: implement filter flags
- php install/uninstall: accept multiple targets
- document every flag and render errors uv-style
- pin PHP_BINARY so composer @php scripts find the right php
- composer list: show all channel versions, paged on a tty
- bougie-managed phars with project-shim integration
- build verifier lazily in fetch_root
- ext list: show installed (.so on disk) and available (index) extensions
- strip leading `install/` prefix when extracting tarballs
- locate project root from env, argv[0] path, or cwd ancestors
- make `--` optional, auto-sync, export BOUGIE_PROJECT_ROOT
- follow versioned section URLs from the snapshot root
- switch to lean section + fat manifest wire schema
- anchor relative manifest URLs at the actual section file path
- Sigstore Bundle verification against pinned signer identity
- structured variants with operation + url + hint context
- point repository at cresset-tools/bougie
- point default index URL at index.bougie.tools
- phase 8: remaining commands
- phase 7: bougie sync end-to-end
- phase 6: blob fetch + bougie php install/uninstall/list/find
- phase 5: resolver + locks
- phase 4: index protocol + signature verification
- phase 3: config + request grammar + bougie init
- phase 2: trivial commands + shim dispatch
- phase 1: split into lib + foundation modules
- rework help text + magenta clap color theme
- tighten subcommand help text
- initial scaffolding
