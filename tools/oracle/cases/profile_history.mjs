// Golden cases for the `profile_history` module of companion-core: the match
// rows, the performance chart, the match detail (rune board, skill panel, gold
// curve, teams), the history source rule and the sync notes of the profile
// tab (ui/profile-view.js:347-1450, ui/main.js:840-1385).
//
// The real scripts run in their own sandbox: shared.js and dom.js, then
// profile-view.js, and two slices of main.js (the timeline caches and the
// history block), because main.js as a whole needs the live window. The DOM
// helpers of dom.js (el, imgEl, svgEl, stateCard) are replaced by a recording
// fake after dom.js loaded, so `fullSkillOrder`, `timeAgo` and `fmtTime` are
// the real ones. The projections below turn the recorded node trees into the
// semantic fields the Rust view models carry. `I18N.t` answers the key, or for
// the few keys that take tokens the key followed by one `{token}` per token,
// so a recorded text proves which tokens the port substitutes; the "templates"
// case records that table for the Rust side.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");

// The preview fixtures that stand in for the match commands: the roundtrip
// tests of companion-ipc read them (fixtures.js is a browser IIFE, see
// cases/profile_payloads.mjs).
const fixtureSandbox = { window: {}, console, Date: FixedDate };
vm.createContext(fixtureSandbox);
vm.runInContext(readFileSync(join(UI_DIR, "..", "tools", "preview", "fixtures.js"), "utf8"), fixtureSandbox, {
  filename: "tools/preview/fixtures.js",
});
const FIXTURES = fixtureSandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;

const TEMPLATES = {
  "profile.match.placement": "profile.match.placement{n}",
  "profile.skill.sub": "profile.skill.sub{levels}",
  "profile.detail.team": "profile.detail.team{n}",
  "history.syncedN": "history.syncedN{n}",
  "history.riotBackfillDone": "history.riotBackfillDone{n}",
  "history.stored": "history.stored{n}",
};

function fakeNode(tag, cls, text) {
  const node = {
    tag,
    className: cls || "",
    _text: text == null ? "" : String(text),
    attrs: {},
    children: [],
    title: "",
    alt: undefined,
    dataset: {},
    hidden: false,
    isConnected: true,
    classList: {
      add(name) { node.className = node.className ? `${node.className} ${name}` : name; },
      remove(name) { node.className = node.className.split(" ").filter((part) => part && part !== name).join(" "); },
      toggle() {},
    },
    get textContent() { return node._text; },
    set textContent(value) { node._text = String(value); node.children = []; },
    get childElementCount() { return node.children.filter((child) => child.tag).length; },
    setAttribute(key, value) { node.attrs[key] = String(value); },
    removeAttribute(key) { delete node.attrs[key]; },
    appendChild(child) { node.children.push(child); return child; },
    append(...children) { node.children.push(...children); },
    prepend(...children) { node.children.unshift(...children); },
    remove() { node.removed = true; node.isConnected = false; },
    replaceChildren(...children) { node.children = children; },
    addEventListener() {},
    querySelector(selector) {
      const wanted = selector.replace(/^\./, "");
      const walk = (parent) => {
        for (const child of parent.children) {
          if (child.tag && child.className.split(" ").includes(wanted)) return child;
          const inner = child.tag ? walk(child) : null;
          if (inner) return inner;
        }
        return null;
      };
      return walk(node);
    },
    style: { setProperty() {} },
  };
  return node;
}

const sandbox = {
  window: {
    addEventListener: () => {},
    __TAURI__: { event: { listen: async () => () => {} }, core: { invoke: async () => null } },
  },
  document: {
    getElementById: () => null,
    querySelector: () => null,
    querySelectorAll: () => [],
    createElement: () => fakeNode("x"),
    addEventListener: () => {},
    body: { classList: { add() {}, remove() {}, contains: () => false } },
    createTextNode: (value) => ({ textContent: String(value) }),
  },
  console: { log() {}, warn() {}, error() {} },
  AppStorage: { getItem: () => null, setItem() {}, removeItem() {} },
  setTimeout: () => 0,
  clearTimeout: () => {},
  I18N: { getLang: () => sandbox.__lang, t: (key) => TEMPLATES[key] ?? key },
  __lang: "en",
  __nowMs: 1700000000000,
  __invokeLog: [],
  __invokeScript: {},
  __notes: [],
};
class PinnedDate extends Date {
  constructor(...args) { super(...(args.length > 0 ? args : [sandbox.__nowMs])); }
  static now() { return sandbox.__nowMs; }
}
sandbox.Date = PinnedDate;
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
const load = (file, name) => vm.runInContext(readFileSync(join(UI_DIR, file), "utf8"), sandbox, { filename: name ?? `ui/${file}` });
load("shared.js");
load("dom.js");

// The recording fakes replace the real DOM builders after dom.js loaded.
sandbox.el = (tag, cls, text) => fakeNode(tag, cls, text);
sandbox.imgEl = (url, cls, title) => {
  const node = fakeNode("img", cls);
  node.src = url ?? null;
  node.title = title || "";
  node.alt = title || "";
  return node;
};
sandbox.svgEl = (viewBox, shapes, cls, size) => {
  const node = fakeNode("svg", "");
  node.attrs.viewBox = viewBox;
  if (size) { node.attrs.width = size; node.attrs.height = size; }
  if (cls) node.attrs.class = cls;
  node.attrs["aria-hidden"] = "true";
  node.shapes = shapes.map((shape) => ({ tag: shape.tag, attrs: { ...shape.attrs } }));
  return node;
};
sandbox.stateCard = (kind, titleKey, bodyKey) => {
  const node = fakeNode("div", `state-card state-card--${kind}`);
  node.card = { kind, title: titleKey, body: bodyKey ?? null };
  return node;
};
sandbox.providerDiagnostic = (error) => {
  const node = fakeNode("details", "data-provenance");
  node.diagnostic = String(error);
  return node;
};
// The history note keeps every text it was given: the sync notes are overwritten by
// the refill that follows them, and the order is part of the behavior.
function noteNode() {
  const node = fakeNode("div", "history-note");
  node.notes = [];
  Object.defineProperty(node, "textContent", { get: () => node._text, set: (value) => { node._text = String(value); node.notes.push(String(value)); }, configurable: true });
  return node;
}
// dom.js declares `$` as a const over document.getElementById, so the stub lives there.
sandbox.document.getElementById = (id) => (id === "history-note" ? sandbox.__noteNode : null);
sandbox.log = () => {};
// One scripted backend: an answer is a value, the string "echo" (a detail that
// names the requested game) or { reject, error }.
sandbox.invoke = (command, args) => {
  sandbox.__invokeLog.push({ command, args: JSON.parse(JSON.stringify(args ?? {})) });
  let answer = sandbox.__invokeScript[command];
  if (answer === "echo") answer = { gameId: args.gameId, participants: command === "get_match_timeline" ? {} : [] };
  if (answer && answer.reject) return Promise.reject(answer.error);
  return Promise.resolve(answer === undefined ? null : answer);
};
sandbox.switchTab = () => {};
sandbox.selectChampion = () => {};
sandbox.profileFavorites = () => fakeNode("section", "profile-favorites");
load("profile-view.js");

// The two main.js slices: the timeline caches, and the history block.
const mainSource = readFileSync(join(UI_DIR, "main.js"), "utf8");
function slice(from, to) {
  const start = mainSource.indexOf(from);
  const end = mainSource.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`main.js marker missing: ${from} .. ${to}`);
  return mainSource.slice(start, end);
}
vm.runInContext(slice("// Cache the match timeline per game", "// Compact summary of the loaded matches"), sandbox, { filename: "ui/main.js:timelines" });
// matchesSection is replaced by a recorder; the history block is the real code.
vm.runInContext(
  slice("// The profile tab reads history from state.sqlite3 first.", "let recPos = ").replace(
    /^/,
    "",
  ),
  sandbox,
  { filename: "ui/main.js:history" },
);
vm.runInContext(
  "var __matchesSectionCalls = []; matchesSection = function (matches) { __matchesSectionCalls.push(matches.map((m) => m.gameId)); return el('div', 'matches-section'); };",
  sandbox,
);

function call(expression, ...args) {
  sandbox.__args = args;
  return vm.runInContext(`(${expression}).apply(globalThis, globalThis.__args)`, sandbox, { filename: `oracle:${expression}` });
}

const plain = (value) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));

// The icon catalog the cases run against.

// DELIBERATELY SYNTHETIC: two reduced trees with the ids of the cases below, in
// the order of the real document, several options without a name or icon in
// the flat index above. They stand for the edge cases of the catalog (unknown
// options, a tree missing from the index); the real five-tree document with its
// complete flat index is the `runeBoardReal` family further down.
const SYNTHETIC_RUNE_TREES = [

  { id: 8000, name: "Precision", icon: "perk-images/Styles/7201_Precision.png", slots: [
    { runes: [{ id: 8005 }, { id: 8021 }, { id: 8010 }] },
    { runes: [{ id: 9101 }, { id: 9111 }, { id: 8009 }] },
    { runes: [{ id: 9104 }, { id: 9105 }, { id: 9103 }] },
    { runes: [{ id: 8014 }, { id: 8017 }] },
  ] },
  { id: 8100, name: "Domination", icon: "perk-images/Styles/7200_Domination.png", slots: [
    { runes: [{ id: 8112 }, { id: 8128 }] },
    { runes: [{ id: 8126 }, { id: 8139 }] },
    { runes: [{ id: 8137 }, { id: 8141 }] },
    { runes: [{ id: 8135 }, { id: 8105 }] },
  ] },
];

const V = "16.18.1";
const CATALOG = {
  version: V,
  champs: {
    15: { slug: "Sivir", name: "Sivir", abilities: { Q: "SivirQ.png", W: "SivirW.png", E: "SivirE.png", R: "SivirR.png" } },
    40: { slug: "Janna", name: "Janna", abilities: {} },
    51: { slug: "Caitlyn", name: "Caitlyn", abilities: { Q: "CaitlynQ.png", W: "CaitlynW.png", E: "CaitlynE.png", R: "CaitlynR.png" } },
    62: { slug: "MonkeyKing", name: "Wukong", abilities: {} },
    103: { slug: "Ahri", name: "Ahri", abilities: { Q: "AhriQ.png", W: "AhriW.png", E: "AhriE.png", R: "AhriR.png" } },
    222: { slug: "Jinx", name: "Jinx", abilities: { Q: "JinxQ.png", W: "JinxW.png", E: "JinxE.png", R: "JinxR.png" } },
  },
  runes: {
    8000: { icon: "perk-images/Styles/7201_Precision.png", name: "Precision" },
    8005: { icon: "perk-images/Styles/Precision/PressTheAttack/PressTheAttack.png", name: "Press the Attack", tree: 8000 },
    8009: { icon: "perk-images/Styles/Precision/PresenceOfMind/PresenceOfMind.png", name: "Presence of Mind", tree: 8000 },
    8014: { icon: "perk-images/Styles/Precision/CoupDeGrace/CoupDeGrace.png", name: "Coup de Grace", tree: 8000 },
    8100: { icon: "perk-images/Styles/7200_Domination.png", name: "Domination" },
    8112: { icon: "perk-images/Styles/Domination/Electrocute/Electrocute.png", name: "Electrocute", tree: 8100 },
    8126: { icon: "perk-images/Styles/Domination/CheapShot/CheapShot.png", name: "Cheap Shot", tree: 8100 },
    8137: { icon: "perk-images/Styles/Domination/SixthSense/SixthSense.png", name: "Sixth Sense", tree: 8100 },
    9104: { icon: "perk-images/Styles/Precision/LegendAlacrity/LegendAlacrity.png", name: "Legend: Alacrity", tree: 8000 },
  },
  spells: {
    4: { img: "SummonerFlash.png", name: "Flash" },
    7: { img: "SummonerHeal.png", name: "Heal" },
    14: { img: "SummonerDot.png", name: "Ignite" },
  },
  items: {
    3006: { name: "Berserker's Greaves", image: "3006.png" },
    3153: { name: "Blade of the Ruined King", image: "3153.png" },
    6653: { name: "", image: "6653.png" },
  },
  runeTrees: SYNTHETIC_RUNE_TREES,
};

function install(catalog) {
  const spec = catalog ?? CATALOG;
  vm.runInContext(
    `LolData.version = ${JSON.stringify(spec.version)}; LolData.metaVersion = ${JSON.stringify(spec.version)}; LolData.itemVersion = ${JSON.stringify(spec.version)};`
      + ` LolData.champs = ${JSON.stringify(spec.champs)}; LolData.runes = ${JSON.stringify(spec.runes)};`
      + ` LolData.spells = ${JSON.stringify(spec.spells)}; LolData.items = ${JSON.stringify(spec.items)};`
      + ` LolData.runeTrees = ${JSON.stringify(spec.runeTrees ?? null)};`,
    sandbox,
  );
}

// Projections of the recorded node trees into the fields the view models carry.

const cls = (node) => node.className;
const hasClass = (node, name) => node.className.split(" ").includes(name);
const icon = (node) => ({ src: node.src ?? null, title: node.title });

function projectRunesPreview(box) {
  if (!box) return null;
  const [keyImg, copy] = box.children;
  const name = copy.children.find((child) => child.className === "match-rune-name");
  const minis = copy.children.find((child) => child.className === "match-rune-minis");
  return {
    key: icon(keyImg),
    name: name ? name.textContent : null,
    minis: minis.children.map((node) => (node.tag === "img" ? { cls: node.className, ...icon(node) } : { cls: node.className })),
    title: box.title || null,
  };
}

function projectRow(entry) {
  const row = entry.children[0];
  const [champBox, meta, ...rest] = row.children;
  const build = rest.find((node) => node.className === "match-build");
  const stats = rest.find((node) => node.className === "match-stats");
  const kdaBox = rest.find((node) => node.className === "match-kdabox");
  const [kdaNode, ratio] = kdaBox.children;
  const badges = meta.children.find((node) => node.className === "match-badges");
  const lane = meta.children.find((node) => node.className === "match-lane");
  return {
    entryCls: entry.className,
    rowCls: row.className,
    champion: icon(champBox.children[0]),
    level: champBox.children[1] ? champBox.children[1].textContent : null,
    queue: meta.children[0].textContent,
    result: meta.children[1].textContent,
    time: meta.children[2].textContent,
    lane: lane ? lane.textContent : null,
    badges: badges ? badges.children.map((chip) => ({ key: chip.dataset.i18n, text: chip.textContent })) : [],
    runes: build ? projectRunesPreview(build.children.find((node) => node.className === "match-runes")) : null,
    spells: build ? (build.children.find((node) => node.className === "match-spells")?.children ?? []).map(icon) : [],
    items: build ? (build.children.find((node) => node.className === "match-items")?.children ?? []).map(icon) : [],
    stats: stats.children.map((node) => ({ cls: node.className, text: node.textContent })),
    kda: kdaNode.children.filter((node) => node.className !== "kda-sep").map((node) => node.textContent),
    ratio: ratio.textContent,
    expandable: hasClass(row, "expandable"),
    title: row.title || null,
    chevron: kdaBox.children[2] ? "caret" : null,
  };
}

function projectPerf(block) {
  if (!block) return null;
  const [legend, note, grid, labels] = block.children;
  const [left, svg, right] = grid.children;
  return {
    legend: legend.children.map((item) => ({ swatch: item.children[0].className, text: item.children[1].textContent })),
    note: note.textContent,
    left: left.children.map((node) => node.textContent),
    right: right.children.map((node) => node.textContent),
    viewBox: svg.attrs.viewBox,
    cls: svg.attrs.class,
    preserve: svg.attrs.preserveAspectRatio,
    role: svg.attrs.role,
    aria: svg.attrs["aria-label"],
    shapes: svg.shapes,
    labels: labels.children.map((node) => node.textContent),
  };
}

// The board node of `mdRuneBoardV2` as the fields the Rust model carries.
function projectBoard(board) {
  if (!board) return null;
  const option = (node) => {
    // The tree selector row holds bare images.
    if (node.tag === "img") return { cls: node.className, src: node.src ?? null, title: node.title, on: hasClass(node, "on"), mark: false };
    const img = node.children.find((child) => child.tag === "img");
    const dot = node.children.find((child) => child.tag === "span" && child.className.startsWith("shard-dot"));
    return {
      cls: img ? img.className : dot.className,
      src: img ? img.src : null,
      title: img ? img.title : dot.textContent,
      on: hasClass(node, "is-selected"),
      mark: node.children.some((child) => child.className === "rune-selected-mark"),
    };
  };
  return {
    aria: board.attrs["aria-label"],
    role: board.attrs.role,
    cols: board.children.filter((col) => col.className === "md-rune-col").map((col) => col.children.map((line) => (
      line.className === "md-rune-shards"
        ? { shards: line.children.map((row) => row.children.map(option)) }
        : { line: line.className, options: line.children.map(option) }
    ))),
  };
}

// The real runesReforged.json (checked in for the backend test) loaded through
// the real `LolData.loadMeta`: the three documents are served from memory, and
// what `loadMeta` installs (the flat rune index with the legacy runes, and the
// tree document) is what the board cases run against. The state `loadMeta`
// touches is put back, every case installs its own catalog anyway.
const REAL_RUNES_FILE = join(UI_DIR, "..", "crates", "companion-backend", "tests", "fixtures", "runes_reforged_16.18.1_en_US.json");
let realCatalogLoad = null;
function realCatalog() {
  realCatalogLoad ||= (async () => {
    const version = "16.18.1";
    const documents = {
      championFull: { version, data: { Ahri: { key: "103", id: "Ahri", name: "Ahri", spells: [] } } },
      runesReforged: JSON.parse(readFileSync(REAL_RUNES_FILE, "utf8")),
      summoner: { version, data: { Flash: { key: "4", name: "Flash", image: { full: "SummonerFlash.png" } } } },
    };
    sandbox.__realDocuments = documents;
    const kept = vm.runInContext(
      `(() => {
        const names = ["fetchJson", "loadVersion", "requestedLocale", "version", "metaVersion", "metaLocaleFile", "champs", "runes", "runeTrees", "spells"];
        const kept = Object.fromEntries(names.map((name) => [name, LolData[name]]));
        LolData.version = ${JSON.stringify(version)};
        LolData.loadVersion = () => Promise.resolve(${JSON.stringify(version)});
        LolData.requestedLocale = () => "en_US";
        LolData.fetchJson = (url) => Promise.resolve(globalThis.__realDocuments[url.split("/").pop().replace(".json", "")]);
        LolData.metaVersion = null;
        LolData.metaLocaleFile = null;
        LolData.champs = null; LolData.runes = null; LolData.runeTrees = null; LolData.spells = null;
        globalThis.__keptMeta = kept;
        return LolData.loadMeta();
      })()`,
      sandbox,
    );
    await kept;
    const lolData = vm.runInContext("LolData", sandbox);
    const real = plain({ version, runes: lolData.runes, runeTrees: lolData.runeTrees });
    vm.runInContext("Object.assign(LolData, globalThis.__keptMeta); delete globalThis.__keptMeta;", sandbox);
    return real;
  })();
  return realCatalogLoad;
}

// The bridge the golden cases call: args[0] names the recorded operation.

FixedDate.__profileHistoryOracle = (op, ...args) => {
  switch (op) {
    case "templates":
      return TEMPLATES;
    case "catalog":
      return CATALOG;
    case "fixture": {
      const value = { matches: FIXTURES.ownProfile.matches, detail: FIXTURES.matchDetail, timeline: FIXTURES.matchTimeline, v5: FIXTURES.matchTimelineV5.timeline }[args[0]];
      if (value === undefined) throw new Error(`profile_history oracle: unknown fixture ${args[0]}`);
      return JSON.parse(JSON.stringify(value));
    }
    case "row": {
      const [row, lang] = args;
      install();
      sandbox.__lang = lang ?? "en";
      try {
        return projectRow(call("matchRow", row));
      } finally {
        sandbox.__lang = "en";
      }
    }
    case "perf": {
      const [rows] = args;
      install();
      return projectPerf(call("perfChartV2", rows));
    }
    case "normalizeRunes":
      return plain(call("normalizeRunes", args[0]));
    case "runesPreview": {
      install();
      return projectRunesPreview(call("matchRunesPreview", args[0]));
    }
    case "runeBoard":
    case "runeBoardTrees":
    case "runeBoardWith": {
      // With the runesReforged document the board draws every option of every
      // slot; without it (or with anything that is no list) it falls back to
      // the chosen runes. `runeBoard` is the fallback, `runeBoardTrees` the
      // synthetic trees of the catalog, `runeBoardWith` the trees its second
      // argument names.
      const runeTrees = op === "runeBoardWith" ? args[1] : op === "runeBoardTrees" ? CATALOG.runeTrees : null;
      install({ ...CATALOG, runeTrees });
      return projectBoard(call("mdRuneBoardV2", args[0]));
    }
    case "realFlatIndex":
      return realCatalog().then((real) => real.runes);
    case "runeBoardReal":
      // The real runesReforged.json and the flat index the running loadMeta
      // derived from it.
      return realCatalog().then((real) => {
        install({ ...CATALOG, version: real.version, runes: real.runes, runeTrees: real.runeTrees });
        return projectBoard(call("mdRuneBoardV2", args[0]));
      });
    case "detailStrip": {
      install();
      const [participant, mode] = args;
      sandbox.__ctx = { runesApplicable: mode === "RIFT" || mode === "ARAM" };
      const strip = call("(p) => mdPlayerDetailStrip(p, globalThis.__ctx)", participant);
      return strip.children.map((node) => (node.tag === "img" ? { cls: node.className, ...icon(node) } : { cls: node.className, text: node.textContent }));
    }
    case "skillOrder":
      return plain(call("fullSkillOrder", args[0], args[1]));
    case "skills": {
      // { timeline, me, m } -> the panel the timeline promise fills.
      const [timeline, me, m] = args;
      install();
      sandbox.__timeline = timeline;
      const realLoadTimeline = sandbox.loadTimeline;
      vm.runInContext("loadTimeline = (gameId) => globalThis.__timeline === 'reject' ? Promise.reject(new Error('x')) : Promise.resolve(globalThis.__timeline);", sandbox);
      const host = fakeNode("div", "md-main");
      call("appendSkillPanel", host, m, me);
      const panel = host.children[0] ?? null;
      return new Promise((resolve) => setImmediate(resolve)).then(() => {
        sandbox.loadTimeline = realLoadTimeline;
        if (!panel) return { present: false };
        if (panel.removed) return { present: false, removed: true };
        if (panel.children.length === 1 && panel.children[0].className === "match-detail-note") return { present: true, loading: true };
        const [lead, grid] = panel.children;
        const [title, ...restLead] = lead.children;
        const sub = restLead.find((node) => node.className === "md-skill-sub");
        const prio = restLead.find((node) => node.className === "md-skill-prio");
        const tile = (node) => ({
          cls: node.className,
          key: node.children.find((child) => child.tag === "b").textContent,
          img: node.children.find((child) => child.tag === "img")?.src ?? null,
          title: node.title,
        });
        return {
          present: true,
          title: title.textContent,
          sub: sub ? sub.textContent : null,
          prio: prio ? prio.children.map((node) => (node.className === "md-skill-arrow" ? { arrow: node.textContent } : tile(node))) : [],
          prioHidden: prio ? prio.attrs["aria-hidden"] : null,
          aria: grid.attrs["aria-label"],
          role: grid.attrs.role,
          cells: grid.children.map((node) => (node.tag === "span" && node.className === "" && node.textContent === "" ? { corner: true }
            : node.className === "lv" ? { lv: node.textContent }
            : node.className.startsWith("md-abil") ? tile(node)
            : { cls: node.className, text: node.textContent })),
        };
      });
    }
    case "gold": {
      const [v5, me, m, connected] = args;
      sandbox.__v5 = v5;
      const realLoadTimelineV5 = sandbox.loadTimelineV5;
      vm.runInContext("loadTimelineV5 = (gameId) => Promise.resolve(globalThis.__v5);", sandbox);
      const host = fakeNode("div", "md-main");
      host.isConnected = connected !== false;
      call("appendGoldPanel", host, m, me);
      return new Promise((resolve) => setImmediate(resolve)).then(() => {
        sandbox.loadTimelineV5 = realLoadTimelineV5;
        const panel = host.children[0];
        if (!panel) return null;
        const [title, svg, labels] = panel.children;
        return {
          title: title.textContent,
          viewBox: svg.attrs.viewBox,
          cls: svg.attrs.class,
          role: svg.attrs.role,
          aria: svg.attrs["aria-label"],
          hidden: svg.attrs["aria-hidden"] ?? null,
          shapes: svg.shapes,
          time: labels.children[0].textContent,
          gold: labels.children[1].textContent,
        };
      });
    }
    case "goldAt":
      return call("goldAt", args[0], args[1]);
    case "fmtMinutes":
      return call("fmtMinutes", args[0]);
    case "teams": {
      const [parts, mRow, detail, account] = args;
      install();
      vm.runInContext(`displayedProfileData = ${JSON.stringify(account ?? null)};`, sandbox);
      const me = call("findSelfParticipant", parts, mRow);
      const context = call("(m, d) => LolData.normalizeContext({ ...m, ...d })", mRow, detail ?? {});
      sandbox.__ctx = context;
      const side = call("(parts, me, gameId, ctx) => mdSideTeams(parts, me, gameId, { entry: null, btn: null }, ctx)", parts, me, mRow.gameId, context);
      const loadoutOf = (node) => node ? node.children.map((child) => (child.tag === "img" ? { cls: child.className, ...icon(child), alt: child.alt } : { cls: child.className })) : null;
      return {
        meIndex: me == null ? null : parts.indexOf(me),
        teams: side.children.map((team) => {
          const [head, list] = team.children;
          const result = head.children[1];
          return {
            teamId: team.dataset.teamId ?? null,
            unknown: team.dataset.unknownTeam ?? null,
            label: head.children[0].textContent,
            mine: hasClass(head.children[0], "mine"),
            result: result ? { cls: result.className, text: result.textContent } : null,
            listRole: list.attrs.role,
            players: list.children.map((wrap) => {
              const row = wrap.children[0];
              const [first, copy, ...rest] = row.children;
              const loadout = rest.find((node) => node.className === "md-player-loadout");
              const kda = rest.find((node) => node.className === "md-player-kda");
              const dmg = rest.find((node) => node.className === "md-player-dmg");
              const toggle = first.tag === "button";
              const nameNode = copy.children[0];
              return {
                role: wrap.attrs.role,
                rowCls: row.className,
                toggle,
                toggleAttrs: toggle ? { expanded: first.attrs["aria-expanded"], controls: first.attrs["aria-controls"], title: first.title, label: first.attrs["aria-label"], type: first.type ?? null } : null,
                champ: icon(toggle ? first.children[0] : first),
                name: { tag: nameNode.tag, cls: nameNode.className, text: nameNode.textContent, title: nameNode.title || null, label: nameNode.attrs["aria-label"] ?? null },
                sub: copy.children[1].textContent,
                placement: copy.children[2] ? copy.children[2].textContent : null,
                loadout: loadoutOf(loadout),
                loadoutAria: loadout ? loadout.attrs["aria-label"] : null,
                kda: kda.textContent,
                dmg: { text: dmg.textContent, title: dmg.title },
              };
            }),
          };
        }),
      };
    }
    case "fill": {
      // { stored, live, queueId } -> which matches the history shows and the note.
      const [spec] = args;
      sandbox.__invokeLog.length = 0;
      sandbox.__invokeScript = { get_match_history: spec.stored === "reject" ? { error: "db locked", reject: true } : spec.stored };
      sandbox.__noteNode = noteNode();
      vm.runInContext(`historyState.queueId = ${JSON.stringify(spec.queueId ?? null)}; __matchesSectionCalls.length = 0;`, sandbox);
      const body = fakeNode("div", "history-body");
      return call("fillHistory", body, spec.live).then(() => ({
        calls: sandbox.__invokeLog.map((entry) => ({ command: entry.command, args: entry.args })),
        shown: vm.runInContext("__matchesSectionCalls.slice()", sandbox),
        empty: body.children.length === 1 && body.children[0].card ? body.children[0].card : null,
        notes: sandbox.__noteNode.notes,
      }));
    }
    case "sync":
    case "backfill": {
      const [spec] = args;
      sandbox.__invokeLog.length = 0;
      sandbox.__invokeScript = {
        [op === "sync" ? "sync_match_history" : "riot_backfill"]: spec.answer,
        get_match_history: spec.stored ?? [],
      };
      sandbox.__noteNode = noteNode();
      sandbox.AppStorage = { getItem: (key) => (spec.storage ?? {})[key] ?? null, setItem() {}, removeItem() {} };
      const button = fakeNode("button", "history-sync", "label");
      const states = [];
      Object.defineProperty(button, "disabled", { get: () => button._disabled, set: (value) => { button._disabled = value; states.push(`disabled=${value}`); } });
      const nodeText = Object.getOwnPropertyDescriptor(button, "textContent");
      Object.defineProperty(button, "textContent", { get: nodeText.get, set: (value) => { nodeText.set.call(button, value); states.push(`text=${value}`); } });
      const body = fakeNode("div", "history-body");
      vm.runInContext("__matchesSectionCalls.length = 0; historyState.queueId = null; historyState.syncing = false;", sandbox);
      const fn = op === "sync" ? "runSync" : "runRiotBackfill";
      return call(fn, button, body, []).then(() => ({
        states,
        notes: sandbox.__noteNode.notes,
        calls: sandbox.__invokeLog.map((entry) => ({ command: entry.command, args: entry.args })),
        syncing: vm.runInContext("historyState.syncing", sandbox),
      }));
    }
    case "bar": {
      // The filter bar: which options and whether the backfill button exists.
      const [spec] = args;
      sandbox.AppStorage = { getItem: (key) => (spec.storage ?? {})[key] ?? null, setItem() {}, removeItem() {} };
      vm.runInContext(`historyState.queueId = ${JSON.stringify(spec.queueId ?? null)};`, sandbox);
      const bar = call("historyBar", fakeNode("div", "history-body"), []);
      const [label, select, ...rest] = bar.children;
      return {
        label: { text: label.textContent, htmlFor: label.htmlFor ?? null },
        select: { id: select.id, options: select.children.map((option) => ({ text: option.textContent, value: option.value, selected: !!option.selected })) },
        buttons: rest.filter((node) => node.tag === "button").map((node) => ({ id: node.id ?? null, text: node.textContent })),
        note: { id: rest[rest.length - 1].id, live: rest[rest.length - 1].attrs["aria-live"] },
      };
    }
    case "detailCache": {
      // Opens `ids` in order through loadMatchDetail and records the session cache.
      const [spec] = args;
      sandbox.__invokeScript = { get_match_detail: "echo" };
      vm.runInContext("matchDetailCache.clear();", sandbox);
      const run = async () => {
        for (const id of spec.ids) await call("loadMatchDetail", fakeNode("div", "match-detail"), { gameId: id });
        return vm.runInContext("[...matchDetailCache.keys()]", sandbox);
      };
      return run();
    }
    case "timelines": {
      // loadTimeline / loadTimelineV5 over `ids`: the keys the cache keeps and how often the backend was asked.
      const [spec] = args;
      sandbox.__invokeLog.length = 0;
      const command = spec.v5 ? "get_match_v5_timeline" : "get_match_timeline";
      sandbox.__invokeScript = { [command]: spec.reject ? { reject: true, error: "boom" } : "echo" };
      vm.runInContext("timelineCache.clear(); timelineV5Cache.clear();", sandbox);
      const load = spec.v5 ? "loadTimelineV5" : "loadTimeline";
      const cache = spec.v5 ? "timelineV5Cache" : "timelineCache";
      const run = async () => {
        const settled = [];
        if (spec.concurrent) {
          settled.push(...await Promise.allSettled(spec.ids.map((id) => call(load, id))));
        } else {
          for (const id of spec.ids) settled.push(...await Promise.allSettled([call(load, id)]));
        }
        return {
          keys: vm.runInContext(`[...${cache}.keys()]`, sandbox),
          calls: sandbox.__invokeLog.length,
          results: settled.map((entry) => (entry.status === "fulfilled" ? (entry.value === null ? "null" : "value") : "rejected")),
        };
      };
      return run();
    }
    case "detailOutcome": {
      // loadMatchDetail against scripted answers: which commands run, what the panel ends as.
      const [spec] = args;
      sandbox.__invokeLog.length = 0;
      sandbox.__invokeScript = { get_match_detail: spec.lcu, get_match_details: spec.db };
      vm.runInContext("matchDetailCache.clear();", sandbox);
      const panel = fakeNode("div", "match-detail");
      panel.isConnected = spec.connected !== false;
      return call("loadMatchDetail", panel, { gameId: 7 }).then(() => ({
        calls: sandbox.__invokeLog.map((entry) => entry.command),
        panel: panel.children.map((node) => (node.card ? { card: node.card } : node.diagnostic !== undefined ? { diagnostic: node.diagnostic } : { cls: node.className, text: node.textContent })),
        cached: vm.runInContext("[...matchDetailCache.keys()]", sandbox),
      }));
    }
    default:
      throw new Error(`profile_history oracle: unknown op ${op}`);
  }
};


const c = (id, ...args) => ({ id, fn: "Date.__profileHistoryOracle", args });
const NOW = 1700000000000;
const ago = (ms) => NOW - ms;
const HOUR = 3600_000;

const FULL_RUNES = { keystone: 8005, primary: [8005, 8009, 9104, 8014], secondary: [8126, 8137], primaryStyle: 8000, secondaryStyle: 8100, shards: [5008, 5010, 5011] };

// A complete Summoner's Rift row of the own account.
const row = (over = {}) => ({
  gameId: 9_000_001, championId: 222, queueId: 420, gameMode: "CLASSIC", win: true,
  kills: 8, deaths: 3, assists: 7, level: 15, cs: 210, gold: 13_400, damageDealt: 24_500,
  durationSec: 1860, createdAt: ago(2 * HOUR), items: [3153, 0, 6653], spells: [4, 7], position: "BOTTOM",
  runes: FULL_RUNES,
  ...over,
});
const omit = (base, ...keys) => Object.fromEntries(Object.entries(base).filter(([key]) => !keys.includes(key)));

const perfRow = (i, over = {}) => ({
  gameId: 100 + i, championId: [222, 15, 51, 103, 40, 62][i % 6], win: i % 3 !== 0,
  kills: 4 + (i % 7), deaths: 1 + (i % 5), assists: 3 + (i % 9), damageDealt: 12_000 + i * 1_337, ...over,
});

const part = (id, team, over = {}) => ({
  participantId: id, puuid: `p${id}`, name: `Player ${id} #EUW`, teamId: team, championId: [222, 15, 51, 103, 40][id % 5],
  win: team === 100, kills: id, deaths: 2, assists: 3, cs: 100 + id, gold: 9_000 + id * 100, damageDealt: 10_000 + id * 1000,
  spells: [4, 7], items: [3153, 3006, 0], runes: FULL_RUNES,
  ...over,
});
const fiveVFive = () => [1, 2, 3, 4, 5].map((id) => part(id, 100)).concat([6, 7, 8, 9, 10].map((id) => part(id, 200)));
const ME = { gameId: 9_000_001, championId: 222, queueId: 420, gameMode: "CLASSIC", participantId: 2, puuid: "p2" };

const gold = (n, factor = 1) => Array.from({ length: n }, (_, i) => ({ t: (i + 1) * 60, g: Math.round((500 + (i + 1) * 1450) * factor) }));
const skill = (slots, step = 90_000) => slots.map((slot, i) => ({ t: (i + 1) * step, slot }));
const timelineOf = (pid, skills) => ({ participants: { [String(pid)]: { skills, items: [] } } });
const SLOT = { Q: 1, W: 2, E: 3, R: 4 };
const letters = (text) => [...text].map((letter) => SLOT[letter]);

const history = (n, over = (i) => ({})) => Array.from({ length: n }, (_, i) => row({ gameId: 1000 + i, queueId: i % 2 ? 440 : 420, ...over(i) }));

const rowCases = [
  c("row-rift-full", "row", row()),
  c("row-rift-de", "row", row(), "de"),
  c("row-rift-es", "row", row({ createdAt: ago(30 * HOUR) }), "es"),
  c("row-rift-ko", "row", row({ createdAt: ago(75 * HOUR) }), "ko"),
  c("row-rift-de-days", "row", row({ createdAt: ago(75 * HOUR) }), "de"),
  c("row-rift-de-now", "row", row({ createdAt: ago(5_000) }), "de"),
  c("row-rift-ko-minutes", "row", row({ createdAt: ago(30 * 60_000) }), "ko"),
  c("row-aram", "row", row({ queueId: 450, gameMode: "ARAM", position: null, runes: undefined })),
  c("row-arena-placement", "row", row({ queueId: 1700, gameMode: "CHERRY", placement: 3, win: false, position: undefined })),
  c("row-arena-placement-zero", "row", row({ queueId: 1700, gameMode: "CHERRY", placement: 0 })),
  c("row-rift-placement-ignored", "row", row({ placement: 2 })),
  c("row-mayhem", "row", row({ queueId: 2400, gameMode: "KIWI" })),
  c("row-unknown-result", "row", omit(row(), "win")),
  c("row-win-as-string", "row", row({ win: "true" })),
  c("row-loss", "row", row({ win: false })),
  c("row-no-game-id", "row", omit(row(), "gameId")),
  c("row-unknown-queue", "row", row({ queueId: 9999 })),
  c("row-normal-430", "row", row({ queueId: 430 })),
  c("row-normal-400", "row", row({ queueId: 400 })),
  c("row-flex", "row", row({ queueId: 440 })),
  c("row-urf-is-unknown-mode", "row", row({ queueId: 900, gameMode: "URF" })),
  c("row-no-queue-classic", "row", omit(row(), "queueId")),
  c("row-missing-stats", "row", { gameId: 5, championId: 222, queueId: 420, gameMode: "CLASSIC" }),
  c("row-dirty-stats", "row", row({ kills: "5", deaths: -1, assists: null, cs: -3, gold: "9000", damageDealt: "x", level: null })),
  c("row-level-zero", "row", row({ level: 0 })),
  c("row-short-duration", "row", row({ durationSec: 30 })),
  c("row-exactly-one-minute", "row", row({ durationSec: 60 })),
  c("row-three-hours", "row", row({ durationSec: 10800 })),
  c("row-over-three-hours", "row", row({ durationSec: 11000 })),
  c("row-no-duration", "row", omit(row(), "durationSec")),
  c("row-zero-cs", "row", row({ cs: 0 })),
  c("row-gold-compact-de", "row", row({ gold: 13_400 }), "de"),
  c("row-gold-small", "row", row({ gold: 950 })),
  c("row-time-now", "row", row({ createdAt: ago(5_000) })),
  c("row-time-minutes", "row", row({ createdAt: ago(30 * 60_000) })),
  c("row-time-hour", "row", row({ createdAt: ago(1 * HOUR) })),
  c("row-time-yesterday", "row", row({ createdAt: ago(30 * HOUR) })),
  c("row-time-days", "row", row({ createdAt: ago(75 * HOUR) })),
  c("row-time-future", "row", row({ createdAt: NOW + 60_000 })),
  c("row-time-missing", "row", omit(row(), "createdAt")),
  c("row-time-zero", "row", row({ createdAt: 0 })),
  c("row-time-negative", "row", row({ createdAt: -5 })),
  c("row-time-string", "row", row({ createdAt: "1700000000000" })),
  c("row-time-out-of-range", "row", row({ createdAt: 9e15 })),
  c("row-lane-top", "row", row({ position: "TOP" })),
  c("row-lane-jungle", "row", row({ position: "JUNGLE" })),
  c("row-lane-mid", "row", row({ position: "MID" })),
  c("row-lane-support", "row", row({ position: "UTILITY" })),
  c("row-lane-unknown-word", "row", row({ position: "FILL" })),
  c("row-lane-in-aram-dropped", "row", row({ queueId: 450, gameMode: "ARAM", position: "MID" })),
  c("row-badges-two", "row", row({ kills: 12, deaths: 1, assists: 9, cs: 280, damageDealt: 30_000, gold: 16_000 })),
  c("row-badges-aram-only-kda", "row", row({ queueId: 450, gameMode: "ARAM", kills: 12, deaths: 1, assists: 9, cs: 5 })),
  c("row-badges-remake", "row", row({ durationSec: 200, kills: 12, deaths: 1, assists: 9 })),
  c("row-badges-arena-none", "row", row({ queueId: 1700, gameMode: "CHERRY", kills: 12, deaths: 1, assists: 9 })),
  c("row-champion-unknown", "row", row({ championId: 9999 })),
  c("row-champion-jade-offset", "row", row({ championId: 60015 })),
  c("row-champion-missing", "row", omit(row(), "championId")),
  c("row-spells-and-items", "row", row({ spells: [4, null, 99, 14], items: [3153, 3006, 0, 6653] })),
  c("row-no-spells-no-items-no-runes", "row", row({ spells: [], items: [], runes: undefined })),
  c("row-only-items", "row", row({ spells: undefined, runes: undefined })),
  c("row-runes-unknown-keystone", "row", row({ runes: { keystone: 9999, primary: [9999], secondary: [], shards: [] } })),
  c("row-runes-legacy-perks", "row", row({ runes: { primaryStyle: 8000, subStyle: 8100, perks: [8005, 8009, 9104, 8014, 8126, 8137, 5008] } })),
  c("row-runes-no-secondary", "row", row({ runes: { keystone: 8112, primary: [8112, 8126, 8137], shards: [5005] } })),
  c("row-runes-shard-without-icon", "row", row({ runes: { keystone: 8005, primary: [8005], shards: [5999] } })),
  c("row-runes-in-arena-skipped", "row", row({ queueId: 1700, gameMode: "CHERRY" })),
  c("row-runes-not-an-object", "row", row({ runes: "x" })),
  // The cases of ui/tests/profile-data.test.mjs "unknown stats render as missing…" and "runes apply to Rift and ARAM only".
  c("row-measured-zeros", "row", row({ kills: 0, deaths: 0, assists: 0, cs: 0, gold: 0, damageDealt: 0, win: false })),
  c("row-59-seconds", "row", row({ durationSec: 59 })),
  c("row-10801-seconds", "row", row({ durationSec: 10801 })),
  c("row-queue-420-with-arena-mode", "row", row({ queueId: 420, gameMode: "CHERRY", position: "TOP" })),
  c("row-queue-99999-classic", "row", row({ queueId: 99999, gameMode: "CLASSIC", position: "TOP" })),
  c("row-queue-1740-cherry", "row", row({ queueId: 1740, gameMode: "CHERRY", position: "TOP" })),
  c("row-queue-2400-kiwi-with-runes", "row", row({ queueId: 2400, gameMode: "KIWI", position: "TOP" })),
];

const specMatch = { queueId: 420, gameMode: "CLASSIC", championId: 103, durationSec: 1200, kills: 10, deaths: 0, assists: 10 };

const perfCases = [
  c("perf-empty", "perf", []),
  c("perf-not-array", "perf", null),
  c("perf-single", "perf", [perfRow(0)]),
  c("perf-three", "perf", [perfRow(0), perfRow(1), perfRow(2)]),
  c("perf-eight", "perf", Array.from({ length: 8 }, (_, i) => perfRow(i))),
  c("perf-over-fifty", "perf", Array.from({ length: 60 }, (_, i) => perfRow(i))),
  c("perf-null-breaks-line", "perf", [perfRow(0), perfRow(1, { kills: undefined }), perfRow(2), perfRow(3), perfRow(4, { damageDealt: null }), perfRow(5)]),
  c("perf-no-kda", "perf", [perfRow(0, { kills: undefined }), perfRow(1, { deaths: null })]),
  c("perf-no-damage", "perf", [perfRow(0, { damageDealt: undefined }), perfRow(1, { damageDealt: -4 })]),
  c("perf-zero-measured", "perf", [perfRow(0, { damageDealt: 0, kills: 0, deaths: 0, assists: 0 }), perfRow(1, { damageDealt: 0, kills: 0, deaths: 0, assists: 0 })]),
  c("perf-win-states", "perf", [perfRow(0, { win: true }), perfRow(1, { win: false }), perfRow(2, { win: null }), perfRow(3, { win: "yes" })]),
  c("perf-big-kda", "perf", [perfRow(0, { kills: 30, deaths: 0, assists: 20 }), perfRow(1)]),
  c("perf-fractional-kda", "perf", [perfRow(0, { kills: 7, deaths: 3, assists: 2 }), perfRow(1, { kills: 5, deaths: 7, assists: 4 })]),
  // ui/tests/profile-data.test.mjs: the selection arrives newest first, the chart draws it oldest first.
  c("perf-spec-null-break", "perf", [
    { ...specMatch, kills: 80, assists: 0, damageDealt: 800, win: true },
    { ...specMatch, kills: 40, assists: 0, damageDealt: 400 },
    { ...specMatch, kills: null, damageDealt: null, win: null },
    { ...specMatch, kills: 2, assists: 0, damageDealt: 100, win: false },
    { ...specMatch, kills: 0, assists: 0, damageDealt: 0, win: true },
  ]),
  c("perf-51-rows", "perf", Array.from({ length: 51 }, (_, i) => ({ ...specMatch, kills: i + 1, assists: 0, damageDealt: null }))),
  c("perf-unknown-champions", "perf", [perfRow(0, { championId: 9999 }), perfRow(1, { championId: undefined })]),
];

const runeCases = [
  c("runes-normalize-full", "normalizeRunes", FULL_RUNES),
  c("runes-normalize-null", "normalizeRunes", null),
  c("runes-normalize-string", "normalizeRunes", "x"),
  c("runes-normalize-empty-object", "normalizeRunes", {}),
  c("runes-normalize-legacy", "normalizeRunes", { primaryStyle: 8000, subStyle: 8100, perks: [8005, 8009, 9104, 8014, 8126, 8137, 5008] }),
  c("runes-normalize-legacy-shards-filtered", "normalizeRunes", { perks: [5001, 8005, 8009, 5013] }),
  c("runes-normalize-bad-ids", "normalizeRunes", { keystone: "8005", primary: ["8005", 0, -1, 1.5, "x", null], secondary: [8126], shards: [5008, 4999, 6000, "5010"] }),
  c("runes-normalize-keystone-from-primary", "normalizeRunes", { primary: [8112, 8126] }),
  c("runes-normalize-only-shards", "normalizeRunes", { shards: [5008] }),
  c("runes-normalize-style-fallback", "normalizeRunes", { keystone: 8005, secondaryStyle: 0, subStyle: 8100 }),
  c("runes-normalize-non-array-lists", "normalizeRunes", { keystone: 8005, primary: "x", secondary: 5 }),
  c("runes-preview-full", "runesPreview", FULL_RUNES),
  c("runes-preview-null", "runesPreview", null),
  c("runes-preview-only-keystone", "runesPreview", { keystone: 8005 }),
  c("runes-preview-unknown-names", "runesPreview", { keystone: 8005, primary: [8005, 7777, 8009], secondary: [7776], shards: [5008] }),
  c("runes-preview-no-secondary", "runesPreview", { keystone: 8112, primary: [8112, 8126, 8137, 9104], shards: [5005, 5001] }),
  c("runes-preview-four-shards", "runesPreview", { keystone: 8005, primary: [8005], shards: [5008, 5010, 5011, 5005] }),
  c("runes-preview-extra-primaries", "runesPreview", { keystone: 8005, primary: [8005, 8009, 9104, 8014, 8112, 8126], secondary: [8126, 8137, 8112], shards: [] }),
  c("runes-preview-unknown-shard", "runesPreview", { keystone: 8005, primary: [8005], shards: [5999] }),
  c("board-full", "runeBoard", FULL_RUNES),
  c("board-tree-full", "runeBoardTrees", FULL_RUNES),
  c("board-tree-keystone-only", "runeBoardTrees", { keystone: 8005 }),
  c("board-tree-unknown-tree", "runeBoardTrees", { keystone: 7777, primary: [7777], secondary: [7776] }),
  c("board-tree-legacy", "runeBoardTrees", { primaryStyle: 8000, subStyle: 8100, perks: [8005, 8009, 9104, 8014, 8126, 8137, 5008] }),
  c("board-tree-no-shards", "runeBoardTrees", { keystone: 8005, primary: [8005, 8009], secondary: [8126] }),
  c("board-tree-styles-from-the-catalog", "runeBoardTrees", { keystone: 8112, primary: [8112, 8126], secondary: [8009, 9104], shards: [5008, 5010, 5011] }),
  c("board-tree-secondary-style-unknown", "runeBoardTrees", { keystone: 8005, primary: [8005, 8009], secondary: [7776], primaryStyle: 8000, secondaryStyle: 9999 }),
  c("board-tree-primary-style-unknown", "runeBoardTrees", { keystone: 7777, primary: [7777, 7776], secondary: [8126], primaryStyle: 9999, secondaryStyle: 8100 }),
  c("board-tree-secondary-only", "runeBoardTrees", { secondary: [8126, 8137], secondaryStyle: 8100, shards: [5008, 5010, 5011] }),
  c("board-tree-shards-only-is-null", "runeBoardTrees", { shards: [5008, 5010, 5011] }),
  c("board-tree-null", "runeBoardTrees", null),
  c("board-tree-empty-list", "runeBoardWith", FULL_RUNES, []),
  c("board-tree-not-a-list", "runeBoardWith", FULL_RUNES, { id: 8000 }),
  c("board-tree-sparse", "runeBoardWith", FULL_RUNES, [
    { id: 8000, name: "Precision" },
    { id: 8100, name: "Domination", slots: [{}, { runes: [{ id: 8126 }, {}] }, { runes: null }, { runes: [{ id: 8137 }] }] },
  ]),
  c("board-tree-null-ids", "runeBoardWith", { keystone: 7777 }, [{ id: null, name: "Ghost", slots: [{ runes: [{ id: null }, { id: 7777 }] }] }]),
  c("board-tree-id-of-the-wrong-type", "runeBoardWith", { keystone: 8005, primaryStyle: 8000 }, [{ id: "8000", name: "Precision", slots: [{ runes: [{ id: "8005" }] }] }]),
  // The real five-tree document and its complete flat index.
  c("board-real-full", "runeBoardReal", FULL_RUNES),
  c("board-real-domination-over-sorcery", "runeBoardReal", { keystone: 8128, primary: [8128, 8139, 8141, 8105], secondary: [8214, 8226, 8210], primaryStyle: 8100, secondaryStyle: 8200, shards: [5008, 5001, 5013] }),
  c("board-real-inspiration-over-resolve", "runeBoardReal", { keystone: 8351, primary: [8351, 8306, 8313, 8347], secondary: [8446, 8429], primaryStyle: 8300, secondaryStyle: 8400, shards: [5005, 5010, 5011] }),
  c("board-real-styles-from-the-index", "runeBoardReal", { keystone: 8437, primary: [8437, 8446, 8429, 8451], secondary: [9101, 9104], shards: [5007, 5001, 5013] }),
  c("board-real-legacy-keystone-of-a-tree", "runeBoardReal", { keystone: 8120, primary: [8120, 8126, 8137, 8135], secondary: [8009, 8014], primaryStyle: 8100, secondaryStyle: 8000, shards: [5008, 5010, 5011] }),
  c("board-real-legacy-perks", "runeBoardReal", { primaryStyle: 8000, subStyle: 8200, perks: [8010, 8009, 9104, 8014, 8226, 8233, 5008] }),
  c("board-real-secondary-only", "runeBoardReal", { secondary: [8126, 8137], secondaryStyle: 8100, shards: [5008, 5010, 5011] }),
  c("board-real-removed-rune-in-a-slot", "runeBoardReal", { keystone: 8005, primary: [8005, 9999, 9104, 8014], secondary: [8126, 8137], primaryStyle: 8000, secondaryStyle: 8100 }),
  c("real-flat-index", "realFlatIndex"),
  c("board-null", "runeBoard", null),
  c("board-keystone-only", "runeBoard", { keystone: 8005 }),
  c("board-no-shards", "runeBoard", { keystone: 8005, primary: [8005, 8009], secondary: [8126] }),
  c("board-shards-only-is-null", "runeBoard", { shards: [5008, 5010, 5011] }),
  c("board-secondary-only", "runeBoard", { secondary: [8126, 8137] }),
  c("board-legacy", "runeBoard", { primaryStyle: 8000, subStyle: 8100, perks: [8005, 8009, 9104, 8014, 8126, 8137, 5008] }),
  c("board-unknown-icons", "runeBoard", { keystone: 7777, primary: [7777, 7776], secondary: [7775], shards: [5999, 5010] }),
  c("board-partial-shards", "runeBoard", { keystone: 8005, shards: [5008] }),
  c("board-repeated-shard-ids", "runeBoard", { keystone: 8005, shards: [5008, 5008, 5001] }),
  c("strip-full", "detailStrip", { runes: FULL_RUNES }, "RIFT"),
  c("strip-missing-runes", "detailStrip", {}, "RIFT"),
  c("strip-not-applicable", "detailStrip", { runes: FULL_RUNES }, "ARENA"),
  c("strip-no-keystone-icon", "detailStrip", { runes: { keystone: 7777, primary: [7777], shards: [5008] } }, "RIFT"),
  c("strip-no-shards", "detailStrip", { runes: { keystone: 8005, primary: [8005, 8009], secondary: [8126] } }, "ARAM"),
  c("strip-unknown-shard", "detailStrip", { runes: { keystone: 8005, shards: [5999, 5008] } }, "RIFT"),
];

const skillOrderCases = [
  c("order-full-18", "skillOrder", [..."QWEQQRQWQWRWWEEREE"], ["Q", "W", "E"]),
  c("order-short-fills-from-priority", "skillOrder", ["Q", "W", "Q", "E", "Q", "R"], ["Q", "W", "E"]),
  c("order-no-r", "skillOrder", ["Q", "W", "E", "Q", "W", "E", "Q", "W", "E"], ["Q", "W", "E"]),
  c("order-empty", "skillOrder", [], ["Q", "W", "E"]),
  c("order-null", "skillOrder", null, null),
  c("order-caps-at-five", "skillOrder", ["Q", "Q", "Q", "Q", "Q", "Q", "Q", "Q"], ["Q"]),
  c("order-eighteen-without-full-r", "skillOrder", ["Q", "W", "E", "Q", "W", "R", "Q", "W", "E", "Q", "W", "E", "Q", "W", "E", "Q", "W", "E"], ["Q", "W", "E"]),
  c("order-blanks-dropped", "skillOrder", ["Q", "", null, "W", "R"], ["W", "Q"]),
];

const skillCases = [
  c("skills-standard", "skills", timelineOf(2, skill(letters("QWEQQRQWQWRWWEEREE"))), part(2, 100), ME),
  c("skills-no-r-yet", "skills", timelineOf(2, skill(letters("QWEQQ"))), part(2, 100), ME),
  c("skills-fills-up-when-short", "skills", timelineOf(2, skill(letters("QWEQQRQW"))), part(2, 100), ME),
  c("skills-tie-goes-to-first-picked", "skills", timelineOf(2, skill(letters("WQEWQE"))), part(2, 100), ME),
  c("skills-r-levels-capped-at-three", "skills", timelineOf(2, skill(letters("QRRRRQ"))), part(2, 100), ME),
  c("skills-unsorted-times", "skills", timelineOf(2, [{ t: 300, slot: 3 }, { t: 100, slot: 1 }, { t: 200, slot: 2 }, { t: 400, slot: 1 }]), part(2, 100), ME),
  c("skills-missing-times-sort-first", "skills", timelineOf(2, [{ slot: 2 }, { t: 100, slot: 1 }, { t: 200, slot: 1 }]), part(2, 100), ME),
  c("skills-unknown-slots-filtered", "skills", timelineOf(2, [{ t: 1, slot: 9 }, { t: 2, slot: 1 }, { t: 3, slot: 0 }, { t: 4, slot: 2 }]), part(2, 100), ME),
  c("skills-only-r", "skills", timelineOf(2, skill(letters("RR"))), part(2, 100), ME),
  c("skills-no-abilities-for-champion", "skills", timelineOf(2, skill(letters("QWE"))), part(2, 100, { championId: 40 }), ME),
  c("skills-unknown-champion", "skills", timelineOf(2, skill(letters("QWE"))), part(2, 100, { championId: 9999 }), ME),
  c("skills-empty-list-removed", "skills", timelineOf(2, []), part(2, 100), ME),
  c("skills-not-a-list-removed", "skills", { participants: { 2: { skills: "x" } } }, part(2, 100), ME),
  c("skills-other-participant-removed", "skills", timelineOf(5, skill(letters("QWE"))), part(2, 100), ME),
  c("skills-null-timeline-removed", "skills", null, part(2, 100), ME),
  c("skills-rejected-removed", "skills", "reject", part(2, 100), ME),
  c("skills-no-me-no-panel", "skills", timelineOf(2, skill(letters("QWE"))), null, ME),
  c("skills-me-without-participant-id", "skills", timelineOf(2, skill(letters("QWE"))), { championId: 222 }, ME),
  c("skills-no-game-id-no-panel", "skills", timelineOf(2, skill(letters("QWE"))), part(2, 100), omit(ME, "gameId")),
];

const goldCases = [
  c("gold-standard", "gold", { participants: { 2: { gold: gold(8), events: [{ t: 312, type: "kill", killerId: 2, victimId: 6, assists: [3] }] } } }, part(2, 100), ME),
  c("gold-no-events", "gold", { participants: { 2: { gold: gold(5) } } }, part(2, 100), ME),
  c("gold-two-points", "gold", { participants: { 2: { gold: gold(2) } } }, part(2, 100), ME),
  c("gold-one-point-omitted", "gold", { participants: { 2: { gold: gold(1) } } }, part(2, 100), ME),
  c("gold-not-an-array-omitted", "gold", { participants: { 2: { gold: "x" } } }, part(2, 100), ME),
  c("gold-null-timeline-omitted", "gold", null, part(2, 100), ME),
  c("gold-other-participant-omitted", "gold", { participants: { 5: { gold: gold(5) } } }, part(2, 100), ME),
  c("gold-kill-markers", "gold", { participants: { 2: { gold: gold(6), events: [
    { t: 30, type: "kill", victimId: 4 },
    { t: 60, type: "kill", victimId: 4 },
    { t: 150, type: "kill", victimId: 5 },
    { t: 400, type: "kill", victimId: 6 },
    { t: 9999, type: "kill", victimId: 7 },
    { t: 200, type: "assist", victimId: 4 },
    { t: 210, type: "kill" },
    { t: 220, type: "kill", victimId: null },
    null,
    { type: "kill", victimId: 4 },
  ] } } }, part(2, 100), ME),
  c("gold-null-values", "gold", { participants: { 2: { gold: [{ t: 60, g: null }, { t: null, g: 900 }, { t: 180, g: 1800 }, { t: null, g: null }] } } }, part(2, 100), ME),
  c("gold-all-zero", "gold", { participants: { 2: { gold: [{ t: 0, g: 0 }, { t: 0, g: 0 }] } } }, part(2, 100), ME),
  c("gold-long-game", "gold", { participants: { 2: { gold: Array.from({ length: 40 }, (_, i) => ({ t: (i + 1) * 60, g: 400 * (i + 1) * (i + 1) })) } } }, part(2, 100), ME),
  c("gold-host-detached", "gold", { participants: { 2: { gold: gold(5) } } }, part(2, 100), ME, false),
  c("gold-me-without-participant-id", "gold", { participants: { 2: { gold: gold(5) } } }, { championId: 222 }, ME),
  c("gold-no-game-id", "gold", { participants: { 2: { gold: gold(5) } } }, part(2, 100), omit(ME, "gameId")),
  c("goldAt-exact-frame", "goldAt", gold(4), 120),
  c("goldAt-between-frames", "goldAt", gold(4), 90),
  c("goldAt-before-first", "goldAt", gold(4), 30),
  c("goldAt-after-last", "goldAt", gold(4), 9999),
  c("goldAt-zero-span", "goldAt", [{ t: 60, g: 100 }, { t: 60, g: 400 }], 60),
  c("goldAt-null-times", "goldAt", [{ t: null, g: 100 }, { t: 100, g: 300 }], 50),
  c("goldAt-empty", "goldAt", [], 10),
  c("minutes-rounds", "fmtMinutes", 90),
  c("minutes-exact", "fmtMinutes", 1860),
  c("minutes-zero", "fmtMinutes", 0),
  c("minutes-just-under", "fmtMinutes", 89),
];

const arenaParts = () => [
  part(1, 100, { subteamId: 1, placement: 2, championId: 103 }), part(2, 100, { subteamId: 1, placement: 2 }),
  part(3, 100, { subteamId: 2, placement: 5 }), part(4, 100, { subteamId: 2, placement: 5 }),
  part(5, 200, { subteamId: 3, placement: 1 }), part(6, 200, { subteamId: 3, placement: 1 }),
];

const teamCases = [
  c("teams-5v5", "teams", fiveVFive(), ME, { gameId: 9_000_001, queueId: 420, gameMode: "CLASSIC" }),
  c("teams-5v5-names-and-links", "teams", fiveVFive().map((p) => (p.participantId === 3 ? omit(p, "puuid") : p.participantId === 4 ? omit(p, "name", "puuid") : p)), ME, {}),
  c("teams-me-by-account-puuid", "teams", fiveVFive(), omit(ME, "puuid", "participantId"), {}, { puuid: "p7" }),
  c("teams-me-by-name", "teams", fiveVFive().map(({ puuid, ...rest }) => rest), omit(ME, "puuid", "participantId"), {}, { gameName: "Player 4", tagLine: "EUW" }),
  c("teams-me-by-champion", "teams", fiveVFive().map(({ puuid, ...rest }) => rest).map((p, i) => ({ ...p, championId: [222, 15, 51, 103, 40, 62, 7, 8, 9, 10][i] })), omit(ME, "puuid", "participantId"), {}),
  c("teams-me-not-found", "teams", fiveVFive(), omit(ME, "puuid", "participantId", "championId"), {}),
  c("teams-unknown-team", "teams", [part(1, 100), part(2, 100), part(3, undefined), part(4, 0)], ME, {}),
  c("teams-three-teams-no-enemy-label", "teams", [part(1, 100), part(2, 100), part(3, 200), part(4, 300)], ME, {}),
  c("teams-arena-subteams", "teams", arenaParts(), { ...ME, queueId: 1700, gameMode: "CHERRY" }, { gameMode: "CHERRY", queueId: 1700 }),
  c("teams-arena-mixed-placements", "teams", arenaParts().map((p, i) => (i === 3 ? { ...p, placement: 4 } : p)), { ...ME, queueId: 1700, gameMode: "CHERRY" }, { gameMode: "CHERRY", queueId: 1700 }),
  c("teams-mixed-results", "teams", [part(1, 100, { win: true }), part(2, 100, { win: false }), part(3, 200)], ME, {}),
  c("teams-no-me-shows-both-results", "teams", fiveVFive(), omit(ME, "puuid", "participantId", "championId"), {}),
  c("teams-aram-runes", "teams", fiveVFive(), { ...ME, queueId: 450, gameMode: "ARAM" }, { queueId: 450, gameMode: "ARAM" }),
  c("teams-mayhem-no-runes", "teams", fiveVFive(), { ...ME, queueId: 2400, gameMode: "KIWI" }, { queueId: 2400, gameMode: "KIWI" }),
  // ui/tests/profile-data.test.mjs "Arena groups observed duos, not transport teams or a fixed player count".
  c("teams-arena-spec", "teams",
    Array.from({ length: 6 }, (_, i) => ({
      participantId: i + 1, puuid: `p-${i}`, name: `Player ${i}`, championId: 103,
      teamId: 100, subteamId: i < 4 ? Math.floor(i / 2) + 1 : null,
      placement: i < 2 ? 2 : 1, win: i < 4 ? true : null,
      runes: { keystone: 8005, primary: [8005], secondary: [8126], primaryStyle: 8000, secondaryStyle: 8100 }, items: [999999],
    })),
    { gameId: 42, championId: 103, puuid: "p-0", participantId: 1, queueId: 1740, gameMode: "CHERRY" }, { queueId: 1740, gameMode: "CHERRY" }),
  c("teams-detail-overrides-row-mode", "teams", fiveVFive(), ME, { queueId: 450, gameMode: "ARAM" }),
  c("teams-loadout-variants", "teams", [
    part(1, 100, { runes: undefined, spells: [], items: [] }),
    part(2, 100, { runes: { keystone: 8005 }, spells: [4], items: [3153, 6653] }),
    part(3, 100, { runes: { keystone: 8005, secondary: [], secondaryStyle: 8100 }, spells: undefined, items: undefined }),
    part(4, 100, { runes: { keystone: 7777 }, spells: [4, 7, 14], items: [3153] }),
    part(5, 100, { runes: { keystone: 8005, secondary: [7776] }, spells: [99], items: [0, -1, 1.5] }),
  ], ME, {}),
  c("teams-dirty-stats", "teams", [part(1, 100, { kills: "x", deaths: -1, assists: null, damageDealt: -5 }), part(2, 100, { damageDealt: 1_234_567 }), part(3, 100, { damageDealt: undefined })], ME, {}),
  c("teams-without-champion-or-name", "teams", [part(1, 100, { name: undefined, championId: undefined }), part(2, 100, { name: "", championId: 9999 })], ME, {}),
  c("teams-without-participant-id-has-no-toggle", "teams", [part(1, 100, { participantId: undefined }), part(2, 100)], { ...ME, participantId: undefined, puuid: "p2" }, {}),
  c("teams-no-game-id-has-no-toggle", "teams", fiveVFive(), omit(ME, "gameId"), {}),
];

const historyRows = (ids, over = {}) => ids.map((gameId) => ({ gameId, queueId: 420, ...over }));
const fillCase = (id, spec) => c(id, "fill", spec);

const sourceCases = [
  fillCase("fill-stored-wins-over-live", { stored: historyRows([1, 2, 3]), live: historyRows([9, 8]), queueId: null }),
  fillCase("fill-stored-ignores-live-queue-filter", { stored: historyRows([1, 2]), live: historyRows([9], { queueId: 450 }), queueId: 450 }),
  fillCase("fill-empty-store-falls-back-to-live", { stored: [], live: historyRows([9, 8]), queueId: null }),
  fillCase("fill-null-store-falls-back-to-live", { stored: null, live: historyRows([9, 8]), queueId: null }),
  fillCase("fill-failed-store-falls-back-to-live", { stored: "reject", live: historyRows([9, 8]), queueId: null }),
  fillCase("fill-non-array-store-falls-back-to-live", { stored: { rows: [] }, live: historyRows([9]), queueId: null }),
  fillCase("fill-live-filtered-by-queue", { stored: [], live: [{ gameId: 1, queueId: 420 }, { gameId: 2, queueId: 440 }, { gameId: 3, queueId: 420 }, { gameId: 4 }], queueId: 420 }),
  fillCase("fill-live-filter-no-hit", { stored: [], live: historyRows([1, 2]), queueId: 450 }),
  fillCase("fill-live-all-queues-keeps-rows-without-queue", { stored: [], live: [{ gameId: 1 }, { gameId: 2, queueId: 440 }], queueId: null }),
  fillCase("fill-live-capped-at-100", { stored: [], live: historyRows(Array.from({ length: 130 }, (_, i) => i)), queueId: null }),
  fillCase("fill-live-filter-then-cap", { stored: [], live: Array.from({ length: 130 }, (_, i) => ({ gameId: i, queueId: i % 2 ? 420 : 440 })), queueId: 420 }),
  fillCase("fill-nothing-anywhere", { stored: [], live: [], queueId: null }),
  fillCase("fill-queue-filter-sent-to-store", { stored: historyRows([1]), live: [], queueId: 1700 }),
  fillCase("fill-single-stored-row", { stored: historyRows([1]), live: [], queueId: null }),
  fillCase("fill-stored-row-without-game-id", { stored: [{ queueId: 420 }], live: [], queueId: null }),
];

const syncCases = [
  c("sync-disconnected", "sync", { answer: { error: "disconnected" } }),
  c("sync-other-error", "sync", { answer: { error: "db busy" } }),
  c("sync-new-games", "sync", { answer: { synced: 3, total: 40 } }),
  c("sync-new-games-then-stored-note", "sync", { answer: { synced: 3, total: 40 }, stored: [{ gameId: 1, queueId: 420 }, { gameId: 2, queueId: 420 }] }),
  c("sync-nothing-new-then-stored-note", "sync", { answer: { synced: 0 }, stored: [{ gameId: 1, queueId: 420 }] }),
  c("sync-one-new-game", "sync", { answer: { synced: 1 } }),
  c("sync-nothing-new", "sync", { answer: { synced: 0, total: 40 } }),
  c("sync-answer-null", "sync", { answer: null }),
  c("sync-answer-without-count", "sync", { answer: {} }),
  c("sync-negative-count", "sync", { answer: { synced: -2 } }),
  c("sync-rejected", "sync", { answer: { reject: true, error: "disconnected" } }),
  c("sync-rejected-text", "sync", { answer: { reject: true, error: "LCU-Match-History-Abfrage fehlgeschlagen" } }),
  c("backfill-done", "backfill", { answer: { synced: 12, total: 100, stoppedAt: 100 }, storage: { recRegion_v1: "EUW" } }),
  c("backfill-done-then-stored-note", "backfill", { answer: { synced: 12, total: 100, stoppedAt: 100 }, storage: { recRegion_v1: "EUW" }, stored: [{ gameId: 1, queueId: 420 }] }),
  c("backfill-nothing", "backfill", { answer: { synced: 0, total: 0, stoppedAt: 0 }, storage: { recRegion_v1: "EUW" } }),
  c("backfill-partial", "backfill", { answer: { synced: 5, total: 100, stoppedAt: 40, error: "HTTP 429" }, storage: { recRegion_v1: "NA" } }),
  c("backfill-rejected", "backfill", { answer: { reject: true, error: "Kein Riot-API-Key gesetzt" }, storage: { recRegion_v1: "EUW" } }),
  c("backfill-region-default", "backfill", { answer: { synced: 1 }, storage: {} }),
  c("backfill-answer-null", "backfill", { answer: null, storage: { recRegion_v1: "KR" } }),
  c("backfill-refills-the-list-after-an-error-result", "backfill", { answer: { error: "x" }, storage: { recRegion_v1: "EUW" }, stored: [{ gameId: 1, queueId: 420 }] }),
];

const barCases = [
  c("bar-no-key", "bar", { storage: { recRegion_v1: "EUW" } }),
  c("bar-key-and-region", "bar", { storage: { recRegion_v1: "EUW", riotApiKey_v1: "RGAPI-x" } }),
  c("bar-key-global-region", "bar", { storage: { recRegion_v1: "GLOBAL", riotApiKey_v1: "RGAPI-x" } }),
  c("bar-key-no-region", "bar", { storage: { riotApiKey_v1: "RGAPI-x" } }),
  c("bar-blank-key", "bar", { storage: { recRegion_v1: "EUW", riotApiKey_v1: "   " } }),
  c("bar-queue-selected", "bar", { storage: {}, queueId: 450 }),
  c("bar-arena-selected", "bar", { storage: {}, queueId: 1700 }),
  c("bar-unlisted-queue-selects-nothing", "bar", { storage: {}, queueId: 430 }),
];

const cacheCases = [
  c("detail-cache-below-cap", "detailCache", { ids: [1, 2, 3] }),
  c("detail-cache-evicts-oldest", "detailCache", { ids: Array.from({ length: 52 }, (_, i) => i + 1) }),
  c("detail-cache-reload-keeps-position", "detailCache", { ids: [...Array.from({ length: 50 }, (_, i) => i + 1), 1, 51] }),
  c("detail-cache-exactly-cap", "detailCache", { ids: Array.from({ length: 50 }, (_, i) => i + 1) }),
  c("timeline-cache-below-cap", "timelines", { ids: [1, 2, 3] }),
  c("timeline-cache-evicts-oldest", "timelines", { ids: Array.from({ length: 52 }, (_, i) => i + 1) }),
  c("timeline-cache-concurrent-fetches-once", "timelines", { ids: [7, 7, 7], concurrent: true }),
  c("timeline-cache-failure-leaves-no-entry", "timelines", { ids: [7], reject: true }),
  c("timeline-cache-failure-then-retry-asks-again", "timelines", { ids: [7, 7], reject: true }),
  c("timeline-v5-cache-evicts-oldest", "timelines", { ids: Array.from({ length: 52 }, (_, i) => i + 1), v5: true }),
  c("timeline-v5-failure-is-cached-as-null", "timelines", { ids: [7, 7], v5: true, reject: true }),
  c("timeline-v5-concurrent-fetches-once", "timelines", { ids: [7, 7], v5: true, concurrent: true }),
];

const outcomeCases = [
  c("detail-lcu-answers", "detailOutcome", { lcu: { gameId: 7, participants: [{ participantId: 1 }] }, db: null }),
  c("detail-falls-back-to-the-store", "detailOutcome", { lcu: null, db: { gameId: 7, participants: [{ participantId: 1 }] } }),
  c("detail-store-failure-is-unavailable", "detailOutcome", { lcu: null, db: { reject: true, error: "db" } }),
  c("detail-nowhere", "detailOutcome", { lcu: null, db: null }),
  c("detail-lcu-failure-is-an-error-card", "detailOutcome", { lcu: { reject: true, error: "LCU down" }, db: null }),
  c("detail-without-participants", "detailOutcome", { lcu: { gameId: 7, participants: [] }, db: null }),
  c("detail-without-participant-list", "detailOutcome", { lcu: { gameId: 7 }, db: null }),
  c("detail-panel-gone-still-caches", "detailOutcome", { lcu: { gameId: 7, participants: [{ participantId: 1 }] }, db: null, connected: false }),
];

export default {
  module: "profile_history",
  scripts: [],
  cases: [
    c("templates", "templates"),
    c("catalog", "catalog"),
    c("fixture-matches", "fixture", "matches"),
    c("fixture-detail", "fixture", "detail"),
    c("fixture-timeline", "fixture", "timeline"),
    c("fixture-timeline-v5", "fixture", "v5"),
    ...rowCases,
    ...perfCases,
    ...runeCases,
    ...skillOrderCases,
    ...skillCases,
    ...goldCases,
    ...teamCases,
    ...sourceCases,
    ...syncCases,
    ...barCases,
    ...cacheCases,
    ...outcomeCases,
  ],
};
