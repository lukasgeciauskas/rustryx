//! Upstream template `messaging-shell` ("Messaging Shell"): the frame of a team messaging
//! tool: a side nav (workspace, jump-to search, channels and direct messages with presence
//! and unread badges), the message stream on the Chat components with a composer, and a
//! thread panel (a drawer at 1024 px and below) with its own composer.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, SharedString, Window,
    div, prelude::*, px,
};
use rustryx::components::app_shell::AppShell;
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::chat::{
    ChatBubbleGroup, ChatComposer, ChatDensity, ChatLayout, ChatMessage, ChatMessageBubble,
    ChatMessageList, ChatMessageMetadata, ChatMessageSender,
};
use rustryx::components::containers::EmptyState;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutFooter, LayoutHeader, LayoutHeight, LayoutPanel,
    SpacingStep, Stack, StackAlign, StackItem, StackItemSize,
};
use rustryx::components::overlay::{Drawer, ToastOptions, show_toast};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::side_nav::{
    SideNav, SideNavHeading, SideNavItem, SideNavResizableConfig, SideNavSection,
};
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::time::{Timestamp, TimestampFormat};
use rustryx::i18n::date::{PlainDate, PlainDateTime, PlainTime};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::max_width;

/// Upstream `USERS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum User {
    Mira,
    Devon,
    Sasha,
    You,
}

impl User {
    fn name(self) -> &'static str {
        match self {
            User::Mira => "Mira Chen",
            User::Devon => "Devon Park",
            User::Sasha => "Sasha Ortiz",
            User::You => "Riley Quinn",
        }
    }
}

/// Upstream `Presence`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presence {
    Online,
    Busy,
    Offline,
}

impl Presence {
    /// Upstream `PRESENCE_VARIANT`.
    fn variant(self) -> StatusDotVariant {
        match self {
            Presence::Online => StatusDotVariant::Success,
            Presence::Busy => StatusDotVariant::Error,
            Presence::Offline => StatusDotVariant::Neutral,
        }
    }

    /// Upstream `PRESENCE_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Presence::Online => "Online",
            Presence::Busy => "Busy",
            Presence::Offline => "Offline",
        }
    }
}

/// Upstream `CHANNELS`: id (also the name), topic and unread count.
const CHANNELS: [(&str, &str, usize); 4] = [
    (
        "design-systems",
        "Component APIs, tokens, and release coordination",
        0,
    ),
    ("frontend-guild", "Cross-team frontend practices", 4),
    ("releases", "Release announcements and rollbacks", 12),
    ("random", "Everything else", 0),
];

/// Upstream `DIRECT_MESSAGES`: id, user, presence and unread count.
const DIRECT_MESSAGES: [(&str, User, Presence, usize); 3] = [
    ("dm-mira", User::Mira, Presence::Online, 0),
    ("dm-devon", User::Devon, Presence::Busy, 2),
    ("dm-sasha", User::Sasha, Presence::Offline, 0),
];

/// Upstream `StreamMessage`: one group of consecutive bubbles from one sender.
#[derive(Clone)]
struct StreamMessage {
    conversation: SharedString,
    id: SharedString,
    user: User,
    time: SharedString,
    bubbles: Vec<SharedString>,
}

/// Upstream `ThreadReply`, with the message group it answers.
#[derive(Clone)]
struct ThreadReply {
    root: SharedString,
    id: SharedString,
    user: User,
    time: SharedString,
    text: SharedString,
}

fn msg(conversation: &str, id: &str, user: User, time: &str, bubbles: &[&str]) -> StreamMessage {
    StreamMessage {
        conversation: conversation.to_string().into(),
        id: id.to_string().into(),
        user,
        time: time.to_string().into(),
        bubbles: bubbles
            .iter()
            .map(|b| SharedString::from(b.to_string()))
            .collect(),
    }
}

fn reply(root: &str, id: &str, user: User, time: &str, text: &str) -> ThreadReply {
    ThreadReply {
        root: root.to_string().into(),
        id: id.to_string().into(),
        user,
        time: time.to_string().into(),
        text: text.to_string().into(),
    }
}

/// The current local time as ISO, for a message sent in the page.
fn now_iso() -> SharedString {
    PlainDateTime::new(PlainDate::today(), PlainTime::now())
        .to_iso(true)
        .into()
}

fn timestamp(id: &str, time: &SharedString) -> Timestamp {
    Timestamp::new(
        ElementId::Name(format!("messaging-shell-time-{id}").into()),
        rustryx::components::time::TimestampValue::Iso(time.clone()),
    )
    .format(TimestampFormat::Time)
}

/// Upstream `ThreadReplyRow`.
fn thread_reply_row(id: &str, user: User, time: &SharedString, text: &SharedString) -> Stack {
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Start)
        .child(
            Avatar::new(ElementId::Name(
                format!("messaging-shell-reply-avatar-{id}").into(),
            ))
            .name(user.name())
            .size(AvatarSize::Sm),
        )
        .child(
            StackItem::new().size(StackItemSize::Fill).child(
                Stack::vertical()
                    .gap(SpacingStep::S0_5)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                Text::new(user.name())
                                    .text_type(TextType::Body)
                                    .weight(TextWeight::Bold),
                            )
                            .child(
                                timestamp(id, time)
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    )
                    .child(Text::new(text.clone()).text_type(TextType::Body)),
            ),
        )
}

fn demo(what: String, window: &mut Window, cx: &mut App) {
    // Demo only: replace these toasts with the calls that open the real views.
    show_toast(
        ToastOptions::new(format!("Demo: {what} would open here")).unique_id(what),
        window,
        cx,
    );
}

/// The shell's state.
pub struct MessagingShell {
    conversation: SharedString,
    messages: Vec<StreamMessage>,
    threads: Vec<ThreadReply>,
    unread: Vec<(SharedString, usize)>,
    thread_id: Option<SharedString>,
    thread_drawer_open: bool,
    search: SharedString,
}

impl MessagingShell {
    fn new() -> Self {
        MessagingShell {
            conversation: "design-systems".into(),
            messages: vec![
                msg(
                    "design-systems",
                    "m1",
                    User::Mira,
                    "2026-06-30T09:12:00",
                    &[
                        "Morning! The Timestamp component now supports a `system_date` format, worth switching the audit log over.",
                        "I put the migration notes in the wiki under Decisions.",
                    ],
                ),
                msg(
                    "design-systems",
                    "m2",
                    User::Devon,
                    "2026-06-30T09:15:00",
                    &["Nice. Does that unblock the incident console timeline work?"],
                ),
                msg(
                    "design-systems",
                    "m3",
                    User::You,
                    "2026-06-30T09:17:00",
                    &[
                        "It does. I will pick that up after the template review.",
                        "One question on the List density defaults: should channel sidebars use compact or balanced? The spec shows both.",
                    ],
                ),
                msg(
                    "design-systems",
                    "m4",
                    User::Sasha,
                    "2026-06-30T09:24:00",
                    &[
                        "Heads up: the token sync job ran clean overnight, no drift between core and the theme packages.",
                    ],
                ),
                msg(
                    "design-systems",
                    "m5",
                    User::Mira,
                    "2026-06-30T09:26:00",
                    &["Great, closing out the drift task then."],
                ),
                msg(
                    "frontend-guild",
                    "g1",
                    User::Devon,
                    "2026-06-30T08:40:00",
                    &["Guild sync moved to Thursday this week to avoid the release freeze."],
                ),
                msg(
                    "frontend-guild",
                    "g2",
                    User::You,
                    "2026-06-30T08:44:00",
                    &["Works for me. The agenda doc is updated."],
                ),
                msg(
                    "dm-mira",
                    "d1",
                    User::Mira,
                    "2026-06-30T08:05:00",
                    &["Can you review the density note before standup?"],
                ),
                msg(
                    "dm-mira",
                    "d2",
                    User::You,
                    "2026-06-30T08:07:00",
                    &["On it, I will leave comments inline."],
                ),
                msg(
                    "dm-devon",
                    "d3",
                    User::Devon,
                    "2026-06-30T09:30:00",
                    &[
                        "Pushed the timeline fix to a branch.",
                        "Want to pair on the review after lunch?",
                    ],
                ),
            ],
            threads: vec![
                reply(
                    "m3",
                    "t1",
                    User::Mira,
                    "2026-06-30T09:19:00",
                    "Compact for navigation surfaces. Balanced is for content lists where descriptions carry weight.",
                ),
                reply(
                    "m3",
                    "t2",
                    User::Devon,
                    "2026-06-30T09:21:00",
                    "Agreed. The sidebar rows here are a good reference implementation.",
                ),
            ],
            unread: CHANNELS
                .iter()
                .map(|(id, _, n)| (SharedString::from(*id), *n))
                .chain(
                    DIRECT_MESSAGES
                        .iter()
                        .map(|(id, _, _, n)| (SharedString::from(*id), *n)),
                )
                .collect(),
            thread_id: Some("m3".into()),
            thread_drawer_open: false,
            search: SharedString::default(),
        }
    }

    fn replies(&self, root: &str) -> Vec<&ThreadReply> {
        self.threads.iter().filter(|r| r.root == root).collect()
    }

    /// Upstream `openConversation`.
    fn open_conversation(&mut self, id: &str) {
        self.conversation = id.to_string().into();
        self.thread_id = None;
        for (k, n) in &mut self.unread {
            if k == id {
                *n = 0;
            }
        }
    }

    /// Upstream `sendMessage`.
    fn send_message(&mut self, text: &str) {
        let body = text.trim();
        if body.is_empty() {
            return;
        }
        let count = self
            .messages
            .iter()
            .filter(|m| m.conversation == self.conversation)
            .count();
        self.messages.push(StreamMessage {
            conversation: self.conversation.clone(),
            id: format!("sent-{}-{count}", self.conversation).into(),
            user: User::You,
            time: now_iso(),
            bubbles: vec![body.to_string().into()],
        });
    }

    /// Upstream `sendReply`.
    fn send_reply(&mut self, text: &str) {
        let body = text.trim();
        let Some(root) = self.thread_id.clone() else {
            return;
        };
        if body.is_empty() {
            return;
        }
        let count = self.replies(&root).len();
        self.threads.push(ThreadReply {
            root: root.clone(),
            id: format!("reply-{root}-{count}").into(),
            user: User::You,
            time: now_iso(),
            text: body.to_string().into(),
        });
    }
}

impl Render for MessagingShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let narrow = max_width(1024., cx);
        let channel = CHANNELS.iter().find(|(id, _, _)| self.conversation == *id);
        let dm = DIRECT_MESSAGES
            .iter()
            .find(|(id, _, _, _)| self.conversation == *id);
        let title: SharedString = match (channel, dm) {
            (Some((name, _, _)), _) => (*name).into(),
            (None, Some((_, user, _, _))) => user.name().into(),
            _ => User::You.name().into(),
        };
        let stream: Vec<StreamMessage> = self
            .messages
            .iter()
            .filter(|m| m.conversation == self.conversation)
            .cloned()
            .collect();
        let thread_root = self
            .thread_id
            .as_ref()
            .and_then(|id| stream.iter().find(|m| &m.id == id))
            .cloned();
        let query = self.search.trim().to_lowercase();

        let side_nav = {
            let this = this.clone();
            let unread: Vec<(SharedString, usize)> = self.unread.clone();
            let conversation = self.conversation.clone();
            let search = self.search.clone();
            move || {
                let count = |id: &str| unread.iter().find(|(k, _)| k == id).map_or(0, |(_, n)| *n);
                let open = |id: &'static str| {
                    let this = this.clone();
                    move |_: &mut Window, cx: &mut App| {
                        this.update(cx, |s, cx| {
                            s.open_conversation(id);
                            cx.notify();
                        })
                    }
                };
                let set_search = {
                    let this = this.clone();
                    move |v: SharedString, _: &mut Window, cx: &mut App| {
                        this.update(cx, |s, cx| {
                            s.search = v;
                            cx.notify();
                        })
                    }
                };
                SideNav::new("messaging-shell-nav")
                    .resizable_config(SideNavResizableConfig {
                        default_width: 260.,
                        min_width: 220.,
                        max_width: 360.,
                        ..Default::default()
                    })
                    .header(
                        SideNavHeading::new("messaging-shell-heading", "Astryx HQ")
                            .icon(
                                Avatar::new("messaging-shell-workspace")
                                    .name("Astryx HQ")
                                    .size(AvatarSize::Sm),
                            )
                            .header_end_content(
                                IconButton::new(
                                    "messaging-shell-new",
                                    "New message",
                                    icon(outline::COMPOSE)
                                        .size(IconSize::Sm)
                                        .color(IconColor::Inherit),
                                )
                                .tooltip("New message")
                                .variant(ButtonVariant::Ghost)
                                .size(ElementSize::Sm)
                                .on_click(|_, window, cx| demo("A new message".into(), window, cx)),
                            ),
                    )
                    .top_content(
                        TextInput::new("messaging-shell-jump", "Jump to", search.clone())
                            .label_hidden(true)
                            .placeholder("Jump to...")
                            .on_change(set_search)
                            .start_icon(icon(outline::SEARCH))
                            .clear(true),
                    )
                    .footer(
                        SideNavSection::new("messaging-shell-account", "Account")
                            .header_hidden(true)
                            .child(
                                SideNavItem::new("messaging-shell-preferences", "Preferences")
                                    .on_click(|window, cx| demo("Preferences".into(), window, cx)),
                            ),
                    )
                    .child(
                        SideNavSection::new("messaging-shell-channels", "Channels").children(
                            CHANNELS
                                .iter()
                                .filter(|(name, _, _)| name.to_lowercase().contains(&query))
                                .map(|(id, _, _)| {
                                    let n = count(id);
                                    SideNavItem::new(
                                        ElementId::Name(format!("messaging-shell-{id}").into()),
                                        *id,
                                    )
                                    .selected(conversation == *id)
                                    .on_click(open(id))
                                    .when(n > 0, |item| {
                                        item.end_content(
                                            Badge::new(n.to_string())
                                                .variant(BadgeVariant::Neutral),
                                        )
                                    })
                                }),
                        ),
                    )
                    .child(
                        SideNavSection::new("messaging-shell-dms", "Direct messages").children(
                            DIRECT_MESSAGES
                                .iter()
                                .filter(|(_, user, _, _)| {
                                    user.name().to_lowercase().contains(&query)
                                })
                                .map(|(id, user, presence, _)| {
                                    let n = count(id);
                                    SideNavItem::new(
                                        ElementId::Name(format!("messaging-shell-{id}").into()),
                                        user.name(),
                                    )
                                    .selected(conversation == *id)
                                    .on_click(open(id))
                                    .end_content(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .v_align(StackAlign::Center)
                                            .child(StatusDot::new(
                                                ElementId::Name(
                                                    format!("messaging-shell-presence-{id}").into(),
                                                ),
                                                presence.variant(),
                                                presence.label(),
                                            ))
                                            .when(n > 0, |el| {
                                                el.child(
                                                    Badge::new(n.to_string())
                                                        .variant(BadgeVariant::Neutral),
                                                )
                                            }),
                                    )
                                }),
                        ),
                    )
            }
        };

        let thread_view = thread_root.map(|root| {
            let replies: Vec<ThreadReply> = self.replies(&root.id).into_iter().cloned().collect();
            let last = root.bubbles.last().cloned().unwrap_or_default();
            let subtitle: SharedString = match channel {
                Some((name, _, _)) => format!("#{name}").into(),
                None => title.clone(),
            };
            let close = this.clone();
            let send = this.clone();
            Layout::new()
                .height(LayoutHeight::Fill)
                .header(
                    LayoutHeader::new()
                        .has_divider(true)
                        .padding(SpacingStep::S3)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(
                                    StackItem::new().size(StackItemSize::Fill).child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S0)
                                            .child(Heading::new(HeadingLevel::H4, "Thread"))
                                            .child(
                                                Text::new(subtitle)
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary)
                                                    .max_lines(1),
                                            ),
                                    ),
                                )
                                .child(
                                    IconButton::new(
                                        "messaging-shell-close-thread",
                                        "Close thread",
                                        icon(outline::CLOSE)
                                            .size(IconSize::Sm)
                                            .color(IconColor::Inherit),
                                    )
                                    .tooltip("Close thread")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ElementSize::Sm)
                                    .on_click(
                                        move |_, _, cx| {
                                            close.update(cx, |s, cx| {
                                                s.thread_id = None;
                                                s.thread_drawer_open = false;
                                                cx.notify();
                                            })
                                        },
                                    ),
                                ),
                        ),
                )
                .content(
                    LayoutContent::new("messaging-shell-thread")
                        .padding(SpacingStep::S3)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .child(thread_reply_row(&root.id, root.user, &root.time, &last))
                                .child(Divider::new())
                                .children(
                                    replies
                                        .iter()
                                        .map(|r| thread_reply_row(&r.id, r.user, &r.time, &r.text)),
                                ),
                        ),
                )
                .footer(
                    LayoutFooter::new().padding(SpacingStep::S3).child(
                        ChatComposer::new("messaging-shell-reply", move |text, _, cx| {
                            send.update(cx, |s, cx| {
                                s.send_reply(&text);
                                cx.notify();
                            })
                        })
                        .placeholder("Reply in thread"),
                    ),
                )
        });

        let groups = stream.iter().map(|message| {
            let is_self = message.user == User::You;
            let last = message.bubbles.len().saturating_sub(1);
            let replies = self.replies(&message.id).len();
            let id = message.id.clone();
            let open_thread = this.clone();
            let mut chat = ChatMessage::new(
                ElementId::Name(format!("messaging-shell-message-{id}").into()),
                if is_self {
                    ChatMessageSender::User
                } else {
                    ChatMessageSender::Assistant
                },
            );
            if !is_self {
                chat = chat.avatar(
                    Avatar::new(ElementId::Name(
                        format!("messaging-shell-avatar-{id}").into(),
                    ))
                    .name(message.user.name())
                    .size(AvatarSize::Md),
                );
            }
            chat.children(message.bubbles.iter().enumerate().map(|(index, text)| {
                let mut bubble = ChatMessageBubble::new();
                if message.bubbles.len() > 1 {
                    bubble = bubble.group(if index == 0 {
                        ChatBubbleGroup::First
                    } else if index == last {
                        ChatBubbleGroup::Last
                    } else {
                        ChatBubbleGroup::Middle
                    });
                }
                if !is_self && index == 0 {
                    bubble = bubble.name(Text::new(message.user.name()));
                }
                if index == last {
                    let mut metadata =
                        ChatMessageMetadata::new().timestamp(timestamp(&message.id, &message.time));
                    if replies > 0 {
                        let open_thread = open_thread.clone();
                        let id = id.clone();
                        metadata = metadata.footer(
                            Button::new(
                                ElementId::Name(format!("messaging-shell-replies-{id}").into()),
                                if replies == 1 {
                                    "1 reply".to_string()
                                } else {
                                    format!("{replies} replies")
                                },
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .on_click(move |_, _, cx| {
                                open_thread.update(cx, |s, cx| {
                                    s.thread_id = Some(id.clone());
                                    s.thread_drawer_open = true;
                                    cx.notify();
                                })
                            }),
                        );
                    }
                    bubble = bubble.metadata(metadata);
                }
                bubble.child(text.clone())
            }))
        });
        let list = (!stream.is_empty()).then(|| {
            ChatMessageList::new("messaging-shell-stream")
                .density(ChatDensity::Balanced)
                .children(groups)
        });
        let send = this.clone();
        let composer = ChatComposer::new("messaging-shell-composer", move |text, _, cx| {
            send.update(cx, |s, cx| {
                s.send_message(&text);
                cx.notify();
            })
        })
        .placeholder(match channel {
            Some((name, _, _)) => format!("Message #{name}"),
            None => format!("Message {title}"),
        });
        let header = LayoutHeader::new()
            .has_divider(true)
            .padding(SpacingStep::S3)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .child(match channel {
                        Some(_) => icon(outline::CHANNEL).size(IconSize::Sm).into_any_element(),
                        None => Avatar::new("messaging-shell-dm-avatar")
                            .name(title.clone())
                            .size(AvatarSize::Sm)
                            .into_any_element(),
                    })
                    .child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .child(Heading::new(HeadingLevel::H3, title.clone()))
                                .child(
                                    Text::new(match (channel, dm) {
                                        (Some((_, topic, _)), _) => (*topic).to_string(),
                                        (None, Some((_, _, presence, _))) => {
                                            presence.label().to_string()
                                        }
                                        _ => Presence::Offline.label().to_string(),
                                    })
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary)
                                    .max_lines(1),
                                ),
                        ),
                    )
                    .when_some(channel, |el, (name, _, _)| {
                        el.child(
                            IconButton::new(
                                "messaging-shell-members",
                                "Members",
                                icon(outline::TEAM)
                                    .size(IconSize::Sm)
                                    .color(IconColor::Inherit),
                            )
                            .tooltip("Members")
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .on_click(move |_, window, cx| {
                                demo(format!("The #{name} member list"), window, cx)
                            }),
                        )
                    }),
            );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .header(header)
            .content(
                LayoutContent::new("messaging-shell-content").padding(SpacingStep::S0).scrollable(false).child(
                    Stack::vertical().h_full().child(
                        ChatLayout::new("messaging-shell-chat", composer)
                            .empty_state(
                                EmptyState::new("No messages yet")
                                    .icon(icon(outline::INBOX).size(IconSize::Lg))
                                    .description("Start the conversation. Messages posted here are visible to everyone in it."),
                            )
                            .children(list),
                    ),
                ),
            );
        let drawer_open = narrow && self.thread_drawer_open && thread_view.is_some();
        let (panel, drawer_body) = if narrow {
            (None, thread_view)
        } else {
            (thread_view, None)
        };
        if let Some(view) = panel {
            layout = layout.end(
                LayoutPanel::new("messaging-shell-thread-panel")
                    .width(px(340.))
                    .padding(SpacingStep::S0)
                    .has_divider(true)
                    .child(view),
            );
        }
        let drawer = Drawer::new("messaging-shell-thread-drawer", drawer_open, "Thread")
            .on_open_change(move |open, _, cx| {
                this.update(cx, |s, cx| {
                    s.thread_drawer_open = open;
                    cx.notify();
                })
            })
            .width(px(360.))
            .padding(SpacingStep::S0)
            .children(drawer_body);
        AppShell::new("messaging-shell")
            .content_padding(SpacingStep::S0)
            .side_nav(side_nav)
            .child(div().size_full().child(layout).child(drawer))
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-messaging-shell", cx, |_, _| MessagingShell::new())
        .into_any_element()
}
