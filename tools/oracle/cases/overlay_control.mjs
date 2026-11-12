// Golden cases for the `overlay_control` module of companion-core (the
// revision-guarded master switch of ui/overlay-control.js).
//
// overlay-control.js assigns window.OverlayControl at load time, so the
// shared loadUi() sandbox (which has no window) cannot load it. Like
// cases/minimap.mjs this module loads the real script into its own sandbox
// { window: {} } — the load-time Tauri hook is skipped because window.__TAURI__
// stays undefined. scripts stays empty so run.mjs's loadUi call is a no-op.
//
// connect() and setEnabled() are async, so every case is pre-run once at
// import time (top-level await) against a fresh instance and the dispatcher
// only looks the result up by id. Each case is a JSON op sequence (args[1])
// the Rust test replays against the pure port:
//   accept    — one accept(value) call (validation + revision guard)
//   connect   — subscribe resolves first, then the listed events fire, then
//               the snapshot settles (value, {error}, or null); optional
//               disposeBeforeSubscribeResolve mirrors the registration race
//   setEnabled — the save impl settles to {value} or {error}; optional
//               thenAccept (an event racing the save) and disposeBeforeResolve
//   dispose   — the pagehide path
// The result records {current, error, enabled, changes, thrown, stopped}:
// changes counts onChange emissions (the listener fires once on registration),
// thrown the rethrown save error message, stopped whether the unlisten
// callback ran.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_OVERLAY_CONTROL = join(CASES_DIR, "..", "..", "..", "ui", "overlay-control.js");

const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_OVERLAY_CONTROL, "utf8"), sandbox, { filename: "ui/overlay-control.js" });
const OverlayControl = sandbox.window.OverlayControl;

const micro = () => new Promise((resolve) => setImmediate(resolve));

async function runOps(ops) {
  const control = OverlayControl.create();
  const state = { changes: 0, thrown: null, stopped: false };
  control.onChange(() => { state.changes += 1; });
  for (const op of ops) {
    if (op.op === "accept") {
      control.accept(op.value);
    } else if (op.op === "connect") {
      let deliver = null;
      let resolveSubscribe = null;
      let resolveSnapshot = null;
      let rejectSnapshot = null;
      const subscribe = (fn) => {
        deliver = fn;
        return new Promise((resolve) => {
          resolveSubscribe = () => resolve(() => { state.stopped = true; });
        });
      };
      const load = () => new Promise((resolve, reject) => {
        if (op.snapshot && op.snapshot.error) rejectSnapshot = () => reject(new Error(op.snapshot.error));
        else resolveSnapshot = () => resolve(op.snapshot ?? null);
      });
      const connecting = control.connect(subscribe, load);
      if (op.disposeBeforeSubscribeResolve) control.dispose();
      resolveSubscribe();
      await micro();
      if (!op.disposeBeforeSubscribeResolve) {
        for (const event of op.events || []) deliver(event);
        await micro();
        if (op.disposeAfterEvents) control.dispose();
        if (rejectSnapshot) rejectSnapshot();
        else if (resolveSnapshot) resolveSnapshot();
      }
      await connecting.catch(() => {});
    } else if (op.op === "setEnabled") {
      let resolveSave = null;
      let rejectSave = null;
      const save = () => new Promise((resolve, reject) => {
        if (op.result.error) rejectSave = () => reject(new Error(op.result.error));
        else resolveSave = () => resolve(op.result.value);
      });
      const saving = control.setEnabled(op.enabled, save);
      if (op.thenAccept) control.accept(op.thenAccept);
      if (op.disposeBeforeResolve) control.dispose();
      if (rejectSave) rejectSave();
      else resolveSave();
      try {
        await saving;
      } catch (cause) {
        state.thrown = cause.message;
      }
    } else if (op.op === "dispose") {
      control.dispose();
    }
  }
  return {
    current: control.get(),
    error: control.getError(),
    enabled: control.isEnabled(),
    changes: state.changes,
    thrown: state.thrown,
    stopped: state.stopped,
  };
}

const results = new Map();
const caseOps = [];

async function addCase(id, ops) {
  caseOps.push({ id, ops });
  results.set(id, await runOps(ops));
}

// ---- case table (one per overlay-control.test.mjs test, plus validation) ---

await addCase("accept-revision-order", [
  { op: "accept", value: { enabled: true, revision: 3 } },
  { op: "accept", value: { enabled: false, revision: 2 } },
  { op: "accept", value: { enabled: false, revision: 3 } },
  { op: "accept", value: { enabled: "false", revision: 4 } },
  { op: "accept", value: { enabled: false, revision: 4 } },
]);
await addCase("event-beats-snapshot", [
  { op: "connect", events: [{ payload: { enabled: false, revision: 2 } }], snapshot: { enabled: true, revision: 0 } },
]);
await addCase("failed-save-keeps-state", [
  { op: "accept", value: { enabled: true, revision: 1 } },
  { op: "setEnabled", enabled: false, result: { error: "disk full" } },
  { op: "setEnabled", enabled: false, result: { value: { enabled: false, revision: 2 } } },
]);
await addCase("late-save-cannot-override", [
  { op: "accept", value: { enabled: true, revision: 1 } },
  { op: "setEnabled", enabled: true, result: { value: { enabled: true, revision: 2 } }, thenAccept: { enabled: false, revision: 4 } },
]);
await addCase("invalid-snapshot-fails-closed", [
  { op: "connect", snapshot: null },
]);
await addCase("failed-hydration-after-event", [
  { op: "connect", events: [{ payload: { enabled: false, revision: 4 } }], snapshot: { error: "old request failed" } },
]);
await addCase("dispose-during-registration", [
  { op: "connect", disposeBeforeSubscribeResolve: true, snapshot: { enabled: true, revision: 0 } },
]);
await addCase("newer-event-prevents-stale-error", [
  { op: "accept", value: { enabled: true, revision: 1 } },
  { op: "setEnabled", enabled: false, result: { error: "old request failed" }, thenAccept: { enabled: false, revision: 4 } },
]);
await addCase("save-failure-after-dispose", [
  { op: "accept", value: { enabled: true, revision: 1 } },
  { op: "setEnabled", enabled: false, result: { error: "late failure" }, disposeBeforeResolve: true },
]);
await addCase("dispose-keeps-latest-state", [
  { op: "accept", value: { enabled: true, revision: 5 } },
  { op: "dispose" },
  { op: "accept", value: { enabled: false, revision: 6 } },
]);
await addCase("accept-non-integer-revision", [
  { op: "accept", value: { enabled: true, revision: 1.5 } },
]);
await addCase("accept-negative-revision", [
  { op: "accept", value: { enabled: true, revision: -1 } },
]);
await addCase("accept-safe-integer-limit", [
  { op: "accept", value: { enabled: true, revision: 9007199254740991 } },
  { op: "accept", value: { enabled: false, revision: 9007199254740992 } },
]);
await addCase("accept-missing-fields", [
  { op: "accept", value: { enabled: true } },
  { op: "accept", value: { revision: 1 } },
  { op: "accept", value: null },
]);

FixedDate.__overlayControlOracle = (id) => results.get(id);

export default {
  module: "overlay_control",
  scripts: [],
  cases: caseOps.map(({ id, ops }) => ({ id, fn: "Date.__overlayControlOracle", args: [id, ops] })),
};
