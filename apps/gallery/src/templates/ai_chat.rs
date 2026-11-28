//! Upstream template `ai-chat` ("AI Chat"): a conversation with a coding agent: user
//! messages with file tokens and mentions, assistant replies with tool calls, Markdown,
//! code blocks and a results table, system messages, a composer with mention and attach
//! actions and an ask or edit mode, and a design document artifact that opens in a
//! resizable side panel (a full-screen dialog at 767 px and below).

use gpui::{
    AnyElement, App, ClipboardItem, Context, ElementId, IntoElement, ParentElement, Render, Role,
    Styled, Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::chat::{
    ChatBubbleGroup, ChatComposer, ChatComposerInput, ChatComposerToken, ChatDensity, ChatLayout,
    ChatMessage, ChatMessageBubble, ChatMessageBubbleVariant, ChatMessageList, ChatMessageMetadata,
    ChatMessageSender, ChatMessageStatus, ChatSystemMessage, ChatSystemMessageVariant,
    ChatTokenizedText, ChatToolCallItem, ChatToolCallStatus, ChatToolCalls,
};
use rustryx::components::code_block::CodeBlock;
use rustryx::components::containers::{
    Card, CardVariant, ClickableCard, Section, SectionSide, SectionVariant,
};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem, StackItemSize,
    VisuallyHidden,
};
use rustryx::components::markdown::{Markdown, MarkdownDensity};
use rustryx::components::overlay::{
    Dialog, DialogHeader, DialogPurpose, DialogVariant, DropdownMenu, MenuEntry, MenuItem, MoreMenu,
};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::resizable::{
    PillPlacement, ResizeDirection, ResizeHandle, UseResizable, use_resizable,
};
use rustryx::components::status::BadgeVariant;
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextElement, TextType, TextWeight,
};
use rustryx::components::time::{Timestamp, TimestampFormat, TimestampValue};
use rustryx::components::token::Token;
use rustryx::components::toolbar::Toolbar;
use rustryx::prelude::{ElementSize, LogicalStyled};
use rustryx::primitives::announce::{Politeness, announce};

use super::container_width;
use super::icons::{icon, outline, source};
use super::kit::toast;

/// Upstream `MOBILE_MAX_WIDTH`: at this width and below the split pane is one chat column.
const MOBILE_MAX_WIDTH: f32 = 767.;

/// Upstream `ARTIFACT_TITLE`.
const ARTIFACT_TITLE: &str = "JWT Token Refresh: Design & Rollout";

/// Upstream `ARTIFACT_SUBTITLE`.
const ARTIFACT_SUBTITLE: &str = "Document · Updated just now";

/// Upstream `ARTIFACT_CONTENT`: the design document.
const ARTIFACT_CONTENT: &str = r#"## Overview

Our API gateway authenticates every request with a short-lived JWT access token. Until now, an expired token meant an immediate `401` — even when the user still held a valid refresh token. This document describes the silent-refresh flow we just shipped and how we're rolling it out.

## The Problem

Token validation ran **before** any refresh logic, so the middleware rejected expired tokens outright:

1. A request arrives with an expired access token
2. `validateToken()` throws `TokenExpiredError`
3. The catch block returns `401` — `refreshToken()` is never reached

The result was users getting logged out whenever an access token lapsed mid-session.

## The Fix

The middleware now catches `TokenExpiredError` specifically and attempts a silent refresh before rejecting. On success it reissues an access token and continues the request; on failure it falls back to `401`.

- **Transparent** — valid sessions never see an interruption
- **Safe** — a missing or invalid refresh token still returns `401`
- **Cheap** — refresh only runs on the expiry path, not on every request

## Testing

The refresh path is covered end to end:

| Scenario | Expected |
|----------|----------|
| Valid token passes through | `200` |
| Expired token, valid refresh | `200` + new access token |
| Expired token, invalid refresh | `401` |
| Malformed token | `401` |

## Rollout & Monitoring

1. Ship behind the `silent_refresh` flag at 5% of traffic
2. Watch the `auth.refresh.success` and `auth.refresh.failure` counters
3. Alert if the failure rate exceeds **2%** over any 5-minute window
4. Ramp to 100% once metrics hold steady for 24 hours"#;

/// The agent's first finding.
const FOUND_ISSUE: &str = r#"Found the issue. In `middleware.ts`, the token validation runs **before** the refresh check. When a token expires, the middleware rejects the request immediately instead of attempting a refresh.

Here's the problematic sequence:

1. Request arrives with an expired access token
2. `validateToken()` throws `TokenExpiredError`
3. The catch block returns `401` — never reaching `refreshToken()`

The fix is to catch `TokenExpiredError` specifically and attempt a refresh before rejecting:"#;

/// The fix it proposes.
const MIDDLEWARE_CODE: &str = r#"async function authMiddleware(req: Request) {
  try {
    const decoded = validateToken(req.headers.authorization);
    req.user = decoded;
  } catch (err) {
    if (err instanceof TokenExpiredError) {
      // Attempt silent refresh before rejecting
      const refreshed = await refreshToken(req.cookies.refreshToken);
      if (refreshed) {
        req.user = refreshed.user;
        req.newAccessToken = refreshed.accessToken;
        return next(req);
      }
    }
    return new Response('Unauthorized', { status: 401 });
  }
  return next(req);
}"#;

/// The test results.
const TEST_RESULTS: &str = r#"Added a test for the refresh flow. All **4 tests** pass:

| Test | Status |
|------|--------|
| Valid token passes through | ✅ |
| Expired token triggers refresh | ✅ |
| Expired token with invalid refresh returns 401 | ✅ |
| Malformed token returns 401 immediately | ✅ |"#;

/// The test it adds.
const MIDDLEWARE_TEST_CODE: &str = r#"describe('authMiddleware', () => {
  it('refreshes an expired token silently', async () => {
    const expiredToken = createExpiredJWT(mockUser);
    const validRefresh = createRefreshToken(mockUser);

    const req = mockRequest({
      authorization: `Bearer ${expiredToken}`,
      cookies: { refreshToken: validRefresh },
    });

    const res = await authMiddleware(req);

    expect(res.status).toBe(200);
    expect(req.user.id).toBe(mockUser.id);
    expect(req.newAccessToken).toBeDefined();
  });
});"#;

/// The reply that carries the document.
const DRAFTED: &str = r#"I've drafted a design doc covering the problem, the fix, and the test matrix — pulling straight from the changes we just made.

Open the document below to review it. Want me to expand any section?"#;

/// The reply while it edits the document.
const ON_IT: &str = r#"On it — adding a **Rollout & Monitoring** section with a staged flag ramp and the alert thresholds. Updating the document now."#;

/// Upstream `MENTION_TOKENS`.
fn mention_tokens() -> [ChatComposerToken; 1] {
    [ChatComposerToken::badge("@agent", "@Agent").variant(BadgeVariant::Blue)]
}

/// A message time: upstream `<Timestamp value format="time" />`.
fn time(id: &'static str, at: &'static str) -> Timestamp {
    Timestamp::new(id, TimestampValue::Iso(at.into())).format(TimestampFormat::Time)
}

/// Metadata with a time.
fn sent_at(id: &'static str, at: &'static str) -> ChatMessageMetadata {
    ChatMessageMetadata::new().timestamp(time(id, at))
}

/// A tool call: name, target, status and duration.
fn call(name: &'static str, target: &'static str, duration: &'static str) -> ChatToolCallItem {
    ChatToolCallItem::new(name)
        .target(target)
        .status(ChatToolCallStatus::Complete)
        .duration(duration)
}

/// The agent's avatar.
fn agent(id: &'static str) -> Avatar {
    Avatar::new(id).name("Agent").size(AvatarSize::Md)
}

/// Upstream `useCopyDocument`: copies the document, announces it and confirms with a toast.
fn copy_document(window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(ARTIFACT_CONTENT.to_string()));
    announce("Copied", Politeness::Polite, window, cx);
    toast("Copied", "copy", window, cx);
}

/// The version menu's rows (upstream's `items`).
fn version_items() -> [MenuEntry; 2] {
    [
        MenuItem::new("v2", "v2 (current)")
            .on_click(|window, cx| {
                // Demo only: replace this toast with the call that performs the action.
                toast("Demo: version 2 is already shown", "v2", window, cx)
            })
            .into(),
        MenuItem::new("v1", "v1")
            .on_click(|window, cx| {
                // Demo only: replace this toast with the call that performs the action.
                toast("Demo: version 1 would open here", "v1", window, cx)
            })
            .into(),
    ]
}

/// An icon-only ghost button.
fn icon_button(id: &'static str, label: &'static str, glyph: &'static str) -> Button {
    Button::new(id, label)
        .variant(ButtonVariant::Ghost)
        .size(ElementSize::Sm)
        .icon(icon(glyph).size(IconSize::Sm))
        .icon_only(true)
}

/// Upstream `MobileArtifactActions`: the actions in an overflow menu.
fn mobile_artifact_actions() -> MoreMenu {
    MoreMenu::new(
        "ai-chat-document-actions",
        [
            MenuEntry::Section {
                title: Some("Version".into()),
                entries: version_items().into(),
            },
            MenuEntry::Divider,
            MenuItem::new("copy", "Copy")
                .icon(source(outline::CLIPBOARD))
                .on_click(copy_document)
                .into(),
            MenuItem::new("share", "Share")
                .icon(source(outline::SHARE))
                .on_click(|window, cx| {
                    // Demo only: replace this toast with the call that performs the action.
                    toast("Demo: sharing would start here", "share", window, cx)
                })
                .into(),
        ],
    )
    .label("Document actions")
    .size(ElementSize::Sm)
}

/// Upstream `ArtifactBody`: the formatted document, scrolling, at most 720 px wide.
fn artifact_body(id: &'static str) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            Section::new().variant(SectionVariant::Transparent).child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .max_w(px(720.))
                    .mx_auto()
                    .w_full()
                    .child(
                        Heading::new(HeadingLevel::H1, ARTIFACT_TITLE)
                            .accessibility_level(HeadingLevel::H2),
                    )
                    .child(Markdown::new(
                        ElementId::Name(format!("{id}-markdown").into()),
                        ARTIFACT_CONTENT,
                    )),
            ),
        )
        .into_any_element()
}

/// The conversation's state.
pub struct AiChat {
    /// Upstream `composerMode`: `ask` or `edit`.
    composer_mode: &'static str,
    artifact_dialog_open: bool,
    artifact_open: bool,
    /// The root's measured width, for upstream's container query and `openArtifact`.
    width: Option<f32>,
}

impl AiChat {
    /// Upstream `openArtifact`: the dialog on a narrow root, the side panel otherwise.
    fn open_artifact(&mut self, cx: &mut Context<Self>) {
        if self.width.unwrap_or(f32::INFINITY) <= MOBILE_MAX_WIDTH {
            self.artifact_dialog_open = true;
        } else {
            self.artifact_open = true;
        }
        cx.notify();
    }

    /// Upstream `ArtifactActions` with its close button.
    fn artifact_actions(&self, gap: gpui::AbsoluteLength, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        div()
            .flex()
            .items_center()
            .gap(gap)
            .child(
                DropdownMenu::new("ai-chat-version")
                    .button_label("v2")
                    .button_variant(ButtonVariant::Ghost)
                    .button_size(ElementSize::Sm)
                    .items(version_items()),
            )
            .child(
                icon_button("ai-chat-copy", "Copy", outline::CLIPBOARD)
                    .on_click(|_, window, cx| copy_document(window, cx)),
            )
            .child(
                icon_button("ai-chat-share", "Share", outline::SHARE).on_click(|_, window, cx| {
                    // Demo only: replace this toast with the call that performs the action.
                    toast("Demo: sharing would start here", "share", window, cx)
                }),
            )
            .child(
                icon_button("ai-chat-close-document", "Close document", outline::CLOSE).on_click(
                    move |_, _, cx| {
                        this.update(cx, |s, cx| {
                            s.artifact_open = false;
                            cx.notify();
                        })
                    },
                ),
            )
            .into_any_element()
    }

    /// Upstream `ArtifactCard`: the in-message card that opens the document.
    fn artifact_card(&self, cx: &mut Context<Self>) -> ClickableCard {
        let this = cx.entity();
        ClickableCard::new("ai-chat-artifact-card", format!("Open {ARTIFACT_TITLE}"))
            .on_click(move |_, _, cx| this.update(cx, |s, cx| s.open_artifact(cx)))
            .variant(CardVariant::Muted)
            .padding(SpacingStep::S3)
            .max_width(px(360.))
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .w_full()
                    .child(
                        icon(outline::DOCUMENT)
                            .size(IconSize::Md)
                            .color(IconColor::Secondary),
                    )
                    .child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .child(
                                    Text::new(ARTIFACT_TITLE)
                                        .text_type(TextType::Label)
                                        .weight(TextWeight::Semibold),
                                )
                                .child(
                                    Text::new("Document")
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                ),
                        ),
                    )
                    .child(
                        icon(outline::CHEVRON_RIGHT)
                            .size(IconSize::Sm)
                            .color(IconColor::Secondary)
                            .mirror_in_rtl(rustryx::i18n::use_direction(cx)),
                    ),
            )
    }

    /// The conversation (upstream's `ChatMessageList`).
    fn messages(&self, cx: &mut Context<Self>) -> ChatMessageList {
        let ghost = || ChatMessageBubble::new().variant(ChatMessageBubbleVariant::Ghost);
        let compact = |id: &'static str, source: &'static str| {
            Markdown::new(id, source).density(MarkdownDensity::Compact)
        };
        ChatMessageList::new("ai-chat-messages")
            .child(ChatSystemMessage::new("Today").variant(ChatSystemMessageVariant::Divider))
            // A user message with file tokens and a mention.
            .child(
                ChatMessage::new("ai-chat-m1", ChatMessageSender::User)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .wrap(rustryx::components::layout::StackWrap::Wrap)
                            .child(Token::new("ai-chat-file-auth", "auth-service.ts"))
                            .child(Token::new("ai-chat-file-middleware", "middleware.ts")),
                    )
                    .child(
                        ChatMessageBubble::new()
                            .metadata(sent_at("ai-chat-t1", "2026-04-29T10:15:00"))
                            .child(
                                ChatTokenizedText::new(
                                    "@agent Can you review these auth files? The JWT refresh logic seems broken \u{2014} tokens expire but the middleware doesn't catch it.",
                                )
                                .tokens(mention_tokens()),
                            ),
                    ),
            )
            // The assistant: tool calls, Markdown and a code block.
            .child(
                ChatMessage::new("ai-chat-m2", ChatMessageSender::Assistant)
                    .avatar(agent("ai-chat-avatar-2"))
                    .child(ghost().child(
                        "Looking into the auth files now. Let me read through the code and trace the token refresh flow.",
                    ))
                    .child(
                        ChatToolCalls::new(
                            "ai-chat-calls-1",
                            [
                                call("read", "auth-service.ts", "45ms"),
                                call("read", "middleware.ts", "38ms"),
                                call("bash", "grep -rn \"refreshToken\" src/", "120ms")
                                    .node("cli:remote-server"),
                            ],
                        )
                        .default_expanded(true),
                    )
                    .child(ghost().child(compact("ai-chat-found", FOUND_ISSUE)))
                    .child(ghost().child(
                        CodeBlock::new("ai-chat-code-1", MIDDLEWARE_CODE)
                            .title("middleware.ts")
                            .language("typescript"),
                    ))
                    .child(ChatToolCalls::new(
                        "ai-chat-calls-2",
                        [call("edit", "middleware.ts", "85ms").additions(8).deletions(2)],
                    ))
                    .child(
                        sent_at("ai-chat-t2", "2026-04-29T10:15:30").footer(
                            Text::new("Agent")
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                    ),
            )
            // A user message in two grouped bubbles.
            .child(
                ChatMessage::new("ai-chat-m3", ChatMessageSender::User)
                    .child(
                        ChatMessageBubble::new()
                            .group(ChatBubbleGroup::First)
                            .child("Nice catch, that makes sense"),
                    )
                    .child(
                        ChatMessageBubble::new()
                            .group(ChatBubbleGroup::Last)
                            .metadata(
                                sent_at("ai-chat-t3", "2026-04-29T10:16:00")
                                    .status(ChatMessageStatus::Delivered),
                            )
                            .child("Can you also add a test for the refresh path?"),
                    ),
            )
            // The assistant: the test results table and the test.
            .child(
                ChatMessage::new("ai-chat-m4", ChatMessageSender::Assistant)
                    .avatar(agent("ai-chat-avatar-4"))
                    .child(
                        ChatToolCalls::new(
                            "ai-chat-calls-3",
                            [
                                call("read", "middleware.test.ts", "32ms"),
                                call("edit", "middleware.test.ts", "110ms")
                                    .additions(24)
                                    .deletions(0),
                                call("bash", "yarn test middleware", "3.2s")
                                    .node("cli:remote-server"),
                            ],
                        )
                        .default_expanded(true),
                    )
                    .child(ghost().child(compact("ai-chat-results", TEST_RESULTS)))
                    .child(ghost().child(
                        CodeBlock::new("ai-chat-code-2", MIDDLEWARE_TEST_CODE)
                            .title("middleware.test.ts")
                            .language("typescript"),
                    ))
                    .child(sent_at("ai-chat-t4", "2026-04-29T10:16:45")),
            )
            .child(ChatSystemMessage::new("Changes saved to workspace"))
            // A user message asking for the document.
            .child(
                ChatMessage::new("ai-chat-m5", ChatMessageSender::User).child(
                    ChatMessageBubble::new()
                        .metadata(sent_at("ai-chat-t5", "2026-04-29T10:18:00"))
                        .child(
                            "Looks solid. Before I open the PR, can you write up a short design doc explaining the token-refresh flow for the team?",
                        ),
                ),
            )
            // The assistant: the document's card.
            .child(
                ChatMessage::new("ai-chat-m6", ChatMessageSender::Assistant)
                    .avatar(agent("ai-chat-avatar-6"))
                    .child(ghost().child(compact("ai-chat-drafted", DRAFTED)))
                    // A ghost bubble at full width lines the card up with the bubble text and
                    // spans the message column; the metadata rides the bubble.
                    .child(
                        ghost()
                            .width(relative(1.))
                            .metadata(sent_at("ai-chat-t6", "2026-04-29T10:18:40"))
                            .child(self.artifact_card(cx)),
                    ),
            )
            // The user's follow-up.
            .child(
                ChatMessage::new("ai-chat-m7", ChatMessageSender::User).child(
                    ChatMessageBubble::new()
                        .metadata(
                            sent_at("ai-chat-t7", "2026-04-29T10:20:00")
                                .status(ChatMessageStatus::Delivered),
                        )
                        .child(
                            "This is great. Can you add a section on rollout and monitoring at the end?",
                        ),
                ),
            )
            // The assistant: a tool call in progress.
            .child(
                ChatMessage::new("ai-chat-m8", ChatMessageSender::Assistant)
                    .avatar(agent("ai-chat-avatar-8"))
                    .child(ghost().child(compact("ai-chat-on-it", ON_IT)))
                    .child(ChatToolCalls::new(
                        "ai-chat-calls-4",
                        [ChatToolCallItem::new("edit")
                            .target("docs/token-refresh.md")
                            .status(ChatToolCallStatus::Running)
                            .node("cli:remote-server")],
                    ))
                    .child(sent_at("ai-chat-t8", "2026-04-29T10:20:30")),
            )
    }
}

impl Render for AiChat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let dir = rustryx::i18n::use_direction(cx);
        let (width, probe) = container_width("ai-chat-root-width", window, cx);
        self.width = width;
        // Upstream's container query: the panel and its handle hide at 767 px and below.
        let mobile = width.is_some_and(|w| w <= MOBILE_MAX_WIDTH);
        let artifact_resize = use_resizable(
            "ai-chat-artifact",
            UseResizable::new()
                .default_size(640.)
                .min_size(480.)
                .max_size(960.)
                .auto_save_id("ai-chat-artifact-panel"),
            window,
            cx,
        );
        let ask = self.composer_mode == "ask";
        let mode_item = |mode: &'static str, label: &'static str| -> MenuEntry {
            let this = this.clone();
            MenuItem::new(mode, label)
                .on_click(move |_, cx| {
                    this.update(cx, |s, cx| {
                        s.composer_mode = mode;
                        cx.notify();
                    })
                })
                .into()
        };
        let composer = ChatComposer::new("ai-chat-composer", |_, window, cx| {
            // Demo only: replace this toast with the call that sends the message.
            toast("Demo: your message would send here", "send", window, cx)
        })
        .placeholder(if ask {
            "Ask anything..."
        } else {
            "Describe your edit..."
        })
        .input(ChatComposerInput::new("ai-chat-input"))
        .header_actions(
            div()
                .flex()
                .items_center()
                .gap(t.spacing.s1)
                .child(
                    icon_button("ai-chat-mention", "Mention", outline::MENTION).on_click(
                        |_, window, cx| {
                            // Demo only: replace this toast with the call that performs the action.
                            toast(
                                "Demo: a list of people to mention would open here",
                                "mention",
                                window,
                                cx,
                            )
                        },
                    ),
                )
                .child(
                    icon_button("ai-chat-attach", "Attach", outline::ATTACH).on_click(
                        |_, window, cx| {
                            // Demo only: replace this toast with the call that performs the action.
                            toast("Demo: a file picker would open here", "attach", window, cx)
                        },
                    ),
                ),
        )
        .footer_actions(
            DropdownMenu::new("ai-chat-mode")
                .button_label(if ask { "Ask" } else { "Edit" })
                .button_variant(ButtonVariant::Ghost)
                .button_size(ElementSize::Sm)
                .items([mode_item("ask", "Ask"), mode_item("edit", "Edit")]),
        );
        let beside_handle = self.artifact_open && !mobile;
        let chat_column = div()
            .flex_1()
            .w_full()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            // The scrollbar ends where the handle's grab zone begins.
            .when(beside_handle, |el| el.padding_end(dir, t.spacing.s2))
            .child(
                ChatLayout::new("ai-chat-layout", composer)
                    .density(ChatDensity::Spacious)
                    .flex_1()
                    .min_h_0()
                    .child(self.messages(cx)),
            );
        let panel = (self.artifact_open && !mobile).then(|| {
            let toolbar = Toolbar::new("ai-chat-artifact-toolbar", "Artifact actions")
                .dividers([SectionSide::Bottom])
                .start_content(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .child(
                            icon(outline::DOCUMENT)
                                .size(IconSize::Sm)
                                .color(IconColor::Secondary),
                        )
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .child(
                                    Text::new(ARTIFACT_TITLE)
                                        .text_type(TextType::Label)
                                        .weight(TextWeight::Semibold),
                                )
                                .child(
                                    Text::new(ARTIFACT_SUBTITLE)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                ),
                        ),
                )
                .end_content(self.artifact_actions(t.spacing.s1, cx));
            [
                ResizeHandle::new("ai-chat-resize")
                    .direction(ResizeDirection::Horizontal)
                    .resizable(&artifact_resize)
                    .reversed(true)
                    .pill_placement(PillPlacement::Start)
                    .divider(true)
                    .label("Resize artifact panel")
                    .into_any_element(),
                Card::new()
                    .variant(CardVariant::Transparent)
                    .height(relative(1.))
                    .width(px(artifact_resize.size))
                    .flex_none()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(toolbar)
                    .child(artifact_body("ai-chat-artifact-body"))
                    .into_any_element(),
            ]
        });
        let dialog = Dialog::new("ai-chat-artifact-dialog", self.artifact_dialog_open)
            .on_open_change({
                let this = this.clone();
                move |open, _, cx| {
                    this.update(cx, |s, cx| {
                        s.artifact_dialog_open = open;
                        cx.notify();
                    })
                }
            })
            .purpose(DialogPurpose::Info)
            .variant(DialogVariant::Fullscreen)
            .child(
                Layout::new()
                    .header(
                        DialogHeader::new(ARTIFACT_TITLE)
                            .subtitle(ARTIFACT_SUBTITLE)
                            .divider(true)
                            .on_open_change({
                                let this = this.clone();
                                move |open, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.artifact_dialog_open = open;
                                        cx.notify();
                                    })
                                }
                            })
                            .end_content(mobile_artifact_actions()),
                    )
                    .content(
                        LayoutContent::new("ai-chat-dialog-content")
                            .padding(SpacingStep::S0)
                            .child(artifact_body("ai-chat-dialog-body")),
                    ),
            );
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(probe)
            .child(
                Layout::new().height(LayoutHeight::Fill).content(
                    LayoutContent::new("ai-chat-content")
                        .role(Role::Main)
                        .padding(SpacingStep::S0)
                        .child(
                            VisuallyHidden::new().child(Text::new("Chat").element(TextElement::H1)),
                        )
                        .child(
                            Stack::horizontal()
                                .h_full()
                                .child(chat_column)
                                .children(panel.into_iter().flatten()),
                        ),
                ),
            )
            .child(dialog)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-ai-chat", cx, |_, _| AiChat {
            composer_mode: "ask",
            artifact_dialog_open: false,
            artifact_open: true,
            width: None,
        })
        .into_any_element()
}
