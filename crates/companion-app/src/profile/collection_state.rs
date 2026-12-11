//! The state and the load chains of the collection sub-tab: the open page,
//! the session cache of the `get_collection` answers and the ward emblems that
//! arrive as data URIs. The port of `fetchCollection`, the closure state of
//! `collectionView` and `hydrateWardImage` of ui/profile-view.js.
//!
//! Dioxus-free: the chains run over a [`ProfileHost`] and the [`Backend`]
//! seam, so a scripted backend drives them in the tests.
//!
//! Every answer belongs to the request that asked for it, and only the newest
//! request of its cache key may be recorded: an answer that was overtaken —
//! `Ok` and `Err` alike — is dropped, so a late failure never replaces newer
//! data and a late success never replaces a newer failure. An answer also
//! belongs to the page that asked: a page that left, or was replaced by
//! another, receives nothing (`wrap.isConnected`). The cache is keyed by the
//! account and by "with catalog"; it outlives the page and holds failures too,
//! as the module-level map of the old UI does — but only until the client
//! connects again, so an answer of a closed client does not outlive it.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::profile_collection::view::{ShowAll, ViewState};
use companion_core::profile_collection::{
    ward_asset_url, Category, Collection, Grouping, SkinEntry,
};
use companion_core::profile_overview::valid_puuid;
use companion_core::sequence::LoadSequence;
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, GetCollectionArgs, GetCollectionAssetArgs};
use serde_json::Value;

use crate::profile::state::ProfileHost;

/// The key of the session cache (`${validPuuid(puuid) || "me"}|${catalog}`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FetchKey {
    pub account: String,
    pub catalog: bool,
}

impl FetchKey {
    pub(crate) fn new(puuid: Option<&str>, catalog: bool) -> Self {
        Self {
            account: puuid
                .and_then(valid_puuid)
                .unwrap_or_else(|| "me".to_owned()),
            catalog,
        }
    }
}

/// What one request came to: the cache holds these.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Data(Rc<Collection>),
    /// An answer that is no object (`d && typeof d === "object"` fails).
    NoData,
    /// The request failed. The error text is not kept: the page only ever
    /// shows the unavailable card for it.
    Failed,
}

impl Answer {
    fn of(outcome: Result<Value, String>) -> Self {
        match outcome {
            Err(_) => Self::Failed,
            Ok(value @ Value::Object(_)) => serde_json::from_value(value)
                .map_or(Self::NoData, |collection| Self::Data(Rc::new(collection))),
            Ok(_) => Self::NoData,
        }
    }
}

/// What the open page shows while and after its data loads.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Loading,
    /// The request failed: the unavailable card.
    Unavailable,
    /// `null`, a non-object or `{}`: nothing to show.
    Empty,
    Ready(Rc<Collection>),
}

/// A request the caller must run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fetch {
    pub request: u64,
    pub key: FetchKey,
    /// The argument: the valid puuid of the page, or `null` for the own account.
    pub puuid: Option<String>,
}

/// The page that is open (`collectionView`): its controls, its data and the
/// catalog of champions its cards were built with.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: u64,
    puuid: Option<String>,
    pub phase: Phase,
    pub view: ViewState,
    /// `catalogRows`: `Some` once the catalog request answered, an empty list
    /// when it failed.
    pub catalog: Option<Rc<Vec<SkinEntry>>>,
    /// The champion catalog of the last render of the content. The old UI builds
    /// the image sources of its cards when it renders; a catalog that arrives
    /// later is picked up by the next render, never by a card that is there.
    pub assets: Rc<Assets>,
    /// The catalog of the last render of the champion picker.
    pub picker_assets: Rc<Assets>,
    /// Counts every render of the content: the cards of an older one are gone.
    pub build: u64,
    /// Counts every render of the champion picker.
    pub picker_build: u64,
    /// The epoch the search input is mounted under: the reset starts a new one.
    pub search_epoch: u64,
    open_request: Option<u64>,
    catalog_request: Option<u64>,
}

impl Page {
    /// `render()`, the search and a click on a chip: the content and the
    /// champion picker are built anew, each with the catalog of this moment.
    fn render(&mut self, assets: Rc<Assets>) {
        self.picker_build += 1;
        self.picker_assets = assets.clone();
        self.render_content(assets);
    }

    /// `renderContent()` alone: the catalog switch and its answer rebuild the
    /// cards and leave the champion picker as it was built.
    fn render_content(&mut self, assets: Rc<Assets>) {
        self.build += 1;
        self.assets = assets;
    }
}

/// The whole state of the collection tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CollectionState {
    /// One number per page: opening the sub-tab starts one.
    pages: LoadSequence,
    page: Option<Page>,
    /// The newest request per cache key.
    requests: BTreeMap<FetchKey, u64>,
    next_request: u64,
    /// The answers of the session (`collectionCache`), failures included,
    /// since the client last connected.
    cache: BTreeMap<FetchKey, Answer>,
    /// The last request made before the client last connected: its answer,
    /// and that of every older one, reaches the page that asked but not the
    /// cache.
    asked_before_connect: u64,
}

impl CollectionState {
    pub fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }

    /// The cached answer of a key.
    #[cfg(test)]
    pub(crate) fn cached(&self, key: &FetchKey) -> Option<&Answer> {
        self.cache.get(key)
    }

    fn begin_request(&mut self, key: &FetchKey) -> u64 {
        self.next_request += 1;
        self.requests.insert(key.clone(), self.next_request);
        self.next_request
    }

    /// The sub-tab opened: a fresh page over the account `puuid`. The data
    /// comes from the session cache when it is there; otherwise the returned
    /// request is the caller's to run.
    pub(crate) fn begin_page(
        &mut self,
        puuid: Option<&str>,
        assets: Rc<Assets>,
    ) -> (u64, Option<Fetch>) {
        let id = self.pages.begin();
        let key = FetchKey::new(puuid, false);
        let mut page = Page {
            id,
            puuid: puuid.and_then(valid_puuid),
            phase: Phase::Loading,
            view: ViewState::default(),
            catalog: None,
            assets: assets.clone(),
            picker_assets: assets.clone(),
            build: 0,
            picker_build: 0,
            search_epoch: 0,
            open_request: None,
            catalog_request: None,
        };
        let fetch = match self.cache.get(&key).cloned() {
            Some(answer) => {
                apply_open(&mut page, &answer, assets);
                None
            }
            None => {
                let request = self.begin_request(&key);
                page.open_request = Some(request);
                Some(Fetch {
                    request,
                    puuid: page.puuid.clone(),
                    key,
                })
            }
        };
        self.page = Some(page);
        (id, fetch)
    }

    /// The page of `id` left (a sub-tab or another profile took its place); a
    /// newer page stays.
    pub fn end_page(&mut self, id: u64) {
        if self.page.as_ref().is_some_and(|page| page.id == id) {
            self.page = None;
        }
    }

    /// The client (re)connected. What the cache holds was answered without
    /// it or by an earlier connection — a closed client answers `{}`, which
    /// reads as an empty collection — so the next opening asks again. A
    /// request on its way still answers its page, but its answer is not kept.
    pub fn client_connected(&mut self) {
        self.cache.clear();
        self.asked_before_connect = self.next_request;
    }

    /// The end of a request. Only the newest request of its key is recorded
    /// and delivered; the page receives it only while it is the page that asked.
    /// `assets` is the champion catalog of this moment (the data arrival is a
    /// render).
    pub(crate) fn finish(
        &mut self,
        page: u64,
        fetch: &Fetch,
        outcome: Result<Value, String>,
        assets: Rc<Assets>,
    ) -> Finished {
        if self.requests.get(&fetch.key) != Some(&fetch.request) {
            return Finished::Stale;
        }
        let answer = Answer::of(outcome);
        let kept = if fetch.request > self.asked_before_connect {
            self.cache.insert(fetch.key.clone(), answer.clone());
            Finished::Cached
        } else {
            Finished::Stale
        };
        let Some(open) = self.page.as_mut().filter(|open| open.id == page) else {
            return kept;
        };
        if fetch.key.catalog {
            if open.catalog_request != Some(fetch.request) {
                return kept;
            }
            open.catalog_request = None;
            apply_catalog(open, &answer, assets);
        } else {
            if open.open_request != Some(fetch.request) {
                return kept;
            }
            open.open_request = None;
            apply_open(open, &answer, assets);
        }
        Finished::Delivered
    }

    /// Runs `apply` on the page of `id`, if it is still the open one.
    fn with_page<R>(&mut self, id: u64, apply: impl FnOnce(&mut Page) -> R) -> Option<R> {
        self.page.as_mut().filter(|page| page.id == id).map(apply)
    }

    /// `cat = id; render()`.
    pub fn set_category(&mut self, id: u64, category: Category, assets: Rc<Assets>) {
        self.with_page(id, |page| {
            if page.view.set_category(category) {
                page.render(assets);
            }
        });
    }

    /// `group = id; render()`.
    pub fn set_grouping(&mut self, id: u64, grouping: Grouping, assets: Rc<Assets>) {
        self.with_page(id, |page| {
            if page.view.set_grouping(grouping) {
                page.render(assets);
            }
        });
    }

    /// A click on a champion chip (`None` is the "All" chip).
    pub fn pick_champion(&mut self, id: u64, champion: Option<i64>, assets: Rc<Assets>) {
        self.with_page(id, |page| {
            match champion {
                Some(champion) => page.view.pick_champion(champion),
                None => page.view.pick_all(),
            }
            page.render(assets);
        });
    }

    /// The debounced search text.
    pub fn set_query(&mut self, id: u64, query: String, assets: Rc<Assets>) {
        self.with_page(id, |page| {
            page.view.query = query;
            page.render(assets);
        });
    }

    /// The action of the empty state: no search, no champion; the search
    /// input is built anew, so it shows the empty text.
    pub fn reset_search(&mut self, id: u64, assets: Rc<Assets>) {
        self.with_page(id, |page| {
            page.view.reset_search();
            page.search_epoch += 1;
            page.render(assets);
        });
    }

    /// `toggleShowAll`: the catalog is fetched on the first switch and served
    /// from the session cache afterwards. The returned request is the caller's
    /// to run.
    pub(crate) fn toggle_show_all(&mut self, id: u64, assets: Rc<Assets>) -> Option<Fetch> {
        let (key, action) = {
            let page = self.page.as_mut().filter(|page| page.id == id)?;
            let key = FetchKey::new(page.puuid.as_deref(), true);
            let known = page.catalog.is_some();
            (key, page.view.toggle_show_all(known))
        };
        let cached = self.cache.get(&key).cloned();
        let request = match (action, &cached) {
            (ShowAll::FetchCatalog, None) => Some(self.begin_request(&key)),
            _ => None,
        };
        let page = self.page.as_mut()?;
        match (action, cached, request) {
            // The session already has the catalog: it arrives at once.
            (ShowAll::FetchCatalog, Some(answer), _) => apply_catalog(page, &answer, assets),
            (ShowAll::FetchCatalog, None, request) => {
                page.catalog_request = request;
                page.render_content(assets);
            }
            (ShowAll::Rebuild, ..) => page.render_content(assets),
        }
        request.map(|request| Fetch {
            request,
            puuid: page.puuid.clone(),
            key,
        })
    }
}

/// What became of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finished {
    /// The request was overtaken by a newer one of the same key, or by a
    /// connect of the client, and no page waited for it: dropped.
    Stale,
    /// Recorded in the session cache; no page waited for it.
    Cached,
    /// The page that asked shows it; recorded unless the client connected
    /// after it was asked.
    Delivered,
}

fn apply_open(page: &mut Page, answer: &Answer, assets: Rc<Assets>) {
    page.phase = match answer {
        Answer::Failed => Phase::Unavailable,
        Answer::NoData => Phase::Empty,
        Answer::Data(collection) if collection.is_empty() => Phase::Empty,
        Answer::Data(collection) => Phase::Ready(collection.clone()),
    };
    page.render(assets);
}

/// `if (!error && Array.isArray(full?.catalog)) catalogRows = full.catalog;
/// else catalogRows = []`.
fn apply_catalog(page: &mut Page, answer: &Answer, assets: Rc<Assets>) {
    let rows = match answer {
        Answer::Data(collection) => collection.catalog.value().cloned().unwrap_or_default(),
        _ => Vec::new(),
    };
    page.catalog = Some(Rc::new(rows));
    page.view.catalog_loading = false;
    page.render_content(assets);
}

/// The request of the open page: `get_collection` with the account and
/// whether the catalog is wanted. The chain outlives the component that
/// started it.
pub(crate) async fn run_fetch(
    host: &impl ProfileHost,
    backend: &impl Backend,
    page: u64,
    fetch: Fetch,
) {
    let args = serde_json::to_value(GetCollectionArgs {
        puuid: fetch.puuid.clone(),
        catalog: fetch.key.catalog.then_some(true),
    })
    .expect("args serialize");
    let outcome = backend.invoke(CommandName::GetCollection, args).await;
    let assets = host.live_assets();
    host.with_collection(|state| state.finish(page, &fetch, outcome, assets));
}

/// The ward emblems that arrived as data URIs, by the card that asked. A card
/// is a host (`host.isConnected`): the request is its own, and an answer for a
/// card that is gone — rebuilt by a newer render, or left with the page — is
/// dropped, whatever it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WardImages {
    next: u64,
    live: BTreeSet<u64>,
    images: BTreeMap<u64, String>,
}

impl WardImages {
    /// How many cards asked so far.
    #[cfg(test)]
    pub fn asked(&self) -> u64 {
        self.next
    }

    /// A ward card was built: the request number it asks with.
    pub fn begin(&mut self) -> u64 {
        self.next += 1;
        self.live.insert(self.next);
        self.next
    }

    /// The card is gone.
    pub fn end(&mut self, request: u64) {
        self.live.remove(&request);
        self.images.remove(&request);
    }

    /// The end of a request: the image of a card that is still there, if the
    /// backend answered with an image as a data URI. The old page accepts any
    /// `data:` answer; an image source must be an image, so that is what is asked.
    pub fn finish(&mut self, request: u64, outcome: Result<Value, String>) -> bool {
        if !self.live.contains(&request) {
            return false;
        }
        match outcome {
            Ok(Value::String(uri)) if uri.starts_with("data:image/") => {
                self.images.insert(request, uri);
                true
            }
            _ => false,
        }
    }

    pub fn image(&self, request: u64) -> Option<&str> {
        self.images.get(&request).map(String::as_str)
    }
}

/// The emblem of a ward the metadata has no image path for
/// (`hydrateWardImage`): `get_collection_asset` answers a data URI, because
/// the CDN host is not on the content security policy. Best effort: the card
/// keeps its monogram when the request fails.
pub async fn run_ward(host: &impl ProfileHost, backend: &impl Backend, request: u64, ward_id: i64) {
    let args = serde_json::to_value(GetCollectionAssetArgs {
        url: ward_asset_url(ward_id),
    })
    .expect("args serialize");
    let outcome = backend.invoke(CommandName::GetCollectionAsset, args).await;
    host.with_wards(|wards| wards.finish(request, outcome));
}
