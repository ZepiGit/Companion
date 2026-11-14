// A jsdom window with the real shared.js, dom.js, i18n.js and profile-view.js
// for the champion pool and collection cases. The classic scripts run with
// script semantics (top-level const and let of one source stay visible to the
// next), so the functions under test are the very ones the app ships.
//
// What the window stubs is what main.js and tab-router.js provide: `invoke`
// (scripted, every call recorded), `log`, `switchTab` and `selectChampion`.
// Timers are held back and fired by hand (`flushTimers`), so a debounce is
// deterministic; `Date.now()` is pinned. `localeCompare` runs under en-US,
// whatever locale the machine that records the golden file has.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const SOURCES = ["shared.js", "dom.js", "i18n.js", "profile-view.js"].map((name) => [name, read(name)]);

export const ORACLE_NOW_MS = 1700000000000;
export const VERSION = "16.18.1";

// A scripted answer is a value, or `{ reject: text }`; a function answers per
// call. A command without an answer resolves to null.
export function makeProfileWindow({ lang = "en", champs = {}, script = {} } = {}) {
  const dom = new JSDOM('<!doctype html><body><div id="host"></div></body>', {
    runScripts: "outside-only",
    url: "https://tauri.localhost/",
  });
  const win = dom.window;
  const context = dom.getInternalVMContext();
  win.run = (code) => vm.runInContext(code, context);
  const store = lang === "en" ? {} : { uiLang_v1: lang };
  win.AppStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
    setItem: (key, value) => { store[key] = String(value); },
    removeItem: (key) => { delete store[key]; },
  };
  win.__TAURI__ = { event: { listen: async () => () => {} }, core: { invoke: async () => null } };

  win.__timers = [];
  let timerId = 0;
  win.setTimeout = (fn, ms) => { timerId += 1; win.__timers.push({ id: timerId, fn, ms }); return timerId; };
  win.clearTimeout = (id) => { win.__timers = win.__timers.filter((timer) => timer.id !== id); };
  // Fires what is due, oldest first; a timer that schedules another one is
  // fired in the same call.
  win.flushTimers = () => {
    while (win.__timers.length) {
      const [next] = win.__timers.splice(0, 1);
      next.fn();
    }
  };
  win.__calls = [];
  win.__script = script;
  win.__switched = [];
  win.__selected = [];
  win.invoke = (command, args) => {
    win.__calls.push({ command, args: JSON.parse(JSON.stringify(args ?? {})) });
    let answer = win.__script[command];
    if (typeof answer === "function") answer = answer(args);
    if (answer && typeof answer === "object" && "reject" in answer) return Promise.reject(answer.reject);
    return Promise.resolve(answer === undefined ? null : answer);
  };
  win.log = () => {};
  win.switchTab = (tab) => { win.__switched.push(tab); };
  win.selectChampion = (id, name) => { win.__selected.push({ id, name }); };

  for (const [name, source] of SOURCES) {
    // The stubs above are window properties, which the scripts reach as
    // globals; the sources themselves run unchanged.
    win.run(source);
    if (name === "shared.js") {
      win.run(`(() => {
        const collator = new Intl.Collator("en-US");
        String.prototype.localeCompare = function (that) { return collator.compare(String(this), String(that)); };
        const pinned = ${ORACLE_NOW_MS};
        Date.now = () => pinned;
        LolData.version = ${JSON.stringify(VERSION)};
        LolData.metaVersion = ${JSON.stringify(VERSION)};
      })()`);
      win.run(`LolData.champs = ${JSON.stringify(champs)};`);
    }
  }
  // dom.js installs its own `log`; the pages report failures through it.
  win.log = () => {};
  return win;
}

// Waits for the promise chains the window started (invoke answers are
// already-resolved promises, so a few macrotask turns settle every chain).
export async function settle() {
  for (let turn = 0; turn < 4; turn += 1) await new Promise((resolve) => setImmediate(resolve));
}

export const text = (node) => (node ? node.textContent : null);

export function projectCard(card) {
  if (!card) return null;
  const label = card.querySelector(".state-card-label");
  const body = card.querySelector(".state-card-body");
  const action = card.querySelector("button");
  return {
    kind: card.className.replace("state-card state-card--", ""),
    role: card.getAttribute("role"),
    title: label.dataset.i18n,
    body: body ? body.dataset.i18n : null,
    action: action ? action.dataset.i18n : null,
  };
}

export const projectImg = (img) => (img ? {
  src: img.getAttribute("src"),
  title: img.title,
  alt: img.alt,
  hidden: img.hidden,
} : null);
