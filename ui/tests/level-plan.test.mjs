// Unit tests for the pure level-plan logic in ui/shared.js
// (generateLevelPlan / planActionKey / aggregateMatchupAdv).
//
// As in draft-intel.test.mjs, shared.js is a browser global script without
// exports. It runs in a node:vm context with minimal stubs, and LolData is
// handed out of the context.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import test from "node:test";
import assert from "node:assert/strict";
// Non-strict deepEqual: shared.js runs in a node:vm realm, so its objects and
// arrays have foreign prototypes, which makes deepStrictEqual fail.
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

// Realistic 18-level skill order (same shape as fullSkillOrder in dom.js):
// Q first-max at 9, R at 6/11/16, E next, W last.
//  Lvl:  1   2   3   4   5   6   7   8   9  10  11  12  13  14  15  16  17  18
const FIXTURE = ["Q","W","Q","E","Q","R","Q","E","Q","E","R","E","E","W","W","R","W","W"];

test("generateLevelPlan: 18 Einträge mit level 1..18 und erwarteten Feldern", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 1, -1);
  assert.equal(plan.length, 18);
  plan.forEach((e, i) => {
    assert.equal(e.level, i + 1);
    assert.equal(typeof e.spike, "boolean");
    assert.ok([-1, 0, 1].includes(e.advantage));
    assert.equal(typeof e.actionKey, "string");
    assert.ok(e.actionKey.startsWith("draft.plan.action."));
  });
});

test("advantage: 1–8 = earlyAdv, 12–18 = lateAdv", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 1, -1);
  for (let lvl = 1; lvl <= 8; lvl++) assert.equal(plan[lvl - 1].advantage, 1);
  for (let lvl = 12; lvl <= 18; lvl++) assert.equal(plan[lvl - 1].advantage, -1);
});

test("advantage-Übergang 9–11: 0, wenn Phasen uneinig", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 1, -1);
  for (let lvl = 9; lvl <= 11; lvl++) assert.equal(plan[lvl - 1].advantage, 0);
});

test("advantage-Übergang 9–11: übernimmt Wert, wenn beide Phasen einig", () => {
  const LolData = makeLolData();
  const same = LolData.generateLevelPlan(FIXTURE, 1, 1);
  for (let lvl = 9; lvl <= 11; lvl++) assert.equal(same[lvl - 1].advantage, 1);
  const sameNeg = LolData.generateLevelPlan(FIXTURE, -1, -1);
  for (let lvl = 9; lvl <= 11; lvl++) assert.equal(sameNeg[lvl - 1].advantage, -1);
});

test("advantage-Übergang 9–11: 0, wenn eine Phase neutral ist", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 1, 0);
  for (let lvl = 9; lvl <= 11; lvl++) assert.equal(plan[lvl - 1].advantage, 0);
});

test("advantage: nicht-±1-Eingaben werden auf ihr Vorzeichen reduziert", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 5, -3);
  assert.equal(plan[0].advantage, 1);
  assert.equal(plan[17].advantage, -1);
});

test("spike: Ult-Level 6/11/16 + erstes Skill-Max (9) aus der Fixture", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 0, 0);
  const spikeLevels = plan.filter((e) => e.spike).map((e) => e.level);
  deepEqualStruct(spikeLevels, [6, 9, 11, 16]);
});

test("spike: Ult-Level nur markiert, wenn dort wirklich R liegt", () => {
  const LolData = makeLolData();
  // Remove R at level 16 (replaced by W), so 16 is no longer a spike.
  const noR16 = FIXTURE.slice();
  noR16[15] = "W";
  const plan = LolData.generateLevelPlan(noR16, 0, 0);
  assert.equal(plan[15].spike, false);
  assert.equal(plan[5].spike, true); // Level 6 stays a spike (R is there)
});

test("actionKey: phasen-generische Zuordnung nach Vorteil und Spike", () => {
  const LolData = makeLolData();
  const plan = LolData.generateLevelPlan(FIXTURE, 1, -1);
  // Early, advantage +1 (level 1, no spike)
  assert.equal(plan[0].actionKey, "draft.plan.action.earlyAggro");
  // Spike on ult level 6 gives spikeUlt, which overrides the phase rule.
  assert.equal(plan[5].actionKey, "draft.plan.action.spikeUlt");
  // Spike on skill-max level 9 gives spikePower.
  assert.equal(plan[8].actionKey, "draft.plan.action.spikePower");
  // Level 10 transition (no spike, phases disagree so 0) gives midRotate.
  assert.equal(plan[9].actionKey, "draft.plan.action.midRotate");
  // Late, advantage -1 (level 12) gives lateDefensive.
  assert.equal(plan[11].actionKey, "draft.plan.action.lateDefensive");
});

test("actionKey: earlySafe/earlyFarm und lateGroup je nach Vorteil", () => {
  const LolData = makeLolData();
  const behind = LolData.generateLevelPlan(FIXTURE, -1, 1);
  assert.equal(behind[0].actionKey, "draft.plan.action.earlySafe"); // early, -1
  assert.equal(behind[11].actionKey, "draft.plan.action.lateGroup"); // late, +1
  const even = LolData.generateLevelPlan(FIXTURE, 0, 0);
  assert.equal(even[0].actionKey, "draft.plan.action.earlyFarm"); // early, 0
  assert.equal(even[11].actionKey, "draft.plan.action.lateGroup"); // late, 0 gives group
});

test("generateLevelPlan: null bei fehlender/unbrauchbarer Skill-Order", () => {
  const LolData = makeLolData();
  assert.equal(LolData.generateLevelPlan(null, 1, 1), null);
  assert.equal(LolData.generateLevelPlan(undefined, 1, 1), null);
  assert.equal(LolData.generateLevelPlan([], 1, 1), null);
  assert.equal(LolData.generateLevelPlan(FIXTURE.slice(0, 10), 1, 1), null); // too short
  assert.equal(LolData.generateLevelPlan("QWERQWER", 1, 1), null); // not an array
  const garbage = FIXTURE.slice();
  garbage[3] = "X"; // invalid key
  assert.equal(LolData.generateLevelPlan(garbage, 1, 1), null);
});

test("aggregateMatchupAdv: Vorzeichen des Mittelwerts je Phase", () => {
  const LolData = makeLolData();
  const agg = LolData.aggregateMatchupAdv([
    { early: 1, late: -1 },
    { early: 1, late: -1 },
    { early: -1, late: 0 },
  ]);
  deepEqualStruct(agg, { earlyAdv: 1, lateAdv: -1 });
});

test("aggregateMatchupAdv: leer/ungültig → 0/0", () => {
  const LolData = makeLolData();
  deepEqualStruct(LolData.aggregateMatchupAdv([]), { earlyAdv: 0, lateAdv: 0 });
  deepEqualStruct(LolData.aggregateMatchupAdv(null), { earlyAdv: 0, lateAdv: 0 });
  // Sum exactly 0 is neutral
  deepEqualStruct(
    LolData.aggregateMatchupAdv([{ early: 1, late: 1 }, { early: -1, late: -1 }]),
    { earlyAdv: 0, lateAdv: 0 }
  );
});
