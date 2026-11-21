//! The live-tab loading list (`ui/loading-view.js`).
//!
//! A snapshot is kept only when its generation is newer, or the same
//! generation has not ended and its revision moved forward. An older
//! generation, a repeated revision, and anything after `active: false`
//! leave the accepted snapshot alone.

use companion_ipc::LoadingScreenSnapshot;
use dioxus::prelude::*;

/// `#live-loading`. Hidden until a snapshot of this generation is accepted
/// and the live switch is on. The list itself is the accepted snapshot.
#[component]
pub fn LoadingHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let gate = state.loading.read();
    let hidden = gate.snapshot().is_none();
    let players = gate
        .snapshot()
        .map(|snap| snap.players.clone())
        .unwrap_or_default();
    rsx! {
        div { id: "live-loading", hidden,
            for (index, player) in players.iter().enumerate() {
                div { key: "{index}", class: "lv-player",
                    "{player.name}"
                }
            }
        }
    }
}

/// The last snapshot the view accepted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingGate {
    generation: u64,
    revision: u64,
    ended: bool,
    snapshot: Option<LoadingScreenSnapshot>,
}

impl LoadingGate {
    /// `receive` (`ui/loading-view.js`). `false` when the payload is dropped.
    pub fn receive(&mut self, payload: &LoadingScreenSnapshot) -> bool {
        if payload.generation < 1 || payload.revision < 1 {
            return false;
        }
        if payload.generation < self.generation {
            return false;
        }
        if payload.generation == self.generation
            && (self.ended || payload.revision <= self.revision)
        {
            return false;
        }
        if payload.generation > self.generation {
            self.revision = 0;
            self.ended = false;
        }
        self.generation = payload.generation;
        self.revision = payload.revision;
        self.ended = self.ended || !payload.active;
        self.snapshot = payload.active.then(|| payload.clone());
        true
    }

    /// The snapshot the list may draw. `None` after the phase ended.
    pub fn snapshot(&self) -> Option<&LoadingScreenSnapshot> {
        self.snapshot.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_ipc::{LoadingLifecycle, LoadingPresentation};

    fn snap(generation: u64, revision: u64, active: bool) -> LoadingScreenSnapshot {
        LoadingScreenSnapshot {
            active,
            generation,
            revision,
            lifecycle: LoadingLifecycle::Loading,
            presentation: LoadingPresentation::Visible,
            reason: None,
            mode: None,
            map_id: None,
            players: Vec::new(),
        }
    }

    #[test]
    fn a_newer_revision_wins_and_an_older_one_changes_nothing() {
        let mut gate = LoadingGate::default();
        assert!(gate.receive(&snap(1, 1, true)));
        assert!(gate.receive(&snap(1, 2, true)));
        assert_eq!(gate.snapshot().map(|s| s.revision), Some(2));
        assert!(!gate.receive(&snap(1, 2, true)));
        assert!(!gate.receive(&snap(1, 1, true)));
        assert_eq!(gate.snapshot().map(|s| s.revision), Some(2));
        assert!(gate.receive(&snap(1, 3, false)));
        assert!(gate.snapshot().is_none());
        assert!(
            !gate.receive(&snap(1, 4, true)),
            "the generation already ended"
        );
        assert!(gate.receive(&snap(2, 1, true)));
        assert_eq!(
            gate.snapshot().map(|s| (s.generation, s.revision)),
            Some((2, 1))
        );
    }
}
