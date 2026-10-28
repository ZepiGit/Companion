// Unit tests for the pure gold and build math in ui/shared.js.
//
// shared.js is a browser global script (no module, no export). It declares
// `const LolData = {…}` and touches AppStorage, fetch and navigator only inside
// methods, and nothing runs at load time. The file is therefore loaded unchanged
// into a node:vm context with minimal stubs. One extra line hands LolData out.
// shared.js itself is not modified.
//
// Focus: the C3 semantics documented in shared.js (audit 2026-07).
//   netCost and componentDiscount discount ONLY physical inventory.
//   creditTree and nextTargets use progress semantics.
// It also covers the wave-2 case. A component built into another finished item
// must not produce a false "owned" check or a false discount.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import test from "node:test";
import assert from "node:assert/strict";
// Values from the vm context have foreign Array and Object prototypes.
// deepStrictEqual compares prototypes too and fails across realms. For pure
// structure checks, the loose deepEqual is used (structure and values only).
import { deepEqual as deepEqualStruct } from "node:assert";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "shared.js"), "utf8");

// Small fixture item DB. gold is the total cost. from lists the direct components.
//   1 CompA (300) ─┐
//   2 CompB (400) ─┤→ 10 ItemC (900, from [1,2], final)
//   3 CompX (500) ─┤
//   1 CompA        ─┴→ 11 ItemD (1000, from [1,3], final)
// ItemC and ItemD share component 1 (CompA). This is the wave-2 case.
function fixtureItems() {
  return {
    1: { name: "CompA", gold: 300, from: [], final: false },
    2: { name: "CompB", gold: 400, from: [], final: false },
    3: { name: "CompX", gold: 500, from: [], final: false },
    10: { name: "ItemC", gold: 900, from: [1, 2], final: true },
    11: { name: "ItemD", gold: 1000, from: [1, 3], final: true },
    // Mode items with the real Data Dragon tags (16.17.1). They match the item table
    // of the browser preview bootstrap, so the node test and the live suite expect
    // the same labels. Change both tables together. IDs that share a name (for
    // example 773074, 3074 and 223074) are different IDs. A shared name does not
    // prove that an item is legal in a mode.
    773074: { name: "Ravenous Hydra", gold: 3300, from: [], final: true, tags: ["HealthRegen", "Damage", "LifeSteal", "OnHit"] },
    773153: { name: "Blade of The Ruined King", gold: 3200, from: [], final: true, tags: ["Damage", "AttackSpeed", "LifeSteal", "OnHit"] },
    773065: { name: "Spirit Visage", gold: 2750, from: [], final: true, tags: ["Health", "SpellBlock", "HealthRegen", "CooldownReduction"] },
    773022: { name: "Frozen Mallet", gold: 3300, from: [], final: true, tags: ["Health", "Damage", "OnHit", "Slow"] },
    773072: { name: "The Bloodthirster", gold: 3200, from: [], final: true, tags: ["Damage", "LifeSteal"] },
    773156: { name: "Maw of Malmortius", gold: 3200, from: [], final: true, tags: ["SpellBlock", "Damage"] },
    6631: { name: "Stridebreaker", gold: 3300, from: [], final: true, tags: ["Health", "Damage", "AttackSpeed", "Slow"] },
    3073: { name: "Experimental Hexplate", gold: 3000, from: [], final: true, tags: ["Health", "Damage", "AttackSpeed", "CooldownReduction", "NonbootsMovement", "AbilityHaste"] },
    6333: { name: "Death's Dance", gold: 3300, from: [], final: true, tags: ["Armor", "Damage", "AbilityHaste"] },
    3065: { name: "Spirit Visage", gold: 2700, from: [], final: true, tags: ["Health", "SpellBlock", "HealthRegen", "CooldownReduction", "AbilityHaste"] },
    3074: { name: "Ravenous Hydra", gold: 3300, from: [], final: true, tags: ["Damage", "LifeSteal", "CooldownReduction", "OnHit", "AbilityHaste"] },
    6610: { name: "Sundered Sky", gold: 3100, from: [], final: true, tags: ["Health", "Damage", "CooldownReduction", "AbilityHaste"] },
    223153: { name: "Blade of The Ruined King", gold: 2500, from: [], final: true, tags: ["Damage", "AttackSpeed", "LifeSteal", "Slow", "OnHit"] },
    223073: { name: "Experimental Hexplate", gold: 2500, from: [], final: true, tags: ["Health", "Damage", "AttackSpeed", "CooldownReduction", "NonbootsMovement", "AbilityHaste"] },
    226333: { name: "Death's Dance", gold: 2500, from: [], final: true, tags: ["Armor", "Damage", "AbilityHaste"] },
    223074: { name: "Ravenous Hydra", gold: 2500, from: [], final: true, tags: ["Damage", "LifeSteal", "CooldownReduction", "OnHit", "AbilityHaste"] },
    220007: { name: "Prismatic Item", gold: 4000, from: [], final: true, tags: ["Consumable"] },
  };
}

// A fresh LolData instance and its own AppStorage store for each test. Skips
// and manual mode live in SQLite, so tests would otherwise affect each other.
function makeLolData(store = {}, overrides = {}) {
  const AppStorage = {
    getItem: (k) => (Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null),
    setItem: (k, v) => {
      store[k] = String(v);
    },
    removeItem: (k) => {
      delete store[k];
    },
  };
  const sandbox = {
    AppStorage,
    navigator: { language: "en_US" },
    fetch: () => Promise.reject(new Error("kein Netzwerk in Tests")),
    setTimeout: () => 0,
    clearTimeout: () => {},
    console,
    ...overrides,
  };
  vm.createContext(sandbox);
  vm.runInContext(SRC + "\nglobalThis.__LolData = LolData;", sandbox);
  const LolData = sandbox.__LolData;
  LolData.items = fixtureItems();
  return { LolData, store, sandbox };
}

test("Frontend und Backend verwenden denselben Modusvertrag", () => {
  const { LolData } = makeLolData();
  const cases = JSON.parse(readFileSync(join(__dirname, "../../src-tauri/src/fixtures/mode-context.json"), "utf8"));
  for (const { input, expected } of cases) {
    const context = LolData.normalizeContext(input);
    for (const [key, value] of Object.entries(expected)) assert.equal(context[key], value, `${JSON.stringify(input)} ${key}`);
  }
  assert.equal(LolData.augmentMode("ARAM"), null);
  assert.equal(LolData.augmentMode("KIWI"), "mayhem");
});

test("mapLocale deckt alle regulären UI-Sprachen ab", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.mapLocale("de_DE"), "de_DE");
  assert.equal(LolData.mapLocale("es_MX"), "es_ES");
  assert.equal(LolData.mapLocale("ko_KR"), "ko_KR");
  assert.equal(LolData.mapLocale("en_GB"), "en_US");
});

test("ownedCounts zählt physische Duplikate", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.ownedCounts([1, 1, 2]), { 1: 2, 2: 1 });
  deepEqualStruct(LolData.ownedCounts([]), {});
});

test("creditTree schreibt den Rezeptbaum gut, nicht das Item selbst", () => {
  const { LolData } = makeLolData();
  const counts = {};
  LolData.creditTree(10, counts); // ItemC from [1,2]
  assert.equal(counts[1], 1);
  assert.equal(counts[2], 1);
  assert.equal(counts[10], undefined); // The finished item itself is NOT credited.
});

test("componentDiscount rabattiert besessene Komponenten", () => {
  const { LolData } = makeLolData();
  // ItemC (from [1,2]): only CompA owned, so 300 discount
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([1])), 300);
  // Both components owned, so 700 discount
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([1, 2])), 700);
  // Nothing owned, so 0
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([])), 0);
});

test("componentDiscount verbraucht jede Komponente höchstens einmal", () => {
  const { LolData } = makeLolData();
  // Two CompA in the inventory, but ItemC needs only one, so 300 (not 600)
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([1, 1])), 300);
});

test("netCost zieht nur physisch besessene Komponenten ab", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.netCost(10, []), 900); // Nothing owned
  assert.equal(LolData.netCost(10, [1]), 600); // CompA owned
  assert.equal(LolData.netCost(10, [1, 2]), 200); // Both owned
});

test("netCost eines unbekannten Items ist 0 (kein Crash)", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.netCost(999, [1]), 0);
});

// C3 and wave 2: physical versus progress. Core case: component CompA(1) is built
// into ItemC(10). The target is ItemD(11), which also needs CompA. Physically
// CompA is gone and must be bought again in the shop. As progress, the CompA
// step still counts as done.

test("C3: netCost gibt KEINEN Rabatt für eine in anderem Item verbaute Komponente", () => {
  const { LolData } = makeLolData();
  // ItemC is owned (it contains CompA and CompB). netCost(ItemD) must not subtract CompA.
  assert.equal(LolData.netCost(11, [10]), 1000);
});

test("C3: ownedCounts (Häkchen-Basis) enthält verbaute Komponenten NICHT", () => {
  const { LolData } = makeLolData();
  const physical = LolData.ownedCounts([10]); // Only ItemC in the inventory
  assert.equal(physical[1], undefined); // CompA is not physically available, so no false check mark
  // For contrast, creditTree WOULD credit CompA. This is the overlay bug that
  // wave 2 fixed. Check marks must not use creditTree.
  const progress = LolData.ownedCounts([10]);
  LolData.creditTree(10, progress);
  assert.equal(progress[1], 1);
});

test("nextTargets liefert nächsten Schritt UND nächstes ganzes Item", () => {
  const { LolData } = makeLolData();
  // Build: first CompA (a component), then ItemC (a finished item). Nothing owned.
  const t = LolData.nextTargets([1, 10], []);
  assert.equal(t.step, 1); // Next open step (a component)
  assert.equal(t.final, 10); // Next finished item
});

test("nextTargets überspringt via creditTree bereits erledigte Schritte", () => {
  const { LolData } = makeLolData();
  // Build [ItemC, ItemD] with ItemC owned. The ItemC step is done, so the next is ItemD.
  const t = LolData.nextTargets([10, 11], [10]);
  assert.equal(t.step, 11);
  assert.equal(t.final, 11);
});

test("nextTargets: kompletter Build → keine offenen Schritte", () => {
  const { LolData } = makeLolData();
  const t = LolData.nextTargets([10], [10]);
  assert.equal(t.step, null);
  assert.equal(t.final, null);
});

test("effectiveBuild entfernt pro Skip genau ein Vorkommen", () => {
  const store = { skips_v1: JSON.stringify([1]) };
  const { LolData } = makeLolData(store);
  // Build [CompA, CompA, ItemC] with one skip on CompA removes one CompA
  deepEqualStruct(LolData.effectiveBuild([1, 1, 10]), [1, 10]);
});

test("resolveTarget (build-Modus) folgt der Build-Reihenfolge", () => {
  const { LolData } = makeLolData(); // Default targetMode = "build"
  // final ?? step: the next finished item is preferred
  assert.equal(LolData.resolveTarget([1, 10], []), 10);
});

test("resolveTarget (manual-Modus) liefert das noch unbesessene Wunsch-Item", () => {
  const store = { targetMode_v1: "manual", flexTarget_v1: JSON.stringify(10) };
  const { LolData } = makeLolData(store);
  assert.equal(LolData.resolveTarget([11], []), 10);
});

test("resolveTarget (manual-Modus) fällt auf Build zurück, wenn Ziel erledigt ist", () => {
  // Manual target CompA(1) with ItemC owned. creditTree marks CompA done, so the
  // build order takes over again. The next open item is ItemD.
  const store = { targetMode_v1: "manual", flexTarget_v1: JSON.stringify(1) };
  const { LolData } = makeLolData(store);
  assert.equal(LolData.resolveTarget([11], [10]), 11);
});

test("remainingBuildTargets entfernt erledigte Rezeptschritte und Duplikate", () => {
  const { LolData } = makeLolData();
  // ItemC is physically owned and credits CompA and CompB. Only D remains.
  deepEqualStruct(LolData.remainingBuildTargets([1, 2, 10, 11, 11], [10]), [11]);
});

test("cycleBuildTarget wechselt vorwärts, rückwärts und mit Wrap-around", () => {
  const { LolData } = makeLolData();
  const build = [1, 10, 11];
  assert.equal(LolData.cycleBuildTarget(build, [], 10, 1), 11);
  assert.equal(LolData.cycleBuildTarget(build, [], 11, 1), 1);
  assert.equal(LolData.cycleBuildTarget(build, [], 1, -1), 11);
  assert.equal(LolData.cycleBuildTarget(build, [], null, -1), 11);
});

test("cycleBuildTarget liefert ohne offenes Build-Ziel null", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.cycleBuildTarget([1, 2, 10], [10], null, 1), null);
});

test("Build-Hotkeys sind standardmäßig unbelegt und Richtungen eindeutig", () => {
  const { LolData, store } = makeLolData();
  deepEqualStruct(LolData.getBuildHotkeys(), { previous: "", next: "" });
  LolData.setBuildHotkeys({ previous: "F7", next: "F8" });
  assert.equal(store.buildHotkeys_v1, JSON.stringify({ previous: "F7", next: "F8" }));
  LolData.setBuildHotkeys({ previous: "X", next: "X" });
  deepEqualStruct(LolData.getBuildHotkeys(), { previous: "X", next: "" });
});

test("readJSON gibt bei korruptem Wert den Fallback und räumt den Key auf", () => {
  const store = { bad: "{nicht json" };
  const { LolData } = makeLolData(store);
  assert.deepEqual(LolData.readJSON("bad", []), []);
  assert.equal(store.bad, undefined); // The corrupt key was removed.
  assert.deepEqual(LolData.readJSON("fehlt", { x: 1 }), { x: 1 });
});

test("clampPanelPos lässt eine Position im Viewport unverändert", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.clampPanelPos(100, 50, 200, 60, 1920, 1080), { x: 100, y: 50 });
});

test("clampPanelPos klemmt über den rechten/unteren Rand hinaus", () => {
  const { LolData } = makeLolData();
  // Panel 200×60 at 1900/1060. Max x=1720, max y=1020.
  deepEqualStruct(LolData.clampPanelPos(1900, 1060, 200, 60, 1920, 1080), { x: 1720, y: 1020 });
});

test("clampPanelPos klemmt negative Koordinaten auf 0", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.clampPanelPos(-30, -5, 200, 60, 1920, 1080), { x: 0, y: 0 });
});

test("clampPanelPos: Panel größer als Viewport → 0 (max wird nicht negativ)", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.clampPanelPos(50, 50, 300, 200, 200, 100), { x: 0, y: 0 });
});

test("holdConfigFor: fehlender Eintrag → Default Tab-gated", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.holdConfigFor({}, "panel"), { mode: "hold", key: "Tab" });
  deepEqualStruct(LolData.holdConfigFor(null, "panel"), { mode: "hold", key: "Tab" });
});

test("holdConfigFor liest gespeicherten Modus + Taste", () => {
  const { LolData } = makeLolData();
  const all = { panel: { mode: "always", key: "Shift" }, timers: { mode: "hold", key: "X" } };
  deepEqualStruct(LolData.holdConfigFor(all, "panel"), { mode: "always", key: "Shift" });
  deepEqualStruct(LolData.holdConfigFor(all, "timers"), { mode: "hold", key: "X" });
});

test("holdConfigFor: kaputter Eintrag fällt auf Defaults zurück", () => {
  const { LolData } = makeLolData();
  // Invalid mode gives hold. Missing key gives Tab.
  deepEqualStruct(LolData.holdConfigFor({ panel: { mode: "weird" } }, "panel"), { mode: "hold", key: "Tab" });
});

test("panelHoldVisible: always ist immer sichtbar", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.panelHoldVisible({ mode: "always", key: "Tab" }, new Set()), true);
});

test("panelHoldVisible: hold nur wenn die Taste gedrückt ist", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.panelHoldVisible({ mode: "hold", key: "Tab" }, new Set()), false);
  assert.equal(LolData.panelHoldVisible({ mode: "hold", key: "Tab" }, new Set(["Tab"])), true);
  assert.equal(LolData.panelHoldVisible({ mode: "hold", key: "Tab" }, new Set(["Shift"])), false);
});

test("jungleRoute_v1: Default aus, nur exakt \"1\" ist an, eigener Key statt jungleTracker_v1", () => {
  const { LolData, store } = makeLolData();
  assert.equal(LolData.getJungleRouteEnabled(), false);
  for (const broken of ["", "true", "on", "0", "2", " 1", "1 ", "yes"]) {
    store.jungleRoute_v1 = broken;
    assert.equal(LolData.getJungleRouteEnabled(), false, JSON.stringify(broken));
  }
  delete store.jungleRoute_v1;
  store.jungleTracker_v1 = JSON.stringify({ enabled: true });
  assert.equal(LolData.getJungleRouteEnabled(), false, "Gegnertracker-Opt-in schaltet die Route nicht ein");
  LolData.setJungleRouteEnabled(true);
  assert.equal(store.jungleRoute_v1, "1");
  assert.equal(LolData.getJungleRouteEnabled(), true);
  LolData.setJungleRouteEnabled(false);
  assert.equal(store.jungleRoute_v1, "0");
  assert.equal(LolData.getJungleRouteEnabled(), false);
  assert.equal(store.jungleTracker_v1, JSON.stringify({ enabled: true }), "Trackerpräferenz unverändert");
});

test("OVERLAY_PANELS: genau ein jungle-route-Eintrag nach den W2-Panels, Hold-Default Tab", () => {
  const { LolData } = makeLolData();
  const ids = LolData.OVERLAY_PANELS.map((p) => p.id);
  deepEqualStruct(ids, ["panel", "skills", "itemdiff", "wards", "timers", "inhibitors", "jungler", "jungle-route"]);
  deepEqualStruct({ ...LolData.OVERLAY_PANELS.at(-1) }, { id: "jungle-route", nameKey: "jungleRoute.title" });
  deepEqualStruct(LolData.holdConfigFor({}, "jungle-route"), { mode: "hold", key: "Tab" });
  deepEqualStruct(LolData.holdConfigFor({ "jungle-route": { mode: "always", key: "X" } }, "jungle-route"), { mode: "always", key: "X" });
  deepEqualStruct(LolData.distinctHoldKeys({ "jungle-route": { mode: "hold", key: "F9" } }, ids), ["Tab", "F9"]);
  // The inhibitor is a hold-only entry, not a movable DOM panel.
  deepEqualStruct({ ...LolData.OVERLAY_PANELS.find((p) => p.id === "inhibitors") }, { id: "inhibitors", nameKey: "overlay.panel.inhibitors", movable: false });
  deepEqualStruct(LolData.OVERLAY_PANELS.filter((p) => p.movable === false).map((p) => p.id), ["inhibitors"]);
  deepEqualStruct(LolData.holdConfigFor({}, "inhibitors"), { mode: "hold", key: "Tab" });
  deepEqualStruct(LolData.holdConfigFor({ inhibitors: { mode: "always", key: "X" } }, "inhibitors"), { mode: "always", key: "X" });
});

test("distinctHoldKeys sammelt nur Hold-Panel-Tasten, dedupliziert", () => {
  const { LolData } = makeLolData();
  const all = {
    panel: { mode: "hold", key: "Tab" },
    skills: { mode: "hold", key: "Tab" }, // Duplicate
    itemdiff: { mode: "always", key: "Shift" }, // "always" does not count
    timers: { mode: "hold", key: "X" },
  };
  const keys = LolData.distinctHoldKeys(all, ["panel", "skills", "itemdiff", "timers"]);
  deepEqualStruct([...keys].sort(), ["Tab", "X"]);
});

test("distinctHoldKeys: leere Konfig → Default-Tab je Panel (alle Tab)", () => {
  const { LolData } = makeLolData();
  const keys = LolData.distinctHoldKeys({}, ["panel", "timers"]);
  deepEqualStruct(keys, ["Tab"]);
});

test("distinctMonitoredKeys vereinigt Hold- und Build-Hotkeys ohne Duplikate", () => {
  const { LolData } = makeLolData();
  const keys = LolData.distinctMonitoredKeys(
    { panel: { mode: "hold", key: "Tab" }, timers: { mode: "hold", key: "F8" } },
    ["panel", "timers"],
    { previous: "F7", next: "F8" }
  );
  deepEqualStruct(keys, ["Tab", "F8", "F7"]);
});

test("scopeMatchups filtert Hardest Matchups strikt auf die aktive Rolle", () => {
  const { LolData } = makeLolData();
  const scoped = LolData.scopeMatchups({
    position: "TOP",
    counters: [
      { championId: 1, position: "TOP" },
      { championId: 2, position: "JUNGLE" },
      { championId: 3, position: "top" },
    ],
    synergies: [],
  }, "TOP");

  deepEqualStruct(scoped.counters.map((entry) => entry.championId), [1, 3]);
});

test("scopeMatchups zeigt für ADC nur SUPPORT- und UTILITY-Synergien", () => {
  const { LolData } = makeLolData();
  const scoped = LolData.scopeMatchups({
    position: "BOTTOM",
    counters: [{ championId: 9, position: "BOT" }],
    synergies: [
      { championId: 1, position: "SUPPORT" },
      { championId: 2, position: "UTILITY" },
      { championId: 3, position: "MID" },
      { championId: 4 },
    ],
  }, "ADC");

  assert.equal(scoped.role, "ADC");
  deepEqualStruct(scoped.synergies.map((entry) => entry.championId), [1, 2]);
  deepEqualStruct(scoped.counters.map((entry) => entry.championId), [9]);
});

test("scopeMatchups ignoriert Rollen in ARAM und Arena", () => {
  const { LolData } = makeLolData();
  const counters = [
    { championId: 1, position: "TOP" },
    { championId: 2, position: "MID" },
  ];

  deepEqualStruct(LolData.scopeMatchups({ counters }, "ARAM").counters, counters);
  deepEqualStruct(LolData.scopeMatchups({ counters }, "ARENA").counters, counters);
});

test("matchupWinRates bevorzugt die volle Lane-Liste und fällt auf favored/counters zurück", () => {
  const { LolData } = makeLolData();
  const wr = LolData.matchupWinRates({
    position: "MID",
    // Yasuo (157) appears ONLY in the full list. He is the typical lane opponent.
    matchups: [
      { championId: 157, position: "MID", winRate: 0.482, games: 1204 },
      { championId: 1, position: "MID", winRate: 0.61, games: 300 },
      { championId: 7, position: "TOP", winRate: 0.9, games: 10 }, // Wrong lane, so it is dropped
    ],
    favored: [{ championId: 1, position: "MID", winRate: 0.6, games: 300 }],
    counters: [{ championId: 55, position: "MID", winRate: 0.44, games: 800 }],
  }, "MID");
  deepEqualStruct(wr[157], { winRate: 0.482, games: 1204 });
  // The first match wins: matchups (0.61) before favored (0.6).
  assert.equal(wr[1].winRate, 0.61);
  // Fallback: Katarina appears only in counters.
  assert.equal(wr[55].winRate, 0.44);
  assert.equal(wr[7], undefined);
  // No answer (empty cache or provider down) gives an empty object, not a crash.
  deepEqualStruct(LolData.matchupWinRates(null, "MID"), {});
});

test("matchupWinRates: alte Cache-Antwort ohne matchups nutzt nur favored/counters", () => {
  const { LolData } = makeLolData();
  const wr = LolData.matchupWinRates({
    position: "TOP",
    favored: [{ championId: 86, position: "TOP", winRate: 0.552, games: 8420 }],
    counters: [{ championId: 122, position: "TOP", winRate: 0.47, games: 5000 }],
  }, "TOP");
  assert.equal(wr[86].winRate, 0.552);
  assert.equal(wr[122].games, 5000);
});

test("laneOpponents: Solo-Lane liefert den Gegner derselben Lane", () => {
  const { LolData } = makeLolData();
  const positions = [
    { championId: 157, name: "Yasuo", position: "middle" },
    { championId: 51, name: "Caitlyn", position: "bottom" },
  ];
  deepEqualStruct(LolData.laneOpponents("MID", positions), [{ championId: 157, name: "Yasuo", role: "MID" }]);
  // LCU spellings (middle, MIDDLE) and canonical roles are equivalent.
  assert.equal(LolData.laneOpponents("MIDDLE", positions)[0].championId, 157);
  deepEqualStruct(LolData.laneOpponents("TOP", positions), []);
});

test("laneOpponents: ADC und Support bekommen das gegnerische Bot-Duo, Carry zuerst", () => {
  const { LolData } = makeLolData();
  const positions = [
    { championId: 117, name: "Lulu", position: "utility" },
    { championId: 51, name: "Caitlyn", position: "bottom" },
    { championId: 157, name: "Yasuo", position: "middle" },
  ];
  const duo = LolData.laneOpponents("ADC", positions).map((p) => p.championId);
  deepEqualStruct(duo, [51, 117]);
  deepEqualStruct(LolData.laneOpponents("SUPPORT", positions).map((p) => p.championId), [51, 117]);
  // Only one bot opponent is known, so only that one is returned. No placeholders.
  deepEqualStruct(LolData.laneOpponents("ADC", positions.slice(0, 1)).map((p) => p.championId), [117]);
});

test("laneOpponents: ohne Lane-Semantik (ARAM/Arena/AUTO) leer", () => {
  const { LolData } = makeLolData();
  const positions = [{ championId: 157, name: "Yasuo", position: "" }];
  deepEqualStruct(LolData.laneOpponents("ARAM", positions), []);
  deepEqualStruct(LolData.laneOpponents("", positions), []);
  deepEqualStruct(LolData.laneOpponents("MID", null), []);
  deepEqualStruct(LolData.laneOpponents("MID", [{ championId: 0, position: "middle" }]), []);
});

test("draftTraitCompare liefert je Trait beide Zähler und das Vorzeichen des Vorsprungs", () => {
  const { LolData } = makeLolData();
  const rows = LolData.draftTraitCompare(
    { engage: 2, frontline: 1, peel: 0, scaling: 1, burst: 3 },
    { engage: 1, frontline: 1, peel: 2, scaling: 1, burst: 0 }
  );
  deepEqualStruct(rows.map((r) => [r.key, r.ally, r.enemy, r.edge]), [
    ["engage", 2, 1, 1],
    ["frontline", 1, 1, 0],
    ["peel", 0, 2, -1],
    ["scaling", 1, 1, 0],
    ["burst", 3, 0, 1],
  ]);
  // If a whole team is missing, return null. The block stays hidden and nothing is invented.
  assert.equal(LolData.draftTraitCompare(null, { engage: 1 }), null);
  assert.equal(LolData.draftTraitCompare({ engage: 1 }, undefined), null);
});

test("deriveBotDuo findet das gegnerische Bot-Duo vor Spielstart (R1)", () => {
  const { LolData } = makeLolData();
  const positions = [
    { championId: 63, name: "Brand", position: "UTILITY" },
    { championId: 222, name: "Jinx", position: "BOTTOM" },
    { championId: 42, name: "Corki", position: "MIDDLE" },
  ];
  const duo = LolData.deriveBotDuo(positions);
  assert.ok(duo, "Duo erwartet");
  assert.equal(duo.carry.name, "Jinx");
  assert.equal(duo.support.name, "Brand");
  deepEqualStruct(duo.pair.map((p) => p.championId), [222, 63]);
});

test("deriveBotDuo toleriert BOT/UTILITY ohne _TOM und fehlende Rolle", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.deriveBotDuo([
    { championId: 1, position: "BOT" },
    { championId: 2, position: "UTILITY" },
  ]).pair.map((p) => p.championId), [1, 2]);
  assert.equal(LolData.deriveBotDuo([{ championId: 1, position: "TOP" }]), null);
  assert.equal(LolData.deriveBotDuo([]), null);
  assert.equal(LolData.deriveBotDuo(null), null);
});

// champById: special-mode offset (JADE, queue 4310). Matches from JADE mode carry
// championIds with a +60000 offset (seen in the user DB: 60015 is Sivir, 60081 is
// Ezreal). champById normalizes this, and champIconUrl builds on it, so icons
// show up there too.

function withChamps(LolData) {
  LolData.champs = {
    15: { slug: "Sivir", name: "Sivir" },
    81: { slug: "Ezreal", name: "Ezreal" },
  };
  LolData.version = "16.16.1";
  return LolData;
}

test("champById löst direkte IDs auf", () => {
  const { LolData } = makeLolData();
  withChamps(LolData);
  assert.equal(LolData.champById(15).name, "Sivir");
  assert.equal(LolData.champById("81").name, "Ezreal");
});

test("champById normalisiert 60xxx-Sondermodus-IDs auf die Basis-ID", () => {
  const { LolData } = makeLolData();
  withChamps(LolData);
  assert.equal(LolData.champById(60015).name, "Sivir");
  assert.equal(LolData.champById(60081).name, "Ezreal");
});

test("champById liefert null für unbekannte IDs (kein Platzhalter)", () => {
  const { LolData } = makeLolData();
  withChamps(LolData);
  assert.equal(LolData.champById(999), null);
  assert.equal(LolData.champById(60999), null); // Offset-Bereich, Basis unbekannt
  assert.equal(LolData.champById(null), null);
  assert.equal(LolData.champById(undefined), null);
  assert.equal(LolData.champById(1.5), null);
});

test("champIconUrl nutzt die normalisierte ID (60015 → Sivir-Icon)", () => {
  const { LolData } = makeLolData();
  withChamps(LolData);
  assert.equal(
    LolData.champIconUrl(60015),
    "https://ddragon.leagueoflegends.com/cdn/16.16.1/img/champion/Sivir.png"
  );
  assert.equal(LolData.champIconUrl(424242), null);
});

// Ability file names are NOT a `{Champion}{Key}` contract. Nautilus is the real
// counterexample: his Q is NautilusAnchorDrag.png in the Data Dragon manifest.
// The URL builder must therefore use the championFull metadata.
test("abilityIconUrl verwendet den manifestierten Data-Dragon-Dateinamen", () => {
  const { LolData } = makeLolData();
  LolData.version = "16.17.1";
  const nautilus = {
    slug: "Nautilus",
    name: "Nautilus",
    abilities: { Q: "NautilusAnchorDrag.png" },
  };
  assert.equal(
    LolData.abilityIconUrl(nautilus, "Q"),
    "https://ddragon.leagueoflegends.com/cdn/16.17.1/img/spell/NautilusAnchorDrag.png"
  );
  assert.equal(LolData.abilityIconUrl(nautilus, "W"), null);
});

// Since patch 14.2 the client shows three stat shard rows with three options each.
// Duplicate IDs are correct: adaptive force and HP scaling can be picked in more
// than one row. All images are served by Data Dragon itself.
test("augmentMode trennt die aufgezeichneten Live-Modi und ihre Pools", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.augmentMode("KIWI"), "mayhem");
  assert.equal(LolData.augmentMode("CHERRY"), "arena");
  assert.equal(LolData.augmentMode("ARAM"), null);
  assert.equal(LolData.augmentMode("CLASSIC"), null);
  // The old manual list and dismiss logic no longer exists.
});

test("Stat-Shard-Katalog bildet drei Reihen à drei Optionen ab", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.SHARD_ROWS, [
    [5008, 5005, 5007],
    [5008, 5010, 5001],
    [5011, 5013, 5001],
  ]);
  assert.equal(
    LolData.runeShardIconUrl(5013),
    "https://ddragon.leagueoflegends.com/cdn/img/perk-images/StatMods/StatModsTenacityIcon.png"
  );
});


// Real patch-bound DD and CDragon fields. The changes below simulate drift.
const ITEM_METADATA = JSON.parse(readFileSync(join(__dirname, "fixtures/items-16.18.1.json"), "utf8"));
function withItemMetadata(store = {}) {
  const env = makeLolData(store);
  Object.assign(env.LolData, env.LolData.normalizeItemData(ITEM_METADATA.dataDragon, ITEM_METADATA.evidence, "16.18.1", "en_US"));
  env.LolData.version = env.LolData.itemVersion = "16.18.1";
  return env;
}
const itemContext = mode => ({ mode, championId: 131, assetVersion: "16.18.1", sourcePatch: "16.19" });

test("Item-Legalität verlangt bekannte Modi und ausdrücklich wahre Kartenflags", () => {
  const { LolData } = withItemMetadata();
  assert.equal(LolData.itemAllowed(3074, itemContext("RIFT"), "shop"), true);
  assert.equal(LolData.itemAllowed(3074, itemContext("ARAM"), "shop"), true);
  assert.equal(LolData.itemAllowed(3074, itemContext("MAYHEM"), "shop"), true);
  assert.equal(LolData.itemAllowed(3074, itemContext("ARENA")), false);
  assert.equal(LolData.itemAllowed(223074, itemContext("ARENA"), "target"), true);
  for (const context of [undefined, {}, { mode: "UNKNOWN" }, { gameMode: "CLASSIC" }, { queueId: 99999, gameMode: "ARAM" }]) {
    assert.equal(LolData.itemAllowed(3074, context), false);
    deepEqualStruct(LolData.searchItems("Hydra", 10, context), []);
  }
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("ARAM"), mapId: 30 }), false);
  LolData.items[3074].maps = { 12: true };
  assert.equal(LolData.itemAllowed(3074, itemContext("RIFT")), false);
  LolData.items[3074].maps = { 11: "true", 12: false };
  assert.equal(LolData.itemAllowed(3074, itemContext("RIFT")), false);
  assert.equal(LolData.itemAllowed(3074, itemContext("ARAM")), false);
});

test("Classic-Metadaten statt Namens- oder CLASSIC-Blacklist trennen JADE von Mayhem", () => {
  const { LolData } = withItemMetadata();
  const rift = { queueId: 420, gameMode: "CLASSIC", mapId: 11, assetVersion: "16.18.1" };
  assert.equal(LolData.itemAllowed(3074, rift), true);
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("MAYHEM"), modeVariant: "aram_mayhem_classic" }), true);
  for (const mode of ["RIFT", "ARAM", "MAYHEM", "ARENA"]) assert.equal(LolData.itemAllowed(773074, itemContext(mode)), false);
  // Even without the DD jadeUnique markup, the real project_jade icon proves the exclusion.
  const data = structuredClone(ITEM_METADATA.dataDragon);
  data.data[773074].description = "";
  Object.assign(LolData, LolData.normalizeItemData(data, ITEM_METADATA.evidence, "16.18.1", "en_US"));
  assert.equal(LolData.itemAllowed(773074, itemContext("MAYHEM")), false);
  assert.equal(LolData.items[773074].name, LolData.items[3074].name);
});

test("Gleichnamige Modus-IDs werden in Suche, Text und JSON nie umgebogen", () => {
  const { LolData } = withItemMetadata();
  for (const [mode, expected] of [["RIFT", 3074], ["ARAM", 3074], ["MAYHEM", 3074], ["ARENA", 223074]]) {
    const context = itemContext(mode);
    deepEqualStruct(LolData.searchItems("Ravenous Hydra", 20, context).map(x => x.id), [expected]);
    assert.equal(LolData.matchItem("Ravenous Hydra", context), expected);
    assert.equal(LolData.matchItem("773074", context), null);
    const parsed = LolData.parseItemSet(JSON.stringify({ blocks: [{ items: [3074, 773074, 223074].map(id => ({ id })) }] }), context);
    deepEqualStruct(parsed.ids, [expected]);
  }
  assert.equal(LolData.parseItemSet(JSON.stringify({ blocks: [{ items: [{ id: 773074 }] }] }), itemContext("MAYHEM")), null);
  LolData.items[999] = { ...LolData.items[3074] };
  assert.equal(LolData.matchItem("Ravenous Hydra", itemContext("RIFT")), null, "mehrdeutige Namen bleiben unbekannt");
});

test("Transformationen bleiben Empfehlungen, niemals Rezepte oder direkte Kaufziele", () => {
  const { LolData } = withItemMetadata();
  const ctx = itemContext("RIFT");
  deepEqualStruct(LolData.itemAvailability(3040, ctx), { legal: true, acquisition: "transformation", reason: "transformation" });
  deepEqualStruct(LolData.items[3040].from, []);
  assert.equal(LolData.items[3040].specialRecipe, 3003);
  assert.equal(LolData.itemAllowed(3040, ctx, "shop"), false);
  assert.equal(LolData.itemAllowed(3040, ctx, "target"), false);
  assert.equal(LolData.netCost(3040, []), null);
  deepEqualStruct(LolData.componentGoldRows(3040, [], 10000, ctx), []);
  assert.equal(LolData.resolveTarget([3040, 3074], [], ctx), 3074);
  LolData.items[3003].maps = {};
  assert.equal(LolData.itemAllowed(3040, ctx), false, "ohne legalen Ursprung keine bewiesene Transformation");
});

test("Arena-Prismen werden durch echte Katalogflags als Angebot und nicht Kaufpreis zugelassen", () => {
  const { LolData, store } = withItemMetadata({ targetMode_v1: "manual", flexTarget_v1: "447100" });
  const ctx = itemContext("ARENA");
  for (const id of [447100, 447102, 444636]) {
    assert.equal(LolData.itemAvailability(id, ctx).acquisition, "arena-offer");
    assert.equal(LolData.itemAllowed(id, ctx), true);
    assert.equal(LolData.itemAllowed(id, ctx, "shop"), false);
    assert.equal(LolData.itemAllowed(id, ctx, "target"), false);
    assert.equal(LolData.netCost(id, []), null);
    assert.equal(LolData.netCost(id, [], ctx), null);
    deepEqualStruct(LolData.componentGoldRows(id, [], 5000, ctx), []);
  }
  assert.equal(LolData.resolveTarget([447100, 223074], [], ctx), 223074);
  assert.equal(store.flexTarget_v1, "447100", "kein historisches Ziel löschen");
  assert.equal(LolData.itemAllowed(220007, ctx, "target"), false, "Anvil ist kein Ausrüstungsziel");
  assert.equal(LolData.itemAllowed(1221, itemContext("RIFT")), false);
  const evidence = structuredClone(ITEM_METADATA.evidence);
  delete evidence.catalog["Items/447100"];
  Object.assign(LolData, LolData.normalizeItemData(ITEM_METADATA.dataDragon, evidence, "16.18.1", "en_US"));
  assert.equal(LolData.itemAllowed(447100, ctx), false, "DD purchasable alleine belegt keinen Arena-Erwerb");
});

for (const failure of ["not-in-store", "level-99"]) {
  test("Widersprechende ItemData-Verfügbarkeit sperrt Käufe: " + failure, () => {
    const { LolData } = withItemMetadata();
    const evidence = structuredClone(ITEM_METADATA.evidence);
    if (failure === "not-in-store") evidence.catalog["Items/3074"].mItemDataAvailability.mInStore = false;
    else evidence.catalog["Items/3074"].mRequiredLevel = 99;
    Object.assign(LolData, LolData.normalizeItemData(ITEM_METADATA.dataDragon, evidence, "16.18.1", "en_US"));
    for (const mode of ["RIFT", "ARAM", "MAYHEM"]) {
      const ctx = itemContext(mode);
      assert.equal(LolData.itemAllowed(3074, ctx, "shop"), false, mode + " darf DD/plugin nicht gegen den Binärbeleg bevorzugen");
      assert.equal(LolData.itemAllowed(3074, ctx, "target"), false);
      assert.equal(LolData.itemAllowed(3074, ctx, "recommendation"), false);
      assert.equal(LolData.itemAllowed(3003, ctx, "shop"), true, "belegter Nachbar bleibt kaufbar");
      assert.equal(LolData.itemAvailability(3040, ctx).acquisition, "transformation");
      assert.equal(LolData.itemAllowed(3040, ctx), true, "Seraph-Transformation bleibt mit legalem Ursprung erhalten");
    }
    assert.equal(LolData.itemAllowed(223074, itemContext("ARENA"), "shop"), true);
    assert.equal(LolData.itemAvailability(447100, itemContext("ARENA")).acquisition, "arena-offer");
    assert.equal(LolData.itemAllowed(447100, itemContext("ARENA")), true);
    assert.equal(LolData.items[3074].name, "Ravenous Hydra");
    assert.equal(LolData.iconUrl(3074), "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3074.png");
  });
}

test("Fehlende oder falsche CDragon-Version öffnet keine Varianten; Statistikpatch bleibt unabhängig", () => {
  const { LolData } = withItemMetadata();
  assert.equal(LolData.itemAllowed(3074, itemContext("RIFT")), true, "Statistik16.19 und Assets16.18 dürfen getrennt sein");
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("RIFT"), assetVersion: "16.19.1" }), false);
  const wrong = { ...ITEM_METADATA.evidence, patch: "16.17" };
  Object.assign(LolData, LolData.normalizeItemData(ITEM_METADATA.dataDragon, wrong, "16.18.1", "en_US"));
  assert.equal(LolData.itemAllowed(3074, itemContext("RIFT")), true, "DD belegt normale Rift-Käufe unabhängig vom optionalen Katalog");
  assert.equal(LolData.itemAllowed(3074, itemContext("MAYHEM")), false);
  assert.equal(LolData.itemAllowed(773074, itemContext("MAYHEM")), false);
  assert.equal(LolData.itemAllowed(447100, itemContext("ARENA")), false);
  assert.equal(LolData.iconUrl(773074).includes("16.18.1"), true, "historische Anzeige bleibt möglich");
});

test("Championgebundene Items brauchen einen bewiesenen passenden Champion", () => {
  const { LolData } = withItemMetadata();
  LolData.items[3074].requiredChampion = "Kalista";
  LolData.champs = { 429: { slug: "Kalista", name: "Kalista" }, 131: { slug: "Diana", name: "Diana" } };
  assert.equal(LolData.itemAllowed(3074, itemContext("RIFT")), false);
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("RIFT"), championId: 429 }), true);
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("RIFT"), championId: null }), false);
});

test("Gespeicherte historische Builds bleiben unverändert, nutzbarer Build ist kontextgefiltert", () => {
  const saved = JSON.stringify({ default: { builds: [{ name: "Historical", items: [773074, 3074, 3040, 447100, 223074, 1221], off: [] }], active: 0 }, perChamp: {} });
  const { LolData, store } = withItemMetadata({ builds_v2: saved });
  deepEqualStruct(LolData.getBuild(null, itemContext("MAYHEM")), [3074]);
  deepEqualStruct(LolData.getBuild(null, itemContext("ARENA")), [223074]);
  deepEqualStruct(LolData.getBuild(null, { mode: "UNKNOWN" }), []);
  assert.equal(store.builds_v2, saved);
});

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
function jsonResponse(data, status = 200, retryAfter = null) {
  return { ok: status >= 200 && status < 300, status, headers: { get: key => key === "Retry-After" ? retryAfter : null }, json: async () => data };
}
function loaderEnv(fetcher) {
  const clock = { now: 1000000, delays: [] };
  class ClockDate extends Date { static now() { return clock.now; } }
  const env = makeLolData({}, { Date: ClockDate, fetch: fetcher,
    setTimeout: (fn, delay) => { clock.delays.push(delay); clock.now += delay; Promise.resolve().then(fn); return 0; } });
  env.LolData.items = null;
  return { ...env, clock };
}
const drainPromises = async () => { for (let i = 0; i < 12; i++) await Promise.resolve(); };

test("Versionmanifest wird TTL-gebunden revalidiert und zusammengelegt, Assets bleiben immutable", async () => {
  const calls = [];
  const pending = deferred();
  let manifest = pending.promise;
  const { LolData, clock } = loaderEnv((url, options) => { calls.push({ url, options }); return url.endsWith("versions.json") ? manifest : Promise.resolve(jsonResponse({ data: {} })); });
  const a = LolData.loadVersion();
  const b = LolData.loadVersion();
  pending.resolve(jsonResponse(["16.18.1"]));
  deepEqualStruct(await Promise.all([a, b]), ["16.18.1", "16.18.1"]);
  await LolData.loadVersion();
  assert.equal(calls.length, 1);
  assert.equal(calls[0].options.cache, "no-cache");
  clock.now += LolData.VERSION_TTL_MS + 1;
  manifest = Promise.resolve(jsonResponse(["16.19.1"]));
  assert.equal(await LolData.loadVersion(), "16.19.1");
  await LolData.fetchJson("https://ddragon.leagueoflegends.com/cdn/16.19.1/data/en_US/item.json");
  assert.equal(calls[1].options.cache, "no-cache");
  assert.equal(calls[2].options.cache, "force-cache");
});

test("Offline-Revalidierung erhält explizit stale Assets und begrenzt neue Versuche", async () => {
  let count = 0;
  let offline = false;
  const { LolData, clock } = loaderEnv(async () => { count++; return jsonResponse(offline ? {} : ["16.18.1"], offline ? 503 : 200); });
  await LolData.loadVersion();
  Object.assign(LolData, LolData.normalizeItemData(ITEM_METADATA.dataDragon, ITEM_METADATA.evidence, "16.18.1", "en_US"));
  LolData.itemVersion = "16.18.1";
  offline = true;
  clock.now += LolData.VERSION_TTL_MS + 1;
  assert.equal(await LolData.loadVersion(), "16.18.1");
  assert.equal(LolData.versionStatus.state, "stale");
  assert.equal(LolData.itemStatus.state, "stale");
  assert.equal(LolData.items[3074].name, "Ravenous Hydra");
  const exhausted = count;
  for (let i = 0; i < 5; i++) await LolData.loadVersion();
  assert.equal(count, exhausted);
  assert.equal(count, 4, "ein initialer Request + höchstens drei Versuche");
});

test("429 Retry-After in Sekunden und HTTP-Datum wird nicht durch neue Aufrufe umgangen", async () => {
  for (const dateHeader of [false, true]) {
    let count = 0;
    const { LolData, clock } = loaderEnv(async () => { count++; return jsonResponse({}, 429, dateHeader ? new Date(clock.now + 120000).toUTCString() : "120"); });
    const url = "https://ddragon.leagueoflegends.com/api/versions.json";
    await assert.rejects(LolData.fetchJson(url));
    await assert.rejects(LolData.fetchJson(url));
    assert.equal(count, 1);
    assert.equal(clock.delays.length, 0, "keine vorzeitigen oder endlosen Timer");
  }
});

test("Deterministische HTTP-/JSON-Fehler werden nicht wiederholt, Transport ist begrenzt", async () => {
  for (const failure of [404, "json", "transport"]) {
    let count = 0;
    const { LolData } = loaderEnv(async () => {
      count++;
      if (failure === "transport") throw new Error("offline");
      if (failure === "json") return { ...jsonResponse(null), json: async () => { throw new SyntaxError("html"); } };
      return jsonResponse({}, failure);
    });
    await assert.rejects(LolData.fetchJson("https://ddragon.leagueoflegends.com/api/versions.json"));
    assert.equal(count, failure === "transport" ? 3 : 1);
  }
});

test("Späte Itemantworten überschreiben weder neuen Patch noch dessen historische Asset-URLs", async () => {
  const old = deferred();
  let version = "16.18.1";
  const { LolData, clock } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse([version]);
    if (url.includes("16.18.1/")) return old.promise;
    const data = structuredClone(ITEM_METADATA.dataDragon);
    data.version = version;
    data.data[3074].name = "New Hydra";
    delete data.data[773074];
    return jsonResponse(data);
  });
  LolData.loadItemEvidence = async v => ({ ...ITEM_METADATA.evidence, patch: v.split(".").slice(0, 2).join(".") });
  LolData.items = { 773074: { name: "Historical Hydra", image: "773074.png", assetVersion: "16.17.1" } };
  const first = LolData.load();
  await drainPromises();
  version = "16.19.1";
  clock.now += LolData.VERSION_TTL_MS + 1;
  await LolData.load();
  old.resolve(jsonResponse(ITEM_METADATA.dataDragon));
  await first;
  assert.equal(LolData.itemVersion, "16.19.1");
  assert.equal(LolData.items[3074].name, "New Hydra");
  assert.equal(LolData.items[773074].name, "Historical Hydra");
  assert.equal(LolData.itemAllowed(773074, { ...itemContext("MAYHEM"), assetVersion: "16.19.1" }), false);
  assert.equal(LolData.iconUrl(773074).includes("16.17.1/"), true);
});

test("Locale-Wechsel installiert nur den neuesten Item-Snapshot", async () => {
  const old = deferred();
  const { LolData, store } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse(["16.18.1"]);
    if (url.includes("/en_US/")) return old.promise;
    const data = structuredClone(ITEM_METADATA.dataDragon);
    data.data[3074].name = "Gefräßige Hydra";
    return jsonResponse(data);
  });
  LolData.loadItemEvidence = async () => ITEM_METADATA.evidence;
  const first = LolData.load();
  await drainPromises();
  store.locale_v1 = "de_DE";
  await LolData.load();
  old.resolve(jsonResponse(ITEM_METADATA.dataDragon));
  await first;
  assert.equal(LolData.localeFile, "de_DE");
  assert.equal(LolData.items[3074].name, "Gefräßige Hydra");
});

test("Itemfehler planen keinen rekursiven15s-Retry und optionale Katalogausfälle werden geteilt", async () => {
  const counts = new Map();
  const { LolData, clock } = loaderEnv(async url => {
    counts.set(url, (counts.get(url) || 0) + 1);
    return url.endsWith("versions.json") ? jsonResponse(["16.18.1"]) : jsonResponse({}, 404);
  });
  await Promise.all([LolData.load(), LolData.load()]);
  for (let i = 0; i < 4; i++) await LolData.load();
  assert.equal([...counts].filter(([url]) => url.endsWith("/item.json"))[0][1], 1);
  assert.equal([...counts].filter(([url]) => url.includes("communitydragon")).reduce((sum, [, n]) => sum + n, 0), 2);
  deepEqualStruct(clock.delays, []);
  assert.equal(LolData.itemStatus.state, "unavailable");
});

function metaResponse(url, name) {
  const version = /\/cdn\/([^/]+)\//.exec(url)?.[1];
  if (url.endsWith("championFull.json")) return jsonResponse({ version, data: { Diana: { key: "131", id: "Diana", name, spells: [{ image: { full: name + "Q.png" } }] } } });
  if (url.endsWith("runesReforged.json")) return jsonResponse([{ id: 8000, name, icon: name + ".png", slots: [] }]);
  return jsonResponse({ version, data: { Flash: { key: "4", name, image: { full: name + ".png" } } } });
}

for (const missing of ["championFull.json", "runesReforged.json", "summoner.json", "all"]) {
  test("Meta-Fallback lädt bei Patch-Rollout einen vollständigen Vorgänger: " + missing, async () => {
    const calls = [];
    let recovered = false;
    const { LolData, clock, store } = loaderEnv(async url => {
      calls.push(url);
      if (url.endsWith("versions.json")) return jsonResponse(["16.19.1", "16.18.1", "16.17.1"]);
      if (url.includes("/16.19.1/") && !recovered && (missing === "all" || url.endsWith(missing))) return jsonResponse({}, 404);
      return metaResponse(url, url.includes("/16.19.1/") ? "New" : "Previous");
    });
    store.locale_v1 = "de_DE";
    await Promise.all([LolData.loadMeta(), LolData.loadMeta()]);
    assert.equal(LolData.version, "16.19.1");
    assert.equal(LolData.metaVersion, "16.18.1");
    assert.equal(LolData.metaLocaleFile, "de_DE");
    for (const value of [LolData.champs[131], LolData.runes[8000], LolData.runeTrees[0], LolData.spells[4]]) assert.equal(value.name, "Previous");
    assert.equal(LolData.metaStatus.state, "stale");
    assert.equal(LolData.champIconUrl(131), "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Diana.png");
    assert.equal(LolData.abilityIconUrl(131, "Q"), "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/spell/PreviousQ.png");
    assert.equal(calls.filter(url => url.includes("/16.18.1/data/de_DE/")).length, 3);
    assert.equal(calls.filter(url => url.includes("/16.19.1/data/de_DE/")).length, 3);
    assert.equal(calls.some(url => url.includes("/16.17.1/")), false);
    const before = calls.length;
    await LolData.loadMeta();
    assert.equal(calls.length, before, "verwendbarer Fallback bleibt ohne Anfrage-Sturm verfügbar");
    recovered = true;
    clock.now += LolData.REVALIDATE_BACKOFF_MS + 1;
    await LolData.loadMeta();
    assert.equal(LolData.metaVersion, "16.19.1");
    for (const value of [LolData.champs[131], LolData.runes[8000], LolData.runeTrees[0], LolData.spells[4]]) assert.equal(value.name, "New");
    assert.equal(LolData.metaStatus.state, "available");
    assert.equal(LolData.abilityIconUrl(131, "Q"), "https://ddragon.leagueoflegends.com/cdn/16.19.1/img/spell/NewQ.png");
  });
}

for (const versions of [["16.19.1"], ["16.19.1", "16.18.1", "16.17.1"]]) {
  test("Meta-Fallback ohne nutzbaren Vorgänger bleibt begrenzt: " + versions.length, async () => {
    const calls = [];
    const { LolData } = loaderEnv(async url => {
      calls.push(url);
      if (url.endsWith("versions.json")) return jsonResponse(versions);
      if (url.endsWith("summoner.json")) return jsonResponse({}, 404);
      return metaResponse(url, "Partial");
    });
    await assert.rejects(LolData.loadMeta(), /spells/);
    assert.equal(LolData.champs, null);
    assert.equal(LolData.runes, null);
    assert.equal(LolData.spells, null);
    assert.equal(LolData.metaStatus.state, "unavailable");
    assert.equal(calls.filter(url => !url.endsWith("versions.json")).length, versions.length === 1 ? 3 : 6);
    assert.equal(calls.some(url => url.includes("/16.17.1/")), false);
    const before = calls.length;
    await assert.rejects(LolData.loadMeta());
    assert.equal(calls.length, before);
  });
}

test("Meta-Fallback respektiert Retry-After bis zur aktuellen Patch-Erholung", async () => {
  const calls = [];
  let recovered = false;
  const { LolData, clock } = loaderEnv(async url => {
    calls.push(url);
    if (url.endsWith("versions.json")) return jsonResponse(["16.19.1", "16.18.1"]);
    if (url.includes("/16.19.1/") && url.endsWith("championFull.json") && !recovered) return jsonResponse({}, 429, "120");
    return metaResponse(url, url.includes("/16.19.1/") ? "New" : "Previous");
  });
  await LolData.loadMeta();
  const before = calls.length;
  recovered = true;
  clock.now += LolData.REVALIDATE_BACKOFF_MS + 1;
  await LolData.loadMeta();
  assert.equal(calls.length, before, "auch erfolgreiche Teilfeeds warten auf Retry-After");
  assert.equal(LolData.metaVersion, "16.18.1");
  clock.now += 120000;
  await LolData.loadMeta();
  assert.equal(LolData.metaVersion, "16.19.1");
  assert.equal(LolData.champs[131].name, "New");
});

test("Meta-Fallback ersetzt keinen bereits guten Patch-Snapshot", async () => {
  let version = "16.17.1";
  const calls = [];
  const { LolData, clock } = loaderEnv(async url => {
    calls.push(url);
    if (url.endsWith("versions.json")) return jsonResponse([version, "16.18.1"]);
    if (url.includes("/16.19.1/") && url.endsWith("runesReforged.json")) return jsonResponse([], 404);
    return metaResponse(url, url.includes("/16.17.1/") ? "Good" : "New");
  });
  await LolData.loadMeta();
  const snapshot = [LolData.champs, LolData.runes, LolData.runeTrees, LolData.spells];
  version = "16.19.1";
  clock.now += LolData.VERSION_TTL_MS + 1;
  await assert.rejects(LolData.loadMeta());
  assert.equal(LolData.metaVersion, "16.17.1");
  [LolData.champs, LolData.runes, LolData.runeTrees, LolData.spells].forEach((value, index) => assert.equal(value, snapshot[index]));
  assert.equal(calls.some(url => url.includes("/16.18.1/")), false);
  assert.equal(LolData.metaStatus.state, "stale");
});

test("Meta-Fallback ignoriert verspätete Vorgänger-Antworten nach Locale- und Patch-Wechsel", async () => {
  const previousStarted = deferred();
  const previous = deferred();
  let version = "16.19.1";
  const { LolData, clock, store } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse([version, "16.18.1"]);
    if (url.includes("/16.19.1/")) return jsonResponse({}, 404);
    if (url.includes("/16.18.1/")) {
      previousStarted.resolve();
      await previous.promise;
      return metaResponse(url, "Old");
    }
    return metaResponse(url, "Neu");
  });
  const first = LolData.loadMeta();
  await previousStarted.promise;
  version = "16.20.1";
  store.locale_v1 = "de_DE";
  clock.now += LolData.VERSION_TTL_MS + 1;
  await LolData.loadMeta();
  previous.resolve();
  await first;
  assert.equal(LolData.metaVersion, "16.20.1");
  assert.equal(LolData.metaLocaleFile, "de_DE");
  for (const value of [LolData.champs[131], LolData.runes[8000], LolData.runeTrees[0], LolData.spells[4]]) assert.equal(value.name, "Neu");
});

test("Metadaten-Wechsel sind atomar: alte Locale/Patch-Antworten können keinen Teil überschreiben", async () => {
  const old = deferred();
  let version = "16.18.1";
  const calls = [];
  const { LolData, clock, store } = loaderEnv(async url => {
    calls.push(url);
    if (url.endsWith("versions.json")) return jsonResponse([version]);
    if (url.includes("16.18.1/")) { await old.promise; return metaResponse(url, "Old"); }
    return metaResponse(url, "Neu");
  });
  const first = LolData.loadMeta();
  await drainPromises();
  version = "16.19.1";
  store.locale_v1 = "de_DE";
  clock.now += LolData.VERSION_TTL_MS + 1;
  await Promise.all([LolData.loadMeta(), LolData.loadMeta()]);
  old.resolve();
  await first;
  assert.equal(LolData.metaVersion, "16.19.1");
  assert.equal(LolData.metaLocaleFile, "de_DE");
  assert.equal(LolData.champs[131].name, "Neu");
  assert.equal(LolData.runes[8000].name, "Neu");
  assert.equal(LolData.spells[4].name, "Neu");
  assert.equal(calls.filter(url => url.includes("16.19.1/")).length, 3, "gleichzeitige Aufrufer teilen alle Kategorien");
});

test("Ein kaputter neuer Meta-Teil erhält den ganzen alten Snapshot samt Assetversion", async () => {
  let broken = false;
  const { LolData, store } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse(["16.18.1"]);
    if (broken && url.endsWith("runesReforged.json")) return jsonResponse([]);
    return metaResponse(url, broken ? "New" : "Old");
  });
  await LolData.loadMeta();
  broken = true;
  store.locale_v1 = "de_DE";
  await assert.rejects(LolData.loadMeta());
  assert.equal(LolData.metaLocaleFile, "en_US");
  assert.equal(LolData.champs[131].name, "Old");
  assert.equal(LolData.spells[4].name, "Old");
  assert.equal(LolData.metaStatus.state, "stale");
  assert.equal(LolData.abilityIconUrl(131, "Q"), "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/spell/OldQ.png");
});


test("Gleichzeitige Item-Aufrufer erhalten beide ihren Abschluss ohne doppelte CDN-Anfragen", async () => {
  const counts = new Map();
  const { LolData } = loaderEnv(async url => {
    counts.set(url, (counts.get(url) || 0) + 1);
    if (url.endsWith("versions.json")) return jsonResponse(["16.18.1"]);
    if (url.endsWith("/item.json")) return jsonResponse(ITEM_METADATA.dataDragon);
    if (url.endsWith("/items.json")) return jsonResponse(ITEM_METADATA.evidence.plugin);
    return jsonResponse(ITEM_METADATA.evidence.catalog);
  });
  const ready = [];
  await Promise.all([LolData.load(() => ready.push("first")), LolData.load(() => ready.push("second"))]);
  deepEqualStruct(ready.sort(), ["first", "second"]);
  assert.equal([...counts.values()].every(count => count === 1), true);
  assert.equal(LolData.itemAllowed(3074, itemContext("MAYHEM")), true);
  assert.equal(LolData.itemAllowed(773074, itemContext("MAYHEM")), false);
});

for (const missing of ["plugin", "catalog", "both"]) {
  test("Optionale Katalogausfälle lassen belegte Rift-/ARAM-Käufe im Picker: " + missing, async () => {
  const { LolData } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse(["16.18.1"]);
    if (url.endsWith("/item.json")) return jsonResponse(ITEM_METADATA.dataDragon);
    return jsonResponse({}, 404);
  });
  const fetcher = LolData.fetchJson.bind(LolData);
  LolData.fetchJson = (url, options) => {
    if (url.endsWith("/items.json") && missing === "catalog") return Promise.resolve(ITEM_METADATA.evidence.plugin);
    if (url.endsWith("/items.cdtb.bin.json") && missing === "plugin") return Promise.resolve(ITEM_METADATA.evidence.catalog);
    return fetcher(url, options);
  };
  await LolData.load();
  assert.equal(LolData.itemStatus.state, "partial");
  for (const mode of ["RIFT", "ARAM"]) {
    deepEqualStruct(LolData.searchItems("Ravenous Hydra", 10, itemContext(mode)).map(item => item.id), [3074]);
    assert.equal(LolData.resolveTarget([3074], [], itemContext(mode)), 3074);
    assert.equal(LolData.itemAllowed(3040, itemContext(mode), "shop"), false);
    assert.equal(LolData.itemAllowed(1221, itemContext(mode)), false);
    assert.equal(LolData.itemAllowed(223074, itemContext(mode)), false);
  }
  assert.equal(LolData.items[773074].name, "Ravenous Hydra");
  assert.equal(LolData.items[3040].name, "Seraph's Embrace");
  assert.equal(LolData.itemAllowed(3074, itemContext("MAYHEM")), false);
  assert.equal(LolData.itemAllowed(447100, itemContext("ARENA")), false);
  assert.equal(LolData.itemAllowed(223074, itemContext("ARENA"), "shop"), false);
  });
}

test("Erfolgreiche neue Locale entfernt alte Retry-After-Sperre vor Teilkatalog-Revalidierung", async () => {
  const { LolData, clock } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse(["16.18.1"]);
    if (url.endsWith("/item.json")) return jsonResponse(ITEM_METADATA.dataDragon);
    return jsonResponse({}, 404);
  });
  LolData._itemFailedKey = "16.18.1:de_DE";
  LolData._itemFailedUntil = clock.now + 30 * 60_000;
  await LolData.load();
  assert.equal(LolData.itemStatus.state, "partial");
  clock.now += LolData.REVALIDATE_BACKOFF_MS + 1;
  assert.equal(
    Math.max(LolData._itemNextCheck || 0, LolData._itemFailedUntil || 0) <= clock.now,
    true,
    "alte Locale darf die Wiederprüfung des Teilkatalogs nicht blockieren",
  );
});

test("Patch-Rollover mit ausgefallenen Feeds erhält Picker und Kaufziele bis zur Erholung", async () => {
  let version = "16.18.1", broken = false;
  const { LolData, clock } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse([version, "16.18.1"]);
    if (broken) return jsonResponse({}, 404);
    if (url.endsWith("/item.json")) return jsonResponse({ ...ITEM_METADATA.dataDragon, version });
    if (url.endsWith("/items.json")) return jsonResponse(ITEM_METADATA.evidence.plugin);
    return jsonResponse(ITEM_METADATA.evidence.catalog);
  });
  await LolData.load();
  const oldItems = LolData.items;
  version = "16.19.1";
  broken = true;
  clock.now += LolData.VERSION_TTL_MS + 1;
  const ready = [];
  await LolData.load(value => ready.push(value));
  await LolData.load(value => ready.push(value));
  assert.equal(LolData.items, oldItems);
  assert.equal(LolData.itemStatus.state, "stale");
  deepEqualStruct(ready, ["16.18.1", "16.18.1"]);
  deepEqualStruct(LolData.searchItems("Hydra", 10, itemContext("RIFT")).map(item => item.id), [3074]);
  assert.equal(LolData.resolveTarget([3074], [], itemContext("RIFT")), 3074);
  assert.equal(LolData.itemAllowed(223074, itemContext("ARENA"), "shop"), true);
  broken = false;
  clock.now += LolData.REVALIDATE_BACKOFF_MS + 1;
  await LolData.load();
  assert.equal(LolData.itemVersion, "16.19.1");
  assert.equal(LolData.itemStatus.state, "available");
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("RIFT"), assetVersion: "16.19.1" }), true);
});

test("Kaltstart nutzt den Manifest-Vorgänger, wenn der neue Item-Feed noch fehlt", async () => {
  const { LolData } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse(["16.19.1", "16.18.1"]);
    if (url.includes("16.19")) return jsonResponse({}, 404);
    if (url.endsWith("/item.json")) return jsonResponse(ITEM_METADATA.dataDragon);
    if (url.endsWith("/items.json")) return jsonResponse(ITEM_METADATA.evidence.plugin);
    return jsonResponse(ITEM_METADATA.evidence.catalog);
  });
  const ready = [];
  await LolData.load(version => ready.push(version));
  assert.equal(LolData.version, "16.19.1");
  assert.equal(LolData.itemVersion, "16.18.1");
  assert.equal(LolData.itemStatus.state, "stale");
  deepEqualStruct(ready, ["16.18.1"]);
  deepEqualStruct(LolData.searchItems("Hydra", 10, itemContext("ARAM")).map(item => item.id), [3074]);
  assert.equal(LolData.itemAllowed(223074, itemContext("ARENA"), "shop"), true);
});

test("Optionale Revalidierung erhält erfolgreiche Belege desselben Patches", async () => {
  let offline = false;
  const { LolData, clock } = loaderEnv(async url => {
    if (url.endsWith("versions.json")) return jsonResponse(["16.18.1"]);
    if (url.endsWith("/item.json")) return jsonResponse(ITEM_METADATA.dataDragon);
    if (offline) return jsonResponse({}, 404);
    if (url.endsWith("/items.json")) return jsonResponse(ITEM_METADATA.evidence.plugin);
    return jsonResponse(ITEM_METADATA.evidence.catalog);
  });
  await LolData.load();
  offline = true;
  clock.now += LolData.VERSION_TTL_MS + 1;
  await LolData.load();
  assert.equal(LolData.itemAllowed(223074, itemContext("ARENA"), "shop"), true);
  assert.equal(LolData.itemAllowed(447100, itemContext("ARENA"), "shop"), false);
  assert.equal(LolData.itemAllowed(447100, itemContext("ARENA")), true);
});

test("Neue Manifestversion erhält den letzten nutzbaren Item-Snapshot bis zum Asset-Wechsel", async () => {
  const { LolData } = withItemMetadata();
  LolData.fetchJson = async () => ["16.19.1"];
  await LolData.loadVersion();
  deepEqualStruct(LolData.searchItems("Ravenous Hydra", 10, itemContext("RIFT")).map(item => item.id), [3074]);
  assert.equal(LolData.itemAllowed(3074, { ...itemContext("RIFT"), assetVersion: "16.19.1" }), false);
  assert.equal(LolData.itemStatus.state, "stale");
  assert.equal(LolData.iconUrl(3074).includes("16.18.1/"), true);
});

function withBg2(value, extra = {}) {
  let reads = 0;
  const document = { documentElement: {} };
  const getComputedStyle = () => ({
    getPropertyValue: () => {
      reads += 1;
      return typeof value === "function" ? value() : value;
    },
  });
  const made = makeLolData({}, { document, getComputedStyle, ...extra });
  return { ...made, reads: () => reads };
}

test("overlayBgColor liest --bg2 nur einmal und behaelt pct und Hellfarben-Floor", () => {
  const dark = withBg2(" #0f0f16 ");
  assert.equal(dark.LolData.overlayBgColor(50), "rgba(15, 15, 22, 0.5)");
  assert.equal(dark.LolData.overlayBgColor(80), "rgba(15, 15, 22, 0.8)");
  assert.equal(dark.LolData.overlayBgColor(10), "rgba(15, 15, 22, 0.1)");
  assert.equal(dark.reads(), 1);

  const light = withBg2("#f0f0f0");
  assert.equal(light.LolData.overlayBgColor(50), "rgba(240, 240, 240, 0.92)");
  assert.equal(light.LolData.overlayBgColor(100), "rgba(240, 240, 240, 1)");
  assert.equal(light.reads(), 1);
});

test("overlayBgColor cached keinen Fallback, solange --bg2 nicht lesbar ist", () => {
  let current = "";
  const t = withBg2(() => current);
  assert.equal(t.LolData.overlayBgColor(60), "rgba(17, 17, 24, 0.6)");
  assert.equal(t.LolData.overlayBgColor(60), "rgba(17, 17, 24, 0.6)");
  assert.equal(t.reads(), 2);
  current = "#223344";
  assert.equal(t.LolData.overlayBgColor(60), "rgba(34, 51, 68, 0.6)");
  current = "#ffffff";
  assert.equal(t.LolData.overlayBgColor(60), "rgba(34, 51, 68, 0.6)");
  assert.equal(t.reads(), 3);
});

test("getBuilds liefert pro Aufruf unabhaengige Objekte und folgt builds_v2", () => {
  const builds = { default: { builds: [{ name: "Standard", items: [1], off: [] }], active: 0 }, perChamp: {} };
  const { LolData, store } = makeLolData({ builds_v2: JSON.stringify(builds) });
  const a = LolData.getBuilds();
  deepEqualStruct(a, builds);
  LolData.scopeContainer({ type: "champ", id: 7 }, a).builds[0].items.push(99);
  a.default.builds[0].items.push(5);
  const b = LolData.getBuilds();
  deepEqualStruct(b, builds);
  assert.notEqual(a, b);

  LolData.saveBuilds(a);
  deepEqualStruct(LolData.getBuilds().default.builds[0].items, [1, 5]);
  store.builds_v2 = JSON.stringify({ ...builds, default: { builds: [], active: 0 } });
  deepEqualStruct(LolData.getBuilds().default.builds, []);
});
