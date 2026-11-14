// Shared environment of the overlay-card oracle: the real ui/index.html in a
// jsdom window with the real scripts the settings page runs for the overlay
// cards (dom.js, shared.js, i18n.js, overlay-control.js, jungle-tracker.js,
// overlay-cards.js and, when asked for, loading-view.js), a stubbed
// AppStorage with the write queue semantics of ui/storage.js, and a scripted
// native bridge. Files starting with "_" are helpers; run.mjs does not load
// them as case modules.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { runInContext } from "node:vm";
import { JSDOM } from "jsdom";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const HTML = read("index.html");
const SOURCE = Object.fromEntries(
  ["dom.js", "shared.js", "i18n.js", "overlay-control.js", "jungle-tracker.js", "overlay-cards.js", "loading-view.js"].map((name) => [name, read(name)]),
);

const MAIN = read("main.js");
const slice = (from, to, label) => {
  const start = MAIN.indexOf(from);
  const end = MAIN.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`oracle: ${label} moved in ui/main.js`);
  return MAIN.slice(start, end);
};
// The real settings preview of ui/main.js: the gold row helpers, the gold
// target that feeds the hotkey diagram and the preview, the diagram, the inline
// preview and the preview-only target cycling.
const PREVIEW_SOURCE = [
  slice("// Accessible gold progress track", "function updateGoldTarget(", "the gold row helpers"),
  slice("function updateGoldTarget(", "// The diagram shows the real target chain", "updateGoldTarget"),
  slice("// The diagram shows the real target chain", "let wasInGame = false;", "the settings preview"),
].join("\n");
const ITEM_FIXTURE = JSON.parse(read("tests/fixtures/items-preview-16.18.1.json"));
export const ITEM_VERSION = "16.18.1";

export const tick = async () => { for (let i = 0; i < 25; i++) await Promise.resolve(); };

export function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

// The three legacy game-config buttons and the status line already exist in
// index.html (the app card); the fullscreen proxies mirror them.
export function makeEnv({ lang = "en", values = {}, loadingView = false, jungle = {}, now = 1_700_000_000_000 } = {}) {
  const dom = new JSDOM(HTML, { runScripts: "outside-only", pretendToBeVisual: true });
  const w = dom.window, doc = w.document, storageEvents = new w.EventTarget();
  // The page clock: the pinned oracle clock unless a case moves it.
  const clock = { ms: FixedDate.now() };
  w.Date = class extends Date {
    constructor(...args) { super(...(args.length ? args : [clock.ms])); }
    static now() { return clock.ms; }
  };
  const store = new Map(Object.entries({ uiLang_v1: lang, ...values }));
  const queue = [], calls = [], writes = [], logs = [], cycles = [];
  let flushImpl = async () => {}, overrideInvoke = null, inGame = false, fullscreen = false;
  let inlineCount = 0, controlCount = 0, flushCount = 0;
  const change = (key, oldValue, newValue) => {
    const event = new w.Event("change"); Object.assign(event, { key, oldValue, newValue }); storageEvents.dispatchEvent(event);
  };
  w.AppStorage = {
    getItem: (key) => store.get(key) ?? null,
    setItem(key, value) {
      const oldValue = store.get(key) ?? null;
      store.set(key, String(value)); queue.push({ key, oldValue, value: String(value) }); writes.push([key, String(value)]);
      change(key, oldValue, String(value));
    },
    removeItem(key) {
      const oldValue = store.get(key) ?? null; store.delete(key); queue.push({ key, oldValue, value: null }); writes.push([key, null]);
      change(key, oldValue, null);
    },
    addEventListener: (...args) => storageEvents.addEventListener(...args),
    removeEventListener: (...args) => storageEvents.removeEventListener(...args),
    async flush() {
      flushCount++;
      const pending = queue.splice(0);
      try { await flushImpl(); } catch (error) {
        for (const entry of pending.reverse()) {
          if (store.get(entry.key) !== entry.value && !(entry.value === null && !store.has(entry.key))) continue;
          if (entry.oldValue === null) store.delete(entry.key); else store.set(entry.key, entry.oldValue);
          change(entry.key, entry.value, entry.oldValue);
        }
        throw error;
      }
    },
  };
  for (const name of ["fetch", "setInterval", "requestAnimationFrame"]) w[name] = () => { throw new Error(`Unexpected ${name}`); };
  const evaluate = (code) => runInContext(code, dom.getInternalVMContext());
  evaluate(SOURCE["dom.js"]);
  evaluate(SOURCE["shared.js"] + "\nwindow.testLolData = LolData;");
  evaluate(SOURCE["i18n.js"] + "\nwindow.testI18n = I18N;");
  // The terminal design is fixed, so the preview background reads the terminal
  // --bg2 (#000000) like the real page; jsdom does not load the stylesheets.
  w.testLolData._bg2Rgb = [0, 0, 0];
  // The real settings preview of ui/main.js over a page state the cases set:
  // without an item table it is the sample branch plus the hotkey buttons.
  evaluate(`(function () {
    const $ = (id) => document.getElementById(id);
    let lastRecChampObj = null, activeMatchContext = null, ownedIds = [], lastGold = 0, recChampId = null, wasInGame = false;
    let buildsContext = {};
    const buildsDataContext = () => buildsContext;
    const liveBuildLabel = () => "";
    const replaceTokens = (template, values) => Object.entries(values).reduce((out, [key, value]) => out.replaceAll("{" + key + "}", String(value)), template);
    ${PREVIEW_SOURCE}
    window.__page = {
      set(patch) {
        if ("owned" in patch) ownedIds = patch.owned;
        if ("gold" in patch) lastGold = patch.gold;
        if ("match" in patch) activeMatchContext = patch.match;
        if ("builds" in patch) buildsContext = patch.builds;
        if ("recChampId" in patch) recChampId = patch.recChampId;
        // The champion of the running game: the live tab names it.
        if ("liveChampion" in patch) { wasInGame = patch.liveChampion != null; $("live-champ").textContent = patch.liveChampion ?? ""; }
      },
      updateGoldTarget,
      renderInline: renderOverlayInlinePreview,
      cycle: cycleSettingsPreview,
    };
    window.__renderInline = renderOverlayInlinePreview;
  })();`);
  evaluate(SOURCE["overlay-control.js"]);
  w.overlayControl = w.OverlayControl.create();
  w.overlayControl.accept({ enabled: true, revision: 0 });

  // The jungle controller is the real one over a scripted transport.
  const originalAdd = w.addEventListener;
  w.addEventListener = undefined; w.eval(SOURCE["jungle-tracker.js"]); w.addEventListener = originalAdd;
  let jungleDeliver = null, jungleNow = now;
  const jungleSaves = [];
  let jungleLoad = jungle.load ?? (async () => jungleSnapshot());
  let jungleSave = jungle.save ?? (async (config) => jungleSnapshot({ config, revision: jungleRevision + 1 }));
  let jungleRevision = 0;
  function jungleSnapshot(patch = {}) {
    const snapshot = {
      schemaVersion: 1, revision: 0, sessionKey: null, gameTime: null, status: "disabled", reason: null,
      config: { enabled: false, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 },
      observedAtUnixMs: 0, geometry: null, jungler: null, probability: null, sighting: null, ...patch,
    };
    jungleRevision = snapshot.revision;
    return snapshot;
  }
  const controller = w.JungleTracker.createController({
    subscribe: async (callback) => { jungleDeliver = callback; return () => { jungleDeliver = null; }; },
    load: () => jungleLoad(),
    save: async (config) => { jungleSaves.push(config); return jungleSave(config); },
    now: () => jungleNow, retryMs: 0,
  });
  w.jungleTracker = controller;

  const eventListeners = new Map();
  let listenerAdds = 0, listenerRemovals = 0;
  const ctx = {
    invoke(command, args) {
      calls.push({ command, args });
      if (overrideInvoke) {
        const result = overrideInvoke(command, args);
        if (result !== undefined) return result;
      }
      const defaults = {
        get_loadscreen_enabled: true, get_loadscreen_live_enabled: true, get_loadscreen_live_only_enabled: true,
        get_relic_timers_snapshot: relicSnapshot("off", 0),
      };
      if (command === "set_overlay_control") return Promise.resolve({ enabled: args.enabled, revision: w.overlayControl.get().revision + 1 });
      if (command === "set_relic_tracker_enabled") return Promise.resolve(relicSnapshot(args.enabled ? "waiting" : "off", 1));
      return Promise.resolve(defaults[command]);
    },
    async listen(event, callback) {
      listenerAdds++;
      const set = eventListeners.get(event) || new Set(); set.add(callback); eventListeners.set(event, set);
      return () => { listenerRemovals++; set.delete(callback); };
    },
    getInGame: () => inGame, getFullscreenHint: () => fullscreen,
    renderInlinePreview: () => { inlineCount++; w.__renderInline(); }, cycleSettingsPreview: (direction) => { cycles.push(direction); w.__page.cycle(direction); },
    log: (value) => logs.push(value), onControlStateChanged: () => { controlCount++; },
  };
  evaluate(SOURCE["overlay-cards.js"]);
  const cards = w.OverlayCards, host = doc.getElementById("overlay-cards-host");
  const env = {
    dom, w, doc, host, cards, ctx, store, calls, writes, logs, cycles, controller, jungleSaves,
    get flushCount() { return flushCount; },
    get inlineCount() { return inlineCount; }, get controlCount() { return controlCount; },
    get listenerAdds() { return listenerAdds; }, get listenerRemovals() { return listenerRemovals; },
    t: (key) => w.testI18n.t(key),
    setInvoke(fn) { overrideInvoke = fn; }, setFlush(fn) { flushImpl = fn; },
    setGame(value) { inGame = value; }, setFullscreen(value) { fullscreen = value; },
    setJungleNow(value) { jungleNow = value; },
    setNow(value) { clock.ms = value; },
    setJungleLoad(fn) { jungleLoad = fn; }, setJungleSave(fn) { jungleSave = fn; },
    jungleSnapshot,
    jungleEvent(snapshot) { jungleDeliver?.({ payload: snapshot }); },
    remote(key, value) { const old = store.get(key) ?? null; if (value === null) store.delete(key); else store.set(key, value); change(key, old, value); },
    emit(event, payload) { for (const callback of eventListeners.get(event) || []) callback({ payload }); },
    count: (command) => calls.filter((call) => call.command === command).length,
    change(id, checked) { const input = doc.getElementById(id); input.checked = checked; input.dispatchEvent(new w.Event("change", { bubbles: true })); },
    click: (id) => doc.getElementById(id).click(),
    mount() { cards.mount(host); },
    async bind() { const result = cards.bind(ctx); await tick(); return result; },
    setLang(code) { w.testI18n.setLang(code); },
    // The item table of the preview catalog, normalized by the real LolData.
    installItems() {
      const next = w.testLolData.normalizeItemData(structuredClone(ITEM_FIXTURE.dataDragon), structuredClone(ITEM_FIXTURE.evidence), ITEM_VERSION, "en_US");
      w.testLolData.items = next.items; w.testLolData.nameIndex = next.nameIndex;
      w.testLolData.version = ITEM_VERSION; w.testLolData.itemVersion = ITEM_VERSION;
    },
    runLoadingView() { evaluate(SOURCE["loading-view.js"]); },
    close() { w.dispatchEvent(new w.Event("pagehide")); w.close(); },
  };
  return env;
}

export function relicSnapshot(status, revision, patch = {}) {
  return {
    schemaVersion: 1, revision, sessionKey: null, status, reason: null, observedAtUnixMs: null,
    relics: [1, 2, 3, 4].map((i) => ({ id: `heal:${i}`, state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null })),
    ...patch,
  };
}

// A serializable image of the DOM below `root`: element names, attributes in
// name order with the live properties that do not reflect (checked, range and
// select values, details open), and text. Boolean attributes carry "".
const BOOLEAN = new Set(["hidden", "disabled", "checked", "open", "selected", "required", "readonly"]);
export function tree(node, opaque = () => false) {
  if (node.nodeType === 3) return node.data;
  const element = { t: node.localName };
  const attrs = {};
  for (const attr of [...node.attributes].sort((a, b) => (a.name < b.name ? -1 : 1))) attrs[attr.name] = BOOLEAN.has(attr.name) ? "" : attr.value;
  if (node.localName === "input") {
    if (node.type === "checkbox" || node.type === "radio") { if (node.checked) attrs.checked = ""; else delete attrs.checked; }
    else if (node.type === "range") attrs.value = node.value;
  }
  if (node.localName === "select") attrs.value = node.value;
  if (node.localName === "details") { if (node.open) attrs.open = ""; else delete attrs.open; }
  if (node.localName === "option") delete attrs.selected;
  const sorted = Object.fromEntries(Object.entries(attrs).sort(([a], [b]) => (a < b ? -1 : 1)));
  element.a = sorted;
  if (!opaque(node)) element.c = [...node.childNodes].map((child) => tree(child, opaque));
  return element;
}
