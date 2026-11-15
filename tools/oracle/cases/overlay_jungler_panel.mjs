// Golden cases for the enemy jungler as the overlay shows it: the status card
// `#jungler` (rebuilt by every render of the page), the heatmap layer
// `#jungler-heatmap` with its canvas, respawn chip and estimate tag, and the
// canvas commands of the 350 ms cross-fade (companion-core `overlay::jungler_page`,
// companion-overlay `panels::{jungler, heatmap}`).
//
// Nothing here computes a result. The real overlay page runs in jsdom
// (cases/_overlay_boot.mjs): overlay.html, overlay.js, jungle-tracker.js and the
// scripts they boot with. Only the application boundaries are driven: Tauri
// events, AppStorage, the monotonic and the wall clock (every timer, interval
// and display refresh of the page runs on them), the window origin and scale,
// the canvas (a recording context), the speech engine. Ops:
//   snapshot  { payload, stamp }  a `jungle-tracker` event; `stamp` sets
//                                 observedAtUnixMs to the wall clock of that
//                                 moment (true) or to that many ms before it
//   live      { gameTime }        a `live` tick of the preview rift scenario
//   storage   { key, value }      an AppStorage change (null removes the key)
//   control   { enabled, revision } the master switch event
//   move      { on }              the `move-mode` event
//   key       { key, down }       a `global-key` edge
//   hidden    { value }           document.hidden flips, visibilitychange fires
//   advance   { ms }              both clocks move; due timers, intervals and
//                                 display refreshes run in order
//   window    { origin, dpr }     the window moved or rescaled
//   hydrate   { call, payload, stamp, frameAge, sightingAge }
//                                 the `call`th `get_jungle_tracker_snapshot` is
//                                 answered; the ages (ms, 0 when missing) set the
//                                 Unix stamps of its frame and its sighting,
//                                 relative to now
//   hydrateFail { call }          that call fails
//
// One snapshot per op: the card as the DOM carries it (`hidden` and its
// children), whether the page rebuilt the card during the op (a rebuilt card
// restarts the CSS animations of its elements), how many snapshots the tracker
// has asked the host for so far, the layer with its canvas, and
// the canvas commands run during the op, each draw with the display time it
// ran at.
//
// Cases record fn: "Date.__junglerPanelOracle" with args [id, setup, ops]; the
// runs happen at import time, the function only hands out the result.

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

// An element as the DOM carries it: tag, class, its own text, the attributes
// the card sets and its children.
function treeOf(node) {
  const own = [...node.childNodes].filter((child) => child.nodeType === 3).map((child) => child.textContent).join("");
  const found = { tag: node.tagName.toLowerCase() };
  if (node.className) found.class = node.className;
  if (own) found.text = own;
  if (node.tagName === "IMG") found.src = node.getAttribute("src");
  if (node.getAttribute("role")) found.role = node.getAttribute("role");
  const children = [...node.children].map(treeOf);
  if (children.length) found.children = children;
  return found;
}

// What the card renders. The `⠿ <name>` hint that move mode puts into an empty
// panel belongs to the shell's placeholder, not to the card.
const cardChildren = (node) => [...node.children].filter((child) => !child.classList.contains("op-move-hint"));

const px = (text) => (text === "" || text === undefined ? null : parseFloat(text));

// The canvas commands of one stretch of the log, one entry per `setTransform`
// (the start of every draw and clear of the renderer).
function drawsOf(log) {
  const out = [];
  let current = null;
  let blob = null;
  for (const entry of log) {
    if (entry.name === "setTransform") {
      current = { at: entry.at, transform: entry.args, clear: null, blobs: [] };
      out.push(current);
    } else if (entry.name === "clearRect") current.clear = entry.args;
    else if (entry.name === "createRadialGradient") {
      const [x0, y0, r0, x1, y1, radius] = entry.args;
      if (x0 !== x1 || y0 !== y1 || r0 !== 0) throw new Error("the gradient is not a radial one around its centre");
      blob = { x: x0, y: y0, radius, color: null, alpha: null };
    } else if (entry.name === "addColorStop") {
      const [offset, color] = entry.args;
      const parts = color.match(/^rgba\((\d+), (\d+), (\d+), (.+)\)$/);
      if (offset === 0) Object.assign(blob, { color: [Number(parts[1]), Number(parts[2]), Number(parts[3])], alpha: Number(parts[4]) });
      else if (Number(parts[4]) !== 0) throw new Error(`the edge of a blob is not transparent: ${color}`);
    } else if (entry.name === "fill") current.blobs.push(blob);
  }
  // The page renders twice for several events (once at the event, once when the
  // window's origin has been read again); the second draw of the same image at
  // the same moment changes nothing and is not a command of its own.
  return out.filter((draw, index) => index === 0 || JSON.stringify(draw) !== JSON.stringify(out[index - 1]));
}

async function run(setup, ops) {
  const hydration = [];
  const app = boot({
    storage: setup.storage ?? {}, origin: setup.origin, dpr: setup.dpr, width: setup.width, height: setup.height,
    tracker: { speech: setup.speech, reducedMotion: setup.reducedMotion, icons: setup.icons },
    // The tracker asks for its snapshot once it listens, and again every 5 s
    // while it has none; each call waits for a `hydrate` or `hydrateFail` op.
    onInvoke: (command) => {
      if (command !== "get_jungle_tracker_snapshot") return undefined;
      return new Promise((resolve, reject) => hydration.push({ resolve, reject }));
    },
  });
  await settle();
  const doc = app.w.document;
  const node = doc.getElementById("jungler");
  const layer = doc.getElementById("jungler-heatmap");
  const canvas = doc.getElementById("jungler-heatmap-canvas");
  const respawn = doc.getElementById("jungler-heatmap-respawn");
  const chip = doc.getElementById("jungler-heatmap-chip");
  const tag = doc.getElementById("jungler-heatmap-tag");
  let rebuilds = 0;
  const replace = node.replaceChildren.bind(node);
  node.replaceChildren = (...nodes) => { rebuilds++; replace(...nodes); };
  let drawn = app.draws.length;
  const states = [];
  for (const op of ops) {
    rebuilds = 0;
    if (op.op === "snapshot") {
      const observed = app.clock.wall - (op.stamp === true ? 0 : op.stamp);
      app.emit("jungle-tracker", { ...json(op.payload), observedAtUnixMs: observed });
    } else if (op.op === "hydrate") {
      // The host's answer to `get_jungle_tracker_snapshot`. The ages say how old
      // the frame and the sighting it carries already are (their Unix stamps).
      const payload = { ...json(op.payload), observedAtUnixMs: app.clock.wall - (op.stamp === true ? 0 : op.stamp) };
      if (payload.probability) payload.probability.timestamp = (app.clock.wall - (op.frameAge ?? 0)) / 1000;
      if (payload.sighting) payload.sighting.timestamp = (app.clock.wall - (op.sightingAge ?? 0)) / 1000;
      hydration[op.call].resolve(payload);
    } else if (op.op === "hydrateFail") hydration[op.call].reject(new Error("offline"));
    else if (op.op === "live") {
      app.emit("live", { ...json(fixtures.jungleRouteLive({ gameTime: op.gameTime, observedAtUnixMs: 0 })), observedAtUnixMs: app.clock.wall });
    } else if (op.op === "storage") app.setValue(op.key, op.value);
    else if (op.op === "control") app.emit("overlay-control", { enabled: op.enabled, revision: op.revision });
    else if (op.op === "move") app.emit("move-mode", { on: op.on });
    else if (op.op === "key") app.emit("global-key", { key: op.key, down: op.down });
    else if (op.op === "hidden") app.setHidden(op.value);
    else if (op.op === "advance") app.advance(op.ms);
    else if (op.op === "window") {
      Object.assign(app.view, {
        ...(op.dpr !== undefined ? { dpr: op.dpr } : {}),
        ...(op.origin !== undefined ? { origin: { ...op.origin } } : {}),
      });
      app.resize();
    } else throw new Error(`unknown jungler oracle op ${op.op}`);
    await settle();
    states.push({
      panel: { hidden: node.hidden, tree: cardChildren(node).length ? cardChildren(node).map(treeOf) : null },
      rebuilt: rebuilds > 0,
      hydrationCalls: hydration.length,
      heat: {
        hidden: layer.hidden,
        rect: layer.style.left === "" ? null : {
          left: px(layer.style.left), top: px(layer.style.top), width: px(layer.style.width), height: px(layer.style.height),
        },
        canvasHidden: canvas.hidden,
        backing: [canvas.width, canvas.height],
        respawnHidden: respawn.hidden,
        chip: chip.textContent,
        tagHidden: tag.hidden,
        tag: tag.textContent,
      },
      draws: drawsOf(app.draws.slice(drawn)),
    });
    drawn = app.draws.length;
  }
  app.close();
  return states;
}

const cases = [];
const addCase = (id, setup, ops) => cases.push({ id, setup, ops });

const op = (name, fields) => ({ op: name, ...fields });
const snapshot = (payload, stamp = true) => op("snapshot", { payload, stamp });
const live = (gameTime = 600) => op("live", { gameTime });
const store = (key, value) => op("storage", { key, value });
const control = (enabled, revision) => op("control", { enabled, revision });
const move = (on) => op("move", { on });
const key = (name, down) => op("key", { key: name, down });
const hidden = (value) => op("hidden", { value });
const advance = (ms) => op("advance", { ms });
const windowOp = (change) => op("window", change);
const hydrate = (call, payload, ages = {}, stamp = true) => op("hydrate", { call, payload, stamp, ...ages });
const hydrateFail = (call) => op("hydrateFail", { call });

const ALWAYS = { mode: "always", key: "Tab" };
const SHOWN = { overlayHold_v1: JSON.stringify({ jungler: ALWAYS }) };

const CONFIG = { enabled: true, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 };
const GEOMETRY = {
  gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 },
  minimapRectPx: { x: 1520, y: 680, width: 380, height: 380 },
};
const CELLS = [{ x: 0.5, y: 0.5, p: 0.4 }, { x: 0.25, y: 0.75, p: 0.1 }];
const OTHER_CELLS = [{ x: 0.1, y: 0.1, p: 0.9 }, { x: 0.6, y: 0.4, p: 0.3 }, { x: 0.8, y: 0.2, p: 0 }];
const SENSOR = 1_700_000_000; // Unix seconds, the sensor's stamp of the frame

const jungler = (extra = {}) => ({
  champion: "Hecarim", championId: 120, isDead: false, respawnSeconds: null, location: null, region: null,
  lastKnownLocation: null, miaDuration: 0, isMia: false, lastSeenAtGameTime: null, ...extra,
});
const frame = (extra = {}) => ({
  type: "jungler_probability", champion: "Hecarim", cells: CELLS, unseen_s: 5, spread: 0.1, is_dead: false,
  respawn_in_s: null, game_time: 600, timestamp: SENSOR, ...extra,
});
const sighting = (extra = {}) => ({
  type: "jungler_sighting", champion: "Hecarim", location: "Dragon Pit", region: "river", unseen_s: 20,
  game_time: 600, timestamp: SENSOR, reason: "appeared", ...extra,
});
// A tracker snapshot with the next revision of its case.
const feed = () => {
  let revision = 0;
  return (extra = {}) => ({
    schemaVersion: 1, revision: ++revision, sessionKey: "g1", gameTime: 600, status: "tracking", reason: null,
    config: { ...CONFIG }, observedAtUnixMs: 0, geometry: json(GEOMETRY), jungler: jungler(), probability: frame(), sighting: null,
    ...extra,
  });
};

// ---------------------------------------------------------------------------
// The card.

const statusCases = {
  "spotted": jungler({ location: "Dragon Pit", region: "river", lastKnownLocation: "Dragon Pit", lastSeenAtGameTime: 600 }),
  "dead": jungler({ isDead: true, respawnSeconds: 31.2, lastKnownLocation: "Red Gromp" }),
  "dead-respawn-unknown": jungler({ isDead: true, respawnSeconds: null, lastKnownLocation: "Red Gromp" }),
  "dead-without-a-last-place": jungler({ isDead: true, respawnSeconds: 0.2 }),
  "dead-beats-spotted": jungler({ isDead: true, respawnSeconds: 12.3, location: "Dragon Pit", lastKnownLocation: "Dragon Pit" }),
  "spotted-beats-mia": jungler({ location: "Top River", lastKnownLocation: "Top River", isMia: true, miaDuration: 90, lastSeenAtGameTime: 510 }),
  "mia-warning": jungler({ lastKnownLocation: "Blue Raptors", miaDuration: 20, isMia: true, lastSeenAtGameTime: 580 }),
  "mia-danger": jungler({ lastKnownLocation: "Red Krugs", miaDuration: 62, isMia: true, lastSeenAtGameTime: 538 }),
  "mia-danger-from-45-seconds": jungler({ lastKnownLocation: "Red Krugs", miaDuration: 45, isMia: true, lastSeenAtGameTime: 555 }),
  "mia-without-a-place": jungler({ miaDuration: 125.9, isMia: true }),
  "fading": jungler({ lastKnownLocation: "Top River", miaDuration: 8.6, lastSeenAtGameTime: 592 }),
  "unseen": jungler(),
  "unseen-mia-without-evidence": jungler({ isMia: true }),
};
for (const [name, state] of Object.entries(statusCases)) {
  const next = feed();
  addCase(`status-${name}`, { storage: SHOWN, icons: true }, [snapshot(next({ jungler: state }))]);
}
{
  const next = feed();
  addCase("status-no-jungler-identified", { storage: SHOWN }, [snapshot(next({ jungler: null }))]);
}
{
  const next = feed();
  addCase("the-card-has-no-icon-before-the-catalogue-knows-the-champion", { storage: SHOWN, icons: false }, [
    snapshot(next({ jungler: jungler({ lastKnownLocation: "Top River", miaDuration: 8, lastSeenAtGameTime: 592 }) })),
  ]);
}
{
  const next = feed();
  addCase("a-champion-without-an-id-has-no-icon", { storage: SHOWN, icons: true }, [
    snapshot(next({ jungler: jungler({ championId: 0, champion: "" }) })),
  ]);
}
for (const [status, reason] of [
  ["needs_calibration", "No saved frame for this HUD"],
  ["needs_calibration", null],
  ["unsupported", null],
  ["unsupported", "Swiftplay is not supported"],
  ["loading_icons", null],
]) {
  const next = feed();
  addCase(`state-${status}${reason ? "-with-a-reason" : ""}`, { storage: SHOWN }, [
    snapshot(next({ status, reason, geometry: null, probability: null })),
  ]);
}
for (const status of ["disabled", "waiting_game", "unavailable"]) {
  const next = feed();
  addCase(`state-${status}-shows-nothing`, { storage: SHOWN }, [
    snapshot(next({ status, reason: status === "unavailable" ? "capture failed" : null, sessionKey: status === "unavailable" ? "g1" : null })),
  ]);
}
{
  const next = feed();
  addCase("a-snapshot-turning-the-tracker-off-clears-the-card", { storage: SHOWN }, [
    snapshot(next()), snapshot(next({ config: { ...CONFIG, enabled: false } })),
  ]);
}
{
  const next = feed();
  addCase("an-older-revision-changes-nothing", { storage: SHOWN }, [
    snapshot({ ...next({ jungler: jungler({ location: "Dragon Pit" }) }), revision: 5 }),
    snapshot({ ...next({ jungler: jungler() }), revision: 5 }),
    snapshot({ ...next({ jungler: jungler() }), revision: 4 }),
    snapshot({ ...next({ jungler: jungler({ lastKnownLocation: "Top River", miaDuration: 3 }) }), revision: 6 }),
  ]);
}
{
  const next = feed();
  addCase("an-invalid-snapshot-changes-nothing", { storage: SHOWN }, [
    snapshot(next()), snapshot({ ...next(), schemaVersion: 2 }), snapshot({ ...next(), status: "bogus" }),
    snapshot({ ...next(), config: { enabled: true } }),
  ]);
}

// The estimate note, the strip and the clocks of the card.
{
  const next = feed();
  addCase("the-estimate-note-follows-the-frame-and-its-lifetime", { storage: SHOWN }, [
    snapshot(next()), advance(3000), live(), advance(499), live(), advance(1), live(), advance(2000), live(),
  ]);
}
{
  const next = feed();
  addCase("a-frame-before-1-15-has-no-estimate-note", { storage: SHOWN }, [
    snapshot(next({ gameTime: 74, probability: frame({ game_time: 74 }) })),
    snapshot(next({ gameTime: 75, probability: frame({ game_time: 75, timestamp: SENSOR + 1 }) })),
  ]);
}
{
  const next = feed();
  // Only a new frame renews the lifetime of the frame: not the same one in a
  // later snapshot; a new stamp, new content under the same stamp and a new
  // session each are one.
  addCase("only-a-new-frame-renews-the-frame-lifetime", { storage: SHOWN }, [
    snapshot(next()), advance(2000), snapshot(next()), advance(1499), advance(10),
    snapshot(next({ probability: frame({ timestamp: SENSOR + 1 }) })), advance(3000),
    snapshot(next({ probability: frame({ timestamp: SENSOR + 1, cells: OTHER_CELLS }) })), advance(3000),
    snapshot(next({ sessionKey: "g2", probability: frame({ timestamp: SENSOR + 1, cells: OTHER_CELLS }) })), advance(3000),
  ]);
}
{
  const next = feed();
  addCase("a-dead-jungler-has-no-estimate-note", { storage: SHOWN }, [
    snapshot(next({ jungler: jungler({ isDead: true, respawnSeconds: 12 }), probability: frame({ is_dead: true, respawn_in_s: 12, cells: [] }) })),
  ]);
}
{
  const next = feed();
  // The game clock keeps moving, so only the strip's own lifetime ends it.
  const running = (seconds) => Array.from({ length: seconds / 10 }, (_, step) => [advance(10000), snapshot(next({ gameTime: 610 + step * 10, sighting: sighting() }))]).flat();
  addCase("the-strip-runs-from-the-local-receipt", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })),
    advance(1000), advance(1000), advance(1000), advance(1000), advance(900), advance(100), advance(1000),
    ...running(170), advance(2000), advance(1000), advance(1000), advance(1000), advance(1000),
  ]);
}
{
  const next = feed();
  // A live event is received now, whatever its sensor stamp says.
  addCase("a-sighting-older-than-the-strip-lifetime-in-an-event-still-shows", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting({ timestamp: SENSOR - 600 }) })), advance(1000),
  ]);
}
{
  const next = feed();
  addCase("a-moved-sighting-has-a-strip-too", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting({ reason: "moved", location: "Top River" }) })),
  ]);
}
{
  const next = feed();
  addCase("a-repeated-sighting-keeps-its-first-receipt", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })), advance(3000),
    snapshot(next({ sighting: sighting() })), advance(2500), live(),
  ]);
}
{
  const next = feed();
  addCase("a-new-session-gives-the-same-sighting-a-new-receipt", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })), advance(8000),
    snapshot(next({ sessionKey: "g2", sighting: sighting() })), advance(1000),
  ]);
}
{
  const next = feed();
  addCase("a-snapshot-without-a-session-has-no-strip", { storage: SHOWN }, [
    snapshot(next({ sessionKey: null, sighting: sighting() })),
  ]);
}
{
  const next = feed();
  addCase("the-game-is-over-after-15-seconds-without-a-moving-clock", { storage: SHOWN }, [
    snapshot(next()), advance(14999), advance(1), advance(5), advance(1),
    snapshot(next({ gameTime: 601 })), advance(14000),
  ]);
}
{
  const next = feed();
  addCase("a-moving-clock-restarts-the-window", { storage: SHOWN }, [
    snapshot(next()), advance(10000), snapshot(next({ gameTime: 601 })), advance(10000), snapshot(next({ gameTime: 602 })),
    advance(16000),
  ]);
}
{
  const next = feed();
  addCase("a-snapshot-observed-long-ago-is-stale-at-once", { storage: SHOWN }, [
    snapshot(next({ gameTime: null }), 20000), snapshot(next({ gameTime: 700 }), 20000), snapshot(next({ gameTime: 700 }), 2000),
  ]);
}
{
  const next = feed();
  addCase("a-snapshot-without-a-game-time-counts-from-its-observation", { storage: SHOWN }, [
    snapshot(next({ gameTime: null }), 10000), advance(4999), advance(1), advance(1),
  ]);
}
{
  const next = feed();
  addCase("a-snapshot-observed-in-the-future-counts-from-now", { storage: SHOWN }, [
    snapshot(next(), -9000), advance(14999), advance(2),
  ]);
}

// An empty session key: the game runs, but a sighting gets no receipt and the
// card no strip (`!snapshot.sessionKey`).
{
  const next = feed();
  addCase("an-empty-session-key-has-no-strip", { storage: SHOWN }, [
    snapshot(next({ sessionKey: "", sighting: sighting() })),
    advance(1000),
    snapshot(next({ sessionKey: "", sighting: sighting({ timestamp: SENSOR + 1 }) })),
    snapshot(next({ sessionKey: "g1", sighting: sighting({ timestamp: SENSOR + 1 }) })),
    advance(1000),
  ]);
}
{
  // The page remembers 64 receipts. Sightings without a session take none, so
  // the first sighting keeps its receipt (and its age) after 64 of them.
  const next = feed();
  addCase("sightings-without-a-session-take-no-receipt-slot", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })),
    advance(10000),
    ...Array.from({ length: 64 }, (_, i) => snapshot(next({ sessionKey: "", sighting: sighting({ timestamp: SENSOR + 1 + i }) }))),
    snapshot(next({ sighting: sighting() })),
  ]);
}
{
  const next = feed();
  addCase("an-empty-session-key-in-the-start-snapshot-has-no-strip", { storage: SHOWN }, [
    hydrate(0, next({ sessionKey: "", sighting: sighting() }), { sightingAge: 1000 }),
    advance(1000),
  ]);
}

// Speech notes.
{
  const next = feed();
  addCase("a-missing-speech-engine-is-reported-while-callouts-are-on", { storage: SHOWN, speech: "missing" }, [
    snapshot(next()),
    snapshot(next({ config: { ...CONFIG, calloutsEnabled: false } })),
    snapshot(next({ status: "needs_calibration", geometry: null, probability: null })),
  ]);
}

// Hold, master switch, move mode, window.
{
  const next = feed();
  addCase("the-hold-key-opens-and-closes-the-card", { storage: {} }, [
    snapshot(next()), key("Tab", true), key("Tab", false), key("Shift", true), key("Tab", true),
  ]);
}
{
  const next = feed();
  addCase("a-custom-hold-key", { storage: { overlayHold_v1: JSON.stringify({ jungler: { mode: "hold", key: "Alt" } }) } }, [
    snapshot(next()), key("Alt", true), key("Alt", false),
  ]);
}
{
  const next = feed();
  addCase("the-hold-setting-changes-render-the-card-again", { storage: {} }, [
    snapshot(next()), store("overlayHold_v1", JSON.stringify({ jungler: ALWAYS })),
    store("overlayHold_v1", JSON.stringify({ jungler: { mode: "hold", key: "Tab" } })),
  ]);
}
{
  const next = feed();
  addCase("the-master-switch-hides-and-restores-the-card", { storage: SHOWN }, [
    snapshot(next()), control(false, 1), control(true, 2),
  ]);
}
{
  const next = feed();
  addCase("a-live-tick-renders-the-card-again", { storage: SHOWN }, [
    snapshot(next({ jungler: jungler({ lastKnownLocation: "Red Krugs", miaDuration: 62, isMia: true, lastSeenAtGameTime: 538 }) })),
    advance(500), live(), advance(500), live(),
  ]);
}
{
  const next = feed();
  addCase("a-hidden-window-skips-the-live-render-and-comes-back-with-one", { storage: SHOWN }, [
    snapshot(next()), hidden(true), live(), hidden(false),
  ]);
}
{
  const next = feed();
  addCase("move-mode-keeps-the-card-as-it-was-and-ends-with-a-render", { storage: SHOWN }, [
    snapshot(next({ jungler: jungler({ lastKnownLocation: "Top River", miaDuration: 8, lastSeenAtGameTime: 592 }), sighting: sighting() })),
    move(true),
    snapshot(next({ jungler: jungler({ location: "Dragon Pit" }) })),
    advance(3000), live(), key("Tab", true),
    move(false),
  ]);
}
{
  const next = feed();
  addCase("move-mode-on-an-empty-card-and-the-card-appearing-after-it", { storage: SHOWN }, [
    move(true), snapshot(next()), move(false),
  ]);
}
{
  const next = feed();
  addCase("the-master-switch-ends-move-mode", { storage: SHOWN }, [
    snapshot(next()), move(true), control(false, 1), control(true, 2), snapshot(next({ jungler: jungler({ location: "Dragon Pit" }) })),
  ]);
}
{
  const next = feed();
  addCase("the-language-of-the-texts-is-the-pages", { storage: { ...SHOWN, uiLang_v1: "de" }, speech: "missing" }, [
    snapshot(next({ jungler: jungler({ isDead: true, respawnSeconds: 31.2, lastKnownLocation: "Red Gromp" }), sighting: sighting() })),
    snapshot(next({ jungler: jungler({ lastKnownLocation: "Red Krugs", miaDuration: 62, isMia: true, lastSeenAtGameTime: 538 }) })),
    store("uiLang_v1", "es"), snapshot(next()),
    store("uiLang_v1", "ko"), snapshot(next({ jungler: jungler({ lastKnownLocation: "Top River", miaDuration: 8 }) })),
    store("uiLang_v1", "de_DE"), snapshot(next()),
    store("uiLang_v1", "fr"), snapshot(next()),
  ]);
}

// ---------------------------------------------------------------------------
// The layer.

{
  const next = feed();
  addCase("cells-draw-at-once-and-fade-out-3-5-seconds-after-arrival", { storage: SHOWN }, [
    snapshot(next()), advance(1000), advance(2499), advance(1), advance(5),
  ]);
}
{
  const next = feed();
  addCase("a-frame-already-old-on-arrival-lives-from-its-arrival", { storage: SHOWN }, [
    snapshot(next({ probability: frame({ timestamp: SENSOR - 100 }) }), 1000), advance(3499), advance(1),
  ]);
}
{
  const next = feed();
  addCase("the-window-origin-and-scale-place-the-layer", { storage: SHOWN, origin: { x: 100, y: 50 }, dpr: 1.5 }, [
    snapshot(next()), windowOp({ origin: { x: 0, y: 0 } }), windowOp({ dpr: 2 }), windowOp({ origin: { x: -2560, y: 0 }, dpr: 1 }),
  ]);
}
{
  const next = feed();
  addCase("a-window-origin-that-is-not-known-yet", { storage: SHOWN, origin: { x: NaN, y: 0 } }, [
    snapshot(next()), windowOp({ origin: { x: 0, y: 0 } }),
  ]);
}
{
  const next = feed();
  addCase("the-layer-follows-the-gates-of-the-plan", { storage: SHOWN }, [
    snapshot(next({ geometry: null })),
    snapshot(next({ config: { ...CONFIG, heatmapEnabled: false } })),
    snapshot(next({ config: { ...CONFIG, enabled: false } })),
    snapshot(next({ status: "needs_calibration" })),
    snapshot(next({ probability: null })),
    snapshot(next({ probability: frame({ cells: [] }) })),
    snapshot(next({ probability: frame({ game_time: null }) })),
    snapshot(next({ probability: frame({ game_time: 74.9 }) })),
    snapshot(next({ probability: frame({ game_time: 75 }) })),
    snapshot(next()),
  ]);
}
{
  const next = feed();
  addCase("the-layer-needs-the-master-switch-and-not-move-mode", { storage: SHOWN }, [
    snapshot(next()), control(false, 1), control(true, 2), snapshot(next()), move(true), move(false),
  ]);
}
{
  const next = feed();
  addCase("the-layer-ignores-the-hold-key", { storage: {} }, [snapshot(next()), key("Tab", true), key("Tab", false)]);
}
{
  const next = feed();
  addCase("a-respawn-chip-replaces-the-cells", { storage: SHOWN }, [
    snapshot(next({ probability: frame({ is_dead: true, respawn_in_s: 31.4, cells: [] }) })),
    snapshot(next({ probability: frame({ is_dead: true, respawn_in_s: 0.4, cells: CELLS, timestamp: SENSOR + 1 }) })),
    snapshot(next({ probability: frame({ is_dead: true, respawn_in_s: null, timestamp: SENSOR + 2 }) })),
    snapshot(next({ probability: frame({ is_dead: true, respawn_in_s: -3, timestamp: SENSOR + 3 }) })),
    snapshot(next({ probability: frame({ timestamp: SENSOR + 4 }) })),
  ]);
}
{
  const next = feed();
  addCase("the-stale-game-hides-the-layer-at-its-deadline", { storage: SHOWN }, [
    snapshot(next()), live(), advance(3499), advance(1), snapshot(next({ probability: frame({ timestamp: SENSOR + 1 }) })),
    advance(14999), advance(1), advance(5),
  ]);
}
{
  const next = feed();
  addCase("the-frame-lifetime-and-the-game-clock-deadlines-race", { storage: SHOWN }, [
    snapshot(next()), advance(3400), snapshot(next({ gameTime: 601, probability: frame({ timestamp: SENSOR + 1 }) })),
    advance(3000), advance(600), advance(1000),
  ]);
}

// The cross-fade. A changed frame arrives 1001 ms after the first one, so that no
// display refresh lands exactly on a 30 Hz target (the page compares floating
// point milliseconds there, and the shell reads its clock in nanoseconds).
{
  const next = feed();
  addCase("a-changed-frame-fades-over-350-ms-on-30-hz-targets", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(10), advance(10), advance(15), advance(20), advance(40), advance(80), advance(100), advance(100), advance(100),
  ]);
}
{
  const next = feed();
  addCase("a-fade-runs-through-the-whole-350-ms-frame-by-frame", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    ...Array.from({ length: 30 }, () => advance(17)),
  ]);
}
{
  const next = feed();
  addCase("the-same-target-in-a-later-snapshot-keeps-the-running-fade", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(200),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(160), advance(100),
  ]);
}
{
  const next = feed();
  addCase("a-new-target-mid-fade-starts-from-the-committed-image", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(100),
    snapshot(next({ probability: frame({ cells: [{ x: 0.9, y: 0.9, p: 0.5 }], timestamp: SENSOR + 2 }) })),
    advance(100), advance(300),
  ]);
}
{
  const next = feed();
  addCase("identical-cells-with-a-new-spread-repaint-at-once", { storage: SHOWN }, [
    snapshot(next({ probability: frame({ spread: 0 }) })), advance(1001),
    snapshot(next({ probability: frame({ spread: 0.3, timestamp: SENSOR + 1 }) })),
    advance(1001),
    snapshot(next({ probability: frame({ spread: 0.3, unseen_s: 1, timestamp: SENSOR + 2 }) })),
  ]);
}
{
  const next = feed();
  addCase("a-spread-change-mid-fade-is-a-new-target", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(100),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, spread: 0.3, timestamp: SENSOR + 2 }) })),
    advance(400),
  ]);
}
{
  const next = feed();
  addCase("reduced-motion-paints-a-changed-frame-at-once", { storage: SHOWN, reducedMotion: true }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(500),
  ]);
}
{
  const next = feed();
  addCase("hiding-clears-and-cancels-a-running-fade", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(100), snapshot(next({ geometry: null })), advance(500),
    snapshot(next()), advance(500),
  ]);
}
{
  const next = feed();
  addCase("move-mode-clears-the-canvas-and-the-layer-fades-in-from-nothing-after", { storage: SHOWN }, [
    snapshot(next()), advance(1001), move(true), advance(1001), move(false), advance(500),
  ]);
}
{
  const next = feed();
  addCase("a-resize-cancels-the-fade-and-draws-at-once", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ probability: frame({ cells: OTHER_CELLS, timestamp: SENSOR + 1 }) })),
    advance(100), windowOp({ dpr: 2 }), advance(500),
  ]);
}
{
  const next = feed();
  addCase("a-different-minimap-size-redraws-without-a-fade", { storage: SHOWN }, [
    snapshot(next()), advance(1001),
    snapshot(next({ geometry: { gameClientRectPx: GEOMETRY.gameClientRectPx, minimapRectPx: { x: 1500, y: 660, width: 400, height: 400 } }, probability: frame({ timestamp: SENSOR + 1 }) })),
    advance(500),
  ]);
}
{
  const next = feed();
  addCase("every-hidden-render-clears-the-canvas-again", { storage: SHOWN }, [
    snapshot(next()), snapshot(next({ geometry: null })), live(), snapshot(next({ geometry: null })), live(),
  ]);
}
{
  const next = feed();
  addCase("blob-colours-and-alphas-follow-the-cells", { storage: SHOWN, dpr: 1.5 }, [
    snapshot(next({
      probability: frame({
        spread: 0.15, unseen_s: 1.2, cells: [
          { x: 0, y: 0, p: 1 }, { x: 1, y: 1, p: 0.5 }, { x: 0.5, y: 0.5, p: 0.25 }, { x: 0.3, y: 0.7, p: 0 }, { x: 0.2, y: 0.2, p: -1 }, { x: 0.9, y: 0.1, p: 3 },
        ],
      }),
    })),
  ]);
}


// ---------------------------------------------------------------------------
// Hydration: the tracker asks the host for its snapshot once it listens (the
// first call exists before any op), takes the answer as a snapshot that did not
// arrive as an event, and asks again every 5 s while it has none.

{
  const next = feed();
  addCase("startup-with-an-existing-snapshot-and-no-later-event", { storage: SHOWN, icons: true }, [
    advance(10),
    hydrate(0, next({ jungler: jungler({ lastKnownLocation: "Red Krugs", miaDuration: 62, isMia: true, lastSeenAtGameTime: 538 }), sighting: sighting() }), { frameAge: 1000, sightingAge: 2000 }),
    advance(1000), advance(2500), advance(1000),
  ]);
}
{
  const next = feed();
  addCase("a-hydrated-frame-older-than-its-lifetime-is-not-a-new-frame", { storage: SHOWN }, [
    hydrate(0, next(), { frameAge: 10000 }),
    live(), advance(1000),
  ]);
}
{
  const next = feed();
  addCase("a-hydrated-frame-inside-its-lifetime-lives-from-its-arrival", { storage: SHOWN }, [
    hydrate(0, next(), { frameAge: 3000 }),
    advance(3000), advance(499),
  ]);
}
{
  const next = feed();
  addCase("a-hydrated-sighting-has-a-strip-only-while-it-is-younger-than-the-strip-lifetime", { storage: SHOWN }, [
    hydrate(0, next({ sighting: sighting() }), { sightingAge: 100000 }),
    advance(1000),
    snapshot(next({ sessionKey: "g2", sighting: sighting({ timestamp: SENSOR + 5 }) })),
  ]);
}
{
  const next = feed();
  addCase("a-hydrated-sighting-older-than-the-strip-lifetime-has-no-strip", { storage: SHOWN }, [
    hydrate(0, next({ sighting: sighting() }), { sightingAge: 200000 }),
    advance(1000), advance(1000),
  ]);
}
{
  const next = feed();
  addCase("a-hydrated-copy-of-a-frame-an-event-brought-is-a-repeat", { storage: SHOWN }, [
    snapshot(next({ jungler: jungler({ location: "Dragon Pit" }) })), advance(2000),
    hydrate(0, { ...next(), revision: 99 }, { frameAge: 100 }),
    advance(1499), advance(10),
  ]);
}
{
  const next = feed();
  addCase("an-older-hydrated-snapshot-than-the-events-is-dropped", { storage: SHOWN }, [
    snapshot({ ...next({ jungler: jungler({ location: "Dragon Pit" }) }), revision: 5 }),
    hydrate(0, { ...next({ jungler: jungler() }), revision: 3 }),
    advance(100),
  ]);
}
{
  const next = feed();
  addCase("a-failed-hydration-is-asked-again-after-5-seconds-until-there-is-a-snapshot", { storage: SHOWN }, [
    hydrateFail(0), advance(4999), advance(1), hydrateFail(1), advance(4999), advance(1),
    hydrate(2, next()), advance(10000),
  ]);
}
{
  addCase("an-invalid-hydration-answer-is-a-failure", { storage: SHOWN }, [
    hydrate(0, { schemaVersion: 2, revision: 1 }), advance(5000), hydrate(1, { nothing: true }), advance(5000),
  ]);
}
{
  const next = feed();
  addCase("an-event-before-a-failed-hydration-arms-no-retry", { storage: SHOWN }, [
    snapshot(next()), hydrateFail(0), advance(5000), advance(5000),
  ]);
}
{
  const next = feed();
  addCase("a-retry-that-an-event-overtook-still-asks-once", { storage: SHOWN }, [
    hydrateFail(0), advance(2000), snapshot(next()), advance(3000), advance(5000),
  ]);
}
{
  const next = feed();
  addCase("hydration-in-move-mode-renders-after-the-mode", { storage: SHOWN }, [
    move(true), hydrate(0, next({ jungler: jungler({ location: "Dragon Pit" }) }), { frameAge: 500 }), move(false),
  ]);
}

const results = new Map();
for (const { id, setup, ops } of cases) {
  // The args the golden records are exactly what the Rust test replays,
  // including the keys `undefined` dropped and NaN read as null.
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, await run(wire.setup, wire.ops));
}

FixedDate.__junglerPanelOracle = (id) => results.get(id);

export default {
  module: "overlay_jungler_panel",
  scripts: [],
  cases: cases.map(({ id, setup, ops }) => ({ id, fn: "Date.__junglerPanelOracle", args: [id, setup, ops] })),
};
