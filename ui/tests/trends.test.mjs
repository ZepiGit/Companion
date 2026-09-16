import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import test from "node:test";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const trendsSource = readFileSync(join(root, "ui", "trends.js"), "utf8");
const html = readFileSync(join(root, "ui", "index.html"), "utf8");
const mainSource = readFileSync(join(root, "ui", "main.js"), "utf8");
const storageSource = readFileSync(join(root, "ui", "storage.js"), "utf8");
const rustMain = readFileSync(join(root, "src-tauri", "src", "main.rs"), "utf8");
const css = readFileSync(join(root, "ui", "style.css"), "utf8");
const i18nSource = readFileSync(join(root, "ui", "i18n.js"), "utf8");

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
  };
}

const settle = async () => {
  await Promise.resolve();
  await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
};

test("Trends command, loader and nested navigation are registered", () => {
  assert.match(rustMain, /recommendations::fetch_champion_trends/);
  assert.match(storageSource, /"main\.js",\s*"trends\.js"/);
  // Redesign-Referenz: Tier-Liste links persistent, Detail-Navigation rechts.
  assert.match(html, /class="champs-split"[\s\S]*class="champs-left[\s\S]*id="champion-overview-panel"[\s\S]*class="champs-right"/);
  assert.match(html, /id="champion-detail-tabs"[\s\S]*data-champion-view="build"[\s\S]*data-champion-view="runes"[\s\S]*data-champion-view="matchups"[\s\S]*data-champion-view="trends"/);
  assert.doesNotMatch(html, /data-champion-view="overview"/);
  assert.match(html, /id="champion-overview-panel"[^>]*role="region"/);
  assert.match(html, /id="champion-trends-panel"[^>]*role="region"[^>]*aria-busy="false"/);
  assert.doesNotMatch(html, /id="champion-detail-tabs"[^>]*role="tablist"/);
});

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
    args: { slug: "aatrox", position: "ADC", tier: "emerald", region: "GLOBAL" },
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
  assert.equal(harness.invokes.length, 2, "ARAM ist explizit unsupported und ruft den Provider nicht auf");
  assert.match(harness.elements.get("champion-trends-content").textContent, /trends\.notRanked/);
});

test("an unsupported context invalidates an older in-flight response", async () => {
  let resolveRequest;
  const pending = new Promise((resolve) => { resolveRequest = resolve; });
  const harness = makeHarness({ invokeImpl: () => pending });
  harness.api.setContext({ championId: 266, position: "TOP", tier: "emerald" });
  harness.api.open();
  assert.equal(harness.invokes.length, 1);
  assert.match(harness.elements.get("champion-trends-content").textContent, /trends\.loading/);

  harness.api.setContext({ championId: 266, position: "ARENA", tier: "emerald" });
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
  assert.match(state.textContent, /trends\.failed.*offline 503/);
  assert.doesNotMatch(state.textContent, /op\.?gg/i);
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

test("provider HTML cannot bypass the normalized invoke/textContent boundary", () => {
  assert.match(trendsSource, /invoke\("fetch_champion_trends"/);
  assert.doesNotMatch(trendsSource, /\bfetch\s*\(/);
  assert.doesNotMatch(trendsSource, /innerHTML|outerHTML|insertAdjacentHTML|DOMParser/);
  assert.match(mainSource, /syncChampionTrends\(\);[\s\S]*loadRecommendations\(recChampId\)/);
  assert.match(trendsSource, /sameContext\(context, normalized\)/);
  assert.match(trendsSource, /meta\.data\.forEach\([\s\S]*ordinal\(rank\)/);
  assert.match(trendsSource, /aria-describedby/);
  assert.match(trendsSource, /setLineDash\(\[4, 4\]\)/);
  assert.match(trendsSource, /getPixelForValue\(50\)/);
  assert.match(trendsSource, /summary\?\.rankDelta/);
  assert.match(css, /\.champion-inner-tabs \.inner-tab\s*\{[^}]*min-height:\s*32px/s);
  assert.match(css, /\.sr-only\s*\{/);
  assert.doesNotMatch(css, /var\(--success\)/);
  assert.match(i18nSource, /"trends\.autoContext"[^\n]*\{tier\}/);
});
