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

use super::dashboard::{Actions, Dashboard, Focus, Rect, CARDS, MAYHEM_CARD};
use super::mayhem::{self, MayhemView, OfferInputs, Shown};
use super::next_buy::{update_gold_target, GoldInputs, NextBuyView};
use super::panel::{self, Note, PanelView, SkillsHost, SourceBar, NOTE_CARDS};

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
}

/// The live board.
#[derive(Debug, Clone)]
pub struct LiveBoard {
    pub dashboard: Dashboard,
    pub panel: PanelView,
    pub matchups: MatchupsCard,
    pub next: NextBuyView,
    pub mayhem: MayhemView,
    /// The live augment selection (`liveSelection`).
    pub(crate) selection: Controller,
    /// `lastAugmentPicks` and `lastObservedGameId`.
    picks: Option<Value>,
    observed_game: Option<i64>,
    /// When the selection's evidence ran out last (`expire()` emitted).
    selection_expired_at: Option<f64>,
    pub hosts: Hosts,
    /// `#live-empty[hidden]`.
    pub empty_hidden: bool,
    /// `ownedIds` and `lastGold`.
    pub(crate) owned: Vec<i64>,
    pub(crate) last_gold: f64,
    /// The trimmed live snapshot (`team`, `players`, `gamePatch`) the
    /// situational alternatives read; refreshed each live tick and
    /// dropped when the game ends.
    last_live: Option<Value>,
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
            selection: Controller::new(true),
            picks: None,
            observed_game: None,
            selection_expired_at: None,
            hosts: Hosts {
                champ: dash.clone(),
                time: dash.clone(),
                gold: dash,
            },
            empty_hidden: false,
            owned: Vec::new(),
            last_gold: 0.0,
            last_live: None,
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
                    self.clear_recommendations(store, out);
                    // Champion tiers have their own source and may arrive before the build.
                    self.panel.augments.clear();
                    self.panel.augments_hidden = true;
                    self.panel.augment_state = None;
                }
                LiveSignal::Unavailable => {
                    self.clear_recommendations(store, out);
                    self.panel.meta = t("rec.liveUnavailable", env.lang).into_owned();
                }
                LiveSignal::Panel => self.render_panel(store, session, env, None, None, out),
                LiveSignal::Matchups => self.render_matchups(store, session, env, out),
                LiveSignal::AugmentReset { hide } => {
                    self.picks = None;
                    self.observed_game = None;
                    if *hide {
                        self.set_runtime(store, MAYHEM_CARD, false, out);
                    }
                }
            }
        }
    }

    /// `clearLiveRecommendations()` (the live board's part).
    fn clear_recommendations(&mut self, store: &mut PrefStore, out: &mut Outcome) {
        for id in [
            "live-runes-card",
            "live-spells-card",
            "live-skills-card",
            "live-power-card",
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
                    self.clear_recommendations(store, out);
                    return;
                };
                if !draft_board::recommendation_matches(rec, context) {
                    self.clear_recommendations(store, out);
                    return;
                }
                let Some(champ) = env.champion(context.champion_id()) else {
                    self.clear_recommendations(store, out);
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
        let has_priority = matches!(self.panel.skills, SkillsHost::Grid(_));
        self.set_runtime(store, "live-skills-card", has_priority, out);

        self.panel.spells = panel::spell_combos(env.assets, &effective, lang);
        let has_spells = !self.panel.spells.is_empty();
        self.set_runtime(store, "live-spells-card", has_spells, out);

        let (power_meta, power) = panel::power_spikes(env.assets, env.db, &effective, lang);
        self.panel.power_meta = power_meta;
        self.panel.power = power;
        let has_power = !self.panel.power.is_empty();
        self.set_runtime(store, "live-power-card", has_power, out);

        let empty_db = ItemDb::default();
        let ctx = env.render_ctx(&empty_db);
        self.panel.items = panel::item_groups(&ctx, &effective);
        self.render_variants(&ctx, &effective);
        // The augment list of the power card is the live tab's augment display.
        self.render_matchups(store, session, env, out);
        for (slot, (_, section)) in NOTE_CARDS.iter().enumerate() {
            self.panel.notes[slot] = Some(Note {
                summary: t("rec.sources", lang).into_owned(),
                text: panel::source_text(&effective, section, lang),
            });
        }
        let can_save = !use_pro
            && effective
                .get("core")
                .and_then(Value::as_array)
                .is_some_and(|core| !core.is_empty());
        self.panel.save_hidden = !can_save;
        self.dashboard.sync_board();
        self.empty_hidden = !self.dashboard.board_hidden;
        self.update_gold(store, session, env);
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
        let live_name = session.was_in_game().then(|| self.hosts.champ.clone());
        let rules = env.item_rules(session);
        let input = GoldInputs {
            assets: env.assets,
            db: env.db,
            lang: env.lang,
            live_champion: live_name.as_deref(),
            context: &rules,
            owned: &self.owned,
            gold: self.last_gold,
            live: self.last_live.as_ref(),
        };
        update_gold_target(&mut self.next, store, &input);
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
            let Some(target) = resolve_target(db, store, &build, &self.owned, &rules) else {
                return out;
            };
            for id in &build {
                let mut skips =
                    super::dashboard::read_json(store, keys::SKIPS_V1, &mut out.mutations)
                        .and_then(|value| value.as_array().cloned())
                        .unwrap_or_default();
                skips.push(json!(id));
                out.mutations
                    .extend(store.set_item(keys::SKIPS_V1, &Value::Array(skips).to_string()));
                if *id == target {
                    break;
                }
            }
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
                    selection: &self.selection,
                    now_ms: env.perf_ms,
                    wall_now_s: env.wall_s,
                    enabled: store.get(keys::MAYHEM_TIER_V1) == Some("1"),
                    lang: env.lang,
                };
                mayhem::offer(&mut self.mayhem, live, &input)
            }
        };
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
            self.render_mayhem(store, session.live(), env, &mut out);
        }
        out
    }

    /// When the selection's timer fires: the evidence of the cards on screen
    /// runs out. `None` when no timer runs or it already fired.
    pub fn selection_due(&self) -> Option<f64> {
        let due = self.selection.expiry()?;
        (self.selection_expired_at != Some(due)).then_some(due)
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
        self.render_mayhem(store, session.live(), env, &mut out);
        out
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
    } else {
        session.live_snapshot(payload, draft_env);
    }
    if env.live_tab_visible {
        board.render_matchups(store, session, env, &mut event.board);
    }
    board.set_runtime(store, "live-card", in_game, &mut event.board);
    let draft_visible = session.visible();
    board.empty_hidden = in_game || !board.dashboard.board_hidden || draft_visible;
    if env.live_tab_visible {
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
        let game_id = payload.get("gameId").and_then(Value::as_f64).unwrap_or(0.0);
        if game_id > 0.0 {
            board.observed_game = Some(game_id as i64);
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
        let gold = payload
            .get("gold")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN);
        board.hosts.gold = format!("{} G", crate::format::js_number_string(gold.floor()));
        board.owned = payload
            .get("items")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        // Only the fields the situational alternatives read are kept, so
        // a tick never retains the whole payload.
        board.last_live = Some(json!({
            "team": payload.get("team").cloned().unwrap_or(Value::Null),
            "players": payload.get("players").cloned().unwrap_or(Value::Null),
            "gamePatch": payload.get("gamePatch").cloned().unwrap_or(Value::Null),
        }));
        // A manual target that was bought returns the target to the build
        // order; owning a finished item counts its recipe tree.
        if manual_mode(store) {
            if let (Some(flex), Some(db)) = (flex_target(store), env.db) {
                let counts = progress_counts(db, &board.owned);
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
        board.last_gold = if gold.is_nan() { 0.0 } else { gold };
        board.update_gold(store, session, env);
    } else {
        let ended = session.was_in_game();
        board.last_live = None;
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
    event.board_changed = !before.same(board);
    event
}

/// What one `live` tick paints, taken before the tick runs. Diagnostic
/// counters (`renders`, `panel_calls`, `mayhem_calls`, icon attempts) stay
/// out: a tick that only bumps them must not wake a reader.
#[derive(PartialEq)]
struct TickStamp {
    hosts: Hosts,
    owned: Vec<i64>,
    shown_gold: String,
    empty_hidden: bool,
    board_hidden: bool,
    hidden: [bool; CARDS.len()],
    panel_paint: String,
    matchup: Option<MatchupsView>,
    matchup_sig: Option<String>,
    next_paint: String,
    mayhem_mode: String,
    mayhem_rows: Vec<crate::live_board::MayhemRow>,
}

impl TickStamp {
    fn of(board: &LiveBoard) -> Self {
        Self {
            hosts: board.hosts.clone(),
            owned: board.owned.clone(),
            shown_gold: shown_gold(board.last_gold),
            empty_hidden: board.empty_hidden,
            board_hidden: board.dashboard.board_hidden,
            hidden: CARDS.map(|id| board.dashboard.is_hidden(id)),
            panel_paint: panel_paint(&board.panel),
            matchup: board.matchups.view.clone(),
            matchup_sig: board.matchups.sig.clone(),
            next_paint: next_paint(&board.next),
            mayhem_mode: board.mayhem.mode.clone(),
            mayhem_rows: board.mayhem.rows.clone(),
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

/// `900.1` and `900.2` both paint `900 G`. The raw value stays on the board.
fn shown_gold(gold: f64) -> String {
    crate::format::js_number_string(if gold.is_nan() { 0.0 } else { gold.floor() })
}

fn panel_paint(panel: &PanelView) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}",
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
        panel.notes,
        panel.save_hidden,
        panel.rec.as_ref().map(|rec| rec.get("id").cloned()),
        panel.champion,
        panel.augments_hidden,
        panel.augments,
    )
}

fn next_paint(view: &NextBuyView) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}",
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
        assert!((board.last_gold - 900.2).abs() < f64::EPSILON);
    }
}
