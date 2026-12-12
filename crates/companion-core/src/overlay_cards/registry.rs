//! The card registry of the overlay settings: the eleven switchable cards of
//! ui/overlay-cards.js, the information-only fullscreen card, the eight hold
//! rows and the key lists of the selects.
//!
//! Everything here is static data plus the ids derived from it; the same
//! table drives the components, the search text and the state machines.

use super::illustration::Kind;

/// Prefix of the card-specific dictionary keys (`settings.overlay.cards.*`).
pub const PREFIX: &str = "settings.overlay.cards.";

/// The game context a settings card belongs to. Keeping this on the definition
/// makes the settings order independent from registry indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Rift,
    AramArena,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A `"1"`/`"0"` storage key. `default_on` is the getter's rule: a
    /// default-on switch is on unless the value is `"0"`, a default-off one
    /// only when it is `"1"`.
    Storage { key: &'static str, default_on: bool },
    /// The loading-screen window switch, answered by the backend.
    Loadscreen,
    /// The jungle tracker config (`enabled`), owned by the tracker
    /// controller.
    Jungler,
    /// The heal relic opt-in, owned by the relic tracker snapshot.
    Relic,
}

/// A consent hint that stays visible outside the hidden details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint {
    pub id: &'static str,
    pub key: &'static str,
}

/// One switchable card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardDef {
    pub id: &'static str,
    pub title_key: &'static str,
    pub description_key: &'static str,
    pub toggle_id: &'static str,
    pub caption_id: &'static str,
    pub caption_key: &'static str,
    /// The text of the switch label; the title unless the card says otherwise.
    pub switch_key: &'static str,
    pub hint: Option<Hint>,
    /// The jungler card is owned by the tracker settings binder: its root,
    /// title and the switch state are not the card's own.
    pub external: bool,
    pub source: Source,
    pub kind: Kind,
    pub group: Group,
}

impl CardDef {
    pub fn root_id(&self) -> String {
        if self.external {
            "jungle-settings".to_owned()
        } else {
            format!("overlay-card-{}", self.id)
        }
    }

    pub fn title_id(&self) -> String {
        if self.external {
            "jungle-settings-title".to_owned()
        } else {
            format!("overlay-card-{}-title", self.id)
        }
    }

    pub fn description_id(&self) -> String {
        format!("overlay-card-{}-description", self.id)
    }

    pub fn example_key(&self) -> &'static str {
        match self.kind {
            Kind::Items => "settings.preview.test.items",
            Kind::Skills => "settings.preview.test.skills",
            Kind::ItemDiff => "settings.preview.test.itemdiff",
            Kind::Timers => "settings.preview.test.timers",
            Kind::Inhibitors => "settings.preview.test.inhibitors",
            Kind::Augments => "settings.preview.test.augments",
            Kind::Loadscreen => "settings.preview.test.loadscreen",
            Kind::Jungler => "settings.preview.test.jungler",
            Kind::Wards => "settings.preview.test.wards",
            Kind::AramHeal => "settings.preview.test.aramHeal",
            Kind::JungleRoute => "settings.preview.test.jungleRoute",
            Kind::Fullscreen => unreachable!("fullscreen is information only"),
        }
    }

    pub fn status_id(&self) -> String {
        format!("overlay-card-{}-status", self.id)
    }

    pub fn customize_id(&self) -> String {
        format!("overlay-card-{}-customize", self.id)
    }

    pub fn details_id(&self) -> String {
        format!("overlay-card-{}-details", self.id)
    }

    /// Every card has a disclosure with its details.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn has_details(&self) -> bool {
        true
    }

    /// The `aria-describedby` of the switch: description, caption, status and
    /// whatever hint the card shows outside its details.
    pub fn described_by(&self) -> String {
        let extra = if self.external {
            " jungle-enabled-hint jungle-status".to_owned()
        } else if let Some(hint) = self.hint {
            format!(" {}", hint.id)
        } else {
            String::new()
        };
        format!(
            "{} {} {}{}",
            self.description_id(),
            self.caption_id,
            self.status_id(),
            extra
        )
    }
}

const fn storage(key: &'static str, default_on: bool) -> Source {
    Source::Storage { key, default_on }
}

/// The eleven cards in stable model order, independent of the settings layout.
pub const CARDS: [CardDef; 11] = [
    CardDef {
        id: "items",
        title_key: "overlay.panel.items",
        description_key: "settings.overlay.cards.itemsDescription",
        toggle_id: "item-progress-toggle",
        caption_id: "item-progress-preview-caption",
        caption_key: "settings.preview.items",
        switch_key: "overlay.panel.items",
        hint: None,
        external: false,
        source: storage("itemProgress_v1", true),
        kind: Kind::Items,
        group: Group::Rift,
    },
    CardDef {
        id: "skills",
        title_key: "overlay.panel.skills",
        description_key: "settings.overlay.cards.skillsDescription",
        toggle_id: "skills-toggle",
        caption_id: "skills-preview-caption",
        caption_key: "settings.preview.skills",
        switch_key: "overlay.panel.skills",
        hint: None,
        external: false,
        source: storage("skills_v1", true),
        kind: Kind::Skills,
        group: Group::Rift,
    },
    CardDef {
        id: "itemdiff",
        title_key: "overlay.panel.itemdiff",
        description_key: "settings.overlay.cards.itemdiffDescription",
        toggle_id: "itemdiff-toggle",
        caption_id: "itemdiff-preview-caption",
        caption_key: "settings.preview.itemdiff",
        switch_key: "overlay.panel.itemdiff",
        hint: None,
        external: false,
        source: storage("itemdiff_v1", true),
        kind: Kind::ItemDiff,
        group: Group::Rift,
    },
    CardDef {
        id: "timers",
        title_key: "overlay.panel.timers",
        description_key: "settings.overlay.cards.timersDescription",
        toggle_id: "timers-toggle",
        caption_id: "timers-preview-caption",
        caption_key: "settings.preview.timers",
        switch_key: "overlay.panel.timers",
        hint: None,
        external: false,
        source: storage("timers_v1", true),
        kind: Kind::Timers,
        group: Group::Rift,
    },
    CardDef {
        id: "inhibitors",
        title_key: "overlay.panel.inhibitors",
        description_key: "settings.overlay.cards.inhibitorsDescription",
        toggle_id: "inhibitors-toggle",
        caption_id: "inhibitors-preview-caption",
        caption_key: "settings.overlay.cards.inhibitorsIllustration",
        switch_key: "overlay.panel.inhibitors",
        hint: None,
        external: false,
        source: storage("inhibitors_v1", true),
        kind: Kind::Inhibitors,
        group: Group::Rift,
    },
    CardDef {
        id: "augments",
        title_key: "overlay.panel.mayhem",
        description_key: "settings.overlay.cards.augmentsDescription",
        toggle_id: "mayhem-toggle",
        caption_id: "mayhem-preview-caption",
        caption_key: "settings.preview.augments",
        switch_key: "overlay.panel.mayhem",
        hint: None,
        external: false,
        source: storage("mayhemTier_v1", false),
        kind: Kind::Augments,
        group: Group::AramArena,
    },
    CardDef {
        id: "loadscreen",
        title_key: "settings.loadscreen",
        description_key: "settings.overlay.cards.loadscreenDescription",
        toggle_id: "ls-toggle",
        caption_id: "ls-preview-caption",
        caption_key: "settings.preview.loading",
        switch_key: "settings.loadscreen",
        hint: None,
        external: false,
        source: Source::Loadscreen,
        kind: Kind::Loadscreen,
        group: Group::Rift,
    },
    CardDef {
        id: "jungler",
        title_key: "jungle.settings.title",
        description_key: "settings.overlay.cards.junglerDescription",
        toggle_id: "jungle-enabled",
        caption_id: "jungle-preview-caption",
        caption_key: "settings.overlay.cards.junglerIllustration",
        switch_key: "jungle.enable",
        hint: None,
        external: true,
        source: Source::Jungler,
        kind: Kind::Jungler,
        group: Group::Rift,
    },
    CardDef {
        id: "wards",
        title_key: "overlay.panel.wards",
        description_key: "settings.overlay.cards.wardsDescription",
        toggle_id: "wards-toggle",
        caption_id: "wards-preview-caption",
        caption_key: "settings.overlay.cards.wardsIllustration",
        switch_key: "overlay.panel.wards",
        hint: None,
        external: false,
        source: storage("wards_v1", false),
        kind: Kind::Wards,
        group: Group::Rift,
    },
    CardDef {
        id: "aram-heal",
        title_key: "overlay.panel.aramHeal",
        description_key: "settings.overlay.cards.relicDescription",
        toggle_id: "relic-enabled",
        caption_id: "relic-preview-caption",
        caption_key: "settings.overlay.cards.relicIllustration",
        switch_key: "relic.enable",
        hint: Some(Hint {
            id: "relic-enabled-hint",
            key: "relic.enableHint",
        }),
        external: false,
        source: Source::Relic,
        kind: Kind::AramHeal,
        group: Group::AramArena,
    },
    CardDef {
        id: "jungle-route",
        title_key: "jungleRoute.title",
        description_key: "jungleRoute.description",
        toggle_id: "jungle-route-toggle",
        caption_id: "jungle-route-preview-caption",
        caption_key: "settings.preview.jungleRoute",
        switch_key: "jungleRoute.title",
        hint: None,
        external: false,
        source: storage("jungleRoute_v1", false),
        kind: Kind::JungleRoute,
        group: Group::Rift,
    },
];

/// The index of a card in [`CARDS`].
pub fn card_index(id: &str) -> Option<usize> {
    CARDS.iter().position(|card| card.id == id)
}

/// A card's storage switch, `Some` for the eight storage-backed ones.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn storage_switch(card: &CardDef) -> Option<(&'static str, bool)> {
    match card.source {
        Source::Storage { key, default_on } => Some((key, default_on)),
        _ => None,
    }
}

/// The value a storage switch reads: the getter of `LolData`. A default-on
/// switch is on unless `"0"`; a default-off one only when `"1"`.
pub fn read_switch(stored: Option<&str>, default_on: bool) -> bool {
    if default_on {
        stored != Some("0")
    } else {
        stored == Some("1")
    }
}

/// One hold row: a panel's hold-to-show mode and key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldRow {
    /// The panel id stored in `overlayHold_v1`.
    pub panel: &'static str,
    pub title_key: &'static str,
    /// The card whose details hold the row.
    pub card: &'static str,
}

impl HoldRow {
    pub fn label_id(&self) -> String {
        format!("hold-label-{}", self.panel)
    }
}

/// The eight hold rows in card order. The heal relic and the augments have
/// none (the numbers use the timers hold), the loading screen is not a panel.
pub const HOLD_ROWS: [HoldRow; 8] = [
    HoldRow {
        panel: "panel",
        title_key: "overlay.panel.items",
        card: "items",
    },
    HoldRow {
        panel: "skills",
        title_key: "overlay.panel.skills",
        card: "skills",
    },
    HoldRow {
        panel: "itemdiff",
        title_key: "overlay.panel.itemdiff",
        card: "itemdiff",
    },
    HoldRow {
        panel: "timers",
        title_key: "overlay.panel.timers",
        card: "timers",
    },
    HoldRow {
        panel: "inhibitors",
        title_key: "overlay.panel.inhibitors",
        card: "inhibitors",
    },
    HoldRow {
        panel: "jungler",
        title_key: "jungle.panel.title",
        card: "jungler",
    },
    HoldRow {
        panel: "wards",
        title_key: "overlay.panel.wards",
        card: "wards",
    },
    HoldRow {
        panel: "jungle-route",
        title_key: "jungleRoute.title",
        card: "jungle-route",
    },
];

/// A panel of the overlay (`LolData.OVERLAY_PANELS`), in the overlay's
/// default stacking order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub id: &'static str,
    pub name_key: &'static str,
    pub movable: bool,
}

pub const OVERLAY_PANELS: [Panel; 8] = [
    Panel {
        id: "panel",
        name_key: "overlay.panel.items",
        movable: true,
    },
    Panel {
        id: "skills",
        name_key: "overlay.panel.skills",
        movable: true,
    },
    Panel {
        id: "itemdiff",
        name_key: "overlay.panel.itemdiff",
        // Bound to the scoreboard geometry: its values are differences over
        // fixed slot positions, so it is not a free panel (the hold row
        // above stays). The movable six live in overlay::panels.
        movable: false,
    },
    Panel {
        id: "wards",
        name_key: "overlay.panel.wards",
        movable: true,
    },
    Panel {
        id: "timers",
        name_key: "overlay.panel.timers",
        movable: true,
    },
    // Counts render in the minimap and the timeline, not in a movable panel.
    Panel {
        id: "inhibitors",
        name_key: "overlay.panel.inhibitors",
        movable: false,
    },
    Panel {
        id: "jungler",
        name_key: "jungle.panel.title",
        movable: true,
    },
    Panel {
        id: "jungle-route",
        name_key: "jungleRoute.title",
        movable: true,
    },
];

/// One of the three buttons of the fullscreen card. Each mirrors a button of
/// the game-config card and does nothing of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proxy {
    pub id: &'static str,
    pub key: &'static str,
    pub class: &'static str,
    pub described_by: Option<&'static str>,
}

/// The information-only fullscreen card: no switch, no hold, no disclosure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullscreenCard {
    pub root_id: &'static str,
    pub title_key: &'static str,
    pub title_id: &'static str,
    pub caption_id: &'static str,
    pub proxies: [Proxy; 3],
}

pub const FULLSCREEN: FullscreenCard = FullscreenCard {
    root_id: "overlay-card-fullscreen",
    title_key: "settings.windowMode.fullscreen",
    title_id: "overlay-card-fullscreen-title",
    caption_id: "fullscreen-preview-caption",
    proxies: [
        Proxy {
            id: "fullscreen-check",
            key: "settings.overlay.checkConfig",
            class: "btn secondary",
            described_by: None,
        },
        Proxy {
            id: "fullscreen-apply-borderless",
            key: "settings.overlay.applyBorderless",
            class: "btn primary",
            described_by: Some("fullscreen-restart fullscreen-limit"),
        },
        Proxy {
            id: "fullscreen-restore",
            key: "settings.overlay.restoreConfig",
            class: "btn secondary",
            described_by: Some("fullscreen-restart"),
        },
    ],
};

/// The named keys of the selects, with the suffix of their dictionary key
/// (`key.<name>`).
const NAMED_KEYS: [(&str, &str); 6] = [
    ("Tab", "key.tab"),
    ("Shift", "key.shift"),
    ("Ctrl", "key.ctrl"),
    ("Alt", "key.alt"),
    ("Space", "key.space"),
    ("CapsLock", "key.capslock"),
];

/// The keys of a hold row's select.
pub const HOLD_KEYS: [&str; 10] = [
    "Tab", "Shift", "Ctrl", "Alt", "Space", "CapsLock", "X", "C", "V", "Y",
];

/// The two modes of a hold row's select.
pub const HOLD_MODES: [&str; 2] = ["always", "hold"];

/// The options of a build-hotkey select: unassigned, the named keys, F1 to
/// F12 and A to Z.
pub fn build_keys() -> Vec<String> {
    let mut keys = vec![String::new()];
    keys.extend(NAMED_KEYS.iter().map(|(name, _)| (*name).to_owned()));
    keys.extend((1..=12).map(|n| format!("F{n}")));
    keys.extend(('A'..='Z').map(|letter| letter.to_string()));
    keys
}

/// The dictionary key of a key option's label: the empty value is
/// "unassigned", a named key has its own translation, the rest show their
/// plain name.
pub fn key_label_key(value: &str) -> Option<&'static str> {
    if value.is_empty() {
        return Some("settings.hotkeys.unassigned");
    }
    NAMED_KEYS
        .iter()
        .find(|(name, _)| *name == value)
        .map(|(_, key)| *key)
}

/// The dictionary key of a mode option's label.
pub fn mode_label_key(value: &str) -> Option<&'static str> {
    match value {
        "always" => Some("overlay.hold.always"),
        "hold" => Some("overlay.hold.hold"),
        _ => None,
    }
}
