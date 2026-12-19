(function defineLoLCompanionPreviewFixtures() {
  "use strict";

  function zeptarusIdentity() {
    return ["summoner", {
      puuid: "preview-local-zeptarus",
      gameName: "Zeptarus",
      tagLine: "EUW",
      level: 180,
      profileIconId: 5062,
    }];
  }

  // Normalizes only the declared preview roles. Makes no claim about real matches.
  function fixtureRole(position) {
    return ({ TOP: "TOP", JUNGLE: "JUNGLE", MID: "MID", MIDDLE: "MID",
      ADC: "ADC", BOTTOM: "ADC", SUPPORT: "SUPPORT", UTILITY: "SUPPORT" })[String(position || "").toUpperCase()] || null;
  }

  // Allies follow the myTeam shape the backend emits ({ championId, name, puuid }); the lobby scout loads one profile per puuid.
  function championSelect(championId, name, position, enemies, allies = []) {
    const mode = ["ARAM", "MAYHEM", "ARENA"].includes(position) ? position : "RIFT";
    const context = {
      RIFT: { gameMode: "CLASSIC", queueId: 420, mapId: 11 },
      ARAM: { gameMode: "ARAM", queueId: 450, mapId: 12 },
      MAYHEM: { gameMode: "KIWI", queueId: 2400, mapId: 12 },
      ARENA: { gameMode: "CHERRY", queueId: 1700, mapId: 30 },
    }[mode];
    const role = mode === "RIFT" ? fixtureRole(position) : null;
    const player = { championId, name, mode, ...context, role, position: role };
    return [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ChampSelect" }],
      ["champ-select", {
        ...player,
        enemies: enemies.map((enemy) => ({ championId: enemy.championId, name: enemy.name })),
        // Enemy lanes as the backend emits them from theirTeam[].assignedPosition. Null without a draft lane.
        enemyPositions: enemies.map((enemy) => ({
          championId: enemy.championId,
          name: enemy.name,
          position: mode === "RIFT" ? fixtureRole(enemy.position) : null,
        })),
        allies,
      }],
    ];
  }

  // Raw spell keys, as in summonerSpells.*.rawDisplayName of the Live Client API.
  function rawSpell(name) { return `GeneratedTip_SummonerSpell_Summoner${name}_DisplayName`; }

  // Synthetic ten-player roster (5 ORDER, 5 CHAOS) in the ActiveLiveSnapshot.players
  // shape (Rust: companion-backend/src/live_client.rs player_summary). Deterministic, with
  // no real profiles. The own inventory mirrors `items`; other inventories are synthetic.
  // itemGold is its own value and is never computed from items.
  const LIVE_ROLES = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];
  const LIVE_ROSTER = Object.freeze({
    ORDER: Object.freeze([
      ["PreviewAlly1#EUW", "Garen"], ["PreviewAlly2#EUW", "LeeSin"], ["PreviewAlly3#EUW", "Ahri"],
      ["PreviewAlly4#EUW", "Ezreal"], ["PreviewAlly5#EUW", "Janna"],
    ]),
    CHAOS: Object.freeze([
      ["PreviewEnemy1#EUW", "Jax"], ["PreviewEnemy2#EUW", "Hecarim"], ["PreviewEnemy3#EUW", "Yasuo"],
      ["PreviewEnemy4#EUW", "Caitlyn"], ["PreviewEnemy5#EUW", "Lulu"],
    ]),
  });

  function liveRoster({ champion, items, gameTime, rift, meRole, spells, mySpells }) {
    const level = Math.max(1, Math.min(18, Math.floor(gameTime / 60)));
    // Own slot follows the passed role; index 2 (MID) when the role is unknown.
    const meIndex = LIVE_ROLES.includes(meRole) ? LIVE_ROLES.indexOf(meRole) : 2;
    // Only IDs from the preview catalog (crates/companion-core/tests/fixtures/items-preview-16.18.1.json),
    // so the item comparison shows full totals instead of "incomplete".
    const baseItems = [1001, 3006, 6653, 3020];
    return ["ORDER", "CHAOS"].flatMap((team, teamIndex) => LIVE_ROSTER[team].map(([name, slug], slot) => {
      const index = teamIndex * 5 + slot;
      const me = team === "ORDER" && slot === meIndex;
      const inventory = me
        ? items.map((id, itemSlot) => ({ id, count: 1, slot: itemSlot }))
        : [
            ...baseItems.slice(0, 1 + (index % 4)).map((id, itemSlot) => ({ id, count: 1, slot: itemSlot })),
            // Stackable catalog item (count > 1); potions and trinkets are missing from the catalog.
            ...(index % 5 === 4 ? [{ id: 1036, count: 2, slot: 5 }] : []),
          ];
      return {
        champion: me ? champion : slug,
        team,
        position: rift ? LIVE_ROLES[slot] : null,
        level: me ? level : Math.max(1, level - (index % 3)),
        respawn: 0,
        itemGold: Math.round(gameTime * 2.5) + index * 150,
        key: me ? "Zeptarus#EUW" : name,
        isMe: me,
        championKey: me ? champion : slug,
        kills: me ? Math.floor(gameTime / 120) : index % 4,
        deaths: me ? Math.floor(gameTime / 180) : (index + 1) % 3,
        assists: me ? Math.floor(gameTime / 90) : index % 5,
        wardScore: Math.round((index + 1) * 3.5 * 10) / 10 + Math.floor(gameTime / 120),
        spells: me ? [...mySpells] : [...spells],
        items: inventory,
      };
    }));
  }

  // Ability ranks (Q/W/E/R) plausible for the champion level; R unlocks at 6/11/16.
  function liveAbilities(level) {
    const r = Math.min(3, Math.floor(level / 5));
    let rest = Math.max(0, level - r);
    const out = { Q: 0, W: 0, E: 0, R: r };
    for (let i = 0; rest > 0 && i < 15; i += 1) {
      const key = ["Q", "W", "E"][i % 3];
      if (out[key] < 5) { out[key] += 1; rest -= 1; }
    }
    return { ...out, level };
  }

  // Events in the shape minimap_events (live_client.rs) emits:
  // {id,name,time,dragon,inhib,killerTeam,inhibTeam,inhibLane}. Dragon and baron
  // carry inhib "" and null/null. inhibTeam is the building's team, not the killer:
  // Barracks_T1_C1 is ORDER/mid. All times are <= gameTime.
  function minimapEvent(id, name, time, dragon, inhib, killerTeam, inhibTeam, inhibLane) {
    return { id, name, time, dragon, inhib, killerTeam, inhibTeam, inhibLane };
  }

  function liveEvents(gameTime) {
    return [
      minimapEvent(1, "DragonKill", Math.max(0, gameTime - 140), "Infernal", "", "ORDER", null, null),
      minimapEvent(2, "BaronKill", Math.max(0, gameTime - 120), "", "", "CHAOS", null, null),
      minimapEvent(3, "InhibKilled", Math.max(0, gameTime - 60), "", "Barracks_T1_C1", "CHAOS", "ORDER", "mid"),
    ];
  }

  // One live shape, matching Rust, for all active preview scenarios. Generic scenarios are
  // explicit rift fixtures. Other modes pass `options` (mode/gameMode/queueId/mapId/gameId/spells),
  // so the roster, positions, own spells and mapNumber (independent of mapId) follow along.
  function livePayload(championId, champion, gold, items, gameTime, options = {}) {
    const o = {
      mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, mapNumber: undefined,
      gameId: null, sessionKey: "preview-live-1", role: null, position: null, meRole: "MID",
      mySpells: [rawSpell("Flash"), rawSpell("Dot")], spells: [rawSpell("Flash"), rawSpell("Heal")],
      ...options,
    };
    const level = Math.floor(gameTime / 60);
    return {
      inGame: true,
      mode: o.mode, gameMode: o.gameMode, queueId: o.queueId, mapId: o.mapId,
      // gameData.mapNumber of the Live Client API; may differ from mapId.
      mapNumber: o.mapNumber === undefined ? o.mapId : o.mapNumber,
      mapTerrain: null, gameId: o.gameId, gamePatch: null, modeVariant: null, contextGeneration: 1,
      sessionKey: o.sessionKey,
      role: o.role, position: o.position,
      championId,
      champion,
      level,
      kills: Math.floor(gameTime / 120),
      deaths: Math.floor(gameTime / 180),
      assists: Math.floor(gameTime / 90),
      gold,
      items,
      inventory: items.map((id) => ({ id, count: 1 })),
      team: "ORDER",
      gameTime,
      players: o.skipRoster ? [] : liveRoster({ champion, items, gameTime, rift: o.mode === "RIFT", meRole: o.meRole, spells: o.spells, mySpells: o.mySpells }).map(player => {
        if (o.mode === "ARAM" || o.mode === "MAYHEM") {
          player.damageToChampions = o.estimateOnly ? null : (player.team === "ORDER"
            ? { physical: 1200, magic: 700, true: 100 }
            : { physical: 400, magic: 1400, true: 200 });
          player.damageEstimate = player.team === "ORDER"
            ? { physical: 1200, magic: 700, true: 100, sourcePatch: "16.24.1", games: 1000, healed: 0, damageTaken: 1000, selfMitigated: 0, cc: 0 }
            : { physical: 400, magic: 1400, true: 200, sourcePatch: "16.24.1", games: 1000, healed: 0, damageTaken: 1000, selfMitigated: 0, cc: 0 };
        }
        return player;
      }),
      // Scenarios with overlay screenshots keep `[]` on purpose, so their base images stay unchanged.
      events: o.events ? liveEvents(gameTime) : [],
      timerHistoryComplete: false,
      abilities: liveAbilities(level),
      observedAtUnixMs: null,
      evidenceBinding: null,
      hud: null,
      // Fixture-roundtrip fields of ActiveLiveSnapshot (companion-ipc payloads.rs);
      // the backend emit does not carry them today.
      summonerSpells: [4, 32],
      runes: [8112, 8126, 8137, 8135, 8009, 9104, 5005, 5008, 5011],
    };
  }

  // Arena champion control value from the recorded source (9.59 %), kept as a 0..1 fraction.
  const ARENA_PICK_RATE = 0.09594457988939763;

  // Shared always-hold entry and Ahri seed, reused by every seed that carries them.
  const HOLD_ALWAYS = Object.freeze({ mode: "always", key: "Tab" });
  const AHRI_SEED = Object.freeze({ championId: 103, champion: "Ahri", items: [6653, 3020, 3089] });

  // Preview data only. Makes no claim about real offers or ratings.
  // Three cards with performance base labels; rarity and win rate play no role.
  function augmentSelectionSnapshot(revision = 3, stage = "visible", mode = "arena", generation = 1) {
    const variant = "standard";
    // tierId is the literal source-row fixture per card (Blitz 1..5), never derived from the label.
    const card = (slot, x, key, name, tier, tierId, scope = "champion") => ({
      slot, key, rawSourceKey: null, localizedName: name, rarity: null, actionKind: "unknown",
      currentLevel: null, offeredLevel: null,
      cardRectPx: { x, y: 180, width: 323, height: 530 }, identityConfidence: key ? 1 : 0,
      // As in the producer, pick rate (0..1) only exists for the arena champion population;
      // Mayhem and general scopes are a real null.
      rating: tier ? { metadataSchema: 3, status: "available", label: tier,
        tierId, pickRate: mode === "arena" && scope === "champion" ? ARENA_PICK_RATE : null,
        scale: "S/A/B/C/D", provider: "blitz.gg",
        sourcePopulation: scope === "champion" ? "champion-mode" : "mode",
        championId: scope === "champion" ? 103 : null, mode, modeVariant: null, sourceVariant: null,
        sourcePatch: "16.20", region: null, scope, applicability: "base-only",
        sourceUrl: "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/" + (mode === "arena" ? "arena" : "aram_mayhem") + (scope === "champion" ? "_champion?champion_id=103" : "_augments"),
        dataVersion: "preview-augment-fixture-v3", sourceGeneratedAtUnixSeconds: Math.floor(Date.now() / 1000) - 300,
        retrievedAtUnixSeconds: Math.floor(Date.now() / 1000), evaluatedAtUnixSeconds: Math.floor(Date.now() / 1000), ttlSeconds: 3600, sourceMaxAgeSeconds: 172800 } : null,
    });
    const snapshot = {
      schemaVersion: 1, generation, revision, matchSessionId: (mode === "arena" ? 900021 : 900022) + ":103", offerId: generation + ":1",
      offerRevision: 1, ratingRevision: 2, mode, queueId: mode === "arena" ? 1700 : 2400, modeVariant: variant,
      championId: 103, championName: "Ahri", gamePatch: null, phase: "pending_visible",
      dialogVisibility: "visible", observationSequence: revision, freshnessAgeMs: 0,
      visibilityAgeMs: 0, identityAgeMs: 0, evidenceTtlMs: 1200, gameForeground: true,
      gameMinimized: false,
      geometry: { captureWidthPx: 1920, captureHeightPx: 1080,
        gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 },
        coordinateSpace: "capture_px", scaleMilli: 1000 },
      choices: [
        card(0, 444, "preview-first", "Preview first augment", "S", 1),
        card(1, 797, "preview-second", "Preview second augment", "B", 3, "mode"),
        card(2, 1154, "preview-third", "Preview third augment", "A", 2),
      ],
      uncertaintyReason: null,
    };
    if (["reroll", "hidden", "reopened"].includes(stage)) {
      snapshot.choices[0] = card(0, 444, "preview-rerolled", "Preview rerolled augment",
        stage === "reopened" ? "C" : null, stage === "reopened" ? 4 : null);
      snapshot.offerRevision = 3;
      snapshot.ratingRevision = stage === "reopened" ? 4 : 3;
    }
    if (stage === "hidden") {
      snapshot.phase = "pending_hidden";
      snapshot.dialogVisibility = "unknown";
      snapshot.geometry = null;
      snapshot.choices.forEach(choice => { choice.cardRectPx = null; });
      snapshot.freshnessAgeMs = snapshot.visibilityAgeMs = snapshot.identityAgeMs = 5000;
      snapshot.uncertaintyReason = "cards_not_visible";
    }
    if (stage === "resolved") {
      snapshot.phase = "resolved"; snapshot.dialogVisibility = "unknown";
      snapshot.choices = []; snapshot.geometry = null; snapshot.offerId = null;
      snapshot.uncertaintyReason = "preview_confirmed_pick";
    }
    if (stage === "late") {
      // A new round follows the backend's cards-not-visible hide with a new offer id.
      snapshot.offerId = generation + ":6";
      snapshot.offerRevision = 6;
    }
    return snapshot;
  }

  // Mayhem is KIWI/2400, never regular ARAM; no rift role or rune leftovers.
  function liveMayhemPayload() {
    return {
      ...livePayload(103, "Ahri", 900, [], 360, {
        mode: "MAYHEM", gameMode: "KIWI", queueId: 2400, mapId: 12, mapNumber: 12,
        gameId: 900022, sessionKey: "preview-mayhem-1",
      }),
      runes: [],
    };
  }

  // Loading-screen players in the session envelope (LifecycleBackend contract,
  // LoadingPlayer in companion-ipc/src/payloads.rs): flat entries with team/slot/self.
  // slot is 0..4 WITHIN each team; the array follows exact LCU order (team 1, then team 2).
  // recentResults appears only when match history returned data. Players 4 and 9 simulate
  // slow lookups, so their field is missing rather than invented.
  function loadingPlayers({ stats = true } = {}) {
    const roster = [
      { championId: 86, name: "TopLaner", mainRole: "TOP", tier: "PLATINUM", division: "I", lp: 88, masteryPoints: 320_000, masteryLevel: 7 },
      { championId: 64, name: "JungleMain", mainRole: "JUNGLE", tier: "DIAMOND", division: "II", lp: 45, masteryPoints: 450_000, masteryLevel: 7 },
      { championId: 103, name: "Zeptarus#EUW", mainRole: "MIDDLE", tier: "PLATINUM", division: "IV", lp: 73, masteryPoints: 197_800, masteryLevel: 6, self: true },
      { championId: 222, name: "AdcPlayer", mainRole: "BOTTOM", tier: "EMERALD", division: "III", lp: 22, masteryPoints: 280_000, masteryLevel: 7 },
      { championId: 40, name: "SupMain", mainRole: "UTILITY", tier: "GOLD", division: "I", lp: 55, masteryPoints: 150_000, masteryLevel: 6 },
      { championId: 24, name: "JaxPlayer", mainRole: "TOP", tier: "PLATINUM", division: "II", lp: 65, masteryPoints: 210_000, masteryLevel: 7 },
      { championId: 120, name: "HecarimJungle", mainRole: "JUNGLE", tier: "PLATINUM", division: "III", lp: 30, masteryPoints: 120_000, masteryLevel: 6 },
      { championId: 238, name: "ZedMain", mainRole: "MIDDLE", tier: "DIAMOND", division: "IV", lp: 12, masteryPoints: 890_000, masteryLevel: 7 },
      { championId: 51, name: "CaitlynOne", mainRole: "BOTTOM", tier: "EMERALD", division: "I", lp: 90, masteryPoints: 180_000, masteryLevel: 6 },
      { championId: 89, name: "LeonaSup", mainRole: "UTILITY", tier: "GOLD", division: "II", lp: 34, masteryPoints: 95_000, masteryLevel: 5 },
    ];
    return roster.map((base, index) => {
      const player = {
        team: index < 5 ? 1 : 2,
        slot: index % 5,
        self: !!base.self,
        bot: false,
        championId: base.championId,
        name: base.name,
      };
      if (!stats) return player;
      const slowRecent = index === 4 || index === 9;
      player.tier = base.tier;
      player.division = base.division;
      player.lp = base.lp;
      player.wins = 60 + index * 3;
      player.losses = 40 + index * 2;
      player.prevTier = "GOLD";
      player.masteryPoints = base.masteryPoints;
      player.masteryLevel = base.masteryLevel;
      player.mainRole = base.mainRole;
      player.recentGames = 10;
      // recentWinRate matches the five recentResults entries below
      // (even indexes: W L W L W = 3/5; odd: 2/5).
      player.recentWinRate = index % 2 ? 0.4 : 0.6;
      player.champGames = 40 + index * 5;
      player.champWins = 22 + index * 3;
      player.champLosses = player.champGames - player.champWins;
      player.champKda = { k: 4.5 + (index % 4), d: 3 + (index % 3), a: 6 + (index % 5) };
      if (!slowRecent) {
        player.recentResults = Array.from({ length: 5 }, (_, j) => ({
          win: (index + j) % 2 === 0,
          championId: (index + j) % 3 === 0 ? base.championId : null,
        }));
      }
      return player;
    });
  }

  // Full envelope as loadscreen_manager::payload builds it. Replaying the same
  // snapshot changes neither generation nor revision.
  function loadingEnvelope(revision, players) {
    return { active: true, generation: 1, revision, lifecycle: "loading", presentation: "visible",
      reason: null, mode: "CLASSIC", mapId: 11, players };
  }

  // Full draft state (DraftUI contract): myTeam and theirTeam as flat cell arrays
  // (championId:null means honestly unknown), timer {phase,isFinished,adjustedTimeLeftInPhase,timeInPhase},
  // actions verbatim from the LCU session, and bans per team. Legacy top-level fields
  // (championId/name/position/enemies/enemyPositions/allies) stay alongside, so older renderers still work.
  function draftActivePayload() {
    const roles = LIVE_ROLES;
    const ally = (cellId, over = {}) => ({
      cellId,
      slot: cellId,
      championId: null,
      championPickIntent: null,
      championIdHovered: null,
      spell1Id: null,
      spell2Id: null,
      assignedPosition: roles[cellId],
      selectedPosition: null,
      name: null,
      isLocal: false,
      ...over,
    });
    // Enemies: the LCU hides spells and hover in the draft, so those fields are omitted entirely.
    const enemy = (cellId, over = {}) => ({
      cellId,
      slot: cellId - 5,
      championId: null,
      assignedPosition: roles[cellId - 5],
      selectedPosition: null,
      name: null,
      isLocal: false,
      ...over,
    });
    const myTeam = [
      ally(0, { championId: 86, spell1Id: 4, spell2Id: 14, selectedPosition: "TOP", name: "TopLaner", puuid: "preview-ally-garen" }),
      ally(1, { championId: 64, spell1Id: 4, spell2Id: 11, selectedPosition: "JUNGLE", name: "JungleMain", puuid: "preview-ally-leesin" }),
      ally(2, {
        puuid: "preview-own-puuid", championId: 103, championPickIntent: 84, championIdHovered: 84,
        spell1Id: 4, spell2Id: 12, selectedPosition: "MID", name: "Zeptarus", isLocal: true,
      }),
      ally(3, { championId: 222, spell1Id: 4, spell2Id: 7, selectedPosition: "ADC", name: "AdcPlayer" }),
      ally(4, { selectedPosition: "SUPPORT", name: "SupMain" }),
    ];
    const theirTeam = [
      enemy(5, { championId: 157, selectedPosition: "TOP", name: "YasuoOpp" }),
      enemy(6, { name: "EnemyJungle" }),
      enemy(7, { championId: 238, selectedPosition: "MID", name: "ZedMain" }),
      enemy(8, { name: "EnemyBot" }),
      enemy(9, { name: "EnemySup" }),
    ];
    return {
      seq: 7,
      active: true,
      myTeamCell: 2,
      benchEnabled: false,
      mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, role: "MID",
      timer: { phase: "BAN_PICK", isFinished: false, adjustedTimeLeftInPhase: 22000, timeInPhase: 5000 },
      // Legacy context kept in parallel (LifecycleBackend keeps it).
      championId: 103,
      name: "Ahri",
      position: "MID",
      enemies: [{ championId: 238, name: "Zed" }],
      enemyPositions: [{ championId: 238, name: "Zed", position: "MID" }],
      allies: [
        { championId: 86, name: "Garen", puuid: "preview-ally-garen" },
        { championId: 64, name: "Lee Sin", puuid: "preview-ally-leesin" },
        { championId: 103, name: "Ahri", puuid: "preview-own-puuid" },
        { championId: 222, name: "Jinx" },
      ],
      myTeam,
      theirTeam,
      bans: { myTeamBans: [55], theirTeamBans: [412, 89] },
      actions: [
        { type: "pick", actorCellId: 2, championId: 103, completed: true, isInProgress: false, id: 41 },
        { type: "pick", actorCellId: 0, championId: 86, completed: true, isInProgress: false, id: 42 },
        { type: "pick", actorCellId: 1, championId: 64, completed: true, isInProgress: false, id: 43 },
        { type: "pick", actorCellId: 3, championId: 222, completed: true, isInProgress: false, id: 44 },
        { type: "pick", actorCellId: 5, championId: 157, completed: true, isInProgress: false, id: 45 },
        { type: "pick", actorCellId: 7, championId: 238, completed: true, isInProgress: false, id: 46 },
        { type: "pick", actorCellId: 8, championId: null, completed: false, isInProgress: true, id: 47 },
        { type: "ban", actorCellId: 4, championId: 55, completed: true, isInProgress: false, id: 48 },
      ],
    };
  }

  // Draft session at the very start: nothing picked, no bans, timer in the ban phase.
  // Enemy names stay null until picks or LCU data reveal them.
  function draftEmptyPayload() {
    const roles = LIVE_ROLES;
    const cell = (cellId, name) => ({
      cellId,
      slot: cellId % 5,
      championId: null,
      championPickIntent: null,
      championIdHovered: null,
      spell1Id: null,
      spell2Id: null,
      assignedPosition: roles[cellId % 5],
      selectedPosition: null,
      name,
      isLocal: cellId === 2,
    });
    return {
      seq: 8,
      active: true,
      myTeamCell: 2,
      benchEnabled: false,
      mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, role: "MID",
      timer: { phase: "PLANNING", isFinished: false, adjustedTimeLeftInPhase: 15000, timeInPhase: 0 },
      championId: 0,
      name: null,
      position: "MID",
      enemies: [],
      enemyPositions: [],
      allies: [],
      myTeam: [0, 1, 2, 3, 4].map((i) => cell(i, ["TopLaner", "JungleMain", "Zeptarus", "AdcPlayer", "SupMain"][i])),
      theirTeam: [5, 6, 7, 8, 9].map((i) => cell(i, null)),
      bans: { myTeamBans: [], theirTeamBans: [] },
      actions: [],
    };
  }

  // Full foreign profile for fixture identities (ProfileExperience contract): same shape as
  // get_profile, with ranked solo and flex, mastery, and matches. Only for known fixture puuids;
  // unknown ones stay null.
  // The two preview rune pages shared by the foreign and own profile fixtures.
  const PREVIEW_RUNE_PAGES = [
    { keystone: 8005, primary: [8005, 8009, 9104, 8014], secondary: [8126, 8137], primaryStyle: 8000, secondaryStyle: 8100, shards: [5008, 5010, 5011] },
    { keystone: 8112, primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], primaryStyle: 8100, secondaryStyle: 8000, shards: [5005, 5001, 5013] },
  ];

  function foreignProfileFixture(puuid, gameName, tagLine, profileIconId, level, solo, flex, champs) {
    const runePages = PREVIEW_RUNE_PAGES;
    const matches = champs.slice(0, 3).map((championId, i) => ({
      gameId: 8_500_000 + i,
      championId,
      queueId: 420,
      gameMode: "CLASSIC",
      win: i % 2 === 0,
      kills: 5 + i,
      deaths: 3 + (i % 2),
      assists: 6 + i * 2,
      level: 15,
      cs: 180 - i * 10,
      gold: 12_400 - i * 500,
      damageDealt: 22_000 - i * 900,
      durationSec: 1_800,
      createdAt: 1_750_000_000_000 - i * 7_200_000,
      items: [1055, 3006, 3031],
      spells: [4, 7],
      position: "BOTTOM",
      runes: runePages[i % runePages.length],
    }));
    return {
      puuid,
      gameName,
      tagLine,
      level,
      profileIconId,
      ranked: { solo, flex },
      mastery: champs.map((championId, i) => ({ championId, level: 7 - i, points: 250_000 - i * 50_000 })),
      matches,
    };
  }

  function foreignProfilesFixture() {
    return {
      "preview-ally-thresh": foreignProfileFixture("preview-ally-thresh", "Thresh", "EUW", 28, 132,
        { tier: "GOLD", division: "II", lp: 41, wins: 66, losses: 54 },
        { tier: "SILVER", division: "I", lp: 18, wins: 21, losses: 19 }, [412, 89, 40]),
      "preview-nebula": foreignProfileFixture("preview-nebula", "Nebula", "EUW", 29, 156,
        { tier: "DIAMOND", division: "IV", lp: 25, wins: 142, losses: 128 },
        { tier: "EMERALD", division: "III", lp: 47, wins: 61, losses: 55 }, [222, 51, 15]),
    };
  }

  // Storage seeds for the saved-profile scenario: exactly the ProfileExperience keys
  // (crates/companion-app/src/profile/), covering own identity, favorites, and profile cache with a
  // fixed cachedAt (snapshots must not depend on Date.now()), plus LRU.
  function savedProfileStorageFixture() {
    const cachedAt = 1_750_050_000_000;
    const profiles = foreignProfilesFixture();
    const nebula = profiles["preview-nebula"];
    const thresh = profiles["preview-ally-thresh"];
    const accountRow = (profile, minutesAgo) => JSON.stringify({
      puuid: profile.puuid,
      gameName: profile.gameName,
      tagLine: profile.tagLine,
      profileIconId: profile.profileIconId,
      lastSeenAt: cachedAt - minutesAgo * 60_000,
      cachedAt,
    });
    return {
      "profile_own_account_v1": JSON.stringify({
        puuid: "preview-own-puuid",
        gameName: "Zeptarus",
        tagLine: "EUW",
        profileIconId: 4568,
        level: 215,
      }),
      "profile_favorites_v1": JSON.stringify([
        { puuid: "preview-nebula", gameName: "Nebula", tagLine: "EUW", profileIconId: 29 },
        { puuid: "preview-ally-thresh", gameName: "Thresh", tagLine: "EUW", profileIconId: 28 },
      ]),
      "profile_cache_v1_preview-own-puuid": JSON.stringify({ ...ownProfileFixture(), cachedAt }),
      "profile_cache_v1_preview-nebula": JSON.stringify({ ...nebula, cachedAt }),
      "profile_cache_v1_preview-ally-thresh": JSON.stringify({ ...thresh, cachedAt }),
      "profile_recent_accounts_v1": JSON.stringify([
        JSON.parse(accountRow(nebula, 30)),
        JSON.parse(accountRow(thresh, 95)),
      ]),
    };
  }

  // 25 deterministic tier entries (real Data Dragon IDs, all in the mock-bootstrap.js preview
  // catalog). Drives the top-20 expand behavior: 20 visible, the rest only after "show all".
  // Baseline scenarios keep their 9-entry list; mock-bootstrap switches per scenario.
  function tierListTop20Fixture() {
    const rows = [
      [103, "S"], [222, "S"], [157, "S"], [51, "S"], [238, "S"],
      [64, "A"], [86, "A"], [55, "A"], [40, "A"], [89, "A"],
      [15, "A"], [412, "B"], [117, "B"], [111, "B"], [24, "B"],
      [81, "B"], [84, "C"], [22, "C"], [31, "C"], [120, "C"],
      [59, "C"], [266, "D"], [10, "D"], [143, "D"], [254, "D"],
    ];
    return {
      source: "Preview",
      queue: "SR",
      position: "ALL",
      patch: "16.17.1",
      champions: rows.map(([championId, tier], i) => ({
        championId,
        tier,
        winRate: Math.round((0.56 - i * 0.005) * 1000) / 1000,
        pickRate: Math.round((0.18 - i * 0.006) * 1000) / 1000,
        games: 12_000 - i * 380,
        rank: i + 1,
      })),
    };
  }

  // Enemy jungler (preview): plain data, no real observations.
  // The mock builds snapshots at runtime (freshness depends on the clock) with this
  // builder. variant picks the display state; everything else is an override.
  const JUNGLE_GEOMETRY = Object.freeze({
    gameClientRectPx: Object.freeze({ x: 0, y: 0, width: 1920, height: 1080 }),
    minimapRectPx: Object.freeze({ x: 1520, y: 680, width: 380, height: 380 }),
  });
  const JUNGLE_CELLS = Object.freeze([
    { x: 0.62, y: 0.38, p: 0.34 }, { x: 0.58, y: 0.44, p: 0.22 }, { x: 0.7, y: 0.3, p: 0.14 },
    { x: 0.5, y: 0.5, p: 0.1 }, { x: 0.36, y: 0.62, p: 0.08 }, { x: 0.28, y: 0.7, p: 0.06 },
    { x: 0.8, y: 0.2, p: 0.04 }, { x: 0.45, y: 0.3, p: 0.02 },
  ]);
  function jungleSnapshot({ variant = "tracking", config, revision = 1, nowMs = Date.now(), gameTime = 900, sightingAtS = null, sightingReason = "appeared", sessionKey = "preview-jungle-1" } = {}) {
    const cfg = { enabled: true, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15, ...(config || {}) };
    const statusByVariant = { disabled: "disabled", waiting_game: "waiting_game", unsupported: "unsupported", needs_calibration: "needs_calibration", loading_icons: "loading_icons", unavailable: "unavailable" };
    const status = !cfg.enabled ? "disabled" : statusByVariant[variant] || "tracking";
    const live = status !== "disabled" && status !== "waiting_game" && status !== "unavailable";
    const tracking = status === "tracking";
    const early = variant === "early";
    const t = early ? 60 : gameTime;
    const base = { champion: "Hecarim", championId: 120, isDead: false, respawnSeconds: null, location: null, region: null, lastKnownLocation: null, miaDuration: 0, isMia: false, lastSeenAtGameTime: null };
    const junglers = {
      tracking: { ...base, lastKnownLocation: "Blue Raptors", miaDuration: 20, isMia: true, lastSeenAtGameTime: t - 20 },
      early: { ...base },
      spotted: { ...base, location: "Dragon Pit", region: "river", lastKnownLocation: "Dragon Pit", lastSeenAtGameTime: t },
      mia: { ...base, lastKnownLocation: "Red Krugs", miaDuration: 62, isMia: true, lastSeenAtGameTime: t - 62 },
      fading: { ...base, lastKnownLocation: "Top River", miaDuration: 8, lastSeenAtGameTime: t - 8 },
      dead: { ...base, isDead: true, respawnSeconds: 31.2, lastKnownLocation: "Red Gromp" },
    };
    const shown = junglers[variant] ? variant : "tracking";
    const probability = !tracking ? null : {
      type: "jungler_probability", champion: "Hecarim",
      cells: variant === "dead" ? [] : JUNGLE_CELLS.map((cell) => ({ ...cell })),
      unseen_s: variant === "spotted" ? 0 : 6, spread: 0.12, is_dead: variant === "dead",
      respawn_in_s: variant === "dead" ? 31.2 : null, game_time: t, timestamp: nowMs / 1000,
    };
    const sighting = !live || sightingAtS == null ? null : {
      type: "jungler_sighting", champion: "Hecarim", location: "Dragon Pit", region: "river",
      unseen_s: 18, game_time: Math.max(0, t - Math.max(0, nowMs / 1000 - sightingAtS)), timestamp: sightingAtS, reason: sightingReason,
    };
    return {
      schemaVersion: 1, revision, sessionKey: status === "disabled" || status === "waiting_game" ? null : sessionKey,
      gameTime: live ? t : null, status,
      reason: status === "unavailable" ? "Preview: screen capture unavailable" : status === "needs_calibration" ? "Preview: no minimap frame saved for this HUD layout" : null,
      config: cfg, observedAtUnixMs: nowMs,
      geometry: tracking ? { gameClientRectPx: { ...JUNGLE_GEOMETRY.gameClientRectPx }, minimapRectPx: { ...JUNGLE_GEOMETRY.minimapRectPx } } : null,
      jungler: live ? { ...junglers[shown] } : null,
      probability, sighting,
    };
  }
  const jungleProposal = Object.freeze({
    layoutKey: "11:Default:1920:1080:1000:1000:0",
    rect: Object.freeze({ x: 1520, y: 680, width: 380, height: 380 }),
    confidence: 0.91,
  });

  // Default heal relic snapshot, as RelicTimersSnapshot::default (off, revision 0), in the
  // exact RelicTimersSnapshot shape with no extra fields. It is synthetic and claims nothing
  // about real screen recognition (WGC); JS specs drive later states through
  // previewRuntime.emit / relic.set.
  function w2RelicDefault() {
    const relics = ["heal:1", "heal:2", "heal:3", "heal:4"].map((id) => ({ id, state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null }));
    return { schemaVersion: 1, sessionKey: null, revision: 0, status: "off", reason: null, relics, observedAtUnixMs: null };
  }
  // get_jungle_route answers keyed exactly by championKey and side (Rust camelCase shape).
  // Steps are the public Blitz junglePaths example.
  // fetchedAtUnixMs is an explicitly SYNTHETIC fixture time, not proof of a run, patch, or
  // freshness. The mock makes no real HTTP request.
  const JUNGLE_ROUTE_FETCHED_AT_UNIX_MS = 1792108800000;
  const jungleRouteResponse = (steps) => Object.freeze({
    status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs: JUNGLE_ROUTE_FETCHED_AT_UNIX_MS,
    steps: Object.freeze(steps.map(([campId, expectedTime]) => Object.freeze({ campId, expectedTime }))),
  });
  const jungleRouteResponses = Object.freeze({
    LeeSin: Object.freeze({
      blue: jungleRouteResponse([[4, 105], [3, 119], [13, 152]]),
      red: jungleRouteResponse([[10, 105], [9, 119], [14, 152]]),
    }),
  });
  const w2 = Object.freeze({
    ARENA_PICK_RATE,
    relicDefault: w2RelicDefault,
  });

  // Caitlyn's Arena picks in the backend's `arenaBuild` shape (display order, pick rate
  // 0..1), modelled on a recorded blitz.gg Arena build page. Preview data for the Builds
  // tab and the live Arena board only; it makes no claim about a current patch.
  const arenaItem = (id, name, tier, pickRate) => Object.freeze({
    id, name, tier, pickRate, icon: `https://blitz-cdn.blitz.gg/blitz/lol/item/${id}.webp`,
  });
  const arenaAugment = (id, name, tier, pickRate, file) => Object.freeze({
    id, name, tier, pickRate, icon: `https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/${file}_large.webp`,
  });
  const arenaBuildCaitlyn = Object.freeze({
    prismatics: Object.freeze([
      arenaItem(443069, "Hamstringer", "A", 0.293051),
      arenaItem(443060, "Sword of the Divine", "A", 0.16646),
      arenaItem(220012, "Shardblade", "A", 0.069715),
      arenaItem(447106, "Dragonheart", "A", 0.033074),
      arenaItem(447120, "Diamond-Tipped Spear", "B", 0.228104),
      arenaItem(446671, "Galeforce", "B", 0.214927),
      arenaItem(443090, "Reaper's Toll", "B", 0.20464),
      arenaItem(443055, "Fulmination", "B", 0.113977),
      arenaItem(443054, "Darksteel Talons", "B", 0.044112),
      arenaItem(443081, "Hexbolt Companion", "C", 0.106544),
      arenaItem(447101, "Gambler's Blade", "D", 0.053497),
    ]),
    common: Object.freeze([
      arenaItem(223026, "Guardian Angel", "S", 0.039944),
      arenaItem(223036, "Lord Dominik's Regards", "A", 0.336262),
      arenaItem(223072, "Bloodthirster", "A", 0.162781),
      arenaItem(223033, "Mortal Reminder", "A", 0.160641),
      arenaItem(223153, "Blade of The Ruined King", "A", 0.151556),
      arenaItem(223124, "Guinsoo's Rageblade", "A", 0.032661),
      arenaItem(223031, "Infinity Edge", "B", 0.726283),
      arenaItem(226676, "The Collector", "B", 0.348688),
      arenaItem(222523, "Hexoptics C44", "B", 0.145625),
      arenaItem(226672, "Kraken Slayer", "B", 0.115891),
      arenaItem(223094, "Rapid Firecannon", "B", 0.091151),
      arenaItem(223085, "Runaan's Hurricane", "B", 0.066862),
      arenaItem(226673, "Immortal Shieldbow", "B", 0.049705),
      arenaItem(223032, "Yun Tal Wildarrows", "B", 0.048617),
      arenaItem(223095, "Stormrazor", "B", 0.041784),
      arenaItem(223046, "Phantom Dancer", "B", 0.035177),
    ]),
    starting: Object.freeze([
      arenaItem(223006, "Berserker's Greaves", "D", 0.529789),
    ]),
    augments: Object.freeze([
      arenaAugment(225, "Dual Wield", "S", 0.26283, "dualwield"),
      arenaAugment(220, "Fan the Hammer", "S", 0.197545, "fanthehammer"),
      arenaAugment(115, "Scopiest Weapons", "S", 0.182265, "scopiestweapons"),
      arenaAugment(81, "Tap Dancer", "S", 0.138229, "tapdancer"),
      arenaAugment(79, "Symphony of War", "S", 0.107069, "symphonyofwar"),
      arenaAugment(195, "Giant Slayer", "S", 0.081879, "giantslayer"),
      arenaAugment(86, "Trueshot Prodigy", "S", 0.055787, "trueshotprodigy"),
      arenaAugment(323, "Cerberus", "S", 0.053384, "cerberus"),
      arenaAugment(134, "Draw Your Sword", "S", 0.046589, "drawyoursword"),
      arenaAugment(1328, "Critical Rhythm", "S", 0.312798, "criticalrhythm"),
      arenaAugment(52, "Lightning Strikes", "S", 0.171228, "lightningstrikes"),
      arenaAugment(36, "Firebrand", "S", 0.109922, "firebrand"),
      arenaAugment(107, "Twice Thrice", "S", 0.093554, "twicethrice"),
      arenaAugment(336, "Aim for the Head", "S", 0.062244, "aim_for_the_head"),
      arenaAugment(74, "Shrink Ray", "S", 0.057777, "shrinkray"),
      arenaAugment(238, "Transmute: Prismatic", "S", 0.042985, "transmuteprismatic"),
      arenaAugment(22, "Deft", "S", 0.181439, "deft"),
      arenaAugment(1320, "Upgrade Collector", "S", 0.12325, "upgradecollector"),
      arenaAugment(206, "escAPADe", "S", 0.079851, "escapade"),
      arenaAugment(87, "Typhoon", "S", 0.076022, "typhoon"),
      arenaAugment(51, "Light 'em Up!", "S", 0.074483, "lightemup"),
      arenaAugment(138, "Goredrink", "S", 0.046064, "goredrink"),
      arenaAugment(1325, "Glass Cannon", "A", 0.032286, "glasscannon"),
      arenaAugment(234, "Gamba Anvil", "A", 0.030784, "thiefsgloves"),
      arenaAugment(2010, "Double Tap", "A", 0.024552, "dualwield"),
      arenaAugment(217, "Deathtouch", "A", 0.036228, "deathtouch"),
      arenaAugment(38, "From Beginning to End", "A", 0.035439, "frombeginningtoend"),
      arenaAugment(77, "Soul Siphon", "A", 0.032774, "soulsiphon"),
      arenaAugment(92, "Vulnerability", "A", 0.032323, "vulnerability"),
      arenaAugment(47, "It's Critical", "A", 0.03176, "itscritical"),
      arenaAugment(1322, "Get Excited!", "A", 0.025153, "getexcited"),
      arenaAugment(344, "Energetic", "A", 0.04032, "energetic"),
      arenaAugment(305, "Leg Day", "A", 0.033074, "legday"),
      arenaAugment(69, "Repulsor", "A", 0.032474, "repulsor"),
      arenaAugment(322, "Augmented Power", "A", 0.024177, "augmented_power"),
      arenaAugment(324, "Bravest of the Brave", "B", 0.022638, "bravestofthebrave"),
    ]),
  });

  // A small sample of Ahri's Arena page for the live offer scenario.
  const arenaBuildAhri = Object.freeze({
    prismatics: [arenaItem(444636, "Night Harvester", "A", 0.198), arenaItem(447104, "Innervating Locket", "A", 0.121)],
    common: [arenaItem(223135, "Void Staff", "A", 0.248), arenaItem(223165, "Morellonomicon", "A", 0.135)],
    starting: [arenaItem(223020, "Sorcerer's Shoes", "D", 0.415), arenaItem(223158, "Ionian Boots of Lucidity", "D", 0.127)],
    augments: [arenaAugment(48, "Jeweled Gauntlet", "S", 0.192, "jeweledgauntlet"), arenaAugment(135, "Spellwake", "S", 0.174, "spellwake")],
  });

  function arenaRecommendation(championId, liveArena) {
    const arenaBuild = Number(championId) === 51 ? arenaBuildCaitlyn
      : liveArena && Number(championId) === 103 ? arenaBuildAhri : null;
    if (!arenaBuild) return {};
    // Blitz rates individual picks; no generic purchase sequence accompanies them.
    return {
      arenaBuild, core: [], starter: [], boots: [], late: [], prism: [], itemPopularity: [], runePages: [], spells: [],
      skills: { priority: ["Q", "W", "E"], order: [..."QWEQQRQQWRWWWEEREE"] },
    };
  }

  // Lobby phases share one prelude; only the gameflow phase (and the own identity) differs.
  const bareScenario = (state, phase) => [
    ["status", { source: "lcu", state }],
    ["gameflow", { phase }],
    ["live", { inGame: false }],
  ];
  const lobbyScenario = (phase) => [zeptarusIdentity(), ...bareScenario("connected", phase)];

  const scenarios = Object.freeze({
    dashboard: lobbyScenario("MainMenu"),
    disconnected: bareScenario("disconnected", "None"),
    lobby: lobbyScenario("Lobby"),
    "champ-select-ahri": championSelect(103, "Ahri", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]),
    // Ability asset regression: Nautilus uses four internal Data Dragon file names
    // instead of NautilusQ/W/E/R.png.
    "champ-select-nautilus": championSelect(111, "Nautilus", "utility", [{ championId: 51, name: "Caitlyn", position: "bottom" }]),
    // Champ select before the own pick (championId 0) with known enemies. This is the window
    // in which the pick advisor is visible.
    "champ-select-prepick": championSelect(0, null, "middle", [
      { championId: 157, name: "Yasuo", position: "middle" },
      { championId: 51, name: "Caitlyn", position: "bottom" },
    ]),
    // Bot duo case: the lane row shows Caitlyn and Lulu, and Lulu's win rate comes ONLY from the
    // mock's full lane list. A teammate (Thresh) with a puuid covers the lobby scout; the mock
    // bootstrap holds the profile under the same puuid.
    "champ-select-jinx": championSelect(222, "Jinx", "bottom", [
      { championId: 51, name: "Caitlyn", position: "bottom" },
      { championId: 117, name: "Lulu", position: "utility" },
    ], [
      { championId: 412, name: "Thresh", puuid: "preview-ally-thresh" },
    ]),
    loadscreen: [
      zeptarusIdentity(),
      // Session envelope, as in the live-tab scenario.
      ["loading-screen", loadingEnvelope(2, loadingPlayers({ stats: true }))],
    ],
    "ingame-early": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 900, [], 360)],
    ],
    "ingame-mid": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 1800, [6653], 1500, { events: true })],
    ],
    "ingame-gold-short": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 2800, [], 960)],
    ],
    "ingame-full-build": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 1200, [6653, 3020, 3089], 2100)],
    ],
    "overlay-hidden": [["live", { inGame: false }]],
    // Enemy jungler: rift game at 15:00. The mock replaces the null placeholder with a fresh
    // snapshot (variant via ?jungle=…).
    "ingame-jungler": [
      zeptarusIdentity(),
      ["live", { ...livePayload(103, "Ahri", 900, [], 900, {
          gameId: 900023, sessionKey: "preview-jungle-1", meRole: "JUNGLE",
          mySpells: [rawSpell("Flash"), rawSpell("Smite")],
        }),
        mapTerrain: "Default",
        hud: { gameClientRectPx: { ...JUNGLE_GEOMETRY.gameClientRectPx }, minimapScaleMilli: 1000, globalScaleMilli: 1000, flipMinimap: false } }],
      ["jungle-tracker", null],
    ],
    "ingame-aram": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 900, [], 360, {
        mode: "ARAM", gameMode: "ARAM", queueId: 450, mapId: 12,
        gameId: 900020, sessionKey: "preview-aram-1",
      })],
    ],
    "ingame-aram-estimate": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 900, [], 360, {
        mode: "ARAM", gameMode: "ARAM", queueId: 450, mapId: 12,
        gameId: 900024, sessionKey: "preview-aram-estimate-1", estimateOnly: true,
      })],
    ],
    "ingame-aram-mayhem": [
      zeptarusIdentity(),
      ["live", liveMayhemPayload()],
      ["augment-selection", augmentSelectionSnapshot(3, "visible", "mayhem")],
    ],
    "ingame-augment-choice": [
      zeptarusIdentity(),
      ["live", {
        ...livePayload(103, "Ahri", 900, [], 360, {
          mode: "ARENA", gameMode: "CHERRY", queueId: 1700, mapId: 30, mapNumber: 30,
          gameId: 900021, sessionKey: "preview-arena-1",
        }),
        runes: [],
      }],
      ["augment-selection", augmentSelectionSnapshot()],
    ],
    // Design reference 01: in-game rift with Jinx. The champ-select context stays (bot lane vs.
    // Caitlyn/Lulu), plus a mid-game match with a completed Kraken slot.
    "ingame-jinx": [
      ...championSelect(222, "Jinx", "bottom", [
        { championId: 51, name: "Caitlyn", position: "bottom" },
        { championId: 117, name: "Lulu", position: "utility" },
      ]),
      ["gameflow", { phase: "InProgress" }],
      ["live", {
        ...livePayload(222, "Jinx", 1650, [3032, 3006], 1380, {
          role: "ADC", position: "ADC", meRole: "ADC", sessionKey: "preview-jinx-1",
          mySpells: [rawSpell("Flash"), rawSpell("Heal")],
        }),
        // The game build of the preview catalog: the build window compares patch families.
        gamePatch: "16.18.1",
        observedAtUnixMs: 1_755_000_000_000,
        summonerSpells: [4, 7],
      }],
    ],
    // First start: an empty onboarded_v1 key makes the onboarding overlay appear. Every other
    // scenario seeds it as already seen.
    onboarding: bareScenario("disconnected", "None"),
    // Champion select like champ-select-ahri, but the recommendation backends fail (see failures
    // below). Covers the degraded path.
    "degraded-backend": championSelect(103, "Ahri", "middle", [{ championId: 157, name: "Yasuo" }]),
    matchmaking: lobbyScenario("Matchmaking"),
    "ready-check": lobbyScenario("ReadyCheck"),
    "end-of-game": lobbyScenario("GameComplete"),
    // Loading screen in the session envelope (LifecycleBackend contract): active session, full
    // stats wave (revision 2; the roster was revision 1), and the live-tab switch on. The mock
    // bootstrap turns the switch on only for this scenario.
    "loading-live": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "InProgress" }],
      ["live", { inGame: false }],
      ["loading-screen", loadingEnvelope(2, loadingPlayers({ stats: true }))],
    ],
    // Roster commit at GameStart: cells are known, the stats wave has not arrived yet. Stats fields
    // are missing rather than invented as null.
    "loading-roster": [
      ["loading-screen", loadingEnvelope(1, loadingPlayers({ stats: false }))],
    ],
    // Terminal session: same producer contract, with an explicitly empty roster.
    "loading-ended": [
      ["loading-screen", { active: false, generation: 1, revision: 3, lifecycle: "ended", presentation: "hidden",
        reason: "sessionEnded", mode: "CLASSIC", mapId: 11, players: [] }],
    ],
    // Full draft (DraftUI contract): myTeam and theirTeam, timer, bans, and actions, plus the legacy
    // fields so existing renderers keep working.
    "draft-active": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ChampSelect" }],
      ["champ-select", draftActivePayload()],
    ],
    "draft-aram-bench": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ChampSelect" }],
      ["champ-select", {
        ...draftActivePayload(), mode: "ARAM", gameMode: "ARAM", queueId: 450, mapId: 12,
        benchEnabled: true,
        benchChampions: [{ championId: 15 }, { championId: 7 }],
        myTeam: draftActivePayload().myTeam.map((cell, index) => ({
          ...cell, championId: [86, 64, 103, 222, 40][index], championPickIntent: null,
          championIdHovered: null,
        })),
        theirTeam: draftActivePayload().theirTeam.map((cell, index) => ({
          ...cell, championId: [157, 238, 51, 22, 89][index],
        })),
      }],
    ],
    // Draft session at the start: nothing picked, ban phase, all cells unknown.
    "draft-empty": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ChampSelect" }],
      ["champ-select", draftEmptyPayload()],
    ],
    // Ended draft session: only seq and active; the rest is omitted per the contract.
    "draft-ended": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "Lobby" }],
      ["champ-select", { seq: 9, active: false }],
    ],
    // Profile tab without a client: the own profile and favorites come only from the AppStorage
    // seeds (see storageSeeds below). get_profile returns null.
    "saved-profile": bareScenario("disconnected", "None"),
    // Top-20 expand scenario: fetch_tier_list returns the 25-entry fixture here. The mock bootstrap
    // branches on the scenario name.
    "tier-top20": lobbyScenario("MainMenu"),
  });

  // Blitz-style profile stats from get_profile_stats. Shapes match the Rust commands in
  // match_history.rs: win is a bool, kills/deaths/assists are per-game averages, csPerMin and
  // damagePerMin are rates, and recentByQueue keeps the last 8 games per queue.
  function profileStatsFixture() {
    // Same populated preview set as the profile and match list: eight games. No invented aggregates
    // over a different window size.
    const matches = ownProfileFixture().matches;
    const grouped = new Map();
    const queues = new Map();
    const recentByQueue = {};
    const excludedQueues = new Set([1700, 1710, 1740, 2400, 3270]);
    const excludedModes = new Set(["KIWI", "MAYHEM", "ARAM_MAYHEM", "CHERRY", "ARENA"]);
    const measured = (value) => Number.isFinite(value) && value >= 0;
    for (const m of matches) {
      // As in champion_performance: champions across queues, but no arena or Mayhem games. Other
      // profile cards keep every queue.
      if (m.championId != null && !excludedQueues.has(m.queueId)
        && !excludedModes.has(String(m.gameMode || "").trim().toUpperCase())) {
        const row = grouped.get(m.championId) || {
          championId: m.championId, games: 0, wins: 0, resultGames: 0,
          kdaGames: 0, kills: 0, deaths: 0, assists: 0,
          csGames: 0, cs: 0, csSeconds: 0,
          damageGames: 0, damage: 0, damageSeconds: 0,
          goldGames: 0, gold: 0, goldSeconds: 0,
        };
        row.games++;
        if (typeof m.win === "boolean") {
          row.resultGames++;
          row.wins += Number(m.win);
        }
        if (measured(m.kills) && measured(m.deaths) && measured(m.assists)) {
          row.kdaGames++;
          row.kills += m.kills;
          row.deaths += m.deaths;
          row.assists += m.assists;
        }
        // Per-minute values have their own samples and durations. A missing measurement must not
        // count as zero and inflate the shared denominator.
        if (Number.isFinite(m.durationSec) && m.durationSec >= 60 && m.durationSec <= 10_800) {
          for (const [field, value] of [["cs", m.cs], ["damage", m.damageDealt], ["gold", m.gold]]) {
            if (!measured(value)) continue;
            row[field + "Games"]++;
            row[field] += value;
            row[field + "Seconds"] += m.durationSec;
          }
        }
        grouped.set(m.championId, row);
      }
      const queue = queues.get(m.queueId) || { queueId: m.queueId, gameMode: m.gameMode, games: 0, wins: 0, resultGames: 0 };
      queue.games++;
      queue.resultGames++;
      queue.wins += Number(m.win === true);
      queues.set(m.queueId, queue);
      (recentByQueue[m.queueId] ||= []).push({ championId: m.championId, win: m.win });
    }
    const round = (n) => Math.round(n * 100) / 100;
    const championPerformance = [...grouped.values()]
      .sort((a, b) => b.games - a.games || a.championId - b.championId)
      .map((row) => {
        const result = {
          championId: row.championId, games: row.games,
          wins: row.resultGames === row.games ? row.wins : null, resultGames: row.resultGames,
          kdaGames: row.kdaGames, csGames: row.csGames, damageGames: row.damageGames, goldGames: row.goldGames,
        };
        if (row.kdaGames > 0) {
          result.kills = round(row.kills / row.kdaGames);
          result.deaths = round(row.deaths / row.kdaGames);
          result.assists = round(row.assists / row.kdaGames);
          result.kda = round((row.kills + row.assists) / Math.max(1, row.deaths));
        }
        for (const field of ["cs", "damage", "gold"]) {
          if (row[field + "Games"] > 0) result[field + "PerMin"] = round(row[field] * 60 / row[field + "Seconds"]);
        }
        return result;
      });
    // Deterministic shared subsets of the same window. Wins come from the profile player's result in
    // these games, not from a second record.
    const teammate = (name, tagLine, profileIconId, puuid, indexes) => {
      const shared = indexes.map((index) => matches[index]);
      return { name, tagLine, profileIconId, puuid,
        games: shared.length, wins: shared.filter((m) => m.win === true).length,
        resultGames: shared.length, lastPlayedAt: Math.max(...shared.map((m) => m.createdAt)),
      };
    };
    return {
      championPerformance,
      teammateWindow: { limit: 100, games: matches.length },
      recentlyPlayedWith: [
        teammate("Nebula", "EUW", 29, "preview-nebula", [0, 1, 2, 3, 4, 5, 6, 7]),
        teammate("MewTwo", "EUW", 10, "preview-mewtwo", [0, 1, 3, 4, 6, 7]),
        teammate("KassadinMain", "EUNE", 7, "preview-kassadinmain", [0, 1, 2, 3]),
      ],
      queueRecords: [...queues.values()].sort((a, b) => b.games - a.games || a.queueId - b.queueId),
      recentByQueue,
    };
  }

  // Solo queue LP history (about 10 entries, ascending Unix seconds) from get_rank_history.
  // Fields follow the Rust command: tier, division, lp, wins, losses, capturedAt (camelCase).
  function rankHistorySoloFixture() {
    const base = 1_750_000_000; // Day 0; one day per entry
    const lps = [42, 55, 48, 63, 58, 71, 66, 79, 74, 83];
    const wins = [101, 102, 102, 103, 103, 104, 104, 105, 105, 106];
    const losses = [80, 80, 81, 81, 82, 82, 83, 83, 84, 84];
    return lps.map((lp, i) => ({
      tier: "PLATINUM",
      division: "IV",
      lp,
      wins: wins[i],
      losses: losses[i],
      capturedAt: base + i * 86_400,
    }));
  }

  // The own profile from get_profile, shaped like fetch_profile in game_watcher (identity,
  // ranked solo and flex, mastery, matches). Match rows follow the match_row_to_json contract
  // (cs, items, spells, damageDealt, durationSec, createdAt in ms), so badges, DPM/GPM and the
  // expandable row render in the preview exactly as the real backend renders them. Rows also
  // carry runes in the full parse_participant_runes shape, for the rune preview in each row.
  function ownProfileFixture() {
    const now = Date.now();
    // Two rune pages from the preview catalog (mock-bootstrap knows exactly the 8000 Precision and
    // 8100 Domination trees), alternating per row so the preview shows different keystones and
    // minor runes. Shard order in the contract: [offense, flex, defense].
    const runePages = PREVIEW_RUNE_PAGES;
    const match = (i, over) => ({
      gameId: 9_000_000 + i,
      championId: 222,
      queueId: 420,
      gameMode: "CLASSIC",
      win: i % 3 !== 0,
      kills: 8 + (i % 4), deaths: 3 + (i % 3), assists: 7 + (i % 5),
      level: 15,
      cs: 210 - i * 6,
      gold: 13_400 - i * 300,
      damageDealt: 24_500 - i * 800,
      durationSec: 1_860,
      createdAt: now - i * 7_200_000,
      items: [3153, 3111, 3340],
      spells: [4, 7],
      position: "BOTTOM",
      runes: runePages[i % runePages.length],
      ...over,
    });
    return {
      puuid: "preview-own-puuid",
      gameName: "Zeptarus",
      tagLine: "EUW",
      level: 215,
      profileIconId: 4568,
      ranked: {
        solo: { tier: "PLATINUM", division: "IV", lp: 73, wins: 254, losses: 252 },
        flex: { tier: "EMERALD", division: "IV", lp: 0, wins: 64, losses: 68 },
      },
      mastery: [
        { championId: 222, level: 7, points: 121_000 },
        { championId: 15, level: 6, points: 88_400 },
        { championId: 51, level: 5, points: 61_200 },
        { championId: 40, level: 5, points: 44_800 },
        { championId: 55, level: 4, points: 30_100 },
      ],
      matches: [
        match(0, { queueId: 450, gameMode: "ARAM", championId: 40, position: null, cs: 24, damageDealt: 31_200 }),
        match(1), match(2), match(3, { championId: 15 }),
        match(4, { championId: 51 }), match(5),
        // Two flex games, so the flex tab of the most-played card (overview v2) shows real rows
        // instead of the empty state.
        match(6, { queueId: 440, championId: 15, win: true }),
        match(7, { queueId: 440, championId: 15, win: false }),
      ],
    };
  }

  // Match detail from get_match_detail (LCU path) for the newest row of the own profile
  // (gameId 9_000_001, the first CLASSIC row): 10 participants, with Zeptarus on team 100. Every
  // participant carries runes (full contract shape), spells, items, KDA, and damage. Names are
  // anonymous, and values are deterministic (index arithmetic, no random parts, stable across
  // snapshots). Champions, items, and runes stay within the mock-bootstrap preview catalog.
  function matchDetailFixture() {
    const gameId = 9_000_001;
    // (championId, keystone package): a patchwork of the two available trees.
    const runePages = [
      { keystone: 8005, primary: [8005, 8009, 9104, 8014], secondary: [8126, 8137], primaryStyle: 8000, secondaryStyle: 8100, shards: [5008, 5010, 5011] },
      { keystone: 8010, primary: [8010, 8009, 9103, 8017], secondary: [8126, 8141], primaryStyle: 8000, secondaryStyle: 8100, shards: [5005, 5001, 5013] },
      { keystone: 8112, primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], primaryStyle: 8100, secondaryStyle: 8000, shards: [5005, 5010, 5011] },
      { keystone: 8128, primary: [8128, 8139, 8141, 8105], secondary: [9101, 8017], primaryStyle: 8100, secondaryStyle: 8000, shards: [5008, 5001, 5013] },
    ];
    const blueChamps = [86, 64, 157, 222, 40];   // Top/Jungle/Mid/ADC/Support
    const redChamps = [15, 51, 55, 103, 86];
    const participant = (i, teamId, champId, win, name, puuid) => ({
      participantId: i + 1,
      puuid,
      name,
      teamId,
      championId: champId,
      win,
      kills: 1 + ((i * 3) % 11),
      deaths: 2 + ((i * 2) % 7),
      assists: 3 + ((i * 5) % 13),
      cs: 40 + i * 23,
      gold: 8_400 + i * 950,
      damageDealt: 9_000 + i * 3_300,
      level: 14 + (i % 5),
      spells: i % 2 ? [4, 7] : [4, 14],
      items: [
        [1055, 3006, 3153, 3031, 3085],
        [1052, 3020, 6653, 3089, 3108],
        [1055, 3006, 6653, 3020, 3089],
        [1055, 3020, 3153, 3031, 3085],
        [1052, 1026, 3108, 6653, 3020],
      ][i % 5],
      runes: runePages[i % runePages.length],
    });
    // Team 100 (Zeptarus' team) wins, so both blocks show win and loss chips.
    const blue = blueChamps.map((c, i) => participant(
      i, 100, c, true,
      i === 3 ? "Zeptarus#EUW" : `Blue ${["Top", "Jungle", "Mid", "ADC", "Support"][i]}`,
      i === 3 ? "preview-own-puuid" : `preview-blue-${i + 1}`,
    ));
    const red = redChamps.map((c, i) => participant(
      i + 5, 200, c, false,
      `Red ${["Top", "Jungle", "Mid", "ADC", "Support"][i]}`,
      `preview-red-${i + 1}`,
    ));
    return {
      gameId,
      gameMode: "CLASSIC",
      queueId: 420,
      durationSec: 1_860,
      participants: [...blue, ...red],
    };
  }

  // Minimal timeline for matchDetailFixture: each participant gets a deterministic skill order
  // (the first ~12 level-ups; fullSkillOrder in the frontend fills up to 18) plus two item buys
  // for the item history. Shaped like get_match_timeline, with participants keyed by
  // participantId as a string.
  function matchTimelineFixture() {
    const participants = {};
    for (let i = 1; i <= 10; i++) {
      // Three simple patterns (Q-first, W-first, E-first) cycle across players. R is left out on
      // purpose, so the fullSkillOrder fallback (R at 6/11/16) gets exercised.
      const pattern = [["Q", "W", "E"], ["W", "E", "Q"], ["E", "Q", "W"]][(i - 1) % 3];
      const skills = [];
      for (let lvl = 0; lvl < 12; lvl++) {
        const letter = pattern[lvl % 3];
        skills.push({ t: lvl * 95_000 + i * 100, slot: { Q: 1, W: 2, E: 3, R: 4 }[letter] });
      }
      participants[String(i)] = {
        skills,
        items: [
          { t: 65_000 + i * 500, itemId: i % 2 ? 1055 : 1052, kind: "buy" },
          { t: 480_000 + i * 500, itemId: i % 2 ? 3006 : 3020, kind: "buy" },
        ],
      };
    }
    return { gameId: 9_000_001, participants };
  }

  // Earlier own games for the expected build window of the ingame-jinx performance card: six
  // stored rows in the running context (Jinx, queue 420, bottom lane, patch family 16.18, the
  // own puuid) plus one foreign-account row that must be dropped, and one get_match_timeline
  // answer per game. Infinity Edge (3031) is the second completed item at 15:00..20:00, after
  // Yun Tal (3032); the window is therefore 16:15–18:45 with n = 6.
  function buildWindowFixture() {
    const own = "preview-local-zeptarus";
    const row = (i, puuid = own) => ({
      gameId: 9_100_000 + i, puuid, participantId: 4, championId: 222, queueId: 420,
      gameMode: "CLASSIC", position: "BOTTOM", gameVersion: "16.18.100.1",
      createdAt: 1_750_000_000_000 - i * 7_200_000,
    });
    const rows = [1, 2, 3, 4, 5, 6].map((i) => row(i));
    rows.push(row(7, "preview-someone-else"));
    const timelines = {};
    for (const [index, { gameId }] of rows.entries()) {
      timelines[gameId] = {
        gameId,
        participants: {
          "4": {
            skills: [],
            items: [
              { t: 20_000, itemId: 1055, kind: "buy" },
              { t: 600_000, itemId: 3032, kind: "buy" },
              { t: (900 + index * 60) * 1000, itemId: 3031, kind: "buy" },
            ],
          },
        },
      };
    }
    return { rows, timelines };
  }

  // V5 timeline (Riot Web API contract from riot_api.rs parse_v5_timeline): per participantId, a
  // gold curve (seconds to gold) plus kill events on the killer. Feeds the profile gold-curve view.
  // Kept small on purpose: 8 points and 1 kill. The own player (Zeptarus, ADC) is participantId 4.
  function matchTimelineV5Fixture() {
    const gold = [];
    for (let minute = 1; minute <= 8; minute++) {
      gold.push({ t: minute * 60, g: 500 + minute * 1450 });
    }
    return {
      gameId: 9_000_001,
      timeline: {
        participants: {
          "4": {
            gold,
            events: [
              { t: 312, type: "kill", killerId: 4, victimId: 6, assists: [3] },
            ],
          },
          "6": { gold: gold.map((p) => ({ t: p.t, g: Math.round(p.g * 0.85) })), events: [] },
        },
      },
    };
  }

  // Season ranks for the profile header stripe: the current solo standing plus two earlier
  // season-end standings (get_season_ranks contract in game_watcher.rs). Each year also has a
  // flex entry, with solo and flex kept separate. `current` marks the running season; earlier
  // years are end-of-season standings.
  function seasonRanksFixture() {
    return [
      { queue: "solo", season: "2026", tier: "PLATINUM", division: "IV", wins: 142, losses: 110, current: true },
      { queue: "flex", season: "2026", tier: "EMERALD", division: "IV", wins: 64, losses: 68, current: true },
      { queue: "solo", season: "2025", tier: "GOLD", division: "I", current: false },
      { queue: "flex", season: "2025", tier: "SILVER", division: "II", current: false },
      { queue: "solo", season: "2024", tier: "GOLD", division: "III", current: false },
    ];
  }

  // Anonymous collection fixture (get_collection contract). Skin IDs follow the Data Dragon rule
  // championId*1000+num, and names and rarities match what the CDragon cache returns. The
  // frontend builds splash URLs from championId+num.
  function collectionFixture() {
    // Owned skins, shared between the owned list and the show-all catalog below.
    const sgAhri = { skinId: 103014, championId: 103, num: 14, name: "Star Guardian Ahri", rarity: "epic", chromas: 8 };
    const sbAhri = { skinId: 103027, championId: 103, num: 27, name: "Spirit Blossom Ahri", rarity: "legendary" };
    const sgJinx = { skinId: 222004, championId: 222, num: 4, name: "Star Guardian Jinx", rarity: "epic", chromas: 6 };
    const pbcJinx = { skinId: 222040, championId: 222, num: 40, name: "Prestige Battle Cat Jinx", rarity: "legendary" };
    const pfCaitlyn = { skinId: 51011, championId: 51, num: 11, name: "Pulsefire Caitlyn", rarity: "epic" };
    const gkGaren = { skinId: 86013, championId: 86, num: 13, name: "God-King Garen", rarity: "legendary" };
    return {
      totalSkins: 1700,
      skins: [
        sgAhri,
        sbAhri,
        sgJinx,
        pbcJinx,
        pfCaitlyn,
        gkGaren,
      ],
      // Show-all-skins view: a small full catalog. It includes owned skins plus some
      // unowned entries with real CDragon rarities.
      catalog: [
        sgAhri,
        sbAhri,
        { skinId: 103016, championId: 103, num: 16, name: "Prestige K/DA Ahri", rarity: "mythic" },
        { skinId: 103042, championId: 103, num: 42, name: "K/DA ALL OUT Ahri", rarity: "epic", chromas: 5 },
        sgJinx,
        pbcJinx,
        { skinId: 222013, championId: 222, num: 13, name: "Odyssey Jinx", rarity: "epic" },
        pfCaitlyn,
        { skinId: 51013, championId: 51, num: 13, name: "Arcade Caitlyn", rarity: "epic", chromas: 3 },
        gkGaren,
        { skinId: 86014, championId: 86, num: 14, name: "Demacia Vice Garen", rarity: "epic" },
      ],
      // Icons mix enriched entries ({id, img} from the CDragon latest path) and bare IDs (Data Dragon
      // fallback), so both render paths stay covered.
      icons: [
        { id: 29, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/29.jpg" },
        { id: 10, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/10.jpg" },
        { id: 7, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/7.jpg" },
        23, 5062, 20,
      ],
      // Ward and emote entries in the enriched backend shape. group is the CDragon description,
      // used for grouping. img is left out in the preview, so the monogram and hydration path
      // gets exercised.
      wards: [
        { id: 1, name: "Bat-o-lantern Ward", group: "Harrowing 2012" },
        { id: 6, name: "Deathbloom Ward", group: "Harrowing 2012" },
      ],
      emotes: [{ id: 1547, name: "Mastery 7" }, { id: 2, name: "Nice Try" }, { id: 3, name: "GG" }],
    };
  }

  window.__LOLCOMPANION_PREVIEW_FIXTURES__ = Object.freeze({
    scenarios,
    jungleSnapshot,
    jungleProposal,
    profileStats: Object.freeze(profileStatsFixture()),
    rankHistorySolo: Object.freeze(rankHistorySoloFixture()),
    ownProfile: Object.freeze(ownProfileFixture()),
    matchDetail: Object.freeze(matchDetailFixture()),
    matchTimeline: Object.freeze(matchTimelineFixture()),
    matchTimelineV5: Object.freeze(matchTimelineV5Fixture()),
    buildWindow: Object.freeze(buildWindowFixture()),
    seasonRanks: Object.freeze(seasonRanksFixture()),
    collection: Object.freeze(collectionFixture()),
    tierListTop20: Object.freeze(tierListTop20Fixture()),
    // Fresh arena selection snapshot for overlay tests (previewRuntime.emit).
    augmentSelectionSnapshot,
    // Relic default snapshot and arena pick rate for the mock and the overlay specs.
    w2,
    // The Arena picks of a Caitlyn ARENA recommendation (Builds tab and live Arena board).
    arenaBuildCaitlyn,
    arenaBuildAhri,
    arenaRecommendation,
    holdAlways: HOLD_ALWAYS,
    // Jungle route: get_jungle_route answers per championKey and side.
    jungleRouteResponses,
    // AppStorage seeds per scenario (the mock bootstrap plays them in before boot).
    storageSeeds: Object.freeze({
      "saved-profile": Object.freeze(savedProfileStorageFixture()),
    }),
    seeds: Object.freeze({
      "ingame-early": AHRI_SEED,
      "ingame-augment-choice": AHRI_SEED,
      "ingame-mid": AHRI_SEED,
      "ingame-gold-short": AHRI_SEED,
      "ingame-full-build": AHRI_SEED,
    "ingame-jungler": AHRI_SEED,
      "ingame-jinx": { championId: 222, champion: "Jinx", items: [3032, 3006, 3031, 3085] },
    }),
    // Commands that fail on purpose in this scenario. This makes the UI's error path testable
    // without making the mock unreliable everywhere. Unlike unknown commands, this is an expected
    // error, so it is not logged as a mock gap.
    failures: Object.freeze({
      "degraded-backend": Object.freeze({
        fetch_recommendations: "preview backend unavailable (simulated)",
        fetch_tier_list: "preview backend unavailable (simulated)",
        get_mayhem_tiers: "preview backend unavailable (simulated)",
      }),
    }),
  });
})();
