// Generates the golden files for the Markdown layer's Node comparison.
//
// Runs upstream's markdownToEditorStateJSON / editorStateJSONToMarkdown and a
// headless Lexical editor (Lexical 0.52, MIT, Meta Platforms) on the corpus
// (../corpus.json) and on generated documents, and records for each: the
// state JSON (importId normalized to "IMPORT"), the no-edit export, and the
// exports after scripted edits. Bundled and run by build.cjs.

import * as fs from 'fs';
import * as path from 'path';
import {createHeadlessEditor} from '@lexical/headless';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $isElementNode,
  $isParagraphNode,
} from 'lexical';
import {$isHeadingNode, $isQuoteNode, registerRichText} from '@lexical/rich-text';
import {registerMarkdownShortcuts} from '@lexical/markdown';
import {$getSelection, $isRangeSelection, KEY_ENTER_COMMAND} from 'lexical';
import {$exportMarkdownKeepingSource} from '../../../../../../Astryx/packages/richtext/src/markdownSource';
import {DEFAULT_TRANSFORMERS} from '../../../../../../Astryx/packages/richtext/src/markdownTable';
import {
  editorStateJSONToMarkdown,
  markdownToEditorStateJSON,
} from '../../../../../../Astryx/packages/richtext/src/markdown';
import {DEFAULT_NODES} from '../../../../../../Astryx/packages/richtext/src/editorNodes';
import {createRichTextExtension} from '../../../../../../Astryx/packages/richtext/src/markdown';
import {createMarkdownPlugin} from '@astryxdesign/core/Markdown/plugins';

const goldenDir = process.env.GOLDEN_DIR as string;
const count = Number(process.env.COUNT ?? '1500');
const probe = process.env.PROBE === '1';
const BT = String.fromCharCode(96);

type Op =
  | {op: 'append'; block: number; text: string}
  | {op: 'insertAfter'; block: number; text: string}
  | {op: 'remove'; block: number}
  | {op: 'moveToEnd'; block: number}
  | {op: 'replaceText'; block: number; text: string}
  | {op: 'appendParagraph'; text: string}
  | {op: 'toggleBold'; block: number};

/** The importId of a state JSON, replaced everywhere it occurs. */
export function normalize(json: string): string {
  const match = /"importId":"([^"]+)"/.exec(json);
  return match == null ? json : json.split(match[1]).join('IMPORT');
}

/** FNV-1a 64 over the UTF-8 bytes, as 12 hex digits (the low 48 bits). */
function hash(text: string): string {
  let h = 0xcbf29ce484222325n;
  for (const byte of Buffer.from(text, 'utf8')) {
    h ^= BigInt(byte);
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return (h & 0xffffffffffffn).toString(16).padStart(12, '0');
}

function $applyOp(op: Op): void {
  const root = $getRoot();
  const children = root.getChildren();
  const block = 'block' in op ? children[op.block] : undefined;
  switch (op.op) {
    case 'append': {
      if (!$isElementNode(block)) return;
      const text = block.getAllTextNodes()[0];
      if (text != null) text.setTextContent(text.getTextContent() + op.text);
      return;
    }
    case 'insertAfter': {
      if (block == null) return;
      block.insertAfter($createParagraphNode().append($createTextNode(op.text)));
      return;
    }
    case 'remove':
      block?.remove();
      return;
    case 'moveToEnd':
      if (block != null) root.append(block);
      return;
    case 'replaceText': {
      if (
        !$isParagraphNode(block) &&
        !$isHeadingNode(block) &&
        !$isQuoteNode(block)
      )
        return;
      block.clear();
      block.append($createTextNode(op.text));
      return;
    }
    case 'appendParagraph':
      root.append($createParagraphNode().append($createTextNode(op.text)));
      return;
    case 'toggleBold': {
      if (!$isElementNode(block)) return;
      const text = block.getAllTextNodes()[0];
      text?.toggleFormat('bold');
      return;
    }
  }
}

function edited(json: string, ops: ReadonlyArray<Op>): {state: string; markdown: string} {
  const editor = createHeadlessEditor({
    namespace: 'rustryx-markdown-gen',
    nodes: [...DEFAULT_NODES],
    onError(error: Error) {
      throw error;
    },
  });
  editor.setEditorState(editor.parseEditorState(json));
  editor.update(() => ops.forEach($applyOp), {discrete: true});
  const state = JSON.stringify(editor.getEditorState().toJSON());
  return {state: normalize(state), markdown: editorStateJSONToMarkdown(state)};
}

// mulberry32
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const EDIT_TEXTS = [
  ' edited',
  ' *x* [y] 1. # &copy;',
  '!',
  ' `c` **b**',
  ' \\ back',
  ' | pipe',
  ' trailing  ',
  '',
];
const NEW_TEXTS = ['New', '# not heading', '1. not a list', '- not bullet', '> not quote', '---', '[a](b)', '*'];

function editScripts(json: string, random: () => number): Array<ReadonlyArray<Op>> {
  const blocks = (JSON.parse(json) as {root: {children: unknown[]}}).root.children.length;
  const pick = <T,>(list: ReadonlyArray<T>): T => list[Math.floor(random() * list.length)];
  const index = () => Math.floor(random() * blocks);
  return [
    [{op: 'append', block: 0, text: pick(EDIT_TEXTS)}],
    [{op: 'append', block: blocks - 1, text: pick(EDIT_TEXTS)}],
    [{op: 'append', block: index(), text: pick(EDIT_TEXTS)}],
    [{op: 'insertAfter', block: index(), text: pick(NEW_TEXTS)}],
    [{op: 'remove', block: index()}],
    [{op: 'moveToEnd', block: index()}],
    [{op: 'replaceText', block: index(), text: pick(NEW_TEXTS)}],
    [{op: 'appendParagraph', text: pick(NEW_TEXTS)}],
    [{op: 'toggleBold', block: index()}],
    [
      {op: 'append', block: index(), text: pick(EDIT_TEXTS)},
      {op: 'insertAfter', block: index(), text: pick(NEW_TEXTS)},
    ],
  ];
}

/** One document's record: n name, m markdown, s state (full records), h state hash,
 * x export (absent when it equals the markdown), err an import error, E edits as
 * [ops, stateHash, export] (full records) or [ops, stateHash, exportHash], and an
 * edit that threw as [ops, '', '', error]. Ops
 * are [code, block?, text?]: a append, i insertAfter, r remove, m moveToEnd,
 * t replaceText, p appendParagraph, b toggleBold. */
interface Entry {
  n?: string;
  m: string;
  s?: string;
  h?: string;
  x?: string;
  err?: string;
  E?: Array<Array<unknown>>;
}

const CODES: Record<string, string> = {
  append: 'a',
  insertAfter: 'i',
  remove: 'r',
  moveToEnd: 'm',
  replaceText: 't',
  appendParagraph: 'p',
  toggleBold: 'b',
};

function encodeOp(op: Op): Array<unknown> {
  const out: Array<unknown> = [CODES[op.op]];
  if ('block' in op) out.push(op.block);
  if ('text' in op) out.push(op.text);
  return out;
}

function run(
  name: string,
  markdown: string,
  random: () => number,
  fullState: boolean,
  options: Parameters<typeof markdownToEditorStateJSON>[1] = {},
): Entry {
  let json: string;
  const named = name.startsWith('generated-') ? {} : {n: name};
  try {
    json = markdownToEditorStateJSON(markdown, options);
  } catch (error) {
    return {...named, m: markdown, err: String(error)};
  }
  const state = normalize(json);
  const exported = editorStateJSONToMarkdown(json);
  const entry: Entry = {
    ...named,
    m: markdown,
    ...(fullState ? {s: state} : {}),
    h: hash(state),
    ...(exported !== markdown ? {x: exported} : {}),
    E: [],
  };
  for (const ops of editScripts(json, random)) {
    const encoded = ops.map(encodeOp);
    try {
      const result = edited(json, ops);
      entry.E!.push(
        fullState
          ? [encoded, hash(result.state), result.markdown]
          : [encoded, hash(result.state), hash(result.markdown)],
      );
    } catch (error) {
      entry.E!.push([encoded, '', '', String(error)]);
    }
  }
  return entry;
}

// ---------------------------------------------------------------------------
// Generated documents
// ---------------------------------------------------------------------------

const WORDS = ['alpha', 'beta', 'Gamma', 'δέλτα', 'שלום', '🎉', 'x', 'end.', 'mid-word', 'a_b', '2', 'tab\there', 'e\u{301}'];
const INLINE: ReadonlyArray<(r: () => number) => string> = [
  r => word(r),
  r => '*' + word(r) + '*',
  r => '_' + word(r) + '_',
  r => '**' + word(r) + '**',
  r => '__' + word(r) + '__',
  r => '***' + word(r) + '***',
  r => '~~' + word(r) + '~~',
  r => '==' + word(r) + '==',
  r => BT + word(r) + BT,
  r => BT + BT + ' a' + BT + 'b ' + BT + BT,
  r => '[' + word(r) + '](https://e.com/' + word(r).replace(/\s/g, '') + ')',
  r => '[' + word(r) + '](https://e.com "t ' + word(r) + '")',
  r => '[t](<https://e.com/a b>)',
  r => '[w](https://e.com/a_(b))',
  r => '[bad](javascript:alert(1))',
  r => '![' + word(r) + '](https://e.com/i.png)',
  r => '![ref][l]',
  r => '<https://e.com/auto>',
  r => 'https://e.com/bare',
  r => '&amp;',
  r => '&copy;',
  r => '&#169;',
  r => '&#x1F600;',
  r => '&bogus;',
  r => '&#99999999;',
  r => '\\*',
  r => '\\#',
  r => '\\[',
  r => '\\\\',
  r => '\\|',
  r => '<kbd>k</kbd>',
  r => '<!-- c -->',
  r => '**unclosed',
  r => '*unclosed',
  r => '[no dest]',
  r => '[x](',
  r => BT + 'unclosed',
  r => '[^1]',
  r => '@{' + word(r) + '}',
  r => ' '.repeat(1 + Math.floor(r() * 3)),
  r => '\t',
];

function word(r: () => number): string {
  return WORDS[Math.floor(r() * WORDS.length)];
}

function inlineText(r: () => number): string {
  const parts: string[] = [];
  const n = 1 + Math.floor(r() * 5);
  for (let i = 0; i < n; i++) {
    parts.push(INLINE[Math.floor(r() * INLINE.length)](r));
  }
  return parts.join(r() < 0.7 ? ' ' : '');
}

const FENCE = BT + BT + BT;

const BLOCKS: ReadonlyArray<(r: () => number) => string> = [
  r => inlineText(r),
  r => inlineText(r) + '\n' + inlineText(r),
  r => inlineText(r) + '  \n' + inlineText(r),
  r => inlineText(r) + '\\\n' + inlineText(r),
  r => '#'.repeat(1 + Math.floor(r() * 7)) + ' ' + inlineText(r),
  r => ' '.repeat(Math.floor(r() * 4)) + '# ' + inlineText(r) + (r() < 0.3 ? ' #' : ''),
  r => inlineText(r) + '\n' + (r() < 0.5 ? '===' : '---'),
  r => '> ' + inlineText(r) + (r() < 0.5 ? '\n> ' + inlineText(r) : '\nlazy'),
  r => '>' + inlineText(r),
  r => '> > ' + inlineText(r),
  r => list(r, ['-', '*', '+'][Math.floor(r() * 3)], false),
  r => list(r, '1.', true),
  r => list(r, '1)', true),
  r => '- [' + (r() < 0.5 ? ' ' : r() < 0.5 ? 'x' : 'X') + '] ' + inlineText(r) + '\n- [ ] ' + inlineText(r),
  r => FENCE + (r() < 0.5 ? 'ts' : '') + (r() < 0.3 ? ' title="x"' : '') + '\n' + inlineText(r) + '\n\n' + inlineText(r) + '\n' + FENCE,
  r => '~~~' + (r() < 0.5 ? ' py' : '') + '\n' + inlineText(r) + '\n~~~',
  r => FENCE + BT + '\n' + FENCE + '\ninner\n' + FENCE + '\n' + FENCE + BT,
  r => FENCE + '\nunclosed ' + inlineText(r),
  r => '    indented ' + inlineText(r),
  r => ['---', '***', '___', '- - -', ' * * *'][Math.floor(r() * 5)],
  r => table(r),
  r => '<div>\n  ' + inlineText(r) + '\n</div>',
  r => '[l]: https://e.com/l.png "T"',
  r => '[^1]: ' + inlineText(r),
  r => '---\ntitle: x\n---',
  r => '@{' + word(r) + '}',
  r => '$$\nx^2\n$$',
];

function list(r: () => number, marker: string, ordered: boolean): string {
  const lines: string[] = [];
  const n = 1 + Math.floor(r() * 4);
  let depth = 0;
  for (let i = 0; i < n; i++) {
    const step = [2, 3, 4, '\t'][Math.floor(r() * 4)];
    if (i > 0) {
      depth = Math.max(0, Math.min(depth + Math.floor(r() * 3) - 1, 3));
    }
    const indent = typeof step === 'number' ? ' '.repeat(step * depth) : '\t'.repeat(depth);
    const m = ordered ? marker.replace('1', String(1 + i + Math.floor(r() * 3))) : marker;
    lines.push(indent + m + ' ' + (r() < 0.15 ? '[ ] ' : '') + inlineText(r));
    if (r() < 0.15) {
      lines.push('');
    }
  }
  return lines.join('\n');
}

function table(r: () => number): string {
  const columns = 1 + Math.floor(r() * 3);
  const cell = () => inlineText(r).replace(/\n/g, ' ');
  const row = (cells: string[]) => (r() < 0.8 ? '| ' + cells.join(' | ') + ' |' : cells.join('|'));
  const lines = [row(Array.from({length: columns}, cell))];
  lines.push(row(Array.from({length: columns}, () => [':--', ':-:', '--:', '---'][Math.floor(r() * 4)])));
  const rows = Math.floor(r() * 3);
  for (let i = 0; i < rows; i++) {
    lines.push(row(Array.from({length: Math.max(1, columns + Math.floor(r() * 3) - 1)}, cell)));
  }
  return lines.join('\n');
}

function generateDocument(r: () => number): string {
  const blocks: string[] = [];
  const n = 1 + Math.floor(r() * 6);
  for (let i = 0; i < n; i++) {
    blocks.push(BLOCKS[Math.floor(r() * BLOCKS.length)](r));
  }
  let text = '';
  blocks.forEach((block, i) => {
    text += block;
    if (i < blocks.length - 1) {
      const s = r();
      text += s < 0.6 ? '\n\n' : s < 0.75 ? '\n' : s < 0.85 ? '\n\n\n' : s < 0.95 ? '\n  \n' : '\n\t\n';
    }
  });
  const end = r();
  text += end < 0.6 ? '\n' : end < 0.8 ? '' : end < 0.9 ? '\n\n' : '   \n';
  if (r() < 0.15) {
    text = text.replace(/\n/g, '\r\n');
  }
  if (r() < 0.05) {
    text = '\u{FEFF}' + text;
  }
  if (r() < 0.05) {
    text = '\n\n' + text;
  }
  return text;
}

// ---------------------------------------------------------------------------
// Markdown plugins (the three of upstream's markdownExtensions.test.ts)
// ---------------------------------------------------------------------------

const mentions = createMarkdownPlugin({
  name: 'mentions',
  apiVersion: 1,
  parseKey: 'v1',
  syntax: {
    inline: [
      {
        startsWith: ['@{'],
        maxSpan: 80,
        tokenize({source, offset, end}: {source: string; offset: number; end: number}) {
          const close = source.indexOf('}', offset + 2);
          if (close < 0 || close >= end) {
            return {status: 'no-match'};
          }
          return {
            status: 'match',
            end: close + 1,
            node: {
              type: 'extension',
              plugin: 'mentions',
              name: 'mention',
              display: 'inline',
              data: {label: source.slice(offset + 2, close)},
            },
          };
        },
      },
    ],
  },
  renderers: {mention: {render: () => null, toText: (node: {data: {label: string}}) => '@' + node.data.label}},
} as never);

const notes = createMarkdownPlugin({
  name: 'notes',
  apiVersion: 1,
  parseKey: 'v1',
  syntax: {
    block: [
      {
        startsWith: [':::note'],
        maxSpan: 500,
        tokenize({source, offset, end}: {source: string; offset: number; end: number}) {
          const close = source.indexOf('\n:::', offset);
          if (close < 0 || close + 4 > end) {
            return {status: 'no-match'};
          }
          return {
            status: 'match',
            end: close + 4,
            node: {
              type: 'extension',
              plugin: 'notes',
              name: 'note',
              display: 'block',
              data: {body: source.slice(offset + 8, close)},
            },
          };
        },
      },
    ],
  },
  renderers: {note: {render: () => null, toText: (node: {data: {body: string}}) => node.data.body}},
} as never);

const asides = createMarkdownPlugin({
  name: 'asides',
  apiVersion: 1,
  parseKey: 'v1',
  syntax: {
    inline: [
      {
        startsWith: ['{{'],
        maxSpan: 200,
        tokenize({source, offset, end}: {source: string; offset: number; end: number}) {
          const close = source.indexOf('}}', offset + 2);
          if (close < 0 || close + 2 > end) {
            return {status: 'no-match'};
          }
          return {
            status: 'match',
            end: close + 2,
            node: {
              type: 'extension',
              plugin: 'asides',
              name: 'aside',
              display: 'inline',
              data: {text: source.slice(offset + 2, close)},
            },
          };
        },
      },
    ],
  },
  renderers: {aside: {render: () => null, toText: (node: {data: {text: string}}) => node.data.text}},
} as never);

const EXTENSIONS = [mentions, notes, asides].map(createRichTextExtension);

const EXTENSION_CORPUS: ReadonlyArray<string> = [
  'Hi @{ada} and @{grace}.\n',
  '`@{code}` then @{real} and `@{code}` again @{real}.\n',
  '\\@{escaped} and @{real}\n',
  'Adjacent @{a}@{b} nodes.\n',
  '- item @{list}\n- other\n',
  '> quote @{quoted}\n',
  '| a | b |\n| --- | --- |\n| @{cell} | x |\n',
  '[link @{inside}](https://example.com) after\n',
  '*emphasis @{inside}* and **strong**\n',
  ':::note\nBody with **bold**\n:::\n\nAfter @{x}\n',
  '{{see **this**, [that](https://example.com), and - this}} stays one node.\n',
  '```\n@{fenced}\n```\n',
  'Two paragraphs @{one}\n\nand @{two}\n',
  ':::note\nBody\n:::\n\n\n\nAfter @{x}\n',
  'Intro line @{a}\n:::note\nBody\n:::\nAfter line @{b}\n',
  '`@{ada}` then @{ada}.\n',
  '\\@{ada} then @{ada}.\n',
  '[x](https://example.com/@{ada}) then @{ada}.\n',
  'Many @{a} @{a} `@{a}` @{a}\n',
  '*emphasis @{inside} here* and **strong @{s}**, ~~struck @{d}~~, ***both @{b}***.\n',
  '- item\n\n  :::note\n  nested\n  :::\n',
  'Hi @{ada}   and *more*.\n\n{{keep **this** exactly}}\n',
  ':::note\nunclosed\n',
  '@{unclosed and {{also\n',
];

const EXTENSION_INLINE = ['@{a}', '@{bob}', '{{x **y**}}', '{{[l](u)}}', '@{}', '\\@{e}', '`@{c}`'];

function extensionDocument(r: () => number): string {
  const blocks: string[] = [];
  const n = 1 + Math.floor(r() * 5);
  for (let i = 0; i < n; i++) {
    const s = r();
    if (s < 0.2) {
      blocks.push(':::note\n' + inlineText(r).replace(/[^\x20-\x7e]/g, 'x') + '\n:::');
    } else {
      const parts: string[] = [];
      const m = 1 + Math.floor(r() * 4);
      for (let j = 0; j < m; j++) {
        parts.push(r() < 0.5 ? EXTENSION_INLINE[Math.floor(r() * EXTENSION_INLINE.length)] : INLINE[Math.floor(r() * INLINE.length)](r));
      }
      const line = parts.join(r() < 0.7 ? ' ' : '');
      const prefix = ['', '', '- ', '> ', '1. ', '# '][Math.floor(r() * 6)];
      blocks.push(prefix + line);
    }
  }
  return blocks.join(r() < 0.8 ? '\n\n' : '\n') + (r() < 0.7 ? '\n' : '');
}

// ---------------------------------------------------------------------------
// Typing shortcuts (registerMarkdownShortcuts with DEFAULT_TRANSFORMERS)
// ---------------------------------------------------------------------------

/** Types text into an empty paragraph, one character per discrete update
 * ("\n" dispatches KEY_ENTER_COMMAND), as upstream's shortcut tests do; the
 * final state JSON and its export. */
async function typed(text: string): Promise<{state: string; markdown: string}> {
  const editor = createHeadlessEditor({
    namespace: 'rustryx-markdown-shortcuts',
    nodes: [...DEFAULT_NODES],
    onError(error: Error) {
      throw error;
    },
  });
  registerRichText(editor);
  registerMarkdownShortcuts(editor, [...DEFAULT_TRANSFORMERS]);
  editor.update(
    () => {
      const paragraph = $createParagraphNode();
      $getRoot().clear().append(paragraph);
      paragraph.select();
    },
    {discrete: true},
  );
  for (const character of text) {
    if (character === '\n') {
      editor.dispatchCommand(KEY_ENTER_COMMAND, null);
      await Promise.resolve();
      editor.update(() => {}, {discrete: true});
      continue;
    }
    editor.update(
      () => {
        const selection = $getSelection();
        if ($isRangeSelection(selection)) {
          selection.insertText(character);
        }
      },
      {discrete: true},
    );
  }
  await Promise.resolve();
  editor.update(() => {}, {discrete: true});
  return {
    state: JSON.stringify(editor.getEditorState().toJSON()),
    markdown: editor
      .getEditorState()
      .read(() => $exportMarkdownKeepingSource([...DEFAULT_TRANSFORMERS])),
  };
}

const TYPED: ReadonlyArray<string> = [
  '# ', '## Title', '###### six', '   # ', '> ', '> quote', '   > ', '>', '- ', '* item', '+ plus', '1. ', '5. five', '1) paren',
  '- [ ] task', '- [x] done', '[ ] bare', '---', '***', '___', '- - -',
  FENCE, FENCE + ' ', FENCE + 'js\n', FENCE + '\ncode', '~~~ ',
  '**bold**', '__bold__', '*it*', '_it_', '***both***', '~~s~~', '==hi==', BT + 'code' + BT, BT + 'a b' + BT + ' x',
  'a **b** c', 'x*y*z', 'a_b_c', '**a *b* c**', '* not italic *', '** x**', BT + '*a*' + BT + ' *b*',
  '[link](https://e.com)', '[a](b "t")', 'see [x](y) and', '[unclosed](',
  '# Title\n', '# Title\nBody', '> q\nnext', '- a\nb', '1. a\nb', '- [ ] a\nb', FENCE + 'ts\nx = 1',
  'plain\n\nafter', 'a\nb\nc',
];

function randomTyped(r: () => number): string {
  const pieces = ['# ', '> ', '- ', '1. ', '**', '*', '_', '~~', '==', BT, '[a](b)', ' ', 'x', 'word', '\n', '- [ ] ', '---', FENCE];
  let text = '';
  const n = 1 + Math.floor(r() * 8);
  for (let i = 0; i < n; i++) {
    text += pieces[Math.floor(r() * pieces.length)];
  }
  return text;
}

// ---------------------------------------------------------------------------

const corpus = JSON.parse(
  fs.readFileSync(path.join(goldenDir, '..', 'corpus.json'), 'utf8'),
) as Record<string, string>;

async function main(): Promise<void> {
if (probe) {
  for (const markdown of Object.values(corpus).slice(0, 8)) {
    console.log(JSON.stringify(markdown), '=>', normalize(markdownToEditorStateJSON(markdown)));
  }
} else {
  const random = rng(20261128);
  const corpusEntries = Object.entries(corpus).map(([name, markdown]) => run(name, markdown, random, true));
  fs.writeFileSync(path.join(goldenDir, 'corpus.json'), JSON.stringify(corpusEntries, null, 0) + '\n');
  console.log('PROGRESS: corpus ' + corpusEntries.length);
  const generated: Entry[] = [];
  const docs = rng(7);
  for (let i = 0; i < count; i++) {
    generated.push(run('generated-' + i, generateDocument(docs), random, i < 25));
    if (i % 250 === 0) console.log('PROGRESS: ' + i + '/' + count + ' generated');
  }
  fs.writeFileSync(path.join(goldenDir, 'generated.json'), JSON.stringify(generated, null, 0) + '\n');
  const extensionEntries: Entry[] = EXTENSION_CORPUS.map((markdown, i) =>
    run('extension-' + i, markdown, random, true, {extensions: EXTENSIONS}),
  );
  const extensionDocs = rng(64);
  for (let i = 0; i < 300; i++) {
    extensionEntries.push(
      run('extension-generated-' + i, extensionDocument(extensionDocs), random, i < 20, {extensions: EXTENSIONS}),
    );
  }
  // Without the extensions, plugin syntax stays text and exports as written.
  for (const [i, markdown] of EXTENSION_CORPUS.entries()) {
    extensionEntries.push(run('without-extension-' + i, markdown, random, true));
  }
  fs.writeFileSync(path.join(goldenDir, 'extensions.json'), JSON.stringify(extensionEntries, null, 0) + '\n');
  const shortcutDocs = rng(99);
  const typings = [...TYPED, ...Array.from({length: 240}, () => randomTyped(shortcutDocs))];
  const shortcutEntries: Array<Array<string>> = [];
  for (const text of typings) {
    const result = await typed(text);
    shortcutEntries.push([text, result.markdown, hash(result.state)]);
  }
  fs.writeFileSync(path.join(goldenDir, 'shortcuts.json'), JSON.stringify(shortcutEntries, null, 0) + '\n');
  console.log('PROGRESS: done');
}
}

main().catch(error => {
  console.error(error);
  process.exit(1);
});
