// Writes what the gallery's page templates read from upstream:
// - the icons of @astryxdesign/template-icons (packages/template-icons): one placeholder per
//   icon meaning, drawn with Heroicons (24 outline, 24 solid, 20 solid, 16 solid) or Lucide
//   (the lucide look), as the table packages/cli/assets/icons/template-icons.json names
//   them. Each library icon is rendered to static SVG by react-dom/server and written to
//   apps/gallery/assets/template-icons/<look>/<Component>.svg; spec/template-icons.json
//   records the table and the files.
// - spec/templates.json: each page template's template.doc.mjs metadata
//   (packages/cli/assets/templates/pages/<slug>), by slug.
// `cargo xtask codegen` turns the icons into apps/gallery/src/templates/generated/icons.rs.
//
// Width, height, class and the ARIA attributes are dropped, so an SVG sizes from its
// viewBox; GPUI scales it to the element and tints it with the text color.
//
//   node tools/export/export-template-icons.mjs [path/to/Astryx]   (also run by export-all.mjs)

import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {astryxRoot} from './lib/astryx.mjs';
import {stableStringify} from './lib/values.mjs';

const TABLE = 'packages/cli/assets/icons/template-icons.json';
const PAGES = 'packages/cli/assets/templates/pages';
const DOC_FIELDS = ['name', 'displayName', 'description', 'keywords', 'category', 'isReady'];

function resetDir(dir) {
  fs.rmSync(dir, {recursive: true, force: true});
  fs.mkdirSync(dir, {recursive: true});
}

/** The SVG markup of a rendered icon, sized by its viewBox alone. Only the root's width
 * and height go: a shape's own (Lucide's `<rect>`s) draw it. */
function cleanSvg(markup) {
  return markup
    .replace(/<svg\b[^>]*>/, tag => tag.replace(/\s(width|height)="[^"]*"/g, ''))
    .replace(/\s(class|aria-hidden|data-slot)="[^"]*"/g, '')
    .replace(/<svg(?![^>]*xmlns=)/, '<svg xmlns="http://www.w3.org/2000/svg"');
}

export async function exportTemplateIcons(root, repoRoot, specDir, warnings) {
  const table = JSON.parse(fs.readFileSync(path.join(root, TABLE), 'utf8'));
  const outDir = path.join(repoRoot, 'apps', 'gallery', 'assets', 'template-icons');
  resetDir(outDir);

  const requireIcons = createRequire(path.join(root, 'packages', 'template-icons', 'package.json'));
  const requireCore = createRequire(path.join(root, 'packages', 'core', 'package.json'));
  const React = requireIcons('react');
  const {renderToStaticMarkup} = requireCore('react-dom/server');
  const heroDir = path.dirname(requireIcons.resolve('@heroicons/react/package.json'));
  const lucideDir = path.dirname(requireIcons.resolve('lucide-react/package.json'));
  const lucide = requireIcons('lucide-react');

  const files = [];
  const written = new Set();
  for (const [look, library] of Object.entries(table.looks)) {
    const dir = path.join(outDir, ...look.split('/'));
    fs.mkdirSync(dir, {recursive: true});
    for (const [meaning, entry] of Object.entries(table.meanings)) {
      const icon = look === 'lucide' ? entry.lucide : entry.heroicons;
      if (!icon) continue;
      const rel = `${look}/${icon}.svg`;
      if (written.has(rel)) continue;
      let component;
      if (look === 'lucide') {
        component = lucide[icon];
      } else {
        const sub = library.slice('@heroicons/react/'.length);
        const file = path.join(heroDir, ...sub.split('/'), `${icon}.js`);
        if (fs.existsSync(file)) component = requireIcons(file);
      }
      if (!component) {
        warnings.push(`template icon ${meaning}: ${library} has no ${icon}; left out`);
        continue;
      }
      const svg = cleanSvg(renderToStaticMarkup(React.createElement(component)));
      fs.writeFileSync(path.join(dir, `${icon}.svg`), svg + '\n');
      written.add(rel);
      files.push(rel);
    }
  }
  fs.copyFileSync(path.join(heroDir, 'LICENSE'), path.join(outDir, 'LICENSE-heroicons'));
  fs.copyFileSync(path.join(lucideDir, 'LICENSE'), path.join(outDir, 'LICENSE-lucide'));
  files.sort();
  fs.writeFileSync(
    path.join(specDir, 'template-icons.json'),
    stableStringify({looks: table.looks, meanings: table.meanings, files}),
  );
  console.log(
    `wrote spec/template-icons.json (${Object.keys(table.meanings).length} meanings, ${files.length} icon files)`,
  );

  const pagesDir = path.join(root, PAGES);
  const templates = [];
  for (const slug of fs.readdirSync(pagesDir).sort()) {
    const docFile = path.join(pagesDir, slug, 'template.doc.mjs');
    if (!fs.existsSync(docFile)) continue;
    const {doc} = await import(pathToFileURL(docFile).href);
    if (!doc) {
      warnings.push(`${PAGES}/${slug}/template.doc.mjs exports no doc`);
      continue;
    }
    const entry = {slug};
    for (const field of DOC_FIELDS) {
      if (doc[field] !== undefined) entry[field] = doc[field];
    }
    templates.push(entry);
  }
  fs.writeFileSync(path.join(specDir, 'templates.json'), stableStringify(templates));
  console.log(`wrote spec/templates.json (${templates.length} page templates)`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
  const root = astryxRoot(process.argv[2] ?? path.join(repoRoot, '..', 'Astryx'));
  const warnings = [];
  await exportTemplateIcons(root, repoRoot, path.join(repoRoot, 'spec'), warnings);
  for (const warning of warnings) console.warn(`warning: ${warning}`);
}
