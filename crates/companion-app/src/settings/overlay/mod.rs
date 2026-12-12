//! The Overlay section of the settings (`#subtab-overlay`): the global
//! controls and the eleven switchable cards plus the fullscreen info card, as
//! `ui/overlay-cards.js` builds them. The state machines are
//! `companion_core::overlay_cards`; [`runtime`] runs the commands and writes
//! behind the switches; the components in the sibling modules paint.
//!
//! The cards are bound once the storage snapshot is in: until then they show
//! the structure only (switches off, statuses unknown), exactly like the old
//! page between `mount()` and `bind()`.

pub mod calibration;
pub mod card;
pub(crate) mod editor;
pub mod events;
pub mod fullscreen;
pub(crate) mod globals;
pub(crate) mod hold;
pub mod host;
pub(crate) mod illustration;
pub mod preview;
pub mod runtime;
pub mod speech;
#[cfg(target_arch = "wasm32")]
mod web_hooks;

use companion_core::i18n::Lang;
use companion_core::overlay_cards::model::{OverlayModel, ViewCtx, LOADSCREEN};
use companion_core::overlay_cards::registry::{Group, CARDS};
use companion_core::prefs::keys as K;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;

use crate::settings::log::DiagLog;
use crate::settings::{hidden_at, text};
use crate::state::AppState;

use self::card::OverlayCard;
use self::fullscreen::FullscreenCard;
use self::globals::Globals;
use self::host::AppHost;

/// Which cards have their details open (the disclosure state of the page).
#[derive(Clone, Copy)]
pub struct Disclosures(pub Signal<Vec<bool>>);

/// The page behind the chains, for a handler.
pub(crate) fn use_host() -> AppHost {
    let state = use_context::<AppState>();
    let log = use_context::<DiagLog>();
    AppHost::new(state, log)
}

/// Reads the model for a render with the store and the facts of the page. The
/// reader repaints whenever any of them changes.
pub(crate) fn read_overlay<R>(
    state: &AppState,
    read: impl FnOnce(&OverlayModel, &PrefStore, &ViewCtx) -> R,
) -> R {
    read_overlay_with(state, "", read)
}

fn read_overlay_with<R>(
    state: &AppState,
    config_status: &str,
    read: impl FnOnce(&OverlayModel, &PrefStore, &ViewCtx) -> R,
) -> R {
    let facts = state.overlay.facts();
    let lang = state.lang();
    let in_game = state.in_game();
    let prefs = state.prefs();
    let store = prefs.read();
    let ctx = runtime::view_ctx(
        lang,
        crate::profile::now_ms() as f64,
        in_game,
        &facts,
        config_status,
    );
    state.overlay.read(|model| read(model, &store, &ctx))
}

// Search flags, disclosures and writes use registry indices even when the cards move.
fn group_key(group: Group) -> &'static str {
    match group {
        Group::Rift => "mode.rift",
        Group::AramArena => "mode.alt",
    }
}

/// The text content of the thirteen settings cards, for the search of the
/// settings page. `config_status` is the status line of the game-config card,
/// which the fullscreen card mirrors.
pub(crate) fn card_texts(state: &AppState, config_status: &str) -> Vec<String> {
    read_overlay_with(state, config_status, |model, store, ctx| {
        let mut texts = model.texts(store, ctx);
        for (index, card) in texts[1..=CARDS.len()].iter_mut().enumerate() {
            card.push(' ');
            card.push_str(&text(ctx.lang, group_key(CARDS[index].group)));
        }
        if let Some(fullscreen) = texts.last_mut() {
            fullscreen.push_str(&text(ctx.lang, "settings.gameConfig"));
        }
        // The layout editor stands beside the cards host, so its terms
        // ride on the global card's text: searching them shows the whole
        // overlay section with the editor.
        if let Some(globals) = texts.first_mut() {
            for key in [
                "overlay.editor.title",
                "overlay.editor.intro",
                "overlay.editor.target",
                "overlay.editor.viewport",
                "overlay.editor.scene",
                "overlay.editor.layers",
                "overlay.editor.listHint",
                "overlay.editor.scale",
                "overlay.editor.automatic",
                "overlay.editor.save",
                "overlay.editor.reset",
                "overlay.editor.stage",
                "overlay.editor.hiddenHeading",
            ] {
                globals.push(' ');
                globals.push_str(&text(ctx.lang, key));
            }
        }
        texts
    })
}

/// The pass over the stored values the page reads as JSON at the binding: a
/// value that does not parse is removed on its first read.
fn sanitize_stored_json(state: &AppState) {
    let corrupt: Vec<&str> = {
        let prefs = state.prefs();
        let store = prefs.peek();
        [
            K::OVERLAY_HOLD_V1,
            K::BUILD_HOTKEYS_V1,
            K::LOADING_CALIBRATION_V1,
        ]
        .into_iter()
        .filter(|key| companion_core::overlay_cards::is_corrupt_json(store.get(key)))
        .collect()
    };
    for key in corrupt {
        state.with_store(|store| store.remove_item(key));
    }
}

/// The Overlay section. `hidden` is the search result per settings card in
/// registry order: the global section, the eleven cards, the fullscreen card.
#[component]
pub fn OverlayPanel(hidden: Vec<bool>) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    use_context_provider(|| Disclosures(Signal::new(vec![false; CARDS.len()])));
    let lang: Lang = state.lang();
    let bound = state.overlay.is_bound();

    // The globals the Live Suite specs read, in the web build only.
    #[cfg(target_arch = "wasm32")]
    {
        let log = use_context::<DiagLog>();
        use_hook({
            let state = state.clone();
            move || web_hooks::install(&state, log)
        });
        use_effect({
            let state = state.clone();
            move || {
                let _ = state.overlay.read(|model| model.jungle.signature());
                web_hooks::publish_tracker(&state);
            }
        });
    }

    // The preview follows the page: the item table, the carried items, the
    // gold and the builds.
    preview::use_preview_page(&state);

    // Whether this window can speak; until the probe answers there is no
    // speech.
    use_hook({
        let overlay = state.overlay.clone();
        move || {
            spawn(async move { speech::detect(&overlay).await });
        }
    });

    // The binding of the cards: once the storage snapshot is in.
    use_effect({
        let state = state.clone();
        let host = host.clone();
        move || {
            if !state.boot_ready() || state.overlay.is_bound_peek() {
                return;
            }
            sanitize_stored_json(&state);
            runtime::bind(&host);
            let host = host.clone();
            spawn(async move { runtime::hydrate(&host).await });
        }
    });

    // The keys the backend polls follow the stored hold rows and hotkeys. Only
    // a change of those two values wakes the effect.
    let polled = use_memo({
        let state = state.clone();
        move || {
            let prefs = state.prefs();
            let store = prefs.read();
            (
                store.get(K::OVERLAY_HOLD_V1).map(str::to_owned),
                store.get(K::BUILD_HOTKEYS_V1).map(str::to_owned),
            )
        }
    });
    use_effect({
        let state = state.clone();
        let host = host.clone();
        move || {
            let _ = polled();
            if !state.overlay.is_bound() {
                return;
            }
            let host = host.clone();
            spawn(async move { runtime::push_polled_keys(&host).await });
        }
    });

    rsx! {
        div { id: "overlay-cards-host",
            Globals { hidden: hidden_at(&hidden, 0), lang, bound }
            div { class: "settings-overlay-grid", id: "overlay-card-grid",
                for group in [Group::Rift, Group::AramArena] {
                    {
                        // The wide loading-screen card closes the two-column Rift grid.
                        let cards = (0..CARDS.len())
                            .filter(|&i| i != LOADSCREEN && CARDS[i].group == group)
                            .chain((CARDS[LOADSCREEN].group == group).then_some(LOADSCREEN));
                        let empty = cards.clone().all(|index| hidden_at(&hidden, index + 1));
                        rsx! {
                            h2 { class: "overlay-group-title", hidden: empty, "data-i18n": group_key(group),
                                {text(lang, group_key(group)).into_owned()}
                            }
                            for index in cards {
                                OverlayCard { key: "{index}", index, hidden: hidden_at(&hidden, index + 1), lang, bound }
                            }
                        }
                    }
                }
                h2 { class: "overlay-group-title", hidden: hidden_at(&hidden, CARDS.len() + 1), "data-i18n": "settings.gameConfig",
                    {text(lang, "settings.gameConfig").into_owned()}
                }
                FullscreenCard { hidden: hidden_at(&hidden, CARDS.len() + 1), lang, bound }
            }
        }
        // The layout editor stands beside the cards host, not inside it:
        // it is additive (the eleven disclosures above are untouched) and
        // the host's search/snapshot markup stays byte-identical.
        editor::OverlayEditor { lang, bound }
    }
}
