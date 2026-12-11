//! The asset catalog and the Data Dragon URL builders: the read side of
//! `LolData` that every icon and splash builds on. The builders port
//! ui/shared.js (`iconUrl`, `itemIconUrl`, `champById`, `champIconUrl`,
//! `abilityIconUrl`, `runeIconUrl`, `runeShardIconUrl`, `spellIconUrl`) and
//! ui/profile-view.js:294-325 (`profileIconUrl`, `profileIconFallbackUrl`,
//! `profileBackgroundUrl`); the golden cases in `tests/golden/assets_url.json`
//! pin them against the running JS.
//!
//! The entry types are the shared subset of the two backend command
//! responses (`get_item_db`, `get_static_meta`): the backend and the preview
//! mock emit slightly different row widths, so parsing keeps required fields
//! strict and everything else default — the URL builders only need the fields
//! they read.

use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

use crate::rune_trees::{parse_rune_trees, RuneTree};

pub(crate) const DDRAGON_CDN: &str = "https://ddragon.leagueoflegends.com/cdn";
pub(crate) const CDRAGON_LATEST: &str = "https://raw.communitydragon.org/latest";

/// The Data Dragon item icon for a resolved patch and item id.
pub(crate) fn item_icon_url_at(version: &str, id: i64) -> String {
    format!("{DDRAGON_CDN}/{version}/img/item/{id}.png")
}

/// The Data Dragon champion portrait for a resolved patch and slug.
pub(crate) fn champion_icon_url_at(version: &str, slug: &str) -> String {
    format!("{DDRAGON_CDN}/{version}/img/champion/{slug}.png")
}

/// One item of the database as the URL builders and later tabs read it. The
/// JSON is the union both producers emit; the full provenance fields the
/// backend adds stay unparsed until a consumer needs them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemEntry {
    pub name: String,
    #[serde(default)]
    pub gold: i64,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub maps: BTreeMap<String, Value>,
    #[serde(default)]
    pub sr: bool,
    #[serde(default)]
    pub from: Vec<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub asset_version: Option<String>,
}

/// One champion of the meta catalog. `abilities` maps the Q/W/E/R key to the
/// internal image file name (championFull.json only; the preview mock ships
/// rows without).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct ChampionAsset {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub abilities: BTreeMap<String, String>,
}

/// One rune (or rune tree) of the meta catalog.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RuneAsset {
    pub icon: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tree: Option<i64>,
}

/// One summoner spell of the meta catalog.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SpellAsset {
    pub img: String,
    #[serde(default)]
    pub name: String,
}

/// The `get_static_meta` response: the patch and the three catalogs for one
/// locale, all from the same documents (`ui/shared.js:593` — never mixed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StaticMeta {
    pub version: String,
    pub champions: BTreeMap<i64, ChampionAsset>,
    pub runes: BTreeMap<i64, RuneAsset>,
    pub spells: BTreeMap<i64, SpellAsset>,
    /// The runesReforged document behind `runes` (`LolData.runeTrees`): the
    /// slots and their order, which the flat index lost. `None` when the
    /// response carries no list — a producer from before the trees, or one
    /// that wrote something else — and the boards fall back to the chosen
    /// runes.
    pub rune_trees: Option<Vec<RuneTree>>,
}

impl StaticMeta {
    /// Parses a `get_static_meta` response. Rows the id of which is not a
    /// plain integer are skipped, like `loadMeta` skips them
    /// (`ui/shared.js:534`).
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let version = value
            .get("version")
            .and_then(Value::as_str)
            .filter(|version| !version.is_empty())
            .ok_or_else(|| "get_static_meta ohne version".to_owned())?
            .to_owned();
        let champions = id_table(value, "champions")?;
        let runes = id_table(value, "runes")?;
        let spells = id_table(value, "spells")?;
        Ok(Self {
            version,
            champions,
            runes,
            spells,
            rune_trees: parse_rune_trees(value.get("runeTrees")),
        })
    }
}

/// Parses one catalog of a `get_static_meta` response into an id-keyed table.
fn id_table<T: serde::de::DeserializeOwned>(
    value: &Value,
    key: &str,
) -> Result<BTreeMap<i64, T>, String> {
    let rows = value
        .get(key)
        .and_then(Value::as_object)
        .ok_or_else(|| format!("get_static_meta ohne {key}"))?;
    Ok(parse_id_rows(rows))
}

/// Parses id-keyed rows into a table, skipping rows whose id is no integer
/// or whose shape does not deserialize.
fn parse_id_rows<T: serde::de::DeserializeOwned>(rows: &Map<String, Value>) -> BTreeMap<i64, T> {
    let mut table = BTreeMap::new();
    for (id, row) in rows {
        let Ok(id) = id.parse::<i64>() else {
            continue;
        };
        if let Ok(entry) = serde_json::from_value::<T>(row.clone()) {
            table.insert(id, entry);
        }
    }
    table
}

/// Parses a `get_item_db` response: the item table keyed by id. An empty
/// table is an error, like the JS refuses an empty `data.data`
/// (`ui/shared.js:288`).
pub fn parse_item_db(value: &Value) -> Result<BTreeMap<i64, ItemEntry>, String> {
    let rows = value
        .as_object()
        .ok_or_else(|| "get_item_db ohne Item-Tabelle".to_owned())?;
    let items = parse_id_rows(rows);
    if items.is_empty() {
        return Err("get_item_db lieferte keine Items".to_owned());
    }
    Ok(items)
}

/// The patch the header pill shows: `^\d+\.\d+` of a Data Dragon version
/// (`refreshPatchPill`, ui/main.js). The CDN keeps the three-part asset
/// version internally; the pill names the patch only.
pub fn patch_prefix(version: &str) -> Option<String> {
    let (major, rest) = version.split_once('.')?;
    let minor_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    let all_digits =
        |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if !all_digits(major) || minor_len == 0 {
        return None;
    }
    Some(format!("{major}.{}", &rest[..minor_len]))
}

/// Stat shard icons live on the Data Dragon CDN even though runesReforged does
/// not index them (ui/shared.js:458). The nine official file names.
const SHARD_ICON_FILES: &[(i64, &str)] = &[
    (5001, "StatModsHealthPlusIcon.png"),
    (5002, "StatModsArmorIcon.png"),
    (5003, "StatModsMagicResIcon.png"),
    (5005, "StatModsAttackSpeedIcon.png"),
    (5007, "StatModsCDRScalingIcon.png"),
    (5008, "StatModsAdaptiveForceIcon.png"),
    (5010, "StatModsMovementSpeedIcon.png"),
    (5011, "StatModsHealthScalingIcon.png"),
    (5013, "StatModsTenacityIcon.png"),
];

/// The catalog state the URL builders read: the `LolData` fields the JS
/// builders dereference, held by the data layer. Fields stay independent so
/// the golden cases can pin every fallback alone.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Assets {
    /// The latest known patch (`LolData.version`).
    pub version: Option<String>,
    /// The patch the loaded item DB came from (`LolData.itemVersion`).
    pub item_version: Option<String>,
    /// The patch the loaded meta came from (`LolData.metaVersion`).
    pub meta_version: Option<String>,
    pub items: Option<BTreeMap<i64, ItemEntry>>,
    pub champs: Option<BTreeMap<i64, ChampionAsset>>,
    pub runes: Option<BTreeMap<i64, RuneAsset>>,
    pub spells: Option<BTreeMap<i64, SpellAsset>>,
    /// `LolData.runeTrees`: every tree with its slots, for the full rune
    /// boards.
    pub rune_trees: Option<Vec<RuneTree>>,
}

/// JS `||` over the version strings: an empty string is falsy, so a later
/// fallback wins over an empty earlier one.
pub(crate) fn fallback<'a>(first: Option<&'a str>, second: Option<&'a str>) -> Option<&'a str> {
    first
        .filter(|value| !value.is_empty())
        .or_else(|| second.filter(|value| !value.is_empty()))
}

impl Assets {
    /// The state the data layer derives from the two command responses: the
    /// meta's patch is both the latest known version and the meta version;
    /// `get_item_db` carries no version of its own (contract.md row
    /// `get_item_db`: the map only).
    pub fn from_catalogs(
        items: Option<BTreeMap<i64, ItemEntry>>,
        meta: Option<StaticMeta>,
    ) -> Self {
        match meta {
            Some(StaticMeta {
                version,
                champions,
                runes,
                spells,
                rune_trees,
            }) => Self {
                version: Some(version.clone()),
                item_version: None,
                meta_version: Some(version),
                items,
                champs: Some(champions),
                runes: Some(runes),
                spells: Some(spells),
                rune_trees,
            },
            None => Self {
                items,
                ..Self::default()
            },
        }
    }

    /// `champById` (ui/shared.js:633): resolve a champion by numeric id, or
    /// null. JADE special-mode matches report champion ids with a +60000
    /// offset (60015 = Sivir); the base id answers for them.
    pub fn champ_by_id(&self, champion_id: i64) -> Option<&ChampionAsset> {
        let champs = self.champs.as_ref()?;
        if let Some(champ) = champs.get(&champion_id) {
            return Some(champ);
        }
        if (60000..=60999).contains(&champion_id) {
            return champs.get(&(champion_id - 60000));
        }
        None
    }

    /// `itemVersion || version`: the patch an item image is served under
    /// when the row itself carries no patch.
    pub fn asset_version(&self) -> Option<&str> {
        fallback(self.item_version.as_deref(), self.version.as_deref())
    }

    /// `metaVersion || version`: the patch the champion and spell images
    /// of the meta catalog are served under.
    fn portrait_version(&self) -> Option<&str> {
        fallback(self.meta_version.as_deref(), self.version.as_deref())
    }

    /// `assetVersion || itemVersion || version`: the patch an item image
    /// is served under, with the row's own patch first when there is one.
    fn item_asset_version<'a>(&'a self, own: Option<&'a str>) -> Option<&'a str> {
        fallback(
            own,
            fallback(self.item_version.as_deref(), self.version.as_deref()),
        )
    }

    /// `champIconUrl` (ui/shared.js:643).
    pub fn champ_icon_url(&self, champion_id: i64) -> Option<String> {
        let champ = self.champ_by_id(champion_id)?;
        let version = self.portrait_version()?;
        Some(champion_icon_url_at(version, &champ.slug))
    }

    /// `abilityIconUrl` by champion id (ui/shared.js:654).
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn ability_icon_url(&self, champion_id: i64, key: &str) -> Option<String> {
        let champ = self.champ_by_id(champion_id)?;
        self.ability_icon_url_of(champ, key)
    }

    /// `abilityIconUrl` with an already resolved champion row. Ability icons
    /// come only from championFull.json, so a guessed file name never builds
    /// a URL (ui/shared.js:651).
    pub fn ability_icon_url_of(&self, champion: &ChampionAsset, key: &str) -> Option<String> {
        let file = champion
            .abilities
            .get(key.to_ascii_uppercase().as_str())
            .filter(|file| !file.is_empty())?;
        let version = self.portrait_version()?;
        Some(format!("{DDRAGON_CDN}/{version}/img/spell/{file}"))
    }

    /// `iconUrl` (ui/shared.js:399): the icon of a loaded item row. Null
    /// while the DB or the version is not loaded.
    pub fn icon_url(&self, id: i64) -> Option<String> {
        let entry = self.items.as_ref()?.get(&id)?;
        let image = entry.image.as_deref().filter(|image| !image.is_empty())?;
        let version = self.item_asset_version(entry.asset_version.as_deref())?;
        Some(format!("{DDRAGON_CDN}/{version}/img/item/{image}"))
    }

    /// `itemIconUrl` (ui/shared.js:429): built from the ID alone — Data
    /// Dragon names item images `{id}.png`, so match details show icons
    /// before item.json has loaded.
    pub fn item_icon_url(&self, id: i64) -> Option<String> {
        if id <= 0 {
            return None;
        }
        let asset_version = self
            .items
            .as_ref()
            .and_then(|items| items.get(&id))
            .and_then(|entry| entry.asset_version.as_deref());
        let version = self.item_asset_version(asset_version)?;
        Some(item_icon_url_at(version, id))
    }

    /// `runeIconUrl` (ui/shared.js:665): the icon path is versionless —
    /// Data Dragon serves it under the unversioned /cdn/img/ prefix.
    pub fn rune_icon_url(&self, rune_id: i64) -> Option<String> {
        let rune = self.runes.as_ref()?.get(&rune_id)?;
        Some(format!("{DDRAGON_CDN}/img/{}", rune.icon))
    }

    /// `runeShardIconUrl` (ui/shared.js:672): null means the UI shows a text
    /// fallback.
    pub fn rune_shard_icon_url(&self, id: i64) -> Option<String> {
        let file = SHARD_ICON_FILES
            .iter()
            .find(|(shard, _)| *shard == id)
            .map(|(_, file)| *file)?;
        Some(format!("{DDRAGON_CDN}/img/perk-images/StatMods/{file}"))
    }

    /// `spellIconUrl` (ui/shared.js:679).
    pub fn spell_icon_url(&self, spell_id: i64) -> Option<String> {
        let spell = self.spells.as_ref()?.get(&spell_id)?;
        let version = self.portrait_version()?;
        Some(format!("{DDRAGON_CDN}/{version}/img/spell/{}", spell.img))
    }

    /// `profileIconUrl` (ui/profile-view.js:291): reads the latest known
    /// patch only — never the meta version.
    pub fn profile_icon_url(&self, id: i64) -> Option<String> {
        let version = self
            .version
            .as_deref()
            .filter(|version| !version.is_empty())?;
        (id > 0).then(|| format!("{DDRAGON_CDN}/{version}/img/profileicon/{id}.png"))
    }

    /// `profileIconFallbackUrl` (ui/profile-view.js:301): new profile icons
    /// can be a patch ahead of Data Dragon, so the CDragon metadata path is
    /// the fallback. Needs no version at all.
    pub fn profile_icon_fallback_url(&self, id: i64) -> Option<String> {
        (id > 0).then(|| {
            format!("{CDRAGON_LATEST}/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/{id}.jpg")
        })
    }

    /// The profile icon pair every surface builds by hand: the Data Dragon
    /// primary and the CDragon fallback.
    pub fn profile_icon_pair(&self, id: i64) -> (Option<String>, Option<String>) {
        (
            self.profile_icon_url(id),
            self.profile_icon_fallback_url(id),
        )
    }

    /// `profileBackgroundUrl` (ui/profile-view.js:318): the splash of the
    /// champion `backgroundSkinId` encodes (`championId * 1000 + skinNum`).
    /// The file name uses the slug (MonkeyKing), never the display name.
    pub fn profile_background_url(&self, background_skin_id: i64) -> Option<String> {
        if background_skin_id <= 0 {
            return None;
        }
        let champ_id = background_skin_id / 1000;
        let skin_num = background_skin_id % 1000;
        let champ = self.champ_by_id(champ_id)?;
        Some(format!(
            "{DDRAGON_CDN}/img/champion/splash/{}_{skin_num}.jpg",
            champ.slug
        ))
    }
}

/// `LolData.champId(key)`: the champion id of a name or slug. Exact match
/// after normalization; the last matching row wins.
pub fn champ_id(assets: &Assets, key: &str) -> Option<i64> {
    let champs = assets.champs.as_ref()?;
    let wanted = crate::context::normalize(key);
    let mut found = None;
    for (id, champ) in champs {
        if crate::context::normalize(&champ.name) == wanted
            || crate::context::normalize(&champ.slug) == wanted
        {
            found = Some(*id);
        }
    }
    found
}
