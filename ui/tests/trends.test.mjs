import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import test from "node:test";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const trendsSource = readFileSync(join(root, "ui", "trends.js"), "utf8");
const sharedSource = readFileSync(join(root, "ui", "shared.js"), "utf8");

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
      toggle: (name, force) => {
        if (force) classes.add(name);
        else classes.delete(name);
      },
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

  appendChild(child) {
    this.children.push(child);
    return child;
  }

  append(...children) {
    this.children.push(...children);
  }

  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }

  getAttribute(name) {
    return this.attributes.get(name) ?? null;
  }

  removeAttribute(name) {
    this.attributes.delete(name);
  }

  addEventListener(name, listener) {
    this.listeners.set(name, listener);
  }

  click() {
    this.listeners.get("click")?.({ currentTarget: this });
  }

  scrollIntoView() {
    this.scrollIntoViewCalls = (this.scrollIntoViewCalls || 0) + 1;
  }

  getContext() {
    return {};
  }
}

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
      winRate: 52,
      pickRate: 7,
      banRate: 2,
      rankDelta: { winRate: -2, pickRate: 1, banRate: 0 },
    },
    metrics: {
      winRate: series(52),
      pickRate: series(7),
      banRate: series(2),
    },
    gameLength: [0, 25, 30, 35, 40].map((gameLength, index) => ({
      game_length: gameLength,
      rate: 49 + index,
      average: 50,
      rank: 20 - index,
    })),
  };
}

function makeHarness({ hash = "", invokeImpl = null } = {}) {
  const elements = new Map();
  for (const id of ["champion-trends-content", "champion-trends-panel", "champion-build-panel", "champion-overview-panel", "tab-recs", "rec-champ", "rec-runes", "rec-content", "sec-runes", "sec-matchups"]) {
    elements.set(id, new FakeElement("div", id));
  }
  elements.get("champion-trends-panel").hidden = true;
  elements.get("champion-overview-panel").hidden = true;

  // aria-controls wie im echten Markup: der Shortcut scrollt zu genau diesem Anker.
  const anchors = { runes: "sec-runes", build: "champion-build-panel", matchups: "sec-matchups", trends: "champion-trends-panel" };
  const tabs = ["overview", "runes", "build", "matchups", "trends"].map((view) => {
    const tab = new FakeElement("button", `champion-view-${view}`);
    tab.dataset.championView = view;
    if (anchors[view]) tab.setAttribute("aria-controls", anchors[view]);
    return tab;
  });
  const chartConfigs = [];
  const invokes = [];
  const tabSwitches = [];
  const roleChanges = [];
  const championChanges = [];
  const windowListeners = new Map();

  const document = {
    documentElement: new FakeElement("html"),
    getElementById: (id) => elements.get(id) || null,
    querySelectorAll: (selector) => selector.startsWith("#champion-detail-tabs") ? tabs : [],
    querySelector: (selector) => selector === ".pos-tab.active" ? null : null,
    createElement: (tag) => new FakeElement(tag),
    createTextNode: (value) => ({ textContent: String(value) }),
  };
  const location = { hash };
  const history = {
    replaceState(_state, _title, route) {
      location.hash = String(route).includes("#") ? String(route).slice(String(route).indexOf("#")) : "";
    },
  };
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
    AppStorage: { getItem: (key) => key === "recTier_v1" ? "emerald" : null },
    I18N: { t: (key) => key },
    LolData: {
      champs: { 266: { name: "Aatrox", slug: "aatrox" } },
      normalize: (value) => String(value).toLowerCase(),
      loadMeta: async () => {},
      champIconUrl: (id) => `champion-${id}.png`,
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
    switchTab: (name) => tabSwitches.push(name),
    setRecPos: (position, reload) => roleChanges.push([position, reload]),
    selectChampion: (id, name) => {
      championChanges.push([id, name]);
      elements.get("rec-champ").value = name;
    },
  };
  const shared = vm.runInNewContext(sharedSource + "\nLolData", { I18N: sandbox.I18N, window: {} });
  Object.assign(sandbox.LolData, { normalizeRole: shared.normalizeRole, normalizeContext: shared.normalizeContext, modeLabel: shared.modeLabel });
  sandbox.window = sandbox;
  sandbox.providerDiagnosticText = vm.runInNewContext(
    readFileSync(join(root, "ui", "dom.js"), "utf8") + "\nproviderDiagnosticText",
    { window: {}, document: {}, I18N: sandbox.I18N }
  );
  vm.createContext(sandbox);
  vm.runInContext(trendsSource, sandbox);
  return {
    api: sandbox.ChampionTrends,
    elements,
    tabs,
    invokes,
    location,
    tabSwitches,
    roleChanges,
    championChanges,
    chartConfigs,
  };
}

const settle = async () => {
  await Promise.resolve();
  await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
};

test("AUTO waits for a resolved role and equal context does not refetch", async () => {
  const harness = makeHarness();
  harness.api.setContext({ championId: 266, position: "AUTO", tier: "emerald" });
  harness.api.open();
  assert.equal(harness.invokes.length, 0);
  assert.match(harness.elements.get("champion-trends-content").textContent, /trends\.notRanked/);

  harness.api.setContext({ championId: 266, position: "ADC", tier: "emerald" });
  await settle();
  assert.equal(harness.invokes.length, 1);
  assert.deepEqual(JSON.parse(JSON.stringify(harness.invokes[0])), {
    command: "fetch_champion_trends",
    args: { championId: 266, slug: "aatrox", position: "ADC", tier: "emerald", region: "GLOBAL" },
  });
  const rendered = harness.elements.get("champion-trends-content");
  assert.equal(rendered.children.filter((child) => child.className === "trend-chart-card").length, 4);
  for (const label of ["16.14", "16.15", "0-25", "25-30", "30-35", "35-40", "40+"]) {
    assert.match(rendered.textContent, new RegExp(label.replace(/[+]/g, "\\+")));
  }
  assert.match(rendered.textContent, /#10/);

  harness.api.setContext({ championId: 266, position: "ADC", tier: "emerald" });
  await settle();
  assert.equal(harness.invokes.length, 1, "identischer Recommendation-Callback darf nicht doppelt laden");

  harness.api.setContext({ championId: 266, position: "ADC", tier: "diamond" });
  await settle();
  assert.equal(harness.invokes.length, 2, "Rangwechsel lädt genau einmal");
  assert.equal(harness.invokes[1].args.tier, "diamond");

  harness.api.setContext({ championId: 266, position: "ARAM", tier: "diamond" });
  await settle();
  assert.equal(harness.invokes.length, 3, "ARAM requests its own public mode series");
  assert.equal(harness.invokes[2].args.position, "ARAM");
});

test("an unsupported context invalidates an older in-flight response", async () => {
  let resolveRequest;
  const pending = new Promise((resolve) => { resolveRequest = resolve; });
  const harness = makeHarness({ invokeImpl: () => pending });
  harness.api.setContext({ championId: 266, position: "TOP", tier: "emerald" });
  harness.api.open();
  assert.equal(harness.invokes.length, 1);
  assert.match(harness.elements.get("champion-trends-content").textContent, /trends\.loading/);

  harness.api.setContext({ championId: 266, position: "UNKNOWN", tier: "emerald" });
  resolveRequest(trendContract("TOP", "emerald"));
  await settle();

  assert.match(harness.elements.get("champion-trends-content").textContent, /trends\.notRanked/);
  assert.doesNotMatch(harness.elements.get("champion-trends-content").textContent, /Aatrox champions\.view\.trends/);
});

test("provider errors expose an accessible retry without hiding Build navigation", async () => {
  let fail = true;
  const harness = makeHarness({
    invokeImpl: (_command, args) => {
      if (fail) throw new Error("OP.GG offline 503");
      return trendContract(args.position, args.tier);
    },
  });
  harness.api.setContext({ championId: 266, position: "TOP", tier: "emerald" });
  harness.api.open();
  await settle();

  const state = harness.elements.get("champion-trends-content").children[0];
  assert.match(state.children[0].textContent, /trends\.failed/);
  assert.doesNotMatch(state.children[0].textContent, /offline 503|op\.?gg/i);
  const details = state.children.find((child) => child.tagName === "DETAILS");
  assert.ok(details && !details.open, "raw failure must be in a closed disclosure");
  assert.match(details.textContent, /OP\.GG offline 503/);
  assert.equal(state.getAttribute("role"), "status");
  const retry = state.children.find((child) => child.className === "btn trends-retry");
  assert.ok(retry, "Retry-Button fehlt");

  fail = false;
  retry.click();
  await settle();
  assert.equal(harness.invokes.length, 2);
  assert.equal(harness.elements.get("champion-build-panel").hidden, true);
});

test("hash deep link restores Champions, champion, role, tier and Trends", async () => {
  const harness = makeHarness({
    hash: "#/champions/266/trends/adc?region=global&tier=diamond",
  });
  await settle();

  assert.deepEqual(harness.tabSwitches, ["recs"]);
  assert.deepEqual(harness.roleChanges, [["ADC", false]]);
  assert.deepEqual(harness.championChanges, [[266, "Aatrox"]]);
  assert.equal(harness.invokes.length, 1);
  assert.equal(harness.invokes[0].args.tier, "diamond");
  assert.equal(harness.elements.get("champion-trends-panel").hidden, false);
});

test("Runes and Counters navigation stays keyboard-native and marks the real destination", () => {
  const harness = makeHarness();
  harness.tabs.find((tab) => tab.dataset.championView === "runes").click();
  assert.equal(harness.tabs.find((tab) => tab.dataset.championView === "runes").getAttribute("aria-current"), "page");
  assert.equal(harness.elements.get("champion-build-panel").hidden, false);
  assert.equal(harness.elements.get("champion-trends-panel").hidden, true);

  harness.tabs.find((tab) => tab.dataset.championView === "matchups").click();
  assert.equal(harness.tabs.find((tab) => tab.dataset.championView === "matchups").getAttribute("aria-current"), "page");
});


test("daily Arena series preserves null gaps and never invents ranks", async () => {
  const harness = makeHarness({ invokeImpl: () => ({
    status: "available", mode: "ARENA", championId: 266, patch: "16.19", seriesKind: "daily",
    context: { tier: "all", region: "GLOBAL" },
    metrics: { winRate: [{ version: "2026-09-21", rate: 51, rank: null }, { version: "2026-09-22", rate: null, rank: null }, { version: "2026-09-23", rate: 0, rank: null }], pickRate: [], banRate: [] }, gameLength: [],
  }) });
  harness.api.setContext({ championId: 266, position: "ARENA" }); harness.api.open(); await settle();
  assert.equal(harness.chartConfigs.length, 1);
  const config = harness.chartConfigs[0];
  assert.deepEqual(Array.from(config.data.datasets[0].data), [51, null, 0]);
  assert.equal(config.data.datasets[0].spanGaps, false);
  assert.equal(config.options.scales.x.title.text, "trends.date");
  const rendered = harness.elements.get("champion-trends-content").textContent;
  assert.match(rendered, /trends.daily/); assert.doesNotMatch(rendered, /#0|0th|null/);
  assert.match(rendered, /2026-09-22: —/); assert.match(rendered, /2026-09-23: 0.00%/);
});

test("low pick-rate series uses readable data-scaled axis without negative rates", async () => {
  const harness = makeHarness({ invokeImpl: () => ({
    status: "available", mode: "ARENA", championId: 266, patch: "16.19", seriesKind: "daily",
    context: { tier: "all", region: "GLOBAL" },
    metrics: { winRate: [], pickRate: [
      { version: "2026-09-21", rate: 1.1 }, { version: "2026-09-22", rate: 1.3 },
      { version: "2026-09-23", rate: 1.2 },
    ], banRate: [] }, gameLength: [],
  }) });
  harness.api.setContext({ championId: 266, position: "ARENA" }); harness.api.open(); await settle();
  const scale = harness.chartConfigs[0].options.scales.y;
  assert.equal(scale.min, 0);
  assert.ok(scale.max >= 1.3 && scale.max < 10, `axis should resolve small changes, got ${scale.max}`);
});

test("mode unavailability is not a network error and leaves build navigation usable", async () => {
  const harness = makeHarness({ invokeImpl: () => ({ status: "unavailable", mode: "MAYHEM", reason: "mode-trends-unavailable" }) });
  harness.api.setContext({ championId: 266, position: "MAYHEM" }); harness.api.open(); await settle();
  const state = harness.elements.get("champion-trends-content").children[0];
  assert.equal(state.className, "trends-state unavailable");
  assert.equal(state.getAttribute("role"), "status");
  assert.equal(state.children.some(child => child.tagName === "BUTTON"), false);
  harness.tabs.find(tab => tab.dataset.championView === "build").click();
  assert.equal(harness.elements.get("champion-build-panel").hidden, false);
});

test("wrong champion response cannot become visible trend data", async () => {
  const harness = makeHarness({ invokeImpl: () => ({ ...trendContract("ARAM", "all"), championId: 2 }) });
  harness.api.setContext({ championId: 266, position: "ARAM" }); harness.api.open(); await settle();
  assert.equal(harness.invokes[0].args.championId, 266);
  assert.equal(harness.chartConfigs.length, 0);
  assert.match(harness.elements.get("champion-trends-content").textContent, /trends.failed/);
});

test("region change invalidates older results and foreign-mode data is rejected", async () => {
  const resolvers = [];
  const harness = makeHarness({ invokeImpl: () => new Promise(resolve => resolvers.push(resolve)) });
  harness.api.setContext({ championId: 266, position: "ARAM", region: "EUW" }); harness.api.open();
  harness.api.setContext({ championId: 266, position: "ARAM", region: "KR" });
  assert.equal(harness.invokes.length, 2);
  assert.equal(harness.invokes[1].args.region, "KR");
  resolvers[1]({ ...trendContract("ARAM", "all"), championId: 266 }); await settle();
  const current = harness.elements.get("champion-trends-content").textContent;
  resolvers[0](trendContract("TOP", "all")); await settle();
  assert.equal(harness.elements.get("champion-trends-content").textContent, current);
  harness.api.setContext({ championId: 266, position: "ARENA", region: "GLOBAL" });
  resolvers[2](trendContract("TOP", "all")); await settle();
  assert.match(harness.elements.get("champion-trends-content").textContent, /trends.failed/);
});

test("Build/Runes/Matchups sind Scroll-Shortcuts der durchgehenden Seite (kein View-Gate)", () => {
  const harness = makeHarness();
  const clickView = (view) => harness.tabs.find((tab) => tab.dataset.championView === view).click();
  const scrolls = (id) => harness.elements.get(id).scrollIntoViewCalls || 0;

  // Continuous Scroll (Build 201-Reparatur): jeder Klick scrollt NUR zum
  // Anker; das Build-Panel bleibt sichtbar und rec-content wird nicht
  // mehr über ein dataset-Attribut gefiltert.
  clickView("build");
  assert.equal(scrolls("champion-build-panel"), 1);
  clickView("runes");
  assert.equal(scrolls("sec-runes"), 1);
  clickView("matchups");
  assert.equal(scrolls("sec-matchups"), 1);

  assert.equal(harness.elements.get("champion-build-panel").hidden, false);
  assert.equal(harness.elements.get("champion-trends-panel").hidden, true);
  assert.equal("champView" in harness.elements.get("rec-content").dataset, false);

  // Trends bleibt die einzige exklusive Ansicht: nur das Build-Panel wird
  // getauscht, kein weiterer Scroll auf die Anker.
  clickView("trends");
  assert.equal(harness.elements.get("champion-build-panel").hidden, true);
  assert.equal(harness.elements.get("champion-trends-panel").hidden, false);
  assert.equal("champView" in harness.elements.get("rec-content").dataset, false);
  assert.equal(scrolls("champion-build-panel"), 1);

  // Zurück zu Build stellt die Continuous-Seite wieder her.
  clickView("build");
  assert.equal(harness.elements.get("champion-build-panel").hidden, false);
  assert.equal(harness.elements.get("champion-trends-panel").hidden, true);
  assert.equal(scrolls("champion-build-panel"), 2);
});
