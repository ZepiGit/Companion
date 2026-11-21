// Golden cases for the `live_board` module of companion-core: the live board
// of the live tab (`#live-rec` with its six reorderable cards and the Mayhem
// card), the no-game hint (`#live-empty`), the customize drawer
// (`#customize-drawer`), the dashboard toast and the customize button, as the
// old ui/main.js and ui/tab-router.js drive them from the `live`,
// `champ-select`, `gameflow`, `augment-selection` and `augment-picks` events,
// the recommendation the Champions tab hands over, and the user's clicks,
// keys and drags.
//
// Like cases/draft_board.mjs this module builds a jsdom window over the real
// ui/index.html, loads the real shared.js, dom.js, i18n.js, live-matchup.js,
// augment-selection.js and tab-router.js, and evaluates the regions of
// main.js under test, cut out at their source markers: the banner, the draft
// listeners, the match context with the live recommendation chain, the
// recommendation renderers and renderLivePanel, the matchup cards, the
// customize block, the Mayhem card, the gold target, the whole `live`
// listener, the "Have it" button and the augment-picks listener. A moved
// marker fails the import loudly. Only what lies outside the live tab (the
// Builds tab's redraw, the overlay hint badge, the champion selection) is
// replaced by recorders.
//
// The commands are held: every invoke waits until a step answers it by its
// index, and `LolData.loadMeta` / `LolData.load` of the live recommendation
// chain wait for their own steps. Timers are virtual: a `timers` step moves
// the clock and fires what is due.
//
// Each step records:
//   board    the canonical lines of #live-rec (children of hidden elements are
//            left out: what a hidden card still holds is not on screen)
//   compat   the lines of the hidden compatibility hosts inside #live-rec
//   empty, drawer, toast, button   the lines of #live-empty,
//            #customize-drawer, #dashboard-toast and #customize-btn
//   state    a semantic projection: edit mode, the card order and the hidden
//            attribute per card, the runtime hosts, the focused element and
//            the active tab
//   epochs   how often each DOM rebuild boundary ran so far (the live panel,
//            the matchup card, the gold target, the Mayhem list, the drawer,
//            mountLiveOrder)
//   invokes, writes, logs   the commands, storage writes and log lines

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { JSDOM } from "jsdom";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(CASES_DIR, "..", "..", "..");
const UI_DIR = join(ROOT, "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const MAIN = read("main.js");
const PROFILE_VIEW = read("profile-view.js");
const INDEX_HTML = read("index.html");
const ITEMS = JSON.parse(readFileSync(join(UI_DIR, "tests", "fixtures", "items-preview-16.18.1.json"), "utf8"));
const RUNES_REFORGED = JSON.parse(readFileSync(join(ROOT, "crates", "companion-backend", "tests", "fixtures", "runes_reforged_16.18.1_en_US.json"), "utf8"));
const SCENARIO_DIR = join(ROOT, "crates", "companion-core", "tests", "fixtures", "scenarios");
const scenario = (name) => JSON.parse(readFileSync(join(SCENARIO_DIR, `${name}.json`), "utf8"));
const VERSION = "16.18.1";
const NOW = 1700000000000;

function between(source, start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw new Error(`oracle slice markers moved: ${start} .. ${end}`);
  return source.slice(from, to);
}

const SLICES = {
  banner: between(MAIN, "// The champion banner shows the detected champion", "// The header shows the patch actually loaded"),
  draft: between(MAIN, 'listen("gameflow", (e) => {', "// The skill panel in the match detail"),
  state: between(MAIN, 'let recPos = "AUTO";', "// Rank filter (Ranked Solo/Duo), default Emerald+."),
  recDefaults: between(MAIN, "function recTier() {", "function trendsPositionFor("),
  ranks: between(MAIN, "const rankCrest = ", "const tierDD = createIconDropdown("),
  visibility: between(MAIN, "function recElementOn(elem) {", "// Preload champion meta."),
  // renderRecommendationProvenance (the source notes of the live cards).
  provenance: between(MAIN, "function renderRecommendationProvenance(rec, live = false) {", '$("rec-act-save").addEventListener("click"'),
  // itemIconRow, statTag, the rune, spell, skill and item renderers,
  // recFromPro, the live spell and power cards, liveBuildLabel,
  // renderLivePanel, the build variants and the live augment list.
  render: between(MAIN, "// Rendering helpers el, imgEl and pct live in dom.js", "// Team-Comp-Block des Draft-Boards"),
  // renderLiveComp, the matchup card helpers, renderLiveMatchups, the draft
  // intel blocks.
  comp: between(MAIN, "// Team-Comp-Block des Draft-Boards", "// Drag and drop: reorder live-tab cards"),
  // The customize block: layout keys, toast with undo, runtime visibility,
  // column order, drawer, reset, setupDashboard with drag and keyboard moves.
  customize: between(MAIN, "// Drag and drop: reorder live-tab cards and persist them.", "// ---- Echte Champion-Tier-Listen"),
  // lastLive, the augment picks, the live augment selection and the Mayhem card.
  mayhem: between(MAIN, "// Signature of the last shown augment list.", "function renderSynergies(syn) {"),
  synergies: between(MAIN, "function renderSynergies(syn) {", "// Save a pro build as a favorite"),
  lastChamp: between(MAIN, "function getLastChamp() {", "function getFavChamps() {"),
  buildsScope: between(MAIN, "function buildsScopeChampId() {", "function quickPickRec() {"),
  // lastGold, the gold progress track, the component rows, updateGoldTarget
  // and the settings preview it feeds.
  gold: between(MAIN, "let lastGold = 0;", "let wasInGame = false;"),
  live: between(MAIN, "let wasInGame = false;", "// Global key edges are read only by the backend."),
  skip: between(MAIN, '$("next-skip").addEventListener("click"', "// Mayhem tier overlay: the toggle and capture release"),
  picks: between(MAIN, "// Mayhem tier overlay: the toggle and capture release", "// Customize button toggles edit mode: per-element hide buttons"),
  layoutReset: between(MAIN, '$("layout-reset").addEventListener("click", resetLayout);', "\n"),
  replaceTokens: between(PROFILE_VIEW, "function replaceTokens(template, values) {", "\n}\n") + "\n}\n",
};

const PAGE = INDEX_HTML.replace(/<script[\s\S]*?<\/script>/g, "");

const CHAMPIONS = {
  Garen: ["86", "Garen"], LeeSin: ["64", "Lee Sin"], Ahri: ["103", "Ahri"], Akali: ["84", "Akali"],
  Jinx: ["222", "Jinx"], Yasuo: ["157", "Yasuo"], Zed: ["238", "Zed"], Katarina: ["55", "Katarina"],
  Thresh: ["412", "Thresh"], Leona: ["89", "Leona"], Caitlyn: ["51", "Caitlyn"], Lulu: ["117", "Lulu"],
  Nautilus: ["111", "Nautilus"], Janna: ["40", "Janna"], Sivir: ["15", "Sivir"],
};
const SPELLS = {
  SummonerFlash: { key: "4", name: "Flash", image: { full: "SummonerFlash.png" } },
  SummonerDot: { key: "14", name: "Ignite", image: { full: "SummonerDot.png" } },
  SummonerHeal: { key: "7", name: "Heal", image: { full: "SummonerHeal.png" } },
  SummonerTeleport: { key: "12", name: "Teleport", image: { full: "SummonerTeleport.png" } },
  SummonerSmite: { key: "11", name: "Smite", image: { full: "SummonerSmite.png" } },
};

const inWin = (win, value) => (value === undefined || value === null ? null : win.JSON.parse(JSON.stringify(value)));
const plain = (value) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

// ---- canonical lines -------------------------------------------------------
const BOOLEAN = new Set(["hidden", "disabled", "checked", "open", "selected", "required", "readonly"]);
function lines(node, depth = 0, out = [], root = true) {
  const pad = "  ".repeat(depth);
  if (node.nodeType === 3) {
    if (node.data.trim() !== "") out.push(`${pad}${JSON.stringify(node.data)}`);
    return out;
  }
  if (node.nodeType !== 1) return out;
  const attrs = [...node.attributes]
    .map((attr) => [attr.name, attr.value])
    .sort(([a], [b]) => (a < b ? -1 : 1))
    .map(([name, value]) => (BOOLEAN.has(name) ? ` ${name}` : ` ${name}=${JSON.stringify(value)}`))
    .join("");
  out.push(`${pad}<${node.localName}${attrs}>`);
  if (!root && node.hasAttribute("hidden")) return out;
  let text = null;
  for (const child of node.childNodes) {
    if (child.nodeType === 3) { text = (text ?? "") + child.data; continue; }
    if (text !== null) { if (text.trim() !== "") out.push(`${"  ".repeat(depth + 1)}${JSON.stringify(text)}`); text = null; }
    lines(child, depth + 1, out, false);
  }
  if (text !== null && text.trim() !== "") out.push(`${"  ".repeat(depth + 1)}${JSON.stringify(text)}`);
  return out;
}

// ---- the page --------------------------------------------------------------

// The geometry of the board for the drag: the browser lays the cards out in
// two columns; the oracle stands in for it with a fixed grid (left column at
// x 0..400, right column at x 500..900, visible cards stacked 100 px apart,
// 80 px high, hidden cards without a box). The Rust script uses the same grid.
const CARD_GRID = { columnX: [0, 500], width: 400, pitch: 100, height: 80 };
function installGeometry(win) {
  const proto = win.HTMLElement.prototype;
  proto.getBoundingClientRect = function getBoundingClientRect() {
    const zero = { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0 };
    if (!this.dataset?.reorder || this.hidden) return zero;
    const column = this.parentElement;
    const side = column?.dataset?.liveColumn === "right" ? 1 : 0;
    const visible = [...(column?.children || [])].filter((child) => child.dataset.reorder && !child.hidden);
    const index = visible.indexOf(this);
    const left = CARD_GRID.columnX[side];
    const top = index * CARD_GRID.pitch;
    return { left, top, right: left + CARD_GRID.width, bottom: top + CARD_GRID.height, width: CARD_GRID.width, height: CARD_GRID.height, x: left, y: top };
  };
  // A detached clone is not rendered, so its innerText is its text content.
  if (!("innerText" in proto)) {
    Object.defineProperty(proto, "innerText", { get() { return this.textContent; }, configurable: true });
  }
}

// Virtual timers: setTimeout callbacks fire only when a `timers` step moves
// the clock past them; intervals never fire on their own.
function installTimers(win) {
  win.__clock = 0;
  win.__timers = [];
  let nextId = 1;
  win.setTimeout = (fn, delay = 0) => { const id = nextId++; win.__timers.push({ id, due: win.__clock + Number(delay || 0), fn }); return id; };
  win.clearTimeout = (id) => { win.__timers = win.__timers.filter((timer) => timer.id !== id); };
  win.setInterval = () => nextId++;
  win.clearInterval = () => {};
  win.__advance = (ms) => {
    win.__clock += ms;
    for (;;) {
      const due = win.__timers.filter((timer) => timer.due <= win.__clock).sort((a, b) => a.due - b.due || a.id - b.id)[0];
      if (!due) break;
      win.__timers = win.__timers.filter((timer) => timer !== due);
      due.fn();
    }
  };
}

async function makeWindow({ store = {}, lang = "en", catalog = true, recPos = "AUTO" } = {}) {
  const dom = new JSDOM(PAGE, { runScripts: "outside-only", url: "https://tauri.localhost/" });
  const win = dom.window;
  const context = dom.getInternalVMContext();
  win.run = (code) => vm.runInContext(code, context);
  const storage = { ...store };
  if (lang !== "en") storage.uiLang_v1 = lang;
  const writes = [];
  win.__writes = writes;
  // AppStorage as ui/storage.js: a value that already holds is no write.
  win.AppStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null),
    setItem: (key, value) => {
      value = String(value);
      if (storage[key] === value) return;
      storage[key] = value;
      writes.push({ key, value });
    },
    removeItem: (key) => {
      if (!Object.prototype.hasOwnProperty.call(storage, key)) return;
      delete storage[key];
      writes.push({ key, value: null });
    },
  };
  win.matchMedia = () => ({ matches: false });
  win.structuredClone = (value) => win.JSON.parse(JSON.stringify(value));
  win.__hidden = false;
  Object.defineProperty(win.document, "hidden", { get: () => win.__hidden, configurable: true });
  win.__perf = 0;
  win.performance.now = () => win.__perf;
  installGeometry(win);
  installTimers(win);
  win.run(`Date.now = () => window.__now;`);
  win.__now = NOW;
  win.run(read("shared.js"));
  win.run(read("dom.js"));
  win.run(read("i18n.js"));
  win.run(read("live-matchup.js"));
  win.run(read("augment-selection.js"));
  win.run(SLICES.replaceTokens);
  win.run(`
    var invokeLog = [];
    var pending = [];
    var logLines = [];
    var selected = [];
    var handlers = {};
    var epochs = { panel: 0, matchups: 0, gold: 0, mayhem: 0, drawer: 0, order: 0 };
    function listen(name, fn) { (handlers[name] ||= []).push(fn); return Promise.resolve(() => {}); }
    function invoke(command, args) {
      invokeLog.push({ command, args });
      return new Promise((resolve, reject) => pending.push({ command, args, resolve, reject }));
    }
    function log(line) { logLines.push(String(line)); }
    window.log = log;
    function selectChampion(id, name) { selected.push({ id, name }); }
    // Outside the live tab: the Builds tab's redraw, the overlay hint badge.
    function renderBuild() {}
    function syncModeRadios() {}
    function applyOverlayHintBadge() {}
    function adoptBuild() {}
    function renderManager() {}
    function loadOwnProfile() {}
    // The Mayhem hub of the Champions tab reloads its tiers on this event.
    function refreshMayhemData() {}
    var profileView = "none";
    var overlayHintShown = false;
    var hotkeyTargetActive = false;
    var ownedIds = [];
    var uiScope = { type: "default" };
    var displayedProfileData = null;
    var LAST_CHAMP_KEY = "lastChamp_v1";
    var metaWaits = [];
    var itemWaits = [];
  `);
  if (catalog) await installCatalog(win);
  win.run(SLICES.lastChamp);
  win.run(SLICES.state);
  win.run(SLICES.recDefaults);
  win.run(SLICES.ranks);
  win.run(SLICES.visibility);
  win.run(SLICES.banner);
  win.run(SLICES.draft);
  win.run(SLICES.provenance);
  win.run(SLICES.render);
  win.run(SLICES.comp);
  win.run(SLICES.customize);
  win.run(SLICES.mayhem);
  win.run(SLICES.synergies);
  win.run(SLICES.buildsScope);
  win.run(SLICES.gold);
  win.run(SLICES.live);
  win.run(SLICES.skip);
  win.run(SLICES.picks);
  win.run(SLICES.layoutReset);
  win.run(read("tab-router.js"));
  // The lane scope of the Champions tab (an alternative mode sets it at start).
  win.run(`recPos = ${JSON.stringify(recPos)};`);
  // The live augment list of the power card belongs to the augment display of
  // the live tab (its own surface); here it stays as the markup has it.
  win.run("renderLiveAugments = function () {};");
  // The rebuild boundaries, counted where the page builds the DOM anew.
  win.run(`
    {
      const panel = renderLivePanel;
      renderLivePanel = function (...args) { epochs.panel++; return panel.apply(this, args); };
      const mount = mountMatchupsCard;
      mountMatchupsCard = function (ids, ...rest) { if (ids.favored === "live-favored") epochs.matchups++; return mount.call(this, ids, ...rest); };
      const gold = updateGoldTarget;
      updateGoldTarget = function (...args) { epochs.gold++; return gold.apply(this, args); };
      const mayhem = renderLiveMayhem;
      renderLiveMayhem = function (...args) { epochs.mayhem++; return mayhem.apply(this, args); };
      const apply = applyLayoutOrder;
      applyLayoutOrder = function (...args) { epochs.drawer++; return apply.apply(this, args); };
      const order = mountLiveOrder;
      mountLiveOrder = function (...args) { epochs.order++; return order.apply(this, args); };
    }
  `);
  win.run(`
    LolData.loadMeta = () => new Promise((resolve, reject) => metaWaits.push({ resolve, reject }));
    LolData.load = () => new Promise((resolve, reject) => itemWaits.push({ resolve, reject }));
  `);
  // The start of main.js: the translation pass, then the dashboard.
  win.run("I18N.apply(); setupDashboard(); refreshBannerChampion();");
  // The live augment selection asked for its snapshot at load; the backend
  // has none.
  await flush();
  const boot = win.run("pending").find((call) => call.command === "get_augment_selection_snapshot");
  if (boot) boot.resolve(null);
  await flush();
  win.__bootWrites = plain(writes);
  win.__bootLogs = plain(win.run("logLines"));
  win.run("invokeLog.length = 0; pending.length = 0; logLines.length = 0; epochs = { panel: 0, matchups: 0, gold: 0, mayhem: 0, drawer: 0, order: 0 };");
  writes.length = 0;
  return win;
}

// The catalog the page holds, for the Rust side to build the same one.
async function catalogOf() {
  const win = await makeWindow({});
  const LolData = win.run("LolData");
  const real = {
    version: VERSION,
    champions: plain(Object.fromEntries(Object.entries(LolData.champs).map(([id, champ]) => [id, { slug: champ.slug, name: champ.name, title: champ.title, abilities: champ.abilities }]))),
    runes: plain(LolData.runes),
    runeTrees: plain(LolData.runeTrees),
    spells: plain(LolData.spells),
  };
  win.close();
  return real;
}

async function installCatalog(win) {
  win.__documents = {
    championFull: { version: VERSION, data: Object.fromEntries(Object.entries(CHAMPIONS).map(([slug, [key, name]]) => [slug, { key, id: slug, name, title: "", spells: [] }])) },
    runesReforged: structuredClone(RUNES_REFORGED),
    summoner: { version: VERSION, data: SPELLS },
  };
  await win.run(`(() => {
    LolData.version = ${JSON.stringify(VERSION)};
    LolData.loadVersion = () => Promise.resolve(${JSON.stringify(VERSION)});
    LolData.requestedLocale = () => "en_US";
    LolData.fetchJson = (url) => Promise.resolve(structuredClone(window.__documents[url.split("/").pop().replace(".json", "")]));
    return LolData.loadMeta();
  })()`);
  const LolData = win.run("LolData");
  const normalized = LolData.normalizeItemData(structuredClone(ITEMS.dataDragon), structuredClone(ITEMS.evidence), VERSION, "en_US");
  LolData.items = normalized.items;
  LolData.nameIndex = normalized.nameIndex;
  LolData.itemVersion = VERSION;
  LolData.localeFile = "en_US";
}

// The statements of onI18nApply that touch the live tab.
function setLang(win, lang) {
  win.AppStorage.setItem("uiLang_v1", lang);
  win.run(`
    I18N.apply();
    applyElementVisibility();
    renderLiveComp();
    renderDraftMatchups();
    if (lastDraftIntel) {
      renderTrinketWards(lastDraftPosition, lastDraftIntel.enemy);
      maybeRenderLevelPlan(liveRecSeq);
    }
    if (lastRec && typeof renderLiveBuildVariants === "function") renderLiveBuildVariants(lastRec);
    renderLiveMayhem(lastLive);
    if (liveTabVisible()) renderLiveMatchups();
    if (lastSyn) renderSynergies(lastSyn);
    refreshBannerMatchup();
    refreshBannerChampion();
  `);
}

const CARD_IDS = ["live-runes-card", "live-skills-card", "live-matchups", "live-card", "live-spells-card", "live-power-card", "live-mayhem"];

// The focused element as a stable name: its id, or the card and the class of
// the control inside it.
function focusName(win) {
  const active = win.document.activeElement;
  if (!active || active === win.document.body) return "body";
  if (active.id) return `#${active.id}`;
  const card = active.closest("[data-reorder]");
  const widget = active.closest(".drawer-widget");
  if (card) return `${card.dataset.reorder} .${[...active.classList].join(".")}`;
  if (widget) return `drawer ${widget.dataset.id}`;
  if (active.closest("#dashboard-toast")) return "toast button";
  return `${active.localName}.${[...active.classList].join(".")}`;
}

function semanticState(win) {
  const doc = win.document;
  const column = (side) => [...doc.querySelectorAll(`#live-rec [data-live-column="${side}"] > [data-reorder]`)].map((card) => card.dataset.reorder);
  return {
    editMode: doc.body.classList.contains("edit-mode"),
    left: column("left"),
    right: column("right"),
    hidden: Object.fromEntries(CARD_IDS.map((id) => [id, doc.getElementById(id).hidden])),
    board: doc.getElementById("live-rec").hidden,
    empty: doc.getElementById("live-empty").hidden,
    drawer: doc.getElementById("customize-drawer").hidden,
    toast: doc.getElementById("dashboard-toast").hidden,
    hosts: Object.fromEntries(["live-champ", "live-time", "live-gold"].map((id) => [id, doc.getElementById(id).textContent])),
    focus: focusName(win),
    tab: doc.querySelector(".tab.active")?.dataset.tab ?? null,
  };
}

function element(win, selector, label) {
  const node = win.document.querySelector(selector);
  if (!node) throw new Error(`step ${label}: no element ${selector}`);
  return node;
}

function pointer(win, type, x, y) {
  const event = new win.Event(type, { bubbles: true, cancelable: true });
  event.clientX = x;
  event.clientY = y;
  event.pointerId = 1;
  return event;
}

function record(win, label, invokes, writes, logs) {
  const doc = win.document;
  return {
    step: label,
    board: lines(doc.getElementById("live-rec")),
    compat: ["live-rec-meta", "live-source", "live-items", "live-act-save"].flatMap((id) => lines(doc.getElementById(id))),
    empty: lines(doc.getElementById("live-empty")),
    drawer: lines(doc.getElementById("customize-drawer")),
    toast: lines(doc.getElementById("dashboard-toast")),
    button: lines(doc.getElementById("customize-btn")),
    state: semanticState(win),
    epochs: plain(win.run("epochs")),
    invokes,
    writes,
    logs,
    waits: { meta: win.run("metaWaits.length"), items: win.run("itemWaits.length") },
  };
}

async function runSteps(spec) {
  const win = await makeWindow(spec);
  // The start of the page: setupDashboard over the stored layout.
  const out = [record(win, "boot", [], win.__bootWrites, win.__bootLogs)];
  let invokeMark = 0;
  try {
    for (const [index, step] of spec.steps.entries()) {
      const label = `${index}:${step.op}`;
      win.__writes.length = 0;
      win.run("logLines.length = 0; selected.length = 0;");
      const emit = (name, payload) => {
        win.__payload = inWin(win, payload);
        win.run(`for (const fn of handlers[${JSON.stringify(name)}] || []) fn({ payload: window.__payload });`);
      };
      switch (step.op) {
        case "phase": emit("gameflow", { phase: step.phase }); break;
        case "select": emit("champ-select", step.payload); break;
        case "live": emit("live", step.payload); break;
        case "event": emit(step.name, step.payload); break;
        case "answer": {
          const call = win.run("pending")[step.call];
          if (!call) throw new Error(`step ${label}: no invoke #${step.call}`);
          if ("err" in step) call.reject(step.err); else call.resolve(inWin(win, step.ok));
          break;
        }
        case "meta": {
          const wait = win.run("metaWaits")[step.n];
          if (!wait) throw new Error(`step ${label}: no meta wait #${step.n}`);
          if ("err" in step) wait.reject(new win.Error(step.err)); else wait.resolve();
          break;
        }
        case "items": {
          const wait = win.run("itemWaits")[step.n];
          if (!wait) throw new Error(`step ${label}: no item wait #${step.n}`);
          if ("err" in step) wait.reject(new win.Error(step.err)); else wait.resolve();
          break;
        }
        // The Champions tab finished a recommendation (the tail of
        // loadRecommendations): it keeps it as lastRec and hands it to the
        // live panel.
        case "browse":
          win.__browse = inWin(win, step);
          win.run(`
            recChampId = window.__browse.championId;
            lastRec = compatibleRecommendation(window.__browse.rec, browseDataContext(recChampId));
            lastRecChampObj = LolData.champs[recChampId];
            // renderRecommendations ends with applyElementVisibility.
            applyElementVisibility();
            renderLivePanel(lastRec, lastRecChampObj);
          `);
          break;
        // The Champions tab drew its synergies.
        case "syn": win.__syn = inWin(win, step.syn); win.run("renderSynergies(window.__syn);"); break;
        case "lang": setLang(win, step.lang); break;
        case "visible":
          win.__hidden = !step.on;
          win.document.dispatchEvent(new win.Event("visibilitychange"));
          break;
        case "tab": element(win, `.tab[data-tab="${step.tab}"]`, label).click(); break;
        case "click": element(win, step.selector, label).click(); break;
        case "focus": element(win, step.selector, label).focus(); break;
        case "key": {
          const target = step.selector ? element(win, step.selector, label) : (win.document.activeElement || win.document.body);
          target.dispatchEvent(new win.KeyboardEvent("keydown", { key: step.key, shiftKey: !!step.shift, bubbles: true, cancelable: true }));
          break;
        }
        case "drag": {
          const handle = element(win, `[data-reorder="${step.card}"] .card-drag-handle`, label);
          const [x, y] = step.from;
          handle.dispatchEvent(pointer(win, "pointerdown", x, y));
          for (const [px, py] of step.path) win.dispatchEvent(pointer(win, "pointermove", px, py));
          win.dispatchEvent(pointer(win, step.cancel ? "pointercancel" : "pointerup", 0, 0));
          break;
        }
        // One time line for the page timers and `performance.now()`.
        case "timers": win.__perf += step.ms; win.__advance(step.ms); break;
        case "store":
          if (step.value === null) win.AppStorage.removeItem(step.key);
          else win.AppStorage.setItem(step.key, step.value);
          break;
        default: throw new Error(`unknown op ${step.op}`);
      }
      await flush();
      await flush();
      await flush();
      const invokes = plain(win.run("invokeLog")).slice(invokeMark).map((call) => ({ command: call.command, args: call.args }));
      invokeMark += invokes.length;
      out.push(record(win, label, invokes, plain(win.__writes), plain(win.run("logLines"))));
    }
  } finally {
    win.close();
  }
  return out;
}

// ---- fixtures --------------------------------------------------------------

// The storage seed of tools/preview/mock-bootstrap.js (`seedStorage`): the
// picked champion and its favourite build.
function seed(championId, champion, items, extra = {}) {
  return {
    currentChamp: JSON.stringify({ id: championId, name: champion }),
    builds_v2: JSON.stringify({
      default: { builds: [{ name: "Preview Build", items, off: [] }], active: 0 },
      perChamp: { [championId]: { builds: [{ name: "Preview Build", items, off: [], fav: true }], active: 0 } },
    }),
    ...extra,
  };
}

// The recommendation of tools/preview/mock-bootstrap.js (`recommendation`).
function rec(championId, position, over = {}) {
  const jinx = championId === 222;
  const pos = position && position !== "AUTO" ? position : (jinx ? "ADC" : "MID");
  const modeCore = {
    ARAM: [
      { ids: [6631, 3073, 6333], winRate: 116 / 183, games: 183 },
      { ids: [6631, 3073, 3065], winRate: 29 / 42, games: 42 },
      { ids: [3074, 3073, 6333], winRate: 12 / 23, games: 23 },
      { ids: [6631, 3073, 6610], winRate: 7 / 21, games: 21 },
    ],
    ARENA: [
      { ids: [223153, 223073, 226333], winRate: 300 / 496, games: 496 },
      { ids: [223074, 223153, 223073], winRate: 227 / 402, games: 402 },
      { ids: [223153, 223074, 226333], games: 282 },
    ],
  }[pos] || null;
  return {
    provider: "Preview",
    championId,
    context: { championId, queue: ["ARAM", "MAYHEM", "ARENA"].includes(pos) ? pos : "SR", position: pos, region: "GLOBAL", tier: "emerald", patch: VERSION },
    position: pos,
    patch: VERSION,
    runePages: [{
      runes: jinx ? [8005, 8009, 9104, 8014] : [8112, 8126, 8137, 8135],
      secondary: jinx ? [8126, 8137] : [8009, 8014],
      shards: [5005, 5008, 5011], winRate: 0.538, pickRate: 0.41, games: 8200,
    }, {
      runes: jinx ? [8112, 8126, 8137, 8135] : [8005, 8009, 9104, 8014],
      secondary: jinx ? [8009, 8014] : [8126, 8137],
      shards: [5005, 5008, 5011], winRate: 0.512, pickRate: 0.33, games: 6100,
    }],
    spells: [
      { ids: jinx ? [4, 7] : [4, 14], pickRate: 0.68, winRate: 0.534, games: 12500 },
      { ids: jinx ? [4, 14] : [4, 12], pickRate: 0.27, winRate: 0.549, games: 4970 },
    ],
    skills: { priority: ["Q", "W", "E"], order: ["Q", "W", "E", "Q", "Q", "R"], winRate: 0.52, games: 12500 },
    starter: [{ ids: [jinx ? 1055 : 1052], winRate: 0.51, games: 9000 }],
    core: modeCore || [
      { ids: jinx ? [3032, 3031, 3085] : [6653, 3020, 3089], winRate: 0.54, games: 8000 },
      { ids: jinx ? [6672, 3094, 3036] : [3003, 3020, 3089], winRate: 0.517, games: 4300 },
    ],
    boots: [{ ids: [jinx ? 3006 : 3020], winRate: 0.52, games: 6000 }],
    prism: pos === "ARENA" ? [{ ids: [447100], winRate: 0.56, games: 1200 }] : [],
    late: jinx ? [3032, 3031, 3085] : [6653, 3089],
    ...over,
  };
}

function syn(position) {
  const row = (championId, winRate, games) => ({ championId, position, winRate, games });
  return {
    position, synergies: [],
    favored: [row(86, 0.552, 8420), row(64, 0.541, 7350), row(157, 0.536, 6280), row(15, 0.529, 5190)],
    counters: [row(55, 0.461, 9140), row(51, 0.468, 8060), row(40, 0.474, 6970), row(222, 0.481, 5880)],
    matchups: [row(55, 0.461, 9140), row(86, 0.552, 8420), row(51, 0.468, 8060), row(64, 0.541, 7350)],
  };
}

function role(position) {
  return ({ TOP: "TOP", JUNGLE: "JUNGLE", MID: "MID", MIDDLE: "MID", ADC: "ADC", BOTTOM: "ADC", SUPPORT: "SUPPORT", UTILITY: "SUPPORT" })[String(position || "").toUpperCase()] || null;
}
function championSelect(championId, name, position, enemies, extra = {}) {
  const lane = role(position);
  return {
    championId, name, mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, role: lane, position: lane,
    enemies: enemies.map((enemy) => ({ championId: enemy.championId, name: enemy.name })),
    enemyPositions: enemies.map((enemy) => ({ championId: enemy.championId, name: enemy.name, position: role(enemy.position) })),
    allies: [],
    ...extra,
  };
}
const AHRI_SELECT = championSelect(103, "Ahri", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]);

// The recorded live snapshots of the preview scenarios.
const liveOf = (name) => scenario(name).find(([event, payload]) => event === "live" && payload.inGame)[1];
const selectionOf = (name) => scenario(name).find(([event]) => event === "augment-selection")[1];
const JINX_LIVE = liveOf("ingame-jinx");
const AHRI_LIVE = liveOf("ingame-gold-short");
const ARENA_LIVE = liveOf("ingame-augment-choice");
const MAYHEM_LIVE = liveOf("ingame-aram-mayhem");
const ARENA_SELECTION = selectionOf("ingame-augment-choice");
const MAYHEM_SELECTION = selectionOf("ingame-aram-mayhem");
const ahriLive = (over = {}) => ({ ...AHRI_LIVE, ...over });
const jinxLive = (over = {}) => ({ ...JINX_LIVE, ...over });

// The live recommendation chain of a running Ahri game: meta, the
// recommendation (invoke 0), the items, the synergies (invoke 1).
const ahriLiveChain = [
  { op: "meta", n: 0 },
  { op: "answer", call: 0, ok: rec(103, "MID") },
  { op: "items", n: 0 },
  { op: "answer", call: 1, ok: syn("MID") },
];

const AHRI_BUILD = seed(103, "Ahri", [6653, 3020, 3089]);
const JINX_BUILD = seed(222, "Jinx", [3032, 3006, 3031, 3085]);
const PRO_FAV = {
  ...seed(103, "Ahri", [6653, 3020, 3089]),
  builds_v2: JSON.stringify({
    default: { builds: [{ name: "Preview Build", items: [6653], off: [] }], active: 0 },
    perChamp: { 103: { builds: [{ name: "Pro: Faker", items: [6655, 3020, 4645], off: [], fav: true, src: "ProBuild",
      pro: { name: "Faker", runes: { primary: [8112, 8139, 8138, 8135], secondary: [8226, 8210], shards: [5008, 5008, 5001] }, spells: [4, 14], skillOrder: ["Q", "E", "W", "Q", "Q", "R", "Q", "W", "Q", "W", "R", "W", "W", "E", "E", "R", "E", "E"], finalBuild: [6655, 3020, 4645] } }], active: 0 } },
  }),
};

const scenarios = [
  // The board without a game: the empty hint and its two buttons.
  ["empty-state-and-its-buttons", [{ op: "click", selector: "#live-browse-champions" }, { op: "tab", tab: "live" }, { op: "click", selector: "#live-open-builds" }, { op: "tab", tab: "live" }]],
  // The Champions tab's recommendation fills the board outside a match.
  ["browse-ahri-fills-the-board", [{ op: "browse", championId: 103, rec: rec(103, "MID") }, { op: "syn", syn: syn("MID") },
    { op: "click", selector: "#live-rune-head .loadout-keychip:nth-child(2)" }, { op: "click", selector: "#live-rune-head .loadout-keychip:nth-child(2)" }]],
  ["browse-ahri-in-german", [{ op: "browse", championId: 103, rec: rec(103, "MID") }], { lang: "de" }],
  ["browse-then-language-switch-keeps-the-old-texts", [{ op: "browse", championId: 103, rec: rec(103, "MID") }, { op: "lang", lang: "ko" }, { op: "lang", lang: "fr" }]],
  ["browse-aram-has-variants-and-no-runes", [{ op: "browse", championId: 103, rec: rec(103, "ARAM") }, { op: "lang", lang: "de" }],
    { store: { mode_v1: "aram" }, recPos: "ARAM" }],
  ["browse-arena-drops-the-win-rates", [{ op: "browse", championId: 103, rec: rec(103, "ARENA") }], { store: { mode_v1: "arena" }, recPos: "ARENA" }],
  ["browse-mayhem-draws-no-arrows", [{ op: "browse", championId: 103, rec: rec(103, "ARAM", { context: { championId: 103, queue: "MAYHEM", position: "MAYHEM", region: "GLOBAL", tier: "all", patch: VERSION }, position: "MAYHEM" }) }],
    { store: { mode_v1: "mayhem" }, recPos: "MAYHEM" }],
  ["browse-a-thin-recommendation-hides-its-cards", [{ op: "browse", championId: 103, rec: rec(103, "MID", { runePages: [], spells: [], skills: { priority: [], order: [] }, core: [], late: [] }) },
    { op: "browse", championId: 103, rec: rec(103, "MID", { spells: [{ ids: [4, 14] }], core: [{ ids: [6653] }], late: [9999] }) }]],
  ["browse-a-pro-favourite-switches-the-source", [{ op: "browse", championId: 103, rec: rec(103, "MID") },
    { op: "click", selector: "#live-source .live-src-btn" }, { op: "click", selector: "#live-source .live-src-btn:nth-child(2)" }], { store: PRO_FAV }],
  // The running match: champ select, the live recommendation, the matchups.
  ["champ-select-fills-the-board-from-the-live-chain", [{ op: "phase", phase: "ChampSelect" }, { op: "select", payload: AHRI_SELECT },
    { op: "answer", call: 0, ok: null }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: rec(103, "MID") }, { op: "items", n: 0 }, { op: "answer", call: 2, ok: syn("MID") },
    { op: "answer", call: 2, ok: syn("MID") }]],
  ["a-late-live-recommendation-of-the-previous-pick-is-dropped", [{ op: "phase", phase: "ChampSelect" }, { op: "select", payload: AHRI_SELECT }, { op: "meta", n: 0 },
    { op: "select", payload: championSelect(84, "Akali", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 1, ok: rec(103, "MID") }, { op: "answer", call: 1, err: "late" }, { op: "meta", n: 1 }, { op: "answer", call: 3, ok: rec(84, "MID") }, { op: "items", n: 0 }]],
  ["in-game-ahri-next-buy-and-gold", [{ op: "live", payload: ahriLive() }, ...ahriLiveChain,
    { op: "live", payload: ahriLive({ gold: 900.6, gameTime: 61 }) }, { op: "live", payload: ahriLive({ gold: 900.6, gameTime: 62 }) },
    { op: "live", payload: ahriLive({ gold: 3400, items: [1058], gameTime: 300 }) }, { op: "live", payload: { inGame: false } }], { store: AHRI_BUILD }],
  ["in-game-jinx-the-tight-look", [{ op: "event", name: "gameflow", payload: { phase: "InProgress" } }, { op: "live", payload: jinxLive() },
    { op: "meta", n: 0 }, { op: "answer", call: 0, ok: rec(222, "ADC") }, { op: "items", n: 0 }, { op: "answer", call: 1, ok: syn("ADC") }], { store: JINX_BUILD }],
  ["in-game-language-switch", [{ op: "live", payload: ahriLive() }, ...ahriLiveChain, { op: "lang", lang: "de" }, { op: "live", payload: ahriLive({ gameTime: 70 }) }], { store: AHRI_BUILD }],
  ["have-it-skips-to-the-next-whole-item", [{ op: "live", payload: ahriLive() }, { op: "click", selector: "#next-skip" }, { op: "click", selector: "#next-skip" }, { op: "click", selector: "#next-skip" }], { store: AHRI_BUILD }],
  ["have-it-finishes-a-manual-target", [{ op: "live", payload: ahriLive() }, { op: "click", selector: "#next-skip" }],
    { store: { ...AHRI_BUILD, targetMode_v1: "manual", flexTarget_v1: "3135" } }],
  // Ticket hand-over: the lifecycle writes of the live listener.
  ["a-new-game-clears-the-skips-of-the-last-one", [{ op: "live", payload: ahriLive() }, { op: "live", payload: ahriLive({ gameTime: 80 }) }],
    { store: { ...AHRI_BUILD, skips_v1: "[6653]" } }],
  ["the-live-champion-replaces-the-stored-pick", [{ op: "live", payload: jinxLive() }, { op: "live", payload: jinxLive({ gameTime: 1400 }) }],
    { store: { ...JINX_BUILD, currentChamp: JSON.stringify({ id: 103, name: "Ahri" }) } }],
  ["buying-the-manual-target-returns-to-the-build", [{ op: "live", payload: ahriLive({ items: [] }) }, { op: "live", payload: ahriLive({ items: [3089] }) }, { op: "live", payload: ahriLive({ items: [3089], gameTime: 90 }) }],
    { store: { ...AHRI_BUILD, targetMode_v1: "manual", flexTarget_v1: "3089" } }],
  // An id the item table does not know is no legal target, but owning it
  // still ends the manual mode; the log names it as the page does.
  ["an-unknown-manual-target-ends-when-it-is-owned", [{ op: "live", payload: ahriLive({ items: [] }) }, { op: "live", payload: ahriLive({ items: [3135] }) }],
    { store: { ...AHRI_BUILD, targetMode_v1: "manual", flexTarget_v1: "3135" } }],
  ["a-bought-recipe-tree-credits-the-manual-component", [{ op: "live", payload: ahriLive({ items: [] }) }, { op: "live", payload: ahriLive({ items: [6653] }) }],
    { store: { ...AHRI_BUILD, targetMode_v1: "manual", flexTarget_v1: "1052" } }],
  ["an-illegal-manual-target-falls-back-to-the-build", [{ op: "live", payload: ahriLive() }], { store: { ...AHRI_BUILD, targetMode_v1: "manual", flexTarget_v1: "223153" } }],
  ["no-build-hides-the-next-buy", [{ op: "live", payload: ahriLive() }]],
  // Visibility: hidden ticks skip the matchups and the Mayhem card.
  ["a-hidden-live-tab-catches-up-on-return", [{ op: "tab", tab: "profile" }, { op: "live", payload: ahriLive() }, ...ahriLiveChain, { op: "live", payload: ahriLive({ gameTime: 70 }) }, { op: "tab", tab: "live" },
    { op: "visible", on: false }, { op: "live", payload: ahriLive({ gameTime: 71 }) }, { op: "visible", on: true }], { store: AHRI_BUILD }],
  // The Mayhem card: the offers of the running game and the picks after it.
  ["mayhem-offers-of-the-running-game", [{ op: "live", payload: { ...ARENA_LIVE } }, { op: "event", name: "augment-selection", payload: ARENA_SELECTION },
    { op: "live", payload: { ...ARENA_LIVE, gameTime: ARENA_LIVE.gameTime + 1 } }, { op: "timers", ms: 1500 }, { op: "live", payload: { inGame: false } }], { store: { mayhemTier_v1: "1" } }],
  ["mayhem-offers-need-the-same-game", [{ op: "live", payload: { ...ARENA_LIVE, gameId: 900099 } }, { op: "event", name: "augment-selection", payload: ARENA_SELECTION },
    { op: "live", payload: { ...ARENA_LIVE, gameId: null } }, { op: "live", payload: { ...ARENA_LIVE } }], { store: { mayhemTier_v1: "1" } }],
  ["mayhem-offers-need-the-switch", [{ op: "live", payload: { ...ARENA_LIVE } }, { op: "event", name: "augment-selection", payload: ARENA_SELECTION },
    { op: "store", key: "mayhemTier_v1", value: "1" }, { op: "live", payload: { ...ARENA_LIVE } }]],
  ["mayhem-picks-after-the-game", [{ op: "live", payload: { ...MAYHEM_LIVE } }, { op: "event", name: "augment-selection", payload: MAYHEM_SELECTION },
    { op: "live", payload: { inGame: false } },
    { op: "event", name: "augment-picks", payload: { mode: "mayhem", gameId: 900022, players: [{ name: "Other", champion: "Zed", championId: 238, local: false, ids: [1], names: ["Other augment"] }] } },
    { op: "event", name: "augment-picks", payload: { mode: "mayhem", gameId: 900022, players: [{ name: "Zeptarus", champion: "Ahri", championId: 103, local: true, ids: [1041, 1042], names: ["Game A selected augment", null] }] } },
    { op: "event", name: "augment-picks", payload: { mode: "mayhem", gameId: 1, players: [{ name: "Zeptarus", champion: "Ahri", championId: 103, local: true, ids: [7], names: ["Late"] }] } },
    { op: "lang", lang: "de" },
    { op: "live", payload: { ...MAYHEM_LIVE, gameId: 900023, sessionKey: "s2", contextGeneration: 2 } }], { store: { mayhemTier_v1: "1" } }],
  ["arena-picks-name-the-mode", [{ op: "live", payload: { ...ARENA_LIVE } }, { op: "live", payload: { inGame: false } },
    { op: "event", name: "augment-picks", payload: { mode: "arena", gameId: 900021, players: [{ name: "Zeptarus", champion: "Ahri", championId: 103, local: true, ids: [52, 171] }] } }], { store: { mayhemTier_v1: "1" } }],
  // The customize drawer.
  ["customize-open-hide-restore-close", [{ op: "browse", championId: 103, rec: rec(103, "MID") },
    { op: "focus", selector: "#customize-btn" }, { op: "click", selector: "#customize-btn" },
    { op: "click", selector: '[data-reorder="live-skills-card"] .card-remove-btn' },
    { op: "click", selector: '[data-reorder="live-spells-card"] .card-remove-btn' },
    { op: "click", selector: '.drawer-widget[data-id="live-skills-card"] button' },
    { op: "click", selector: "#close-drawer-btn" }]],
  ["customize-keyboard-moves", [{ op: "browse", championId: 103, rec: rec(103, "MID") }, { op: "click", selector: "#customize-btn" },
    { op: "click", selector: '[data-reorder="live-power-card"] .card-move-up' },
    { op: "click", selector: '[data-reorder="live-power-card"] .card-move-up' },
    { op: "click", selector: '[data-reorder="live-runes-card"] .card-move-up' },
    { op: "click", selector: '[data-reorder="live-runes-card"] .card-move-down' },
    { op: "click", selector: '[data-reorder="live-matchups"] .card-move-down' },
    { op: "key", key: "Escape", selector: "#close-drawer-btn" }]],
  ["customize-moves-only-in-edit-mode", [{ op: "browse", championId: 103, rec: rec(103, "MID") },
    { op: "click", selector: '[data-reorder="live-power-card"] .card-move-up' }, { op: "click", selector: '[data-reorder="live-power-card"] .card-remove-btn' },
    { op: "drag", card: "live-power-card", from: [450, 240], path: [[50, 10]] }]],
  ["customize-drag-across-columns", [{ op: "browse", championId: 103, rec: rec(103, "MID") }, { op: "click", selector: "#customize-btn" },
    { op: "drag", card: "live-matchups", from: [50, 240], path: [[52, 241], [560, 30]] },
    { op: "drag", card: "live-runes-card", from: [50, 10], path: [[540, 280]] },
    { op: "drag", card: "live-card", from: [50, 10], path: [[51, 11]] },
    { op: "drag", card: "live-spells-card", from: [550, 110], path: [[40, 40]], cancel: true },
    { op: "click", selector: "#close-drawer-btn" }]],
  ["customize-toast-undo-and-expiry", [{ op: "browse", championId: 103, rec: rec(103, "MID") }, { op: "click", selector: "#customize-btn" },
    { op: "click", selector: '[data-reorder="live-power-card"] .card-move-up' }, { op: "timers", ms: 4000 },
    { op: "click", selector: '[data-reorder="live-runes-card"] .card-remove-btn' }, { op: "click", selector: "#dashboard-toast button" },
    { op: "timers", ms: 5000 }, { op: "click", selector: '[data-reorder="live-card"] .card-remove-btn' }, { op: "timers", ms: 5001 }]],
  ["customize-escape-from-outside-and-tab-trap", [{ op: "click", selector: "#customize-btn" },
    { op: "key", key: "Tab", selector: "#close-drawer-btn" }, { op: "key", key: "Tab", shift: true, selector: "#close-drawer-btn" },
    { op: "click", selector: '[data-reorder="live-card"] .card-remove-btn' }, { op: "focus", selector: '.drawer-widget[data-id="live-card"] button' },
    { op: "key", key: "Tab", selector: '.drawer-widget[data-id="live-card"] button' },
    { op: "focus", selector: "#live-browse-champions" }, { op: "key", key: "Escape", selector: "#live-browse-champions" }]],
  ["customize-closes-when-the-tab-changes", [{ op: "click", selector: "#customize-btn" }, { op: "click", selector: '[data-reorder="live-card"] .card-remove-btn' },
    { op: "tab", tab: "builds" }, { op: "tab", tab: "live" }, { op: "click", selector: "#customize-btn" }, { op: "lang", lang: "de" }]],
  ["customize-reset-from-the-settings", [{ op: "browse", championId: 103, rec: rec(103, "MID") },
    { op: "click", selector: "#layout-reset" }, { op: "click", selector: "#dashboard-toast button" }],
    { store: { liveLayout_v1: JSON.stringify(["live-power-card", "live-card", "live-runes-card"]), liveHidden_v1: JSON.stringify(["live-skills-card"]) } }],
  ["a-stored-layout-applies-at-start", [{ op: "browse", championId: 103, rec: rec(103, "MID") }, { op: "click", selector: "#customize-btn" }],
    { store: { liveLayout_v1: JSON.stringify(["live-spells-card", "nope", "live-spells-card", "live-card", "live-mayhem"]), liveHidden_v1: JSON.stringify(["live-runes-card", "unknown-card"]) } }],
  ["a-corrupt-stored-layout-falls-back", [{ op: "browse", championId: 103, rec: rec(103, "MID") }],
    { store: { liveLayout_v1: "{not json", liveHidden_v1: "[oops" } }],
  ["the-edit-mode-shows-empty-cards", [{ op: "click", selector: "#customize-btn" }, { op: "click", selector: "#customize-btn" }]],
  ["the-next-buy-follows-the-hidden-choice", [{ op: "live", payload: ahriLive() }, { op: "click", selector: "#customize-btn" },
    { op: "click", selector: '[data-reorder="live-card"] .card-remove-btn' }, { op: "click", selector: "#close-drawer-btn" },
    { op: "live", payload: ahriLive({ gameTime: 70 }) }], { store: AHRI_BUILD }],
];

const cases = [
  { id: "catalog", fn: "Date.__liveBoardOracle", args: [{ catalog: true }] },
  ...scenarios.map(([id, steps, options = {}]) => ({ id, fn: "Date.__liveBoardOracle", args: [{ ...options, steps }] })),
];
for (const caseDef of cases) caseDef.args = JSON.parse(JSON.stringify(caseDef.args));

const results = new Map();
for (const caseDef of cases) {
  try {
    const spec = caseDef.args[0];
    results.set(caseDef.id, plain(spec.steps ? await runSteps(spec) : await catalogOf()));
  } catch (error) {
    throw new Error(`oracle case ${caseDef.id}: ${error.message}`, { cause: error });
  }
}
const byArgs = new Map(cases.map((caseDef) => [JSON.stringify(caseDef.args[0]), results.get(caseDef.id)]));
FixedDate.__liveBoardOracle = (spec) => byArgs.get(JSON.stringify(spec));

export default {
  module: "live_board",
  scripts: [],
  cases,
};
