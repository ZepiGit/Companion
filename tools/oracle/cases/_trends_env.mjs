// Shared environment of the trends oracle modules: the harness of
// ui/tests/trends.test.mjs (FakeElement, the real shared.js rules, a Chart stub
// that records its configs) around the real ui/trends.js. Kept in one file so
// the context oracle (trends.mjs) and the view oracle (trends_view.mjs) run the
// same harness. Files starting with "_" are helpers and not case modules.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(CASES_DIR, "..", "..", "..");

// ---- FakeElement (ported from ui/tests/trends.test.mjs) --------------------

export class FakeElement {
  constructor(tag = "div", id = "") {
    this.tagName = tag.toUpperCase();
    this.id = id;
    this.hidden = false;
    this.dataset = {};
    this.attributes = new Map();
    this.children = [];
    this.listeners = new Map();
    this.value = "";
    this._text = "";
    const classes = new Set();
    this.classList = {
      toggle: (name, force) => { if (force) classes.add(name); else classes.delete(name); },
      add: (name) => classes.add(name),
      remove: (name) => classes.delete(name),
      contains: (name) => classes.has(name),
    };
  }
  set textContent(value) {
    this._text = String(value ?? "");
    this.children = [];
  }
  get textContent() {
    return this._text + this.children.map((child) => child?.textContent ?? String(child ?? "")).join("");
  }
  appendChild(child) { this.children.push(child); return child; }
  append(...children) { this.children.push(...children); }
  setAttribute(name, value) { this.attributes.set(name, String(value)); }
  getAttribute(name) { return this.attributes.get(name) ?? null; }
  removeAttribute(name) { this.attributes.delete(name); }
  addEventListener(name, listener) { this.listeners.set(name, listener); }
  click() { this.listeners.get("click")?.({ currentTarget: this }); }
  scrollIntoView() { this.scrollIntoViewCalls = (this.scrollIntoViewCalls || 0) + 1; }
  getContext() { return {}; }
}

// ---- provider contract (ported from ui/tests/trends.test.mjs) --------------

export function trendContract(position, tier) {
  const series = (base) => [
    { version: "16.14", rate: base - 0.2, rank: 12 },
    { version: "16.15", rate: base, rank: 10 },
  ];
  return {
    source: "op.gg",
    mode: ["ARAM", "MAYHEM", "ARENA"].includes(position) ? position : "RIFT",
    patch: "16.15",
    position,
    tier,
    region: "GLOBAL",
    population: 44,
    summary: {
      winRate: 52, pickRate: 7, banRate: 2,
      rankDelta: { winRate: -2, pickRate: 1, banRate: 0 },
    },
    metrics: { winRate: series(52), pickRate: series(7), banRate: series(2) },
    gameLength: [0, 25, 30, 35, 40].map((gameLength, index) => ({
      game_length: gameLength, rate: 49 + index, average: 50, rank: 20 - index,
    })),
  };
}

export const DAILY_ARENA = {
  status: "available", mode: "ARENA", championId: 266, patch: "16.19", seriesKind: "daily",
  context: { tier: "all", region: "GLOBAL" },
  metrics: {
    winRate: [
      { version: "2026-09-21", rate: 51, rank: null },
      { version: "2026-09-22", rate: null, rank: null },
      { version: "2026-09-23", rate: 0, rank: null },
    ],
    pickRate: [], banRate: [],
  },
  gameLength: [],
};

export const LOW_PICKRATE = {
  status: "available", mode: "ARENA", championId: 266, patch: "16.19", seriesKind: "daily",
  context: { tier: "all", region: "GLOBAL" },
  metrics: {
    winRate: [],
    pickRate: [
      { version: "2026-09-21", rate: 1.1 },
      { version: "2026-09-22", rate: 1.3 },
      { version: "2026-09-23", rate: 1.2 },
    ],
    banRate: [],
  },
  gameLength: [],
};

export const RANK_TONE = (rank) => ({
  ...trendContract("ADC", "emerald"),
  population: 44,
  metrics: { ...trendContract("ADC", "emerald").metrics, winRate: [{ version: "16.14", rate: 52, rank }, { version: "16.15", rate: 52, rank }] },
  gameLength: [],
});

// ---- the champion page around the view (a slice of ui/main.js) -------------
//
// The functions of ui/main.js a trends link hands over to, cut out of the real
// file at run time: `restoreRoute` calls `setRecPos(role, false)` and
// `selectChampion(id, name)`, and those replace the view's context from the
// stored rank and region (`syncChampionTrends`, `ChampionTrends.setContext`)
// before the view opens. Their collaborators that do not touch the view are
// no-ops; `loadRecommendations` is its synchronous prefix (the champion it
// loads, the emptied recommendation), which is what the context reads.
const MAIN_SLICE = ["recTier", "recRegion", "trendsPositionFor", "syncChampionTrends", "setRecPos", "selectChampion"];

// The source of a top-level `function name(…) { … }` of `source`: the
// parameter list and the body are matched bracket by bracket, strings and
// line comments skipped.
export function functionSource(source, name) {
  const start = source.search(new RegExp(`^function ${name}\\(`, "m"));
  if (start < 0) throw new Error(`ui/main.js has no function ${name}`);
  let index = source.indexOf("(", start);
  const skip = (open, close) => {
    let depth = 0;
    for (; index < source.length; index++) {
      const char = source[index];
      if (char === '"' || char === "'" || char === "`") {
        for (index++; source[index] !== char; index++) if (source[index] === "\\") index++;
      } else if (char === "/" && source[index + 1] === "/") {
        index = source.indexOf("\n", index);
      } else if (char === open) depth++;
      else if (char === close && --depth === 0) return;
    }
    throw new Error(`unbalanced ${open}${close} in ${name}`);
  };
  skip("(", ")");
  index = source.indexOf("{", index);
  skip("{", "}");
  return source.slice(start, index + 1);
}

function installMainSlice(sandbox, elements, shown, recLoads) {
  const main = readFileSync(join(ROOT, "ui", "main.js"), "utf8");
  Object.assign(sandbox, {
    recPos: "AUTO",
    recChampId: shown ? shown.id : null,
    lastRec: null,
    lastRecChampObj: null,
    activeMatchContext: null,
    uiScope: null,
    loadRecommendations(championId) {
      recLoads.push(championId);
      sandbox.recChampId = championId;
      sandbox.lastRec = null;
      sandbox.lastRecChampObj = null;
    },
    updateBanner() {},
    enableChampScope() {},
    renderManager() {},
    saveLastChamp() {},
    refreshQuickPick() {},
    updateRecChampionHead() {},
  });
  sandbox.LolData.setCurrentChamp = () => {};
  if (shown) elements.get("rec-champ").value = shown.name;
  vm.runInContext(MAIN_SLICE.map((name) => functionSource(main, name)).join("\n"), sandbox, { filename: "ui/main.js (slice)" });
}

// ---- harness (ported from ui/tests/trends.test.mjs) ------------------------

// `outer`: run the champion page's real hand-off functions (see above) instead
// of recording stubs; `outer.shown` is the champion the page shows already.
export function makeHarness({ invokeImpl = null, storageSeed = {}, hash = "", outer = null } = {}) {
  const storage = new Map(Object.entries(storageSeed));
  const elements = new Map();
  for (const id of ["champion-trends-content", "champion-trends-panel", "champion-build-panel", "champion-overview-panel", "tab-recs", "rec-champ", "rec-runes", "rec-content", "sec-runes", "sec-matchups"]) {
    elements.set(id, new FakeElement("div", id));
  }
  elements.get("champion-trends-panel").hidden = true;
  elements.get("champion-overview-panel").hidden = true;

  const anchors = { runes: "sec-runes", build: "champion-build-panel", matchups: "sec-matchups", trends: "champion-trends-panel" };
  const tabs = ["overview", "runes", "build", "matchups", "trends"].map((view) => {
    const tab = new FakeElement("button", `champion-view-${view}`);
    tab.dataset.championView = view;
    if (anchors[view]) tab.setAttribute("aria-controls", anchors[view]);
    return tab;
  });
  const chartConfigs = [];
  const invokes = [];
  const windowListeners = new Map();
  const tabSwitches = [];
  const roleChanges = [];
  const championChanges = [];
  let destroyed = 0;

  const document = {
    documentElement: new FakeElement("html"),
    getElementById: (id) => elements.get(id) || null,
    querySelectorAll: (selector) => selector.startsWith("#champion-detail-tabs") ? tabs : [],
    querySelector: () => null,
    createElement: (tag) => new FakeElement(tag),
    createTextNode: (value) => ({ textContent: String(value) }),
  };
  const location = { hash };
  const history = {
    replaceState(_state, _title, route) {
      location.hash = String(route).includes("#") ? String(route).slice(String(route).indexOf("#")) : "";
    },
  };
  const shared = vm.runInNewContext(readFileSync(join(ROOT, "ui", "shared.js"), "utf8") + "\nLolData", { I18N: { t: (key) => key }, window: {} });
  const sandbox = {
    console,
    Chart: class { constructor(_canvas, config) { chartConfigs.push(config); } destroy() { destroyed += 1; } },
    getComputedStyle: () => ({ getPropertyValue: () => "" }),
    document,
    history,
    location,
    URLSearchParams,
    setTimeout,
    clearTimeout,
    AppStorage: { getItem: (key) => storage.has(key) ? storage.get(key) : null, setItem: (key, value) => storage.set(key, String(value)) },
    // The dictionary is the key itself; another language marks the key with
    // its code, so a text read after a language switch shows when it was read.
    I18N: { lang: "en", t(key) { return this.lang === "en" ? key : `${this.lang}:${key}`; } },
    LolData: {
      champs: { 103: { name: "Ahri", slug: "ahri" }, 266: { name: "Aatrox", slug: "aatrox" } },
      normalize: (value) => String(value).toLowerCase(),
      loadMeta: async () => {},
      champIconUrl: (id) => `champion-${id}.png`,
      normalizeRole: shared.normalizeRole,
      normalizeContext: shared.normalizeContext,
      modeLabel: shared.modeLabel,
    },
    $: (id) => elements.get(id) || null,
    el(tag, cls, value) {
      const element = new FakeElement(tag);
      element.className = cls;
      if (value != null) element.textContent = value;
      return element;
    },
    imgEl(url, cls, title) {
      const image = new FakeElement("img");
      image.src = url;
      image.className = cls;
      image.alt = title;
      return image;
    },
    invoke: async (command, args) => {
      invokes.push({ command, args });
      if (invokeImpl) return invokeImpl(command, args);
      return trendContract(args.position, args.tier);
    },
    matchMedia: () => ({ matches: true }),
    addEventListener: (name, listener) => windowListeners.set(name, listener),
    switchTab: (name) => { tabSwitches.push(name); },
    setRecPos: (position, reload) => { roleChanges.push([position, reload]); },
    selectChampion: (id, name) => { championChanges.push([id, name]); elements.get("rec-champ").value = name; },
  };
  sandbox.providerDiagnosticText = vm.runInNewContext(
    readFileSync(join(ROOT, "ui", "dom.js"), "utf8") + "\nproviderDiagnosticText",
    { window: {}, document: {}, I18N: sandbox.I18N },
  );
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  const recLoads = [];
  if (outer) {
    installMainSlice(sandbox, elements, outer.shown || null, recLoads);
    // The real hand-offs, recorded on the way in.
    const { setRecPos, selectChampion } = sandbox;
    sandbox.setRecPos = (position, reload) => { roleChanges.push([position, reload]); return setRecPos(position, reload); };
    sandbox.selectChampion = (id, name, options) => { championChanges.push([id, name]); return selectChampion(id, name, options); };
  }
  vm.runInContext(readFileSync(join(ROOT, "ui", "trends.js"), "utf8"), sandbox, { filename: "ui/trends.js" });
  return {
    api: sandbox.ChampionTrends, elements, invokes, chartConfigs, tabs, location, windowListeners,
    tabSwitches, roleChanges, championChanges, recLoads, destroyed: () => destroyed,
    setLang: (lang) => { sandbox.I18N.lang = lang; },
  };
}

export const settle = async () => {
  await Promise.resolve();
  await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
};

