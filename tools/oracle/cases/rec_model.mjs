// Golden cases for the `rec_model` module of companion-core: the champion
// detail page of the Champs tab (the right column of `#tab-recs`) as the old
// ui/main.js renders it — loading chain, recommendation sections, rune board,
// skill order, item rows, variants, item tiers, visibility per mode and per
// element, the head and the data line, matchups, the ProBuilds list window,
// the Auto-Import arguments and "Save as build".
//
// main.js binds the whole DOM at load time, so it cannot run whole. Like
// cases/champs_model.mjs this module builds a jsdom window over the real
// ui/index.html markup, loads the real shared.js, dom.js, i18n.js and
// probuilds.js, and evaluates the regions of main.js under test, cut out at
// their source markers. A moved marker fails the import loudly, so the oracle
// never records a stub. Only the functions the page reaches from outside the
// right column (the live board, the banner, the builds manager, the tab
// router) are replaced by recorders.
//
// The catalog is the real one: the committed runesReforged.json of patch
// 16.18.1 goes through the running `LolData.loadMeta` together with a small
// championFull/summoner document, and the item table is `normalizeItemData`
// over the committed preview item fixture. The `catalog` case records what the page
// holds, so the Rust test builds the same catalog from it.
//
// Ops (the first argument of `Date.__recModelOracle`):
//   catalog   the installed catalog (champions, flat rune index, trees, spells)
//   render    renderRecommendations(rec, champ) on a prepared page, then the
//             scripted steps (variant click, rune tab click, second render,
//             language switch, element toggle, hide button), projected
//   head      updateRecChampionHead(rec) after a champion pick
//   compat    compatibleRecommendation(rec, browseDataContext())
//   matches   recommendationMatches(rec, browseDataContext())
//   context   browseDataContext() and both dataContextKey forms
//   synergies renderSynergies(syn), optionally followed by a language switch
//   pro       renderProBuilds(pb) and toggle clicks on #rec-probuilds-toggle
//   import    a click on #btn-auto-import with lastRec/lastRecChampObj set
//   adopt     adoptBuild(rec, core) over a stored builds_v2
//   chain     a scripted loadRecommendations: held meta, provider, item,
//             ProBuilds and synergy answers, context changes in between
//   banner    resolveBannerChampion(): the champion of the topbar `#champ`
//             from the live game, the champ select, the last pick and the
//             profile, as the topbar text shows it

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
const INDEX_HTML = read("index.html");
const ITEMS = JSON.parse(readFileSync(join(UI_DIR, "tests", "fixtures", "items-preview-16.18.1.json"), "utf8"));
const RUNES_REFORGED = JSON.parse(readFileSync(join(ROOT, "crates", "companion-backend", "tests", "fixtures", "runes_reforged_16.18.1_en_US.json"), "utf8"));
const VERSION = "16.18.1";

// The text between two markers; either marker missing is an error.
function between(source, start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw new Error(`oracle slice markers moved: ${start} .. ${end}`);
  return source.slice(from, to);
}

const SLICES = {
  // recPos, recSeq, lastRec, browseDataContext, dataContextKey,
  // recommendationMode, compatibleRecommendation, recommendationMatches.
  state: between(MAIN, 'let recPos = "AUTO";', "// Rank filter (Ranked Solo/Duo), default Emerald+."),
  recDefaults: between(MAIN, "function recTier() {", "function trendsPositionFor("),
  ranks: between(MAIN, "const rankCrest = ", "const tierDD = createIconDropdown("),
  visibility: between(MAIN, "function recElementOn(elem) {", "// Preload champion meta."),
  // Head, data line, provenance, the action buttons, the empty state, the
  // loading chain and every section renderer down to the variants.
  page: between(MAIN, "// Action bar above the recommendation.", "function renderLiveBuildVariants("),
  matchups: between(MAIN, "function scopedMatchupData(", "let lastMatchupSig = null;"),
  synergies: between(MAIN, "function renderSynergies(syn) {", "// Save a pro build as a favorite"),
  adopt: between(MAIN, "// Adopt the recommended build:", "let ownedIds = [];"),
  autoImport: between(MAIN, '// Auto-import button: send runes and spells', "function renderBuild() {"),
  customize: between(MAIN, "// Customize button toggles edit mode:", "// Restore the last chosen champion"),
  replaceTokens: between(read("profile-view.js"), "function replaceTokens(", "// Compact, localized number format"),
  banner: between(MAIN, "// Resolve the banner champion through the fallback chain:", "// Refresh the whole banner:"),
  lastChamp: between(MAIN, "function getLastChamp() {", "function getFavChamps() {"),
};

// The body of index.html, scripts left out (they never run here anyway).
const PAGE = INDEX_HTML.replace(/<script[\s\S]*?<\/script>/g, "");

const REAL_CHAMPIONS = {
  Ahri: { key: "103", id: "Ahri", name: "Ahri", title: "the Nine-Tailed Fox", spells: ["AhriQ.png", "AhriW.png", "AhriE.png", "AhriR.png"] },
  Jinx: { key: "222", id: "Jinx", name: "Jinx", title: "the Loose Cannon", spells: ["JinxQ.png", "JinxW.png", "JinxE.png", "JinxR.png"] },
  Nautilus: { key: "111", id: "Nautilus", name: "Nautilus", title: "the Titan of the Depths", spells: ["NautilusAnchorDrag.png", "NautilusPiercingGaze.png", "NautilusSplashZone.png", "NautilusGrandLine.png"] },
  // Without championFull ability files: the skill grid falls back to letters.
  Garen: { key: "86", id: "Garen", name: "Garen", title: "The Might of Demacia", spells: [] },
  LeeSin: { key: "64", id: "LeeSin", name: "Lee Sin", title: "the Blind Monk", spells: [] },
  Yasuo: { key: "157", id: "Yasuo", name: "Yasuo", title: "the Unforgiven", spells: [] },
  Sivir: { key: "15", id: "Sivir", name: "Sivir", title: "the Battle Mistress", spells: [] },
  Katarina: { key: "55", id: "Katarina", name: "Katarina", title: "the Sinister Blade", spells: [] },
  Caitlyn: { key: "51", id: "Caitlyn", name: "Caitlyn", title: "the Sheriff of Piltover", spells: [] },
  Janna: { key: "40", id: "Janna", name: "Janna", title: "the Storm's Fury", spells: [] },
  Lulu: { key: "117", id: "Lulu", name: "Lulu", title: "the Fae Sorceress", spells: [] },
  Thresh: { key: "412", id: "Thresh", name: "Thresh", title: "the Chain Warden", spells: [] },
  Diana: { key: "131", id: "Diana", name: "Diana", title: "Scorn of the Moon", spells: ["DianaQ.png", "DianaOrbs.png", "DianaTeleport.png", "DianaR.png"] },
};

const SPELLS = {
  SummonerFlash: { key: "4", name: "Flash", image: { full: "SummonerFlash.png" } },
  SummonerDot: { key: "14", name: "Ignite", image: { full: "SummonerDot.png" } },
  SummonerHeal: { key: "7", name: "Heal", image: { full: "SummonerHeal.png" } },
  SummonerTeleport: { key: "12", name: "Teleport", image: { full: "SummonerTeleport.png" } },
  SummonerSmite: { key: "11", name: "Smite", image: { full: "SummonerSmite.png" } },
};

// A value handed to the page, cloned into the window's realm.
const inWin = (win, value) => (value === undefined || value === null ? null : win.JSON.parse(JSON.stringify(value)));
const plain = (value) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

// The page: the real markup, the real shared scripts and the cut-out regions
// of main.js. Every call outside the right column is a recorder.
async function makeWindow({ store = {}, lang = "en", mode = "rift", recPos = "AUTO", champion = null, catalog = "real" } = {}) {
  const dom = new JSDOM(PAGE, { runScripts: "outside-only", url: "https://tauri.localhost/" });
  const win = dom.window;
  const context = dom.getInternalVMContext();
  win.run = (code) => vm.runInContext(code, context);
  const storage = { ...store };
  if (lang !== "en") storage.uiLang_v1 = lang;
  win.__storage = storage;
  win.AppStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null),
    setItem: (key, value) => { storage[key] = String(value); },
    removeItem: (key) => { delete storage[key]; },
  };
  win.matchMedia = () => ({ matches: false });
  // jsdom has no structuredClone; a clone made in the window keeps its realm.
  win.structuredClone = (value) => win.JSON.parse(JSON.stringify(value));
  win.Date.now = () => 1700000000000;
  win.run(read("shared.js"));
  win.run(read("dom.js"));
  win.run(read("i18n.js"));
  win.run(read("probuilds.js"));
  win.run(SLICES.replaceTokens);
  win.run(`
    var invokeLog = [];
    var pending = [];
    var logLines = [];
    var toasts = [];
    var switched = [];
    var currentModeValue = ${JSON.stringify(mode)};
    function currentMode() { return currentModeValue; }
    function normalizeMode(mode) { return mode; }
    function invoke(command, args) {
      invokeLog.push({ command, args });
      return new Promise((resolve, reject) => pending.push({ command, args, resolve, reject }));
    }
    window.log = (line) => { logLines.push(String(line)); };
    function showDashboardToast(key) { toasts.push(key); }
    function switchTab(tab) { switched.push(tab); }
    function renderManager() {}
    function updateGoldTarget() {}
    function enableChampScope() {}
    function refreshBannerMatchup() {}
    function renderLiveMatchups() {}
    function renderDraftMatchups() {}
    var lastGold = 0;
    var uiScope = { type: "default" };
  `);
  // The catalog the page holds.
  const real = await realCatalog(win);
  if (catalog === "compact") win.run("LolData.runeTrees = null;");
  const LolData = win.run("LolData");
  const normalized = LolData.normalizeItemData(structuredClone(ITEMS.dataDragon), structuredClone(ITEMS.evidence), VERSION, "en_US");
  LolData.items = normalized.items;
  LolData.nameIndex = normalized.nameIndex;
  LolData.itemVersion = VERSION;
  LolData.localeFile = "en_US";
  win.run(SLICES.state);
  win.run(SLICES.recDefaults);
  win.run(SLICES.ranks);
  win.run(SLICES.visibility);
  win.run(SLICES.page);
  win.run(SLICES.matchups);
  win.run(SLICES.synergies);
  win.run(SLICES.adopt);
  win.run(SLICES.autoImport);
  win.run(SLICES.customize);
  // The live board is the live tab's surface; the page region above declares
  // it, the recorder replaces it.
  win.run("renderLivePanel = () => {};");
  win.run(`recPos = ${JSON.stringify(recPos)}; recChampId = ${JSON.stringify(champion)};`);
  // The boot pass of the page: the language and the empty state.
  win.run("I18N.apply(); if (recEmptyKey && $('rec-content').hidden) renderRecEmpty();");
  return { win, real };
}

// The real runesReforged document through the running loadMeta, with the
// champion and spell documents of this module; the version is pinned.
async function realCatalog(win) {
  win.__documents = {
    championFull: { version: VERSION, data: Object.fromEntries(Object.entries(REAL_CHAMPIONS).map(([slug, champ]) => [slug, {
      key: champ.key, id: champ.id, name: champ.name, title: champ.title,
      spells: champ.spells.map((full) => ({ image: { full } })),
    }])) },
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
  return {
    version: VERSION,
    champions: plain(Object.fromEntries(Object.entries(LolData.champs).map(([id, champ]) => [id, { slug: champ.slug, name: champ.name, title: champ.title, abilities: champ.abilities }]))),
    runes: plain(LolData.runes),
    runeTrees: plain(LolData.runeTrees),
    spells: plain(LolData.spells),
  };
}

// Projections.

const attr = (node, name) => (node ? node.getAttribute(name) : null);

function projectImg(img) {
  return { src: attr(img, "src"), title: attr(img, "title"), cls: attr(img, "class") };
}

function projectCard(card) {
  if (!card) return null;
  const label = card.querySelector(".state-card-label");
  const body = card.querySelector(".state-card-body");
  const action = card.querySelector(":scope > button");
  const details = card.querySelector("details.data-provenance");
  return {
    kind: card.className.replace("state-card state-card--", ""),
    role: card.getAttribute("role"),
    title: label?.dataset.i18n ?? null,
    titleText: label?.textContent ?? null,
    body: body ? { tag: body.tagName.toLowerCase(), key: body.dataset.i18n ?? null, text: body.textContent } : null,
    action: action ? { key: action.dataset.i18n ?? null, text: action.textContent } : null,
    diagnostic: details ? { summary: details.querySelector("summary").textContent, text: details.querySelector("pre").textContent } : null,
  };
}

// An icon row (itemIconRow): images, arrows and acquisition labels in order.
function projectIconRow(row) {
  if (!row) return null;
  return [...row.children].map((node) => {
    if (node.classList.contains("arrow")) return { kind: "arrow", text: node.textContent };
    if (node.tagName === "IMG") return { kind: "img", ...projectImg(node) };
    return { kind: "label", cls: node.className, text: node.textContent };
  });
}

function projectStat(stat) {
  if (!stat) return null;
  const strong = stat.querySelector("strong.stat-wr");
  return { text: stat.textContent, strong: strong ? strong.textContent : null };
}

// The content of a section host: either one state card or the rows.
function hostCard(host) {
  const only = host.children.length === 1 && host.firstElementChild.classList.contains("state-card") ? host.firstElementChild : null;
  return only ? projectCard(only) : null;
}

function projectOptions(host) {
  const card = hostCard(host);
  return {
    card,
    dataState: host.dataset.dataState ?? null,
    rows: card ? [] : [...host.querySelectorAll(":scope > .item-line")].map((line) => ({
      icons: projectIconRow(line.querySelector(":scope > .icon-row")),
      stat: projectStat(line.querySelector(":scope > .stat")),
    })),
  };
}

function projectCompleted(host) {
  const base = projectOptions(host);
  const scroll = host.querySelector(":scope > .rec-item-tiers-scroll");
  base.tiers = scroll ? {
    heading: host.querySelector(":scope > h3")?.textContent ?? null,
    hint: host.querySelector(":scope > p.settings-hint")?.textContent ?? null,
    tabindex: scroll.getAttribute("tabindex"),
    role: scroll.getAttribute("role"),
    aria: scroll.getAttribute("aria-label"),
    groups: [...scroll.querySelectorAll(":scope > .rec-item-tier-group")].map((group) => {
      const heading = group.querySelector(".rec-item-tier-heading");
      const badge = heading.querySelector(".tier-badge");
      return {
        badge: { cls: badge.className, text: badge.textContent },
        label: heading.querySelector(".rec-item-tier-label").textContent,
        count: heading.querySelector(".rec-item-tier-count").textContent,
        items: [...group.querySelectorAll(".rec-item-tier-items > .item-line")].map((line) => ({
          title: line.title,
          aria: line.getAttribute("aria-label"),
          tabindex: line.getAttribute("tabindex"),
          role: line.getAttribute("role"),
          icons: projectIconRow(line.querySelector(":scope > .icon-row")),
        })),
      };
    }),
  } : null;
  return base;
}

function projectVariants(host) {
  const card = hostCard(host);
  return {
    card,
    dataState: host.dataset.dataState ?? null,
    selectedCore: host.dataset.selectedCore ?? null,
    cards: card ? [] : [...host.querySelectorAll(":scope > .build-variant")].map((node) => ({
      tag: node.tagName.toLowerCase(),
      type: node.getAttribute("type"),
      primary: node.classList.contains("primary"),
      pressed: node.getAttribute("aria-pressed"),
      name: node.querySelector(".build-variant-name").textContent,
      stat: projectStat(node.querySelector(".build-variant-head > .stat")),
      icons: projectIconRow(node.querySelector(":scope > .icon-row")),
    })),
  };
}

function projectSpells(host) {
  const card = hostCard(host);
  return {
    rowsClass: host.classList.contains("loadout-spellrows"),
    card,
    dataState: host.dataset.dataState ?? null,
    rows: card ? [] : [...host.querySelectorAll(":scope > .spell-row")].map((row) => ({
      cls: row.className,
      icons: [...row.querySelectorAll(".spell-icons > img")].map(projectImg),
      label: row.querySelector(".spell-label")?.textContent ?? null,
      wr: row.querySelector(":scope > .wr")?.textContent ?? null,
      games: row.querySelector(":scope > .games")?.textContent ?? null,
    })),
  };
}

function projectSkills(host, head) {
  const card = hostCard(host);
  const chip = head.querySelector(".loadout-chip");
  const prio = host.querySelector(".loadout-skill-prio");
  const grid = host.querySelector(".loadout-skill-grid");
  return {
    card,
    dataState: host.dataset.dataState ?? null,
    head: head.children.length ? {
      chip: chip ? { wr: chip.querySelector(".wr")?.textContent ?? null, games: chip.querySelector(".games")?.textContent ?? null } : null,
      expl: head.querySelector(".skill-expl")?.textContent ?? null,
    } : null,
    prio: prio ? {
      aria: prio.getAttribute("aria-label"),
      items: [...prio.children].map((node) => {
        if (node.classList.contains("sep")) return { kind: "sep", text: node.textContent, hidden: node.getAttribute("aria-hidden") };
        if (node.classList.contains("abil-k")) return { kind: "icon", cls: node.className, img: projectImg(node.querySelector("img")), badge: node.querySelector("b").textContent };
        return { kind: "key", cls: node.className, text: node.textContent };
      }),
    } : null,
    grid: grid ? {
      role: grid.getAttribute("role"),
      aria: grid.getAttribute("aria-label"),
      rows: [...grid.children].map((row) => {
        const headNode = row.firstElementChild;
        return {
          head: headNode.tagName === "IMG"
            ? { kind: "img", ...projectImg(headNode), border: headNode.style.borderColor || null }
            : { kind: "span", cls: headNode.className, text: headNode.textContent },
          cells: [...row.children].slice(1).map((cell) => ({ cls: cell.className, text: cell.textContent })),
        };
      }),
    } : null,
  };
}

function projectBoard(board) {
  return {
    kind: "board",
    cls: board.className,
    tint: board.style.getPropertyValue("--tree-tint") || null,
    paths: [...board.querySelectorAll(":scope > .rune-paths > img")].map(projectImg),
    name: board.querySelector(":scope > .rune-board-name").textContent,
    slots: [...board.querySelectorAll(":scope > .rune-slot")].map((slot) => ({
      cls: slot.className,
      options: [...slot.children].map((option) => ({
        cls: option.className,
        img: projectImg(option.querySelector("img")),
        mark: option.querySelector(".rune-selected-mark") ? { text: option.querySelector(".rune-selected-mark").textContent, hidden: option.querySelector(".rune-selected-mark").getAttribute("aria-hidden") } : null,
      })),
    })),
  };
}

function projectShards(col) {
  return {
    kind: "shards",
    rows: [...col.querySelectorAll(":scope > .rune-shard-row")].map((row) => [...row.children].map((option) => {
      const img = option.querySelector("img");
      const dot = option.querySelector(".shard-dot");
      return {
        cls: option.className,
        img: img ? projectImg(img) : null,
        dot: dot ? { cls: dot.className, text: dot.textContent } : null,
        mark: !!option.querySelector(".rune-selected-mark"),
      };
    })),
  };
}

function projectColumn(node) {
  if (node.classList.contains("rune-board")) return projectBoard(node);
  if (node.classList.contains("rune-shards")) return projectShards(node);
  if (node.classList.contains("rune-secondary-stack")) return { kind: "stack", children: [...node.children].map(projectColumn) };
  if (node.classList.contains("rune-tree")) {
    const keystone = node.querySelector(":scope > img");
    return {
      kind: "compact",
      cls: node.className,
      keystone: keystone ? projectImg(keystone) : null,
      row: [...node.querySelectorAll(":scope > .rune-row > img")].map(projectImg),
    };
  }
  throw new Error(`unknown rune column ${node.className}`);
}

function projectRunes(container, headSlot) {
  const tabs = headSlot?.querySelector(":scope > .rune-combos") ?? container.querySelector(":scope > .rune-combos");
  return {
    tabs: tabs ? {
      inHead: tabs.parentElement === headSlot,
      items: [...tabs.children].map((tab) => {
        const img = tab.querySelector(":scope > img");
        const col = tab.querySelector(".k-col");
        return {
          cls: tab.className,
          type: tab.getAttribute("type"),
          pressed: tab.getAttribute("aria-pressed"),
          icon: img ? projectImg(img) : null,
          wr: col?.querySelector(".wr")?.textContent ?? null,
          games: col?.querySelector(".games")?.textContent ?? null,
        };
      }),
    } : null,
    pages: [...container.querySelectorAll(":scope > .rune-page")].map((page) => ({
      cls: page.className,
      hidden: page.hidden,
      columns: [...page.querySelectorAll(":scope > .rune-page-grid > *")].map(projectColumn),
    })),
  };
}

function projectEmpty(win) {
  const box = win.document.getElementById("rec-empty");
  const card = box.querySelector(":scope > .state-card");
  const extra = [...box.querySelectorAll(":scope > details.data-provenance")].map((details) => ({
    summary: details.querySelector("summary").textContent,
    text: details.querySelector("pre").textContent,
  }));
  return {
    hidden: box.hidden,
    hero: box.classList.contains("rec-empty-hero") ? {
      title: box.querySelector(".rec-empty-title")?.textContent ?? null,
      text: box.querySelector(".rec-empty-text")?.textContent ?? null,
    } : null,
    card: projectCard(card),
    diagnostics: extra,
  };
}

function projectHead(win) {
  const head = win.document.getElementById("rec-champion-head");
  return {
    hidden: head.hidden,
    icon: attr(win.document.getElementById("rec-champion-icon"), "src"),
    name: win.document.getElementById("rec-champion-name").textContent,
    context: win.document.getElementById("rec-champion-context").textContent,
  };
}

function projectMeta(win) {
  const host = win.document.getElementById("rec-action-meta");
  const details = host.querySelector(".data-provenance");
  return {
    text: [...host.childNodes].filter((node) => node.nodeType === 3).map((node) => node.textContent).join(""),
    provenance: details ? {
      summary: details.querySelector("summary").textContent,
      rows: [...details.querySelectorAll("dl > *")].map((node) => ({ tag: node.tagName.toLowerCase(), text: node.textContent })),
    } : null,
  };
}

const SECTION_ELEMS = ["runes", "spells", "skills", "variants", "starter", "completed", "probuilds", "matchups"];

function projectVisibility(win) {
  const doc = win.document;
  const sections = {};
  for (const elem of SECTION_ELEMS) {
    sections[elem] = [...doc.querySelectorAll(`#rec-content [data-elem="${elem}"]`)].map((node) => node.hidden);
  }
  const runesView = doc.getElementById("champion-view-runes");
  return {
    sections,
    runesView: { key: runesView.dataset.i18n, text: runesView.textContent, controls: runesView.getAttribute("aria-controls") },
    matchupsViewHidden: doc.getElementById("champion-view-matchups").hidden,
  };
}

function projectPage(win) {
  const doc = win.document;
  return {
    empty: projectEmpty(win),
    contentHidden: doc.getElementById("rec-content").hidden,
    head: projectHead(win),
    meta: projectMeta(win),
    visibility: projectVisibility(win),
    adoptHidden: doc.getElementById("rec-adopt").hidden,
    saveHidden: doc.getElementById("rec-act-save").hidden,
    runes: projectRunes(doc.getElementById("rec-runes"), doc.getElementById("rec-rune-head")),
    spells: projectSpells(doc.getElementById("rec-spells")),
    skills: projectSkills(doc.getElementById("rec-skills"), doc.getElementById("rec-skill-head")),
    variants: projectVariants(doc.getElementById("rec-variants-list")),
    starter: projectOptions(doc.getElementById("rec-starter")),
    completed: projectCompleted(doc.getElementById("rec-completed")),
  };
}

function projectMatchups(win) {
  const doc = win.document;
  const side = (hostId, colId) => {
    const host = doc.getElementById(hostId);
    return {
      colHidden: doc.getElementById(colId).hidden,
      rows: [...host.querySelectorAll(".live-matchup-row")].map((row) => ({
        img: projectImg(row.querySelector("img")),
        name: row.querySelector(".live-matchup-name").textContent,
        games: row.querySelector(".live-matchup-games").textContent,
        wr: row.querySelector(".live-matchup-wr").textContent,
      })),
      listed: !!host.querySelector(".live-matchup-list"),
    };
  };
  return {
    sectionHidden: doc.getElementById("sec-matchups").hidden,
    meta: doc.getElementById("rec-matchup-meta").textContent,
    favored: side("rec-favored", "rec-col-favored"),
    counters: side("rec-counters", "rec-col-ctr"),
    haveData: win.run("matchupsHaveData"),
  };
}

function projectPro(win) {
  const doc = win.document;
  const wrap = doc.getElementById("rec-probuilds");
  const toggle = doc.getElementById("rec-probuilds-toggle");
  const card = wrap.querySelector(":scope > .state-card");
  return {
    card: projectCard(card),
    expanded: wrap.classList.contains("is-expanded"),
    rows: [...wrap.querySelectorAll(":scope > .pb-row")].map((row) => ({ hidden: row.hidden, name: row.querySelector(".pb-name").textContent })),
    empty: wrap.querySelector(":scope > .rec-empty")?.textContent ?? null,
    toggle: { hidden: toggle.hidden, expanded: toggle.getAttribute("aria-expanded"), labels: [...toggle.children].map((span) => span.hidden) },
  };
}

// Page operations.

function setLang(win, lang) {
  win.AppStorage.setItem("uiLang_v1", lang);
  // The statements of onI18nApply that touch the right column, in order.
  win.run(`
    I18N.apply();
    if (recEmptyKey && $("rec-content").hidden) {
      if (recEmptyKey === "rec.empty") renderRecEmpty();
      else $("rec-empty").textContent = I18N.t(recEmptyKey);
    }
    if (lastRec) updateRecActionMeta(lastRec);
    applyElementVisibility();
    if (lastSyn) renderSynergies(lastSyn);
  `);
}

async function runStep(win, step) {
  const doc = win.document;
  switch (step.op) {
    case "variant": doc.querySelectorAll("#rec-variants-list .build-variant")[step.index].click(); break;
    case "runeTab": doc.querySelectorAll("#rec-rune-head .loadout-keychip, #rec-runes > .rune-combos .loadout-keychip")[step.index].click(); break;
    case "render":
      win.__rec = inWin(win, step.rec);
      win.run("lastRec = window.__rec; renderRecommendations(window.__rec, LolData.champs[recChampId] || { slug: 'Unknown', name: 'Unknown' });");
      break;
    case "lang": setLang(win, step.lang); break;
    case "mode": win.run(`currentModeValue = ${JSON.stringify(step.mode)}; recPos = ${JSON.stringify(step.recPos ?? "AUTO")}; applyElementVisibility();`); break;
    case "toggle": {
      const input = doc.querySelector(`#rec-toggles input[data-elem="${step.elem}"]`);
      input.checked = step.on;
      input.dispatchEvent(new win.Event("change"));
      break;
    }
    case "edit": doc.getElementById("champs-customize-btn").click(); break;
    case "hide": doc.querySelector(`#rec-content [data-elem="${step.elem}"] > .card-hide-btn`).click(); break;
    default: throw new Error(`unknown render step ${step.op}`);
  }
  await flush();
}

async function runRender(spec) {
  const { win } = await makeWindow(spec);
  try {
    const out = [];
    win.__rec = inWin(win, spec.rec);
    win.run("lastRec = window.__rec; lastRecChampObj = LolData.champs[recChampId] || null;");
    win.run("renderRecommendations(window.__rec, LolData.champs[recChampId] || { slug: 'Unknown', name: 'Unknown' });");
    out.push({ step: "render", page: projectPage(win) });
    for (const [index, step] of (spec.steps ?? []).entries()) {
      await runStep(win, step);
      out.push({ step: `${index}:${step.op}`, page: projectPage(win) });
    }
    return out;
  } finally {
    win.close();
  }
}

async function runHead(spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__rec = inWin(win, spec.rec ?? null);
    if (spec.input != null) win.document.getElementById("rec-champ").value = spec.input;
    win.run("updateRecChampionHead(window.__rec);");
    return projectHead(win);
  } finally {
    win.close();
  }
}

async function runSynergies(spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__syn = inWin(win, spec.syn);
    win.__rec = inWin(win, spec.lastRec ?? null);
    win.run("lastRec = window.__rec; renderSynergies(window.__syn);");
    const out = [projectMatchups(win)];
    for (const step of spec.steps ?? []) {
      if (step.op === "lang") setLang(win, step.lang);
      else if (step.op === "toggle") {
        const input = win.document.querySelector(`#rec-toggles input[data-elem="matchups"]`);
        input.checked = step.on;
        input.dispatchEvent(new win.Event("change"));
      }
      out.push(projectMatchups(win));
    }
    return out;
  } finally {
    win.close();
  }
}

async function runPro(spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__pb = inWin(win, spec.pb);
    win.run("renderProBuilds(window.__pb);");
    const out = [projectPro(win)];
    for (const step of spec.steps ?? []) {
      if (step.op === "toggle") win.document.getElementById("rec-probuilds-toggle").click();
      else if (step.op === "render") { win.__pb = inWin(win, step.pb); win.run("renderProBuilds(window.__pb);"); }
      out.push(projectPro(win));
    }
    return out;
  } finally {
    win.close();
  }
}

async function runImport(spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__rec = inWin(win, spec.rec ?? null);
    win.__champ = inWin(win, spec.champ === undefined ? null : spec.champ);
    win.run("lastRec = window.__rec; lastRecChampObj = window.__champ;");
    win.document.getElementById("btn-auto-import").click();
    for (const answer of spec.answers ?? []) {
      const call = win.run("pending")[answer.call];
      if ("err" in answer) call.reject(answer.err); else call.resolve(null);
    }
    await flush();
    return { invokes: plain(win.run("invokeLog")), log: plain(win.run("logLines")) };
  } finally {
    win.close();
  }
}

async function runAdopt(spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__rec = inWin(win, spec.rec);
    win.__core = inWin(win, spec.core);
    win.run("adoptBuild(window.__rec, window.__core);");
    return {
      builds: win.AppStorage.getItem("builds_v2"),
      toasts: plain(win.run("toasts")),
      switched: plain(win.run("switched")),
      log: plain(win.run("logLines")),
    };
  } finally {
    win.close();
  }
}

// `resolveBannerChampion()` with the page state of a spec, and the text the
// topbar shows for it.
async function runBanner(spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__banner = inWin(win, spec);
    win.run(`
      var LAST_CHAMP_KEY = "lastChamp_v1";
      var lastLive = window.__banner.live ?? null;
      var bannerChamp = window.__banner.bannerChamp ?? null;
      var lastDraftSnapshot = window.__banner.draft ?? null;
      var displayedProfileData = window.__banner.profile ?? null;
      activeMatchContext = window.__banner.match ?? null;
    `);
    win.run(SLICES.lastChamp);
    win.run("function liveChampId() { if (!lastLive?.inGame || !lastLive?.champion) return null; return LolData.champId(lastLive.champion); }");
    win.run(SLICES.banner);
    const resolved = plain(win.run("resolveBannerChampion()"));
    return { resolved, text: win.run("resolveBannerChampion()?.name || I18N.t('banner.noPick')") };
  } finally {
    win.close();
  }
}

async function runPure(op, spec) {
  const { win } = await makeWindow(spec);
  try {
    win.__rec = inWin(win, spec.rec ?? null);
    switch (op) {
      case "compat": return plain(win.run("compatibleRecommendation(window.__rec, browseDataContext())"));
      case "matches": return win.run("recommendationMatches(window.__rec, browseDataContext())");
      case "context": return plain(win.run("({ context: browseDataContext(), key: dataContextKey(browseDataContext()), keyWithoutAssets: dataContextKey(browseDataContext(), false) })"));
      default: throw new Error(`unknown oracle op ${op}`);
    }
  } finally {
    win.close();
  }
}

// The loading chain.

// A scripted `loadRecommendations`: the meta half and the item load are held
// (LolData.loadMeta / LolData.load wait for a step), the commands are held in
// `pending` until a step answers them.
async function runChain(spec) {
  const { win } = await makeWindow(spec);
  win.run(`
    var metaWaits = [];
    var itemWaits = [];
    LolData.loadMeta = () => new Promise((resolve, reject) => metaWaits.push({ resolve, reject }));
    LolData.load = () => new Promise((resolve, reject) => itemWaits.push({ resolve, reject }));
  `);
  const out = [];
  const summary = () => {
    const page = projectPage(win);
    return {
      empty: page.empty,
      contentHidden: page.contentHidden,
      headName: page.head.name,
      rendered: page.variants.cards.map((card) => card.icons.filter((icon) => icon.kind === "img").map((icon) => icon.title).join(",")),
      pro: projectPro(win),
      matchups: projectMatchups(win),
      recSeq: win.run("recSeq"),
      invokes: plain(win.run("invokeLog")).map((call) => ({ command: call.command, args: call.args })),
      metaWaits: win.run("metaWaits.length"),
      itemWaits: win.run("itemWaits.length"),
      logs: plain(win.run("logLines")),
    };
  };
  for (const [index, step] of spec.steps.entries()) {
    const label = `${index}:${step.op}`;
    switch (step.op) {
      case "load": win.run(`$("rec-champ").value = ${JSON.stringify(step.name ?? "")}; loadRecommendations(${JSON.stringify(step.champion)}).catch(() => {});`); break;
      case "meta": {
        const wait = win.run("metaWaits")[step.n];
        if ("err" in step) wait.reject(new Error(step.err)); else wait.resolve();
        break;
      }
      case "items": {
        const wait = win.run("itemWaits")[step.n];
        if ("err" in step) wait.reject(new Error(step.err)); else wait.resolve();
        break;
      }
      case "answer": {
        const call = win.run("pending")[step.call];
        if (!call) throw new Error(`chain step ${label}: no invoke #${step.call}`);
        if ("err" in step) call.reject(step.err); else call.resolve(inWin(win, step.ok));
        break;
      }
      case "mode": win.run(`currentModeValue = ${JSON.stringify(step.mode)};`); break;
      case "pos": win.run(`recPos = ${JSON.stringify(step.pos)};`); break;
      case "store": win.AppStorage.setItem(step.key, step.value); break;
      case "itemVersion": win.run(`LolData.itemVersion = ${JSON.stringify(step.value)};`); break;
      case "retry": win.document.querySelector("#rec-empty .state-card button").click(); break;
      case "lang": setLang(win, step.lang); break;
      default: throw new Error(`unknown chain op ${step.op}`);
    }
    await flush();
    await flush();
    out.push({ step: label, ...summary() });
  }
  win.close();
  return out;
}

// Cases.

// The recommendation the preview mock answers for Ahri (mid), as the page
// holds it after compatibleRecommendation.
function ahriRec(overrides = {}) {
  return {
    provider: "Preview", championId: 103,
    context: { championId: 103, queue: "SR", position: "MID", region: "GLOBAL", tier: "emerald", patch: VERSION },
    position: "MID", patch: VERSION,
    runePages: [
      { runes: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011], winRate: 0.538, pickRate: 0.41, games: 8200 },
      { runes: [8005, 8009, 9104, 8014], secondary: [8126, 8137], shards: [5005, 5008, 5011], winRate: 0.512, pickRate: 0.33, games: 6100 },
    ],
    spells: [
      { ids: [4, 14], pickRate: 0.68, winRate: 0.534, games: 12500 },
      { ids: [4, 12], pickRate: 0.27, winRate: 0.549, games: 4970 },
    ],
    skills: { priority: ["Q", "W", "E"], order: ["Q", "W", "E", "Q", "Q", "R"], winRate: 0.52, games: 12500 },
    starter: [{ ids: [1052], winRate: 0.51, games: 9000 }],
    core: [
      { ids: [6653, 3020, 3089], winRate: 0.54, games: 8000 },
      { ids: [3003, 3020, 3089], winRate: 0.517, games: 4300 },
    ],
    boots: [{ ids: [3020], winRate: 0.52, games: 6000 }],
    prism: [], late: [6653, 3089],
    itemRecommendations: [],
    sections: {},
    ...overrides,
  };
}

function aramRec(overrides = {}) {
  return ahriRec({
    context: { championId: 103, queue: "ARAM", position: "ARAM", region: "GLOBAL", tier: "emerald", patch: VERSION },
    position: "ARAM",
    core: [
      { ids: [6631, 3073, 6333], winRate: 116 / 183, games: 183 },
      { ids: [6631, 3073, 3065], winRate: 29 / 42, games: 42 },
      { ids: [3074, 3073, 6333], winRate: 12 / 23, games: 23 },
      { ids: [6631, 3073, 6610], winRate: 7 / 21, games: 21 },
    ],
    ...overrides,
  });
}

function mayhemRec(overrides = {}) {
  return {
    provider: "Preview", championId: 103, position: "MAYHEM", patch: "16.18", partial: true,
    context: { championId: 103, mode: "MAYHEM", queue: "MAYHEM", modeVariant: null, region: "GLOBAL", tier: "all", patch: "16.18" },
    runePages: [], spells: [], skills: null, starter: [], boots: [], core: [], late: [], itemPopularity: [],
    itemRecommendations: [{ id: 3089, tier: "S", metric: "provider-tier", source: "preview-fixture" }, { id: 3031, tier: "B", metric: "provider-tier", source: "preview-fixture" }],
    sections: { runePages: { status: "not-applicable" }, core: { status: "unavailable" }, starter: { status: "unavailable" }, spells: { status: "unavailable" }, skills: { status: "unavailable" }, trends: { status: "unavailable" }, itemPopularity: { status: "unavailable", reason: "no_item_statistics" }, itemRecommendations: { status: "available" } },
    ...overrides,
  };
}

function arenaRec(overrides = {}) {
  return ahriRec({
    context: { championId: 103, queue: "ARENA", position: "ARENA", region: "GLOBAL", tier: "emerald", patch: VERSION },
    position: "ARENA",
    runePages: [], spells: [],
    core: [
      { ids: [223153, 223073, 226333], winRate: null, games: 496 },
      { ids: [223074, 223153, 223073], winRate: null, games: 402 },
      { ids: [223153, 223074, 226333], games: 282 },
      { ids: [223074, 223073, 226333], games: 74 },
    ],
    prism: [{ ids: [447100], winRate: null, games: 1200 }],
    sections: { runePages: { status: "not-applicable", reason: "mode-has-no-section" }, spells: { status: "not-applicable", reason: "mode-has-no-section" } },
    ...overrides,
  });
}

const PRO = {
  matches: Array.from({ length: 15 }, (_, i) => ({
    name: `Pro ${i + 1}`, team: "T1", league: "LCK", win: i % 3 !== 2, kills: 2, deaths: 1, assists: 4,
    opponentChampionId: 222, finalBuild: [6653, 3020, 3089], runes: { primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011] },
    spells: [4, 14], itemPath: [1052, 3020], skillOrder: ["Q", "W", "E"], timestamp: 1700000000000 - (i + 1) * 86400000,
  })),
};

const SYN = {
  position: "MID",
  synergies: [],
  favored: [
    { championId: 86, position: "MID", winRate: 0.552, games: 8420 },
    { championId: 64, position: "MID", winRate: 0.541, games: 7350 },
    { championId: 157, position: "MID", winRate: 0.536, games: 6280 },
    { championId: 15, position: "MID", winRate: 0.529, games: 5190 },
    { championId: 117, position: "MID", winRate: 0.503, games: 4110 },
  ],
  counters: [
    { championId: 55, position: "MID", winRate: 0.461, games: 9140 },
    { championId: 51, position: "MID", winRate: 0.468, games: 8060 },
    { championId: 40, position: "MID", winRate: 0.474, games: 6970 },
    { championId: 222, position: "MID", winRate: 0.481, games: 5880 },
  ],
};

const base = { champion: 103 };

const renderCases = [
  ["ahri-rift", { ...base, rec: ahriRec() }],
  ["ahri-rift-de", { ...base, lang: "de", rec: ahriRec() }],
  ["ahri-rift-ko", { ...base, lang: "ko", rec: ahriRec() }],
  ["ahri-rift-es", { ...base, lang: "es", rec: ahriRec() }],
  ["ahri-rift-fr", { ...base, lang: "fr", rec: ahriRec() }],
  ["ahri-rift-compact-board", { ...base, catalog: "compact", rec: ahriRec() }],
  ["ahri-rift-variant-click-and-second-render", { ...base, rec: ahriRec(), steps: [{ op: "variant", index: 1 }, { op: "render", rec: ahriRec() }, { op: "render", rec: ahriRec({ core: [{ ids: [3003, 3020, 3089], winRate: 0.5, games: 10 }] }) }] }],
  ["ahri-rift-rune-tab-click", { ...base, rec: ahriRec(), steps: [{ op: "runeTab", index: 1 }, { op: "runeTab", index: 0 }] }],
  ["ahri-rift-single-page-without-stats", { ...base, rec: ahriRec({ runePages: [{ runes: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011] }] }) }],
  ["two-pages-without-stats", { ...base, rec: ahriRec({ runePages: [{ runes: [], secondary: [], shards: [] }, { runes: [], secondary: [], shards: [] }] }) }],
  ["runes-unknown-keystone-and-legacy", { ...base, rec: ahriRec({ runePages: [{ runes: [8120, 8126, 99999, 8135], secondary: [8009, 77777], shards: [5008, 5010, 9999], games: 3 }] }) }],
  ["runes-unindexed-keystone-compact", { ...base, rec: ahriRec({ runePages: [{ runes: [99999, 8126, 8137], secondary: [55555], shards: [5005] }] }) }],
  ["runes-secondary-only", { ...base, rec: ahriRec({ runePages: [{ runes: [], secondary: [8009, 8014], shards: [] }] }) }],
  ["runes-shards-only", { ...base, rec: ahriRec({ runePages: [{ shards: [5007, 5001, 5013] }] }) }],
  ["runes-none", { ...base, rec: ahriRec({ runePages: [] }) }],
  ["runes-secondary-from-the-primary-tree", { ...base, rec: ahriRec({ runePages: [{ runes: [8112, 8126, 8137, 8135], secondary: [8139, 8106], shards: [5005, 5008, 5011], winRate: 0.5 }] }) }],
  ["spells-and-stats-edges", { ...base, rec: ahriRec({ spells: [{ ids: [4, 99], winRate: 0.5 }, { ids: [], games: 0 }, { pickRate: 0.4, games: 12 }, { ids: [11, 4], winRate: 0.5, games: 1234567 }] }) }],
  ["spells-empty", { ...base, rec: ahriRec({ spells: [] }) }],
  ["skills-missing", { ...base, rec: ahriRec({ skills: null }) }],
  ["skills-without-priority", { ...base, rec: ahriRec({ skills: { priority: [], order: ["Q"] } }) }],
  ["skills-full-order-and-r", { ...base, rec: ahriRec({ skills: { priority: ["E", "Q", "W"], order: ["Q", "E", "W", "E", "E", "R", "E", "Q", "E", "Q", "R", "Q", "Q", "W", "W", "R", "W", "W"] } }) }],
  ["skills-without-stats-and-unknown-champion", { champion: 999, rec: ahriRec({ championId: 999, skills: { priority: ["Q", "E", "W"], order: [] } }) }],
  ["skills-champion-without-ability-files", { champion: 86, rec: ahriRec({ championId: 86, skills: { priority: ["Q", "E", "W"], order: ["Q", "E", "W"], games: 77 } }) }],
  ["nautilus-ability-files", { champion: 111, rec: ahriRec({ championId: 111, position: "SUPPORT" }) }],
  ["items-stat-edges", { ...base, rec: ahriRec({ starter: [{ ids: [1052], pickRate: 2.5 }, { ids: [1055, 2003], winRate: 0.5, pickRate: 0.3, games: 0 }, { ids: [] }, { ids: [1054], pickRate: 0 }], boots: [{ ids: [3006], games: 3 }], late: [] }) }],
  ["items-unknown-ids", { ...base, rec: ahriRec({ core: [{ ids: [999999, 3020], winRate: 0.5 }], late: [123456] }) }],
  ["core-empty", { ...base, rec: ahriRec({ core: [] }) }],
  ["starter-and-completed-empty", { ...base, rec: ahriRec({ starter: [], boots: [], late: [], sections: { late: { status: "stale" } } }) }],
  ["aram-variants", { ...base, mode: "aram", recPos: "ARAM", rec: aramRec() }],
  ["aram-in-rift-mode-by-pos-tab", { ...base, mode: "rift", recPos: "ARAM", rec: aramRec() }],
  ["mayhem-tiers-only", { ...base, mode: "mayhem", recPos: "MAYHEM", rec: mayhemRec() }],
  ["mayhem-tier-groups", { ...base, mode: "mayhem", recPos: "MAYHEM", rec: mayhemRec({ itemRecommendations: [{ id: 3089, tier: "A" }, { id: 3031, tier: "?" }, { id: 6653 }, { id: 3020, tier: "E" }, { id: 223153, tier: "D" }, { id: 999999, tier: "S" }] }) }],
  ["mayhem-unverified-items-stay-visible", { ...base, mode: "mayhem", recPos: "MAYHEM", rec: mayhemRec({ sections: { core: { status: "unavailable", reason: "item-context-unverified" }, starter: { status: "not-applicable" }, spells: { status: "unavailable" }, skills: { status: "available" } } }) }],
  ["arena-prism-and-not-applicable-spells", { ...base, mode: "arena", recPos: "ARENA", rec: arenaRec() }],
  ["arena-offer-labels", { ...base, mode: "arena", recPos: "ARENA", rec: arenaRec({ core: [{ ids: [447100, 223153], games: 5 }], itemRecommendations: [{ id: 447100, tier: "S" }] }) }],
  ["elements-off", { ...base, store: { recElem_runes_v1: "0", recElem_spells_v1: "0", recElem_probuilds_v1: "0", recElem_matchups_v1: "0" }, rec: ahriRec() }],
  ["elements-legacy-items-key", { ...base, store: { recElem_items_v1: "0", recElem_starter_v1: "1" }, rec: ahriRec() }],
  ["element-toggles-and-hide-buttons", { ...base, rec: ahriRec(), steps: [{ op: "toggle", elem: "spells", on: false }, { op: "toggle", elem: "spells", on: true }, { op: "hide", elem: "runes" }, { op: "edit" }, { op: "hide", elem: "runes" }, { op: "hide", elem: "probuilds" }] }],
  ["language-switch-keeps-the-sections", { ...base, rec: ahriRec({ stale: true, patchStatus: "current" }), steps: [{ op: "lang", lang: "de" }, { op: "lang", lang: "ko" }] }],
  ["mode-switch-applies-the-visibility", { ...base, rec: ahriRec(), steps: [{ op: "mode", mode: "aram", recPos: "ARAM" }, { op: "mode", mode: "rift", recPos: "MID" }] }],
  ["meta-line-stale-old-patch", { ...base, rec: ahriRec({ stale: true, patchStatus: "stale", patch: null, context: { championId: 103, queue: "SR", region: "EUW", tier: "diamond" } }) }],
  ["meta-line-auto-position", { ...base, rec: ahriRec({ position: "AUTO", patchStatus: "current", context: { championId: 103, mode: "RIFT" } }) }],
  ["provenance-per-section", { ...base, rec: ahriRec({
    provider: "op.gg", patchStatus: "stale",
    provenance: { runePages: { provider: "op.gg", patch: "16.17", region: "KR", tier: "emerald", queue: "SR", stale: true }, core: { provider: "lolalytics" }, skills: {} },
    itemPopularity: [{ id: 3089, pickRate: 0.5 }],
  }) }],
  ["provenance-hidden-sections", { ...base, mode: "mayhem", recPos: "MAYHEM", rec: mayhemRec({ sections: { core: { status: "not-applicable", reason: "mode-has-no-section" }, starter: { status: "unavailable" }, spells: { status: "unavailable", reason: "source-section-empty" } } }) }],
];

const headCases = [
  ["selection-rift-auto", { champion: 103, input: "Ahri" }],
  ["selection-rift-lane", { champion: 103, recPos: "MID" }],
  ["selection-rift-all-ranks", { champion: 103, recPos: "TOP", store: { recTier_v1: "all" } }],
  ["selection-rift-unknown-rank", { champion: 103, store: { recTier_v1: "bronze" } }],
  ["selection-aram", { champion: 103, mode: "aram", recPos: "ARAM" }],
  ["selection-mayhem-de", { champion: 222, mode: "mayhem", recPos: "MAYHEM", lang: "de" }],
  ["selection-arena", { champion: 222, mode: "arena", recPos: "ARENA" }],
  ["selection-unknown-champion-uses-the-input", { champion: 999, input: "Typed Name" }],
  ["selection-without-champion", { champion: null }],
  ["rec-with-tier-region-patch", { champion: 103, rec: ahriRec({ context: { tier: "master", region: "KR" } }) }],
  ["rec-without-tier", { champion: 103, rec: ahriRec({ context: {}, patch: null }) }],
  ["rec-raw-tier-and-bottom", { champion: 222, rec: ahriRec({ position: "BOTTOM", context: { tier: "iron" } }) }],
  ["rec-aram-ignores-the-tier", { champion: 103, mode: "aram", rec: aramRec() }],
  ["rec-utility-ko", { champion: 103, lang: "ko", rec: ahriRec({ position: "utility" }) }],
];

const ctx = { champion: 103 };
const compatCases = [
  ["rift-keeps-legal-rows", { ...ctx, rec: ahriRec() }],
  ["rift-drops-illegal-and-unknown-items", { ...ctx, rec: ahriRec({ core: [{ ids: [6653, 999999] }, { ids: [] }, { winRate: 0.1 }, { ids: [3089, 3020], winRate: 0.6 }], starter: [{ ids: [223153] }], boots: [{ ids: [3020] }], late: [3089, 999999, 223153], itemRecommendations: [{ id: 3089, tier: "S" }, { id: 999999, tier: "A" }] }) }],
  ["rift-marks-emptied-sections", { ...ctx, rec: ahriRec({ core: [{ ids: [999999] }], starter: [{ ids: [999998] }], prism: [{ ids: [447100] }], sections: { core: { status: "available" } } }) }],
  ["arena-nulls-the-win-rates", { ...ctx, mode: "arena", recPos: "ARENA", rec: arenaRec({ core: [{ ids: [223153, 223073], winRate: 0.7, games: 9 }], prism: [{ ids: [447100], winRate: 0.9 }] }) }],
  ["aram-rows", { ...ctx, mode: "aram", recPos: "ARAM", rec: aramRec() }],
  ["missing-sections", { ...ctx, rec: { championId: 103, position: "MID" } }],
];

const matchCases = [
  ["auto-any-lane", { ...ctx, rec: ahriRec() }],
  ["lane-must-match", { ...ctx, recPos: "TOP", rec: ahriRec() }],
  ["lane-normalized", { ...ctx, recPos: "MID", rec: ahriRec({ position: "middle" }) }],
  ["other-champion", { ...ctx, rec: ahriRec({ championId: 222 }) }],
  ["champion-from-context", { ...ctx, rec: ahriRec({ championId: undefined }) }],
  ["mode-mismatch", { ...ctx, mode: "aram", recPos: "ARAM", rec: ahriRec() }],
  ["aram-ok", { ...ctx, mode: "aram", recPos: "ARAM", rec: aramRec() }],
  ["variant-mismatch", { ...ctx, rec: ahriRec({ context: { championId: 103, queue: "SR", modeVariant: "jade" } }) }],
  ["mayhem-ok", { ...ctx, mode: "mayhem", recPos: "MAYHEM", rec: mayhemRec() }],
];

const contextCases = [
  ["rift-auto", { champion: 103 }],
  ["rift-lane-region-tier", { champion: 103, recPos: "BOTTOM", store: { recRegion_v1: "KR", recTier_v1: "master" } }],
  ["aram", { champion: 103, mode: "aram", recPos: "ARAM" }],
  ["no-champion", { champion: null }],
];

const synCases = [
  ["auto-uses-the-rec-lane", { champion: 103, syn: SYN, lastRec: ahriRec() }],
  ["lane-scoped-counters", { champion: 103, recPos: "TOP", syn: { ...SYN, counters: [...SYN.counters, { championId: 86, position: "TOP", winRate: 0.4, games: 10 }] } }],
  ["derived-favored-from-counters", { champion: 103, syn: { position: "MID", favored: [], counters: [{ championId: 86, winRate: 0.51, games: 3 }, { championId: 55, winRate: 0.49, games: 0 }, { championId: 64, winRate: 0.6, games: 1 }, { championId: 9999, winRate: null }] } }],
  ["empty-sides", { champion: 103, syn: { position: "MID", favored: [], counters: [] } }],
  ["all-ranks-and-language", { champion: 103, store: { recTier_v1: "all" }, syn: SYN, lastRec: ahriRec(), steps: [{ op: "lang", lang: "de" }, { op: "lang", lang: "fr" }] }],
  ["toggle-off-hides", { champion: 103, syn: SYN, steps: [{ op: "toggle", on: false }, { op: "toggle", on: true }] }],
  ["bottom-and-unknown-rank", { champion: 222, recPos: "ADC", store: { recTier_v1: "bronze" }, syn: { ...SYN, position: "ADC", favored: SYN.favored.map((row) => ({ ...row, position: "BOTTOM" })), counters: [] } }],
];

const proCases = [
  ["fifteen-rows-toggle", { pb: PRO, steps: [{ op: "toggle" }, { op: "toggle" }] }],
  ["six-rows-no-toggle", { pb: { matches: PRO.matches.slice(0, 6) } }],
  ["seven-rows", { pb: { matches: PRO.matches.slice(0, 7) }, steps: [{ op: "toggle" }, { op: "render", pb: { matches: PRO.matches.slice(0, 7) } }] }],
  ["no-matches", { pb: { matches: [] } }],
  ["no-match-list", { pb: {} }],
];

const importCases = [
  ["full-page-and-spells", { rec: ahriRec(), champ: { slug: "Ahri", name: "Ahri" } }],
  ["position-missing-in-the-name", { rec: ahriRec({ position: undefined }), champ: { slug: "Ahri", name: "Ahri" } }],
  ["incomplete-page-logs-and-skips", { rec: ahriRec({ runePages: [{ runes: [8112, 8126, 8137, 8135], secondary: [8009], shards: [5005, 5008, 5011] }] }), champ: { slug: "Ahri", name: "Ahri" } }],
  ["alt-mode-skips-silently", { mode: "aram", rec: ahriRec({ runePages: [] }), champ: { slug: "Ahri", name: "Ahri" } }],
  ["unknown-keystone-tree", { rec: ahriRec({ runePages: [{ runes: [99999, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011] }] }), champ: { slug: "Ahri", name: "Ahri" } }],
  ["long-lists-are-cut", { rec: ahriRec({ runePages: [{ runes: [8112, 8126, 8137, 8135, 8106], secondary: [8009, 8014, 9104], shards: [5005, 5008, 5011, 5001] }], spells: [{ ids: [4, 14, 7] }] }), champ: { slug: "Ahri", name: "Ahri" } }],
  ["single-spell-is-skipped", { rec: ahriRec({ spells: [{ ids: [4] }] }), champ: { slug: "Ahri", name: "Ahri" } }],
  ["no-recommendation", { rec: null, champ: null }],
  ["failures-are-logged", { rec: ahriRec(), champ: { slug: "Ahri", name: "Ahri" }, answers: [{ call: 0, err: "LCU not connected" }, { call: 1, err: "no session" }] }],
  ["success-is-logged", { rec: ahriRec(), champ: { slug: "Ahri", name: "Ahri" }, answers: [{ call: 0 }, { call: 1 }] }],
];

const STORED = JSON.stringify({
  default: { builds: [{ name: "Standard", items: [], off: [] }], active: 0 },
  perChamp: { 103: { builds: [{ name: "Statistics MID", items: [1], off: [2], src: "x", patch: "1" }, { name: "Mine", items: [3020], off: [], fav: true }], active: 1 } },
});

const adoptCases = [
  ["new-champion-container", { rec: ahriRec(), core: ahriRec().core[0] }],
  ["replaces-the-build-of-that-name", { store: { builds_v2: STORED }, rec: ahriRec(), core: ahriRec().core[1] }],
  ["consumables-and-illegal-items-drop", { rec: ahriRec({ starter: [{ ids: [1055, 2003] }], late: [3089, 2003, 999999, 6653, 3006] }), core: { ids: [6672, 3006] } }],
  ["pro-provider-without-patch", { rec: ahriRec({ provider: "ProBuildStats", patch: null }), core: { ids: [3089] } }],
  ["missing-provider-and-position", { rec: ahriRec({ provider: undefined, position: undefined }), core: { ids: [3089] } }],
  ["nothing-legal", { rec: ahriRec({ starter: [], boots: [], late: [] }), core: { ids: [2003, 999999] } }],
  ["unknown-champion", { rec: ahriRec({ championId: 999, context: { championId: 999 } }), core: { ids: [3089] } }],
  ["champion-from-the-context", { rec: ahriRec({ championId: undefined }), core: { ids: [3089] } }],
  ["language-labels-the-name", { lang: "de", rec: ahriRec({ provider: "lolalytics" }), core: { ids: [3089] } }],
  ["arena-context", { mode: "arena", rec: arenaRec(), core: arenaRec().core[0] }],
];

const bannerCases = [
  ["nothing", {}],
  ["nothing-de", { lang: "de" }],
  ["last-pick", { store: { lastChamp_v1: JSON.stringify({ id: 222, name: "Jinx" }) } }],
  ["last-pick-without-id", { store: { lastChamp_v1: JSON.stringify({ id: 0, name: "Jinx" }) } }],
  ["last-pick-string-id", { store: { lastChamp_v1: JSON.stringify({ id: "103", name: "Ahri" }) } }],
  ["banner-pick-beats-the-last-pick", { bannerChamp: { id: 111, name: "Nautilus" }, store: { lastChamp_v1: JSON.stringify({ id: 222, name: "Jinx" }) } }],
  ["champ-select-pick-beats-the-banner", { match: { championId: 103 }, bannerChamp: { id: 111, name: "Nautilus" } }],
  ["champ-select-before-the-pick-shows-no-pick", { match: { championId: null }, bannerChamp: { id: 111, name: "Nautilus" }, store: { lastChamp_v1: JSON.stringify({ id: 222, name: "Jinx" }) } }],
  ["champ-select-unknown-champion-takes-the-draft-name", { match: { championId: 999 }, draft: { name: "Newcomer" } }],
  ["champ-select-unknown-champion-without-a-name", { match: { championId: 999 } }],
  ["profile-recent-match", { profile: { matches: [{ championId: 51 }, { championId: 103 }] } }],
  ["profile-recent-unknown-champion", { profile: { matches: [{ championId: 4242 }] } }],
  ["live-game-champion", { live: { inGame: true, champion: "Jinx" }, match: { championId: 103 } }],
  ["live-game-unknown-name-falls-through", { live: { inGame: true, champion: "Nobody" }, match: { championId: 103 } }],
  ["live-off-game", { live: { inGame: false, champion: "Jinx" }, bannerChamp: { id: 111, name: "Nautilus" } }],
];

const PROBUILDS = { matches: PRO.matches.slice(0, 7) };
const chainCases = [
  ["happy-path-rift", { champion: null, steps: [
    { op: "load", champion: 103, name: "Ahri" }, { op: "meta", n: 0 },
    { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0 },
    { op: "answer", call: 0, ok: PROBUILDS }, { op: "answer", call: 2, ok: SYN },
  ] }],
  ["aram-has-no-probuilds-and-no-synergies", { mode: "aram", recPos: "ARAM", steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 0, ok: aramRec() }, { op: "items", n: 0 },
  ] }],
  ["a-newer-load-drops-every-late-answer", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 },
    { op: "load", champion: 222 }, { op: "meta", n: 1 },
    { op: "answer", call: 1, ok: ahriRec() }, { op: "answer", call: 0, ok: PROBUILDS },
    { op: "answer", call: 3, ok: ahriRec({ championId: 222, context: { championId: 222, queue: "SR" }, position: "ADC" }) }, { op: "items", n: 0 },
    { op: "answer", call: 2, err: "late failure" },
  ] }],
  ["a-late-failure-of-an-old-load-is-dropped", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 },
    { op: "load", champion: 222 },
    { op: "answer", call: 1, err: "provider down" }, { op: "answer", call: 0, err: "pro down" },
    { op: "meta", n: 1 },
  ] }],
  ["a-mode-change-before-the-meta-restarts", { steps: [
    { op: "load", champion: 103 }, { op: "mode", mode: "aram" }, { op: "pos", pos: "ARAM" }, { op: "meta", n: 0 }, { op: "meta", n: 1 },
    { op: "answer", call: 0, ok: aramRec() }, { op: "items", n: 0 },
  ] }],
  ["a-region-change-during-the-item-load-restarts", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec() },
    { op: "store", key: "recRegion_v1", value: "KR" }, { op: "items", n: 0 },
  ] }],
  ["a-region-change-drops-the-probuilds-and-synergies", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0 },
    { op: "store", key: "recRegion_v1", value: "KR" },
    { op: "answer", call: 0, ok: PROBUILDS }, { op: "answer", call: 2, ok: SYN },
  ] }],
  ["an-item-version-change-restarts-after-the-provider", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "itemVersion", value: "16.19.1" },
    { op: "answer", call: 1, ok: ahriRec() }, { op: "meta", n: 1 },
  ] }],
  ["an-item-version-change-before-the-meta-is-no-restart", { steps: [
    { op: "load", champion: 103 }, { op: "itemVersion", value: "16.19.1" }, { op: "meta", n: 0 },
    { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0 },
  ] }],
  ["a-failed-meta-shows-the-error-and-retries", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0, err: "CDN down" }, { op: "retry" }, { op: "meta", n: 1 },
  ] }],
  ["an-unknown-champion-fails", { steps: [{ op: "load", champion: 999 }, { op: "meta", n: 0 }] }],
  ["an-incompatible-answer-fails", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec({ championId: 222 }) },
  ] }],
  ["an-unavailable-answer-with-diagnostics", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 },
    { op: "answer", call: 1, ok: { championId: 103, position: "MID", context: { championId: 103, queue: "SR" }, status: "unavailable", patch: null, diagnostics: [{ reason: "source-mode-mismatch" }], core: [], starter: [], boots: [], spells: [], runePages: [], skills: null } },
    { op: "lang", lang: "de" }, { op: "retry" },
  ] }],
  ["an-unavailable-answer-without-diagnostics", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 },
    { op: "answer", call: 1, ok: { championId: 103, position: "MID", context: { championId: 103, queue: "SR" }, status: "unavailable", diagnostics: [] } },
  ] }],
  ["a-provider-failure-shows-the-error", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, err: "preview backend unavailable (simulated)" },
    { op: "answer", call: 0, err: "probuildstats: 503" },
  ] }],
  ["a-failed-item-load-shows-the-error", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0, err: "item.json 404" },
  ] }],
  ["a-failed-probuilds-load-shows-its-card", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 0, err: "op.gg: 503" },
  ] }],
  ["empty-hero-and-language", { steps: [{ op: "lang", lang: "de" }, { op: "load", champion: 103 }, { op: "lang", lang: "en" }] }],
  ["the-synergies-follow-the-language", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0 },
    { op: "answer", call: 2, ok: SYN }, { op: "lang", lang: "de" },
  ] }],
  ["a-synergy-failure-is-only-logged", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0 },
    { op: "answer", call: 2, err: "op.gg Synergien: 429" },
  ] }],
  ["a-reload-of-the-same-champion-keeps-the-variant", { steps: [
    { op: "load", champion: 103 }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: ahriRec() }, { op: "items", n: 0 },
    { op: "load", champion: 103 }, { op: "meta", n: 1 }, { op: "answer", call: 4, ok: ahriRec() }, { op: "items", n: 1 },
  ] }],
];

const cases = [
  { id: "catalog", fn: "Date.__recModelOracle", args: ["catalog", {}] },
  ...renderCases.map(([id, spec]) => ({ id: `render-${id}`, fn: "Date.__recModelOracle", args: ["render", spec] })),
  ...headCases.map(([id, spec]) => ({ id: `head-${id}`, fn: "Date.__recModelOracle", args: ["head", spec] })),
  ...compatCases.map(([id, spec]) => ({ id: `compat-${id}`, fn: "Date.__recModelOracle", args: ["compat", spec] })),
  ...matchCases.map(([id, spec]) => ({ id: `matches-${id}`, fn: "Date.__recModelOracle", args: ["matches", spec] })),
  ...contextCases.map(([id, spec]) => ({ id: `context-${id}`, fn: "Date.__recModelOracle", args: ["context", spec] })),
  ...synCases.map(([id, spec]) => ({ id: `synergies-${id}`, fn: "Date.__recModelOracle", args: ["synergies", spec] })),
  ...proCases.map(([id, spec]) => ({ id: `pro-${id}`, fn: "Date.__recModelOracle", args: ["pro", spec] })),
  ...importCases.map(([id, spec]) => ({ id: `import-${id}`, fn: "Date.__recModelOracle", args: ["import", spec] })),
  ...adoptCases.map(([id, spec]) => ({ id: `adopt-${id}`, fn: "Date.__recModelOracle", args: ["adopt", spec] })),
  ...chainCases.map(([id, spec]) => ({ id: `chain-${id}`, fn: "Date.__recModelOracle", args: ["chain", spec] })),
  ...bannerCases.map(([id, spec]) => ({ id: `banner-${id}`, fn: "Date.__recModelOracle", args: ["banner", spec] })),
];

// JSON.stringify drops `undefined` members of the recorded arguments; the
// cases are recorded with the arguments as the golden file stores them, so
// what the JS ran on and what the Rust test reads are the same document.
for (const caseDef of cases) caseDef.args = JSON.parse(JSON.stringify(caseDef.args));

async function runOp(op, spec) {
  switch (op) {
    case "catalog": {
      const { win, real } = await makeWindow({});
      win.close();
      return real;
    }
    case "render": return runRender(spec);
    case "head": return runHead(spec);
    case "synergies": return runSynergies(spec);
    case "pro": return runPro(spec);
    case "import": return runImport(spec);
    case "adopt": return runAdopt(spec);
    case "chain": return runChain(spec);
    case "banner": return runBanner(spec);
    default: return runPure(op, spec);
  }
}

const keyOf = (op, spec) => JSON.stringify([op, spec]);
const results = new Map();
for (const caseDef of cases) {
  try {
    results.set(keyOf(...caseDef.args), plain(await runOp(...caseDef.args)));
  } catch (error) {
    throw new Error(`oracle case ${caseDef.id}: ${error.message}`, { cause: error });
  }
}

FixedDate.__recModelOracle = (op, spec) => results.get(keyOf(op, spec));

export default {
  module: "rec_model",
  scripts: [],
  cases,
};
