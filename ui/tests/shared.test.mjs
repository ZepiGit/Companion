// Unit tests für die reine Gold-/Build-Mathe aus ui/shared.js.
//
// shared.js ist ein Browser-Global-Skript (kein Modul, kein export): es
// deklariert `const LolData = {…}` und greift NUR in Methoden auf AppStorage/
// fetch/navigator zu (beim Laden läuft nichts davon). Wir laden die Datei daher
// unverändert in einen node:vm-Kontext mit minimalen Stubs und hängen eine Zeile
// an, die LolData nach draußen reicht — Null-Diff an shared.js.
//
// Schwerpunkt: die in shared.js dokumentierte C3-Semantik (Audit 2026-07):
//   netCost/componentDiscount rabattieren NUR physisches Inventar,
//   creditTree/nextTargets/missingComponents sind Fortschritts-Semantik.
// Dazu der Welle-2-Fall (Komponente in anderem fertigem Item verbaut → keine
// falschen „owned"-Häkchen / kein falscher Rabatt).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import test from "node:test";
import assert from "node:assert/strict";
// Werte aus dem vm-Kontext haben fremde Array/Object-Prototypen; deepStrictEqual
// vergleicht Prototypen mit und schlägt realm-übergreifend fehl. Für reine
// Struktur-Vergleiche nutzen wir das lockere deepEqual (nur Struktur/Werte).
import { deepEqual as deepEqualStruct } from "node:assert";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "shared.js"), "utf8");

// Kleine Fixture-Item-DB. gold = Gesamtkosten; from = Direkt-Komponenten.
//   1 CompA (300) ─┐
//   2 CompB (400) ─┤→ 10 ItemC (900, from [1,2], final)
//   3 CompX (500) ─┤
//   1 CompA        ─┴→ 11 ItemD (1000, from [1,3], final)
// ItemC und ItemD teilen sich Komponente 1 (CompA) — der Welle-2-Fall.
function fixtureItems() {
  return {
    1: { name: "CompA", gold: 300, from: [], final: false },
    2: { name: "CompB", gold: 400, from: [], final: false },
    3: { name: "CompX", gold: 500, from: [], final: false },
    10: { name: "ItemC", gold: 900, from: [1, 2], final: true },
    11: { name: "ItemD", gold: 1000, from: [1, 3], final: true },
    // Modus-Items mit den ECHTEN Data-Dragon-Tags (16.17.1) — identisch zur
    // Item-Tabelle des Browser-Preview-Bootstraps (Pfad hier bewusst nicht
    // genannt: boundaries.spec.js verbietet solche Marker unter ui/), damit
    // Node-Test und Live-Suite dieselben Labels erwarten; beide Tabellen immer
    // gemeinsam anfassen. Gleichnamige IDs (773074/3074/223074, 773153/223153,
    // …) sind dasselbe Item je Modus — eigene Tags/Gold, keine Dubletten.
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

// Frische LolData-Instanz + eigener AppStorage-Store pro Test (Skips/Manual-
// Modus liegen in SQLite — sonst würden Tests einander beeinflussen).
function makeLolData(store = {}) {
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
    console,
  };
  vm.createContext(sandbox);
  vm.runInContext(SRC + "\nglobalThis.__LolData = LolData;", sandbox);
  const LolData = sandbox.__LolData;
  LolData.items = fixtureItems();
  return { LolData, store };
}

test("mapLocale deckt alle regulären UI-Sprachen ab", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.mapLocale("de_DE"), "de_DE");
  assert.equal(LolData.mapLocale("es_MX"), "es_ES");
  assert.equal(LolData.mapLocale("ko_KR"), "ko_KR");
  assert.equal(LolData.mapLocale("en_GB"), "en_US");
});

// ---- Mayhem-Build-Profile ------------------------------------------------

test("buildProfileKeys vergibt eindeutige Mayhem-Profile und fällt sauber zurück", () => {
  const { LolData } = makeLolData();
  const builds = [
    { ids: [773074, 773153, 773065] },
    { ids: [773074, 773153, 773022] },
    { ids: [773153, 773072, 773022] },
    { ids: [773074, 773156, 773022] },
  ];

  deepEqualStruct(LolData.buildProfileKeys(builds), ["sustain", "ad", "attackspeed", "tank"]);
  deepEqualStruct(LolData.buildProfileKeys([]), []);
  LolData.items = null;
  deepEqualStruct(LolData.buildProfileKeys(builds), [null, null, null, null]);
});

// ARAM und Arena laufen durch dieselbe Labelregel; Arena nutzt eigene
// 22xxxx-Item-IDs, die Data Dragon samt Tags kennt.
test("buildProfileKeys beschriftet ARAM- und Arena-Builds aus Data-Dragon-Tags", () => {
  const { LolData } = makeLolData();

  deepEqualStruct(
    LolData.buildProfileKeys([
      { ids: [6631, 3073, 6333] },
      { ids: [6631, 3073, 3065] },
      { ids: [3074, 3073, 6333] },
      { ids: [6631, 3073, 6610] },
    ]),
    ["ad", "tank", "haste", "attackspeed"],
  );

  deepEqualStruct(
    LolData.buildProfileKeys([
      { ids: [223153, 223073, 226333] },
      { ids: [223074, 223153, 223073] },
      { ids: [223153, 223073, 220007] },
      { ids: [223074, 223153, 220007] },
    ]),
    ["ad", "attackspeed", "tank", "sustain"],
  );
});

// ---- ownedCounts ---------------------------------------------------------

test("ownedCounts zählt physische Duplikate", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.ownedCounts([1, 1, 2]), { 1: 2, 2: 1 });
  deepEqualStruct(LolData.ownedCounts([]), {});
});

// ---- creditTree (Fortschritts-Semantik) ----------------------------------

test("creditTree schreibt den Rezeptbaum gut, nicht das Item selbst", () => {
  const { LolData } = makeLolData();
  const counts = {};
  LolData.creditTree(10, counts); // ItemC aus [1,2]
  assert.equal(counts[1], 1);
  assert.equal(counts[2], 1);
  assert.equal(counts[10], undefined); // das fertige Item selbst wird NICHT gutgeschrieben
});

// ---- componentDiscount (physische Kosten-Semantik) -----------------------

test("componentDiscount rabattiert besessene Komponenten", () => {
  const { LolData } = makeLolData();
  // ItemC (from [1,2]): nur CompA besessen → 300 Rabatt
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([1])), 300);
  // beide Komponenten besessen → 700 Rabatt
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([1, 2])), 700);
  // nichts besessen → 0
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([])), 0);
});

test("componentDiscount verbraucht jede Komponente höchstens einmal", () => {
  const { LolData } = makeLolData();
  // Zwei CompA im Inventar, ItemC braucht nur eine → nur 300 (nicht 600)
  assert.equal(LolData.componentDiscount(10, LolData.ownedCounts([1, 1])), 300);
});

// ---- netCost (physisch) --------------------------------------------------

test("netCost zieht nur physisch besessene Komponenten ab", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.netCost(10, []), 900); // nichts besessen
  assert.equal(LolData.netCost(10, [1]), 600); // CompA besessen
  assert.equal(LolData.netCost(10, [1, 2]), 200); // beide besessen
});

test("netCost eines unbekannten Items ist 0 (kein Crash)", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.netCost(999, [1]), 0);
});

// ---- C3 / Welle-2: physisch vs. Fortschritt ------------------------------
// Kernfall: Komponente CompA(1) ist in ItemC(10) verbaut. Ziel ist ItemD(11),
// das CompA ebenfalls braucht. Physisch ist CompA weg (im Shop neu zu kaufen),
// als Fortschritt gilt der CompA-Schritt aber als erledigt.

test("C3: netCost gibt KEINEN Rabatt für eine in anderem Item verbaute Komponente", () => {
  const { LolData } = makeLolData();
  // ItemC besessen (enthält CompA+CompB). netCost(ItemD) darf CompA NICHT abziehen.
  assert.equal(LolData.netCost(11, [10]), 1000);
});

test("C3: ownedCounts (Häkchen-Basis) enthält verbaute Komponenten NICHT", () => {
  const { LolData } = makeLolData();
  const physical = LolData.ownedCounts([10]); // nur ItemC im Inventar
  assert.equal(physical[1], undefined); // CompA physisch nicht verfügbar → kein falsches ✓
  // Zum Kontrast: creditTree WÜRDE CompA gutschreiben (genau der Overlay-Bug,
  // den Welle 2 gefixt hat — Häkchen dürfen creditTree nicht nutzen).
  const progress = LolData.ownedCounts([10]);
  LolData.creditTree(10, progress);
  assert.equal(progress[1], 1);
});

test("C3: missingComponents nutzt Fortschritts-Semantik (verbaute Komponente gilt als erledigt)", () => {
  const { LolData } = makeLolData();
  // Ziel ItemD (from [1,3]), ItemC besessen: CompA(1) als erledigt gutgeschrieben,
  // nur CompX(3) fehlt noch.
  deepEqualStruct(LolData.missingComponents(11, [10]), [3]);
});

// ---- nextTargets ---------------------------------------------------------

test("nextTargets liefert nächsten Schritt UND nächstes ganzes Item", () => {
  const { LolData } = makeLolData();
  // Build: erst CompA (Teilitem), dann ItemC (ganzes Item). Nichts besessen.
  const t = LolData.nextTargets([1, 10], []);
  assert.equal(t.step, 1); // nächster offener Schritt (Teilitem)
  assert.equal(t.final, 10); // nächstes ganzes Item
});

test("nextTargets überspringt via creditTree bereits erledigte Schritte", () => {
  const { LolData } = makeLolData();
  // Build [ItemC, ItemD], ItemC besessen → Schritt ItemC erledigt, nächstes ItemD.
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

// ---- effectiveBuild (Skips) ----------------------------------------------

test("effectiveBuild entfernt pro Skip genau ein Vorkommen", () => {
  const store = { skips_v1: JSON.stringify([1]) };
  const { LolData } = makeLolData(store);
  // Build [CompA, CompA, ItemC], ein Skip auf CompA → ein CompA fällt weg
  deepEqualStruct(LolData.effectiveBuild([1, 1, 10]), [1, 10]);
});

// ---- resolveTarget (Build- vs. Manual-Modus) -----------------------------

test("resolveTarget (build-Modus) folgt der Build-Reihenfolge", () => {
  const { LolData } = makeLolData(); // Default targetMode = "build"
  // final ?? step: nächstes ganzes Item wird bevorzugt
  assert.equal(LolData.resolveTarget([1, 10], []), 10);
});

test("resolveTarget (manual-Modus) liefert das noch unbesessene Wunsch-Item", () => {
  const store = { targetMode_v1: "manual", flexTarget_v1: JSON.stringify(10) };
  const { LolData } = makeLolData(store);
  assert.equal(LolData.resolveTarget([11], []), 10);
});

test("resolveTarget (manual-Modus) fällt auf Build zurück, wenn Ziel erledigt ist", () => {
  // Manuelles Ziel CompA(1); ItemC besessen → CompA per creditTree erledigt →
  // zurück zur Build-Reihenfolge (nächstes offenes Item = ItemD).
  const store = { targetMode_v1: "manual", flexTarget_v1: JSON.stringify(1) };
  const { LolData } = makeLolData(store);
  assert.equal(LolData.resolveTarget([11], [10]), 11);
});

// ---- cycleBuildTarget (read-only In-Game-Hotkeys) -----------------------

test("remainingBuildTargets entfernt erledigte Rezeptschritte und Duplikate", () => {
  const { LolData } = makeLolData();
  // ItemC ist physisch vorhanden und schreibt CompA/CompB gut; übrig bleibt D.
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

// ---- missingGold ---------------------------------------------------------

test("missingGold = Netto-Kosten minus aktuelles Gold", () => {
  const { LolData } = makeLolData();
  // netCost(ItemC, [CompA]) = 600; 250 Gold → 350 fehlen
  assert.equal(LolData.missingGold(10, [1], 250), 350);
  // genug Gold → negativ (Aufrufer interpretiert <=0 als „kaufbar")
  assert.ok(LolData.missingGold(10, [1], 600) <= 0);
});

// ---- readJSON (robustes SQLite-JSON-Lesen, H3-Fix) -----------------------

test("readJSON gibt bei korruptem Wert den Fallback und räumt den Key auf", () => {
  const store = { bad: "{nicht json" };
  const { LolData } = makeLolData(store);
  assert.deepEqual(LolData.readJSON("bad", []), []);
  assert.equal(store.bad, undefined); // korrupter Key wurde entfernt
  assert.deepEqual(LolData.readJSON("fehlt", { x: 1 }), { x: 1 });
});

// ---- clampPanelPos (Overlay-Panel-Position in den Viewport klemmen) -------

test("clampPanelPos lässt eine Position im Viewport unverändert", () => {
  const { LolData } = makeLolData();
  deepEqualStruct(LolData.clampPanelPos(100, 50, 200, 60, 1920, 1080), { x: 100, y: 50 });
});

test("clampPanelPos klemmt über den rechten/unteren Rand hinaus", () => {
  const { LolData } = makeLolData();
  // Panel 200×60 bei 1900/1060 → max x=1720, max y=1020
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

// ---- holdConfigFor (Hold-to-Show-Default = Tab-gated) --------------------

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
  // ungültiger Modus → hold; fehlende Taste → Tab
  deepEqualStruct(LolData.holdConfigFor({ panel: { mode: "weird" } }, "panel"), { mode: "hold", key: "Tab" });
});

// ---- panelHoldVisible (Sichtbarkeits-Gate) -------------------------------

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

// ---- distinctHoldKeys (Teilmenge der global überwachten Tasten) ----------

test("distinctHoldKeys sammelt nur Hold-Panel-Tasten, dedupliziert", () => {
  const { LolData } = makeLolData();
  const all = {
    panel: { mode: "hold", key: "Tab" },
    skills: { mode: "hold", key: "Tab" }, // Duplikat
    itemdiff: { mode: "always", key: "Shift" }, // always → zählt nicht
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

// ---- Rollenfilter für Counter und ADC-Synergien -------------------------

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

// ---- Draft-Board: Lane-Gegner, WR-Nachschlagewerk, Trait-Vergleich ---------

test("matchupWinRates bevorzugt die volle Lane-Liste und fällt auf favored/counters zurück", () => {
  const { LolData } = makeLolData();
  const wr = LolData.matchupWinRates({
    position: "MID",
    // Yasuo (157) steht NUR in der vollen Liste — der typische Lane-Gegner.
    matchups: [
      { championId: 157, position: "MID", winRate: 0.482, games: 1204 },
      { championId: 1, position: "MID", winRate: 0.61, games: 300 },
      { championId: 7, position: "TOP", winRate: 0.9, games: 10 }, // fremde Lane fliegt raus
    ],
    favored: [{ championId: 1, position: "MID", winRate: 0.6, games: 300 }],
    counters: [{ championId: 55, position: "MID", winRate: 0.44, games: 800 }],
  }, "MID");
  deepEqualStruct(wr[157], { winRate: 0.482, games: 1204 });
  // Erste Fundstelle gewinnt: matchups (0.61) vor favored (0.6).
  assert.equal(wr[1].winRate, 0.61);
  // Rückfall: Katarina nur in counters.
  assert.equal(wr[55].winRate, 0.44);
  assert.equal(wr[7], undefined);
  // Ohne Antwort (Cache leer / Provider down): leeres Objekt, kein Crash.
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
  // LCU-Schreibweisen (middle/MIDDLE) und kanonische Rollen sind gleichwertig.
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
  // Nur ein Bot-Gegner bekannt → nur der, keine Platzhalter.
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
  // Fehlt ein Team ganz → null (Block bleibt aus, nichts erfinden).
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

// ---- champById: Sondermodus-Offset (JADE, Queue 4310) ----------------------
// Matches aus dem JADE-Modus tragen championIds mit Offset +60000 (belegt in
// der Nutzer-DB: 60015 = Sivir, 60081 = Ezreal). champById normalisiert das;
// champIconUrl baut darauf auf, damit auch dort Icons erscheinen.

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

// Ability-Dateinamen sind KEIN `{Champion}{Taste}`-Vertrag. Nautilus ist der
// reale Gegenbeleg: Q heißt im Data-Dragon-Manifest NautilusAnchorDrag.png.
// Der URL-Builder muss deshalb die championFull-Metadaten verwenden.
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

// Seit Patch 14.2 zeigt der Client drei Stat-Shard-Reihen mit je drei
// Optionen. Doppelte IDs sind korrekt: Adaptive Kraft bzw. HP-Skalierung sind
// in mehreren Reihen auswählbar. Alle Bilder liegen auf Data Dragon selbst.
test("augmentMode trennt die aufgezeichneten Live-Modi und ihre Pools", () => {
  const { LolData } = makeLolData();
  assert.equal(LolData.augmentMode("KIWI"), "mayhem");
  assert.equal(LolData.augmentMode("CHERRY"), "arena");
  assert.equal(LolData.augmentMode("ARAM"), "mayhem");
  assert.equal(LolData.augmentMode("CLASSIC"), null);
  assert.equal(LolData.mayhemMode("KIWI"), true);
  assert.equal(LolData.mayhemMode("CLASSIC"), false);
  const data = {
    aram: [{ name: "Steel Your Heart", tier: "S" }],
    arena: [{ name: "From Beginning To End", tier: "A" }],
  };
  assert.equal(LolData.augmentsFor(data, "KIWI", 8)[0].name, "Steel Your Heart");
  assert.equal(LolData.augmentsFor(data, "CHERRY", 8)[0].name, "From Beginning To End");
  assert.equal(LolData.augmentsFor(data, "CLASSIC", 8).length, 0);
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
