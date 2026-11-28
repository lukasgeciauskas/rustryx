// Builds gen.ts with the esbuild in ../Astryx and runs it; gen.ts writes
// ../golden.json, which ../main.rs replays through `define_theme`, the typed
// adaptations and their matching.
//
//   node crates/rustryx-theme/tests/adaptation_conditions/gen/build.cjs [CASES=n]
//
// Upstream's `conditionMatchesEnvironment` (themeAdaptations) is module-private;
// the build appends an export of it, so the harness asks upstream's own code which
// rules hold in each environment.
const path = require('path');
const fs = require('fs');
const os = require('os');
const astryx = path.resolve(__dirname, '../../../../../../Astryx');
const pnpm = path.join(astryx, 'node_modules/.pnpm');
const esbuildDir = fs
  .readdirSync(pnpm)
  .filter(d => /^esbuild@\d/.test(d))
  .map(d => path.join(pnpm, d, 'node_modules/esbuild'))[0];
const esbuild = require(esbuildDir);
const out = path.join(os.tmpdir(), 'rustryx-adaptation-conditions-gen.cjs');
const exportMatcher = {
  name: 'export-condition-matcher',
  setup(build) {
    build.onLoad({filter: /themeAdaptations\.js$/}, async args => {
      const src = fs.readFileSync(args.path, 'utf8');
      if (!src.includes('function conditionMatchesEnvironment(')) {
        throw new Error('conditionMatchesEnvironment not found in ' + args.path);
      }
      return {contents: src + '\nexport {conditionMatchesEnvironment};\n', loader: 'js'};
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
    // Upstream's built theme modules, as the theme export and M12's comparisons read them.
    alias: {'astryx-core': path.join(astryx, 'packages/core/dist')},
    plugins: [exportMatcher],
  })
  .then(() => {
    process.env.GOLDEN_OUT = process.env.GOLDEN_OUT || path.join(__dirname, '..', 'golden.json');
    require(out);
  })
  .catch(e => {
    console.error(e);
    process.exit(1);
  });
