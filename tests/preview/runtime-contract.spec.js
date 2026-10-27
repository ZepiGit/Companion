import { expect, test } from "./live-suite.fixture.js";
import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";
import { createContext, runInContext } from "node:vm";

const uiRoot = join(process.cwd(), "ui");
const mockPath = join(process.cwd(), "tools", "preview", "mock-bootstrap.js");
const fixturesPath = join(process.cwd(), "tools", "preview", "fixtures.js");

const NATIVE_ONLY_COMMANDS = new Set([
  "plugin:event|listen", "plugin:event|unlisten", // Tauri v2 bridge plumbing; browser mock exposes event.listen directly.
]);

const NATIVE_ONLY_EVENTS = Object.freeze({
  "app-storage-changed": "Emitted by native SQLite storage synchronization; browser storage behavior is covered through invoke cases.",
  "augment-picks": "Emitted once from the native LCU end-of-game block; the Rust parser covers both recorded Arena and Mayhem shapes.",
  "global-key": "Emitted by the native global keyboard hook; browser input must not simulate OS-wide input.",
  locale: "Emitted from LCU region-locale discovery; browser metadata responses are local fixtures.",
  "match-history": "Emitted by native match-history synchronization; browser profile fallback is tested separately.",
  "mayhem-tiers": "Native background refresh; browser commands supply deterministic tier payloads.",
  "move-mode": "Emitted by native Win32 overlay movement; the worker preview must not move real windows.",
  "overlay-hint": "Emitted by native fullscreen detection; browser tests cover the resulting modal directly.",
  summoner: "Emitted after native account detection; the worker preview must not access a real account.",
});

function literals(source, callee) {
  const pattern = new RegExp(`\\b${callee}\\(\\s*[\\\"']([^\\\"']+)[\\\"']`, "g");
  return [...source.matchAll(pattern)].map((match) => match[1]);
}

async function shippedJavaScript() {
  const files = (await readdir(uiRoot)).filter((name) => name.endsWith(".js"));
  return Promise.all(files.map(async (name) => ({ name, source: await readFile(join(uiRoot, name), "utf8") })));
}

test("every shipped invoke has an explicit preview responder", async () => {
  const files = await shippedJavaScript();
  const invoked = [...new Set(files.flatMap(({ source }) => [...literals(source, "invoke"), ...literals(source, "invokeNative")]))].sort();
  const mock = await readFile(mockPath, "utf8");
  const handled = [...new Set([...mock.matchAll(/case\s+[\"']([^\"']+)[\"']/g)].map((match) => match[1]))].sort();

  expect(invoked.length).toBeGreaterThan(30);
  expect(invoked.filter((command) => !handled.includes(command) && !NATIVE_ONLY_COMMANDS.has(command)), "unhandled shipped invokes").toEqual([]);
});

test("every listened event is emitted by a fixture or documented native-only", async () => {
  const files = await shippedJavaScript();
  const listened = [...new Set(files.flatMap(({ source }) => literals(source, "listen")))].sort();
  const fixtures = await readFile(fixturesPath, "utf8");
  const mock = await readFile(mockPath, "utf8");
  const emitted = [...new Set([...fixtures.matchAll(/\[\s*[\"']([^\"']+)[\"']\s*,/g)].map((match) => match[1]))];
  const covered = new Set([...emitted, ...literals(mock, "emit"), ...Object.keys(NATIVE_ONLY_EVENTS)]);

  expect(listened.filter((event) => !covered.has(event)), "unclassified listened events").toEqual([]);
  expect(Object.values(NATIVE_ONLY_EVENTS).every((reason) => reason.length >= 30)).toBe(true);
});

// Runs both unchanged backend stand-in scripts without HTML generation, network, real
// windows or running timers. This checks shapes, not WGC or Win32 effects, and not the
// generated standalone artifacts.
async function mockRuntime(kind) {
  const scheduled = [];
  const sandbox = {
    console, Date, URLSearchParams, structuredClone,
    location: { search: "?preview=disconnected", port: "" },
    localStorage: { getItem: () => null, setItem() {} },
    document: { documentElement: { dataset: {} }, readyState: "loading", addEventListener() {} },
    addEventListener() {}, setTimeout: callback => { scheduled.push(callback); return scheduled.length; },
    setInterval: () => 0, clearTimeout() {},
    // The browser mock binds window.fetch at boot; the sandbox has no network.
    fetch: async () => { throw new Error("network disabled in runtime-contract sandbox"); },
    LolData: { version: "16.20.1", loadMeta() {} },
  };
  sandbox.window = sandbox;
  const context = createContext(sandbox);
  runInContext(await readFile(fixturesPath, "utf8"), context);
  runInContext(await readFile(kind === "browser" ? mockPath : join(process.cwd(), "tools/standalone/backend.js"), "utf8"), context);
  return { sandbox, tauri: sandbox.__TAURI__, drain() { while (scheduled.length) scheduled.shift()(); } };
}

const liveKeys = ["inGame", "gameTime", "mode", "modeVariant", "gameMode", "queueId", "mapId", "mapNumber", "mapTerrain", "gameId", "gamePatch", "contextGeneration", "sessionKey", "championId", "role", "position", "gold", "champion", "items", "inventory", "team", "players", "events", "abilities", "observedAtUnixMs", "evidenceBinding", "hud", "timerHistoryComplete"];
const playerKeys = ["champion", "team", "position", "level", "respawn", "itemGold", "key", "isMe", "championKey", "kills", "deaths", "assists", "wardScore", "spells", "items"];
function expectLive(live) {
  if (!live.inGame) { expect(Object.keys(live)).toEqual(["inGame"]); return; }
  for (const key of liveKeys) expect(live, key).toHaveProperty(key);
  expect(live.players.filter(player => player.isMe)).toHaveLength(1);
  for (const player of live.players) {
    for (const key of playerKeys) expect(player, key).toHaveProperty(key);
    expect(["ORDER", "CHAOS"]).toContain(player.team);
    expect(player.spells).toHaveLength(2);
    if (player.items !== null) for (const item of player.items) expect(Object.keys(item).sort()).toEqual(["count", "id", "slot"]);
  }
  for (const event of live.events) for (const key of ["id", "name", "time", "dragon", "inhib", "killerTeam", "inhibTeam", "inhibLane"]) expect(event).toHaveProperty(key);
}

function expectLoading(snapshot) {
  expect(Object.keys(snapshot).sort()).toEqual(["active", "generation", "lifecycle", "mapId", "mode", "players", "presentation", "reason", "revision"]);
  expect(["idle", "armed", "awaitTarget", "loading", "reconnecting", "started", "ended"]).toContain(snapshot.lifecycle);
  expect(["hidden", "visible", "loadingSuppressed"]).toContain(snapshot.presentation);
  if (snapshot.active) {
    expect(snapshot.players).toHaveLength(10);
    expect(snapshot.players.filter(player => player.self)).toHaveLength(1);
    for (const team of [1, 2]) expect(snapshot.players.filter(player => player.team === team).map(player => player.slot).sort()).toEqual([0, 1, 2, 3, 4]);
  } else expect(snapshot.players).toEqual([]);
}

test("all catalog live/loading fixtures and standalone payloads retain the complete producer shape", async () => {
  const browser = await mockRuntime("browser");
  const catalog = browser.sandbox.__LOLCOMPANION_PREVIEW_FIXTURES__;
  for (const entries of Object.values(catalog.scenarios)) for (const [event, value] of entries) {
    const payload = typeof value === "function" ? value({ nowMs: Date.now(), gameTime: 100, revision: 1 }) : value;
    if (event === "live") expectLive(payload);
    if (event === "loading-screen") expectLoading(payload);
  }
  const standalone = await mockRuntime("standalone");
  expectLive(standalone.sandbox.__STANDALONE__.livePayload());
  const loading = [];
  await standalone.tauri.event.listen("loading-screen", event => loading.push(event.payload));
  // The initial emit has already happened; the replay must return the same generation and revision.
  await standalone.tauri.core.invoke("replay_runtime_snapshot");
  expectLoading(loading[0]);
  expect(loading[0]).toEqual(standalone.sandbox.__STANDALONE__.loadingSnapshot());
});

// The mocks run in a vm realm, so `expect().rejects` does not recognize their Promise or Error.
// The rejection is therefore collected by hand here, and a resolution counts as a failure.
async function rejectionOf(promise) {
  try { await promise; } catch (error) { return String(error?.message ?? error); }
  throw new Error("expected the command to reject");
}

test("browser and standalone execute the same relic, route and idle selection contracts", async () => {
  const outcomes = [];
  for (const kind of ["browser", "standalone"]) {
    const runtime = await mockRuntime(kind), invoke = runtime.tauri.core.invoke;
    const events = [];
    for (const name of ["app-storage-changed", "relic-timers"]) await runtime.tauri.event.listen(name, event => events.push({ event: name, payload: structuredClone(event.payload) }));
    const off = await invoke("get_relic_timers_snapshot");
    expect(off).toMatchObject({ schemaVersion: 1, sessionKey: null, revision: 0, status: "off", reason: null, observedAtUnixMs: null });
    expect(off.relics.map(relic => relic.id)).toEqual(["heal:1", "heal:2", "heal:3", "heal:4"]);
    for (const relic of off.relics) expect(relic).toMatchObject({ state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null });
    off.relics[0].state = "absent";
    expect((await invoke("get_relic_timers_snapshot")).relics[0].state).toBe("unknown");
    expect(await rejectionOf(invoke("set_relic_tracker_enabled", { enabled: "true" })), "string enabled is rejected").toMatch(/Invalid relic tracker state/);
    expect(events).toEqual([]);
    const waiting = await invoke("set_relic_tracker_enabled", { enabled: true });
    expect(waiting).toMatchObject({ status: "waiting", revision: 1, sessionKey: null, observedAtUnixMs: null });
    expect(events.map(event => event.event)).toEqual(["app-storage-changed", "relic-timers"]);
    expect(events[0].payload).toEqual({ key: "relicTracker_v1", value: '{"enabled":true}', sourceId: "backend" });
    expect(events[1].payload).toEqual(waiting);
    expect(await invoke("set_relic_tracker_enabled", { enabled: true })).toEqual(waiting);
    const disabled = await invoke("set_relic_tracker_enabled", { enabled: false });
    expect(disabled).toMatchObject({ status: "off", revision: 2, sessionKey: null });
    const routes = [];
    for (const [side, camps] of [["blue", [4, 3, 13]], ["red", [10, 9, 14]]]) {
      const route = await invoke("get_jungle_route", { championKey: "LeeSin", side });
      expect(route).toEqual({ status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs: 1792108800000,
        steps: camps.map((campId, index) => ({ campId, expectedTime: [105, 119, 152][index] })) });
      routes.push(structuredClone(route));
      route.steps[0].campId = 999;
      expect((await invoke("get_jungle_route", { championKey: "LeeSin", side })).steps[0].campId).toBe(camps[0]);
    }
    for (const bad of [{ side: "blue" }, { championKey: undefined, side: "blue" }, { championKey: null, side: "blue" }, { championKey: 7, side: "blue" }]) {
      expect(await rejectionOf(invoke("get_jungle_route", bad)), `championKey ${JSON.stringify(bad.championKey)} is rejected`).toMatch(/championKey/);
    }
    for (const championKey of ["", "Ahri", "../LeeSin"]) expect(await invoke("get_jungle_route", { championKey, side: "blue" })).toEqual({ status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: null, steps: [] });
    expect(await rejectionOf(invoke("get_jungle_route", { championKey: "LeeSin", side: "ORDER" })), "unknown side is rejected").toMatch(/side/);
    const idle = await invoke("get_augment_selection_snapshot");
    expect(Object.keys(idle).sort()).toEqual(["schemaVersion", "generation", "revision", "matchSessionId", "offerId", "offerRevision", "ratingRevision", "mode", "queueId", "modeVariant", "championId", "championName", "gamePatch", "phase", "dialogVisibility", "observationSequence", "freshnessAgeMs", "visibilityAgeMs", "identityAgeMs", "evidenceTtlMs", "gameForeground", "gameMinimized", "geometry", "choices", "uncertaintyReason"].sort());
    expect(idle).toMatchObject({ phase: "idle", choices: [], geometry: null, evidenceTtlMs: 1200 });
    outcomes.push({ waiting, disabled, routes, idle });
  }
  expect(outcomes[0]).toEqual(outcomes[1]);
});

// Both route previews run in the real overlay entry against the mock dispatcher.
// Boot loads jungle-route.js before overlay.js, the active live payload has the full live
// shape, and get_jungle_route receives exactly the championKey and side of the local player.
for (const [scenario, side, camps] of [["ingame-jungle-route", "blue", ["4", "3", "13"]], ["ingame-jungle-route-red", "red", ["10", "9", "14"]]]) {
  test(`${scenario}: boot order, single route command and active live shape`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    const scripts = [];
    page.on("request", (request) => { if (request.resourceType() === "script") scripts.push(new URL(request.url()).pathname.split("/").pop()); });
    await page.goto(`/overlay.html?preview=${scenario}`);
    await expect(page.locator("#jungle-route .jungle-route__step")).toHaveCount(3);
    expect(scripts.indexOf("jungle-route.js")).toBeGreaterThan(scripts.indexOf("minimap-geometry.js"));
    expect(scripts.indexOf("jungle-route.js")).toBeLessThan(scripts.indexOf("overlay.js"));
    expect(await page.locator("#jungle-route .jungle-route__step").evaluateAll((rows) => rows.map((row) => row.dataset.campId))).toEqual(camps);
    const calls = await page.evaluate(() => previewRuntime.invokeCalls.filter((call) => call.command === "get_jungle_route").map((call) => call.args));
    expect(calls).toEqual([{ championKey: "LeeSin", side }]);
    const live = await page.evaluate(() => {
      const entry = __LOLCOMPANION_PREVIEW_FIXTURES__.scenarios[previewRuntime.scenario].find(([event]) => event === "live")[1];
      return entry({ nowMs: Date.now(), gameTime: 100 });
    });
    for (const key of ["inGame", "mode", "gameMode", "queueId", "mapId", "mapNumber", "mapTerrain", "gameId", "sessionKey", "gameTime", "players", "events", "observedAtUnixMs", "evidenceBinding", "hud", "abilities", "inventory"]) {
      expect(live, key).toHaveProperty(key);
    }
    expect([live.mapNumber, live.mapId]).toEqual([11, 11]);
    expect(live.players.filter((player) => player.isMe)).toHaveLength(1);
  });
}
