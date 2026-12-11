//! The champion head of the right column (`updateRecChampionHead`) and the
//! data line of the action row with its provenance disclosure
//! (`updateRecActionMeta`, `renderRecommendationProvenance`).

use serde::Serialize;
use serde_json::Value;

use super::context::recommendation_mode;
use super::js::{js_text, or_else, truthy};
use super::render::HiddenSections;
use crate::assets_url::Assets;
use crate::champs_model::RANK_OPTIONS;
use crate::i18n::{t, Lang};
use crate::shell::Mode;

/// The head: portrait, name and the context line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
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
#[allow(clippy::too_many_arguments)]
pub fn head_view(
    previous: &HeadView,
    champion: Option<i64>,
    rec: Option<&Value>,
    input: &str,
    mode: Mode,
    rec_pos: &str,
    rec_tier: &str,
    assets: &Assets,
    lang: Lang,
) -> HeadView {
    let Some(champion) = champion else {
        return HeadView {
            hidden: true,
            ..previous.clone()
        };
    };
    let name = assets
        .champs
        .as_ref()
        .and_then(|champs| champs.get(&champion))
        .map(|champ| champ.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| input.to_owned());
    let map = match mode {
        Mode::Aram | Mode::Mayhem => "Howling Abyss",
        Mode::Arena => "Rings of Wrath",
        Mode::Rift => "Summoner's Rift",
    };
    let mut parts = vec![map.to_owned()];
    let position = rec
        .map(|rec| text_at(rec, &["position"]))
        .filter(|position| truthy(position))
        .map_or_else(|| rec_pos.to_owned(), js_text);
    if let Some(key) = role_key(&position) {
        let label = t(key, lang);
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
        None => Some(rec_tier.to_owned()).filter(|tier| !tier.is_empty()),
    };
    if mode == Mode::Rift {
        if let Some(tier) = &tier {
            parts.push(rank_label(tier, lang).unwrap_or_else(|| tier.clone()));
        }
    }
    if let Some(region) = rec
        .map(|rec| text_at(rec, &["context", "region"]))
        .filter(|region| truthy(region))
    {
        parts.push(js_text(region));
    }
    if let Some(patch) = rec
        .map(|rec| text_at(rec, &["patch"]))
        .filter(|patch| truthy(patch))
    {
        parts.push(t("rec.metaPatch", lang).replacen("{patch}", &js_text(patch), 1));
    }
    HeadView {
        hidden: false,
        icon: assets.champ_icon_url(champion),
        name,
        context: parts.join(" \u{b7} "),
    }
}

/// The provenance disclosure: one `dt`/`dd` pair per section that has data,
/// and the status of each section the mode has no source for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Provenance {
    pub summary: String,
    pub rows: Vec<(String, String)>,
}

/// The data line of the action row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MetaView {
    pub text: String,
    pub provenance: Option<Provenance>,
}

fn mode_label(mode: &str, lang: Lang) -> String {
    t(
        match mode {
            "RIFT" => "queue.rift",
            "ARAM" => "queue.aram",
            "MAYHEM" => "queue.mayhem",
            "ARENA" => "queue.arena",
            _ => "queue.unknown",
        },
        lang,
    )
    .into_owned()
}

const PROVENANCE_LABELS: [(&str, &str); 9] = [
    ("runePages", "rec.runes"),
    ("spells", "rec.spells"),
    ("skills", "rec.skills"),
    ("starter", "items.starting"),
    ("boots", "items.boots"),
    ("core", "rec.variants"),
    ("late", "items.completed"),
    ("itemRecommendations", "rec.itemTiers"),
    ("itemPopularity", "builds.itemPopularity"),
];

/// `sourceText(entry)`: provider, patch, region, rank, queue, the offline
/// mark and the outdated mark, the section's own values first.
fn source_text(rec: &Value, entry: &Value, lang: Lang) -> String {
    let field = |key: &str, fallback: &Value| -> Value {
        or_else(text_at(entry, &[key]), fallback).clone()
    };
    let patch_unknown = Value::String(t("rec.patchUnknown", lang).into_owned());
    let patch = {
        let own = text_at(entry, &["patch"]);
        if truthy(own) {
            own.clone()
        } else {
            or_else(text_at(rec, &["patch"]), &patch_unknown).clone()
        }
    };
    let stale = truthy(text_at(entry, &["stale"])) || truthy(text_at(rec, &["stale"]));
    let parts = [
        field("provider", text_at(rec, &["provider"])),
        patch,
        field("region", text_at(rec, &["context", "region"])),
        field("tier", text_at(rec, &["context", "tier"])),
        field("queue", text_at(rec, &["context", "queue"])),
        Value::String(if stale {
            t("rec.metaStale", lang).into_owned()
        } else {
            String::new()
        }),
        Value::String(
            if text_at(rec, &["patchStatus"]).as_str() == Some("stale") {
                t("rec.patchOutdated", lang).into_owned()
            } else {
                String::new()
            },
        ),
    ];
    parts
        .iter()
        .filter(|part| truthy(part))
        .map(js_text)
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// `updateRecActionMeta(rec)` without the head: the data line and its
/// provenance.
pub fn meta_view(rec: &Value, hidden: &HiddenSections, lang: Lang) -> MetaView {
    let mode = recommendation_mode(rec);
    let mut parts = vec![
        match text_at(rec, &["patch"]) {
            patch if truthy(patch) => {
                t("rec.metaPatch", lang).replacen("{patch}", &js_text(patch), 1)
            }
            _ => t("rec.patchUnknown", lang).into_owned(),
        },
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
        let entry = text_at(rec, &["provenance", section]);
        rows.push((t(label, lang).into_owned(), source_text(rec, entry, lang)));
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
