// Golden cases for the `builds_model` module of companion-core: the builds
// manager of ui/main.js (the handlers and helpers behind `#tab-builds`).
//
// main.js is a 6.7k-line classic script that binds the whole DOM at load time,
// so it cannot be loaded into a sandbox. The bridge therefore slices the real
// source text: the named functions (`moveBuildTo`, `renderBuild`, ...) and the
// bodies of the anonymous click handlers (`$("build-new").addEventListener`)
// are cut out of ui/main.js by brace matching and evaluated next to the real
// shared.js and i18n.js. Every recorded result is the output of that running
// JS, not a re-implementation; if main.js renames one of the slices the bridge
// throws, so a refactor cannot silently drop a case.
//
// Case shape follows cases/build.mjs: fn "Date.__buildsOracle", args
// [op, spec, ...rest]. `spec` describes the page state:
//
//   store     AppStorage entries before the call (strings, as JS wrote them)
//   scope     { id, name } of the champion the manager edits (uiScope)
//   prompt    what window.prompt answers (null = cancelled)
//   lang      uiLang_v1 (default en)
//   owned     ownedIds, the carried items of the live game
//   ids       parseBuildInput's result for the import handler
//
// Mutating ops answer { builds, promptArgs }: the stored builds_v2 text after
// the call (the bytes the old UI reads back) and the arguments window.prompt
// received. Render ops answer a projection of the DOM the function wrote.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");
const MAIN = readFileSync(join(UI_DIR, "main.js"), "utf8");
const DOM = readFileSync(join(UI_DIR, "dom.js"), "utf8");
const FIXTURE = JSON.parse(readFileSync(join(UI_DIR, "tests", "fixtures", "items-16.18.1.json"), "utf8"));
const V = "16.18.1";

// Index of the brace that closes the one at `open`, skipping strings, template
// literals (with nested ${}) and comments.
function matchingBrace(src, open) {
  const stack = [{ type: "code", depth: 0, fromTemplate: false }];
  for (let i = open; i < src.length; i++) {
    const top = stack[stack.length - 1];
    const c = src[i];
    const n = src[i + 1];
    if (top.type === "template") {
      if (c === "\\") i++;
      else if (c === "`") stack.pop();
      else if (c === "$" && n === "{") {
        stack.push({ type: "code", depth: 0, fromTemplate: true });
        i++;
      }
      continue;
    }
    if (c === "/" && n === "/") {
      while (i < src.length && src[i] !== "\n") i++;
    } else if (c === "/" && n === "*") {
      i = src.indexOf("*/", i + 2) + 1;
    } else if (c === '"' || c === "'") {
      i++;
      while (src[i] !== c) {
        if (src[i] === "\\") i++;
        i++;
      }
    } else if (c === "`") {
      stack.push({ type: "template" });
    } else if (c === "{") {
      top.depth++;
    } else if (c === "}") {
      top.depth--;
      if (stack.length === 1 && top.depth === 0) return i;
      if (top.fromTemplate && top.depth < 0) stack.pop();
    }
  }
  throw new Error("unbalanced braces in the main.js slice");
}

// `function name(...) { ... }` exactly as the script spells it.
function functionSource(name, source = MAIN) {
  const start = source.search(new RegExp(`^function ${name}\\(`, "m"));
  if (start < 0) throw new Error(`no function ${name} in the sliced script`);
  const open = source.indexOf("{", source.indexOf(")", start));
  return source.slice(start, matchingBrace(source, open) + 1);
}

// The body of the arrow function registered by `marker` (the text up to and
// including the `{` of the arrow), wrapped into a named function.
function handlerSource(marker, name) {
  const start = MAIN.indexOf(marker);
  if (start < 0) throw new Error(`main.js has no handler ${marker}`);
  const open = start + marker.length - 1;
  return `function ${name}() ${MAIN.slice(open, matchingBrace(MAIN, open) + 1)}`;
}

class FakeEl {
  constructor(tag = "div", id = "") {
    this.tagName = tag.toUpperCase();
    this.id = id;
    this.hidden = false;
    this.title = "";
    this.value = "";
    this.checked = false;
    this.disabled = false;
    this.draggable = false;
    this.type = "";
    this.dataset = {};
    this.children = [];
    this._text = "";
    this._classes = new Set();
    this.classList = {
      add: (...names) => names.forEach((name) => this._classes.add(name)),
      remove: (...names) => names.forEach((name) => this._classes.delete(name)),
      toggle: (name, force) => {
        if (force === undefined ? !this._classes.has(name) : force) this._classes.add(name);
        else this._classes.delete(name);
      },
      contains: (name) => this._classes.has(name),
    };
  }
  set className(value) {
    this._classes = new Set(String(value).split(/\s+/).filter(Boolean));
  }
  get className() {
    return [...this._classes].join(" ");
  }
  set textContent(value) {
    this._text = String(value ?? "");
    this.children = [];
  }
  get textContent() {
    return this._text + this.children.map((child) => child.textContent).join("");
  }
  set innerHTML(value) {
    this._text = "";
    this.children = [];
  }
  appendChild(child) {
    this.children.push(child);
    return child;
  }
  append(...children) {
    for (const child of children) this.children.push(child);
  }
  addEventListener() {}
  setAttribute() {}
}

const store = {};
let promptAnswer = null;
let promptArgs = null;
let elements = {};
const state = { ctx: null, rec: null, parsedIds: null };

const sandbox = {
  AppStorage: {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
    setItem: (key, value) => {
      store[key] = String(value);
    },
    removeItem: (key) => {
      delete store[key];
    },
  },
  navigator: { language: "en_US" },
  fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
  setTimeout: () => 0,
  clearTimeout: () => {},
  console,
  Date: FixedDate,
  prompt: (...args) => {
    promptArgs = args;
    return promptAnswer;
  },
  $: (id) => (elements[id] ??= new FakeEl("div", id)),
  document: { createElement: (tag) => new FakeEl(tag) },
  el: (tag, cls, text) => {
    const node = new FakeEl(tag);
    if (cls) node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  },
  imgEl: (url, cls) => {
    const node = new FakeEl("img");
    if (cls) node.className = cls;
    return node;
  },
  log: () => {},
  showDashboardToast: () => {},
  renderManager: () => {},
  renderBuildItemQuickPick: () => {},
  updateGoldTarget: () => {},
  renderLivePanel: () => {},
  enableChampScope: () => {},
  buildsDataContext: () => state.ctx,
  quickPickRec: () => state.rec,
  parseBuildInput: () => state.parsedIds,
};
vm.createContext(sandbox);
vm.runInContext(readFileSync(join(UI_DIR, "shared.js"), "utf8"), sandbox, { filename: "ui/shared.js" });
vm.runInContext(readFileSync(join(UI_DIR, "i18n.js"), "utf8"), sandbox, { filename: "ui/i18n.js" });

const SLICES = [
  "let uiScope = { type: \"default\" }, ownedIds = [], lastRec = null, lastRecChampObj = null, lastGold = 0, recChampId = null, liveSource = \"\";",
  functionSource("uiContainer"),
  functionSource("uiActiveBuild"),
  functionSource("neutralSourceLabel"),
  functionSource("buildsScopeChampId"),
  functionSource("remapOff"),
  functionSource("moveBuildTo"),
  functionSource("moveInBuild"),
  functionSource("toggleBuildItem"),
  functionSource("removeFromBuild"),
  functionSource("toggleTag"),
  functionSource("selectBuild"),
  functionSource("addItemToBuild"),
  functionSource("importProBuildToActive"),
  functionSource("saveProAsFavorite"),
  functionSource("renderTags"),
  functionSource("renderChips"),
  functionSource("renderBuild"),
  functionSource("popularItemsNotInBuild"),
  functionSource("filterChamps"),
  functionSource("champByName"),
  functionSource("providerDiagnosticText", DOM),
  "const TAG_PRESETS = [\"SoloQ\", \"Pro\", \"ARAM\", \"Splitpush\", \"Flex\"];",
  handlerSource('$("build-set-live")?.addEventListener("click", () => {', "onSetLive"),
  handlerSource('$("build-new").addEventListener("click", () => {', "onNew"),
  handlerSource('$("build-rename").addEventListener("click", () => {', "onRename"),
  handlerSource('$("build-delete").addEventListener("click", () => {', "onDelete"),
  handlerSource('$("build-import").addEventListener("click", () => {', "onImport"),
];
vm.runInContext(SLICES.join("\n"), sandbox, { filename: "ui/main.js (sliced)" });
const run = (code) => vm.runInContext(code, sandbox, { filename: "oracle:builds" });

// The item table of the old UI for one run: normalizeItemData over the
// committed fixture. Icons are the app's business, not the model's.
const LolData = run("LolData");
const normalized = LolData.normalizeItemData(
  structuredClone(FIXTURE.dataDragon),
  structuredClone(FIXTURE.evidence),
  V,
  "en_US",
);
LolData.items = normalized.items;
LolData.nameIndex = normalized.nameIndex;
LolData.version = V;
LolData.itemVersion = V;
LolData.iconUrl = () => null;
LolData.itemIconUrl = () => null;

// Puts the page into the state a spec describes.
function install(spec) {
  for (const key of Object.keys(store)) delete store[key];
  Object.assign(store, spec.store ?? {});
  if (spec.lang) store.uiLang_v1 = spec.lang;
  elements = {};
  promptAnswer = "prompt" in spec ? spec.prompt : null;
  promptArgs = null;
  state.ctx = { championId: spec.scope?.id ?? null, mode: "RIFT", modeVariant: null, role: null, position: "AUTO", region: "GLOBAL", tier: "emerald", assetVersion: V };
  state.rec = spec.rec ?? null;
  state.parsedIds = spec.ids ?? null;
  sandbox.__scope = spec.scope ? { type: "champ", id: spec.scope.id, name: spec.scope.name } : { type: "default" };
  sandbox.__owned = spec.owned ?? [];
  sandbox.__champ = spec.scope?.id ?? null;
  run("uiScope = __scope; ownedIds = __owned; recChampId = __champ;");
  LolData.champs = spec.champs
    ? Object.fromEntries(Object.entries(spec.champs).map(([id, name]) => [id, { slug: name, name }]))
    : null;
}

const sortedClasses = (node) => [...node._classes].sort();
const textOf = (node) => (node ? node.textContent : null);

function projectRows() {
  return elements["build-list"].children.map((li) => {
    const byClass = (name) => li.children.find((child) => child._classes.has(name)) ?? null;
    const checkbox = li.children.find((child) => child.tagName === "INPUT");
    return {
      index: Number(li.dataset.index),
      classes: sortedClasses(li),
      title: li.title,
      checked: checkbox.checked,
      disabled: checkbox.disabled,
      checkboxTitle: checkbox.title,
      number: textOf(byClass("build-idx")),
      name: textOf(byClass("item-name")),
      nameTitle: byClass("item-name").title,
      acquisition: textOf(byClass("item-acquisition")),
      gold: textOf(byClass("build-gold")),
      badge: textOf(byClass("badge")),
    };
  });
}

function projectChips() {
  return elements["build-chips"].children.map((chip) => ({
    classes: sortedClasses(chip),
    parts: chip.children.map((part) => ({ cls: part.className, text: part.textContent, title: part.title })),
  }));
}

function projectTags() {
  return elements["build-tags"].children.map((chip) => ({
    classes: sortedClasses(chip),
    text: chip.textContent,
    title: chip.title,
  }));
}

const MUTATIONS = {
  new: () => run("onNew()"),
  rename: () => run("onRename()"),
  delete: () => run("onDelete()"),
  setLive: () => run("onSetLive()"),
  import: () => run("onImport()"),
  select: (i) => run(`selectBuild(${JSON.stringify(i)})`),
  toggleFavorite: (id, i) => LolData.toggleFavorite(id, i),
  move: (from, to) => run(`moveBuildTo(${from}, ${to})`),
  step: (pos, dir) => run(`moveInBuild(${pos}, ${dir})`),
  toggleItem: (pos) => run(`toggleBuildItem(${pos})`),
  remove: (pos) => run(`removeFromBuild(${pos})`),
  addItem: (id) => run(`addItemToBuild(${id})`),
  toggleTag: (tag, addOnly) => {
    sandbox.__args = [tag, addOnly];
    run("toggleTag(...__args)");
  },
  importPro: (match) => {
    sandbox.__match = match;
    run("importProBuildToActive(__match)");
  },
  saveProFavorite: (match) => {
    sandbox.__match = match;
    run("saveProAsFavorite(__match)");
  },
};

FixedDate.__buildsOracle = (op, spec, ...args) => {
  args = structuredClone(args);
  install(spec);
  if (op in MUTATIONS) {
    MUTATIONS[op](...args);
    return { builds: store.builds_v2 ?? null, promptArgs };
  }
  switch (op) {
    case "rows":
      run("renderBuild()");
      return {
        total: elements["build-gold-total"].textContent,
        originHidden: elements["build-origin"].hidden,
        origin: elements["build-origin"].textContent,
        source: elements["build-source"].textContent,
        rows: projectRows(),
      };
    case "chips":
      run("renderChips()");
      return projectChips();
    case "tags":
      run("renderTags()");
      return projectTags();
    case "popular":
      return run(`popularItemsNotInBuild(${JSON.stringify(args[0])})`);
    case "filterChamps":
      return run(`filterChamps(${JSON.stringify(args[0])}, ${args[1]})`);
    case "champByName": {
      const found = run(`champByName(${JSON.stringify(args[0])})`);
      return found ? { id: found.id, name: found.name } : null;
    }
    case "grouped":
      return args[0].toLocaleString(spec.lang);
    case "providerText":
      return run(`providerDiagnosticText(${JSON.stringify(args[0])})`);
    default:
      throw new Error(`unknown op ${op}`);
  }
};

const op = (id, name, spec, ...args) => ({ id, fn: "Date.__buildsOracle", args: [name, spec, ...args] });

const build = (name, items, off = [], extra = {}) => ({ name, items, off, ...extra });
const container = (builds, active = 0) => ({ builds, active });
const doc = (perChamp, def = container([build("Standard", [])])) =>
  JSON.stringify({ default: def, perChamp });
const CHAMP = { id: 131, name: "Diana" };

// Three builds with off positions, the favorite on the second one and fields
// the model does not know (src, patch, tags) that must survive every edit.
const RICH = doc({
  15: container([build("Crit", [3031], [], { src: "opgg", patch: "16.18" })]),
  131: container(
    [
      build("Mond", [3074, 1053, 3077, 3133], [1], { tags: ["SoloQ", "Pro", "X"], src: "Import" }),
      build("Zweiter", [3003, 3040, 3074], [0, 2], { fav: true, src: "ProBuild", patch: "16.18" }),
      build("Dritter", [], []),
    ],
    0,
  ),
});
const ONE = doc({ 131: container([build("Solo", [3074, 3003])]) });
const NONE = doc({});

// A pro match as the backend sends it, trimmed to what the save reads.
const PRO = {
  name: "Faker",
  finalBuild: [3074, 3003, 220007, 999999, 3040],
  runes: { primary: [8112, 8126, 8137, 8135], secondary: [8009, 8014], shards: [5005, 5008, 5011], primaryStyle: 8100, subStyle: 8000 },
  spells: [4, 14],
  skillOrder: ["Q", "W", "E", "Q", "Q", "R"],
};

const base = (store = RICH, extra = {}) => ({ store: { builds_v2: store }, scope: CHAMP, ...extra });

const cases = [
  // + Build (handler build-new)
  op("new-named", "new", base(RICH, { prompt: "Frisch" })),
  op("new-trimmed", "new", base(RICH, { prompt: "  Mit Rand  " })),
  op("new-cancelled", "new", base(RICH, { prompt: null })),
  op("new-blank", "new", base(RICH, { prompt: "   " })),
  op("new-default-name-asked", "new", base(ONE, { prompt: "Build 2" })),
  op("new-unknown-champion", "new", base(RICH, { prompt: "Erster", scope: { id: 7, name: "Aatrox" } })),
  op("new-unknown-champion-in-key-order", "new", base(NONE, { prompt: "Erster", scope: { id: 7, name: "Aatrox" } })),
  op("new-no-stored-document", "new", { store: {}, scope: CHAMP, prompt: "Neu" }),

  // rename (handler build-rename)
  op("rename-active", "rename", base(RICH, { prompt: "Umbenannt" })),
  op("rename-trimmed", "rename", base(RICH, { prompt: " \tB\u00e4ume " })),
  op("rename-cancelled", "rename", base(RICH, { prompt: null })),
  op("rename-blank", "rename", base(RICH, { prompt: "" })),
  op("rename-unknown-champion", "rename", base(RICH, { prompt: "X", scope: { id: 7, name: "Aatrox" } })),

  // delete (handler build-delete)
  op("delete-middle", "delete", base(RICH)),
  op("delete-first-stays-at-zero", "delete", base(doc({ 131: container([build("A", [1]), build("B", [2])], 0) }))),
  op("delete-last-index", "delete", base(doc({ 131: container([build("A", [1]), build("B", [2]), build("C", [3])], 2) }))),
  op("delete-only-build-is-cleared", "delete", base(doc({ 131: container([build("Solo", [3074], [0], { fav: true, src: "Import", tags: ["Pro"] })]) }))),
  op("delete-unknown-champion-clears-the-new-build", "delete", base(RICH, { scope: { id: 7, name: "Aatrox" } })),

  // select a chip (selectBuild)
  op("select-third", "select", base(RICH), 2),
  op("select-the-favorite-again", "select", base(RICH), 1),
  op("select-unknown-champion", "select", base(RICH, { scope: { id: 7, name: "Aatrox" } }), 0),

  // Active in Live (handler build-set-live) and the chip star
  op("set-live-active-build", "setLive", base(RICH)),
  op("set-live-after-the-favorite-moved", "setLive", base(doc({ 131: container([build("A", [1], [], { fav: true }), build("B", [2])], 1) }))),
  op("star-sets-the-favorite", "toggleFavorite", base(RICH), 131, 0),
  op("star-clears-the-favorite", "toggleFavorite", base(RICH), 131, 1),
  op("star-twice-keeps-active", "toggleFavorite", base(doc({ 131: container([build("A", [1], [], { fav: true }), build("B", [2])], 0) })), 131, 0),
  op("star-unknown-champion", "toggleFavorite", base(RICH, { scope: { id: 7, name: "Aatrox" } }), 7, 0),

  // reorder (moveBuildTo and the arrow buttons)
  op("move-down", "move", base(RICH), 0, 2),
  op("move-up", "move", base(RICH), 3, 1),
  op("move-adjacent-down", "move", base(RICH), 1, 2),
  op("move-same-is-noop", "move", base(RICH), 1, 1),
  op("move-out-of-range-from", "move", base(RICH), 9, 1),
  op("move-out-of-range-to", "move", base(RICH), 1, 9),
  op("move-negative", "move", base(RICH), -1, 1),
  op("move-off-follows-the-moved-item", "move", base(doc({ 131: container([build("A", [10, 11, 12, 13], [0, 1, 3])]) })), 0, 3),
  op("move-off-shifts-up-for-the-skipped-range", "move", base(doc({ 131: container([build("A", [10, 11, 12, 13], [1, 2])]) })), 0, 3),
  op("move-off-shifts-down-for-the-skipped-range", "move", base(doc({ 131: container([build("A", [10, 11, 12, 13], [1, 2])]) })), 3, 0),
  op("move-without-off-field-adds-it", "move", base(doc({ 131: { builds: [{ name: "A", items: [1, 2, 3] }], active: 0 } })), 0, 2),
  op("step-up", "step", base(RICH), 3, -1),
  op("step-down", "step", base(RICH), 0, 1),
  op("step-up-at-top-is-noop", "step", base(RICH), 0, -1),
  op("step-down-at-bottom-is-noop", "step", base(RICH), 3, 1),
  op("step-swaps-off-positions", "step", base(doc({ 131: container([build("A", [10, 11, 12], [0])]) })), 0, 1),

  // include checkbox, remove, add
  op("toggle-item-off", "toggleItem", base(RICH), 0),
  op("toggle-item-on-again", "toggleItem", base(RICH), 1),
  op("toggle-item-creates-off", "toggleItem", base(doc({ 131: { builds: [{ name: "A", items: [1, 2] }], active: 0 } })), 1),
  op("remove-first", "remove", base(RICH), 0),
  op("remove-last", "remove", base(RICH), 3),
  op("remove-an-off-item-shifts-the-rest", "remove", base(doc({ 131: container([build("A", [10, 11, 12, 13], [1, 3])]) })), 1),
  op("remove-out-of-range", "remove", base(RICH), 9),
  op("add-item", "addItem", base(RICH), 3074),
  op("add-item-twice-in-row", "addItem", base(ONE), 3003),
  op("add-illegal-item-is-refused", "addItem", base(RICH), 220007),
  op("add-unknown-item-is-refused", "addItem", base(RICH), 999999),
  op("add-item-creates-the-container", "addItem", base(NONE), 3074),

  // tags
  op("tag-preset-on", "toggleTag", base(RICH), "ARAM", false),
  op("tag-preset-off", "toggleTag", base(RICH), "SoloQ", false),
  op("tag-custom-add-only-new", "toggleTag", base(RICH), "Neu", true),
  op("tag-custom-add-only-existing-stays", "toggleTag", base(RICH), "X", true),
  op("tag-custom-toggle-existing-removes", "toggleTag", base(RICH), "X", false),
  op("tag-on-a-build-without-tags-adds-the-field", "toggleTag", base(ONE), "Flex", false),

  // text import (handler build-import)
  op("import-ids", "import", base(RICH, { ids: [3074, 1053, 3133] })),
  op("import-keeps-the-name-and-drops-off", "import", base(RICH, { ids: [3003] })),
  op("import-over-an-existing-source", "import", base(doc({ 131: container([build("A", [1], [0], { src: "opgg", fav: true })]) }), { ids: [3003, 3040] })),
  op("import-nothing-recognized", "import", base(RICH, { ids: null })),

  // pro build import (importProBuildToActive)
  op("pro-import-replaces-items", "importPro", base(RICH), { name: "Faker", finalBuild: [3074, 3003, 220007, 999999, 3040] }),
  op("pro-import-keeps-off-and-source", "importPro", base(RICH), { name: "Faker", finalBuild: [3003] }),
  op("pro-import-sets-the-source-when-missing", "importPro", base(doc({ 131: container([build("Mond", [3074], [0])]) })), { name: "Faker", finalBuild: [3003, 3040] }),
  op("pro-import-only-consumables-changes-nothing", "importPro", base(RICH), { name: "Faker", finalBuild: [220007, 999999] }),
  op("pro-import-without-a-name", "importPro", base(NONE), { finalBuild: [3003] }),

  // pro build as favorite (saveProAsFavorite)
  op("pro-fav-new-build", "saveProFavorite", base(RICH), PRO),
  op("pro-fav-replaces-the-build-of-that-name", "saveProFavorite", base(doc({ 131: container([build("Pro: Faker", [1, 2], [0], { fav: false }), build("B", [3])], 1) })), PRO),
  op("pro-fav-twice-clears-the-favorite", "saveProFavorite", base(doc({ 131: container([build("Pro: Faker", [3003], [], { src: "ProBuild", fav: true }), build("B", [3])], 1) })), PRO),
  op("pro-fav-on-another-favorite-moves-it", "saveProFavorite", base(RICH), { ...PRO, name: "Caps" }),
  op("pro-fav-without-a-name-is-match", "saveProFavorite", base(NONE), { finalBuild: [3003] }),
  op("pro-fav-with-a-patch", "saveProFavorite", base(ONE), { ...PRO, patch: "16.18" }),
  op("pro-fav-only-consumables-saves-nothing", "saveProFavorite", base(RICH), { name: "Faker", finalBuild: [220007, 999999] }),
  op("pro-fav-thin-match-fills-the-defaults", "saveProFavorite", base(ONE), { finalBuild: [3003, 3040] }),

  // list rows (renderBuild)
  op("rows-empty-build", "rows", base(doc({ 131: container([build("Leer", [])]) }))),
  op("rows-plain", "rows", base(ONE)),
  op("rows-off-and-total", "rows", base(RICH)),
  op("rows-unavailable-item", "rows", base(doc({ 131: container([build("A", [3074, 220007, 1221, 773074, 999999])]) }))),
  op("rows-owned-and-next", "rows", base(ONE, { owned: [3003] })),
  op("rows-owned-via-component", "rows", base(doc({ 131: container([build("A", [3077, 3074, 3003])]) }), { owned: [3074] })),
  op("rows-next-skips-an-off-item", "rows", base(doc({ 131: container([build("A", [3003, 3040, 3074], [0])]) }))),
  op("rows-skips-consume-steps", "rows", { store: { builds_v2: doc({ 131: container([build("A", [3003, 3040, 3074])]) }), skips_v1: "[3003]" }, scope: CHAMP }),
  op("rows-duplicate-items-owned-once", "rows", base(doc({ 131: container([build("A", [3003, 3003, 3040])]) }), { owned: [3003] })),
  op("rows-manual-target-badge", "rows", base(ONE, { store: { builds_v2: ONE, targetMode_v1: "manual", flexTarget_v1: "3003" } })),
  op("rows-manual-target-ignored-in-build-mode", "rows", base(ONE, { store: { builds_v2: ONE, flexTarget_v1: "3003" } })),
  op("rows-origin-import", "rows", base(RICH, { store: { builds_v2: RICH } })),
  op("rows-origin-probuild", "rows", base(doc({ 131: container([build("A", [3003], [], { src: "ProBuild" })]) }))),
  op("rows-origin-provider", "rows", base(doc({ 131: container([build("A", [3003], [], { src: "opgg" })]) }))),
  op("rows-unknown-champion-shows-the-fresh-build", "rows", base(RICH, { scope: { id: 7, name: "Aatrox" } })),
  op("rows-german-total", "rows", base(ONE, { lang: "de" })),
  op("rows-spanish-total", "rows", base(doc({ 131: container([build("A", [3074, 3003, 3040, 3074])]) }), { lang: "es" })),
  op("rows-korean-total", "rows", base(ONE, { lang: "ko" })),
  op("rows-french-total", "rows", base(ONE, { lang: "fr" })),

  // chips and tags
  op("chips-rich", "chips", base(RICH)),
  op("chips-tag-overflow-and-patch", "chips", base(doc({ 131: container([build("A", [1, 2], [], { tags: ["a", "b", "c", "d"], patch: "16.18", src: "opgg" })]) }))),
  op("chips-unknown-champion", "chips", base(RICH, { scope: { id: 7, name: "Aatrox" } })),
  op("chips-german", "chips", base(RICH, { lang: "de" })),
  op("tags-presets-and-custom", "tags", base(RICH)),
  op("tags-none", "tags", base(ONE)),

  // quick pick
  op("popular-sorted-and-capped", "popular", base(ONE, { rec: { itemPopularity: [
    { id: 3003, pickRate: 0.5, metric: "item-pick-rate" },
    { id: 3040, pickRate: 0.6, metric: "item-pick-rate" },
    { id: 3074, pickRate: 0.6, metric: "item-pick-rate" },
    { id: 3133, pickRate: 0.1, metric: "item-pick-rate" },
  ] } }), [3003]),
  op("popular-skips-items-in-the-build", "popular", base(ONE, { rec: { itemPopularity: [
    { id: 3003, pickRate: 0.5, metric: "item-pick-rate" },
    { id: 3040, pickRate: 0.4, metric: "item-pick-rate" },
  ] } }), [3003, "3040"]),
  op("popular-filters-bad-rows", "popular", base(ONE, { rec: { itemPopularity: [
    { id: 3003, pickRate: 1.5, metric: "item-pick-rate" },
    { id: 3040, pickRate: -0.1, metric: "item-pick-rate" },
    { id: 3074, pickRate: 0.3, metric: "unknown-metric" },
    { id: 3133, pickRate: null, metric: "buy-rate" },
    { id: 1053, pickRate: 3.2, metric: "buy-rate" },
    { id: 220007, pickRate: 0.9, metric: "item-pick-rate" },
    { id: 999999, pickRate: 0.9, metric: "item-pick-rate" },
    { id: 1221, pickRate: 0.9, metric: "item-pick-rate" },
  ] } }), []),
  op("popular-first-row-per-item-wins", "popular", base(ONE, { rec: { itemPopularity: [
    { id: 3003, pickRate: 0.2, metric: "last-item-pick-rate" },
    { id: 3003, pickRate: 0.9, metric: "item-pick-rate" },
  ] } }), []),
  op("popular-without-a-recommendation", "popular", base(ONE), []),

  // champion autocomplete
  ...[
    ["prefix-first", "ka", 8],
    ["contains-after-prefix", "an", 8],
    ["limit", "a", 3],
    ["empty-query", "", 8],
    ["punctuation-is-ignored", "ka'", 8],
    ["no-match", "zzz", 8],
    ["whitespace-query", "nunu w", 8],
    ["uppercase-query", "DIA", 8],
  ].map(([name, query, limit]) =>
    op(`filter-${name}`, "filterChamps", { champs: CHAMPS(), scope: null }, query, limit),
  ),
  ...[
    ["exact", "Diana"],
    ["exact-normalized", "kai sa"],
    ["partial-shortest", "ka"],
    ["partial-tie-keeps-first", "a"],
    ["no-match", "zzz"],
    ["empty", "  "],
  ].map(([name, query]) => op(`by-name-${name}`, "champByName", { champs: CHAMPS(), scope: null }, query)),

  // provider names in diagnostics (providerDiagnosticText)
  ...[
    "Seite nicht erreichbar",
    "HTTP 500 from op.gg, retry in 5s",
    "opgg and OP.GG and Op.Gg",
    "u.gg blitz.gg blitz mobalytics.gg lolalytics.com deeplol.gg probuildstats.com parse.bot",
    "BLITZ.GG; Blitz; MOBALYTICS; LoLalytics; DeepLol; ProBuildStats; Parse.Bot",
    "blitz.ggx stays half-matched",
    "xop.gg and op.ggx and _blitz and blitz_ are not whole words",
    "probuildstats.comx probuildstats.com.",
    "opXgg o.pgg opp.gg",
    "u.ggg ug.gg parsebot parse-bot",
    "\u00e4blitz blitz\u00e4 \u212aeep",
    "Error: operation failed at deeplol.gg/champion/ahri (op.gg)",
    "",
  ].map((text, index) => op(`provider-text-${index}`, "providerText", { lang: "en" }, text)),
  ...["de", "es", "ko"].map((lang) =>
    op(`provider-text-label-${lang}`, "providerText", { lang }, "blitz.gg: 502 Bad Gateway"),
  ),

  // localized numbers
  ...["en", "de", "es", "ko", "fr"].flatMap((lang) =>
    [0, 999, 1000, 1300, 9999, 12345, 123456, 1234567].map((value) =>
      op(`grouped-${lang}-${value}`, "grouped", { lang }, value),
    ),
  ),
];

// Names with every collation case the autocomplete sorts: apostrophes,
// spaces, ampersands and periods next to plain letters.
function CHAMPS() {
  const names = [
    "Aatrox", "Ahri", "Akali", "Kai'Sa", "Kalista", "Karma", "Karthus", "Kassadin", "Katarina",
    "Kayle", "Kayn", "Kennen", "Kha'Zix", "K'Sante", "Nunu & Willump", "Renata Glasc", "Diana",
    "Dr. Mundo", "Wukong", "LeBlanc", "Lee Sin", "Jarvan IV", "Bel'Veth", "Cho'Gath", "Rek'Sai",
    "Vel'Koz", "Kog'Maw", "Nami", "Anivia", "Annie", "Aphelios", "Ashe",
  ];
  return Object.fromEntries(names.map((name, index) => [String(10 + index * 7), name]));
}

export default { module: "builds_model", scripts: [], cases };
