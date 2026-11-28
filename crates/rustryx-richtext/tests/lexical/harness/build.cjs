// Builds harness.ts with the esbuild in ../Astryx and runs it; the harness
// writes the golden files the Rust tests in ../main.rs replay.
//
//   node crates/rustryx-richtext/tests/lexical/harness/build.cjs [FULL=1]
//
// Lexical 0.52 (MIT, Meta Platforms) runs headless under Node from upstream's
// node_modules. Lexical leaves the selection extension of Backspace and
// Delete to the browser's Selection.modify; the build patches its
// $extendSelectionForDeletion to call the harness's model emulation instead,
// the same rule the Rust engine applies. The HTML goldens run last, with a
// DOM from upstream's jsdom.
const path = require('path');
const fs = require('fs');
const os = require('os');
const astryx = path.resolve(__dirname, '../../../../../../Astryx');
const nm = path.join(astryx, 'packages/richtext/node_modules');
const pnpm = path.join(astryx, 'node_modules/.pnpm');
const lexicalNms = fs
  .readdirSync(pnpm)
  .filter(d => d.startsWith('@lexical+') || d.startsWith('lexical@'))
  .map(d => path.join(pnpm, d, 'node_modules'));
const esbuildDir = fs
  .readdirSync(pnpm)
  .filter(d => /^esbuild@\d/.test(d))
  .map(d => path.join(pnpm, d, 'node_modules/esbuild'))[0];
const esbuild = require(esbuildDir);
const out = path.join(os.tmpdir(), 'rustryx-lexical-harness.cjs');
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
esbuild.buildSync === undefined;
esbuild
  .build({
    entryPoints: [path.join(__dirname, 'harness.ts')],
    bundle: true,
    platform: 'node',
    format: 'cjs',
    outfile: out,
    logLevel: 'warning',
    nodePaths: [nm, ...lexicalNms],
    conditions: ['development'],
    define: {'process.env.NODE_ENV': '"development"'},
    plugins: [patch],
  })
  .then(() => {
    process.env.GOLDEN_DIR = path.join(__dirname, '..', 'golden');
    process.env.JSDOM_PATH = fs
      .readdirSync(pnpm)
      .filter(d => /^jsdom@\d/.test(d))
      .map(d => path.join(pnpm, d, 'node_modules/jsdom'))[0];
    require(out);
  })
  .catch(e => {
    console.error(e);
    process.exit(1);
  });
