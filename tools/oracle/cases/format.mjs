// Golden cases for the `format` module of companion-core (the dom.js
// formatters pct, fmtTime and timeAgo shared by every window).
//
// dom.js assigns window.log at load time, so the shared loadUi() sandbox
// (which has no window) cannot load it. Like cases/minimap.mjs this module
// loads the real ui/dom.js into its own sandbox { window, console,
// Date: FixedDate } — the same pinned clock, no second clock. scripts stays
// empty so run.mjs's loadUi call is a no-op, and the dispatcher attached to
// FixedDate at import time executes the named dom.js function inside that
// sandbox. The golden file stays self-describing: args[0] names the function
// and tests/profile.rs dispatches on it.
//
// timeAgo reads Date.now() (the pinned ORACLE_NOW_MS anchor). The Rust port
// takes `now` as an explicit parameter — the tests replay every case with
// now = 1700000000000. RelativeTimeFormat is locale-bound ICU the crate
// cannot depend on: the sandbox has no I18N, so dom.js falls back to "en"
// with numeric: "auto" — the port covers exactly these en strings.
//
// The future cases pin a real dom.js quirk: a future timestamp yields a
// NEGATIVE diff, whose floor is always < 60, so every future timestamp lands
// in the seconds bucket ("in 120 seconds", never minutes) and groupings use
// the en thousands comma ("in 3,600 seconds").

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DOM = join(CASES_DIR, "..", "..", "..", "ui", "dom.js");

// Private oracle sandbox for the window-assigning script. dom.js touches
// nothing else at load time (log() only touches document when called).
const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_DOM, "utf8"), sandbox, { filename: "ui/dom.js" });

// Host-side bridge: called inside run.mjs's sandbox as Date.__formatOracle,
// evaluates the named dom.js function in the private sandbox. None of the
// three formatters returns undefined.
FixedDate.__formatOracle = (name, ...args) => {
  sandbox.__formatArgs = args;
  return vm.runInContext(
    `(${name}).apply(globalThis, globalThis.__formatArgs)`,
    sandbox,
    { filename: `oracle:${name}` },
  );
};

// The pinned clock anchor every timeAgo case is relative to.
const NOW = 1700000000000;
const at = (offsetMs) => NOW + offsetMs;
const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

const c = (id, ...args) => ({ id, fn: "Date.__formatOracle", args });

export default {
  module: "format",
  scripts: [],
  cases: [
    // pct: one fractional digit, always a trailing unit sign.
    c("pct-half", "pct", 0.5),
    c("pct-one", "pct", 1),
    c("pct-zero", "pct", 0),
    c("pct-precision", "pct", 0.1234),
    c("pct-rounds-up", "pct", 0.9999),
    c("pct-seven", "pct", 0.07),
    c("pct-over-one", "pct", 2.5),

    // fmtTime: m:ss, seconds zero padded, floor on both parts.
    c("time-zero", "fmtTime", 0),
    c("time-sub-second", "fmtTime", 59.9),
    c("time-one-minute", "fmtTime", 60),
    c("time-two-five", "fmtTime", 125),
    c("time-twenty", "fmtTime", 1200),
    c("time-last-minute", "fmtTime", 3599),
    c("time-sixty-minutes", "fmtTime", 3600),

    // timeAgo past: now is the pinned clock; the JS reads Date.now().
    c("ago-now", "timeAgo", at(0)),
    c("ago-seconds", "timeAgo", at(-5_000)),
    c("ago-59-seconds", "timeAgo", at(-59_000)),
    c("ago-one-minute", "timeAgo", at(-MIN)),
    c("ago-25-minutes", "timeAgo", at(-25 * MIN)),
    c("ago-59-minutes", "timeAgo", at(-59 * MIN)),
    c("ago-one-hour", "timeAgo", at(-HOUR)),
    c("ago-23-hours", "timeAgo", at(-23 * HOUR)),
    c("ago-yesterday", "timeAgo", at(-DAY)),
    c("ago-two-days", "timeAgo", at(-2 * DAY)),
    c("ago-30-days", "timeAgo", at(-30 * DAY)),
    // timeAgo future: the same buckets in the other direction.
    c("ago-in-30-seconds", "timeAgo", at(30_000)),
    c("ago-in-two-minutes", "timeAgo", at(2 * MIN)),
    c("ago-in-one-hour", "timeAgo", at(HOUR)),
    c("ago-tomorrow", "timeAgo", at(DAY)),
    c("ago-in-two-days", "timeAgo", at(2 * DAY)),
  ],
};
