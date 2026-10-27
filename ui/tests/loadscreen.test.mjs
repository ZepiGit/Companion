// Loading-screen tracks (ui/loadscreen.js): visibility and geometry contract.
// The script is an IIFE without exports, so the test reads the #stage hidden
// attribute, the rendered .trk tracks and their positions. The Tauri event
// channel is stubbed so the script receives its loading-screen event through
// `listen`, as in production.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "loadscreen.js"), "utf8");
const SHARED = readFileSync(join(__dirname, "..", "shared.js"), "utf8");
const DOM = readFileSync(join(__dirname, "..", "dom.js"), "utf8");

function roster() {
  return Array.from({ length: 10 }, (_, i) => ({
    team: i < 5 ? 1 : 2,
    slot: i % 5,
    self: i === 2,
    championId: 100 + i,
    name: `P${i}`,
    tier: "GOLD",
    division: "II",
    mainRole: ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"][i % 5],
  }));
}

function boot({ width, height, storage = new Map(), listenReady = Promise.resolve(), replay } = {}) {
  const dom = new JSDOM(`<!doctype html><html><body><div id="stage" hidden></div></body></html>`, {
    url: "https://tauri.localhost/",
    pretendToBeVisual: true,
    runScripts: "outside-only",
  });
  const { window } = dom;
  Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
  const listeners = new Map();
  window.AppStorage = {
    getItem: (key) => (storage.has(key) ? storage.get(key) : null),
    setItem: (key, value) => storage.set(String(key), String(value)),
    removeItem: (key) => storage.delete(key),
    addEventListener: (type, fn) => listeners.set(type, fn),
  };
  window.I18N = { t: (key) => key };
  let enabled = true, controlChange = null;
  window.overlayControl = { isEnabled: () => enabled, onChange(fn) { controlChange = fn; } };
  let receive = null;
  const calls = [];
  window.__TAURI__ = {
    event: { listen: (_name, fn) => { receive = fn; return listenReady.then(() => () => {}); } },
    core: { invoke: (command) => { calls.push(command); return replay ? replay((payload) => receive({ payload })) : Promise.resolve(null); } },
  };
  const ctx = dom.getInternalVMContext();
  // Load dom.js (el/$) and shared.js (LolData.loadingCalibration) as the window does.
  vm.runInContext(DOM, ctx, { filename: "dom.js" });
  vm.runInContext(SHARED, ctx, { filename: "shared.js" });
  vm.runInContext(SRC, ctx, { filename: "loadscreen.js" });
  return {
    window,
    stage: window.document.getElementById("stage"),
    storage,
    calls,
    setEnabled: (value) => { enabled = value; controlChange?.(); },
    emit: (payload) => receive({ payload }),
    storageChange: (key) => listeners.get("change")?.({ key }),
  };
}

test("16:9-Fenster rendert zehn Spuren, eigenes Team oben, Lane-Gegner markiert", async () => {
  const app = boot({ width: 1920, height: 1080 });
  await new Promise((r) => setTimeout(r, 0));
  app.emit({ active: true, generation: 1, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, false);
  const tracks = [...app.stage.querySelectorAll(".trk")];
  assert.equal(tracks.length, 10);
  // Own team (1) is in the top row, opponents at the bottom.
  const top = (trk) => parseFloat(trk.style.top);
  assert.ok(tracks.filter((t) => t.dataset.team === "1").every((t) => top(t) < top(tracks.find((o) => o.dataset.team === "2"))));
  assert.equal(app.stage.querySelectorAll(".trk.lane").length, 1, "genau ein Lane-Gegner (gleiche Hauptrolle)");
  // Scale follows the window height: 1080/1440.
  assert.equal(app.window.document.documentElement.style.getPropertyValue("--s"), String(1080 / 1440));
});

test("abweichendes Format zeigt ohne Kalibrierung nichts (fail closed), mit Kalibrierung das zentrierte Raster", async () => {
  const storage = new Map();
  const app = boot({ width: 2560, height: 1080, storage });
  await new Promise((r) => setTimeout(r, 0));
  app.emit({ active: true, generation: 1, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, true, "21:9 ohne Kalibrierung: keine geratene Spur");

  storage.set("loadingCalibration_v1", JSON.stringify({ enabled: true, scale: 100, x: 0, y: 0 }));
  app.storageChange("loadingCalibration_v1");
  assert.equal(app.stage.hidden, false);
  const first = app.stage.querySelector('.trk[data-team="1"][data-slot="0"]');
  // Base grid 2560×1440 on 2560×1080: scale 0.75, centred horizontally by (2560-1920)/2.
  const scale = 0.75;
  assert.equal(parseFloat(first.style.left), (2560 - 2560 * scale) / 2 + 316 * scale + scale);

  // The offset moves all tracks equally; values outside the limits are clamped.
  storage.set("loadingCalibration_v1", JSON.stringify({ enabled: true, scale: 999, x: 10, y: -500 }));
  app.storageChange("loadingCalibration_v1");
  const clamped = app.stage.querySelector('.trk[data-team="1"][data-slot="0"]');
  const maxScale = 0.75 * 2; // scale is clamped at 200 %
  assert.equal(parseFloat(clamped.style.left), (2560 - 2560 * maxScale) / 2 + 2560 * 0.1 + 316 * maxScale + maxScale);
  // y is clamped at -50 %, not -500 %.
  assert.equal(parseFloat(clamped.style.top), (1080 - 1440 * maxScale) / 2 - 1080 * 0.5 + (91 + 4) * maxScale);
});

test("Präsentationssuppression erhält dieselbe Generation ohne erneuten Einflug", async () => {
  const app = boot({ width: 1920, height: 1080 });
  await Promise.resolve();
  const base = { active: true, generation: 4, lifecycle: "loading", presentation: "visible", reason: null, mode: "CLASSIC", mapId: 11, players: roster() };
  app.emit({ ...base, revision: 1 });
  assert.equal(app.stage.hidden, false);
  assert.equal(app.stage.querySelector(".trk").style.animationDelay, "0ms");
  app.emit({ ...base, revision: 2, presentation: "loadingSuppressed", reason: "notForeground" });
  assert.equal(app.stage.hidden, true);
  assert.equal(app.stage.dataset.loadingReason, "notForeground");
  app.emit({ ...base, revision: 3 });
  assert.equal(app.stage.hidden, false);
  assert.equal(app.stage.querySelector(".trk").style.animation, "none");
  for (const [index, reason] of ["disabled", "liveOnly", "unsupportedLayout"].entries()) {
    const players = reason === "unsupportedLayout" ? roster().map((p) => ({ ...p, slot: 0 })) : roster();
    app.emit({ ...base, revision: index * 2 + 4, presentation: "loadingSuppressed", reason, players });
    assert.equal(app.stage.hidden, true);
    assert.equal(app.stage.dataset.loadingReason, reason);
    app.emit({ ...base, revision: index * 2 + 5 });
    assert.equal(app.stage.hidden, false);
    assert.equal(app.stage.querySelector(".trk").style.animation, "none");
  }
  app.setEnabled(false);
  assert.equal(app.stage.hidden, true);
  assert.equal(app.stage.dataset.loadingReason, "disabled");
  app.setEnabled(true);
  assert.equal(app.stage.hidden, false);
  app.window.close();
});

test("Identität und Roster wachsen ohne neue Generation inkrementell", () => {
  const app = boot({ width: 1920, height: 1080 });
  const base = { active: true, generation: 1, lifecycle: "awaitTarget", presentation: "loadingSuppressed", mode: "CLASSIC", mapId: 11 };
  app.emit({ ...base, revision: 1, reason: "rosterPending", players: [] });
  assert.equal(app.stage.hidden, true);
  app.emit({ ...base, revision: 2, reason: "identityPending", players: roster().map((p) => ({ ...p, self: false })) });
  assert.equal(app.stage.hidden, true);
  const players = roster().map(({ tier, division, mainRole, ...p }) => p);
  app.emit({ ...base, revision: 3, presentation: "visible", reason: null, players });
  assert.equal(app.stage.hidden, true, "keine erfundenen Statistikwerte");
  players[0].tier = "GOLD";
  players[0].division = "II";
  app.emit({ ...base, revision: 4, presentation: "visible", reason: null, players });
  assert.equal(app.stage.hidden, false);
  assert.equal(app.stage.querySelectorAll(".trk").length, 1);
  app.emit({ ...base, revision: 5, presentation: "visible", reason: null, players: roster() });
  assert.equal(app.stage.querySelectorAll(".trk").length, 10);
  app.window.close();
});

test("lokale Geometrie-Diagnose erholt sich durch Resize und Kalibrierung", async () => {
  const app = boot({ width: 2560, height: 1080 });
  app.emit({ active: true, generation: 1, revision: 1, players: roster() });
  assert.equal(app.stage.dataset.loadingReason, "unsupportedLayout");
  Object.defineProperty(app.window, "innerWidth", { value: 1920, configurable: true });
  app.window.dispatchEvent(new app.window.Event("resize"));
  await new Promise((resolve) => app.window.requestAnimationFrame(resolve));
  assert.equal(app.stage.hidden, false);
  assert.equal(app.stage.dataset.loadingReason, "");
  app.emit({ active: true, generation: 1, revision: 2, players: roster(), presentation: "loadingSuppressed", reason: "unsupportedLayout" });
  app.storage.set("loadingCalibration_v1", JSON.stringify({ enabled: true, scale: 100, x: 0, y: 0 }));
  app.storageChange("loadingCalibration_v1");
  assert.equal(app.stage.hidden, false);
  app.window.close();
});

test("Replay wartet auf Listener und verliert gegen neuere Revisionen", async () => {
  let ready;
  const listenReady = new Promise((resolve) => { ready = resolve; });
  let replay;
  const app = boot({ width: 1920, height: 1080, listenReady,
    replay: (emit) => { replay = emit; return Promise.resolve(null); } });
  assert.deepEqual(app.calls, []);
  ready();
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(app.calls, ["replay_runtime_snapshot"]);
  app.emit({ active: true, generation: 2, revision: 3, players: roster() });
  replay({ active: false, generation: 2, revision: 2 });
  replay({ active: false, generation: 2, revision: 3 });
  assert.equal(app.stage.hidden, false);
  replay({ active: false, generation: 2, revision: 4, lifecycle: "started", reason: "alreadyStarted" });
  assert.equal(app.stage.hidden, true);
  assert.equal(app.stage.dataset.loadingReason, "alreadyStarted");
  app.emit({ active: true, generation: 2, revision: 5, players: roster() });
  assert.equal(app.stage.hidden, true);
  app.emit({ active: true, generation: 3, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, false);
  assert.notEqual(app.stage.querySelector(".trk").style.animation, "none");
  app.window.close();
});

test("fehlgeschlagener Listener löst kein Replay aus", async () => {
  const app = boot({ width: 1920, height: 1080, listenReady: Promise.reject(new Error("synthetic listen failure")) });
  app.window.console.warn = () => {};
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(app.calls, []);
  app.window.close();
});

test("Standalone publiziert und replayt dasselbe vollständige Loading-Envelope", async () => {
  const code = readFileSync(join(__dirname, "..", "..", "tools", "standalone", "backend.js"), "utf8");
  const timers = [];
  const context = vm.createContext({ window: { addEventListener() {} }, localStorage: { getItem: () => null },
    location: { search: "" }, URLSearchParams, console, Date, setTimeout: (fn) => timers.push(fn), setInterval() {},
    LolData: { version: null, loadMeta() {} } });
  vm.runInContext(code, context, { filename: "standalone/backend.js" });
  const api = context.window.__STANDALONE__;
  const liveBefore = JSON.stringify(api.livePayload());
  const expected = JSON.parse(JSON.stringify(api.loadingSnapshot()));
  assert.deepEqual(Object.keys(expected).sort(), ["active", "generation", "revision", "lifecycle", "presentation", "reason", "mode", "mapId", "players"].sort());
  assert.equal(expected.players.length, 10);
  assert.deepEqual(expected.players.filter((p) => p.team === 1).map((p) => p.slot), [0, 1, 2, 3, 4]);
  assert.deepEqual(expected.players.filter((p) => p.team === 2).map((p) => p.slot), [0, 1, 2, 3, 4]);
  assert.deepEqual(expected.players.filter((p) => p.self).map((p) => [p.team, p.slot, p.championId]), [[1, 0, 103]]);
  const delivered = [];
  await context.window.__TAURI__.event.listen("loading-screen", (event) => delivered.push(JSON.parse(JSON.stringify(event.payload))));
  context.LolData.version = "synthetic";
  assert.equal(timers.length, 1);
  timers.shift()();
  await context.window.__TAURI__.core.invoke("replay_runtime_snapshot");
  await context.window.__TAURI__.core.invoke("replay_runtime_snapshot");
  assert.deepEqual(delivered, [expected, expected, expected]);
  assert.equal(JSON.stringify(api.livePayload()), liveBefore);
  const app = boot({ width: 1920, height: 1080 });
  app.emit(expected);
  assert.equal(app.stage.hidden, false);
  assert.equal(app.stage.querySelectorAll(".trk").length, 10);
  app.emit({ ...expected, active: false, revision: 2, lifecycle: "ended", presentation: "hidden", reason: "sessionEnded", players: [] });
  app.emit(expected);
  assert.equal(app.stage.hidden, true);
  app.window.close();
});

test("veraltete oder beendete Sessions reaktivieren die Spur nie", async () => {
  const app = boot({ width: 1920, height: 1080 });
  await new Promise((r) => setTimeout(r, 0));
  app.emit({ active: true, generation: 2, revision: 3, players: roster() });
  assert.equal(app.stage.hidden, false);
  // An older revision of the same generation and an older generation are ignored.
  app.emit({ active: false, generation: 2, revision: 2 });
  app.emit({ active: false, generation: 1, revision: 9 });
  assert.equal(app.stage.hidden, false);
  // Ending the session clears the track; a later active packet of the same generation stays dead.
  app.emit({ active: false, generation: 2, revision: 4 });
  assert.equal(app.stage.hidden, true);
  app.emit({ active: true, generation: 2, revision: 5, players: roster() });
  assert.equal(app.stage.hidden, true);
  // Only the next generation shows again.
  app.emit({ active: true, generation: 3, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, false);
});
