//! A scripted run of the live board in the step language of the golden file
//! (`tools/oracle/cases/live_board.mjs`): the events of the backend, the
//! answers to the commands by their index, the two catalog waits, the
//! Champions tab handing over its recommendation and its synergies, language
//! switches, tab switches, the document's visibility, clicks, keys, drags,
//! the page timers and storage writes. The golden test of this crate and the
//! component test of the app replay the recorded cases through it.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::assets_url::{parse_item_db, Assets, StaticMeta};
use crate::draft_board::{self, DraftSession, Effect as DraftEffect, Request};
use crate::i18n::Lang;
use crate::items::ItemDb;
use crate::prefs::{keys, Mutation, PrefStore};
use crate::shell::{normalize_mode, Mode};

use super::board::{live_event, Effect, Env, LiveBoard, Outcome};
use super::dashboard::{Focus, Rect};

/// The pinned clocks of the oracle.
pub const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;
pub const ORACLE_VERSION: &str = "16.18.1";

/// The fixed grid the oracle lays the cards out in for a drag: two columns
/// 500 px apart, visible cards stacked 100 px apart, 400 × 80 each.
pub fn card_rects(board: &LiveBoard) -> BTreeMap<String, Rect> {
    let mut rects = BTreeMap::new();
    for (side, column) in [&board.dashboard.left, &board.dashboard.right]
        .into_iter()
        .enumerate()
    {
        let visible = column.iter().filter(|id| !board.dashboard.is_hidden(id));
        for (index, id) in visible.enumerate() {
            rects.insert(
                id.clone(),
                Rect {
                    left: side as f64 * 500.0,
                    top: index as f64 * 100.0,
                    width: 400.0,
                    height: 80.0,
                },
            );
        }
    }
    rects
}

/// The catalog the oracle page holds: the recorded `catalog` case and the
/// preview item fixture (`crates/companion-core/tests/fixtures/items-preview-16.18.1.json`).
pub fn oracle_catalog(catalog: &Value, items_fixture: &Value) -> (Assets, ItemDb) {
    let meta = StaticMeta::from_value(catalog).expect("the recorded catalog parses");
    let slugs: BTreeMap<i64, String> = meta
        .champions
        .iter()
        .map(|(id, champ)| (*id, champ.slug.clone()))
        .collect();
    let db = ItemDb::from_data_dragon(
        &items_fixture["dataDragon"],
        Some(&items_fixture["evidence"]),
        ORACLE_VERSION,
        "en_US",
    )
    .expect("the fixture normalizes")
    .with_versions(
        Some(ORACLE_VERSION.to_owned()),
        Some(ORACLE_VERSION.to_owned()),
    )
    .with_meta_version(Some(ORACLE_VERSION.to_owned()))
    .with_champion_slugs(slugs);
    let rows: Map<String, Value> = db
        .items()
        .iter()
        .map(|(id, item)| {
            (
                id.to_string(),
                serde_json::to_value(item).expect("an item serializes"),
            )
        })
        .collect();
    let items = parse_item_db(&Value::Object(rows)).expect("the item rows parse");
    let mut assets = Assets::from_catalogs(Some(items), Some(meta));
    assets.item_version = Some(ORACLE_VERSION.to_owned());
    (assets, db)
}

/// What one step left.
#[derive(Debug, Clone)]
pub struct ScriptStep {
    pub label: String,
    pub lang: Lang,
    pub board: LiveBoard,
    pub session: DraftSession,
    pub invokes: Vec<(String, Value)>,
    pub writes: Vec<(String, Option<String>)>,
    pub logs: Vec<String>,
    /// The focused element in the oracle's naming.
    pub focus: String,
    pub tab: String,
    pub waits: (usize, usize),
}

/// The page around the board during a run.
struct Page<'a> {
    assets: &'a Assets,
    db: &'a ItemDb,
    session: DraftSession,
    board: LiveBoard,
    store: PrefStore,
    lang: Lang,
    mode: Mode,
    rec_pos: String,
    hidden: bool,
    tab: String,
    browse_rec: Option<Value>,
    browse_champion: Option<i64>,
    browse_syn: Option<Value>,
    calls: Vec<Request>,
    metas: Vec<u64>,
    items: Vec<(u64, String, Value)>,
    clock: f64,
    toast_due: Option<(f64, u64)>,
    focus: String,
    remembered: String,
}

#[derive(Default)]
struct Record {
    invokes: Vec<(String, Value)>,
    writes: Vec<(String, Option<String>)>,
    logs: Vec<String>,
}

impl Record {
    fn mutations(&mut self, mutations: Vec<Mutation>) {
        for mutation in mutations {
            self.writes
                .push((mutation.change.key, mutation.change.new_value));
        }
    }
}

impl<'a> Page<'a> {
    fn region(&self) -> String {
        self.store
            .get(keys::REC_REGION_V1)
            .unwrap_or("GLOBAL")
            .to_owned()
    }

    fn tier(&self) -> String {
        self.store
            .get(keys::REC_TIER_V1)
            .unwrap_or("emerald")
            .to_owned()
    }

    fn visible(&self) -> bool {
        !self.hidden && self.tab == "live"
    }

    /// Runs `apply` with the session and board environments of this moment.
    fn with_env<R>(
        &mut self,
        apply: impl FnOnce(
            &mut DraftSession,
            &mut LiveBoard,
            &mut PrefStore,
            &draft_board::Env,
            &Env,
        ) -> R,
    ) -> R {
        let (region, tier) = (self.region(), self.tier());
        let rec_pos = self.rec_pos.clone();
        let browse_rec = self.browse_rec.clone();
        let browse_syn = self.browse_syn.clone();
        let position = browse_rec
            .as_ref()
            .and_then(|rec| rec.get("position"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let draft_env = draft_board::Env {
            assets: self.assets,
            lang: self.lang,
            region: &region,
            tier: &tier,
            now_ms: ORACLE_NOW_MS,
            live_tab_visible: self.visible(),
            banner: draft_board::BannerEnv {
                mode: self.mode,
                rec_pos: &rec_pos,
                browse_synergies: browse_syn.as_ref(),
                browse_position: position.as_deref(),
                ..draft_board::BannerEnv::default()
            },
        };
        let env = Env {
            assets: self.assets,
            db: Some(self.db),
            lang: self.lang,
            mode: self.mode,
            rec_pos: &rec_pos,
            region: &region,
            tier: &tier,
            live_tab_visible: self.visible(),
            live_tab_active: self.tab == "live",
            browse_rec: browse_rec.as_ref(),
            browse_champion: self.browse_champion,
            browse_syn: browse_syn.as_ref(),
            builds_champion: None,
            perf_ms: self.clock,
            wall_s: ORACLE_NOW_MS / 1000.0,
        };
        apply(
            &mut self.session,
            &mut self.board,
            &mut self.store,
            &draft_env,
            &env,
        )
    }

    /// The board's effects: logs, focus moves, toasts and tab switches.
    fn take_board(&mut self, record: &mut Record, outcome: Outcome) {
        record.mutations(outcome.mutations);
        for effect in outcome.effects {
            match effect {
                Effect::Log(line) => record.logs.push(line),
                Effect::Toast => {
                    self.toast_due =
                        Some((self.clock + 5000.0, self.board.dashboard.toast.generation));
                }
                Effect::OpenTab(tab) => self.switch_tab(record, tab),
                Effect::Focus(Focus::Remember) => self.remembered = self.focus.clone(),
                Effect::Focus(Focus::CloseButton) => self.focus = "#close-drawer-btn".to_owned(),
                Effect::Focus(Focus::Restore) => {
                    self.focus = if self.remembered == "body" || self.remembered.is_empty() {
                        "#customize-btn".to_owned()
                    } else {
                        self.remembered.clone()
                    };
                    self.remembered = String::new();
                }
                Effect::Focus(Focus::Button) => self.focus = "#customize-btn".to_owned(),
            }
        }
    }

    /// The session's effects and the live board's part of them.
    fn take_draft(&mut self, record: &mut Record, outcome: draft_board::Outcome) {
        let signals = outcome.live.clone();
        let board = self.with_env(|session, board, store, _, env| {
            let mut out = Outcome::default();
            board.apply_signals(&signals, store, session, env, &mut out);
            out
        });
        self.take_board(record, board);
        for request in outcome.requests {
            match &request {
                Request::Meta { seq } => self.metas.push(*seq),
                Request::Items { seq, key, rec } => {
                    self.items.push((*seq, key.clone(), rec.clone()))
                }
                other => {
                    if let Some((command, args)) = other.invoke() {
                        record.invokes.push((command.to_owned(), args.clone()));
                    }
                }
            }
            if request.invoke().is_some() {
                self.calls.push(request);
            }
        }
        for effect in outcome.effects {
            match effect {
                DraftEffect::Log(line) => record.logs.push(line),
                DraftEffect::SwitchToLive => self.switch_tab(record, "live"),
                DraftEffect::Pick { id, name } => {
                    let mut pick = Map::new();
                    pick.insert("id".to_owned(), id);
                    if let Some(name) = name {
                        pick.insert("name".to_owned(), name);
                    }
                    let mutation = self
                        .store
                        .set_item(keys::CURRENT_CHAMP, &Value::Object(pick).to_string());
                    record.mutations(mutation.into_iter().collect());
                }
                DraftEffect::SkillOrder { champion_id, data } => {
                    let mut all = self
                        .store
                        .get_json::<Value>(keys::SKILL_ORDER_V1)
                        .and_then(|value| value.as_object().cloned())
                        .unwrap_or_default();
                    all.insert(champion_id.to_string(), data);
                    let all = crate::builds_model::js_ordered(all);
                    let mutation = self
                        .store
                        .set_item(keys::SKILL_ORDER_V1, &Value::Object(all).to_string());
                    record.mutations(mutation.into_iter().collect());
                }
                DraftEffect::MatchContext => {}
            }
        }
    }

    /// `switchTab(name)` of ui/tab-router.js.
    fn switch_tab(&mut self, record: &mut Record, tab: &str) {
        self.tab = tab.to_owned();
        if tab != "live" {
            let out = self.with_env(|_, board, store, _, _| board.live_tab_left(store));
            self.take_board(record, out);
            return;
        }
        let out = self.with_env(|session, board, store, draft_env, env| {
            let out = board.live_tab_shown(store, session, env);
            session.tick(draft_env);
            out
        });
        self.take_board(record, out);
    }

    fn sync_draft(&mut self) {
        let visible = self.session.view(self.lang).visible;
        self.board.sync_draft(visible);
    }
}

fn result_of(step: &Value) -> Result<Value, String> {
    match step.get("err") {
        Some(error) => Err(error
            .as_str()
            .map_or_else(|| error.to_string(), str::to_owned)),
        None => Ok(step.get("ok").cloned().unwrap_or(Value::Null)),
    }
}

fn wait_result(step: &Value) -> Result<(), String> {
    match step.get("err") {
        Some(error) => Err(format!("Error: {}", error.as_str().unwrap_or_default())),
        None => Ok(()),
    }
}

/// The id inside `[data-reorder="…"]` or `[data-id="…"]` of a selector.
fn quoted(selector: &str, attribute: &str) -> Option<String> {
    let start = selector.find(&format!("{attribute}=\""))? + attribute.len() + 2;
    let end = selector[start..].find('"')? + start;
    Some(selector[start..end].to_owned())
}

/// Replays `spec` (`{ steps, store?, lang?, recPos? }`).
pub fn run(spec: &Value, assets: &Assets, db: &ItemDb) -> Vec<ScriptStep> {
    let lang = spec
        .get("lang")
        .and_then(Value::as_str)
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En);
    let mut entries: BTreeMap<String, String> = spec["store"]
        .as_object()
        .map(|store| {
            store
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned()))
                .collect()
        })
        .unwrap_or_default();
    if lang != Lang::En {
        entries.insert(keys::UI_LANG_V1.to_owned(), lang.code().to_owned());
    }
    let mode = normalize_mode(entries.get(keys::MODE_V1).map(String::as_str));
    let mut page = Page {
        assets,
        db,
        session: DraftSession::new(),
        board: LiveBoard::new(),
        store: PrefStore::with_snapshot("main", entries),
        lang,
        mode,
        rec_pos: spec["recPos"].as_str().unwrap_or("AUTO").to_owned(),
        hidden: false,
        tab: "live".to_owned(),
        browse_rec: None,
        browse_champion: None,
        browse_syn: None,
        calls: Vec::new(),
        metas: Vec::new(),
        items: Vec::new(),
        clock: 0.0,
        toast_due: None,
        focus: "body".to_owned(),
        remembered: String::new(),
    };
    // The start of the page: the dashboard over the stored layout, the
    // banner's first refresh.
    let mut record = Record::default();
    let boot = page.with_env(|session, board, store, draft_env, env| {
        session.refresh_banner(draft_env);
        board.setup(store, env)
    });
    page.take_board(&mut record, boot);
    let mut out = vec![snapshot(&page, "boot".to_owned(), record)];
    for (index, step) in spec["steps"].as_array().into_iter().flatten().enumerate() {
        let op = step["op"].as_str().unwrap_or_default();
        let label = format!("{index}:{op}");
        let mut record = Record::default();
        let order_before = page.board.dashboard.order_epoch;
        let drawer_before = page.board.dashboard.drawer_epoch;
        match op {
            "phase" => {
                let phase = step["phase"].as_str().unwrap_or_default().to_owned();
                let outcome = page
                    .with_env(|session, _, _, draft_env, _| session.gameflow(&phase, draft_env));
                page.take_draft(&mut record, outcome);
            }
            "select" => {
                let payload = step["payload"].clone();
                let outcome = page.with_env(|session, _, _, draft_env, _| {
                    session.champ_select(&payload, draft_env)
                });
                page.take_draft(&mut record, outcome);
            }
            "live" => live_step(&mut page, &mut record, &step["payload"]),
            "event" => {
                let payload = step["payload"].clone();
                match step["name"].as_str().unwrap_or_default() {
                    "gameflow" => {
                        let phase = payload["phase"].as_str().unwrap_or_default().to_owned();
                        let outcome = page.with_env(|session, _, _, draft_env, _| {
                            session.gameflow(&phase, draft_env)
                        });
                        page.take_draft(&mut record, outcome);
                    }
                    "augment-selection" => {
                        let outcome = page.with_env(|session, board, store, _, env| {
                            board.selection_snapshot(store, session, env, &payload, 0.0)
                        });
                        page.take_board(&mut record, outcome);
                    }
                    "augment-picks" => {
                        let outcome = page.with_env(|session, board, store, _, env| {
                            board.augment_picks(store, session, env, &payload)
                        });
                        page.take_board(&mut record, outcome);
                    }
                    "live" => live_step(&mut page, &mut record, &payload),
                    other => panic!("unknown event {other}"),
                }
            }
            "answer" => {
                let call = step["call"].as_u64().unwrap_or(u64::MAX) as usize;
                let request = page.calls.get(call).cloned().expect("an issued command");
                let result = result_of(step);
                let outcome = page.with_env(|session, _, _, draft_env, _| match request {
                    Request::DraftIntel {
                        seq,
                        champion,
                        position,
                        ..
                    } => session.settle_intel(seq, &champion, &position, result, draft_env),
                    Request::Profile { seq, row, .. } => {
                        session.settle_profile(seq, row, result, draft_env)
                    }
                    Request::PickSuggestions { seq, .. } => {
                        session.settle_suggestions(seq, result, draft_env)
                    }
                    Request::Recommendations { seq, key, .. } => {
                        session.settle_recommendation(seq, &key, result)
                    }
                    Request::Synergies { seq, key, .. } => {
                        session.settle_synergies(seq, &key, result, draft_env)
                    }
                    Request::Meta { .. } | Request::Items { .. } => draft_board::Outcome::default(),
                });
                page.take_draft(&mut record, outcome);
            }
            "meta" => {
                let seq = page.metas[step["n"].as_u64().unwrap_or_default() as usize];
                let result = wait_result(step);
                let outcome = page.with_env(|session, _, _, draft_env, _| {
                    session.settle_meta(seq, result, draft_env)
                });
                page.take_draft(&mut record, outcome);
            }
            "items" => {
                let (seq, key, rec) =
                    page.items[step["n"].as_u64().unwrap_or_default() as usize].clone();
                let result = wait_result(step);
                let db = page.db;
                let outcome = page.with_env(|session, _, _, draft_env, _| {
                    session.settle_items(seq, &key, &rec, result, db, draft_env)
                });
                page.take_draft(&mut record, outcome);
            }
            "browse" => {
                let champion = step["championId"].as_i64();
                let (region, tier) = (page.region(), page.tier());
                let context = crate::rec_model::browse_context(
                    champion,
                    page.mode,
                    &page.rec_pos,
                    &region,
                    &tier,
                    Some(ORACLE_VERSION),
                );
                page.browse_rec = Some(crate::rec_model::compatible_recommendation(
                    &step["rec"],
                    &context,
                    page.db,
                ));
                page.browse_champion = champion;
                let outcome = page.with_env(|session, board, store, _, env| {
                    board.browse_rendered(store, session, env)
                });
                page.take_board(&mut record, outcome);
            }
            "syn" => {
                page.browse_syn = Some(step["syn"].clone()).filter(|syn| !syn.is_null());
                let outcome = page.with_env(|session, board, store, draft_env, env| {
                    session.refresh_banner_matchup(draft_env);
                    board.matchups_input_changed(store, session, env)
                });
                page.take_board(&mut record, outcome);
            }
            "lang" => {
                let code = step["lang"].as_str().unwrap_or("en").to_owned();
                let mutation = page.store.set_item(keys::UI_LANG_V1, &code);
                record.mutations(mutation.into_iter().collect());
                page.lang = Lang::from_code(&code).unwrap_or(Lang::En);
                let outcome = page.with_env(|session, board, store, draft_env, env| {
                    session.apply_lang(draft_env);
                    board.language_changed(store, session, env)
                });
                page.take_board(&mut record, outcome);
            }
            "visible" => {
                page.hidden = !step["on"].as_bool().unwrap_or(true);
                if page.visible() {
                    let outcome = page.with_env(|session, board, store, draft_env, env| {
                        let out = board.live_tab_shown(store, session, env);
                        session.tick(draft_env);
                        out
                    });
                    page.take_board(&mut record, outcome);
                }
            }
            "tab" => {
                let tab = step["tab"].as_str().unwrap_or("live").to_owned();
                page.switch_tab(&mut record, &tab);
            }
            "click" => click(
                &mut page,
                &mut record,
                step["selector"].as_str().unwrap_or_default(),
            ),
            "focus" => page.focus = focus_name(step["selector"].as_str().unwrap_or_default()),
            "key" => key(&mut page, &mut record, step),
            "drag" => {
                let card = step["card"].as_str().unwrap_or_default().to_owned();
                let from = (
                    step["from"][0].as_f64().unwrap_or_default(),
                    step["from"][1].as_f64().unwrap_or_default(),
                );
                page.board.drag_start(&card, from.0, from.1);
                for point in step["path"].as_array().into_iter().flatten() {
                    let rects = card_rects(&page.board);
                    page.board.drag_move(
                        point[0].as_f64().unwrap_or_default(),
                        point[1].as_f64().unwrap_or_default(),
                        &rects,
                    );
                }
                let outcome = page.with_env(|_, board, store, _, _| board.drag_end(store));
                page.take_board(&mut record, outcome);
            }
            "timers" => {
                let ms = step["ms"].as_f64().unwrap_or_default();
                page.clock += ms;
                if let Some((due, generation)) = page.toast_due {
                    if due <= page.clock {
                        page.board.toast_expired(generation);
                        page.toast_due = None;
                    }
                }
                if page
                    .board
                    .selection_due()
                    .is_some_and(|due| due <= page.clock)
                {
                    let outcome = page.with_env(|session, board, store, _, env| {
                        board.selection_expired(store, session, env)
                    });
                    page.take_board(&mut record, outcome);
                }
            }
            "store" => {
                let key = step["key"].as_str().unwrap_or_default().to_owned();
                let mutation = match step["value"].as_str() {
                    Some(value) => page.store.set_item(&key, value),
                    None => page.store.remove_item(&key),
                };
                record.mutations(mutation.into_iter().collect());
            }
            other => panic!("unknown script op {other}"),
        }
        page.sync_draft();
        // Re-appending the cards drops the focus out of them; rebuilding the
        // drawer drops it out of its entries.
        if page.board.dashboard.order_epoch != order_before && page.focus.starts_with("live-") {
            page.focus = "body".to_owned();
        }
        if page.board.dashboard.drawer_epoch != drawer_before && page.focus.starts_with("drawer ") {
            page.focus = "body".to_owned();
        }
        out.push(snapshot(&page, label, record));
    }
    out
}

fn live_step(page: &mut Page<'_>, record: &mut Record, payload: &Value) {
    let event = page.with_env(|session, board, store, draft_env, env| {
        live_event(session, board, store, payload, draft_env, env)
    });
    if event.switched {
        page.tab = "live".to_owned();
        page.with_env(|session, _, _, draft_env, _| session.tick(draft_env));
    }
    page.take_board(record, event.board);
    page.take_draft(record, event.draft);
}

/// The oracle's name of the element a selector focuses.
fn focus_name(selector: &str) -> String {
    if let Some(id) = quoted(selector, "data-id") {
        return format!("drawer {id}");
    }
    selector.to_owned()
}

fn click(page: &mut Page<'_>, record: &mut Record, selector: &str) {
    let card = quoted(selector, "data-reorder");
    let outcome = match selector {
        "#live-browse-champions" => {
            page.switch_tab(record, "recs");
            return;
        }
        "#live-open-builds" => {
            page.switch_tab(record, "builds");
            return;
        }
        "#customize-btn" => {
            page.with_env(|_, board, store, _, env| board.toggle_customize(store, env))
        }
        "#close-drawer-btn" => page.with_env(|_, board, store, _, _| board.close_drawer(store)),
        "#dashboard-toast button" => {
            page.with_env(|_, board, store, _, env| board.undo(store, env))
        }
        "#layout-reset" => page.with_env(|_, board, store, _, env| board.reset_layout(store, env)),
        "#next-skip" => {
            page.with_env(|session, board, store, _, env| board.next_skip(store, session, env))
        }
        _ if selector.starts_with("#live-source") => {
            let index = usize::from(selector.contains("nth-child(2)"));
            let id = page.board.panel.source.buttons[index].0.clone();
            page.with_env(|session, board, store, _, env| {
                board.choose_source(store, session, env, &id)
            })
        }
        _ if selector.starts_with("#live-rune-head") => {
            let index = selector
                .split("nth-child(")
                .nth(1)
                .and_then(|rest| rest.trim_end_matches(')').parse::<usize>().ok())
                .map_or(0, |n| n - 1);
            page.with_env(|_, board, _, _, env| {
                board.show_rune_page(env, index);
                Outcome::default()
            })
        }
        _ if selector.ends_with(".card-remove-btn") => {
            let card = card.expect("a card");
            page.with_env(|_, board, store, _, env| board.hide_card(store, env, &card))
        }
        _ if selector.ends_with(".card-move-up") || selector.ends_with(".card-move-down") => {
            let card = card.expect("a card");
            let dir = if selector.ends_with(".card-move-up") {
                -1
            } else {
                1
            };
            page.with_env(|_, board, store, _, _| board.move_card(store, &card, dir))
        }
        _ if selector.starts_with(".drawer-widget") => {
            let id = quoted(selector, "data-id").expect("a widget");
            page.with_env(|_, board, store, _, env| board.restore_card(store, env, &id))
        }
        other => panic!("unknown click target {other}"),
    };
    page.take_board(record, outcome);
}

fn key(page: &mut Page<'_>, record: &mut Record, step: &Value) {
    let selector = step["selector"].as_str().unwrap_or_default();
    let target = focus_name(selector);
    let inside = target == "#close-drawer-btn" || target.starts_with("drawer ");
    match step["key"].as_str().unwrap_or_default() {
        "Escape" => {
            if inside {
                let outcome = page.with_env(|_, board, store, _, _| board.escape(store, true));
                page.take_board(record, outcome);
            }
            // The document's handler sees the press after the drawer's own.
            let outcome = page.with_env(|_, board, store, _, _| board.escape(store, false));
            page.take_board(record, outcome);
        }
        "Tab" => {
            if !inside || !page.board.dashboard.drawer_open {
                return;
            }
            let mut focusable = vec!["#close-drawer-btn".to_owned()];
            focusable.extend(
                page.board
                    .dashboard
                    .widgets
                    .iter()
                    .map(|widget| format!("drawer {}", widget.id)),
            );
            let shift = step["shift"].as_bool().unwrap_or(false);
            let first = focusable.first().cloned().unwrap_or_default();
            let last = focusable.last().cloned().unwrap_or_default();
            if shift && page.focus == first {
                page.focus = last;
            } else if !shift && page.focus == last {
                page.focus = first;
            }
        }
        _ => {}
    }
}

fn snapshot(page: &Page<'_>, label: String, record: Record) -> ScriptStep {
    ScriptStep {
        label,
        lang: page.lang,
        board: page.board.clone(),
        session: page.session.clone(),
        invokes: record.invokes,
        writes: record.writes,
        logs: record.logs,
        focus: page.focus.clone(),
        tab: page.tab.clone(),
        waits: (page.metas.len(), page.items.len()),
    }
}
