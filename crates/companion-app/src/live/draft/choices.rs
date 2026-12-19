//! The LCU decides which champions are selectable. A tier list only annotates
//! those IDs; it never contributes champions to either list.

use std::collections::{BTreeMap, HashSet};

use companion_core::assets_url::Assets;
use companion_core::context::mode_with_map;
use companion_core::i18n::Lang;
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, DraftIntelPayload, TierListPayload};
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
    session_key: Option<String>,
}

#[derive(Default)]
struct BenchIntel {
    request: u64,
    started: bool,
    warnings: Vec<&'static str>,
    improvements: BTreeMap<i64, Vec<&'static str>>,
}

const GAPS: [(&str, &str); 3] = [
    ("comp.noAd", "live.aram.addPhysical"),
    ("comp.noAp", "live.aram.addMagic"),
    ("comp.noFrontline", "live.aram.addFrontline"),
];

#[derive(Default)]
pub(crate) struct ChoicesState {
    seq: Option<i64>,
    context: Option<Context>,
    selected: Vec<i64>,
    available: Vec<i64>,
    own: Vec<i64>,
    local: Option<i64>,
    intel: BenchIntel,
    request: u64,
    started: bool,
    tiers: Option<BTreeMap<i64, String>>,
    stale: bool,
    patch_stale: bool,
}

impl ChoicesState {
    pub(crate) fn clear(&mut self) {
        *self = Self {
            seq: self.seq,
            intel: BenchIntel {
                request: self.intel.request.wrapping_add(1),
                ..Default::default()
            },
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
            session_key: snapshot["sessionKey"].as_str().map(str::to_owned),
        };
        if self.context.as_ref() != Some(&context) {
            self.clear();
            self.context = Some(context);
        }
        self.selected.clear();
        let mut own = Vec::new();
        let mut local = None;
        let mut local_count = 0;
        let mut seen = HashSet::new();
        // The shorthand allies/enemies arrays also carry hover intents.
        for team in ["myTeam", "theirTeam"] {
            for cell in snapshot[team].as_array().into_iter().flatten() {
                if let Some(id) = cell["championId"]
                    .as_i64()
                    .filter(|id| *id > 0 && seen.insert(*id))
                {
                    self.selected.push(id);
                    if team == "myTeam" && mode == "ARAM" {
                        own.push(id);
                        if cell["isLocal"] == true {
                            local_count += 1;
                            local = Some(id);
                        }
                    }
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
        } else if snapshot["benchEnabled"] == true {
            &snapshot["benchChampions"]
        } else {
            &Value::Null
        };
        let mut available = Vec::new();
        for entry in pool.as_array().into_iter().flatten() {
            let id = entry.as_i64().or_else(|| entry["championId"].as_i64());
            if let Some(id) = id.filter(|id| *id > 0 && seen.insert(*id)) {
                available.push(id);
            }
        }
        if local_count != 1
            || !snapshot["myTeam"]
                .as_array()
                .is_some_and(|team| team.len() == 5)
        {
            local = None;
        }
        if self.own != own || self.local != local || self.available != available {
            self.own = own;
            self.local = local;
            self.available = available;
            // Tier data is global to the mode. Intel belongs to these exact picks and bench.
            self.intel = BenchIntel {
                request: self.intel.request.wrapping_add(1),
                ..Default::default()
            };
        }
    }

    fn intel_pending(&self) -> bool {
        !self.intel.started
            && self.context.as_ref().is_some_and(|c| c.mode == "ARAM")
            && self.local.is_some()
            && self.own.len() == 5
            && !self.available.is_empty()
    }

    fn begin_intel(&mut self) -> Option<(u64, Value)> {
        if !self.intel_pending() {
            return None;
        }
        self.intel.started = true;
        Some((
            self.intel.request,
            json!({
                "myChampionId": self.local, "allyIds": self.own,
                "enemyIds": [], "candidateIds": self.available,
            }),
        ))
    }

    fn settle_intel(&mut self, request: u64, reply: DraftIntelPayload) {
        if self.intel.request != request
            || !self.intel.started
            || reply.heuristic.copied() != Some(true)
            || reply.ally.value().and_then(|ally| ally.known.copied()) != Some(5.0)
        {
            return;
        }
        let Some(warnings) = reply.warnings.as_deref() else {
            return;
        };
        for (key, _) in GAPS {
            if warnings.iter().any(|warning| warning == key) {
                self.intel.warnings.push(key);
            }
        }
        let Some(candidates) = reply.extra.get("candidates").and_then(Value::as_array) else {
            return;
        };
        for candidate in candidates {
            let Some(id) = candidate["championId"]
                .as_i64()
                .filter(|id| self.available.contains(id))
            else {
                continue;
            };
            let Some(after) = candidate["warnings"]
                .as_array()
                .filter(|rows| rows.iter().all(Value::is_string))
            else {
                continue;
            };
            for (key, improvement) in GAPS {
                if self.intel.warnings.contains(&key) && !after.iter().any(|warning| warning == key)
                {
                    self.intel
                        .improvements
                        .entry(id)
                        .or_default()
                        .push(improvement);
                }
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

fn selecting(state: &AppState) -> bool {
    let session = state.live.session.read();
    session.phase() == "ChampSelect" && !session.in_game()
}

#[component]
pub(super) fn Choices(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let mut choices = state.live.choices;
    let host = state.clone();
    use_effect(move || {
        if !super::live_tab_visible(&host) || !selecting(&host) {
            return;
        }
        if choices.read().intel_pending() {
            let request = choices.write().begin_intel();
            if let Some((token, args)) = request {
                let backend = host.backend();
                let session = host.live.session;
                dioxus::core::spawn_forever(async move {
                    let reply = backend.invoke(CommandName::GetDraftIntel, args).await;
                    if session.peek().phase() == "ChampSelect" && !session.peek().in_game() {
                        if let Some(payload) =
                            reply.ok().and_then(|v| serde_json::from_value(v).ok())
                        {
                            choices.write().settle_intel(token, payload);
                        }
                    }
                });
            }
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
        let session = host.live.session;
        dioxus::core::spawn_forever(async move {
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
            if session.peek().phase() == "ChampSelect" && !session.peek().in_game() {
                choices.write().settle(request, reply);
            }
        });
    });
    if !selecting(&state) {
        return rsx! {};
    }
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
            if !current.intel.warnings.is_empty() {
                div { class: "draft-aram-needs",
                    strong { {tr(lang, "live.aram.needs").as_ref()} }
                    span { class: "draft-badge", {tr(lang, "draft.heuristic").as_ref()} }
                    for key in &current.intel.warnings {
                        p { {tr(lang, key).as_ref()} }
                    }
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
                                {card(&assets, *champion, &current, &tier_label, lang)}
                            }
                        }
                    }
                }
            }
        }
    }
}

fn card(assets: &Assets, id: i64, state: &ChoicesState, label: &str, lang: Lang) -> Element {
    let tier = state.tiers.as_ref().and_then(|tiers| tiers.get(&id));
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
            if let Some(gaps) = state.intel.improvements.get(&id) {
                // The needs block above carries the visible "heuristic" badge;
                // here it stays in the accessible text so each gap scans as one line.
                small { class: "draft-choice-fit",
                    span { class: "sr-only", {tr(lang, "draft.heuristic").as_ref()} ": " }
                    for key in gaps {
                        span { class: "draft-fit-gap", {tr(lang, key).as_ref()} }
                    }
                }
            }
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
            "theirTeam":[{"championId":51}],"benchEnabled":true,"benchChampions":[103,{"championId":157},103,0,-1,{"championId":222}],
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

    fn draft() -> Value {
        json!({
            "active": true, "queueId": 450, "gameMode": "ARAM", "seq": 1,
            "myTeam": [{"championId": 222, "isLocal": true}, {"championId": 51},
                {"championId": 22}, {"championId": 81}, {"championId": 202}],
            "benchEnabled": true, "benchChampions": [{"championId": 89}, 103],
            "theirTeam": [{"championId": 157}]
        })
    }

    fn intel() -> DraftIntelPayload {
        serde_json::from_value(json!({
            "heuristic": true, "ally": {"known": 5},
            "warnings": ["comp.noAp", "comp.noFrontline"],
            "candidates": [
                {"championId": 89, "warnings": ["comp.noAp"]},
                {"championId": 103, "warnings": ["comp.noFrontline"]},
                {"championId": 157, "warnings": []}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn bench_requires_explicit_enablement_and_actual_picks() {
        for (enabled, bench) in [
            (None, json!([89])),
            (Some(Value::Null), json!([89])),
            (Some(json!(false)), json!([89])),
            (Some(json!(true)), json!([])),
            (Some(json!(true)), json!({"championId": 89})),
        ] {
            let mut snapshot = draft();
            snapshot.as_object_mut().unwrap().remove("benchEnabled");
            if let Some(flag) = enabled {
                snapshot["benchEnabled"] = flag;
            }
            snapshot["benchChampions"] = bench;
            let mut state = ChoicesState::default();
            state.update(&snapshot);
            assert!(state.available.is_empty());
            assert!(state.begin_intel().is_none());
        }
        let mut state = ChoicesState::default();
        state.update(&json!({"active":true, "queueId":450, "gameMode":"ARAM",
            "allies":[{"championId":22}], "enemies":[{"championId":51}],
            "benchEnabled":true, "benchChampions":[22,51]}));
        assert!(state.selected.is_empty());
        assert_eq!(state.available, [22, 51]);
        assert!(state.begin_intel().is_none());
    }

    #[test]
    fn only_a_complete_unambiguous_aram_team_can_compare_swaps() {
        for (path, value) in [
            ("/queueId", json!(3270)),
            ("/myTeam/0/isLocal", json!(false)),
            ("/myTeam/1", json!({"championId":51,"isLocal":true})),
            ("/myTeam/1", json!({"championId":0,"championPickIntent":51})),
            ("/myTeam/1", json!({"championId":222})),
        ] {
            let mut snapshot = draft();
            *snapshot.pointer_mut(path).unwrap() = value;
            let mut state = ChoicesState::default();
            state.update(&snapshot);
            assert!(state.begin_intel().is_none(), "{path}");
        }
    }

    #[test]
    fn only_current_bench_can_resolve_a_known_warning() {
        let mut state = ChoicesState::default();
        let mut snapshot = draft();
        state.update(&snapshot);
        let (old, args) = state.begin_intel().unwrap();
        assert_eq!(args["allyIds"], json!([222, 51, 22, 81, 202]));
        assert_eq!(args["myChampionId"], 222);
        assert_eq!(args["enemyIds"], json!([]));
        assert_eq!(args["candidateIds"], json!([89, 103]));
        snapshot["seq"] = json!(2);
        state.update(&snapshot);
        assert!(state.begin_intel().is_none());
        snapshot["seq"] = json!(3);
        snapshot["benchChampions"] = json!([103]);
        state.update(&snapshot);
        let (new, _) = state.begin_intel().unwrap();
        state.settle_intel(old, intel());
        assert!(state.intel.warnings.is_empty());
        state.settle_intel(new, intel());
        assert_eq!(state.intel.improvements.len(), 1);
        assert_eq!(state.intel.improvements[&103], ["live.aram.addMagic"]);
        snapshot["seq"] = json!(4);
        snapshot["myTeam"][1]["championId"] = json!(89);
        state.update(&snapshot);
        assert!(state.intel.improvements.is_empty());
        assert!(state.begin_intel().is_some());
    }

    #[test]
    fn game_start_rejects_late_answers_and_replayed_selection() {
        let mut state = ChoicesState::default();
        state.update(&draft());
        let (tier, _) = state.begin().unwrap();
        let (analysis, _) = state.begin_intel().unwrap();
        state.clear();
        state.update(&draft());
        assert!(state.context.is_none());
        let mut next = draft();
        next["seq"] = json!(2);
        state.update(&next);
        state.begin_intel().unwrap();
        state.settle_intel(analysis, intel());
        state.settle(tier, None);
        assert!(state.tiers.is_none());
        assert!(state.intel.warnings.is_empty());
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
