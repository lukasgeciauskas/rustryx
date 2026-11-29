// Exports the CLDR data the date components need that ICU4X does not carry:
// upstream's generated weekday-header and month-capital tables, and the
// calendar and week-field display names that upstream reads from
// `Intl.DisplayNames` at run time, read here from Node's `Intl`.
//
//   node tools/export/export-cldr.mjs [path/to/Astryx]
//
// Writes spec/cldr.json. export-all.mjs runs it too.

import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {astryxRoot} from './lib/astryx.mjs';
import {stableStringify} from './lib/values.mjs';

const CALENDARS = [
  'gregory', 'iso8601', 'buddhist', 'roc', 'japanese', 'persian', 'indian',
  'hebrew', 'chinese', 'dangi', 'coptic', 'ethiopic', 'ethioaa',
  'islamic-civil', 'islamic-tbla', 'islamic-umalqura',
];

// Languages whose people often use a calendar other than the Gregorian one,
// beyond the shipped catalogs, so a field names its calendar in them too.
const EXTRA_LOCALES = [
  'am', 'ar', 'bn', 'fa', 'gu', 'he', 'hi', 'id', 'ja', 'km', 'kn', 'ko', 'lo',
  'ml', 'mr', 'ms', 'my', 'ne', 'pa', 'ps', 'sw', 'ta', 'te', 'th', 'ti', 'ur',
  'zh', 'zh-Hant',
];

// More locales whose dates (single forms and ranges) come from `Intl`: languages and
// regions whose forms differ from what ICU4X's own patterns write, beyond the shipped
// catalogs. A regional locale not listed takes its language's forms where ICU4X picks
// the same pattern for both.
const DATE_LOCALES = [
  'as', 'az', 'be', 'bg', 'et', 'hr', 'hy', 'is', 'ka', 'kk', 'lt', 'lv', 'mk', 'mn', 'or',
  'si', 'sk', 'sl',
  'de-AT', 'de-CH', 'en-AU', 'en-CA', 'en-GB', 'en-IN', 'es-419', 'es-MX', 'fr-CA', 'zh-HK',
];

// Gregorian range forms (`Intl.DateTimeFormat.prototype.formatRangeToParts`) for
// {year: 'numeric', month: 'short', day: 'numeric'}, which ICU4X cannot write (it has
// no interval patterns): for each greatest difference (day, month, year) a list of
// parts, each a field with the range end it comes from (`shared`, `startRange`,
// `endRange`) and its sample text (in Latin digits, so a field's form shows: a numeric
// or named month, a padded day), or a literal. The port writes each run of fields from
// one end as a CLDR pattern with ICU4X.
const RANGE_SAMPLES = {
  d: ['2024-03-09', '2024-03-10'],
  M: ['2024-03-09', '2024-04-10'],
  y: ['2024-12-30', '2025-01-02'],
};

function dateRangeTemplates(tag) {
  const format = new Intl.DateTimeFormat(tag, {
    year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC', calendar: 'gregory',
    numberingSystem: 'latn',
  });
  const medium = {};
  for (const [difference, [start, end]] of Object.entries(RANGE_SAMPLES)) {
    medium[difference] = format
      .formatRangeToParts(new Date(start + 'T00:00:00Z'), new Date(end + 'T00:00:00Z'))
      .map(part =>
        part.type === 'literal'
          ? ['literal', '', part.value]
          : [part.type, part.source, part.value],
      );
  }
  // One date alone, so the port can tell whether its own date parts take the same shape.
  medium.single = format
    .formatToParts(new Date(RANGE_SAMPLES.d[0] + 'T00:00:00Z'))
    .map(part =>
      part.type === 'literal' ? ['literal', '', part.value] : [part.type, 'shared', part.value],
    );
  return {medium};
}

// Gregorian single-date forms (`Intl.DateTimeFormat.prototype.formatToParts`) for each
// option bag the port writes dates with, keyed as the port's `DateStyle` names it (`y`,
// `m` and a width, `d`, `w` and a width, `e` and a width; widths n numeric, s short,
// l long, r narrow), each a list of parts with their sample text for Saturday 9 March
// 2024. The port writes each form as a CLDR pattern with ICU4X's names and digits, so a
// date reads as `Intl` writes it (ICU4X's own medium date is numeric in German).
const FORM_WIDTH = {n: 'numeric', s: 'short', l: 'long', r: 'narrow'};
const DATE_FORM_KEYS = [
  'ymnd', 'ymsd', 'ymld', 'ymsdws', 'ymldwl', 'yml', 'yms', 'msd', 'y',
  'mn', 'mr', 'ms', 'ml', 'wr', 'ws', 'wl',
  'ymldes', 'ymldel', 'ymlder', 'ymles', 'ymlel', 'ymler', 'yes', 'yel', 'yer',
  'ymndes', 'ymndel', 'ymnder',
];

function formOptions(key) {
  const options = {timeZone: 'UTC', calendar: 'gregory'};
  for (const [, field, width] of key.matchAll(/([ymdwe])([nslr]?)/g)) {
    if (field === 'y') options.year = 'numeric';
    if (field === 'd') options.day = 'numeric';
    if (field === 'm') options.month = FORM_WIDTH[width];
    if (field === 'w') options.weekday = FORM_WIDTH[width];
    if (field === 'e') options.era = FORM_WIDTH[width];
  }
  return options;
}

function dateFormTemplates(tag) {
  const forms = {};
  for (const key of DATE_FORM_KEYS) {
    const format = new Intl.DateTimeFormat(tag, {...formOptions(key), numberingSystem: 'latn'});
    forms[key] = format
      .formatToParts(new Date('2024-03-09T00:00:00Z'))
      .map(part => [part.type, part.value]);
  }
  return forms;
}

async function importTs(file) {
  return import(pathToFileURL(file).href);
}

export async function exportCldr(root, specDir, warnings) {
  const core = path.join(root, 'packages', 'core', 'src');
  const {standaloneMonthCapitalLanguages} = await importTs(
    path.join(core, 'utils', 'standaloneMonthCapitals.generated.ts'),
  );
  const {weekdayHeaderNamesByLocale} = await importTs(
    path.join(core, 'Calendar', 'weekdayHeaderNames.generated.ts'),
  );

  const shipped = fs
    .readdirSync(path.join(root, 'packages', 'core', 'locales'))
    .filter(f => f.endsWith('.json') && f !== 'pseudo.json')
    .map(f => f.slice(0, -'.json'.length));
  const tags = new Set(['en']);
  const all = [...shipped, ...Object.keys(weekdayHeaderNamesByLocale), ...EXTRA_LOCALES, ...DATE_LOCALES];
  for (const tag of all) {
    tags.add(tag);
    tags.add(new Intl.Locale(tag).language);
  }

  const calendarNames = {};
  const weekOfYear = {};
  const dateRanges = {};
  const dateForms = {};
  for (const tag of [...tags].sort()) {
    const calendars = new Intl.DisplayNames(tag, {type: 'calendar'});
    const resolved = new Intl.Locale(calendars.resolvedOptions().locale).language;
    if (resolved !== new Intl.Locale(tag).language) {
      warnings.push(`Intl has no display names for ${tag}`);
      continue;
    }
    calendarNames[tag] = Object.fromEntries(CALENDARS.map(id => [id, calendars.of(id) ?? id]));
    weekOfYear[tag] = new Intl.DisplayNames(tag, {type: 'dateTimeField'}).of('weekOfYear') ?? 'week';
    dateRanges[tag] = dateRangeTemplates(tag);
    dateForms[tag] = dateFormTemplates(tag);
  }

  const data = {
    calendarNames,
    dateForms,
    dateRanges,
    intl: `node ${process.version}, ICU ${process.versions.icu}, CLDR ${process.versions.cldr}`,
    standaloneMonthCapitalLanguages: [...standaloneMonthCapitalLanguages].sort(),
    weekdayHeaderNames: weekdayHeaderNamesByLocale,
    weekOfYear,
  };
  fs.writeFileSync(path.join(specDir, 'cldr.json'), stableStringify(data));
  console.log(`wrote cldr.json (${Object.keys(calendarNames).length} locales)`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
  const arg = process.argv.slice(2).find(a => !a.startsWith('--'));
  const root = astryxRoot(arg ?? path.join(repoRoot, '..', 'Astryx'));
  const warnings = [];
  await exportCldr(root, path.join(repoRoot, 'spec'), warnings);
  for (const warning of warnings) console.warn(`warning: ${warning}`);
}
