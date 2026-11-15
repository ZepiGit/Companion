// Golden cases for the `draft_board` module of companion-core: the draft
// board of the live tab (`#live-draft`) and the champ-select part of the
// topbar (`#champ-vs`, `#banner-matchup`, `#phase`) as the old ui/main.js
// drives them from the `champ-select`, `gameflow` and `live` events.
//
// main.js binds the whole DOM at load time, so it cannot run whole. Like
// cases/rec_model.mjs this module builds a jsdom window over the real
// ui/index.html markup, loads the real shared.js, dom.js, i18n.js and
// live-matchup.js, and evaluates the regions of main.js under test, cut out
// at their source markers: the banner, the gameflow and champ-select
// listeners with every draft renderer and the pick advisor, the match context
// with the live recommendation chain, the team analysis down to the lobby
// scout, and the whole `live` listener. A moved marker fails the import
// loudly. Only what the board reaches outside these regions (the live board
// cards, the build target, the champion selection, the tab switch) is
// replaced by recorders.
//
// The commands are held: every invoke waits until a step answers it by its
// index, and `LolData.loadMeta` / `LolData.load` of the live recommendation
// chain wait for their own steps, so every interleaving is scripted.
//
// Each step records:
//   board    the canonical lines of #live-draft (children of hidden elements
//            are left out: what a hidden block still holds is not on screen)
//   banner   the canonical lines of #champ, #champ-vs, #banner-matchup, #phase
//            as the page's own refreshes left them
//   context  activeMatchContext after the step
//   invokes  the commands issued by the step, with their arguments
//   writes   the storage writes of the step, without those of liveBoard
//   liveBoard  the writes a `live` step makes for the live board's build
//            target (LIVE_BOARD_KEYS)
//   logs, switched, selected   the recorders of log(), switchTab() and
//            selectChampion()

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
const NOW = 1700000000000;

function between(source, start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw new Error(`oracle slice markers moved: ${start} .. ${end}`);
  return source.slice(from, to);
}

const SLICES = {
  // bannerChamp, lastPhase, the second banner line, resolveBannerChampion,
  // refreshBannerChampion, refreshBannerMatchup, updateBanner.
  banner: between(MAIN, "// The champion banner shows the detected champion", "// The header shows the patch actually loaded"),
  // The gameflow and champ-select listeners, every draft board renderer and
  // the pick advisor.
  draft: between(MAIN, 'listen("gameflow", (e) => {', "// The skill panel in the match detail"),
  // recPos, the plan caches, lastEnemies, activeMatchContext, the live
  // recommendation chain, updateMatchContext, lastSyn, lastDraftIntel.
  state: between(MAIN, 'let recPos = "AUTO";', "// Rank filter (Ranked Solo/Duo), default Emerald+."),
  recDefaults: between(MAIN, "function recTier() {", "function trendsPositionFor("),
  ranks: between(MAIN, "const rankCrest = ", "const tierDD = createIconDropdown("),
  visibility: between(MAIN, "function recElementOn(elem) {", "// Preload champion meta."),
  // renderLiveComp, the trait comparison, the matchup card helpers, the
  // trinket, renderDraftIntelInto, the forecast, the level plan, the lobby
  // scout, loadDraftIntel and clearDraftIntel.
  comp: between(MAIN, "// Team-Comp-Block des Draft-Boards", "// Drag and drop: reorder live-tab cards"),
  lastChamp: between(MAIN, "function getLastChamp() {", "function getFavChamps() {"),
  // wasInGame and the whole `live` listener: the banner refresh, the board's
  // visibility, the match context of a running game and its end.
  live: between(MAIN, "let wasInGame = false;", "// Global key edges are read only by the backend."),
};

// The storage keys the `live` listener writes for the live board's build
// target (`LolData.clearSkips()` when a game starts, `LolData.setCurrentChamp`
// from the running game). They are recorded apart from the board's writes:
// the live board of the new app owns them, not the draft board.
const LIVE_BOARD_KEYS = new Set(["skips_v1", "currentChamp", "flexTarget_v1", "targetMode_v1"]);

const PAGE = INDEX_HTML.replace(/<script[\s\S]*?<\/script>/g, "");

// The champions the scenarios name, with the Data Dragon ids of the preview.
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
// One line per node, indented by depth: an element is `<name attr="value">`
// with its attributes in name order, a text node is its JSON string. The
// children of a hidden element (below the root) are left out, and so are the
// whitespace-only text nodes of the markup's indentation.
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
  // Adjacent text nodes are one text node.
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

async function makeWindow({ store = {}, lang = "en", recPos = "AUTO", catalog = true } = {}) {
  const dom = new JSDOM(PAGE, { runScripts: "outside-only", url: "https://tauri.localhost/" });
  const win = dom.window;
  const context = dom.getInternalVMContext();
  win.run = (code) => vm.runInContext(code, context);
  const storage = { ...store };
  if (lang !== "en") storage.uiLang_v1 = lang;
  const writes = [];
  win.__writes = writes;
  win.AppStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null),
    setItem: (key, value) => { storage[key] = String(value); writes.push({ key, value: String(value) }); },
    removeItem: (key) => { delete storage[key]; writes.push({ key, value: null }); },
  };
  win.matchMedia = () => ({ matches: false });
  win.structuredClone = (value) => win.JSON.parse(JSON.stringify(value));
  win.run(`Date.now = () => window.__now;`);
  win.__now = NOW;
  win.run(read("shared.js"));
  win.run(read("dom.js"));
  win.run(read("i18n.js"));
  win.run(read("live-matchup.js"));
  win.run(`
    var invokeLog = [];
    var pending = [];
    var logLines = [];
    var switched = [];
    var selected = [];
    var handlers = {};
    var liveVisible = true;
    var currentModeValue = "rift";
    function currentMode() { return currentModeValue; }
    function listen(name, fn) { handlers[name] = fn; }
    function invoke(command, args) {
      invokeLog.push({ command, args });
      return new Promise((resolve, reject) => pending.push({ command, args, resolve, reject }));
    }
    function log(line) { logLines.push(String(line)); }
    window.log = log;
    function switchTab(tab) { switched.push(tab); }
    function selectChampion(id, name) { selected.push({ id, name }); }
    function liveTabVisible() { return liveVisible; }
    function setDashboardCardRuntimeVisible() {}
    function renderLivePanel() {}
    // The live board cards, the build target and the overlay hint the live
    // listener also drives.
    function renderLiveMayhem() {}
    function renderLiveAugments() {}
    function renderBuild() {}
    function updateGoldTarget() {}
    function syncModeRadios() {}
    function applyOverlayHintBadge() {}
    var overlayHintShown = false;
    var hotkeyTargetActive = false;
    var ownedIds = [];
    var lastLive = null;
    var lastAugmentPicks = null;
    var lastObservedGameId = null;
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
  win.run(SLICES.comp);
  win.run(SLICES.live);
  // The live recommendation chain waits for the catalogs like the page does.
  win.run(`
    LolData.loadMeta = () => new Promise((resolve, reject) => metaWaits.push({ resolve, reject }));
    LolData.load = () => new Promise((resolve, reject) => itemWaits.push({ resolve, reject }));
  `);
  win.run(`recPos = ${JSON.stringify(recPos)};`);
  win.run("I18N.apply(); refreshBannerChampion();");
  writes.length = 0;
  return win;
}

// The champion and spell documents through the running loadMeta, plus the
// preview item table; the version is pinned.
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

// The statements of onI18nApply that touch the draft board and the banner.
function setLang(win, lang) {
  win.AppStorage.setItem("uiLang_v1", lang);
  win.run(`
    I18N.apply();
    renderLiveComp();
    renderDraftMatchups();
    if (lastDraftIntel) {
      renderTrinketWards(lastDraftPosition, lastDraftIntel.enemy);
      maybeRenderLevelPlan(liveRecSeq);
    }
    refreshBannerMatchup();
    refreshBannerChampion();
  `);
}

// The banner as the page's own refreshes left it.
function bannerLines(win) {
  return ["champ", "champ-vs", "banner-matchup", "phase"].flatMap((id) => lines(win.document.getElementById(id)));
}

async function runSteps(spec) {
  const win = await makeWindow(spec);
  const out = [];
  let invokeMark = 0;
  try {
    for (const [index, step] of spec.steps.entries()) {
      const label = `${index}:${step.op}`;
      win.__writes.length = 0;
      win.run("logLines.length = 0; switched.length = 0; selected.length = 0;");
      switch (step.op) {
        case "phase": win.run(`handlers.gameflow({ payload: ${JSON.stringify({ phase: step.phase })} })`); break;
        case "select": win.__payload = inWin(win, step.payload); win.run("handlers['champ-select']({ payload: window.__payload })"); break;
        case "live": win.__payload = inWin(win, step.payload); win.run("handlers.live({ payload: window.__payload })"); break;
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
        case "lang": setLang(win, step.lang); break;
        case "tick": win.__now = NOW + step.ms; win.run("draftTimerTick();"); break;
        case "visible": win.run(`liveVisible = ${JSON.stringify(step.on)};`); break;
        case "store": win.AppStorage.setItem(step.key, step.value); break;
        // A lane switch of the Champs page: the banner follows only at its
        // next refresh (the `browse` step, renderSynergies).
        case "pos": win.run(`recPos = ${JSON.stringify(step.pos)};`); break;
        case "browse":
          // The champions tab's last synergies and recommendation (lastSyn, lastRec).
          win.__browse = inWin(win, step);
          win.run("lastSyn = window.__browse.syn ?? null; lastRec = window.__browse.rec ?? null; refreshBannerMatchup();");
          break;
        case "click": {
          const row = win.document.querySelectorAll("#pick-advisor-list .pick-advisor-row")[step.row];
          if (!row) throw new Error(`step ${label}: no advisor row ${step.row}`);
          if (step.key) row.dispatchEvent(new win.KeyboardEvent("keydown", { key: step.key, bubbles: true, cancelable: true }));
          else row.click();
          break;
        }
        default: throw new Error(`unknown op ${step.op}`);
      }
      await flush();
      await flush();
      await flush();
      const invokes = plain(win.run("invokeLog")).slice(invokeMark).map((call) => ({ command: call.command, args: call.args }));
      invokeMark += invokes.length;
      const writes = plain(win.__writes);
      const liveBoard = step.op === "live" ? writes.filter((write) => LIVE_BOARD_KEYS.has(write.key)) : [];
      out.push({
        step: label,
        board: lines(win.document.getElementById("live-draft")),
        banner: bannerLines(win),
        // activeMatchContext after the step.
        context: plain(win.run("activeMatchContext")),
        invokes,
        writes: writes.filter((write) => !liveBoard.includes(write)),
        liveBoard,
        logs: plain(win.run("logLines")),
        switched: plain(win.run("switched")),
        selected: plain(win.run("selected")),
        waits: { meta: win.run("metaWaits.length"), items: win.run("itemWaits.length") },
      });
    }
  } finally {
    win.close();
  }
  return out;
}

// ---- fixtures --------------------------------------------------------------

// The champ-select snapshots of tools/preview/fixtures.js (championSelect).
function role(position) {
  return ({ TOP: "TOP", JUNGLE: "JUNGLE", MID: "MID", MIDDLE: "MID", ADC: "ADC", BOTTOM: "ADC", SUPPORT: "SUPPORT", UTILITY: "SUPPORT" })[String(position || "").toUpperCase()] || null;
}
function championSelect(championId, name, position, enemies, allies = [], extra = {}) {
  const mode = ["ARAM", "MAYHEM", "ARENA"].includes(position) ? position : "RIFT";
  const context = {
    RIFT: { gameMode: "CLASSIC", queueId: 420, mapId: 11 },
    ARAM: { gameMode: "ARAM", queueId: 450, mapId: 12 },
    MAYHEM: { gameMode: "KIWI", queueId: 2400, mapId: 12 },
    ARENA: { gameMode: "CHERRY", queueId: 1700, mapId: 30 },
  }[mode];
  const lane = mode === "RIFT" ? role(position) : null;
  return {
    championId, name, mode, ...context, role: lane, position: lane,
    enemies: enemies.map((enemy) => ({ championId: enemy.championId, name: enemy.name })),
    enemyPositions: enemies.map((enemy) => ({ championId: enemy.championId, name: enemy.name, position: mode === "RIFT" ? role(enemy.position) : null })),
    allies,
    ...extra,
  };
}
const AHRI = (extra) => championSelect(103, "Ahri", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }], [], extra);
const PREPICK = (extra) => championSelect(0, null, "middle", [
  { championId: 157, name: "Yasuo", position: "middle" },
  { championId: 51, name: "Caitlyn", position: "bottom" },
], [], extra);
const JINX = (extra) => championSelect(222, "Jinx", "bottom", [
  { championId: 51, name: "Caitlyn", position: "bottom" },
  { championId: 117, name: "Lulu", position: "utility" },
], [{ championId: 412, name: "Thresh", puuid: "preview-ally-thresh" }], extra);

// draftActivePayload of tools/preview/fixtures.js.
function draftActive(over = {}) {
  const roles = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];
  const ally = (cellId, o = {}) => ({ cellId, slot: cellId, championId: null, championPickIntent: null, championIdHovered: null,
    spell1Id: null, spell2Id: null, assignedPosition: roles[cellId], selectedPosition: null, name: null, isLocal: false, ...o });
  const enemy = (cellId, o = {}) => ({ cellId, slot: cellId - 5, championId: null, assignedPosition: roles[cellId - 5], selectedPosition: null, name: null, isLocal: false, ...o });
  return {
    seq: 7, active: true, myTeamCell: 2, benchEnabled: false,
    mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, role: "MID",
    timer: { phase: "BAN_PICK", isFinished: false, adjustedTimeLeftInPhase: 22000, timeInPhase: 5000 },
    championId: 103, name: "Ahri", position: "MID",
    enemies: [{ championId: 238, name: "Zed" }],
    enemyPositions: [{ championId: 238, name: "Zed", position: "MID" }],
    allies: [
      { championId: 86, name: "Garen", puuid: "preview-ally-garen" },
      { championId: 64, name: "Lee Sin", puuid: "preview-ally-leesin" },
      { championId: 103, name: "Ahri", puuid: "preview-own-puuid" },
      { championId: 222, name: "Jinx" },
    ],
    myTeam: [
      ally(0, { championId: 86, spell1Id: 4, spell2Id: 14, selectedPosition: "TOP", name: "TopLaner", puuid: "preview-ally-garen" }),
      ally(1, { championId: 64, spell1Id: 4, spell2Id: 11, selectedPosition: "JUNGLE", name: "JungleMain", puuid: "preview-ally-leesin" }),
      ally(2, { puuid: "preview-own-puuid", championId: 103, championPickIntent: 84, championIdHovered: 84, spell1Id: 4, spell2Id: 12, selectedPosition: "MID", name: "Zeptarus", isLocal: true }),
      ally(3, { championId: 222, spell1Id: 4, spell2Id: 7, selectedPosition: "ADC", name: "AdcPlayer" }),
      ally(4, { selectedPosition: "SUPPORT", name: "SupMain" }),
    ],
    theirTeam: [
      enemy(5, { championId: 157, selectedPosition: "TOP", name: "YasuoOpp" }),
      enemy(6, { name: "EnemyJungle" }),
      enemy(7, { championId: 238, selectedPosition: "MID", name: "ZedMain" }),
      enemy(8, { name: "EnemyBot" }),
      enemy(9, { name: "EnemySup" }),
    ],
    bans: { myTeamBans: [55], theirTeamBans: [412, 89] },
    actions: [
      { type: "pick", actorCellId: 2, championId: 103, completed: true, isInProgress: false, id: 41 },
      { type: "pick", actorCellId: 0, championId: 86, completed: true, isInProgress: false, id: 42 },
      { type: "pick", actorCellId: 1, championId: 64, completed: true, isInProgress: false, id: 43 },
      { type: "pick", actorCellId: 3, championId: 222, completed: true, isInProgress: false, id: 44 },
      { type: "pick", actorCellId: 5, championId: 157, completed: true, isInProgress: false, id: 45 },
      { type: "pick", actorCellId: 7, championId: 238, completed: true, isInProgress: false, id: 46 },
      { type: "pick", actorCellId: 8, championId: null, completed: false, isInProgress: true, id: 47 },
      { type: "ban", actorCellId: 4, championId: 55, completed: true, isInProgress: false, id: 48 },
    ],
    ...over,
  };
}
// draftEmptyPayload of tools/preview/fixtures.js.
function draftEmpty(over = {}) {
  const roles = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];
  const cell = (cellId, name) => ({ cellId, slot: cellId % 5, championId: null, championPickIntent: null, championIdHovered: null,
    spell1Id: null, spell2Id: null, assignedPosition: roles[cellId % 5], selectedPosition: null, name, isLocal: cellId === 2 });
  return {
    seq: 8, active: true, myTeamCell: 2, benchEnabled: false,
    mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, role: "MID",
    timer: { phase: "PLANNING", isFinished: false, adjustedTimeLeftInPhase: 15000, timeInPhase: 0 },
    championId: 0, name: null, position: "MID", enemies: [], enemyPositions: [], allies: [],
    myTeam: [0, 1, 2, 3, 4].map((i) => cell(i, ["TopLaner", "JungleMain", "Zeptarus", "AdcPlayer", "SupMain"][i])),
    theirTeam: [5, 6, 7, 8, 9].map((i) => cell(i, null)),
    bans: { myTeamBans: [], theirTeamBans: [] }, actions: [], ...over,
  };
}

// The answers of tools/preview/mock-bootstrap.js.
function intel(enemyIds, over = {}) {
  return {
    heuristic: true,
    ally: { engage: 1, frontline: 1, peel: 0, scaling: 2, burst: 1, physical: 3, magic: 0, hybrid: 0, known: 3, unknown: 0 },
    enemy: { engage: 1, frontline: 1, peel: 1, scaling: 1, burst: 1, physical: 2, magic: 1, hybrid: 0, known: 3, unknown: 0 },
    matchups: enemyIds.map((id) => {
      const early = id === 157 ? 1 : id === 51 ? -1 : 0;
      const late = id === 157 ? 0 : id === 51 ? -1 : 0;
      return { championId: id, name: null, verdict: early + late > 0 ? "FAVORED" : early + late < 0 ? "UNFAVORED" : "EVEN", early, late };
    }),
    warnings: ["comp.noAp"],
    ...over,
  };
}
function syn(position) {
  const row = (championId, winRate, games) => ({ championId, position, winRate, games });
  return {
    position, synergies: [],
    favored: [row(86, 0.552, 8420), row(64, 0.541, 7350), row(157, 0.536, 6280), row(15, 0.529, 5190)],
    counters: [row(55, 0.461, 9140), row(51, 0.468, 8060), row(40, 0.474, 6970), row(222, 0.481, 5880)],
    matchups: [row(55, 0.461, 9140), row(86, 0.552, 8420), row(51, 0.468, 8060), row(64, 0.541, 7350), row(40, 0.474, 6970),
      row(157, 0.536, 6280), row(222, 0.481, 5880), row(15, 0.529, 5190), row(117, 0.503, 4110)],
  };
}
function rec(championId, position, over = {}) {
  const queue = ["ARAM", "MAYHEM", "ARENA"].includes(position) ? position : "SR";
  return {
    provider: "Preview", championId,
    context: { championId, queue, position, region: "GLOBAL", tier: "emerald", patch: VERSION },
    position, patch: VERSION,
    runePages: [], spells: [],
    skills: { priority: ["Q", "W", "E"], order: ["Q", "W", "E", "Q", "Q", "R"], winRate: 0.52, games: 12500 },
    starter: [{ ids: [1052], winRate: 0.51, games: 9000 }],
    core: [{ ids: [6653, 3020, 3089], winRate: 0.54, games: 8000 }],
    boots: [], prism: [], late: [6653, 3089],
    ...over,
  };
}
const SUGGESTIONS = {
  suggestions: [
    { championId: 103, name: "Ahri", score: 0.61, ownWinRate: 0.6, ownGames: 20, ownWins: 12, metaWinRate: 0.55, heuristic: "FAVORED" },
    { championId: 222, name: "Jinx", score: 0.52, ownWinRate: 0.52, ownGames: 25, ownWins: 13, heuristic: "EVEN" },
    { championId: 40, name: "Janna", score: 0.44, ownGames: 2, ownWins: 1, heuristic: "UNFAVORED" },
  ],
  enemyKnown: true, poolSize: 12,
};
const THRESH_PROFILE = {
  ranked: { solo: { tier: "GOLD", division: "II", lp: 41, wins: 66, losses: 54 } },
  mastery: [{ championId: 412, level: 7, points: 312450 }],
};

// The steps that bring a picked Rift champion through the whole chain: the
// intel (invoke 0), the meta, the recommendation (invoke 1), the items and
// the synergies (invoke 2).
const ahriChain = (synPosition = "MID") => [
  { op: "answer", call: 0, ok: intel([157]) },
  { op: "meta", n: 0 },
  { op: "answer", call: 1, ok: rec(103, "MID") },
  { op: "items", n: 0 },
  { op: "answer", call: 2, ok: syn(synPosition) },
];
const CS = { op: "phase", phase: "ChampSelect" };

const scenarios = [
  // Board, waiting state, timer.
  ["draft-active", [CS, { op: "select", payload: draftActive() }, { op: "tick", ms: 5000 }, { op: "tick", ms: 13400 }, { op: "tick", ms: 30000 }]],
  ["draft-active-background-tab-does-not-tick", [CS, { op: "select", payload: draftActive() }, { op: "visible", on: false }, { op: "tick", ms: 9000 }, { op: "visible", on: true }, { op: "tick", ms: 9000 }]],
  ["draft-active-long-timer", [CS, { op: "select", payload: draftActive({ timer: { phase: "FINALIZATION", isFinished: false, adjustedTimeLeftInPhase: 75400 } }) }, { op: "tick", ms: 20000 }]],
  ["draft-timer-unknown-phase-and-finished", [CS,
    { op: "select", payload: draftActive({ seq: 1, timer: { phase: "GAME_STARTING", isFinished: false, adjustedTimeLeftInPhase: 3000 } }) },
    { op: "select", payload: draftActive({ seq: 2, timer: { phase: "BAN_PICK", isFinished: true, adjustedTimeLeftInPhase: 3000 } }) },
    { op: "select", payload: draftActive({ seq: 3, timer: { phase: "BAN_PICK", adjustedTimeLeftInPhase: "x" } }) },
  ]],
  ["draft-empty", [CS, { op: "select", payload: draftEmpty() }]],
  ["draft-empty-with-a-ban", [CS, { op: "select", payload: draftEmpty({ bans: { myTeamBans: [], theirTeamBans: [55, 0, "x"] } }) }]],
  ["draft-ended", [{ op: "phase", phase: "Lobby" }, { op: "select", payload: { seq: 9, active: false } }]],
  ["draft-hover-and-locking", [CS, { op: "select", payload: draftActive({
    myTeam: draftActive().myTeam.map((p) => p.isLocal ? { ...p, championId: 0, championPickIntent: 84, championIdHovered: 84 } : p),
    actions: [{ type: "pick", actorCellId: 2, championId: 84, completed: false, isInProgress: true, id: 41 }],
    championId: 0, name: null,
  }) }, { op: "select", payload: draftActive({
    seq: 8,
    myTeam: draftActive().myTeam.map((p) => p.isLocal ? { ...p, championId: 0, championPickIntent: 84, championIdHovered: 84 } : p),
    actions: [], championId: 0, name: null,
  }) }]],
  ["draft-unknown-champion-and-no-spells", [CS, { op: "select", payload: draftActive({
    myTeam: draftActive().myTeam.map((p) => p.isLocal ? { ...p, championId: 999, championPickIntent: 0, championIdHovered: 0, spell1Id: 0, spell2Id: null, assignedPosition: null, selectedPosition: "jungle" } : p),
    championId: 999, name: null,
  }) }]],
  // The seq rule.
  ["seq-drops-older-and-equal-snapshots", [CS,
    { op: "select", payload: draftActive({ seq: 5 }) },
    { op: "select", payload: draftEmpty({ seq: 4 }) },
    { op: "select", payload: draftEmpty({ seq: 5 }) },
    { op: "select", payload: draftEmpty({ seq: 6 }) },
  ]],
  ["seq-missing-is-always-applied", [CS,
    { op: "select", payload: draftActive({ seq: 5 }) },
    { op: "select", payload: { ...draftEmpty(), seq: undefined } },
    { op: "select", payload: draftActive({ seq: 4 }) },
  ]],
  // Phases.
  ["phase-gates-the-board", [
    { op: "select", payload: draftActive() },
    CS,
    { op: "live", payload: { inGame: true, champion: "Ahri", team: "ORDER", position: "MID", players: [] } },
    { op: "live", payload: { inGame: false } },
    { op: "phase", phase: "InProgress" },
    CS,
  ]],
  // The analysis of a picked champion: intel, live recommendation, synergies.
  ["ahri-rift-full-chain", [CS, { op: "select", payload: AHRI() }, ...ahriChain()]],
  ["ahri-language", [CS, { op: "select", payload: AHRI() }, ...ahriChain(), { op: "lang", lang: "de" }, { op: "lang", lang: "ko" }, { op: "lang", lang: "fr" }]],
  ["ahri-in-german-from-the-start", [CS, { op: "select", payload: AHRI() }, ...ahriChain()], { lang: "de" }],
  ["ahri-rank-and-region-feed-the-requests", [{ op: "store", key: "recTier_v1", value: "diamond" }, { op: "store", key: "recRegion_v1", value: "EUW" }, CS, { op: "select", payload: AHRI() }, ...ahriChain()]],
  ["ahri-the-synergies-arrive-before-the-intel", [CS, { op: "select", payload: AHRI() },
    { op: "meta", n: 0 }, { op: "answer", call: 1, ok: rec(103, "MID") }, { op: "items", n: 0 }, { op: "answer", call: 2, ok: syn("MID") },
    { op: "answer", call: 0, ok: intel([157]) }]],
  ["ahri-a-failed-intel-clears-the-analysis", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, err: "intel down" }]],
  ["ahri-an-empty-intel-shows-nothing", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: { heuristic: true, matchups: [], ally: { known: 0 }, enemy: { known: 0 }, warnings: [] } }]],
  ["ahri-unknown-champions-and-heavy-engage-and-burst", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: intel([157], {
    ally: { engage: 2, frontline: 0, peel: 1, scaling: 1, burst: 0, known: 2, unknown: 1 },
    enemy: { engage: 3, frontline: 2, peel: 0, scaling: 3, burst: 2, known: 4, unknown: 2 },
    warnings: ["comp.noAp", "", "comp.noFrontline", 7],
  }) }]],
  ["ahri-a-late-intel-of-the-previous-pick-is-dropped", [CS, { op: "select", payload: AHRI() },
    { op: "select", payload: championSelect(84, "Akali", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 0, ok: intel([157]) }, { op: "answer", call: 1, ok: intel([157], { warnings: ["comp.noAd"] }) }]],
  ["ahri-a-late-error-of-the-previous-intel-is-dropped", [CS, { op: "select", payload: AHRI() },
    { op: "select", payload: championSelect(84, "Akali", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 1, ok: intel([157], { warnings: ["comp.noAd"] }) }, { op: "answer", call: 0, err: "late failure" }]],
  ["live-rec-a-late-answer-of-the-previous-context-is-dropped", [CS, { op: "select", payload: AHRI() },
    { op: "meta", n: 0 },
    { op: "select", payload: championSelect(84, "Akali", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 1, ok: rec(103, "MID") },
    { op: "meta", n: 1 },
    { op: "answer", call: 3, ok: rec(84, "MID") }, { op: "items", n: 0 }]],
  ["live-rec-a-late-error-of-the-previous-context-is-dropped", [CS, { op: "select", payload: AHRI() },
    { op: "answer", call: 0, ok: intel([157]) }, { op: "meta", n: 0 },
    { op: "select", payload: AHRI({ position: "TOP", role: "TOP" }) },
    { op: "answer", call: 1, err: "provider down" }, { op: "meta", n: 1 }, { op: "answer", call: 3, ok: rec(103, "TOP") }, { op: "items", n: 0 },
    { op: "answer", call: 4, ok: syn("TOP") }, { op: "answer", call: 2, ok: intel([157]) }]],
  // A new session of the same pick: the late answers of the previous chain
  // match the champion and the lane, only the counter tells them apart.
  ["live-rec-the-previous-session-of-the-same-pick-is-dropped", [CS, { op: "select", payload: AHRI({ seq: 1, contextGeneration: 1 }) },
    { op: "answer", call: 0, ok: intel([157]) }, { op: "meta", n: 0 },
    { op: "select", payload: AHRI({ seq: 2, contextGeneration: 2 }) },
    { op: "answer", call: 1, ok: rec(103, "MID") }, { op: "meta", n: 1 },
    { op: "answer", call: 2, ok: rec(103, "MID") }, { op: "items", n: 0 },
    { op: "select", payload: AHRI({ seq: 3, contextGeneration: 3 }) }, { op: "meta", n: 1 }, { op: "items", n: 0 },
    { op: "answer", call: 3, ok: syn("MID") }, { op: "answer", call: 3, ok: syn("MID") }]],
  ["live-rec-a-late-synergy-answer-and-error-of-the-previous-session-are-dropped", [CS, { op: "select", payload: AHRI({ seq: 1, contextGeneration: 1 }) },
    { op: "answer", call: 0, ok: intel([157]) }, ...ahriChain().slice(1, 4),
    { op: "select", payload: AHRI({ seq: 2, contextGeneration: 2 }) },
    { op: "answer", call: 2, ok: syn("MID") }]],
  ["live-rec-a-late-synergy-error-of-the-previous-session-is-dropped", [CS, { op: "select", payload: AHRI({ seq: 1, contextGeneration: 1 }) },
    { op: "answer", call: 0, ok: intel([157]) }, ...ahriChain().slice(1, 4),
    { op: "select", payload: AHRI({ seq: 2, contextGeneration: 2 }) },
    { op: "answer", call: 2, err: "synergies 503" }, { op: "meta", n: 0, err: "late meta" }, { op: "items", n: 0, err: "late items" }]],
  ["live-rec-a-wrong-champion-answer-is-dropped", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: intel([157]) },
    { op: "meta", n: 0 }, { op: "answer", call: 1, ok: rec(84, "MID") }]],
  ["live-rec-an-unavailable-answer-and-a-failed-meta", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: intel([157]) },
    { op: "meta", n: 0 }, { op: "answer", call: 1, ok: { ...rec(103, "MID"), status: "unavailable" } },
    { op: "phase", phase: "Lobby" }, CS, { op: "select", payload: AHRI() }, { op: "meta", n: 1, err: "meta 503" }]],
  ["live-rec-without-a-skill-priority-there-is-no-plan", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: intel([157]) },
    { op: "meta", n: 0 }, { op: "answer", call: 1, ok: rec(103, "MID", { skills: { priority: [], order: ["Q"] } }) }, { op: "items", n: 0 },
    { op: "answer", call: 2, err: "synergies 429" }]],
  ["live-rec-an-unknown-champion-asks-nothing", [CS, { op: "select", payload: championSelect(999, "Nobody", "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 0, ok: intel([157]) }, { op: "meta", n: 0 }]],
  ["aram-has-no-lane-trinket-or-plan", [CS, { op: "select", payload: championSelect(103, "Ahri", "ARAM", [{ championId: 157, name: "Yasuo" }, { championId: 51, name: "Caitlyn" }]) },
    { op: "answer", call: 0, ok: intel([157, 51]) }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: rec(103, "ARAM") }, { op: "items", n: 0 }]],
  ["the-game-leaves-the-match-and-drops-the-chain", [CS, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: intel([157]) },
    { op: "meta", n: 0 }, { op: "phase", phase: "Lobby" }, { op: "answer", call: 1, ok: rec(103, "MID") }, CS]],
  ["a-blind-pick-takes-the-lane-of-the-recommendation", [CS, { op: "select", payload: championSelect(103, "Ahri", "", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 0, ok: intel([157]) }, { op: "meta", n: 0 }, { op: "answer", call: 1, ok: rec(103, "MID") }, { op: "items", n: 0 }, { op: "answer", call: 2, ok: syn("MID") }]],
  // The board and the analysis together.
  ["draft-active-full-analysis", [CS, { op: "select", payload: draftActive() },
    { op: "answer", call: 0, ok: intel([238]) }, { op: "answer", call: 1, ok: THRESH_PROFILE }, { op: "answer", call: 2, ok: null },
    { op: "answer", call: 3, ok: null },
    { op: "meta", n: 0 }, { op: "answer", call: 4, ok: rec(103, "MID") }, { op: "items", n: 0 },
    { op: "answer", call: 5, ok: { ...syn("MID"), matchups: [...syn("MID").matchups, { championId: 238, position: "MID", winRate: 0.47, games: 1200 }] } }]],
  ["the-same-analysis-inputs-ask-nothing-again", [CS, { op: "select", payload: AHRI({ seq: 1 }) }, { op: "select", payload: AHRI({ seq: 2, timer: { phase: "BAN_PICK", adjustedTimeLeftInPhase: 1000 } }) }]],
  // The pick advisor.
  ["prepick-advisor", [CS, { op: "select", payload: PREPICK() }, { op: "answer", call: 0, ok: SUGGESTIONS }, { op: "click", row: 0 }, { op: "click", row: 1, key: "Enter" }, { op: "click", row: 2, key: "x" }]],
  ["prepick-advisor-in-german-keeps-its-language", [CS, { op: "select", payload: PREPICK() }, { op: "lang", lang: "de" }, { op: "answer", call: 0, ok: SUGGESTIONS }, { op: "lang", lang: "en" }]],
  ["prepick-advisor-failure-hides-it", [CS, { op: "select", payload: PREPICK() }, { op: "answer", call: 0, err: "Kein eingeloggter Account bekannt" }]],
  ["prepick-advisor-empty-hides-it", [CS, { op: "select", payload: PREPICK() }, { op: "answer", call: 0, ok: { suggestions: [], enemyKnown: true, poolSize: 0 } }]],
  ["prepick-advisor-caps-at-five-and-scales-the-bar", [CS, { op: "select", payload: PREPICK() }, { op: "answer", call: 0, ok: { suggestions: [
    { championId: 103, score: 0.5, ownWinRate: 0.5, ownGames: 3, heuristic: "EVEN" },
    { championId: 222, score: "0.25", ownWinRate: null, ownGames: 10, heuristic: "UNKNOWN" },
    { championId: 999, name: "Mystery", score: 0, ownGames: null, metaWinRate: 0.4 },
    { championId: 40, score: 0.125 },
    { championId: 51, score: 0.3, heuristic: "FAVORED" },
    { championId: 117, score: 0.9, heuristic: "UNFAVORED" },
  ] } }]],
  ["prepick-advisor-a-late-answer-after-the-pick-is-dropped", [CS, { op: "select", payload: PREPICK() }, { op: "select", payload: AHRI() }, { op: "answer", call: 0, ok: SUGGESTIONS }, { op: "answer", call: 1, ok: intel([157]) }]],
  ["prepick-advisor-a-late-error-after-new-enemies-is-dropped", [CS, { op: "select", payload: PREPICK() },
    { op: "select", payload: championSelect(0, null, "middle", [{ championId: 157, name: "Yasuo", position: "middle" }]) },
    { op: "answer", call: 0, err: "late" }, { op: "answer", call: 1, ok: SUGGESTIONS }]],
  ["prepick-without-enemies-there-is-no-advisor", [CS, { op: "select", payload: championSelect(0, null, "middle", []) }]],
  // Bot lane and the lobby scout.
  ["jinx-bot-duo-and-scout", [CS, { op: "select", payload: JINX() },
    { op: "answer", call: 0, ok: intel([51, 117]) }, { op: "answer", call: 1, ok: THRESH_PROFILE },
    { op: "meta", n: 0 }, { op: "answer", call: 2, ok: rec(222, "ADC") }, { op: "items", n: 0 }, { op: "answer", call: 3, ok: syn("ADC") }]],
  ["scout-states", [CS, { op: "select", payload: championSelect(222, "Jinx", "bottom", [{ championId: 51, name: "Caitlyn", position: "bottom" }], [
    { championId: 412, name: "Thresh", puuid: "p-thresh" },
    { championId: 40, name: "Janna", puuid: "p-janna" },
    { championId: 999, name: "Mystery", puuid: "p-mystery" },
    { championId: 64, name: "Lee Sin", puuid: "p-lee" },
    { championId: 86, name: "Garen" },
    { championId: 0, puuid: "p-empty" },
  ]) },
    { op: "answer", call: 3, ok: { ranked: { solo: { tier: "DIAMOND", division: null, wins: 0, losses: 0 } }, mastery: [{ championId: 999, level: 0 }] } },
    { op: "answer", call: 1, ok: THRESH_PROFILE },
    { op: "answer", call: 2, ok: null },
    { op: "answer", call: 4, err: "lcu 500" },
    { op: "answer", call: 5, ok: { ranked: {}, mastery: [] } },
    { op: "lang", lang: "de" },
  ]],
  ["scout-a-late-answer-of-the-previous-lobby-is-dropped", [CS, { op: "select", payload: JINX() },
    { op: "select", payload: JINX({ allies: [{ championId: 40, name: "Janna", puuid: "p-janna" }] }) },
    { op: "answer", call: 1, ok: THRESH_PROFILE }, { op: "answer", call: 3, ok: THRESH_PROFILE }]],
  ["scout-a-late-error-after-the-pick-is-withdrawn-is-dropped", [CS, { op: "select", payload: JINX() },
    { op: "select", payload: JINX({ championId: 0, name: null }) },
    { op: "answer", call: 1, err: "late" }]],
  // The topbar.
  ["banner-in-champ-select-with-a-browse-lane", [CS, { op: "select", payload: AHRI() }, { op: "pos", pos: "MID" }, { op: "lang", lang: "de" }]],
  ["banner-a-lane-switch-shows-with-the-next-synergies", [CS, { op: "select", payload: championSelect(86, "Garen", "top", [{ championId: 157, name: "Yasuo", position: "top" }]) },
    { op: "pos", pos: "TOP" }, { op: "browse", syn: syn("TOP"), rec: { position: "TOP" } }, { op: "pos", pos: "AUTO" }, { op: "browse", syn: null, rec: null }]],
  // The gameflow listener refreshes the banner before it drops the match: the
  // lane stays in the second line until the next refresh.
  ["banner-the-lane-stays-after-the-match-until-the-next-refresh", [CS, { op: "select", payload: AHRI() }, { op: "phase", phase: "Lobby" },
    { op: "browse", syn: null, rec: null }, { op: "lang", lang: "en" }, CS]],
  ["banner-a-live-end-keeps-the-in-game-line-until-the-next-refresh", [
    { op: "live", payload: { inGame: true, champion: "Ahri", team: "ORDER", position: "MID", gameTime: 75, players: [{ champion: "Zed", team: "CHAOS", position: "MID" }] } },
    { op: "live", payload: { inGame: false } }, { op: "phase", phase: "Lobby" }]],
  ["banner-in-champ-select-without-a-lane-shows-the-chips", [CS, { op: "select", payload: JINX() },
    { op: "browse", syn: syn("ADC"), rec: { position: "ADC" } }, { op: "pos", pos: "ADC" }, { op: "browse", syn: syn("ADC"), rec: { position: "ADC" } }]],
  ["banner-in-game", [{ op: "live", payload: { inGame: true, champion: "Jinx", team: "ORDER", position: "ADC", players: [
    { champion: "Jinx", team: "ORDER", position: "ADC" }, { champion: "Thresh", team: "ORDER", position: "SUPPORT" },
    { champion: "Caitlyn", team: "CHAOS", position: "ADC" }, { champion: "Lulu", team: "CHAOS", position: "SUPPORT" },
    { champion: "Zed", team: "CHAOS", position: "MID" },
  ] } }, { op: "browse", syn: syn("ADC"), rec: { position: "ADC" } }, { op: "live", payload: { inGame: true, champion: "Ahri", team: "ORDER", position: "", players: [
    { champion: "Ahri", team: "ORDER" }, { champion: "Zed", team: "CHAOS" }, { champion: "Nobody", team: "CHAOS" },
  ] } }, { op: "live", payload: { inGame: true, champion: "Ahri", team: "ORDER", position: "MID", players: [
    { champion: "Zed", team: "CHAOS", position: "MID" },
  ] } }]],
];

const cases = scenarios.map(([id, steps, options = {}]) => ({ id, fn: "Date.__draftBoardOracle", args: [{ ...options, steps }] }));
for (const caseDef of cases) caseDef.args = JSON.parse(JSON.stringify(caseDef.args));

const results = new Map();
for (const caseDef of cases) {
  try {
    results.set(caseDef.id, plain(await runSteps(caseDef.args[0])));
  } catch (error) {
    throw new Error(`oracle case ${caseDef.id}: ${error.message}`, { cause: error });
  }
}
const byArgs = new Map(cases.map((caseDef) => [JSON.stringify(caseDef.args[0]), results.get(caseDef.id)]));
FixedDate.__draftBoardOracle = (spec) => byArgs.get(JSON.stringify(spec));

export default {
  module: "draft_board",
  scripts: [],
  cases,
};
