//! The champion detail page of the Champs tab (the right column of
//! `#tab-recs`) as pure logic: the load chain of `loadRecommendations` with
//! its sequence and context guards, `compatibleRecommendation`, what every
//! section shows (`renderRecommendations` and the renderers it calls: rune
//! pages and the full rune board, spells, the skill order, item rows, build
//! variants, published item tiers), the visibility per mode and per element
//! (`recElem_<elem>_v1`), the champion head and the data line, the matchup
//! card (`renderSynergies`), the ProBuilds list window, the Auto-Import
//! arguments and "Save as build" (`adoptBuild`). Ported from ui/main.js and
//! ui/probuilds.js and pinned against the running JS through
//! `tests/golden/rec_model.json` (`tools/oracle/cases/rec_model.mjs`).
//!
//! The recommendation travels as the JSON object the backend sent: the old UI
//! reads it loosely (`rec.sections?.[x]?.status`, `rec.context?.tier`), and the
//! typed payload of companion-ipc has already checked its shape before it gets
//! here. Every view is built at the moment the old UI builds its DOM — with
//! the catalog and the language of that moment — so a catalog or a language
//! that changes later never rewrites what is on the page, except where the old
//! UI redraws itself (`onI18nApply`).

mod adopt;
mod chain;
mod comparison;
mod context;
mod head;
mod import;
mod js;
mod matchups;
mod render;
mod runes;
mod skills;
mod visibility;

pub use adopt::{adopt_build, AdoptOutcome};
pub use chain::{
    AfterItems, AfterMeta, AfterRec, DetailPage, EmptyBox, PageInputs, ProArea, ProRequest,
    ProToggle, RecRequest, SynRequest, PRO_INITIAL_ROWS,
};
pub use comparison::{
    source_comparison, ComparedToken, ComparisonHint, ComparisonStatus, ComparisonView,
    SourceRowView,
};
pub use context::{
    browse_context, compatible_recommendation, compatible_recommendation_in, item_context,
    recommendation_matches, recommendation_mode, BrowseContext,
};
pub(crate) use head::rank_label;
pub use head::{HeadView, MetaView, Provenance};
pub use import::{
    auto_import, import_feedback, runes_import_log, spells_import_log, ImportOutcome, ImportPlan,
    RunesImport, SpellsImport,
};
pub use js::finite;
pub use js::locale_number;
pub(crate) use js::{games_text, js_text};
pub use matchups::{matchups_view_for_role, MatchupRow, MatchupSide, MatchupsView};
pub(crate) use render::{icon_row, list, without_win_rate};
pub use render::{
    item_options, stat_tag, BodyText, CardView, CompletedView, Diagnostic, HiddenSections,
    HostView, IconPart, Img, OptionRow, RecView, RenderCtx, SpellRow, Stat, Sticky, TierGroup,
    TierItem, TiersView, VariantCard, VariantsView,
};
pub use runes::{
    runes_view, RuneBoard, RuneColumn, RuneOptionView, RunePageView, RuneSlotView, RuneTab,
    RunesView, ShardOption, SHARD_ROWS,
};
pub(crate) use skills::skills_view;
pub use skills::{PrioItem, SkillGridRow, SkillHead, SkillsView};
pub use visibility::{
    element_key, element_on, is_alt_game_mode, legacy_element_writes, mode_hides_runes, visibility,
    Visibility, VisibilityInput, ELEMENTS, LEGACY_ITEMS_KEY,
};
