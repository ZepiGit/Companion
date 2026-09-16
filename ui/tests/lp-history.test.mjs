// Unit tests für seedRankHistoryFromRanked aus ui/profile-view.js.
//
// profile-view.js ist ein Browser-Global-Skript mit DOM-Abhängigkeiten und
// ohne exports. Die Funktion ist reine Logik (einziger Globalzugriff: Date)
// und wird hier 1:1 als getestetes Duplikat geführt — Quelle:
// ui/profile-view.js, function seedRankHistoryFromRanked.
//
// Contract: aktueller LCU-Rang (ranked.solo / ranked.flex) wird in die
// Snapshot-Reihe gemischt, OHNE LP zu erfinden (keine Win-Loss-Schätzung).

import test from "node:test";
import assert from "node:assert/strict";

// ---- 1:1-Kopie aus ui/profile-view.js ---------------------------------------
// Aktuellen LCU-Rang in die Snapshot-Reihe mischen, ohne LP zu erfinden.
// Fehlt die Historie komplett, ist der Jetzt-Stand trotzdem sichtbar.
function seedRankHistoryFromRanked(history, ranked) {
  const out = {
    solo: Array.isArray(history?.solo) ? history.solo.slice() : [],
    flex: Array.isArray(history?.flex) ? history.flex.slice() : [],
  };
  if (!ranked || typeof ranked !== "object") return out;
  for (const key of ["solo", "flex"]) {
    const cur = ranked[key];
    if (!cur || typeof cur !== "object" || !cur.tier) continue;
    const last = out[key][out[key].length - 1];
    const same = last
      && last.tier === cur.tier
      && last.division === cur.division
      && Number(last.lp) === Number(cur.lp);
    if (same) continue;
    out[key].push({
      tier: cur.tier,
      division: cur.division,
      lp: cur.lp,
      wins: cur.wins,
      losses: cur.losses,
      capturedAt: Math.floor(Date.now() / 1000),
    });
  }
  return out;
}
// ---- Ende der Kopie -----------------------------------------------------------

const POINT = { tier: "EMERALD", division: "II", lp: 41, wins: 120, losses: 110 };

// ---- Seeding aus leerer Historie --------------------------------------------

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
  assert.deepEqual(Object.keys(out).sort(), ["flex", "solo"]);
  assert.equal(out.solo.length, 1);
  assert.equal(out.flex.length, 0);
});

// ---- Dedupe: identischer letzter Snapshot -----------------------------------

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

// ---- Queues sind unabhängig --------------------------------------------------

test("flex bleibt unberührt, wenn nur solo geseedet wird", () => {
  const flexPoint = { tier: "PLATINUM", division: "III", lp: 12, capturedAt: 900 };
  const history = { solo: [], flex: [flexPoint] };
  const out = seedRankHistoryFromRanked(history, { solo: POINT });
  assert.equal(out.solo.length, 1);
  assert.deepEqual(out.flex, [flexPoint], "flex-Reihe 1:1 übernommen, nichts ergänzt");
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

// ---- Defensiv: ranked fehlt/unvollständig ------------------------------------

test("ranked fehlt komplett → Historie unverändert", () => {
  const history = { solo: [{ ...POINT, capturedAt: 500 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, null);
  assert.deepEqual(out.solo, history.solo);
  assert.deepEqual(out.flex, []);
});

test("ranked-Eintrag ohne tier → Historie unverändert", () => {
  const history = { solo: [{ ...POINT, capturedAt: 500 }], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: { lp: 41, wins: 1, losses: 1 } });
  assert.deepEqual(out.solo, history.solo);
});

test("ranked-Eintrag null / kein Objekt → Queue übersprungen", () => {
  const history = { solo: [], flex: [] };
  const out = seedRankHistoryFromRanked(history, { solo: null, flex: "kaputt" });
  assert.deepEqual(out, { solo: [], flex: [] });
});

// ---- Niemals LP erfinden ------------------------------------------------------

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

// ---- Keine Mutation des Inputs -------------------------------------------------

test("Eingangs-Historie wird nicht mutiert (slice-Kopien)", () => {
  const soloPoint = { ...POINT, capturedAt: 100 };
  const history = { solo: [soloPoint], flex: [] };
  seedRankHistoryFromRanked(history, { solo: { ...POINT, lp: 99 } });
  assert.equal(history.solo.length, 1, "Original-Array unverändert");
  assert.equal(history.solo[0], soloPoint);
});
