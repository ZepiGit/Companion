//! The champion select as ui/main.js runs it: the `gameflow` and
//! `champ-select` listeners, the draft renderers, the pick advisor, the team
//! analysis, the lobby scout and the live recommendation chain that feeds the
//! lane win rates and the level plan.
//!
//! Every method is one JS function. A block keeps what its renderer last put
//! on the page (texts in the language of that moment), so a language switch
//! re-renders exactly the blocks `onI18nApply` re-renders. Every request goes
//! out with the counter of its chain (`pickSeq`, `scoutSeq`, `draftIntelSeq`,
//! `liveRecSeq`); an answer whose counter is no longer current, success or
//! failure, changes nothing.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::assets_url::{champ_id, Assets};
use crate::context::canonical_role;
use crate::draft::{
    aggregate_matchup_adv, derive_bot_duo, draft_team_known, draft_team_unknown,
    draft_trait_compare, game_prediction, generate_level_plan, lane_opponents,
    matchup_verdict_class, matchup_win_rates, normalize_draft_intel, trinket_advice, ward_tips,
    DraftIntel, LaneOpponent, MatchupAdv, WinRate,
};
use crate::format::{js_number_string, pct};
use crate::i18n::{has_key, t, Lang};
use crate::items::ItemDb;
use crate::js_value::js_round;

use super::banner::{banner_matchup, resolve_champion, second_line, BannerEnv, BannerView};
use super::context::{recommendation_matches, MatchContext};
use super::view::*;

/// What a session call needs from the page around it.
#[derive(Debug, Clone, Copy)]
pub struct Env<'a> {
    pub assets: &'a Assets,
    pub lang: Lang,
    /// `recRegion()` and `recTier()`.
    pub region: &'a str,
    pub tier: &'a str,
    /// `Date.now()`.
    pub now_ms: f64,
    /// `liveTabVisible()`: the timer only ticks while the document is
    /// visible and the live tab shows.
    pub live_tab_visible: bool,
    /// What the banner reads besides the session.
    pub banner: BannerEnv<'a>,
}

impl Env<'_> {
    fn tr(&self, key: &str) -> String {
        t(key, self.lang).into_owned()
    }
}

/// A command the session asks for, with the counter of its chain.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// `get_draft_intel` for the own pick.
    DraftIntel {
        seq: u64,
        champion: Value,
        position: String,
        args: Value,
    },
    /// `get_profile_for` of one scout row.
    Profile { seq: u64, row: usize, args: Value },
    /// `get_pick_suggestions`.
    PickSuggestions { seq: u64, args: Value },
    /// `LolData.loadMeta()` before the live recommendation.
    Meta { seq: u64 },
    /// `fetch_recommendations` for the running match.
    Recommendations { seq: u64, key: String, args: Value },
    /// `LolData.load()` before the recommendation is kept.
    Items { seq: u64, key: String, rec: Value },
    /// `fetch_synergies` for the lane win rates.
    Synergies { seq: u64, key: String, args: Value },
}

impl Request {
    /// The command and its arguments; `None` for the two catalog waits.
    // Replay/test support kept out of the shipped build: the app maps a
    // request to its typed command itself.
    #[cfg(any(test, feature = "test-support"))]
    pub fn invoke(&self) -> Option<(&'static str, &Value)> {
        match self {
            Self::DraftIntel { args, .. } => Some(("get_draft_intel", args)),
            Self::Profile { args, .. } => Some(("get_profile_for", args)),
            Self::PickSuggestions { args, .. } => Some(("get_pick_suggestions", args)),
            Self::Recommendations { args, .. } => Some(("fetch_recommendations", args)),
            Self::Synergies { args, .. } => Some(("fetch_synergies", args)),
            Self::Meta { .. } | Self::Items { .. } => None,
        }
    }
}

/// A side effect outside the board, in the order the page makes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// `log(...)`.
    Log(String),
    /// `switchTab("live")`.
    SwitchToLive,
    /// `updateBanner(id, name)` and `LolData.setCurrentChamp({ id, name })`:
    /// the pick and the stored `currentChamp` object.
    Pick { id: Value, name: Option<Value> },
    /// `LolData.setSkillOrder(championId, data)`.
    SkillOrder { champion_id: i64, data: Value },
    /// The running match changed or ended (`activeMatchContext`).
    MatchContext,
}

/// What the live board of the same page does inside a session call: the
/// renderers of the live recommendation the old page calls from the same
/// functions, in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveSignal {
    /// `clearLiveRecommendations()`: the recommendation cards lose their data.
    Clear,
    /// `#live-rec-meta` says the live recommendation is unavailable.
    Unavailable,
    /// `renderLivePanel(rec, champ)` with the kept live recommendation.
    Panel,
    /// `renderLiveMatchups()` after the live synergies arrived.
    Matchups,
    /// `lastAugmentPicks = null; lastObservedGameId = null` — on entering the
    /// champ select the Mayhem card also loses its runtime data (`hide`).
    AugmentReset { hide: bool },
}

/// What one call asks the page to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub requests: Vec<Request>,
    pub effects: Vec<Effect>,
    pub live: Vec<LiveSignal>,
}

impl Outcome {
    fn log(&mut self, line: impl Into<String>) {
        self.effects.push(Effect::Log(line.into()));
    }
}

/// The phase clock (`draftTimerDeadline` and the shown text).
#[derive(Debug, Clone, PartialEq)]
struct Timer {
    phase: String,
    deadline_ms: f64,
    clock: String,
    low: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum ScoutStat {
    Loading(String),
    Text {
        text: String,
        muted: bool,
        mastery: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct ScoutRow {
    /// The teammate and the answer as they came, with the language of the
    /// moment each was drawn in: a catalog that arrives later draws the row
    /// again from them.
    ally: Value,
    loading_lang: Lang,
    answer: Option<(Result<Value, String>, Lang)>,
    icon: ImgView,
    name: String,
    stat: ScoutStat,
}

/// The live recommendation chain (`liveRecKey`, `liveRecSeq`, `lastLiveRec`,
/// `lastLiveSyn` and the two plan caches).
#[derive(Debug, Clone, PartialEq, Default)]
struct LiveRec {
    key: String,
    seq: u64,
    rec: Option<Value>,
    syn: Option<Value>,
    // Scope the counters once per answer, not on every live snapshot.
    banner_rates: BTreeMap<i64, Option<f64>>,
    plan_skill: Option<(u64, Vec<String>)>,
    plan_adv: Option<(u64, MatchupAdv)>,
}

/// The champion select of the old page.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftSession {
    phase: String,
    /// `lastLive?.inGame`, and the last live snapshot for the banner.
    live: Option<Value>,
    was_in_game: bool,
    draft_seq: f64,
    analysis_key: Option<String>,
    /// `lastDraftSnapshot`.
    snapshot: Option<Value>,
    context: Option<MatchContext>,
    rec: LiveRec,
    enemies: Vec<Value>,
    enemy_positions: Value,
    draft_position: String,
    /// `bannerChamp`: the last champion the champ select or a selection named.
    banner_pick: Option<(Value, Value)>,
    /// The topbar as its last refresh drew it, the champion of its portrait,
    /// and the counts of `refreshBannerChampion` and of the chip rebuilds of
    /// `renderBanner`.
    banner: BannerView,
    banner_icon: Option<i64>,
    banner_refreshes: u64,
    matchup_renders: u64,
    /// The asset version that arrived for a match whose context was built
    /// before the catalog knew one; the context keeps no version for it.
    first_version: Option<String>,
    // The board blocks as their renderers left them.
    waiting: Option<String>,
    pick: Option<PickCardView>,
    their_team: Option<Vec<TeamCell>>,
    my_team: Option<Vec<TeamCell>>,
    bans: Option<BansView>,
    spells: Option<SpellsView>,
    timer: Option<Timer>,
    tag: String,
    lane: Option<LaneView>,
    enemies_strip: Option<Vec<EnemyChip>>,
    advisor: Option<AdvisorView>,
    /// The answer the rows were drawn from, and its language.
    advisor_answer: Option<(Value, Lang)>,
    pick_seq: u64,
    unknown: Option<String>,
    comp: Option<CompView>,
    trinket: Option<TrinketView>,
    plan: Option<Vec<PlanCell>>,
    intel: Option<DraftIntel>,
    intel_seq: u64,
    scout: Option<Vec<ScoutRow>>,
    scout_seq: u64,
    epochs: Epochs,
}

impl Default for DraftSession {
    fn default() -> Self {
        Self::new()
    }
}

const POSITION_KEYS: [(&str, &str); 5] = [
    ("TOP", "pos.top"),
    ("JUNGLE", "pos.jungle"),
    ("MID", "pos.mid"),
    ("ADC", "pos.adc"),
    ("SUPPORT", "pos.sup"),
];

/// `{ TOP: "pos.top", … }[role]`.
fn position_key(role: &str) -> Option<&'static str> {
    POSITION_KEYS
        .iter()
        .find(|(name, _)| *name == role)
        .map(|(_, key)| *key)
}

/// JS truthiness.
use crate::js_value::truthy_opt as truthy;

/// JS `Number(value)` (`undefined` is NaN, `null` is 0).
// Unlike js_value::number_simple_opt, [] is 0 and [x] recurses instead of NaN.
fn js_num(value: Option<&Value>) -> f64 {
    match value {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else {
                text.parse().unwrap_or(f64::NAN)
            }
        }
        Some(Value::Array(items)) if items.is_empty() => 0.0,
        Some(Value::Array(items)) if items.len() == 1 => js_num(items.first()),
        Some(_) => f64::NAN,
    }
}

/// JS `String(value)` in a template literal (`undefined` and `null` spelled out).
use crate::js_value::js_string_opt as template;

/// `Array.prototype.join` of one member: `null` and `undefined` are empty.
fn joined(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        other => template(other),
    }
}

/// `value || ""` as text.
fn or_empty(value: Option<&Value>) -> String {
    if truthy(value) {
        template(value)
    } else {
        String::new()
    }
}

/// `Array.isArray(value) ? value : []`.
fn array(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `mapAssignedPos(p)`: a lane only inside the five roles.
fn map_assigned_pos(value: Option<&Value>) -> Option<&'static str> {
    if !truthy(value) {
        return None;
    }
    canonical_role(&template(value))
}

/// The name of a champion id in JS number form (`#${id}`).
fn hash_name(id: f64) -> String {
    format!("#{}", js_number_string(id))
}

/// `champById(id)?.name` for any numeric id.
fn champ_name(assets: &Assets, id: f64) -> Option<String> {
    if id.fract() != 0.0 || !id.is_finite() {
        return None;
    }
    assets
        .champ_by_id(id as i64)
        .map(|champ| champ.name.clone())
        .filter(|name| !name.is_empty())
}

/// The display name of a champion: the catalog name, else a truthy payload
/// name, else `#id`.
fn champ_display_name(catalog: Option<String>, fallback: Option<&Value>, id: f64) -> String {
    catalog
        .or_else(|| Some(or_empty(fallback)).filter(|name| !name.is_empty()))
        .unwrap_or_else(|| hash_name(id))
}

/// The ids of a champion list as JSON values (`Number(entry.championId)`),
/// dropping zero and NaN.
fn champion_id_values(list: &[Value]) -> Vec<Value> {
    list.iter()
        .map(|entry| js_num(entry.get("championId")))
        .filter(|id| *id != 0.0 && !id.is_nan())
        .map(|id| json!(id as i64))
        .collect()
}

fn champ_icon(assets: &Assets, id: f64) -> Option<String> {
    if id.fract() != 0.0 || !id.is_finite() {
        return None;
    }
    assets.champ_icon_url(id as i64)
}

fn img(src: Option<String>, class: Option<&str>, title: &str) -> ImgView {
    ImgView {
        src,
        class: class.filter(|class| !class.is_empty()).map(str::to_owned),
        title: title.to_owned(),
    }
}

/// `draftChampionOf(p)`: the pick, else the pick intent, else the hover.
fn champion_of(cell: &Value) -> (f64, bool) {
    for (index, key) in ["championId", "championPickIntent", "championIdHovered"]
        .iter()
        .enumerate()
    {
        let id = js_num(cell.get(*key));
        if id > 0.0 {
            return (id, index != 0);
        }
    }
    (0.0, false)
}

/// `draftPickState(p, actions)`.
fn pick_state(cell: &Value, actions: &[Value]) -> (f64, &'static str) {
    let (id, intent) = champion_of(cell);
    if id == 0.0 {
        return (0.0, "");
    }
    let cell_id = js_num(cell.get("cellId"));
    let action = actions.iter().find(|action| {
        action.get("type").and_then(Value::as_str) == Some("pick")
            && js_num(action.get("actorCellId")) == cell_id
    });
    if !intent || action.is_some_and(|action| truthy(action.get("completed"))) {
        return (id, "locked");
    }
    let locking = action.is_some_and(|action| truthy(action.get("isInProgress")));
    (id, if locking { "locking" } else { "hovering" })
}

/// `draftSquare(id, { state, key, unknown })`.
fn square(assets: &Assets, lang: Lang, id: f64, state: &str, key: bool, unknown: bool) -> Square {
    if id > 0.0 {
        let name = champ_display_name(champ_name(assets, id), None, id);
        let mut class = "draft-champ-square".to_owned();
        if !state.is_empty() && state != "locked" {
            class.push_str(" hovered");
        }
        if key {
            class.push_str(" key");
        }
        Square {
            class,
            title: Some(name.clone()),
            aria_label: None,
            text: None,
            img: Some(img(champ_icon(assets, id), None, &name)),
            state: (!state.is_empty()).then(|| {
                Tagged::new(
                    format!("draft-square-state {state}"),
                    t(&format!("draft.state.{state}"), lang),
                )
            }),
        }
    } else {
        Square {
            class: format!(
                "draft-champ-square {}",
                if unknown { "unknown" } else { "empty" }
            ),
            title: None,
            aria_label: Some(
                t(
                    if unknown {
                        "draft.slot.unknown"
                    } else {
                        "draft.slot.empty"
                    },
                    lang,
                )
                .into_owned(),
            ),
            text: Some(if unknown { "?" } else { "–" }.to_owned()),
            img: None,
            state: None,
        }
    }
}

/// `draftTeamCell(p, actions, mine)`.
fn team_cell(assets: &Assets, lang: Lang, cell: &Value, actions: &[Value], mine: bool) -> TeamCell {
    let local = truthy(cell.get("isLocal"));
    let (id, state) = pick_state(cell, actions);
    let known = id != 0.0;
    let position = if truthy(cell.get("assignedPosition")) {
        cell.get("assignedPosition")
    } else {
        cell.get("selectedPosition")
    };
    let role = map_assigned_pos(position)
        .and_then(position_key)
        .map(|key| t(key, lang).into_owned());
    let name = if known {
        champ_display_name(champ_name(assets, id), None, id)
    } else {
        t(
            if mine {
                "draft.slot.empty"
            } else {
                "draft.slot.unknown"
            },
            lang,
        )
        .into_owned()
    };
    let summoner = if local {
        t("draft.you", lang).into_owned()
    } else if truthy(cell.get("gameName")) {
        template(cell.get("gameName"))
    } else {
        or_empty(cell.get("name"))
    };
    TeamCell {
        class: if local {
            "draft-team-cell is-local".to_owned()
        } else {
            "draft-team-cell".to_owned()
        },
        square: square(assets, lang, id, state, local && id > 0.0, !known && !mine),
        name_class: if known {
            "draft-team-cell-name".to_owned()
        } else {
            "draft-team-cell-name unknown".to_owned()
        },
        role,
        name: Tagged::new(
            if known {
                "draft-team-champ-name"
            } else {
                "draft-team-champ-name unknown"
            },
            name,
        ),
        summoner: (!summoner.is_empty()).then_some(summoner),
    }
}

/// `x.length` truthiness of a ban list (`(list || []).length`).
fn has_length(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::String(text)) => !text.is_empty(),
        _ => false,
    }
}

/// The tone class of a win rate (`good` from an even rate).
fn wr_tone(win_rate: f64) -> &'static str {
    if win_rate >= 0.5 {
        "good"
    } else {
        "bad"
    }
}

/// `draftWrCell(entry)`.
fn wr_cell(entry: Option<&crate::draft::WinRate>, lang: Lang) -> WrCell {
    match entry.filter(|entry| entry.win_rate.is_finite()) {
        Some(entry) => WrCell {
            class: format!("draft-wr {}", wr_tone(entry.win_rate)),
            pct: pct(entry.win_rate),
            games: (entry.games != 0.0 && !entry.games.is_nan()).then(|| {
                format!(
                    "{} {}",
                    crate::rec_model::locale_number(entry.games, lang),
                    t("stat.games", lang)
                )
            }),
        },
        None => WrCell {
            class: "draft-wr na".to_owned(),
            pct: "–".to_owned(),
            games: None,
        },
    }
}

/// `draftVerdictCell(m)`.
fn verdict_cell(matchup: Option<&Value>, lang: Lang) -> Option<VerdictCell> {
    let matchup = matchup?;
    let verdict = matchup
        .get("verdict")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let key = format!("draft.verdict.{verdict}");
    let text = if has_key(&key) {
        t(&key, lang).into_owned()
    } else {
        verdict.to_owned()
    };
    let mut phases = Vec::new();
    for (label, member) in [("draft.early", "early"), ("draft.late", "late")] {
        let value = matchup.get(member).and_then(Value::as_f64);
        if let Some(value) = value.filter(|value| *value == 1.0 || *value == -1.0) {
            let up = value > 0.0;
            phases.push(Tagged::new(
                if up {
                    "draft-phase up"
                } else {
                    "draft-phase down"
                },
                format!("{} {}", t(label, lang), if up { "▲" } else { "▼" }),
            ));
        }
    }
    Some(VerdictCell {
        chip: Tagged::new(
            format!("verdict-chip {}", matchup_verdict_class(Some(verdict))),
            text,
        ),
        chip_title: t("draft.heuristic", lang).into_owned(),
        phases,
    })
}

/// `draftChampSide(id, name, role)`.
fn lane_side(assets: &Assets, lang: Lang, id: f64, name: &str, role: &str) -> LaneSide {
    LaneSide {
        opponent: false,
        icon: img(champ_icon(assets, id), Some("draft-lane-icon"), name),
        name: name.to_owned(),
        role: position_key(role).map(|key| t(key, lang).into_owned()),
        wr: None,
        verdict: None,
    }
}

/// The advantage class of the forecast and the plan.
fn adv_class(advantage: i8) -> &'static str {
    match advantage.cmp(&0) {
        std::cmp::Ordering::Greater => "verdict-favored",
        std::cmp::Ordering::Less => "verdict-unfavored",
        std::cmp::Ordering::Equal => "verdict-even",
    }
}

impl DraftSession {
    pub fn new() -> Self {
        Self {
            phase: String::new(),
            live: None,
            was_in_game: false,
            draft_seq: -1.0,
            analysis_key: None,
            snapshot: None,
            context: None,
            rec: LiveRec::default(),
            enemies: Vec::new(),
            enemy_positions: Value::Array(Vec::new()),
            draft_position: String::new(),
            banner_pick: None,
            banner: BannerView::initial(),
            banner_icon: None,
            banner_refreshes: 0,
            matchup_renders: 0,
            first_version: None,
            waiting: None,
            pick: None,
            their_team: None,
            my_team: None,
            bans: None,
            spells: None,
            timer: None,
            tag: String::new(),
            lane: None,
            enemies_strip: None,
            advisor: None,
            advisor_answer: None,
            pick_seq: 0,
            unknown: None,
            comp: None,
            trinket: None,
            plan: None,
            intel: None,
            intel_seq: 0,
            scout: None,
            scout_seq: 0,
            epochs: Epochs::default(),
        }
    }

    // ---- what the rest of the page reads -------------------------------------------------

    /// `activeMatchContext`.
    pub fn context(&self) -> Option<&MatchContext> {
        self.context.as_ref()
    }

    /// The raw gameflow phase (`lastPhase`).
    pub fn phase(&self) -> &str {
        &self.phase
    }

    /// The last live snapshot (`lastLive`).
    pub fn live(&self) -> Option<&Value> {
        self.live.as_ref()
    }

    /// `lastLive?.inGame`.
    pub fn in_game(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| truthy(live.get("inGame")))
    }

    /// `lastEnemies`.
    pub fn enemies(&self) -> &[Value] {
        &self.enemies
    }

    /// `lastEnemyPositions`.
    pub fn enemy_positions(&self) -> &Value {
        &self.enemy_positions
    }

    /// `lastDraftSnapshot?.name`.
    pub fn draft_name(&self) -> Option<&str> {
        self.snapshot.as_ref()?.get("name")?.as_str()
    }

    /// `bannerChamp` as the champ select set it: the id and the name.
    pub fn banner_pick(&self) -> Option<(&Value, &Value)> {
        self.banner_pick.as_ref().map(|(id, name)| (id, name))
    }

    /// The topbar nodes as the last refresh drew them.
    pub fn banner(&self) -> &BannerView {
        &self.banner
    }

    /// The champion of the banner portrait at the last refresh.
    pub fn banner_icon(&self) -> Option<i64> {
        self.banner_icon
    }

    /// How often the banner was refreshed (`refreshBannerChampion`) and how
    /// often its chips were built anew (`renderBanner`).
    pub fn banner_epochs(&self) -> (u64, u64) {
        (self.banner_refreshes, self.matchup_renders)
    }

    /// The running match with the asset version it really has: the version
    /// that arrived after the context was built counts for what the match
    /// stores and for its item rules, not for its identity.
    pub fn effective_context(&self) -> Option<MatchContext> {
        let context = self.context.clone()?;
        Some(match (&context.asset_version, &self.first_version) {
            (None, Some(version)) => MatchContext {
                asset_version: Some(version.clone()),
                ..context
            },
            _ => context,
        })
    }

    /// `refreshBannerChampion()`: `#champ`, the second line, the portrait,
    /// then the matchup.
    pub fn refresh_banner(&mut self, env: &Env) {
        let resolved = resolve_champion(self, env.assets, &env.banner);
        let own_id = resolved.as_ref().map(|(id, _)| *id);
        self.banner.champ = crate::shell::banner_text(resolved.as_ref(), env.lang);
        self.banner.phase = second_line(self, env.banner.mode, env.lang);
        self.banner_icon = own_id;
        self.banner_refreshes += 1;
        self.refresh_banner_matchup_for(env, own_id);
    }

    /// `refreshBannerMatchup()`: the lane line and the chips, built anew.
    pub fn refresh_banner_matchup(&mut self, env: &Env) {
        let own_id = resolve_champion(self, env.assets, &env.banner).map(|(id, _)| id);
        self.refresh_banner_matchup_for(env, own_id);
    }

    fn refresh_banner_matchup_for(&mut self, env: &Env, own_id: Option<i64>) {
        let (vs, matchup) = banner_matchup(self, env, own_id);
        self.banner.vs = vs;
        self.banner.matchup = matchup;
        self.matchup_renders += 1;
    }

    /// `updateBanner(championId, name)` of a selection outside the champ
    /// select: the banner pick, then the refresh.
    pub fn select_banner(&mut self, id: i64, name: &str, env: &Env) {
        if id != 0 {
            self.banner_pick = Some((Value::from(id), Value::from(name)));
        }
        self.refresh_banner(env);
    }

    /// `lastLiveRec`: the running match's recommendation after the item check.
    pub fn live_recommendation(&self) -> Option<&Value> {
        self.rec.rec.as_ref()
    }

    /// `lastLiveSyn`.
    pub fn live_synergies(&self) -> Option<&Value> {
        self.rec.syn.as_ref()
    }

    pub(super) fn live_banner_rates(&self) -> Option<&BTreeMap<i64, Option<f64>>> {
        (self.in_game() && self.context.as_ref()?.mode() == "RIFT")
            .then_some(&self.rec.banner_rates)
    }

    /// `activeRole`: the lane of the match in Rift, the recommendation's lane
    /// for a blind pick.
    fn active_role(&self) -> Option<String> {
        let context = self.context.as_ref().filter(|c| c.mode() == "RIFT")?;
        match context.role() {
            Some(role) => Some(role.to_owned()),
            None => self.live_rec_position(),
        }
    }

    /// The live recommendation's lane (`lastLiveRec?.position`) for the
    /// banner's second line.
    pub fn live_rec_position(&self) -> Option<String> {
        self.rec
            .rec
            .as_ref()
            .and_then(|rec| rec.get("position"))
            .filter(|position| truthy(Some(position)))
            .map(|position| template(Some(position)))
    }

    /// A hidden view can outlive several drafts. Do not send a request whose
    /// answer the session would already discard.
    pub fn request_current(&self, request: &Request) -> bool {
        let drafting = || self.phase == "ChampSelect" && !self.in_game();
        match request {
            Request::DraftIntel { seq, .. } => *seq == self.intel_seq && drafting(),
            Request::Profile { seq, .. } => *seq == self.scout_seq && drafting(),
            Request::PickSuggestions { seq, .. } => *seq == self.pick_seq && drafting(),
            Request::Meta { seq } => *seq == self.rec.seq && self.context.is_some(),
            Request::Recommendations { seq, key, .. }
            | Request::Items { seq, key, .. }
            | Request::Synergies { seq, key, .. } => *seq == self.rec.seq && *key == self.rec.key,
        }
    }

    /// `liveRecSeq`: the counter of the chain the item wait belongs to.
    pub fn recommendation_seq(&self) -> u64 {
        self.rec.seq
    }

    /// `dataContextKey(activeMatchContext)`.
    fn current_key(&self) -> Option<String> {
        self.context.as_ref().map(MatchContext::key)
    }

    // ---- events -------------------------------------------------------------------------

    /// The `gameflow` listener.
    pub fn gameflow(&mut self, phase: &str, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        let entered_select = phase == "ChampSelect" && self.phase != "ChampSelect";
        self.phase = phase.to_owned();
        if entered_select {
            out.live.push(LiveSignal::AugmentReset { hide: true });
        }
        out.log(format!("gameflow: {phase}"));
        // The banner is drawn before the match ends: a lane line stays until
        // the next refresh, like on the old page.
        self.refresh_banner(env);
        if phase != "ChampSelect" {
            self.clear_board();
        }
        if !matches!(
            phase,
            "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
        ) {
            self.end_match(&mut out);
        }
        out
    }

    /// `activeMatchContext = null; liveRecKey = ""; liveRecSeq++;
    /// clearLiveRecommendations()`.
    fn end_match(&mut self, out: &mut Outcome) {
        if self.context.take().is_some() {
            out.effects.push(Effect::MatchContext);
        }
        self.first_version = None;
        self.rec.key.clear();
        self.rec.seq += 1;
        self.clear_live_recommendations(out);
    }

    /// The board-facing part of the `live` listener: the snapshot the banner
    /// and the phase gate read, and the banner refresh of every snapshot.
    pub fn live_snapshot(&mut self, payload: &Value, env: &Env) {
        self.live = Some(payload.clone());
        self.refresh_banner(env);
    }

    /// `lastLive = p` alone: for a running game the match context refreshes
    /// the banner right after, so the refresh of the snapshot would be drawn
    /// over unseen.
    pub fn keep_live(&mut self, payload: &Value) {
        self.live = Some(payload.clone());
    }

    /// The match lifecycle of the `live` listener: the banner is refreshed
    /// first, a game that starts opens the live tab, a running game takes the
    /// match context from the snapshot (`updateMatchContext(p)`), the end of
    /// the game drops it. The live board's part of the listener runs in
    /// between (`live_board::live_event`); this is the order without it.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn live_match(&mut self, payload: &Value, env: &Env) -> Outcome {
        self.live_snapshot(payload, env);
        if truthy(payload.get("inGame")) {
            let mut out = self.live_start();
            let context = self.live_context(payload, env);
            out.requests.extend(context.requests);
            out.effects.extend(context.effects);
            out.live.extend(context.live);
            out
        } else {
            self.live_end()
        }
    }

    /// A running game's snapshot: when the game just started, the log line
    /// and the switch to the live tab.
    pub fn live_start(&mut self) -> Outcome {
        let mut out = Outcome::default();
        if !self.was_in_game {
            out.log("Spiel erkannt".to_owned());
            out.effects.push(Effect::SwitchToLive);
        }
        self.was_in_game = true;
        out
    }

    /// Whether the last snapshot belonged to a running game (`wasInGame`).
    pub fn was_in_game(&self) -> bool {
        self.was_in_game
    }

    /// A running game's snapshot: `updateMatchContext(p)`.
    pub fn live_context(&mut self, payload: &Value, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        self.update_match_context(payload, env, &mut out);
        out
    }

    /// The "no game" snapshot after a game: the match ends.
    pub fn live_end(&mut self) -> Outcome {
        let mut out = Outcome::default();
        if self.was_in_game {
            self.was_in_game = false;
            self.end_match(&mut out);
            out.log("Spiel beendet".to_owned());
        }
        out
    }

    /// The `champ-select` listener.
    pub fn champ_select(&mut self, payload: &Value, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        // Every snapshot is applied in order; an older one never overwrites a
        // newer one.
        if let Some(seq) = payload.get("seq").and_then(Value::as_f64) {
            if seq <= self.draft_seq {
                return out;
            }
            self.draft_seq = seq;
        }
        let ended = payload.get("active") == Some(&Value::Bool(false));
        if ended {
            self.end_match(&mut out);
            out.live.push(LiveSignal::AugmentReset { hide: false });
        } else {
            self.update_match_context(payload, env, &mut out);
        }
        self.render_board(payload, env);
        // The expensive analyses run only when their inputs change.
        let key = if ended {
            "ended".to_owned()
        } else {
            let ids = |member: &str| {
                array(payload.get(member))
                    .iter()
                    .map(|entry| joined(entry.get("championId")))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let positions = array(payload.get("enemyPositions"))
                .iter()
                .map(|entry| {
                    format!(
                        "{}:{}",
                        template(entry.get("championId")),
                        template(entry.get("position"))
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            let champion = if truthy(payload.get("championId")) {
                template(payload.get("championId"))
            } else {
                "0".to_owned()
            };
            [
                champion,
                or_empty(payload.get("position")),
                or_empty(payload.get("mode")),
                ids("allies"),
                ids("enemies"),
                positions,
            ]
            .join("|")
        };
        if self.analysis_key.as_deref() == Some(key.as_str()) {
            return out;
        }
        self.analysis_key = Some(key);
        let picked = truthy(payload.get("championId"));
        if picked {
            let id = payload.get("championId").cloned().unwrap_or(Value::Null);
            let name = payload.get("name").cloned();
            self.banner_pick = Some((id.clone(), name.clone().unwrap_or(Value::Null)));
            self.refresh_banner(env);
            out.effects.push(Effect::Pick { id, name });
            self.update_match_context(payload, env, &mut out);
            out.log(format!(
                "champ-select: {} ({})",
                template(payload.get("name")),
                template(payload.get("championId"))
            ));
            out.effects.push(Effect::SwitchToLive);
        }
        self.enemies = array(payload.get("enemies"))
            .iter()
            .filter(|entry| truthy(entry.get("championId")))
            .cloned()
            .collect();
        if !self.enemies.is_empty() {
            let names: Vec<String> = self
                .enemies
                .iter()
                .map(|entry| joined(entry.get("name")))
                .collect();
            out.log(format!("Gegner: {}", names.join(", ")));
        }
        self.enemy_positions = match payload.get("enemyPositions") {
            Some(value) if truthy(Some(value)) => value.clone(),
            _ => Value::Array(Vec::new()),
        };
        self.draft_position = or_empty(payload.get("position"));
        if let Some(duo) = derive_bot_duo(&self.enemy_positions) {
            out.log(format!(
                "Gegner-Botlane: {} + {}",
                template(duo.carry.get("name")),
                template(duo.support.get("name"))
            ));
        }
        // `if (p.championId) refreshBannerChampion(); else refreshBannerMatchup();`
        if picked {
            self.refresh_banner(env);
        } else {
            self.refresh_banner_matchup(env);
        }
        self.render_matchups(env);
        if picked {
            let allies = champion_id_values(array(payload.get("allies")));
            let enemies = champion_id_values(&self.enemies);
            self.load_intel(
                payload.get("championId").cloned().unwrap_or(Value::Null),
                allies,
                enemies,
                or_empty(payload.get("position")),
                &mut out,
            );
            let allies = payload.get("allies").cloned().unwrap_or(Value::Null);
            self.load_scout(array(Some(&allies)), env, &mut out);
        } else {
            self.clear_intel(env);
            self.clear_scout();
        }
        if !picked && !self.enemies.is_empty() {
            self.load_suggestions(payload.get("position"), env, &mut out);
        } else {
            self.hide_advisor();
        }
        out
    }

    /// `updateMatchContext(payload)`: the context and its live recommendation.
    fn update_match_context(&mut self, payload: &Value, env: &Env, out: &mut Outcome) {
        let published = self.effective_context();
        let assets = env.assets;
        let champ_id_of = |name: &str| champ_id(assets, name);
        let mut context = MatchContext::from_payload(
            payload,
            &champ_id_of,
            env.region,
            env.tier,
            env.assets.asset_version(),
        );
        // The old page knows its asset version from the first snapshot on.
        // Here the catalogs can still be loading then: the first version that
        // arrives for the same match is no new context, or the running chain
        // would start over and lose the analysis it waits for. It is kept
        // aside; any later version is a new context, as on the old page.
        if let Some(previous) = self.context.as_ref().filter(|p| p.asset_version.is_none()) {
            let unversioned = MatchContext {
                asset_version: None,
                ..context.clone()
            };
            if &unversioned == previous {
                match (&context.asset_version, &self.first_version) {
                    (None, _) => {}
                    (Some(version), None) => {
                        self.first_version = Some(version.clone());
                        context = unversioned;
                    }
                    (Some(version), Some(first)) if version == first => context = unversioned,
                    (Some(_), Some(_)) => {}
                }
            }
        }
        if self.context.as_ref() != Some(&context) {
            self.first_version = None;
        }
        // Another champion, mode or session drops the augment picks of the
        // last one.
        if let Some(previous) = self.context.as_ref() {
            if previous.champion_id() != context.champion_id()
                || previous.mode() != context.mode()
                || previous.session_key != context.session_key
                || previous.generation != context.generation
                || previous.game_id != context.game_id
            {
                out.live.push(LiveSignal::AugmentReset { hide: false });
            }
        }
        self.context = Some(context.clone());
        // The old page writes the version into `activeMatchContext` on every
        // update: the match the rest of the window reads changes whenever its
        // effective form does, an adopted first version included, even though
        // the chain keeps its identity.
        if self.effective_context() != published {
            out.effects.push(Effect::MatchContext);
        }
        self.load_live_recommendations(&context, out);
        self.refresh_banner(env);
    }

    // ---- the live recommendation --------------------------------------------------------

    /// `clearLiveRecommendations()` (the parts the board reads).
    fn clear_live_recommendations(&mut self, out: &mut Outcome) {
        self.rec.rec = None;
        self.rec.syn = None;
        self.rec.banner_rates.clear();
        self.rec.plan_skill = None;
        self.rec.plan_adv = None;
        self.plan = None;
        out.live.push(LiveSignal::Clear);
    }

    /// `$("live-rec-meta").textContent = I18N.t("rec.liveUnavailable")`.
    fn mark_unavailable(&mut self, out: &mut Outcome) {
        out.live.push(LiveSignal::Unavailable);
    }

    /// `loadLiveRecommendations(context)` up to its first wait.
    fn load_live_recommendations(&mut self, context: &MatchContext, out: &mut Outcome) {
        let key = context.key();
        if key == self.rec.key {
            return;
        }
        self.rec.key = key;
        self.rec.seq += 1;
        let seq = self.rec.seq;
        self.clear_live_recommendations(out);
        if context.champion_id().is_none() || context.mode() == "UNKNOWN" {
            return;
        }
        out.requests.push(Request::Meta { seq });
    }

    /// The meta of the chain `seq` settled.
    pub fn settle_meta(&mut self, seq: u64, result: Result<(), String>, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        if seq != self.rec.seq {
            return out;
        }
        if let Err(error) = result {
            self.mark_unavailable(&mut out);
            out.log(format!("Live recommendation: {error}"));
            return out;
        }
        let Some(context) = self.context.clone() else {
            return out;
        };
        let Some(champion) = context.champion_id() else {
            return out;
        };
        // Plain table lookup, not `champ_by_id`: no recommendation request
        // for an id the providers do not know (the +60000 display alias has
        // no provider entry).
        let Some(slug) = env
            .assets
            .champs
            .as_ref()
            .and_then(|champs| champs.get(&champion))
            .map(|champ| champ.slug.clone())
        else {
            return out;
        };
        let position = if context.mode() == "RIFT" {
            context.role().unwrap_or("AUTO").to_owned()
        } else {
            context.mode().to_owned()
        };
        out.requests.push(Request::Recommendations {
            seq,
            key: self.rec.key.clone(),
            args: json!({
                "slug": slug,
                "championId": champion,
                "position": position,
                "tier": context.tier,
                "region": context.region,
                "modeVariant": context.game.mode_variant,
            }),
        });
        out
    }

    /// `fetch_recommendations` of the chain `seq` answered.
    pub fn settle_recommendation(
        &mut self,
        seq: u64,
        key: &str,
        result: Result<Value, String>,
    ) -> Outcome {
        let mut out = Outcome::default();
        match result {
            Ok(rec) => {
                let Some(context) = self.context.as_ref() else {
                    return out;
                };
                if seq != self.rec.seq
                    || Some(key) != self.current_key().as_deref()
                    || !recommendation_matches(&rec, context)
                {
                    return out;
                }
                if rec.get("status").and_then(Value::as_str) == Some("unavailable") {
                    self.mark_unavailable(&mut out);
                    return out;
                }
                out.requests.push(Request::Items {
                    seq,
                    key: key.to_owned(),
                    rec,
                });
            }
            Err(error) => {
                if seq != self.rec.seq {
                    return out;
                }
                self.mark_unavailable(&mut out);
                out.log(format!("Live recommendation: {error}"));
            }
        }
        out
    }

    /// The item table of the chain `seq` settled: the recommendation is kept,
    /// the skill order stored and the synergies asked for.
    pub fn settle_items(
        &mut self,
        seq: u64,
        key: &str,
        rec: &Value,
        result: Result<(), String>,
        db: &ItemDb,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        if let Err(error) = result {
            if seq == self.rec.seq {
                self.mark_unavailable(&mut out);
                out.log(format!("Live recommendation: {error}"));
            }
            return out;
        }
        if seq != self.rec.seq || Some(key) != self.current_key().as_deref() {
            return out;
        }
        let Some(context) = self.context.clone() else {
            return out;
        };
        let items = context.item_context_with(env.assets.asset_version());
        self.rec.rec = Some(crate::rec_model::compatible_recommendation_in(
            rec, &items, db,
        ));
        let priority = rec.pointer("/skills/priority");
        if has_length(priority) && priority.is_some_and(Value::is_array) {
            let strings = |value: Option<&Value>| -> Vec<String> {
                array(value)
                    .iter()
                    .filter(|key| truthy(Some(key)))
                    .map(|key| template(Some(key)))
                    .collect()
            };
            let order = crate::profile_history::skills::full_skill_order(
                &strings(rec.pointer("/skills/order")),
                &strings(priority),
            );
            if let Some(champion) = context.champion_id() {
                out.effects.push(Effect::SkillOrder {
                    champion_id: champion,
                    data: json!({
                        "order": order,
                        "priority": priority.cloned().unwrap_or(Value::Null),
                        "context": self.effective_context().unwrap_or(context.clone()).to_json(),
                    }),
                });
            }
            self.rec.plan_skill = Some((seq, order));
            self.maybe_render_level_plan(seq, env.lang);
        }
        out.live.push(LiveSignal::Panel);
        if context.mode() == "RIFT" {
            // Plain table lookup, not `champ_by_id`: no synergies request
            // for an id the providers do not know (the +60000 display alias
            // has no provider entry).
            let slug = context
                .champion_id()
                .and_then(|id| env.assets.champs.as_ref()?.get(&id))
                .map(|champ| champ.slug.clone())
                .unwrap_or_default();
            let position = if truthy(rec.get("position")) {
                template(rec.get("position"))
            } else {
                context.role().unwrap_or("AUTO").to_owned()
            };
            out.requests.push(Request::Synergies {
                seq,
                key: key.to_owned(),
                args: json!({
                    "slug": slug,
                    "position": position,
                    "tier": context.tier,
                    "region": context.region,
                }),
            });
        }
        out
    }

    /// `fetch_synergies` of the chain `seq` answered.
    pub fn settle_synergies(
        &mut self,
        seq: u64,
        key: &str,
        result: Result<Value, String>,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        match result {
            Ok(syn) => {
                if seq != self.rec.seq || Some(key) != self.current_key().as_deref() {
                    return out;
                }
                self.rec.banner_rates = super::banner::counter_rates(
                    &syn,
                    self.active_role().as_deref().unwrap_or_default(),
                );
                self.rec.syn = Some(syn);
                if self.in_game() {
                    self.refresh_banner_matchup(env);
                }
                out.live.push(LiveSignal::Matchups);
                self.render_matchups(env);
            }
            Err(error) => {
                if seq == self.rec.seq {
                    out.log(format!("Live matchups: {error}"));
                }
            }
        }
        out
    }

    /// `maybeRenderLevelPlan(seq)`.
    fn maybe_render_level_plan(&mut self, seq: u64, lang: Lang) {
        if seq != self.rec.seq || self.context.as_ref().map(MatchContext::mode) != Some("RIFT") {
            return;
        }
        let (Some((skill_seq, order)), Some((adv_seq, adv))) =
            (&self.rec.plan_skill, &self.rec.plan_adv)
        else {
            self.plan = None;
            return;
        };
        if *skill_seq != seq || *adv_seq != seq {
            self.plan = None;
            return;
        }
        let order = Value::from(order.clone());
        let Some(plan) =
            generate_level_plan(&order, f64::from(adv.early_adv), f64::from(adv.late_adv))
        else {
            self.plan = None;
            return;
        };
        let cells = plan
            .iter()
            .map(|entry| {
                let action = t(entry.action_key, lang);
                let mut title =
                    format!("{} {} · {action}", t("draft.plan.level", lang), entry.level);
                if entry.spike {
                    title = format!("{} · {title}", t("draft.plan.spike", lang));
                }
                PlanCell {
                    class: format!(
                        "draft-plan-cell {}{}",
                        adv_class(entry.advantage),
                        if entry.spike { " spike" } else { "" }
                    ),
                    level: entry.level,
                    title,
                }
            })
            .collect();
        self.plan = Some(cells);
    }

    // ---- the board ----------------------------------------------------------------------

    /// `clearDraftBoard()`.
    fn clear_board(&mut self) {
        self.snapshot = None;
        self.timer = None;
        self.waiting = None;
        self.pick = None;
        self.their_team = None;
        self.my_team = None;
        self.bans = None;
        self.spells = None;
    }

    /// `renderDraftBoard(p)`.
    fn render_board(&mut self, payload: &Value, env: &Env) {
        let Some(my_team) = payload
            .get("myTeam")
            .and_then(Value::as_array)
            .filter(|_| payload.get("active") != Some(&Value::Bool(false)))
        else {
            self.clear_board();
            return;
        };
        self.snapshot = Some(payload.clone());
        let actions = array(payload.get("actions"));
        let their_team = array(payload.get("theirTeam"));
        let me = my_team.iter().find(|cell| truthy(cell.get("isLocal")));
        let known = my_team
            .iter()
            .chain(their_team)
            .any(|cell| champion_of(cell).0 > 0.0)
            || has_length(payload.pointer("/bans/myTeamBans"))
            || has_length(payload.pointer("/bans/theirTeamBans"));
        self.waiting = (!known).then(|| env.tr("draft.waiting"));
        self.render_pick_card(me.cloned().as_ref(), actions, env, None);
        let sorted = |team: &[Value]| -> Vec<Value> {
            let mut team = team.to_vec();
            team.sort_by(|a, b| {
                js_num(a.get("slot"))
                    .partial_cmp(&js_num(b.get("slot")))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            team
        };
        let team = |team: &[Value], mine: bool| -> Option<Vec<TeamCell>> {
            if !known || team.is_empty() {
                return None;
            }
            Some(
                sorted(team)
                    .iter()
                    .map(|cell| team_cell(env.assets, env.lang, cell, actions, mine))
                    .collect(),
            )
        };
        self.their_team = team(their_team, false);
        self.my_team = team(my_team, true);
        self.epochs.teams += 1;
        self.render_bans(payload.get("bans"), env);
        self.render_spells(me, env);
        self.render_timer(payload.get("timer"), env);
    }

    /// `renderDraftBans(bans)`.
    fn render_bans(&mut self, bans: Option<&Value>, env: &Env) {
        let ids = |list: Option<&Value>| -> Vec<f64> {
            array(list)
                .iter()
                .map(|id| js_num(Some(id)))
                .filter(|id| *id > 0.0)
                .collect()
        };
        let mine = ids(bans.and_then(|bans| bans.get("myTeamBans")));
        let theirs = ids(bans.and_then(|bans| bans.get("theirTeamBans")));
        let squares = |list: &[f64]| -> Vec<Square> {
            list.iter()
                .map(|id| square(env.assets, env.lang, *id, "", false, false))
                .collect()
        };
        self.bans = (!mine.is_empty() || !theirs.is_empty()).then(|| BansView {
            mine: squares(&mine),
            theirs: squares(&theirs),
        });
        self.epochs.bans += 1;
    }

    /// `renderDraftSpells(me)`.
    fn render_spells(&mut self, me: Option<&Value>, env: &Env) {
        let ids: Vec<f64> = ["spell1Id", "spell2Id"]
            .iter()
            .map(|key| js_num(me.and_then(|me| me.get(*key))))
            .filter(|id| *id > 0.0)
            .collect();
        self.spells = (!ids.is_empty()).then(|| SpellsView {
            hint: env.tr("rec.spells"),
            icons: ids
                .iter()
                .map(|id| {
                    let spell = (id.fract() == 0.0)
                        .then(|| env.assets.spells.as_ref()?.get(&(*id as i64)))
                        .flatten();
                    let name = spell
                        .map(|spell| spell.name.clone())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| hash_name(*id));
                    let src = (id.fract() == 0.0)
                        .then(|| env.assets.spell_icon_url(*id as i64))
                        .flatten();
                    img(src, Some("draft-spell-icon"), &name)
                })
                .collect(),
        });
        self.epochs.spells += 1;
    }

    /// `renderDraftTimer(timer)`.
    fn render_timer(&mut self, timer: Option<&Value>, env: &Env) {
        let ms = js_num(timer.and_then(|timer| timer.get("adjustedTimeLeftInPhase")));
        let phase = timer.and_then(|timer| timer.get("phase"));
        if !truthy(phase)
            || timer.is_some_and(|timer| truthy(timer.get("isFinished")))
            || !ms.is_finite()
        {
            self.timer = None;
            return;
        }
        let phase = template(phase);
        let key = format!("draft.timer.{}", phase.to_lowercase());
        self.timer = Some(Timer {
            phase: if has_key(&key) { env.tr(&key) } else { phase },
            deadline_ms: env.now_ms + ms,
            clock: String::new(),
            low: false,
        });
        self.tick(env);
    }

    /// `draftTimerTick()`: background tabs do not tick, the deadline stays.
    pub fn tick(&mut self, env: &Env) {
        if !env.live_tab_visible {
            return;
        }
        let Some(timer) = self.timer.as_mut() else {
            return;
        };
        let left = js_round((timer.deadline_ms - env.now_ms) / 1000.0).max(0.0);
        let left = left as u64;
        timer.clock = if left >= 60 {
            format!("{}:{:02}", left / 60, left % 60)
        } else {
            left.to_string()
        };
        timer.low = left <= 10;
    }

    /// Whether the clock runs (the page's one-second interval).
    pub fn timer_running(&self) -> bool {
        self.timer.is_some()
    }

    /// `renderDraftPickCard(me, actions)`.
    fn render_pick_card(
        &mut self,
        me: Option<&Value>,
        actions: &[Value],
        env: &Env,
        precomputed: Option<(&[LaneOpponent], &BTreeMap<String, WinRate>)>,
    ) {
        let Some(me) = me else {
            self.pick = None;
            return;
        };
        let (id, state) = pick_state(me, actions);
        if id == 0.0 {
            self.pick = None;
            return;
        }
        let mut squares = vec![square(env.assets, env.lang, id, state, true, false)];
        let intent = {
            let intent = js_num(me.get("championPickIntent"));
            if intent != 0.0 && !intent.is_nan() {
                intent
            } else {
                let hover = js_num(me.get("championIdHovered"));
                if hover.is_nan() {
                    0.0
                } else {
                    hover
                }
            }
        };
        if state == "locked" && intent > 0.0 && intent != id {
            squares.push(square(
                env.assets, env.lang, intent, "hovering", false, false,
            ));
        }
        let position = if truthy(me.get("assignedPosition")) {
            me.get("assignedPosition")
        } else {
            me.get("selectedPosition")
        };
        let role = map_assigned_pos(position)
            .and_then(position_key)
            .map(|key| env.tr(key))
            .unwrap_or_default();
        let sub = [
            champ_display_name(champ_name(env.assets, id), None, id),
            role,
            env.tr(&format!("draft.state.{state}")),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let own = self
            .context
            .as_ref()
            .and_then(MatchContext::champion_id)
            .is_some_and(|own| own as f64 == id);
        let wr = if own {
            let active_role = self.active_role();
            let computed_opponents;
            let computed_rates;
            let (opponents, rates) = match precomputed {
                Some((opponents, rates)) => (opponents, rates),
                None => {
                    computed_opponents = lane_opponents(
                        &active_role
                            .as_deref()
                            .map(crate::context::normalize_role)
                            .unwrap_or_default(),
                        &self.enemy_positions,
                    );
                    computed_rates = matchup_win_rates(
                        self.rec.syn.as_ref().unwrap_or(&Value::Null),
                        active_role.as_deref().unwrap_or(""),
                    );
                    (computed_opponents.as_slice(), &computed_rates)
                }
            };
            opponents.iter().find_map(|opponent| {
                let entry = rates.get(&js_number_string(opponent.champion_id))?;
                entry.win_rate.is_finite().then(|| PickWr {
                    value: pct(entry.win_rate),
                    value_class: format!("draft-pick-wr-value {}", wr_tone(entry.win_rate)),
                    sub: champ_name(env.assets, opponent.champion_id)
                        .unwrap_or_else(|| or_empty(Some(&opponent.name))),
                })
            })
        } else {
            None
        };
        self.pick = Some(PickCardView { squares, sub, wr });
        self.epochs.pick += 1;
    }

    /// `draftBoardTag()`.
    fn board_tag(&self, env: &Env) -> String {
        let role = self.active_role();
        let role = role
            .as_deref()
            .and_then(position_key)
            .map(|key| env.tr(key));
        let tier = self
            .rec
            .syn
            .as_ref()
            .and_then(|syn| syn.pointer("/context/tier"))
            .filter(|tier| truthy(Some(tier)))
            .map(|tier| template(Some(tier)))
            .or_else(|| {
                self.context
                    .as_ref()
                    .map(|context| context.tier.clone())
                    .filter(|tier| !tier.is_empty())
            })
            .unwrap_or_else(|| env.tier.to_owned());
        let rank = crate::rec_model::rank_label(&tier, env.lang).unwrap_or(tier);
        [role.unwrap_or_default(), rank]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// `renderDraftMatchups()`: the tag, the lane row, the enemy strip and the
    /// pick card's win rate.
    fn render_matchups(&mut self, env: &Env) {
        self.tag = self.board_tag(env);
        let own = self.context.as_ref().and_then(MatchContext::champion_id);
        let me_name = own.map(|own| {
            champ_name(env.assets, own as f64).unwrap_or_else(|| {
                self.banner_pick
                    .as_ref()
                    .map(|(_, name)| name)
                    .filter(|name| truthy(Some(name)))
                    .map(|name| template(Some(name)))
                    .unwrap_or_else(|| hash_name(own as f64))
            })
        });
        let active_role = self.active_role();
        let rates = if me_name.is_some() {
            matchup_win_rates(
                self.rec.syn.as_ref().unwrap_or(&Value::Null),
                active_role.as_deref().unwrap_or(""),
            )
        } else {
            Default::default()
        };
        let my_role = active_role
            .as_deref()
            .map(crate::context::normalize_role)
            .unwrap_or_default();
        let opponents = if me_name.is_some() {
            lane_opponents(&my_role, &self.enemy_positions)
        } else {
            Vec::new()
        };
        let verdict_of = |id: f64| -> Option<Value> {
            self.intel
                .as_ref()?
                .matchups
                .iter()
                .rev()
                .find(|m| js_num(m.get("championId")) == id)
                .cloned()
        };
        self.lane = match (&me_name, own) {
            (Some(name), Some(own)) if !opponents.is_empty() => Some(LaneView {
                me: lane_side(env.assets, env.lang, own as f64, name, &my_role),
                vs: env.tr("banner.vs"),
                opponents: opponents
                    .iter()
                    .map(|opponent| {
                        let id = opponent.champion_id;
                        let name = champ_display_name(
                            champ_name(env.assets, id),
                            Some(&opponent.name),
                            id,
                        );
                        let mut side = lane_side(env.assets, env.lang, id, &name, &opponent.role);
                        side.opponent = true;
                        side.wr = Some(wr_cell(rates.get(&js_number_string(id)), env.lang));
                        side.verdict = verdict_cell(verdict_of(id).as_ref(), env.lang);
                        side
                    })
                    .collect(),
            }),
            _ => None,
        };
        self.epochs.lane += 1;
        let mut beyond_lane = false;
        let chips: Vec<EnemyChip> = self
            .enemies
            .iter()
            .map(|entry| {
                let id = js_num(entry.get("championId"));
                let lane = opponents.iter().any(|opponent| opponent.champion_id == id);
                if !lane {
                    beyond_lane = true;
                }
                let name = champ_name(env.assets, id);
                let title = name.clone().unwrap_or_else(|| or_empty(entry.get("name")));
                EnemyChip {
                    class: if lane {
                        "draft-enemy is-lane".to_owned()
                    } else {
                        "draft-enemy".to_owned()
                    },
                    icon: img(champ_icon(env.assets, id), Some("draft-enemy-icon"), &title),
                    name: champ_display_name(name, entry.get("name"), id),
                    wr: me_name
                        .is_some()
                        .then(|| wr_cell(rates.get(&js_number_string(id)), env.lang)),
                }
            })
            .collect();
        self.enemies_strip = beyond_lane.then_some(chips);
        let pick_inputs = self.snapshot.as_ref().map(|snapshot| {
            let me = array(snapshot.get("myTeam"))
                .iter()
                .find(|cell| truthy(cell.get("isLocal")))
                .cloned();
            let actions = array(snapshot.get("actions")).to_vec();
            (me, actions)
        });
        if let Some((me, actions)) = pick_inputs.as_ref() {
            self.render_pick_card(me.as_ref(), actions, env, Some((&opponents, &rates)));
        }
    }

    // ---- the pick advisor ---------------------------------------------------------------

    /// `hidePickAdvisor()`.
    fn hide_advisor(&mut self) {
        self.advisor = None;
        self.pick_seq += 1;
    }

    /// `loadPickSuggestions(rawPosition)` up to the command.
    fn load_suggestions(&mut self, position: Option<&Value>, env: &Env, out: &mut Outcome) {
        self.pick_seq += 1;
        let seq = self.pick_seq;
        self.advisor = Some(AdvisorView::Loading);
        let enemy_ids = champion_id_values(&self.enemies);
        out.requests.push(Request::PickSuggestions {
            seq,
            args: json!({
                "enemyIds": enemy_ids,
                "position": map_assigned_pos(position),
                "tier": env.tier,
                "region": env.region,
            }),
        });
    }

    /// `get_pick_suggestions` of the request `seq` answered.
    pub fn settle_suggestions(
        &mut self,
        seq: u64,
        result: Result<Value, String>,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        if seq != self.pick_seq {
            return out;
        }
        match result {
            Ok(answer) => self.render_advisor(&answer, env),
            Err(error) => {
                // The advisor is a bonus: without history or account it leaves quietly.
                self.advisor = None;
                out.log(format!("Pick-Advisor: {error}"));
            }
        }
        out
    }

    /// `renderPickAdvisor(res)`.
    fn render_advisor(&mut self, answer: &Value, env: &Env) {
        let suggestions = array(answer.get("suggestions"));
        if suggestions.is_empty() {
            self.advisor = None;
            return;
        }
        let score = |s: &Value| {
            let score = js_num(s.get("score"));
            if score.is_nan() {
                0.0
            } else {
                score
            }
        };
        let max = suggestions.iter().map(score).fold(0.001_f64, f64::max);
        let rows = suggestions
            .iter()
            .take(5)
            .map(|s| {
                let id = js_num(s.get("championId"));
                let catalog = champ_name(env.assets, id);
                let name = champ_display_name(catalog.clone(), s.get("name"), id);
                let mut stats = Vec::new();
                let own_games = s.get("ownGames");
                let own_rate = s.get("ownWinRate").filter(|v| !v.is_null());
                if own_rate.is_some() && js_num(own_games) >= 3.0 {
                    stats.push(Tagged::new(
                        "pick-advisor-stat",
                        format!("{} · {}", pct(js_num(own_rate)), template(own_games)),
                    ));
                } else {
                    let games = match own_games {
                        None | Some(Value::Null) => "0".to_owned(),
                        other => template(other),
                    };
                    stats.push(Tagged::new("pick-advisor-stat na", format!("– · {games}")));
                }
                if let Some(meta) = s.get("metaWinRate").filter(|v| !v.is_null()) {
                    stats.push(Tagged::new(
                        "pick-advisor-stat meta",
                        pct(js_num(Some(meta))),
                    ));
                }
                let chip = s
                    .get("heuristic")
                    .and_then(Value::as_str)
                    .filter(|h| !h.is_empty() && *h != "UNKNOWN")
                    .map(|heuristic| {
                        let kind = match heuristic {
                            "FAVORED" => "success",
                            "UNFAVORED" => "danger",
                            _ => "heuristic",
                        };
                        Tagged::new(
                            format!("state-chip state-chip--{kind}"),
                            env.tr(&format!("advisor.{}", heuristic.to_lowercase())),
                        )
                    });
                AdvisorRow {
                    icon: img(
                        champ_icon(env.assets, id),
                        Some("champ-icon"),
                        catalog.as_deref().unwrap_or(""),
                    ),
                    name,
                    fill: format!("{}%", js_number_string(js_round(score(s) / max * 100.0))),
                    stats,
                    chip,
                    pick: if id.is_finite() { id as i64 } else { 0 },
                }
            })
            .collect();
        self.advisor = Some(AdvisorView::Rows(rows));
        self.advisor_answer = Some((answer.clone(), env.lang));
        self.epochs.advisor += 1;
    }

    pub fn has_advisor_rows(&self) -> bool {
        matches!(&self.advisor, Some(AdvisorView::Rows(rows)) if !rows.is_empty())
    }

    /// The champion a click on an advisor row selects.
    pub fn advisor_pick(&self, row: usize) -> Option<(i64, String)> {
        match self.advisor.as_ref()? {
            AdvisorView::Rows(rows) => rows.get(row).map(|row| (row.pick, row.name.clone())),
            AdvisorView::Loading => None,
        }
    }

    // ---- the team analysis --------------------------------------------------------------

    /// `loadDraftIntel(myChampionId, allyIds, enemyIds, position)`.
    fn load_intel(
        &mut self,
        champion: Value,
        allies: Vec<Value>,
        enemies: Vec<Value>,
        position: String,
        out: &mut Outcome,
    ) {
        self.intel_seq += 1;
        out.requests.push(Request::DraftIntel {
            seq: self.intel_seq,
            champion: champion.clone(),
            position,
            args: json!({ "myChampionId": champion, "allyIds": allies, "enemyIds": enemies }),
        });
    }

    /// `get_draft_intel` of the request `seq` answered.
    pub fn settle_intel(
        &mut self,
        seq: u64,
        champion: &Value,
        position: &str,
        result: Result<Value, String>,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        match result {
            Ok(intel) => {
                // The answer belongs to the current request and to the pick it was asked for.
                let current = self
                    .context
                    .as_ref()
                    .and_then(MatchContext::champion_id)
                    .is_some_and(|own| {
                        champion.as_f64() == Some(own as f64) && champion.is_number()
                    });
                if seq == self.intel_seq && current {
                    self.render_intel(&intel, position, env);
                }
            }
            Err(error) => {
                if seq != self.intel_seq {
                    return out;
                }
                self.clear_intel(env);
                out.log(format!("Draft-Intel: {error}"));
            }
        }
        out
    }

    /// `renderDraftIntelInto(intel, position)`.
    fn render_intel(&mut self, intel: &Value, position: &str, env: &Env) {
        let Some(norm) = normalize_draft_intel(intel) else {
            self.clear_intel(env);
            return;
        };
        let unknown = norm.ally.as_ref().map_or(0.0, draft_team_unknown)
            + norm.enemy.as_ref().map_or(0.0, draft_team_unknown);
        self.unknown = (unknown > 0.0).then(|| {
            env.tr("draft.unknown")
                .replacen("{n}", &js_number_string(unknown), 1)
        });
        self.intel = Some(norm.clone());
        self.render_matchups(env);
        self.render_trinket(position, norm.enemy.as_ref(), env);
        let adv = aggregate_matchup_adv(&Value::from(norm.matchups.clone()));
        self.rec.plan_adv = Some((self.rec.seq, adv));
        self.maybe_render_level_plan(self.rec.seq, env.lang);
        self.render_comp(env);
    }

    /// `clearDraftIntel()`.
    fn clear_intel(&mut self, env: &Env) {
        self.intel_seq += 1;
        self.intel = None;
        self.unknown = None;
        self.trinket = None;
        self.plan = None;
        self.render_matchups(env);
        self.render_comp(env);
    }

    /// `renderTrinketWards(position, enemyTraits)`.
    fn render_trinket(&mut self, position: &str, enemy: Option<&Value>, env: &Env) {
        let enemy = enemy.unwrap_or(&Value::Null);
        let advice = trinket_advice(position, enemy);
        let tips = ward_tips(position, enemy);
        if advice.is_none() && tips.is_empty() {
            self.trinket = None;
            return;
        }
        self.trinket = Some(TrinketView {
            advice: advice.map(|advice| {
                (
                    env.tr(&format!("draft.trinket.{}", advice.trinket)),
                    env.tr(advice.reason_key),
                )
            }),
            tips: tips.iter().map(|key| env.tr(key)).collect(),
        });
    }

    /// `renderLiveComp()`: warnings, forecast and the trait comparison.
    fn render_comp(&mut self, env: &Env) {
        let null = Value::Null;
        let ally = self
            .intel
            .as_ref()
            .and_then(|i| i.ally.as_ref())
            .unwrap_or(&null);
        let enemy = self
            .intel
            .as_ref()
            .and_then(|i| i.enemy.as_ref())
            .unwrap_or(&null);
        let warnings: Vec<String> = self
            .intel
            .as_ref()
            .map(|intel| intel.warnings.iter().map(|key| env.tr(key)).collect())
            .unwrap_or_default();
        let prediction = game_prediction(ally, enemy).map(|prediction| {
            let label = |advantage: i8| {
                env.tr(match advantage.cmp(&0) {
                    std::cmp::Ordering::Greater => "draft.pred.adv.up",
                    std::cmp::Ordering::Less => "draft.pred.adv.down",
                    std::cmp::Ordering::Equal => "draft.pred.adv.even",
                })
            };
            PredictionView {
                chips: vec![
                    Tagged::new(
                        format!("verdict-chip {}", adv_class(prediction.early)),
                        format!(
                            "{}: {}",
                            env.tr("draft.pred.early"),
                            label(prediction.early)
                        ),
                    ),
                    Tagged::new(
                        format!("verdict-chip {}", adv_class(prediction.late)),
                        format!("{}: {}", env.tr("draft.pred.late"), label(prediction.late)),
                    ),
                ],
                tip: env.tr(prediction.tip_key),
            }
        });
        let traits = (draft_team_known(ally) > 0.0 && draft_team_known(enemy) > 0.0)
            .then(|| draft_trait_compare(ally, enemy))
            .flatten()
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        let ally = js_number_string(row.ally);
                        let enemy = js_number_string(row.enemy);
                        TraitCell {
                            title: format!(
                                "{} {ally} · {} {enemy}",
                                env.tr("draft.ally"),
                                env.tr("draft.enemy")
                            ),
                            ally: Tagged::new(
                                if row.edge > 0 {
                                    "draft-trait-n ally edge"
                                } else {
                                    "draft-trait-n ally"
                                },
                                ally,
                            ),
                            name: env.tr(&format!("trait.{}", row.key)),
                            enemy: Tagged::new(
                                if row.edge < 0 {
                                    "draft-trait-n enemy edge"
                                } else {
                                    "draft-trait-n enemy"
                                },
                                enemy,
                            ),
                        }
                    })
                    .collect()
            });
        self.comp = (!warnings.is_empty() || prediction.is_some() || traits.is_some()).then_some(
            CompView {
                warnings,
                prediction,
                traits,
            },
        );
    }

    // ---- the lobby scout ----------------------------------------------------------------

    /// `loadLobbyScout(allies)`.
    fn load_scout(&mut self, allies: &[Value], env: &Env, out: &mut Outcome) {
        self.scout_seq += 1;
        let seq = self.scout_seq;
        let rows: Vec<&Value> = allies
            .iter()
            .filter(|ally| truthy(ally.get("puuid")))
            .collect();
        if rows.is_empty() {
            self.clear_scout();
            return;
        }
        let mut scout = Vec::new();
        for (index, ally) in rows.iter().enumerate() {
            let mut row = ScoutRow {
                ally: (*ally).clone(),
                loading_lang: env.lang,
                answer: None,
                icon: ImgView::default(),
                name: String::new(),
                stat: ScoutStat::Loading(String::new()),
            };
            draw_scout_row(&mut row, env.assets);
            scout.push(row);
            out.requests.push(Request::Profile {
                seq,
                row: index,
                args: json!({ "puuid": ally.get("puuid").cloned().unwrap_or(Value::Null) }),
            });
        }
        self.scout = Some(scout);
        self.epochs.scout += 1;
    }

    /// `clearLobbyScout()`.
    fn clear_scout(&mut self) {
        self.scout_seq += 1;
        self.scout = None;
    }

    /// `get_profile_for` of one scout row answered.
    pub fn settle_profile(
        &mut self,
        seq: u64,
        row: usize,
        result: Result<Value, String>,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        if seq != self.scout_seq {
            return out;
        }
        let Some(target) = self.scout.as_mut().and_then(|rows| rows.get_mut(row)) else {
            return out;
        };
        if let Err(error) = &result {
            out.log(format!("Scout: {error}"));
        }
        target.answer = Some((result, env.lang));
        draw_scout_row(target, env.assets);
        out
    }

    /// The catalog arrived after rows that name champions were drawn: the
    /// advisor and scout rows (drawn once, when their answer came), the lane,
    /// the pick card and the banner take the names and portraits now. The old page has
    /// its catalog before the champion select; here it can still be loading.
    pub fn catalog_arrived(&mut self, env: &Env) {
        if let (Some((answer, lang)), Some(AdvisorView::Rows(_))) =
            (self.advisor_answer.clone(), self.advisor.as_ref())
        {
            self.render_advisor(&answer, &Env { lang, ..*env });
        }
        if let Some(rows) = self.scout.as_mut() {
            for row in rows.iter_mut() {
                draw_scout_row(row, env.assets);
            }
            self.epochs.scout += 1;
        }
        if self.context.is_some() || !self.enemies.is_empty() {
            self.render_matchups(env);
        }
        // The banner named its champion from the catalog of its last refresh
        // too.
        self.refresh_banner(env);
    }

    // ---- language -----------------------------------------------------------------------

    /// The statements of `onI18nApply` that touch the board: the comp block,
    /// the lane row and enemy strip, and with an analysis the trinket and the
    /// level plan.
    pub fn apply_lang(&mut self, env: &Env) {
        self.render_comp(env);
        self.render_matchups(env);
        if let Some(intel) = self.intel.clone() {
            let position = self.draft_position.clone();
            self.render_trinket(&position, intel.enemy.as_ref(), env);
            self.maybe_render_level_plan(self.rec.seq, env.lang);
        }
        self.refresh_banner(env);
    }

    // ---- the view -----------------------------------------------------------------------

    /// Whether the board shows: champ select, no game running and at least
    /// one block rendered. `view(lang).visible` without building the view.
    pub fn visible(&self) -> bool {
        let shown = self.waiting.is_some()
            || self.pick.is_some()
            || self.their_team.is_some()
            || self.my_team.is_some()
            || self.bans.is_some()
            || self.spells.is_some()
            || self.advisor.is_some()
            || self.lane.is_some()
            || self.enemies_strip.is_some()
            || self.comp.is_some()
            || self.trinket.is_some()
            || self.plan.is_some()
            || self.scout.is_some();
        self.phase == "ChampSelect" && !self.in_game() && shown
    }

    /// The board as the page shows it now. Static labels follow the current
    /// language (their `data-i18n` markup); the blocks show what their
    /// renderers left.
    pub fn view(&self, lang: Lang) -> BoardView {
        let scout = self.scout.as_ref().map(|rows| {
            rows.iter()
                .map(|row| {
                    let (stat, muted, mastery) = match &row.stat {
                        ScoutStat::Loading(text) => (text.clone(), true, None),
                        ScoutStat::Text {
                            text,
                            muted,
                            mastery,
                        } => (text.clone(), *muted, mastery.clone()),
                    };
                    ScoutRowView {
                        icon: row.icon.clone(),
                        name: row.name.clone(),
                        stat,
                        muted,
                        mastery,
                    }
                })
                .collect::<Vec<_>>()
        });
        BoardView {
            visible: self.visible(),
            labels: BoardLabels::new(lang),
            tag: self.tag.clone(),
            timer: self.timer.as_ref().map(|timer| TimerView {
                phase: timer.phase.clone(),
                clock: timer.clock.clone(),
                low: timer.low,
            }),
            unknown: self.unknown.clone(),
            waiting: self.waiting.clone(),
            pick: self.pick.clone(),
            their_team: self.their_team.clone(),
            my_team: self.my_team.clone(),
            bans: self.bans.clone(),
            spells: self.spells.clone(),
            advisor: self.advisor.clone(),
            lane: self.lane.clone(),
            enemies: self.enemies_strip.clone(),
            comp: self.comp.clone(),
            lane_plan_column: self.trinket.is_some() || self.plan.is_some(),
            trinket: self.trinket.clone(),
            plan: self.plan.clone(),
            scout,
            epochs: self.epochs,
        }
    }
}

/// `scoutRankText(profile)`.
fn rank_text(profile: &Value, lang: Lang) -> String {
    let solo = profile.pointer("/ranked/solo");
    let Some(solo) = solo.filter(|solo| truthy(solo.get("tier"))) else {
        return t("scout.unranked", lang).into_owned();
    };
    let count = |member: &str| {
        let value = js_num(solo.get(member));
        if value.is_nan() {
            0.0
        } else {
            value
        }
    };
    let games = count("wins") + count("losses");
    let rank = [solo.get("tier"), solo.get("division")]
        .into_iter()
        .filter(|part| truthy(*part))
        .map(template)
        .collect::<Vec<_>>()
        .join(" ");
    if games > 0.0 {
        format!("{rank} · {}", pct(count("wins") / games))
    } else {
        rank
    }
}

/// One scout row from its teammate and its answer (`loadLobbyScout` and the
/// answer of `get_profile_for`), each in the language it was drawn in.
fn draw_scout_row(row: &mut ScoutRow, assets: &Assets) {
    let ally = &row.ally;
    let id = js_num(ally.get("championId"));
    let name = champ_display_name(champ_name(assets, id), ally.get("name"), id);
    row.icon = img(champ_icon(assets, id), Some("scout-icon"), &name);
    row.name = name;
    row.stat = match &row.answer {
        None => ScoutStat::Loading(t("scout.loading", row.loading_lang).into_owned()),
        Some((Ok(profile), lang)) if !truthy(Some(profile)) => ScoutStat::Text {
            text: t("scout.noData", *lang).into_owned(),
            muted: true,
            mastery: None,
        },
        Some((Ok(profile), lang)) => {
            let lang = *lang;
            let top = profile
                .get("mastery")
                .and_then(Value::as_array)
                .and_then(|list| list.first());
            let mastery = top
                .filter(|top| truthy(top.get("championId")))
                .and_then(|top| {
                    let name = champ_name(assets, js_num(top.get("championId")));
                    let level = truthy(top.get("level")).then(|| {
                        format!("{} {}", t("scout.level", lang), template(top.get("level")))
                    });
                    let label = [name, level]
                        .into_iter()
                        .flatten()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    (!label.is_empty()).then(|| format!("{}: {label}", t("scout.topMastery", lang)))
                });
            ScoutStat::Text {
                text: rank_text(profile, lang),
                muted: false,
                mastery,
            }
        }
        Some((Err(_), lang)) => ScoutStat::Text {
            text: t("scout.error", *lang).into_owned(),
            muted: true,
            mastery: None,
        },
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(assets: &Assets) -> Env<'_> {
        Env {
            assets,
            lang: Lang::En,
            region: "GLOBAL",
            tier: "emerald",
            now_ms: 0.0,
            live_tab_visible: true,
            banner: BannerEnv::default(),
        }
    }

    #[test]
    fn a_running_game_takes_the_match_and_its_end_drops_it() {
        let assets = Assets::default();
        let mut session = DraftSession::new();
        let live = json!({ "inGame": true, "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "mapId": 11, "position": "MID", "sessionKey": "s1" });
        let out = session.live_match(&live, &env(&assets));
        // The game that starts opens the live tab, then takes the match.
        assert_eq!(
            out.effects,
            [
                Effect::Log("Spiel erkannt".to_owned()),
                Effect::SwitchToLive,
                Effect::MatchContext
            ]
        );
        assert_eq!(
            session.context().and_then(MatchContext::champion_id),
            Some(103)
        );
        // The same snapshot again changes nothing.
        assert!(session.live_match(&live, &env(&assets)).effects.is_empty());
        // A marker without a game before ended nothing.
        let mut fresh = DraftSession::new();
        assert!(fresh
            .live_match(&json!({ "inGame": false }), &env(&assets))
            .effects
            .is_empty());
        // The end of the game drops the match.
        let out = session.live_match(&json!({ "inGame": false }), &env(&assets));
        assert_eq!(
            out.effects,
            [
                Effect::MatchContext,
                Effect::Log("Spiel beendet".to_owned())
            ]
        );
        assert!(session.context().is_none());
    }

    #[test]
    fn the_first_known_asset_version_does_not_start_the_match_over() {
        let payload = json!({ "championId": 103, "name": "Ahri", "queueId": 420, "gameMode": "CLASSIC", "mapId": 11, "position": "MID", "enemies": [], "enemyPositions": [], "allies": [] });
        let unversioned = Assets::default();
        let versioned = Assets {
            version: Some("16.18.1".into()),
            ..Assets::default()
        };
        let mut session = DraftSession::new();
        session.gameflow("ChampSelect", &env(&unversioned));
        let first = session.champ_select(&payload, &env(&unversioned));
        assert!(first.requests.contains(&Request::Meta { seq: 1 }));
        // The replay of the same snapshot once the catalog knows its version.
        let again = session.champ_select(&payload, &env(&versioned));
        assert!(again.requests.is_empty(), "the running chain goes on");
        assert_eq!(
            session.context().and_then(|c| c.asset_version.clone()),
            None
        );
        // A real change of the version, once known, is a new context.
        let mut fresh = DraftSession::new();
        fresh.champ_select(&payload, &env(&versioned));
        let other = Assets {
            version: Some("16.19.1".into()),
            ..Assets::default()
        };
        let next = fresh.champ_select(&payload, &env(&other));
        assert!(next.requests.contains(&Request::Meta { seq: 2 }));
    }

    #[test]
    fn a_later_version_in_the_same_match_starts_over_and_drops_the_old_chain() {
        let unknown = crate::draft_board::script::oracle_assets();
        let unknown = Assets {
            version: None,
            item_version: None,
            meta_version: None,
            ..unknown
        };
        let first = Assets {
            version: Some("16.18.1".into()),
            ..unknown.clone()
        };
        let next = Assets {
            version: Some("16.19.1".into()),
            ..unknown.clone()
        };
        let payload = json!({ "championId": 103, "name": "Ahri", "queueId": 420, "gameMode": "CLASSIC", "mapId": 11, "position": "MID", "enemies": [], "enemyPositions": [], "allies": [] });
        let mut session = DraftSession::new();
        session.gameflow("ChampSelect", &env(&unknown));
        let out = session.champ_select(&payload, &env(&unknown));
        assert!(out.requests.contains(&Request::Meta { seq: 1 }));
        let out = session.settle_meta(1, Ok(()), &env(&unknown));
        let (seq, key) = out
            .requests
            .iter()
            .find_map(|request| match request {
                Request::Recommendations { seq, key, .. } => Some((*seq, key.clone())),
                _ => None,
            })
            .expect("the recommendation is asked for");
        // The first version: the chain runs on, the version is kept aside and
        // the shared match gets it.
        let out = session.champ_select(&payload, &env(&first));
        assert!(out.requests.is_empty());
        assert!(
            out.effects.contains(&Effect::MatchContext),
            "the effective match changed"
        );
        assert_eq!(
            session
                .effective_context()
                .and_then(|context| context.asset_version),
            Some("16.18.1".to_owned())
        );
        let out = session.champ_select(&payload, &env(&first));
        assert!(out.requests.is_empty(), "the same version again");
        assert!(!out.effects.contains(&Effect::MatchContext));
        // A later version: a new context and a new chain.
        let out = session.champ_select(&payload, &env(&next));
        assert!(out.requests.contains(&Request::Meta { seq: 2 }));
        assert_eq!(
            session
                .context()
                .and_then(|context| context.asset_version.clone()),
            Some("16.19.1".to_owned())
        );
        // The answers of the old chain change nothing, success or failure.
        let rec = json!({ "championId": 103, "position": "MID", "context": { "queue": "SR" }, "skills": { "priority": ["Q"], "order": ["Q"] } });
        assert_eq!(
            session.settle_recommendation(seq, &key, Ok(rec)),
            Outcome::default()
        );
        assert_eq!(
            session.settle_recommendation(seq, &key, Err("late".into())),
            Outcome::default()
        );
        // The new version stays: the same version again starts nothing.
        assert!(session
            .champ_select(&payload, &env(&next))
            .requests
            .is_empty());
    }

    #[test]
    fn a_catalog_that_arrives_late_names_the_rows_drawn_before_it() {
        let empty = Assets::default();
        let mut session = DraftSession::new();
        session.gameflow("ChampSelect", &env(&empty));
        let payload = json!({ "championId": 222, "name": "Jinx", "queueId": 420, "gameMode": "CLASSIC", "mapId": 11,
            "enemies": [], "enemyPositions": [], "allies": [{ "championId": 412, "name": "Thresh", "puuid": "p" }] });
        let out = session.champ_select(&payload, &env(&empty));
        let (seq, row) = out
            .requests
            .iter()
            .find_map(|request| match request {
                Request::Profile { seq, row, .. } => Some((*seq, *row)),
                _ => None,
            })
            .expect("the scout asks");
        let profile = json!({ "ranked": { "solo": { "tier": "GOLD", "division": "II", "wins": 1, "losses": 1 } }, "mastery": [{ "championId": 412, "level": 7 }] });
        session.settle_profile(seq, row, Ok(profile), &env(&empty));
        assert_eq!(
            session.banner().champ,
            "No pick",
            "no name without the catalog"
        );
        let before = session.view(Lang::En).scout.expect("the scout")[0].clone();
        assert_eq!(before.mastery.as_deref(), Some("Top mastery: Lv. 7"));
        assert_eq!(before.icon.src, None);
        let assets = crate::draft_board::script::oracle_assets();
        session.catalog_arrived(&Env {
            lang: Lang::De,
            ..env(&assets)
        });
        let after = session.view(Lang::En).scout.expect("the scout")[0].clone();
        assert_eq!(
            after.mastery.as_deref(),
            Some("Top mastery: Thresh Lv. 7"),
            "in the language of the answer"
        );
        assert!(after.icon.src.is_some());
        assert_eq!(after.stat, "GOLD II · 50.0%");
        assert_eq!(
            session.banner().champ,
            "Jinx",
            "the banner names the pick now"
        );
    }

    #[test]
    fn the_champion_name_resolves_like_champ_id() {
        let mut champs = std::collections::BTreeMap::new();
        champs.insert(
            62,
            crate::assets_url::ChampionAsset {
                slug: "MonkeyKing".into(),
                name: "Wukong".into(),
                title: String::new(),
                abilities: Default::default(),
            },
        );
        let assets = Assets {
            champs: Some(champs),
            ..Assets::default()
        };
        assert_eq!(champ_id(&assets, "Wukong"), Some(62));
        assert_eq!(champ_id(&assets, "monkey king"), Some(62));
        assert_eq!(champ_id(&assets, "Ahri"), None);
    }
}
