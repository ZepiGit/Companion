//! What `renderLivePanel(rec, champ)` puts into the cards of the live board:
//! the source switch of a pro favourite, the hidden data line, the rune
//! pages, the skill order, the two spell combos, the power spikes, the
//! hidden item groups, the build variants of the alternative modes and the
//! source notes of four cards. Every view is built when the old page builds
//! its DOM, with the catalog and the language of that moment.

use serde_json::{json, Value};

use crate::assets_url::{Assets, ChampionAsset};
use crate::format::pct;
use crate::i18n::{t, Lang};
use crate::items::ItemDb;
use crate::rec_model::{
    recommendation_mode, runes_view, skills_view, CardView, IconPart, Img, OptionRow, RenderCtx,
    RunesView, SkillsView, Stat,
};
use crate::shell::Mode;

/// The source switch over a pro favourite (`#live-source`). Its buttons stay
/// in the hidden bar when the next render has no favourite.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SourceBar {
    pub hidden: bool,
    /// `(id, label, on)` of each button.
    pub buttons: Vec<(String, String, bool)>,
}

/// `#live-skills`: the grid, or the no-data card.
#[derive(Debug, Clone, PartialEq)]
pub enum SkillsHost {
    Empty,
    Grid(SkillsView),
    Card(CardView),
}

/// One combo of the spell card.
#[derive(Debug, Clone, PartialEq)]
pub struct SpellCombo {
    pub active: bool,
    pub icons: Vec<Img>,
    pub names: String,
    pub note: String,
    pub pick: Option<String>,
    pub wr: Option<String>,
}

/// One row of the power spikes.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerRow {
    pub img: Img,
    pub name: String,
    pub value: String,
}

/// One group of the hidden item host (`renderItemsInto`).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemGroup {
    pub label: String,
    pub rows: Vec<OptionRow>,
}

/// One card of the live build variants.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveVariant {
    pub primary: bool,
    pub name: String,
    pub stat: Option<Stat>,
    pub icons: Vec<IconPart>,
}

/// The source note of a card (`details.data-source-note`): appended at the
/// first render and refilled at every later one.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub summary: String,
    pub text: String,
}

/// The cards with a source note, in the order of the old renderer.
pub const NOTE_CARDS: [(&str, &str); 4] = [
    ("live-runes-card", "runePages"),
    ("live-spells-card", "spells"),
    ("live-skills-card", "skills"),
    ("live-power-card", "core"),
];

/// What the cards of the live board hold.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelView {
    /// `liveSource`: the favourite (`"fav"`) or the recommendation (`"rec"`).
    pub live_source: String,
    pub source: SourceBar,
    /// `#live-rec-meta`.
    pub meta: String,
    pub runes: RunesView,
    pub skills: SkillsHost,
    /// `#live-spells`: the combos, or an empty host.
    pub spells: Vec<SpellCombo>,
    pub power_meta: String,
    pub power: Vec<PowerRow>,
    pub items: Vec<ItemGroup>,
    /// `#live-variants[hidden]` and its cards.
    pub variants_hidden: bool,
    pub variants: Vec<LiveVariant>,
    pub notes: [Option<Note>; 4],
    /// `#live-act-save[hidden]`.
    pub save_hidden: bool,
    /// The recommendation the source switch renders again with, and its
    /// champion.
    pub rec: Option<Value>,
    pub champion: Option<i64>,
    /// How often the panel was rendered: every render builds the hosts anew.
    pub renders: u64,
    /// How often the rune hosts, the source switch and the variant list were
    /// built anew (each has its own condition).
    pub runes_renders: u64,
    pub source_renders: u64,
    pub variants_renders: u64,
    /// `#live-augments[hidden]` and the champion-tier rows
    /// (`renderLiveAugmentList`). A source that does not match, an empty
    /// list and a failed request stay visible as their state card.
    pub augments_hidden: bool,
    pub augments: Vec<LiveAugment>,
    pub augment_state: Option<&'static str>,
}

/// One row of `#live-augments-list` (`renderLiveAugmentList`).
#[derive(Debug, Clone, PartialEq)]
pub struct LiveAugment {
    pub name: String,
    pub tier: String,
    /// `overlay.augments.championTierShort` or `overlay.augments.modeTierShort`.
    pub scope_key: &'static str,
}

impl Default for PanelView {
    fn default() -> Self {
        Self {
            live_source: "fav".to_owned(),
            source: SourceBar::default(),
            meta: "\u{2013}".to_owned(),
            runes: RunesView {
                tabs: None,
                shown: 0,
                page: None,
                pages: Vec::new(),
                builds: 0,
                // Without pages nothing is built in it; a render replaces it.
                lang: Lang::En,
            },
            skills: SkillsHost::Empty,
            spells: Vec::new(),
            power_meta: String::new(),
            power: Vec::new(),
            items: Vec::new(),
            variants_hidden: true,
            variants: Vec::new(),
            notes: [None, None, None, None],
            save_hidden: false,
            rec: None,
            champion: None,
            renders: 0,
            runes_renders: 0,
            source_renders: 0,
            variants_renders: 0,
            augments_hidden: true,
            augments: Vec::new(),
            augment_state: None,
        }
    }
}

/// JS truthiness.
pub(crate) fn truthy(value: Option<&Value>) -> bool {
    value.is_some_and(crate::builds_model::truthy)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn finite(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|v| v.is_finite())
}

/// `String(x)` of an id.
fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), crate::format::js_number_string),
        other => other.to_string(),
    }
}

/// `LolData.getFavoriteBuild(champId)`: the favourite build of a champion and
/// its index.
pub fn favorite_build(builds: Option<&Value>, champion: Option<i64>) -> Option<(Value, usize)> {
    let champion = champion?;
    let list = builds?
        .get("perChamp")?
        .get(champion.to_string())?
        .get("builds")?
        .as_array()?;
    let index = list.iter().position(|build| truthy(build.get("fav")))?;
    Some((list[index].clone(), index))
}

/// `recFromPro(pro)`: a recommendation-like object from a saved pro build.
pub fn rec_from_pro(pro: &Value) -> Value {
    let order: Vec<Value> = list(pro, "skillOrder")
        .iter()
        .filter(|key| truthy(Some(key)))
        .cloned()
        .collect();
    let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
    let mut priority: Vec<String> = Vec::new();
    for key in &order {
        let key = text_of(key);
        if key == "R" {
            continue;
        }
        let count = counts.entry(key.clone()).or_default();
        *count += 1;
        if *count == 5 && !priority.contains(&key) {
            priority.push(key);
        }
    }
    for key in ["Q", "W", "E"] {
        if !priority.iter().any(|known| known == key) {
            priority.push(key.to_owned());
        }
    }
    let runes = pro
        .get("runes")
        .filter(|r| truthy(Some(r)))
        .cloned()
        .unwrap_or(json!({}));
    let or_empty = |key: &str| {
        runes
            .get(key)
            .filter(|value| truthy(Some(value)))
            .cloned()
            .unwrap_or(json!([]))
    };
    let spells = list(pro, "spells");
    let final_build = list(pro, "finalBuild");
    json!({
        "provider": "ProBuild",
        "position": "",
        "patch": "",
        "runePages": [{ "runes": or_empty("primary"), "secondary": or_empty("secondary"), "shards": or_empty("shards") }],
        "spells": if spells.is_empty() { json!([]) } else { json!([{ "ids": spells }]) },
        "skills": { "priority": priority, "order": order },
        "starter": [],
        "core": if final_build.is_empty() { json!([]) } else { json!([{ "ids": final_build }]) },
        "boots": [],
        "late": [],
    })
}

/// `renderLiveSpellCombos(rec)`: at most two combos.
pub fn spell_combos(assets: &Assets, rec: &Value, lang: Lang) -> Vec<SpellCombo> {
    list(rec, "spells")
        .iter()
        .take(2)
        .enumerate()
        .map(|(index, combo)| {
            let mut names = Vec::new();
            let icons = list(combo, "ids")
                .iter()
                .map(|id| {
                    let spell = id
                        .as_i64()
                        .and_then(|id| assets.spells.as_ref()?.get(&id))
                        .filter(|spell| !spell.name.is_empty());
                    let name = spell.map_or_else(|| text_of(id), |spell| spell.name.clone());
                    names.push(name.clone());
                    Img::new(
                        id.as_i64().and_then(|id| assets.spell_icon_url(id)),
                        None,
                        Some(&name),
                    )
                })
                .collect();
            SpellCombo {
                active: index == 0,
                icons,
                names: names.join(" \u{b7} "),
                note: t("live.spellRationale", lang).into_owned(),
                pick: finite(combo.get("pickRate")).map(pct),
                wr: finite(combo.get("winRate")).map(pct),
            }
        })
        .collect()
}

/// `renderLivePowerSpikes(rec)`: the first core and the late items, at most
/// four distinct ones, with the meta tag of the first core.
pub fn power_spikes(
    assets: &Assets,
    db: Option<&ItemDb>,
    rec: &Value,
    lang: Lang,
) -> (String, Vec<PowerRow>) {
    let primary = list(rec, "core").first();
    let mut candidates: Vec<Value> = primary
        .map(|core| list(core, "ids").to_vec())
        .unwrap_or_default();
    candidates.extend(list(rec, "late").iter().cloned());
    let mut seen: Vec<String> = Vec::new();
    let ids: Vec<Value> = candidates
        .into_iter()
        .filter(|id| {
            if !truthy(Some(id)) {
                return false;
            }
            let key = text_of(id);
            if seen.contains(&key) {
                return false;
            }
            seen.push(key);
            true
        })
        .take(4)
        .collect();
    if ids.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut meta = String::new();
    if let Some(primary) = primary {
        let wr = finite(primary.get("winRate"));
        let games = primary.get("games").filter(|games| truthy(Some(games)));
        if wr.is_some() || games.is_some() {
            let mut parts = Vec::new();
            if recommendation_mode(rec) != "ARENA" {
                if let Some(wr) = wr {
                    parts.push(pct(wr));
                }
            }
            if let Some(games) = games.and_then(Value::as_f64) {
                parts.push(format!(
                    "{} {}",
                    crate::rec_model::locale_number(games, lang),
                    t("stat.games", lang)
                ));
            }
            meta = parts.join(" \u{b7} ");
        }
    }
    let rows = ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let number = id.as_i64();
            let item = number.and_then(|id| db?.item(id));
            let fallback = format!("Item {}", text_of(id));
            let name = item
                .map(|item| item.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or(fallback);
            let url =
                number.and_then(|id| assets.icon_url(id).or_else(|| assets.item_icon_url(id)));
            let value = match item.map(|item| item.gold).filter(|gold| *gold != 0) {
                Some(gold) => format!("{} g", crate::builds_model::grouped_number(gold, lang)),
                None => format!("#{}", index + 1),
            };
            PowerRow {
                img: Img::new(url, None, Some(&name)),
                name,
                value,
            }
        })
        .collect();
    (meta, rows)
}

/// `renderItemsInto($("live-items"), rec)`.
pub fn item_groups(ctx: &RenderCtx<'_>, rec: &Value) -> Vec<ItemGroup> {
    let late = list(rec, "late");
    let situational = if late.is_empty() {
        Vec::new()
    } else {
        vec![json!({ "ids": late })]
    };
    let arena = recommendation_mode(rec) == "ARENA";
    [
        ("items.starting", list(rec, "starter").to_vec()),
        ("rec.variants", list(rec, "core").to_vec()),
        ("items.completed", list(rec, "boots").to_vec()),
        ("items.prismatic", list(rec, "prism").to_vec()),
        ("items.situational", situational),
    ]
    .into_iter()
    .filter(|(_, rows)| !rows.is_empty())
    .map(|(label, rows)| ItemGroup {
        label: t(label, ctx.lang).into_owned(),
        rows: crate::rec_model::item_options_for(ctx, &rows, arena),
    })
    .collect()
}

/// `renderLiveBuildVariants(rec)`: up to three cores of an alternative mode,
/// shown only with at least two. `mode` is the selected browse mode.
pub fn live_variants(ctx: &RenderCtx<'_>, rec: &Value) -> Option<Vec<LiveVariant>> {
    let mode = recommendation_mode(rec);
    let alt = matches!(mode.as_str(), "ARAM" | "MAYHEM" | "ARENA");
    let cores: Vec<&Value> = list(rec, "core").iter().take(3).collect();
    if !alt || cores.len() < 2 {
        return None;
    }
    let arena = mode == "ARENA";
    let with_arrow = ctx.mode != Mode::Mayhem;
    Some(
        cores
            .iter()
            .enumerate()
            .map(|(index, core)| {
                let has_stats = finite(core.get("winRate")).is_some() || truthy(core.get("games"));
                let stats = if arena {
                    let mut copy = (*core).clone();
                    if let Some(object) = copy.as_object_mut() {
                        object.insert("winRate".to_owned(), Value::Null);
                    }
                    copy
                } else {
                    (*core).clone()
                };
                LiveVariant {
                    primary: index == 0,
                    name: t("live.variantN", ctx.lang).replacen("{n}", &(index + 1).to_string(), 1),
                    stat: has_stats.then(|| crate::rec_model::stat_tag_of(&stats, true, ctx.lang)),
                    icons: crate::rec_model::icon_row_of(ctx, list(core, "ids"), with_arrow),
                }
            })
            .collect(),
    )
}

/// The text of a source note (`sourceText` of `renderRecommendationProvenance`).
pub fn source_text(rec: &Value, section: &str, lang: Lang) -> String {
    let entry = rec
        .get("provenance")
        .and_then(|provenance| provenance.get(section))
        .cloned()
        .unwrap_or(json!({}));
    let context = rec.get("context").cloned().unwrap_or(Value::Null);
    let pick = |own: Option<&Value>, fallback: Option<&Value>| -> Option<String> {
        if truthy(own) {
            own.map(text_of)
        } else if truthy(fallback) {
            fallback.map(text_of)
        } else {
            None
        }
    };
    let patch = pick(entry.get("patch"), rec.get("patch"))
        .unwrap_or_else(|| t("rec.patchUnknown", lang).into_owned());
    let stale = truthy(entry.get("stale")) || truthy(rec.get("stale"));
    let parts = [
        pick(entry.get("provider"), rec.get("provider")),
        Some(patch),
        pick(entry.get("region"), context.get("region")),
        pick(entry.get("tier"), context.get("tier")),
        pick(entry.get("queue"), context.get("queue")),
        stale.then(|| t("rec.metaStale", lang).into_owned()),
        (rec.get("patchStatus").and_then(Value::as_str) == Some("stale"))
            .then(|| t("rec.patchOutdated", lang).into_owned()),
    ];
    parts
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// The meta line of the panel: the favourite's name, or the champion and the
/// lane of the recommendation.
pub fn meta_line(champ: &ChampionAsset, rec: &Value) -> String {
    let position = rec
        .get("position")
        .filter(|position| truthy(Some(position)))
        .map(text_of)
        .unwrap_or_default();
    format!("{} {position}", champ.name).trim().to_owned()
}

/// `renderSkillsInto($("live-skills"), rec, champ, head)`.
pub fn skills_host(assets: &Assets, rec: &Value, champ: &ChampionAsset, lang: Lang) -> SkillsHost {
    match skills_view(assets, rec, Some(champ), lang) {
        Some(view) => SkillsHost::Grid(view),
        None => SkillsHost::Card(CardView::section_unavailable()),
    }
}

/// `renderRunesInto($("live-runes"), rec, head)`.
pub fn runes_of(assets: &Assets, rec: &Value, lang: Lang) -> RunesView {
    runes_view(assets, rec, lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pro_build_turns_into_a_recommendation_with_its_maxed_skills_first() {
        let pro = json!({
            "runes": { "primary": [8112], "secondary": [8226], "shards": [5008] },
            "spells": [4, 14],
            "skillOrder": ["Q", "E", "W", "E", "E", "R", "E", "E", "W", null, "Q"],
            "finalBuild": [6655],
        });
        let rec = rec_from_pro(&pro);
        assert_eq!(rec["skills"]["priority"], json!(["E", "Q", "W"]));
        assert_eq!(rec["skills"]["order"].as_array().map(Vec::len), Some(10));
        assert_eq!(rec["core"], json!([{ "ids": [6655] }]));
        assert_eq!(rec["spells"], json!([{ "ids": [4, 14] }]));
        assert_eq!(rec_from_pro(&json!({}))["spells"], json!([]));
    }

    #[test]
    fn the_source_text_prefers_the_section_and_drops_empty_parts() {
        let rec = json!({
            "provider": "Preview", "patch": "16.18.1", "stale": true,
            "context": { "region": "GLOBAL", "tier": "emerald", "queue": "SR" },
            "provenance": { "core": { "provider": "op.gg", "region": "EUW" } },
        });
        assert_eq!(
            source_text(&rec, "core", Lang::En),
            format!(
                "op.gg \u{b7} 16.18.1 \u{b7} EUW \u{b7} emerald \u{b7} SR \u{b7} {}",
                t("rec.metaStale", Lang::En)
            )
        );
    }
}
