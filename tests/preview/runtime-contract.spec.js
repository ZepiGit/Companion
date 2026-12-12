// Every command the Rust UI can send (the wire names of
// `companion-ipc::CommandName` and `EventName`) is answerable by both mocks —
// the preview server's `tools/preview/mock-bootstrap.js` and the standalone
// page's `tools/standalone/backend.js`. A command that reaches a mock without
// an answer surfaces as a failed invoke in the UI; this file makes the gap a
// red test instead.
//
// The wire list is read from the enum source, like `crates/companion-ipc/
// tests/names.rs` reads the contract table: `CommandName::ALL` and
// `EventName::ALL` name the entries, the `as_str` match arms carry the
// spelling. Removing a command from a mock turns a case here red.

import { test } from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { read, repo } from "./node-helpers.js";

/// The wire spellings of one enum's `as_str` match arms.
function wireNames(source, enumName) {
  const section = source.slice(source.indexOf(`impl ${enumName} {`));
  const start = section.indexOf("pub fn as_str(");
  const arms = section.slice(start, section.indexOf("\n    }", start));
  return [...arms.matchAll(/=>\s*"([a-z0-9\-_]+)"/g)].map((match) => match[1]);
}

const commandsSource = read("crates/companion-ipc/src/commands.rs");
const eventsSource = read("crates/companion-ipc/src/events.rs");
const commands = wireNames(commandsSource, "CommandName");
const events = wireNames(eventsSource, "EventName");

test("the wire list has the size of the contract", () => {
  assert.equal(commands.length, 65, "CommandName spells 65 commands");
  assert.equal(events.length, 19, "EventName spells 19 events");
  assert.ok(events.includes("scoreboard-geometry"), "scoreboard geometry is replayable");
});

test("tools/preview/mock-bootstrap.js answers every command", () => {
  const source = read("tools/preview/mock-bootstrap.js");
  const handled = new Set([...source.matchAll(/case\s+"([a-z0-9_]+)":/g)].map((match) => match[1]));
  const missing = commands.filter((command) => !handled.has(command));
  assert.deepEqual(missing, [], "commands without a case in the preview mock");
});

// The standalone backend answers through its handler table; it is loaded the
// way the page loads it (a classic script over a window object) and invoked
// per command. A handler may reject its arguments — an unimplemented command
// is the only failure this test judges.
async function standaloneBackend(search = "", runtime = null, script = "tools/standalone/backend.js") {
  const sandbox = {
    window: {},
    document: { getElementById: () => null },
    location: { search },
    localStorage: { getItem: () => null, setItem: () => {} },
    URLSearchParams,
    structuredClone,
    Date,
    JSON,
    console,
    setTimeout,
    clearTimeout,
    // The live ticker only matters in a page; a test run must not stay awake.
    setInterval: () => 0,
    clearInterval: () => {},
  };
  sandbox.window.addEventListener = () => {};
  sandbox.window.location = sandbox.location;
  sandbox.window.localStorage = sandbox.localStorage;
  sandbox.window.setTimeout = setTimeout;
  sandbox.window.setInterval = () => 0;
  if (runtime) sandbox.window.__STANDALONE_RUNTIME__ = runtime;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  // The page embeds the preview fixture catalog before the backend.
  vm.runInContext(read("tools/preview/fixtures.js"), sandbox, { filename: "fixtures.js" });
  vm.runInContext(read(script), sandbox, { filename: script });
  const tauri = sandbox.window.__TAURI__;
  assert.ok(tauri?.core?.invoke, "backend.js exposes window.__TAURI__.core.invoke");
  assert.ok(tauri?.event?.listen, "backend.js exposes window.__TAURI__.event.listen");
  return tauri;
}

for (const script of ["tools/preview/mock-bootstrap.js", "tools/standalone/backend.js"]) {
  test(`${script} treats an empty guard as expecting absence`, async () => {
    const { core: { invoke } } = await standaloneBackend("", null, script);
    const key = "guard-case";
    await invoke("storage_set", { key, value: "first", expected: {} });
    await assert.rejects(invoke("storage_set", { key, value: "second", expected: {} }), /storage-conflict: guard-case/);
    assert.equal((await invoke("storage_initialize"))[key], "first");
    await invoke("storage_set", { key, value: "legacy" });
    assert.equal((await invoke("storage_initialize"))[key], "legacy");
  });
}

test("tools/standalone/backend.js answers every command", async () => {
  const tauri = await standaloneBackend();
  const missing = [];
  for (const command of commands) {
    try {
      await tauri.core.invoke(command, {});
    } catch (error) {
      if (String(error?.message || error).includes("Unhandled invoke command")) missing.push(command);
    }
  }
  assert.deepEqual(missing, [], "commands without a handler in the standalone backend");
});

// The `?mode=` simulation of the standalone page, without a browser: the
// replay hooked to `replay_runtime_snapshot` must emit the game the mode
// selected (the oracle data lives in the preview runtime fixture).
const runtimeFixture = JSON.parse(read("crates/companion-core/tests/fixtures/preview-runtime.json"));

// Resolves with the first `live` emission of the replay; a replay that emits
// none resolves empty after a second, so the case fails instead of hanging.
async function replay(search) {
  const tauri = await standaloneBackend(search, runtimeFixture);
  const live = [];
  let firstLive;
  const emitted = new Promise((done) => (firstLive = done));
  await tauri.event.listen("live", (event) => {
    live.push(event.payload);
    firstLive();
  });
  await tauri.core.invoke("replay_runtime_snapshot", {});
  let timer;
  await Promise.race([emitted, new Promise((done) => (timer = setTimeout(done, 1000)))]);
  clearTimeout(timer);
  return live;
}

test("the default replay runs the classic game", async () => {
  const live = await replay("");
  assert.ok(live.length > 0, "the replay emits live snapshots");
  assert.equal(live[0].mode, "RIFT");
  assert.equal(live[0].champion, "Jinx");
});

test("?mode=aram replays the aram game", async () => {
  const live = await replay("?mode=aram");
  assert.ok(live.length > 0, "the replay emits live snapshots");
  assert.equal(live[0].mode, "ARAM");
  assert.equal(live[0].gameMode, "ARAM");
  assert.equal(live[0].champion, "Ahri");
});

test("?mode=arena replays the arena game", async () => {
  const live = await replay("?mode=arena");
  assert.equal(live[0].mode, "ARENA");
  assert.equal(live[0].queueId, 1700);
});

// The relic and jungle tracker answers must pass the app's acceptors
// (companion-core overlay_cards/relic.rs `valid_snapshot`, overlay/jungler.rs
// `validate_snapshot`), or the standalone cards never leave "unknown" and the
// jungle hydrate retries forever. The status lists are read from the Rust
// source, as the wire names above.
function statusList(source, name) {
  const start = source.indexOf(`const ${name}:`);
  const list = source.slice(start, source.indexOf("];", start));
  return [...list.matchAll(/"([a-z_]+)"/g)].map((match) => match[1]);
}
const relicStatuses = statusList(read("crates/companion-core/src/overlay_cards/relic.rs"), "STATUSES");
const jungleStatuses = statusList(read("crates/companion-core/src/overlay/jungler.rs"), "STATUSES");
const nullableString = (value) => value === null || typeof value === "string";
const nullableNumber = (value) => value === null || Number.isFinite(value);

function assertRelicSnapshot(snapshot) {
  assert.equal(snapshot.schemaVersion, 1);
  assert.ok(Number.isSafeInteger(snapshot.revision) && snapshot.revision >= 0, `revision ${snapshot.revision}`);
  assert.ok(relicStatuses.includes(snapshot.status), `relic status ${snapshot.status}`);
  assert.ok(nullableString(snapshot.sessionKey) && nullableString(snapshot.reason), "sessionKey and reason");
  assert.ok(nullableNumber(snapshot.observedAtUnixMs), "observedAtUnixMs");
  assert.deepEqual(snapshot.relics.map(({ id }) => id), ["heal:1", "heal:2", "heal:3", "heal:4"]);
  for (const row of snapshot.relics) {
    assert.ok(["present", "absent", "unknown"].includes(row.state), `relic state ${row.state}`);
    assert.ok(nullableNumber(row.pickupGameTime) && nullableNumber(row.nextSpawnGameTime), "relic times");
    assert.ok(row.assumption === null || row.assumption === "wiki-beam-2.5s", "relic assumption");
  }
}

function assertJungleSnapshot(snapshot) {
  assert.equal(snapshot.schemaVersion, 1);
  assert.ok(Number.isSafeInteger(snapshot.revision) && snapshot.revision >= 0, `revision ${snapshot.revision}`);
  assert.ok(jungleStatuses.includes(snapshot.status), `jungle status ${snapshot.status}`);
  const { config } = snapshot;
  assert.ok(config && typeof config === "object", "the snapshot carries its config");
  for (const key of ["enabled", "heatmapEnabled", "calloutsEnabled"]) assert.equal(typeof config[key], "boolean", key);
  assert.ok(Number.isFinite(config.lostAfterSeconds), "lostAfterSeconds");
  assert.ok(nullableString(snapshot.sessionKey), "sessionKey");
  assert.ok(Number.isFinite(snapshot.observedAtUnixMs) && snapshot.observedAtUnixMs >= 0, "observedAtUnixMs");
}

test("tools/standalone/backend.js answers relic snapshots the app accepts", async () => {
  const tauri = await standaloneBackend();
  const initial = await tauri.core.invoke("get_relic_timers_snapshot", {});
  assertRelicSnapshot(initial);
  assert.equal(initial.status, "off");
  const on = await tauri.core.invoke("set_relic_tracker_enabled", { enabled: true });
  assertRelicSnapshot(on);
  assert.equal(on.status, "waiting");
  assert.ok(on.revision > initial.revision, "the opt-in raises the revision");
});

test("tools/standalone/backend.js answers jungle tracker snapshots the app accepts", async () => {
  const tauri = await standaloneBackend();
  const initial = await tauri.core.invoke("get_jungle_tracker_snapshot", {});
  assertJungleSnapshot(initial);
  assert.equal(initial.status, "disabled");
  const config = { enabled: true, heatmapEnabled: true, calloutsEnabled: false, lostAfterSeconds: 30 };
  const on = await tauri.core.invoke("set_jungle_tracker_config", { config });
  assertJungleSnapshot(on);
  assert.deepEqual({ ...on.config }, config);
  assert.equal(on.status, "waiting_game");
  assert.ok(on.revision > initial.revision, "a config change raises the revision");
});
