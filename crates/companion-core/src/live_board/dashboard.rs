//! The customize block of the live tab (ui/main.js from `LAYOUT_KEY` to
//! `setupDashboard`, plus the parts of ui/tab-router.js that touch it): the
//! card order of the two columns, the hidden attribute of every card with its
//! two meanings (the user's choice and runtime data), the drawer of hidden
//! widgets, the toast with its one-step undo, the drag and the keyboard
//! moves, and the edit mode of the customize button.
//!
//! The DOM order is state here, as it is on the page: `mountLiveOrder`
//! re-appends every card to its column, and the page moves the very same
//! nodes. The app performs those moves at the moments this model counts
//! them (`order_epoch`), so focus and image state behave as on the old page.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::i18n::{t, Lang};
use crate::layout::{sanitize_live_order, LAYOUT_DEFAULT, LIVE_LEFT_COUNT};
use crate::prefs::{keys, Mutation, PrefStore};

/// The Mayhem card: runtime visibility like the other cards, but no place in
/// the order (it is no `data-reorder` card).
pub const MAYHEM_CARD: &str = "live-mayhem";

/// The cards whose `hidden` attribute this model owns, in markup order.
pub const CARDS: [&str; 7] = [
    "live-runes-card",
    "live-skills-card",
    "live-matchups",
    "live-card",
    "live-spells-card",
    "live-power-card",
    MAYHEM_CARD,
];

/// The toast of the dashboard (`showDashboardToast`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Toast {
    /// The i18n key of the message; `None` before the first toast.
    pub key: Option<&'static str>,
    pub undo: bool,
    pub hidden: bool,
    /// Moves with every toast: a hide timer of an older toast does nothing.
    pub generation: u64,
}

/// One entry of the drawer: a hidden card, its title as the drawer was built
/// and the order its "Add" restores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widget {
    pub id: String,
    pub label: String,
    final_order: Vec<String>,
}

/// Where the focus goes after a customize action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// `document.activeElement` is remembered when the drawer opens.
    Remember,
    /// The drawer's close button.
    CloseButton,
    /// The element remembered at the opening, or the customize button.
    Restore,
    /// The customize button.
    Button,
}

/// A rectangle of a card as the browser laid it out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Drag {
    card: String,
    start: (f64, f64),
    moved: bool,
}

/// What a customize action asks the page for besides its own state.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Actions {
    pub mutations: Vec<Mutation>,
    pub logs: Vec<String>,
    pub focus: Vec<Focus>,
    /// The toast was shown anew: its hide timer starts.
    pub toast: bool,
    /// The live tab should become the active tab.
    pub open_live_tab: bool,
}

/// The customize state of the live board.
#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    /// `body.edit-mode`.
    pub editing: bool,
    /// The reorderable cards of the two columns, in DOM order.
    pub left: Vec<String>,
    pub right: Vec<String>,
    /// The Mayhem card stands first in the right column once the first mount
    /// re-appended the other cards behind it.
    pub mayhem_first: bool,
    hidden: BTreeMap<String, bool>,
    runtime: BTreeMap<String, bool>,
    /// `#live-rec[hidden]`.
    pub board_hidden: bool,
    /// `#customize-drawer`: open (class `open`, not hidden).
    pub drawer_open: bool,
    pub widgets: Vec<Widget>,
    pub toast: Toast,
    /// The customize button: its label key and `aria-pressed`, as the last
    /// sync left them.
    pub button_key: &'static str,
    pub button_pressed: bool,
    pending_undo: Option<(Option<String>, Option<String>)>,
    drag: Option<Drag>,
    /// The card being dragged and the card under it.
    pub dragging: Option<String>,
    pub drop_target: Option<String>,
    /// How often the drawer was rebuilt (`applyLayoutOrder`) and the cards
    /// re-appended (`mountLiveOrder`).
    pub drawer_epoch: u64,
    pub order_epoch: u64,
}

impl Default for Dashboard {
    fn default() -> Self {
        Self::new()
    }
}

/// `LolData.readJSON(key, fallback)`: an absent key or `null` reads as the
/// fallback; a value that does not parse is removed and reads as the
/// fallback too.
pub(crate) fn read_json(
    store: &mut PrefStore,
    key: &str,
    out: &mut Vec<Mutation>,
) -> Option<Value> {
    let text = store.get(key)?.to_owned();
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Null) => None,
        Ok(value) => Some(value),
        Err(_) => {
            out.extend(store.remove_item(key));
            None
        }
    }
}

/// The ids of a stored list; a value that is no array holds none.
fn id_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| match item {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The title of a card in the drawer: the text of its heading without the
/// tag, in the language of the moment the drawer is built.
pub fn card_title(id: &str, lang: Lang) -> String {
    let key = match id {
        "live-runes-card" => "live.runes",
        "live-skills-card" => "live.abilityOrder",
        "live-matchups" => "rec.matchups",
        "live-card" => "live.nextBuy",
        "live-spells-card" => "live.spells",
        "live-power-card" => "live.powerSpikes",
        _ => return id.to_owned(),
    };
    t(key, lang).trim().to_owned()
}

impl Dashboard {
    /// The board as ui/index.html has it, before `setupDashboard`.
    pub fn new() -> Self {
        let hidden = CARDS
            .iter()
            .map(|id| {
                let markup_hidden = matches!(*id, "live-matchups" | "live-card" | MAYHEM_CARD);
                ((*id).to_owned(), markup_hidden)
            })
            .collect();
        Self {
            editing: false,
            left: LAYOUT_DEFAULT[..LIVE_LEFT_COUNT]
                .iter()
                .map(|id| (*id).to_owned())
                .collect(),
            right: LAYOUT_DEFAULT[LIVE_LEFT_COUNT..]
                .iter()
                .map(|id| (*id).to_owned())
                .collect(),
            mayhem_first: false,
            hidden,
            runtime: LAYOUT_DEFAULT
                .iter()
                .map(|id| ((*id).to_owned(), false))
                .collect(),
            board_hidden: true,
            drawer_open: false,
            widgets: Vec::new(),
            toast: Toast {
                hidden: true,
                ..Toast::default()
            },
            button_key: "customize.button",
            button_pressed: false,
            pending_undo: None,
            drag: None,
            dragging: None,
            drop_target: None,
            drawer_epoch: 0,
            order_epoch: 0,
        }
    }

    /// The `hidden` attribute of a card.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.get(id).copied().unwrap_or(true)
    }

    /// The runtime visibility of a card (`dashboardRuntimeVisible`).
    fn runtime_visible(&self, id: &str) -> bool {
        self.runtime.get(id) == Some(&true)
    }

    /// `liveOrderedCards()`: the cards in DOM order, left then right.
    pub fn ordered(&self) -> Vec<String> {
        self.left.iter().chain(self.right.iter()).cloned().collect()
    }

    // ---- visibility ---------------------------------------------------------------------

    /// `isWidgetUserHidden(id)` over an already-read stored value.
    fn user_hidden_listed(value: Option<&Value>, id: &str) -> bool {
        match value {
            Some(Value::Array(items)) => items.iter().any(|item| item.as_str() == Some(id)),
            // `String#includes` of a stored string.
            Some(Value::String(text)) => text.contains(id),
            _ => false,
        }
    }

    /// `isWidgetUserHidden(id)`.
    fn user_hidden(store: &mut PrefStore, id: &str, out: &mut Vec<Mutation>) -> bool {
        Self::user_hidden_listed(read_json(store, keys::LIVE_HIDDEN_V1, out).as_ref(), id)
    }

    /// `syncLiveBoardVisibility()`.
    pub(crate) fn sync_board(&mut self) {
        let any_shown = LAYOUT_DEFAULT
            .iter()
            .copied()
            .chain([MAYHEM_CARD])
            .any(|id| !self.is_hidden(id));
        self.board_hidden = !self.editing && !any_shown;
    }

    /// `applyDashboardCardVisibility(id)`.
    fn apply_card(&mut self, store: &mut PrefStore, id: &str, out: &mut Vec<Mutation>) {
        let hidden = Self::user_hidden(store, id, out)
            || crate::layout::card_hidden(false, self.editing, self.runtime_visible(id));
        self.hidden.insert(id.to_owned(), hidden);
        self.sync_board();
    }

    /// `setDashboardCardRuntimeVisible(id, visible)`.
    pub(crate) fn set_runtime(
        &mut self,
        store: &mut PrefStore,
        id: &str,
        visible: bool,
        out: &mut Vec<Mutation>,
    ) {
        self.runtime.insert(id.to_owned(), visible);
        self.apply_card(store, id, out);
    }

    /// `applyDashboardRuntimeVisibility()`. The stored hidden list is read
    /// once for the whole pass; a corrupt entry is removed by that one read,
    /// before any card's visibility is recomputed from it.
    fn apply_runtime(&mut self, store: &mut PrefStore, out: &mut Vec<Mutation>) {
        let stored = read_json(store, keys::LIVE_HIDDEN_V1, out);
        for id in LAYOUT_DEFAULT {
            let hidden = Self::user_hidden_listed(stored.as_ref(), id)
                || crate::layout::card_hidden(false, self.editing, self.runtime_visible(id));
            self.hidden.insert(id.to_owned(), hidden);
        }
        self.sync_board();
    }

    // ---- order --------------------------------------------------------------------------

    /// `mountLiveOrder(order)`: the first three ids go left, the rest right.
    fn mount(&mut self, order: &[String]) {
        let final_order = sanitize_live_order(Some(order), &self.ordered());
        self.left = final_order.iter().take(LIVE_LEFT_COUNT).cloned().collect();
        self.right = final_order.iter().skip(LIVE_LEFT_COUNT).cloned().collect();
        self.mayhem_first = true;
        self.order_epoch += 1;
    }

    /// `saveLayout()`: the DOM order and the drawer's widgets.
    fn save(&mut self, store: &mut PrefStore, out: &mut Vec<Mutation>) {
        let order = Value::from(self.ordered());
        out.extend(store.set_item(keys::LIVE_LAYOUT_V1, &order.to_string()));
        let hidden: Vec<String> = self
            .widgets
            .iter()
            .map(|widget| widget.id.clone())
            .collect();
        out.extend(store.set_item(keys::LIVE_HIDDEN_V1, &Value::from(hidden).to_string()));
    }

    /// `applyLayoutOrder(order)`: the stored order (or `order`) is mounted,
    /// the user's hidden cards get their drawer entries — in the DOM order the
    /// cards had before the mount — and the runtime visibility applies.
    fn apply_layout(
        &mut self,
        store: &mut PrefStore,
        order: Option<&[String]>,
        lang: Lang,
        out: &mut Vec<Mutation>,
    ) {
        self.widgets.clear();
        let cards = self.ordered();
        let saved: Vec<String> = match order {
            Some(order) => order.to_vec(),
            None => match read_json(store, keys::LIVE_LAYOUT_V1, out) {
                Some(Value::Array(items)) => id_list(Some(&Value::Array(items))),
                // A stored value that is no list sanitizes to the default.
                Some(_) => Vec::new(),
                None => LAYOUT_DEFAULT.iter().map(|id| (*id).to_owned()).collect(),
            },
        };
        let hidden = id_list(read_json(store, keys::LIVE_HIDDEN_V1, out).as_ref());
        let final_order = sanitize_live_order(Some(&saved), &cards);
        self.mount(&final_order);
        for id in &cards {
            // The hidden flags recompute in apply_runtime below; writing
            // them here would only be overwritten for every card in `cards`.
            let user_hidden = hidden.contains(id) && final_order.contains(id);
            if user_hidden {
                self.widgets.push(Widget {
                    id: id.clone(),
                    label: card_title(id, lang),
                    final_order: final_order.clone(),
                });
            }
        }
        self.drawer_epoch += 1;
        self.apply_runtime(store, out);
    }

    /// `moveCardRelative(card, target, after)`.
    fn move_relative(&mut self, card: &str, target: &str, after: bool) {
        let mut order = self.ordered();
        let Some(from) = order.iter().position(|id| id == card) else {
            return;
        };
        order.remove(from);
        let Some(index) = order.iter().position(|id| id == target) else {
            return;
        };
        order.insert(index + usize::from(after), card.to_owned());
        self.mount(&order);
    }

    // ---- toast --------------------------------------------------------------------------

    /// `snapshotLayoutForUndo()`: storage still holds the state before the
    /// change.
    fn snapshot(&mut self, store: &PrefStore) {
        self.pending_undo = Some((
            store.get(keys::LIVE_LAYOUT_V1).map(str::to_owned),
            store.get(keys::LIVE_HIDDEN_V1).map(str::to_owned),
        ));
    }

    /// `showDashboardToast(key, withUndo)`.
    fn show_toast(&mut self, key: &'static str, undo: bool, actions: &mut Actions) {
        self.toast.key = Some(key);
        self.toast.undo = undo;
        self.toast.hidden = false;
        self.toast.generation += 1;
        actions.toast = true;
    }

    /// The five seconds of the toast ran out.
    pub(crate) fn toast_expired(&mut self, generation: u64) {
        if generation == self.toast.generation {
            self.toast.hidden = true;
        }
    }

    /// The undo button of the toast.
    pub(crate) fn undo_clicked(&mut self, store: &mut PrefStore, lang: Lang) -> Actions {
        let mut actions = Actions::default();
        self.toast.hidden = true;
        let Some((layout, hidden)) = self.pending_undo.take() else {
            return actions;
        };
        let out = &mut actions.mutations;
        match layout {
            None => out.extend(store.remove_item(keys::LIVE_LAYOUT_V1)),
            Some(value) => out.extend(store.set_item(keys::LIVE_LAYOUT_V1, &value)),
        }
        match hidden {
            None => out.extend(store.remove_item(keys::LIVE_HIDDEN_V1)),
            Some(value) => out.extend(store.set_item(keys::LIVE_HIDDEN_V1, &value)),
        }
        self.apply_layout(store, None, lang, &mut actions.mutations);
        self.show_toast("customize.restoredToast", false, &mut actions);
        actions
    }

    /// `resetLayout()` (the reset button of the settings).
    pub(crate) fn reset(&mut self, store: &mut PrefStore, lang: Lang) -> Actions {
        let mut actions = Actions::default();
        self.snapshot(store);
        actions
            .mutations
            .extend(store.remove_item(keys::LIVE_LAYOUT_V1));
        actions
            .mutations
            .extend(store.remove_item(keys::LIVE_HIDDEN_V1));
        let default: Vec<String> = LAYOUT_DEFAULT.iter().map(|id| (*id).to_owned()).collect();
        self.apply_layout(store, Some(&default), lang, &mut actions.mutations);
        self.show_toast("customize.resetToast", true, &mut actions);
        actions.logs.push("Layout zurückgesetzt.".to_owned());
        actions
    }

    // ---- the drawer ---------------------------------------------------------------------

    /// `syncCustomizeBtn()`.
    fn sync_button(&mut self) {
        self.button_pressed = self.editing;
        self.button_key = if self.editing {
            "customize.done"
        } else {
            "customize.button"
        };
    }

    /// The drawer lists the hidden widgets by their language-dependent title
    /// (`card_title`); a live language switch retitles them without rebuilding
    /// the layout. Without this the customize drawer kept the build language
    /// until the tab was reopened.
    pub(crate) fn relabel(&mut self, lang: Lang) {
        for widget in &mut self.widgets {
            widget.label = card_title(&widget.id, lang);
        }
    }

    /// `setupDashboard()` at the start of the page: the stored layout and
    /// the button state.
    pub fn setup(&mut self, store: &mut PrefStore, lang: Lang) -> Vec<Mutation> {
        let mut out = Vec::new();
        self.apply_layout(store, None, lang, &mut out);
        self.sync_button();
        out
    }

    /// The customize button: edit mode on (the drawer opens) or off.
    pub(crate) fn toggle(
        &mut self,
        store: &mut PrefStore,
        lang: Lang,
        live_active: bool,
    ) -> Actions {
        self.editing = !self.editing;
        if self.editing {
            let mut actions = Actions::default();
            actions.focus.push(Focus::Remember);
            self.apply_layout(store, None, lang, &mut actions.mutations);
            self.drawer_open = true;
            self.sync_button();
            actions.open_live_tab = !live_active;
            actions.focus.push(Focus::CloseButton);
            actions
        } else {
            // The class is already gone; the close keeps it so.
            self.close(store, Focus::Restore)
        }
    }

    /// `closeCustomizeDrawer()` (`focus` = `Restore`) and the document's
    /// Escape of ui/tab-router.js (`focus` = `Button`).
    pub(crate) fn close(&mut self, store: &mut PrefStore, focus: Focus) -> Actions {
        let mut actions = Actions::default();
        self.editing = false;
        self.drawer_open = false;
        self.save(store, &mut actions.mutations);
        self.apply_runtime(store, &mut actions.mutations);
        self.sync_button();
        actions.focus.push(focus);
        actions
    }

    /// The drawer's own Escape (`drawer.onkeydown`).
    pub(crate) fn escape_in_drawer(&mut self, store: &mut PrefStore) -> Actions {
        self.close(store, Focus::Restore)
    }

    /// The document's Escape of ui/tab-router.js: only an open drawer closes.
    pub(crate) fn escape_in_document(&mut self, store: &mut PrefStore) -> Actions {
        if !self.drawer_open {
            return Actions::default();
        }
        self.close(store, Focus::Button)
    }

    /// `switchTab(name)` away from the live tab ends the edit mode without
    /// touching the button.
    pub(crate) fn left_live_tab(&mut self, store: &mut PrefStore) -> Vec<Mutation> {
        let mut out = Vec::new();
        if !self.editing {
            return out;
        }
        self.editing = false;
        self.drawer_open = false;
        self.save(store, &mut out);
        self.apply_runtime(store, &mut out);
        out
    }

    /// The ✕ of a card.
    pub(crate) fn hide_card(&mut self, store: &mut PrefStore, id: &str, lang: Lang) -> Actions {
        let mut actions = Actions::default();
        if !self.editing {
            return actions;
        }
        self.snapshot(store);
        let out = &mut actions.mutations;
        let mut hidden = id_list(read_json(store, keys::LIVE_HIDDEN_V1, out).as_ref());
        if !hidden.iter().any(|known| known == id) {
            hidden.push(id.to_owned());
            out.extend(store.set_item(keys::LIVE_HIDDEN_V1, &Value::from(hidden).to_string()));
        }
        self.hidden.insert(id.to_owned(), true);
        self.apply_layout(store, None, lang, &mut actions.mutations);
        self.save(store, &mut actions.mutations);
        self.show_toast("customize.hiddenToast", true, &mut actions);
        actions
    }

    /// The "Add" of a drawer entry.
    pub(crate) fn restore_card(&mut self, store: &mut PrefStore, id: &str, lang: Lang) -> Actions {
        let mut actions = Actions::default();
        let Some(widget) = self.widgets.iter().find(|widget| widget.id == id).cloned() else {
            return actions;
        };
        let out = &mut actions.mutations;
        let next: Vec<String> = id_list(read_json(store, keys::LIVE_HIDDEN_V1, out).as_ref())
            .into_iter()
            .filter(|known| known != id)
            .collect();
        out.extend(store.set_item(keys::LIVE_HIDDEN_V1, &Value::from(next).to_string()));
        self.apply_layout(
            store,
            Some(&widget.final_order),
            lang,
            &mut actions.mutations,
        );
        self.save(store, &mut actions.mutations);
        actions
    }

    /// ▲ (`dir` −1) and ▼ (`dir` 1): one place among the visible cards.
    pub(crate) fn move_card(&mut self, store: &mut PrefStore, id: &str, dir: i64) -> Actions {
        let mut actions = Actions::default();
        if !self.editing {
            return actions;
        }
        let visible: Vec<String> = self
            .ordered()
            .into_iter()
            .filter(|card| !self.is_hidden(card))
            .collect();
        let Some(index) = visible.iter().position(|card| card == id) else {
            return actions;
        };
        let target = index as i64 + dir;
        let Some(target) = usize::try_from(target).ok().and_then(|i| visible.get(i)) else {
            return actions;
        };
        let target = target.clone();
        self.snapshot(store);
        self.move_relative(id, &target, dir > 0);
        self.save(store, &mut actions.mutations);
        self.show_toast("customize.reorderToast", true, &mut actions);
        actions
    }

    // ---- the drag -----------------------------------------------------------------------

    /// `pointerdown` on the drag handle of `card`.
    pub(crate) fn drag_start(&mut self, card: &str, x: f64, y: f64) -> bool {
        if self.drag.is_some() || !self.editing {
            return false;
        }
        self.drag = Some(Drag {
            card: card.to_owned(),
            start: (x, y),
            moved: false,
        });
        self.dragging = Some(card.to_owned());
        true
    }

    /// `pointermove`: past four pixels the card follows the pointer; the
    /// closest visible card decides the place, its upper or lower half before
    /// or after it. `rects` are the boxes of the cards as laid out now.
    pub(crate) fn drag_move(&mut self, x: f64, y: f64, rects: &BTreeMap<String, Rect>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if !drag.moved && (y - drag.start.1).abs() < 4.0 && (x - drag.start.0).abs() < 4.0 {
            return;
        }
        drag.moved = true;
        let card = drag.card.clone();
        let others: Vec<String> = self
            .ordered()
            .into_iter()
            .filter(|other| *other != card && !self.is_hidden(other))
            .collect();
        let rect_of = |id: &str| rects.get(id).copied().unwrap_or_default();
        let mut closest: Option<&String> = None;
        let mut best = f64::INFINITY;
        for other in &others {
            let rect = rect_of(other);
            let cx = rect.left + rect.width / 2.0;
            let cy = rect.top + rect.height / 2.0;
            let distance = (x - cx).powi(2) + (y - cy).powi(2);
            if distance < best {
                best = distance;
                closest = Some(other);
            }
        }
        if let Some(closest) = closest.cloned() {
            let rect = rect_of(&closest);
            let after = y > rect.top + rect.height / 2.0;
            self.drop_target = Some(closest.clone());
            self.move_relative(&card, &closest, after);
        }
    }

    /// `pointerup` / `pointercancel`: a moved card is saved.
    pub(crate) fn drag_end(&mut self, store: &mut PrefStore) -> Actions {
        let mut actions = Actions::default();
        let Some(drag) = self.drag.take() else {
            return actions;
        };
        self.dragging = None;
        self.drop_target = None;
        if drag.moved {
            self.snapshot(store);
            self.save(store, &mut actions.mutations);
            self.show_toast("customize.reorderToast", true, &mut actions);
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(entries: &[(&str, &str)]) -> PrefStore {
        PrefStore::with_snapshot("main", entries.iter().map(|(k, v)| (*k, *v)))
    }

    #[test]
    fn the_first_mount_puts_the_mayhem_card_ahead_of_the_right_column() {
        let mut board = Dashboard::new();
        assert!(!board.mayhem_first);
        let mut prefs = store(&[]);
        let writes = board.setup(&mut prefs, Lang::En);
        assert!(writes.is_empty());
        assert!(board.mayhem_first);
        assert_eq!(board.order_epoch, 1);
        assert!(board.board_hidden, "nothing has runtime data yet");
    }

    #[test]
    fn a_corrupt_stored_layout_is_removed_and_the_default_applies() {
        let mut board = Dashboard::new();
        let mut prefs = store(&[
            (keys::LIVE_LAYOUT_V1, "{nope"),
            (keys::LIVE_HIDDEN_V1, "[x"),
        ]);
        let writes = board.setup(&mut prefs, Lang::En);
        let keys: Vec<&str> = writes.iter().map(|m| m.change.key.as_str()).collect();
        assert_eq!(keys, [keys::LIVE_LAYOUT_V1, keys::LIVE_HIDDEN_V1]);
        assert_eq!(board.ordered(), LAYOUT_DEFAULT.map(str::to_owned));
    }

    #[test]
    fn the_drawer_lists_hidden_cards_in_the_order_before_the_mount() {
        let mut board = Dashboard::new();
        let mut prefs = store(&[
            (keys::LIVE_LAYOUT_V1, r#"["live-power-card","live-card"]"#),
            (
                keys::LIVE_HIDDEN_V1,
                r#"["live-power-card","live-runes-card"]"#,
            ),
        ]);
        board.setup(&mut prefs, Lang::De);
        let ids: Vec<&str> = board.widgets.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["live-runes-card", "live-power-card"]);
        assert_eq!(board.left[0], "live-power-card");
        assert_eq!(board.widgets[0].label, "Runen");
    }

    #[test]
    fn the_timer_of_an_older_toast_leaves_the_newer_one_standing() {
        let mut board = Dashboard::new();
        let mut actions = Actions::default();
        board.show_toast("customize.hiddenToast", true, &mut actions);
        let first = board.toast.generation;
        board.show_toast("customize.reorderToast", true, &mut actions);
        board.toast_expired(first);
        assert!(!board.toast.hidden, "the first toast's timer was cleared");
        board.toast_expired(board.toast.generation);
        assert!(board.toast.hidden);
    }

    #[test]
    fn the_drag_needs_four_pixels_and_follows_the_closest_card() {
        let mut board = Dashboard::new();
        let mut prefs = store(&[]);
        board.setup(&mut prefs, Lang::En);
        board.editing = true;
        board.apply_runtime(&mut prefs, &mut Vec::new());
        let rects: BTreeMap<String, Rect> = board
            .ordered()
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let (column, row) = (index / 3, index % 3);
                let rect = Rect {
                    left: column as f64 * 500.0,
                    top: row as f64 * 100.0,
                    width: 400.0,
                    height: 80.0,
                };
                (id.clone(), rect)
            })
            .collect();
        assert!(board.drag_start("live-matchups", 50.0, 240.0));
        board.drag_move(52.0, 241.0, &rects);
        assert_eq!(board.order_epoch, 1, "a jitter moves nothing");
        board.drag_move(50.0, 10.0, &rects);
        assert_eq!(board.left[0], "live-matchups");
        let actions = board.drag_end(&mut prefs);
        assert!(actions.toast);
        assert_eq!(
            prefs.get(keys::LIVE_LAYOUT_V1),
            Some(
                r#"["live-matchups","live-runes-card","live-skills-card","live-card","live-spells-card","live-power-card"]"#
            )
        );
    }
}
