//! Opt-in live performance card backed by the pure core progress tracker.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::live_board::build_window::{
    BuildWindow, WindowRequest, WindowStatus, WindowVerdict, HISTORY_ROWS,
};
use companion_core::live_board::performance::{ProgressInputs, ProgressState, TargetFact};
use companion_core::prefs::keys as PrefKeys;
use companion_core::profile_history::data::{HistoryRow, Timeline};
use companion_core::rec_model::locale_number;
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, GameIdArgs, GetMatchHistoryArgs};
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n_ctx::tr;
use crate::state::AppState;

#[derive(Clone)]
pub(crate) struct PerformanceHandle {
    state: Rc<RefCell<ProgressState>>,
    ended: Signal<Option<companion_core::live_board::performance::ProgressSummary>>,
    revision: Signal<u64>,
}

impl PerformanceHandle {
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(ProgressState::default())),
            ended: Signal::new(None),
            revision: Signal::new(0),
        }
    }

    fn enabled(&self, app: &AppState) -> bool {
        app.prefs().peek().get(PrefKeys::LIVE_PROGRESS_V1) == Some("1")
    }

    fn with_inputs<R>(
        &self,
        app: &AppState,
        db: &companion_core::items::ItemDb,
        f: impl FnOnce(ProgressInputs<'_>) -> R,
    ) -> R {
        let rules = app
            .live
            .session
            .peek()
            .effective_context()
            .map(|context| context.item_context())
            .unwrap_or_default();
        let board = app.board.board.peek();
        let target = board
            .next
            .target_id
            .zip(board.next.target_net)
            .map(|(id, net_cost)| TargetFact::new(db, &rules, id, net_cost as f64));
        // The saved order counts only for the mode and variant it was saved
        // for, the same rule the overlay skill panel applies.
        let session = app.live.session.peek();
        let order = session
            .effective_context()
            .and_then(|context| context.champion_id())
            .zip(session.live())
            .and_then(|(champion, live)| {
                companion_core::overlay::skills::saved_order_keys(
                    &app.prefs().peek(),
                    champion,
                    live,
                )
            });
        f(ProgressInputs {
            db,
            rules: &rules,
            target,
            skill_order: order.as_deref(),
        })
    }

    fn bump(&self) {
        let mut revision = self.revision;
        let next = revision.peek().wrapping_add(1);
        revision.set(next);
    }

    fn active(&self, app: &AppState) -> bool {
        if self.enabled(app) {
            return true;
        }
        if self.state.borrow().enabled() {
            self.state.borrow_mut().set_enabled(false);
            self.bump();
        }
        false
    }

    pub(crate) fn rederive(&self, app: &AppState) {
        if !self.active(app) {
            return;
        }
        let Some(db) = app.board.item_db() else {
            return;
        };
        if !self.state.borrow().enabled() {
            // Opt-in and item-table readiness can both happen between ticks.
            if let Some(live) = app.live.session.peek().live() {
                self.observe(app, live);
            }
            return;
        }
        let changed =
            self.with_inputs(app, &db, |inputs| self.state.borrow_mut().rederive(&inputs));
        if changed {
            self.bump();
        }
        self.request_window(app);
    }

    pub(crate) fn observe(&self, app: &AppState, live: &Value) {
        if !self.active(app) {
            return;
        }
        if live["inGame"] == false {
            self.state.borrow_mut().end();
            return;
        }
        let Some(db) = app.board.item_db() else {
            return;
        };
        let changed = self.with_inputs(app, &db, |inputs| {
            let mut tracker = self.state.borrow_mut();
            tracker.set_enabled(true);
            tracker.observe(live, &inputs)
        });
        if changed {
            self.bump();
        }
        self.request_window(app);
    }

    /// Starts the earlier-games read when the tracker asks for one: once per
    /// confirmed context, never per tick. The tracker only asks while the
    /// card is on, so a switched-off card issues no request at all.
    fn request_window(&self, app: &AppState) {
        let Some(request) = self.state.borrow_mut().window_request() else {
            return;
        };
        let handle = self.clone();
        let app = app.clone();
        let backend = app.backend();
        dioxus::core::spawn_forever(async move {
            // A failed or empty read leaves the line out; there is no retry.
            if let Ok(true) = handle.fetch_window(&app, &*backend, &request).await {
                handle.rederive(&app);
            }
        });
    }

    /// Reads the history, then one timeline per sampled game. Every answer
    /// is checked against the request's ticket: once the context changed or
    /// the game ended, the remaining requests are not issued and late
    /// answers are dropped. Resolves to whether any evidence was added.
    async fn fetch_window(
        &self,
        app: &AppState,
        backend: &impl Backend,
        request: &WindowRequest,
    ) -> Result<bool, String> {
        let current = || self.enabled(app) && self.state.borrow().window_current(request.ticket);
        if !current() {
            return Ok(false);
        }
        let args = serde_json::to_value(GetMatchHistoryArgs {
            limit: HISTORY_ROWS,
            offset: 0,
            queue_id: u32::try_from(request.key.queue_id).ok(),
        })
        .map_err(|error| error.to_string())?;
        let Value::Array(rows) = backend.invoke(CommandName::GetMatchHistory, args).await? else {
            return Err("match history is no list".into());
        };
        if !current() {
            return Ok(false);
        }
        let rows = HistoryRow::from_values(&rows[..rows.len().min(HISTORY_ROWS as usize)]);
        let picked = self.state.borrow_mut().window_history(request, &rows);
        let mut added = false;
        for candidate in picked {
            if !current() {
                return Ok(false);
            }
            let args = serde_json::to_value(GameIdArgs {
                game_id: candidate.game_id,
            })
            .map_err(|error| error.to_string())?;
            // One missing timeline only shrinks the sample.
            let Ok(answer) = backend.invoke(CommandName::GetMatchTimeline, args).await else {
                continue;
            };
            if !current() {
                return Ok(false);
            }
            let Ok(timeline) = serde_json::from_value::<Timeline>(answer) else {
                continue;
            };
            added |= self.state.borrow_mut().window_timeline(
                request.ticket,
                candidate.game_id,
                &timeline,
            );
        }
        Ok(added)
    }

    pub(crate) fn end(&self) {
        let summary = self.state.borrow().current_summary();
        self.state.borrow_mut().end();
        let mut ended = self.ended;
        ended.set(summary);
        self.bump();
    }

    pub(crate) fn summary(
        &self,
    ) -> Option<companion_core::live_board::performance::ProgressSummary> {
        self.ended.read().clone()
    }

    pub(crate) fn bind_account(&self, puuid: &str) {
        if self.state.borrow_mut().bind_account(puuid) {
            self.bump();
        }
    }

    fn view(&self) -> Option<companion_core::live_board::performance::ProgressView> {
        // Subscribes the caller to tracker changes; the state itself is no signal.
        self.revision.read();
        self.state.borrow().view()
    }
}

#[component]
pub(crate) fn PerformanceCardHost() -> Element {
    let app = use_context::<AppState>();
    use_effect({
        let app = app.clone();
        move || app.performance.rederive(&app)
    });
    use_drop({
        let app = app.clone();
        move || {
            if !app.performance.enabled(&app) {
                app.performance.state.borrow_mut().set_enabled(false);
            }
        }
    });
    let shown = super::draft::live_tab_visible(&app);
    super::use_live_paint(shown, || {
        let lang = app.lang();
        let view = app.performance.view();
        let hidden =
            view.is_none() || app.prefs().peek().get(PrefKeys::LIVE_PROGRESS_V1) != Some("1");
        rsx! {
            section { id: "live-performance-card", class: "card full-width", hidden,
                "aria-labelledby": "live-performance-title",
                h2 { id: "live-performance-title", {tr(lang, "live.progress.title").as_ref()} }
                if let Some(view) = view {
                    // Label above value: each fact once, numbers tabular.
                    dl { class: "live-performance-grid",
                        if let Some(gold) = view.own_gold {
                            div { class: "live-performance-stat",
                                dt { {tr(lang, "live.progress.gold").as_ref()} }
                                dd { {format!("{} g", locale_number(gold.floor(), lang))} }
                            }
                        }
                        for (label , value , window) in view.lines.iter().map(|line| cell(lang, line)) {
                            div {
                                class: if window.is_some() { "live-performance-stat live-performance-window" } else { "live-performance-stat" },
                                "data-window-games": window.as_ref().map(|(games, _)| games.to_string()),
                                dt { "{label}" }
                                dd { "{value}" }
                                if let Some((_, source)) = &window {
                                    dd { class: "live-performance-source", "{source}" }
                                }
                            }
                        }
                    }
                    details { id: "live-performance-details", class: "data-provenance live-performance-details",
                        summary { {tr(lang, "live.progress.source").as_ref()} }
                        p {
                            {tr(lang, "live.progress.observedSince").replace("{t}", &clock(view.observed_since_sec))}
                        }
                    }
                }
            }
        }
    })
}

/// `m:ss` of a game clock in seconds.
pub(crate) fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// A whole number with an explicit sign, so a lead never reads like a total.
pub(crate) fn signed(value: f64, lang: companion_core::i18n::Lang) -> String {
    let rounded = value.round();
    let text = locale_number(rounded.abs(), lang);
    if rounded > 0.0 {
        format!("+{text}")
    } else if rounded < 0.0 {
        format!("\u{2212}{text}")
    } else {
        text
    }
}

/// One rendered cell: label, value and, for the build window, its sample
/// size with the source line naming where the numbers come from.
type Cell = (String, String, Option<(usize, String)>);

fn cell(
    lang: companion_core::i18n::Lang,
    line: &companion_core::live_board::performance::ProgressLine,
) -> Cell {
    use companion_core::live_board::performance::ProgressLine;
    let (label, value) = stat_cell(lang, line);
    let source = match line {
        ProgressLine::BuildWindow(line) => Some((
            line.window.games,
            tr(lang, "live.progress.windowSource").replace("{n}", &line.window.games.to_string()),
        )),
        _ => None,
    };
    (label, value, source)
}

/// `m:ss–m:ss` of a window or an observed span.
fn span(from: f64, to: f64) -> String {
    format!("{}\u{2013}{}", clock(from), clock(to))
}

/// The value of the build-window line: before the purchase only the window
/// next to the game clock; after it the observed span, with a verdict only
/// when the whole span lies before, inside or after the window.
fn window_value(
    lang: companion_core::i18n::Lang,
    window: &BuildWindow,
    status: &WindowStatus,
) -> String {
    let t = |key: &str| tr(lang, key).into_owned();
    let range = span(window.q1_sec, window.q3_sec);
    match status {
        WindowStatus::Pending { now_sec } => t("live.progress.windowPending")
            .replace("{window}", &range)
            .replace("{now}", &clock(*now_sec)),
        WindowStatus::Observed {
            from_sec,
            to_sec,
            verdict,
        } => {
            let key = match verdict {
                Some(WindowVerdict::Earlier) => "live.progress.windowEarlier",
                Some(WindowVerdict::Within) => "live.progress.windowWithin",
                Some(WindowVerdict::Later) => "live.progress.windowLater",
                None => "live.progress.windowBought",
            };
            t(key)
                .replace("{window}", &range)
                .replace("{span}", &span(*from_sec, *to_sec))
        }
    }
}

/// The label and the value of one observed fact.
pub(crate) fn stat_cell(
    lang: companion_core::i18n::Lang,
    line: &companion_core::live_board::performance::ProgressLine,
) -> (String, String) {
    use companion_core::live_board::performance::{ProgressLine, SkillVerdict, SpikeStatus};
    let t = |key: &str| tr(lang, key).into_owned();
    match line {
        ProgressLine::Level { delta } => (t("live.progress.level"), signed(*delta as f64, lang)),
        ProgressLine::ItemValue { delta, opponent } => (
            t("live.progress.itemValue").replace("{champion}", opponent),
            format!("{} g", signed(*delta, lang)),
        ),
        ProgressLine::Kda(kda) => (
            t("live.progress.kda"),
            format!("{}/{}/{}", kda.kills, kda.deaths, kda.assists),
        ),
        ProgressLine::Wards(progress) => (
            t("live.progress.wards"),
            progress.score.map_or_else(
                || t("live.progress.unknown"),
                |score| locale_number(score.round(), lang),
            ),
        ),
        ProgressLine::Spike(status) => (
            t("live.progress.spike"),
            match status {
                SpikeStatus::Missing(amount) => t("live.progress.spikeMissing")
                    .replace("{g}", &locale_number(amount.ceil(), lang)),
                SpikeStatus::Reached { .. } => t("live.progress.reached"),
                SpikeStatus::Unknown => t("live.progress.unknown"),
            },
        ),
        ProgressLine::Skill(verdict) => (
            t("live.progress.skill"),
            match verdict {
                SkillVerdict::Open { next } => {
                    t("live.progress.skillNext").replace("{key}", &next.to_string())
                }
                SkillVerdict::Matches => t("live.progress.skillMatches"),
                SkillVerdict::Deviates => t("live.progress.skillDeviates"),
                SkillVerdict::Unknown => t("live.progress.unknown"),
            },
        ),
        ProgressLine::BuildWindow(line) => (
            t("live.progress.window").replace("{item}", &line.window.item_name),
            window_value(lang, &line.window, &line.status),
        ),
    }
}
