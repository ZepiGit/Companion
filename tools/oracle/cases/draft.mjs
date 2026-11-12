// Golden cases for the `draft` module of companion-core: the draft, lane and
// matchup helpers of ui/shared.js (deriveBotDuo, scopeMatchups,
// matchupWinRates, laneOpponents, the draft-intel block normalizeDraftIntel /
// draftTrait* / trinketAdvice / wardTips / generateLevelPlan / gamePrediction)
// and the pure part of ui/live-matchup.js (resolve, key).
//
// Every case of ui/tests/draft-intel.test.mjs (36), level-plan.test.mjs (13)
// and live-matchup.test.mjs (11) is replayed with the same inputs; a test that
// loops over several inputs becomes one case per input. The id carries the
// 1-based position of the test in its file (draft-intel-07, level-plan-04,
// live-matchup-10) plus a letter where one test turned into several cases, so
// tests/draft.rs can check that all 60 are present. The cases that follow the
// ported tests ("extra-*") pin what the JS tests never touched: the lane
// helpers of shared.test.mjs and the loose-typing paths of the backend JSON
// (numeric strings, null entries, wrong-lane items).
//
// Where a ported test passed `undefined`, the case passes `undefined` too, so
// the JS runs the real path. JSON.stringify records it as null in the golden
// file; for every function below `undefined` and `null` are the same input
// (`!x`, `x?.y`, `String(x || "")`, Number(...) || 0), so the Rust test reads
// null and still reproduces the result.
//
// Loading: shared.js and live-matchup.js are const-global scripts that run
// nothing at load time and touch no `window` or `document` there (renderBanner
// and the I18N/LolData lookups sit inside functions the oracle never calls),
// so the shared loadUi() sandbox is enough — unlike profile-view.js or
// minimap-geometry.js, no private sandbox with window stubs is needed.
//
// LiveMatchup.resolve takes a function (name -> id). Case args must be JSON,
// so resolve is recorded through `Date.__liveMatchupResolve(live, idsByName)`,
// a host-side bridge on FixedDate that runs the real resolve (live-matchup.js
// in a private context, see below) with the same resolver the JS test builds
// (a hasOwnProperty lookup over a name -> id map). tests/draft.rs rebuilds
// that resolver from the recorded map.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");

// The bridge is a host function, so it cannot see the const globals of the
// runner's context. It loads the real live-matchup.js into a private context
// exactly like ui/tests/live-matchup.test.mjs (`{ console }` is all it needs)
// and hands the const global out through globalThis.
const liveMatchupSandbox = { console };
vm.createContext(liveMatchupSandbox);
vm.runInContext(
  readFileSync(join(UI_DIR, "live-matchup.js"), "utf8") + "\nglobalThis.__LiveMatchup = LiveMatchup;",
  liveMatchupSandbox,
  { filename: "ui/live-matchup.js" },
);

FixedDate.__liveMatchupResolve = (live, idsByName) =>
  liveMatchupSandbox.__LiveMatchup.resolve(live, (name) =>
    Object.prototype.hasOwnProperty.call(idsByName, name) ? idsByName[name] : null,
  );

// Realistic 18-level skill order (same shape as FIXTURE in level-plan.test.mjs):
// Q first-max at 9, R at 6/11/16, E next, W last.
const FIXTURE = ["Q", "W", "Q", "E", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W"];

const noR16 = FIXTURE.slice();
noR16[15] = "W";
const garbage = FIXTURE.slice();
garbage[3] = "X";

// One bot-lane duo plus a mid laner, reused by the lane and resolve cases.
const duoLive = (champion, position) => ({
  inGame: true,
  champion,
  team: "ORDER",
  position,
  players: [
    { champion: "Jinx", team: "ORDER", position: "ADC" },
    { champion: "Braum", team: "ORDER", position: "SUPPORT" },
    { champion: "Caitlyn", team: "CHAOS", position: "ADC" },
    { champion: "Lulu", team: "CHAOS", position: "SUPPORT" },
    { champion: "Ahri", team: "CHAOS", position: "MID" },
  ],
});
const botIds = { Jinx: 222, Braum: 201, Caitlyn: 51, Lulu: 117, Ahri: 103 };

const shared = (fn) => `LolData.${fn}`;

export default {
  module: "draft",
  scripts: ["shared.js", "live-matchup.js"],
  cases: [
    // ---- draft-intel.test.mjs (36) ----------------------------------------
    { id: "draft-intel-01", fn: shared("draftTraitRows"), args: [{ engage: 2, frontline: 1, peel: 1, scaling: 3, burst: 2 }] },
    { id: "draft-intel-02", fn: shared("draftTraitRows"), args: [{ engage: 2 }] },
    { id: "draft-intel-03", fn: shared("draftTraitRows"), args: [{ engage: "x", burst: null }] },
    { id: "draft-intel-04a", fn: shared("draftTraitRows"), args: [null] },
    { id: "draft-intel-04b", fn: shared("draftTraitRows"), args: [undefined] },
    { id: "draft-intel-04c", fn: shared("draftTraitRows"), args: ["nope"] },
    { id: "draft-intel-05a", fn: shared("draftTeamKnown"), args: [{ known: 5 }] },
    { id: "draft-intel-05b", fn: shared("draftTeamKnown"), args: [null] },
    { id: "draft-intel-05c", fn: shared("draftTeamKnown"), args: [{}] },
    { id: "draft-intel-05d", fn: shared("draftTeamUnknown"), args: [{ unknown: 2 }] },
    { id: "draft-intel-05e", fn: shared("draftTeamUnknown"), args: [undefined] },
    { id: "draft-intel-06a", fn: shared("matchupVerdictClass"), args: ["FAVORED"] },
    { id: "draft-intel-06b", fn: shared("matchupVerdictClass"), args: ["UNFAVORED"] },
    { id: "draft-intel-06c", fn: shared("matchupVerdictClass"), args: ["EVEN"] },
    { id: "draft-intel-07a", fn: shared("matchupVerdictClass"), args: ["HUH"] },
    { id: "draft-intel-07b", fn: shared("matchupVerdictClass"), args: [undefined] },
    {
      id: "draft-intel-08",
      fn: shared("normalizeDraftIntel"),
      args: [{
        heuristic: true,
        ally: { engage: 2, known: 5, unknown: 0 },
        enemy: { engage: 1, known: 5, unknown: 0 },
        matchups: [{ championId: 238, name: "Zed", verdict: "FAVORED", early: 1, late: -1 }],
      }],
    },
    {
      id: "draft-intel-09",
      fn: shared("normalizeDraftIntel"),
      args: [{
        heuristic: true,
        ally: { known: 3, physical: 3, magic: 0 },
        enemy: { known: 1 },
        matchups: [],
        warnings: ["comp.noAp", "", 12, "comp.noFrontline"],
      }],
    },
    { id: "draft-intel-10a", fn: shared("normalizeDraftIntel"), args: [null] },
    { id: "draft-intel-10b", fn: shared("normalizeDraftIntel"), args: [undefined] },
    { id: "draft-intel-10c", fn: shared("normalizeDraftIntel"), args: ["nope"] },
    {
      id: "draft-intel-11",
      fn: shared("normalizeDraftIntel"),
      args: [{ heuristic: true, ally: { known: 0, unknown: 0 }, enemy: { known: 0, unknown: 0 }, matchups: [] }],
    },
    {
      id: "draft-intel-12",
      fn: shared("normalizeDraftIntel"),
      args: [{ ally: { engage: 1, known: 3 }, enemy: { known: 0 }, matchups: [] }],
    },
    {
      id: "draft-intel-13",
      fn: shared("normalizeDraftIntel"),
      args: [{
        ally: { known: 0 },
        enemy: { known: 0 },
        matchups: [{ championId: 238, name: "Zed", verdict: "EVEN", early: 0, late: 0 }],
      }],
    },
    {
      id: "draft-intel-14",
      fn: shared("normalizeDraftIntel"),
      args: [{
        ally: { known: 5 },
        enemy: { known: 5 },
        matchups: [
          { championId: 238, name: "Zed", verdict: "FAVORED" },
          { name: "NoId", verdict: "EVEN" },
          { championId: 99, name: "NoVerdict" },
          null,
        ],
      }],
    },
    { id: "draft-intel-15", fn: shared("normalizeDraftIntel"), args: [{ ally: { known: 4 }, enemy: { known: 4 } }] },
    {
      id: "draft-intel-16",
      fn: shared("normalizeDraftIntel"),
      args: [{ matchups: [{ championId: 1, name: "A", verdict: "UNFAVORED" }] }],
    },
    { id: "draft-intel-17", fn: shared("trinketAdvice"), args: ["utility", {}] },
    { id: "draft-intel-18", fn: shared("trinketAdvice"), args: ["jungle", {}] },
    { id: "draft-intel-19a", fn: shared("trinketAdvice"), args: ["top", { burst: 1 }] },
    { id: "draft-intel-19b", fn: shared("trinketAdvice"), args: ["middle", { burst: 1 }] },
    { id: "draft-intel-19c", fn: shared("trinketAdvice"), args: ["bottom", { burst: 1 }] },
    { id: "draft-intel-20a", fn: shared("trinketAdvice"), args: ["middle", { burst: 2 }] },
    { id: "draft-intel-20b", fn: shared("trinketAdvice"), args: ["top", { burst: 3 }] },
    { id: "draft-intel-21a", fn: shared("trinketAdvice"), args: ["utility", { burst: 5 }] },
    { id: "draft-intel-21b", fn: shared("trinketAdvice"), args: ["jungle", { burst: 5 }] },
    { id: "draft-intel-22a", fn: shared("trinketAdvice"), args: ["", {}] },
    { id: "draft-intel-22b", fn: shared("trinketAdvice"), args: [null, {}] },
    { id: "draft-intel-22c", fn: shared("trinketAdvice"), args: [undefined, {}] },
    { id: "draft-intel-22d", fn: shared("trinketAdvice"), args: ["unknown-role", {}] },
    { id: "draft-intel-23a", fn: shared("trinketAdvice"), args: ["UTILITY", {}] },
    { id: "draft-intel-23b", fn: shared("trinketAdvice"), args: ["Middle", { burst: 2 }] },
    { id: "draft-intel-24a", fn: shared("trinketAdvice"), args: ["bottom", null] },
    { id: "draft-intel-24b", fn: shared("trinketAdvice"), args: ["bottom", undefined] },
    { id: "draft-intel-24c", fn: shared("trinketAdvice"), args: ["bottom", { burst: "x" }] },
    ...["top", "jungle", "middle", "bottom", "utility"].map((pos, i) => ({
      id: `draft-intel-25${"abcde"[i]}`,
      fn: shared("wardTips"),
      args: [pos, { engage: 1 }],
    })),
    { id: "draft-intel-26a", fn: shared("wardTips"), args: ["top", { engage: 2 }] },
    { id: "draft-intel-26b", fn: shared("wardTips"), args: ["bottom", { engage: 9 }] },
    { id: "draft-intel-27", fn: shared("wardTips"), args: ["middle", { engage: 3 }] },
    { id: "draft-intel-28a", fn: shared("wardTips"), args: ["", { engage: 3 }] },
    { id: "draft-intel-28b", fn: shared("wardTips"), args: [null, {}] },
    { id: "draft-intel-28c", fn: shared("wardTips"), args: ["unknown-role", { engage: 3 }] },
    { id: "draft-intel-29a", fn: shared("wardTips"), args: ["jungle", null] },
    { id: "draft-intel-29b", fn: shared("wardTips"), args: ["jungle", undefined] },
    { id: "draft-intel-29c", fn: shared("wardTips"), args: ["jungle", { engage: "x" }] },
    { id: "draft-intel-30", fn: shared("wardTips"), args: ["UTILITY", {}] },
    // The canonical-role test: every role and its LCU alias, through all four
    // call shapes of the test (trinket twice, tips at engage 1 and 2).
    ...[["MID", "middle"], ["ADC", "bottom"], ["SUPPORT", "utility"]].flatMap(([role, alias]) => [
      { id: `draft-intel-31-${role}-trinket`, fn: shared("trinketAdvice"), args: [role, { burst: 1 }] },
      { id: `draft-intel-31-${role}-trinket-alias`, fn: shared("trinketAdvice"), args: [alias, { burst: 1 }] },
      { id: `draft-intel-31-${role}-tips`, fn: shared("wardTips"), args: [role, { engage: 1 }] },
      { id: `draft-intel-31-${role}-tips-alias`, fn: shared("wardTips"), args: [alias, { engage: 1 }] },
      { id: `draft-intel-31-${role}-tips-engage`, fn: shared("wardTips"), args: [role, { engage: 2 }] },
    ]),
    {
      id: "draft-intel-32",
      fn: shared("gamePrediction"),
      args: [{ engage: 3, burst: 2, scaling: 0, known: 5 }, { engage: 0, burst: 1, scaling: 4, known: 5 }],
    },
    {
      id: "draft-intel-33",
      fn: shared("gamePrediction"),
      args: [{ engage: 0, burst: 0, scaling: 3, known: 5 }, { engage: 2, burst: 2, scaling: 1, known: 5 }],
    },
    {
      id: "draft-intel-34a",
      fn: shared("gamePrediction"),
      args: [{ engage: 2, burst: 1, scaling: 2, known: 5 }, { engage: 1, burst: 0, scaling: 2, known: 5 }],
    },
    {
      id: "draft-intel-34b",
      fn: shared("gamePrediction"),
      args: [{ engage: 0, burst: 0, scaling: 2, known: 5 }, { engage: 2, burst: 1, scaling: 2, known: 5 }],
    },
    {
      id: "draft-intel-35",
      fn: shared("gamePrediction"),
      args: [{ engage: 1, burst: 1, scaling: 2, known: 5 }, { engage: 2, burst: 0, scaling: 2, known: 5 }],
    },
    { id: "draft-intel-36a", fn: shared("gamePrediction"), args: [{ engage: 2, known: 0 }, { engage: 1, known: 5 }] },
    { id: "draft-intel-36b", fn: shared("gamePrediction"), args: [{ engage: 2, known: 5 }, null] },
    { id: "draft-intel-36c", fn: shared("gamePrediction"), args: [null, null] },

    // ---- level-plan.test.mjs (13) -----------------------------------------
    { id: "level-plan-01", fn: shared("generateLevelPlan"), args: [FIXTURE, 1, -1] },
    { id: "level-plan-02", fn: shared("generateLevelPlan"), args: [FIXTURE, 1, -1] },
    { id: "level-plan-03", fn: shared("generateLevelPlan"), args: [FIXTURE, 1, -1] },
    { id: "level-plan-04a", fn: shared("generateLevelPlan"), args: [FIXTURE, 1, 1] },
    { id: "level-plan-04b", fn: shared("generateLevelPlan"), args: [FIXTURE, -1, -1] },
    { id: "level-plan-05", fn: shared("generateLevelPlan"), args: [FIXTURE, 1, 0] },
    { id: "level-plan-06", fn: shared("generateLevelPlan"), args: [FIXTURE, 5, -3] },
    { id: "level-plan-07", fn: shared("generateLevelPlan"), args: [FIXTURE, 0, 0] },
    { id: "level-plan-08", fn: shared("generateLevelPlan"), args: [noR16, 0, 0] },
    { id: "level-plan-09", fn: shared("generateLevelPlan"), args: [FIXTURE, 1, -1] },
    { id: "level-plan-10a", fn: shared("generateLevelPlan"), args: [FIXTURE, -1, 1] },
    { id: "level-plan-10b", fn: shared("generateLevelPlan"), args: [FIXTURE, 0, 0] },
    { id: "level-plan-11a", fn: shared("generateLevelPlan"), args: [null, 1, 1] },
    { id: "level-plan-11b", fn: shared("generateLevelPlan"), args: [undefined, 1, 1] },
    { id: "level-plan-11c", fn: shared("generateLevelPlan"), args: [[], 1, 1] },
    { id: "level-plan-11d", fn: shared("generateLevelPlan"), args: [FIXTURE.slice(0, 10), 1, 1] },
    { id: "level-plan-11e", fn: shared("generateLevelPlan"), args: ["QWERQWER", 1, 1] },
    { id: "level-plan-11f", fn: shared("generateLevelPlan"), args: [garbage, 1, 1] },
    {
      id: "level-plan-12",
      fn: shared("aggregateMatchupAdv"),
      args: [[{ early: 1, late: -1 }, { early: 1, late: -1 }, { early: -1, late: 0 }]],
    },
    { id: "level-plan-13a", fn: shared("aggregateMatchupAdv"), args: [[]] },
    { id: "level-plan-13b", fn: shared("aggregateMatchupAdv"), args: [null] },
    {
      id: "level-plan-13c",
      fn: shared("aggregateMatchupAdv"),
      args: [[{ early: 1, late: 1 }, { early: -1, late: -1 }]],
    },

    // ---- live-matchup.test.mjs (11) ---------------------------------------
    { id: "live-matchup-01a", fn: "Date.__liveMatchupResolve", args: [{ inGame: false }, {}] },
    { id: "live-matchup-01b", fn: "Date.__liveMatchupResolve", args: [null, {}] },
    {
      id: "live-matchup-02",
      fn: "Date.__liveMatchupResolve",
      args: [{ inGame: true, champion: "Unknown", team: "ORDER", position: "TOP", players: [] }, {}],
    },
    {
      id: "live-matchup-03",
      fn: "Date.__liveMatchupResolve",
      args: [{
        inGame: true,
        champion: "Renekton",
        team: "ORDER",
        position: "TOP",
        players: [
          { champion: "Renekton", team: "ORDER", position: "TOP" },
          { champion: "Darius", team: "CHAOS", position: "TOP" },
          { champion: "Ahri", team: "CHAOS", position: "MID" },
        ],
      }, { Renekton: 58, Darius: 122, Ahri: 103 }],
    },
    { id: "live-matchup-04", fn: "Date.__liveMatchupResolve", args: [duoLive("Jinx", "ADC"), botIds] },
    { id: "live-matchup-05", fn: "Date.__liveMatchupResolve", args: [duoLive("Braum", "SUPPORT"), botIds] },
    {
      id: "live-matchup-06",
      fn: "Date.__liveMatchupResolve",
      args: [{
        inGame: true,
        champion: "Jinx",
        team: "ORDER",
        position: "",
        players: [
          { champion: "Jinx", team: "ORDER" },
          { champion: "Ahri", team: "CHAOS" },
          { champion: "Darius", team: "CHAOS" },
        ],
      }, { Jinx: 222, Ahri: 103, Darius: 122 }],
    },
    {
      id: "live-matchup-07",
      fn: "Date.__liveMatchupResolve",
      args: [{
        inGame: true,
        champion: "Renekton",
        team: "ORDER",
        position: "TOP",
        players: [{ champion: "Renekton", team: "ORDER", position: "TOP" }],
      }, { Renekton: 58 }],
    },
    {
      id: "live-matchup-08",
      fn: "Date.__liveMatchupResolve",
      args: [{
        inGame: true,
        champion: "Jinx",
        team: "ORDER",
        position: "",
        players: [
          { champion: "Jinx", team: "ORDER" },
          { champion: "UnknownEnemy", team: "CHAOS" },
          { champion: "Ahri", team: "CHAOS" },
        ],
      }, { Jinx: 222, Ahri: 103 }],
    },
    { id: "live-matchup-09", fn: "LiveMatchup.key", args: [null] },
    {
      id: "live-matchup-10a",
      fn: "LiveMatchup.key",
      args: [{ ownId: 1, hasLane: true, allies: [{ id: 1 }, { id: 2 }], opponents: [{ id: 3 }, { id: 4 }] }],
    },
    {
      id: "live-matchup-10b",
      fn: "LiveMatchup.key",
      args: [{ ownId: 1, hasLane: true, allies: [{ id: 2 }, { id: 1 }], opponents: [{ id: 4 }, { id: 3 }] }],
    },
    {
      id: "live-matchup-11a",
      fn: "LiveMatchup.key",
      args: [{ ownId: 1, hasLane: true, allies: [{ id: 1 }], opponents: [{ id: 2 }] }],
    },
    {
      id: "live-matchup-11b",
      fn: "LiveMatchup.key",
      args: [{ ownId: 5, hasLane: true, allies: [{ id: 1 }], opponents: [{ id: 2 }] }],
    },
    {
      id: "live-matchup-11c",
      fn: "LiveMatchup.key",
      args: [{ ownId: 1, hasLane: false, allies: [{ id: 1 }], opponents: [{ id: 2 }] }],
    },

    // ---- extras: lane helpers of shared.test.mjs and loose-typing paths ----
    {
      id: "extra-bot-duo-01",
      fn: shared("deriveBotDuo"),
      args: [[
        { championId: 63, name: "Brand", position: "UTILITY" },
        { championId: 222, name: "Jinx", position: "BOTTOM" },
        { championId: 42, name: "Corki", position: "MIDDLE" },
      ]],
    },
    {
      id: "extra-bot-duo-02",
      fn: shared("deriveBotDuo"),
      args: [[{ championId: 1, position: "BOT" }, { championId: 2, position: "UTILITY" }]],
    },
    { id: "extra-bot-duo-03", fn: shared("deriveBotDuo"), args: [[{ championId: 1, position: "TOP" }]] },
    { id: "extra-bot-duo-04", fn: shared("deriveBotDuo"), args: [[]] },
    { id: "extra-bot-duo-05", fn: shared("deriveBotDuo"), args: [null] },
    // First carry and first support win; null entries and non-string positions are skipped.
    {
      id: "extra-bot-duo-06",
      fn: shared("deriveBotDuo"),
      args: [[
        null,
        { championId: 9, position: 7 },
        { championId: 1, position: "bottom" },
        { championId: 2, position: "adc" },
        { championId: 3, position: "utility" },
        { championId: 4, position: "SUPPORT" },
      ]],
    },
    {
      id: "extra-scope-01",
      fn: shared("scopeMatchups"),
      args: [{
        position: "TOP",
        counters: [
          { championId: 1, position: "TOP" },
          { championId: 2, position: "JUNGLE" },
          { championId: 3, position: "top" },
        ],
        synergies: [],
      }, "TOP"],
    },
    {
      id: "extra-scope-02",
      fn: shared("scopeMatchups"),
      args: [{
        position: "BOTTOM",
        counters: [{ championId: 9, position: "BOT" }],
        synergies: [
          { championId: 1, position: "SUPPORT" },
          { championId: 2, position: "UTILITY" },
          { championId: 3, position: "MID" },
          { championId: 4 },
        ],
      }, "ADC"],
    },
    {
      id: "extra-scope-03",
      fn: shared("scopeMatchups"),
      args: [{ counters: [{ championId: 1, position: "TOP" }, { championId: 2, position: "MID" }] }, "ARAM"],
    },
    {
      id: "extra-scope-04",
      fn: shared("scopeMatchups"),
      args: [{ counters: [{ championId: 1, position: "TOP" }, { championId: 2, position: "MID" }] }, "ARENA"],
    },
    { id: "extra-scope-05", fn: shared("scopeMatchups"), args: [null, "MID"] },
    // No active role: the data's own position decides; items without one inherit it.
    {
      id: "extra-scope-06",
      fn: shared("scopeMatchups"),
      args: [{
        position: "middle",
        favored: [{ championId: 1 }, { championId: 2, position: "TOP" }, null],
        counters: [{ championId: 3, position: "MIDDLE" }],
        matchups: [{ championId: 4, position: "mid" }],
        synergies: [{ championId: 5, position: "SUPPORT" }],
      }, ""],
    },
    // Lists that are not arrays count as empty; neither role nor position leaves the filter open.
    {
      id: "extra-scope-07",
      fn: shared("scopeMatchups"),
      args: [{ favored: "x", counters: { a: 1 }, matchups: [{ championId: 1, position: "TOP" }] }, null],
    },
    {
      id: "extra-win-rates-01",
      fn: shared("matchupWinRates"),
      args: [{
        position: "MID",
        matchups: [
          { championId: 157, position: "MID", winRate: 0.482, games: 1204 },
          { championId: 1, position: "MID", winRate: 0.61, games: 300 },
          { championId: 7, position: "TOP", winRate: 0.9, games: 10 },
        ],
        favored: [{ championId: 1, position: "MID", winRate: 0.6, games: 300 }],
        counters: [{ championId: 55, position: "MID", winRate: 0.44, games: 800 }],
      }, "MID"],
    },
    {
      id: "extra-win-rates-02",
      fn: shared("matchupWinRates"),
      args: [{
        position: "TOP",
        favored: [{ championId: 86, position: "TOP", winRate: 0.552, games: 8420 }],
        counters: [{ championId: 122, position: "TOP", winRate: 0.47, games: 5000 }],
      }, "TOP"],
    },
    { id: "extra-win-rates-03", fn: shared("matchupWinRates"), args: [null, "MID"] },
    // Number() coercion: numeric strings count, null is 0, missing or non-numeric
    // winRates are skipped, ids of 0/NaN are skipped, a missing games count is 0.
    {
      id: "extra-win-rates-04",
      fn: shared("matchupWinRates"),
      args: [{
        position: "MID",
        matchups: [
          { championId: "157", winRate: "0.5", games: "12" },
          { championId: 2, winRate: null },
          { championId: 3, winRate: "abc" },
          { championId: 4 },
          { championId: 0, winRate: 0.5 },
          { championId: "x", winRate: 0.5 },
          { championId: 5, winRate: 0.55 },
          null,
          { championId: 6, winRate: 0.4, games: "n/a" },
        ],
      }, "MID"],
    },
    // A skipped entry must not shadow a later, valid one for the same champion.
    {
      id: "extra-win-rates-05",
      fn: shared("matchupWinRates"),
      args: [{
        position: "MID",
        matchups: [{ championId: 8, winRate: "abc" }],
        favored: [{ championId: 8, winRate: 0.51, games: 3 }],
        counters: [{ championId: 8, winRate: 0.3, games: 9 }],
      }, "MID"],
    },
    {
      id: "extra-lane-01",
      fn: shared("laneOpponents"),
      args: ["MID", [
        { championId: 157, name: "Yasuo", position: "middle" },
        { championId: 51, name: "Caitlyn", position: "bottom" },
      ]],
    },
    {
      id: "extra-lane-02",
      fn: shared("laneOpponents"),
      args: ["MIDDLE", [
        { championId: 157, name: "Yasuo", position: "middle" },
        { championId: 51, name: "Caitlyn", position: "bottom" },
      ]],
    },
    {
      id: "extra-lane-03",
      fn: shared("laneOpponents"),
      args: ["TOP", [
        { championId: 157, name: "Yasuo", position: "middle" },
        { championId: 51, name: "Caitlyn", position: "bottom" },
      ]],
    },
    {
      id: "extra-lane-04",
      fn: shared("laneOpponents"),
      args: ["ADC", [
        { championId: 117, name: "Lulu", position: "utility" },
        { championId: 51, name: "Caitlyn", position: "bottom" },
        { championId: 157, name: "Yasuo", position: "middle" },
      ]],
    },
    {
      id: "extra-lane-05",
      fn: shared("laneOpponents"),
      args: ["SUPPORT", [
        { championId: 117, name: "Lulu", position: "utility" },
        { championId: 51, name: "Caitlyn", position: "bottom" },
        { championId: 157, name: "Yasuo", position: "middle" },
      ]],
    },
    { id: "extra-lane-06", fn: shared("laneOpponents"), args: ["ADC", [{ championId: 117, name: "Lulu", position: "utility" }]] },
    { id: "extra-lane-07", fn: shared("laneOpponents"), args: ["ARAM", [{ championId: 157, name: "Yasuo", position: "" }]] },
    { id: "extra-lane-08", fn: shared("laneOpponents"), args: ["", [{ championId: 157, name: "Yasuo", position: "" }]] },
    { id: "extra-lane-09", fn: shared("laneOpponents"), args: ["MID", null] },
    { id: "extra-lane-10", fn: shared("laneOpponents"), args: ["MID", [{ championId: 0, position: "middle" }]] },
    // Numeric-string ids are coerced, a missing name becomes "", null entries are skipped,
    // and two enemies in the same solo lane both come back in input order.
    {
      id: "extra-lane-11",
      fn: shared("laneOpponents"),
      args: ["TOP", [
        null,
        { championId: "86", position: "TOP" },
        { championId: 122, name: "Darius", position: "top" },
        { championId: "x", position: "TOP" },
      ]],
    },
    {
      id: "extra-trait-compare-01",
      fn: shared("draftTraitCompare"),
      args: [
        { engage: 2, frontline: 1, peel: 0, scaling: 1, burst: 3 },
        { engage: 1, frontline: 1, peel: 2, scaling: 1, burst: 0 },
      ],
    },
    { id: "extra-trait-compare-02", fn: shared("draftTraitCompare"), args: [null, { engage: 1 }] },
    { id: "extra-trait-compare-03", fn: shared("draftTraitCompare"), args: [{ engage: 1 }, undefined] },
    // Arrays are objects in JS: the column stays and every count reads 0.
    { id: "extra-trait-compare-04", fn: shared("draftTraitCompare"), args: [[], { engage: "2", burst: 1.5 }] },
    // Loose typing of the backend intel: a truthy heuristic, array-typed teams, nonzero strings.
    {
      id: "extra-intel-01",
      fn: shared("normalizeDraftIntel"),
      args: [{ heuristic: "yes", ally: [], enemy: "str", matchups: [{ championId: 1, verdict: "EVEN" }], warnings: "no" }],
    },
    { id: "extra-intel-04", fn: shared("normalizeDraftIntel"), args: [{ heuristic: "yes", ally: [], enemy: "str", matchups: "no", warnings: "no" }] },
    {
      id: "extra-intel-02",
      fn: shared("normalizeDraftIntel"),
      args: [{ ally: { known: "3", unknown: 1 }, enemy: { known: "x" }, matchups: [{ championId: 0, verdict: "EVEN" }, { championId: null, verdict: "EVEN" }, { championId: 5, verdict: 1 }] }],
    },
    { id: "extra-intel-03", fn: shared("normalizeDraftIntel"), args: [[]] },
    // Plan edge cases: more than 18 entries are cut, numeric-string advantages are coerced,
    // a skill order without any R never marks an ult spike, a W-first max moves the power spike.
    { id: "extra-plan-01", fn: shared("generateLevelPlan"), args: [[...FIXTURE, "Q", "Q"], 1, 1] },
    { id: "extra-plan-02", fn: shared("generateLevelPlan"), args: [FIXTURE, "3", null] },
    {
      id: "extra-plan-03",
      fn: shared("generateLevelPlan"),
      args: [["Q", "W", "E", "Q", "W", "E", "Q", "W", "E", "Q", "W", "E", "Q", "W", "E", "Q", "W", "E"], -2, 2],
    },
    {
      id: "extra-plan-04",
      fn: shared("generateLevelPlan"),
      args: [["W", "W", "W", "W", "W", "Q", "R", "E", "E", "E", "R", "Q", "Q", "Q", "E", "R", "Q", "E"], 1, 1],
    },
    { id: "extra-plan-05", fn: shared("generateLevelPlan"), args: [FIXTURE.map((k) => k.toLowerCase()), 1, 1] },
    {
      id: "extra-adv-01",
      fn: shared("aggregateMatchupAdv"),
      args: [[{ early: "2", late: "x" }, null, { early: -1, late: 0.5 }, 7]],
    },
    { id: "extra-adv-02", fn: shared("aggregateMatchupAdv"), args: ["nope"] },
    // Prediction: unknown-team counts via strings, the all-zero-trait case, equal known counts.
    { id: "extra-pred-01", fn: shared("gamePrediction"), args: [{ known: "2", engage: "3" }, { known: 1, engage: 1 }] },
    { id: "extra-pred-02", fn: shared("gamePrediction"), args: [{ known: 1 }, { known: 1 }] },
    { id: "extra-pred-03", fn: shared("gamePrediction"), args: [{ known: 5, scaling: 4 }, { known: 5, scaling: 1, burst: 9 }] },
    { id: "extra-pred-04", fn: shared("gamePrediction"), args: [{ known: 5, scaling: 2, engage: 1 }, { known: 5, scaling: 4 }] },
    // Resolve edge cases: raw (not normalised) roles, strict partner matching,
    // unresolvable partner, players without a team, a missing own team.
    { id: "extra-resolve-01", fn: "Date.__liveMatchupResolve", args: [duoLive("Jinx", "BOTTOM"), botIds] },
    { id: "extra-resolve-02", fn: "Date.__liveMatchupResolve", args: [duoLive("Braum", "UTILITY"), botIds] },
    { id: "extra-resolve-03", fn: "Date.__liveMatchupResolve", args: [duoLive("Jinx", "MID"), botIds] },
    { id: "extra-resolve-04", fn: "Date.__liveMatchupResolve", args: [duoLive("Jinx", "ADC"), { Jinx: 222, Caitlyn: 51 }] },
    { id: "extra-resolve-05", fn: "Date.__liveMatchupResolve", args: [duoLive("Jinx", "ADC"), { Jinx: 222 }] },
    { id: "extra-resolve-06", fn: "Date.__liveMatchupResolve", args: [duoLive("Jinx", "JUNGLE"), botIds] },
    {
      id: "extra-resolve-07",
      fn: "Date.__liveMatchupResolve",
      args: [{
        inGame: true,
        champion: "Ahri",
        position: "MID",
        players: [
          { champion: "Ahri", team: "ORDER", position: "MID" },
          { champion: "Zed", team: "CHAOS", position: "MID" },
          { champion: "Zed", position: "MID" },
          null,
        ],
      }, { Ahri: 103, Zed: 238 }],
    },
    {
      id: "extra-resolve-08",
      fn: "Date.__liveMatchupResolve",
      args: [{
        inGame: true,
        champion: "Ahri",
        team: "ORDER",
        position: "MID",
        players: [
          { champion: "Zed", team: "CHAOS", position: "MID" },
          { champion: "Syndra", team: "CHAOS", position: "MID" },
          { team: "CHAOS", position: "MID" },
        ],
      }, { Ahri: 103, Zed: 238, Syndra: 134 }],
    },
    { id: "extra-resolve-09", fn: "Date.__liveMatchupResolve", args: [{ inGame: true, champion: "Jinx", team: "ORDER", position: "", players: [{ champion: "Jinx", team: "ORDER" }] }, { Jinx: 222 }] },
    { id: "extra-resolve-10", fn: "Date.__liveMatchupResolve", args: [{ inGame: true, team: "ORDER", position: "TOP", players: [] }, {}] },
    { id: "extra-resolve-11", fn: "Date.__liveMatchupResolve", args: [{ inGame: true, champion: "Jinx", team: "ORDER", position: "ADC" }, { Jinx: 222 }] },
    {
      id: "extra-key-01",
      fn: "LiveMatchup.key",
      args: [{ ownId: 3, hasLane: true, allies: [{ id: 10 }, { id: 9 }, { id: 100 }], opponents: [] }],
    },
  ],
};
