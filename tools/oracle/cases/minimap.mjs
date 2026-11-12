// Golden cases for the `minimap` module of companion-core (the
// MinimapGeometry global of ui/minimap-geometry.js). Case format follows
// cases/context.mjs, with one structural difference documented here.
//
// minimap-geometry.js is an IIFE that assigns window.MinimapGeometry at load
// time, so the shared loadUi() sandbox (which has no window) cannot load it:
// it dies with "ReferenceError: window is not defined". Like
// export-fixtures.mjs for tools/preview/fixtures.js, this module therefore
// loads the real ui/minimap-geometry.js into its own sandbox shaped
// { window, console, Date: FixedDate } — the same pinned clock, no second
// clock. scripts stays empty so run.mjs's loadUi call is a no-op.
//
// run.mjs evaluates each case's fn inside ITS sandbox; the only host object
// reachable there that this module controls is Date, which IS the shared
// FixedDate class in every oracle sandbox. The dispatcher below is attached
// to it at import time, before run.mjs builds any sandbox. Cases record
// fn: "Date.__minimapOracle" and name the real function as args[0], so the
// golden file stays self-describing and tests/minimap.rs dispatches on it.
// All args stay JSON literals; every result is the real script's output.
//
// Coverage (ticket 15): minimapRect, projectWorld, resolveGeometry for maps
// 11 and 12, with and without calibration (the minimapCalibration_v1 value
// shape), DPI 1 / 1.25 / 1.5 / 2 and the 1920x1080, 2560x1440, 3840x2160
// viewports, plus projectAnchor280, layoutKey and validReference. JSON cannot
// carry NaN or Infinity (they stringify to null), so the NaN fail-closed
// matrix lives in tests/minimap.rs instead of here.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_MINIMAP_GEOMETRY = join(CASES_DIR, "..", "..", "..", "ui", "minimap-geometry.js");

// Private oracle sandbox for the window-assigning script (export-fixtures.mjs
// precedent). minimap-geometry.js touches nothing else at load time.
const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_MINIMAP_GEOMETRY, "utf8"), sandbox, {
  filename: "ui/minimap-geometry.js",
});

// Host-side bridge: called inside run.mjs's sandbox as Date.__minimapOracle,
// executes the named MinimapGeometry function and returns its real result.
// None of the six functions returns undefined, so no project mapping is
// needed and null results record as JSON null.
const geometry = sandbox.window.MinimapGeometry;
FixedDate.__minimapOracle = (name, ...args) =>
  geometry[name.slice("MinimapGeometry.".length)](...args);

const client = (x, y, width, height) => ({ x, y, width, height });
const rect = (x, y, width = 280, height = 280) => ({ x, y, width, height });
const anchor280 = (left, top, width = 24) => ({ left, top, width });
const world = (x, z) => ({ x, z });
// minimapRect takes one options object, not four positional arguments.
const mrect = (clientRect, minimapScale, flip, dpi) => ({ clientRect, minimapScale, flip, dpi });

// The live HUD shape the geometry reads. Defaults mirror the JS test helper.
const live = (mapId, hud, mapTerrain = "Default") => ({
  mapId,
  mapTerrain,
  hud: {
    gameClientRectPx: client(0, 0, 1920, 1080),
    flipMinimap: false,
    minimapScaleMilli: 1000,
    globalScaleMilli: 550,
    ...hud,
  },
});
const live11 = (hud = {}, mapTerrain) => live(11, hud, mapTerrain);
const live12 = (hud = {}) =>
  live(12, { gameClientRectPx: client(0, 0, 2560, 1440), minimapScaleMilli: 1470, ...hud });

// The measured Map12 profile unlocks under exactly this layout key.
const MEASURED_KEY = "12:Default:2560:1440:1470:550:0";
// A minimapCalibration_v1 entry: rect in client-local physical pixels plus
// anchors normalised to that rect. The JSON form is the storage contract.
const USER_ENTRY = {
  rect: { x: 100, y: 100, width: 200, height: 200 },
  anchors: { "heal:1": { x: 0.25, y: 0.75 } },
};

const c = (id, ...args) => ({ id, fn: "Date.__minimapOracle", args });

export default {
  module: "minimap",
  scripts: [],
  cases: [
    // minimapRect: OP.GG formula, right/left docking, no rounding.
    c("rect-1920-m1-right-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 1, false, 1)),
    c("rect-1920-m1-flip-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 1, true, 1)),
    c("rect-1920-m1-dpi1-25", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 1, false, 1.25)),
    c("rect-1920-m1-dpi1-5", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 1, false, 1.5)),
    c("rect-1920-m1-dpi2", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 1, false, 2)),
    c("rect-1920-m0-right-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 0, false, 1)),
    c("rect-1920-m0-flip-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 0, true, 1)),
    c("rect-1920-m3-right-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 3, false, 1)),
    c("rect-1920-m3-flip-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 3, true, 1)),
    c("rect-2560-m1-right-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 2560, 1440), 1, false, 1)),
    c("rect-2560-m1-flip-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 2560, 1440), 1, true, 1)),
    c("rect-2560-m1-47-right-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 2560, 1440), 1.47, false, 1)),
    c("rect-3840-m1-right-dpi1", "MinimapGeometry.minimapRect", mrect(client(0, 0, 3840, 2160), 1, false, 1)),
    c("rect-3840-m1-flip-dpi2", "MinimapGeometry.minimapRect", mrect(client(0, 0, 3840, 2160), 1, true, 2)),
    // The client origin on the desktop is never added: a moved window keeps
    // the client-local physical rect and only css follows dpi.
    c("rect-moved-client-dpi2", "MinimapGeometry.minimapRect", mrect(client(-1920, 100, 1920, 1080), 1, false, 2)),
    // Fail closed: the square must fit the client; negative scale, dpi 0.
    c("rect-wider-than-client-null", "MinimapGeometry.minimapRect", mrect(client(0, 0, 200, 1080), 1, false, 1)),
    c("rect-negative-scale-null", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), -0.001, false, 1)),
    c("rect-dpi-zero-null", "MinimapGeometry.minimapRect", mrect(client(0, 0, 1920, 1080), 1, false, 0)),

    // projectWorld: map 11 only, 14850 surface, no mirror, no clamping.
    c("world-origin", "MinimapGeometry.projectWorld", rect(1640, 800), world(0, 0), 11),
    c("world-corner", "MinimapGeometry.projectWorld", rect(1640, 800), world(14850, 14850), 11),
    c("world-center", "MinimapGeometry.projectWorld", rect(1640, 800), world(7425, 7425), 11),
    c("world-fractional", "MinimapGeometry.projectWorld", rect(1640, 800), world(3821.488525, 7901.054199), 11),
    // A flip moves the rect only; world axes are never mirrored.
    c("world-flip-rect", "MinimapGeometry.projectWorld", rect(0, 800), world(0, 0), 11),
    c("world-map12-null", "MinimapGeometry.projectWorld", rect(1640, 800), world(100, 100), 12),
    c("world-out-of-world-null", "MinimapGeometry.projectWorld", rect(1640, 800), world(14850.001, 0), 11),
    c("world-negative-null", "MinimapGeometry.projectWorld", rect(1640, 800), world(-0.001, 0), 11),

    // projectAnchor280: 280-px reference boxes, x and y scale separately.
    c("anchor-order-top", "MinimapGeometry.projectAnchor280", rect(1640, 800), anchor280(21, 202)),
    c("anchor-chaos-bot", "MinimapGeometry.projectAnchor280", rect(1640, 800), anchor280(236, 66)),
    c("anchor-non-square-rect", "MinimapGeometry.projectAnchor280", rect(10, 20, 280, 560), anchor280(21, 202)),
    // Boundaries: left+width <= 280 and top <= 280 are inclusive.
    c("anchor-top-edge-280", "MinimapGeometry.projectAnchor280", rect(0, 0), anchor280(256, 280)),
    c("anchor-off-label-null", "MinimapGeometry.projectAnchor280", rect(0, 0), anchor280(257, 0)),

    // layoutKey: exact format, independent of client origin and dpi.
    c("key-map11", "MinimapGeometry.layoutKey", live11()),
    c("key-map12-measured", "MinimapGeometry.layoutKey", live12()),
    c("key-moved-window", "MinimapGeometry.layoutKey", live12({ gameClientRectPx: client(-1920, 77, 2560, 1440) })),
    c("key-flip", "MinimapGeometry.layoutKey", live12({ flipMinimap: true })),
    c("key-terrain-null", "MinimapGeometry.layoutKey", live11({}, null)),
    c("key-scale-zero", "MinimapGeometry.layoutKey", live11({ minimapScaleMilli: 0 })),
    c("key-client-too-small", "MinimapGeometry.layoutKey", live11({ gameClientRectPx: client(0, 0, 639, 1080) })),

    // validReference: the minimapCalibration_v1 entry shape. Invalid anchors
    // drop individually, an invalid rect drops the whole reference.
    c("ref-valid-user-entry", "MinimapGeometry.validReference", USER_ENTRY, live12()),
    c("ref-invalid-anchors-dropped", "MinimapGeometry.validReference",
      {
        rect: { x: 100, y: 100, width: 200, height: 200 },
        anchors: { a: { x: 1.01, y: 0.5 }, b: { x: 0, y: 1 }, c: { x: 0.5, y: -0.01 } },
      },
      live12()),
    c("ref-rect-too-small-null", "MinimapGeometry.validReference",
      { rect: { x: 0, y: 0, width: 63, height: 100 }, anchors: {} }, live12()),
    c("ref-rect-out-of-client-null", "MinimapGeometry.validReference",
      { rect: { x: 2497, y: 0, width: 64, height: 64 }, anchors: {} }, live12()),
    c("ref-bounds-1200-ok", "MinimapGeometry.validReference",
      { rect: { x: 1360, y: 240, width: 1200, height: 1200 }, anchors: {} }, live12()),

    // resolveGeometry: user > measured (map 12) > formula (map 11) > null.
    c("geo-map11-formula-1920-dpi1", "MinimapGeometry.resolveGeometry", live11(), {}, { dpi: 1 }),
    c("geo-map11-formula-1920-dpi2", "MinimapGeometry.resolveGeometry", live11(), {}, { dpi: 2 }),
    c("geo-map11-formula-2560-dpi1", "MinimapGeometry.resolveGeometry",
      live11({ gameClientRectPx: client(0, 0, 2560, 1440) }), {}, { dpi: 1 }),
    c("geo-map11-formula-3840-dpi1", "MinimapGeometry.resolveGeometry",
      live11({ gameClientRectPx: client(0, 0, 3840, 2160) }), {}, { dpi: 1 }),
    c("geo-map11-formula-3840-dpi1-25", "MinimapGeometry.resolveGeometry",
      live11({ gameClientRectPx: client(0, 0, 3840, 2160) }), {}, { dpi: 1.25 }),
    c("geo-map11-formula-flip", "MinimapGeometry.resolveGeometry", live11({ flipMinimap: true }), {}, { dpi: 1 }),
    // mapTerrain null and globalScaleMilli null keep the formula alive but
    // lose the profile key.
    c("geo-map11-formula-terrain-null", "MinimapGeometry.resolveGeometry", live11({}, null), {}, { dpi: 1 }),
    c("geo-map11-formula-global-scale-null", "MinimapGeometry.resolveGeometry",
      live11({ globalScaleMilli: null }), {}, { dpi: 1 }),
    // minimapScaleMilli 0 passes the formula but fails the key (> 0 required).
    c("geo-map11-formula-scale-milli-0", "MinimapGeometry.resolveGeometry",
      live11({ minimapScaleMilli: 0 }), {}, { dpi: 1 }),
    // A user profile wins over the formula on both maps.
    c("geo-map11-user-wins", "MinimapGeometry.resolveGeometry",
      live11(), { "11:Default:1920:1080:1000:550:0": USER_ENTRY }, { dpi: 1 }),
    c("geo-map12-measured-dpi1", "MinimapGeometry.resolveGeometry", live12(), {}, { dpi: 1 }),
    c("geo-map12-measured-dpi2", "MinimapGeometry.resolveGeometry", live12(), {}, { dpi: 2 }),
    c("geo-map12-user-dpi1", "MinimapGeometry.resolveGeometry", live12(), { [MEASURED_KEY]: USER_ENTRY }, { dpi: 1 }),
    c("geo-map12-user-dpi2", "MinimapGeometry.resolveGeometry", live12(), { [MEASURED_KEY]: USER_ENTRY }, { dpi: 2 }),
    c("geo-map12-user-flip-key", "MinimapGeometry.resolveGeometry",
      live12({ flipMinimap: true }), { "12:Default:2560:1440:1470:550:1": USER_ENTRY }, { dpi: 1 }),
    // An existing but invalid user entry blocks every fallback.
    c("geo-map12-damaged-user-blocks", "MinimapGeometry.resolveGeometry",
      live12(), { [MEASURED_KEY]: { rect: { x: 0, y: 0, width: 63, height: 100 }, anchors: {} } }, { dpi: 1 }),
    // Map 12 has no formula fallback; another key never unlocks the profile.
    c("geo-map12-no-key-no-formula", "MinimapGeometry.resolveGeometry",
      live12({ minimapScaleMilli: 1000 }), {}, { dpi: 1 }),
    c("geo-dpi-zero-null", "MinimapGeometry.resolveGeometry", live12(), {}, { dpi: 0 }),
    c("geo-map11-hud-null", "MinimapGeometry.resolveGeometry",
      { mapId: 11, mapTerrain: "Default", hud: null }, {}, { dpi: 1 }),
  ],
};
