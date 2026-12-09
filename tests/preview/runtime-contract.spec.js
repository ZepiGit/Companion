// Ticket 64, step 2: every command the Rust UI can send (the wire names of
// `companion-ipc::CommandName` and `EventName`) is answerable by both mocks —
// the preview server's `tools/preview/mock-bootstrap.js` and the standalone
// page's `tools/standalone/backend.js`. A command that reaches a mock without
// an answer surfaces as a failed invoke in the UI; this file makes the gap a
// red test instead.
//
// The wire list is read from the enum source, like `crates/companion-ipc/
// tests/names.rs` reads the contract table: `CommandName::ALL` and
// `EventName::ALL` name the entries, the `as_str` match arms carry the
// spelling. Removing a command from a mock turns a case here red (the
// mutation probe of the ticket).

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import vm from "node:vm";

const repo = resolve(import.meta.dirname, "../..");
const read = (path) => readFileSync(resolve(repo, path), "utf8");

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
  assert.equal(commands.length, 63, "CommandName spells 63 commands");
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
async function standaloneBackend(search = "", runtime = null) {
  const sandbox = {
    window: {},
    document: { getElementById: () => null },
    location: { search },
    localStorage: { getItem: () => null, setItem: () => {} },
    URLSearchParams,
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
  vm.runInContext(read("tools/standalone/backend.js"), sandbox, { filename: "backend.js" });
  const tauri = sandbox.window.__TAURI__;
  assert.ok(tauri?.core?.invoke, "backend.js exposes window.__TAURI__.core.invoke");
  assert.ok(tauri?.event?.listen, "backend.js exposes window.__TAURI__.event.listen");
  return tauri;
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

async function replay(search) {
  const tauri = await standaloneBackend(search, runtimeFixture);
  const live = [];
  await tauri.event.listen("live", (event) => live.push(event.payload));
  await tauri.core.invoke("replay_runtime_snapshot", {});
  await new Promise((done) => setTimeout(done, 600));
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

test("tools/standalone/backend.js subscribes to every event", async () => {
  const tauri = await standaloneBackend();
  const registered = [];
  for (const event of events) {
    const stop = await tauri.event.listen(event, () => {});
    registered.push(event);
    assert.equal(typeof stop, "function", `${event} returns its unlisten function`);
  }
  assert.deepEqual(registered, events);
});
