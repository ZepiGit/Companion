//! The calibration tool of the minimap, ported from `createView` of
//! `ui/minimap-timers.js`: a draft frame per HUD layout that the user moves,
//! resizes or types in, points picked inside it, saved as
//! `minimapCalibration_v1`; and the manual start of a jungle camp with a
//! duration the user enters (`minimapDuration_v1`).
//!
//! The tool exists in move mode only. An unsaved draft is a tool and never a
//! minimap position: markers and layers read the saved value alone. The
//! state machine follows the order of the JS: the draft is replaced when the
//! layout key changes at a `live` event, everything else happens at the
//! user's action. A control the page disables (no layout key, no manual
//! target) does nothing.

use super::minimap_layer::{
    client_rect, js_number, layout_key, legacy_reference, target_label, targets, Calibrations,
    MinimapController, Origin,
};
use crate::i18n::Lang;
use crate::minimap::Point;
use serde_json::{json, Map, Value};

/// The storage key of the last manual duration.
pub const DURATION_KEY: &str = crate::prefs::keys::MINIMAP_DURATION_V1;

/// The four inputs of the frame, in their order on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    X,
    Y,
    Width,
    Height,
}

impl Field {
    pub const ALL: [Field; 4] = [Self::X, Self::Y, Self::Width, Self::Height];

    /// `minimap.x` … `minimap.height`.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::X => "minimap.x",
            Self::Y => "minimap.y",
            Self::Width => "minimap.width",
            Self::Height => "minimap.height",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// A frame in client-local physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DraftRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl DraftRect {
    fn get(&self, field: Field) -> f64 {
        match field {
            Field::X => self.x,
            Field::Y => self.y,
            Field::Width => self.width,
            Field::Height => self.height,
        }
    }

    fn set(&mut self, field: Field, value: f64) {
        match field {
            Field::X => self.x = value,
            Field::Y => self.y = value,
            Field::Width => self.width = value,
            Field::Height => self.height = value,
        }
    }
}

/// The unsaved frame and its points, in the order the JS keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub rect: DraftRect,
    pub anchors: Vec<(String, Point)>,
}

impl Draft {
    fn anchor(&self, id: &str) -> Option<Point> {
        self.anchors
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, point)| *point)
    }

    fn set_anchor(&mut self, id: &str, point: Point) {
        match self.anchors.iter_mut().find(|(key, _)| key == id) {
            Some(entry) => entry.1 = point,
            None => self.anchors.push((id.to_owned(), point)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FrameDrag {
    x: f64,
    y: f64,
    rect: DraftRect,
    resize: bool,
}

/// The tool's state between renders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalibrationTool {
    draft: Option<Draft>,
    draft_key: Option<String>,
    locating: bool,
    /// The i18n key of the status line; empty until the first layout key.
    status: Option<&'static str>,
    /// The select's options since the last layout change, with the label
    /// they were created with.
    options: Vec<(String, String)>,
    selected: Option<String>,
    /// The raw text of the four inputs.
    fields: [String; 4],
    /// The raw text of the duration input.
    duration: String,
    drag: Option<FrameDrag>,
}

/// One option of the target select.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolOption {
    pub value: String,
    pub label: String,
}

/// The frame box in CSS pixels of the overlay window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameView {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// A target button, centred on its point in the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetButton {
    pub id: String,
    pub label: String,
    pub left: f64,
    pub top: f64,
}

/// What the tool shows (the tool itself is open while move mode is on).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolView {
    /// The status line's i18n key, `None` before the first layout key.
    pub status: Option<&'static str>,
    pub options: Vec<ToolOption>,
    /// The select's value; `None` is the empty selection.
    pub selected: Option<String>,
    /// The values of the four inputs (`input.value`).
    pub fields: [String; 4],
    /// Inputs, save and set-location work only with a layout key.
    pub inputs_enabled: bool,
    /// Start and duration exist only for a target that starts by hand.
    pub manual: bool,
    pub duration: String,
    /// The frame box, while the draft is a valid frame.
    pub frame: Option<FrameView>,
    pub targets: Vec<TargetButton>,
}

/// The value of an `<input type=number>`: the text when it is a valid
/// floating-point number, else empty (the HTML value sanitization).
pub fn number_input_value(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > start
    };
    if bytes.first() == Some(&b'-') {
        i += 1;
    }
    let whole = digits(&mut i);
    let mut fraction = false;
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        fraction = digits(&mut i);
        if !fraction {
            return "";
        }
    }
    if !whole && !fraction {
        return "";
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        if !digits(&mut i) {
            return "";
        }
    }
    if i == bytes.len() {
        text
    } else {
        ""
    }
}

/// `Number(input.value)`: an empty value is 0.
fn number_of(value: &str) -> f64 {
    if value.is_empty() {
        0.0
    } else {
        value.parse().unwrap_or(f64::NAN)
    }
}

/// `String(Math.round(value))`.
fn rounded_text(value: f64) -> String {
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        format!("{rounded}")
    }
}

/// `Math.min`/`Math.max` with the JS NaN rule.
fn js_min(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::INFINITY, |a, b| {
        if a.is_nan() || b.is_nan() {
            f64::NAN
        } else {
            a.min(b)
        }
    })
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

fn finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

fn unit(point: &Point) -> bool {
    finite(&[point.x, point.y]) && (0.0..=1.0).contains(&point.x) && (0.0..=1.0).contains(&point.y)
}

/// `validReference(draft, live)` for the draft's frame: inside the client,
/// 64 to 1200 pixels on each side.
fn valid_frame(rect: &DraftRect, live: Option<&Value>) -> Option<DraftRect> {
    let client = client_rect(live)?;
    let r = rect;
    (finite(&[r.x, r.y, r.width, r.height, client.width, client.height])
        && r.x >= 0.0
        && r.y >= 0.0
        && r.width >= 64.0
        && r.height >= 64.0
        && r.width <= 1200.0
        && r.height <= 1200.0
        && r.x + r.width <= client.width
        && r.y + r.height <= client.height)
        .then_some(*r)
}

impl CalibrationTool {
    pub fn new() -> Self {
        Self::default()
    }

    /// The duration input as the view fills it once, from the stored value.
    pub fn set_stored_duration(&mut self, stored: Option<&str>) {
        self.duration = number_input_value(stored.unwrap_or_default()).to_owned();
    }

    fn layout_open(&self) -> bool {
        self.draft_key.is_some()
    }

    /// `render()` of a `live` event: a new layout key replaces the draft with
    /// the saved or measured frame, or a default frame at the bottom right,
    /// rebuilds the target list and resets the status.
    pub fn observe_live(&mut self, live: Option<&Value>, calibrations: &Calibrations, lang: Lang) {
        let key = layout_key(live);
        if key == self.draft_key {
            return;
        }
        self.draft_key = key.clone();
        self.locating = false;
        let reference = legacy_reference(live, calibrations);
        let client = client_rect(live);
        self.draft = match (&reference, client, &key) {
            (Some(reference), _, _) => Some(Draft {
                rect: DraftRect {
                    x: reference.rect.x,
                    y: reference.rect.y,
                    width: reference.rect.width,
                    height: reference.rect.height,
                },
                anchors: reference.anchors.clone(),
            }),
            // This frame only moves; unconfirmed, it is never a position.
            (None, Some(client), Some(_)) => Some(Draft {
                rect: DraftRect {
                    x: js_max(0.0, client.width - 400.0),
                    y: js_max(0.0, client.height - 400.0),
                    width: 380.0,
                    height: 380.0,
                },
                anchors: Vec::new(),
            }),
            _ => None,
        };
        let options = targets(live);
        self.options = options
            .iter()
            .map(|target| (target.id.clone(), target_label(target, lang)))
            .collect();
        // The first manual target, or the first option as a select picks it.
        self.selected = options
            .iter()
            .find(|target| target.manual == Some(true))
            .or_else(|| options.first())
            .map(|target| target.id.clone());
        self.update_fields();
        self.status = Some(if reference.is_some() {
            "minimap.ready"
        } else if key.is_some() {
            "minimap.needCalibration"
        } else {
            "minimap.needGame"
        });
    }

    fn update_fields(&mut self) {
        for field in Field::ALL {
            self.fields[field.index()] = self
                .draft
                .as_ref()
                .map(|draft| rounded_text(draft.rect.get(field)))
                .unwrap_or_default();
        }
    }

    /// The draft, for the shell's tests and painting.
    pub fn draft(&self) -> Option<&Draft> {
        self.draft.as_ref()
    }

    /// The raw text of an input, for the shell's text edits.
    pub fn field_text(&self, field: Field) -> &str {
        &self.fields[field.index()]
    }

    pub fn duration_text(&self) -> &str {
        &self.duration
    }

    pub fn locating(&self) -> bool {
        self.locating
    }

    /// Typing into a frame input moves the draft at once.
    pub fn input_field(&mut self, field: Field, text: &str) {
        if !self.layout_open() {
            return;
        }
        self.fields[field.index()] = text.to_owned();
        if let Some(draft) = &mut self.draft {
            draft.rect.set(field, number_of(number_input_value(text)));
        }
    }

    /// Typing into the duration input; it is read at the start.
    pub fn input_duration(&mut self, text: &str, live: Option<&Value>) {
        if self.manual_selected(live) {
            self.duration = text.to_owned();
        }
    }

    /// The select changes: picking a location ends.
    pub fn select(&mut self, id: &str) {
        self.selected = self
            .options
            .iter()
            .any(|(value, _)| value == id)
            .then(|| id.to_owned());
        self.locating = false;
    }

    fn manual_selected(&self, live: Option<&Value>) -> bool {
        let Some(selected) = &self.selected else {
            return false;
        };
        targets(live)
            .iter()
            .any(|target| &target.id == selected && target.manual == Some(true))
    }

    /// `saveDraft()`: the valid draft under the current layout key, as the
    /// new stored text; `None` with the status "invalid" otherwise.
    pub fn save(&mut self, live: Option<&Value>, calibrations: &Calibrations) -> Option<String> {
        let value = self.valid_value(live);
        let (Some(key), Some(value)) = (self.draft_key.clone(), value) else {
            self.status = Some("minimap.invalid");
            return None;
        };
        self.status = Some("minimap.saved");
        Some(calibrations.saved_with(&key, value))
    }

    /// The "Save frame" button, disabled without a layout key.
    pub fn save_button(
        &mut self,
        live: Option<&Value>,
        calibrations: &Calibrations,
    ) -> Option<String> {
        if !self.layout_open() {
            return None;
        }
        self.save(live, calibrations)
    }

    /// The draft as `validReference` returns it: the rect and its valid
    /// points, in their order.
    fn valid_value(&self, live: Option<&Value>) -> Option<Value> {
        let draft = self.draft.as_ref()?;
        let rect = valid_frame(&draft.rect, live)?;
        let anchors: Map<String, Value> = draft
            .anchors
            .iter()
            .filter(|(_, point)| unit(point))
            .map(|(id, point)| {
                (
                    id.clone(),
                    json!({ "x": js_number(point.x), "y": js_number(point.y) }),
                )
            })
            .collect();
        Some(json!({
            "rect": {
                "x": js_number(rect.x),
                "y": js_number(rect.y),
                "width": js_number(rect.width),
                "height": js_number(rect.height),
            },
            "anchors": anchors,
        }))
    }

    /// "Set location": the next press inside the frame places the selected
    /// target.
    pub fn anchor_mode(&mut self) {
        if !self.layout_open() {
            return;
        }
        self.locating = true;
        self.status = Some("minimap.pickAnchor");
    }

    /// `startTarget(id)`: the camp starts with the entered duration; the
    /// duration to store, or `None` with the status "startMissing".
    pub fn start(
        &mut self,
        id: &str,
        controller: &mut MinimapController,
        calibrations: &Calibrations,
        fresh: bool,
    ) -> Option<String> {
        let value = number_input_value(&self.duration);
        let seconds = number_of(value);
        if value.is_empty() || !controller.start(id, seconds, calibrations, fresh) {
            self.status = Some("minimap.startMissing");
            return None;
        }
        self.status = Some("minimap.manual");
        Some(rounded_text(seconds))
    }

    /// The start button, for the selected target; disabled unless it starts
    /// by hand.
    pub fn start_selected(
        &mut self,
        live: Option<&Value>,
        controller: &mut MinimapController,
        calibrations: &Calibrations,
        fresh: bool,
    ) -> Option<String> {
        if !self.manual_selected(live) {
            return None;
        }
        let id = self.selected.clone().unwrap_or_default();
        self.start(&id, controller, calibrations, fresh)
    }

    /// A target button: it becomes the selection, and a camp starts.
    /// Returns the duration to store when one started.
    pub fn click_target(
        &mut self,
        id: &str,
        live: Option<&Value>,
        controller: &mut MinimapController,
        calibrations: &Calibrations,
        fresh: bool,
    ) -> Option<String> {
        let target = targets(live).into_iter().find(|target| target.id == id)?;
        self.selected = self
            .options
            .iter()
            .any(|(value, _)| value == id)
            .then(|| id.to_owned());
        if target.manual == Some(true) {
            self.start(id, controller, calibrations, fresh)
        } else {
            None
        }
    }

    /// A press on the frame (CSS pixels of the window). While a location is
    /// picked it places the selected target and saves (the stored text is
    /// returned); otherwise it starts moving the frame, or resizing it from
    /// the handle.
    pub fn pointer_down(
        &mut self,
        x: f64,
        y: f64,
        resize: bool,
        live: Option<&Value>,
        origin: Option<Origin>,
        calibrations: &Calibrations,
    ) -> Option<String> {
        let frame = self.frame_view(live, origin)?;
        let draft = self.draft.as_mut()?;
        if self.locating {
            let location = Point {
                x: (x - frame.left) / frame.width,
                y: (y - frame.top) / frame.height,
            };
            let selected = self.selected.clone().unwrap_or_default();
            let target = targets(live)
                .into_iter()
                .find(|target| target.id == selected);
            if target.is_some() && unit(&location) {
                draft.set_anchor(&selected, location);
                self.locating = false;
                return self.save(live, calibrations);
            }
            return None;
        }
        self.drag = Some(FrameDrag {
            x,
            y,
            rect: draft.rect,
            resize,
        });
        None
    }

    /// The pointer moves while the frame is held: the frame follows in
    /// physical pixels (`scale` of the window), kept inside the client and
    /// 64 to 1200 pixels large.
    pub fn pointer_move(&mut self, x: f64, y: f64, live: Option<&Value>, origin: Option<Origin>) {
        let Some(drag) = self.drag else {
            return;
        };
        let scale = origin
            .map(|origin| origin.scale)
            .filter(|scale| *scale != 0.0 && !scale.is_nan())
            .unwrap_or(1.0);
        let (dx, dy) = ((x - drag.x) * scale, (y - drag.y) * scale);
        let Some(client) = client_rect(live) else {
            return;
        };
        let Some(draft) = &mut self.draft else {
            return;
        };
        let rect = &mut draft.rect;
        if drag.resize {
            rect.width = js_max(
                64.0,
                js_min(&[1200.0, client.width - rect.x, drag.rect.width + dx]),
            );
            rect.height = js_max(
                64.0,
                js_min(&[1200.0, client.height - rect.y, drag.rect.height + dy]),
            );
        } else {
            rect.x = js_max(0.0, js_min(&[client.width - rect.width, drag.rect.x + dx]));
            rect.y = js_max(
                0.0,
                js_min(&[client.height - rect.height, drag.rect.y + dy]),
            );
        }
        self.update_fields();
    }

    /// The press ends; the frame stays where it is, unsaved.
    pub fn pointer_up(&mut self) {
        self.drag = None;
    }

    /// Whether the frame is held right now.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// `paintFrame`'s box: the valid draft on the game client, in CSS pixels.
    fn frame_view(&self, live: Option<&Value>, origin: Option<Origin>) -> Option<FrameView> {
        let draft = self.draft.as_ref()?;
        let rect = valid_frame(&draft.rect, live)?;
        let client = client_rect(live)?;
        let origin = origin?;
        let (left, top) = origin.to_css(client.x + rect.x, client.y + rect.y)?;
        Some(FrameView {
            left,
            top,
            width: rect.width / origin.scale,
            height: rect.height / origin.scale,
        })
    }

    /// What the open tool shows for this live payload and window.
    pub fn view(&self, live: Option<&Value>, origin: Option<Origin>, lang: Lang) -> ToolView {
        let current = targets(live);
        let options = self
            .options
            .iter()
            .map(|(value, created)| ToolOption {
                value: value.clone(),
                label: current
                    .iter()
                    .find(|target| &target.id == value)
                    .map(|target| target_label(target, lang))
                    .unwrap_or_else(|| created.clone()),
            })
            .collect();
        let frame = self.frame_view(live, origin);
        let buttons = match (frame, &self.draft, origin) {
            (Some(frame), Some(draft), Some(origin)) => {
                let rect = valid_frame(&draft.rect, live).expect("a frame has a valid draft");
                current
                    .iter()
                    .filter_map(|target| {
                        let point = draft.anchor(&target.id).or(target.point)?;
                        unit(&point).then(|| TargetButton {
                            id: target.id.clone(),
                            label: target_label(target, lang),
                            left: frame.left + point.x * rect.width / origin.scale,
                            top: frame.top + point.y * rect.height / origin.scale,
                        })
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        ToolView {
            status: self.status,
            options,
            selected: self.selected.clone(),
            fields: self
                .fields
                .clone()
                .map(|text| number_input_value(&text).to_owned()),
            inputs_enabled: self.layout_open(),
            manual: self.manual_selected(live),
            duration: number_input_value(&self.duration).to_owned(),
            frame,
            targets: buttons,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_input_keeps_only_valid_floating_point_text() {
        // The jsdom sanitization the golden recorded, case by case.
        for (text, value) in [
            ("12", "12"),
            ("abc", ""),
            ("1e3", "1e3"),
            (".5", ".5"),
            ("5.", ""),
            ("-3", "-3"),
            ("+3", ""),
            (" 4", ""),
            ("0x10", ""),
            ("090", "090"),
            ("1.5e-2", "1.5e-2"),
            ("", ""),
            ("-", ""),
            ("1e", ""),
            ("1e+2", "1e+2"),
        ] {
            assert_eq!(number_input_value(text), value, "{text:?}");
        }
        assert_eq!(number_of(""), 0.0);
        assert_eq!(number_of("090"), 90.0);
    }

    #[test]
    fn a_rounded_field_reads_like_string_of_math_round() {
        assert_eq!(rounded_text(1539.5), "1540");
        assert_eq!(rounded_text(-0.4), "0");
        assert_eq!(rounded_text(-0.5), "0");
        assert_eq!(rounded_text(-1.5), "-1");
        assert_eq!(rounded_text(1013.333), "1013");
    }
}
