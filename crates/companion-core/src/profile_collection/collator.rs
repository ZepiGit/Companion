//! The name order of the collection: the champion names of the groups and of
//! the picker, and the skin names that break a tie. The old UI sorts them with
//! `localeCompare` and no locale, so the order follows the default locale of
//! the WebView — the same situation as the champion lists of the Champs tab
//! (`champs_model::NameRanks`). The app lets the WebView sort the names once and
//! hands the answer here as a rank table; without one, or while it does not
//! hold every name a sort needs, the sort uses the root order.

use std::cmp::Ordering;

use crate::assets_url::Assets;
use crate::builds_model::locale_compare;
use crate::champs_model::NameRanks;

use super::data::{Collection, SkinEntry};

/// `champName(id)`: the catalog's name, else `#<id>`. A skin without a
/// champion id reads as `#undefined`, like the template string of the JS.
pub fn champion_name(assets: &Assets, champion_id: Option<i64>) -> String {
    match champion_id {
        Some(id) => assets
            .champ_by_id(id)
            .map_or_else(|| format!("#{id}"), |champ| champ.name.clone()),
        None => "#undefined".to_owned(),
    }
}

/// A comparison of names: by the WebView's rank when its table holds every
/// name of the sort, otherwise by the root order. One rule for the whole sort,
/// never a mix of both.
#[derive(Clone, Copy)]
pub struct Collator<'a> {
    ranks: Option<&'a NameRanks>,
}

impl<'a> Collator<'a> {
    /// The root order only.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn root() -> Self {
        Self { ranks: None }
    }

    /// The table, if it holds all of `names`.
    pub fn for_names<'n>(
        ranks: Option<&'a NameRanks>,
        names: impl IntoIterator<Item = &'n str>,
    ) -> Self {
        let ranks = ranks.filter(|ranks| names.into_iter().all(|name| ranks.rank(name).is_some()));
        Self { ranks }
    }

    pub fn compare(&self, a: &str, b: &str) -> Ordering {
        match self
            .ranks
            .and_then(|ranks| ranks.rank(a).zip(ranks.rank(b)))
        {
            Some((rank_a, rank_b)) => rank_a.cmp(&rank_b),
            None => locale_compare(a, b),
        }
    }
}

/// The catalog name of a champion, or `#<id>` while the catalog carries no
/// name for it. (Unlike [`champion_name`], which keeps an empty catalog name
/// of a known champion as it is.)
pub(crate) fn catalog_name(id: i64, name: &str) -> String {
    if name.is_empty() {
        format!("#{id}")
    } else {
        name.to_owned()
    }
}

/// The names of the champion table of one catalog snapshot.
fn table_names(assets: &Assets) -> impl Iterator<Item = String> + '_ {
    assets
        .champs
        .iter()
        .flat_map(|champs| champs.iter())
        .map(|(id, champ)| catalog_name(*id, &champ.name))
}

/// Every name the collection compares: the champions of both catalog
/// snapshots (the picker lists one, the group order reads the other), the
/// champions the skins belong to (`#<id>` when a catalog does not know them)
/// and the skin names. The app asks the WebView to sort exactly these. The
/// picker and the content may hold different snapshots, and each sort must
/// find its names in the table.
pub fn collation_names(
    data: &Collection,
    catalog: Option<&[SkinEntry]>,
    content_assets: &Assets,
    picker_assets: &Assets,
) -> Vec<String> {
    let mut names: Vec<String> = table_names(picker_assets)
        .chain(table_names(content_assets))
        .collect();
    for skin in data
        .owned_skins()
        .iter()
        .chain(catalog.into_iter().flatten())
    {
        for assets in [content_assets, picker_assets] {
            names.push(champion_name(assets, skin.champion_id.get()));
        }
        names.push(skin.name.as_str().unwrap_or_default().to_owned());
    }
    names.sort();
    names.dedup();
    names
}
