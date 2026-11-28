// Generates the golden file for the auto-link plugin's tests
// (../main.rs): scripted and randomized typing and editing in a headless
// Lexical 0.52 editor with @lexical/link's registerAutoLink (what
// @lexical/react's AutoLinkPlugin registers) configured as upstream's
// RichTextEditorAutoLinkPlugin configures it: upstream's DEFAULT_LINK_MATCHERS
// and code blocks excluded. Built and run by build.cjs.

import * as fs from 'fs';
import * as path from 'path';
import {createHeadlessEditor} from '@lexical/headless';
import {
  $createParagraphNode,
  $createRangeSelection,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isNodeSelection,
  $isRangeSelection,
  $isTextNode,
  $setSelection,
  CONTROLLED_TEXT_INSERTION_COMMAND,
  FORMAT_TEXT_COMMAND,
  KEY_DOWN_COMMAND,
  LexicalEditor,
  LexicalNode,
  PASTE_COMMAND,
  REDO_COMMAND,
  UNDO_COMMAND,
} from 'lexical';
import {$createHeadingNode, $createQuoteNode, HeadingNode, QuoteNode, registerRichText} from '@lexical/rich-text';
import {ListItemNode, ListNode, registerList} from '@lexical/list';
import {AutoLinkNode, LinkNode, registerAutoLink, registerLink, TOGGLE_LINK_COMMAND} from '@lexical/link';
import {$createCodeNode, $isCodeNode, CodeHighlightNode, CodeNode} from '@lexical/code';
import {TableCellNode, TableNode, TableRowNode} from '@lexical/table';
import {HorizontalRuleNode} from '@lexical/extension';
import {createEmptyHistoryState, registerHistory} from '@lexical/history';
import {$setBlocksType} from '@lexical/selection';
// Upstream's own matchers.
import {DEFAULT_LINK_MATCHERS} from 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx/packages/richtext/src/RichTextEditorAutoLinkPlugin';

const ch = (n: number) => String.fromCodePoint(n);

(globalThis as any).InputEvent = class InputEvent {};
(globalThis as any).KeyboardEvent = class KeyboardEvent {};
(globalThis as any).DragEvent = class DragEvent {};
class FakeClipboardEvent {
  clipboardData: {getData(m: string): string; setData(m: string, v: string): void; types: string[]; files: unknown[]};
  defaultPrevented = false;
  constructor(data: Record<string, string>) {
    const d = {...data};
    this.clipboardData = {
      getData: (m: string) => d[m] || '',
      setData: (m: string, v: string) => {
        d[m] = v;
      },
      types: Object.keys(d),
      files: [],
    };
  }
  preventDefault() {
    this.defaultPrevented = true;
  }
}
(globalThis as any).ClipboardEvent = FakeClipboardEvent;

const OUT = process.env.GOLDEN_OUT || path.join(__dirname, '..', 'golden.json');

// The same emulation of Selection.modify for deletion as the engine's
// harness (../../lexical/harness/harness.ts).
// --- Model emulation of Selection.modify for deletion -------------------

const graphemeSeg = new Intl.Segmenter('en', {granularity: 'grapheme'});
function graphemeStep(text: string, offset: number, backward: boolean): number {
  const segs = [...graphemeSeg.segment(text)];
  if (backward) {
    let t = 0;
    for (const s of segs) {
      if (s.index < offset) {
        t = s.index;
      } else {
        break;
      }
    }
    return offset === 0 ? 0 : t;
  }
  for (const s of segs) {
    const end = s.index + s.segment.length;
    if (end > offset) {
      return end;
    }
  }
  return text.length;
}
function textBlock(node: LexicalNode): LexicalNode | null {
  let n: LexicalNode | null = node;
  while (n) {
    if ($isElementNode(n) && !n.isInline()) {
      return n;
    }
    n = n.getParent();
  }
  return null;
}
function blockLeaves(block: any): LexicalNode[] {
  const out: LexicalNode[] = [];
  const stack = [...block.getChildren()].reverse();
  while (stack.length) {
    const n = stack.pop();
    if ($isElementNode(n) && n.isInline()) {
      stack.push(...[...n.getChildren()].reverse());
    } else if (!$isElementNode(n)) {
      out.push(n);
    }
  }
  return out;
}
type P = {key: string; offset: number; type: 'text' | 'element'};
function blockVertical(point: any, backward: boolean): P | null {
  const block: any = textBlock(point.getNode());
  if (!block) {
    return null;
  }
  let sib = backward ? block.getPreviousSibling() : block.getNextSibling();
  while (sib) {
    if ($isElementNode(sib)) {
      const d: any = backward ? sib.getLastDescendant() : sib.getFirstDescendant();
      if ($isTextNode(d)) {
        return {key: d.getKey(), offset: backward ? d.getTextContentSize() : 0, type: 'text'};
      }
      return {key: sib.getKey(), offset: backward ? sib.getChildrenSize() : 0, type: 'element'};
    }
    sib = backward ? sib.getPreviousSibling() : sib.getNextSibling();
  }
  return null;
}
function stepCharacter(focus: any, backward: boolean): P | null {
  if (focus.type === 'text') {
    const node = focus.getNode();
    const len = node.getTextContentSize();
    if ((backward && focus.offset > 0) || (!backward && focus.offset < len)) {
      return {key: focus.key, offset: graphemeStep(node.getTextContent(), focus.offset, backward), type: 'text'};
    }
  }
  const block: any = textBlock(focus.getNode());
  if (!block) {
    return null;
  }
  const ls = blockLeaves(block);
  const i = focus.type === 'text' ? ls.findIndex(n => n.getKey() === focus.key) : -1;
  if (i >= 0) {
    const j = backward ? i - 1 : i + 1;
    if (j >= 0 && j < ls.length) {
      const n: any = ls[j];
      if ($isTextNode(n)) {
        const t = n.getTextContent();
        return {key: n.getKey(), offset: backward ? graphemeStep(t, t.length, true) : graphemeStep(t, 0, false), type: 'text'};
      }
      const p = n.getParentOrThrow();
      const idx = n.getIndexWithinParent();
      return {key: p.getKey(), offset: backward ? idx : idx + 1, type: 'element'};
    }
  }
  const v = blockVertical(focus, backward);
  if (v) {
    return v;
  }
  let sib = backward ? block.getPreviousSibling() : block.getNextSibling();
  while (sib) {
    if ($isElementNode(sib)) {
      return {key: sib.getKey(), offset: backward ? sib.getChildrenSize() : 0, type: 'element'};
    }
    sib = backward ? sib.getPreviousSibling() : sib.getNextSibling();
  }
  return null;
}
function prevCharLen(text: string): number {
  if (text.length === 0) {
    return 0;
  }
  const c = text.codePointAt(text.length - 1)!;
  return c >= 0xdc00 && c <= 0xdfff && text.length > 1 ? 2 : 1;
}
(globalThis as any).__extendForDeletion = (selection: any, isBackward: boolean, granularity: string) => {
  if ((globalThis as any).__trace) {
    console.log('extend called', JSON.stringify([selection.anchor.key, selection.anchor.offset, selection.anchor.type]));
  }
  const anchor = selection.anchor;
  const wasCollapsed = selection.isCollapsed();
  const anchorNode = anchor.getNode();
  if (wasCollapsed && granularity === 'character' && anchor.type === 'text' && $isTextNode(anchorNode) && anchorNode.isUnmergeable()) {
    const boundary = isBackward ? 0 : anchorNode.getTextContentSize();
    if (anchor.offset === boundary) {
      const sibling: any = isBackward ? anchorNode.getPreviousSibling() : anchorNode.getNextSibling();
      if ($isTextNode(sibling)) {
        const t = sibling.getTextContent();
        const off = isBackward ? t.length - prevCharLen(t) : Math.min(1, t.length);
        selection.focus.set(sibling.getKey(), off, 'text');
        selection.dirty = true;
        return;
      }
    }
  }
  if (wasCollapsed && granularity === 'character' && anchor.type === 'text') {
    const edge = isBackward ? 0 : anchorNode.getTextContentSize();
    if (anchor.offset !== edge) {
      const c = graphemeStep(anchorNode.getTextContent(), anchor.offset, isBackward);
      if (c !== anchor.offset) {
        selection.focus.set(anchor.key, c, 'text');
        selection.dirty = true;
      }
      return;
    }
  }
  if (granularity !== 'character') {
    throw new Error('word and line deletion are not emulated');
  }
  const target = stepCharacter(selection.focus, isBackward);
  if (target) {
    selection.focus.set(target.key, target.offset, target.type);
  }
};


// --- Editor ---------------------------------------------------------------

const NODES = [HeadingNode, QuoteNode, ListNode, ListItemNode, LinkNode, AutoLinkNode, CodeNode, CodeHighlightNode, TableNode, TableRowNode, TableCellNode, HorizontalRuleNode];

interface Harness {
  editor: LexicalEditor;
  clock: {t: number};
  errors: string[];
  changes: Array<[string | null, string | null]>;
}

function makeEditor(): Harness {
  const errors: string[] = [];
  const changes: Array<[string | null, string | null]> = [];
  const editor = createHeadlessEditor({
    namespace: 'autolink',
    nodes: NODES,
    onError: (e: Error) => {
      if (process.env.DEBUG) {
        console.log(e && e.stack);
      }
      errors.push(String(e && e.message));
    },
  });
  const clock = {t: 1000};
  registerRichText(editor);
  registerList(editor);
  const plain = (v: unknown) => ({peek: () => v, value: v});
  registerLink(editor, {attributes: plain(undefined), validateUrl: plain(undefined)} as any);
  const history = createEmptyHistoryState();
  (editor as any).__history = history;
  registerHistory(editor, history, 1000, () => clock.t);
  // RichTextEditorAutoLinkPlugin: AutoLinkPlugin({matchers, onChange,
  // excludeParents: [$isCodeNode]}).
  registerAutoLink(editor, {
    changeHandlers: [(url, prev) => changes.push([url, prev])],
    excludeParents: [$isCodeNode],
    matchers: DEFAULT_LINK_MATCHERS,
  });
  return {changes, clock, editor, errors};
}

function pathOf(node: LexicalNode): number[] {
  const p: number[] = [];
  let n: LexicalNode | null = node;
  while (n !== null && n.getParent() !== null) {
    p.unshift(n.getIndexWithinParent());
    n = n.getParent();
  }
  return p;
}
function nodeAt(p: number[]): LexicalNode {
  let n: any = $getRoot();
  for (const i of p) {
    n = n.getChildAtIndex(i);
    if (!n) {
      throw new Error('bad path ' + JSON.stringify(p));
    }
  }
  return n;
}
function selectionString(editor: LexicalEditor): string {
  return editor.getEditorState().read(() => {
    const s = $getSelection();
    if (s === null) {
      return 'null';
    }
    if ($isRangeSelection(s)) {
      const pt = (x: any) => [...pathOf(x.getNode()), x.offset, x.type];
      return JSON.stringify({t: 'range', a: pt(s.anchor), f: pt(s.focus), fmt: s.format, st: s.style});
    }
    if ($isNodeSelection(s)) {
      return JSON.stringify({t: 'node', n: s.getNodes().map(pathOf)});
    }
    return JSON.stringify({t: 'other'});
  });
}
function snapshot(h: Harness): string {
  const changes = JSON.stringify(h.changes);
  h.changes.length = 0;
  return JSON.stringify(h.editor.getEditorState().toJSON()) + '\n' + selectionString(h.editor) + '\n' + changes;
}
function fnv(s: string): number {
  let x = 0x811c9dc5;
  for (const b of Buffer.from(s, 'utf8')) {
    x ^= b;
    x = Math.imul(x, 0x01000193) >>> 0;
  }
  return x >>> 0;
}
function keyEvent(o: any) {
  return {
    altKey: !!o.alt,
    code: '',
    ctrlKey: !!o.ctrl,
    defaultPrevented: false,
    key: o.key,
    metaKey: !!o.meta,
    preventDefault() {
      this.defaultPrevented = true;
    },
    repeat: false,
    shiftKey: !!o.shift,
    stopPropagation() {},
    target: null,
  };
}

type Op = any;

function run(h: Harness, op: Op): void {
  const {editor} = h;
  switch (op.op) {
    case 'init':
      editor.setEditorState(editor.parseEditorState(op.json));
      // What a mounted plugin sees: the imported state's text transformed.
      editor.update(() => undefined, {discrete: true});
      break;
    case 'select':
      editor.update(
        () => {
          const a: any = nodeAt(op.a.slice(0, -2));
          const f: any = nodeAt(op.f.slice(0, -2));
          const sel = $createRangeSelection();
          sel.anchor.set(a.getKey(), op.a[op.a.length - 2], op.a[op.a.length - 1]);
          sel.focus.set(f.getKey(), op.f[op.f.length - 2], op.f[op.f.length - 1]);
          $setSelection(sel);
        },
        {discrete: true},
      );
      break;
    case 'text':
      editor.dispatchCommand(CONTROLLED_TEXT_INSERTION_COMMAND, op.v);
      break;
    case 'key':
      editor.dispatchCommand(KEY_DOWN_COMMAND, keyEvent(op) as any);
      break;
    case 'format':
      editor.dispatchCommand(FORMAT_TEXT_COMMAND, op.v);
      break;
    case 'link':
      editor.dispatchCommand(TOGGLE_LINK_COMMAND, op.v);
      break;
    case 'undo':
      editor.dispatchCommand(UNDO_COMMAND, undefined);
      break;
    case 'redo':
      editor.dispatchCommand(REDO_COMMAND, undefined);
      break;
    case 'tick':
      h.clock.t += op.ms;
      break;
    case 'blocks':
      editor.update(() => {
        const sel = $getSelection();
        $setBlocksType(sel, () =>
          op.v === 'paragraph' ? $createParagraphNode() : op.v === 'quote' ? $createQuoteNode() : op.v === 'code' ? $createCodeNode() : $createHeadingNode(op.v),
        );
      });
      break;
    case 'paste':
      editor.dispatchCommand(PASTE_COMMAND, new FakeClipboardEvent(op.data) as any);
      break;
    default:
      throw new Error('unknown op ' + op.op);
  }
  editor.read(() => {});
}

// --- Random documents and operations -----------------------------------

function rng(seed: number) {
  let a = seed >>> 0;
  const next = () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  return {
    int: (n: number) => Math.floor(next() * n),
    pick: <T>(xs: T[]): T => xs[Math.floor(next() * xs.length)],
    chance: (p: number) => next() < p,
  };
}
type R = ReturnType<typeof rng>;
const URLS = [
  'https://example.com',
  'http://example.com/a?b=c&d=e#f',
  'https://www.example.org/path_(x)',
  'www.test.co',
  'https://sub.domain.io:8080/x',
  'example.com',
  'https://a.b',
  'https://en.wikipedia.org/wiki/Fish_(disambiguation)',
  'http://localhost:3000',
  'https://x.com/' + ch(0xe9),
  'https://' + ch(0x4f8b) + ch(0x3048) + '.jp/' + ch(0x30d1),
  'ftp://files.net',
  'javascript:alert(1)',
  'https://',
  'www.',
  'https://example.com.',
  'https://ex-ample.com/~u/%20x+y=1',
  'HTTPS://CAPS.COM',
];
const EMAILS = ['a@b.com', 'first.last+tag@sub.example.co.uk', '"john doe"@example.com', 'user@[192.168.0.1]', 'x@y', 'bad`x.com', 'mailto:z@w.io', ch(0xe9) + '@' + ch(0xfc) + '.de'];
const WORDS = ['see', 'visit', 'hello', ch(0xe9), ch(0x65e5) + ch(0x672c), ch(0x1f600), 'x', '(', ')', '[', ']', '"', 'a.b', 'foo.bar', '.com', '.org', 'co', 'm'];
const SEPS = [' ', ' ', ' ', '.', ',', ';', ch(0xa0), ch(0x3000), ch(0xfeff), '!', '-', ''];
function piece(r: R): string {
  const k = r.int(10);
  return k < 4 ? r.pick(URLS) : k < 6 ? r.pick(EMAILS) : r.pick(WORDS);
}
function rText(r: R): string {
  let s = piece(r);
  while (r.chance(0.5)) {
    s += r.pick(SEPS) + piece(r);
  }
  return s;
}
function textJSON(r: R, text: string): any {
  return {detail: 0, format: r.chance(0.2) ? r.pick([1, 2, 16]) : 0, mode: 'normal', style: '', text, type: 'text', version: 1};
}
function el(type: string, children: any[], extra: any = {}): any {
  return {children, direction: null, format: '', indent: 0, type, version: 1, ...extra};
}
function inlinesJSON(r: R): any[] {
  const out: any[] = [];
  const n = r.int(3) + 1;
  for (let i = 0; i < n; i++) {
    const k = r.int(10);
    if (k < 7) {
      out.push(textJSON(r, rText(r)));
    } else if (k === 7) {
      out.push({type: 'linebreak', version: 1});
    } else if (k === 8) {
      out.push({children: [textJSON(r, r.pick(URLS))], direction: null, format: '', indent: 0, rel: null, target: null, title: null, type: 'link', url: 'https://m.io', version: 1});
    } else {
      const u = r.pick(URLS);
      out.push({children: [textJSON(r, u)], direction: null, format: '', indent: 0, isUnlinked: r.chance(0.3), rel: null, target: null, title: null, type: 'autolink', url: u, version: 1});
    }
  }
  return out;
}
function blockJSON(r: R): any {
  const k = r.int(10);
  if (k < 6) {
    return el('paragraph', inlinesJSON(r), {textFormat: 0, textStyle: ''});
  }
  if (k === 6) {
    return el('heading', inlinesJSON(r), {tag: 'h2'});
  }
  if (k === 7) {
    return el('quote', inlinesJSON(r));
  }
  if (k === 8) {
    return el('list', [el('listitem', inlinesJSON(r), {value: 1}), el('listitem', inlinesJSON(r), {value: 2})], {listType: 'bullet', start: 1, tag: 'ul'});
  }
  return el('code', [{detail: 0, format: 0, mode: 'normal', style: '', text: 'curl ' + r.pick(URLS) + ' ', type: 'code-highlight', version: 1}], {language: 'sh'});
}
function docJSON(r: R): any {
  const blocks: any[] = [];
  const n = r.int(3) + 1;
  for (let i = 0; i < n; i++) {
    blocks.push(blockJSON(r));
  }
  return {root: el('root', blocks)};
}

function collectPoints(editor: LexicalEditor): any[] {
  return editor.getEditorState().read(() => {
    const pts: any[] = [];
    const visit = (n: any) => {
      if ($isTextNode(n)) {
        const t = n.getTextContent();
        for (let i = 0; i <= t.length; i++) {
          const c = t.charCodeAt(i - 1);
          if (i > 0 && c >= 0xd800 && c <= 0xdbff) {
            continue;
          }
          pts.push([...pathOf(n), i, 'text']);
        }
      } else if ($isElementNode(n)) {
        for (let i = 0; i <= n.getChildrenSize(); i++) {
          pts.push([...pathOf(n), i, 'element']);
        }
        for (const c of n.getChildren()) {
          visit(c);
        }
      }
    };
    for (const c of $getRoot().getChildren()) {
      visit(c);
    }
    return pts;
  });
}

function randomOps(r: R, h: Harness): Op[] {
  const k = r.int(100);
  if (k < 18) {
    const pts = collectPoints(h.editor);
    if (pts.length === 0) {
      return [{op: 'tick', ms: 10}];
    }
    const a = r.pick(pts);
    const f = r.chance(0.7) ? a : r.pick(pts);
    return [{a, f, op: 'select'}];
  }
  if (k < 40) {
    // Typing, one character at a time.
    const s = r.chance(0.5) ? piece(r) + r.pick(SEPS) : r.pick(SEPS) + piece(r);
    return [...s].map(c => ({op: 'text', v: c}));
  }
  if (k < 48) {
    return [{op: 'text', v: rText(r)}];
  }
  if (k < 60) {
    return [{key: 'Backspace', op: 'key'}];
  }
  if (k < 66) {
    return [{key: 'Delete', op: 'key'}];
  }
  if (k < 72) {
    return [{key: 'Enter', op: 'key', shift: r.chance(0.4)}];
  }
  if (k < 78) {
    return [{op: 'format', v: r.pick(['bold', 'italic', 'code'])}];
  }
  if (k < 84) {
    return [{op: 'link', v: r.chance(0.7) ? null : 'https://manual.io'}];
  }
  if (k < 87) {
    return [{op: 'blocks', v: r.pick(['paragraph', 'h1', 'quote', 'code'])}];
  }
  if (k < 91) {
    return [{op: r.pick(['undo', 'redo'])}];
  }
  if (k < 94) {
    return [{ms: r.pick([10, 2000]), op: 'tick'}];
  }
  return [{data: {'text/plain': rText(r)}, op: 'paste'}];
}

interface Case {
  name: string;
  ops: Op[];
  h: number[];
  json?: string[];
}

function hasLoneSurrogate(editor: LexicalEditor): boolean {
  return editor.getEditorState().read(() => {
    for (const node of $getRoot().getAllTextNodes()) {
      const t = node.getTextContent();
      for (let i = 0; i < t.length; i++) {
        const c = t.charCodeAt(i);
        if (c >= 0xd800 && c <= 0xdbff) {
          const d = t.charCodeAt(i + 1);
          if (!(d >= 0xdc00 && d <= 0xdfff)) {
            return true;
          }
          i++;
        } else if (c >= 0xdc00 && c <= 0xdfff) {
          return true;
        }
      }
    }
    return false;
  });
}
function replay(ops: Op[]): Harness {
  const h = makeEditor();
  for (const op of ops) {
    run(h, op);
  }
  h.changes.length = 0;
  return h;
}
const FULL = process.env.FULL === '1';
function record(name: string, ops: Op[]): Case {
  const h = makeEditor();
  const hashes: number[] = [];
  const full: string[] = [];
  for (const op of ops) {
    run(h, op);
    const s = snapshot(h);
    hashes.push(fnv(s));
    full.push(s);
  }
  if (h.errors.length) {
    throw new Error(name + ': ' + h.errors.join('; '));
  }
  return {final: FULL ? full[full.length - 1] : undefined, h: hashes, json: FULL ? full : undefined, name, ops} as any;
}
function randomCase(seed: number, steps: number): Case {
  const r = rng(seed);
  const ops: Op[] = [{json: docJSON(r), op: 'init'}];
  let h = replay(ops);
  for (let i = 0; i < steps; i++) {
    const batch = randomOps(r, h);
    const before = h.errors.length;
    try {
      batch.forEach(op => run(h, op));
    } catch (e) {
      h.errors.push(String(e));
    }
    if (hasLoneSurrogate(h.editor)) {
      h.errors.push('lone surrogate');
    }
    if (h.errors.length > before) {
      h = replay(ops);
      continue;
    }
    ops.push(...batch);
    h.changes.length = 0;
  }
  return record('random-' + seed, ops);
}

const p = (txt: string) => el('paragraph', txt === '' ? [] : [{detail: 0, format: 0, mode: 'normal', style: '', text: txt, type: 'text', version: 1}], {textFormat: 0, textStyle: ''});
const doc = (...blocks: any[]) => ({root: el('root', blocks)});
const typed = (s: string) => [...s].map(c => ({op: 'text', v: c}));
if (process.env.DEBUG_SEED) {
  const c = randomCase(Number(process.env.DEBUG_SEED), 14);
  const h = makeEditor();
  c.ops.forEach((op, i) => {
    run(h, op);
    const hs = (h.editor as any).__history;
    console.log(i, JSON.stringify(op).slice(0, 60), 'undo', hs.undoStack.length, 'redo', hs.redoStack.length);
  });
  process.exit(0);
}
const scripted: Case[] = [
  // RichTextEditor.test.tsx: a typed URL followed by a separator links.
  record('typed-url', [{json: doc(p('')), op: 'init'}, {a: [0, 0, 'element'], f: [0, 0, 'element'], op: 'select'}, ...typed('visit https://example.com today')]),
  record('typed-email', [{json: doc(p('')), op: 'init'}, {a: [0, 0, 'element'], f: [0, 0, 'element'], op: 'select'}, ...typed('mail a@b.com.')]),
  // RichTextEditorAutoLinkPlugin.test.tsx: text on load links, except in code.
  record('imported', [{json: doc(p('See https://example.com today.')), op: 'init'}]),
  record('imported-code', [{json: doc(el('code', [{detail: 0, format: 0, mode: 'normal', style: '', text: 'curl https://example.com/api', type: 'code-highlight', version: 1}], {language: 'sh'})), op: 'init'}]),
  record('edit-inside', [{json: doc(p('go https://example.com now')), op: 'init'}, {a: [0, 1, 0, 10, 'text'], f: [0, 1, 0, 10, 'text'], op: 'select'}, ...typed('x'), {key: 'Backspace', op: 'key'}, {key: 'Backspace', op: 'key'}]),
  record('extend-tld', [{json: doc(p('https://example.co')), op: 'init'}, {a: [0, 0, 0, 18, 'text'], f: [0, 0, 0, 18, 'text'], op: 'select'}, ...typed('m.au/x y')]),
  record('neighbour-breaks', [{json: doc(p('https://example.com')), op: 'init'}, {a: [0, 0, 0, 0, 'text'], f: [0, 0, 0, 0, 'text'], op: 'select'}, ...typed('x'), {key: 'Backspace', op: 'key'}]),
  record('unlink-toggle', [{json: doc(p('a https://example.com b')), op: 'init'}, {a: [0, 1, 0, 2, 'text'], f: [0, 1, 0, 6, 'text'], op: 'select'}, {op: 'link', v: null}, {op: 'link', v: null}]),
  record('bold-mid-url', [{json: doc(p('a https://example.com/path b')), op: 'init'}, {a: [0, 1, 0, 8, 'text'], f: [0, 1, 0, 12, 'text'], op: 'select'}, {op: 'format', v: 'bold'}]),
  record('paste-urls', [{json: doc(p('')), op: 'init'}, {a: [0, 0, 'element'], f: [0, 0, 'element'], op: 'select'}, {data: {'text/plain': 'one https://a.io two www.b.org, three c@d.com'}, op: 'paste'}]),
  record('paste-into-code', [{json: doc(el('code', [{detail: 0, format: 0, mode: 'normal', style: '', text: 'const x = 1;', type: 'code-highlight', version: 1}], {language: 'ts'})), op: 'init'}, {a: [0, 0, 12, 'text'], f: [0, 0, 12, 'text'], op: 'select'}, {data: {'text/plain': ' See https://example.com'}, op: 'paste'}]),
  record('markdown-source', [{json: doc(p('Status at https://example.com/status today.'), el('list', [el('listitem', [{detail: 0, format: 0, mode: 'normal', style: '', text: 'item', type: 'text', version: 1}], {value: 1})], {listType: 'bullet', start: 1, tag: 'ul'})), op: 'init'}]),
];
const random: Case[] = [];
const N = Number(process.env.CASES || 600);
for (let seed = 1; seed <= N; seed++) {
  random.push(randomCase(seed, 14));
  if (seed % 250 === 0) {
    console.log('PROGRESS: ' + seed + '/' + N + ' random auto-link cases');
  }
}
fs.writeFileSync(OUT, JSON.stringify({cases: [...scripted, ...random]}) + '\n');
console.log('wrote', OUT, scripted.length + random.length, 'cases');
