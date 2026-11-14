//! What the collection page shows for a state of its controls
//! (`collectionView` of ui/profile-view.js: `renderTopbar`, `renderRail`,
//! `renderChampGrid`, `renderContent` and the card builders). The page is a
//! pure function of the data the backend sent, the controls (category,
//! grouping, champion, search, "show all") and the catalog of champion names;
//! the component only paints what comes out.

use std::collections::{BTreeSet, HashMap};

use crate::assets_url::Assets;
use crate::profile_overview::{js_trim, replace_tokens};

use super::collator::{champion_name, Collator};
use super::data::{Collection, InventoryEntry, SkinEntry};
use super::lightbox::LightboxSkin;
use super::rarity::{rarity_bucket, Rarity};

/// The hosts images may come from: the ones the content security policy lets
/// the page load (Data Dragon, CommunityDragon's raw tree, Blitz's CDN).
const IMAGE_HOSTS: [&str; 4] = [
    "ddragon.leagueoflegends.com",
    "raw.communitydragon.org",
    "blitz-cdn.blitz.gg",
    "blitz-cdn-plain.blitz.gg",
];

/// The URL the page may use as an image source, or `None`: only `https` on an
/// allowed host, without credentials or a port. Everything the backend puts
/// into an entry (`img`) passes here before it becomes a `src`.
pub fn allowed_image_url(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|authority| !authority.is_empty())?;
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    IMAGE_HOSTS
        .iter()
        .any(|host| host.eq_ignore_ascii_case(authority))
        .then_some(url)
}

/// `skinSplashUrl`: the splash of a skin on Data Dragon, built from the
/// champion's slug in the loaded catalog. Without the champion or a skin number
/// there is no image, and the card keeps its name and tier.
pub fn skin_splash_url(
    assets: &Assets,
    champion_id: Option<i64>,
    num: Option<i64>,
) -> Option<String> {
    let champion = assets.champs.as_ref()?.get(&champion_id?)?;
    Some(format!(
        "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/{}_{}.jpg",
        champion.slug, num?
    ))
}

/// The CommunityDragon path `get_collection_asset` turns into a data URI for a
/// ward the metadata has no image path for.
pub fn ward_asset_url(ward_id: i64) -> String {
    format!("https://cdn.communitydragon.org/latest/ward/{ward_id}")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Skins,
    Icons,
    Wards,
    Emotes,
}

impl Category {
    pub const ALL: [Category; 4] = [
        Category::Skins,
        Category::Icons,
        Category::Wards,
        Category::Emotes,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Skins => "skins",
            Self::Icons => "icons",
            Self::Wards => "wards",
            Self::Emotes => "emotes",
        }
    }

    /// The label of the category button.
    pub fn button_key(self) -> &'static str {
        match self {
            Self::Skins => "profile.collection.skins",
            Self::Icons => "profile.collection.icons",
            Self::Wards => "profile.collection.wards",
            Self::Emotes => "profile.collection.emotes",
        }
    }

    fn head_key(self) -> String {
        format!("profile.col.cat.{}", self.id())
    }

    fn sum_key(self) -> String {
        format!("profile.col.sum.{}", self.id())
    }

    fn unit_key(self) -> String {
        format!("profile.col.unit.{}", self.id())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    #[default]
    Champion,
    Rarity,
}

impl Grouping {
    pub const ALL: [Grouping; 2] = [Grouping::Champion, Grouping::Rarity];

    pub fn button_key(self) -> &'static str {
        match self {
            Self::Champion => "profile.col.groupChamp",
            Self::Rarity => "profile.col.groupRarity",
        }
    }
}

/// The champion the skins are narrowed to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChampFilter {
    #[default]
    All,
    One(i64),
}

/// The controls of the page. They live as long as the page: opening the
/// sub-tab again starts from the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewState {
    pub category: Category,
    pub grouping: Grouping,
    pub champ: ChampFilter,
    pub query: String,
    /// "Show all skins": the catalog instead of the owned skins only.
    pub show_all: bool,
    /// The catalog request is on its way.
    pub catalog_loading: bool,
}

/// What switching "show all" leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowAll {
    /// The catalog is not there yet: it must be fetched.
    FetchCatalog,
    /// Nothing to fetch (switched off, already loaded, or on its way): only
    /// the content is built again.
    Rebuild,
}

impl ViewState {
    /// `cat = id; render()`; `false` when the category is already the one.
    pub fn set_category(&mut self, category: Category) -> bool {
        let changed = self.category != category;
        self.category = category;
        changed
    }

    pub fn set_grouping(&mut self, grouping: Grouping) -> bool {
        let changed = self.grouping != grouping;
        self.grouping = grouping;
        changed
    }

    /// A click on a champion chip: the champion, or all again when it was the
    /// chosen one.
    pub fn pick_champion(&mut self, id: i64) {
        self.champ = if self.champ == ChampFilter::One(id) {
            ChampFilter::All
        } else {
            ChampFilter::One(id)
        };
    }

    pub fn pick_all(&mut self) {
        self.champ = ChampFilter::All;
    }

    /// The action of the empty state: no search, no champion.
    pub fn reset_search(&mut self) {
        self.query.clear();
        self.champ = ChampFilter::All;
    }

    /// `toggleShowAll`. `catalog_known` is whether the catalog request has
    /// answered (with rows or without).
    pub fn toggle_show_all(&mut self, catalog_known: bool) -> ShowAll {
        self.show_all = !self.show_all;
        if self.show_all && !catalog_known && !self.catalog_loading {
            self.catalog_loading = true;
            return ShowAll::FetchCatalog;
        }
        ShowAll::Rebuild
    }
}

/// What the page reads: the owned collection and, once fetched, the catalog.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub data: &'a Collection,
    /// `catalogRows`: `Some` once the catalog request answered — an empty list
    /// when it failed or sent nothing.
    pub catalog: Option<&'a [SkinEntry]>,
}

/// What the page needs besides its data: the catalog of champions, the name
/// order and the translator. The old page reads the catalog where it builds
/// things, and builds the content (`renderContent`) and the champion picker
/// (`renderChampGrid`) at different moments, so the two get their own
/// snapshot: after late metadata a render of the content alone must not change
/// the picker's names and portraits.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    /// The catalog of the last render of the content: the splash URLs, the
    /// champion names of the cards and of the groups.
    pub assets: &'a Assets,
    /// The catalog of the last render of the champion picker.
    pub picker_assets: &'a Assets,
    pub collator: &'a Collator<'a>,
    pub t: &'a dyn Fn(&str) -> String,
}

/// A button of the top bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToggleButton {
    pub key: &'static str,
    pub text: String,
    pub pressed: bool,
}

/// One of the two counts at the top of the rail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SumBox {
    pub label: String,
    pub value: usize,
    pub unit: Option<String>,
}

/// A cell of the rarity grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RarityCell {
    pub rarity: Rarity,
    pub count: usize,
    pub label: String,
}

/// A chip of the champion picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChampChip {
    pub target: ChampFilter,
    pub title: String,
    pub text: String,
    /// A champion the player owns no skin of.
    pub dim: bool,
    pub pressed: bool,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailView {
    pub sum: [SumBox; 2],
    /// The rarity counts of the owned skins; skins only.
    pub rarity: Option<Vec<RarityCell>>,
    pub search_placeholder: String,
    /// The champion picker (the "All" chip first); skins only.
    pub champs: Option<Vec<ChampChip>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromaBadge {
    pub text: String,
    pub title: String,
}

/// A skin card: the splash, the name, the tier and the preview button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinCard {
    /// The skin the card shows; the preview button carries it, so the focus
    /// can return to that button when the lightbox closes.
    pub skin_id: Option<i64>,
    pub rarity: Rarity,
    pub owned: bool,
    pub splash: Option<String>,
    pub alt: String,
    pub chromas: Option<ChromaBadge>,
    pub name: String,
    /// The tooltip of the name: the skin's own name, when it has one.
    pub name_title: Option<String>,
    pub sub: String,
    pub preview_aria: String,
    /// What the lightbox opens with.
    pub lightbox: LightboxSkin,
}

/// An icon, ward or emote card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainCard {
    /// `col-art square` or `col-art ward`.
    pub art_class: &'static str,
    pub img: Option<String>,
    pub alt: String,
    /// The first letter of the name, shown while there is no image.
    pub mono: Option<String>,
    pub name: Option<String>,
    pub sub: Option<String>,
    pub title: Option<String>,
    /// The ward whose emblem is fetched as a data URI (no image path known).
    pub hydrate: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    Skin(SkinCard),
    Plain(PlainCard),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    /// `3 skins`.
    pub count: String,
    /// `col-grid` or `col-grid tiles`.
    pub grid_class: &'static str,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentView {
    pub category_label: String,
    /// `3 of 6`: what the search and the champion leave of the owned list.
    pub hits: String,
    /// The "show all" switch (pressed state); skins only.
    pub show_all: Option<bool>,
    /// The card that says the catalog is on its way; skins only.
    pub catalog_card: bool,
    pub groups: Vec<Group>,
    /// Nothing to show and no catalog on its way: the empty state with its
    /// reset action. The old UI judges this by the request flag alone, so a
    /// category without skins stays without the card while the catalog loads.
    pub empty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageView {
    pub categories: Vec<ToggleButton>,
    /// The grouping buttons; skins only.
    pub groupings: Option<Vec<ToggleButton>>,
    pub rail: RailView,
    pub content: ContentView,
}

/// A skin of the selection: the entry and whether the player owns it.
struct SkinRow<'a> {
    entry: &'a SkinEntry,
    owned: bool,
    champion_name: String,
}

fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// `hit(a, b)`: no search, or either text contains it, ignoring case.
fn hit(query: &str, a: Option<&str>, b: Option<&str>) -> bool {
    query.is_empty()
        || a.is_some_and(|text| lower(text).contains(query))
        || b.is_some_and(|text| lower(text).contains(query))
}

/// `unitLabel`: the count with the singular or the plural of the unit.
fn unit_label(n: usize, unit_key: &str, t: &dyn Fn(&str) -> String) -> String {
    let key = if n == 1 {
        format!("{unit_key}.one")
    } else {
        unit_key.to_owned()
    };
    format!("{n} {}", t(&key))
}

fn rarity_label(rarity: Rarity, t: &dyn Fn(&str) -> String) -> String {
    t(rarity.label_key())
}

fn skin_rarity(entry: &SkinEntry) -> Rarity {
    rarity_bucket(entry.name.as_str(), entry.rarity.as_str())
}

/// The name the card, the group and the lightbox show: the skin's own, else its
/// champion's.
fn skin_title(entry: &SkinEntry, champion: &str) -> String {
    entry
        .display_name()
        .map_or_else(|| champion.to_owned(), str::to_owned)
}

/// `skinRows`: the skins of the selection, sorted by champion, then skin
/// number, then name. Switched off, only the owned skins are there; switched
/// on, the catalog with the owned ones marked. A catalog that failed to load
/// is an empty list, and so is the page — the old UI's choice.
fn skin_rows<'a>(
    inputs: &Inputs<'a>,
    state: &ViewState,
    query: &str,
    env: &Env<'_>,
) -> Vec<SkinRow<'a>> {
    let in_champ = |entry: &SkinEntry| match state.champ {
        ChampFilter::All => true,
        ChampFilter::One(id) => entry.champion_id.get() == Some(id),
    };
    let owned_ids: BTreeSet<Option<i64>> = inputs
        .data
        .owned_skins()
        .iter()
        .map(|entry| entry.skin_id.get())
        .collect();
    let (source, catalog): (&[SkinEntry], bool) = match (state.show_all, inputs.catalog) {
        (true, Some(rows)) => (rows, true),
        _ => (inputs.data.owned_skins(), false),
    };
    let mut rows: Vec<SkinRow<'a>> = source
        .iter()
        .filter(|entry| in_champ(entry))
        .map(|entry| SkinRow {
            champion_name: champion_name(env.assets, entry.champion_id.get()),
            owned: !catalog || owned_ids.contains(&entry.skin_id.get()),
            entry,
        })
        .filter(|row| hit(query, row.entry.name.as_str(), Some(&row.champion_name)))
        .collect();
    let number = |row: &SkinRow<'_>| row.entry.num.get().unwrap_or(0);
    rows.sort_by(|a, b| {
        env.collator
            .compare(&a.champion_name, &b.champion_name)
            .then_with(|| number(a).cmp(&number(b)))
            .then_with(|| {
                env.collator.compare(
                    a.entry.name.as_str().unwrap_or_default(),
                    b.entry.name.as_str().unwrap_or_default(),
                )
            })
    });
    rows
}

fn skin_card(row: &SkinRow<'_>, env: &Env<'_>) -> SkinCard {
    let t = env.t;
    let entry = row.entry;
    let rarity = skin_rarity(entry);
    let title = skin_title(entry, &row.champion_name);
    let splash = skin_splash_url(env.assets, entry.champion_id.get(), entry.num.get());
    let chromas = entry
        .chromas
        .get()
        .filter(|count| *count > 0)
        .map(|count| ChromaBadge {
            text: format!("\u{25c8} {count}"),
            title: replace_tokens(&t("profile.col.chromas"), &[("n", count.to_string())]),
        });
    let sub = if row.owned {
        rarity_label(rarity, t)
    } else {
        t("profile.col.notOwned")
    };
    SkinCard {
        skin_id: entry.skin_id.get(),
        rarity,
        owned: row.owned,
        splash: splash.clone(),
        alt: entry.name.as_str().unwrap_or_default().to_owned(),
        chromas,
        name: title.clone(),
        name_title: entry.display_name().map(str::to_owned),
        sub,
        preview_aria: replace_tokens(&t("profile.col.previewAria"), &[("name", title)]),
        lightbox: LightboxSkin {
            champion_id: entry.champion_id.get(),
            num: entry.num.get(),
            name: entry.name.as_str().map(str::to_owned),
            champion_name: row.champion_name.clone(),
            rarity,
            owned: row.owned,
        },
    }
}

/// The first letter of the name in upper case, or `?` without a name.
fn monogram(name: &str) -> String {
    name.chars()
        .next()
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}

/// `iconCard`: the CDragon path of the entry, else Data Dragon's icon of the
/// id; no name, the store catalog is the only source of icon names.
fn icon_card(entry: &InventoryEntry, env: &Env<'_>) -> PlainCard {
    let id = entry.id();
    let url = entry
        .img()
        .and_then(allowed_image_url)
        .map(str::to_owned)
        .or_else(|| id.and_then(|id| env.assets.profile_icon_url(id)));
    PlainCard {
        art_class: "col-art square",
        img: url,
        alt: String::new(),
        mono: None,
        name: None,
        sub: Some((env.t)("profile.col.cat.icons")),
        title: Some(format!(
            "#{}",
            id.map_or_else(|| "undefined".to_owned(), |id| id.to_string())
        )),
        hydrate: None,
    }
}

/// `wardCard`: the emblem from the metadata, else a monogram until the
/// backend's data URI arrives.
fn ward_card(entry: &InventoryEntry, env: &Env<'_>) -> PlainCard {
    let name = entry.name().unwrap_or_default().to_owned();
    let img = entry.img().and_then(allowed_image_url).map(str::to_owned);
    PlainCard {
        art_class: "col-art ward",
        hydrate: match (&img, entry.img(), entry.id()) {
            (None, None, Some(id)) => Some(id),
            _ => None,
        },
        // The monogram stands in while there is no image (a hydrated emblem
        // joins it later, like the old UI adds it next to the monogram).
        mono: img.is_none().then(|| monogram(&name)),
        img,
        alt: name.clone(),
        sub: Some(
            entry
                .group()
                .map_or_else(|| (env.t)("profile.collection.wards"), str::to_owned),
        ),
        name: (!name.is_empty()).then_some(name),
        title: None,
    }
}

fn emote_card(entry: &InventoryEntry, env: &Env<'_>) -> PlainCard {
    let name = entry.name().unwrap_or_default().to_owned();
    let img = entry.img().and_then(allowed_image_url).map(str::to_owned);
    PlainCard {
        art_class: "col-art square",
        mono: img.is_none().then(|| monogram(&name)),
        img,
        alt: name.clone(),
        sub: Some((env.t)("profile.collection.emotes")),
        name: (!name.is_empty()).then_some(name),
        title: None,
        hydrate: None,
    }
}

/// `groupBy`: the row indices by key, the groups in `order` (or in the order
/// the keys first appear). A key of `order` without rows makes no group; a key
/// named twice makes two groups, like the JS.
fn group_by(keys: &[String], order: Option<Vec<String>>) -> Vec<(String, Vec<usize>)> {
    let mut buckets: Vec<(String, Vec<usize>)> = Vec::new();
    let mut position: HashMap<&str, usize> = HashMap::new();
    for (index, key) in keys.iter().enumerate() {
        match position.get(key.as_str()) {
            Some(at) => buckets[*at].1.push(index),
            None => {
                position.insert(key, buckets.len());
                buckets.push((key.clone(), vec![index]));
            }
        }
    }
    let order = order.unwrap_or_else(|| buckets.iter().map(|(key, _)| key.clone()).collect());
    order
        .into_iter()
        .filter_map(|key| position.get(key.as_str()).map(|at| buckets[*at].clone()))
        .collect()
}

/// The group of a category with a single group: its title is the category.
fn single_group(
    title_key: &str,
    unit_key: &str,
    grid_class: &'static str,
    cards: Vec<Card>,
    env: &Env<'_>,
) -> Group {
    Group {
        title: (env.t)(title_key),
        count: unit_label(cards.len(), unit_key, env.t),
        grid_class,
        cards,
    }
}

/// `renderContent`, `renderRail`, `renderTopbar` and `renderChampGrid` for one
/// state of the page.
pub fn page_view(inputs: &Inputs<'_>, state: &ViewState, env: &Env<'_>) -> PageView {
    let t = env.t;
    let query = lower(js_trim(&state.query));
    let skins = state.category == Category::Skins;
    let data = inputs.data;

    let categories = Category::ALL
        .into_iter()
        .map(|category| ToggleButton {
            key: category.button_key(),
            text: t(category.button_key()),
            pressed: state.category == category,
        })
        .collect();
    let groupings = skins.then(|| {
        Grouping::ALL
            .into_iter()
            .map(|grouping| ToggleButton {
                key: grouping.button_key(),
                text: t(grouping.button_key()),
                pressed: state.grouping == grouping,
            })
            .collect()
    });

    // The three small inventories, narrowed by the search. Icons search their
    // id, wards their name and group, emotes their name.
    let icons: Vec<&InventoryEntry> = data
        .icon_list()
        .iter()
        .filter(|entry| {
            let id = entry
                .id()
                .map_or_else(|| "undefined".to_owned(), |id| id.to_string());
            hit(&query, Some(&id), None)
        })
        .collect();
    let wards: Vec<&InventoryEntry> = data
        .ward_list()
        .iter()
        .filter(|entry| hit(&query, entry.name(), entry.group()))
        .collect();
    let emotes: Vec<&InventoryEntry> = data
        .emote_list()
        .iter()
        .filter(|entry| hit(&query, entry.name(), None))
        .collect();

    let rows = skins.then(|| skin_rows(inputs, state, &query, env));
    let owned_total = data.owned_skins().len();
    let shown_count = match state.category {
        Category::Skins => rows.as_ref().map_or(0, Vec::len),
        Category::Icons => icons.len(),
        Category::Wards => wards.len(),
        Category::Emotes => emotes.len(),
    };
    let list_total = match state.category {
        Category::Skins => owned_total,
        Category::Icons => data.icon_list().len(),
        Category::Wards => data.ward_list().len(),
        Category::Emotes => data.emote_list().len(),
    };

    // The rail: counts, the rarity grid, the search and the champion picker.
    let champion_ids: BTreeSet<Option<i64>> = data
        .owned_skins()
        .iter()
        .map(|skin| skin.champion_id.get())
        .collect();
    let sum = if skins {
        [
            SumBox {
                label: t(&state.category.sum_key()),
                value: list_total,
                unit: None,
            },
            SumBox {
                label: t("profile.col.sum.champs"),
                value: champion_ids.len(),
                unit: Some(t("profile.col.sum.champsUnit")),
            },
        ]
    } else {
        [
            SumBox {
                label: t(&state.category.sum_key()),
                value: list_total,
                unit: None,
            },
            SumBox {
                label: t("profile.col.sum.shown"),
                value: shown_count,
                unit: Some(t("profile.col.sum.shownUnit")),
            },
        ]
    };
    let rarity = skins.then(|| {
        Rarity::ORDER
            .into_iter()
            .map(|rarity| RarityCell {
                rarity,
                count: data
                    .owned_skins()
                    .iter()
                    .filter(|skin| skin_rarity(skin) == rarity)
                    .count(),
                label: rarity_label(rarity, t),
            })
            .collect()
    });
    let champs = skins.then(|| {
        let mut chips = vec![ChampChip {
            target: ChampFilter::All,
            title: t("profile.col.all"),
            text: t("profile.col.all"),
            dim: false,
            pressed: state.champ == ChampFilter::All,
            icon: None,
        }];
        let mut all: Vec<(i64, String)> = env
            .picker_assets
            .champs
            .iter()
            .flat_map(|champs| champs.iter())
            .map(|(id, champ)| {
                let name = if champ.name.is_empty() {
                    format!("#{id}")
                } else {
                    champ.name.clone()
                };
                (*id, name)
            })
            .collect();
        all.sort_by(|a, b| env.collator.compare(&a.1, &b.1));
        let hits: Vec<&(i64, String)> = all
            .iter()
            .filter(|(_, name)| hit(&query, Some(name), None))
            .collect();
        let list: Vec<&(i64, String)> = if hits.is_empty() {
            all.iter().collect()
        } else {
            hits
        };
        chips.extend(list.into_iter().map(|(id, name)| ChampChip {
            target: ChampFilter::One(*id),
            title: name.clone(),
            text: name.clone(),
            dim: !champion_ids.contains(&Some(*id)),
            pressed: state.champ == ChampFilter::One(*id),
            icon: env.picker_assets.champ_icon_url(*id),
        }));
        chips
    });
    let rail = RailView {
        sum,
        rarity,
        search_placeholder: t(if skins {
            "profile.col.search.skins"
        } else {
            "profile.col.search.generic"
        }),
        champs,
    };

    // The content: the header with the hit count, then the groups.
    let unit_key = state.category.unit_key();
    let (hits_text, groups) = match state.category {
        Category::Skins => {
            let rows = rows.unwrap_or_default();
            let owned_shown = rows.iter().filter(|row| row.owned).count();
            let hits_text = if state.show_all {
                replace_tokens(
                    &t("profile.col.hits.all"),
                    &[
                        ("n", rows.len().to_string()),
                        ("owned", owned_shown.to_string()),
                    ],
                )
            } else {
                replace_tokens(
                    &t("profile.col.hits.owned"),
                    &[
                        ("n", rows.len().to_string()),
                        ("total", owned_total.to_string()),
                    ],
                )
            };
            let (keys, order): (Vec<String>, Vec<String>) = match state.grouping {
                Grouping::Rarity => {
                    let keys = rows
                        .iter()
                        .map(|row| {
                            if row.owned {
                                rarity_label(skin_rarity(row.entry), t)
                            } else {
                                t("profile.col.notOwned")
                            }
                        })
                        .collect();
                    let order = Rarity::ORDER
                        .into_iter()
                        .map(|rarity| rarity_label(rarity, t))
                        .chain([t("profile.col.notOwned")])
                        .collect();
                    (keys, order)
                }
                Grouping::Champion => {
                    let mut ids: Vec<Option<i64>> = Vec::new();
                    match state.champ {
                        ChampFilter::All => {
                            for row in &rows {
                                let id = row.entry.champion_id.get();
                                if !ids.contains(&id) {
                                    ids.push(id);
                                }
                            }
                        }
                        ChampFilter::One(id) => ids.push(Some(id)),
                    }
                    let mut named: Vec<String> = ids
                        .iter()
                        .map(|id| champion_name(env.assets, *id))
                        .collect();
                    named.sort_by(|a, b| env.collator.compare(a, b));
                    let keys = rows.iter().map(|row| row.champion_name.clone()).collect();
                    (keys, named)
                }
            };
            let cards: Vec<SkinCard> = rows.iter().map(|row| skin_card(row, env)).collect();
            let groups = group_by(&keys, Some(order))
                .into_iter()
                .map(|(title, members)| Group {
                    count: unit_label(members.len(), &unit_key, t),
                    title,
                    grid_class: "col-grid",
                    cards: members
                        .into_iter()
                        .map(|index| Card::Skin(cards[index].clone()))
                        .collect(),
                })
                .collect();
            (hits_text, groups)
        }
        Category::Icons => {
            let cards = icons
                .iter()
                .map(|entry| Card::Plain(icon_card(entry, env)))
                .collect::<Vec<_>>();
            let groups = if cards.is_empty() {
                Vec::new()
            } else {
                vec![single_group(
                    "profile.col.cat.icons",
                    &unit_key,
                    "col-grid tiles",
                    cards,
                    env,
                )]
            };
            let hits_text = replace_tokens(
                &t("profile.col.hits.owned"),
                &[
                    ("n", icons.len().to_string()),
                    ("total", list_total.to_string()),
                ],
            );
            (hits_text, groups)
        }
        Category::Wards => {
            let keys: Vec<String> = wards
                .iter()
                .map(|entry| {
                    entry
                        .group()
                        .map_or_else(|| t("profile.collection.wards"), str::to_owned)
                })
                .collect();
            let cards: Vec<Card> = wards
                .iter()
                .map(|entry| Card::Plain(ward_card(entry, env)))
                .collect();
            let groups = group_by(&keys, None)
                .into_iter()
                .map(|(title, members)| Group {
                    count: unit_label(members.len(), &unit_key, t),
                    title,
                    grid_class: "col-grid",
                    cards: members
                        .into_iter()
                        .map(|index| cards[index].clone())
                        .collect(),
                })
                .collect();
            let hits_text = replace_tokens(
                &t("profile.col.hits.owned"),
                &[
                    ("n", wards.len().to_string()),
                    ("total", list_total.to_string()),
                ],
            );
            (hits_text, groups)
        }
        Category::Emotes => {
            let cards = emotes
                .iter()
                .map(|entry| Card::Plain(emote_card(entry, env)))
                .collect::<Vec<_>>();
            let groups = if cards.is_empty() {
                Vec::new()
            } else {
                vec![single_group(
                    "profile.collection.emotes",
                    &unit_key,
                    "col-grid tiles",
                    cards,
                    env,
                )]
            };
            let hits_text = replace_tokens(
                &t("profile.col.hits.owned"),
                &[
                    ("n", emotes.len().to_string()),
                    ("total", list_total.to_string()),
                ],
            );
            (hits_text, groups)
        }
    };

    PageView {
        categories,
        groupings,
        rail,
        content: ContentView {
            category_label: t(&state.category.head_key()),
            hits: hits_text,
            show_all: skins.then_some(state.show_all),
            catalog_card: skins && state.catalog_loading,
            empty: groups.is_empty() && !state.catalog_loading,
            groups,
        },
    }
}
