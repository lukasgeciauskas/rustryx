// Generates the golden files for the Rust engine's tests: scripted and
// randomized operation sequences run in a headless Lexical 0.52 editor with
// the nodes and plugins upstream's editor uses. Built and run by build.cjs.
// Set FULL=1 to record the full JSON after every step (for debugging).

import * as fs from 'fs';
import * as path from 'path';
import {createHeadlessEditor} from '@lexical/headless';
import {
  $createLineBreakNode,
  $createParagraphNode,
  $createRangeSelection,
  $createTextNode,
  $getNodeByKey,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isNodeSelection,
  $isRangeSelection,
  $isTextNode,
  $setSelection,
  COMMAND_PRIORITY_EDITOR,
  CONTROLLED_TEXT_INSERTION_COMMAND,
  FORMAT_ELEMENT_COMMAND,
  FORMAT_TEXT_COMMAND,
  INDENT_CONTENT_COMMAND,
  INSERT_TAB_COMMAND,
  KEY_DOWN_COMMAND,
  LexicalEditor,
  LexicalNode,
  OUTDENT_CONTENT_COMMAND,
  PASTE_COMMAND,
  REDO_COMMAND,
  UNDO_COMMAND,
} from 'lexical';
import {
  $createHeadingNode,
  $createQuoteNode,
  HeadingNode,
  QuoteNode,
  registerRichText,
} from '@lexical/rich-text';
import {
  INSERT_ORDERED_LIST_COMMAND,
  INSERT_UNORDERED_LIST_COMMAND,
  ListItemNode,
  ListNode,
  REMOVE_LIST_COMMAND,
  registerList,
} from '@lexical/list';
import {AutoLinkNode, LinkNode, registerLink, TOGGLE_LINK_COMMAND} from '@lexical/link';
import {$createCodeNode, CodeHighlightNode, CodeNode} from '@lexical/code';
import {
  $deleteTableColumnAtSelection,
  $deleteTableRowAtSelection,
  $insertTableColumnAtSelection,
  $insertTableRowAtSelection,
  INSERT_TABLE_COMMAND,
  registerTableCellUnmergeTransform,
  registerTablePlugin,
  setScrollableTablesActive,
  TableCellNode,
  TableNode,
  TableRowNode,
} from '@lexical/table';
import {$createHorizontalRuleNode, HorizontalRuleNode, INSERT_HORIZONTAL_RULE_COMMAND, registerTabIndentation} from '@lexical/extension';
import {$insertNodeToNearestRoot} from '@lexical/utils';
import {createEmptyHistoryState, registerHistory} from '@lexical/history';
import {$setBlocksType} from '@lexical/selection';
import {$generateJSONFromSelectedNodes} from '@lexical/clipboard';
import {$generateHtmlFromNodes} from '@lexical/html';

// Browser classes the packages compare against.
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

const FULL = process.env.FULL === '1';
const GOLDEN = process.env.GOLDEN_DIR || path.join(__dirname, '..', 'golden');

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

const NODES = [
  HeadingNode,
  QuoteNode,
  ListNode,
  ListItemNode,
  LinkNode,
  AutoLinkNode,
  CodeNode,
  CodeHighlightNode,
  TableNode,
  TableRowNode,
  TableCellNode,
  HorizontalRuleNode,
];

interface Harness {
  editor: LexicalEditor;
  clock: {t: number};
  errors: string[];
  clipboard: Record<string, string> | null;
}

function makeEditor(): Harness {
  const errors: string[] = [];
  const editor = createHeadlessEditor({
    namespace: 'harness',
    nodes: NODES,
    onError: (e: Error) => {
      errors.push(String(e && e.message));
    },
  });
  const clock = {t: 1000};
  registerRichText(editor);
  registerList(editor);
  const plain = (v: unknown) => ({peek: () => v, value: v});
  registerLink(editor, {attributes: plain(undefined), validateUrl: plain(undefined)} as any);
  registerHistory(editor, createEmptyHistoryState(), 1000, () => clock.t);
  // TabIndentationPlugin.
  registerTabIndentation(editor);
  // TablePlugin with upstream's options (hasCellMerge=false,
  // hasCellBackgroundColor=false, hasHorizontalScroll); its DOM selection
  // observer is left out.
  registerTablePlugin(editor);
  setScrollableTablesActive(editor, true);
  registerTableCellUnmergeTransform(editor);
  editor.registerNodeTransform(TableCellNode, node => {
    if (node.getBackgroundColor() !== null) {
      node.setBackgroundColor(null);
    }
  });
  // HorizontalRuleExtension's insert command.
  editor.registerCommand(
    INSERT_HORIZONTAL_RULE_COMMAND,
    () => {
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) {
        return false;
      }
      if (selection.focus.getNode() !== null) {
        $insertNodeToNearestRoot($createHorizontalRuleNode());
      }
      return true;
    },
    COMMAND_PRIORITY_EDITOR,
  );
  return {clipboard: null, clock, editor, errors};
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
  return JSON.stringify(h.editor.getEditorState().toJSON()) + '\n' + selectionString(h.editor);
}
function fnv(s: string): number {
  let h = 0x811c9dc5;
  for (const b of Buffer.from(s, 'utf8')) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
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
    case 'init': {
      const st = editor.parseEditorState(op.json);
      editor.setEditorState(st);
      break;
    }
    case 'select':
      editor.update(
        () => {
          const a: any = nodeAt(op.a.slice(0, -2));
          const f: any = nodeAt(op.f.slice(0, -2));
          const sel = $createRangeSelection();
          sel.anchor.set(a.getKey(), op.a[op.a.length - 2], op.a[op.a.length - 1]);
          sel.focus.set(f.getKey(), op.f[op.f.length - 2], op.f[op.f.length - 1]);
          if (op.fmt !== undefined) {
            sel.format = op.fmt;
          }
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
    case 'align':
      editor.dispatchCommand(FORMAT_ELEMENT_COMMAND, op.v);
      break;
    case 'indent':
      editor.dispatchCommand(INDENT_CONTENT_COMMAND, undefined);
      break;
    case 'outdent':
      editor.dispatchCommand(OUTDENT_CONTENT_COMMAND, undefined);
      break;
    case 'tab':
      editor.dispatchCommand(INSERT_TAB_COMMAND, undefined);
      break;
    case 'list':
      editor.dispatchCommand(
        op.v === 'number' ? INSERT_ORDERED_LIST_COMMAND : op.v === 'bullet' ? INSERT_UNORDERED_LIST_COMMAND : REMOVE_LIST_COMMAND,
        undefined,
      );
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
    case 'table':
      editor.dispatchCommand(INSERT_TABLE_COMMAND, {columns: String(op.cols), includeHeaders: op.headers, rows: String(op.rows)});
      break;
    case 'tableEdit':
      editor.update(() => {
        if (op.v === 'rowAfter' || op.v === 'rowBefore') {
          $insertTableRowAtSelection(op.v === 'rowAfter');
        } else if (op.v === 'colAfter' || op.v === 'colBefore') {
          $insertTableColumnAtSelection(op.v === 'colAfter');
        } else if (op.v === 'delRow') {
          $deleteTableRowAtSelection();
        } else {
          $deleteTableColumnAtSelection();
        }
      });
      break;
    case 'hr':
      editor.dispatchCommand(INSERT_HORIZONTAL_RULE_COMMAND, undefined);
      break;
    case 'blocks':
      editor.update(() => {
        const sel = $getSelection();
        $setBlocksType(sel, () =>
          op.v === 'paragraph'
            ? $createParagraphNode()
            : op.v === 'quote'
              ? $createQuoteNode()
              : op.v === 'code'
                ? $createCodeNode()
                : $createHeadingNode(op.v),
        );
      });
      break;
    case 'copy':
      editor.getEditorState().read(
        () => {
          const sel = $getSelection();
          h.clipboard = {
            'application/x-lexical-editor': JSON.stringify($generateJSONFromSelectedNodes(editor, sel)),
            'text/plain': sel ? sel.getTextContent() : '',
          };
        },
        {editor},
      );
      break;
    case 'paste':
      editor.dispatchCommand(PASTE_COMMAND, new FakeClipboardEvent(op.data || h.clipboard || {}) as any);
      break;
    default:
      throw new Error('unknown op ' + op.op);
  }
  // Commit what a microtask would.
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
const WORDS = ['a', 'b', 'hello', 'world', 'x y', 'é', 'é', 'ab', ' ', 'foo bar', 'Z', '\u{1F600}', '12'];
function rText(r: R): string {
  let s = r.pick(WORDS);
  while (r.chance(0.3)) {
    s += r.pick(WORDS);
  }
  return s;
}
function textJSON(r: R, text: string): any {
  return {detail: 0, format: r.chance(0.3) ? r.pick([1, 2, 3, 8, 16]) : 0, mode: 'normal', style: r.chance(0.1) ? 'color: red;' : '', text, type: 'text', version: 1};
}
function inlinesJSON(r: R, n: number): any[] {
  const out: any[] = [];
  for (let i = 0; i < n; i++) {
    const k = r.int(10);
    if (k < 6) {
      out.push(textJSON(r, rText(r)));
    } else if (k === 6) {
      out.push({type: 'linebreak', version: 1});
    } else if (k === 7) {
      out.push({detail: 2, format: 0, mode: 'normal', style: '', text: '\t', type: 'tab', version: 1});
    } else {
      out.push({children: [textJSON(r, rText(r))], direction: null, format: '', indent: 0, rel: null, target: null, title: null, type: 'link', url: 'https://' + r.pick(['a.com', 'b.org']), version: 1});
    }
  }
  return out;
}
function el(type: string, children: any[], extra: any = {}): any {
  return {children, direction: null, format: '', indent: 0, type, version: 1, ...extra};
}
function blockJSON(r: R, depth = 0): any {
  const k = r.int(depth > 0 ? 6 : 9);
  const n = r.int(3) + (r.chance(0.2) ? 0 : 1);
  switch (k) {
    case 0:
    case 1:
    case 2:
      return el('paragraph', inlinesJSON(r, n), {textFormat: 0, textStyle: ''});
    case 3:
      return el('heading', inlinesJSON(r, n), {tag: r.pick(['h1', 'h2', 'h3'])});
    case 4:
      return el('quote', inlinesJSON(r, n));
    case 5: {
      const items: any[] = [];
      const lt = r.pick(['number', 'bullet', 'check']);
      for (let i = 0; i < r.int(3) + 1; i++) {
        if (i > 0 && r.chance(0.2) && depth < 2) {
          items.push(el('listitem', [el('list', [el('listitem', inlinesJSON(r, 1), {value: 1})], {listType: lt, start: 1, tag: lt === 'number' ? 'ol' : 'ul'})], {value: 1}));
        } else {
          items.push(el('listitem', inlinesJSON(r, r.int(2) + 1), lt === 'check' ? {checked: r.chance(0.5), value: i + 1} : {value: i + 1}));
        }
      }
      return el('list', items, {listType: lt, start: 1, tag: lt === 'number' ? 'ol' : 'ul'});
    }
    case 6: {
      const kids: any[] = [];
      for (let i = 0; i < r.int(3) + 1; i++) {
        if (i > 0) {
          kids.push({type: 'linebreak', version: 1});
        }
        kids.push({detail: 0, format: 0, highlightType: r.chance(0.5) ? 'keyword' : undefined, mode: 'normal', style: '', text: r.pick(['let x', 'fn()', '  y', 'a']), type: 'code-highlight', version: 1});
      }
      return el('code', kids, r.chance(0.5) ? {language: 'js'} : {});
    }
    case 7:
      return r.chance(0.5) ? {type: 'horizontalrule', version: 1} : tableJSON(r);
    default:
      return el('paragraph', [], {textFormat: 0, textStyle: ''});
  }
}
function tableJSON(r: R): any {
  const rows: any[] = [];
  const nr = r.int(3) + 1;
  const nc = r.int(3) + 1;
  for (let i = 0; i < nr; i++) {
    const cells: any[] = [];
    for (let j = 0; j < nc; j++) {
      cells.push(el('tablecell', [el('paragraph', r.chance(0.7) ? inlinesJSON(r, 1) : [], {textFormat: 0, textStyle: ''})], {backgroundColor: null, colSpan: 1, headerState: i === 0 ? 1 : 0, rowSpan: 1}));
    }
    rows.push(el('tablerow', cells));
  }
  return el('table', rows);
}
function docJSON(r: R): any {
  const blocks: any[] = [];
  const n = r.int(4) + 1;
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

function randomOp(r: R, h: Harness): Op {
  const k = r.int(100);
  if (k < 20) {
    const pts = collectPoints(h.editor);
    if (pts.length === 0) {
      return {op: 'tick', ms: 10};
    }
    const a = r.pick(pts);
    const f = r.chance(0.5) ? a : r.pick(pts);
    return {a, f, op: 'select'};
  }
  if (k < 35) {
    return {op: 'text', v: rText(r)};
  }
  if (k < 47) {
    return {key: 'Backspace', op: 'key'};
  }
  if (k < 53) {
    return {key: 'Delete', op: 'key'};
  }
  if (k < 61) {
    return {key: 'Enter', op: 'key', shift: r.chance(0.25)};
  }
  if (k < 67) {
    return {op: 'format', v: r.pick(['bold', 'italic', 'underline', 'strikethrough', 'code', 'subscript', 'superscript', 'highlight'])};
  }
  if (k < 70) {
    return {op: 'align', v: r.pick(['left', 'center', 'right', 'justify', ''])};
  }
  if (k < 75) {
    return {op: 'blocks', v: r.pick(['paragraph', 'h1', 'h2', 'quote', 'code'])};
  }
  if (k < 80) {
    return {op: 'list', v: r.pick(['number', 'bullet', 'remove'])};
  }
  if (k < 84) {
    return {op: r.pick(['indent', 'outdent'])};
  }
  if (k < 87) {
    return {op: 'link', v: r.chance(0.7) ? r.pick(['https://x.com', 'https://y.org']) : null};
  }
  if (k < 91) {
    return {op: r.pick(['undo', 'redo'])};
  }
  if (k < 94) {
    return {ms: r.pick([10, 500, 2000]), op: 'tick'};
  }
  if (k < 96) {
    return {op: 'copy'};
  }
  if (k < 98) {
    return {op: 'paste'};
  }
  if (k < 99) {
    return r.chance(0.5) ? {op: 'tab'} : {key: 'Tab', op: 'key', shift: r.chance(0.4)};
  }
  return {ctrl: true, key: 'a', op: 'key'};
}
function randomOp2(r: R, h: Harness): Op {
  const k = r.int(100);
  if (k < 8) {
    return {cols: r.int(3) + 1, headers: r.pick([true, false, {columns: true, rows: false}]), op: 'table', rows: r.int(3) + 1};
  }
  if (k < 20) {
    return {op: 'tableEdit', v: r.pick(['rowAfter', 'rowBefore', 'colAfter', 'colBefore', 'delRow', 'delCol'])};
  }
  if (k < 24) {
    return {op: 'hr'};
  }
  return randomOp(r, h);
}

interface Case {
  name: string;
  ops: Op[];
  h: number[];
  json?: string[];
  final: string;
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
  return h;
}

function record(name: string, ops: Op[], keepJSON = FULL): Case {
  const h = makeEditor();
  const hashes: number[] = [];
  const full: string[] = [];
  for (const op of ops) {
    run(h, op);
    const s = snapshot(h);
    hashes.push(fnv(s));
    if (keepJSON) {
      full.push(s);
    }
  }
  if (h.errors.length) {
    throw new Error(name + ': ' + h.errors.join('; '));
  }
  return {final: FULL ? snapshot(h) : undefined, h: hashes, json: keepJSON ? full : undefined, name, ops} as any;
}

function randomCase(seed: number, steps: number, gen: (r: R, h: Harness) => Op = randomOp): Case {
  const r = rng(seed);
  const ops: Op[] = [{json: docJSON(r), op: 'init'}];
  let h = replay(ops);
  for (let i = 0; i < steps; i++) {
    const op = gen(r, h);
    const before = h.errors.length;
    try {
      run(h, op);
    } catch (e) {
      h.errors.push(String(e));
    }
    // Lexical can split a surrogate pair (Delete after a tab node moves by
    // one UTF-16 unit); Rust strings cannot hold the half, so such steps are
    // left out (a documented difference).
    if (hasLoneSurrogate(h.editor)) {
      h.errors.push('lone surrogate');
    }
    if (h.errors.length > before) {
      h = replay(ops);
      continue;
    }
    ops.push(op);
  }
  return record('random-' + seed, ops);
}

function write(file: string, cases: Case[]) {
  fs.mkdirSync(GOLDEN, {recursive: true});
  fs.writeFileSync(path.join(GOLDEN, file), JSON.stringify({cases}, null, 0) + '\n');
  console.log('wrote', file, cases.length, 'cases');
}

// --- JSON round trips ---------------------------------------------------

function jsonCases(): any[] {
  const out: any[] = [];
  const editor = makeEditor().editor;
  const docs: any[] = [];
  const r = rng(7);
  for (let i = 0; i < 150; i++) {
    docs.push(docJSON(r));
  }
  // Edge cases: missing and unknown fields, NodeState, flat states.
  docs.push({root: el('root', [{type: 'paragraph', children: [{type: 'text', text: 'x'}]}])});
  docs.push({root: el('root', [el('paragraph', [{type: 'text', text: 'y', format: 'bold', detail: 'unmergeable', mode: 'token', extra: 1}], {format: 'center', indent: 2.5, direction: 'up', textFormat: '3'})])});
  docs.push({root: el('root', [el('quote', [textJSON(rng(1), 'q')], {shadowRoot: true})])});
  docs.push({root: el('root', [el('paragraph', [{...textJSON(rng(2), 's'), $: {astryxMd: {group: 'g:1'}, other: 3}}], {$: {k: [1, 2]}})], {$: {astryxMdDocument: {v: 1}}})});
  docs.push({root: el('root', [el('list', [el('listitem', [textJSON(rng(3), 'i')], {indent: 3, value: 7, checked: true})], {listType: 'ul', start: '4'})])});
  docs.push({root: el('root', [el('table', [el('tablerow', [el('tablecell', [el('paragraph', [])], {colSpan: 2, headerState: 3, width: 120.5, backgroundColor: '', verticalAlign: 'middle'})], {height: 30})], {colWidths: [100, 92.5], rowStriping: true, frozenColumnCount: 1})])});
  docs.push({root: el('root', [el('code', [{type: 'code-highlight', text: 'z', format: 3, highlightType: ''}], {language: '', theme: 'dark'})])});
  docs.push({root: el('root', [el('heading', [textJSON(rng(4), 'h')], {tag: 'h7'}), el('paragraph', [el('autolink', [textJSON(rng(5), 'u')], {url: 'https://a.b', isUnlinked: 'yes', rel: '', target: '_self', title: null})])])});
  docs.push({root: el('root', [el('paragraph', [textJSON(rng(6), 'a'), textJSON(rng(6), ''), {...textJSON(rng(6), 'b'), format: 0}])])});
  for (const d of docs) {
    const parsed = editor.parseEditorState(JSON.stringify(d));
    const parsedJSON = JSON.stringify(parsed.toJSON());
    editor.setEditorState(parsed);
    editor.read(() => {});
    const setJSON = JSON.stringify(editor.getEditorState().toJSON());
    const text = editor.getEditorState().read(() => $getRoot().getTextContent());
    out.push({input: d, parsed: parsedJSON, set: setJSON, text});
  }
  return out;
}

// --- Main ---------------------------------------------------------------

if (process.env.DEBUG_DIRECT) {
  const [seed, step] = process.env.DEBUG_DIRECT.split(':').map(Number);
  const c = seed > 5000 ? randomCase(seed, 16, randomOp2) : randomCase(seed, 16);
  const h = makeEditor();
  c.ops.slice(0, step).forEach(op => run(h, op));
  console.log(snapshot(h));
  h.editor.update(() => {
    const sel: any = $getSelection();
    (globalThis as any).__trace = true;
    sel.deleteCharacter(true);
  }, {discrete: true});
  console.log(snapshot(h), h.errors);
  process.exit(0);
}
if (process.env.DEBUG_SEEDS) {
  for (const s of process.env.DEBUG_SEEDS.split(',')) {
    const [seed, step] = s.split(':').map(Number);
    const c = seed > 5000 ? randomCase(seed, 16, randomOp2) : randomCase(seed, 16);
    const h = makeEditor();
    c.ops.forEach((op, i) => {
      run(h, op);
      if (i >= step - 1 && i <= step) {
        console.log('seed', seed, 'step', i, JSON.stringify(op));
        console.log(snapshot(h));
      }
    });
  }
  process.exit(0);
}

const scripted: Case[] = [];
const p = (txt: string, extra: any = {}) => el('paragraph', [textJSON(rng(99), txt)].map(t => ({...t, format: 0, style: ''})), {textFormat: 0, textStyle: '', ...extra});
const doc = (...blocks: any[]) => ({root: el('root', blocks)});
scripted.push(
  record('type-and-delete', [
    {json: doc(p('hello')), op: 'init'},
    {a: [0, 0, 5, 'text'], f: [0, 0, 5, 'text'], op: 'select'},
    {op: 'text', v: ' world'},
    {key: 'Backspace', op: 'key'},
    {key: 'Backspace', op: 'key'},
    {a: [0, 0, 0, 'text'], f: [0, 0, 0, 'text'], op: 'select'},
    {key: 'Delete', op: 'key'},
    {key: 'Enter', op: 'key'},
    {key: 'Backspace', op: 'key'},
    {key: 'Backspace', op: 'key'},
  ]),
  record('enter-in-blocks', [
    {json: doc(el('heading', [textJSON(rng(1), 'Title')].map(t => ({...t, format: 0, style: ''})), {tag: 'h1'}), el('quote', [{...textJSON(rng(1), 'Quote'), format: 0, style: ''}]), el('list', [el('listitem', [{...textJSON(rng(1), 'item'), format: 0, style: ''}], {value: 1})], {listType: 'bullet', start: 1, tag: 'ul'})), op: 'init'},
    {a: [0, 0, 5, 'text'], f: [0, 0, 5, 'text'], op: 'select'},
    {key: 'Enter', op: 'key'},
    {op: 'text', v: 'after'},
    {a: [2, 0, 2, 'text'], f: [2, 0, 2, 'text'], op: 'select'},
    {key: 'Enter', op: 'key'},
    {a: [4, 0, 0, 0, 'text'], f: [4, 0, 0, 0, 'text'], op: 'select'},
    {key: 'Enter', op: 'key'},
    {key: 'Enter', op: 'key'},
    {key: 'Enter', op: 'key'},
  ]),
  record('formats-and-history', [
    {json: doc(p('abcdef')), op: 'init'},
    {a: [0, 0, 1, 'text'], f: [0, 0, 4, 'text'], op: 'select'},
    {op: 'format', v: 'bold'},
    {op: 'format', v: 'italic'},
    {a: [0, 1, 1, 'text'], f: [0, 1, 1, 'text'], op: 'select'},
    {op: 'format', v: 'underline'},
    {op: 'text', v: 'X'},
    {op: 'undo'},
    {op: 'undo'},
    {op: 'redo'},
    {ms: 2000, op: 'tick'},
    {op: 'text', v: 'Y'},
    {op: 'text', v: 'Z'},
    {op: 'undo'},
  ]),
  record('lists', [
    {json: doc(p('one'), p('two'), p('three')), op: 'init'},
    {a: [0, 0, 1, 'text'], f: [2, 0, 1, 'text'], op: 'select'},
    {op: 'list', v: 'number'},
    {a: [0, 1, 0, 0, 'text'], f: [0, 1, 0, 0, 'text'], op: 'select'},
    {op: 'indent'},
    {op: 'indent'},
    {op: 'outdent'},
    {op: 'list', v: 'bullet'},
    {op: 'list', v: 'remove'},
  ]),
  record('links-and-paste', [
    {json: doc(p('link me please')), op: 'init'},
    {a: [0, 0, 5, 'text'], f: [0, 0, 7, 'text'], op: 'select'},
    {op: 'link', v: 'https://example.com'},
    {a: [0, 0, 0, 'text'], f: [0, 2, 3, 'text'], op: 'select'},
    {op: 'copy'},
    {a: [0, 2, 3, 'text'], f: [0, 2, 3, 'text'], op: 'select'},
    {op: 'paste'},
    {a: [0, 1, 0, 1, 'text'], f: [0, 1, 0, 1, 'text'], op: 'select'},
    {op: 'link', v: null},
    {data: {'text/plain': 'a\nb\tc'}, op: 'paste'},
  ]),
);
write('scripted.json', scripted);
const random: Case[] = [];
for (let seed = 1; seed <= 800; seed++) {
  random.push(randomCase(seed, 16));
  if (seed % 100 === 0) {
    console.log('PROGRESS: ' + seed + '/800 random editing cases');
  }
}
write('random.json', random);
const tables: Case[] = [];
for (let seed = 5001; seed <= 5400; seed++) {
  tables.push(randomCase(seed, 16, randomOp2));
  if (seed % 100 === 0) {
    console.log('PROGRESS: ' + (seed - 5000) + '/400 random table cases');
  }
}
write('tables.json', tables);
const jsonGolden = jsonCases();
fs.writeFileSync(path.join(GOLDEN, 'json.json'), JSON.stringify({cases: jsonGolden}) + '\n');
console.log('wrote json.json');

// --- HTML (last: it installs a DOM from jsdom) ---------------------------

function installDom() {
  // eslint-disable-next-line @typescript-eslint/no-var-requires
  const {JSDOM} = require(process.env.JSDOM_PATH as string);
  const w = new JSDOM('<!doctype html><html><body></body></html>').window;
  const g = globalThis as any;
  g.window = w;
  g.document = w.document;
  for (const k of Object.getOwnPropertyNames(w)) {
    if (/^[A-Z]/.test(k) && !(k in g)) {
      try {
        g[k] = w[k];
      } catch {
        // read-only global
      }
    }
  }
}
installDom();
const htmlExport: any[] = [];
for (const c of jsonGolden) {
  const editor = makeEditor().editor;
  editor.setEditorState(editor.parseEditorState(JSON.stringify(c.input)));
  const html = editor.read(() => $generateHtmlFromNodes(editor, null));
  htmlExport.push({html, input: c.input});
}
fs.writeFileSync(path.join(GOLDEN, 'html_export.json'), JSON.stringify({cases: htmlExport}) + '\n');
console.log('wrote html_export.json');
// The text/html a copy writes: the selection's HTML.
const htmlCopy: any[] = [];
{
  const r = rng(77);
  for (const [doc, c] of jsonGolden.entries()) {
    for (let k = 0; k < 2; k++) {
      const h = makeEditor();
      const init = {json: c.input, op: 'init'};
      run(h, init);
      const pts = collectPoints(h.editor);
      if (pts.length === 0) {
        continue;
      }
      const sel = {a: r.pick(pts), f: r.pick(pts), op: 'select'};
      run(h, sel);
      const html = h.editor.read(() => $generateHtmlFromNodes(h.editor, $getSelection()));
      if (h.errors.length === 0) {
        // The document is json.json's case doc.
        htmlCopy.push({a: sel.a, doc, f: sel.f, html});
      }
    }
  }
}
fs.writeFileSync(path.join(GOLDEN, 'html_copy.json'), JSON.stringify({cases: htmlCopy}) + '\n');
console.log('wrote html_copy.json', htmlCopy.length);
const snippets = [
  '<p>Hello <b>bold</b> <i>it</i> <u>u</u> <s>s</s> <code>c</code></p>',
  '<h1>T</h1><h2>S</h2><h3>x</h3><h6>y</h6>',
  '<ul><li>a</li><li>b<ul><li>c</li></ul></li></ul><ol start="3"><li>d</li></ol>',
  '<blockquote>q</blockquote>',
  '<pre>line1\nline2</pre>',
  '<p>a<br>b</p>',
  '<a href="https://x.com">link</a>',
  '<span style="font-weight:700">B</span><span style="font-style:italic">I</span>',
  '<b style="font-weight:normal;" id="docs-internal-guid-1"><p><span style="font-weight:700">G</span></p></b>',
  '<table><tr><td>1</td><td>2</td></tr><tr><th>3</th><td>4</td></tr></table>',
  '<p>x</p><hr><p>y</p>',
  '<div>d1</div><div>d2</div>',
  'plain text only',
  '<p style="text-align:center">c</p>',
  '<strong><em>x</em></strong>',
  '<sub>2</sub><sup>3</sup><mark>m</mark>',
  '<ul __lexicallisttype="check"><li aria-checked="true">x</li><li aria-checked="false">y</li></ul>',
  '<p>  spaced   text  </p>',
  '<p><span style="color: red; font-size: 12px">styled</span></p>',
  '<pre><code>x = 1</code></pre>',
  '<meta charset="utf-8"><p>x</p>',
  '<p dir="rtl">r</p>',
  '<p>one</p>\n<p>two</p>',
  '<ol><li>a</li><li><p>b</p></li></ol>',
  '<h2><a href="https://y.org">in heading</a> tail</h2>',
  '<html><body><!--StartFragment--><p>chrome <b>fragment</b></p><!--EndFragment--></body></html>',
  '<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-abc"><p dir="ltr" style="line-height:1.38;margin-top:0pt;"><span style="font-size:11pt;font-family:Arial,sans-serif;color:#000000;font-weight:700;font-style:italic;">Docs</span><span style="font-size:11pt;text-decoration:underline line-through;">line</span></p><br><ul><li dir="ltr"><p dir="ltr"><span>item</span></p></li></ul></b>',
  '<p><span style="font-size:26pt">Title</span></p><p>body</p>',
  '<p class="MsoNormal">Word <o:p></o:p></p><p class="MsoNormal"><b>bold</b> text&nbsp;here</p>',
  '<p>a</p>\r\n<p>b &amp; c &lt;d&gt; &#8212; &#x2014; &copy; &unknown;</p>',
  '<p>one<p>two<div>three</div>four',
  '<ul><li>a<li>b<li>c</ul>',
  '<ol><li><p>x</p><p>y</p></li><li>z<ol><li>deep</li></ol></li></ol>',
  '<ul class="contains-task-list"><li class="task-list-item"><input type="checkbox" checked> done</li><li class="task-list-item"><input type="checkbox"> todo</li></ul>',
  '<div style="font-family: monospace">mono<br>lines</div>',
  '<code>one\ntwo</code>',
  '<pre>\nfirst\n\tindented</pre>',
  '<p><span style="vertical-align: super">sup</span><span style="vertical-align:sub">sub</span><span style="text-transform: uppercase">up</span></p>',
  '<table><thead><tr><th>H1</th><th scope="col">H2</th></tr></thead><tbody><tr><th scope="row">R</th><td colspan="2" style="background-color:#ff0000;vertical-align:middle;width:120px">wide</td></tr></tbody></table>',
  '<table><tr><td style="font-weight:bold;color:blue">b</td><td><p>p1</p><p>p2</p></td></tr></table>',
  '<a href="https://z.io" target="_blank" rel="noopener" title="T">ext</a><a href="https://empty.io"></a>',
  '<p>before<img src="x.png">after</p>',
  '<font color="red">font tag</font>',
  '<style>p{color:red}</style><p>styled sheet</p><script>alert(1)</script>',
  '<p>a<br><br>b</p><p><br></p><p>end<br></p>',
  '<span>inline</span><div>block</div><span>inline2</span>',
  '<div><span>x</span><div>y</div><span>z</span></div>',
  '<blockquote><p>q1</p><p>q2</p></blockquote>',
  '<h3 style="text-align:right" data-lexical-indent="2">h</h3><p style="padding-inline-start: 80px">pad</p>',
  '<p>   leading and    trailing   </p><p>a <b> b </b> c</p>',
  '<ul><li style="text-align:center"><p style="text-align:center">c</p></li></ul>',
  '<p>tab\there</p>',
  '<s>strike</s><u>under</u><mark>hi</mark><code>c</code><em>e</em>',
  '<table><colgroup><col style="width:50px"><col width="70"></colgroup><tr><td>a</td><td>b</td></tr></table>',
  '<div>text<p>para</p>more</div>',
  '<li>orphan item</li>',
  '<td>orphan cell</td>',
  '<hr><hr>',
  '<p dir="rtl" style="text-align:justify">rtl</p>',
  '<span style="display:block">block span</span><div style="display:inline">inline div</div>',
];
function randomHTML(r: R, depth = 0): string {
  const inline = ['b', 'i', 'strong', 'em', 'u', 's', 'span', 'code', 'a', 'sub', 'sup', 'mark'];
  const block = ['p', 'div', 'h1', 'h2', 'blockquote', 'ul', 'ol', 'pre', 'table'];
  const words = ['alpha', ' beta ', 'gamma  delta', '\n', ' ', 'x&amp;y', 'é😀', '\t'];
  let s = '';
  const n = r.int(4) + 1;
  for (let i = 0; i < n; i++) {
    const k = r.int(10);
    if (k < 4 || depth > 2) {
      s += r.pick(words);
    } else if (k < 7) {
      const t = r.pick(inline);
      const attr = t === 'a' ? ' href="https://r.io"' : r.chance(0.2) ? ' style="font-weight:700;text-decoration:underline"' : '';
      s += '<' + t + attr + '>' + randomHTML(r, depth + 1) + '</' + t + '>';
    } else if (k < 8) {
      s += '<br>';
    } else {
      const t = r.pick(block);
      if (t === 'ul' || t === 'ol') {
        s += '<' + t + '>' + '<li>' + randomHTML(r, depth + 1) + '</li><li>' + randomHTML(r, depth + 1) + '</li></' + t + '>';
      } else if (t === 'table') {
        s += '<table><tr><td>' + randomHTML(r, depth + 1) + '</td><td>' + randomHTML(r, depth + 1) + '</td></tr></table>';
      } else {
        const attr = r.chance(0.2) ? ' style="text-align:center"' : '';
        s += '<' + t + attr + '>' + randomHTML(r, depth + 1) + '</' + t + '>';
      }
    }
  }
  return s;
}
{
  const r = rng(4242);
  for (let i = 0; i < 150; i++) {
    snippets.push(randomHTML(r));
  }
  // Tag soup: misnested and unclosed tags, as the parser repairs them.
  // No table tags: jsdom appends text foster parented out of a table after
  // it, where browsers (and the HTML standard) put it before.
  const tags = ['b', 'i', 'a', 'p', 'div', 'li', 'ul', 'span', 'h1', 'pre', 'em', 'u', 'br', 'blockquote', 'strong', 'ol'];
  for (let i = 0; i < 150; i++) {
    let s = '';
    const n = r.int(12) + 2;
    for (let j = 0; j < n; j++) {
      const k = r.int(3);
      if (k === 0) {
        s += r.pick(['t', ' w ', 'x\ny', '&nbsp;z', '\t']);
      } else if (k === 1) {
        const t = r.pick(tags);
        s += '<' + t + (t === 'a' ? ' href="https://s.io"' : '') + '>';
      } else {
        s += '</' + r.pick(tags) + '>';
      }
    }
    snippets.push(s);
  }
}
const htmlImport: Case[] = [];
const importInputs = snippets.concat(htmlExport.slice(0, 60).map(c => c.html));
importInputs.forEach((html, i) => {
  try {
    htmlImport.push(
      record('html-' + i, [
        {json: {root: el('root', [el('paragraph', [], {textFormat: 0, textStyle: ''})])}, op: 'init'},
        {a: [0, 0, 'element'], f: [0, 0, 'element'], op: 'select'},
        {data: {'text/html': html, 'text/plain': 'plain'}, op: 'paste'},
      ]),
    );
  } catch (e) {
    console.log('html import case', i, 'failed:', String(e));
  }
});
write('html_import.json', htmlImport);
