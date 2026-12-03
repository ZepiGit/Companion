//! The trends view of the champion page (`ui/trends.js`): win, pick and ban
//! rate over the patches as SVG charts with the rank cards above them.
//!
//! What the view shows, which fetch a step asks for and which answer may still
//! render is decided in `companion_core::trends::page`: every load carries a
//! sequence number and the context it asked for, and an answer of an older
//! load, of a closed panel or of another context — `Ok` or `Err` — changes
//! nothing. This module wires the page to the backend, to the champion page's
//! context (champion, lane, rank, region), to the history route and to the
//! catalog; the components paint what the page holds. A rebuild of the content
//! mounts it anew (`crate::remount::Remount` over the page's generation), so
//! the champion icon of a new page starts over.
//!
//! The context reaches the view where the old page called
//! `syncChampionTrends` / `ChampionTrends.setContext`, in the same order
//! against the recommendation load: the rank and the region hand it over
//! before the champion page reloads (so a lane AUTO resolved to stays), a
//! champion pick and a lane tab after the reload started, and a rendered
//! recommendation with the lane it resolved. Nothing else moves it — not a
//! reload of its own, not a setting another window stored.
//!
//! What a render wrote stays in the language of that render: the old page
//! writes plain text into the host (no `data-i18n`, nothing in
//! `onI18nApply`), so a language switch changes it only with the next render.

pub mod cards;
pub mod chart;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod remount_tests;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::TabId;
use companion_core::trends::chart::VIEW_WIDTH;
use companion_core::trends::page::{Env, Request, Settled, Step, TrendsPage};
use companion_core::trends::route::{parse_deep_link, DeepLink};
use companion_core::trends::{position_for, TrendsChamp, TrendsNext};
use companion_ipc::backend::Backend;
use companion_ipc::payloads::trends::ChampionTrendsPayload;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::Value;

use super::detail::DetailTab;
use super::StateCell;
use crate::data::static_data::CatalogState;
use crate::remount::Remount;
use crate::state::{AppBackend, AppState};

/// `fetch_champion_trends`: the answer must have the shape of the wire type;
/// the page then reads the JSON the backend sent.
pub async fn fetch_trends(backend: &impl Backend, args: Value) -> Result<Value, String> {
    let value = backend
        .invoke(CommandName::FetchChampionTrends, args)
        .await?;
    serde_json::from_value::<ChampionTrendsPayload>(value.clone())
        .map_err(|error| error.to_string())?;
    Ok(value)
}

/// One answer of the load `request` stands for, applied to the page as it is
/// when the answer arrives.
pub async fn run_fetch(
    cell: &impl StateCell<TrendsPage>,
    backend: &impl Backend,
    request: Request,
    icon: impl FnOnce(i64) -> String,
) -> Settled {
    let args = serde_json::to_value(&request.args).unwrap_or(Value::Null);
    let answer = fetch_trends(backend, args).await;
    cell.with_state(|page| page.settled(&request, answer, icon))
}

/// Reports the hash of the address once and again on every change. A second
/// install (a remount) replaces the first listener instead of stacking; the
/// trailing await keeps the eval channel open.
const HASH_SCRIPT: &str = r#"
window.__companionTrendsHash?.abort();
const controller = new AbortController();
window.__companionTrendsHash = controller;
dioxus.send(window.location.hash);
window.addEventListener("hashchange", () => dioxus.send(window.location.hash), { signal: controller.signal });
await new Promise(() => {});
"#;

/// Reports the width the old page's responsive canvas takes in the trends
/// host, the way Chart.js 4.5.1 sizes it: its `ResizeObserver` watches the
/// canvas container (`.trend-canvas-wrap`) and hands `entry.contentRect.width`
/// — the content box in layout pixels, before the page zoom of the autoscale
/// (`document.documentElement.style.zoom`) — to `getMaximumSize`, which rounds
/// it to a tenth (`Math.round(10 * w) / 10`); `retinaScale` rounds the chart
/// width to a tenth again (no floor). An entry of zero size (a hidden panel)
/// is skipped like the library skips it; the charts keep their last layout.
/// The first container is watched and replaced when a new page rebuilds the
/// content. A second install replaces the first.
const WIDTH_SCRIPT: &str = r#"
window.__companionTrendsWidth?.();
let host = document.getElementById("champion-trends-content");
while (!host) {
  await new Promise((resolve) => requestAnimationFrame(resolve));
  host = document.getElementById("champion-trends-content");
}
{
  const tenth = (value) => Math.round(10 * value) / 10;
  let last = 0;
  let watched = null;
  const resize = new ResizeObserver((entries) => {
    const entry = entries[entries.length - 1];
    const { width, height } = entry.contentRect;
    if (width === 0 && height === 0) return;
    const chart = tenth(tenth(width));
    if (chart > 0 && chart !== last) {
      last = chart;
      dioxus.send(chart);
    }
  });
  const follow = () => {
    const wrap = host.querySelector(".trend-canvas-wrap");
    if (wrap === watched) return;
    if (watched) resize.unobserve(watched);
    watched = wrap;
    if (wrap) resize.observe(wrap);
  };
  const mutations = new MutationObserver(follow);
  mutations.observe(host, { childList: true, subtree: true });
  window.__companionTrendsWidth = () => { resize.disconnect(); mutations.disconnect(); };
  follow();
}
await new Promise(() => {});
"#;

/// The trends view's state and its load chain.
#[derive(Clone)]
pub struct TrendsHandle {
    backend: Rc<AppBackend>,
    pub page: Signal<TrendsPage>,
    /// `location.hash` as the page last knew it.
    pub hash: Signal<String>,
    /// A deep link that waits for the names.
    link: Signal<Option<DeepLink>>,
    /// The language the content of a generation was painted in.
    painted: Rc<Cell<Option<(u64, Lang)>>>,
    /// The width the charts lay out at once their container is measured:
    /// layout pixels (the page zoom of the autoscale not applied), rounded to
    /// a tenth, as the old responsive canvas took it. The SVG carries it as its
    /// width, so the page zoom scales the drawing like it scaled the canvas.
    pub width: Signal<Option<f64>>,
}

impl TrendsHandle {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            backend,
            page: Signal::new(TrendsPage::new()),
            hash: Signal::new(String::new()),
            link: Signal::new(None),
            painted: Rc::new(Cell::new(None)),
            width: Signal::new(None),
        }
    }

    /// The language the content of `generation` is painted in: the language of
    /// the moment it was built, the current one for a content not painted yet.
    pub fn painted_lang(&self, state: &AppState, generation: u64) -> Lang {
        match self.painted.get() {
            Some((painted, lang)) if painted == generation => lang,
            _ => {
                let lang = state.lang_peek();
                self.painted.set(Some((generation, lang)));
                lang
            }
        }
    }

    /// Notes the language of a content the page just built.
    fn note_painted(&self, state: &AppState) {
        let generation = self.page.peek().generation;
        self.painted_lang(state, generation);
    }

    /// `LolData.champs` as the view reads it.
    fn champs(state: &AppState) -> BTreeMap<i64, TrendsChamp> {
        state
            .data
            .static_data
            .assets()
            .champs
            .iter()
            .flatten()
            .map(|(id, champ)| {
                (
                    *id,
                    TrendsChamp {
                        name: champ.name.clone(),
                        slug: champ.slug.clone(),
                    },
                )
            })
            .collect()
    }

    /// Runs `apply` on the page with what it reads around it: the champion
    /// table, the search text, the lane tab, the stored rank and region and
    /// the hash.
    fn run<R>(&self, state: &AppState, apply: impl FnOnce(&mut TrendsPage, &Env<'_>) -> R) -> R {
        self.run_with(state, &Self::champs(state), apply)
    }

    /// [`Self::run`] over the champion table the caller built already.
    fn run_with<R>(
        &self,
        state: &AppState,
        champs: &BTreeMap<i64, TrendsChamp>,
        apply: impl FnOnce(&mut TrendsPage, &Env<'_>) -> R,
    ) -> R {
        let input = state.data.champs.rec_input.peek().clone();
        let lane = state.data.champs.rec_pos.peek().clone();
        let (tier, region) = {
            let prefs = state.prefs();
            let prefs = prefs.peek();
            (
                prefs.get(PrefKeys::REC_TIER_V1).map(str::to_owned),
                prefs.get(PrefKeys::REC_REGION_V1).map(str::to_owned),
            )
        };
        let hash = self.hash.peek().clone();
        let env = Env {
            champs,
            input: &input,
            lane: &lane,
            stored_tier: tier.as_deref(),
            stored_region: region.as_deref(),
            hash: &hash,
        };
        let result = self.page.with_state(|page| apply(page, &env));
        self.note_painted(state);
        result
    }

    /// What a step asks for: the route is written, the fetch goes out.
    fn apply(&self, state: &AppState, step: Step) {
        if let Some(route) = step.route {
            self.write_route(route);
        }
        if let Some(request) = step.fetch {
            self.spawn_fetch(state, request);
        }
    }

    /// `history.replaceState(null, "", route)`.
    fn write_route(&self, route: String) {
        let mut hash = self.hash;
        hash.set(route.clone());
        let script = format!(
            "history.replaceState(null, \"\", {});",
            Value::String(route)
        );
        spawn(async move {
            let _ = dioxus::document::eval(&script).await;
        });
    }

    fn spawn_fetch(&self, state: &AppState, request: Request) {
        let this = self.clone();
        let state = state.clone();
        spawn(async move {
            let backend = this.backend.clone();
            run_fetch(&this.page, backend.as_ref(), request, |id| {
                // `LolData.champIconUrl` at the moment the page is built.
                state
                    .data
                    .static_data
                    .assets()
                    .champ_icon_url(id)
                    .unwrap_or_default()
            })
            .await;
            this.note_painted(&state);
        });
    }

    /// `syncChampionTrends`: the champion page's context goes to the view —
    /// the shown champion, its lane (the lane the provider resolved while the
    /// tab says AUTO), the rank and the region, as the page holds them at this
    /// moment. The callers run it where the old page did: a reload empties the
    /// resolved lane, so the rank and the region call it before they reload.
    pub fn sync(&self, state: &AppState) {
        let detail = &state.data.champs.detail;
        let (champion, recommended_slug, recommended_position) = {
            let page = detail.page.peek();
            (
                page.champion,
                page.last_champ.as_ref().map(|champ| champ.slug.clone()),
                page.last_rec
                    .as_ref()
                    .and_then(|rec| rec.get("position"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            )
        };
        let Some(champion) = champion else {
            return;
        };
        let champs = Self::champs(state);
        let champ = champs.get(&champion);
        let rec_pos = state.data.champs.rec_pos.peek().clone();
        let (tier, region) = {
            let prefs = state.prefs();
            let prefs = prefs.peek();
            (
                prefs
                    .get(PrefKeys::REC_TIER_V1)
                    .filter(|tier| !tier.is_empty())
                    .unwrap_or("emerald")
                    .to_owned(),
                prefs
                    .get(PrefKeys::REC_REGION_V1)
                    .filter(|region| !region.is_empty())
                    .unwrap_or("GLOBAL")
                    .to_owned(),
            )
        };
        let next = TrendsNext {
            champion_id: Some(champion as f64),
            name: champ.map(|champ| champ.name.clone()),
            position: Some(position_for(
                &rec_pos,
                champ.map(|champ| champ.slug.as_str()),
                recommended_slug.as_deref(),
                recommended_position.as_deref(),
            )),
            tier: Some(tier),
            region: Some(region),
            ..TrendsNext::default()
        };
        let step = self.run_with(state, &champs, |page, env| page.set_context(&next, env));
        self.apply(state, step);
    }

    /// The Trends tab: the panel opens, the route follows, the context loads.
    pub fn open(&self, state: &AppState) {
        let step = self.run(state, |page, env| page.open(env, true));
        self.apply(state, step);
    }

    /// The build panel is back (`showBuild`).
    pub fn show_build(&self) {
        let hash = self.hash.peek().clone();
        let route = self.page.with_state(|page| page.show_build(&hash));
        if let Some(route) = route {
            self.write_route(route);
        }
    }

    /// The retry button.
    pub fn retry(&self, state: &AppState) {
        let request = self.run(state, |page, env| page.load(env));
        self.apply(
            state,
            Step {
                fetch: request,
                route: None,
            },
        );
    }

    /// The address changed (or was read at the start): a trends link waits for
    /// the names, anything else is left alone.
    pub fn hash_changed(&self, hash: String) {
        let mut link = self.link;
        link.set(parse_deep_link(&hash));
        let mut stored = self.hash;
        stored.set(hash);
    }

    /// `restoreRoute` once the names are in, with the champion page's
    /// hand-offs in the old order (`TrendsPage::restore_in_page`): the lane
    /// and the champion of the link reach the champs tab and replace the
    /// link's rank and region with the stored ones before the view opens and
    /// loads. Every load a step asks for goes out in order; an earlier one is
    /// stale by the time it answers.
    pub fn restore(&self, state: &AppState, link: DeepLink) {
        // `recChampId`: the champion the page shows.
        let shown = state.data.champs.detail.page.peek().champion;
        let Some((handoff, steps)) =
            self.run(state, |page, env| page.restore_in_page(&link, env, shown))
        else {
            return;
        };
        state.switch_tab(TabId::Recs);
        // `setRecPos(role, false)`: the lane tab moves, nothing reloads.
        let mut rec_pos = state.data.champs.rec_pos;
        rec_pos.set(handoff.role);
        let mut tab = state.data.champs.detail.tab;
        tab.set(DetailTab::Trends);
        for step in steps {
            self.apply(state, step);
        }
        // `selectChampion`: the champion page loads the linked champion. Its
        // hand-off to the view already ran above; when the load starts it
        // hands over the same context again, which changes nothing.
        if let Some((id, name)) = handoff.select {
            state.data.champion.select_keeping_view(state, id, &name);
        }
    }
}

/// The content of the trends panel: it restores a trends link and paints what
/// the page holds, in the language of the render that built it.
#[component]
pub fn TrendsContent() -> Element {
    let state = use_context::<AppState>();
    let trends = state.data.champs.trends.clone();

    // The address is read once and on every change.
    {
        let trends = trends.clone();
        use_hook(move || {
            spawn(async move {
                let mut eval = dioxus::document::eval(HASH_SCRIPT);
                while let Ok(hash) = eval.recv::<String>().await {
                    trends.hash_changed(hash);
                }
            });
        });
    }

    // The charts lay out at the width of their container, like the old
    // responsive canvas, again whenever it changes.
    {
        let trends = trends.clone();
        use_hook(move || {
            spawn(async move {
                let mut eval = dioxus::document::eval(WIDTH_SCRIPT);
                let mut width = trends.width;
                while let Ok(measured) = eval.recv::<f64>().await {
                    if *width.peek() != Some(measured) {
                        width.set(Some(measured));
                    }
                }
            });
        });
    }

    // A trends link waits for the names; a failed load of them ends the wait
    // like the old page's swallowed rejection.
    {
        let state = state.clone();
        let trends = trends.clone();
        use_effect(move || {
            let waiting = trends.link.read().clone();
            let settled = !matches!(
                state.data.static_data.state.read().meta,
                CatalogState::Loading
            );
            let Some(link) = waiting else {
                return;
            };
            if !settled {
                return;
            }
            let mut pending = trends.link;
            pending.set(None);
            trends.restore(&state, link);
        });
    }

    let page = trends.page.read();
    let generation = page.generation;
    let content = page.content.clone();
    drop(page);
    // Not `state.lang()`: a language switch alone does not paint the host again.
    let lang = trends.painted_lang(&state, generation);
    let width = trends.width.read().unwrap_or(VIEW_WIDTH);
    let retry_state = state.clone();
    let retry_handle = trends.clone();
    rsx! {
        div { id: "champion-trends-content",
            Remount { epoch: generation,
                cards::TrendsBody {
                    content,
                    lang,
                    width,
                    on_retry: move |_| retry_handle.retry(&retry_state),
                }
            }
        }
    }
}

/// The label of the panel's busy state for the section attribute.
pub fn busy_attribute(busy: bool) -> &'static str {
    if busy {
        "true"
    } else {
        "false"
    }
}
