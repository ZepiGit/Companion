(function bootstrapLoLCompanionPreview() {
  "use strict";

  if (window.__TAURI_INTERNALS__ || window.__TAURI__) return;

  const params = new URLSearchParams(window.location.search);
  const scenarioName = params.get("preview") || "disconnected";
  let loadscreenLive = scenarioName === "loading-live", loadscreenLiveOnly = false;
  document.documentElement.dataset.preview = scenarioName;
  const listeners = new Map();
  const storage = new Map();
  const invokeCalls = [];
  const commandFailures = new Map(), commandDelays = new Map();
  const overlayControlKey = "__preview_overlay_control";
  let overlayControl = { enabled: true, revision: 0 };
  try { overlayControl = JSON.parse(localStorage.getItem(overlayControlKey)) || overlayControl; } catch {}
  window.addEventListener("storage", event => {
    if (event.key !== overlayControlKey || !event.newValue) return;
    overlayControl = JSON.parse(event.newValue);
    emit("overlay-control", overlayControl);
  });
  if (params.has("overlaySnapshotDelay")) commandDelays.set("get_overlay_control", Number(params.get("overlaySnapshotDelay")));
  // Playwright/background tabs may report hidden and production overlay code
  // intentionally skips rendering in that state. Preview scenarios are static
  // inspection targets, so keep their document visible without touching app code.
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });


  const champions = {
    103: { id: "Ahri", key: "103", name: "Ahri", title: "the Nine-Tailed Fox", blurb: "A mobile mage.", tags: ["Mage", "Assassin"], info: { attack: 3, defense: 4, magic: 8, difficulty: 5 }, stats: {}, spells: abilityImages("AhriQ.png", "AhriW.png", "AhriE.png", "AhriR.png") },
    222: { id: "Jinx", key: "222", name: "Jinx", title: "the Loose Cannon", blurb: "A volatile marksman.", tags: ["Marksman"], info: { attack: 9, defense: 2, magic: 4, difficulty: 6 }, stats: {}, spells: abilityImages("JinxQ.png", "JinxW.png", "JinxE.png", "JinxR.png") },
    // Regressions-Champion für Ability-Dateinamen: kein einziges Bild folgt
    // dem falschen `{Champion}{Taste}.png`-Muster.
    111: { id: "Nautilus", key: "111", name: "Nautilus", title: "the Titan of the Depths", blurb: "A heavily armored support.", tags: ["Tank", "Support"], info: { attack: 4, defense: 6, magic: 6, difficulty: 6 }, stats: {}, spells: abilityImages("NautilusAnchorDrag.png", "NautilusPiercingGaze.png", "NautilusSplashZone.png", "NautilusGrandLine.png") },
    86: { id: "Garen", key: "86", name: "Garen", title: "The Might of Demacia", blurb: "A durable fighter.", tags: ["Fighter", "Tank"], info: { attack: 7, defense: 7, magic: 1, difficulty: 3 }, stats: {} },
    64: { id: "LeeSin", key: "64", name: "Lee Sin", title: "the Blind Monk", blurb: "A mobile fighter.", tags: ["Fighter"], info: { attack: 8, defense: 5, magic: 3, difficulty: 6 }, stats: {} },
    157: { id: "Yasuo", key: "157", name: "Yasuo", title: "the Unforgiven", blurb: "A melee carry.", tags: ["Fighter", "Assassin"], info: { attack: 8, defense: 4, magic: 4, difficulty: 10 }, stats: {} },
    // Profil-Fixtures (ownProfile/profileStats) referenzieren zusätzlich diese
    // vier — ohne Katalogeintrag blieben Name/Icon im Preview leer.
    15: { id: "Sivir", key: "15", name: "Sivir", title: "the Battle Mistress", blurb: "A waveclear marksman.", tags: ["Marksman"], info: { attack: 9, defense: 3, magic: 1, difficulty: 4 }, stats: {} },
    40: { id: "Janna", key: "40", name: "Janna", title: "the Storm's Fury", blurb: "A protective enchanter.", tags: ["Support", "Mage"], info: { attack: 3, defense: 5, magic: 7, difficulty: 7 }, stats: {} },
    51: { id: "Caitlyn", key: "51", name: "Caitlyn", title: "the Sheriff of Piltover", blurb: "A lane bully marksman.", tags: ["Marksman"], info: { attack: 8, defense: 2, magic: 2, difficulty: 6 }, stats: {} },
    55: { id: "Katarina", key: "55", name: "Katarina", title: "the Sinister Blade", blurb: "A resetting assassin.", tags: ["Assassin", "Mage"], info: { attack: 4, defense: 3, magic: 9, difficulty: 8 }, stats: {} },
    // Draft-Board-Fixture (champ-select-jinx): gegnerischer Support + eigener
    // Mitspieler — ohne Katalogeintrag blieben Name/Icon der Lane-Zeile leer.
    117: { id: "Lulu", key: "117", name: "Lulu", title: "the Fae Sorceress", blurb: "A whimsical enchanter.", tags: ["Support", "Mage"], info: { attack: 4, defense: 5, magic: 7, difficulty: 5 }, stats: {} },
    412: { id: "Thresh", key: "412", name: "Thresh", title: "the Chain Warden", blurb: "A hooking warden.", tags: ["Support", "Fighter"], info: { attack: 5, defense: 6, magic: 6, difficulty: 7 }, stats: {} },
    // Top-20-Tier-Fixture (tier-top20) und Loading-/Draft-Roster: die Liste
    // kappt Zeilen ohne Katalogeintrag, deshalb müssen alle 25 IDs aufgelöst
    // werden.
    238: { id: "Zed", key: "238", name: "Zed", title: "the Master of Shadows", blurb: "A shadow assassin.", tags: ["Assassin"], info: { attack: 9, defense: 2, magic: 1, difficulty: 7 }, stats: {} },
    89: { id: "Leona", key: "89", name: "Leona", title: "the Radiant Dawn", blurb: "A tanky engage support.", tags: ["Tank", "Support"], info: { attack: 4, defense: 8, magic: 3, difficulty: 4 }, stats: {} },
    24: { id: "Jax", key: "24", name: "Jax", title: "Grandmaster at Arms", blurb: "A scaling duelist.", tags: ["Fighter"], info: { attack: 7, defense: 5, magic: 7, difficulty: 5 }, stats: {} },
    81: { id: "Ezreal", key: "81", name: "Ezreal", title: "the Prodigal Explorer", blurb: "A poke marksman.", tags: ["Marksman", "Mage"], info: { attack: 7, defense: 2, magic: 6, difficulty: 7 }, stats: {} },
    84: { id: "Akali", key: "84", name: "Akali", title: "the Rogue Assassin", blurb: "A shroud assassin.", tags: ["Assassin"], info: { attack: 5, defense: 3, magic: 8, difficulty: 7 }, stats: {} },
    22: { id: "Ashe", key: "22", name: "Ashe", title: "the Frost Archer", blurb: "A utility marksman.", tags: ["Marksman", "Support"], info: { attack: 7, defense: 3, magic: 2, difficulty: 4 }, stats: {} },
    31: { id: "Chogath", key: "31", name: "Cho'Gath", title: "the Terror of the Void", blurb: "A growing tank.", tags: ["Tank", "Mage"], info: { attack: 3, defense: 7, magic: 7, difficulty: 5 }, stats: {} },
    120: { id: "Hecarim", key: "120", name: "Hecarim", title: "the Shadow of War", blurb: "A charging jungler.", tags: ["Fighter", "Tank"], info: { attack: 8, defense: 6, magic: 4, difficulty: 6 }, stats: {} },
    59: { id: "JarvanIV", key: "59", name: "Jarvan IV", title: "the Exemplar of Demacia", blurb: "An engage jungler.", tags: ["Tank", "Fighter"], info: { attack: 6, defense: 8, magic: 3, difficulty: 5 }, stats: {} },
    266: { id: "Aatrox", key: "266", name: "Aatrox", title: "the Darkin Blade", blurb: "A drain-tank fighter.", tags: ["Fighter", "Tank"], info: { attack: 8, defense: 4, magic: 3, difficulty: 4 }, stats: {} },
    10: { id: "Kayle", key: "10", name: "Kayle", title: "the Righteous", blurb: "A late-game hypercarry.", tags: ["Fighter", "Support"], info: { attack: 6, defense: 6, magic: 7, difficulty: 7 }, stats: {} },
    143: { id: "Zyra", key: "143", name: "Zyra", title: "Rise of the Thorns", blurb: "A plant mage.", tags: ["Mage", "Support"], info: { attack: 4, defense: 3, magic: 8, difficulty: 7 }, stats: {} },
    254: { id: "Vi", key: "254", name: "Vi", title: "the Piltover Enforcer", blurb: "A punching jungler.", tags: ["Fighter", "Assassin"], info: { attack: 8, defense: 5, magic: 3, difficulty: 4 }, stats: {} },
  };

  function abilityImages(...files) {
    return files.map((full) => ({ image: { full } }));
  }

  // Echte DD+CDragon16.18-Felder für die bisherigen Preview-IDs + Rezeptbäume.
  // Kein maps11-Default und keine Mayhem-Aliase für project_jade.
  let itemMetadataLoading;
  function itemMetadata() {
    itemMetadataLoading ||= originalFetch("/tests/fixtures/items-preview-16.18.1.json")
      .then(response => {
        if (!response.ok) throw new Error("Preview item metadata unavailable");
        return response.json();
      });
    return itemMetadataLoading;
  }

  // Patch-16.17.1-Struktur: Primärpfad = Keystone + drei Reihen,
  // Sekundärpfad = dieselben drei Reihen mit jeweils drei Optionen.
  const runes = [
    { id: 8100, key: "Domination", icon: "perk-images/Styles/7200_Domination.png", name: "Domination", slots: [
      { runes: [
        { id: 8112, key: "Electrocute", icon: "perk-images/Styles/Domination/Electrocute/Electrocute.png", name: "Electrocute" },
        { id: 8128, key: "DarkHarvest", icon: "perk-images/Styles/Domination/DarkHarvest/DarkHarvest.png", name: "Dark Harvest" },
        { id: 9923, key: "HailOfBlades", icon: "perk-images/Styles/Domination/HailOfBlades/HailOfBlades.png", name: "Hail of Blades" },
      ] },
      { runes: [
        { id: 8126, key: "CheapShot", icon: "perk-images/Styles/Domination/CheapShot/CheapShot.png", name: "Cheap Shot" },
        { id: 8139, key: "TasteOfBlood", icon: "perk-images/Styles/Domination/TasteOfBlood/GreenTerror_TasteOfBlood.png", name: "Taste of Blood" },
        { id: 8143, key: "SuddenImpact", icon: "perk-images/Styles/Domination/SuddenImpact/SuddenImpact.png", name: "Sudden Impact" },
      ] },
      { runes: [
        { id: 8137, key: "SixthSense", icon: "perk-images/Styles/Domination/SixthSense/SixthSense.png", name: "Sixth Sense" },
        { id: 8140, key: "GrislyMementos", icon: "perk-images/Styles/Domination/GrislyMementos/GrislyMementos.png", name: "Grisly Mementos" },
        { id: 8141, key: "DeepWard", icon: "perk-images/Styles/Domination/DeepWard/DeepWard.png", name: "Deep Ward" },
      ] },
      { runes: [
        { id: 8135, key: "TreasureHunter", icon: "perk-images/Styles/Domination/TreasureHunter/TreasureHunter.png", name: "Treasure Hunter" },
        { id: 8105, key: "RelentlessHunter", icon: "perk-images/Styles/Domination/RelentlessHunter/RelentlessHunter.png", name: "Relentless Hunter" },
        { id: 8106, key: "UltimateHunter", icon: "perk-images/Styles/Domination/UltimateHunter/UltimateHunter.png", name: "Ultimate Hunter" },
      ] },
    ] },
    { id: 8000, key: "Precision", icon: "perk-images/Styles/7201_Precision.png", name: "Precision", slots: [
      { runes: [
        { id: 8005, key: "PressTheAttack", icon: "perk-images/Styles/Precision/PressTheAttack/PressTheAttack.png", name: "Press the Attack" },
        { id: 8008, key: "LethalTempo", icon: "perk-images/Styles/Precision/LethalTempo/LethalTempoTemp.png", name: "Lethal Tempo" },
        { id: 8021, key: "FleetFootwork", icon: "perk-images/Styles/Precision/FleetFootwork/FleetFootwork.png", name: "Fleet Footwork" },
        { id: 8010, key: "Conqueror", icon: "perk-images/Styles/Precision/Conqueror/Conqueror.png", name: "Conqueror" },
      ] },
      { runes: [
        { id: 9101, key: "AbsorbLife", icon: "perk-images/Styles/Precision/AbsorbLife/AbsorbLife.png", name: "Absorb Life" },
        { id: 9111, key: "Triumph", icon: "perk-images/Styles/Precision/Triumph.png", name: "Triumph" },
        { id: 8009, key: "PresenceOfMind", icon: "perk-images/Styles/Precision/PresenceOfMind/PresenceOfMind.png", name: "Presence of Mind" },
      ] },
      { runes: [
        { id: 9104, key: "LegendAlacrity", icon: "perk-images/Styles/Precision/LegendAlacrity/LegendAlacrity.png", name: "Legend: Alacrity" },
        { id: 9105, key: "LegendHaste", icon: "perk-images/Styles/Precision/LegendHaste/LegendHaste.png", name: "Legend: Haste" },
        { id: 9103, key: "LegendBloodline", icon: "perk-images/Styles/Precision/LegendBloodline/LegendBloodline.png", name: "Legend: Bloodline" },
      ] },
      { runes: [
        { id: 8014, key: "CoupDeGrace", icon: "perk-images/Styles/Precision/CoupDeGrace/CoupDeGrace.png", name: "Coup de Grace" },
        { id: 8017, key: "CutDown", icon: "perk-images/Styles/Precision/CutDown/CutDown.png", name: "Cut Down" },
        { id: 8299, key: "LastStand", icon: "perk-images/Styles/Sorcery/LastStand/LastStand.png", name: "Last Stand" },
      ] },
    ] },
  ];

  const spells = {
    Flash: { key: "4", name: "Flash", image: { full: "SummonerFlash.png" } },
    Ignite: { key: "14", name: "Ignite", image: { full: "SummonerDot.png" } },
    Heal: { key: "7", name: "Heal", image: { full: "SummonerHeal.png" } },
    Teleport: { key: "12", name: "Teleport", image: { full: "SummonerTeleport.png" } },
  };

  async function recommendation(championId, position) {
    const patch = (await itemMetadata()).dataDragon.version;
    const jinx = Number(championId) === 222;
    // AUTO wird wie im Backend auf eine konkrete Lane aufgelöst;
    // ARAM/ARENA laufen als echte Positionswerte durch (Moduslogik-Tests).
    const pos = position && position !== "AUTO" ? position : (jinx ? "ADC" : "MID");
    // UI-Fixtures sind ausdrücklich synthetisch. Mayhem besitzt nur die
    // separat bewerteten Items, keine erfundenen Sequenzen oder Kaufhäufigkeiten.
    if (pos === "MAYHEM") return {
      provider: "Preview", championId: Number(championId), position: pos, patch: patch.split(".").slice(0, 2).join("."), partial: true,
      context: { championId: Number(championId), mode: "MAYHEM", queue: "MAYHEM", modeVariant: null, region: "GLOBAL", tier: "all", patch: patch.split(".").slice(0, 2).join(".") },
      runePages: [], spells: [], skills: null, starter: [], boots: [], core: [], late: [], itemPopularity: [],
      itemRecommendations: [{ id: 3089, tier: "S", metric: "provider-tier", source: "preview-fixture" }, { id: 3031, tier: "B", metric: "provider-tier", source: "preview-fixture" }],
      sections: { runePages: {status:"not-applicable"}, core:{status:"unavailable"}, starter:{status:"unavailable"}, spells:{status:"unavailable"}, skills:{status:"unavailable"}, trends:{status:"unavailable"}, itemPopularity:{status:"unavailable",reason:"no_item_statistics"}, itemRecommendations:{status:"available"} },
    };
    const modeCore = {
      ARAM: [
        { ids: [6631, 3073, 6333], winRate: 116 / 183, games: 183 },
        { ids: [6631, 3073, 3065], winRate: 29 / 42, games: 42 },
        { ids: [3074, 3073, 6333], winRate: 12 / 23, games: 23 },
        { ids: [6631, 3073, 6610], winRate: 7 / 21, games: 21 },
      ],
      ARENA: [
        { ids: [223153, 223073, 226333], winRate: 300 / 496, games: 496 },
        { ids: [223074, 223153, 223073], winRate: 227 / 402, games: 402 },
        { ids: [223153, 223074, 226333], games: 282 },
        { ids: [223074, 223073, 226333], games: 74 },
      ],
    }[pos] || null;
    return {
      provider: "Preview",
      championId: Number(championId),
      context: { championId: Number(championId), queue: ["ARAM", "MAYHEM", "ARENA"].includes(pos) ? pos : "SR", position: pos, region: "GLOBAL", tier: "emerald", patch },
      itemPopularity: (pos === "ARENA" ? [223153,223074] : jinx ? [3032,3031,3085,3006] : [6653,3089,3020,3135]).map((id,index)=>({id,pickRate:0.6-index*0.1,metric:"item-pick-rate",source:"preview-fixture"})),
      position: pos,
      patch,
      // Zwei Pages, damit renderRunesInto den Page-Switcher (tabbed-Zweig)
      // auch im Preview malt — Page 1 ist bewusst der Ahri↔Jinx-Tausch.
      runePages: [{
        runes: jinx ? [8005, 8009, 9104, 8014] : [8112, 8126, 8137, 8135],
        secondary: jinx ? [8126, 8137] : [8009, 8014],
        shards: [5005, 5008, 5011],
        winRate: 0.538,
        pickRate: 0.41,
        games: 8200,
      }, {
        runes: jinx ? [8112, 8126, 8137, 8135] : [8005, 8009, 9104, 8014],
        secondary: jinx ? [8009, 8014] : [8126, 8137],
        shards: [5005, 5008, 5011],
        winRate: 0.512,
        pickRate: 0.33,
        games: 6100,
      }],
      spells: [
        { ids: jinx ? [4, 7] : [4, 14], pickRate: 0.68, winRate: 0.534, games: 12500 },
        { ids: jinx ? [4, 14] : [4, 12], pickRate: 0.27, winRate: 0.549, games: 4970 },
      ],
      skills: { priority: jinx ? ["Q", "W", "E"] : ["Q", "W", "E"], order: ["Q", "W", "E", "Q", "Q", "R"], winRate: 0.52, games: 12500 },
      starter: [{ ids: [jinx ? 1055 : 1052], winRate: 0.51, games: 9000 }],
      core: modeCore || [
        { ids: jinx ? [3032, 3031, 3085] : [6653, 3020, 3089], winRate: 0.54, games: 8000 },
        { ids: jinx ? [6672, 3094, 3036] : [3003, 3020, 3089], winRate: 0.517, games: 4300 },
      ],
      boots: [{ ids: [jinx ? 3006 : 3020], winRate: 0.52, games: 6000 }],
      prism: pos === "ARENA" ? [{ ids: [447100], winRate: 0.56, games: 1200 }] : [],
      late: jinx ? [3032, 3031, 3085] : [6653, 3089],
    };
  }

  const fixtureCatalog = window.__LOLCOMPANION_PREVIEW_FIXTURES__;
  if (!fixtureCatalog) throw new Error("[PreviewRuntime] Fixture catalog did not load");
  const scenarios = fixtureCatalog.scenarios;
  const activeScenario = () => scenarios[scenarioName] || scenarios.disconnected;
  let scenarioReplayScheduled = false;
  const fixtureSeed = fixtureCatalog.seeds[scenarioName];
  if (fixtureSeed) seedStorage(fixtureSeed.championId, fixtureSeed.champion, fixtureSeed.items);
  for (const [key, value] of Object.entries((fixtureCatalog.storageSeeds || {})[scenarioName] || {})) storage.set(key, value);
  // ARAM-Mayhem-Szenario (Phase 3): Mayhem-Card braucht den Settings-Schalter
  // (Default AUS) — im Preview bewusst eingeschaltet, sonst rendert die Card nie.
  if (scenarioName === "ingame-aram-mayhem" || scenarioName === "ingame-augment-choice") storage.set("mayhemTier_v1", "1");
  // Erststart-Onboarding (Phase 5) blockiert sonst JEDES Szenario mit seinem
  // Overlay. Standardmäßig als „schon gesehen" markieren; nur das dedizierte
  // Szenario "onboarding" lässt es erscheinen.
  if (scenarioName !== "onboarding") storage.set("onboarded_v1", "1");

  function seedStorage(championId, champion, items) {
    storage.set("currentChamp", JSON.stringify({ id: championId, name: champion }));
    storage.set("builds_v2", JSON.stringify({
      default: { builds: [{ name: "Preview Build", items, off: [] }], active: 0 },
      perChamp: { [championId]: { builds: [{ name: "Preview Build", items, off: [], fav: true }], active: 0 } },
    }));
    storage.set("overlayHold_v1", JSON.stringify({
      panel: { mode: "always", key: "Tab" },
      skills: { mode: "always", key: "Tab" },
      itemdiff: { mode: "always", key: "Tab" },
      timers: { mode: "always", key: "Tab" },
      inhibitors: { mode: "always", key: "Tab" },
      jungler: { mode: "always", key: "Tab" },
      mayhem: { mode: "always", key: "Tab" },
    }));
  }

  function emit(event, payload) {
    const callbacks = listeners.get(event);
    if (!callbacks) return;
    for (const callback of [...callbacks]) callback({ event, payload, id: 0 });
  }

  // ---- Gegnerischer Jungler (Mock-Backend) ---------------------------------
  // Eigener, bewusst kleiner Backend-Ersatz: Config und Revision leben nur in
  // dieser Seite, Snapshots werden frisch gebaut (Frische hängt an der Uhr).
  // Nur das Szenario "ingame-jungler" ist eine laufende Partie; ?jungle=<variant>
  // wählt den Zustand (tracking|early|spotted|mia|fading|dead|needs_calibration|
  // unsupported|loading_icons|unavailable|waiting_game), ?jungleFrozen hält die
  // Frames an (sie verfallen dann nach 3,5 s wie im echten Betrieb).
  const jungleScenarioLive = scenarioName === "ingame-jungler";
  const jungle = {
    revision: 0,
    variant: jungleScenarioLive ? (params.get("jungle") || "tracking") : "waiting_game",
    config: { enabled: jungleScenarioLive, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 },
    sightingAtS: jungleScenarioLive ? Math.floor(Date.now() / 1000) - 3 : null,
    sightingReason: "appeared",
    sessionKey: "preview-jungle-1",
    gameTime: 900,
  };
  function jungleBuild() {
    jungle.revision += 1;
    const snapshot = fixtureCatalog.jungleSnapshot({
      variant: jungle.variant, config: jungle.config, revision: jungle.revision, gameTime: jungle.gameTime,
      sightingAtS: jungle.sightingAtS, sightingReason: jungle.sightingReason, sessionKey: jungle.sessionKey,
    });
    storage.set("jungleTracker_v1", JSON.stringify(jungle.config));
    return snapshot;
  }
  function jungleEmit() { const snapshot = jungleBuild(); emit("jungle-tracker", snapshot); return snapshot; }
  function validJungleConfig(c) {
    return c && typeof c === "object" && typeof c.enabled === "boolean" && typeof c.heatmapEnabled === "boolean"
      && typeof c.calloutsEnabled === "boolean" && Number.isFinite(c.lostAfterSeconds)
      && c.lostAfterSeconds >= 10 && c.lostAfterSeconds <= 300;
  }
  // Eigene Route (W3): Livekontext tickt im selben 1-s-Pfad weiter (stabile
  // Session, gameTime+1, frische observedAtUnixMs beim Emit). ?liveFrozen hält
  // ihn an: dann verfällt die Route nach 1200 ms wie im echten Betrieb.
  const routeScenarioLive = scenarioName === "ingame-jungle-route" || scenarioName === "ingame-jungle-route-red";
  const liveTick = { gameTime: 100 };
  if ((jungleScenarioLive && !params.has("jungleFrozen")) || (routeScenarioLive && !params.has("liveFrozen"))) {
    window.setInterval(() => {
      if (routeScenarioLive) {
        liveTick.gameTime += 1;
        if (listeners.get("live")?.size) {
          for (const [event, payload] of activeScenario()) if (event === "live") emit(event, scenarioPayload(event, payload));
        }
        return;
      }
      if (!listeners.get("jungle-tracker")?.size) return;
      jungle.gameTime += 1;
      jungleEmit();
    }, 1000);
  }

  // ---- ARAM-Heilrelikt-Tracker (Mock-Backend, relic_tracker.rs) -------------
  // Nur Config/Revision/Snapshot; keine Bildschirmbeobachtung. Status tracking
  // entsteht ausschließlich über synthetische Fixtures oder previewRuntime.relic.set
  // und behauptet nie eine echte WGC-Erkennung. Wie load_config: gespeicherter
  // Opt-in (relicTracker_v1) ergibt waiting mit Revision 1, sonst Default off/0.
  const RELIC_KEY = "relicTracker_v1";
  const relic = { enabled: false, snapshot: fixtureCatalog.w2.relicDefault() };
  try { relic.enabled = JSON.parse(storage.get(RELIC_KEY) || "null")?.enabled === true; } catch { relic.enabled = false; }
  if (relic.enabled) relic.snapshot = relicReset(true);
  // Sessionbindung und Relicbeobachtungen löschen, Revision erhöhen (reset_binding + advance).
  function relicReset(enabled) {
    const next = fixtureCatalog.w2.relicDefault();
    next.revision = relic.snapshot.revision + 1;
    next.status = enabled ? "waiting" : "off";
    return next;
  }
  function relicEmit() {
    const snapshot = structuredClone(relic.snapshot);
    emit("relic-timers", snapshot);
    return snapshot;
  }

  // Szenarioeinträge dürfen Funktionen sein: sie werden erst beim Emit mit
  // frischer Wanduhr gebaut (W2-Frischevertrag). relic-timers-Einträge bekommen
  // die nächste Mock-Revision und werden zum aktuellen Tracker-Snapshot.
  function scenarioPayload(event, payload) {
    if (event === "jungle-tracker") return jungleBuild();
    if (event === "relic-timers") {
      const next = typeof payload === "function" ? payload({ nowMs: Date.now(), revision: relic.snapshot.revision + 1 }) : payload;
      relic.snapshot = structuredClone(next);
      return next;
    }
    return typeof payload === "function" ? payload({ nowMs: Date.now(), gameTime: liveTick.gameTime }) : payload;
  }

  function emitScenario() {
    for (const [event, payload] of activeScenario()) emit(event, scenarioPayload(event, payload));
  }

  function scheduleScenario() {
    if (scenarioReplayScheduled) return;
    scenarioReplayScheduled = true;
    window.setTimeout(() => {
      emitScenario();
      window.setTimeout(() => {
        emitScenario();
        scenarioReplayScheduled = false;
      }, 250);
    }, 0);
  }

  async function listen(event, callback) {
    const callbacks = listeners.get(event) || new Set();
    callbacks.add(callback);
    listeners.set(event, callbacks);
    if (activeScenario().some(([name]) => name === event)) {
      scheduleScenario();
    }
    return () => callbacks.delete(callback);
  }

  const scenarioFailures = (fixtureCatalog.failures || {})[scenarioName] || {};

  async function invoke(command, args) {
    invokeCalls.push({ command, args: structuredClone(args || {}) });
    // Simulierter Backend-Ausfall: erwarteter Fehler, deshalb ohne
    // console.error (das ist unbekannten Kommandos vorbehalten).
    if (Object.prototype.hasOwnProperty.call(scenarioFailures, command)) {
      throw new Error(scenarioFailures[command]);
    }
    if (commandFailures.has(command)) throw new Error(commandFailures.get(command));
    const delay = () => new Promise(resolve => window.setTimeout(resolve, commandDelays.get(command) || 0));
    switch (command) {
      case "publish_native_overlay_minimap": return null;
      case "get_overlay_control": {
        const snapshot = { ...overlayControl };
        if (commandDelays.has(command)) await delay();
        return snapshot;
      }
      case "set_overlay_control": {
        if (commandDelays.has(command)) await delay();
        if (overlayControl.enabled !== !!args.enabled) {
          overlayControl = { enabled: !!args.enabled, revision: overlayControl.revision + 1 };
          localStorage.setItem(overlayControlKey, JSON.stringify(overlayControl));
          emit("overlay-control", overlayControl);
          if (!overlayControl.enabled) emit("move-mode", { on: false });
        }
        return { ...overlayControl };
      }
      case "get_jungle_tracker_snapshot": return jungleBuild();
      // Wie relic_tracker.rs: Getter ohne Args und nebenwirkungsfrei; Delay erst
      // nach dem Lesen, damit Listener-zuerst/Getterrace provozierbar bleibt.
      case "get_relic_timers_snapshot": {
        const snapshot = structuredClone(relic.snapshot);
        if (commandDelays.has(command)) await delay();
        return snapshot;
      }
      // Wie jungle_route.rs: championKey ASCII-alphanumerisch 1..64 und side
      // blue/red (Deserialisierung lehnt andere Seiten ab). Antwort ist eine
      // unabhängige Kopie der Fixture; unbekannt → unavailable. Kein Netz.
      case "get_jungle_route": {
        // Tauri deserialisiert die Argumente in Deklarationsreihenfolge
        // (champion_key: String, dann side): fehlend/null/Nicht-String wird
        // abgewiesen, jeder String (auch ""/unbekannt) erreicht den Provider.
        const key = args?.championKey;
        if (typeof key !== "string") throw new Error(`invalid args \`championKey\` for command \`get_jungle_route\`: expected a string`);
        const side = args?.side;
        if (side !== "blue" && side !== "red") throw new Error(`invalid args \`side\` for command \`get_jungle_route\`: unknown variant \`${side}\``);
        const known = /^[A-Za-z0-9]{1,64}$/.test(key) && Object.prototype.hasOwnProperty.call(fixtureCatalog.jungleRouteResponses, key)
          ? fixtureCatalog.jungleRouteResponses[key][side] : null;
        const response = known ? structuredClone(known) : { status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: null, steps: [] };
        if (commandDelays.has(command)) await delay();
        return response;
      }
      case "set_relic_tracker_enabled": {
        if (typeof args?.enabled !== "boolean") throw new Error("Invalid relic tracker state");
        if (commandDelays.has(command)) await delay();
        // Erst speichern (Storage::set_owned spiegelt app-storage-changed),
        // dann Runtime (apply_config: gleicher Opt-in ändert weder Revision
        // noch Session); der erfolgreiche Snapshot wird wie main.rs publiziert.
        const value = JSON.stringify({ enabled: args.enabled });
        storage.set(RELIC_KEY, value);
        emit("app-storage-changed", { key: RELIC_KEY, value, sourceId: "backend" });
        if (relic.enabled !== args.enabled) {
          relic.enabled = args.enabled;
          relic.snapshot = relicReset(args.enabled);
        }
        return relicEmit();
      }
      case "set_jungle_tracker_config": {
        if (!validJungleConfig(args?.config)) throw new Error("Invalid jungle tracker config");
        // Wie das Backend: erst nach erfolgreicher Speicherung gilt die neue Config.
        jungle.config = { ...args.config };
        if (!jungleScenarioLive && jungle.config.enabled) jungle.variant = "waiting_game";
        return jungleEmit();
      }
      case "detect_jungle_tracker_calibration": {
        if (!jungle.config.enabled) throw new Error("Jungle tracker is disabled");
        if (!jungleScenarioLive) throw new Error("No running game to detect the minimap in");
        return structuredClone(fixtureCatalog.jungleProposal);
      }
      case "storage_initialize": return Object.fromEntries(storage);
      case "storage_set": storage.set(String(args.key), String(args.value)); return null;
      case "storage_remove": storage.delete(String(args.key)); return null;
      // Settings-Export/Import (Phase 5): dasselbe Format wie storage.rs —
      // Version 1 + keys-Objekt; Import spiegelt in die Mock-Map.
      case "export_settings":
        return JSON.stringify({ version: 1, exportedAt: 0, keys: Object.fromEntries(storage) }, null, 2);
      case "import_settings": {
        const parsed = JSON.parse(String(args.jsonStr || "{}"));
        const keys = parsed.keys || {};
        if (args.mode === "replace") storage.clear();
        for (const [key, value] of Object.entries(keys)) storage.set(String(key), String(value));
        return { imported: Object.keys(keys).length, mode: args.mode };
      }
      case "replay_runtime_snapshot": scheduleScenario(); return null;
      case "get_app_version": return "0.2.0";
      case "check_update": return null;
      // Eigenes Profil: in verbundenen Szenarien die Fixture (neues
      // Blitz-Layout sichtbar + snapshotbar); "disconnected" bleibt null,
      // damit der Leerzustand des Profil-Tabs abgedeckt ist.
      case "get_profile":
        return scenarioName === "disconnected" || scenarioName === "saved-profile" ? null : fixtureCatalog.ownProfile;
      // Match-Detail (LCU-Pfad) zur CLASSIC-Zeile des eigenen Profils: volle
      // 5v5-Teilnehmerliste mit Runen/Spells/Items/KDA/Schaden. Andere gameIds
      // bleiben null → das Panel zeigt den "keine Details"-Zustand.
      case "get_match_detail":
        return fixtureCatalog.matchDetail?.gameId === args?.gameId
          ? fixtureCatalog.matchDetail
          : null;
      // Match-Timeline nur zur selben Partie — sonst fällt die Skill-Spalte
      // des Detail-Panels bewusst weg (Fallback-Pfad im Preview sichtbar).
      case "get_match_timeline":
        return fixtureCatalog.matchTimeline?.gameId === args?.gameId
          ? fixtureCatalog.matchTimeline
          : null;
      // Lobby-Scout: nur der Fixture-Mitspieler (champ-select-jinx) hat ein
      // Profil — Form wie fetch_foreign_profile (ranked.solo + mastery[level]).
      case "get_profile_for":
        return args?.puuid === "preview-ally-thresh"
          ? {
              ranked: { solo: { tier: "GOLD", division: "II", lp: 41, wins: 66, losses: 54 } },
              mastery: [{ championId: 412, level: 7, points: 312_450 }],
            }
          : null;
      case "get_match_details":
      case "search_summoner": return null;
      case "sync_match_history": return { synced: 0 };
      case "get_match_history": return [];
      case "get_profile_stats": return fixtureCatalog.profileStats;
      // Preview schreibt niemals Rang-Snapshots in die DB — Antwort ist immer
      // "nicht gespeichert", damit sich der Responser nicht zwischenläuft.
      case "record_rank_snapshot": return { stored: false };
      case "get_rank_history": {
        // Warteschlange garniert der Frontend-Aufruf als String (z. B.
        // "RANKED_SOLO_5x5"). Solo ⇒ volle Fixture-Reihe; Flex ⇒ leer, damit
        // der Frontend-Agent beide Zustände im Preview sieht.
        const q = String((args && args.queue) || "").toLowerCase();
        if (q.includes("flex")) return [];
        return fixtureCatalog.rankHistorySolo;
      }
      // Saison-Aufreihung (Profil-Kopf): aktueller Solo-Stand + zwei frühere
      // Season-Endstände — genug für eine belastbare Stripe-Optik.
      case "get_season_ranks":
        return fixtureCatalog.seasonRanks || [];
      // Sammlung: kompakte anonyme Fixture (Skins mit Rarity, Icons, 2 Wards,
      // 3 Emotes) — totalSkins klein halten, der Anteil wird daraus berechnet.
      case "get_collection":
        return fixtureCatalog.collection || {};
      // Ward-Emblem als data-URI — im Preview reicht ein transparentes 1×1-
      // PNG: Optik/Anzahl zählt, nicht das Asset (CSP-freie Stelle ist der
      // Rust-Pfad in Produktion).
      case "get_collection_asset":
        return "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
      case "get_loadscreen_enabled": return true;
      // Live-Tab-Ladeansicht nur im dedizierten Szenario an (Default aus).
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
      case "set_loadscreen_enabled":
      case "set_monitored_keys":
      case "import_runes":
      case "import_spells":
      case "open_release": return null;
      case "set_overlay_move_mode":
      case "preview_overlay": {
        if (!overlayControl.enabled && (args.enable || args.show)) throw new Error("Overlays are disabled");
        if (command === "set_overlay_move_mode") emit("move-mode", { on: !!args.enable });
        if (commandDelays.has(command)) await delay();
        return null;
      }
      case "check_game_config": return false;
        case "get_game_window_mode": return 2;
      case "set_borderless_windowed": return false;
      case "restore_game_config": return null;
      case "riot_backfill": return { synced: 0, total: 0, stoppedAt: 0 };
      case "get_match_v5_timeline":
        return fixtureCatalog.matchTimelineV5?.gameId === args?.gameId
          ? fixtureCatalog.matchTimelineV5.timeline
          : null;
      case "fetch_recommendations": return recommendation(args.championId, args.position);
      case "fetch_synergies": return {
        position: args.position,
        synergies: [],
        favored: [
          { championId: 86, position: args.position, winRate: 0.552, games: 8420 },
          { championId: 64, position: args.position, winRate: 0.541, games: 7350 },
          { championId: 157, position: args.position, winRate: 0.536, games: 6280 },
          { championId: 15, position: args.position, winRate: 0.529, games: 5190 },
        ],
        counters: [
          { championId: 55, position: args.position, winRate: 0.461, games: 9140 },
          { championId: 51, position: args.position, winRate: 0.468, games: 8060 },
          { championId: 40, position: args.position, winRate: 0.474, games: 6970 },
          { championId: 222, position: args.position, winRate: 0.481, games: 5880 },
        ],
        // Volle Lane-Liste (matchup_envelope in recommendations.rs): Lulu (117)
        // steht NUR hier — wie ein echter Lane-Gegner, der weder Top- noch
        // Bottom-8 ist. Das Draft-Board muss seine WR aus dieser Liste ziehen.
        matchups: [
          { championId: 55, position: args.position, winRate: 0.461, games: 9140 },
          { championId: 86, position: args.position, winRate: 0.552, games: 8420 },
          { championId: 51, position: args.position, winRate: 0.468, games: 8060 },
          { championId: 64, position: args.position, winRate: 0.541, games: 7350 },
          { championId: 40, position: args.position, winRate: 0.474, games: 6970 },
          { championId: 157, position: args.position, winRate: 0.536, games: 6280 },
          { championId: 222, position: args.position, winRate: 0.481, games: 5880 },
          { championId: 15, position: args.position, winRate: 0.529, games: 5190 },
          { championId: 117, position: args.position, winRate: 0.503, games: 4110 },
        ],
      };
      // Deterministische 15er-Fixture (Backend-Limit, recommendations.rs
      // take(15)): deckt Row-Head (Name/Team/KDA/Gegner/Items/Zeit), Detail
      // (Runen/Spells/Item-Pfad/Skill-Order) und saveProAsFavorite ab —
      // und den Listen-Toggle-Contract 6 → alle.
      case "fetch_probuilds": return {
        matches: Array.from({ length: 15 }, (_, i) => ({
          name: ["Faker", "Chovy", "Zeka", "Knight", "Caps", "Humanoid", "Vladi", "Jojopyun", "Palafox", "Insanity", "Tolkin", "Sniper", "Danny", "Reapered", "Bengi"][i],
          team: ["T1", "GEN", "HLE", "BLG", "G2", "FNC", "KC", "C9", "NRG", "IMT", "GX", "FLY", "EG", "SSG", "SKT"][i],
          league: "LCK",
          win: i % 3 !== 2,
          kills: 2 + (i % 5),
          deaths: 1 + (i % 4),
          assists: 4 + (i % 9),
          opponentChampionId: [222, 103, 84, 55, 157, 7, 238, 91, 134, 51, 40, 15, 86, 64, 120][i],
          finalBuild: [6653, 3020, 3089, 3135, 4645, 3157, 3041],
          runes: { primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011] },
          spells: [4, 14],
          itemPath: [1052, 3020, 6653, 3089],
          skillOrder: ["Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W"],
          timestamp: Date.now() - (i + 1) * 3 * 86400000,
        })),
      };
      // Lane-Matchups deterministisch aus den angefragten Gegnern (draft_intel.rs
      // liefert je BEKANNTEM Gegner verdict/early/late): Yasuo (157) im
      // Vorteil, Caitlyn (51) im Nachteil, alle anderen ausgeglichen.
      case "get_draft_intel": return {
        heuristic: true,
        ally: { engage: 1, frontline: 1, peel: 0, scaling: 2, burst: 1, physical: 3, magic: 0, hybrid: 0, known: 3, unknown: 0 },
        enemy: { engage: 1, frontline: 1, peel: 1, scaling: 1, burst: 1, physical: 2, magic: 1, hybrid: 0, known: 3, unknown: 0 },
        matchups: (Array.isArray(args?.enemyIds) ? args.enemyIds : []).map((championId) => {
          const id = Number(championId);
          const early = id === 157 ? 1 : id === 51 ? -1 : 0;
          const late = id === 157 ? 0 : id === 51 ? -1 : 0;
          return { championId: id, name: null, verdict: early + late > 0 ? "FAVORED" : early + late < 0 ? "UNFAVORED" : "EVEN", early, late };
        }),
        warnings: ["comp.noAp"],
      };
      // Gleiche Form wie normalize_tier_list (recommendations.rs): die UI
      // liest tierListData.champions — { tiers: [] } malte immer die Nodata-Karte.
      case "fetch_tier_list": if (scenarioName === "tier-top20") return fixtureCatalog.tierListTop20; return {
        source: "Preview",
        queue: (args && args.queue) || "SR",
        position: (args && args.role) || "MID",
        patch: "14.1.1",
        champions: [
          { championId: 103, tier: "S", winRate: 0.534, pickRate: 0.121, games: 8200, rank: 1 },
          { championId: 157, tier: "S", winRate: 0.521, pickRate: 0.098, games: 6100, rank: 2 },
          { championId: 222, tier: "A", winRate: 0.512, pickRate: 0.184, games: 12000, rank: 4 },
          { championId: 51,  tier: "A", winRate: 0.508, pickRate: 0.142, games: 9000, rank: 5 },
          { championId: 55,  tier: "B", winRate: 0.497, pickRate: 0.061, games: 4300, rank: 12 },
          { championId: 64,  tier: "B", winRate: 0.491, pickRate: 0.055, games: 3800, rank: 14 },
          { championId: 86,  tier: "C", winRate: 0.478, pickRate: 0.040, games: 2100, rank: 22 },
          { championId: 15,  tier: "C", winRate: 0.472, pickRate: 0.033, games: 1800, rank: 25 },
          { championId: 40,  tier: "D", winRate: 0.451, pickRate: 0.021, games: 900, rank: 40 }
        ],
      };
      // Globaler ARAM-Mayhem-Pool: >10 Karten, damit der Scroll-Cap des
      // Hubs (10 sichtbar, Nutzerbefund 2026-09-25) im Preview belegbar ist.
      // Bewusst KEINE winRate/pickRate-Felder: die Quelle liefert nur
      // Name/Tier/Beschreibung/Top-Champions — das Preview bleibt ehrlich.
      case "get_mayhem_tiers": return {
        aram: [
          { id: 1001, name: "Critical Missile", tier: "S", icon: "https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/criticalmissile_large.webp", description: "Every 4 seconds, your next attack fires a missile that deals bonus physical damage.", topChampions: ["Jinx", "Ashe"] },
          { id: 1002, name: "Phenomenal Evil", tier: "S", icon: "", description: "Gain increasing Ability Power for each neutral monster or enemy champion takedown.", topChampions: [] },
          { id: 1003, name: "Recursion", tier: "S", icon: "", description: "Your ultimate ability cooldown is reduced and refunds mana on takedown." },
          { id: 1004, name: "Back To Basics", tier: "A", icon: "", description: "Gain increased Ability Damage, Healing, Shielding, and Ability Haste, but you cannot use your Ultimate Ability.\nWhen you die, deal a large amount of true damage and Fear nearby enemies.", topChampions: ["Ryze", "Taliyah", "Gangplank"] },
          { id: 1005, name: "Blunt Force", tier: "A", icon: "", description: "Attacks deal bonus damage based on the target's maximum health." },
          { id: 1006, name: "Celestial Body", tier: "A", icon: "", description: "Gain 100 bonus health and increased healing from all sources." },
          { id: 1007, name: "Shrink Engine", tier: "B", icon: "", description: "Your attacks reduce the target's damage output for a short duration.", topChampions: ["Nasus"] },
          { id: 1008, name: "Soul Siphon", tier: "B", icon: "", description: "Damage abilities heal you for a portion of the damage dealt." },
          { id: 1009, name: "Transmute: Prismatic", tier: "B", icon: "", description: "Transmute your Silver and Gold augments into Prismatic ones." },
          { id: 1010, name: "Warlock Juicebox", tier: "C", icon: "", description: "Gain spell vamp and increased ability power scaling with health." },
          { id: 1011, name: "It's Critical", tier: "C", icon: "", description: "Attacks can critically strike for increased damage." },
          { id: 1012, name: "Bread & Butter", tier: "D", icon: "", description: "Gain attack damage and ability power. Bread and butter, nothing fancy." },
        ],
        arena: [
          { id: 1101, name: "Global Arena Tier S", tier: "S", icon: "", description: "Preview arena augment.", topChampions: [] },
        ],
      };
      // Champion-spezifische Tiers (Phase 3): Ahri als deterministischer
      // Stellvertreter des Live-Champions — 3 Augments, Tier-sortiert S/A/D.
      case "fetch_mayhem_augments": return {
        source: "blitz.gg",
        mode: "aram-mayhem",
        championId: args?.championId ?? 0,
        slug: args?.slug || "ahri",
        augments: [
          { id: 2001, name: "Preview Prismatic S", tier: "S", icon: "", description: "Preview effect with two lines.\nSecond line for pre-line rendering.", topChampions: ["Ahri", "Syndra"] },
          { id: 2002, name: "Preview Gold A", tier: "A", icon: "", description: null, topChampions: [] },
          { id: 2003, name: "Preview Silver D", tier: "D", icon: "", description: "Preview silver effect." },
        ],
      };
      // Augment-Kartenbadges: Snapshot des Szenarios bzw. Leerlauf; der
      // Schalter-Spiegel hat im Browser keine Wirkung.
      case "get_augment_selection_snapshot": return activeScenario().find(([name]) => name === "augment-selection")?.[1]
        ?? { schemaVersion: 1, generation: 0, revision: 0, matchSessionId: null, offerId: null,
          offerRevision: 0, ratingRevision: 0, mode: null, queueId: null, modeVariant: null,
          championId: null, championName: null, gamePatch: null, phase: "idle", dialogVisibility: "unknown",
          observationSequence: 0, freshnessAgeMs: null, visibilityAgeMs: null, identityAgeMs: null,
          evidenceTtlMs: 1200, gameForeground: false, gameMinimized: false, choices: [], geometry: null,
          uncertaintyReason: null };
      case "set_augment_overlay_enabled": return null;
      case "fetch_champion_augment_tiers": return {
        metadataSchema: 3, sourcePopulation: "champion-mode", sourceVariant: null, applicability: "base-only",
        source: "blitz.gg", mode: args?.mode || "arena", championId: args?.championId ?? 0,
        scope: "champion-base-only", sourcePatch: "16.20", status: "available", modeVariant: null,
        sourceUrl: "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/" + (args?.mode === "arena" ? "arena" : "aram_mayhem") + "_champion?champion_id=" + args.championId,
        sourceGeneratedAtUnixSeconds: Math.floor(Date.now() / 1000) - 300, retrievedAtUnixSeconds: Math.floor(Date.now() / 1000),
        evaluatedAtUnixSeconds: Math.floor(Date.now() / 1000), ttlSeconds: 3600, sourceMaxAgeSeconds: 172800,
        scale: ["S", "A", "B", "C", "D"], dataVersion: "preview-champion-augments-v3",
        // Dieselben drei Champion-Augments wie fetch_mayhem_augments: die
        // Live-Card lädt beide Modi über diesen Command. tierId gehört zur
        // selben Quellrow; Pickrate (Anteil 0..1) nur Arena-Championpopulation,
        // Mayhem echtes null (augment_provider.rs envelope).
        augments: [
          { id: 2001, name: "Preview Prismatic S", tier: "S", tierId: 1, pickRate: args?.mode === "arena" ? fixtureCatalog.w2.ARENA_PICK_RATE : null, icon: "" },
          { id: 2002, name: "Preview Gold A", tier: "A", tierId: 2, pickRate: null, icon: "" },
          { id: 2003, name: "Preview Silver D", tier: "D", tierId: 5, pickRate: null, icon: "" },
        ],
      };
      case "fetch_champion_trends": return { status: "unavailable", reason: "preview-no-trend-series", mode: ["ARAM", "MAYHEM", "ARENA"].includes(args.position) ? args.position : "RIFT", position: args.position, patch: null, winRate: [], pickRate: [], banRate: [], gameLength: [] };
      // Pick-Advisor (Phase 4): drei deterministische Vorschläge, absteigend
      // sortiert — deckt eigene WR, Meta-WR und alle Heuristik-Chips ab.
      case "get_pick_suggestions": return {
        suggestions: [
          { championId: 103, name: "Ahri", score: 0.61, ownWinRate: 0.6, ownGames: 20, ownWins: 12, metaWinRate: 0.55, heuristic: "FAVORED" },
          { championId: 222, name: "Jinx", score: 0.52, ownWinRate: 0.52, ownGames: 25, ownWins: 13, heuristic: "EVEN" },
          { championId: 40, name: "Janna", score: 0.44, ownGames: 2, ownWins: 1, heuristic: "UNFAVORED" },
        ],
        enemyKnown: true,
        poolSize: 12,
      };
      case "fetch_champion_meta": return null;
      // Parse.bot-Status (Settings › Recommendations): im Preview zählt der
      // gespeicherte Key als „konfiguriert", Credits bleiben unbekannt (kein
      // Netz) — die UI zeigt dann nur den Key-Chip ohne Credit-Zahl.
      case "get_parsebot_status": return {
        configured: !!(storage.get("parsebotApiKey_v1") || "").trim(),
        credits: storage.get("parsebotApiKey_v1") ? 184 : null,
        lastError: null,
        lastOk: null,
      };
      default: {
        const message = `[PreviewRuntime] Unhandled invoke command: ${command}`;
        console.error(message);
        throw new Error(message);
      }
    }
  }

  const originalFetch = window.fetch.bind(window);
  window.fetch = async function previewFetch(input, init) {
    const url = String(typeof input === "string" ? input : input.url);
    if (!url.includes("ddragon.leagueoflegends.com") && !url.includes("raw.communitydragon.org")) return originalFetch(input, init);
    const metadata = await itemMetadata();
    const patch = metadata.dataDragon.version;
    const evidencePatch = metadata.evidence.patch;
    if (url.endsWith("/api/versions.json")) return jsonResponse([patch]);
    if (url.includes(`/cdn/${patch}/data/`) && url.endsWith("/item.json")) return jsonResponse(metadata.dataDragon);
    if (url === `https://raw.communitydragon.org/${evidencePatch}/plugins/rcp-be-lol-game-data/global/default/v1/items.json`) return jsonResponse(metadata.evidence.plugin);
    if (url === `https://raw.communitydragon.org/${evidencePatch}/game/items.cdtb.bin.json`) return jsonResponse(metadata.evidence.catalog);
    if (url.includes("raw.communitydragon.org")) return new Response(null, { status: 404 });
    if (url.includes(`/cdn/${patch}/data/`) && url.endsWith("/championFull.json")) return jsonResponse({ data: Object.fromEntries(Object.values(champions).map((champ) => [champ.id, champ])) });
    if (url.includes(`/cdn/${patch}/data/`) && url.endsWith("/runesReforged.json")) return jsonResponse(runes);
    if (url.includes(`/cdn/${patch}/data/`) && url.endsWith("/summoner.json")) return jsonResponse({ data: spells });
    if (url.includes("ddragon.leagueoflegends.com")) return new Response(new Uint8Array(), { status: 200, headers: { "content-type": "image/png" } });
    return originalFetch(input, init);
  };

  function jsonResponse(value) {
    return new Response(JSON.stringify(value), { status: 200, headers: { "content-type": "application/json" } });
  }

  window.__TAURI__ = {
    core: { invoke },
    event: { listen },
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

  window.previewRuntime = Object.freeze({
    scenario: scenarioName,
    runtime: "Mock",
    emit,
    invoke,
    invokeCalls,
    setCommandFailure(command, message) { if (message == null) commandFailures.delete(command); else commandFailures.set(command, message); },
    setCommandDelay(command, milliseconds) { commandDelays.set(command, milliseconds); },
    scenarios: Object.keys(scenarios),
    // Test-Hebel für den Heilrelikt-Mock: synthetischen Snapshot (z. B.
    // __LOLCOMPANION_PREVIEW_FIXTURES__.w2.relicSnapshot()) übernehmen und sofort
    // als relic-timers senden. Keine Validierung: Tests prüfen damit auch
    // ungültige Snapshots. Kein Beleg für echte Bilderkennung.
    relic: Object.freeze({
      set(snapshot) { relic.snapshot = structuredClone(snapshot); return relicEmit(); },
      state: () => ({ enabled: relic.enabled, snapshot: structuredClone(relic.snapshot) }),
    }),
    // Test-Hebel für den Jungler-Mock: Zustand setzen und sofort senden.
    jungle: Object.freeze({
      set(patch) { Object.assign(jungle, patch); return jungleEmit(); },
      state: () => structuredClone(jungle),
    }),
  });

  const showBadge = () => {
    if (!document.body || document.getElementById("dev-preview-badge")) return;
    const badge = document.createElement("div");
    badge.id = "dev-preview-badge";
    badge.setAttribute("role", "status");
    badge.textContent = `LoLCompanion DEV PREVIEW · Scenario: ${scenarioName} · Runtime: Mock · Port: ${location.port}`;
    badge.style.cssText = "position:fixed;right:8px;bottom:8px;z-index:2147483647;padding:5px 8px;border:1px solid #c8aa6e;border-radius:6px;background:#010a13;color:#f0e0b6;font:600 11px/1.2 Segoe UI,sans-serif;box-shadow:0 2px 10px #0009;pointer-events:none";
    document.body.appendChild(badge);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", showBadge, { once: true });
  else showBadge();
})();
