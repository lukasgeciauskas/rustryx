//! Upstream's page templates (`spec/templates.json`, from each template's
//! `template.doc.mjs`) and the Rust source of the ones ported: the gallery's
//! `apps/gallery/src/templates/<slug>.rs`.

use serde_json::Value;

const TEMPLATES: &str = include_str!("../../../spec/templates.json");

/// Each ported template's slug and Rust source.
const SOURCES: &[(&str, &str)] = &[
    (
        "ai-chat",
        include_str!("../../gallery/src/templates/ai_chat.rs"),
    ),
    (
        "ai-chat-landing",
        include_str!("../../gallery/src/templates/ai_chat_landing.rs"),
    ),
    (
        "blank",
        include_str!("../../gallery/src/templates/blank.rs"),
    ),
    (
        "canvas-editor",
        include_str!("../../gallery/src/templates/canvas_editor.rs"),
    ),
    (
        "centered-hero",
        include_str!("../../gallery/src/templates/centered_hero.rs"),
    ),
    (
        "checkout-wizard",
        include_str!("../../gallery/src/templates/checkout_wizard.rs"),
    ),
    (
        "classic-gallery",
        include_str!("../../gallery/src/templates/classic_gallery.rs"),
    ),
    (
        "contact-form",
        include_str!("../../gallery/src/templates/contact_form.rs"),
    ),
    (
        "course-detail",
        include_str!("../../gallery/src/templates/course_detail.rs"),
    ),
    (
        "dashboard",
        include_str!("../../gallery/src/templates/dashboard.rs"),
    ),
    (
        "dashboard-alert-rail",
        include_str!("../../gallery/src/templates/dashboard_alert_rail.rs"),
    ),
    (
        "dashboard-cohort-funnel",
        include_str!("../../gallery/src/templates/dashboard_cohort_funnel.rs"),
    ),
    (
        "dashboard-comparison",
        include_str!("../../gallery/src/templates/dashboard_comparison.rs"),
    ),
    (
        "dashboard-composition",
        include_str!("../../gallery/src/templates/dashboard_composition.rs"),
    ),
    (
        "dashboard-progress",
        include_str!("../../gallery/src/templates/dashboard_progress.rs"),
    ),
    (
        "dashboard-scorecard",
        include_str!("../../gallery/src/templates/dashboard_scorecard.rs"),
    ),
    (
        "detail-page",
        include_str!("../../gallery/src/templates/detail_page.rs"),
    ),
    (
        "documentation",
        include_str!("../../gallery/src/templates/documentation.rs"),
    ),
    (
        "documentation-design",
        include_str!("../../gallery/src/templates/documentation_design.rs"),
    ),
    (
        "documentation-technical",
        include_str!("../../gallery/src/templates/documentation_technical.rs"),
    ),
    (
        "editor",
        include_str!("../../gallery/src/templates/editor.rs"),
    ),
    (
        "file-explorer",
        include_str!("../../gallery/src/templates/file_explorer.rs"),
    ),
    (
        "form-two-column",
        include_str!("../../gallery/src/templates/form_two_column.rs"),
    ),
    (
        "form-wizard",
        include_str!("../../gallery/src/templates/form_wizard.rs"),
    ),
    (
        "form-wizard-dialog",
        include_str!("../../gallery/src/templates/form_wizard_dialog.rs"),
    ),
    (
        "form-wizard-inline",
        include_str!("../../gallery/src/templates/form_wizard_inline.rs"),
    ),
    (
        "form-wizard-vertical",
        include_str!("../../gallery/src/templates/form_wizard_vertical.rs"),
    ),
    (
        "gallery-hero",
        include_str!("../../gallery/src/templates/gallery_hero.rs"),
    ),
    ("ide", include_str!("../../gallery/src/templates/ide.rs")),
    (
        "incident-console",
        include_str!("../../gallery/src/templates/incident_console.rs"),
    ),
    (
        "kanban-board",
        include_str!("../../gallery/src/templates/kanban_board.rs"),
    ),
    (
        "library",
        include_str!("../../gallery/src/templates/library.rs"),
    ),
    (
        "login",
        include_str!("../../gallery/src/templates/login.rs"),
    ),
    (
        "login-card",
        include_str!("../../gallery/src/templates/login_card.rs"),
    ),
    (
        "login-split",
        include_str!("../../gallery/src/templates/login_split.rs"),
    ),
    (
        "login-sso",
        include_str!("../../gallery/src/templates/login_sso.rs"),
    ),
    (
        "messaging-shell",
        include_str!("../../gallery/src/templates/messaging_shell.rs"),
    ),
    (
        "mixed-gallery",
        include_str!("../../gallery/src/templates/mixed_gallery.rs"),
    ),
    (
        "payment-form",
        include_str!("../../gallery/src/templates/payment_form.rs"),
    ),
    (
        "product-detail",
        include_str!("../../gallery/src/templates/product_detail.rs"),
    ),
    (
        "product-gallery",
        include_str!("../../gallery/src/templates/product_gallery.rs"),
    ),
    (
        "settings",
        include_str!("../../gallery/src/templates/settings.rs"),
    ),
    (
        "settings-dialog",
        include_str!("../../gallery/src/templates/settings_dialog.rs"),
    ),
    (
        "settings-sidebar",
        include_str!("../../gallery/src/templates/settings_sidebar.rs"),
    ),
    (
        "shell-nav",
        include_str!("../../gallery/src/templates/shell_nav.rs"),
    ),
    (
        "shell-side-nav",
        include_str!("../../gallery/src/templates/shell_side_nav.rs"),
    ),
    (
        "shell-top-nav",
        include_str!("../../gallery/src/templates/shell_top_nav.rs"),
    ),
    (
        "side-gallery",
        include_str!("../../gallery/src/templates/side_gallery.rs"),
    ),
    (
        "table",
        include_str!("../../gallery/src/templates/table.rs"),
    ),
    (
        "table-collapsible",
        include_str!("../../gallery/src/templates/table_collapsible.rs"),
    ),
    (
        "table-comparison",
        include_str!("../../gallery/src/templates/table_comparison.rs"),
    ),
    (
        "table-filter",
        include_str!("../../gallery/src/templates/table_filter.rs"),
    ),
    (
        "table-grouped",
        include_str!("../../gallery/src/templates/table_grouped.rs"),
    ),
    (
        "table-inbox",
        include_str!("../../gallery/src/templates/table_inbox.rs"),
    ),
    (
        "table-page",
        include_str!("../../gallery/src/templates/table_page.rs"),
    ),
    (
        "table-tree",
        include_str!("../../gallery/src/templates/table_tree.rs"),
    ),
    (
        "theme-showcase",
        include_str!("../../gallery/src/templates/theme_showcase.rs"),
    ),
    (
        "work-item-detail",
        include_str!("../../gallery/src/templates/work_item_detail.rs"),
    ),
];

/// Every page template's doc, in upstream's order (by slug).
fn templates() -> Vec<Value> {
    match serde_json::from_str::<Value>(TEMPLATES) {
        Ok(Value::Array(list)) => list,
        _ => Vec::new(),
    }
}

fn text<'a>(doc: &'a Value, key: &str) -> &'a str {
    doc[key].as_str().unwrap_or("")
}

fn source(slug: &str) -> Option<&'static str> {
    SOURCES
        .iter()
        .find(|(s, _)| *s == slug)
        .map(|(_, src)| *src)
}

/// How many page templates are ported, and how many upstream has.
pub fn counts() -> (usize, usize) {
    let all = templates();
    let ported = all
        .iter()
        .filter(|doc| source(text(doc, "slug")).is_some())
        .count();
    (ported, all.len())
}

/// `rustryx template --list`: every template, ported ones marked `*`.
pub fn list() -> Result<(), String> {
    for doc in templates() {
        let slug = text(&doc, "slug");
        let mark = if source(slug).is_some() { "*" } else { " " };
        println!(
            "{mark} {slug:<26} {:<28} {}",
            text(&doc, "displayName"),
            text(&doc, "category")
        );
    }
    let (ported, total) = counts();
    println!("\n{ported}/{total} ported; * = ported. `rustryx template <name>` for one.");
    Ok(())
}

/// `rustryx template <name>`: a template's doc and, once ported, its Rust source. The name
/// is the slug or the display name, in any case.
pub fn show(name: &str) -> Result<(), String> {
    let docs = templates();
    let doc = docs
        .iter()
        .find(|doc| {
            text(doc, "slug").eq_ignore_ascii_case(name)
                || text(doc, "displayName").eq_ignore_ascii_case(name)
                || text(doc, "name").eq_ignore_ascii_case(name)
        })
        .ok_or_else(|| format!("no page template named `{name}`; see `rustryx template --list`"))?;
    let slug = text(doc, "slug");
    let ready = if doc["isReady"].as_bool() == Some(true) {
        "ready"
    } else {
        "not ready"
    };
    println!(
        "{} · {slug} · {} · {ready}",
        text(doc, "displayName"),
        text(doc, "category")
    );
    println!("{}", text(doc, "description"));
    let keywords: Vec<&str> = doc["keywords"]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !keywords.is_empty() {
        println!("Keywords: {}", keywords.join(", "));
    }
    match source(slug) {
        Some(src) => {
            println!(
                "\nRust source (apps/gallery/src/templates/{}.rs):\n",
                slug.replace('-', "_")
            );
            print!("{src}");
        }
        None => println!("\nNot ported yet."),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_names_an_upstream_template() {
        let docs = templates();
        assert_eq!(docs.len(), 58, "upstream ships 58 page templates");
        for (slug, src) in SOURCES {
            assert!(
                docs.iter().any(|doc| text(doc, "slug") == *slug),
                "{slug} is an upstream template"
            );
            assert!(
                src.contains(&format!("`{slug}`")),
                "{slug}'s source names it"
            );
        }
        assert_eq!(counts().0, SOURCES.len());
    }
}
