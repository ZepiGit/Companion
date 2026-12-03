//! Context helpers from the `LolData` global (`ui/shared.js`): the shared
//! name key, role normalisation and the game-context admission. The context
//! logic used to live a second time in `src-tauri/src/game_context.rs`; that
//! file now forwards here, and the golden file `tests/golden/context.json`
//! pins both sides to the running JS.

use serde::Serialize;
use serde_json::Value;

/// ui/shared.js:19 — lowercase the input, then strip apostrophes, whitespace,
/// hyphens and periods. Item names and champion names share this normalized
/// key space (search, cache keys, provider matching).
///
/// The JS regex class `['’\s\-.]` strips the ECMAScript `\s` set, which is
/// NOT `char::is_whitespace()`: JS includes U+FEFF but not U+0085. The set is
/// therefore spelled out to keep golden parity instead of reusing the Rust
/// predicate.
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| !is_js_whitespace(*c) && !matches!(*c, '\'' | '’' | '-' | '.'))
        .collect()
}

/// The ECMAScript `\s` character class (WhiteSpace plus U+FEFF, per spec).
pub(crate) fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// ui/shared.js:25 — trim, fold to upper case, then the provider aliases:
/// BOT/BOTTOM = ADC, UTILITY = SUPPORT, MIDDLE = MID. Unknown values pass
/// through unchanged ("AUTO" stays "AUTO"), so a caller can tell a known lane
/// from an explicit non-lane. The case folding is Unicode to match JS
/// `toUpperCase`; the former backend-only variant folded ASCII only, which
/// never mattered because lane names arrive ASCII.
pub fn normalize_role(value: &str) -> String {
    let role = value.trim().to_uppercase();
    match role.as_str() {
        "BOT" | "BOTTOM" => "ADC".to_owned(),
        "UTILITY" => "SUPPORT".to_owned(),
        "MIDDLE" => "MID".to_owned(),
        _ => role,
    }
}

/// The five canonical roles of ui/shared.js (`DRAFT_POSITIONS`). The context
/// keeps a position only inside this set, so this filter — not the alias
/// pass-through — decides what a context's `role` field can carry. The former
/// backend `role()` had exactly this shape; src-tauri now forwards to it.
pub fn canonical_role(value: &str) -> Option<&'static str> {
    match normalize_role(value).as_str() {
        "TOP" => Some("TOP"),
        "JUNGLE" => Some("JUNGLE"),
        "MID" => Some("MID"),
        "ADC" => Some("ADC"),
        "SUPPORT" => Some("SUPPORT"),
        _ => None,
    }
}

/// A mode identity is an admission, not a recommendation. Raw values are kept
/// for diagnostics. Foreign or unknown queues never map to Rift.
/// (Moved verbatim from `src-tauri/src/game_context.rs`.)
pub fn mode(queue: Option<i64>, raw: &str) -> &'static str {
    let raw = raw.trim().to_ascii_uppercase();
    let queued = match queue {
        Some(400 | 420 | 430 | 440 | 480 | 490 | 700 | 830 | 840 | 850 | 870 | 880 | 890) => "RIFT",
        Some(450 | 720) => "ARAM",
        Some(2400 | 3270) => "MAYHEM",
        Some(1700 | 1710 | 1740) => "ARENA",
        Some(_) => return "UNKNOWN",
        None => "",
    };
    let named = match raw.as_str() {
        "SWIFTPLAY" if queue == Some(480) => "RIFT",
        "KIWI" | "MAYHEM" => "MAYHEM",
        "CHERRY" | "ARENA" => "ARENA",
        "ARAM" => "ARAM",
        "CLASSIC" | "RIFT" | "SR" => "RIFT",
        "" => "",
        _ => return "UNKNOWN",
    };
    if !queued.is_empty() {
        // In some lobbies the LCU still reports Mayhem as ARAM. The known queue
        // wins. Conflicting Arena or Rift evidence stays invalid.
        if named.is_empty() || named == queued || (queued == "MAYHEM" && named == "ARAM") {
            return queued;
        }
        return "UNKNOWN";
    }
    if named == "RIFT" || named.is_empty() {
        "UNKNOWN"
    } else {
        named
    }
}

/// Map-11 fallback for the queue-less path: Summoner's Rift Classic without a
/// queue id, and the Practice Tool, which the client reports as
/// `PRACTICETOOL` on map 11 with no queue. Both are a Summoner's Rift game, so
/// builds, runes and the item overlay apply.
///
/// The JS side normalises first (`gameMode.trim().toUpperCase()`, ui/shared.js:36)
/// and only then compares; compare the normalized form here too, or
/// `" classic "` loses its RIFT admission.
pub fn mode_with_map(queue: Option<i64>, raw: &str, map: Option<i64>) -> &'static str {
    let raw = raw.trim();
    if queue.is_none()
        && map == Some(11)
        && (raw.eq_ignore_ascii_case("CLASSIC") || raw.eq_ignore_ascii_case("PRACTICETOOL"))
    {
        "RIFT"
    } else {
        mode(queue, raw)
    }
}

/// The normalized game context, JSON-identical to `LolData.normalizeContext`
/// (ui/shared.js:34): same key set, `null` for absent values, `gameMode`
/// echoes the raw input for diagnostics. The applicability flags gate the
/// runes and augments features by mode identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameContext {
    pub champion_id: Option<i64>,
    pub mode: &'static str,
    pub queue_id: Option<i64>,
    pub game_mode: String,
    pub mode_variant: Option<String>,
    pub map_id: Option<i64>,
    pub role: Option<&'static str>,
    pub region: Option<String>,
    pub tier: Option<String>,
    pub source_patch: Option<String>,
    pub asset_version: Option<String>,
    pub runes_applicable: bool,
    pub augments_applicable: bool,
}

/// ui/shared.js:34 — normalizes queue id, game mode, map and position into
/// the mode identity plus applicability flags. A known queue wins over a
/// conflicting gameMode name (some lobbies still report Mayhem as ARAM);
/// without a queue only ARAM, Mayhem and Arena admit themselves, and Rift
/// additionally needs the queue-less Summoner's Rift map id. The position is
/// kept only in Rift and only inside the canonical role set.
pub fn normalize_context(input: &Value) -> GameContext {
    // JS numbers are doubles: `Number.isInteger(1.0)` is true, and serde's
    // `as_i64` rejects a float-backed integer. Route through the shared
    // `Number.isInteger` port so `1.0` normalises like in the browser.
    let queue_id = crate::overlay::js_integer(&input["queueId"]).map(|n| n as i64);
    let game_mode = input["gameMode"].as_str().unwrap_or("").to_owned();
    let map_id = crate::overlay::js_integer(&input["mapId"]).map(|n| n as i64);
    let mode = mode_with_map(queue_id, &game_mode, map_id);
    let role = if mode == "RIFT" {
        canonical_role(input["position"].as_str().unwrap_or(""))
    } else {
        None
    };
    GameContext {
        champion_id: crate::overlay::js_integer(&input["championId"])
            .map(|n| n as i64)
            .filter(|id| *id > 0),
        mode,
        queue_id,
        game_mode,
        mode_variant: input["modeVariant"].as_str().map(str::to_owned),
        map_id,
        role,
        region: input["region"].as_str().map(str::to_owned),
        tier: input["tier"].as_str().map(str::to_owned),
        source_patch: input["sourcePatch"].as_str().map(str::to_owned),
        asset_version: input["assetVersion"].as_str().map(str::to_owned),
        runes_applicable: mode == "RIFT" || mode == "ARAM",
        augments_applicable: mode == "MAYHEM" || mode == "ARENA",
    }
}
