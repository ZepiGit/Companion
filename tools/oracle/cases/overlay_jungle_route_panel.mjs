// Golden cases for the static jungle route as the overlay shows it: the list
// `#jungle-route`, the minimap path `#jungle-route-minimap` with its ring, and
// the `get_jungle_route` requests behind them (companion-core
// `overlay::jungle_route` controller and view, companion-overlay panel).
//
// Nothing here computes a result. The real overlay page runs in jsdom
// (cases/_overlay_boot.mjs): overlay.html, overlay.js, jungle-route.js,
// minimap-geometry.js and the scripts they boot with. Only the application
// boundaries are driven: Tauri events and invokes, AppStorage, the monotonic
// and the wall clock, the window origin and its scale. `get_jungle_route`
// answers when an op says so, so a case decides which answer arrives when (or
// never). Ops:
//   live      { payload, stamp }  a `live` event; `stamp` sets observedAtUnixMs
//                                 to the wall clock of that moment (true) or
//                                 to that many ms before it (a number)
//   storage   { key, value }      an AppStorage change (null removes the key)
//   control   { enabled, revision } the master switch event
//   move      { on }              the `move-mode` event
//   key       { key, down }       a `global-key` edge
//   hidden    { value }           document.hidden flips, visibilitychange fires
//   advance   { ms }              both clocks move, due timers fire
//   advanceMono { ms }            only the monotonic clock moves: evidence
//                                 arrives later than its source says
//   window    { origin, dpr }     the window moved or rescaled
//   resolve   { call, response }  the `call`th get_jungle_route is answered
//   reject    { call }            the `call`th get_jungle_route fails
// Every op may carry `check: false`: the page draws only at its own events,
// while the shell evaluates the moment at every frame, so a bare clock move
// that lands on a boundary can leave the DOM as the last render drew it.
//
// One snapshot per op: the list (null while nothing of the route shows), the
// minimap path as the DOM carries it, whether the ring is a new element since
// the previous snapshot (a new element restarts its CSS animation), and the
// route requests the op caused.
//
// Cases record fn: "Date.__jungleRoutePanelOracle" with args [id, setup, ops];
// the runs happen at import time, the function only hands out the result.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";
import { boot, settle } from "./_overlay_boot.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(CASES_DIR, "..", "..", "..");

const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(join(ROOT, "tools", "preview", "fixtures.js"), "utf8"), sandbox, { filename: "tools/preview/fixtures.js" });
const fixtures = sandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;
const json = (value) => JSON.parse(JSON.stringify(value));

const num = (text) => parseFloat(text);
const attr = (node, name) => node.getAttribute(name);

// The list as the DOM carries it, or null while the route has no body.
function panelOf(host) {
  const body = host.querySelector(".jungle-route__body");
  if (!body) return null;
  const text = (selector) => body.querySelector(selector)?.textContent ?? null;
  return {
    title: text(".jungle-route__title"),
    static: text(".jungle-route__static"),
    rows: [...body.querySelectorAll(".jungle-route__step")].map((row) => ({
      campId: Number(row.dataset.campId),
      number: row.querySelector(".jungle-route__num").textContent,
      name: row.querySelector(".jungle-route__name").textContent,
      time: row.querySelector(".jungle-route__time").textContent,
    })),
    meta: [...body.querySelectorAll(".jungle-route__meta")].map((node) => node.textContent),
    note: text(".jungle-route__note"),
  };
}

function layerOf(host) {
  const svg = host.querySelector(".jungle-route__svg");
  const ring = host.querySelector(".jungle-route__ring");
  if (!svg || !ring) return null;
  return {
    links: [...svg.querySelectorAll(".jungle-route__link")].map((node) => ({
      x1: num(attr(node, "x1")), y1: num(attr(node, "y1")), x2: num(attr(node, "x2")), y2: num(attr(node, "y2")),
      stroke: attr(node, "stroke"), width: num(attr(node, "stroke-width")),
    })),
    dots: [...svg.querySelectorAll(".jungle-route__dot")].map((node) => ({
      step: Number(attr(node, "data-step")), x: num(attr(node, "cx")), y: num(attr(node, "cy")),
      radius: num(attr(node, "r")), fill: attr(node, "fill"),
    })),
    digits: [...svg.querySelectorAll(".jungle-route__digit")].map((node) => ({
      text: node.textContent, x: num(attr(node, "x")), y: num(attr(node, "y")),
      font: num(attr(node, "font-size")), outline: num(attr(node, "stroke-width")),
    })),
    ring: {
      left: num(ring.style.left), top: num(ring.style.top), size: num(ring.style.width),
      border: ring.style.border, from: num(ring.style.getPropertyValue("--jr-s0")),
    },
  };
}

async function run(setup, ops) {
  const calls = [];
  const app = boot({
    storage: setup.storage ?? {}, origin: setup.origin, dpr: setup.dpr, width: setup.width, height: setup.height,
    // The route answers by hand: the promise waits for a `resolve` or `reject` op.
    onInvoke(command, args) {
      if (command !== "get_jungle_route") return undefined;
      return new Promise((resolve, reject) => calls.push({ args: json(args), resolve, reject }));
    },
  });
  await settle();
  const panel = app.w.document.getElementById("jungle-route");
  const layer = app.w.document.getElementById("jungle-route-minimap");
  let previousRing = null;
  let reported = 0;
  const states = [];
  for (const op of ops) {
    if (op.op === "live") {
      // `stamp` true: observed now; a number: observed that many ms ago.
      const observed = app.clock.wall - (op.stamp === true ? 0 : op.stamp);
      app.emit("live", { ...json(op.payload), observedAtUnixMs: observed });
    } else if (op.op === "storage") app.setValue(op.key, op.value);
    else if (op.op === "control") app.emit("overlay-control", { enabled: op.enabled, revision: op.revision });
    else if (op.op === "move") app.emit("move-mode", { on: op.on });
    else if (op.op === "key") app.emit("global-key", { key: op.key, down: op.down });
    else if (op.op === "hidden") app.setHidden(op.value);
    else if (op.op === "advance") app.advance(op.ms);
    else if (op.op === "advanceMono") app.advance(op.ms, { wall: false });
    else if (op.op === "window") {
      Object.assign(app.view, {
        ...(op.dpr !== undefined ? { dpr: op.dpr } : {}),
        ...(op.origin !== undefined ? { origin: { ...op.origin } } : {}),
      });
      app.resize();
    } else if (op.op === "resolve") calls[op.call].resolve(json(op.response));
    else if (op.op === "reject") calls[op.call].reject(new Error("offline"));
    else throw new Error(`unknown jungle route oracle op ${op.op}`);
    await settle();
    const ring = layer.querySelector(".jungle-route__ring");
    const shown = layerOf(layer);
    states.push({
      panel: panelOf(panel),
      layer: shown,
      ringRestarted: shown ? ring !== previousRing : null,
      requests: calls.slice(reported).map((call) => call.args),
    });
    previousRing = shown ? ring : null;
    reported = calls.length;
  }
  app.close();
  return states;
}

const cases = [];
const addCase = (id, setup, ops) => cases.push({ id, setup, ops });

// The ops carry `check: false` where the case says so.
const op = (name, fields, check) => ({ op: name, ...fields, ...(check === false ? { check: false } : {}) });
const live = (payload, stamp = true, check) => op("live", { payload, stamp }, check);
const store = (key, value) => op("storage", { key, value });
const control = (enabled, revision) => op("control", { enabled, revision });
const move = (on) => op("move", { on });
const key = (name, down) => op("key", { key: name, down });
const hidden = (value) => op("hidden", { value });
const advance = (ms, check) => op("advance", { ms }, check);
const advanceMono = (ms) => op("advanceMono", { ms });
const windowOp = (change) => op("window", change);
const resolve = (call, response, check) => op("resolve", { call, response }, check);
const reject = (call) => op("reject", { call });

const ALWAYS = { mode: "always", key: "Tab" };
const ON = {
  jungleRoute_v1: "1",
  overlayHold_v1: JSON.stringify({ "jungle-route": ALWAYS }),
};

const response = (steps, fetchedAtUnixMs = 1792108800000) => ({
  status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs,
  steps: steps.map(([campId, expectedTime]) => ({ campId, expectedTime })),
});
const BLUE = fixtures.jungleRouteResponses.LeeSin.blue;
const RED = fixtures.jungleRouteResponses.LeeSin.red;
const UNAVAILABLE = { status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: 1792108800000, steps: [] };

// A live tick of the preview scenario; `me` patches the own player and `hud`
// the HUD. The observation time is stamped by the op.
function tick({ side = "blue", gameTime = 100, me, hud, ...rest } = {}) {
  const payload = json(fixtures.jungleRouteLive({ side, gameTime, observedAtUnixMs: 0, ...rest }));
  if (me) payload.players = payload.players.map((player) => (player.isMe ? { ...player, ...me } : player));
  if (hud) payload.hud = { ...payload.hud, ...hud };
  return payload;
}

// The route list and path for a ready route, the common start of many cases.
const ready = (extra = {}, answer = BLUE) => [live(tick(extra)), resolve(0, answer)];

addCase("blue-route-appears-with-the-answer", { storage: ON }, [live(tick()), resolve(0, BLUE)]);
addCase("red-route-appears-with-the-answer", { storage: ON }, [live(tick({ side: "red" })), resolve(0, RED)]);
addCase("nothing-shows-without-the-opt-in", { storage: { overlayHold_v1: ON.overlayHold_v1 } }, [live(tick()), advance(100)]);
addCase("opt-in-after-the-first-tick-requests-at-once", { storage: { overlayHold_v1: ON.overlayHold_v1 } }, [
  live(tick()), store("jungleRoute_v1", "1"), resolve(0, BLUE),
]);
addCase("ticks-keep-the-path-and-never-refetch", { storage: ON }, [
  ...ready(), advance(1000), live(tick({ gameTime: 101 })), advance(1000), live(tick({ gameTime: 102 })),
  advance(1000), live(tick({ gameTime: 103 })),
]);
addCase("the-route-ends-with-the-live-evidence-and-returns-with-a-tick", { storage: ON }, [
  ...ready(), advance(1200), advance(1), live(tick({ gameTime: 102 })),
]);
// The same tick again, with the observation time it first had: the live
// stream counts it as new, the route's own ledger does not renew its arrival.
addCase("a-replayed-tick-renews-nothing", { storage: ON }, [
  live(tick(), true), resolve(0, BLUE), advance(1000),
  live(tick(), 1000), advance(300),
]);
// The route's own ledger keeps the arrival of the first tick, whatever the
// live stream does with the replay: its arrival is 1200 ms old at the
// boundary (still shown) and 1201 ms a moment later (gone), while the live
// stream, renewed by the replay, is still fresh on both clocks.
addCase("a-replayed-tick-ages-by-its-first-arrival", { storage: ON }, [
  live(tick(), true), resolve(0, BLUE), advance(1000),
  live(tick(), 1000), advanceMono(200), advanceMono(1),
]);
addCase("the-arrival-of-a-tick-is-judged-on-the-monotonic-clock", { storage: ON }, [
  live(tick(), 0), resolve(0, BLUE), advanceMono(1200), advanceMono(1),
]);
// The source time of a tick may be 1200 ms old, not 1201, and never in the
// future (the clocks of the game process and the overlay may disagree).
addCase("a-tick-observed-1201-ms-ago-is-not-admitted-1200-ms-ago-is", { storage: ON }, [
  live(tick({ sessionKey: "edge-a" }), 1201), advance(100),
  live(tick({ sessionKey: "edge-b" }), 1200), resolve(0, BLUE),
  advance(1000), live(tick({ sessionKey: "edge-c", gameTime: 101 }), -1),
]);
addCase("an-unavailable-answer-shows-nothing-and-stays-quiet", { storage: ON }, [
  live(tick()), resolve(0, UNAVAILABLE), advance(1000), live(tick({ gameTime: 101 })), advance(1000),
  live(tick({ gameTime: 102 })),
]);
addCase("a-failed-request-shows-nothing-and-does-not-storm", { storage: ON }, [
  live(tick()), reject(0), advance(1000), live(tick({ gameTime: 101 })), advance(1000), live(tick({ gameTime: 102 })),
]);
addCase("an-invalid-answer-shows-nothing", { storage: ON }, [
  live(tick()), resolve(0, response([[4, 105], [99, 119]])),
]);
addCase("the-answer-waits-and-is-dropped-after-the-evidence-ran-out", { storage: ON }, [
  live(tick()), advance(1300), resolve(0, BLUE), live(tick({ gameTime: 101 })), resolve(1, BLUE),
]);
addCase("a-late-answer-of-the-old-session-stays-silent", { storage: ON }, [
  live(tick({ sessionKey: "preview-session-a" })), advance(1000),
  live(tick({ sessionKey: "preview-session-b", gameTime: 101 })),
  resolve(0, RED), resolve(1, BLUE),
]);
addCase("a-late-failure-of-the-old-session-stays-silent", { storage: ON }, [
  live(tick({ sessionKey: "preview-session-a" })), advance(1000),
  live(tick({ sessionKey: "preview-session-b", gameTime: 101 })),
  reject(0), resolve(1, BLUE),
]);
addCase("a-new-session-replaces-a-ready-route", { storage: ON }, [
  ...ready({ sessionKey: "preview-session-a" }), advance(1000),
  live(tick({ sessionKey: "preview-session-b", gameTime: 101 })), resolve(1, RED),
]);
addCase("a-failed-request-of-the-next-session-leaves-no-old-route", { storage: ON }, [
  ...ready({ sessionKey: "preview-session-a" }), advance(1000),
  live(tick({ sessionKey: "preview-session-b", gameTime: 101 })), reject(1),
]);
addCase("the-opt-out-clears-at-once-and-a-late-answer-revives-nothing", { storage: ON }, [
  live(tick()), store("jungleRoute_v1", "0"), resolve(0, BLUE), advance(1000), live(tick({ gameTime: 101 })),
  advance(100),
]);
addCase("the-opt-out-clears-a-ready-route", { storage: ON }, [
  ...ready(), store("jungleRoute_v1", "0"), advance(500), live(tick({ gameTime: 101 })),
]);
addCase("opting-in-again-needs-a-fresh-tick-and-asks-again", { storage: ON }, [
  ...ready(), store("jungleRoute_v1", "0"), store("jungleRoute_v1", "1"), live(tick({ gameTime: 101 })),
  resolve(1, BLUE),
]);
addCase("the-master-switch-clears-the-route-and-its-answer", { storage: ON }, [
  live(tick()), control(false, 1), resolve(0, BLUE), control(true, 2), live(tick({ gameTime: 101 })), resolve(1, BLUE),
]);
addCase("the-master-switch-off-then-on-asks-nothing-without-a-tick", { storage: ON }, [
  ...ready(), control(false, 1), control(true, 2), advance(500),
]);
addCase("a-new-champion-side-or-player-asks-again", { storage: ON }, [
  ...ready(), advance(1000), live(tick({ gameTime: 101, me: { championKey: "Diana" } })), resolve(1, UNAVAILABLE),
  advance(1000), live(tick({ gameTime: 102, side: "red" })), resolve(2, RED),
  advance(1000), live(tick({ gameTime: 103, side: "red", me: { key: "Other#EUW" } })), resolve(3, RED),
]);
addCase("the-game-clock-running-backwards-asks-again", { storage: ON }, [
  ...ready({ gameTime: 100 }), advance(1000), live(tick({ gameTime: 40 })), resolve(1, BLUE),
]);
addCase("no-smite-no-request", { storage: ON }, [
  live(tick({ me: { spells: ["SummonerFlash", "SummonerHeal"] } })), advance(1000),
  live(tick({ gameTime: 101, me: { spells: ["SummonerFlash"] } })),
]);
addCase("any-own-smite-variant-is-evidence", { storage: ON }, [
  live(tick({ me: { spells: ["SummonerFlash", "S12_SummonerSmiteAvatarOffensive"] } })), resolve(0, BLUE),
]);
addCase("smite-is-matched-for-the-own-player-and-without-case-folding", { storage: ON }, [
  live(tick({ me: { spells: ["SummonerFlash", "summonersmite"] } })), advance(1000),
  live(tick({ gameTime: 101, me: { spells: ["SummonerSmite", "SummonerSmite", "SummonerFlash"] } })),
]);
addCase("the-jungle-position-is-not-required", { storage: ON }, [
  live(tick({ me: { position: "TOP" } })), resolve(0, BLUE),
]);
addCase("only-an-exact-map-11-is-admitted", { storage: ON }, [
  live(tick({ mapNumber: "11" })), live(tick({ mapNumber: 12 })), live(tick({ mapNumber: null })),
  live(tick({ mapId: 12 })), advance(100),
  live(tick()), resolve(0, BLUE),
]);
addCase("an-unknown-team-is-not-red", { storage: ON }, [
  live(tick({ me: { team: "NEUTRAL" } })), advance(1000), live(tick({ gameTime: 101, me: { team: null } })),
]);
addCase("the-game-must-be-in-the-foreground", { storage: ON }, [
  ...ready(), advance(100), live(tick({ gameTime: 101, hud: { gameForeground: false } })),
  live(tick({ gameTime: 102 })),
]);
addCase("the-hold-key-opens-the-panel", { storage: { jungleRoute_v1: "1" } }, [
  ...ready(), key("Tab", true), key("Tab", false),
]);
addCase("a-custom-hold-key", { storage: { jungleRoute_v1: "1", overlayHold_v1: JSON.stringify({ "jungle-route": { mode: "hold", key: "F9" } }) } }, [
  ...ready(), key("Tab", true), key("F9", true), key("F9", false),
]);
addCase("move-mode-and-a-hidden-window-show-no-route", { storage: ON }, [
  ...ready(), move(true), move(false), hidden(true), hidden(false),
]);
addCase("the-route-follows-the-timeout-of-its-last-step", { storage: ON }, [
  live(tick({ gameTime: 205 })), resolve(0, response([[4, 160], [3, 120]])),
  advance(1000), live(tick({ gameTime: 205 })), advance(1000), live(tick({ gameTime: 205.001 })),
  advance(1000), live(tick({ gameTime: 210 })),
]);
addCase("an-answer-past-its-timeout-is-timed-out", { storage: ON }, [
  live(tick({ gameTime: 400 })), resolve(0, BLUE), advance(1000), live(tick({ gameTime: 401 })),
]);
addCase("a-single-step-has-no-link", { storage: ON }, [...ready({}, response([[4, 105]]))]);
addCase("a-six-step-route-keeps-its-order", { storage: ON }, [
  ...ready({}, response([[4, 105], [3, 119], [13, 152], [2, 165], [1, 200], [5, 250]])),
]);
addCase("times-round-up-to-whole-seconds", { storage: ON }, [
  ...ready({}, response([[4, 105.2], [3, 119.9], [13, 0], [2, 3599.1]])),
]);
addCase("the-fetch-time-is-an-iso-string-for-every-year-range", { storage: ON }, [
  ...ready({}, response([[4, 105]], 0)),
  advance(1000), live(tick({ gameTime: 101, sessionKey: "iso-1" })), resolve(1, response([[4, 105]], 951782400000)),
  advance(1000), live(tick({ gameTime: 102, sessionKey: "iso-2" })), resolve(2, response([[4, 105]], 253402300799999)),
  advance(1000), live(tick({ gameTime: 103, sessionKey: "iso-3" })), resolve(3, response([[4, 105]], 253402300800000)),
  advance(1000), live(tick({ gameTime: 104, sessionKey: "iso-4" })), resolve(4, response([[4, 105]], 8640000000000000)),
  advance(1000), live(tick({ gameTime: 105, sessionKey: "iso-5" })), resolve(5, response([[4, 105]], 8640000000000001)),
  advance(1000), live(tick({ gameTime: 106, sessionKey: "iso-6" })), resolve(6, response([[4, 105]], 1.5)),
]);
for (const lang of ["de", "es", "ko", "fr", "xx"]) {
  addCase(`language-${lang}`, { storage: { ...ON, uiLang_v1: lang } }, [...ready()]);
}
addCase("the-language-changes-the-texts-and-rebuilds-the-ring", { storage: ON }, [
  ...ready(), store("uiLang_v1", "de"), store("uiLang_v1", "ko"),
]);

// Geometry. The HUD of the preview is 1920x1080 at minimap scale 1000.
const CALIBRATION_KEY = "11:Default:1920:1080:1000:1000:0";
const saved = (rect, anchors = {}) => ({ [CALIBRATION_KEY]: { rect, anchors } });
const calibration = (entries) => store("minimapCalibration_v1", JSON.stringify(entries));
addCase("a-saved-minimap-frame-places-the-camps", { storage: { ...ON, minimapCalibration_v1: JSON.stringify(saved({ x: 1500, y: 700, width: 400, height: 380 })) } }, [
  ...ready(),
]);
addCase("a-saved-camp-anchor-wins-over-the-world-formula", {
  storage: { ...ON, minimapCalibration_v1: JSON.stringify(saved({ x: 1500, y: 700, width: 400, height: 380 }, { "jungle:OrderRedBuff1": { x: 0.5, y: 0.25 } })) },
}, [...ready()]);
addCase("a-saved-anchor-outside-the-frame-is-dropped-before-the-path-sees-it", {
  storage: { ...ON, minimapCalibration_v1: JSON.stringify(saved({ x: 1500, y: 700, width: 400, height: 380 }, { "jungle:OrderRedBuff1": { x: 1.5, y: 0.25 } })) },
}, [...ready()]);
addCase("an-invalid-saved-frame-blocks-every-fallback", {
  storage: { ...ON, minimapCalibration_v1: JSON.stringify(saved({ x: 1640, y: 800, width: 0, height: 280 })) },
}, [...ready()]);
addCase("an-unreadable-calibration-value-is-no-calibration", {
  storage: { ...ON, minimapCalibration_v1: "{not json" },
}, [...ready()]);
addCase("the-minimap-flip-mirrors-the-frame-not-the-camps", { storage: ON }, [
  ...ready({ hud: { flipMinimap: true } }),
]);
addCase("the-minimap-scale-and-global-scale-size-the-markers", { storage: ON }, [
  ...ready({ hud: { minimapScaleMilli: 100, globalScaleMilli: 100 } }),
  advance(1000), live(tick({ gameTime: 101, hud: { minimapScaleMilli: 2000, globalScaleMilli: 1000 } })),
]);
addCase("a-user-frame-from-the-calibration-tool-appears-without-a-tick", { storage: ON }, [
  ...ready(), calibration(saved({ x: 1500, y: 700, width: 400, height: 380 })), advance(100),
]);
addCase("the-window-origin-and-scale-move-the-path", { storage: ON }, [
  ...ready(), windowOp({ origin: { x: 100, y: 50 } }), windowOp({ dpr: 2 }),
  windowOp({ origin: { x: 0, y: 0 }, dpr: 1 }),
]);
addCase("a-second-monitor-with-a-negative-origin", {
  storage: ON, origin: { x: -2560, y: 0 }, dpr: 1.5, width: 1707, height: 960,
}, [
  ...ready({ hud: { gameClientRectPx: { x: -2560, y: 120, width: 2560, height: 1440 } } }),
]);
addCase("a-window-origin-that-is-not-known-yet", { storage: ON, origin: { x: NaN, y: 0 } }, [
  ...ready(), windowOp({ origin: { x: 0, y: 0 } }),
]);

const results = new Map();
for (const { id, setup, ops } of cases) {
  // The args the golden records are exactly what the Rust test replays,
  // including the keys `undefined` dropped and NaN read as null.
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, await run(wire.setup, wire.ops));
}

FixedDate.__jungleRoutePanelOracle = (id) => results.get(id);

export default {
  module: "overlay_jungle_route_panel",
  scripts: [],
  cases: cases.map(({ id, setup, ops }) => ({ id, fn: "Date.__jungleRoutePanelOracle", args: [id, setup, ops] })),
};
