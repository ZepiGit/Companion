// Golden cases for the controller half of `companion_core::overlay::augments`
// (`AugmentSelection.create` of ui/augment-selection.js): which snapshots of
// the `augment-selection` stream are accepted, what the controller keeps of
// them, when the cards are visible and which rating label each card earns.
//
// The script is an IIFE that assigns window.AugmentSelection, so the shared
// loadUi() sandbox cannot see it. This module loads the real script into a
// node:vm context, exactly as ui/tests/augment-selection.test.mjs does, drives
// the controller with the ops of a case and records its state after every op.
// The clock is a hand-moved millisecond counter shared by the controller's
// `now`, its scheduler and `wallNow` (1000 s plus the elapsed time), so every
// timer the controller sets fires inside the op that advances past it.
//
// Every case is pre-run once at import time and the dispatcher only looks the
// result up by id; cases record fn: "Date.__augmentSelectionOracle" with args
// [id, setup, ops]. Ops:
//   accept   — client.accept(payload, transportAge)
//   enabled  — client.setEnabled(value, authoritative)
//   advance  — the clock moves and every due timer fires
//   hold     — keep client.get().choices[slot] under a name, to rate it later
// The result is one entry per state: the one before the first op, then one per
// op. A state is { accepted, open, visible, current, ratings, held } with
// `current` the part of client.get() the consumers read, `ratings` the label of
// each current choice ("–" is the unrated mark, recorded as null) and `held`
// the label of each held choice.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const SOURCE = readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "augment-selection.js"), "utf8");

function boot(setup) {
  let time = 0;
  let id = 0;
  const timers = new Map();
  const context = vm.createContext({ window: {}, performance: { now: () => time }, setTimeout, clearTimeout });
  vm.runInContext(SOURCE, context, { filename: "ui/augment-selection.js" });
  const options = {
    now: () => time,
    wallNow: () => 1000 + time / 1000,
    schedule(fn, delay) { timers.set(++id, { fn, at: time + delay }); return id; },
    cancel(handle) { timers.delete(handle); },
  };
  if (setup.enabled === false) options.enabled = false;
  const client = context.window.AugmentSelection.create(options);
  const advance = (ms) => {
    time += ms;
    for (const [handle, timer] of [...timers]) {
      if (timer.at <= time) { timers.delete(handle); timer.fn(); }
    }
  };
  return { client, advance, timers };
}

const label = (value) => (value === "–" ? null : value);

function capture(app, held, accepted) {
  const { client } = app;
  const current = client.get();
  return {
    accepted,
    open: client.isOpen(),
    visible: client.isVisible(),
    current: current && {
      generation: current.generation,
      revision: current.revision,
      phase: current.phase,
      dialogVisibility: current.dialogVisibility,
      offerId: current.offerId ?? null,
      matchSessionId: current.matchSessionId ?? null,
      championId: current.championId ?? null,
      mode: current.mode ?? null,
      modeVariant: current.modeVariant ?? null,
      uncertaintyReason: current.uncertaintyReason ?? null,
      hasGeometry: !!current.geometry,
      choices: current.choices.map((choice) => ({
        slot: choice.slot, key: choice.key, hasCardRect: !!choice.cardRectPx,
      })),
    },
    ratings: current ? current.choices.map((choice) => label(client.rating(choice))) : [],
    held: Object.fromEntries(Object.entries(held).map(([name, choice]) => [name, label(client.rating(choice))])),
  };
}

function run(setup, ops) {
  const app = boot(setup);
  const held = {};
  const states = [capture(app, held, null)];
  for (const op of ops) {
    let accepted = null;
    if (op.op === "accept") accepted = app.client.accept(op.payload, op.transportAge ?? 0);
    else if (op.op === "enabled") app.client.setEnabled(op.value, op.authoritative ?? true);
    else if (op.op === "advance") app.advance(op.ms);
    else if (op.op === "hold") held[op.name] = app.client.get().choices[op.slot];
    else throw new Error(`unknown augment selection oracle op ${op.op}`);
    states.push(capture(app, held, accepted));
  }
  return states;
}

// The snapshot of ui/tests/augment-selection.test.mjs `snap`: a visible Mayhem
// offer with three rated cards on a 1920x1080 client at x = -1920.
function snap(extra = {}) {
  const rating = {
    metadataSchema: 3, sourcePopulation: "champion-mode", evaluatedAtUnixSeconds: 1000,
    retrievedAtUnixSeconds: 1000, sourceGeneratedAtUnixSeconds: 900, sourceMaxAgeSeconds: 172800,
    ttlSeconds: 3600, dataVersion: "fixture", modeVariant: null, sourceVariant: null, sourcePatch: "16.20",
    sourceUrl: "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=84",
    applicability: "base-only", status: "available", label: "S", provider: "blitz.gg", scale: "S/A/B/C/D",
    championId: 84, mode: "mayhem", scope: "champion", tierId: 1, pickRate: null,
  };
  return {
    schemaVersion: 1, generation: 1, revision: 1, matchSessionId: "m", offerId: "offer1", offerRevision: 1,
    ratingRevision: 0, championId: 84, mode: "mayhem", modeVariant: "standard", phase: "pending_visible",
    dialogVisibility: "visible", gameForeground: true, gameMinimized: false, evidenceTtlMs: 1200,
    freshnessAgeMs: 0, visibilityAgeMs: 0, identityAgeMs: 0,
    geometry: { coordinateSpace: "capture_px", captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: -1920, y: 0, width: 1920, height: 1080 } },
    choices: [0, 1, 2].map((slot) => ({
      slot, key: `id${slot}`, localizedName: `Card ${slot}`, identityConfidence: 1,
      cardRectPx: { x: 200 + slot * 300, y: 100, width: 200, height: 400 }, rating: { ...rating },
    })),
    ...extra,
  };
}

const accept = (payload, transportAge) => (transportAge === undefined ? { op: "accept", payload } : { op: "accept", payload, transportAge });
const enabled = (value, authoritative) => (authoritative === undefined ? { op: "enabled", value } : { op: "enabled", value, authoritative });
const advance = (ms) => ({ op: "advance", ms });
const hold = (name, slot) => ({ op: "hold", name, slot });

const MAYHEM_URL = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments";
const cases = [];
const addCase = (id, setup, ops) => cases.push({ id, setup, ops });

// Master switch and generations (augment-selection.test.mjs 1-3).
addCase("master-off-clears-and-needs-a-fresh-generation", {}, [
  accept(snap()), enabled(false), accept(snap({ revision: 20 })), enabled(true),
  accept(snap({ revision: 21 })), accept(snap({ generation: 2 })),
]);
addCase("generation-before-master-on-accepts-its-next-revision", {}, [
  accept(snap({ revision: 200 })), enabled(false),
  accept(snap({ generation: 2, revision: 1, phase: "idle", matchSessionId: null, choices: [], geometry: null })),
  accept(snap({ generation: 3, revision: 1 })), enabled(true),
  accept(snap({ generation: 2, revision: 2 })), accept(snap({ generation: 3, revision: 1 })),
  accept(snap({ generation: 3, revision: 2 })),
]);
addCase("idle-of-a-new-session-is-not-the-stopped-session", {}, [
  accept(snap()), enabled(false),
  accept(snap({ generation: 2, phase: "idle", matchSessionId: null, choices: [], geometry: null })),
  accept(snap({ generation: 3, phase: "idle", choices: [], geometry: null })),
  enabled(true), accept(snap({ generation: 3, revision: 2 })),
]);
addCase("master-unknown-at-boot-lets-the-first-snapshot-hydrate", { enabled: false }, [
  enabled(true, false), accept(snap()), enabled(false, false), accept(snap({ revision: 2 })),
  enabled(true, false), accept(snap({ revision: 3 })),
]);
addCase("born-disabled-buffers-nothing-and-records-the-revision", { enabled: false }, [
  accept(snap({ revision: 5 })), enabled(true), accept(snap({ revision: 5 })), accept(snap({ revision: 6 })),
]);

// Offer retention and the hidden dialog (4).
addCase("uncertain-collapse-retains-the-offer-through-the-ttl", {}, [
  accept(snap()),
  accept(snap({ revision: 2, phase: "pending_hidden", dialogVisibility: "unknown", geometry: null, uncertaintyReason: "cards_not_visible" })),
  advance(10000), accept(snap({ revision: 3 })), accept(snap({ revision: 4, phase: "resolved", choices: [] })),
]);
addCase("dialog-hidden-keeps-the-order-but-not-the-visibility", {}, [
  accept(snap()),
  accept(snap({ revision: 2, phase: "pending_hidden", dialogVisibility: "hidden", geometry: null, gameForeground: false })),
]);

// Rating admission (5-8).
addCase("unknown-live-variant-admits-a-champion-mode-population", {}, (() => {
  const s = snap({ modeVariant: null });
  s.choices.forEach((c) => { c.rating.modeVariant = null; c.rating.sourceVariant = null; });
  return [accept(s)];
})());
for (const queueId of [1700, 1710, 1740, 2400, 3270]) {
  addCase(`mode-wide-basis-tiers-without-invented-variants-queue-${queueId}`, {}, (() => {
    const mode = [2400, 3270].includes(queueId) ? "mayhem" : "arena";
    const url = `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/${mode === "arena" ? "arena" : "aram_mayhem"}_augments`;
    const wide = (s, extra) => {
      Object.assign(s.choices[0].rating, { mode, scope: "mode", sourcePopulation: "mode", sourceUrl: url, championId: null, modeVariant: null, sourceVariant: null, ...extra });
      s.choices[1].rating = null;
      s.choices[2].rating = null;
      return s;
    };
    return [
      accept(wide(snap({ mode, modeVariant: null, queueId }), {})),
      accept(wide(snap({ mode, modeVariant: null, queueId, generation: 2 }), { sourceVariant: "standard" })),
    ];
  })());
}
addCase("mode-wide-scope-stays-distinct-and-foreign-variants-are-unrated", {}, (() => {
  const s = snap();
  Object.assign(s.choices[0].rating, { scope: "mode", sourcePopulation: "mode", championId: null, sourceUrl: MAYHEM_URL });
  s.choices[1].rating.modeVariant = "bravery";
  delete s.choices[2].rating.dataVersion;
  return [accept(s)];
})());
[
  ["label-gold", (r) => { r.label = "gold"; }],
  ["label-s-plus", (r) => { r.label = "S+"; }],
  ["ttl-zero", (r) => { r.ttlSeconds = 0; }],
  ["evaluated-in-the-future", (r) => { r.evaluatedAtUnixSeconds = 1001; }],
  ["retrieved-longer-ago-than-the-ttl", (r) => { r.evaluatedAtUnixSeconds = 0; r.ttlSeconds = 100; }],
].forEach(([name, mutate]) => {
  const s = snap();
  mutate(s.choices[0].rating);
  addCase(`unknown-scale-label-or-expired-source-${name}`, {}, [accept(s)]);
});
// Source freshness on the monotonic wall: the rating outlives the snapshot.
addCase("source-ages-out-while-the-snapshot-stays-fresh", {}, (() => {
  const s = snap({ evidenceTtlMs: 1200 });
  s.choices.forEach((c) => { c.rating.ttlSeconds = 1; c.rating.evaluatedAtUnixSeconds = 1000; c.rating.retrievedAtUnixSeconds = 1000; });
  return [accept(s), advance(600), advance(500)];
})());
addCase("source-fields-are-all-required", {}, (() => {
  const mutations = [
    (r) => { r.metadataSchema = 2; }, (r) => { r.provider = "other"; }, (r) => { r.status = "stale"; },
    (r) => { r.mode = "arena"; }, (r) => { r.applicability = "flex"; }, (r) => { r.scale = "1-5"; },
    (r) => { r.scale = ["S", "A", "B", "C", "D"]; }, (r) => { r.sourcePatch = "garbage"; }, (r) => { r.sourcePatch = "16.20.3"; },
    (r) => { r.sourceUrl = "https://example.test/"; }, (r) => { r.dataVersion = ""; },
    (r) => { r.sourceGeneratedAtUnixSeconds = 1001; }, (r) => { r.sourceMaxAgeSeconds = 172801; },
    (r) => { r.ttlSeconds = 3601; }, (r) => { r.ttlSeconds = 1.5; }, (r) => { r.championId = 85; },
    (r) => { r.scope = "champion-base-only"; }, (r) => { r.scope = "other"; },
  ];
  const ops = [];
  let revision = 1;
  for (const mutate of mutations) {
    const next = snap({ gamePatch: "16.20.1", revision: ++revision });
    mutate(next.choices[0].rating);
    ops.push(accept(next));
  }
  return ops;
})());
addCase("live-game-patch-must-match-the-source-patch", {}, [
  accept(snap({ gamePatch: "16.20.4" })), accept(snap({ gamePatch: "16.21", revision: 2 })),
  accept(snap({ gamePatch: null, revision: 3 })),
]);
addCase("ratings-of-one-offer-need-one-provider-and-one-scale", {}, (() => {
  const s = snap();
  s.choices[1].rating.provider = "other";
  const t = snap({ revision: 2 });
  t.choices[1].rating.scale = "1-5";
  const u = snap({ revision: 3 });
  u.choices[2].rating = { ...u.choices[2].rating, status: "unavailable", provider: "other" };
  return [accept(s), accept(t), accept(u)];
})());
addCase("a-choice-without-identity-or-confidence-is-unrated", {}, (() => {
  const s = snap();
  s.choices[0].key = "";
  s.choices[1].rating.championId = 222;
  const t = snap({ revision: 2 });
  t.choices[0].identityConfidence = 0.98;
  t.choices[1].identityConfidence = 0.99;
  return [accept(s), accept(t)];
})());

// Reroll, session and champion identity (9, 10).
addCase("reroll-cannot-render-a-rating-through-a-saved-choice", {}, (() => {
  const next = snap({ revision: 2, offerRevision: 2 });
  next.choices[0].key = "replacement";
  next.choices[0].rating = null;
  return [accept(snap()), hold("old", 0), accept(next)];
})());
addCase("a-saved-choice-of-the-same-offer-stays-rated", {}, [
  accept(snap()), hold("same", 1), accept(snap({ revision: 2 })), hold("fresh", 1),
]);
addCase("same-generation-cannot-silently-switch-champion-or-session", {}, [
  accept(snap()), accept(snap({ revision: 2, championId: 222 })),
  accept(snap({ generation: 2, revision: 1, championId: 222, matchSessionId: "next" })),
]);
addCase("same-generation-cannot-switch-mode-variant-or-session", {}, [
  accept(snap()), accept(snap({ revision: 2, mode: "arena" })), accept(snap({ revision: 3, modeVariant: "bravery" })),
  accept(snap({ revision: 4, matchSessionId: "other" })), accept(snap({ revision: 5 })),
]);

// Visibility and lifetimes (12-19).
addCase("no-current-selection-before-a-confirmed-snapshot", {}, []);
addCase("alt-tab-hides-the-overlay-without-ending-the-live-selection", {}, [accept(snap({ gameForeground: false }))]);
addCase("minimised-or-unknown-foreground-never-shows-the-cards", {}, [
  accept(snap({ gameMinimized: true })), accept(snap({ revision: 2, gameMinimized: undefined })),
  accept(snap({ revision: 3, gameForeground: undefined })), accept(snap({ revision: 4, gameForeground: "yes" })),
  accept(snap({ revision: 5 })),
]);
addCase("expired-transport-hides-the-badges-and-invents-no-pick", {}, [accept(snap()), advance(1201)]);
addCase("the-ttl-boundary-is-strict", {}, [accept(snap()), advance(1199), advance(1)]);
addCase("same-content-higher-revision-renews-the-evidence", {}, [
  accept(snap()), advance(1000), accept(snap({ revision: 2 })), advance(1000),
]);
addCase("higher-rating-revision-cannot-renew-old-observation-ages", {}, [
  accept(snap()), advance(1000),
  accept(snap({ revision: 2, ratingRevision: 1, freshnessAgeMs: 1000, visibilityAgeMs: 1000 })), advance(201),
]);
addCase("visibility-and-identity-ages-have-their-own-deadline", {}, [
  accept(snap({ visibilityAgeMs: 1100 })), advance(99), advance(1),
  accept(snap({ revision: 2, identityAgeMs: 1100 })), advance(99), advance(1),
  accept(snap({ revision: 3, freshnessAgeMs: 1100 })), advance(99), advance(1),
]);
addCase("an-offer-that-arrives-expired-is-obscured-at-once", {}, [
  accept(snap({ freshnessAgeMs: 1200 })), accept(snap({ revision: 2, visibilityAgeMs: 1500 })),
  accept(snap({ revision: 3, identityAgeMs: 1200 })),
]);
addCase("the-ttl-is-the-payloads-and-never-above-1200", {}, [
  accept(snap({ evidenceTtlMs: 500 })), advance(499), advance(1),
  accept(snap({ revision: 2, evidenceTtlMs: 5000 })), advance(1199), advance(1),
  accept(snap({ revision: 3, evidenceTtlMs: null })), advance(1199), advance(1),
  accept(snap({ revision: 4, evidenceTtlMs: 0 })), accept(snap({ revision: 5, evidenceTtlMs: -5 })),
  accept(snap({ revision: 6, evidenceTtlMs: undefined })),
]);
addCase("a-hydration-reply-pays-for-the-time-it-took", {}, [
  accept(snap(), 1300), accept(snap({ revision: 2 }), 1000), advance(199), advance(1), accept(snap({ revision: 3 }), 0),
]);
addCase("terminal-snapshot-overrules-late-hydration-and-events", {}, [
  accept(snap({ revision: 5, phase: "resolved", choices: [] })), accept(snap({ revision: 4 })),
]);
addCase("new-generation-accepts-a-low-revision-and-rejects-an-older-session", {}, [
  accept(snap({ revision: 50 })), accept(snap({ generation: 2, revision: 1 })), accept(snap({ revision: 51 })),
]);
addCase("events-and-hydration-race-newer-event-wins", {}, [
  accept(snap({ revision: 9, phase: "resolved", choices: [] })), accept(snap({ revision: 1 }), 5),
]);

// The three-card rule and the shape every card must have (20).
addCase("fewer-than-three-cards-is-no-offer", {}, [
  accept(snap()), accept(snap({ revision: 2, choices: snap().choices.slice(0, 2) })),
  accept(snap({ revision: 3 })), accept(snap({ revision: 4, choices: snap().choices.slice(0, 1) })),
  accept(snap({ revision: 5 })), accept(snap({ revision: 6, choices: [] })),
]);
addCase("more-than-three-cards-is-no-offer", {}, [
  accept(snap({ choices: [...snap().choices, { ...snap().choices[0], slot: 3 }] })),
]);
addCase("two-cards-as-the-first-snapshot-show-nothing", {}, [
  accept(snap({ choices: snap().choices.slice(0, 2) })),
]);
for (const [name, mutate] of [
  ["slot-out-of-order", (s) => { s.choices[2].slot = 1; }],
  ["card-left-of-the-capture", (s) => { s.choices[0].cardRectPx.x = -1; }],
  ["card-above-the-capture", (s) => { s.choices[0].cardRectPx.y = -1; }],
  ["capture-narrower-than-the-cards", (s) => { s.geometry.captureWidthPx = 1; }],
  ["capture-shorter-than-the-cards", (s) => { s.geometry.captureHeightPx = 450; }],
  ["visibility-age-null", (s) => { s.visibilityAgeMs = null; }],
  ["identity-age-missing", (s) => { delete s.identityAgeMs; }],
  ["freshness-age-fractional", (s) => { s.freshnessAgeMs = 1.5; }],
  ["freshness-age-negative", (s) => { s.freshnessAgeMs = -1; }],
  ["cards-overlap", (s) => { s.choices[1].cardRectPx.x = 350; }],
  ["cards-out-of-reading-order", (s) => { s.choices[0].cardRectPx.x = 900; }],
  ["card-rect-missing", (s) => { s.choices[1].cardRectPx = null; }],
  ["card-rect-empty", (s) => { s.choices[1].cardRectPx.width = 0; }],
  ["client-rect-empty", (s) => { s.geometry.gameClientRectPx.height = 0; }],
  ["geometry-missing", (s) => { s.geometry = null; }],
  ["geometry-wrong-space", (s) => { s.geometry.coordinateSpace = "client_px"; }],
  ["capture-size-zero", (s) => { s.geometry.captureWidthPx = 0; }],
  ["confidence-above-one", (s) => { s.choices[0].identityConfidence = 1.01; }],
  ["confidence-missing", (s) => { delete s.choices[0].identityConfidence; }],
  ["name-empty", (s) => { s.choices[1].localizedName = ""; }],
  ["key-not-a-string", (s) => { s.choices[1].key = 7; }],
  ["offer-id-empty", (s) => { s.offerId = ""; }],
  ["session-id-null", (s) => { s.matchSessionId = null; }],
  ["champion-id-zero", (s) => { s.championId = 0; }],
  ["mode-unknown", (s) => { s.mode = "aram"; }],
  ["mode-variant-missing", (s) => { delete s.modeVariant; }],
  ["mode-variant-empty", (s) => { s.modeVariant = ""; }],
  ["mode-variant-null", (s) => { s.modeVariant = null; }],
  ["schema-version-two", (s) => { s.schemaVersion = 2; }],
  ["phase-visible-with-hidden-dialog", (s) => { s.dialogVisibility = "hidden"; }],
  ["phase-hidden-with-visible-dialog", (s) => { s.phase = "pending_hidden"; }],
]) {
  const s = snap();
  mutate(s);
  addCase(`invalid-snapshot-fails-closed-${name}`, {}, [accept(s)]);
}
addCase("invalid-snapshot-keeps-the-terminal-phase-and-reason", {}, [
  accept(snap({ revision: 1, phase: "resolved", choices: [], uncertaintyReason: "pick_confirmed" })),
  accept(snap({ revision: 2, phase: "idle", matchSessionId: null, choices: [], geometry: null })),
  accept(snap({ revision: 3, phase: "pending_visible", choices: [] })),
  accept(snap({ revision: 4, phase: "banana", choices: [], uncertaintyReason: "" })),
]);
addCase("hidden-snapshot-needs-no-geometry-and-visible-one-does", {}, [
  accept(snap({ phase: "pending_hidden", dialogVisibility: "unknown", geometry: null, choices: snap().choices.map((c) => ({ ...c, cardRectPx: null })) })),
  accept(snap({ revision: 2, phase: "pending_hidden", dialogVisibility: "hidden" })),
  accept(snap({ revision: 3, phase: "pending_hidden", dialogVisibility: "visible" })),
  accept(snap({ revision: 4 })),
]);
addCase("wrong-shaped-wrappers-are-no-snapshots", {}, [
  accept(null), accept({}), accept(snap({ schemaVersion: 2 })), accept(snap({ generation: -1 })),
  accept(snap({ generation: 1.5 })), accept(snap({ revision: "3" })), accept(snap({ generation: 9007199254740992 })),
  accept(snap({ revision: 9007199254740991 })),
]);

const results = new Map();
for (const { id, setup, ops } of cases) {
  // The args the golden records are exactly what the Rust test replays,
  // including the keys `undefined` dropped.
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, run(wire.setup, wire.ops));
}

FixedDate.__augmentSelectionOracle = (id) => results.get(id);

export default {
  module: "overlay_augment_selection",
  scripts: [],
  cases: cases.map(({ id, setup, ops }) => ({ id, fn: "Date.__augmentSelectionOracle", args: [id, setup, ops] })),
};
