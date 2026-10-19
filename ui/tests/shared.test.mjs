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
    // …) sind verschiedene IDs; gleiche Namen belegen keine Modus-Legalität.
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

// ---- Eigene statische Jungle-Route (T3.5) ---------------------------------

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
  // T5.1: Inhibitor ist ein reiner Hold-Eintrag (kein verschiebbares DOM-Panel).
  deepEqualStruct({ ...LolData.OVERLAY_PANELS.find((p) => p.id === "inhibitors") }, { id: "inhibitors", nameKey: "overlay.panel.inhibitors", movable: false });
  deepEqualStruct(LolData.OVERLAY_PANELS.filter((p) => p.movable === false).map((p) => p.id), ["inhibitors"]);
  deepEqualStruct(LolData.holdConfigFor({}, "inhibitors"), { mode: "hold", key: "Tab" });
  deepEqualStruct(LolData.holdConfigFor({ inhibitors: { mode: "always", key: "X" } }, "inhibitors"), { mode: "always", key: "X" });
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
  assert.equal(LolData.augmentMode("ARAM"), null);
  assert.equal(LolData.augmentMode("CLASSIC"), null);
  assert.equal(LolData.mayhemMode("KIWI"), true);
  assert.equal(LolData.mayhemMode("CLASSIC"), false);
  // Die alte manuelle Listen-/Wegklick-Logik existiert nicht mehr.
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


// Reale, patchgebundene DD/CDragon-Felder; Änderungen unten simulieren Drift.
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
  // Selbst ohne DD-jadeUnique-Markup beweist das reale project_jade-Icon den Ausschluss.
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
    assert.equal(LolData.missingGold(id, [], 5000, ctx), null);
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
