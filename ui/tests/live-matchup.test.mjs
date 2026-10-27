// Unit tests for the pure functions in ui/live-matchup.js.
// live-matchup.js is a browser global script (not a module, see storage.js). It declares
// `const LiveMatchup = (() => { … })()` at top level. The functions under test (resolve, key)
// are pure (no DOM, no LolData), and they are loaded through the global `LiveMatchup`
// binding via vm.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import test from "node:test";
import assert from "node:assert/strict";
import { deepEqual as deepEqualStruct } from "node:assert";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "live-matchup.js"), "utf8");

function loadMatchup() {
  // LiveMatchup is a top-level const, so it lands in the lexical environment, not on
  // globalThis. Expose it explicitly so the test can reach it (same pattern as compare.test.mjs).
  const sandbox = { console };
  vm.createContext(sandbox);
  vm.runInContext(SRC + "\nglobalThis.__LiveMatchup = LiveMatchup;", sandbox);
  return sandbox.__LiveMatchup;
}

// Name-to-id resolver over a name→id map (stands in for LolData.champId).
const resolveById = (map) => (name) => (Object.prototype.hasOwnProperty.call(map, name) ? map[name] : null);

test("resolve: kein laufendes Spiel → null", () => {
  const { resolve } = loadMatchup();
  assert.equal(resolve({ inGame: false }, resolveById({})), null);
  assert.equal(resolve(null, resolveById({})), null);
});

test("resolve: eigener Champion nicht auflösbar → null", () => {
  const { resolve } = loadMatchup();
  const live = { inGame: true, champion: "Unknown", team: "ORDER", position: "TOP", players: [] };
  assert.equal(resolve(live, resolveById({})), null);
});

test("resolve: Solo-Lane → genau ein Lane-Gegner", () => {
  const { resolve } = loadMatchup();
  const live = {
    inGame: true, champion: "Renekton", team: "ORDER", position: "TOP",
    players: [
      { champion: "Renekton", team: "ORDER", position: "TOP" },
      { champion: "Darius", team: "CHAOS", position: "TOP" },
      { champion: "Ahri", team: "CHAOS", position: "MID" },
    ],
  };
  const map = { Renekton: 58, Darius: 122, Ahri: 103 };
  const m = resolve(live, resolveById(map));
  assert.equal(m.ownId, 58);
  assert.equal(m.role, "TOP");
  assert.equal(m.hasLane, true);
  deepEqualStruct(m.allies.map((a) => a.id), [58]);
  deepEqualStruct(m.opponents.map((o) => o.id), [122]);
});

test("resolve: Bot-Duo → ADC + Support als Partner, beide gegnerischen Bot-Champs als Gegner", () => {
  const { resolve } = loadMatchup();
  const live = {
    inGame: true, champion: "Jinx", team: "ORDER", position: "ADC",
    players: [
      { champion: "Jinx", team: "ORDER", position: "ADC" },
      { champion: "Braum", team: "ORDER", position: "SUPPORT" },
      { champion: "Caitlyn", team: "CHAOS", position: "ADC" },
      { champion: "Lulu", team: "CHAOS", position: "SUPPORT" },
      { champion: "Ahri", team: "CHAOS", position: "MID" },
    ],
  };
  const map = { Jinx: 222, Braum: 201, Caitlyn: 51, Lulu: 117, Ahri: 103 };
  const m = resolve(live, resolveById(map));
  deepEqualStruct(m, {
    ownId: 222, role: "ADC", hasLane: true,
    allies: [{ id: 222, role: "ADC" }, { id: 201, role: "SUPPORT" }],
    opponents: [{ id: 51, role: "" }, { id: 117, role: "" }],
  });
});

test("resolve: Support-Perspektive im Bot-Duo erkennt ADC-Partner korrekt", () => {
  const { resolve } = loadMatchup();
  const live = {
    inGame: true, champion: "Braum", team: "ORDER", position: "SUPPORT",
    players: [
      { champion: "Jinx", team: "ORDER", position: "ADC" },
      { champion: "Braum", team: "ORDER", position: "SUPPORT" },
      { champion: "Caitlyn", team: "CHAOS", position: "ADC" },
      { champion: "Lulu", team: "CHAOS", position: "SUPPORT" },
    ],
  };
  const map = { Jinx: 222, Braum: 201, Caitlyn: 51, Lulu: 117 };
  const m = resolve(live, resolveById(map));
  assert.equal(m.role, "SUPPORT");
  deepEqualStruct(m.allies.map((a) => a.id), [201, 222]);
  deepEqualStruct(m.opponents.map((o) => o.id).sort((x, y) => x - y), [51, 117]);
});

test("resolve: keine Position (ARAM/Arena) → gesamtes gegnerisches Team als Auswahl", () => {
  const { resolve } = loadMatchup();
  const live = {
    inGame: true, champion: "Jinx", team: "ORDER", position: "",
    players: [
      { champion: "Jinx", team: "ORDER" },
      { champion: "Ahri", team: "CHAOS" },
      { champion: "Darius", team: "CHAOS" },
    ],
  };
  const map = { Jinx: 222, Ahri: 103, Darius: 122 };
  const m = resolve(live, resolveById(map));
  assert.equal(m.hasLane, false);
  assert.equal(m.role, "");
  deepEqualStruct(m.opponents.map((o) => o.id).sort((x, y) => x - y), [103, 122]);
});

test("resolve: Solo-Lane ohne gegnerischen Match → leerer opponents-Array (hasLane true)", () => {
  const { resolve } = loadMatchup();
  const live = {
    inGame: true, champion: "Renekton", team: "ORDER", position: "TOP",
    players: [{ champion: "Renekton", team: "ORDER", position: "TOP" }],
  };
  const m = resolve(live, resolveById({ Renekton: 58 }));
  assert.equal(m.hasLane, true);
  deepEqualStruct(m.opponents, []);
});

test("resolve: unbekannte gegnerische Champions werden übersprungen", () => {
  const { resolve } = loadMatchup();
  const live = {
    inGame: true, champion: "Jinx", team: "ORDER", position: "",
    players: [
      { champion: "Jinx", team: "ORDER" },
      { champion: "UnknownEnemy", team: "CHAOS" },
      { champion: "Ahri", team: "CHAOS" },
    ],
  };
  const m = resolve(live, resolveById({ Jinx: 222, Ahri: 103 }));
  deepEqualStruct(m.opponents.map((o) => o.id), [103]);
});

test("key: null → null", () => {
  const { key } = loadMatchup();
  assert.equal(key(null), null);
});

test("key: stabiler Schlüssel, unabhängig von der Reihenfolge der Gegner/Verbündeten", () => {
  const { key } = loadMatchup();
  const m1 = { ownId: 1, hasLane: true, allies: [{ id: 1 }, { id: 2 }], opponents: [{ id: 3 }, { id: 4 }] };
  const m2 = { ownId: 1, hasLane: true, allies: [{ id: 2 }, { id: 1 }], opponents: [{ id: 4 }, { id: 3 }] };
  assert.equal(key(m1), key(m2));
});

test("key: wechselt bei neuem eigenen Pick oder anderem hasLane", () => {
  const { key } = loadMatchup();
  const base = { ownId: 1, hasLane: true, allies: [{ id: 1 }], opponents: [{ id: 2 }] };
  assert.notEqual(key({ ...base, ownId: 5 }), key(base));
  assert.notEqual(key({ ...base, hasLane: false }), key(base));
});
