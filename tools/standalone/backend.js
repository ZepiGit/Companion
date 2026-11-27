// Stands in for the Rust backend in the single-file build
// (scripts/build-standalone.mjs), the way tools/preview/mock-bootstrap.js does
// for the preview server. The wire shapes are the ones the Dioxus web build
// reads (`companion-ipc`), the seeds and the simulated game come from the
// checked-in preview oracle (crates/companion-core/tests/fixtures/
// preview-runtime.json), and profile/history answers come from the preview
// fixtures (tools/preview/fixtures.js). `?mode=classic|aram|arena` picks the
// game the page starts with.
//
// This file only ever runs in the standalone/preview artifact, never in the
// product (Mock-Client rules of CLAUDE.md, Verifikationsregel 4).
(function standaloneBackend() {
  "use strict";

  if (window.__TAURI__ || window.__TAURI_INTERNALS__) return;

  const params = new URLSearchParams(window.location.search);
  const mode = ["classic", "aram", "arena"].includes(String(params.get("mode")).toLowerCase())
    ? String(params.get("mode")).toLowerCase()
    : "classic";

  const runtime = window.__STANDALONE_RUNTIME__ || {};
  const catalog = window.__LOLCOMPANION_PREVIEW_FIXTURES__ || {};
  const itemTable = window.__STANDALONE_ITEMS__ || {};
  const staticMeta = runtime.staticMeta || { version: "16.18.1", champions: {}, runes: {}, spells: {}, runeTrees: [] };
  const version = staticMeta.version || "16.18.1";

  const listeners = new Map();
  const storage = new Map();
  const OVERLAY_KEY = "standaloneOverlayControl_v1";
  const MANIFEST_RECHECK_MS = 6 * 60 * 60 * 1000;

  let overlayControl = { enabled: true, revision: 0 };
  let jungleConfig = { enabled: false };
  let relicEnabled = false;
  let loadscreenLive = false;
  let loadscreenLiveOnly = false;

  // ---- events -------------------------------------------------------------

  function emit(event, payload) {
    const callbacks = listeners.get(event);
    if (!callbacks) return;
    for (const callback of [...callbacks]) callback({ event, payload, id: 0 });
  }

  async function listen(event, callback) {
    const callbacks = listeners.get(event) || new Set();
    callbacks.add(callback);
    listeners.set(event, callbacks);
    return () => callbacks.delete(callback);
  }

  // ---- the simulated game -------------------------------------------------

  // The three modes ride on three preview scenarios: classic shows the Jinx
  // game with its item diff, aram and arena reuse the Mayhem roster snapshot
  // with their own mode fields, so every tab has a running game to render.
  const MODE_SCENARIO = { classic: "ingame-jinx", aram: "ingame-aram-mayhem", arena: "ingame-aram-mayhem" };
  const MODE_FIELDS = {
    classic: {},
    aram: { mode: "ARAM", gameMode: "ARAM", queueId: 450, mapId: 12, mapNumber: 12, modeVariant: null, role: null, position: null, sessionKey: "standalone-aram-1" },
    arena: { mode: "ARENA", gameMode: "CHERRY", queueId: 1700, mapId: 30, mapNumber: 30, modeVariant: null, role: null, position: null, sessionKey: "standalone-arena-1" },
  };

  function scenario() {
    return runtime.scenarios?.[MODE_SCENARIO[mode]] || null;
  }

  function scenarioEvents() {
    const events = scenario()?.events || [];
    if (mode === "classic") return events;
    // A Mayhem snapshot carries the augment hub; ARAM and Arena only need the
    // game context, so they take the live event alone under their own mode.
    return events.filter(([name]) => name === "summoner" || name === "live")
      .map(([name, payload]) => name === "live" ? [name, { ...payload, ...MODE_FIELDS[mode] }] : [name, payload]);
  }

  // The profile/history commands answer from the preview fixtures, the same
  // data the preview mock hands out, so the standalone and the preview agree.
  function fixture(name, fallback) {
    return catalog[name] === undefined ? fallback : catalog[name];
  }

  let replayScheduled = false;
  let ticker = null;

  function emitScenario() {
    for (const [name, payload] of scenarioEvents()) emit(name, payload);
  }

  function scheduleReplay() {
    if (replayScheduled) return;
    replayScheduled = true;
    window.setTimeout(() => {
      emitScenario();
      window.setTimeout(() => {
        emitScenario();
        replayScheduled = false;
        startTicker();
      }, 250);
    }, 0);
  }

  // The live tab repaints on a moving clock and a growing purse; the snapshot
  // of the replay stays the base, so a reload always starts the same game.
  function startTicker() {
    if (ticker || mode === "classic") return;
    const base = scenarioEvents().find(([name]) => name === "live")?.[1];
    if (!base) return;
    let gold = base.gold;
    let gameTime = base.gameTime;
    ticker = window.setInterval(() => {
      gold += 25;
      gameTime += 1;
      emit("live", { ...base, gold, gameTime });
    }, 1000);
  }

  // ---- command answers ----------------------------------------------------

  function manifestFields() {
    return { manifestVersion: version, manifestStale: false, manifestRecheckAfterMs: MANIFEST_RECHECK_MS };
  }

  function recommendation(championId, position) {
    const own = [{ championId, position }];
    return {
      championId,
      position,
      patch: version,
      primary: {
        runes: { primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011] },
        spells: [4, 14],
        items: [6653, 3020, 3089, 3135, 4645],
        skillOrder: ["Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W"],
        runeNames: [],
      },
      sample: { games: 1200, wins: 620 },
      picks: own,
    };
  }

  function relicSnapshot() {
    return {
      schemaVersion: 1,
      enabled: relicEnabled,
      revision: relicEnabled ? 1 : 0,
      matchSessionId: null,
      observedAtUnixMs: Date.now(),
      state: "idle",
      nearbyAllies: 0,
      respawnAtUnixMs: null,
      cooldownEndsAtUnixMs: null,
      charges: 0,
    };
  }

  function jungleSnapshot(generation) {
    return {
      schemaVersion: 1,
      enabled: !!jungleConfig.enabled,
      revision: jungleConfig.revision || 0,
      generation: generation || 0,
      config: jungleConfig.enabled ? jungleConfig : null,
      status: jungleConfig.enabled ? "waiting_game" : "disabled",
      observedAtUnixMs: Date.now(),
      freshnessAgeMs: null,
      camps: [],
      calibration: null,
    };
  }

  const handlers = {
    // App storage: the same map-and-write-queue contract as storage.rs.
    storage_initialize: () => Object.fromEntries(storage),
    storage_set: (args) => { storage.set(String(args.key), String(args.value)); return null; },
    storage_remove: (args) => { storage.delete(String(args.key)); return null; },
    export_settings: () => JSON.stringify({
      version: 1,
      exportedAt: Date.now(),
      keys: Object.fromEntries(storage),
    }, null, 2),
    import_settings: (args) => {
      const parsed = JSON.parse(String(args.jsonStr || "{}"));
      const keys = parsed.keys || {};
      if (args.mode === "replace") storage.clear();
      for (const [key, value] of Object.entries(keys)) storage.set(String(key), String(value));
      return { imported: Object.keys(keys).length, mode: args.mode };
    },

    // Catalogs. The static meta is the preview oracle's (173 champions, the
    // rune boards and the spell index); the item table is the checked-in
    // Data Dragon capture the preview serves as a fixture.
    get_data_dragon_version: () => manifestFields(),
    get_static_meta: (args) => args?.withStatus === true
      ? { ...staticMeta, ...manifestFields() }
      : staticMeta,
    get_item_db: (args) => args?.withStatus === true
      ? { items: itemTable, version, ...manifestFields(), evidenceComplete: true, evidenceRecheckAfterMs: MANIFEST_RECHECK_MS }
      : itemTable,
    get_image: () => "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",

    // Profile, history and collection.
    get_profile: () => fixture("ownProfile", null),
    get_profile_for: () => null,
    get_profile_stats: () => fixture("profileStats", null),
    get_rank_history: (args) => String(args?.queue || "").toLowerCase().includes("flex")
      ? []
      : fixture("rankHistorySolo", []),
    get_season_ranks: () => fixture("seasonRanks", []),
    get_match_history: () => [],
    get_match_details: () => null,
    get_match_detail: (args) => fixture("matchDetail", null)?.gameId === args?.gameId
      ? fixture("matchDetail", null) : null,
    get_match_timeline: (args) => fixture("matchTimeline", null)?.gameId === args?.gameId
      ? fixture("matchTimeline", null) : null,
    get_match_v5_timeline: (args) => fixture("matchTimelineV5", null)?.gameId === args?.gameId
      ? fixture("matchTimelineV5", null).timeline : null,
    search_summoner: () => null,
    sync_match_history: () => ({ synced: 0 }),
    riot_backfill: () => ({ synced: 0, total: 0, stoppedAt: 0 }),
    get_collection: () => fixture("collection", {}),
    get_collection_asset: () => "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",

    // Recommendations, tiers and the draft.
    fetch_recommendations: (args) => recommendation(args?.championId ?? 103, args?.position ?? "MID"),
    fetch_synergies: (args) => ({
      position: args?.position,
      synergies: [],
      favored: [
        { championId: 86, position: args?.position, winRate: 0.552, games: 8420 },
        { championId: 64, position: args?.position, winRate: 0.541, games: 7350 },
      ],
      counters: [
        { championId: 55, position: args?.position, winRate: 0.461, games: 9140 },
        { championId: 51, position: args?.position, winRate: 0.468, games: 8060 },
      ],
      matchups: [
        { championId: 86, position: args?.position, winRate: 0.552, games: 8420 },
        { championId: 55, position: args?.position, winRate: 0.461, games: 9140 },
        { championId: 117, position: args?.position, winRate: 0.503, games: 4110 },
      ],
    }),
    fetch_champion_trends: (args) => ({
      status: "unavailable",
      reason: "standalone-no-trend-series",
      mode: ["ARAM", "MAYHEM", "ARENA"].includes(args?.position) ? args.position : "RIFT",
      position: args?.position,
      patch: null,
      winRate: [],
      pickRate: [],
      banRate: [],
      gameLength: [],
    }),
    fetch_tier_list: (args) => ({
      source: "Standalone",
      queue: args?.queue || "SR",
      position: args?.role || "MID",
      patch: version,
      champions: [
        { championId: 103, tier: "S", winRate: 0.534, pickRate: 0.121, games: 8200, rank: 1 },
        { championId: 157, tier: "S", winRate: 0.521, pickRate: 0.098, games: 6100, rank: 2 },
        { championId: 222, tier: "A", winRate: 0.512, pickRate: 0.184, games: 12000, rank: 4 },
        { championId: 51, tier: "A", winRate: 0.508, pickRate: 0.142, games: 9000, rank: 5 },
        { championId: 55, tier: "B", winRate: 0.497, pickRate: 0.061, games: 4300, rank: 12 },
        { championId: 64, tier: "B", winRate: 0.491, pickRate: 0.055, games: 3800, rank: 14 },
        { championId: 86, tier: "C", winRate: 0.478, pickRate: 0.04, games: 2100, rank: 22 },
        { championId: 15, tier: "C", winRate: 0.472, pickRate: 0.033, games: 1800, rank: 25 },
        { championId: 40, tier: "D", winRate: 0.451, pickRate: 0.021, games: 900, rank: 40 },
      ],
    }),
    fetch_probuilds: (args) => ({
      championId: args?.championId ?? 103,
      position: args?.position,
      matches: ["Faker", "Chovy", "Zeka", "Knight", "Caps", "Humanoid"].map((name, index) => ({
        name,
        team: ["T1", "GEN", "HLE", "BLG", "G2", "FNC"][index],
        league: "LCK",
        win: index % 3 !== 2,
        kills: 2 + (index % 5),
        deaths: 1 + (index % 4),
        assists: 4 + (index % 9),
        opponentChampionId: [222, 103, 84, 55, 157, 238][index],
        finalBuild: [6653, 3020, 3089, 3135, 4645, 3157, 3041],
        runes: { primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011] },
        spells: [4, 14],
        itemPath: [1052, 3020, 6653, 3089],
        skillOrder: ["Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W"],
        timestamp: Date.now() - (index + 1) * 3 * 86400000,
      })),
    }),
    get_draft_intel: (args) => ({
      heuristic: true,
      ally: { engage: 1, frontline: 1, peel: 0, scaling: 2, burst: 1, physical: 3, magic: 0, hybrid: 0, known: 3, unknown: 0 },
      enemy: { engage: 1, frontline: 1, peel: 1, scaling: 1, burst: 1, physical: 2, magic: 1, hybrid: 0, known: 3, unknown: 0 },
      matchups: (Array.isArray(args?.enemyIds) ? args.enemyIds : []).map((championId) => {
        const id = Number(championId);
        const early = id === 157 ? 1 : id === 51 ? -1 : 0;
        const late = id === 157 ? 0 : id === 51 ? -1 : 0;
        return {
          championId: id,
          name: null,
          verdict: early + late > 0 ? "FAVORED" : early + late < 0 ? "UNFAVORED" : "EVEN",
          early,
          late,
        };
      }),
      warnings: [],
    }),
    get_pick_suggestions: () => ({
      suggestions: [
        { championId: 103, name: "Ahri", score: 0.61, ownWinRate: 0.6, ownGames: 20, ownWins: 12, metaWinRate: 0.55, heuristic: "FAVORED" },
        { championId: 222, name: "Jinx", score: 0.52, ownWinRate: 0.52, ownGames: 25, ownWins: 13, metaWinRate: 0.51, heuristic: "EVEN" },
        { championId: 40, name: "Janna", score: 0.44, ownGames: 2, ownWins: 1, heuristic: "UNFAVORED" },
      ],
      enemyKnown: true,
      poolSize: 12,
    }),

    // Augments (the Mayhem/Arena hub).
    get_mayhem_tiers: () => ({ aram: [], arena: [] }),
    fetch_mayhem_augments: (args) => ({
      source: "standalone",
      mode: "aram-mayhem",
      championId: args?.championId ?? 0,
      slug: args?.slug || "ahri",
      augments: [
        { id: 2001, name: "Prismatic Sample", tier: "S", icon: "", description: "Standalone sample augment.", topChampions: [] },
        { id: 2002, name: "Gold Sample", tier: "A", icon: "", description: null, topChampions: [] },
      ],
    }),
    fetch_champion_augment_tiers: (args) => ({
      metadataSchema: 3,
      sourcePopulation: "champion-mode",
      sourceVariant: null,
      applicability: "base-only",
      source: "standalone",
      mode: args?.mode || "arena",
      championId: args?.championId ?? 0,
      scope: "champion-base-only",
      sourcePatch: version,
      status: "available",
      modeVariant: null,
      sourceUrl: null,
      sourceGeneratedAtUnixSeconds: Math.floor(Date.now() / 1000),
      retrievedAtUnixSeconds: Math.floor(Date.now() / 1000),
      evaluatedAtUnixSeconds: Math.floor(Date.now() / 1000),
      ttlSeconds: 3600,
      sourceMaxAgeSeconds: 172800,
      scale: ["S", "A", "B", "C", "D"],
      dataVersion: "standalone-champion-augments-v1",
      augments: [
        { id: 2001, name: "Prismatic Sample", tier: "S", tierId: 1, pickRate: null, icon: "" },
        { id: 2002, name: "Gold Sample", tier: "A", tierId: 2, pickRate: null, icon: "" },
      ],
    }),
    get_augment_selection_snapshot: () => ({
      schemaVersion: 1,
      generation: 0,
      revision: 0,
      matchSessionId: null,
      offerId: null,
      offerRevision: 0,
      ratingRevision: 0,
      mode: null,
      queueId: null,
      modeVariant: null,
      championId: null,
      championName: null,
      gamePatch: null,
      phase: "idle",
      dialogVisibility: "unknown",
      observationSequence: 0,
      freshnessAgeMs: null,
      visibilityAgeMs: null,
      identityAgeMs: null,
      evidenceTtlMs: 1200,
      gameForeground: false,
      gameMinimized: false,
      choices: [],
      geometry: null,
      uncertaintyReason: null,
    }),
    set_augment_overlay_enabled: () => null,

    // Overlay control and the load screen.
    get_overlay_control: () => ({ ...overlayControl }),
    set_overlay_control: (args) => {
      if (overlayControl.enabled !== !!args.enabled) {
        overlayControl = { enabled: !!args.enabled, revision: overlayControl.revision + 1 };
        emit("overlay-control", { ...overlayControl });
        if (!overlayControl.enabled) emit("move-mode", { on: false });
      }
      return { ...overlayControl };
    },
    set_overlay_move_mode: (args) => { emit("move-mode", { on: !!args.enable }); return null; },
    preview_overlay: () => null,
    set_monitored_keys: () => null,
    publish_native_overlay_minimap: () => null,
    get_loadscreen_enabled: () => true,
    set_loadscreen_enabled: () => null,
    get_loadscreen_live_enabled: () => loadscreenLive,
    set_loadscreen_live_enabled: (args) => {
      loadscreenLive = !!args.enable;
      if (!loadscreenLive) loadscreenLiveOnly = false;
      return null;
    },
    get_loadscreen_live_only_enabled: () => loadscreenLive && loadscreenLiveOnly,
    set_loadscreen_live_only_enabled: (args) => {
      if (args?.enable && !loadscreenLive) throw new Error("Enable the Live page first");
      loadscreenLiveOnly = !!args.enable;
      return null;
    },

    // Tracker snapshots: enough state for the panels to draw their off/idle look.
    get_relic_timers_snapshot: () => relicSnapshot(),
    set_relic_tracker_enabled: (args) => {
      if (typeof args?.enabled !== "boolean") throw new Error("Invalid relic tracker state");
      const value = JSON.stringify({ enabled: args.enabled });
      storage.set("relicTracker_v1", value);
      emit("app-storage-changed", { key: "relicTracker_v1", value, sourceId: "backend" });
      relicEnabled = args.enabled;
      emit("relic-timers", relicSnapshot());
      return relicSnapshot();
    },
    get_jungle_tracker_snapshot: () => jungleSnapshot(0),
    set_jungle_tracker_config: (args) => {
      jungleConfig = { ...(args?.config || {}), revision: (jungleConfig.revision || 0) + 1 };
      emit("jungle-tracker", jungleSnapshot(jungleConfig.revision));
      return jungleSnapshot(jungleConfig.revision);
    },
    detect_jungle_tracker_calibration: () => { throw new Error("Jungle tracker is disabled"); },
    get_jungle_route: (args) => {
      const key = args?.championKey;
      if (typeof key !== "string") throw new Error("invalid args `championKey`");
      const side = args?.side;
      if (side !== "blue" && side !== "red") throw new Error("invalid args `side`");
      const known = runtime.jungleRoutes?.[key]?.[side];
      return known ? JSON.parse(JSON.stringify(known)) : { status: "unavailable", source: "standalone", fetchedAtUnixMs: null, steps: [] };
    },

    // Game configuration (Vanguard-relevant, opt-in): the standalone never
    // touches a game, so every read says "default" and every write is a no-op.
    check_game_config: () => false,
    get_game_window_mode: () => 2,
    set_borderless_windowed: () => false,
    restore_game_config: () => null,
    import_runes: () => null,
    import_spells: () => null,

    // App and updates.
    check_update: () => null,
    open_release: () => null,

    // The replay hook: the app asks for it after the loading-screen listener
    // is registered, which is when the simulated game may start.
    replay_runtime_snapshot: () => { scheduleReplay(); return null; },
  };

  async function invoke(command, args) {
    const handler = handlers[command];
    if (!handler) throw new Error(`[Standalone] Unhandled invoke command: ${command}`);
    return handler(args || {});
  }

  // ---- the boot seeds -----------------------------------------------------

  // The scenario's storage seeds are what the preview plays in before boot;
  // onboarding is marked done so the demo starts on the tabs, not on the sheet.
  for (const [key, value] of Object.entries(scenario()?.storage || {})) storage.set(key, String(value));
  storage.set("onboarded_v1", "1");
  if (!storage.has("locale_v1")) storage.set("locale_v1", "en_US");
  try {
    const saved = JSON.parse(localStorage.getItem(OVERLAY_KEY));
    if (saved && typeof saved.enabled === "boolean" && Number.isSafeInteger(saved.revision)) {
      overlayControl = saved;
    }
  } catch { /* Unreadable storage keeps the overlay on. */ }

  window.__TAURI__ = {
    core: { invoke },
    event: { listen, emit },
    window: {
      getCurrentWindow() {
        return {
          innerPosition: async () => ({ x: 0, y: 0 }),
          scaleFactor: async () => window.devicePixelRatio || 1,
          minimize: async () => {},
          toggleMaximize: async () => {},
          isMaximized: async () => false,
          close: async () => {},
        };
      },
    },
  };

  // Test hook of the standalone page: the same shape the preview exposes, so a
  // spec can drive the simulation without the query string.
  window.standaloneRuntime = Object.freeze({
    mode,
    invoke,
    emit,
    scenarios: Object.keys(runtime.scenarios || {}),
  });
})();
