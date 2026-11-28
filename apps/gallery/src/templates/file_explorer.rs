//! Upstream template `file-explorer` ("File Explorer"): a column browser: a toolbar (back
//! and forward, the current folder, a view-mode switch and actions), one list per opened
//! folder, and the selected file's details.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, prelude::*, px, relative,
};
use rustryx::components::button::{ButtonVariant, IconButton};
use rustryx::components::containers::{Section, SectionSide, SectionVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem, StackItemSize,
    VisuallyHidden,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::metadata::{MetadataList, MetadataListItem};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::text::{Text, TextElement, TextType};
use rustryx::components::toolbar::Toolbar;
use rustryx::i18n::{LogicalStyled, use_direction};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline, solid24};

/// Upstream `FileSystemItem`.
pub struct Fs {
    id: &'static str,
    name: &'static str,
    folder: bool,
    children: &'static [Fs],
}

/// Upstream `FILESYSTEM`.
const FILESYSTEM: &[Fs] = &[
    Fs {
        id: "applications",
        name: "Applications",
        folder: true,
        children: &[
            Fs {
                id: "chrome-apps",
                name: "Chrome Apps",
                folder: true,
                children: &[
                    Fs {
                        id: "component-lab",
                        name: "Component Lab.app",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "google-chat",
                        name: "Google Chat.app",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "workchat",
                        name: "Workchat.app",
                        folder: false,
                        children: &[],
                    },
                ],
            },
            Fs {
                id: "figma",
                name: "Figma.app",
                folder: false,
                children: &[],
            },
            Fs {
                id: "safari",
                name: "Safari.app",
                folder: false,
                children: &[],
            },
            Fs {
                id: "slack",
                name: "Slack.app",
                folder: false,
                children: &[],
            },
            Fs {
                id: "terminal",
                name: "Terminal.app",
                folder: false,
                children: &[],
            },
            Fs {
                id: "vscode",
                name: "Visual Studio Code.app",
                folder: false,
                children: &[],
            },
            Fs {
                id: "xcode",
                name: "Xcode.app",
                folder: false,
                children: &[],
            },
        ],
    },
    Fs {
        id: "debug-log",
        name: "debug-storybook.log",
        folder: false,
        children: &[],
    },
    Fs {
        id: "desktop",
        name: "Desktop",
        folder: true,
        children: &[
            Fs {
                id: "screenshot1",
                name: "Screenshot 2026-03-28.png",
                folder: false,
                children: &[],
            },
            Fs {
                id: "notes-txt",
                name: "meeting-notes.txt",
                folder: false,
                children: &[],
            },
            Fs {
                id: "projects",
                name: "Projects",
                folder: true,
                children: &[
                    Fs {
                        id: "readme-proj",
                        name: "README.md",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "src-folder",
                        name: "src",
                        folder: true,
                        children: &[
                            Fs {
                                id: "index-ts",
                                name: "index.ts",
                                folder: false,
                                children: &[],
                            },
                            Fs {
                                id: "app-tsx",
                                name: "App.tsx",
                                folder: false,
                                children: &[],
                            },
                        ],
                    },
                ],
            },
        ],
    },
    Fs {
        id: "documents",
        name: "Documents",
        folder: true,
        children: &[
            Fs {
                id: "design-spec",
                name: "design-spec.pdf",
                folder: false,
                children: &[],
            },
            Fs {
                id: "resume",
                name: "resume.docx",
                folder: false,
                children: &[],
            },
            Fs {
                id: "work",
                name: "Work",
                folder: true,
                children: &[
                    Fs {
                        id: "q1-report",
                        name: "Q1-report.xlsx",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "presentation",
                        name: "team-presentation.pptx",
                        folder: false,
                        children: &[],
                    },
                ],
            },
        ],
    },
    Fs {
        id: "downloads",
        name: "Downloads",
        folder: true,
        children: &[
            Fs {
                id: "archive",
                name: "archive.zip",
                folder: false,
                children: &[],
            },
            Fs {
                id: "installer",
                name: "installer.dmg",
                folder: false,
                children: &[],
            },
            Fs {
                id: "photo",
                name: "photo-2026.jpg",
                folder: false,
                children: &[],
            },
        ],
    },
    Fs {
        id: "login-screenshot",
        name: "login-02-screenshot.png",
        folder: false,
        children: &[],
    },
    Fs {
        id: "movies",
        name: "Movies",
        folder: true,
        children: &[Fs {
            id: "recording",
            name: "screen-recording.mov",
            folder: false,
            children: &[],
        }],
    },
    Fs {
        id: "music",
        name: "Music",
        folder: true,
        children: &[Fs {
            id: "playlist",
            name: "favorites.m3u",
            folder: false,
            children: &[],
        }],
    },
    Fs {
        id: "node-modules",
        name: "node_modules",
        folder: true,
        children: &[
            Fs {
                id: "react",
                name: "react",
                folder: true,
                children: &[Fs {
                    id: "react-index",
                    name: "index.js",
                    folder: false,
                    children: &[],
                }],
            },
            Fs {
                id: "react-dom",
                name: "react-dom",
                folder: true,
                children: &[Fs {
                    id: "react-dom-index",
                    name: "index.js",
                    folder: false,
                    children: &[],
                }],
            },
        ],
    },
    Fs {
        id: "pictures",
        name: "Pictures",
        folder: true,
        children: &[
            Fs {
                id: "vacation",
                name: "vacation-2026",
                folder: true,
                children: &[
                    Fs {
                        id: "img1",
                        name: "IMG_0001.jpg",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "img2",
                        name: "IMG_0002.jpg",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "img3",
                        name: "IMG_0003.jpg",
                        folder: false,
                        children: &[],
                    },
                ],
            },
            Fs {
                id: "screenshots-folder",
                name: "Screenshots",
                folder: true,
                children: &[
                    Fs {
                        id: "ss1",
                        name: "Screen Shot 1.png",
                        folder: false,
                        children: &[],
                    },
                    Fs {
                        id: "ss2",
                        name: "Screen Shot 2.png",
                        folder: false,
                        children: &[],
                    },
                ],
            },
        ],
    },
    Fs {
        id: "public",
        name: "Public",
        folder: true,
        children: &[Fs {
            id: "drop-box",
            name: "Drop Box",
            folder: true,
            children: &[],
        }],
    },
    Fs {
        id: "astryx",
        name: "astryx",
        folder: true,
        children: &[
            Fs {
                id: "astryx-readme",
                name: "README.md",
                folder: false,
                children: &[],
            },
            Fs {
                id: "astryx-pkg",
                name: "package.json",
                folder: false,
                children: &[],
            },
            Fs {
                id: "astryx-packages",
                name: "packages",
                folder: true,
                children: &[
                    Fs {
                        id: "astryx-core",
                        name: "core",
                        folder: true,
                        children: &[Fs {
                            id: "core-src",
                            name: "src",
                            folder: true,
                            children: &[
                                Fs {
                                    id: "button-tsx",
                                    name: "Button.tsx",
                                    folder: false,
                                    children: &[],
                                },
                                Fs {
                                    id: "card-tsx",
                                    name: "Card.tsx",
                                    folder: false,
                                    children: &[],
                                },
                                Fs {
                                    id: "text-tsx",
                                    name: "Text.tsx",
                                    folder: false,
                                    children: &[],
                                },
                            ],
                        }],
                    },
                    Fs {
                        id: "astryx-cli",
                        name: "cli",
                        folder: true,
                        children: &[Fs {
                            id: "cli-index",
                            name: "index.ts",
                            folder: false,
                            children: &[],
                        }],
                    },
                ],
            },
            Fs {
                id: "astryx-apps",
                name: "apps",
                folder: true,
                children: &[
                    Fs {
                        id: "storybook",
                        name: "storybook",
                        folder: true,
                        children: &[Fs {
                            id: "sb-config",
                            name: ".storybook",
                            folder: true,
                            children: &[],
                        }],
                    },
                    Fs {
                        id: "sandbox-app",
                        name: "sandbox",
                        folder: true,
                        children: &[Fs {
                            id: "sandbox-src",
                            name: "src",
                            folder: true,
                            children: &[],
                        }],
                    },
                ],
            },
        ],
    },
];

/// Upstream `findItem`.
fn find_item(items: &'static [Fs], id: &str) -> Option<&'static Fs> {
    for item in items {
        if item.id == id {
            return Some(item);
        }
        if let Some(found) = find_item(item.children, id) {
            return Some(found);
        }
    }
    None
}

/// Upstream `getFileExtension`.
fn file_extension(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_uppercase(),
        _ => "File".into(),
    }
}

fn demo(
    body: impl Into<SharedString>,
    id: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    show_toast(ToastOptions::new(body).unique_id(id), window, cx);
}

/// The browser's state: upstream's `selectedPath`.
pub struct FileExplorer {
    selected_path: Vec<&'static str>,
}

impl FileExplorer {
    /// Upstream `columns`: each open folder's items and its selected id.
    fn columns(&self) -> Vec<(&'static [Fs], Option<&'static str>)> {
        let mut cols = vec![(FILESYSTEM, self.selected_path.first().copied())];
        let mut current = FILESYSTEM;
        for (i, id) in self.selected_path.iter().enumerate() {
            match current.iter().find(|item| item.id == *id) {
                Some(selected) if !selected.children.is_empty() => {
                    cols.push((selected.children, self.selected_path.get(i + 1).copied()));
                    current = selected.children;
                }
                _ => break,
            }
        }
        cols
    }

    /// Upstream `currentFolderName`.
    fn current_folder_name(&self) -> &'static str {
        let Some(last) = self.selected_path.last() else {
            return "Home";
        };
        if let Some(item) = find_item(FILESYSTEM, last).filter(|i| i.folder) {
            return item.name;
        }
        if self.selected_path.len() >= 2 {
            return find_item(FILESYSTEM, self.selected_path[self.selected_path.len() - 2])
                .map_or("Home", |p| p.name);
        }
        "Home"
    }

    /// Upstream `selectedFile`.
    fn selected_file(&self) -> Option<&'static Fs> {
        find_item(FILESYSTEM, self.selected_path.last()?).filter(|i| !i.folder)
    }
}

impl Render for FileExplorer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let dir = use_direction(cx);
        let selected_file = self.selected_file();
        let columns = self.columns();
        let count = columns.len();
        let action =
            |label: &'static str, glyph: &'static str, id: &'static str, body: &'static str| {
                IconButton::new(
                    ElementId::Name(format!("file-explorer-{id}").into()),
                    label,
                    icon(glyph).size(IconSize::Sm),
                )
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .on_click(move |_, window, cx| {
                    // Demo only: replace this toast with the call that performs the action.
                    demo(body, id, window, cx)
                })
            };
        let toolbar = Toolbar::new("file-explorer-toolbar", "File Explorer")
            .size(ElementSize::Sm)
            .dividers([SectionSide::Bottom])
            .start_content(
                Stack::horizontal()
                    .gap(SpacingStep::S1)
                    .v_align(StackAlign::Center)
                    .child(
                        IconButton::new(
                            "file-explorer-back",
                            "Go back",
                            icon(outline::CHEVRON_LEFT)
                                .size(IconSize::Sm)
                                .mirror_in_rtl(dir),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ElementSize::Sm)
                        .disabled(self.selected_path.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected_path.pop();
                            cx.notify();
                        })),
                    )
                    .child(
                        IconButton::new(
                            "file-explorer-forward",
                            "Go forward",
                            icon(outline::CHEVRON_RIGHT)
                                .size(IconSize::Sm)
                                .mirror_in_rtl(dir),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ElementSize::Sm)
                        .disabled(true),
                    )
                    .child(Text::new(self.current_folder_name()).text_type(TextType::Label)),
            )
            .center_content(
                SegmentedControl::new("file-explorer-view", "View mode", "column")
                    .on_change(|view, window, cx| {
                        // Demo only: this page shows the column view; replace this toast with
                        // the view switch.
                        demo(
                            format!("Demo: the {view} view would show here"),
                            format!("view-{view}"),
                            window,
                            cx,
                        )
                    })
                    .item(
                        SegmentedControlItem::new("grid", "Grid")
                            .icon(icon(outline::GRID_VIEW).size(IconSize::Sm))
                            .label_hidden(true),
                    )
                    .item(
                        SegmentedControlItem::new("list", "List")
                            .icon(icon(outline::LIST_VIEW).size(IconSize::Sm))
                            .label_hidden(true),
                    )
                    .item(
                        SegmentedControlItem::new("column", "Column")
                            .icon(icon(outline::VIEW_COLUMNS).size(IconSize::Sm))
                            .label_hidden(true),
                    )
                    .item(
                        SegmentedControlItem::new("gallery", "Gallery")
                            .icon(icon(outline::TABLE).size(IconSize::Sm))
                            .label_hidden(true),
                    ),
            )
            .end_content(
                Stack::horizontal()
                    .gap(SpacingStep::S1)
                    .child(action(
                        "Group",
                        outline::ADJUSTMENTS,
                        "group",
                        "Demo: grouping options would open here",
                    ))
                    .child(action(
                        "Share",
                        outline::SHARE,
                        "share",
                        "Demo: sharing would start here",
                    ))
                    .child(action(
                        "Tags",
                        outline::TAG,
                        "tags",
                        "Demo: tags for the selection would open here",
                    ))
                    .child(action(
                        "More",
                        outline::MORE_HORIZONTAL,
                        "more",
                        "Demo: more actions would open here",
                    ))
                    .child(action(
                        "Search",
                        outline::SEARCH,
                        "search",
                        "Demo: search in this folder would open here",
                    )),
            );
        let lists = columns
            .into_iter()
            .enumerate()
            .map(|(col_index, (items, selected_id))| {
                let show_divider = col_index < count - 1 || selected_file.is_some();
                let list = List::new(("file-explorer-column", col_index))
                    .density(ItemDensity::Compact)
                    .dividers(false)
                    .children(items.iter().map(|item| {
                        let this = this.clone();
                        let has_children = item.folder && !item.children.is_empty();
                        let id = item.id;
                        ListItem::new(
                            ElementId::Name(format!("file-explorer-{}", item.id).into()),
                            item.name,
                        )
                        .start_content(
                            icon(if item.folder {
                                solid24::FOLDER
                            } else {
                                outline::FILE
                            })
                            .color(if item.folder {
                                IconColor::Accent
                            } else {
                                IconColor::Secondary
                            })
                            .size(IconSize::Sm),
                        )
                        .when(has_children, |row| {
                            row.end_content(
                                icon(outline::CHEVRON_RIGHT)
                                    .size(IconSize::Xsm)
                                    .color(IconColor::Secondary)
                                    .mirror_in_rtl(dir),
                            )
                        })
                        // Upstream `handleSelect`.
                        .on_click(move |_, _, cx| {
                            this.update(cx, |s, cx| {
                                s.selected_path.truncate(col_index);
                                s.selected_path.push(id);
                                cx.notify();
                            })
                        })
                        .selected(selected_id == Some(item.id))
                    }));
                let mut section = Section::new()
                    .width(px(240.))
                    .height(relative(1.))
                    .padding(SpacingStep::S2)
                    .variant(SectionVariant::Transparent);
                if show_divider {
                    section = section.dividers([SectionSide::End]);
                }
                StackItem::new()
                    .id(("file-explorer-stack", col_index))
                    .size(StackItemSize::Static)
                    .scrollable(true)
                    .h_full()
                    .child(section.child(list))
            });
        let detail = selected_file.map(|file| {
            let kind = format!("{} Document", file_extension(file.name));
            // The detail column fills the rest of the row but never narrows below 320 px.
            StackItem::new()
                .size(StackItemSize::Fill)
                .scrollable(true)
                .flex_shrink_0()
                .flex_basis(px(320.))
                .child(
                    Section::new()
                        .padding(SpacingStep::S6)
                        .variant(SectionVariant::Transparent)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .h_align(StackAlign::Center)
                                .child(
                                    Avatar::new("file-explorer-file")
                                        .name(file.name)
                                        .size(AvatarSize::Px(96.)),
                                )
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S1)
                                        .h_align(StackAlign::Center)
                                        .child(Text::new(file.name).text_type(TextType::Label))
                                        .child(
                                            Text::new(kind.clone()).text_type(TextType::Supporting),
                                        ),
                                )
                                .child(
                                    MetadataList::new("file-explorer-info")
                                        .title(Text::new("Information"))
                                        .child(MetadataListItem::new(
                                            "Created",
                                            Text::new("March 28, 2026 at 2:15 PM"),
                                        ))
                                        .child(MetadataListItem::new(
                                            "Modified",
                                            Text::new("Yesterday, 10:27 PM"),
                                        ))
                                        .child(MetadataListItem::new("Kind", Text::new(kind))),
                                ),
                        ),
                )
        });
        Layout::new()
            .height(LayoutHeight::Fill)
            .header(toolbar)
            .content(
                LayoutContent::new("file-explorer-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S0)
                    .scrollable(false)
                    .child(VisuallyHidden::new().child(Text::new("Files").element(TextElement::H1)))
                    .child(
                        Stack::horizontal()
                            .id("file-explorer-columns")
                            .h_full()
                            .scrollable(true)
                            .children(lists)
                            .children(detail),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-file-explorer", cx, |_, _| FileExplorer {
            selected_path: vec!["applications", "chrome-apps", "component-lab"],
        })
        .into_any_element()
}
