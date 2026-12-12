//! The bar above the match list: the queue filter, the manual sync and — with
//! a Riot key set — the Riot backfill, and the status line under them
//! (`historyBar`, `runSync`, `runRiotBackfill` of ui/main.js). The decisions
//! (which note follows which answer, when the backfill is offered) are
//! `companion_core::profile_history::source`; the runs are the chains here.
//!
//! The Riot key never reaches this code: the bar only asks whether one is set
//! (`riotApiKey_v1`), and the backfill command carries the region and a count.
//! The backend reads the key from its own storage and sends it to the Riot
//! API only.

use companion_core::champs_model::rec_region;
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::profile_history::source::{
    backfill_outcome, backfill_region, sync_outcome, HistoryNote, RunOutcome, SyncAnswer,
    HISTORY_FILTERS,
};
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, RiotBackfillArgs};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::state::{fill_history, SyncKind};
use super::{spawn_backfill, spawn_fill, spawn_sync};
use crate::i18n_ctx;
use crate::profile::state::ProfileHost;
use crate::state::AppState;

/// How many games the backfill asks Riot for.
const BACKFILL_COUNT: u32 = 100;

/// The answer of a sync command; `null` and unreadable text read as an
/// answer without a count.
fn read_answer(value: Value) -> SyncAnswer {
    serde_json::from_value(value).unwrap_or_default()
}

/// The shared tail of both runs: the note of the outcome, the reload it
/// asks for, and the released run flag.
async fn finish_run(
    host: &impl ProfileHost,
    backend: &impl Backend,
    build: u64,
    note: HistoryNote,
    reload: bool,
) {
    host.with_history(|history| history.set_note(note));
    if reload {
        fill_history(host, backend, build).await;
    }
    host.with_history(|history| history.end_run());
}

/// One run of either button: take the flag, ask the backend with the
/// arguments of the run, and finish with the outcome of its answer. The
/// flag keeps a second click — on either button — from pulling the same
/// pages twice; the arguments are built only once the flag is taken.
async fn execute_run(
    host: &impl ProfileHost,
    backend: &impl Backend,
    build: u64,
    kind: SyncKind,
    command: CommandName,
    args: impl FnOnce() -> Value,
    outcome_of: fn(Result<SyncAnswer, String>) -> RunOutcome,
) {
    if !host.with_history(|history| history.begin_run(kind, build)) {
        return;
    }
    let answer = backend.invoke(command, args()).await.map(read_answer);
    let outcome = outcome_of(answer);
    finish_run(host, backend, build, outcome.note, outcome.reload).await;
}

/// `runSync`: pulls the games of the client into the local store, then
/// reloads the list.
pub(crate) async fn run_sync(host: &impl ProfileHost, backend: &impl Backend, build: u64) {
    execute_run(
        host,
        backend,
        build,
        SyncKind::Lcu,
        CommandName::SyncMatchHistory,
        || json!({}),
        sync_outcome,
    )
    .await;
}

/// `runRiotBackfill`: pulls the full history through the Riot web API. It takes
/// longer than the client sync (rate limits). Progress stays when a run
/// stops on an error, because the writes are idempotent, so the list reloads
/// after every answer.
pub(crate) async fn run_backfill(host: &impl ProfileHost, backend: &impl Backend, build: u64) {
    execute_run(
        host,
        backend,
        build,
        SyncKind::Riot,
        CommandName::RiotBackfill,
        || {
            let region =
                host.with_store(|store| rec_region(store.get_item(PrefKeys::REC_REGION_V1)));
            serde_json::to_value(RiotBackfillArgs {
                region,
                count: BACKFILL_COUNT,
            })
            .expect("args serialize")
        },
        backfill_outcome,
    )
    .await;
}

/// `.history-bar`: queue choice, the sync buttons and the status line.
#[component]
pub(crate) fn HistoryBar(build_id: u64, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let (queue_id, busy_lcu, busy_riot, note) = {
        let history = app.profile.history.read();
        (
            history.queue_id,
            history.busy(SyncKind::Lcu, build_id),
            history.busy(SyncKind::Riot, build_id),
            history.note.text(&t),
        )
    };
    // The backfill needs a key and a Riot region: `GLOBAL` is not a Riot
    // concept. Only the presence of the key matters here.
    let offers_backfill = {
        let prefs = app.prefs();
        let prefs = prefs.read();
        backfill_region(
            prefs.get(PrefKeys::RIOT_API_KEY_V1),
            prefs.get(PrefKeys::REC_REGION_V1),
        )
        .is_some()
    };
    let on_queue = {
        let app = app.clone();
        move |event: Event<FormData>| {
            let value = event.value();
            // The empty string is the sentinel for all queues: a select value
            // cannot hold null, and it does not parse, so it reads as `None`
            // like any non-numeric value.
            let queue = value.parse::<i64>().ok();
            // The list is read for the build the bar belongs to now: the
            // `match-history` event may have rebuilt it since the bar rendered.
            let mut history = app.profile.history;
            let build = history.write().change_queue(queue);
            spawn_fill(&app, build);
        }
    };
    let sync = {
        let app = app.clone();
        move |_| spawn_sync(&app)
    };
    let backfill = {
        let app = app.clone();
        move |_| spawn_backfill(&app)
    };
    rsx! {
        div { class: "history-bar",
            label { class: "history-filter-label", r#for: "history-queue", {t("history.filter")} }
            select { id: "history-queue", class: "history-queue", onchange: on_queue,
                for (id, key) in HISTORY_FILTERS {
                    option {
                        key: "{key}",
                        value: id.map_or_else(String::new, |id| id.to_string()),
                        selected: id == queue_id,
                        {t(key)}
                    }
                }
            }
            button {
                class: "history-sync",
                "type": "button",
                disabled: busy_lcu,
                onclick: sync,
                {t(if busy_lcu { "history.syncing" } else { "history.sync" })}
            }
            if offers_backfill {
                button {
                    id: "history-riot-backfill",
                    class: "history-sync",
                    "type": "button",
                    disabled: busy_riot,
                    onclick: backfill,
                    {t(if busy_riot { "history.riotBackfilling" } else { "history.riotBackfill" })}
                }
            }
            div { id: "history-note", class: "history-note", "aria-live": "polite", "{note}" }
        }
    }
}
