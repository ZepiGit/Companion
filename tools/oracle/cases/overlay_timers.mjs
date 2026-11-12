// Golden cases for the `overlay_timers` module of companion-core: the pure
// functions of ui/minimap-timers.js (timerRowsData, targets, clockText).
// Bridge technique as in cases/minimap.mjs: minimap-timers.js assigns
// window.MinimapTimers at load time, so the real script runs in a private
// sandbox with a `window` (plus the pinned FixedDate clock, which the pure
// functions never read), and a dispatcher on the shared FixedDate class
// carries the calls ("Date.__timersOracle", the first arg names the function).
//
// timerRowsData(p, strictMinimap) and targets(p) take the `live` payload; the
// controller (create/observe/frame/start) and the view (createView) keep clocks
// and DOM and are not part of this module. JSON cannot carry NaN, so a NaN
// event time is recorded as null, which the JS and the Rust port both read as
// "not finite".

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_MINIMAP_TIMERS = join(CASES_DIR, "..", "..", "..", "ui", "minimap-timers.js");

const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_MINIMAP_TIMERS, "utf8"), sandbox, { filename: "ui/minimap-timers.js" });
const MinimapTimers = sandbox.window.MinimapTimers;
FixedDate.__timersOracle = (name, ...args) => {
  if (name === "timerRowsData" || name === "targets" || name === "clockText") return MinimapTimers[name](...args);
  throw new Error(`unknown timers oracle function ${name}`);
};

// A minimal live payload; the defaults mirror the JS test helper.
const live = (extra = {}) => ({
  inGame: true, gameId: 42, sessionKey: "lcd:42:1", gameTime: 600, gameMode: "KIWI", mapId: 12, mapNumber: 12, queueId: 3270,
  mapTerrain: "Default", gamePatch: "16.20", observedAtUnixMs: 100000, players: [], events: [], ...extra,
});
const sr = (extra = {}) => live({ mapId: 11, mapNumber: 11, gameMode: "CLASSIC", queueId: 420, ...extra });
const rows = (id, p, strict) => ({ id, fn: "Date.__timersOracle", args: strict === undefined ? ["timerRowsData", p] : ["timerRowsData", p, strict] });
const targets = (id, p) => ({ id, fn: "Date.__timersOracle", args: ["targets", p] });
const clock = (id, seconds) => ({ id, fn: "Date.__timersOracle", args: ["clockText", seconds] });

const drake = (time, dragon = "Fire", killerTeam = "ORDER", extra = {}) => ({ name: "DragonKill", time, dragon, killerTeam, ...extra });
const baron = (time) => ({ name: "BaronKill", time });
const dead = (champion, team, respawn) => ({ champion, team, respawn });
const inhibEvent = { id: 3, name: "InhibKilled", time: 540, inhib: "Barracks_T1_C1", killerTeam: "CHAOS", inhibTeam: "ORDER", inhibLane: "mid" };
// Four Fire drakes from one team plus a fifth: the soul history of the JS test.
const soulEvents = [50, 100, 150, 400].map((time) => drake(time));

export default {
  module: "overlay_timers",
  scripts: [],
  cases: [
    // clockText: ceil, clamp at 0, m:ss.
    ...[0, -5, 0.2, 1, 59, 59.1, 60, 60.5, 100, 240, 299.9, 300, 360, 3599, 3600, 3661.2].map((s) => clock(`clock-text-${s}`, s)),

    // timerRowsData, classic path: dragon and baron countdowns.
    rows("rows-dragon-and-baron", sr({ events: [drake(500, "Fire"), baron(480)] })),
    rows("rows-dragon-elder-360", sr({ events: [drake(400, "Elder")] })),
    rows("rows-dragon-expired", sr({ events: [drake(200, "Fire")] })),
    rows("rows-baron-expired", sr({ events: [baron(200)] })),
    rows("rows-soon-class-at-30", sr({ gameTime: 770, events: [drake(500, "Fire")] })),
    rows("rows-not-soon-above-30", sr({ gameTime: 769, events: [drake(500, "Fire")] })),
    rows("rows-latest-dragon-wins", sr({ events: [drake(450), drake(520), drake(300)] })),
    rows("rows-latest-tie-keeps-first", sr({ events: [drake(450, "Fire", "ORDER"), drake(450, "Water", "CHAOS")] })),
    rows("rows-latest-baron-wins", sr({ events: [baron(300), baron(450)] })),
    rows("rows-future-invalid-unknown-events", sr({ events: [
      baron(601), { name: "DragonKill", time: null, dragon: "Fire" }, { name: "InhibKilled", time: 550, inhib: "not-an-inhibitor" },
      { name: "JungleKill", time: 550, camp: "red" }, null, 5, { name: "BaronKill", time: -1 }, { name: "BaronKill", time: "500" },
    ] })),
    rows("rows-inhibitors-leave-the-timeline", live({ events: [inhibEvent] })),
    rows("rows-inhibitors-leave-the-timeline-rift", sr({ events: [inhibEvent] })),
    rows("rows-no-events-field", sr({ events: undefined })),
    rows("rows-events-null", sr({ events: null })),
    rows("rows-game-time-missing", sr({ gameTime: undefined, events: [baron(500)] })),
    rows("rows-game-time-negative", sr({ gameTime: -1, events: [baron(500)] })),
    rows("rows-game-time-string", sr({ gameTime: "600", events: [baron(500)] })),
    rows("rows-live-null", null),
    rows("rows-baron-at-game-time", sr({ gameTime: 500, events: [baron(500)] })),

    // Death rows: sorted by respawn descending, separator only with objectives.
    rows("rows-deaths-sorted-ally-enemy", sr({ team: "ORDER", players: [
      dead("Ahri", "ORDER", 10), dead("Zed", "CHAOS", 25), dead("Jinx", "ORDER", 0), dead("Lux", "CHAOS", null),
      dead("Garen", "ORDER", 14.2), dead("Ekko", "CHAOS", 25),
    ] })),
    rows("rows-deaths-no-team-in-live", sr({ players: [dead("Ahri", "ORDER", 10), dead("Zed", "CHAOS", 5)] })),
    rows("rows-deaths-with-objective-separator", sr({ team: "CHAOS", events: [baron(500)], players: [dead("Ahri", "ORDER", 10), dead("Zed", "CHAOS", 5)] })),
    rows("rows-deaths-champion-missing-is-question-mark", sr({ team: "ORDER", players: [{ team: "ORDER", respawn: 9 }, { champion: "", team: "CHAOS", respawn: 8 }] })),
    rows("rows-deaths-non-object-players-skipped", sr({ team: "ORDER", players: [5, "x", dead("Ahri", "ORDER", 10)] })),

    // strictMinimap: queue, mode and terrain gates.
    ...[400, 420, 430, 440, 490, 700].map((queueId) =>
      rows(`strict-sr-queue-${queueId}`, sr({ queueId, events: [baron(500)] }), true)),
    rows("strict-sr-queue-480-rejected", sr({ queueId: 480, events: [baron(500)] }), true),
    rows("strict-sr-queue-unknown-rejected", sr({ queueId: 99999, events: [baron(500)] }), true),
    rows("strict-sr-mode-swiftplay-rejected", sr({ gameMode: "SWIFTPLAY", events: [baron(500)] }), true),
    ...[450, 720, 2400, 3270].map((queueId) =>
      rows(`strict-bridge-queue-${queueId}`, live({ queueId, gameMode: "ARAM", events: [baron(500)] }), true)),
    rows("strict-bridge-kiwi", live({ events: [baron(500)] }), true),
    rows("strict-bridge-queue-420-rejected", live({ queueId: 420, events: [baron(500)] }), true),
    rows("strict-terrain-not-default-rejected", sr({ mapTerrain: "unverified-terrain", events: [baron(500)] }), true),
    rows("strict-terrain-null-rejected", sr({ mapTerrain: null, events: [baron(500)] }), true),
    rows("strict-map-other-rejected", sr({ mapId: 14, events: [baron(500)] }), true),
    rows("non-strict-ignores-gates", sr({ queueId: 99999, mapTerrain: "x", events: [baron(500)] }), false),
    rows("non-strict-default-argument", sr({ queueId: 99999, mapTerrain: "x", events: [baron(500)] })),
    rows("strict-explicit-false-undefined", sr({ events: [baron(500)] }), undefined),

    // Strict dragon: soul history decides between 300 and 360.
    rows("strict-drake-incomplete-history-no-row", sr({ events: [drake(450)] }), true),
    rows("strict-drake-complete-history-300", sr({ timerHistoryComplete: true, events: [drake(450)] }), true),
    rows("strict-drake-soul-point-360", sr({ timerHistoryComplete: true, events: soulEvents }), true),
    rows("strict-drake-soul-point-needs-one-team", sr({ timerHistoryComplete: true, events: [
      drake(50, "Fire", "ORDER"), drake(100, "Water", "ORDER"), drake(150, "Air", "CHAOS"), drake(400, "Earth", "CHAOS"),
    ] }), true),
    // The timeline (non-strict) keeps its 300 s dragon whatever the history says.
    rows("rows-timeline-stays-compatible-with-soul-history", sr({ timerHistoryComplete: true, events: soulEvents })),
    rows("strict-drake-three-drakes-is-no-soul-point", sr({ gameTime: 300, timerHistoryComplete: true, events: soulEvents.slice(0, 3) }), true),
    rows("strict-drake-soul-chaos-360", sr({ timerHistoryComplete: true, events: [
      drake(50, "Fire", "CHAOS"), drake(100, "Water", "CHAOS"), drake(150, "Air", "CHAOS"), drake(400, "Earth", "CHAOS"),
    ] }), true),
    rows("strict-drake-history-flag-false", sr({ timerHistoryComplete: false, events: soulEvents }), true),
    rows("strict-drake-history-flag-string", sr({ timerHistoryComplete: "true", events: soulEvents }), true),
    rows("strict-drake-killer-team-null", sr({ timerHistoryComplete: true, events: soulEvents.map((e, i) => (i === 0 ? { ...e, killerTeam: null } : e)) }), true),
    rows("strict-drake-killer-team-foreign", sr({ timerHistoryComplete: true, events: [drake(450, "Fire", "NEUTRAL")] }), true),
    rows("strict-drake-unknown-type", sr({ timerHistoryComplete: true, events: [drake(450, "Mountain")] }), true),
    ...["Fire", "Water", "Air", "Earth", "Hextech", "Chemtech"].map((dragon) =>
      rows(`strict-drake-type-${dragon}`, sr({ timerHistoryComplete: true, events: [drake(450, dragon)] }), true)),
    rows("strict-drake-future-event-breaks-completeness", sr({ timerHistoryComplete: true, events: [drake(450), drake(700)] }), true),
    rows("strict-drake-negative-time-breaks-completeness", sr({ timerHistoryComplete: true, events: [drake(450), drake(-1)] }), true),
    rows("strict-drake-ids-all-zero-collapse-incoherent", sr({ timerHistoryComplete: true, events: soulEvents.map((e) => ({ ...e, id: 0 })) }), true),
    rows("strict-drake-same-id-same-content-is-one-drake", sr({ timerHistoryComplete: true, events: [
      drake(50, "Fire", "ORDER", { id: 1 }), drake(50, "Fire", "ORDER", { id: 1 }), drake(100, "Water", "ORDER", { id: 2 }),
      drake(150, "Air", "ORDER", { id: 3 }), drake(400, "Earth", "ORDER", { id: 4 }),
    ] }), true),
    rows("strict-drake-same-id-different-content-incoherent", sr({ timerHistoryComplete: true, events: [
      drake(450, "Fire", "ORDER", { id: 1 }), drake(450, "Water", "ORDER", { id: 1 }),
    ] }), true),
    rows("strict-drake-id-string-vs-number-differ", sr({ timerHistoryComplete: true, events: [
      drake(50, "Fire", "ORDER", { id: 1 }), drake(100, "Water", "ORDER", { id: "1" }),
    ] }), true),
    rows("strict-drake-duplicate-without-id-same-content", sr({ timerHistoryComplete: true, events: [drake(450), drake(450)] }), true),
    rows("strict-elder-ignores-history", sr({ events: [drake(450, "Elder")] }), true),
    rows("strict-elder-with-history-flag", sr({ timerHistoryComplete: true, events: [drake(100), drake(450, "Elder")] }), true),
    rows("strict-baron-unaffected-by-history", sr({ events: [baron(500), drake(450)] }), true),
    rows("strict-deaths-still-listed-without-drake", sr({ team: "ORDER", events: [drake(450)], players: [dead("Ahri", "ORDER", 12)] }), true),

    // targets: map gates and the target tables.
    targets("targets-map12-kiwi", live()),
    targets("targets-map12-aram", live({ gameMode: "ARAM" })),
    targets("targets-map11-classic", sr()),
    targets("targets-map11-swiftplay", sr({ gameMode: "SWIFTPLAY" })),
    ...[undefined, null, "12", 11].map((mapNumber) =>
      targets(`targets-map12-map-number-${String(mapNumber)}`, live({ mapNumber }))),
    ...[undefined, null, "11", 12].map((mapNumber) =>
      targets(`targets-map11-map-number-${String(mapNumber)}`, sr({ mapNumber }))),
    targets("targets-map11-map-id-differs", sr({ mapNumber: 11, mapId: 11, gameMode: "URF" })),
    targets("targets-map12-other-mode", live({ gameMode: "CLASSIC" })),
    targets("targets-map14", live({ mapId: 14, mapNumber: 14 })),
    targets("targets-no-live", null),
    targets("targets-empty-live", {}),
  ],
};
