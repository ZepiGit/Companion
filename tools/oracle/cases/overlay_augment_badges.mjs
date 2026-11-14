// Golden cases for the badge half of `companion_core::overlay::augments`: the
// plates `renderAugmentBadges` of ui/overlay.js puts over the three selection
// cards, from the sequence of `augment-selection` snapshots, the master
// switch, move mode, the window's visibility and origin, the language and the
// time.
//
// Unlike cases/overlay_augment_selection.mjs this boots the whole overlay page
// (cases/_overlay_boot.mjs): the controller, `renderBadge`, the conditions of
// `renderAugmentBadges` and the language all run as shipped, and the case
// records the #augment-badges layer after every op. Ops:
//   emit     — a Tauri event reaches the page's listener
//   control  — the master switch event `overlay-control`
//   move     — the `move-mode` event
//   storage  — an AppStorage key changes (value null removes it)
//   hidden   — document.hidden flips and visibilitychange fires
//   advance  — the clocks move and every due timer fires
//   window   — the overlay window's origin, scale or size changes
// A state is { hidden, badges[] }; a badge records the tier plate as the DOM
// carries it: slot, tier, mode, compactness, the placement and size variables
// as numbers, and the texts of the two lines, with the pick-rate row split
// into its label, value and the colour of the value (the neutral colour is the
// CSS expression the script sets). The page is booted once per case, so the
// state of one case never leaks into another.
//
// Cases record fn: "Date.__augmentBadgesOracle" with args [id, setup, ops].
// The snapshots come from tools/preview/fixtures.js under the pinned clock, or
// are built here in the shape of ui/tests/augment-selection.test.mjs.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";
import { boot, settle } from "./_overlay_boot.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(CASES_DIR, "..", "..", "..");

const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(join(ROOT, "tools", "preview", "fixtures.js"), "utf8"), sandbox, { filename: "tools/preview/fixtures.js" });
const fixtures = sandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;
// The fixture snapshot of the Playwright specs; plain JSON for the Rust side.
const fixture = (revision, stage = "visible", mode = "arena", generation = 1) =>
  JSON.parse(JSON.stringify(fixtures.augmentSelectionSnapshot(revision, stage, mode, generation)));

const num = (text) => parseFloat(text);

function badgeOf(node) {
  const source = node.querySelector(".aug-badge-source");
  const rate = node.querySelector(".aug-badge-pick-rate");
  const v = (name) => num(node.style.getPropertyValue(name));
  return {
    slot: Number(node.dataset.slot),
    tier: node.dataset.tier,
    mode: node.dataset.mode,
    compact: node.classList.contains("aug-badge--compact"),
    left: num(node.style.left),
    top: num(node.style.top),
    maxWidth: num(node.style.maxWidth),
    icon: v("--aug-icon"),
    tierFont: v("--aug-tier-font"),
    padding: v("--aug-pad"),
    gap: v("--aug-gap"),
    contextFont: v("--aug-context-font"),
    contextLine: v("--aug-context-line"),
    sourceFont: v("--aug-source-font"),
    sourceLine: v("--aug-source-line"),
    context: node.querySelector(".aug-badge-context").textContent,
    source: source.textContent,
    pickRate: rate && {
      label: rate.querySelector(".aug-badge-pick-rate-label").textContent,
      value: rate.querySelector(".aug-badge-pick-rate-value").textContent,
      color: rate.querySelector(".aug-badge-pick-rate-value").style.color,
    },
  };
}

function capture(app) {
  return {
    hidden: app.layer.hidden,
    badges: [...app.layer.querySelectorAll(".aug-badge")].map(badgeOf),
  };
}

async function run(setup, ops) {
  const app = boot({ storage: setup.storage ?? {}, origin: setup.origin, dpr: setup.dpr, width: setup.width, height: setup.height });
  await settle();
  const states = [];
  for (const op of ops) {
    if (op.op === "emit") app.emit(op.name, op.payload);
    else if (op.op === "control") app.emit("overlay-control", { enabled: op.enabled, revision: op.revision });
    else if (op.op === "move") app.emit("move-mode", { on: op.on });
    else if (op.op === "storage") app.setValue(op.key, op.value);
    else if (op.op === "hidden") app.setHidden(op.value);
    else if (op.op === "advance") app.advance(op.ms);
    else if (op.op === "window") {
      Object.assign(app.view, {
        ...(op.dpr !== undefined ? { dpr: op.dpr } : {}),
        ...(op.width !== undefined ? { width: op.width } : {}),
        ...(op.height !== undefined ? { height: op.height } : {}),
        ...(op.origin !== undefined ? { origin: { ...op.origin } } : {}),
      });
      app.resize();
    } else throw new Error(`unknown augment badges oracle op ${op.op}`);
    await settle();
    states.push(capture(app));
  }
  app.close();
  return states;
}

const sel = (payload) => ({ op: "emit", name: "augment-selection", payload });
const control = (enabled, revision) => ({ op: "control", enabled, revision });
const move = (on) => ({ op: "move", on });
const store = (key, value) => ({ op: "storage", key, value });
const hidden = (value) => ({ op: "hidden", value });
const advance = (ms) => ({ op: "advance", ms });
const windowOp = (change) => ({ op: "window", ...change });

const ON = { mayhemTier_v1: "1" };
const cases = [];
const addCase = (id, setup, ops) => cases.push({ id, setup: { storage: ON, ...setup }, ops });

// The three readable badges of the preview scenario, and its stages.
addCase("preview-three-cards-1920x1080", {}, [sel(fixture(50))]);
addCase("preview-stages-unrated-reroll-hidden-reopened", {}, [
  sel(fixture(50)), sel(fixture(51, "unknown")), sel(fixture(52, "reroll")),
  sel(fixture(53, "hidden")), sel(fixture(54, "reopened")), advance(1201),
]);
addCase("preview-evidence-ends-without-new-evidence", {}, [
  sel(fixture(50)), advance(1199), advance(1), sel(fixture(51)), advance(1200),
]);
addCase("preview-resolved-and-late-stages", {}, [
  sel(fixture(50)), sel(fixture(51, "resolved")), sel(fixture(52, "late", "arena", 2)),
  sel(fixture(53, "upgrade", "arena", 2)),
]);
addCase("preview-mayhem-has-no-pick-rate", {}, [sel(fixture(50, "visible", "mayhem"))]);

// Client sizes of tests/preview/preview.spec.js: the client rect is the window
// in physical pixels, the CSS viewport the same divided by the device ratio.
for (const [width, height, dpr] of [[1080, 720, 1.25], [1568, 1029, 1.5]]) {
  for (const lang of ["en", "de"]) {
    const snapshot = fixture(50);
    snapshot.geometry.gameClientRectPx = { x: 0, y: 0, width: Math.round(width * dpr), height: Math.round(height * dpr) };
    addCase(`preview-client-${width}x${height}-dpr-${dpr}-${lang}`, { width, height, dpr, storage: { ...ON, uiLang_v1: lang } }, [sel(snapshot)]);
  }
}
for (const [name, client, dpr, origin] of [
  ["1080p", { x: 0, y: 0, width: 1920, height: 1080 }, 1, { x: 0, y: 0 }],
  ["4k-dpr-2", { x: 0, y: 0, width: 3840, height: 2160 }, 2, { x: 0, y: 0 }],
  ["4k-dpr-1", { x: 0, y: 0, width: 3840, height: 2160 }, 1, { x: 0, y: 0 }],
  ["second-monitor", { x: -2560, y: 120, width: 2560, height: 1440 }, 1.5, { x: -2560, y: 0 }],
  ["1440p-dpr-1.25", { x: 0, y: 0, width: 2560, height: 1440 }, 1.25, { x: 0, y: 0 }],
]) {
  const snapshot = fixture(50);
  snapshot.geometry.gameClientRectPx = client;
  addCase(`client-${name}`, { width: Math.round(client.width / dpr), height: Math.round(client.height / dpr), dpr, origin }, [sel(snapshot)]);
}
// tests/preview/augment-source.spec.js: three surfaces, a Mayhem offer in
// German with a long champion name, a client scrolled up by 220 CSS px, and the
// pick-rate row of an Arena offer in every language.
for (const [width, height, dpr] of [[1080, 720, 1], [1568, 1029, 1.5], [1920, 1080, 2]]) {
  const client = (y = 0) => ({ x: 0, y, width: Math.round(width * dpr), height: Math.round(height * dpr) });
  const mayhem = fixture(80, "visible", "mayhem", 4);
  mayhem.championName = "Ahri";
  mayhem.geometry.gameClientRectPx = client();
  const long = { ...mayhem, revision: 81, championName: "Aurelion Sol – deliberately long preview name" };
  const shifted = { ...long, revision: 82, geometry: { ...mayhem.geometry, gameClientRectPx: client(-Math.round(220 * dpr)) } };
  addCase(`source-spec-plates-${width}x${height}-dpr-${dpr}`, { width, height, dpr, storage: { ...ON, uiLang_v1: "de" } }, [
    sel(mayhem), sel(long), sel(shifted),
  ]);
  const ops = [];
  let revision = 100;
  for (const lang of ["en", "de", "es", "ko"]) {
    const arena = fixture(revision++, "visible", "arena", 4);
    arena.championName = "Ahri";
    arena.geometry.gameClientRectPx = client();
    arena.choices.forEach((choice) => { choice.rating.pickRate = 0.09594457988939763; choice.rating.tierId = 2; });
    ops.push(store("uiLang_v1", lang), sel(arena));
  }
  addCase(`source-spec-pick-rate-row-${width}x${height}-dpr-${dpr}`, { width, height, dpr }, ops);
}
addCase("window-moves-and-rescales-under-the-cards", {}, [
  sel(fixture(50)), windowOp({ origin: { x: 100, y: 50 } }), windowOp({ dpr: 2 }),
  windowOp({ width: 960, height: 540, dpr: 2 }), windowOp({ origin: { x: 0, y: 0 }, dpr: 1, width: 1920, height: 1080 }),
]);
addCase("origin-unknown-until-the-window-reports-it", { origin: { x: NaN, y: 0 } }, [
  sel(fixture(50)), windowOp({ origin: { x: 0, y: 0 } }),
]);

// The test-local snapshots of augment-selection.test.mjs under the real page.
function snap(extra = {}) {
  const now = Math.floor(FixedDate.now() / 1000);
  const rating = {
    metadataSchema: 3, sourcePopulation: "champion-mode", evaluatedAtUnixSeconds: now,
    retrievedAtUnixSeconds: now, sourceGeneratedAtUnixSeconds: now - 100, sourceMaxAgeSeconds: 172800,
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
    geometry: { coordinateSpace: "capture_px", captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 } },
    choices: [0, 1, 2].map((slot) => ({
      slot, key: `id${slot}`, localizedName: `Card ${slot}`, identityConfidence: 1,
      cardRectPx: { x: 200 + slot * 300, y: 100, width: 200, height: 400 }, rating: { ...rating },
    })),
    ...extra,
  };
}
const ARENA_URL = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=84";
function arenaSnap(rating = {}, extra = {}) {
  const s = snap({ mode: "arena", queueId: 1700, championName: "Aatrox", ...extra });
  s.choices.forEach((c) => Object.assign(c.rating, { mode: "arena", sourceUrl: ARENA_URL, pickRate: 0.09594457988939763, tierId: 1 }, rating));
  return s;
}

addCase("unrated-slot-yields-no-plate-and-mode-wide-card-says-general", {}, (() => {
  const s = snap({ championName: "Akali" });
  s.choices[1].rating = null;
  Object.assign(s.choices[2].rating, {
    scope: "mode", championId: null, sourcePopulation: "mode",
    sourceUrl: "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments",
  });
  return [sel(s)];
})());
addCase("every-card-unrated-leaves-the-layer-hidden", {}, [
  sel(snap({ choices: snap().choices.map((c) => ({ ...c, rating: null })) })),
]);
addCase("a-card-without-identity-or-with-low-confidence-has-no-plate", {}, (() => {
  const s = snap();
  s.choices[0].key = "";
  s.choices[1].identityConfidence = 0.5;
  return [sel(s)];
})());
addCase("arena-champion-rating-shows-the-two-decimal-pick-rate", {}, (() => {
  const ops = [sel(arenaSnap())];
  let revision = 2;
  // 0.00125 * 100 is exactly 0.125: toFixed rounds the tie up, to 0.13.
  for (const pickRate of [0, 1, 0.5, 0.0001, 0.00125, 0.00375, 0.1234, 0.99995, 0.0004999, 0.12345678]) {
    ops.push(sel(arenaSnap({ pickRate }, { revision: revision++ })));
  }
  const general = arenaSnap({}, { revision: revision++ });
  Object.assign(general.choices[0].rating, { scope: "mode", championId: null, sourcePopulation: "mode", sourceUrl: "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_augments" });
  ops.push(sel(general));
  return ops;
})());
addCase("missing-invalid-and-out-of-range-pick-rates-keep-a-plain-plate", {}, (() => {
  const ops = [];
  let revision = 2;
  for (const pickRate of [null, "0.1", true, -0.01, 1.0001, {}, [0.1]]) {
    ops.push(sel(arenaSnap({ pickRate }, { revision: revision++ })));
  }
  const missing = arenaSnap({}, { revision: revision++ });
  missing.choices.forEach((c) => delete c.rating.pickRate);
  ops.push(sel(missing));
  return ops;
})());
addCase("mayhem-never-shows-a-pick-rate-and-a-crossed-rating-is-dropped", {}, (() => {
  const mayhem = snap({ generation: 2, revision: 1, matchSessionId: "mayhem-session" });
  mayhem.choices.forEach((c) => { c.rating.pickRate = 0.09594457988939763; });
  const crossed = arenaSnap({}, { generation: 3, revision: 1, matchSessionId: "arena-session" });
  crossed.choices[0].rating.mode = "mayhem";
  return [sel(mayhem), sel(crossed)];
})());
addCase("pick-rate-colour-follows-the-numeric-tier-id-only", {}, (() => {
  const ops = [];
  let revision = 2;
  const send = (rating, label = "S") => {
    const s = arenaSnap({ ...rating, label }, { revision: revision++ });
    if (!("tierId" in rating)) s.choices.forEach((c) => delete c.rating.tierId);
    ops.push(sel(s));
  };
  for (const tierId of [1, 2, 3, 4, 5, null, "1", "4", 0, 6, 1.5, 2.5, -1, true, [], {}]) send({ tierId });
  send({}, "S");
  send({ tierId: 4 }, "S");
  send({ tierId: 1 }, "D");
  for (const letter of ["S", "A", "B", "C", "D"]) send({ tierId: 4 }, letter);
  return ops;
})());
addCase("narrow-cards-give-compact-tier-only-plates", {}, (() => {
  const s = arenaSnap();
  s.choices.forEach((c) => { c.cardRectPx.width = 100; });
  const t = arenaSnap({}, { revision: 2 });
  t.choices.forEach((c) => { c.cardRectPx.width = 45; });
  const u = arenaSnap({}, { revision: 3 });
  u.choices.forEach((c) => { c.cardRectPx.width = 120; });
  return [sel(s), sel(t), sel(u)];
})());
addCase("badges-need-room-above-the-viewport-bottom", { height: 50 }, [sel(arenaSnap())]);
addCase("four-languages-and-the-text-never-becomes-markup", {}, (() => {
  const ops = [];
  let revision = 2;
  const long = "Aurelion Sol – deliberately long champion name for ellipsis";
  ops.push(sel(arenaSnap({}, { championName: long })));
  for (const lang of ["de", "es", "ko", "fr", "en"]) ops.push(store("uiLang_v1", lang));
  ops.push(store("uiLang_v1", "xx"));
  ops.push(store("uiLang_v1", "en"));
  for (const championName of ["  <img src=x onerror=alert(1)><b>Evil</b>  ", "   ", "\u00a0\ufeff Nidalee \u2003", "Cho$&Gath", "$$ $' $` $1 $<x>", null, 7]) {
    ops.push(sel(arenaSnap({}, { revision: revision++, championName })));
  }
  return ops;
})());

// The conditions of renderAugmentBadges and of the controller's overlayVisible.
addCase("alt-tab-minimise-and-hidden-dialog-hide-the-layer", {}, [
  sel(fixture(50)), sel(fixture(51, "visible", "arena")),
  sel({ ...fixture(52), gameForeground: false }), sel(fixture(53)),
  sel({ ...fixture(54), gameMinimized: true }), sel(fixture(55)),
  sel({ ...fixture(56), dialogVisibility: "hidden", phase: "pending_hidden", geometry: null, choices: fixture(56).choices.map((c) => ({ ...c, cardRectPx: null })) }),
  sel(fixture(57)),
]);
addCase("a-hidden-window-hides-the-layer-and-shows-it-again", {}, [
  sel(fixture(50)), hidden(true), sel(fixture(51)), hidden(false),
]);
addCase("move-mode-hides-the-layer", {}, [
  sel(fixture(50)), move(true), sel(fixture(51)), move(false), sel(fixture(52)),
]);
addCase("move-mode-needs-the-master-switch", {}, [
  sel(fixture(50)), control(false, 5), move(true), control(true, 6), sel(fixture(51, "visible", "arena", 2)),
  move(true), sel(fixture(52, "visible", "arena", 2)), control(false, 7), control(true, 8), sel(fixture(53, "visible", "arena", 2)),
]);
addCase("the-mayhem-tier-switch-decides-and-only-a-one-turns-it-on", { storage: {} }, [
  sel(fixture(50)), store("mayhemTier_v1", "1"), sel(fixture(51)), store("mayhemTier_v1", "0"),
  store("mayhemTier_v1", "true"), store("mayhemTier_v1", "1"), store("mayhemTier_v1", null),
]);
addCase("master-switch-off-clears-and-needs-a-new-generation", {}, [
  sel(fixture(50)), control(false, 5), sel(fixture(51)), control(true, 6), sel(fixture(52)),
  sel(fixture(53, "visible", "arena", 2)),
]);
addCase("master-switch-event-with-a-stale-revision-changes-nothing", {}, [
  sel(fixture(50)), control(false, 0), control(true, 0), sel(fixture(51)), control(false, -1),
]);
addCase("generation-session-and-offer-changes-redraw", {}, [
  sel(fixture(50)),
  sel({ ...fixture(51, "reroll"), offerId: "1:2" }),
  sel(fixture(52, "visible", "arena", 2)),
  sel({ ...fixture(53, "visible", "arena", 3), matchSessionId: "900021:222", championId: 222 }),
]);
addCase("same-generation-cannot-switch-champion-or-mode", {}, [
  sel(fixture(50)), sel({ ...fixture(51), championId: 222 }), sel(fixture(52, "visible", "mayhem")),
  sel(fixture(53)),
]);
addCase("fewer-than-three-cards-hide-at-the-first-frame", {}, [
  sel(fixture(50)),
  sel({ ...fixture(51), choices: fixture(51).choices.slice(0, 2) }),
  sel(fixture(52)),
  sel({ ...fixture(53), choices: fixture(53).choices.slice(0, 1) }),
  sel(fixture(54)),
  sel({ ...fixture(55), choices: [] }),
]);
addCase("two-cards-as-the-first-snapshot-show-nothing", {}, [
  sel({ ...fixture(50), choices: fixture(50).choices.slice(0, 2) }),
]);
addCase("an-invalid-snapshot-hides-and-the-next-valid-one-shows", {}, [
  sel(fixture(50)), sel({ ...fixture(51), choices: [] }), sel(fixture(52)),
  sel({ ...fixture(53), freshnessAgeMs: null }), sel(fixture(54)),
]);
addCase("snapshots-out-of-order-are-dropped", {}, [
  sel(fixture(50)), sel(fixture(49, "unknown")), sel(fixture(50, "unknown")), sel(fixture(51, "unknown")),
  sel(fixture(10, "reroll", "arena", 0)),
]);
addCase("the-evidence-age-the-payload-reports-is-used-up", {}, [
  sel({ ...fixture(50), freshnessAgeMs: 1000, visibilityAgeMs: 1000, identityAgeMs: 1000 }),
  advance(199), advance(2), sel({ ...fixture(51), identityAgeMs: 1100 }), advance(99), advance(1),
]);
addCase("ratings-age-out-of-their-source-window", {}, (() => {
  const s = snap();
  s.choices.forEach((c) => { c.rating.ttlSeconds = 2; });
  // The page decides a rating when it draws (on an event or a timer), not when
  // the clock passes the rating's own expiry: the plates stay up at +2000 ms
  // until the evidence of the second snapshot runs out at +2200 ms.
  return [
    sel(s), advance(1000), sel({ ...s, revision: 2 }), advance(1000), advance(199), advance(1),
    sel({ ...s, revision: 3 }),
  ];
})());
// The same decision kept across the things that draw again without an event
// of the stream: a window move or the language redraw, and rate anew.
addCase("a-rating-keeps-its-decision-until-the-page-draws-again", {}, (() => {
  const s = snap();
  s.choices.forEach((c) => { c.rating.ttlSeconds = 2; });
  return [
    sel(s), advance(1000), sel({ ...s, revision: 2 }), advance(1000),
    windowOp({ origin: { x: 1, y: 0 } }), sel({ ...s, revision: 3 }),
  ];
})());
addCase("a-language-change-draws-with-the-rating-of-that-moment", {}, (() => {
  const s = snap();
  s.choices.forEach((c) => { c.rating.ttlSeconds = 2; });
  return [
    sel(s), advance(1000), sel({ ...s, revision: 2 }), advance(1000), store("uiLang_v1", "de"),
    sel({ ...s, revision: 3 }),
  ];
})());
addCase("a-rating-of-another-patch-or-provider-has-no-plate", {}, (() => {
  const s = snap({ gamePatch: "16.20.1" });
  s.choices[0].rating.sourcePatch = "16.19";
  s.choices[1].rating.provider = "other";
  const t = snap({ revision: 2, gamePatch: "16.19.9" });
  return [sel(s), sel(t)];
})());

const results = new Map();
for (const { id, setup, ops } of cases) {
  // The args the golden records are exactly what the Rust test replays,
  // including the keys `undefined` dropped and NaN read as null.
  const wire = JSON.parse(JSON.stringify({ setup, ops }));
  results.set(id, await run(wire.setup, wire.ops));
}

FixedDate.__augmentBadgesOracle = (id) => results.get(id);

export default {
  module: "overlay_augment_badges",
  scripts: [],
  cases: cases.map(({ id, setup, ops }) => ({ id, fn: "Date.__augmentBadgesOracle", args: [id, setup, ops] })),
};
