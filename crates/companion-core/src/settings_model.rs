//! Pure logic of the settings tab and the first-start dialog, ported from
//! `ui/main.js` (sub-tab block, search, game-config writer, settings backup),
//! `ui/onboarding.js` and the region list of `ui/index.html`. No DOM, no
//! clock, no I/O: the Dioxus components in `companion-app` only render these
//! decisions and run the commands.
//!
//! Golden oracle: `tools/oracle/cases/settings.mjs` records the sub-tab block
//! and the game-config click handlers of the running JS into
//! `tests/golden/settings.json`.

use std::borrow::Cow;
use std::cell::Cell;

use serde_json::{json, Value};

use crate::format::js_number_string;
use crate::i18n::{baguettify, t, Lang};
use crate::shell::{roving_next, RovingKey};

/// The settings sections in DOM order of `#settings-subtabs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSubtab {
    Overlay,
    Appear,
    App,
}

impl SettingsSubtab {
    pub const ALL: [Self; 3] = [Self::Overlay, Self::Appear, Self::App];

    /// The `data-subtab` spelling, also the `subtab-<name>` panel suffix and
    /// the value stored in `settingsSubtab_v3`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Overlay => "overlay",
            Self::Appear => "appear",
            Self::App => "app",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.as_str() == name)
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|tab| *tab == self)
            .expect("ALL holds every sub-tab")
    }

    /// The i18n key of the tab label.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Overlay => "settings.subtab.overlay",
            Self::Appear => "settings.subtab.appear",
            Self::App => "settings.subtab.app",
        }
    }
}

/// The tab shown on start. A non-empty `settingsSubtab_v3` wins (an unknown
/// name falls back to Overlay without consulting the legacy keys); without
/// it the v2 split (design/general) and the v1 split migrate: Design and
/// general v1 become Appearance, everything else the Overlay start tab.
pub fn resolve_saved_subtab(
    current: Option<&str>,
    legacy_v2: Option<&str>,
    legacy_v1: Option<&str>,
) -> SettingsSubtab {
    let saved = match current.filter(|name| !name.is_empty()) {
        Some(name) => Some(name),
        None => match (legacy_v2, legacy_v1) {
            (Some("design"), _) => Some("appear"),
            (Some("general"), _) => Some("overlay"),
            (_, Some("general")) => Some("appear"),
            (_, Some("champions" | "overlay")) => Some("overlay"),
            _ => None,
        },
    };
    saved
        .and_then(SettingsSubtab::from_name)
        .unwrap_or(SettingsSubtab::Overlay)
}

/// The tab a key press moves to: Left/Right wrap, Home/End jump to the edges.
/// Auto-repeat is ignored so holding a key does not rattle through, and a key
/// pressed while no sub-tab owns the focus does nothing.
pub fn subtab_key_target(
    key: &str,
    focused: Option<SettingsSubtab>,
    repeat: bool,
) -> Option<SettingsSubtab> {
    if repeat {
        return None;
    }
    let current = focused?.index();
    let key = match key {
        "ArrowLeft" => RovingKey::ArrowLeft,
        "ArrowRight" => RovingKey::ArrowRight,
        "Home" => RovingKey::Home,
        "End" => RovingKey::End,
        _ => return None,
    };
    roving_next(key, current, SettingsSubtab::ALL.len())
        .and_then(|next| SettingsSubtab::ALL.get(next).copied())
}

/// What the status line under the search field says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchStatus {
    /// No query: the line stays empty.
    Idle,
    Matches {
        visible: usize,
        total: usize,
    },
    NoMatches,
}

/// The filter result for the cards of the active section, in card order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchOutcome {
    /// Per card: hidden by the filter.
    pub hidden: Vec<bool>,
    pub show_clear: bool,
    pub status: SearchStatus,
}

/// `String.prototype.trim`: white space per ECMAScript, which differs from
/// Rust at U+0085 (not trimmed by JS) and U+FEFF (trimmed by JS).
fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// The card filter of the settings search: the trimmed, lower-cased query
/// must occur in the lower-cased text of a card. Nothing is persisted.
pub fn filter_cards<S: AsRef<str>>(query: &str, card_texts: &[S]) -> SearchOutcome {
    let query = js_trim(query).to_lowercase();
    if query.is_empty() {
        return SearchOutcome {
            hidden: vec![false; card_texts.len()],
            show_clear: false,
            status: SearchStatus::Idle,
        };
    }
    let hidden: Vec<bool> = card_texts
        .iter()
        .map(|text| !text.as_ref().to_lowercase().contains(&query))
        .collect();
    let visible = hidden.iter().filter(|hidden| !**hidden).count();
    SearchOutcome {
        status: if visible > 0 {
            SearchStatus::Matches {
                visible,
                total: hidden.len(),
            }
        } else {
            SearchStatus::NoMatches
        },
        hidden,
        show_clear: true,
    }
}

pub fn search_status_text(status: SearchStatus, lang: Lang) -> String {
    match status {
        SearchStatus::Idle => String::new(),
        SearchStatus::Matches { visible, total } => t("settings.search.matchCount", lang)
            .replace("{n}", &visible.to_string())
            .replace("{total}", &total.to_string()),
        SearchStatus::NoMatches => t("settings.search.none", lang).into_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigTone {
    Success,
    Danger,
}

/// A value of a status template: literal text or an i18n key that is
/// translated when the status renders (so a language switch re-translates it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigValue {
    Text(String),
    Key(&'static str),
}

/// The text of `#config-status` as keys and values, not as a string: a
/// language change renders the same status again without running a command.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ConfigStatus {
    pub key: Option<&'static str>,
    pub values: Vec<(&'static str, ConfigValue)>,
    pub tone: Option<ConfigTone>,
}

impl ConfigStatus {
    pub fn render(&self, lang: Lang) -> String {
        let Some(key) = self.key else {
            return String::new();
        };
        let mut text = t(key, lang).into_owned();
        for (name, value) in &self.values {
            let resolved = match value {
                ConfigValue::Key(key) => t(key, lang).into_owned(),
                ConfigValue::Text(text) => text.clone(),
            };
            text = text.replace(&format!("{{{name}}}"), &resolved);
        }
        text
    }

    /// The inline colour of the status line: the state tokens, or none.
    pub fn color(&self) -> &'static str {
        match self.tone {
            Some(ConfigTone::Success) => "var(--state-success)",
            Some(ConfigTone::Danger) => "var(--state-danger)",
            None => "",
        }
    }

    fn plain(key: &'static str) -> Self {
        Self {
            key: Some(key),
            ..Self::default()
        }
    }

    fn toned(key: &'static str, tone: ConfigTone) -> Self {
        Self {
            key: Some(key),
            values: Vec::new(),
            tone: Some(tone),
        }
    }
}

/// `String(value)` of a command answer, for the texts that echo an answer the
/// UI did not expect (JS arrays join with commas, null and undefined inside
/// them read empty, objects are `[object Object]`).
pub fn js_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number
            .as_f64()
            .map(js_number_string)
            .unwrap_or_else(|| number.to_string()),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// Riot's WindowMode: only exactly the numbers 0, 1 and 2 are known; null,
/// strings, booleans and everything else stay unknown.
pub fn window_mode_key(mode: &Value) -> &'static str {
    match mode.as_f64() {
        Some(0.0) => "settings.windowMode.fullscreen",
        Some(1.0) => "settings.windowMode.windowed",
        Some(2.0) => "settings.windowMode.borderless",
        _ => "champ.unknown",
    }
}

pub fn busy_status() -> ConfigStatus {
    ConfigStatus::plain("fullscreen.busy")
}

pub fn failed_status(error: impl Into<String>) -> ConfigStatus {
    ConfigStatus {
        key: Some("fullscreen.failed"),
        values: vec![("error", ConfigValue::Text(error.into()))],
        tone: Some(ConfigTone::Danger),
    }
}

/// The step after `check_game_config`: only an explicit `true` proves a
/// config and asks for the window mode; `false` reports it missing, anything
/// else is a failure that echoes the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckStep {
    AskMode,
    Done(ConfigStatus),
}

pub fn check_step(answer: &Value) -> CheckStep {
    match answer {
        Value::Bool(true) => CheckStep::AskMode,
        Value::Bool(false) => CheckStep::Done(ConfigStatus::toned(
            "fullscreen.configMissing",
            ConfigTone::Danger,
        )),
        other => CheckStep::Done(failed_status(js_string(other))),
    }
}

/// The status once `get_game_window_mode` answered.
pub fn found_status(mode: &Value) -> ConfigStatus {
    ConfigStatus {
        key: Some("fullscreen.configFound"),
        values: vec![("mode", ConfigValue::Key(window_mode_key(mode)))],
        tone: Some(ConfigTone::Success),
    }
}

/// The status after `set_borderless_windowed`: `true` changed the config,
/// `false` found it already set, anything else is a failure.
pub fn apply_status(answer: &Value) -> ConfigStatus {
    match answer {
        Value::Bool(true) => ConfigStatus::toned("fullscreen.applied", ConfigTone::Success),
        Value::Bool(false) => ConfigStatus::toned("fullscreen.already", ConfigTone::Success),
        other => failed_status(js_string(other)),
    }
}

pub fn restored_status() -> ConfigStatus {
    ConfigStatus::toned("fullscreen.restored", ConfigTone::Success)
}

/// The shared busy state of the three config buttons: one action at a time,
/// no parallel writes even when a click arrives while the buttons are
/// re-enabled by a race.
#[derive(Debug, Default)]
pub struct BusyGate {
    busy: Cell<bool>,
}

impl BusyGate {
    pub fn is_busy(&self) -> bool {
        self.busy.get()
    }

    /// Takes the gate; `false` when an action already runs.
    pub fn try_enter(&self) -> bool {
        !self.busy.replace(true)
    }

    pub fn leave(&self) {
        self.busy.set(false);
    }
}

/// How an imported file meets the stored settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    /// Only the keys from the file are overwritten, local extras stay.
    Merge,
    /// The file replaces everything.
    Replace,
}

impl ImportMode {
    /// The `mode` argument of `import_settings`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Replace => "replace",
        }
    }
}

/// Merge is the safe default; replace only after the user confirmed the
/// prompt.
pub fn import_mode(replace_confirmed: bool) -> ImportMode {
    if replace_confirmed {
        ImportMode::Replace
    } else {
        ImportMode::Merge
    }
}

/// The arguments of `import_settings` (camelCase on the wire).
pub fn import_args(json_text: &str, mode: ImportMode) -> Value {
    json!({ "jsonStr": json_text, "mode": mode.as_str() })
}

/// `lolcompanion-settings-<date>.json`; the date is the first ten characters
/// of an ISO timestamp (`new Date().toISOString().slice(0, 10)`).
pub fn export_filename(iso_stamp: &str) -> String {
    let date: String = iso_stamp.chars().take(10).collect();
    format!("lolcompanion-settings-{date}.json")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupTone {
    Muted,
    Ok,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupStatus {
    pub text: String,
    pub tone: BackupTone,
}

impl BackupStatus {
    /// The inline colour of `#settings-backup-status` (`var(--<tone>)`).
    pub fn color(&self) -> &'static str {
        match self.tone {
            BackupTone::Muted => "var(--muted)",
            BackupTone::Ok => "var(--ok)",
            BackupTone::Danger => "var(--danger)",
        }
    }
}

pub fn exported_status(lang: Lang) -> BackupStatus {
    BackupStatus {
        text: t("settings.backup.exported", lang).into_owned(),
        tone: BackupTone::Ok,
    }
}

/// The count of an `import_settings` answer as text: `res?.imported ?? 0`.
pub fn imported_label(response: &Value) -> String {
    match response.get("imported") {
        None | Some(Value::Null) => "0".to_owned(),
        Some(count) => js_string(count),
    }
}

pub fn imported_status(lang: Lang, response: &Value) -> BackupStatus {
    BackupStatus {
        text: t("settings.backup.imported", lang).replace("{n}", &imported_label(response)),
        tone: BackupTone::Muted,
    }
}

pub fn failed_backup_status(lang: Lang, error: &str) -> BackupStatus {
    BackupStatus {
        text: format!("{}: {error}", t("settings.backup.failed", lang)),
        tone: BackupTone::Danger,
    }
}

/// The Tab handling of the first-start dialog over its focusable stops in
/// DOM order. `Some(index)` means: prevent the default and focus that stop;
/// `None` leaves the key to the browser. Focus outside the dialog (a backdrop
/// click leaves it on `<body>`) is pulled back to the first stop, and the
/// ring wraps at both ends.
pub fn focus_trap(shift: bool, active: Option<usize>, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let Some(active) = active else {
        return Some(0);
    };
    if shift && active == 0 {
        Some(count - 1)
    } else if !shift && active == count - 1 {
        Some(0)
    } else {
        None
    }
}

/// What a keydown does while the first-start dialog is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrapKey {
    /// Not a key of the dialog; it travels on to whoever listens next (the
    /// digit shortcuts of the page, for one).
    Ignore,
    /// Escape: close the dialog.
    Close,
    /// Tab: cancel the default and focus this stop.
    Focus(usize),
    /// Tab inside the ring: the browser moves the focus itself.
    Native,
}

/// The whole keyboard handling of the dialog, for a key typed with the focus
/// on stop `active` (`None` for any focus outside the dialog: the overlay
/// itself, the rail, the titlebar, `<body>`). Escape closes from everywhere.
pub fn trap_key(key: &str, shift: bool, active: Option<usize>, count: usize) -> TrapKey {
    match key {
        "Escape" => TrapKey::Close,
        "Tab" => match focus_trap(shift, active, count) {
            Some(target) => TrapKey::Focus(target),
            None => TrapKey::Native,
        },
        _ => TrapKey::Ignore,
    }
}

/// The dialog shows once, after the storage snapshot arrived, while
/// `onboarded_v1` is not `"1"`. A dismissed dialog stays closed for the
/// session even if its write rolls back.
pub fn onboarding_visible(boot_ready: bool, onboarded: Option<&str>, dismissed: bool) -> bool {
    boot_ready && !dismissed && onboarded != Some("1")
}

/// The data regions of `#rec-region` in markup order: value and label. The
/// labels are plain text in the old markup (no i18n), copied verbatim into
/// the onboarding dialog.
pub const REGIONS: [(&str, &str); 13] = [
    ("GLOBAL", "Global (All Regions)"),
    ("EUW", "EU West (EUW)"),
    ("EUNE", "EU Nordic & East (EUNE)"),
    ("NA", "North America (NA)"),
    ("KR", "Korea (KR)"),
    ("JP", "Japan (JP)"),
    ("BR", "Brazil (BR)"),
    ("LAN", "Latin America North (LAN)"),
    ("LAS", "Latin America South (LAS)"),
    ("OCE", "Oceania (OCE)"),
    ("TR", "Turkey (TR)"),
    ("RU", "Russia (RU)"),
    ("SG", "Singapore (SG)"),
];

/// The selectable UI languages (`I18N.LANGS`): code and the selector label
/// (flag and name), in selector order.
pub const LANGUAGES: [(&str, &str); 5] = [
    ("en", "🇬🇧 English"),
    ("de", "🇩🇪 Deutsch"),
    ("fr", "🇫🇷 Français"),
    ("ko", "🇰🇷 한국어"),
    ("es", "🇪🇸 Español"),
];

/// `recRegion()`: the stored region or GLOBAL.
pub fn region_or_default(stored: Option<&str>) -> &str {
    stored
        .filter(|region| !region.is_empty())
        .unwrap_or("GLOBAL")
}

/// The build number of the About line: shown only when the build set one.
pub fn about_build_label(build_number: Option<&str>) -> Option<String> {
    let number = build_number
        .map(str::trim)
        .filter(|number| !number.is_empty())?;
    Some(format!("Build {number}"))
}

/// Size limits of the diagnostic log in UTF-16 code units, the unit of
/// `textContent.length` and `slice` in the old log: past `LOG_LIMIT` the oldest
/// lines are cut down to `LOG_KEEP`.
const LOG_LIMIT: usize = 8000;
const LOG_KEEP: usize = 6000;

/// One new line on top of the log text, newest first, like `window.log`.
pub fn push_log_line(current: &str, time_label: &str, line: &str) -> String {
    let text = format!("[{time_label}] {line}\n{current}");
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() <= LOG_LIMIT {
        return text;
    }
    // `slice` may halve a surrogate pair; a Rust string cannot hold the lone
    // half, and the page renders it as U+FFFD, also one unit wide.
    String::from_utf16_lossy(&units[..LOG_KEEP])
}

/// Texts of the settings tab that the shared dictionary (exported from
/// `ui/i18n.js`, which this migration does not touch) has no key for: the two
/// desktop-shell switches and the native overlay switch. Same fallback as the dictionary: the language,
/// then English; French is the Baguette Easter Egg over English.
pub fn extra_text(key: &str, lang: Lang) -> Option<Cow<'static, str>> {
    let [en, de, es, ko] = match key {
        "settings.startup.title" => [
            "Startup & tray",
            "Start & Tray",
            "Inicio y bandeja",
            "시작 및 트레이",
        ],
        "settings.startup.hint" => [
            "Behaviour of the desktop app. Both switches take effect in the desktop build.",
            "Verhalten der Desktop-App. Beide Schalter wirken im Desktop-Build.",
            "Comportamiento de la app de escritorio. Ambos interruptores actúan en la versión de escritorio.",
            "데스크톱 앱의 동작입니다. 두 스위치 모두 데스크톱 빌드에서 적용됩니다.",
        ],
        "settings.autoStart" => [
            "Start with Windows",
            "Mit Windows starten",
            "Iniciar con Windows",
            "Windows 시작 시 실행",
        ],
        "settings.autoStart.webHint" => [
            "Not available in the browser build.",
            "Im Browser-Build nicht verfügbar.",
            "No disponible en la versión de navegador.",
            "브라우저 빌드에서는 사용할 수 없습니다.",
        ],
        "settings.minimizeTray" => [
            "Minimize to the tray",
            "In den Tray minimieren",
            "Minimizar a la bandeja",
            "트레이로 최소화",
        ],
        "settings.overlay.native" => [
            "Native overlay (beta)",
            "Natives Overlay (Beta)",
            "Overlay nativo (beta)",
            "네이티브 오버레이 (베타)",
        ],
        "settings.overlay.nativeHint" => [
            "Draws the overlay in its own program instead of the app windows. Takes effect after restarting Companion. The environment variable COMPANION_OVERLAY overrides this switch.",
            "Zeichnet das Overlay in einem eigenen Programm statt in den App-Fenstern. Wirkt nach einem Neustart von Companion. Die Umgebungsvariable COMPANION_OVERLAY überstimmt diesen Schalter.",
            "Dibuja el overlay en un programa propio en lugar de las ventanas de la app. Se aplica tras reiniciar Companion. La variable de entorno COMPANION_OVERLAY tiene prioridad sobre este interruptor.",
            "앱 창 대신 별도의 프로그램에서 오버레이를 그립니다. Companion을 다시 시작하면 적용됩니다. 환경 변수 COMPANION_OVERLAY가 이 스위치보다 우선합니다.",
        ],
        "settings.overlay.nativeSaved" => [
            "Saved. Restart Companion to apply.",
            "Gespeichert. Starte Companion neu, damit es wirkt.",
            "Guardado. Reinicia Companion para aplicarlo.",
            "저장되었습니다. 적용하려면 Companion을 다시 시작하세요.",
        ],
        _ => return None,
    };
    Some(match lang {
        Lang::En => Cow::Borrowed(en),
        Lang::De => Cow::Borrowed(de),
        Lang::Es => Cow::Borrowed(es),
        Lang::Ko => Cow::Borrowed(ko),
        Lang::Fr => Cow::Owned(baguettify(en)),
    })
}
