// Golden cases for the `prefs` module of companion-core (the storage-mirror
// logic of ui/storage.js). Case format follows cases/minimap.mjs: the real
// script runs in this module's own sandbox and the shared FixedDate class
// bridges host-side dispatch into it.
//
// ui/storage.js is an IIFE reading window/document/__TAURI__ at load time, so
// the shared loadUi() sandbox cannot load it. The sandbox below mirrors
// makeStorage() from ui/tests/storage.test.mjs — the proven harness: a Tauri
// stub whose invoke records every call (and can fail writes), an event
// listener that receives remote changes, and a localStorage stub so the
// legacy migration reads an empty store. Event/EventTarget come from the
// Node host like in the JS test.
//
// Every case is one scenario: a fresh harness from a config
//   { sourceId, snapshot, writeFailure: null|"all"|"first", remoteDuringInit }
// plus an op list. The observation
//   { calls, changes, errors, gets, flushError }
// is the recorded result; tests/prefs.rs replays the same config and ops
// against the Rust PrefStore. "init" awaits AppStorage.init() (the
// remoteDuringInit change is dispatched by the invoke stub, so it is buffered
// exactly like a real startup race), "flush" drains the write queue and
// records the AggregateError message when writes failed.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_STORAGE = join(CASES_DIR, "..", "..", "..", "ui", "storage.js");

function makeHarness(config) {
  const calls = [];
  let remoteListener = null;
  let writeCount = 0;
  const localStorage = { length: 0, key: () => null, getItem: () => null, removeItem: () => {} };
  const sandbox = {
    console,
    document: { currentScript: null },
    Event,
    EventTarget,
    __APP_STORAGE_SOURCE__: config.sourceId,
    localStorage,
  };
  sandbox.window = sandbox;
  sandbox.__TAURI__ = {
    core: {
      async invoke(command, args) {
        calls.push({ command, args });
        if (command === "storage_initialize") {
          if (config.remoteDuringInit) remoteListener({ payload: config.remoteDuringInit });
          return JSON.parse(JSON.stringify(config.snapshot));
        }
        if (config.writeFailure) {
          writeCount += 1;
          if (config.writeFailure === "all" || writeCount === 1) throw new Error("disk full");
        }
        return null;
      },
    },
    event: {
      async listen(name, listener) {
        if (name !== "app-storage-changed") throw new Error(`unerwartetes Event ${name}`);
        remoteListener = listener;
        return () => {};
      },
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(readFileSync(UI_STORAGE, "utf8"), sandbox, { filename: "ui/storage.js" });

  const appStorage = sandbox.AppStorage;
  const changes = [];
  const errors = [];
  appStorage.addEventListener("change", (event) => {
    changes.push([event.key, event.oldValue, event.newValue]);
  });
  appStorage.addEventListener("persistence-error", (event) => errors.push(event.key));
  return {
    init: () => appStorage.init(),
    setItem: (key, value) => appStorage.setItem(key, value),
    removeItem: (key) => appStorage.removeItem(key),
    getItem: (key) => appStorage.getItem(key),
    remote: (payload) => remoteListener({ payload }),
    // flush() collects the queued write failures; the message is what the
    // caller of flush sees. Null when every write succeeded.
    flush: async () => {
      try {
        await appStorage.flush();
        return null;
      } catch (error) {
        return error.message;
      }
    },
    calls,
    changes,
    errors,
  };
}

// Bridge: called inside run.mjs's sandbox as Date.__prefsOracle; builds a
// fresh harness per case and replays the op list against it.
FixedDate.__prefsOracle = async (config, ops) => {
  const harness = makeHarness(config);
  const gets = {};
  let flushError = null;
  for (const op of ops) {
    const [name, ...args] = op;
    if (name === "init") await harness.init();
    else if (name === "setItem") harness.setItem(args[0], args[1]);
    else if (name === "removeItem") harness.removeItem(args[0]);
    else if (name === "get") gets[args[0]] = harness.getItem(args[0]);
    else if (name === "remote") harness.remote(args[0]);
    else if (name === "flush") flushError = await harness.flush();
    else throw new Error(`unknown prefs oracle op: ${name}`);
  }
  return {
    calls: harness.calls,
    changes: harness.changes,
    errors: harness.errors,
    gets,
    flushError,
  };
};

const remote = (key, value, sourceId) => ({ key, value, sourceId });

export default {
  module: "prefs",
  scripts: [],
  cases: [
    // ui/tests/storage.test.mjs: "init uebergibt Altwerte, laedt SQLite und
    // leert den Altbestand" — the pure half: the snapshot becomes the map.
    {
      id: "init-pins-snapshot",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { uiLang_v1: "de", uiTheme_v1: "oled" } },
        [["init"], ["get", "uiTheme_v1"], ["get", "uiLang_v1"]],
      ],
    },
    // "setItem und removeItem schreiben SQLite und melden lokale Aenderungen".
    {
      id: "set-and-remove-write-through",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: {} },
        [["init"], ["setItem", "recTier_v1", "diamond"], ["removeItem", "recTier_v1"], ["flush"]],
      ],
    },
    // "Backend-Event aktualisiert das Abbild eines anderen Fensters".
    {
      id: "remote-foreign-update",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { overlayOpacity_v1: "55" } },
        [["init"], ["remote", remote("overlayOpacity_v1", "80")], ["get", "overlayOpacity_v1"]],
      ],
    },
    // "eigene Backend-Echos ueberschreiben keinen neueren lokalen Write".
    {
      id: "own-echo-keeps-newer-local",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { overlayOpacity_v1: "55" } },
        [
          ["init"],
          ["setItem", "overlayOpacity_v1", "60"],
          ["setItem", "overlayOpacity_v1", "80"],
          ["remote", remote("overlayOpacity_v1", "60", "oracle-window")],
          ["get", "overlayOpacity_v1"],
          ["remote", remote("overlayOpacity_v1", "80", "oracle-window")],
          ["remote", remote("overlayOpacity_v1", "90", "other-window")],
          ["get", "overlayOpacity_v1"],
        ],
      ],
    },
    // A foreign event while a local write is pending loses; after the queue
    // drained, the same event applies.
    {
      id: "pending-local-write-wins",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { overlayOpacity_v1: "55" } },
        [
          ["init"],
          ["setItem", "overlayOpacity_v1", "60"],
          ["remote", remote("overlayOpacity_v1", "90", "other-window")],
          ["get", "overlayOpacity_v1"],
          ["flush"],
          ["remote", remote("overlayOpacity_v1", "90", "other-window")],
          ["get", "overlayOpacity_v1"],
        ],
      ],
    },
    // "fehlgeschlagener Write rollt den sichtbaren Wert zurueck und flush
    // lehnt ab".
    {
      id: "failed-write-rolls-back",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { recTier_v1: "gold" }, writeFailure: "all" },
        [["init"], ["setItem", "recTier_v1", "diamond"], ["flush"], ["get", "recTier_v1"]],
      ],
    },
    // "fehlgeschlagenes removeItem stellt den alten Wert wieder her".
    {
      id: "failed-remove-restores",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { uiTheme_v1: "oled" }, writeFailure: "all" },
        [["init"], ["removeItem", "uiTheme_v1"], ["flush"], ["get", "uiTheme_v1"]],
      ],
    },
    // "neuerer erfolgreicher Write gewinnt trotz Fehler des ersten".
    {
      id: "newer-write-wins-despite-failure",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { overlayOpacity_v1: "55" }, writeFailure: "first" },
        [
          ["init"],
          ["setItem", "overlayOpacity_v1", "60"],
          ["setItem", "overlayOpacity_v1", "80"],
          ["flush"],
          ["get", "overlayOpacity_v1"],
        ],
      ],
    },
    // Writing the visible value again is a no-op: no change event, no call.
    {
      id: "same-value-write-is-skipped",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { targetMode_v1: "build" } },
        [["init"], ["setItem", "targetMode_v1", "build"], ["flush"]],
      ],
    },
    // value null in the change payload removes the key.
    {
      id: "remote-null-removes-key",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { uiTheme_v1: "oled" } },
        [["init"], ["remote", remote("uiTheme_v1", null)], ["get", "uiTheme_v1"]],
      ],
    },
    // Removing an absent key is a no-op: no change event, no call.
    {
      id: "remove-missing-key-is-skipped",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: {} },
        [["init"], ["removeItem", "skips_v1"], ["flush"]],
      ],
    },
    // An own echo with nothing pending changes nothing.
    {
      id: "own-echo-without-pending-ignored",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { overlayOpacity_v1: "55" } },
        [["init"], ["remote", remote("overlayOpacity_v1", "80", "oracle-window")], ["get", "overlayOpacity_v1"]],
      ],
    },
    // "Aenderungen waehrend des Snapshots gehen beim Start nicht verloren" —
    // the change is dispatched inside storage_initialize, so it is buffered
    // until the snapshot is applied, then wins over the snapshot value.
    {
      id: "remote-during-init-applied-after-snapshot",
      fn: "Date.__prefsOracle",
      args: [
        {
          sourceId: "oracle-window",
          snapshot: { uiTheme_v1: "pro" },
          remoteDuringInit: remote("uiTheme_v1", "oled", "other-window"),
        },
        [["init"], ["get", "uiTheme_v1"]],
      ],
    },
    // The echo consumed a pending entry before its own failure arrived, so
    // the failed write rolls nothing back (the visible value is already the
    // newer optimistic write), while the second failure rolls back to the
    // snapshot value.
    {
      id: "echo-consumed-failure-no-rollback",
      fn: "Date.__prefsOracle",
      args: [
        { sourceId: "oracle-window", snapshot: { overlayOpacity_v1: "55" }, writeFailure: "all" },
        [
          ["init"],
          ["setItem", "overlayOpacity_v1", "60"],
          ["setItem", "overlayOpacity_v1", "80"],
          ["remote", remote("overlayOpacity_v1", "60", "oracle-window")],
          ["flush"],
          ["get", "overlayOpacity_v1"],
        ],
      ],
    },
  ],
};
