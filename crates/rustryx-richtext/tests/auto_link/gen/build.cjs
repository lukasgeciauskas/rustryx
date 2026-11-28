// Builds gen.ts with the esbuild in ../Astryx and runs it; gen.ts writes
// ../golden.json, which ../main.rs replays through the Rust engine.
//
//   node crates/rustryx-richtext/tests/auto_link/gen/build.cjs [CASES=n] [FULL=1]
//
// Lexical 0.52 (MIT, Meta Platforms) runs headless under Node from upstream's
// node_modules, patched as the engine's harness patches it
// (../../lexical/harness/build.cjs): Backspace and Delete extend the
// selection through the harness's model emulation of Selection.modify.
const path = require('path');
const fs = require('fs');
const os = require('os');
const astryx = path.resolve(__dirname, '../../../../../../Astryx');
const nm = path.join(astryx, 'packages/richtext/node_modules');
const pnpm = path.join(astryx, 'node_modules/.pnpm');
const lexicalNms = fs
  .readdirSync(pnpm)
  .filter(d => d.startsWith('@lexical+') || d.startsWith('lexical@') || d.startsWith('react@'))
  .map(d => path.join(pnpm, d, 'node_modules'));
const esbuildDir = fs
  .readdirSync(pnpm)
  .filter(d => /^esbuild@\d/.test(d))
  .map(d => path.join(pnpm, d, 'node_modules/esbuild'))[0];
const esbuild = require(esbuildDir);
const out = path.join(os.tmpdir(), 'rustryx-auto-link-gen.cjs');
const patch = {
  name: 'patch-lexical',
  setup(build) {
    build.onLoad({filter: /Lexical\.dev\.js$/}, async args => {
      let src = fs.readFileSync(args.path, 'utf8');
      if (args.path.replace(/\\/g, '/').includes('/lexical/dist/')) {
        const anchor = "if ($modifySelectionAroundDecoratorsAndBlocks(selection, 'extend', isBackward, granularity)) {\n    return;\n  }\n  const editor = getActiveEditor();";
        if (!src.includes(anchor)) {
          throw new Error('patch anchor not found');
        }
        src = src.replace(
          anchor,
          "if ($modifySelectionAroundDecoratorsAndBlocks(selection, 'extend', isBackward, granularity)) {\n    return;\n  }\n  if (globalThis.__extendForDeletion) { globalThis.__extendForDeletion(selection, isBackward, granularity); return; }\n  const editor = getActiveEditor();",
        );
      }
      return {contents: src, loader: 'js'};
    });
  },
};
esbuild
  .build({
    entryPoints: [path.join(__dirname, 'gen.ts')],
    bundle: true,
    platform: 'node',
    format: 'cjs',
    outfile: out,
    logLevel: 'warning',
    jsx: 'automatic',
    nodePaths: [nm, ...lexicalNms],
    conditions: ['development'],
    define: {'process.env.NODE_ENV': '"development"'},
    plugins: [patch],
  })
  .then(() => {
    process.env.GOLDEN_OUT = process.env.GOLDEN_OUT || path.join(__dirname, '..', 'golden.json');
    require(out);
  })
  .catch(e => {
    console.error(e);
    process.exit(1);
  });
