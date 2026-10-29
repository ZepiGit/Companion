// Tests for ui/jungle-route.js: state machine with an injected provider and
// renderer in jsdom (real dom.js and minimap-geometry.js). No network, no real timers:
// the Unix and monotonic clocks and the responses (deferred promises) are injected.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import test from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";

const here = dirname(fileURLToPath(import.meta.url));
const read = name => readFileSync(join(here, "..", name), "utf8");
const DOM_SRC = read("dom.js");
const GEO_SRC = read("minimap-geometry.js");
const ROUTE_SRC = read("jungle-route.js");
const CSS_SRC = read("jungle-route.css");

// Objects come from the jsdom realm, so prototypes differ; only the contents are compared.
const same = (actual, expected, message) => assert.deepStrictEqual(JSON.parse(JSON.stringify(actual)), JSON.parse(JSON.stringify(expected)), message);

const FETCHED = 1_700_000_000_000;
const flush = () => new Promise(resolve => setImmediate(resolve));


function boot() {
  const dom = new JSDOM(
    '<!doctype html><body><div id="jungler"></div><div id="tracker-heat" class="ov-jungler-heatmap"></div>'
    + '<div id="jungle-route" hidden></div><div id="jungle-route-minimap" hidden></div></body>',
    { runScripts: "outside-only", url: "https://tauri.localhost/" });
  const { window } = dom;
  window.eval(DOM_SRC);
  window.eval(GEO_SRC);
  window.eval(ROUTE_SRC);
  const doc = window.document;
  return { window, doc, JungleRoute: window.JungleRoute, panel: doc.getElementById("jungle-route"),
    layer: doc.getElementById("jungle-route-minimap"), jungler: doc.getElementById("jungler"),
    heat: doc.getElementById("tracker-heat") };
}
const { JungleRoute } = boot();

function makeClock() {
  const c = { unix: 1_800_000_000_000, mono: 5000 };
  c.nowUnixMs = () => c.unix;
  c.nowMonoMs = () => c.mono;
  c.advance = ms => { c.unix += ms; c.mono += ms; };
  return c;
}

function deferred() {
  let resolve, reject;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

function makeProvider() {
  const calls = [];
  const fetchRoute = args => {
    const d = deferred();
    calls.push({ args: JSON.parse(JSON.stringify(args)), ...d });
    return d.promise;
  };
  return { calls, fetchRoute };
}

const ok = (steps, fetchedAtUnixMs = FETCHED) => ({ status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs, steps });
const unavailable = (fetchedAtUnixMs = null) => ({ status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs, steps: [] });
const LEE_BLUE = [{ campId: 4, expectedTime: 105 }, { campId: 3, expectedTime: 119 }, { campId: 13, expectedTime: 152 }];
const LEE_RED = [{ campId: 10, expectedTime: 105 }, { campId: 9, expectedTime: 119 }, { campId: 14, expectedTime: 152 }];

function player(o = {}) {
  return { key: "Me#EUW", isMe: true, championKey: "LeeSin", team: "ORDER", position: "JUNGLE",
    spells: ["SummonerFlash", "SummonerSmite"], ...o };
}
function liveAt(clock, o = {}) {
  return { inGame: true, sessionKey: "lcd:42:1", gameTime: 100, mode: "RIFT", mapNumber: 11, mapId: 11,
    mapTerrain: "Default", observedAtUnixMs: clock.unix, events: [],
    players: [player(), { key: "Enemy#EUW", isMe: false, championKey: "Diana", team: "CHAOS", spells: ["SummonerSmite", "SummonerFlash"] }],
    hud: { gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 }, gameForeground: true, flipMinimap: false,
      minimapScaleMilli: 1000, globalScaleMilli: 1000 }, ...o };
}
const deepFreeze = v => {
  if (v && typeof v === "object" && !Object.isFrozen(v)) { Object.freeze(v); for (const k of Object.keys(v)) deepFreeze(v[k]); }
  return v;
};
const ON = { enabled: true, masterEnabled: true };

function setup() {
  const clock = makeClock(), provider = makeProvider();
  const ctrl = JungleRoute.create({ fetchRoute: provider.fetchRoute, nowUnixMs: clock.nowUnixMs, nowMonoMs: clock.nowMonoMs });
  const changes = [];
  ctrl.onChange(() => changes.push(ctrl.get().status));
  return { clock, provider, ctrl, changes, live: (o, mePatch) => {
    const l = liveAt(clock, o);
    if (mePatch) l.players = [player(mePatch), ...l.players.slice(1)];
    return l;
  } };
}
async function ready(s, steps = LEE_BLUE, livePatch) {
  s.ctrl.observe(s.live(livePatch), ON);
  s.provider.calls[s.provider.calls.length - 1].resolve(ok(steps));
  await flush();
  assert.equal(s.ctrl.get().status, "ready");
}


test("loading the script has no side effects and exports a frozen API", () => {
  const touched = [];
  const poison = name => () => { touched.push(name); throw new Error(`${name} at load`); };
  const window = {};
  const context = vm.createContext({
    window, setTimeout: poison("setTimeout"), setInterval: poison("setInterval"),
    requestAnimationFrame: poison("raf"), fetch: poison("fetch"), invoke: poison("invoke"),
    performance: { now: poison("performance.now") }, Date: { now: poison("Date.now") },
    get AppStorage() { touched.push("AppStorage"); throw new Error("storage"); },
    get __TAURI__() { touched.push("tauri"); throw new Error("tauri"); },
  });
  vm.runInContext(ROUTE_SRC, context);
  same(touched, []);
  const api = window.JungleRoute;
  assert.ok(Object.isFrozen(api));
  same(Object.keys(api).sort(), ["CAMP_LOCATORS", "create", "render", "ttlMs"]);
  assert.equal(api.ttlMs, 1200);
  assert.ok(Object.isFrozen(api.CAMP_LOCATORS));
  for (const loc of Object.values(api.CAMP_LOCATORS)) assert.ok(Object.isFrozen(loc));
});

test("create requires an injected provider and keeps controllers independent", () => {
  assert.throws(() => JungleRoute.create({}), { name: "TypeError" });
  const a = setup(), b = setup();
  a.ctrl.observe(a.live(), ON);
  assert.equal(a.provider.calls.length, 1);
  assert.equal(b.provider.calls.length, 0);
  assert.equal(b.ctrl.get().status, "disabled");
});

test("all twelve camp locators carry the real Riot positions without tracker indices", () => {
  const L = JungleRoute.CAMP_LOCATORS;
  const expected = {
    1: ["OrderBlueBuff1", 3821.488525, 7901.054199, "minimap.blueBuff"],
    2: ["OrderWolves1", 3780.627930, 6443.983887, "minimap.wolves"],
    3: ["OrderVultures1", 6706.678223, 5521.043945, "minimap.raptors"],
    4: ["OrderRedBuff1", 7765.244141, 4020.187012, "minimap.redBuff"],
    5: ["OrderGolems1", 8482.470703, 2705.947998, "minimap.krugs"],
    7: ["ChaosBlueBuff1", 11031.728516, 6990.844238, "minimap.blueBuff"],
    8: ["ChaosWolves1", 11008.152344, 8387.408203, "minimap.wolves"],
    9: ["ChaosVultures1", 7986.997070, 9471.388672, "minimap.raptors"],
    10: ["ChaosRedBuff1", 7101.869141, 10900.546875, "minimap.redBuff"],
    11: ["ChaosGolems1", 6317.092285, 12146.458008, "minimap.krugs"],
    13: ["OrderOwlBear", 2110.627930, 8450.984375, "minimap.gromp"],
    14: ["ChaosOwlBear", 12703.628906, 6443.983887, "minimap.gromp"],
  };
  same(Object.keys(L).map(Number).sort((a, b) => a - b), Object.keys(expected).map(Number));
  for (const [campId, [id, x, z, labelKey]] of Object.entries(expected)) {
    same({ ...L[campId] }, { id, x, z, labelKey });
    assert.ok(!id.startsWith("jungle:"));
  }
});


test("Lee Sin requests the matching side and returns the source route unchanged", async () => {
  const blue = setup();
  blue.ctrl.observe(blue.live(), ON);
  same(blue.provider.calls.map(c => c.args), [{ championKey: "LeeSin", side: "blue" }]);
  assert.equal(blue.ctrl.get().status, "loading");
  blue.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  const snap = blue.ctrl.get();
  assert.equal(snap.status, "ready");
  same(snap.steps, LEE_BLUE);
  assert.equal(snap.fetchedAtUnixMs, FETCHED);
  assert.equal(snap.source, "blitz-junglePaths");
  same([snap.sessionKey, snap.playerKey, snap.championKey, snap.side, snap.gameTime],
    ["lcd:42:1", "Me#EUW", "LeeSin", "blue", 100]);

  const red = setup();
  red.ctrl.observe(red.live({}, { team: "CHAOS" }), ON);
  same(red.provider.calls[0].args, { championKey: "LeeSin", side: "red" });
  red.provider.calls[0].resolve(ok(LEE_RED));
  await flush();
  same(red.ctrl.get().steps, LEE_RED);
});

test("a six step Diana route is kept as delivered, without mirroring or rank correction", async () => {
  const six = [[1, 90], [2, 120], [3, 150], [4, 180], [5, 210], [13, 240]].map(([campId, expectedTime]) => ({ campId, expectedTime }));
  const s = setup();
  await (async () => { s.ctrl.observe(s.live({}, { championKey: "Diana", team: "CHAOS" }), ON); })();
  same(s.provider.calls[0].args, { championKey: "Diana", side: "red" });
  s.provider.calls[0].resolve(ok(six));
  await flush();
  same(s.ctrl.get().steps, six);
});

test("get returns an independent copy and observe never mutates its input", async () => {
  const s = setup();
  const live = deepFreeze(s.live());
  const gates = deepFreeze({ ...ON });
  s.ctrl.observe(live, gates);
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  const a = s.ctrl.get();
  a.steps.push({ campId: 1, expectedTime: 1 });
  a.steps[0].expectedTime = 999;
  same(s.ctrl.get().steps, LEE_BLUE);
});


test("admission accepts any own SummonerSmite variant and does not require the jungle position", () => {
  for (const spells of [["SummonerSmite", "SummonerFlash"], ["SummonerFlash", "SummonerSmite"],
    ["SummonerSmiteAvatarOffensive", "SummonerFlash"], ["SummonerFlash", "SummonerSmitePlayerGanker"]]) {
    for (const position of ["JUNGLE", "TOP", "", undefined]) {
      const s = setup();
      s.ctrl.observe(s.live({}, { spells, position }), ON);
      assert.equal(s.provider.calls.length, 1, `${spells} ${position}`);
    }
  }
});

test("admission rejects everything that is not an exactly proven own Smite identity", () => {
  const mutations = {
    "smite only on an enemy": l => { l.players[0].spells = ["SummonerFlash", "SummonerHeal"]; },
    "lowercase key": l => { l.players[0].spells = ["summonersmite", "SummonerFlash"]; },
    "display name": l => { l.players[0].spells = ["Smite", "Strafen"]; },
    "numeric spell id": l => { l.players[0].spells = [11, 4]; },
    "spells not an array": l => { l.players[0].spells = "SummonerSmite"; },
    "three positions": l => { l.players[0].spells = ["SummonerSmite", "SummonerFlash", "SummonerHeal"]; },
    "one position": l => { l.players[0].spells = ["SummonerSmite"]; },
    "null spells": l => { l.players[0].spells = [null, null]; },
    "no isMe": l => { l.players[0].isMe = false; },
    "isMe truthy string": l => { l.players[0].isMe = "true"; },
    "two isMe": l => { l.players[1].isMe = true; },
    "empty player key": l => { l.players[0].key = ""; },
    "missing player key": l => { delete l.players[0].key; },
    "empty champion": l => { l.players[0].championKey = ""; },
    "null champion": l => { l.players[0].championKey = null; },
    "localized champion": l => { l.players[0].championKey = "Lee Sin"; },
    "non ascii champion": l => { l.players[0].championKey = "Kha'Zix"; },
    "65 char champion": l => { l.players[0].championKey = "A".repeat(65); },
    "number champion": l => { l.players[0].championKey = 64; },
    "empty team": l => { l.players[0].team = ""; },
    "unknown team": l => { l.players[0].team = "NEUTRAL"; },
    "lowercase team": l => { l.players[0].team = "order"; },
    "players not an array": l => { l.players = {}; },
    "inGame false": l => { l.inGame = false; },
    "empty session": l => { l.sessionKey = ""; },
    "number session": l => { l.sessionKey = 42; },
    "negative game time": l => { l.gameTime = -1; },
    "string game time": l => { l.gameTime = "100"; },
    "NaN game time": l => { l.gameTime = NaN; },
    "game ended": l => { l.events = [{ name: "GameStart" }, { name: "GameEnd" }]; },
    "no observedAt": l => { delete l.observedAtUnixMs; },
  };
  for (const [name, mutate] of Object.entries(mutations)) {
    const s = setup();
    const l = s.live();
    mutate(l);
    s.ctrl.observe(l, ON);
    assert.equal(s.provider.calls.length, 0, name);
    assert.equal(s.ctrl.get().status, "waiting_game", name);
    same(s.ctrl.get().steps, [], name);
  }
});

test("only Map 11 with a numeric mapNumber that agrees with mapId is admitted", () => {
  const cases = [
    [{ mapNumber: 11, mapId: 11 }, true],
    [{ mapNumber: 11, mapId: 11, mode: "ARAM" }, true],
    [{ mapNumber: null, mapId: 11 }, false],
    [{ mapNumber: undefined, mapId: 11 }, false],
    [{ mapNumber: "11", mapId: 11 }, false],
    [{ mapNumber: 11, mapId: "11" }, false],
    [{ mapNumber: "11", mapId: "11" }, false],
    [{ mapNumber: 11, mapId: 12 }, false],
    [{ mapNumber: 12, mapId: 11 }, false],
    [{ mapNumber: 12, mapId: 12 }, false],
    [{ mapNumber: 11, mapId: undefined }, false],
    [{ mapNumber: 11, mapId: null }, false],
    [{ mapNumber: null, mapId: null, mode: "RIFT" }, false],
    [{ mapNumber: undefined, mapId: 11, mode: "RIFT" }, false],
    [{ mapNumber: 12, mapId: 11, mode: "RIFT" }, false],
  ];
  for (const [patch, admitted] of cases) {
    const s = setup();
    const l = s.live();
    Object.assign(l, patch);
    s.ctrl.observe(l, ON);
    assert.equal(s.provider.calls.length, admitted ? 1 : 0, JSON.stringify(patch));
    assert.equal(s.ctrl.get().status, admitted ? "loading" : "waiting_game", JSON.stringify(patch));
  }
});

test("both gates must be exactly true, otherwise state and request are dropped", async () => {
  for (const gates of [{ enabled: false, masterEnabled: true }, { enabled: true, masterEnabled: false },
    { enabled: 1, masterEnabled: true }, { enabled: true, masterEnabled: "true" }, {}, null]) {
    const s = setup();
    s.ctrl.observe(s.live(), gates);
    assert.equal(s.provider.calls.length, 0);
    assert.equal(s.ctrl.get().status, "disabled");
  }
  const s = setup();
  await ready(s);
  s.ctrl.observe(s.live(), { enabled: false, masterEnabled: true });
  const snap = s.ctrl.get();
  assert.equal(snap.status, "disabled");
  same([snap.steps, snap.sessionKey, snap.championKey, snap.fetchedAtUnixMs, snap.gameTime], [[], null, null, null, null]);
});

test("initial, disabled and waiting snapshots are empty with a constant source", () => {
  const s = setup();
  for (const snap of [s.ctrl.get()]) {
    same(snap, { status: "disabled", sessionKey: null, playerKey: null, championKey: null, side: null,
      source: "blitz-junglePaths", fetchedAtUnixMs: null, gameTime: null, steps: [] });
  }
  s.ctrl.observe(null, ON);
  same(s.ctrl.get(), { status: "waiting_game", sessionKey: null, playerKey: null, championKey: null, side: null,
    source: "blitz-junglePaths", fetchedAtUnixMs: null, gameTime: null, steps: [] });
});


test("one request per tuple and 1 s ticks are deduplicated", async () => {
  const s = setup();
  for (let i = 0; i < 4; i++) { s.ctrl.observe(s.live({ gameTime: 100 + i }), ON); s.clock.advance(1000); }
  assert.equal(s.provider.calls.length, 1);
  assert.equal(s.ctrl.get().status, "loading");
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  for (let i = 0; i < 4; i++) { s.ctrl.observe(s.live({ gameTime: 110 + i }), ON); s.clock.advance(1000); }
  assert.equal(s.provider.calls.length, 1);
  assert.equal(s.ctrl.get().status, "ready");
  assert.equal(s.ctrl.get().gameTime, 113);
});

test("a new session, champion, side, player key or clock rewind invalidates the route", async () => {
  const variants = {
    session: s => s.live({ sessionKey: "lcd:43:1" }),
    champion: s => s.live({}, { championKey: "Diana" }),
    side: s => s.live({}, { team: "CHAOS" }),
    playerKey: s => s.live({}, { key: "Other#EUW" }),
    rewind: s => s.live({ gameTime: 40 }),
  };
  for (const [name, next] of Object.entries(variants)) {
    const s = setup();
    await ready(s);
    s.clock.advance(1000);
    s.ctrl.observe(next(s), ON);
    assert.equal(s.provider.calls.length, 2, name);
    const snap = s.ctrl.get();
    assert.equal(snap.status, "loading", name);
    same(snap.steps, [], name);
    assert.equal(snap.fetchedAtUnixMs, null, name);
  }
});

test("a late answer for session A never shows in session B", async () => {
  const s = setup();
  s.ctrl.observe(s.live(), ON);
  s.clock.advance(1000);
  s.ctrl.observe(s.live({ sessionKey: "lcd:43:1" }), ON);
  assert.equal(s.provider.calls.length, 2);
  s.provider.calls[0].resolve(ok(LEE_RED));
  await flush();
  assert.equal(s.ctrl.get().status, "loading");
  same(s.ctrl.get().steps, []);
  s.provider.calls[1].resolve(ok(LEE_BLUE));
  await flush();
  same(s.ctrl.get().steps, LEE_BLUE);
  assert.equal(s.ctrl.get().sessionKey, "lcd:43:1");
});

test("a late answer after Off then On is ignored even for the same champion and side", async () => {
  const s = setup();
  s.ctrl.observe(s.live(), ON);
  s.ctrl.observe(s.live(), { enabled: false, masterEnabled: true });
  s.ctrl.observe(s.live(), ON);
  assert.equal(s.provider.calls.length, 2);
  s.provider.calls[0].resolve(ok(LEE_RED));
  await flush();
  assert.equal(s.ctrl.get().status, "loading");
  same(s.ctrl.get().steps, []);
  s.provider.calls[1].resolve(ok(LEE_BLUE));
  await flush();
  same(s.ctrl.get().steps, LEE_BLUE);
});

test("turning the preference on again never revives stale live evidence", async () => {
  const s = setup();
  const l = s.live();
  s.ctrl.observe(l, ON);
  s.ctrl.observe(l, { enabled: false, masterEnabled: true });
  s.clock.advance(1201);
  s.ctrl.observe(l, ON);          // same old live object, no new tick
  assert.equal(s.provider.calls.length, 1);
  assert.equal(s.ctrl.get().status, "waiting_game");
  s.ctrl.observe(s.live(), ON);    // new fresh tick
  assert.equal(s.provider.calls.length, 2);
});

test("Off→On replay with fresh source time but old arrival stays waiting and does not refetch", async () => {
  const s = setup();
  const l = s.live();
  s.ctrl.observe(l, ON);
  s.ctrl.observe(l, { enabled: false, masterEnabled: true });
  s.clock.mono += 1201; // only the arrival ages; observedAtUnixMs stays fresh at the source
  s.ctrl.observe(l, ON);
  assert.equal(s.provider.calls.length, 1);
  assert.equal(s.ctrl.get().status, "waiting_game");
  same(s.ctrl.get().steps, []);
});

test("a replay of the same live tuple and source time does not renew arrival or notify", async () => {
  const s = setup();
  const l = s.live();
  s.ctrl.observe(l, ON);
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  const before = s.changes.length;
  s.clock.advance(1000);
  s.ctrl.observe(l, ON);
  s.ctrl.observe(l, ON);
  assert.equal(s.changes.length, before);
  s.clock.advance(300);           // monotonic age 1300 > 1200 despite the replay
  assert.equal(s.ctrl.get().status, "waiting_game");
  same(s.ctrl.get().steps, []);
});

test("stale, future and old-arrival live evidence is not admitted or shown", async () => {
  const stale = setup();
  stale.ctrl.observe(stale.live({ observedAtUnixMs: stale.clock.unix - 1201 }), ON);
  assert.equal(stale.provider.calls.length, 0);

  const edge = setup();
  edge.ctrl.observe(edge.live({ observedAtUnixMs: edge.clock.unix - 1200 }), ON);
  assert.equal(edge.provider.calls.length, 1);

  const future = setup();
  future.ctrl.observe(future.live({ observedAtUnixMs: future.clock.unix + 1 }), ON);
  assert.equal(future.provider.calls.length, 0);

  const mono = setup();
  await ready(mono);
  mono.clock.mono += 1200;
  assert.equal(mono.ctrl.get().status, "ready");
  mono.clock.mono += 1;
  assert.equal(mono.ctrl.get().status, "waiting_game");
  same(mono.ctrl.get().steps, []);

  const wall = setup();
  await ready(wall);
  wall.clock.unix += 1201;
  assert.equal(wall.ctrl.get().status, "waiting_game");
  wall.clock.unix = wall.clock.mono + 1_800_000_000_000 - 5000 - 5;   // clock error: source is in the future
  assert.equal(wall.ctrl.get().status, "waiting_game");
});

test("get() freshness gating does not change the finished session identity", async () => {
  const s = setup();
  await ready(s);
  s.clock.advance(1500);
  assert.equal(s.ctrl.get().status, "waiting_game");
  s.clock.advance(-1500);
  assert.equal(s.ctrl.get().status, "ready");
  s.clock.advance(1000);
  s.ctrl.observe(s.live({ gameTime: 101 }), ON);
  assert.equal(s.provider.calls.length, 1);
  assert.equal(s.ctrl.get().status, "ready");
});

test("an answer that arrives after the live evidence expired is dropped and a fresh tick may request again", async () => {
  const s = setup();
  s.ctrl.observe(s.live(), ON);
  s.clock.advance(1300);
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  assert.equal(s.ctrl.get().status, "waiting_game");
  same(s.ctrl.get().steps, []);
  s.ctrl.observe(s.live({ gameTime: 101 }), ON);
  assert.equal(s.provider.calls.length, 2);
  assert.equal(s.ctrl.get().status, "loading");
  s.provider.calls[1].resolve(ok(LEE_BLUE));
  await flush();
  assert.equal(s.ctrl.get().status, "ready");
});

test("an answer is dropped when the gates turned off meanwhile", async () => {
  const s = setup();
  s.ctrl.observe(s.live(), ON);
  s.ctrl.observe(s.live(), { enabled: true, masterEnabled: false });
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  assert.equal(s.ctrl.get().status, "disabled");
  same(s.ctrl.get().steps, []);
});

test("reset clears everything until the next observe and ignores pending answers", async () => {
  const s = setup();
  s.ctrl.observe(s.live(), ON);
  s.ctrl.reset();
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  same(s.ctrl.get(), { status: "disabled", sessionKey: null, playerKey: null, championKey: null, side: null,
    source: "blitz-junglePaths", fetchedAtUnixMs: null, gameTime: null, steps: [] });
  s.ctrl.observe(s.live({ gameTime: 101 }), ON);
  assert.equal(s.provider.calls.length, 2);
});

test("dispose invalidates requests, empties listeners and is idempotent", async () => {
  const s = setup();
  s.ctrl.observe(s.live(), ON);
  const before = s.changes.length;
  s.ctrl.dispose();
  s.ctrl.dispose();
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  assert.equal(s.changes.length, before);
  assert.equal(s.ctrl.get().status, "disabled");
  s.ctrl.observe(s.live({ sessionKey: "x" }), ON);
  assert.equal(s.provider.calls.length, 1);
  const late = s.ctrl.onChange(() => assert.fail("disposed controller must not notify"));
  late();
  late();
});

test("onChange fires synchronously on real changes and its disposer is idempotent", async () => {
  const s = setup();
  let n = 0;
  const off = s.ctrl.onChange(() => { n += 1; });
  s.ctrl.observe(s.live(), ON);          // loading
  assert.equal(n, 1);
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  assert.equal(n, 2);                    // ready
  s.clock.advance(1000);
  s.ctrl.observe(s.live({ gameTime: 101 }), ON);
  assert.equal(n, 3);                    // gameTime changed
  off(); off();
  s.ctrl.reset();
  assert.equal(n, 3);
});


test("provider failures and invalid answers become unavailable without a route or a request storm", async () => {
  const bad = {
    unavailable: unavailable(FETCHED),
    "ok with no steps": ok([]),
    "ok with null steps": ok(null),
    "unknown camp id": ok([{ campId: 6, expectedTime: 90 }]),
    "string camp id": ok([{ campId: "4", expectedTime: 90 }]),
    "fractional camp id": ok([{ campId: 4.5, expectedTime: 90 }]),
    "negative time": ok([{ campId: 4, expectedTime: -1 }]),
    "NaN time": ok([{ campId: 4, expectedTime: NaN }]),
    "missing time": ok([{ campId: 4 }]),
    "one bad step spoils all": ok([{ campId: 4, expectedTime: 90 }, { campId: 99, expectedTime: 100 }]),
    "ok without fetch time": ok(LEE_BLUE, null),
    "fractional fetch time": ok(LEE_BLUE, 1.5),
    "unrepresentable fetch time": ok(LEE_BLUE, 8_640_000_000_000_001),
    "foreign source": { ...ok(LEE_BLUE), source: "other" },
    "unknown status": { ...ok(LEE_BLUE), status: "stale" },
    null: null,
    string: "route",
    array: [],
  };
  for (const [name, response] of Object.entries(bad)) {
    const s = setup();
    s.ctrl.observe(s.live(), ON);
    s.provider.calls[0].resolve(response);
    await flush();
    const snap = s.ctrl.get();
    assert.equal(snap.status, "unavailable", name);
    same(snap.steps, [], name);
    assert.equal(snap.fetchedAtUnixMs, name === "unavailable" ? FETCHED : null, name);
    for (let i = 0; i < 3; i++) { s.clock.advance(1000); s.ctrl.observe(s.live({ gameTime: 101 + i }), ON); }
    assert.equal(s.provider.calls.length, 1, name);
    assert.equal(s.ctrl.get().status, "unavailable", name);
  }
  const rejected = setup();
  rejected.ctrl.observe(rejected.live(), ON);
  rejected.provider.calls[0].reject(new Error("offline"));
  await flush();
  assert.equal(rejected.ctrl.get().status, "unavailable");
  const thrown = JungleRoute.create({ fetchRoute: () => { throw new Error("sync"); }, ...rejected.clock && { nowUnixMs: rejected.clock.nowUnixMs, nowMonoMs: rejected.clock.nowMonoMs } });
  thrown.observe(rejected.live(), ON);
  await flush();
  assert.equal(thrown.get().status, "unavailable");
});

test("an old route never survives a failure for the next tuple", async () => {
  const s = setup();
  await ready(s);
  s.clock.advance(1000);
  s.ctrl.observe(s.live({ sessionKey: "lcd:43:1" }), ON);
  s.provider.calls[1].reject(new Error("offline"));
  await flush();
  assert.equal(s.ctrl.get().status, "unavailable");
  same(s.ctrl.get().steps, []);
});

test("timeout is judged against the highest expected time plus 45 s", async () => {
  const route = [{ campId: 4, expectedTime: 160 }, { campId: 3, expectedTime: 120 }];
  const s = setup();
  s.ctrl.observe(s.live({ gameTime: 205 }), ON);
  s.provider.calls[0].resolve(ok(route));
  await flush();
  assert.equal(s.ctrl.get().status, "ready");
  same(s.ctrl.get().steps, route);
  s.clock.advance(1000);
  s.ctrl.observe(s.live({ gameTime: 205.001 }), ON);
  const snap = s.ctrl.get();
  assert.equal(snap.status, "timed_out");
  same(snap.steps, []);
  same([snap.sessionKey, snap.playerKey, snap.championKey, snap.side, snap.fetchedAtUnixMs, snap.gameTime],
    ["lcd:42:1", "Me#EUW", "LeeSin", "blue", FETCHED, 205.001]);
  for (let i = 0; i < 3; i++) { s.clock.advance(1000); s.ctrl.observe(s.live({ gameTime: 210 + i }), ON); }
  assert.equal(s.provider.calls.length, 1);
  assert.equal(s.ctrl.get().status, "timed_out");
});

test("a late answer that is already past its timeout is committed as timed_out", async () => {
  const s = setup();
  s.ctrl.observe(s.live({ gameTime: 400 }), ON);
  s.provider.calls[0].resolve(ok(LEE_BLUE));
  await flush();
  assert.equal(s.ctrl.get().status, "timed_out");
  same(s.ctrl.get().steps, []);
});


const LABELS = {
  "jungleRoute.title": "Recommended jungle route", "jungleRoute.static": "Static recommendation - no completion tracking",
  "jungleRoute.expected": "Expected", "jungleRoute.source": "Source: Blitz junglePaths",
  "jungleRoute.fetched": "Fetched (UTC): {time}", "jungleRoute.geometryMissing": "Minimap position unavailable",
  "minimap.blueBuff": "Blue buff", "minimap.wolves": "Wolves", "minimap.raptors": "Raptors",
  "minimap.redBuff": "Red buff", "minimap.krugs": "Krugs", "minimap.gromp": "Gromp",
};
const t = key => LABELS[key] ?? key;

function snapFor(live, steps, o = {}) {
  const me = live.players.find(p => p.isMe);
  return { status: "ready", sessionKey: live.sessionKey, playerKey: me.key, championKey: me.championKey,
    side: me.team === "ORDER" ? "blue" : "red", source: "blitz-junglePaths", fetchedAtUnixMs: FETCHED,
    gameTime: live.gameTime, steps: steps.map(x => ({ ...x })), ...o };
}
const geoFor = (w, live, calibrations = {}, dpi = 1) => w.MinimapGeometry.resolveGeometry(live, calibrations, { dpi });
const unit = (w, o = {}) => ({ live: liveAt({ unix: 1 }), geometry: null, origin: { x: 0, y: 0, scale: 1 }, visible: true,
  moving: false, t, ...o, w });

function renderCase(overrides = {}, steps = LEE_BLUE) {
  const h = boot();
  const clock = makeClock();
  const live = overrides.live ?? liveAt(clock);
  const geometry = "geometry" in overrides ? overrides.geometry : geoFor(h.window, live, {}, overrides.dpi ?? 1);
  const snap = overrides.snap ?? snapFor(live, steps);
  const ctx = { live, geometry, origin: { x: 0, y: 0, scale: 1 }, visible: true, moving: false, t, ...overrides.ctx };
  const run = (nextSnap = snap, nextCtx = ctx) => h.JungleRoute.render(h.panel, h.layer, nextSnap, nextCtx);
  run();
  return { ...h, live, geometry, snap, ctx, run, clock };
}
const dots = h => Array.from(h.layer.querySelectorAll("circle.jungle-route__dot"));

test("a ready route renders numbered steps, expected times, source and original UTC time", () => {
  const h = renderCase();
  assert.equal(h.panel.hidden, false);
  assert.equal(h.layer.hidden, false);
  assert.equal(h.panel.querySelector(".jungle-route__title").textContent, "Recommended jungle route");
  assert.equal(h.panel.querySelector(".jungle-route__static").textContent, LABELS["jungleRoute.static"]);
  const rows = Array.from(h.panel.querySelectorAll("li")).map(li => li.textContent);
  same(rows, ["1Red buffExpected 1:45", "2RaptorsExpected 1:59", "3GrompExpected 2:32"]);
  const text = h.panel.textContent;
  assert.ok(text.includes("Source: Blitz junglePaths"));
  assert.ok(text.includes(`Fetched (UTC): ${new Date(FETCHED).toISOString()}`));
  assert.ok(!h.panel.querySelector(".jungle-route__note"));
  assert.equal(h.layer.getAttribute("aria-hidden"), "true");
  assert.equal(h.layer.querySelector("svg").getAttribute("aria-hidden"), "true");
  same(dots(h).map(d => d.getAttribute("data-step")), ["1", "2", "3"]);
  same(Array.from(h.layer.querySelectorAll("text")).map(x => x.textContent), ["1", "2", "3"]);
});

test("expected times use ceil seconds and no remaining time", () => {
  const steps = [{ campId: 1, expectedTime: 59.2 }, { campId: 2, expectedTime: 60 }, { campId: 3, expectedTime: 600.001 }];
  const h = renderCase({}, steps);
  const times = Array.from(h.panel.querySelectorAll(".jungle-route__time")).map(x => x.textContent);
  same(times, ["Expected 1:00", "Expected 1:00", "Expected 10:01"]);
});

test("the display never claims progress: rendering at any game time yields the same structure", () => {
  const early = renderCase({ live: liveAt(makeClock(), { gameTime: 50 }) });
  const late = renderCase({ live: liveAt(makeClock(), { gameTime: 190 }) });
  assert.equal(early.panel.innerHTML, late.panel.innerHTML);
  assert.equal(early.layer.innerHTML, late.layer.innerHTML);
  for (const h of [early, late]) {
    assert.equal(h.panel.querySelectorAll("[aria-current],.done,.current,.reached,input,s,del").length, 0);
    assert.equal(new Set(Array.from(h.panel.querySelectorAll("li")).map(li => li.className)).size, 1);
    assert.equal(new Set(dots(h).slice(1).map(d => d.getAttribute("fill"))).size, 1);
  }
});

test("without geometry the list stays with a notice and no minimap markers appear", () => {
  const h = renderCase({ geometry: null });
  assert.equal(h.panel.querySelectorAll("li").length, 3);
  assert.equal(h.panel.querySelector(".jungle-route__note").textContent, "Minimap position unavailable");
  assert.equal(h.layer.childNodes.length, 0);
  assert.equal(h.layer.hidden, true);
  assert.equal(h.panel.hidden, false);
});

test("every global gate and mismatching context clears both hosts and hides them", () => {
  const clock = makeClock();
  const base = liveAt(clock);
  const patchHud = patch => ({ ...base, hud: { ...base.hud, ...patch } });
  const cases = {
    "not visible": { ctx: { visible: false } },
    "moving": { ctx: { moving: true } },
    "hold hidden through visible": { ctx: { visible: 0 } },
    "not foreground": { live: patchHud({ gameForeground: false }) },
    "foreground missing": { live: patchHud({ gameForeground: undefined }) },
    "no origin": { ctx: { origin: null } },
    "zero scale": { ctx: { origin: { x: 0, y: 0, scale: 0 } } },
    "NaN origin": { ctx: { origin: { x: NaN, y: 0, scale: 1 } } },
    "no mapNumber": { live: { ...base, mapNumber: undefined } },
    "string mapNumber": { live: { ...base, mapNumber: "11" } },
    "map 12": { live: { ...base, mapNumber: 12, mapId: 12 } },
    "conflict 11/12": { live: { ...base, mapNumber: 11, mapId: 12 } },
    "conflict 12/11": { live: { ...base, mapNumber: 12, mapId: 11 } },
    "RIFT without mapNumber": { live: { ...base, mapNumber: null, mode: "RIFT" } },
    "no smite": { live: { ...base, players: [player({ spells: ["SummonerFlash", "SummonerHeal"] }), base.players[1]] } },
    "not in game": { live: { ...base, inGame: false } },
    "game ended": { live: { ...base, events: [{ name: "GameEnd" }] } },
    "null live": { live: null },
    "other session": { live: { ...base, sessionKey: "lcd:43:1" } },
    "other champion": { live: { ...base, players: [player({ championKey: "Diana" }), base.players[1]] } },
    "other side": { live: { ...base, players: [player({ team: "CHAOS" }), base.players[1]] } },
    "other player": { live: { ...base, players: [player({ key: "Other#EUW" }), base.players[1]] } },
    "past timeout": { live: { ...base, gameTime: 153 + 45 + 1 }, snap: snapFor({ ...base, gameTime: 153 + 45 + 1 }, LEE_BLUE) },
    "loading": { snap: { ...snapFor(base, []), status: "loading", steps: [] } },
    "unavailable": { snap: { ...snapFor(base, []), status: "unavailable" } },
    "timed_out": { snap: { ...snapFor(base, []), status: "timed_out" } },
    "waiting": { snap: { ...snapFor(base, []), status: "waiting_game" } },
    "foreign source": { snap: { ...snapFor(base, LEE_BLUE), source: "x" } },
    "empty steps": { snap: snapFor(base, []) },
    "unknown camp": { snap: snapFor(base, [{ campId: 6, expectedTime: 10 }]) },
    "bad fetch time": { snap: snapFor(base, LEE_BLUE, { fetchedAtUnixMs: 1.5 }) },
    "null snapshot": { snap: null },
  };
  for (const [name, o] of Object.entries(cases)) {
    const h = renderCase({ live: base });
    assert.ok(h.panel.childNodes.length > 0 && h.layer.childNodes.length > 0, `precondition ${name}`);
    h.run("snap" in o ? o.snap : h.snap, { ...h.ctx, ...(o.ctx || {}), ...("live" in o ? { live: o.live } : {}) });
    assert.equal(h.panel.childNodes.length, 0, `panel ${name}`);
    assert.equal(h.layer.childNodes.length, 0, `layer ${name}`);
    assert.equal(h.panel.hidden, true, `panel hidden ${name}`);
    assert.equal(h.layer.hidden, true, `layer hidden ${name}`);
  }
});

test("a timeout boundary of max+45 is still shown and a controller reset removes existing children", async () => {
  const live = liveAt(makeClock(), { gameTime: 197 });
  const h = renderCase({ live });
  assert.equal(h.panel.querySelectorAll("li").length, 3);

  const s = setup();
  await ready(s);
  const l = s.live();
  const w = boot();
  w.JungleRoute.render(w.panel, w.layer, s.ctrl.get(), { live: l, geometry: geoFor(w.window, l), origin: { x: 0, y: 0, scale: 1 }, visible: true, moving: false, t });
  assert.equal(w.panel.querySelectorAll("li").length, 3);
  s.ctrl.observe(l, { enabled: true, masterEnabled: false });   // master off
  w.JungleRoute.render(w.panel, w.layer, s.ctrl.get(), { live: l, geometry: geoFor(w.window, l), origin: { x: 0, y: 0, scale: 1 }, visible: true, moving: false, t });
  assert.equal(w.panel.childNodes.length, 0);
  assert.equal(w.layer.childNodes.length, 0);
  assert.equal(w.panel.hidden, true);
});

test("a stale controller snapshot (freshness lost) leaves no markers behind", async () => {
  const s = setup();
  await ready(s);
  const l = s.live();
  const w = boot();
  const ctx = { live: l, geometry: geoFor(w.window, l), origin: { x: 0, y: 0, scale: 1 }, visible: true, moving: false, t };
  w.JungleRoute.render(w.panel, w.layer, s.ctrl.get(), ctx);
  assert.equal(w.layer.querySelectorAll("circle").length > 0, true);
  s.clock.advance(1300);
  w.JungleRoute.render(w.panel, w.layer, s.ctrl.get(), ctx);
  assert.equal(w.layer.childNodes.length, 0);
  assert.equal(w.panel.childNodes.length, 0);
});

test("move mode keeps the shared placeholder but never a route", () => {
  const h = renderCase();
  h.run(h.snap, { ...h.ctx, moving: true });
  assert.equal(h.panel.childNodes.length, 0);          // real route removed
  assert.equal(h.layer.childNodes.length, 0);

  // The move handler rebuilds the placeholder after clearing; render must not delete or hide it.
  h.panel.dataset.placeholder = "1";
  const hint = h.doc.createElement("div");
  hint.className = "op-move-hint";
  hint.textContent = "Move";
  h.panel.hidden = false;
  h.panel.appendChild(hint);
  h.run(h.snap, { ...h.ctx, moving: true });
  assert.equal(h.panel.dataset.placeholder, "1");
  assert.equal(h.panel.hidden, false);
  assert.equal(h.panel.querySelector(".op-move-hint"), hint);
  assert.equal(h.panel.querySelector(".jungle-route__body"), null);
  // Outside move mode a stale placeholder is not protected.
  h.run(null, { ...h.ctx, moving: false });
  assert.equal(h.panel.childNodes.length, 0);
});

test("rendering the same input twice keeps the DOM (ring animation is not restarted) and new input rebuilds it", () => {
  const h = renderCase();
  const ring = h.layer.querySelector(".jungle-route__ring");
  const body = h.panel.querySelector(".jungle-route__body");
  h.run();
  assert.equal(h.layer.querySelector(".jungle-route__ring"), ring);
  assert.equal(h.panel.querySelector(".jungle-route__body"), body);
  h.run({ ...h.snap, steps: LEE_RED });
  assert.notEqual(h.layer.querySelector(".jungle-route__ring"), ring);
  assert.equal(h.panel.querySelectorAll("li").length, 3);
  assert.equal(h.panel.querySelectorAll(".jungle-route__body").length, 1);
});

test("the enemy jungler tracker hosts are never touched", () => {
  const h = boot();
  h.jungler.append(h.doc.createElement("span"));
  h.heat.append(h.doc.createElement("canvas"));
  const before = [h.jungler.outerHTML, h.heat.outerHTML];
  const live = liveAt(makeClock());
  const snap = snapFor(live, LEE_BLUE);
  const ctx = { live, geometry: geoFor(h.window, live), origin: { x: 0, y: 0, scale: 1 }, visible: true, moving: false, t };
  h.JungleRoute.render(h.panel, h.layer, snap, ctx);
  h.JungleRoute.render(h.panel, h.layer, snap, { ...ctx, visible: false });
  same([h.jungler.outerHTML, h.heat.outerHTML], before);
});


// Independent expectation: a locator's point in the overlay CSS.
function expectedPoint({ client, physical, origin, loc, anchor }) {
  const u = anchor ? anchor.x : loc.x / 14850, v = anchor ? anchor.y : 1 - loc.z / 14850;
  return { x: (client.x + physical.x + u * physical.width - origin.x) / origin.scale,
    y: (client.y + physical.y + v * physical.height - origin.y) / origin.scale };
}

test("all twelve camps land on the transformed position for each DPI, flip and negative monitor origin", () => {
  const L = JungleRoute.CAMP_LOCATORS;
  for (const flip of [false, true]) {
    for (const scale of [1, 1.5, 2]) {
      for (const origin of [{ x: 0, y: 0 }, { x: -1920, y: -300 }]) {
        const clock = makeClock();
        const live = liveAt(clock, { hud: { gameClientRectPx: { x: origin.x + 40, y: origin.y + 25, width: 1920, height: 1080 },
          gameForeground: true, flipMinimap: flip, minimapScaleMilli: 1000, globalScaleMilli: 1000 } });
        const w = boot();
        const geometry = geoFor(w.window, live, {}, scale);
        assert.equal(geometry.source, "formula");
        // Flip only moves the rect: left = x 0, right = flush right.
        assert.equal(geometry.physical.x, flip ? 0 : 1920 - geometry.physical.width);
        for (const campId of Object.keys(L)) {
          const full = { ...origin, scale };
          w.JungleRoute.render(w.panel, w.layer, snapFor(live, [{ campId: Number(campId), expectedTime: 90 }]),
            { live, geometry, origin: full, visible: true, moving: false, t });
          const [dot] = dots(w);
          const exp = expectedPoint({ client: live.hud.gameClientRectPx, physical: geometry.physical, origin: full, loc: L[campId] });
          assert.ok(Math.abs(Number(dot.getAttribute("cx")) - exp.x) < 1e-6, `cx ${campId} flip=${flip} dpi=${scale}`);
          assert.ok(Math.abs(Number(dot.getAttribute("cy")) - exp.y) < 1e-6, `cy ${campId} flip=${flip} dpi=${scale}`);
        }
      }
    }
  }
});

test("a stored profile anchor wins over the world formula and other camps still use the formula in that rect", () => {
  const w = boot();
  const clock = makeClock();
  const live = liveAt(clock);
  const key = w.window.MinimapGeometry.layoutKey(live);
  const calibrations = { [key]: { rect: { x: 1500, y: 700, width: 300, height: 320 },
    anchors: { "jungle:OrderRedBuff1": { x: 0.25, y: 0.75 } } } };
  const geometry = geoFor(w.window, live, calibrations, 1.5);
  assert.equal(geometry.source, "user");
  const origin = { x: 10, y: 20, scale: 1.5 };
  w.JungleRoute.render(w.panel, w.layer, snapFor(live, [{ campId: 4, expectedTime: 105 }, { campId: 3, expectedTime: 119 }]),
    { live, geometry, origin, visible: true, moving: false, t });
  const [anchored, formula] = dots(w);
  const client = live.hud.gameClientRectPx;
  const a = expectedPoint({ client, physical: geometry.physical, origin, loc: JungleRoute.CAMP_LOCATORS[4], anchor: { x: 0.25, y: 0.75 } });
  const f = expectedPoint({ client, physical: geometry.physical, origin, loc: JungleRoute.CAMP_LOCATORS[3] });
  assert.ok(Math.abs(anchored.getAttribute("cx") - a.x) < 1e-6 && Math.abs(anchored.getAttribute("cy") - a.y) < 1e-6);
  assert.ok(Math.abs(formula.getAttribute("cx") - f.x) < 1e-6 && Math.abs(formula.getAttribute("cy") - f.y) < 1e-6);
});

test("invalid anchors, non-finite points or invalid geometry empty the whole layer instead of a partial route", () => {
  const live = liveAt(makeClock());
  const origin = { x: 0, y: 0, scale: 1 };
  const bad = {
    "anchor outside 0..1": { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": { x: 2, y: 0.5 } } },
    "anchor NaN": { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": { x: NaN, y: 0.5 } } },
    "anchor not an object": { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": 3 } },
    "overflow": { physical: { x: 1.7e308, y: 0, width: 1.7e308, height: 300 }, anchors: {} },
    "zero width": { physical: { x: 0, y: 0, width: 0, height: 300 }, anchors: {} },
    "NaN physical": { physical: { x: NaN, y: 0, width: 300, height: 300 }, anchors: {} },
    "no physical": { anchors: {} },
  };
  for (const [name, geometry] of Object.entries(bad)) {
    const h = renderCase({ live, geometry });
    h.run(h.snap, { ...h.ctx, geometry, origin });
    assert.equal(h.layer.childNodes.length, 0, name);
    assert.equal(h.layer.hidden, true, name);
    assert.equal(h.panel.querySelectorAll("li").length, 3, name);   // list stays with valid data
    assert.ok(h.panel.querySelector(".jungle-route__note"), name);
  }
});

test("marker size follows 13*S with the companion minimum clamp", () => {
  const live = liveAt(makeClock());
  const steps = [{ campId: 4, expectedTime: 105 }, { campId: 3, expectedTime: 119 }, { campId: 13, expectedTime: 152 }];
  // 450 physical pixels / scale 1.5 = 300 CSS pixels -> S = 0.0031*300 = 0.93.
  const h = renderCase({ live, geometry: { physical: { x: 1000, y: 500, width: 450, height: 450 }, anchors: {} },
    snap: snapFor(live, steps), ctx: { origin: { x: 0, y: 0, scale: 1.5 } } });
  const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);
  const S = 0.93;
  const [first, second, third] = dots(h);
  near(Number(first.getAttribute("r")), 13 * S);                  // 12.09
  near(Number(second.getAttribute("r")), 13 * S * 0.9);           // 10.881
  near(Number(third.getAttribute("r")), 13 * S * 0.9);
  const fonts = Array.from(h.layer.querySelectorAll("text")).map(x => Number(x.getAttribute("font-size")));
  near(fonts[0], 16 * S);                                         // 14.88
  near(fonts[1], 16 * S * 0.9);                                   // 13.392
  const links = Array.from(h.layer.querySelectorAll("line"));
  assert.equal(links.length, 2);
  for (const l of links) near(Number(l.getAttribute("stroke-width")), 3.5 * S);  // 3.255
  // The ring is one HTML element (not an SVG circle) whose border-box is the old stroke's outer circle.
  const rings = h.layer.querySelectorAll(".jungle-route__ring");
  assert.equal(rings.length, 1);
  const ring = rings[0];
  assert.equal(ring.tagName, "DIV");
  assert.equal(ring.parentNode, h.layer);
  assert.equal(ring.getAttribute("aria-hidden"), "true");
  assert.equal(h.layer.querySelectorAll("svg circle.jungle-route__ring").length, 0);
  const r1 = 13 * S + 5 * S;
  near(parseFloat(ring.style.width), 2 * r1 + 2);
  near(parseFloat(ring.style.height), 2 * r1 + 2);
  near(parseFloat(ring.style.left) + parseFloat(ring.style.width) / 2, Number(first.getAttribute("cx")));
  near(parseFloat(ring.style.top) + parseFloat(ring.style.height) / 2, Number(first.getAttribute("cy")));
  near(Number(ring.style.getPropertyValue("--jr-s0")), 13 * S / r1);
  assert.equal(ring.style.borderWidth, "2px");
  assert.equal(ring.style.borderStyle, "solid");
  assert.match(ring.style.borderColor, /^rgba\(255, 148, 23, 0\.47\d*\)$/);
  assert.equal(ring.hasAttribute("vector-effect"), false);

  // Small minimap: minimum sizes of a 7 px radius and 10 px font.
  const small = renderCase({ live, geometry: { physical: { x: 1000, y: 500, width: 100, height: 100 }, anchors: {} },
    snap: snapFor(live, steps) });
  assert.equal(Number(dots(small)[0].getAttribute("r")), 7);
  assert.equal(Number(dots(small)[1].getAttribute("r")), 7);
  assert.equal(Number(small.layer.querySelector("text").getAttribute("font-size")), 10);
});

test("colors, ordering and shapes: orange first step, white others, lines below circles, no arrowheads", () => {
  const h = renderCase();
  const [first, second] = dots(h);
  assert.equal(first.getAttribute("fill"), `rgba(255,148,23,${120 / 255})`);
  assert.equal(second.getAttribute("fill"), `rgba(255,255,255,${120 / 255})`);
  const links = Array.from(h.layer.querySelectorAll("line"));
  assert.equal(links[0].getAttribute("stroke"), `rgba(255,148,23,${120 / 255})`);
  assert.equal(links[1].getAttribute("stroke"), `rgba(255,255,255,${120 / 255})`);
  // Links connect consecutive steps.
  assert.equal(links[0].getAttribute("x1"), first.getAttribute("cx"));
  assert.equal(links[0].getAttribute("x2"), second.getAttribute("cx"));
  const order = Array.from(h.layer.querySelector("svg").children);
  const lastLine = Math.max(...links.map(l => order.indexOf(l)));
  assert.ok(lastLine < Math.min(...dots(h).map(d => order.indexOf(d))), "lines under circles");
  const firstDigit = Math.min(...Array.from(h.layer.querySelectorAll("text")).map(x => order.indexOf(x)));
  assert.ok(firstDigit > Math.max(...dots(h).map(d => order.indexOf(d))), "digits above circles");
  assert.equal(h.layer.querySelectorAll("marker, polygon, path").length, 0);
  assert.equal(h.layer.querySelectorAll(".jungle-route__ring").length, 1);
  const digit = h.layer.querySelector("text");
  assert.equal(digit.getAttribute("fill"), "#fff");
  assert.equal(digit.getAttribute("text-anchor"), "middle");
  assert.equal(digit.getAttribute("stroke"), "#000");
});

test("a single step route draws no connection and the first target stays step 1", () => {
  const h = renderCase({}, [{ campId: 14, expectedTime: 100 }]);
  assert.equal(h.layer.querySelectorAll("line").length, 0);
  assert.equal(dots(h).length, 1);
  assert.equal(h.layer.querySelector("text").textContent, "1");
});


test("the stylesheet keeps hidden hosts hidden, the layer inert above the heatmap and the ring calm without animation", () => {
  const dom = new JSDOM('<!doctype html><html><body><div id="jungle-route" hidden></div>'
    + '<div id="jungle-route-minimap"></div><div id="calm"><span class="jungle-route__ring"></span></div></body></html>');
  const doc = dom.window.document;
  const style = doc.createElement("style");
  style.textContent = CSS_SRC;
  doc.head.appendChild(style);
  const cs = el => dom.window.getComputedStyle(el);
  assert.equal(cs(doc.getElementById("jungle-route")).display, "none");
  const layer = cs(doc.getElementById("jungle-route-minimap"));
  assert.equal(layer.position, "absolute");
  assert.equal(layer.pointerEvents, "none");
  assert.equal(layer.zIndex, "16");
  doc.getElementById("jungle-route").hidden = false;
  assert.equal(cs(doc.getElementById("jungle-route")).display, "inline-block");
  assert.equal(cs(doc.getElementById("jungle-route")).minWidth, "190px");
  assert.equal(cs(doc.getElementById("jungle-route")).maxWidth, "320px");
  assert.ok(["0", "0px"].includes(cs(doc.getElementById("jungle-route")).borderRadius));

  const rules = Array.from(style.sheet.cssRules);
  const calm = rules.find(r => r.selectorText === ".no-anim .jungle-route__ring");
  assert.ok(calm, "no-anim rule");
  assert.equal(calm.style.getPropertyValue("animation"), "none");
  const media = rules.find(r => r.media && /prefers-reduced-motion/.test(r.media.mediaText));
  assert.ok(media, "reduced-motion rule");
  assert.equal(media.cssRules[0].style.getPropertyValue("animation"), "none");
  const running = rules.find(r => r.selectorText === ".jungle-route__ring");
  assert.match(running.style.getPropertyValue("animation"), /^jungle-route-ring 1s/);
  assert.equal(running.style.getPropertyValue("position"), "absolute");
  assert.equal(running.style.getPropertyValue("border-radius"), "50%");
  assert.equal(running.style.getPropertyValue("pointer-events"), "none");
  assert.equal(running.style.getPropertyValue("transform-origin"), "center");
  assert.equal(running.style.getPropertyValue("transform-box"), "");
  // Animating r forces layout every frame, so the keyframes may only touch transform and opacity.
  const frames = rules.find(r => r.name === "jungle-route-ring");
  assert.ok(frames, "keyframes");
  const frameText = Array.from(frames.cssRules).map(f => f.cssText).join(" ");
  assert.match(frameText, /transform: scale\(var\(--jr-s0\)\)/);
  assert.match(frameText, /transform: scale\(1\)/);
  assert.match(frameText, /opacity: 1/);
  assert.match(frameText, /opacity: 0\.25/);
  assert.doesNotMatch(frameText, /(^|[\s{;])r:/);
  // The stylesheet touches only its own selectors.
  const own = r => !r.selectorText || /^(#jungle-route(-minimap)?|\.jungle-route|\.no-anim \.jungle-route)/.test(r.selectorText.split(",")[0].trim());
  assert.ok(rules.filter(r => r.selectorText).every(own));
});
