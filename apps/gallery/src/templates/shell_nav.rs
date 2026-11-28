//! Upstream template `shell-nav` ("Shell Nav"): an editor shell: a menu bar (File, Edit,
//! View, Window, Help menus with shortcut hints), a search field that opens a command
//! palette (also on Cmd+K or Ctrl+K), run and share actions, a resizable file tree, and
//! placeholder editor tabs and code lines.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Styled, Window, div,
    prelude::*, px, relative,
};
use rustryx::components::app_shell::AppShell;
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::containers::{Card, CardVariant};
use rustryx::components::content::Kbd;
use rustryx::components::icon::IconSize;
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem,
    StackItemSize,
};
use rustryx::components::overlay::{
    CommandPalette, DropdownMenu, MenuEntry, MenuItem, ToastOptions, show_toast,
};
use rustryx::components::search::{SearchItem, static_source};
use rustryx::components::side_nav::{SideNav, SideNavResizableConfig};
use rustryx::components::text::Text;
use rustryx::components::top_nav::TopNav;
use rustryx::components::tree_list::{TreeList, TreeListDensity, TreeListItemData};
use rustryx::prelude::ElementSize;
use rustryx::primitives::{Hotkey, hotkeys};

use super::icons::{icon, outline};

/// A menu row: label and shortcut (an empty shortcut shows no Kbd).
type Row = (&'static str, &'static str);

const MENU_WIDTH: f32 = 280.;

/// Upstream `MENUS`: each menu's groups, separated by dividers.
const MENUS: [(&str, &[&[Row]]); 5] = [
    (
        "File",
        &[
            &[
                ("New File", "\u{2318}N"),
                ("New Window", "\u{21e7}\u{2318}N"),
            ],
            &[
                ("Open...", "\u{2318}O"),
                ("Save", "\u{2318}S"),
                ("Save As...", "\u{21e7}\u{2318}S"),
            ],
            &[("Close Editor", "\u{2318}W")],
        ],
    ),
    (
        "Edit",
        &[
            &[("Undo", "\u{2318}Z"), ("Redo", "\u{21e7}\u{2318}Z")],
            &[
                ("Cut", "\u{2318}X"),
                ("Copy", "\u{2318}C"),
                ("Paste", "\u{2318}V"),
            ],
            &[("Find", "\u{2318}F")],
        ],
    ),
    (
        "View",
        &[
            &[("Command Palette", "\u{21e7}\u{2318}P")],
            &[
                ("Explorer", "\u{21e7}\u{2318}E"),
                ("Search", "\u{21e7}\u{2318}F"),
            ],
            &[("Toggle Terminal", "\u{2303}`"), ("Zen Mode", "\u{2318}K")],
        ],
    ),
    (
        "Window",
        &[
            &[("Minimize", "\u{2318}M"), ("Zoom", "")],
            &[
                ("Next Tab", "\u{2303}\u{21e5}"),
                ("Previous Tab", "\u{2303}\u{21e7}\u{21e5}"),
            ],
            &[("Bring All to Front", "")],
        ],
    ),
    (
        "Help",
        &[&[
            ("Documentation", ""),
            ("Release Notes", ""),
            ("Report Issue", ""),
            ("About", ""),
        ]],
    ),
];

/// Upstream `CODE_LINES`: each placeholder line's width (0 is a blank line).
const CODE_LINES: [f32; 14] = [
    0.38, 0.62, 0.54, 0., 0.46, 0.7, 0.58, 0.34, 0., 0.5, 0.66, 0.42, 0.6, 0.28,
];

const EDITOR_TABS: [&str; 3] = ["AppShell.tsx", "TopNav.tsx", "theme.ts"];

/// Upstream `COMMANDS`: id and label.
const COMMANDS: [(&str, &str); 11] = [
    ("new-file", "New File"),
    ("open-file", "Open File\u{2026}"),
    ("save-all", "Save All"),
    ("find-in-files", "Find in Files"),
    ("toggle-terminal", "Toggle Terminal"),
    ("go-to-symbol", "Go to Symbol\u{2026}"),
    ("appshell", "AppShell.tsx"),
    ("topnav", "TopNav.tsx"),
    ("sidenav", "SideNav.tsx"),
    ("use-theme", "useTheme.ts"),
    ("theme", "theme.ts"),
];

fn tree_label(id: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |_, _| Text::new(id).max_lines(1).into_any_element()
}

/// Upstream `folder`.
fn folder(id: &'static str, children: Vec<TreeListItemData>, expanded: bool) -> TreeListItemData {
    TreeListItemData::new(id, id)
        .label_content(tree_label(id))
        .start_content(|_, _| icon(outline::FOLDER).size(IconSize::Xsm).into_any_element())
        .expanded(expanded)
        .children(children)
}

/// Upstream `file`.
fn file(id: &'static str, selected: bool) -> TreeListItemData {
    TreeListItemData::new(id, id)
        .label_content(tree_label(id))
        .start_content(|_, _| {
            icon(outline::DOCUMENT)
                .size(IconSize::Xsm)
                .into_any_element()
        })
        .selected(selected)
}

/// Upstream `FILE_TREE`.
fn file_tree() -> Vec<TreeListItemData> {
    vec![
        folder(
            "src",
            vec![
                folder(
                    "components",
                    vec![
                        file("AppShell.tsx", true),
                        file("TopNav.tsx", false),
                        file("SideNav.tsx", false),
                    ],
                    true,
                ),
                folder(
                    "hooks",
                    vec![file("useTheme.ts", false), file("useResizable.ts", false)],
                    true,
                ),
                file("index.tsx", false),
                file("App.tsx", false),
            ],
            true,
        ),
        folder(
            "public",
            vec![file("favicon.ico", false), file("robots.txt", false)],
            false,
        ),
        file("package.json", false),
        file("tsconfig.json", false),
        file("README.md", false),
    ]
}

fn menu(label: &'static str, groups: &'static [&'static [Row]]) -> DropdownMenu {
    let mut entries = Vec::new();
    for (gi, group) in groups.iter().enumerate() {
        if gi > 0 {
            entries.push(MenuEntry::Divider);
        }
        for (row, shortcut) in group.iter() {
            let mut item = MenuItem::new(*row, *row).on_click(|_, _| {});
            if !shortcut.is_empty() {
                item = item.end_content(move |_, _| Kbd::new(*shortcut).into_any_element());
            }
            entries.push(item.into());
        }
    }
    DropdownMenu::new(ElementId::Name(format!("shell-nav-menu-{label}").into()))
        .button_label(label)
        .button_variant(ButtonVariant::Ghost)
        .button_size(ElementSize::Sm)
        .chevron(false)
        .menu_width(px(MENU_WIDTH))
        .items(entries)
}

fn muted(width: impl Into<gpui::Length>, height: f32) -> Card {
    Card::new()
        .variant(CardVariant::Muted)
        .padding(SpacingStep::S0)
        .width(width)
        .height(px(height))
}

/// The page's state: whether the command palette is open.
pub struct ShellNav {
    palette_open: bool,
}

impl Render for ShellNav {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let open_palette = {
            let this = this.clone();
            move |_: &gpui::Keystroke, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.palette_open = true;
                    cx.notify();
                })
            }
        };
        let top_nav = {
            let this = this.clone();
            move || {
                let this = this.clone();
                TopNav::new("shell-nav-bar")
                    .label("Astryx Studio menu bar")
                    .start_content(
                        Stack::horizontal()
                            .children(MENUS.iter().map(|(label, groups)| menu(label, groups))),
                    )
                    .end_content(
                        Stack::horizontal()
                            .v_align(StackAlign::Center)
                            .child(
                                // The search asks for 240 px and is the one bar item that
                                // narrows on a phone.
                                StackItem::new()
                                    .size(StackItemSize::Fill)
                                    .w(px(240.))
                                    .child(
                                        div()
                                            .id("shell-nav-search")
                                            .on_click(move |_, _, cx| {
                                                this.update(cx, |s, cx| {
                                                    s.palette_open = true;
                                                    cx.notify();
                                                })
                                            })
                                            .child(
                                                TextInput::new(
                                                    "shell-nav-search-input",
                                                    "Search files and commands",
                                                    "",
                                                )
                                                .label_hidden(true)
                                                .size(ElementSize::Sm)
                                                .width(relative(1.))
                                                .start_icon(icon(outline::SEARCH))
                                                .placeholder("Search files and commands\u{2026}")
                                                .on_change(|_, _, _| {}),
                                            ),
                                    ),
                            )
                            .child(
                                IconButton::new(
                                    "shell-nav-run",
                                    "Run project",
                                    icon(outline::PLAY).size(IconSize::Sm),
                                )
                                .tooltip("Run")
                                .variant(ButtonVariant::Ghost)
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    show_toast(
                                        ToastOptions::new("Demo: the project would run here")
                                            .unique_id("run"),
                                        window,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                StackItem::new().child(
                                    Button::new("shell-nav-share", "Share")
                                        .variant(ButtonVariant::Secondary)
                                        .on_click(|_, window, cx| {
                                            // Demo only: replace this toast with the call that performs the action.
                                            show_toast(
                                                ToastOptions::new("Demo: sharing would start here")
                                                    .unique_id("share"),
                                                window,
                                                cx,
                                            );
                                        }),
                                ),
                            ),
                    )
            }
        };
        let side_nav = || {
            SideNav::new("shell-nav-side")
                .resizable_config(SideNavResizableConfig {
                    default_width: 240.,
                    min_width: 180.,
                    max_width: 400.,
                    ..Default::default()
                })
                .child(
                    TreeList::new("shell-nav-tree", file_tree()).density(TreeListDensity::Compact),
                )
        };
        let lines = CODE_LINES.iter().enumerate().map(|(i, width)| {
            if *width == 0. {
                muted(px(1.), 14.).into_any_element()
            } else {
                Stack::horizontal()
                    .id(("shell-nav-line", i))
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .child(muted(px(20.), 14.))
                    .child(muted(relative(*width), 14.))
                    .into_any_element()
            }
        });
        let shell = AppShell::new("shell-nav")
            .content_padding(SpacingStep::S0)
            .top_nav(top_nav)
            .side_nav(side_nav)
            .child(
                Layout::new()
                    .height(LayoutHeight::Fill)
                    .header(
                        LayoutHeader::new()
                            .has_divider(true)
                            .padding(SpacingStep::S6)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .children(EDITOR_TABS.iter().map(|_| muted(px(132.), 36.))),
                            ),
                    )
                    .content(
                        LayoutContent::new("shell-nav-editor")
                            .padding(SpacingStep::S6)
                            .child(Stack::vertical().gap(SpacingStep::S2).children(lines)),
                    ),
            );
        let palette = {
            let close = this.clone();
            let set_open = this.clone();
            CommandPalette::new(
                "shell-nav-palette",
                self.palette_open,
                static_source(
                    COMMANDS
                        .iter()
                        .map(|(id, label)| SearchItem::new(*id, *label)),
                ),
            )
            .on_open_change(move |open, _, cx| {
                set_open.update(cx, |s, cx| {
                    s.palette_open = open;
                    cx.notify();
                })
            })
            .label("Search files and commands")
            .on_value_change(move |_, _, cx| {
                close.update(cx, |s, cx| {
                    s.palette_open = false;
                    cx.notify();
                })
            })
        };
        // Both combos on every platform, as the page has always accepted.
        hotkeys(
            [
                Hotkey::new("meta+k", open_palette.clone()).allow_in_inputs(true),
                Hotkey::new("ctrl+k", open_palette).allow_in_inputs(true),
            ],
            div().size_full().child(shell).child(palette),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-shell-nav", cx, |_, _| ShellNav {
            palette_open: false,
        })
        .into_any_element()
}
