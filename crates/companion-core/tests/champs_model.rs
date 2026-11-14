//! Golden test for the `champs_model` module: every case of
//! `tests/golden/champs_model.json` (recorded from the running JS by
//! `tools/oracle/cases/champs_model.mjs`) must be reproduced by the Rust
//! model. The ops mirror the oracle: autocomplete, quick pick (also under the
//! default locales a WebView can have, with the WebView's own name order as a
//! rank table), the rendered
//! tier list and Mayhem hub, the deep dive content, scripted load chains and
//! the augment source binding.

mod common;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::champs_model::{
    augment_source, champ_by_name, deep_dive_content, filter_champs, quick_pick_all_ids,
    quick_pick_ids, replace_tokens, tier_meta_keys, tier_source_note, tier_table, AugmentCard,
    AugmentEntry, ChampRef, ChampSel, HubView, MayhemHub, MayhemPools, MetaStart, NameRanks,
    ProfileUsage, ScopeNote, TierListState, TierQueue, TierRequest, TierRole, TierRow,
    TierSelection, TierShown, TIER_COLLAPSED_ROWS,
};
use companion_core::i18n::{t, Lang};
use companion_core::item_status::{Manifest, ManifestNews, VERSION_TTL_MS};
use companion_core::meta_chain::{MetaChain, MetaKey};
use companion_core::shell::normalize_mode;
use serde_json::{json, Value};

/// The full champion names of every meta locale, the file the oracle reads.
const REAL_ROSTERS: &str = include_str!("../../../tools/oracle/data/champion_names.json");

fn pairs(rows: &[Value]) -> Vec<ChampRef> {
    rows.iter()
        .map(|row| ChampRef {
            id: row[0].as_i64().expect("champion id"),
            name: row[1].as_str().expect("champion name").to_owned(),
        })
        .collect()
}

/// The oracle serializes the champion table as `[id, name]` pairs, or names a
/// real roster by locale.
fn roster(spec: &Value) -> Vec<ChampRef> {
    if let Some(locale) = spec["champs"].as_str() {
        let rosters: Value = serde_json::from_str(REAL_ROSTERS).expect("the roster file is JSON");
        return pairs(
            rosters["locales"][locale]
                .as_array()
                .unwrap_or_else(|| panic!("no roster for {locale}")),
        );
    }
    spec["champs"]
        .as_array()
        .map(|rows| pairs(rows))
        .unwrap_or_default()
}

fn op_of(case: &GoldenCase) -> &str {
    case.args[0].as_str().expect("the first argument is the op")
}

fn ref_json(champ: &ChampRef) -> Value {
    json!({ "id": champ.id, "name": champ.name })
}

fn lang_of(spec: &Value) -> Lang {
    spec["lang"]
        .as_str()
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En)
}

/// The favorites the oracle seeds through `favChamps_v1`: the stored JSON text
/// goes through `a.map(Number).filter(Boolean)` like `getFavChamps`.
fn favorites_of(spec: &Value) -> Vec<i64> {
    let Some(raw) = spec["storage"]["favChamps_v1"].as_str() else {
        return Vec::new();
    };
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items.iter().filter_map(js_id).collect(),
        _ => Vec::new(),
    }
}

/// JS `Number(value)` for the stored id forms, with the falsy values dropped.
fn js_id(value: &Value) -> Option<i64> {
    let number = match value {
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => text.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    (number.is_finite() && number != 0.0).then_some(number as i64)
}

fn last_pick_of(spec: &Value) -> Option<i64> {
    let raw = spec["storage"]["lastChamp_v1"].as_str()?;
    let value: Value = serde_json::from_str(raw).ok()?;
    js_id(&value["id"])
}

fn profile_of(spec: &Value) -> Option<ProfileUsage> {
    let profile = spec.get("profile").filter(|value| !value.is_null())?;
    Some(ProfileUsage {
        match_champions: profile["matches"]
            .as_array()
            .map(|matches| {
                matches
                    .iter()
                    .map(|entry| entry["championId"].as_i64().unwrap_or(0))
                    .collect()
            })
            .unwrap_or_default(),
        mastery: profile["mastery"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        (
                            row["championId"].as_i64().unwrap_or(0),
                            row["points"].as_f64().unwrap_or(0.0),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// A finite JSON number, like `typeof x === "number"` with the NaN guard.
fn number_of(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

fn tier_rows_of(data: &Value) -> Vec<TierRow> {
    data["champions"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| TierRow {
                    champion_id: row["championId"].as_i64().unwrap_or(0),
                    tier: row["tier"].as_str().map(str::to_owned),
                    win_rate: number_of(&row["winRate"]),
                    pick_rate: number_of(&row["pickRate"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn names_of(champs: &[ChampRef]) -> BTreeMap<i64, String> {
    champs
        .iter()
        .map(|champ| (champ.id, champ.name.clone()))
        .collect()
}

/// A state card as `projectCard` records it.
fn card_json(
    kind: &str,
    body_key: Option<&str>,
    body_text: Option<String>,
    action: Option<&str>,
    lang: Lang,
) -> Value {
    let body = match (body_key, body_text) {
        (_, Some(text)) => json!({ "key": body_key, "text": text }),
        (Some(key), None) => json!({ "key": key, "text": t(key, lang) }),
        (None, None) => Value::Null,
    };
    json!({
        "kind": kind,
        "role": if kind == "error" { "alert" } else { "status" },
        "title": format!("state.{kind}"),
        "body": body,
        "action": action,
    })
}

fn tier_card(kind: &str, body_key: &str, action: Option<&str>, lang: Lang) -> Value {
    card_json(kind, Some(body_key), None, action, lang)
}

struct TierScreen {
    /// A state card, or the rows of the rendered table.
    card: Option<Value>,
    meta: String,
    note: Option<String>,
    rows: Vec<Value>,
    names: Vec<String>,
    toggle: Option<Value>,
}

/// The tier list the way `renderTierList` draws it from a state.
fn tier_screen(
    state: &TierListState<Value>,
    champs: &[ChampRef],
    query: &str,
    lang: Lang,
) -> TierScreen {
    let blank = |card: Option<Value>| TierScreen {
        card,
        meta: String::new(),
        note: None,
        rows: Vec::new(),
        names: Vec::new(),
        toggle: None,
    };
    match state.shown() {
        TierShown::Idle => blank(None),
        TierShown::Loading => blank(Some(tier_card("loading", "tiers.loading", None, lang))),
        TierShown::Failed(_) => blank(Some(tier_card(
            "error",
            "tiers.failed",
            Some("state.retry"),
            lang,
        ))),
        TierShown::Ready(data) => {
            let names = names_of(champs);
            let name_of = |id: i64| names.get(&id).cloned();
            let table = tier_table(&tier_rows_of(data), query, &name_of, state.expanded());
            if table.total == 0 {
                return blank(Some(tier_card("nodata", "tiers.empty", None, lang)));
            }
            let queue = data["queue"].as_str();
            let keys = tier_meta_keys(queue, data["position"].as_str());
            let mode = t(&keys.mode_key, lang);
            let role = t(keys.role_key.as_deref().unwrap_or("tiers.allModes"), lang);
            let meta = replace_tokens(
                &t("tiers.source", lang),
                &[("mode", &mode), ("role", &role)],
            );
            let note = tier_source_note(
                data["patch"].as_str(),
                data["region"].as_str(),
                data["tier"].as_str(),
                data["stale"].as_bool().unwrap_or(false),
                &t("rec.metaStale", lang),
            );
            let rows: Vec<Value> = table
                .rows
                .iter()
                .map(|row| {
                    json!({
                        "tier": row.tier,
                        "tierClass": format!("tier-label tier-{}", row.tier),
                        "name": row.name,
                        "winRate": row.win_rate,
                        "pickRate": row.pick_rate,
                        "title": replace_tokens(&t("tiers.openChampion", lang), &[("champion", &row.name)]),
                    })
                })
                .collect();
            let toggle = table.collapsible().then(|| {
                let key = if state.expanded() {
                    "tiers.collapse"
                } else {
                    "tiers.expand"
                };
                json!({
                    "text": t(key, lang).replacen("{n}", &table.total.to_string(), 1),
                    "expanded": state.expanded().to_string(),
                })
            });
            TierScreen {
                card: None,
                meta,
                note,
                names: table.rows.iter().map(|row| row.name.clone()).collect(),
                rows,
                toggle,
            }
        }
    }
}

fn state_with(data: &Value, error: Option<&str>, expanded: bool) -> TierListState<Value> {
    let mut state = TierListState::new();
    let TierRequest::Fetch { seq } = state.request("k", false, MetaStart::Loaded) else {
        panic!("a fresh state fetches");
    };
    match (error, data.is_null()) {
        (Some(error), _) => {
            state.apply(seq, Err(error.to_owned()));
        }
        (None, false) => {
            state.apply(seq, Ok(data.clone()));
            if expanded {
                state.toggle_expanded();
            }
        }
        (None, true) => {}
    }
    state
}

fn run_tier_render(spec: &Value) -> Value {
    let lang = lang_of(spec);
    let champs = roster(spec);
    let error = spec["error"].as_str().filter(|text| !text.is_empty());
    let state = state_with(
        &spec["data"],
        error,
        spec["expanded"].as_bool().unwrap_or(false),
    );
    let screen = tier_screen(&state, &champs, spec["query"].as_str().unwrap_or(""), lang);
    if let Some(card) = screen.card {
        return json!({ "state": card });
    }
    json!({
        "state": null,
        "region": { "role": "region", "label": t("tiers.title", lang) },
        "meta": screen.meta,
        "note": screen.note,
        "headers": [t("tiers.col.tier", lang), t("tiers.col.champion", lang), t("tiers.col.wr", lang), t("tiers.col.pick", lang)],
        "rows": screen.rows,
        "toggle": screen.toggle,
    })
}

fn string_list(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// `Number(x)` for the pick rate: numbers and numeric strings count.
fn js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn augment_of(value: &Value) -> AugmentEntry {
    AugmentEntry {
        id: value["id"].as_i64(),
        name: value["name"].as_str().map(str::to_owned),
        tier: value["tier"].as_str().map(str::to_owned),
        icon: value["icon"].as_str().map(str::to_owned),
        description: value["description"].as_str().map(str::to_owned),
        top_champions: string_list(&value["topChampions"]),
        pick_rate: js_number(&value["pickRate"]),
    }
}

fn augments_of(value: &Value) -> Vec<AugmentEntry> {
    value
        .as_array()
        .map(|items| items.iter().map(augment_of).collect())
        .unwrap_or_default()
}

fn pools_of(value: &Value) -> MayhemPools {
    let error = |pool: &str| {
        value["status"][pool]["error"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    };
    MayhemPools {
        aram: augments_of(&value["aram"]),
        arena: augments_of(&value["arena"]),
        pool_error: error("aram") || error("arena"),
    }
}

fn champ_sel_of(value: &Value) -> ChampSel {
    ChampSel {
        id: value["id"].as_i64().unwrap_or(0),
        name: value["name"].as_str().unwrap_or("").to_owned(),
        slug: value["slug"].as_str().unwrap_or("").to_owned(),
    }
}

fn note_text(note: &ScopeNote, lang: Lang) -> String {
    match note {
        ScopeNote::Mode => t("mayhem.scope.general", lang).into_owned(),
        ScopeNote::Champion(name) => replace_tokens(
            &t("mayhem.scope.champion", lang),
            &[("champion", name.as_str())],
        ),
    }
}

fn card_projection(card: &AugmentCard, lang: Lang) -> Value {
    let kind = t("mayhem.augment", lang);
    json!({
        "key": card.key,
        "name": card.name,
        "type": kind,
        "tier": card.tier.as_deref().unwrap_or("–"),
        "tierClass": match &card.tier { Some(tier) => format!("tier-badge t-{tier}"), None => "tier-badge".to_owned() },
        "icon": card.icon,
        "symbol": if card.icon.is_none() { Some("✦") } else { None },
        "stats": card.pick_rate.as_ref().map(|rate| format!("{} {rate}", t("stat.pickrateShort", lang))),
    })
}

/// The hub the way `renderMayhemHubTab` draws it: the note, a state card or
/// the augment cards.
fn hub_projection(hub: &MayhemHub, search: &str, lang: Lang) -> Value {
    let fallback = t("mayhem.augment", lang).into_owned();
    match hub.view(search, &fallback) {
        HubView::Loading { champion } => {
            let (key, text) = match champion {
                Some(name) => (
                    None,
                    Some(replace_tokens(
                        &t("mayhem.champ.loading", lang),
                        &[("champion", name.as_str())],
                    )),
                ),
                None => (Some("mayhem.status.loading"), None),
            };
            json!({ "note": null, "state": card_json("loading", key, text, None, lang), "cards": [] })
        }
        HubView::Error { champion } => {
            let key = if champion {
                "mayhem.champ.failed"
            } else {
                "mayhem.status.error"
            };
            json!({ "note": null, "state": tier_card("error", key, Some("state.retry"), lang), "cards": [] })
        }
        HubView::Unavailable => {
            json!({ "note": null, "state": tier_card("unavailable", "mayhem.champ.unavailable", None, lang), "cards": [] })
        }
        HubView::NoData { note } => {
            json!({ "note": note_text(&note, lang), "state": tier_card("nodata", "mayhem.empty", None, lang), "cards": [] })
        }
        HubView::Cards { note, cards } => json!({
            "note": note_text(&note, lang),
            "state": null,
            "cards": cards.iter().map(|card| card_projection(card, lang)).collect::<Vec<_>>(),
        }),
    }
}

fn run_hub_render(spec: &Value) -> Value {
    let lang = lang_of(spec);
    let mut hub = MayhemHub::new();
    match spec["poolLoad"].as_str().unwrap_or("idle") {
        "idle" => {}
        "loading" => {
            hub.begin_pool();
        }
        "error" => {
            let seq = hub.begin_pool();
            hub.apply_pool(seq, Err("pools".to_owned()));
        }
        _ => {
            let seq = hub.begin_pool();
            let mut pools = spec
                .get("pools")
                .filter(|pools| !pools.is_null())
                .map_or_else(MayhemPools::default, pools_of);
            pools.pool_error = spec["poolLoad"] == "partial";
            hub.apply_pool(seq, Ok(pools));
        }
    }
    if let Some(champ) = spec.get("champ").filter(|champ| !champ.is_null()) {
        let seq = hub.select_champion(champ_sel_of(champ));
        match spec["champLoad"].as_str().unwrap_or("idle") {
            "ready" => {
                hub.apply_champion(seq, Ok(augments_of(&spec["champData"]["augments"])));
            }
            "unavailable" => {
                hub.apply_champion(seq, Ok(Vec::new()));
            }
            "error" => {
                hub.apply_champion(seq, Err("failure".to_owned()));
            }
            _ => {}
        }
    }
    hub_projection(&hub, spec["search"].as_str().unwrap_or(""), lang)
}

fn run_dive(spec: &Value) -> Value {
    let lang = lang_of(spec);
    let entry = augment_of(&spec["entry"]);
    let fallback = t("mayhem.augment", lang).into_owned();
    let content = deep_dive_content(&entry, &fallback);
    let kind = t("mayhem.augment", lang);
    let tier_line = format!(
        "{kind} · {}",
        replace_tokens(&t("mayhem.tier", lang), &[("tier", content.tier.as_str())])
    );
    let leaf = |class: &str, text: &str| json!({ "class": class, "text": text });
    let mut sections = vec![json!({
        "class": "deep-dive-hero",
        "text": null,
        "texts": [
            match &content.icon {
                Some(_) => leaf("deep-dive-icon", ""),
                None => leaf("deep-dive-symbol", "✦"),
            },
            leaf("deep-dive-name", &content.name),
            leaf("deep-dive-type", &tier_line),
        ],
    })];
    if let Some(description) = &content.description {
        sections.push(json!({
            "class": "deep-dive-section",
            "text": null,
            "texts": [leaf("deep-dive-stat-label", &t("mayhem.description", lang)), leaf("deep-dive-description", description)],
        }));
    }
    if !content.top_champions.is_empty() {
        let mut texts = vec![leaf(
            "deep-dive-stat-label",
            &t("mayhem.topChampions", lang),
        )];
        texts.extend(
            content
                .top_champions
                .iter()
                .map(|name| leaf("deep-dive-chip", name)),
        );
        sections.push(json!({ "class": "deep-dive-section", "text": null, "texts": texts }));
    }
    match &content.pick_rate {
        Some(rate) => sections.push(json!({
            "class": "deep-dive-stats",
            "text": null,
            "texts": [leaf("deep-dive-stat-label", &t("stat.pickrate", lang)), leaf("deep-dive-stat-value", rate)],
        })),
        None => sections.push(json!({
            "class": "deep-dive-note",
            "text": t("mayhem.detailsNoStats", lang),
            "texts": [],
        })),
    }
    Value::Array(sections)
}

enum Pending {
    Tier { seq: u64 },
    Pool { seq: u64 },
    Champ { seq: u64 },
}

/// The meta chain the oracle's window runs (`LolData.loadMeta`): the catalog
/// is loaded for `en_US` when a case begins, `meta.locale` requests a language
/// (and starts a load unless that language is loaded, running or locked),
/// `meta.respond` completes the nth load, `clock.advance` moves the clock the
/// lock reads, `version.set` moves the manifest to another patch, and
/// `version.hold`/`version.release` hold the window's `loadVersion` back.
///
/// The host plays the oracle's `loadVersion`: a load is of the patch the
/// manifest named when it began, and its answer says so. The model learns a
/// patch only from answers, so a `version.set` is the end of the host's
/// manifest window: what the model knows is due from then on, until an answer
/// of a load begun after it names the new patch.
struct Chain {
    meta: MetaChain,
    /// What the answers told about the manifest, as the app keeps it.
    manifest: Manifest,
    /// The order of the call heard last, to end its window at a `version.set`.
    heard_order: u64,
    /// The patch the manifest names now.
    patch: String,
    /// Per load number: the patch the manifest named when it began, its call
    /// order, and whether a `version.set` came after it began.
    load_patches: BTreeMap<u64, (String, u64, bool)>,
    /// The requested language: what a tier attempt asks the meta for.
    locale: String,
    /// The loads started since the case began, like the fetch triples the
    /// window counts. The harness's own boot load has the number 1 in `meta`,
    /// so load `n` of the oracle is number `n + 2`.
    meta_loads: u64,
    /// `version.hold` is on: the window's `loadVersion` waits, so its fetches
    /// start at the release. The host resolves the manifest inside the call,
    /// so the model begins its loads at once and counts them at the release.
    held: bool,
    held_loads: u64,
    now: u64,
    champs: Vec<ChampRef>,
    mode: String,
    storage: BTreeMap<String, String>,
    queue: TierQueue,
    role: TierRole,
    tier: TierListState<Value>,
    tier_search: String,
    hub: MayhemHub,
    hub_search: String,
    hub_rendered: bool,
    invokes: Vec<Value>,
    pending: Vec<Pending>,
}

impl Chain {
    fn new(spec: &Value) -> Self {
        let storage = spec["storage"]
            .as_object()
            .map(|map| {
                map.iter()
                    .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let patch = "16.18.1".to_owned();
        let mut meta = MetaChain::default();
        let mut manifest = Manifest::default();
        let boot = meta
            .request(MetaKey::new(None, "en_US"), 0)
            .began
            .expect("the boot load begins");
        let order = manifest.call();
        manifest.hear(order, &news_of(&patch, false), 0);
        meta.complete_heard(boot, Ok(()), Some(&patch), manifest.version(), 0);
        Self {
            meta,
            manifest,
            heard_order: order,
            patch,
            load_patches: BTreeMap::new(),
            locale: "en_US".to_owned(),
            meta_loads: 0,
            held: false,
            held_loads: 0,
            now: 0,
            champs: roster(spec),
            mode: spec["mode"].as_str().unwrap_or("rift").to_owned(),
            storage,
            queue: TierQueue::Sr,
            role: TierRole::All,
            tier: TierListState::new(),
            tier_search: String::new(),
            hub: MayhemHub::new(),
            hub_search: String::new(),
            hub_rendered: false,
            invokes: Vec::new(),
            pending: Vec::new(),
        }
    }

    fn selection(&self) -> TierSelection {
        TierSelection::new(
            self.queue,
            self.role,
            self.storage.get("recTier_v1").map(String::as_str),
            self.storage.get("recRegion_v1").map(String::as_str),
        )
    }

    fn load_tier(&mut self, force: bool) {
        let selection = self.selection();
        let key = selection.cache_key();
        // A cached list asks for no meta; any other attempt asks, and an ask
        // after the lock starts the load itself.
        let meta = if self.tier.is_cached(&key, force) {
            MetaStart::Loaded
        } else {
            self.request_meta()
        };
        if let TierRequest::Fetch { seq } = self.tier.request(&key, force, meta) {
            self.invokes.push(json!({
                "command": "fetch_tier_list",
                "args": {
                    "queue": selection.queue.as_str(),
                    "role": selection.role,
                    "tier": selection.tier,
                    "region": selection.region,
                },
            }));
            self.pending.push(Pending::Tier { seq });
        }
    }

    fn switch_locale(&mut self, step: &Value) {
        self.locale = step["value"].as_str().unwrap().to_owned();
        self.request_meta();
    }

    /// A request for the names in the requested language, keyed with the
    /// patch the model knows, the way the app asks (`StaticData::open_meta`).
    fn request_meta(&mut self) -> MetaStart {
        let key = MetaKey::new(self.manifest.version(), &self.locale);
        let due = self.manifest.is_due(self.now);
        let open = self.meta.request_due(key, due, self.now);
        if let Some(chain) = open.began {
            if self.held {
                self.held_loads += 1;
            } else {
                self.meta_loads += 1;
            }
            let order = self.manifest.call();
            self.load_patches
                .insert(chain, (self.patch.clone(), order, false));
        }
        open.start
    }

    /// The manifest names another patch: the window of what the model heard
    /// is over, and loads begun before it keep theirs.
    fn set_patch(&mut self, step: &Value) {
        self.patch = step["value"].as_str().unwrap().to_owned();
        for (_, _, outdated) in self.load_patches.values_mut() {
            *outdated = true;
        }
        let known = ManifestNews {
            version: self.manifest.version().map(str::to_owned),
            stale: false,
            recheck_after_ms: Some(0),
        };
        self.manifest.hear(self.heard_order, &known, self.now);
    }

    fn respond_meta(&mut self, step: &Value) {
        let number = step["load"].as_u64().unwrap() + 2;
        let result = match step.get("err") {
            Some(error) => Err(error.as_str().unwrap().to_owned()),
            None => Ok(()),
        };
        assert!(
            number <= self.meta_loads + 1,
            "the oracle answers a load that started"
        );
        // The answer names the patch its load began with; a load begun before
        // a `version.set` reports a window that is over.
        let (patch, order, outdated) = self.load_patches[&number].clone();
        self.manifest
            .hear(order, &news_of(&patch, outdated), self.now);
        self.heard_order = self.heard_order.max(order);
        self.meta.complete_heard(
            number,
            result,
            Some(&patch),
            self.manifest.version(),
            self.now,
        );
        // What the app's effect does after every change of the meta state.
        if let Some(waiting) = self.tier.waiting_on_meta() {
            if let Some(outcome) = self.meta.outcome(waiting) {
                self.tier.meta_settled(waiting, outcome);
            }
        }
    }

    fn step(&mut self, step: &Value) {
        match step["op"].as_str().expect("chain op") {
            "tier.load" => self.load_tier(step["force"].as_bool().unwrap_or(false)),
            "tier.queue" => {
                self.queue = TierQueue::from_wire(step["value"].as_str().unwrap()).unwrap()
            }
            "tier.role" => {
                self.role = TierRole::from_wire(step["value"].as_str().unwrap()).unwrap()
            }
            "tier.store" => {
                self.storage.insert(
                    step["key"].as_str().unwrap().to_owned(),
                    step["value"].as_str().unwrap().to_owned(),
                );
            }
            "tier.search" => {
                self.tier_search = step["value"].as_str().unwrap().to_owned();
                self.tier.search_edited();
            }
            "tier.lang" => self.tier.redraw_after_language_switch(),
            "tier.toggle" => self.tier.toggle_expanded(),
            "tier.overview" => match TierQueue::for_mode(normalize_mode(Some(&self.mode))) {
                Some(queue) => {
                    self.queue = queue;
                    self.load_tier(false);
                }
                None => self.hub_rendered = true,
            },
            "meta.locale" => self.switch_locale(step),
            "meta.respond" => self.respond_meta(step),
            "clock.advance" => self.now += step["ms"].as_u64().unwrap(),
            "version.set" => self.set_patch(step),
            "version.hold" => self.held = true,
            "version.release" => {
                self.held = false;
                self.meta_loads += std::mem::take(&mut self.held_loads);
            }
            "hub.refresh" => {
                let seq = self.hub.begin_pool();
                self.invokes
                    .push(json!({ "command": "get_mayhem_tiers", "args": null }));
                self.pending.push(Pending::Pool { seq });
                self.hub_rendered = true;
            }
            "hub.pick" => {
                let champ = champ_sel_of(&step["champ"]);
                let (slug, id) = (champ.slug.clone(), champ.id);
                let seq = self.hub.select_champion(champ);
                self.invokes.push(json!({
                    "command": "fetch_mayhem_augments",
                    "args": { "slug": slug, "championId": id },
                }));
                self.pending.push(Pending::Champ { seq });
                self.hub_rendered = true;
            }
            "hub.clear" => {
                self.hub.clear_champion();
                self.hub_rendered = true;
            }
            "hub.search" => {
                self.hub_search = step["value"].as_str().unwrap().to_owned();
                self.hub_rendered = true;
            }
            "settle" => self.settle(step),
            other => panic!("unknown chain op {other}"),
        }
    }

    fn settle(&mut self, step: &Value) {
        let index = step["call"].as_u64().unwrap() as usize;
        let result: Result<Value, String> = match step.get("err") {
            Some(error) => Err(error.as_str().unwrap().to_owned()),
            None => Ok(step["ok"].clone()),
        };
        match &self.pending[index] {
            Pending::Tier { seq } => {
                self.tier.apply(*seq, result);
            }
            Pending::Pool { seq } => {
                self.hub
                    .apply_pool(*seq, result.map(|value| pools_of(&value)));
            }
            Pending::Champ { seq } => {
                self.hub
                    .apply_champion(*seq, result.map(|value| augments_of(&value["augments"])));
            }
        }
    }

    fn tier_summary(&self) -> Value {
        let screen = tier_screen(&self.tier, &self.champs, &self.tier_search, Lang::En);
        if let Some(card) = screen.card {
            return json!({ "state": card["kind"], "body": card["body"]["key"] });
        }
        if matches!(self.tier.shown(), TierShown::Idle) {
            return json!({ "state": "empty" });
        }
        json!({
            "state": if screen.rows.is_empty() { "none" } else { "table" },
            "names": screen.names,
            "toggle": screen.toggle.as_ref().map(|toggle| toggle["text"].clone()),
            "note": screen.note,
        })
    }

    fn hub_summary(&self) -> Value {
        if !self.hub_rendered {
            return json!({ "state": "empty", "names": [], "note": null });
        }
        let projection = hub_projection(&self.hub, &self.hub_search, Lang::En);
        if !projection["state"].is_null() {
            return json!({
                "state": projection["state"]["kind"],
                "body": projection["state"]["body"]["text"],
                "note": projection["note"],
            });
        }
        let names: Vec<Value> = projection["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| card["name"].clone())
            .collect();
        json!({
            "state": if names.is_empty() { "empty" } else { "cards" },
            "names": names,
            "note": projection["note"],
        })
    }
}

/// What the host's answer says about the manifest of a load: its patch, and
/// a window that is over for a load begun before the manifest moved.
fn news_of(patch: &str, outdated: bool) -> ManifestNews {
    ManifestNews {
        version: Some(patch.to_owned()),
        stale: false,
        recheck_after_ms: Some(if outdated { 0 } else { VERSION_TTL_MS }),
    }
}

fn run_chain(spec: &Value) -> Value {
    let mut chain = Chain::new(spec);
    let mut out = Vec::new();
    for (index, step) in spec["steps"].as_array().unwrap().iter().enumerate() {
        chain.step(step);
        out.push(json!({
            "step": format!("{index}:{}", step["op"].as_str().unwrap()),
            "tier": chain.tier_summary(),
            "hub": chain.hub_summary(),
            "metaLoads": chain.meta_loads,
            "invokes": chain.invokes,
        }));
    }
    Value::Array(out)
}

fn run_source(spec: &Value) -> Value {
    let now = spec["now"].as_f64().unwrap_or(f64::NAN);
    let matches = augment_source::source_matches(&spec["value"], &spec["context"], now);
    let label = spec
        .get("entry")
        .map(|entry| augment_source::tier_label(entry, &spec["value"], &spec["context"], now));
    json!({ "matches": matches, "label": label })
}

fn cases() -> &'static [GoldenCase] {
    static CASES: OnceLock<Vec<GoldenCase>> = OnceLock::new();
    CASES.get_or_init(|| load_golden("champs_model"))
}

/// The rank table of a case that runs under another default locale: built the
/// way the app builds it, from the answer of the WebView — here the recorded
/// `name-order` case of the same roster and collation. Cases without a
/// `collation` run without a table, on the root order.
fn ranks_of(spec: &Value) -> Option<NameRanks> {
    let collation = spec["collation"].as_str()?;
    let answer = cases()
        .iter()
        .find(|case| {
            op_of(case) == "name-order"
                && case.args[1]["champs"] == spec["champs"]
                && case.args[1]["collation"] == collation
        })
        .unwrap_or_else(|| {
            panic!(
                "no name-order case for {} under {collation}",
                spec["champs"]
            )
        });
    let order: Vec<String> = answer
        .result
        .as_array()
        .expect("the WebView answers with an array")
        .iter()
        .map(|name| name.as_str().expect("a champion name").to_owned())
        .collect();
    let names: Vec<String> = roster(spec).into_iter().map(|champ| champ.name).collect();
    let mut ranks = NameRanks::default();
    let seq = ranks.request(&names);
    assert!(ranks.apply(seq, order), "the answer is the asked names");
    Some(ranks)
}

fn run(case: &GoldenCase) -> Value {
    let spec = &case.args[1];
    match op_of(case) {
        "filter" => {
            let champs = roster(spec);
            let limit = spec["limit"].as_u64().map_or(8, |limit| limit as usize);
            let ranks = ranks_of(spec);
            let hits = filter_champs(
                &champs,
                spec["query"].as_str().unwrap(),
                limit,
                ranks.as_ref(),
            );
            Value::Array(hits.iter().map(ref_json).collect())
        }
        "name-order" => {
            // What the model holds after the WebView's answer: the roster's
            // names in that order.
            let ranks = ranks_of(spec).expect("a name-order case names its collation");
            let mut names: Vec<String> = roster(spec).into_iter().map(|champ| champ.name).collect();
            names.sort_by_key(|name| ranks.rank(name));
            json!(names)
        }
        "by-name" => {
            let champs = roster(spec);
            match champ_by_name(&champs, spec["input"].as_str().unwrap()) {
                Some(hit) => ref_json(&hit),
                None => Value::Null,
            }
        }
        "quick-pick" => {
            let champs = roster(spec);
            let known = |id: i64| champs.iter().any(|champ| champ.id == id);
            let profile = profile_of(spec);
            json!(quick_pick_ids(
                &known,
                &favorites_of(spec),
                last_pick_of(spec),
                profile.as_ref(),
            ))
        }
        "qp-all" => {
            let champs = roster(spec);
            let favorites = favorites_of(spec);
            let ids = quick_pick_all_ids(&champs, &favorites, ranks_of(spec).as_ref());
            Value::Array(
                ids.iter()
                    .map(|id| json!({ "id": id, "fav": favorites.contains(id) }))
                    .collect(),
            )
        }
        "tier-render" => run_tier_render(spec),
        "hub-render" => run_hub_render(spec),
        "dive" => run_dive(spec),
        "chain" => run_chain(spec),
        "source" => run_source(spec),
        other => panic!("golden case {}: unhandled op {other}", case.id),
    }
}

#[test]
fn every_golden_case_is_reproduced() {
    let mut count = 0;
    let mut diverging = Vec::new();
    for case in cases() {
        // A script the model cannot even follow (it answers a load the model
        // never started) diverges like a wrong result.
        let actual = std::panic::catch_unwind(|| run(case));
        let outcome = match &actual {
            Ok(actual) => std::panic::catch_unwind(|| assert_json_close(actual, &case.result)),
            Err(_) => Err(Box::new("the model could not follow the script") as _),
        };
        if outcome.is_err() {
            let actual =
                actual.map_or_else(|_| "(no result)".to_owned(), |value| value.to_string());
            diverging.push(format!(
                "golden case {} ({}) diverges:\nactual   {actual}\nexpected {}",
                case.id, case.function, case.result
            ));
        }
        count += 1;
    }
    assert!(
        diverging.is_empty(),
        "{} of {count} golden cases diverge: {}\n{}",
        diverging.len(),
        diverging
            .iter()
            .map(|text| text.lines().next().unwrap_or_default().to_owned())
            .collect::<Vec<_>>()
            .join("\n"),
        diverging[0]
    );
    assert!(count >= 200, "the whole golden file ran ({count} cases)");
}

#[test]
fn the_golden_file_covers_every_op() {
    let cases = cases();
    for op in [
        "filter",
        "name-order",
        "by-name",
        "quick-pick",
        "qp-all",
        "tier-render",
        "hub-render",
        "dive",
        "chain",
        "source",
    ] {
        assert!(
            cases.iter().any(|case| op_of(case) == op),
            "the golden file has no {op} case"
        );
    }
}

#[test]
fn the_oracle_window_and_the_model_agree_on_the_collapsed_row_count() {
    // The oracle cases "window-20-of-*" pin the cut at 20 rows.
    assert_eq!(TIER_COLLAPSED_ROWS, 20);
}
