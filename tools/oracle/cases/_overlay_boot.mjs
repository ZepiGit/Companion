// Boots the real overlay page (overlay.html, dom.js, shared.js, i18n.js,
// overlay-control.js, augment-selection.js and overlay.js, in the order of
// ui/storage.js ENTRYPOINTS.overlay) in jsdom. Only the application boundaries
// are driven: Tauri events and invokes, storage, the monotonic and the wall
// clock, the window origin and size. The feature code is the shipped code.
//
// The same boot the integration tests of ui/tests/overlay-w2-integration.test.mjs
// use, kept here because the oracle must not import a test file.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { runInContext } from "node:vm";
import { JSDOM } from "jsdom";
import { ORACLE_NOW_MS } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");

const HTML = read("overlay.html");
const CHAIN = ["shared.js", "i18n.js", "dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js",
  "minimap-timers.js", "item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "overlay.js"];
// The enemy jungler tracker loads before overlay.js in ui/storage.js; a boot
// that does not ask for it runs without, so the other pages' goldens stay as
// they were recorded.
const TRACKER_CHAIN = [...CHAIN.slice(0, -1), "jungle-tracker.js", "overlay.js"];
const SOURCES = Object.fromEntries(TRACKER_CHAIN.map((name) => [name, read(name)]));

// The display's refresh interval of the fake `requestAnimationFrame`.
export const FRAME_MS = 1000 / 60;

export const settle = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); };

// The monotonic clock starts at a few seconds and the wall clock at the pinned
// oracle time, so a snapshot built from `Date.now()` of the pinned clock is
// fresh on arrival. Timers set by the page run on the monotonic clock.
// `onInvoke(command, args)` sees every Tauri invoke first; a value other than
// `undefined` (a promise included) is the answer, `undefined` leaves it to the
// default (the master switch snapshot, `null` for the rest).
//
// `tracker` boots the enemy jungler tracker with the page (`{ speech, reducedMotion,
// icons }`) and gives it the browser facilities it draws with, on the same two
// clocks: intervals, `requestAnimationFrame` on a 60 Hz display grid, a
// recording 2D canvas context, `matchMedia`, and a speech engine that is there
// (`speech: "ready"`) or missing. With `speechLog` (an array) the engine
// records every call into it, and `speech: "throws"` makes `speak` throw.
// `tracker.draws` collects every canvas command with the monotonic time it
// ran at.
export function boot({ storage = {}, origin = { x: 0, y: 0 }, dpr = 1, width = 1920, height = 1080, master = true, onInvoke, tracker = null } = {}) {
  const dom = new JSDOM(HTML, { runScripts: "outside-only", pretendToBeVisual: true, url: "http://localhost/overlay.html" });
  const w = dom.window;
  const run = (code) => runInContext(code, dom.getInternalVMContext());
  const clock = { mono: 1_000, wall: ORACLE_NOW_MS };
  const timers = new Map();
  let timerId = 0;
  w.performance.now = () => clock.mono;
  w.Date.now = () => clock.wall;
  w.setTimeout = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + Math.max(0, ms), fn }); return id; };
  w.clearTimeout = (id) => { timers.delete(id); };
  const draws = [];
  if (tracker) {
    w.setInterval = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + ms, fn, every: ms }); return id; };
    w.clearInterval = (id) => { timers.delete(id); };
    // The next display refresh strictly after now: a callback asked for from
    // inside a frame lands one refresh later.
    w.requestAnimationFrame = (callback) => {
      const id = ++timerId;
      const next = Math.floor(clock.mono / FRAME_MS + 1e-9) + 1;
      timers.set(id, { at: next * FRAME_MS, fn: () => callback(clock.mono) });
      return id;
    };
    w.cancelAnimationFrame = (id) => { timers.delete(id); };
    w.matchMedia = (media) => ({
      media, matches: !!tracker.reducedMotion && media.includes("prefers-reduced-motion"),
      addEventListener() {}, removeEventListener() {},
    });
    // jsdom has no canvas: a recording context stands in, one per element.
    w.HTMLCanvasElement.prototype.getContext = function getContext() {
      if (this.__context) return this.__context;
      const log = (name, ...args) => draws.push({ at: clock.mono, name, args });
      this.__context = {
        setTransform: (...args) => log("setTransform", ...args),
        clearRect: (...args) => log("clearRect", ...args),
        createRadialGradient: (...args) => {
          log("createRadialGradient", ...args);
          return { addColorStop: (offset, color) => log("addColorStop", offset, color) };
        },
        beginPath: () => log("beginPath"),
        arc: (...args) => log("arc", ...args),
        fill: () => log("fill"),
        set fillStyle(value) { log("fillStyle", typeof value); },
        get fillStyle() { return null; },
      };
      return this.__context;
    };
    // The page's speech engine is the WebView's; the oracle only decides
    // whether there is one.
    const speech = tracker.speech ?? "ready";
    if (tracker.speechLog) {
      // A recording engine: every method the page calls on it lands in the
      // log with its arguments, and every utterance remembers which
      // properties the page set on it, in order. `throws` makes `speak` throw.
      const log = tracker.speechLog;
      w.speechSynthesis = speech === "missing" ? undefined : new Proxy({}, {
        get: (target, name) => (typeof name !== "string" ? undefined : (...args) => {
          log.push({ call: name, args });
          if (name === "speak" && speech === "throws") throw new Error("no voice");
        }),
      });
      w.SpeechSynthesisUtterance = speech === "missing" ? undefined : function SpeechSynthesisUtterance(text) {
        const fields = { text }, assigned = [];
        return new Proxy(fields, {
          set(target, key, value) { target[key] = value; assigned.push(String(key)); return true; },
          get(target, key) { return key === "__assigned" ? assigned : target[key]; },
        });
      };
    } else {
      w.speechSynthesis = speech === "missing" ? undefined : { speak() {} };
      w.SpeechSynthesisUtterance = speech === "missing" ? undefined : class { constructor(text) { this.text = text; } };
    }
  }
  // `wall: false` moves only the monotonic clock: the arrival of evidence ages
  // while its source time does not.
  const advance = (ms, { wall = true } = {}) => {
    const end = clock.mono + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      if (wall) clock.wall += due[1].at - clock.mono;
      clock.mono = due[1].at;
      // An interval is armed again before it runs, so that stopping itself
      // from inside the callback works.
      if (due[1].every) timers.set(due[0], { ...due[1], at: due[1].at + due[1].every });
      else timers.delete(due[0]);
      due[1].fn();
    }
    if (wall) clock.wall += end - clock.mono;
    clock.mono = end;
  };
  const view = { dpr, width, height, origin: { ...origin } };
  Object.defineProperty(w, "devicePixelRatio", { configurable: true, get: () => view.dpr });
  Object.defineProperty(w, "innerWidth", { configurable: true, get: () => view.width });
  Object.defineProperty(w, "innerHeight", { configurable: true, get: () => view.height });
  let hidden = false;
  Object.defineProperty(w.document, "hidden", { configurable: true, get: () => hidden });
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
  const emit = (event, payload) => { for (const cb of [...(listeners.get(event) || [])]) cb({ event, payload }); };
  w.__TAURI__ = {
    event: {
      async listen(event, cb) {
        const set = listeners.get(event) || new Set();
        set.add(cb);
        listeners.set(event, set);
        return () => { set.delete(cb); };
      },
    },
    core: {
      async invoke(command, args) {
        const answered = onInvoke?.(command, args);
        if (answered !== undefined) return answered;
        if (command === "get_overlay_control") return { enabled: master, revision: 0 };
        return null;
      },
    },
    window: {
      getCurrentWindow: () => ({
        innerPosition: async () => ({ ...view.origin }), scaleFactor: async () => view.dpr,
        onMoved() {}, onScaleChanged() {},
      }),
    },
  };
  for (const name of tracker ? TRACKER_CHAIN : CHAIN) {
    // The catalogue load is network; the page only needs it not to run.
    if (name === "overlay.js") {
      run("LolData.load = () => {};");
      // The champion icon of the tracker's card: a URL once the catalogue
      // knows the champion, none before.
      if (tracker) w.LolData.champIconUrl = (id) => (tracker.icons ? `champ:${id}` : null);
    }
    run(SOURCES[name] + (name === "shared.js" ? "\nwindow.LolData = LolData;" : name === "i18n.js" ? "\nwindow.I18N = I18N;" : ""));
  }
  return {
    w, clock, advance, emit, setValue, view, draws,
    layer: w.document.getElementById("augment-badges"),
    setHidden(value) { hidden = value; w.document.dispatchEvent(new w.Event("visibilitychange")); },
    // The window moved or was resized: the page re-reads its origin on `resize`.
    resize() { w.dispatchEvent(new w.Event("resize")); },
    close() { w.dispatchEvent(new w.Event("pagehide")); w.close(); },
  };
}
