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

  // Nur deklarierte Preview-Rollen normalisieren; keine Aussage über echte Partien.
  function fixtureRole(position) {
    return ({ TOP: "TOP", JUNGLE: "JUNGLE", MID: "MID", MIDDLE: "MID",
      ADC: "ADC", BOTTOM: "ADC", SUPPORT: "SUPPORT", UTILITY: "SUPPORT" })[String(position || "").toUpperCase()] || null;
  }

  // allies: Mitspieler wie das Backend sie aus myTeam emittiert
  // ({ championId, name, puuid }); der Lobby-Scout lädt je puuid ein Profil.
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
        // R1: Lane-Zuordnung der Gegner, wie das Backend sie aus
        // theirTeam[].assignedPosition emittiert. Ohne Draft-Lane leer.
        enemyPositions: enemies.map((enemy) => ({
          championId: enemy.championId,
          name: enemy.name,
          position: mode === "RIFT" ? fixtureRole(enemy.position) : null,
        })),
        allies,
      }],
    ];
  }

  function livePayload(championId, champion, gold, items, gameTime) {
    return {
      inGame: true,
      // Generische Live-Szenarien sind explizite Rift-Fixtures. Andere Modi
      // überschreiben diese flachen Felder vollständig am Szenario-Aufruf.
      mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11,
      role: null, position: null,
      championId,
      champion,
      level: Math.floor(gameTime / 60),
      kills: Math.floor(gameTime / 120),
      deaths: Math.floor(gameTime / 180),
      assists: Math.floor(gameTime / 90),
      gold,
      items,
      gameTime,
      summonerSpells: [4, 32],
      runes: [8112, 8126, 8137, 8135, 8009, 9104, 5005, 5008, 5011],
    };
  }

  // Reine Preview-Daten, keine Behauptung über echte Angebote oder Bewertungen.
  // Drei Karten mit Performance-Basislabels; Seltenheit und WR spielen keine Rolle.
  function augmentSelectionSnapshot(revision = 3, stage = "visible", mode = "arena", generation = 1) {
    const variant = "standard";
    const card = (slot, x, key, name, tier, scope = "champion") => ({
      slot, key, rawSourceKey: null, localizedName: name, rarity: null, actionKind: "unknown",
      currentLevel: null, offeredLevel: null,
      cardRectPx: { x, y: 180, width: 323, height: 530 }, identityConfidence: key ? 1 : 0,
      rating: tier ? { status: "available", label: tier, scale: "S/A/B/C/D", provider: "preview-fixture",
        championId: scope === "champion" ? 103 : null, mode, modeVariant: variant, sourceVariant: variant,
        sourcePatch: null, region: null, scope, applicability: "base-only", sourceUrl: null,
        dataVersion: "preview-augment-fixture-v2", evaluatedAtUnixSeconds: Math.floor(Date.now() / 1000), ttlSeconds: 3600 } : null,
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
        card(0, 444, "preview-first", "Preview first augment", "S"),
        card(1, 797, "preview-second", "Preview second augment", "B", "mode"),
        card(2, 1154, "preview-third", "Preview third augment", "A"),
      ],
      uncertaintyReason: null,
    };
    if (stage === "unknown") {
      snapshot.choices[2] = card(2, 1154, "", "–", null);
      snapshot.offerRevision = 2;
    }
    if (["reroll", "hidden", "reopened"].includes(stage)) {
      snapshot.choices[0] = card(0, 444, "preview-rerolled", "Preview rerolled augment", stage === "reopened" ? "C" : null);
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
    if (stage === "late" || stage === "upgrade") {
      snapshot.offerId = generation + ":6";
      snapshot.offerRevision = 6;
      if (stage === "upgrade") {
        Object.assign(snapshot.choices[0], { actionKind: "upgrade", currentLevel: 1, offeredLevel: 2 });
      }
    }
    if (stage === "alt-tab") snapshot.gameForeground = false;
    return snapshot;
  }

  // Einzelne Lebenszyklusereignisse im bestehenden Szenario abspielen:
  // previewRuntime.emit(...fixtures.augmentSelectionEvents().hidden).
  // Keine laufende Animation: Screenshots/Tests steuern Reihenfolge und Uhr selbst.
  function augmentSelectionEvents(mode = "arena") {
    return Object.fromEntries(["visible", "unknown", "reroll", "hidden", "reopened", "resolved", "late", "upgrade", "alt-tab"]
      .map((stage, index) => [stage, ["augment-selection", augmentSelectionSnapshot(index + 3, stage, mode)]]));
  }

  // Mayhem ist KIWI/2400, niemals normales ARAM; kein Rift-Rollen-/Runenrest.
  function liveMayhemPayload() {
    return {
      ...livePayload(103, "Ahri", 900, [], 360),
      gameId: 900022, gameMode: "KIWI", mode: "MAYHEM", queueId: 2400, mapId: 12, role: null, runes: [],
    };
  }

  // Loading-Screen-Spieler im Session-Envelope (Contract LifecycleBackend
  // 2026-09-08, gespiegelt in ui/tauri-types.d.ts LoadingPlayer): flache
  // Einträge mit team/slot/self — slot 0..4 INNERHALB jedes Teams, Array in
  // exakter LCU-Ordnung (erst Team 1, dann Team 2). recentResults nur, wenn
  // die Match-Historie Daten lieferte; Spieler 4 und 9 simulieren langsame
  // Abfragen — ihr Feld fehlt ehrlich, statt erfunden zu werden.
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
      // recentWinRate konsistent zu den fünf recentResults-Einträgen unten
      // (gerade Indizes: W L W L W = 3/5, ungerade: 2/5).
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

  // Session-Envelope des loading-screen-Events: active/generation/revision,
  // mode/mapId nur, wenn die LCU sie liefert. Revision = Momentaufnahme;
  // der Mock (mock-bootstrap) erhöht sie bei jedem Replay — nie stale.
  function loadingEnvelope(revision, players) {
    return { active: true, generation: 1, revision, mode: "CLASSIC", mapId: 11, players };
  }

  // Vollständiger Draft-Zustand (Final-Contract DraftUI 2026-09-08): myTeam/
  // theirTeam als flache Zellen-Arrays (championId:null = ehrlich unbekannt),
  // Timer {phase,isFinished,adjustedTimeLeftInPhase,timeInPhase}, actions
  // verbatim aus der LCU-Session, bans je Team. Legacy-Felder (Top-level
  // championId/name/position/enemies/enemyPositions/allies) bleiben parallel
  // erhalten — alte Renderer laufen unverändert weiter.
  function draftActivePayload() {
    const roles = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];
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
    // Gegner: LCU versteckt Spells/Hover im Draft — Felder entfallen komplett.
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
      // Legacy-Kontext parallel (Contract: LifecycleBackend hält sie bei)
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

  // Draft-Session ganz am Anfang: noch nichts gepickt, keine Bans, Timer in
  // der BAN-Phase. Gegner-Namen bleiben null (bekannt erst mit Pick/LCU-Daten).
  function draftEmptyPayload() {
    const roles = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];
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

  // Vollständiges Fremdprofil für Fixture-Identitäten (Contract ProfileExperience
  // 2026-09-08): Form exakt wie get_profile — ranked solo+flex, mastery, matches.
  // NUR für bekannte Fixture-Puuids; unbekannte bleiben null.
  function foreignProfileFixture(puuid, gameName, tagLine, profileIconId, level, solo, flex, champs) {
    const runePages = [
      { keystone: 8005, primary: [8005, 8009, 9104, 8014], secondary: [8126, 8137], primaryStyle: 8000, secondaryStyle: 8100, shards: [5008, 5010, 5011] },
      { keystone: 8112, primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], primaryStyle: 8100, secondaryStyle: 8000, shards: [5005, 5001, 5013] },
    ];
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
      "preview-ally-garen": foreignProfileFixture("preview-ally-garen", "GarenMate", "EUW", 12, 98,
        { tier: "PLATINUM", division: "III", lp: 57, wins: 118, losses: 102 },
        { tier: "GOLD", division: "IV", lp: 33, wins: 40, losses: 38 }, [86, 24, 64]),
      "preview-ally-leesin": foreignProfileFixture("preview-ally-leesin", "LeeMate", "EUW", 33, 210,
        { tier: "EMERALD", division: "II", lp: 64, wins: 175, losses: 160 },
        { tier: "PLATINUM", division: "IV", lp: 10, wins: 55, losses: 49 }, [64, 120, 238]),
      "preview-nebula": foreignProfileFixture("preview-nebula", "Nebula", "EUW", 29, 156,
        { tier: "DIAMOND", division: "IV", lp: 25, wins: 142, losses: 128 },
        { tier: "EMERALD", division: "III", lp: 47, wins: 61, losses: 55 }, [222, 51, 15]),
      "preview-mewtwo": foreignProfileFixture("preview-mewtwo", "MewTwo", "EUW", 10, 87,
        { tier: "GOLD", division: "I", lp: 79, wins: 94, losses: 90 },
        { tier: "SILVER", division: "II", lp: 8, wins: 17, losses: 15 }, [55, 103, 157]),
      "preview-kassadinmain": foreignProfileFixture("preview-kassadinmain", "KassadinMain", "EUNE", 7, 240,
        { tier: "PLATINUM", division: "II", lp: 91, wins: 210, losses: 188 },
        { tier: "GOLD", division: "II", lp: 5, wins: 73, losses: 70 }, [55, 38, 238]),
    };
  }

  // Suchindex für search_summoner (Contract MapProfiles: {puuid, gameName,
  // tagLine, displayName, profileIconId, summonerLevel}): Schlüssel klein-
  // geschrieben, einmal nur gameName, einmal gameName#tagLine.
  function profileSearchIndexFixture(profiles, own) {
    const index = {};
    const add = (profile) => {
      index[String(profile.gameName).toLowerCase()] = profile.puuid;
      index[`${profile.gameName}#${profile.tagLine}`.toLowerCase()] = profile.puuid;
    };
    add(own);
    for (const profile of Object.values(profiles)) add(profile);
    return index;
  }

  // Storage-Seeds für das saved-profile-Szenario: exakt die ProfileExperience-
  // Keys (ui/profile-view.js) — eigene Identität, Favoriten, Profil-Cache mit
  // festem cachedAt (Snapshots dürfen nicht an Date.now() hängen) und LRU.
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

  // 25 deterministische Tier-Einträge (echte Data-Dragon-IDs, alle im Preview-
  // Katalog von mock-bootstrap.js) — treibt den Top-20-Aufklapp-Contract: bis
  // 20 sichtbar, Rest erst nach „alle anzeigen". Baseline-Szenarien behalten
  // ihre 9-Eintrag-Liste (mock-bootstrap schaltet je Szenario).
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

  const scenarios = Object.freeze({
    dashboard: [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "MainMenu" }],
      ["live", { inGame: false }],
    ],
    disconnected: [
      ["status", { source: "lcu", state: "disconnected" }],
      ["gameflow", { phase: "None" }],
      ["live", { inGame: false }],
    ],
    lobby: [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "Lobby" }],
      ["live", { inGame: false }],
    ],
    "champ-select-ahri": championSelect(103, "Ahri", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]),
    // Ability-Asset-Regression: Nautilus nutzt vier interne Data-Dragon-
    // Dateinamen statt NautilusQ/W/E/R.png.
    "champ-select-nautilus": championSelect(111, "Nautilus", "utility", [{ championId: 51, name: "Caitlyn", position: "bottom" }]),
    // Phase 4: Champ Select VOR dem eigenen Pick (championId 0) mit bekannten
    // Gegnern — genau das Fenster, in dem der Pick-Advisor sichtbar ist.
    "champ-select-prepick": championSelect(0, null, "middle", [
      { championId: 157, name: "Yasuo", position: "middle" },
      { championId: 51, name: "Caitlyn", position: "bottom" },
    ]),
    // Bot-Duo-Fall: Lane-Zeile zeigt Caitlyn + Lulu; Lulu-WR kommt NUR aus der
    // vollen Lane-Liste des Mocks. Ein Mitspieler (Thresh) mit puuid deckt den
    // Lobby-Scout ab (Profil im Mock-Bootstrap unter derselben puuid).
    "champ-select-jinx": championSelect(222, "Jinx", "bottom", [
      { championId: 51, name: "Caitlyn", position: "bottom" },
      { championId: 117, name: "Lulu", position: "utility" },
    ], [
      { championId: 412, name: "Thresh", puuid: "preview-ally-thresh" },
    ]),
    loadscreen: [
      zeptarusIdentity(),
      // Terminal-Spur (Konzept 2a): Session-Envelope wie im Live-Tab-Szenario.
      ["loading-screen", loadingEnvelope(2, loadingPlayers({ stats: true }))],
    ],
    "ingame-early": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 900, [], 360)],
    ],
    "ingame-mid": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 1800, [6653], 1500)],
    ],
    "ingame-late": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 2400, [6653, 3020], 2400)],
    ],
    "ingame-gold-short": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 2800, [], 960)],
    ],
    "ingame-full-build": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 1200, [6653, 3020, 3089], 2100)],
    ],
    "overlay-visible": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 900, [], 360)],
    ],
    "overlay-hidden": [["live", { inGame: false }]],
    "ingame-aram-mayhem": [
      zeptarusIdentity(),
      ["live", liveMayhemPayload()],
      ["augment-selection", augmentSelectionSnapshot(3, "visible", "mayhem")],
    ],
    "ingame-augment-choice": [
      zeptarusIdentity(),
      ["live", { ...livePayload(103, "Ahri", 900, [], 360), gameId: 900021, gameMode: "CHERRY", mode: "ARENA", queueId: 1700, mapId: 30, role: null, runes: [] }],
      ["augment-selection", augmentSelectionSnapshot()],
    ],
    // Design-Handoff 2026-09-04, Referenz 01: In-Game (Rift) mit Jinx — der
    // Champ-Select-Kontext bleibt (Bot-Lane vs. Caitlyn/Lulu), dazu eine
    // laufende Partie im Mid-Game mit fertigem Kraken-Slot.
    "ingame-jinx": [
      ...championSelect(222, "Jinx", "bottom", [
        { championId: 51, name: "Caitlyn", position: "bottom" },
        { championId: 117, name: "Lulu", position: "utility" },
      ]),
      ["gameflow", { phase: "InProgress" }],
      ["live", { ...livePayload(222, "Jinx", 1650, [3032, 3006], 1380), gameMode: "CLASSIC", role: "ADC", position: "ADC", summonerSpells: [4, 7] }],
    ],
    // Phase 5: Erststart — leerer onboarded_v1-Key lässt das Onboarding-
    // Overlay erscheinen (alle anderen Szenarien seeden ihn als „gesehen").
    onboarding: [
      ["status", { source: "lcu", state: "disconnected" }],
      ["gameflow", { phase: "None" }],
      ["live", { inGame: false }],
    ],
    // Champion Select wie champ-select-ahri, aber die Empfehlungs-Backends
    // schlagen fehl (siehe failures unten) — deckt den degradierten Pfad ab.
    "degraded-backend": championSelect(103, "Ahri", "middle", [{ championId: 157, name: "Yasuo" }]),
    "matchmaking": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "Matchmaking" }],
      ["live", { inGame: false }],
    ],
    "ready-check": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ReadyCheck" }],
      ["live", { inGame: false }],
    ],
    "end-of-game": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "GameComplete" }],
      ["live", { inGame: false }],
    ],
    // Loading-Screen im Session-Envelope (Contract LifecycleBackend 2026-09-08):
    // aktive Session, komplette Stats-Welle (Revision 2 — Roster war Revision 1)
    // und Live-Tab-Umschalter an (mock-bootstrap schaltet ihn nur hier an).
    "loading-live": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "InProgress" }],
      ["live", { inGame: false }],
      ["loading-screen", loadingEnvelope(2, loadingPlayers({ stats: true }))],
    ],
    // Roster-Commit direkt bei GameStart: Zellen bekannt, Stats-Welle noch nicht
    // eingetroffen — Stats-Felder fehlen ehrlich statt als null erfunden.
    "loading-roster": [
      ["loading-screen", loadingEnvelope(1, loadingPlayers({ stats: false }))],
    ],
    // Terminale Session: aktiviert nichts wieder (kein players-Feld, Contract).
    "loading-ended": [
      ["loading-screen", { active: false, generation: 1, revision: 3 }],
    ],
    // Vollständiger Draft (Final-Contract DraftUI): myTeam/theirTeam, Timer,
    // Bans, actions — plus Legacy-Felder, damit bestehende Renderer laufen.
    "draft-active": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ChampSelect" }],
      ["champ-select", draftActivePayload()],
    ],
    // Draft-Session am Anfang: nichts gepickt, BAN-Phase, alle Zellen unbekannt.
    "draft-empty": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "ChampSelect" }],
      ["champ-select", draftEmptyPayload()],
    ],
    // Beendete Draft-Session: nur seq/active (Rest entfällt, Contract).
    "draft-ended": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "Lobby" }],
      ["champ-select", { seq: 9, active: false }],
    ],
    // Profil-Tab ohne Client: Eigenes Profil + Favoriten kommen ausschließlich
    // aus den AppStorage-Seeds (siehe storageSeeds unten), get_profile ist null.
    "saved-profile": [
      ["status", { source: "lcu", state: "disconnected" }],
      ["gameflow", { phase: "None" }],
      ["live", { inGame: false }],
    ],
    // Top-20-Aufklapp-Szenario: fetch_tier_list liefert hier die 25-Eintrag-
    // Fixture (mock-bootstrap verzweigt auf den Szenario-Namen).
    "tier-top20": [
      zeptarusIdentity(),
      ["status", { source: "lcu", state: "connected" }],
      ["gameflow", { phase: "MainMenu" }],
      ["live", { inGame: false }],
    ],
  });

  // Blitz-artige Profilkennzahlen aus get_profile_stats — Formen exakt wie die
  // Rust-Commands in match_history.rs (win als bool, kills/deaths/assists als
  // Schnitte pro Spiel, csPerMin/damagePerMin als Raten, recentByQueue je
  // Queue die letzten 8 Partien).
  function profileStatsFixture() {
    // Dieselbe belegte Vorschaupopulation wie Profil/Matchliste: acht Spiele.
    // Keine frei erfundenen Aggregate mit einer anderen Fenstergröße.
    const matches = ownProfileFixture().matches;
    const grouped = new Map();
    const queues = new Map();
    const recentByQueue = {};
    const excludedQueues = new Set([1700, 1710, 1740, 2400, 3270]);
    const excludedModes = new Set(["KIWI", "MAYHEM", "ARAM_MAYHEM", "CHERRY", "ARENA"]);
    const measured = (value) => Number.isFinite(value) && value >= 0;
    for (const m of matches) {
      // Wie champion_performance: Queue-unabhängige Champions, aber keine
      // Arena/Mayhem-Partien. Andere Profilkarten behalten sämtliche Queues.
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
        // Minutenwerte haben eigene Stichproben und Dauern: ein fehlender
        // Messwert darf nicht als Null den gemeinsamen Nenner vergrößern.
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
    // Deterministische gemeinsame Teilmengen desselben Fensters. Die Siege
    // stammen aus dem Profilspieler-Ergebnis dieser Spiele, nicht einer zweiten Bilanz.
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

  // LP-Historie der Solo-Queue (~10 Einträge, aufsteigende Unix-Sekunden) aus
  // get_rank_history — Feldkontrakt wie im Rust-Command: tier/division/lp/
  // wins/losses/capturedAt (camelCase).
  function rankHistorySoloFixture() {
    const base = 1_750_000_000; // ~Tag 0, +1 Tag pro Eintrag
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

  // Eigenes Profil aus get_profile — Form wie fetch_profile im game_watcher
  // (Identität, ranked{solo,flex}, mastery, matches). Die Match-Zeilen tragen
  // den Vertrag von match_row_to_json (cs, items, spells, damageDealt,
  // durationSec, createdAt in ms) — damit rendern Badges, DPM/GPM und die
  // aufklappbare Zeile im Preview exakt wie am echten Backend. Seit dem v2-
  // Redesign tragen sie zusätzlich runes (volle Vertragsform aus
  // parse_participant_runes) für die Runen-Vorschau in der Zeile.
  function ownProfileFixture() {
    const now = Date.now();
    // Zwei Runenseiten im Preview-Katalog (mock-bootstrap kennt genau die
    // Bäume 8000 Precision + 8100 Domination) — abwechselnd je Zeile, damit
    // die Vorschau verschiedene Keystones/Minis zeigt. Shard-Reihenfolge im
    // Vertrag: [offense, flex, defense].
    const runePages = [
      { keystone: 8005, primary: [8005, 8009, 9104, 8014], secondary: [8126, 8137], primaryStyle: 8000, secondaryStyle: 8100, shards: [5008, 5010, 5011] },
      { keystone: 8112, primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], primaryStyle: 8100, secondaryStyle: 8000, shards: [5005, 5001, 5013] },
    ];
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
        // Zwei Flex-Partien, damit der Flex-Tab der Meistgespielt-Karte
        // (Overview v2) echte Zeilen zeigt statt des Leerzustands.
        match(6, { queueId: 440, championId: 15, win: true }),
        match(7, { queueId: 440, championId: 15, win: false }),
      ],
    };
  }

  // Match-Detail aus get_match_detail (LCU-Pfad) für die jüngste Zeile des
  // eigenen Profils (gameId 9_000_001, erste CLASSIC-Zeile): 10 Teilnehmer, Zeptarus in
  // Team 100. JEDER Teilnehmer trägt runes (volle Vertragsform), spells, items,
  // KDA und Schaden — anonyme Namen, deterministische Werte (Index-Arithmetik,
  // keine Zufallsanteile, Snapshot-stabil). Champions/Items/Runen beschränken
  // sich auf den Preview-Katalog des mock-bootstrap.
  function matchDetailFixture() {
    const gameId = 9_000_001;
    // (championId, keystone-Paket) — Patchwork aus den zwei verfügbaren Bäumen.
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
    // Team 100 (Zeptarus' Team) gewinnt — Sieg/Niederlage-Chips beider Blöcke.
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

  // Minimal-Timeline zu matchDetailFixture: je Teilnehmer eine deterministische
  // Skill-Reihenfolge (erste ~12 Level-Ups; fullSkillOrder im Frontend füllt
  // auf 18 auf) plus zwei Item-Käufe für den Itemverlauf. Form wie
  // get_match_timeline (participants keyed by participantId als String).
  function matchTimelineFixture() {
    const participants = {};
    for (let i = 1; i <= 10; i++) {
      // Drei einfache Muster (Q-first, W-first, E-first) im Kreis — R fehlt
      // bewusst, damit der fullSkillOrder-Fallback (R auf 6/11/16) sichtbar
      // geprüft wird.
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

  // V5-Timeline (Riot-Web-API-Vertrag aus riot_api.rs parse_v5_timeline): je
  // participantId eine Gold-Kurve (Sekunden → Gold) plus Kill-Events beim
  // Killer. Für die Profil-Gold-Kurven-Ansicht — bewusst überschaubar:
  // 8 Punkte, 1 Kill. Der eigene Spieler (Zeptarus, ADC) ist participantId 4.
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

  // Saison-Ränge für den Profil-Kopf-Stripe: aktueller Solo-Stand plus zwei
  // frühere Season-Endstände (Contract von get_season_ranks in game_watcher.rs).
  // Ab dem Season-Stripe-Redesign zusätzlich FLEX je Jahr — Solo und Flex
  // getrennt (Plan 2026-09-08, Michel bestätigt); `current` markiert die
  // laufende Season, frühere Jahre sind END-Stände.
  function seasonRanksFixture() {
    return [
      { queue: "solo", season: "2026", tier: "PLATINUM", division: "IV", wins: 142, losses: 110, current: true },
      { queue: "flex", season: "2026", tier: "EMERALD", division: "IV", wins: 64, losses: 68, current: true },
      { queue: "solo", season: "2025", tier: "GOLD", division: "I", current: false },
      { queue: "flex", season: "2025", tier: "SILVER", division: "II", current: false },
      { queue: "solo", season: "2024", tier: "GOLD", division: "III", current: false },
    ];
  }

  // Anonyme Sammlungs-Fixture (Contract von get_collection): Skin-IDs folgen
  // der DDragon-Regel championId*1000+num, Namen/Rarity wie der CDragon-Cache
  // sie liefert; Splash-URLs baut das Frontend aus championId+num.
  function collectionFixture() {
    return {
      totalSkins: 1700,
      skins: [
        { skinId: 103014, championId: 103, num: 14, name: "Star Guardian Ahri", rarity: "epic", chromas: 8 },
        { skinId: 103027, championId: 103, num: 27, name: "Spirit Blossom Ahri", rarity: "legendary" },
        { skinId: 222004, championId: 222, num: 4, name: "Star Guardian Jinx", rarity: "epic", chromas: 6 },
        { skinId: 222040, championId: 222, num: 40, name: "Prestige Battle Cat Jinx", rarity: "legendary" },
        { skinId: 51011, championId: 51, num: 11, name: "Pulsefire Caitlyn", rarity: "epic" },
        { skinId: 86013, championId: 86, num: 13, name: "God-King Garen", rarity: "legendary" },
      ],
      // „Alle Skins anzeigen": kleiner Gesamtkatalog (Contract V12) — Besitz
      // plus einige NICHT besessene Einträge mit echter CDragon-Rarity.
      catalog: [
        { skinId: 103014, championId: 103, num: 14, name: "Star Guardian Ahri", rarity: "epic", chromas: 8 },
        { skinId: 103027, championId: 103, num: 27, name: "Spirit Blossom Ahri", rarity: "legendary" },
        { skinId: 103016, championId: 103, num: 16, name: "Prestige K/DA Ahri", rarity: "mythic" },
        { skinId: 103042, championId: 103, num: 42, name: "K/DA ALL OUT Ahri", rarity: "epic", chromas: 5 },
        { skinId: 222004, championId: 222, num: 4, name: "Star Guardian Jinx", rarity: "epic", chromas: 6 },
        { skinId: 222040, championId: 222, num: 40, name: "Prestige Battle Cat Jinx", rarity: "legendary" },
        { skinId: 222013, championId: 222, num: 13, name: "Odyssey Jinx", rarity: "epic" },
        { skinId: 51011, championId: 51, num: 11, name: "Pulsefire Caitlyn", rarity: "epic" },
        { skinId: 51013, championId: 51, num: 13, name: "Arcade Caitlyn", rarity: "epic", chromas: 3 },
        { skinId: 86013, championId: 86, num: 13, name: "God-King Garen", rarity: "legendary" },
        { skinId: 86014, championId: 86, num: 14, name: "Demacia Vice Garen", rarity: "epic" },
      ],
      // Icons gemischt: angereicherte Form ({id, img} vom CDragon-latest-Pfad)
      // UND nackte IDs (DDragon-Fallback) — beide Render-Pfade bleiben geprüft.
      icons: [
        { id: 29, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/29.jpg" },
        { id: 10, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/10.jpg" },
        { id: 7, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/7.jpg" },
        23, 5062, 20,
      ],
      // Ward-/Emote-Einträge in der angereicherten Backend-Form (Contract V13):
      // group = CDragon-description (Gruppierung), img bleibt im Preview weg
      // (Monogramm-/Hydrate-Pfad wird mitgeprüft).
      wards: [
        { id: 1, name: "Bat-o-lantern Ward", group: "Harrowing 2012" },
        { id: 6, name: "Deathbloom Ward", group: "Harrowing 2012" },
      ],
      emotes: [{ id: 1547, name: "Mastery 7" }, { id: 2, name: "Nice Try" }, { id: 3, name: "GG" }],
    };
  }

  window.__LOLCOMPANION_PREVIEW_FIXTURES__ = Object.freeze({
    scenarios,
    profileStats: Object.freeze(profileStatsFixture()),
    rankHistorySolo: Object.freeze(rankHistorySoloFixture()),
    ownProfile: Object.freeze(ownProfileFixture()),
    matchDetail: Object.freeze(matchDetailFixture()),
    matchTimeline: Object.freeze(matchTimelineFixture()),
    matchTimelineV5: Object.freeze(matchTimelineV5Fixture()),
    seasonRanks: Object.freeze(seasonRanksFixture()),
    collection: Object.freeze(collectionFixture()),
    tierListTop20: Object.freeze(tierListTop20Fixture()),
    // Frischer Arena-Auswahl-Snapshot für Overlay-Tests (previewRuntime.emit).
    augmentSelectionSnapshot,
    augmentSelectionEvents,
    // AppStorage-Seeds je Szenario (mock-bootstrap spielt sie vor dem Boot ein).
    storageSeeds: Object.freeze({ "saved-profile": Object.freeze(savedProfileStorageFixture()) }),
    seeds: Object.freeze({
      "ingame-early": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-augment-choice": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-mid": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-late": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-gold-short": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-full-build": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-visible": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-jinx": { championId: 222, champion: "Jinx", items: [3032, 3006, 3031, 3085] },
    }),
    // Kommandos, die in diesem Szenario absichtlich fehlschlagen. Damit wird
    // der Fehlerpfad der UI pruefbar, ohne den Mock global unzuverlaessig zu
    // machen. Anders als unbekannte Kommandos ist das ein erwarteter Fehler
    // und wird deshalb nicht als Mock-Luecke geloggt.
    failures: Object.freeze({
      "degraded-backend": Object.freeze({
        fetch_recommendations: "preview backend unavailable (simulated)",
        fetch_tier_list: "preview backend unavailable (simulated)",
        get_mayhem_tiers: "preview backend unavailable (simulated)",
      }),
    }),
  });
})();
