//! Test hooks of the web build. The Live Suite specs of the overlay settings
//! read globals of the old UI: `I18N` (translate, switch the language),
//! `LolData.OVERLAY_PANELS`, `OverlayCards.list()`/`refresh()`,
//! `jungleTracker.get()` and `window.log`. The web build publishes the same
//! names so the specs run unchanged against it. The hooks only read what the
//! components already hold and call the entry points the UI itself uses; the
//! desktop build has no page scripts and skips them.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::model::label;
use companion_core::overlay_cards::registry::{CARDS, OVERLAY_PANELS};
use companion_core::prefs::keys as K;
use serde_json::{json, Value};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::settings::log::DiagLog;
use crate::state::AppState;

#[wasm_bindgen(inline_js = r#"
export function install_hooks(translate, setLang, getLang, log, refreshJungle) {
  window.I18N = { t: translate, setLang, getLang };
  window.log = log;
  window.jungleUi = { refresh: refreshJungle };
}
export function time_label() { return new Date().toLocaleTimeString(); }
"#)]
extern "C" {
    fn install_hooks(
        translate: &Closure<dyn Fn(String) -> String>,
        set_lang: &Closure<dyn Fn(String)>,
        get_lang: &Closure<dyn Fn() -> String>,
        log: &Closure<dyn Fn(String)>,
        refresh_jungle: &Closure<dyn Fn()>,
    );
    fn time_label() -> String;
}

/// Publishes `window.I18N` and `window.log`. The closures live as long as the
/// page.
pub fn install(state: &AppState, log: DiagLog) {
    let for_t = state.clone();
    let translate: Closure<dyn Fn(String) -> String> =
        Closure::new(move |key: String| label(&key, for_t.lang_peek()).into_owned());
    let for_set = state.clone();
    let set_lang: Closure<dyn Fn(String)> = Closure::new(move |code: String| {
        if Lang::from_code(&code).is_some() {
            for_set.store_set(K::UI_LANG_V1, &code);
        }
    });
    let for_get = state.clone();
    let get_lang: Closure<dyn Fn() -> String> =
        Closure::new(move || for_get.lang_peek().code().to_owned());
    let write_log: Closure<dyn Fn(String)> =
        Closure::new(move |line: String| log.push_with_time(&line, &time_label()));
    let refresh_state = state.clone();
    let refresh_log = log;
    let refresh_jungle: Closure<dyn Fn()> = Closure::new(move || {
        let host = super::host::AppHost::new(refresh_state.clone(), refresh_log);
        crate::settings::overlay::runtime::refresh_ui(&host, refresh_state.jungle);
    });
    install_hooks(
        &translate,
        &set_lang,
        &get_lang,
        &write_log,
        &refresh_jungle,
    );
    translate.forget();
    set_lang.forget();
    get_lang.forget();
    write_log.forget();
    refresh_jungle.forget();
    let _ = dioxus::document::eval(&static_hooks());
}

/// The parts of the hooks that never change: the panel registry of
/// `LolData` and the card list of `OverlayCards`.
fn static_hooks() -> String {
    let panels: Vec<Value> = OVERLAY_PANELS
        .iter()
        .map(|panel| {
            let mut entry = json!({ "id": panel.id, "nameKey": panel.name_key });
            if !panel.movable {
                entry["movable"] = json!(false);
            }
            entry
        })
        .collect();
    let cards: Vec<Value> = CARDS
        .iter()
        .map(|card| {
            json!({
                "id": card.id, "titleKey": card.title_key, "descriptionKey": card.description_key,
                "toggleId": card.toggle_id,
            })
        })
        .collect();
    format!(
        "window.LolData = Object.assign(window.LolData || {{}}, {{ OVERLAY_PANELS: {panels} }});\
         window.OverlayCards = {{ list: () => {cards}.map((card) => ({{ ...card }})), refresh() {{}} }};",
        panels = Value::Array(panels),
        cards = Value::Array(cards),
    )
}

/// Mirrors the tracker snapshot into `window.jungleTracker.get()`, the read
/// the specs use to prove what the tracker confirmed.
pub fn publish_tracker(state: &AppState) {
    let snapshot = state.overlay.peek(|model| {
        model.jungle.get().map(|snapshot| {
            json!({
                "revision": snapshot.revision, "status": snapshot.status,
                "config": snapshot.config.to_value(),
            })
        })
    });
    let script = format!(
        "window.jungleTracker = {{ get: () => ({}) }};",
        snapshot.map_or_else(|| "null".to_owned(), |value| value.to_string())
    );
    let _ = dioxus::document::eval(&script);
}
