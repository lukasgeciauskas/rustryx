# Keeping up with Zed and upstream Astryx

A monthly routine, so the fork never falls far behind Zed and the port never
drifts from upstream. Small, frequent updates stay cheap; a jump of several
months can mean real conflict work. An agent can run this whole page.

## 1. Rebase the GPUI fork

In `../zed-astryx` (branch `astryx`: Zed main plus patches R1 to R3 and R5 to R69, listed in
[`gpui-fork.md`](gpui-fork.md)). Most patches are one commit, but some span several commits and
some commits hold several patches, so a conflict is traced through `git range-diff`:

1. Once: `git remote add upstream https://github.com/zed-industries/zed.git`
   (the clone has only `origin`, the fork). Then each month:
   `git fetch upstream && git rebase upstream/main`. A conflict means Zed
   changed code a patch touches: fix that one patch and continue. Update the
   fork's base in [`gpui-fork.md`](gpui-fork.md).
   Before the rebase, tag the old tip (`git tag astryx-<date> <old tip>`) and push the tag
   with the branch: apps pin revisions, and a force-push would otherwise leave theirs
   unreachable.
2. Run the fork's own GPUI tests (`cargo test -p gpui -p gpui_platform --features
   gpui_platform/test-support --lib`, which includes the Windows headless renderer's pixel
   tests) and its examples for the patches (`crates/gpui/examples/astryx_*.rs`).
3. Review the rebase patch by patch: `git range-diff astryx-<date>...astryx`.
4. `git push origin astryx-<date>` first (the tag keeps the old revisions fetchable), then
   `git push --force-with-lease origin astryx`.
5. `cargo xtask fork-reach` (here, in Rustryx): every fork revision Rustryx has ever pinned
   must still be held by a branch or tag of the fork (45 of 45 on 2026-12-05). `bump-gpui`
   runs it too. Then regenerate the patch-to-commit table in [`gpui-fork.md`](gpui-fork.md).

If one patch conflicts month after month, that is the time to offer it to Zed
as a pull request; otherwise keep carrying it.

## 2. Repin this workspace

1. `cargo xtask bump-gpui <new rev>` (rewrites every GPUI pin), then `cargo update -p gpui`
   for the lockfile.
2. Make sure `cargo xtask gpui-local off` is in effect: no local `[patch]`
   block may be committed. `gpui-local on` also rewrites Cargo.lock with path entries:
   `git checkout Cargo.lock` after turning it off, then `cargo update -p gpui` again.
3. `cargo xtask check-pins`: it fails when Cargo.toml, Cargo.lock, README's snippet and
   UPSTREAM's table name different revisions, when the lock takes a fork crate from a path,
   or when a gpui-local block is in Cargo.toml (CI runs it too, after checking the lockfile
   is current with `cargo metadata --locked`).
4. `cargo xtask patch-check`: Zed's workspace patches crates GPUI depends on, and patches
   apply only at a workspace root, so ours (and README's snippet for apps) repeats every one
   our graph has. It compares the two blocks at the new revision and fails on a missing,
   differing, stale or unused patch; a rebase that changes Zed's list shows up here. An unused
   one means crates.io's version is locked instead: `cargo update -p <crate>`.
5. `cargo xtask lock-check`: the crates whose types GPUI and we share (accesskit, image, the
   objc2 and windows crates, wasm-bindgen; the list is `SHARED` in `xtask/src/lock_check.rs`)
   and ICU's must each stay one version for our crates and the fork's. A rebase that moves one
   into a new semver range fails here: move Cargo.toml's requirement to the fork's (its
   comment says which). It also fails when wasm-bindgen differs from the version ci.yml
   installs wasm-bindgen-cli at, or a package comes from a local path.
6. `cargo deny check` (deny.toml): a git source new to the fork's graph fails `sources` until
   `allow-git` names it (read what it is first: no advisory database covers it); an `ignore`
   entry for one of GPUI's crates that no longer applies is reported as unused: drop it.

**wasm-bindgen** is pinned exactly (`=` in Cargo.toml), because the wasm-bindgen CLI and test
runner must be the version a module is built with. It moves only by hand, and in two places
at once: Cargo.toml's pin and ci.yml's `cargo install wasm-bindgen-cli --version` (and the
`grep` above it); `lock-check` fails while they differ. A fork revision that needs a newer
one stops `cargo update -p gpui` with a version conflict naming wasm-bindgen. Apps install
the same CLI, so a move is a MINOR release.

## 3. Re-export upstream Astryx

1. `git -C ../Astryx pull`, then in `../Astryx`: `pnpm install` and
   `pnpm -F @astryxdesign/core build`. `pnpm install` downloads packages whenever
   upstream's lockfile moved, so ask the owner first; pnpm 11 also installs on its own
   before `pnpm -F … build` runs when `node_modules` no longer matches the lockfile
   (`git -C ../Astryx diff <last synced> -- pnpm-lock.yaml` shows whether it will).
2. `node tools/export/export-all.mjs ../Astryx`, then `cargo xtask codegen`
   (see [`../UPSTREAM.md`](../UPSTREAM.md); record the synced commit there).
3. Review what changed:
   - `cargo run -q -p rustryx-cli -- parity` for new components;
   - `git diff spec/` for token, theme, locale and manifest changes;
   - `git -C ../Astryx log --stat <last synced>..HEAD -- docs/specs` for spec
     changes to existing components; port each changed FR item with its test.

## 4. The gate

CLAUDE.md's "Before you finish", in full, plus the pins:

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy -p rustryx-primitives -p rustryx-lam-asm-example --features rustryx-primitives/profiler,rustryx-primitives/net,rustryx-lam-asm-example/profiler,rustryx-lam-asm-example/net --all-targets -- -D warnings
cargo test -p rustryx-primitives --features net --lib net::
cargo xtask codegen --check
cargo xtask licenses --check
cargo xtask check-pins
cargo xtask patch-check
cargo xtask lock-check
cargo deny check
cargo xtask outside-app --wasm --snap
cargo build -p rustryx-gallery --target wasm32-unknown-unknown
cargo build --release -p rustryx-lam-asm-example
```

Then look over the gallery headless (`target/debug/rustryx-gallery.exe --snap`, and `cargo
xtask web` for the browser) in light and dark.

## 5. Release

**Versions** (the owner's choice, 2026-12-04): 0.MINOR.PATCH until 1.0.

- MINOR is anything an app must act on: an API change, a new GPUI fork revision (GPUI's types
  are in Rustryx's API, and apps move their own GPUI pin with it), a new toolchain, a new
  `[patch.crates-io]` entry.
- PATCH is a fix that keeps the API, the GPUI revision, the toolchain and the patches.
- Every change of note goes under CHANGELOG.md's `## [Unreleased]` as it lands.

**Steps:**

1. Push, and wait for CI to pass on that commit.
2. `cargo xtask release X.Y.Z`. It refuses a dirty tree, a tag that exists, a HEAD whose CI
   run has not passed (`gh run list --commit`), and pins that disagree (`check-pins`,
   `patch-check`). Then it:
   - sets the workspace version;
   - moves the Unreleased notes under `## [X.Y.Z] - <date>`, with what the release is built
     on (the fork's revision, Zed's base, the toolchain, upstream Astryx's commit);
   - points README's snippet at the tag;
   - commits, and makes the annotated tag `vX.Y.Z`.
3. `git push origin main vX.Y.Z`: publishing, so the owner's yes each time.
4. Wait for CI on the release commit.

`check-pins` also fails when README's snippet names a tag other than the workspace's
version.

**Apps** depend on a tag, not a branch. Each app:

- commits its `Cargo.lock`, seeded from Rustryx's at that tag (`cargo xtask lock-check
  <the app's Cargo.lock>` from a checkout at the tag fails on any crate it has at another
  version or source, but for a crates.io crate in another semver series, the app's own; README,
  "Your lockfile");
- commits a `rust-toolchain.toml` copied from it;
- repeats README's `[patch.crates-io]` block.

`rustryx new <dir>` writes all three for a new app (its lock and toolchain are the CLI's commit's),
and `cargo xtask outside-app` builds such an app outside the repository, as CI does.

A pinned app keeps building as it is. Move it to a newer tag deliberately, when it needs a fix
or a component, and test it then. CHANGELOG.md says what each version asks of it.

## 6. The weekly jobs

`.github/workflows/weekly.yml` runs on Mondays at 03:17 UTC, and by hand with `gh workflow run
Weekly`. GitHub mails a failed run to whoever last changed its `cron`; `gh run list
--workflow Weekly` shows the history. None of its jobs uses a cache (GitHub evicts one unused
for seven days), so each builds from scratch: about an hour and a half of runner time a week,
free while the repository is public.

**Newest dependencies (Linux)** runs `cargo update` on the runner (never committed), then
`cargo build --workspace --all-targets`, `cargo test --workspace` and `cargo xtask
outside-app` (the starter app, whose lock is the updated one). Its summary lists what moved; the
`weekly-latest-lock` artifact is the lock it used. A failure is what an app that did not seed
its lock from ours meets. Reproduce it with that lock (`gh run download <id> -n
weekly-latest-lock`, copied over Cargo.lock; `git checkout Cargo.lock` afterwards), then:

- A new release of a crate broke our code or a test: if the crate's new behavior is right, fix
  ours and `cargo update -p <crate>` in the same commit, so our lock (and every app seeded from
  it) moves past it together. If the crate is wrong, report it upstream; our lock stays where
  it is meanwhile, and CHANGELOG's Unreleased tells apps which version to avoid.
- It broke GPUI or another crate of the fork's graph: that is Zed's dependency. Our lock is
  safe; note it for the next rebase (step 1), where Zed has usually fixed it.

**Advisories** runs `cargo deny --locked check advisories` on the committed lock against that
day's RustSec database (CI's `cargo deny --locked check` fails the same way on the next push).
deny.toml denies vulnerable and yanked versions, and unmaintained or unsound crates anywhere in
the graph:

- A fixed version within our requirements: `cargo update -p <crate>` (`--precise <version>`
  for one in particular), `cargo xtask lock-check`, the gate, and a PATCH release that says
  under Security what apps should update (`cargo update -p <crate>` in theirs).
- No fix yet, or a crate only Zed can replace (most of the graph is GPUI's): an `ignore` entry
  in deny.toml with the advisory's id and a reason that says where the crate comes from and
  what would let it go. Look at GPUI's again at each rebase.
- A crate of ours directly: update it, or replace it.

**The fork's GPUI tests** run step 1.2's command (`cargo test -p gpui -p gpui_platform --features
gpui_platform/test-support --lib`) on Linux and Windows, in the fork's own workspace at the
revision Cargo.toml pins. With no commit in between, a failure means the runner changed (a new
image, driver or toolchain download) or a test leans on time or the network. Reproduce it in
`../zed-astryx` at the pinned revision; then fix the patch in the fork (step 1) and repin (step
2), or record it in KNOWN_ISSUES.md.
