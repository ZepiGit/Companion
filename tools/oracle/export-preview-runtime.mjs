// Exports what the browser preview runtime gives the overlay page, for the
// native overlay's `--preview` and its scenario tests:
//
// - per overlay scenario (name starts with `overlay-`, `ingame-` or
//   `loading-`) and the exact `--preview loadscreen` name: the storage the
//   page boots with (`storage_initialize`), the
//   master switch (`get_overlay_control`), the first round of events the mock
//   emits (function payloads evaluated on the pinned clock), and which overlay
//   surfaces the real page shows after that round;
// - the answers of `get_static_meta` and `get_jungle_route` the mock gives;
// - the backend's item table of the preview catalog, copied byte-exact.
//
// The mock (tools/preview/mock-bootstrap.js) and the page (ui/overlay.html,
// ui/loadscreen.html with the script chains of ui/storage.js) run unchanged in
// jsdom; only the browser's boundaries are faked: both clocks and their
// timers, `fetch` of the preview catalog, the canvas and the speech engine.
//
//   node tools/oracle/export-preview-runtime.mjs          write
//   node tools/oracle/export-preview-runtime.mjs --check  compare, exit 1 on drift

import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { runInContext } from "node:vm";
import { JSDOM, VirtualConsole } from "jsdom";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const UI = join(ROOT, "ui");
const FIXTURES_DIR = join(ROOT, "crates", "companion-core", "tests", "fixtures");
const TARGET = join(FIXTURES_DIR, "preview-runtime.json");
const ITEM_DB_SOURCE = join(UI, "tests", "fixtures", "item-db-preview-16.18.1.json");
const ITEM_DB_TARGET = join(FIXTURES_DIR, "item-db-preview-16.18.1.json");
const CHECK = process.argv.includes("--check");
// The wall clock the pages run on. Not the pinned clock of the other oracles:
// the fixtures date their "stale" evidence at that moment (1.7e12), which the
// browser preview always sees as long past.
const WALL_MS = 1_800_000_000_000;

const read = (path) => readFileSync(path, "utf8");
const FIXTURES = read(join(ROOT, "tools", "preview", "fixtures.js"));
const MOCK = read(join(ROOT, "tools", "preview", "mock-bootstrap.js"));
const STORAGE = read(join(UI, "storage.js"));
const ENTRYPOINTS = JSON.parse(
  /overlay:\s*(\[[^\]]*\])/.exec(STORAGE)[1].replace(/'/g, '"'),
);
const LOADSCREEN_CHAIN = JSON.parse(/loadscreen:\s*(\[[^\]]*\])/.exec(STORAGE)[1]);

// The overlay surfaces the native shell paints, by the id of their host.
const PANELS = ["panel", "skills", "itemdiff", "wards", "timers", "jungler", "jungle-route"];
const LAYERS = {
  "minimap-timers": ".minimap-timer",
  "inhibitor-timers": ".inhibitor-timer",
  "aram-heal-timers": ".aram-heal-timer",
  "jungle-route-minimap": ".jungle-route__dot",
  "augment-badges": ".aug-badge",
};

// The preview fixtures the Vite server hands out under /tests/fixtures/.
async function localFetch(input) {
  const url = new URL(String(typeof input === "string" ? input : input.url), "http://localhost/");
  if (url.pathname.startsWith("/tests/fixtures/")) {
    const path = join(UI, url.pathname);
    if (existsSync(path)) {
      return new Response(read(path), { status: 200, headers: { "content-type": "application/json" } });
    }
  }
  return new Response(null, { status: 404 });
}

// A page of the preview at `url`, before any of its own scripts: the clocks
// stand still until `advance` moves them, and every timer runs on them.
function page(html, url) {
  const virtualConsole = new VirtualConsole();
  virtualConsole.on("jsdomError", (error) => { throw error; });
  const dom = new JSDOM(html, { runScripts: "outside-only", pretendToBeVisual: true, url, virtualConsole });
  const w = dom.window;
  const clock = { mono: 1_000, wall: WALL_MS };
  const timers = new Map();
  let timerId = 0;
  w.performance.now = () => clock.mono;
  w.Date.now = () => clock.wall;
  w.setTimeout = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + Math.max(0, Number(ms) || 0), fn }); return id; };
  w.clearTimeout = (id) => { timers.delete(id); };
  w.setInterval = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + ms, fn, every: Math.max(1, ms) }); return id; };
  w.clearInterval = (id) => { timers.delete(id); };
  w.requestAnimationFrame = (fn) => { const id = ++timerId; timers.set(id, { at: clock.mono + 1000 / 60, fn: () => fn(clock.mono) }); return id; };
  w.cancelAnimationFrame = (id) => { timers.delete(id); };
  w.matchMedia = (media) => ({ media, matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
  w.HTMLCanvasElement.prototype.getContext = function getContext() {
    return this.__context ||= new Proxy({}, { get: (_, name) => (name === "createRadialGradient" ? () => ({ addColorStop() {} }) : () => {}), set: () => true });
  };
  w.speechSynthesis = { speak() {}, cancel() {}, getVoices: () => [] };
  w.SpeechSynthesisUtterance = class { constructor(text) { this.text = text; } };
  w.fetch = localFetch;
  w.Response = Response;
  w.Headers = Headers;
  w.structuredClone = structuredClone;
  Object.defineProperty(w, "devicePixelRatio", { configurable: true, get: () => 1 });
  Object.defineProperty(w, "innerWidth", { configurable: true, get: () => 1920 });
  Object.defineProperty(w, "innerHeight", { configurable: true, get: () => 1080 });
  const run = (code, filename) => runInContext(code, dom.getInternalVMContext(), { filename });
  const advance = (ms) => {
    const end = clock.mono + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      clock.wall += due[1].at - clock.mono;
      clock.mono = due[1].at;
      if (due[1].every) timers.set(due[0], { ...due[1], at: due[1].at + due[1].every });
      else timers.delete(due[0]);
      due[1].fn();
    }
    clock.wall += end - clock.mono;
    clock.mono = end;
  };
  return { dom, w, run, advance };
}

// Lets promises, the fetch bodies included, run to the end.
async function settle() {
  for (let turn = 0; turn < 5; turn++) {
    for (let i = 0; i < 40; i++) await Promise.resolve();
    await new Promise((resolve) => setImmediate(resolve));
  }
}

// The page's own markup, without the bootloader tag: the chain runs by hand,
// in the order of ui/storage.js.
const withoutScripts = (html) => html.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, "");

async function bootPage(view, chain) {
  view.run(FIXTURES, "tools/preview/fixtures.js");
  view.run(MOCK, "tools/preview/mock-bootstrap.js");
  view.run(STORAGE, "ui/storage.js");
  await view.w.AppStorage.init();
  for (const name of chain) view.run(read(join(UI, name)), `ui/${name}`);
}

// Moves both clocks through the first round of the scenario (the mock emits
// it on a zero timeout once the page listens) and lets every answer arrive,
// staying inside the evidence lifetime of what it sent.
async function drive(view, ms = 400) {
  for (let t = 0; t < ms; t += 10) {
    await settle();
    view.advance(10);
  }
  await settle();
}

function shown(document) {
  const visible = [];
  for (const id of PANELS) {
    const node = document.getElementById(id);
    if (node && !node.hidden && !node.hasAttribute("data-holdhidden") && node.childElementCount > 0) visible.push(id);
  }
  for (const [id, selector] of Object.entries(LAYERS)) {
    const node = document.getElementById(id);
    if (node && !node.hidden && node.querySelectorAll(selector).length > 0) visible.push(id);
  }
  const heat = document.getElementById("jungler-heatmap");
  if (heat && !heat.hidden) visible.push("jungler-heatmap");
  return visible.sort();
}

async function scenario(name, entries) {
  const view = page(withoutScripts(read(join(UI, "overlay.html"))), `http://localhost/overlay.html?preview=${encodeURIComponent(name)}`);
  view.run(FIXTURES, "tools/preview/fixtures.js");
  view.run(MOCK, "tools/preview/mock-bootstrap.js");
  const { invoke } = view.w.__TAURI__.core;
  const { listen } = view.w.__TAURI__.event;
  const storage = JSON.parse(JSON.stringify(await invoke("storage_initialize", {})));
  const overlayControl = JSON.parse(JSON.stringify(await invoke("get_overlay_control", {})));
  // The first round, in the order the mock emits it.
  const emitted = [];
  for (const event of new Set(entries.map(([event]) => event))) {
    await listen(event, (message) => emitted.push([message.event, JSON.parse(JSON.stringify(message.payload ?? null))]));
  }
  view.run(STORAGE, "ui/storage.js");
  await view.w.AppStorage.init();
  for (const script of ENTRYPOINTS) view.run(read(join(UI, script)), `ui/${script}`);
  await drive(view);
  const result = {
    overlayControl,
    storage,
    events: emitted.slice(0, entries.length),
    visible: shown(view.w.document),
  };
  view.w.close();
  if (entries.some(([event]) => event === "loading-screen")) {
    const screen = page(withoutScripts(read(join(UI, "loadscreen.html"))), `http://localhost/loadscreen.html?preview=${encodeURIComponent(name)}`);
    await bootPage(screen, LOADSCREEN_CHAIN);
    await drive(screen);
    const stage = screen.w.document.getElementById("stage");
    result.loadscreenTracks = stage && !stage.hidden ? stage.querySelectorAll(".trk").length : 0;
    screen.w.close();
  }
  return result;
}

async function staticMeta() {
  const view = page("<!doctype html><body></body>", "http://localhost/overlay.html?preview=overlay-visible");
  view.run(FIXTURES, "tools/preview/fixtures.js");
  view.run(MOCK, "tools/preview/mock-bootstrap.js");
  const meta = JSON.parse(JSON.stringify(await view.w.__TAURI__.core.invoke("get_static_meta", { locale: "en_US" })));
  const fixtures = view.w.__LOLCOMPANION_PREVIEW_FIXTURES__;
  const routes = JSON.parse(JSON.stringify(fixtures.jungleRouteResponses));
  const names = Object.keys(fixtures.scenarios).filter((name) => /^(?:overlay|ingame|loading)-/.test(name) || name === "loadscreen").sort();
  const entries = Object.fromEntries(names.map((name) => [name, fixtures.scenarios[name].map(([event]) => [event])]));
  view.w.close();
  return { meta, routes, entries };
}

const { meta, routes, entries } = await staticMeta();
const scenarios = {};
for (const [name, list] of Object.entries(entries)) scenarios[name] = await scenario(name, list);
const document = { wallClockMs: WALL_MS, staticMeta: meta, jungleRoutes: routes, scenarios };
const text = JSON.stringify(document, null, 2) + "\n";

if (CHECK) {
  const failures = [];
  if (!existsSync(TARGET) || read(TARGET) !== text) failures.push("preview-runtime.json diverges");
  if (!existsSync(ITEM_DB_TARGET) || Buffer.compare(readFileSync(ITEM_DB_SOURCE), readFileSync(ITEM_DB_TARGET)) !== 0) {
    failures.push("item-db-preview-16.18.1.json diverges from ui/tests/fixtures/");
  }
  if (failures.length > 0) {
    console.error(`export-preview-runtime --check failed:\n  ${failures.join("\n  ")}`);
    process.exit(1);
  }
  console.log(`export-preview-runtime ok (${Object.keys(scenarios).length} scenarios)`);
} else {
  writeFileSync(TARGET, text);
  copyFileSync(ITEM_DB_SOURCE, ITEM_DB_TARGET);
  console.log(`wrote preview-runtime.json (${Object.keys(scenarios).length} scenarios) + item-db-preview-16.18.1.json`);
}
