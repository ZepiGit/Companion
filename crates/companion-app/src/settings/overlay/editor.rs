//! The interactive overlay layout editor: a settings-preview stage over a
//! pure [`EditorDraft`] (core), one stored profile document
//! (`overlayProfiles_v1`, core `overlay::profiles`) behind it.
//!
//! The draft edits a copy; only Save writes, exactly one `store_set` of the
//! merged document, through [`apply_target_edit`] against the document the
//! editor opened. Cancel reseeds and writes nothing. Reset removes the
//! selected target's layer (one targeted mutation). The automatic switch
//! rides the same single save only when explicitly edited.
//!
//! Geometry is pure Dioxus/Rust, with no script bridge: the stage size
//! comes from `onmounted` → `MountedData::get_client_rect()`, pointer
//! positions from `event.element_coordinates()` (stage-relative), and
//! focus moves through `MountedData::set_focus(true)`. While a drag runs,
//! an editor-bounded overlay element covering the stage receives the
//! move/up events instead of a pointer capture. Panels carry
//! `pointer-events: none`, so the stage is the event target and every
//! offset is stage-relative; the hit-test picks the frontmost panel under
//! the pointer in Rust.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::overlay::editor::EditorDraft;
use companion_core::overlay::panels::{
    clamp_panel_scale, placement_from_position, placement_position, read_panel_pos,
    resolve_panel_position_with_legacy, PanelPlacement, PanelPos, PanelStack, MOVABLE_PANEL_IDS,
};
use companion_core::overlay::profiles::{
    apply_target_edit, remove_target, reset_target_to_factory, resolve_stored, LiveContextRef,
    OverlayProfiles, ProfileEditError, ProfileLayout, ProfileMode, ProfileMutation, ProfileTarget,
    PROFILES_KEY, VISUAL_MODULES,
};
use companion_core::overlay_cards::model::LOADSCREEN;
use companion_core::prefs::keys as PrefKeys;
use dioxus::html::{InteractionElementOffset, InteractionLocation};
use dioxus::prelude::*;
use serde_json::{Map, Value};

use super::Disclosures;
use crate::settings::text;
use crate::state::AppState;
use crate::write_queue::WriteError;

/// The simulated viewports, in logical pixels; index 3 is the custom size.
const VIEWPORTS: [(f64, f64); 4] = [
    (1920.0, 1080.0),
    (2560.0, 1440.0),
    (2560.0, 1080.0),
    (1920.0, 1080.0),
];
const VIEWPORT_KEYS: [&str; 4] = [
    "overlay.editor.viewport1920",
    "overlay.editor.viewport2560",
    "overlay.editor.viewportUltrawide",
    "overlay.editor.viewportCustom",
];
/// The viewport index that reads its size from the custom inputs.
const CUSTOM_VIEWPORT: usize = 3;

/// The reference scenes behind the stage (backgrounds only — the layout
/// under them is the draft's, whatever the scene).
const SCENE_KEYS: [&str; 4] = [
    "mode.rift",
    "mode.aram",
    "mode.arena",
    "overlay.editor.sceneLoadscreen",
];
const SCENE_CLASSES: [&str; 4] = [
    "scene-rift",
    "scene-aram",
    "scene-arena",
    "scene-loadscreen",
];

/// The fixed (never movable) reference layers drawn on the stage as
/// outlines at their HUD areas: module id (label from `VISUAL_MODULES`)
/// and the schematic placement style.
const FIXED_REFS: [(&str, &str); 4] = [
    ("itemdiff", "left:76%;top:5%;width:21%;height:17%;"),
    ("inhibitors", "left:36%;top:4%;width:16%;height:13%;"),
    ("augments", "left:4%;top:36%;width:20%;height:15%;"),
    ("aram-heal", "left:60%;top:76%;width:18%;height:15%;"),
];

/// One scale-handle drag in flight: the panel, the element x the grab
/// started at, and the scale it started from.
#[derive(Clone, Copy)]
struct ScaleDrag {
    id: &'static str,
    start_x: f64,
    start_scale: f64,
    start_pos: PanelPos,
}

impl ScaleDrag {
    fn preview(
        self,
        draft: &EditorDraft,
        client_x: f64,
        stage_width: f64,
        view: (f64, f64),
    ) -> PanelPlacement {
        let size = panel_size(self.id);
        let dx = (client_x - self.start_x) * view.0 / stage_width;
        let scale = clamp_panel_scale(self.start_scale + dx / size.0);
        draft
            .placement(self.id)
            .unwrap_or_else(|| {
                placement_from_position(self.start_pos, size, view, self.start_scale)
            })
            .with_scale(scale)
    }
}

/// Commits a scale drag only when the pointer changed the scale. Inherited
/// panels must stay inherited when the handle is clicked without movement.
fn commit_scale_drag(
    draft: &mut EditorDraft,
    drag: ScaleDrag,
    preview: PanelPlacement,
    view: (f64, f64),
) -> bool {
    if preview.scale == drag.start_scale {
        return false;
    }
    draft.set_scale(
        drag.id,
        preview.scale,
        drag.start_pos,
        panel_size(drag.id),
        view,
        drag.start_scale,
    )
}

/// The unscaled example size of each movable panel in the preview, logical
/// pixels: the stage is a schematic, so each panel stands in at the size
/// its plate roughly takes in game.
fn panel_size(id: &str) -> (f64, f64) {
    match id {
        "panel" => (320.0, 84.0),
        "skills" => (280.0, 64.0),
        "wards" => (150.0, 64.0),
        "timers" => (220.0, 96.0),
        "jungler" => (200.0, 80.0),
        _ => (180.0, 72.0),
    }
}

/// The dictionary key of a movable panel's name (its card title).
fn panel_name_key(id: &str) -> &'static str {
    match id {
        "panel" => "overlay.panel.items",
        "skills" => "overlay.panel.skills",
        "wards" => "overlay.panel.wards",
        "timers" => "overlay.panel.timers",
        "jungler" => "jungle.settings.title",
        _ => "jungleRoute.title",
    }
}

fn panel_name(lang: Lang, id: &str) -> String {
    text(lang, panel_name_key(id)).into_owned()
}

/// The dictionary key of a profile mode's name.
fn mode_key(mode: ProfileMode) -> &'static str {
    match mode {
        ProfileMode::Rift => "mode.rift",
        ProfileMode::Aram => "mode.aram",
        ProfileMode::Mayhem => "mode.mayhem",
        ProfileMode::Arena => "mode.arena",
    }
}

/// The dictionary key of a Rift role's name.
fn role_key(role: &str) -> &'static str {
    match role {
        "TOP" => "overlay.profiles.role.top",
        "JUNGLE" => "overlay.profiles.role.jungle",
        "MID" => "overlay.profiles.role.mid",
        "ADC" => "overlay.profiles.role.adc",
        _ => "overlay.profiles.role.support",
    }
}

/// The localized label of one profile target.
fn target_label(lang: Lang, target: ProfileTarget) -> String {
    match target {
        ProfileTarget::Default => text(lang, "overlay.profiles.target.default").into_owned(),
        ProfileTarget::Mode(mode) => text(lang, mode_key(mode)).into_owned(),
        ProfileTarget::RiftRole(role) => text(lang, "overlay.profiles.target.role")
            .replace("{role}", &text(lang, role_key(role))),
    }
}

/// Everything a seed from the stored document produces.
struct Seed {
    draft: EditorDraft,
    hidden: BTreeSet<String>,
    automatic: bool,
    rejected: bool,
    /// The effective layer carries the factory-default marker: panels
    /// without a placement ignore their legacy coordinates.
    factory: bool,
}

/// Seeds the editor from the stored document string for one target: the
/// effective layout of that target (inherited layers merged) becomes the
/// draft, its hidden set and the document's automatic switch. A defective
/// document seeds the inheriting draft and marks the editor rejected, so
/// Save stays disabled instead of overwriting what is stored.
fn seed_from(stored: Option<&str>, target: ProfileTarget) -> Seed {
    match OverlayProfiles::parse_stored(stored) {
        Ok(document) => {
            let effective = document.effective_for_target(target);
            let mut placements: BTreeMap<&'static str, PanelPlacement> = BTreeMap::new();
            for (id, placement) in &effective.placements {
                if let Some(known) = MOVABLE_PANEL_IDS
                    .iter()
                    .find(|known| **known == id.as_str())
                {
                    // Clone (not rebuilt) so unknown fields inside a known
                    // placement survive the editor round-trip.
                    placements.insert(known, placement.clone().with_scale(placement.scale));
                }
            }
            let order: Vec<&'static str> = effective
                .order
                .iter()
                .filter_map(|id| {
                    MOVABLE_PANEL_IDS
                        .iter()
                        .find(|known| **known == id.as_str())
                        .copied()
                })
                .collect();
            Seed {
                draft: EditorDraft::seeded(placements, &order),
                hidden: effective.hidden,
                automatic: document.automatic,
                rejected: false,
                factory: effective.factory,
            }
        }
        Err(_) => Seed {
            draft: EditorDraft::new(),
            hidden: BTreeSet::new(),
            automatic: false,
            rejected: true,
            factory: false,
        },
    }
}

/// The stored aggregate the editor reads at open and at save: the document
/// string of `overlayProfiles_v1` in the mirror.
fn stored_raw(state: &AppState) -> Option<String> {
    state.prefs().peek().get(PROFILES_KEY).map(str::to_owned)
}

/// The legacy saved positions (`overlayPanelPos_v1`) the preview resolves
/// panels without a placement from, exactly like the native shell.
fn legacy_positions(state: &AppState) -> Map<String, Value> {
    state
        .prefs()
        .peek()
        .get_json(PrefKeys::OVERLAY_PANEL_POS_V1)
        .unwrap_or_default()
}

/// Resolves every movable panel's standing position for one render pass:
/// the shared core decision (placement, then legacy position, anchor,
/// stack) in default order, with the running stack.
fn resolve_all(
    draft: &EditorDraft,
    saved: &Map<String, Value>,
    view: (f64, f64),
    factory: bool,
) -> BTreeMap<&'static str, (PanelPos, f64)> {
    let mut stack = PanelStack::new(view.0);
    let mut resolved = BTreeMap::new();
    for id in MOVABLE_PANEL_IDS {
        let (pos, scale) = resolve_panel_position_with_legacy(
            id,
            draft.placement(id),
            read_panel_pos(saved, id),
            panel_size(id),
            view,
            &mut stack,
            factory,
        );
        resolved.insert(id, (pos, scale));
    }
    resolved
}

fn layout_edits(
    seed: &EditorDraft,
    draft: &EditorDraft,
    seed_hidden: &BTreeSet<String>,
    hidden: &BTreeSet<String>,
) -> ProfileLayout {
    let mut edits = ProfileLayout::default();
    for (&id, placement) in draft.placements() {
        if seed.placements().get(id) != Some(placement) {
            edits
                .placements
                .get_or_insert_with(BTreeMap::new)
                .insert(id.to_owned(), placement.clone());
        }
    }
    if seed_hidden != hidden {
        edits.hidden = Some(hidden.clone());
    }
    if seed.order() != draft.order() {
        edits.order = Some(draft.order().iter().map(|id| id.to_string()).collect());
    }
    edits
}

/// The custom viewport size from its inputs, clamped to sane stage
/// bounds; an unparsable field falls back to the reference size.
fn custom_view(custom_w: &str, custom_h: &str) -> (f64, f64) {
    let width = custom_w
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map_or(1920.0, |value| value.clamp(320.0, 7680.0));
    let height = custom_h
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map_or(1080.0, |value| value.clamp(240.0, 4320.0));
    (width, height)
}

/// Whether two drafts carry the same content (placements and order);
/// selection and a running drag do not count as edits.
fn same_content(a: &EditorDraft, b: &EditorDraft) -> bool {
    a.placements() == b.placements() && a.order() == b.order()
}

/// The stage section of the overlay settings: the layout editor over the
/// profile document. Additive — the eleven cards and their disclosures
/// above stay exactly as they were.
#[component]
pub fn OverlayEditor(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    // The loadscreen card's disclosure, opened by the calibration
    // reference below (provided by the overlay panel).
    let mut disclosures = use_context::<Disclosures>();

    let initial_target = ProfileTarget::Default;
    let mut opened_from = use_signal(|| stored_raw(&state));
    let mut seed = use_signal(|| seed_from(opened_from.peek().as_deref(), initial_target));
    let mut draft = use_signal(|| seed.peek().draft.clone());
    let mut hidden = use_signal(|| seed.peek().hidden.clone());
    let mut automatic = use_signal(|| seed.peek().automatic);
    let mut rejected = use_signal(|| seed.peek().rejected);
    let mut target = use_signal(|| initial_target);
    let mut touched = use_signal(|| false);
    let mut saving = use_signal(|| false);
    let mut needs_refresh = use_signal(|| false);
    let mut status = use_signal(|| None::<&'static str>);
    let mut viewport = use_signal(|| 0usize);
    let mut custom_w = use_signal(|| "1920".to_owned());
    let mut custom_h = use_signal(|| "1080".to_owned());
    let mut scene = use_signal(|| 0usize);
    // The stage's measured CSS size (width, height), from its mount rect.
    let stage_size = use_signal(|| None::<(f64, f64)>);
    let mut stage_mounted = use_signal(|| None::<Rc<MountedData>>);
    let aram_mayhem = format!(
        "{} / {}",
        text(lang, "mode.aram"),
        text(lang, "mode.mayhem")
    );
    let mut drag_preview = use_signal(|| None::<PanelPlacement>);
    let mut scale_drag = use_signal(|| None::<ScaleDrag>);
    // The press/release order around the asynchronous fallback measure:
    // a press that measured late but was already released finishes at
    // its last seen point instead of dangling open (see onpointerdown).
    let mut press_seq = use_signal(|| 0u64);
    let mut release_seq = use_signal(|| 0u64);
    let mut last_pointer = use_signal(|| None::<(f64, f64)>);
    // The mounted elements focus moves through, by panel id.
    let mut panels_mounted = use_signal(BTreeMap::<&'static str, Rc<MountedData>>::new);
    let mut options_mounted = use_signal(BTreeMap::<&'static str, Rc<MountedData>>::new);
    let mut layer_drag = use_signal(|| None::<&'static str>);
    let factory = use_memo(move || seed.read().factory);
    let mut cancel_drag = move || {
        let next = *press_seq.peek() + 1;
        press_seq.set(next);
        release_seq.set(next);
        draft.write().cancel_drag();
        drag_preview.set(None);
        scale_drag.set(None);
        layer_drag.set(None);
    };
    let mut reseed = move |stored: Option<String>| {
        cancel_drag();
        let next = seed_from(stored.as_deref(), *target.peek());
        draft.set(next.draft.clone());
        hidden.set(next.hidden.clone());
        automatic.set(next.automatic);
        rejected.set(next.rejected);
        seed.set(next);
        opened_from.set(stored);
        touched.set(false);
    };
    // A target switch the user asked for while the draft is dirty: the
    // confirm bar decides before anything is reseeded.
    let mut pending_target = use_signal(|| None::<ProfileTarget>);

    // The storage snapshot may land after the first render: an untouched
    // editor seeds itself from it once the boot is ready.
    {
        let state = state.clone();
        use_effect(move || {
            if state.boot_ready() && !*touched.peek() {
                reseed(stored_raw(&state));
            }
        });
    }

    let subtab = use_memo({
        let prefs = state.prefs();
        move || crate::settings::saved_subtab(&prefs.read())
    });
    // The stage size follows the mount, every viewport change (the
    // aspect changes its height) and the stage becoming visible: the
    // mount measurement ran while the tab was still hidden (0×0), so
    // becoming the active Settings tab / Overlay subtab re-measures.
    // Pointer-down measures again either way (window resizes): before the
    // drag when no size is known, right after the drag starts otherwise.
    {
        let host = state.clone();
        use_effect(move || {
            let _ = viewport();
            let _ = custom_w();
            let _ = custom_h();
            if *host.active_tab.read() != companion_core::shell::TabId::Settings
                || *subtab.read() != crate::settings::SettingsSubtab::Overlay
            {
                return;
            }
            if let Some(data) = stage_mounted.peek().clone() {
                spawn(async move { measure_stage(data, stage_size).await });
            }
        });
    }

    // Native move mode owns the profile document while it runs: app saves
    // stay locked until it ends, so neither writer overwrites the other.
    let overlay = state.overlay.clone();
    let move_mode = use_memo(move || overlay.read(|model| model.control.move_on()));
    let move_mode_active = *move_mode.read();
    let can_write = bound && !*rejected.read() && !*saving.read() && !move_mode_active;
    let editable = move || bound && !*saving.peek() && !*rejected.peek() && !*move_mode.peek();
    let dirty = !same_content(&draft.read(), &seed.read().draft)
        || *hidden.read() != seed.read().hidden
        || *automatic.read() != seed.read().automatic;
    {
        let host = state.clone();
        use_effect(move || {
            let _ = host.active_tab.read();
            let _ = subtab.read();
            let _ = move_mode.read();
            let _ = viewport.read();
            let _ = custom_w.read();
            let _ = custom_h.read();
            cancel_drag();
        });
    }
    let visible = crate::data::tab_visible(&state)
        && *subtab.read() == crate::settings::SettingsSubtab::Overlay;
    if !visible {
        return rsx! {};
    }
    let view = if *viewport.read() == CUSTOM_VIEWPORT {
        custom_view(&custom_w.read(), &custom_h.read())
    } else {
        VIEWPORTS[*viewport.read()]
    };
    let saved = legacy_positions(&state);
    let mut resolved = resolve_all(&draft.read(), &saved, view, *factory.read());
    let preview_id = draft
        .read()
        .dragging()
        .or_else(|| scale_drag.read().as_ref().map(|drag| drag.id));
    if let (Some(id), Some(preview)) = (preview_id, drag_preview.read().as_ref()) {
        resolved.insert(
            id,
            (
                placement_position(preview.clone(), panel_size(id), view),
                preview.scale,
            ),
        );
    }
    let selected = draft.read().selected();
    let order: Vec<&'static str> = draft.read().order().to_vec();
    // The layer list shows the front panel first (the order reversed).
    let list_order: Vec<&'static str> = order.iter().rev().copied().collect();
    let hidden_now = hidden.read().clone();
    let selected_scale = selected.map_or(1.0, |id| resolved[id].1);

    // The "active: …" line: the stored document resolved against the last
    // accepted live snapshot (the draft session's), default layout outside
    // a game — never the browse-mode default.
    let stored_now = stored_raw(&state);
    let active_text = {
        let session = state.live.session.read();
        let context = match session.live() {
            Some(live) if state.in_game_peek() => LiveContextRef::from_live(live),
            _ => LiveContextRef {
                in_game: false,
                mode: "UNKNOWN".to_owned(),
                role: None,
                session_key: None,
                context_generation: None,
            },
        };
        let resolution = resolve_stored(stored_now.as_deref(), &context);
        if resolution.rejected_document {
            text(lang, "overlay.profiles.rejected").into_owned()
        } else {
            let active = resolution.active_target.unwrap_or(ProfileTarget::Default);
            text(lang, "overlay.profiles.active").replace("{target}", &target_label(lang, active))
        }
    };

    // Focus moves through the mounted elements (no script bridge).
    let focus_panel_el = move |id: &'static str| {
        if let Some(mounted) = panels_mounted.peek().get(id).cloned() {
            spawn(async move {
                let _ = mounted.set_focus(true).await;
            });
        }
    };
    let focus_option_el = move |id: &'static str| {
        if let Some(mounted) = options_mounted.peek().get(id).cloned() {
            spawn(async move {
                let _ = mounted.set_focus(true).await;
            });
        }
    };
    let status_text: String = match *status.read() {
        Some(key) => text(lang, key).into_owned(),
        None => String::new(),
    };
    let selected_scale_text = format!("×{selected_scale:.2}");

    let save_host = state.clone();
    let commit = Callback::new(move |reset: bool| {
        if !editable() {
            return;
        }
        cancel_drag();
        pending_target.set(None);
        // Retry only the failed read. A merge still requires a separate confirmation.
        if *needs_refresh.peek() {
            saving.set(true);
            let host = save_host.clone();
            spawn(async move {
                if host.refresh_storage_key(PROFILES_KEY).await {
                    needs_refresh.set(false);
                    opened_from.set(stored_raw(&host));
                    status.set(Some("overlay.editor.conflict"));
                } else {
                    status.set(Some("overlay.editor.refreshFailed"));
                }
                saving.set(false);
            });
            return;
        }
        let stored = stored_raw(&save_host);
        let current_target = *target.peek();
        let mutation = if reset {
            reset_layout(
                stored.as_deref(),
                opened_from.peek().as_deref(),
                current_target,
            )
        } else {
            let original = seed.peek();
            let edits = layout_edits(
                &original.draft,
                &draft.peek(),
                &original.hidden,
                &hidden.peek(),
            );
            let switch = (*automatic.peek() != original.automatic).then_some(*automatic.peek());
            apply_target_edit(
                stored.as_deref(),
                opened_from.peek().as_deref(),
                current_target,
                edits,
                switch,
            )
        };
        match mutation {
            Ok(ProfileMutation::Changed { raw, .. }) => {
                saving.set(true);
                let ticket = save_host.store_set_expected(PROFILES_KEY, &raw, stored);
                let host = save_host.clone();
                spawn(async move {
                    match ticket.await {
                        Err(WriteError::RefreshFailed) => {
                            needs_refresh.set(true);
                            status.set(Some("overlay.editor.refreshFailed"));
                        }
                        Err(WriteError::Conflict) => {
                            opened_from.set(stored_raw(&host));
                            status.set(Some("overlay.editor.conflict"));
                        }
                        Err(WriteError::Failed) => status.set(Some("overlay.editor.saveFailed")),
                        Ok(()) => {
                            // Acknowledge only what went over the wire, never a later draft.
                            reseed(Some(raw));
                            status.set(Some("overlay.editor.saved"));
                        }
                    }
                    saving.set(false);
                });
            }
            Ok(ProfileMutation::NoOp { .. }) => {
                reseed(stored);
                status.set(Some("overlay.editor.unchanged"));
            }
            Err(ProfileEditError::TargetConflict { .. }) => {
                opened_from.set(stored);
                status.set(Some("overlay.editor.conflict"));
            }
            Err(_) => {
                rejected.set(true);
                status.set(Some("overlay.editor.rejected"));
            }
        }
    });

    let stage_state = state.clone();
    let switch_host = state.clone();
    let cancel_host = state.clone();
    let on_cancel = move |_| {
        if !editable() {
            return;
        }
        pending_target.set(None);
        reseed(stored_raw(&cancel_host));
        status.set(None);
    };

    rsx! {
        section { class: "card overlay-editor", id: "overlay-editor-card",
            // Escape anywhere in the editor cancels a running drag (a
            // stage pointer-down never focused a panel) and returns
            // focus to the selected layer-list option.
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    cancel_drag();
                    let peeked = draft.peek();
                    let chosen = peeked
                        .selected()
                        .or_else(|| peeked.order().last().copied());
                    if let Some(id) = chosen {
                        focus_option_el(id);
                    }
                }
            },
            h2 { "data-i18n": "overlay.editor.title", {text(lang, "overlay.editor.title").into_owned()} }
            p { class: "settings-hint", "data-i18n": "overlay.editor.intro",
                {text(lang, "overlay.editor.intro").into_owned()}
            }
            div { class: "overlay-editor-controls",
                div { class: "overlay-editor-field",
                    label { r#for: "overlay-editor-target", "data-i18n": "overlay.editor.target",
                        {text(lang, "overlay.editor.target").into_owned()}
                    }
                    select {
                        id: "overlay-editor-target",
                        class: "lang-select",
                        value: "{target_value(*target.read())}",
                        disabled: !can_write,
                        onchange: move |event| {
                            if !editable() { return; }
                            cancel_drag();
                            let value = event.value();
                            if let Some(next) = ProfileTarget::ALL
                                .into_iter()
                                .find(|candidate| target_value(*candidate) == value)
                            {
                                if next == *target.peek() {
                                    return;
                                }
                                if dirty {
                                    // Ask first: a dirty draft is never
                                    // silently reseeded away.
                                    pending_target.set(Some(next));
                                    return;
                                }
                                pending_target.set(None);
                                target.set(next);
                                touched.set(false);
                                status.set(None);
                                reseed(stored_raw(&state));
                            }
                        },
                        for candidate in ProfileTarget::ALL {
                            option { value: "{target_value(candidate)}", "{target_label(lang, candidate)}" }
                        }
                    }
                }
                div { class: "overlay-editor-field",
                    label { class: "switch-row", r#for: "overlay-editor-automatic",
                        input {
                            r#type: "checkbox",
                            role: "switch",
                            id: "overlay-editor-automatic",
                            checked: *automatic.read(),
                            disabled: !can_write,
                            onchange: move |event| {
                                if !editable() { return; }
                                automatic.set(event.checked());
                                touched.set(true);
                            },
                        }
                        span { "data-i18n": "overlay.editor.automatic",
                            {text(lang, "overlay.editor.automatic").into_owned()}
                        }
                    }
                    p { class: "settings-hint", id: "overlay-editor-automatic-hint", "data-i18n": "overlay.editor.automaticHint",
                        {text(lang, "overlay.editor.automaticHint").into_owned()}
                    }
                }
                div { class: "overlay-editor-field",
                    label { r#for: "overlay-editor-viewport", "data-i18n": "overlay.editor.viewport",
                        {text(lang, "overlay.editor.viewport").into_owned()}
                    }
                    select {
                        id: "overlay-editor-viewport",
                        class: "lang-select",
                        value: "{viewport.read()}",
                        disabled: !can_write,
                        onchange: move |event| {
                            if !editable() { return; }
                            if let Ok(index) = event.value().parse::<usize>() {
                                if index < VIEWPORTS.len() {
                                    viewport.set(index);
                                }
                            }
                        },
                        for (index, key) in VIEWPORT_KEYS.iter().enumerate() {
                            option { value: "{index}", "{text(lang, key).into_owned()}" }
                        }
                    }
                    if *viewport.read() == CUSTOM_VIEWPORT {
                        div { class: "overlay-editor-custom-size",
                            input {
                                r#type: "number",
                                id: "overlay-editor-custom-width",
                                aria_label: text(lang, "overlay.editor.customWidth").into_owned(),
                                min: "320",
                                max: "7680",
                                step: "1",
                                value: "{custom_w.read()}",
                                disabled: !can_write,
                                oninput: move |event| { if editable() { custom_w.set(event.value()); } },
                            }
                            span { aria_hidden: "true", "×" }
                            input {
                                r#type: "number",
                                id: "overlay-editor-custom-height",
                                aria_label: text(lang, "overlay.editor.customHeight").into_owned(),
                                min: "240",
                                max: "4320",
                                step: "1",
                                value: "{custom_h.read()}",
                                disabled: !can_write,
                                oninput: move |event| { if editable() { custom_h.set(event.value()); } },
                            }
                        }
                    }
                }
                div { class: "overlay-editor-field",
                    label { r#for: "overlay-editor-scene", "data-i18n": "overlay.editor.scene",
                        {text(lang, "overlay.editor.scene").into_owned()}
                    }
                    select {
                        id: "overlay-editor-scene",
                        class: "lang-select",
                        value: "{scene.read()}",
                        disabled: !can_write,
                        onchange: move |event| {
                            if !editable() { return; }
                            if let Ok(index) = event.value().parse::<usize>() {
                                if index < SCENE_KEYS.len() {
                                    scene.set(index);
                                }
                            }
                        },
                        for (index, key) in SCENE_KEYS.iter().enumerate() {
                            option { value: "{index}",
                                if index == 1 {
                                    "{aram_mayhem}"
                                } else {
                                    "{text(lang, key).into_owned()}"
                                }
                            }
                        }
                    }
                }
                div { class: "overlay-editor-field",
                    span { class: "overlay-editor-subtitle", "data-i18n": "overlay.editor.calibration",
                        {text(lang, "overlay.editor.calibration").into_owned()}
                    }
                    a {
                        href: "#ls-calibration-on",
                        id: "overlay-editor-calibration",
                        class: "btn secondary mini",
                        onclick: move |_| {
                            // Open the loadscreen card's details, where
                            // the calibration controls live; the anchor
                            // itself scrolls there (no script bridge).
                            let mut flags = disclosures.0.write();
                            if let Some(flag) = flags.get_mut(LOADSCREEN) {
                                *flag = true;
                            }
                        },
                        {text(lang, "overlay.editor.calibration").into_owned()}
                    }
                }
            }
            if pending_target.read().is_some() {
                div { class: "overlay-editor-discard", id: "overlay-editor-discard",
                    p { class: "settings-hint", role: "alert", "data-i18n": "overlay.editor.discardPrompt",
                        {text(lang, "overlay.editor.discardPrompt").into_owned()}
                    }
                    div { class: "btn-row",
                        button {
                            r#type: "button",
                            class: "btn secondary mini",
                            id: "overlay-editor-discard-confirm",
                            disabled: !can_write,
                            "data-i18n": "overlay.editor.discardConfirm",
                            onclick: move |_| {
                                if !editable() { return; }
                                let pending = *pending_target.peek();
                                if let Some(next) = pending {
                                    pending_target.set(None);
                                    target.set(next);
                                    touched.set(false);
                                    status.set(None);
                                    reseed(stored_raw(&switch_host));
                                }
                            },
                            {text(lang, "overlay.editor.discardConfirm").into_owned()}
                        }
                        button {
                            r#type: "button",
                            class: "btn secondary mini",
                            id: "overlay-editor-discard-keep",
                            disabled: !can_write,
                            "data-i18n": "overlay.editor.discardKeep",
                            onclick: move |_| { if editable() { pending_target.set(None); } },
                            {text(lang, "overlay.editor.discardKeep").into_owned()}
                        }
                    }
                }
            }
            if move_mode_active {
                p { class: "settings-hint", id: "overlay-editor-move-locked", "data-i18n": "overlay.editor.moveModeLocked",
                    {text(lang, "overlay.editor.moveModeLocked").into_owned()}
                }
            }
            p { class: "settings-hint overlay-editor-active", id: "overlay-editor-active", role: "status",
                "{active_text}"
            }
            if *rejected.read() {
                p { class: "settings-hint", id: "overlay-editor-rejected", "data-i18n": "overlay.editor.rejected",
                    {text(lang, "overlay.editor.rejected").into_owned()}
                }
            }
            div {
                class: format!("overlay-editor-stage {}", SCENE_CLASSES[*scene.read()]),
                id: "overlay-editor-stage",
                role: "group",
                tabindex: "-1",
                aria_label: text(lang, "overlay.editor.stage").into_owned(),
                aria_describedby: "overlay-editor-keys-hint",
                style: "aspect-ratio: {0} / {1};".replace("{0}", &view.0.to_string()).replace("{1}", &view.1.to_string()),
                onmounted: move |event| {
                    let data = event.data();
                    stage_mounted.set(Some(data.clone()));
                    spawn(async move { measure_stage(data, stage_size).await });
                },
                onpointerdown: move |event| {
                    if !editable() { return; }
                    cancel_drag();
                    let mut draft = draft;
                    let mut touched = touched;
                    let mut status = status;
                    let pointer = event.element_coordinates();
                    let my_press = *press_seq.peek() + 1;
                    press_seq.set(my_press);
                    last_pointer.set(Some((pointer.x, pointer.y)));
                    // Fast path: a usable size is already stored (the
                    // visibility effect keeps it current), so the drag
                    // begins synchronously with this press — awaiting a
                    // fresh measure first would let a quick press, move
                    // and release all finish before the drag ever starts.
                    if let Some(size) = usable_stage_size(*stage_size.peek()) {
                        begin_drag_at(
                            size,
                            view,
                            pointer.x,
                            pointer.y,
                            &stage_state,
                            &mut draft,
                            factory,
                            &mut touched,
                            &mut status,
                        );
                        // A window resize changes the stage without any of the
                        // effect's inputs changing, so the stored size can be
                        // stale here: refresh it while the drag runs, and the
                        // moves (which read the size on every event) follow.
                        if let Some(data) = stage_mounted.peek().clone() {
                            spawn(async move { measure_stage(data, stage_size).await });
                        }
                        return;
                    }
                    // Fallback for the never-measured stage (mounted
                    // hidden, no visibility measure yet): measure, then
                    // begin — and if the pointer already released while
                    // measuring, finish at its last seen point at once.
                    let host = stage_state.clone();
                    let data = stage_mounted.peek().clone();
                    spawn(async move {
                        if let Some(data) = data {
                            measure_stage(data, stage_size).await;
                        }
                        if !editable() || *press_seq.peek() != my_press { return; }
                        let Some(size) = usable_stage_size(*stage_size.peek()) else { return };
                        begin_drag_at(
                            size,
                            view,
                            pointer.x,
                            pointer.y,
                            &host,
                            &mut draft,
                            factory,
                            &mut touched,
                            &mut status,
                        );
                        if *release_seq.peek() == my_press
                            && draft.peek().dragging().is_some()
                        {
                            let end = match *last_pointer.peek() {
                                Some(point) => point,
                                None => (pointer.x, pointer.y),
                            };
                            if let Some(point) = stage_point(size, view, end.0, end.1) {
                                let mut current = draft.write();
                                if let Some(id) = current.dragging() {
                                    current.finish_drag(point, panel_size(id), view);
                                }
                                drop(current);
                                drag_preview.set(None);
                                touched.set(true);
                            }
                        }
                    });
                },
                onpointermove: move |event| {
                    if !editable() { return; }
                    let pointer = event.element_coordinates();
                    let scaling = *scale_drag.peek();
                    let active = draft.peek().is_dragging() || scaling.is_some();
                    if lost_pointer_cancels(active, event.held_buttons().is_empty()) {
                        cancel_drag();
                        return;
                    }
                    let Some(size) = usable_stage_size(*stage_size.peek()) else { return };
                    if let Some(drag) = scaling {
                        drag_preview.set(Some(drag.preview(&draft.peek(), event.client_coordinates().x, size.0, view)));
                    } else if let Some(point) = stage_point(size, view, pointer.x, pointer.y) {
                        let current = draft.peek();
                        let Some(id) = current.dragging() else { return };
                        drag_preview.set(current.drag_placement(point, panel_size(id), view));
                    }
                },
                onpointerleave: move |_| {
                    if draft.peek().is_dragging() || scale_drag.peek().is_some() || *press_seq.peek() != *release_seq.peek() {
                        cancel_drag();
                    }
                },
                onpointerup: move |event| {
                    if !editable() { return; }
                    release_seq.set(*press_seq.peek());
                    let pointer = event.element_coordinates();
                    last_pointer.set(Some((pointer.x, pointer.y)));
                    let Some(size) = usable_stage_size(*stage_size.peek()) else { return };
                    let scaling = *scale_drag.peek();
                    if let Some(drag) = scaling {
                        let preview = drag.preview(&draft.peek(), event.client_coordinates().x, size.0, view);
                        if commit_scale_drag(&mut draft.write(), drag, preview, view) {
                            touched.set(true);
                        }
                        scale_drag.set(None);
                    } else if let Some(point) = stage_point(size, view, pointer.x, pointer.y) {
                        let mut current = draft.write();
                        let Some(id) = current.dragging() else { return };
                        current.finish_drag(point, panel_size(id), view);
                        touched.set(true);
                    }
                    drag_preview.set(None);
                },
                onpointercancel: move |_| cancel_drag(),
                // The fixed (never movable) layers as labelled outlines
                // at their HUD areas — reference only, bound to their
                // module switch like the panels' visibility.
                for (module_id, ref_style) in FIXED_REFS {
                    {
                        let title_key = VISUAL_MODULES
                            .iter()
                            .find(|module| module.id == module_id)
                            .map(|module| module.title_key)
                            .unwrap_or("overlay.panel.itemdiff");
                        let module_hidden = hidden_now.contains(module_id);
                        rsx! {
                            div {
                                key: "fixed-{module_id}",
                                class: if module_hidden {
                                    "overlay-editor-fixed-layer is-hidden"
                                } else {
                                    "overlay-editor-fixed-layer"
                                },
                                aria_hidden: "true",
                                style: "{ref_style}",
                                span { class: "overlay-editor-panel-name", "{text(lang, title_key).into_owned()}" }
                            }
                        }
                    }
                }
                for (index, &id) in order.iter().enumerate() {
                    {
                        let (shown_pos, shown_scale) = resolved[id];
                        let (w, h) = panel_size(id);
                        let scale_text = format!("×{:.2}", shown_scale);
                        let saved_for_keys = saved.clone();
                        let factory_now = *factory.read();
                        let module_hidden = VISUAL_MODULES
                            .iter()
                            .find(|module| module.movable_panel == Some(id))
                            .is_some_and(|module| hidden_now.contains(module.id));
                        let is_selected = selected == Some(id);
                        let roving = if selected.is_some() { is_selected } else { index == 0 };
                        rsx! {
                            // The positioning wrapper is not interactive:
                            // the panel button and its scale handle are
                            // siblings inside it, never nested (axe
                            // nested-interactive).
                            div {
                                key: "{id}",
                                class: "overlay-editor-panel-wrap",
                                style: panel_style(shown_pos, shown_scale, (w, h), view, index),
                                div {
                                    id: "overlay-editor-panel-{id}",
                                    class: if is_selected {
                                        if module_hidden { "overlay-editor-panel selected is-hidden" } else { "overlay-editor-panel selected" }
                                    } else if module_hidden {
                                        "overlay-editor-panel is-hidden"
                                    } else {
                                        "overlay-editor-panel"
                                    },
                                    role: "button",
                                    tabindex: if roving { "0" } else { "-1" },
                                    aria_label: text(lang, "overlay.editor.stagePanel").replace("{panel}", &panel_name(lang, id)),
                                    aria_describedby: "overlay-editor-keys-hint",
                                    onmounted: move |event| {
                                        let data = event.data();
                                        panels_mounted.write().insert(id, data);
                                    },
                                    onfocus: move |_| {
                                        draft.write().select(id);
                                    },
                                    onkeydown: move |event| {
                                        if !editable() || draft.peek().is_dragging() || scale_drag.peek().is_some() { return; }
                                        if nudge_panel(event, &mut draft, &saved_for_keys, view, factory_now, id) {
                                            touched.set(true);
                                            status.set(None);
                                        }
                                    },
                                    span { class: "overlay-editor-panel-name", "{panel_name(lang, id)}" }
                                    span { class: "overlay-editor-panel-scale", "{scale_text}" }
                                }
                                div {
                                    class: "overlay-editor-scale-handle",
                                    id: "overlay-editor-scale-handle-{id}",
                                    role: "button",
                                    tabindex: "-1",
                                    aria_label: text(lang, "overlay.editor.scaleHandle").replace("{panel}", &panel_name(lang, id)),
                                    onpointerdown: move |event| {
                                        event.stop_propagation();
                                        if !editable() { return; }
                                        cancel_drag();
                                        draft.write().select(id);
                                        scale_drag.set(Some(ScaleDrag {
                                            id,
                                            start_x: event.client_coordinates().x,
                                            start_scale: shown_scale,
                                            start_pos: shown_pos,
                                        }));
                                        status.set(None);
                                    },
                                }
                            }
                        }
                    }
                }
                // While a drag runs (panel move or scale handle), this
                // editor-bounded surface over the whole stage receives
                // the move/up events — no pointer capture needed.
                if draft.read().dragging().is_some() || scale_drag.read().is_some() {
                    div {
                        class: "overlay-editor-drag-surface",
                        id: "overlay-editor-drag-surface",
                        onpointermove: move |event| {
                            if !editable() { return; }
                            let pointer = event.element_coordinates();
                            let scaling = *scale_drag.peek();
                            let active = draft.peek().is_dragging() || scaling.is_some();
                            if lost_pointer_cancels(active, event.held_buttons().is_empty()) {
                                cancel_drag();
                                return;
                            }
                            let Some(size) = usable_stage_size(*stage_size.peek()) else { return };
                            if let Some(drag) = scaling {
                                drag_preview.set(Some(drag.preview(&draft.peek(), event.client_coordinates().x, size.0, view)));
                            } else if let Some(point) = stage_point(size, view, pointer.x, pointer.y) {
                                let current = draft.peek();
                                let Some(id) = current.dragging() else { return };
                                drag_preview.set(current.drag_placement(point, panel_size(id), view));
                            }
                        },
                        onpointerup: move |event| {
                            if !editable() { return; }
                            release_seq.set(*press_seq.peek());
                            let pointer = event.element_coordinates();
                            let Some(size) = usable_stage_size(*stage_size.peek()) else { return };
                            let scale = *scale_drag.peek();
                            if let Some(drag) = scale {
                                let preview = drag.preview(&draft.peek(), event.client_coordinates().x, size.0, view);
                                if commit_scale_drag(&mut draft.write(), drag, preview, view) {
                                    touched.set(true);
                                }
                                scale_drag.set(None);
                            } else if let Some(point) = stage_point(size, view, pointer.x, pointer.y) {
                                let mut current = draft.write();
                                let Some(id) = current.dragging() else { return };
                                current.finish_drag(point, panel_size(id), view);
                                touched.set(true);
                            }
                            drag_preview.set(None);
                        },
                        onpointercancel: move |_| cancel_drag(),
                        onpointerleave: move |_| {
                            if draft.peek().is_dragging() || scale_drag.peek().is_some() {
                                cancel_drag();
                            }
                        },
                    }
                }
            }
            p { class: "settings-hint", id: "overlay-editor-keys-hint", "data-i18n": "overlay.editor.keysHint",
                {text(lang, "overlay.editor.keysHint").into_owned()}
            }
            p { class: "settings-hint", id: "overlay-editor-fixed-hint", "data-i18n": "overlay.editor.fixedHint",
                {text(lang, "overlay.editor.fixedHint").into_owned()}
            }
            div { class: "overlay-editor-lower",
                div { class: "overlay-editor-layers",
                    p { class: "overlay-editor-subtitle", "data-i18n": "overlay.editor.layers",
                        {text(lang, "overlay.editor.layers").into_owned()}
                    }
                    div {
                        class: "overlay-editor-layer-list",
                        id: "overlay-editor-layers",
                        role: "listbox",
                        aria_label: text(lang, "overlay.editor.layers").into_owned(),
                        aria_describedby: "overlay-editor-list-hint",
                        for (position, &id) in list_order.iter().enumerate() {
                            {
                                let is_selected = selected == Some(id);
                                let roving = if selected.is_some() {
                                    is_selected
                                } else {
                                    position == 0
                                };
                                let list_neighbors = list_order.clone();
                                rsx! {
                                    div {
                                        key: "{id}",
                                        id: "overlay-editor-option-{id}",
                                        class: if is_selected { "overlay-editor-layer selected" } else { "overlay-editor-layer" },
                                        role: "option",
                                        tabindex: if roving { "0" } else { "-1" },
                                        aria_selected: "{is_selected}",
                                        aria_label: panel_name(lang, id),
                                        draggable: if can_write { "true" } else { "false" },
                                        ondragstart: move |event| {
                                            if !editable() { event.prevent_default(); return; }
                                            layer_drag.set(Some(id));
                                        },
                                        ondragend: move |_| layer_drag.set(None),
                                        ondragover: move |event| {
                                            if editable() && layer_drag.peek().is_some() {
                                                event.prevent_default();
                                            }
                                        },
                                        ondrop: move |event| {
                                            event.prevent_default();
                                            let from = layer_drag.write().take();
                                            if !editable() { return; }
                                            if let Some(from) = from {
                                                if move_layer(&mut draft.write(), from, id) {
                                                    touched.set(true);
                                                    status.set(None);
                                                    focus_option_el(from);
                                                }
                                            }
                                        },
                                        onmounted: move |event| {
                                            let data = event.data();
                                            options_mounted.write().insert(id, data);
                                        },
                                        onclick: move |_| {
                                            draft.write().select(id);
                                        },
                                        onfocus: move |_| {
                                            draft.write().select(id);
                                        },
                                        onkeydown: move |event| {
                                            let key = event.key();
                                            if key == Key::Enter {
                                                event.prevent_default();
                                                draft.write().select(id);
                                                focus_panel_el(id);
                                                return;
                                            }
                                            if key != Key::ArrowDown && key != Key::ArrowUp {
                                                return;
                                            }
                                            event.prevent_default();
                                            let at = list_neighbors
                                                .iter()
                                                .position(|known| *known == id)
                                                .unwrap_or(0);
                                            let step: isize = if key == Key::ArrowDown { 1 } else { -1 };
                                            let neighbor = (at as isize + step).clamp(
                                                0,
                                                list_neighbors.len().saturating_sub(1) as isize,
                                            ) as usize;
                                            let target_id = list_neighbors[neighbor];
                                            if event.modifiers().contains(Modifiers::CONTROL) {
                                                if !editable() { return; }
                                                // Keyboard reorder: Ctrl +
                                                // arrows step the panel in
                                                // the list (and the draft).
                                                let mut current = draft.write();
                                                if key == Key::ArrowDown {
                                                    current.send_backward(id);
                                                } else {
                                                    current.bring_forward(id);
                                                }
                                                current.select(id);
                                                drop(current);
                                                touched.set(true);
                                                focus_option_el(id);
                                            } else {
                                                draft.write().select(target_id);
                                                focus_option_el(target_id);
                                            }
                                        },
                                        "{panel_name(lang, id)}"
                                    }
                                }
                            }
                        }
                    }
                    p { class: "settings-hint", id: "overlay-editor-list-hint", "data-i18n": "overlay.editor.listHint",
                        {text(lang, "overlay.editor.listHint").into_owned()}
                    }
                    div { class: "btn-row",
                        button {
                            r#type: "button",
                            class: "mini",
                            disabled: !can_write || selected.is_none(),
                            "data-i18n": "overlay.editor.bringForward",
                            onclick: move |_| {
                                if !editable() { return; }
                                let chosen = draft.peek().selected();
                                if let Some(id) = chosen {
                                    if draft.write().bring_forward(id) {
                                        touched.set(true);
                                    }
                                }
                            },
                            {text(lang, "overlay.editor.bringForward").into_owned()}
                        }
                        button {
                            r#type: "button",
                            class: "mini",
                            disabled: !can_write || selected.is_none(),
                            "data-i18n": "overlay.editor.sendBackward",
                            onclick: move |_| {
                                if !editable() { return; }
                                let chosen = draft.peek().selected();
                                if let Some(id) = chosen {
                                    if draft.write().send_backward(id) {
                                        touched.set(true);
                                    }
                                }
                            },
                            {text(lang, "overlay.editor.sendBackward").into_owned()}
                        }
                    }
                }
                div { class: "overlay-editor-side",
                    match selected {
                        Some(id) => rsx! {
                            div { class: "overlay-editor-field",
                                label { r#for: "overlay-editor-scale", "data-i18n": "overlay.editor.scale",
                                    {text(lang, "overlay.editor.scale").replace("{panel}", &panel_name(lang, id))}
                                }
                                input {
                                    r#type: "range",
                                    id: "overlay-editor-scale",
                                    min: "0.75",
                                    max: "1.5",
                                    step: "0.05",
                                    value: format!("{selected_scale:.2}"),
                                    disabled: !can_write,
                                    oninput: move |event| {
                                        if !editable() { return; }
                                        if let Ok(value) = event.value().parse::<f64>() {
                                            let (pos, scale) = resolved[id];
                                            if draft.write().set_scale(id, value, pos, panel_size(id), view, scale) {
                                                touched.set(true);
                                            }
                                        }
                                    },
                                }
                                span { class: "overlay-editor-scale-value", id: "overlay-editor-scale-value", "{selected_scale_text}" }
                            }
                        },
                        None => rsx! {
                            div { class: "overlay-editor-field",
                                // The label stays visible and linked even
                                // with nothing selected (axe label rule):
                                // a disabled slider still needs its name.
                                label { r#for: "overlay-editor-scale", "data-i18n": "overlay.editor.scaleGeneric",
                                    {text(lang, "overlay.editor.scaleGeneric").into_owned()}
                                }
                                input {
                                    r#type: "range",
                                    id: "overlay-editor-scale",
                                    min: "0.75",
                                    max: "1.5",
                                    step: "0.05",
                                    value: "1.00",
                                    disabled: true,
                                }
                                span { class: "overlay-editor-scale-value", id: "overlay-editor-scale-value", "×1.00" }
                            }
                        },
                    }
                    fieldset { class: "overlay-editor-modules",
                        legend { "data-i18n": "overlay.editor.hiddenHeading",
                            {text(lang, "overlay.editor.hiddenHeading").into_owned()}
                        }
                        p { class: "settings-hint", "data-i18n": "overlay.editor.hiddenHint",
                            {text(lang, "overlay.editor.hiddenHint").into_owned()}
                        }
                        for module in VISUAL_MODULES {
                            label { class: "overlay-editor-module", r#for: "overlay-editor-module-{module.id}",
                                input {
                                    r#type: "checkbox",
                                    id: "overlay-editor-module-{module.id}",
                                    checked: !hidden_now.contains(module.id),
                                    disabled: !can_write,
                                    onchange: move |event| {
                                        if !editable() { return; }
                                        let mut set = hidden.peek().clone();
                                        if event.checked() {
                                            set.remove(module.id);
                                        } else {
                                            set.insert(module.id.to_owned());
                                        }
                                        hidden.set(set);
                                        touched.set(true);
                                    },
                                }
                                span { "{text(lang, module.title_key).into_owned()}" }
                            }
                        }
                    }
                }
            }
            div { class: "btn-row overlay-editor-actions",
                button {
                    r#type: "button",
                    class: "btn primary",
                    id: "overlay-editor-save",
                    disabled: !can_write,
                    "data-i18n": "overlay.editor.save",
                    onclick: move |_| commit.call(false),
                    {text(lang, "overlay.editor.save").into_owned()}
                }
                button {
                    r#type: "button",
                    class: "btn secondary",
                    id: "overlay-editor-reset",
                    disabled: !can_write,
                    "data-i18n": "overlay.editor.reset",
                    onclick: move |_| commit.call(true),
                    {text(lang, "overlay.editor.reset").into_owned()}
                }
                button {
                    r#type: "button",
                    class: "btn secondary",
                    id: "overlay-editor-cancel",
                    disabled: !can_write,
                    "data-i18n": "overlay.editor.cancel",
                    onclick: on_cancel,
                    {text(lang, "overlay.editor.cancel").into_owned()}
                }
            }
            p {
                class: "settings-hint overlay-editor-status",
                id: "overlay-editor-status",
                role: "status",
                aria_live: "polite",
                "{status_text}"
            }
        }
    }
}

/// The select value of a target: `default` or its `byContext` key.
fn target_value(target: ProfileTarget) -> &'static str {
    match target {
        ProfileTarget::Default => "default",
        ProfileTarget::Mode(_) | ProfileTarget::RiftRole(_) => {
            target.key().expect("non-default targets have keys")
        }
    }
}

fn reset_layout(
    stored: Option<&str>,
    opened: Option<&str>,
    target: ProfileTarget,
) -> Result<ProfileMutation, ProfileEditError> {
    if OverlayProfiles::parse_stored(stored)?.layer(target)
        != OverlayProfiles::parse_stored(opened)?.layer(target)
    {
        return Err(ProfileEditError::TargetConflict { target });
    }
    if target == ProfileTarget::Default {
        reset_target_to_factory(stored, target)
    } else {
        remove_target(stored, target)
    }
}

/// Measures the stage from its mounted element into `stage_size`. A
/// hidden stage measures 0×0: that reading is discarded, never stored,
/// so a stale zero can never poison the pointer math (the stage is
/// mounted while its tab is still hidden, and measured again on show
/// and on every pointer-down).
async fn measure_stage(data: Rc<MountedData>, mut stage_size: Signal<Option<(f64, f64)>>) {
    if let Ok(rect) = data.get_client_rect().await {
        if rect.size.width > 0.0 && rect.size.height > 0.0 {
            stage_size.set(Some((rect.size.width, rect.size.height)));
        }
    }
}

/// The stored stage size, usable only when it was really measured.
fn usable_stage_size(size: Option<(f64, f64)>) -> Option<(f64, f64)> {
    size.filter(|size| size.0 > 0.0 && size.1 > 0.0)
}

/// Whether a pointer move proves the pointer was lost: a drag is active
/// but no button is held any more (released outside the stage, where no
/// pointerup can reach the editor). Only then is the drag abandoned.
fn lost_pointer_cancels(drag_active: bool, held_buttons_empty: bool) -> bool {
    drag_active && held_buttons_empty
}

/// Hit-tests a stage press and begins the drag on the frontmost panel
/// under it. Runs synchronously on the stored size when there is one
/// (the visibility effect keeps it current) — the asynchronous measure
/// fallback in `onpointerdown` is only for the never-measured stage,
/// and a drag that starts after its pointerup would commit nothing.
#[allow(clippy::too_many_arguments)]
fn begin_drag_at(
    size: (f64, f64),
    view: (f64, f64),
    element_x: f64,
    element_y: f64,
    host: &AppState,
    draft: &mut Signal<EditorDraft>,
    factory: Memo<bool>,
    touched: &mut Signal<bool>,
    status: &mut Signal<Option<&'static str>>,
) {
    let Some(point) = stage_point(size, view, element_x, element_y) else {
        return;
    };
    let saved = legacy_positions(host);
    let mut hit: Option<(&'static str, PanelPos)> = None;
    {
        let current = draft.peek();
        let resolved_now = resolve_all(&current, &saved, view, *factory.peek());
        for id in current.order().iter().rev() {
            let (pos, scale) = resolved_now[id];
            let (w, h) = panel_size(id);
            let (scaled_w, scaled_h) = (w * scale, h * scale);
            if point.0 >= pos.x
                && point.0 < pos.x + scaled_w
                && point.1 >= pos.y
                && point.1 < pos.y + scaled_h
            {
                hit = Some((*id, pos));
                break;
            }
        }
    }
    if let Some((id, pos)) = hit {
        draft.write().begin_drag(id, pos, point);
        touched.set(true);
        status.set(None);
    }
}

/// Converts a stage-relative element point (CSS pixels) to logical
/// viewport coordinates over the measured stage size; `None` for a
/// degenerate measure.
fn stage_point(
    size: (f64, f64),
    view: (f64, f64),
    element_x: f64,
    element_y: f64,
) -> Option<(f64, f64)> {
    if size.0 <= 0.0 || size.1 <= 0.0 {
        return None;
    }
    Some((element_x * view.0 / size.0, element_y * view.1 / size.1))
}

/// The inline placement style of one stage panel, in stage percentages.
fn panel_style(
    pos: PanelPos,
    scale: f64,
    size: (f64, f64),
    view: (f64, f64),
    index: usize,
) -> String {
    format!(
        "left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%;z-index:{};",
        pos.x / view.0 * 100.0,
        pos.y / view.1 * 100.0,
        size.0 * scale / view.0 * 100.0,
        size.1 * scale / view.1 * 100.0,
        index + 1,
    )
}

fn move_layer(draft: &mut EditorDraft, from: &'static str, to: &str) -> bool {
    let Some(start) = draft.order().iter().position(|&id| id == from) else {
        return false;
    };
    let Some(end) = draft.order().iter().position(|&id| id == to) else {
        return false;
    };
    for _ in start..end {
        draft.bring_forward(from);
    }
    for _ in end..start {
        draft.send_backward(from);
    }
    draft.select(from);
    start != end
}

/// Arrow-key nudge of the focused panel: 8 logical pixels, 1 with Shift.
/// The panel's standing position is resolved at its current scale first,
/// so the nudge lands exactly where the draft arithmetic puts it.
fn nudge_panel(
    event: KeyboardEvent,
    draft: &mut Signal<EditorDraft>,
    saved: &Map<String, Value>,
    view: (f64, f64),
    factory: bool,
    id: &'static str,
) -> bool {
    let step = if event.modifiers().shift() { 1.0 } else { 8.0 };
    let delta = match event.key() {
        Key::ArrowLeft => (-step, 0.0),
        Key::ArrowRight => (step, 0.0),
        Key::ArrowUp => (0.0, -step),
        Key::ArrowDown => (0.0, step),
        _ => return false,
    };
    event.prevent_default();
    let (pos, scale) = resolve_all(&draft.peek(), saved, view, factory)[id];
    draft
        .write()
        .nudge(id, delta, pos, panel_size(id), view, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_only_wards_leaves_skills_hidden_and_order_inherited() {
        let target = ProfileTarget::RiftRole("ADC");
        let raw = r#"{"defaultLayout":{"hidden":["wards"],"order":["skills"],"placements":{"skills":{"u":0.2,"v":0.1,"scale":1}}}}"#;
        let seed = seed_from(Some(raw), target);
        let mut draft = seed.draft.clone();
        draft.nudge(
            "wards",
            (8., 0.),
            PanelPos { x: 10., y: 20. },
            panel_size("wards"),
            VIEWPORTS[0],
            1.,
        );
        let edits = layout_edits(&seed.draft, &draft, &seed.hidden, &seed.hidden);
        let saved = apply_target_edit(Some(raw), Some(raw), target, edits, None).expect("merge");
        let mut document = saved.document().clone();
        let default = document.default_layout.as_mut().expect("default");
        default.hidden = Some(BTreeSet::from(["skills".into()]));
        default.order = Some(vec!["wards".into()]);
        default
            .placements
            .as_mut()
            .expect("placements")
            .get_mut("skills")
            .expect("skills")
            .u = 0.8;
        let effective = document.effective_for_target(target);
        assert_eq!(effective.placements["skills"].u, 0.8);
        assert_eq!(effective.placements["wards"], draft.placements()["wards"]);
        assert_eq!(effective.hidden, BTreeSet::from(["skills".into()]));
        assert_eq!(effective.order[0], "wards");
    }

    #[test]
    fn a_scale_preview_at_the_edge_keeps_the_original_draft_until_release() {
        let view = VIEWPORTS[0];
        let id = "panel";
        let start_pos = PanelPos { x: 1600., y: 996. };
        let drag = ScaleDrag {
            id,
            start_x: 100.,
            start_scale: 1.,
            start_pos,
        };
        let inherited = EditorDraft::new();
        let preview = drag.preview(&inherited, 180., 960., view);
        assert_eq!(preview.scale, 1.5);
        assert_eq!(
            placement_position(preview, panel_size(id), view),
            PanelPos { x: 1440., y: 954. }
        );
        assert_eq!(inherited.placement(id), None);
        let mut explicit = inherited;
        explicit.set_scale(id, 1., start_pos, panel_size(id), view, 1.);
        let before = explicit.placement(id);
        let preview = drag.preview(&explicit, 60., 960., view);
        assert_eq!(preview.scale, 0.75);
        assert_eq!(explicit.placement(id), before);
    }

    #[test]
    fn a_scale_click_without_movement_keeps_inherited_panel_inherited() {
        let view = VIEWPORTS[0];
        let drag = ScaleDrag {
            id: "panel",
            start_x: 100.,
            start_scale: 1.,
            start_pos: PanelPos { x: 160., y: 96. },
        };
        let mut draft = EditorDraft::new();
        let preview = drag.preview(&draft, drag.start_x, 960., view);

        assert!(!commit_scale_drag(&mut draft, drag, preview, view));
        assert_eq!(draft.placement("panel"), None);
        let edits = layout_edits(
            &EditorDraft::new(),
            &draft,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        assert!(edits.placements.is_none());
    }

    #[test]
    fn layer_drops_use_the_same_order_as_the_arrow_keys() {
        let mut draft = EditorDraft::new();
        let before = draft.order().to_vec();
        assert!(move_layer(&mut draft, "panel", "timers"));
        assert_eq!(&draft.order()[..4], &["skills", "wards", "timers", "panel"]);
        assert_eq!(draft.selected(), Some("panel"));
        assert!(move_layer(&mut draft, "panel", "skills"));
        assert_eq!(draft.order(), before);
    }

    #[test]
    fn only_a_real_measurement_is_usable() {
        // The hidden-stage readings (nothing yet, or the 0×0 a hidden
        // mount produced) must never start a drag.
        assert_eq!(usable_stage_size(None), None);
        assert_eq!(usable_stage_size(Some((0.0, 0.0))), None);
        assert_eq!(usable_stage_size(Some((800.0, 0.0))), None);
        assert_eq!(
            usable_stage_size(Some((800.0, 450.0))),
            Some((800.0, 450.0))
        );
        // And a degenerate size converts no pointer at all.
        assert_eq!(stage_point((0.0, 0.0), (1920.0, 1080.0), 10.0, 10.0), None);
        assert_eq!(
            stage_point((800.0, 450.0), (1920.0, 1080.0), 400.0, 225.0),
            Some((960.0, 540.0))
        );
    }

    #[test]
    fn a_lost_pointer_cancels_only_an_active_drag() {
        // Released outside: drag active, no button held — abandon.
        assert!(lost_pointer_cancels(true, true));
        // Still holding: the drag runs on.
        assert!(!lost_pointer_cancels(true, false));
        // Plain hovering without a drag: nothing to abandon.
        assert!(!lost_pointer_cancels(false, true));
        assert!(!lost_pointer_cancels(false, false));
    }

    #[test]
    fn the_fixed_references_are_exactly_the_immovable_modules() {
        for (module_id, _) in FIXED_REFS {
            let module = VISUAL_MODULES
                .iter()
                .find(|module| module.id == module_id)
                .expect("a fixed reference names a visual module");
            assert_eq!(
                module.movable_panel, None,
                "{module_id} must not be movable"
            );
        }
        assert_eq!(FIXED_REFS.len(), 4);
    }
}
