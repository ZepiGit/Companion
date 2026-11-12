// Golden cases for the `overlay_wards` module of companion-core
// (WardCounter.update of ui/ward-counter.js). Bridge technique as in
// cases/minimap.mjs: ward-counter.js assigns window.WardCounter at load time,
// so the real script runs in a private sandbox { window, console, Date:
// FixedDate } and a dispatcher on the shared FixedDate class carries the calls.
//
// update(state, live) carries state across ticks, so a case is a SEQUENCE of
// live ticks: args = [ticks], folded from the undefined start state, result =
// the state after every tick (null-prototype dictionaries copy into plain JSON
// objects; the "__proto__" key survives as an own key). Cases that need a
// start state say so by repeating the opening ticks. WardCounter.render is DOM
// work and lives in the render tickets.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_WARD_COUNTER = join(CASES_DIR, "..", "..", "..", "ui", "ward-counter.js");

const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_WARD_COUNTER, "utf8"), sandbox, { filename: "ui/ward-counter.js" });
const WardCounter = sandbox.window.WardCounter;

// State snapshot as plain JSON: players is a null-prototype dictionary.
const snapshot = (state) => ({
  sessionKey: state.sessionKey,
  team: state.team,
  order: [...state.order],
  players: Object.fromEntries(
    Object.keys(state.players).map((key) => [key, { ...state.players[key] }]),
  ),
});

// Folds the ticks from `undefined`. Every tick takes a JSON round trip first,
// so update() sees exactly what the golden file records in args (undefined
// fields vanish, as they do for the Rust side that reads the file).
FixedDate.__wardOracle = (ticks) => {
  let state;
  const states = [];
  for (const tick of ticks) {
    state = WardCounter.update(state, tick === undefined ? undefined : JSON.parse(JSON.stringify(tick)));
    states.push(snapshot(state));
  }
  return states;
};

const item = (id, count = 1, slot = 0) => ({ id, count, slot });
const ward = (count, slot = 0) => item(2055, count, slot);
const row = (key, items, extra = {}) => ({
  key, team: "ORDER", champion: `Champ ${key}`, championKey: "Sluga", items, ...extra,
});
const live = (players, extra = {}) => ({ inGame: true, sessionKey: "S1", team: "ORDER", players, ...extra });
const c = (id, ticks) => ({ id, fn: "Date.__wardOracle", args: [ticks] });
// One player "a" with a control ward count per tick; null count = items:null.
const feed = (count) => live([row("a", count === null ? null : [ward(count)])]);

const SUPPORT_IDS = [3865, 3866, 3867, 3869, 3870, 3871, 3876, 3877];

export default {
  module: "overlay_wards",
  scripts: [],
  cases: [
    // Start state: null-prototype empty state, then the baseline.
    c("start-with-null-live", [null]),
    c("start-with-undefined-live", [undefined]),
    c("start-baselines-first-count", [live([row("a", [ward(2)])])]),

    // Invalid ticks return the existing state; inGame:false is no reset.
    ...Object.entries({
      "no-object": null,
      empty: {},
      "in-game-false": { inGame: false },
      "in-game-false-other-session": { inGame: false, sessionKey: "S2", team: "CHAOS", players: [] },
      "in-game-string": live([], { inGame: "true" }),
      "session-empty": live([], { sessionKey: "" }),
      "session-number": live([], { sessionKey: 7 }),
      "team-neutral": live([], { team: "NEUTRAL" }),
      "team-null": live([], { team: null }),
      "players-null": live([], { players: null }),
      "players-object": live([], { players: {} }),
    }).map(([label, bad]) => c(`invalid-tick-keeps-state-${label}`, [live([row("a", [ward(3)])]), bad])),
    c("in-game-false-is-not-a-reset", [live([row("a", [ward(3)])]), { inGame: false }, live([row("a", [ward(1)])])]),

    // Net decreases count max(0, previous - current).
    c("first-count-2-is-baseline-only", [feed(2)]),
    c("net-decreases-and-purchases", [feed(2), feed(1), feed(2), live([row("a", [])])]),
    c("same-tick-repeated-counts-once", [feed(2), feed(1), feed(1), feed(1)]),
    c("stacks-sum-others-ignored", [
      live([row("a", [ward(1, 0), item(1055, 9, 1), ward(1, 4), item(3340, 1, 6)])]),
      live([row("a", [ward(1, 0), item(1055, 9, 1), ward(0, 4), item(3340, 1, 6)])]),
      live([row("a", [item(1055, 9, 1), ward(1, 2)])]),
      live([row("a", [ward(0, 0)])]),
    ]),

    // Unknown inventories are not sales and do not touch the baseline.
    c("items-null-keeps-baseline-then-counts-the-gap", [feed(3), feed(null), feed(1)]),
    c("items-null-on-first-observation", [feed(null), feed(4)]),
    c("null-inventory-neither-excludes-nor-reactivates", [
      live([row("a", [ward(1)]), row("b", [item(3865)])]),
      live([row("a", null), row("b", null)]),
    ]),
    ...Object.entries({
      "duplicate-slot": [ward(0), item(1055, 1, 0)],
      "slot-7": [ward(0, 7)],
      "slot-minus-1": [ward(0, -1)],
      "count-negative": [item(2055, -1, 0)],
      "count-fraction": [item(2055, 1.5, 0)],
      "count-string": [item(2055, "2", 0)],
      "id-zero": [item(0, 1, 0), ward(0, 1)],
      "id-negative": [item(-5, 1, 0)],
      "entry-null": [null],
      "slot-missing": [{ id: 2055, count: 1 }],
      "not-an-array": { 0: ward(0) },
      "string": "2055",
    }).map(([label, items]) => c(`contract-violation-as-null-${label}`, [feed(3), live([row("a", items)])])),
    c("support-item-in-discarded-inventory-does-not-exclude",
      [feed(3), live([row("a", [item(3865, 1, 0), item(1, 1, 0)])])]),

    // Exactly the eight support ids exclude.
    ...SUPPORT_IDS.map((id) => c(`support-id-${id}-excludes`, [live([row("a", [item(id)])])])),
    ...[3868, 3864, 3872, 3875, 3878, 2055, 3340].map((id) =>
      c(`neighbour-id-${id}-does-not-exclude`, [live([row("a", [item(id)])])])),
    c("support-exclusion-is-sticky-and-deltas-continue", [
      live([row("a", [item(3870, 0, 0), ward(3, 1)])]),
      live([row("a", [ward(1, 1)])]),
      live([row("a", [])]),
    ]),
    c("support-bought-later", [feed(2), feed(1), live([row("a", [ward(1), item(3877, 1, 1)])])]),

    // Session and team handling.
    c("new-session-discards-everything", [
      live([row("a", [ward(3), item(3865, 1, 1)]), row("b", [ward(2)])]),
      live([row("a", [ward(1), item(3865, 1, 1)]), row("b", [ward(1)])]),
      live([row("a", [ward(5)])], { sessionKey: "S2" }),
    ]),
    c("team-change-in-same-session-ignored", [
      live([row("a", [ward(2)])]),
      live([row("x", [ward(9)], { team: "CHAOS" })], { team: "CHAOS" }),
    ]),
    c("team-change-with-new-session-allowed", [
      live([row("a", [ward(2)])]),
      live([row("x", [ward(9)], { team: "CHAOS" })], { team: "CHAOS", sessionKey: "S2" }),
    ]),
    c("chaos-own-team-ignores-others", [
      live([
        row("c1", [ward(2)], { team: "CHAOS" }), row("o1", [ward(5)], { team: "ORDER" }),
        row("n1", [ward(5)], { team: "NEUTRAL" }), row("n2", [ward(5)], { team: undefined }),
        row("c2", [ward(2)], { team: "CHAOS" }), null,
      ], { team: "CHAOS" }),
      live([
        row("c1", [ward(1)], { team: "CHAOS" }), row("o1", [ward(0)], { team: "ORDER" }),
        row("n1", [ward(0)], { team: "NEUTRAL" }), row("n2", [ward(0)], { team: undefined }),
        row("c2", [ward(1)], { team: "CHAOS" }), 17,
      ], { team: "CHAOS" }),
    ]),

    // Roster order and identity by key.
    c("input-order-defines-order-counters-follow-keys", [
      live([row("a", [ward(2)]), row("b", [ward(2)]), row("c", [ward(2)])]),
      live([row("c", [ward(2)]), row("a", [ward(1)]), row("b", [ward(2)])]),
    ]),
    c("same-champion-different-keys-independent", [
      live([row("Blue#EUW", [ward(3)], { champion: "Ahri", championKey: "Ahri" }),
        row("Red#EUW", [ward(3)], { champion: "Ahri", championKey: "Ahri" })]),
      live([row("Blue#EUW", [ward(1)], { champion: "Ahri", championKey: "Ahri" }),
        row("Red#EUW", [ward(3)], { champion: "Ahri", championKey: "Ahri" })]),
    ]),
    c("missing-player-kept-internally-and-resumes", [
      live([row("a", [ward(3)]), row("b", [ward(1)])]),
      live([row("b", [ward(1)])]),
      live([row("b", [ward(1)]), row("a", [ward(1)])]),
    ]),
    c("valid-empty-roster-clears-order-only", [
      live([row("a", [ward(3)])]), live([]), live([row("a", [ward(3)])]),
    ]),

    // A missing or duplicate own key voids the whole tick (atomic).
    ...Object.entries({
      "duplicate-key": [row("a", [ward(0)]), row("b", [ward(0)]), row("a", [ward(0)])],
      "key-undefined": [row("a", [ward(0)]), row("b", [ward(0)]), { ...row("c", [ward(0)]), key: undefined }],
      "key-empty": [row("a", [ward(0)]), { ...row("c", [ward(0)]), key: "" }],
      "key-number": [row("a", [ward(0)]), { ...row("c", [ward(0)]), key: 42 }],
      "key-null": [row("b", [ward(0)]), row("a", [ward(0)]), { ...row("c", [ward(0)]), key: null }],
    }).map(([label, players]) =>
      c(`broken-roster-voids-tick-${label}`, [live([row("a", [ward(3)]), row("b", [ward(3)])]), live(players)])),
    c("enemy-duplicates-and-missing-keys-do-not-matter", [
      live([row("a", [ward(3)]), row("b", [ward(3)])]),
      live([
        row("a", [ward(2)]), row("e", [ward(0)], { team: "CHAOS" }), row("e", [ward(0)], { team: "CHAOS" }),
        { ...row("z", []), team: "CHAOS", key: undefined },
      ]),
    ]),
    c("broken-roster-on-new-session-gives-empty-session-state", [
      live([row("a", [ward(3)])]), live([row("a", [ward(1)])]),
      live([row("a", [ward(9)]), row("a", [ward(9)])], { sessionKey: "S2", team: "CHAOS" }),
      live([row("a", [ward(5)], { team: "CHAOS" })], { sessionKey: "S2", team: "CHAOS" }),
    ]),

    // Keys that clash with Object.prototype members stay ordinary keys.
    c("proto-key-is-an-ordinary-key", [
      live([row("__proto__", [ward(2)]), row("constructor", [ward(2)]), row("a", [ward(2)])]),
      live([row("__proto__", [ward(1)]), row("constructor", [ward(1)]), row("a", [ward(1)])]),
    ]),

    // Metadata follows the current roster, counters stay.
    c("metadata-follows-roster", [
      live([row("a", [ward(2)], { champion: "Ahri", championKey: "Ahri" })]),
      live([row("a", [ward(1)], { champion: "Ari", championKey: undefined })]),
    ]),
    c("metadata-non-string-champion-keeps-name-empty-key-is-null", [
      live([row("a", [ward(2)], { champion: 5, championKey: "" })]),
      live([row("a", [ward(2)], { champion: undefined, championKey: 7 })]),
    ]),
    c("update-twice-same-input-is-value-equal", [
      live([row("a", [ward(2)]), row("b", [item(3865)])]),
      live([row("a", [ward(2)]), row("b", [item(3865)])]),
    ]),
    c("support-exclusion-survives-selling-pipeline", [
      live([row("a", [ward(2), item(3865, 1, 1)])]),
      live([row("a", [ward(1)])]),
      live([row("a", [ward(0)])]),
    ]),
  ],
};
