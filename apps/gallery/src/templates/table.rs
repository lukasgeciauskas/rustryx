//! Upstream template `table` ("Simple Table"): a workspace member roster: a sortable,
//! selectable table (name with avatar, email, role, team, status, last active, a row
//! actions menu), a header with an invite button, a selection toolbar with bulk remove and
//! more bulk actions (change role, export), and a confirmation before removing.

use std::collections::HashSet;

use gpui::{
    AnyElement, App, ClipboardItem, Context, ElementId, IntoElement, ParentElement, Render, Role,
    SharedString, Window, div, prelude::*,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::icon::IconSize;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem,
    StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::overlay::{
    AlertDialog, DropdownMenu, MenuEntry, MenuItem, MoreMenu, ToastOptions, show_toast,
};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::status::{StatusDot, StatusDotVariant};
use rustryx::components::table::{
    SelectionStateConfig, SortEntry, SortableStateConfig, Table, TableColumn, TableDensity,
    TableDividers, TableRecord, TableSelectionToolbar, TableTextOverflow, TableValue, pixel,
    proportional, use_table_selection_state, use_table_sortable_state,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::prelude::ElementSize;
use rustryx::primitives::LayerAlign;

use super::icons::{icon, outline, source};

/// Upstream `MemberRole`, in the order roles sort: by how much access they grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MemberRole {
    Owner,
    Admin,
    Editor,
    Viewer,
}

impl MemberRole {
    const ORDER: [MemberRole; 4] = [
        MemberRole::Owner,
        MemberRole::Admin,
        MemberRole::Editor,
        MemberRole::Viewer,
    ];

    /// Upstream `ROLE_LABEL`.
    fn label(self) -> &'static str {
        match self {
            MemberRole::Owner => "Owner",
            MemberRole::Admin => "Admin",
            MemberRole::Editor => "Editor",
            MemberRole::Viewer => "Viewer",
        }
    }
}

/// Upstream `MemberStatus`, in its sort order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MemberStatus {
    Active,
    Invited,
    Suspended,
}

impl MemberStatus {
    /// Upstream `STATUS_LABEL`.
    fn label(self) -> &'static str {
        match self {
            MemberStatus::Active => "Active",
            MemberStatus::Invited => "Invited",
            MemberStatus::Suspended => "Suspended",
        }
    }

    /// Upstream `STATUS_DOT_VARIANT`.
    fn dot(self) -> StatusDotVariant {
        match self {
            MemberStatus::Active => StatusDotVariant::Success,
            MemberStatus::Invited => StatusDotVariant::Warning,
            MemberStatus::Suspended => StatusDotVariant::Neutral,
        }
    }
}

/// Upstream `MemberRow`.
#[derive(Clone, Debug)]
pub struct Member {
    id: &'static str,
    name: &'static str,
    email: &'static str,
    role: MemberRole,
    team: &'static str,
    status: MemberStatus,
    last_active: &'static str,
    last_active_iso: &'static str,
}

impl TableRecord for Member {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "name" => self.name.into(),
            "email" => self.email.into(),
            "role" => self.role.label().into(),
            "team" => self.team.into(),
            "status" => self.status.label().into(),
            "lastActive" => self.last_active.into(),
            _ => TableValue::Null,
        }
    }
}

const fn member(
    id: &'static str,
    (name, email): (&'static str, &'static str),
    role: MemberRole,
    team: &'static str,
    status: MemberStatus,
    (last_active, last_active_iso): (&'static str, &'static str),
) -> Member {
    Member {
        id,
        name,
        email,
        role,
        team,
        status,
        last_active,
        last_active_iso,
    }
}

/// Upstream `initialMembers`.
const INITIAL_MEMBERS: [Member; 16] = [
    member(
        "1",
        ("Olivia Martin", "olivia.martin@example.com"),
        MemberRole::Owner,
        "Leadership",
        MemberStatus::Active,
        ("Today", "2025-07-08"),
    ),
    member(
        "2",
        ("Jackson Lee", "jackson.lee@example.com"),
        MemberRole::Admin,
        "Platform",
        MemberStatus::Active,
        ("Today", "2025-07-08"),
    ),
    member(
        "3",
        ("Isabella Nguyen", "isabella.nguyen@example.com"),
        MemberRole::Editor,
        "Design",
        MemberStatus::Active,
        ("Yesterday", "2025-07-07"),
    ),
    member(
        "4",
        ("William Kim", "william.kim@example.com"),
        MemberRole::Editor,
        "Platform",
        MemberStatus::Active,
        ("Jul 5", "2025-07-05"),
    ),
    member(
        "5",
        ("Sofia Davis", "sofia.davis@example.com"),
        MemberRole::Viewer,
        "Marketing",
        MemberStatus::Invited,
        ("Never", ""),
    ),
    member(
        "6",
        ("Mia Wilson", "mia.wilson@example.com"),
        MemberRole::Admin,
        "Design",
        MemberStatus::Active,
        ("Jul 6", "2025-07-06"),
    ),
    member(
        "7",
        ("Lucas Brown", "lucas.brown@example.com"),
        MemberRole::Editor,
        "Mobile",
        MemberStatus::Suspended,
        ("Jun 2", "2025-06-02"),
    ),
    member(
        "8",
        ("Ethan Jones", "ethan.jones@example.com"),
        MemberRole::Editor,
        "Mobile",
        MemberStatus::Active,
        ("Jul 3", "2025-07-03"),
    ),
    member(
        "9",
        ("Ava Taylor", "ava.taylor@example.com"),
        MemberRole::Viewer,
        "Finance",
        MemberStatus::Active,
        ("Jun 28", "2025-06-28"),
    ),
    member(
        "10",
        ("Noah Garcia", "noah.garcia@example.com"),
        MemberRole::Editor,
        "Platform",
        MemberStatus::Active,
        ("Today", "2025-07-08"),
    ),
    member(
        "11",
        ("Emma Rodriguez", "emma.rodriguez@example.com"),
        MemberRole::Viewer,
        "Support",
        MemberStatus::Invited,
        ("Never", ""),
    ),
    member(
        "12",
        ("Liam Patel", "liam.patel@example.com"),
        MemberRole::Admin,
        "Security",
        MemberStatus::Active,
        ("Yesterday", "2025-07-07"),
    ),
    member(
        "13",
        ("Charlotte Chen", "charlotte.chen@example.com"),
        MemberRole::Editor,
        "Marketing",
        MemberStatus::Active,
        ("Jul 1", "2025-07-01"),
    ),
    member(
        "14",
        ("James Okafor", "james.okafor@example.com"),
        MemberRole::Viewer,
        "Finance",
        MemberStatus::Suspended,
        ("May 19", "2025-05-19"),
    ),
    member(
        "15",
        ("Amelia Novak", "amelia.novak@example.com"),
        MemberRole::Editor,
        "Support",
        MemberStatus::Active,
        ("Jul 4", "2025-07-04"),
    ),
    member(
        "16",
        ("Henry Silva", "henry.silva@example.com"),
        MemberRole::Viewer,
        "Security",
        MemberStatus::Active,
        ("Jun 30", "2025-06-30"),
    ),
];

/// Upstream `pluralize`.
fn pluralize(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count != 1 { "s" } else { "" })
}

fn demo(
    body: impl Into<SharedString>,
    id: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    show_toast(ToastOptions::new(body).unique_id(id), window, cx);
}

/// The roster's state.
pub struct SimpleTable {
    members: Vec<Member>,
    selected: HashSet<SharedString>,
    /// Ids waiting on the remove confirmation; `None` while the dialog is closed.
    pending_removal: Option<Vec<SharedString>>,
    /// Kept while the dialog closes, so its heading stays through the animation.
    removal_title: SharedString,
}

impl SimpleTable {
    /// Upstream `updateMembers`.
    fn update_members(&mut self, ids: &HashSet<SharedString>, patch: impl Fn(&mut Member)) {
        for member in &mut self.members {
            if ids.contains(member.id) {
                patch(member);
            }
        }
    }

    /// Upstream `askRemoval`.
    fn ask_removal(&mut self, ids: Vec<SharedString>) {
        self.removal_title = if ids.len() == 1 {
            let name = self
                .members
                .iter()
                .find(|m| ids[0] == m.id)
                .map_or("member", |m| m.name);
            format!("Remove {name}?").into()
        } else {
            format!("Remove {}?", pluralize(ids.len(), "member")).into()
        };
        self.pending_removal = Some(ids);
    }

    /// Upstream `confirmRemoval`.
    fn confirm_removal(&mut self) {
        let Some(removed) = self.pending_removal.take() else {
            return;
        };
        self.members
            .retain(|m| !removed.iter().any(|id| id == m.id));
        for id in &removed {
            self.selected.remove(id);
        }
    }
}

impl Render for SimpleTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let sorted = use_table_sortable_state(
            "table-members-sort",
            SortableStateConfig::new(self.members.clone())
                .default_sort(vec![SortEntry::ascending("name")])
                // The display values of these columns do not sort as text.
                .comparator("role", |a: &Member, b: &Member| a.role.cmp(&b.role))
                .comparator("status", |a: &Member, b: &Member| a.status.cmp(&b.status))
                .comparator("lastActive", |a: &Member, b: &Member| {
                    a.last_active_iso.cmp(b.last_active_iso)
                }),
            window,
            cx,
        );
        let selection = use_table_selection_state(
            "table-members-selection",
            SelectionStateConfig::new(self.members.clone(), "id").selected_keys(
                self.selected.clone(),
                {
                    let this = this.clone();
                    move |next, _, cx| {
                        this.update(cx, |s, cx| {
                            s.selected = next;
                            cx.notify();
                        })
                    }
                },
            ),
            window,
            cx,
        );
        let actions = {
            let this = this.clone();
            move |member: &Member, _: &mut Window, _: &mut App| -> AnyElement {
                let m = member.clone();
                let act =
                    |f: fn(&mut SimpleTable, &Member, &mut Window, &mut Context<SimpleTable>)| {
                        let this = this.clone();
                        let m = m.clone();
                        move |window: &mut Window, cx: &mut App| {
                            this.update(cx, |s, cx| f(s, &m, window, cx))
                        }
                    };
                DropdownMenu::new(ElementId::Name(format!("table-actions-{}", m.id).into()))
                    .button_label(format!("Actions for {}", m.name))
                    .button_variant(ButtonVariant::Ghost)
                    .button_size(ElementSize::Sm)
                    .button_icon(icon(outline::MORE_HORIZONTAL).size(IconSize::Sm))
                    .icon_only(true)
                    .chevron(false)
                    .alignment(LayerAlign::End)
                    .items([
                        MenuEntry::from(
                            MenuItem::new("edit", "Edit member")
                                .icon(source(outline::EDIT))
                                .on_click(act(|_, m, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    demo(
                                        format!("Demo: editing {} would open here", m.name),
                                        format!("edit-{}", m.id),
                                        window,
                                        cx,
                                    )
                                })),
                        ),
                        MenuItem::new("copy", "Copy email")
                            .icon(source(outline::COPY))
                            .on_click(act(|_, m, window, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    m.email.to_string(),
                                ));
                                demo(
                                    format!("Copied {}", m.email),
                                    format!("copy-{}", m.id),
                                    window,
                                    cx,
                                )
                            }))
                            .into(),
                        MenuItem::new("resend", "Resend invite")
                            .icon(source(outline::MAIL))
                            .disabled(m.status != MemberStatus::Invited)
                            .on_click(act(|_, m, window, cx| {
                                // Demo only: replace this toast with the call that sends the invite.
                                demo(
                                    format!("Demo: the invite would be resent to {} here", m.email),
                                    format!("resend-{}", m.id),
                                    window,
                                    cx,
                                )
                            }))
                            .into(),
                        MenuItem::new(
                            "suspend",
                            if m.status == MemberStatus::Suspended {
                                "Reactivate member"
                            } else {
                                "Suspend member"
                            },
                        )
                        .icon(source(outline::BLOCK))
                        .disabled(m.status == MemberStatus::Invited)
                        .on_click(act(|s, m, _, cx| {
                            let next = if m.status == MemberStatus::Suspended {
                                MemberStatus::Active
                            } else {
                                MemberStatus::Suspended
                            };
                            s.update_members(&HashSet::from([SharedString::from(m.id)]), |row| {
                                row.status = next
                            });
                            cx.notify();
                        }))
                        .into(),
                        MenuEntry::Divider,
                        MenuItem::new("remove", "Remove member")
                            .icon(source(outline::DELETE))
                            .destructive(true)
                            .on_click(act(|s, m, _, cx| {
                                s.ask_removal(vec![m.id.into()]);
                                cx.notify();
                            }))
                            .into(),
                    ])
                    .into_any_element()
            }
        };
        let columns = vec![
            TableColumn::new("name")
                .header("Name")
                .width(proportional(1.))
                .sortable(true)
                .render_cell(|m: &Member, _, _| {
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .child(
                            Avatar::new(ElementId::Name(format!("table-avatar-{}", m.id).into()))
                                .name(m.name)
                                .size(AvatarSize::Sm),
                        )
                        .child(Text::new(m.name).text_type(TextType::Body).max_lines(1))
                        .into_any_element()
                }),
            TableColumn::new("email")
                .header("Email")
                .width(proportional(1.))
                .sortable(true)
                .render_cell(|m: &Member, _, _| {
                    Text::new(m.email)
                        .text_type(TextType::Body)
                        .color(TextColor::Secondary)
                        .max_lines(1)
                        .into_any_element()
                }),
            TableColumn::new("role")
                .header("Role")
                .width(pixel(112.))
                .sortable(true)
                .render_cell(|m: &Member, _, _| {
                    Text::new(m.role.label())
                        .text_type(TextType::Body)
                        .into_any_element()
                }),
            TableColumn::new("team")
                .header("Team")
                .width(pixel(128.))
                .sortable(true)
                .render_cell(|m: &Member, _, _| {
                    Text::new(m.team)
                        .text_type(TextType::Body)
                        .max_lines(1)
                        .into_any_element()
                }),
            TableColumn::new("status")
                .header("Status")
                .width(pixel(128.))
                .sortable(true)
                .render_cell(|m: &Member, _, _| {
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(StatusDot::new(
                            ElementId::Name(format!("table-status-{}", m.id).into()),
                            m.status.dot(),
                            m.status.label(),
                        ))
                        .child(Text::new(m.status.label()).text_type(TextType::Body))
                        .into_any_element()
                }),
            TableColumn::new("lastActive")
                .header("Last active")
                .width(pixel(112.))
                .sortable(true)
                .render_cell(|m: &Member, _, _| {
                    Text::new(m.last_active)
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary)
                        .into_any_element()
                }),
            TableColumn::new("actions")
                .header_element(|_, _| VisuallyHidden::new().child("Actions").into_any_element())
                .width(pixel(56.))
                .render_cell(actions),
        ];
        let state = selection.state.clone();
        let status_line = if state.has_selection {
            let keys: Vec<SharedString> = state.selected_keys.iter().cloned().collect();
            let count = keys.len();
            let remove = {
                let this = this.clone();
                let keys = keys.clone();
                move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                    this.update(cx, |s, cx| {
                        s.ask_removal(keys.clone());
                        cx.notify();
                    })
                }
            };
            let roles = MemberRole::ORDER.map(|role| {
                let this = this.clone();
                let keys: HashSet<SharedString> = keys.iter().cloned().collect();
                MenuEntry::from(
                    MenuItem::new(role.label(), role.label()).on_click(move |_, cx| {
                        this.update(cx, |s, cx| {
                            s.update_members(&keys, |row| row.role = role);
                            cx.notify();
                        })
                    }),
                )
            });
            TableSelectionToolbar::new("table-selection-toolbar", state.clone())
                .start_content(
                    Stack::horizontal()
                        .child(
                            Button::new("table-bulk-remove", "Remove")
                                .variant(ButtonVariant::Ghost)
                                .icon(icon(outline::DELETE))
                                .on_click(remove),
                        )
                        // Secondary bulk actions stay in an overflow menu so the toolbar fits
                        // a phone-width screen.
                        .child(
                            MoreMenu::new(
                                "table-bulk-more",
                                [
                                    MenuEntry::from(
                                        MenuItem::new("role", "Change role").submenu(roles),
                                    ),
                                    MenuItem::new("export", "Export")
                                        .icon(source(outline::DOWNLOAD))
                                        .on_click(move |window, cx| {
                                            // Demo only: replace this toast with the export call.
                                            demo(
                                                format!(
                                                    "Demo: {} would be exported here",
                                                    pluralize(count, "member")
                                                ),
                                                "export-members",
                                                window,
                                                cx,
                                            )
                                        })
                                        .into(),
                                ],
                            )
                            .label("More bulk actions"),
                        ),
                )
                .into_any_element()
        } else {
            Text::new(pluralize(self.members.len(), "member"))
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary)
                .into_any_element()
        };
        let header = LayoutHeader::new()
            .has_divider(true)
            .padding(SpacingStep::S4)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Stack::horizontal()
                            .wrap(StackWrap::Wrap)
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .child(
                                StackItem::new()
                                    .size(StackItemSize::Fill)
                                    .child(Heading::new(HeadingLevel::H1, "Members")),
                            )
                            .child(
                                Button::new("table-invite", "Invite member")
                                    .variant(ButtonVariant::Primary)
                                    .size(ElementSize::Lg)
                                    .icon(icon(outline::USER_ADD))
                                    .on_click(|_, window, cx| {
                                        // Demo only: replace this toast with the invite flow.
                                        demo(
                                            "Demo: the invite form would open here",
                                            "invite-member",
                                            window,
                                            cx,
                                        )
                                    }),
                            ),
                    )
                    .child(status_line),
            );
        let table = Table::new("table-members")
            .data(sorted.sorted_data.clone())
            .columns(columns)
            .id_key("id")
            .density(TableDensity::Balanced)
            .dividers(TableDividers::Rows)
            .text_overflow(TableTextOverflow::Truncate)
            .hover(true)
            .plugin(
                "selection",
                selection.plugin.row_label(|m: &Member| m.name.into()),
            )
            .plugin("sortable", sorted.plugin.clone());
        let dialog = AlertDialog::new(
            "table-remove",
            self.pending_removal.is_some(),
            self.removal_title.clone(),
            "They lose access to this workspace right away. You can invite them again later.",
            "Remove",
        )
        .on_open_change({
            let this = this.clone();
            move |open, _, cx| {
                if !open {
                    this.update(cx, |s, cx| {
                        s.pending_removal = None;
                        cx.notify();
                    })
                }
            }
        })
        .on_action(move |_, cx| {
            this.update(cx, |s, cx| {
                s.confirm_removal();
                cx.notify();
            })
        });
        div()
            .size_full()
            .child(
                Layout::new()
                    .height(LayoutHeight::Fill)
                    .header(header)
                    .content(
                        LayoutContent::new("table-content")
                            .role(Role::Main)
                            .padding(SpacingStep::S0)
                            .child(table),
                    ),
            )
            .child(dialog)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table", cx, |_, _| SimpleTable {
            members: INITIAL_MEMBERS.to_vec(),
            selected: HashSet::new(),
            pending_removal: None,
            removal_title: SharedString::default(),
        })
        .into_any_element()
}
