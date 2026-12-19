//! The live board as one state: the customize state, the card contents, the
//! runtime hosts of the running game, the Mayhem card with the augment
//! selection it reads, and the lifecycle writes of the `live` listener. Every
//! method is one function or listener of ui/main.js; the order of the calls
//! inside a method is the order of the old code.

use serde_json::{json, Value};

use crate::assets_url::{Assets, ChampionAsset};
use crate::build::progress_counts;
use crate::draft_board::{self, DraftSession, LiveSignal};
use crate::i18n::{t, Lang};
use crate::items::{ItemContext, ItemDb};
use crate::js_value::truthy_opt;
use crate::overlay::augments::Controller;
use crate::overlay::next_buy::{active_build, flex_target, manual_mode, resolve_target};
use crate::prefs::{keys, Mutation, PrefStore};
use crate::rec_model::{
    browse_context, item_context, matchups_view_for_role, runes_view, MatchupsView, RenderCtx,
};
use crate::shell::Mode;

use super::aram::{aram_view, AramView};
use super::dashboard::{Actions, Dashboard, Focus, Rect, CARDS, MAYHEM_CARD};
use super::facts::{team_facts, TeamFacts};
use super::mayhem::{self, MarkedPick, MayhemView, OfferInputs, OfferState, Shown};
use super::next_buy::{update_gold_target, GoldInputs, NextBuyView};
use super::panel::{self, PanelView, SkillsHost, SourceBar};

/// Dynamic buy evidence expires after five seconds without a fresh snapshot.
const BUY_EVIDENCE_TTL_MS: f64 = 5_000.0;

/// What a board call reads from the page around it.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub assets: &'a Assets,
    /// `LolData.items`; `None` until the item table loaded.
    pub db: Option<&'a ItemDb>,
    pub lang: Lang,
    /// `currentMode()`: the mode chip of the window.
    pub mode: Mode,
    /// `recPos`, `recRegion()`, `recTier()`.
    pub rec_pos: &'a str,
    pub region: &'a str,
    pub tier: &'a str,
    /// `liveTabVisible()`: the document shows and the live tab is active.
    pub live_tab_visible: bool,
    /// The live tab is the active tab (the customize button opens it).
    pub live_tab_active: bool,
    /// The Champions tab: `lastRec`, `recChampId`, `lastSyn`.
    pub browse_rec: Option<&'a Value>,
    pub browse_champion: Option<i64>,
    pub browse_syn: Option<&'a Value>,
    /// `buildsScopeChampId()` of the Builds tab.
    pub builds_champion: Option<i64>,
    /// `performance.now()` and `Date.now() / 1000`.
    pub perf_ms: f64,
    pub wall_s: f64,
}

impl Env<'_> {
    /// `buildsDataContext()`.
    fn builds_context(&self) -> ItemContext {
        item_context(&browse_context(
            self.builds_champion,
            self.mode,
            self.rec_pos,
            self.region,
            self.tier,
            self.assets.asset_version(),
        ))
    }

    /// `activeMatchContext || buildsDataContext()` for the item rules.
    fn item_rules(&self, session: &DraftSession) -> ItemContext {
        session
            .effective_context()
            .map(|context| context.item_context())
            .unwrap_or_else(|| self.builds_context())
    }

    fn champion(&self, id: Option<i64>) -> Option<ChampionAsset> {
        self.assets.champs.as_ref()?.get(&id?).cloned()
    }

    /// The render context of this page, over the loaded item table or the
    /// empty fallback the caller keeps for the not-yet-loaded state.
    fn render_ctx<'s>(&'s self, empty_db: &'s ItemDb) -> RenderCtx<'s> {
        let db: Option<&'s ItemDb> = self.db;
        RenderCtx {
            assets: self.assets,
            db: db.unwrap_or(empty_db),
            lang: self.lang,
            mode: self.mode,
            rec_pos: self.rec_pos,
        }
    }
}

/// A side effect of a board call outside its own state.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// `log(...)`.
    Log(String),
    Focus(Focus),
    /// A toast was shown: its five-second timer starts.
    Toast,
    /// `switchTab(name)` asked by the board (the empty hint's buttons, the
    /// customize button).
    OpenTab(&'static str),
}

/// What one board call did: the storage writes in order and the effects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub mutations: Vec<Mutation>,
    pub effects: Vec<Effect>,
}

impl Outcome {
    fn log(&mut self, line: impl Into<String>) {
        self.effects.push(Effect::Log(line.into()));
    }

    fn take(&mut self, actions: Actions) {
        self.mutations.extend(actions.mutations);
        for line in actions.logs {
            self.log(line);
        }
        for focus in actions.focus {
            self.effects.push(Effect::Focus(focus));
        }
        if actions.toast {
            self.effects.push(Effect::Toast);
        }
        if actions.open_live_tab {
            self.effects.push(Effect::OpenTab("live"));
        }
    }
}

/// The matchup card (`#live-matchups`) and its signature gate.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MatchupsCard {
    pub view: Option<MatchupsView>,
    sig: Option<String>,
    pub renders: u64,
}

/// The hidden runtime hosts of the next-buy card.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hosts {
    pub champ: String,
    pub time: String,
    pub gold: String,
    /// Whether the live game is currently active.
    pub live: bool,
}

/// The live board.
#[derive(Debug, Clone)]
pub struct LiveBoard {
    pub dashboard: Dashboard,
    pub panel: PanelView,
    pub matchups: MatchupsCard,
    pub next: NextBuyView,
    pub mayhem: MayhemView,
    /// Structured live facts for mode-specific surfaces.
    pub team: TeamFacts,
    pub aram: Option<AramView>,
    /// Transient offer identity and user marks; never persisted.
    pub(crate) offer_state: OfferState,
    pub(crate) marks: Vec<MarkedPick>,
    /// The live augment selection (`liveSelection`).
    pub(crate) selection: Controller,
    /// `lastAugmentPicks` and `lastObservedGameId`.
    picks: Option<Value>,
    observed_game: Option<i64>,
    /// When the selection's evidence ran out last (`expire()` emitted).
    selection_expired_at: Option<f64>,
    /// Last patch verified by an accepted augment snapshot for this match.
    verified_patch: Option<(String, String)>,
    pub hosts: Hosts,
    /// `#live-empty[hidden]`.
    pub empty_hidden: bool,
    owned: Option<Vec<i64>>,
    last_gold: Option<f64>,
    /// Monotonic receipt time of the latest live evidence used by buy hints.
    live_received_ms: Option<f64>,
    /// `hotkeyTargetActive`: the manual target came from a build hotkey.
    pub(crate) hotkey_target_active: bool,
    /// How often `renderLivePanel` and `renderLiveMayhem` were called.
    pub panel_calls: u64,
    pub mayhem_calls: u64,
}

impl Default for LiveBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveBoard {
    pub fn new() -> Self {
        let dash = "\u{2013}".to_owned();
        Self {
            dashboard: Dashboard::new(),
            panel: PanelView::default(),
            matchups: MatchupsCard::default(),
            next: NextBuyView::default(),
            mayhem: MayhemView::default(),
            team: TeamFacts::default(),
            aram: None,
            offer_state: OfferState::default(),
            marks: Vec::new(),
            selection: Controller::new(true),
            picks: None,
            observed_game: None,
            selection_expired_at: None,
            verified_patch: None,
            hosts: Hosts {
                champ: dash.clone(),
                time: dash.clone(),
                gold: dash,
                live: false,
            },
            empty_hidden: false,
            owned: None,
            last_gold: None,
            live_received_ms: None,
            hotkey_target_active: false,
            panel_calls: 0,
            mayhem_calls: 0,
        }
    }

    /// The start of the page: the live augment selection draws the Mayhem
    /// card once when it subscribes (`liveSelection.onChange`), then
    /// `setupDashboard()` applies the stored layout.
    pub fn setup(&mut self, store: &mut PrefStore, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        self.render_mayhem(store, None, env, &mut out);
        out.mutations.extend(self.dashboard.setup(store, env.lang));
        out
    }

    fn set_runtime(&mut self, store: &mut PrefStore, id: &str, visible: bool, out: &mut Outcome) {
        self.dashboard
            .set_runtime(store, id, visible, &mut out.mutations);
    }

    /// `syncDraftBoardVisibility()`: the no-game hint yields to a visible
    /// draft board.
    pub fn sync_draft(&mut self, draft_visible: bool) {
        if draft_visible {
            self.empty_hidden = true;
        }
    }

    // ---- the live recommendation --------------------------------------------------------

    /// The renderers of the live recommendation the session asks for.
    pub fn apply_signals(
        &mut self,
        signals: &[LiveSignal],
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
        out: &mut Outcome,
    ) {
        for signal in signals {
            match signal {
                LiveSignal::Clear => {
                    // Champion tiers have their own source and may arrive before the build.
                    self.panel.augments.clear();
                    self.panel.augments_hidden = true;
                    self.panel.augment_state = None;
                    self.clear_recommendations(store, session, out);
                }
                LiveSignal::Unavailable => {
                    self.clear_recommendations(store, session, out);
                    self.panel.meta = t("rec.liveUnavailable", env.lang).into_owned();
                }
                LiveSignal::Panel => self.render_panel(store, session, env, None, None, out),
                LiveSignal::Matchups => self.render_matchups(store, session, env, out),
                LiveSignal::AugmentReset { hide } => {
                    self.picks = None;
                    self.observed_game = None;
                    self.marks.clear();
                    self.mayhem.marks.clear();
                    self.verified_patch = None;
                    if *hide {
                        self.set_runtime(store, MAYHEM_CARD, false, out);
                    }
                }
            }
        }
    }

    /// `clearLiveRecommendations()` (the live board's part).
    fn clear_recommendations(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        out: &mut Outcome,
    ) {
        for id in [
            "live-runes-card",
            "live-spells-card",
            "live-skills-card",
            "live-matchups",
        ] {
            self.set_runtime(store, id, false, out);
        }
        self.panel.variants_hidden = true;
        self.panel.items.clear();
        self.panel.variants.clear();
        self.panel.meta.clear();
        // The session dropped this recommendation. A click before the next
        // answer must not save the previous build.
        self.panel.rec = None;
        self.panel.champion = None;
        self.panel.arena_decision = None;
        self.panel.status = None;
        self.panel.power.clear();
        self.panel.power_meta.clear();
        self.sync_cards(store, session, out);
    }

    /// The Champions tab finished a recommendation (`renderRecommendations`
    /// then `renderLivePanel(rec, champ)`).
    pub fn browse_rendered(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        // renderRecommendations ends with applyElementVisibility.
        self.render_matchups(store, session, env, &mut out);
        self.render_panel(
            store,
            session,
            env,
            env.browse_rec,
            env.browse_champion,
            &mut out,
        );
        out
    }

    /// `renderLivePanel(rec, champ)`.
    fn render_panel(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
        rec: Option<&Value>,
        champion: Option<i64>,
        out: &mut Outcome,
    ) {
        self.panel_calls += 1;
        let (rec, champ) = match session.context() {
            Some(context) => {
                let Some(rec) = session.live_recommendation() else {
                    self.clear_recommendations(store, session, out);
                    return;
                };
                if !draft_board::recommendation_matches(rec, context) {
                    self.clear_recommendations(store, session, out);
                    return;
                }
                let Some(champ) = env.champion(context.champion_id()) else {
                    self.clear_recommendations(store, session, out);
                    return;
                };
                (rec.clone(), (context.champion_id(), champ))
            }
            None => {
                let (Some(rec), Some(champ)) = (rec, env.champion(champion)) else {
                    return;
                };
                (rec.clone(), (champion, champ))
            }
        };
        self.panel.renders += 1;
        self.panel.rec = Some(rec.clone());
        self.panel.champion = champ.0;
        self.panel.arena_decision = None;
        let champ = champ.1;
        let lang = env.lang;
        // `activeMatchContext || browseDataContext(rec.championId ?? recChampId)`.
        let (mode, champion_id) = match session.context() {
            Some(context) => (context.mode().to_owned(), context.champion_id()),
            None => {
                let id = rec
                    .get("championId")
                    .filter(|id| !id.is_null())
                    .and_then(Value::as_i64)
                    .or(env.browse_champion);
                (env.mode.as_str().to_uppercase(), id)
            }
        };
        let builds: Option<Value> = store.get_json(keys::BUILDS_V2);
        let favourite = panel::favorite_build(builds.as_ref(), champion_id);
        let pro = favourite.as_ref().and_then(|(build, _)| {
            build
                .get("pro")
                .filter(|pro| truthy_opt(Some(pro)))
                .cloned()
        });
        let has_pro = mode == "RIFT" && pro.is_some();
        let fav_name = favourite
            .as_ref()
            .and_then(|(build, _)| build.get("name"))
            .map(|name| match name {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default();
        if has_pro {
            if self.panel.live_source != "rec" && self.panel.live_source != "fav" {
                self.panel.live_source = "fav".to_owned();
            }
            let current = self.panel.live_source.clone();
            self.panel.source_renders += 1;
            self.panel.source = SourceBar {
                hidden: false,
                buttons: vec![
                    (
                        "rec".to_owned(),
                        t("rec.recommendation", lang).into_owned(),
                        current == "rec",
                    ),
                    (
                        "fav".to_owned(),
                        format!("\u{2605} {fav_name}"),
                        current == "fav",
                    ),
                ],
            };
        } else {
            self.panel.source.hidden = true;
            self.panel.live_source = "rec".to_owned();
        }
        let use_pro = has_pro && self.panel.live_source == "fav";
        let effective = match (&pro, use_pro) {
            (Some(pro), true) => panel::rec_from_pro(pro),
            _ => rec.clone(),
        };
        self.panel.meta = if use_pro {
            format!("\u{2605} {fav_name}")
        } else {
            panel::meta_line(&champ, &rec)
        };

        if mode != "RIFT" {
            self.set_runtime(store, "live-runes-card", false, out);
        } else {
            self.panel.runes = runes_view(env.assets, &effective, lang);
            self.panel.runes_renders += 1;
            let has_pages = effective
                .get("runePages")
                .and_then(Value::as_array)
                .is_some_and(|pages| !pages.is_empty());
            self.set_runtime(store, "live-runes-card", has_pages, out);
        }
        self.panel.skills = panel::skills_host(env.assets, &effective, &champ, lang);
        self.panel.spells = panel::spell_combos(env.assets, &effective, lang, mode == "RIFT");

        if mode == "RIFT" {
            (self.panel.power_meta, self.panel.power) =
                panel::power_spikes(env.assets, env.db, &effective, lang);
        } else {
            self.panel.power_meta.clear();
            self.panel.power.clear();
        }

        let empty_db = ItemDb::default();
        let ctx = env.render_ctx(&empty_db);
        self.panel.items = panel::item_groups(&ctx, &effective);
        self.panel.status = Some(panel::data_status(&effective, lang));
        self.render_variants(&ctx, &effective);
        self.render_matchups(store, session, env, out);
        let can_save = !use_pro
            && effective
                .get("core")
                .and_then(Value::as_array)
                .is_some_and(|core| !core.is_empty());
        self.panel.save_hidden = !can_save;
        self.update_gold(store, session, env);
        self.sync_cards(store, session, out);
    }

    /// The Arena decision from the inputs as they stand now: the accepted
    /// recommendation, the owned items, the next-buy target, the observed
    /// offer and the marks. It runs after every change of one of them, and
    /// it is empty outside a running Arena game.
    fn render_arena(&mut self, store: &PrefStore, session: &DraftSession, env: &Env) {
        let arena = session.in_game()
            && session
                .context()
                .is_some_and(|context| context.mode() == "ARENA");
        // The decision is built on the provider's Arena picks; without them
        // the generic item rows stay the Arena fallback and nothing is decided.
        let Some(rec) = self
            .panel
            .rec
            .as_ref()
            .filter(|rec| arena && rec.get("arenaBuild").is_some_and(Value::is_object))
        else {
            self.panel.arena_decision = None;
            return;
        };
        let live = session.live();
        let rules = env.item_rules(session);
        let skips: Vec<i64> = store.get_json(keys::SKIPS_V1).unwrap_or_default();
        // Match the same game and champion identity that gates Mayhem offers;
        // marks and the snapshot patch must never leak across match sessions.
        let match_session = live.and_then(|live| {
            let game_id = live.get("gameId")?.as_i64().filter(|id| *id > 0)?;
            let champion = rules.champion_id?;
            Some(format!("{game_id}:{champion}"))
        });
        let matches_session = |session: &str| Some(session) == match_session.as_deref();
        self.marks
            .retain(|pick| matches_session(&pick.key.match_session));
        if self
            .verified_patch
            .as_ref()
            .is_some_and(|(session, _)| !matches_session(session))
        {
            self.verified_patch = None;
        }
        let live_patch = live
            .and_then(|live| live["gamePatch"].as_str())
            .map(str::to_owned);
        let snapshot = self.selection.get(env.perf_ms);
        let patch = live_patch
            .or_else(|| {
                let snapshot = snapshot.as_ref()?;
                if snapshot["mode"] != "arena"
                    || snapshot["championId"].as_i64() != rules.champion_id
                    || snapshot["matchSessionId"].as_str()? != match_session.as_deref()?
                {
                    return None;
                }
                let patch = snapshot["gamePatch"].as_str()?.to_owned();
                self.verified_patch = Some((match_session.clone()?, patch.clone()));
                Some(patch)
            })
            .or_else(|| {
                self.verified_patch
                    .as_ref()
                    .filter(|(session, _)| matches_session(session))
                    .map(|(_, patch)| patch.clone())
            });
        // Arena offers no pro-build source, so the session's recommendation
        // is the one the panel shows.
        self.panel.arena_decision = Some(super::arena::decide(&super::arena::ArenaInputs {
            rec,
            db: env.db,
            rules: &rules,
            patch: patch.as_deref(),
            inventory: self.owned.as_deref(),
            ranks: live.and_then(super::arena::ranks),
            own_target: self.next.target_id,
            skips: &skips,
            offer: self.mayhem.offer.as_ref(),
            marks: &self.marks,
        }));
    }

    /// Absolute monotonic deadline at which buy evidence should be retired.
    pub fn buy_due(&self) -> Option<f64> {
        self.live_received_ms
            .filter(|received| received.is_finite())
            .map(|received| received + BUY_EVIDENCE_TTL_MS)
    }

    /// Retire situational evidence once its fixed TTL has elapsed. The primary
    /// target remains intact; only facts derived from the old snapshot vanish.
    pub fn buy_evidence_tick(&mut self, now_ms: f64) {
        let Some(due) = self.buy_due() else {
            return;
        };
        if now_ms.is_finite() && now_ms >= due {
            self.next.alternatives.clear();
            self.next.stale = true;
            self.live_received_ms = None;
        }
    }

    /// Recompute runtime card visibility after data or tier responses arrive.
    pub fn sync_cards(&mut self, store: &mut PrefStore, session: &DraftSession, out: &mut Outcome) {
        self.sync_card_visibility(store, session, out);
        self.sync_empty(session);
    }

    /// The no-game hint yields to a running game, a visible board and a
    /// visible draft; after a game it returns once no card remains.
    fn sync_empty(&mut self, session: &DraftSession) {
        self.empty_hidden = self.hosts.live || !self.dashboard.board_hidden || session.visible();
    }

    /// The runtime visibility of the cards the recommendation fills.
    fn sync_card_visibility(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        out: &mut Outcome,
    ) {
        self.panel.alt_owned = self.hosts.live
            && self.panel.rec.is_some()
            && session
                .context()
                .is_some_and(|context| matches!(context.mode(), "ARAM" | "MAYHEM" | "ARENA"));
        let show_main = self.panel.rec.is_some() && !self.panel.alt_owned;
        let skills = show_main && matches!(self.panel.skills, SkillsHost::Grid(_));
        let spells = show_main && !self.panel.spells.is_empty();
        self.set_runtime(store, "live-skills-card", skills, out);
        self.set_runtime(store, "live-spells-card", spells, out);
        let has_options = !self.panel.variants_hidden || !self.panel.augments_hidden;
        let visible = self.hosts.live
            || !self.panel.power.is_empty()
            || (!self.panel.alt_owned && has_options);
        self.set_runtime(store, "live-card", visible, out);
    }

    /// `renderLiveBuildVariants(rec)`.
    fn render_variants(&mut self, ctx: &RenderCtx<'_>, rec: &Value) {
        self.panel.variants_renders += 1;
        match panel::live_variants(ctx, rec) {
            Some(cards) => {
                self.panel.variants = cards;
                self.panel.variants_hidden = false;
            }
            None => {
                self.panel.variants.clear();
                self.panel.variants_hidden = true;
            }
        }
    }

    /// A click on the source switch (`liveSource = id`): the panel renders
    /// again from the Champions tab's recommendation, or the one it showed.
    pub fn choose_source(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
        id: &str,
    ) -> Outcome {
        let mut out = Outcome::default();
        self.panel.live_source = id.to_owned();
        let rec = env.browse_rec.cloned().or_else(|| self.panel.rec.clone());
        let champion = if env.browse_rec.is_some() {
            env.browse_champion
        } else {
            self.panel.champion
        };
        self.render_panel(store, session, env, rec.as_ref(), champion, &mut out);
        out
    }

    /// A tab of the rune pages: the page is built anew.
    pub fn show_rune_page(&mut self, env: &Env, index: usize) {
        self.panel.runes.show(env.assets, index);
    }

    // ---- the matchups -------------------------------------------------------------------

    /// `renderLiveMatchups()`.
    fn render_matchups(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
        out: &mut Outcome,
    ) {
        let context = session.context();
        let draft_open = !session.enemies().is_empty();
        let syn = if context.is_some() {
            session.live_synergies()
        } else {
            env.browse_syn
        };
        let element_on =
            crate::rec_model::element_on(store.get(&crate::rec_model::element_key("matchups")));
        let gated = context.is_some_and(|context| context.mode() != "RIFT")
            || (!session.in_game() && !draft_open)
            || syn.is_none()
            || !element_on;
        let Some(syn) = syn.filter(|_| !gated) else {
            self.set_runtime(store, "live-matchups", false, out);
            self.matchups.sig = None;
            return;
        };
        let role: Option<String> = context.and_then(|context| {
            context
                .role()
                .map(str::to_owned)
                .or_else(|| session.live_rec_position())
        });
        let sig = json!([syn, role, env.lang.code(), env.tier]).to_string();
        if self.matchups.sig.as_deref() == Some(sig.as_str()) {
            return;
        }
        self.matchups.sig = Some(sig);
        let view = matchups_view_for_role(
            syn,
            role.as_deref(),
            env.rec_pos,
            env.browse_rec,
            env.tier,
            env.assets,
            env.lang,
        );
        let has_data = view.have_data;
        self.matchups.view = Some(view);
        self.matchups.renders += 1;
        self.set_runtime(store, "live-matchups", has_data, out);
    }

    /// The game's language changed (`locale`): the matchup labels draw anew.
    pub fn locale_changed(&mut self) {
        self.matchups.sig = None;
    }

    // ---- the next buy -------------------------------------------------------------------

    /// `updateGoldTarget(lastGold)` after a stored build replaces the target.
    pub fn refresh_gold(&mut self, store: &PrefStore, session: &DraftSession, env: &Env) {
        self.update_gold(store, session, env);
    }

    /// `updateGoldTarget(lastGold)`.
    fn update_gold(&mut self, store: &PrefStore, session: &DraftSession, env: &Env) {
        let live_name = session.was_in_game().then_some(self.hosts.champ.as_str());
        let rules = env.item_rules(session);
        let input = GoldInputs {
            assets: env.assets,
            db: env.db,
            lang: env.lang,
            live_champion: live_name,
            context: &rules,
            owned: self.owned.as_deref(),
            gold: self.last_gold,
            live: session.live().filter(|_| self.hosts.live),
            rec: session.live_recommendation().filter(|rec| {
                session
                    .context()
                    .is_some_and(|context| draft_board::recommendation_matches(rec, context))
            }),
            team: &self.team,
        };
        update_gold_target(&mut self.next, store, &input);
        self.next.spike_remaining = self
            .owned
            .as_deref()
            .filter(|_| self.hosts.live && !self.panel.power.is_empty())
            .and_then(|owned| {
                self.panel.power.iter().try_fold(0usize, |count, row| {
                    Some(count + usize::from(!owned.contains(&row.id?)))
                })
            });
        // The Arena decision reads the target, the inventory and the skips
        // this pass just settled.
        self.render_arena(store, session, env);
    }

    /// "Have it" (`#next-skip`): the manual target is done, or every open
    /// step up to the next whole item is skipped.
    pub fn next_skip(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        let Some(db) = env.db else {
            return out;
        };
        if manual_mode(store) {
            let Some(manual) = flex_target(store) else {
                return out;
            };
            out.mutations.extend(back_to_build_order(store));
            out.log(format!("Ziel erledigt: {}", item_name(db, manual)));
        } else {
            let live_name = session.was_in_game().then(|| self.hosts.champ.clone());
            let rules = env.item_rules(session);
            let build = active_build(db, store, live_name.as_deref(), &rules);
            let Some(owned) = self.owned.as_deref() else {
                return out;
            };
            let Some(target) = resolve_target(db, store, &build, owned, &rules) else {
                return out;
            };
            // One read and one write for the whole prefix. Writing the list
            // once per entry kept every intermediate list in the pending
            // writes, which grows with the square of the build's length.
            let mut skips = super::dashboard::read_json(store, keys::SKIPS_V1, &mut out.mutations)
                .and_then(|value| value.as_array().cloned())
                .unwrap_or_default();
            for id in &build {
                skips.push(json!(id));
                if *id == target {
                    break;
                }
            }
            out.mutations
                .extend(store.set_item(keys::SKIPS_V1, &Value::Array(skips).to_string()));
            out.log(format!("Ziel erledigt: {}", item_name(db, target)));
        }
        self.update_gold(store, session, env);
        out
    }

    // ---- the Mayhem card ----------------------------------------------------------------

    /// `renderLiveMayhem(p)`.
    fn render_mayhem(
        &mut self,
        store: &mut PrefStore,
        live: Option<&Value>,
        env: &Env,
        out: &mut Outcome,
    ) {
        self.mayhem_calls += 1;
        let enabled = store.get(keys::MAYHEM_TIER_V1) == Some("1");
        if !enabled {
            self.offer_state.reset(&mut self.mayhem, &mut self.marks);
            self.verified_patch = None;
        }
        let shown = match live.filter(|live| truthy_opt(live.get("inGame"))) {
            None => match self.picks.as_ref() {
                Some(picks) => {
                    mayhem::picked(&mut self.mayhem, picks, self.observed_game, env.lang)
                }
                None => Shown::Hidden,
            },
            Some(live) => {
                let input = OfferInputs {
                    assets: env.assets,
                    db: env.db,
                    marks: &self.marks,
                    selection: &self.selection,
                    now_ms: env.perf_ms,
                    wall_now_s: env.wall_s,
                    enabled,
                    lang: env.lang,
                };
                mayhem::offer(&mut self.mayhem, live, &input)
            }
        };
        if let Some(offer) = self.mayhem.offer.as_ref() {
            self.offer_state.sync_offer(offer, env.perf_ms);
            self.mayhem.spotlight_epoch = self.offer_state.epoch();
            self.mayhem.marks = self.marks.clone();
        }
        match shown {
            Shown::Visible => self.set_runtime(store, MAYHEM_CARD, true, out),
            Shown::Hidden => {
                // Visibility and rows are one decision. A closed or foreign
                // offer must not leave its previous augment list available to
                // the alternate surface after the card is hidden.
                mayhem::clear(&mut self.mayhem);
                self.set_runtime(store, MAYHEM_CARD, false, out);
            }
            Shown::Keep => {}
        }
    }

    pub fn mark_pick(
        &mut self,
        store: &PrefStore,
        session: &DraftSession,
        env: &Env,
        slot: u8,
        offer_revision: u64,
    ) -> bool {
        let changed =
            self.offer_state
                .mark_pick(&self.mayhem, &mut self.marks, slot, offer_revision);
        if changed {
            self.mayhem.marks = self.marks.clone();
            self.render_arena(store, session, env);
        }
        changed
    }

    pub fn unmark_pick(
        &mut self,
        store: &PrefStore,
        session: &DraftSession,
        env: &Env,
        key: &mayhem::OfferKey,
    ) -> bool {
        let changed = self.offer_state.unmark_pick(&mut self.marks, key);
        if changed {
            self.mayhem.marks = self.marks.clone();
            self.render_arena(store, session, env);
        }
        changed
    }

    /// An `augment-selection` snapshot (`liveSelection.accept`): an accepted
    /// one renders the card again.
    pub fn selection_snapshot(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
        value: &Value,
        transport_age_ms: f64,
    ) -> Outcome {
        let mut out = Outcome::default();
        if self.selection.accept(value, env.perf_ms, transport_age_ms) {
            self.selection_expired_at = None;
            if let Some(match_session) = value.get("matchSessionId").and_then(Value::as_str) {
                if self
                    .verified_patch
                    .as_ref()
                    .is_some_and(|(cached, _)| cached != match_session)
                {
                    self.verified_patch = None;
                }
            }
            self.render_mayhem(store, session.live(), env, &mut out);
            self.render_arena(store, session, env);
        }
        out
    }

    /// When the selection's timer fires: the evidence of the cards on screen
    /// runs out. `None` when no timer runs or it already fired.
    pub fn selection_due(&self) -> Option<f64> {
        let due = self.selection.expiry()?;
        (self
            .selection_expired_at
            .is_none_or(|expired| due > expired))
        .then_some(due)
    }

    /// The selection's timer fired at `env.perf_ms`: the card renders again.
    pub fn selection_expired(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        let Some(due) = self.selection_due().filter(|due| *due <= env.perf_ms) else {
            return out;
        };
        self.selection_expired_at = Some(due);
        self.render_mayhem(store, session.live(), env, &mut out);
        self.render_arena(store, session, env);
        out
    }

    /// An `augment-picks` event of the game the board observed.
    pub fn augment_picks(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
        payload: &Value,
    ) -> Outcome {
        let mut out = Outcome::default();
        // A payload of another game is dropped (`ui/main.js`): the listener
        // returns before it replaces the picks of the game the board observed.
        if !mayhem::same_game(payload, self.observed_game) {
            return out;
        }
        self.picks = Some(payload.clone());
        self.render_mayhem(store, session.live(), env, &mut out);
        // After a game the picks card can be the only card on the board; the
        // no-game hint yields to it instead of standing beside it.
        self.sync_empty(session);
        out
    }

    // ---- the tab and the language -------------------------------------------------------

    /// `switchTab("live")` and the document showing again on the live tab:
    /// the skipped ticks catch up.
    pub fn live_tab_shown(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        self.render_mayhem(store, session.live(), env, &mut out);
        self.render_arena(store, session, env);
        self.render_matchups(store, session, env, &mut out);
        out
    }

    /// `switchTab(name)` to another tab: the edit mode ends.
    pub fn live_tab_left(&mut self, store: &mut PrefStore) -> Outcome {
        Outcome {
            mutations: self.dashboard.left_live_tab(store),
            effects: Vec::new(),
        }
    }

    /// The parts of `onI18nApply` that draw the live board anew.
    pub fn language_changed(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        // The customize drawer's widget titles are language-dependent and are
        // built once by `setup`; retitle them so a live switch does not leave
        // the build language behind.
        self.dashboard.relabel(env.lang);
        // applyElementVisibility() lets the live matchups follow. The
        // signature gate makes further calls in this pass no-ops, so the
        // matchups render exactly once here.
        self.render_matchups(store, session, env, &mut out);
        // Rebuild variants from the same recommendation as the live item
        // groups. A browse recommendation can belong to another champion or
        // mode after a Live → Builds → Live round-trip and must not overwrite
        // the active match's sequence.
        let rec = session
            .context()
            .and_then(|_| session.live_recommendation())
            .or_else(|| {
                session
                    .context()
                    .is_none()
                    .then_some(env.browse_rec)
                    .flatten()
            });
        if let Some(rec) = rec {
            let empty_db = ItemDb::default();
            let ctx = env.render_ctx(&empty_db);
            self.render_variants(&ctx, rec);
        } else {
            self.panel.variants.clear();
            self.panel.variants_hidden = true;
        }
        // The global data status is language-dependent text; it follows the
        // switch from the same effective recommendation the panel rendered.
        if let Some(rec) = self.panel.rec.as_ref() {
            let effective = self.effective_rec(store, rec);
            self.panel.status = Some(panel::data_status(&effective, env.lang));
        }
        // A language switch redraws texts. The no-game hint keeps the state
        // the last game or recommendation event left, also in edit mode.
        self.sync_card_visibility(store, session, &mut out);
        self.render_mayhem(store, session.live(), env, &mut out);
        out
    }

    /// The recommendation the panel shows: the favourite's pro build when the
    /// source bar offers it and it is chosen, otherwise `rec` itself.
    fn effective_rec(&self, store: &PrefStore, rec: &Value) -> Value {
        if self.panel.source.hidden || self.panel.live_source != "fav" {
            return rec.clone();
        }
        let builds: Option<Value> = store.get_json(keys::BUILDS_V2);
        panel::favorite_build(builds.as_ref(), self.panel.champion)
            .and_then(|(build, _)| {
                build
                    .get("pro")
                    .filter(|pro| truthy_opt(Some(pro)))
                    .cloned()
            })
            .map_or_else(|| rec.clone(), |pro| panel::rec_from_pro(&pro))
    }

    /// The Champions tab drew its synergies (`renderSynergies`), or one of
    /// its element switches changed (`applyElementVisibility`).
    pub fn matchups_input_changed(
        &mut self,
        store: &mut PrefStore,
        session: &DraftSession,
        env: &Env,
    ) -> Outcome {
        let mut out = Outcome::default();
        self.render_matchups(store, session, env, &mut out);
        out
    }

    // ---- customize ----------------------------------------------------------------------

    pub fn toggle_customize(&mut self, store: &mut PrefStore, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        let actions = self.dashboard.toggle(store, env.lang, env.live_tab_active);
        out.take(actions);
        out
    }

    pub fn close_drawer(&mut self, store: &mut PrefStore) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.close(store, Focus::Restore));
        out
    }

    /// Escape inside the drawer (its own handler) or anywhere else (the
    /// document's handler).
    pub fn escape(&mut self, store: &mut PrefStore, inside_drawer: bool) -> Outcome {
        let mut out = Outcome::default();
        if inside_drawer {
            out.take(self.dashboard.escape_in_drawer(store));
        } else {
            out.take(self.dashboard.escape_in_document(store));
        }
        out
    }

    pub fn hide_card(&mut self, store: &mut PrefStore, env: &Env, id: &str) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.hide_card(store, id, env.lang));
        out
    }

    pub fn restore_card(&mut self, store: &mut PrefStore, env: &Env, id: &str) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.restore_card(store, id, env.lang));
        out
    }

    pub fn move_card(&mut self, store: &mut PrefStore, id: &str, dir: i64) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.move_card(store, id, dir));
        out
    }

    pub fn drag_start(&mut self, id: &str, x: f64, y: f64) -> bool {
        self.dashboard.drag_start(id, x, y)
    }

    pub fn drag_move(&mut self, x: f64, y: f64, rects: &std::collections::BTreeMap<String, Rect>) {
        self.dashboard.drag_move(x, y, rects);
    }

    pub fn drag_end(&mut self, store: &mut PrefStore) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.drag_end(store));
        out
    }

    pub fn undo(&mut self, store: &mut PrefStore, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.undo_clicked(store, env.lang));
        out
    }

    pub fn reset_layout(&mut self, store: &mut PrefStore, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        out.take(self.dashboard.reset(store, env.lang));
        out
    }

    pub fn toast_expired(&mut self, generation: u64) {
        self.dashboard.toast_expired(generation);
    }
}

/// What one `live` event did to the session and the board.
#[derive(Debug, Default)]
pub struct LiveEvent {
    /// The session's part: its requests, logs and effects. The switch to the
    /// live tab at the start of a game is reported in `switched` instead.
    pub draft: draft_board::Outcome,
    pub board: Outcome,
    /// The game started: the live tab became the active tab (its catch-up
    /// already ran).
    pub switched: bool,
    /// The snapshot moved something a reader of the board paints: hosts,
    /// owned items, gold, a card's visibility, the no-game hint, a rebuilt
    /// panel, a matchup signature or the Mayhem list. A tick that only
    /// advances a diagnostic counter leaves this false.
    pub board_changed: bool,
}

/// The whole `live` listener of ui/main.js over the session and the board.
pub fn live_event(
    session: &mut DraftSession,
    board: &mut LiveBoard,
    store: &mut PrefStore,
    payload: &Value,
    draft_env: &draft_board::Env,
    env: &Env,
) -> LiveEvent {
    let mut event = LiveEvent::default();
    let before = TickStamp::of(board);
    let in_game = truthy_opt(payload.get("inGame"));
    // `lastLive = p`, and the banner of the snapshot. A running game's banner
    // is refreshed by its match context below.
    if in_game {
        session.keep_live(payload);
        board.hosts.live = true;
        board.live_received_ms = Some(env.perf_ms);
        // A new accepted snapshot is the only event that can make buy
        // evidence current again after its TTL elapsed.
        board.next.stale = false;
    } else {
        session.live_snapshot(payload, draft_env);
        board.hosts.live = false;
        board.live_received_ms = None;
    }
    if env.live_tab_visible {
        board.render_matchups(store, session, env, &mut event.board);
        board.render_mayhem(store, session.live(), env, &mut event.board);
    }
    if in_game {
        let start = session.live_start();
        let started = start.effects.contains(&draft_board::Effect::SwitchToLive);
        for effect in start.effects {
            if effect != draft_board::Effect::SwitchToLive {
                event.draft.effects.push(effect);
            }
        }
        if started {
            board.picks = None;
            board.observed_game = None;
            // Skips and dismissed augments apply per match.
            event
                .board
                .mutations
                .extend(store.remove_item(keys::SKIPS_V1));
            // `switchTab("live")` catches the tab up at once.
            event.switched = true;
            let shown = Env {
                live_tab_active: true,
                ..*env
            };
            let caught = board.live_tab_shown(store, session, &shown);
            event.board.mutations.extend(caught.mutations);
            event.board.effects.extend(caught.effects);
        }
        let context = session.live_context(payload, draft_env);
        board.apply_signals(&context.live, store, session, env, &mut event.board);
        event.draft.requests.extend(context.requests);
        event.draft.effects.extend(context.effects);
        if let Some(game_id) = payload.get("gameId").and_then(mayhem::exact_game_id) {
            board.observed_game = Some(game_id);
        }
        if let Some(champion) = session.context().and_then(|context| context.champion_id()) {
            let mut current = serde_json::Map::new();
            current.insert("id".to_owned(), json!(champion));
            if let Some(name) = payload.get("champion") {
                current.insert("name".to_owned(), name.clone());
            }
            event
                .board
                .mutations
                .extend(store.set_item(keys::CURRENT_CHAMP, &Value::Object(current).to_string()));
        }
        board.hosts.champ = match payload.get("champion") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
        };
        let seconds = payload
            .get("gameTime")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN);
        board.hosts.time = crate::format::fmt_time(seconds);
        board.last_gold = super::facts::gold(payload);
        board.hosts.gold = board.last_gold.map_or_else(
            || t("live.buy.goldUnknown", env.lang).into_owned(),
            |gold| format!("{} G", crate::format::js_number_string(gold.floor())),
        );
        board.owned = super::next_buy::owned_items(payload);
        board.team = team_facts(payload);
        board.aram = aram_view(payload, env.db, &board.team);
        // A manual target that was bought returns the target to the build
        // order; owning a finished item counts its recipe tree.
        if manual_mode(store) {
            if let (Some(flex), Some(db), Some(owned)) =
                (flex_target(store), env.db, board.owned.as_deref())
            {
                let counts = progress_counts(db, owned);
                if counts.get(&flex).copied().unwrap_or(0) > 0 {
                    event.board.mutations.extend(back_to_build_order(store));
                    board.hotkey_target_active = false;
                    let name = item_name(db, flex);
                    event
                        .board
                        .log(format!("{name} gekauft — zurück zur Build-Reihenfolge."));
                }
            }
        }
        // The panel signal of this tick ran before `owned` and the gold were
        // set; `update_gold` derives the Arena decision from the tick's facts.
        board.update_gold(store, session, env);
    } else {
        let ended = session.was_in_game();
        board.owned = None;
        board.last_gold = None;
        board.next.spike_remaining = None;
        board.team = TeamFacts::default();
        board.aram = None;
        board.panel.arena_decision = None;
        board.offer_state.reset(&mut board.mayhem, &mut board.marks);
        board.verified_patch = None;
        board.next.alternatives.clear();
        let end = session.live_end();
        board.apply_signals(&end.live, store, session, env, &mut event.board);
        if ended && board.hotkey_target_active {
            event.board.mutations.extend(back_to_build_order(store));
            board.hotkey_target_active = false;
        }
        event.draft.requests.extend(end.requests);
        event.draft.effects.extend(end.effects);
    }
    board.sync_cards(store, session, &mut event.board);
    event.board_changed = !before.same(board);
    event
}

/// What one `live` tick paints, taken before the tick runs. Diagnostic
/// counters (`renders`, `panel_calls`, `mayhem_calls`, icon attempts) stay
/// out: a tick that only bumps them must not wake a reader.
#[derive(PartialEq)]
struct TickStamp {
    hosts: Hosts,
    owned: Option<Vec<i64>>,
    empty_hidden: bool,
    board_hidden: bool,
    hidden: [bool; CARDS.len()],
    panel_paint: String,
    alt_owned: bool,
    matchup: Option<MatchupsView>,
    matchup_sig: Option<String>,
    next_paint: String,
    mayhem_mode: String,
    mayhem_rows: Vec<crate::live_board::MayhemRow>,
    mayhem_offer: Option<mayhem::OfferView>,
    team: TeamFacts,
    aram: Option<AramView>,
}

impl TickStamp {
    fn of(board: &LiveBoard) -> Self {
        Self {
            hosts: board.hosts.clone(),
            owned: board.owned.clone(),
            empty_hidden: board.empty_hidden,
            board_hidden: board.dashboard.board_hidden,
            hidden: CARDS.map(|id| board.dashboard.is_hidden(id)),
            panel_paint: panel_paint(&board.panel),
            alt_owned: board.panel.alt_owned,
            matchup: board.matchups.view.clone(),
            matchup_sig: board.matchups.sig.clone(),
            next_paint: next_paint(&board.next),
            mayhem_mode: board.mayhem.mode.clone(),
            mayhem_rows: board.mayhem.rows.clone(),
            mayhem_offer: board.mayhem.offer.clone(),
            team: board.team.clone(),
            aram: board.aram.clone(),
        }
    }

    fn same(&self, board: &LiveBoard) -> bool {
        *self == Self::of(board)
    }
}

/// Back to the build order: drop the manual target, then name the mode.
/// The two writes stay in this order at every call site.
fn back_to_build_order(store: &mut PrefStore) -> Vec<Mutation> {
    let mut mutations = Vec::new();
    mutations.extend(store.remove_item(keys::FLEX_TARGET_V1));
    mutations.extend(store.set_item(keys::TARGET_MODE_V1, "build"));
    mutations
}

/// The item's name as the log lines spell it; an unknown id is `undefined`,
/// as in JS.
fn item_name(db: &ItemDb, id: i64) -> String {
    db.item(id)
        .map_or_else(|| "undefined".to_owned(), |item| item.name.clone())
}

fn panel_paint(panel: &PanelView) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}",
        panel.live_source,
        panel.meta,
        panel.power_meta,
        panel.source,
        panel.runes,
        panel.skills,
        panel.spells.len(),
        panel.power,
        panel.items,
        panel.variants_hidden,
        panel.variants,
        panel.status,
        panel.save_hidden,
        panel.rec.as_ref().map(|rec| rec.get("id").cloned()),
        panel.champion,
        panel.augments_hidden,
        panel.augments,
        panel.arena_decision,
    )
}

fn next_paint(view: &NextBuyView) -> String {
    format!(
        "{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}",
        view.row_hidden,
        view.components_hidden,
        view.then_hidden,
        view.name,
        view.total,
        view.gold,
        view.progress,
        view.track,
        view.icon,
        view.icon_alt,
        view.tag,
        view.components,
        view.held,
        view.then,
        view.alternatives,
        view.inventory_unknown,
        view.spike_remaining,
        view.stale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets_url::Assets;
    use crate::draft_board::{DraftSession, Env as DraftEnv};
    use crate::i18n::Lang;
    use crate::prefs::PrefStore;
    use crate::shell::Mode;

    fn bare<'a>(assets: &'a Assets) -> (DraftEnv<'a>, Env<'a>) {
        let draft = DraftEnv {
            assets,
            lang: Lang::En,
            region: "GLOBAL",
            tier: "emerald",
            now_ms: 1_700_000_000_000.0,
            live_tab_visible: true,
            banner: crate::draft_board::BannerEnv::default(),
        };
        let env = Env {
            assets,
            db: None,
            lang: Lang::En,
            mode: Mode::Rift,
            rec_pos: "AUTO",
            region: "GLOBAL",
            tier: "emerald",
            live_tab_visible: true,
            live_tab_active: true,
            browse_rec: None,
            browse_champion: None,
            browse_syn: None,
            builds_champion: None,
            perf_ms: 0.0,
            wall_s: 1_700_000_000.0,
        };
        (draft, env)
    }

    /// The preview item table (16.18.1) carries Arena evidence for its items.
    fn arena_db() -> ItemDb {
        let rows: std::collections::BTreeMap<i64, crate::items::Item> = serde_json::from_str(
            include_str!("../../tests/fixtures/item-db-preview-16.18.1.json"),
        )
        .unwrap();
        ItemDb::from_parts(rows, std::collections::BTreeMap::new())
            .with_versions(Some("16.18.1".to_owned()), Some("16.18.1".to_owned()))
    }

    fn arena_tick(items: &[i64]) -> Value {
        json!({
            "inGame": true, "champion": "Ahri", "championId": 103, "gameId": 900021,
            "mode": "ARENA", "gameMode": "CHERRY", "queueId": 1700, "mapId": 30,
            "gamePatch": "16.24.1", "modeVariant": null, "sessionKey": "s", "contextGeneration": 1,
            "gold": 1000, "validity": {"gold": true, "abilities": true, "scores": true},
            "abilities": {"Q": 1, "W": 0, "E": 0, "R": 0, "level": 1},
            "items": items, "team": "ORDER",
            "players": [{"key": "me", "team": "ORDER", "isMe": true,
                "items": items.iter().enumerate().map(|(slot, id)| json!({"id": id, "count": 1, "slot": slot})).collect::<Vec<_>>()}]
        })
    }

    fn arena_snapshot() -> Value {
        let scenario: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/scenarios/ingame-augment-choice.json"
        ))
        .unwrap();
        let mut snapshot = scenario
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event[0] == "augment-selection")
            .unwrap()[1]
            .clone();
        snapshot["recognition"] = json!({"method":"window-capture-ocr", "matching":"exact-catalog", "catalogPatch":"16.24", "catalogLocale":"en_US"});
        snapshot["gamePatch"] = json!("16.24");
        snapshot["choices"][0]["key"] = json!("30");
        snapshot["choices"][1]["key"] = json!("9999");
        snapshot
    }

    #[test]
    fn only_a_matching_snapshot_can_supply_missing_live_patch_and_recognition_selects_the_grid() {
        let assets = crate::draft_board::script::oracle_assets();
        let (draft, env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", [(keys::MAYHEM_TIER_V1, "1")]);
        let mut live = arena_tick(&[]);
        live["mode"] = json!("MAYHEM");
        live["gameMode"] = json!("KIWI");
        live["queueId"] = json!(2400);
        live["mapId"] = json!(12);
        live["gamePatch"] = Value::Null;
        live_event(&mut session, &mut board, &mut store, &live, &draft, &env);
        let mut snapshot = arena_snapshot();
        snapshot["mode"] = json!("mayhem");
        snapshot["queueId"] = json!(2400);
        snapshot["choices"][0]["key"] = json!("1004");
        snapshot["gamePatch"] = Value::Null;
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        let offer = board.mayhem.offer.as_ref().unwrap();
        assert!(offer.enhanced && offer.slots[0].details.effect.is_none());
        assert!(offer.slots[0].details.lines.is_empty());
        assert!(board.mark_pick(&store, &session, &env, 0, 1));
        snapshot["revision"] = json!(4);
        snapshot["gamePatch"] = json!("16.24");
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        let offer = board.mayhem.offer.as_ref().unwrap();
        assert!(offer.slots[0]
            .details
            .lines
            .contains(&mayhem::AdviceLine::Risk(
                t("live.arena.synergy.backToBasics.ability", Lang::En).into_owned()
            )));
        snapshot["revision"] = json!(5);
        snapshot.as_object_mut().unwrap().remove("recognition");
        snapshot["choices"][0]["effect"] = json!({"text":"Catalog detail"});
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        let legacy = board.mayhem.offer.as_ref().unwrap();
        assert_eq!(
            legacy.slots[0].details.effect.as_deref(),
            Some("Catalog detail")
        );
        assert!(!legacy.enhanced);
        snapshot["generation"] = json!(2);
        snapshot["matchSessionId"] = json!("900020:103");
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        assert!(board.mayhem.offer.is_none() && board.mayhem.rows.is_empty());
    }

    #[test]
    fn same_offer_stream_revisions_keep_board_spotlight_and_marks() {
        let assets = crate::draft_board::script::oracle_assets();
        let (draft, env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", [(keys::MAYHEM_TIER_V1, "1")]);
        let live = arena_tick(&[]);
        live_event(&mut session, &mut board, &mut store, &live, &draft, &env);
        let first = arena_snapshot();
        board.selection_snapshot(&mut store, &session, &env, &first, 0.0);
        let epoch = board.mayhem.spotlight_epoch;
        assert!(board.mayhem.spotlight);
        let revision = first["offerRevision"].as_u64().unwrap();
        assert!(board.mark_pick(&store, &session, &env, 0, revision));
        let marks = board.marks.clone();
        let mut same = first.clone();
        same["revision"] = json!(first["revision"].as_u64().unwrap() + 1);
        same["choices"][0]["effect"] = json!({"text":"New detail"});
        board.selection_snapshot(&mut store, &session, &env, &same, 0.0);
        assert_eq!(
            board.mayhem.offer.as_ref().unwrap().slots[0]
                .details
                .effect
                .as_deref(),
            Some("New detail")
        );
        assert_eq!(board.mayhem.spotlight_epoch, epoch);
        assert_eq!(board.marks, marks);
        assert_eq!(board.mayhem.marks, marks);
        assert!(board.mark_pick(&store, &session, &env, 1, revision));
        assert_eq!(board.mayhem.marks[0].id, 9999);
        let mut rerolled = same;
        rerolled["revision"] = json!(rerolled["revision"].as_u64().unwrap() + 1);
        rerolled["offerRevision"] = json!(revision + 1);
        rerolled["choices"][0]["key"] = json!("19");
        board.selection_snapshot(&mut store, &session, &env, &rerolled, 0.0);
        assert_eq!(board.mayhem.spotlight_epoch, epoch + 1);
        assert_eq!(
            board.mayhem.offer.as_ref().unwrap().offer_revision,
            revision + 1
        );
    }

    #[test]
    fn reset_clears_previous_marks_but_keeps_matching_offer_view() {
        let assets = crate::draft_board::script::oracle_assets();
        let (draft, env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", [(keys::MAYHEM_TIER_V1, "1")]);
        let mut old = arena_tick(&[]);
        old["gameId"] = json!(900020);
        live_event(&mut session, &mut board, &mut store, &old, &draft, &env);
        let mut previous = arena_snapshot();
        previous["matchSessionId"] = json!("900020:103");
        board.selection_snapshot(&mut store, &session, &env, &previous, 0.0);
        assert!(board.mark_pick(&store, &session, &env, 0, 1));
        let mut current = arena_snapshot();
        current["generation"] = json!(2);
        current["offerId"] = json!("2:1");
        board.selection_snapshot(&mut store, &session, &env, &current, 0.0);
        assert!(board.mayhem.offer.is_none());
        assert_eq!(board.marks.len(), 1);
        // The snapshot arrived first. The live tick both renders it and changes context.
        live_event(
            &mut session,
            &mut board,
            &mut store,
            &arena_tick(&[]),
            &draft,
            &env,
        );
        assert!(board.marks.is_empty() && board.mayhem.marks.is_empty());
        assert_eq!(
            board.mayhem.offer.as_ref().unwrap().key.match_session,
            "900021:103"
        );
        assert!(board.mayhem.spotlight);
        assert!(board.mark_pick(&store, &session, &env, 0, 1));
        store.set_item(keys::MAYHEM_TIER_V1, "0");
        board.live_tab_shown(&mut store, &session, &env);
        assert!(board.marks.is_empty() && board.mayhem.marks.is_empty());
        assert!(board.mayhem.offer.is_none());
        store.set_item(keys::MAYHEM_TIER_V1, "1");
        board.live_tab_shown(&mut store, &session, &env);
        assert!(board.mayhem.offer.is_some() && board.mayhem.marks.is_empty());
    }

    /// The live tick sets the owned items after the panel signal of the same
    /// tick; marks and unmarks arrive between ticks. The decision must follow
    /// each of them, not only the one recommendation render.
    #[test]
    fn the_arena_decision_follows_purchases_and_marks() {
        let assets = crate::draft_board::script::oracle_assets();
        let (draft, mut env) = bare(&assets);
        let db = arena_db();
        env.db = Some(&db);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", [(keys::MAYHEM_TIER_V1, "1")]);
        let first = live_event(
            &mut session,
            &mut board,
            &mut store,
            &arena_tick(&[444636]),
            &draft,
            &env,
        );
        let meta = first
            .draft
            .requests
            .iter()
            .find_map(|request| match request {
                draft_board::Request::Meta { seq } => Some(*seq),
                _ => None,
            });
        let out = session.settle_meta(meta.expect("the chain starts"), Ok(()), &draft);
        let (seq, key) = out
            .requests
            .iter()
            .find_map(|request| match request {
                draft_board::Request::Recommendations { seq, key, .. } => Some((*seq, key.clone())),
                _ => None,
            })
            .expect("the recommendation is asked for");
        let rec = json!({
            "championId": 103, "context": {"mode": "ARENA"},
            "arenaBuild": {"common": [
                {"id": 223153, "name": "Blade of The Ruined King"},
                {"id": 223073, "name": "Experimental Hexplate"}
            ]},
            "skills": {"priority": ["Q", "W", "E"], "order": "QWEQQRQQWRWWWEEREE".chars().map(String::from).collect::<Vec<_>>()}
        });
        assert!(
            session
                .settle_recommendation(seq, &key, Ok(rec.clone()))
                .requests
                .len()
                == 1
        );
        let settled = session.settle_items(seq, &key, &rec, Ok(()), &db, &draft);
        board.apply_signals(
            &settled.live,
            &mut store,
            &session,
            &env,
            &mut Outcome::default(),
        );
        let decision = board
            .panel
            .arena_decision
            .clone()
            .expect("an Arena decision");
        assert!(decision.direction.is_empty(), "one item is no direction");
        assert_eq!(decision.reason, Some("live.arena.directionUnproven"));
        assert_eq!(
            decision.skill.as_ref().and_then(|skill| skill.next),
            Some('W')
        );
        assert_eq!(
            decision.target.as_ref().map(|target| target.id),
            Some(223153)
        );
        assert_eq!(
            decision.target.unwrap().source_key(),
            "live.arena.next.source"
        );
        board.next.target_id = Some(223073);
        board.render_arena(&store, &session, &env);
        let own = board
            .panel
            .arena_decision
            .as_ref()
            .unwrap()
            .target
            .as_ref()
            .unwrap();
        assert_eq!(own.id, 223073);
        assert_eq!(t(own.source_key(), Lang::En), "From your build");
        board.next.target_id = None;

        // A purchase: the next tick owns a second Ability Haste item.
        live_event(
            &mut session,
            &mut board,
            &mut store,
            &arena_tick(&[444636, 223073]),
            &draft,
            &env,
        );
        let decision = board.panel.arena_decision.clone().unwrap();
        assert_eq!(
            decision.direction[0].trait_kind,
            super::super::arena::Trait::AbilityHaste
        );
        assert_eq!(
            decision.direction[0]
                .items
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["Experimental Hexplate", "Night Harvester"]
        );
        assert_eq!(decision.reason, None);
        assert_eq!(
            decision.target.as_ref().map(|target| target.id),
            Some(223153)
        );

        // Only the selection supplies the checked patch for Eureka.
        let mut live = arena_tick(&[444636]);
        live["gamePatch"] = Value::Null;
        live_event(&mut session, &mut board, &mut store, &live, &draft, &env);
        let mut snapshot = arena_snapshot();
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        let offer_revision = board.mayhem.offer.as_ref().unwrap().offer_revision;
        assert!(board
            .panel
            .arena_decision
            .as_ref()
            .unwrap()
            .direction
            .is_empty());
        assert!(board.mark_pick(&store, &session, &env, 0, offer_revision));
        let decision = board.panel.arena_decision.clone().unwrap();
        assert_eq!(decision.picks[0].id, 30);
        assert!(
            decision
                .direction
                .iter()
                .any(|direction| direction.augments.iter().any(|pick| pick.id == 30)),
            "the marked augment's checked mechanics join the direction"
        );
        assert_eq!(
            decision.priorities[0].reason,
            Some("live.arena.priority.marked")
        );

        // A transient invalid frame must not discard the verified patch used by
        // the cached mark while the next live tick is still patchless.
        let mut invalid = snapshot.clone();
        invalid["revision"] = json!(3);
        invalid["phase"] = json!("unknown");
        invalid["dialogVisibility"] = json!("unknown");
        invalid["choices"] = json!([]);
        invalid["geometry"] = Value::Null;
        invalid["gamePatch"] = Value::Null;
        board.selection_snapshot(&mut store, &session, &env, &invalid, 0.0);
        assert!(!board
            .panel
            .arena_decision
            .as_ref()
            .unwrap()
            .direction
            .is_empty());

        // An accepted new generation belonging to another game is not a patch source.
        let mut foreign = arena_snapshot();
        foreign["generation"] = json!(2);
        foreign["matchSessionId"] = json!("900020:103");
        board.selection_snapshot(&mut store, &session, &env, &foreign, 0.0);
        let without_patch = board.panel.arena_decision.as_ref().unwrap();
        assert_eq!(without_patch.picks[0].id, 30);
        assert!(without_patch.picks[0].traits.is_empty() && without_patch.direction.is_empty());

        // The earlier mark still proves the direction after a new offer arrives.
        let key = decision.picks[0].key.clone();
        snapshot["generation"] = json!(3);
        snapshot["revision"] = json!(4);
        snapshot["offerId"] = json!("1:2");
        snapshot["choices"][0]["key"] = json!("11");
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        assert_ne!(board.mayhem.offer.as_ref().unwrap().key, key);
        assert!(!board
            .panel
            .arena_decision
            .as_ref()
            .unwrap()
            .direction
            .is_empty());
        assert!(board.unmark_pick(&store, &session, &env, &key));
        assert!(board
            .panel
            .arena_decision
            .as_ref()
            .unwrap()
            .direction
            .is_empty());

        // An augment without checked rule data contributes nothing.
        assert!(board.mark_pick(&store, &session, &env, 1, offer_revision));
        let decision = board.panel.arena_decision.clone().unwrap();
        assert!(decision.picks[0].traits.is_empty());
        assert!(decision.direction.is_empty());
        assert_eq!(decision.reason, Some("live.arena.directionUnproven"));

        // The game ends: no Arena decision survives.
        live_event(
            &mut session,
            &mut board,
            &mut store,
            &json!({"inGame": false}),
            &draft,
            &env,
        );
        assert!(board.panel.arena_decision.is_none());
    }

    #[test]
    fn buy_deadline_is_refreshed_only_by_live_evidence() {
        let assets = Assets::default();
        let (draft, mut env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", std::iter::empty::<(&str, &str)>());
        let raw: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/dd-item-16.24.1-slice.json"
        ))
        .unwrap();
        let db = ItemDb::from_data_dragon(&raw, None, "16.24.1", "en_US")
            .unwrap()
            .with_versions(Some("16.24.1".to_owned()), Some("16.24.1".to_owned()));
        env.db = Some(&db);
        store.set_item(keys::TARGET_MODE_V1, "manual");
        store.set_item(keys::FLEX_TARGET_V1, "3031");
        let payload = json!({
            "inGame":true, "champion":"Jinx", "championId":222,
            "mode":"RIFT", "queueId":420, "mapId":11, "gameMode":"CLASSIC",
            "gold":0, "validity":{"gold":false}, "items":[], "team":"ORDER",
            "players":[
                {"key":"me", "team":"ORDER", "isMe":true, "items":[]},
                {"key":"a", "team":"CHAOS", "isMe":false, "items":[{"id":3072,"count":1,"slot":0}]},
                {"key":"b", "team":"CHAOS", "isMe":false, "items":[{"id":3153,"count":1,"slot":0}]}
            ]
        });
        assert_eq!(board.buy_due(), None);
        live_event(&mut session, &mut board, &mut store, &payload, &draft, &env);
        assert_eq!(board.hosts.gold, t("live.buy.goldUnknown", Lang::En));
        assert_eq!(board.buy_due(), Some(5000.0));
        board.buy_evidence_tick(4999.0);
        assert!(!board.next.stale);
        assert_eq!(board.next.alternatives[0].item_id, 3033);
        board.buy_evidence_tick(5000.0);
        assert!(board.next.alternatives.is_empty());
        assert_eq!(board.next.target_id, Some(3031));
        board.update_gold(&store, &session, &env);
        assert!(board.next.stale);
        assert!(board.next.alternatives.is_empty());
        assert_eq!(board.buy_due(), None);
        env.perf_ms = 5100.0;
        live_event(&mut session, &mut board, &mut store, &payload, &draft, &env);
        assert!(!board.next.stale);
        assert_eq!(board.buy_due(), Some(10100.0));
        assert_eq!(board.next.alternatives[0].item_id, 3033);
        live_event(
            &mut session,
            &mut board,
            &mut store,
            &json!({"inGame":false}),
            &draft,
            &env,
        );
        assert_eq!(board.buy_due(), None);
    }

    #[test]
    fn a_repeated_live_snapshot_changes_nothing_a_reader_paints() {
        let assets = Assets::default();
        let (draft, env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", std::iter::empty::<(&str, &str)>());
        let payload = json!({
            "inGame": true,
            "champion": "Ahri",
            "gameTime": 125.4,
            "gold": 1450,
            "items": [1056, 2003],
            "gameId": 42
        });
        let first = live_event(&mut session, &mut board, &mut store, &payload, &draft, &env);
        assert!(first.board_changed, "the first snapshot paints the hosts");
        let renders = board.next.renders;
        let icons = board.next.icon_sets;
        let calls = board.mayhem_calls;
        let second = live_event(&mut session, &mut board, &mut store, &payload, &draft, &env);
        assert!(
            !second.board_changed,
            "the same snapshot paints nothing new"
        );
        assert!(board.next.renders > renders, "a pass still counts");
        assert_eq!(board.next.components_epoch, 0);
        assert_eq!(board.next.then_epoch, 0);
        assert_eq!(board.next.icon_sets, icons);
        assert!(board.mayhem_calls > calls, "the mayhem pass still counts");
        let moved = json!({
            "inGame": true,
            "champion": "Ahri",
            "gameTime": 126.0,
            "gold": 1500,
            "items": [1056, 2003],
            "gameId": 42
        });
        let third = live_event(&mut session, &mut board, &mut store, &moved, &draft, &env);
        assert!(third.board_changed, "gold and the clock paint again");
    }

    #[test]
    fn an_in_game_snapshot_refreshes_the_banner_once() {
        let assets = Assets::default();
        let (draft, env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", std::iter::empty::<(&str, &str)>());
        let payload = json!({"inGame": true, "champion": "Ahri", "gold": 500, "gameTime": 10, "items": [], "gameId": 7});
        let mut twice = DraftSession::new();
        twice.live_snapshot(&payload, &draft);
        twice.live_start();
        twice.live_context(&payload, &draft);
        let (refreshes, _) = session.banner_epochs();
        live_event(&mut session, &mut board, &mut store, &payload, &draft, &env);
        assert_eq!(session.banner_epochs().0, refreshes + 1);
        assert_eq!(
            session.banner(),
            twice.banner(),
            "the same banner as with both refreshes"
        );
        assert_eq!(session.banner_icon(), twice.banner_icon());
        assert_eq!(session.live(), Some(&payload));
        let idle = json!({"inGame": false});
        let (refreshes, _) = session.banner_epochs();
        live_event(&mut session, &mut board, &mut store, &idle, &draft, &env);
        assert_eq!(
            session.banner_epochs().0,
            refreshes + 1,
            "a snapshot without a game still refreshes"
        );
    }

    #[test]
    fn a_fraction_below_the_next_gold_paints_the_same_hosts() {
        let assets = Assets::default();
        let (draft, env) = bare(&assets);
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", std::iter::empty::<(&str, &str)>());
        let first =
            json!({"inGame": true, "champion": "Ahri", "gold": 900.1, "gameTime": 10, "items": []});
        assert!(
            live_event(&mut session, &mut board, &mut store, &first, &draft, &env).board_changed
        );
        let second =
            json!({"inGame": true, "champion": "Ahri", "gold": 900.2, "gameTime": 10, "items": []});
        let again = live_event(&mut session, &mut board, &mut store, &second, &draft, &env);
        assert!(!again.board_changed, "900.1 and 900.2 both paint 900 G");
        assert_eq!(board.last_gold, Some(900.2));
    }
}
