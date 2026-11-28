// Bundles gen.ts with the esbuild in ../Astryx, React and the composer
// context shimmed so the plugins' effects register at once, and runs it.
//
//   node crates/rustryx-richtext/tests/editor_gen/build.cjs
const path = require('path');
const fs = require('fs');
const os = require('os');
const astryx = path.resolve(__dirname, '../../../../../Astryx');
const nm = path.join(astryx, 'packages/richtext/node_modules');
const pnpm = path.join(astryx, 'node_modules/.pnpm');
const extra = fs.readdirSync(pnpm)
  .filter(d => d.startsWith('@lexical+') || d.startsWith('lexical@') || d.startsWith('@stylexjs+') || d.startsWith('react@'))
  .map(d => path.join(pnpm, d, 'node_modules'));
const esbuildDir = fs.readdirSync(pnpm).filter(d => /^esbuild@\d/.test(d)).map(d => path.join(pnpm, d, 'node_modules/esbuild'))[0];
const esbuild = require(esbuildDir);
const out = path.join(os.tmpdir(), 'rustryx-editor-gen.cjs');
fs.mkdirSync(path.resolve(__dirname, '../../src/rich_text_editor/plugins/fixtures'), {recursive: true});
esbuild.build({
  entryPoints: [path.join(__dirname, 'gen.ts')],
  bundle: true,
  platform: 'node',
  format: 'cjs',
  outfile: out,
  logLevel: 'error',
  nodePaths: [nm, ...extra, path.join(astryx, 'node_modules')],
  conditions: ['development'],
  alias: {
    react: path.join(__dirname, 'react-shim.cjs'),
    '@lexical/react/LexicalComposerContext': path.join(__dirname, 'composer-shim.cjs'),
  },
  define: {'process.env.NODE_ENV': '"development"'},
  jsx: 'automatic',
  loader: {'.tsx': 'tsx', '.ts': 'ts'},
}).then(() => { require(out); }).catch(e => { console.error(e.message); process.exit(1); });
