// Unit tests für die reine Draft-Intel-Logik aus ui/shared.js
// (draftTraitRows / matchupVerdictClass / normalizeDraftIntel + Helfer).
//
// Wie shared.test.mjs: shared.js ist ein Browser-Global-Skript ohne export.
// Wir laden es in einen node:vm-Kontext mit minimalen Stubs und reichen LolData
// nach draußen (Null-Diff an shared.js).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import test from "node:test";
import assert from "node:assert/strict";
import { deepEqual as deepEqualStruct } from "node:assert";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "shared.js"), "utf8");

function makeLolData() {
  const sandbox = {
    AppStorage: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
    navigator: { language: "en_US" },
    fetch: () => Promise.reject(new Error("kein Netzwerk in Tests")),
    setTimeout: () => 0,
    console,
  };
  vm.createContext(sandbox);
  vm.runInContext(SRC + "\nglobalThis.__LolData = LolData;", sandbox);
  return sandbox.__LolData;
}

// ---- draftTraitRows -------------------------------------------------------

test("draftTraitRows liefert alle 5 Traits in fester Reihenfolge", () => {
  const LolData = makeLolData();
  const rows = LolData.draftTraitRows({ engage: 2, frontline: 1, peel: 1, scaling: 3, burst: 2 });
  deepEqualStruct(
    rows.map((r) => r.key),
    ["engage", "frontline", "peel", "scaling", "burst"]
  );
  deepEqualStruct(
    rows.map((r) => r.count),
    [2, 1, 1, 3, 2]
  );
});

test("draftTraitRows: fehlende Trait-Felder werden zu 0 (echte Info, kein Verstecken)", () => {
  const LolData = makeLolData();
  const rows = LolData.draftTraitRows({ engage: 2 });
  deepEqualStruct(rows.map((r) => r.count), [2, 0, 0, 0, 0]);
});

test("draftTraitRows: nicht-numerische Werte fallen auf 0", () => {
  const LolData = makeLolData();
  const rows = LolData.draftTraitRows({ engage: "x", burst: null });
  assert.equal(rows[0].count, 0); // engage "x" → 0
  assert.equal(rows[4].count, 0); // burst null → 0
});

test("draftTraitRows: kein/ungültiges Team-Objekt → null (Spalte ausblenden)", () => {
  const LolData = makeLolData();
  assert.equal(LolData.draftTraitRows(null), null);
  assert.equal(LolData.draftTraitRows(undefined), null);
  assert.equal(LolData.draftTraitRows("nope"), null);
});

// ---- draftTeamKnown / draftTeamUnknown ------------------------------------

test("draftTeamKnown/Unknown sind defensiv gegen fehlende Felder", () => {
  const LolData = makeLolData();
  assert.equal(LolData.draftTeamKnown({ known: 5 }), 5);
  assert.equal(LolData.draftTeamKnown(null), 0);
  assert.equal(LolData.draftTeamKnown({}), 0);
  assert.equal(LolData.draftTeamUnknown({ unknown: 2 }), 2);
  assert.equal(LolData.draftTeamUnknown(undefined), 0);
});

// ---- matchupVerdictClass --------------------------------------------------

test("matchupVerdictClass bildet Verdikte auf CSS-Klassen ab", () => {
  const LolData = makeLolData();
  assert.equal(LolData.matchupVerdictClass("FAVORED"), "verdict-favored");
  assert.equal(LolData.matchupVerdictClass("UNFAVORED"), "verdict-unfavored");
  assert.equal(LolData.matchupVerdictClass("EVEN"), "verdict-even");
});

test("matchupVerdictClass: unbekanntes/fehlendes Verdikt → neutral", () => {
  const LolData = makeLolData();
  assert.equal(LolData.matchupVerdictClass("HUH"), "verdict-even");
  assert.equal(LolData.matchupVerdictClass(undefined), "verdict-even");
});

// ---- normalizeDraftIntel --------------------------------------------------

test("normalizeDraftIntel: vollständige Antwort bleibt erhalten", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    heuristic: true,
    ally: { engage: 2, known: 5, unknown: 0 },
    enemy: { engage: 1, known: 5, unknown: 0 },
    matchups: [{ championId: 238, name: "Zed", verdict: "FAVORED", early: 1, late: -1 }],
  });
  assert.equal(norm.heuristic, true);
  assert.equal(norm.allyKnown, 5);
  assert.equal(norm.enemyKnown, 5);
  assert.equal(norm.matchups.length, 1);
});

test("normalizeDraftIntel behält Comp-Warnungen und filtert Müll", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    heuristic: true,
    ally: { known: 3, physical: 3, magic: 0 },
    enemy: { known: 1 },
    matchups: [],
    warnings: ["comp.noAp", "", 12, "comp.noFrontline"],
  });
  assert.deepEqual(norm.warnings, ["comp.noAp", "comp.noFrontline"]);
});


test("normalizeDraftIntel: null/kaputt → null", () => {
  const LolData = makeLolData();
  assert.equal(LolData.normalizeDraftIntel(null), null);
  assert.equal(LolData.normalizeDraftIntel(undefined), null);
  assert.equal(LolData.normalizeDraftIntel("nope"), null);
});

test("normalizeDraftIntel: keine Matchups UND beide Teams 0 bekannt → null", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    heuristic: true,
    ally: { known: 0, unknown: 0 },
    enemy: { known: 0, unknown: 0 },
    matchups: [],
  });
  assert.equal(norm, null);
});

test("normalizeDraftIntel: nur bekannte Teams (leere Matchups) bleibt erhalten", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    ally: { engage: 1, known: 3 },
    enemy: { known: 0 },
    matchups: [],
  });
  assert.notEqual(norm, null);
  assert.equal(norm.allyKnown, 3);
  assert.equal(norm.matchups.length, 0);
  assert.equal(norm.heuristic, false); // fehlendes heuristic-Flag → false
});

test("normalizeDraftIntel: nur Matchups (Teams 0 bekannt) bleibt erhalten", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    ally: { known: 0 },
    enemy: { known: 0 },
    matchups: [{ championId: 238, name: "Zed", verdict: "EVEN", early: 0, late: 0 }],
  });
  assert.notEqual(norm, null);
  assert.equal(norm.matchups.length, 1);
});

test("normalizeDraftIntel: ungültige Matchups (fehlende id/verdict) fliegen raus", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    ally: { known: 5 },
    enemy: { known: 5 },
    matchups: [
      { championId: 238, name: "Zed", verdict: "FAVORED" }, // ok
      { name: "NoId", verdict: "EVEN" }, // keine championId → raus
      { championId: 99, name: "NoVerdict" }, // kein verdict → raus
      null, // → raus
    ],
  });
  assert.equal(norm.matchups.length, 1);
  assert.equal(norm.matchups[0].championId, 238);
});

test("normalizeDraftIntel: fehlende matchups-Liste wird zu leerem Array", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({ ally: { known: 4 }, enemy: { known: 4 } });
  deepEqualStruct(norm.matchups, []);
});

test("normalizeDraftIntel: fehlende Team-Objekte → null-Felder, aber Matchups tragen die Sektion", () => {
  const LolData = makeLolData();
  const norm = LolData.normalizeDraftIntel({
    matchups: [{ championId: 1, name: "A", verdict: "UNFAVORED" }],
  });
  assert.equal(norm.ally, null);
  assert.equal(norm.enemy, null);
  assert.equal(norm.allyKnown, 0);
  assert.equal(norm.matchups.length, 1);
});

// ---- trinketAdvice --------------------------------------------------------

test("trinketAdvice: utility → Sweeper (Vision-Kontrolle)", () => {
  const LolData = makeLolData();
  deepEqualStruct(LolData.trinketAdvice("utility", {}), {
    trinket: "sweeper",
    reasonKey: "draft.trinket.reason.visionControl",
  });
});

test("trinketAdvice: jungle → Sweeper (Tracking)", () => {
  const LolData = makeLolData();
  deepEqualStruct(LolData.trinketAdvice("jungle", {}), {
    trinket: "sweeper",
    reasonKey: "draft.trinket.reason.jungleTracking",
  });
});

test("trinketAdvice: Lane ohne Burst → gelbes Trinket (Standard)", () => {
  const LolData = makeLolData();
  for (const pos of ["top", "middle", "bottom"]) {
    deepEqualStruct(LolData.trinketAdvice(pos, { burst: 1 }), {
      trinket: "yellow",
      reasonKey: "draft.trinket.reason.standard",
    });
  }
});

test("trinketAdvice: Lane gegen viel Burst (≥2) → Sweeper-Swap", () => {
  const LolData = makeLolData();
  deepEqualStruct(LolData.trinketAdvice("middle", { burst: 2 }), {
    trinket: "sweeper",
    reasonKey: "draft.trinket.reason.burstSwap",
  });
  deepEqualStruct(LolData.trinketAdvice("top", { burst: 3 }), {
    trinket: "sweeper",
    reasonKey: "draft.trinket.reason.burstSwap",
  });
});

test("trinketAdvice: utility/jungle ignorieren die Burst-Bedingung", () => {
  const LolData = makeLolData();
  // Bleiben bei ihrer eigenen Begründung, auch bei hohem Burst.
  assert.equal(LolData.trinketAdvice("utility", { burst: 5 }).reasonKey, "draft.trinket.reason.visionControl");
  assert.equal(LolData.trinketAdvice("jungle", { burst: 5 }).reasonKey, "draft.trinket.reason.jungleTracking");
});

test("trinketAdvice: leere/unbekannte Position → null", () => {
  const LolData = makeLolData();
  assert.equal(LolData.trinketAdvice("", {}), null);
  assert.equal(LolData.trinketAdvice(null, {}), null);
  assert.equal(LolData.trinketAdvice(undefined, {}), null);
  assert.equal(LolData.trinketAdvice("unknown-role", {}), null);
});

test("trinketAdvice: Position case-insensitiv", () => {
  const LolData = makeLolData();
  assert.equal(LolData.trinketAdvice("UTILITY", {}).trinket, "sweeper");
  assert.equal(LolData.trinketAdvice("Middle", { burst: 2 }).reasonKey, "draft.trinket.reason.burstSwap");
});

test("trinketAdvice: null/fehlende enemyTraits werden als 0 gewertet", () => {
  const LolData = makeLolData();
  deepEqualStruct(LolData.trinketAdvice("bottom", null), {
    trinket: "yellow",
    reasonKey: "draft.trinket.reason.standard",
  });
  deepEqualStruct(LolData.trinketAdvice("bottom", undefined), {
    trinket: "yellow",
    reasonKey: "draft.trinket.reason.standard",
  });
  deepEqualStruct(LolData.trinketAdvice("bottom", { burst: "x" }), {
    trinket: "yellow",
    reasonKey: "draft.trinket.reason.standard",
  });
});

// ---- wardTips -------------------------------------------------------------

test("wardTips: je Rolle 3 statische Tipps ohne Engage", () => {
  const LolData = makeLolData();
  for (const pos of ["top", "jungle", "middle", "bottom", "utility"]) {
    const tips = LolData.wardTips(pos, { engage: 1 });
    assert.equal(tips.length, 3, `${pos} sollte 3 Tipps liefern`);
    assert.ok(tips.every((k) => typeof k === "string" && k.startsWith("draft.ward.")));
  }
});

test("wardTips: Engage ≥ 2 fügt genau EINEN defensiven Tipp hinzu (max 4)", () => {
  const LolData = makeLolData();
  const tips = LolData.wardTips("top", { engage: 2 });
  assert.equal(tips.length, 4);
  assert.equal(tips[tips.length - 1], "draft.ward.engage.defensive");
  // Cap: auch bei sehr hohem Engage nicht mehr als 4.
  assert.equal(LolData.wardTips("bottom", { engage: 9 }).length, 4);
});

test("wardTips: keine Duplikate", () => {
  const LolData = makeLolData();
  const tips = LolData.wardTips("middle", { engage: 3 });
  assert.equal(new Set(tips).size, tips.length);
});

test("wardTips: leere/unbekannte Position → [] (Block aus)", () => {
  const LolData = makeLolData();
  deepEqualStruct(LolData.wardTips("", { engage: 3 }), []);
  deepEqualStruct(LolData.wardTips(null, {}), []);
  deepEqualStruct(LolData.wardTips("unknown-role", { engage: 3 }), []);
});

test("wardTips: null/fehlende enemyTraits → nur die statischen Rollen-Tipps", () => {
  const LolData = makeLolData();
  assert.equal(LolData.wardTips("jungle", null).length, 3);
  assert.equal(LolData.wardTips("jungle", undefined).length, 3);
  assert.equal(LolData.wardTips("jungle", { engage: "x" }).length, 3);
});

test("wardTips: Position case-insensitiv", () => {
  const LolData = makeLolData();
  assert.equal(LolData.wardTips("UTILITY", {}).length, 3);
});

test("canonical MID/ADC/SUPPORT preserve advice and ward locations from LCU aliases", () => {
  const LolData = makeLolData();
  const cases = [
    { role: "MID", alias: "middle", trinket: "yellow", reason: "standard",
      tips: ["draft.ward.middle.sideBushes", "draft.ward.middle.riverEntrances", "draft.ward.middle.roamTracking"] },
    { role: "ADC", alias: "bottom", trinket: "yellow", reason: "standard",
      tips: ["draft.ward.bottom.riverBush", "draft.ward.bottom.triBush", "draft.ward.bottom.dragonSetup"] },
    { role: "SUPPORT", alias: "utility", trinket: "sweeper", reason: "visionControl",
      tips: ["draft.ward.utility.laneBushes", "draft.ward.utility.riverControl", "draft.ward.utility.roamCoverage"] },
  ];
  for (const { role, alias, trinket, reason, tips } of cases) {
    const advice = { trinket, reasonKey: "draft.trinket.reason." + reason };
    // Beide Formen gegen den Rollenvertrag prüfen: null == null wäre kein Beweis.
    deepEqualStruct(LolData.trinketAdvice(role, { burst: 1 }), advice, role);
    deepEqualStruct(LolData.trinketAdvice(alias, { burst: 1 }), advice, alias);
    deepEqualStruct(LolData.wardTips(role, { engage: 1 }), tips, role);
    deepEqualStruct(LolData.wardTips(alias, { engage: 1 }), tips, alias);
    deepEqualStruct(LolData.wardTips(role, { engage: 2 }), [...tips, "draft.ward.engage.defensive"], role);
  }
});

// ---- gamePrediction --------------------------------------------------------

test("gamePrediction: early-stark vs late-stark → endEarly", () => {
  const LolData = makeLolData();
  const p = LolData.gamePrediction(
    { engage: 3, burst: 2, scaling: 0, known: 5 },
    { engage: 0, burst: 1, scaling: 4, known: 5 }
  );
  assert.equal(p.early, 1);
  assert.equal(p.late, -1);
  assert.equal(p.tipKey, "draft.pred.tip.endEarly");
});

test("gamePrediction: besser skalierend, früh schwächer → scaleSafe", () => {
  const LolData = makeLolData();
  const p = LolData.gamePrediction(
    { engage: 0, burst: 0, scaling: 3, known: 5 },
    { engage: 2, burst: 2, scaling: 1, known: 5 }
  );
  assert.equal(p.early, -1);
  assert.equal(p.late, 1);
  assert.equal(p.tipKey, "draft.pred.tip.scaleSafe");
});

test("gamePrediction: einseitiger Vorteil → pressLead / playCareful", () => {
  const LolData = makeLolData();
  const up = LolData.gamePrediction(
    { engage: 2, burst: 1, scaling: 2, known: 5 },
    { engage: 1, burst: 0, scaling: 2, known: 5 }
  );
  assert.equal(up.tipKey, "draft.pred.tip.pressLead");
  const down = LolData.gamePrediction(
    { engage: 0, burst: 0, scaling: 2, known: 5 },
    { engage: 2, burst: 1, scaling: 2, known: 5 }
  );
  assert.equal(down.tipKey, "draft.pred.tip.playCareful");
});

test("gamePrediction: ausgeglichen → even", () => {
  const LolData = makeLolData();
  const p = LolData.gamePrediction(
    { engage: 1, burst: 1, scaling: 2, known: 5 },
    { engage: 2, burst: 0, scaling: 2, known: 5 }
  );
  assert.equal(p.early, 0);
  assert.equal(p.late, 0);
  assert.equal(p.tipKey, "draft.pred.tip.even");
});

test("gamePrediction: ein Team ohne bekannte Champs → null (ausblenden)", () => {
  const LolData = makeLolData();
  assert.equal(LolData.gamePrediction({ engage: 2, known: 0 }, { engage: 1, known: 5 }), null);
  assert.equal(LolData.gamePrediction({ engage: 2, known: 5 }, null), null);
  assert.equal(LolData.gamePrediction(null, null), null);
});
