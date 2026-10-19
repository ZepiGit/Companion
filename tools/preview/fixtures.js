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

  // Rohe Spellkeys wie summonerSpells.*.rawDisplayName der Live Client API.
  function rawSpell(name) { return `GeneratedTip_SummonerSpell_Summoner${name}_DisplayName`; }

  // Synthetischer Zehner-Roster (5 ORDER, 5 CHAOS) im Shape von
  // ActiveLiveSnapshot.players (ui/tauri-types.d.ts); Rust: live_client.rs
  // player_summary. Deterministisch, keine realen Spielerprofile. Das eigene
  // Inventar entspricht exakt `items` (leer => []), Fremdinventare sind
  // synthetisch; `itemGold` ist ein eigener Wert und wird nie aus Items gerechnet.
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
    // Eigener Platz im ORDER-Team folgt der übergebenen Rolle (Standard MID).
    const meIndex = LIVE_ROLES.includes(meRole) ? LIVE_ROLES.indexOf(meRole) : 2;
    // Nur IDs aus dem Preview-Katalog (ui/tests/fixtures/items-preview-16.18.1.json),
    // damit der Itemvergleich vollständige Summen statt „unvollständig“ zeigt.
    const baseItems = [1001, 3006, 6653, 3020];
    return ["ORDER", "CHAOS"].flatMap((team, teamIndex) => LIVE_ROSTER[team].map(([name, slug], slot) => {
      const index = teamIndex * 5 + slot;
      const me = team === "ORDER" && slot === meIndex;
      const inventory = me
        ? items.map((id, itemSlot) => ({ id, count: 1, slot: itemSlot }))
        : [
            ...baseItems.slice(0, 1 + (index % 4)).map((id, itemSlot) => ({ id, count: 1, slot: itemSlot })),
            // Stapelbares Katalogitem (count > 1) statt Trank/Trinket, die dem Katalog fehlen.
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

  // Skill-Level (Q/W/E/R) plausibel zum Championlevel; R erst ab 6/11/16.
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

  // Events exakt in der Form, die minimap_events (live_client.rs) emittiert:
  // {id,name,time,dragon,inhib,killerTeam,inhibTeam,inhibLane}. Dragon/Baron
  // tragen inhib "" und null/null; inhibTeam ist das Gebäudeteam (nicht der
  // Killer): Barracks_T1_C1 → ORDER/mid. Alle Zeiten <= gameTime.
  function liveEvents(gameTime) {
    return [
      { id: 1, name: "DragonKill", time: Math.max(0, gameTime - 140), dragon: "Infernal", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null },
      { id: 2, name: "BaronKill", time: Math.max(0, gameTime - 120), dragon: "", inhib: "", killerTeam: "CHAOS", inhibTeam: null, inhibLane: null },
      { id: 3, name: "InhibKilled", time: Math.max(0, gameTime - 60), dragon: "", inhib: "Barracks_T1_C1", killerTeam: "CHAOS", inhibTeam: "ORDER", inhibLane: "mid" },
    ];
  }

  // Ein einziger Rust-gleicher Live-Shape für alle aktiven Preview-Szenarien.
  // Generische Szenarien sind explizite Rift-Fixtures; andere Modi übergeben
  // `options` (mode/gameMode/queueId/mapId/gameId/Spells …), damit Roster,
  // Positionen, eigene Spells und mapNumber (unabhängig von mapId) mitziehen.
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
      // gameData.mapNumber der Live Client API; darf von mapId abweichen.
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
      players: liveRoster({ champion, items, gameTime, rift: o.mode === "RIFT", meRole: o.meRole, spells: o.spells, mySpells: o.mySpells }),
      // Opt-in: Szenarien mit Overlay-Screenshots behalten bewusst `[]`
      // (ticketkonform "oder []"), damit deren Basisbilder unverändert bleiben.
      events: o.events ? liveEvents(gameTime) : [],
      timerHistoryComplete: false,
      abilities: liveAbilities(level),
      observedAtUnixMs: null,
      evidenceBinding: null,
      hud: null,
      // Historische Preview-Extras (kein Rust-Feld), von Bestandstests genutzt.
      summonerSpells: [4, 32],
      runes: [8112, 8126, 8137, 8135, 8009, 9104, 5005, 5008, 5011],
    };
  }

  // Arena-Champion-Kontrollwert aus der aufgezeichneten Quelle (=9.59 %),
  // unverändert als Anteil 0..1.
  const ARENA_PICK_RATE = 0.09594457988939763;

  // Reine Preview-Daten, keine Behauptung über echte Angebote oder Bewertungen.
  // Drei Karten mit Performance-Basislabels; Seltenheit und WR spielen keine Rolle.
  function augmentSelectionSnapshot(revision = 3, stage = "visible", mode = "arena", generation = 1) {
    const variant = "standard";
    // tierId ist literale Quellrow-Fixture je Karte (Blitz 1..5), nie aus dem Label gerechnet.
    const card = (slot, x, key, name, tier, tierId, scope = "champion") => ({
      slot, key, rawSourceKey: null, localizedName: name, rarity: null, actionKind: "unknown",
      currentLevel: null, offeredLevel: null,
      cardRectPx: { x, y: 180, width: 323, height: 530 }, identityConfidence: key ? 1 : 0,
      // Pickrate (Anteil 0..1) trägt wie im Producer nur die Arena-
      // Championpopulation; Mayhem/allgemein echtes null.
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
    if (stage === "unknown") {
      snapshot.choices[2] = card(2, 1154, "", "–", null, null);
      snapshot.offerRevision = 2;
    }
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
      ...livePayload(103, "Ahri", 900, [], 360, {
        mode: "MAYHEM", gameMode: "KIWI", queueId: 2400, mapId: 12, mapNumber: 12,
        gameId: 900022, sessionKey: "preview-mayhem-1",
      }),
      runes: [],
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

  // Vollständiges T1.3-Envelope wie loadscreen_manager::payload. Ein Replay
  // derselben Momentaufnahme verlängert weder Generation noch Revision.
  function loadingEnvelope(revision, players) {
    return { active: true, generation: 1, revision, lifecycle: "loading", presentation: "visible",
      reason: null, mode: "CLASSIC", mapId: 11, players };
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

  // Gegnerischer Jungler (Preview): reine Daten, keine echten Beobachtungen.
  // Der Mock baut Snapshots zur Laufzeit (Frische hängt an der Uhr) mit diesem
  // Builder; variant wählt den Anzeigezustand, alles andere sind Overrides.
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

  // ---- W2-Overlay-Fixtures (T2.9) -------------------------------------------
  // Deterministische Draw-Fixtures für Itemdiff, Wards, Inhibitor- und
  // Heilrelikt-Timer. Keine laufende Spieluhr: Tests bewegen den Zustand über
  // die Builder in `w2` (exportiert als __LOLCOMPANION_PREVIEW_FIXTURES__.w2) und
  // previewRuntime.emit/relic.set. Jeder Live-Builder liefert raw numerisches
  // mapNumber === mapId, positive gameId, nichtleeren sessionKey,
  // mapTerrain "Default", gültigen HUD und observedAtUnixMs. Wanduhrfrische:
  // Szenarioeinträge sind Funktionen ({nowMs}) => payload, die der Mock erst
  // beim Emit aufruft. Negativproben ändern genau eine Voraussetzung, z. B.
  // w2.relicLive({ mapNumber: null }) oder w2.inhibSr({ hud: { gameForeground: false } }).
  // Alle Relic-Snapshots sind ausdrücklich synthetisch: keine Aussage über echte
  // Bildschirmerkennung (WGC).
  const W2_HUD_MAP11 = Object.freeze({
    gameClientRectPx: Object.freeze({ x: 0, y: 0, width: 1920, height: 1080 }),
    gameForeground: true, flipMinimap: false, minimapScaleMilli: 1000, globalScaleMilli: 1000,
  });
  // Vermessenes Map12-Profil (MinimapGeometry.MAP12_MEASURED_PROFILE,
  // Key 12:Default:2560:1440:1470:550:0): Geometrie ohne Nutzerkalibrierung.
  const W2_HUD_MAP12_MEASURED = Object.freeze({
    gameClientRectPx: Object.freeze({ x: 0, y: 0, width: 2560, height: 1440 }),
    gameForeground: true, flipMinimap: false, minimapScaleMilli: 1470, globalScaleMilli: 550,
  });
  // Explizit alte Epochzeit (2023-11-14T22:13:20Z) für Stale-Proben.
  const W2_STALE_OBSERVED_AT_UNIX_MS = 1700000000000;
  const W2_CONTEXT = Object.freeze({
    sr: Object.freeze({ mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, gameId: 900031, sessionKey: "preview-w2-sr-a", hud: W2_HUD_MAP11 }),
    wardsA: Object.freeze({ mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, gameId: 900032, sessionKey: "preview-w2-wards-a", hud: W2_HUD_MAP11 }),
    wardsB: Object.freeze({ mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, gameId: 900033, sessionKey: "preview-w2-wards-b", hud: W2_HUD_MAP11 }),
    aram: Object.freeze({ mode: "ARAM", gameMode: "ARAM", queueId: 450, mapId: 12, gameId: 900034, sessionKey: "preview-w2-aram-a", hud: W2_HUD_MAP12_MEASURED }),
    relic: Object.freeze({ mode: "ARAM", gameMode: "ARAM", queueId: 450, mapId: 12, gameId: 900035, sessionKey: "preview-w2-relic-a", hud: W2_HUD_MAP12_MEASURED }),
  });
  // Stabile Spielerkeys je Team; eigener Spieler ist ORDER Slot 3 (Ahri, MID).
  const W2_PLAYERS = Object.freeze({
    ORDER: Object.freeze([["W2Ally1#EUW", "Garen", "TOP"], ["W2Ally2#EUW", "LeeSin", "JUNGLE"], ["Zeptarus#EUW", "Ahri", "MID"],
      ["W2Ally4#EUW", "Ezreal", "ADC"], ["W2Ally5#EUW", "Janna", "SUPPORT"]]),
    CHAOS: Object.freeze([["W2Enemy1#EUW", "Jax", "TOP"], ["W2Enemy2#EUW", "Hecarim", "JUNGLE"], ["W2Enemy3#EUW", "Yasuo", "MID"],
      ["W2Enemy4#EUW", "Caitlyn", "ADC"], ["W2Enemy5#EUW", "Lulu", "SUPPORT"]]),
  });
  const W2_ME_KEY = "Zeptarus#EUW";
  const inv = (...entries) => entries.map(([id, count, slot]) => ({ id, count, slot }));

  // Zehn Spieler im ActiveLiveSnapshot.players-Shape. `items[key]` = Inventar
  // oder null (unbekannt); `kills[key]` überschreibt Kills; `order` ist die
  // Ausgabereihenfolge der Keys (Default ORDER 1..5, CHAOS 1..5).
  function w2Players({ items = {}, kills = {}, order = null, rift = true, gameTime = 900 } = {}) {
    const level = Math.max(1, Math.min(18, Math.floor(gameTime / 60)));
    const rows = ["ORDER", "CHAOS"].flatMap((team, teamIndex) => W2_PLAYERS[team].map(([key, champion, role], slot) => {
      const index = teamIndex * 5 + slot;
      const own = Object.prototype.hasOwnProperty.call(items, key) ? items[key] : [];
      return {
        champion, team, position: rift ? role : null, level, respawn: 0,
        itemGold: 0, key, isMe: key === W2_ME_KEY, championKey: champion,
        kills: Object.prototype.hasOwnProperty.call(kills, key) ? kills[key] : index % 4,
        deaths: (index + 1) % 3, assists: index % 5, wardScore: 10 + index,
        spells: [rawSpell("Flash"), rawSpell(role === "JUNGLE" ? "Smite" : "Heal")],
        items: own === null ? null : own.map((item) => ({ ...item })),
      };
    }));
    if (!order) return rows;
    return order.map((key) => rows.find((row) => row.key === key));
  }

  // Gemeinsamer W2-Live-Shape: livePayload-Basis + W2-Kontext + HUD/Frische.
  // Restliche Optionen überschreiben das Ergebnis zuletzt (Negativproben);
  // `hud` wird feldweise über den Kontext-HUD gelegt, `hud: null` entfernt ihn.
  function w2Live(context, { gameTime = 900, players = null, events = [], observedAtUnixMs = Date.now(), hud = undefined, ...overrides } = {}) {
    const roster = players || w2Players({ rift: context.mode === "RIFT", gameTime });
    const me = roster.find((row) => row && row.isMe);
    const ownItems = me && Array.isArray(me.items) ? me.items.map((item) => item.id) : [];
    const base = livePayload(103, "Ahri", 1200, ownItems, gameTime, {
      mode: context.mode, gameMode: context.gameMode, queueId: context.queueId, mapId: context.mapId, mapNumber: context.mapId,
      gameId: context.gameId, sessionKey: context.sessionKey, role: context.mode === "RIFT" ? "MID" : null,
      position: context.mode === "RIFT" ? "MID" : null,
    });
    return {
      ...base,
      mapTerrain: "Default",
      hud: hud === null ? null : { ...context.hud, gameClientRectPx: { ...context.hud.gameClientRectPx }, ...(hud || {}) },
      inventory: me && Array.isArray(me.items) ? me.items.map(({ id, count }) => ({ id, count })) : [],
      players: roster,
      events: events.map((event) => ({ ...event })),
      observedAtUnixMs,
      runes: [],
      ...overrides,
    };
  }

  // Itemdiff: Teamsummen bleiben in allen Varianten gleich (ORDER 16200,
  // CHAOS 16100 nach DD-gold.total des Preview-Katalogs 16.18.1), während
  // Slots, Items, Counts, Kills oder Reihenfolge wechseln.
  const W2_ITEMS_BASE = Object.freeze({
    "W2Ally1#EUW": inv([3006, 1, 0], [1055, 1, 1]),
    "W2Ally2#EUW": inv([6653, 1, 0], [1029, 2, 1]),
    [W2_ME_KEY]: inv([3089, 1, 0], [3020, 1, 1], [1052, 1, 2]),
    "W2Ally4#EUW": inv([3031, 1, 0], [1038, 1, 1]),
    "W2Ally5#EUW": inv([3108, 1, 0], [1028, 1, 1]),
    "W2Enemy1#EUW": inv([3074, 1, 0]),
    "W2Enemy2#EUW": inv([6631, 1, 0], [1036, 1, 1]),
    "W2Enemy3#EUW": inv([3031, 1, 0], [3006, 1, 1]),
    "W2Enemy4#EUW": inv([3032, 1, 0], [1055, 1, 1]),
    "W2Enemy5#EUW": inv([3067, 1, 0], [1006, 1, 1]),
  });
  const W2_ITEM_VARIANTS = Object.freeze({
    base: {},
    // Gleiche Items, andere Slots.
    slots: { "W2Ally1#EUW": inv([1055, 1, 0], [3006, 1, 3]), "W2Enemy3#EUW": inv([3006, 1, 2], [3031, 1, 4]) },
    // Gleichteures anderes Item (3006 → 3020, beide 1100).
    swap: { "W2Ally1#EUW": inv([3020, 1, 0], [1055, 1, 1]), "W2Enemy3#EUW": inv([3031, 1, 0], [3020, 1, 1]) },
    // Count statt Einzelstück (2×1029 ↔ 1×1018, beide 600).
    count: { "W2Ally2#EUW": inv([6653, 1, 0], [1018, 1, 1]) },
  });
  const W2_KILLS_BASE = Object.freeze({ "W2Ally1#EUW": 3, "W2Ally2#EUW": 1, [W2_ME_KEY]: 4, "W2Ally4#EUW": 2, "W2Ally5#EUW": 0,
    "W2Enemy1#EUW": 2, "W2Enemy2#EUW": 3, "W2Enemy3#EUW": 1, "W2Enemy4#EUW": 4, "W2Enemy5#EUW": 0 });
  const W2_KILLS_ALT = Object.freeze({ ...W2_KILLS_BASE, "W2Ally1#EUW": 5, "W2Enemy4#EUW": 6 });
  // items({variant:'base'|'slots'|'swap'|'count', kills:'base'|'alt', order:'base'|'swapped',
  //        unknownKey:<Spielerkey mit Inventar null>, ...w2Live-Optionen})
  function w2Items({ variant = "base", kills = "base", order = "base", unknownKey = null, ...options } = {}) {
    if (!Object.prototype.hasOwnProperty.call(W2_ITEM_VARIANTS, variant)) throw new Error(`Unknown W2 item variant: ${variant}`);
    const items = { ...W2_ITEMS_BASE, ...W2_ITEM_VARIANTS[variant] };
    if (unknownKey !== null) items[unknownKey] = null;
    const keys = ["ORDER", "CHAOS"].flatMap((team) => W2_PLAYERS[team].map(([key]) => key));
    const players = w2Players({
      items, kills: kills === "alt" ? W2_KILLS_ALT : W2_KILLS_BASE, gameTime: 900,
      // Vertauschte eigene Reihenfolge: Ally1/Ally2 tauschen die Zeilen.
      order: order === "swapped" ? [keys[1], keys[0], ...keys.slice(2)] : null,
    });
    return w2Live(W2_CONTEXT.sr, { gameTime: 900, players, ...options });
  }

  // Wards: Session A mit stabilen Keys. Eigener Spieler trägt 2055 mit
  // `controlWards` (2→1→0) oder null (Inventar unbekannt). Ally1 hält 3868
  // (KEIN Supportitem) und bleibt zählbar; Ally5 hält 3865 (Supportitem).
  // wards({controlWards: 2|1|0|null, session: 'A'|'B', ...w2Live-Optionen})
  function w2Wards({ controlWards = 2, session = "A", ...options } = {}) {
    const items = {
      "W2Ally1#EUW": inv([3868, 1, 0], [2055, 1, 1]),
      "W2Ally2#EUW": inv([6653, 1, 0], [2055, 1, 3]),
      [W2_ME_KEY]: controlWards === null ? null : inv([3089, 1, 0], [3020, 1, 1], ...(controlWards > 0 ? [[2055, controlWards, 2]] : [])),
      "W2Ally4#EUW": inv([3031, 1, 0]),
      "W2Ally5#EUW": inv([3865, 1, 0], [2055, 1, 1]),
      "W2Enemy1#EUW": inv([3074, 1, 0], [2055, 2, 1]),
    };
    const context = session === "B" ? W2_CONTEXT.wardsB : W2_CONTEXT.wardsA;
    return w2Live(context, { gameTime: 600, players: w2Players({ items, gameTime: 600 }), ...options });
  }

  // Normalisierte Inhibitor-Events wie live_client.rs minimap_events: inhibTeam
  // ist das Gebäudeteam, inhibLane top|mid|bot. Bei gameTime 900:
  // CHAOS top aktiv bis 1000, ORDER bot aktiv bis 950, CHAOS mid Kill+Respawn
  // gleichzeitig (Respawn gewinnt), ORDER mid Kill 300 → Respawn 600.
  function w2InhibSrEvents() {
    const ev = (id, name, time, inhib, killerTeam, inhibTeam, inhibLane) => ({ id, name, time, dragon: "", inhib, killerTeam, inhibTeam, inhibLane });
    return [
      { id: 1, name: "DragonKill", time: 420, dragon: "Infernal", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null },
      ev(2, "InhibKilled", 300, "Barracks_T1_C1", "CHAOS", "ORDER", "mid"),
      ev(3, "InhibRespawned", 600, "Barracks_T1_C1", null, "ORDER", "mid"),
      ev(4, "InhibKilled", 650, "Barracks_T1_R1", "CHAOS", "ORDER", "bot"),
      ev(5, "InhibKilled", 700, "Barracks_T2_L1", "ORDER", "CHAOS", "top"),
      ev(6, "InhibKilled", 800, "Barracks_T2_C1", "ORDER", "CHAOS", "mid"),
      ev(7, "InhibRespawned", 800, "Barracks_T2_C1", null, "CHAOS", "mid"),
    ];
  }
  // inhibSr({gameTime, events, ...w2Live-Optionen})
  function w2InhibSr({ gameTime = 900, events = w2InhibSrEvents(), ...options } = {}) {
    return w2Live(W2_CONTEXT.sr, { gameTime, events, players: w2Players({ items: W2_ITEMS_BASE, gameTime }), ...options });
  }

  // ARAM/Mayhem: nur Mid-Inhibitoren. Bei gameTime 500 ist CHAOS mid aktiv
  // bis 700; ORDER mid wurde gekillt und respawnt.
  function w2InhibAramEvents() {
    const ev = (id, name, time, inhib, killerTeam, inhibTeam) => ({ id, name, time, dragon: "", inhib, killerTeam, inhibTeam, inhibLane: "mid" });
    return [
      ev(1, "InhibKilled", 120, "Barracks_T1_C1", "CHAOS", "ORDER"),
      ev(2, "InhibRespawned", 420, "Barracks_T1_C1", null, "ORDER"),
      ev(3, "InhibKilled", 400, "Barracks_T2_C1", "ORDER", "CHAOS"),
    ];
  }
  // inhibAram({gameMode:'ARAM'|'KIWI', queueId:450|720|2400|3270, gameTime, events, ...w2Live-Optionen})
  function w2InhibAram({ gameMode = "ARAM", queueId = gameMode === "KIWI" ? 2400 : 450, gameTime = 500, events = w2InhibAramEvents(), ...options } = {}) {
    const context = { ...W2_CONTEXT.aram, gameMode, queueId, mode: gameMode === "KIWI" ? "MAYHEM" : "ARAM" };
    return w2Live(context, { gameTime, events, players: w2Players({ rift: false, gameTime }), ...options });
  }

  // Heilrelikt-Zeilen (relic_tracker.rs RelicTimer). countdown: heal:1
  // beobachtete Present→Absent-Flanke bei 110 → nextSpawn 110+2.5+90 = 202.5;
  // unknown: derselbe Platz ist unsicher geworden, die Zahl verschwindet.
  function w2RelicRows(variant = "countdown") {
    const row = (id, state, pickupGameTime = null, nextSpawnGameTime = null, assumption = null) => ({ id, state, pickupGameTime, nextSpawnGameTime, assumption });
    const first = variant === "unknown" ? row("heal:1", "unknown") : row("heal:1", "absent", 110, 202.5, "wiki-beam-2.5s");
    return [first, row("heal:2", "present"), row("heal:3", "present"), row("heal:4", "unknown")];
  }
  // relicSnapshot({revision, sessionKey, status, reason, relics, observedAtUnixMs})
  // Exakter RelicTimersSnapshot-Shape, ohne zusätzliche Felder.
  function w2RelicSnapshot({ revision = 2, sessionKey = W2_CONTEXT.relic.sessionKey, status = "tracking", reason = null, relics = w2RelicRows("countdown"), observedAtUnixMs = Date.now() } = {}) {
    return { schemaVersion: 1, sessionKey, revision, status, reason, relics: relics.map((relic) => ({ ...relic })), observedAtUnixMs };
  }
  // Default-Snapshot wie RelicTimersSnapshot::default (off, Revision 0).
  function w2RelicDefault() {
    return w2RelicSnapshot({ revision: 0, sessionKey: null, status: "off", relics: w2RelicRows("unknown").map(({ id }) => ({ id, state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null })), observedAtUnixMs: null });
  }
  // relicLive({gameTime, ...w2Live-Optionen}); gameTime 150 → heal:1 noch 52.5 s.
  function w2RelicLive({ gameTime = 150, ...options } = {}) {
    return w2Live(W2_CONTEXT.relic, { gameTime, players: w2Players({ rift: false, gameTime }), ...options });
  }

  // ---- W3: eigene statische Jungle-Route (T3.5) -----------------------------
  // get_jungle_route-Antworten exakt nach championKey/side (Rust-camelCase-Shape).
  // Steps = öffentliches Blitz-junglePaths-Beispiel (spec-jungle-route.md:58-95).
  // fetchedAtUnixMs ist eine ausdrücklich SYNTHETISCHE Fixturezeit, kein Lauf-,
  // Patch- oder Frischenachweis. Kein realer HTTP-Abruf im Mock.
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
  const JUNGLE_ROUTE_CONTEXT = Object.freeze({
    blue: Object.freeze({ mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, gameId: 900041, sessionKey: "preview-jungle-route-blue", hud: W2_HUD_MAP11 }),
    red: Object.freeze({ mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, gameId: 900042, sessionKey: "preview-jungle-route-red", hud: W2_HUD_MAP11 }),
  });
  // Zehn Spieler; genau ein isMe: eigener LeeSin im JUNGLE-Slot des Teams der
  // Seite (ORDER = blue, CHAOS = red) mit rohen Spellkeys Flash + Smite.
  function jungleRoutePlayers(side, gameTime) {
    const ownTeam = side === "red" ? "CHAOS" : "ORDER";
    return w2Players({ gameTime }).map((row) => {
      const own = row.team === ownTeam && row.position === "JUNGLE";
      if (row.isMe) return { ...row, isMe: false, key: "W2Ally3#EUW" };
      // Rot: der blaue Bestandsjungler LeeSin tauscht mit Hecarim (kein Doppelpick).
      if (side === "red" && row.team === "ORDER" && row.position === "JUNGLE") return { ...row, champion: "Hecarim", championKey: "Hecarim" };
      if (!own) return row;
      return { ...row, key: W2_ME_KEY, isMe: true, champion: "LeeSin", championKey: "LeeSin",
        spells: [rawSpell("Flash"), rawSpell("Smite")] };
    });
  }
  // routeLive({side:'blue'|'red', gameTime, ...w2Live-Optionen}); Negativproben
  // ändern genau eine Voraussetzung, z. B. routeLive({ mapNumber: "11" }).
  function jungleRouteLive({ side = "blue", gameTime = 100, ...options } = {}) {
    return w2Live(JUNGLE_ROUTE_CONTEXT[side], {
      gameTime, players: jungleRoutePlayers(side, gameTime),
      championId: 64, champion: "LeeSin", team: side === "red" ? "CHAOS" : "ORDER", role: "JUNGLE", position: "JUNGLE",
      ...options,
    });
  }

  const w2 = Object.freeze({
    HUD_MAP11: W2_HUD_MAP11, HUD_MAP12_MEASURED: W2_HUD_MAP12_MEASURED,
    STALE_OBSERVED_AT_UNIX_MS: W2_STALE_OBSERVED_AT_UNIX_MS, CONTEXT: W2_CONTEXT, ME_KEY: W2_ME_KEY,
    ARENA_PICK_RATE,
    live: w2Live, players: w2Players,
    items: w2Items, wards: w2Wards,
    inhibSr: w2InhibSr, inhibSrEvents: w2InhibSrEvents,
    inhibAram: w2InhibAram, inhibAramEvents: w2InhibAramEvents,
    relicLive: w2RelicLive, relicRows: w2RelicRows, relicSnapshot: w2RelicSnapshot, relicDefault: w2RelicDefault,
  });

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
      ["live", livePayload(103, "Ahri", 1800, [6653], 1500, { events: true })],
    ],
    "ingame-late": [
      zeptarusIdentity(),
      ["live", livePayload(103, "Ahri", 2400, [6653, 3020], 2400, { events: true })],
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
    // Gegnerischer Jungler: Rift-Partie bei 15:00. Der Mock ersetzt den
    // null-Platzhalter durch einen frischen Snapshot (variant per ?jungle=…).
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
    // W2-Draw-Szenarien (T2.9): Funktionseinträge baut der Mock erst beim Emit
    // ({nowMs, revision}), damit observedAtUnixMs wanduhrfrisch ist und jede
    // relic-timers-Zeile die nächste Mock-Revision trägt. Ereignisfolgen
    // bewegen Tests über __LOLCOMPANION_PREVIEW_FIXTURES__.w2 + previewRuntime.
    "overlay-w2-items": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2Items({ observedAtUnixMs: nowMs })],
    ],
    "overlay-w2-wards": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2Wards({ controlWards: 2, observedAtUnixMs: nowMs })],
    ],
    "overlay-w2-inhib-sr": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2InhibSr({ observedAtUnixMs: nowMs })],
    ],
    "overlay-w2-inhib-aram": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2InhibAram({ observedAtUnixMs: nowMs })],
    ],
    // Synthetischer Tracking-Snapshot (keine echte WGC-Erkennung): heal:1
    // Pickup 110, nächster Spawn 202.5 unter Wikiannahme; Live bei 150.
    "overlay-w2-relic": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2RelicLive({ observedAtUnixMs: nowMs })],
      ["relic-timers", ({ nowMs, revision }) => w2RelicSnapshot({ revision, observedAtUnixMs: nowMs })],
    ],
    // Voriger Countdown wird Unknown: erst Countdown, dann höhere Revision mit
    // heal:1 unknown (revision vergibt der Mock aufsteigend).
    "overlay-w2-relic-unknown": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2RelicLive({ observedAtUnixMs: nowMs })],
      ["relic-timers", ({ nowMs, revision }) => w2RelicSnapshot({ revision, observedAtUnixMs: nowMs })],
      ["relic-timers", ({ nowMs, revision }) => w2RelicSnapshot({ revision, relics: w2RelicRows("unknown"), observedAtUnixMs: nowMs })],
    ],
    // Höhere Revision, aber explizit alte Epochzeit: darf nichts zeichnen.
    "overlay-w2-relic-stale": [
      zeptarusIdentity(),
      ["live", ({ nowMs }) => w2RelicLive({ observedAtUnixMs: nowMs })],
      ["relic-timers", ({ revision }) => w2RelicSnapshot({ revision, observedAtUnixMs: W2_STALE_OBSERVED_AT_UNIX_MS })],
    ],
    // W3: eigene Route (Opt-in nur per storageSeeds dieser zwei Szenarien). Der
    // Mock tickt live im bestehenden 1-s-Pfad (gameTime+1, frische Beobachtung,
    // stabile Session); ?liveFrozen hält ihn an (TTL-Probe).
    "ingame-jungle-route": [
      zeptarusIdentity(),
      ["live", ({ nowMs, gameTime }) => jungleRouteLive({ side: "blue", gameTime, observedAtUnixMs: nowMs })],
    ],
    "ingame-jungle-route-red": [
      zeptarusIdentity(),
      ["live", ({ nowMs, gameTime }) => jungleRouteLive({ side: "red", gameTime, observedAtUnixMs: nowMs })],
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
    // Design-Handoff 2026-09-04, Referenz 01: In-Game (Rift) mit Jinx — der
    // Champ-Select-Kontext bleibt (Bot-Lane vs. Caitlyn/Lulu), dazu eine
    // laufende Partie im Mid-Game mit fertigem Kraken-Slot.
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
        summonerSpells: [4, 7],
      }],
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
    // Terminale Session: gleicher Producervertrag, explizit leeres Roster.
    "loading-ended": [
      ["loading-screen", { active: false, generation: 1, revision: 3, lifecycle: "ended", presentation: "hidden",
        reason: "sessionEnded", mode: "CLASSIC", mapId: 11, players: [] }],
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

  function jungleRouteSeed() {
    const always = { mode: "always", key: "Tab" };
    return {
      jungleRoute_v1: "1",
      overlayHold_v1: JSON.stringify({ panel: always, skills: always, itemdiff: always, wards: always, timers: always,
        inhibitors: always, jungler: always, mayhem: always, "jungle-route": always }),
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
    seasonRanks: Object.freeze(seasonRanksFixture()),
    collection: Object.freeze(collectionFixture()),
    tierListTop20: Object.freeze(tierListTop20Fixture()),
    // Frischer Arena-Auswahl-Snapshot für Overlay-Tests (previewRuntime.emit).
    augmentSelectionSnapshot,
    augmentSelectionEvents,
    // W2-Builder für Positiv-/Einzelvoraussetzungs-Negativproben (siehe oben).
    w2,
    // W3-Route: Antworten je championKey/side und Live-Builder (siehe oben).
    jungleRouteResponses,
    jungleRouteLive,
    // AppStorage-Seeds je Szenario (mock-bootstrap spielt sie vor dem Boot ein).
    // relicTracker_v1 ist backend-eigen; der Seed entspricht einem vorher
    // gespeicherten Opt-in, den der Mock beim Start wie load_config liest.
    storageSeeds: Object.freeze({
      "saved-profile": Object.freeze(savedProfileStorageFixture()),
      // Wards-Opt-in plus bestehende Always-Holdseeds (seedStorage) und wards
      // ebenfalls always, damit das Panel ohne gehaltene Taste prüfbar ist.
      "overlay-w2-wards": Object.freeze({
        wards_v1: "1",
        overlayHold_v1: JSON.stringify({
          panel: { mode: "always", key: "Tab" }, skills: { mode: "always", key: "Tab" },
          itemdiff: { mode: "always", key: "Tab" }, timers: { mode: "always", key: "Tab" },
          inhibitors: { mode: "always", key: "Tab" },
          jungler: { mode: "always", key: "Tab" }, mayhem: { mode: "always", key: "Tab" },
          wards: { mode: "always", key: "Tab" },
        }),
      }),
      // Route-Opt-in nur hier; dashboard und alle anderen Szenarien bleiben aus.
      // Kein Tracker-Opt-in (jungleTracker_v1 bleibt unberührt).
      "ingame-jungle-route": Object.freeze(jungleRouteSeed()),
      "ingame-jungle-route-red": Object.freeze(jungleRouteSeed()),
      "overlay-w2-relic": Object.freeze({ relicTracker_v1: JSON.stringify({ enabled: true }) }),
      "overlay-w2-relic-unknown": Object.freeze({ relicTracker_v1: JSON.stringify({ enabled: true }) }),
      "overlay-w2-relic-stale": Object.freeze({ relicTracker_v1: JSON.stringify({ enabled: true }) }),
    }),
    seeds: Object.freeze({
      "ingame-early": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-augment-choice": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-mid": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-late": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-gold-short": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-full-build": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-visible": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
    "ingame-jungler": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "ingame-jinx": { championId: 222, champion: "Jinx", items: [3032, 3006, 3031, 3085] },
      "overlay-w2-items": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-w2-wards": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-w2-inhib-sr": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-w2-inhib-aram": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-w2-relic": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-w2-relic-unknown": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
      "overlay-w2-relic-stale": { championId: 103, champion: "Ahri", items: [6653, 3020, 3089] },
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
