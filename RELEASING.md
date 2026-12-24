# Releasing axilog

This covers cutting a tag-triggered release: CLI binaries, npm platform packages, and
Python wheels/sdist, all attached to one GitHub Release.

## How it works

Pushing a tag matching `v*` triggers `.github/workflows/release.yml`, which:

1. **`version-guard`** — checks that the tag equals `v` + `[workspace.package].version`
   in the root `Cargo.toml` (via `scripts/check-tag-version.sh`). Fails loudly and stops
   the whole run if they don't match — nothing gets released under the wrong version.
2. **`build`** — for each target below, builds `axilog` in release profile, strips the
   binary, and packages it via `scripts/package-release.sh` into
   `axilog-<version>-<target>.tar.gz` (`.zip` on Windows) plus a `.sha256` checksum file:
   - `x86_64-unknown-linux-gnu`
   - `aarch64-unknown-linux-gnu` (cross-compiled — see below; build-only, no tests run
     for this leg)
   - `x86_64-pc-windows-msvc`
   - `x86_64-apple-darwin`
   - `aarch64-apple-darwin`
3. **`addon-build`** / **`npm-pack-main`** / **`npm-install-shape`** — build the napi-rs
   native addon for the same 5 targets, stage each into its `crates/axilog-node/npm/<platform>`
   package, `npm pack` every platform package plus the main `@axiapps/axilog` package, and
   validate the install shape end-to-end (packs the main + linux-x64-gnu tarballs into a
   throwaway project, installs, requires, parses the committed fixture, asserts 42 players /
   squad damage total 2138414).
4. **`wheel-build`** / **`sdist-build`** — build the Python wheel (`maturin build --release`,
   abi3 — one wheel per platform covers every CPython ≥3.9) for
   `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`,
   `aarch64-apple-darwin`, plus a platform-independent sdist (`maturin sdist`) on Linux.
5. **`pypi-validate`** — pre-release Python gate: `twine check` on every wheel + the
   sdist, then a real install-smoke (venv `pip install` of the manylinux x86_64 wheel,
   `import axilog`, end-to-end parse of the committed fixture). The `release` job
   `needs` this, so a broken wheel never becomes a release asset.
6. **`npm-publish`** — gated npm publish step (see below).
7. **`lockfile-refresh`** — waits for the just-published `@axiapps/axilog-*@X.Y.Z`
   packages to become visible on the registry, regenerates
   `crates/axilog-node/package-lock.json` against them, re-runs
   `scripts/check-versions.sh`, and commits the result to `main` via the GitHub
   contents API. This exists because the lockfile is the one version-duplication
   site that provably *cannot* be bumped with the others — see step 6 of "Cutting
   a release" for the full reasoning.
8. **`release`** — downloads every build's artifacts, re-checks the version guard,
   generates a consolidated `SHA256SUMS`, and creates the GitHub Release (`gh release
   create`) with generated release notes and every archive/tarball/wheel/sdist +
   checksum file attached.
9. **PyPI publish** happens in a SEPARATE workflow, `.github/workflows/pypi-publish.yml`,
   which fires when the GitHub Release is *published*: it downloads the release's wheel +
   sdist assets and uploads them to PyPI via **trusted publishing** (OIDC — no token
   secret). The PyPI trusted-publisher config is bound to that exact filename; do not
   rename it.

Every job above runs the same way whether the workflow was triggered by a tag push or by
`workflow_dispatch` (manual "dry run" — see the workflow file's header comment) — the only
difference is that `npm-publish`, `lockfile-refresh`, and `release` are gated to run
**only** on `github.event_name == 'push' && startsWith(github.ref, 'refs/tags/')`. A
`workflow_dispatch` run — even one manually pointed at an existing tag ref — always
dry-runs: it builds, packs, and validates everything, but never creates a Release,
publishes to npm, or commits to `main` (and since no Release is created, PyPI trusted
publishing never fires either).

### aarch64-unknown-linux-gnu cross-compilation

There's no hosted GitHub Actions runner with native ARM Linux, so this target is
cross-compiled on the `ubuntu-latest` (x86_64) runner. We install
`gcc-aarch64-linux-gnu` via `apt` and point Cargo at it
(`CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER`), rather than using the `cross` tool
(cross-rs). `cross` runs builds inside Docker, which costs real minutes pulling a
multi-hundred-MB image on every release for a target that is build-only here (no tests
execute under emulation, which is `cross`'s main advantage over a bare linker). A plain
`apt install` + linker env var is faster and has no extra moving parts; axilog-cli and
its workspace dependencies are pure Rust with no aarch64-specific native deps, so a bare
cross-linked binary is exactly as reliable here. The same reasoning covers the
`addon-build` job's `linux-arm64-gnu` leg.

The Python wheel matrix does **not** include an aarch64-Linux leg: maturin's manylinux
compatibility tagging inspects the actual linked ELF symbol versions on the build host,
which needs to run on the target architecture to be trustworthy — there is no hosted
aarch64 Linux runner to do that natively, so this target is deferred rather than shipped
with an unverified platform tag.

### Packaging script

`scripts/package-release.sh <binary-path> <version> <target> <outdir>` stages the binary
under the name `axilog` (or `axilog.exe` for a target containing `windows`), archives it
(`tar.gz` normally, `.zip` for Windows — using `zip` if present, falling back to `7z a
-tzip` since that's what Windows runners have on `PATH`), and writes a
`sha256sum`-compatible `<archive>.sha256` checksum file next to it (falls back to
`shasum -a 256` on macOS runners, which don't ship `sha256sum`; the output format is
identical either way).

Validate it locally at any time (no release build required — it exercises the debug
binary):

```sh
scripts/test-package-release.sh
```

This asserts archive naming, that the binary is present and executable inside the
archive, and that the checksum file verifies with `sha256sum -c` — for both the tar.gz
and zip code paths, plus a missing-binary failure case. Not wired into `ci.yml` (it's
release-path-only tooling); run it manually before cutting a release if you've touched
the packaging script.

## Version single-sourcing

`[workspace.package].version` in the root `Cargo.toml` is the single source of truth.
Every other place a version string is hand-duplicated must be bumped in lockstep and is
checked by `scripts/check-versions.sh` (wired into `ci.yml` as a cheap ubuntu-only step,
and re-runnable locally at any time):

- `crates/axilog-node/package.json` (`version`)
- `crates/axilog-node/npm/<platform>/package.json` (`version`, one per napi-rs platform
  package: `linux-x64-gnu`, `linux-arm64-gnu`, `win32-x64-msvc`, `darwin-x64`,
  `darwin-arm64`)
- `crates/axilog-node/package.json`'s `optionalDependencies` pins on those same platform
  packages (a stale pin makes `npm install` silently resolve nothing, or the wrong
  version, for a released main package)
- `crates/axilog-py/pyproject.toml` (`[project].version` — static, not
  maturin-`dynamic`, so it needs the same manual bump as the Node versions; see the
  comment at the top of `scripts/check-versions.sh` for why this crate doesn't use
  maturin's `dynamic = ["version"]` option)
- `crates/axilog-node/package-lock.json` (root `version`, `packages[""].version`, and a
  resolved entry per `optionalDependencies` pin) — **the one exception to "bump in
  lockstep": it cannot be bumped with the others, and you do not bump it by hand at
  all. `release.yml`'s `lockfile-refresh` job regenerates it and commits it to `main`
  after `npm-publish`. See step 6 of "Cutting a release" for why.**

`scripts/check-versions.sh` prints every mismatch it finds (not just the first) and
exits non-zero if anything is out of sync — run it after bumping, before tagging:

```sh
scripts/check-versions.sh
```

`release.yml`'s `version-guard` job additionally checks the pushed tag itself against
`Cargo.toml` (`scripts/check-tag-version.sh`) — that's a separate check (tag vs.
Cargo.toml) from `check-versions.sh` (Cargo.toml vs. every other duplicated copy); a
release needs both to agree.

## Cutting a release

0. **Write the `docs/CHANGELOG.md` section for the new tag FIRST**, as
   `## vX.Y.Z — <date>`. `scripts/release-notes.sh` reads the GitHub Release
   body out of it and treats a missing section as a hard failure, so skipping
   this does not degrade the notes — it fails the `release` job outright.

   That failure is expensive and only partly recoverable: `release` runs
   *after* `npm-publish`, so by the time it fails the version is already live
   on npm and the tag cannot be moved to a fixed commit without breaking
   anything that pinned `tag=vX.Y.Z#<sha>` (arcdps-axipulse's `Cargo.lock`
   does). The repair is to create the Release by hand from the run's
   artifacts rather than to re-run the job — see "If the release job fails
   after npm-publish" below. v1.5.1 was released this way.

1. Bump the version everywhere `scripts/check-versions.sh` checks:
   - `[workspace.package].version` in the root `Cargo.toml`
   - `crates/axilog-node/package.json` (`version`)
   - `crates/axilog-node/npm/*/package.json` (`version`, all 5 platform packages)
   - `crates/axilog-node/package.json`'s `optionalDependencies` pins (all 5, same value)
   - `crates/axilog-py/pyproject.toml` (`[project].version`)
   - `crates/axilog-node/index.js` — the napi-generated `expected X.Y.Z` binding-version
     literals, one per platform package. Regenerate with `npm run build` in
     `crates/axilog-node`, or substitute the literals directly. Missing this does not
     fail the release itself (`npm-publish` has already run by then) but it DOES fail
     `lockfile-refresh`, which leaves `main` carrying a stale lockfile.
2. Verify everything agrees before touching git:
   ```sh
   scripts/check-versions.sh
   ```
3. Commit the bump:
   ```sh
   git add Cargo.toml crates/axilog-node/package.json crates/axilog-node/npm \
     crates/axilog-py/pyproject.toml
   git commit -m "chore: bump version to X.Y.Z"
   ```
4. Tag and push:
   ```sh
   git tag vX.Y.Z
   git push origin main
   git push origin vX.Y.Z
   ```

   Note `crates/axilog-node/package-lock.json` is deliberately NOT bumped here.
   It cannot be, and CI handles it for you — see step 6.
5. Watch the `Release` workflow run in GitHub Actions. On success, a GitHub Release
   named `vX.Y.Z` will exist with:
   - One `axilog-X.Y.Z-<target>.tar.gz` / `.zip` per CLI target, each with a `.sha256`
     alongside it
   - One `.tgz` per npm package (main `@axiapps/axilog` + all 5 platform packages)
   - One `.whl` per Python wheel target, plus one sdist `.tar.gz`
   - A consolidated `SHA256SUMS` covering every archive/tarball/wheel/sdist
   - Auto-generated release notes

6. **`git pull` — the `lockfile-refresh` job has committed to `main` for you.** Once
   `npm-publish` succeeds, that job waits for `@axiapps/axilog-*@X.Y.Z` to become
   visible on the registry, regenerates `crates/axilog-node/package-lock.json` against
   it, runs `scripts/check-versions.sh`, and commits the result to `main` through the
   GitHub contents API (so the commit is signed by GitHub's web-flow key — a runner has
   no signing key, and every commit in this repo's history is signed). Nothing to do by
   hand; just pull before you start your next branch.

   **Why this is a second commit rather than part of the bump — this is not a style
   preference.** `npm ci` demands a lock entry for every `optionalDependencies` pin,
   carrying a matching `version` and a real `resolved`/`integrity` — and it rejects the
   lock whether those entries are stubbed *or* absent (both were tested). Those fields
   only exist once `@axiapps/axilog-*@X.Y.Z` is on the registry, and publishing happens
   in `npm-publish`, which is gated on the tag push from step 4. So at bump time the
   packages provably do not exist yet: `npm install` resolves an unresolvable *optional*
   dependency to a bare `{"optional": true}` stub and **exits 0**, so a lock regenerated
   in step 1 looks fine locally and only fails later, on every `npm ci` leg of CI.

   That is exactly how 0.3.1 and 0.3.2 both broke — 12c9f71 omitted the lock, and
   08cf911 "fixed" it by regenerating at bump time, reproducing the outage one cycle
   later. Two layers now prevent a third: the refresh is automatic, and
   `scripts/check-versions.sh` fails on stubbed entries either way.

   The job bails out rather than guessing in two cases, each of which just leaves the
   lock stale (fix it by re-running the job, or by doing the old manual `npm install
   --package-lock-only` on `main`):
   - `main` has already moved to a newer version than the tag being released — the newer
     release's own refresh will do the work.
   - A pinned platform package never appears on the registry within 5 minutes.
     Regenerating then would write the exact stub this job exists to prevent.

   Residual window to accept: `main`'s `npm ci` legs are red between the step-4 tag push
   and this commit — roughly the length of one release run, rather than until someone
   remembers. Removing it entirely would mean publishing off something other than a tag
   push, which is a larger change than this problem warrants.

   Note this job pushes to `main` with the default `GITHUB_TOKEN`. If `main` ever gets a
   branch-protection rule, that rule needs an allowance for it or the commit will be
   rejected.

If the tag doesn't match `Cargo.toml`'s version, the workflow fails immediately in the
`version-guard` job (and again, redundantly, right before the Release is created) with a
clear error — fix the version, delete the bad tag (`git tag -d vX.Y.Z && git push
--delete origin vX.Y.Z`), and retag.

### After a release that changes `RESULTS_VERSION` or the `.axlog` container

axidps stores parse results in every `.axlog`, and AxiBridge only uses them when both
are pinned to axilog versions with the same `RESULTS_VERSION`. When this release moves
that number (or the container major), move AxiBridge's `@axiapps/axilog` and axidps's
axilog git rev together, then refresh the table:
`GITHUB_TOKEN=... node scripts/axi-compat.mjs --history 8 --write-doc docs/COMPATIBILITY.md`.
See [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md).

### If the release job fails after npm-publish

`release` is the last gated job, so a failure there (missing changelog section, a
`gh` hiccup) leaves a half-finished release: npm has the new version, the tag exists,
and `lockfile-refresh` may already have committed to `main` — but there is no GitHub
Release, and therefore no PyPI publish either (that workflow fires on
`release: published`).

**Do not re-run the job, and do not move the tag.** The job checks out the tag ref, so
re-running it reproduces the same failure unless the tag moves; and moving the tag
silently breaks every consumer that pinned `tag=vX.Y.Z#<sha>` in a lockfile.

Create the Release by hand from the artifacts the run already built and validated:

```sh
# 1. Fix the underlying cause on main (e.g. add the docs/CHANGELOG.md section).
# 2. Pull down the run's artifacts.
gh run download <run-id> --dir /tmp/rel
# 3. Consolidate + checksum exactly as the job does.
mkdir -p /tmp/rel/release
find /tmp/rel -path /tmp/rel/release -prune -o -type f \
  \( -name '*.tar.gz' -o -name '*.zip' -o -name '*.sha256' -o -name '*.tgz' -o -name '*.whl' \) \
  -exec cp {} /tmp/rel/release/ \;
cd /tmp/rel/release && sha256sum -- *.tar.gz *.zip *.tgz *.whl > SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing   # verify before publishing
# 4. Create the Release. This fires pypi-publish.yml just like the job would.
scripts/release-notes.sh vX.Y.Z > /tmp/rel/notes.md
gh release create vX.Y.Z /tmp/rel/release/* --title vX.Y.Z --notes-file /tmp/rel/notes.md
```

The one thing this does NOT do is the job's Discord post; run that by hand if the
release warrants it.

## Publishing to npm / PyPI

- **npm** (`npm-publish` job in `release.yml`): only runs on a real tag **push** (never
  on `workflow_dispatch`, even one pointed at an existing tag — see the workflow's
  header comment) and uses npm **trusted publishing** (OIDC): no token secret at all.
  Each of the 6 packages (`@axiapps/axilog` + the 5 platform packages) has a trusted
  publisher on npmjs.com (package Settings → Trusted publishing → GitHub Actions) set to
  user `darkharasho`, repository `axilog`, workflow `release.yml`, no environment,
  with "npm publish" allowed. The job needs `id-token: write`, npm >= 11.5.1 and
  Node >= 22.14. Publishes every packed tarball with `--access public`, skipping any
  name@version already on the registry (idempotent re-runs). A package without its
  trusted publisher entry fails with `E404 Not Found` on the PUT, and one whose
  `package.json` lacks `repository.url` (it must name this repo) fails provenance
  verification with `E422`; adding a new
  platform package means adding its trusted publisher too (a brand-new package's
  first version has to be published by hand before npm lets you configure it).
  This replaced the old `NPM_TOKEN` secret: tokens expired every few months, and from
  January 2027 npm stops 2FA-bypass tokens from publishing at all.
- **PyPI** (`pypi-publish.yml`, separate workflow): fires on the GitHub Release
  `published` event and uses **trusted publishing** (OIDC) — no token secret at all.
  The trusted-publisher config on PyPI is bound to the repo + the exact workflow
  filename `pypi-publish.yml`. `skip-existing: true` makes re-runs idempotent; a
  `workflow_dispatch` input allows re-publishing an existing release tag after a
  partial failure.

The GitHub Release itself (and its attached npm tarballs / wheels / sdist) is created
regardless of registry publishing, so consumers can always install from the Release.

## Verifying a downloaded release archive

```sh
sha256sum -c axilog-X.Y.Z-<target>.tar.gz.sha256
# or, against the consolidated file:
sha256sum -c SHA256SUMS --ignore-missing
```
