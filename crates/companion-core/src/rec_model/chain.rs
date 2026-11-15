//! The load chain of the page (`loadRecommendations`) and everything the
//! right column shows besides the sections: the empty box, the ProBuilds
//! area, the matchup card, the head and the data line.
//!
//! One load is one sequence number (`recSeq`). Every answer belongs to the
//! load that asked: an answer of an older load is dropped, `Ok` and `Err`
//! alike. Between the steps the browse context may move (another mode, lane,
//! region, rank or a new item version): the provider answer and the item load
//! then start the load over for the current context, and the ProBuilds and
//! synergy answers only show while the context of their load is still the
//! current one.

use serde_json::{json, Value};

use super::context::{compatible_recommendation, recommendation_matches, BrowseContext};
use super::head::{head_view, meta_view, HeadView, MetaView};
use super::matchups::{matchups_view, MatchupsView};
use super::render::{
    render_recommendation, BodyText, CardView, Diagnostic, HiddenSections, RecView, RenderCtx,
    Sticky,
};
use super::visibility::{visibility, Visibility, VisibilityInput};
use crate::assets_url::{Assets, ChampionAsset};
use crate::i18n::{t, Lang};
use crate::items::ItemDb;
use crate::shell::Mode;

/// Rows the ProBuilds list shows before its toggle expands it.
pub const PRO_INITIAL_ROWS: usize = 6;

/// What `#rec-empty` shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmptyBox {
    /// The first-run hero (`renderRecEmpty`) in the language it was drawn
    /// with; a language switch redraws it while it is the page's empty state.
    Hero(Lang),
    /// A state card, and the diagnostics a provider answer carried.
    Card {
        card: CardView,
        diagnostics: Vec<Diagnostic>,
    },
}

/// The ProBuilds list area of `#rec-probuilds`.
#[derive(Debug, Clone, PartialEq)]
pub enum ProArea<P> {
    Empty,
    Card(CardView),
    /// The answer, and the time and language it was rendered with.
    Ready {
        response: P,
        rendered_at_ms: u64,
        lang: Lang,
    },
}

/// The list toggle `#rec-probuilds-toggle` as the last ProBuilds render left
/// it: six rows at first, all of them when expanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProToggle {
    pub rows: usize,
    pub expanded: bool,
}

impl ProToggle {
    pub fn hidden(&self) -> bool {
        self.rows <= PRO_INITIAL_ROWS
    }

    /// Whether the row at `index` is hidden.
    pub fn row_hidden(&self, index: usize) -> bool {
        index >= PRO_INITIAL_ROWS && !self.expanded
    }
}

/// `fetch_probuilds` for the load `seq`.
#[derive(Debug, Clone, PartialEq)]
pub struct ProRequest {
    pub seq: u64,
    pub key: String,
    pub args: Value,
}

/// `fetch_recommendations` for the load `seq`.
#[derive(Debug, Clone, PartialEq)]
pub struct RecRequest {
    pub seq: u64,
    pub args: Value,
}

/// `fetch_synergies` for the load `seq`.
#[derive(Debug, Clone, PartialEq)]
pub struct SynRequest {
    pub seq: u64,
    pub key: String,
    pub args: Value,
}

/// What follows the meta half of a load.
#[derive(Debug, Clone, PartialEq)]
pub enum AfterMeta {
    /// A newer load runs; the meta answer changes nothing.
    Stale,
    /// The context moved while the meta loaded: the load started over with
    /// this sequence number and waits for the meta again.
    Restarted(u64),
    /// The load failed and shows the error card.
    Failed,
    Proceed {
        pro: Option<ProRequest>,
        rec: RecRequest,
    },
}

/// What follows the provider answer.
#[derive(Debug, Clone, PartialEq)]
pub enum AfterRec {
    Stale,
    Restarted(u64),
    Failed,
    /// No compatible source: the unavailable card shows.
    Unavailable,
    /// The answer waits for the item table.
    WaitItems,
}

/// What follows the item load.
#[derive(Debug, Clone, PartialEq)]
pub enum AfterItems {
    Stale,
    Restarted(u64),
    Failed,
    /// The recommendation rendered; Summoner's Rift asks for the matchups.
    Rendered {
        syn: Option<SynRequest>,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Attempt {
    seq: u64,
    champion: i64,
    requested: BrowseContext,
    /// The context key with the asset version, fixed once the meta is in.
    key: Option<String>,
    champ: Option<ChampionAsset>,
    /// The provider answer, held until the item table is there.
    rec: Option<Value>,
}

/// What a render and a redraw read from the page around the chain.
pub struct PageInputs<'a> {
    pub assets: &'a Assets,
    pub db: &'a ItemDb,
    pub lang: Lang,
    pub mode: Mode,
    pub rec_pos: &'a str,
    pub rec_tier: &'a str,
    /// The text of `#rec-champ`.
    pub input: &'a str,
    /// The element switches (`recElementOn`).
    pub on: &'a dyn Fn(&str) -> bool,
}

/// The right column of the Champs tab.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailPage<P> {
    /// `recSeq`.
    seq: u64,
    /// `recChampId`.
    pub champion: Option<i64>,
    attempt: Option<Attempt>,
    /// `recEmptyKey`: the hero is re-translated only while it is the key.
    pub empty_key: Option<&'static str>,
    pub empty: EmptyBox,
    pub empty_hidden: bool,
    pub content_hidden: bool,
    /// `lastRec` and `lastRecChampObj`.
    pub last_rec: Option<Value>,
    pub last_champ: Option<ChampionAsset>,
    /// The sections as the last render left them; `None` before the first.
    pub view: Option<RecView>,
    /// Counts the renders; a new render is a new DOM, with fresh images.
    pub render_gen: u64,
    pub sticky: Sticky,
    pub hidden: HiddenSections,
    pub spells_not_applicable: bool,
    pub last_syn: Option<Value>,
    pub matchups: Option<MatchupsView>,
    pub matchups_gen: u64,
    pub matchups_have_data: bool,
    pub pro: ProArea<P>,
    pub pro_toggle: Option<ProToggle>,
    /// Counts the ProBuilds renders (each one collapses every row).
    pub pro_gen: u64,
    pub applied: Visibility,
    pub head: HeadView,
    pub head_gen: u64,
    pub meta: MetaView,
}

impl<P> Default for DetailPage<P> {
    fn default() -> Self {
        Self::new(Lang::En)
    }
}

impl<P> DetailPage<P> {
    /// The page at start, the hero drawn in `lang`.
    pub fn new(lang: Lang) -> Self {
        Self {
            seq: 0,
            champion: None,
            attempt: None,
            empty_key: Some("rec.empty"),
            empty: EmptyBox::Hero(lang),
            empty_hidden: false,
            content_hidden: true,
            last_rec: None,
            last_champ: None,
            view: None,
            render_gen: 0,
            sticky: Sticky::default(),
            hidden: HiddenSections::default(),
            spells_not_applicable: false,
            last_syn: None,
            matchups: None,
            matchups_gen: 0,
            matchups_have_data: false,
            pro: ProArea::Empty,
            pro_toggle: None,
            pro_gen: 0,
            applied: Visibility::default(),
            head: HeadView {
                hidden: true,
                ..HeadView::default()
            },
            head_gen: 0,
            meta: MetaView::default(),
        }
    }
}

fn error_card(text: String, lang: Lang) -> CardView {
    CardView {
        kind: "error",
        title_key: "state.error",
        body: Some(BodyText::Frozen {
            tag: "p",
            text: t("rec.failed", lang).into_owned(),
        }),
        action_key: Some("state.retry"),
        diagnostic: Some(Diagnostic {
            summary: t("state.diagnostics", lang).into_owned(),
            text,
        }),
    }
}

impl<P> DetailPage<P> {
    /// `recSeq`.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Whether the load `seq` is the newest.
    pub fn is_current(&self, seq: u64) -> bool {
        seq == self.seq
    }

    /// The context the running load asked for.
    pub fn requested(&self) -> Option<&BrowseContext> {
        self.attempt.as_ref().map(|attempt| &attempt.requested)
    }

    /// `loadRecommendations(championId)`: a new load with a new number. The
    /// page shows the loading card and forgets the shown recommendation.
    pub fn begin(&mut self, champion: i64, requested: BrowseContext) -> u64 {
        self.seq += 1;
        self.champion = Some(champion);
        self.attempt = Some(Attempt {
            seq: self.seq,
            champion,
            requested,
            key: None,
            champ: None,
            rec: None,
        });
        self.last_rec = None;
        self.last_champ = None;
        self.spells_not_applicable = false;
        self.hidden = HiddenSections::default();
        self.matchups_have_data = false;
        self.last_syn = None;
        self.empty_hidden = false;
        self.empty = EmptyBox::Card {
            card: CardView::new("loading", "state.loading", Some("rec.loading")),
            diagnostics: Vec::new(),
        };
        self.empty_key = None;
        self.content_hidden = true;
        self.seq
    }

    /// The load starts over for the current context.
    fn restart(&mut self, now: &BrowseContext) -> u64 {
        let champion = self.champion.unwrap_or_default();
        self.begin(champion, now.clone())
    }

    fn attempt_of(&self, seq: u64) -> Option<&Attempt> {
        self.attempt
            .as_ref()
            .filter(|attempt| attempt.seq == seq && seq == self.seq)
    }

    /// The `catch` of the chain: a context that moved starts over, anything
    /// else shows the error card with the cause as diagnostic.
    fn fail(&mut self, seq: u64, now: &BrowseContext, cause: String, lang: Lang) -> Option<u64> {
        let moved = self
            .attempt_of(seq)
            .is_some_and(|attempt| attempt.requested.key(false) != now.key(false));
        if moved {
            return Some(self.restart(now));
        }
        self.empty_key = None;
        self.empty = EmptyBox::Card {
            card: error_card(cause, lang),
            diagnostics: Vec::new(),
        };
        None
    }

    /// The meta half settled (`await LolData.loadMeta()`). `champ` is the
    /// catalog row of the load's champion, `None` when the catalog does not
    /// know it. A meta failure is an `Error` object in the old UI, hence the
    /// `Error: ` of its text.
    pub fn meta_settled(
        &mut self,
        seq: u64,
        result: Result<(), String>,
        now: &BrowseContext,
        champ: Option<&ChampionAsset>,
        lang: Lang,
    ) -> AfterMeta {
        let Some(attempt) = self.attempt_of(seq).cloned() else {
            return AfterMeta::Stale;
        };
        if let Err(error) = result {
            return match self.fail(seq, now, format!("Error: {error}"), lang) {
                Some(next) => AfterMeta::Restarted(next),
                None => AfterMeta::Failed,
            };
        }
        if attempt.requested.key(false) != now.key(false) {
            return AfterMeta::Restarted(self.restart(now));
        }
        // The asset version is only known once the meta is in.
        let requested = now.clone();
        let key = requested.key(true);
        let Some(champ) = champ else {
            if let Some(attempt) = self.attempt.as_mut() {
                attempt.requested = requested;
                attempt.key = Some(key);
            }
            return match self.fail(seq, now, "Error: unknown-champion".to_owned(), lang) {
                Some(next) => AfterMeta::Restarted(next),
                None => AfterMeta::Failed,
            };
        };
        self.pro = ProArea::Empty;
        let pro = (requested.mode == "RIFT").then(|| ProRequest {
            seq,
            key: key.clone(),
            args: json!({ "slug": champ.slug, "championId": attempt.champion }),
        });
        if pro.is_some() {
            self.pro = ProArea::Card(CardView::new(
                "loading",
                "state.loading",
                Some("rec.probuildsLoading"),
            ));
        }
        let rec = RecRequest {
            seq,
            args: json!({
                "slug": champ.slug,
                "championId": attempt.champion,
                "position": requested.position,
                "tier": requested.tier,
                "region": requested.region,
                "modeVariant": Value::Null,
            }),
        };
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.requested = requested;
            attempt.key = Some(key);
            attempt.champ = Some(champ.clone());
        }
        AfterMeta::Proceed { pro, rec }
    }

    fn current(&self, seq: u64, now: &BrowseContext) -> bool {
        self.attempt_of(seq)
            .and_then(|attempt| attempt.key.as_deref())
            .is_some_and(|key| key == now.key(true))
    }

    /// The provider answered (`fetch_recommendations`).
    pub fn rec_settled(
        &mut self,
        seq: u64,
        result: Result<Value, String>,
        now: &BrowseContext,
        lang: Lang,
    ) -> AfterRec {
        let Some(attempt) = self.attempt_of(seq).cloned() else {
            return AfterRec::Stale;
        };
        let rec = match result {
            Ok(rec) => rec,
            Err(error) => {
                return match self.fail(seq, now, error, lang) {
                    Some(next) => AfterRec::Restarted(next),
                    None => AfterRec::Failed,
                };
            }
        };
        if !self.current(seq, now) {
            return AfterRec::Restarted(self.restart(now));
        }
        if !recommendation_matches(&rec, &attempt.requested) {
            return match self.fail(seq, now, "Error: incompatible-context".to_owned(), lang) {
                Some(next) => AfterRec::Restarted(next),
                None => AfterRec::Failed,
            };
        }
        if rec.get("status").and_then(Value::as_str) == Some("unavailable") {
            self.last_rec = None;
            let mut card = CardView::new("unavailable", "rec.noCompatibleSource", None);
            card.action_key = Some("state.retry");
            let diagnostics = rec
                .get("diagnostics")
                .and_then(Value::as_array)
                .filter(|diagnostics| !diagnostics.is_empty())
                .map(|diagnostics| {
                    vec![Diagnostic {
                        summary: t("state.diagnostics", lang).into_owned(),
                        text: serde_json::to_string(diagnostics).expect("diagnostics serialize"),
                    }]
                })
                .unwrap_or_default();
            self.empty = EmptyBox::Card { card, diagnostics };
            self.content_hidden = true;
            return AfterRec::Unavailable;
        }
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.rec = Some(rec);
        }
        AfterRec::WaitItems
    }

    /// The item table settled (`await LolData.load()`); on success the held
    /// answer goes through `compatibleRecommendation` and renders.
    pub fn items_settled(
        &mut self,
        seq: u64,
        result: Result<(), String>,
        now: &BrowseContext,
        page: &PageInputs<'_>,
    ) -> AfterItems {
        let Some(attempt) = self.attempt_of(seq).cloned() else {
            return AfterItems::Stale;
        };
        if let Err(error) = result {
            return match self.fail(seq, now, format!("Error: {error}"), page.lang) {
                Some(next) => AfterItems::Restarted(next),
                None => AfterItems::Failed,
            };
        }
        if !self.current(seq, now) {
            return AfterItems::Restarted(self.restart(now));
        }
        let (Some(raw), Some(champ)) = (attempt.rec, attempt.champ) else {
            return AfterItems::Stale;
        };
        let rec = compatible_recommendation(&raw, &attempt.requested, page.db);
        self.last_rec = Some(rec.clone());
        self.last_champ = Some(champ.clone());
        self.render(rec.clone(), Some(&champ), page);
        let syn = (attempt.requested.mode == "RIFT").then(|| {
            let position = rec
                .get("position")
                .filter(|position| super::js::truthy(position))
                .cloned()
                .unwrap_or_else(|| Value::String(attempt.requested.position.clone()));
            SynRequest {
                seq,
                key: attempt.key.clone().unwrap_or_default(),
                args: json!({
                    "slug": champ.slug,
                    "position": position,
                    "tier": attempt.requested.tier,
                    "region": attempt.requested.region,
                }),
            }
        });
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.rec = None;
        }
        AfterItems::Rendered { syn }
    }

    /// `renderRecommendations(rec, champ)`: the sections, the visibility, the
    /// data line and the head, then the content shows.
    pub fn render(&mut self, rec: Value, champ: Option<&ChampionAsset>, page: &PageInputs<'_>) {
        let ctx = RenderCtx {
            assets: page.assets,
            db: page.db,
            lang: page.lang,
            mode: page.mode,
            rec_pos: page.rec_pos,
        };
        let view = render_recommendation(&rec, champ, &ctx, &mut self.sticky);
        self.hidden = view.hidden;
        self.spells_not_applicable = view.spells_not_applicable;
        self.view = Some(view);
        self.render_gen += 1;
        self.apply_visibility(page.mode, page.rec_pos, page.on);
        self.update_meta(&rec, page);
        self.empty_hidden = true;
        self.content_hidden = false;
    }

    /// `updateRecActionMeta(rec)`: the head with the recommendation, the data
    /// line and its provenance.
    pub fn update_meta(&mut self, rec: &Value, page: &PageInputs<'_>) {
        self.update_head(Some(rec), page);
        self.meta = meta_view(rec, &self.hidden, page.lang);
    }

    /// `updateRecChampionHead(rec)`.
    pub fn update_head(&mut self, rec: Option<&Value>, page: &PageInputs<'_>) {
        self.head = head_view(
            &self.head,
            self.champion,
            rec,
            page.input,
            page.mode,
            page.rec_pos,
            page.rec_tier,
            page.assets,
            page.lang,
        );
        self.head_gen += 1;
    }

    /// `applyElementVisibility()`.
    pub fn apply_visibility(&mut self, mode: Mode, rec_pos: &str, on: &dyn Fn(&str) -> bool) {
        self.applied = visibility(
            &VisibilityInput {
                mode,
                rec_pos,
                spells_not_applicable: self.spells_not_applicable,
                hidden: &self.hidden,
                matchups_have_data: self.matchups_have_data,
            },
            on,
        );
    }

    /// The `fetch_probuilds` answer of load `seq`; `rows` is its match count.
    /// It shows only while its load and context are the current ones.
    pub fn pro_settled(
        &mut self,
        seq: u64,
        key: &str,
        result: Result<(P, usize), String>,
        now: &BrowseContext,
        now_ms: u64,
        lang: Lang,
    ) -> bool {
        if !(seq == self.seq && key == now.key(true)) {
            return false;
        }
        match result {
            Ok((response, rows)) => {
                self.pro = ProArea::Ready {
                    response,
                    rendered_at_ms: now_ms,
                    lang,
                };
                self.pro_toggle = Some(ProToggle {
                    rows,
                    expanded: false,
                });
                self.pro_gen += 1;
            }
            Err(error) => {
                self.pro = ProArea::Card(CardView {
                    kind: "error",
                    title_key: "state.error",
                    body: Some(BodyText::Frozen {
                        tag: "div",
                        text: t("rec.failed", lang).into_owned(),
                    }),
                    action_key: None,
                    diagnostic: Some(Diagnostic {
                        summary: t("state.diagnostics", lang).into_owned(),
                        text: error,
                    }),
                });
            }
        }
        true
    }

    /// The list toggle: all rows or the first six, and the class of the list.
    pub fn toggle_pro(&mut self) {
        if let Some(toggle) = self.pro_toggle.as_mut() {
            toggle.expanded = !toggle.expanded;
        }
    }

    /// The `fetch_synergies` answer of load `seq`. A failure is only logged.
    pub fn syn_settled(
        &mut self,
        seq: u64,
        key: &str,
        result: Result<Value, String>,
        now: &BrowseContext,
        page: &PageInputs<'_>,
    ) -> bool {
        if !(seq == self.seq && key == now.key(true)) {
            return false;
        }
        let Ok(syn) = result else {
            return false;
        };
        self.render_synergies(syn, page);
        true
    }

    /// `renderSynergies(syn)`.
    pub fn render_synergies(&mut self, syn: Value, page: &PageInputs<'_>) {
        let view = matchups_view(
            &syn,
            page.rec_pos,
            self.last_rec.as_ref(),
            page.rec_tier,
            page.assets,
            page.lang,
        );
        self.matchups_have_data = view.have_data;
        self.matchups = Some(view);
        self.matchups_gen += 1;
        self.last_syn = Some(syn);
        let on_matchups = (page.on)("matchups");
        self.applied.hidden[7] = !(on_matchups && self.matchups_have_data);
    }

    /// The statements of `onI18nApply` for the right column: the data line
    /// and the head of the shown recommendation, the visibility (the rune
    /// shortcut label) and the matchup card.
    pub fn language_changed(&mut self, page: &PageInputs<'_>) {
        if self.empty_key == Some("rec.empty") && self.content_hidden {
            self.empty = EmptyBox::Hero(page.lang);
        }
        if let Some(rec) = self.last_rec.clone() {
            self.update_meta(&rec, page);
        }
        self.apply_visibility(page.mode, page.rec_pos, page.on);
        if let Some(syn) = self.last_syn.clone() {
            self.render_synergies(syn, page);
        }
    }
}
