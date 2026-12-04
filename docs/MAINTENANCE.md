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

- commits its `Cargo.lock`, seeded from Rustryx's at that tag;
- commits a `rust-toolchain.toml` copied from it;
- repeats README's `[patch.crates-io]` block.

`rustryx new <dir>` writes all three for a new app (its lock and toolchain are the CLI's commit's),
and `cargo xtask outside-app` builds such an app outside the repository, as CI does.

A pinned app keeps building as it is. Move it to a newer tag deliberately, when it needs a fix
or a component, and test it then. CHANGELOG.md says what each version asks of it.
