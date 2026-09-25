// Standalone-Backend: ersetzt den Rust/Tauri-Kern für die generierten
// Einzeldatei-HTMLs. Bewusst 1:1 an den Contracts der echten Commands/Events
// gehalten — Abweichungen hier sind sofort sichtbare UI-Bugs.
//
// Seeds sind absichtlich identisch zu tools/preview/mock-bootstrap.js
// (seedStorage), damit Preview und Standalone denselben Zustand zeigen.
(function standaloneBackend() {
  "use strict";

  const listeners = new Map();
  const storage = new Map();
  let loadscreenLive = false, loadscreenLiveOnly = false;

  // ---- Seeds -------------------------------------------------------------
  const CHAMP_ID = 103;
  const CHAMP = "Ahri";
  const BUILD_ITEMS = [6653, 3020, 3089];

  storage.set("currentChamp", JSON.stringify({ id: CHAMP_ID, name: CHAMP }));
  storage.set(
    "builds_v2",
    JSON.stringify({
      default: { builds: [{ name: "Preview Build", items: BUILD_ITEMS, off: [] }], active: 0 },
      perChamp: {
        [CHAMP_ID]: { builds: [{ name: "Preview Build", items: BUILD_ITEMS, off: [], fav: true }], active: 0 },
      },
    })
  );
  // Default ist mode:"hold"/Tab — ohne diesen Seed bleiben ALLE Overlay-Panels
  // unsichtbar, bis Tab gehalten wird (holdConfigFor in shared.js).
  storage.set(
    "overlayHold_v1",
    JSON.stringify({
      panel: { mode: "always", key: "Tab" },
      skills: { mode: "always", key: "Tab" },
      itemdiff: { mode: "always", key: "Tab" },
      timers: { mode: "always", key: "Tab" },
      mayhem: { mode: "always", key: "Tab" },
    })
  );
  // renderSkills verlangt die volle 18er-Order, sonst bleibt das Panel leer.
  storage.set(
    "skillOrder_v1",
    JSON.stringify({
      103: {
        order: ["Q", "W", "E", "Q", "Q", "R", "Q", "W", "Q", "W", "R", "W", "W", "E", "E", "R", "E", "E"],
        priority: ["Q", "W", "E"],
      },
    })
  );
  storage.set("mayhemTier_v1", "1"); // Default aus -> Mayhem-Panel sonst nie sichtbar

  // ---- Data-Dragon-Fallback (nur falls CDN offline) -----------------------
  const patch = "15.1.1";
  const item = (id, name, gold, from, final) => ({
    name,
    gold,
    image: id + ".png",
    sr: true,
    from: from || [],
    final: final !== false,
    purchasable: true,
    consumable: false,
  });
  const ITEMS = {
    1055: item(1055, "Doran's Blade", 450),
    1052: item(1052, "Amplifying Tome", 400, [], false),
    1026: item(1026, "Blasting Wand", 850, [], false),
    3108: item(3108, "Fiendish Codex", 900, [1052], false),
    3020: item(3020, "Sorcerer's Shoes", 1100),
    3006: item(3006, "Berserker's Greaves", 1100),
    3158: item(3158, "Ionian Boots of Lucidity", 900),
    3089: item(3089, "Rabadon's Deathcap", 3600, [1026, 1026]),
    3157: item(3157, "Zhonya's Hourglass", 3250, [1026, 1052]),
    3135: item(3135, "Void Staff", 3000, [1026]),
    6653: item(6653, "Liandry's Torment", 3000, [1026, 3108]),
    6656: item(6656, "Everfrost", 2800, [1026, 3108]),
    6617: item(6617, "Moonstone Renewer", 2200, [3108]),
    3504: item(3504, "Ardent Censer", 2300, [3108]),
    3107: item(3107, "Redemption", 2300, [3108]),
    3869: item(3869, "Celestial Opposition", 400),
    3031: item(3031, "Infinity Edge", 3600),
    3085: item(3085, "Runaan's Hurricane", 2600),
    3036: item(3036, "Lord Dominik's Regards", 3000),
    3123: item(3123, "Executioner's Calling", 800, [], false),
    3340: item(3340, "Warding Totem", 0),
    2052: item(2052, "Poro-Snax", 0),
  };
  const CHAMP_META = {
    103: ["Ahri", "Ahri", "the Nine-Tailed Fox"],
    40: ["Janna", "Janna", "the Storm's Fury"],
    222: ["Jinx", "Jinx", "the Loose Cannon"],
    51: ["Caitlyn", "Caitlyn", "the Sheriff of Piltover"],
    15: ["Sivir", "Sivir", "the Battle Mistress"],
    86: ["Garen", "Garen", "The Might of Demacia"],
    64: ["LeeSin", "Lee Sin", "the Blind Monk"],
    157: ["Yasuo", "Yasuo", "the Unforgiven"],
    24: ["Jax", "Jax", "Grandmaster at Arms"],
    81: ["Ezreal", "Ezreal", "the Prodigal Explorer"],
    98: ["Shen", "Shen", "the Eye of Twilight"],
  };
  const CHAMPS = {};
  for (const id of Object.keys(CHAMP_META)) {
    const [slug, name, title] = CHAMP_META[id];
    CHAMPS[id] = { slug, name, title, blurb: "", tags: [], info: {}, stats: {} };
  }
  const RUNE_META = {
    8000: ["Precision", "perk-images/Styles/7201_Precision.png"],
    8100: ["Domination", "perk-images/Styles/7200_Domination.png"],
    8200: ["Sorcery", "perk-images/Styles/7202_Sorcery.png"],
    8300: ["Inspiration", "perk-images/Styles/7203_Whimsy.png"],
    8400: ["Resolve", "perk-images/Styles/7204_Resolve.png"],
    8112: ["Electrocute", "perk-images/Styles/Domination/Electrocute/Electrocute.png"],
    8126: ["Cheap Shot", "perk-images/Styles/Domination/CheapShot/CheapShot.png"],
    8138: ["Eyeball Collection", "perk-images/Styles/Domination/EyeballCollection/EyeballCollection.png"],
    8135: ["Treasure Hunter", "perk-images/Styles/Domination/TreasureHunter/TreasureHunter.png"],
    8229: ["Arcane Comet", "perk-images/Styles/Sorcery/ArcaneComet/ArcaneComet.png"],
    8226: ["Manaflow Band", "perk-images/Styles/Sorcery/ManaflowBand/ManaflowBand.png"],
    8210: ["Transcendence", "perk-images/Styles/Sorcery/Transcendence/Transcendence.png"],
    8237: ["Scorch", "perk-images/Styles/Sorcery/Scorch/Scorch.png"],
    8345: ["Biscuit Delivery", "perk-images/Styles/Inspiration/BiscuitDelivery/BiscuitDelivery.png"],
    8347: ["Cosmic Insight", "perk-images/Styles/Inspiration/CosmicInsight/CosmicInsight.png"],
    8005: ["Press the Attack", "perk-images/Styles/Precision/PressTheAttack/PressTheAttack.png"],
    8009: ["Presence of Mind", "perk-images/Styles/Precision/PresenceOfMind/PresenceOfMind.png"],
    9104: ["Legend: Alacrity", "perk-images/Styles/Precision/LegendAlacrity/LegendAlacrity.png"],
    8014: ["Coup de Grace", "perk-images/Styles/Precision/CoupDeGrace/CoupDeGrace.png"],
  };
  const RUNES = {};
  for (const id of Object.keys(RUNE_META)) RUNES[id] = { name: RUNE_META[id][0], icon: RUNE_META[id][1] };
  const SPELL_META = {
    4: ["Flash", "SummonerFlash"],
    7: ["Heal", "SummonerHeal"],
    14: ["Ignite", "SummonerDot"],
    11: ["Smite", "SummonerSmite"],
    32: ["Mark", "SummonerSnowball"],
    3: ["Exhaust", "SummonerExhaust"],
    12: ["Teleport", "SummonerTeleport"],
    6: ["Ghost", "SummonerHaste"],
    21: ["Barrier", "SummonerBarrier"],
  };
  const SPELLS = {};
  for (const id of Object.keys(SPELL_META)) SPELLS[id] = { name: SPELL_META[id][0], img: SPELL_META[id][1] };

  window.__LOLDATA_FALLBACK__ = { patch, items: ITEMS, champs: CHAMPS, runes: RUNES, spells: SPELLS };

  // ---- Command-Daten -----------------------------------------------------
  const profile = {
    puuid: "preview-local-zeptarus",
    gameName: "Zeptarus",
    tagLine: "EUW",
    level: 215,
    profileIconId: 5062,
    ranked: {
      solo: { tier: "PLATINUM", division: "IV", lp: 73, wins: 142, losses: 110 },
      flex: { tier: "EMERALD", division: "IV", lp: 12, wins: 45, losses: 32 },
    },
    mastery: [
      { championId: 15, points: 693200, level: 7 },
      { championId: 222, points: 351400, level: 7 },
      { championId: 51, points: 202100, level: 6 },
      { championId: 103, points: 197800, level: 6 },
      { championId: 86, points: 92400, level: 5 },
    ],
    matches: [
      { gameId: 1001, queueId: 450, gameMode: "ARAM", championId: 40, kills: 2, deaths: 6, assists: 34, cs: 9, durationSec: 980, gold: 13800, win: true, position: null, items: [3158, 3107, 6617, 3869, 3504, 3108], spells: [4, 32], createdAt: Date.now() - 54000000 },
      { gameId: 1002, queueId: 420, gameMode: "CLASSIC", championId: 222, kills: 10, deaths: 10, assists: 11, cs: 178, durationSec: 1900, gold: 16000, win: true, position: "ADC", items: [3006, 3031, 3085, 3036, 3123, 3340], spells: [4, 7], createdAt: Date.now() - 172800000 },
      { gameId: 1003, queueId: 420, gameMode: "CLASSIC", championId: 51, kills: 3, deaths: 7, assists: 5, cs: 171, durationSec: 1551, gold: 10200, win: false, position: "ADC", items: [3006, 3031, 3085, 3340, 1055], spells: [4, 7], createdAt: Date.now() - 250000000 },
      { gameId: 1004, queueId: 420, gameMode: "CLASSIC", championId: 15, kills: 8, deaths: 3, assists: 14, cs: 210, durationSec: 2100, gold: 17500, win: true, position: "ADC", items: [3006, 3031, 3085, 3036, 3123, 3340], spells: [4, 7], createdAt: Date.now() - 350000000 },
      { gameId: 1005, queueId: 450, gameMode: "ARAM", championId: 103, kills: 12, deaths: 8, assists: 22, cs: 15, durationSec: 1100, gold: 14200, win: true, position: null, items: [3020, 6653, 3089, 3157, 3135, 3108], spells: [4, 14], createdAt: Date.now() - 450000000 },
    ],
  };

  const part = (participantId, teamId, name, championId, k, d, a, cs, gold, dmg, win, puuid, items, spells, primaryStyle, subStyle, perks) => ({
    participantId, teamId, name, championId, kills: k, deaths: d, assists: a, cs, gold,
    damageDealt: dmg, win, puuid, items, spells, runes: { primaryStyle, subStyle, perks },
  });
  const matchDetail = {
    participants: [
      part(1, 100, "Zeptarus#EUW", 40, 2, 6, 34, 9, 13800, 18500, true, "preview-local-zeptarus", [3158, 3107, 6617, 3869, 3504, 3108], [4, 32], 8200, 8300, [8229, 8226, 8210, 8237, 8345, 8347]),
      part(2, 100, "AllyOne#EUW", 86, 8, 4, 12, 145, 14200, 22000, true, null, [3006, 3031, 3085, 3123, 3340], [4, 14], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(3, 100, "AllyTwo#EUW", 64, 6, 5, 18, 120, 13500, 19000, true, null, [3006, 3031, 3085, 3123, 3340], [4, 11], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(4, 100, "AllyThree#EUW", 103, 10, 3, 8, 180, 15800, 28000, true, null, [3020, 6653, 3089, 3157, 3135, 3108], [4, 14], 8100, 8200, [8112, 8126, 8138, 8135, 8226, 8210]),
      part(5, 100, "AllyFour#EUW", 15, 4, 7, 20, 95, 11200, 12000, true, null, [3006, 3031, 3085, 3123, 3340], [4, 7], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(6, 200, "EnemyOne#EUW", 157, 7, 6, 5, 160, 14000, 24000, false, null, [3006, 3031, 3085, 3123, 3340], [4, 14], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(7, 200, "EnemyTwo#EUW", 222, 9, 5, 8, 190, 16500, 30000, false, null, [3006, 3031, 3085, 3036, 3123, 3340], [4, 7], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(8, 200, "EnemyThree#EUW", 51, 5, 8, 10, 155, 12800, 18000, false, null, [3006, 3031, 3085, 3123, 3340], [4, 7], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(9, 200, "EnemyFour#EUW", 24, 6, 7, 9, 140, 13200, 20000, false, null, [3006, 3031, 3085, 3123, 3340], [4, 14], 8000, 8100, [8005, 8009, 9104, 8014, 8126, 8138]),
      part(10, 200, "EnemyFive#EUW", 40, 3, 9, 15, 80, 10500, 11000, false, null, [3158, 3107, 6617, 3869, 3504, 3108], [4, 32], 8200, 8300, [8229, 8226, 8210, 8237, 8345, 8347]),
    ],
  };

  const matchTimeline = {
    participants: {
      1: {
        skills: [{ slot: "Q", t: 65000 }, { slot: "W", t: 130000 }, { slot: "Q", t: 195000 }, { slot: "E", t: 260000 }, { slot: "Q", t: 325000 }, { slot: "R", t: 390000 }],
        items: [{ itemId: 3869, t: 60000, kind: "buy" }, { itemId: 3158, t: 180000, kind: "buy" }, { itemId: 6617, t: 420000, kind: "buy" }, { itemId: 3107, t: 600000, kind: "buy" }],
      },
      4: {
        skills: [{ slot: "Q", t: 60000 }, { slot: "E", t: 120000 }, { slot: "Q", t: 180000 }, { slot: "W", t: 240000 }, { slot: "Q", t: 300000 }, { slot: "R", t: 360000 }],
        items: [{ itemId: 1052, t: 55000, kind: "buy" }, { itemId: 3020, t: 200000, kind: "buy" }, { itemId: 6653, t: 500000, kind: "buy" }],
      },
    },
  };

  const tierList = {
    patch, queue: "SR", position: "ALL", source: "op.gg",
    champions: [
      { championId: 40, tier: "S", winRate: 0.531, pickRate: 0.084, banRate: 0.021, rank: 1 },
      { championId: 103, tier: "S", winRate: 0.524, pickRate: 0.092, banRate: 0.035, rank: 2 },
      { championId: 222, tier: "S", winRate: 0.518, pickRate: 0.142, banRate: 0.042, rank: 3 },
      { championId: 51, tier: "A", winRate: 0.508, pickRate: 0.125, banRate: 0.051, rank: 4 },
      { championId: 86, tier: "A", winRate: 0.512, pickRate: 0.071, banRate: 0.015, rank: 5 },
      { championId: 64, tier: "A", winRate: 0.498, pickRate: 0.165, banRate: 0.082, rank: 6 },
      { championId: 157, tier: "B", winRate: 0.489, pickRate: 0.112, banRate: 0.145, rank: 7 },
      { championId: 15, tier: "B", winRate: 0.495, pickRate: 0.054, banRate: 0.008, rank: 8 },
      { championId: 24, tier: "B", winRate: 0.492, pickRate: 0.068, banRate: 0.032, rank: 9 },
      { championId: 81, tier: "C", winRate: 0.485, pickRate: 0.095, banRate: 0.018, rank: 10 },
      { championId: 98, tier: "C", winRate: 0.488, pickRate: 0.042, banRate: 0.009, rank: 11 },
    ],
  };

  // Dieselbe ehrliche Form wie tools/preview/mock-bootstrap.js: Name, Tier,
  // Icon, Provider-Klartext-Beschreibung, Top-Champions, Karten-ID — KEINE
  // erfundenen Win-/Pick-Raten, >10 Einträge für den Hub-Scroll-Cap.
  const augment = (id, name, tier, description, topChampions = []) =>
    ({ id, name, tier, icon: "", description, topChampions });
  const mayhemAram = [
    augment(1001, "Blunt Force", "S", "Attacks deal bonus damage based on the target's maximum health.", ["Darius", "Garen"]),
    augment(1002, "Critical Missile", "S", "Every 4 seconds, your next attack fires a missile that deals bonus physical damage.", ["Jinx", "Ashe"]),
    augment(1003, "Deft", "S", "Attacks grant stacking attack speed."),
    augment(1004, "Eureka", "A", "Takedowns reduce your ultimate cooldown."),
    augment(1005, "Goliath", "A", "Gain bonus health and tenacity, but reduced movement speed."),
    augment(1006, "Hypercharge", "A", "Gain attack speed and movement speed after casting an ability."),
    augment(1007, "Iceborn", "B", "Attacks chill the target, slowing movement and attack speed."),
    augment(1008, "Juggernaut", "B", "Gain health regeneration that scales with missing health."),
    augment(1009, "Keystone", "B", "Your first attack on an enemy deals bonus damage."),
    augment(1010, "Lethal", "C", "Critical strikes deal increased damage to low-health targets."),
    augment(1011, "Momentum", "C", "Moving builds stacks that release as bonus damage on your next attack."),
    augment(1012, "Nimbus", "D", "Gain a small shield after using an ability."),
  ];
  const mayhemArena = [
    augment(1101, "Arena Blunt", "S", "Preview arena effect.", []),
    augment(1102, "Arena Deft", "A", "Preview arena effect.", []),
    augment(1103, "Arena Goliath", "B", "Preview arena effect.", []),
  ];

  const tp = (version, rank, rate) => ({ version, rank, rate });
  const trends = {
    position: "MID", population: 42000,
    summary: { winRate: 0.524, pickRate: 0.092, banRate: 0.035, rankDelta: { winRate: -2, pickRate: 1, banRate: 0 } },
    metrics: {
      winRate: [tp("14.21", 8, 51.2), tp("14.22", 6, 51.8), tp("14.23", 5, 52.1), tp("14.24", 5, 52.0), tp("15.1", 3, 52.4)],
      pickRate: [tp("14.21", 12, 8.1), tp("14.22", 10, 8.5), tp("14.23", 9, 8.9), tp("14.24", 9, 9.0), tp("15.1", 8, 9.2)],
      banRate: [tp("14.21", 15, 2.8), tp("14.22", 14, 3.0), tp("14.23", 13, 3.2), tp("14.24", 12, 3.4), tp("15.1", 11, 3.5)],
    },
    gameLength: [
      { game_length: 0, rate: 51.0, rank: 5 }, { game_length: 25, rate: 52.0, rank: 4 },
      { game_length: 30, rate: 52.8, rank: 3 }, { game_length: 35, rate: 53.2, rank: 2 },
      { game_length: 40, rate: 53.5, rank: 2 },
    ],
  };

  const SKILL_ORDER = ["Q", "W", "E", "Q", "Q", "R", "Q", "W", "Q", "W", "R", "W", "W", "E", "E", "R", "E", "E"];
  const probuilds = {
    matches: [
      { name: "Faker", team: "T1", league: "LCK", kills: 8, deaths: 1, assists: 5, win: true, opponentChampionId: 157, finalBuild: [6656, 3020, 3089, 3157, 3135, 3108, 2052], timestamp: Date.now() - 3600000, runes: { primary: [8112, 8126, 8138, 8135], secondary: [8226, 8210], shards: [5008, 5002, 5002] }, spells: [4, 14], itemPath: [1052, 1026, 6656, 3020, 3089], skillOrder: SKILL_ORDER, durationSec: 1800, cs: 245, gold: 16500 },
      { name: "Chovy", team: "Gen.G", league: "LCK", kills: 5, deaths: 2, assists: 8, win: true, opponentChampionId: 81, finalBuild: [6653, 3020, 3089, 3157, 3135, 3108, 2052], timestamp: Date.now() - 7200000, runes: { primary: [8229, 8226, 8210, 8237], secondary: [8345, 8347], shards: [5008, 5002, 5002] }, spells: [4, 12], itemPath: [1052, 1026, 6653, 3020, 3089], skillOrder: SKILL_ORDER, durationSec: 2100, cs: 280, gold: 18200 },
    ],
  };

  const synergies = {
    position: "MID",
    synergies: [{ championId: 64, position: "JUNGLE", winRate: 0.54 }, { championId: 86, position: "TOP", winRate: 0.53 }, { championId: 40, position: "SUPPORT", winRate: 0.52 }],
    counters: [{ championId: 157, position: "MID", winRate: 0.44 }, { championId: 24, position: "MID", winRate: 0.46 }, { championId: 81, position: "MID", winRate: 0.47 }],
  };

  const draftIntel = {
    heuristic: true, ally: { championId: 64 }, enemy: { championId: 157 },
    matchups: [{ championId: 157, verdict: "hard" }, { championId: 24, verdict: "even" }],
  };

  function recommendation(championId) {
    const ahri = Number(championId) === 103;
    return {
      provider: "OP.GG", position: ahri ? "MID" : "SUPPORT", patch,
      runePages: [{ runes: ahri ? [8112, 8126, 8138, 8135] : [8229, 8226, 8210, 8237], secondary: ahri ? [8226, 8210] : [8345, 8347], shards: [5008, 5002, 5002], winRate: 0.528, pickRate: 0.084, games: 24800 }],
      spells: [{ ids: [4, 14], winRate: 0.53, games: 18200 }],
      skills: { priority: ["Q", "W", "E"], order: SKILL_ORDER, winRate: 0.53, games: 18200 },
      starter: [{ ids: [1055], winRate: 0.51, games: 12000 }],
      core: [{ ids: ahri ? [6656, 3020, 3089] : [3869, 3158, 6617], winRate: 0.55, games: 14000 }],
      boots: [{ ids: [3020], winRate: 0.52, games: 9000 }],
      situational: [3157, 3135, 3504, 3107],
    };
  }

  const lsPlayer = (team, championId, name, tier, division, lp, masteryPoints, champGames, champWins, recentWinRate, k, d, a, mainRole) => ({
    team, championId, name, tier, division, lp, prevTier: "", bot: false, masteryPoints,
    champGames, champWins, recentGames: 10, recentWinRate, champKda: { k, d, a }, mainRole,
  });
  const loadscreenPlayers = [
    // render() in loadscreen.js filtert auf team === 1 / === 2 (nicht 100/200).
    lsPlayer(1, 103, "Zeptarus", "PLATINUM", "IV", 73, 197800, 45, 28, 0.7, 6.2, 3.1, 7.8, "MID"),
    lsPlayer(1, 64, "JungleMain", "DIAMOND", "II", 45, 450000, 120, 72, 0.6, 5.1, 3.8, 9.2, "JUNGLE"),
    lsPlayer(1, 86, "TopLaner", "PLATINUM", "I", 88, 320000, 85, 48, 0.5, 4.5, 4.2, 6.1, "TOP"),
    lsPlayer(1, 222, "AdcPlayer", "EMERALD", "III", 22, 280000, 95, 55, 0.6, 7.1, 3.5, 8.4, "ADC"),
    lsPlayer(1, 40, "SupMain", "PLATINUM", "III", 55, 150000, 60, 35, 0.5, 2.1, 3.2, 12.5, "SUPPORT"),
    lsPlayer(2, 157, "YasuoMain", "DIAMOND", "IV", 12, 890000, 200, 105, 0.5, 6.8, 5.2, 5.5, "MID"),
    lsPlayer(2, 24, "JaxPlayer", "PLATINUM", "II", 65, 210000, 70, 38, 0.4, 5.5, 4.1, 4.8, "TOP"),
    lsPlayer(2, 51, "CaitlynOne", "EMERALD", "I", 90, 180000, 55, 30, 0.6, 6.5, 3.8, 7.2, "ADC"),
    lsPlayer(2, 15, "SivirFan", "PLATINUM", "IV", 30, 95000, 40, 22, 0.5, 5.8, 3.2, 9.1, "ADC"),
    lsPlayer(2, 98, "ShenTop", "GOLD", "I", 78, 120000, 50, 26, 0.4, 3.2, 3.5, 10.8, "TOP"),
  ];

  // ---- Tauri-Mock --------------------------------------------------------
  window.__TAURI__ = {
    core: {
      async invoke(cmd, args) {
        switch (cmd) {
          case "storage_initialize": return Object.fromEntries(storage);
          case "storage_set": storage.set(String(args.key), String(args.value)); return null;
          case "storage_remove": storage.delete(String(args.key)); return null;
          case "get_app_version": return "0.2.0";
          case "get_profile":
          case "get_profile_for":
          case "search_summoner": return profile;
          case "get_match_detail":
          case "get_match_details": return matchDetail;
          case "get_match_timeline": return matchTimeline;
          case "get_match_history": return profile.matches;
          case "sync_match_history": return { synced: profile.matches.length };
          case "fetch_recommendations": return recommendation(args && args.championId != null ? args.championId : 103);
          case "fetch_synergies": return synergies;
          case "fetch_probuilds": return probuilds;
          case "fetch_tier_list": return tierList;
          case "fetch_mayhem_augments": return { source: "blitz.gg", mode: "aram-mayhem", augments: mayhemAram };
          case "fetch_champion_trends": return trends;
          case "get_mayhem_tiers": return { aram: mayhemAram, arena: mayhemArena };
          case "get_draft_intel": return draftIntel;
          case "get_loadscreen_enabled": return true;
          case "get_loadscreen_live_enabled": return loadscreenLive;
          case "get_loadscreen_live_only_enabled": return loadscreenLive && loadscreenLiveOnly;
          case "set_loadscreen_live_enabled":
            loadscreenLive = !!args.enable;
            if (!loadscreenLive) loadscreenLiveOnly = false;
            return null;
          case "set_loadscreen_live_only_enabled":
            if (args.enable && !loadscreenLive) throw new Error("Enable the Live page first");
            loadscreenLiveOnly = !!args.enable;
            return null;
          case "get_game_window_mode": return 1;
          case "check_game_config": return false;
          case "set_borderless_windowed": return false;
          case "export_diagnostic_log": return "Diagnostic log (standalone).";
          case "preview_overlay":
            try { window.open("lolcompanion_overlay.html", "lc_overlay", "width=1280,height=800"); } catch (e) { /* Popup geblockt */ }
            return null;
          default: return null;
        }
      },
    },
    event: {
      async listen(event, callback) {
        const set = listeners.get(event) || new Set();
        set.add(callback);
        listeners.set(event, set);
        return () => set.delete(callback);
      },
      async emit(event, payload) {
        const set = listeners.get(event);
        if (!set) return;
        for (const cb of [...set]) cb({ event, payload });
      },
    },
    window: {
      getCurrentWindow: () => ({
        minimize() {}, maximize() {}, unmaximize() {},
        close() { window.close(); },
        async isMaximized() { return false; },
        setFullscreen() {}, async isFullscreen() { return false; },
        setAlwaysOnTop() {}, setIgnoreCursorEvents() {}, startDragging() {},
        onResized: () => () => {},
        async listen() { return () => {}; },
      }),
    },
  };

  const emit = (event, payload) => window.__TAURI__.event.emit(event, payload);

  // ---- Live-Simulation (Contract: overlay.js timerRowsData/renderSkills) --
  const roster = [
    { name: "Zeptarus", team: 100, champion: "Ahri", itemGold: 6100, respawn: 0 },
    { name: "Ally1", team: 100, champion: "LeeSin", itemGold: 5800, respawn: 0 },
    { name: "Ally2", team: 100, champion: "Garen", itemGold: 5500, respawn: 0 },
    { name: "Ally3", team: 100, champion: "Jinx", itemGold: 6400, respawn: 0 },
    { name: "Ally4", team: 100, champion: "Janna", itemGold: 3900, respawn: 14 },
    { name: "Enemy1", team: 200, champion: "Yasuo", itemGold: 6000, respawn: 0 },
    { name: "Enemy2", team: 200, champion: "Jax", itemGold: 5300, respawn: 0 },
    { name: "Enemy3", team: 200, champion: "Caitlyn", itemGold: 5900, respawn: 9 },
    { name: "Enemy4", team: 200, champion: "Sivir", itemGold: 4700, respawn: 0 },
    { name: "Enemy5", team: 200, champion: "Shen", itemGold: 4100, respawn: 0 },
  ];
  let gameTime = 1245;
  let gold = 1750;
  // gameMode bestimmt, welche Overlay-Panels ueberhaupt erlaubt sind:
  // Timers/ItemDiff nur in CLASSIC|ARAM, Mayhem nur in ARAM|CHERRY.
  // Ohne Umschalter waere das Mayhem-Panel in der Standalone-Kopie nie sichtbar.
  const MODES = { classic: "CLASSIC", aram: "ARAM", arena: "CHERRY" };
  const requestedMode = new URLSearchParams(location.search).get("mode");
  const gameMode = MODES[String(requestedMode || "").toLowerCase()] || "CLASSIC";

  function livePayload() {
    return {
      inGame: true, champion: CHAMP, championId: CHAMP_ID, gameMode,
      team: 100, gameTime, gold, level: 11, items: [1055, 3020, 6656],
      abilities: { Q: 5, W: 3, E: 1, R: 2 },
      // events[] ist Pflicht — timerRowsData liest name/time/dragon/inhib.
      events: [
        { name: "DragonKill", time: gameTime - 140, dragon: "Infernal" },
        { name: "BaronKill", time: gameTime - 120 },
        { name: "InhibKilled", time: gameTime - 60, inhib: "Barracks_T1_C1" },
      ],
      players: roster.map((p) => ({ ...p })),
    };
  }

  // Die echte App bekommt Champ-Select erst nach dem LCU-Handshake — bis dahin
  // ist Data Dragon laengst geladen. Ohne dieses Gate rendern Icons einmal mit
  // leerer URL (LolData.version noch null) und werden nie neu gezeichnet.
  // Gate NUR auf version: der Loadscreen-Entry ruft nie LolData.load(), dort
  // bliebe LolData.items dauerhaft null und das Gate wuerde nie oeffnen.
  function whenDataReady(run) {
    const started = Date.now();
    let kicked = false;
    const poll = () => {
      if (typeof LolData !== "undefined") {
        // Der Loadscreen-Entry laedt Meta erst IM Event-Handler — ohne diesen
        // Anstoss wartet das Gate auf etwas, das erst danach passieren wuerde.
        if (!kicked) { kicked = true; try { LolData.loadMeta(); } catch (e) { /* Fallback greift */ } }
        if (LolData.version) return run();
      }
      if (Date.now() - started > 6000) return run();
      setTimeout(poll, 50);
    };
    poll();
  }

  whenDataReady(() => {
    emit("status", { source: "lcu", state: "connected" });
    emit("summoner", { puuid: profile.puuid, gameName: "Zeptarus", tagLine: "EUW", level: 215, profileIconId: 5062 });
    emit("gameflow", { phase: "ChampSelect" });
    emit("champ-select", {
      championId: 103, name: "Ahri", position: "middle",
      enemies: [{ championId: 157, name: "Yasuo", position: "middle" }],
      enemyPositions: [{ championId: 157, name: "Yasuo", position: "middle" }],
      allies: [{ championId: 64, name: "LeeSin", position: "jungle", puuid: "ally1" }],
    });
    emit("mayhem-tiers", { aram: mayhemAram, arena: mayhemArena });
    emit("loading-screen", { players: loadscreenPlayers });
    emit("live", livePayload());
  });

  setInterval(() => {
    gameTime += 1;
    gold += 11;
    for (const p of roster) if (p.respawn > 0) p.respawn -= 1;
    emit("live", livePayload());
  }, 1000);

  window.__STANDALONE__ = { emit, loadscreenPlayers, livePayload };
})();
