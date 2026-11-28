//! Upstream template `ai-chat-landing` ("AI Chat Landing"): the zero state of an assistant:
//! a greeting, a composer (mention and command triggers, an attachment drawer, a reference
//! menu, mode and settings menus, dictation) and category toggles that show suggestion
//! cards, which fill the composer.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, px,
};
use rustryx::components::button::{ButtonVariant, SelectionMode, ToggleButton, ToggleButtonGroup};
use rustryx::components::chat::{
    ChatComposer, ChatComposerDrawer, ChatComposerInput, ChatComposerInputHandle,
    ChatComposerToken, ChatComposerTrigger, ChatDictationButton, UseChatDictationOptions,
    use_chat_dictation,
};
use rustryx::components::containers::{CardVariant, ClickableCard};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeight, SpacingStep, Stack,
    StackAlign,
};
use rustryx::components::overlay::{DropdownMenu, MenuEntry, MenuItem, ToastOptions, show_toast};
use rustryx::components::search::{SearchItem, Searchable, static_source};
use rustryx::components::status::BadgeVariant;
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextElement, TextSize, TextType,
};
use rustryx::components::token::Token;
use rustryx::components::typeahead::TypeaheadItem;
use rustryx::prelude::ElementSize;

use super::after;
use super::icons::{icon, outline, source};

/// A suggestion card: heading, body and the prompt it fills in.
type Suggestion = (&'static str, &'static str, &'static str);

/// Upstream `CATEGORY_SUGGESTIONS`.
const CATEGORY_SUGGESTIONS: [(&str, [Suggestion; 4]); 4] = [
    (
        "writing",
        [
            (
                "Draft a professional email",
                "Compose a clear, polished email for any audience",
                "Help me draft a professional email",
            ),
            (
                "Improve my writing",
                "Enhance the clarity, tone, and flow of my text",
                "Review and improve the following text:",
            ),
            (
                "Create a project proposal",
                "Write a proposal with goals, timeline, and deliverables",
                "Help me write a project proposal for",
            ),
            (
                "Summarize a document",
                "Condense a long document into key takeaways",
                "Summarize the following document into key points:",
            ),
        ],
    ),
    (
        "coding",
        [
            (
                "Debug my code",
                "Find and fix issues in a code snippet",
                "Help me debug the following code:",
            ),
            (
                "Write a function",
                "Generate a well-typed function with error handling",
                "Write a function that",
            ),
            (
                "Explain this code",
                "Break down complex code into understandable pieces",
                "Explain what the following code does:",
            ),
            (
                "Review my pull request",
                "Check for bugs, performance, and best practices",
                "Review this code for bugs and improvements:",
            ),
        ],
    ),
    (
        "research",
        [
            (
                "Compare options",
                "Analyze pros and cons of different approaches",
                "Compare the pros and cons of",
            ),
            (
                "Explain a concept",
                "Break down a complex topic in simple terms",
                "Explain the concept of",
            ),
            (
                "Find best practices",
                "Research standards and recommended approaches",
                "What are the best practices for",
            ),
            (
                "Summarize findings",
                "Compile research into a structured overview",
                "Summarize the key findings on",
            ),
        ],
    ),
    (
        "creative",
        [
            (
                "Brainstorm ideas",
                "Generate creative concepts for a project",
                "Brainstorm ideas for",
            ),
            (
                "Write a story",
                "Create an engaging narrative with characters",
                "Write a short story about",
            ),
            (
                "Design a concept",
                "Explore product or visual design ideas",
                "Help me design a concept for",
            ),
            (
                "Create a tagline",
                "Craft a memorable phrase for a brand or product",
                "Create a catchy tagline for",
            ),
        ],
    ),
];

/// Upstream `CATEGORIES`: key, label and icon.
const CATEGORIES: [(&str, &str, &str); 4] = [
    ("writing", "Writing", outline::COMPOSE),
    ("coding", "Coding", outline::CODE),
    ("research", "Research", outline::SEARCH),
    ("creative", "Creative", outline::LIGHTBULB),
];

/// Upstream `MODE_OPTIONS`: Auto, the categories, then the special modes.
const MODE_OPTIONS: [(&str, &str, &str); 7] = [
    ("auto", "Auto", outline::SPARKLES),
    ("writing", "Writing", outline::COMPOSE),
    ("coding", "Coding", outline::CODE),
    ("research", "Research", outline::SEARCH),
    ("creative", "Creative", outline::LIGHTBULB),
    ("sensitive", "Sensitive", outline::LOCK),
    ("deep", "Deep Mode", outline::CLOCK),
];

/// Upstream `TOKEN_MODES`: modes that insert a composer token instead of switching mode.
fn token_mode(key: &str) -> Option<&'static str> {
    match key {
        "sensitive" => Some("/sensitive"),
        "deep" => Some("/deep-mode"),
        _ => None,
    }
}

/// Upstream `MENTION_ITEMS`: id, label and role.
const MENTION_ITEMS: [(&str, &str, &str); 6] = [
    ("cindy", "Cindy Zhang", "Design Systems"),
    ("alex", "Alex Johnson", "Frontend"),
    ("sam", "Sam Rivera", "Backend"),
    ("jordan", "Jordan Lee", "Product"),
    ("taylor", "Taylor Kim", "Design"),
    ("morgan", "Morgan Chen", "Infrastructure"),
];

/// Upstream `COMMAND_ITEMS`: id (also the label) and description.
const COMMAND_ITEMS: [(&str, &str); 5] = [
    ("summarize", "Summarize the conversation"),
    ("translate", "Translate text to another language"),
    ("search", "Search the web or documents"),
    ("code", "Generate or explain code"),
    ("help", "Show available commands"),
];

/// A mention token, as `mentionTrigger` writes and reads it.
fn mention_token(id: &str, label: &str) -> ChatComposerToken {
    ChatComposerToken::badge(format!("@{id}"), label.to_string()).variant(BadgeVariant::Blue)
}

/// Upstream `composerTriggers`: `@` mentions and `/` commands.
fn composer_triggers() -> [ChatComposerTrigger; 2] {
    let mention = ChatComposerTrigger::new(
        '@',
        static_source(
            MENTION_ITEMS
                .iter()
                .map(|(id, label, role)| SearchItem::new(*id, *label).data(*role)),
        ),
        |item| mention_token(&item.id(), &item.label()).into(),
    )
    .deserialize(|value| {
        MENTION_ITEMS
            .iter()
            .find(|(id, _, _)| format!("@{id}") == value)
            .map(|(id, label, _)| mention_token(id, label))
    })
    .render_item(|item, _, _| {
        let mut row = TypeaheadItem::for_item(item);
        if let Some(role) = item.data_as::<&'static str>() {
            row = row.description(*role);
        }
        row.into_any_element()
    });
    let command = ChatComposerTrigger::new(
        '/',
        static_source(
            COMMAND_ITEMS
                .iter()
                .map(|(id, description)| SearchItem::new(*id, *id).data(*description)),
        ),
        |item| {
            ChatComposerToken::badge(format!("/{}", item.label()), format!("/{}", item.label()))
                .variant(BadgeVariant::Yellow)
                .into()
        },
    )
    .render_item(|item, _, _| {
        let mut row = TypeaheadItem::for_item(item);
        if let Some(description) = item.data_as::<&'static str>() {
            row = row.description(*description);
        }
        row.into_any_element()
    });
    [mention, command]
}

fn demo(body: &'static str, id: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        // Demo only: replace these toasts with the calls that perform each action.
        show_toast(ToastOptions::new(body).unique_id(id), window, cx);
    }
}

/// The page's state.
pub struct AiChatLanding {
    mode: SharedString,
    category: Option<&'static str>,
    attachments: Vec<SharedString>,
    mode_menu_open: bool,
    focus_composer: bool,
    value: SharedString,
    input: ChatComposerInputHandle,
}

impl AiChatLanding {
    fn new() -> Self {
        AiChatLanding {
            mode: "auto".into(),
            category: None,
            attachments: [
                "project_brief.pdf",
                "wireframes_v2.fig",
                "api_spec.yaml",
                "user_research.csv",
                "brand_guidelines.pdf",
            ]
            .map(SharedString::from)
            .to_vec(),
            mode_menu_open: false,
            focus_composer: false,
            value: SharedString::default(),
            input: ChatComposerInputHandle::new(),
        }
    }
}

impl Render for AiChatLanding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let input = self.input.clone();
        let dictation = use_chat_dictation(
            "ai-chat-landing-dictation",
            UseChatDictationOptions {
                target: Some(Rc::new(input.clone())),
                ..Default::default()
            },
            window,
            cx,
        );
        let active = MODE_OPTIONS
            .iter()
            .find(|(key, _, _)| self.mode == *key)
            .unwrap_or(&MODE_OPTIONS[0]);
        let suggestions = self
            .category
            .and_then(|c| CATEGORY_SUGGESTIONS.iter().find(|(key, _)| *key == c))
            .map(|(_, list)| list);

        let drawer = (!self.attachments.is_empty()).then(|| {
            ChatComposerDrawer::new("ai-chat-landing-drawer")
                .count(self.attachments.len())
                .children(self.attachments.iter().enumerate().map(|(i, name)| {
                    let this = this.clone();
                    let name = name.clone();
                    Token::new(("ai-chat-landing-attachment", i), name.clone()).on_remove(
                        move |_, _, cx| {
                            this.update(cx, |s, cx| {
                                s.attachments.retain(|n| *n != name);
                                cx.notify();
                            })
                        },
                    )
                }))
        });
        let reference = DropdownMenu::new("ai-chat-landing-reference")
            .button_label("Reference")
            .button_variant(ButtonVariant::Ghost)
            .button_size(ElementSize::Sm)
            .button_icon(icon(outline::MENTION).size(IconSize::Sm))
            .icon_only(true)
            .chevron(false)
            .menu_width(px(240.))
            .items(MENTION_ITEMS.iter().map(|(id, label, role)| {
                let input = input.clone();
                // Upstream `insertMention`: the token goes at the end of the message.
                MenuEntry::from(MenuItem::new(*id, *label).description(*role).on_click(
                    move |window, cx| {
                        input.focus(window, cx);
                        input.insert_token(mention_token(id, label), window, cx);
                    },
                ))
            }));
        let mut mode_entries = Vec::new();
        for (key, label, glyph) in MODE_OPTIONS {
            if key == "sensitive" {
                mode_entries.push(MenuEntry::Divider);
            }
            let this = this.clone();
            let input = input.clone();
            mode_entries.push(MenuEntry::from(
                MenuItem::new(key, label)
                    .icon(source(glyph))
                    .on_click(move |window, cx| match token_mode(key) {
                        // Upstream `insertModeToken`.
                        Some(token) => {
                            input.focus(window, cx);
                            input.insert_token(
                                ChatComposerToken::badge(token, token)
                                    .variant(BadgeVariant::Orange),
                                window,
                                cx,
                            );
                            this.update(cx, |s, _| s.focus_composer = true);
                        }
                        None => this.update(cx, |s, cx| {
                            s.mode = key.into();
                            cx.notify();
                        }),
                    }),
            ));
        }
        let mode_menu = DropdownMenu::new("ai-chat-landing-mode")
            .button_label(active.1)
            .button_variant(ButtonVariant::Ghost)
            .button_size(ElementSize::Md)
            .button_icon(icon(active.2).size(IconSize::Sm))
            .menu_width(px(200.))
            .open(self.mode_menu_open)
            .on_open_change({
                let this = this.clone();
                let input = input.clone();
                move |open, window, cx| {
                    let refocus = this.update(cx, |s, cx| {
                        s.mode_menu_open = open;
                        cx.notify();
                        let refocus = !open && s.focus_composer;
                        if refocus {
                            s.focus_composer = false;
                        }
                        refocus
                    });
                    // Restore focus to the composer after inserting a mode token.
                    if refocus {
                        let input = input.clone();
                        after(50, window, cx, move |window, cx| input.focus(window, cx));
                    }
                }
            })
            .items(mode_entries);
        let settings = DropdownMenu::new("ai-chat-landing-settings")
            .button_label("Settings")
            .button_variant(ButtonVariant::Ghost)
            .button_size(ElementSize::Md)
            .button_icon(icon(outline::SETTINGS).size(IconSize::Sm))
            .menu_width(px(200.))
            .items([
                MenuEntry::from(
                    MenuItem::new("preferences", "Preferences")
                        .on_click(demo("Demo: preferences would open here", "preferences")),
                ),
                MenuItem::new("shortcuts", "Keyboard shortcuts")
                    .on_click(demo(
                        "Demo: the keyboard shortcuts would open here",
                        "shortcuts",
                    ))
                    .into(),
                MenuItem::new("about", "About")
                    .on_click(demo(
                        "Demo: details about the assistant would open here",
                        "about",
                    ))
                    .into(),
            ]);
        let mut composer = ChatComposer::new("ai-chat-landing-composer", |_, window, cx| {
            demo("Demo: the message would be sent here", "send")(window, cx)
        })
        .value(self.value.clone())
        .on_change({
            let this = this.clone();
            move |value, _, cx| {
                this.update(cx, |s, cx| {
                    s.value = value;
                    cx.notify();
                })
            }
        })
        .placeholder("Ask anything")
        .input(
            ChatComposerInput::new("ai-chat-landing-input")
                .handle(input.clone())
                .triggers(composer_triggers())
                .min_h(px(84.))
                .on_files({
                    let this = this.clone();
                    move |files, _, cx| {
                        this.update(cx, |s, cx| {
                            s.attachments.extend(files.iter().map(|f| f.name.clone()));
                            cx.notify();
                        })
                    }
                }),
        )
        .header_actions(reference)
        .footer_actions(Stack::horizontal().child(mode_menu).child(settings))
        .send_actions(ChatDictationButton::new(
            "ai-chat-landing-dictate",
            dictation,
        ));
        if let Some(drawer) = drawer {
            composer = composer.drawer(drawer);
        }
        let toggles = ToggleButtonGroup::new(
            "ai-chat-landing-category",
            "Category",
            SelectionMode::Single,
        )
        .value(self.category)
        .on_change({
            let this = this.clone();
            move |value, _, cx| {
                this.update(cx, |s, cx| {
                    s.category = value
                        .first()
                        .and_then(|v| CATEGORIES.iter().find(|(k, _, _)| v == k))
                        .map(|(k, _, _)| *k);
                    cx.notify();
                })
            }
        })
        .size(ElementSize::Lg)
        .children(CATEGORIES.iter().map(|(key, label, glyph)| {
            ToggleButton::new(
                ElementId::Name(format!("ai-chat-landing-{key}").into()),
                *label,
            )
            .value(*key)
            .icon(icon(glyph).size(IconSize::Sm))
            // Rustryx's ToggleButton makes a button with an icon and no children
            // icon-only, where upstream shows the label unless `isIconOnly`; the
            // label as its child keeps it visible.
            .child(*label)
        }));
        let cards = suggestions.map(|list| {
            Grid::new(GridColumns::Responsive {
                min_width: px(280.),
                max: None,
                repeat: GridRepeat::Fill,
            })
            .gap(SpacingStep::S3)
            .children(list.iter().map(|(heading, body, prompt)| {
                let this = this.clone();
                ClickableCard::new(
                    ElementId::Name(format!("ai-chat-landing-{heading}").into()),
                    *heading,
                )
                .variant(CardVariant::Muted)
                .padding(SpacingStep::S3)
                .on_click(move |_, window, cx| {
                    // Upstream `applySuggestion`: the prompt replaces the message.
                    this.update(cx, |s, cx| {
                        s.value = (*prompt).into();
                        if let Some(category) = s.category {
                            s.mode = category.into();
                        }
                        cx.notify();
                    });
                    let input = this.read(cx).input.clone();
                    input.focus(window, cx);
                })
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0_5)
                        .child(Heading::new(HeadingLevel::H4, *heading))
                        .child(
                            Text::new(*body)
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary)
                                .size(TextSize::Xsm),
                        ),
                )
            }))
        });
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(720.))
            .padding(SpacingStep::S6)
            .content(
                LayoutContent::new("ai-chat-landing-content")
                    .role(Role::Main)
                    .child(
                        // Fills the content area so the greeting and composer stay centered.
                        Stack::vertical()
                            .gap(SpacingStep::S8)
                            .v_align(StackAlign::Center)
                            .min_h_full()
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S1)
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .v_align(StackAlign::Center)
                                            .child(
                                                icon(outline::SPARKLES)
                                                    .size(rustryx::components::icon::IconSize::Md)
                                                    .color(IconColor::Accent),
                                            )
                                            .child(
                                                Text::new("Hi, Andrew")
                                                    .text_type(TextType::Large)
                                                    .element(TextElement::H2),
                                            ),
                                    )
                                    .child(
                                        Text::new("Where should we start?")
                                            .text_type(TextType::Display2)
                                            .element(TextElement::H1),
                                    ),
                            )
                            .child(composer)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S6)
                                    .px(t.spacing.s3)
                                    .child(toggles)
                                    .children(cards),
                            ),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-ai-chat-landing", cx, |_, _| AiChatLanding::new())
        .into_any_element()
}
