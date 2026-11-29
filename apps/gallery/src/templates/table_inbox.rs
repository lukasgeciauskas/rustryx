//! Upstream template `table-inbox` ("Inbox Table"): a support inbox: category tabs with
//! unread counts, a table of conversations (an unread marker in the status gutter,
//! selection with a bulk action band, row actions that a resting pointer or focus reveals
//! over the timestamp, tags that fold into "+N"), the open conversation in a resizable side
//! pane (in place of the list below 900 px), its thread as collapsible messages with
//! attachments in a lightbox, and a compose sheet with recipients, Cc and Bcc that Reply
//! and Reply all prefill.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, ElementId, Entity, FocusHandle, Hsla,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, SharedString, Styled, Window, div,
    prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant, IconButton, SelectionMode};
use rustryx::components::collapsible::{Collapsible, CollapsibleGroup};
use rustryx::components::container_reveal::{
    ContainerReveal, ContainerRevealOptions, ContentRevealOptions, UseContainerRevealOptions,
    use_container_reveal,
};
use rustryx::components::containers::{EmptyState, Section, SectionSide, SectionVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::{TextArea, TextInput};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, LayoutPanel, SpacingStep, Stack, StackAlign,
    StackItem, StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::media::Thumbnail;
use rustryx::components::overflow::{OverflowBehavior, OverflowList};
use rustryx::components::overlay::{
    AlertDialogController, AlertOptions, BottomSheet, DialogPurpose, LightboxMedia, SheetHeight,
    use_lightbox,
};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::resizable::{
    PillPlacement, ResizableSize, ResizeDirection, ResizeHandle, UseResizable, use_resizable,
};
use rustryx::components::search::{Searchable, static_source};
use rustryx::components::status::Badge;
use rustryx::components::table::{
    BodyCellProps, BodyRowProps, ROW_STATUS_COLUMN_KEY, SelectionStateConfig, Table, TableColumn,
    TableColumnAlign, TableDensity, TableDividers, TableItem, TablePlugin, TableRecord,
    TableRowContext, TableRowStatus, TableRowStatusColor, TableTextOverflow, TableValue, pixel,
    proportional, proportional_min, use_table_row_status, use_table_selection_state,
};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{
    Heading, HeadingLevel, Justify, Text, TextColor, TextType, TextWeight, TruncateTooltip,
};
use rustryx::components::token::{Token, TokenColor};
use rustryx::components::tokenizer::Tokenizer;
use rustryx::components::toolbar::Toolbar;
use rustryx::i18n::Direction;
use rustryx::prelude::{ElementSize, LogicalStyled};

use super::container_width;
use super::icons::{icon, outline};
use super::kit::toast;

/// Upstream `Priority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Priority {
    Urgent,
    High,
    Normal,
}

impl Priority {
    /// Upstream `PRIORITY_LABEL`, its key, and `PRIORITY_COLOR` (`None` for default).
    fn parts(self) -> (&'static str, &'static str, Option<TokenColor>) {
        match self {
            Priority::Urgent => ("Urgent", "urgent", Some(TokenColor::Red)),
            Priority::High => ("High", "high", Some(TokenColor::Orange)),
            Priority::Normal => ("Normal", "normal", None),
        }
    }

    fn token(self, id: ElementId) -> Option<Token> {
        if self == Priority::Normal {
            return None;
        }
        let (label, _, color) = self.parts();
        let token = Token::new(id, label).size(ElementSize::Sm);
        Some(match color {
            Some(color) => token.color(color),
            None => token,
        })
    }
}

/// Upstream `Category`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    Inbox,
    Escalations,
    Waiting,
    Resolved,
}

/// Upstream `CATEGORIES`.
const CATEGORIES: [(Category, &str, &str); 4] = [
    (Category::Inbox, "inbox", "Inbox"),
    (Category::Escalations, "escalations", "Escalations"),
    (Category::Waiting, "waiting", "Waiting"),
    (Category::Resolved, "resolved", "Resolved"),
];

impl Category {
    fn key(self) -> &'static str {
        CATEGORIES
            .iter()
            .find(|c| c.0 == self)
            .map_or("inbox", |c| c.1)
    }

    fn from_key(key: &str) -> Category {
        CATEGORIES
            .iter()
            .find(|c| c.1 == key)
            .map_or(Category::Inbox, |c| c.0)
    }
}

/// Upstream `Attachment` (`src` under `/template-assets/`).
#[derive(Debug)]
struct Attachment {
    id: &'static str,
    name: &'static str,
    src: &'static str,
}

/// Upstream `ThreadMessage`.
#[derive(Clone, Copy, Debug)]
struct Message {
    id: &'static str,
    sender: &'static str,
    sender_email: &'static str,
    received_full: &'static str,
    body: &'static [&'static str],
    attachments: &'static [Attachment],
}

/// Upstream `Conversation`.
#[derive(Debug)]
struct Conversation {
    id: &'static str,
    category: Category,
    sender: &'static str,
    sender_email: &'static str,
    subject: &'static str,
    preview: &'static str,
    tags: &'static [&'static str],
    received_at: &'static str,
    received_full: &'static str,
    is_unread: bool,
    priority: Priority,
    #[allow(dead_code)]
    assignee: Option<&'static str>,
    body: &'static [&'static str],
    attachments: &'static [Attachment],
    replies: &'static [Message],
}

/// A row of the table: one conversation.
#[derive(Clone, Copy)]
struct Row(&'static Conversation);

impl TableRecord for Row {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.0.id.into(),
            "sender" => self.0.sender.into(),
            "subject" => self.0.subject.into(),
            "receivedAt" => self.0.received_at.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `CONVERSATIONS`: the inbox, newest first.
static CONVERSATIONS: [Conversation; 9] = [
    Conversation {
        id: "c-01",
        category: Category::Escalations,
        sender: "Priya Raman",
        sender_email: "priya.raman@northwind.example",
        subject: "Checkout returns 502 for EU customers",
        preview: "Started around 09:40 UTC. Roughly one in five card payments fails at the confirm step\u{2026}",
        tags: &["Billing", "Escalated"],
        received_at: "9:52 AM",
        received_full: "Today at 9:52 AM",
        is_unread: true,
        priority: Priority::Urgent,
        assignee: None,
        body: &[
            "Started around 09:40 UTC. Roughly one in five card payments fails at the confirm step, and only for customers billing to an EU address \u{2014} US and APAC look untouched.",
            "The response is a bare 502 with no body, so our retry logic treats it as transient and re-submits. Two customers have now been charged twice.",
            "I have paused the retry worker as a stopgap, so the double charges should stop, but the underlying failures have not.",
        ],
        attachments: &[Attachment {
            id: "c-01-a1",
            name: "northwind-checkout-eu.png",
            src: "light-home-horizontal-1.png",
        }],
        replies: &[
            Message {
                id: "c-01-r1",
                sender: "Priya Raman",
                sender_email: "priya.raman@northwind.example",
                received_full: "Today at 9:44 AM",
                body: &[
                    "Flagging early \u{2014} our payments dashboard has just lit up. No numbers yet, but the failures all look like they are on the confirm step rather than the authorisation.",
                ],
                attachments: &[],
            },
            Message {
                id: "c-01-r2",
                sender: "Lucas Meyer",
                sender_email: "lucas.meyer@support.example",
                received_full: "Today at 9:47 AM",
                body: &[
                    "Acknowledged, paging the payments on-call. Nothing on our status page, so if this is regional it is sitting under our alerting threshold.",
                    "Is it specific to one card network, or all of them?",
                ],
                attachments: &[],
            },
        ],
    },
    Conversation {
        id: "c-02",
        category: Category::Inbox,
        sender: "Marcus Feld",
        sender_email: "m.feld@harbourpoint.example",
        subject: "SSO metadata rotation \u{2014} need new certificate",
        preview: "Our IdP certificate expires Friday. Can you confirm the fingerprint before we cut over?",
        tags: &["Identity"],
        received_at: "9:31 AM",
        received_full: "Today at 9:31 AM",
        is_unread: true,
        priority: Priority::High,
        assignee: None,
        body: &[
            "Our IdP certificate expires Friday at 23:59 UTC. We have the replacement staged and can publish new metadata whenever you are ready.",
            "Before we cut over, can you confirm the SHA-256 fingerprint you have on file matches the one we published? Last rotation we mismatched and locked out 400 people for an hour.",
        ],
        attachments: &[],
        replies: &[],
    },
    Conversation {
        id: "c-03",
        category: Category::Resolved,
        sender: "Dana Osei",
        sender_email: "dana@osei-consulting.example",
        subject: "Re: Bulk export finished but the file is empty",
        preview: "Thanks \u{2014} re-running with the date filter cleared did produce rows this time.",
        tags: &["Exports"],
        received_at: "8:58 AM",
        received_full: "Today at 8:58 AM",
        is_unread: true,
        priority: Priority::Normal,
        assignee: Some("You"),
        body: &[
            "Thanks \u{2014} re-running with the date filter cleared did produce rows this time, so it looks like the filter was the culprit rather than the export itself.",
            "Worth noting the empty file still came back with a 200 and a success banner, which is what sent me down the wrong path. A warning when an export matches zero records would have saved a morning.",
        ],
        attachments: &[],
        replies: &[
            Message {
                id: "c-03-r1",
                sender: "Dana Osei",
                sender_email: "dana@osei-consulting.example",
                received_full: "Yesterday at 5:12 PM",
                body: &[
                    "Ran the full-account export this afternoon. It finished in about forty seconds and handed me a zero-byte CSV \u{2014} no header row, nothing.",
                ],
                attachments: &[],
            },
            Message {
                id: "c-03-r2",
                sender: "Marta Nowak",
                sender_email: "marta.nowak@support.example",
                received_full: "Today at 8:31 AM",
                body: &[
                    "A zero-byte file usually means the query matched no rows rather than that the export itself failed. Could you retry with the date filter cleared and tell me whether the file comes back with content?",
                ],
                attachments: &[],
            },
        ],
    },
    Conversation {
        id: "c-04",
        category: Category::Inbox,
        sender: "Tom\u{e1}s Ibarra",
        sender_email: "tomas.ibarra@meridian.example",
        subject: "Webhook retries stopped after the 3rd attempt",
        preview: "We expected five retries with backoff. Logs show three and then nothing for order 88214.",
        tags: &["Webhooks", "Bug"],
        received_at: "8:14 AM",
        received_full: "Today at 8:14 AM",
        is_unread: false,
        priority: Priority::High,
        assignee: Some("You"),
        body: &[
            "We expected five retries with exponential backoff. Logs show three attempts and then nothing for order 88214.",
            "The endpoint was returning 503 throughout, so this should have kept retrying to the documented limit. The gap in our delivery log after 08:02 is the part I cannot explain.",
        ],
        attachments: &[],
        replies: &[],
    },
    Conversation {
        id: "c-05",
        category: Category::Waiting,
        sender: "Hannah Lindqvist",
        sender_email: "h.lindqvist@varda.example",
        subject: "Homepage refresh \u{2014} three directions for your review",
        preview: "Attached the three we shortlisted. We need a decision by Thursday to hold the schedule.",
        tags: &["Design", "Review"],
        received_at: "Yesterday",
        received_full: "Yesterday at 4:22 PM",
        is_unread: false,
        priority: Priority::High,
        assignee: None,
        body: &[
            "Attached the three directions we shortlisted out of the eleven we explored. They differ in mood rather than structure, so the layout work carries over whichever one you pick.",
            "Colourful is the boldest and the furthest from the current site. Light is the safest and reads closest to the product itself. Moody photographs best but needs art direction we do not have in-house yet.",
            "We need a decision by Thursday to hold the build schedule.",
        ],
        attachments: &[
            Attachment {
                id: "a-1",
                name: "direction-1-colourful.png",
                src: "colorful-home-horizontal-1.png",
            },
            Attachment {
                id: "a-2",
                name: "direction-2-light.png",
                src: "light-home-horizontal-1.png",
            },
            Attachment {
                id: "a-3",
                name: "direction-3-moody.png",
                src: "moody-home-horizontal-1.png",
            },
        ],
        replies: &[
            Message {
                id: "c-05-r1",
                sender: "Hannah Lindqvist",
                sender_email: "h.lindqvist@varda.example",
                received_full: "Monday at 3:05 PM",
                body: &[
                    "Kicking off the homepage refresh. We have eleven explorations open; I will cut them to three before Thursday so you get something decidable rather than a mood board.",
                ],
                attachments: &[],
            },
            Message {
                id: "c-05-r2",
                sender: "Elliot Nakamura",
                sender_email: "elliot.nakamura@support.example",
                received_full: "Tuesday at 10:18 AM",
                body: &[
                    "Three is the right number. One request: hold the hero structure identical across all of them, so the thing we are judging is treatment and not layout. Last round nobody could tell which of the two they were reacting to.",
                ],
                attachments: &[],
            },
            Message {
                id: "c-05-r2b",
                sender: "Ines Duarte",
                sender_email: "i.duarte@varda.example",
                received_full: "Tuesday at 4:52 PM",
                body: &[
                    "Copy is written against the current hero, so holding the structure suits us \u{2014} I will only need to reflow if the headline slot changes length.",
                ],
                attachments: &[],
            },
            Message {
                id: "c-05-r3",
                sender: "Hannah Lindqvist",
                sender_email: "h.lindqvist@varda.example",
                received_full: "Yesterday at 11:40 AM",
                body: &[
                    "Structure is fixed across all three. Sending the moody direction on its own first \u{2014} it is the one most likely to split the room, and it reads differently without the other two beside it.",
                ],
                attachments: &[Attachment {
                    id: "c-05-r3-a1",
                    name: "moody-direction-hero.png",
                    src: "moody-home-horizontal-1.png",
                }],
            },
        ],
    },
    Conversation {
        id: "c-06",
        category: Category::Waiting,
        sender: "Owen Baptiste",
        sender_email: "obaptiste@fieldstone.example",
        subject: "Seat count says 145 but we only provisioned 120",
        preview: "Finance flagged the discrepancy on the March invoice. Can we reconcile before the 30th?",
        tags: &["Billing"],
        received_at: "Yesterday",
        received_full: "Yesterday at 11:07 AM",
        is_unread: false,
        priority: Priority::High,
        assignee: Some("You"),
        body: &[
            "Finance flagged the discrepancy on the March invoice. Our directory shows 120 provisioned seats; the invoice bills 145.",
            "My guess is deactivated accounts are still counted until the end of the billing period, but I cannot find that stated anywhere. Can we reconcile before the 30th?",
        ],
        attachments: &[],
        replies: &[],
    },
    Conversation {
        id: "c-07",
        category: Category::Inbox,
        sender: "Aiko Tanaka",
        sender_email: "aiko.tanaka@shorebird.example",
        subject: "Docs: the rate-limit page contradicts the API response header",
        preview: "Page says 600/min, header reports 300/min on our plan. One of them is wrong.",
        tags: &["Docs"],
        received_at: "Yesterday",
        received_full: "Yesterday at 9:15 AM",
        is_unread: false,
        priority: Priority::Normal,
        assignee: None,
        body: &[
            "The rate-limit page says 600 requests per minute on Scale. The X-RateLimit-Limit header on our responses reports 300.",
            "One of them is wrong, and we have sized a batch job against the larger number.",
        ],
        attachments: &[],
        replies: &[],
    },
    Conversation {
        id: "c-08",
        category: Category::Resolved,
        sender: "Reuben Cole",
        sender_email: "r.cole@atlasgrid.example",
        subject: "Re: Scheduled maintenance window confirmation",
        preview: "Confirmed for Sunday 02:00\u{2013}04:00 UTC. Nothing further needed.",
        tags: &["Ops"],
        received_at: "Mon",
        received_full: "Monday at 2:40 PM",
        is_unread: false,
        priority: Priority::Normal,
        assignee: Some("You"),
        body: &[
            "Confirmed for Sunday 02:00\u{2013}04:00 UTC. We have notified our on-call and paused the nightly sync for that window.",
            "Nothing further needed from your side.",
        ],
        attachments: &[],
        replies: &[],
    },
    Conversation {
        id: "c-09",
        category: Category::Inbox,
        sender: "Sofia Marchetti",
        sender_email: "sofia@marchetti-legal.example",
        subject: "Feature request: per-workspace retention policy",
        preview: "Our legal team needs 30-day retention on one workspace and 400 on another.",
        tags: &["Feature request"],
        received_at: "Mon",
        received_full: "Monday at 10:02 AM",
        is_unread: false,
        priority: Priority::Normal,
        assignee: None,
        body: &[
            "Our legal team needs 30-day retention on the client-intake workspace and 400 days on the matter-archive workspace.",
            "Today retention is an account-level setting, so we are stuck applying the longer policy everywhere, which is the opposite of what our counsel wants.",
        ],
        attachments: &[],
        replies: &[],
    },
];

/// Upstream `inCategory`.
fn in_category(item: &Conversation, category: Category) -> bool {
    category == Category::Inbox || item.category == category
}

/// Upstream `unreadByCategory`, in `CATEGORIES` order.
fn unread_by_category() -> [usize; 4] {
    CATEGORIES.map(|(category, _, _)| {
        CONVERSATIONS
            .iter()
            .filter(|c| c.is_unread && in_category(c, category))
            .count()
    })
}

/// Upstream `SINGLE_SURFACE_BELOW`: below this the open conversation replaces the list.
const SINGLE_SURFACE_BELOW: f32 = 900.;
/// Upstream `STACK_ROWS_BELOW`: a narrower list stacks sender over subject.
const STACK_ROWS_BELOW: f32 = 560.;
/// Upstream `TIGHTEN_COLUMNS_BELOW`: a narrower list drops the tags.
const TIGHTEN_COLUMNS_BELOW: f32 = 900.;
/// Upstream `PANE_DEFAULT_SHARE`.
const PANE_DEFAULT_SHARE: f32 = 2. / 3.;
/// Upstream `LIST_MIN_WIDTH`.
const LIST_MIN_WIDTH: f32 = 300.;
/// Upstream `PANE_MIN_WIDTH`.
const PANE_MIN_WIDTH: f32 = 440.;
/// Upstream `SELECTION_BAR_HEIGHT`.
const SELECTION_BAR_HEIGHT: f32 = 37.;
/// Upstream `MESSAGE_MEASURE`.
const MESSAGE_MEASURE: f32 = 680.;
/// Upstream `AVATAR_SIZE`: the thread's gutter.
const AVATAR_SIZE: f32 = 36.;
/// Upstream `HOVER_INTENT_MS`.
const HOVER_INTENT_MS: u64 = 90;
/// Upstream `STATUS_GUTTER_WIDTH`.
const STATUS_GUTTER_WIDTH: f32 = 36.;
/// Upstream `CELL_INSET`.
const CELL_INSET: f32 = 24.;
/// Upstream `TIMESTAMP_WIDTH`.
const TIMESTAMP_WIDTH: f32 = 76. + 16. + 4.;

/// Upstream `RowAction`: id, label, icon and whether it mirrors right to left.
type RowAction = (&'static str, &'static str, &'static str, bool);

/// Upstream `ROW_ACTIONS`.
const ROW_ACTIONS: [RowAction; 4] = [
    ("archive", "Archive", outline::ARCHIVE, false),
    ("move", "Move to folder", outline::MOVE_TO_FOLDER, false),
    ("delete", "Delete", outline::DELETE, false),
    ("reply", "Reply", outline::UNDO, true),
];
/// Upstream `THREAD_ACTIONS`: all but Reply.
const THREAD_ACTIONS: [RowAction; 3] = [ROW_ACTIONS[0], ROW_ACTIONS[1], ROW_ACTIONS[2]];
/// Upstream `NARROW_ROW_ACTIONS`: Archive and Delete.
const NARROW_ROW_ACTIONS: [RowAction; 2] = [ROW_ACTIONS[0], ROW_ACTIONS[2]];

/// Upstream `actionsWidth`: small icon buttons at a half-step gap.
fn actions_width(count: usize) -> f32 {
    count as f32 * 28. + (count as f32 - 1.) * 2.
}

/// Upstream `trailingWidth`: the Received column, wide enough for the actions over (or
/// beside, on touch) the timestamp.
fn trailing_width(action_count: usize, side_by_side: bool) -> f32 {
    let actions = actions_width(action_count);
    if side_by_side {
        actions + 4. + TIMESTAMP_WIDTH + CELL_INSET
    } else {
        actions.max(TIMESTAMP_WIDTH) + CELL_INSET
    }
}

/// Upstream `threadMessages`: the earlier replies, then the conversation's own message.
fn thread_messages(c: &'static Conversation) -> Vec<Message> {
    let mut messages = c.replies.to_vec();
    messages.push(Message {
        id: c.id,
        sender: c.sender,
        sender_email: c.sender_email,
        received_full: c.received_full,
        body: c.body,
        attachments: c.attachments,
    });
    messages
}

/// Upstream `SearchableItem` for a recipient: the address and the name.
#[derive(Clone, Debug, PartialEq)]
struct Recipient {
    id: SharedString,
    label: SharedString,
}

impl Searchable for Recipient {
    fn id(&self) -> SharedString {
        self.id.clone()
    }

    fn label(&self) -> SharedString {
        self.label.clone()
    }
}

/// Upstream `RECIPIENTS`: every sender.
fn recipients() -> Vec<Recipient> {
    CONVERSATIONS
        .iter()
        .map(|c| Recipient {
            id: c.sender_email.into(),
            label: c.sender.into(),
        })
        .collect()
}

/// Upstream `OUR_DOMAIN`: the support team's addresses.
const OUR_DOMAIN: &str = "@support.example";

/// Upstream `ComposeDraft`.
struct Draft {
    conversation_id: &'static str,
    recipients: Vec<Recipient>,
    subject: SharedString,
}

/// Upstream `replyDraft`: Reply addresses the author; Reply all adds every other
/// customer-side voice in the thread, once each.
fn reply_draft(c: &Conversation, reply_all: bool) -> Draft {
    let author = Recipient {
        id: c.sender_email.into(),
        label: c.sender.into(),
    };
    let mut recipients = vec![author];
    if reply_all {
        let mut seen: Vec<&str> = Vec::new();
        for m in c.replies {
            if m.sender_email.ends_with(OUR_DOMAIN)
                || m.sender_email == c.sender_email
                || seen.contains(&m.sender_email)
            {
                continue;
            }
            seen.push(m.sender_email);
            recipients.push(Recipient {
                id: m.sender_email.into(),
                label: m.sender.into(),
            });
        }
    }
    Draft {
        conversation_id: c.id,
        recipients,
        subject: if c.subject.starts_with("Re:") {
            c.subject.into()
        } else {
            format!("Re: {}", c.subject).into()
        },
    }
}

/// Upstream `COMPOSER_TOOLS`.
const COMPOSER_TOOLS: [(&str, &str, &str); 4] = [
    ("attach", "Attach files", outline::ATTACH),
    ("link", "Insert link", outline::LINK),
    ("image", "Insert image", outline::IMAGE),
    ("emoji", "Insert emoji", outline::EMOJI),
];

/// Upstream `chosenId`: nothing picked yet (the default applies), closed, or a pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chosen {
    Unset,
    Closed,
    Id(&'static str),
}

/// Upstream `ComposeWindow`'s state.
#[derive(Default)]
struct Compose {
    recipients: Vec<Recipient>,
    cc: Vec<Recipient>,
    bcc: Vec<Recipient>,
    has_cc: bool,
    has_bcc: bool,
    subject: SharedString,
    body: SharedString,
    conversation: Option<&'static str>,
}

/// The page's state.
struct Inbox {
    category: Category,
    chosen: Chosen,
    compose_open: bool,
    compose: Compose,
    selected: HashSet<SharedString>,
    /// Upstream `hasUserMovedPane`, `isPlacingPane` and the width the pane was last
    /// placed for.
    pane_moved: Rc<Cell<bool>>,
    pane_placing: Rc<Cell<bool>>,
    pane_placed_for: Option<f32>,
}

impl Inbox {
    /// Upstream `startReply` and the composer's draft effect: the recipients and
    /// subject follow the draft; another conversation's draft starts the rest afresh.
    fn start_reply(&mut self, draft: Draft) {
        let compose = &mut self.compose;
        compose.recipients = draft.recipients;
        compose.subject = draft.subject;
        if compose.conversation != Some(draft.conversation_id) {
            compose.cc.clear();
            compose.bcc.clear();
            compose.has_cc = false;
            compose.has_bcc = false;
            compose.body = SharedString::default();
        }
        compose.conversation = Some(draft.conversation_id);
        self.compose_open = true;
    }
}

type Update = Rc<dyn Fn(Box<dyn FnOnce(&mut Inbox)>, &mut App)>;

fn updater(this: &Entity<Inbox>) -> Update {
    let this = this.clone();
    Rc::new(move |f: Box<dyn FnOnce(&mut Inbox)>, cx: &mut App| {
        this.update(cx, |s, cx| {
            f(s);
            cx.notify();
        })
    })
}

fn rid(parts: &[&str]) -> ElementId {
    ElementId::Name(format!("table-inbox-{}", parts.join("-")).into())
}

fn action_icon(action: &RowAction, dir: Direction) -> impl IntoElement {
    let glyph = icon(action.2).size(IconSize::Sm);
    if action.3 {
        glyph.mirror_in_rtl(dir)
    } else {
        glyph
    }
}

/// An action's click: Delete asks first; the rest are demos.
fn run_action(
    action: RowAction,
    subject: &'static str,
    id: &'static str,
    confirm: &AlertDialogController,
    window: &mut Window,
    cx: &mut App,
) {
    if action.0 == "delete" {
        let hide = confirm.clone();
        confirm.show(
            AlertOptions::new(
                format!("Delete \u{201c}{subject}\u{201d}?"),
                "This demo won't delete anything.",
                "Delete",
                move |window, cx| {
                    hide.hide(window, cx);
                    toast(
                        format!("Demo: \u{201c}{subject}\u{201d} would be deleted here"),
                        format!("delete-{id}"),
                        window,
                        cx,
                    );
                },
            ),
            window,
            cx,
        );
    } else {
        // Demo only: replace this toast with the call that performs the action.
        toast(
            format!(
                "Demo: {} would run on \u{201c}{subject}\u{201d} here",
                action.1
            ),
            format!("{}-{id}", action.0),
            window,
            cx,
        );
    }
}

/// Upstream `ReceivedCell`: the timestamp, and the row's actions revealed over it (beside
/// it on touch), as the row's reveal shows them.
fn received_cell(
    c: &'static Conversation,
    actions: &'static [RowAction],
    reveal: Option<&ContainerReveal>,
    overlaid: bool,
    confirm: &AlertDialogController,
    dir: Direction,
) -> AnyElement {
    let content = |inverted: bool| {
        reveal.map_or_else(div, |r| {
            r.content(ContentRevealOptions {
                inverted,
                ..ContentRevealOptions::default()
            })
        })
    };
    let buttons = content(false)
        .flex()
        .flex_row_logical(dir)
        .items_center()
        .justify_row_end()
        .gap(px(2.))
        .when(overlaid, |el| el.flex_basis(relative(1.)).flex_shrink_0())
        .children(actions.iter().map(|action| {
            let (action, confirm) = (*action, confirm.clone());
            IconButton::new(
                rid(&["row", action.0, c.id]),
                format!("{} \u{2014} {}", action.1, c.subject),
                action_icon(&action, dir),
            )
            .variant(ButtonVariant::Ghost)
            .size(ElementSize::Sm)
            .tooltip(action.1)
            .on_click(move |_, window, cx| {
                // The row's own press opens it; a control's press stays with the control.
                cx.stop_propagation();
                run_action(action, c.subject, c.id, &confirm, window, cx)
            })
        }));
    let stamp = if overlaid { content(true) } else { div() }
        .flex()
        .flex_row_logical(dir)
        .items_center()
        .justify_row_end()
        .gap(px(4.))
        .overflow_hidden()
        .when(!c.attachments.is_empty(), |el| {
            el.child(
                icon(outline::ATTACH)
                    .size(IconSize::Sm)
                    .color(IconColor::Gray)
                    .label("Has attachments"),
            )
        })
        .child(
            Text::new(c.received_at)
                .color(TextColor::Secondary)
                .tabular_numbers(true)
                .justify(Justify::End)
                .max_lines(1)
                .truncate_tooltip(TruncateTooltip::Off)
                .weight(if c.is_unread {
                    TextWeight::Semibold
                } else {
                    TextWeight::Normal
                }),
        );
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .h_align(StackAlign::End)
        .h(px(28.))
        .child(buttons)
        .child(
            StackItem::new()
                .size(StackItemSize::Fill)
                .min_w_0()
                .child(stamp),
        )
        .into_any_element()
}

/// Upstream `ALIGN_STATUS_GUTTER`: the unread marker's gutter as wide as the thread's.
struct StatusGutter;

impl TablePlugin<Row> for StatusGutter {
    fn transform_columns(
        &self,
        columns: Vec<TableColumn<Row>>,
        _: &mut Window,
        _: &mut App,
    ) -> Vec<TableColumn<Row>> {
        columns
            .into_iter()
            .map(|column| {
                if column.key.as_ref() == ROW_STATUS_COLUMN_KEY {
                    column.width(pixel(STATUS_GUTTER_WIDTH))
                } else {
                    column
                }
            })
            .collect()
    }
}

/// Opens a conversation.
type OpenFn = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

/// Each row's reveal (upstream `useContainerReveal`, whose container is the row), made once
/// a frame from the row's focus as the table hands it to the rows' plugin: the Received
/// cell reveals the actions from it, and the row hook spreads its container on the row.
#[derive(Clone, Default)]
struct RowReveals(Rc<RefCell<HashMap<&'static str, ContainerReveal>>>);

impl RowReveals {
    /// The row's reveal this frame, reading focus inside the row (upstream
    /// `:focus-within`) through the row's handle.
    fn of(
        &self,
        id: &'static str,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> ContainerReveal {
        if let Some(reveal) = self.get(id) {
            return reveal;
        }
        let reveal = use_container_reveal(
            rid(&["reveal", id]),
            UseContainerRevealOptions::default(),
            window,
            cx,
        )
        .with_focus(focus, window, cx);
        self.0.borrow_mut().insert(id, reveal.clone());
        reveal
    }

    /// The reveal the rows' plugin made for the row this frame.
    fn get(&self, id: &str) -> Option<ContainerReveal> {
        self.0.borrow().get(id).cloned()
    }
}

/// Upstream `useInboxRows`: every row a tab stop that opens its conversation on a click,
/// Enter or Space (not on its controls), the container of its actions' reveal, and the
/// open row's cells washed.
struct InboxRows {
    open_id: Option<&'static str>,
    open: OpenFn,
    reveals: RowReveals,
    wash: Hsla,
}

impl TablePlugin<Row> for InboxRows {
    fn transforms_body(&self) -> bool {
        true
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        item: &TableItem<Row>,
        context: &TableRowContext,
        window: &mut Window,
        cx: &mut App,
    ) -> BodyRowProps {
        let id = item.data()[item.index()].0.id;
        let open = self.open.clone();
        let reveal = self.reveals.of(id, &context.focus, window, cx);
        let current = self.open_id == Some(id);
        // Upstream `tabIndex: 0`: the table tracks the row's focus (focus anywhere inside
        // it is the reveal's) and draws its ring. The row opens as the table's whole-row
        // action would (FR17): a press or key on the row itself, not on its controls.
        props.tab_stop = Some(true);
        let (click_focus, key_focus) = (context.focus.clone(), context.focus.clone());
        props.hooks.push(Box::new(move |row| {
            let open_key = open.clone();
            let row = row
                .when(current, |row| row.aria_current(gpui::AriaCurrent::True))
                .on_click(move |event, window, cx| {
                    if event.is_keyboard() || window.default_prevented() {
                        return;
                    }
                    // A nested control took the press: it holds the focus.
                    if click_focus.contains_focused(window, cx) && !click_focus.is_focused(window) {
                        return;
                    }
                    open(id, window, cx);
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let stroke = &event.keystroke;
                    if !key_focus.is_focused(window) || stroke.modifiers.modified() {
                        return;
                    }
                    if stroke.key != "enter" && stroke.key != "space" {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    if !event.is_held {
                        open_key(id, window, cx);
                    }
                });
            // Upstream `getContainerProps({hoverDelay: HOVER_INTENT_MS})` on the row.
            reveal.apply(
                row,
                ContainerRevealOptions {
                    hover_delay: Duration::from_millis(HOVER_INTENT_MS),
                    ..ContainerRevealOptions::default()
                },
            )
        }));
        props
    }

    fn transform_body_cell(
        &self,
        mut props: BodyCellProps,
        _: &TableColumn<Row>,
        item: &TableItem<Row>,
        _: &[TableColumn<Row>],
        context: &TableRowContext,
        window: &mut Window,
        cx: &mut App,
    ) -> BodyCellProps {
        let id = item.data()[item.index()].0.id;
        // The row's reveal, made before its cells render: the Received cell reads it.
        self.reveals.of(id, &context.focus, window, cx);
        if self.open_id == Some(id) {
            props.style.background = Some(self.wash.into());
        }
        props
    }
}

impl Inbox {
    /// Upstream `ThreadHistory` with `AttachmentStrip`: each message collapsible, the
    /// newest open.
    fn thread(c: &'static Conversation, window: &mut Window, cx: &mut App) -> AnyElement {
        let messages = thread_messages(c);
        let group = messages.iter().fold(
            CollapsibleGroup::new(rid(&["thread", c.id]), SelectionMode::Multiple)
                .density(ItemDensity::Spacious)
                .default_value([c.id]),
            |group, m| {
                let trigger = Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .padding_inline_end(SpacingStep::S2)
                    .child(Avatar::new(rid(&["avatar", m.id])).name(m.sender))
                    .child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::vertical()
                                .gap(SpacingStep::S0_5)
                                .child(
                                    Text::new(m.sender)
                                        .max_lines(1)
                                        .weight(TextWeight::Semibold),
                                )
                                .child(
                                    Text::new(m.sender_email)
                                        .max_lines(1)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                ),
                        ),
                    )
                    .child(
                        Text::new(m.received_full)
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    );
                let mut body = Stack::vertical()
                    .gap(SpacingStep::S3)
                    .max_w(px(MESSAGE_MEASURE))
                    .children(m.body.iter().map(|p| Text::new(*p)));
                if !m.attachments.is_empty() {
                    body = body.child(Self::attachments(m, window, cx));
                }
                group.item(
                    Collapsible::new(rid(&["message", m.id]), trigger)
                        .value(m.id)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                // Upstream `ThreadGutter`: the body lines up past the avatar.
                                .child(div().w(px(AVATAR_SIZE)).flex_shrink_0())
                                .child(StackItem::new().size(StackItemSize::Fill).child(body)),
                        ),
                )
            },
        );
        Stack::vertical()
            .gap(SpacingStep::S2)
            .child(group)
            .into_any_element()
    }

    /// Upstream `AttachmentStrip`: thumbnails that open a zoomable lightbox.
    fn attachments(m: &Message, window: &mut Window, cx: &mut App) -> AnyElement {
        let lightbox = use_lightbox(
            rid(&["lightbox", m.id]),
            m.attachments.iter().map(|a| {
                LightboxMedia::image(
                    format!("template-assets/{}", a.src),
                    format!("Attachment: {}", a.name),
                )
                .caption(a.name)
            }),
            window,
            cx,
        );
        let count = m.attachments.len();
        Stack::vertical()
            .gap(SpacingStep::S2)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S1)
                    .v_align(StackAlign::Center)
                    .child(
                        icon(outline::ATTACH)
                            .size(IconSize::Sm)
                            .color(IconColor::Gray),
                    )
                    .child(
                        Text::new(format!(
                            "{count} attachment{}",
                            if count == 1 { "" } else { "s" }
                        ))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                    ),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .wrap(StackWrap::Wrap)
                    .children(m.attachments.iter().enumerate().map(|(index, a)| {
                        let lightbox = lightbox.clone();
                        Thumbnail::new(rid(&["thumb", a.id]))
                            .src(format!("template-assets/{}", a.src))
                            .alt(format!("Preview of {}", a.name))
                            .label(a.name)
                            .on_click(move |_, window, cx| lightbox.open(index, window, cx))
                    })),
            )
            .child(lightbox.element(cx).has_zoom(true))
            .into_any_element()
    }

    /// Upstream `ConversationPane`: the subject and the thread's actions, its tags, the
    /// thread, and Reply and Reply all.
    #[allow(clippy::too_many_arguments)]
    fn conversation_pane(
        &self,
        this: &Entity<Self>,
        c: &'static Conversation,
        full: bool,
        confirm: &AlertDialogController,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let update = updater(this);
        let close = {
            let update = update.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                update(Box::new(|s| s.chosen = Chosen::Closed), cx)
            }
        };
        let thread_actions = || {
            THREAD_ACTIONS.iter().map(|action| {
                let (action, confirm) = (*action, confirm.clone());
                IconButton::new(
                    rid(&["thread-action", action.0, c.id]),
                    format!("{} \u{2014} {}", action.1, c.subject),
                    action_icon(&action, dir),
                )
                .variant(ButtonVariant::Ghost)
                .tooltip(action.1)
                .on_click(move |_, window, cx| {
                    run_action(action, c.subject, c.id, &confirm, window, cx)
                })
                .into_any_element()
            })
        };
        let top: AnyElement = if full {
            Stack::vertical()
                .gap(SpacingStep::S0)
                .child(
                    Toolbar::new("table-inbox-thread-toolbar", "Conversation")
                        .start_content(
                            Button::new("table-inbox-back", "Inbox")
                                .variant(ButtonVariant::Ghost)
                                .icon(
                                    icon(outline::ARROW_LEFT)
                                        .size(IconSize::Sm)
                                        .mirror_in_rtl(dir),
                                )
                                .on_click(close),
                        )
                        .end_content(
                            div()
                                .flex()
                                .flex_row_logical(dir)
                                .children(thread_actions()),
                        ),
                )
                .child(
                    Stack::vertical().padding_block_end(SpacingStep::S3).child(
                        Heading::new(HeadingLevel::H3, c.subject)
                            .accessibility_level(HeadingLevel::H2)
                            .max_lines(2),
                    ),
                )
                .into_any_element()
        } else {
            Stack::vertical()
                .padding_block_start(SpacingStep::S4)
                .padding_inline_start(SpacingStep::S3)
                .padding_inline_end(SpacingStep::S2)
                .child(
                    Toolbar::new("table-inbox-thread-toolbar", "Conversation")
                        .start_content(Heading::new(HeadingLevel::H2, c.subject).max_lines(2))
                        .end_content(
                            div()
                                .flex()
                                .flex_row_logical(dir)
                                .children(thread_actions())
                                .child(
                                    IconButton::new(
                                        "table-inbox-close",
                                        "Close conversation",
                                        icon(outline::CLOSE).size(IconSize::Sm),
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .tooltip("Close")
                                    .on_click(close),
                                ),
                        ),
                )
                .into_any_element()
        };
        let reply = |all: bool| {
            let update = update.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                update(Box::new(move |s| s.start_reply(reply_draft(c, all))), cx)
            }
        };
        let tags =
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .children(c.priority.token(rid(&["pane-priority", c.id])))
                .children(c.tags.iter().map(|tag| {
                    Token::new(rid(&["pane-tag", c.id, tag]), *tag).size(ElementSize::Sm)
                }));
        let pad = if full {
            SpacingStep::S0
        } else {
            SpacingStep::S6
        };
        Stack::vertical()
            .gap(SpacingStep::S0)
            .h_full()
            .child(top)
            .child(
                StackItem::new().size(StackItemSize::Fill).min_h_0().child(
                    Stack::vertical()
                        .id(rid(&["pane-scroll", if full { "full" } else { "side" }]))
                        .padding_inline(pad)
                        .padding_block_start(SpacingStep::S0)
                        .padding_block_end(pad)
                        .gap(SpacingStep::S4)
                        .scrollable(true)
                        .h_full()
                        .child(tags)
                        .child(Self::thread(c, window, cx))
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .child(div().w(px(AVATAR_SIZE)).flex_shrink_0())
                                .child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S2)
                                        .child(
                                            Button::new("table-inbox-reply", "Reply")
                                                .variant(ButtonVariant::Primary)
                                                .icon(
                                                    icon(outline::UNDO)
                                                        .size(IconSize::Sm)
                                                        .mirror_in_rtl(dir),
                                                )
                                                .on_click(reply(false)),
                                        )
                                        .child(
                                            Button::new("table-inbox-reply-all", "Reply all")
                                                .variant(ButtonVariant::Secondary)
                                                .icon(icon(outline::USERS).size(IconSize::Sm))
                                                .on_click(reply(true)),
                                        ),
                                ),
                        ),
                ),
            )
            .into_any_element()
    }

    /// Upstream `ComposeWindow`: a sheet without a scrim, so the inbox stays usable.
    fn compose_sheet(&self, this: &Entity<Self>, dir: Direction) -> BottomSheet {
        let update = updater(this);
        let set = |f: fn(&mut Compose, Vec<Recipient>)| {
            let update = update.clone();
            move |items: Vec<Recipient>, _: &mut Window, cx: &mut App| {
                update(Box::new(move |s| f(&mut s.compose, items)), cx)
            }
        };
        let field = |id: &'static str, label: &'static str, value: &[Recipient]| {
            Tokenizer::new(
                rid(&[id]),
                label,
                static_source(recipients()),
                value.to_vec(),
            )
            .label_hidden(true)
            .placeholder(label)
            .create(|text: &str| Recipient {
                id: text.to_string().into(),
                label: text.to_string().into(),
            })
        };
        let flag = |label: &'static str, f: fn(&mut Compose)| {
            let update = update.clone();
            Button::new(rid(&["show", label]), label)
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .on_click(move |_, _, cx| update(Box::new(move |s| f(&mut s.compose)), cx))
        };
        let c = &self.compose;
        let to = field("to", "Recipient", &c.recipients)
            .auto_focus(true)
            .on_change({
                let set = set(|c, v| c.recipients = v);
                move |items, _, window, cx| set(items, window, cx)
            })
            .end_content(
                div()
                    .flex()
                    .flex_row_logical(dir)
                    .when(!c.has_cc, |el| el.child(flag("Cc", |c| c.has_cc = true)))
                    .when(!c.has_bcc, |el| el.child(flag("Bcc", |c| c.has_bcc = true))),
            );
        let text_setter = |f: fn(&mut Compose, SharedString)| {
            let update = update.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                update(Box::new(move |s| f(&mut s.compose, v)), cx)
            }
        };
        let fields = Stack::vertical()
            .gap(SpacingStep::S2)
            .child(to)
            .when(c.has_cc, |el| {
                let set = set(|c, v| c.cc = v);
                el.child(
                    field("cc", "Cc", &c.cc)
                        .on_change(move |items, _, window, cx| set(items, window, cx)),
                )
            })
            .when(c.has_bcc, |el| {
                let set = set(|c, v| c.bcc = v);
                el.child(
                    field("bcc", "Bcc", &c.bcc)
                        .on_change(move |items, _, window, cx| set(items, window, cx)),
                )
            })
            .child(
                TextInput::new("table-inbox-subject", "Subject", c.subject.clone())
                    .label_hidden(true)
                    .placeholder("Subject")
                    .on_change(text_setter(|c, v| c.subject = v)),
            )
            .child(
                TextArea::new("table-inbox-body", "Message", c.body.clone())
                    .label_hidden(true)
                    .placeholder("Write your message\u{2026}")
                    .rows(8)
                    .w_full()
                    .on_change(text_setter(|c, v| c.body = v)),
            );
        let set_open = {
            let update = update.clone();
            move |open: bool, _: &mut Window, cx: &mut App| {
                // Upstream `setComposeOpen`: closing drops the draft, not what was typed.
                update(Box::new(move |s| s.compose_open = open), cx)
            }
        };
        let close = {
            let update = update.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                update(Box::new(|s| s.compose_open = false), cx)
            }
        };
        let discard = {
            let update = update.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                update(
                    Box::new(|s| {
                        s.compose = Compose::default();
                        s.compose_open = false;
                    }),
                    cx,
                )
            }
        };
        BottomSheet::new("table-inbox-compose", self.compose_open, "New message")
            .on_open_change(set_open)
            .purpose(DialogPurpose::Form)
            .height(SheetHeight::Hug)
            .scrim(false)
            .padding(SpacingStep::S0)
            .child(
                Stack::vertical().child(
                    Layout::new()
                        .height(LayoutHeight::Auto)
                        .padding(SpacingStep::S4)
                        .default_has_dividers(true)
                        .header(
                            Toolbar::new("table-inbox-compose-header", "Message")
                                .start_content(Heading::new(HeadingLevel::H2, "New message"))
                                .end_content(
                                    IconButton::new(
                                        "table-inbox-compose-close",
                                        "Close composer",
                                        icon(outline::CLOSE).size(IconSize::Sm),
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .tooltip("Close")
                                    .on_click(close),
                                ),
                        )
                        .content(
                            LayoutContent::new("table-inbox-compose-content")
                                .padding(SpacingStep::S3)
                                .child(fields),
                        )
                        .footer(
                            Toolbar::new("table-inbox-compose-footer", "Message actions")
                                .dividers([SectionSide::Top])
                                .start_content(
                                    div()
                                        .flex()
                                        .flex_row_logical(dir)
                                        .items_center()
                                        .child(
                                            Button::new("table-inbox-send", "Send")
                                                .variant(ButtonVariant::Primary)
                                                .icon(
                                                    icon(outline::SEND)
                                                        .size(IconSize::Sm)
                                                        .mirror_in_rtl(dir),
                                                )
                                                .on_click(|_, window, cx| {
                                                    toast(
                                                        "Demo: the message would send here",
                                                        "compose-send",
                                                        window,
                                                        cx,
                                                    )
                                                }),
                                        )
                                        .children(COMPOSER_TOOLS.iter().map(
                                            |(id, label, glyph)| {
                                                IconButton::new(
                                                    rid(&["tool", id]),
                                                    *label,
                                                    icon(glyph).size(IconSize::Sm),
                                                )
                                                .variant(ButtonVariant::Ghost)
                                                .tooltip(*label)
                                                .on_click(move |_, window, cx| {
                                                    toast(
                                                        format!("Demo: {label} would open here"),
                                                        format!("compose-{id}"),
                                                        window,
                                                        cx,
                                                    )
                                                })
                                            },
                                        )),
                                )
                                .end_content(
                                    IconButton::new(
                                        "table-inbox-discard",
                                        "Discard draft",
                                        icon(outline::DELETE).size(IconSize::Sm),
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .tooltip("Discard draft")
                                    .on_click(discard),
                                ),
                        ),
                ),
            )
    }
}

impl Render for Inbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let update = updater(&this);
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let dir = rustryx::i18n::use_direction(cx);
        let confirm = AlertDialogController::new("table-inbox-confirm", window, cx);
        let category = self.category;
        let visible: Vec<&'static Conversation> = CONVERSATIONS
            .iter()
            .filter(|c| in_category(c, category))
            .collect();
        let unread_counts = unread_by_category();

        // Upstream `useSurfaceWidth` on the layout and on the list.
        let (surface, surface_probe) = container_width("table-inbox-surface", window, cx);
        let surface = surface.unwrap_or(0.);
        let measured = surface > 0.;
        let single = measured && surface < SINGLE_SURFACE_BELOW;
        let default_open = if single {
            None
        } else {
            visible.first().map(|c| c.id)
        };
        let open_id = match self.chosen {
            Chosen::Closed => None,
            Chosen::Id(id) if visible.iter().any(|c| c.id == id) => Some(id),
            _ => default_open,
        };
        let open_conversation = open_id.and_then(|id| visible.iter().copied().find(|c| c.id == id));
        let pane_full = single && open_id.is_some();

        let pane = {
            let (moved, placing) = (self.pane_moved.clone(), self.pane_placing.clone());
            let mut config = UseResizable::new()
                .default_size(ResizableSize::percent(58.))
                .min_size(PANE_MIN_WIDTH)
                .on_size_change(move |_, _, _| {
                    if !placing.get() {
                        moved.set(true);
                    }
                });
            if measured {
                config = config.max_size(PANE_MIN_WIDTH.max(surface - LIST_MIN_WIDTH));
            }
            use_resizable("table-inbox-pane", config, window, cx)
        };
        // Upstream's layout effect: two thirds of the surface, until the reader moves it.
        if measured && !self.pane_moved.get() && self.pane_placed_for != Some(surface) {
            self.pane_placing.set(true);
            pane.resize((surface * PANE_DEFAULT_SHARE).round(), window, cx);
            self.pane_placing.set(false);
            self.pane_placed_for = Some(surface);
            cx.notify();
        }

        let (list, list_probe) = container_width("table-inbox-list", window, cx);
        let list = list.unwrap_or(0.);
        let stacked = list > 0. && list < STACK_ROWS_BELOW;
        let tight = list > 0. && list < TIGHTEN_COLUMNS_BELOW;
        let touch = rustryx::primitives::coarse_primary_pointer(window, cx);

        // Each row's reveal (upstream `useContainerReveal`), which the rows' plugin makes
        // from the row's focus as the table renders it.
        let reveals = RowReveals::default();
        let data: Rc<[Row]> = visible.iter().map(|c| Row(c)).collect();
        let selection = use_table_selection_state(
            "table-inbox-selection",
            SelectionStateConfig::new(data.clone(), "id").selected_keys(
                self.selected.iter().cloned(),
                {
                    let update = update.clone();
                    move |next, _, cx| update(Box::new(move |s| s.selected = next), cx)
                },
            ),
            window,
            cx,
        );
        let row_actions: &'static [RowAction] = if stacked {
            &NARROW_ROW_ACTIONS
        } else {
            &ROW_ACTIONS
        };
        let weight = |c: &Conversation| {
            if c.is_unread {
                TextWeight::Semibold
            } else {
                TextWeight::Normal
            }
        };
        let received = {
            let (reveals, confirm) = (reveals.clone(), confirm.clone());
            TableColumn::new("receivedAt")
                .header("Received")
                .width(pixel(trailing_width(row_actions.len(), touch)))
                .align(TableColumnAlign::End)
                .render_cell(move |r: &Row, _, _| {
                    let reveal = reveals.get(r.0.id);
                    received_cell(r.0, row_actions, reveal.as_ref(), !touch, &confirm, dir)
                })
        };
        let columns: Vec<TableColumn<Row>> = if stacked {
            vec![
                TableColumn::new("conversation")
                    .header("Conversation")
                    .width(proportional_min(1., 160.))
                    .render_cell(move |r: &Row, _, _| {
                        Stack::vertical()
                            .gap(SpacingStep::S0_5)
                            .child(Text::new(r.0.sender).max_lines(1).weight(weight(r.0)))
                            .child(
                                Text::new(r.0.subject)
                                    .max_lines(1)
                                    .color(TextColor::Secondary),
                            )
                            .into_any_element()
                    }),
                received,
            ]
        } else {
            let mut all = vec![
                TableColumn::new("sender")
                    .header("From")
                    .width(pixel(190.))
                    .render_cell(move |r: &Row, _, _| {
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                Avatar::new(rid(&["row-avatar", r.0.id]))
                                    .name(r.0.sender)
                                    .size(AvatarSize::Sm),
                            )
                            .child(Text::new(r.0.sender).max_lines(1).weight(weight(r.0)))
                            .into_any_element()
                    }),
                TableColumn::new("subject")
                    .header("Subject")
                    .width(proportional(3.))
                    .render_cell(move |r: &Row, _, _| {
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                StackItem::new()
                                    .size(StackItemSize::Static)
                                    .child(Text::new(r.0.subject).max_lines(1).weight(weight(r.0))),
                            )
                            .child(
                                StackItem::new().size(StackItemSize::Fill).min_w_0().child(
                                    Text::new(format!("\u{2014} {}", r.0.preview))
                                        .max_lines(1)
                                        .color(TextColor::Secondary),
                                ),
                            )
                            .into_any_element()
                    }),
            ];
            if !tight {
                all.push(
                    TableColumn::new("tags")
                        .header("Tags")
                        .width(pixel(200.))
                        .render_cell(|r: &Row, _, _| {
                            let c = r.0;
                            let mut list = OverflowList::new(rid(&["tags", c.id]))
                                .gap(SpacingStep::S1)
                                .behavior(OverflowBehavior::ObserveParent)
                                .overflow_renderer(move |hidden, _, _| {
                                    let keys: Vec<&str> =
                                        hidden.iter().filter_map(|h| h.key.as_deref()).collect();
                                    Token::new(
                                        rid(&["tags-more", c.id]),
                                        format!("+{}", hidden.len()),
                                    )
                                    .size(ElementSize::Sm)
                                    .description(keys.join(", "))
                                    .into_any_element()
                                });
                            if c.priority != Priority::Normal {
                                list = list.keyed_item(c.priority.parts().1, move |_, _| {
                                    c.priority.token(rid(&["priority", c.id])).map_or_else(
                                        || div().into_any_element(),
                                        IntoElement::into_any_element,
                                    )
                                });
                            }
                            for tag in c.tags {
                                list = list.keyed_item(*tag, move |_, _| {
                                    Token::new(rid(&["tag", c.id, tag]), *tag)
                                        .size(ElementSize::Sm)
                                        .into_any_element()
                                });
                            }
                            list.into_any_element()
                        }),
                );
            }
            all.push(received);
            all
        };
        let rows = InboxRows {
            open_id,
            open: {
                let update = update.clone();
                Rc::new(move |id, _, cx| update(Box::new(move |s| s.chosen = Chosen::Id(id)), cx))
            },
            reveals: reveals.clone(),
            wash: t.color.accent_muted,
        };
        let row_status = use_table_row_status(|r: &Row| {
            r.0.is_unread
                .then(|| TableRowStatus::color(TableRowStatusColor::Accent, "Unread"))
        });
        let mut table = Table::new("table-inbox-table")
            .data(data)
            .columns(columns)
            .id_key("id")
            .density(TableDensity::Balanced)
            .dividers(TableDividers::None)
            .hover(true)
            .text_overflow(TableTextOverflow::Truncate);
        if !stacked {
            table = table.plugin(
                "selection",
                selection
                    .plugin
                    .row_label(|r: &Row| format!("conversation from {}", r.0.sender).into())
                    .row_highlight(false),
            );
        }
        let table = table
            .plugin("rowStatus", row_status)
            .plugin("rows", rows)
            .plugin("gutter", StatusGutter);

        let selected_count = visible
            .iter()
            .filter(|c| self.selected.contains(c.id))
            .count();
        let has_selection = selected_count > 0 && !stacked;
        let unread_count = CONVERSATIONS.iter().filter(|c| c.is_unread).count();

        let set_category = |value: Category| {
            let update = update.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                update(Box::new(move |s| s.category = value), cx)
            }
        };
        let heading_row = Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .padding(SpacingStep::S4)
            .child(
                StackItem::new().size(StackItemSize::Fill).child(
                    Stack::vertical()
                        .gap(SpacingStep::S0_5)
                        .child(Heading::new(HeadingLevel::H1, "Inbox"))
                        .child(
                            Text::new(format!(
                                "{unread_count} unread of {} conversations",
                                CONVERSATIONS.len()
                            ))
                            .text_type(TextType::Supporting),
                        ),
                ),
            )
            .child(
                Button::new("table-inbox-refresh", "Refresh")
                    .variant(ButtonVariant::Ghost)
                    .icon(icon(outline::REFRESH).size(IconSize::Sm))
                    .on_click(|_, window, cx| {
                        toast("Demo: the inbox would refresh here", "refresh", window, cx)
                    }),
            )
            .child(
                Button::new("table-inbox-compose-open", "Compose")
                    .variant(ButtonVariant::Primary)
                    .icon(icon(outline::COMPOSE).size(IconSize::Sm))
                    .on_click({
                        let update = update.clone();
                        move |_, _, cx| update(Box::new(|s| s.compose_open = true), cx)
                    }),
            );
        let below: Option<AnyElement> = if pane_full {
            None
        } else if has_selection {
            let bulk = Section::new()
                .variant(SectionVariant::Muted)
                .padding_inline(SpacingStep::S3)
                .padding_block(SpacingStep::S2)
                .rounded(t.radius.element)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .min_h(px(28.))
                        .child(
                            StackItem::new().size(StackItemSize::Fill).child(
                                Stack::horizontal().gap(SpacingStep::S1).v_align(StackAlign::Center).children(
                                    THREAD_ACTIONS.iter().map(|action| {
                                        let (action, confirm) = (*action, confirm.clone());
                                        Button::new(rid(&["bulk", action.0]), action.1)
                                            .variant(ButtonVariant::Ghost)
                                            .size(ElementSize::Sm)
                                            .icon(action_icon(&action, dir))
                                            .on_click(move |_, window, cx| {
                                                if action.0 == "delete" {
                                                    let hide = confirm.clone();
                                                    confirm.show(
                                                        AlertOptions::new(
                                                            "Delete the selected conversations?",
                                                            "This demo won't delete anything.",
                                                            "Delete",
                                                            move |window, cx| {
                                                                hide.hide(window, cx);
                                                                toast(
                                                                    "Demo: the selected conversations would be deleted here",
                                                                    "bulk-delete",
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        ),
                                                        window,
                                                        cx,
                                                    );
                                                } else {
                                                    // Demo only: replace this toast with the call that performs the action.
                                                    toast(
                                                        format!(
                                                            "Demo: {} would run on the selected conversations here",
                                                            action.1
                                                        ),
                                                        format!("bulk-{}", action.0),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            })
                                    }),
                                ),
                            ),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .child(Text::new(format!(
                                    "{selected_count} {} selected",
                                    if selected_count == 1 { "conversation" } else { "conversations" }
                                )))
                                .child(
                                    Text::new("\u{2022}")
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                )
                                .child(
                                    Button::new("table-inbox-unselect", "Unselect All")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ElementSize::Sm)
                                        .on_click({
                                            let update = update.clone();
                                            move |_, _, cx| update(Box::new(|s| s.selected.clear()), cx)
                                        }),
                                ),
                        ),
                );
            // Upstream `bulkBandEnter`: the band rises a step and fades in.
            let band = if rustryx::primitives::prefers_reduced_motion(cx) {
                div().child(bulk).into_any_element()
            } else {
                let (ease, lift) = (
                    t.ease.standard,
                    f32::from(t.spacing.s3.to_pixels(window.rem_size())),
                );
                div()
                    .relative()
                    .child(bulk)
                    .with_animation(
                        "table-inbox-bulk-enter",
                        Animation::new(t.duration.medium).with_easing(move |p| ease.ease(p)),
                        move |el, delta| el.opacity(delta).top(px(lift * (1. - delta))),
                    )
                    .into_any_element()
            };
            Some(
                Stack::vertical()
                    .h(px(SELECTION_BAR_HEIGHT))
                    .v_align(StackAlign::End)
                    .padding_block_end(SpacingStep::S0_5)
                    .child(band)
                    .into_any_element(),
            )
        } else {
            let tabs = CATEGORIES.iter().zip(unread_counts).fold(
                TabList::new("table-inbox-categories", category.key())
                    .divider(true)
                    .on_change({
                        let update = update.clone();
                        move |value, _, cx| {
                            let value = Category::from_key(&value);
                            update(Box::new(move |s| s.category = value), cx)
                        }
                    }),
                |tabs, ((_, value, label), unread)| {
                    let tab = Tab::new(*value, *label);
                    tabs.tab(if unread == 0 {
                        tab
                    } else {
                        tab.end_content(
                            div()
                                .flex()
                                .child(Badge::new(unread.to_string()))
                                .child(VisuallyHidden::new().child(" unread")),
                        )
                    })
                },
            );
            Some(
                Stack::vertical()
                    .padding_inline(SpacingStep::S1)
                    .child(tabs)
                    .into_any_element(),
            )
        };
        let header = LayoutHeader::new()
            .has_divider(pane_full)
            .padding(SpacingStep::S0)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .child(heading_row)
                    .children(below),
            );

        let body: AnyElement = match open_conversation {
            Some(c) if pane_full => {
                self.conversation_pane(&this, c, true, &confirm, dir, window, cx)
            }
            _ if visible.is_empty() => Stack::vertical()
                .padding(SpacingStep::S6)
                .child(
                    EmptyState::new("Nothing here")
                        .description("No conversations in this category.")
                        .icon(icon(outline::INBOX).size(IconSize::Lg))
                        .actions(
                            Button::new("table-inbox-go-inbox", "Go to Inbox")
                                .variant(ButtonVariant::Secondary)
                                .on_click(set_category(Category::Inbox)),
                        ),
                )
                .into_any_element(),
            _ => table.into_any_element(),
        };
        let content = LayoutContent::new("table-inbox-content")
            .role(Role::Main)
            .padding(SpacingStep::S4)
            .scrollable(true)
            .child(
                div()
                    .relative()
                    .w_full()
                    .when(pane_full, |el| el.h_full())
                    .child(list_probe)
                    .child(body),
            );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .header(header)
            .content(content);
        if let Some(c) = open_conversation.filter(|_| !single) {
            layout = layout.end(
                div()
                    .flex()
                    .flex_row_logical(dir)
                    .h_full()
                    .child(
                        ResizeHandle::new("table-inbox-resize")
                            .direction(ResizeDirection::Horizontal)
                            .reversed(true)
                            .divider(true)
                            .pill_placement(PillPlacement::End)
                            .resizable(&pane)
                            .label("Resize conversation pane"),
                    )
                    .child(
                        LayoutPanel::new("table-inbox-pane")
                            .width(px(pane.size))
                            .padding(SpacingStep::S0)
                            .role(Role::Complementary)
                            .label("Conversation")
                            .child(
                                self.conversation_pane(&this, c, false, &confirm, dir, window, cx),
                            ),
                    ),
            );
        }
        div()
            .relative()
            .size_full()
            .child(surface_probe)
            .child(layout)
            .child(self.compose_sheet(&this, dir))
            .child(confirm.element(cx))
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-inbox", cx, |_, _| Inbox {
            category: Category::Inbox,
            chosen: Chosen::Unset,
            compose_open: false,
            compose: Compose::default(),
            selected: HashSet::new(),
            pane_moved: Rc::new(Cell::new(false)),
            pane_placing: Rc::new(Cell::new(false)),
            pane_placed_for: None,
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Reply = (&'static str, &'static [&'static str]);
    type Golden = (
        [usize; 4],
        [&'static [&'static str]; 4],
        [f32; 4],
        [&'static [&'static str]; 9],
        [(Reply, Reply); 9],
        [(&'static str, &'static [&'static str]); 5],
    );

    /// Upstream's unread counts, category filter, column widths, thread order, reply
    /// drafts and recipient search, against Node (`fixtures/table_inbox.rs`).
    #[test]
    fn inbox_matches_upstream() {
        let (unread, visible, widths, threads, replies, searches): Golden =
            include!("fixtures/table_inbox.rs");
        assert_eq!(unread_by_category(), unread);
        for ((category, _, _), ids) in CATEGORIES.iter().zip(visible) {
            let got: Vec<&str> = CONVERSATIONS
                .iter()
                .filter(|c| in_category(c, *category))
                .map(|c| c.id)
                .collect();
            assert_eq!(got, ids);
        }
        assert_eq!(
            [
                trailing_width(4, false),
                trailing_width(4, true),
                trailing_width(2, false),
                trailing_width(2, true)
            ],
            widths
        );
        for (c, ids) in CONVERSATIONS.iter().zip(threads) {
            let got: Vec<&str> = thread_messages(c).iter().map(|m| m.id).collect();
            assert_eq!(got, ids);
        }
        for (c, (one, all)) in CONVERSATIONS.iter().zip(replies) {
            for ((subject, to), reply_all) in [(one, false), (all, true)] {
                let draft = reply_draft(c, reply_all);
                assert_eq!(draft.subject.as_ref(), subject);
                let got: Vec<&str> = draft.recipients.iter().map(|r| r.id.as_ref()).collect();
                assert_eq!(got, to);
            }
        }
        for (query, ids) in searches {
            let q = query.to_lowercase();
            let got: Vec<SharedString> = recipients()
                .into_iter()
                .filter(|r| r.label.to_lowercase().contains(&q))
                .map(|r| r.id)
                .collect();
            assert_eq!(got, ids, "{query}");
        }
    }
}
