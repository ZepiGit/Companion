//! The quick pick: compact champion tiles (favorites, the last pick, the most
//! played champions of the recent matches, mastery) above the tier list, with
//! an "all champions" expansion. The tile choice is `quick_pick_ids` of the
//! model; this module adds the profile chain that feeds it, the markup of
//! `#quick-pick` and the star/expand handlers.

use std::collections::HashMap;

use companion_core::assets_url::Assets;
use companion_core::champs_model::{quick_pick_all_ids, quick_pick_ids, ProfileUsage};
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::sequence::LoadSequence;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::{select_champion, ChampsCtx, GameImg, StateCell};
use crate::data::champion;
use crate::i18n_ctx;
use crate::state::AppState;

/// The profile of the quick pick with the number of the load that filled it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileState {
    seq: LoadSequence,
    pub usage: Option<ProfileUsage>,
}

impl ProfileState {
    pub fn begin(&mut self) -> u64 {
        self.seq.begin()
    }

    /// Applies a finished load; an answer of an older load is dropped.
    pub fn apply(&mut self, seq: u64, usage: Option<ProfileUsage>) -> bool {
        if !self.seq.is_current(seq) {
            return false;
        }
        self.usage = usage;
        true
    }

    /// The client went away: no profile, and no load in flight may restore it.
    pub fn reset(&mut self) {
        self.seq.begin();
        self.usage = None;
    }
}

/// `data && (data.mastery || data.matches) ? data : null`, reduced to what
/// the tiles read: the champion of every recent match and the mastery rows.
pub fn profile_usage(value: &Value) -> Option<ProfileUsage> {
    let object = value.as_object()?;
    let matches = object.get("matches").and_then(Value::as_array);
    let mastery = object.get("mastery").and_then(Value::as_array);
    if matches.is_none() && mastery.is_none() {
        return None;
    }
    Some(ProfileUsage {
        match_champions: matches
            .map(|rows| {
                rows.iter()
                    .map(|row| row["championId"].as_i64().unwrap_or(0))
                    .collect()
            })
            .unwrap_or_default(),
        mastery: mastery
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        (
                            row["championId"].as_i64().unwrap_or(0),
                            row["points"].as_f64().unwrap_or(0.0),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// One profile load for the quick pick; a failure reads as "no profile".
pub async fn run_profile_load(
    cell: &impl StateCell<ProfileState>,
    backend: &impl Backend,
    seq: u64,
) {
    let usage = backend
        .invoke(CommandName::GetProfile, json!({}))
        .await
        .ok()
        .and_then(|value| profile_usage(&value));
    cell.with_state(|profile| profile.apply(seq, usage));
}

/// One tile of the grids.
#[derive(Debug, Clone, PartialEq)]
pub struct QpTile {
    pub id: i64,
    pub name: String,
    pub icon: Option<String>,
    pub fav: bool,
}

/// The tiles of `ids`, with the names looked up in `names` (an id the meta
/// does not know shows its number).
fn tiles_of(
    ids: &[i64],
    names: &HashMap<i64, &str>,
    favorites: &[i64],
    assets: &Assets,
) -> Vec<QpTile> {
    ids.iter()
        .map(|id| QpTile {
            id: *id,
            name: names
                .get(id)
                .map_or_else(|| id.to_string(), |name| (*name).to_owned()),
            icon: assets.champ_icon_url(*id),
            fav: favorites.contains(id),
        })
        .collect()
}

/// What the tiles read from the store.
#[derive(Clone, PartialEq)]
struct Stored {
    favorites: Vec<i64>,
    last: Option<i64>,
    open: bool,
}

#[component]
pub fn QuickPick() -> Element {
    let state = use_context::<AppState>();
    let ctx = use_context::<ChampsCtx>();
    // The store is read through memos: a write of another key (a pick in
    // champ select, an overlay setting) neither renders the tiles again nor
    // builds them anew.
    let lang = use_memo({
        let state = state.clone();
        move || state.lang()
    });
    let stored = use_memo({
        let state = state.clone();
        move || {
            let prefs = state.prefs();
            let prefs = prefs.read();
            let mut store = crate::data::Peek(&prefs);
            Stored {
                favorites: champion::fav_champs(&mut store),
                last: champion::last_champ(&mut store).map(|pick| pick.id),
                open: prefs.get(PrefKeys::QUICK_PICK_OPEN_V1) == Some("1"),
            }
        }
    });
    let grids = use_memo({
        let profile = state.data.champs.profile;
        move || {
            let stored = stored.read();
            let champs = ctx.champs.read();
            let assets = ctx.assets.read();
            let names: HashMap<i64, &str> = champs
                .iter()
                .map(|champ| (champ.id, champ.name.as_str()))
                .collect();
            let known = |id: i64| names.contains_key(&id);
            let ids = quick_pick_ids(
                &known,
                &stored.favorites,
                stored.last,
                profile.read().usage.as_ref(),
            );
            let tiles = tiles_of(&ids, &names, &stored.favorites, &assets.0);
            // The expanded grid only exists while the panel is open and has
            // tiles.
            let all_tiles = if stored.open && !ids.is_empty() {
                let all_ids =
                    quick_pick_all_ids(&champs, &stored.favorites, Some(&ctx.ranks.read()));
                tiles_of(&all_ids, &names, &stored.favorites, &assets.0)
            } else {
                Vec::new()
            };
            (tiles, all_tiles)
        }
    });

    let lang = *lang.read();
    let open = stored.read().open;
    let (tiles, all_tiles) = grids.read().clone();
    let toggle_state = state.clone();
    let select_state = state.clone();
    let star_state = state.clone();
    rsx! {
        QuickPickView {
            tiles,
            all_tiles,
            open,
            lang,
            on_toggle: move |_| {
                toggle_state.set_pref(PrefKeys::QUICK_PICK_OPEN_V1, if open { "0" } else { "1" });
            },
            on_select: move |id: i64| {
                let champion = ctx.champs.peek().iter().find(|champ| champ.id == id).cloned();
                if let Some(champion) = champion {
                    select_champion(&select_state, &champion);
                }
            },
            on_star: move |id: i64| champion::toggle_favorite(&star_state, id),
        }
    }
}

/// The markup of `#quick-pick`; hidden while there is nothing to suggest.
#[component]
pub fn QuickPickView(
    tiles: Vec<QpTile>,
    all_tiles: Vec<QpTile>,
    open: bool,
    lang: Lang,
    on_toggle: EventHandler<()>,
    on_select: EventHandler<i64>,
    on_star: EventHandler<i64>,
) -> Element {
    let toggle_key = if open { "qp.hideAll" } else { "qp.showAll" };
    rsx! {
        div { class: "quick-pick", id: "quick-pick", hidden: tiles.is_empty(),
            div { class: "qp-head",
                span { class: "qp-title", "data-i18n": "qp.title", {i18n_ctx::tr(lang, "qp.title").as_ref()} }
                button {
                    "type": "button",
                    id: "qp-toggle",
                    class: "qp-toggle",
                    aria_expanded: if open { "true" } else { "false" },
                    aria_controls: "qp-all",
                    onclick: move |_| on_toggle.call(()),
                    span { class: "qp-toggle-label", "data-i18n": "{toggle_key}", {i18n_ctx::tr(lang, toggle_key).as_ref()} }
                    span { class: "qp-toggle-caret", "aria-hidden": "true", "▾" }
                }
            }
            div { class: "qp-grid", id: "qp-grid",
                for tile in tiles.iter() {
                    QpTileView { key: "{tile.id}", tile: tile.clone(), lang, on_select, on_star }
                }
            }
            div { class: "qp-all", id: "qp-all", hidden: !open,
                div { class: "qp-grid qp-grid-all", id: "qp-all-grid",
                    for tile in all_tiles.iter() {
                        QpTileView { key: "{tile.id}", tile: tile.clone(), lang, on_select, on_star }
                    }
                }
            }
        }
    }
}

/// One champion tile: the tile selects the champion, the star is its own
/// button (favorite, `aria-pressed`) that never selects. No nested button.
#[component]
fn QpTileView(
    tile: QpTile,
    lang: Lang,
    on_select: EventHandler<i64>,
    on_star: EventHandler<i64>,
) -> Element {
    let id = tile.id;
    let fav_key = if tile.fav { "qp.unfav" } else { "qp.fav" };
    let fav_label = i18n_ctx::tr(lang, fav_key).into_owned();
    rsx! {
        div {
            class: "qp-tile",
            aria_label: "{tile.name}",
            onclick: move |_| on_select.call(id),
            onkeydown: move |event| {
                if event.is_auto_repeating() {
                    return;
                }
                let key = event.key();
                if key == dioxus::html::Key::Enter || key == dioxus::html::Key::Character(" ".to_owned()) {
                    event.prevent_default();
                    on_select.call(id);
                }
            },
            GameImg { url: tile.icon.clone(), class: "qp-tile-icon".to_owned(), title: Some(tile.name.clone()) }
            span { class: "qp-tile-name", "{tile.name}" }
            button {
                class: if tile.fav { "qp-star on" } else { "qp-star" },
                "type": "button",
                aria_pressed: if tile.fav { "true" } else { "false" },
                aria_label: "{fav_label}",
                title: "{fav_label}",
                onclick: move |event| {
                    // The star is not a champion selection.
                    event.stop_propagation();
                    event.prevent_default();
                    on_star.call(id);
                },
                span { class: "qp-star-glyph", "★" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    #[test]
    fn a_profile_needs_matches_or_mastery() {
        assert_eq!(profile_usage(&Value::Null), None);
        assert_eq!(profile_usage(&json!({})), None);
        assert_eq!(profile_usage(&json!({ "ranked": {} })), None);
        let usage = profile_usage(&json!({
            "matches": [{ "championId": 103 }, { "championId": 222 }, {}],
            "mastery": [{ "championId": 24, "points": 500 }, { "championId": 36 }],
        }))
        .expect("a profile with both");
        assert_eq!(usage.match_champions, [103, 222, 0]);
        assert_eq!(usage.mastery, [(24, 500.0), (36, 0.0)]);
        // An empty list is a profile too (`data.mastery || data.matches` is
        // truthy for an empty array).
        assert_eq!(
            profile_usage(&json!({ "matches": [] })),
            Some(ProfileUsage::default())
        );
    }

    #[test]
    fn a_stale_profile_answer_never_restores_a_reset_profile() {
        let mut profile = ProfileState::default();
        let seq = profile.begin();
        profile.reset();
        let usage = ProfileUsage {
            match_champions: vec![103],
            mastery: Vec::new(),
        };
        assert!(
            !profile.apply(seq, Some(usage.clone())),
            "the answer is stale"
        );
        assert_eq!(profile.usage, None);
        let seq = profile.begin();
        assert!(profile.apply(seq, Some(usage.clone())));
        assert_eq!(profile.usage, Some(usage));
    }

    #[test]
    fn a_newer_profile_load_wins_over_an_older_answer() {
        let mut profile = ProfileState::default();
        let old = profile.begin();
        let new = profile.begin();
        assert!(profile.apply(new, None));
        assert!(!profile.apply(old, Some(ProfileUsage::default())));
        assert_eq!(profile.usage, None);
    }

    /// Answers `get_profile` once, immediately.
    struct ProfileBackend(Result<Value, String>);

    impl Backend for ProfileBackend {
        async fn invoke(&self, cmd: CommandName, _args: Value) -> Result<Value, String> {
            assert_eq!(cmd, CommandName::GetProfile);
            self.0.clone()
        }

        fn subscribe(&self) -> impl futures_util::stream::Stream<Item = companion_ipc::AppEvent> {
            futures_util::stream::empty()
        }
    }

    fn wait_immediate<F: Future>(future: F) -> F::Output {
        let mut cx = Context::from_waker(Waker::noop());
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return output;
            }
        }
    }

    #[test]
    fn a_failed_profile_load_reads_as_no_profile() {
        let cell = RefCell::new(ProfileState::default());
        let seq = cell.with_state(ProfileState::begin);
        wait_immediate(run_profile_load(
            &cell,
            &ProfileBackend(Err("client disconnected".to_owned())),
            seq,
        ));
        assert_eq!(cell.borrow().usage, None);
        let seq = cell.with_state(ProfileState::begin);
        wait_immediate(run_profile_load(
            &cell,
            &ProfileBackend(Ok(
                json!({ "mastery": [{ "championId": 24, "points": 1 }] }),
            )),
            seq,
        ));
        assert_eq!(
            cell.borrow()
                .usage
                .as_ref()
                .map(|usage| usage.mastery.len()),
            Some(1)
        );
    }
}
