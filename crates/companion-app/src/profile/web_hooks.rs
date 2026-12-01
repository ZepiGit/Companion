//! Test hooks of the web build. The Live Suite specs of the profile tab read
//! and drive JS globals of the old UI: `displayedProfileData`,
//! `displayedProfileCached`, `profileView`, `renderProfile(data, foreign,
//! cached)`, `LolData.champs` and `profileBackgroundUrl(profile)`. The Dioxus
//! build publishes the same names — the data as the backend payload the old UI
//! would hold, `renderProfile` as a message into the tab, the background URL
//! as a question to the Rust function that builds it — so the specs run
//! unchanged against it. The web build is only
//! ever served to the preview; the desktop shell has no such globals.

use std::collections::BTreeMap;

use companion_core::assets_url::{Assets, ChampionAsset};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::host_of;
use super::state::{ProfileHost, ProfileView};
use crate::state::AppState;
use companion_ipc::ProfilePayload;

/// Installs the globals once and keeps `window.__companionProfile` (the
/// backing store of the getters) in step with the tab state.
pub fn use_web_hooks(state: &AppState) {
    use_hook({
        let state = state.clone();
        move || {
            spawn(async move {
                let mut channel = dioxus::document::eval(
                    r#"window.renderProfile = (data, foreign, cached) =>
    dioxus.send({ data, foreign: !!foreign, cached: !!cached });
if (!Object.getOwnPropertyDescriptor(window, "displayedProfileData")) {
    Object.defineProperty(window, "displayedProfileData", {
        configurable: true,
        get: () => window.__companionProfile?.data ?? null,
    });
    Object.defineProperty(window, "displayedProfileCached", {
        configurable: true,
        get: () => !!window.__companionProfile?.cached,
    });
}
window.profileView = "none";
// `LolData.champs` and `profileBackgroundUrl` of the old UI: a spec fills the
// champion table and asks for the URL of a skin background. The table is
// handed to Rust with the question, and the answer comes back through
// `__companionBackgroundAnswer` — the function returns a promise, which a
// spec's `page.evaluate` awaits.
// Another hook (the overlay cards) may have created `LolData` with its own
// fields first, so the champion table is added to whatever object is there.
window.LolData = window.LolData || {};
window.LolData.champs = window.LolData.champs || {};
const backgroundWaiters = new Map();
let backgroundRequests = 0;
window.__companionBackgroundAnswer = (id, url) => {
    backgroundWaiters.get(id)?.(url);
    backgroundWaiters.delete(id);
};
window.profileBackgroundUrl = (data) => new Promise((resolve) => {
    backgroundRequests += 1;
    backgroundWaiters.set(backgroundRequests, resolve);
    dioxus.send({
        kind: "background",
        id: backgroundRequests,
        backgroundSkinId: data?.backgroundSkinId ?? null,
        champs: window.LolData.champs,
    });
});
return "installed";"#,
                );
                // The early return keeps the eval channel alive: the hook
                // keeps sending after the script ended.
                while let Ok(message) = channel.recv::<Value>().await {
                    render_from_hook(&state, message);
                }
            });
        }
    });

    use_effect({
        let state = state.clone();
        move || {
            let tab = state.profile.state.read();
            let view = match tab.view {
                ProfileView::None => "none",
                ProfileView::Own => "own",
                ProfileView::Foreign => "foreign",
            };
            let published = match &tab.displayed {
                Some(displayed) => json!({
                    "data": displayed.data,
                    "foreign": displayed.foreign,
                    "cached": displayed.cached,
                }),
                None => json!({ "data": null, "foreign": false, "cached": false }),
            };
            drop(tab);
            let script = format!(
                "window.__companionProfile = {published}; window.profileView = {};",
                serde_json::to_string(view).expect("a view name serializes")
            );
            spawn(async move {
                let _ = dioxus::document::eval(&script).await;
            });
        }
    });
}

/// `profileBackgroundUrl(profile)`: the splash URL of the skin background over
/// the champion table the question brought along, by the very function the hero
/// uses. The answer goes back to the waiting promise.
fn answer_background(message: &Value) {
    let champs: BTreeMap<i64, ChampionAsset> = message
        .get("champs")
        .and_then(Value::as_object)
        .map(|table| {
            table
                .iter()
                .filter_map(|(id, row)| {
                    Some((id.parse().ok()?, serde_json::from_value(row.clone()).ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    let assets = Assets {
        champs: Some(champs),
        ..Assets::default()
    };
    let url = message
        .get("backgroundSkinId")
        .and_then(Value::as_i64)
        .and_then(|skin| assets.profile_background_url(skin));
    let script = format!(
        "window.__companionBackgroundAnswer({}, {});",
        message["id"],
        serde_json::to_string(&url).expect("a URL serializes")
    );
    spawn(async move {
        let _ = dioxus::document::eval(&script).await;
    });
}

/// `renderProfile(data, isForeign, isCached)`: shows the given profile and
/// starts its detail chains, exactly like a load that just finished.
fn render_from_hook(state: &AppState, message: Value) {
    if message.get("kind").and_then(Value::as_str) == Some("background") {
        answer_background(&message);
        return;
    }
    let Some(data) = message.get("data").cloned() else {
        return;
    };
    let Ok(payload) = serde_json::from_value::<ProfilePayload>(data) else {
        return;
    };
    let foreign = message["foreign"].as_bool().unwrap_or(false);
    let cached = message["cached"].as_bool().unwrap_or(false);
    let host = host_of(state);
    let shown = host.with_state(|tab| {
        tab.view = if foreign {
            ProfileView::Foreign
        } else {
            ProfileView::Own
        };
        tab.show_profile(payload, foreign, cached)
    });
    host.start_details(shown);
}
