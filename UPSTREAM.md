# Upstream sync

This port tracks [Astryx](https://github.com/meta/astryx). The checkout lives
next to this repository at `../Astryx`.

| What | Value |
|---|---|
| Upstream commit | `5d3a6526840f6dbc99ce97221df7502a26e5dd41` (2026-11-29) |
| `@astryxdesign/core` | 0.7.18 |
| GPUI | the fork `lukasgeciauskas/zed` at `f25a116ff3b44b8527eba367cd25a4f20f55ea7e`, based on Zed `06e8349f72605d35a4f21557638fe28c657a7e83` (2026-11-29); see `docs/gpui-fork.md` |
| Rust toolchain | 1.100.0 (matches the Zed revision) |

## Re-sync from upstream

Node is needed only for this step. A normal Rust build reads the committed
snapshots in `spec/` and never runs Node.

1. Update `../Astryx`, then run `pnpm install` and
   `pnpm -F @astryxdesign/core build` there.
2. Run `node tools/export/export-all.mjs ../Astryx` from this repository. It
   rewrites `spec/`. `spec/cldr.json` also takes calendar and week-field display names
   from Node's own `Intl` (Node 22 or later, which imports upstream's generated `.ts`
   tables directly), so use a current Node.
3. Run `cargo xtask codegen` to regenerate the Rust sources from `spec/`.
4. Run `cargo test --workspace`, and review the diff of `spec/` to see what
   changed upstream. `spec/code/fixtures.json` and the `spec/markdown/*-fixtures.json` files
   hold upstream's own tokenizer and Markdown parser output (core, plugins, streaming,
   legacy shapes); when they change, the
   fixture tests in `rustryx-syntax` and `rustryx-markdown` fail until the port follows.
   `spec/theme-definitions/*.json` (each shipped theme's `defineTheme` input) and
   `spec/palettes/*.json` (each generated palette's request and output) do the same for
   theme authoring (`rustryx_theme::authoring`).
5. Update the commit hash in the table above.
