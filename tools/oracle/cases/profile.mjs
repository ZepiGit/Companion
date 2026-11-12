// Golden cases for the `profile` module of companion-core (the top-level
// helpers of ui/profile-view.js and the compact number format they use).
//
// profile-view.js assigns window.__TAURI__ listeners and touches document at
// load time, so the shared loadUi() sandbox cannot load it. Like
// cases/minimap.mjs this module loads the real scripts into its own sandbox —
// shared.js first (LolData.normalizeContext feeds matchBadges), then
// profile-view.js with minimal browser stubs shaped like ui/tests/
// lp-history.test.mjs (window.__TAURI__.event.listen, a document that answers
// the two load-time lookups, AppStorage). scripts stays empty so run.mjs's
// loadUi call is a no-op; the dispatcher attached to FixedDate at import time
// runs the named function in that sandbox and tests/profile.rs dispatches on
// args[0].
//
// seedRankHistoryFromRanked stamps new snapshots with Date.now()/1000 — the
// pinned clock, so capturedAt is 1700000000 in every golden case. fmtCompact
// goes through Intl.NumberFormat with the language from I18N.getLang(); the
// sandbox stub reads a switchable __lang so one function covers all five app
// languages. matchBadges depends on LolData.normalizeContext(m).mode
// (ui/shared.js:34, owned by the `context` module): the dispatcher records
// that mode next to the badges so tests/profile.rs can pass it as the explicit
// argument the port takes instead of duplicating the shared rules.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");

// Minimal browser stubs. profile-view.js only needs the two load-time lookups
// (window.__TAURI__.event.listen, one document.querySelector) to succeed.
const documentStub = {
  getElementById: () => null,
  querySelector: () => null,
  querySelectorAll: () => [],
  createElement: () => ({ style: {}, classList: { add() {}, remove() {}, toggle() {} }, setAttribute() {}, appendChild() {}, addEventListener() {} }),
  addEventListener: () => {},
  body: { classList: { add() {}, remove() {}, contains: () => false } },
  createTextNode: (value) => ({ textContent: String(value) }),
};
const sandbox = {
  window: {
    addEventListener: () => {},
    __TAURI__: { event: { listen: async () => () => {} } },
  },
  document: documentStub,
  console,
  AppStorage: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
  setTimeout: () => 0,
  clearTimeout: () => {},
  Date: FixedDate,
  I18N: { getLang: () => sandbox.__lang || "en", t: (key) => key },
  __lang: "en",
};
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(readFileSync(join(UI_DIR, "shared.js"), "utf8"), sandbox, { filename: "ui/shared.js" });
vm.runInContext(readFileSync(join(UI_DIR, "profile-view.js"), "utf8"), sandbox, { filename: "ui/profile-view.js" });

// Host-side bridge: args[0] names the recorded function, the rest are its
// arguments. Returns undefined never — every ported helper has a JSON result.
FixedDate.__profileOracle = (name, ...args) => {
  sandbox.__profileName = name;
  sandbox.__profileArgs = args;
  if (name === "matchBadges") {
    // matchBadges reads the shared context mode; record it with the badges.
    const badges = vm.runInContext("matchBadges(globalThis.__profileArgs[0])", sandbox, { filename: "oracle:matchBadges" });
    const mode = vm.runInContext("LolData.normalizeContext(globalThis.__profileArgs[0]).mode", sandbox, { filename: "oracle:matchBadges.mode" });
    return { mode, badges };
  }
  if (name === "fmtCompact") {
    sandbox.__lang = args[1];
    const value = vm.runInContext("fmtCompact(globalThis.__profileArgs[0])", sandbox, { filename: "oracle:fmtCompact" });
    sandbox.__lang = "en";
    return value;
  }
  if (name === "findSelfParticipant") {
    vm.runInContext("displayedProfileData = globalThis.__profileArgs[2]", sandbox, { filename: "oracle:displayedProfileData" });
    const found = vm.runInContext("findSelfParticipant(globalThis.__profileArgs[0], globalThis.__profileArgs[1])", sandbox, { filename: "oracle:findSelfParticipant" });
    return { index: found == null ? null : args[0].indexOf(found) };
  }
  return vm.runInContext(
    "globalThis[__profileName].apply(globalThis, globalThis.__profileArgs)",
    sandbox,
    { filename: `oracle:${name}` },
  );
};

// ---- case data ------------------------------------------------------------

const POINT = { tier: "EMERALD", division: "II", lp: 41, wins: 120, losses: 110 };
const history = (solo = [], flex = []) => ({ solo, flex });
const ranked = (entries) => entries;
const match = { queueId: 420, gameMode: "CLASSIC", championId: 103, durationSec: 1200, kills: 10, deaths: 0, assists: 10 };
const COMPACT_LANGS = ["en", "de", "fr", "ko", "es"];
const COMPACT_VALUES = [0, 999, 1000, 1500, 2050, 9999, 10000, 12345, 250000, 999499, 999950, 999999, 1000000, 1050000, 1500000, 999999999, 1500000000];

const c = (id, ...args) => ({ id, fn: "Date.__profileOracle", args });

const cases = [
  // fmtCompact: the Intl compact table of the five app languages, including
  // the band-bump boundaries (999950 -> 1M) and the ICU half-up rounding of
  // the shortest decimal form (2050 -> 2.1K). NaN-like input collapses to 0.
  ...COMPACT_LANGS.flatMap((lang) => COMPACT_VALUES.map((value) => c(`compact-${lang}-${value}`, "fmtCompact", value, lang))),
  c("compact-en-negative", "fmtCompact", -250000, "en"),
  c("compact-de-negative", "fmtCompact", -250000, "de"),
  c("compact-fr-negative", "fmtCompact", -250000, "fr"),
  c("compact-ko-negative", "fmtCompact", -250000, "ko"),
  c("compact-es-negative", "fmtCompact", -250000, "es"),
  c("compact-en-string", "fmtCompact", "abc", "en"),
  c("compact-en-null", "fmtCompact", null, "en"),

  // statsWinrate: rounded percent, null without complete integer input.
  c("winrate-60", "statsWinrate", 120, 200),
  c("winrate-no-games", "statsWinrate", 0, 0),
  c("winrate-wins-null", "statsWinrate", null, 2),
  c("winrate-wins-over-games", "statsWinrate", 3, 2),
  c("winrate-fractional-wins", "statsWinrate", 2.5, 10),
  c("winrate-fractional-games", "statsWinrate", 10, 2.5),
  c("winrate-negative", "statsWinrate", -1, 10),
  c("winrate-round-down", "statsWinrate", 1, 3),
  c("winrate-round-up", "statsWinrate", 2, 3),
  c("winrate-zero", "statsWinrate", 0, 1),
  c("winrate-all", "statsWinrate", 5, 5),

  // winrateClass: 55 up is good, 45 down is bad, between is neutral.
  c("wrclass-null", "winrateClass", null),
  c("wrclass-54", "winrateClass", 54),
  c("wrclass-55", "winrateClass", 55),
  c("wrclass-46", "winrateClass", 46),
  c("wrclass-45", "winrateClass", 45),
  c("wrclass-100", "winrateClass", 100),
  c("wrclass-0", "winrateClass", 0),

  // profileNumber: unknown stays unknown, zero and fractions are measured.
  c("number-null", "profileNumber", null),
  c("number-string", "profileNumber", "2"),
  c("number-empty-string", "profileNumber", ""),
  c("number-bool", "profileNumber", false),
  c("number-negative", "profileNumber", -1),
  c("number-zero", "profileNumber", 0),
  c("number-fraction", "profileNumber", 2.5),
  c("number-large", "profileNumber", 4250000),

  // profileDurationMinutes: 1 min to 3 h carry a rate, outside does not.
  c("minutes-null", "profileDurationMinutes", null),
  c("minutes-zero", "profileDurationMinutes", 0),
  c("minutes-one-second", "profileDurationMinutes", 1),
  c("minutes-59", "profileDurationMinutes", 59),
  c("minutes-60", "profileDurationMinutes", 60),
  c("minutes-61", "profileDurationMinutes", 61),
  c("minutes-10800", "profileDurationMinutes", 10800),
  c("minutes-10801", "profileDurationMinutes", 10801),
  c("minutes-1800000", "profileDurationMinutes", 1800000),

  // profileKda: (k+a)/max(1,d), only with a complete non-negative triple.
  c("kda-twenty", "profileKda", { kills: 10, deaths: 0, assists: 10 }),
  c("kda-zeros", "profileKda", { kills: 0, deaths: 0, assists: 0 }),
  c("kda-empty", "profileKda", {}),
  c("kda-fraction-deaths", "profileKda", { kills: 2, deaths: 0.2, assists: 3 }),
  c("kda-simple", "profileKda", { kills: 2, deaths: 1, assists: 3 }),
  c("kda-missing-kill", "profileKda", { kills: null, deaths: 1, assists: 3 }),
  c("kda-negative", "profileKda", { kills: -1, deaths: 1, assists: 3 }),

  // profileAggregateKda: stored kda wins, else the scaled totals.
  c("aggkda-stored", "profileAggregateKda", { kda: 2.5, kills: 1, deaths: 9, assists: 1 }),
  c("aggkda-scaled", "profileAggregateKda", { kills: 2, deaths: 0.2, assists: 3, games: 10 }),
  c("aggkda-no-sample", "profileAggregateKda", { kills: 2, deaths: 0.2, assists: 3 }),
  c("aggkda-kdagames", "profileAggregateKda", { kda: null, kdaGames: 2, kills: 1, deaths: 1, assists: 1 }),
  c("aggkda-games-sample", "profileAggregateKda", { kills: 1, deaths: 2, assists: 1, games: 3 }),

  // championSummaryFromMatches: dedup by gameId, honest nulls, stable sort.
  c("summary-test-rows", "championSummaryFromMatches", [
    { ...match, gameId: 1, win: true },
    { ...match, gameId: 1, win: true },
    { ...match, gameId: 2, kills: null, win: null },
    { ...match, gameId: 3, kills: 2, deaths: 1, assists: 3, win: false },
  ]),
  c("summary-sort-games-then-wins", "championSummaryFromMatches", [
    { championId: 950, queueId: 420, gameMode: "CLASSIC", gameId: 1, win: false, kills: 1, deaths: 1, assists: 1 },
    { championId: 103, queueId: 420, gameMode: "CLASSIC", gameId: 2, win: true, kills: 1, deaths: 1, assists: 1 },
    { championId: 103, queueId: 420, gameMode: "CLASSIC", gameId: 3, win: true, kills: 1, deaths: 1, assists: 1 },
    { championId: 1, queueId: 420, gameMode: "CLASSIC", gameId: 4, win: false, kills: 1, deaths: 1, assists: 1 },
    { championId: 1, queueId: 420, gameMode: "CLASSIC", gameId: 5, win: true, kills: 1, deaths: 1, assists: 1 },
  ]),
  c("summary-tie-champion-id", "championSummaryFromMatches", [
    { championId: 950, queueId: 420, gameMode: "CLASSIC", gameId: 1, kills: 1, deaths: 1, assists: 1 },
    { championId: 103, queueId: 420, gameMode: "CLASSIC", gameId: 2, kills: 1, deaths: 1, assists: 1 },
  ]),
  c("summary-skips-unknown-champion", "championSummaryFromMatches", [
    { championId: null, queueId: 420, gameMode: "CLASSIC", gameId: 1 },
    { championId: 103, queueId: 420, gameMode: "CLASSIC", gameId: 2, win: true },
  ]),
  c("summary-null-rows", "championSummaryFromMatches", null),
  c("summary-string-win", "championSummaryFromMatches", [
    { championId: 103, queueId: 420, gameMode: "CLASSIC", gameId: 1, win: "yes" },
  ]),

  // seedRankHistoryFromRanked: merge without inventing LP (lp-history tests).
  c("seed-empty-plus-solo", "seedRankHistoryFromRanked", history(), ranked({ solo: POINT })),
  c("seed-null-history", "seedRankHistoryFromRanked", null, ranked({ solo: POINT })),
  c("seed-identical-last", "seedRankHistoryFromRanked", history([{ ...POINT, capturedAt: 1000 }]), ranked({ solo: { ...POINT } })),
  c("seed-lp-change", "seedRankHistoryFromRanked", history([{ ...POINT, capturedAt: 1000 }]), ranked({ solo: { ...POINT, lp: 63 } })),
  c("seed-tier-change", "seedRankHistoryFromRanked", history([{ ...POINT, capturedAt: 1000 }]), ranked({ solo: { ...POINT, tier: "DIAMOND", division: "IV" } })),
  c("seed-flex-untouched", "seedRankHistoryFromRanked", history([], [{ tier: "PLATINUM", division: "III", lp: 12, capturedAt: 900 }]), ranked({ solo: POINT })),
  c("seed-both-queues", "seedRankHistoryFromRanked", history(), ranked({ solo: POINT, flex: { tier: "GOLD", division: "I", lp: 77, wins: 40, losses: 44 } })),
  c("seed-ranked-null", "seedRankHistoryFromRanked", history([{ ...POINT, capturedAt: 500 }]), null),
  c("seed-ranked-no-tier", "seedRankHistoryFromRanked", history([{ ...POINT, capturedAt: 500 }]), ranked({ solo: { lp: 41, wins: 1, losses: 1 } })),
  c("seed-broken-entries", "seedRankHistoryFromRanked", history(), ranked({ solo: null, flex: "kaputt" })),
  c("seed-zero-lp", "seedRankHistoryFromRanked", history(), ranked({ solo: { tier: "SILVER", division: "IV", lp: 0, wins: 300, losses: 290 } })),
  c("seed-missing-lp", "seedRankHistoryFromRanked", history(), ranked({ solo: { tier: "IRON", division: "I", wins: 3, losses: 5 } })),

  // matchBadges: the recorded mode is the caller's argument in the port.
  c("badges-rift-high-kda", "matchBadges", match),
  c("badges-short-remake", "matchBadges", { ...match, durationSec: 1 }),
  c("badges-arena", "matchBadges", { ...match, queueId: 1740, gameMode: "CHERRY", cs: 999 }),
  c("badges-mayhem", "matchBadges", { ...match, queueId: 2400, gameMode: "KIWI", cs: 999 }),
  c("badges-unknown-stats", "matchBadges", { ...match, kills: null, cs: null, damageDealt: null, gold: null }),
  c("badges-cap-two", "matchBadges", { ...match, cs: 200, damageDealt: 20000, gold: 12000 }),
  c("badges-aram-kda-only", "matchBadges", { ...match, queueId: 450, gameMode: "ARAM", cs: 500 }),
  c("badges-exact-five-minutes", "matchBadges", { ...match, durationSec: 300, cs: 40 }),
  c("badges-under-five-minutes", "matchBadges", { ...match, durationSec: 299, cs: 999 }),
  c("badges-exact-damage", "matchBadges", { ...match, durationSec: 600, damageDealt: 7000 }),

  // findSelfParticipant: puuid first, unambiguous champion fallback last.
  c("self-by-displayed-puuid", "findSelfParticipant",
    [
      { participantId: 1, championId: 103, name: "Same #EUW", puuid: "logged-in" },
      { participantId: 2, championId: 103, name: "Old #NA1", puuid: "foreign" },
    ],
    { championId: 103 },
    { puuid: "foreign", gameName: "Renamed", tagLine: "NA1" }),
  c("self-puuid-absent-ambiguous", "findSelfParticipant",
    [
      { participantId: 1, championId: 103, name: "Same #EUW", puuid: "logged-in" },
      { participantId: 2, championId: 103, name: "Old #NA1", puuid: "foreign" },
    ],
    { championId: 103, puuid: "absent" },
    { puuid: "logged-in", gameName: "Same", tagLine: "EUW" }),
  c("self-no-account-ambiguous", "findSelfParticipant",
    [{ championId: 103 }, { championId: 103 }],
    { championId: 103 },
    null),
  c("self-no-account-unique-champion", "findSelfParticipant",
    [{ championId: 950 }, { championId: 103 }],
    { championId: 103 },
    null),
];

export default {
  module: "profile",
  scripts: [],
  cases,
};
