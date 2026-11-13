// Golden cases for the `overlay_loadscreen` module of companion-core (the
// loading-screen tracks of ui/loadscreen.js: revision rule, layout of the ten
// tracks, field formatting, visibility).
//
// loadscreen.js is an IIFE that renders into a DOM and reads window size,
// AppStorage, the master switch and the Tauri event channel, so the shared
// loadUi() sandbox cannot load it. Like cases/minimap.mjs this module loads
// the real script (with the real dom.js and shared.js, as the window does)
// into its own jsdom window, drives it with the ops of a case and records the
// rendered DOM after every op. The script never reads a clock, but the
// window gets the same pinned FixedDate as every other oracle sandbox.
// scripts stays empty so run.mjs's loadUi call is a no-op.
//
// Every case is pre-run once at import time (top-level await) and the
// dispatcher only looks the result up by id; cases record
// fn: "Date.__loadscreenOracle" with args [id, setup, ops]. The Rust test
// replays the ops against the pure port. Ops:
//   emit     — one `loading-screen` event payload reaches the listener
//   storage  — AppStorage key changes (value null removes it) and the change
//              listener fires, exactly like the storage events of the window
//   enabled  — the master switch flips and its onChange listener fires
//   resize   — the window size changes and the resize frame renders
// The result is one entry per op: { hidden, reason, scale, tracks[] } with
// reason = stage.dataset.loadingReason, scale = the --s the tracks were laid
// out with (null while hidden, because the property is sticky in the DOM),
// and per track its position, lane flag, entry animation, fields in order and
// the form glyph run with its accessible label (I18N.t is the identity here,
// so labels carry the keys).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { JSDOM } from "jsdom";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");
const SRC = readFileSync(join(UI_DIR, "loadscreen.js"), "utf8");
const SHARED = readFileSync(join(UI_DIR, "shared.js"), "utf8");
const DOM = readFileSync(join(UI_DIR, "dom.js"), "utf8");

function boot({ width, height, storage }) {
  const dom = new JSDOM(`<!doctype html><html><body><div id="stage" hidden></div></body></html>`, {
    url: "https://tauri.localhost/",
    pretendToBeVisual: true,
    runScripts: "outside-only",
  });
  const { window } = dom;
  window.Date = FixedDate;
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
  let enabled = true;
  let controlChange = null;
  window.overlayControl = { isEnabled: () => enabled, onChange(fn) { controlChange = fn; } };
  let receive = null;
  window.__TAURI__ = {
    event: { listen: (_name, fn) => { receive = fn; return Promise.resolve(() => {}); } },
    core: { invoke: () => Promise.resolve(null) },
  };
  const ctx = dom.getInternalVMContext();
  vm.runInContext(DOM, ctx, { filename: "dom.js" });
  vm.runInContext(SHARED, ctx, { filename: "shared.js" });
  vm.runInContext(SRC, ctx, { filename: "loadscreen.js" });
  return {
    window,
    stage: window.document.getElementById("stage"),
    emit: (payload) => receive({ payload }),
    storageChange: (key) => listeners.get("change")?.({ key }),
    setEnabled: (value) => { enabled = value; controlChange?.(); },
  };
}

const num = (text) => parseFloat(text);

function capture(app) {
  const hidden = app.stage.hidden;
  const tracks = [...app.stage.querySelectorAll(".trk")].map((trk) => {
    const fields = [...trk.children].filter((node) => /\bf-(role|rank|wr|form|kda)\b/.test(node.className));
    const glyphs = trk.querySelector(".f-run");
    return {
      team: Number(trk.dataset.team),
      slot: Number(trk.dataset.slot),
      lane: trk.classList.contains("lane"),
      left: num(trk.style.left),
      top: num(trk.style.top),
      height: num(trk.style.height),
      settled: trk.style.animation === "none",
      delayMs: trk.style.animationDelay ? num(trk.style.animationDelay) : null,
      fields: fields.map((node) => ({
        kind: node.className.replace(/^f /, ""),
        text: node.textContent,
        title: node.dataset.i18nTitle,
      })),
      run: glyphs ? glyphs.textContent : null,
      aria: glyphs ? glyphs.getAttribute("aria-label") : null,
    };
  });
  return {
    hidden,
    reason: app.stage.dataset.loadingReason ?? "",
    scale: hidden ? null : num(app.window.document.documentElement.style.getPropertyValue("--s")),
    tracks,
  };
}

async function run(setup, ops) {
  const storage = new Map(Object.entries(setup.storage ?? {}));
  const app = boot({ width: setup.width, height: setup.height, storage });
  await new Promise((resolve) => setTimeout(resolve, 0));
  const states = [];
  for (const op of ops) {
    if (op.op === "emit") {
      app.emit(op.payload);
    } else if (op.op === "storage") {
      if (op.value === null) storage.delete(op.key);
      else storage.set(op.key, op.value);
      app.storageChange(op.key);
    } else if (op.op === "enabled") {
      app.setEnabled(op.value);
    } else if (op.op === "resize") {
      Object.defineProperty(app.window, "innerWidth", { value: op.width, configurable: true });
      Object.defineProperty(app.window, "innerHeight", { value: op.height, configurable: true });
      app.window.dispatchEvent(new app.window.Event("resize"));
      await new Promise((resolve) => app.window.requestAnimationFrame(resolve));
    } else {
      throw new Error(`unknown loadscreen oracle op ${op.op}`);
    }
    states.push(capture(app));
  }
  app.window.close();
  return states;
}

// Fixtures. Rosters carry only JSON, so the Rust test reads the same args.

const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

// The roster of ui/tests/loadscreen.test.mjs: self is team 1 slot 2.
const roster = (over = (p) => p) => Array.from({ length: 10 }, (_, i) => over({
  team: i < 5 ? 1 : 2,
  slot: i % 5,
  self: i === 2,
  championId: 100 + i,
  name: `P${i}`,
  tier: "GOLD",
  division: "II",
  mainRole: ROLES[i % 5],
}, i));

// A roster with every stat the tracks print, varied so each formatting branch
// (rounding, ties, apex tiers, unranked, bots, missing data) shows up.
const statRoster = () => roster((p, i) => {
  const rows = [
    { tier: "PLATINUM", division: "I", champGames: 40, champWins: 22, champKda: { k: 4.5, d: 3, a: 6 },
      recentGames: 10, recentWinRate: 0.6, recentResults: [true, false, true, false, true].map((win) => ({ win, championId: null })) },
    { tier: "DIAMOND", division: "II", champGames: 45, champWins: 25, champKda: { k: 5.5, d: 4, a: 7 },
      recentGames: 10, recentWinRate: 0.4, recentResults: [false, true, false, true, false, true, true, false, true, true, true, false].map((win) => ({ win })) },
    { tier: "MASTER", division: "I", champGames: 3, champWins: 1, champKda: { k: 3, d: 0, a: 0 }, recentGames: 7, recentWinRate: 0.5 },
    { tier: "GRANDMASTER", division: "I", champGames: 7, champWins: 5, champKda: { k: 2, d: 0, a: 5 }, recentGames: 3, recentWinRate: 2 },
    { tier: "CHALLENGER", champGames: 200, champWins: 101, champKda: { k: 1, d: 8, a: 1 } },
    { tier: "NONE", champGames: 0, champWins: 0, recentGames: 5, recentWinRate: 0.7 },
    { tier: "", division: "NA", champGames: 10, champWins: 11, champKda: { k: -1, d: 1, a: 1 } },
    { tier: "UNKNOWNTIER", division: "IV", champGames: 5, champWins: 3, champKda: { k: 4, d: 4, a: 1 } },
    { bot: true, tier: "GOLD", division: "I", champGames: 12, champWins: 6, champKda: { k: 7, d: 2, a: 9 } },
    { tier: "SILVER", division: "III", champGames: 9, champWins: 4, champKda: { k: 6, d: 8, a: 3 },
      recentResults: [{ win: true }, { win: "yes" }] },
  ];
  return { ...p, ...rows[i] };
});

const ok = (over = {}) => ({ active: true, generation: 1, revision: 1, players: roster(), ...over });
const emit = (payload) => ({ op: "emit", payload });
const store = (key, value) => ({ op: "storage", key, value });

const cases = [];
const addCase = (id, setup, ops) => cases.push({ id, setup, ops });

const W1080 = { width: 1920, height: 1080 };
const W1440 = { width: 2560, height: 1440 };

// Layout at the two verified 16:9 sizes, plain roster and full stats.
addCase("layout-1920x1080-roster", W1080, [emit(ok())]);
addCase("layout-2560x1440-roster", W1440, [emit(ok())]);
addCase("layout-1920x1080-stats", W1080, [emit(ok({ players: statRoster() }))]);
addCase("layout-2560x1440-stats", W1440, [emit(ok({ players: statRoster() }))]);
// Window sizes are rounded to whole pixels: two pixels off 16:9 still lay out.
addCase("layout-tolerance-edge", { width: 1922, height: 1080 }, [emit(ok())]);
addCase("layout-tolerance-exceeded", { width: 1923, height: 1080 }, [emit(ok())]);

// The own team's card is always the top row, even on the red side.
addCase("own-team-red-top-row", W1080, [
  emit(ok({ players: roster((p) => ({ ...p, self: p.team === 2 && p.slot === 2 })) })),
]);

// Lane opponent: exactly one opposing player with the own main role.
addCase("lane-unique-opponent", W1080, [emit(ok())]);
addCase("lane-ambiguous-opponent", W1080, [
  emit(ok({ players: roster((p) => (p.team === 2 && p.slot === 3 ? { ...p, mainRole: "MIDDLE" } : p)) })),
]);
addCase("lane-self-without-role", W1080, [
  emit(ok({ players: roster((p) => (p.self ? { ...p, mainRole: undefined } : p)) })),
]);
addCase("lane-role-aliases", W1080, [
  emit(ok({ players: roster((p) => ({ ...p, mainRole: ["TOP", "JGL", "mid", "ADC", "SUP"][p.slot] })) })),
]);

// Layout failures fail closed and name their reason.
addCase("unsupported-mode", W1080, [
  emit(ok({ mode: "CHERRY" })),
  emit(ok({ revision: 2, mode: "ARAM" })),
  emit(ok({ revision: 3, mode: null })),
  emit(ok({ revision: 4, mode: "" })),
]);
addCase("duplicate-slots", W1080, [emit(ok({ players: roster((p) => ({ ...p, slot: 0 })) }))]);
addCase("slot-out-of-range", W1080, [emit(ok({ players: roster((p) => (p.slot === 4 ? { ...p, slot: 5 } : p)) }))]);
addCase("team-out-of-range", W1080, [emit(ok({ players: roster((p) => (p.slot === 4 ? { ...p, team: 3 } : p)) }))]);
addCase("unbalanced-teams", W1080, [emit(ok({ players: roster((p) => (p.team === 2 ? { ...p, team: 1 } : p)) }))]);
addCase("null-player", W1080, [emit(ok({ players: [...roster().slice(0, 9), null] }))]);
addCase("two-selves", W1080, [emit(ok({ players: roster((p) => ({ ...p, self: p.slot === 2 })) }))]);
addCase("roster-pending", W1080, [emit(ok({ players: roster().slice(0, 9) }))]);
addCase("identity-pending", W1080, [emit(ok({ players: roster((p) => ({ ...p, self: false })) }))]);

// Calibration (test: abweichendes Format).
const CAL = "loadingCalibration_v1";
addCase("wide-without-calibration-is-hidden", { width: 2560, height: 1080 }, [emit(ok())]);
addCase("wide-with-calibration", { width: 2560, height: 1080 }, [
  emit(ok()),
  store(CAL, JSON.stringify({ enabled: true, scale: 100, x: 0, y: 0 })),
  store(CAL, JSON.stringify({ enabled: true, scale: 999, x: 10, y: -500 })),
  store(CAL, JSON.stringify({ enabled: true, scale: 80, x: -12.5, y: 3.25 })),
  store(CAL, JSON.stringify({ enabled: false, scale: 80, x: -12.5, y: 3.25 })),
  store(CAL, null),
]);
addCase("calibration-bounds-and-garbage", W1080, [
  emit(ok()),
  store(CAL, JSON.stringify({ enabled: true, scale: 1, x: -999, y: 999 })),
  store(CAL, JSON.stringify({ enabled: true, scale: "big", x: null })),
  store(CAL, JSON.stringify({ enabled: "true", scale: 150 })),
  store(CAL, "not json"),
  store(CAL, "42"),
  store(CAL, "null"),
]);
addCase("calibration-on-16x9", W1440, [
  store(CAL, JSON.stringify({ enabled: true, scale: 50, x: 5, y: 5 })),
  emit(ok()),
]);

// Field switches `lsField_<field>` (default on, only "0" turns a field off).
for (const field of ["role", "rank", "champwr", "form", "kda"]) {
  addCase(`field-off-${field}`, { ...W1080, storage: { [`lsField_${field}`]: "0" } }, [emit(ok({ players: statRoster() }))]);
}
addCase("field-value-one-is-on", { ...W1080, storage: { lsField_rank: "1", lsField_kda: "yes" } }, [emit(ok({ players: statRoster() }))]);
addCase("fields-all-off-hides-everything", {
  ...W1080,
  storage: { lsField_role: "0", lsField_rank: "0", lsField_champwr: "0", lsField_form: "0", lsField_kda: "0" },
}, [emit(ok({ players: statRoster() }))]);
addCase("field-toggle-live", W1080, [
  emit(ok({ players: statRoster() })),
  store("lsField_rank", "0"),
  store("lsField_form", "0"),
  store("lsField_rank", "1"),
  store("lsField_unrelated", "0"),
  store("uiLang_v1", "de"),
]);
addCase("form-glyphs-follow-form-field", { ...W1080, storage: { lsField_form: "0" } }, [
  emit(ok({ players: statRoster() })),
]);

// Test 1 data (16:9, ten tracks) is layout-1920x1080-roster. Test 3: presentation suppression
// keeps the generation without a second fly-in.
const base3 = { active: true, generation: 4, lifecycle: "loading", presentation: "visible", reason: null, mode: "CLASSIC", mapId: 11, players: roster() };
addCase("presentation-suppression-keeps-generation", W1080, [
  emit({ ...base3, revision: 1 }),
  emit({ ...base3, revision: 2, presentation: "loadingSuppressed", reason: "notForeground" }),
  emit({ ...base3, revision: 3 }),
  emit({ ...base3, revision: 4, presentation: "loadingSuppressed", reason: "disabled" }),
  emit({ ...base3, revision: 5 }),
  emit({ ...base3, revision: 6, presentation: "loadingSuppressed", reason: "liveOnly" }),
  emit({ ...base3, revision: 7 }),
  emit({ ...base3, revision: 8, presentation: "loadingSuppressed", reason: "unsupportedLayout", players: roster().map((p) => ({ ...p, slot: 0 })) }),
  emit({ ...base3, revision: 9 }),
  emit({ ...base3, revision: 10, presentation: "loadingSuppressed", reason: "alreadyStarted" }),
  emit({ ...base3, revision: 11, presentation: "hidden", reason: null }),
  emit({ ...base3, revision: 12, presentation: "somethingNew", reason: null }),
  emit({ ...base3, revision: 13, presentation: "loadingSuppressed", reason: "unsupportedLayout" }),
]);
addCase("master-switch-and-control", W1080, [
  emit(ok({ generation: 4, presentation: "visible" })),
  { op: "enabled", value: false },
  { op: "enabled", value: true },
  emit(ok({ generation: 4, revision: 2, active: true })),
  { op: "enabled", value: false },
  emit(ok({ generation: 4, revision: 3, active: false, players: [] })),
  { op: "enabled", value: true },
]);
addCase("master-switch-off-before-first-event", W1080, [
  { op: "enabled", value: false },
  emit(ok()),
  { op: "enabled", value: true },
]);

// Test 4: identity and roster grow within one generation without a new fly-in.
const base4 = { active: true, generation: 1, lifecycle: "awaitTarget", presentation: "loadingSuppressed", mode: "CLASSIC", mapId: 11 };
addCase("roster-grows-incrementally", W1080, (() => {
  const players = roster().map(({ tier, division, mainRole, ...p }) => p);
  const grown = players.map((p, i) => (i === 0 ? { ...p, tier: "GOLD", division: "II" } : p));
  return [
    emit({ ...base4, revision: 1, reason: "rosterPending", players: [] }),
    emit({ ...base4, revision: 2, reason: "identityPending", players: roster().map((p) => ({ ...p, self: false })) }),
    emit({ ...base4, revision: 3, presentation: "visible", reason: null, players }),
    emit({ ...base4, revision: 4, presentation: "visible", reason: null, players: grown }),
    emit({ ...base4, revision: 5, presentation: "visible", reason: null, players: roster() }),
  ];
})());

// Test 5: local geometry diagnostics recover through resize and calibration.
addCase("geometry-recovers-through-resize-and-calibration", { width: 2560, height: 1080 }, [
  emit(ok()),
  { op: "resize", width: 1920, height: 1080 },
  emit(ok({ revision: 2, presentation: "loadingSuppressed", reason: "unsupportedLayout" })),
  { op: "resize", width: 2560, height: 1080 },
  store(CAL, JSON.stringify({ enabled: true, scale: 100, x: 0, y: 0 })),
  { op: "resize", width: 0, height: 1080 },
  { op: "resize", width: 3840, height: 2160 },
]);

// Revision rule (tests 6 and 9): an older snapshot never replaces a newer one,
// an ended generation stays dead, only a newer generation shows again.
addCase("revision-older-and-ended-never-reactivate", W1080, [
  emit(ok({ generation: 2, revision: 3 })),
  emit({ active: false, generation: 2, revision: 2 }),
  emit({ active: false, generation: 1, revision: 9 }),
  emit({ active: false, generation: 2, revision: 4 }),
  emit(ok({ generation: 2, revision: 5 })),
  emit(ok({ generation: 3, revision: 1 })),
]);
addCase("revision-replay-loses-against-newer", W1080, [
  emit(ok({ generation: 2, revision: 3 })),
  emit({ active: false, generation: 2, revision: 2 }),
  emit({ active: false, generation: 2, revision: 3 }),
  emit({ active: false, generation: 2, revision: 4, lifecycle: "started", reason: "alreadyStarted" }),
  emit(ok({ generation: 2, revision: 5 })),
  emit(ok({ generation: 3, revision: 1 })),
]);
addCase("revision-equal-and-repeated", W1080, [
  emit(ok({ generation: 1, revision: 2 })),
  emit(ok({ generation: 1, revision: 2, players: roster().slice(0, 4) })),
  emit(ok({ generation: 1, revision: 1 })),
  emit(ok({ generation: 1, revision: 3 })),
]);
addCase("revision-new-generation-restarts-revisions", W1080, [
  emit(ok({ generation: 5, revision: 9 })),
  emit(ok({ generation: 6, revision: 1 })),
  emit(ok({ generation: 6, revision: 1 })),
  emit(ok({ generation: 5, revision: 10 })),
  emit(ok({ generation: 6, revision: 2 })),
]);
addCase("revision-invalid-payloads-are-dropped", W1080, [
  emit(null),
  emit({}),
  emit(ok({ active: "yes" })),
  emit(ok({ generation: -1 })),
  emit(ok({ generation: 1.5 })),
  emit(ok({ revision: 0 })),
  emit(ok({ revision: 1.5 })),
  emit(ok({ generation: "1" })),
  emit(ok({ generation: 9007199254740992 })),
  emit(ok({ generation: 0, revision: 1 })),
  emit(ok({ generation: 9007199254740991, revision: 9007199254740991 })),
]);
addCase("inactive-first-then-generation", W1080, [
  emit({ active: false, generation: 0, revision: 1 }),
  emit(ok({ generation: 0, revision: 2 })),
  emit(ok({ generation: 1, revision: 1 })),
]);
addCase("players-not-an-array", W1080, [
  emit({ active: true, generation: 1, revision: 1, players: "ten" }),
  emit({ active: true, generation: 1, revision: 2 }),
  emit(ok({ revision: 3 })),
]);

// Test 8, second half: the standalone envelope renders and the ended one stays dead.
const envelope = {
  active: true, generation: 1, revision: 1, lifecycle: "loading", presentation: "visible", reason: null, mode: "CLASSIC", mapId: 11,
  players: roster((p, i) => ({ ...p, self: i === 0 })),
};
addCase("standalone-envelope-then-ended", W1080, [
  emit(envelope),
  emit({ ...envelope, active: false, revision: 2, lifecycle: "ended", presentation: "hidden", reason: "sessionEnded", players: [] }),
  emit(envelope),
]);

const results = new Map();
for (const { id, setup, ops } of cases) {
  // JSON round trip: the args the golden records are exactly what the Rust
  // test replays, including the keys `undefined` dropped.
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, await run(wire.setup, wire.ops));
}

FixedDate.__loadscreenOracle = (id) => results.get(id);

export default {
  module: "overlay_loadscreen",
  scripts: [],
  cases: cases.map(({ id, setup, ops }) => ({ id, fn: "Date.__loadscreenOracle", args: [id, setup, ops] })),
};
