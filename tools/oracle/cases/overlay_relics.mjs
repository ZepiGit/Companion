// Golden cases for the `overlay_relics` module of companion-core
// (AramHealTimers.model and the pure side of render() in
// ui/aram-heal-timers.js). Bridge technique and projection as in
// cases/overlay_inhibitors.mjs: the real scripts run in a private sandbox
// with `window`, a stub `el` and a stub host (children, appendChild, hidden),
// and a dispatcher on the shared FixedDate class carries the calls
// ("Date.__healOracle", the first arg names the function).
//
// "model" records args [snapshot, live] and the countdown rows.
// "render" records args [timers, geometry] and the projection of the spans the
// real render() writes: id, text, left, top, transform, font size, colour and
// the four outline shadow offsets, as numbers (the style strings are parsed,
// so the golden file does not depend on double printing). Geometry args are
// JSON literals computed at import time with the real minimap-geometry.js.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");

// Stub DOM: the surface render() touches on spans (classList.contains,
// dataset, style, remove, parentNode, textContent).
function el(tag, className, text) {
  return {
    tag, textContent: text, dataset: {}, style: {}, parentNode: null,
    classList: { contains: (name) => name === className },
    remove() { this.parentNode = null; },
  };
}
const sandbox = { window: {}, console, Date: FixedDate, el };
vm.createContext(sandbox);
for (const name of ["minimap-geometry.js", "aram-heal-timers.js"]) {
  vm.runInContext(readFileSync(join(UI_DIR, name), "utf8"), sandbox, { filename: `ui/${name}` });
}
const Heal = sandbox.window.AramHealTimers;
const Geometry = sandbox.window.MinimapGeometry;

const px = (value) => {
  if (!/^-?[0-9.]+(e-?[0-9]+)?px$/.test(value)) throw new Error(`unexpected px value ${value}`);
  return parseFloat(value);
};
const shadowLayers = (text) =>
  text.split(", ").map((layer) => {
    const m = /^(\S+)px (\S+)px 0 #000000$/.exec(layer);
    if (!m) throw new Error(`unexpected shadow layer ${layer}`);
    return [parseFloat(m[1]), parseFloat(m[2])];
  });

function renderProjection(timers, geometry) {
  const host = {
    hidden: false, children: [],
    appendChild(node) { node.parentNode = this; this.children.push(node); },
  };
  Heal.render(host, timers, geometry);
  return {
    hidden: host.hidden,
    spans: host.children.map((node) => ({
      id: node.dataset.relicId,
      text: node.textContent,
      source: node.dataset.source,
      assumption: node.dataset.assumption,
      left: px(node.style.left),
      top: px(node.style.top),
      transform: node.style.transform,
      fontSize: px(node.style.fontSize),
      color: node.style.color,
      shadow: shadowLayers(node.style.textShadow),
    })),
  };
}

FixedDate.__healOracle = (name, ...args) => {
  if (name === "model") return Heal.model(...args);
  if (name === "render") return renderProjection(...args);
  throw new Error(`unknown heal oracle function ${name}`);
};

const IDS = ["heal:1", "heal:2", "heal:3", "heal:4"];
const row = (id, pickup, extra = {}) => ({
  id, state: "absent", pickupGameTime: pickup, nextSpawnGameTime: pickup + 92.5, assumption: "wiki-beam-2.5s", ...extra,
});
const unknownRow = (id) => ({ id, state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null });
const snap = (relics, extra = {}) => ({
  schemaVersion: 1, sessionKey: "A", revision: 3, status: "tracking", reason: null, relics,
  observedAtUnixMs: 1000, ...extra,
});
const liveAt = (gameTime, extra = {}) => ({ inGame: true, mapNumber: 12, mapId: 12, sessionKey: "A", gameTime, ...extra });
const one = (pickup, gameTime) => ({ snapshot: snap([row("heal:1", pickup)]), live: liveAt(gameTime) });
const m = (id, snapshot, liveSnapshot) => ({ id, fn: "Date.__healOracle", args: ["model", snapshot, liveSnapshot] });

const good = [row("heal:1", 110), row("heal:2", 120)];
const L = liveAt(150);

// Render side: model rows are the model output at a game time, as plain JSON.
const timersAt = (gameTime, pickups = [110, 120, 130, 140]) =>
  JSON.parse(JSON.stringify(Heal.model(snap(pickups.map((p, i) => row(IDS[i], p))), liveAt(gameTime))));
const liveHud = (extra = {}, hud = {}) => ({
  mapId: 12, mapTerrain: "Default", ...extra,
  hud: {
    gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 }, gameForeground: true, flipMinimap: false,
    minimapScaleMilli: 1470, globalScaleMilli: 550, ...hud,
  },
});
const MEASURED_KEY = "12:Default:2560:1440:1470:550:0";
const resolve = (liveHudValue, calibrations, dpi) => Geometry.resolveGeometry(liveHudValue, calibrations, { dpi });
const r = (id, timers, geometry) => ({ id, fn: "Date.__healOracle", args: ["render", timers, geometry] });
const userCal = { [MEASURED_KEY]: { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { "heal:1": { x: 0.25, y: 0.75 } } } };
const measured1 = resolve(liveHud(), {}, 1);
const clone = (x) => JSON.parse(JSON.stringify(x));

export default {
  module: "overlay_relics",
  scripts: [],
  cases: [
    // model: label and colour boundaries after a single ceil (pickup 110).
    ...[110, 110.25, 142.5, 143.4, 143.5, 172.5, 173.4, 173.5, 202.4, 202.5, 203, 500, 110 + 92.5 - 61].map((clock) =>
      m(`boundary-pickup-110-clock-${clock}`, one(110, clock).snapshot, one(110, clock).live)),
    m("boundary-pickup-0-clock-0", one(0, 0).snapshot, one(0, 0).live),

    // Four independent rows in stable order; duplicates drop only their id.
    m("four-rows-reversed-input", snap([row("heal:4", 140), row("heal:3", 130), row("heal:2", 120), row("heal:1", 110)]), liveAt(150)),
    m("four-rows-stable-order", snap([row("heal:1", 110), row("heal:2", 120), row("heal:3", 130), row("heal:4", 140)]), liveAt(150)),
    m("duplicate-id-drops-only-that-id",
      snap([row("heal:1", 110), row("heal:2", 120), row("heal:2", 125), row("heal:3", 130), row("heal:4", 140)]), liveAt(150)),
    m("duplicate-id-reversed",
      snap([row("heal:4", 140), row("heal:3", 130), row("heal:2", 125), row("heal:2", 120), row("heal:1", 110)]), liveAt(150)),
    m("triple-id-stays-dropped", snap([row("heal:2", 120), row("heal:2", 121), row("heal:2", 122), row("heal:1", 110)]), liveAt(150)),
    m("foreign-ids-and-junk-rows-ignored",
      snap([row("heal:1", 110), row("heal:5", 110), row("blue:front", 110), row("heal:0", 110), null, 7]), liveAt(150)),
    ...["present", "unknown"].map((state) => m(`state-${state}-with-deadline-gives-nothing`, snap([row("heal:1", 110, { state })]), liveAt(150))),
    m("returning-to-present-ends-at-once",
      snap([{ id: "heal:1", state: "present", pickupGameTime: null, nextSpawnGameTime: null, assumption: null }]), liveAt(120.1)),
    m("all-unknown-rows", snap(IDS.map(unknownRow)), liveAt(150)),
    m("game-time-zero-pickup-zero", snap([row("heal:1", 0)]), liveAt(0)),
    m("pickup-equals-game-time", snap([row("heal:1", 150)]), liveAt(150)),
    m("same-snapshot-later-clock", snap([row("heal:1", 110)]), liveAt(160)),

    // Snapshot gates empty everything.
    ...Object.entries({
      "schema-2": { schemaVersion: 2 }, "schema-missing": { schemaVersion: undefined },
      "status-waiting": { status: "waiting" }, "status-off": { status: "off" },
      "status-needs-calibration": { status: "needs_calibration" }, "status-unavailable": { status: "unavailable" },
      "relics-missing": { relics: undefined }, "relics-object": { relics: { 0: good[0] } },
      "revision-1-5": { revision: 1.5 }, "revision-minus-1": { revision: -1 }, "revision-unsafe": { revision: 2 ** 53 },
      "revision-string": { revision: "3" }, "revision-nan": { revision: NaN }, "revision-missing": { revision: undefined },
      "session-null": { sessionKey: null }, "session-empty": { sessionKey: "" }, "session-other": { sessionKey: "B" },
    }).map(([label, extra]) => m(`snapshot-gate-${label}`, snap(good, extra), L)),
    m("revision-zero-is-fine", snap(good, { revision: 0 }), L),
    m("snapshot-null", null, L),
    m("snapshot-string", "x", L),
    m("snapshot-and-live-undefined", undefined, undefined),

    // Live gates empty everything.
    ...Object.entries({
      "map-11": liveAt(150, { mapNumber: 11, mapId: 11 }), "map-14": liveAt(150, { mapNumber: 14, mapId: 14 }),
      "number-string-12": liveAt(150, { mapNumber: "12" }), "map-number-missing": liveAt(150, { mapNumber: undefined }),
      "map-number-null": liveAt(150, { mapNumber: null }), "map-id-differs": liveAt(150, { mapId: 11 }),
      "map-id-missing": liveAt(150, { mapId: undefined }), "in-game-false": liveAt(150, { inGame: false }),
      "in-game-truthy": liveAt(150, { inGame: 1 }), "session-missing": liveAt(150, { sessionKey: undefined }),
      "session-empty": liveAt(150, { sessionKey: "" }), "session-foreign": liveAt(150, { sessionKey: "B" }),
      "session-number": liveAt(150, { sessionKey: 5 }), "time-null": liveAt(150, { gameTime: null }),
      "time-string": liveAt(150, { gameTime: "150" }), "time-nan": liveAt(150, { gameTime: NaN }),
      "time-infinity": liveAt(150, { gameTime: Infinity }), "time-negative": liveAt(150, { gameTime: -1 }),
      "time-missing": liveAt(150, { gameTime: undefined }),
    }).map(([label, liveSnapshot]) => m(`live-gate-${label}`, snap(good), liveSnapshot)),
    m("live-null", snap(good), null),

    // Per-row gates drop only that id (heal:2 stays).
    ...Object.entries({
      "future-pickup": row("heal:1", 151),
      "negative-pickup": row("heal:1", -1, { nextSpawnGameTime: 91.5 }),
      "null-pickup": row("heal:1", 110, { pickupGameTime: null }),
      "string-pickup": row("heal:1", 110, { pickupGameTime: "110" }),
      "nan-pickup": row("heal:1", 110, { pickupGameTime: NaN }),
      "infinity-pickup": row("heal:1", 110, { pickupGameTime: Infinity }),
      "deadline-plus-90": row("heal:1", 110, { nextSpawnGameTime: 200 }),
      "deadline-plus-92-6": row("heal:1", 110, { nextSpawnGameTime: 202.6 }),
      "deadline-null": row("heal:1", 110, { nextSpawnGameTime: null }),
      "deadline-nan": row("heal:1", 110, { nextSpawnGameTime: NaN }),
      "deadline-infinity": row("heal:1", 110, { nextSpawnGameTime: Infinity }),
      "deadline-string": row("heal:1", 110, { nextSpawnGameTime: "202.5" }),
      "assumption-null": row("heal:1", 110, { assumption: null }),
      "assumption-other": row("heal:1", 110, { assumption: "wiki-beam-3s" }),
      "assumption-missing": row("heal:1", 110, { assumption: undefined }),
      "state-missing": row("heal:1", 110, { state: undefined }),
      "state-uppercase": row("heal:1", 110, { state: "ABSENT" }),
      expired: row("heal:1", 50),
    }).map(([label, bad]) => m(`row-gate-${label}`, snap([bad, row("heal:2", 120)]), L)),

    // The 1e-9 tolerance exactly (within is kept, beyond is rejected).
    m("tolerance-within", snap([row("heal:1", 110, { nextSpawnGameTime: 202.5 + 5e-10 })]), L),
    m("tolerance-beyond-above", snap([row("heal:1", 110, { nextSpawnGameTime: 202.5 + 1.5e-9 })]), L),
    m("tolerance-beyond-below", snap([row("heal:1", 110, { nextSpawnGameTime: 202.5 - 1.5e-9 })]), L),

    // Style cases: 14 px font at physical 280, colours, four black shadows.
    m("gold-below-30-and-normal-at-30",
      snap([row("heal:1", 110), row("heal:2", 80)]), liveAt(143.5)),

    // render: measured profile, DPI 1 and 2 (non-square 381 x 383).
    r("render-measured-dpi1", timersAt(150), measured1),
    r("render-measured-dpi2", timersAt(150), resolve(liveHud(), {}, 2)),
    // render: user profile wins; unlisted anchors draw nothing.
    r("render-user-dpi1", timersAt(150), resolve(liveHud(), userCal, 1)),
    r("render-user-dpi2", timersAt(150), resolve(liveHud(), userCal, 2)),
    r("render-user-negative-client-origin",
      timersAt(150), resolve(liveHud({}, { gameClientRectPx: { x: -1920, y: -200, width: 2560, height: 1440 } }), userCal, 1)),
    r("render-flip-without-profile-is-null", timersAt(150), resolve(liveHud({}, { flipMinimap: true }), {}, 1)),
    r("render-flip-user-profile-anchor-not-mirrored", timersAt(150),
      resolve(liveHud({}, { flipMinimap: true }),
        { "12:Default:2560:1440:1470:550:1": userCal[MEASURED_KEY] }, 1)),
    r("render-style-280-gold-and-normal",
      JSON.parse(JSON.stringify(Heal.model(snap([row("heal:1", 110), row("heal:2", 80)]), liveAt(143.5)))),
      resolve(liveHud(), { [MEASURED_KEY]: { rect: { x: 10, y: 10, width: 280, height: 280 },
        anchors: { "heal:1": { x: 0.5, y: 0.5 }, "heal:2": { x: 0.2, y: 0.2 } } } }, 1)),
    r("render-boundary-30-is-normal",
      JSON.parse(JSON.stringify(Heal.model(snap([row("heal:1", 80)]), liveAt(142.5)))),
      resolve(liveHud(), { [MEASURED_KEY]: { rect: { x: 10, y: 10, width: 280, height: 280 }, anchors: { "heal:1": { x: 0.5, y: 0.5 } } } }, 1)),
    r("render-later-clock-label-and-colour", timersAt(173.5), measured1),
    r("render-removed-row-drops-only-its-span", timersAt(150).filter((t) => t.id !== "heal:2"), measured1),

    // render: losing model or geometry clears everything.
    ...Object.entries({
      "empty-model": [[], measured1],
      "non-array-model": [null, measured1],
      "geometry-null": [timersAt(150), null],
      "geometry-undefined": [timersAt(150), undefined],
      "source-formula": [timersAt(150), { ...clone(measured1), source: "formula" }],
      "dpi-ratio-mismatch": [timersAt(150), { ...clone(measured1), css: { ...clone(measured1).css, height: measured1.css.height * 1.01 } }],
      "zero-css-width": [timersAt(150), { ...clone(measured1), css: { ...clone(measured1).css, width: 0 } }],
      "negative-physical-height": [timersAt(150), { ...clone(measured1), physical: { ...clone(measured1).physical, height: -1 } }],
      "nan-css-x": [timersAt(150), { ...clone(measured1), css: { ...clone(measured1).css, x: NaN } }],
      "anchors-missing": [timersAt(150), { ...clone(measured1), anchors: undefined }],
      "anchors-array": [timersAt(150), { ...clone(measured1), anchors: [] }],
    }).map(([label, [timers, geometry]]) => r(`render-clears-${label}`, timers, geometry)),

    // render: an invalid anchor drops only its id, no fallback.
    r("render-invalid-anchor-drops-only-that-id", timersAt(150), (() => {
      const bad = clone(measured1);
      bad.anchors["heal:2"] = { x: 2, y: 0.5 };
      bad.anchors["heal:3"] = { x: NaN, y: 0.5 };
      delete bad.anchors["heal:4"];
      return bad;
    })()),

    // render: corrupt model rows and duplicates never draw.
    ...(() => {
      const t = timersAt(150);
      const t1 = t[0];
      return Object.entries({
        "remaining-zero": { ...t1, remaining: 0 },
        "remaining-negative": { ...t1, remaining: -1 },
        "remaining-string": { ...t1, remaining: "42.5" },
        "seconds-mismatch": { ...t1, seconds: t1.seconds + 1 },
        "seconds-fraction": { ...t1, seconds: 42.5 },
        "seconds-zero": { ...t1, seconds: 0 },
        "label-mismatch": { ...t1, label: "9:99" },
        "label-missing": { ...t1, label: undefined },
        "colour-mismatch": { ...t1, color: "#FFFFFF" },
        "assumption-other": { ...t1, assumption: "wiki-beam-3s" },
        "id-foreign": { ...t1, id: "heal:5" },
        "id-number": { ...t1, id: 1 },
      }).map(([label, bad]) => r(`render-corrupt-row-${label}`, [bad, t[1]], measured1));
    })(),
    r("render-non-object-rows-skipped", [null, 5, "x", ...timersAt(150)], measured1),
    r("render-duplicate-id-drops-both", (() => {
      const t = timersAt(150);
      return [t[0], t[1], { ...t[1], label: "9:99" }, t[2]];
    })(), measured1),
  ],
};
