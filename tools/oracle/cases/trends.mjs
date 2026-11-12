// Golden cases for the `trends` module of companion-core (the context
// pipeline and data derivations behind ui/trends.js).
//
// trends.js is an IIFE that only publishes window.ChampionTrends — its
// normalizeContext/sameContext internals are closed over, and the module
// renders through DOM at load time (init()). Like cases/minimap.mjs this
// module therefore loads the real scripts into its own private sandbox,
// shaped exactly like the harness of ui/tests/trends.test.mjs (FakeElement,
// real shared.js normalizeContext/normalizeRole/modeLabel, a Chart stub that
// records configs). scripts stays empty so run.mjs's loadUi call is a no-op.
//
// Sequences are async (load() awaits invoke), so every case is pre-run once
// at import time (top-level await) and the dispatcher only looks the result
// up by id. The recorded data per case:
//   invokes      — the fetch_champion_trends args, in call order (the context
//                  contract: normalizeContext + sameContext dedup + the
//                  AUTO/UNKNOWN gates of load())
//   charts       — per recorded Chart config: labels, dataset data (nulls
//                  preserved), spanGaps, x title and the y-axis bounds
//   ranks        — rendered rank nodes: class (the rankTone contract) + text
//                  (the ordinal contract)
//   descriptions — the sr-only data lists: "<label>: <percent>[, #rank]"
// The Rust port recomputes every part from pure functions and compares.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(CASES_DIR, "..", "..", "..");

// ---- FakeElement (ported from ui/tests/trends.test.mjs) --------------------

class FakeElement {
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

function trendContract(position, tier) {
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

const DAILY_ARENA = {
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

const LOW_PICKRATE = {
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

const RANK_TONE = (rank) => ({
  ...trendContract("ADC", "emerald"),
  population: 44,
  metrics: { ...trendContract("ADC", "emerald").metrics, winRate: [{ version: "16.14", rate: 52, rank }, { version: "16.15", rate: 52, rank }] },
  gameLength: [],
});

// ---- harness (ported from ui/tests/trends.test.mjs) ------------------------

function makeHarness({ invokeImpl = null, storageSeed = {} } = {}) {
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

  const document = {
    documentElement: new FakeElement("html"),
    getElementById: (id) => elements.get(id) || null,
    querySelectorAll: (selector) => selector.startsWith("#champion-detail-tabs") ? tabs : [],
    querySelector: () => null,
    createElement: (tag) => new FakeElement(tag),
    createTextNode: (value) => ({ textContent: String(value) }),
  };
  const location = { hash: "" };
  const history = {
    replaceState(_state, _title, route) {
      location.hash = String(route).includes("#") ? String(route).slice(String(route).indexOf("#")) : "";
    },
  };
  const shared = vm.runInNewContext(readFileSync(join(ROOT, "ui", "shared.js"), "utf8") + "\nLolData", { I18N: { t: (key) => key }, window: {} });
  const sandbox = {
    console,
    Chart: class { constructor(_canvas, config) { chartConfigs.push(config); } destroy() {} },
    getComputedStyle: () => ({ getPropertyValue: () => "" }),
    document,
    history,
    location,
    URLSearchParams,
    setTimeout,
    clearTimeout,
    AppStorage: { getItem: (key) => storage.has(key) ? storage.get(key) : null, setItem: (key, value) => storage.set(key, String(value)) },
    I18N: { t: (key) => key },
    LolData: {
      champs: { 266: { name: "Aatrox", slug: "aatrox" } },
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
    switchTab: (name) => {},
    setRecPos: () => {},
    selectChampion: (id, name) => { elements.get("rec-champ").value = name; },
  };
  sandbox.providerDiagnosticText = vm.runInNewContext(
    readFileSync(join(ROOT, "ui", "dom.js"), "utf8") + "\nproviderDiagnosticText",
    { window: {}, document: {}, I18N: sandbox.I18N },
  );
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readFileSync(join(ROOT, "ui", "trends.js"), "utf8"), sandbox, { filename: "ui/trends.js" });
  return { api: sandbox.ChampionTrends, elements, invokes, chartConfigs };
}

const settle = async () => {
  await Promise.resolve();
  await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
};

// Walks the rendered tree for rank nodes and data descriptions.
function collect(root, out) {
  for (const child of root?.children || []) {
    if (typeof child.className === "string" && child.className.includes("trend-rank")) {
      out.ranks.push({ className: child.className, text: child.textContent });
    }
    if (typeof child.className === "string" && child.className.includes("trend-chart-data")) out.descriptions.push(child.textContent);
    collect(child, out);
  }
}

// One case run: drive setContext/open steps, then snapshot the data contract.
async function runCase(spec) {
  const pending = new Promise(() => {});
  const data = spec.data === undefined ? pending : spec.data;
  const harness = makeHarness({ invokeImpl: () => data, storageSeed: spec.storageSeed || {} });
  for (const step of spec.steps) {
    if (step.set) harness.api.setContext(step.set);
    if (step.open) harness.api.open();
    await settle();
  }
  await settle();
  const out = {
    invokes: harness.invokes.map((inv) => ({ command: inv.command, args: inv.args })),
    charts: harness.chartConfigs.map((config) => ({
      labels: config.data.labels,
      data: config.data.datasets[0].data,
      spanGaps: config.data.datasets[0].spanGaps,
      xTitle: config.options.scales.x.title.text,
      yMin: config.options.scales.y.min,
      yMax: config.options.scales.y.max,
    })),
    ranks: [],
    descriptions: [],
  };
  collect(harness.elements.get("champion-trends-content"), out);
  return out;
}

// Pre-run every case once at import; the dispatcher only looks results up.
const specs = [];
const results = new Map();

// ---- case table ------------------------------------------------------------

const AATROX_ADC = { championId: 266, position: "ADC", tier: "emerald" };

const caseSpecs = [
  // Context pipeline: normalizeContext gates and sameContext dedup.
  { id: "auto-waits-for-role", steps: [{ set: { championId: 266, position: "AUTO", tier: "emerald" } }, { open: true }] },
  { id: "adc-loads-once", steps: [{ set: { ...AATROX_ADC } }, { open: true }] },
  { id: "same-context-no-refetch", steps: [{ set: { ...AATROX_ADC } }, { open: true }, { set: { ...AATROX_ADC } }] },
  { id: "tier-change-reloads", steps: [{ set: { ...AATROX_ADC } }, { open: true }, { set: { championId: 266, position: "ADC", tier: "diamond" } }] },
  { id: "aram-own-mode", steps: [{ set: { championId: 266, position: "ARAM", tier: "diamond" } }, { open: true }] },
  { id: "region-change-reloads", steps: [{ set: { championId: 266, position: "ARAM", tier: "emerald", region: "EUW" } }, { open: true }, { set: { championId: 266, position: "ARAM", tier: "emerald", region: "KR" } }] },
  { id: "unknown-position-waits", steps: [{ set: { championId: 266, position: "UNKNOWN", tier: "emerald" } }, { open: true }] },
  { id: "unknown-champion-empty", steps: [{ set: { championId: 999, position: "ADC", tier: "emerald" } }, { open: true }] },
  { id: "stored-tier-fallback", steps: [{ set: { championId: 266, position: "ADC" } }, { open: true }] },
  { id: "stored-region-fallback", steps: [{ set: { championId: 266, position: "ADC", tier: "emerald" } }, { open: true }], storageSeed: { recRegion_v1: "KR" } },
  { id: "mayhem-own-mode", steps: [{ set: { championId: 266, position: "MAYHEM" } }, { open: true }] },
  // Data derivations behind the render: labels, null gaps, axes, rank tone.
  { id: "rift-series", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: trendContract("ADC", "emerald") },
  { id: "daily-arena-null-gaps", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], data: DAILY_ARENA },
  { id: "low-pickrate-axis", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], data: LOW_PICKRATE },
  { id: "rank-tone-good", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: RANK_TONE(10) },
  { id: "rank-tone-neutral", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: RANK_TONE(20) },
  { id: "rank-tone-bad", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: RANK_TONE(40) },
];

for (const spec of caseSpecs) {
  specs.push(spec);
  results.set(spec.id, await runCase(spec));
}

FixedDate.__trendsOracle = (id) => results.get(id);

const c = (id) => ({ id, fn: "Date.__trendsOracle", args: [id, specs.find((s) => s.id === id)] });

export default {
  module: "trends",
  scripts: [],
  cases: caseSpecs.map((spec) => c(spec.id)),
};
