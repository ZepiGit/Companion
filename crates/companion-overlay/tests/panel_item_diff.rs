//! Oracle for the item value panel (`#itemdiff` in `ui/overlay.html`): the
//! carried item value of both teams, the signed difference, the kills and five
//! paired player rows.
//!
//! The texts and numbers come from the view the core crate records against the
//! running JS (`tests/golden/overlay_item_diff_view.json`); the scenarios below
//! take their `live` payloads from that file's cases, so the panel is judged
//! on the same ten players the Playwright spec draws. Each test names the JS
//! assertion or render branch it replaces (`ui/item-diff.js`,
//! `ui/tests/item-diff.test.mjs`, `tests/preview/overlay-w2.spec.js`).

mod common;
#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::{AssetVersions, ItemDiffView};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::skills::ChampionTable;
use companion_core::prefs::{Mutation, WriteCommand};
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{apply_event, OverlayApp, Shell};
use companion_overlay::catalog::{asset_versions_of, CatalogSync, Followed, ItemCatalog};
use companion_overlay::icons::IconCache;
use companion_overlay::panels::item_diff::{self, Colors};
use companion_overlay::store::OverlayState;
use companion_overlay::theme::{
    bundled_font_files, css_mono, has_bold, install_fonts_with, system_mono_path, FontFiles, Theme,
    CSS_MONO_FAMILY,
};
use companion_overlay::writes::WriteHost;
use egui::accesskit::Role;
use egui_kittest::{kittest::Queryable, Harness};
use serde_json::{json, Value};
use tokio::sync::Notify;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
}

/// The spec of a recorded case: its `live` payload, `champs` and `store`.
fn spec_of(id: &str) -> Value {
    let path = repo_root().join("crates/companion-core/tests/golden/overlay_item_diff_view.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the golden file exists"))
            .expect("the golden file is JSON");
    golden["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("golden case {id}"))["args"][0]
        .clone()
}

/// The `get_item_db` reply of the preview catalog behind the Playwright
/// overlay specs.
fn items_reply() -> Value {
    let path = repo_root().join("crates/companion-core/tests/fixtures/items-preview-16.18.1.json");
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("preview catalog exists"))
            .expect("preview catalog is JSON");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        "16.18.1",
        "en_US",
    )
    .expect("catalog normalizes");
    serde_json::to_value(db.items()).expect("items serialize")
}

/// The preview catalog, with the champions of `champs` (`{ id: slug }`) like
/// `get_static_meta` answers.
fn item_db(champs: &Value) -> ItemDb {
    let reply = items_reply();
    let champions: serde_json::Map<String, Value> = champs
        .as_object()
        .map(|champs| {
            champs
                .iter()
                .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
                .collect()
        })
        .unwrap_or_default();
    item_db_from_replies(&reply, Some(&json!({ "champions": champions })))
        .expect("the reply is an item table")
}

fn db_of(spec: &Value) -> ItemDb {
    item_db(&spec["champs"])
}

/// The champion table the shell holds for the case's `champs`, loaded apart
/// from the item table (`get_static_meta` against `get_item_db`).
fn champions_of(spec: &Value) -> ChampionTable {
    let champions: serde_json::Map<String, Value> = spec["champs"]
        .as_object()
        .map(|champs| {
            champs
                .iter()
                .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
                .collect()
        })
        .unwrap_or_default();
    ChampionTable::from_meta(&json!({ "champions": champions }))
        .expect("the reply has a champion object")
}

/// The store after the scenario's `live` event, at `received`, with the
/// panel's hold set to "always" like a stored `overlayHold_v1`.
fn state_of(spec: &Value, received: Duration) -> OverlayState {
    let mut prefs: BTreeMap<String, String> = spec["store"]
        .as_object()
        .map(|store| {
            store
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().expect("raw string").to_owned()))
                .collect()
        })
        .unwrap_or_default();
    prefs.insert(
        "overlayHold_v1".to_owned(),
        json!({ "itemdiff": { "mode": "always", "key": "Tab" } }).to_string(),
    );
    let mut state = OverlayState::new();
    state.apply_storage_snapshot(prefs);
    state.apply(&event(EventName::Live, spec["live"].clone()), received);
    state
}

fn view_of(id: &str) -> ItemDiffView {
    let spec = spec_of(id);
    view_in(&spec, &db_of(&spec))
}

fn view_in(spec: &Value, db: &ItemDb) -> ItemDiffView {
    ItemDiffView::build(
        spec.get("live"),
        Some(db),
        Some(&champions_of(spec)),
        &asset_versions_of(db),
        state_of(spec, Duration::ZERO).prefs(),
    )
    .unwrap_or_else(|| panic!("the case draws a panel"))
}

fn install_test_fonts(ctx: &egui::Context) {
    install_test_fonts_with(ctx, None);
}

/// The fonts of the overlay process; `system_mono` stands for the Consolas
/// file `read_system_mono` finds on Windows.
fn install_test_fonts_with(ctx: &egui::Context, system_mono: Option<Vec<u8>>) {
    let dir = repo_root().join("crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_files(
        ctx,
        FontFiles {
            regular: Some(regular),
            bold: Some(bold),
            system_mono,
        },
    );
}

fn panel_harness(view: ItemDiffView, icons: IconCache) -> Harness<'static> {
    panel_harness_with(view, icons, None)
}

fn panel_harness_with(
    view: ItemDiffView,
    icons: IconCache,
    system_mono: Option<Vec<u8>>,
) -> Harness<'static> {
    let theme = Theme::overlay();
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 460.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts_with(ui.ctx(), system_mono.clone());
                fonts_ready = true;
            }
            theme.apply(ui.ctx());
            item_diff::paint(ui, &view, &icons);
        });
    harness.run();
    harness
}

fn plain(view: ItemDiffView) -> Harness<'static> {
    panel_harness(view, IconCache::detached())
}

/// The size the shell would measure for `view`.
fn measured(view: ItemDiffView) -> egui::Vec2 {
    let size = Rc::new(Cell::new(egui::Vec2::ZERO));
    let seen = Rc::clone(&size);
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 460.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts(ui.ctx());
                fonts_ready = true;
            }
            Theme::overlay().apply(ui.ctx());
            seen.set(item_diff::panel_size(ui, &view));
        });
    harness.run();
    size.get()
}

fn count<S>(harness: &Harness<'_, S>, label: &str) -> usize {
    harness.query_all_by_label(label).count()
}

const WEST: [&str; 5] = ["Garen", "LeeSin", "Ahri", "Ezreal", "Janna"];
const EAST: [&str; 5] = ["Jax", "Hecarim", "Yasuo", "Caitlyn", "Lulu"];

#[test]
fn ten_players_fill_both_rosters_with_their_totals() {
    // overlay-w2.spec.js:12 — five paired rows; the totals of the preview
    // scenario are 16200 against 16100 and the own team leads by 100.
    let harness = plain(view_of("w2-base"));
    for name in WEST.iter().chain(&EAST) {
        harness.get_by_label(name);
    }
    harness.get_by_label("Item difference");
    harness.get_by_label("16200");
    harness.get_by_label("16100");
    harness.get_by_label("Your team");
    harness.get_by_label("Enemy team");
    harness.get_by_label("+100");
    harness.get_by_label("Item value difference: +100");
    harness.get_by_label("Kills");
    assert_eq!(count(&harness, "10"), 2, "ten kills on each side");
    assert_eq!(count(&harness, "Incomplete"), 0);
}

#[test]
fn the_own_team_sits_on_the_left_and_the_rows_pair_by_index() {
    // overlay-w2.spec.js:14 and item-diff.test.mjs "5v5": own team left,
    // input order within each team, no sort by role, name or gold.
    let harness = plain(view_of("w2-base"));
    let at = |name: &str| harness.get_by_label(name).rect();
    for (own, enemy) in WEST.iter().zip(&EAST) {
        let (own, enemy) = (at(own), at(enemy));
        assert!(own.right() < enemy.left(), "{own:?} sits left of {enemy:?}");
        assert!(
            (own.center().y - enemy.center().y).abs() < 0.5,
            "the pair shares a row"
        );
    }
    assert!(at("Garen").top() < at("LeeSin").top(), "input order kept");
    assert!(at("Janna").top() > at("Ezreal").top());
}

#[test]
fn the_rows_are_58_px_apart_and_the_columns_235_64_235() {
    // item-diff.css: `grid-template-columns: 235px 64px 235px`, row
    // `min-height: 58px`.
    let harness = plain(view_of("w2-base"));
    let at = |name: &str| harness.get_by_label(name).rect();
    let step = at("LeeSin").center().y - at("Garen").center().y;
    assert!((step - 58.0).abs() < 0.5, "row pitch {step}");
    // Both names start after the 20 px portrait box and its 6 px margin.
    let left = at("Garen").left();
    let right = at("Jax").left();
    assert!(
        (right - left - (235.0 + 64.0)).abs() < 0.5,
        "the right column starts 299 px after the left one: {}",
        right - left
    );
}

#[test]
fn the_slots_run_zero_to_six_with_the_trinket_set_apart() {
    // item-diff.css: slots 22 px, 2 px apart, the trinket 4 px further; 7
    // slots span 170 px.
    let harness = plain(view_of("w2-base"));
    // Garen holds the first stack of both; Yasuo and Caitlyn carry their twins
    // further down and to the right.
    let top_left = |label: &str| {
        harness
            .query_all_by_label(label)
            .map(|node| node.rect())
            .min_by(|a, b| {
                (a.top(), a.left())
                    .partial_cmp(&(b.top(), b.left()))
                    .expect("finite")
            })
            .expect("the item is carried")
    };
    let first = top_left("Berserker's Greaves");
    let second = top_left("Doran's Blade");
    assert!((first.width() - 22.0).abs() < 0.01 && (first.height() - 22.0).abs() < 0.01);
    assert!((second.left() - first.left() - 24.0).abs() < 0.01);
    // Garen's trinket is the one slot of his row that reads "Trinket: …".
    let trinkets: Vec<_> = harness.query_all_by_label("Trinket: Empty slot").collect();
    assert_eq!(trinkets.len(), 10, "one trinket slot per player");
    let own = trinkets
        .iter()
        .map(|node| node.rect())
        .find(|rect| (rect.top() - first.top()).abs() < 0.5 && rect.left() < 300.0)
        .expect("Garen's trinket");
    assert!(
        (own.left() - first.left() - 148.0).abs() < 0.01,
        "6 x 24 px and the 4 px trinket margin: {}",
        own.left() - first.left()
    );
    assert!((own.width() - 22.0).abs() < 0.01);
}

#[test]
fn every_carried_stack_is_a_named_image() {
    // item-diff.test.mjs "Itemicons": the frame carries the item name as
    // `title` and `alt`. The preview scenario carries 11 stacks on the own
    // team and 9 on the enemy team.
    let harness = plain(view_of("w2-base"));
    assert_eq!(harness.query_all_by_role(Role::Image).count(), 20);
    assert_eq!(count(&harness, "Doran's Blade"), 2);
    // Ten players, seven slots each, 20 of them filled: 50 empty plain slots
    // read "Empty slot".
    assert_eq!(count(&harness, "Empty slot"), 10 * 6 - 20);
}

#[test]
fn a_stack_shows_its_size_from_two_on() {
    // item-diff.test.mjs "Itemicons ... Counts nur ab 2".
    let harness = plain(view_of("count-badge-from-two"));
    harness.get_by_label("12");
    harness.get_by_label("2");
    assert_eq!(
        count(&harness, "1"),
        0,
        "a single piece has no badge (only the kills read 0)"
    );
}

#[test]
fn the_leader_gets_a_plus_and_the_trailing_side_a_true_minus() {
    // item-diff.test.mjs "Pfeil": `+15500` ahead, `\u{2212}15500` behind, `0`
    // on a tie, and the aria-label carries the same text.
    let lead = plain(view_of("standard-lead-left"));
    lead.get_by_label("+16000");
    lead.get_by_label("Item value difference: +16000");

    let behind = plain(view_of("standard-behind-right"));
    behind.get_by_label("\u{2212}16000");
    behind.get_by_label("Item value difference: \u{2212}16000");
    assert!(behind.query_by_label("-16000").is_none(), "no ASCII hyphen");

    let tie = plain(view_of("standard-tie"));
    tie.get_by_label("Item value difference: 0");
}

#[test]
fn the_sign_of_the_difference_follows_the_own_team() {
    // item-diff.test.mjs "5v5": with CHAOS as the own team it sits on the left
    // and the sign flips.
    let own = view_of("5v5-order-own");
    let chaos = view_of("5v5-chaos-own");
    assert_eq!(own.delta.text, "\u{2212}2250");
    assert_eq!(chaos.delta.text, "+2250");
    plain(chaos).get_by_label("Item value difference: +2250");
}

#[test]
fn an_unknown_inventory_is_marked_in_the_value_and_in_every_slot() {
    // overlay-w2.spec.js:22-24 — a null inventory of the first enemy shows a
    // dash, the unknown frames and the incomplete difference, without an arrow
    // or a number; item-diff.test.mjs "Unbekannt".
    let harness = plain(view_of("w2-unknown-enemy"));
    harness.get_by_label("Item value difference: Incomplete data");
    harness.get_by_label("Incomplete data");
    harness.get_by_label("Incomplete");
    // The value cell and six plain slots carry the unknown text, the trinket
    // its own prefix.
    assert_eq!(count(&harness, "Item value unknown"), 1 + 6);
    assert_eq!(count(&harness, "Trinket: Item value unknown"), 1);
    // The other nine players have real values and no marker: 54 plain slots,
    // 19 of them carrying a stack (the unknown enemy's one stack is not known).
    assert_eq!(count(&harness, "Empty slot"), 9 * 6 - 19);
    assert_eq!(count(&harness, "Trinket: Empty slot"), 9);
}

#[test]
fn the_known_part_of_an_incomplete_team_stays_visible() {
    // item-diff.test.mjs "Unvollständige Teamsumme": the partial sum plus the
    // note, and the difference without a number.
    let harness = plain(view_of("unknown-id-incomplete-team"));
    harness.get_by_label("1200");
    harness.get_by_label("Incomplete");
    harness.get_by_label("Item value difference: Incomplete data");
    // Only the own team is incomplete: one note.
    assert_eq!(count(&harness, "Incomplete"), 1);
}

#[test]
fn a_real_zero_is_not_an_unknown_value() {
    // item-diff.test.mjs "echte 0 bleibt sichtbare 0": empty inventories are a
    // complete zero.
    let harness = plain(view_of("items-empty-is-a-real-zero"));
    // Ten values, two sums, two kill counts and the difference itself.
    assert_eq!(count(&harness, "0"), 10 + 2 + 2 + 1);
    harness.get_by_label("Item value difference: 0");
    assert_eq!(count(&harness, "Item value unknown"), 0);
    assert_eq!(count(&harness, "Incomplete"), 0);
}

#[test]
fn a_short_team_leaves_empty_cells_and_no_enemy_stand_in() {
    // item-diff.test.mjs "Weniger als fünf Spieler".
    let harness = plain(view_of("fewer-than-five-players"));
    assert_eq!(count(&harness, "Champ ORDER0"), 1);
    assert_eq!(count(&harness, "Champ ORDER2"), 1);
    assert_eq!(count(&harness, "Champ ORDER3"), 0);
    assert_eq!(count(&harness, "Champ CHAOS4"), 1);
    harness.get_by_label("Incomplete");
    harness.get_by_label("Item value difference: Incomplete data");
}

#[test]
fn the_texts_follow_the_ui_language() {
    // item-diff.test.mjs "Erneutes render nach I18N-Wechsel".
    let harness = plain(view_of("w2-german"));
    harness.get_by_label("Item-Differenz");
    harness.get_by_label("Eigenes Team");
    harness.get_by_label("Gegnerteam");
    harness.get_by_label("Inventarwert-Differenz: +100");
    harness.get_by_label("Kills");
    assert!(harness.query_by_label("Your team").is_none());
}

#[test]
fn a_long_difference_breaks_inside_its_64_px_cell_and_makes_the_plate_taller() {
    // item-diff.css: `.item-diff__delta { overflow-wrap: anywhere }` in a 64 px
    // column. 105000 is seven characters of 16 px monospace.
    let wide = measured(view_of("big-delta-grouping"));
    let plain_size = measured(view_of("w2-base"));
    assert_eq!(wide.x, 560.0);
    assert!(
        wide.y > plain_size.y,
        "the second row of the number pushes the totals down: {} vs {}",
        wide.y,
        plain_size.y
    );
    // The panel keeps every digit.
    let harness = plain(view_of("big-delta-grouping"));
    harness.get_by_label("Item value difference: +105000");
}

#[test]
fn the_plate_is_560_px_wide_and_measures_its_own_height() {
    // 1 + 12 + 18 + 8 + 44 (totals) + 27 (kills) + 5 x 58 + 12 + 1.
    let size = measured(view_of("w2-base"));
    assert_eq!(size, egui::vec2(560.0, 413.0));
    // An incomplete team adds its note (16 px) to a 38 px column: the totals
    // row grows from 44 to 54 px.
    let incomplete = measured(view_of("unknown-id-incomplete-team"));
    assert_eq!(incomplete, egui::vec2(560.0, 423.0));
}

/// A face nothing like a monospace one, standing in for Consolas: a panel
/// that ignores the system face cannot match its widths by accident.
fn probe_face() -> Vec<u8> {
    let definitions = egui::FontDefinitions::default();
    let data = &definitions.font_data["Ubuntu-Light"];
    AsRef::<[u8]>::as_ref(&*data.font).to_vec()
}

/// What `text` measures at `size` px in the family `--font-mono` stands for
/// and in the plain monospace family (the terminal face), with `system_mono`
/// installed or not.
fn css_and_terminal_width(system_mono: Option<Vec<u8>>, text: &str, size: f32) -> (f32, f32) {
    let widths = Rc::new(Cell::new((0.0, 0.0)));
    let seen = Rc::clone(&widths);
    let text = text.to_owned();
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 460.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts_with(ui.ctx(), system_mono.clone());
                fonts_ready = true;
            }
            let measure = |family: egui::FontFamily| {
                ui.painter()
                    .layout_no_wrap(
                        text.clone(),
                        egui::FontId::new(size, family),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            };
            seen.set((
                measure(css_mono(ui.ctx())),
                measure(egui::FontFamily::Monospace),
            ));
        });
    harness.run();
    widths.get()
}

#[test]
fn the_panel_is_set_in_the_font_mono_stack_not_in_the_terminal_face() {
    // item-diff.css:16 `font-family: var(--font-mono)` = "Fira Code", "Geist
    // Mono", Consolas, monospace. The overlay page bundles none of the
    // three, so the webview shows Consolas on Windows; the bundled JetBrains
    // Mono is the face of the other panels, not of this one. The system face
    // is a proportional probe here, which every width gives away.
    let drawn = |system: Option<Vec<u8>>| {
        panel_harness_with(view_of("w2-base"), IconCache::detached(), system)
            .get_by_label("16200")
            .rect()
            .width()
    };

    let (css, terminal) = css_and_terminal_width(Some(probe_face()), "16200", 18.0);
    assert!(
        (css - terminal).abs() > 2.0,
        "the probe differs from the terminal face: {css} / {terminal}"
    );
    let with_system_face = drawn(Some(probe_face()));
    assert!(
        (with_system_face - css).abs() < 0.5,
        "the sum is drawn in the family of the stack: {with_system_face} / {css}"
    );

    // No system face (Linux, or Consolas missing): egui's own monospace stands
    // in for the generic `monospace` at the end of the stack.
    let (css, _) = css_and_terminal_width(None, "16200", 18.0);
    let without = drawn(None);
    assert!(
        (without - css).abs() < 0.5,
        "the sum is drawn in the family of the stack: {without} / {css}"
    );
    assert!(
        (without - with_system_face).abs() > 2.0,
        "the system face leads the stack when there is one"
    );
}

#[test]
fn the_system_face_leads_every_text_of_the_panel() {
    // The title, the team label, the difference, the kills label, a name and
    // the stack badge of the second row.
    const LABELS: [&str; 6] = [
        "Item difference",
        "Your team",
        "+100",
        "Kills",
        "Garen",
        "2",
    ];
    let widths = |system: Option<Vec<u8>>| {
        let harness = panel_harness_with(view_of("w2-base"), IconCache::detached(), system);
        LABELS.map(|label| harness.get_by_label(label).rect().width())
    };
    let plain = widths(None);
    let probed = widths(Some(probe_face()));
    for ((plain, probed), label) in plain.iter().zip(&probed).zip(LABELS) {
        assert!(
            (plain - probed).abs() > 0.2,
            "{label} keeps its terminal width: {plain} / {probed}"
        );
    }
}

/// The widths `text` measures at `size` px in the `--font-mono` family and in
/// the plain monospace one, after `files` were installed, plus whether the
/// bold family exists.
fn installed_widths(files: FontFiles, text: &str, size: f32) -> (egui::FontFamily, f32, f32, bool) {
    let seen = Rc::new(Cell::new(None));
    let out = Rc::clone(&seen);
    let text = text.to_owned();
    let mut files = Some(files);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 460.0))
        .build_ui(move |ui| {
            if let Some(files) = files.take() {
                install_fonts_with(ui.ctx(), files);
            }
            let measure = |family: egui::FontFamily| {
                ui.painter()
                    .layout_no_wrap(
                        text.clone(),
                        egui::FontId::new(size, family),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            };
            out.set(Some((
                css_mono(ui.ctx()),
                measure(css_mono(ui.ctx())),
                measure(egui::FontFamily::Monospace),
                has_bold(ui.ctx()),
            )));
        });
    harness.run();
    seen.take().expect("the frame ran")
}

#[test]
fn the_system_face_and_the_family_do_not_wait_for_the_jetbrains_files() {
    // A machine without the source tree has none of the optional JetBrains Mono
    // files; Consolas is read from the system and the family must still exist.
    let family = egui::FontFamily::Name(CSS_MONO_FAMILY.into());

    let (css_family, css_probe, monospace, bold) = installed_widths(
        FontFiles {
            system_mono: Some(probe_face()),
            ..FontFiles::default()
        },
        "16200",
        18.0,
    );
    assert_eq!(css_family, family, "the family exists without JetBrains");
    assert!(
        (css_probe - monospace).abs() > 2.0,
        "the system face leads the family: {css_probe} / {monospace}"
    );
    assert!(!bold, "no bold file, no bold family");

    // Nothing at all: the family is egui's own monospace, as before.
    let (css_family, css_plain, monospace_plain, bold) =
        installed_widths(FontFiles::default(), "16200", 18.0);
    assert_eq!(css_family, family);
    assert!(
        (css_plain - monospace_plain).abs() < 0.1,
        "{css_plain} / {monospace_plain}"
    );
    assert!(!bold);

    // The regular file alone leaves the family where it was; the bold file
    // alone only adds its family.
    let regular = std::fs::read(
        repo_root().join("crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf"),
    )
    .expect("regular font");
    let (_, css_with, _, bold) = installed_widths(
        FontFiles {
            regular: Some(regular),
            system_mono: Some(probe_face()),
            ..FontFiles::default()
        },
        "16200",
        18.0,
    );
    assert!(
        (css_with - css_probe).abs() < 0.1,
        "the family does not depend on JetBrains: {css_with} / {css_probe}"
    );
    assert!(!bold, "the regular file brings no bold family");
    let bold_file =
        std::fs::read(repo_root().join("crates/companion-app/assets/fonts/JetBrainsMono-Bold.ttf"))
            .expect("bold font");
    let (_, _, _, bold) = installed_widths(
        FontFiles {
            bold: Some(bold_file),
            ..FontFiles::default()
        },
        "16200",
        18.0,
    );
    assert!(bold, "the bold file alone adds the bold family");
}

#[test]
fn the_bundled_faces_and_the_system_face_install_together() {
    // The process embeds the JetBrains Mono faces and reads only the system
    // face at run time; both must end up installed, the system face leading
    // the `--font-mono` family.
    let (family, css, monospace, bold) =
        installed_widths(bundled_font_files(Some(probe_face())), "16200", 18.0);
    assert_eq!(family, egui::FontFamily::Name(CSS_MONO_FAMILY.into()));
    assert!(
        (css - monospace).abs() > 2.0,
        "the system face leads: {css} / {monospace}"
    );
    assert!(bold, "the bundled bold face is installed");
}

#[test]
fn the_font_mono_family_exists_after_the_install_and_the_panel_paints_without_it() {
    let family = Rc::new(Cell::new(false));
    let seen = Rc::clone(&family);
    let mut fonts_ready = false;
    let mut harness = Harness::builder().build_ui(move |ui| {
        if !fonts_ready {
            install_test_fonts(ui.ctx());
            fonts_ready = true;
        }
        seen.set(css_mono(ui.ctx()) == egui::FontFamily::Name(CSS_MONO_FAMILY.into()));
    });
    harness.run();
    assert!(family.get(), "the installed fonts carry the family");

    // A context that never installed the overlay fonts has no such family; the
    // panel falls back to the plain monospace one instead of failing.
    let view = view_of("w2-base");
    let icons = IconCache::detached();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 460.0))
        .build_ui(move |ui| {
            assert_eq!(css_mono(ui.ctx()), egui::FontFamily::Monospace);
            item_diff::paint(ui, &view, &icons);
        });
    harness.run();
    harness.get_by_label("Item difference");
}

#[test]
fn consolas_is_looked_up_in_the_fonts_folder_of_the_windows_directory() {
    let path = system_mono_path(Some(std::ffi::OsStr::new("D:/Win")));
    assert!(path.starts_with("D:/Win"), "{path:?}");
    assert_eq!(path.file_name().expect("a file"), "consola.ttf");
    assert_eq!(
        path.parent()
            .and_then(std::path::Path::file_name)
            .expect("a folder"),
        "Fonts"
    );
    assert!(system_mono_path(None)
        .to_string_lossy()
        .starts_with("C:\\Windows"));
}

fn common_png(edge: u32) -> String {
    use base64::Engine;
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, edge, edge);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        let pixels: Vec<u8> = (0..edge * edge)
            .flat_map(|index| {
                let (x, y) = (index % edge, index / edge);
                if x < 2 || y < 2 || x + 2 >= edge || y + 2 >= edge {
                    [0x2a, 0x2a, 0x2a, 0xff]
                } else {
                    [0xc8, 0x96, 0x3c, 0xff]
                }
            })
            .collect();
        writer.write_image_data(&pixels).expect("png data");
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn the_panel_asks_for_every_icon_it_names_once() {
    // item-diff.test.mjs "Itemicons nur über LolData.itemIconUrl": one URL per
    // distinct item, one portrait per roster champion.
    let (cache, mut requests) = IconCache::new();
    let mut harness = panel_harness(view_of("w2-base"), cache.clone());
    harness.run();
    let mut urls = Vec::new();
    while let Ok(url) = requests.try_recv() {
        urls.push(url);
    }
    let items: Vec<_> = urls
        .iter()
        .filter(|url| url.contains("/img/item/"))
        .collect();
    let champions: Vec<_> = urls
        .iter()
        .filter(|url| url.contains("/img/champion/"))
        .collect();
    assert_eq!(champions.len(), 10);
    assert!(champions.iter().any(|url| url.as_str()
        == "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Ahri.png"));
    // 3006, 1055, 6653, 1029, 3089, 3020, 1052, 3031, 1038, 3108, 1028, 3074,
    // 6631, 1036, 3032, 3067, 1006 — seventeen different items.
    assert_eq!(items.len(), 17, "{items:?}");
    assert!(items
        .iter()
        .any(|url| url.as_str()
            == "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3089.png"));
}

#[test]
fn a_failed_portrait_takes_its_box_away_and_the_name_moves_left() {
    // item-diff.js `setImgSrc`: a failed image is hidden, so the name starts
    // where the portrait did. A pending image keeps its box.
    let url = "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Garen.png";
    let (cache, mut requests) = IconCache::new();
    let mut harness = panel_harness(view_of("w2-base"), cache.clone());
    let pending = harness.get_by_label("Garen").rect().left();
    while requests.try_recv().is_ok() {}
    cache.deliver(url, Err("refused".to_owned()));
    harness.run();
    let failed = harness.get_by_label("Garen").rect().left();
    assert!(
        (pending - failed - 26.0).abs() < 0.01,
        "20 px box and 6 px margin: {pending} -> {failed}"
    );
    // Garen is the only one that failed.
    let jax = harness.get_by_label("Jax").rect().left();
    assert!(jax - pending > 200.0);
}

fn snapshot(name: &str, view: ItemDiffView) {
    let mut harness = plain(view);
    harness.fit_contents();
    harness.snapshot(name);
}

#[test]
fn snapshot_w2_base() {
    snapshot("item_diff_w2-base", view_of("w2-base"));
}

#[test]
fn snapshot_w2_unknown_enemy() {
    snapshot("item_diff_w2-unknown-enemy", view_of("w2-unknown-enemy"));
}

#[test]
fn snapshot_tie() {
    snapshot("item_diff_tie", view_of("standard-tie"));
}

#[test]
fn snapshot_behind() {
    snapshot("item_diff_behind", view_of("standard-behind-right"));
}

#[test]
fn snapshot_incomplete_team() {
    snapshot(
        "item_diff_incomplete-team",
        view_of("unknown-id-incomplete-team"),
    );
}

#[test]
fn snapshot_short_team_with_stacks() {
    snapshot(
        "item_diff_fewer-than-five",
        view_of("fewer-than-five-players"),
    );
}

#[test]
fn snapshot_big_delta() {
    snapshot("item_diff_big-delta", view_of("big-delta-grouping"));
}

#[test]
fn snapshot_german() {
    snapshot("item_diff_w2-german", view_of("w2-german"));
}

#[test]
fn snapshot_icons_loaded() {
    let (cache, mut requests) = IconCache::new();
    let mut harness = panel_harness(view_of("w2-base"), cache.clone());
    while let Ok(url) = requests.try_recv() {
        let edge = if url.contains("/champion/") { 120 } else { 64 };
        cache.deliver(&url, Ok(common_png(edge)));
    }
    harness.run();
    harness.fit_contents();
    harness.snapshot("item_diff_icons-loaded");
}

/// The value of `property` in the first rule of `selector` that sets it. A
/// selector can head several rules (the grid rule shares `.item-diff__row`
/// with the totals), so every rule of that name is tried.
fn declaration(css: &str, selector: &str, property: &str) -> String {
    let head = format!("\n{selector} {{");
    let needle = format!("{property}:");
    let mut from = 0;
    while let Some(at) = css[from..].find(&head) {
        let start = from + at + head.len();
        let body = &css[start..start + css[start..].find('}').expect("rule ends")];
        let mut search = 0;
        while let Some(found) = body[search..].find(&needle) {
            let found = search + found;
            let boundary = body[..found]
                .chars()
                .next_back()
                .is_none_or(|ch| ch.is_whitespace() || ch == '{' || ch == ';');
            if boundary {
                let rest = &body[found + needle.len()..];
                return rest[..rest.find(';').expect("declaration ends")]
                    .trim()
                    .to_owned();
            }
            search = found + needle.len();
        }
        from = start;
    }
    panic!("`{selector} {{ {property} }}` is missing");
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo_root().join(path))
        .unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[test]
fn the_panel_colours_are_the_computed_styles_of_the_overlay_document() {
    // The rules name theme tokens; which colour a token has in the overlay
    // window is for the browser to say (the page has no `data-theme`).
    let colors = Colors::css();
    let checks = [
        ("item_diff.plate", colors.plate),
        ("item_diff.line", colors.line),
        ("item_diff.text", colors.text),
        ("item_diff.line_soft", colors.line_soft),
        ("item_diff.line_strong", colors.line_strong),
        ("item_diff.muted", colors.muted),
        ("item_diff.gold", colors.gold),
        ("item_diff.accent", colors.accent),
        ("item_diff.background", colors.background),
        ("item_diff.warning", colors.warning),
        ("item_diff.success", colors.success),
        ("item_diff.danger", colors.danger),
        ("item_diff.disabled", colors.disabled),
        // The dashed unknown slot uses the same disabled colour.
        ("item_diff.unknown_slot_border", colors.disabled),
        // The remaining texts and shapes the panel paints.
        ("item_diff.title", colors.text),
        ("item_diff.team_left", colors.text),
        ("item_diff.kills_left", colors.text),
        ("item_diff.kills_right", colors.text),
        ("item_diff.kills_rule", colors.line),
        ("item_diff.name_left", colors.text),
        ("item_diff.name_right", colors.text),
        ("item_diff.value", colors.gold),
        ("item_diff.portrait_left", colors.text),
        ("item_diff.portrait_right", colors.accent),
        ("item_diff.portrait_empty", colors.background),
        ("item_diff.slot_border", colors.line),
        ("item_diff.count_background", colors.background),
        ("item_diff.count_text", colors.text),
        ("item_diff.delta_equal", colors.text),
        ("item_diff.delta_incomplete", colors.warning),
    ];
    for (key, expected) in checks {
        assert_eq!(
            expected,
            common::overlay_element(key),
            "{key} differs from the computed overlay document"
        );
    }
}

#[test]
fn the_panel_measures_match_the_css() {
    let css = read("crates/companion-overlay/tests/fixtures/legacy-item-diff.css");
    let px = |selector: &str, property: &str| -> f32 {
        let value = declaration(&css, selector, property);
        value
            .strip_suffix("px")
            .unwrap_or_else(|| panic!("{selector} {property}: {value}"))
            .parse()
            .expect("a pixel length")
    };
    assert_eq!(px(".item-diff", "width"), item_diff::WIDTH);
    assert_eq!(px(".item-diff", "padding"), 12.0);
    assert_eq!(px(".item-diff__title", "margin-bottom"), 8.0);
    assert_eq!(px(".item-diff__title", "line-height"), 18.0);
    assert_eq!(px(".item-diff__totals", "min-height"), 44.0);
    assert_eq!(px(".item-diff__sum", "line-height"), 22.0);
    assert_eq!(px(".item-diff__team-label", "line-height"), 16.0);
    assert_eq!(px(".item-diff__incomplete", "line-height"), 16.0);
    assert_eq!(px(".item-diff__delta", "font-size"), 16.0);
    assert_eq!(px(".item-diff__delta", "line-height"), 20.0);
    assert_eq!(px(".item-diff__arrow", "width"), 16.0);
    assert_eq!(px(".item-diff__kills", "line-height"), 18.0);
    assert_eq!(px(".item-diff__kills", "padding-bottom"), 8.0);
    assert_eq!(px(".item-diff__row", "min-height"), 58.0);
    assert_eq!(px(".item-diff__meta", "height"), 22.0);
    assert_eq!(px(".item-diff__portrait", "width"), 20.0);
    assert_eq!(px(".item-diff__portrait", "margin-right"), 6.0);
    assert_eq!(px(".item-diff__value", "margin-left"), 6.0);
    assert_eq!(px(".item-diff__inv", "height"), 22.0);
    assert_eq!(px(".item-diff__inv", "margin-top"), 4.0);
    assert_eq!(px(".item-diff__slot", "width"), 22.0);
    assert_eq!(px(".item-diff__slot--trinket", "margin-left"), 4.0);
    assert_eq!(px(".item-diff__count", "line-height"), 12.0);
    assert_eq!(
        declaration(&css, ".item-diff__inv", "gap"),
        "2px",
        "the slots sit 2 px apart"
    );
    for selector in [".item-diff__totals,\n.item-diff__row", ".item-diff__kills"] {
        assert_eq!(
            declaration(&css, selector, "grid-template-columns"),
            "235px 64px 235px"
        );
    }
}

/// Records the storage writes the shell hands to its host.
#[derive(Default)]
struct RecordingShell {
    writes: Mutex<Vec<Mutation>>,
}

impl Shell for RecordingShell {
    fn save_panel_pos(&self, mutation: Mutation) {
        self.writes.lock().expect("recording mutex").push(mutation);
    }

    fn finish_move_mode(&self) {}
}

struct ShellRig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    shell: Arc<RecordingShell>,
    catalog: ItemCatalog,
}

impl ShellRig {
    fn feed(&self, name: EventName, payload: Value, received: Duration) {
        let mut state = self.shared.lock().expect("state");
        apply_event(
            &mut state,
            &event(name, payload),
            received,
            None,
            &*self.shell,
        );
    }
}

fn shell_rig(spec: &Value, extra: &[(&str, &str)]) -> ShellRig {
    shell_rig_with(spec, extra, db_of(spec), IconCache::detached())
}

fn shell_rig_with(spec: &Value, extra: &[(&str, &str)], db: ItemDb, icons: IconCache) -> ShellRig {
    let catalog = ItemCatalog::new();
    catalog.set(db);
    catalog.set_champions(champions_of(spec));
    shell_rig_on(spec, extra, catalog, icons)
}

fn shell_rig_on(
    spec: &Value,
    extra: &[(&str, &str)],
    catalog: ItemCatalog,
    icons: IconCache,
) -> ShellRig {
    let mut state = state_of(spec, Duration::ZERO);
    for (key, value) in extra {
        let _ = state.prefs_mut().set_item(key, value);
    }
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    let shared = Arc::new(Mutex::new(state.clone()));
    let shell = Arc::new(RecordingShell::default());
    let app = OverlayApp::new(state, true)
        .with_icons(icons)
        .with_shared(Arc::clone(&shared))
        .with_shell(Arc::clone(&shell) as Arc<dyn Shell>)
        .with_catalog(catalog.clone());
    // 50 ms frames, so a few dozen of them are well over a second of idle.
    let harness = Harness::builder()
        .with_size(egui::vec2(1920.0, 1080.0))
        .with_step_dt(0.05)
        .build_eframe(move |cc| {
            install_test_fonts(&cc.egui_ctx);
            app
        });
    ShellRig {
        harness,
        shared,
        shell,
        catalog,
    }
}

fn running(id: &str) -> ShellRig {
    let mut rig = shell_rig(&spec_of(id), &[]);
    rig.harness.run_steps(3);
    rig
}

#[test]
fn the_shell_names_portraits_after_the_champion_patch_and_icons_after_the_item_patch() {
    // shared.js:431 and :645 — the champion snapshot and the item snapshot are
    // two patches; the shell hands both on from the table it holds.
    let spec = spec_of("w2-base");
    let db = db_of(&spec).with_meta_version(Some("16.17.9".to_owned()));
    let (cache, mut requests) = IconCache::new();
    let mut rig = shell_rig_with(&spec, &[], db, cache);
    rig.harness.run_steps(3);
    let mut urls = Vec::new();
    while let Ok(url) = requests.try_recv() {
        urls.push(url);
    }
    let ahri = "https://ddragon.leagueoflegends.com/cdn/16.17.9/img/champion/Ahri.png";
    let berserkers = "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3006.png";
    assert!(urls.iter().any(|url| url == ahri), "{urls:?}");
    assert!(urls.iter().any(|url| url == berserkers), "{urls:?}");
    assert!(
        urls.iter()
            .filter(|url| url.contains("/champion/"))
            .all(|url| url.contains("/cdn/16.17.9/")),
        "{urls:?}"
    );
}

#[test]
fn the_shell_names_item_icons_after_the_patch_without_an_item_table() {
    // shared.js:224-226 and :429-434 — `LolData.version` is set before any
    // table loads and the icon url needs the patch only. The catalog holds the
    // patch next to the table, so a failed item load takes no icon away.
    let spec = spec_of("w2-base");
    let berserkers = "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3006.png";
    let urls_with = |versions: AssetVersions| {
        let catalog = ItemCatalog::new();
        catalog.note_asset_versions(versions);
        assert!(catalog.get().is_none(), "the shell has no item table");
        let (cache, mut requests) = IconCache::new();
        let mut rig = shell_rig_on(&spec, &[], catalog, cache);
        rig.harness.run_steps(3);
        rig.harness.get_by_label("Your team");
        let mut urls = Vec::new();
        while let Ok(url) = requests.try_recv() {
            urls.push(url);
        }
        urls
    };

    let urls = urls_with(AssetVersions {
        version: Some("16.18.1".to_owned()),
        ..AssetVersions::default()
    });
    assert!(urls.iter().any(|url| url == berserkers), "{urls:?}");
    assert!(
        urls.iter().all(|url| !url.contains("/champion/")),
        "portraits need the champion table: {urls:?}"
    );

    // The patch of the item snapshot wins over the latest one.
    let urls = urls_with(AssetVersions {
        item_version: Some("16.18.1".to_owned()),
        version: Some("16.19.0".to_owned()),
        ..AssetVersions::default()
    });
    assert!(urls.iter().any(|url| url == berserkers), "{urls:?}");

    // No patch known, no image asked for.
    assert!(urls_with(AssetVersions::default()).is_empty());
}

/// A host with fixed replies; the item answer can be held back until the test
/// lets it go, like a slow `get_item_db` next to a quick `get_static_meta`.
struct ScriptedHost {
    items: Result<Value, String>,
    meta: Result<Value, String>,
    items_gate: Mutex<Option<Arc<Notify>>>,
}

impl ScriptedHost {
    fn new(items: Result<Value, String>, meta: Result<Value, String>) -> Arc<Self> {
        Arc::new(Self {
            items,
            meta,
            items_gate: Mutex::new(None),
        })
    }

    fn holds_items(&self) -> Arc<Notify> {
        let gate = Arc::new(Notify::new());
        *self.items_gate.lock().expect("gate") = Some(Arc::clone(&gate));
        gate
    }
}

impl WriteHost for ScriptedHost {
    fn invoke(
        &self,
        command: &'static str,
        _args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        let (reply, gate) = match command {
            "get_data_dragon_version" => (manifest_like(&self.items), None),
            "get_item_db" => (
                self.items.clone(),
                self.items_gate.lock().expect("gate").take(),
            ),
            "get_static_meta" => (self.meta.clone(), None),
            other => (Err(format!("unexpected command {other}")), None),
        };
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.notified().await;
            }
            reply
        })
    }
}

/// The `get_static_meta` reply of a case: its roster as the champion table,
/// and the patch of the champion snapshot.
fn meta_reply(spec: &Value, version: &str) -> Value {
    let champions: serde_json::Map<String, Value> = spec["champs"]
        .as_object()
        .expect("the case names its champions")
        .iter()
        .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
        .collect();
    json!({ "version": version, "champions": champions, "runes": {}, "spells": {} })
}

const AHRI_AT_17_9: &str = "https://ddragon.leagueoflegends.com/cdn/16.17.9/img/champion/Ahri.png";
const BERSERKERS_AT_18_1: &str =
    "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3006.png";

fn drain(requests: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> Vec<String> {
    let mut urls = Vec::new();
    while let Ok(url) = requests.try_recv() {
        urls.push(url);
    }
    urls
}

#[tokio::test]
async fn a_failing_item_load_still_leaves_the_portraits_the_champion_table_brings() {
    // shared.js:253-256 — `load` and `loadMeta` run apart; `champs` and the
    // champion patch are there when the items failed, and the portrait needs
    // nothing else (item-diff.js `portraitUrl`).
    let spec = spec_of("w2-base");
    let host = ScriptedHost::new(
        Err("items down".to_owned()),
        Ok(meta_reply(&spec, "16.17.9")),
    );
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert_eq!(
        sync.follow(None).await,
        Err("items down".to_owned()),
        "the load reports the item failure"
    );
    assert!(sync.catalog().get().is_none(), "no item table");
    assert!(sync.catalog().champions().is_some(), "the champions are in");

    let (cache, mut requests) = IconCache::new();
    let mut rig = shell_rig_on(&spec, &[], sync.catalog().clone(), cache);
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Your team");
    let urls = drain(&mut requests);
    assert!(urls.iter().any(|url| url == AHRI_AT_17_9), "{urls:?}");
    assert_eq!(
        urls.iter().filter(|url| url.contains("/champion/")).count(),
        10,
        "one portrait per player of the roster: {urls:?}"
    );
}

#[tokio::test]
async fn the_champion_patch_arrives_before_the_item_table_and_names_the_portraits() {
    // The meta answers while `get_item_db` is held back: the manifest's
    // patch, the champion patch and the champion table are on the panel's
    // side first, the item icons are named after the manifest's patch until
    // the table arrives, and the table's arrival takes the champion patch away
    // from nothing.
    let spec = spec_of("w2-base");
    let host = ScriptedHost::new(Ok(items_reply()), Ok(meta_reply(&spec, "16.17.9")));
    let items_gate = host.holds_items();
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    let ticket = sync.request(None).expect("loads");
    let load = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });
    for _ in 0..400 {
        if sync.catalog().champions().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(sync.catalog().champions().is_some(), "the meta never came");
    assert!(sync.catalog().get().is_none(), "the items are still held");
    assert_eq!(
        sync.catalog().asset_versions(),
        AssetVersions {
            version: Some("16.18.1".to_owned()),
            meta_version: Some("16.17.9".to_owned()),
            ..AssetVersions::default()
        },
        "the manifest's patch (`loadVersion()` before both loads) and the champion patch are known, the item patch not yet"
    );

    let (cache, mut requests) = IconCache::new();
    let mut rig = shell_rig_on(&spec, &[], sync.catalog().clone(), cache);
    rig.harness.run_steps(3);
    let before = drain(&mut requests);
    assert!(before.iter().any(|url| url == AHRI_AT_17_9), "{before:?}");
    // `itemIconUrl` needs no table, only a patch: the manifest's
    // (`LolData.version`, ui/shared.js:431).
    assert!(
        before.iter().any(|url| url == BERSERKERS_AT_18_1),
        "{before:?}"
    );

    items_gate.notify_one();
    assert_eq!(
        load.await.expect("task"),
        Ok(Followed::Installed { meta_error: None })
    );
    rig.harness.run_steps(3);
    let after = drain(&mut requests);
    assert!(
        after.iter().all(|url| !url.contains("/item/")),
        "the table of the manifest's patch names the same icons: {after:?}"
    );
    assert_eq!(
        sync.catalog().asset_versions().meta_version.as_deref(),
        Some("16.17.9"),
        "the table does not name the champion patch and must not take it away"
    );
    assert!(
        after.iter().all(|url| !url.contains("/champion/")),
        "the portraits were asked for once: {after:?}"
    );
}

#[test]
fn the_shell_paints_the_panel_for_fresh_evidence() {
    // overlay-w2.spec.js:11 — `.item-diff` visible with five rows.
    let rig = running("w2-base");
    rig.harness.get_by_label("Your team");
    rig.harness.get_by_label("+100");
    for name in WEST.iter().chain(&EAST) {
        rig.harness.get_by_label(name);
    }
}

#[test]
fn old_evidence_leaves_the_panel_on_the_screen_until_the_next_live_event() {
    // `renderItemValue` (overlay.js:697) asks for no evidence age: the panel
    // stays on the last `live` event (ticket 68, `Freshness::None`), and the
    // next event replaces what it shows.
    let mut rig = running("w2-base");
    rig.harness.get_by_label("Your team");
    rig.harness.run_steps(30);
    rig.harness.get_by_label("Your team");
    rig.harness.get_by_label("16200");
    let now = rig.harness.ctx.input(|input| input.time);
    let live = spec_of("w2-slots-and-kills-alt")["live"].clone();
    rig.shared
        .lock()
        .expect("state")
        .apply(&event(EventName::Live, live), Duration::from_secs_f64(now));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Your team");
    assert_eq!(count(&rig.harness, "12"), 2, "the new event is on screen");
}

#[test]
fn the_switch_the_hold_key_and_the_mode_decide_before_the_panel_paints() {
    // overlay.js:700 — `LolData.getItemDiffEnabled()` and `TIMER_MODES`; the
    // hold registry of shared.js:938.
    let spec = spec_of("w2-base");
    let mut off = shell_rig(&spec, &[("itemdiff_v1", "0")]);
    off.harness.run_steps(3);
    assert!(off.harness.query_by_label("Your team").is_none());

    let mut held = shell_rig(
        &spec,
        &[(
            "overlayHold_v1",
            &json!({ "itemdiff": { "mode": "hold", "key": "Tab" } }).to_string(),
        )],
    );
    held.harness.run_steps(3);
    assert!(held.harness.query_by_label("Your team").is_none());
    held.shared.lock().expect("state").apply(
        &event(EventName::GlobalKey, json!({ "key": "Tab", "down": true })),
        Duration::from_millis(100),
    );
    held.harness.run_steps(1);
    held.harness.get_by_label("Your team");

    for (label, mode, drawn) in [
        ("ARAM", json!("ARAM"), true),
        ("KIWI", json!("KIWI"), true),
        ("unknown", json!("UNKNOWN"), false),
        ("none", Value::Null, false),
    ] {
        let mut spec = spec_of("w2-base");
        spec["live"]["gameMode"] = mode;
        let mut rig = shell_rig(&spec, &[]);
        rig.harness.run_steps(3);
        assert_eq!(
            rig.harness.query_by_label("Your team").is_some(),
            drawn,
            "{label}"
        );
    }
}

#[test]
fn a_new_live_event_redraws_even_when_the_sums_stay_equal() {
    // overlay-w2.spec.js:17-19 — slots and kills change at equal sums and the
    // panel still shows the new rows.
    let mut rig = running("w2-base");
    rig.harness.get_by_label("16200");
    let now = rig.harness.ctx.input(|input| input.time);
    rig.shared.lock().expect("state").apply(
        &event(
            EventName::Live,
            spec_of("w2-slots-and-kills-alt")["live"].clone(),
        ),
        Duration::from_secs_f64(now),
    );
    rig.harness.run_steps(1);
    rig.harness.get_by_label("16200");
    assert_eq!(count(&rig.harness, "10"), 0, "the kills moved to 12 and 12");
    assert_eq!(count(&rig.harness, "12"), 2);
}

#[test]
fn the_shell_reads_the_ui_language_from_the_store_only() {
    // overlay-w2.spec.js:20-21 — `I18N.setLang("de")` retitles the panel; the
    // game client's own locale never does.
    let spec = spec_of("w2-base");
    let mut rig = shell_rig(&spec, &[]);
    rig.feed(
        EventName::Locale,
        json!({ "locale": "de_DE" }),
        Duration::ZERO,
    );
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Your team");

    let mut german = shell_rig(&spec, &[("uiLang_v1", "de")]);
    german.harness.run_steps(3);
    german.harness.get_by_label("Eigenes Team");
    german.harness.get_by_label("Item-Differenz");
}

#[test]
fn the_shell_paints_the_korean_panel() {
    // The Hangul words of the panel reach a face behind CssMono instead of a
    // missing glyph (ui/i18n.js `overlay.panel.itemdiff` and
    // `overlay.itemdiff.*`).
    let mut korean = shell_rig(&spec_of("w2-base"), &[("uiLang_v1", "ko")]);
    korean.harness.run_steps(3);
    for label in ["아이템 차이", "아군", "적군", "킬"] {
        assert!(
            korean.harness.query_by_label(label).is_some(),
            "{label} is painted"
        );
    }
    assert!(korean.harness.query_by_label("Your team").is_none());
}

fn saved_at(x: f64, y: f64) -> ShellRig {
    let position = json!({ "itemdiff": { "x": x, "y": y } }).to_string();
    let mut rig = shell_rig(&spec_of("w2-base"), &[("overlayPanelPos_v1", &position)]);
    rig.harness.run_steps(3);
    rig
}

#[test]
fn the_default_position_is_the_anchor_below_the_scoreboard() {
    // overlay.js:119 — 62/1920 and 168/1080 of the viewport.
    let rig = running("w2-base");
    let title = rig.harness.get_by_label("Item difference").rect();
    // 1 px border and 12 px padding to the left, the title line above.
    assert!(
        (title.left() - (62.0 + 13.0)).abs() < 0.01,
        "{}",
        title.left()
    );
    assert!(title.top() >= 168.0 + 13.0 - 0.5 && title.top() < 168.0 + 13.0 + 6.0);
}

#[test]
fn a_panel_saved_near_the_right_edge_is_clamped_with_its_real_width() {
    // overlay.js:136-145 — `clampPanelPos` gets the measured width: the plate
    // is 560 px, so at 1920 px it sits at 1360 at most and ends flush.
    let rig = saved_at(1700.0, 100.0);
    let kills_end = rig
        .harness
        .query_all_by_label("10")
        .map(|node| node.rect().right())
        .fold(f32::MIN, f32::max);
    assert!(
        kills_end <= 1920.0 - 13.0 + 0.01,
        "the plate runs off the right edge: {kills_end}"
    );
    assert!(kills_end >= 1920.0 - 13.0 - 1.0, "{kills_end}");
}

#[test]
fn a_panel_saved_near_the_bottom_edge_is_clamped_with_its_real_height() {
    // 413 px high: at y = 1000 it sits at 667.
    let rig = saved_at(300.0, 1000.0);
    let last = rig.harness.get_by_label("Janna").rect();
    assert!(last.bottom() <= 1080.0 - 13.0, "{}", last.bottom());
    assert!(last.bottom() >= 1080.0 - 13.0 - 58.0, "{}", last.bottom());
}

#[test]
fn a_panel_saved_beyond_the_top_left_corner_sits_at_the_origin() {
    let rig = saved_at(-50.0, -20.0);
    let title = rig.harness.get_by_label("Item difference").rect();
    assert!((title.left() - 13.0).abs() < 0.01, "{}", title.left());
    assert!(title.top() >= 12.5 && title.top() < 20.0, "{}", title.top());
}

fn move_mode(rig: &mut ShellRig, on: bool, at: u64) {
    rig.shared.lock().expect("state").apply(
        &event(EventName::MoveMode, json!({ "on": on })),
        Duration::from_millis(at),
    );
    rig.harness.run_steps(3);
}

/// The position the last drop saved for the panel.
fn saved_position(rig: &ShellRig) -> Value {
    let writes = rig.shell.writes.lock().expect("recording mutex").clone();
    let value = writes
        .iter()
        .rev()
        .find_map(|mutation| match &mutation.write {
            WriteCommand::Set { key, value } if key == "overlayPanelPos_v1" => Some(value.clone()),
            _ => None,
        })
        .expect("the drop saved a position");
    let map: Value = serde_json::from_str(&value).expect("the saved map is JSON");
    map["itemdiff"].clone()
}

#[test]
fn a_dragged_panel_is_clamped_with_its_real_size_and_stays_on_screen() {
    // overlay.js:169-181 — the drag clamps with `el.offsetWidth/Height`. The
    // panel was painted in the game before move mode, so its measured 560 x 413
    // px is the size of the outline and of the clamp.
    let mut rig = saved_at(1000.0, 100.0);
    move_mode(&mut rig, true, 100);
    // The outline lies over the content, which stays: a placeholder would be
    // the name alone.
    rig.harness.get_by_label("Your team");
    rig.harness.get_by_label("Item difference");

    rig.harness.hover_at(egui::pos2(1010.0, 110.0));
    rig.harness.run_steps(1);
    rig.harness.drag_at(egui::pos2(1010.0, 110.0));
    rig.harness.run_steps(2);
    // Far past the bottom right corner of the screen.
    rig.harness.hover_at(egui::pos2(1915.0, 1075.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(egui::pos2(1915.0, 1075.0));
    rig.harness.run_steps(2);

    let saved = saved_position(&rig);
    let (x, y) = (
        saved["x"].as_f64().expect("x"),
        saved["y"].as_f64().expect("y"),
    );
    assert!(x <= 1920.0 - 560.0, "the plate is 560 px wide: x = {x}");
    assert!(x > 1300.0, "the drop is clamped, not thrown back: x = {x}");
    assert!(y <= 1080.0 - 413.0, "the plate is 413 px high: y = {y}");
    assert!(y > 600.0, "the drop is clamped, not thrown back: y = {y}");

    // Back in the game the dropped panel is entirely on screen.
    move_mode(&mut rig, false, 200);
    let now = rig.harness.ctx.input(|input| input.time);
    rig.shared.lock().expect("state").apply(
        &event(EventName::Live, spec_of("w2-base")["live"].clone()),
        Duration::from_secs_f64(now),
    );
    rig.harness.run_steps(1);
    let janna = rig.harness.get_by_label("Janna").rect();
    let kills = rig
        .harness
        .query_all_by_label("10")
        .map(|node| node.rect().right())
        .fold(f32::MIN, f32::max);
    assert!(janna.bottom() <= 1080.0, "{}", janna.bottom());
    assert!(kills <= 1920.0, "{kills}");
}

#[test]
fn the_move_mode_names_the_panel_in_the_stored_ui_language() {
    let mut rig = shell_rig(&spec_of("w2-base"), &[("uiLang_v1", "de")]);
    rig.harness.run_steps(3);
    move_mode(&mut rig, true, 100);
    rig.harness.get_by_label("Item-Differenz");
}

#[test]
fn a_renamed_item_shows_at_equal_sums_after_the_catalog_reloads() {
    // overlay-w2-integration.test.mjs:196-198 — a new name with the same gold
    // shows once the load callback ran; nothing caches the old rows.
    let spec = spec_of("w2-base");
    let mut rig = shell_rig(&spec, &[]);
    rig.harness.run_steps(3);
    assert_eq!(count(&rig.harness, "Berserker's Greaves"), 2);

    let db = db_of(&spec);
    let mut items = serde_json::to_value(db.items()).expect("items serialize");
    items["3006"]["name"] = json!("Renamed Greaves");
    let renamed = item_db_from_replies(&items, Some(&json!({ "champions": {} })))
        .expect("the reply is an item table");
    rig.catalog.set(renamed);
    rig.harness.run_steps(1);
    assert_eq!(count(&rig.harness, "Renamed Greaves"), 2);
    assert_eq!(count(&rig.harness, "Berserker's Greaves"), 0);
    rig.harness.get_by_label("16200");
}

/// The answer of `get_data_dragon_version` of a host whose item answer is
/// `items`: the manifest it names, else 16.18.1.
fn manifest_like(items: &Result<Value, String>) -> Result<Value, String> {
    let named = items
        .as_ref()
        .ok()
        .and_then(|reply| reply["manifestVersion"].as_str())
        .unwrap_or("16.18.1");
    Ok(serde_json::json!({
        "manifestVersion": named, "manifestStale": false, "manifestRecheckAfterMs": 21_600_000,
    }))
}

/// Feeds the `live` payload of golden case `id` into a running shell, then
/// lets it paint two frames.
fn repaint_with(rig: &mut ShellRig, id: &str) {
    let live = spec_of(id)["live"].clone();
    let now = rig.harness.ctx.input(|input| input.time);
    rig.shared
        .lock()
        .expect("state")
        .apply(&event(EventName::Live, live), Duration::from_secs_f64(now));
    rig.harness.run_steps(2);
}

#[test]
fn swapped_items_a_stack_size_and_the_roster_order_repaint_at_the_same_sums() {
    // overlay-w2.spec.js:17-19 — the JS variants keep both sums and the
    // difference and still show the new rows: an item swapped in the same
    // slot, a different stack size, and a changed roster order. (The kills
    // variant is `a_new_live_event_redraws_even_when_the_sums_stay_equal`.)
    let mut rig = running("w2-base");
    let equal_sums = |harness: &Harness<'_, OverlayApp>| {
        count(harness, "16200") == 1
            && count(harness, "16100") == 1
            && harness
                .query_by_label("Item value difference: +100")
                .is_some()
    };
    assert!(equal_sums(&rig.harness), "the base sums");
    assert_eq!(count(&rig.harness, "Berserker's Greaves"), 2);
    assert_eq!(count(&rig.harness, "Sorcerer's Shoes"), 1);
    assert_eq!(count(&rig.harness, "Cloth Armor"), 1);
    assert_eq!(count(&rig.harness, "2"), 1, "one stack badge");
    assert!(
        rig.harness.get_by_label("Garen").rect().top()
            < rig.harness.get_by_label("LeeSin").rect().top(),
        "the base rows are in the roster's order"
    );

    // Garen's and Yasuo's first item swap for shoes: the names change, the
    // values and the sums do not.
    repaint_with(&mut rig, "w2-swap");
    assert!(equal_sums(&rig.harness), "the swapped rows keep both sums");
    assert_eq!(count(&rig.harness, "Berserker's Greaves"), 0);
    assert_eq!(count(&rig.harness, "Sorcerer's Shoes"), 3);

    // LeeSin's two Cloth Armors become one Cloak of Agility: same value, no
    // badge.
    repaint_with(&mut rig, "w2-count");
    assert!(equal_sums(&rig.harness));
    assert_eq!(count(&rig.harness, "Cloth Armor"), 0);
    assert_eq!(count(&rig.harness, "Cloak of Agility"), 1);
    assert_eq!(count(&rig.harness, "2"), 0, "the stack badge is gone");

    // Two allies trade places in the roster: no number moves, the rows do.
    repaint_with(&mut rig, "w2-order-swapped");
    assert!(equal_sums(&rig.harness));
    assert_eq!(
        count(&rig.harness, "Cloth Armor"),
        1,
        "the rows are the base ones"
    );
    assert!(
        rig.harness.get_by_label("LeeSin").rect().top()
            < rig.harness.get_by_label("Garen").rect().top(),
        "the rows follow the new roster order"
    );
}
