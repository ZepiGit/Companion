//! Oracle for the augment tier plates over the selection cards (`#augment-badges`
//! in `ui/overlay.html`): which plates the shell draws for the stream of
//! `augment-selection` snapshots, where, and in what colours.
//!
//! The offer, the ratings and the placement come from
//! `companion_core::overlay::augments`, whose golden files pin them to the
//! running JS; these tests prove the store feeds the consumer in event order,
//! that the shell shows the plates under the same conditions as
//! `renderAugmentBadges` on the one monotonic clock, and that the panel draws
//! what the model says.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod common;
#[path = "common/hangul_font.rs"]
mod hangul_font;

use common::{overlay_element, overlay_token};
use companion_core::overlay::augments::{badges, Badge, Controller, Env, Origin, Source};
use companion_core::prefs::Mutation;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{receive_event, OverlayApp, Shell};
use companion_overlay::panels::augment_badges;
use companion_overlay::panels::PanelCtx;
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use companion_overlay::theme::{css_color, Theme};
use egui_kittest::{kittest::Queryable, Harness};
use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The wall clock the preview fixtures were recorded on (`ORACLE_NOW_MS`).
const WALL_MS: f64 = 1_700_000_000_000.0;

fn install_test_fonts(ctx: &egui::Context) {
    let dir = repo_root().join("crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_fonts(ctx, regular, bold);
}

/// The `augment-selection` event of the preview scenario `ingame-augment-choice`:
/// an Arena offer with three rated cards on a 1920 x 1080 client.
fn scenario_snapshot() -> Value {
    let path = repo_root()
        .join("crates/companion-core/tests/fixtures/scenarios/ingame-augment-choice.json");
    let scenario: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("scenario exists"))
            .expect("scenario is JSON");
    scenario
        .into_iter()
        .find(|pair| pair[0] == "augment-selection")
        .map(|pair| pair[1].clone())
        .expect("the scenario carries an offer")
}

/// The same offer as a later revision of one generation.
fn revision(number: u64) -> Value {
    let mut snapshot = scenario_snapshot();
    snapshot["revision"] = json!(number);
    snapshot
}

/// What the unrated stage of the preview fixtures sends: the third card has
/// no identity and no rating.
fn with_unrated_third_card(mut snapshot: Value) -> Value {
    snapshot["choices"][2] = json!({
        "slot": 2, "key": "", "rawSourceKey": null, "localizedName": "\u{2013}", "rarity": null,
        "actionKind": "unknown", "currentLevel": null, "offeredLevel": null,
        "cardRectPx": snapshot["choices"][2]["cardRectPx"].clone(),
        "identityConfidence": 0, "rating": null,
    });
    snapshot
}

fn with_cards(mut snapshot: Value, count: usize) -> Value {
    let cards: Vec<Value> = snapshot["choices"]
        .as_array()
        .expect("cards")
        .iter()
        .take(count)
        .cloned()
        .collect();
    snapshot["choices"] = Value::Array(cards);
    snapshot
}

fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
}

struct NoShell;

impl Shell for NoShell {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}
}

// ---------------------------------------------------------------------------
// The model alone: the plates of a controller at a place and time.
// ---------------------------------------------------------------------------

fn env_1080p() -> Env {
    Env {
        overlays_allowed: true,
        window_hidden: false,
        moving: false,
        origin: Origin::new(0.0, 0.0, 1.0),
        mayhem_enabled: true,
        viewport: (1920.0, 1080.0),
        now_ms: 1_000.0,
        wall_now_s: WALL_MS / 1000.0,
        lang: companion_core::i18n::Lang::En,
    }
}

fn plates_of(snapshot: &Value, env: &Env) -> Vec<Badge> {
    let mut controller = Controller::new(true);
    controller.accept(snapshot, 1_000.0, 0.0);
    badges(&controller, env)
}

#[test]
fn three_valid_cards_make_three_plates_at_the_places_of_the_preview() {
    // tests/preview/preview.spec.js: cards at x 444/797/1154, 323 wide, y 180,
    // 530 high; centres 605.5/958.5/1315.5, top 620.99, 23 px tier font.
    let plates = plates_of(&scenario_snapshot(), &env_1080p());
    assert_eq!(plates.len(), 3);
    assert_eq!(
        plates.iter().map(|p| p.tier).collect::<Vec<_>>(),
        ["S", "B", "A"]
    );
    assert_eq!(
        plates.iter().map(|p| p.left).collect::<Vec<_>>(),
        [605.5, 958.5, 1315.5]
    );
    for plate in &plates {
        assert_eq!(plate.top, 620.99);
        assert_eq!(plate.height, 47.54);
        assert_eq!(plate.max_width, 307.0);
        assert_eq!(plate.metrics.tier_font, 23.0);
        assert_eq!(plate.mode, "arena");
        assert!(!plate.compact);
    }
}

#[test]
fn fewer_than_three_cards_make_no_plate_not_even_for_the_cards_there() {
    // Hidden at the first frame with fewer than three valid cards: the
    // consumer takes no offer of two (augment-selection.js:243).
    for count in [0, 1, 2] {
        let snapshot = with_cards(scenario_snapshot(), count);
        assert!(
            plates_of(&snapshot, &env_1080p()).is_empty(),
            "{count} cards"
        );
    }
    let four = {
        let mut snapshot = scenario_snapshot();
        let extra = snapshot["choices"][2].clone();
        snapshot["choices"]
            .as_array_mut()
            .expect("cards")
            .push(extra);
        snapshot
    };
    assert!(plates_of(&four, &env_1080p()).is_empty(), "four cards");
}

#[test]
fn a_card_that_is_not_valid_takes_the_whole_offer_with_it() {
    // augment-selection.js:243 — one card without a name, a wrong slot or an
    // identity confidence out of range is no offer.
    for mutate in [
        (|s: &mut Value| s["choices"][1]["localizedName"] = json!("")) as fn(&mut Value),
        |s| s["choices"][1]["slot"] = json!(2),
        |s| s["choices"][0]["identityConfidence"] = json!(1.5),
        |s| s["choices"][2]["cardRectPx"]["x"] = json!(900),
    ] {
        let mut snapshot = scenario_snapshot();
        mutate(&mut snapshot);
        assert!(plates_of(&snapshot, &env_1080p()).is_empty());
    }
}

#[test]
fn an_unrated_card_gets_no_plate_and_no_dash() {
    // overlay.js:855 — "An unrated slot returns null and gets no plate."
    let plates = plates_of(&with_unrated_third_card(scenario_snapshot()), &env_1080p());
    assert_eq!(
        plates.iter().map(|p| (p.slot, p.tier)).collect::<Vec<_>>(),
        [(0, "S"), (1, "B")]
    );
}

#[test]
fn the_arena_pick_rate_has_two_decimals_and_a_missing_one_none() {
    let rate = |pick_rate: Value| {
        let mut snapshot = scenario_snapshot();
        snapshot["choices"][0]["rating"]["pickRate"] = pick_rate;
        match plates_of(&snapshot, &env_1080p())[0].source.clone() {
            Source::PickRate { label, value, .. } => Some((label, value)),
            Source::Blitz => None,
        }
    };
    assert_eq!(
        rate(json!(0.09594457988939763)),
        Some(("Pick Rate ".to_owned(), "9.59%".to_owned()))
    );
    // A tie in the exact binary value rounds up, as `toFixed` does.
    assert_eq!(rate(json!(0.00125)).expect("a rate").1, "0.13%");
    assert_eq!(rate(json!(0)).expect("a rate").1, "0.00%");
    assert_eq!(rate(json!(1)).expect("a rate").1, "100.00%");
    // The Arena pick rate is nullable; nothing is invented for it.
    for missing in [
        json!(null),
        json!("0.1"),
        json!(true),
        json!(-0.01),
        json!(1.0001),
    ] {
        assert_eq!(rate(missing.clone()), None, "{missing}");
    }
}

#[test]
fn a_4k_client_at_double_scale_draws_half_size_plates_in_the_same_places() {
    // The client is 3840 x 2160 physical pixels, the window 1920 x 1080
    // points at scale 2: the resolution scale is 0.95, the icon 47 / 2.
    let mut snapshot = scenario_snapshot();
    snapshot["geometry"]["gameClientRectPx"] =
        json!({ "x": 0, "y": 0, "width": 3840, "height": 2160 });
    let env = Env {
        origin: Origin::new(0.0, 0.0, 2.0),
        ..env_1080p()
    };
    let plates = plates_of(&snapshot, &env);
    assert_eq!(plates.len(), 3);
    assert_eq!(plates[0].metrics.icon, 23.5);
    assert_eq!(plates[0].metrics.tier_font, 23.5);
    // The client is twice as large in pixels and the scale twice as large:
    // the centre of the first card stays where it was.
    assert_eq!(plates[0].left, 605.5);
}

// ---------------------------------------------------------------------------
// The panel alone: one frame of the plates on a canvas.
// ---------------------------------------------------------------------------

/// Every shape one frame of `augment_badges::paint` put on the canvas,
/// flattened.
fn painted_shapes(theme: &Theme, plates: &[Badge], scale: f32) -> Vec<egui::Shape> {
    painted_clipped(theme, plates, scale)
        .into_iter()
        .map(|(_, shape)| shape)
        .collect()
}

/// [`painted_shapes`] with the clip rect each shape was painted under.
fn painted_clipped(theme: &Theme, plates: &[Badge], scale: f32) -> Vec<(egui::Rect, egui::Shape)> {
    painted_in(theme, plates, scale, egui::vec2(1920.0, 1080.0), 1.0)
}

/// [`painted_clipped`] in a window of `size` points at `pixels_per_point`.
fn painted_in(
    theme: &Theme,
    plates: &[Badge],
    scale: f32,
    size: egui::Vec2,
    pixels_per_point: f32,
) -> Vec<(egui::Rect, egui::Shape)> {
    fn flatten(clip: egui::Rect, shape: egui::Shape, into: &mut Vec<(egui::Rect, egui::Shape)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes
                .into_iter()
                .for_each(|inner| flatten(clip, inner, into)),
            other => into.push((clip, other)),
        }
    }
    let ctx = egui::Context::default();
    install_test_fonts(&ctx);
    let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut shapes = Vec::new();
    // The fonts take effect on the second pass.
    for _ in 0..2 {
        shapes.clear();
        let mut input = egui::RawInput {
            screen_rect: Some(canvas),
            ..egui::RawInput::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(pixels_per_point);
        let mut output = ctx.run_ui(input, |ui| {
            theme.apply(ui.ctx());
            let panel = PanelCtx {
                theme,
                language: "en",
                scale,
            };
            augment_badges::paint(ui, plates, &panel);
        });
        let drawn = std::mem::take(&mut output.shapes);
        // Nothing here renders, so the texture deltas have no taker.
        output.drop_without_applying_deltas();
        for clipped in drawn {
            flatten(clipped.clip_rect, clipped.shape, &mut shapes);
        }
    }
    shapes
}

fn rects_filled_with(shapes: &[egui::Shape], fill: egui::Color32) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn a_plate_hangs_centred_from_its_top_and_stays_inside_its_maximum_width() {
    // .aug-badge: `translateX(-50%)`, `width: max-content`, `max-width`.
    let theme = Theme::overlay();
    let plates = plates_of(&scenario_snapshot(), &env_1080p());
    let shapes = painted_shapes(&theme, &plates, 1.0);
    let background = augment_badges::Colors::from_theme(&theme).background;
    let rects = rects_filled_with(&shapes, background);
    assert_eq!(rects.len(), 3);
    for (rect, plate) in rects.iter().zip(&plates) {
        assert!(
            (rect.center().x as f64 - plate.left).abs() < 0.01,
            "{rect:?}"
        );
        assert!((rect.top() as f64 - plate.top).abs() < 0.01);
        assert!((rect.height() as f64 - plate.height).abs() < 0.01);
        assert!(rect.width() as f64 <= plate.max_width + 0.01);
        assert!(rect.width() as f64 >= plate.metrics.min_width - 0.01);
    }
    // The three plates sit over three different cards, apart from each other.
    assert!(rects[0].right() < rects[1].left() && rects[1].right() < rects[2].left());
}

/// The first text shape painted with `text`: its position, size and clip rect.
fn text_of(
    shapes: &[(egui::Rect, egui::Shape)],
    text: &str,
) -> (egui::Pos2, egui::Vec2, egui::Rect) {
    shapes
        .iter()
        .find_map(|(clip, shape)| match shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                Some((shape.pos, shape.galley.size(), *clip))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {text:?} was painted"))
}

#[test]
fn both_copy_lines_start_at_the_left_edge_of_the_copy_block_without_a_gap() {
    // `.aug-badge-copy { display: flex; flex-direction: column;
    // justify-content: center }` with no row gap (ui/overlay.html:275): the
    // lines are left aligned at the same x, the second directly under the
    // first, and the block is centred in the plate. A short "Blitz" row is
    // not centred under "General".
    let theme = Theme::overlay();
    let plates = plates_of(&scenario_snapshot(), &env_1080p());
    let shapes = painted_clipped(&theme, &plates, 1.0);
    let general = text_of(&shapes, "General");
    let provider = text_of(&shapes, "Blitz");
    let m = &plates[1].metrics;
    assert_eq!(provider.0.x, general.0.x, "the same left edge");
    assert!(
        (provider.0.y - general.0.y - m.context_line as f32).abs() < 0.5,
        "no spacing between the rows: {general:?} {provider:?}"
    );
    assert!(
        provider.1.x < general.1.x,
        "the provider row is the shorter"
    );
    // The block is centred in the plate; the plate hangs from its top.
    let block = m.context_line + m.source_line;
    let centre = plates[1].top + plates[1].height / 2.0;
    assert!((f64::from(general.0.y) - (centre - block / 2.0)).abs() < 0.5);
}

#[test]
fn a_long_provider_row_is_cut_at_the_plate_and_the_context_line_ends_in_an_ellipsis() {
    // A card of 130 px keeps its text lines (maxWidth 114, above the compact
    // threshold) but leaves them too little room: the first line ends in an
    // ellipsis, the second is clipped at the plate's padding edge.
    let mut snapshot = scenario_snapshot();
    for index in 0..3 {
        snapshot["choices"][index]["cardRectPx"]["width"] = json!(130);
    }
    let plates = plates_of(&snapshot, &env_1080p());
    assert!(plates.iter().all(|plate| !plate.compact), "{plates:?}");
    let theme = Theme::overlay();
    let shapes = painted_clipped(&theme, &plates, 1.0);
    let background = augment_badges::Colors::from_theme(&theme).background;
    let plate_rects = rects_filled_with(
        &shapes
            .iter()
            .map(|(_, shape)| shape.clone())
            .collect::<Vec<_>>(),
        background,
    );
    let context = text_of(&shapes, "Blitz \u{b7} For Ahri");
    let rate = text_of(&shapes, "Pick Rate 9.59%");
    let m = &plates[0].metrics;
    assert_eq!(rate.0.x, context.0.x, "the same left edge");
    assert!((rate.0.y - context.0.y - m.context_line as f32).abs() < 0.5);
    let right_edge = plate_rects[0].right() - 1.0 - m.padding as f32;
    assert!(
        rate.1.x > right_edge - rate.0.x,
        "the row is wider than the copy block: {rate:?} {right_edge}"
    );
    assert!(
        rate.2.right() <= right_edge + 0.01,
        "and is cut at the padding edge: {:?}",
        rate.2
    );
    assert!(
        context.2.right() <= right_edge + 0.01 && context.0.x + context.1.x <= right_edge + 0.01,
        "the first line ends inside the block"
    );
    assert!(
        shapes.iter().any(|(_, shape)| matches!(
            shape,
            egui::Shape::Text(text) if text.galley.elided && text.galley.text().starts_with("Blitz")
        )),
        "the first line is elided"
    );
}

#[test]
fn the_shell_places_both_lines_of_every_plate_at_one_left_edge() {
    let mut rig = Rig::hd();
    rig.offer(scenario_snapshot());
    rig.frame();
    let general = rig.harness.get_by_label("General").rect();
    let provider = rig.harness.get_by_label("Blitz").rect();
    assert_eq!(provider.left(), general.left());
    // The copy block starts one gap after the tier cell, which the tier letter
    // centres in: cell right = letter centre + half the icon.
    let tier = rig.harness.get_by_label("B").rect();
    let metrics = plates_of(&scenario_snapshot(), &env_1080p())[1].metrics;
    let copy_left = tier.center().x + metrics.icon as f32 / 2.0 + metrics.gap as f32;
    assert!(
        (general.left() - copy_left).abs() < 0.5,
        "{tier:?} {general:?}"
    );
    // A line box is 11.67 px; the text sits at pixel positions, so the rows
    // are one line apart to within half a pixel (the default 3 px item
    // spacing of a column would make it 14.7).
    assert!(
        (provider.top() - general.top() - 11.67).abs() < 0.5,
        "no gap"
    );
    for (a, b) in rig
        .harness
        .query_all_by_label("Blitz \u{b7} For Ahri")
        .zip(rig.harness.query_all_by_label("Pick Rate 9.59%"))
    {
        assert_eq!(a.rect().left(), b.rect().left());
        assert!((b.rect().top() - a.rect().top() - 11.67).abs() < 0.5);
    }
}

#[test]
fn a_compact_plate_is_the_tier_letter_alone_in_its_minimum_width() {
    // .aug-badge--compact hides the copy; `width: max-content` is then the
    // icon, the padding and the three border pixels: `minWidth`.
    let mut snapshot = scenario_snapshot();
    for index in 0..3 {
        snapshot["choices"][index]["cardRectPx"]["width"] = json!(100);
    }
    // Narrow cards also need room between them: keep the left edges.
    snapshot["choices"][1]["cardRectPx"]["x"] = json!(797);
    let plates = plates_of(&snapshot, &env_1080p());
    assert_eq!(plates.len(), 3);
    assert!(plates.iter().all(|plate| plate.compact));
    let theme = Theme::overlay();
    let shapes = painted_shapes(&theme, &plates, 1.0);
    let rects = rects_filled_with(
        &shapes,
        augment_badges::Colors::from_theme(&theme).background,
    );
    for (rect, plate) in rects.iter().zip(&plates) {
        assert!(
            (rect.width() as f64 - plate.metrics.min_width).abs() < 0.01,
            "{rect:?}"
        );
    }
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["S", "B", "A"], "no text line on a compact plate");
}

#[test]
fn a_long_champion_name_ends_in_an_ellipsis_and_the_plate_keeps_its_maximum_width() {
    // tests/preview/augment-source.spec.js: the context line is clipped with
    // `text-overflow: ellipsis`; the plate never grows past `maxWidth`.
    let mut snapshot = scenario_snapshot();
    snapshot["championName"] = json!("Aurelion Sol \u{2013} deliberately long preview name");
    let plates = plates_of(&snapshot, &env_1080p());
    let theme = Theme::overlay();
    let shapes = painted_shapes(&theme, &plates, 1.0);
    let rects = rects_filled_with(
        &shapes,
        augment_badges::Colors::from_theme(&theme).background,
    );
    for (rect, plate) in rects.iter().zip(&plates) {
        assert!(rect.width() as f64 <= plate.max_width + 0.01, "{rect:?}");
    }
    assert!(
        (rects[0].width() as f64 - plates[0].max_width).abs() < 0.01,
        "the long first plate fills its maximum width"
    );
    let elided = |text: &str| {
        shapes.iter().any(|shape| {
            matches!(shape, egui::Shape::Text(shape) if shape.galley.text() == text && shape.galley.elided)
        })
    };
    assert!(elided(
        "Blitz \u{b7} For Aurelion Sol \u{2013} deliberately long preview name"
    ));
    assert!(!elided("General"), "a short line is not cut");
}

#[test]
fn the_plates_take_no_input() {
    // `pointer-events: none` and no input, button or link inside a plate.
    let mut rig = Rig::hd();
    rig.offer(scenario_snapshot());
    rig.frame();
    assert_no_interactive_roles(&rig);
}

#[test]
fn the_panel_takes_its_colours_from_the_theme_it_is_given() {
    // spec.md:155 — a panel reads the shell's theme, never a hex of its own.
    // Every value below is distinct and has no constant in the panel, so a
    // swapped or hard-coded colour shows.
    let mut theme = Theme::overlay();
    theme.card = css_color("#112233");
    theme.line_strong = css_color("#223344");
    theme.text = css_color("#334455");
    theme.muted = css_color("#445566");
    for (index, tone) in ["#010101", "#020202", "#030303", "#040404", "#050505"]
        .iter()
        .enumerate()
    {
        theme.tier[index] = css_color(tone);
        theme.tier_mayhem[index] = css_color(&tone.replace('0', "a"));
    }
    let arena = plates_of(&scenario_snapshot(), &env_1080p());
    let shapes = painted_shapes(&theme, &arena, 1.0);
    let fills = |color: egui::Color32| rects_filled_with(&shapes, color).len();

    let [r, g, b, _] = theme.card.to_array();
    assert_eq!(
        fills(egui::Color32::from_rgba_unmultiplied(r, g, b, 245)),
        3,
        "--card at 96 %"
    );
    assert_eq!(fills(theme.line_strong), 9, "three 1 px borders per plate");
    assert_eq!(fills(theme.tier[0]), 1, "S: --tier-s");
    assert_eq!(fills(theme.tier[2]), 1, "B: --tier-b");
    assert_eq!(fills(theme.tier[1]), 1, "A: --tier-a");

    let text_color = |text: &str| -> egui::Color32 {
        shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text:?} was painted"))
    };
    assert_eq!(text_color("S"), theme.text, "the tier letter");
    assert_eq!(
        text_color("Blitz \u{b7} For Ahri"),
        theme.text,
        "the scope line"
    );
    assert_eq!(text_color("Blitz"), theme.muted, "the provider line");

    // Mayhem draws its own scale.
    let mayhem = {
        let mut snapshot = scenario_snapshot();
        snapshot["mode"] = json!("mayhem");
        for index in 0..3 {
            let rating = &mut snapshot["choices"][index]["rating"];
            rating["mode"] = json!("mayhem");
            let url = if index == 1 {
                "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments"
            } else {
                "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=103"
            };
            rating["sourceUrl"] = json!(url);
        }
        plates_of(&snapshot, &env_1080p())
    };
    assert_eq!(mayhem.len(), 3);
    let shapes = painted_shapes(&theme, &mayhem, 1.0);
    assert_eq!(
        rects_filled_with(&shapes, theme.tier_mayhem[0]).len(),
        1,
        "S: --tier-mS"
    );
    assert_eq!(rects_filled_with(&shapes, theme.tier[0]).len(), 0);
}

#[test]
fn the_pick_rate_value_is_the_only_coloured_text() {
    // augment-selection.js:133 — teal for source tiers 1 and 2, grey for 3,
    // red for 4 and 5, the plate's own colour for anything else.
    let theme = Theme::overlay();
    let colour_of = |tier_id: Value| {
        let mut snapshot = scenario_snapshot();
        snapshot["choices"][0]["rating"]["tierId"] = tier_id;
        let plates = plates_of(&snapshot, &env_1080p());
        let shapes = painted_shapes(&theme, &plates[..1], 1.0);
        shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(text) if text.galley.text() == "Pick Rate 9.59%" => {
                    // Two pieces of one colour are one section.
                    let sections = &text.galley.job.sections;
                    Some((
                        sections.first()?.format.color,
                        sections.last()?.format.color,
                    ))
                }
                _ => None,
            })
            .expect("the pick rate row")
    };
    assert_eq!(colour_of(json!(1)), (theme.text, css_color("#24E8CC")));
    assert_eq!(colour_of(json!(2)).1, css_color("#24E8CC"));
    assert_eq!(colour_of(json!(3)).1, css_color("#BCC1C5"));
    assert_eq!(colour_of(json!(4)).1, css_color("#FC5C5C"));
    assert_eq!(colour_of(json!(5)).1, css_color("#FC5C5C"));
    for neutral in [
        json!(null),
        json!("1"),
        json!(0),
        json!(6),
        json!(1.5),
        json!(true),
    ] {
        assert_eq!(
            colour_of(neutral.clone()),
            (theme.text, theme.text),
            "{neutral}"
        );
    }

    // tests/preview/augment-source.spec.js:63 — the letter and the numeric id
    // conflict: label S with id 4 is red, label A with id 1 is turquoise.
    // A later revision changes only the value (20 grey, 100 neutral). A
    // missing id stays neutral, an invalid rate drops the row, a mode-scope
    // plate and a Mayhem offer never paint a pick rate.
    let pick = 0.095_944_579_889_397_63_f64;
    let mut snapshot = scenario_snapshot();
    snapshot["choices"][0]["rating"]["tierId"] = json!(4);
    snapshot["choices"][0]["rating"]["pickRate"] = json!(pick);
    snapshot["choices"][1]["rating"]["tierId"] = json!(1);
    snapshot["choices"][1]["rating"]["pickRate"] = json!(pick);
    snapshot["choices"][2]["rating"]["tierId"] = json!(1);
    snapshot["choices"][2]["rating"]["pickRate"] = json!(pick);
    let plates = plates_of(&snapshot, &env_1080p());
    assert_eq!(
        plates.iter().map(|plate| plate.tier).collect::<Vec<_>>(),
        ["S", "B", "A"]
    );
    assert_eq!(
        plates
            .iter()
            .map(|plate| plate.context.as_str())
            .collect::<Vec<_>>(),
        ["Blitz \u{b7} For Ahri", "General", "Blitz \u{b7} For Ahri"]
    );
    assert!(matches!(plates[1].source, Source::Blitz));
    match &plates[0].source {
        Source::PickRate { value, color, .. } => {
            assert_eq!(value, "9.59%");
            assert_eq!(
                *color,
                companion_core::overlay::augments::PickRateColor::Rgb(0xFC, 0x5C, 0x5C)
            );
        }
        Source::Blitz => panic!("label S with tier id 4 still has a pick rate"),
    }
    match &plates[2].source {
        Source::PickRate { value, color, .. } => {
            assert_eq!(value, "9.59%");
            assert_eq!(
                *color,
                companion_core::overlay::augments::PickRateColor::Rgb(0x24, 0xE8, 0xCC)
            );
        }
        Source::Blitz => panic!("label A with tier id 1 still has a pick rate"),
    }
    let shapes = painted_shapes(&theme, &plates[..1], 1.0);
    let section_color = |text: &str, last: bool| -> egui::Color32 {
        shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(painted) if painted.galley.text() == text => {
                    let sections = &painted.galley.job.sections;
                    let section = if last {
                        sections.last()
                    } else {
                        sections.first()
                    }?;
                    Some(section.format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text:?} was painted"))
    };
    assert_eq!(section_color("Pick Rate 9.59%", true), css_color("#FC5C5C"));
    assert_eq!(section_color("Pick Rate 9.59%", false), theme.text);
    assert_eq!(section_color("S", false), theme.text);
    assert_eq!(section_color("Blitz \u{b7} For Ahri", false), theme.text);
    let a_shapes = painted_shapes(&theme, &plates[2..], 1.0);
    assert_eq!(
        a_shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(painted) if painted.galley.text() == "Pick Rate 9.59%" => {
                    Some(painted.galley.job.sections.last()?.format.color)
                }
                _ => None,
            })
            .expect("the A plate paints its pick rate"),
        css_color("#24E8CC")
    );

    snapshot["revision"] = json!(snapshot["revision"].as_u64().unwrap_or(0) + 1);
    snapshot["ratingRevision"] = json!(snapshot["ratingRevision"].as_u64().unwrap_or(0) + 1);
    snapshot["choices"][0]["rating"]["pickRate"] = json!(0.2);
    snapshot["choices"][0]["rating"]["tierId"] = json!(3);
    snapshot["choices"][2]["rating"]["pickRate"] = json!(1);
    snapshot["choices"][2]["rating"]["tierId"] = json!(null);
    let plates = plates_of(&snapshot, &env_1080p());
    assert_eq!(
        plates.iter().map(|plate| plate.tier).collect::<Vec<_>>(),
        ["S", "B", "A"]
    );
    let shapes = painted_shapes(&theme, &plates, 1.0);
    let value_color = |text: &str| -> egui::Color32 {
        shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(painted) if painted.galley.text() == text => {
                    Some(painted.galley.job.sections.last()?.format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text:?} was painted"))
    };
    assert_eq!(value_color("Pick Rate 20.00%"), css_color("#BCC1C5"));
    assert_eq!(value_color("Pick Rate 100.00%"), theme.text);

    snapshot["revision"] = json!(snapshot["revision"].as_u64().unwrap_or(0) + 1);
    snapshot["choices"][0]["rating"]
        .as_object_mut()
        .expect("rating")
        .remove("tierId");
    snapshot["choices"][0]["rating"]["pickRate"] = json!(0);
    let plates = plates_of(&snapshot, &env_1080p());
    let shapes = painted_shapes(&theme, &plates[..1], 1.0);
    assert_eq!(
        shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(painted) if painted.galley.text() == "Pick Rate 0.00%" => {
                    Some(painted.galley.job.sections.last()?.format.color)
                }
                _ => None,
            })
            .expect("a missing tier id stays a neutral 0%"),
        theme.text
    );

    snapshot["revision"] = json!(snapshot["revision"].as_u64().unwrap_or(0) + 1);
    snapshot["choices"][0]["rating"]["pickRate"] = json!(null);
    snapshot["choices"][2]["rating"]["pickRate"] = json!(1.5);
    let plates = plates_of(&snapshot, &env_1080p());
    assert_eq!(plates.len(), 3);
    assert!(plates
        .iter()
        .all(|plate| matches!(plate.source, Source::Blitz)));
    assert_eq!(
        plates
            .iter()
            .map(|plate| plate.context.as_str())
            .collect::<Vec<_>>(),
        ["For Ahri", "General", "For Ahri"]
    );
    let shapes = painted_shapes(&theme, &plates, 1.0);
    assert!(
        shapes.iter().all(|shape| match shape {
            egui::Shape::Text(painted) => !painted.galley.text().contains('%'),
            _ => true,
        }),
        "an invalid pick rate paints no percentage"
    );

    let mayhem = {
        let mut snapshot = mayhem_snapshot(3);
        for index in 0..3 {
            let rating = &mut snapshot["choices"][index]["rating"];
            rating["pickRate"] = json!(pick);
            rating["tierId"] = json!(1);
        }
        plates_of(&snapshot, &env_1080p())
    };
    assert_eq!(mayhem.len(), 3);
    assert!(mayhem
        .iter()
        .all(|plate| matches!(plate.source, Source::Blitz)));
    let shapes = painted_shapes(&theme, &mayhem, 1.0);
    assert!(shapes.iter().all(|shape| match shape {
        egui::Shape::Text(painted) => {
            let text = painted.galley.text();
            !text.contains('%') && text != "PR" && text != "WR"
        }
        _ => true,
    }));
}

#[test]
fn the_colours_are_what_the_overlay_document_computes_for_the_plates() {
    // The overlay page carries no `data-theme`, so the terminal block of
    // themes.css is not in force there; the authority is the golden Chromium
    // recorded from the real renderer (`overlay_theme.json`, scene "augment
    // plates"), and nothing below rebuilds a cascade.
    let theme = Theme::overlay();
    let colors = augment_badges::Colors::from_theme(&theme);
    assert_eq!(colors.background, overlay_element("augment.background"));
    assert_eq!(colors.border, overlay_element("augment.border"));
    assert_eq!(colors.border, overlay_element("augment.border_right"));
    assert_eq!(colors.text, overlay_element("augment.tier"));
    assert_eq!(colors.text, overlay_element("augment.context"));
    assert_eq!(colors.muted, overlay_element("augment.source"));
    assert_eq!(colors.text, overlay_element("augment.pick_rate_label"));
    assert_eq!(overlay_token("--line-strong"), theme.line_strong);
    // The teal of the pick-rate value of source tier 1, as the model names it.
    let teal = overlay_element("augment.pick_rate_value");
    let plates = plates_of(&scenario_snapshot(), &env_1080p());
    match &plates[0].source {
        Source::PickRate { color, .. } => assert_eq!(
            *color,
            companion_core::overlay::augments::PickRateColor::Rgb(teal.r(), teal.g(), teal.b())
        ),
        Source::Blitz => panic!("the first card of the scenario has a pick rate"),
    }
    for (index, key) in ["s", "a", "b", "c", "d"].iter().enumerate() {
        assert_eq!(
            theme.tier[index],
            overlay_element(&format!("augment.edge_arena_{key}")),
            "arena tier {key}"
        );
        assert_eq!(
            theme.tier_mayhem[index],
            overlay_element(&format!("augment.edge_mayhem_{key}")),
            "mayhem tier {key}"
        );
    }
    // The accent edge of each plate in the panel is the one the tier has.
    let tones: Vec<_> = plates
        .iter()
        .map(|plate| augment_badges::tone(&theme, plate))
        .collect();
    assert_eq!(
        tones,
        [
            overlay_element("augment.edge_arena_s"),
            overlay_element("augment.edge_arena_b"),
            overlay_element("augment.edge_arena_a"),
        ]
    );

    // The rules the numbers in the panel come from: the frozen text of the
    // deleted `ui/overlay.html` (Ticket 63).
    let overlay = std::fs::read_to_string(
        repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let rule = &overlay[overlay.find("    .aug-badge {").expect("the plate rule")..];
    let rule = &rule[..rule.find('}').expect("rule ends")];
    for declaration in [
        "background: color-mix(in srgb, var(--card) 96%, transparent);",
        "border: 1px solid var(--line-strong);",
        "border-left: 2px solid var(--aug-tone, var(--line-strong));",
        "border-radius: 0;",
        "width: max-content;",
        "box-sizing: border-box;",
    ] {
        assert!(
            rule.contains(declaration),
            "`{declaration}` is gone from .aug-badge"
        );
    }
    for token in ["--tier-s", "--tier-a", "--tier-b", "--tier-c", "--tier-d"] {
        assert!(overlay.contains(&format!("--aug-tone: var({token});")));
    }
    assert!(
        overlay.contains("color: var(--muted)"),
        "the source line is --muted"
    );
}

// ---------------------------------------------------------------------------
// The shell: the store feeds the consumer, the frame judges time and place.
// ---------------------------------------------------------------------------

struct Rig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    mono_ms: Arc<AtomicU64>,
    /// Milliseconds the clocks have moved since the rig was built; the wall
    /// clock is `WALL_MS` plus this.
    moved_ms: Arc<AtomicU64>,
}

impl Rig {
    /// A window of `size` points at `scale`, at the desktop origin, with the
    /// overlays allowed and the Mayhem tier switch on.
    fn new(size: egui::Vec2, scale: f32) -> Self {
        Self::with_prefs(size, scale, &[])
    }

    fn with_prefs(size: egui::Vec2, scale: f32, prefs: &[(&str, &str)]) -> Self {
        Self::build(size, scale, prefs, true)
    }

    /// A window that has reported no position when its first frames run, as
    /// the real one before the host and the window system have placed it.
    fn unpositioned() -> Self {
        Self::build(egui::vec2(1920.0, 1080.0), 1.0, &[], false)
    }

    fn build(size: egui::Vec2, scale: f32, prefs: &[(&str, &str)], positioned: bool) -> Self {
        let mono_ms = Arc::new(AtomicU64::new(5_000));
        let moved_ms = Arc::new(AtomicU64::new(0));
        let clock = Arc::clone(&mono_ms);
        let moved = Arc::clone(&moved_ms);
        let mut state = OverlayState::new()
            .with_page_clock(PageClock::from_fn(move || {
                clock.load(Ordering::SeqCst) as f64 / 1000.0
            }))
            .with_wall_clock(WallClock::from_fn(move || {
                WALL_MS + moved.load(Ordering::SeqCst) as f64
            }));
        state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
        let mut entries = vec![("mayhemTier_v1".to_owned(), "1".to_owned())];
        entries.extend(
            prefs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
        );
        state.apply_storage_snapshot(entries);
        let shared = Arc::new(Mutex::new(state.clone()));
        let app = OverlayApp::new(state, true).with_shared(Arc::clone(&shared));
        let mut harness = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(scale)
            .with_step_dt(0.05)
            .build_eframe(move |cc| {
                install_test_fonts(&cc.egui_ctx);
                app
            });
        if positioned {
            // The window reports where it sits, the desktop origin, and the
            // frame that sees it runs before any test step: the position was
            // there from the start, which is not a change.
            harness
                .input_mut()
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .expect("the root viewport")
                .inner_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
            harness.run_steps(1);
        }
        Self {
            harness,
            shared,
            mono_ms,
            moved_ms,
        }
    }

    fn hd() -> Self {
        Self::new(egui::vec2(1920.0, 1080.0), 1.0)
    }

    /// An event as the pipe loop receives it, stamped on the store's clock.
    fn receive(&self, name: EventName, payload: Value) {
        let mut state = self.shared.lock().expect("state");
        receive_event(&mut state, &event(name, payload), None, &NoShell);
    }

    fn offer(&self, payload: Value) {
        self.receive(EventName::AugmentSelection, payload);
    }

    fn advance(&self, ms: u64) {
        self.mono_ms.fetch_add(ms, Ordering::SeqCst);
        self.moved_ms.fetch_add(ms, Ordering::SeqCst);
    }

    /// Only the monotonic clock moves.
    fn advance_monotonic(&self, ms: u64) {
        self.mono_ms.fetch_add(ms, Ordering::SeqCst);
    }

    /// The wall clock steps forward; the monotonic one does not.
    fn step_wall_forward(&self, ms: u64) {
        self.moved_ms.fetch_add(ms, Ordering::SeqCst);
    }

    /// The wall clock steps back (a clock correction); the monotonic one does not.
    fn step_wall_back(&self, ms: u64) {
        self.moved_ms.fetch_sub(ms, Ordering::SeqCst);
    }

    /// The host shows or hides the overlay window.
    fn show_window(&self, visible: bool) {
        self.shared
            .lock()
            .expect("state")
            .set_window_visible(visible);
    }

    /// The window has reported no position (yet, or any more).
    fn lose_window_position(&mut self) {
        self.harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .expect("the root viewport")
            .inner_rect = None;
    }

    /// The window reports another position.
    fn move_window_to(&mut self, at: egui::Pos2) {
        self.harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .expect("the root viewport")
            .inner_rect = Some(egui::Rect::from_min_size(at, egui::vec2(1920.0, 1080.0)));
    }

    fn frame(&mut self) {
        self.harness.run_steps(2);
    }

    fn plates_on_screen(&self) -> usize {
        self.harness.query_all_by_label("Blitz").count()
            + self
                .harness
                .query_all_by_label_contains("Blitz \u{b7}")
                .count()
    }

    fn visible(&self) -> bool {
        self.plates_on_screen() > 0
    }
}

#[test]
fn the_shell_paints_three_plates_with_their_tiers_and_two_lines() {
    let mut rig = Rig::hd();
    rig.offer(scenario_snapshot());
    rig.frame();
    for tier in ["S", "B", "A"] {
        rig.harness.get_by_label(tier);
    }
    assert_eq!(
        rig.harness
            .query_all_by_label("Blitz \u{b7} For Ahri")
            .count(),
        2
    );
    assert_eq!(rig.harness.query_all_by_label("Pick Rate 9.59%").count(), 2);
    rig.harness.get_by_label("General");
    rig.harness.get_by_label("Blitz");
    // The game already shows the augment names; the plates repeat none.
    assert!(rig.harness.query_by_label_contains("Preview").is_none());
    assert!(rig.harness.query_by_label_contains("\u{2013}").is_none());
}

#[test]
fn the_plates_sit_over_the_cards_in_the_window() {
    let mut rig = Rig::hd();
    rig.offer(scenario_snapshot());
    rig.frame();
    let tiers: Vec<egui::Rect> = ["S", "B", "A"]
        .iter()
        .map(|tier| rig.harness.get_by_label(tier).rect())
        .collect();
    // Each tier letter lies inside the horizontal span of its card and below
    // the card's description edge (y 180 + 0.85 * 530 = 630.5, less 20 % of
    // the plate height) — the plate hangs from 620.99.
    let cards = [(444.0, 767.0), (797.0, 1120.0), (1154.0, 1477.0)];
    for (rect, (left, right)) in tiers.iter().zip(cards) {
        assert!(rect.left() >= left && rect.right() <= right, "{rect:?}");
        assert!(rect.top() >= 620.99 && rect.bottom() <= 668.53, "{rect:?}");
    }
}

#[test]
fn two_cards_paint_nothing_and_a_third_brings_the_plates_back() {
    let mut rig = Rig::hd();
    rig.offer(revision(3));
    rig.frame();
    assert!(rig.visible());
    // The first frame with fewer than three valid cards hides the plates.
    rig.offer(with_cards(revision(4), 2));
    rig.frame();
    assert!(!rig.visible());
    assert!(rig.harness.query_by_label("S").is_none());
    rig.offer(revision(5));
    rig.frame();
    assert!(rig.visible());
}

#[test]
fn two_cards_as_the_first_offer_paint_nothing() {
    let mut rig = Rig::hd();
    rig.offer(with_cards(revision(3), 2));
    rig.frame();
    assert!(!rig.visible());
}

#[test]
fn an_unrated_card_has_no_plate_in_the_shell() {
    let mut rig = Rig::hd();
    rig.offer(with_unrated_third_card(revision(3)));
    rig.frame();
    rig.harness.get_by_label("S");
    rig.harness.get_by_label("B");
    assert!(rig.harness.query_by_label("A").is_none());
    assert_eq!(
        rig.harness
            .query_all_by_label("Blitz \u{b7} For Ahri")
            .count(),
        1
    );
    assert!(rig.harness.query_by_label_contains("\u{2013}").is_none());
}

/// `ingame-aram-mayhem`: the same three cards as a custom Mayhem offer
/// (queue 3270, no mode variant, patch 16.20.1, Ahri). Each rating takes the
/// Mayhem population, Blitz URL and null pick rate the fixture sends.
fn mayhem_snapshot(number: u64) -> Value {
    let mut snapshot = revision(number);
    snapshot["mode"] = json!("mayhem");
    snapshot["queueId"] = json!(3270);
    snapshot["modeVariant"] = Value::Null;
    snapshot["gamePatch"] = json!("16.20.1");
    snapshot["championName"] = json!("Ahri");
    for choice in snapshot["choices"].as_array_mut().expect("cards") {
        let champion = choice["rating"]["scope"] == "champion";
        let rating = choice.get_mut("rating").expect("rating");
        rating["pickRate"] = Value::Null;
        rating["mode"] = json!("mayhem");
        rating["modeVariant"] = Value::Null;
        rating["sourceVariant"] = Value::Null;
        rating["sourcePopulation"] = json!(if champion { "champion-mode" } else { "mode" });
        rating["championId"] = if champion { json!(103) } else { Value::Null };
        rating["sourcePatch"] = json!("16.20");
        rating["sourceUrl"] = json!(if champion {
            "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=103"
        } else {
            "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments"
        });
    }
    snapshot
}

/// The shell paints S/B/A with two champion rows, one general row and no pick rate.
#[test]
fn mayhem_queue_3270_paints_s_b_a_from_two_champion_rows_and_one_general_row() {
    let snapshot = mayhem_snapshot(3);

    let mut rig = Rig::hd();
    rig.offer(snapshot);
    rig.frame();
    let shapes = flattened_frame(&rig);
    assert_eq!(
        painted_tier_letters(&shapes),
        ["S", "B", "A"],
        "the Mayhem offer paints the three fixture tiers"
    );
    assert_eq!(
        shapes
            .iter()
            .filter(|(_, shape)| matches!(
                shape,
                egui::Shape::Text(text) if text.galley.text() == "Blitz"
            ))
            .count(),
        3,
        "every Mayhem plate names Blitz"
    );
    assert_eq!(
        shapes
            .iter()
            .filter(|(_, shape)| matches!(
                shape,
                egui::Shape::Text(text) if text.galley.text() == "For Ahri"
            ))
            .count(),
        2,
        "the two champion ratings name Ahri"
    );
    assert_eq!(
        shapes
            .iter()
            .filter(|(_, shape)| matches!(
                shape,
                egui::Shape::Text(text) if text.galley.text() == "General"
            ))
            .count(),
        1,
        "the mode rating is the one general row"
    );
    assert!(
        !shapes.iter().any(|(_, shape)| matches!(
            shape,
            egui::Shape::Text(text) if text.galley.text().contains('%')
        )),
        "a Mayhem rating has no pick rate"
    );
}

/// tests/preview/augment-source.spec.js:22-61, native Rig: a wrong source patch
/// drops only that plate, and missing population plus a wrong patch plus an
/// explicit unavailable rating drops every plate. Asserted on the painted
/// frame, not the blank harness before the first offer.
#[test]
fn a_wrong_patch_keeps_s_and_a_then_missing_population_wrong_patch_and_unavailable_paint_nothing() {
    let mut rig = Rig::hd();
    // The known three-plate offer, so the first assertion is not the empty start.
    rig.offer(mayhem_snapshot(3));
    rig.frame();
    for tier in ["S", "B", "A"] {
        rig.harness.get_by_label(tier);
    }

    // Spec :38-45: only the middle card's source patch is wrong.
    let mut wrong_patch = mayhem_snapshot(4);
    wrong_patch["choices"][1]["rating"]["sourcePatch"] = json!("16.19");
    rig.offer(wrong_patch);
    rig.frame();
    let shapes = flattened_frame(&rig);
    assert_eq!(
        painted_tier_letters(&shapes),
        ["S", "A"],
        "a wrong patch drops B and leaves native S and A"
    );
    assert!(
        text_was_painted(&shapes, "B").is_none(),
        "no B plate after the wrong patch"
    );
    assert!(
        text_was_painted(&shapes, "\u{2013}").is_none()
            && text_was_painted(&shapes, "Unrated").is_none(),
        "a dropped rating paints no dash and no Unrated plate"
    );
    // The two survivors keep the geometry of the ready three-plate offer.
    // The letter box itself has to sit on its card: a clip rect alone would
    // also match text painted somewhere else in the window.
    let cards = [(444.0_f32, 767.0), (1154.0, 1477.0)];
    let fills = plate_fills(&shapes);
    assert_eq!(fills.len(), 2, "exactly the S and A plates, got {fills:?}");
    for (letter, (left, right)) in ["S", "A"].into_iter().zip(cards) {
        let (pos, size, _clip) = text_was_painted(&shapes, letter).expect(letter);
        let letter_box = egui::Rect::from_min_size(pos, size);
        assert!(
            letter_box.left() >= left
                && letter_box.right() <= right
                && letter_box.top() >= 620.99
                && letter_box.bottom() <= 668.53
                && letter_box.height() > 0.0
                && letter_box.width() > 0.0,
            "{letter} left its card: {letter_box:?}"
        );
        assert!(
            fills.iter().any(|plate| plate.contains_rect(letter_box)),
            "{letter} is not inside a painted plate"
        );
    }

    // Spec :22-36: missing population, wrong patch, explicit unavailable.
    let mut suppressed = mayhem_snapshot(5);
    suppressed["choices"][0]["rating"]
        .as_object_mut()
        .expect("rating")
        .remove("sourcePopulation");
    suppressed["choices"][1]["rating"]["sourcePatch"] = json!("16.19");
    suppressed["choices"][2]["rating"]["label"] = Value::Null;
    suppressed["choices"][2]["rating"]["status"] = json!("unavailable");
    rig.offer(suppressed);
    rig.frame();
    let shapes = flattened_frame(&rig);
    assert!(
        painted_tier_letters(&shapes).is_empty(),
        "the three source failures suppress every native badge, got {:?}",
        painted_tier_letters(&shapes)
    );
    for text in [
        "S", "A", "B", "Blitz", "For Ahri", "General", "Unrated", "\u{2013}",
    ] {
        assert!(
            text_was_painted(&shapes, text).is_none(),
            "{text:?} was still painted"
        );
    }
    assert!(
        !shapes.iter().any(|(_, shape)| matches!(
            shape,
            egui::Shape::Text(text) if text.galley.text().contains('%')
        )),
        "a pick rate was still painted"
    );
    assert!(
        plate_fills(&shapes).is_empty(),
        "no plate background remains"
    );
}

/// The shapes the last Rig frame actually painted, clip rect included.
/// A query before `frame` would only see the blank start.
fn flattened_frame(rig: &Rig) -> Vec<(egui::Rect, egui::Shape)> {
    fn flatten(clip: egui::Rect, shape: egui::Shape, into: &mut Vec<(egui::Rect, egui::Shape)>) {
        match shape {
            egui::Shape::Vec(shapes) => {
                shapes
                    .into_iter()
                    .for_each(|inner| flatten(clip, inner, into));
            }
            other => into.push((clip, other)),
        }
    }
    let mut out = Vec::new();
    for clipped in &rig.harness.output().shapes {
        flatten(clipped.clip_rect, clipped.shape.clone(), &mut out);
    }
    out
}

/// Tier letters among the painted texts, in paint order.
fn painted_tier_letters(shapes: &[(egui::Rect, egui::Shape)]) -> Vec<&str> {
    shapes
        .iter()
        .filter_map(|(_, shape)| match shape {
            egui::Shape::Text(text) => {
                let letters = text.galley.text();
                ["S", "A", "B", "C", "D"]
                    .into_iter()
                    .find(|tier| *tier == letters)
            }
            _ => None,
        })
        .collect()
}

/// Position, size and clip of one exact painted string, if this frame drew it.
fn text_was_painted(
    shapes: &[(egui::Rect, egui::Shape)],
    text: &str,
) -> Option<(egui::Pos2, egui::Vec2, egui::Rect)> {
    shapes.iter().find_map(|(clip, shape)| match shape {
        egui::Shape::Text(shape) if shape.galley.text() == text => {
            Some((shape.pos, shape.galley.size(), *clip))
        }
        _ => None,
    })
}

/// Plate backgrounds of the last frame: the badge fill, not every rect.
fn plate_fills(shapes: &[(egui::Rect, egui::Shape)]) -> Vec<egui::Rect> {
    let fill = augment_badges::Colors::from_theme(&Theme::overlay()).background;
    shapes
        .iter()
        .filter_map(|(_, shape)| match shape {
            egui::Shape::Rect(rect) if rect.fill == fill && rect.rect.height() > 20.0 => {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_4k_client_paints_the_same_plates_at_double_scale() {
    // 3840 x 2160 physical pixels in a window of 1920 x 1080 points at 2x.
    let mut rig = Rig::new(egui::vec2(1920.0, 1080.0), 2.0);
    let mut snapshot = scenario_snapshot();
    snapshot["geometry"]["gameClientRectPx"] =
        json!({ "x": 0, "y": 0, "width": 3840, "height": 2160 });
    rig.offer(snapshot);
    rig.frame();
    for tier in ["S", "B", "A"] {
        rig.harness.get_by_label(tier);
    }
    assert!(rig.visible());
}

#[test]
fn a_window_that_has_not_reported_its_position_draws_no_plate() {
    // overlay.js:833 — `!overlayOrigin` hides the layer.
    let mut rig = Rig::hd();
    rig.harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .expect("the root viewport")
        .inner_rect = None;
    rig.offer(scenario_snapshot());
    rig.frame();
    assert!(!rig.visible());
}

#[test]
fn a_window_away_from_the_desktop_origin_shifts_the_plates_with_it() {
    // The cards are placed in desktop pixels; the window's own position is
    // taken off (ui/overlay.js:811, `innerPosition`).
    let mut rig = Rig::hd();
    rig.offer(scenario_snapshot());
    rig.frame();
    let at_origin = rig.harness.get_by_label("S").rect();
    rig.harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .expect("the root viewport")
        .inner_rect = Some(egui::Rect::from_min_size(
        egui::pos2(100.0, 50.0),
        egui::vec2(1920.0, 1080.0),
    ));
    rig.frame();
    let moved = rig.harness.get_by_label("S").rect();
    assert_eq!(moved.left(), at_origin.left() - 100.0);
    assert_eq!(moved.top(), at_origin.top() - 50.0);
}

// The conditions of `renderAugmentBadges` and `overlayVisible`.

/// A change a snapshot goes through between two revisions.
type Change = fn(Value) -> Value;

#[test]
fn the_phase_the_dialog_and_the_foreground_decide_whether_the_plates_show() {
    let hidden_dialog = |mut s: Value| {
        s["phase"] = json!("pending_hidden");
        s["dialogVisibility"] = json!("hidden");
        s["geometry"] = Value::Null;
        for card in s["choices"].as_array_mut().expect("cards") {
            card["cardRectPx"] = Value::Null;
        }
        s
    };
    let cases: [(&str, Change); 5] = [
        ("alt-tab", |mut s| {
            s["gameForeground"] = json!(false);
            s
        }),
        ("minimised", |mut s| {
            s["gameMinimized"] = json!(true);
            s
        }),
        ("foreground unknown", |mut s| {
            s.as_object_mut().expect("object").remove("gameForeground");
            s
        }),
        ("dialog uncertain", |mut s| {
            s["phase"] = json!("pending_hidden");
            s["dialogVisibility"] = json!("unknown");
            s["geometry"] = Value::Null;
            for card in s["choices"].as_array_mut().expect("cards") {
                card["cardRectPx"] = Value::Null;
            }
            s
        }),
        ("resolved", |mut s| {
            s["phase"] = json!("resolved");
            s["choices"] = json!([]);
            s["geometry"] = Value::Null;
            s
        }),
    ];
    for (why, change) in cases {
        let mut rig = Rig::hd();
        rig.offer(revision(3));
        rig.frame();
        assert!(rig.visible(), "{why}: the offer shows first");
        rig.offer(change(revision(4)));
        rig.frame();
        assert!(!rig.visible(), "{why}");
        // Alt-tab clears nothing: the next visible snapshot shows again.
        rig.offer(revision(5));
        rig.frame();
        assert!(rig.visible(), "{why}: back");
    }
    let mut rig = Rig::hd();
    rig.offer(hidden_dialog(revision(3)));
    rig.frame();
    assert!(!rig.visible(), "a hidden dialog as the first snapshot");
}

#[test]
fn the_plates_leave_with_the_evidence_and_a_newer_revision_renews_it() {
    let mut rig = Rig::hd();
    rig.offer(revision(3));
    rig.frame();
    assert!(rig.visible());
    rig.advance(1_199);
    rig.frame();
    assert!(rig.visible(), "1 ms before the TTL");
    rig.advance(1);
    rig.frame();
    assert!(!rig.visible(), "at the TTL");
    rig.offer(revision(4));
    rig.frame();
    assert!(rig.visible(), "a higher revision renews it");
}

#[test]
fn a_snapshot_the_consumer_drops_does_not_renew_the_evidence() {
    // augment-selection.js:224 — an equal or older revision returns before
    // the deadlines are touched, so the receipt of the dropped event is no
    // evidence (state follows event order).
    let mut rig = Rig::hd();
    rig.offer(revision(5));
    rig.frame();
    rig.advance(1_000);
    rig.offer(revision(5));
    rig.offer(revision(4));
    rig.advance(201);
    rig.frame();
    assert!(!rig.visible(), "1201 ms after the accepted snapshot");
}

/// The preview offer with ratings that are good for `seconds` from the wall
/// clock of the rig.
fn short_lived_ratings(revision: u64, seconds: u64) -> Value {
    let mut snapshot = revision_of(revision);
    for card in snapshot["choices"].as_array_mut().expect("cards") {
        card["rating"]["ttlSeconds"] = json!(seconds);
        card["rating"]["retrievedAtUnixSeconds"] = json!((WALL_MS / 1000.0) as u64);
        card["rating"]["evaluatedAtUnixSeconds"] = json!((WALL_MS / 1000.0) as u64);
    }
    snapshot
}

fn revision_of(number: u64) -> Value {
    revision(number)
}

#[test]
fn a_rating_is_decided_when_the_page_draws_and_not_when_it_expires() {
    // augment-selection.js:263, overlay.js:831-858 — the page rates the cards
    // when it draws: on an event of the stream, a switch, the language, move
    // mode or the window. Its timer watches the evidence, not the rating's own
    // expiry, so ratings that run out at +2 s stay on screen until the
    // evidence renewed at +1 s runs out at +2.2 s.
    let mut rig = Rig::hd();
    rig.offer(short_lived_ratings(3, 2));
    rig.frame();
    assert!(rig.visible());
    rig.advance(1_000);
    rig.offer(short_lived_ratings(4, 2));
    rig.frame();
    assert!(rig.visible(), "the renewed snapshot is rated at +1 s");
    rig.advance(1_000);
    rig.frame();
    assert!(
        rig.visible(),
        "+2 s: the ratings ran out, nothing drew again"
    );
    rig.advance(199);
    rig.frame();
    assert!(rig.visible(), "+2.199 s");
    rig.advance(1);
    rig.frame();
    assert!(!rig.visible(), "+2.2 s: the evidence runs out");
}

#[test]
fn a_restored_window_rates_the_cards_anew_and_a_hidden_one_shows_none() {
    // ui/overlay.js:909, 826, 833-836 — `visibilitychange` re-reads the origin
    // and draws; while `document.hidden` the layer is cleared. The geometry of
    // the window is the same after the restore, the ratings are not: they ran
    // out at +1 s while the evidence (1.2 s) is still good at +1.1 s.
    let mut rig = Rig::hd();
    rig.offer(short_lived_ratings(3, 1));
    rig.frame();
    assert!(rig.visible());
    rig.show_window(false);
    rig.frame();
    assert!(!rig.visible(), "no plates while the window is hidden");
    rig.advance(1_100);
    rig.show_window(true);
    rig.frame();
    assert!(!rig.visible(), "the restore draws, and the ratings ran out");

    // A restore inside the life of the ratings keeps the plates.
    let mut rig = Rig::hd();
    rig.offer(short_lived_ratings(3, 2));
    rig.frame();
    rig.show_window(false);
    rig.advance(100);
    rig.show_window(true);
    rig.frame();
    assert!(rig.visible());
    // A host that says "shown" again changes nothing.
    rig.advance(1_000);
    rig.show_window(true);
    rig.frame();
    assert!(rig.visible(), "no transition, no draw");
}

#[test]
fn the_first_frame_after_an_accepted_snapshot_invents_no_draw() {
    // augment-selection.js:262, overlay.js:898 — the page draws at the
    // acceptance; presenting a later frame does not rate again. Ratings of 1 s,
    // accepted at a source age of 900 ms, first frame at 1050 ms.
    let mut rig = Rig::hd();
    rig.advance(900);
    rig.offer(short_lived_ratings(3, 1));
    rig.advance(150);
    rig.frame();
    assert!(rig.visible(), "rated at 900 ms, shown at 1050 ms");
}

/// A store on a hand-moved clock with the overlays allowed and one offer
/// accepted at 5.9 s, and the window watch looking at a window that reports
/// `inner_rect` at 6.05 s.
fn watch_after_an_offer(
    first: Option<egui::Rect>,
    then: Option<egui::Rect>,
) -> (augment_badges::WindowWatch, OverlayState) {
    let mono_ms = Arc::new(AtomicU64::new(5_900));
    let clock = Arc::clone(&mono_ms);
    let mut state = OverlayState::new()
        .with_page_clock(PageClock::from_fn(move || {
            clock.load(Ordering::SeqCst) as f64 / 1000.0
        }))
        .with_wall_clock(WallClock::from_fn(|| WALL_MS));
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    receive_event(
        &mut state,
        &event(EventName::AugmentSelection, short_lived_ratings(3, 1)),
        None,
        &NoShell,
    );
    assert!(
        state.augment_redraw().is_some(),
        "the snapshot was accepted"
    );
    mono_ms.store(6_050, Ordering::SeqCst);
    let mut watch = augment_badges::WindowWatch::default();
    for inner_rect in [first, then] {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1920.0, 1080.0),
            )),
            ..egui::RawInput::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .expect("the root viewport")
            .inner_rect = inner_rect;
        let output = ctx.run_ui(input, |ui| {
            watch.observe(&state, ui.ctx(), (1920.0, 1080.0));
        });
        output.drop_without_applying_deltas();
    }
    (watch, state)
}

#[test]
fn the_very_first_observation_of_a_known_window_is_no_draw() {
    // The first position a window reports is the one it already had: the
    // accepted snapshot (5.9 s) stays the latest draw at 6.05 s.
    let at_origin = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1920.0, 1080.0),
    ));
    let (watch, state) = watch_after_an_offer(at_origin, at_origin);
    assert_eq!(watch.last_redraw(&state), state.augment_redraw());
    // The first observation that knows nothing, then the first position, is a
    // draw: it resolves the origin at 6.05 s.
    let (watch, state) = watch_after_an_offer(None, at_origin);
    let draw = watch.last_redraw(&state).expect("a draw");
    assert_eq!(draw.at, Duration::from_millis(6_050));
}

#[test]
fn the_first_valid_origin_after_an_unknown_one_is_a_draw() {
    // overlay.js:817-826, 898-899 — with an unknown origin the selection
    // handler calls `refreshOverlayOrigin()`, which assigns the resolved origin
    // and draws: the cards are rated at that moment, not at the acceptance.
    // Ratings of 1 s, accepted at a source age of 900 ms, the origin resolves
    // at 1050 ms while the evidence (1.2 s) is fresh: no plates.
    let mut rig = Rig::unpositioned();
    rig.frame();
    rig.advance(900);
    rig.offer(short_lived_ratings(3, 1));
    rig.advance(150);
    rig.frame();
    assert!(!rig.visible(), "no origin, no plates");
    rig.move_window_to(egui::pos2(0.0, 0.0));
    rig.frame();
    assert!(
        !rig.visible(),
        "rated anew at 1050 ms, when the origin resolved"
    );

    // The same sequence inside the life of the ratings keeps the plates.
    let mut rig = Rig::unpositioned();
    rig.frame();
    rig.advance(900);
    rig.offer(short_lived_ratings(3, 1));
    rig.advance(50);
    rig.move_window_to(egui::pos2(0.0, 0.0));
    rig.frame();
    assert!(
        rig.visible(),
        "rated at 950 ms, inside the life of the ratings"
    );

    // A valid origin that is lost and found again is a draw as well.
    let mut rig = Rig::hd();
    rig.offer(short_lived_ratings(3, 1));
    rig.frame();
    assert!(rig.visible());
    rig.lose_window_position();
    rig.advance(500);
    rig.frame();
    rig.advance(550);
    rig.move_window_to(egui::pos2(0.0, 0.0));
    rig.frame();
    assert!(!rig.visible(), "rated anew at 1050 ms");
}

#[test]
fn a_window_that_was_first_seen_changes_nothing_and_a_later_change_does() {
    // The first position the window reports is the one it already had.
    let mut rig = Rig::hd();
    rig.frame();
    rig.advance(900);
    rig.offer(short_lived_ratings(3, 1));
    rig.advance(100);
    rig.frame();
    assert!(
        rig.visible(),
        "the first observation was long before the offer"
    );
    // The window moves while no plates are due (the evidence of the first offer
    // has run out), and a frame sees it. The snapshot accepted afterwards is
    // the newer draw; observing the window only once plates are due would stamp
    // the move after that acceptance and rate the cards again.
    let mut rig = Rig::hd();
    rig.offer(short_lived_ratings(3, 2));
    rig.frame();
    assert!(rig.visible());
    rig.advance(1_300);
    rig.move_window_to(egui::pos2(5.0, 5.0));
    rig.frame();
    assert!(!rig.visible(), "the evidence ran out");
    rig.advance(100);
    rig.offer(short_lived_ratings(4, 2));
    rig.advance(700);
    rig.frame();
    assert!(
        rig.visible(),
        "rated at 1.4 s; the move was before the snapshot"
    );
}

#[test]
fn the_latest_draw_is_the_one_on_the_monotonic_clock_not_the_larger_wall_stamp() {
    // The wall clock jumps forward, the window draws, the clock is corrected
    // back, and a newer snapshot is accepted: the page rated that snapshot at
    // the corrected time, so its (smaller) wall time is the one that counts,
    // not the larger stamp of the older window draw.
    let mut rig = Rig::hd();
    rig.offer(short_lived_ratings(3, 5));
    rig.frame();
    assert!(rig.visible());
    rig.step_wall_forward(6_000);
    rig.move_window_to(egui::pos2(1.0, 0.0));
    rig.frame();
    rig.step_wall_back(5_000);
    rig.advance_monotonic(10);
    rig.offer(short_lived_ratings(4, 5));
    rig.frame();
    assert!(
        rig.visible(),
        "rated at +1 s of the wall clock, not at the +6 s of the older window draw"
    );
}

#[test]
fn an_event_a_switch_the_language_or_the_window_rate_the_cards_anew() {
    let rate_after = |trigger: &dyn Fn(&mut Rig)| {
        let mut rig = Rig::hd();
        rig.offer(short_lived_ratings(3, 2));
        rig.frame();
        rig.advance(1_000);
        rig.offer(short_lived_ratings(4, 2));
        rig.frame();
        rig.advance(1_000);
        rig.frame();
        assert!(rig.visible(), "kept until the page draws");
        trigger(&mut rig);
        rig.frame();
        rig.visible()
    };
    assert!(
        !rate_after(&|rig| rig.move_window_to(egui::pos2(1.0, 0.0))),
        "a window move draws"
    );
    assert!(
        !rate_after(&|rig| rig.receive(
            EventName::AppStorageChanged,
            json!({ "key": "uiLang_v1", "value": "de", "sourceId": "main" }),
        )),
        "a language change draws"
    );
    assert!(
        !rate_after(&|rig| {
            // A value that does not move is no change event; off and on is.
            for value in ["0", "1"] {
                rig.receive(
                    EventName::AppStorageChanged,
                    json!({ "key": "mayhemTier_v1", "value": value, "sourceId": "main" }),
                );
            }
        }),
        "the Mayhem switch draws"
    );
    assert!(
        !rate_after(&|rig| rig.receive(EventName::MoveMode, json!({ "on": false }))),
        "move mode draws"
    );
    assert!(
        !rate_after(&|rig| rig.offer(short_lived_ratings(5, 2))),
        "an event of the stream draws"
    );
    assert!(
        rate_after(&|rig| rig.offer(short_lived_ratings(4, 2))),
        "a snapshot the consumer drops draws nothing"
    );
    assert!(
        rate_after(&|rig| rig.receive(
            EventName::AppStorageChanged,
            json!({ "key": "overlayOpacity_v1", "value": "10", "sourceId": "main" }),
        )),
        "a key the plates do not read draws nothing"
    );
}

#[test]
fn the_ages_in_the_snapshot_shorten_its_life() {
    let mut rig = Rig::hd();
    let mut snapshot = revision(3);
    snapshot["freshnessAgeMs"] = json!(1_000);
    snapshot["visibilityAgeMs"] = json!(1_000);
    snapshot["identityAgeMs"] = json!(1_000);
    rig.offer(snapshot);
    rig.advance(199);
    rig.frame();
    assert!(rig.visible());
    rig.advance(2);
    rig.frame();
    assert!(!rig.visible());
}

#[test]
fn the_master_switch_the_tier_switch_and_move_mode_each_hide_the_plates() {
    let mut rig = Rig::hd();
    rig.offer(revision(3));
    rig.frame();
    assert!(rig.visible());

    // Move mode shows frames, not plates.
    rig.receive(EventName::MoveMode, json!({ "on": true }));
    rig.offer(revision(4));
    rig.frame();
    assert!(!rig.visible());
    rig.receive(EventName::MoveMode, json!({ "on": false }));
    rig.offer(revision(5));
    rig.frame();
    assert!(rig.visible());

    // The master switch off clears the offer; on again does not bring it
    // back, only a newer generation does.
    rig.receive(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 2 }),
    );
    rig.frame();
    assert!(!rig.visible());
    rig.receive(
        EventName::OverlayControl,
        json!({ "enabled": true, "revision": 3 }),
    );
    rig.offer(revision(6));
    rig.frame();
    assert!(
        !rig.visible(),
        "the generation ended with the master switch"
    );
    let mut next_generation = revision(1);
    next_generation["generation"] = json!(2);
    rig.offer(next_generation);
    rig.frame();
    assert!(rig.visible());

    // The Mayhem tier switch: only a literal one turns it on.
    rig.receive(
        EventName::AppStorageChanged,
        json!({ "key": "mayhemTier_v1", "value": "0", "sourceId": "main" }),
    );
    rig.frame();
    assert!(!rig.visible());
    rig.receive(
        EventName::AppStorageChanged,
        json!({ "key": "mayhemTier_v1", "value": "true", "sourceId": "main" }),
    );
    rig.frame();
    assert!(!rig.visible());
    rig.receive(
        EventName::AppStorageChanged,
        json!({ "key": "mayhemTier_v1", "value": "1", "sourceId": "main" }),
    );
    rig.frame();
    assert!(rig.visible());
}

#[test]
fn the_plates_need_no_hold_key() {
    // There is no hold row for the plates: a missing `overlayHold_v1` entry
    // defaults every panel to hold-Tab, and this one must not follow it.
    let mut rig = Rig::hd();
    rig.offer(revision(3));
    rig.frame();
    assert!(rig.visible());
    let hold = json!({ "augment-badges": { "mode": "hold", "key": "Tab" } }).to_string();
    let mut rig = Rig::with_prefs(
        egui::vec2(1920.0, 1080.0),
        1.0,
        &[("overlayHold_v1", hold.as_str())],
    );
    rig.offer(revision(3));
    rig.frame();
    assert!(
        rig.visible(),
        "even a stored hold entry is no business of the plates"
    );
}

#[test]
fn the_texts_follow_the_ui_language_and_only_a_language_code_counts() {
    let mut german = Rig::with_prefs(egui::vec2(1920.0, 1080.0), 1.0, &[("uiLang_v1", "de")]);
    german.offer(revision(3));
    german.frame();
    assert_eq!(
        german.harness.query_all_by_label("Pickrate 9.59%").count(),
        2
    );
    assert_eq!(
        german
            .harness
            .query_all_by_label("Blitz \u{b7} F\u{fc}r Ahri")
            .count(),
        2
    );
    german.harness.get_by_label("Allgemein");

    // A regional code is no language code (`I18N.getLang()`): English.
    let mut regional = Rig::with_prefs(egui::vec2(1920.0, 1080.0), 1.0, &[("uiLang_v1", "de_DE")]);
    regional.offer(revision(3));
    regional.frame();
    regional.harness.get_by_label("General");
}

#[test]
fn the_plates_paint_their_korean_texts() {
    // The Hangul words of the badges reach a face behind the plate's
    // monospace instead of a missing glyph (`overlay.augments.*` of
    // ui/i18n.js).
    let mut korean = Rig::with_prefs(egui::vec2(1920.0, 1080.0), 1.0, &[("uiLang_v1", "ko")]);
    korean.offer(revision(3));
    korean.frame();
    assert_eq!(korean.harness.query_all_by_label("선택률 9.59%").count(), 2);
    korean.harness.get_by_label("모드 기준");
    assert!(korean.harness.query_by_label("General").is_none());
}

#[test]
fn the_frame_comes_back_when_the_plates_are_due_to_leave() {
    // The gate's expiry plan covers the plates: a frame lands a millisecond
    // after the evidence runs out, without a new event.
    let mut rig = Rig::hd();
    rig.offer(revision(3));
    rig.frame();
    // 200 ms of the 1200 are left; the idle tick (250 ms) comes later.
    let after = rig
        .harness
        .state()
        .repaint_after(Duration::from_millis(6_000));
    assert_eq!(after, Duration::from_millis(201));
}

// ---------------------------------------------------------------------------
// Small clients: the layout of tests/preview/preview.spec.js "augment badge
// client layout at 1080 / 1568", a window of CSS px at a device pixel ratio
// over a game client of the same physical size, the capture still 1920 x 1080.
// ---------------------------------------------------------------------------

/// `Math.round`: half up, also for the ties `f64::round` takes away from zero.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn round2(value: f64) -> f64 {
    js_round(value * 100.0) / 100.0
}

/// What `expectedLayout` of augment-source.spec.js computes for one card,
/// from the formula and not from the model. `client` is
/// `geometry.gameClientRectPx` (x, y, width, height), already in capture px.
#[derive(Debug)]
struct Expected {
    min_width: f64,
    max_width: f64,
    height: f64,
    top: f64,
    tier_font: f64,
    padding: f64,
    icon: f64,
    card_left: f64,
    card_right: f64,
    card_bottom: f64,
    client_bottom: f64,
    desc_bottom: f64,
}

fn expected_plate(
    client: (f64, f64, f64, f64),
    card: &Value,
    scale: f64,
    viewport: (f64, f64),
    capture: (f64, f64),
) -> Expected {
    let f = |key: &str| card[key].as_f64().expect("a card coordinate");
    let (cx, cy, cw, ch) = client;
    let s = (0.5 * (cw / 3840.0 + ch / 2400.0)).clamp(0.4, 1.0);
    let icon = round2((50.0 * s).trunc() / scale);
    let tier_font = icon;
    let text_height = round2(0.7 * tier_font);
    let padding = round2(0.7 * text_height);
    let gap = round2(0.5 * text_height);
    let context_font = round2((text_height / 2.0).max(10.0));
    let context_line = round2(context_font * 14.0 / 12.0);
    let source_font = round2((text_height * 11.0 / 24.0).max(10.0));
    let source_line = round2(source_font * 12.0 / 11.0);
    let min_width = round2(icon + 2.0 * padding + 3.0);
    let compact_threshold = round2(min_width + gap + 65.0 * context_font / 12.0);
    let card_width = f("width") * cw / capture.0 / scale;
    let card_height = f("height") * ch / capture.1 / scale;
    // augment-source.spec.js `expectedLayout`: the client origin is part of
    // the card, so a client shifted by -220 px moves the plates with it.
    let card_top = (cy + f("y") * ch / capture.1) / scale;
    let card_centre = (cx + (f("x") + f("width") / 2.0) * cw / capture.0) / scale;
    let first = (card_centre - card_width / 2.0 + 8.0).max(8.0);
    let last = (card_centre + card_width / 2.0 - 8.0).min(viewport.0 - 8.0);
    let max_width = round2(last - first);
    assert!(
        max_width >= compact_threshold,
        "the spec's cards are not compact"
    );
    let content = icon.max(round2(context_line + source_line));
    let height = round2(content + 2.0 * padding + 2.0);
    let desc_bottom = card_top + 0.85 * card_height;
    let client_bottom = (cy + ch) / scale;
    let highest_top = (cy / scale + 8.0).max(8.0);
    let lowest_top = viewport.1.min(client_bottom) - 8.0 - height;
    let top = round2(lowest_top.min(highest_top.max(desc_bottom - 0.2 * height)));
    Expected {
        min_width,
        max_width,
        height,
        top,
        tier_font,
        padding,
        icon,
        card_left: card_centre - card_width / 2.0,
        card_right: card_centre + card_width / 2.0,
        card_bottom: card_top + card_height,
        client_bottom,
        desc_bottom,
    }
}

/// One painted text: what it reads, where it starts, its size, whether it was
/// cut with an ellipsis, and its font size.
#[derive(Debug)]
struct Painted {
    text: String,
    pos: egui::Pos2,
    size: egui::Vec2,
    elided: bool,
    font: f32,
    /// The clip the row was painted under. A value that fits its own galley
    /// can still be cut by a narrower row clip.
    clip: egui::Rect,
}

fn texts_inside(shapes: &[(egui::Rect, egui::Shape)], plate: egui::Rect) -> Vec<Painted> {
    shapes
        .iter()
        .filter_map(|(clip, shape)| match shape {
            egui::Shape::Text(text) if plate.contains(text.pos) => Some(Painted {
                text: text.galley.text().to_owned(),
                pos: text.pos,
                size: text.galley.size(),
                elided: text.galley.elided,
                font: text.galley.job.sections[0].format.font_id.size,
                clip: *clip,
            }),
            _ => None,
        })
        .collect()
}

/// preview.spec.js:587-613 for one window size, ratio and language: three
/// readable plates, apart, inside the client and their cards, at the place
/// and in the size of the formula, every text whole.
fn small_client_layout(viewport: (f64, f64), dpr: f64, language: &str) {
    let lang = companion_core::i18n::Lang::from_code(language).expect("a language");
    let (context_of, source_of, general) = match lang {
        companion_core::i18n::Lang::De => {
            ("Blitz \u{b7} F\u{fc}r Ahri", "Pickrate 9.59%", "Allgemein")
        }
        _ => ("Blitz \u{b7} For Ahri", "Pick Rate 9.59%", "General"),
    };
    // The game client in physical pixels, `round(inner * devicePixelRatio)`.
    // (x, y, width, height), same tuple `expected_plate` takes.
    let client = (
        0.0,
        0.0,
        js_round(viewport.0 * dpr),
        js_round(viewport.1 * dpr),
    );
    let mut snapshot = revision(50);
    snapshot["geometry"]["gameClientRectPx"] =
        json!({ "x": 0, "y": 0, "width": client.2 as u64, "height": client.3 as u64 });
    let geometry = &snapshot["geometry"];
    let capture = (
        geometry["captureWidthPx"].as_f64().expect("capture width"),
        geometry["captureHeightPx"]
            .as_f64()
            .expect("capture height"),
    );
    let env = Env {
        origin: Origin::new(0.0, 0.0, dpr),
        viewport,
        lang,
        ..env_1080p()
    };
    let plates = plates_of(&snapshot, &env);
    assert_eq!(
        plates.iter().map(|p| p.tier).collect::<Vec<_>>(),
        ["S", "B", "A"]
    );

    let theme = Theme::overlay();
    let size = egui::vec2(viewport.0 as f32, viewport.1 as f32);
    let shapes = painted_in(&theme, &plates, 1.0, size, dpr as f32);
    let rects = rects_filled_with(
        &shapes
            .iter()
            .map(|(_, shape)| shape.clone())
            .collect::<Vec<_>>(),
        augment_badges::Colors::from_theme(&theme).background,
    );
    assert_eq!(rects.len(), 3, "one plate per card");
    let close = |a: f64, b: f64, what: &str| assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
    for (index, (rect, plate)) in rects.iter().zip(&plates).enumerate() {
        let e = expected_plate(
            client,
            &snapshot["choices"][index]["cardRectPx"],
            dpr,
            viewport,
            capture,
        );
        let at = format!("{language} {viewport:?} plate {index}: {rect:?} {e:?}");
        let (left, right, top, bottom) = (
            f64::from(rect.left()),
            f64::from(rect.right()),
            f64::from(rect.top()),
            f64::from(rect.bottom()),
        );
        assert!(!plate.compact, "{at}");
        assert!(rect.width() > 0.0, "{at}");
        assert!(f64::from(rect.width()) <= e.max_width + 0.5, "{at}");
        assert!(f64::from(rect.width()) >= e.min_width - 0.5, "{at}");
        // Inside the client.
        assert!(left >= 0.0 && right <= client.2 / dpr, "{at}");
        assert!(top >= 0.0 && bottom <= e.client_bottom, "{at}");
        // At the place and in the height of the formula.
        close(top, e.desc_bottom - 0.2 * e.height, &at);
        close(f64::from(rect.height()), e.height, &at);
        // Inside the card, and above the client's lower edge.
        assert!(
            left >= e.card_left + 7.9 && right <= e.card_right - 7.9,
            "{at}"
        );
        assert!(bottom <= e.card_bottom - 7.9, "{at}");
        assert!(
            bottom <= viewport.1.min(e.client_bottom) - 8.0 + 0.5,
            "{at}"
        );
        let centre = f64::from(rect.center().x);
        assert!(
            (centre - (e.card_left + e.card_right) / 2.0).abs() <= 1.0,
            "{at}"
        );
        // Apart from the plate before it.
        if index > 0 {
            assert!(rects[index - 1].right() <= rect.left(), "{at}");
        }

        // The tier letter, the context line and the source line, whole and
        // inside the plate's content box.
        let (context, source) = if index == 1 {
            (general, "Blitz")
        } else {
            (context_of, source_of)
        };
        let texts = texts_inside(&shapes, *rect);
        assert_eq!(
            texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
            [plate.tier, context, source],
            "{at}"
        );
        // `textFits`: `scrollWidth <= clientWidth + 1`; the text sits on the
        // physical pixel grid, a fraction of a point off the unrounded edge.
        let content_right = rect.right() - 1.0 - e.padding as f32;
        for text in &texts {
            assert!(!text.elided, "{at}: {text:?} is cut");
            assert!(
                text.pos.x + text.size.x <= content_right + 1.0,
                "{at}: {text:?} overflows"
            );
            assert!(text.pos.x >= rect.left(), "{at}: {text:?}");
        }
        let tier = &texts[0];
        assert!(
            tier.size.x <= e.icon as f32 + 0.01,
            "{at}: {tier:?} leaves its cell"
        );
        assert!(
            (f64::from(tier.font) - e.tier_font).abs() < 0.05,
            "{at}: {tier:?}"
        );
    }

    // The shell at the same window, ratio and language draws its plates in
    // those places: every tier letter and every line lies inside a plate.
    let mut rig = Rig::with_prefs(size, dpr as f32, &[("uiLang_v1", language)]);
    rig.offer(snapshot.clone());
    rig.frame();
    let inside_a_plate = |label: egui::Rect| {
        rects
            .iter()
            .any(|plate| plate.expand(0.5).contains_rect(label))
    };
    for (index, tier) in ["S", "B", "A"].into_iter().enumerate() {
        let label = rig.harness.get_by_label(tier).rect();
        assert!(
            rects[index].expand(0.5).contains_rect(label),
            "{tier}: {label:?}"
        );
    }
    for (text, count) in [(context_of, 2), (source_of, 2), (general, 1), ("Blitz", 1)] {
        let labels: Vec<egui::Rect> = rig
            .harness
            .query_all_by_label(text)
            .map(|node| node.rect())
            .collect();
        assert_eq!(labels.len(), count, "{text}");
        assert!(
            labels.iter().all(|label| inside_a_plate(*label)),
            "{text}: {labels:?}"
        );
    }

    // Native stand-in for `pointer-events: none`: the painted plates expose no
    // interactive AccessKit role. Win32 click-through is a separate check.
    assert_no_interactive_roles(&rig);
}

/// The same absence `the_plates_take_no_input` asserts at Full HD: no button,
/// link, text field or checkbox in the native view.
fn assert_no_interactive_roles(rig: &Rig) {
    for role in [
        egui::accesskit::Role::Button,
        egui::accesskit::Role::Link,
        egui::accesskit::Role::TextInput,
        egui::accesskit::Role::CheckBox,
    ] {
        assert_eq!(rig.harness.query_all_by_role(role).count(), 0, "{role:?}");
    }
}

#[test]
fn a_1080_by_720_window_at_1_25_keeps_three_whole_plates_apart_inside_the_client_in_english() {
    small_client_layout((1080.0, 720.0), 1.25, "en");
}

#[test]
fn a_1080_by_720_window_at_1_25_keeps_three_whole_plates_apart_inside_the_client_in_german() {
    small_client_layout((1080.0, 720.0), 1.25, "de");
}

#[test]
fn a_1568_by_1029_window_at_1_5_keeps_three_whole_plates_apart_inside_the_client_in_english() {
    small_client_layout((1568.0, 1029.0), 1.5, "en");
}

#[test]
fn a_1568_by_1029_window_at_1_5_keeps_three_whole_plates_apart_inside_the_client_in_german() {
    small_client_layout((1568.0, 1029.0), 1.5, "de");
}

// ---------------------------------------------------------------------------
// augment-source.spec.js:183 — Mayhem plates on the three surfaces, the same
// offer shifted up by 220 CSS px, and the Arena pick-rate row in four
// languages. The helper takes the snapshot, the mode and the client origin;
// the window size and the device pixel ratio stay on the surface.
// ---------------------------------------------------------------------------

/// One row of the spec matrix: CSS window, device pixel ratio.
#[derive(Clone, Copy)]
struct Surface {
    viewport: (f64, f64),
    dpr: f64,
}

const SURFACES: [Surface; 3] = [
    Surface {
        viewport: (1080.0, 720.0),
        dpr: 1.0,
    },
    Surface {
        viewport: (1568.0, 1029.0),
        dpr: 1.5,
    },
    Surface {
        viewport: (1920.0, 1080.0),
        dpr: 2.0,
    },
];

/// The preview offer of `augmentSelectionSnapshot`, retargeted: `mode` is
/// `mayhem` or `arena`, the client rect is `round(viewport * dpr)` at
/// `origin` (physical px), and a Mayhem card has no pick rate.
fn matrix_snapshot(
    mode: &str,
    surface: Surface,
    origin: (f64, f64),
    revision_number: u64,
) -> Value {
    let mut snapshot = revision(revision_number);
    snapshot["mode"] = json!(mode);
    snapshot["queueId"] = json!(if mode == "arena" { 1700 } else { 2400 });
    snapshot["championName"] = json!("Ahri");
    let client = (
        origin.0,
        origin.1,
        js_round(surface.viewport.0 * surface.dpr),
        js_round(surface.viewport.1 * surface.dpr),
    );
    snapshot["geometry"]["gameClientRectPx"] = json!({
        "x": client.0,
        "y": client.1,
        "width": client.2,
        "height": client.3,
    });
    if mode != "arena" {
        // A Mayhem rating is usable only when its mode, population and Blitz
        // URL match the offer (`source_matches`). The Arena fixture's pick
        // rate is not a Mayhem field.
        for choice in snapshot["choices"].as_array_mut().expect("cards") {
            let champion = choice["rating"]["scope"] == "champion";
            if let Some(rating) = choice.get_mut("rating") {
                rating["pickRate"] = Value::Null;
                rating["mode"] = json!(mode);
                rating["sourcePopulation"] = json!(if champion { "champion-mode" } else { "mode" });
                let champion_id = rating["championId"].as_u64().unwrap_or(103);
                rating["sourceUrl"] = json!(format!(
                    "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem{}",
                    if champion {
                        format!("_champion?champion_id={champion_id}")
                    } else {
                        "_augments".to_owned()
                    }
                ));
            }
        }
    }
    snapshot
}

/// Mayhem plates of one surface, then the same offer with the client moved
/// up by 220 CSS px (`-Math.round(220 * devicePixelRatio)`).
fn mayhem_plates_then_shifted(surface: Surface) {
    let lang = companion_core::i18n::Lang::De;
    let snapshot = matrix_snapshot("mayhem", surface, (0.0, 0.0), 80);
    let client = client_rect(&snapshot);
    let capture = capture_of(&snapshot);
    let env = Env {
        origin: Origin::new(0.0, 0.0, surface.dpr),
        viewport: surface.viewport,
        lang,
        ..env_1080p()
    };
    let plates = plates_of(&snapshot, &env);
    assert_eq!(
        plates
            .iter()
            .map(|plate| plate.mode.as_str())
            .collect::<Vec<_>>(),
        ["mayhem", "mayhem", "mayhem"]
    );
    let theme = Theme::overlay();
    let size = egui::vec2(surface.viewport.0 as f32, surface.viewport.1 as f32);
    let shapes = painted_in(&theme, &plates, 1.0, size, surface.dpr as f32);
    let rects = plate_backgrounds(&shapes, &theme);
    assert_eq!(rects.len(), 3, "one Mayhem plate per card");
    let close = |a: f64, b: f64, what: &str| assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
    for (index, (rect, plate)) in rects.iter().zip(&plates).enumerate() {
        let e = expected_plate(
            client,
            &snapshot["choices"][index]["cardRectPx"],
            surface.dpr,
            surface.viewport,
            capture,
        );
        let at = format!(
            "mayhem {:?} plate {index}: {rect:?} {e:?}",
            surface.viewport
        );
        assert_eq!(plate.mode, "mayhem", "{at}");
        assert!(!plate.compact, "{at}");
        assert!(f64::from(rect.width()) <= e.max_width + 0.5, "{at}");
        assert!(f64::from(rect.width()) >= e.min_width - 0.5, "{at}");
        close(f64::from(rect.top()), e.top, &at);
        close(f64::from(rect.height()), e.height, &at);
        assert!(
            f64::from(rect.left()) >= e.card_left + 7.9
                && f64::from(rect.right()) <= e.card_right - 7.9,
            "{at}"
        );
        assert!(
            f64::from(rect.left()) >= 8.0 && f64::from(rect.right()) <= surface.viewport.0 - 7.9,
            "{at}"
        );
        assert!(f64::from(rect.top()) >= 8.0, "{at}");
        assert!(
            f64::from(rect.bottom()) <= surface.viewport.1.min(e.client_bottom) - 8.0 + 0.5,
            "{at}"
        );
        assert!(f64::from(rect.bottom()) <= e.card_bottom - 7.9, "{at}");
        assert!(
            (f64::from(rect.center().x) - (e.card_left + e.card_right) / 2.0).abs() <= 1.0,
            "{at}"
        );
        let texts = texts_inside(&shapes, *rect);
        let (context, source) = if index == 1 {
            ("Allgemein", "Blitz")
        } else {
            ("F\u{fc}r Ahri", "Blitz")
        };
        assert_eq!(
            texts
                .iter()
                .map(|text| text.text.as_str())
                .collect::<Vec<_>>(),
            [plate.tier, context, source],
            "{at}"
        );
        let tier = &texts[0];
        assert!(
            (f64::from(tier.font) - e.tier_font).abs() < 0.05,
            "{at}: {tier:?}"
        );
        if index > 0 {
            assert!(rects[index - 1].right() <= rect.left(), "{at}");
        }
    }

    // The next revision moves the client up by 220 CSS px. The plates follow
    // and stay inside the viewport, not under the old card edge.
    let shifted_y = -js_round(220.0 * surface.dpr);
    let shifted = matrix_snapshot("mayhem", surface, (0.0, shifted_y), 81);
    let shifted_client = client_rect(&shifted);
    let shifted_plates = plates_of(
        &shifted,
        &Env {
            origin: Origin::new(0.0, 0.0, surface.dpr),
            viewport: surface.viewport,
            lang,
            ..env_1080p()
        },
    );
    let shifted_shapes = painted_in(&theme, &shifted_plates, 1.0, size, surface.dpr as f32);
    let shifted_rects = plate_backgrounds(&shifted_shapes, &theme);
    assert_eq!(
        shifted_rects.len(),
        3,
        "the shifted offer still has three plates"
    );
    for (index, rect) in shifted_rects.iter().enumerate() {
        let e = expected_plate(
            shifted_client,
            &shifted["choices"][index]["cardRectPx"],
            surface.dpr,
            surface.viewport,
            capture,
        );
        let at = format!(
            "shifted {:?} plate {index}: {rect:?} {e:?}",
            surface.viewport
        );
        assert!(f64::from(rect.top()) >= 8.0, "{at}");
        close(f64::from(rect.top()), e.top, &at);
        assert!(
            f64::from(rect.bottom()) <= surface.viewport.1.min(e.client_bottom) - 8.0 + 0.6,
            "{at}"
        );
        assert!(
            f64::from(rect.left()) >= e.card_left + 7.9
                && f64::from(rect.right()) <= e.card_right - 7.9,
            "{at}"
        );
    }

    let mut rig = Rig::with_prefs(size, surface.dpr as f32, &[("uiLang_v1", "de")]);
    rig.offer(snapshot);
    rig.frame();
    assert_no_interactive_roles(&rig);
}

fn client_rect(snapshot: &Value) -> (f64, f64, f64, f64) {
    let rect = &snapshot["geometry"]["gameClientRectPx"];
    (
        rect["x"].as_f64().expect("client x"),
        rect["y"].as_f64().expect("client y"),
        rect["width"].as_f64().expect("client width"),
        rect["height"].as_f64().expect("client height"),
    )
}

fn capture_of(snapshot: &Value) -> (f64, f64) {
    (
        snapshot["geometry"]["captureWidthPx"]
            .as_f64()
            .expect("capture width"),
        snapshot["geometry"]["captureHeightPx"]
            .as_f64()
            .expect("capture height"),
    )
}

fn plate_backgrounds(shapes: &[(egui::Rect, egui::Shape)], theme: &Theme) -> Vec<egui::Rect> {
    rects_filled_with(
        &shapes
            .iter()
            .map(|(_, shape)| shape.clone())
            .collect::<Vec<_>>(),
        augment_badges::Colors::from_theme(theme).background,
    )
}

/// Arena pick-rate row of one surface: the localized label and `9.59%` both
/// fit inside the copy block, in every language of the spec.
fn arena_pick_rate_fits(surface: Surface) {
    let labels = [
        ("en", "Pick Rate"),
        ("de", "Pickrate"),
        ("es", "Selecci\u{f3}n"),
        ("ko", "\u{c120}\u{d0dd}\u{b960}"),
    ];
    let theme = Theme::overlay();
    let size = egui::vec2(surface.viewport.0 as f32, surface.viewport.1 as f32);
    for (index, (language, label)) in labels.iter().enumerate() {
        let lang = companion_core::i18n::Lang::from_code(language).expect("a language");
        let snapshot = matrix_snapshot("arena", surface, (0.0, 0.0), 100 + index as u64);
        let env = Env {
            origin: Origin::new(0.0, 0.0, surface.dpr),
            viewport: surface.viewport,
            lang,
            ..env_1080p()
        };
        let plates = plates_of(&snapshot, &env);
        assert_eq!(plates.len(), 3, "{language}");
        let shapes = painted_in(&theme, &plates, 1.0, size, surface.dpr as f32);
        let rects = plate_backgrounds(&shapes, &theme);
        // Cards 0 and 2 carry the champion pick rate; card 1 is mode-wide.
        for slot in [0, 2] {
            let texts = texts_inside(&shapes, rects[slot]);
            let row = texts
                .iter()
                .find(|text| text.text.starts_with(label))
                .unwrap_or_else(|| panic!("{language} slot {slot}: no {label:?} in {texts:?}"));
            let value_at = row
                .text
                .find("9.59%")
                .unwrap_or_else(|| panic!("{language} slot {slot}: {row:?} has no 9.59%"));
            assert!(
                row.text[value_at..].starts_with("9.59%"),
                "{language}: {row:?}"
            );
            assert!(!row.elided, "{language} slot {slot}: {row:?} is cut");
            let plate = plates[slot].clone();
            let copy_right = match &plate.source {
                Source::PickRate { .. } => {
                    let e = expected_plate(
                        client_rect(&snapshot),
                        &snapshot["choices"][slot]["cardRectPx"],
                        surface.dpr,
                        surface.viewport,
                        capture_of(&snapshot),
                    );
                    rects[slot].right() - 1.0 - e.padding as f32
                }
                Source::Blitz => panic!("{language} slot {slot} has no pick rate"),
            };
            assert!(
                row.pos.x + row.size.x <= copy_right + 0.5,
                "{language} slot {slot}: {row:?} leaves the copy block at {copy_right}"
            );
            assert!(
                row.clip.left() <= row.pos.x + 0.5
                    && row.pos.x + row.size.x <= row.clip.right() + 0.5,
                "{language} slot {slot}: {row:?} leaves its clip"
            );
        }
    }
}

#[test]
fn mayhem_plates_at_1080_by_720_and_1x_fit_then_follow_a_client_shifted_up_220px() {
    mayhem_plates_then_shifted(SURFACES[0]);
}

#[test]
fn mayhem_plates_at_1568_by_1029_and_1_5x_fit_then_follow_a_client_shifted_up_220px() {
    mayhem_plates_then_shifted(SURFACES[1]);
}

#[test]
fn mayhem_plates_at_1920_by_1080_and_2x_fit_then_follow_a_client_shifted_up_220px() {
    mayhem_plates_then_shifted(SURFACES[2]);
}

#[test]
fn arena_pick_rate_label_and_value_fit_at_1080_by_720_and_1x() {
    arena_pick_rate_fits(SURFACES[0]);
}

#[test]
fn arena_pick_rate_label_and_value_fit_at_1568_by_1029_and_1_5x() {
    arena_pick_rate_fits(SURFACES[1]);
}

#[test]
fn arena_pick_rate_label_and_value_fit_at_1920_by_1080_and_2x() {
    arena_pick_rate_fits(SURFACES[2]);
}

// ---------------------------------------------------------------------------
// Pictures: the plates over the dark plate colour at the real window sizes.
// ---------------------------------------------------------------------------

fn snapshot_of(name: &str, mut rig: Rig, offer: Value) {
    rig.offer(offer);
    rig.frame();
    rig.harness.snapshot(name);
}

#[test]
fn snapshot_1080p_three_cards() {
    snapshot_of(
        "augment_badges_1080p-three-cards",
        Rig::hd(),
        scenario_snapshot(),
    );
}

#[test]
fn snapshot_4k_three_cards() {
    let mut snapshot = scenario_snapshot();
    snapshot["geometry"]["gameClientRectPx"] =
        json!({ "x": 0, "y": 0, "width": 3840, "height": 2160 });
    snapshot_of(
        "augment_badges_4k-three-cards",
        Rig::new(egui::vec2(1920.0, 1080.0), 2.0),
        snapshot,
    );
}

#[test]
fn snapshot_unrated_card() {
    snapshot_of(
        "augment_badges_unrated-card",
        Rig::hd(),
        with_unrated_third_card(scenario_snapshot()),
    );
}

#[test]
fn snapshot_two_cards_draw_nothing() {
    snapshot_of(
        "augment_badges_two-cards",
        Rig::hd(),
        with_cards(scenario_snapshot(), 2),
    );
}

#[test]
fn snapshot_german() {
    snapshot_of(
        "augment_badges_german",
        Rig::with_prefs(egui::vec2(1920.0, 1080.0), 1.0, &[("uiLang_v1", "de")]),
        scenario_snapshot(),
    );
}

#[test]
fn snapshot_compact_plates() {
    let mut snapshot = scenario_snapshot();
    for index in 0..3 {
        snapshot["choices"][index]["cardRectPx"]["width"] = json!(100);
    }
    snapshot_of("augment_badges_compact", Rig::hd(), snapshot);
}
