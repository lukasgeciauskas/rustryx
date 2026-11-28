//! Upstream template `ide` ("IDE Workspace"): a resizable code workspace: a collapsible file
//! explorer, an editor with a resizable terminal panel (Terminal, Problems, Output, Debug
//! tabs) and a collapsible properties panel (file properties and actions, or history).

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::code_block::{CodeBlock, CodeBlockContainer, CodeBlockSize};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeight, LayoutPanel, SpacingStep, Stack, StackItem, StackItemSize,
    VisuallyHidden,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::metadata::{MetadataList, MetadataListItem};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::resizable::{ResizeDirection, ResizeHandle, UseResizable, use_resizable};
use rustryx::components::segmented::{SegmentLayout, SegmentedControl, SegmentedControlItem};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextElement, TextType};
use rustryx::components::tree_list::{TreeList, TreeListDensity, TreeListItemData};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::max_width;

const EDITOR_CODE: &str = r#"import {useState, useCallback} from 'react';
import {Button} from '@astryxdesign/core/Button';
import {Text} from '@astryxdesign/core/Text';

const containerStyle = {
  display: 'flex',
  flexDirection: 'column',
  gap: 8,
  padding: 16,
};
const counterStyle = {
  fontSize: 48,
  fontWeight: 700,
  fontVariantNumeric: 'tabular-nums',
};

export default function Counter() {
  const [count, setCount] = useState(0);

  const increment = useCallback(() => {
    setCount(prev => prev + 1);
  }, []);

  const reset = useCallback(() => {
    setCount(0);
  }, []);

  return (
    <div style={containerStyle}>
      <Text type="label">Counter</Text>
      <span style={counterStyle}>
        {count}
      </span>
      <Button label="Increment" onClick={increment} />
      <Button label="Reset" variant="secondary" onClick={reset} />
    </div>
  );
}"#;

const TERMINAL_OUTPUT: &str = "$ yarn dev\nyarn run v1.22.22\n$ next dev\n   \u{25b2} Next.js 15.5.15\n   - Local:   http://localhost:3000\n\n \u{2713} Ready in 2.4s\n \u{25cb} Compiling /counter ...\n \u{2713} Compiled /counter in 1.2s (847 modules)\n GET /counter 200 in 1340ms\n\n$ ";

/// Upstream `PROPERTIES`: label and value.
const PROPERTIES: [(&str, &str); 8] = [
    ("Type", "React Component"),
    ("Language", "TypeScript"),
    ("Lines", "42"),
    ("Size", "1.2 KB"),
    ("Last modified", "2 hours ago"),
    ("Imports", "4 modules"),
    ("Exports", "1 default"),
    ("Hooks", "useState, useCallback"),
];

/// Upstream `HISTORY_ITEMS`: label and time.
const HISTORY_ITEMS: [(&str, &str); 3] = [
    ("Opened Counter.tsx", "2 min ago"),
    ("Opened Layout.tsx", "6 min ago"),
    ("Viewed tokens.ts", "11 min ago"),
];

/// The page's state: upstream's `activeFile`, `activeTermTab` and `activePropertiesTab`.
pub struct Ide {
    active_file: SharedString,
    term_tab: SharedString,
    properties_tab: SharedString,
}

fn tree_label(text: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |_, _| Text::new(text).max_lines(1).into_any_element()
}

fn folder(id: &'static str, children: Vec<TreeListItemData>) -> TreeListItemData {
    TreeListItemData::new(id, id)
        .label_content(tree_label(id))
        .start_content(|_, _| icon(outline::FOLDER).size(IconSize::Xsm).into_any_element())
        .expanded(true)
        .children(children)
}

impl Ide {
    /// Upstream `buildFileTree`: a file row opens the file.
    fn file_tree(&self, cx: &mut Context<Self>) -> Vec<TreeListItemData> {
        let this = cx.entity();
        let file = |id: &'static str| {
            let this = this.clone();
            TreeListItemData::new(id, id)
                .label_content(tree_label(id))
                .start_content(|_, _| {
                    icon(outline::DOCUMENT)
                        .size(IconSize::Xsm)
                        .into_any_element()
                })
                .on_click(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.active_file = id.into();
                        cx.notify();
                    })
                })
        };
        vec![
            folder(
                "src",
                vec![
                    folder(
                        "components",
                        vec![file("Counter.tsx"), file("Header.tsx"), file("Layout.tsx")],
                    ),
                    folder("pages", vec![file("index.tsx"), file("about.tsx")]),
                    folder("styles", vec![file("tokens.ts"), file("theme.ts")]),
                ],
            ),
            file("package.json"),
            file("tsconfig.json"),
            file("next.config.mjs"),
        ]
    }

    fn properties(&self) -> Stack {
        let file = self.active_file.clone();
        let demo = |label: &'static str, id: &'static str, body: SharedString| {
            Button::new(id, label)
                .size(ElementSize::Sm)
                .variant(ButtonVariant::Secondary)
                .on_click(move |_, window, cx| {
                    // Demo only: replace this toast with the call that performs the action.
                    show_toast(ToastOptions::new(body.clone()).unique_id(id), window, cx);
                })
        };
        Stack::vertical()
            .gap(SpacingStep::S3)
            .flex_1()
            .min_h_0()
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        Heading::new(HeadingLevel::H3, file.clone())
                            .accessibility_level(HeadingLevel::H2)
                            .max_lines(1),
                    )
                    .child(
                        Text::new(format!("src/components/{file}"))
                            .color(TextColor::Secondary)
                            .text_type(TextType::Supporting)
                            .max_lines(1),
                    ),
            )
            .child(
                MetadataList::new("ide-properties-list").children(
                    PROPERTIES
                        .iter()
                        .map(|(label, value)| MetadataListItem::new(*label, Text::new(*value))),
                ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .mt_auto()
                    .child(demo(
                        "Format Document",
                        "format",
                        format!("Demo: {file} would be formatted here").into(),
                    ))
                    .child(demo(
                        "Go to Definition",
                        "go-to-definition",
                        "Demo: the definition would open here".into(),
                    ))
                    .child(demo(
                        "Find References",
                        "find-references",
                        "Demo: references would be listed here".into(),
                    )),
            )
    }
}

fn code(id: &'static str, code: &'static str, language: &'static str) -> CodeBlock {
    CodeBlock::new(id, code)
        .language(language)
        .container(CodeBlockContainer::Section)
        .language_label(false)
        .copy_button(false)
        .size(CodeBlockSize::Sm)
        .size_full()
        .border_0()
        .rounded(px(0.))
}

impl Render for Ide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let region = |id: &'static str, config: UseResizable, window: &mut Window, cx: &mut App| {
            use_resizable(id, config, window, cx)
        };
        let start_panel = region(
            "ide-start",
            UseResizable::new()
                .default_size(256.)
                .min_size(160.)
                .max_size(400.)
                .collapsible(true)
                .collapsed_size(50.),
            window,
            cx,
        );
        let end_panel = region(
            "ide-end",
            UseResizable::new()
                .default_size(320.)
                .min_size(180.)
                .max_size(500.)
                .collapsible(true)
                .collapsed_size(50.),
            window,
            cx,
        );
        let bottom_panel = region(
            "ide-bottom",
            UseResizable::new()
                .default_size(300.)
                .min_size(80.)
                .max_size(f32::INFINITY)
                .direction(ResizeDirection::Vertical)
                .collapsible(true)
                .collapsed_size(40.),
            window,
            cx,
        );
        let mobile = max_width(768., cx);
        // The editor's and terminal's scrollbars end where the properties panel's handle
        // begins, so its grab zone never covers them.
        let beside_end = if mobile { px(0.) } else { px(8.) };
        let editor = Stack::vertical()
            .h_full()
            .child(
                StackItem::new()
                    .size(StackItemSize::Fill)
                    .min_h_0()
                    .overflow_hidden()
                    .pr(beside_end)
                    .child(
                        code("ide-editor", EDITOR_CODE, "typescript")
                            .line_numbers(true)
                            .highlight_lines([21]),
                    ),
            )
            .child(
                ResizeHandle::new("ide-terminal-handle")
                    .direction(ResizeDirection::Vertical)
                    .divider(true)
                    .reversed(true)
                    .always_visible(false)
                    .resizable(&bottom_panel)
                    .label("Resize terminal"),
            )
            .when(!bottom_panel.is_collapsed, |el| {
                el.child(
                    Stack::vertical()
                        .h(px(bottom_panel.size))
                        .flex_none()
                        .overflow_hidden()
                        .child(
                            TabList::new("ide-terminal-tabs", self.term_tab.clone())
                                .on_change({
                                    let this = this.clone();
                                    move |v, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.term_tab = v;
                                            cx.notify();
                                        })
                                    }
                                })
                                .size(ElementSize::Sm)
                                .divider(false)
                                .pt(t.spacing.s2)
                                .tab(Tab::new("terminal", "Terminal"))
                                .tab(Tab::new("problems", "Problems"))
                                .tab(Tab::new("output", "Output"))
                                .tab(Tab::new("debug", "Debug")),
                        )
                        .child(
                            StackItem::new()
                                .size(StackItemSize::Fill)
                                .min_h_0()
                                .overflow_hidden()
                                .pr(beside_end)
                                .child(code("ide-terminal", TERMINAL_OUTPUT, "bash")),
                        ),
                )
            });
        let history =
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(
                    List::new("ide-history").children(HISTORY_ITEMS.iter().enumerate().map(
                        |(i, (label, time))| {
                            ListItem::new(("ide-history", i), *label)
                                .end_content(
                                    Text::new(*time)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary)
                                        .max_lines(1),
                                )
                                .start_content(
                                    icon(outline::CLOCK)
                                        .size(IconSize::Xsm)
                                        .color(IconColor::Secondary),
                                )
                        },
                    )),
                );
        let properties_panel = LayoutPanel::new("ide-properties")
            .width(px(end_panel.size))
            .has_divider(false)
            .padding(SpacingStep::S4)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .h_full()
                    .child(
                        SegmentedControl::new(
                            "ide-properties-tabs",
                            "Properties panel sections",
                            self.properties_tab.clone(),
                        )
                        .on_change({
                            let this = this.clone();
                            move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.properties_tab = v;
                                    cx.notify();
                                })
                            }
                        })
                        .size(ElementSize::Sm)
                        .layout(SegmentLayout::Fill)
                        .item(SegmentedControlItem::new("properties", "Properties"))
                        .item(SegmentedControlItem::new("history", "History")),
                    )
                    .child(if self.properties_tab == "properties" {
                        self.properties().into_any_element()
                    } else {
                        history.into_any_element()
                    }),
            );
        let mut inner = Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("ide-editor-content")
                .padding(SpacingStep::S0)
                .child(editor),
        );
        if !mobile {
            inner = inner.end(
                div()
                    .flex()
                    .h_full()
                    .child(
                        ResizeHandle::new("ide-end-handle")
                            .direction(ResizeDirection::Horizontal)
                            .divider(true)
                            .reversed(true)
                            .always_visible(false)
                            .resizable(&end_panel)
                            .label("Resize properties panel"),
                    )
                    .when(!end_panel.is_collapsed, |el| el.child(properties_panel)),
            );
        }
        let mut outer = Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("ide-middle")
                .padding(SpacingStep::S0)
                .child(inner),
        );
        if !mobile {
            let tree = self.file_tree(cx);
            outer = outer.start(
                div()
                    .flex()
                    .h_full()
                    .when(!start_panel.is_collapsed, |el| {
                        el.child(
                            LayoutPanel::new("ide-files")
                                .width(px(start_panel.size))
                                .has_divider(false)
                                .padding(SpacingStep::S0)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S2)
                                        .p(px(16.))
                                        .min_w_0()
                                        .child(
                                            TextInput::new("ide-search", "Search files", "")
                                                .label_hidden(true)
                                                .placeholder("Search")
                                                .size(ElementSize::Md)
                                                .start_icon(icon(outline::SEARCH)),
                                        )
                                        .child(
                                            TreeList::new("ide-tree", tree)
                                                .density(TreeListDensity::Compact),
                                        ),
                                ),
                        )
                    })
                    .child(
                        ResizeHandle::new("ide-start-handle")
                            .direction(ResizeDirection::Horizontal)
                            .divider(true)
                            .always_visible(false)
                            .resizable(&start_panel)
                            .label("Resize file explorer"),
                    ),
            );
        }
        Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("ide-content")
                .role(Role::Main)
                .padding(SpacingStep::S0)
                .child(
                    VisuallyHidden::new().child(Text::new("Code editor").element(TextElement::H1)),
                )
                .child(outer),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-ide", cx, |_, _| Ide {
            active_file: "Counter.tsx".into(),
            term_tab: "terminal".into(),
            properties_tab: "properties".into(),
        })
        .into_any_element()
}
