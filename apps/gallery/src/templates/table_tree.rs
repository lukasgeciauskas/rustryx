//! Upstream template `table-tree` ("Tree Table"): a code repository you can drill into: one tree
//! table whose folder rows roll up the newest commit beneath them, with sortable siblings,
//! resizable columns, APG treegrid arrow keys, search that prunes the tree to matching
//! branches (and re-rolls it), a breadcrumb trail of the selected folder in a repository
//! toolbar, a branch bar, the folder's README in tabs, and an About sidebar that moves
//! under the README below 1024 px.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, Hsla, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, SharedString, Styled, Window, div, prelude::*, px,
};
use rustryx::components::breadcrumbs::{BreadcrumbItem, Breadcrumbs};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::containers::{Card, EmptyState, Section, SectionSide, SectionVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeight, LayoutPanel, SpacingStep, Stack, StackAlign,
    StackItem, StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::link::Link;
use rustryx::components::markdown::{Markdown, MarkdownContentAlign};
use rustryx::components::overlay::{DropdownMenu, MenuEntry, MenuItem};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    BodyRowProps, ColumnResizeConfig, SortableStateConfig, Table, TableColumn, TableColumnAlign,
    TableDensity, TableDividers, TableItem, TablePlugin, TableRecord, TableRenderProps,
    TableRowContext, TableTextOverflow, TableValue, TreeStateConfig, pixel, proportional_min,
    use_table_column_resize, use_table_sortable_state, use_table_tree_state,
};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::token::Token;
use rustryx::components::toolbar::Toolbar;
use rustryx::prelude::ElementSize;
use rustryx::theme::authoring::js::js_trim;

use super::icons::{icon, lucide};
use super::kit::toast;
use super::{container_width, max_width, scrolling_page};

/// Upstream `EntryKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Folder,
    Typescript,
    Json,
    Yaml,
    Markdown,
    Text,
}

/// Upstream `RepoEntry`: ids are full paths, which the parent lookup and row keys use.
#[derive(Clone, Debug)]
struct RepoEntry {
    id: SharedString,
    name: SharedString,
    kind: Kind,
    /// Empty on folders until `with_rollups` copies the newest commit beneath them.
    commit_message: SharedString,
    /// Epoch ms; zero on folders until rolled up.
    committed_at: f64,
    children: Option<Rc<[RepoEntry]>>,
}

impl RepoEntry {
    fn children(&self) -> &[RepoEntry] {
        self.children.as_deref().unwrap_or(&[])
    }

    fn has_children(&self) -> bool {
        !self.children().is_empty()
    }
}

impl TableRecord for RepoEntry {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.clone().into(),
            "name" => self.name.clone().into(),
            "message" => self.commit_message.clone().into(),
            "committed" => self.committed_at.into(),
            _ => TableValue::Null,
        }
    }
}

/// The repository whose tree fills the table (upstream `ROOT_NAME`).
const ROOT_NAME: &str = "canvas-editor";

/// Upstream `NOW`: a fixed clock, Sep 9, 2026 16:00 UTC.
const NOW: f64 = 1788969600000.;

fn name_of(path: &str) -> SharedString {
    path[path.rfind('/').map_or(0, |i| i + 1)..]
        .to_string()
        .into()
}

/// Upstream `file`: a file committed `ago` ms before `NOW`.
fn file(path: &'static str, kind: Kind, message: &'static str, ago: f64) -> RepoEntry {
    RepoEntry {
        id: path.into(),
        name: name_of(path),
        kind,
        commit_message: message.into(),
        committed_at: NOW - ago,
        children: None,
    }
}

/// Upstream `folder`.
fn folder(path: &'static str, children: Vec<RepoEntry>) -> RepoEntry {
    RepoEntry {
        id: path.into(),
        name: name_of(path),
        kind: Kind::Folder,
        commit_message: SharedString::default(),
        committed_at: 0.,
        children: Some(children.into()),
    }
}

/// Upstream `REPO_TREE`.
fn repo_tree() -> Vec<RepoEntry> {
    vec![
        folder(
            ".github",
            vec![
                folder(
                    ".github/workflows",
                    vec![
                        file(
                            ".github/workflows/ci.yml",
                            Kind::Yaml,
                            "ci: cache the pnpm store between runs (#412)",
                            10800000.,
                        ),
                        file(
                            ".github/workflows/release.yml",
                            Kind::Yaml,
                            "ci: publish npm provenance on tagged releases (#398)",
                            1036800000.,
                        ),
                    ],
                ),
                file(
                    ".github/PULL_REQUEST_TEMPLATE.md",
                    Kind::Markdown,
                    "docs: ask for a repro link in bug reports (#377)",
                    5270400000.,
                ),
            ],
        ),
        folder(
            "docs",
            vec![
                folder(
                    "docs/architecture",
                    vec![
                        file(
                            "docs/architecture/rendering.md",
                            Kind::Markdown,
                            "docs: explain the dirty-rect redraw path (#405)",
                            432000000.,
                        ),
                        file(
                            "docs/architecture/state.md",
                            Kind::Markdown,
                            "docs: describe undo stack ownership (#390)",
                            1814400000.,
                        ),
                    ],
                ),
                file(
                    "docs/README.md",
                    Kind::Markdown,
                    "docs: add an index for the docs folder (#411)",
                    259200000.,
                ),
                file(
                    "docs/contributing.md",
                    Kind::Markdown,
                    "docs: document the release checklist (#402)",
                    691200000.,
                ),
                file(
                    "docs/getting-started.md",
                    Kind::Markdown,
                    "docs: add a first-plugin walkthrough (#369)",
                    5529600000.,
                ),
            ],
        ),
        folder(
            "src",
            vec![
                folder(
                    "src/components",
                    vec![
                        folder(
                            "src/components/canvas",
                            vec![
                                file(
                                    "src/components/canvas/Canvas.tsx",
                                    Kind::Typescript,
                                    "fix: keep pointer capture through a drag (#417)",
                                    7200000.,
                                ),
                                file(
                                    "src/components/canvas/layers.ts",
                                    Kind::Typescript,
                                    "feat: let a group be locked without hiding it (#413)",
                                    32400000.,
                                ),
                                file(
                                    "src/components/canvas/pointer.ts",
                                    Kind::Typescript,
                                    "fix: release capture when the window blurs (#417)",
                                    7200000.,
                                ),
                            ],
                        ),
                        file(
                            "src/components/Inspector.tsx",
                            Kind::Typescript,
                            "feat: group the transform fields into one panel (#409)",
                            345600000.,
                        ),
                        file(
                            "src/components/Toolbar.tsx",
                            Kind::Typescript,
                            "refactor: derive tool state from the store (#396)",
                            1209600000.,
                        ),
                    ],
                ),
                folder(
                    "src/lib",
                    vec![
                        file(
                            "src/lib/geometry.ts",
                            Kind::Typescript,
                            "perf: stop reallocating the bounds buffer (#414)",
                            72000000.,
                        ),
                        file(
                            "src/lib/serialize.ts",
                            Kind::Typescript,
                            "fix: round-trip empty groups without loss (#401)",
                            777600000.,
                        ),
                        file(
                            "src/lib/shapes.ts",
                            Kind::Typescript,
                            "feat: add polygon and star primitives (#411)",
                            259200000.,
                        ),
                    ],
                ),
                file(
                    "src/main.ts",
                    Kind::Typescript,
                    "chore: move bootstrap behind a feature flag (#415)",
                    86400000.,
                ),
                file(
                    "src/ui.tsx",
                    Kind::Typescript,
                    "fix: restore focus after the modal closes (#407)",
                    518400000.,
                ),
            ],
        ),
        folder(
            "tests",
            vec![
                file(
                    "tests/geometry.test.ts",
                    Kind::Typescript,
                    "test: cover degenerate bounding boxes (#414)",
                    72000000.,
                ),
                file(
                    "tests/serialize.test.ts",
                    Kind::Typescript,
                    "test: add a fixture for nested groups (#401)",
                    777600000.,
                ),
            ],
        ),
        file(
            ".gitignore",
            Kind::Text,
            "chore: ignore local coverage output (#380)",
            4233600000.,
        ),
        file(
            "LICENSE",
            Kind::Text,
            "chore: bump the copyright year (#352)",
            20995200000.,
        ),
        file(
            "README.md",
            Kind::Markdown,
            "docs: rewrite the install section (#418)",
            1800000.,
        ),
        file(
            "package.json",
            Kind::Json,
            "chore: bump vite to 6.2 (#416)",
            64800000.,
        ),
        file(
            "tsconfig.json",
            Kind::Json,
            "build: turn on verbatimModuleSyntax (#393)",
            3024000000.,
        ),
    ]
}

/// Upstream `withRollups`: every folder takes the newest commit beneath it, message and
/// time from the same child.
fn with_rollups(nodes: &[RepoEntry]) -> Vec<RepoEntry> {
    nodes
        .iter()
        .map(|node| {
            if !node.has_children() {
                return node.clone();
            }
            let children = with_rollups(node.children());
            let mut newest = &children[0];
            for child in &children[1..] {
                if child.committed_at > newest.committed_at {
                    newest = child;
                }
            }
            RepoEntry {
                commit_message: newest.commit_message.clone(),
                committed_at: newest.committed_at,
                children: Some(children.clone().into()),
                ..node.clone()
            }
        })
        .collect()
}

/// Upstream `DEFAULT_EXPANDED`.
const DEFAULT_EXPANDED: [&str; 1] = ["src"];

/// Upstream `README`.
const README: &str = r#"## canvas-editor

A small, embeddable vector canvas. Draw shapes, group them, and serialise the
result to JSON that round-trips without loss.

### Install

```bash
npm install canvas-editor
```

### Usage

```ts
const {Canvas} = await import('canvas-editor');

const canvas = new Canvas(document.querySelector('#root'));
canvas.add({kind: 'rect', x: 0, y: 0, width: 120, height: 80});
```

### Status

| Area        | State    | Notes                                  |
| ----------- | -------- | -------------------------------------- |
| Rendering   | Stable   | Dirty-rect redraw, no full repaints    |
| Serialising | Stable   | Round-trips groups and nested shapes   |
| Plugins     | Beta     | API may change before 1.0              |

### Contributing

Read [the contributing guide](#) first. In short:

- One change per pull request, with a test that fails without it.
- Run `npm test` before pushing.
- Conventional commits — the changelog is generated from them.

> Issues tagged `good first issue` are a reasonable place to start.
"#;

/// Upstream `DOCS_README`.
const DOCS_README: &str = r#"## Documentation

How the canvas is put together, and how to work on it.

### Start here

- **getting-started.md** — install the package and draw your first shape.
- **contributing.md** — branch naming, the release checklist, how to get review.

### Architecture

The `architecture/` folder covers the parts that are hard to infer from the
source: how the dirty-rect redraw path decides what to repaint, and who owns
the undo stack.
"#;

/// Upstream `readmeFor`: the selected folder's README, when the folder holds one.
fn readme_for(tree: &[RepoEntry], folder_id: Option<&str>) -> Option<&'static str> {
    let mut entries = tree;
    if let Some(id) = folder_id {
        for segment in id.split('/') {
            let next = entries
                .iter()
                .find(|e| e.name.as_ref() == segment && e.kind == Kind::Folder)?;
            entries = next.children.as_deref()?;
        }
    }
    let has_readme = entries
        .iter()
        .any(|e| e.kind != Kind::Folder && e.name.eq_ignore_ascii_case("readme.md"));
    if !has_readme {
        return None;
    }
    match folder_id.unwrap_or("") {
        "" => Some(README),
        "docs" => Some(DOCS_README),
        _ => None,
    }
}

/// Upstream `isMatch`.
fn is_match(node: &RepoEntry, needle: &str) -> bool {
    node.name.to_lowercase().contains(needle) || node.commit_message.to_lowercase().contains(needle)
}

/// Upstream `countMatches`: true matches only, not the ancestors pruning keeps.
fn count_matches(nodes: &[RepoEntry], needle: &str) -> usize {
    nodes
        .iter()
        .map(|n| usize::from(is_match(n, needle)) + count_matches(n.children(), needle))
        .sum()
}

/// Upstream `pruneTree`: any branch with a match at or beneath it.
fn prune_tree(nodes: &[RepoEntry], needle: &str) -> Vec<RepoEntry> {
    let mut kept = Vec::new();
    for node in nodes {
        let self_match = is_match(node, needle);
        let children = prune_tree(node.children(), needle);
        if self_match || !children.is_empty() {
            kept.push(match &node.children {
                Some(all) => RepoEntry {
                    children: Some(if self_match && children.is_empty() {
                        all.clone()
                    } else {
                        children.into()
                    }),
                    ..node.clone()
                },
                None => node.clone(),
            });
        }
    }
    kept
}

/// Upstream `collectIds`: every folder with children.
fn collect_ids(nodes: &[RepoEntry], into: &mut HashSet<SharedString>) {
    for node in nodes {
        if node.has_children() {
            into.insert(node.id.clone());
            collect_ids(node.children(), into);
        }
    }
}

/// Upstream `commitAge`: `Intl.RelativeTimeFormat('en-US', {numeric: 'auto'})` in the
/// largest unit that fits.
fn commit_age(epoch_ms: f64) -> String {
    const UNITS: [(&str, f64, Option<&str>); 6] = [
        ("year", 365. * 86_400_000., Some("last year")),
        ("month", 30. * 86_400_000., Some("last month")),
        ("week", 7. * 86_400_000., Some("last week")),
        ("day", 86_400_000., Some("yesterday")),
        ("hour", 3_600_000., None),
        ("minute", 60_000., None),
    ];
    let elapsed = NOW - epoch_ms;
    for (unit, size, last) in UNITS {
        if elapsed >= size {
            let n = (elapsed / size).floor();
            return match (n == 1., last) {
                (true, Some(word)) => word.to_string(),
                _ => format!("{n} {unit}{} ago", if n == 1. { "" } else { "s" }),
            };
        }
    }
    "just now".into()
}

/// ICU's root-collation order for these names and messages
/// (`String.prototype.localeCompare`): punctuation before digits before letters, letters
/// without case first, then lowercase before uppercase on a tie.
pub(super) fn locale_cmp(a: &str, b: &str) -> Ordering {
    const PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%\u{60}^+<=>|~$";
    let weight = |c: char| -> u32 {
        if c.is_whitespace() {
            1
        } else if let Some(i) = PUNCTUATION.find(c) {
            10 + i as u32
        } else if c.is_ascii_digit() {
            100 + c as u32
        } else if c.is_alphabetic() {
            1000 + c.to_lowercase().next().map_or(0, |l| l as u32)
        } else {
            100_000 + c as u32
        }
    };
    let primary = a.chars().map(weight).cmp(b.chars().map(weight));
    primary.then_with(|| {
        // Tertiary: at the first case difference, lowercase first.
        for (x, y) in a.chars().zip(b.chars()) {
            if x != y {
                return y.is_lowercase().cmp(&x.is_lowercase()).then(x.cmp(&y));
            }
        }
        a.len().cmp(&b.len())
    })
}

/// Upstream `NARROW_HEADER`.
const NARROW_HEADER: f32 = 720.;
/// Upstream `MAX_INLINE_CRUMBS`.
const MAX_INLINE_CRUMBS: usize = 3;

/// Upstream `REPO_DESCRIPTION`.
const REPO_DESCRIPTION: &str = "A small, embeddable vector canvas. Draw shapes, group them, and serialise the result to JSON that round-trips without loss.";
/// Upstream `TOPICS`.
const TOPICS: [&str; 7] = [
    "canvas",
    "vector-graphics",
    "typescript",
    "editor",
    "svg",
    "2d-graphics",
    "wasm",
];
/// Upstream `ABOUT_LINKS`.
const ABOUT_LINKS: [(&str, &str); 5] = [
    ("Readme", lucide::BOOK),
    ("MIT license", lucide::SCALE),
    ("Code of conduct", lucide::SHIELD),
    ("Security policy", lucide::SHIELD),
    ("Activity", lucide::CHART),
];
/// Upstream `REPO_STATS` with `STAT_ACTION` and `STAT_DEMO`: label, value, icon, the
/// button's verb and its demo toast.
const REPO_STATS: [(&str, &str, &str, &str, &str); 3] = [
    (
        "stars",
        "12.6k",
        lucide::STAR,
        "Star",
        "Demo: the repository would be starred here",
    ),
    (
        "watching",
        "97",
        lucide::EYE,
        "Watch",
        "Demo: you would watch the repository here",
    ),
    (
        "forks",
        "1.3k",
        lucide::GIT_FORK,
        "Fork",
        "Demo: a fork would be created here",
    ),
];
/// Upstream `REF_COUNTS`.
const REF_COUNTS: [(&str, &str); 2] = [
    ("171 Branches", lucide::GIT_BRANCH),
    ("56 Tags", lucide::TAG),
];
/// Upstream `CONTRIBUTORS`.
const CONTRIBUTORS: [&str; 12] = [
    "Ada Okafor",
    "Bo Lindqvist",
    "Cass Moreau",
    "Dev Raman",
    "Elif Ayd\u{131}n",
    "Finn Ashworth",
    "Gia Petrova",
    "Hana Sato",
    "Ines Duarte",
    "Jo Mbeki",
    "Kit Nakamura",
    "Lena Voss",
];
/// Upstream `TAB_PLACEHOLDER`.
const TAB_PLACEHOLDER: [(&str, &str); 3] = [
    (
        "conduct",
        "The Contributor Covenant, version 2.1, applies to this project.",
    ),
    (
        "license",
        "MIT. Do what you like, keep the notice, expect no warranty.",
    ),
    (
        "security",
        "Report vulnerabilities privately through a security advisory.",
    ),
];

/// A demo action's toast.
fn demo(
    body: impl Into<SharedString> + Clone + 'static,
    id: impl Into<SharedString> + Clone + 'static,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        toast(body.clone(), id.clone(), window, cx)
    }
}

/// Upstream `AboutPanel`: the sidebar beside the file list.
fn about_panel() -> AnyElement {
    let section = |title: &'static str| {
        Heading::new(HeadingLevel::H3, title).accessibility_level(HeadingLevel::H2)
    };
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(section("About"))
                .child(Text::new(REPO_DESCRIPTION).color(TextColor::Secondary))
                .child(
                    Link::new("table-tree-site", "canvas-editor.dev")
                        .href("#")
                        .external(true),
                )
                // Topics are clickable chips: a Token, not a Badge.
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S1)
                        .wrap(StackWrap::Wrap)
                        .children(TOPICS.iter().map(|topic| {
                            Token::new(
                                ElementId::Name(format!("table-tree-topic-{topic}").into()),
                                *topic,
                            )
                            .size(ElementSize::Sm)
                            .on_click(demo(
                                format!("Demo: repositories tagged {topic} would open here"),
                                format!("topic-{topic}"),
                            ))
                        })),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .children(ABOUT_LINKS.iter().map(|(label, glyph)| {
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary))
                                .child(
                                    Link::new(
                                        ElementId::Name(format!("table-tree-about-{label}").into()),
                                        *label,
                                    )
                                    .href("#"),
                                )
                        })),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .children(REPO_STATS.iter().map(|(label, value, glyph, _, _)| {
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary))
                                .child(
                                    Link::new(
                                        ElementId::Name(format!("table-tree-stat-{label}").into()),
                                        format!("{value} {label}"),
                                    )
                                    .href("#"),
                                )
                        })),
                ),
        )
        .child(Divider::new())
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(section("Releases"))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            icon(lucide::TAG)
                                .size(IconSize::Sm)
                                .color(IconColor::Success),
                        )
                        .child(Text::new("v2.4.0").weight(TextWeight::Bold))
                        .child(Badge::new("Latest").variant(BadgeVariant::Success)),
                )
                .child(
                    Text::new(format!(
                        "{} \u{b7} 36 releases",
                        commit_age(NOW - 11. * 86_400_000.)
                    ))
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
                ),
        )
        .child(Divider::new())
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(section("Contributors"))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S1)
                        .wrap(StackWrap::Wrap)
                        .children(CONTRIBUTORS.iter().map(|name| {
                            Avatar::new(ElementId::Name(
                                format!("table-tree-contributor-{name}").into(),
                            ))
                            .name(*name)
                            .size(AvatarSize::Px(32.))
                        })),
                )
                .child(Link::new("table-tree-contributors", "+ 61 contributors").href("#")),
        )
        .into_any_element()
}

/// The row-level keys and paint (upstream `useTreeKeyboardNav`): the APG treegrid arrows
/// on the table, a roving tab stop on the cursor row, and the selected folder's wash.
/// A key press on a row.
type KeyFn = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;
/// A row's activation, by id.
type RowFn = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

struct TreeKeys {
    focused: Option<SharedString>,
    selected: Option<SharedString>,
    handles: Rc<RefCell<HashMap<SharedString, FocusHandle>>>,
    on_key: KeyFn,
    on_row: RowFn,
    wash: Hsla,
}

impl TablePlugin<RepoEntry> for TreeKeys {
    fn transforms_body(&self) -> bool {
        true
    }

    fn transform_table(
        &self,
        mut props: TableRenderProps,
        _: &mut Window,
        _: &mut App,
    ) -> TableRenderProps {
        let on_key = self.on_key.clone();
        props.hooks.push(Box::new(move |el| {
            el.on_key_down(move |event, window, cx| on_key(event, window, cx))
        }));
        props
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        item: &TableItem<RepoEntry>,
        _: &TableRowContext,
        _: &mut Window,
        cx: &mut App,
    ) -> BodyRowProps {
        let id = item.id.clone();
        let handle = self
            .handles
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle())
            .clone()
            // One stop for the whole table: the cursor row.
            .tab_stop(self.focused.as_ref() == Some(&id));
        let selected = self.selected.as_ref() == Some(&id);
        if selected {
            // Washed rather than outlined, over the stripe, so the row still reads as part
            // of the list.
            props.style.background = Some(self.wash.into());
        }
        let on_row = self.on_row.clone();
        props.hooks.push(Box::new(move |row| {
            row.track_focus(&handle)
                .when(selected, |r| r.aria_selected(true))
                .on_click(move |_, window, cx| on_row(id.clone(), window, cx))
        }));
        props
    }
}

/// The repository page's state.
pub struct RepoPage {
    tree: Rc<[RepoEntry]>,
    rolled: Rc<[RepoEntry]>,
    query: SharedString,
    manual_expanded: HashSet<SharedString>,
    focused: Option<SharedString>,
    selected_folder: Option<SharedString>,
    column_widths: HashMap<SharedString, f32>,
    search_open: bool,
    readme_tab: SharedString,
    handles: Rc<RefCell<HashMap<SharedString, FocusHandle>>>,
}

impl RepoPage {
    fn new() -> Self {
        let tree: Rc<[RepoEntry]> = repo_tree().into();
        RepoPage {
            rolled: with_rollups(&tree).into(),
            tree,
            query: SharedString::default(),
            manual_expanded: DEFAULT_EXPANDED
                .iter()
                .map(|s| SharedString::from(*s))
                .collect(),
            focused: None,
            selected_folder: None,
            column_widths: HashMap::new(),
            search_open: false,
            readme_tab: "readme".into(),
            handles: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    fn searching(&self) -> bool {
        !js_trim(&self.query).is_empty()
    }

    /// Upstream `setExpanded`: manual expansion is parked while a query is active.
    fn set_expanded(&mut self, id: &SharedString, expand: bool) {
        if self.searching() {
            return;
        }
        if expand {
            self.manual_expanded.insert(id.clone());
        } else {
            self.manual_expanded.remove(id);
        }
    }

    /// Moves the cursor and focus to a row (upstream `moveFocus` and its effect).
    fn move_focus(&mut self, id: SharedString, window: &mut Window, cx: &mut App) {
        let handle = self.handles.borrow().get(&id).cloned();
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
        self.focused = Some(id);
    }
}

/// Upstream `buildColumns`.
fn columns(this: &Entity<RepoPage>) -> Vec<TableColumn<RepoEntry>> {
    let this = this.clone();
    vec![
        TableColumn::new("name")
            .header("Name")
            // Deep rows spend width on indentation before the name starts.
            .width(proportional_min(2., 240.))
            .sortable(true)
            .render_cell(move |entry: &RepoEntry, _, _| {
                let folder = entry.kind == Kind::Folder;
                let mut link = Link::new(
                    ElementId::Name(format!("table-tree-name-{}", entry.id).into()),
                    entry.name.clone(),
                )
                .href("#");
                if folder {
                    // A folder is a place: activating it selects it, and the trail follows.
                    let this = this.clone();
                    let id = entry.id.clone();
                    link = link.on_click(move |_, window, cx| {
                        window.prevent_default();
                        this.update(cx, |s, cx| {
                            s.selected_folder = Some(id.clone());
                            s.set_expanded(&id, true);
                            cx.notify();
                        })
                    });
                }
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        icon(if folder { lucide::FOLDER } else { lucide::FILE })
                            .size(IconSize::Sm)
                            .color(if folder {
                                IconColor::Accent
                            } else {
                                IconColor::Secondary
                            }),
                    )
                    .child(link)
                    .into_any_element()
            }),
        TableColumn::new("message")
            .header("Last commit message")
            .width(proportional_min(3., 200.))
            .sortable(true)
            .render_cell(|entry: &RepoEntry, _, _| {
                Text::new(entry.commit_message.clone())
                    .color(TextColor::Secondary)
                    .into_any_element()
            }),
        TableColumn::new("committed")
            .header("Last commit date")
            .width(pixel(160.))
            .align(TableColumnAlign::End)
            .sortable(true)
            .render_cell(|entry: &RepoEntry, _, _| {
                Text::new(commit_age(entry.committed_at))
                    .color(TextColor::Secondary)
                    .into_any_element()
            }),
    ]
}

/// One crumb in the header trail; `None` is the repository root.
type Crumb = (SharedString, Option<SharedString>);

impl RepoPage {
    /// Upstream `BranchBar`: the ref on the left, what you can do with it on the right.
    fn branch_bar(&self, narrow: bool, match_count: usize, this: &Entity<Self>) -> AnyElement {
        let menu_item = |id: &'static str, label: &'static str, body: &'static str| {
            MenuEntry::from(MenuItem::new(id, label).on_click(move |window, cx| {
                // Demo only: replace this toast with the call that performs the action.
                toast(body, id, window, cx)
            }))
        };
        let search: AnyElement = if narrow && !self.search_open {
            let this = this.clone();
            IconButton::new(
                "table-tree-search-open",
                "Go to file",
                icon(lucide::SEARCH).size(IconSize::Sm),
            )
            .variant(ButtonVariant::Ghost)
            .size(ElementSize::Sm)
            .on_click(move |_, _, cx| {
                this.update(cx, |s, cx| {
                    s.search_open = true;
                    cx.notify();
                })
            })
            .into_any_element()
        } else {
            let this = this.clone();
            TextInput::new("table-tree-search", "Go to file", self.query.clone())
                .label_hidden(true)
                .placeholder("Go to file")
                .start_icon(icon(lucide::SEARCH).size(IconSize::Sm))
                .size(ElementSize::Sm)
                .clear(true)
                .on_change(move |v, _, cx| {
                    this.update(cx, |s, cx| {
                        s.query = v;
                        cx.notify();
                    })
                })
                .into_any_element()
        };
        let searching = self.searching();
        Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .child(
                DropdownMenu::new("table-tree-branch")
                    .button_label("main")
                    .button_size(ElementSize::Sm)
                    .button_icon(icon(lucide::GIT_BRANCH).size(IconSize::Sm))
                    .chevron(true)
                    .items([
                        menu_item("main", "main", "Demo: switching to main would happen here"),
                        menu_item("next", "next", "Demo: switching to next would happen here"),
                        MenuEntry::Divider,
                        menu_item(
                            "view-all-branches",
                            "View all branches",
                            "Demo: the branch list would open here",
                        ),
                    ]),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S1)
                    .v_align(StackAlign::Center)
                    .children(REF_COUNTS.iter().map(|(label, glyph)| {
                        let body =
                            format!("Demo: the list of {} would open here", label.to_lowercase());
                        let id = ElementId::Name(format!("table-tree-ref-{label}").into());
                        if narrow {
                            IconButton::new(id, *label, icon(glyph).size(IconSize::Sm))
                                .variant(ButtonVariant::Ghost)
                                .size(ElementSize::Sm)
                                .on_click(demo(body, *label))
                                .into_any_element()
                        } else {
                            Button::new(id, *label)
                                .variant(ButtonVariant::Ghost)
                                .size(ElementSize::Sm)
                                .on_click(demo(body, *label))
                                .into_any_element()
                        }
                    })),
            )
            .child(
                StackItem::new().size(StackItemSize::Fill).child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .h_align(StackAlign::End)
                        .v_align(StackAlign::Center)
                        .when(searching && match_count > 0, |el| {
                            el.child(
                                Text::new(format!(
                                    "{match_count} {}",
                                    if match_count == 1 {
                                        "result"
                                    } else {
                                        "results"
                                    }
                                ))
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                            )
                        })
                        .child(search)
                        .child(
                            DropdownMenu::new("table-tree-add-file")
                                .button_label("Add file")
                                .button_size(ElementSize::Sm)
                                .chevron(true)
                                .items([
                                    menu_item(
                                        "create-new-file",
                                        "Create new file",
                                        "Demo: a new file would open here",
                                    ),
                                    menu_item(
                                        "upload-files",
                                        "Upload files",
                                        "Demo: the file upload would open here",
                                    ),
                                ]),
                        )
                        .child(
                            Button::new("table-tree-code", "Code")
                                .variant(ButtonVariant::Primary)
                                .size(ElementSize::Sm)
                                .icon(icon(lucide::CODE).size(IconSize::Sm))
                                .on_click(demo(
                                    "Demo: clone and download options would open here",
                                    "code",
                                )),
                        ),
                ),
            )
            .into_any_element()
    }

    /// Upstream `ReadmePanel`: the folder's README, with the repository's own files in
    /// tabs at the root.
    fn readme_panel(
        &self,
        markdown: &'static str,
        repo_tabs: bool,
        this: &Entity<Self>,
    ) -> AnyElement {
        let active: SharedString = if repo_tabs {
            self.readme_tab.clone()
        } else {
            "readme".into()
        };
        let this = this.clone();
        let mut tabs = TabList::new("table-tree-readme-tabs", active.clone())
            .on_change(move |v, _, cx| {
                this.update(cx, |s, cx| {
                    s.readme_tab = v;
                    cx.notify();
                })
            })
            .size(ElementSize::Sm)
            .divider(true)
            .tab(Tab::new("readme", "Readme"));
        if repo_tabs {
            tabs = tabs
                .tab(Tab::new("conduct", "Code of conduct"))
                .tab(Tab::new("license", "MIT license"))
                .tab(Tab::new("security", "Security"));
        }
        let body: AnyElement = if active == "readme" {
            // Prose caps at Markdown's 680 px measure, centred in the wider card.
            Markdown::new("table-tree-readme", markdown)
                .heading_level_start(2)
                .content_align(MarkdownContentAlign::Center)
                .into_any_element()
        } else {
            Text::new(
                TAB_PLACEHOLDER
                    .iter()
                    .find(|(k, _)| active == *k)
                    .map_or("", |(_, t)| t),
            )
            .color(TextColor::Secondary)
            .into_any_element()
        };
        Card::new()
            .padding(SpacingStep::S0)
            .child(
                Section::new()
                    .variant(SectionVariant::Transparent)
                    .padding(SpacingStep::S0)
                    .padding_block_start(SpacingStep::S1)
                    // Inside the TabList, so its divider keeps spanning the card.
                    .child(tabs.px(px(4.))),
            )
            .child(
                Section::new()
                    .variant(SectionVariant::Transparent)
                    .padding(SpacingStep::S6)
                    .child(body),
            )
            .into_any_element()
    }

    /// Upstream's crumbs: the trail root first, the middle folded into a menu past three.
    fn trail(&self, this: &Entity<Self>) -> Breadcrumbs {
        let segments: Vec<&str> = self
            .selected_folder
            .as_deref()
            .map_or_else(Vec::new, |f| f.split('/').collect());
        let mut crumbs: Vec<Crumb> = vec![(ROOT_NAME.into(), None)];
        crumbs.extend(segments.iter().enumerate().map(|(i, s)| {
            (
                SharedString::from(s.to_string()),
                Some(segments[..=i].join("/").into()),
            )
        }));
        let select = |id: Option<SharedString>| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = window;
                this.update(cx, |s, cx| {
                    s.selected_folder = id.clone();
                    cx.notify();
                })
            }
        };
        let hidden: Vec<Crumb> = if crumbs.len() > MAX_INLINE_CRUMBS {
            crumbs[1..crumbs.len() - 2].to_vec()
        } else {
            Vec::new()
        };
        let shown: Vec<Option<Crumb>> = if hidden.is_empty() {
            crumbs.iter().cloned().map(Some).collect()
        } else {
            [Some(crumbs[0].clone()), None]
                .into_iter()
                .chain(crumbs[crumbs.len() - 2..].iter().cloned().map(Some))
                .collect()
        };
        let last = shown.len() - 1;
        let mut trail = Breadcrumbs::new("table-tree-trail").label("Folder path");
        for (index, crumb) in shown.into_iter().enumerate() {
            trail = trail.item(match crumb {
                None => BreadcrumbItem::new("\u{2026}").menu(hidden.iter().map(|(label, id)| {
                    let go = select(id.clone());
                    MenuEntry::from(MenuItem::new(label.clone(), label.clone()).on_click(go))
                })),
                Some((label, id)) => {
                    let item = BreadcrumbItem::new(label).current(index == last);
                    if index == last {
                        item
                    } else {
                        let go = select(id);
                        item.on_click(move |_, window, cx| go(window, cx))
                    }
                }
            });
        }
        trail
    }
}

impl Render for RepoPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let needle = js_trim(&self.query).to_lowercase();
        let searching = !needle.is_empty();
        // Pruning changes what a folder contains, so the survivors are rolled up again.
        let data: Rc<[RepoEntry]> = if searching {
            with_rollups(&prune_tree(&self.rolled, &needle)).into()
        } else {
            self.rolled.clone()
        };
        // While searching, expansion is derived so no match hides behind a collapsed
        // parent; the manual set is parked, not overwritten.
        let expanded: HashSet<SharedString> = if searching {
            let mut ids = HashSet::new();
            collect_ids(&data, &mut ids);
            ids
        } else {
            self.manual_expanded.clone()
        };
        let sortable = Rc::new(use_table_sortable_state(
            "table-tree-sort",
            SortableStateConfig::new(data.to_vec())
                // Folders first, then by name, as every repository browser orders them.
                .comparator("name", |a: &RepoEntry, b: &RepoEntry| {
                    (b.kind == Kind::Folder)
                        .cmp(&(a.kind == Kind::Folder))
                        .then_with(|| locale_cmp(&a.name, &b.name))
                })
                .comparator("message", |a: &RepoEntry, b: &RepoEntry| {
                    locale_cmp(&a.commit_message, &b.commit_message)
                })
                .comparator("committed", |a: &RepoEntry, b: &RepoEntry| {
                    a.committed_at.total_cmp(&b.committed_at)
                }),
            window,
            cx,
        ));
        let tree = use_table_tree_state(
            "table-tree-state",
            TreeStateConfig::new(data.clone(), "id", |e: &RepoEntry| e.children())
                .expanded_ids(expanded.iter().cloned())
                .on_expanded_ids_change({
                    let this = this.clone();
                    move |next, _, cx| {
                        this.update(cx, |s, cx| {
                            if !s.searching() {
                                s.manual_expanded = next;
                                cx.notify();
                            }
                        })
                    }
                })
                // Each sibling group sorts in place, so children never leave their parent.
                .sort_siblings({
                    let sortable = sortable.clone();
                    move |rows| sortable.apply_sort(&rows)
                }),
            window,
            cx,
        );
        let rows: Rc<[(SharedString, bool)]> = tree
            .visible_data
            .iter()
            .map(|e| (e.id.clone(), e.has_children()))
            .collect();
        let on_key: KeyFn = {
            let this = this.clone();
            let expanded = expanded.clone();
            Rc::new(move |event, window, cx| {
                if rows.is_empty() {
                    return;
                }
                let focused = this.read(cx).focused.clone();
                let index = focused
                    .as_ref()
                    .and_then(|f| rows.iter().position(|(id, _)| id == f));
                let current = index.map(|i| &rows[i]);
                let first = rows[0].0.clone();
                let next: Option<SharedString> = match event.keystroke.key.as_str() {
                    "down" => Some(
                        index
                            .and_then(|i| rows.get(i + 1))
                            .map_or(first, |(id, _)| id.clone()),
                    ),
                    "up" => Some(match index {
                        Some(i) if i > 0 => rows[i - 1].0.clone(),
                        _ => first,
                    }),
                    "right" => match current {
                        None => Some(first),
                        Some((id, true)) if !expanded.contains(id) => {
                            let id = id.clone();
                            this.update(cx, |s, cx| {
                                s.set_expanded(&id, true);
                                cx.notify();
                            });
                            None
                        }
                        // Already open: Right descends to the first child.
                        Some((_, true)) => index
                            .and_then(|i| rows.get(i + 1))
                            .map(|(id, _)| id.clone()),
                        Some(_) => None,
                    },
                    "left" => match current {
                        None => Some(first),
                        Some((id, true)) if expanded.contains(id) => {
                            let id = id.clone();
                            this.update(cx, |s, cx| {
                                s.set_expanded(&id, false);
                                cx.notify();
                            });
                            None
                        }
                        // Ids are paths, so the parent is a prefix of this row's id.
                        Some((id, _)) => id.rfind('/').filter(|cut| *cut > 0).and_then(|cut| {
                            let parent = &id[..cut];
                            rows.iter()
                                .find(|(r, _)| r.as_ref() == parent)
                                .map(|(r, _)| r.clone())
                        }),
                    },
                    "home" => Some(first),
                    "end" => rows.last().map(|(id, _)| id.clone()),
                    _ => return,
                };
                window.prevent_default();
                cx.stop_propagation();
                if let Some(next) = next.filter(|n| Some(n) != focused.as_ref()) {
                    this.update(cx, |s, cx| {
                        s.move_focus(next, window, cx);
                        cx.notify();
                    })
                }
            })
        };
        let keys = TreeKeys {
            focused: self.focused.clone(),
            selected: self.selected_folder.clone(),
            handles: self.handles.clone(),
            on_key,
            on_row: {
                let this = this.clone();
                Rc::new(move |id, window, cx| {
                    this.update(cx, |s, cx| {
                        s.move_focus(id, window, cx);
                        cx.notify();
                    })
                })
            },
            wash: t.color.background_blue,
        };
        let resize = use_table_column_resize(
            "table-tree-resize",
            ColumnResizeConfig::new()
                .column_widths(self.column_widths.clone())
                .columns(columns(&this))
                .on_column_resize_end({
                    let this = this.clone();
                    move |updates, _, cx| {
                        this.update(cx, |s, cx| {
                            s.column_widths.extend(updates);
                            cx.notify();
                        })
                    }
                }),
            window,
            cx,
        );
        let match_count = if searching {
            count_matches(&self.rolled, &needle)
        } else {
            0
        };
        let readme = readme_for(&self.tree, self.selected_folder.as_deref());
        // The sidebar moves under the README below 1024 px.
        let sidebar_inline = !max_width(1023., cx);
        let (header_width, header_probe) = container_width("table-tree-header-width", window, cx);
        let narrow_header = header_width.is_some_and(|w| w <= NARROW_HEADER);
        let (body_width, body_probe) = container_width("table-tree-body-width", window, cx);
        let narrow_body = body_width.is_some_and(|w| w <= NARROW_HEADER);
        let stats = REPO_STATS
            .iter()
            .map(|(label, value, glyph, action, body)| {
                let id = ElementId::Name(format!("table-tree-{label}").into());
                if narrow_header {
                    IconButton::new(
                        id,
                        format!("{label}: {value}"),
                        icon(glyph).size(IconSize::Sm),
                    )
                    .variant(ButtonVariant::Secondary)
                    .size(ElementSize::Sm)
                    .on_click(demo(*body, format!("stat-{label}")))
                    .into_any_element()
                } else {
                    Button::new(id, *action)
                        .size(ElementSize::Sm)
                        .icon(icon(glyph).size(IconSize::Sm))
                        .end_content(Badge::new(*value))
                        .on_click(demo(*body, format!("stat-{label}")))
                        .into_any_element()
                }
            });
        let header = div().relative().child(header_probe).child(
            Toolbar::new("table-tree-toolbar", "Repository")
                .size(ElementSize::Sm)
                .dividers([SectionSide::Bottom])
                // Toolbar pads by 12 px; the body sits on a 16 px content line.
                .px(px(4.))
                .start_content(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        // The repository name is the first crumb; the outline's h1 is for
                        // assistive tech only.
                        .child(
                            VisuallyHidden::new().child(Heading::new(HeadingLevel::H1, ROOT_NAME)),
                        )
                        .child(self.trail(&this))
                        .child(Badge::new("Public").variant(BadgeVariant::Neutral)),
                )
                .end_content(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .children(stats),
                ),
        );
        let content: AnyElement =
            if data.is_empty() {
                let this = this.clone();
                EmptyState::new("No matching files")
                    .description("No file or folder in this project matches your search.")
                    .actions(
                        Button::new("table-tree-clear", "Clear search")
                            .variant(ButtonVariant::Secondary)
                            .on_click(move |_, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.query = SharedString::default();
                                    cx.notify();
                                })
                            }),
                    )
                    .into_any_element()
            } else {
                let table = Table::new("table-tree-files")
                    .data(tree.visible_data.clone())
                    .columns(columns(&this))
                    .id_key("id")
                    .density(TableDensity::Compact)
                    // Rows are separated by tint, not by rule.
                    .dividers(TableDividers::None)
                    .striped(true)
                    .text_overflow(TableTextOverflow::Truncate)
                    .plugin(
                        "tree",
                        tree.plugin
                            .clone()
                            .expand_all_control(true)
                            .row_label(|e: &RepoEntry| e.name.clone()),
                    )
                    .plugin("sort", sortable.plugin.clone())
                    .plugin("resize", resize)
                    .plugin("keyboard", keys);
                div()
                    .relative()
                    .child(body_probe)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S6)
                            .child(self.branch_bar(narrow_body, match_count, &this))
                            // One bounded object, rows reaching the border.
                            .child(Card::new().padding(SpacingStep::S0).child(table))
                            .children(readme.map(|md| {
                                self.readme_panel(md, self.selected_folder.is_none(), &this)
                            }))
                            .when(!sidebar_inline, |el| {
                                el.child(Divider::new()).child(about_panel())
                            }),
                    )
                    .into_any_element()
            };
        let mut layout = Layout::new()
            .height(LayoutHeight::Auto)
            .content_width(px(1440.))
            .header(header)
            .content(
                LayoutContent::new("table-tree-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S4)
                    .child(content),
            );
        if sidebar_inline {
            layout = layout.end(
                LayoutPanel::new("table-tree-about")
                    .width(px(296.))
                    .padding(SpacingStep::S4)
                    .role(Role::Complementary)
                    .label("About this repository")
                    .scrollable(false)
                    .child(about_panel()),
            );
        }
        scrolling_page("table-tree", layout, window, cx)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-tree", cx, |_, _| RepoPage::new())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Rolled = (&'static str, &'static str, f64, &'static str);
    type Query = (&'static str, usize, &'static [&'static str]);
    type Golden = (
        &'static [Rolled],
        &'static [(f64, &'static str)],
        &'static [&'static str],
        &'static [&'static str],
        &'static [Query],
    );

    fn flat(nodes: &[RepoEntry], out: &mut Vec<RepoEntry>) {
        for n in nodes {
            out.push(n.clone());
            flat(n.children(), out);
        }
    }

    /// Upstream's rollups, ages, search and collation, from its own functions and
    /// `localeCompare` under Node (`fixtures/table_tree.rs`).
    #[test]
    fn tree_matches_upstream() {
        let (rolled, ages, names, messages, queries): Golden = include!("fixtures/table_tree.rs");
        let tree = repo_tree();
        let up = with_rollups(&tree);
        let mut rows = Vec::new();
        flat(&up, &mut rows);
        assert_eq!(rows.len(), rolled.len());
        for (row, (id, message, at, age)) in rows.iter().zip(rolled.iter()) {
            assert_eq!(
                (
                    row.id.as_ref(),
                    row.commit_message.as_ref(),
                    row.committed_at
                ),
                (*id, *message, *at)
            );
            assert_eq!(commit_age(row.committed_at), *age, "{id}");
        }
        for (offset, want) in ages {
            assert_eq!(commit_age(NOW - offset), *want, "{offset}");
        }
        for list in [names, messages] {
            let mut sorted: Vec<&str> = list.to_vec();
            sorted.reverse();
            sorted.sort_by(|a, b| locale_cmp(a, b));
            assert_eq!(sorted, list.to_vec());
        }
        for (query, count, want) in queries {
            assert_eq!(count_matches(&up, query), *count, "{query}");
            let mut kept = Vec::new();
            flat(&with_rollups(&prune_tree(&up, query)), &mut kept);
            let got: Vec<String> = kept
                .iter()
                .map(|n| format!("{}|{}", n.id, n.committed_at))
                .collect();
            assert_eq!(got, want.to_vec(), "{query}");
        }
        assert_eq!(readme_for(&tree, None), Some(README));
        assert_eq!(readme_for(&tree, Some("docs")), Some(DOCS_README));
        assert_eq!(readme_for(&tree, Some("src")), None);
    }
}
