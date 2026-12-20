//! Text and Heading styling against upstream's rules (`text.stylex.ts`).

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{DefiniteLength, Hsla, Styled};
use rustryx_theme::{
    Appearance, ComponentRule, Declaration, Pointer, ResolvedTheme, StyleProp, Theme,
};

use super::*;

fn neutral() -> ResolvedTheme {
    ResolvedTheme::new(
        Arc::new(rustryx_themes::neutral::theme()),
        Appearance::Light,
        1280.0,
        Pointer::Fine,
    )
}

fn red() -> Hsla {
    gpui::rgba(0xff0000ff).into()
}

#[test]
fn supporting_text_defaults_to_secondary_color() {
    let theme = neutral();
    let mut el = Text::new("x").text_type(TextType::Supporting).root(&theme);
    assert_eq!(
        el.style().text.color,
        Some(theme.tokens().color.text_secondary)
    );
    let mut el = Text::new("x").root(&theme);
    assert_eq!(
        el.style().text.color,
        Some(theme.tokens().color.text_primary)
    );
}

#[test]
fn explicit_color_and_weight_win() {
    let theme = neutral();
    let t = theme.tokens();
    let mut el = Text::new("x")
        .text_type(TextType::Supporting)
        .color(TextColor::Accent)
        .weight(TextWeight::Bold)
        .root(&theme);
    assert_eq!(el.style().text.color, Some(t.color.text_accent));
    assert_eq!(el.style().text.font_weight, Some(t.font.weight.bold));
}

#[test]
fn status_colors_tone_a_heading_and_text_and_reach_the_theme_rules() {
    let theme = neutral();
    let t = theme.tokens();
    for (color, token, name) in [
        (TextColor::Error, t.color.text_error, "error"),
        (TextColor::Warning, t.color.text_warning, "warning"),
        (TextColor::Success, t.color.text_success, "success"),
    ] {
        let mut el = Heading::new(HeadingLevel::H2, "Danger zone")
            .color(color)
            .root(&theme);
        assert_eq!(el.style().text.color, Some(token), "{name}");
        // The level's size and weight stay: only the color changes.
        assert_eq!(el.style().text.font_size, Some(t.text.heading_2.size));
        assert_eq!(el.style().text.font_weight, Some(t.text.heading_2.weight));
        let mut el = Text::new("x").color(color).root(&theme);
        assert_eq!(el.style().text.color, Some(token), "{name}");
        assert_eq!(color.as_str(), name);
    }
    // The error color is not the primary one, in this theme's light and dark.
    assert_ne!(t.color.text_error, t.color.text_primary);
    let mut el = Heading::new(HeadingLevel::H2, "x").root(&theme);
    assert_eq!(el.style().text.color, Some(t.color.text_primary));

    // A theme rule keyed on the color sees the status color's name.
    let rule = ComponentRule {
        target: Cow::Borrowed("heading"),
        when: Cow::Borrowed(&[(Cow::Borrowed("color"), Cow::Borrowed("error"))]),
        state: None,
        light: Cow::Owned(vec![Declaration::Style(StyleProp::TextColor(red()))]),
        dark: Cow::Owned(vec![]),
    };
    let ruled = ResolvedTheme::new(
        Arc::new(Theme::default().with_rules([rule])),
        Appearance::Light,
        1280.0,
        Pointer::Fine,
    );
    let mut el = Heading::new(HeadingLevel::H2, "x")
        .color(TextColor::Error)
        .root(&ruled);
    assert_eq!(el.style().text.color, Some(red()));
    let mut el = Heading::new(HeadingLevel::H2, "x").root(&ruled);
    assert_ne!(el.style().text.color, Some(red()));
}

#[test]
fn type_sets_size_and_leading_and_code_its_family() {
    let theme = neutral();
    let t = theme.tokens();
    let mut el = Text::new("x").text_type(TextType::Code).root(&theme);
    let style = el.style();
    assert_eq!(style.text.font_size, Some(t.text.code.size));
    assert_eq!(
        style.text.line_height,
        Some(DefiniteLength::Fraction(t.text.code.leading))
    );
    let family = style.text.font_family.clone().map(|f| f.to_string());
    let code_first = t.font.family.code.named().next().map(str::to_string);
    assert_eq!(family, code_first);
}

#[test]
fn explicit_size_keeps_the_type_weight() {
    let theme = neutral();
    let t = theme.tokens();
    let mut el = Text::new("x")
        .text_type(TextType::Label)
        .size(TextSize::Xl2)
        .root(&theme);
    assert_eq!(el.style().text.font_size, Some(t.font.size.s2xl));
    assert_eq!(el.style().text.font_weight, Some(t.text.label.weight));
}

#[test]
fn max_lines_clamps_and_one_line_truncates() {
    let theme = neutral();
    let mut el = Text::new("x").max_lines(2).root(&theme);
    assert_eq!(el.style().text.line_clamp, Some(2));
    let mut el = Text::new("x").max_lines(1).root(&theme);
    assert!(el.style().text.text_overflow.is_some());
}

#[test]
fn theme_rules_apply_after_defaults_and_caller_style_last() {
    let rule = ComponentRule {
        target: Cow::Borrowed("text"),
        when: Cow::Borrowed(&[(Cow::Borrowed("type"), Cow::Borrowed("label"))]),
        state: None,
        light: Cow::Owned(vec![Declaration::Style(StyleProp::TextColor(red()))]),
        dark: Cow::Owned(vec![]),
    };
    let theme = ResolvedTheme::new(
        Arc::new(Theme::default().with_rules([rule])),
        Appearance::Light,
        1280.0,
        Pointer::Fine,
    );
    let mut el = Text::new("x").text_type(TextType::Label).root(&theme);
    assert_eq!(el.style().text.color, Some(red()));
    let mut body = Text::new("x").root(&theme);
    assert_ne!(body.style().text.color, Some(red()));

    let blue: Hsla = gpui::rgba(0x0000ffff).into();
    let mut el = Text::new("x")
        .text_type(TextType::Label)
        .text_color(blue)
        .root(&theme);
    assert_eq!(
        el.style().text.color,
        Some(blue),
        "caller style wins over theme rules"
    );
}

#[test]
fn heading_uses_level_style_and_heading_family() {
    let theme = neutral();
    let t = theme.tokens();
    let mut el = Heading::new(HeadingLevel::H2, "x").root(&theme);
    let style = el.style();
    assert_eq!(style.text.font_size, Some(t.text.heading_2.size));
    assert_eq!(style.text.font_weight, Some(t.text.heading_2.weight));
    let family = style.text.font_family.clone().map(|f| f.to_string());
    assert_eq!(
        family,
        t.font.family.heading.named().next().map(str::to_string)
    );

    let mut el = Heading::new(HeadingLevel::H2, "x")
        .display_type(DisplayType::Display1)
        .root(&theme);
    assert_eq!(el.style().text.font_size, Some(t.text.display_1.size));
}

// ----------------------------------------------------------------------------
// Inline flow

mod inline_flow {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        AnyElement, InteractiveElement as _, IntoElement, Modifiers, ParentElement, Pixels, Styled,
        TestAppContext, VisualTestContext, div, point, px,
    };

    use crate::link::Link;
    use crate::segmented::tests::{host, press};
    use crate::text::{Text, TextWeight};

    fn height(cx: &mut VisualTestContext, id: &'static str) -> Pixels {
        cx.debug_bounds(id)
            .expect("the paragraph is drawn")
            .size
            .height
    }

    fn paragraph(width: f32, clicks: Rc<RefCell<usize>>) -> impl Fn() -> AnyElement + 'static {
        move || {
            let clicks = clicks.clone();
            div()
                .w(px(width))
                .debug_selector(|| "para".into())
                .child(
                    Text::new("")
                        .child(
                            Link::new("docs", "the documentation")
                                .on_click(move |_, _, _| *clicks.borrow_mut() += 1),
                        )
                        .child(" explains every ")
                        .child(Text::new("option").weight(TextWeight::Semibold))
                        .child(" in detail."),
                )
                .into_any_element()
        }
    }

    #[gpui::test]
    fn spans_and_links_share_one_line_when_it_fits(cx: &mut TestAppContext) {
        let cx = host(cx, paragraph(2000., Rc::default()));
        let one = height(cx, "para");
        assert!(one > px(0.));
        assert!(one < px(40.), "one line, not {one:?}");
    }

    #[gpui::test]
    fn capsize_trims_the_box_to_cap_height_and_baseline(cx: &mut TestAppContext) {
        let cx = host(cx, || {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .debug_selector(|| "plain".into())
                        .child(Text::new("Revenue")),
                )
                .child(
                    div()
                        .debug_selector(|| "trimmed".into())
                        .child(Text::new("Revenue").capsize(true)),
                )
                .into_any_element()
        });
        let (plain, trimmed) = (height(cx, "plain"), height(cx, "trimmed"));
        assert!(trimmed < plain, "{trimmed:?} < {plain:?}");
        // What is left is about the cap height: well over a third of the line.
        assert!(trimmed > plain * 0.35, "{trimmed:?} of {plain:?}");
    }

    #[gpui::test]
    fn a_narrow_paragraph_wraps_through_its_link(cx: &mut TestAppContext) {
        let cx = host(cx, paragraph(90., Rc::default()));
        assert!(height(cx, "para") > px(60.), "several lines");
    }

    #[gpui::test]
    fn a_link_in_a_paragraph_takes_focus_and_activates(cx: &mut TestAppContext) {
        let clicks = Rc::new(RefCell::new(0));
        let cx = host(cx, paragraph(2000., clicks.clone()));
        press(cx, "tab");
        press(cx, "enter");
        assert_eq!(*clicks.borrow(), 1, "the keyboard reaches the link");
        // The host pads by 20px: the link's text starts there.
        cx.simulate_click(point(px(30.), px(28.)), Modifiers::none());
        assert_eq!(*clicks.borrow(), 2, "so does the pointer");
        cx.simulate_click(point(px(1500.), px(28.)), Modifiers::none());
        assert_eq!(*clicks.borrow(), 2, "but not past the text");
    }
}

type Reports = std::rc::Rc<std::cell::RefCell<Vec<FlowReport>>>;

struct Flow(Reports, usize);

impl gpui::Render for Flow {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{IntoElement, ParentElement, px};
        let reports = self.0.clone();
        let mut el = gpui::div().w(px(160.));
        if self.1 > 0 {
            el = el.line_clamp(self.1).text_ellipsis();
        }
        el.child(
            InlineFlow::new([
                "Some ".into_any_element(),
                Text::new("mixed").into_any_element(),
                " content that runs well past one line\nand a second".into_any_element(),
                gpui::div().size(px(8.)).into_any_element(),
            ])
            .on_report(move |report, _, _| reports.borrow_mut().push(report)),
        )
    }
}

#[gpui::test]
fn a_flow_reports_whether_its_clamp_cut_content_and_its_text(cx: &mut gpui::TestAppContext) {
    cx.update(rustryx_theme::init);
    for (clamp, truncated) in [(1, true), (0, false)] {
        let reports = Reports::default();
        let (_, cx) = cx.add_window_view({
            let reports = reports.clone();
            move |_, _| Flow(reports, clamp)
        });
        cx.run_until_parked();
        let last = reports.borrow().last().cloned().expect("it reports");
        assert_eq!(last.truncated, truncated, "clamp {clamp}");
        // The strings, the inline Text's text and the hard break; a box has none.
        assert_eq!(
            last.text.as_ref(),
            "Some mixed content that runs well past one line\nand a second"
        );
    }
}

struct Paragraph;

impl gpui::Render for Paragraph {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{
            InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _,
            px,
        };
        gpui::div().id("para").aria_id("para").w(px(480.)).child(
            Text::new("Read ")
                .child(crate::link::Link::new("docs", "the docs").href("https://example.com"))
                .child(" or ")
                .child(gpui::div().child("boxed"))
                .child(" now.")
                .into_any_element(),
        )
    }
}

// Fork patch R41: the inline flow reports the text it paints itself, so `text_content`
// reads a paragraph as `innerText` does, a link's words are text inside the link's node,
// and the rest are text nodes around it in reading order.
#[gpui::test]
fn a_flow_reports_its_text_to_text_content_and_the_accessibility_tree(
    cx: &mut gpui::TestAppContext,
) {
    use gpui::accesskit::Role;
    cx.update(rustryx_theme::init);
    let (_, cx) = cx.add_window_view(|_, _| Paragraph);
    let tree = crate::a11y_support::a11y_tree(cx);
    let text = cx
        .update(|window, _| window.text_content_by_aria_id("para"))
        .expect("the paragraph painted");
    assert_eq!(
        text.split_whitespace().collect::<Vec<_>>().join(" "),
        "Read the docs or boxed now."
    );
    let (link_id, link) = tree.find(Role::Link, "the docs");
    let inside: Vec<_> = link
        .children()
        .iter()
        .filter_map(|id| tree.node(*id).value())
        .collect();
    assert_eq!(inside, ["the docs"], "the link's words are inside it");
    // The window's children in reading order: text, the link, text, the box's text, text.
    let root = tree
        .0
        .nodes
        .iter()
        .find(|(_, node)| node.children().contains(&link_id))
        .map(|(_, node)| node)
        .expect("the link's parent");
    let order: Vec<String> = root
        .children()
        .iter()
        .map(|id| {
            let node = tree.node(*id);
            node.value()
                .or(node.label())
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .filter(|text| !text.is_empty())
        .collect();
    assert_eq!(order, ["Read", "the docs", "or", "boxed", "now."]);
}

// Text ORD2, AV1 (upstream #13955): a theme's own size rule wins over Core's size token
// and over its type rule, whatever order it writes them in; a size it does not style
// keeps Core's token.
#[test]
fn a_themes_own_size_rule_wins_whatever_order_it_writes_its_rules_in() {
    let rule = |when: &'static [(Cow<'static, str>, Cow<'static, str>)], size: f32| ComponentRule {
        target: Cow::Borrowed("text"),
        when: Cow::Borrowed(when),
        state: None,
        light: Cow::Owned(vec![Declaration::Style(StyleProp::FontSize(
            gpui::px(size).into(),
        ))]),
        dark: Cow::Owned(vec![]),
    };
    static SIZE_SM: [(Cow<'static, str>, Cow<'static, str>); 1] =
        [(Cow::Borrowed("size"), Cow::Borrowed("sm"))];
    static TYPE_BODY: [(Cow<'static, str>, Cow<'static, str>); 1] =
        [(Cow::Borrowed("type"), Cow::Borrowed("body"))];
    for rules in [
        vec![rule(&SIZE_SM, 21.), rule(&TYPE_BODY, 30.)],
        vec![rule(&TYPE_BODY, 30.), rule(&SIZE_SM, 21.)],
    ] {
        let theme = ResolvedTheme::new(
            Arc::new(Theme::default().with_rules(rules)),
            Appearance::Light,
            1280.0,
            Pointer::Fine,
        );
        let mut el = Text::new("x").size(TextSize::Sm).root(&theme);
        assert_eq!(el.style().text.font_size, Some(gpui::px(21.).into()));
        let core = TextSize::Lg.token(theme.tokens());
        let mut el = Text::new("x").size(TextSize::Lg).root(&theme);
        assert_eq!(
            el.style().text.font_size,
            Some(core),
            "an unstyled size keeps Core's"
        );
    }
}
