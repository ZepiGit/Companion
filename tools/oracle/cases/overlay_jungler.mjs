// Golden cases for the `overlay_jungler` module of companion-core (the pure
// side of the enemy jungle tracker, ui/jungle-tracker.js).
//
// jungle-tracker.js assigns window.JungleTracker inside an IIFE, so the shared
// loadUi() sandbox cannot see it. This module loads the real script into its
// own sandbox and inserts the oracle bridge before the IIFE closes, so the
// bridge shares the closures' scope. scripts stays empty; run.mjs's loadUi call
// is a no-op. The controller, the speech callouts (ticket 36) and every DOM
// view stay out: the oracle records the pure functions the porting map names
// (validateSnapshot, deriveJunglerStatus, unseenFactor, spreadFactor, blobSpecs,
// heatmapPlan) plus the helpers those functions feed (freshness, css rect,
// colour, fade plan, sighting strip, config normalisation).
//
// args[0] names the function, args[1..] are its inputs. The Rust test dispatches
// on args[0]. Time and the random-free decisions travel as arguments.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const SOURCE = readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "jungle-tracker.js"), "utf8");

const BRIDGE = `
  Date.__junglerOracle = function (name) {
    const a = Array.prototype.slice.call(arguments, 1);
    if (name === "fadePlan") return fadePlan(a[0]);
    // describeJungler takes a translator. A string argument names one of two
    // deterministic stand-ins, so the golden file stays JSON.
    if (name === "describeJungler") {
      const translator = a[1] === "echo-vars"
        ? (key, vars) => key + (vars ? JSON.stringify(vars) : "")
        : (key) => key;
      return describeJungler(a[0], translator);
    }
    const fns = {
      validateSnapshot: validateSnapshot, deriveJunglerStatus: deriveJunglerStatus,
      spreadFactor: spreadFactor, unseenFactor: unseenFactor, frameFactor: frameFactor,
      heatColor: heatColor, blobSpecs: blobSpecs, centerAlpha: centerAlpha,
      heatmapPlan: heatmapPlan, minimapCssRect: minimapCssRect,
      probabilityFresh: probabilityFresh, nextHeatDeadlineMs: nextHeatDeadlineMs,
      sightingStrip: sightingStrip, describeJungler: describeJungler,
      normalizeConfig: normalizeConfig, buildConfig: buildConfig,
    };
    const fn = fns[name];
    if (!fn) throw new Error("unknown jungler oracle function " + name);
    // buildConfig throws on an out-of-range patch. Record the message instead of
    // aborting the oracle run; every other function returns a value.
    if (name === "buildConfig") {
      try { return { ok: fn.apply(null, a) }; }
      catch (error) { return { error: String(error && error.message || error) }; }
    }
    return fn.apply(null, a);
  };
  // The fade of createHeatmapRenderer as data, with the clock injected. One
  // entry per rAF callback: whether it draws and the progress it would draw.
  // The first callback and the first callback with progress >= 1 always draw;
  // in between only the first callback at or after each k * (1000/30) ms
  // deadline draws (CHANGELOG: 30 Hz, 350 ms, phase-locked to the fade start).
  function fadePlan(input) {
    const start = input.startMs, fade = HEAT.fadeMs, interval = 1000 / HEAT.drawHz;
    let nextDue = -Infinity;
    const frames = [];
    for (const at of input.callbacksMs) {
      const elapsed = at - start;
      const progress = Math.min(1, Math.max(0, elapsed / fade));
      const draw = progress >= 1 || elapsed >= nextDue;
      frames.push({ elapsed: elapsed, progress: progress, draw: draw });
      if (draw) nextDue = (Math.floor(Math.max(0, elapsed) / interval) + 1) * interval;
      if (progress >= 1) break;
    }
    return { fadeMs: fade, drawHz: HEAT.drawHz, frames: frames };
  }
`;

const CLOSE = "})();";
const closeAt = SOURCE.lastIndexOf(CLOSE);
if (closeAt < 0) throw new Error("jungle-tracker.js: IIFE-Ende nicht gefunden");
const sandbox = { window: {}, console, Date };
vm.createContext(sandbox);
vm.runInContext(
  `${SOURCE.slice(0, closeAt)}\n${BRIDGE}\n${SOURCE.slice(closeAt)}`,
  sandbox,
  { filename: "ui/jungle-tracker.js" },
);

const ORACLE = "Date.__junglerOracle";

const NOW = 1_800_000_000_000;
const CONFIG = { enabled: true, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 };
const GEOMETRY = {
  gameClientRectPx: { x: 100, y: 50, width: 1920, height: 1080 },
  minimapRectPx: { x: 1520, y: 680, width: 380, height: 380 },
};
const CELLS = [{ x: 0.5, y: 0.5, p: 0.4 }, { x: 0.25, y: 0.75, p: 0.1 }];
const frame = (extra = {}) => ({
  type: "jungler_probability", champion: "Hecarim", cells: CELLS, unseen_s: 5, spread: 0.1, is_dead: false,
  respawn_in_s: null, game_time: 600, timestamp: NOW / 1000, ...extra,
});
const jungler = (extra = {}) => ({
  champion: "Hecarim", championId: 120, isDead: false, respawnSeconds: null, location: null, region: null,
  lastKnownLocation: null, miaDuration: 0, isMia: false, lastSeenAtGameTime: null, ...extra,
});
const snap = (extra = {}) => ({
  schemaVersion: 1, revision: 1, sessionKey: "g1", gameTime: 600, status: "tracking", reason: null,
  config: { ...CONFIG }, observedAtUnixMs: NOW, geometry: GEOMETRY, jungler: jungler(),
  probability: frame(), sighting: null, ...extra,
});
const ctx = (extra = {}) => ({ nowMs: NOW, gameLive: true, probabilityReceivedAt: NOW, ...extra });

const call = (id, name, ...args) => ({ id, fn: ORACLE, args: [name, ...args] });

// 60 Hz rAF with a 1 ms offset, the M3b probe: deadlines stay off exact
// floating-point boundaries. The fade starts at 5000.
const raf60 = [];
for (let k = 1; k < 40; k++) raf60.push(5000 + 1 + k * (1000 / 60));

const cases = [
  call("validate-ok", "validateSnapshot", snap()),
  call("validate-wrong-schema", "validateSnapshot", snap({ schemaVersion: 2 })),
  call("validate-unknown-status", "validateSnapshot", snap({ status: "running" })),
  call("validate-negative-revision", "validateSnapshot", snap({ revision: -1 })),
  call("validate-fractional-revision", "validateSnapshot", snap({ revision: 1.5 })),
  call("validate-huge-revision", "validateSnapshot", snap({ revision: Number.MAX_SAFE_INTEGER + 1 })),
  call("validate-bad-config", "validateSnapshot", snap({ config: { ...CONFIG, lostAfterSeconds: "x" } })),
  call("validate-missing", "validateSnapshot", null),
  call("validate-disabled-drops-carry", "validateSnapshot", snap({ status: "disabled", sessionKey: null, sighting: { type: "jungler_sighting", champion: "H", location: "Dragon Pit", region: "river", unseen_s: 1, game_time: 1, timestamp: 1, reason: "appeared" } })),
  call("validate-waiting-drops-carry", "validateSnapshot", snap({ status: "waiting_game", sessionKey: null })),
  call("validate-drops-bad-cells", "validateSnapshot", snap({ probability: frame({ cells: [{ x: 0.1, y: 0.2, p: 0.3 }, { x: "a", y: 0, p: 1 }, null] }) })),
  call("validate-frame-without-cells", "validateSnapshot", snap({ probability: { ...frame(), cells: undefined } })),
  call("validate-frame-wrong-type", "validateSnapshot", snap({ probability: frame({ type: "other" }) })),
  call("validate-frame-missing-spread", "validateSnapshot", snap({ probability: frame({ spread: undefined }) })),
  call("validate-sighting-bad-reason", "validateSnapshot", snap({ sighting: { type: "jungler_sighting", champion: "H", location: "Dragon Pit", region: "", unseen_s: 0, game_time: 1, timestamp: 1, reason: "left" } })),
  call("validate-sighting-empty-location", "validateSnapshot", snap({ sighting: { type: "jungler_sighting", champion: "H", location: "", region: "", unseen_s: 0, game_time: 1, timestamp: 1, reason: "appeared" } })),
  call("validate-session-null", "validateSnapshot", snap({ sessionKey: null })),
  call("validate-session-number", "validateSnapshot", snap({ sessionKey: 5 })),
  call("validate-negative-observed", "validateSnapshot", snap({ observedAtUnixMs: -1 })),
  call("validate-geometry-zero-width", "validateSnapshot", snap({ geometry: { gameClientRectPx: { x: 0, y: 0, width: 0, height: 10 }, minimapRectPx: GEOMETRY.minimapRectPx } })),
  call("validate-no-geometry", "validateSnapshot", snap({ geometry: null })),
  call("validate-jungler-partial", "validateSnapshot", snap({ jungler: { champion: 5, isDead: 1, miaDuration: -3, location: "" } })),
  call("validate-lost-after-clamped", "validateSnapshot", snap({ config: { ...CONFIG, lostAfterSeconds: 9999 } })),
  call("validate-lost-after-rounded", "validateSnapshot", snap({ config: { ...CONFIG, lostAfterSeconds: 14.6 } })),

  call("status-none", "deriveJunglerStatus", null),
  call("status-dead-beats-spotted", "deriveJunglerStatus", jungler({ isDead: true, location: "Dragon Pit", respawnSeconds: 12.2 })),
  call("status-dead-unknown-respawn", "deriveJunglerStatus", jungler({ isDead: true })),
  call("status-dead-negative-respawn", "deriveJunglerStatus", jungler({ isDead: true, respawnSeconds: -2 })),
  call("status-spotted-beats-mia", "deriveJunglerStatus", jungler({ location: "Red Krugs", isMia: true, miaDuration: 90 })),
  call("status-mia-without-evidence", "deriveJunglerStatus", jungler({ isMia: true })),
  call("status-never-seen", "deriveJunglerStatus", jungler()),
  call("status-mia-warning", "deriveJunglerStatus", jungler({ isMia: true, miaDuration: 44.9, lastKnownLocation: "Top River" })),
  call("status-mia-danger", "deriveJunglerStatus", jungler({ isMia: true, miaDuration: 45, lastKnownLocation: "Top River" })),
  call("status-fading", "deriveJunglerStatus", jungler({ miaDuration: 8, lastKnownLocation: "Top River" })),
  call("status-mia-by-last-seen", "deriveJunglerStatus", jungler({ isMia: true, lastSeenAtGameTime: 500 })),

  call("describe-none", "describeJungler", { kind: "none", level: "muted", location: null, seconds: 0 }, "key"),
  call("describe-dead", "describeJungler", { kind: "dead", level: "safe", location: "Top River", seconds: 13 }, "echo-vars"),
  call("describe-dead-unknown", "describeJungler", { kind: "dead", level: "safe", location: null, seconds: null }, "key"),
  call("describe-mia", "describeJungler", { kind: "mia", level: "danger", location: null, seconds: 90 }, "echo-vars"),
  call("describe-fading", "describeJungler", { kind: "fading", level: "info", location: "Top River", seconds: 8 }, "echo-vars"),
  call("describe-unknown-kind", "describeJungler", { kind: "weird" }, "key"),

  call("spread-zero", "spreadFactor", 0),
  call("spread-negative", "spreadFactor", -1),
  call("spread-full", "spreadFactor", 0.3),
  call("spread-above", "spreadFactor", 1),
  call("spread-mid", "spreadFactor", 0.15),
  call("unseen-zero", "unseenFactor", 0),
  call("unseen-negative", "unseenFactor", -2),
  call("unseen-full", "unseenFactor", 2.5),
  call("unseen-above", "unseenFactor", 9),
  call("unseen-mid", "unseenFactor", 1.25),
  call("frame-factor", "frameFactor", frame()),

  call("color-low", "heatColor", 0),
  call("color-high", "heatColor", 1),
  call("color-mid", "heatColor", 0.2),
  call("color-clamped", "heatColor", 5),
  call("blobs-two-cells", "blobSpecs", [{ x: 0.5, y: 0.5, p: 0.4 }, { x: 0.25, y: 0.75, p: 0.2 }], { width: 400, height: 300 }, 1),
  call("blobs-zero-probability", "blobSpecs", [{ x: 0.5, y: 0.5, p: 0 }], { width: 400, height: 300 }, 1),
  call("blobs-zero-factor", "blobSpecs", CELLS, { width: 400, height: 300 }, 0),
  call("blobs-negative-cell", "blobSpecs", [{ x: 0.5, y: 0.5, p: -1 }, { x: 0.2, y: 0.2, p: 0.5 }], { width: 200, height: 200 }, 2),
  call("center-alpha", "centerAlpha", 0.4, 0.4, 1),
  call("center-alpha-no-max", "centerAlpha", 0.4, 0, 1),

  call("plan-before-115", "heatmapPlan", snap({ probability: frame({ game_time: 74.9 }) }), ctx()),
  call("plan-at-115", "heatmapPlan", snap({ probability: frame({ game_time: 75 }) }), ctx()),
  call("plan-null-game-time", "heatmapPlan", snap({ probability: frame({ game_time: null }) }), ctx()),
  call("plan-fresh-3499", "heatmapPlan", snap(), ctx({ nowMs: NOW + 3499 })),
  call("plan-expired-3500", "heatmapPlan", snap(), ctx({ nowMs: NOW + 3500 })),
  call("plan-no-cells", "heatmapPlan", snap({ probability: frame({ cells: [] }) }), ctx()),
  call("plan-clock-step-back", "heatmapPlan", snap(), ctx({ nowMs: NOW - 1000 })),
  call("plan-clock-step-back-too-far", "heatmapPlan", snap(), ctx({ nowMs: NOW - 1001 })),
  call("plan-no-receipt", "heatmapPlan", snap(), ctx({ probabilityReceivedAt: null })),
  call("plan-dead-respawn", "heatmapPlan", snap({ probability: frame({ is_dead: true, respawn_in_s: 20.6, cells: [] }) }), ctx()),
  call("plan-dead-unknown", "heatmapPlan", snap({ probability: frame({ is_dead: true, respawn_in_s: null }) }), ctx()),
  call("plan-dead-negative", "heatmapPlan", snap({ probability: frame({ is_dead: true, respawn_in_s: -4 }) }), ctx()),
  call("plan-heatmap-off", "heatmapPlan", snap({ config: { ...CONFIG, heatmapEnabled: false } }), ctx()),
  call("plan-tracker-off", "heatmapPlan", snap({ config: { ...CONFIG, enabled: false } }), ctx()),
  call("plan-needs-calibration", "heatmapPlan", snap({ status: "needs_calibration" }), ctx()),
  call("plan-no-geometry", "heatmapPlan", snap({ geometry: null }), ctx()),
  call("plan-stale-game", "heatmapPlan", snap(), ctx({ gameLive: false })),
  call("plan-moving", "heatmapPlan", snap(), ctx({ moving: true })),
  call("plan-not-allowed", "heatmapPlan", snap(), ctx({ allowed: false })),
  call("plan-no-snapshot", "heatmapPlan", null, ctx()),
  call("plan-no-frame", "heatmapPlan", snap({ probability: null }), ctx()),

  call("fresh-ok", "probabilityFresh", NOW, NOW + 1000),
  call("fresh-no-receipt", "probabilityFresh", null, NOW),
  call("css-rect", "minimapCssRect", GEOMETRY, { x: 100, y: 50, scale: 2 }),
  call("css-rect-zero-scale", "minimapCssRect", GEOMETRY, { x: 0, y: 0, scale: 0 }),
  call("css-rect-null", "minimapCssRect", null, { x: 0, y: 0, scale: 1 }),
  call("deadline-both", "nextHeatDeadlineMs", snap(), { at: NOW - 1000 }, NOW, NOW),
  call("deadline-none", "nextHeatDeadlineMs", snap({ probability: null }), null, NOW, null),
  call("deadline-past", "nextHeatDeadlineMs", snap(), { at: NOW - 20000 }, NOW, NOW - 4000),

  call("strip-fresh", "sightingStrip", snap({ sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "appeared" } }), NOW + 1000, NOW),
  call("strip-stale", "sightingStrip", snap({ sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "moved" } }), NOW + 6000, NOW),
  call("strip-expired", "sightingStrip", snap({ sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "appeared" } }), NOW + 180001, NOW),
  call("strip-boundary", "sightingStrip", snap({ sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "appeared" } }), NOW + 180000, NOW),
  call("strip-no-receipt", "sightingStrip", snap({ sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "appeared" } }), NOW, null),
  call("strip-no-session", "sightingStrip", snap({ sessionKey: null, sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "appeared" } }), NOW, NOW),
  call("strip-empty-session", "sightingStrip", snap({ sessionKey: "", sighting: { type: "jungler_sighting", location: "Dragon Pit", reason: "appeared" } }), NOW, NOW),
  call("strip-none", "sightingStrip", snap(), NOW, NOW),

  call("config-null", "normalizeConfig", null),
  call("config-missing-flag", "normalizeConfig", { enabled: true, heatmapEnabled: true, calloutsEnabled: true }),
  call("config-ok", "normalizeConfig", CONFIG),
  call("build-patch", "buildConfig", { lostAfterSeconds: 25 }, CONFIG),
  call("build-out-of-range", "buildConfig", { lostAfterSeconds: 9 }, CONFIG),
  call("build-too-high", "buildConfig", { lostAfterSeconds: 301 }, CONFIG),
  call("build-no-base", "buildConfig", { enabled: false }, null),

  call("fade-30hz", "fadePlan", { startMs: 5000, callbacksMs: raf60 }),
  call("fade-milestones", "fadePlan", { startMs: 2000, callbacksMs: [2005, 2020, 2034, 2040, 2351] }),
  call("fade-reduced-single", "fadePlan", { startMs: 0, callbacksMs: [0] }),
];

export default { module: "overlay_jungler", scripts: [], cases };
