//! The settings preview of the overlay: the inline preview in the item card,
//! the hotkey diagram with its target chain and the preview-only target
//! cycling (`renderOverlayInlinePreview`, `updateOverlayDiagram`,
//! `updateGoldTarget` and `cycleSettingsPreview` of ui/main.js).
//!
//! The page keeps what the old script keeps in module variables: the item
//! table, the carried items, the gold and the rule context of the match. The
//! preview shows the real build target of that state; without a legal target
//! it shows a sample. Cycling moves a preview-only target: it neither changes
//! the live target nor stores anything, and the next gold-target pass of the
//! page replaces it.

use std::rc::Rc;

use serde_json::Value;

use crate::build::{
    component_gold_rows, cycle_build_target, net_cost, remaining_build_targets, GoldRow,
};
use crate::i18n::{t, Lang};
use crate::items::{ItemContext, ItemDb, Purpose};
use crate::overlay::next_buy::{active_build, flex_target, manual_mode, resolve_target};
use crate::prefs::keys as K;
use crate::prefs::PrefStore;

use super::hold::HoldDoc;
use super::loadscreen::js_number;

const CDN: &str = "https://ddragon.leagueoflegends.com/cdn";

/// What the page knows about the running state besides the stored values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// The item table; `None` until it loaded.
    pub db: Option<Rc<ItemDb>>,
    /// The items the player carries.
    pub owned: Vec<i64>,
    /// The gold of the last live snapshot.
    pub gold: f64,
    /// The rule context of the running match.
    pub match_context: Option<ItemContext>,
    /// The rule context the Builds tab judges in (mode and champion).
    pub builds_context: ItemContext,
    /// The champion of the recommendation, whose favourite build the note
    /// names.
    pub champion_id: Option<i64>,
    /// The champion of the running game while one runs.
    pub live_champion: Option<String>,
}

impl Page {
    fn context(&self) -> &ItemContext {
        self.match_context.as_ref().unwrap_or(&self.builds_context)
    }
}

/// How a component row reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub icon: Option<String>,
    pub name: String,
    pub owned: bool,
    pub affordable: bool,
    /// The gold still missing, rounded up.
    pub missing: i64,
    pub cost: i64,
    pub gold_before: f64,
}

/// The target the preview shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub icon: Option<String>,
    pub name: String,
    pub total: i64,
    /// The fraction of the price the gold covers, 0 to 1.
    pub progress: f64,
    pub components: Vec<Component>,
    /// The name after the star: the favourite build, else the item.
    pub note_name: String,
    pub hold_key: String,
}

/// What the inline preview shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// No legal target: a sample at the stored opacity.
    Sample,
    Target(Target),
}

/// One link of the target chain.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub on: bool,
    pub icon: Option<String>,
    pub name: String,
}

/// The line under the diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Example {
    /// The translated placeholder.
    #[default]
    Default,
    Until {
        missing: i64,
        item: String,
    },
}

/// The hotkey diagram: the chain of the open build entries and the example.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagram {
    /// Empty: the translated placeholder shows instead.
    pub chips: Vec<Chip>,
    pub example: Example,
}

/// The preview as it was last drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The stored opacity in percent (`Number(value) || 55`).
    pub alpha: f64,
    pub body: Body,
    /// The diagram buttons work: the active build has an open target.
    pub can_cycle: bool,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            alpha: 55.0,
            body: Body::Sample,
            can_cycle: false,
        }
    }
}

/// The state of the preview: the page it reads, what it drew and the
/// preview-only target the diagram buttons moved last.
#[derive(Clone, Debug, Default)]
pub struct PreviewState {
    page: Page,
    frame: Frame,
    diagram: Diagram,
    /// `dataset.previewTarget` of the preview box: set by a cycle, read by the
    /// next one, never cleared by a redraw.
    dataset_target: Option<i64>,
}

impl PreviewState {
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    pub fn dataset_target(&self) -> Option<i64> {
        self.dataset_target
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// Replaces what the page knows. Nothing is redrawn: the callers run the
    /// pass the old page ran at that moment.
    pub fn set_page(&mut self, page: Page) {
        self.page = page;
    }

    /// `renderOverlayInlinePreview()`.
    pub fn render_inline(&mut self, store: &PrefStore) {
        self.draw(store, None);
    }

    /// `updateGoldTarget(gold)`: the diagram and the preview follow the real
    /// target.
    pub fn gold_target(&mut self, gold: f64, store: &PrefStore) {
        self.page.gold = if gold.is_nan() { 0.0 } else { gold };
        let db = self.page.db.clone();
        let build = self.live_build(store);
        let mut target = None;
        if let Some(db) = db.as_deref() {
            if manual_mode(store) {
                if let Some(manual) = flex_target(store) {
                    if legal(db, manual, self.page.context()) {
                        target = Some(manual);
                    }
                }
            }
            if target.is_none() {
                target = resolve_target(db, store, &build, &self.page.owned, self.page.context());
            }
        }
        let legal_target = target.filter(|id| {
            db.as_deref()
                .is_some_and(|db| legal(db, *id, self.page.context()))
        });
        match (legal_target, db.as_deref()) {
            (Some(id), Some(db)) => {
                let missing = self.missing(db, id);
                self.update_diagram(Some(id), missing, &build);
            }
            _ => self.update_diagram(None, 0.0, &build),
        }
        self.draw(store, None);
    }

    /// `cycleSettingsPreview(direction)`. Returns `false` when there is no
    /// open target to cycle through: the buttons switch off.
    pub fn cycle(&mut self, direction: i64, store: &PrefStore) -> bool {
        let db = self.page.db.clone();
        let build = self.settings_build(store);
        let next = db.as_deref().and_then(|db| {
            let current = self
                .dataset_target
                .filter(|id| db.item(*id).is_some())
                .or_else(|| {
                    resolve_target(db, store, &build, &self.page.owned, self.page.context())
                });
            cycle_build_target(
                db,
                &build,
                &self.page.owned,
                current,
                direction,
                Some(self.page.context()),
            )
        });
        let (Some(next), Some(db)) = (next, db.as_deref()) else {
            self.frame.can_cycle = false;
            return false;
        };
        self.dataset_target = Some(next);
        let missing = self.missing(db, next);
        self.update_diagram(Some(next), missing, &build);
        self.draw(store, Some(next));
        true
    }

    /// The gold still missing for `id` against the page's gold.
    fn missing(&self, db: &ItemDb, id: i64) -> f64 {
        let cost = net_cost(db, id, &self.page.owned, Some(self.page.context())).unwrap_or(0);
        (cost as f64 - self.page.gold).max(0.0)
    }

    /// `getBuild(liveName, context)` of the gold-target pass.
    fn live_build(&self, store: &PrefStore) -> Vec<i64> {
        let live = self.page.live_champion.as_deref();
        self.page
            .db
            .as_deref()
            .map(|db| active_build(db, store, live, self.page.context()))
            .unwrap_or_default()
    }

    /// `getBuild(champName, context)` of the settings.
    fn settings_build(&self, store: &PrefStore) -> Vec<i64> {
        let champion = current_champion_name(store);
        self.page
            .db
            .as_deref()
            .map(|db| active_build(db, store, champion.as_deref(), self.page.context()))
            .unwrap_or_default()
    }

    /// `updateOverlayDiagram(target, missing, build)`.
    fn update_diagram(&mut self, target: Option<i64>, missing: f64, build: &[i64]) {
        let Some(db) = self.page.db.clone() else {
            self.diagram.chips.clear();
            return;
        };
        let remaining = remaining_build_targets(&db, build, &self.page.owned, None);
        self.diagram.chips = remaining
            .iter()
            .map(|id| Chip {
                on: Some(*id) == target,
                icon: icon_url(&db, *id),
                name: db
                    .item(*id)
                    .map_or_else(|| id.to_string(), |item| item.name.clone()),
            })
            .collect();
        if let Some(item) = target.and_then(|id| db.item(id)) {
            self.diagram.example = Example::Until {
                missing: missing.max(0.0).ceil() as i64,
                item: item.name.clone(),
            };
        }
    }

    /// `renderOverlayInlinePreview(targetOverride)`.
    fn draw(&mut self, store: &PrefStore, target_override: Option<i64>) {
        let alpha = super::model::opacity_percent(store);
        let db = self.page.db.clone();
        let build = self.settings_build(store);
        let can_cycle = db.as_deref().is_some_and(|db| {
            !remaining_build_targets(db, &build, &self.page.owned, None).is_empty()
                && !db.items().is_empty()
        });
        self.frame.alpha = alpha;
        self.frame.can_cycle = can_cycle;
        let target = match (target_override, db.as_deref()) {
            (Some(id), _) => Some(id),
            (None, Some(db)) => {
                resolve_target(db, store, &build, &self.page.owned, self.page.context())
            }
            (None, None) => None,
        };
        let shown = match (target, db.as_deref()) {
            (Some(id), Some(db)) if legal(db, id, self.page.context()) => {
                Some(self.target_of(db, id, store))
            }
            _ => None,
        };
        self.frame.body = shown.map_or(Body::Sample, Body::Target);
    }

    fn target_of(&self, db: &ItemDb, id: i64, store: &PrefStore) -> Target {
        let context = self.page.context();
        let item = db.item(id);
        let name = item.map_or_else(String::new, |item| item.name.clone());
        let net = net_cost(db, id, &self.page.owned, Some(context))
            .unwrap_or(0)
            .max(0);
        let progress = if net > 0 {
            (self.page.gold / net as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            100.0
        };
        let listed = item.map_or(0, |item| item.gold);
        let components = component_gold_rows(
            db,
            id,
            &self.page.owned,
            Some(self.page.gold),
            Some(context),
        )
        .into_iter()
        .map(|row| component_of(db, row))
        .collect();
        let hold_key = HoldDoc::read(store.get(K::OVERLAY_HOLD_V1))
            .0
            .config("panel")
            .key;
        Target {
            icon: icon_url(db, id),
            note_name: favorite_name(store, self.page.champion_id).unwrap_or_else(|| name.clone()),
            name,
            total: if listed != 0 { listed } else { net },
            progress: progress / 100.0,
            components,
            hold_key: if hold_key.is_empty() {
                "Tab".to_owned()
            } else {
                hold_key
            },
        }
    }
}

fn legal(db: &ItemDb, id: i64, context: &ItemContext) -> bool {
    db.availability(id, context, Purpose::Target).legal
}

fn component_of(db: &ItemDb, row: GoldRow) -> Component {
    Component {
        icon: icon_url(db, row.id),
        name: row.name,
        owned: row.owned,
        affordable: row.affordable,
        missing: row.missing.ceil() as i64,
        cost: row.cost,
        gold_before: row.gold_before,
    }
}

/// `LolData.getCurrentChamp()?.name`: the name of the stored pick.
fn current_champion_name(store: &PrefStore) -> Option<String> {
    let current: Value = store.get_json(K::CURRENT_CHAMP)?;
    current["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// `LolData.getFavoriteBuild(champId)?.build?.name`: the favourite of the
/// champion; a nameless favourite reads as none (`||` falls through).
fn favorite_name(store: &PrefStore, champion: Option<i64>) -> Option<String> {
    let builds: Value = store.get_json(K::BUILDS_V2)?;
    let list = builds["perChamp"][champion?.to_string()]["builds"].as_array()?;
    let favorite = list.iter().find(|build| truthy(&build["fav"]))?;
    favorite["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `LolData.iconUrl(id) || LolData.itemIconUrl(id)`.
fn icon_url(db: &ItemDb, id: i64) -> Option<String> {
    let item = db.item(id);
    let fallback = |first: Option<&str>, second: Option<&str>| {
        first
            .filter(|value| !value.is_empty())
            .or(second.filter(|value| !value.is_empty()))
            .map(str::to_owned)
    };
    let version = fallback(
        item.map(|item| item.asset_version.as_str()),
        db.item_version()
            .filter(|value| !value.is_empty())
            .or(db.version()),
    );
    let named = item
        .and_then(|item| item.image.as_deref())
        .filter(|image| !image.is_empty())
        .zip(version.as_deref())
        .map(|(image, version)| format!("{CDN}/{version}/img/item/{image}"));
    named.or_else(|| {
        (id > 0)
            .then(|| version.map(|version| format!("{CDN}/{version}/img/item/{id}.png")))
            .flatten()
    })
}

// ---- painting ---------------------------------------------------------------------------------

/// A component row with its texts.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedComponent {
    pub affordable: bool,
    pub icon: Option<String>,
    pub name: String,
    /// "buy now!", "owned" or the gold still to go.
    pub missing: String,
    /// `aria-label` of the progress track.
    pub label: String,
    /// `aria-valuenow`.
    pub now: i64,
    /// The CSS width of the fill, with its unit.
    pub width: String,
}

/// The inline preview with its texts in one language.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedPreview {
    pub background: String,
    pub icon: Option<String>,
    pub name: String,
    /// The price line; `None` in the sample.
    pub total: Option<String>,
    /// The CSS transform of the gold bar.
    pub scale: String,
    pub components: Vec<PaintedComponent>,
    pub note: String,
    pub sample: bool,
}

impl PaintedPreview {
    /// The text content of the box.
    pub fn text(&self) -> String {
        let mut out = self.name.clone();
        if let Some(total) = &self.total {
            out.push_str(total);
        }
        for component in &self.components {
            out.push_str(&component.name);
            out.push_str(&component.missing);
        }
        out.push_str(&self.note);
        out
    }
}

/// The diagram with its texts in one language.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedDiagram {
    /// The chain shows the translated placeholder.
    pub chain_default: bool,
    pub chips: Vec<Chip>,
    /// The example is still the translated placeholder.
    pub example_default: bool,
    pub example: String,
}

impl Frame {
    pub fn paint(&self, lang: Lang) -> PaintedPreview {
        let background = super::model::overlay_bg_color(self.alpha);
        let alpha = js_number(self.alpha);
        let sample = t("settings.previewSample", lang).into_owned();
        match &self.body {
            Body::Sample => PaintedPreview {
                background,
                icon: None,
                name: sample.clone(),
                total: None,
                scale: "scaleX(0.6)".to_owned(),
                components: Vec::new(),
                note: format!("★ {sample} · {alpha}%"),
                sample: true,
            },
            Body::Target(target) => PaintedPreview {
                background,
                icon: target.icon.clone(),
                name: target.name.clone(),
                total: Some(format!(
                    "{} g",
                    crate::builds_model::grouped_number(target.total, lang)
                )),
                scale: format!("scaleX({})", js_number(target.progress)),
                components: target
                    .components
                    .iter()
                    .map(|component| paint_component(component, lang))
                    .collect(),
                note: format!(
                    "★ {} · {alpha}% · hold {}",
                    target.note_name, target.hold_key
                ),
                sample: false,
            },
        }
    }
}

fn paint_component(component: &Component, lang: Lang) -> PaintedComponent {
    let missing = if component.owned {
        t("live.componentOwned", lang).into_owned()
    } else if component.affordable {
        t("live.buyable", lang).into_owned()
    } else {
        t("live.goldToGo", lang).replace(
            "{g}",
            &crate::builds_model::grouped_number(component.missing, lang),
        )
    };
    let percent = if component.cost > 0 {
        (component.gold_before / component.cost as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    };
    PaintedComponent {
        affordable: component.affordable,
        icon: component.icon.clone(),
        name: component.name.clone(),
        label: format!("{} · {missing}", component.name),
        missing,
        now: percent.round() as i64,
        width: format!("{}%", js_number(percent)),
    }
}

impl Diagram {
    pub fn paint(&self, lang: Lang) -> PaintedDiagram {
        let (example_default, example) = match &self.example {
            Example::Default => (
                true,
                t("settings.overlay.diagram.example", lang).into_owned(),
            ),
            Example::Until { missing, item } => (
                false,
                t("settings.overlay.diagram.until", lang)
                    .replace("{g}", &crate::builds_model::grouped_number(*missing, lang))
                    .replace("{item}", item),
            ),
        };
        PaintedDiagram {
            chain_default: self.chips.is_empty(),
            chips: self.chips.clone(),
            example_default,
            example,
        }
    }
}
