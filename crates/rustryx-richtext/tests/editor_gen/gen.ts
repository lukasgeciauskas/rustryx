// Runs upstream's CodeTabPlugin and ListItemShortcutsPlugin on headless
// Lexical 0.52 under Node and writes the golden cases the Rust tests replay
// (src/rich_text_editor/plugins/fixtures).
//
//   node crates/rustryx-richtext/tests/editor_gen/build.cjs
import {writeFileSync} from 'fs';
import {
  $createTextNode, $getRoot, $getSelection, $isRangeSelection, $isTextNode, createEditor,
  KEY_TAB_COMMAND, CONTROLLED_TEXT_INSERTION_COMMAND, ParagraphNode,
} from 'lexical';
import {registerRichText, HeadingNode, QuoteNode} from '@lexical/rich-text';
import {registerList, ListNode, ListItemNode} from '@lexical/list';
import {CodeNode, CodeHighlightNode, $createCodeNode} from '@lexical/code';
import {LinkNode, AutoLinkNode} from '@lexical/link';
import {TableNode, TableRowNode, TableCellNode} from '@lexical/table';
import {HorizontalRuleNode} from '@lexical/extension';
import {CodeTabPlugin} from 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx/packages/richtext/src/internal/CodeTabPlugin';
import {ListItemShortcutsPlugin} from 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx/packages/richtext/src/internal/ListItemShortcutsPlugin';
import {DEFAULT_TRANSFORMERS} from 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx/packages/richtext/src/markdownTable';
import {markdownToEditorStateJSON, editorStateJSONToMarkdown} from 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx/packages/richtext/src/markdownSerializers';
import {DEFAULT_NODES} from 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx/packages/richtext/src/editorNodes';

(globalThis as any).__teardowns = [];
let seed = 12345;
const rand = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const pick = <T,>(xs: T[]): T => xs[Math.floor(rand() * xs.length)];

function newEditor() {
  const editor = createEditor({namespace: 'gen', nodes: [...DEFAULT_NODES], onError(e) { throw e; }});
  (globalThis as any).__editor = editor;
  registerRichText(editor);
  registerList(editor);
  return editor;
}

// ---- CodeTabPlugin
const words = ['a', 'bc', 'def', 'x1', 'if', 'y'];
function codeLine(): string {
  const indent = pick(['', '', ' ', '  ', '   ', '    ', '\t', '\t\t', '        ']);
  const n = 1 + Math.floor(rand() * 3);
  return indent + Array.from({length: n}, () => pick(words)).join(' ');
}
const codeCases: any[] = [];
for (let i = 0; i < 400; i++) {
  const lines = Array.from({length: 1 + Math.floor(rand() * 5)}, codeLine);
  if (rand() < 0.15) lines.push('');
  const text = lines.join('\n');
  const anchor = Math.floor(rand() * (text.length + 1));
  const focus = rand() < 0.4 ? anchor : Math.floor(rand() * (text.length + 1));
  const presses = Array.from({length: 1 + Math.floor(rand() * 3)}, () => rand() < 0.4);
  const editor = newEditor();
  CodeTabPlugin();
  editor.update(() => {
    const code = $createCodeNode();
    code.append($createTextNode(text));
    $getRoot().append(code);
    const t = code.getFirstChild()!;
    t.select(anchor, focus);
  }, {discrete: true});
  const results: any[] = [];
  for (const shift of presses) {
    let prevented = false;
    editor.update(() => {
      editor.dispatchCommand(KEY_TAB_COMMAND, {shiftKey: shift, preventDefault() { prevented = true; }} as any);
    }, {discrete: true});
    results.push(editor.getEditorState().read(() => {
      const code = $getRoot().getFirstChild() as any;
      const children = code.getChildren();
      const starts: number[] = [];
      let all = '';
      for (const c of children) { starts.push(all.length); all += c.getTextContent(); }
      const sel = $getSelection();
      const at = (p: any) => p.key === code.getKey() ? (p.offset < children.length ? starts[p.offset] : all.length) : starts[children.findIndex((c: any) => c.getKey() === p.key)] + p.offset;
      return {prevented, text: all, anchor: $isRangeSelection(sel) ? at(sel.anchor) : -1, focus: $isRangeSelection(sel) ? at(sel.focus) : -1};
    }));
  }
  codeCases.push({text, anchor, focus, presses, results});
  (globalThis as any).__teardowns.splice(0).forEach((f: any) => f());
}

// ---- ListItemShortcutsPlugin
const items = ['One', 'Two', 'Three', 'Plan it', 'Ship'];
function listMd(): string {
  const kind = pick(['- ', '1. ', '- [ ] ', '* ', '3. ', '- [x] ']);
  const n = 1 + Math.floor(rand() * 3);
  const out: string[] = [];
  for (let i = 0; i < n; i++) {
    const marker = kind === '1. ' || kind === '3. ' ? (parseInt(kind) + i) + '. ' : kind;
    out.push(marker + items[i]);
    if (rand() < 0.2) out.push('  - Nested ' + i);
  }
  return out.join('\n') + '\n';
}
const markers = ['- ', '* ', '+ ', '1. ', '7. ', '[ ] ', '[x] ', '- [ ] ', '# ', '## ', '> ', 'x ', '[]'];

async function settle() { for (let i = 0; i < 5; i++) await Promise.resolve(); }

async function listCases() {
  const out: any[] = [];
  for (let i = 0; i < 300; i++) {
    const md = (rand() < 0.15 ? 'Lead\n\n' : '') + listMd();
    const json = markdownToEditorStateJSON(md);
    const editor = newEditor();
    editor.setEditorState(editor.parseEditorState(json), {tag: 'history-merge'});
    ListItemShortcutsPlugin({transformers: [...DEFAULT_TRANSFORMERS]});
    const targets: string[] = [];
    editor.getEditorState().read(() => {
      for (const t of $getRoot().getAllTextNodes()) targets.push(t.getTextContent());
    });
    const target = pick(targets);
    const marker = pick(markers);
    editor.update(() => {
      const t = $getRoot().getAllTextNodes().find(n => n.getTextContent() === target)!;
      t.select(0, 0);
    }, {discrete: true});
    for (const ch of marker) {
      editor.update(() => { editor.dispatchCommand(CONTROLLED_TEXT_INSERTION_COMMAND, ch); }, {discrete: true});
      await settle();
    }
    await settle();
    const result = editorStateJSONToMarkdown(JSON.stringify(editor.getEditorState().toJSON()));
    out.push({md, target, marker, result});
    (globalThis as any).__teardowns.splice(0).forEach((f: any) => f());
  }
  return out;
}

listCases().then(listItemCases => {
  const dir = 'C:/Users/lukas/Desktop/CodingProjects/Rust Rewrite/Astryx Rust/crates/rustryx-richtext/src/rich_text_editor/plugins/fixtures';
  writeFileSync(dir + '/code_tab.json', JSON.stringify(codeCases));
  writeFileSync(dir + '/list_item_shortcuts.json', JSON.stringify(listItemCases));
  console.log('cases', codeCases.length, listItemCases.length);
});
