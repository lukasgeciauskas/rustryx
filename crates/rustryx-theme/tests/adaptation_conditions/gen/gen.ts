// Random adaptation rules with contrast, reduced-motion, pointer and width
// conditions, resolved by upstream's defineTheme, with the rules upstream's own
// matcher says hold in each environment. See build.cjs.
//
// Copyright (c) Meta Platforms, Inc. and affiliates (the upstream code it runs).
import * as fs from 'fs';
import {defineTheme} from 'astryx-core/theme/defineTheme';
import {
  conditionMatchesEnvironment,
  DEFAULT_WIDTH_BREAKPOINTS,
  WIDTH_BREAKPOINT_NAMES,
} from 'astryx-core/theme/themeAdaptations';

const CASES = Number(process.env.CASES ?? 400);

// mulberry32: the cases are the same on every run.
let seed = 0x5eed1234;
function random(): number {
  seed |= 0;
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
const pick = <T>(items: readonly T[]): T => items[Math.floor(random() * items.length)];
const chance = (p: number) => random() < p;
const int = (lo: number, hi: number) => lo + Math.floor(random() * (hi - lo + 1));
const hex = () =>
  '#' + [0, 0, 0].map(() => int(0, 255).toString(16).padStart(2, '0')).join('');

const POINTERS = ['coarse', 'fine'] as const;
const CONTRASTS = ['more', 'less', 'no-preference'] as const;
const MOTIONS = ['reduce', 'no-preference'] as const;
// The environments a reader can be in; upstream's matcher also has pointer 'none',
// which the typed theme has no value for.
const ENV_CONTRASTS = ['more', 'less', 'no-preference', 'custom'] as const;

function condition(): Record<string, unknown> {
  // About one in thirty is outside the vocabulary, to compare the refusals.
  if (chance(0.035)) {
    return pick([
      {contrast: pick(['high', 'custom', 'More'])},
      {motion: pick(['reduced', 'no-motion', true])},
      {},
      {width: {}},
      {hover: 'hover'},
      {contrast: 'more', width: {from: 'xs'}},
    ]);
  }
  const when: Record<string, unknown> = {};
  while (Object.keys(when).length === 0) {
    if (chance(0.35)) {
      // An edge or both; both in order, except now and then (a refusal).
      const [a, b] = [int(0, 4), int(0, 4)].sort();
      const width: Record<string, string> = {};
      const roll = random();
      if (roll < 0.35) width.from = WIDTH_BREAKPOINT_NAMES[a];
      else if (roll < 0.7) width.below = WIDTH_BREAKPOINT_NAMES[b];
      else if (a < b || chance(0.1)) {
        width.from = WIDTH_BREAKPOINT_NAMES[a];
        width.below = WIDTH_BREAKPOINT_NAMES[b];
      } else width.below = WIDTH_BREAKPOINT_NAMES[b];
      when.width = width;
    }
    if (chance(0.35)) when.pointer = pick(POINTERS);
    if (chance(0.55)) when.contrast = pick(CONTRASTS);
    if (chance(0.5)) when.motion = pick(MOTIONS);
  }
  return when;
}

function value(): Record<string, unknown> {
  const roll = random();
  if (roll < 0.08) return {motion: {tempo: pick([0.75, 0.8, 1, 1.25, 1.5])}};
  if (roll < 0.14) return {radius: {base: int(2, 8), multiplier: pick([1, 1.25, 1.5, 2])}};
  const tokens: Record<string, unknown> = {};
  if (chance(0.8)) tokens['--spacing-4'] = int(4, 40) + 'px';
  if (chance(0.6)) tokens['--color-accent'] = chance(0.5) ? hex() : [hex(), hex()];
  if (chance(0.3)) tokens['--color-border'] = chance(0.5) ? 'var(--color-accent)' : hex();
  if (chance(0.2)) tokens['--duration-fast'] = int(50, 400) + 'ms';
  return {tokens};
}

function points(): Record<string, number> | undefined {
  if (!chance(0.3)) return undefined;
  const out: Record<string, number> = {};
  for (const name of WIDTH_BREAKPOINT_NAMES) {
    if (chance(0.5)) out[name] = DEFAULT_WIDTH_BREAKPOINTS[name] + int(-120, 120);
  }
  return out;
}

const cases: unknown[] = [];
for (let i = 0; i < CASES; i++) {
  const name = `conditions-${i}`;
  const widthBreakpoints = points();
  const input: Record<string, unknown> = {
    name,
    tokens: {'--spacing-4': '16px', '--color-accent': '#0064e0'},
    adaptations: {
      ...(widthBreakpoints ? {widthBreakpoints} : {}),
      rules: Array.from({length: int(1, 5)}, () => ({when: condition(), value: value()})),
    },
  };
  let theme: any;
  try {
    theme = defineTheme(input as any);
  } catch (error) {
    cases.push({input, error: (error as Error).message});
    continue;
  }
  const rules = theme.__adaptationRules ?? [];
  const effective = theme.__adaptations.widthBreakpoints;
  const widths = new Set<number>([0]);
  for (const name of WIDTH_BREAKPOINT_NAMES) {
    widths.add(effective[name] - 1);
    widths.add(effective[name]);
  }
  widths.add(int(0, 2000));
  // [width, [bitmask of the rules that hold for each pointer, contrast and motion, in
  // that nesting: POINTERS, ENV_CONTRASTS, MOTIONS]]
  const environments: unknown[] = [];
  for (const width of [...widths].sort((a, b) => a - b)) {
    const masks: number[] = [];
    for (const pointer of POINTERS) {
      for (const contrast of ENV_CONTRASTS) {
        for (const motion of MOTIONS) {
          let mask = 0;
          rules.forEach((rule: any, index: number) => {
            if (
              conditionMatchesEnvironment(rule.when, effective, {
                width,
                pointer,
                contrast,
                motion,
              } as any)
            ) {
              mask |= 1 << index;
            }
          });
          masks.push(mask);
        }
      }
    }
    environments.push([width, masks]);
  }
  cases.push({
    input,
    error: null,
    points: effective,
    rules: rules.map((rule: any) => ({when: rule.when, query: rule.query, tokens: rule.tokens})),
    environments,
  });
}

fs.writeFileSync(process.env.GOLDEN_OUT!, JSON.stringify({cases}) + '\n');
const ok = cases.filter((c: any) => c.error === null).length;
console.log(`wrote ${cases.length} cases (${ok} defined, ${cases.length - ok} refused)`);
