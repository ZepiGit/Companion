//! What the draft board shows: one view per block of `#live-draft`, with
//! the class names, texts and image sources the old renderers put into the
//! DOM. The session builds a block's view at the moment the old page renders
//! it (texts in the language of that moment), so the components only paint.

use crate::i18n::{t, Lang};

/// An `img` built by `imgEl(url, cls, title)`: no `src` (and hidden) without
/// a source, `alt` is the title.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImgView {
    pub src: Option<String>,
    pub class: Option<String>,
    pub title: String,
}

/// A text with its class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tagged {
    pub class: String,
    pub text: String,
}

impl Tagged {
    pub fn new(class: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            text: text.into(),
        }
    }
}

/// One `draftSquare`: a champion tile, or the empty/unknown placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Square {
    pub class: String,
    pub title: Option<String>,
    pub aria_label: Option<String>,
    /// `?` or `–` of a placeholder.
    pub text: Option<String>,
    pub img: Option<ImgView>,
    /// The state chip (`locked`, `locking`, `hovering`).
    pub state: Option<Tagged>,
}

/// One `draftTeamCell`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamCell {
    pub class: String,
    pub square: Square,
    pub name_class: String,
    pub role: Option<String>,
    pub name: Tagged,
    pub summoner: Option<String>,
}

/// `#draft-bans`: the squares of both rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BansView {
    pub mine: Vec<Square>,
    pub theirs: Vec<Square>,
}

/// `#draft-spells`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellsView {
    pub hint: String,
    pub icons: Vec<ImgView>,
}

/// `#draft-timer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerView {
    pub phase: String,
    pub clock: String,
    pub low: bool,
}

/// `#draft-pick-wr`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickWr {
    pub value: String,
    pub value_class: String,
    pub sub: String,
}

/// `#draft-pick-card`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickCardView {
    pub squares: Vec<Square>,
    pub sub: String,
    pub wr: Option<PickWr>,
}

/// `draftWrCell`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrCell {
    pub class: String,
    pub pct: String,
    pub games: Option<String>,
}

/// `draftVerdictCell`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictCell {
    pub chip: Tagged,
    pub chip_title: String,
    pub phases: Vec<Tagged>,
}

/// `draftChampSide`, with the opponent's cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneSide {
    pub opponent: bool,
    pub icon: ImgView,
    pub name: String,
    pub role: Option<String>,
    pub wr: Option<WrCell>,
    pub verdict: Option<VerdictCell>,
}

/// `#draft-lane`: our pick against the lane opponent or the bot duo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneView {
    pub me: LaneSide,
    pub vs: String,
    pub opponents: Vec<LaneSide>,
}

/// One chip of `#draft-enemies`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnemyChip {
    pub class: String,
    pub icon: ImgView,
    pub name: String,
    pub wr: Option<WrCell>,
}

/// One row of the pick advisor; `pick` is what a click selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvisorRow {
    pub icon: ImgView,
    pub name: String,
    /// The bar width (`style="width: …"`).
    pub fill: String,
    pub stats: Vec<Tagged>,
    pub chip: Option<Tagged>,
    pub pick: (i64, String),
}

/// `#pick-advisor-list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdvisorView {
    /// The loading state card (translated through its `data-i18n`).
    Loading,
    Rows(Vec<AdvisorRow>),
}

/// One cell of `#draft-traits`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitCell {
    pub title: String,
    pub ally: Tagged,
    pub name: String,
    pub enemy: Tagged,
}

/// `#draft-prediction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionView {
    pub chips: Vec<Tagged>,
    pub tip: String,
}

/// `#draft-comp`. `traits: None` is the hidden trait grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompView {
    pub warnings: Vec<String>,
    pub prediction: Option<PredictionView>,
    pub traits: Option<Vec<TraitCell>>,
}

/// `#draft-trinket`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrinketView {
    /// Name and reason; `None` hides the advice.
    pub advice: Option<(String, String)>,
    pub tips: Vec<String>,
}

/// One cell of `#draft-level-plan-row`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanCell {
    pub class: String,
    pub level: u8,
    pub title: String,
}

/// One row of the lobby scout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoutRowView {
    pub icon: ImgView,
    pub name: String,
    pub stat: String,
    pub muted: bool,
    pub mastery: Option<String>,
}

/// The static labels of the board (`data-i18n` markup), in the current
/// language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardLabels {
    pub board: String,
    pub pick_title: String,
    pub wr_vs: String,
    pub enemy: String,
    pub ally: String,
    pub bans_mine: String,
    pub bans_theirs: String,
    pub advisor_title: String,
    pub advisor_badge: String,
    pub advisor_hint: String,
    pub enemies: String,
    pub team_traits: String,
    pub heuristic: String,
    pub trinket_title: String,
    pub plan_title: String,
    pub plan_heuristic: String,
    pub scout_title: String,
    pub scout_live: String,
    pub loading_title: String,
    pub loading_body: String,
}

impl BoardLabels {
    pub fn new(lang: Lang) -> Self {
        let tr = |key: &str| t(key, lang).into_owned();
        Self {
            board: tr("draft.board"),
            pick_title: tr("draft.pick.title"),
            wr_vs: tr("draft.wrVs"),
            enemy: tr("draft.enemy"),
            ally: tr("draft.ally"),
            bans_mine: tr("draft.bans.mine"),
            bans_theirs: tr("draft.bans.theirs"),
            advisor_title: tr("advisor.title"),
            advisor_badge: tr("advisor.badge"),
            advisor_hint: tr("advisor.hint"),
            enemies: tr("rec.enemies"),
            team_traits: tr("draft.teamTraits"),
            heuristic: tr("draft.heuristic"),
            trinket_title: tr("draft.trinket.title"),
            plan_title: tr("draft.plan.title"),
            plan_heuristic: tr("draft.plan.heuristic"),
            scout_title: tr("scout.title"),
            scout_live: tr("scout.live"),
            loading_title: tr("state.loading"),
            loading_body: tr("advisor.loading"),
        }
    }
}

/// The whole board as the page shows it. `None` blocks are hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardView {
    /// `#live-draft` itself.
    pub visible: bool,
    pub labels: BoardLabels,
    pub tag: String,
    pub timer: Option<TimerView>,
    pub unknown: Option<String>,
    pub waiting: Option<String>,
    pub pick: Option<PickCardView>,
    pub their_team: Option<Vec<TeamCell>>,
    pub my_team: Option<Vec<TeamCell>>,
    pub bans: Option<BansView>,
    pub spells: Option<SpellsView>,
    pub advisor: Option<AdvisorView>,
    pub lane: Option<LaneView>,
    /// `#draft-enemies-wrap`: shown only with an enemy beyond the lane row.
    pub enemies: Option<Vec<EnemyChip>>,
    pub comp: Option<CompView>,
    /// `#draft-lane-plan-col`: shown with a trinket or a plan.
    pub lane_plan_column: bool,
    pub trinket: Option<TrinketView>,
    pub plan: Option<Vec<PlanCell>>,
    pub scout: Option<Vec<ScoutRowView>>,
    /// The rebuild counters of the blocks whose old renderer replaces its
    /// children (fresh image attempts in the components).
    pub epochs: Epochs,
}

/// One counter per block that the old page rebuilds from scratch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Epochs {
    pub pick: u64,
    pub teams: u64,
    pub bans: u64,
    pub spells: u64,
    pub advisor: u64,
    pub lane: u64,
    pub scout: u64,
}
