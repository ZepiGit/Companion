//! The actions of the page: Auto-Import (`#btn-auto-import`), "Save as build"
//! (`#rec-act-save`, `#rec-adopt`), "Use in Live", the overlay settings and
//! "★ Favorit" of a pro match.
//!
//! Auto-Import is the one write to the League client here, and it stays a
//! user-triggered opt-in (DECISIONS D-01): only the click sends
//! `import_runes` and `import_spells`, nothing imports by itself, and the
//! toast reports what happened.

use companion_core::build::BuildData;
use companion_core::builds_model::{pro_import_ids, BuildAction, BuildList};
use companion_core::i18n::Lang;
use companion_core::rec_model::{adopt_build, auto_import, runes_import_log, spells_import_log};
use companion_core::shell::TabId;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::ProMatch;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::Value;

use super::{asset_version, item_db};
use crate::builds::probuilds_card::pro_summary;
use crate::builds::{item_version, show_toast};
use crate::data::builds as store_builds;
use crate::data::champion::ChampionPick;
use crate::i18n_ctx;
use crate::state::{log_info, AppState};

/// The buttons of the action row.
#[component]
pub fn ActionButtons(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let import_state = state.clone();
    let overlay_state = state.clone();
    rsx! {
        div { class: "rec-action-btns",
            button {
                id: "btn-auto-import",
                class: "btn import-btn",
                "data-i18n": "import.auto",
                title: "Auto-Import Runes & Spells",
                onclick: move |_| run_auto_import(&import_state),
                {i18n_ctx::tr(lang, "import.auto").as_ref()}
            }
            button {
                id: "rec-act-overlay",
                class: "mini",
                "data-i18n": "rec.actions.overlay",
                onclick: move |_| open_overlay_settings(&overlay_state),
                {i18n_ctx::tr(lang, "rec.actions.overlay").as_ref()}
            }
        }
    }
}

/// Which toast a finished import shows: a failure first, then a page that
/// could not be sent, then the success; nothing when nothing was asked.
pub fn import_toast(failed: bool, incomplete: bool, sent: bool) -> Option<&'static str> {
    if failed {
        Some("import.failed")
    } else if incomplete {
        Some("import.incomplete")
    } else if sent {
        Some("import.sent")
    } else {
        None
    }
}

/// The Auto-Import click: the first rune page and the first spell pair of the
/// shown recommendation go to the client.
pub fn run_auto_import(state: &AppState) {
    let detail = state.data.champs.detail.clone();
    let (rec, champion) = {
        let page = detail.page.peek();
        (page.last_rec.clone(), page.last_champ.clone())
    };
    let assets = state.data.static_data.state.peek().assets();
    let rec_pos = state.data.champs.rec_pos.peek().clone();
    let plan = auto_import(
        rec.as_ref(),
        champion.as_ref().map(|champ| champ.name.as_str()),
        &assets,
        state.mode(),
        &rec_pos,
    );
    if let Some(line) = plan.log {
        log_info(line);
    }
    if rec.is_none() || champion.is_none() {
        return;
    }
    let incomplete = plan.runes.is_none() && plan.log.is_some();
    let backend = state.backend();
    let lang = state.lang_peek();
    spawn(async move {
        let mut failed = false;
        let mut sent = false;
        // Both commands go out at once, like the two independent invokes of
        // the old handler; each logs its own answer.
        let runes = async {
            match &plan.runes {
                Some(runes) => {
                    let result = backend.invoke(CommandName::ImportRunes, runes.args()).await;
                    log_info(&runes_import_log(&result));
                    Some(result.is_ok())
                }
                None => None,
            }
        };
        let spells = async {
            match &plan.spells {
                Some(spells) => {
                    let result = backend
                        .invoke(CommandName::ImportSpells, spells.args())
                        .await;
                    log_info(&spells_import_log(&result));
                    Some(result.is_ok())
                }
                None => None,
            }
        };
        let (runes, spells) = futures_util::join!(runes, spells);
        for outcome in [runes, spells].into_iter().flatten() {
            sent = true;
            failed |= !outcome;
        }
        if let Some(key) = import_toast(failed, incomplete, sent) {
            show_toast(lang, key);
        }
    });
}

/// `openOverlaySettings`: the settings tab with its overlay subtab.
pub fn open_overlay_settings(state: &AppState) {
    state.switch_tab(TabId::Settings);
    spawn(async {
        let _ = dioxus::document::eval(
            r#"document.querySelector('#settings-subtabs .subtab[data-subtab="overlay"]')?.click();"#,
        )
        .await;
    });
}

/// `showBuild(view, focusId)`: scrolls the target into view, smoothly unless
/// the user asks for reduced motion.
pub fn scroll_into_view(target: &'static str) {
    let script = format!(
        r#"(() => {{
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    document.getElementById({})?.scrollIntoView?.({{ block: "start", behavior: reduce ? "auto" : "smooth" }});
}})();"#,
        Value::String(target.to_owned())
    );
    spawn(async move {
        let _ = dioxus::document::eval(&script).await;
    });
}

/// The builds tab edits `champion` (`uiScope` and the champion pill).
fn edit_in_builds_tab(state: &AppState, champion: i64) {
    let name = state
        .data
        .static_data
        .state
        .peek()
        .assets()
        .champs
        .and_then(|champs| champs.get(&champion).map(|champ| champ.name.clone()))
        .unwrap_or_default();
    let mut request = state.data.champion.scope_request;
    request.set(Some(ChampionPick { id: champion, name }));
}

/// "Save as build": the rendered recommendation with the chosen variant
/// becomes a build of its champion, and the builds tab opens on it.
pub fn save_as_build(state: &AppState) {
    let detail = state.data.champs.detail.clone();
    let (rec, core) = {
        let page = detail.page.peek();
        let Some(view) = page.view.as_ref() else {
            return;
        };
        let Some(core) = view.chosen_core() else {
            return;
        };
        (view.rec.clone(), core.clone())
    };
    let Some(db) = item_db(state) else {
        return;
    };
    let assets = state.data.static_data.state.peek().assets();
    let known = |id: i64| {
        assets
            .champs
            .as_ref()
            .is_some_and(|champs| champs.contains_key(&id))
    };
    let version = asset_version(state);
    let lang = state.lang_peek();
    let Some(outcome) = adopt_build(&rec, &core, &db, known, version.as_deref(), lang) else {
        return;
    };
    store_builds::dispatch(state, outcome.action.clone());
    edit_in_builds_tab(state, outcome.champion);
    log_info(&outcome.log_line());
    show_toast(lang, "builds.savedToast");
    state.switch_tab(TabId::Builds);
}

/// "★ Favorit" of a pro match (`saveProAsFavorite`): the match becomes the
/// build `Pro: <name>` of the page's champion and its favorite; pressing it on
/// the favorite again clears the favorite.
pub fn save_pro_favorite(state: &AppState, m: &ProMatch) {
    let champion = state.data.champs.detail.page.peek().champion;
    let db = item_db(state);
    let (Some(champion), Some(db)) = (champion, db) else {
        log_info("Kein Champion/Item-DB \u{2014} Favorit nicht gespeichert.");
        return;
    };
    let ids = pro_import_ids(&db, &m.final_build);
    if ids.is_empty() {
        log_info("Pro-Build leer oder nur unbekannte Items.");
        return;
    }
    let name = format!(
        "Pro: {}",
        m.name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or("Match")
    );
    let Ok(data) = serde_json::from_value::<BuildData>(store_builds::current(state)) else {
        return;
    };
    let list = BuildList::of(&data, champion);
    let existing = list.builds.iter().position(|build| build.name == name);
    let removing = existing.is_some() && existing == list.builds.iter().position(|build| build.fav);
    store_builds::dispatch(
        state,
        BuildAction::SaveProFavorite {
            champion,
            name: m.name.clone(),
            ids,
            pro: pro_summary(m),
            patch: None,
            asset_version: item_version(Some(&db)),
        },
    );
    let lang = state.lang_peek();
    if removing {
        log_info(&format!("\u{2605} Favorit aufgehoben: \"{name}\"."));
        show_toast(lang, "builds.favRemovedToast");
        return;
    }
    edit_in_builds_tab(state, champion);
    show_toast(lang, "builds.favToast");
}

#[cfg(test)]
mod tests {
    use super::import_toast;

    #[test]
    fn the_toast_names_a_failure_first_then_an_incomplete_page_then_the_success() {
        assert_eq!(import_toast(true, true, true), Some("import.failed"));
        assert_eq!(import_toast(false, true, true), Some("import.incomplete"));
        assert_eq!(import_toast(false, true, false), Some("import.incomplete"));
        assert_eq!(import_toast(false, false, true), Some("import.sent"));
        assert_eq!(
            import_toast(false, false, false),
            None,
            "nothing asked, nothing shown"
        );
        for key in ["import.failed", "import.incomplete", "import.sent"] {
            assert_ne!(
                companion_core::i18n::t(key, companion_core::i18n::Lang::De),
                key,
                "{key} has a text"
            );
        }
    }
}
