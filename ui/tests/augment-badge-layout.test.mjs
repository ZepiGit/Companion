import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';

const selection = readFileSync(new URL('../augment-selection.js', import.meta.url), 'utf8');

// Das echte Featuremodul wird ohne document geladen; badgeLayout ist dessen Export,
// kein Test-only-Duplikat und kein aus overlay.js geschnittener Quelltext.
function layout() {
  const context = vm.createContext({ window: {} });
  vm.runInContext(selection, context);
  assert.equal(typeof context.window.AugmentSelection.badgeLayout, 'function');
  return context.window.AugmentSelection.badgeLayout;
}

// Szene immer explizit: der Standard-snap in augment-selection.test.mjs nutzt
// x:-1920; ohne expliziten Ursprung wären alle Pins dieses Tests falsch.
// Capture bleibt 1920×1080, die Karte ist immer dieselbe; Clientgröße und
// Overlay-Viewport teilen sich dieselben CSS-Pixel (Viewport = Client / scale).
function scene(width, height, scale = 1) {
  return {
    snapshot: { geometry: { captureWidthPx: 1920, captureHeightPx: 1080,
      gameClientRectPx: { x: 0, y: 0, width, height } } },
    choice: { cardRectPx: { x: 200, y: 100, width: 200, height: 400 } },
    origin: { x: 0, y: 0, scale },
    viewport: { width: width / scale, height: height / scale },
  };
}

// A1: exakte Blitz-Metriken bei scale 1. Arithmetik (JS-Double, round2):
// 1920×1080: 0.5*(1920/3840 + 1080/2400) = 0.5*(0.5+0.45) = 0.475;
// trunc(50*0.475)=23; 0.7*23=16.1; 0.7*16.1=11.27; 0.5*16.1=8.05;
// contextFont=max(8.05,10)=10; 10*14/12=11.6667→11.67;
// sourceFont=max(16.1*11/24=7.379,10)=10; 10*12/11=10.909→10.91;
// copy=22.58; content=max(23,22.58)=23;
// height = 23 + 2*11.27 + 2 (1-px-Rahmen oben/unten) = 47.54.
// minWidth = 23 + 22.54 + 3 (2 px Tierkante + 1 px Rahmen rechts) = 48.54;
// compactThreshold = 48.54 + 8.05 + 65*10/12 = 110.76.
// 2560×1440: 0.5*(0.6667+0.6)=0.633333; trunc(31.6667)=31;
// height=31+2*15.19+2=63.38; minWidth=64.38; compactThreshold=134.00.
// 3840×2160: 0.5*(1+0.9)=0.95; trunc(47.5)=47;
// height=47+2*23.03+2=95.06; minWidth=96.06; compactThreshold=201.61.
// 1280×720: s=0.316666→0.4, icon=20, textHeight=14, padding=9.8,
// content=max(20,22.58)=22.58, height=22.58+19.6+2=44.18, minWidth=42.6,
// compactThreshold=42.6+7+54.1667=103.77.
const METRICS = [
  [1280, 720, 0.4,
    { icon: 20, tierFont: 20, textHeight: 14, padding: 9.8, gap: 7,
      contextFont: 10, contextLine: 11.67, sourceFont: 10, sourceLine: 10.91,
      minWidth: 42.6, compactThreshold: 103.77 }, 44.18],
  [1920, 1080, 0.475,
    { icon: 23, tierFont: 23, textHeight: 16.1, padding: 11.27, gap: 8.05,
      contextFont: 10, contextLine: 11.67, sourceFont: 10, sourceLine: 10.91,
      minWidth: 48.54, compactThreshold: 110.76 }, 47.54],
  [2560, 1440, 0.6333333333333333,
    { icon: 31, tierFont: 31, textHeight: 21.7, padding: 15.19, gap: 10.85,
      contextFont: 10.85, contextLine: 12.66, sourceFont: 10, sourceLine: 10.91,
      minWidth: 64.38, compactThreshold: 134 }, 63.38],
  [3840, 2160, 0.95,
    { icon: 47, tierFont: 47, textHeight: 32.9, padding: 23.03, gap: 16.45,
      contextFont: 16.45, contextLine: 19.19, sourceFont: 15.08, sourceLine: 16.45,
      minWidth: 96.06, compactThreshold: 201.61 }, 95.06],
];

test('resolution scaling produces the exact Blitz metrics at all four client sizes', () => {
  const calculate = layout();
  for (const [width, height, resolutionScale, metrics, expectedHeight] of METRICS) {
    const { snapshot, choice, origin, viewport } = scene(width, height);
    const badge = calculate(snapshot, choice, origin, viewport);
    assert.ok(badge, `${width}x${height}`);
    assert.ok(Math.abs(badge.metrics.resolutionScale - resolutionScale) < 1e-12,
      `${width}x${height}: ${badge.metrics.resolutionScale}`);
    for (const [key, value] of Object.entries(metrics)) {
      assert.equal(badge.metrics[key], value, `${width}x${height} ${key}`);
    }
    assert.equal(badge.height, expectedHeight, `${width}x${height} height`);
  }
});

// A2/A3: Unterkante des Beschreibungsrechtecks (Annahme A-3) bei 1920×1080.
// descBottom = 100 + 0.85*400 = 440; top = 440 − 0.2*47.54 = 430.492 → 430.49;
// bottom = 440 + 0.8*47.54 = 478.032 → 478.03 (innerhalb Kartenunterkante 500).
test('the plate hangs on the description bottom edge at 1920x1080', () => {
  const { snapshot, choice, origin, viewport } = scene(1920, 1080);
  const badge = layout()(snapshot, choice, origin, viewport);
  const descBottom = 100 + 0.85 * 400;
  assert.equal(badge.top, 430.49);
  assert.ok(Math.abs(descBottom - 0.2 * badge.height - 430.492) < 1e-9);
  assert.ok(Math.abs(badge.top + badge.height - (descBottom + 0.8 * badge.height)) < 0.006);
  assert.equal(badge.left, 300);
  assert.equal(badge.maxWidth, 184);
  assert.equal(badge.compact, false);
  assert.ok(badge.top + badge.height <= 500);
});

test('all four client sizes keep the plate inside its card', () => {
  const calculate = layout();
  const placements = [
    [1280, 720, 284.5, 117.33],
    [1920, 1080, 430.49, 184],
    [2560, 1440, 573.99, 250.67],
    [3840, 2160, 860.99, 384],
  ];
  for (const [width, height, expectedTop, expectedMaxWidth] of placements) {
    const { snapshot, choice, origin, viewport } = scene(width, height);
    const badge = calculate(snapshot, choice, origin, viewport);
    assert.ok(badge, `${width}x${height}`);
    const cardTop = 100 * height / 1080;
    const cardHeight = 400 * height / 1080;
    const descBottom = cardTop + 0.85 * cardHeight;
    assert.equal(badge.top, expectedTop, `${width}x${height} top`);
    assert.equal(badge.maxWidth, expectedMaxWidth, `${width}x${height} maxWidth`);
    assert.ok(badge.top + badge.height >= descBottom, `${width}x${height} unter descBottom`);
    assert.ok(badge.top + badge.height <= cardTop + cardHeight, `${width}x${height} in der Karte`);
  }
});

// A4: physische Clientpixel, einmal durch origin.scale geteilt. JS-Double:
// 0.7*16.45 ergibt 11.514999999999999 → round2 → 11.51; 0.5*16.45 = 8.225 →
// round2 → 8.23. Nicht Dezimalmathematik, sondern Math.round(x*100)/100.
test('DPI 2 halves only the physical metrics once', () => {
  const { snapshot, choice, origin, viewport } = scene(3840, 2160, 2);
  const badge = layout()(snapshot, choice, origin, viewport);
  assert.equal(badge.metrics.icon, 23.5);
  assert.equal(badge.metrics.tierFont, 23.5);
  assert.equal(badge.metrics.textHeight, 16.45);
  assert.equal(badge.metrics.padding, 11.51);
  assert.equal(badge.metrics.gap, 8.23);
  assert.equal(badge.metrics.minWidth, 49.52);
  assert.equal(badge.metrics.compactThreshold, 111.92);
  assert.equal(badge.height, 48.52);
  assert.equal(badge.top, 430.3);
  assert.equal(badge.maxWidth, 184);
});

test('horizontal and vertical clamping never leave the client viewport', () => {
  const calculate = layout();
  const clipped = scene(1920, 1080);
  clipped.snapshot.geometry.gameClientRectPx.x = -120;
  const badge = calculate(clipped.snapshot, clipped.choice, clipped.origin, clipped.viewport);
  assert.ok(badge.left - badge.maxWidth / 2 >= 8);
  assert.ok(badge.left + badge.maxWidth / 2 <= clipped.viewport.width - 8);

  const flat = scene(1920, 1080);
  flat.viewport = { width: 1920, height: 400 };
  const clamped = calculate(flat.snapshot, flat.choice, flat.origin, flat.viewport);
  assert.equal(clamped.top, 344.46);
  assert.ok(Math.abs(clamped.top + clamped.height - 392) < 1e-9);
});

test('a card inside the viewport keeps the plate between its own 8-px margins', () => {
  const calculate = layout();
  // Karte vollständig im Viewport, aber nah am linken Rand: Eine ungeklemmte
  // Zentrierung darf die Platte trotzdem nicht über cardLeft+8/cardRight−8
  // hinausschieben. Karte 10..410, Viewport 1920 → Mitte 210.
  const inside = scene(1920, 1080);
  inside.choice.cardRectPx = { x: 10, y: 100, width: 400, height: 400 };
  const badge = calculate(inside.snapshot, inside.choice, inside.origin, inside.viewport);
  assert.ok(badge);
  const cardLeft = 10, cardRight = 410;
  assert.ok(badge.left - badge.maxWidth / 2 >= cardLeft + 8 - 1e-9,
    `${badge.left} - ${badge.maxWidth / 2} >= ${cardLeft + 8}`);
  assert.ok(badge.left + badge.maxWidth / 2 <= cardRight - 8 + 1e-9,
    `${badge.left} + ${badge.maxWidth / 2} <= ${cardRight - 8}`);
});

test('invalid geometry, missing space and too narrow cards return null without guessing', () => {
  const calculate = layout();
  const tight = scene(1920, 1080);
  tight.viewport = { width: 1920, height: 50 };
  assert.equal(calculate(tight.snapshot, tight.choice, tight.origin, tight.viewport), null);
  const nan = scene(1920, 1080);
  nan.viewport = { width: NaN, height: 1080 };
  assert.equal(calculate(nan.snapshot, nan.choice, nan.origin, nan.viewport), null);
  const zero = scene(1920, 1080);
  zero.origin = { x: 0, y: 0, scale: 0 };
  assert.equal(calculate(zero.snapshot, zero.choice, zero.origin, zero.viewport), null);
  const missing = scene(1920, 1080);
  missing.snapshot.geometry = null;
  assert.equal(calculate(missing.snapshot, missing.choice, missing.origin, missing.viewport), null);

  // Karte 45 → maxWidth 29 < minWidth 48.54 → null.
  const slender = scene(1920, 1080);
  slender.choice.cardRectPx.width = 45;
  assert.equal(calculate(slender.snapshot, slender.choice, slender.origin, slender.viewport), null);
  // Karte 100 → maxWidth 84 zwischen Mindestbreite und compactThreshold.
  const narrow = scene(1920, 1080);
  narrow.choice.cardRectPx.width = 100;
  const compact = calculate(narrow.snapshot, narrow.choice, narrow.origin, narrow.viewport);
  assert.equal(compact.compact, true);
  assert.equal(compact.maxWidth, 84);
  assert.equal(compact.height, 47.54, 'Compact-Content ist nur das Icon');
});
