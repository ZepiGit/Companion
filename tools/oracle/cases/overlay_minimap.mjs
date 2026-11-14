// Golden cases for the minimap layer of the overlay (companion-core
// `overlay::minimap_layer` and `overlay::minimap_tool`): the legacy marker
// layer `#minimap-timers` with its native bridge frame, the observed
// inhibitor layer `#inhibitor-timers`, the heal relic layer
// `#aram-heal-timers` and the calibration tool `#minimap-tool` with its
// frame and target buttons.
//
// Nothing here computes a result. The real overlay page runs in jsdom: the
// real ui/overlay.html, shared.js, i18n.js, dom.js, overlay-control.js,
// minimap-geometry.js, minimap-timers.js, inhibitor-timers.js,
// aram-heal-timers.js and overlay.js (plus the scripts overlay.js boots
// with), the same chain ui/tests/overlay-w2-integration.test.mjs loads. Only
// the app boundaries are driven: Tauri events and invokes, AppStorage, the
// monotonic and the wall clock, the window origin and its scale. jsdom has
// no layout, so the calibration frame answers getBoundingClientRect with the
// box its inline style sets (it is absolutely positioned on a body at 0,0),
// and pointer capture is a no-op.
//
// A case is { id, fn: "Date.__minimapOracle", args: [id, setup, ops] }:
//
//   setup   { storage, origin: {x, y}, dpr, master }
//   ops     live       { payload, stamp }  a `live` event; `stamp` sets
//                                          observedAtUnixMs to the wall clock
//           relic      { payload, stamp }  a `relic-timers` event
//           storage    { key, value }      a change from another window
//                                          (value null removes the key)
//           key        { key, down }       a `global-key` edge
//           move       { on }              a `move-mode` event
//           master     { enabled, revision } an `overlay-control` event
//           advance    { ms }              both clocks move, due timers fire
//           advanceWall { ms }             only the wall clock moves
//           rejectPublish { value }        publish invokes fail from now on
//           click      { id }              a tool button is clicked
//           select     { value }           the target select changes
//           input      { id, value }       a tool input is typed into
//           target     { id }              a target button is clicked
//           pointer    { type, x, y, resize } pointerdown/move/up on the
//                                          frame (resize: on its handle)
//   Every op may carry `check: false`: the page renders only on its own
//   events, so a bare clock move that lands on a boundary leaves the DOM as
//   the last render drew it, while a shell that paints every frame shows the
//   new moment. The Rust replay skips the comparison there and compares the
//   published frames cumulatively at the next checked op.
//
// The result is one snapshot per op: the markers, both observed layers with
// their host boxes, the tool (null while hidden), every
// publish_native_overlay_minimap frame and set_overlay_move_mode call since
// the previous op, and the two minimap storage values.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { runInContext } from "node:vm";
import { JSDOM } from "jsdom";
import { FixedDate } from "../load-ui.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const read = (rel) => readFileSync(join(ROOT, rel), "utf8");
const HTML = read("ui/overlay.html");
const CATALOG = JSON.parse(read("ui/tests/fixtures/items-preview-16.18.1.json"));
// ui/storage.js ENTRYPOINTS.overlay without theme and jungle tracker, as in
// ui/tests/overlay-w2-integration.test.mjs.
const CHAIN = ["shared.js", "i18n.js", "dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js",
  "minimap-timers.js", "item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "overlay.js"];
const SOURCES = Object.fromEntries(CHAIN.map((name) => [name, read(`ui/${name}`)]));
const settle = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); };

function boot({ storage = {}, origin = { x: 0, y: 0 }, dpr = 1, master = true } = {}) {
  const dom = new JSDOM(HTML, { runScripts: "outside-only", pretendToBeVisual: true, url: "http://localhost/overlay.html" });
  const w = dom.window;
  const run = (code, filename) => runInContext(code, dom.getInternalVMContext(), { filename });
  const clock = { mono: 1_000, wall: 1_800_000_000_000 };
  const timers = new Map();
  let timerId = 0;
  w.performance.now = () => clock.mono;
  w.Date.now = () => clock.wall;
  w.setTimeout = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + Math.max(0, ms), fn }); return id; };
  w.clearTimeout = (id) => { timers.delete(id); };
  const advance = (ms) => {
    const end = clock.mono + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at || a[0] - b[0])[0];
      if (!due) break;
      clock.wall += due[1].at - clock.mono;
      clock.mono = due[1].at;
      timers.delete(due[0]);
      due[1].fn();
    }
    clock.wall += end - clock.mono;
    clock.mono = end;
  };
  Object.defineProperty(w, "devicePixelRatio", { configurable: true, get: () => dpr });
  Object.defineProperty(w, "innerWidth", { configurable: true, get: () => 1920 });
  Object.defineProperty(w, "innerHeight", { configurable: true, get: () => 1080 });
  const values = new Map(Object.entries({ itemProgress_v1: "0", skills_v1: "0", ...storage }));
  const changes = new w.EventTarget();
  const setValue = (key, value) => {
    if (value === null) values.delete(key); else values.set(key, String(value));
    const event = new w.Event("change");
    Object.assign(event, { key, newValue: value });
    changes.dispatchEvent(event);
  };
  w.AppStorage = {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => setValue(key, value),
    removeItem: (key) => setValue(key, null),
    addEventListener: (...args) => changes.addEventListener(...args),
    removeEventListener: (...args) => changes.removeEventListener(...args),
    async flush() {},
  };
  const listeners = new Map();
  const calls = [];
  let rejectPublish = false;
  const emit = (event, payload) => { for (const cb of [...(listeners.get(event) || [])]) cb({ event, payload }); };
  w.__TAURI__ = {
    event: {
      async listen(event, cb) {
        const set = listeners.get(event) || new Set();
        set.add(cb);
        listeners.set(event, set);
        return () => set.delete(cb);
      },
    },
    core: {
      async invoke(command, args) {
        calls.push({ command, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
        if (command === "get_overlay_control") return { enabled: master, revision: 0 };
        if (command === "publish_native_overlay_minimap" && rejectPublish) throw new Error("evidence_obsolete");
        return null;
      },
    },
    window: {
      getCurrentWindow: () => ({
        innerPosition: async () => ({ ...origin }), scaleFactor: async () => dpr,
        onMoved() {}, onScaleChanged() {},
      }),
    },
  };
  for (const name of CHAIN) {
    if (name === "overlay.js") {
      // Catalogue loading is network; the minimap layer does not read it.
      run("LolData.load = () => {};", "oracle:load");
      w.LolData.items = w.LolData.normalizeItemData(CATALOG.dataDragon, null, CATALOG.dataDragon.version, "en_US").items;
    }
    run(SOURCES[name] + (name === "shared.js" ? "\nwindow.LolData = LolData;" : name === "i18n.js" ? "\nwindow.I18N = I18N;" : ""), `ui/${name}`);
  }
  const $ = (sel) => w.document.querySelector(sel);
  const frameBox = $("#minimap-calibration");
  const px = (value) => parseFloat(value);
  frameBox.getBoundingClientRect = () => {
    const left = px(frameBox.style.left), top = px(frameBox.style.top);
    const width = px(frameBox.style.width), height = px(frameBox.style.height);
    return { left, top, width, height, x: left, y: top, right: left + width, bottom: top + height };
  };
  frameBox.setPointerCapture = () => {};
  frameBox.hasPointerCapture = () => true;
  frameBox.releasePointerCapture = () => {};
  return {
    w, $, clock, advance, emit, calls, values, setValue, frameBox,
    setRejectPublish(value) { rejectPublish = value; },
    close() { w.dispatchEvent(new w.Event("pagehide")); w.close(); },
  };
}

// "rgb(r, g, b)" back to the "#RRGGBB" the scripts wrote.
function hex(rgb) {
  const m = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(rgb);
  if (!m) return rgb;
  return `#${m.slice(1).map((n) => Number(n).toString(16).padStart(2, "0")).join("").toUpperCase()}`;
}

// "dxpx dypx 0px color, …" as [[dx, dy], …] plus the colour of the layers.
function shadow(text) {
  const layers = text.split(/,(?![^(]*\))/).map((part) => part.trim()).filter(Boolean);
  const parsed = layers.map((layer) => {
    const m = /^(-?[\d.e-]+)px (-?[\d.e-]+)px 0(?:px)? (.+)$/.exec(layer);
    if (!m) throw new Error(`oracle: unreadable text-shadow layer ${layer}`);
    return { offset: [parseFloat(m[1]), parseFloat(m[2])], color: hex(m[3]).toUpperCase() };
  });
  const colors = [...new Set(parsed.map((layer) => layer.color))];
  return { offsets: parsed.map((layer) => layer.offset), color: colors.length === 1 ? colors[0] : colors };
}

function host(node) {
  return { left: parseFloat(node.style.left), top: parseFloat(node.style.top),
    width: parseFloat(node.style.width), height: parseFloat(node.style.height) };
}

function capture(h, since) {
  const { $, w } = h;
  const all = (sel) => [...w.document.querySelectorAll(sel)];
  const markers = all("#minimap-timers .minimap-timer").map((node) => ({
    id: node.dataset.markerId, text: node.textContent, source: node.dataset.source, kind: node.dataset.kind,
    title: node.title, left: parseFloat(node.style.left), top: parseFloat(node.style.top),
  }));
  const inhibHost = $("#inhibitor-timers");
  const inhibitors = inhibHost.hidden ? null : {
    host: host(inhibHost),
    spans: all("#inhibitor-timers .inhibitor-timer").map((node) => ({
      key: node.dataset.key, text: node.textContent, left: parseFloat(node.style.left), top: parseFloat(node.style.top),
      width: parseFloat(node.style.width), transform: node.style.transform, fontSize: parseFloat(node.style.fontSize),
      color: hex(node.style.color), shadow: shadow(node.style.textShadow),
    })),
  };
  const healHost = $("#aram-heal-timers");
  const heals = healHost.hidden ? null : {
    host: host(healHost),
    spans: all("#aram-heal-timers .aram-heal-timer").map((node) => ({
      id: node.dataset.relicId, text: node.textContent, left: parseFloat(node.style.left), top: parseFloat(node.style.top),
      fontSize: parseFloat(node.style.fontSize), color: hex(node.style.color), shadow: shadow(node.style.textShadow),
    })),
  };
  const tool = $("#minimap-tool");
  const status = tool.querySelector(".minimap-status");
  const select = $("#minimap-target");
  const input = (id) => $(`#${id}`);
  const frame = h.frameBox;
  const toolView = tool.hidden ? null : {
    status: { key: status.dataset.i18n ?? null, text: status.textContent },
    options: [...select.options].map((option) => ({ value: option.value, label: option.textContent })),
    value: select.value,
    fields: ["x", "y", "width", "height"].map((key) => input(`minimap-${key}`).value),
    fieldsDisabled: ["x", "y", "width", "height"].map((key) => input(`minimap-${key}`).disabled),
    saveDisabled: $("#minimap-save").disabled,
    anchorDisabled: $("#minimap-anchor").disabled,
    startHidden: $("#minimap-start").hidden,
    startDisabled: $("#minimap-start").disabled,
    durationHidden: $("#minimap-duration").hidden,
    duration: $("#minimap-duration").value,
    frame: frame.hidden ? null : { ...host(frame), label: frame.getAttribute("aria-label") },
    targets: all(".minimap-target-layer .minimap-target").map((node) => ({
      id: node.dataset.target, label: node.textContent, left: parseFloat(node.style.left), top: parseFloat(node.style.top),
    })),
  };
  const fresh = h.calls.slice(since);
  return {
    markers, inhibitors, heals, tool: toolView,
    published: fresh.filter((c) => c.command === "publish_native_overlay_minimap").map((c) => c.args.frame),
    finished: fresh.filter((c) => c.command === "set_overlay_move_mode").map((c) => c.args),
    storage: {
      calibration: h.values.get("minimapCalibration_v1") ?? null,
      duration: h.values.get("minimapDuration_v1") ?? null,
    },
  };
}

async function apply(h, op) {
  const { $, w } = h;
  switch (op.op) {
    case "live":
    case "relic": {
      const payload = op.payload === null ? null : { ...op.payload };
      if (op.stamp) payload.observedAtUnixMs = h.clock.wall;
      h.emit(op.op === "live" ? "live" : "relic-timers", payload);
      break;
    }
    case "storage": h.setValue(op.key, op.value); break;
    case "key": h.emit("global-key", { key: op.key, down: op.down }); break;
    case "move": h.emit("move-mode", { on: op.on }); break;
    case "master": h.emit("overlay-control", { enabled: op.enabled, revision: op.revision }); break;
    case "advance": h.advance(op.ms); break;
    case "advanceWall": h.clock.wall += op.ms; break;
    case "rejectPublish": h.setRejectPublish(op.value); break;
    case "click": $(`#${op.id}`).click(); break;
    case "select": {
      const select = $("#minimap-target");
      select.value = op.value;
      select.dispatchEvent(new w.Event("change", { bubbles: true }));
      break;
    }
    case "input": {
      const node = $(`#${op.id}`);
      node.value = op.value;
      node.dispatchEvent(new w.Event("input", { bubbles: true }));
      break;
    }
    case "target": $(`.minimap-target[data-target="${op.id}"]`).click(); break;
    case "pointer": {
      const event = new w.MouseEvent(op.type, { clientX: op.x, clientY: op.y, button: 0, bubbles: true, cancelable: true });
      Object.defineProperty(event, "pointerId", { value: 1 });
      const target = op.resize && op.type === "pointerdown" ? h.frameBox.querySelector(".minimap-resize") : h.frameBox;
      target.dispatchEvent(event);
      break;
    }
    default: throw new Error(`oracle: unknown minimap op ${op.op}`);
  }
  await settle();
}

async function play(setup, ops) {
  const h = boot(setup);
  await settle();
  const snapshots = [];
  try {
    for (const op of ops) {
      const since = h.calls.length;
      await apply(h, op);
      snapshots.push(capture(h, since));
    }
  } finally {
    h.close();
  }
  return snapshots;
}

// ---- fixtures: compact payloads in the shape live_client.rs emits ----

const HUD11 = { gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 }, gameForeground: true, flipMinimap: false,
  minimapScaleMilli: 1000, globalScaleMilli: 1000 };
const HUD12 = { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 }, gameForeground: true, flipMinimap: false,
  minimapScaleMilli: 1470, globalScaleMilli: 550 };
const KEY11 = "11:Default:1920:1080:1000:1000:0";
const KEY12 = "12:Default:2560:1440:1470:550:0";
const binding = (gameId, sessionKey, client) => ({ gameId, sessionKey, observedAtUnixMs: 1_800_000_000_000,
  gameClientRectPx: { ...client } });
function live(base, extra) {
  const { hud, ...rest } = extra;
  return { ...base, hud: hud === null ? null : { ...base.hud, ...(hud || {}) }, ...rest };
}
const sr = (extra = {}) => live({
  inGame: true, gameId: 4101, sessionKey: "sr-a", gameTime: 900, gameMode: "CLASSIC", mapId: 11, mapNumber: 11,
  queueId: 420, mapTerrain: "Default", timerHistoryComplete: true, team: "ORDER", players: [], events: [],
  evidenceBinding: binding(4101, "sr-a", HUD11.gameClientRectPx), hud: HUD11,
}, extra);
const aram = (extra = {}) => live({
  inGame: true, gameId: 4201, sessionKey: "aram-a", gameTime: 150, gameMode: "ARAM", mapId: 12, mapNumber: 12,
  queueId: 450, mapTerrain: "Default", timerHistoryComplete: true, team: "ORDER", players: [], events: [],
  evidenceBinding: binding(4201, "aram-a", HUD12.gameClientRectPx), hud: HUD12,
}, extra);
const kill = (id, name, time, more = {}) => ({ id, name, time, dragon: "", inhib: "", killerTeam: null,
  inhibTeam: null, inhibLane: null, ...more });
const BARON = kill(10, "BaronKill", 800, { killerTeam: "ORDER" });
const DRAGON = kill(11, "DragonKill", 700, { dragon: "Fire", killerTeam: "ORDER" });
const ELDER = kill(12, "DragonKill", 760, { dragon: "Elder", killerTeam: "CHAOS" });
const inhib = (id, team, lane, time, name = "InhibKilled") => kill(id, name, time, {
  inhib: `Barracks_${team === "ORDER" ? "T1" : "T2"}_${lane}`, killerTeam: team === "ORDER" ? "CHAOS" : "ORDER",
  inhibTeam: team, inhibLane: lane });
const INHIB_SR = [inhib(20, "CHAOS", "top", 700), inhib(21, "ORDER", "bot", 650), inhib(22, "ORDER", "mid", 300),
  inhib(23, "ORDER", "mid", 600, "InhibRespawned")];
const INHIB_ARAM = [inhib(30, "CHAOS", "mid", 100), inhib(31, "ORDER", "mid", 60), inhib(32, "ORDER", "mid", 90, "InhibRespawned")];
const relicRow = (id, state, pickupGameTime = null, nextSpawnGameTime = null, assumption = null) =>
  ({ id, state, pickupGameTime, nextSpawnGameTime, assumption });
const absent = (id, pickup) => relicRow(id, "absent", pickup, pickup + 92.5, "wiki-beam-2.5s");
const relics = (rows) => ["heal:1", "heal:2", "heal:3", "heal:4"].map((id) => rows[id] ?? relicRow(id, "present"));
const snapshot = (revision, rows, extra = {}) => ({ schemaVersion: 1, sessionKey: "aram-a", revision, status: "tracking",
  reason: null, relics: relics(rows), observedAtUnixMs: null, ...extra });
const always = (...ids) => JSON.stringify(Object.fromEntries(ids.map((id) => [id, { mode: "always", key: "Tab" }])));
const held = (entries) => JSON.stringify(Object.fromEntries(Object.entries(entries).map(([id, key]) =>
  [id, key === "always" ? { mode: "always", key: "Tab" } : { mode: "hold", key }])));
const calibration = (entries) => JSON.stringify(entries);
const FRAME11 = { rect: { x: 1640, y: 800, width: 280, height: 280 }, anchors: {} };
const OPEN = { overlayHold_v1: always("timers", "inhibitors") };

const op = {
  live: (payload, more = {}) => ({ op: "live", payload, stamp: true, ...more }),
  liveRaw: (payload) => ({ op: "live", payload, stamp: false }),
  relic: (payload, more = {}) => ({ op: "relic", payload, stamp: true, ...more }),
  storage: (key, value) => ({ op: "storage", key, value }),
  key: (key, down) => ({ op: "key", key, down }),
  move: (on) => ({ op: "move", on }),
  master: (enabled, revision) => ({ op: "master", enabled, revision }),
  advance: (ms, more = {}) => ({ op: "advance", ms, ...more }),
  advanceWall: (ms, more = {}) => ({ op: "advanceWall", ms, ...more }),
  reject: (value) => ({ op: "rejectPublish", value }),
  click: (id) => ({ op: "click", id }),
  select: (value) => ({ op: "select", value }),
  input: (id, value) => ({ op: "input", id, value }),
  target: (id) => ({ op: "target", id }),
  pointer: (type, x, y, resize = false) => ({ op: "pointer", type, x, y, resize }),
};

const cases = [];
const addCase = (id, setup, ops) => cases.push({ id, setup: { storage: OPEN, origin: { x: 0, y: 0 }, dpr: 1, master: true, ...setup }, ops });

// ---- the legacy marker layer and its bridge frame ----

// The Map11 formula unlocks no legacy marker (minimap-timers.js:104): the
// frame goes out empty, the observed inhibitor boxes still draw.
addCase("markers-map11-uncalibrated-formula", {}, [
  op.live(sr({ events: [BARON, DRAGON, ...INHIB_SR] })),
  op.live(sr({ gameTime: 901, events: [BARON, DRAGON, ...INHIB_SR] })),
]);
// A saved frame: dragon and baron from the strict drake history, at the
// world points of their pits.
addCase("markers-map11-calibrated", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: [BARON, DRAGON] })),
  op.live(sr({ gameTime: 901, events: [BARON, DRAGON] })),
  op.live(sr({ gameTime: 902, events: [BARON, DRAGON, ELDER] })),
  // An incomplete drake history drops the dragon, never guesses it.
  op.live(sr({ gameTime: 903, timerHistoryComplete: false, events: [BARON, DRAGON] })),
  // Swiftplay and an unverified terrain have no automatic markers.
  op.live(sr({ gameTime: 904, gameMode: "SWIFTPLAY", events: [BARON, DRAGON] })),
  op.live(sr({ gameTime: 905, mapTerrain: "Other", events: [BARON, DRAGON] })),
  op.live(sr({ gameTime: 906, events: [BARON, DRAGON] })),
  // Expired: baron at 800 + 360.
  op.live(sr({ gameTime: 1160, events: [BARON, DRAGON] })),
]);
// User point anchors win over the world points; inhibitors use theirs.
addCase("markers-map11-point-anchors", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: {
  rect: { x: 1600, y: 760, width: 300, height: 300 },
  anchors: { "dragon-pit": { x: 0.5, y: 0.5 }, "inhib:T2:L": { x: 0.7, y: 0.2 }, "baron-pit": { x: 2, y: 0.5 } },
} }) } }, [
  op.live(sr({ events: [BARON, DRAGON, ...INHIB_SR] })),
  op.storage("uiLang_v1", "ko"),
]);
// Map 12 has neither pits nor manual camps: an empty frame.
addCase("markers-map12-measured", {}, [
  op.live(aram({ events: [BARON, DRAGON, ...INHIB_ARAM] })),
]);
// The marker frame is fresh strictly below 1200 ms (minimap-timers.js:116),
// the inhibitor layer up to and including it (overlay.js:955).
addCase("markers-ttl-is-strict", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: [BARON, ...INHIB_SR] })),
  op.advance(1199),
  op.storage("uiAnim_v1", "1"),
  op.advance(1, { check: false }),
  op.storage("uiAnim_v1", "0"),
  op.advance(1),
  op.live(sr({ gameTime: 902, events: [BARON, ...INHIB_SR] })),
  // The Unix half: received now, observed 1200 ms ago.
  op.advanceWall(1200, { check: false }),
  op.storage("uiAnim_v1", "1"),
]);
// Switch, hold, master and move mode on the marker frame.
addCase("markers-gates", { storage: { overlayHold_v1: held({ timers: "Tab", inhibitors: "X" }),
  minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: [BARON] })),
  op.key("Tab", true),
  op.storage("timers_v1", "0"),
  op.storage("timers_v1", "1"),
  op.key("Tab", false),
  op.move(true),
  op.live(sr({ gameTime: 901, events: [BARON] })),
  op.move(false),
  op.key("Tab", true),
  op.master(false, 5),
  op.live(sr({ gameTime: 902, events: [BARON] })),
  op.master(true, 6),
  op.key("Tab", true),
  op.live(sr({ gameTime: 903, events: [BARON] })),
]);
// No evidence binding, no publish; a rejected publish sends the same frame
// again at the next render; an unchanged frame is sent once.
addCase("bridge-binding-dedupe-reject", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ evidenceBinding: null, events: [BARON] })),
  op.live(sr({ events: [BARON] })),
  op.storage("uiAnim_v1", "1"),
  op.reject(true),
  op.live(sr({ gameTime: 901, events: [BARON] })),
  op.reject(false),
  op.storage("uiAnim_v1", "0"),
  op.storage("uiAnim_v1", "1"),
  op.live(sr({ gameTime: 901, events: [BARON], evidenceBinding: binding(4101, "sr-a", { x: 0, y: 0, width: 1920, height: 1080 }) })),
]);
// The desktop origin and the scale of the overlay window move the badges,
// never the frame (desktop pixels).
addCase("markers-origin-and-scale", { origin: { x: -1920, y: 40 }, dpr: 1.5,
  storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ hud: { gameClientRectPx: { x: -1920, y: 40, width: 1920, height: 1080 } },
    evidenceBinding: binding(4101, "sr-a", { x: -1920, y: 40, width: 1920, height: 1080 }), events: [BARON, DRAGON, ...INHIB_SR] })),
]);

// ---- manual camps ----

addCase("manual-camp-start-and-session", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: [BARON] })),
  op.move(true),
  op.select("jungle:OrderBlueBuff1"),
  op.input("minimap-duration", "90"),
  op.click("minimap-start"),
  op.move(false),
  op.live(sr({ gameTime: 910, events: [BARON] })),
  op.live(sr({ gameTime: 990, events: [BARON] })),
  // The game clock runs backwards within the session: manual timers end.
  op.live(sr({ gameTime: 989, events: [BARON] })),
  op.move(true),
  op.target("jungle:ChaosRedBuff1"),
  op.move(false),
  op.live(sr({ gameTime: 995, events: [BARON] })),
  // A new session ends them too.
  op.live(sr({ gameId: 4102, sessionKey: "sr-b", gameTime: 996, events: [BARON],
    evidenceBinding: binding(4102, "sr-b", HUD11.gameClientRectPx) })),
]);
// The order of the markers follows the start order; a camp that expired and
// is started again goes to the end, a running one keeps its place.
addCase("manual-camp-order", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }),
  minimapDuration_v1: "30" } }, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.target("jungle:OrderWolves1"),
  op.input("minimap-duration", "60"),
  op.target("jungle:ChaosWolves1"),
  op.live(sr({ gameTime: 935, events: [] })),
  op.input("minimap-duration", "120"),
  op.target("jungle:OrderWolves1"),
  op.target("jungle:ChaosWolves1"),
  op.live(sr({ gameTime: 936, events: [] })),
  op.click("minimap-clear"),
]);
// Starting needs fresh evidence, a saved frame, a manual target and a whole
// duration in 1..3600.
addCase("manual-camp-start-missing", {}, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.select("jungle:OrderGolems1"),
  op.input("minimap-duration", "90"),
  op.click("minimap-start"),
  op.click("minimap-save"),
  op.input("minimap-duration", ""),
  op.click("minimap-start"),
  op.input("minimap-duration", "4000"),
  op.click("minimap-start"),
  op.input("minimap-duration", "1.5"),
  op.click("minimap-start"),
  op.input("minimap-duration", "1e1"),
  op.click("minimap-start"),
  op.advance(1300, { check: false }),
  op.input("minimap-duration", "45"),
  op.click("minimap-start"),
  op.live(sr({ gameTime: 902, events: [] })),
  op.click("minimap-start"),
]);

// ---- the observed inhibitor layer ----

addCase("inhibitors-map11-formula", {}, [
  op.live(sr({ events: INHIB_SR })),
  op.live(sr({ gameTime: 949.5, events: INHIB_SR })),
  op.live(sr({ gameTime: 950, events: INHIB_SR })),
  op.storage("uiLang_v1", "de"),
]);
addCase("inhibitors-map11-user-point", { storage: { ...OPEN, minimapCalibration_v1: calibration({ [KEY11]: {
  rect: { x: 1500, y: 660, width: 420, height: 420 }, anchors: { "inhib:T1:R": { x: 0.25, y: 0.75 } } } }) } }, [
  op.live(sr({ events: INHIB_SR })),
]);
addCase("inhibitors-map12-measured", { dpr: 2, origin: { x: 100, y: 50 } }, [
  op.live(aram({ events: INHIB_ARAM, hud: { gameClientRectPx: { x: 100, y: 50, width: 2560, height: 1440 } } })),
  op.live(aram({ gameMode: "KIWI", queueId: 2400, events: INHIB_ARAM, hud: { gameClientRectPx: { x: 100, y: 50, width: 2560, height: 1440 } } })),
  // Another HUD key on Map12 has no profile: nothing, no fallback.
  op.live(aram({ events: INHIB_ARAM, hud: { minimapScaleMilli: 1000, gameClientRectPx: { x: 100, y: 50, width: 2560, height: 1440 } } })),
]);
addCase("inhibitors-gates", { storage: { overlayHold_v1: held({ timers: "always", inhibitors: "X" }) } }, [
  op.live(sr({ events: INHIB_SR })),
  op.key("X", true),
  op.storage("inhibitors_v1", "0"),
  op.storage("inhibitors_v1", "1"),
  op.live(sr({ events: INHIB_SR, hud: { gameForeground: false } })),
  op.live(sr({ events: INHIB_SR, mapNumber: null })),
  op.live(sr({ events: INHIB_SR, queueId: 1700 })),
  op.live(sr({ events: INHIB_SR })),
  op.live(sr({ gameTime: 899, events: INHIB_SR })),
  op.live(sr({ gameTime: 899, events: INHIB_SR })),
  op.move(true),
  op.move(false),
  op.advance(1200, { check: false }),
  op.storage("uiAnim_v1", "1"),
  op.advance(1),
  op.live({ ...sr({ events: INHIB_SR }), observedAtUnixMs: 1_900_000_000_000 }, { stamp: false }),
]);

// ---- the heal relic layer ----

addCase("heals-map12-measured", { storage: { overlayHold_v1: always("timers") } }, [
  op.live(aram()),
  op.relic(snapshot(1, { "heal:1": absent("heal:1", 110), "heal:3": absent("heal:3", 80) })),
  op.live(aram({ gameTime: 172.5 })),
  op.live(aram({ gameTime: 173.5 })),
  // A paused game holds the number; no clock of its own.
  op.live(aram({ gameTime: 173.5 })),
  // Back to present ends the countdown at once (only present → absent counts).
  op.relic(snapshot(2, { "heal:3": absent("heal:3", 80) })),
  op.relic(snapshot(3, { "heal:1": relicRow("heal:1", "unknown") })),
  // A duplicate or older revision renews nothing.
  op.relic(snapshot(3, { "heal:1": absent("heal:1", 160) })),
  op.relic(snapshot(4, { "heal:1": absent("heal:1", 160), "heal:2": relicRow("heal:2", "present", 150, 242.5, "wiki-beam-2.5s") })),
  op.relic(snapshot(5, { "heal:1": absent("heal:1", 160) }, { sessionKey: "other" })),
  op.relic(snapshot(6, { "heal:1": absent("heal:1", 160) }, { status: "waiting" })),
  op.relic(snapshot(7, { "heal:1": { ...absent("heal:1", 160), nextSpawnGameTime: 250 } })),
]);
addCase("heals-origin-dpi", { dpr: 2, origin: { x: -2560, y: -200 }, storage: { overlayHold_v1: always("timers") } }, [
  op.live(aram({ hud: { gameClientRectPx: { x: -2560, y: 0, width: 2560, height: 1440 } } })),
  op.relic(snapshot(1, { "heal:1": absent("heal:1", 110), "heal:2": absent("heal:2", 100), "heal:4": absent("heal:4", 140) })),
]);
addCase("heals-user-profile", { storage: { overlayHold_v1: always("timers"), minimapCalibration_v1: calibration({ [KEY12]: {
  rect: { x: 100, y: 100, width: 280, height: 280 }, anchors: { "heal:1": { x: 0.25, y: 0.75 }, "heal:2": { x: 1.5, y: 0 } } } }) } }, [
  op.live(aram()),
  op.relic(snapshot(1, { "heal:1": absent("heal:1", 110), "heal:2": absent("heal:2", 120) })),
  op.storage("minimapCalibration_v1", calibration({ [KEY12]: { rect: { x: 10, y: 10, width: 63, height: 100 }, anchors: {} } })),
  op.storage("minimapCalibration_v1", "not json"),
]);
// The snapshot follows the live session: an old session draws nothing.
addCase("heals-session-boundary", { storage: { overlayHold_v1: always("timers") } }, [
  op.live(aram()),
  op.relic(snapshot(1, { "heal:1": absent("heal:1", 110) })),
  op.live(aram({ gameId: 4202, sessionKey: "aram-b", evidenceBinding: binding(4202, "aram-b", HUD12.gameClientRectPx) })),
  op.relic(snapshot(2, { "heal:1": absent("heal:1", 120) }, { sessionKey: "aram-b" })),
]);
addCase("heals-gates", { storage: { overlayHold_v1: held({ timers: "Tab", inhibitors: "X" }), timers_v1: "0" } }, [
  op.live(aram()),
  op.relic(snapshot(1, { "heal:1": absent("heal:1", 110) })),
  op.key("X", true),
  op.key("Tab", true),
  op.move(true),
  op.move(false),
  op.live(aram({ gameTime: 151 })),
  op.live(aram({ gameTime: 152, mapNumber: "12" })),
  op.live(aram({ gameTime: 153, queueId: 400 })),
  op.live(aram({ gameTime: 154 })),
  op.advance(1000),
  op.relic(snapshot(2, { "heal:1": absent("heal:1", 110) })),
  op.advance(201),
  op.live(aram({ gameTime: 155 })),
  op.advance(1000),
  op.live(aram({ gameTime: 156 })),
  op.advance(201),
  op.relic(snapshot(3, { "heal:1": absent("heal:1", 110) })),
  op.master(false, 9),
  op.master(true, 10),
  op.live(aram({ gameTime: 157 })),
]);

// ---- the calibration tool ----

addCase("tool-map12-measured", { storage: {} }, [
  op.live(aram()),
  op.move(true),
  op.select("heal:1"),
  op.target("heal:3"),
  op.target("inhib:T2:C"),
  op.click("minimap-start"),
  op.storage("uiLang_v1", "de"),
  op.click("minimap-finish"),
  op.move(false),
]);
// ui/tests/minimap-timers.test.mjs:165 — calibration needs only the master
// switch: without `timers_v1` the tool works and starts camps, while no
// number shows and no marker reaches the bridge.
addCase("tool-without-the-timer-switch", { storage: { overlayHold_v1: always("timers"), timers_v1: "0",
  minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: [BARON] })),
  op.move(true),
  op.input("minimap-duration", "90"),
  op.target("jungle:OrderBlueBuff1"),
  op.move(false),
  op.storage("timers_v1", "1"),
]);
addCase("tool-map11-save-frame", { storage: { overlayHold_v1: always("timers") } }, [
  op.live(sr({ events: [BARON] })),
  op.move(true),
  op.input("minimap-x", "1600"),
  op.input("minimap-width", "300"),
  op.input("minimap-height", "300"),
  op.input("minimap-y", "750"),
  op.click("minimap-save"),
  op.move(false),
  op.live(sr({ gameTime: 901, events: [BARON] })),
]);
addCase("tool-invalid-frame", {}, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.input("minimap-width", "50"),
  op.click("minimap-save"),
  op.input("minimap-width", "abc"),
  op.click("minimap-save"),
  op.input("minimap-width", "400"),
  op.input("minimap-x", "1600"),
  op.click("minimap-save"),
  op.input("minimap-x", "1500"),
  op.click("minimap-save"),
]);
addCase("tool-drag-and-resize", { dpr: 1.5, origin: { x: 0, y: 0 } }, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.pointer("pointerdown", 1100, 500),
  op.pointer("pointermove", 1000, 450),
  op.pointer("pointermove", 1300, 900),
  op.pointer("pointerup", 1300, 900),
  op.pointer("pointerdown", 1200, 700, true),
  op.pointer("pointermove", 1000, 500),
  op.pointer("pointermove", 1400, 900),
  op.pointer("pointerup", 1400, 900),
  op.click("minimap-save"),
]);
addCase("tool-anchor-pick", { storage: { overlayHold_v1: always("timers", "inhibitors"),
  minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: INHIB_SR })),
  op.move(true),
  op.select("inhib:T1:R"),
  op.click("minimap-anchor"),
  // Outside the frame: no anchor, still picking.
  op.pointer("pointerdown", 1630, 900),
  op.pointer("pointerdown", 1710, 1010),
  op.pointer("pointerup", 1710, 1010),
  op.select("dragon-pit"),
  op.click("minimap-anchor"),
  op.select("baron-pit"),
  op.pointer("pointerdown", 1700, 850),
  op.pointer("pointerup", 1700, 850),
  op.click("minimap-anchor"),
  op.target("inhib:T1:R"),
  op.pointer("pointerdown", 1650, 1000),
  op.move(false),
  op.live(sr({ gameTime: 901, events: INHIB_SR })),
]);
// tests/preview/minimap-timers.spec.js:99 — a Map12 HUD without a measured
// profile: the frame is saved for this key only, the inhibitor point is
// picked inside it, and a flipped minimap loses both.
const KIWI = { gameMode: "KIWI", queueId: 3270, hud: { minimapScaleMilli: 1000 } };
addCase("tool-map12-user-inhibitor-anchor", { storage: { overlayHold_v1: always("timers", "inhibitors") } }, [
  op.live(aram({ gameTime: 600, ...KIWI })),
  op.move(true),
  op.input("minimap-x", "2000"),
  op.input("minimap-y", "1000"),
  op.input("minimap-width", "400"),
  op.input("minimap-height", "400"),
  op.click("minimap-save"),
  op.select("inhib:T1:C"),
  op.click("minimap-anchor"),
  op.pointer("pointerdown", 2100, 1300),
  op.pointer("pointerup", 2100, 1300),
  op.live(aram({ gameTime: 600, ...KIWI, events: [inhib(40, "ORDER", "mid", 540)] })),
  op.move(false),
  op.live(aram({ gameTime: 601, ...KIWI, events: [inhib(40, "ORDER", "mid", 540)] })),
  op.live(aram({ gameTime: 602, ...KIWI, hud: { minimapScaleMilli: 1000, flipMinimap: true },
    events: [inhib(40, "ORDER", "mid", 540)] })),
]);
addCase("tool-layout-key-resets-the-draft", { storage: { overlayHold_v1: always("timers"),
  minimapCalibration_v1: calibration({ [KEY11]: FRAME11 }) } }, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.input("minimap-x", "1500"),
  op.live(sr({ gameTime: 901, events: [] })),
  op.live(sr({ gameTime: 902, events: [], hud: { minimapScaleMilli: 1200 } })),
  op.live(sr({ gameTime: 903, events: [], hud: { flipMinimap: true } })),
  op.live(sr({ gameTime: 904, events: [] })),
  op.live(sr({ gameTime: 905, events: [], hud: null })),
  op.live(null, { stamp: false }),
  op.live(aram()),
]);
addCase("tool-prunes-to-twenty-entries", { storage: { overlayHold_v1: always("timers"),
  minimapCalibration_v1: calibration(Object.fromEntries(Array.from({ length: 20 }, (_, i) =>
    [`11:Default:${1000 + i}:720:1000:1000:0`, { rect: { x: 10, y: 10, width: 100, height: 100 }, anchors: {} }]))) } }, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.click("minimap-save"),
  op.input("minimap-x", "1400"),
  op.click("minimap-save"),
]);
addCase("tool-master-off-hides-everything", { storage: { overlayHold_v1: always("timers") } }, [
  op.live(sr({ events: [] })),
  op.move(true),
  op.master(false, 3),
  op.master(true, 4),
  op.move(true),
]);

const results = new Map();
for (const { id, setup, ops } of cases) {
  // JSON round trip: the args the golden records are exactly what the Rust
  // test replays.
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, await play(wire.setup, wire.ops));
}

FixedDate.__minimapOracle = (id) => results.get(id);

export default {
  module: "overlay_minimap",
  scripts: [],
  cases: cases.map(({ id, setup, ops }) => ({ id, fn: "Date.__minimapOracle", args: [id, setup, ops] })),
};
