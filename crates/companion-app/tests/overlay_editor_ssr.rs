//! SSR oracle for the overlay layout editor (features 04 + 01): the editor
//! section of the overlay settings over a stored `overlayProfiles_v1`
//! document — six movable panels exactly once, the scale/order controls,
//! the target selector, the automatic switch and the active hint, in
//! every language and with a defective document refusing to overwrite.

#[path = "common/ssr_render.rs"]
mod ssr_render;

use companion_app::settings::log::provide_diagnostic_log;
use companion_app::settings::overlay::OverlayPanel;
use companion_app::settings::SettingsSignals;
use companion_app::AppState;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;
use ssr_render::render;

/// A stored document: automatic on, the default layout hides wards, places
/// the item panel scaled, and stacks skills behind it.
const DOCUMENT: &str = r#"{"version":1,"automatic":true,"defaultLayout":{"hidden":["wards"],"placements":{"panel":{"u":0.5,"v":0.25,"scale":1.25}},"order":["skills","panel"]},"byContext":{"ARAM":{"hidden":[]}}}"#;

fn render_editor(lang: &str, document: Option<&'static str>) -> String {
    let lang_key: &'static str = match lang {
        "de" => "de",
        "es" => "es",
        "ko" => "ko",
        _ => "en",
    };
    let mut entries: Vec<(&'static str, &'static str)> = vec![("uiLang_v1", lang_key)];
    if let Some(document) = document {
        entries.push(("overlayProfiles_v1", document));
    }
    render(move || {
        let state = use_hook(AppState::new);
        {
            let mut prefs = state.prefs();
            prefs.set(PrefStore::with_snapshot("main", entries.clone()));
        }
        use_context_provider(|| state.clone());
        provide_diagnostic_log();
        use_context_provider(SettingsSignals::new);
        rsx! { OverlayPanel { hidden: Vec::new() } }
    })
}

fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

#[test]
fn the_editor_seeds_from_the_stored_document() {
    let html = render_editor("en", Some(DOCUMENT));
    // The six movable panels exactly once, by their stage ids.
    for id in [
        "panel",
        "skills",
        "wards",
        "timers",
        "jungler",
        "jungle-route",
    ] {
        assert_eq!(
            count(&html, &format!("overlay-editor-panel-{id}\"")),
            1,
            "{id}"
        );
    }
    // The seeded placement carries its scale onto the stage.
    assert!(html.contains("×1.25"), "seeded scale missing: {html}");
    // The automatic switch follows the document.
    assert!(
        html.contains("overlay-editor-automatic"),
        "automatic switch missing"
    );
    // The active hint resolves the default layout out of game.
    assert!(
        html.contains("Active: Default layout"),
        "active hint missing"
    );
    // Ten module checkboxes and the ten profile targets.
    assert_eq!(
        count(&html, "id=\"overlay-editor-module-"),
        10,
        "module rows"
    );
    let editor_at = html.find("overlay-editor-card").expect("editor section");
    assert_eq!(
        count(&html[editor_at..], "<option"),
        18,
        "ten targets + four viewports (incl. custom) + four scenes"
    );
    // The scene selector and the custom-size field belong to the editor;
    // the custom inputs themselves render only for the custom viewport.
    assert!(
        html.contains("overlay-editor-scene"),
        "scene selector missing"
    );
    assert!(
        !html.contains("overlay-editor-custom-width"),
        "custom inputs render only for the custom viewport"
    );
    // Every panel carries its scale handle (in addition to the slider).
    assert_eq!(
        count(&html, "overlay-editor-scale-handle-"),
        6,
        "one scale handle per movable panel"
    );
    // No interactive element nests inside a panel button (axe
    // nested-interactive): the handle is the panel's sibling in the
    // positioning wrapper, so the panel's own closing tag stands
    // between the panel and its handle, and only the panel itself
    // carries role="button" in between.
    for id in [
        "panel",
        "skills",
        "wards",
        "timers",
        "jungler",
        "jungle-route",
    ] {
        let panel_at = html
            .find(&format!("id=\"overlay-editor-panel-{id}\""))
            .unwrap_or_else(|| panic!("{id}: panel missing"));
        let handle_at = html
            .find(&format!("id=\"overlay-editor-scale-handle-{id}\""))
            .unwrap_or_else(|| panic!("{id}: handle missing"));
        assert!(handle_at > panel_at, "{id}: handle must follow its panel");
        let between = &html[panel_at..handle_at];
        let panel_close = between
            .find("</div>")
            .unwrap_or_else(|| panic!("{id}: panel close missing before handle"));
        assert_eq!(
            count(&between[..panel_close], "role=\"button\""),
            1,
            "{id}: only the panel itself may be a button inside the panel"
        );
    }
    // The disabled scale slider (nothing selected) still carries a
    // visible, linked label (axe label rule) — never aria-hidden.
    let scale_at = html
        .find("id=\"overlay-editor-scale\"")
        .expect("scale slider");
    let label_window = &html[scale_at.saturating_sub(600)..scale_at];
    assert!(
        label_window.contains("for=\"overlay-editor-scale\""),
        "scale slider label must stay linked: {label_window}"
    );
    assert!(
        !label_window.contains("aria-hidden=\"true\""),
        "scale slider label must not be hidden: {label_window}"
    );
    assert!(
        html.contains(">Size<") || html.contains(">Größe<"),
        "generic scale label text missing"
    );
    // The layer list is a keyboard listbox with six options.
    assert!(html.contains("role=\"listbox\""), "layer listbox missing");
    assert_eq!(count(&html, "role=\"option\""), 6, "six layer options");
    assert_eq!(
        count(&html, "overlay-editor-option-"),
        6,
        "one option element per movable panel"
    );
    // No discard prompt stands in the first render (nothing is dirty).
    assert!(
        !html.contains("overlay-editor-discard"),
        "discard prompt must not render before a dirty target switch"
    );
    // The four fixed (never movable) reference layers stand on the stage
    // as labelled outlines, and the calibration reference links into the
    // loadscreen card's calibration controls.
    assert_eq!(
        count(&html, "overlay-editor-fixed-layer"),
        4,
        "four fixed reference layers"
    );
    assert!(
        html.contains("id=\"overlay-editor-calibration\""),
        "calibration reference missing"
    );
    assert!(
        html.contains("href=\"#ls-calibration-on\""),
        "calibration reference must point at the calibration controls"
    );
    // The outlines are aria-hidden, so the reason they cannot move is a
    // visible hint beside the stage, not a tooltip on the outline.
    assert!(
        html.contains("id=\"overlay-editor-fixed-hint\"") && html.contains("cannot be moved"),
        "fixed-layer hint missing"
    );
    // Save / Reset / Cancel are present, and no raw dictionary key is
    // shown as text (data-i18n attributes legitimately carry the keys).
    for id in [
        "overlay-editor-save",
        "overlay-editor-reset",
        "overlay-editor-cancel",
    ] {
        assert!(html.contains(id), "{id} missing");
    }
    assert!(!html.contains(">overlay.editor."), "raw editor key shown");
    assert!(
        !html.contains(">overlay.profiles."),
        "raw profiles key shown"
    );
}

#[test]
fn a_defective_document_disables_saving_and_says_so() {
    let html = render_editor("en", Some("{broken"));
    assert!(
        html.contains("overlay-editor-rejected"),
        "rejected note missing"
    );
    assert!(
        html.contains("will not be overwritten"),
        "rejected text missing"
    );
    // The save button renders disabled behind the rejection.
    let save_at = html.find("overlay-editor-save").expect("save button");
    let window = &html[save_at..save_at + 400];
    assert!(window.contains("disabled"), "save not disabled: {window}");
}

#[test]
fn the_editor_renders_in_every_language_without_raw_keys() {
    for lang in ["en", "de", "es", "ko"] {
        let html = render_editor(lang, Some(DOCUMENT));
        assert!(
            html.contains("overlay-editor-stage"),
            "{lang}: stage missing"
        );
        assert!(
            !html.contains(">overlay.editor."),
            "{lang}: raw editor key shown"
        );
        assert!(
            !html.contains(">overlay.profiles."),
            "{lang}: raw profiles key shown"
        );
        assert!(!html.contains(">live.buy."), "{lang}: raw buy key shown");
    }
}
