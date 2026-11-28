//! Upstream template `shell-side-nav` ("Side Nav Shell"): an AI assistant shell: a
//! collapsible, resizable side nav (menu, three workspaces of conversations with status
//! dots and a revealed options menu, account footer) beside a placeholder transcript and
//! composer.

use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Window, px, relative,
};
use rustryx::components::app_shell::AppShell;
use rustryx::components::container_reveal::{
    ContainerRevealOptions, ContentRevealOptions, RevealState, UseContainerRevealOptions,
    use_container_reveal,
};
use rustryx::components::containers::{Card, CardVariant};
use rustryx::components::icon::IconSize;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutFooter, LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::nav::NavIcon;
use rustryx::components::overlay::{
    AlertDialogController, AlertOptions, MenuEntry, MenuItem, MoreMenu, ToastOptions, show_toast,
};
use rustryx::components::side_nav::{
    SideNav, SideNavHeading, SideNavItem, SideNavItemCollapsible, SideNavResizableConfig,
    SideNavSection,
};
use rustryx::components::status::{StatusDot, StatusDotVariant};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};

/// Upstream `Conversation`: label, status and status label.
type Conversation = (&'static str, StatusDotVariant, &'static str);

/// Upstream `WORKSPACES`: each workspace's name and conversations. (Their icons, User,
/// Building and Code, are template icons SideNavItem cannot draw; see the module notes.)
const WORKSPACES: [(&str, [Conversation; 4]); 3] = [
    (
        "Personal",
        [
            ("Weekend trip planning", StatusDotVariant::Success, "Active"),
            (
                "Recipe ideas for the week",
                StatusDotVariant::Neutral,
                "Idle",
            ),
            (
                "Book recommendations",
                StatusDotVariant::Warning,
                "Needs review",
            ),
            ("Home workout plan", StatusDotVariant::Neutral, "Idle"),
        ],
    ),
    (
        "Acme Corp",
        [
            ("Q3 roadmap draft", StatusDotVariant::Accent, "In progress"),
            (
                "Customer onboarding flow",
                StatusDotVariant::Success,
                "Active",
            ),
            (
                "Pricing strategy review",
                StatusDotVariant::Warning,
                "Needs review",
            ),
            ("Standup summary", StatusDotVariant::Neutral, "Idle"),
        ],
    ),
    (
        "Open Source",
        [
            (
                "StyleX migration notes",
                StatusDotVariant::Accent,
                "In progress",
            ),
            (
                "Skeleton loading states",
                StatusDotVariant::Success,
                "Active",
            ),
            ("Accessibility audit", StatusDotVariant::Error, "Blocked"),
            ("Release notes v4.0", StatusDotVariant::Neutral, "Idle"),
        ],
    ),
];

const SELECTED_CHAT: &str = "StyleX migration notes";

/// Upstream `MESSAGES`: role (assistant on the start side), width fraction and height.
const MESSAGES: [(bool, f32, f32); 4] = [
    (true, 0.78, 104.),
    (false, 0.48, 48.),
    (true, 0.64, 132.),
    (false, 0.38, 40.),
];

/// Upstream `ConversationItem`: a conversation row whose options button shows on hover, on
/// focus in the row and under a coarse pointer, and stays shown while its menu is open.
#[derive(IntoElement)]
struct ConversationItem {
    conversation: Conversation,
    selected: bool,
}

impl RenderOnce for ConversationItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (label, status, status_label) = self.conversation;
        let key = |part: &str| ElementId::Name(format!("shell-side-nav-{label}-{part}").into());
        let menu_open = window.use_keyed_state(key("menu-open"), cx, |_, _| false);
        let reveal = use_container_reveal(
            key("reveal"),
            UseContainerRevealOptions::default(),
            window,
            cx,
        );
        let confirm = AlertDialogController::new(key("confirm"), window, cx);
        // Demo only: replace these toasts with the calls that act on the conversation.
        let demo = move |verb: &'static str| {
            move |window: &mut Window, cx: &mut App| {
                show_toast(
                    ToastOptions::new(format!("Demo: {label} would be {verb} here"))
                        .unique_id(format!("{verb}-{label}")),
                    window,
                    cx,
                );
            }
        };
        let delete = {
            let confirm = confirm.clone();
            move |window: &mut Window, cx: &mut App| {
                let hide = confirm.clone();
                confirm.show(
                    AlertOptions::new(
                        format!("Delete {label}?"),
                        "This demo won't delete anything.",
                        "Delete",
                        move |window, cx| {
                            hide.hide(window, cx);
                            demo("deleted")(window, cx);
                        },
                    ),
                    window,
                    cx,
                );
            }
        };
        let open = *menu_open.read(cx);
        let menu = MoreMenu::new(
            key("options"),
            [
                MenuEntry::from(MenuItem::new("pin", "Pin").on_click(demo("pinned"))),
                MenuItem::new("rename", "Rename")
                    .on_click(demo("renamed"))
                    .into(),
                MenuItem::new("archive", "Archive")
                    .on_click(demo("archived"))
                    .into(),
                MenuItem::new("delete", "Delete").on_click(delete).into(),
            ],
        )
        .size(ElementSize::Sm)
        .label("Conversation options")
        .on_open_change(move |open, _, cx| {
            menu_open.update(cx, |o, cx| {
                *o = open;
                cx.notify();
            })
        });
        reveal
            .container(ContainerRevealOptions {
                force_state: open.then_some(RevealState::Active),
                ..Default::default()
            })
            .child(
                SideNavItem::new(key("item"), label)
                    .href("#")
                    .selected(self.selected)
                    .end_content(StatusDot::new(key("status"), status, status_label))
                    .actions(reveal.content(ContentRevealOptions::default()).child(menu)),
            )
            .child(confirm.element(cx))
    }
}

fn side_nav() -> SideNav {
    SideNav::new("shell-side-nav-nav")
        .collapsible(true)
        .resizable_config(SideNavResizableConfig {
            default_width: 300.,
            min_width: 220.,
            max_width: 420.,
            ..Default::default()
        })
        .header(
            SideNavHeading::new("shell-side-nav-heading", "AI Assistant")
                .icon(NavIcon::element(icon(outline::SPARKLES).size(IconSize::Sm)))
                .heading_href("#"),
        )
        .footer(
            SideNavSection::new("shell-side-nav-account", "Account")
                .header_hidden(true)
                .child(SideNavItem::new("shell-side-nav-settings", "Settings").href("#"))
                .child(SideNavItem::new("shell-side-nav-user", "Sarah Chen").href("#")),
        )
        .child(
            SideNavSection::new("shell-side-nav-menu", "Menu")
                .header_hidden(true)
                .child(SideNavItem::new("shell-side-nav-new", "New chat").href("#"))
                .child(
                    SideNavItem::new("shell-side-nav-search", "Search")
                        .icon("search")
                        .href("#"),
                )
                .child(SideNavItem::new("shell-side-nav-library", "Library").href("#")),
        )
        .child(Divider::new())
        .child(
            SideNavSection::new("shell-side-nav-workspaces", "Workspaces")
                .header_hidden(true)
                .children(WORKSPACES.iter().map(|(name, chats)| {
                    SideNavItem::new(
                        ElementId::Name(format!("shell-side-nav-{name}").into()),
                        *name,
                    )
                    .collapsible_config(SideNavItemCollapsible {
                        default_is_collapsed: Some(false),
                        is_collapsed: None,
                        on_collapsed_change: None,
                    })
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0_5)
                            .children(chats.iter().map(|chat| ConversationItem {
                                conversation: *chat,
                                selected: chat.0 == SELECTED_CHAT,
                            })),
                    )
                })),
        )
}

/// The page.
pub fn page(_window: &mut Window, _cx: &mut App) -> AnyElement {
    AppShell::new("shell-side-nav")
        .content_padding(SpacingStep::S0)
        .side_nav(side_nav)
        .child(
            Layout::new()
                .height(LayoutHeight::Fill)
                .content_width(px(768.))
                .content(
                    LayoutContent::new("shell-side-nav-content")
                        .padding(SpacingStep::S6)
                        .child(
                            Stack::vertical().gap(SpacingStep::S5).children(
                                MESSAGES.iter().enumerate().map(
                                    |(i, (assistant, width, height))| {
                                        Stack::horizontal()
                                            .id(("shell-side-nav-message", i))
                                            .h_align(if *assistant {
                                                StackAlign::Start
                                            } else {
                                                StackAlign::End
                                            })
                                            .child(
                                                Card::new()
                                                    .variant(CardVariant::Muted)
                                                    .padding(SpacingStep::S0)
                                                    .width(relative(*width))
                                                    .height(px(*height)),
                                            )
                                    },
                                ),
                            ),
                        ),
                )
                .footer(
                    LayoutFooter::new().child(
                        Card::new()
                            .variant(CardVariant::Muted)
                            .padding(SpacingStep::S0)
                            .width(relative(1.))
                            .height(px(56.)),
                    ),
                ),
        )
        .into_any_element()
}
