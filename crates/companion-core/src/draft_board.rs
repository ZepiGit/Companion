//! The draft board of the live tab (`#live-draft`) and the champ select part
//! of the topbar, ported from ui/main.js: the `gameflow` and `champ-select`
//! listeners with the `seq` rule, the board renderers (teams, bans, spells,
//! timer, the waiting state), the pick advisor, the lane matchup, the team
//! analysis (`normalizeDraftIntel` and the heuristics of
//! [`crate::draft`]), trinket and ward tips, the level plan, the lobby scout,
//! the running match (`updateMatchContext`) with its live recommendation
//! chain, and the banner's matchup chips and second line. Pinned against the
//! running JS through `tests/golden/draft_board.json`
//! (`tools/oracle/cases/draft_board.mjs`).
//!
//! The heuristic blocks stay marked as such: their badges are part of the
//! board markup the components reproduce.

pub mod banner;
pub mod context;
pub mod script;
pub mod session;
pub mod view;

pub use banner::{
    banner_matchup, resolve_champion, second_line, BannerEnv, BannerInputs, BannerView,
};
pub use context::{recommendation_matches, MatchContext};
pub use session::{champ_id, DraftSession, Effect, Env, LiveSignal, Outcome, Request};
pub use view::BoardView;
