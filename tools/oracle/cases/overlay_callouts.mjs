// Golden cases for the voice callouts of the enemy jungle tracker
// (companion-core `overlay::callouts`, companion-overlay `speech` and the
// store's callout path).
//
// Nothing here computes a result. Two parts:
//
// 1. The pure side of ui/jungle-tracker.js, from the real script in a sandbox
//    of its own: `speechText` for every place in every UI language, the
//    `SPEECH` table, and `createSpeech().consider` step by step against a
//    recording engine (one that is there, one that is missing, one whose
//    `speak` throws), with its state after each step.
// 2. The real overlay page in jsdom (cases/_overlay_boot.mjs): overlay.html,
//    overlay.js, jungle-tracker.js and the scripts they boot with. The speech
//    engine is a recording one: every method the page calls on
//    `speechSynthesis` lands in the log with its arguments, and every
//    utterance remembers which properties the page set on it. Only the
//    application boundaries are driven, with the ops of
//    overlay_jungler_panel.mjs (snapshot, hydrate, hydrateFail, storage,
//    control, move, key, hidden, advance) plus
//      speechError { index, error }  the engine reports `error` (null: none)
//                                    on the `index`th spoken utterance
//    One record per op: the engine calls during it, the speech note of the
//    card (or null), whether the card was rebuilt and whether it is hidden.
//
// Cases record fn: "Date.__calloutsOracle" with args [part, id, ...]; the runs
// happen at import time, the function only hands out the result.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";
import { boot, settle } from "./_overlay_boot.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const SOURCE = readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "jungle-tracker.js"), "utf8");
const json = (value) => JSON.parse(JSON.stringify(value));

// ---------------------------------------------------------------------------
// Part 1: the pure side.

function loadTracker(lang) {
  const sandbox = { window: {}, I18N: { t: (key) => key, getLang: () => lang.value }, console };
  vm.createContext(sandbox);
  vm.runInContext(SOURCE, sandbox, { filename: "ui/jungle-tracker.js" });
  return sandbox.window.JungleTracker;
}
const lang = { value: "en" };
const T = loadTracker(lang);

// What the page set on an utterance, in order, and what it holds.
function utteranceOf(u) {
  const assigned = {};
  for (const key of u.__assigned) assigned[key] = typeof u[key] === "function" ? "function" : u[key];
  return { text: u.text, assigned, order: [...u.__assigned] };
}
function recordingEngine(mode, log) {
  const synth = new Proxy({}, {
    get: (target, name) => (typeof name !== "string" ? undefined : (...args) => {
      log.push({ call: name, args });
      if (name === "speak" && mode === "throws") throw new Error("no voice");
    }),
  });
  function Utterance(text) {
    const fields = { text }, assigned = [];
    return new Proxy(fields, {
      set(target, key, value) { target[key] = value; assigned.push(String(key)); return true; },
      get(target, key) { return key === "__assigned" ? assigned : target[key]; },
    });
  }
  return mode === "missing" ? { synth: undefined, Utterance: undefined } : { synth, Utterance };
}
const callsOf = (entries) => entries.map((entry) => (entry.call === "speak"
  ? { call: "speak", utterance: utteranceOf(entry.args[0]) }
  : { call: entry.call, args: json(entry.args) }));

// Steps: { snapshot, source, allowed, now, lang } considers a snapshot (raw, as
// the page validates it), { error, index } reports an engine error on the
// `index`th spoken utterance.
function considerRun(engine, steps) {
  const log = [];
  const { synth, Utterance } = recordingEngine(engine, log);
  let now = 0;
  const speech = T.createSpeech({ synth, Utterance, getLang: () => lang.value, now: () => now });
  let notified = 0;
  speech.onState(() => { notified++; });
  const out = [{ state: speech.getState() }];
  for (const step of steps) {
    const before = log.length;
    notified = 0;
    let result = null;
    if (step.error !== undefined) {
      const spoken = log.filter((entry) => entry.call === "speak");
      spoken[step.index].args[0].onerror({ error: step.error === null ? undefined : step.error });
    } else {
      now = step.now;
      lang.value = step.lang ?? "en";
      const snapshot = step.snapshot === null ? null : T.validateSnapshot(step.snapshot);
      const options = { source: step.source ?? "event" };
      if (step.allowed !== undefined) options.allowed = step.allowed;
      result = speech.consider(snapshot, options);
    }
    out.push({ result, calls: callsOf(log.slice(before)), notified, state: speech.getState() });
  }
  lang.value = "en";
  return out;
}

const NOW = 1_800_000_000_000; // ms
const CONFIG = { enabled: true, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 };
const pureSighting = (extra = {}) => ({
  type: "jungler_sighting", champion: "Hecarim", location: "Dragon Pit", region: "river", unseen_s: 20,
  game_time: 600, timestamp: NOW / 1000, reason: "appeared", ...extra,
});
const pureSnap = (extra = {}, sighting = {}) => ({
  schemaVersion: 1, revision: 1, sessionKey: "g1", gameTime: 600, status: "tracking", reason: null, config: { ...CONFIG },
  observedAtUnixMs: NOW, geometry: null, jungler: null, probability: null, sighting: pureSighting(sighting), ...extra,
});
const step = (snapshot, extra = {}) => ({ snapshot, now: NOW + 1000, ...extra });

const pure = [];
const addPure = (id, args, result) => pure.push({ id, args, result });

addPure("the-table", ["table"], json({ templates: T.SPEECH.templates, langTags: T.SPEECH.langTags, maxAgeMs: 10000 }));
for (const code of ["en", "es", "fr", "de", "ko", "xx"]) {
  const places = [...Object.keys(T.SPEECH.locations.en), "Somewhere New", ""];
  addPure(`speech-text-${code}`, ["speechText", code, places], places.map((place) => T.speechText(place, code)));
}

const considerCases = {
  "only-an-appeared-event-speaks-once-per-session-and-stamp": ["ready", [
    step(pureSnap()), step(pureSnap({ revision: 2 })),
    step(pureSnap({}, { reason: "moved", timestamp: NOW / 1000 + 5 })),
    step(pureSnap({ sessionKey: "g2" })),
  ]],
  "a-hydrated-alert-is-remembered-and-never-spoken": ["ready", [
    step(pureSnap(), { source: "snapshot" }), step(pureSnap({ revision: 2 })),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 }), { source: "command" }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 })),
  ]],
  "callouts-follow-the-config-and-the-master-switch": ["ready", [
    step(pureSnap({ config: { ...CONFIG, calloutsEnabled: false } })),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 }), { allowed: false }),
    step(pureSnap({ config: { ...CONFIG, enabled: false } }, { timestamp: NOW / 1000 + 2 })),
    step(pureSnap({ config: { ...CONFIG, calloutsEnabled: false } })),
    step(pureSnap({}, { timestamp: NOW / 1000 + 3 })),
  ]],
  "the-freshness-window-is-ten-seconds": ["ready", [
    step(pureSnap(), { now: NOW + 10000 }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 }), { now: NOW + 11001 }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 }), { now: NOW }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 60 }), { now: NOW }),
    step(pureSnap({}, { timestamp: NOW / 1000 - 30 })),
  ]],
  "the-language-picks-the-template-and-the-tag": ["ready", [
    step(pureSnap(), { lang: "es" }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1, location: "Blue Top Outer Turret" }), { lang: "fr" }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 2 }), { lang: "de" }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 3 }), { lang: "ko" }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 4, location: "Somewhere New" }), { lang: "es" }),
  ]],
  "nothing-to-say-without-a-sighting-or-a-session": ["ready", [
    step(null), step(pureSnap({ sighting: null })), step(pureSnap({ sessionKey: null })),
    step(pureSnap({ sessionKey: "" })), step(pureSnap({ status: "disabled" })),
    step(pureSnap({ status: "needs_calibration" })),
  ]],
  "a-missing-engine-is-unavailable-and-says-nothing": ["missing", [
    step(pureSnap()), step(pureSnap({}, { timestamp: NOW / 1000 + 1 }), { source: "snapshot" }),
    step(pureSnap({}, { timestamp: NOW / 1000 + 2, reason: "moved" })),
  ]],
  "a-throwing-engine-is-an-error-until-it-speaks-again": ["throws", [
    step(pureSnap()), step(pureSnap({}, { timestamp: NOW / 1000 + 1 })),
  ]],
  "engine-errors-and-the-ones-that-are-no-failure": ["ready", [
    step(pureSnap()), { error: "interrupted", index: 0 }, { error: "canceled", index: 0 },
    { error: "synthesis-failed", index: 0 }, { error: null, index: 0 },
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 })),
    { error: "audio-busy", index: 1 },
  ]],
  "the-memory-holds-the-last-64-alerts": ["ready", [
    ...Array.from({ length: 64 }, (_, i) => step(pureSnap({}, { timestamp: NOW / 1000 + i }))),
    step(pureSnap({}, { timestamp: NOW / 1000 })),
    step(pureSnap({}, { timestamp: NOW / 1000 + 64 })),
    step(pureSnap({}, { timestamp: NOW / 1000 })),
    step(pureSnap({}, { timestamp: NOW / 1000 + 1 })),
    step(pureSnap({}, { timestamp: NOW / 1000 + 63 })),
  ]],
};
for (const [id, [engine, steps]] of Object.entries(considerCases)) {
  const wire = json(steps);
  addPure(`consider-${id}`, ["consider", engine, wire], considerRun(engine, wire));
}

// ---------------------------------------------------------------------------
// Part 2: the overlay page.

const ALWAYS = { mode: "always", key: "Tab" };
const SHOWN = { overlayHold_v1: JSON.stringify({ jungler: ALWAYS }) };
const SENSOR = 1_700_000_000; // Unix seconds; the page's wall clock starts there

const jungler = (extra = {}) => ({
  champion: "Hecarim", championId: 120, isDead: false, respawnSeconds: null, location: null, region: null,
  lastKnownLocation: null, miaDuration: 0, isMia: false, lastSeenAtGameTime: null, ...extra,
});
const sighting = (extra = {}) => ({
  type: "jungler_sighting", champion: "Hecarim", location: "Dragon Pit", region: "river", unseen_s: 20,
  game_time: 600, timestamp: SENSOR, reason: "appeared", ...extra,
});
// Snapshots without a probability frame: no fade runs, so every timer of the
// page lands on a whole millisecond and the wall clock moves exactly.
const feed = () => {
  let revision = 0;
  return (extra = {}) => ({
    schemaVersion: 1, revision: ++revision, sessionKey: "g1", gameTime: 600, status: "tracking", reason: null,
    config: { ...CONFIG }, observedAtUnixMs: 0, geometry: null, jungler: jungler(), probability: null, sighting: null,
    ...extra,
  });
};

const op = (name, fields) => ({ op: name, ...fields });
const snapshot = (payload, stamp = true) => op("snapshot", { payload, stamp });
const store = (key, value) => op("storage", { key, value });
const control = (enabled, revision) => op("control", { enabled, revision });
const move = (on) => op("move", { on });
const key = (name, down) => op("key", { key: name, down });
const hidden = (value) => op("hidden", { value });
const advance = (ms) => op("advance", { ms });
const hydrate = (call, payload, stamp = true) => op("hydrate", { call, payload, stamp });
const hydrateFail = (call) => op("hydrateFail", { call });
const speechError = (index, error) => op("speechError", { index, error });

async function runPage(setup, ops) {
  const hydration = [];
  const speechLog = [];
  const app = boot({
    storage: setup.storage ?? {},
    tracker: { speech: setup.speech, speechLog },
    onInvoke: (command) => {
      if (command !== "get_jungle_tracker_snapshot") return undefined;
      return new Promise((resolve, reject) => hydration.push({ resolve, reject }));
    },
  });
  await settle();
  const doc = app.w.document;
  const node = doc.getElementById("jungler");
  let rebuilds = 0;
  const replace = node.replaceChildren.bind(node);
  node.replaceChildren = (...nodes) => { rebuilds++; replace(...nodes); };
  let logged = speechLog.length;
  const states = [];
  for (const step of ops) {
    rebuilds = 0;
    if (step.op === "snapshot") {
      app.emit("jungle-tracker", { ...json(step.payload), observedAtUnixMs: app.clock.wall - (step.stamp === true ? 0 : step.stamp) });
    } else if (step.op === "hydrate") {
      hydration[step.call].resolve({ ...json(step.payload), observedAtUnixMs: app.clock.wall - (step.stamp === true ? 0 : step.stamp) });
    } else if (step.op === "hydrateFail") hydration[step.call].reject(new Error("offline"));
    else if (step.op === "storage") app.setValue(step.key, step.value);
    else if (step.op === "control") app.emit("overlay-control", { enabled: step.enabled, revision: step.revision });
    else if (step.op === "move") app.emit("move-mode", { on: step.on });
    else if (step.op === "key") app.emit("global-key", { key: step.key, down: step.down });
    else if (step.op === "hidden") app.setHidden(step.value);
    else if (step.op === "advance") app.advance(step.ms);
    else if (step.op === "speechError") {
      const spoken = speechLog.filter((entry) => entry.call === "speak");
      spoken[step.index].args[0].onerror({ error: step.error === null ? undefined : step.error });
    } else throw new Error(`unknown callouts oracle op ${step.op}`);
    await settle();
    const note = node.querySelector(".ov-jungler__note--error");
    states.push({
      calls: callsOf(speechLog.slice(logged)),
      note: note ? note.textContent : null,
      rebuilt: rebuilds > 0,
      hidden: node.hidden,
    });
    logged = speechLog.length;
  }
  app.close();
  return states;
}

const page = [];
const addPage = (id, setup, ops) => page.push({ id, setup, ops });

{
  const next = feed();
  addPage("an-appeared-sighting-is-spoken-once", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting({ reason: "moved", timestamp: SENSOR + 5 }) })),
    snapshot(next({ sessionKey: "g2", sighting: sighting() })),
    snapshot(next({ sessionKey: "g2", sighting: null })),
  ]);
}
{
  const next = feed();
  addPage("two-sightings-at-once-queue-and-nothing-is-cancelled", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1, location: "Baron Pit" }) })),
  ]);
}
{
  const next = feed();
  addPage("the-start-snapshot-is-remembered-and-never-spoken", { storage: SHOWN }, [
    hydrate(0, next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })),
  ]);
}
{
  const next = feed();
  addPage("an-event-before-the-start-snapshot-speaks-and-the-older-answer-says-nothing", { storage: SHOWN }, [
    snapshot({ ...next({ sighting: sighting() }), revision: 5 }),
    hydrate(0, { ...next({ sighting: sighting({ timestamp: SENSOR + 1 }) }), revision: 3 }),
    snapshot({ ...next({ sighting: sighting({ timestamp: SENSOR + 1 }) }), revision: 6 }),
  ]);
}
{
  const next = feed();
  addPage("a-start-snapshot-newer-than-the-events-only-remembers", { storage: SHOWN }, [
    snapshot(next()),
    hydrate(0, { ...next({ sighting: sighting() }), revision: 5 }),
    snapshot({ ...next({ sighting: sighting() }), revision: 6 }),
  ]);
}
{
  const next = feed();
  addPage("a-failed-start-snapshot-and-its-retry-say-nothing", { storage: SHOWN }, [
    hydrateFail(0), advance(5000), hydrate(1, next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting() })),
  ]);
}
{
  const next = feed();
  const off = { ...CONFIG, calloutsEnabled: false };
  addPage("the-switches-in-the-snapshot-apply-at-once", { storage: SHOWN }, [
    snapshot(next({ config: off, sighting: sighting() })),
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })),
    snapshot(next({ config: { ...CONFIG, enabled: false }, sighting: sighting({ timestamp: SENSOR + 2 }) })),
    snapshot(next({ config: off, sighting: sighting({ timestamp: SENSOR + 3 }) })),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 4 }) })),
  ]);
}
{
  const next = feed();
  addPage("the-master-switch-silences-and-restores", { storage: SHOWN }, [
    control(false, 1), snapshot(next({ sighting: sighting() })),
    control(true, 2), snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })),
  ]);
}
{
  const next = feed();
  addPage("the-hold-key-move-mode-and-a-hidden-window-do-not-silence", { storage: {} }, [
    snapshot(next({ sighting: sighting() })),
    move(true), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })), move(false),
    hidden(true), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 2 }) })), hidden(false),
    key("Tab", true), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 3 }) })),
  ]);
}
{
  const next = feed();
  addPage("the-language-is-read-at-each-callout", { storage: { ...SHOWN, uiLang_v1: "de" } }, [
    snapshot(next({ sighting: sighting() })),
    store("uiLang_v1", "es"), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1, location: "Red Krugs" }) })),
    store("uiLang_v1", "fr"), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 2, location: "Top Alcove" }) })),
    store("uiLang_v1", "ko"), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 3 }) })),
    store("uiLang_v1", "de_DE"), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 4 }) })),
    store("uiLang_v1", "es"), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 5, location: "Somewhere New" }) })),
    store("uiLang_v1", null), snapshot(next({ sighting: sighting({ timestamp: SENSOR + 6, location: "Mid Top Bush" }) })),
  ]);
}
{
  const next = feed();
  addPage("the-freshness-window-is-ten-seconds-of-the-wall-clock", { storage: SHOWN }, [
    advance(10000), snapshot(next({ sighting: sighting() })),
    advance(1001), snapshot(next({ sessionKey: "g2", sighting: sighting() })),
    snapshot(next({ sessionKey: "g2", sighting: sighting() })),
    snapshot(next({ sessionKey: "g2", sighting: sighting({ timestamp: SENSOR + 2 }) })),
    snapshot(next({ sessionKey: "g2", sighting: sighting({ timestamp: SENSOR + 120 }) })),
  ]);
}
{
  const next = feed();
  addPage("an-old-observation-with-a-fresh-sighting-still-speaks", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() }), 60000),
  ]);
}
{
  const next = feed();
  addPage("nothing-to-say-without-a-session", { storage: SHOWN }, [
    snapshot(next({ sessionKey: null, sighting: sighting() })),
    snapshot(next({ sessionKey: "", sighting: sighting() })),
    snapshot(next({ status: "disabled", sighting: sighting() })),
    snapshot(next({ status: "needs_calibration", sighting: sighting() })),
  ]);
}
{
  const next = feed();
  const ops = [];
  for (let i = 0; i < 64; i++) ops.push(snapshot(next({ sighting: sighting({ timestamp: SENSOR + i }) })));
  ops.push(snapshot(next({ sighting: sighting() })));
  ops.push(snapshot(next({ sighting: sighting({ timestamp: SENSOR + 64 }) })));
  ops.push(snapshot(next({ sighting: sighting() })));
  ops.push(snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })));
  addPage("the-memory-holds-the-last-64-sightings", { storage: SHOWN }, ops);
}
{
  const next = feed();
  addPage("a-missing-engine-says-nothing-and-the-card-says-so", { storage: SHOWN, speech: "missing" }, [
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ config: { ...CONFIG, calloutsEnabled: false }, sighting: sighting({ timestamp: SENSOR + 1 }) })),
  ]);
}
{
  const next = feed();
  addPage("a-throwing-engine-reports-its-error-on-the-card", { storage: SHOWN, speech: "throws" }, [
    snapshot(next()),
    snapshot(next({ sighting: sighting() })),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })),
    snapshot(next({ config: { ...CONFIG, calloutsEnabled: false } })),
  ]);
}
{
  const next = feed();
  addPage("an-engine-error-shows-until-the-next-callout-succeeds", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })),
    speechError(0, "synthesis-failed"),
    speechError(0, "interrupted"),
    speechError(0, "canceled"),
    speechError(0, null),
    speechError(0, "synthesis-failed"),
    snapshot(next({ sighting: sighting({ timestamp: SENSOR + 1 }) })),
  ]);
}
{
  const next = feed();
  addPage("an-engine-error-while-the-card-is-hidden-shows-when-it-is-back", { storage: SHOWN }, [
    snapshot(next({ sighting: sighting() })),
    control(false, 1), speechError(0, "audio-busy"), control(true, 2),
    move(true), speechError(0, "audio-hardware"), move(false),
  ]);
}

const results = new Map();
for (const { id, setup, ops } of page) {
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, await runPage(wire.setup, wire.ops));
}
const pureResults = new Map(pure.map(({ id, result }) => [id, result]));

FixedDate.__calloutsOracle = (part, id) => (part === "page" ? results.get(id) : pureResults.get(id));

export default {
  module: "overlay_callouts",
  scripts: [],
  cases: [
    ...pure.map(({ id, args }) => ({ id, fn: "Date.__calloutsOracle", args: ["pure", id, ...args] })),
    ...page.map(({ id, setup, ops }) => {
      const wire = JSON.parse(JSON.stringify({ setup, ops }));
      return { id, fn: "Date.__calloutsOracle", args: ["page", id, wire.setup, wire.ops] };
    }),
  ],
};
