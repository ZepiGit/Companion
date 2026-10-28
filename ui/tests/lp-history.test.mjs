// Unit tests for seedRankHistoryFromRanked from ui/profile-view.js.
//
// profile-view.js is a browser global script without exports. It is run unmodified in a jsdom window (its top level
// touches document and __TAURI__), and the real function is read from that global scope.
//
// Contract: the current LCU rank (ranked.solo / ranked.flex) is merged into the snapshot series without inventing LP
// (no win-loss estimate).

import { readFileSync } from "node:fs";
import vm from "node:vm";
import { JSDOM } from "jsdom";
import test from "node:test";
import assert from "node:assert/strict";

const dom = new JSDOM("<!doctype html><html><body></body></html>", { runScripts: "outside-only" });
dom.window.__TAURI__ = { event: { listen: async () => () => {} } };
const context = dom.getInternalVMContext();
vm.runInContext(readFileSync(new URL("../profile-view.js", import.meta.url), "utf8"), context, { filename: "profile-view.js" });
const seedInWindow = vm.runInContext("seedRankHistoryFromRanked", context);
// The result comes from the jsdom realm; structuredClone brings it into this realm so deepStrictEqual can compare it.
const seedRankHistoryFromRanked = (...args) => structuredClone(seedInWindow(...args));
test.after(() => dom.window.close());

const POINT = { tier: "EMERALD", division: "II", lp: 41, wins: 120, losses: 110 };

test("leere Historie + ranked.solo mit tier+lp → genau ein Punkt", () => {
  const out = seedRankHistoryFromRanked({ solo: [], flex: [] }, { solo: POINT });
  assert.equal(out.solo.length, 1);
  assert.equal(out.flex.length, 0);
  const p = out.solo[0];
  assert.equal(p.tier, "EMERALD");
  assert.equal(p.division, "II");
  assert.equal(p.lp, 41);
  assert.equal(p.wins, 120);
  assert.equal(p.losses, 110);
  assert.ok(Number.isInteger(p.capturedAt) && p.capturedAt > 0, "capturedAt ist Unix-Sekunden-Timestamp");
});

test("null/fehlende Historie wird zu leeren Arrays normalisiert", () => {
  const out = seedRankHistoryFromRanked(null, { solo: POINT });
  assert.deepStrictEqual(Object.keys(out).sort(), ["flex", "solo"]);
  assert.equal(out.solo.length, 1);
  assert.equal(out.flex.length, 0);
});

test("letzter Snapshot identisch (tier, division, lp) → kein zweiter Punkt", () => {
  const history = { solo: [{ ...POINT, capturedAt: 1000 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: { ...POINT } });
  assert.equal(out.solo.length, 1, "kein Duplikat bei identischem Stand");
  assert.equal(out.solo[0].capturedAt, 1000, "bestehender Punkt bleibt unangetastet");
});

test("LP-Änderung trotz gleichem Tier/Division → neuer Punkt", () => {
  const history = { solo: [{ ...POINT, capturedAt: 1000 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: { ...POINT, lp: 63 } });
  assert.equal(out.solo.length, 2);
  assert.equal(out.solo[1].lp, 63);
});

test("Tier-/Divisions-Wechsel bei gleicher LP → neuer Punkt", () => {
  const history = { solo: [{ ...POINT, capturedAt: 1000 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: { ...POINT, tier: "DIAMOND", division: "IV" } });
  assert.equal(out.solo.length, 2);
  assert.equal(out.solo[1].tier, "DIAMOND");
  assert.equal(out.solo[1].division, "IV");
});

test("flex bleibt unberührt, wenn nur solo geseedet wird", () => {
  const flexPoint = { tier: "PLATINUM", division: "III", lp: 12, capturedAt: 900 };
  const history = { solo: [], flex: [flexPoint] };
  const out = seedRankHistoryFromRanked(history, { solo: POINT });
  assert.equal(out.solo.length, 1);
  assert.deepStrictEqual(out.flex, [flexPoint], "flex-Reihe 1:1 übernommen, nichts ergänzt");
});

test("beide Queues mit unterschiedlichem Stand → je ein neuer Punkt", () => {
  const out = seedRankHistoryFromRanked({ solo: [], flex: [] }, {
    solo: POINT,
    flex: { tier: "GOLD", division: "I", lp: 77, wins: 40, losses: 44 },
  });
  assert.equal(out.solo.length, 1);
  assert.equal(out.flex.length, 1);
  assert.equal(out.flex[0].tier, "GOLD");
  assert.equal(out.flex[0].lp, 77);
});

test("ranked fehlt komplett → Historie unverändert", () => {
  const history = { solo: [{ ...POINT, capturedAt: 500 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, null);
  assert.deepStrictEqual(out.solo, history.solo);
  assert.deepStrictEqual(out.flex, []);
});

test("ranked-Eintrag ohne tier → Historie unverändert", () => {
  const history = { solo: [{ ...POINT, capturedAt: 500 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: { lp: 41, wins: 1, losses: 1 } });
  assert.deepStrictEqual(out.solo, history.solo);
});

test("ranked-Eintrag null / kein Objekt → Queue übersprungen", () => {
  const history = { solo: [], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: null, flex: "kaputt" });
  assert.deepStrictEqual(out, { solo: [], flex: [] });
});

test("LP wird 1:1 übernommen, nie geschätzt (auch bei wins/losses)", () => {
  const out = seedRankHistoryFromRanked({ solo: [], flex: [] }, {
    solo: { tier: "SILVER", division: "IV", lp: 0, wins: 300, losses: 290 },
  });
  assert.equal(out.solo[0].lp, 0, "echte 0-LP bleiben 0 — keine Win-Loss-Ableitung");
});

test("fehlende LP im LCU-Rang → Punkt ohne LP, nichts Erfundenes", () => {
  const out = seedRankHistoryFromRanked({ solo: [], flex: [] }, {
    solo: { tier: "IRON", division: "I", wins: 3, losses: 5 },
  });
  assert.equal(out.solo.length, 1);
  assert.equal(out.solo[0].lp, undefined, "kein LP-Feld erfunden");
  assert.equal(out.solo[0].tier, "IRON");
});

test("Eingangs-Historie wird nicht mutiert (slice-Kopien)", () => {
  const soloPoint = { ...POINT, capturedAt: 100 };
  const history = { solo: [soloPoint], flex: [] };
  seedRankHistoryFromRanked(history, { solo: { ...POINT, lp: 99 } });
  assert.equal(history.solo.length, 1, "Original-Array unverändert");
  assert.equal(history.solo[0], soloPoint);
});
