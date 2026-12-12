(function bootstrapLoLCompanionPreview() {
  "use strict";

  if (window.__TAURI_INTERNALS__ || window.__TAURI__) return;

  const params = new URLSearchParams(window.location.search);
  const scenarioName = params.get("preview") || "disconnected";
  let loadscreenLive = scenarioName === "loading-live", loadscreenLiveOnly = false;
  const listeners = new Map();
  const storage = new Map();
  // The patchSeen waterline survives a reload of the same preview page
  // (in localStorage, like the overlay control below), so a spec can
  // prove the two-start badge behaviour without seeding the outcome:
  // the second start reads what the first start's write persisted.
  const patchSeenLsKey = "__preview_patch_seen_v1";
  try {
    const seen = localStorage.getItem(patchSeenLsKey);
    if (seen !== null) storage.set("patchSeen_v1", seen);
  } catch {}
  function persistPatchSeen() {
    try {
      if (storage.has("patchSeen_v1")) localStorage.setItem(patchSeenLsKey, storage.get("patchSeen_v1"));
      else localStorage.removeItem(patchSeenLsKey);
    } catch {}
  }
  const invokeCalls = [];
  const commandFailures = new Map(), commandDelays = new Map();
  const overlayControlKey = "__preview_overlay_control";
  const PNG_1X1 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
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
    // Regression champion for ability file names: no image follows the wrong
    // `{Champion}{Key}.png` pattern.
    111: { id: "Nautilus", key: "111", name: "Nautilus", title: "the Titan of the Depths", blurb: "A heavily armored support.", tags: ["Tank", "Support"], info: { attack: 4, defense: 6, magic: 6, difficulty: 6 }, stats: {}, spells: abilityImages("NautilusAnchorDrag.png", "NautilusPiercingGaze.png", "NautilusSplashZone.png", "NautilusGrandLine.png") },
    86: { id: "Garen", key: "86", name: "Garen", title: "The Might of Demacia", blurb: "A durable fighter.", tags: ["Fighter", "Tank"], info: { attack: 7, defense: 7, magic: 1, difficulty: 3 }, stats: {} },
    64: { id: "LeeSin", key: "64", name: "Lee Sin", title: "the Blind Monk", blurb: "A mobile fighter.", tags: ["Fighter"], info: { attack: 8, defense: 5, magic: 3, difficulty: 6 }, stats: {} },
    157: { id: "Yasuo", key: "157", name: "Yasuo", title: "the Unforgiven", blurb: "A melee carry.", tags: ["Fighter", "Assassin"], info: { attack: 8, defense: 4, magic: 4, difficulty: 10 }, stats: {} },
    // The profile fixtures (ownProfile/profileStats) also reference these four.
    // Without a catalog entry, name and icon stay empty in the preview.
    15: { id: "Sivir", key: "15", name: "Sivir", title: "the Battle Mistress", blurb: "A waveclear marksman.", tags: ["Marksman"], info: { attack: 9, defense: 3, magic: 1, difficulty: 4 }, stats: {} },
    40: { id: "Janna", key: "40", name: "Janna", title: "the Storm's Fury", blurb: "A protective enchanter.", tags: ["Support", "Mage"], info: { attack: 3, defense: 5, magic: 7, difficulty: 7 }, stats: {} },
    51: { id: "Caitlyn", key: "51", name: "Caitlyn", title: "the Sheriff of Piltover", blurb: "A lane bully marksman.", tags: ["Marksman"], info: { attack: 8, defense: 2, magic: 2, difficulty: 6 }, stats: {} },
    55: { id: "Katarina", key: "55", name: "Katarina", title: "the Sinister Blade", blurb: "A resetting assassin.", tags: ["Assassin", "Mage"], info: { attack: 4, defense: 3, magic: 9, difficulty: 8 }, stats: {} },
    // Draft board fixture (champ-select-jinx): an enemy support and an own teammate.
    // Without a catalog entry, the name and icon of the lane row stay empty.
    117: { id: "Lulu", key: "117", name: "Lulu", title: "the Fae Sorceress", blurb: "A whimsical enchanter.", tags: ["Support", "Mage"], info: { attack: 4, defense: 5, magic: 7, difficulty: 5 }, stats: {} },
    412: { id: "Thresh", key: "412", name: "Thresh", title: "the Chain Warden", blurb: "A hooking warden.", tags: ["Support", "Fighter"], info: { attack: 5, defense: 6, magic: 6, difficulty: 7 }, stats: {} },
    // Top-20 tier fixture (tier-top20) and the loading and draft rosters. The list drops
    // rows without a catalog entry, so all 25 IDs must resolve.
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

  // Real DD and CDragon 16.18 fields for the existing preview IDs, plus recipe trees.
  // No maps11 default and no Mayhem aliases for project_jade.
  // The manifest fields of a catalog answer asked `withStatus`: the fixture's
  // patch is the newest one, checked again in six hours like the backend's.
  function previewManifest(version) {
    return { manifestVersion: version, manifestStale: false, manifestRecheckAfterMs: 6 * 60 * 60 * 1000 };
  }

  let itemMetadataLoading;
  function itemMetadata() {
    itemMetadataLoading ||= originalFetch("/tests/fixtures/items-preview-16.18.1.json")
      .then(response => {
        if (!response.ok) throw new Error("Preview item metadata unavailable");
        return response.json();
      });
    return itemMetadataLoading;
  }

  // Patch 16.17.1 structure: the primary path is the keystone plus three rows. The
  // secondary path is the same three rows, each with three options.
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

  // Installation-local storage keys (storage.rs LOCAL_STORAGE_KEYS): never
  // exported, and an import preserves the local value instead of taking the
  // incoming one.
  const LOCAL_STORAGE_KEYS = new Set(["patchSeen_v1", "championNotes_v1"]);

  // Typed patch-notes fixture (companion-ipc payloads/patch.rs over the
  // companion-core patch model): text blocks only, one section per champion.
  // The display number follows the confirmed 16.n -> 26.n mapping (the
  // candidate major+10 otherwise). Jinx, Ahri and Sivir match preview
  // catalog slugs; Jinx and Sivir are the own profile's most-played
  // champions, so the patch tab's personal block has hits to show.
  function patchNotesFixture(family, lang) {
    const fam = String(family || "16.18");
    const parts = fam.split(".");
    const major = /^\d+$/.test(parts[0] || "") ? Number(parts[0]) : 16;
    const minor = /^\d+$/.test(parts[1] || "") ? Number(parts[1]) : 18;
    const displayMajor = major === 16 ? 26 : major + 10;
    const display = `${displayMajor}.${minor}`;
    const locale = { de: "de-de", es: "es-es", ko: "ko-kr" }[String(lang || "en").toLowerCase()] || "en-us";
    const indexPath = `/${locale}/news/tags/patch-notes/`;
    // ?patchNotes=<mode> selects a failure outcome, like the real
    // backend's statuses: stale (cached article past its window),
    // unavailable-<reason> (no article at all) or error (the command
    // itself fails, so the tab shows its error card).
    const patchMode = params.get("patchNotes") || "";
    if (patchMode === "error") throw new Error("Preview patch notes failure");
    const payload = {
      family: fam,
      display,
      status: "fresh",
      requestedLocale: locale,
      languageFallback: false,
      unavailable: null,
      indexPath,
      release: {
        family: fam,
        display,
        locale,
        title: `League of Legends Patch ${display} Notes`,
        date: "2026-12-08T19:00:00.000Z",
        sourcePath: `/${locale}/news/game-updates/league-of-legends-patch-${displayMajor}-${minor}-notes`,
        indexPath,
        blocks: [
          { kind: "heading", level: 2, text: `Patch ${display} highlights`, anchor: "patch-highlights" },
          { kind: "quote", text: "A mid-season sharpening pass: clarity first, then power where the data earns it." },
          { kind: "paragraph", text: "This preview article ships the same typed blocks the backend parses from the official page — headings, paragraphs, lists, tables and image alt text, never remote markup." },
          { kind: "list", ordered: false, items: ["Champion balance pass across seventeen champions", "Two item price changes in the marksman tree", "Bug fixes for the nexus turret targeting"] },
          { kind: "list", ordered: true, items: ["Queue updates roll out with the patch", "Ranked rewards are granted at season end"] },
          { kind: "table", rows: [["System", "Change"], ["Nexus turrets", "Targeting priority fixed"], ["Marksman items", "Two costs adjusted"]] },
          { kind: "image", alt: "Patch highlights splash art" },
          { kind: "heading", level: 3, text: `Champion changes in patch ${display}`, anchor: "patch-champions" },
          { kind: "paragraph", text: "The sections below mirror the official champion headings; the patch tab matches them against the local catalog by slug." },
        ],
        championChanges: [
          {
            slug: "jinx",
            anchor: "patch-jinx",
            title: "Jinx",
            blocks: [
              { kind: "paragraph", text: "Jinx trades a slice of early safety for heavier late-game rockets in this preview pass." },
              { kind: "list", ordered: false, items: ["Zap! (Q) bonus damage against champions increased", "Super Mega Death Rocket (R) cooldown reduced at rank 3"] },
              { kind: "quote", text: "Design notes: Jinx should feel scarier the longer a fight lasts, not stronger in the first lane trade." },
            ],
          },
          {
            slug: "ahri",
            anchor: "patch-ahri",
            title: "Ahri",
            blocks: [
              { kind: "paragraph", text: "Ahri's Spirit Rush keeps its tempo but transfers a little power from the dash damage to the charm follow-up window." },
              { kind: "table", rows: [["Ability", "Change"], ["Spirit Rush (R)", "Damage redistributed to Charm follow-up"]] },
            ],
          },
          {
            slug: "sivir",
            anchor: "patch-sivir",
            title: "Sivir",
            blocks: [
              { kind: "paragraph", text: "Sivir gains baseline mana sustain so her waveclear identity survives stronger poke lanes in this preview pass." },
              { kind: "image", alt: "Sivir updated splash art" },
            ],
          },
        ],
      },
    };
    if (patchMode === "stale") payload.status = "stale";
    if (patchMode.startsWith("unavailable-")) {
      const reason = patchMode.slice("unavailable-".length);
      if (["articleNotFound", "unsupportedSeason", "fetchFailed", "invalidResponse"].includes(reason)) {
        payload.status = "unavailable";
        payload.unavailable = reason;
        payload.release = null;
      }
    }
    return payload;
  }

  async function recommendation(championId, position) {
    const patch = (await itemMetadata()).dataDragon.version;
    const jinx = Number(championId) === 222;
    // AUTO resolves to a concrete lane, as in the backend. ARAM and ARENA pass
    // through as real position values (mode logic tests).
    const pos = position && position !== "AUTO" ? position : (jinx ? "ADC" : "MID");
    // UI fixtures are explicitly synthetic. Mayhem has only the separately rated items,
    // with no invented sequences or purchase frequencies.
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
      // Two pages, so renderRunesInto also draws the page switcher (tabbed branch) in the
      // preview. Page 1 is deliberately the Ahri↔Jinx swap.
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
      // Build-source comparison rows in the shape of sources.rs
      // `source_rows`: two fresh providers for the champ-select-ahri
      // scenario only, agreeing except on the third core item.
      ...(scenarioName === "champ-select-ahri" && !jinx && pos === "MID" ? {
        sources: [
          {
            provider: "op.gg", championId: Number(championId), mode: "RIFT", modeVariant: null,
            queue: "SR", position: "MID", region: "EUW", tier: "emerald", patch,
            stale: false, core: [6653, 3020, 3089],
          },
          {
            provider: "lolalytics", championId: Number(championId), mode: "RIFT", modeVariant: null,
            queue: "SR", position: "MID", region: "GLOBAL", tier: "emerald", patch,
            stale: false, core: [6653, 3020, 3135],
          },
        ],
      } : {}),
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
  // ?patchSeen=<family> seeds the start waterline, so the patch badge can be
  // exercised against the mock manifest family (16.18) without an install.
  if (params.has("patchSeen")) { storage.set("patchSeen_v1", params.get("patchSeen")); persistPatchSeen(); }
  // ARAM Mayhem scenario: the Mayhem card needs its settings switch (default off). The
  // preview turns it on on purpose, otherwise the card never renders.
  if (scenarioName === "ingame-aram-mayhem" || scenarioName === "ingame-augment-choice") storage.set("mayhemTier_v1", "1");
  // First-start onboarding would otherwise block EVERY scenario with its overlay. Mark it as
  // seen by default. Only the dedicated "onboarding" scenario shows it.
  if (scenarioName !== "onboarding") storage.set("onboarded_v1", "1");

  function seedStorage(championId, champion, items) {
    storage.set("currentChamp", JSON.stringify({ id: championId, name: champion }));
    storage.set("builds_v2", JSON.stringify({
      default: { builds: [{ name: "Preview Build", items, off: [] }], active: 0 },
      perChamp: { [championId]: { builds: [{ name: "Preview Build", items, off: [], fav: true }], active: 0 } },
    }));
    storage.set("overlayHold_v1", JSON.stringify({
      panel: fixtureCatalog.holdAlways,
      skills: fixtureCatalog.holdAlways,
      itemdiff: fixtureCatalog.holdAlways,
      timers: fixtureCatalog.holdAlways,
      inhibitors: fixtureCatalog.holdAlways,
      jungler: fixtureCatalog.holdAlways,
      mayhem: fixtureCatalog.holdAlways,
    }));
  }

  function emit(event, payload) {
    const callbacks = listeners.get(event);
    if (!callbacks) return;
    for (const callback of [...callbacks]) callback({ event, payload, id: 0 });
  }

  // Enemy jungler mock: a deliberately small stand-in for the backend. Config and revision
  // live only on this page, and snapshots are built fresh (freshness depends on the clock).
  // Only the "ingame-jungler" scenario is a running game. ?jungle=<variant> picks the state
  // (tracking|early|spotted|mia|fading|dead|needs_calibration|unsupported|loading_icons|
  // unavailable|waiting_game). ?jungleFrozen holds the frames still. Otherwise they expire
  // after 3.5 s, as in real operation.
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
  // Jungle route: the live context keeps ticking on the same 1 s path (stable session,
  // gameTime+1, fresh observedAtUnixMs at emit). ?liveFrozen holds it still. The route then
  // expires after 1200 ms, as in real operation.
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

  // ARAM heal relic tracker mock (relic_tracker.rs). Only config, revision, and snapshot. No
  // screen observation. Tracking status comes only from synthetic fixtures or
  // previewRuntime.relic.set, and it never claims real WGC detection. As load_config does, a
  // saved opt-in (relicTracker_v1) gives waiting at revision 1. Otherwise the default is off/0.
  const RELIC_KEY = "relicTracker_v1";
  const relic = { enabled: false, snapshot: fixtureCatalog.w2.relicDefault() };
  try { relic.enabled = JSON.parse(storage.get(RELIC_KEY) || "null")?.enabled === true; } catch { relic.enabled = false; }
  if (relic.enabled) relic.snapshot = relicReset(true);
  // Clears the session binding and relic observations, and raises the revision (reset_binding + advance).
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

  // Scenario entries may be functions. They are built at emit time with a fresh wall clock
  // (the freshness contract for the overlay draw scenarios). relic-timers entries get the next
  // mock revision and become the current tracker snapshot.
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

  const replayGapMs = 250;
  const replayWaiters = [];

  function scheduleScenario() {
    if (scenarioReplayScheduled) return;
    scenarioReplayScheduled = true;
    window.setTimeout(() => {
      emitScenario();
      window.setTimeout(() => {
        emitScenario();
        scenarioReplayScheduled = false;
        // One turn later, so a replay that the emitted events themselves ask
        // for (a `replay_runtime_snapshot` invoke) is seen as pending again.
        window.setTimeout(() => replayWaiters.splice(0).forEach((check) => check()), 0);
      }, replayGapMs);
    }, 0);
  }

  // Resolves once no scenario replay is pending: the second emitScenario() of
  // the latest scheduleScenario() has returned. It resolves at once while
  // nothing was ever scheduled (no listener registered yet), so call it after
  // the page has subscribed.
  function replaySettled() {
    return new Promise((resolve) => {
      const check = () => {
        if (scenarioReplayScheduled) replayWaiters.push(check);
        else resolve();
      };
      check();
    });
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
    // Simulated backend failure. The error is expected, so it is not logged with
    // console.error, which is reserved for unknown commands.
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
      // As relic_tracker.rs: the getter takes no args and has no side effects. The delay comes
      // after the read, so a listener-first race with the getter can still be provoked.
      case "get_relic_timers_snapshot": {
        const snapshot = structuredClone(relic.snapshot);
        if (commandDelays.has(command)) await delay();
        return snapshot;
      }
      // As jungle_route.rs: championKey is ASCII alphanumeric, 1..64 characters, and side is blue
      // or red (deserialization rejects other sides). The answer is an independent copy of the
      // fixture. Unknown keys get unavailable. No network.
      case "get_jungle_route": {
        // Tauri deserializes arguments in declaration order (champion_key: String, then side).
        // Missing, null, or non-string values are rejected. Every string, including "" or an
        // unknown key, reaches the provider.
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
        // Save first (Storage::set_owned mirrors app-storage-changed), then the runtime
        // (apply_config: the same opt-in changes neither revision nor session). The successful
        // snapshot is published as main.rs does.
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
        // As in the backend, the new config applies only after a successful save.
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
      // A storage write honours setCommandDelay like the other commands, so a spec can keep a
      // write open and look at the switch that waits for it.
      case "storage_set": {
        if (commandDelays.has(command)) await delay();
        const key = String(args.key);
        // Compare-and-swap guard (StorageExpected): a mismatched expected
        // value answers the stable conflict error and writes nothing.
        // `expected: { value: null }` expects that no entry exists yet.
        if (args?.expected && Object.prototype.hasOwnProperty.call(args.expected, "value")) {
          const current = storage.has(key) ? storage.get(key) : null;
          if (current !== args.expected.value) throw new Error(`storage-conflict: ${key}`);
        }
        storage.set(key, String(args.value));
        persistPatchSeen();
        return null;
      }
      case "storage_remove":
        if (commandDelays.has(command)) await delay();
        storage.delete(String(args.key));
        persistPatchSeen();
        return null;
      // Settings export and import: same format and local-key rules as
      // storage.rs (version 1 with a keys object; patchSeen_v1 and
      // championNotes_v1 never leave this install and an import preserves
      // the local values, even in replace mode).
      case "export_settings":
        return JSON.stringify({ version: 1, exportedAt: 0, keys: Object.fromEntries([...storage].filter(([key]) => !LOCAL_STORAGE_KEYS.has(key))) }, null, 2);
      case "import_settings": {
        const parsed = JSON.parse(String(args.jsonStr || "{}"));
        const keys = parsed.keys || {};
        const before = new Map(storage);
        if (args.mode === "replace") storage.clear();
        let imported = 0;
        for (const [key, value] of Object.entries(keys)) {
          if (LOCAL_STORAGE_KEYS.has(String(key))) continue;
          storage.set(String(key), String(value));
          imported += 1;
        }
        for (const key of LOCAL_STORAGE_KEYS) {
          if (before.has(key)) storage.set(key, before.get(key));
        }
        persistPatchSeen();
        // One app-storage-changed per actually changed key, in key order
        // (null for a deletion), source settings-import — as import_entries.
        const changed = [...new Set([...before.keys(), ...storage.keys()])].sort()
          .filter((key) => before.get(key) !== storage.get(key));
        for (const key of changed) {
          emit("app-storage-changed", { key, value: storage.has(key) ? storage.get(key) : null, sourceId: "settings-import" });
        }
        return { imported, mode: args.mode };
      }
      case "replay_runtime_snapshot": scheduleScenario(); return null;
      case "get_app_version": return "0.2.0";
      case "check_update": return null;
      // Own profile: connected scenarios return the fixture (new Blitz layout visible and
      // snapshot-able). "disconnected" stays null, so the empty state of the profile tab is covered.
      case "get_profile":
        return scenarioName === "disconnected" || scenarioName === "saved-profile" ? null : fixtureCatalog.ownProfile;
      // Match detail (LCU path) for the CLASSIC row of the own profile: the full 5v5 participant
      // list with runes, spells, items, KDA, and damage. Other gameIds stay null, so the panel
      // shows its "no details" state.
      case "get_match_detail":
        return fixtureCatalog.matchDetail?.gameId === args?.gameId
          ? fixtureCatalog.matchDetail
          : null;
      // Match timeline only for the same game. Otherwise the detail panel drops its skill column
      // on purpose, so the fallback path is visible in the preview.
      case "get_match_timeline":
        return fixtureCatalog.matchTimeline?.gameId === args?.gameId
          ? fixtureCatalog.matchTimeline
          : null;
      // Lobby scout: only the fixture teammate (champ-select-jinx) has a profile. Shape as in
      // fetch_foreign_profile (ranked.solo + mastery[level]).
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
      // The saved-profile scenario carries the own account, so its stored
      // rows (each stamped with the own puuid, as the backend stamps them)
      // feed the patch tab's most-played block. Other scenarios stay empty.
      case "get_match_history":
        return scenarioName === "saved-profile"
          ? fixtureCatalog.ownProfile.matches.map((match) => ({ ...structuredClone(match), puuid: fixtureCatalog.ownProfile.puuid }))
          : [];
      // Patch notes: the typed fixture article for the requested family and
      // language; opening the official page is a no-op in the preview.
      case "get_patch_notes": return patchNotesFixture(args?.family, args?.lang);
      case "open_patch_notes": return null;
      case "get_profile_stats": return fixtureCatalog.profileStats;
      case "get_rank_history": {
        // The frontend passes the queue as a string (e.g. "RANKED_SOLO_5x5"). Solo returns the
        // full fixture series. Flex returns empty, so both states show up in the preview.
        const q = String((args && args.queue) || "").toLowerCase();
        if (q.includes("flex")) return [];
        return fixtureCatalog.rankHistorySolo;
      }
      // Season ranks for the profile header: the current solo standing plus two earlier
      // season-end standings, enough for a realistic stripe.
      case "get_season_ranks":
        return fixtureCatalog.seasonRanks || [];
      // Collection: a compact anonymous fixture (skins with rarity, icons, 2 wards, 3 emotes).
      // Keep totalSkins small, because the share is computed from it.
      case "get_collection":
        return fixtureCatalog.collection || {};
      // Ward emblem as a data URI. A transparent 1×1 PNG is enough in the preview, because looks
      // and counts matter, not the asset. The Rust path is the CSP-free route in production.
      case "get_collection_asset":
        return `data:image/png;base64,${PNG_1X1}`;
      // Ticket 25. The preview has no Rust loader, so the handlers answer from
      // the fixtures the page already ships. The JS still loads Data Dragon
      // itself; these commands exist so a caller can ask the backend shape.
      // The rows the backend answers for the preview documents: its parser over the Data
      // Dragon items and the CommunityDragon evidence of the preview catalog (written and
      // checked by crates/companion-core/tests/preview_item_db.rs). With the evidence the
      // Mayhem and Arena items are proven, as in the real backend.
      case "get_item_db": {
        const response = await originalFetch("/tests/fixtures/item-db-preview-16.18.1.json");
        if (!response.ok) throw new Error("Preview item table unavailable");
        const items = await response.json();
        // `withStatus` asks for the load status next to the table, the envelope
        // the backend answers with: the fixture's patch is the newest one.
        if (args?.withStatus !== true) return items;
        const metadata = await itemMetadata();
        const version = metadata.dataDragon.version;
        const evidenceComplete = metadata.evidence?.complete === true;
        // The check of the fixture's evidence ends with the window the backend gives it.
        return { items, version, ...previewManifest(version), evidenceComplete, evidenceRecheckAfterMs: evidenceComplete ? 6 * 60 * 60 * 1000 : 60 * 1000 };
      }
      // `loadVersion()`: the fixture's patch is the newest one, checked again
      // in six hours like the backend's.
      case "get_data_dragon_version": {
        const metadata = await itemMetadata();
        return previewManifest(metadata.dataDragon.version);
      }
      case "get_static_meta": {
        const metadata = await itemMetadata();
        const version = metadata.dataDragon.version;
        const champs = {};
        for (const champ of Object.values(champions)) {
          // The backend row carries the ability image files of championFull.json (Q, W, E, R).
          const abilities = {};
          ["Q", "W", "E", "R"].forEach((key, index) => {
            const file = champ.spells?.[index]?.image?.full;
            if (file) abilities[key] = file;
          });
          champs[champ.key] = { slug: champ.id, name: champ.name, title: champ.title, tags: champ.tags || [], abilities };
        }
        const runeIndex = {};
        for (const tree of runes) {
          runeIndex[tree.id] = { icon: tree.icon, name: tree.name };
          for (const slot of tree.slots || []) {
            for (const rune of slot.runes || []) runeIndex[rune.id] = { icon: rune.icon, name: rune.name, tree: tree.id };
          }
        }
        const spellIndex = {};
        for (const spell of Object.values(spells)) spellIndex[spell.key] = { img: spell.image.full, name: spell.name };
        // The backend also hands out the runesReforged document itself, the way the old UI
        // keeps it as LolData.runeTrees: the rune boards need its slots and their order.
        const meta = { version, champions: champs, runes: runeIndex, spells: spellIndex, runeTrees: JSON.parse(JSON.stringify(runes)) };
        return args?.withStatus === true ? { ...meta, ...previewManifest(version) } : meta;
      }
      case "get_image":
        return PNG_1X1;
      case "get_loadscreen_enabled": return true;
      // The live-tab loading view is on only in its dedicated scenario (default off).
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
        // Full lane list (matchup_envelope in recommendations.rs): Lulu (117) appears ONLY here,
        // like a real lane opponent outside both the top 8 and the bottom 8. The draft board
        // takes its win rate from this list.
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
      // Deterministic 15-entry fixture (backend limit, recommendations.rs take(15)). It covers
      // the row header (name, team, KDA, opponent, items, time), the detail (runes, spells, item
      // path, skill order), and saveProAsFavorite, plus the list toggle, which goes from 6 to all.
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
      // Lane matchups are deterministic from the requested enemies. draft_intel.rs returns
      // verdict/early/late for each KNOWN enemy: Yasuo (157) is favored, Caitlyn (51) is
      // unfavored, and all others are even.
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
      // Same shape as normalize_tier_list (recommendations.rs). The UI reads tierListData.champions.
      // { tiers: [] } always rendered the no-data card.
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
      // Global ARAM Mayhem pool: more than 10 cards, so the hub's scroll cap (10 visible) can be
      // exercised in the preview. Deliberately NO winRate/pickRate fields: the source provides
      // only name, tier, description, and top champions, so the preview stays honest.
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
      // Champion-specific tiers: Ahri as a deterministic stand-in for the live champion. Three
      // augments, sorted by tier S/A/D.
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
      // Augment card badges: the scenario snapshot, or idle. The switch mirror has no effect
      // in the browser.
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
        // The same three champion augments as fetch_mayhem_augments: the live card loads both
        // modes through this command. tierId belongs to the same source row. Pick rate (0..1)
        // exists only for the arena champion population. Mayhem is a real null (augment_provider.rs envelope).
        augments: [
          { id: 2001, name: "Preview Prismatic S", tier: "S", tierId: 1, pickRate: args?.mode === "arena" ? fixtureCatalog.w2.ARENA_PICK_RATE : null, icon: "" },
          { id: 2002, name: "Preview Gold A", tier: "A", tierId: 2, pickRate: null, icon: "" },
          { id: 2003, name: "Preview Silver D", tier: "D", tierId: 5, pickRate: null, icon: "" },
        ],
      };
      case "fetch_champion_trends": return { status: "unavailable", reason: "preview-no-trend-series", mode: ["ARAM", "MAYHEM", "ARENA"].includes(args.position) ? args.position : "RIFT", position: args.position, patch: null, winRate: [], pickRate: [], banRate: [], gameLength: [] };
      // Pick advisor: three deterministic suggestions, sorted descending. Covers own win rate,
      // meta win rate, and every heuristic chip.
      case "get_pick_suggestions": return {
        suggestions: [
          { championId: 103, name: "Ahri", score: 0.61, ownWinRate: 0.6, ownGames: 20, ownWins: 12, metaWinRate: 0.55, heuristic: "FAVORED" },
          { championId: 222, name: "Jinx", score: 0.52, ownWinRate: 0.52, ownGames: 25, ownWins: 13, heuristic: "EVEN" },
          { championId: 40, name: "Janna", score: 0.44, ownGames: 2, ownWins: 1, heuristic: "UNFAVORED" },
        ],
        enemyKnown: true,
        poolSize: 12,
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
  };

  window.previewRuntime = Object.freeze({
    runtime: "Mock",
    emit,
    invoke,
    invokeCalls,
    replaySettled,
    setCommandFailure(command, message) { if (message == null) commandFailures.delete(command); else commandFailures.set(command, message); },
    setCommandDelay(command, milliseconds) { commandDelays.set(command, milliseconds); },
    // Test hook for the relic mock: takes a synthetic snapshot (e.g.
    // __LOLCOMPANION_PREVIEW_FIXTURES__.w2.relicDefault()) and sends it at once as relic-timers.
    // No validation, so tests can also check invalid snapshots. It is no evidence of real image recognition.
    relic: Object.freeze({
      set(snapshot) { relic.snapshot = structuredClone(snapshot); return relicEmit(); },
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
