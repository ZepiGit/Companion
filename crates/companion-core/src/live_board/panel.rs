//! What `renderLivePanel(rec, champ)` puts into the cards of the live board:
//! the source switch of a pro favourite, the hidden data line, the rune
//! pages, the skill order, the two spell combos, the power spikes, the
//! hidden item groups, the build variants of the alternative modes and the
//! shared data status with per-card markers. Every view is built when the old
//! page builds its DOM, with the catalog and the language of that moment.

use serde_json::{json, Value};

use crate::assets_url::{Assets, ChampionAsset};
use crate::format::pct;
use crate::i18n::{t, Lang};
use crate::items::ItemDb;
use crate::live_board::next_buy::item_icon;
use crate::rec_model::{
    finite, games_text, js_text, list, recommendation_mode, skills_view, without_win_rate,
    CardView, IconPart, Img, OptionRow, RenderCtx, RunesView, SkillsView, Stat,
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
    pub id: Option<i64>,
    pub img: Img,
    pub name: String,
    pub value: String,
}

/// One group of the hidden item host (`renderItemsInto`).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemGroup {
    pub is_core: bool,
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

/// Freshness of a recommendation section, derived only from provider facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    Current,
    Stale,
    Unknown,
}

/// A compact source marker shown on a live card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMark {
    pub freshness: Freshness,
    pub text: String,
}

const MARK_CARDS: [(&str, &str); 4] = [
    ("live-runes-card", "runePages"),
    ("live-spells-card", "spells"),
    ("live-skills-card", "skills"),
    ("live-card", "core"),
];

/// The one global live data disclosure and its card markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataStatus {
    pub meta: crate::rec_model::MetaView,
    pub overall: &'static str,
    pub marks: [Option<SourceMark>; MARK_CARDS.len()],
}

impl DataStatus {
    pub fn mark_for(&self, card: &str) -> Option<&SourceMark> {
        let slot = MARK_CARDS.iter().position(|(id, _)| *id == card)?;
        self.marks[slot].as_ref()
    }
}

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
    /// An active alternate-mode game owns the variants and champion tiers.
    pub alt_owned: bool,
    /// `#live-variants[hidden]` and its cards.
    pub variants_hidden: bool,
    pub variants: Vec<LiveVariant>,
    /// One global provenance disclosure and compact per-card source markers.
    pub status: Option<DataStatus>,
    /// `#live-act-save[hidden]`.
    pub save_hidden: bool,
    /// The recommendation the source switch renders again with, and its
    /// champion.
    pub rec: Option<Value>,
    pub champion: Option<i64>,
    /// Evidence-bound Arena direction, target and offer priorities for the active game.
    pub arena_decision: Option<crate::live_board::arena::ArenaDecision>,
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
            alt_owned: false,
            variants_hidden: true,
            variants: Vec::new(),
            status: None,
            save_hidden: false,
            rec: None,
            champion: None,
            arena_decision: None,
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
pub(crate) use crate::js_value::truthy_opt as truthy;

/// `LolData.getFavoriteBuild(champId)`: the favourite build of a champion and
/// its index.
pub(crate) fn favorite_build(
    builds: Option<&Value>,
    champion: Option<i64>,
) -> Option<(Value, usize)> {
    let champion = champion?;
    let container = builds?
        .get("perChamp")?
        .get(champion.to_string())?
        .as_object()?;
    let index = crate::builds_model::favorite_index(container)?;
    let list = container.get("builds")?.as_array()?;
    Some((list[index].clone(), index))
}

/// `recFromPro(pro)`: a recommendation-like object from a saved pro build.
pub(crate) fn rec_from_pro(pro: &Value) -> Value {
    let order: Vec<Value> = list(pro, "skillOrder")
        .iter()
        .filter(|key| truthy(Some(key)))
        .cloned()
        .collect();
    let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
    let mut priority: Vec<String> = Vec::new();
    for key in &order {
        let key = js_text(key);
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
pub(crate) fn spell_combos(
    assets: &Assets,
    rec: &Value,
    lang: Lang,
    rift: bool,
) -> Vec<SpellCombo> {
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
                    let name = spell.map_or_else(|| js_text(id), |spell| spell.name.clone());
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
                note: if rift {
                    t("live.spellRationale", lang).into_owned()
                } else {
                    String::new()
                },
                pick: combo.get("pickRate").and_then(finite).map(pct),
                wr: combo.get("winRate").and_then(finite).map(pct),
            }
        })
        .collect()
}

/// `renderLivePowerSpikes(rec)`: the first core and the late items, at most
/// four distinct ones, with the meta tag of the first core.
pub(crate) fn power_spikes(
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
            let key = js_text(id);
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
        let wr = primary.get("winRate").and_then(finite);
        let games = primary.get("games").filter(|games| truthy(Some(games)));
        if wr.is_some() || games.is_some() {
            let mut parts = Vec::new();
            if recommendation_mode(rec) != "ARENA" {
                if let Some(wr) = wr {
                    parts.push(pct(wr));
                }
            }
            if let Some(text) = games.and_then(|games| games_text(games, lang)) {
                parts.push(text);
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
            let fallback = format!("Item {}", js_text(id));
            let name = item
                .map(|item| item.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or(fallback);
            let url = number.and_then(|id| item_icon(assets, id));
            let value = match item.map(|item| item.gold).filter(|gold| *gold != 0) {
                Some(gold) => format!("{} g", crate::builds_model::grouped_number(gold, lang)),
                None => format!("#{}", index + 1),
            };
            PowerRow {
                id: number.filter(|_| item.is_some()),
                img: Img::new(url, None, Some(&name)),
                name,
                value,
            }
        })
        .collect();
    (meta, rows)
}

/// `renderItemsInto($("live-items"), rec)`.
pub(crate) fn item_groups(ctx: &RenderCtx<'_>, rec: &Value) -> Vec<ItemGroup> {
    let late = list(rec, "late");
    let situational = if late.is_empty() {
        Vec::new()
    } else {
        vec![json!({ "ids": late })]
    };
    let arena = recommendation_mode(rec) == "ARENA";
    let groups: Vec<ItemGroup> = [
        ("items.starting", list(rec, "starter").to_vec()),
        ("rec.variants", list(rec, "core").to_vec()),
        ("items.completed", list(rec, "boots").to_vec()),
        ("items.prismatic", list(rec, "prism").to_vec()),
        ("items.situational", situational),
    ]
    .into_iter()
    .filter(|(_, rows)| !rows.is_empty())
    .map(|(label, rows)| ItemGroup {
        is_core: label == "rec.variants",
        label: t(label, ctx.lang).into_owned(),
        rows: crate::rec_model::item_options(ctx, &rows, arena),
    })
    .collect();
    if !groups.is_empty() || recommendation_mode(rec) != "MAYHEM" {
        return groups;
    }

    // Mayhem publishes item tiers rather than purchase paths. Render each
    // provider-rated item as its own existing option row, grouped by tier;
    // this keeps the real ids and avoids inventing a core build or statistics.
    ["S", "A", "B", "C", "D", "?"]
        .into_iter()
        .filter_map(|tier| {
            let rows: Vec<Value> = list(rec, "itemRecommendations")
                .iter()
                .filter(|entry| {
                    let entry_tier = entry
                        .get("tier")
                        .filter(|value| truthy(Some(value)))
                        .map(js_text)
                        .unwrap_or_else(|| "?".to_owned());
                    entry_tier == tier
                })
                .filter_map(|entry| {
                    entry["id"]
                        .as_i64()
                        .filter(|id| *id > 0)
                        .map(|id| json!({ "ids": [id] }))
                })
                .collect();
            if rows.is_empty() {
                return None;
            }
            let shown = if tier == "?" { "–" } else { tier };
            let label = crate::champs_model::replace_tokens(
                &t("rec.itemTierGroup", ctx.lang),
                &[("tier", shown)],
            );
            Some(ItemGroup {
                is_core: false,
                label,
                rows: crate::rec_model::item_options(ctx, &rows, false),
            })
        })
        .collect()
}

/// `renderLiveBuildVariants(rec)`: up to three cores of an alternative mode,
/// shown only with at least two. `mode` is the selected browse mode.
pub(crate) fn live_variants(ctx: &RenderCtx<'_>, rec: &Value) -> Option<Vec<LiveVariant>> {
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
                let has_stats =
                    core.get("winRate").and_then(finite).is_some() || truthy(core.get("games"));
                let stats = if arena {
                    without_win_rate(core)
                } else {
                    (*core).clone()
                };
                LiveVariant {
                    primary: index == 0,
                    name: t("live.variantN", ctx.lang).replacen("{n}", &(index + 1).to_string(), 1),
                    stat: has_stats
                        .then(|| crate::rec_model::stat_tag(&stats, true, ctx.lang, false)),
                    icons: crate::rec_model::icon_row(ctx, list(core, "ids"), with_arrow),
                }
            })
            .collect(),
    )
}

/// Projects one global status and one compact marker per live card.
pub(crate) fn data_status(rec: &Value, lang: Lang) -> DataStatus {
    let meta = crate::rec_model::meta_view(rec, &crate::rec_model::HiddenSections::default(), lang);
    let rift = recommendation_mode(rec) == "RIFT";
    let marks = MARK_CARDS.map(|(_, section)| {
        if !rift && section == "runePages" {
            return None;
        }
        let data = rec.get(section)?;
        let present = match data {
            Value::Array(values) => !values.is_empty(),
            value => truthy(Some(value)),
        };
        if !present {
            return None;
        }
        let entry_stale = rec
            .get("provenance")
            .and_then(|value| value.get(section))
            .and_then(|value| value.get("stale"))
            .is_some_and(|value| truthy(Some(value)));
        let stale = entry_stale
            || rec.get("stale").is_some_and(|value| truthy(Some(value)))
            || rec.get("patchStatus").and_then(Value::as_str) == Some("stale");
        let freshness = if stale {
            Freshness::Stale
        } else if rec.get("patchStatus").and_then(Value::as_str) == Some("current") {
            Freshness::Current
        } else {
            Freshness::Unknown
        };
        Some(SourceMark {
            freshness,
            text: source_text(rec, section, lang),
        })
    });
    let has = |freshness| {
        marks
            .iter()
            .flatten()
            .any(|mark| mark.freshness == freshness)
    };
    let overall = if has(Freshness::Stale) {
        "stale"
    } else if marks.iter().all(Option::is_none) || has(Freshness::Unknown) {
        "unknown"
    } else if rift && marks.iter().any(Option::is_none) {
        // Alternate modes own their build/augment surfaces; absent Rift-only
        // sections are not unavailable data and must not make the status partial.
        "partial"
    } else {
        "current"
    };
    DataStatus {
        meta,
        overall,
        marks,
    }
}

/// The source text shared by provenance rows and live card markers.
pub(crate) fn source_text(rec: &Value, section: &str, lang: Lang) -> String {
    let entry = &rec["provenance"][section];
    let context = &rec["context"];
    let pick = |own: Option<&Value>, fallback: Option<&Value>| -> Option<String> {
        if truthy(own) {
            own.map(js_text)
        } else if truthy(fallback) {
            fallback.map(js_text)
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
pub(crate) fn meta_line(champ: &ChampionAsset, rec: &Value) -> String {
    let position = rec
        .get("position")
        .filter(|position| truthy(Some(position)))
        .map(js_text)
        .unwrap_or_default();
    format!("{} {position}", champ.name).trim().to_owned()
}

/// `renderSkillsInto($("live-skills"), rec, champ, head)`.
pub(crate) fn skills_host(
    assets: &Assets,
    rec: &Value,
    champ: &ChampionAsset,
    lang: Lang,
) -> SkillsHost {
    match skills_view(assets, rec, Some(champ), lang) {
        Some(view) => SkillsHost::Grid(view),
        None => SkillsHost::Card(CardView::section_unavailable()),
    }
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

    #[test]
    fn status_marks_stale_sections_without_claiming_unknown_data_current() {
        let rec = json!({
            "patchStatus": "current",
            "core": [{"ids": [1]}],
            "spells": [{"ids": [4]}],
            "provenance": {"core": {"provider": "catalog", "stale": true}},
        });
        let status = data_status(&rec, Lang::En);
        assert_eq!(status.overall, "stale");
        assert!(status.marks[0].is_none());
        assert!(matches!(
            status.marks[1].as_ref().map(|mark| mark.freshness),
            Some(Freshness::Current)
        ));
        assert!(matches!(
            status.marks[3].as_ref().map(|mark| mark.freshness),
            Some(Freshness::Stale)
        ));
    }

    #[test]
    fn alternate_modes_do_not_require_runes_or_claim_a_lane_matchup() {
        for mode in ["ARAM", "MAYHEM", "ARENA"] {
            let rec = json!({
                "position":mode, "context":{"mode":mode}, "patchStatus":"current",
                "spells":[{"ids":[4]}], "skills":{"priority":["Q"]}, "core":[{"ids":[1]}]
            });
            assert_eq!(data_status(&rec, Lang::En).overall, "current");
            assert!(spell_combos(&Assets::default(), &rec, Lang::En, false)[0]
                .note
                .is_empty());
        }
    }

    #[test]
    fn status_without_patch_evidence_is_unknown() {
        let rec = json!({"core": [{"ids": [1]}]});
        let status = data_status(&rec, Lang::En);
        assert_eq!(status.overall, "unknown");
        assert!(matches!(
            status.marks[3].as_ref().map(|mark| mark.freshness),
            Some(Freshness::Unknown)
        ));
    }

    #[test]
    fn mayhem_item_tiers_become_standard_panel_groups_without_a_core() {
        let assets = Assets::default();
        let db = ItemDb::default();
        let ctx = RenderCtx {
            assets: &assets,
            db: &db,
            lang: Lang::En,
            mode: Mode::Mayhem,
            rec_pos: "MAYHEM",
        };
        let rec = json!({
            "position": "MAYHEM",
            "context": { "mode": "MAYHEM", "queue": "MAYHEM" },
            "core": [], "starter": [], "boots": [], "late": [],
            "itemRecommendations": [
                { "id": 1058, "tier": "S", "source": "blitz:aram_mayhem_champion" },
                { "id": 3031, "tier": "B", "source": "blitz:aram_mayhem_champion" }
            ]
        });

        let groups = item_groups(&ctx, &rec);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, "Tier S");
        assert_eq!(groups[1].label, "Tier B");
        assert_eq!(groups[0].rows.len(), 1);
        assert_eq!(groups[1].rows.len(), 1);
        assert!(matches!(
            groups[0].rows[0].icons.first(),
            Some(IconPart::Img(Img { title: Some(title), .. })) if title == "Item 1058"
        ));
        assert!(matches!(
            groups[1].rows[0].icons.first(),
            Some(IconPart::Img(Img { title: Some(title), .. })) if title == "Item 3031"
        ));
    }
}
