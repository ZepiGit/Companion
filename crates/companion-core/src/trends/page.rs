//! The trends controller of `ui/trends.js` as a state machine: what
//! `#champion-trends-content` shows, which fetch a step asks for, which route
//! it writes, and which answers may still render.
//!
//! Every load takes a sequence number (`requestId`) and remembers the context
//! it asked for. An answer renders only while its load is the newest one, the
//! page is open and the context is still the one it asked for — `Ok` and `Err`
//! alike. Any other answer changes nothing.

use std::collections::BTreeMap;

use serde_json::Value;

use super::route::{is_trends_route, route_for, DeepLink, CHAMPIONS_ROUTE};
use super::view::{description_count, has_no_series, has_page_shape};
use super::{
    default_context_at, fetch_args, normalize_context, same_context, FetchArgs, TrendsChamp,
    TrendsContext, TrendsNext, VALID_POSITIONS,
};

/// What a call reads from the page around the controller.
#[derive(Clone, Copy, Debug)]
pub struct Env<'a> {
    /// `LolData.champs`.
    pub champs: &'a BTreeMap<i64, TrendsChamp>,
    /// The text of `#rec-champ`.
    pub input: &'a str,
    /// The lane tab that is active (`.pos-tab.active`).
    pub lane: &'a str,
    pub stored_tier: Option<&'a str>,
    pub stored_region: Option<&'a str>,
    /// `location.hash`.
    pub hash: &'a str,
}

/// The kind of a state box (`trends-state <kind>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Empty,
    Loading,
    Unavailable,
    Error,
}

impl MessageKind {
    pub fn class(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Loading => "loading",
            Self::Unavailable => "unavailable",
            Self::Error => "error",
        }
    }
}

/// The raw failure text in the diagnostics disclosure.
#[derive(Clone, Debug, PartialEq)]
pub enum Diagnostic {
    /// What the failed call said (`String(error)` of a rejection).
    Raw(String),
    /// The answer did not fit the page: `Error: <trends.invalid>`.
    Invalid,
}

/// A state box: loading, empty, unavailable or failed.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub kind: MessageKind,
    /// The key of the text.
    pub key: &'static str,
    pub retry: bool,
    pub diagnostic: Option<Diagnostic>,
}

/// A page built from an answer, with what the JS read at that moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub answer: Value,
    pub context: TrendsContext,
    /// `LolData.champIconUrl` as of the build.
    pub icon: String,
    /// The description ids of this page start after this number.
    pub first_description: u64,
}

impl Shown {
    pub fn view(&self, t: super::view::Translate<'_>) -> super::view::DataView {
        super::view::build(
            &self.answer,
            &self.context,
            &self.icon,
            self.first_description,
            t,
        )
    }
}

/// What the content host holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Content {
    #[default]
    Blank,
    Message(Message),
    Data(Box<Shown>),
}

/// The fetch a load asks for, with the identity its answer must still have.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub seq: u64,
    pub context: TrendsContext,
    pub args: FetchArgs,
}

/// What a call did besides changing the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub fetch: Option<Request>,
    /// The hash `history.replaceState` writes.
    pub route: Option<String>,
}

/// What a restored deep link hands to the rest of the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Handoff {
    /// The role the lane tabs switch to (without a reload).
    pub role: String,
    /// The champion the search box does not name yet.
    pub select: Option<(i64, String)>,
}

/// What happened to an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// An answer of an older load, or of a page that is closed: nothing changed.
    Dropped,
    /// The content host shows something new.
    Rendered,
}

#[derive(Clone, Debug, Default)]
pub struct TrendsPage {
    context: Option<TrendsContext>,
    active: bool,
    /// `requestId`.
    seq: u64,
    pub content: Content,
    /// `aria-busy` of the panel.
    pub busy: bool,
    /// Counts the rebuilds of the content host: a new DOM with fresh images.
    pub generation: u64,
    /// `descriptionId`.
    descriptions: u64,
}

impl TrendsPage {
    pub fn new() -> Self {
        Self::default()
    }

    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn context(&self) -> Option<&TrendsContext> {
        self.context.as_ref()
    }

    /// `isActive()`: the trends panel is the one shown.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The load that asks next (`requestId`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn seq(&self) -> u64 {
        self.seq
    }

    fn message(
        &mut self,
        kind: MessageKind,
        key: &'static str,
        retry: bool,
        diagnostic: Option<Diagnostic>,
    ) {
        self.generation += 1;
        self.busy = kind == MessageKind::Loading;
        self.content = Content::Message(Message {
            kind,
            key,
            retry,
            diagnostic,
        });
    }

    /// `setContext`: an unusable context empties the page, an unchanged one
    /// changes nothing, a changed one reloads while the panel is open.
    pub fn set_context(&mut self, next: &TrendsNext, env: &Env<'_>) -> Step {
        let champ = next
            .champion_id
            .filter(|id| id.fract() == 0.0)
            .and_then(|id| env.champs.get(&(id as i64)));
        match normalize_context(next, champ, env.stored_tier, env.stored_region) {
            None => {
                self.context = None;
                self.seq += 1;
                if self.active {
                    self.message(MessageKind::Empty, "trends.empty", false, None);
                }
                Step::default()
            }
            Some(context) => {
                let changed = !same_context(self.context.as_ref(), Some(&context));
                self.context = Some(context);
                if self.active && changed {
                    self.open(env, true)
                } else {
                    Step::default()
                }
            }
        }
    }

    /// `openTrends`: the panel opens, the route follows and the context loads.
    pub fn open(&mut self, env: &Env<'_>, replace_route: bool) -> Step {
        if self.context.is_none() {
            self.context = default_context_at(
                env.input,
                env.champs,
                env.lane,
                env.stored_tier,
                env.stored_region,
            );
        }
        self.active = true;
        let route = match &self.context {
            Some(context) if VALID_POSITIONS.contains(&context.position.as_str()) => {
                let route = route_for(context);
                (replace_route || env.hash != route).then_some(route)
            }
            Some(_) if is_trends_route(env.hash) => Some(CHAMPIONS_ROUTE.to_owned()),
            _ => None,
        };
        Step {
            fetch: self.load(env),
            route,
        }
    }

    /// `load`: a new sequence number, then the state box or the fetch. Also
    /// what the retry button runs.
    pub fn load(&mut self, env: &Env<'_>) -> Option<Request> {
        self.seq += 1;
        let seq = self.seq;
        let next = self.context.clone().or_else(|| {
            default_context_at(
                env.input,
                env.champs,
                env.lane,
                env.stored_tier,
                env.stored_region,
            )
        });
        let Some(next) = next else {
            self.message(MessageKind::Empty, "trends.empty", false, None);
            return None;
        };
        self.context = Some(next.clone());
        if !VALID_POSITIONS.contains(&next.position.as_str()) {
            self.message(MessageKind::Empty, "trends.notRanked", false, None);
            return None;
        }
        self.message(MessageKind::Loading, "trends.loading", false, None);
        Some(Request {
            seq,
            args: fetch_args(&next),
            context: next,
        })
    }

    /// `showBuild`: the build panel is back. A load in flight is stale from
    /// now on; the route leaves the trends address.
    pub fn show_build(&mut self, hash: &str) -> Option<String> {
        self.seq += 1;
        self.active = false;
        self.busy = false;
        is_trends_route(hash).then(|| CHAMPIONS_ROUTE.to_owned())
    }

    /// The first part of `restoreRoute` after the names loaded: the link's
    /// context and what it hands to the champion page. `None` when the
    /// champion is not in the table.
    fn take_link(&mut self, link: &DeepLink, env: &Env<'_>) -> Option<Handoff> {
        let champ = env.champs.get(&link.champion_id)?;
        let next = TrendsNext {
            champion_id: Some(link.champion_id as f64),
            position: Some(link.role.clone()),
            tier: link.tier.clone(),
            region: link.region.clone(),
            ..TrendsNext::default()
        };
        self.context = normalize_context(&next, Some(champ), env.stored_tier, env.stored_region);
        Some(Handoff {
            role: link.role.clone(),
            select: (env.input != champ.name).then(|| (link.champion_id, champ.name.clone())),
        })
    }

    /// `restoreRoute` with hand-offs that leave the view alone (the recording
    /// stubs of the oracle's bare harness): the link's context opens the view.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn restore(&mut self, link: &DeepLink, env: &Env<'_>) -> Option<(Handoff, Step)> {
        let handoff = self.take_link(link, env)?;
        let step = self.open(env, false);
        Some((handoff, step))
    }

    /// `restoreRoute` inside the champion page, in its order: the link's
    /// context, then `setRecPos(role, false)` (the champion page hands the
    /// champion it shows, `shown`, over with the link's lane and the stored
    /// rank), then — when the search box names another champion —
    /// `selectChampion(id, name)` (the linked champion with that lane and the
    /// stored rank and region, then `showBuild("build")`), and only then
    /// `openTrends()`. The link's own rank and region are thereby replaced
    /// before the first load of the linked champion. Each call's step comes
    /// back in order: an open panel loads at every changed context, and the
    /// later loads make the earlier ones stale.
    pub fn restore_in_page(
        &mut self,
        link: &DeepLink,
        env: &Env<'_>,
        shown: Option<i64>,
    ) -> Option<(Handoff, Vec<Step>)> {
        let handoff = self.take_link(link, env)?;
        let stored = |value: Option<&str>, fallback: &str| {
            value
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback)
                .to_owned()
        };
        // `recTier()` and `recRegion()`.
        let tier = stored(env.stored_tier, "emerald");
        let region = stored(env.stored_region, "GLOBAL");
        let mut hash = env.hash.to_owned();
        let mut steps = Vec::new();
        let mut record = |step: Step, hash: &mut String| {
            if let Some(route) = &step.route {
                hash.clone_from(route);
            }
            steps.push(step);
        };
        if let Some(shown) = shown {
            let next = TrendsNext {
                champion_id: Some(shown as f64),
                position: Some(handoff.role.clone()),
                tier: Some(tier.clone()),
                ..TrendsNext::default()
            };
            let step = self.set_context(
                &next,
                &Env {
                    hash: &hash,
                    ..*env
                },
            );
            record(step, &mut hash);
        }
        if let Some((id, name)) = &handoff.select {
            // `trendsPositionFor` is the lane `setRecPos` just set: a link
            // never names AUTO.
            let next = TrendsNext {
                champion_id: Some(*id as f64),
                name: Some(name.clone()),
                position: Some(handoff.role.clone()),
                tier: Some(tier.clone()),
                region: Some(region.clone()),
                ..TrendsNext::default()
            };
            let step = self.set_context(
                &next,
                &Env {
                    hash: &hash,
                    ..*env
                },
            );
            record(step, &mut hash);
            let route = self.show_build(&hash);
            record(Step { fetch: None, route }, &mut hash);
        }
        let step = self.open(
            &Env {
                hash: &hash,
                ..*env
            },
            false,
        );
        record(step, &mut hash);
        Some((handoff, steps))
    }

    /// The answer of `request`: renders it, or drops it when it is not the
    /// answer of the newest load of an open page.
    pub fn settled(
        &mut self,
        request: &Request,
        answer: Result<Value, String>,
        icon: impl FnOnce(i64) -> String,
    ) -> Settled {
        if request.seq != self.seq || !self.active {
            return Settled::Dropped;
        }
        let data = match answer {
            Err(error) => {
                self.message(
                    MessageKind::Error,
                    "trends.failed",
                    true,
                    Some(Diagnostic::Raw(error)),
                );
                return Settled::Rendered;
            }
            Ok(data) => data,
        };
        if !same_context(Some(&request.context), self.context.as_ref()) {
            return Settled::Dropped;
        }
        if !answers_the_request(&data, &request.context) {
            self.message(
                MessageKind::Error,
                "trends.failed",
                true,
                Some(Diagnostic::Invalid),
            );
            return Settled::Rendered;
        }
        let status = match truthy_str(&data, "status") {
            Some(status) => Some(status),
            None => data
                .get("sections")
                .and_then(|sections| sections.get("trends"))
                .and_then(|trends| trends.get("status"))
                .and_then(Value::as_str),
        };
        if matches!(status, Some("unavailable" | "not-applicable")) {
            self.message(MessageKind::Unavailable, "trends.unavailable", false, None);
            return Settled::Rendered;
        }
        if status == Some("error") {
            self.message(MessageKind::Error, "trends.failed", true, None);
            return Settled::Rendered;
        }
        if !has_page_shape(&data) {
            self.message(
                MessageKind::Error,
                "trends.failed",
                true,
                Some(Diagnostic::Invalid),
            );
            return Settled::Rendered;
        }
        if has_no_series(&data) {
            self.message(MessageKind::Unavailable, "trends.unavailable", false, None);
            return Settled::Rendered;
        }
        let Some(context) = self.context.clone() else {
            return Settled::Dropped;
        };
        let shown = Shown {
            icon: icon(context.champion_id),
            first_description: self.descriptions,
            answer: data,
            context,
        };
        self.descriptions += description_count(&shown.answer);
        self.generation += 1;
        self.busy = false;
        self.content = Content::Data(Box::new(shown));
        Settled::Rendered
    }
}

/// A string member that is set (JS truthiness of a string).
fn truthy_str<'a>(data: &'a Value, name: &str) -> Option<&'a str> {
    data.get(name)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// The identity checks of `load`: the answer is for this champion, this mode
/// and, in Rift, this lane.
fn answers_the_request(data: &Value, next: &TrendsContext) -> bool {
    let set = |name: &str| data.get(name).is_some_and(crate::js_value::truthy);
    let same =
        |name: &str, expected: &str| data.get(name).and_then(Value::as_str) == Some(expected);
    let wrong_champion = match data.get("championId") {
        None | Some(Value::Null) => false,
        Some(id) => id.as_f64() != Some(next.champion_id as f64) || !id.is_number(),
    };
    let wrong_mode = set("mode") && !same("mode", &next.mode);
    let missing_mode = next.mode != "RIFT" && !set("mode");
    let wrong_position =
        next.mode == "RIFT" && set("position") && !same("position", &next.position);
    !(wrong_champion || wrong_mode || missing_mode || wrong_position)
}
