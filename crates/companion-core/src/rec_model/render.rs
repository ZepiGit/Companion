//! What `renderRecommendations` puts on the page for one recommendation: the
//! rune area, spells, the skill order, build variants, starting items, the
//! completed items with the published item tiers, the sections a mode has no
//! source for (hidden) and the no-data cards of the sections the source left
//! empty. A few marks survive a render on the page itself and are carried in
//! [`Sticky`]: the chosen variant, the `data-data-state` of a section that
//! once showed its no-data card and the row class of the spells.

use serde::Serialize;
use serde_json::Value;

use super::context::recommendation_mode;
use super::js::{finite, games_text, js_text, truthy};
use super::runes::{runes_view, RunesView};
use super::skills::{skills_view, SkillsView};
use crate::assets_url::{Assets, ChampionAsset};
use crate::format::pct;
use crate::i18n::{t, Lang};
use crate::items::{Acquisition, ItemDb};
use crate::shell::Mode;

/// An `img` the way `imgEl(url, cls, title)` builds it: no `src` without a
/// source (the image then hides), the title only when there is one, the alt
/// text equal to the title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Img {
    pub src: Option<String>,
    pub title: Option<String>,
    pub cls: Option<String>,
}

impl Img {
    pub fn new(url: Option<String>, cls: Option<&str>, title: Option<&str>) -> Self {
        Self {
            src: url
                .map(|url| url.trim().to_owned())
                .filter(|url| !url.is_empty()),
            title: title.filter(|title| !title.is_empty()).map(str::to_owned),
            cls: cls.filter(|cls| !cls.is_empty()).map(str::to_owned),
        }
    }

    /// The alt text: the title, or nothing.
    pub fn alt(&self) -> &str {
        self.title.as_deref().unwrap_or_default()
    }
}

/// One part of an item icon row (`itemIconRow`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum IconPart {
    Arrow,
    Img(Img),
    /// How an Arena offer or a transformation is obtained.
    Label {
        text: String,
        sr_only: bool,
    },
}

/// The statistics of a row (`statTag`). `rich` wraps the win rate in its own
/// strong element (the variant heads).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stat {
    pub wr: Option<String>,
    pub rest: Vec<String>,
    pub rich: bool,
}

impl Stat {
    /// The whole text of the chip.
    pub fn text(&self) -> String {
        self.wr
            .iter()
            .cloned()
            .chain(self.rest.iter().cloned())
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    }

    /// In a rich chip, the text after the strong win rate.
    pub fn tail(&self) -> String {
        let rest = self.rest.join(" \u{b7} ");
        match (&self.wr, rest.is_empty()) {
            (Some(_), false) => format!(" \u{b7} {rest}"),
            _ => rest,
        }
    }
}

/// `statTag(r, opts)`.
fn stat_tag(row: &Value, rich: bool, lang: Lang) -> Stat {
    let wr = row
        .get("winRate")
        .and_then(finite)
        .map(|wr| format!("WR {}", pct(wr)));
    let mut rest = Vec::new();
    if let Some(pick) = row.get("pickRate").and_then(Value::as_f64) {
        if pick > 0.0 && pick <= 1.0 {
            rest.push(format!("Pick {}", pct(pick)));
        }
    }
    if let Some(games) = row.get("games").and_then(|games| games_text(games, lang)) {
        rest.push(games);
    }
    Stat { wr, rest, rich }
}

/// A row with the win rate taken out (`{ ...row, winRate: null }`).
fn without_win_rate(row: &Value) -> Value {
    let mut row = row.clone();
    if let Some(object) = row.as_object_mut() {
        object.insert("winRate".to_owned(), Value::Null);
    }
    row
}

/// One line of item options: the icons and, when known, the statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OptionRow {
    pub icons: Vec<IconPart>,
    pub stat: Option<Stat>,
}

/// One summoner spell pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpellRow {
    pub icons: Vec<Img>,
    pub label: Option<String>,
    pub wr: Option<String>,
    pub games: Option<String>,
}

/// One build variant card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariantCard {
    pub name: String,
    pub stat: Option<Stat>,
    pub icons: Vec<IconPart>,
}

/// The variants of a recommendation and the identity of each (`ids.join(",")`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariantsView {
    pub cards: Vec<VariantCard>,
    pub keys: Vec<String>,
}

/// One published item tier entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TierItem {
    pub title: String,
    pub icons: Vec<IconPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TierGroup {
    /// `S`..`D` or `?` (the class suffix of the badge).
    pub tier: String,
    pub badge: String,
    pub label: String,
    pub count: usize,
    pub items: Vec<TierItem>,
}

/// The published item tiers below the completed items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TiersView {
    pub heading: String,
    pub hint: String,
    pub aria: String,
    pub groups: Vec<TierGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompletedView {
    pub rows: Vec<OptionRow>,
    pub tiers: Option<TiersView>,
}

/// The body line of a state card: an i18n key (translated on every language
/// switch) or a text written once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BodyText {
    Key(&'static str),
    Frozen { tag: &'static str, text: String },
}

/// The diagnostics disclosure (`providerDiagnostic`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub summary: String,
    pub text: String,
}

/// A state card (`stateCard(kind, titleKey, bodyKey, action)`); the title and
/// the action carry `data-i18n`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardView {
    pub kind: &'static str,
    pub title_key: &'static str,
    pub body: Option<BodyText>,
    pub action_key: Option<&'static str>,
    pub diagnostic: Option<Diagnostic>,
}

impl CardView {
    pub fn new(
        kind: &'static str,
        title_key: &'static str,
        body_key: Option<&'static str>,
    ) -> Self {
        Self {
            kind,
            title_key,
            body: body_key.map(BodyText::Key),
            action_key: None,
            diagnostic: None,
        }
    }

    /// `role="alert"` for errors, `status` otherwise.
    pub fn role(&self) -> &'static str {
        if self.kind == "error" {
            "alert"
        } else {
            "status"
        }
    }

    /// The no-data card of a section the source left empty.
    pub fn section_unavailable() -> Self {
        Self::new("nodata", "state.nodata", Some("rec.sectionUnavailable"))
    }
}

/// What a section host holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum HostView<T> {
    Empty,
    Card(CardView),
    Content(T),
}

impl<T> HostView<T> {
    fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// `lastHiddenSections`: the elements Arena and Mayhem have no source for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct HiddenSections {
    pub variants: bool,
    pub starter: bool,
    pub spells: bool,
    pub skills: bool,
}

/// What the page keeps from one render to the next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sticky {
    /// `dataset.selectedCore` of the variant list.
    pub selected_core: Option<String>,
    /// `dataset.dataState` per host: variants, starter, completed, spells,
    /// skills.
    pub data_state: [Option<String>; 5],
    /// `loadout-spellrows` of the spell host, added by the first spell render.
    pub spell_rows: bool,
}

/// The order of [`Sticky::data_state`].
pub const HOSTS: [&str; 5] = ["variants", "starter", "completed", "spells", "skills"];

/// What a render reads besides the recommendation.
pub struct RenderCtx<'a> {
    pub assets: &'a Assets,
    pub db: &'a ItemDb,
    pub lang: Lang,
    pub mode: Mode,
    pub rec_pos: &'a str,
}

/// One rendered recommendation.
#[derive(Debug, Clone, PartialEq)]
pub struct RecView {
    /// The recommendation this view shows; "Save as build" adopts from it.
    pub rec: Value,
    pub runes: RunesView,
    pub spells: HostView<Vec<SpellRow>>,
    pub skills: HostView<SkillsView>,
    pub variants: HostView<VariantsView>,
    /// The index of the chosen variant.
    pub selected: usize,
    pub starter: HostView<Vec<OptionRow>>,
    pub completed: HostView<CompletedView>,
    /// The core rows "Save as build" takes the chosen one from.
    pub cores: Vec<Value>,
    pub adopt_hidden: bool,
    /// Whether "Save as build" has a handler (the variants rendered).
    pub adopt_active: bool,
    pub save_hidden: bool,
    pub spells_not_applicable: bool,
    pub hidden: HiddenSections,
}

impl RecView {
    /// A variant click (`select(index)`): the variant becomes the chosen one.
    pub fn select(&mut self, sticky: &mut Sticky, index: usize) {
        if let HostView::Content(variants) = &self.variants {
            if let Some(key) = variants.keys.get(index) {
                self.selected = index;
                sticky.selected_core = Some(key.clone());
            }
        }
    }

    /// The core "Save as build" adopts: the chosen variant.
    pub fn chosen_core(&self) -> Option<&Value> {
        if !self.adopt_active {
            return None;
        }
        self.cores.get(self.selected)
    }
}

/// `itemIconRow(ids, withArrow)`.
pub(crate) fn icon_row(ctx: &RenderCtx<'_>, ids: &[Value], with_arrow: bool) -> Vec<IconPart> {
    let mut parts = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        if with_arrow && index > 0 {
            parts.push(IconPart::Arrow);
        }
        let number = id.as_i64();
        let item = number.and_then(|id| ctx.db.item(id));
        let url = number.and_then(|id| {
            ctx.assets
                .icon_url(id)
                .or_else(|| ctx.assets.item_icon_url(id))
        });
        let title = item
            .map(|item| item.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("Item {}", js_text(id)));
        parts.push(IconPart::Img(Img::new(
            url,
            Some("rec-item-icon"),
            Some(&title),
        )));
        let label = match item.map(|item| item.acquisition) {
            Some(Acquisition::ArenaOffer) => Some("items.acquisition.offer"),
            Some(Acquisition::Transformation) => Some("items.acquisition.transformation"),
            _ => None,
        };
        if let Some(key) = label {
            parts.push(IconPart::Label {
                text: t(key, ctx.lang).into_owned(),
                sr_only: false,
            });
        }
    }
    parts
}

fn list<'a>(rec: &'a Value, key: &str) -> &'a [Value] {
    rec.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn status_of<'a>(rec: &'a Value, section: &str) -> Option<&'a str> {
    rec.get("sections")?.get(section)?.get("status")?.as_str()
}

/// `renderItemOptions(host, options, rec)`.
fn item_options(ctx: &RenderCtx<'_>, options: &[Value], arena: bool) -> Vec<OptionRow> {
    options
        .iter()
        .filter_map(|option| {
            let ids = option
                .get("ids")?
                .as_array()
                .filter(|ids| !ids.is_empty())?;
            let stats = if arena {
                without_win_rate(option)
            } else {
                option.clone()
            };
            let shows = stats.get("winRate").and_then(finite).is_some()
                || stats.get("pickRate").and_then(finite).is_some()
                || stats
                    .get("games")
                    .and_then(Value::as_f64)
                    .is_some_and(|games| games > 0.0);
            Some(OptionRow {
                icons: icon_row(ctx, ids, false),
                stat: shows.then(|| stat_tag(&stats, false, ctx.lang)),
            })
        })
        .collect()
}

/// `renderItemOptions(host, options, rec)` for the other hosts of the page
/// (the live board's item groups); `arena` drops the win rates.
pub fn item_options_for(ctx: &RenderCtx<'_>, options: &[Value], arena: bool) -> Vec<OptionRow> {
    item_options(ctx, options, arena)
}

/// `statTag(row, { rich })`.
pub fn stat_tag_of(row: &Value, rich: bool, lang: Lang) -> Stat {
    stat_tag(row, rich, lang)
}

/// `itemIconRow(ids, withArrow)`.
pub fn icon_row_of(ctx: &RenderCtx<'_>, ids: &[Value], with_arrow: bool) -> Vec<IconPart> {
    icon_row(ctx, ids, with_arrow)
}

/// `renderSpellsInto(container, rec)`.
fn spell_rows(ctx: &RenderCtx<'_>, rec: &Value) -> Vec<SpellRow> {
    list(rec, "spells")
        .iter()
        .map(|spell| {
            let mut names = Vec::new();
            let icons = spell
                .get("ids")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|id| {
                    let id = id.as_i64();
                    let name = id
                        .and_then(|id| ctx.assets.spells.as_ref()?.get(&id))
                        .map(|spell| spell.name.clone())
                        .filter(|name| !name.is_empty());
                    if let Some(name) = &name {
                        names.push(name.clone());
                    }
                    Img::new(
                        id.and_then(|id| ctx.assets.spell_icon_url(id)),
                        Some("spell-icon"),
                        name.as_deref(),
                    )
                })
                .collect();
            SpellRow {
                icons,
                label: (!names.is_empty()).then(|| names.join(" \u{b7} ")),
                wr: spell.get("winRate").and_then(finite).map(pct),
                games: spell
                    .get("games")
                    .and_then(|games| games_text(games, ctx.lang)),
            }
        })
        .collect()
}

/// `renderBuildVariantsInto(container, rec)` for the interactive list.
fn variants(ctx: &RenderCtx<'_>, rec: &Value, arena: bool) -> Option<VariantsView> {
    let cores = list(rec, "core");
    if cores.is_empty() {
        return None;
    }
    let with_arrow = ctx.mode != Mode::Mayhem;
    let mut keys = Vec::new();
    let cards = cores
        .iter()
        .enumerate()
        .map(|(index, core)| {
            let ids: Vec<Value> = core
                .get("ids")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            keys.push(ids.iter().map(js_text).collect::<Vec<_>>().join(","));
            let has_stats = core.get("winRate").and_then(finite).is_some()
                || core
                    .get("games")
                    .and_then(Value::as_f64)
                    .is_some_and(|games| games > 0.0);
            let stats = if arena {
                without_win_rate(core)
            } else {
                core.clone()
            };
            VariantCard {
                name: t("live.variantN", ctx.lang).replacen("{n}", &(index + 1).to_string(), 1),
                stat: has_stats.then(|| stat_tag(&stats, true, ctx.lang)),
                icons: icon_row(ctx, &ids, with_arrow),
            }
        })
        .collect();
    Some(VariantsView { cards, keys })
}

/// The published item tiers (`itemRecommendations`), by tier S to D and the
/// unknown tier last; a tier outside that set does not show.
fn tiers(ctx: &RenderCtx<'_>, rec: &Value) -> Option<TiersView> {
    let entries = list(rec, "itemRecommendations");
    if entries.is_empty() {
        return None;
    }
    let tier_of = |entry: &Value| -> String {
        entry
            .get("tier")
            .filter(|tier| truthy(tier))
            .map_or_else(|| "?".to_owned(), js_text)
    };
    let groups = ["S", "A", "B", "C", "D", "?"]
        .into_iter()
        .filter_map(|tier| {
            let rows: Vec<&Value> = entries
                .iter()
                .filter(|entry| tier_of(entry) == tier)
                .collect();
            if rows.is_empty() {
                return None;
            }
            let shown = if tier == "?" { "\u{2013}" } else { tier };
            let label = super::js::replace_token(&t("rec.itemTierGroup", ctx.lang), "tier", shown);
            let items = rows
                .iter()
                .map(|entry| {
                    let id = entry.get("id").cloned().unwrap_or(Value::Null);
                    let item = id.as_i64().and_then(|id| ctx.db.item(id));
                    let mut title = format!(
                        "{} \u{b7} {label}",
                        item.map(|item| item.name.clone())
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| format!("Item {}", js_text(&id)))
                    );
                    if let Some(gold) = item.map(|item| item.gold).filter(|gold| *gold != 0) {
                        title.push_str(&format!(" \u{b7} {gold} {}", t("profile.gold", ctx.lang)));
                    }
                    let mut icons = icon_row(ctx, std::slice::from_ref(&id), false);
                    for part in &mut icons {
                        if let IconPart::Label { text, sr_only } = part {
                            title.push_str(&format!(" \u{b7} {text}"));
                            *sr_only = true;
                        }
                    }
                    TierItem { title, icons }
                })
                .collect();
            Some(TierGroup {
                tier: tier.to_owned(),
                badge: shown.to_owned(),
                label,
                count: rows.len(),
                items,
            })
        })
        .collect();
    let heading = t("rec.itemTiers", ctx.lang).into_owned();
    Some(TiersView {
        aria: heading.clone(),
        heading,
        hint: t("rec.itemTiersHint", ctx.lang).into_owned(),
        groups,
    })
}

/// `renderRecommendations(rec, champ)`: the sections of one recommendation.
/// `sticky` carries the marks the page keeps between renders.
pub fn render_recommendation(
    rec: &Value,
    champ: Option<&ChampionAsset>,
    ctx: &RenderCtx<'_>,
    sticky: &mut Sticky,
) -> RecView {
    let position = rec
        .get("position")
        .filter(|position| truthy(position))
        .map_or_else(|| ctx.rec_pos.to_owned(), js_text);
    let spells_not_applicable = status_of(rec, "spells") == Some("not-applicable");
    let mut hidden = HiddenSections::default();
    if matches!(position.as_str(), "ARENA" | "MAYHEM") {
        let sourceless = |section: &str| {
            let status = status_of(rec, section);
            let reason = rec
                .get("sections")
                .and_then(|sections| sections.get(section))
                .and_then(|state| state.get("reason"))
                .and_then(Value::as_str);
            status == Some("not-applicable")
                || (status == Some("unavailable") && reason != Some("item-context-unverified"))
        };
        hidden = HiddenSections {
            variants: sourceless("core"),
            starter: sourceless("starter"),
            spells: sourceless("spells"),
            skills: sourceless("skills"),
        };
    }
    // The statistics of the item rows follow the mode the recommendation
    // answers for (`renderItemOptions` reads `lastRec`, which is this one).
    let arena = recommendation_mode(rec) == "ARENA";

    let runes = runes_view(ctx.assets, rec, ctx.lang);

    let mut spells = HostView::Empty;
    if !hidden.spells {
        sticky.spell_rows = true;
        let rows = spell_rows(ctx, rec);
        if !rows.is_empty() {
            spells = HostView::Content(rows);
        }
    }

    let skills = if hidden.skills {
        HostView::Empty
    } else {
        match skills_view(ctx.assets, rec, champ, ctx.lang) {
            Some(view) => HostView::Content(view),
            None => HostView::Card(CardView::section_unavailable()),
        }
    };

    let mut adopt_hidden = true;
    let mut adopt_active = false;
    let mut selected = 0;
    let variants = if hidden.variants {
        HostView::Empty
    } else {
        match variants(ctx, rec, arena) {
            Some(view) => {
                selected = sticky
                    .selected_core
                    .as_ref()
                    .and_then(|key| view.keys.iter().position(|known| known == key))
                    .unwrap_or(0);
                sticky.selected_core = view.keys.get(selected).cloned();
                adopt_hidden = false;
                adopt_active = true;
                HostView::Content(view)
            }
            None => HostView::Card(CardView::new("nodata", "state.nodata", None)),
        }
    };

    let starter = if hidden.starter {
        HostView::Empty
    } else {
        let rows = item_options(ctx, list(rec, "starter"), arena);
        if rows.is_empty() {
            HostView::Empty
        } else {
            HostView::Content(rows)
        }
    };

    let mut completed_options: Vec<Value> = list(rec, "boots").to_vec();
    completed_options.extend(list(rec, "prism").iter().cloned());
    let late = list(rec, "late");
    if !late.is_empty() {
        completed_options.push(serde_json::json!({ "ids": late }));
    }
    let completed_rows = item_options(ctx, &completed_options, arena);
    let completed_tiers = tiers(ctx, rec);
    let completed = if completed_rows.is_empty() && completed_tiers.is_none() {
        HostView::Empty
    } else {
        HostView::Content(CompletedView {
            rows: completed_rows,
            tiers: completed_tiers,
        })
    };

    let mut view = RecView {
        rec: rec.clone(),
        runes,
        spells,
        skills,
        variants,
        selected,
        starter,
        completed,
        cores: list(rec, "core").to_vec(),
        adopt_hidden,
        adopt_active,
        save_hidden: list(rec, "core").is_empty(),
        spells_not_applicable,
        hidden,
    };

    // A section the source left empty shows the no-data card and keeps the
    // status as `data-data-state`; a section the mode has no source for, or
    // one that does not apply, stays as it is.
    let core_empty = list(rec, "core").is_empty();
    let skills_missing = !rec.get("skills").is_some_and(truthy);
    for (slot, (host, section)) in [
        ("variants", "core"),
        ("starter", "starter"),
        ("completed", "late"),
        ("spells", "spells"),
        ("skills", "skills"),
    ]
    .into_iter()
    .enumerate()
    {
        if status_of(rec, section) == Some("not-applicable") {
            continue;
        }
        let is_hidden = match host {
            "variants" => hidden.variants,
            "starter" => hidden.starter,
            "spells" => hidden.spells,
            "skills" => hidden.skills,
            _ => false,
        };
        if is_hidden {
            continue;
        }
        let empty = match host {
            "variants" => view.variants.is_empty() || core_empty,
            "starter" => view.starter.is_empty(),
            "completed" => view.completed.is_empty(),
            "spells" => view.spells.is_empty(),
            _ => view.skills.is_empty() || skills_missing,
        };
        if !empty {
            continue;
        }
        let card = CardView::section_unavailable();
        match host {
            "variants" => view.variants = HostView::Card(card),
            "starter" => view.starter = HostView::Card(card),
            "completed" => view.completed = HostView::Card(card),
            "spells" => view.spells = HostView::Card(card),
            _ => view.skills = HostView::Card(card),
        }
        sticky.data_state[slot] = Some(
            status_of(rec, section)
                .filter(|status| !status.is_empty())
                .unwrap_or("unavailable")
                .to_owned(),
        );
    }
    view
}
