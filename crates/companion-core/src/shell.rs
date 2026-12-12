//! Shell view models of the main window: tab and mode routing from
//! `ui/tab-router.js`, the second banner line from `main.js
//! applyBannerSecondLine`, the autoscale of the inline script in
//! `ui/index.html:18-46` and the animation/autoscale switches of `ui/theme.js`.
//! Pure — no DOM, no clock — so the Dioxus components stay thin and these
//! tests pin the old UI's behaviour.

use crate::js_value::js_round;

/// The game modes of the topbar selector (`KNOWN_MODES` in ui/tab-router.js).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Rift,
    Aram,
    Mayhem,
    Arena,
}

impl Mode {
    /// The `data-mode` spelling on the wire: storage `mode_v1` and the DOM.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rift => "rift",
            Self::Aram => "aram",
            Self::Mayhem => "mayhem",
            Self::Arena => "arena",
        }
    }

    /// All modes in selector order.
    pub const ALL: [Mode; 4] = [Self::Rift, Self::Aram, Self::Mayhem, Self::Arena];
}

/// `normalizeMode` of ui/tab-router.js: the "alt" parent group selects ARAM
/// (its default), every unknown or absent value falls back to rift.
pub fn normalize_mode(mode: Option<&str>) -> Mode {
    match mode {
        Some("alt") => Mode::Aram,
        Some(other) => Mode::ALL
            .iter()
            .copied()
            .find(|candidate| candidate.as_str() == other)
            .unwrap_or(Mode::Rift),
        None => Mode::Rift,
    }
}

/// The six rail tabs in DOM order (`MAIN_TABS` in preview.spec.js, the buttons
/// of ui/index.html). Every tab is `data-mode="both"`, so all six are visible
/// in every mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabId {
    Live,
    Recs,
    Builds,
    Patch,
    Profile,
    Settings,
}

impl TabId {
    /// The `data-tab` spelling and the `tab-<id>` panel suffix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Recs => "recs",
            Self::Builds => "builds",
            Self::Patch => "patch",
            Self::Profile => "profile",
            Self::Settings => "settings",
        }
    }

    /// The tab's position in the rail.
    pub fn index(self) -> usize {
        MAIN_TABS
            .iter()
            .position(|tab| *tab == self)
            .expect("MAIN_TABS holds every tab exactly once")
    }

    /// The tab at a rail position, the inverse of [`TabId::index`].
    pub fn from_index(index: usize) -> Option<Self> {
        MAIN_TABS.get(index).copied()
    }
}

/// The rail tabs in DOM order.
pub const MAIN_TABS: [TabId; 6] = [
    TabId::Live,
    TabId::Recs,
    TabId::Builds,
    TabId::Patch,
    TabId::Profile,
    TabId::Settings,
];

/// Keys the rail reacts to (the tablist keydown handler of ui/tab-router.js).
/// The rail is vertical, so Up/Down are the primary keys and Left/Right the
/// fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RovingKey {
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
}

/// The next roving-focus index after `key`, wrapping like the old keydown
/// handler. `None` when there is no tab to move within.
pub fn roving_next(key: RovingKey, current: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let next = match key {
        RovingKey::ArrowUp | RovingKey::ArrowLeft => {
            (current as isize - 1).rem_euclid(count as isize) as usize
        }
        RovingKey::ArrowDown | RovingKey::ArrowRight => (current + 1) % count,
        RovingKey::Home => 0,
        RovingKey::End => count - 1,
    };
    Some(next)
}

/// Digits 1..N select the Nth visible tab; a digit past the last tab is a
/// no-op, exactly like the shortcut handler in ui/tab-router.js.
pub fn digit_target(digit: usize, count: usize) -> Option<usize> {
    if digit >= 1 && digit <= count {
        Some(digit - 1)
    } else {
        None
    }
}

/// The second banner line (main.js `applyBannerSecondLine`): a whitelisted
/// phase renders localized, otherwise the map label of the selected mode shows
/// — as the same literal strings main.js uses, never the raw phase ("None",
/// "Lobby").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerLine {
    /// A `BANNER_PHASE_KEYS` entry: the i18n key to render.
    Phase(&'static str),
    /// The map label of the selected mode (literal, as in main.js).
    ModeMap(&'static str),
}

/// The banner line for the shell's inputs: the raw gameflow phase and the
/// selected mode. In-game data (map + clock) and roles arrive with later
/// surfaces; without them the whitelist and the mode label decide.
pub fn banner_line(phase: &str, mode: Mode) -> BannerLine {
    match phase {
        "ChampSelect" => BannerLine::Phase("banner.phase.ChampSelect"),
        "InProgress" => BannerLine::Phase("banner.phase.InProgress"),
        "GameComplete" => BannerLine::Phase("banner.phase.GameComplete"),
        _ => match mode {
            Mode::Aram | Mode::Mayhem => BannerLine::ModeMap("Howling Abyss"),
            Mode::Arena => BannerLine::ModeMap("Rings of Wrath"),
            Mode::Rift => BannerLine::ModeMap("Summoner's Rift"),
        },
    }
}

/// What `resolveBannerChampion` reads: the champion of the running game (its
/// id as `LolData.champId` resolves the name, and the name), the champ select
/// (`None` without one, `Some(None)` before the own pick), the name the draft
/// snapshot carries, the champ select pick of the banner (`bannerChamp`), the
/// stored last pick (`getLastChamp()`) and the champion of the profile's most
/// recent match.
#[derive(Debug, Clone, Copy, Default)]
pub struct BannerSources<'a> {
    pub live: Option<(Option<i64>, &'a str)>,
    pub match_context: Option<Option<i64>>,
    pub draft_name: Option<&'a str>,
    pub banner: Option<(i64, &'a str)>,
    pub last: Option<(i64, &'a str)>,
    pub recent: Option<i64>,
}

/// `resolveBannerChampion`: the live game first, then the champ select (which
/// shows no champion before the own pick, whatever else is known), the
/// banner pick, the last pick and the profile's most recent champion.
/// `champ_name` is the catalog name (`LolData.champs[id]?.name`).
pub fn banner_champion(
    sources: &BannerSources<'_>,
    champ_name: impl Fn(i64) -> Option<String>,
) -> Option<(i64, String)> {
    let named = |id: i64| champ_name(id).filter(|name| !name.is_empty());
    if let Some((Some(id), raw)) = sources.live.filter(|(_, raw)| !raw.is_empty()) {
        return Some((id, named(id).unwrap_or_else(|| raw.to_owned())));
    }
    if let Some(champion) = sources.match_context {
        let id = champion.filter(|id| *id != 0)?;
        let name = named(id)
            .or_else(|| sources.draft_name.map(str::to_owned))
            .unwrap_or_default();
        return Some((id, name));
    }
    if let Some((id, name)) = sources.banner {
        return Some((id, name.to_owned()));
    }
    if let Some((id, name)) = sources.last.filter(|(id, _)| *id != 0) {
        return Some((id, name.to_owned()));
    }
    let recent = sources.recent?;
    Some((recent, named(recent).unwrap_or_default()))
}

/// The text of `#champ`: the champion's name, or the no-pick label.
pub fn banner_text(champion: Option<&(i64, String)>, lang: crate::i18n::Lang) -> String {
    match champion {
        Some((_, name)) if !name.is_empty() => name.clone(),
        _ => crate::i18n::t("banner.noPick", lang).into_owned(),
    }
}

/// The autoscale zoom of ui/index.html fit(): `z = 0.4·w/1080 + 0.6·h/720`,
/// `zoom = max(1, round(100 · min(2, w/1080, z)) / 100)`. The `w/1080` term
/// inside the min is the D-48 cap: the effective width never drops below the
/// 1080 px design base, so tall narrow windows do not squeeze the layout.
pub fn autoscale_zoom(width: f64, height: f64) -> f64 {
    let z = (width / 1080.0) * 0.4 + (height / 720.0) * 0.6;
    let capped = (width / 1080.0).min(2.0).min(z);
    (js_round(capped * 100.0) / 100.0).max(1.0)
}

/// `animOn` of ui/theme.js: absent or "1" keeps animations on, only "0" turns
/// them off (the no-anim class on <html>).
pub fn anim_enabled(stored: Option<&str>) -> bool {
    stored != Some("0")
}

/// `autoscaleOn` of ui/theme.js: the `?scale=0|1` query flag overrides the
/// stored `uiAutoscale_v1` setting ("0" off, everything else on).
pub fn autoscale_enabled(url_flag: Option<bool>, stored: Option<&str>) -> bool {
    url_flag.unwrap_or_else(|| stored != Some("0"))
}

/// The connection badge of `listen("status")` in main.js: "on" only while the
/// source reports "connected".
pub fn badge_is_on(state: &str) -> bool {
    state == "connected"
}
