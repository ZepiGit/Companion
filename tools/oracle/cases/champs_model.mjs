// Golden cases for the `champs_model` module of companion-core: the pure
// logic behind the left column of the Champs tab (ui/main.js) and the augment
// source binding of ui/augment-selection.js.
//
// main.js is a classic script with DOM work at load time, so it cannot be
// loaded whole. Like cases/trends.mjs this module builds its own sandboxes
// instead: a jsdom window carries the real shared.js, dom.js and i18n.js, and
// the functions under test are cut out of main.js / profile-view.js by their
// source markers and evaluated in that window. A moved marker fails the import
// loudly (the slice helper throws), so the oracle never records a stub.
//
// Ops (the first argument of `Date.__champsModelOracle`):
//   filter       filterChamps(query, limit) over a champion table
//   by-name      champByName(input)
//   quick-pick   quickPickChampIds() with storage seeds and a profile
//   qp-all       renderQpAll(): the order of the expanded grid
//   name-order   the champion names sorted with `localeCompare`, the one thing
//                the Rust app asks the WebView for (see below)
//   tier-render  renderTierList() projected from the DOM
//   hub-render   renderMayhemHubTab() projected from the DOM
//   dive         renderAugmentDeepDiveContent() projected from the DOM
//   chain        a scripted sequence of loads and (late) responses over the
//                tier list, the Mayhem pool and the champion scope; the tier
//                list also waits for the meta, the other half of its
//                `Promise.all`. That half is the real `LolData.loadMeta` of
//                shared.js over a held `fetchJson`: `meta.locale` switches the
//                language (a load starts and overtakes the running one),
//                `meta.respond` answers the three fetches of the nth load,
//                `clock.advance` moves `Date.now()` (the lock after a failure),
//                `version.set` makes `loadVersion` name another patch (the
//                key of every later load is `${version}:${locale}`),
//                `version.hold` keeps every `loadVersion` waiting until
//                `version.release` resolves it
//   source       AugmentSelection.sourceMatches / tierLabel
// The Rust port recomputes every result from pure functions and compares.
//
// `localeCompare` in main.js takes no locale: the order follows the default
// locale of the runtime (the WebView). A case carries `collation` to run under
// another default locale, and every other case runs under en-US instead of
// whatever locale the machine that records the golden file happens to have.
// The Rust model cannot reproduce every locale, so the app lets the WebView
// sort the names and feeds the answer to the model as a rank table: the
// `name-order` case is that answer, the other cases of a collation are what
// the model must produce from it.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { JSDOM } from "jsdom";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const MAIN = read("main.js");

// The full champion rosters of every locale the meta can load (names only,
// from Data Dragon; see data/champion_names.json). A case names its roster by
// locale instead of repeating 173 names per case.
const NAMES = JSON.parse(readFileSync(join(CASES_DIR, "..", "data", "champion_names.json"), "utf8"));
const rosterOf = (spec) => (typeof spec.champs === "string" ? NAMES.locales[spec.champs] : spec.champs);

// The text between two markers; either marker missing is an error.
function between(source, start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw new Error(`oracle slice markers moved: ${start} .. ${end}`);
  return source.slice(from, to);
}

// The statement of `onI18nApply` that redraws the tier list after a language
// switch; it sits outside the cut-out `overview` slice.
const LANG_REDRAW = between(MAIN, "if (tierListData || tierListError) renderTierList();", "\n");

const SLICES = {
  recDefaults: between(MAIN, "function recTier() {", "// AUTO only gets a provider lane"),
  filterChamps: between(MAIN, "function filterChamps(", "function attachChampAutocomplete("),
  champByName: between(MAIN, "function champByName(", "// Central champion selection"),
  quickPick: between(MAIN, 'const LAST_CHAMP_KEY = "lastChamp_v1"', "// Toggle the favorite star"),
  qpAll: between(MAIN, "function renderQpGrid(", "// Rebuild the panel and control its visibility."),
  overview: between(MAIN, "let tierListData = null;", '$("mayhem-search")?.addEventListener("input", renderMayhemHubTab);'),
  dive: between(MAIN, "function renderAugmentDeepDiveContent(", "const checkGameConfigBtn"),
  replaceTokens: between(read("profile-view.js"), "function replaceTokens(", "// Compact, localized number format"),
};

const PAGE = `<!doctype html><body>
  <input id="tier-search"><div id="tier-list-container"></div>
  <input id="mayhem-search"><input id="mayhem-champ"><button id="mayhem-champ-clear" hidden></button>
  <div id="mayhem-champ-bar" hidden></div><div id="mayhem-scope-note" hidden></div>
  <div id="mayhem-augment-grid"></div><div id="qp-all-grid"></div><div id="deep-dive-content"></div>
</body>`;

// A fresh window with the real shared scripts and the cut-out functions. The
// stubs stand in for the globals main.js reads from other parts of itself.
function makeWindow({ storage = {}, champs = null, mode = "rift", lang = "en", collation = "en-US" } = {}) {
  const dom = new JSDOM(PAGE, { runScripts: "outside-only", url: "https://tauri.localhost/" });
  const win = dom.window;
  // Script semantics, not eval: top-level const/let of one source stay visible
  // to the next one, like the classic scripts of the real page.
  const context = dom.getInternalVMContext();
  win.run = (code) => vm.runInContext(code, context);
  const store = { ...storage };
  if (lang !== "en") store.uiLang_v1 = lang;
  win.AppStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
    setItem: (key, value) => { store[key] = String(value); },
    removeItem: (key) => { delete store[key]; },
  };
  win.run(read("shared.js"));
  win.run(read("dom.js"));
  win.run(read("i18n.js"));
  win.run(SLICES.replaceTokens);
  win.run(SLICES.recDefaults);
  // Quiet stubs for the parts of main.js the slices only touch in handlers.
  // The WebView's default locale, as far as `localeCompare` sees it.
  win.run(`(() => {
    const collator = new Intl.Collator(${JSON.stringify(collation)});
    String.prototype.localeCompare = function (that) { return collator.compare(String(this), String(that)); };
  })()`);
  win.run(`
    var invokeLog = [];
    var pending = [];
    var currentModeValue = ${JSON.stringify(mode)};
    function currentMode() { return currentModeValue; }
    function invoke(command, args) {
      invokeLog.push({ command, args });
      return new Promise((resolve, reject) => pending.push({ command, args, resolve, reject }));
    }
    function attachChampAutocomplete() {}
    function selectChampion() {}
    function setRecPos() {}
    function switchTab() {}
    function openAugmentDeepDive() {}
    function renderLiveMayhem() {}
    var lastLive = null;
    var mayhemData = null;
    // The real LolData.loadMeta (shared.js) with the network held back: the
    // manifest names one patch until a chain step names another (as
    // loadVersion does, the patch becomes LolData.version when it is asked
    // for), every fetchJson waits until a chain step answers it, and
    // Date.now() moves only by hand. The catalog starts out loaded for the
    // requested locale, so the first ask is met at once. One load fetches the
    // champions, the runes and the spells, in that order.
    var metaFetches = [];
    var clockNow = 1700000000000;
    Date.now = () => clockNow;
    var manifestPatch = "16.18.1";
    // While the manifest is held, every loadVersion waits for its release.
    var manifestHeld = false;
    var manifestWaiters = [];
    LolData.version = manifestPatch;
    LolData.loadVersion = () => {
      if (manifestHeld) return new Promise((resolve) => manifestWaiters.push(resolve));
      LolData.version = manifestPatch;
      return Promise.resolve(manifestPatch);
    };
    function releaseManifest() {
      manifestHeld = false;
      LolData.version = manifestPatch;
      manifestWaiters.splice(0).forEach((resolve) => resolve(manifestPatch));
    }
    LolData.fetchJson = (url) => new Promise((resolve, reject) => metaFetches.push({ url, resolve, reject }));
    LolData.metaVersion = "16.18.1";
    LolData.metaLocaleFile = LolData.requestedLocale();
    LolData.runes = {};
    LolData.spells = {};
    function respondMeta(load, err, payloads) {
      const jobs = metaFetches.slice(load * 3, load * 3 + 3);
      if (jobs.length !== 3) throw new Error("no meta load #" + load);
      if (err !== null) jobs[0].reject(new Error(err)); else jobs[0].resolve(payloads.champs);
      jobs[1].resolve(payloads.runes);
      jobs[2].resolve(payloads.spells);
    }
  `);
  win.LolData = win.run("LolData");
  if (champs) win.LolData.champs = champs;
  win.window.log = () => {};
  win.run(SLICES.filterChamps);
  win.run(SLICES.champByName);
  win.run(SLICES.quickPick);
  win.run("function quickPickTile(id, isFav) { const n = document.createElement('div'); n.dataset.id = String(id); n.dataset.fav = String(isFav); return n; }");
  win.run(SLICES.qpAll);
  win.run(SLICES.overview);
  win.run(SLICES.dive);
  return win;
}

const text = (node) => (node ? node.textContent : null);

function projectCard(card) {
  if (!card) return null;
  const label = card.querySelector(".state-card-label");
  const body = card.querySelector(".state-card-body");
  const action = card.querySelector("button");
  return {
    kind: card.className.replace("state-card state-card--", ""),
    role: card.getAttribute("role"),
    title: label.dataset.i18n,
    body: body ? { key: body.dataset.i18n ?? null, text: body.textContent } : null,
    action: action ? action.dataset.i18n : null,
  };
}

function projectTier(win) {
  const root = win.document.getElementById("tier-list-container");
  const card = projectCard(root.querySelector(".state-card"));
  if (card) return { state: card };
  const meta = root.querySelector(".tier-list-meta");
  // Nothing rendered yet (no load started): the container is still empty.
  if (!meta) return { state: null, rows: [] };
  const rows = [...root.querySelectorAll(".tier-table-row")].map((row) => {
    const cells = row.querySelectorAll("td");
    return {
      tier: cells[0].textContent,
      tierClass: cells[0].className,
      name: cells[1].textContent,
      winRate: cells[2].textContent,
      pickRate: cells[3].textContent,
      title: row.title,
    };
  });
  const toggle = root.querySelector(".tier-list-toggle");
  return {
    state: null,
    region: { role: root.getAttribute("role"), label: root.getAttribute("aria-label") },
    // The note is a child element of the meta line; its text is not the line.
    meta: [...meta.childNodes].filter((node) => node.nodeType === 3).map((node) => node.textContent).join(""),
    note: text(meta.querySelector(".data-source-note")),
    headers: [...root.querySelectorAll("thead th")].map((th) => th.textContent),
    rows,
    toggle: toggle ? { text: toggle.textContent, expanded: toggle.getAttribute("aria-expanded") } : null,
  };
}

function projectHub(win) {
  const doc = win.document;
  const grid = doc.getElementById("mayhem-augment-grid");
  const noteHost = doc.getElementById("mayhem-scope-note");
  const note = noteHost.hidden ? null : noteHost.textContent;
  const card = projectCard(grid.querySelector(".state-card"));
  if (card) return { note, state: card, cards: [] };
  const cards = [...grid.querySelectorAll(".aug-card")].map((node) => {
    const badge = node.querySelector(".tier-badge");
    const icon = node.querySelector(".aug-card-icon");
    return {
      key: node.dataset.deepDiveKey,
      name: node.querySelector(".aug-card-name").textContent,
      type: node.querySelector(".aug-card-type").textContent,
      tier: badge.textContent,
      tierClass: badge.className,
      icon: icon ? icon.getAttribute("src") : null,
      symbol: text(node.querySelector(".aug-card-symbol")),
      stats: text(node.querySelector(".aug-card-stats")),
    };
  });
  return { note, state: null, cards };
}

function projectDive(win) {
  const content = win.document.getElementById("deep-dive-content");
  const sections = [...content.children].map((node) => ({
    class: node.className,
    // A leaf section (the no-stats note) carries its own text.
    text: node.children.length ? null : node.textContent,
    texts: [...node.querySelectorAll("*")].filter((n) => !n.children.length).map((n) => ({ class: n.className, text: n.textContent })),
  }));
  return sections;
}

function champTable(rows) {
  return Object.fromEntries(rows.map(([id, name, slug]) => [String(id), { name, slug: slug ?? name, title: "" }]));
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

// The answers of a meta load: the roster of the case as the champion list,
// plus one rune tree and one spell (loadMeta refuses an empty list).
function metaPayloads(roster) {
  const rows = roster.length ? roster : [[1, "Annie"]];
  return {
    champs: { data: Object.fromEntries(rows.map(([id, name, slug]) => [slug ?? name, { key: String(id), id: slug ?? name, name, title: "", blurb: "", tags: [], spells: [] }])) },
    runes: [{ id: 8100, icon: "perk-images/Styles/7200_Domination.png", name: "Domination", slots: [{ runes: [{ id: 8112, icon: "perk-images/Styles/Domination/Electrocute/Electrocute.png", name: "Electrocute" }] }] }],
    spells: { data: { SummonerFlash: { key: "4", name: "Flash", image: { full: "SummonerFlash.png" } } } },
  };
}

async function runChain(spec) {
  const win = makeWindow({ storage: spec.storage ?? {}, champs: champTable(spec.champs ?? []), mode: spec.mode ?? "rift" });
  const out = [];
  // The chain cases pin which state is visible and which payload rendered, not
  // the markup (the render cases do that).
  const tierSummary = () => {
    const tier = projectTier(win);
    if (tier.state) return { state: tier.state.kind, body: tier.state.body?.key ?? null };
    if (!("meta" in tier)) return { state: "empty" };
    return { state: tier.rows.length ? "table" : "none", names: tier.rows.map((row) => row.name), toggle: tier.toggle?.text ?? null, note: tier.note };
  };
  const hubSummary = () => {
    const hub = projectHub(win);
    if (hub.state) return { state: hub.state.kind, body: hub.state.body?.text ?? null, note: hub.note };
    return { state: hub.cards.length ? "cards" : "empty", names: hub.cards.map((card) => card.name), note: hub.note };
  };
  const snapshot = (label) => {
    out.push({
      step: label,
      tier: tierSummary(),
      hub: hubSummary(),
      metaLoads: win.run("metaFetches.length") / 3,
      invokes: win.run("invokeLog").map((call) => ({ command: call.command, args: JSON.parse(JSON.stringify(call.args ?? null)) })),
    });
  };
  for (const [index, step] of spec.steps.entries()) {
    const label = `${index}:${step.op}`;
    switch (step.op) {
      case "tier.load": win.run(`loadTierList(${step.force ? "true" : "false"})`); break;
      case "tier.queue": win.run(`tierQueue = ${JSON.stringify(step.value)}`); break;
      case "tier.role": win.run(`tierRole = ${JSON.stringify(step.value)}`); break;
      case "tier.store": win.AppStorage.setItem(step.key, step.value); break;
      case "tier.search": win.document.getElementById("tier-search").value = step.value; win.run("tierListExpanded = false; renderTierList()"); break;
      case "tier.lang":
        win.AppStorage.setItem("uiLang_v1", step.value);
        win.run(LANG_REDRAW);
        break;
      case "tier.toggle": win.document.querySelector(".tier-list-toggle").click(); break;
      case "tier.overview": win.run("renderChampionOverview()"); break;
      // The language switches: loadMeta starts a load for it. The load that
      // ran before is overtaken but runs on.
      case "meta.locale":
        win.AppStorage.setItem("locale_v1", step.value);
        win.run("LolData.loadMeta().catch(() => {})");
        break;
      // The three fetches of the nth load (in the order loads started) are
      // answered, the champion list with an error when `err` is given.
      case "meta.respond": win.run(`respondMeta(${step.load}, ${JSON.stringify("err" in step ? step.err : null)}, ${JSON.stringify(metaPayloads(spec.champs ?? []))})`); break;
      case "clock.advance": win.run(`clockNow += ${step.ms}`); break;
      // The manifest names a new patch: every `loadMeta` from now on keys its
      // loads with it, the loads already running keep theirs.
      case "version.set": win.run(`manifestPatch = ${JSON.stringify(step.value)}`); break;
      // `loadVersion` waits (the versions.json request is on its way) until
      // the release resolves every waiting call with the manifest's patch.
      case "version.hold": win.run("manifestHeld = true"); break;
      case "version.release": win.run("releaseManifest()"); break;
      case "hub.refresh": win.run("refreshMayhemData()"); break;
      case "hub.pick":
        win.run(`mayhemChampSel = ${JSON.stringify(step.champ)}; loadMayhemChamp();`);
        break;
      case "hub.clear": win.run("clearMayhemChamp()"); break;
      case "hub.search": win.document.getElementById("mayhem-search").value = step.value; win.run("renderMayhemHubTab()"); break;
      case "settle": {
        // Resolve or reject the nth recorded invoke, in recording order.
        const pending = win.run("pending");
        const call = pending[step.call];
        if (!call) throw new Error(`chain step ${label}: no invoke #${step.call}`);
        if ("err" in step) call.reject(step.err); else call.resolve(step.ok);
        break;
      }
      default: throw new Error(`unknown chain op ${step.op}`);
    }
    await flush();
    snapshot(label);
  }
  win.close();
  return out;
}

async function runOp(op, spec) {
  if (op === "chain") return runChain(spec);
  const win = makeWindow({ storage: spec.storage ?? {}, champs: spec.champs ? champTable(rosterOf(spec)) : null, lang: spec.lang ?? "en", mode: spec.mode ?? "rift", collation: spec.collation });
  try {
    switch (op) {
      case "name-order": {
        // The script the app evaluates in the WebView, over the names in roster order.
        const order = win.run("(() => { const names = Object.values(LolData.champs).map((champ) => champ.name); return names.slice().sort((a, b) => a.localeCompare(b)); })()");
        return JSON.parse(JSON.stringify(order));
      }
      case "filter":
        return JSON.parse(JSON.stringify(win.run(`filterChamps(${JSON.stringify(spec.query)}, ${spec.limit ?? 8})`)));
      case "by-name": {
        const hit = win.run(`champByName(${JSON.stringify(spec.input)})`);
        return hit ? { id: hit.id, name: hit.name } : null;
      }
      case "quick-pick":
        win.run(`profileForQuickPick = ${JSON.stringify(spec.profile ?? null)}`);
        return win.run("quickPickChampIds()");
      case "qp-all": {
        win.run("renderQpAll()");
        return [...win.document.querySelectorAll("#qp-all-grid > div")].map((node) => ({ id: Number(node.dataset.id), fav: node.dataset.fav === "true" }));
      }
      case "tier-render": {
        win.document.getElementById("tier-search").value = spec.query ?? "";
        win.run(`tierListData = ${JSON.stringify(spec.data ?? null)}; tierListError = ${JSON.stringify(spec.error ?? null)}; tierListExpanded = ${spec.expanded ? "true" : "false"};`);
        win.run("renderTierList()");
        return projectTier(win);
      }
      case "hub-render": {
        win.document.getElementById("mayhem-search").value = spec.search ?? "";
        win.run(`mayhemData = ${JSON.stringify(spec.pools ?? null)}; mayhemLoadState = ${JSON.stringify(spec.poolLoad ?? "idle")};
          mayhemChampSel = ${JSON.stringify(spec.champ ?? null)}; mayhemChampData = ${JSON.stringify(spec.champData ?? null)};
          mayhemChampLoad = ${JSON.stringify(spec.champLoad ?? "idle")};`);
        win.run("renderMayhemHubTab()");
        return projectHub(win);
      }
      case "dive": {
        win.run(`renderAugmentDeepDiveContent($("deep-dive-content"), ${JSON.stringify(spec.entry)})`);
        return projectDive(win);
      }
      default: throw new Error(`unknown oracle op ${op}`);
    }
  } finally {
    win.close();
  }
}

const sourceContext = vm.createContext({ window: {} });
vm.runInContext(read("augment-selection.js"), sourceContext);
const AugmentSelection = sourceContext.window.AugmentSelection;

function runSource(spec) {
  const { value, entry, context, now } = spec;
  return {
    matches: AugmentSelection.sourceMatches(value, context, now),
    label: entry === undefined ? null : AugmentSelection.tierLabel(entry, value, context, now),
  };
}

const ROSTER = [
  [1, "Annie"], [4, "Twisted Fate"], [10, "Kayle"], [11, "Master Yi"], [18, "Tristana"], [21, "Miss Fortune"],
  [24, "Jax"], [31, "Cho'Gath"], [32, "Amumu"], [36, "Dr. Mundo"], [50, "Swain"], [51, "Caitlyn"],
  [64, "Lee Sin"], [76, "Nidalee"], [77, "Udyr"], [86, "Garen"], [103, "Ahri"], [105, "Fizz"],
  [112, "Viktor"], [114, "Fiora"], [121, "Kha'Zix"], [131, "Diana"], [133, "Quinn"], [147, "Seraphine"],
  [157, "Yasuo"], [161, "Vel'Koz"], [200, "Bel'Veth"], [222, "Jinx"], [236, "Lucian"], [267, "Nami"],
  [901, "Nunu & Willump"], [902, "Nunu"], [903, "Renata Glasc"], [904, "K'Sante"], [905, "Kai'Sa"],
  [906, "LeBlanc"], [907, "Xin Zhao"], [908, "Aurelion Sol"], [909, "Jarvan IV"], [910, "Wukong"],
  [911, "Zoë"], [912, "Zed"], [913, "Zilean"], [914, "Zeri"], [915, "Ziggs"], [916, "Zyra"],
  [917, "Ørn"], [918, "Élise"], [919, "Elise"], [920, "Eve"], [921, "Ezreal"], [922, "Abe"],
  [923, "Ahrimann"], [924, "AHRI Prime"], [925, "ahri junior"],
];

const NAMES_DE = [[1, "Annie"], [2, "Ärger"], [3, "Zahn"], [4, "Äpfel"], [5, "Apfel"], [6, "Ahorn"], [7, "Ölfass"], [8, "Oskar"]];

const FAVS_STORE = (ids) => ({ favChamps_v1: JSON.stringify(ids) });

const filterCases = [
  ["empty-query", ""],
  ["whitespace-only-query", "   "],
  ["strips-punctuation-from-query", "kha'z"],
  ["prefix-hits-before-contains-hits", "a"],
  ["contains-hits-sorted-by-name", "ah"],
  ["case-and-spaces-ignored", "TWISTED  fa"],
  ["apostrophe-names", "ko"],
  ["ampersand-name-is-reachable-by-letters", "nunu"],
  ["period-and-space-names", "mundo"],
  ["limit-of-three", "e", 3],
  ["limit-zero", "e", 0],
  ["no-hit", "zzzz"],
  ["accent-names-sort-with-their-base-letter", "z"],
  ["accent-prefix", "el"],
  ["case-variants-sort-lowercase-first", "ahri"],
  ["default-limit-eight", "i"],
].map(([id, query, limit]) => ({ id: `filter-${id}`, fn: "Date.__champsModelOracle", args: ["filter", { champs: ROSTER, query, ...(limit === undefined ? {} : { limit }) }] }));

filterCases.push(
  { id: "filter-german-umlauts-sort", fn: "Date.__champsModelOracle", args: ["filter", { champs: NAMES_DE, query: "a", limit: 12 }] },
  { id: "filter-german-umlaut-prefix", fn: "Date.__champsModelOracle", args: ["filter", { champs: NAMES_DE, query: "o", limit: 12 }] },
);

const byNameCases = [
  ["exact-name", "Ahri"],
  ["exact-ignores-case-and-punctuation", "kha'zix"],
  ["exact-with-spaces", "Lee  Sin"],
  ["partial-shortest-wins", "ahri"],
  ["partial-among-several", "nu"],
  ["partial-single", "fort"],
  ["empty-input", ""],
  ["whitespace-input", "  "],
  ["unknown", "zzz"],
  ["exact-beats-shorter-partial", "Nunu"],
  ["tie-on-length-keeps-first", "a"],
].map(([id, input]) => ({ id: `by-name-${id}`, fn: "Date.__champsModelOracle", args: ["by-name", { champs: ROSTER, input }] }));

const MIN_ROSTER = ROSTER.slice(0, 40);
const quickCases = [
  ["empty", {}, null],
  ["favorites-first", { storage: FAVS_STORE([222, 103]) }, null],
  ["last-pick-after-favorites", { storage: { ...FAVS_STORE([222]), lastChamp_v1: JSON.stringify({ id: 103, name: "Ahri" }) } }, null],
  ["last-pick-already-favorite", { storage: { ...FAVS_STORE([103]), lastChamp_v1: JSON.stringify({ id: 103, name: "Ahri" }) } }, null],
  ["unknown-favorite-dropped", { storage: FAVS_STORE([999999, 103]) }, null],
  ["falsy-favorites-dropped", { storage: { favChamps_v1: '[0,"103","x",null,157]' } }, null],
  ["corrupt-favorites", { storage: { favChamps_v1: "{oops" } }, null],
  ["profile-most-played", {}, { matches: [{ championId: 103 }, { championId: 222 }, { championId: 222 }, { championId: 157 }, { championId: 157 }, { championId: 157 }, { championId: 24 }, { championId: 24 }, { championId: 36 }] }],
  ["profile-ties-keep-first-seen", {}, { matches: [{ championId: 24 }, { championId: 103 }, { championId: 222 }, { championId: 157 }, { championId: 36 }] }],
  ["profile-most-played-slice-before-filter", {}, { matches: [{ championId: 999999 }, { championId: 999999 }, { championId: 24 }, { championId: 103 }, { championId: 222 }, { championId: 157 }] }],
  ["profile-mastery-fills-up", {}, { mastery: [{ championId: 24, points: 10 }, { championId: 103, points: 500 }, { championId: 222, points: 20 }, { championId: 157, points: 20 }] }],
  ["profile-mastery-missing-points-sort-last", {}, { mastery: [{ championId: 24 }, { championId: 103, points: 5 }] }],
  ["profile-without-fields", {}, {}],
  ["capped-at-eight", { storage: FAVS_STORE([1, 4, 10, 11, 18]) }, { mastery: [{ championId: 21, points: 9 }, { championId: 24, points: 8 }, { championId: 31, points: 7 }, { championId: 32, points: 6 }, { championId: 36, points: 5 }] }],
  ["favorites-beyond-the-cap-win", { storage: FAVS_STORE([1, 4, 10, 11, 18, 21, 24, 31, 32, 36]) }, null],
].map(([id, spec, profile]) => ({ id: `quick-pick-${id}`, fn: "Date.__champsModelOracle", args: ["quick-pick", { champs: MIN_ROSTER, ...spec, profile }] }));

const qpAllCases = [
  ["no-favorites", {}],
  ["favorites-first", { storage: FAVS_STORE([222, 4, 103]) }],
  ["favorites-with-unknown-id", { storage: FAVS_STORE([999999, 103]) }],
].map(([id, spec]) => ({ id: `qp-all-${id}`, fn: "Date.__champsModelOracle", args: ["qp-all", { champs: ROSTER, ...spec }] }));

// The sort of the autocomplete and of the expanded quick pick is
// `localeCompare`, whose ICU rules differ by script and accent. These cases
// run it over the complete rosters of the locales the meta loads, so a
// collation shortcut that only fits a hand-picked list shows up here.
const REAL_LOCALES = Object.keys(NAMES.locales);
const LETTERS = [..."abcdefghijklmnopqrstuvwxyz"];
const FRAGMENTS = ["ar", "el", "ka", "ke", "ve", "zy", "ny", "ri", "an", "so"];
const queriesOf = (locale) => {
  if (locale !== "ko_KR") return [...LETTERS, ...FRAGMENTS];
  // The most common first syllables: the starts-with group gets long, the
  // contains group longer.
  const counts = new Map();
  for (const [, name] of NAMES.locales[locale]) {
    const first = [...name][0];
    counts.set(first, (counts.get(first) ?? 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).slice(0, 24).map(([syllable]) => syllable);
};
const realRosterCases = REAL_LOCALES.flatMap((locale) => {
  const favorites = NAMES.locales[locale].filter(([id]) => [222, 103, 4, 266, 238].includes(id)).map(([id]) => id);
  const queries = queriesOf(locale);
  return [
    { id: `real-roster-${locale}-quick-pick-all`, fn: "Date.__champsModelOracle", args: ["qp-all", { champs: locale }] },
    { id: `real-roster-${locale}-quick-pick-all-favorites-first`, fn: "Date.__champsModelOracle", args: ["qp-all", { champs: locale, storage: FAVS_STORE(favorites) }] },
    ...queries.map((query, index) => ({ id: `real-roster-${locale}-filter-${String(index).padStart(2, "0")}`, fn: "Date.__champsModelOracle", args: ["filter", { champs: locale, query }] })),
    // The whole result order of three queries, not only the first eight.
    ...queries.slice(0, 3).map((query, index) => ({ id: `real-roster-${locale}-filter-all-${index}`, fn: "Date.__champsModelOracle", args: ["filter", { champs: locale, query, limit: 400 }] })),
  ];
});

// The same rosters under the default locales a WebView can have. `da-DK` puts
// "Aa" behind "Z" (Aatrox, Zaahen) and `cs-CZ` puts "Ch" behind "H"
// (Cho'Gath); the other three agree with the root order the model rebuilds.
const COLLATIONS = ["en-US", "da-DK", "cs-CZ", "de-DE", "ko-KR"];
const collationCases = REAL_LOCALES.flatMap((locale) =>
  COLLATIONS.flatMap((collation) => {
    const favorites = NAMES.locales[locale].filter(([id]) => [222, 103, 4, 266, 238].includes(id)).map(([id]) => id);
    const queries = locale === "ko_KR" ? queriesOf(locale).slice(0, 3) : ["a", "c", "ch", "aa", "z"];
    const tag = `collation-${collation}-${locale}`;
    return [
      { id: `${tag}-name-order`, fn: "Date.__champsModelOracle", args: ["name-order", { champs: locale, collation }] },
      { id: `${tag}-quick-pick-all`, fn: "Date.__champsModelOracle", args: ["qp-all", { champs: locale, collation }] },
      { id: `${tag}-quick-pick-all-favorites-first`, fn: "Date.__champsModelOracle", args: ["qp-all", { champs: locale, collation, storage: FAVS_STORE(favorites) }] },
      ...queries.map((query, index) => ({ id: `${tag}-filter-${String(index).padStart(2, "0")}`, fn: "Date.__champsModelOracle", args: ["filter", { champs: locale, collation, query, limit: 400 }] })),
    ];
  })
);

const TIER_CHAMPS = [[103, "Ahri"], [157, "Yasuo"], [222, "Jinx"], [51, "Caitlyn"], [55, "Katarina"], [64, "Lee Sin"], [86, "Garen"], [15, "Sivir"], [40, "Janna"]];

const tierEntry = (championId, tier, winRate = 0.5, pickRate = 0.05) => ({ championId, tier, winRate, pickRate, games: 1000, rank: 1 });
const MANY = (count) => Array.from({ length: count }, (_, i) => tierEntry(1000 + i, "ABCD"[i % 4], 0.5 + i / 1000, 0.01 + i / 10000));
const MANY_CHAMPS = (count) => Array.from({ length: count }, (_, i) => [1000 + i, `Champ ${String(i).padStart(2, "0")}`]);

const tierRenderCases = [
  ["basic-sr", { champs: TIER_CHAMPS, data: { source: "op.gg", queue: "SR", position: "MID", patch: "16.18", region: "GLOBAL", tier: "emerald", stale: false, champions: [tierEntry(103, "S", 0.534, 0.121), tierEntry(157, "A", 0.512, 0.098), tierEntry(222, "B", 0.4871, 0.0415)] } }],
  ["sr-all-roles", { champs: TIER_CHAMPS, data: { queue: "SR", position: null, patch: "16.18", champions: [tierEntry(103, "S")] } }],
  ["aram-queue-has-no-role", { champs: TIER_CHAMPS, data: { queue: "ARAM", position: "MID", patch: "16.18", champions: [tierEntry(103, "S")] } }],
  ["arena-queue", { champs: TIER_CHAMPS, data: { queue: "ARENA", position: null, champions: [tierEntry(103, "S")] } }],
  ["queue-missing-defaults-to-sr-text-without-role", { champs: TIER_CHAMPS, data: { position: "TOP", champions: [tierEntry(103, "S")] } }],
  ["stale-cache-marks-the-source-note", { champs: TIER_CHAMPS, data: { queue: "SR", position: "ADC", patch: "16.17", region: "EUW", tier: "gold", stale: true, champions: [tierEntry(222, "S")] } }],
  ["stale-only", { champs: TIER_CHAMPS, data: { queue: "SR", stale: true, champions: [tierEntry(222, "S")] } }],
  ["no-source-note-without-fields", { champs: TIER_CHAMPS, data: { queue: "SR", champions: [tierEntry(222, "S")] } }],
  ["null-patch-and-tier", { champs: TIER_CHAMPS, data: { queue: "SR", patch: null, region: null, tier: null, champions: [tierEntry(222, "S")] } }],
  ["lowercase-and-missing-tier-labels", { champs: TIER_CHAMPS, data: { queue: "SR", champions: [tierEntry(103, "s"), tierEntry(157, null), { championId: 222, winRate: 0.5, pickRate: 0.1 }] } }],
  ["non-numeric-rates-show-a-dash", { champs: TIER_CHAMPS, data: { queue: "SR", champions: [{ championId: 103, tier: "S", winRate: "0.5", pickRate: null }, { championId: 157, tier: "A", winRate: null, pickRate: 0.1 }] } }],
  ["unknown-champion-skipped-but-counted-in-the-window", { champs: TIER_CHAMPS, data: { queue: "SR", champions: [tierEntry(999999, "S"), tierEntry(103, "A")] } }],
  ["search-filters-by-normalized-name", { champs: TIER_CHAMPS, query: "LEE s", data: { queue: "SR", champions: [tierEntry(103, "S"), tierEntry(64, "A"), tierEntry(222, "B")] } }],
  ["search-drops-unknown-champions", { champs: TIER_CHAMPS, query: "a", data: { queue: "SR", champions: [tierEntry(999999, "S"), tierEntry(103, "A")] } }],
  ["search-without-hit-is-empty", { champs: TIER_CHAMPS, query: "zzz", data: { queue: "SR", champions: [tierEntry(103, "S")] } }],
  ["empty-list-is-empty", { champs: TIER_CHAMPS, data: { queue: "SR", champions: [] } }],
  ["champions-not-an-array", { champs: TIER_CHAMPS, data: { queue: "SR", champions: "x" } }],
  ["no-data-is-loading", { champs: TIER_CHAMPS, data: null }],
  ["error-is-failed", { champs: TIER_CHAMPS, data: null, error: "boom" }],
  ["error-wins-over-data", { champs: TIER_CHAMPS, error: "boom", data: { queue: "SR", champions: [tierEntry(103, "S")] } }],
  ["window-20-of-20", { champs: MANY_CHAMPS(20), data: { queue: "SR", champions: MANY(20) } }],
  ["window-20-of-25-collapsed", { champs: MANY_CHAMPS(25), data: { queue: "SR", champions: MANY(25) } }],
  ["window-25-of-25-expanded", { champs: MANY_CHAMPS(25), expanded: true, data: { queue: "SR", champions: MANY(25) } }],
  ["window-counts-skipped-unknown-rows", { champs: MANY_CHAMPS(25).slice(3), data: { queue: "SR", champions: MANY(25) } }],
  ["window-search-narrows-below-20", { champs: MANY_CHAMPS(25), query: "champ 1", data: { queue: "SR", champions: MANY(25) } }],
  ["german-texts", { champs: TIER_CHAMPS, lang: "de", data: { queue: "SR", position: "JUNGLE", patch: "16.18", stale: true, champions: [tierEntry(103, "S")] } }],
].map(([id, spec]) => ({ id: `tier-render-${id}`, fn: "Date.__champsModelOracle", args: ["tier-render", spec] }));

const aug = (id, name, tier, extra = {}) => ({ id, name, tier, icon: "", description: null, topChampions: [], ...extra });
const POOL = [
  aug(1001, "Critical Missile", "S", { icon: "https://blitz-cdn.blitz.gg/x.webp", description: "d", topChampions: ["Jinx"] }),
  aug(1002, "Phenomenal Evil", "A"),
  aug(1003, "Back To Basics", null),
  aug(1004, "Pick Rated", "B", { pickRate: 0.09594457988939763 }),
  aug(1005, "Zero Rate", "C", { pickRate: 0 }),
  aug(1006, "Bad Rate", "D", { pickRate: "0.5" }),
  { id: null, name: "Id Less", tier: "S", icon: "http://insecure/x.png" },
  { id: 1008, name: "", tier: "A" },
  { id: 1009, tier: "A", icon: "https://x/y.webp" },
];
const hubBase = { champs: TIER_CHAMPS };
const hubRenderCases = [
  ["idle-is-loading", { ...hubBase, poolLoad: "idle" }],
  ["pool-loading", { ...hubBase, poolLoad: "loading" }],
  ["pool-error", { ...hubBase, poolLoad: "error" }],
  ["pool-ready-cards", { ...hubBase, poolLoad: "ready", pools: { aram: POOL, arena: [] } }],
  ["pool-partial-still-shows-cards", { ...hubBase, poolLoad: "partial", pools: { aram: POOL.slice(0, 2), arena: [] } }],
  ["pool-empty-is-no-data", { ...hubBase, poolLoad: "empty", pools: { aram: [], arena: [] } }],
  ["pool-ready-without-pools-is-no-data", { ...hubBase, poolLoad: "ready", pools: null }],
  ["search-filters-by-normalized-name", { ...hubBase, poolLoad: "ready", pools: { aram: POOL, arena: [] }, search: "PHENO" }],
  ["search-without-hit", { ...hubBase, poolLoad: "ready", pools: { aram: POOL, arena: [] }, search: "zzz" }],
  ["search-skips-nameless-entries", { ...hubBase, poolLoad: "ready", pools: { aram: POOL, arena: [] }, search: "b" }],
  ["arena-pool-is-not-shown", { ...hubBase, poolLoad: "ready", pools: { aram: [], arena: POOL } }],
  ["champion-loading", { ...hubBase, champ: { id: 103, name: "Ahri", slug: "Ahri" }, champLoad: "loading" }],
  ["champion-idle-is-loading", { ...hubBase, champ: { id: 103, name: "Ahri", slug: "Ahri" }, champLoad: "idle" }],
  ["champion-error", { ...hubBase, champ: { id: 103, name: "Ahri", slug: "Ahri" }, champLoad: "error" }],
  ["champion-unavailable", { ...hubBase, champ: { id: 103, name: "Ahri", slug: "Ahri" }, champLoad: "unavailable" }],
  ["champion-cards", { ...hubBase, champ: { id: 103, name: "Ahri", slug: "Ahri" }, champLoad: "ready", champData: { augments: POOL.slice(0, 4) }, poolLoad: "error" }],
  ["german-texts", { ...hubBase, lang: "de", poolLoad: "ready", pools: { aram: POOL.slice(0, 3), arena: [] } }],
  ["german-champion-loading", { ...hubBase, lang: "de", champ: { id: 103, name: "Ahri", slug: "Ahri" }, champLoad: "loading" }],
].map(([id, spec]) => ({ id: `hub-render-${id}`, fn: "Date.__champsModelOracle", args: ["hub-render", spec] }));

const diveCases = [
  ["full-entry", { id: 1001, name: "Critical Missile", tier: "S", icon: "https://blitz-cdn.blitz.gg/x.webp", description: "Line one.\nLine two.", topChampions: ["Jinx", "Ashe"] }],
  ["minimal-entry-shows-the-no-stats-note", { id: 1, tier: null }],
  ["pick-rate-shows-a-stat", { id: 2, name: "Rated", tier: "B", pickRate: 0.09594457988939763 }],
  ["zero-pick-rate-shows-the-note", { id: 3, name: "Zero", tier: "C", pickRate: 0 }],
  ["insecure-icon-uses-the-symbol", { id: 4, name: "Plain", tier: "A", icon: "http://x/y.png" }],
  ["empty-top-champions-and-description", { id: 5, name: "Empty", tier: "D", description: "", topChampions: [] }],
  ["german", { id: 6, name: "Deutsch", tier: "S", description: "Text", topChampions: ["Ahri"], lang: "de" }],
].map(([id, entry]) => ({ id: `dive-${id}`, fn: "Date.__champsModelOracle", args: ["dive", { entry, lang: entry.lang ?? "en" }] }));

const TIER_LIST = (champs) => ({ source: "op.gg", queue: "SR", position: null, patch: "16.18", region: "GLOBAL", tier: "emerald", stale: false, champions: champs.map((id) => tierEntry(id, "S")) });
const CHAIN_BASE = { champs: TIER_CHAMPS };
const LOCALE = (value) => ({ op: "meta.locale", value });
const META_OK = (load) => ({ op: "meta.respond", load });
const META_ERR = (load) => ({ op: "meta.respond", load, err: "CDN down" });
const PATCH = (value) => ({ op: "version.set", value });
const HOLD = { op: "version.hold" };
const RELEASE = { op: "version.release" };

const chainCases = [
  ["tier-load-then-answer", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }] }],
  ["tier-cached-key-skips-the-fetch", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "tier.load" }] }],
  ["tier-force-refetches", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-error-then-retry", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, err: "offline" }, { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([103]) }] }],
  ["tier-error-is-not-cached", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, err: "offline" }, { op: "tier.load" }, { op: "settle", call: 1, ok: TIER_LIST([103]) }] }],
  ["tier-late-ok-after-a-newer-load-is-discarded", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "settle", call: 1, ok: TIER_LIST([157]) }, { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-late-err-after-a-newer-load-is-discarded", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "settle", call: 1, ok: TIER_LIST([157]) }, { op: "settle", call: 0, err: "late failure" }] }],
  ["tier-late-ok-before-the-newer-answer-does-not-render", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "tier.queue", value: "ARENA" }, { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-discarded-answer-is-not-cached", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "settle", call: 1, ok: TIER_LIST([157]) }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "tier.queue", value: "SR" }, { op: "tier.load" }] }],
  // A re-render while a fetch runs (a search edit, a language switch) draws
  // what `tierListData` holds: nothing on the first load, the previous
  // selection's list on a refetch. The loading card is painted once, at the start.
  ["tier-search-during-the-first-load-keeps-the-loading-card", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "tier.search", value: "ahri" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }] }],
  ["tier-search-during-a-refetch-draws-the-previous-list", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "tier.search", value: "ahri" }, { op: "settle", call: 1, ok: { ...TIER_LIST([222]), queue: "ARAM" } }] }],
  ["tier-language-during-the-first-load-keeps-the-loading-card", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "tier.lang", value: "de" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-language-during-a-refetch-draws-the-previous-list", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "tier.lang", value: "de" }, { op: "settle", call: 1, ok: { ...TIER_LIST([222]), queue: "ARAM" } }] }],
  ["tier-search-before-any-load-draws-the-loading-card", { ...CHAIN_BASE, steps: [{ op: "tier.search", value: "ahri" }, { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-language-before-any-load-draws-nothing", { ...CHAIN_BASE, steps: [{ op: "tier.lang", value: "de" }] }],
  ["tier-search-during-a-retry-after-an-error-shows-the-loading-card", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, err: "offline" }, { op: "tier.load", force: true }, { op: "tier.search", value: "x" }, { op: "settle", call: 1, ok: TIER_LIST([103]) }] }],
  ["tier-language-redraws-an-error-card-in-place", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, err: "offline" }, { op: "tier.lang", value: "de" }] }],
  ["tier-search-during-a-forced-refetch-draws-the-current-list", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, { op: "tier.load", force: true }, { op: "tier.search", value: "yasuo" }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-role-is-sent-only-for-sr", { ...CHAIN_BASE, steps: [{ op: "tier.role", value: "TOP" }, { op: "tier.load" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }] }],
  ["tier-selection-reads-rank-and-region-from-storage", { ...CHAIN_BASE, storage: { recTier_v1: "diamond", recRegion_v1: "EUW" }, steps: [{ op: "tier.load" }] }],
  ["tier-storage-change-between-loads-changes-the-key", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "tier.store", key: "recRegion_v1", value: "KR" }, { op: "tier.load" }] }],
  ["tier-expand-toggle-and-key-change-collapses", { champs: MANY_CHAMPS(25), steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: { queue: "SR", champions: MANY(25) } }, { op: "tier.toggle" }, { op: "tier.search", value: "champ 0" }] }],
  ["tier-key-change-resets-the-expansion", { champs: MANY_CHAMPS(25), steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: { queue: "SR", champions: MANY(25) } }, { op: "tier.toggle" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "settle", call: 1, ok: { queue: "ARAM", champions: MANY(25) } }] }],
  // The tier list is one attempt of two halves: the meta (`loadMeta`) and the
  // fetch. Each attempt holds its own meta half, from the moment it starts.
  // The catalog is loaded when a case begins; `meta.locale` starts a load, and
  // the nth load (in start order) is answered by `meta.respond`.
  ["tier-meta-first-then-the-answer", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_OK(0), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }] }],
  ["tier-answer-first-stays-provisional-until-the-meta-is-in", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, { op: "tier.search", value: "ahri" }, META_OK(0)] }],
  ["tier-answer-first-then-the-meta-fails-drops-the-list", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_ERR(0)] }],
  ["tier-answer-first-then-a-failed-meta-is-not-cached", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_ERR(0), LOCALE("es_ES"), META_OK(1), { op: "tier.load" }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-meta-first-fails-then-the-answer-changes-nothing", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_ERR(0), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-meta-first-ok-then-the-fetch-fails", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_OK(0), { op: "settle", call: 0, err: "offline" }] }],
  ["tier-fetch-fails-first-then-the-meta-changes-nothing", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, { op: "settle", call: 0, err: "offline" }, META_OK(0)] }],
  ["tier-meta-failure-after-the-meta-half-was-met-is-not-this-attempts", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, LOCALE("de_DE"), META_ERR(0), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, { op: "tier.load" }] }],
  ["tier-later-meta-recovery-does-not-revive-a-failed-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_ERR(0), LOCALE("es_ES"), META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-load-after-a-failed-meta-fails-at-once", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-two-attempts-on-one-meta-chain-the-newer-one-decides", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, META_ERR(0), { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-cached-key-asks-for-no-meta", { ...CHAIN_BASE, steps: [{ op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, LOCALE("de_DE"), META_ERR(0), { op: "clock.advance", ms: 60000 }, { op: "tier.load" }] }],
  // A load that a newer one overtakes runs on and resolves, as success and
  // without content, only when its own answers are in. Until then the attempt
  // that joined it waits, whatever the newer load does.
  ["tier-overtaken-meta-meets-the-half-only-at-its-completion", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_OK(1), META_OK(0)] }],
  ["tier-overtaken-meta-resolves-even-when-it-fails", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_OK(1), META_ERR(0), { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }] }],
  ["tier-overtaken-meta-completing-first-meets-the-half-before-the-newer-load", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), META_OK(0), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_OK(1)] }],
  ["tier-overtaken-meta-that-never-answers-keeps-the-attempt-waiting", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }] }],
  ["tier-newer-meta-failure-is-not-the-overtaken-attempts", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), META_ERR(1), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_OK(0)] }],
  ["tier-failure-then-a-newer-load-finishing-first-still-fails-the-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_ERR(0), LOCALE("es_ES"), META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-two-attempts-on-an-overtaken-load-and-its-successor", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "settle", call: 1, ok: { ...TIER_LIST([157]), queue: "ARAM" } }, META_OK(1), META_ERR(0)] }],
  // The failure of the newest load locks new attempts for 60 s, counted from
  // the failure: inside the lock an attempt fails at once and starts nothing,
  // after it the attempt starts the load itself, binds to it and the load
  // runs on its own like any other.
  ["tier-retry-inside-the-lock-fails-at-once", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_ERR(0), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-lock-lasts-sixty-seconds-to-the-millisecond", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), { op: "tier.load" }, { op: "clock.advance", ms: 59999 }, { op: "tier.load", force: true }, { op: "clock.advance", ms: 1 }, { op: "tier.load", force: true }, META_OK(1), { op: "settle", call: 2, ok: TIER_LIST([157]) }] }],
  ["tier-attempt-after-the-lock-starts-the-load-and-joins-it", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, META_ERR(0), { op: "clock.advance", ms: 60000 }, { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }, META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-attempt-after-the-lock-is-met-when-its-load-fails-too", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), { op: "clock.advance", ms: 60000 }, { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_ERR(1)] }],
  ["tier-second-attempt-after-the-lock-joins-the-load-the-first-started", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), { op: "clock.advance", ms: 60000 }, { op: "tier.load" }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }, META_OK(1), { op: "settle", call: 1, ok: { ...TIER_LIST([157]), queue: "ARAM" } }] }],
  ["tier-failed-restart-starts-a-new-lock-from-its-own-failure", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), { op: "clock.advance", ms: 60000 }, { op: "tier.load" }, { op: "clock.advance", ms: 30000 }, META_ERR(1), { op: "clock.advance", ms: 59999 }, { op: "tier.load", force: true }, { op: "clock.advance", ms: 1 }, { op: "tier.load", force: true }] }],
  ["tier-lock-counts-from-the-failure-not-from-the-start", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "clock.advance", ms: 30000 }, META_ERR(0), { op: "clock.advance", ms: 59999 }, { op: "tier.load" }, { op: "clock.advance", ms: 1 }, { op: "tier.load", force: true }] }],
  ["tier-language-switch-ends-the-lock-of-the-load-before-it", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), { op: "tier.load" }, META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-failure-of-an-overtaken-load-starts-no-lock", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), LOCALE("es_ES"), META_OK(1), META_ERR(0), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  // The lock and the desired key belong to the language, not to the load that
  // ran last: A, B and back to A is judged by the key guards of `loadMeta`
  // (`_metaFailedKey`, `_metaDesiredKey`), not by the order the loads started.
  ["tier-back-to-a-locked-key-fails-at-once-with-the-other-load-held", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), LOCALE("de_DE"), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_OK(1)] }],
  ["tier-back-to-a-locked-key-starts-again-once-the-lock-is-over", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), { op: "clock.advance", ms: 59999 }, LOCALE("de_DE"), { op: "clock.advance", ms: 1 }, LOCALE("de_DE"), { op: "tier.load" }, META_OK(2), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }] }],
  ["tier-another-key-may-load-inside-the-lock-and-keeps-it-for-the-first", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), META_OK(1), LOCALE("de_DE")] }],
  ["tier-a-refused-ask-still-makes-its-key-the-desired-one", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), LOCALE("de_DE"), META_ERR(1), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "clock.advance", ms: 60000 }, { op: "tier.load", force: true }] }],
  ["tier-the-lock-is-one-slot-the-failure-of-another-key-replaces-it", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), META_ERR(1), LOCALE("de_DE"), { op: "tier.load" }, META_OK(2), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-a-success-of-another-key-ends-the-lock-of-the-failed-one", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), LOCALE("es_ES"), META_OK(1), LOCALE("de_DE"), { op: "tier.load" }, META_OK(2), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-repeated-key-original-load-failure-reaches-its-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_ERR(0), { op: "tier.queue", value: "ARAM" }, { op: "tier.queue", value: "SR" }, { op: "tier.load" }] }],
  ["tier-repeated-key-original-load-success-meets-its-attempt-while-the-newer-one-runs", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, LOCALE("es_ES"), LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_OK(0), META_ERR(2)] }],
  ["tier-repeated-key-the-load-of-the-other-key-is-overtaken-whatever-it-got", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), LOCALE("es_ES"), { op: "tier.queue", value: "ARAM" }, LOCALE("de_DE"), { op: "tier.load" }, { op: "settle", call: 0, ok: { ...TIER_LIST([157]), queue: "ARAM" } }, META_ERR(1), META_OK(2)] }],
  ["tier-repeated-key-attempt-after-the-original-failure-joins-the-running-load", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), LOCALE("es_ES"), LOCALE("de_DE"), META_ERR(0), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_OK(2)] }],
  ["tier-repeated-key-failure-of-the-newest-load-locks-until-the-original-one-succeeds", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), LOCALE("es_ES"), LOCALE("de_DE"), META_ERR(2), { op: "tier.load" }, META_OK(0), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-load-after-a-successful-restart-needs-no-meta", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), { op: "clock.advance", ms: 60000 }, { op: "tier.load" }, META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "clock.advance", ms: 600000 }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }] }],
  // The key is `${version}:${locale}`: when the manifest names a new patch, a
  // load of the old patch is overtaken even for the language asked for, and
  // its failure resolves the attempt that joined it (`this.version ===
  // version` guard); the new patch is neither met by the old catalog nor
  // refused by the lock of the old patch.
  ["tier-old-patch-failure-after-the-new-patch-loaded-resolves-its-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), LOCALE("es_ES"), LOCALE("de_DE"), META_OK(2), META_ERR(0), { op: "settle", call: 0, ok: TIER_LIST([103, 157]) }, META_OK(1), { op: "tier.queue", value: "ARAM" }, { op: "tier.queue", value: "SR" }, { op: "tier.load" }] }],
  ["tier-old-patch-success-after-the-new-patch-loaded-installs-nothing", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), PATCH("16.19.1"), LOCALE("es_ES"), LOCALE("de_DE"), META_OK(2), META_OK(0), META_OK(1), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-old-patch-failure-before-the-new-patch-answers-is-overtaken-by-the-other-language", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), LOCALE("es_ES"), META_OK(1), META_ERR(0), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-new-patch-reloads-the-meta-at-the-next-attempt", { ...CHAIN_BASE, steps: [PATCH("16.19.1"), { op: "tier.load" }, META_OK(0), { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "tier.queue", value: "ARAM" }, { op: "tier.load" }] }],
  ["tier-new-patch-load-that-fails-fails-its-attempt", { ...CHAIN_BASE, steps: [PATCH("16.19.1"), { op: "tier.load" }, META_ERR(0), { op: "settle", call: 0, ok: TIER_LIST([103]) }, { op: "tier.load", force: true }] }],
  ["tier-new-patch-is-not-refused-by-the-lock-of-the-old-one", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), META_ERR(0), PATCH("16.19.1"), LOCALE("de_DE"), { op: "tier.load" }, META_OK(1), { op: "settle", call: 0, ok: TIER_LIST([103]) }] }],
  ["tier-new-patch-lock-holds-for-the-new-key", { ...CHAIN_BASE, steps: [PATCH("16.19.1"), LOCALE("de_DE"), META_ERR(0), { op: "tier.load" }, { op: "clock.advance", ms: 60000 }, { op: "tier.load", force: true }, META_OK(1), { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  // `loadMeta` resolves `loadVersion()` before it builds the key: an attempt
  // for the language whose load of the old patch still runs is keyed with the
  // new patch, starts a load of its own instead of joining the old one, and
  // the old load's answer, success or failure, resolves without effect.
  ["tier-attempt-after-the-manifest-moved-does-not-join-the-old-patch-load", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), PATCH("16.19.1"), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_OK(0), META_OK(1)] }],
  ["tier-old-patch-failure-of-the-same-language-does-not-fail-the-new-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), PATCH("16.19.1"), { op: "tier.load" }, { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_ERR(0), META_OK(1)] }],
  ["tier-language-again-after-the-manifest-moved-loads-the-new-patch", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_OK(0), META_ERR(1), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-language-again-after-the-manifest-moved-new-patch-answers-first", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_OK(1), META_ERR(0), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  // While `loadVersion()` of the new attempt is on its way, `_metaDesiredKey`
  // is still the old key (ui/shared.js:484-487): the old load keeps its own
  // outcome. Its success installs the old patch's names (and meets the new
  // key's lock later), its failure fails the attempt that joined it.
  ["tier-old-patch-success-before-the-manifest-resolves-still-installs", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), HOLD, LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_OK(0), RELEASE, META_ERR(1), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  // Once `loadVersion()` resolved, `_metaDesiredKey` is the new key: an old
  // answer that arrives after the release and before the new catalog's
  // resolves without effect, success or failure.
  ["tier-old-patch-success-after-the-manifest-resolved-before-the-new-catalog-installs-nothing", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), HOLD, LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103]) }, RELEASE, META_OK(0), META_ERR(1), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-old-patch-failure-after-the-manifest-resolved-before-the-new-catalog-does-not-fail-its-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), HOLD, LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103]) }, RELEASE, META_ERR(0), META_OK(1), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["tier-old-patch-failure-before-the-manifest-resolves-fails-its-attempt", { ...CHAIN_BASE, steps: [LOCALE("de_DE"), { op: "tier.load" }, PATCH("16.19.1"), HOLD, LOCALE("de_DE"), { op: "settle", call: 0, ok: TIER_LIST([103]) }, META_ERR(0), RELEASE, META_OK(1), { op: "tier.load", force: true }, { op: "settle", call: 1, ok: TIER_LIST([157]) }] }],
  ["overview-follows-the-mode-queue", { ...CHAIN_BASE, mode: "aram", steps: [{ op: "tier.overview" }, { op: "settle", call: 0, ok: { queue: "ARAM", champions: [tierEntry(103, "S")] } }] }],
  ["overview-in-mayhem-keeps-the-queue-and-loads-nothing", { ...CHAIN_BASE, mode: "mayhem", steps: [{ op: "tier.overview" }] }],
  ["hub-refresh-ready", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "settle", call: 0, ok: { aram: [aug(1, "A", "S")], arena: [] } }] }],
  ["hub-refresh-partial-on-a-pool-error", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "settle", call: 0, ok: { aram: [aug(1, "A", "S")], arena: [], status: { aram: { error: null }, arena: { error: "down" } } } }] }],
  ["hub-refresh-empty", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "settle", call: 0, ok: { aram: [], arena: [] } }] }],
  ["hub-refresh-error-then-retry", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "settle", call: 0, err: "no pools" }, { op: "hub.refresh" }, { op: "settle", call: 1, ok: { aram: [aug(1, "A", "S")], arena: [] } }] }],
  ["hub-refresh-late-ok-is-discarded", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "hub.refresh" }, { op: "settle", call: 1, ok: { aram: [aug(2, "New", "S")], arena: [] } }, { op: "settle", call: 0, ok: { aram: [aug(1, "Old", "A")], arena: [] } }] }],
  ["hub-refresh-late-err-is-discarded", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "hub.refresh" }, { op: "settle", call: 1, ok: { aram: [aug(2, "New", "S")], arena: [] } }, { op: "settle", call: 0, err: "stale failure" }] }],
  ["hub-champion-ready", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "settle", call: 0, ok: { augments: [aug(5, "Champ Aug", "S")] } }] }],
  ["hub-champion-sends-slug-and-id", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 21, name: "Miss Fortune", slug: "MissFortune" } }] }],
  ["hub-champion-empty-augments-are-unavailable", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "settle", call: 0, ok: { augments: [] } }] }],
  ["hub-champion-404-is-unavailable", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "settle", call: 0, err: "blitz.gg: keine Mayhem-Daten für ahri (404)" }] }],
  ["hub-champion-no-cards-is-unavailable", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "settle", call: 0, err: "blitz.gg: keine Augment-Karten für ahri gefunden" }] }],
  ["hub-champion-other-error-is-an-error", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "settle", call: 0, err: "blitz.gg Mayhem: HTTP 500" }] }],
  ["hub-champion-late-answer-after-clear-is-discarded", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "hub.clear" }, { op: "settle", call: 0, ok: { augments: [aug(5, "Ghost", "S")] } }] }],
  ["hub-champion-late-error-after-clear-is-discarded", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "hub.clear" }, { op: "settle", call: 0, err: "late" }] }],
  ["hub-champion-late-answer-after-another-pick-is-discarded", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "hub.pick", champ: { id: 222, name: "Jinx", slug: "Jinx" } }, { op: "settle", call: 1, ok: { augments: [aug(6, "Jinx Aug", "A")] } }, { op: "settle", call: 0, ok: { augments: [aug(5, "Ahri Aug", "S")] } }] }],
  ["hub-champion-scope-survives-a-pool-refresh", { ...CHAIN_BASE, steps: [{ op: "hub.pick", champ: { id: 103, name: "Ahri", slug: "Ahri" } }, { op: "settle", call: 0, ok: { augments: [aug(5, "Champ Aug", "S")] } }, { op: "hub.refresh" }, { op: "settle", call: 1, ok: { aram: [aug(1, "Pool", "A")], arena: [] } }] }],
  ["hub-search-filters-the-active-scope", { ...CHAIN_BASE, steps: [{ op: "hub.refresh" }, { op: "settle", call: 0, ok: { aram: [aug(1, "Alpha", "S"), aug(2, "Beta", "A")], arena: [] } }, { op: "hub.search", value: "bet" }] }],
].map(([id, spec]) => ({ id: `chain-${id}`, fn: "Date.__champsModelOracle", args: ["chain", spec] }));

// Cases 1-6 are the pure binding tests; the envelope helper is the one of the
// Node test. Cases 7 and 8 are renderer tests of the Live tab; the request and
// sequence behavior they pin has its counterpart in the chain cases above.

const envelope = (extra = {}) => ({
  metadataSchema: 3, source: "blitz.gg", sourcePopulation: "champion-mode", mode: "mayhem",
  modeVariant: null, sourceVariant: null, championId: 103, scope: "champion-base-only", applicability: "base-only",
  sourcePatch: "16.20", sourceGeneratedAtUnixSeconds: 900, retrievedAtUnixSeconds: 1000, evaluatedAtUnixSeconds: 1000,
  ttlSeconds: 3600, sourceMaxAgeSeconds: 172800, dataVersion: "api-fixture-16.20",
  sourceUrl: "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=103",
  status: "available", scale: ["S", "A", "B", "C", "D"], augments: [{ id: 1038, name: "From Beginning To End", tier: "S" }], ...extra,
});
const ENTRY = { id: 1038, name: "From Beginning To End", tier: "S" };
const BASE = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/";
const sourceCase = (id, value, context, now, entry) => ({ id: `source-${id}`, fn: "Date.__champsModelOracle", args: ["source", { value, context, now, ...(entry === undefined ? {} : { entry }) }] });

const sourceCases = [
  // Node case 1: unknown and named live variants bind the champion-mode basis tiers.
  ...[null, "bravery", "custom"].map((variant) => sourceCase(`champion-basis-variant-${variant ?? "unknown"}`, envelope(), { championId: 103, mode: "MAYHEM", modeVariant: variant, queueId: 3270, gamePatch: "16.20.1" }, 1000, ENTRY)),
  // Node case 2: rejections.
  ...[{ championId: 222 }, { sourcePopulation: null }, { sourcePatch: "16.19" }, { sourcePatch: null }, { sourceVariant: "standard" }, { modeVariant: "standard" }, { metadataSchema: 2 }, { source: "op.gg" }, { mode: "arena" }]
    .map((override, i) => sourceCase(`rejects-${i}-${Object.keys(override)[0]}`, envelope(override), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 1000)),
  // Node case 3: the exact source URL binds mode, population and champion query.
  ...[BASE + "arena_champion?champion_id=103", BASE + "aram_mayhem_augments", BASE + "aram_mayhem_champion?champion_id=222", BASE + "aram_mayhem_champion?champion_id=103&extra=1"]
    .map((sourceUrl, i) => sourceCase(`url-binding-${i}`, envelope({ sourceUrl }), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 1000)),
  // Node case 4: freshness uses provider generation and retrieval.
  ...[[{ sourceGeneratedAtUnixSeconds: 1001 }, 1000], [{ retrievedAtUnixSeconds: 1001 }, 1000], [{ sourceGeneratedAtUnixSeconds: 0, sourceMaxAgeSeconds: 100 }, 1000],
    [{ evaluatedAtUnixSeconds: 4700 }, 4700], [{ ttlSeconds: 3601 }, 1000], [{ sourceMaxAgeSeconds: 172801 }, 1000]]
    .map(([override, now], i) => sourceCase(`freshness-${i}`, envelope(override), { championId: 103, mode: "mayhem" }, now)),
  // Node case 5: pick rate and tier id never replace provenance.
  sourceCase("extras-do-not-change-the-check", envelope({ tierId: 1, pickRate: 0.09594457988939763 }), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 1000, ENTRY),
  ...[{ sourcePopulation: null }, { sourcePatch: "16.19" }, { sourcePatch: null }, { championId: 222 }, { metadataSchema: 2 }, { source: "op.gg" }, { status: "stale" },
    { ttlSeconds: 0 }, { sourceGeneratedAtUnixSeconds: 1001 }, { dataVersion: "" }, { sourceUrl: null }]
    .map((override, i) => sourceCase(`extras-cannot-fill-${i}-${Object.keys(override)[0]}`, envelope({ tierId: 1, pickRate: 0.09594457988939763, ...override }), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 1000, ENTRY)),
  sourceCase("extras-expire-with-the-ttl", envelope({ tierId: 1, pickRate: 0.09594457988939763 }), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 4601, ENTRY),
  ...[{ id: 1038, tier: null, tierId: 1 }, { id: 1038, tierId: 2, pickRate: 0.5 }, { id: 1038, tier: "S+", tierId: 1 }]
    .map((entry, i) => sourceCase(`entry-without-a-valid-letter-${i}`, envelope({ tierId: 1, pickRate: 0.09594457988939763 }), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 1000, entry)),
  sourceCase("population-missing-stays-unrated", envelope({ tierId: 1, pickRate: 0.09594457988939763, sourcePopulation: null }), { championId: 103, mode: "mayhem", gamePatch: "16.20.1" }, 1000, ENTRY),
  // Node case 6: the mode fallback is explicit mode scope; unknown tiers stay unrated.
  ...(() => {
    const mode = envelope({ mode: "arena", sourcePopulation: "mode", scope: "mode", championId: null, sourceUrl: BASE + "arena_augments" });
    const context = { championId: 103, mode: "arena", queueId: 1740, modeVariant: null };
    return [
      sourceCase("mode-fallback-binds", mode, context, 1000, { id: 48, tier: "A" }),
      sourceCase("mode-fallback-rejects-the-champion-url", { ...mode, sourceUrl: envelope().sourceUrl }, context, 1000),
      ...[null, undefined, 6, "none", "E", "S+"].map((tier, i) => sourceCase(`mode-fallback-unknown-tier-${i}`, mode, context, 1000, { id: 48, tier })),
      sourceCase("mode-fallback-unjoined-entry", mode, context, 1000, { name: "Unjoined", tier: "S" }),
    ];
  })(),
  // Beyond the Node cases: shapes the JS accepts or refuses on its own terms.
  sourceCase("provider-field-wins-over-source", envelope({ provider: "blitz.gg", source: "op.gg" }), { championId: 103, mode: "mayhem" }, 1000, ENTRY),
  sourceCase("aram-mayhem-mode-spelling", envelope({ mode: "aram-mayhem" }), { championId: 103, mode: "MAYHEM" }, 1000, ENTRY),
  sourceCase("entry-provider-other-than-blitz", envelope(), { championId: 103, mode: "mayhem" }, 1000, { ...ENTRY, provider: "op.gg" }),
  sourceCase("entry-provider-blitz", envelope(), { championId: 103, mode: "mayhem" }, 1000, { ...ENTRY, provider: "blitz.gg" }),
  sourceCase("entry-id-zero", envelope(), { championId: 103, mode: "mayhem" }, 1000, { ...ENTRY, id: 0 }),
  sourceCase("scale-as-string", envelope({ scale: "S/A/B/C/D" }), { championId: 103, mode: "mayhem" }, 1000, ENTRY),
  sourceCase("scale-wrong-order", envelope({ scale: ["A", "S", "B", "C", "D"] }), { championId: 103, mode: "mayhem" }, 1000, ENTRY),
  sourceCase("applicability-other", envelope({ applicability: "all" }), { championId: 103, mode: "mayhem" }, 1000),
  sourceCase("live-patch-other-minor", envelope(), { championId: 103, mode: "mayhem", gamePatch: "16.19.3" }, 1000),
  sourceCase("live-patch-unparsable-is-a-mismatch", envelope(), { championId: 103, mode: "mayhem", gamePatch: "x" }, 1000),
  sourceCase("context-without-champion", envelope(), { mode: "mayhem" }, 1000),
  sourceCase("context-champion-zero", envelope({ championId: 0, sourceUrl: BASE + "aram_mayhem_champion?champion_id=0" }), { championId: 0, mode: "mayhem" }, 1000),
  sourceCase("scope-champion-alias", envelope({ scope: "champion" }), { championId: 103, mode: "mayhem" }, 1000, ENTRY),
  sourceCase("scope-unknown", envelope({ scope: "global" }), { championId: 103, mode: "mayhem" }, 1000),
  sourceCase("value-missing", null, { championId: 103, mode: "mayhem" }, 1000),
  sourceCase("context-missing", envelope(), null, 1000),
  sourceCase("now-not-finite", envelope(), { championId: 103, mode: "mayhem" }, null),
  sourceCase("fractional-timestamp", envelope({ retrievedAtUnixSeconds: 1000.5 }), { championId: 103, mode: "mayhem" }, 1001),
  sourceCase("negative-timestamp", envelope({ sourceGeneratedAtUnixSeconds: -1 }), { championId: 103, mode: "mayhem" }, 1000),
  sourceCase("ttl-exactly-expired", envelope(), { championId: 103, mode: "mayhem" }, 4600),
  sourceCase("ttl-last-second", envelope(), { championId: 103, mode: "mayhem" }, 4599),
  sourceCase("max-age-exactly-expired", envelope({ sourceGeneratedAtUnixSeconds: 0, retrievedAtUnixSeconds: 1000, sourceMaxAgeSeconds: 1000 }), { championId: 103, mode: "mayhem" }, 1000),
  sourceCase("status-stale", envelope({ status: "stale" }), { championId: 103, mode: "mayhem" }, 1000),
  sourceCase("data-version-missing", envelope({ dataVersion: undefined }), { championId: 103, mode: "mayhem" }, 1000),
];

const allCases = [...filterCases, ...byNameCases, ...quickCases, ...qpAllCases, ...realRosterCases, ...collationCases, ...tierRenderCases, ...hubRenderCases, ...diveCases, ...chainCases];

// The dispatcher only looks a pre-run result up. The key is the operation plus
// the serialized spec, exactly what the golden file records as `args`.
const keyOf = (op, spec) => `${op}:${JSON.stringify(spec)}`;
const results = new Map();
for (const caseDef of allCases) {
  try {
    results.set(keyOf(...caseDef.args), await runOp(...caseDef.args));
  } catch (error) {
    throw new Error(`oracle case ${caseDef.id}: ${error.message}`, { cause: error });
  }
}
for (const caseDef of sourceCases) results.set(keyOf(...caseDef.args), runSource(caseDef.args[1]));

FixedDate.__champsModelOracle = (op, spec) => results.get(keyOf(op, spec));

export default {
  module: "champs_model",
  scripts: [],
  cases: [...allCases, ...sourceCases],
};
