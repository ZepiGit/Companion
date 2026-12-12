//! Scoreboard placement and visible numeric output, independent of system fonts.
use companion_core::overlay::item_diff::view::{AssetVersions, ItemDiffView};
use companion_core::prefs::PrefStore;
use companion_core::scoreboard::{RectPx, RowBand, ScoreboardGeometry};
use companion_overlay::panels::item_diff_scoreboard::{self, Geometry};
use egui::{Pos2, Rect, Vec2};

fn geometry() -> Geometry {
    Geometry {
        board: ScoreboardGeometry {
            client_width: 2560,
            client_height: 1440,
            panel: RectPx {
                x: 508,
                y: 316,
                width: 1540,
                height: 614,
            },
            header_separator_y: 406,
            seam_x: 1278,
            rows: std::array::from_fn(|i| RowBand {
                y: 413 + i as i32 * 101,
                height: 101,
            }),
        },
        game_client_rect_px: RectPx {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        },
        global_scale_milli: Some(550),
    }
}

fn view() -> ItemDiffView {
    ItemDiffView::build(
        Some(&serde_json::json!({
            "inGame": true, "gameMode": "CLASSIC", "team": "ORDER",
            "players": [
                {"key": "ally", "team": "ORDER", "champion": "Ahri", "items": []},
                {"key": "enemy", "team": "CHAOS", "champion": "Ashe", "items": []}
            ]
        })),
        None,
        None,
        &AssetVersions::default(),
        &PrefStore::new("scoreboard-test"),
    )
    .expect("synthetic roster")
}

#[test]
fn fixture_anchors_match_the_free_bands_and_bottom_tab() {
    let p = item_diff_scoreboard::placement(
        &geometry(),
        (2560, 1440),
        None,
        Pos2::ZERO,
        1.0,
        Rect::from_min_size(Pos2::ZERO, Vec2::new(2560.0, 1440.0)),
    )
    .expect("placement");
    assert_eq!(p.left[0], Pos2::new(952.0, 435.0));
    assert_eq!(p.right[0], Pos2::new(1671.0, 435.0));
    assert_eq!(p.pair[0], Pos2::new(1268.0, 435.0));
    assert_eq!(
        p.tab,
        Rect::from_min_max(Pos2::new(1128.0, 929.0), Pos2::new(1428.0, 963.0))
    );
}

#[test]
fn client_scaling_and_monitor_origin_do_not_use_panel_scale() {
    let mut g = geometry();
    g.board.client_width = 1920;
    g.board.client_height = 1080;
    g.game_client_rect_px = RectPx {
        x: 1920,
        y: 100,
        width: 1920,
        height: 1080,
    };
    g.board.panel = RectPx {
        x: 381,
        y: 237,
        width: 1155,
        height: 461,
    };
    g.board.seam_x = 959;
    g.board.rows = std::array::from_fn(|i| RowBand {
        y: 310 + i as i32 * 76,
        height: 76,
    });
    let p = item_diff_scoreboard::placement(
        &g,
        (1920, 1080),
        None,
        Pos2::new(1920.0, 100.0),
        1.0,
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0)),
    )
    .expect("scaled placement");
    let s = 76.0 / 101.0;
    assert!((p.left[0].x - (959.0 - 326.0 * s)).abs() < 0.001);
    assert!((p.right[0].y - (310.0 + 22.0 * s)).abs() < 0.001);
    assert!((p.tab.width() - 300.0 * s).abs() < 0.001);
}

#[test]
fn moving_to_a_negative_monitor_uses_live_origin_at_scaled_dpi() {
    let g = geometry();
    let live_origin = Pos2::new(-2560.0, -180.0);
    let window_origin = Pos2::new(-2600.0, -210.0);
    let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(2200.0, 1300.0));
    let p = item_diff_scoreboard::placement(
        &g,
        (2560, 1440),
        Some(live_origin),
        window_origin,
        1.25,
        window,
    )
    .expect("moved placement");
    assert_eq!(
        p.left[0],
        Pos2::new((952.0 + 40.0) / 1.25, (435.0 + 30.0) / 1.25)
    );
    assert_eq!(
        p.tab.min,
        Pos2::new((1128.0 + 40.0) / 1.25, (929.0 + 30.0) / 1.25)
    );
    assert!(item_diff_scoreboard::placement(
        &g,
        (1920, 1080),
        Some(live_origin),
        window_origin,
        1.25,
        window
    )
    .is_none());
}

#[test]
fn stale_uneven_or_offscreen_geometry_is_not_usable() {
    let mut g = geometry();
    let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(2560.0, 1440.0));
    assert!(
        item_diff_scoreboard::placement(&g, (1920, 1080), None, Pos2::ZERO, 1.0, window).is_none()
    );
    g.board.rows[2].height = 120;
    assert!(
        item_diff_scoreboard::placement(&g, (2560, 1440), None, Pos2::ZERO, 1.0, window).is_none()
    );
    assert!(item_diff_scoreboard::placement(
        &geometry(),
        (2560, 1440),
        None,
        Pos2::ZERO,
        1.0,
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))
    )
    .is_none());
}

#[test]
fn latest_geometry_message_and_live_hud_scale_control_drawing() {
    use companion_ipc::{AppEvent, EventName};
    use companion_overlay::store::OverlayState;
    use serde_json::value::RawValue;
    let mut state = OverlayState::new();
    let send = |state: &mut OverlayState, name, payload: serde_json::Value| {
        state.apply(
            &AppEvent {
                name,
                payload: RawValue::from_string(payload.to_string()).expect("JSON"),
            },
            std::time::Duration::ZERO,
        );
    };
    let g = geometry();
    let mut payload = serde_json::to_value(&g.board).expect("board");
    payload["gameClientRectPx"] = serde_json::to_value(g.game_client_rect_px).expect("rect");
    payload["globalScaleMilli"] = serde_json::json!(550);
    send(&mut state, EventName::ScoreboardGeometry, payload.clone());
    assert!(state.scoreboard_geometry().is_some());
    send(
        &mut state,
        EventName::Live,
        serde_json::json!({"inGame":true,"hud":{"globalScaleMilli":600}}),
    );
    assert!(state.scoreboard_geometry().is_none());
    payload["globalScaleMilli"] = serde_json::json!(600);
    send(&mut state, EventName::ScoreboardGeometry, payload);
    assert!(state.scoreboard_geometry().is_some());
    send(
        &mut state,
        EventName::ScoreboardGeometry,
        serde_json::json!({"globalScaleMilli":null,"cacheKey":null}),
    );
    assert!(state.scoreboard_geometry().is_none());
}

#[test]
fn placement_follows_the_most_recent_live_or_jungle_client_rect() {
    use companion_ipc::{AppEvent, EventName};
    use companion_overlay::store::OverlayState;
    use serde_json::value::RawValue;
    let mut state = OverlayState::new();
    for (name, payload, time, expected_x) in [
        (
            EventName::Live,
            serde_json::json!({"inGame":true,"hud":{"gameClientRectPx":{"x":0,"y":0,"width":2560,"height":1440}}}),
            1,
            0,
        ),
        (
            EventName::JungleTracker,
            serde_json::json!({"geometry":{"gameClientRectPx":{"x":-2560,"y":-100,"width":2560,"height":1440}}}),
            2,
            -2560,
        ),
        (
            EventName::Live,
            serde_json::json!({"inGame":true,"hud":{"gameClientRectPx":{"x":300,"y":0,"width":1920,"height":1080}}}),
            3,
            300,
        ),
    ] {
        state.apply(
            &AppEvent {
                name,
                payload: RawValue::from_string(payload.to_string()).expect("JSON"),
            },
            std::time::Duration::from_secs(time),
        );
        assert_eq!(
            state.scoreboard_client_rect().expect("client").x,
            expected_x
        );
    }
    let client = state.scoreboard_client_rect().expect("new size");
    assert!(item_diff_scoreboard::placement(
        &geometry(),
        (client.width, client.height),
        Some(Pos2::new(client.x as f32, client.y as f32)),
        Pos2::ZERO,
        1.0,
        Rect::EVERYTHING
    )
    .is_none());
}

#[test]
fn compact_numbers_round_before_selecting_the_range() {
    for (n, lang, expected) in [
        (350.0, "en", "350"),
        (999.6, "de", "1,0k"),
        (12400.0, "de", "12,4k"),
        (12400.0, "es", "12,4k"),
        (12400.0, "ko", "12.4k"),
        (105000.0, "en", "105k"),
    ] {
        assert_eq!(item_diff_scoreboard::number(n, lang), expected);
    }
}

fn drawn_text(
    geometry: Option<&Geometry>,
    visible: bool,
    view: &ItemDiffView,
) -> (bool, Vec<String>) {
    let ctx = egui::Context::default();
    let mut painted = false;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(2560.0, 1440.0))),
            ..Default::default()
        },
        |ui| {
            painted = item_diff_scoreboard::paint(
                ui,
                view,
                geometry,
                (2560, 1440),
                None,
                Pos2::ZERO,
                visible,
                "de",
                "none",
                companion_overlay::theme::Theme::overlay().gold,
            );
        },
    );
    let texts = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    output.textures_delta.clear();
    (painted, texts)
}

#[test]
fn renderer_exposes_unknown_equal_and_incomplete_totals() {
    let mut model = view();
    model.rows[0].left.as_mut().expect("ally").value.raw = None;
    model.raw_delta = Some(0.0);
    let (painted, texts) = drawn_text(Some(&geometry()), true, &model);
    assert!(painted);
    assert!(texts.iter().any(|text| text == "?"));
    assert!(texts.iter().any(|text| text == "="));
    assert!(texts.iter().any(|text| text.starts_with('≥')));
}

#[test]
fn missing_geometry_or_released_key_paints_no_item_values() {
    let model = view();
    for (g, visible) in [(None, true), (Some(geometry()), false)] {
        let (painted, texts) = drawn_text(g.as_ref(), visible, &model);
        assert!(!painted);
        assert!(texts.is_empty());
    }
}
