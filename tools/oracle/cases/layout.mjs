// Golden cases for the `layout` module of companion-core (the pure side of
// the dashboard customize: order from liveLayout_v1, hidden widgets from
// liveHidden_v1; source ui/main.js around :3563-4017).
//
// The customize block of main.js is isolated with the same regex anchor as
// ui/tests/customize.test.mjs ("const LAYOUT_KEY ..." up to the tier-list
// comment) and run in a private sandbox with the fake-DOM harness of that
// test (makeNode). Everything is synchronous, so the dispatcher interprets a
// case spec directly — no import-time pre-run. Two op kinds:
//   { op: "sanitize", candidate, cards } — sanitizeLiveOrder(candidate,
//       cards.map(id => { dataset: { reorder: id } })), the storage contract
//       of a saved order
//   { op: "scenario", steps: [...] }     — the real entry points on the
//       harness: setup, customize (edit mode), removeCard/addBack (the drawer
//       cycle), drag (pointer events), moveUpLast (keyboard reorder), apply
//       (applyLayoutOrder with an explicit order), reset; every step appends
//       a snapshot { order, hidden, storage } of the resulting data contract
// The DOM assertions of customize.test.mjs stay with the render tickets; the
// golden pins the persisted and applied data.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const MAIN_SOURCE = readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "main.js"), "utf8");

// The tier-list comment is the stable block anchor (ui/tests/customize.test.mjs).
const layoutSource = MAIN_SOURCE.match(
  /const LAYOUT_KEY = "liveLayout_v1";[\s\S]*?\n\}\r?\n\r?\n\/\/ ---- Echte Champion-Tier-Listen/,
)?.[0].replace(/\r?\n\/\/ ---- Echte Champion-Tier-Listen[\s\S]*$/, "");

if (!layoutSource) throw new Error("Customize-Quellblock konnte nicht isoliert werden");

// ---- fake DOM (ported from ui/tests/customize.test.mjs) --------------------

function makeClassList(initial = []) {
  const values = new Set(initial);
  return {
    add: (...names) => names.forEach((name) => values.add(name)),
    remove: (...names) => names.forEach((name) => values.delete(name)),
    contains: (name) => values.has(name),
    toggle(name) {
      if (values.has(name)) { values.delete(name); return false; }
      values.add(name);
      return true;
    },
  };
}

function makeNode(document, tag = "div", className = "") {
  const node = {
    tagName: String(tag).toUpperCase(),
    className,
    classList: makeClassList(className ? className.split(/\s+/) : []),
    dataset: {},
    children: [],
    parentNode: null,
    hidden: false,
    disabled: false,
    title: "",
    textContent: "",
    innerText: "",
    onclick: null,
    onkeydown: null,
    listeners: {},
    attributes: {},
    rect: { left: 0, top: 0, width: 100, height: 80 },
    appendChild(child) {
      if (child.parentNode) child.parentNode.removeChild(child);
      node.children.push(child);
      child.parentNode = node;
      return child;
    },
    append(...children) {
      for (const child of children) node.appendChild(child);
    },
    insertBefore(child, reference) {
      if (child.parentNode) child.parentNode.removeChild(child);
      const index = reference ? node.children.indexOf(reference) : -1;
      if (index < 0) node.children.push(child);
      else node.children.splice(index, 0, child);
      child.parentNode = node;
      return child;
    },
    removeChild(child) {
      const index = node.children.indexOf(child);
      if (index >= 0) node.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
    remove() {
      node.parentNode?.removeChild(node);
    },
    addEventListener(type, handler) {
      (node.listeners[type] ||= []).push(handler);
    },
    dispatch(type, event = {}) {
      for (const handler of node.listeners[type] || []) handler(event);
    },
    focus() {
      document.activeElement = node;
    },
    setPointerCapture() {},
    releasePointerCapture() {},
    setAttribute(name, value) {
      node.attributes[name] = String(value);
    },
    getAttribute(name) {
      return name in node.attributes ? node.attributes[name] : null;
    },
    removeAttribute(name) {
      delete node.attributes[name];
    },
    getBoundingClientRect() {
      return node.rect;
    },
    querySelector(selector) {
      if (selector === "h2" || selector === "h3") {
        return node.children.find((child) => child.tagName === selector.toUpperCase()) || null;
      }
      const cls = selector.startsWith(".") ? selector.slice(1) : null;
      return cls ? node.children.find((child) => child.classList.contains(cls)) || null : null;
    },
    querySelectorAll(selector) {
      if (selector === "[data-reorder]") return node.children.filter((child) => child.dataset.reorder);
      if (selector === ".drawer-widget") return node.children.filter((child) => child.classList.contains("drawer-widget"));
      if (selector === ".tag") return [];
      if (selector.startsWith("button,")) {
        const result = [];
        const visit = (candidate) => {
          if (candidate.tagName === "BUTTON") result.push(candidate);
          candidate.children.forEach(visit);
        };
        node.children.forEach(visit);
        return result;
      }
      return [];
    },
    cloneNode() {
      const clone = makeNode(document, node.tagName, node.className);
      clone.innerText = node.innerText;
      clone.textContent = node.textContent;
      return clone;
    },
  };
  Object.defineProperty(node, "firstChild", { get: () => node.children[0] || null });
  Object.defineProperty(node, "nextSibling", {
    get: () => {
      if (!node.parentNode) return null;
      const index = node.parentNode.children.indexOf(node);
      return node.parentNode.children[index + 1] || null;
    },
  });
  Object.defineProperty(node, "innerHTML", {
    get: () => "",
    set(value) {
      if (value === "") {
        for (const child of [...node.children]) node.removeChild(child);
      }
    },
  });
  return node;
}

function loadDashboard(storageSeed = {}) {
  const elements = new Map();
  const storage = new Map(Object.entries(storageSeed));
  const windowListeners = new Map();
  const logs = [];
  const document = {
    activeElement: null,
    body: null,
    getElementById: (id) => elements.get(id) || null,
    querySelector: (selector) => selector === '.tab[data-tab="live"]' ? elements.get("live-tab-button") : null,
  };
  document.body = makeNode(document, "body");

  const create = (id, tag = "div", className = "") => {
    const node = makeNode(document, tag, className);
    node.id = id;
    elements.set(id, node);
    return node;
  };

  const container = create("tab-live");
  const empty = create("live-empty", "section");
  const customize = create("customize-btn", "button");
  const drawer = create("customize-drawer");
  drawer.hidden = true;
  const drawerWidgets = create("drawer-widgets");
  const close = create("close-drawer-btn", "button");
  drawer.append(close, drawerWidgets);
  const liveTab = create("live-tab-button", "button", "tab active");
  liveTab.clicks = 0;
  liveTab.click = () => { liveTab.clicks += 1; };

  const cards = [
    "live-runes-card", "live-skills-card", "live-matchups",
    "live-card", "live-spells-card", "live-power-card",
  ].map((id, index) => {
    const card = create(id, "section");
    card.dataset.reorder = id;
    card.rect = { left: 0, top: index * 100, width: 100, height: 80 };
    const heading = makeNode(document, "h2");
    heading.innerText = id;
    card.appendChild(heading);
    container.appendChild(card);
    return card;
  });
  container.appendChild(empty);
  document.activeElement = customize;

  const sandbox = {
    console,
    document,
    AppStorage: {
      getItem: (key) => storage.has(key) ? storage.get(key) : null,
      setItem: (key, value) => storage.set(key, String(value)),
      removeItem: (key) => storage.delete(key),
    },
    LolData: {
      readJSON(key, fallback) {
        const value = storage.get(key);
        return value == null ? fallback : JSON.parse(value);
      },
    },
    I18N: { t: (key) => key },
    window: {
      addEventListener(type, handler) {
        (windowListeners.get(type) || windowListeners.set(type, []).get(type)).push(handler);
      },
      removeEventListener(type, handler) {
        const handlers = windowListeners.get(type) || [];
        const index = handlers.indexOf(handler);
        if (index >= 0) handlers.splice(index, 1);
      },
    },
    $: (id) => elements.get(id) || null,
    el: (tag, className = "", text = "") => {
      const node = makeNode(document, tag, className);
      node.textContent = text;
      node.innerText = text;
      return node;
    },
    log: (message) => logs.push(message),
  };
  vm.createContext(sandbox);
  vm.runInContext(layoutSource, sandbox, { filename: "ui/main.js#layout" });
  const emitWindow = (type, event) => {
    for (const handler of [...(windowListeners.get(type) || [])]) handler(event);
  };
  return { sandbox, storage, container, customize, drawer, drawerWidgets, cards, emitWindow, logs };
}

// ---- scenario interpreter ---------------------------------------------------

function snapshot(page) {
  const order = page.container.querySelectorAll("[data-reorder]").map((card) => card.dataset.reorder);
  const hidden = order.filter((id) => page.cards.find((card) => card.dataset.reorder === id)?.hidden);
  return {
    order,
    hidden,
    storage: {
      liveLayout_v1: page.storage.get("liveLayout_v1") ?? null,
      liveHidden_v1: page.storage.get("liveHidden_v1") ?? null,
    },
  };
}

function runScenario(spec) {
  const page = loadDashboard(spec.storageSeed || {});
  const snapshots = [];
  const snap = () => snapshots.push(snapshot(page));
  for (const step of spec.steps) {
    if (step === "setup") {
      page.sandbox.__dashboard = null;
      vm.runInContext("globalThis.__dashboard = { setupDashboard, resetLayout, applyLayoutOrder, sanitizeLiveOrder };", page.sandbox);
      page.sandbox.__dashboard.setupDashboard();
    } else if (step === "customize") {
      page.customize.onclick();
    } else if (step === "escape") {
      page.drawer.onkeydown({ key: "Escape", preventDefault: () => {} });
    } else if (step === "reset") {
      page.sandbox.__dashboard.resetLayout();
    } else if (typeof step === "object" && step.op === "removeCard") {
      page.cards[step.index].querySelector(".card-remove-btn").onclick();
    } else if (typeof step === "object" && step.op === "addBack") {
      const drawerWidget = page.drawerWidgets.querySelectorAll(".drawer-widget")[0];
      const addButton = drawerWidget.children.find((child) => child.tagName === "BUTTON");
      addButton.onclick();
    } else if (typeof step === "object" && step.op === "drag") {
      const card = page.cards[step.index];
      const handle = card.querySelector(".card-drag-handle");
      handle.dispatch("pointerdown", { pointerId: 7, clientX: 50, clientY: 240, preventDefault() {} });
      page.emitWindow("pointermove", { clientX: 50, clientY: step.clientY ?? 10, preventDefault() {} });
      page.emitWindow("pointerup", {});
    } else if (step === "moveUpLast") {
      const cards = page.container.querySelectorAll("[data-reorder]");
      const lastCard = cards[cards.length - 1];
      const moveUp = lastCard.children.find((child) => child.classList.contains("card-move-up"));
      moveUp.dispatch("click");
    } else if (typeof step === "object" && step.op === "apply") {
      page.sandbox.__dashboard.applyLayoutOrder(step.saved);
    }
    snap();
  }
  return { snapshots, logs: page.logs };
}

function sanitize(candidate, cards) {
  const page = loadDashboard();
  vm.runInContext("globalThis.__dashboard = { sanitizeLiveOrder };", page.sandbox);
  const fakeCards = cards.map((id) => ({ dataset: { reorder: id } }));
  const requested = candidate === null ? null : candidate;
  page.sandbox.__sanitizeArgs = { requested, fakeCards };
  return vm.runInContext(
    "globalThis.__dashboard.sanitizeLiveOrder(globalThis.__sanitizeArgs.requested, globalThis.__sanitizeArgs.fakeCards)",
    page.sandbox,
    { filename: "oracle:sanitizeLiveOrder" },
  );
}

FixedDate.__layoutOracle = (spec) => (spec.op === "sanitize" ? sanitize(spec.candidate, spec.cards) : runScenario(spec));

const DEFAULT_CARDS = [
  "live-runes-card", "live-skills-card", "live-matchups",
  "live-card", "live-spells-card", "live-power-card",
];

export default {
  module: "layout",
  scripts: [],
  cases: [
    // sanitizeLiveOrder: the storage contract of a persisted order.
    { id: "sanitize-empty-keeps-default", fn: "Date.__layoutOracle", args: [{ op: "sanitize", candidate: [], cards: DEFAULT_CARDS }] },
    { id: "sanitize-null-keeps-default", fn: "Date.__layoutOracle", args: [{ op: "sanitize", candidate: null, cards: DEFAULT_CARDS }] },
    { id: "sanitize-full-reorder", fn: "Date.__layoutOracle", args: [{ op: "sanitize", candidate: [...DEFAULT_CARDS].reverse(), cards: DEFAULT_CARDS }] },
    { id: "sanitize-unknown-and-duplicates", fn: "Date.__layoutOracle", args: [{ op: "sanitize", candidate: ["live-card", "live-card", "bogus-widget", "live-runes-card"], cards: DEFAULT_CARDS }] },
    { id: "sanitize-subset-cards", fn: "Date.__layoutOracle", args: [{ op: "sanitize", candidate: ["live-power-card", "live-runes-card"], cards: ["live-runes-card", "live-card", "live-power-card"] }] },
    { id: "sanitize-partial-candidate", fn: "Date.__layoutOracle", args: [{ op: "sanitize", candidate: ["live-spells-card"], cards: DEFAULT_CARDS }] },

    // The full customize cycle of customize.test.mjs, as persisted data.
    {
      id: "customize-cycle",
      fn: "Date.__layoutOracle",
      args: [{
        op: "scenario",
        steps: [
          "setup", "customize",
          { op: "removeCard", index: 1 },
          { op: "addBack" },
          { op: "drag", index: 2 },
          "moveUpLast",
          "escape",
          "reset",
        ],
      }],
    },
    // A stored order and hidden list survive a reload (setupDashboard on boot).
    {
      id: "stored-order-applies-on-boot",
      fn: "Date.__layoutOracle",
      args: [{
        op: "scenario",
        steps: ["setup"],
        storageSeed: {
          liveLayout_v1: JSON.stringify([...DEFAULT_CARDS].reverse()),
          liveHidden_v1: JSON.stringify(["live-skills-card"]),
        },
      }],
    },
    // An order referencing unknown ids only: the default fills the rest.
    {
      id: "damaged-order-falls-back",
      fn: "Date.__layoutOracle",
      args: [{
        op: "scenario",
        steps: ["setup"],
        storageSeed: { liveLayout_v1: JSON.stringify(["bogus-widget"]) },
      }],
    },
    // A saved order that omits a hidden card: the hidden card must NOT append.
    {
      id: "stored-partial-order-with-hidden",
      fn: "Date.__layoutOracle",
      args: [{
        op: "scenario",
        steps: ["setup"],
        storageSeed: {
          liveLayout_v1: JSON.stringify(["live-card"]),
          liveHidden_v1: JSON.stringify(["live-skills-card"]),
        },
      }],
    },
    // applyLayoutOrder with an explicit order (the undo path).
    {
      id: "apply-explicit-order",
      fn: "Date.__layoutOracle",
      args: [{
        op: "scenario",
        steps: ["setup", { op: "apply", saved: ["live-card", "live-runes-card"] }],
      }],
    },
  ],
};
