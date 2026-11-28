// Bundles gen.ts with the esbuild in ../Astryx and runs it under Node; gen.ts
// runs upstream's Markdown serializers (packages/richtext/src/markdown.ts) and
// a headless Lexical editor on the corpus and on generated documents, and
// writes the golden files the Rust tests in ../../markdown_*.rs replay.
//
//   node crates/rustryx-richtext/tests/markdown/gen/build.cjs [COUNT=n] [PROBE=1]
//
// Lexical 0.52 (MIT, Meta Platforms) runs headless from upstream's
// node_modules.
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
const out = path.join(os.tmpdir(), 'rustryx-markdown-gen.cjs');
esbuild
  .build({
    entryPoints: [path.join(__dirname, 'gen.ts')],
    bundle: true,
    platform: 'node',
    format: 'cjs',
    outfile: out,
    logLevel: 'warning',
    nodePaths: [nm, ...lexicalNms],
    conditions: ['development'],
    define: {
      'process.env.NODE_ENV': '"development"',
      __ASTRYX__: JSON.stringify(astryx.replace(/\\/g, '/')),
    },
  })
  .then(() => {
    process.env.GOLDEN_DIR = path.join(__dirname, '..', 'golden');
    require(out);
  })
  .catch(e => {
    console.error(e);
    process.exit(1);
  });
