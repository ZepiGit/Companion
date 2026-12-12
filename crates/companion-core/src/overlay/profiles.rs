//! Adaptive overlay profiles (`overlayProfiles_v1`): one typed document that
//! may hide visual modules and move movable panels per game mode and Rift
//! role, on top of the untouched global settings.
//!
//! The document is the resolution input only. It never stores a global
//! switch, hold, opacity, item mode or legacy position: those stay the
//! global base, and a profile can only *suppress* a module the base already
//! allows (see [`EffectiveLayout::permits`]) or place a movable panel the
//! base already shows. The three backend-owned surfaces (jungle tracker,
//! relic tracker, loadscreen) are excluded as storage keys; the jungler and
//! aram-heal cards may only lose their *output* here, never their capture
//! or consent.
//!
//! Resolution is fieldwise, global layout first, then mode, then Rift role:
//! a missing field inherits, an explicit empty list resets. Without
//! `automatic`, outside a game, or at an unknown mode only the default
//! layout applies. The mode identity always comes from the normalized live
//! context ([`crate::context`]), never from the UI's `mode_v1` default.
//!
//! Unknown JSON fields at document and layout level are preserved verbatim
//! so a targeted edit by this build never strips a newer build's data,
//! while an unknown schema version or a defective document is refused
//! (parsed as [`ProfileError`]) and must not be overwritten.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value};

use crate::context::{canonical_role, normalize_context, GameContext};
use crate::overlay::js_integer;
use crate::prefs::keys;

/// The single storage key of the profile document. The integration adds the
/// same spelling to [`keys`] (key count 58); it is spelled out here because
/// this module must not edit the key catalog.
pub const PROFILES_KEY: &str = "overlayProfiles_v1";

/// The schema version this build writes. A missing `version` field reads as
/// version 1 (documents written without one stay readable); any other
/// integer is refused, never silently rewritten.
pub const SCHEMA_VERSION: u64 = 1;

/// The eight storage-backed switches, in registry card order. They remain
/// the global base permission for every storage-backed module below: a
/// profile hides output, it never writes these keys.
pub const GLOBAL_SWITCH_KEYS: [&str; 8] = [
    keys::ITEM_PROGRESS_V1,
    keys::SKILLS_V1,
    keys::ITEMDIFF_V1,
    keys::TIMERS_V1,
    keys::INHIBITORS_V1,
    keys::MAYHEM_TIER_V1,
    keys::WARDS_V1,
    keys::JUNGLE_ROUTE_V1,
];

/// Global keys a profile document must never carry: the eight switches plus
/// the hold table, the opacity slider, the item-mode switch and the legacy
/// panel positions. A document naming any of them is defective for editing.
pub const EXCLUDED_GLOBAL_KEYS: [&str; 12] = [
    keys::ITEM_PROGRESS_V1,
    keys::SKILLS_V1,
    keys::ITEMDIFF_V1,
    keys::TIMERS_V1,
    keys::INHIBITORS_V1,
    keys::MAYHEM_TIER_V1,
    keys::WARDS_V1,
    keys::JUNGLE_ROUTE_V1,
    keys::OVERLAY_HOLD_V1,
    keys::OVERLAY_OPACITY_V1,
    keys::OVERLAY_ITEM_MODE_V1,
    keys::OVERLAY_PANEL_POS_V1,
];

/// Backend-owned storage keys excluded from profiles for the same reason:
/// their consent and capture flows own them, a profile must not drive
/// `SetJungleTrackerConfig`, `SetRelicTrackerEnabled` or the loadscreen.
pub const BACKEND_OWNED_KEYS: [&str; 3] = [
    keys::JUNGLE_TRACKER_V1,
    keys::RELIC_TRACKER_V1,
    keys::LOADING_CALIBRATION_V1,
];

/// The visual module id of the loadscreen surface. It has no reliable live
/// role, stays a separate global pre-game surface, and is refused in
/// `hidden` (not merely ignored) so a profile can never claim to hide it.
pub const LOADSCREEN_MODULE: &str = "loadscreen";

/// Whether a document or layout field name is one a profile must never
/// carry (global base or backend-owned). Checked on every unknown field so
/// a smuggled switch cannot ride through the forward-compat preservation.
pub fn is_excluded_key(key: &str) -> bool {
    EXCLUDED_GLOBAL_KEYS.contains(&key) || BACKEND_OWNED_KEYS.contains(&key)
}

/// One visual module of the overlay: the card id a profile may hide and its
/// global base key. Native gates resolve their module through that same key,
/// so this registry remains the single source of truth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisualModule {
    /// The card id stored in `hidden` (registry `CARDS` id).
    pub id: &'static str,
    /// Dictionary key of the module label (registry card title).
    pub title_key: &'static str,
    /// The global base key that permits the underlying source. For the two
    /// backend-owned cards this is their tracker key; hiding the output
    /// never writes it.
    pub global_key: &'static str,
    /// The storage switch's default (`read_switch` rule), `None` for the
    /// backend-owned cards whose enablement the tracker snapshot owns.
    pub default_on: Option<bool>,
    /// True for `jungler` and `aram-heal`: `hidden` may suppress their
    /// output only; capturing and consent stay with the tracker commands.
    pub backend_owned: bool,
    /// The movable panel id in `placements`/`order`, `Some` for exactly the
    /// six movable panels. `items` places as `panel`; `itemdiff` is bound
    /// to the scoreboard geometry and is never movable.
    pub movable_panel: Option<&'static str>,
}

/// The hideable visual modules, in registry card order without the
/// loadscreen. Exactly the ten ids a `hidden` list may name.
pub const VISUAL_MODULES: [VisualModule; 10] = [
    VisualModule {
        id: "items",
        title_key: "overlay.panel.items",
        global_key: keys::ITEM_PROGRESS_V1,
        default_on: Some(true),
        backend_owned: false,
        movable_panel: Some("panel"),
    },
    VisualModule {
        id: "skills",
        title_key: "overlay.panel.skills",
        global_key: keys::SKILLS_V1,
        default_on: Some(true),
        backend_owned: false,
        movable_panel: Some("skills"),
    },
    VisualModule {
        id: "itemdiff",
        title_key: "overlay.panel.itemdiff",
        global_key: keys::ITEMDIFF_V1,
        default_on: Some(true),
        backend_owned: false,
        movable_panel: None,
    },
    VisualModule {
        id: "timers",
        title_key: "overlay.panel.timers",
        global_key: keys::TIMERS_V1,
        default_on: Some(true),
        backend_owned: false,
        movable_panel: Some("timers"),
    },
    VisualModule {
        id: "inhibitors",
        title_key: "overlay.panel.inhibitors",
        global_key: keys::INHIBITORS_V1,
        default_on: Some(true),
        backend_owned: false,
        movable_panel: None,
    },
    VisualModule {
        id: "augments",
        title_key: "overlay.panel.mayhem",
        global_key: keys::MAYHEM_TIER_V1,
        default_on: Some(false),
        backend_owned: false,
        movable_panel: None,
    },
    VisualModule {
        id: "jungler",
        title_key: "jungle.settings.title",
        global_key: keys::JUNGLE_TRACKER_V1,
        default_on: None,
        backend_owned: true,
        movable_panel: Some("jungler"),
    },
    VisualModule {
        id: "wards",
        title_key: "overlay.panel.wards",
        global_key: keys::WARDS_V1,
        default_on: Some(false),
        backend_owned: false,
        movable_panel: Some("wards"),
    },
    VisualModule {
        id: "aram-heal",
        title_key: "overlay.panel.aramHeal",
        global_key: keys::RELIC_TRACKER_V1,
        default_on: None,
        backend_owned: true,
        movable_panel: None,
    },
    VisualModule {
        id: "jungle-route",
        title_key: "jungleRoute.title",
        global_key: keys::JUNGLE_ROUTE_V1,
        default_on: Some(false),
        backend_owned: false,
        movable_panel: Some("jungle-route"),
    },
];

/// The module definition of a visual id, `None` for anything outside the
/// allowlist (including `loadscreen`).
pub fn visual_module(id: &str) -> Option<&'static VisualModule> {
    VISUAL_MODULES.iter().find(|module| module.id == id)
}

/// Finds the profile module that owns a global overlay switch key.
/// Native gates use their existing switch key, keeping this registry the only
/// module-to-permission mapping.
pub fn visual_module_for_global_key(key: &str) -> Option<&'static str> {
    VISUAL_MODULES
        .iter()
        .find(|module| module.global_key == key)
        .map(|module| module.id)
}

/// Whether a panel id may appear in `placements`/`order` (the one
/// predicate in `overlay::panels`, re-exported).
pub use crate::overlay::panels::is_movable_panel;
/// The six movable panel ids, in the registry's default stacking order
/// (back to front) — the one list in `overlay::panels`, re-exported here
/// so profile readers keep their spelling. `items` is placed as `panel`;
/// the fixed layers (`itemdiff`, inhibitors, augments, relics) are never
/// movable.
pub use crate::overlay::panels::MOVABLE_PANEL_IDS;

/// A movable panel's place in the normalised viewport space: `u`/`v` are
/// the fractions of the free run along each axis, `scale` the panel zoom,
/// plus any unknown fields preserved verbatim. This is the one placement
/// type in `overlay::panels` (with its scale bounds and strict
/// [`Placement::validate`]), aliased under the profile document's name.
pub use crate::overlay::panels::PanelPlacement as Placement;

/// The scale bounds of the shared editor/renderer clamp, in 0.05 steps —
/// `overlay::panels`' constants under their profile-document names.
pub use crate::overlay::panels::MAX_PANEL_SCALE as SCALE_MAX;
/// See [`SCALE_MAX`].
pub use crate::overlay::panels::MIN_PANEL_SCALE as SCALE_MIN;
/// See [`SCALE_MAX`].
pub use crate::overlay::panels::PANEL_SCALE_STEP as SCALE_STEP;

/// A game mode identity a profile target may name. Only the four admitted
/// identities exist; `UNKNOWN` and every foreign raw mode have no variant,
/// so an unknown context can never resolve to a mode layer by construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProfileMode {
    Rift,
    Aram,
    Mayhem,
    Arena,
}

impl ProfileMode {
    /// The admitted mode identities, in canonical order.
    pub const ALL: [ProfileMode; 4] = [
        ProfileMode::Rift,
        ProfileMode::Aram,
        ProfileMode::Mayhem,
        ProfileMode::Arena,
    ];

    /// The `byContext` key (and the normalized context's `mode` value).
    pub fn as_str(self) -> &'static str {
        match self {
            ProfileMode::Rift => "RIFT",
            ProfileMode::Aram => "ARAM",
            ProfileMode::Mayhem => "MAYHEM",
            ProfileMode::Arena => "ARENA",
        }
    }

    /// The admitted mode named by a normalized context mode, `None` for
    /// `UNKNOWN` or any unrecognized value.
    pub fn parse(value: &str) -> Option<ProfileMode> {
        ProfileMode::ALL
            .into_iter()
            .find(|mode| mode.as_str() == value)
    }
}

/// One profile target: the global default layout, one mode, or one Rift
/// role. The role form exists only for Rift; a role without a known Rift
/// context is not a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProfileTarget {
    /// The global `defaultLayout`, applied whenever automatic selection
    /// does not reach a deeper layer.
    Default,
    /// A whole-mode layer (`byContext["ARAM"]` and kin).
    Mode(ProfileMode),
    /// A Rift role layer (`byContext["RIFT:JUNGLE"]`), canonical role.
    RiftRole(&'static str),
}

impl ProfileTarget {
    /// All targets in precedence order: default, the four modes, then the
    /// five Rift roles. The editor's target list derives from this.
    pub const ALL: [ProfileTarget; 10] = [
        ProfileTarget::Default,
        ProfileTarget::Mode(ProfileMode::Rift),
        ProfileTarget::Mode(ProfileMode::Aram),
        ProfileTarget::Mode(ProfileMode::Mayhem),
        ProfileTarget::Mode(ProfileMode::Arena),
        ProfileTarget::RiftRole("TOP"),
        ProfileTarget::RiftRole("JUNGLE"),
        ProfileTarget::RiftRole("MID"),
        ProfileTarget::RiftRole("ADC"),
        ProfileTarget::RiftRole("SUPPORT"),
    ];

    /// The `byContext` key, `None` for the default layout which lives in
    /// `defaultLayout`, not in the map.
    pub fn key(self) -> Option<&'static str> {
        match self {
            ProfileTarget::Default => None,
            ProfileTarget::Mode(mode) => Some(mode.as_str()),
            ProfileTarget::RiftRole(role) => Some(match role {
                "TOP" => "RIFT:TOP",
                "JUNGLE" => "RIFT:JUNGLE",
                "MID" => "RIFT:MID",
                "ADC" => "RIFT:ADC",
                "SUPPORT" => "RIFT:SUPPORT",
                _ => "RIFT:",
            }),
        }
    }

    /// The target named by a `byContext` key: an admitted mode, or
    /// `RIFT:<canonical role>` with the role canonicalized by
    /// [`canonical_role`]. Everything else — `UNKNOWN`, a role on a
    /// non-Rift mode, a lowercase key — is not a target.
    pub fn parse_key(key: &str) -> Option<ProfileTarget> {
        if let Some(mode) = ProfileMode::parse(key) {
            return Some(ProfileTarget::Mode(mode));
        }
        let role = key.strip_prefix("RIFT:")?;
        // The stored key must already be canonical spelling; an alias like
        // `RIFT:BOT` names no target a writer of this build would emit.
        let canonical = canonical_role(role)?;
        (canonical == role).then_some(ProfileTarget::RiftRole(canonical))
    }

    /// The deepest automatic target of a normalized mode and its raw role:
    /// the role form in Rift when the role is canonical, the bare mode
    /// otherwise. `None` at an unknown mode, so callers fall back to the
    /// default layout instead of any UI-supplied mode default.
    pub fn for_context(mode: &str, role: Option<&str>) -> Option<ProfileTarget> {
        let mode = ProfileMode::parse(mode)?;
        if mode == ProfileMode::Rift {
            if let Some(role) = role.and_then(canonical_role) {
                return Some(ProfileTarget::RiftRole(role));
            }
        }
        Some(ProfileTarget::Mode(mode))
    }

    /// The layers resolution walks for this target, shallowest first: the
    /// default layout, then the mode, then (Rift only) the role. A mode
    /// target stops at the mode; the default target is the global layer.
    pub fn layers(self) -> Vec<ProfileTarget> {
        match self {
            ProfileTarget::Default => vec![ProfileTarget::Default],
            ProfileTarget::Mode(mode) => vec![ProfileTarget::Default, ProfileTarget::Mode(mode)],
            ProfileTarget::RiftRole(role) => vec![
                ProfileTarget::Default,
                ProfileTarget::Mode(ProfileMode::Rift),
                ProfileTarget::RiftRole(role),
            ],
        }
    }
}

/// Everything that can be wrong with a stored profile document. A defective
/// document resolves to the global base and refuses targeted edits; it is
/// never silently overwritten with a fresh one.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileError {
    /// The stored string is not JSON at all.
    MalformedJson(String),
    /// The document (or a layout) is not a JSON object.
    NotAnObject(&'static str),
    /// A `version` this build does not write: refused, not overwritten.
    UnsupportedVersion { found: String },
    /// A known field carries the wrong shape.
    InvalidField { field: &'static str, reason: String },
    /// A `byContext` key outside the admitted target set.
    UnknownTarget(String),
    /// A `hidden`/`order` entry naming an excluded surface (the
    /// loadscreen, a global base key, a backend-owned key).
    DisallowedModule(String),
    /// A repeated id inside `hidden` or `order`.
    DuplicateId(String),
    /// A placement number outside its validated range.
    InvalidPlacement { reason: String },
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProfileError::MalformedJson(msg) => write!(f, "overlay profiles: {msg}"),
            ProfileError::NotAnObject(what) => {
                write!(f, "overlay profiles: {what} is not an object")
            }
            ProfileError::UnsupportedVersion { found } => {
                write!(f, "overlay profiles: unsupported version {found}")
            }
            ProfileError::InvalidField { field, reason } => {
                write!(f, "overlay profiles: field {field}: {reason}")
            }
            ProfileError::UnknownTarget(key) => {
                write!(f, "overlay profiles: unknown context key {key:?}")
            }
            ProfileError::DisallowedModule(id) => {
                write!(f, "overlay profiles: module {id:?} cannot be profiled")
            }
            ProfileError::DuplicateId(id) => {
                write!(f, "overlay profiles: duplicate id {id:?}")
            }
            ProfileError::InvalidPlacement { reason } => {
                write!(f, "overlay profiles: placement: {reason}")
            }
        }
    }
}

impl std::error::Error for ProfileError {}

/// One layout layer: the fieldwise unit of inheritance. A `None` field
/// inherits the layer below; `hidden: Some(empty)` resets the inherited
/// set, an explicit `order` replaces the inherited list as a whole, and
/// `placements` merge per panel id. Unknown fields and unknown
/// placement/hidden/order ids from a newer build are preserved verbatim
/// and ignored by resolution.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileLayout {
    /// Visual module ids whose output this layer suppresses.
    pub hidden: Option<BTreeSet<String>>,
    /// Placements of the movable panels this layer sets, by panel id.
    pub placements: Option<BTreeMap<String, Placement>>,
    /// Placements of panel ids this build does not know, kept raw so a
    /// targeted edit round-trips them untouched.
    pub unknown_placements: BTreeMap<String, Value>,
    /// Movable panel ids back to front; may carry unknown ids (preserved,
    /// ignored when the effective order is built).
    pub order: Option<Vec<String>>,
    /// The factory-default marker (`"factory": true`): a panel without a
    /// placement ignores its legacy `overlayPanelPos_v1` coordinates and
    /// takes its anchor or the stack instead. The legacy coordinates stay
    /// stored — clearing the marker brings them back. `None` inherits.
    pub factory: Option<bool>,
    /// Unknown fields, preserved verbatim (never an excluded global key:
    /// those make the document defective instead).
    pub extra: BTreeMap<String, Value>,
}

impl ProfileLayout {
    /// A layer that sets nothing (all fields inherit).
    pub fn empty() -> ProfileLayout {
        ProfileLayout::default()
    }

    /// Whether this layer carries any known field. An empty layer still
    /// counts as a configured target for the editor, so presence — not
    /// content — decides `applied_layers` during resolution.
    pub fn is_inert(&self) -> bool {
        self.hidden.is_none()
            && self.placements.is_none()
            && self.order.is_none()
            && self.factory.is_none()
    }

    /// A layer carrying only the factory-default marker: panels without a
    /// placement ignore their legacy coordinates and stand at their
    /// anchor or in the stack, as if never moved.
    pub fn factory_default() -> ProfileLayout {
        ProfileLayout {
            factory: Some(true),
            ..ProfileLayout::default()
        }
    }

    fn to_value(&self) -> Value {
        let mut object = Map::new();
        if let Some(hidden) = &self.hidden {
            object.insert(
                "hidden".to_owned(),
                Value::Array(hidden.iter().cloned().map(Value::String).collect()),
            );
        }
        if self.placements.is_some() || !self.unknown_placements.is_empty() {
            let mut placements = Map::new();
            if let Some(known) = &self.placements {
                for (panel, placement) in known {
                    // Unknown fields inside a known placement survive the
                    // round trip; the known numbers always win their keys.
                    let mut object = placement.extra.clone();
                    object.insert("u".to_owned(), serde_json::json!(placement.u));
                    object.insert("v".to_owned(), serde_json::json!(placement.v));
                    object.insert("scale".to_owned(), serde_json::json!(placement.scale));
                    placements.insert(panel.clone(), Value::Object(object));
                }
            }
            for (panel, raw) in &self.unknown_placements {
                placements.insert(panel.clone(), raw.clone());
            }
            object.insert("placements".to_owned(), Value::Object(placements));
        }
        if let Some(order) = &self.order {
            object.insert(
                "order".to_owned(),
                Value::Array(order.iter().cloned().map(Value::String).collect()),
            );
        }
        if let Some(factory) = self.factory {
            object.insert("factory".to_owned(), Value::Bool(factory));
        }
        for (key, value) in &self.extra {
            object.insert(key.clone(), value.clone());
        }
        Value::Object(object)
    }
}

fn parse_id_list(
    value: &Value,
    field: &'static str,
    allow_unknown: bool,
) -> Result<Vec<String>, ProfileError> {
    let list = value.as_array().ok_or_else(|| ProfileError::InvalidField {
        field,
        reason: "expected an array of strings".to_owned(),
    })?;
    let mut seen = BTreeSet::new();
    let mut ids = Vec::with_capacity(list.len());
    for entry in list {
        let id = entry.as_str().ok_or_else(|| ProfileError::InvalidField {
            field,
            reason: "expected an array of strings".to_owned(),
        })?;
        if !seen.insert(id.to_owned()) {
            return Err(ProfileError::DuplicateId(id.to_owned()));
        }
        if id == LOADSCREEN_MODULE || is_excluded_key(id) {
            return Err(ProfileError::DisallowedModule(id.to_owned()));
        }
        if !allow_unknown && visual_module(id).is_none() {
            return Err(ProfileError::DisallowedModule(id.to_owned()));
        }
        ids.push(id.to_owned());
    }
    Ok(ids)
}

fn parse_layout(value: &Value) -> Result<ProfileLayout, ProfileError> {
    let object = value
        .as_object()
        .ok_or(ProfileError::NotAnObject("layout"))?;
    let mut layout = ProfileLayout::default();
    for (key, entry) in object {
        match key.as_str() {
            "hidden" => {
                let ids = parse_id_list(entry, "hidden", true)?;
                layout.hidden = Some(ids.into_iter().collect());
            }
            "placements" => {
                let placements = entry
                    .as_object()
                    .ok_or_else(|| ProfileError::InvalidField {
                        field: "placements",
                        reason: "expected an object of panel placements".to_owned(),
                    })?;
                let mut known = BTreeMap::new();
                let mut unknown = BTreeMap::new();
                for (panel, raw) in placements {
                    if is_movable_panel(panel) {
                        known.insert(panel.clone(), parse_placement(raw)?);
                    } else if panel == LOADSCREEN_MODULE || is_excluded_key(panel) {
                        return Err(ProfileError::DisallowedModule(panel.clone()));
                    } else {
                        unknown.insert(panel.clone(), raw.clone());
                    }
                }
                layout.placements = Some(known);
                layout.unknown_placements = unknown;
            }
            "order" => {
                layout.order = Some(parse_id_list(entry, "order", true)?);
            }
            "factory" => {
                layout.factory =
                    Some(entry.as_bool().ok_or_else(|| ProfileError::InvalidField {
                        field: "factory",
                        reason: "expected a boolean".to_owned(),
                    })?);
            }
            other => {
                if is_excluded_key(other) {
                    return Err(ProfileError::DisallowedModule(other.to_owned()));
                }
                layout.extra.insert(other.to_owned(), entry.clone());
            }
        }
    }
    Ok(layout)
}

fn parse_placement(value: &Value) -> Result<Placement, ProfileError> {
    let object = value
        .as_object()
        .ok_or_else(|| ProfileError::InvalidField {
            field: "placements",
            reason: "expected {u, v, scale} objects".to_owned(),
        })?;
    let number = |key: &str| -> Result<f64, ProfileError> {
        object
            .get(key)
            .and_then(Value::as_f64)
            .ok_or_else(|| ProfileError::InvalidField {
                field: "placements",
                reason: format!("placement {key} must be a number"),
            })
    };
    // Unknown fields inside the placement object are a newer build's data:
    // keep them verbatim so a targeted edit writes them back unchanged.
    let extra = object
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "u" | "v" | "scale"))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let placement = Placement {
        u: number("u")?,
        v: number("v")?,
        scale: number("scale")?,
        extra,
    };
    placement
        .validate()
        .map_err(|reason| ProfileError::InvalidPlacement { reason })?;
    Ok(placement)
}

/// The `overlayProfiles_v1` document: `{version, automatic, defaultLayout,
/// byContext}`. Absence of the stored key is the default (empty) document;
/// [`Self::parse_stored`] turns a defective stored string into
/// [`ProfileError`] so callers resolve to the base without overwriting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverlayProfiles {
    /// Automatic per-context selection. Off is the default and applies
    /// only the default layout.
    pub automatic: bool,
    /// The global layout layer (feature 04's `defaultLayout`).
    pub default_layout: Option<ProfileLayout>,
    /// Per-target layers by target key ([`ProfileTarget::key`]).
    pub by_context: BTreeMap<String, ProfileLayout>,
    /// Unknown document fields, preserved verbatim (never an excluded key).
    pub extra: BTreeMap<String, Value>,
}

impl OverlayProfiles {
    /// Parses a stored document string. The empty string is malformed;
    /// "no key stored" is [`Self::parse_stored`] with `None`, not `"{}"`
    /// handling here — although `"{}"` parses to the default document.
    pub fn parse(raw: &str) -> Result<OverlayProfiles, ProfileError> {
        let value: Value = serde_json::from_str(raw)
            .map_err(|err| ProfileError::MalformedJson(err.to_string()))?;
        OverlayProfiles::from_value(&value)
    }

    /// Parses the stored value of [`PROFILES_KEY`]: `None` (key absent) is
    /// the default document, `Some` must parse or the document is defective.
    pub fn parse_stored(raw: Option<&str>) -> Result<OverlayProfiles, ProfileError> {
        match raw {
            None => Ok(OverlayProfiles::default()),
            Some(raw) => OverlayProfiles::parse(raw),
        }
    }

    /// Parses an already-decoded document value, applying the version rule:
    /// a missing `version` reads as version 1, the integer 1 is accepted,
    /// anything else is [`ProfileError::UnsupportedVersion`].
    pub fn from_value(value: &Value) -> Result<OverlayProfiles, ProfileError> {
        let object = value
            .as_object()
            .ok_or(ProfileError::NotAnObject("document"))?;
        if let Some(version) = object.get("version") {
            let supported = js_integer(version)
                .filter(|number| number.fract() == 0.0)
                .is_some_and(|number| number == SCHEMA_VERSION as f64);
            if !supported {
                return Err(ProfileError::UnsupportedVersion {
                    found: version.to_string(),
                });
            }
        }
        let mut document = OverlayProfiles::default();
        for (key, entry) in object {
            match key.as_str() {
                "version" => {}
                "automatic" => {
                    document.automatic =
                        entry.as_bool().ok_or_else(|| ProfileError::InvalidField {
                            field: "automatic",
                            reason: "expected a boolean".to_owned(),
                        })?;
                }
                "defaultLayout" => {
                    document.default_layout = if entry.is_null() {
                        None
                    } else {
                        Some(parse_layout(entry)?)
                    };
                }
                "byContext" => {
                    let contexts = entry
                        .as_object()
                        .ok_or_else(|| ProfileError::InvalidField {
                            field: "byContext",
                            reason: "expected an object of context layouts".to_owned(),
                        })?;
                    for (target, layout) in contexts {
                        if ProfileTarget::parse_key(target).is_none() {
                            return Err(ProfileError::UnknownTarget(target.clone()));
                        }
                        document
                            .by_context
                            .insert(target.clone(), parse_layout(layout)?);
                    }
                }
                other => {
                    if is_excluded_key(other) {
                        return Err(ProfileError::DisallowedModule(other.to_owned()));
                    }
                    document.extra.insert(other.to_owned(), entry.clone());
                }
            }
        }
        Ok(document)
    }

    /// The document as a JSON value, in canonical key order (map keys
    /// sorted by the `BTreeMap`s), so equality of two serialisations is a
    /// semantic no-op check.
    pub fn to_value(&self) -> Value {
        let mut object = Map::new();
        object.insert("version".to_owned(), serde_json::json!(SCHEMA_VERSION));
        object.insert("automatic".to_owned(), Value::Bool(self.automatic));
        if let Some(layout) = &self.default_layout {
            object.insert("defaultLayout".to_owned(), layout.to_value());
        }
        if !self.by_context.is_empty() {
            let mut contexts = Map::new();
            for (target, layout) in &self.by_context {
                contexts.insert(target.clone(), layout.to_value());
            }
            object.insert("byContext".to_owned(), Value::Object(contexts));
        }
        for (key, value) in &self.extra {
            object.insert(key.clone(), value.clone());
        }
        Value::Object(object)
    }

    /// The compact stored string of this document.
    pub fn to_raw(&self) -> String {
        self.to_value().to_string()
    }

    /// The layer configured for a target, if any. Presence is what counts:
    /// an explicitly stored empty layer is returned, so the editor can tell
    /// "configured, inherits everything" from "not configured".
    pub fn layer(&self, target: ProfileTarget) -> Option<&ProfileLayout> {
        match target {
            ProfileTarget::Default => self.default_layout.as_ref(),
            _ => self
                .by_context
                .get(target.key().expect("non-default targets have keys")),
        }
    }

    /// Sets (or replaces) the layer of a target.
    pub fn set_layer(&mut self, target: ProfileTarget, layout: ProfileLayout) {
        match target {
            ProfileTarget::Default => self.default_layout = Some(layout),
            _ => {
                self.by_context.insert(
                    target
                        .key()
                        .expect("non-default targets have keys")
                        .to_owned(),
                    layout,
                );
            }
        }
    }

    /// Removes a target's layer. The layer below becomes visible again on
    /// the next resolution; removing an absent layer is a no-op.
    pub fn remove_layer(&mut self, target: ProfileTarget) {
        match target {
            ProfileTarget::Default => self.default_layout = None,
            _ => {
                self.by_context
                    .remove(target.key().expect("non-default targets have keys"));
            }
        }
    }

    /// The fieldwise merge of `layers` over the global base: `hidden`
    /// replaces wholesale (an explicit empty set resets), `placements`
    /// merge per panel id, `order` replaces wholesale and is completed
    /// with the missing movable panels in default order.
    fn merge_layers<'a>(&self, layers: impl Iterator<Item = &'a ProfileLayout>) -> EffectiveLayout {
        let mut effective = EffectiveLayout::default();
        let mut order: Option<Vec<String>> = None;
        for layer in layers {
            if let Some(hidden) = &layer.hidden {
                effective.hidden = hidden
                    .iter()
                    .filter(|id| visual_module(id).is_some())
                    .cloned()
                    .collect();
            }
            if let Some(placements) = &layer.placements {
                effective
                    .placements
                    .extend(placements.iter().map(|(p, v)| (p.clone(), v.clone())));
            }
            if let Some(stored) = &layer.order {
                order = Some(stored.clone());
            }
            if let Some(factory) = layer.factory {
                effective.factory = factory;
            }
        }
        effective.order = complete_order(order.as_deref());
        effective
    }

    /// The effective layout of one target (editor simulation included):
    /// the default layer, then the mode layer, then the role layer, for
    /// whichever of them are configured. Unknown ids never reach the
    /// effective layout.
    pub fn effective_for_target(&self, target: ProfileTarget) -> EffectiveLayout {
        let layers: Vec<&ProfileLayout> = target
            .layers()
            .iter()
            .filter_map(|layer| self.layer(*layer))
            .collect();
        self.merge_layers(layers.into_iter())
    }

    /// The resolution of an accepted live context: automatic selection
    /// reaches the mode/role layers only inside a game at a known mode;
    /// every other case (automatic off, out of game, unknown mode) applies
    /// the default layout alone. A missing role in Rift uses the mode
    /// layer only.
    pub fn resolve(&self, context: &LiveContextRef) -> Resolution {
        let target = if self.automatic && context.in_game {
            context.target().unwrap_or(ProfileTarget::Default)
        } else {
            ProfileTarget::Default
        };
        let applied: Vec<ProfileTarget> = target
            .layers()
            .into_iter()
            .filter(|layer| self.layer(*layer).is_some())
            .collect();
        Resolution {
            effective: self.effective_for_target(target),
            active_target: applied.last().copied(),
            applied_layers: applied.clone(),
            automatic: self.automatic,
            rejected_document: false,
        }
    }
}

/// Completes a stored stacking order: known movable ids keep their stored
/// positions (unknown ids drop out), every missing movable panel follows
/// in [`MOVABLE_PANEL_IDS`] order. `None` is the default order itself.
pub fn complete_order(stored: Option<&[String]>) -> Vec<String> {
    let mut order: Vec<String> = stored
        .map(|ids| {
            ids.iter()
                .filter(|id| is_movable_panel(id))
                .cloned()
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    for panel in MOVABLE_PANEL_IDS {
        if !order.iter().any(|id| id == panel) {
            order.push(panel.to_owned());
        }
    }
    order
}

/// The fully merged layout a renderer consumes: the hidden visual modules,
/// the per-panel placements set by some layer, the completed stacking
/// order of the six movable panels, and the winning factory marker.
/// Panels without a placement fall back (in the shell) to the legacy
/// saved position, then anchor, then stack — unless `factory` stands,
/// where the legacy coordinates are ignored (never deleted) and the
/// anchor or stack decides.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectiveLayout {
    /// Visual module ids suppressed by the winning `hidden` field.
    pub hidden: BTreeSet<String>,
    /// Placements by movable panel id, merged per id across layers.
    pub placements: BTreeMap<String, Placement>,
    /// The completed back-to-front order of the movable panels.
    pub order: Vec<String>,
    /// The winning `factory` marker: panels without a placement ignore
    /// their legacy `overlayPanelPos_v1` coordinates.
    pub factory: bool,
}

impl Default for EffectiveLayout {
    fn default() -> EffectiveLayout {
        EffectiveLayout {
            hidden: BTreeSet::new(),
            placements: BTreeMap::new(),
            order: MOVABLE_PANEL_IDS.iter().map(|id| id.to_string()).collect(),
            factory: false,
        }
    }
}

impl EffectiveLayout {
    /// Whether the winning layer hides this visual module. Unknown ids are
    /// never in the set, so a future module cannot be hidden by accident.
    pub fn is_hidden(&self, module_id: &str) -> bool {
        self.hidden.contains(module_id)
    }

    /// The profile mask ANDed with the existing permission (global switch,
    /// consent, hold, freshness): a profile can only take visibility away,
    /// never grant it. `"Showing"` a module removes this mask and activates
    /// no source.
    pub fn permits(&self, module_id: &str, base_allowed: bool) -> bool {
        base_allowed && !self.is_hidden(module_id)
    }

    /// The placement this layout sets for a movable panel, if any layer did.
    pub fn placement(&self, panel_id: &str) -> Option<Placement> {
        self.placements.get(panel_id).cloned()
    }

    /// Whether the winning layer carries the factory-default marker:
    /// panels without a placement ignore their legacy coordinates (which
    /// stay stored) and take their anchor or the stack.
    pub fn factory_default(&self) -> bool {
        self.factory
    }

    /// The one position decision for a panel of this layout: this
    /// layout's placement (or the legacy saved position) resolved through
    /// `overlay::panels::resolve_panel_position_with_legacy` with this
    /// layout's factory marker — the helper the editor preview and the
    /// native shell share, so a factory reset shows the same standing
    /// position on both surfaces. `saved` is the panel's legacy
    /// `overlayPanelPos_v1` position, read by the caller.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_panel_position(
        &self,
        panel_id: &str,
        saved: Option<crate::overlay::panels::PanelPos>,
        size: (f64, f64),
        view: (f64, f64),
        stack: &mut crate::overlay::panels::PanelStack,
    ) -> (crate::overlay::panels::PanelPos, f64) {
        crate::overlay::panels::resolve_panel_position_with_legacy(
            panel_id,
            self.placement(panel_id),
            saved,
            size,
            view,
            stack,
            self.factory,
        )
    }
}

/// The accepted live context a resolution is computed from, plus the stamp
/// that guards it against a stale session. `mode`/`role` are the normalized
/// context's values (role only in Rift, only canonical).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveContextRef {
    /// `inGame` of the accepted live snapshot.
    pub in_game: bool,
    /// Normalized mode identity (`"RIFT"`, `"UNKNOWN"`, …).
    pub mode: String,
    /// Canonical Rift role, `None` outside Rift or when the client
    /// reported no known lane.
    pub role: Option<&'static str>,
    /// `sessionKey` of the snapshot, when the client reported one.
    pub session_key: Option<String>,
    /// `contextGeneration` of the snapshot, when reported. A generation
    /// bump means the queue context moved under the same session key.
    pub context_generation: Option<u64>,
}

impl LiveContextRef {
    /// Reads the context of an accepted `live` payload through
    /// [`normalize_context`], so the mode identity follows the queue/map
    /// rules and never a UI default. A payload without `inGame: true`
    /// reads as out of game.
    pub fn from_live(live: &Value) -> LiveContextRef {
        let context = normalize_context(live);
        LiveContextRef {
            in_game: live["inGame"] == Value::Bool(true),
            mode: context.mode.to_owned(),
            role: context.role,
            session_key: live["sessionKey"]
                .as_str()
                .filter(|key| !key.is_empty())
                .map(str::to_owned),
            context_generation: js_integer(&live["contextGeneration"])
                .filter(|number| number.fract() == 0.0 && *number >= 0.0)
                .map(|number| number as u64),
        }
    }

    /// Builds the reference from an already-normalized [`GameContext`]
    /// (the app side holds one; the native store reads the payload).
    pub fn from_game_context(
        context: &GameContext,
        in_game: bool,
        session_key: Option<String>,
        context_generation: Option<u64>,
    ) -> LiveContextRef {
        LiveContextRef {
            in_game,
            mode: context.mode.to_owned(),
            role: context.role,
            session_key,
            context_generation,
        }
    }

    /// The deepest automatic target of this context (see
    /// [`ProfileTarget::for_context`]).
    pub fn target(&self) -> Option<ProfileTarget> {
        ProfileTarget::for_context(&self.mode, self.role)
    }

    /// The race-guard stamp of this context.
    pub fn stamp(&self) -> ContextStamp {
        ContextStamp {
            session_key: self.session_key.clone(),
            context_generation: self.context_generation,
        }
    }
}

/// The `(sessionKey, contextGeneration)` pair a resolution was accepted
/// under. A different stamp means the live context moved on: the cached
/// resolution (and any drag in flight) belongs to a dead session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextStamp {
    pub session_key: Option<String>,
    pub context_generation: Option<u64>,
}

impl ContextStamp {
    /// The stamp of an accepted `live` payload.
    pub fn from_live(live: &Value) -> ContextStamp {
        LiveContextRef::from_live(live).stamp()
    }

    /// Whether this stamp still names the payload's session: both halves
    /// must match, absent matching absent.
    pub fn matches_live(&self, live: &Value) -> bool {
        *self == ContextStamp::from_live(live)
    }
}

/// One resolution: the effective layout, the layers that contributed, and
/// the deepest configured target. `rejected_document` marks the defective
/// stored document case, where the layout is the global base and the
/// document must not be edited until it is repaired or removed.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolution {
    pub effective: EffectiveLayout,
    /// Configured layers that fed the merge, shallowest first.
    pub applied_layers: Vec<ProfileTarget>,
    /// The deepest applied layer, `None` when no layer is configured.
    pub active_target: Option<ProfileTarget>,
    /// The document's `automatic` switch as resolved.
    pub automatic: bool,
    /// The stored document was defective; `effective` is the base layout.
    pub rejected_document: bool,
}

impl Resolution {
    /// The global base: no hidden modules, no placements, default order.
    pub fn base() -> Resolution {
        Resolution {
            effective: EffectiveLayout::default(),
            applied_layers: Vec::new(),
            active_target: None,
            automatic: false,
            rejected_document: false,
        }
    }
}

/// Resolves a stored document string against an accepted live context.
/// Absent key is the default document; a defective string resolves to the
/// base layout with `rejected_document`, so the shell keeps the old global
/// output instead of guessing.
pub fn resolve_stored(raw: Option<&str>, context: &LiveContextRef) -> Resolution {
    match OverlayProfiles::parse_stored(raw) {
        Ok(document) => document.resolve(context),
        Err(_) => Resolution {
            rejected_document: true,
            ..Resolution::base()
        },
    }
}

/// The outcome of an `accept` call on [`ProfileSession`].
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileSessionUpdate {
    /// The context or document moved; this resolution was computed now.
    Resolved(Resolution),
    /// Identical `(mode, role, stamp, document)` as accepted before: the
    /// cached resolution is reused without recomputing.
    Unchanged(Resolution),
    /// Native move mode is active and the target would change: the frozen
    /// resolution (the move-start target's) is kept, no switch happens
    /// mid-drag. `context_broke` tells the shell to discard the drag; the
    /// next non-moving accept resolves the new target.
    Frozen {
        resolution: Resolution,
        context_broke: bool,
    },
    /// The snapshot is out of game: the session was cleared and the
    /// returned resolution is the default-layer-only one.
    OutOfGame(Resolution),
}

impl ProfileSessionUpdate {
    /// The resolution this update carries, in every variant.
    pub fn resolution(&self) -> &Resolution {
        match self {
            ProfileSessionUpdate::Resolved(resolution)
            | ProfileSessionUpdate::Unchanged(resolution)
            | ProfileSessionUpdate::OutOfGame(resolution) => resolution,
            ProfileSessionUpdate::Frozen { resolution, .. } => resolution,
        }
    }
}

/// The guard between live snapshots and profile resolution. It cosines the
/// accepted `(sessionKey, contextGeneration)` stamp with the document
/// string: a new session or generation discards the cache, an identical
/// triple reuses it, and during native move mode a target change freezes
/// instead of switching under the drag.
#[derive(Clone, Debug, Default)]
pub struct ProfileSession {
    stamp: Option<ContextStamp>,
    key: Option<SessionKey>,
    resolution: Option<Resolution>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionKey {
    stamp: ContextStamp,
    mode: String,
    role: Option<&'static str>,
    in_game: bool,
    document_raw: Option<String>,
}

impl SessionKey {
    fn of(context: &LiveContextRef, stored_raw: Option<&str>) -> SessionKey {
        SessionKey {
            stamp: context.stamp(),
            mode: context.mode.clone(),
            role: context.role,
            in_game: context.in_game,
            document_raw: stored_raw.map(str::to_owned),
        }
    }
}

impl ProfileSession {
    /// A fresh guard with no accepted context.
    pub fn new() -> ProfileSession {
        ProfileSession::default()
    }

    /// The last accepted resolution, if a session is active.
    pub fn resolution(&self) -> Option<&Resolution> {
        self.resolution.as_ref()
    }

    /// Drops the accepted session: the next in-game accept resolves anew.
    /// The shell calls this when the document is imported or removed under
    /// a running overlay outside a live tick.
    pub fn invalidate(&mut self) {
        self.stamp = None;
        self.key = None;
        self.resolution = None;
    }

    /// Accepts one `live` snapshot and the currently stored document.
    pub fn accept(
        &mut self,
        stored_raw: Option<&str>,
        live: &Value,
        move_mode_active: bool,
    ) -> ProfileSessionUpdate {
        let context = LiveContextRef::from_live(live);
        self.accept_context(stored_raw, &context, move_mode_active)
    }

    /// Accepts one normalized context and the currently stored document.
    ///
    /// The move-mode freeze is checked *before* the out-of-game return: a
    /// game ending (or a session change) while a drag runs reports
    /// `Frozen { context_broke: true }` with the frozen resolution kept,
    /// so the shell discards the drag instead of saving it under a dead
    /// context. Only outside move mode does out-of-game clear the session
    /// and resolve the default layer alone.
    pub fn accept_context(
        &mut self,
        stored_raw: Option<&str>,
        context: &LiveContextRef,
        move_mode_active: bool,
    ) -> ProfileSessionUpdate {
        let key = SessionKey::of(context, stored_raw);
        let stamp_broke = self.stamp.as_ref().is_some_and(|stamp| stamp != &key.stamp);
        let target_changed = self
            .key
            .as_ref()
            .is_some_and(|accepted| accepted.mode != key.mode || accepted.role != key.role);
        if move_mode_active {
            if let (Some(cached_key), Some(cached)) = (&self.key, &self.resolution) {
                if *cached_key != key {
                    return ProfileSessionUpdate::Frozen {
                        resolution: cached.clone(),
                        context_broke: stamp_broke || target_changed || !context.in_game,
                    };
                }
                return ProfileSessionUpdate::Unchanged(cached.clone());
            }
            if !context.in_game {
                return ProfileSessionUpdate::Frozen {
                    resolution: resolve_stored(stored_raw, context),
                    context_broke: true,
                };
            }
        }
        if !context.in_game {
            self.invalidate();
            return ProfileSessionUpdate::OutOfGame(resolve_stored(stored_raw, context));
        }
        if self.key.as_ref() == Some(&key) {
            if let Some(cached) = &self.resolution {
                return ProfileSessionUpdate::Unchanged(cached.clone());
            }
        }
        let resolution = resolve_stored(stored_raw, context);
        self.stamp = Some(key.stamp.clone());
        self.key = Some(key);
        self.resolution = Some(resolution.clone());
        ProfileSessionUpdate::Resolved(resolution)
    }
}

/// Why a targeted edit was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileEditError {
    /// The stored (or the at-open) document is defective; editing it would
    /// silently discard what is stored, so nothing is written.
    InvalidDocument(ProfileError),
    /// The target's layer changed on disk since the editor opened it. The
    /// caller keeps its draft, shows the conflict, and merges afresh.
    TargetConflict { target: ProfileTarget },
    /// A placement update named a target with no configured layer. A drop
    /// never creates a profile by itself.
    TargetNotConfigured { target: ProfileTarget },
    /// The placement handed to a native drop is outside its range.
    InvalidPlacement { reason: String },
}

impl fmt::Display for ProfileEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProfileEditError::InvalidDocument(err) => write!(f, "{err}"),
            ProfileEditError::TargetConflict { target } => {
                write!(f, "overlay profiles: target {target:?} changed on disk")
            }
            ProfileEditError::TargetNotConfigured { target } => {
                write!(f, "overlay profiles: target {target:?} is not configured")
            }
            ProfileEditError::InvalidPlacement { reason } => {
                write!(f, "overlay profiles: placement: {reason}")
            }
        }
    }
}

impl std::error::Error for ProfileEditError {}

impl From<ProfileError> for ProfileEditError {
    fn from(err: ProfileError) -> ProfileEditError {
        ProfileEditError::InvalidDocument(err)
    }
}

/// The result of a targeted edit: the new document, or the unchanged one
/// when the edit would write the value that is already stored. A `NoOp`
/// must not reach `store_set` — one document, one write, and only when it
/// actually changes.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileMutation {
    /// The stored document changes to this value.
    Changed {
        document: OverlayProfiles,
        raw: String,
    },
    /// The edit reproduces the stored document; nothing to write.
    NoOp { document: OverlayProfiles },
}

impl ProfileMutation {
    /// The resulting document in both variants.
    pub fn document(&self) -> &OverlayProfiles {
        match self {
            ProfileMutation::Changed { document, .. } | ProfileMutation::NoOp { document } => {
                document
            }
        }
    }

    /// Whether storing the result would change the stored document.
    pub fn changes_document(&self) -> bool {
        matches!(self, ProfileMutation::Changed { .. })
    }

    fn outcome(current: OverlayProfiles, next: OverlayProfiles) -> ProfileMutation {
        if current == next {
            ProfileMutation::NoOp { document: next }
        } else {
            let raw = next.to_raw();
            ProfileMutation::Changed {
                document: next,
                raw,
            }
        }
    }
}

fn parse_for_edit(raw: Option<&str>) -> Result<OverlayProfiles, ProfileEditError> {
    OverlayProfiles::parse_stored(raw).map_err(ProfileEditError::InvalidDocument)
}

/// Sets the document's `automatic` switch (creating the document when the
/// key is absent). Never touches any other field or target.
pub fn set_automatic(
    stored_raw: Option<&str>,
    automatic: bool,
) -> Result<ProfileMutation, ProfileEditError> {
    let mut document = parse_for_edit(stored_raw)?;
    let current = document.clone();
    document.automatic = automatic;
    Ok(ProfileMutation::outcome(current, document))
}

/// Replaces one target's whole layer, preserving every other target and
/// all unknown fields of the stored document.
pub fn set_target_layout(
    stored_raw: Option<&str>,
    target: ProfileTarget,
    layout: ProfileLayout,
) -> Result<ProfileMutation, ProfileEditError> {
    let mut document = parse_for_edit(stored_raw)?;
    let current = document.clone();
    document.set_layer(target, layout);
    Ok(ProfileMutation::outcome(current, document))
}

/// Removes one target's layer (reset of the selected profile). The layer
/// below inherits again on the next resolution. One targeted mutation,
/// never a removal of the whole key.
pub fn remove_target(
    stored_raw: Option<&str>,
    target: ProfileTarget,
) -> Result<ProfileMutation, ProfileEditError> {
    let mut document = parse_for_edit(stored_raw)?;
    let current = document.clone();
    document.remove_layer(target);
    Ok(ProfileMutation::outcome(current, document))
}

/// The global reset to factory placement: replaces the target's layer
/// with the factory-default marker only (`"factory": true`), keeping the
/// layer's unknown fields. Panels without a placement then ignore their
/// legacy `overlayPanelPos_v1` coordinates — which stay stored — and
/// stand at their anchor or in the stack, where removing the layer
/// ([`remove_target`]) would resurrect the hand-moved legacy position.
/// One targeted mutation, never a removal of the whole key.
pub fn reset_target_to_factory(
    stored_raw: Option<&str>,
    target: ProfileTarget,
) -> Result<ProfileMutation, ProfileEditError> {
    let mut document = parse_for_edit(stored_raw)?;
    let current = document.clone();
    let mut layout = ProfileLayout::factory_default();
    if let Some(existing) = document.layer(target) {
        layout.extra = existing.extra.clone();
        layout.unknown_placements = existing.unknown_placements.clone();
    }
    document.set_layer(target, layout);
    Ok(ProfileMutation::outcome(current, document))
}

/// A draft carries effective values. Only explicit edits belong in the target
/// layer; the rest must continue inheriting when a parent layout changes.
pub fn apply_target_edit(
    stored_raw: Option<&str>,
    opened_from: Option<&str>,
    target: ProfileTarget,
    edits: ProfileLayout,
    automatic: Option<bool>,
) -> Result<ProfileMutation, ProfileEditError> {
    let mut document = parse_for_edit(stored_raw)?;
    let opened = parse_for_edit(opened_from)?;
    if (!edits.is_inert() && document.layer(target) != opened.layer(target))
        || (automatic.is_some() && document.automatic != opened.automatic)
    {
        return Err(ProfileEditError::TargetConflict { target });
    }
    let current = document.clone();
    if let Some(value) = automatic {
        document.automatic = value;
    }
    if !edits.is_inert() {
        let mut layout = document.layer(target).cloned().unwrap_or_default();
        if let Some(mut hidden) = edits.hidden {
            if let Some(previous) = layout.hidden {
                hidden.extend(
                    previous
                        .into_iter()
                        .filter(|id| visual_module(id).is_none()),
                );
            }
            layout.hidden = Some(hidden);
        }
        if let Some(order) = edits.order {
            // Replace the known slots in place, keeping future ids in their original order.
            let mut known = order.into_iter();
            let stored = layout.order.get_or_insert_with(Vec::new);
            for id in stored.iter_mut().filter(|id| is_movable_panel(id)) {
                if let Some(next) = known.next() {
                    *id = next;
                }
            }
            stored.extend(known);
        }
        if let Some(placements) = edits.placements {
            let stored = layout.placements.get_or_insert_with(BTreeMap::new);
            for (id, mut placement) in placements {
                if let Some(existing) = stored.get_mut(&id) {
                    placement.extra = std::mem::take(&mut existing.extra);
                }
                stored.insert(id, placement);
            }
        }
        if edits.factory.is_some() {
            layout.factory = edits.factory;
        }
        document.set_layer(target, layout);
    }
    Ok(ProfileMutation::outcome(current, document))
}

/// The native-drop seam: sets exactly `u`/`v` of one movable panel in the
/// target layer frozen at move-mode start, preserving its `scale`, the
/// rest of the layer, and every other target. A valid document may attach a
/// missing default layer; context-specific targets still require an existing
/// layer so a drop cannot silently create the wrong context. The shell stores
/// the returned document through its own write ticket and waits for that
/// ticket's result before accepting the next drop.
pub fn update_placement(
    stored_raw: Option<&str>,
    target: ProfileTarget,
    panel_id: &str,
    placement: Placement,
) -> Result<ProfileMutation, ProfileEditError> {
    if !is_movable_panel(panel_id) {
        return Err(ProfileEditError::InvalidPlacement {
            reason: format!("{panel_id:?} is not a movable panel"),
        });
    }
    placement
        .validate()
        .map_err(|reason| ProfileEditError::InvalidPlacement { reason })?;
    let mut document = parse_for_edit(stored_raw)?;
    let current = document.clone();
    let layer = match target {
        ProfileTarget::Default => document
            .default_layout
            .get_or_insert_with(ProfileLayout::default),
        _ => {
            let Some(layer) = document
                .by_context
                .get_mut(target.key().expect("non-default targets have keys"))
            else {
                return Err(ProfileEditError::TargetNotConfigured { target });
            };
            layer
        }
    };
    // Unknown fields a newer build wrote inside this panel's placement
    // survive the drop: the stored `extra` merges under the dropped
    // placement's own (a native drop carries none, so the stored ones
    // stand verbatim).
    let mut placement = placement;
    if let Some(existing) = layer
        .placements
        .as_ref()
        .and_then(|placements| placements.get(panel_id))
    {
        let mut extra = existing.extra.clone();
        extra.extend(placement.extra.iter().map(|(k, v)| (k.clone(), v.clone())));
        placement.extra = extra;
    }
    layer
        .placements
        .get_or_insert_with(BTreeMap::new)
        .insert(panel_id.to_owned(), placement);
    Ok(ProfileMutation::outcome(current, document))
}
