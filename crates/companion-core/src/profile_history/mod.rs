//! The match history of the profile tab: the row of a match, its performance
//! chart, the detail panel (rune board, skill order, gold curve, both teams)
//! and the rules around them — where the list comes from, which note it
//! shows, how many details the session keeps (`ui/profile-view.js`
//! `matchRow`…`mdPlayerDetailStrip`, `perfChartV2`; `ui/main.js` the history
//! block and the timeline caches).
//!
//! Everything here is data in, data out: the clock and the language arrive as
//! arguments, the catalog of icons as [`Assets`], and the texts the UI
//! translates are composed through a caller-supplied translator, never
//! through a global. The golden cases (`tools/oracle/cases/profile_history.mjs`)
//! record the running JS, so the Dioxus tab and the tests drive the very same
//! functions.

pub mod cache;
pub mod data;
pub mod detail;
pub mod field;
pub mod gold;
pub mod perf;
pub mod row;
pub mod runes;
pub mod skills;
pub mod source;
pub mod time;

use serde_json::Value;

use crate::assets_url::Assets;

/// One element of an inline SVG: the tag and every attribute in the order the
/// JS sets them. The components render exactly these, and the golden cases
/// record the same attributes.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgShape {
    pub tag: &'static str,
    pub attrs: Vec<(&'static str, String)>,
}

impl SvgShape {
    pub fn new(tag: &'static str, attrs: &[(&'static str, &str)]) -> Self {
        Self {
            tag,
            attrs: attrs
                .iter()
                .map(|(name, value)| (*name, (*value).to_owned()))
                .collect(),
        }
    }

    /// A horizontal guide line of a chart.
    pub fn guide(width: f64, y: &str) -> Self {
        Self::new(
            "line",
            &[
                ("x1", "0"),
                ("y1", y),
                ("x2", &crate::format::js_number_string(width)),
                ("y2", y),
                ("stroke", "var(--line)"),
                ("stroke-width", "1"),
            ],
        )
    }
}

/// An image the way `imgEl(url, cls, title)` builds it: the URL is unknown
/// while the catalog is not loaded (the image then carries no `src` and hides
/// itself), the title doubles as the alternative text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub url: Option<String>,
    pub title: String,
}

/// The stat shard names the old UI shows (`LolData.SHARDS`).
pub fn shard_name(id: i64) -> Option<&'static str> {
    match id {
        5001 => Some("HP-Skal."),
        5002 => Some("R\u{fc}stung"),
        5003 => Some("MR"),
        5005 => Some("AS"),
        5007 => Some("F\u{e4}higkeits-Tempo"),
        5008 => Some("Adaptive Kraft"),
        5010 => Some("Tempo"),
        5011 => Some("HP"),
        5013 => Some("Z\u{e4}higkeit"),
        _ => None,
    }
}

/// The three rows of stat shard options (`LolData.SHARD_ROWS`): repeated ids
/// across the rows are part of the Riot contract.
pub const SHARD_ROWS: [[i64; 3]; 3] = [[5008, 5005, 5007], [5008, 5010, 5001], [5011, 5013, 5001]];

/// A shard's label: its name, or `Shard <id>` for an unknown one.
pub fn shard_label(id: i64) -> String {
    shard_name(id).map_or_else(|| format!("Shard {id}"), str::to_owned)
}

/// The name a rune carries in the loaded catalog (`LolData.runes?.[id]?.name`).
pub fn rune_name(assets: &Assets, id: i64) -> Option<&str> {
    assets
        .runes
        .as_ref()?
        .get(&id)
        .map(|rune| rune.name.as_str())
        .filter(|name| !name.is_empty())
}

/// The icon of a rune: its URL (unknown while the rune is not in the
/// catalog) and its name.
pub fn rune_icon(assets: &Assets, id: i64) -> Icon {
    Icon {
        url: assets.rune_icon_url(id),
        title: rune_name(assets, id).unwrap_or_default().to_owned(),
    }
}

/// JS `Number(value)` for the JSON types the payloads can carry: a number
/// as it is, a string parsed like a numeric literal (blank is 0), `true` and
/// `null` as 1 and 0, everything else NaN.
pub fn js_to_number(value: &Value) -> f64 {
    match value {
        Value::Number(number) => number.as_f64().unwrap_or(f64::NAN),
        Value::String(text) => {
            let trimmed = crate::profile_overview::js_trim(text);
            if trimmed.is_empty() {
                0.0
            } else {
                trimmed.parse().unwrap_or(f64::NAN)
            }
        }
        Value::Bool(true) => 1.0,
        Value::Bool(false) | Value::Null => 0.0,
        _ => f64::NAN,
    }
}
