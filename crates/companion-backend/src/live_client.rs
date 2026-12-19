use crate::data_dragon::ChampInfo;
use crate::host::Handle;
use crate::local_http::local_client;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::state::{
    AppState, Lcu, LoadingRequestTicket, LoadingState, OverlayControl, QueueModeState,
};
use companion_ipc::payloads::LiveValidity;
use companion_ipc::EventName;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::game_watcher::live_poll_backoff;
use std::time::Duration;

/// How long the jungle and relic trackers keep acting on one live reply. The poll
/// starts a request one `live_poll_backoff(0)` (1 s) after the start of the
/// previous one, so replies land about one period apart, give or take the
/// difference between two requests' latencies. Two periods plus margin let a
/// single slow reply (a long event list late in the game, a busy game process in a
/// teamfight) through without a tracker discarding its running countdowns, heat
/// map and icon set; a failed request still resets them at once.
pub(crate) const TRACKER_LIVE_TTL: Duration = Duration::from_millis(2500);

/// Polls the Live Client Data API, which exists only while a game is running.
/// It is independent of the LCU, so it also covers a crashed client while the game runs.
pub(crate) async fn poll_live_client(app: Handle) {
    let mut poll = LivePoll::default();

    loop {
        // The LCU search also detects games without a client. No idle live timer.
        while !poll.in_game && !live_endpoint_expected(&app) {
            app.backend().state.live_changed.notified().await;
            poll.idle_streak = 0;
        }
        // Every pause below ends a fixed time after this request started, not after
        // the work on its reply. Stale replies skip the pause and repoll at once,
        // with the HTTP request itself bounding the rate.
        // A pause after the work would stretch each gap
        // between two replies by the request, the parse and everything the reply
        // feeds, while the overlay treats live evidence as stale 1200 ms after it
        // was observed and the trackers act on it only for `TRACKER_LIVE_TTL`.
        let started = tokio::time::Instant::now();
        let request = LiveRequest::capture(&app);
        let reply = match local_client().get(LIVE_CLIENT_URL).send().await {
            Ok(resp) if resp.status().is_success() => {
                crate::http::read_bounded(resp, LIVE_CLIENT_MAX_BYTES)
                    .await
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                    .ok_or(LiveFailure::Malformed)
            }
            _ => Err(LiveFailure::Unavailable),
        };
        if let Some(delay) = poll.apply(&app, &request, reply) {
            tokio::time::sleep_until(started + delay).await;
        }
    }
}

fn live_endpoint_expected(app: &Handle) -> bool {
    let state = app.backend().state;
    let phase = matches!(
        state.gameflow_phase.lock_recover().as_str(),
        "GameStart" | "InProgress" | "Reconnect"
    );
    (phase && state.current_lcu.lock_recover().is_some()) || app.league_game_pid().is_some()
}

#[derive(Default)]
struct LivePoll {
    in_game: bool,
    idle_streak: u32,
    end_failures: GameEndFailures,
    session: LiveSession,
    damage: DamageCache,
    damage_epoch: u64,
}

/// Only public, validated champion slugs leave the process.
#[derive(Default)]
struct DamageCache {
    mode: &'static str,
    entries: HashMap<String, DamageEntry>,
}

enum DamageEntry {
    Pending {
        rx: tokio::sync::oneshot::Receiver<Option<Value>>,
        retry: bool,
    },
    RetryAt(std::time::Instant),
    Done(Option<Value>),
}

impl DamageCache {
    fn enrich(&mut self, app: &Handle, mode: &str, players: &mut [Value]) {
        let mode = match mode {
            "ARAM" => "ARAM",
            "MAYHEM" => "MAYHEM",
            _ => return,
        };
        if self.mode != mode {
            *self = Self {
                mode,
                ..Self::default()
            };
        }
        // ARAM also needs kit statistics when observed damage is complete.
        if mode == "MAYHEM" && players.iter().all(|p| p["damageToChampions"].is_object()) {
            return;
        }
        let now = std::time::Instant::now();
        for player in players {
            let Some(slug) = player["championKey"].as_str().filter(|s| {
                !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric())
            }) else {
                continue;
            };
            if let Some(damage) = self.lookup(slug, now, |tx| {
                let slug = slug.to_ascii_lowercase();
                app.runtime().spawn(async move {
                    let _ = tx.send(fetch_damage(mode, &slug).await);
                });
            }) {
                player["damageEstimate"] = damage;
            }
        }
    }

    fn lookup(
        &mut self,
        slug: &str,
        now: std::time::Instant,
        start: impl FnOnce(tokio::sync::oneshot::Sender<Option<Value>>),
    ) -> Option<Value> {
        use tokio::sync::oneshot::error::TryRecvError;

        if let Some(DamageEntry::Pending { rx, retry }) = self.entries.get_mut(slug) {
            let next = match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Some(value)) => DamageEntry::Done(Some(value)),
                _ if *retry => DamageEntry::Done(None),
                _ => DamageEntry::RetryAt(now + Duration::from_secs(30)),
            };
            self.entries.insert(slug.to_owned(), next);
        }
        let retry = match self.entries.get(slug) {
            Some(DamageEntry::Done(result)) => return result.clone(),
            Some(DamageEntry::RetryAt(at)) if now >= *at => true,
            None if self.entries.len() < 10 => false,
            _ => return None,
        };
        if self
            .entries
            .values()
            .filter(|entry| matches!(entry, DamageEntry::Pending { .. }))
            .count()
            < 3
        {
            let (tx, rx) = tokio::sync::oneshot::channel();
            self.entries
                .insert(slug.to_owned(), DamageEntry::Pending { rx, retry });
            start(tx);
        }
        None
    }
}

async fn fetch_damage(mode: &str, slug: &str) -> Option<Value> {
    let url = if mode == "MAYHEM" {
        format!("https://aramkit.com/en-US/champions/{slug}")
    } else {
        format!("https://www.murderbridge.com/champion/{slug}/stats/")
    };
    let response = crate::recommendations::http().get(&url).send().await.ok()?;
    if !response.status().is_success() || response.url().as_str() != url {
        return None;
    }
    let bytes = crate::http::read_bounded(response, 1024 * 1024)
        .await
        .ok()?;
    let mut damage = parse_damage(mode, std::str::from_utf8(&bytes).ok()?)?;
    damage["fetchedAtUnixMs"] = json!(unix_ms());
    Some(damage)
}

fn murderbridge_patch(title: &str) -> Option<&str> {
    let token = title
        .split_once("ARAM Stats ")?
        .1
        .split_whitespace()
        .next()?;
    let mut count = 0;
    for part in token.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        count += 1;
    }
    matches!(count, 2 | 3).then_some(token)
}

fn parse_damage(mode: &str, html: &str) -> Option<Value> {
    let mayhem = match mode {
        "ARAM" => false,
        "MAYHEM" => true,
        _ => return None,
    };
    let title = html.split_once("<title>")?.1.split_once("</title>")?.0;
    if !title.contains(if mayhem { "ARAM Mayhem" } else { "ARAM Stats" }) {
        return None;
    }
    let read = |label: &str| {
        let marker = if mayhem {
            format!("<dt>{label} damage</dt><dd><strong class=\"performance-value\">")
        } else {
            format!("<div class=\"stat-table-label\">{label}</div><div class=\"stat-table-data\">")
        };
        let tail = html.split_once(&marker)?.1.trim_start();
        let text = if mayhem || label == "Number of Games" {
            tail
        } else {
            tail.strip_prefix("<span")?.split_once('>')?.1
        };
        Some(text.split_once('<')?.0.trim().replace(',', ""))
    };
    let stat = |label| {
        let value = read(label)?.parse::<f64>().ok()?;
        (value.is_finite() && value >= 0.0).then_some(value)
    };
    let (physical, magic, true_damage) = if mayhem {
        (stat("Physical")?, stat("Magic")?, stat("True")?)
    } else {
        (
            stat("Physical Damage to Champions")?,
            stat("Magical Damage to Champions")?,
            stat("True Damage to Champions")?,
        )
    };
    let total = physical + magic + true_damage;
    if !total.is_finite() || total <= 0.0 {
        return None;
    }
    let mut out = json!({
        "physical": physical, "magic": magic, "true": true_damage,
        "source": if mayhem { "ARAMKit" } else { "MurderBridge" }, "mode": mode
    });
    if !mayhem {
        for (key, label) in [
            ("healed", "Damage Healed"),
            ("damageTaken", "Damage Taken"),
            ("selfMitigated", "Self Mitigated Damage"),
            ("cc", "CC"),
        ] {
            if let Some(value) = stat(label) {
                out[key] = json!(value);
            }
        }
        if let Some(games) = read("Number of Games").and_then(|n| n.parse::<u64>().ok()) {
            out["games"] = json!(games);
        }
        if let Some(patch) = murderbridge_patch(title) {
            out["sourcePatch"] = json!(patch);
        }
    }
    Some(out)
}

impl LivePoll {
    fn accept(&mut self, session: LiveSession) {
        self.session = session;
        self.idle_streak = 0;
        self.end_failures.reply();
    }

    /// None means the request was superseded, not that the game ended.
    fn apply(
        &mut self,
        app: &Handle,
        request: &LiveRequest,
        reply: Result<Value, LiveFailure>,
    ) -> Option<Duration> {
        let state = request.current_state(app)?;
        match reply {
            Ok(v) => {
                let v = Arc::new(v);
                let game_time = v["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
                // Identity and unchanged RAW events are checked even when the clock is 0.
                // The clock still controls only the existing live content.
                let active = &v["activePlayer"];
                let players = v["allPlayers"].as_array();
                let me_player = active_player(&v);
                let champion_id = {
                    let champs = app.backend().champions;
                    let map = champs.read_recover();
                    me_player.and_then(|player| champion_id(player, &map))
                };
                let queue = state.queue_mode.lock_recover().clone();
                // A reply discarded during preparation must not retire a match or reset its clock.
                let mut session = self.session;
                if game_time.is_finite() && game_time >= 0.0 {
                    session.observe(
                        game_time,
                        v["gameData"]["gameId"].as_i64().filter(|id| *id > 0),
                        request.queue_generation,
                    );
                }
                let connected = request.lcu.is_some() || {
                    let loading = state.loading.lock_recover();
                    loading.queue_generation == request.queue_generation
                        && matches!(
                            loading.lifecycle,
                            crate::state::LoadingLifecycle::AwaitTarget
                                | crate::state::LoadingLifecycle::Loading
                                | crate::state::LoadingLifecycle::Reconnecting
                                | crate::state::LoadingLifecycle::Started
                        )
                };
                let binding = session.bind_lcu(&v, &queue, champion_id, connected);
                let mut context = {
                    let loading = state.loading.lock_recover();
                    live_context_bound(&v, &queue, &loading, binding)
                };
                context["sessionKey"] = json!(session.key());
                request.current_state(app)?;
                let events = v["events"]["Events"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                crate::loadscreen_manager::observe_loading_start(
                    app,
                    crate::loadscreen_manager::LoadingStartEvidence {
                        ticket: request.loading,
                        bound_game_id: context["gameId"].as_i64(),
                        events,
                    },
                );
                request.current_state(app)?;
                if game_time <= 0.0 || !game_time.is_finite() {
                    self.accept(session);
                    return self.failure(app, request, LiveFailure::InvalidClock);
                }
                let game_mode = context["gameMode"].as_str().unwrap_or("").to_string();
                let mode = context["mode"].as_str().unwrap_or("UNKNOWN").to_string();
                let gold = v["activePlayer"]["currentGold"].as_f64().unwrap_or(0.0);
                // Champion and items are not in activePlayer. They are in allPlayers. Find the
                // active player reliably: newer clients provide riotId or riotIdGameName instead
                // of the often empty summonerName. Match the UNIQUE riotId ("Name#TAG") first,
                // because a tagless name could confuse two players with the same name.
                let champ = me_player
                    .and_then(|p| p["championName"].as_str())
                    .unwrap_or("?");
                let items: Vec<i64> = me_player
                    .and_then(|p| p["items"].as_array())
                    .map(|arr| arr.iter().filter_map(|i| i["itemID"].as_i64()).collect())
                    .unwrap_or_default();
                // Inventory with counts. This is needed to detect purchases of stackable
                // consumables such as potions. The flat items list above stays unchanged for
                // existing users.
                let inventory: Vec<Value> = me_player
                    .and_then(|p| p["items"].as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|i| {
                                Some(json!({
                                    "id": i["itemID"].as_i64()?,
                                    "count": i["count"].as_i64().unwrap_or(1),
                                }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // The active player's team (ORDER or CHAOS), taken directly from the known
                // me_player. The overlay uses it to color death timers as team or enemy, with no
                // fragile champion matching.
                let my_team = me_player.and_then(|p| p["team"].as_str()).unwrap_or("");
                // The player's own lane (TOP, JUNGLE, MIDDLE, BOTTOM, UTILITY), taken straight
                // from the Live Client API. Unlike champ select in the LCU, it also reveals the
                // ENEMY assignments (per player in `players` below) once the game is running.
                // This feeds the automatic lane-opponent detection in the compare tab. It is
                // empty in ARAM, Arena, and custom games.
                let my_position = if mode == "RIFT" {
                    me_player
                        .and_then(|p| p["position"].as_str())
                        .and_then(crate::game_context::role)
                } else {
                    None
                };
                // All players, read-only, as a scoreboard equivalent: champion, team,
                // position, level, respawn time left, and item gold (the sum of carried items,
                // taken directly from the price fields). This feeds the death timers, the item
                // value difference, and the compare-tab detection. respawn > 0 means dead.
                let mut players: Vec<Value> = players
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(index, p)| {
                        let is_me = me_player.is_some_and(|me| std::ptr::eq(me, p));
                        player_summary(p, &mode, index, is_me)
                    })
                    .collect();
                let traits_version = if mode == "RIFT" {
                    let map = app.backend().champions.read_recover();
                    for (raw, row) in v["allPlayers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .zip(&mut players)
                    {
                        row["traits"] = live_traits(raw, &map);
                    }
                    state.champion_load.version()
                } else {
                    None
                };
                // Objective and inhibitor events for the respawn timers. Only names with a fixed
                // respawn duration are passed on. The overlay computes the time left live
                // against gameTime. Herald does not respawn, so it is not passed on.
                bind_raw_map(&mut context, &v);
                let map = live_map_number(&v).filter(|map| Some(*map) == context["mapId"].as_i64());
                let game = crate::overlay_demand::Game {
                    mode: crate::game_context::mode_with_map(
                        context["queueId"].as_i64(),
                        &game_mode,
                        context["mapId"].as_i64(),
                    ),
                    role: my_position,
                    map,
                    timed: matches!(game_mode.as_str(), "CLASSIC" | "ARAM" | "KIWI"),
                    observed_map: context["gameId"].as_i64().is_some()
                        && context
                            .as_object()
                            .is_some_and(companion_core::overlay::timeline::context_allowed),
                    classic_rift: mode == "RIFT"
                        && game_mode == "CLASSIC"
                        && context["mapId"] == 11,
                    manual_camps: context["mapId"] == 11
                        && matches!(game_mode.as_str(), "CLASSIC" | "SWIFTPLAY"),
                    smite: me_player.is_some_and(|p| {
                        ["summonerSpellOne", "summonerSpellTwo"].iter().any(|slot| {
                            p["summonerSpells"][*slot]["rawDisplayName"]
                                .as_str()
                                .is_some_and(|name| name.contains("SummonerSmite"))
                        })
                    }),
                };
                let demand = app.game_demand(game);
                let foreground = demand.renderer && app.league_game_is_foreground();
                let timer_events = foreground && demand.events;
                let events = if timer_events {
                    minimap_events(&v, game_time)
                } else {
                    Vec::new()
                };
                let observed_at_unix_ms = unix_ms();
                // The player's own ability levels (Q, W, E, R) and champion level, for the
                // skill order recommendation (which ability to level next).
                let ab = &active["abilities"];
                let abilities = json!({
                    "Q": ab["Q"]["abilityLevel"].as_i64().unwrap_or(0),
                    "W": ab["W"]["abilityLevel"].as_i64().unwrap_or(0),
                    "E": ab["E"]["abilityLevel"].as_i64().unwrap_or(0),
                    "R": ab["R"]["abilityLevel"].as_i64().unwrap_or(0),
                    "level": active["level"].as_i64().unwrap_or(0),
                });
                // These are optional Live Client fields. A missing stat remains null;
                // no champion base values are substituted for an unavailable reply.
                let skin_id = me_player
                    .and_then(|player| player["skinID"].as_i64())
                    .filter(|id| *id >= 0);
                let champion_stats = champion_stats(active);
                let hud = (demand.tracker_hud || (foreground && demand.hud))
                    .then(|| app.minimap_hud())
                    .flatten();
                context["hud"] = json!(hud);
                request.current_state(app)?;
                // Callbacks can rebind the session. Commit the clock before the first one.
                self.accept(session);
                app.backend()
                    .native_windows
                    .live
                    .send_if_modified(|current| {
                        if *current == Some(game) {
                            return false;
                        }
                        *current = Some(game);
                        true
                    });
                if !self.in_game {
                    state.fullscreen_hint.reset();
                    self.in_game = true;
                    state.in_game.store(true, Ordering::Release);
                    crate::data_dragon::refresh(app);
                    state.overlay_changed.notify_waiters();
                    if foreground {
                        request.current_state(app)?;
                        app.show_overlay();
                    }
                    request.current_state(app)?;
                }
                if !demand.renderer
                    && app.backend().native_windows.overlay.state().visible
                    && !state.overlay_interactive()
                    && !state.overlay_preview.load(Ordering::Acquire)
                {
                    app.hide_overlay();
                } else if demand.renderer && !app.reassert_and_check() {
                    request.current_state(app)?;
                    app.assert_overlay_on_top();
                }
                request.current_state(app)?;
                app.augment_overlay_on_live(
                    &game_mode,
                    champ,
                    me_player
                        .and_then(|p| p["rawChampionName"].as_str())
                        .unwrap_or(""),
                    &context,
                );
                context["overlayRevision"] = json!(request.overlay.revision);
                context["itemDiffEnabled"] = json!(demand.item_diff);
                context["jungleTicket"] = json!(request.jungle_ticket);
                // Tracker callbacks can emit synchronously. Recheck after each one, never
                // holding a state lock across a callback or publication.
                request.current_state(app)?;
                app.jungle_on_live(&v, &context);
                request.current_state(app)?;
                app.observe_relics(&v, &context, request.relic_ticket);
                request.current_state(app)?;
                let evidence_binding = app.native_overlay_record_live(
                    request.overlay,
                    &context,
                    observed_at_unix_ms,
                    hud.as_ref(),
                );
                if self.damage_epoch != session.epoch {
                    self.damage = DamageCache::default();
                    self.damage_epoch = session.epoch;
                }
                self.damage.enrich(app, &mode, &mut players);
                let mut payload = json!({
                    "inGame": true,
                    "gameTime": game_time,
                    "gameMode": game_mode,
                    "mode": mode,
                    "queueId": context["queueId"],
                    "mapId": context["mapId"],
                    "mapNumber": live_map_number(&v),
                    "mapTerrain": v["gameData"]["mapTerrain"].as_str().filter(|s| s.len() <= 64),
                    "gameId": context["gameId"],
                    "gamePatch": context["gamePatch"],
                    "modeVariant": context["modeVariant"],
                    "contextGeneration": context["contextGeneration"],
                    "sessionKey": context["sessionKey"],
                    "championId": champion_id,
                    "skinId": skin_id,
                    "championStats": champion_stats,
                    "role": my_position,
                    "gold": gold,
                    "validity": live_validity(active, me_player),
                    "champion": champ,
                    "items": items,
                    "inventory": inventory,
                    "team": my_team,
                    "position": my_position,
                    "players": players,
                    "events": events,
                    "timerHistoryComplete": timer_events && minimap_history_complete(&v, game_time),
                    "abilities": abilities,
                    "observedAtUnixMs": observed_at_unix_ms,
                    "evidenceBinding": evidence_binding,
                    "hud": hud
                });
                if mode == "RIFT" {
                    payload["traitsSource"] =
                        json!({"provider":"Data Dragon","version":traits_version});
                }
                request.current_state(app)?;
                let _ = app.backend().events.publish_sync(EventName::Live, payload);
                Some(live_poll_backoff(self.idle_streak))
            }
            Err(failure) => self.failure(app, request, failure),
        }
    }

    fn failure(
        &mut self,
        app: &Handle,
        request: &LiveRequest,
        failure: LiveFailure,
    ) -> Option<Duration> {
        if let Some(reset) = relic_failure_reset(app, request, failure) {
            app.reset_relic_tracker(reset);
        }
        request.current_state(app)?;
        if app.jungle_poll_ticket() == request.jungle_ticket {
            app.jungle_on_game_end();
        }
        let state = request.current_state(app)?;
        if failure == LiveFailure::Malformed {
            return Some(Duration::from_secs(1));
        }
        app.native_overlay_invalidate();
        if failure == LiveFailure::InvalidClock {
            crate::loadscreen_manager::sync_window(app);
            return Some(Duration::from_millis(250));
        }
        // Only transport and HTTP failures count towards the two-poll game end.
        self.idle_streak = self.idle_streak.saturating_add(1);
        self.session.observe_boundary(false);
        if self.end_failures.failed() && self.in_game {
            self.in_game = false;
            self.damage = DamageCache::default();
            state.in_game.store(false, Ordering::Release);
            crate::data_dragon::refresh(app);
            app.backend().native_windows.live.send_replace(None);
            state.overlay_changed.notify_waiters();
            app.hide_overlay();
            app.augment_overlay_on_game_end();
            request.current_state(app)?;
            let _ = app
                .backend()
                .events
                .publish_sync(EventName::Live, json!({ "inGame": false }));
        }
        Some(live_poll_backoff(self.idle_streak))
    }
}

const LIVE_CLIENT_URL: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";

/// The most one `allgamedata` reply may hold; the game's own document is far
/// smaller. The port is not authenticated, so whatever listens there must not
/// be able to make each poll allocate without end.
const LIVE_CLIENT_MAX_BYTES: usize = 4 * 1024 * 1024;

/// Inhibitor prefixes per OP.GG 3.1.4 (LoL bundle 5006–5020). The time source stays the
/// Riot EventTime. The prefix contract is case-sensitive: `Inhib_T{Order|Chaos}_L{0,1,2}_P1_`
/// followed by a non-empty suffix. There is no hash allowlist, so the ARAM aliases
/// `…_L1_P1_2432143522` and `…_L1_P1_196971597` also map to mid. L2=top, L1=mid, L0=bot.
fn parse_inhib_prefix(raw: &str) -> Option<(&'static str, &'static str)> {
    let (team, rest) = if let Some(rest) = raw.strip_prefix("Inhib_TOrder_") {
        ("ORDER", rest)
    } else {
        ("CHAOS", raw.strip_prefix("Inhib_TChaos_")?)
    };
    let rest = rest.strip_prefix('L')?;
    let mut chars = rest.chars();
    let lane = match chars.next()? {
        '2' => "top",
        '1' => "mid",
        '0' => "bot",
        _ => return None,
    };
    let suffix = chars.as_str().strip_prefix("_P1_")?;
    (!suffix.is_empty()).then_some((team, lane))
}

/// Exact grammar of `^Barracks_T([12])_([LCR])\d+$` (ASCII digits). The L/C/R meaning
/// (left=top, middle=mid, right=bot) comes from the former minimap timers module, not from the numeric
/// inhibitor lane mapping.
fn parse_barracks(raw: &str) -> Option<(&'static str, &'static str)> {
    let rest = raw.strip_prefix("Barracks_T")?;
    let mut chars = rest.chars();
    let team = match chars.next()? {
        '1' => "ORDER",
        '2' => "CHAOS",
        _ => return None,
    };
    let rest = chars.as_str().strip_prefix('_')?;
    let mut chars = rest.chars();
    let lane = match chars.next()? {
        'L' => "top",
        'C' => "mid",
        'R' => "bot",
        _ => return None,
    };
    let digits = chars.as_str();
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some((team, lane))
}

/// Building team (not the killer's) and lane from the raw identifier. The two grammars stay
/// separate. An unknown identifier returns `None`.
fn parse_inhib_target(raw: &str) -> Option<(&'static str, &'static str)> {
    parse_inhib_prefix(raw).or_else(|| parse_barracks(raw))
}

/// Passes on only observed start times. A missing time is never treated as game start.
/// Camp or relic use is not inferred from this data.
fn minimap_events(data: &Value, game_time: f64) -> Vec<Value> {
    let killer_team = |name: &str| -> Option<&str> {
        if name.is_empty() {
            return None;
        }
        let players = data["allPlayers"].as_array()?;
        for field in ["riotId", "riotIdGameName", "summonerName"] {
            let mut found = players.iter().filter(|p| p[field].as_str() == Some(name));
            if let Some(player) = found.next() {
                if found.next().is_some() {
                    return None;
                }
                return player["team"]
                    .as_str()
                    .filter(|team| matches!(*team, "ORDER" | "CHAOS"));
            }
        }
        None
    };
    data["events"]["Events"]
        .as_array()
        .into_iter()
        .flatten()
        .take(10_000)
        .filter_map(|event| {
            let name = event["EventName"].as_str()?;
            if !matches!(
                name,
                "DragonKill" | "BaronKill" | "InhibKilled" | "InhibRespawned"
            ) {
                return None;
            }
            let time = event["EventTime"]
                .as_f64()
                .filter(|time| time.is_finite() && *time >= 0.0 && *time <= game_time)?;
            // The target comes only from the event's own field. Dragon and Baron have none.
            // An InhibRespawned without a parsable target is dropped. It is never guessed from
            // the killer's team, the event name, or the last destroyed inhibitor.
            let inhib = match name {
                "InhibKilled" => event["InhibKilled"].as_str().unwrap_or(""),
                "InhibRespawned" => event["InhibRespawned"].as_str().unwrap_or(""),
                _ => "",
            };
            let target = if matches!(name, "InhibKilled" | "InhibRespawned") {
                parse_inhib_target(inhib)
            } else {
                None
            };
            if name == "InhibRespawned" && target.is_none() {
                return None;
            }
            Some(json!({
                "id":event["EventID"].as_u64(), "name":name, "time":time,
                "dragon":event["DragonType"].as_str().unwrap_or(""),
                "inhib":inhib,
                "killerTeam":killer_team(event["KillerName"].as_str().unwrap_or("")),
                "inhibTeam":target.map(|(team, _)| team),
                "inhibLane":target.map(|(_, lane)| lane)
            }))
        })
        .collect()
}

fn minimap_history_complete(data: &Value, game_time: f64) -> bool {
    let Some(events) = data["events"]["Events"].as_array() else {
        return false;
    };
    events.len() <= 10_000
        && events.first().is_some_and(|event| {
            event["EventName"] == "GameStart"
                && event["EventTime"]
                    .as_f64()
                    .is_some_and(|time| (0.0..=1.0).contains(&time))
        })
        && events.iter().all(|event| {
            event["EventTime"]
                .as_f64()
                .is_some_and(|time| time.is_finite() && time >= 0.0 && time <= game_time)
        })
}

struct LiveRequest {
    loading: LoadingRequestTicket,
    queue_generation: u64,
    lcu: Option<Lcu>,
    overlay: OverlayControl,
    jungle_ticket: u64,
    relic_ticket: u64,
}

impl LiveRequest {
    fn capture(app: &Handle) -> Self {
        let state = app.backend().state;
        let loading = crate::loadscreen_manager::request_ticket(app);
        let queue_generation = state.queue_generation.load(Ordering::SeqCst);
        let lcu = state.current_lcu.lock_recover().clone();
        Self {
            loading,
            queue_generation,
            lcu,
            overlay: state.overlay_snapshot(),
            jungle_ticket: app.jungle_poll_ticket(),
            relic_ticket: app.relic_generation(),
        }
    }

    fn current_state<'a>(&self, app: &'a Handle) -> Option<&'a AppState> {
        let state = app.backend().state;
        // Live also runs without an active loading session. Its queue may lag the
        // global queue; both must be unchanged, not necessarily equal to each other.
        (crate::loadscreen_manager::request_ticket(app) == self.loading
            && state.queue_generation.load(Ordering::SeqCst) == self.queue_generation
            && *state.current_lcu.lock_recover() == self.lcu)
            .then_some(state)
    }
}

/// Current but invalid live evidence. None of these cases confirms the game ended. Only
/// the gameflow does that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiveFailure {
    /// HTTP or transport error.
    Unavailable,
    /// A successful response whose body could not be decoded.
    Malformed,
    /// The game clock is missing, not finite, or not positive.
    InvalidClock,
}

/// Only a reply that still matches the current loading and queue tokens AND an unchanged
/// relic generation may reset the tracker. Otherwise a late reply could wipe out a newer
/// session or a quick off/on toggle. Stale replies are discarded.
fn relic_failure_reset(
    app: &Handle,
    request: &LiveRequest,
    failure: LiveFailure,
) -> Option<crate::host::RelicReset> {
    if request.relic_ticket != app.relic_generation() {
        return None;
    }
    request.current_state(app)?;
    Some(crate::host::RelicReset::Invalidate(match failure {
        LiveFailure::Unavailable | LiveFailure::Malformed => "live_unavailable",
        LiveFailure::InvalidClock => "invalid_live_clock",
    }))
}

/// mapNumber is the raw gameplay admission. The geometry key stays unchanged. Only
/// `gameData.mapNumber` as a number counts. There is no fallback to mapId or the LCU, so a
/// missing, null, or string value cannot unlock a Map12 capture.
fn bind_raw_map(context: &mut Value, raw: &Value) {
    context["mapNumber"] = json!(live_map_number(raw));
    context["mapTerrain"] = json!(raw["gameData"]["mapTerrain"]
        .as_str()
        .filter(|terrain| terrain.len() <= 64));
}

#[cfg(test)]
fn live_context(data: &Value, queue: &QueueModeState, loading: &LoadingState) -> Value {
    live_context_bound(data, queue, loading, None)
}

/// Native live data usually has no ID. Only the LCU binding checked earlier may supply the
/// real ID. Direct API fields keep priority.
fn live_context_bound(
    data: &Value,
    queue: &QueueModeState,
    loading: &LoadingState,
    binding: Option<i64>,
) -> Value {
    let game = &data["gameData"];
    let game_id = game["gameId"].as_i64().filter(|id| *id > 0).or(binding);
    let same_queue = game_id.is_some() && game_id == queue.game_id;
    let same_loading = game_id.is_some_and(|id| id == loading.game_id);
    let queue_id = game["queueId"]
        .as_i64()
        .or_else(|| same_queue.then_some(queue.queue_id).flatten());
    let map_id = game["mapNumber"]
        .as_i64()
        .or_else(|| game["mapId"].as_i64())
        .filter(|id| *id > 0)
        .or_else(|| same_queue.then_some(queue.map_id).flatten())
        .or_else(|| same_loading.then_some(loading.map_id).flatten());
    let raw_mode = game["gameMode"]
        .as_str()
        .filter(|raw| !raw.is_empty())
        .or_else(|| {
            same_queue
                .then_some(queue.mode.as_str())
                .filter(|raw| !raw.is_empty())
        })
        .or_else(|| same_loading.then_some(loading.mode.as_deref()).flatten())
        .unwrap_or("");
    let game_patch = game["gameVersion"]
        .as_str()
        .or_else(|| game["gamePatch"].as_str())
        .filter(|patch| !patch.is_empty())
        .or_else(|| same_queue.then_some(queue.game_patch.as_deref()).flatten());
    let mode_variant = game["modeVariant"]
        .as_str()
        .filter(|variant| !variant.is_empty())
        .or_else(|| {
            same_queue
                .then_some(queue.mode_variant.as_deref())
                .flatten()
        });
    json!({"gameId":game_id,"queueId":queue_id,"mapId":map_id,"gameMode":raw_mode,
        "gamePatch":game_patch,"contextGeneration":queue.generation,
        "modeVariant":mode_variant,
        "mode":crate::game_context::mode_with_map(queue_id, raw_mode, map_id)})
}

pub(crate) fn active_player(data: &Value) -> Option<&Value> {
    let active = &data["activePlayer"];
    let players = data["allPlayers"].as_array()?;
    for field in ["riotId", "riotIdGameName", "summonerName"] {
        let Some(value) = active[field].as_str().filter(|value| !value.is_empty()) else {
            continue;
        };
        let mut matches = players.iter().filter(|player| {
            player[field].as_str() == Some(value)
                && !matches!((active["riotId"].as_str(), player["riotId"].as_str()),
                    (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() && a != b)
        });
        if let Some(player) = matches.next() {
            return if matches.next().is_none() {
                Some(player)
            } else {
                None
            };
        }
    }
    None
}

pub(crate) fn champion_id(player: &Value, champs: &HashMap<i64, ChampInfo>) -> Option<i64> {
    if let Some(id) = player["championId"]
        .as_i64()
        .or_else(|| player["championID"].as_i64())
        .filter(|id| *id > 0)
    {
        return Some(id);
    }
    let slug = player["rawChampionName"]
        .as_str()
        .and_then(|raw| raw.strip_prefix("game_character_displayname_"));
    let name = player["championName"]
        .as_str()
        .filter(|name| !name.is_empty());
    let mut matches = champs.iter().filter(|(_, info)| {
        slug.is_some_and(|slug| info.slug.eq_ignore_ascii_case(slug))
            || (slug.is_none() && name.is_some_and(|name| info.name == name))
    });
    let (&id, _) = matches.next()?;
    (matches.next().is_none() && id > 0).then_some(id)
}

/// Failed polls in a row that end a running game. One failed or late request
/// (alt-tab, a frame drop, a disk stall) proves nothing; the game end is seen
/// up to one poll later instead.
const FAILURES_TO_END_GAME: u8 = 2;

/// The failed-poll streak that ends `in_game` (BE2-B-06).
#[derive(Default)]
struct GameEndFailures(u8);

impl GameEndFailures {
    /// An accepted reply: the count starts again.
    fn reply(&mut self) {
        self.0 = 0;
    }

    /// One more failed poll; true once enough failed in a row to call the
    /// game over.
    fn failed(&mut self) -> bool {
        self.0 = self.0.saturating_add(1);
        self.0 >= FAILURES_TO_END_GAME
    }
}

/// The local session counter is not a Riot gameId. It also separates two games without an
/// LCU or ID when the game clock resets, without treating short HTTP failures as a new game.
/// LCU generations also invalidate the old context.
#[derive(Clone, Copy, Default)]
struct LiveSession {
    epoch: u64,
    game_time: Option<f64>,
    game_id: Option<i64>,
    queue_generation: u64,
    last_bound_game_id: Option<i64>,
    last_bound_generation: Option<u64>,
    retired_game_id: Option<i64>,
    boundary_observed: bool,
}

impl LiveSession {
    fn observe(&mut self, game_time: f64, game_id: Option<i64>, queue_generation: u64) {
        let clock_reset = self.game_time.is_some_and(|previous| game_time < previous);
        if clock_reset {
            self.observe_boundary(true);
        }
        if self.game_time.is_none()
            || clock_reset
            || matches!((self.game_id, game_id), (Some(old), Some(new)) if old != new)
            || self.queue_generation != queue_generation
        {
            self.epoch += 1;
        }
        self.game_time = Some(game_time);
        self.game_id = game_id;
        self.queue_generation = queue_generation;
    }

    fn observe_boundary(&mut self, clock_reset: bool) {
        self.boundary_observed = true;
        if clock_reset {
            self.retired_game_id = self.last_bound_game_id;
        }
    }

    fn bind_lcu(
        &mut self,
        data: &Value,
        queue: &QueueModeState,
        champion_id: Option<i64>,
        connected: bool,
    ) -> Option<i64> {
        let game_id = queue.game_id.filter(|id| *id > 0)?;
        if !connected
            || queue.generation != self.queue_generation
            || !matches!(
                queue.phase.as_str(),
                "GameStart" | "InProgress" | "Reconnect"
            )
            || !(queue.draft_transition || queue.own_roster_proven)
            || champion_id.filter(|id| *id > 0).is_none()
            || champion_id != queue.local_champion_id
            || self.retired_game_id == Some(game_id)
        {
            return None;
        }
        let game = &data["gameData"];
        let raw = game["gameMode"].as_str().filter(|mode| !mode.is_empty())?;
        let map = game["mapNumber"]
            .as_i64()
            .or_else(|| game["mapId"].as_i64())
            .filter(|id| *id > 0)?;
        if queue.map_id != Some(map)
            || game
                .get("mapId")
                .filter(|value| !value.is_null())
                .is_some_and(|value| value.as_i64() != Some(map))
            || game
                .get("queueId")
                .filter(|value| !value.is_null())
                .is_some_and(|value| value.as_i64() != queue.queue_id)
            || game
                .get("gameId")
                .filter(|value| !value.is_null())
                .is_some_and(|value| value.as_i64() != Some(game_id))
            || matches!((queue.mode_variant.as_deref(), game["modeVariant"].as_str()), (Some(a), Some(b)) if a != b)
        {
            return None;
        }
        let mode = crate::game_context::mode_with_map(queue.queue_id, &queue.mode, queue.map_id);
        if mode == "UNKNOWN"
            || crate::game_context::mode_with_map(queue.queue_id, raw, Some(map)) != mode
        {
            return None;
        }
        // The same champion and mode do not identify a game. A new LCU ID must not bind old,
        // still-running live bytes without an observed boundary.
        if self
            .last_bound_generation
            .is_some_and(|generation| generation != queue.generation)
            && queue.draft_transition
            && (self.last_bound_game_id == Some(game_id) || !self.boundary_observed)
        {
            return None;
        }
        if self
            .last_bound_game_id
            .is_some_and(|previous| previous != game_id)
            && !self.boundary_observed
        {
            return None;
        }
        self.last_bound_game_id = Some(game_id);
        self.last_bound_generation = Some(queue.generation);
        self.boundary_observed = false;
        Some(game_id)
    }

    fn key(&self) -> String {
        format!("live:{}", self.epoch)
    }
}

fn unix_ms() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
}

fn live_validity(active: &Value, me: Option<&Value>) -> LiveValidity {
    let nonnegative = |value: &Value| value.as_i64().is_some_and(|v| v >= 0);
    LiveValidity {
        gold: active["currentGold"]
            .as_f64()
            .is_some_and(|gold| gold.is_finite() && gold >= 0.0),
        abilities: active["level"].as_i64().is_some_and(|level| level >= 1)
            && ["Q", "W", "E", "R"]
                .iter()
                .all(|&key| nonnegative(&active["abilities"][key]["abilityLevel"])),
        scores: me.is_some_and(|player| {
            ["kills", "deaths", "assists"]
                .iter()
                .all(|&key| nonnegative(&player["scores"][key]))
        }),
    }
}

fn live_traits(player: &Value, map: &HashMap<i64, ChampInfo>) -> Value {
    let Some(champ) = champion_id(player, map)
        .and_then(|id| map.get(&id))
        .filter(|champ| champ.has_traits())
    else {
        return Value::Null;
    };
    let traits = crate::draft_intel::derive_traits(champ);
    json!({
        "frontline": traits.frontline,
        "engage": traits.engage,
        "damage": crate::draft_intel::derive_damage(champ),
    })
}

/// Pure conversion of an `allPlayers[]` entry into the compact scoreboard shape the frontend
/// uses. It is a named function rather than an inline closure, so it can be tested without a
/// running Live Client server.
///
/// `is_me` comes from the already resolved `active_player`. No second identity lookup happens
/// here. `index` is the global input index. It is only the fallback for the player key and is
/// stable as long as the order is stable.
fn player_summary(p: &Value, mode: &str, index: usize, is_me: bool) -> Value {
    let team = p["team"].as_str().unwrap_or("");
    let key = ["riotId", "riotIdGameName", "summonerName"]
        .iter()
        .find_map(|field| p[*field].as_str().filter(|s| !s.is_empty()))
        .map_or_else(|| format!("{team}:{index}"), str::to_owned);
    let champion_key = p["rawChampionName"]
        .as_str()
        .and_then(|s| s.strip_prefix("game_character_displayname_"))
        .filter(|s| !s.is_empty());
    let spell = |slot: &str| {
        p["summonerSpells"][slot]["rawDisplayName"]
            .as_str()
            .filter(|s| !s.is_empty())
    };
    let item_gold: i64 = p["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|i| i["price"].as_i64().unwrap_or(0) * i["count"].as_i64().unwrap_or(1))
                .sum()
        })
        .unwrap_or(0);
    json!({
        "champion": p["championName"].as_str().unwrap_or(""),
        "team": team,
        "position": if mode == "RIFT" { p["position"].as_str().and_then(crate::game_context::role) } else { None },
        "level": p["level"].as_i64().unwrap_or(0),
        "respawn": p["respawnTimer"].as_f64().unwrap_or(0.0),
        "itemGold": item_gold,
        "key": key,
        "isMe": is_me,
        "championKey": champion_key,
        "skinId": p["skinID"].as_i64().filter(|id| *id >= 0),
        "damageToChampions": player_damage(p),
        "kills": p["scores"]["kills"].as_i64().unwrap_or(0),
        "deaths": p["scores"]["deaths"].as_i64().unwrap_or(0),
        "assists": p["scores"]["assists"].as_i64().unwrap_or(0),
        "wardScore": p["scores"]["wardScore"].as_f64(),
        "spells": [spell("summonerSpellOne"), spell("summonerSpellTwo")],
        "items": player_items(p),
    })
}

/// Reads the Live Client's per-player champion-damage totals when all three types
/// are present. A partial object stays null so consumers never mistake missing
/// telemetry for zero damage.
fn player_damage(player: &Value) -> Option<Value> {
    let scores = &player["scores"];
    let read = |key: &str| {
        scores[key]
            .as_f64()
            .or_else(|| player[key].as_f64())
            .filter(|value| value.is_finite() && *value >= 0.0)
    };
    let physical = read("physicalDamageDealtToChampions")?;
    let magic = read("magicDamageDealtToChampions")?;
    let true_damage = read("trueDamageDealtToChampions")?;
    Some(json!({ "physical": physical, "magic": magic, "true": true_damage }))
}

/// Optional active-player combat stats from the Live Client. Missing values remain null.
fn champion_stats(active: &Value) -> Value {
    let stats = &active["championStats"];
    json!({
        "attackDamage": stats["attackDamage"].as_f64(),
        "maxHealth": stats["maxHealth"].as_f64(),
        "magicResist": stats["magicResist"].as_f64(),
        "armor": stats["armor"].as_f64(),
    })
}

/// Full inventory snapshot `{id,count,slot}` per player. `None` means the source is missing or
/// invalid (unknown). `Some(vec![])` means verified empty. A missing inventory therefore never
/// produces an artificial ward or item drop. An invalid entry or a duplicate slot makes the whole
/// inventory unknown, rather than filtering it into something that looks complete. Item ID 0 is
/// an empty slot and is not kept.
fn player_items(p: &Value) -> Option<Vec<Value>> {
    let entries = p["items"].as_array()?;
    let mut used = [false; 7];
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = entry["itemID"].as_i64()?;
        // ID 0 is an empty slot. Its count and slot are not checked, and it never enters the inventory.
        if id == 0 {
            continue;
        }
        if id < 0 {
            return None;
        }
        let count = entry["count"].as_i64().filter(|count| *count >= 0)?;
        let slot = entry["slot"]
            .as_i64()
            .filter(|slot| (0..=6).contains(slot))?;
        let seen = &mut used[slot as usize];
        if std::mem::replace(seen, true) {
            return None;
        }
        out.push(json!({"id": id, "count": count, "slot": slot}));
    }
    Some(out)
}

/// `gameData.mapNumber` from the Live Client. It is independent of the LCU `mapId`.
fn live_map_number(data: &Value) -> Option<i64> {
    data["gameData"]["mapNumber"].as_i64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_live_discovery_needs_neither_timer_nor_network_driver() {
        // No time or IO driver: the first sleep or socket would panic.
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                use futures_util::FutureExt;
                let (app, _) = crate::host::fake::handle(Default::default());
                let state = app.backend().state;
                let mut live = std::pin::pin!(poll_live_client(app.clone()));
                for phase in ["", "Lobby", "ChampSelect", "EndOfGame"] {
                    *state.gameflow_phase.lock_recover() = phase.into();
                    state.live_changed.notify_one();
                    assert!(live.as_mut().now_or_never().is_none());
                    assert!(state.live_changed.notified().now_or_never().is_none());
                }
            });
    }

    #[tokio::test]
    async fn disabled_overlay_stops_window_probes_and_timer_work_but_keeps_live_delivery() {
        use crate::host::fake::FakeHost;
        let (host, log) = FakeHost::new(Default::default());
        let foreground = host.foreground.clone();
        let app = Handle::new(host, tokio::runtime::Handle::current());
        let backend = app.backend();
        backend.native_windows.activate_with(None, None);
        backend.storage.initialize_in_memory().unwrap();
        let mut events = backend.events.subscribe_lossless();
        let mut poll = LivePoll::default();
        for (enabled, visible) in [(false, true), (true, true), (true, false), (false, true)] {
            backend.state.set_overlay_control(enabled);
            foreground.store(visible, Ordering::Release);
            log.lock_recover().clear();
            let mut raw = native_live_shape(400.0);
            raw["events"] = json!({"Events":[{"EventName":"GameStart","EventTime":0},{"EventName":"DragonKill","EventTime":350}]});
            let request = LiveRequest::capture(&app);
            assert!(poll.apply(&app, &request, Ok(raw)).is_some());
            let event = std::iter::from_fn(|| events.try_recv().ok())
                .find(|e| e.name == EventName::Live)
                .unwrap();
            let live: Value = serde_json::from_str(event.payload.get()).unwrap();
            assert_eq!(live["inGame"], true);
            assert_eq!(
                live["events"].as_array().unwrap().len(),
                usize::from(enabled && visible)
            );
            assert_eq!(live["timerHistoryComplete"], enabled && visible);
            assert_eq!(
                log.lock_recover()
                    .iter()
                    .any(|call| call == "reassert_and_check"),
                enabled
            );
        }
    }

    #[tokio::test]
    async fn no_live_endpoint_request_in_idle_lobby_or_draft() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        assert!(!live_endpoint_expected(&app));
        *state.current_lcu.lock_recover() = Some(Lcu {
            port: 1234,
            token: "test".into(),
        });
        for phase in [
            "Lobby",
            "ChampSelect",
            "EndOfGame",
            "GameStart",
            "InProgress",
            "Reconnect",
        ] {
            *state.gameflow_phase.lock_recover() = phase.into();
            assert_eq!(
                live_endpoint_expected(&app),
                matches!(phase, "GameStart" | "InProgress" | "Reconnect")
            );
        }
        *state.current_lcu.lock_recover() = None;
        assert!(!live_endpoint_expected(&app));
    }

    #[test]
    fn one_failed_poll_keeps_the_game_and_two_in_a_row_end_it() {
        let mut failures = GameEndFailures::default();
        assert!(!failures.failed(), "one failure proves nothing");
        assert!(
            failures.failed(),
            "the second failure in a row ends the game"
        );

        let mut failures = GameEndFailures::default();
        assert!(!failures.failed());
        failures.reply();
        assert!(
            !failures.failed(),
            "a reply in between starts the count again"
        );
        assert!(failures.failed());
    }

    #[test]
    fn minimap_events_reject_missing_future_and_negative_start_times() {
        let data = json!({"allPlayers":[{"riotId":"A#EUW","team":"ORDER"}],"events":{"Events":[
            {"EventID":1,"EventName":"DragonKill"},
            {"EventID":2,"EventName":"BaronKill","EventTime":601},
            {"EventID":3,"EventName":"InhibKilled","EventTime":-1},
            {"EventID":4,"EventName":"DragonKill","EventTime":590,"DragonType":"Fire","KillerName":"A#EUW"},
            {"EventID":5,"EventName":"JungleKill","EventTime":590}
        ]}});
        let out = minimap_events(&data, 600.0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["id"], 4);
        assert_eq!(out[0]["time"], 590.0);
        assert_eq!(out[0]["killerTeam"], "ORDER");
    }

    #[test]
    fn minimap_events_do_not_invent_a_team_from_ambiguous_player_names() {
        let data = json!({"allPlayers":[{"riotIdGameName":"Same","team":"ORDER"},
            {"riotIdGameName":"Same","team":"CHAOS"}],"events":{"Events":[
            {"EventName":"DragonKill","EventTime":10,"KillerName":"Same"}
        ]}});
        assert!(minimap_events(&data, 20.0)[0]["killerTeam"].is_null());
    }

    #[test]
    fn minimap_history_requires_game_start_and_valid_complete_times() {
        let mut data = json!({"events":{"Events":[
            {"EventName":"GameStart","EventTime":0.03},
            {"EventName":"DragonKill","EventTime":10.0}
        ]}});
        assert!(minimap_history_complete(&data, 20.0));
        data["events"]["Events"][1]["EventTime"] = json!(21.0);
        assert!(!minimap_history_complete(&data, 20.0));
        data["events"]["Events"] = json!([{ "EventName":"DragonKill", "EventTime":10.0 }]);
        assert!(!minimap_history_complete(&data, 20.0));
    }

    #[test]
    fn validity_distinguishes_real_zero_from_missing_or_invalid_evidence() {
        let active = json!({"currentGold":0.0,"level":1,"abilities":{
            "Q":{"abilityLevel":0},"W":{"abilityLevel":0},
            "E":{"abilityLevel":0},"R":{"abilityLevel":0}
        }});
        let me = json!({"scores":{"kills":0,"deaths":0,"assists":0}});
        let valid = live_validity(&active, Some(&me));
        assert!(valid.gold && valid.abilities && valid.scores);
        let missing = live_validity(&json!({}), None);
        assert!(!missing.gold && !missing.abilities && !missing.scores);
        assert!(!live_validity(&active, None).scores);
        for bad in [json!(-1), json!("0"), json!(f64::NAN), json!(false)] {
            let mut raw = active.clone();
            raw["currentGold"] = bad.clone();
            let result = live_validity(&raw, Some(&me));
            assert!(!result.gold && result.abilities && result.scores);
            for key in ["Q", "W", "E", "R"] {
                let mut raw = active.clone();
                raw["abilities"][key]["abilityLevel"] = bad.clone();
                assert!(!live_validity(&raw, Some(&me)).abilities);
            }
            for key in ["kills", "deaths", "assists"] {
                let mut raw = me.clone();
                raw["scores"][key] = bad.clone();
                assert!(!live_validity(&active, Some(&raw)).scores);
            }
        }
        let mut raw = active;
        raw["level"] = json!(0);
        raw["currentGold"] = json!(2399.5);
        let result = live_validity(&raw, Some(&me));
        assert!(result.gold && !result.abilities && result.scores);
    }

    #[tokio::test]
    async fn rift_emit_keeps_legacy_values_and_marks_unresolved_traits_unknown() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let backend = app.backend();
        backend.storage.initialize_in_memory().unwrap();
        backend.champions.write_recover().extend([
            (
                131,
                ChampInfo {
                    slug: "Diana".into(),
                    tags: vec!["Fighter".into()],
                    info_defense: 6,
                    ..Default::default()
                },
            ),
            (1, ChampInfo::default()),
        ]);
        let mut raw = native_live_shape(400.0);
        raw["gameData"] = json!({"gameMode":"CLASSIC","mapNumber":11,"gameTime":400.0});
        raw["allPlayers"][0]["items"] = json!([{"itemID":1001,"slot":0,"count":1}]);
        raw["allPlayers"][0]["scores"] = json!({"kills":0,"deaths":0,"assists":0});
        raw["allPlayers"]
            .as_array_mut()
            .unwrap()
            .extend([json!({"championId":1}), json!({"championId":999})]);
        let mut events = backend.events.subscribe_lossless();
        let mut poll = LivePoll::default();
        poll.apply(&app, &LiveRequest::capture(&app), Ok(raw))
            .unwrap();
        let event = std::iter::from_fn(|| events.try_recv().ok())
            .find(|e| e.name == EventName::Live)
            .unwrap();
        let live: Value = serde_json::from_str(event.payload.get()).unwrap();
        assert_eq!(live["gold"], 0.0);
        assert_eq!(live["items"], json!([1001]));
        assert_eq!(
            live["validity"],
            json!({"gold":false,"abilities":false,"scores":true})
        );
        assert_eq!(
            live["players"][0]["traits"],
            json!({"frontline":false,"engage":true,"damage":"physical"})
        );
        for index in [1, 2] {
            assert_eq!(live["players"][index].get("traits"), Some(&Value::Null));
        }
        assert_eq!(
            live["traitsSource"],
            json!({"provider":"Data Dragon","version":null})
        );
        let typed: companion_ipc::LivePayload = serde_json::from_value(live).unwrap();
        let companion_ipc::LivePayload::InGame(snapshot) = typed else {
            panic!("a live tick must not become idle")
        };
        assert!(snapshot.validity.unwrap().scores);
    }

    #[test]
    fn damage_failure_retries_once_at_thirty_seconds_and_never_while_pending() {
        let mut cache = DamageCache::default();
        let now = std::time::Instant::now();
        let mut pending = None;
        cache.lookup("Jinx", now, |tx| pending = Some(tx));
        cache.lookup("Jinx", now, |_| panic!("still pending"));
        pending.take().unwrap().send(None).unwrap();
        cache.lookup("Jinx", now, |_| panic!("immediate retry"));
        cache.lookup("Jinx", now + Duration::from_secs(29), |_| {
            panic!("too early")
        });
        let retry = now + Duration::from_secs(30);
        cache.lookup("Jinx", retry, |tx| pending = Some(tx));
        drop(pending.take().expect("second request"));
        cache.lookup("Jinx", retry, |_| panic!("closed receiver"));
        cache.lookup("Jinx", retry + Duration::from_secs(60), |_| {
            panic!("third request")
        });
    }

    #[test]
    fn damage_cache_bounds_distinct_slugs_and_parallel_requests() {
        let mut cache = DamageCache::default();
        let now = std::time::Instant::now();
        let mut pending = Vec::new();
        for slug in ["Jinx", "Leona", "Ashe", "Zed"] {
            cache.lookup(slug, now, |tx| pending.push(tx));
        }
        assert_eq!(pending.len(), 3);
        pending
            .remove(0)
            .send(Some(json!({"games":23274})))
            .unwrap();
        for _ in 0..2 {
            assert_eq!(
                cache.lookup("Jinx", now, |_| panic!("already loaded")),
                Some(json!({"games":23274}))
            );
        }
        for slug in ["Zed", "Ahri", "Lux", "Brand", "Lulu", "Sona", "Karma"] {
            cache.lookup(slug, now, |tx| tx.send(None).unwrap());
            cache.lookup(slug, now, |_| panic!("immediate retry"));
        }
        cache.lookup("Soraka", now, |_| panic!("eleventh champion"));
        cache.lookup("Zed", now + Duration::from_secs(30), |tx| pending.push(tx));
        assert_eq!(pending.len(), 3, "a retry reuses its slug budget");
    }

    #[test]
    fn murderbridge_extras_are_independent_and_patch_is_bound_to_the_title() {
        let html = r#"<title>Jinx ARAM Stats 16.15.1 - MurderBridge</title>
            <div class="stat-table-label">Physical Damage to Champions</div><div class="stat-table-data"><span>26,927.22</span></div>
            <div class="stat-table-label">Magical Damage to Champions</div><div class="stat-table-data"><span>1,117.31</span></div>
            <div class="stat-table-label">True Damage to Champions</div><div class="stat-table-data"><span>390.55</span></div>
            <div class="stat-table-label">Damage Healed</div><div class="stat-table-data"><span class="value">4,055.92</span></div>
            <div class="stat-table-label">Damage Taken</div><div class="stat-table-data"><span>23,721.11</span></div>
            <div class="stat-table-label">Self Mitigated Damage</div><div class="stat-table-data"><span>10,863.25</span></div>
            <div class="stat-table-label">CC</div><div class="stat-table-data"><span>25.69</span></div>
            <div class="stat-table-label">Number of Games</div><div class="stat-table-data">23,274</div>"#;
        let result = parse_damage("ARAM", html).unwrap();
        assert_eq!(
            result,
            json!({
                "physical":26927.22,"magic":1117.31,"true":390.55,
                "source":"MurderBridge","mode":"ARAM","sourcePatch":"16.15.1",
                "healed":4055.92,"damageTaken":23721.11,"selfMitigated":10863.25,
                "cc":25.69,"games":23274
            })
        );
        let partial = html
            .replace("4,055.92", "NaN")
            .replace("25.69", "-1")
            .replace("23,274", "2.5")
            .replace("16.15.1", "unknown - 16.24.1");
        let result = parse_damage("ARAM", &partial).unwrap();
        for key in ["healed", "cc", "games", "sourcePatch"] {
            assert!(result.get(key).is_none(), "{key}");
        }
        assert_eq!(result["damageTaken"], 23721.11);
        assert_eq!(result["true"], 390.55);
        assert_eq!(murderbridge_patch("Jinx ARAM Stats 16.24"), Some("16.24"));
        for malformed in ["16", "v16.24", "16.24.1.2", "16..1", "16.24a"] {
            assert_eq!(murderbridge_patch(&format!("ARAM Stats {malformed}")), None);
        }
        assert!(parse_damage("RIFT", html).is_none());
    }

    #[test]
    fn mayhem_does_not_inherit_murderbridge_metrics() {
        let html = r#"<title>Jinx ARAM Mayhem 16.24.1</title>
            <dt>Physical damage</dt><dd><strong class="performance-value">1,000</strong>
            <dt>Magic damage</dt><dd><strong class="performance-value">25</strong>
            <dt>True damage</dt><dd><strong class="performance-value">0</strong>
            <div class="stat-table-label">CC</div><div class="stat-table-data"><span>25</span></div>"#;
        assert_eq!(
            parse_damage("MAYHEM", html).unwrap(),
            json!({"source":"ARAMKit","mode":"MAYHEM","physical":1000.0,"magic":25.0,"true":0.0})
        );
    }

    #[test]
    fn public_damage_parser_rejects_wrong_mode_and_requires_three_types() {
        let html = r#"<title>Jinx ARAM Stats 16.24.1</title>
            <div class="stat-table-label">Physical Damage to Champions</div><div class="stat-table-data"><span>26,927.22</span>
            <div class="stat-table-label">Magical Damage to Champions</div><div class="stat-table-data"><span>1,139.54</span>
            <div class="stat-table-label">True Damage to Champions</div><div class="stat-table-data"><span>390.55</span>"#;
        assert_eq!(parse_damage("ARAM", html).unwrap()["physical"], 26927.22);
        assert!(parse_damage("MAYHEM", html).is_none());
        assert!(
            parse_damage("ARAM", html.replace("True Damage", "Other Damage").as_str()).is_none()
        );
    }

    #[test]
    fn player_damage_requires_all_nonnegative_finite_types() {
        let complete = json!({"scores": {
            "physicalDamageDealtToChampions": 120.0,
            "magicDamageDealtToChampions": 30,
            "trueDamageDealtToChampions": 5.0,
        }});
        assert_eq!(
            player_damage(&complete),
            Some(json!({"physical":120.0,"magic":30.0,"true":5.0}))
        );
        assert!(player_damage(&json!({"scores":{"physicalDamageDealtToChampions":120,"magicDamageDealtToChampions":30}})).is_none());
        assert!(player_damage(&json!({"scores":{"physicalDamageDealtToChampions":-1,"magicDamageDealtToChampions":30,"trueDamageDealtToChampions":5}})).is_none());
    }

    #[test]
    fn player_summary_carries_position_and_sums_item_gold() {
        let p = json!({
            "championName": "Jinx",
            "team": "ORDER",
            "position": "BOTTOM",
            "level": 9,
            "respawnTimer": 0.0,
            "items": [{ "price": 300, "count": 1 }, { "price": 400, "count": 2 }]
        });
        let out = player_summary(&p, "RIFT", 0, false);
        assert_eq!(out["champion"], json!("Jinx"));
        assert_eq!(out["team"], json!("ORDER"));
        assert_eq!(out["position"], json!("ADC"));
        assert_eq!(out["itemGold"], json!(1100));
    }

    #[test]
    fn non_rift_scoreboard_never_exposes_lane_assignments() {
        let player = json!({"championName":"Amumu","team":"CHAOS","position":"JUNGLE"});
        for mode in ["ARAM", "MAYHEM", "ARENA", "UNKNOWN"] {
            assert!(player_summary(&player, mode, 0, false)["position"].is_null());
        }
        assert!(
            player_summary(&json!({"championName":"Amumu"}), "RIFT", 0, false)["position"]
                .is_null()
        );
    }

    #[test]
    fn player_summary_exports_identity_scores_spells_and_champion_key() {
        let p = json!({
            "riotId":"Full#EUW","riotIdGameName":"Full","summonerName":"Full",
            "championName":"Jinx","rawChampionName":"game_character_displayname_Jinx",
            "team":"CHAOS","scores":{"kills":3,"deaths":1,"assists":7,"wardScore":12.5},
            "summonerSpells":{"summonerSpellOne":{"rawDisplayName":"GeneratedTip_SummonerSpell_SummonerFlash_DisplayName"},
                "summonerSpellTwo":{"rawDisplayName":"GeneratedTip_SummonerSpell_SummonerHeal_DisplayName"}},
            "items":[]
        });
        let out = player_summary(&p, "RIFT", 4, true);
        assert_eq!(out["key"], "Full#EUW");
        assert_eq!(out["isMe"], true);
        assert_eq!(out["championKey"], "Jinx");
        assert_eq!(out["kills"], 3);
        assert_eq!(out["deaths"], 1);
        assert_eq!(out["assists"], 7);
        assert_eq!(out["wardScore"], 12.5);
        assert_eq!(
            out["spells"],
            json!([
                "GeneratedTip_SummonerSpell_SummonerFlash_DisplayName",
                "GeneratedTip_SummonerSpell_SummonerHeal_DisplayName"
            ])
        );
        assert_eq!(out["items"], json!([]));
        // Legacy fields are unchanged.
        assert_eq!(out["champion"], "Jinx");
        assert_eq!(out["itemGold"], 0);
    }

    #[test]
    fn player_summary_key_priority_and_index_fallback() {
        let key = |p: Value, index| player_summary(&p, "RIFT", index, false)["key"].clone();
        assert_eq!(
            key(
                json!({"riotId":"A#1","riotIdGameName":"A","summonerName":"S"}),
                0
            ),
            "A#1"
        );
        assert_eq!(
            key(
                json!({"riotId":"","riotIdGameName":"A","summonerName":"S"}),
                0
            ),
            "A"
        );
        assert_eq!(
            key(
                json!({"riotId":"","riotIdGameName":"","summonerName":"S"}),
                0
            ),
            "S"
        );
        assert_eq!(key(json!({"riotId":7,"summonerName":"S"}), 0), "S");
        // The fallback uses the global input index, not the team index.
        assert_eq!(
            key(json!({"riotId":"","summonerName":"","team":"CHAOS"}), 7),
            "CHAOS:7"
        );
        assert_eq!(key(json!({}), 3), ":3");
        // No normalization.
        assert_eq!(key(json!({"riotId":" Mixed#Case "}), 0), " Mixed#Case ");
    }

    #[test]
    fn player_summary_champion_key_requires_exact_prefix_and_rest() {
        let ck = |raw: Value| {
            player_summary(
                &json!({"rawChampionName":raw,"championName":"Lokal"}),
                "RIFT",
                0,
                false,
            )["championKey"]
                .clone()
        };
        assert_eq!(
            ck(json!("game_character_displayname_MonkeyKing")),
            "MonkeyKing"
        );
        assert_eq!(ck(json!("game_character_displayname_")), Value::Null);
        assert_eq!(ck(json!("Jinx")), Value::Null);
        assert_eq!(ck(json!("GAME_CHARACTER_DISPLAYNAME_Jinx")), Value::Null);
        assert_eq!(ck(json!(5)), Value::Null);
        assert_eq!(
            player_summary(&json!({"championName":"Jinx"}), "RIFT", 0, false)["championKey"],
            Value::Null
        );
    }

    #[test]
    fn player_summary_scores_and_spells_are_partial_safe() {
        let out = player_summary(
            &json!({"scores":{"kills":2,"deaths":"x","wardScore":"9"},
            "summonerSpells":{"summonerSpellOne":{"rawDisplayName":""},
                "summonerSpellTwo":{"rawDisplayName":"Heal"}}}),
            "RIFT",
            0,
            false,
        );
        assert_eq!(out["kills"], 2);
        assert_eq!(out["deaths"], 0);
        assert_eq!(out["assists"], 0);
        assert!(out["wardScore"].is_null());
        assert_eq!(out["spells"], json!([null, "Heal"]));
        let none = player_summary(&json!({}), "RIFT", 0, false);
        assert_eq!(none["kills"], 0);
        assert!(none["wardScore"].is_null());
        assert_eq!(none["spells"], json!([null, null]));
        let zero = player_summary(&json!({"scores":{"wardScore":0.0}}), "RIFT", 0, false);
        assert_eq!(zero["wardScore"], 0.0);
    }

    #[test]
    fn player_items_distinguish_unknown_from_empty_and_never_invent() {
        assert_eq!(player_items(&json!({})), None);
        assert_eq!(player_items(&json!({"items":null})), None);
        assert_eq!(player_items(&json!({"items":{"0":1}})), None);
        assert_eq!(player_items(&json!({"items":[]})), Some(vec![]));
        let items = player_items(&json!({"items":[
            {"itemID":3865,"count":1,"slot":6,"price":0,"displayName":"x"},
            {"itemID":2003,"count":3,"slot":0},
            {"itemID":0,"count":1,"slot":2},
            {"itemID":3340,"count":0,"slot":5}
        ]}))
        .unwrap();
        assert_eq!(
            items,
            vec![
                json!({"id":3865,"count":1,"slot":6}),
                json!({"id":2003,"count":3,"slot":0}),
                json!({"id":3340,"count":0,"slot":5}),
            ]
        );
        // No price in the new inventory. The legacy field stays untouched.
        let out = player_summary(
            &json!({"items":[{"itemID":2003,"count":2,"slot":0,"price":50}]}),
            "RIFT",
            0,
            false,
        );
        assert_eq!(out["itemGold"], 100);
        assert_eq!(out["items"], json!([{"id":2003,"count":2,"slot":0}]));
    }

    #[test]
    fn player_items_invalid_entry_or_duplicate_slot_makes_whole_inventory_unknown() {
        let bad = [
            json!({"count":1,"slot":0}),
            json!({"itemID":"1","count":1,"slot":0}),
            json!({"itemID":1001.5,"count":1,"slot":0}),
            json!({"itemID":1001,"slot":0}),
            json!({"itemID":1001,"count":-1,"slot":0}),
            json!({"itemID":1001,"count":1.5,"slot":0}),
            json!({"itemID":1001,"count":1}),
            json!({"itemID":1001,"count":1,"slot":7}),
            json!({"itemID":1001,"count":1,"slot":-1}),
            json!({"itemID":-5,"count":1,"slot":1}),
            json!(null),
        ];
        for entry in bad {
            let p = json!({"items":[{"itemID":3865,"count":1,"slot":6}, entry.clone()]});
            assert_eq!(player_items(&p), None, "{entry}");
        }
        let dup = json!({"items":[{"itemID":1001,"count":1,"slot":2},{"itemID":3006,"count":1,"slot":2}]});
        assert_eq!(player_items(&dup), None);
        assert!(player_summary(&dup, "RIFT", 0, false)["items"].is_null());
    }

    #[test]
    fn player_items_id_zero_is_an_empty_slot_before_any_other_check() {
        // Only empty slots (even incomplete ones) mean a known empty inventory, not null.
        assert_eq!(player_items(&json!({"items":[{"itemID":0}]})), Some(vec![]));
        assert_eq!(
            player_items(&json!({"items":[{"itemID":0,"count":0,"slot":0},{"itemID":0,"slot":0}]})),
            Some(vec![])
        );
        // An empty slot does not occupy its slot, and it does not block a real item.
        let items = player_items(&json!({"items":[
            {"itemID":0,"count":1,"slot":2},
            {"itemID":3006,"count":1,"slot":2}
        ]}));
        assert_eq!(items, Some(vec![json!({"id":3006,"count":1,"slot":2})]));
        // A missing itemID stays an invalid entry. It is not guessed to be empty.
        assert_eq!(player_items(&json!({"items":[{"count":1,"slot":0}]})), None);
        assert!(
            player_summary(&json!({"items":[{"itemID":0}]}), "RIFT", 0, false)["items"]
                .as_array()
                .is_some_and(Vec::is_empty)
        );
    }

    #[test]
    fn active_player_marks_exactly_one_roster_entry_or_none() {
        let export = |data: &Value| -> Vec<bool> {
            let me = active_player(data);
            data["allPlayers"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let is_me = me.is_some_and(|me| std::ptr::eq(me, p));
                    player_summary(p, "RIFT", i, is_me)["isMe"]
                        .as_bool()
                        .unwrap()
                })
                .collect()
        };
        // Unique match. The same champion on another player selects nothing.
        let unique = json!({"activePlayer":{"riotId":"B#EUW"},"allPlayers":[
            {"riotId":"A#EUW","championName":"Jinx"},
            {"riotId":"B#EUW","championName":"Jinx"},
            {"riotId":"C#EUW","championName":"Jinx"}]});
        assert_eq!(export(&unique), vec![false, true, false]);
        // Duplicate names are ambiguous, so none match.
        let ambiguous = json!({"activePlayer":{"riotIdGameName":"Same"},"allPlayers":[
            {"riotIdGameName":"Same","team":"ORDER"},{"riotIdGameName":"Same","team":"CHAOS"}]});
        assert_eq!(export(&ambiguous), vec![false, false]);
        // A conflicting full Riot ID gives no match.
        let conflict = json!({"activePlayer":{"riotId":"X#1","summonerName":"X"},"allPlayers":[
            {"riotId":"X#2","summonerName":"X"}]});
        assert_eq!(export(&conflict), vec![false]);
        // A tagless name is unique.
        let tagless = json!({"activePlayer":{"summonerName":"Solo"},"allPlayers":[
            {"summonerName":"Other"},{"summonerName":"Solo"}]});
        assert_eq!(export(&tagless), vec![false, true]);
    }

    #[test]
    fn inhib_prefix_table_covers_all_team_lane_combinations_and_aram_aliases() {
        let table = [
            ("Inhib_TOrder_L2_P1_2669080337", ("ORDER", "top")),
            ("Inhib_TOrder_L1_P1_2786523670", ("ORDER", "mid")),
            ("Inhib_TOrder_L0_P1_2971077479", ("ORDER", "bot")),
            ("Inhib_TChaos_L2_P1_2351107073", ("CHAOS", "top")),
            ("Inhib_TChaos_L1_P1_1931666598", ("CHAOS", "mid")),
            ("Inhib_TChaos_L0_P1_2116220407", ("CHAOS", "bot")),
            // Any non-empty suffix is accepted under the prefix contract. There is no hash list.
            ("Inhib_TOrder_L2_P1_x", ("ORDER", "top")),
            ("Inhib_TChaos_L0_P1_abc_9", ("CHAOS", "bot")),
            // The ARAM aliases go through the same parser and map to mid.
            ("Inhib_TChaos_L1_P1_2432143522", ("CHAOS", "mid")),
            ("Inhib_TOrder_L1_P1_196971597", ("ORDER", "mid")),
        ];
        for (raw, want) in table {
            assert_eq!(parse_inhib_prefix(raw), Some(want), "{raw}");
            assert_eq!(parse_inhib_target(raw), Some(want), "{raw}");
            assert_eq!(parse_barracks(raw), None, "{raw}");
        }
    }

    #[test]
    fn inhib_prefix_rejects_everything_outside_the_prefix_contract() {
        for raw in [
            "",
            "Inhib_TOrder_L3_P1_1",
            "Inhib_TChaos_L3_P1_1",
            "Inhib_TOrder_L2_P2_1",
            "Inhib_TOrder_L2_P1_",
            "Inhib_TOrder_L2_P1",
            "Inhib_TNeutral_L1_P1_1",
            "Inhib_TOrder_L_P1_1",
            "Inhib_TOrder_L12_P1_1",
            "Inhib_TOrder_X1_P1_1",
            " Inhib_TOrder_L1_P1_1",
            "xInhib_TOrder_L1_P1_1",
            "inhib_torder_l1_p1_1",
            "Inhib_torder_L1_P1_1",
            "Inhib_TOrder_l1_P1_1",
            "Inhib_TOrder_L1_p1_1",
            "Inhib_Order_L1_P1_1",
            "Inhib_TOrder_L1__P1_1",
        ] {
            assert_eq!(parse_inhib_prefix(raw), None, "{raw}");
            assert_eq!(parse_inhib_target(raw), None, "{raw}");
        }
    }

    #[test]
    fn barracks_table_covers_all_team_lane_combinations_with_lcr_semantics() {
        let table = [
            ("Barracks_T1_L1", ("ORDER", "top")),
            ("Barracks_T1_C1", ("ORDER", "mid")),
            ("Barracks_T1_R1", ("ORDER", "bot")),
            ("Barracks_T2_L1", ("CHAOS", "top")),
            ("Barracks_T2_C1", ("CHAOS", "mid")),
            ("Barracks_T2_R1", ("CHAOS", "bot")),
            ("Barracks_T1_C0123456789", ("ORDER", "mid")),
        ];
        for (raw, want) in table {
            assert_eq!(parse_barracks(raw), Some(want), "{raw}");
            assert_eq!(parse_inhib_target(raw), Some(want), "{raw}");
            assert_eq!(parse_inhib_prefix(raw), None, "{raw}");
        }
    }

    #[test]
    fn barracks_rejects_everything_outside_the_regex_language() {
        for raw in [
            "",
            "Barracks_T3_L1",
            "Barracks_T0_L1",
            "Barracks_T1_X1",
            "Barracks_T1_C",
            "Barracks_T1_C1x",
            "Barracks_T1_C1 ",
            " Barracks_T1_C1",
            "xBarracks_T1_C1",
            "Barracks_T1_c1",
            "barracks_T1_C1",
            "Barracks_t1_C1",
            "Barracks_T1C1",
            "Barracks_T12_C1",
            "Barracks_T1__C1",
            "Barracks_T1_C1_2",
            "Barracks_T1_C١",
            "Barracks_T1_C-1",
        ] {
            assert_eq!(parse_barracks(raw), None, "{raw}");
            assert_eq!(parse_inhib_target(raw), None, "{raw}");
        }
    }

    #[test]
    fn inhib_kill_events_keep_raw_field_and_add_normalized_target() {
        let data = json!({"allPlayers":[{"riotId":"A#EUW","team":"ORDER"}],"events":{"Events":[
            {"EventID":1,"EventName":"InhibKilled","EventTime":100,"InhibKilled":"Inhib_TChaos_L2_P1_2351107073","KillerName":"A#EUW"},
            {"EventID":2,"EventName":"InhibKilled","EventTime":110,"InhibKilled":"Barracks_T1_C1","KillerName":"A#EUW"},
            {"EventID":3,"EventName":"InhibKilled","EventTime":120,"InhibKilled":"Inhib_TOrder_L1_P1_196971597"},
            {"EventID":4,"EventName":"InhibKilled","EventTime":130,"InhibKilled":"Mystery_Building"},
            {"EventID":5,"EventName":"InhibKilled","EventTime":140}
        ]}});
        let out = minimap_events(&data, 200.0);
        assert_eq!(out.len(), 5);
        assert_eq!(out[0]["inhib"], "Inhib_TChaos_L2_P1_2351107073");
        assert_eq!(
            (out[0]["inhibTeam"].clone(), out[0]["inhibLane"].clone()),
            (json!("CHAOS"), json!("top"))
        );
        // inhibTeam is the building's team, not the killer's team.
        assert_eq!(out[0]["killerTeam"], "ORDER");
        assert_eq!(
            (out[1]["inhibTeam"].clone(), out[1]["inhibLane"].clone()),
            (json!("ORDER"), json!("mid"))
        );
        assert_eq!(out[1]["inhib"], "Barracks_T1_C1");
        assert_eq!(
            (out[2]["inhibTeam"].clone(), out[2]["inhibLane"].clone()),
            (json!("ORDER"), json!("mid"))
        );
        // Unparsable kill targets stay backward compatible with null/null.
        assert_eq!(out[3]["inhib"], "Mystery_Building");
        assert!(out[3]["inhibTeam"].is_null() && out[3]["inhibLane"].is_null());
        assert_eq!(out[4]["inhib"], "");
        assert!(out[4]["inhibTeam"].is_null() && out[4]["inhibLane"].is_null());
    }

    #[test]
    fn inhib_respawn_events_require_own_parsable_target() {
        let data = json!({"allPlayers":[{"riotId":"A#EUW","team":"ORDER"}],"events":{"Events":[
            {"EventID":1,"EventName":"InhibKilled","EventTime":100,"InhibKilled":"Inhib_TChaos_L2_P1_2351107073"},
            {"EventID":2,"EventName":"InhibRespawned","EventTime":400,"InhibRespawned":"Inhib_TChaos_L2_P1_2351107073","KillerName":"A#EUW"},
            {"EventID":3,"EventName":"InhibRespawned","EventTime":401,"InhibRespawned":"Barracks_T2_R3"},
            {"EventID":4,"EventName":"InhibRespawned","EventTime":402,"InhibRespawned":"Inhib_TOrder_L1_P1_196971597"},
            {"EventID":5,"EventName":"InhibRespawned","EventTime":403},
            {"EventID":6,"EventName":"InhibRespawned","EventTime":404,"InhibRespawned":"Unknown_Thing"},
            {"EventID":7,"EventName":"InhibRespawned","EventTime":405,"InhibKilled":"Inhib_TChaos_L2_P1_2351107073"},
            {"EventID":8,"EventName":"InhibRespawned","EventTime":406,"InhibRespawned":""},
            {"EventID":9,"EventName":"InhibRespawned","EventTime":999,"InhibRespawned":"Inhib_TChaos_L2_P1_2351107073"},
            {"EventID":10,"EventName":"InhibRespawned","EventTime":-1,"InhibRespawned":"Inhib_TChaos_L2_P1_2351107073"},
            {"EventID":11,"EventName":"InhibRespawned","InhibRespawned":"Inhib_TChaos_L2_P1_2351107073"}
        ]}});
        let out = minimap_events(&data, 500.0);
        let ids: Vec<_> = out.iter().map(|e| e["id"].as_u64().unwrap()).collect();
        // Only kill 1 plus respawns 2, 3, and 4. There is no fallback to the killer's team, the
        // last destroyed inhibitor, or the InhibKilled field. The time bounds apply.
        assert_eq!(ids, vec![1, 2, 3, 4]);
        assert_eq!(out[1]["name"], "InhibRespawned");
        assert_eq!(out[1]["inhib"], "Inhib_TChaos_L2_P1_2351107073");
        assert_eq!(
            (out[1]["inhibTeam"].clone(), out[1]["inhibLane"].clone()),
            (json!("CHAOS"), json!("top"))
        );
        assert_eq!(out[1]["killerTeam"], "ORDER");
        assert_eq!(
            (out[2]["inhibTeam"].clone(), out[2]["inhibLane"].clone()),
            (json!("CHAOS"), json!("bot"))
        );
        assert_eq!(
            (out[3]["inhibTeam"].clone(), out[3]["inhibLane"].clone()),
            (json!("ORDER"), json!("mid"))
        );
    }

    #[test]
    fn dragon_and_baron_events_carry_null_normalized_inhib_fields() {
        let data = json!({"allPlayers":[],"events":{"Events":[
            {"EventID":1,"EventName":"DragonKill","EventTime":10,"DragonType":"Fire",
                "InhibKilled":"Inhib_TOrder_L1_P1_196971597","InhibRespawned":"Barracks_T1_C1"},
            {"EventID":2,"EventName":"BaronKill","EventTime":20}
        ]}});
        let out = minimap_events(&data, 30.0);
        assert_eq!(out.len(), 2);
        for event in &out {
            assert_eq!(event["inhib"], "");
            assert!(event["inhibTeam"].is_null() && event["inhibLane"].is_null());
        }
        assert_eq!(out[0]["dragon"], "Fire");
    }

    #[test]
    fn minimap_events_keep_the_ten_thousand_event_bound_with_inhib_events() {
        let events: Vec<Value> = (0..10_001)
            .map(|i| {
                json!({"EventID":i,"EventName":"InhibRespawned","EventTime":1,
                "InhibRespawned":"Barracks_T1_L1"})
            })
            .collect();
        let data = json!({"events":{"Events":events}});
        assert_eq!(minimap_events(&data, 5.0).len(), 10_000);
    }

    #[test]
    fn live_map_number_reads_native_shape_independent_of_map_id() {
        assert_eq!(live_map_number(&native_live_shape(1.0)), Some(12));
        for number in [11, 12, 30] {
            let mut data = native_live_shape(1.0);
            data["gameData"]["mapNumber"] = json!(number);
            data["gameData"]["mapId"] = json!(99);
            assert_eq!(live_map_number(&data), Some(number));
        }
        let mut data = native_live_shape(1.0);
        data["gameData"]["mapNumber"] = Value::Null;
        data["gameData"]["mapId"] = json!(11);
        assert_eq!(live_map_number(&data), None);
        data["gameData"]["mapNumber"] = json!("11");
        assert_eq!(live_map_number(&data), None);
        data["gameData"]
            .as_object_mut()
            .unwrap()
            .remove("mapNumber");
        assert_eq!(live_map_number(&data), None);
        assert_eq!(live_map_number(&json!({})), None);
        // Only mapId, no mapNumber: no fallback, not even to an integer mapId.
        assert_eq!(live_map_number(&json!({"gameData":{"mapId":12}})), None);
        assert_eq!(
            live_map_number(&json!({"gameData":{"mapId":11,"mapName":"Map11"}})),
            None
        );
    }

    // Schema of allgamedata.gameData as read on 2026-09-23. Synthetic test values only.
    // The live reply deliberately has NO queueId, gameId, or version.
    fn native_live_shape(time: f64) -> Value {
        json!({"gameData":{"gameMode":"KIWI","gameTime":time,"mapName":"Map12",
            "mapNumber":12,"mapTerrain":"Default"},
            "activePlayer":{"riotId":"fixture#TEST"},
            "allPlayers":[{"riotId":"fixture#TEST","championName":"Diana",
                "rawChampionName":"game_character_displayname_Diana","position":""}]})
    }

    fn bound_queue(id: i64, generation: u64) -> QueueModeState {
        QueueModeState {
            generation,
            mode: "KIWI".into(),
            queue_id: Some(3270),
            map_id: Some(12),
            game_id: Some(id),
            local_champion_id: Some(131),
            draft_transition: true,
            phase: "InProgress".into(),
            ..Default::default()
        }
    }

    #[test]
    fn native_shape_binds_actual_lcu_id_without_loading_or_variant_guess() {
        let data = native_live_shape(100.0);
        let queue = bound_queue(99, 7);
        let mut champs = HashMap::new();
        champs.insert(
            131,
            ChampInfo {
                slug: "Diana".into(),
                name: "Diana".into(),
                ..Default::default()
            },
        );
        let champion = champion_id(active_player(&data).unwrap(), &champs);
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        let binding = session.bind_lcu(&data, &queue, champion, true);
        let out = live_context_bound(&data, &queue, &LoadingState::default(), binding);
        assert_eq!(out["gameId"], 99);
        assert_eq!(out["queueId"], 3270);
        assert_eq!(out["mode"], "MAYHEM");
        assert!(out["modeVariant"].is_null());
        assert!(out["gamePatch"].is_null());
    }

    #[test]
    fn fresh_own_roster_can_bind_without_witnessing_draft() {
        let mut data = native_live_shape(100.0);
        data["gameData"]["gameMode"] = json!("CHERRY");
        data["gameData"]["mapNumber"] = json!(30);
        let queue = QueueModeState {
            mode: "CHERRY".into(),
            queue_id: Some(1740),
            map_id: Some(30),
            own_roster_proven: true,
            draft_transition: false,
            ..bound_queue(123, 7)
        };
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        let binding = session.bind_lcu(&data, &queue, Some(131), true);
        let out = live_context_bound(&data, &queue, &LoadingState::default(), binding);
        assert_eq!(out["gameId"], 123);
        assert_eq!(out["queueId"], 1740);
        assert_eq!(out["mode"], "ARENA");
        assert!(out["modeVariant"].is_null());
    }

    #[test]
    fn native_binding_rejects_missing_proof_and_explicit_conflicts() {
        let data = native_live_shape(100.0);
        for (label, queue, champion, connected) in [
            ("stale generation", bound_queue(99, 6), Some(131), true),
            ("no local identity", bound_queue(99, 7), None, true),
            (
                "different local champion",
                bound_queue(99, 7),
                Some(222),
                true,
            ),
            ("LCU disconnected", bound_queue(99, 7), Some(131), false),
            (
                "no actual game ID",
                QueueModeState {
                    game_id: None,
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
            (
                "no draft or roster proof",
                QueueModeState {
                    draft_transition: false,
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
            (
                "inactive phase",
                QueueModeState {
                    phase: "ChampSelect".into(),
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
            (
                "wrong map",
                QueueModeState {
                    map_id: Some(11),
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
        ] {
            let mut session = LiveSession::default();
            session.observe(100.0, None, 7);
            assert_eq!(
                session.bind_lcu(&data, &queue, champion, connected),
                None,
                "{label}"
            );
        }
        for (field, value) in [
            ("queueId", json!(450)),
            ("gameId", json!(100)),
            ("gameMode", json!("CHERRY")),
            ("mapId", json!(30)),
            ("mapNumber", json!(30)),
        ] {
            let mut conflicting = data.clone();
            conflicting["gameData"][field] = value;
            let mut session = LiveSession::default();
            session.observe(100.0, None, 7);
            assert_eq!(
                session.bind_lcu(&conflicting, &bound_queue(99, 7), Some(131), true),
                None,
                "{field}"
            );
        }
    }

    #[test]
    fn same_champion_new_generation_needs_live_boundary_and_retires_old_id() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(100.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            Some(99)
        );
        session.observe(101.0, None, 8);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(101.0),
                &bound_queue(99, 8),
                Some(131),
                true
            ),
            None
        );
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(101.0),
                &bound_queue(100, 8),
                Some(131),
                true
            ),
            None
        );
        session.observe(1.0, None, 8);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(1.0),
                &bound_queue(99, 8),
                Some(131),
                true
            ),
            None
        );
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(1.0),
                &bound_queue(100, 8),
                Some(131),
                true
            ),
            Some(100)
        );
    }

    #[test]
    fn clock_reset_and_disconnect_never_reuse_unproved_cached_identity() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(100.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            Some(99)
        );
        session.observe(1.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(1.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            None
        );
        session.observe_boundary(false);
        session.observe(2.0, None, 8);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(2.0),
                &bound_queue(99, 7),
                Some(131),
                false
            ),
            None
        );
        let reset = QueueModeState {
            generation: 8,
            ..Default::default()
        };
        let binding = session.bind_lcu(&native_live_shape(2.0), &reset, Some(131), true);
        assert!(live_context_bound(
            &native_live_shape(2.0),
            &reset,
            &LoadingState::default(),
            binding
        )["gameId"]
            .is_null());
    }

    #[test]
    fn reconnect_requires_fresh_roster_and_can_restore_the_same_actual_match() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(100.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            Some(99)
        );
        session.observe(101.0, None, 8);
        let mut reconnect = QueueModeState {
            draft_transition: false,
            phase: "Reconnect".into(),
            ..bound_queue(99, 8)
        };
        assert!(session
            .bind_lcu(&native_live_shape(101.0), &reconnect, Some(131), true)
            .is_none());
        reconnect.own_roster_proven = true;
        assert_eq!(
            session.bind_lcu(&native_live_shape(101.0), &reconnect, Some(131), true),
            Some(99)
        );
    }

    #[test]
    fn only_direct_variant_fields_survive_native_context_binding() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        let mut queue = bound_queue(99, 7);
        queue.mode_variant = Some("verified-fixture-variant".into());
        let data = native_live_shape(100.0);
        let binding = session.bind_lcu(&data, &queue, Some(131), true);
        assert_eq!(
            live_context_bound(&data, &queue, &LoadingState::default(), binding)["modeVariant"],
            "verified-fixture-variant"
        );
        assert!(live_context(&data, &queue, &LoadingState::default())["modeVariant"].is_null());
        let mut conflicting = data.clone();
        conflicting["gameData"]["modeVariant"] = json!("different-fixture-variant");
        assert!(session
            .bind_lcu(&conflicting, &queue, Some(131), true)
            .is_none());
    }

    #[test]
    fn live_evidence_resolves_modes_without_lcu_and_never_invents_ids() {
        for (raw, map, expected) in [
            ("KIWI", 12, "MAYHEM"),
            ("CHERRY", 30, "ARENA"),
            ("ARAM", 12, "ARAM"),
            ("CLASSIC", 11, "RIFT"),
            ("CLASSIC", 12, "UNKNOWN"),
            ("", 11, "UNKNOWN"),
        ] {
            let out = live_context(
                &json!({"gameData":{"gameMode":raw,"mapNumber":map}}),
                &QueueModeState::default(),
                &LoadingState::default(),
            );
            assert_eq!(out["mode"], expected);
            assert!(out["queueId"].is_null());
            assert!(out["gameId"].is_null());
            assert!(out["gamePatch"].is_null());
        }
        let unknown = live_context(
            &json!({"gameData":{"gameMode":"CLASSIC","mapNumber":11,"queueId":99999}}),
            &QueueModeState::default(),
            &LoadingState::default(),
        );
        assert_eq!(unknown["mode"], "UNKNOWN");
    }

    #[test]
    fn cached_queue_and_loading_require_the_same_actual_game_id() {
        let queue = QueueModeState {
            generation: 7,
            mode: "KIWI".into(),
            queue_id: Some(2400),
            map_id: Some(12),
            game_id: Some(99),
            game_patch: Some("16.18.1".into()),
            ..Default::default()
        };
        let loading = LoadingState {
            game_id: 99,
            map_id: Some(12),
            mode: Some("KIWI".into()),
            ..Default::default()
        };
        let same = live_context(
            &json!({"gameData":{"gameId":99,"gameMode":"ARAM"}}),
            &queue,
            &loading,
        );
        assert_eq!(same["mode"], "MAYHEM");
        assert_eq!(same["queueId"], 2400);
        assert_eq!(same["mapId"], 12);
        assert_eq!(same["gamePatch"], "16.18.1");
        for game_id in [Value::Null, json!(100)] {
            let other = live_context(
                &json!({"gameData":{"gameId":game_id,"gameMode":"ARAM"}}),
                &queue,
                &loading,
            );
            assert_eq!(other["mode"], "ARAM");
            assert!(other["queueId"].is_null());
            assert!(other["mapId"].is_null());
            assert!(other["gamePatch"].is_null());
        }
        let authoritative = live_context(
            &json!({"gameData":{"gameId":99,"gameMode":"ARAM",
            "queueId":450,"mapNumber":12,"gameVersion":"16.19.2"}}),
            &queue,
            &loading,
        );
        assert_eq!(authoritative["mode"], "ARAM");
        assert_eq!(authoritative["gamePatch"], "16.19.2");
        let conflicting = live_context(
            &json!({"gameData":{"gameId":99,"gameMode":"CLASSIC","mapNumber":11}}),
            &queue,
            &loading,
        );
        assert_eq!(conflicting["mode"], "UNKNOWN");
    }

    #[test]
    fn loading_fallback_is_session_bound_even_without_queue_context() {
        let loading = LoadingState {
            game_id: 123,
            map_id: Some(11),
            mode: Some("CLASSIC".into()),
            ..Default::default()
        };
        let matched = live_context(
            &json!({"gameData":{"gameId":123}}),
            &QueueModeState::default(),
            &loading,
        );
        assert_eq!(matched["mode"], "RIFT");
        assert!(matched["queueId"].is_null());
        let stale = live_context(
            &json!({"gameData":{"gameId":124}}),
            &QueueModeState::default(),
            &loading,
        );
        assert_eq!(stale["mode"], "UNKNOWN");
        assert!(stale["mapId"].is_null());
    }

    fn w2_context(raw: &Value) -> Value {
        let mut context = live_context(raw, &bound_queue(77, 1), &LoadingState::default());
        bind_raw_map(&mut context, raw);
        context
    }

    #[test]
    fn w2_raw_map_number_context_has_no_fallback() {
        let mut raw = native_live_shape(5.0);
        raw["gameData"]["gameId"] = json!(77);
        let context = w2_context(&raw);
        assert_eq!(context["mapNumber"], 12);
        assert_eq!(context["mapId"], 12);
        assert_eq!(context["mapTerrain"], "Default");

        // 11 and 12: raw Map11 stays 11, even when the LCU queue reports Map12.
        raw["gameData"]["mapNumber"] = json!(11);
        let context = w2_context(&raw);
        assert_eq!(context["mapNumber"], 11);
        assert_ne!(context["mapNumber"], 12);

        // Missing, null, string, or float: mapId may come from the queue, but mapNumber stays
        // null and so unlocks no Map12 capture.
        for value in [Value::Null, json!("12"), json!(12.5)] {
            raw["gameData"]["mapNumber"] = value;
            let context = w2_context(&raw);
            assert!(context["mapNumber"].is_null(), "{context}");
            assert_eq!(context["mapId"], 12);
        }
        raw["gameData"].as_object_mut().unwrap().remove("mapNumber");
        raw["gameData"]["mapId"] = json!(12);
        let context = w2_context(&raw);
        assert!(context["mapNumber"].is_null());
        assert_eq!(context["mapId"], 12);

        raw["gameData"]["mapTerrain"] = json!(7);
        assert!(w2_context(&raw)["mapTerrain"].is_null());
        raw["gameData"]["mapTerrain"] = json!("x".repeat(65));
        assert!(w2_context(&raw)["mapTerrain"].is_null());
    }

    #[test]
    fn w2_raw_map_binding_keeps_existing_context_fields() {
        let mut raw = native_live_shape(5.0);
        raw["gameData"]["gameId"] = json!(77);
        let mut context = live_context(&raw, &bound_queue(77, 1), &LoadingState::default());
        context["sessionKey"] = json!("live:3");
        context["overlayRevision"] = json!(4);
        context["hud"] = json!({"gameForeground":true});
        let before = context.clone();
        bind_raw_map(&mut context, &raw);
        for key in [
            "sessionKey",
            "gameId",
            "mapId",
            "gameMode",
            "queueId",
            "hud",
            "overlayRevision",
        ] {
            assert_eq!(context[key], before[key], "{key}");
        }
        assert_eq!(context["gameMode"], "KIWI");
        assert_eq!(context["queueId"], 3270);
    }

    #[tokio::test]
    async fn w2_relic_failure_resets_only_current_request() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        let mut request = LiveRequest::capture(&app);
        for failure in [LiveFailure::Unavailable, LiveFailure::Malformed] {
            assert_eq!(
                relic_failure_reset(&app, &request, failure),
                Some(crate::host::RelicReset::Invalidate("live_unavailable"))
            );
        }
        assert_eq!(
            relic_failure_reset(&app, &request, LiveFailure::InvalidClock),
            Some(crate::host::RelicReset::Invalidate("invalid_live_clock"))
        );
        request.relic_ticket = request.relic_ticket.wrapping_add(1);
        assert_eq!(
            relic_failure_reset(&app, &request, LiveFailure::Unavailable),
            None
        );
        let request = LiveRequest::capture(&app);
        state.queue_generation.store(1, Ordering::SeqCst);
        assert_eq!(
            relic_failure_reset(&app, &request, LiveFailure::Unavailable),
            None
        );
        state.queue_generation.store(0, Ordering::SeqCst);
        state.loading.lock_recover().generation = 1;
        assert_eq!(
            relic_failure_reset(&app, &request, LiveFailure::InvalidClock),
            None
        );
    }

    #[tokio::test]
    async fn w2_relic_failure_never_reports_game_end() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let request = LiveRequest::capture(&app);
        for failure in [
            LiveFailure::Unavailable,
            LiveFailure::Malformed,
            LiveFailure::InvalidClock,
        ] {
            assert!(!matches!(
                relic_failure_reset(&app, &request, failure),
                Some(crate::host::RelicReset::GameEnd)
            ));
        }
    }

    #[tokio::test]
    async fn reply_generation_rejects_reset_during_live_request() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        let request = LiveRequest::capture(&app);
        assert!(request.current_state(&app).is_some());
        state.queue_generation.store(1, Ordering::SeqCst);
        assert!(request.current_state(&app).is_none());
        // An inactive loading session can still describe the previous queue.
        let request = LiveRequest::capture(&app);
        assert!(request.current_state(&app).is_some());
        state.loading.lock_recover().generation = 1;
        assert!(request.current_state(&app).is_none());
    }

    #[tokio::test]
    async fn a_rebind_discards_late_errors_and_live_data_without_ending_the_game() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        let mut events = app.backend().events.subscribe();
        let mut poll = LivePoll {
            in_game: true,
            ..Default::default()
        };
        state.in_game.store(true, Ordering::Relaxed);
        assert!(!poll.end_failures.failed());
        let request = LiveRequest::capture(&app);
        state.loading.lock_recover().connection_revision += 1;
        for reply in [
            Err(LiveFailure::Unavailable),
            Err(LiveFailure::Malformed),
            Ok(json!({"gameData":{"gameTime":0}})),
            Ok(json!({"gameData":{"gameTime":45}})),
        ] {
            assert_eq!(poll.apply(&app, &request, reply), None);
        }
        assert!(state.in_game.load(Ordering::Relaxed));
        assert!(!poll.session.boundary_observed);
        assert!(poll.session.game_time.is_none());
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_rebind_inside_loading_delivery_stops_the_live_tick() {
        let (app, log) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        {
            let mut loading = state.loading.lock_recover();
            loading.active = true;
            loading.game_id = 99;
            loading.lifecycle = crate::state::LoadingLifecycle::Loading;
        }
        let rebound = app.clone();
        app.backend()
            .events
            .set_sink(move |event| {
                assert_ne!(event.name, EventName::Live);
                if event.name == EventName::LoadingScreen {
                    rebound
                        .backend()
                        .state
                        .loading
                        .lock_recover()
                        .connection_revision += 1;
                }
                Ok(())
            })
            .unwrap();
        let mut poll = LivePoll::default();
        let request = LiveRequest::capture(&app);
        let reply = json!({
            "gameData": {"gameId": 99, "gameTime": 2},
            "events": {"Events": [{"EventName": "GameStart", "EventTime": 0}]}
        });
        assert_eq!(poll.apply(&app, &request, Ok(reply)), None);
        assert!(state.game_started.load(Ordering::Acquire));
        assert!(!state.in_game.load(Ordering::Relaxed));
        assert!(!log
            .lock_recover()
            .iter()
            .any(|call| call == "reassert_and_check"));
    }

    #[tokio::test]
    async fn live_request_rejects_lcu_replacement_and_disconnect_before_rebind() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        let disconnected = LiveRequest::capture(&app);
        *state.current_lcu.lock_recover() = Some(Lcu {
            port: 1234,
            token: "first".into(),
        });
        assert!(disconnected.current_state(&app).is_none());
        let connected = LiveRequest::capture(&app);
        *state.current_lcu.lock_recover() = Some(Lcu {
            port: 1234,
            token: "second".into(),
        });
        assert!(connected.current_state(&app).is_none());
        *state.current_lcu.lock_recover() = None;
        assert!(connected.current_state(&app).is_none());
    }

    #[tokio::test]
    async fn current_bad_json_preserves_the_failure_streak_and_zero_clock_can_start_loading() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        {
            let mut loading = state.loading.lock_recover();
            loading.active = true;
            loading.game_id = 99;
            loading.lifecycle = crate::state::LoadingLifecycle::Loading;
        }
        let mut poll = LivePoll::default();
        let request = LiveRequest::capture(&app);
        assert_eq!(
            poll.apply(&app, &request, Err(LiveFailure::Unavailable)),
            Some(live_poll_backoff(1))
        );
        assert_eq!(
            poll.apply(&app, &request, Err(LiveFailure::Malformed)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(poll.idle_streak, 1);
        assert!(!state.game_started.load(Ordering::Acquire));
        let start = json!({
            "gameData": {"gameId": 99, "gameTime": 0},
            "events": {"Events": [{"EventName": "GameStart", "EventTime": 0}]}
        });
        assert_eq!(
            poll.apply(&app, &request, Ok(start)),
            Some(Duration::from_millis(250))
        );
        assert!(state.game_started.load(Ordering::Acquire));
        assert_eq!(state.loading.lock_recover().started_game_id, 99);
        assert!(!state.in_game.load(Ordering::Relaxed));
        assert!(!poll.end_failures.failed());
    }

    #[test]
    fn loadscreen_repeated_zero_clock_is_not_a_new_boundary() {
        let mut session = LiveSession::default();
        session.observe(0.0, Some(99), 1);
        let key = session.key();
        session.boundary_observed = false;
        session.observe(0.0, Some(99), 1);
        assert_eq!(session.key(), key);
        assert!(!session.boundary_observed);
        session.observe(42.0, Some(99), 1);
        session.observe(0.0, Some(99), 1);
        assert!(session.boundary_observed);
    }

    #[test]
    fn live_session_preserves_ticks_but_resets_on_new_game_or_queue() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 1);
        let first = session.key();
        session.observe(101.0, None, 1);
        assert_eq!(session.key(), first);
        session.observe(1.0, None, 1);
        assert_ne!(session.key(), first);
        session.observe(2.0, Some(99), 1);
        let identified = session.key();
        session.observe(3.0, Some(100), 1);
        assert_ne!(session.key(), identified);
        let before_queue_change = session.key();
        session.observe(4.0, Some(100), 2);
        assert_ne!(session.key(), before_queue_change);
    }

    #[test]
    fn champion_resolution_uses_exact_identity_and_rejects_ambiguous_names() {
        let data = json!({"activePlayer":{"riotId":"Same#A","riotIdGameName":"Same"},
            "allPlayers":[{"riotId":"Same#B","riotIdGameName":"Same","championId":222},
                {"riotId":"Same#A","riotIdGameName":"Same","rawChampionName":"game_character_displayname_Diana"}]});
        let mut champs = HashMap::new();
        champs.insert(
            131,
            ChampInfo {
                slug: "Diana".into(),
                name: "Diana".into(),
                ..Default::default()
            },
        );
        assert_eq!(
            champion_id(active_player(&data).unwrap(), &champs),
            Some(131)
        );
        assert!(active_player(
            &json!({"activePlayer":{"riotIdGameName":"Same"},"allPlayers":data["allPlayers"]})
        )
        .is_none());
        assert!(champion_id(&json!({"championName":"Unknown"}), &champs).is_none());
        champs.insert(
            9999,
            ChampInfo {
                name: "Diana".into(),
                ..Default::default()
            },
        );
        assert!(champion_id(&json!({"championName":"Diana"}), &champs).is_none());
        assert_eq!(champion_id(&json!({"championId":222}), &champs), Some(222));
    }
}
