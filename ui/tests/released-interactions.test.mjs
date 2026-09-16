import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { JSDOM, VirtualConsole } from "jsdom";

const here = dirname(fileURLToPath(import.meta.url));
const uiRoot = join(here, "..");
const html = readFileSync(join(uiRoot, "index.html"), "utf8");
const storageSource = readFileSync(join(uiRoot, "storage.js"), "utf8");
const productionScripts = JSON.parse(
  storageSource.match(/main:\s*(\[[^\n]+\])/)?.[1] || "null"
);

assert.ok(Array.isArray(productionScripts), "Produktions-Scriptreihenfolge fehlt in storage.js");

const ownProfile = {
  puuid: "own-puuid",
  gameName: "Test Summoner",
  tagLine: "EUW",
  profileIconId: 1,
  level: 100,
  ranked: {},
  mastery: [],
  matches: [
    {
      gameId: 123456789,
      championId: 1,
      queueId: 420,
      gameMode: "CLASSIC",
      win: true,
      kills: 7,
      deaths: 2,
      assists: 11,
      cs: 180,
      gold: 12345,
      damageDealt: 22000,
      durationSec: 1800,
      createdAt: Date.now() - 60_000,
      spells: [],
      items: [],
    },
  ],
};

const matchDetail = {
  gameId: 123456789,
  participants: [
    {
      participantId: 1,
      name: "Test Summoner#EUW",
      championId: 1,
      teamId: 100,
      win: true,
      kills: 7,
      deaths: 2,
      assists: 11,
      cs: 180,
      gold: 12345,
      damageDealt: 22000,
      spells: [],
      items: [],
    },
    {
      participantId: 2,
      name: "Opponent#EUW",
      puuid: "opponent-puuid",
      championId: 2,
      teamId: 200,
      win: false,
      kills: 2,
      deaths: 7,
      assists: 3,
      cs: 150,
      gold: 9000,
      damageDealt: 12000,
      spells: [],
      items: [],
    },
  ],
};

function fetchPayload(url) {
  const value = String(url);
  if (value.endsWith("/api/versions.json")) return ["1.0.0"];
  if (value.endsWith("/item.json")) return { data: {} };
  if (value.endsWith("/champion.json") || value.endsWith("/championFull.json")) {
    return {
      data: {
        Annie: { id: "Annie", key: "1", name: "Annie", title: "", blurb: "", tags: [], info: {}, stats: {} },
        Olaf: { id: "Olaf", key: "2", name: "Olaf", title: "", blurb: "", tags: [], info: {}, stats: {} },
      },
    };
  }
  if (value.endsWith("/runesReforged.json")) return [];
  if (value.endsWith("/summoner.json")) return { data: {} };
  return {};
}

async function loadReleasedDom() {
  const virtualConsole = new VirtualConsole();
  const consoleErrors = [];
  virtualConsole.on("jsdomError", (error) => consoleErrors.push(error));
  const dom = new JSDOM(html, {
    pretendToBeVisual: true,
    runScripts: "outside-only",
    url: "https://tauri.localhost/",
    virtualConsole,
  });
  const { window } = dom;
  const handlers = new Map();
  const invokes = [];
  const startupErrors = [];
  const runtimeErrors = [];
  const values = new Map();

  window.addEventListener("error", (event) => {
    runtimeErrors.push(event.error || new Error(event.message));
    event.preventDefault();
  });
  window.alert = () => {};
  window.confirm = () => true;
  window.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
  window.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
  window.CSS ||= {};
  window.CSS.escape ||= (value) => String(value).replace(/[^a-zA-Z0-9_-]/g, "\\$&");
  // WebView2 exposes innerText; jsdom deliberately does not implement layout-
  // dependent text extraction. The app only uses it for a drawer label, where
  // textContent has the same observable result.
  if (!("innerText" in window.HTMLElement.prototype)) {
    Object.defineProperty(window.HTMLElement.prototype, "innerText", {
      configurable: true,
      get() { return this.textContent; },
      set(value) { this.textContent = value; },
    });
  }
  window.HTMLCanvasElement.prototype.getContext = () => null;
  window.fetch = async (url) => ({ ok: true, json: async () => fetchPayload(url) });

  window.AppStorage = {
    get length() { return values.size; },
    key(index) { return [...values.keys()][index] ?? null; },
    getItem(key) { return values.has(String(key)) ? values.get(String(key)) : null; },
    setItem(key, value) { values.set(String(key), String(value)); },
    removeItem(key) { values.delete(String(key)); },
    addEventListener() {},
    removeEventListener() {},
    async flush() {},
  };

  const listen = async (name, callback) => {
    const callbacks = handlers.get(name) || [];
    callbacks.push(callback);
    handlers.set(name, callbacks);
    return () => {
      const index = callbacks.indexOf(callback);
      if (index >= 0) callbacks.splice(index, 1);
    };
  };
  const invoke = async (command, args = {}) => {
    invokes.push({ command, args });
    switch (command) {
      case "get_profile":
        return structuredClone(ownProfile);
      case "get_match_history":
        return structuredClone(ownProfile.matches);
      case "get_match_detail":
        return structuredClone(matchDetail);
      case "get_match_details":
        return null;
      case "get_profile_for":
      case "search_summoner":
      case "check_update":
      case "get_mayhem_tiers":
        return null;
      case "get_loadscreen_enabled":
        return false;
      case "replay_runtime_snapshot":
        return null;
      default:
        return null;
    }
  };
  const appWindow = {
    minimize: async () => {},
    toggleMaximize: async () => {},
    close: async () => {},
    isMaximized: async () => false,
  };
  window.__TAURI__ = {
    core: { invoke },
    event: { listen },
    window: { getCurrentWindow: () => appWindow },
  };

  const context = dom.getInternalVMContext();
  for (const source of productionScripts) {
    try {
      vm.runInContext(readFileSync(join(uiRoot, source), "utf8"), context, { filename: source });
    } catch (error) {
      // Runtime exceptions in a dynamically inserted classic script do not make
      // the script element fail to load. storage.js therefore continues with the
      // next file. Mirror that production behavior while retaining the evidence.
      startupErrors.push({ source, error });
    }
  }

  const emit = async (name, payload) => {
    for (const callback of [...(handlers.get(name) || [])]) {
      try {
        await callback({ payload });
      } catch (error) {
        runtimeErrors.push(error);
      }
    }
  };
  const settle = async (turns = 8) => {
    for (let index = 0; index < turns; index += 1) {
      await new Promise((resolve) => window.setTimeout(resolve, 0));
    }
  };

  await settle();
  return {
    dom,
    window,
    document: window.document,
    emit,
    settle,
    handlers,
    invokes,
    startupErrors,
    runtimeErrors,
    consoleErrors,
  };
}

function errorSummary(errors) {
  return errors.map(({ source, error }) => `${source}: ${error?.stack || error}`).join("\n");
}

test("released DOM: rail profile entry opens the profile tab after the production script boot", async (t) => {
  const app = await loadReleasedDom();
  t.after(() => app.dom.window.close());

  await app.emit("summoner", ownProfile);
  await app.settle();

  // Redesign 2026: der Account lebt als Beschwörer-Icon im Rail-Profil-
  // Eintrag; der Name hängt als Tooltip am Button.
  const railBtn = app.document.querySelector('.tab[data-tab="profile"]');
  assert.equal(app.document.getElementById("profile-chip-icon").hidden, false, "summoner event must reveal the rail avatar");
  assert.match(
    railBtn.getAttribute("title") || "",
    new RegExp(ownProfile.gameName),
    "rail profile button must carry the summoner name as tooltip"
  );
  const profileInvokesBeforeClick = app.invokes.filter(({ command }) => command === "get_profile").length;
  railBtn.click();
  await app.settle();

  assert.equal(app.document.getElementById("tab-profile").classList.contains("active"), true);
  assert.equal(railBtn.getAttribute("aria-selected"), "true");
  assert.equal(
    app.invokes.filter(({ command }) => command === "get_profile").length - profileInvokesBeforeClick,
    1,
    "one rail profile click must issue exactly one fresh profile request"
  );
  assert.equal(app.startupErrors.length, 0, errorSummary(app.startupErrors));
  assert.equal(app.runtimeErrors.length, 0, app.runtimeErrors.map(String).join("\n"));
});

test("released DOM: an individual match opens, renders details, collapses, and reopens", async (t) => {
  const app = await loadReleasedDom();
  t.after(() => app.dom.window.close());

  app.document.querySelector('.tab[data-tab="profile"]').click();
  await app.settle(16);

  const row = app.document.querySelector(".match-row.expandable");
  assert.ok(row, "profile history must render an expandable match row");
  row.click();
  await app.settle(12);

  const detail = app.document.querySelector(".match-detail");
  assert.ok(detail, "first click must create the match detail panel");
  assert.equal(row.getAttribute("aria-expanded"), "true");
  assert.equal(detail.hidden, false);
  assert.ok(detail.querySelectorAll(".detail-part").length >= 2, "match detail must render both participants");

  row.click();
  assert.equal(row.getAttribute("aria-expanded"), "false");
  assert.equal(detail.hidden, true);

  row.click();
  assert.equal(row.getAttribute("aria-expanded"), "true");
  assert.equal(detail.hidden, false);
  assert.equal(
    app.invokes.filter(({ command }) => command === "get_match_detail").length,
    1,
    "reopening a cached match must not fetch it twice"
  );
  assert.equal(app.runtimeErrors.length, 0, app.runtimeErrors.map((error) => error?.stack || String(error)).join("\n"));
});

test("released DOM: Customize keeps every card editable, removable, addable, and reorderable across live ticks", async (t) => {
  const app = await loadReleasedDom();
  t.after(() => app.dom.window.close());

  const customize = app.document.getElementById("customize-btn");
  customize.click();
  await app.emit("live", {
    inGame: false,
    gameMode: null,
    inventory: [],
    items: [],
    champion: "",
    gameTime: 0,
    gold: 0,
  });
  await app.settle();

  assert.equal(app.document.body.classList.contains("edit-mode"), true);
  for (const id of [
    "live-runes-card", "live-skills-card", "live-matchups",
    "live-card", "live-spells-card", "live-power-card",
  ]) {
    const card = app.document.getElementById(id);
    assert.equal(card.hidden, false, id + " must stay visible while Customize is open");
    assert.ok(card.querySelector(".card-remove-btn"), id + " must expose its individual hide control");
  }
  // Redesign 2026: die Empfehlung ist ein Board; es bleibt im Edit-Modus
  // sichtbar, auch wenn einzelne Karten darin gerade keine Daten haben.
  assert.equal(app.document.getElementById("live-rec").hidden, false, "the Live board must stay visible while Customize is open");

  const card = app.document.getElementById("live-card");
  card.querySelector(".card-remove-btn").click();
  assert.equal(card.hidden, true, "the selected card must move out of the dashboard");
  const drawerEntry = app.document.querySelector('.drawer-widget[data-id="live-card"]');
  assert.ok(drawerEntry, "the hidden card must appear in Customize");

  drawerEntry.querySelector("button").click();
  assert.equal(card.hidden, false, "Add must restore the same individual card");
  assert.equal(app.document.querySelector('.drawer-widget[data-id="live-card"]'), null);

  const dashboard = app.document.getElementById("tab-live");
  const dashboardOrder = () => [...dashboard.querySelectorAll("[data-reorder]")]
    .map((element) => element.dataset.reorder);
  const cards = [...dashboard.querySelectorAll("[data-reorder]")];
  for (const dashboardCard of cards) {
    dashboardCard.getBoundingClientRect = () => {
      const index = [...dashboard.querySelectorAll("[data-reorder]")].indexOf(dashboardCard);
      return { left: 0, right: 100, top: index * 100, bottom: index * 100 + 80, width: 100, height: 80 };
    };
  }
  const dragHandle = card.querySelector(".card-drag-handle");
  dragHandle.dispatchEvent(new app.window.MouseEvent("pointerdown", {
    bubbles: true, clientX: 50, clientY: 340,
  }));
  app.window.dispatchEvent(new app.window.MouseEvent("pointermove", {
    bubbles: true, clientX: 50, clientY: 0,
  }));
  app.window.dispatchEvent(new app.window.MouseEvent("pointerup", { bubbles: true }));

  assert.equal(dashboardOrder()[0], "live-card", "pointer drag must move the selected card to the first position");

  await app.emit("live", {
    inGame: false,
    gameMode: null,
    inventory: [],
    items: [],
    champion: "",
    gameTime: 0,
    gold: 0,
  });
  assert.equal(dashboardOrder()[0], "live-card", "a later live tick must not undo the customized order");

  app.document.getElementById("close-drawer-btn").click();
  assert.equal(app.document.body.classList.contains("edit-mode"), false);
  assert.equal(app.document.getElementById("customize-drawer").hidden, true);

  customize.click();
  assert.equal(dashboardOrder()[0], "live-card", "reopening Customize must restore the persisted order");
  app.document.getElementById("close-drawer-btn").click();
  assert.equal(app.runtimeErrors.length, 0, app.runtimeErrors.map((error) => error?.stack || String(error)).join("\n"));
});
