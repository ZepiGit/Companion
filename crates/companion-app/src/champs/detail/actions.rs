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
use companion_core::rec_model::{
    adopt_build, auto_import, import_feedback, runes_import_log, spells_import_log, ImportOutcome,
};
use companion_core::shell::TabId;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::ProMatch;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::Value;

use super::{asset_version, item_db};
use crate::builds::probuilds_card::{pro_favorite_name, pro_favorite_removing, pro_summary};
use crate::builds::{item_version, show_toast};
use crate::data::builds as store_builds;
use crate::i18n_ctx;
use crate::state::{log_info, AppState};
use companion_core::champs_model::ChampRef;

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

/// What became of one command: `None` when it was not sent.
fn outcome(result: Option<bool>, incomplete: bool) -> ImportOutcome {
    match result {
        Some(true) => ImportOutcome::Sent,
        Some(false) => ImportOutcome::Failed,
        None if incomplete => ImportOutcome::Incomplete,
        None => ImportOutcome::Absent,
    }
}

/// Sends one import command when its plan exists and logs its answer.
async fn send_import(
    backend: &crate::state::AppBackend,
    command: CommandName,
    args: Option<Value>,
    log: fn(&Result<Value, String>) -> String,
) -> Option<bool> {
    let args = args?;
    let result = backend.invoke(command, args).await;
    log_info(&log(&result));
    Some(result.is_ok())
}

/// The Auto-Import click: the first rune page and the first spell pair of the
/// shown recommendation go to the client, and the toast names what the client
/// got, command by command.
fn run_auto_import(state: &AppState) {
    let detail = state.data.champs.detail.clone();
    let (rec, champion) = {
        let page = detail.page.peek();
        (page.last_rec.clone(), page.last_champ.clone())
    };
    let assets = state.data.static_data.assets();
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
    let incomplete = plan.runes_incomplete();
    let backend = state.backend();
    spawn(async move {
        // Both commands go out at once, like the two independent invokes of
        // the old handler; each logs its own answer.
        let runes = send_import(
            &backend,
            CommandName::ImportRunes,
            plan.runes.as_ref().map(|runes| runes.args()),
            runes_import_log,
        );
        let spells = send_import(
            &backend,
            CommandName::ImportSpells,
            plan.spells.as_ref().map(|spells| spells.args()),
            spells_import_log,
        );
        let (runes, spells) = futures_util::join!(runes, spells);
        show_toast(import_feedback(
            outcome(runes, incomplete),
            outcome(spells, false),
        ));
    });
}

/// `openOverlaySettings`: the settings tab with its overlay subtab.
fn open_overlay_settings(state: &AppState) {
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
        // Dioxus reveals the target on the next frame when leaving Trends.
        r#"await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
const id = {};
const main = document.querySelector('main#main');
const target = document.getElementById(id);
const active = document.querySelector('#champion-detail-tabs [aria-current="page"]');
if (main?.contains(target) && target.getClientRects().length && active?.getAttribute('aria-controls') === id) {{
    const viewport = main.getBoundingClientRect();
    const rect = target.getBoundingClientRect();
    const margin = parseFloat(getComputedStyle(target).scrollMarginTop) || 0;
    const top = main.scrollTop + (rect.top - viewport.top) * main.clientHeight / viewport.height - margin;
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    main.scrollTo({{ top, behavior: reduce ? "auto" : "smooth" }});
}}"#,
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
        .assets()
        .champs
        .as_ref()
        .and_then(|champs| champs.get(&champion).map(|champ| champ.name.clone()))
        .unwrap_or_default();
    let mut request = state.data.champion.scope_request;
    request.set(Some(ChampRef { id: champion, name }));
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
    save_recommendation_as_build(state, &rec, &core);
}

/// `#live-act-save`: the live board's recommendation with its first core
/// option, the same adopt path as the detail page. The board guard is
/// released before the write so the builds tab can read the store.
pub(crate) fn save_live_as_build(state: &AppState) {
    let (rec, core) = {
        let board = state.board.board.peek();
        let panel = &board.panel;
        if panel.save_hidden {
            return;
        }
        let Some(rec) = panel.rec.clone() else {
            return;
        };
        let Some(core) = rec
            .get("core")
            .and_then(Value::as_array)
            .and_then(|cores| cores.first())
            .cloned()
        else {
            return;
        };
        (rec, core)
    };
    save_recommendation_as_build(state, &rec, &core);
}

/// Shared tail of "Save as build": item filter, store write, champion scope,
/// toast and the switch onto the builds tab. `core` is the chosen core row
/// (`adopt_build`'s second argument), not a typed variant.
fn save_recommendation_as_build(state: &AppState, rec: &Value, core: &Value) {
    let Some(db) = item_db(state) else {
        return;
    };
    let assets = state.data.static_data.assets();
    let known = |id: i64| {
        assets
            .champs
            .as_ref()
            .is_some_and(|champs| champs.contains_key(&id))
    };
    let version = asset_version(state);
    let lang = state.lang_peek();
    let Some(outcome) = adopt_build(rec, core, &db, known, version.as_deref(), lang) else {
        return;
    };
    store_builds::dispatch(state, outcome.action.clone());
    edit_in_builds_tab(state, outcome.champion);
    log_info(&outcome.log_line());
    show_toast("builds.savedToast");
    // The tab change is the click's visible result. The gold pass follows:
    // the live card stays mounted, so the new target shows without another tick.
    let mut view = state.data.builds_view;
    view.set(crate::builds::BuildsView::Editor);
    state.switch_tab(TabId::Builds);
    state.board.refresh_gold(state);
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
    let name = pro_favorite_name(m);
    let Ok(data) = serde_json::from_value::<BuildData>(store_builds::current(state)) else {
        return;
    };
    let list = BuildList::of(&data, champion);
    let removing = pro_favorite_removing(&list, &name);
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
    if removing {
        log_info(&format!("\u{2605} Favorit aufgehoben: \"{name}\"."));
        show_toast("builds.favRemovedToast");
        return;
    }
    edit_in_builds_tab(state, champion);
    show_toast("builds.favToast");
}

#[cfg(test)]
mod tests {
    use super::outcome;
    use companion_core::rec_model::ImportOutcome;

    #[test]
    fn a_command_that_was_not_sent_is_incomplete_only_for_an_incomplete_page() {
        assert_eq!(outcome(Some(true), true), ImportOutcome::Sent);
        assert_eq!(outcome(Some(false), false), ImportOutcome::Failed);
        assert_eq!(outcome(None, true), ImportOutcome::Incomplete);
        assert_eq!(outcome(None, false), ImportOutcome::Absent);
    }
}
