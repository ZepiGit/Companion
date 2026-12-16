//! The LCU decides which champions are selectable. A tier list only annotates
//! those IDs; it never contributes champions to either list.

use std::collections::{BTreeMap, HashSet};

use companion_core::assets_url::Assets;
use companion_core::context::mode_with_map;
use companion_core::i18n::Lang;
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, TierListPayload};
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::i18n_ctx::tr;
use crate::image::FallbackImg;
use crate::state::AppState;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Context {
    mode: &'static str,
    generation: Option<u64>,
    game_id: Option<i64>,
}

#[derive(Default)]
pub(crate) struct ChoicesState {
    seq: Option<i64>,
    context: Option<Context>,
    selected: Vec<i64>,
    available: Vec<i64>,
    request: u64,
    started: bool,
    tiers: Option<BTreeMap<i64, String>>,
    stale: bool,
    patch_stale: bool,
}

impl ChoicesState {
    pub(super) fn clear(&mut self) {
        *self = Self {
            seq: self.seq,
            request: self.request.wrapping_add(1),
            ..Self::default()
        };
    }

    pub(super) fn update(&mut self, snapshot: &Value) {
        if let Some(seq) = snapshot["seq"].as_i64() {
            if seq <= self.seq.unwrap_or(-1) {
                return;
            }
            self.seq = Some(seq);
        }
        let mode = mode_with_map(
            snapshot["queueId"].as_i64(),
            snapshot["gameMode"]
                .as_str()
                .or_else(|| snapshot["mode"].as_str())
                .unwrap_or_default(),
            snapshot["mapId"].as_i64(),
        );
        if snapshot["active"] == false || !matches!(mode, "ARAM" | "MAYHEM" | "ARENA") {
            self.clear();
            return;
        }
        let context = Context {
            mode,
            generation: snapshot["contextGeneration"].as_u64(),
            game_id: snapshot["gameId"].as_i64(),
        };
        if self.context.as_ref() != Some(&context) {
            self.clear();
            self.context = Some(context);
        }
        self.selected.clear();
        self.available.clear();
        let mut seen = HashSet::new();
        for (team, fallback) in [("myTeam", "allies"), ("theirTeam", "enemies")] {
            let cells = snapshot[team]
                .as_array()
                .or_else(|| snapshot[fallback].as_array());
            for cell in cells.into_iter().flatten() {
                if let Some(id) = cell["championId"]
                    .as_i64()
                    .filter(|id| *id > 0 && seen.insert(*id))
                {
                    self.selected.push(id);
                }
            }
        }
        for side in ["myTeamBans", "theirTeamBans"] {
            seen.extend(
                snapshot["bans"][side]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_i64),
            );
        }
        // ARAM's bench is the swap pool, not the account's entire pickable roster.
        let pool = if mode == "ARENA" && snapshot["pickableChampionIds"].is_array() {
            &snapshot["pickableChampionIds"]
        } else if snapshot["benchEnabled"] != false {
            &snapshot["benchChampions"]
        } else {
            &Value::Array(Vec::new())
        };
        for entry in pool.as_array().into_iter().flatten() {
            let id = entry.as_i64().or_else(|| entry["championId"].as_i64());
            if let Some(id) = id.filter(|id| *id > 0 && seen.insert(*id)) {
                self.available.push(id);
            }
        }
    }

    pub(super) fn begin(&mut self) -> Option<(u64, &'static str)> {
        let mode = self.context.as_ref()?.mode;
        if self.started || (self.selected.is_empty() && self.available.is_empty()) {
            return None;
        }
        self.started = true;
        Some((self.request, mode))
    }

    pub(super) fn settle(&mut self, request: u64, reply: Option<TierListPayload>) {
        if self.request != request {
            return;
        }
        let mut tiers = BTreeMap::new();
        self.stale = false;
        self.patch_stale = false;
        if let Some(payload) = reply.filter(|p| {
            p.queue.as_deref().is_some_and(|queue| {
                self.context
                    .as_ref()
                    .is_some_and(|context| queue == context.mode)
            })
        }) {
            self.stale = payload.stale.copied() == Some(true);
            self.patch_stale =
                payload.extra.get("patchStatus").and_then(Value::as_str) == Some("stale");
            for row in payload.champions {
                if let Some(tier) = row
                    .tier
                    .filter(|tier| matches!(tier.as_str(), "S" | "A" | "B" | "C" | "D"))
                {
                    tiers.insert(row.champion_id, tier);
                }
            }
        }
        self.tiers = Some(tiers);
    }
}

#[component]
pub(super) fn Choices(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let mut choices = state.live.choices;
    let host = state.clone();
    use_effect(move || {
        if !super::live_tab_visible(&host) || host.live.session.read().in_game() {
            return;
        }
        let current = choices.read();
        if current.started
            || current.context.is_none()
            || (current.selected.is_empty() && current.available.is_empty())
        {
            return;
        }
        drop(current);
        let Some((request, mode)) = choices.write().begin() else {
            return;
        };
        let backend = host.backend();
        // Alternate-mode tier populations are global; a profile region must not
        // select a different source (or disable Blitz's global endpoint).
        let region = "GLOBAL";
        spawn(async move {
            let reply = backend
                .invoke(
                    CommandName::FetchTierList,
                    json!({
                        "queue": mode, "role": null, "tier": "all", "region": region
                    }),
                )
                .await
                .ok()
                .and_then(|value| serde_json::from_value(value).ok());
            choices.write().settle(request, reply);
        });
    });
    let current = choices.read();
    let Some(context) = &current.context else {
        return rsx! {};
    };
    let assets = state.data.static_data.read_assets();
    let mode_key = match context.mode {
        "MAYHEM" => "mode.mayhem",
        "ARENA" => "mode.arena",
        _ => "mode.aram",
    };
    let mode = tr(lang, mode_key);
    let tier_label = tr(lang, "tiers.col.tier");
    let status = match &current.tiers {
        None if current.started => Some("tiers.loading"),
        Some(tiers) if tiers.is_empty() => Some("tiers.failed"),
        _ if current.stale => Some("rec.metaStale"),
        _ if current.patch_stale => Some("rec.patchOutdated"),
        _ => None,
    };
    rsx! {
        section { id: "draft-choices", class: "draft-block", "data-mode": context.mode,
            header { class: "draft-choices-head",
                h3 { "{mode} · {tier_label}" }
                if let Some(key) = status {
                    span { role: "status", {tr(lang, key).as_ref()} }
                }
            }
            for (id, label, empty, ids) in [
                ("draft-choices-selected", "draft.choices.selected", "draft.choices.noPicks", &current.selected),
                ("draft-choices-available", "draft.choices.available", "draft.choices.unavailable", &current.available),
            ] {
                div { id, class: "draft-choices-group",
                    h4 { {tr(lang, label).as_ref()} }
                    if ids.is_empty() {
                        p { {tr(lang, empty).as_ref()} }
                    } else {
                        ul { class: "draft-choices-grid", aria_label: "{tr(lang, label)}",
                            for champion in ids {
                                {card(&assets, *champion, current.tiers.as_ref().and_then(|tiers| tiers.get(champion)), &tier_label)}
                            }
                        }
                    }
                }
            }
        }
    }
}

fn card(assets: &Assets, id: i64, tier: Option<&String>, label: &str) -> Element {
    let name = assets
        .champs
        .as_ref()
        .and_then(|champs| champs.get(&id))
        .map(|champ| champ.name.clone())
        .unwrap_or_else(|| format!("#{id}"));
    let tier = tier.map(String::as_str).unwrap_or("–");
    rsx! {
        li {
            class: if tier == "S" { "draft-choice-card s-tier" } else { "draft-choice-card" },
            "data-champion-id": "{id}", "data-tier": tier, title: "{name} · {label} {tier}",
            FallbackImg { class: "draft-choice-icon".to_owned(), title: String::new(), primary: assets.champ_icon_url(id) }
            span { class: "draft-choice-name", "{name}" }
            strong { class: "draft-choice-tier", "{tier}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_and_explicit_ids_override_browse_and_hover() {
        let mut state = ChoicesState::default();
        let mut snapshot = json!({"seq":1,"active":true,"queueId":3270,"gameMode":"ARAM",
            "myTeam":[{"championId":157},{"championId":0,"championPickIntent":222}],
            "theirTeam":[{"championId":51}],"benchChampions":[103,{"championId":157},103,0,-1,{"championId":222}],
            "pickableChampionIds":[40,41]});
        state.update(&snapshot);
        assert_eq!(state.selected, [157, 51]);
        assert_eq!(state.available, [103, 222]);
        let (old, mode) = state.begin().expect("tier request");
        assert_eq!(mode, "MAYHEM");
        snapshot["seq"] = json!(2);
        snapshot["queueId"] = json!(1700);
        snapshot["gameMode"] = json!("CHERRY");
        state.update(&snapshot);
        assert_eq!(state.available, [40, 41]);
        let (new, mode) = state.begin().expect("arena request");
        assert_eq!(mode, "ARENA");
        state.settle(old, None);
        assert!(state.tiers.is_none());
        state.settle(
            new,
            serde_json::from_value(
                json!({"queue":"ARENA","champions":[{"championId":40,"tier":"S"}]}),
            )
            .ok(),
        );
        assert_eq!(
            state
                .tiers
                .as_ref()
                .and_then(|tiers| tiers.get(&40))
                .map(String::as_str),
            Some("S")
        );
        state.update(&json!({"active":false,"seq":3}));
        assert!(state.context.is_none());
    }

    #[test]
    fn no_bench_or_wrong_queue_never_substitutes_a_pool_or_tiers() {
        let mut state = ChoicesState::default();
        state.update(
            &json!({"active":true,"queueId":450,"gameMode":"ARAM","myTeam":[{"championId":103}],
            "benchEnabled":false,"benchChampions":[157],"pickableChampionIds":[222]}),
        );
        assert!(state.available.is_empty());
        let (token, _) = state.begin().expect("tier request");
        state.settle(
            token,
            serde_json::from_value(
                json!({"queue":"MAYHEM","champions":[{"championId":103,"tier":"S"}]}),
            )
            .ok(),
        );
        assert!(state.tiers.as_ref().is_some_and(BTreeMap::is_empty));
    }

    #[test]
    fn patch_stale_tiers_are_marked_without_discarding_rows() {
        let mut state = ChoicesState::default();
        state.update(&json!({"active":true,"queueId":1700,"gameMode":"CHERRY",
            "contextGeneration":4,"pickableChampionIds":[222]}));
        let token = state.begin().expect("tier request").0;
        state.settle(
            token,
            serde_json::from_value(json!({"queue":"ARENA",
            "patchStatus":"stale","champions":[{"championId":222,"tier":"A"}]}))
            .ok(),
        );
        assert_eq!(
            state
                .tiers
                .as_ref()
                .and_then(|tiers| tiers.get(&222))
                .map(String::as_str),
            Some("A")
        );
        assert!(state.patch_stale);
    }
}
