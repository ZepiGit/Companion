//! Item values anchored to the scoreboard, never an interactive or movable surface.
use companion_core::overlay::item_diff::view::{ItemDiffView, Side};
use companion_core::scoreboard::{RectPx, ScoreboardGeometry};
use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    #[serde(flatten)]
    pub board: ScoreboardGeometry,
    pub game_client_rect_px: RectPx,
    pub global_scale_milli: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub left: [Pos2; 5],
    pub right: [Pos2; 5],
    pub pair: [Pos2; 5],
    pub tab: Rect,
    pub unit: f32,
}

fn placement_of(
    geometry: &Geometry,
    client_size: (u32, u32),
    live_origin: Option<Pos2>,
    origin: Pos2,
    pixels_per_point: f32,
    window: Rect,
) -> Option<Placement> {
    let board = &geometry.board;
    if (board.client_width, board.client_height) != client_size
        || (
            geometry.game_client_rect_px.width,
            geometry.game_client_rect_px.height,
        ) != client_size
        || !pixels_per_point.is_finite()
        || pixels_per_point <= 0.0
    {
        return None;
    }
    let mean = board.rows.iter().map(|row| row.height as f32).sum::<f32>() / 5.0;
    if mean <= 0.0
        || board
            .rows
            .iter()
            .any(|row| (row.height as f32 - mean).abs() > mean * 0.06)
    {
        return None;
    }
    let scale = mean / 101.0;
    let client_origin = live_origin.unwrap_or_else(|| {
        Pos2::new(
            geometry.game_client_rect_px.x as f32,
            geometry.game_client_rect_px.y as f32,
        )
    });
    let point = |x: f32, y: f32| {
        Pos2::new(
            (client_origin.x + x - origin.x) / pixels_per_point,
            (client_origin.y + y - origin.y) / pixels_per_point,
        )
    };
    let seam = board.seam_x as f32;
    let top = board.panel.y as f32 + board.panel.height as f32 - scale;
    let tab = Rect::from_min_max(
        point(seam - 150.0 * scale, top),
        point(seam + 150.0 * scale, top + 34.0 * scale),
    );
    let panel = Rect::from_min_max(
        point(board.panel.x as f32, board.panel.y as f32),
        point((board.panel.x as f32) + board.panel.width as f32, top),
    );
    if !window.contains_rect(panel.union(tab)) {
        return None;
    }
    let row_y = |i: usize| board.rows[i].y as f32 + 22.0 * scale;
    Some(Placement {
        left: std::array::from_fn(|i| point(seam + half(Side::Left) * scale, row_y(i))),
        right: std::array::from_fn(|i| point(seam + half(Side::Right) * scale, row_y(i))),
        pair: std::array::from_fn(|i| point(seam - 10.0 * scale, row_y(i))),
        tab,
        unit: scale / pixels_per_point,
    })
}

fn number_of(value: f64, language: &str) -> String {
    let n = value.round();
    if n < 1000.0 {
        return format!("{n:.0}");
    }
    if n >= 100_000.0 {
        return format!("{:.0}k", (n / 1000.0).round());
    }
    let text = format!("{:.1}k", (n / 100.0).round() / 10.0);
    if matches!(language, "de" | "es" | "fr") {
        text.replace('.', ",")
    } else {
        text
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn placement(
    geometry: &Geometry,
    client_size: (u32, u32),
    live_origin: Option<Pos2>,
    origin: Pos2,
    pixels_per_point: f32,
    window: Rect,
) -> Option<Placement> {
    placement_of(
        geometry,
        client_size,
        live_origin,
        origin,
        pixels_per_point,
        window,
    )
}

#[cfg(any(test, feature = "test-support"))]
pub fn number(value: f64, language: &str) -> String {
    number_of(value, language)
}

// League's red-side half ordering still needs a live check; keep the mapping isolated.
fn half(side: Side) -> f32 {
    match side {
        Side::Left => -326.0,
        Side::Right => 393.0,
    }
}

/// The halo behind outlined text and its arrow, and the offset shadow of the
/// plain ones.
fn halo() -> Color32 {
    Color32::from_rgba_unmultiplied(1, 10, 19, 217)
}
const SHADOW: Color32 = Color32::from_black_alpha(179);
const ALLY: Color32 = Color32::from_rgb(0x51, 0xA2, 0xE6);
const ENEMY: Color32 = Color32::from_rgb(0xF0, 0x55, 0x4A);
const UNKNOWN: Color32 = Color32::from_rgb(0x8C, 0x88, 0x7C);
const EQUAL: Color32 = Color32::from_rgb(0xA0, 0x9B, 0x8C);

fn text(
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    value: &str,
    size: f32,
    color: Color32,
    outline: bool,
) {
    let family = crate::theme::league_sans(painter.ctx());
    let galley = painter.layout_no_wrap(value.to_owned(), FontId::new(size, family), color);
    paint_galley(painter, anchor, align, galley, size, color, outline);
}

/// Paints an already-laid-out `galley`: the caller that measured its width
/// for an arrow hands the same layout in instead of laying the label out a
/// second time.
fn paint_galley(
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    galley: std::sync::Arc<egui::Galley>,
    size: f32,
    color: Color32,
    outline: bool,
) {
    let ppp = painter.ctx().pixels_per_point();
    let rect = align.anchor_rect(Rect::from_min_size(anchor, galley.size()));
    let pos = Pos2::new(
        (rect.min.x * ppp).round() / ppp,
        (rect.min.y * ppp).round() / ppp,
    );
    if outline {
        let d = if size * ppp < 20.0 { 1.0 } else { 2.0 } / ppp;
        for (x, y) in [
            (-1., -1.),
            (0., -1.),
            (1., -1.),
            (-1., 0.),
            (1., 0.),
            (-1., 1.),
            (0., 1.),
            (1., 1.),
        ] {
            painter.galley_with_override_text_color(
                pos + Vec2::new(x * d, y * d),
                galley.clone(),
                halo(),
            );
        }
    } else {
        painter.galley_with_override_text_color(
            pos + Vec2::new(0.0, 1.0 / ppp),
            galley.clone(),
            SHADOW,
        );
    }
    painter.galley_with_override_text_color(pos, galley, color);
}

fn delta(value: Option<f64>, language: &str) -> (String, Option<Side>, Color32) {
    match value {
        None => ("?".into(), None, UNKNOWN),
        Some(0.0) => ("=".into(), None, EQUAL),
        Some(d) => (
            number_of(d.abs(), language),
            Some(if d > 0.0 { Side::Left } else { Side::Right }),
            if d > 0.0 { ALLY } else { ENEMY },
        ),
    }
}

fn difference(
    painter: &egui::Painter,
    anchor: Pos2,
    centered: bool,
    value: Option<f64>,
    language: &str,
    unit: f32,
    outline: bool,
) {
    let (label, arrow, color) = delta(value, language);
    let size = if centered { 17.0 } else { 15.0 } * unit;
    let galley = painter.layout_no_wrap(
        label.clone(),
        FontId::new(size, crate::theme::league_sans(painter.ctx())),
        color,
    );
    let width = if centered { 8.0 } else { 7.0 } * unit;
    let height = if centered { 10.0 } else { 9.0 } * unit;
    let gap = 4.0 * unit;
    let total = galley.size().x + if arrow.is_some() { width + gap } else { 0.0 };
    let left = anchor.x - if centered { total / 2.0 } else { total };
    let text_x = left
        + if arrow == Some(Side::Left) {
            width + gap
        } else {
            0.0
        };
    paint_galley(
        painter,
        Pos2::new(text_x, anchor.y),
        Align2::LEFT_CENTER,
        galley,
        size,
        color,
        outline,
    );
    if let Some(side) = arrow {
        let x = if side == Side::Left {
            left
        } else {
            left + total - width
        };
        let points = if side == Side::Left {
            vec![
                Pos2::new(x, anchor.y),
                Pos2::new(x + width, anchor.y - height / 2.0),
                Pos2::new(x + width, anchor.y + height / 2.0),
            ]
        } else {
            vec![
                Pos2::new(x + width, anchor.y),
                Pos2::new(x, anchor.y + height / 2.0),
                Pos2::new(x, anchor.y - height / 2.0),
            ]
        };
        if outline {
            painter.add(Shape::convex_polygon(
                points.clone(),
                Color32::TRANSPARENT,
                Stroke::new(2.0 / painter.ctx().pixels_per_point(), halo()),
            ));
        } else {
            painter.add(Shape::convex_polygon(
                points
                    .iter()
                    .map(|p| *p + Vec2::new(0.0, 1.0 / painter.ctx().pixels_per_point()))
                    .collect(),
                SHADOW,
                Stroke::NONE,
            ));
        }
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

/// `gold` is the theme's `--gold`, the colour of a known value.
#[allow(clippy::too_many_arguments)] // One frame's inputs: data, geometry, the two origins and the per-frame prefs
pub fn paint(
    ui: &egui::Ui,
    view: &ItemDiffView,
    geometry: Option<&Geometry>,
    client_size: (u32, u32),
    live_origin: Option<Pos2>,
    origin: Pos2,
    visible: bool,
    language: &str,
    background: &str,
    gold: Color32,
) -> bool {
    if !visible {
        return false;
    }
    let Some(geometry) = geometry else {
        return false;
    };
    let Some(place) = placement_of(
        geometry,
        client_size,
        live_origin,
        origin,
        ui.ctx().pixels_per_point(),
        ui.max_rect(),
    ) else {
        return false;
    };
    let painter = ui.painter();
    // Preserve Live Client order within each team, including manually unsorted roles.
    for (i, row) in view.rows.iter().take(5).enumerate() {
        for (player, anchor) in [(&row.left, place.left[i]), (&row.right, place.right[i])] {
            if let Some(player) = player {
                let label = player
                    .value
                    .raw
                    .map_or_else(|| "?".into(), |v| number_of(v, language));
                text(
                    painter,
                    anchor,
                    Align2::LEFT_CENTER,
                    &label,
                    15.0 * place.unit,
                    if player.value.raw.is_some() {
                        gold
                    } else {
                        UNKNOWN
                    },
                    false,
                );
            }
        }
        if let (Some(left), Some(right)) = (&row.left, &row.right) {
            difference(
                painter,
                place.pair[i],
                false,
                left.value.raw.zip(right.value.raw).map(|(l, r)| l - r),
                language,
                place.unit,
                false,
            );
        }
    }
    let tab = place.tab;
    let c = 6.0 * place.unit;
    let points = vec![
        tab.left_top(),
        tab.right_top(),
        Pos2::new(tab.right(), tab.bottom() - c),
        Pos2::new(tab.right() - c, tab.bottom()),
        Pos2::new(tab.left() + c, tab.bottom()),
        Pos2::new(tab.left(), tab.bottom() - c),
    ];
    let full = background == "full";
    if full || background == "subtle" {
        painter.add(Shape::convex_polygon(
            points.clone(),
            if full {
                Color32::from_rgba_unmultiplied(11, 20, 26, 242)
            } else {
                Color32::from_rgba_unmultiplied(1, 10, 19, 140)
            },
            Stroke::NONE,
        ));
    }
    if full {
        let stroke = |width: f32, color| {
            Stroke::new(
                (width * place.unit).max(1.0 / ui.ctx().pixels_per_point()),
                color,
            )
        };
        painter.add(Shape::line(
            points[1..].iter().copied().chain([points[0]]).collect(),
            stroke(2.0, Color32::from_rgb(70, 55, 20)),
        ));
        let inset = 3.0 * place.unit;
        let inner = tab.shrink(inset);
        painter.add(Shape::line(
            vec![
                inner.right_top(),
                Pos2::new(inner.right(), inner.bottom() - c),
                Pos2::new(inner.right() - c, inner.bottom()),
                Pos2::new(inner.left() + c, inner.bottom()),
                Pos2::new(inner.left(), inner.bottom() - c),
                inner.left_top(),
            ],
            stroke(1.0, Color32::from_rgb(6, 64, 77)),
        ));
    }
    let center = tab.center();
    difference(
        painter,
        center,
        true,
        view.raw_delta,
        language,
        place.unit,
        !full,
    );
    for (team, x, align, color) in [
        (
            &view.left,
            center.x - 48.0 * place.unit,
            Align2::RIGHT_CENTER,
            ALLY,
        ),
        (
            &view.right,
            center.x + 48.0 * place.unit,
            Align2::LEFT_CENTER,
            ENEMY,
        ),
    ] {
        let label = format!(
            "{}{}",
            if team.complete { "" } else { "≥" },
            number_of(team.known_value, language)
        );
        text(
            painter,
            Pos2::new(x, center.y),
            align,
            &label,
            17.0 * place.unit,
            color,
            !full,
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_points_toward_the_richer_half() {
        assert_eq!(
            delta(Some(1100.0), "de"),
            ("1,1k".into(), Some(Side::Left), ALLY)
        );
        assert_eq!(
            delta(Some(-1100.0), "en"),
            ("1.1k".into(), Some(Side::Right), ENEMY)
        );
        assert_eq!(delta(Some(0.0), "en"), ("=".into(), None, EQUAL));
        assert_eq!(delta(None, "en"), ("?".into(), None, UNKNOWN));
    }
}
