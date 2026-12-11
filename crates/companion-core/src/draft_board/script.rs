//! A scripted run of the session in the step language of the golden file
//! (`tools/oracle/cases/draft_board.mjs`): events, answers to the commands by
//! their index, the two catalog waits, language switches, clock ticks,
//! storage writes and clicks. The golden test of this crate and the component
//! test of the app replay the recorded cases through it, so both check the
//! same session against the same recorded page.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::assets_url::{Assets, ChampionAsset, SpellAsset};
use crate::i18n::Lang;
use crate::items::ItemDb;
use crate::prefs::keys;

use super::banner::{BannerEnv, BannerView};
use super::session::{DraftSession, Effect, Env, Outcome, Request};
use super::view::BoardView;

/// The pinned `Date.now()` of the oracle.
pub const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;

/// The patch of the oracle's catalog.
pub const ORACLE_VERSION: &str = "16.18.1";

/// The catalog the oracle installs: the champions and spells of its
/// documents, the pinned patch.
pub fn oracle_assets() -> Assets {
    let champions = [
        ("Garen", 86, "Garen"),
        ("LeeSin", 64, "Lee Sin"),
        ("Ahri", 103, "Ahri"),
        ("Akali", 84, "Akali"),
        ("Jinx", 222, "Jinx"),
        ("Yasuo", 157, "Yasuo"),
        ("Zed", 238, "Zed"),
        ("Katarina", 55, "Katarina"),
        ("Thresh", 412, "Thresh"),
        ("Leona", 89, "Leona"),
        ("Caitlyn", 51, "Caitlyn"),
        ("Lulu", 117, "Lulu"),
        ("Nautilus", 111, "Nautilus"),
        ("Janna", 40, "Janna"),
        ("Sivir", 15, "Sivir"),
    ];
    let spells = [
        (4, "SummonerFlash.png", "Flash"),
        (14, "SummonerDot.png", "Ignite"),
        (7, "SummonerHeal.png", "Heal"),
        (12, "SummonerTeleport.png", "Teleport"),
        (11, "SummonerSmite.png", "Smite"),
    ];
    Assets {
        version: Some(ORACLE_VERSION.to_owned()),
        item_version: Some(ORACLE_VERSION.to_owned()),
        meta_version: Some(ORACLE_VERSION.to_owned()),
        champs: Some(
            champions
                .iter()
                .map(|(slug, id, name)| {
                    (
                        *id,
                        ChampionAsset {
                            slug: (*slug).to_owned(),
                            name: (*name).to_owned(),
                            title: String::new(),
                            abilities: BTreeMap::new(),
                        },
                    )
                })
                .collect(),
        ),
        spells: Some(
            spells
                .iter()
                .map(|(id, img, name)| {
                    (
                        *id,
                        SpellAsset {
                            img: (*img).to_owned(),
                            name: (*name).to_owned(),
                        },
                    )
                })
                .collect(),
        ),
        ..Assets::default()
    }
}

/// What one step left: the board, the topbar, and what the step did.
#[derive(Debug, Clone)]
pub struct ScriptStep {
    pub lang: Lang,
    pub board: BoardView,
    pub banner: BannerView,
    pub invokes: Vec<(String, Value)>,
    pub writes: Vec<(String, Option<String>)>,
    pub logs: Vec<String>,
    pub switched: Vec<String>,
    pub selected: Vec<(i64, String)>,
    /// The catalog waits issued so far (meta, items).
    pub waits: (usize, usize),
    /// The session after the step, and the Champs page inputs the banner
    /// read (`recPos`, `lastSyn`, `lastRec`).
    pub session: DraftSession,
    pub rec_pos: String,
    pub browse_synergies: Option<Value>,
    pub browse_recommendation: Option<Value>,
}

/// The page around the session during a run.
struct Page {
    session: DraftSession,
    lang: Lang,
    store: BTreeMap<String, String>,
    now_ms: f64,
    visible: bool,
    rec_pos: String,
    browse_syn: Option<Value>,
    browse_rec: Option<Value>,
    calls: Vec<Request>,
    metas: Vec<u64>,
    items: Vec<(u64, String, Value)>,
}

#[derive(Default)]
struct Record {
    invokes: Vec<(String, Value)>,
    writes: Vec<(String, Option<String>)>,
    logs: Vec<String>,
    switched: Vec<String>,
    selected: Vec<(i64, String)>,
}

impl Page {
    fn region(&self) -> String {
        self.store
            .get(keys::REC_REGION_V1)
            .cloned()
            .unwrap_or_else(|| "GLOBAL".to_owned())
    }

    fn tier(&self) -> String {
        self.store
            .get(keys::REC_TIER_V1)
            .cloned()
            .unwrap_or_else(|| "emerald".to_owned())
    }

    fn set_item(&mut self, record: &mut Record, key: &str, value: String) {
        self.store.insert(key.to_owned(), value.clone());
        record.writes.push((key.to_owned(), Some(value)));
    }

    fn take(&mut self, record: &mut Record, outcome: Outcome) {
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
                Effect::Log(line) => record.logs.push(line),
                Effect::SwitchToLive => record.switched.push("live".to_owned()),
                Effect::Pick { id, name } => {
                    let mut pick = Map::new();
                    pick.insert("id".to_owned(), id);
                    if let Some(name) = name {
                        pick.insert("name".to_owned(), name);
                    }
                    self.set_item(record, keys::CURRENT_CHAMP, Value::Object(pick).to_string());
                }
                Effect::SkillOrder { champion_id, data } => {
                    let mut all = self
                        .store
                        .get(keys::SKILL_ORDER_V1)
                        .and_then(|text| serde_json::from_str::<Value>(text).ok())
                        .and_then(|value| value.as_object().cloned())
                        .unwrap_or_default();
                    all.insert(champion_id.to_string(), data);
                    let all = crate::builds_model::js_ordered(all);
                    self.set_item(record, keys::SKILL_ORDER_V1, Value::Object(all).to_string());
                }
                Effect::MatchContext => {}
            }
        }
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

/// A thrown `Error` of the catalog loaders reads `Error: <message>` in a log.
fn wait_result(step: &Value) -> Result<(), String> {
    match step.get("err") {
        Some(error) => Err(format!("Error: {}", error.as_str().unwrap_or_default())),
        None => Ok(()),
    }
}

/// Replays `spec` (`{ steps, lang? }`) over the catalog `assets`.
pub fn run(spec: &Value, assets: &Assets) -> Vec<ScriptStep> {
    let lang = spec
        .get("lang")
        .and_then(Value::as_str)
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En);
    let mut page = Page {
        session: DraftSession::new(),
        lang,
        store: BTreeMap::new(),
        now_ms: ORACLE_NOW_MS,
        visible: true,
        rec_pos: "AUTO".to_owned(),
        browse_syn: None,
        browse_rec: None,
        calls: Vec::new(),
        metas: Vec::new(),
        items: Vec::new(),
    };
    if lang != Lang::En {
        page.store
            .insert(keys::UI_LANG_V1.to_owned(), lang.code().to_owned());
    }
    let db = ItemDb::default();
    // The boot refresh of the old page (`refreshBannerChampion()`).
    {
        let (region, tier) = (page.region(), page.tier());
        let env = Env {
            assets,
            lang: page.lang,
            region: &region,
            tier: &tier,
            now_ms: page.now_ms,
            live_tab_visible: page.visible,
            banner: BannerEnv::default(),
        };
        page.session.refresh_banner(&env);
    }
    let mut out = Vec::new();
    for step in spec["steps"].as_array().into_iter().flatten() {
        let mut record = Record::default();
        let region = page.region();
        let tier = page.tier();
        let rec_pos = page.rec_pos.clone();
        let browse_syn = page.browse_syn.clone();
        let position = browse_position(&page);
        let env = Env {
            assets,
            lang: page.lang,
            region: &region,
            tier: &tier,
            now_ms: page.now_ms,
            live_tab_visible: page.visible,
            banner: BannerEnv {
                rec_pos: &rec_pos,
                browse_synergies: browse_syn.as_ref(),
                browse_position: position.as_deref(),
                ..BannerEnv::default()
            },
        };
        let op = step["op"].as_str().unwrap_or_default();
        let outcome = match op {
            "phase" => page
                .session
                .gameflow(step["phase"].as_str().unwrap_or_default(), &env),
            "select" => page.session.champ_select(&step["payload"], &env),
            // The whole `live` listener, as the app runs it.
            "live" => page.session.live_match(&step["payload"], &env),
            "answer" => {
                let call = step["call"].as_u64().unwrap_or(u64::MAX) as usize;
                let request = page.calls.get(call).cloned().expect("an issued command");
                let result = result_of(step);
                match request {
                    Request::DraftIntel {
                        seq,
                        champion,
                        position,
                        ..
                    } => page
                        .session
                        .settle_intel(seq, &champion, &position, result, &env),
                    Request::Profile { seq, row, .. } => {
                        page.session.settle_profile(seq, row, result, &env)
                    }
                    Request::PickSuggestions { seq, .. } => {
                        page.session.settle_suggestions(seq, result, &env)
                    }
                    Request::Recommendations { seq, key, .. } => {
                        page.session.settle_recommendation(seq, &key, result)
                    }
                    Request::Synergies { seq, key, .. } => {
                        page.session.settle_synergies(seq, &key, result, &env)
                    }
                    Request::Meta { .. } | Request::Items { .. } => Outcome::default(),
                }
            }
            "meta" => {
                let seq = page.metas[step["n"].as_u64().unwrap_or_default() as usize];
                page.session.settle_meta(seq, wait_result(step), &env)
            }
            "items" => {
                let (seq, key, rec) =
                    page.items[step["n"].as_u64().unwrap_or_default() as usize].clone();
                page.session
                    .settle_items(seq, &key, &rec, wait_result(step), &db, &env)
            }
            "lang" => {
                let code = step["lang"].as_str().unwrap_or("en");
                page.lang = Lang::from_code(code).unwrap_or(Lang::En);
                page.set_item(&mut record, keys::UI_LANG_V1, code.to_owned());
                let env = Env {
                    lang: page.lang,
                    ..env
                };
                page.session.apply_lang(&env);
                Outcome::default()
            }
            "tick" => {
                page.now_ms = ORACLE_NOW_MS + step["ms"].as_f64().unwrap_or_default();
                let env = Env {
                    now_ms: page.now_ms,
                    ..env
                };
                page.session.tick(&env);
                Outcome::default()
            }
            "visible" => {
                page.visible = step["on"].as_bool().unwrap_or(true);
                Outcome::default()
            }
            "store" => {
                let key = step["key"].as_str().unwrap_or_default().to_owned();
                let value = step["value"].as_str().unwrap_or_default().to_owned();
                page.set_item(&mut record, &key, value);
                Outcome::default()
            }
            "pos" => {
                page.rec_pos = step["pos"].as_str().unwrap_or("AUTO").to_owned();
                Outcome::default()
            }
            "browse" => {
                // The Champs page rendered its synergies (`renderSynergies`),
                // which refreshes the banner's matchup.
                page.browse_syn = step.get("syn").cloned().filter(|v| !v.is_null());
                page.browse_rec = step.get("rec").cloned().filter(|v| !v.is_null());
                let position = browse_position(&page);
                let env = Env {
                    banner: BannerEnv {
                        browse_synergies: page.browse_syn.as_ref(),
                        browse_position: position.as_deref(),
                        ..env.banner
                    },
                    ..env
                };
                page.session.refresh_banner_matchup(&env);
                Outcome::default()
            }
            "click" => {
                let row = step["row"].as_u64().unwrap_or_default() as usize;
                let activates = match step.get("key").and_then(Value::as_str) {
                    None => true,
                    Some(key) => key == "Enter" || key == " ",
                };
                if activates {
                    if let Some(pick) = page.session.advisor_pick(row) {
                        record.selected.push(pick);
                        record.switched.push("recs".to_owned());
                    }
                }
                Outcome::default()
            }
            other => panic!("unknown script op {other}"),
        };
        page.take(&mut record, outcome);
        out.push(ScriptStep {
            lang: page.lang,
            board: page.session.view(page.lang),
            banner: page.session.banner().clone(),
            invokes: record.invokes,
            writes: record.writes,
            logs: record.logs,
            switched: record.switched,
            selected: record.selected,
            waits: (page.metas.len(), page.items.len()),
            session: page.session.clone(),
            rec_pos: page.rec_pos.clone(),
            browse_synergies: page.browse_syn.clone(),
            browse_recommendation: page.browse_rec.clone(),
        });
    }
    out
}

/// `lastRec?.position` of the Champs page.
fn browse_position(page: &Page) -> Option<String> {
    page.browse_rec
        .as_ref()
        .and_then(|rec| rec.get("position"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}
