// T3.5: echte overlay.html + echte Overlay-Skripte (Bootreihenfolge aus
// ui/storage.js ENTRYPOINTS.overlay, geprüft über den echten Bootloader) in JSDOM.
// Gesteuert werden nur die App-Grenzen: Tauri-invoke/listen, AppStorage,
// monotone Uhr, Wanduhr und Fensterursprung. get_jungle_route-Antworten sind
// zurückgehaltene Promises (Deferred), damit späte Antworten prüfbar sind.
// Fachlogik wird nicht nachgebaut: Positionen kommen aus MinimapGeometry und den
// Riot-Locators des Routenmoduls, Livepayloads aus den Preview-Fixtures.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createContext, runInContext } from "node:vm";
import { JSDOM, VirtualConsole } from "jsdom";

const read = (rel) => readFileSync(new URL(`../../${rel}`, import.meta.url), "utf8");
const html = read("ui/overlay.html");
const catalog = JSON.parse(read("ui/tests/fixtures/items-preview-16.18.1.json"));
const fixturesSource = read("tools/preview/fixtures.js");
const settle = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };

// Echter Bootloader im vm: Reihenfolge der geladenen Skripte je Entry.
async function bootOrder(entry) {
  const events = [];
  const sandbox = {
    document: {
      currentScript: { dataset: { entry } },
      body: { appendChild(script) { events.push(script.src); queueMicrotask(() => script.onload()); } },
      createElement: () => ({}), getElementById: (id) => (id === "overlay-cards-host" ? {} : null),
    },
    console, Event, EventTarget, setTimeout: () => 0, clearTimeout() {},
    localStorage: { length: 0, key: () => null, getItem: () => null, removeItem() {} },
    __TAURI__: { core: { invoke: async () => ({}) }, event: { listen: async () => () => {} } },
  };
  sandbox.window = sandbox;
  sandbox.OverlayCards = { mount() {} };
  runInContext(read("ui/storage.js"), createContext(sandbox));
  for (let i = 0; i < 120; i++) await Promise.resolve();
  return events;
}
const OVERLAY_CHAIN = await bootOrder("overlay");
const sources = Object.fromEntries(OVERLAY_CHAIN.map((name) => [name, read(`ui/${name}`)]));

function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
const always = JSON.stringify({ "jungle-route": { mode: "always", key: "Tab" }, timers: { mode: "always", key: "Tab" } });

function boot({ storage = {}, origin = { x: 0, y: 0 }, dpr = 1, master = true } = {}) {
  // Canvas der Trackerheatmap ist in JSDOM nicht implementiert; nur dieses Rauschen ausblenden.
  const virtualConsole = new VirtualConsole();
  virtualConsole.on("jsdomError", (error) => { if (!/getContext/.test(String(error?.message))) throw error; });
  const dom = new JSDOM(html, { runScripts: "outside-only", pretendToBeVisual: true, url: "http://localhost/overlay.html", virtualConsole });
  const w = dom.window;
  const run = (code) => runInContext(code, dom.getInternalVMContext());
  const clock = { mono: 1_000, wall: 1_800_000_000_000 };
  const timers = new Map(); let timerId = 0;
  w.performance.now = () => clock.mono;
  w.Date.now = () => clock.wall;
  w.setTimeout = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + Math.max(0, ms), fn }); return id; };
  w.clearTimeout = (id) => { timers.delete(id); };
  w.setInterval = () => { throw new Error("no interval in the overlay route path"); };
  w.requestAnimationFrame = () => { throw new Error("no rAF in the overlay route path"); };
  const advance = (ms) => {
    const end = clock.mono + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      clock.wall += due[1].at - clock.mono; clock.mono = due[1].at;
      timers.delete(due[0]); due[1].fn();
    }
    clock.wall += end - clock.mono; clock.mono = end;
  };
  Object.defineProperty(w, "devicePixelRatio", { configurable: true, get: () => dpr });
  Object.defineProperty(w, "innerWidth", { configurable: true, get: () => 1920 });
  Object.defineProperty(w, "innerHeight", { configurable: true, get: () => 1080 });
  let hidden = false;
  Object.defineProperty(w.document, "hidden", { configurable: true, get: () => hidden });
  const values = new Map(Object.entries({ itemProgress_v1: "0", skills_v1: "0", itemdiff_v1: "0", timers_v1: "0", inhibitors_v1: "0", ...storage }));
  const changes = new w.EventTarget();
  const writes = [];
  const setValue = (key, value) => {
    if (value === null) values.delete(key); else values.set(key, String(value));
    const event = new w.Event("change"); Object.assign(event, { key, newValue: value }); changes.dispatchEvent(event);
  };
  w.AppStorage = {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => { writes.push(key); setValue(key, value); },
    removeItem: (key) => { writes.push(key); setValue(key, null); },
    addEventListener: (...args) => changes.addEventListener(...args),
    removeEventListener: (...args) => changes.removeEventListener(...args),
    async flush() {},
  };
  const listeners = new Map(), calls = [], routeRequests = [];
  const emit = (event, payload) => { for (const cb of [...(listeners.get(event) || [])]) cb({ event, payload }); };
  w.__TAURI__ = {
    event: {
      async listen(event, cb) {
        const set = listeners.get(event) || new Set(); set.add(cb); listeners.set(event, set);
        return () => set.delete(cb);
      },
    },
    core: {
      invoke(command, args) {
        calls.push({ command, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
        if (command === "get_overlay_control") return Promise.resolve({ enabled: master, revision: 0 });
        if (command === "get_jungle_route") { const d = deferred(); routeRequests.push({ args: { ...args }, ...d }); return d.promise; }
        return Promise.resolve(null);
      },
    },
    window: {
      getCurrentWindow: () => ({ innerPosition: async () => ({ ...origin }), scaleFactor: async () => dpr, onMoved() {}, onScaleChanged() {} }),
    },
  };
  w.speechSynthesis = { speak() {}, cancel() {}, getVoices: () => [] };
  run(fixturesSource);
  const fx = w.__LOLCOMPANION_PREVIEW_FIXTURES__;
  for (const name of OVERLAY_CHAIN) {
    if (name === "overlay.js") {
      run("LolData.load = () => {};");
      w.LolData.items = w.LolData.normalizeItemData(catalog.dataDragon, null, catalog.dataDragon.version, "en_US").items;
    }
    run(sources[name] + (name === "shared.js" ? "\nwindow.LolData = LolData;" : name === "i18n.js" ? "\nwindow.I18N = I18N;" : ""));
  }
  const $ = (sel) => w.document.querySelector(sel);
  const $$ = (sel) => [...w.document.querySelectorAll(sel)];
  const live = (options = {}) => { const payload = fx.jungleRouteLive({ observedAtUnixMs: clock.wall, ...options }); emit("live", payload); return payload; };
  return {
    w, run, fx, clock, advance, emit, live, calls, values, writes, routeRequests, $, $$, setValue,
    setHidden(value) { hidden = value; w.document.dispatchEvent(new w.Event("visibilitychange")); },
    answer(index, response) { routeRequests[index].resolve(response); return settle(); },
    count: (command) => calls.filter((c) => c.command === command).length,
    panel: () => $("#jungle-route"), layer: () => $("#jungle-route-minimap"),
    rows: () => $$("#jungle-route .jungle-route__step").map((li) => Number(li.dataset.campId)),
    dots: () => $$("#jungle-route-minimap .jungle-route__dot"),
    shown() { return this.panel().hidden === false && this.rows().length > 0; },
    close() { w.dispatchEvent(new w.Event("pagehide")); w.close(); },
  };
}
const on = (extra = {}) => ({ storage: { jungleRoute_v1: "1", overlayHold_v1: always, ...extra } });
const okBlue = (fx) => JSON.parse(JSON.stringify(fx.jungleRouteResponses.LeeSin.blue));
const okRed = (fx) => JSON.parse(JSON.stringify(fx.jungleRouteResponses.LeeSin.red));
function assertCleared(h, message) {
  assert.equal(h.panel().hidden, true, `${message}: panel hidden`);
  assert.equal(h.rows().length, 0, `${message}: no list`);
  assert.equal(h.layer().hidden, true, `${message}: layer hidden`);
  assert.equal(h.dots().length, 0, `${message}: no markers`);
}

// ---------------------------------------------------------------------------
test("real boot chain loads jungle-route.js after the W2 renderers and before tracker/overlay; main loads no route controller", async () => {
  const at = (name) => OVERLAY_CHAIN.indexOf(name);
  assert.ok(at("dom.js") >= 0 && at("minimap-geometry.js") > at("dom.js"));
  assert.ok(at("jungle-route.js") > at("aram-heal-timers.js") && at("jungle-route.js") > at("minimap-geometry.js"));
  assert.ok(at("jungle-route.js") < at("jungle-tracker.js") && at("jungle-tracker.js") < at("overlay.js"));
  assert.equal(OVERLAY_CHAIN.at(-1), "overlay.js");
  assert.equal((await bootOrder("main")).includes("jungle-route.js"), false);
  assert.equal((await bootOrder("loadscreen")).includes("jungle-route.js"), false);
});

test("default off: no request, no hosts; confirmed opt-in starts exactly one request for own champion/side and renders 3 markers + 2 links", async () => {
  const h = boot({ storage: { overlayHold_v1: always } });
  try {
    await settle();
    h.live();
    assert.equal(h.count("get_jungle_route"), 0, "default off sends nothing");
    assertCleared(h, "default off");
    // Bestätigtes app-storage-changed (Opt-in) startet ohne nächsten Live-Tick.
    h.setValue("jungleRoute_v1", "1");
    assert.equal(h.count("get_jungle_route"), 1);
    assert.deepEqual(h.routeRequests[0].args, { championKey: "LeeSin", side: "blue" });
    assertCleared(h, "loading shows nothing");
    await h.answer(0, okBlue(h.fx));
    assert.deepEqual(h.rows(), [4, 3, 13]);
    assert.equal(h.dots().length, 3);
    assert.equal(h.$$("#jungle-route-minimap .jungle-route__link").length, 2);
    assert.equal(h.layer().getAttribute("aria-hidden"), "true");
    const text = h.panel().textContent;
    for (const key of ["jungleRoute.title", "jungleRoute.static", "jungleRoute.source"]) assert.ok(text.includes(h.w.I18N.t(key)), key);
    assert.ok(text.includes(h.w.I18N.t("jungleRoute.fetched").replace("{time}", new Date(1792108800000).toISOString())), "original source time");
    assert.ok(text.includes(`${h.w.I18N.t("jungleRoute.expected")} 1:45`) && text.includes("2:32"), "static expected times");
    assert.doesNotMatch(text, /done|erledigt|current|aktuell|✓/i);
    // Weitere Ticks derselben Identität fordern nichts neu an.
    for (let i = 1; i <= 3; i++) { h.advance(1000); h.live({ gameTime: 100 + i }); }
    assert.equal(h.count("get_jungle_route"), 1);
    assert.deepEqual(h.rows(), [4, 3, 13]);
    // Tracker unberührt: kein impliziter Opt-in, keine Trackerwrites.
    assert.equal(h.count("set_jungle_tracker_config"), 0);
    assert.equal(h.writes.includes("jungleTracker_v1"), false);
  } finally { h.close(); }
});

test("red side requests the CHAOS route and draws its own camps (not mirrored)", async () => {
  const h = boot(on());
  try {
    await settle();
    h.live({ side: "red" });
    assert.deepEqual(h.routeRequests[0].args, { championKey: "LeeSin", side: "red" });
    await h.answer(0, okRed(h.fx));
    assert.deepEqual(h.rows(), [10, 9, 14]);
  } finally { h.close(); }
});

test("off, master off and GameEnd clear immediately; late old answers never revive after Off→On", async () => {
  const h = boot(on());
  try {
    await settle();
    h.live();
    await h.answer(0, okBlue(h.fx));
    assert.ok(h.shown());
    // Off: sofort leer (auch ohne Live-Tick); alte Antwort einer neuen Anfrage bleibt stumm.
    h.setValue("jungleRoute_v1", "0");
    assertCleared(h, "off");
    h.setValue("jungleRoute_v1", "1");
    assert.equal(h.count("get_jungle_route"), 2, "On with a still-fresh context starts a new request");
    h.setValue("jungleRoute_v1", "0");
    await h.answer(1, okBlue(h.fx));
    assertCleared(h, "late answer after off");
    h.setValue("jungleRoute_v1", "1");
    assert.equal(h.count("get_jungle_route"), 3);
    await h.answer(2, okBlue(h.fx));
    assert.ok(h.shown());
    // Master aus über das echte overlay-control-Event.
    h.emit("overlay-control", { enabled: false, revision: 1 });
    assertCleared(h, "master off");
    h.emit("overlay-control", { enabled: true, revision: 2 });
    assert.equal(h.count("get_jungle_route"), 4);
    await h.answer(3, okBlue(h.fx));
    assert.ok(h.shown());
    // GameEnd beendet Identität und Darstellung.
    h.advance(1000);
    h.live({ gameTime: 101, events: [{ id: 99, name: "GameEnd", time: 101, dragon: "", inhib: "", killerTeam: null, inhibTeam: null, inhibLane: null }] });
    assertCleared(h, "game end");
  } finally { h.close(); }
});

test("session, side, champion, player key and clock rewind start a new identity; the old deferred answer is ignored", async () => {
  const h = boot(on());
  try {
    await settle();
    const base = h.live();
    const changes = [
      ["session", { sessionKey: "preview-jungle-route-other" }],
      ["side", { side: "red" }],
      ["champion", { players: base.players.map((p) => (p.isMe ? { ...p, championKey: "Diana", champion: "Diana" } : p)) }],
      ["playerKey", { players: base.players.map((p) => (p.isMe ? { ...p, key: "Other#EUW" } : p)) }],
    ];
    for (const [label, change] of changes) {
      const previous = h.routeRequests.length - 1; // ausstehende Anfrage der alten Identität
      h.advance(100);
      h.live(change);
      assert.equal(h.routeRequests.length, previous + 2, `${label} starts exactly one request`);
      await h.answer(previous, okBlue(h.fx));
      assertCleared(h, `${label}: superseded answer`);
      h.advance(100);
      h.live(); // zurück zur Ausgangsidentität: ebenfalls neue Generation
      const back = h.routeRequests.length - 1;
      assert.equal(back, previous + 2);
      await h.answer(back - 1, okBlue(h.fx));
      assertCleared(h, `${label}: answer of the changed identity is stale as well`);
      await h.answer(back, okBlue(h.fx));
      assert.deepEqual(h.rows(), [4, 3, 13], `${label}: only the current answer shows`);
    }
    // Rücksprung derselben Session invalidiert die Route.
    const fresh = h.count("get_jungle_route");
    assert.ok(h.shown());
    h.advance(100);
    h.live({ gameTime: 90 });
    assertCleared(h, "clock rewind");
    assert.equal(h.count("get_jungle_route"), fresh + 1, "rewind restarts once");
  } finally { h.close(); }
});

test("request rejection, unavailable and malformed answers show nothing and invent no route", async () => {
  for (const respond of [
    (r) => r.reject(new Error("offline")),
    (r) => r.resolve({ status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: null, steps: [] }),
    (r) => r.resolve({ status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs: 1792108800000, steps: [{ campId: 6, expectedTime: 90 }] }),
    (r) => r.resolve({ status: "ok", source: "other", fetchedAtUnixMs: 1792108800000, steps: [{ campId: 4, expectedTime: 90 }] }),
  ]) {
    const h = boot(on());
    try {
      await settle();
      h.live();
      respond(h.routeRequests[0]); await settle();
      assertCleared(h, "bad answer");
      h.advance(1000); h.live({ gameTime: 101 });
      assert.equal(h.count("get_jungle_route"), 1, "no retry loop for the same identity");
    } finally { h.close(); }
  }
});

test("1200 ms freshness clears without a new tick; an answer after expiry cannot show; timeout is gameTime > max+45, equality stays", async () => {
  const h = boot(on());
  try {
    await settle();
    h.live();
    await h.answer(0, okBlue(h.fx));
    assert.ok(h.shown());
    h.advance(1201);
    assertCleared(h, "stale live context");
    // Neuer frischer Tick derselben Identität zeigt denselben statischen Plan erneut.
    h.live({ gameTime: 101 });
    assert.ok(h.shown());
    // Antwort nach abgelaufener Frische.
    const late = boot(on());
    try {
      await settle();
      late.live();
      late.advance(1300);
      await late.answer(0, okBlue(late.fx));
      assertCleared(late, "answer after expiry");
    } finally { late.close(); }
    // Timeout: max Sollzeit 152 + 45 = 197 ist noch sichtbar, 198 nicht.
    h.live({ gameTime: 197 });
    assert.ok(h.shown(), "equality stays visible");
    h.advance(500);
    h.live({ gameTime: 198 });
    assertCleared(h, "after expected+45");
    assert.equal(h.count("get_jungle_route"), 1);
  } finally { h.close(); }
});

test("foreground, hold, move mode and visibility suppress immediately and return to the same static schedule", async () => {
  const h = boot({ storage: { jungleRoute_v1: "1", overlayHold_v1: JSON.stringify({ "jungle-route": { mode: "hold", key: "Tab" } }) } });
  try {
    await settle();
    h.live();
    await h.answer(0, okBlue(h.fx));
    assertCleared(h, "hold key up");
    h.emit("global-key", { key: "Tab", down: true });
    assert.deepEqual(h.rows(), [4, 3, 13]);
    h.emit("global-key", { key: "Tab", down: false });
    assertCleared(h, "hold released");
    h.setValue("overlayHold_v1", always);
    assert.ok(h.shown());
    h.advance(100);
    h.live({ hud: { gameForeground: false } });
    assertCleared(h, "not foreground");
    // Gemeinsamer W2-Livekontext: ohne gültige gameId gilt die Evidenz nicht.
    h.advance(100);
    h.live({ gameId: null });
    assertCleared(h, "invalid W2 live context");
    h.advance(100);
    h.live();
    assert.ok(h.shown());
    h.setHidden(true);
    assertCleared(h, "document hidden");
    h.setHidden(false);
    await settle();
    assert.ok(h.shown());
    h.emit("move-mode", { on: true });
    assert.equal(h.rows().length, 0, "no route while moving");
    assert.equal(h.dots().length, 0);
    assert.equal(h.panel().dataset.placeholder, "1", "neutral move placeholder belongs to the positioning system");
    assert.match(h.panel().textContent, new RegExp(h.w.I18N.t("jungleRoute.title")));
    h.advance(100); h.live();
    assert.equal(h.rows().length, 0, "live tick while moving keeps the route hidden");
    assert.equal(h.panel().dataset.placeholder, "1");
    h.emit("move-mode", { on: false });
    assert.deepEqual(h.rows(), [4, 3, 13]);
    assert.equal(h.count("get_jungle_route"), 1, "suppression never refetches");
  } finally { h.close(); }
});

test("mapNumber/mapId matrix: only numeric 11 with mapId === mapNumber requests and draws", async () => {
  const cases = [
    ["null", { mapNumber: null }], ["string", { mapNumber: "11" }], ["missing", { mapNumber: undefined }],
    ["map12/id11", { mapNumber: 12 }], ["map11/id12", { mapId: 12 }], ["map11/idString", { mapId: "11" }],
  ];
  for (const [label, change] of cases) {
    const h = boot(on());
    try {
      await settle();
      const payload = h.fx.jungleRouteLive({ observedAtUnixMs: h.clock.wall, ...change });
      if ("mapNumber" in change && change.mapNumber === undefined) delete payload.mapNumber;
      h.emit("live", payload);
      assert.equal(h.count("get_jungle_route"), 0, `${label}: no request`);
      assertCleared(h, label);
    } finally { h.close(); }
  }
  // Konsistente Map11 nach Konflikt startet normal.
  const h = boot(on());
  try {
    await settle();
    h.live({ mapNumber: 12 });
    h.advance(100);
    h.live();
    assert.equal(h.count("get_jungle_route"), 1);
    await h.answer(0, okBlue(h.fx));
    assert.ok(h.shown());
    // Späterer Konflikt in derselben Session verbirgt Request und Darstellung.
    h.advance(100);
    h.live({ mapNumber: "11" });
    assertCleared(h, "later conflict");
  } finally { h.close(); }
});

test("geometry: formula, user profile override, DPI and negative origin each applied exactly once; missing geometry keeps list + note", async () => {
  for (const [dpr, origin] of [[1, { x: 0, y: 0 }], [1.5, { x: -2560, y: -100 }]]) {
    const h = boot({ ...on(), dpr, origin });
    try {
      await settle();
      const client = { x: -2560, y: 0, width: 2560, height: 1440 };
      const payload = h.live({ hud: { gameClientRectPx: client } });
      await h.answer(0, okBlue(h.fx));
      const expect = (calibrations) => {
        const geometry = h.w.MinimapGeometry.resolveGeometry(payload, calibrations, { dpi: dpr });
        return [4, 3, 13].map((campId) => {
          const loc = h.w.JungleRoute.CAMP_LOCATORS[campId];
          const anchor = geometry.anchors[`jungle:${loc.id}`];
          const u = anchor ? anchor.x : loc.x / 14850, v = anchor ? anchor.y : 1 - loc.z / 14850;
          return [(client.x + geometry.physical.x + u * geometry.physical.width - origin.x) / dpr,
            (client.y + geometry.physical.y + v * geometry.physical.height - origin.y) / dpr];
        });
      };
      const actual = () => h.dots().map((d) => [Number(d.getAttribute("cx")), Number(d.getAttribute("cy"))]);
      const close = (a, b) => a.forEach((p, i) => p.forEach((n, j) => assert.ok(Math.abs(n - b[i][j]) < 1e-6, `${dpr}: ${n} vs ${b[i][j]}`)));
      assert.equal(h.w.MinimapGeometry.resolveGeometry(payload, {}, { dpi: dpr }).source, "formula");
      close(actual(), expect({}));
      // Nutzerprofil (T1.2-Key mit mapId, unverändert) hat Vorrang inklusive Anker.
      const key = h.w.MinimapGeometry.layoutKey(payload);
      assert.match(key, /^11:Default:/);
      const calibration = { [key]: { rect: { x: 2100, y: 1000, width: 400, height: 400 }, anchors: { "jungle:OrderRedBuff1": { x: 0.25, y: 0.75 } } } };
      h.setValue("minimapCalibration_v1", JSON.stringify(calibration));
      close(actual(), expect(calibration));
      assert.equal(h.$("#jungle-route .jungle-route__note"), null);
      // Ungültiges Nutzerprofil blockiert jeden Fallback: nur Liste + ehrlicher Hinweis.
      h.setValue("minimapCalibration_v1", JSON.stringify({ [key]: { rect: { x: -1, y: 0, width: 10, height: 10 }, anchors: {} } }));
      assert.deepEqual(h.rows(), [4, 3, 13]);
      assert.equal(h.layer().hidden, true); assert.equal(h.dots().length, 0);
      assert.equal(h.$("#jungle-route .jungle-route__note").textContent, h.w.I18N.t("jungleRoute.geometryMissing"));
    } finally { h.close(); }
  }
});

test("native minimap publish never carries route data and language change re-renders without a request", async () => {
  const h = boot({ storage: { jungleRoute_v1: "1", overlayHold_v1: always, timers_v1: "1" } });
  try {
    await settle();
    h.live({ evidenceBinding: { token: "native-w3" } });
    await h.answer(0, okBlue(h.fx));
    assert.ok(h.shown());
    for (let i = 1; i <= 2; i++) { h.advance(1000); h.live({ gameTime: 100 + i, evidenceBinding: { token: "native-w3" } }); }
    for (const call of h.calls.filter((c) => c.command === "publish_native_overlay_minimap")) {
      const text = JSON.stringify(call.args);
      assert.doesNotMatch(text, /route|LeeSin|junglePaths/i);
      for (const marker of call.args.frame.markers) assert.notEqual(marker.source, "jungle-route");
    }
    const requests = h.count("get_jungle_route");
    h.setValue("uiLang_v1", "de");
    assert.ok(h.panel().textContent.includes("Empfohlene Jungle-Route"));
    assert.ok(h.panel().textContent.includes("Sollzeit 1:45"));
    assert.equal(h.count("get_jungle_route"), requests);
  } finally { h.close(); }
});

test("pagehide disposes the single controller; a pending answer stays silent afterwards", async () => {
  const h = boot(on());
  await settle();
  h.live();
  const pending = h.routeRequests[0];
  h.w.dispatchEvent(new h.w.Event("pagehide"));
  pending.resolve(okBlue(h.fx));
  await settle();
  assertCleared(h, "after pagehide");
  // Die eine Instanz ist entsorgt: späte Commits und neue Beobachtungen bleiben wirkungslos.
  assert.equal(h.run("jungleRoute.get().status"), "disabled");
  h.live();
  assert.equal(h.count("get_jungle_route"), 1, "a disposed controller never requests again");
  h.w.close();
});

// ---- Mocks: gleiche Antwortsemantik wie jungle_route.rs ---------------------
function previewMock() {
  const dom = new JSDOM("<!doctype html><body></body>", { runScripts: "outside-only", url: "http://localhost/overlay.html?preview=ingame-jungle-route&liveFrozen" });
  const w = dom.window;
  w.structuredClone = structuredClone;
  let network = 0;
  w.fetch = async () => { network++; throw new Error("no network"); };
  runInContext(fixturesSource, dom.getInternalVMContext());
  runInContext(read("tools/preview/mock-bootstrap.js"), dom.getInternalVMContext());
  return { invoke: w.previewRuntime.invoke, fx: w.__LOLCOMPANION_PREVIEW_FIXTURES__, w, network: () => network };
}
function standaloneMock() {
  const context = createContext({
    window: { addEventListener() {}, open() { return null; } }, localStorage: { getItem: () => null, setItem() {} },
    location: { search: "" }, URLSearchParams, console, Date, structuredClone, setTimeout() {}, setInterval() {},
    fetch: () => { throw new Error("no network"); }, LolData: { version: null, loadMeta() {} },
  });
  runInContext(read("tools/standalone/backend.js"), context);
  return { invoke: context.window.__TAURI__.core.invoke };
}
const plain = (v) => JSON.parse(JSON.stringify(v));

for (const [name, make] of [["preview", previewMock], ["standalone", standaloneMock]]) {
  test(`${name} get_jungle_route: exact camelCase shape per championKey/side, unavailable for unknown, rejection for bad side`, async () => {
    const mock = make();
    const blue = plain(await mock.invoke("get_jungle_route", { championKey: "LeeSin", side: "blue" }));
    assert.deepEqual(blue, { status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs: 1792108800000,
      steps: [{ campId: 4, expectedTime: 105 }, { campId: 3, expectedTime: 119 }, { campId: 13, expectedTime: 152 }] });
    const red = plain(await mock.invoke("get_jungle_route", { championKey: "LeeSin", side: "red" }));
    assert.deepEqual(red.steps.map((s) => s.campId), [10, 9, 14]);
    const unavailable = { status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: null, steps: [] };
    for (const championKey of ["leesin", "Lee Sin", "Lee-Sin", "", "A".repeat(65), "Diana"]) {
      assert.deepEqual(plain(await mock.invoke("get_jungle_route", { championKey, side: "blue" })), unavailable, String(championKey));
    }
    // Wie die Tauri-Argumentdeserialisierung (champion_key: String): Nicht-Strings scheitern.
    for (const championKey of [7, null, undefined]) {
      await assert.rejects(Promise.resolve().then(() => mock.invoke("get_jungle_route", { championKey, side: "blue" })), /championKey/, String(championKey));
    }
    for (const side of ["Blue", "ORDER", "100", "", null, undefined]) {
      await assert.rejects(Promise.resolve().then(() => mock.invoke("get_jungle_route", { championKey: "LeeSin", side })), String(side));
    }
    // Unabhängige Kopie: Mutation einer Antwort ändert keine spätere.
    const first = await mock.invoke("get_jungle_route", { championKey: "LeeSin", side: "blue" });
    first.steps.length = 0;
    assert.equal((await mock.invoke("get_jungle_route", { championKey: "LeeSin", side: "blue" })).steps.length, 3);
    if (mock.network) assert.equal(mock.network(), 0, "mock transport never fetches");
    // Fullscreen-Commands behalten ihre Semantik (keine pauschalen Erfolge).
    assert.equal(await mock.invoke("check_game_config"), false);
    assert.equal(await mock.invoke("get_game_window_mode"), 2);
    assert.equal(await mock.invoke("set_borderless_windowed"), false);
    assert.equal(await mock.invoke("restore_game_config"), null);
  });
}

test("route preview scenarios carry the full W2 live shape with one own LeeSin+Smite on consistent Map11; only they seed the opt-in", () => {
  const { fx } = previewMock();
  for (const [scenario, team] of [["ingame-jungle-route", "ORDER"], ["ingame-jungle-route-red", "CHAOS"]]) {
    const entry = fx.scenarios[scenario].find(([event]) => event === "live")[1];
    const live = entry({ nowMs: 123, gameTime: 100 });
    assert.equal(live.mapNumber, 11); assert.equal(live.mapId, 11); assert.equal(live.inGame, true);
    assert.equal(live.observedAtUnixMs, 123); assert.equal(live.gameTime, 100);
    assert.ok(live.gameId > 0 && live.sessionKey);
    assert.equal(live.hud.gameForeground, true); assert.equal(live.mapTerrain, "Default");
    const mine = live.players.filter((p) => p.isMe);
    assert.equal(mine.length, 1);
    assert.equal(mine[0].team, team); assert.equal(mine[0].championKey, "LeeSin");
    assert.ok(mine[0].spells.some((s) => s.includes("SummonerSmite")) && mine[0].spells.some((s) => s.includes("SummonerFlash")));
    assert.equal(live.players.filter((p) => p.championKey === "LeeSin").length, 1, "no duplicate pick");
    assert.ok(live.players.every((p) => p.team === "ORDER" || p.team === "CHAOS"));
    for (const key of ["evidenceBinding", "events", "abilities", "inventory", "timerHistoryComplete"]) assert.ok(key in live, key);
    assert.equal(fx.storageSeeds[scenario].jungleRoute_v1, "1");
    assert.equal(JSON.parse(fx.storageSeeds[scenario].overlayHold_v1)["jungle-route"].mode, "always");
    assert.equal("jungleTracker_v1" in fx.storageSeeds[scenario], false, "no tracker opt-in");
  }
  for (const [scenario, seeds] of Object.entries(fx.storageSeeds)) {
    if (!scenario.startsWith("ingame-jungle-route")) assert.equal("jungleRoute_v1" in seeds, false, scenario);
  }
});
