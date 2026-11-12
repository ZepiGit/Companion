// Golden cases for the `overlay_inhibitors` module of companion-core
// (InhibitorTimers.model and the pure side of render() in
// ui/inhibitor-timers.js). Bridge technique as in cases/minimap.mjs: the real
// scripts run in a private sandbox with a `window`, and a dispatcher on the
// shared FixedDate class carries the calls ("Date.__inhibitorOracle", the
// first arg names the function).
//
// "model" records args [live, nowGameTime] and the timer list.
//
// "render" records args [timers, geometry] and a projection of what the real
// render() writes: the sandbox gets a stub `el` and a stub host, so no DOM
// library is involved and the computed placement numbers (left, top, width,
// font size, the eight shadow offsets, the transform) are the actual output
// of the real script. Style strings are parsed to numbers so the golden file
// does not depend on how JS and Rust print a double. Constant styling (colour,
// font family, pointer events) is renderer business and not recorded.
//
// Geometry args are JSON literals: the minimap-geometry.js outputs the tests
// feed in (resolveGeometry) are computed here at import time with the real
// geometry script and embedded.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");

// Stub DOM: just enough surface for render() (el, replaceChildren, hidden).
function el(tag, className, text) {
  return { tag, className, textContent: text, dataset: {}, style: {} };
}
const sandbox = { window: {}, console, Date: FixedDate, el };
vm.createContext(sandbox);
for (const name of ["minimap-geometry.js", "inhibitor-timers.js"]) {
  vm.runInContext(readFileSync(join(UI_DIR, name), "utf8"), sandbox, { filename: `ui/${name}` });
}
const Timers = sandbox.window.InhibitorTimers;
const Geometry = sandbox.window.MinimapGeometry;

const px = (value) => {
  if (!/^-?[0-9.]+(e-?[0-9]+)?px$/.test(value)) throw new Error(`unexpected px value ${value}`);
  return parseFloat(value);
};
const shadowLayers = (text) =>
  text.split(", ").map((layer) => {
    const m = /^(\S+)px (\S+)px 0px #1c1c1f$/.exec(layer);
    if (!m) throw new Error(`unexpected shadow layer ${layer}`);
    return [parseFloat(m[1]), parseFloat(m[2])];
  });

function renderProjection(timers, geometry) {
  const host = { hidden: false, children: [], replaceChildren(...nodes) { this.children = nodes; } };
  Timers.render(host, timers, geometry);
  return {
    hidden: host.hidden,
    spans: host.children.map((node) => ({
      key: node.dataset.key,
      text: node.textContent,
      source: node.dataset.source,
      left: px(node.style.left),
      top: px(node.style.top),
      width: px(node.style.width),
      transform: node.style.transform,
      fontSize: px(node.style.fontSize),
      shadow: shadowLayers(node.style.textShadow),
    })),
  };
}

FixedDate.__inhibitorOracle = (name, ...args) => {
  if (name === "model") return Timers.model(...args);
  if (name === "render") return renderProjection(...args);
  throw new Error(`unknown inhibitor oracle function ${name}`);
};

const kill = (team, lane, time, extra = {}) => ({ id: null, name: "InhibKilled", time, inhib: "raw", inhibTeam: team, inhibLane: lane, ...extra });
const respawn = (team, lane, time, extra = {}) => ({ id: null, name: "InhibRespawned", time, inhib: "raw", inhibTeam: team, inhibLane: lane, ...extra });
const live = (events, extra = {}) => ({ inGame: true, mapNumber: 11, mapId: 11, events, ...extra });
const live12 = (events, extra = {}) => live(events, { mapNumber: 12, mapId: 12, ...extra });
const KEYS = ["ORDER:top", "ORDER:mid", "ORDER:bot", "CHAOS:top", "CHAOS:mid", "CHAOS:bot"];
const m = (id, liveSnapshot, now) => ({ id, fn: "Date.__inhibitorOracle", args: ["model", liveSnapshot, now] });

// Render side: model rows as the renderer receives them.
const rect = (x, y, w, h) => ({ css: { x, y, width: w, height: h }, anchors: {} });
const timer = (key, extra = {}) => ({
  key, team: key.split(":")[0], lane: key.split(":")[1], mapId: 11,
  anchorKey: `inhib:${key.startsWith("ORDER") ? "T1" : "T2"}:${{ top: "L", mid: "C", bot: "R" }[key.split(":")[1]]}`,
  expiresAtGameTime: 840, remaining: 240, label: "4:00", ...extra,
});
const all11 = () => KEYS.map((k) => timer(k));
const r = (id, timers, geometry) => ({ id, fn: "Date.__inhibitorOracle", args: ["render", timers, geometry] });

const HUD = { gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 }, flipMinimap: false, minimapScaleMilli: 1000, globalScaleMilli: 550 };
const HUD12 = { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 }, flipMinimap: false, minimapScaleMilli: 1470, globalScaleMilli: 550 };
const l11 = { mapId: 11, mapTerrain: "Default", hud: HUD };
const l12 = { mapId: 12, mapTerrain: "Default", hud: HUD };
const l12Measured = { mapId: 12, mapTerrain: "Default", hud: HUD12 };
const l11Origin = { mapId: 11, mapTerrain: "Default", hud: { ...HUD, gameClientRectPx: { x: 50, y: 70, width: 1920, height: 1080 } } };
const userEntry = (anchors) => ({ rect: { x: 100, y: 100, width: 200, height: 200 }, anchors });
const resolve = (liveHud, calibrations, dpi) => Geometry.resolveGeometry(liveHud, calibrations, { dpi });
const cal12 = { [Geometry.layoutKey(l12)]: userEntry({ "inhib:T1:C": { x: 0.25, y: 0.75 } }) };
const cal11 = {
  [Geometry.layoutKey(l11)]: { rect: { x: 100, y: 100, width: 280, height: 280 }, anchors: { "inhib:T1:L": { x: 0.5, y: 0.5 } } },
};

export default {
  module: "overlay_inhibitors",
  scripts: [],
  cases: [
    // model: six Map11 kills, unordered, with different raw aliases.
    m("model-six-kills-map11", live([
      kill("CHAOS", "bot", 540, { inhib: "Barracks_T2_R1" }), kill("ORDER", "mid", 540, { inhib: "Inhib_TOrder_C1_P1_9" }),
      kill("CHAOS", "top", 540), kill("ORDER", "bot", 540), kill("ORDER", "top", 540), kill("CHAOS", "mid", 540),
      kill("ORDER", "mid", 540, { inhib: "Barracks_T1_C1" }),
    ]), 600),

    // The latest event per team:lane wins, whatever the array order or id.
    m("latest-wins-a-then-b", live([kill("ORDER", "top", 100, { id: 9 }), kill("ORDER", "top", 200, { id: 1 })]), 250),
    m("latest-wins-b-then-a", live([kill("ORDER", "top", 200, { id: 1 }), kill("ORDER", "top", 100, { id: 9 })]), 250),
    m("higher-id-earlier-time-does-not-override",
      live([kill("ORDER", "top", 200, { id: 1 }), kill("ORDER", "top", 100, { id: 99 })]), 250),

    // Respawns.
    m("respawn-after-kill-ends", live([kill("ORDER", "top", 200), respawn("ORDER", "top", 210)]), 250),
    m("respawn-before-kill-in-array-ends", live([respawn("ORDER", "top", 210), kill("ORDER", "top", 200)]), 250),
    m("later-kill-restarts", live([kill("ORDER", "top", 200), respawn("ORDER", "top", 210), kill("ORDER", "top", 220)]), 250),
    m("other-lane-and-team-respawn-do-not-interfere",
      live([kill("ORDER", "top", 200), respawn("ORDER", "mid", 210), respawn("CHAOS", "top", 210)]), 250),
    m("equal-time-respawn-wins-kill-first", live([kill("ORDER", "top", 220), respawn("ORDER", "top", 220)]), 250),
    m("equal-time-respawn-wins-respawn-first", live([respawn("ORDER", "top", 220), kill("ORDER", "top", 220)]), 250),
    m("identical-duplicate-kills", live([kill("ORDER", "top", 220), kill("ORDER", "top", 220, { id: 5 })]), 250),

    // Label boundaries: ceil, no leading minute zero, never 0:00.
    ...[540, 570.5, 600, 780, 781, 839, 839.1, 839.5, 840, 841].map((now) =>
      m(`label-boundary-kill-540-now-${now}`, live([kill("ORDER", "top", 540)]), now)),

    // Map12: only mid, deadline time + 300.
    m("map12-only-mid", live12([
      kill("ORDER", "mid", 540), kill("CHAOS", "mid", 540), kill("ORDER", "top", 540), kill("CHAOS", "bot", 540),
    ]), 600),

    // Map gate: numeric mapNumber equal to mapId, no fallback.
    ...Object.entries({
      "map-14": { mapNumber: 14, mapId: 14 },
      "map-number-string": { mapNumber: "11", mapId: 11 },
      "both-strings": { mapNumber: "11", mapId: "11" },
      "map-number-undefined": { mapNumber: undefined },
      "map-number-null": { mapNumber: null },
      "11-vs-12": { mapNumber: 11, mapId: 12 },
      "12-vs-11": { mapNumber: 12, mapId: 11 },
      "map-id-undefined": { mapNumber: 11, mapId: undefined },
      "map-id-null": { mapNumber: 11, mapId: null },
      "both-nan": { mapNumber: NaN, mapId: NaN },
    }).map(([label, extra]) => m(`map-gate-${label}`, live([kill("ORDER", "mid", 540)], extra), 600)),
    m("map-gate-ok", live([kill("ORDER", "mid", 540)]), 600),

    // Invalid inputs yield nothing.
    m("in-game-false", live([kill("ORDER", "top", 540)], { inGame: false }), 600),
    m("in-game-string", live([kill("ORDER", "top", 540)], { inGame: "true" }), 600),
    m("in-game-undefined", live([kill("ORDER", "top", 540)], { inGame: undefined }), 600),
    m("events-null", live(null), 600),
    m("events-undefined", live(undefined), 600),
    m("events-array-like-object", live({ length: 1, 0: kill("ORDER", "top", 540) }), 600),
    m("live-null", null, 600),
    m("live-undefined", undefined, 600),
    ...[["nan", NaN], ["infinity", Infinity], ["minus-infinity", -Infinity], ["minus-1", -1], ["string", "600"], ["null", null]].map(
      ([label, now]) => m(`clock-${label}`, live([kill("ORDER", "top", 540)]), now)),
    ...(() => {
      const base = kill("ORDER", "top", 540);
      return Object.entries({
        "time-nan": { ...base, time: NaN }, "time-infinity": { ...base, time: Infinity }, "time-negative": { ...base, time: -1 },
        "time-future": { ...base, time: 601 }, "time-string": { ...base, time: "540" }, "time-null": { ...base, time: null },
        "name-prefix": { ...base, name: "InhibRespawningSoon" }, "name-suffix": { ...base, name: "InhibKilledX" },
        "team-lowercase": { ...base, inhibTeam: "order" }, "team-blue": { ...base, inhibTeam: "BLUE" },
        "team-null": { ...base, inhibTeam: null }, "lane-middle": { ...base, inhibLane: "middle" },
        "lane-uppercase": { ...base, inhibLane: "TOP" }, "lane-null": { ...base, inhibLane: null },
        "team-undefined": { ...base, inhibTeam: undefined }, "event-null": null, "event-number": 5, "event-string": "x",
        "raw-only": { id: 1, name: "InhibKilled", time: 540, inhib: "Barracks_T1_C1", inhibTeam: null, inhibLane: null },
        "raw-no-fields": { id: 1, name: "InhibKilled", time: 540, inhib: "Barracks_T1_C1" },
      }).map(([label, event]) => m(`junk-event-${label}`, live([event]), 600));
    })(),
    m("broken-event-does-not-stop-neighbours", live([{ ...kill("ORDER", "top", 540), time: NaN }, kill("CHAOS", "bot", 540)]), 600),
    m("respawn-for-unknown-target-ends-nothing",
      live([kill("ORDER", "top", 540), respawn(null, null, 560), respawn("ORDER", "x", 560)]), 600),
    m("future-respawn-is-ignored", live([kill("ORDER", "top", 540), respawn("ORDER", "top", 700)]), 600),
    m("kill-at-time-zero", live([kill("ORDER", "top", 0)]), 10),
    m("pure-history-mixed", live([kill("ORDER", "top", 540), respawn("CHAOS", "mid", 500), kill("CHAOS", "mid", 400)]), 600),
    m("pure-history-earlier-clock-is-empty", live([kill("ORDER", "top", 540), respawn("CHAOS", "mid", 500), kill("CHAOS", "mid", 400)]), 100),
    m("empty-history", live([]), 600),

    // render: Map11 text boxes from the 280-unit table.
    r("render-map11-standard", all11(), rect(1640, 800, 280, 280)),
    r("render-map11-scaled-q1-5", [timer("ORDER:top")], rect(1500, 660, 420, 420)),
    r("render-map11-dpi2-css", [timer("ORDER:top")], rect(820, 400, 140, 140)),
    r("render-map11-left-flip", [timer("ORDER:top")], rect(0, 800, 280, 280)),
    r("render-map11-negative-origin", [timer("ORDER:top")], rect(-100, 50, 280, 280)),
    r("render-map11-q2-shadow", [timer("ORDER:mid")], rect(100, 100, 560, 560)),
    r("render-map11-formula-dpi1", all11(), resolve(l11Origin, {}, 1)),
    r("render-map11-formula-dpi2", all11(), resolve(l11Origin, {}, 2)),
    r("render-map11-user-point-overrides-table", all11(), resolve(l11, cal11, 1)),

    // render: point anchors (Map12 measured and user profiles).
    r("render-map12-measured", [timer("ORDER:mid", { mapId: 12, anchorKey: "inhib:T1:C" }), timer("CHAOS:mid", { mapId: 12, anchorKey: "inhib:T2:C" })],
      resolve(l12Measured, {}, 1)),
    r("render-map12-user-dpi1", [timer("ORDER:mid", { mapId: 12, anchorKey: "inhib:T1:C" }), timer("CHAOS:mid", { mapId: 12, anchorKey: "inhib:T2:C" })],
      resolve(l12, cal12, 1)),
    r("render-map12-user-dpi2", [timer("ORDER:mid", { mapId: 12, anchorKey: "inhib:T1:C" }), timer("CHAOS:mid", { mapId: 12, anchorKey: "inhib:T2:C" })],
      resolve(l12, cal12, 2)),
    r("render-map12-without-point-draws-nothing", [timer("ORDER:mid", { mapId: 12 }), timer("CHAOS:mid", { mapId: 12 })],
      rect(1640, 800, 280, 280)),
    r("render-anchor-out-of-range-falls-back-on-map11", [timer("ORDER:top")],
      { css: { x: 0, y: 0, width: 280, height: 280 }, anchors: { "inhib:T1:L": { x: 1.01, y: 0.5 } } }),
    r("render-anchor-out-of-range-map12-draws-nothing", [timer("ORDER:top", { mapId: 12 })],
      { css: { x: 0, y: 0, width: 280, height: 280 }, anchors: { "inhib:T1:L": { x: 1.01, y: 0.5 } } }),

    // render: missing or unusable data clears everything.
    ...Object.entries({
      "no-timers": [[], rect(1640, 800, 280, 280)],
      "timers-null": [null, rect(1640, 800, 280, 280)],
      "timers-undefined": [undefined, rect(1640, 800, 280, 280)],
      "geometry-null": [all11(), null],
      "geometry-undefined": [all11(), undefined],
      "geometry-empty": [all11(), {}],
      "css-zero": [all11(), { css: { x: 0, y: 0, width: 0, height: 0 }, anchors: {} }],
      "css-nan": [all11(), { css: { x: NaN, y: 0, width: 280, height: 280 } }],
    }).map(([label, [timers, geometry]]) => r(`render-clears-${label}`, timers, geometry)),

    // render: corrupt rows and duplicates are dropped, nothing is invented.
    r("render-corrupt-rows-dropped", [
      null, 5, "x", timer("ORDER:mid", { mapId: 14 }), timer("ORDER:bot", { mapId: undefined }), timer("NOPE:top"), timer("ORDER:top:x"),
      timer("CHAOS:top", { remaining: 0 }), timer("CHAOS:mid", { remaining: -3 }), timer("CHAOS:bot", { remaining: NaN }),
      timer("CHAOS:bot", { remaining: Infinity }), timer("CHAOS:bot", { label: 240 }), timer("CHAOS:bot", { label: undefined }),
      timer("CHAOS:bot", { label: "" }), timer("CHAOS:bot", { anchorKey: undefined }),
      timer("ORDER:top"), { ...timer("ORDER:top"), label: "9:99" },
    ], rect(1640, 800, 280, 280)),
    r("render-only-corrupt-rows-hides", [
      null, timer("CHAOS:top", { remaining: 0 }), timer("CHAOS:bot", { label: "" }),
    ], rect(1640, 800, 280, 280)),
    r("render-label-is-plain-text", [timer("ORDER:top", { label: "<b>x</b>" })], rect(1640, 800, 280, 280)),
    r("render-changed-geometry-never-reuses-old-rect", all11(), rect(0, 0, 560, 560)),
    r("render-end-to-end-chaos-bot", [
      { key: "CHAOS:bot", team: "CHAOS", lane: "bot", mapId: 11, anchorKey: "inhib:T2:R", expiresAtGameTime: 840, remaining: 240, label: "4:00" },
    ], rect(1640, 800, 280, 280)),
  ],
};
