// Golden cases for the `overlay_next_buy` module of companion-core: the
// next-buy panel (`#panel`) of ui/overlay.js, the build hotkeys of
// ui/main.js and the readers they use in ui/shared.js and ui/i18n.js.
//
// The panel is DOM work, so the real source runs against a small fake DOM:
// the bridge slices `updateRowContent`, `row` and `render` out of
// ui/overlay.js and evaluates them in a private context that also holds the
// real shared.js and i18n.js. The recorded value is what those functions
// leave in the fake `#panel` (hidden flag, one entry per row). The hotkey
// handler of ui/main.js and `setManualTarget` are sliced and run the same way,
// with the dashboard calls stubbed; the recorded value is the storage writes
// in order. The `itemStatus` op runs the real `LolData.load` against a stubbed
// network and records the status the item table gets from the optional
// evidence and when the next check is due. The `itemLoad` op runs a script of
// loads, clock moves and network changes against the same `LolData.load` and
// records, after every step, the status, the patches, and when a live tick of
// the overlay asks again: the retry condition is cut out of ui/overlay.js
// itself. Nothing in the bridge computes a result of its own.
//
// Case shape follows cases/build.mjs: every case calls one host bridge
// attached to the shared FixedDate class, fn "Date.__nextBuyOracle", args
// [op, spec]. `spec`:
//
//   store      key -> raw string, as AppStorage keeps it
//   lives      the `live` payloads handed to render() one after the other
//              (the in-place update path of a second tick); the last one is
//              recorded
//   itemEdits  edits on LolData.items after normalization, { path, set } |
//              { path, delete: true }, dotted paths (cases/items.mjs)
//   champs     { championId: slug } for LolData.champs (default: unset)
//   live       hotkey cases: the payload of the running game
//   key        hotkey cases: the key of the global-key edge
//   plugin, catalog
//              itemStatus cases: what the evidence feeds answer, "full",
//              "missing" (404), "empty" (200, no rows) or "thin" (one row)
//   network, steps
//              itemLoad cases: the network the loads meet (`versions` the
//              manifest list or an HTTP status for versions.json, `items`
//              "<patch>" or "<patch>:<locale>" -> an answer for item.json,
//              `evidence` "<major.minor>" -> { plugin, catalog } answers; an
//              answer is "ok"/"full", "missing" (404), "empty", "thin", an
//              HTTP status, or { status, retryAfter } in seconds; `removed`
//              "<patch>" -> the ids its item.json lacks; `held`
//              ["<patch>:<locale>" or "versions"] item.json or versions.json
//              answers that wait for their release) and the steps: "load"
//              (`LolData.load()`), "start" (`LolData.load()` without waiting
//              for it), "release" (the held answers of `key`), "advance"
//              (ms), "network" (merged into the network, `held` added),
//              "locale" (stores locale_v1)
//   probe      itemLoad cases: an id whose row and shop verdict every step
//              records as well
//   countLoads itemLoad cases: every step records how many item loads are on
//              their way (`_itemLoads.size`)
//
// The item table is the preview catalog the Playwright overlay specs use
// (ui/tests/fixtures/items-preview-16.18.1.json), normalized by the real
// normalizeItemData.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const V = "16.18.1";
const FIXTURE = JSON.parse(read("tests/fixtures/items-preview-16.18.1.json"));

const SHARED = read("shared.js");
const I18N_SOURCE = read("i18n.js");
const OVERLAY = read("overlay.js");
const MAIN = read("main.js");

function between(source, from, to, label) {
  const start = source.indexOf(from);
  const end = source.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`oracle: ${label} moved in its source file`);
  return source.slice(start, end);
}

// updateRowContent, row and render, with the two state variables between them.
const RENDER_SOURCE = between(
  OVERLAY,
  "function updateRowContent(",
  "// Objective and death timers",
  "the next-buy render",
);
const HOTKEY_SOURCE = between(
  MAIN,
  'listen("global-key", (e) => {\n  const { key, down } = e.payload || {};\n  if (!down',
  "\n});\n",
  "the build hotkey handler",
) + "\n});\n";
const SET_MANUAL_TARGET_SOURCE = between(
  MAIN,
  'function setManualTarget(id, source = "click") {',
  "function syncModeRadios()",
  "setManualTarget",
);
// The live-tick retry condition of the overlay: `needsEvidence` and
// `nextAttempt`, the two declarations before the `if` that asks again.
const TICK_SOURCE = between(
  OVERLAY,
  "const needsEvidence = !LolData.items",
  "if (lastLive?.inGame && needsEvidence",
  "the live-tick retry condition",
);

// Just enough DOM for the panel code: elements with a class list, children,
// text and a style bag. The code only ever touches these members.
function makeElement(tag) {
  const element = {
    tagName: tag,
    className: "",
    hidden: false,
    textContent: "",
    style: {},
    children: [],
    get firstChild() {
      return this.children[0] ?? null;
    },
    set innerHTML(value) {
      if (value !== "") throw new Error("oracle DOM: innerHTML only clears");
      this.children.length = 0;
    },
    append(...nodes) {
      this.children.push(...nodes);
    },
    appendChild(node) {
      this.children.push(node);
      return node;
    },
    addEventListener() {},
    replaceWith() {},
    classList: {
      toggle(name, on) {
        const tokens = element.className.split(/\s+/).filter(Boolean);
        const has = tokens.includes(name);
        if (on && !has) tokens.push(name);
        if (!on && has) tokens.splice(tokens.indexOf(name), 1);
        element.className = tokens.join(" ");
      },
    },
    querySelector(selector) {
      const wanted = selector.replace(/^\./, "");
      for (const child of this.children) {
        if (child.className.split(/\s+/).includes(wanted)) return child;
        const inner = child.querySelector?.(selector);
        if (inner) return inner;
      }
      return null;
    },
  };
  return element;
}

function applyEdits(root, edits) {
  for (const edit of edits ?? []) {
    const keys = edit.path.split(".");
    const last = keys.pop();
    let node = root;
    for (const key of keys) node = node[key];
    if ("set" in edit) node[last] = structuredClone(edit.set);
    else if (edit.delete) delete node[last];
    else throw new Error(`unknown edit ${JSON.stringify(edit)}`);
  }
}

// A fresh context per case: real shared.js and i18n.js, the preview catalog
// installed, the store seeded. The write log keeps the order of setItem calls.
function contextFor(spec) {
  const store = { ...(spec.store ?? {}) };
  const writes = [];
  const sandbox = {
    AppStorage: {
      getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
      // ui/storage.js:213 — writing the value that is already visible is a
      // no-op, so no write goes out for it.
      setItem: (key, value) => {
        if (store[key] === String(value)) return;
        store[key] = String(value);
        writes.push([key, String(value)]);
      },
      removeItem: (key) => {
        if (!Object.prototype.hasOwnProperty.call(store, key)) return;
        delete store[key];
        writes.push([key, null]);
      },
    },
    navigator: { language: "en_US" },
    fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
    setTimeout: () => 0,
    clearTimeout: () => {},
    console,
    Date: FixedDate,
    document: { createElement: makeElement },
    URL,
    __makeElement: makeElement,
  };
  vm.createContext(sandbox);
  vm.runInContext(SHARED, sandbox, { filename: "ui/shared.js" });
  vm.runInContext(I18N_SOURCE, sandbox, { filename: "ui/i18n.js" });
  sandbox.__fixture = structuredClone(FIXTURE);
  sandbox.__champs = spec.champs
    ? Object.fromEntries(Object.entries(spec.champs).map(([id, slug]) => [id, { slug, name: slug }]))
    : null;
  vm.runInContext(
    `{
      const next = LolData.normalizeItemData(__fixture.dataDragon, __fixture.evidence, "${V}", "en_US");
      LolData.items = next.items;
      LolData.nameIndex = next.nameIndex;
      LolData.version = "${V}";
      LolData.itemVersion = "${V}";
      LolData.champs = __champs;
    }`,
    sandbox,
  );
  sandbox.__edits = spec.itemEdits ?? [];
  sandbox.__applyEdits = applyEdits;
  vm.runInContext("__applyEdits(LolData.items, __edits)", sandbox);
  return { sandbox, store, writes };
}

// What a row of the fake panel shows, in the terms the Rust model uses.
function projectRow(div) {
  const tokens = div.className.split(/\s+/);
  if (div.children.length === 0) return { note: div.textContent };
  const [first] = div.children;
  const fill = div.querySelector(".fill");
  return {
    comp: tokens.includes("comp"),
    iconMode: tokens.includes("icon-mode"),
    ready: tokens.includes("ready"),
    first: first.tagName === "img" ? { icon: first.src, name: first.alt } : { name: first.textContent },
    percent: parseInt(fill.style.width, 10),
    gold: div.querySelector(".gold").textContent,
  };
}

function renderOp(spec) {
  const { sandbox } = contextFor(spec);
  vm.runInContext(
    `let moving = false;
     const overlaysAllowed = () => true;
     const panel = __makeElement("div");
     panel.hidden = true;
     ${RENDER_SOURCE}`,
    sandbox,
    { filename: "ui/overlay.js" },
  );
  for (const live of spec.lives) {
    sandbox.__live = structuredClone(live);
    vm.runInContext("render(__live)", sandbox);
  }
  return vm.runInContext(
    "({ hidden: panel.hidden, rows: panel.children.map(__projectRow) })",
    Object.assign(sandbox, { __projectRow: projectRow }),
  );
}

function hotkeyOp(spec) {
  const { sandbox, store, writes } = contextFor(spec);
  const logged = [];
  const toasts = [];
  sandbox.__live = structuredClone(spec.live);
  sandbox.__log = (message) => logged.push(message);
  sandbox.__toast = (key) => toasts.push(key);
  sandbox.__handlers = {};
  vm.runInContext(
    `const listen = (name, handler) => { __handlers[name] = handler; };
     let wasInGame = __live.inGame === true;
     const $ = () => ({ textContent: __live.champion });
     // updateMatchContext of main.js:1493, the part the handler reads. Every
     // case carries a championId; the champId(name) fallback needs the
     // champion names, which the overlay does not load.
     const activeMatchContext = {
       ...LolData.normalizeContext({ ...__live, championId: Number(__live.championId) || LolData.champId(__live.champion) || null }),
       assetVersion: LolData.itemVersion || LolData.version,
     };
     const buildsDataContext = () => ({});
     let ownedIds = __live.items || [];
     const log = __log;
     const showDashboardToast = __toast;
     const syncModeRadios = () => {};
     const renderBuild = () => {};
     const updateGoldTarget = () => {};
     let lastGold = 0;
     let hotkeyTargetActive = false;
     ${SET_MANUAL_TARGET_SOURCE}
     ${HOTKEY_SOURCE}`,
    sandbox,
    { filename: "ui/main.js" },
  );
  sandbox.__handlers["global-key"]({ payload: { key: spec.key, down: spec.down ?? true } });
  return { writes, logged, toasts, flexTarget: store.flexTarget_v1 ?? null, targetMode: store.targetMode_v1 ?? null };
}

// What the optional CommunityDragon evidence answers: the fixture's rows, a
// 404, or a 200 whose body is no usable evidence.
function evidenceAnswer(kind, full, thin) {
  if (kind === "full") return full;
  if (kind === "missing") return undefined;
  if (kind === "empty") return Array.isArray(full) ? [] : {};
  if (kind === "thin") return thin;
  throw new Error(`unknown evidence kind ${kind}`);
}

// The real LolData.load against a stubbed network: the status the item table
// gets from the evidence it found (ui/shared.js:379-380), and when the next
// check is due. Date is pinned, so the due time is an exact offset.
async function itemStatusOp(spec) {
  const evidence = FIXTURE.evidence;
  const answers = new Map([
    ["https://ddragon.leagueoflegends.com/api/versions.json", [V]],
    [`https://ddragon.leagueoflegends.com/cdn/${V}/data/en_US/item.json`, FIXTURE.dataDragon],
    [evidence.urls[0], evidenceAnswer(spec.plugin, evidence.plugin, [{ id: 1001, iconPath: "" }])],
    [evidence.urls[1], evidenceAnswer(spec.catalog, evidence.catalog, { "Items/1001": { itemID: 1001, __type: "Other" } })],
  ]);
  const sandbox = {
    AppStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    navigator: { language: "en_US" },
    fetch: async (url) => {
      const body = answers.get(url);
      if (body === undefined) return { ok: false, status: 404, headers: { get: () => null } };
      return { ok: true, status: 200, json: async () => structuredClone(body) };
    },
    setTimeout: () => 0,
    clearTimeout: () => {},
    console,
    Date: FixedDate,
  };
  vm.createContext(sandbox);
  vm.runInContext(SHARED, sandbox, { filename: "ui/shared.js" });
  await vm.runInContext("LolData.load()", sandbox);
  // The retry condition of ui/overlay.js:753, without its clock terms.
  return vm.runInContext(
    `({
      state: LolData.itemStatus.state,
      evidenceComplete: LolData.itemStatus.evidenceComplete,
      needsEvidence: !LolData.items || ["partial", "unavailable", "stale"].includes(LolData.itemStatus?.state),
      nextCheckAfterMs: LolData._itemNextCheck - Date.now(),
    })`,
    sandbox,
  );
}

const DD = "https://ddragon.leagueoflegends.com";
const CD = "https://raw.communitydragon.org";
const PLUGIN_PATH = "/plugins/rcp-be-lol-game-data/global/default/v1/items.json";
const CATALOG_PATH = "/game/items.cdtb.bin.json";

// The response a stubbed answer stands for. `body` is what "ok"/"full" serves.
function responseOf(answer, body, thin) {
  const spec = typeof answer === "object" && answer !== null ? answer : { kind: answer };
  const status = typeof spec.kind === "number" ? spec.kind : spec.status;
  if (status !== undefined) {
    const retryAfter = spec.retryAfter === undefined ? null : String(spec.retryAfter);
    return { ok: false, status, headers: { get: (name) => (name === "Retry-After" ? retryAfter : null) } };
  }
  const kind = spec.kind ?? "ok";
  if (kind === "missing") return { ok: false, status: 404, headers: { get: () => null } };
  let value;
  if (kind === "ok" || kind === "full") value = body;
  else if (kind === "empty") value = Array.isArray(body) ? [] : {};
  else if (kind === "thin") value = thin;
  else throw new Error(`unknown answer ${JSON.stringify(answer)}`);
  return { ok: true, status: 200, json: async () => structuredClone(value) };
}

// What a URL of the stubbed network answers, and a short label for the log of
// what a step fetched.
function routeOf(network, url) {
  if (url === `${DD}/api/versions.json`) {
    const versions = network.versions;
    return { label: "versions", response: Array.isArray(versions) ? responseOf("ok", versions) : responseOf(versions) };
  }
  let match = /^https:\/\/ddragon\.leagueoflegends\.com\/cdn\/([^/]+)\/data\/([^/]+)\/item\.json$/.exec(url);
  if (match) {
    const [, patch, locale] = match;
    const listed = Array.isArray(network.versions) && network.versions.includes(patch);
    const answer = network.items?.[`${patch}:${locale}`] ?? network.items?.[patch] ?? (listed ? "ok" : "missing");
    const data = { ...FIXTURE.dataDragon.data };
    for (const id of network.removed?.[patch] ?? []) delete data[id];
    return { label: `item ${patch} ${locale}`, response: responseOf(answer, { ...FIXTURE.dataDragon, version: patch, data }) };
  }
  match = /^https:\/\/raw\.communitydragon\.org\/([^/]+)(\/.*)$/.exec(url);
  if (match) {
    const [, patch, path] = match;
    const part = path === PLUGIN_PATH ? "plugin" : path === CATALOG_PATH ? "catalog" : null;
    if (!part) throw new Error(`unrouted ${url}`);
    const answer = network.evidence?.[patch]?.[part] ?? "full";
    const thin = part === "plugin" ? [{ id: 1001, iconPath: "" }] : { "Items/1001": { itemID: 1001, __type: "Other" } };
    return { label: `${part} ${patch}`, response: responseOf(answer, FIXTURE.evidence[part], thin) };
  }
  throw new Error(`unrouted ${url}`);
}

// The real LolData.load over a script: every `load` step runs it to its end
// against the network of that moment, `advance` moves Date.now(). After every
// step the record holds what the overlay reads: the status, the two patches,
// the table's locale, whether a live tick needs evidence and how long from now
// until it asks again (the overlay's own condition, without its once-a-minute
// throttle `nextItemCheck`), and the URLs the step fetched.
async function itemLoadOp(spec) {
  const network = structuredClone(spec.network);
  const heldFetches = {};
  let now = 1700000000000;
  let fetched = [];
  const MovingDate = class extends FixedDate {
    static now() {
      return now;
    }
  };
  const store = {};
  const sandbox = {
    AppStorage: {
      getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
      setItem: (key, value) => { store[key] = String(value); },
      removeItem: (key) => { delete store[key]; },
    },
    navigator: { language: "en_US" },
    fetch: async (url) => {
      const route = routeOf(network, url);
      fetched.push(route.label);
      // An item.json of a held "<patch>:<locale>", and versions.json while
      // "versions" is held, wait for their release.
      const held = /\/cdn\/([^/]+)\/data\/([^/]+)\/item\.json$/.exec(url);
      const key = url === `${DD}/api/versions.json` ? "versions" : held && `${held[1]}:${held[2]}`;
      if (key && (network.held ?? []).includes(key)) {
        return new Promise((resolve) => (heldFetches[key] ||= []).push(() => resolve(route.response)));
      }
      return route.response;
    },
    // The retry waits of fetchJson pass at once; the clock stands still.
    setTimeout: (fn) => { Promise.resolve().then(fn); return 0; },
    clearTimeout: () => {},
    AbortController: undefined,
    console,
    Date: MovingDate,
  };
  vm.createContext(sandbox);
  vm.runInContext(SHARED, sandbox, { filename: "ui/shared.js" });
  vm.runInContext(`function __tick() { ${TICK_SOURCE} return { needsEvidence, nextAttempt }; }`, sandbox, { filename: "ui/overlay.js" });
  const out = [];
  const flush = async () => {
    for (let round = 0; round < 50; round += 1) await new Promise((resolve) => setImmediate(resolve));
  };
  for (const [index, step] of spec.steps.entries()) {
    fetched = [];
    if (step.op === "load") await vm.runInContext("LolData.load()", sandbox);
    else if (step.op === "start") {
      vm.runInContext("LolData.load()", sandbox);
      await flush();
    } else if (step.op === "release") {
      network.held = (network.held ?? []).filter((key) => key !== step.key);
      for (const resolve of heldFetches[step.key] ?? []) resolve();
      delete heldFetches[step.key];
      await flush();
    }
    else if (step.op === "advance") now += step.ms;
    else if (step.op === "network") {
      if ("versions" in step) network.versions = step.versions;
      network.held = [...(network.held ?? []), ...(step.held ?? [])];
      network.items = { ...(network.items ?? {}), ...(step.items ?? {}) };
      network.evidence = { ...(network.evidence ?? {}), ...(step.evidence ?? {}) };
    } else if (step.op === "locale") store.locale_v1 = step.value;
    else throw new Error(`unknown item load step ${step.op}`);
    const tick = vm.runInContext("__tick()", sandbox);
    out.push(vm.runInContext(
      `({
        step: ${JSON.stringify(`${index}:${step.op}`)},
        state: LolData.itemStatus?.state ?? null,
        itemVersion: LolData.itemVersion ?? null,
        version: LolData.version ?? null,
        locale: LolData.localeFile ?? null,
        evidenceComplete: LolData.itemStatus?.evidenceComplete ?? null,
        itemCount: LolData.items ? Object.keys(LolData.items).length : 0,
      })`,
      sandbox,
    ));
    Object.assign(out[out.length - 1], {
      needsEvidence: tick.needsEvidence,
      tickDueAfterMs: tick.needsEvidence ? Math.max(0, tick.nextAttempt - now) : null,
      fetched,
    });
    // How many item loads are on their way (`_itemLoads`).
    if (spec.countLoads) out[out.length - 1].loadsInFlight = vm.runInContext("LolData._itemLoads?.size ?? 0", sandbox);
    // The row of one id as the table keeps it, and whether the shop of the
    // Rift may sell it (`itemAvailability`, ui/shared.js:688-717).
    if (spec.probe !== undefined) {
      out[out.length - 1].probe = vm.runInContext(
        `(() => {
          const row = LolData.items?.[${JSON.stringify(String(spec.probe))}];
          if (!row) return null;
          const verdict = LolData.itemAvailability(${JSON.stringify(String(spec.probe))}, { mode: "RIFT", mapId: 11 }, "shop");
          return { name: row.name, assetVersion: row.assetVersion, legal: verdict.legal, reason: verdict.reason };
        })()`,
        sandbox,
      );
    }
  }
  return out;
}

FixedDate.__nextBuyOracle = (op, spec) => {
  if (op === "render") return renderOp(spec);
  if (op === "hotkey") return hotkeyOp(spec);
  if (op === "itemStatus") return itemStatusOp(spec);
  if (op === "itemLoad") return itemLoadOp(spec);
  const { sandbox } = contextFor(spec);
  if (op === "buildHotkeys") return vm.runInContext("LolData.getBuildHotkeys()", sandbox);
  if (op === "lang") return vm.runInContext("I18N.getLang()", sandbox);
  if (op === "localeInt") {
    sandbox.__n = spec.value;
    return vm.runInContext("__n.toLocaleString(I18N.getLang())", sandbox);
  }
  throw new Error(`unknown op ${op}`);
};

const json = JSON.stringify;
const call = (id, op, spec) => ({ id, fn: "Date.__nextBuyOracle", args: [op, spec] });

// seedStorage of tools/preview/mock-bootstrap.js:222.
const BUILD = [6653, 3020, 3089];
const seeded = (items = BUILD) => ({
  currentChamp: json({ id: 103, name: "Ahri" }),
  builds_v2: json({
    default: { builds: [{ name: "Preview Build", items, off: [] }], active: 0 },
    perChamp: { 103: { builds: [{ name: "Preview Build", items, off: [], fav: true }], active: 0 } },
  }),
});
const LIVE = {
  inGame: true, mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11,
  championId: 103, champion: "Ahri", gold: 900, items: [], gameTime: 360,
};
const live = (extra = {}) => ({ ...LIVE, ...extra });
const render = (id, lives, extra = {}) =>
  call(id, "render", { store: seeded(), lives: Array.isArray(lives) ? lives : [lives], ...extra });
const withStore = (extra, base = seeded()) => ({ ...base, ...extra });

const without = (store, key) => {
  const copy = { ...store };
  delete copy[key];
  return copy;
};

const cases = [
  // Scenarios of the preview specs.
  render("early", live()),
  render("gold-short", live({ gold: 2800 })),
  render("mid", live({ gold: 1800, items: [6653] })),
  render("late", live({ gold: 2400, items: [6653, 3020] })),
  render("full-build", live({ gold: 1200, items: [6653, 3020, 3089] })),
  render("not-in-game", { inGame: false }),
  render("full-gold", live({ gold: 9999 })),
  render("gold-exact-target-price", live({ gold: 3000 })),
  render("gold-zero", live({ gold: 0 })),
  render("owned-component", live({ items: [2508] })),
  render("owned-both-components", live({ items: [2508, 3147], gold: 100 })),
  render("two-rods-first-affordable", live({ gold: 1500, items: [6653, 3020] })),
  render("two-rods-both-affordable", live({ gold: 2400, items: [6653, 3020] })),
  // A second tick takes the in-place path; the result matches a fresh render.
  render("in-place-second-tick", [live({ gold: 900 }), live({ gold: 1300 })]),
  render("in-place-component-bought", [live({ gold: 900 }), live({ gold: 900, items: [2508] })]),
  render("in-place-build-finished", [live({ gold: 900 }), live({ gold: 1200, items: [6653, 3020, 3089] })]),

  // The live purse is a double (the Live Client reports it so).
  render("fractional-gold-half-coin", live({ gold: 899.5 })),
  render("fractional-gold-bar-rounds-up", live({ gold: 1309.6 })),
  render("fractional-gold-bar-rounds-down", live({ gold: 1309.2 })),
  render("fractional-gold-after-two-components", live({ gold: 2200.7, items: [] })),
  render("fractional-gold-half-percent", live({ gold: 390 }), {
    store: seeded([3089]),
  }),
  render("fractional-gold-target-only", live({ gold: 2999.9 })),
  render("fractional-gold-note", live({ gold: 900.7 }), { store: without(seeded(), "builds_v2") }),

  // Which build, which target.
  render("note-no-build", live({ gold: 900.7 }), { store: without(seeded(), "builds_v2") }),
  render("note-unknown-mode", live({ queueId: 99999, gameMode: "UNKNOWN", mapId: null })),
  render("note-unverified-build", live(), { store: seeded([999999]) }),
  render("skipped-step", live(), { store: withStore({ skips_v1: json([6653]) }) }),
  render("skipped-step-not-owned-twice", live(), { store: withStore({ skips_v1: json([6653, 6653]) }) }),
  render("deselected-positions", live(), {
    store: withStore({
      builds_v2: json({ default: { builds: [{ name: "x", items: BUILD, off: [0, 1] }], active: 0 }, perChamp: {} }),
      currentChamp: json(null),
    }),
  }),
  render("champion-build-wins", live(), {
    store: withStore({
      builds_v2: json({
        default: { builds: [{ name: "d", items: [6653], off: [] }], active: 0 },
        perChamp: { 103: { builds: [{ name: "c", items: [3089], off: [], fav: true }], active: 0 } },
      }),
    }),
  }),
  render("other-champion-uses-default-build", live(), {
    store: withStore({
      builds_v2: json({
        default: { builds: [{ name: "d", items: [6653], off: [] }], active: 0 },
        perChamp: { 222: { builds: [{ name: "c", items: [3089], off: [], fav: true }], active: 0 } },
      }),
      currentChamp: json({ id: 222, name: "Jinx" }),
    }),
  }),
  render("champion-active-build-without-favourite", live(), {
    store: withStore({
      builds_v2: json({
        default: { builds: [{ name: "d", items: [6653], off: [] }], active: 0 },
        perChamp: { 103: { builds: [{ name: "a", items: [3020], off: [] }, { name: "b", items: [3089], off: [] }], active: 1 } },
      }),
    }),
  }),
  render("manual-target", live({ gold: 2800 }), {
    store: withStore({ targetMode_v1: "manual", flexTarget_v1: "3089" }),
  }),
  render("manual-target-owned-falls-back", live({ gold: 2800, items: [3089] }), {
    store: withStore({ targetMode_v1: "manual", flexTarget_v1: "3089" }),
  }),
  render("manual-target-unpriced-falls-back", live({ gold: 2800 }), {
    store: withStore({ targetMode_v1: "manual", flexTarget_v1: "999999" }),
  }),
  render("build-mode-ignores-flex-target", live({ gold: 2800 }), {
    store: withStore({ flexTarget_v1: "3089" }),
  }),

  // Icons.
  render("icon-mode", live(), { store: withStore({ overlayItemMode_v1: "icon" }) }),
  render("icon-mode-without-image-field", live(), {
    store: withStore({ overlayItemMode_v1: "icon" }),
    itemEdits: [{ path: "6653.image", delete: true }],
  }),
  render("name-mode-explicit", live(), { store: withStore({ overlayItemMode_v1: "name" }) }),

  // Champion-bound items.
  render("champion-bound-target-matches", live(), {
    store: seeded([3089]),
    itemEdits: [{ path: "3089.requiredChampion", set: "Ahri" }],
    champs: { 103: "Ahri" },
  }),
  render("champion-bound-target-other-champion", live(), {
    store: seeded([3089]),
    itemEdits: [{ path: "3089.requiredChampion", set: "Ahri" }],
    champs: { 103: "Jinx" },
  }),
  render("champion-bound-target-no-champion-table", live(), {
    store: seeded([3089]),
    itemEdits: [{ path: "3089.requiredChampion", set: "Ahri" }],
  }),
  render("champion-bound-slug-is-normalised", live(), {
    store: seeded([3089]),
    itemEdits: [{ path: "3089.requiredChampion", set: "kaisa" }],
    champs: { 103: "Kai'Sa" },
  }),
  render("champion-bound-component-has-no-row", live(), {
    itemEdits: [{ path: "2508.requiredChampion", set: "Jinx" }],
    champs: { 103: "Ahri" },
  }),

  // Language of the texts and the numbers.
  ...["en", "de", "es", "ko", "fr"].map((lang) =>
    render(`language-${lang}-note`, live({ gold: 900.7 }), {
      store: withStore({ uiLang_v1: lang }, without(seeded(), "builds_v2")),
    })),
  ...["en", "de", "es", "ko", "fr"].map((lang) =>
    render(`language-${lang}-rows`, live({ gold: 0 }), { store: withStore({ uiLang_v1: lang }) })),
  ...["en", "de", "es", "ko", "fr"].map((lang) =>
    render(`language-${lang}-big-numbers`, live({ gold: 0 }), {
      store: withStore({ uiLang_v1: lang }),
      itemEdits: [{ path: "6653.gold", set: 12345678 }],
    })),
  render("language-missing-is-english", live({ gold: 0 })),
  render("language-invalid-is-english", live({ gold: 0 }), { store: withStore({ uiLang_v1: "xx" }) }),
  render("language-regional-code-is-english", live({ gold: 0 }), { store: withStore({ uiLang_v1: "de_DE" }) }),
  render("language-uppercase-is-english", live({ gold: 0 }), { store: withStore({ uiLang_v1: "DE" }) }),
  render("language-empty-is-english", live({ gold: 0 }), { store: withStore({ uiLang_v1: "" }) }),

  ...[undefined, "en", "de", "es", "ko", "fr", "xx", "de_DE", "DE", "", " de"].map((stored, index) =>
    call(`lang-${index}`, "lang", { store: stored === undefined ? {} : { uiLang_v1: stored } })),
  ...[0, 7, 999, 1000, 1234, 9999, 10000, 12345, 123456, 1234567, 12345678].flatMap((value) =>
    ["en", "de", "es", "ko", "fr"].map((lang) =>
      call(`locale-int-${lang}-${value}`, "localeInt", { store: { uiLang_v1: lang }, value }))),

  // The build hotkeys.
  call("hotkeys-both", "buildHotkeys", { store: { buildHotkeys_v1: json({ previous: "F7", next: "F8" }) } }),
  call("hotkeys-missing", "buildHotkeys", { store: {} }),
  call("hotkeys-equal-keys", "buildHotkeys", { store: { buildHotkeys_v1: json({ previous: "F7", next: "F7" }) } }),
  call("hotkeys-both-empty", "buildHotkeys", { store: { buildHotkeys_v1: json({ previous: "", next: "" }) } }),
  call("hotkeys-only-next", "buildHotkeys", { store: { buildHotkeys_v1: json({ next: "F8" }) } }),
  call("hotkeys-only-previous", "buildHotkeys", { store: { buildHotkeys_v1: json({ previous: "F7" }) } }),
  call("hotkeys-non-string-fields", "buildHotkeys", { store: { buildHotkeys_v1: json({ previous: 7, next: ["F8"] }) } }),
  call("hotkeys-non-object", "buildHotkeys", { store: { buildHotkeys_v1: json("F8") } }),
  call("hotkeys-corrupt-json", "buildHotkeys", { store: { buildHotkeys_v1: "{nope" } }),
  call("hotkeys-null", "buildHotkeys", { store: { buildHotkeys_v1: "null" } }),

  call("press-next", "hotkey", hotkeyCase({ key: "F8" })),
  call("press-previous-wraps", "hotkey", hotkeyCase({ key: "F7" })),
  call("press-next-in-manual-mode", "hotkey", hotkeyCase({ key: "F8", extra: { targetMode_v1: "manual", flexTarget_v1: "3020" } })),
  call("press-previous-in-manual-mode", "hotkey", hotkeyCase({ key: "F7", extra: { targetMode_v1: "manual", flexTarget_v1: "3020" } })),
  call("press-next-wraps-in-manual-mode", "hotkey", hotkeyCase({ key: "F8", extra: { targetMode_v1: "manual", flexTarget_v1: "3089" } })),
  call("press-in-manual-mode-without-target", "hotkey", hotkeyCase({ key: "F8", extra: { targetMode_v1: "manual" } })),
  call("press-in-manual-mode-with-unknown-target", "hotkey", hotkeyCase({ key: "F8", extra: { targetMode_v1: "manual", flexTarget_v1: "999999" } })),
  call("press-unbound-key", "hotkey", hotkeyCase({ key: "F9" })),
  call("press-release-edge", "hotkey", hotkeyCase({ key: "F8", down: false })),
  call("press-equal-keys-goes-backwards", "hotkey", hotkeyCase({ key: "F7", hotkeys: { previous: "F7", next: "F7" } })),
  call("press-without-bindings", "hotkey", hotkeyCase({ key: "F8", hotkeys: null })),
  call("press-empty-key-with-unbound-keys", "hotkey", hotkeyCase({ key: "", hotkeys: { previous: "", next: "" } })),
  call("press-empty-key-without-bindings", "hotkey", hotkeyCase({ key: "", hotkeys: null })),
  call("press-outside-a-game", "hotkey", hotkeyCase({ key: "F8", live: { inGame: false } })),
  call("press-with-a-bought-out-build", "hotkey", hotkeyCase({ key: "F8", live: live({ items: [6653, 3020, 3089] }) })),
  call("press-after-first-item", "hotkey", hotkeyCase({ key: "F8", live: live({ items: [6653] }) })),
  call("press-skips-the-skipped-step", "hotkey", hotkeyCase({ key: "F8", extra: { skips_v1: json([3020]) } })),
  call("press-with-unknown-mode", "hotkey", hotkeyCase({ key: "F8", live: live({ queueId: 99999, gameMode: "UNKNOWN", mapId: null }) })),

  // The status the item table gets from its optional evidence: only both
  // parts together make it complete, anything less is `partial` and due again
  // after a minute.
  call("item-status-complete", "itemStatus", { plugin: "full", catalog: "full" }),
  call("item-status-catalog-missing", "itemStatus", { plugin: "full", catalog: "missing" }),
  call("item-status-plugin-missing", "itemStatus", { plugin: "missing", catalog: "full" }),
  call("item-status-both-missing", "itemStatus", { plugin: "missing", catalog: "missing" }),
  call("item-status-plugin-empty", "itemStatus", { plugin: "empty", catalog: "full" }),
  call("item-status-catalog-empty", "itemStatus", { plugin: "full", catalog: "empty" }),
  call("item-status-catalog-without-item-data", "itemStatus", { plugin: "full", catalog: "thin" }),
  call("item-status-plugin-single-row", "itemStatus", { plugin: "thin", catalog: "full" }),

  // Loads over time. A table of the manifest's predecessor is `stale` and is
  // asked for again a minute after the fallback; the newest patch installs as
  // soon as it serves. Unusable evidence is fetched again a minute later. A
  // failure keeps the table in use, a failed manifest recheck makes the table
  // `stale` until the manifest answers again.
  ...itemLoadCases(),
];

function itemLoadCases() {
  const NEW = "16.19.1";
  const OLD = V;
  const PREV = "16.17.1";
  const both = [NEW, OLD];
  const load = { op: "load" };
  const advance = (ms) => ({ op: "advance", ms });
  const items = (answers) => ({ op: "network", items: answers });
  const evidence = (answers) => ({ op: "network", evidence: answers });
  const itemLoad = (id, network, steps, extra = {}) => call(`item-load-${id}`, "itemLoad", { network, steps, ...extra });
  return [
    itemLoad("complete", { versions: [OLD] }, [load]),
    itemLoad("fallback-is-stale", { versions: both, items: { [NEW]: "missing" } }, [load]),
    itemLoad("fallback-inside-the-backoff-asks-nothing", { versions: both, items: { [NEW]: "missing" } },
      [load, advance(59999), items({ [NEW]: "ok" }), load]),
    itemLoad("fallback-recovers-after-the-backoff", { versions: both, items: { [NEW]: "missing" } },
      [load, advance(60000), items({ [NEW]: "ok" }), load]),
    itemLoad("fallback-retry-that-fails-again-stays-stale", { versions: both, items: { [NEW]: "missing" } },
      [load, advance(60000), load, advance(60000), items({ [NEW]: "ok" }), load]),
    itemLoad("fallback-waits-for-a-later-retry-after", { versions: both, items: { [NEW]: { status: 429, retryAfter: 300 } } },
      [load, advance(60000), load, advance(240000), items({ [NEW]: "ok" }), load]),
    itemLoad("fallback-after-a-server-error", { versions: both, items: { [NEW]: 503 } }, [load]),
    itemLoad("partial-evidence-is-due-after-a-minute", { versions: [OLD], evidence: { "16.18": { plugin: "empty" } } },
      [load, advance(59999), load, advance(1), evidence({ "16.18": { plugin: "full" } }), load]),
    itemLoad("partial-evidence-that-stays-unusable-waits-another-minute", { versions: [OLD], evidence: { "16.18": { plugin: "empty" } } },
      [load, advance(60000), load, advance(30000), load]),
    itemLoad("catalog-without-item-data-is-fetched-again", { versions: [OLD], evidence: { "16.18": { catalog: "thin" } } },
      [load, advance(60000), evidence({ "16.18": { catalog: "full" } }), load]),
    itemLoad("missing-evidence-is-fetched-again", { versions: [OLD], evidence: { "16.18": { plugin: "missing", catalog: "missing" } } },
      [load, advance(60000), evidence({ "16.18": { plugin: "full", catalog: "full" } }), load]),
    itemLoad("evidence-server-error-leaves-the-table-partial", { versions: [OLD], evidence: { "16.18": { plugin: 503 } } },
      [load, advance(60000), evidence({ "16.18": { plugin: "full" } }), load]),
    itemLoad("failure-without-a-table-is-unavailable", { versions: [OLD], items: { [OLD]: 503 } },
      [load, advance(59999), items({ [OLD]: "ok" }), load, advance(1), load]),
    itemLoad("failure-keeps-the-table-in-use", { versions: [OLD] },
      [load, { op: "locale", value: "de_DE" }, items({ [`${OLD}:de_DE`]: "missing" }), load, advance(60000), items({ [`${OLD}:de_DE`]: "ok" }), load]),
    itemLoad("manifest-recheck-failure-makes-the-table-stale", { versions: [OLD] },
      [load, advance(6 * 3600 * 1000), { op: "network", versions: 503 }, load, advance(60000), { op: "network", versions: [OLD] }, load]),
    itemLoad("manifest-without-a-list-is-unavailable", { versions: 503 },
      [load, advance(60000), { op: "network", versions: [OLD] }, load]),
    itemLoad("new-manifest-patch-loads-the-new-table", { versions: [OLD] },
      [load, advance(6 * 3600 * 1000), { op: "network", versions: both }, load]),
    // Only a cold start tries the manifest's predecessor (`!this.itemVersion`,
    // ui/shared.js:354-355): a later load whose newest patch fails keeps the
    // table in use, even when the predecessor would load.
    itemLoad("warm-language-switch-keeps-the-table-when-the-new-patch-fails", { versions: both },
      [load, { op: "locale", value: "de_DE" }, items({ [`${NEW}:de_DE`]: "missing" }), load, advance(60000), items({ [`${NEW}:de_DE`]: "ok" }), load]),
    // The evidence of a patch is checked once for every language
    // (`_itemEvidence`): a load of another language inside the window of that
    // check is due when the check is, not a full window later.
    itemLoad("locale-switch-inside-the-evidence-window-keeps-its-end", { versions: [OLD], evidence: { "16.18": { plugin: "empty" } } },
      [load, advance(30000), { op: "locale", value: "de_DE" }, load, advance(30000), evidence({ "16.18": { plugin: "full" } }), load]),
    // Historic ids stay readable after a new patch removed them (`this.items =
    // { ...this.items, ...next.items }`) with the patch they came from, and
    // the shop rules never sell them.
    // `_itemLoads` keeps every key on its way (ui/shared.js:348-350): EN, DE
    // and EN again of one patch joins the first EN load, which installs when
    // it ends; the DE load ends later and counts no more.
    itemLoad("back-to-a-language-whose-load-runs-joins-that-load", { versions: [OLD], held: [`${OLD}:en_US`, `${OLD}:de_DE`] },
      [{ op: "start" }, { op: "locale", value: "de_DE" }, { op: "start" }, { op: "locale", value: "en_US" }, { op: "start" },
        { op: "release", key: `${OLD}:en_US` }, { op: "release", key: `${OLD}:de_DE` }], { countLoads: true }),
    // `previous = !this.itemVersion && ...` is read when the task starts,
    // after `loadVersion()` (ui/shared.js:335, 354): the cold load of the old
    // patch installs its predecessor while the next manifest call is held, so
    // the load of the new patch is warm and never asks for the predecessor,
    // whose item.json would never answer.
    itemLoad("a-load-decides-after-the-manifest-whether-it-may-fall-back",
      { versions: [OLD, PREV], items: { [OLD]: "missing", [PREV]: "ok" }, held: [`${PREV}:en_US`] },
      [{ op: "start" }, advance(6 * 3600 * 1000),
        { op: "network", versions: [NEW, OLD], items: { [NEW]: "missing", [OLD]: "ok" }, held: ["versions", `${OLD}:en_US`] },
        { op: "start" }, { op: "release", key: `${PREV}:en_US` }, { op: "release", key: "versions" }], { countLoads: true }),
    itemLoad("new-patch-without-an-id-keeps-its-old-row-out-of-the-shop", { versions: [OLD], removed: { [NEW]: ["1001"] } },
      [load, advance(6 * 3600 * 1000), { op: "network", versions: both }, load], { probe: 1001 }),
  ];
}

function hotkeyCase({ key, down = true, hotkeys = { previous: "F7", next: "F8" }, live: payload = LIVE, extra = {} }) {
  const store = withStore(extra);
  if (hotkeys) store.buildHotkeys_v1 = json(hotkeys);
  return { store, live: payload, key, down };
}

export default { module: "overlay_next_buy", scripts: [], cases };
