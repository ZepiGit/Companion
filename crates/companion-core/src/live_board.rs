//! The live board of the live tab (`#live-rec`), the no-game hint
//! (`#live-empty`) and the customize drawer (`#customize-drawer`), ported
//! from ui/main.js and ui/tab-router.js: `renderLivePanel` with its card
//! renderers, the matchup card behind its signature gate, the next-buy card
//! (`updateGoldTarget`, over the gold logic of [`crate::build`]), the Mayhem
//! card (`renderLiveMayhem`, the live augment selection, the end-of-game
//! picks), the `live` listener's lifecycle writes (`currentChamp`, the skips
//! of a new match, the bought manual target) and the whole customize block
//! (order, hidden widgets, toast with undo, drag and keyboard moves, the
//! drawer's focus). Pinned against the running JS through
//! `tests/golden/live_board.json` (`tools/oracle/cases/live_board.mjs`).

pub mod board;
pub mod dashboard;
pub mod mayhem;
pub mod next_buy;
pub mod panel;
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub mod script;

pub use board::{live_event, Effect, Env, Hosts, LiveBoard, LiveEvent, MatchupsCard, Outcome};
pub use dashboard::{card_title, Dashboard, Focus, Rect, Toast, Widget, CARDS, MAYHEM_CARD};
pub use mayhem::{MayhemRow, MayhemView};
pub use next_buy::{ComponentRow, NextBuyView, TrackAria};
pub use panel::{
    ItemGroup, LiveAugment, LiveVariant, Note, PanelView, PowerRow, SkillsHost, SourceBar,
    SpellCombo, NOTE_CARDS,
};
