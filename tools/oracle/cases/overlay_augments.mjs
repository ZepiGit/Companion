// Golden cases for the `overlay_augments` module of companion-core (the pure
// badge geometry of ui/augment-selection.js: badgeLayout and cardAnchor).
//
// augment-selection.js assigns window.AugmentSelection inside an IIFE, so the
// shared loadUi() sandbox cannot see it. This module loads the real script into
// its own sandbox { window: {} } and calls the public functions directly; they
// are exported, so no bridge into the closure scope is needed. scripts stays
// empty. The controller and the badge renderer have their own modules,
// overlay_augment_selection and overlay_augment_badges.
//
// args[0] names the function. badgeLayout takes (snapshot, choice, origin,
// viewport); cardAnchor takes (snapshot, choice, origin). The numbers come from
// the real functions, including the four client sizes and the DPI-2 case of
// augment-badge-layout.test.mjs.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const SOURCE = readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "augment-selection.js"), "utf8");

const sandbox = { window: {}, console, Date };
vm.createContext(sandbox);
vm.runInContext(SOURCE, sandbox, { filename: "ui/augment-selection.js" });
const { badgeLayout, cardAnchor } = sandbox.window.AugmentSelection;

const ORACLE = "Date.__augmentOracle";
sandbox.Date.__augmentOracle = (name, ...args) => {
  if (name === "badgeLayout") return badgeLayout(args[0], args[1], args[2], args[3]);
  if (name === "cardAnchor") return cardAnchor(args[0], args[1], args[2]);
  throw new Error(`unknown augment oracle function ${name}`);
};

// The capture stays 1920x1080 and the card stays the same. Client size and the
// overlay viewport share CSS pixels (viewport = client / scale).
function scene(width, height, scale = 1) {
  return {
    snapshot: { geometry: { captureWidthPx: 1920, captureHeightPx: 1080,
      gameClientRectPx: { x: 0, y: 0, width, height } } },
    choice: { cardRectPx: { x: 200, y: 100, width: 200, height: 400 } },
    origin: { x: 0, y: 0, scale },
    viewport: { width: width / scale, height: height / scale },
  };
}

const layout = (id, snapshot, choice, origin, viewport) => ({
  id, fn: ORACLE, args: ["badgeLayout", snapshot, choice, origin, viewport],
});
const anchor = (id, snapshot, choice, origin) => ({
  id, fn: ORACLE, args: ["cardAnchor", snapshot, choice, origin],
});

const sizes = [[1280, 720], [1920, 1080], [2560, 1440], [3840, 2160]];
const cases = [];
for (const [width, height] of sizes) {
  const s = scene(width, height);
  cases.push(layout(`layout-${width}x${height}`, s.snapshot, s.choice, s.origin, s.viewport));
  cases.push(anchor(`anchor-${width}x${height}`, s.snapshot, s.choice, s.origin));
}

const dpi = scene(3840, 2160, 2);
cases.push(layout("layout-dpi-2", dpi.snapshot, dpi.choice, dpi.origin, dpi.viewport));

const clipped = scene(1920, 1080);
clipped.snapshot.geometry.gameClientRectPx.x = -120;
cases.push(layout("layout-client-shifted", clipped.snapshot, clipped.choice, clipped.origin, clipped.viewport));

const flat = scene(1920, 1080);
flat.viewport = { width: 1920, height: 400 };
cases.push(layout("layout-flat-viewport", flat.snapshot, flat.choice, flat.origin, flat.viewport));

const inside = scene(1920, 1080);
inside.choice.cardRectPx = { x: 10, y: 100, width: 400, height: 400 };
cases.push(layout("layout-card-near-edge", inside.snapshot, inside.choice, inside.origin, inside.viewport));

const tight = scene(1920, 1080);
tight.viewport = { width: 1920, height: 50 };
cases.push(layout("layout-no-vertical-room", tight.snapshot, tight.choice, tight.origin, tight.viewport));

const nan = scene(1920, 1080);
nan.viewport = { width: NaN, height: 1080 };
cases.push(layout("layout-nan-viewport", nan.snapshot, nan.choice, nan.origin, nan.viewport));

const zero = scene(1920, 1080);
zero.origin = { x: 0, y: 0, scale: 0 };
cases.push(layout("layout-zero-scale", zero.snapshot, zero.choice, zero.origin, zero.viewport));

const missing = scene(1920, 1080);
cases.push(layout("layout-no-geometry", { geometry: null }, missing.choice, missing.origin, missing.viewport));

const slender = scene(1920, 1080);
slender.choice.cardRectPx = { ...slender.choice.cardRectPx, width: 45 };
cases.push(layout("layout-card-too-narrow", slender.snapshot, slender.choice, slender.origin, slender.viewport));

const narrow = scene(1920, 1080);
narrow.choice.cardRectPx = { ...narrow.choice.cardRectPx, width: 100 };
cases.push(layout("layout-compact", narrow.snapshot, narrow.choice, narrow.origin, narrow.viewport));

const noCapture = scene(1920, 1080);
noCapture.snapshot.geometry.captureWidthPx = 0;
cases.push(anchor("anchor-no-capture", noCapture.snapshot, noCapture.choice, noCapture.origin));
cases.push(anchor("anchor-no-choice", scene(1920, 1080).snapshot, null, { x: 0, y: 0, scale: 1 }));

const shifted = scene(1920, 1080);
shifted.origin = { x: 100, y: 50, scale: 1 };
cases.push(anchor("anchor-shifted-origin", shifted.snapshot, shifted.choice, shifted.origin));

// ui/tests/augment-selection.test.mjs "capture coordinates convert to client
// then monitor CSS pixels independently of game DPI": a second monitor at
// x = -2560 and a 1.5 overlay scale, then the zero scale that gives no anchor.
const secondMonitor = scene(1920, 1080);
secondMonitor.snapshot.geometry.gameClientRectPx = { x: -2560, y: 120, width: 2560, height: 1440 };
cases.push(anchor("anchor-second-monitor-dpi-1.5", secondMonitor.snapshot, secondMonitor.choice, { x: -2560, y: 0, scale: 1.5 }));
cases.push(anchor("anchor-zero-scale", secondMonitor.snapshot, secondMonitor.choice, { x: 0, y: 0, scale: 0 }));

export default { module: "overlay_augments", scripts: [], cases };
