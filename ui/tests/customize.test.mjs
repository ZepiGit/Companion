import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const mainSource = readFileSync(join(here, "..", "main.js"), "utf8");
// CRLF-fest: main.js trägt Windows-Zeilenenden — \n-Literale in der Regex
// treffen auf \r\n nicht. Der Tier-Listen-Kommentar bleibt der stabile
// Blockanker; \r? macht die Regex gegen beide Zeilenenden robust.
const layoutSource = mainSource.match(
  /const LAYOUT_KEY = "liveLayout_v1";[\s\S]*?\n\}\r?\n\r?\n\/\/ ---- Echte Champion-Tier-Listen/
)?.[0].replace(/\r?\n\/\/ ---- Echte Champion-Tier-Listen[\s\S]*$/, "");

assert.ok(layoutSource, "Customize-Quellblock konnte nicht isoliert werden");

function makeClassList(initial = []) {
  const values = new Set(initial);
  return {
    add: (...names) => names.forEach((name) => values.add(name)),
    remove: (...names) => names.forEach((name) => values.delete(name)),
    contains: (name) => values.has(name),
    toggle(name) {
      if (values.has(name)) {
        values.delete(name);
        return false;
      }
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
      if (selector === ".card-remove-btn") {
        return node.children.find((child) => child.classList.contains("card-remove-btn")) || null;
      }
    if (selector === ".card-drag-handle") {
        return node.children.find((child) => child.classList.contains("card-drag-handle")) || null;
      }
      if (selector === ".card-move-btn") {
        return node.children.find((child) => child.classList.contains("card-move-btn")) || null;
      }
      return null;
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

function loadDashboard() {
  const elements = new Map();
  const storage = new Map();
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
    // i18n-Stub: t() liefert den Key selbst — Assertions prüfen gegen Keys.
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
  vm.runInContext(`${layoutSource}\nglobalThis.__dashboard = { setupDashboard, resetLayout };`, sandbox);

  const emitWindow = (type, event) => {
    for (const handler of [...(windowListeners.get(type) || [])]) handler(event);
  };

  return { sandbox, document, storage, container, empty, customize, drawer, drawerWidgets, close, cards, emitWindow, logs };
}

test("Customize-Zyklus öffnet, versteckt, fügt zurück, sortiert, schließt und setzt zurück", () => {
  const page = loadDashboard();
  page.sandbox.__dashboard.setupDashboard();

  page.customize.onclick();
  assert.equal(page.drawer.hidden, false);
  assert.equal(page.drawer.classList.contains("open"), true);
  assert.equal(page.document.body.classList.contains("edit-mode"), true);
  assert.equal(page.document.activeElement, page.close);
  // Edit-Modus-Status am Knopf (aria-pressed + Label-Key) — neu im Improvement-Run.
  assert.equal(page.customize.getAttribute("aria-pressed"), "true");
  assert.equal(page.customize.textContent, "customize.done");

  const hiddenCard = page.cards[1];
  hiddenCard.querySelector(".card-remove-btn").onclick();
  assert.equal(hiddenCard.hidden, true);
  assert.deepEqual(JSON.parse(page.storage.get("liveHidden_v1")), [hiddenCard.dataset.reorder]);
  assert.equal(page.drawerWidgets.querySelectorAll(".drawer-widget").length, 1);

  const drawerWidget = page.drawerWidgets.querySelectorAll(".drawer-widget")[0];
  const addButton = drawerWidget.children.find((child) => child.tagName === "BUTTON");
  addButton.onclick();
  assert.equal(hiddenCard.hidden, false);
  assert.deepEqual(JSON.parse(page.storage.get("liveHidden_v1")), []);
  assert.equal(page.drawerWidgets.querySelectorAll(".drawer-widget").length, 0);

  const movingCard = page.cards[2];
  const handle = movingCard.querySelector(".card-drag-handle");
  handle.dispatch("pointerdown", {
    pointerId: 7,
    clientX: 50,
    clientY: 240,
    preventDefault() {},
  });
  page.emitWindow("pointermove", { clientX: 50, clientY: 10, preventDefault() {} });
  page.emitWindow("pointerup", {});
  assert.equal(page.container.querySelectorAll("[data-reorder]")[0], movingCard);
  assert.equal(JSON.parse(page.storage.get("liveLayout_v1"))[0], movingCard.dataset.reorder);

  // Tastatur-Reorder (▲/▼): ▲ auf der letzten Karte tauscht mit der Karte davor
  // und persistiert die neue Reihenfolge (Drag-freier Pfad, UX-Audit P1).
  const lastCard = page.container.querySelectorAll("[data-reorder]")[5];
  const moveUp = lastCard.children.find(
    (child) => child.classList.contains("card-move-up")
  );
  assert.ok(moveUp, "▲-Knopf fehlt an der Karte");
  moveUp.dispatch("click");
  const orderAfterMove = page.container.querySelectorAll("[data-reorder]").map((c) => c.dataset.reorder);
  assert.equal(orderAfterMove[4], lastCard.dataset.reorder);
  assert.deepEqual(JSON.parse(page.storage.get("liveLayout_v1")), orderAfterMove);

  let escaped = false;
  page.drawer.onkeydown({ key: "Escape", preventDefault: () => { escaped = true; } });
  assert.equal(escaped, true);
  assert.equal(page.drawer.hidden, true);
  assert.equal(page.document.body.classList.contains("edit-mode"), false);
  assert.equal(page.document.activeElement, page.customize);
  // Nach dem Schließen spiegelt der Knopf den Ruhezustand.
  assert.equal(page.customize.getAttribute("aria-pressed"), "false");
  assert.equal(page.customize.textContent, "customize.button");

  page.storage.set("liveHidden_v1", JSON.stringify([page.cards[0].dataset.reorder]));
  page.storage.set("liveLayout_v1", JSON.stringify([...page.cards].reverse().map((card) => card.dataset.reorder)));
  page.sandbox.__dashboard.resetLayout();
  assert.equal(page.storage.has("liveHidden_v1"), false);
  assert.equal(page.storage.has("liveLayout_v1"), false);
  assert.deepEqual(
    page.container.querySelectorAll("[data-reorder]").map((card) => card.dataset.reorder),
    [
      "live-runes-card", "live-skills-card", "live-matchups",
      "live-card", "live-spells-card", "live-power-card",
    ],
  );
  // Reset clears the user's hidden list and order. Outside edit mode, actual
  // card visibility still follows live runtime availability, which this small
  // fixture intentionally leaves false for every card.
  assert.equal(page.cards.every((card) => card.hidden), true);
  assert.deepEqual(page.logs, ["Layout zurückgesetzt."]);
});

test("Customize initialisiert Handler idempotent und referenziert keine tote populateLayout-Funktion", () => {
  const page = loadDashboard();
  page.sandbox.__dashboard.setupDashboard();
  const firstDrawerHandler = page.drawer.onkeydown;
  page.sandbox.__dashboard.setupDashboard();
  assert.notEqual(page.drawer.onkeydown, null);
  assert.notEqual(firstDrawerHandler, null);
  assert.equal(mainSource.includes("populateLayout()"), false);
  assert.equal((mainSource.match(/function setupDashboard\(/g) || []).length, 1);
  assert.equal((mainSource.match(/const customizeBtn\s*=/g) || []).length, 0);
});
