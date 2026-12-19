//! The champion head of the right column (`updateRecChampionHead`) and the
//! data line of the action row with its provenance disclosure
//! (`updateRecActionMeta`, `renderRecommendationProvenance`).

#[cfg(test)]
use serde_json::json;
use serde_json::Value;

use super::chain::PageInputs;
use super::context::recommendation_mode;
use super::js::{js_text, truthy};
use super::render::HiddenSections;
use crate::champs_model::RANK_OPTIONS;
use crate::i18n::{t, Lang};
use crate::live_board::mayhem::mode_label;
use crate::shell::Mode;

/// The head: portrait, name and the context line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadView {
    pub hidden: bool,
    pub icon: Option<String>,
    pub name: String,
    pub context: String,
}

pub(super) fn role_key(position: &str) -> Option<&'static str> {
    match position.to_uppercase().as_str() {
        "TOP" => Some("pos.top"),
        "JUNGLE" => Some("pos.jungle"),
        "MID" | "MIDDLE" => Some("pos.mid"),
        "ADC" | "BOTTOM" => Some("pos.adc"),
        "SUPPORT" | "UTILITY" => Some("pos.sup"),
        _ => None,
    }
}

/// The label of a rank option (`RANK_OPTIONS[i].label()`).
pub(crate) fn rank_label(value: &str, lang: Lang) -> Option<String> {
    let option = RANK_OPTIONS.iter().find(|option| option.value == value)?;
    Some(match option.label {
        Some(label) => label.to_owned(),
        None => t("champions.tier.all", lang).into_owned(),
    })
}

fn text_at<'a>(value: &'a Value, path: &[&str]) -> &'a Value {
    path.iter()
        .try_fold(value, |value, key| value.get(*key))
        .unwrap_or(&Value::Null)
}

/// `updateRecChampionHead(rec)`. Without a champion the head only hides and
/// keeps what it showed (`previous`). `input` is the text of `#rec-champ`,
/// the name of a champion the catalog does not know.
pub(super) fn head_view(
    previous: &HeadView,
    champion: Option<i64>,
    rec: Option<&Value>,
    page: &PageInputs<'_>,
) -> HeadView {
    let Some(champion) = champion else {
        return HeadView {
            hidden: true,
            ..previous.clone()
        };
    };
    let name = page
        .assets
        .champs
        .as_ref()
        .and_then(|champs| champs.get(&champion))
        .map(|champ| champ.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| page.input.to_owned());
    let map = match page.mode {
        Mode::Aram | Mode::Mayhem => "Howling Abyss",
        Mode::Arena => "Rings of Wrath",
        Mode::Rift => "Summoner's Rift",
    };
    let mut parts = vec![map.to_owned()];
    let position = rec
        .map(|rec| text_at(rec, &["position"]))
        .filter(|position| truthy(position))
        .map_or_else(|| page.rec_pos.to_owned(), js_text);
    if let Some(key) = role_key(&position) {
        let label = t(key, page.lang);
        parts.push(if label.is_empty() {
            position.clone()
        } else {
            label.into_owned()
        });
    }
    let tier = match rec {
        Some(rec) => Some(text_at(rec, &["context", "tier"]))
            .filter(|tier| truthy(tier))
            .map(js_text),
        None => Some(page.rec_tier.to_owned()).filter(|tier| !tier.is_empty()),
    };
    if page.mode == Mode::Rift {
        if let Some(tier) = &tier {
            parts.push(rank_label(tier, page.lang).unwrap_or_else(|| tier.clone()));
        }
    }
    if let Some(region) = rec
        .map(|rec| text_at(rec, &["context", "region"]))
        .filter(|region| truthy(region))
    {
        parts.push(js_text(region));
    }
    if let Some(patch) = rec.and_then(|rec| patch_text(rec, page.lang)) {
        parts.push(patch);
    }
    HeadView {
        hidden: false,
        icon: page.assets.champ_icon_url(champion),
        name,
        context: parts.join(" \u{b7} "),
    }
}

/// The provenance disclosure: one `dt`/`dd` pair per section that has data,
/// and the status of each section the mode has no source for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub summary: String,
    pub rows: Vec<(String, String)>,
}

/// The data line of the action row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaView {
    pub text: String,
    pub provenance: Option<Provenance>,
}

/// The patch part of a meta line: the `metaPatch` text for a truthy patch,
/// nothing without one (the data line falls back to `patchUnknown`).
fn patch_text(rec: &Value, lang: Lang) -> Option<String> {
    let patch = text_at(rec, &["patch"]);
    truthy(patch).then(|| t("rec.metaPatch", lang).replacen("{patch}", &js_text(patch), 1))
}

const PROVENANCE_LABELS: [(&str, &str); 10] = [
    ("runePages", "rec.runes"),
    ("spells", "rec.spells"),
    ("skills", "rec.skills"),
    ("starter", "items.starting"),
    ("boots", "items.boots"),
    ("core", "rec.variants"),
    ("late", "items.completed"),
    ("itemRecommendations", "rec.itemTiers"),
    ("itemPopularity", "builds.itemPopularity"),
    ("arenaBuild", "rec.arena.picks"),
];

/// `updateRecActionMeta(rec)` without the head: the data line and its
/// provenance.
pub(crate) fn meta_view(rec: &Value, hidden: &HiddenSections, lang: Lang) -> MetaView {
    let mode = recommendation_mode(rec);
    let mut parts = vec![
        patch_text(rec, lang).unwrap_or_else(|| t("rec.patchUnknown", lang).into_owned()),
        mode_label(&mode, lang),
    ];
    // `parts.filter(Boolean)` drops a missing or empty position.
    let position = text_at(rec, &["position"]);
    if mode == "RIFT" && position.as_str() != Some("AUTO") && truthy(position) {
        parts.push(js_text(position));
    }
    for value in [
        text_at(rec, &["context", "region"]),
        text_at(rec, &["context", "tier"]),
    ] {
        if truthy(value) {
            parts.push(js_text(value));
        }
    }
    if truthy(text_at(rec, &["stale"])) {
        parts.push(t("rec.metaStale", lang).into_owned());
    }
    parts.push(
        t(
            match text_at(rec, &["patchStatus"]).as_str() {
                Some("stale") => "rec.patchOutdated",
                Some("current") => "rec.current",
                _ => "rec.freshnessUnknown",
            },
            lang,
        )
        .into_owned(),
    );
    let text = format!(
        "{}: {}",
        t("rec.data", lang),
        parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    );

    let mut rows = Vec::new();
    for (section, label) in PROVENANCE_LABELS {
        let data = text_at(rec, &[section]);
        let present = match data {
            Value::Array(rows) => !rows.is_empty(),
            other => truthy(other),
        };
        if !present {
            continue;
        }
        rows.push((
            t(label, lang).into_owned(),
            crate::live_board::panel::source_text(rec, section, lang),
        ));
    }
    for (label, section, is_hidden) in [
        ("rec.variants", "core", hidden.variants),
        ("items.starting", "starter", hidden.starter),
        ("rec.spells", "spells", hidden.spells),
        ("rec.skills", "skills", hidden.skills),
    ] {
        if !is_hidden {
            continue;
        }
        let state = text_at(rec, &["sections", section]);
        let status = if truthy(state) {
            state
                .get("status")
                .map_or_else(|| "undefined".to_owned(), js_text)
        } else {
            "unavailable".to_owned()
        };
        let reason = text_at(state, &["reason"]);
        let dd = if truthy(reason) {
            format!("{status} ({})", js_text(reason))
        } else {
            status
        };
        rows.push((t(label, lang).into_owned(), dd));
    }
    MetaView {
        text,
        provenance: Some(Provenance {
            summary: t("rec.sources", lang).into_owned(),
            rows,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_build_has_truthful_provenance_row() {
        let rec = json!({
            "patch": "16.25",
            "position": "ARENA",
            "context": {"mode": "ARENA", "queue": "ARENA", "region": "GLOBAL", "tier": "all"},
            "patchStatus": "current",
            "arenaBuild": {"starting": [{"id": 1}]},
            "provenance": {"arenaBuild": {"provider": "blitz.gg", "patch": "16.25", "stale": false}}
        });
        let meta = meta_view(&rec, &HiddenSections::default(), Lang::En);
        let arena = meta
            .provenance
            .expect("provenance")
            .rows
            .into_iter()
            .find(|(label, _)| label == "Arena items and augments")
            .expect("Arena provenance");
        assert!(arena.1.contains("blitz.gg"));
        assert!(arena.1.contains("16.25"));
    }
}
