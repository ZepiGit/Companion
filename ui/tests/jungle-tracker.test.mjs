import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const source = readFileSync(new URL('../jungle-tracker.js', import.meta.url), 'utf8');
const plain = (value) => JSON.parse(JSON.stringify(value));

function load() {
  const context = vm.createContext({ window: {}, I18N: { t: (key) => key, getLang: () => 'en' }, console });
  vm.runInContext(source, context);
  return context.window.JungleTracker;
}
const T = load();

const NOW = 1_800_000_000_000; // ms
const CONFIG = { enabled: true, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 };
const GEOMETRY = {
  gameClientRectPx: { x: 100, y: 50, width: 1920, height: 1080 },
  minimapRectPx: { x: 1520, y: 680, width: 380, height: 380 },
};
const CELLS = [{ x: 0.5, y: 0.5, p: 0.4 }, { x: 0.25, y: 0.75, p: 0.1 }];
function frame(extra = {}) {
  return { type: 'jungler_probability', champion: 'Hecarim', cells: CELLS, unseen_s: 5, spread: 0.1, is_dead: false,
    respawn_in_s: null, game_time: 600, timestamp: NOW / 1000, ...extra };
}
function sighting(extra = {}) {
  return { type: 'jungler_sighting', champion: 'Hecarim', location: 'Dragon Pit', region: 'river', unseen_s: 20,
    game_time: 600, timestamp: NOW / 1000, reason: 'appeared', ...extra };
}
function snap(extra = {}) {
  return { schemaVersion: 1, revision: 1, sessionKey: 'g1', gameTime: 600, status: 'tracking', reason: null, config: { ...CONFIG },
    observedAtUnixMs: NOW, geometry: GEOMETRY,
    jungler: { champion: 'Hecarim', championId: 120, isDead: false, respawnSeconds: null, location: null, region: null,
      lastKnownLocation: null, miaDuration: 0, isMia: false, lastSeenAtGameTime: null },
    probability: frame(), sighting: null, ...extra };
}

test('the internal-only native bridge hydrates, accepts events and saves the backend response', async () => {
  const callbacks = new Map(), handlers = new Map();
  let next = 1, revision = 1;
  const window = { addEventListener() {}, __TAURI_INTERNALS__: {
    transformCallback(callback) { const id = next++; callbacks.set(id, callback); return id; },
    unregisterCallback(id) { callbacks.delete(id); },
    async invoke(command, args) {
      if (command === 'plugin:event|listen') { handlers.set(args.event, args.handler); return 1; }
      if (command === 'plugin:event|unlisten') { handlers.delete(args.event); return null; }
      if (command === 'get_jungle_tracker_snapshot') return snap({ revision });
      if (command === 'set_jungle_tracker_config') return snap({ revision: ++revision, config: { ...args.config, lostAfterSeconds: 20 } });
      throw new Error(`Unexpected command ${command}`);
    },
  } };
  vm.runInContext(source, vm.createContext({ window, console, setTimeout, clearTimeout }));
  const controller = window.jungleTracker;
  try {
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(controller.get().status, 'tracking');
    await controller.setConfig({ lostAfterSeconds: 25 });
    assert.equal(controller.get().config.lostAfterSeconds, 20);
    callbacks.get(handlers.get('jungle-tracker'))({ payload: snap({ revision: ++revision, status: 'waiting_game', sessionKey: null }) });
    assert.equal(controller.get().status, 'waiting_game');
    assert.equal(controller.get().probability, null);
    assert.equal(window.__TAURI__, undefined, 'the controller must not overwrite globals');
  } finally { controller.dispose(); }
});

test('a snapshot with the wrong schema, status, revision or config is rejected', () => {
  assert.ok(T.validateSnapshot(snap()));
  assert.equal(T.validateSnapshot(snap({ schemaVersion: 2 })), null);
  assert.equal(T.validateSnapshot(snap({ status: 'running' })), null);
  assert.equal(T.validateSnapshot(snap({ revision: -1 })), null);
  assert.equal(T.validateSnapshot(snap({ config: { ...CONFIG, lostAfterSeconds: 'x' } })), null);
});

test('a disabled or waiting snapshot never carries a jungler, frame or sighting from an earlier game', () => {
  for (const status of ['disabled', 'waiting_game']) {
    const out = T.validateSnapshot(snap({ status, sessionKey: null, sighting: sighting() }));
    assert.equal(out.jungler, null);
    assert.equal(out.probability, null);
    assert.equal(out.sighting, null);
  }
});

test('malformed frame cells are dropped and a frame without cells array is not a frame', () => {
  const out = T.validateSnapshot(snap({ probability: frame({ cells: [{ x: 0.1, y: 0.2, p: 0.3 }, { x: 'a', y: 0, p: 1 }, null] }) }));
  assert.deepEqual(plain(out.probability.cells), [{ x: 0.1, y: 0.2, p: 0.3 }]);
  assert.equal(T.validateSnapshot(snap({ probability: { ...frame(), cells: undefined } })).probability, null);
});

test('status precedence: dead beats spotted, never-seen is UNSEEN not MIA, MIA turns danger at 45 s', () => {
  const j = (extra) => ({ champion: 'H', championId: 1, isDead: false, respawnSeconds: null, location: null, region: null,
    lastKnownLocation: null, miaDuration: 0, isMia: false, lastSeenAtGameTime: null, ...extra });
  assert.equal(T.deriveJunglerStatus(null).kind, 'none');
  assert.equal(T.deriveJunglerStatus(j({ isDead: true, location: 'Dragon Pit', respawnSeconds: 12.2 })).kind, 'dead');
  assert.equal(T.deriveJunglerStatus(j({ isDead: true, respawnSeconds: 12.2 })).seconds, 13);
  assert.equal(T.deriveJunglerStatus(j({ isDead: true })).seconds, null);
  assert.equal(T.deriveJunglerStatus(j({ location: 'Red Krugs', isMia: true, miaDuration: 90 })).kind, 'spotted');
  assert.equal(T.deriveJunglerStatus(j({ isMia: true })).kind, 'unseen', 'no evidence -> not MIA');
  assert.equal(T.deriveJunglerStatus(j()).kind, 'unseen');
  const warn = T.deriveJunglerStatus(j({ isMia: true, miaDuration: 44.9, lastKnownLocation: 'Top River' }));
  assert.deepEqual([warn.kind, warn.level, warn.seconds], ['mia', 'warning', 44]);
  assert.equal(T.deriveJunglerStatus(j({ isMia: true, miaDuration: 45, lastKnownLocation: 'Top River' })).level, 'danger');
  const fading = T.deriveJunglerStatus(j({ miaDuration: 8, lastKnownLocation: 'Top River' }));
  assert.deepEqual([fading.kind, fading.level], ['fading', 'info']);
});

test('spread and unseen factors follow the documented curves', () => {
  assert.equal(T.spreadFactor(0), 1);
  assert.equal(T.spreadFactor(0.3), 0.25);
  assert.equal(T.spreadFactor(1), 0.25);
  assert.ok(Math.abs(T.spreadFactor(0.15) - 0.625) < 1e-9);
  assert.equal(T.unseenFactor(0), 0.05);
  assert.equal(T.unseenFactor(2.5), 1);
  assert.equal(T.unseenFactor(9), 1);
  assert.ok(Math.abs(T.unseenFactor(1.25) - 0.525) < 1e-9);
});

test('blob alpha is normalised to the strongest cell; colour follows raw probability', () => {
  const specs = T.blobSpecs([{ x: 0.5, y: 0.5, p: 0.4 }, { x: 0.25, y: 0.75, p: 0.2 }], { width: 400, height: 300 }, 1);
  assert.equal(specs.length, 2);
  assert.ok(Math.abs(specs[0].alpha - Math.min(1, 0.45 / 0.55)) < 1e-9);
  assert.ok(Math.abs(specs[1].alpha - 0.5 * (0.45 / 0.55)) < 1e-9);
  assert.deepEqual([specs[0].x, specs[0].y], [200, 150]);
  assert.ok(Math.abs(specs[0].radius - 28) < 1e-9, 'radius is 7% of the minimap width');
  assert.deepEqual(plain(T.heatColor(0)), [255, 184, 77]);
  assert.deepEqual(plain(T.heatColor(1)), [255, 59, 71]);
  assert.deepEqual(specs[1].color, T.heatColor(0.2), 'colour is not normalised to the maximum');
  assert.deepEqual(plain(T.blobSpecs([{ x: 0.5, y: 0.5, p: 0 }], { width: 400, height: 300 }, 1)), []);
});

test('heatmap plan: hidden before 1:15, visible at 1:15, hidden once the frame arrived 3.5 s ago', () => {
  const ctx = { nowMs: NOW, gameLive: true, probabilityReceivedAt: NOW };
  const plan = (s, extra = {}) => T.heatmapPlan(T.validateSnapshot(s), { ...ctx, ...extra }).mode;
  assert.equal(plan(snap({ probability: frame({ game_time: 74.9 }) })), 'hidden');
  assert.equal(plan(snap({ probability: frame({ game_time: 75 }) })), 'cells');
  assert.equal(plan(snap({ probability: frame({ game_time: null }) })), 'hidden');
  assert.equal(plan(snap(), { nowMs: NOW + 3499 }), 'cells');
  assert.equal(plan(snap(), { nowMs: NOW + 3500 }), 'hidden');
  assert.equal(plan(snap({ probability: frame({ cells: [] }) })), 'hidden');
  assert.equal(plan(snap(), { nowMs: NOW - 1000 }), 'cells', 'a 1 s clock step back stays tolerated');
  assert.equal(plan(snap(), { nowMs: NOW - 1001 }), 'hidden');
  const unreceived = T.heatmapPlan(T.validateSnapshot(snap()), { ...ctx, probabilityReceivedAt: null });
  assert.deepEqual(plain(unreceived), { mode: 'hidden', reason: 'expired' }, 'a frame without a local receipt is never shown');
});

test('heatmap plan: dead shows a respawn chip instead of blobs, even without cells', () => {
  const dead = snap({ probability: frame({ is_dead: true, respawn_in_s: 20.6, cells: [] }) });
  const out = T.heatmapPlan(T.validateSnapshot(dead), { nowMs: NOW, gameLive: true, probabilityReceivedAt: NOW });
  assert.deepEqual(plain(out), { mode: 'respawn', seconds: 21 });
  const unknown = snap({ probability: frame({ is_dead: true, respawn_in_s: null }) });
  assert.equal(T.heatmapPlan(T.validateSnapshot(unknown), { nowMs: NOW, gameLive: true, probabilityReceivedAt: NOW }).seconds, null);
});

test('heatmap is gated by config, status, geometry, stale game, edit mode and the master switch', () => {
  const run = (s, extra = {}) => T.heatmapPlan(T.validateSnapshot(s), { nowMs: NOW, gameLive: true, probabilityReceivedAt: NOW, ...extra }).mode;
  assert.equal(run(snap()), 'cells');
  assert.equal(run(snap({ config: { ...CONFIG, heatmapEnabled: false } })), 'hidden');
  assert.equal(run(snap({ config: { ...CONFIG, enabled: false } })), 'hidden');
  assert.equal(run(snap({ status: 'needs_calibration' })), 'hidden');
  assert.equal(run(snap({ geometry: null })), 'hidden');
  assert.equal(run(snap(), { gameLive: false }), 'hidden');
  assert.equal(run(snap(), { moving: true }), 'hidden');
  assert.equal(run(snap(), { allowed: false }), 'hidden');
});

test('minimap geometry: client-relative minimap + global client rect map through the overlay origin and scale', () => {
  const css = T.minimapCssRect(T.validateSnapshot(snap()).geometry, { x: 100, y: 50, scale: 2 });
  assert.deepEqual(plain(css), { left: 760, top: 340, width: 190, height: 190 });
  assert.equal(T.minimapCssRect(T.validateSnapshot(snap()).geometry, { x: 0, y: 0, scale: 0 }), null);
  assert.equal(T.minimapCssRect(null, { x: 0, y: 0, scale: 1 }), null);
});

function fakeCanvas() {
  const calls = [];
  const ctx = {
    setTransform: (...a) => calls.push(['transform', ...a]),
    clearRect: () => calls.push(['clear']),
    createRadialGradient: () => ({ addColorStop: (offset, color) => calls.push(['gradient', offset, color]) }),
    beginPath() {}, arc: () => calls.push(['arc']), fill() {},
    set fillStyle(v) {}, get fillStyle() { return null; },
  };
  return { width: 0, height: 0, getContext: () => ctx, calls };
}
function renderer(reduced = false) {
  let time = 0, next = 1;
  const queue = new Map();
  const canvas = fakeCanvas();
  const r = T.createHeatmapRenderer({
    canvas, now: () => time, raf: (cb) => { queue.set(next, cb); return next++; }, caf: (id) => queue.delete(id), reducedMotion: () => reduced,
  });
  return { r, canvas, tick(ms) { time += ms; const cbs = [...queue.values()]; queue.clear(); cbs.forEach((cb) => cb()); }, pending: () => queue.size };
}
const probFrame = (cells, extra = {}) => T.validateSnapshot(snap({ probability: frame({ cells, ...extra }) })).probability;

test('first frame paints immediately; a changed frame crossfades over 350 ms; reduced motion paints at once', () => {
  const a = renderer();
  a.r.paint(probFrame(CELLS), { width: 100, height: 100 }, 2);
  assert.equal(a.pending(), 0);
  assert.deepEqual([a.canvas.width, a.canvas.height], [200, 200], 'backing store is size x DPR');
  a.r.paint(probFrame([{ x: 0.1, y: 0.1, p: 0.9 }]), { width: 100, height: 100 }, 2);
  assert.equal(a.pending(), 1);
  a.tick(100);
  assert.equal(a.r.isAnimating(), true);
  a.tick(300);
  assert.equal(a.r.isAnimating(), false);

  const b = renderer(true);
  b.r.paint(probFrame(CELLS), { width: 100, height: 100 }, 1);
  b.r.paint(probFrame([{ x: 0.1, y: 0.1, p: 0.9 }]), { width: 100, height: 100 }, 1);
  assert.equal(b.pending(), 0);
});

test('identical cells with a new spread repaint instead of keeping a stale intensity', () => {
  const a = renderer();
  a.r.paint(probFrame(CELLS, { spread: 0 }), { width: 100, height: 100 }, 1);
  const intensity = () => Number(a.canvas.calls.filter(call => call[0] === 'gradient' && call[1] === 0).at(-2)[2].split(', ').at(-1).slice(0, -1));
  const before = intensity();
  a.r.paint(probFrame(CELLS, { spread: 0.3 }), { width: 100, height: 100 }, 1);
  assert.ok(Math.abs(intensity() - before * 0.25) < 1e-9);
  assert.equal(a.pending(), 0);
});

test('repainting the same target mid-fade keeps the running 350 ms fade (no restart)', () => {
  const a = renderer();
  a.r.paint(probFrame(CELLS), { width: 100, height: 100 }, 1);
  const target = [{ x: 0.1, y: 0.1, p: 0.9 }];
  a.r.paint(probFrame(target), { width: 100, height: 100 }, 1);
  a.tick(200);
  a.r.paint(probFrame(target), { width: 100, height: 100 }, 1);
  a.tick(160);
  assert.equal(a.r.isAnimating(), false, 'fade completes 350 ms after it started');
});

test('no cells / hidden clears and cancels a running fade', () => {
  const a = renderer();
  a.r.paint(probFrame(CELLS), { width: 100, height: 100 }, 1);
  a.r.paint(probFrame([{ x: 0.1, y: 0.1, p: 0.9 }]), { width: 100, height: 100 }, 1);
  a.r.clear();
  assert.equal(a.pending(), 0);
  assert.equal(a.r.isAnimating(), false);
});

// Referenz der Zeichenbefehle vor der Optimierung: Alpha und Farbe direkt aus der
// Formel (p / maxP) * (centerMax / canvasMax) * factor, unabhängig von blobSpecs.
function recordingCanvas() {
  const calls = [];
  const ctx = {
    setTransform: (...a) => calls.push(['transform', ...a]),
    clearRect: (...a) => calls.push(['clear', ...a]),
    createRadialGradient: (...a) => { calls.push(['radial', ...a]); return { addColorStop: (offset, color) => calls.push(['stop', offset, color]) }; },
    beginPath: () => calls.push(['begin']), arc: (...a) => calls.push(['arc', ...a]), fill: () => calls.push(['fill']),
    set fillStyle(v) { calls.push(['fillStyle', typeof v]); }, get fillStyle() { return null; },
  };
  return { width: 0, height: 0, getContext: () => ctx, calls };
}
function referenceBlobCommands(cells, size, factor) {
  const clamp01 = (x) => Math.min(1, Math.max(0, x));
  const maxP = cells.reduce((m, c) => Math.max(m, clamp01(c.p)), 0);
  const out = [];
  if (maxP <= 0 || factor <= 0) return out;
  const radius = size.width * 0.07;
  for (const c of cells) {
    const alpha = Math.min(1, (clamp01(c.p) / maxP) * (0.45 / 0.55) * factor);
    if (alpha <= 0) continue;
    const t = clamp01(c.p), low = [255, 184, 77], high = [255, 59, 71];
    const rgb = [0, 1, 2].map((i) => Math.round(low[i] + (high[i] - low[i]) * t)).join(', ');
    const x = c.x * size.width, y = c.y * size.height;
    out.push(['radial', x, y, 0, x, y, radius], ['stop', 0, `rgba(${rgb}, ${alpha})`], ['stop', 1, `rgba(${rgb}, 0)`],
      ['fillStyle', 'object'], ['begin'], ['arc', x, y, radius, 0, Math.PI * 2], ['fill']);
  }
  return out;
}
function referenceDraw(from, to, size, dpr, progress) {
  return [['transform', dpr, 0, 0, dpr, 0, 0], ['clear', 0, 0, size.width, size.height],
    ...(from && progress < 1 ? referenceBlobCommands(from.cells, size, from.factor * (1 - progress)) : []),
    ...referenceBlobCommands(to.cells, size, to.factor * progress)];
}
function clockedRenderer(canvas) {
  let time = 0, next = 1;
  const queue = new Map();
  const r = T.createHeatmapRenderer({ canvas, now: () => time, raf: (cb) => { queue.set(next, cb); return next++; }, caf: (id) => queue.delete(id), reducedMotion: () => false });
  return { r, set(ms) { time = ms; }, frame() { const cbs = [...queue.values()]; queue.clear(); cbs.forEach((cb) => cb()); return cbs.length; }, pending: () => queue.size };
}

test('fade draw commands equal the formula-based reference for given progress values (M3a)', () => {
  const canvas = recordingCanvas(), c = clockedRenderer(canvas), size = { width: 190, height: 190 }, dpr = 1.5;
  const fromCells = [{ x: 0.5, y: 0.5, p: 0.4 }, { x: 0.25, y: 0.75, p: 0.1 }, { x: 0.8, y: 0.2, p: 0 }];
  const toCells = [{ x: 0.1, y: 0.1, p: 0.9 }, { x: 0.6, y: 0.4, p: 0.3 }];
  const fromFrame = probFrame(fromCells, { spread: 0.1, unseen_s: 5 }), toFrame = probFrame(toCells, { spread: 0.2, unseen_s: 1 });
  c.r.paint(fromFrame, size, dpr);
  const from = { cells: fromFrame.cells, factor: T.frameFactor(fromFrame) }, to = { cells: toFrame.cells, factor: T.frameFactor(toFrame) };
  assert.deepEqual(canvas.calls, referenceDraw(null, from, size, dpr, 1), 'initial paint');
  c.set(1000);
  c.r.paint(toFrame, size, dpr);
  for (const elapsed of [1000 + 100, 1000 + 200, 1000 + 350, 1000 + 400]) {
    if (elapsed === 1000 + 400 && !c.pending()) break;
    canvas.calls.length = 0;
    c.set(elapsed);
    c.frame();
    const progress = Math.min(1, (elapsed - 1000) / 350);
    assert.deepEqual(canvas.calls, referenceDraw(from, to, size, dpr, progress), `progress ${progress}`);
  }
});

test('heatmap fade draws on phase-stable 30 Hz targets, not 20 fps and not every frame (M3b)', () => {
  const canvas = recordingCanvas(), c = clockedRenderer(canvas), size = { width: 100, height: 100 };
  c.r.paint(probFrame(CELLS), size, 1);
  c.set(5000);
  c.r.paint(probFrame([{ x: 0.1, y: 0.1, p: 0.9 }]), size, 1);
  canvas.calls.length = 0;
  let callbacks = 0;
  for (let k = 1; c.pending(); k++) {
    assert.ok(k < 100, 'fade terminates');
    c.set(5000 + 1 + k * (1000 / 60)); // 1 ms Versatz: keine Termine exakt auf Gleitkommagrenzen
    callbacks += c.frame();
  }
  const draws = canvas.calls.filter((call) => call[0] === 'clear').length;
  assert.ok(draws >= 11 && draws <= 13, `draws in one 350 ms fade at 60 Hz rAF: ${draws}`);
  assert.ok(callbacks >= 21, `rAF callbacks keep running every frame: ${callbacks}`);
  assert.equal(c.r.isAnimating(), false);
});

test('first rAF of a fade draws, throttled callbacks skip, and the first callback with progress >= 1 always draws the final image (M3b)', () => {
  const canvas = recordingCanvas(), c = clockedRenderer(canvas), size = { width: 100, height: 100 };
  const target = [{ x: 0.1, y: 0.1, p: 0.9 }];
  c.r.paint(probFrame(CELLS), size, 1);
  c.set(2000);
  c.r.paint(probFrame(target), size, 1);
  const drawsSince = () => canvas.calls.filter((call) => call[0] === 'clear').length;
  canvas.calls.length = 0;
  c.set(2000 + 5); c.frame();
  assert.equal(drawsSince(), 1, 'first rAF callback draws');
  c.set(2000 + 20); c.frame();
  assert.equal(drawsSince(), 1, 'before the next 33.3 ms target nothing is drawn');
  c.set(2000 + 34); c.frame();
  assert.equal(drawsSince(), 2, 'the next target draws');
  c.set(2000 + 40); c.frame();
  assert.equal(drawsSince(), 2, 'phase-stable: the next target is 66.7 ms after the start, not 33 ms after the last draw');
  canvas.calls.length = 0;
  c.set(2000 + 351); c.frame();
  assert.equal(drawsSince(), 1, 'completion draws regardless of the schedule');
  assert.equal(c.pending(), 0);
  const direct = recordingCanvas(), reduced = T.createHeatmapRenderer({ canvas: direct, now: () => 0, raf: () => 0, caf() {}, reducedMotion: () => true });
  reduced.paint(probFrame(target), size, 1);
  assert.deepEqual(canvas.calls, direct.calls, 'final image equals an immediate paint of the target');
});

function controllerHarness({ initial = snap(), saveImpl } = {}) {
  let emitEvent = null, loads = 0, time = NOW;
  const saves = [];
  const c = T.createController({
    subscribe: async (cb) => { emitEvent = cb; return () => { emitEvent = null; }; },
    load: async () => { loads++; return initial; },
    save: async (config) => { saves.push(plain(config)); return saveImpl ? saveImpl(config, saves.length) : snap({ revision: 100 + saves.length, config }); },
    now: () => time, retryMs: 0,
  });
  return { c, event: (s) => emitEvent({ payload: s }), saves, loads: () => loads, advance(ms) { time += ms; } };
}

test('older or equal revisions never replace the current snapshot (stale replay)', async () => {
  const h = controllerHarness({ initial: snap({ revision: 5 }) });
  await h.c.connect();
  h.event(snap({ revision: 4, status: 'waiting_game', sessionKey: null }));
  h.event(snap({ revision: 5, status: 'waiting_game', sessionKey: null }));
  assert.equal(h.c.get().status, 'tracking');
  h.event(snap({ revision: 6, status: 'waiting_game', sessionKey: null }));
  assert.equal(h.c.get().status, 'waiting_game');
  assert.equal(h.c.get().probability, null);
});

test('a failed config command reports the failure and keeps the backend state (no fake persistence)', async () => {
  const h = controllerHarness({ saveImpl: () => { throw new Error('database is locked'); } });
  await h.c.connect();
  await assert.rejects(h.c.setConfig({ heatmapEnabled: false }), /database is locked/);
  assert.equal(h.c.get().config.heatmapEnabled, true);
  assert.equal(h.c.effectiveConfig().heatmapEnabled, true);
  assert.equal(h.c.isPending(), false);
  assert.match(h.c.getConfigError(), /database is locked/);
});

test('a successful config command shows the backend response, not the request', async () => {
  const h = controllerHarness({ saveImpl: (config) => snap({ revision: 50, config: { ...config, lostAfterSeconds: 20 } }) });
  await h.c.connect();
  await h.c.setConfig({ lostAfterSeconds: 25 });
  assert.equal(h.c.get().config.lostAfterSeconds, 20);
  assert.equal(h.c.getConfigError(), null);
});

test('overlapping config changes are sent against the pending config so no toggle is lost', async () => {
  const h = controllerHarness();
  await h.c.connect();
  const first = h.c.setConfig({ heatmapEnabled: false });
  const second = h.c.setConfig({ calloutsEnabled: false });
  await Promise.all([first, second]);
  assert.deepEqual(h.saves[1], { enabled: true, heatmapEnabled: false, calloutsEnabled: false, lostAfterSeconds: 15 });
});

test('config values outside the backend range are rejected before any command is sent', async () => {
  const h = controllerHarness();
  await h.c.connect();
  await assert.rejects(h.c.setConfig({ lostAfterSeconds: 5 }));
  await assert.rejects(h.c.setConfig({ lostAfterSeconds: 301 }));
  assert.equal(h.saves.length, 0);
});

test('the game counts as live only while the clock keeps moving (15 s)', async () => {
  const h = controllerHarness({ initial: snap({ gameTime: 600 }) });
  await h.c.connect();
  assert.equal(h.c.isGameLive(NOW), true);
  assert.equal(h.c.isGameLive(NOW + 15000), true);
  assert.equal(h.c.isGameLive(NOW + 15001), false);
  h.advance(10000);
  h.event(snap({ revision: 2, gameTime: 601, observedAtUnixMs: NOW + 10000 }));
  assert.equal(h.c.isGameLive(NOW + 15001), true, 'a moved clock restarts the window');
});

test('the sighting strip counts from local receipt: pulses for 5 s, expires after 180 s, absent without receipt', () => {
  const received = NOW + 2000; // Sensor-Zeitstempel liegt 2 s vor dem Eingang
  const at = (age) => T.sightingStrip(T.validateSnapshot(snap({ sighting: sighting() })), received + age * 1000, received);
  assert.deepEqual(plain(at(0)), { location: 'Dragon Pit', seconds: 0, fresh: true, reason: 'appeared' });
  assert.equal(at(4.9).fresh, true);
  assert.equal(at(5).fresh, false);
  assert.equal(at(61.7).seconds, 61);
  assert.notEqual(at(180), null);
  assert.equal(at(180.1), null);
  assert.equal(T.sightingStrip(T.validateSnapshot(snap({ sighting: null })), NOW, received), null);
  assert.equal(T.sightingStrip(T.validateSnapshot(snap({ sighting: sighting() })), NOW, null), null);
});

test('a sighting delivered late still gets a full strip lifetime from arrival, not from its sensor age', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1 }) });
  await h.c.connect();
  h.advance(30000); // 30 s nach dem Sensor-Zeitstempel eingetroffen
  h.event(snap({ revision: 2, observedAtUnixMs: NOW + 30000, sighting: sighting() }));
  const received = h.c.sightingReceivedAt();
  assert.equal(received, NOW + 30000);
  const strip = T.sightingStrip(h.c.get(), received + 1500, received);
  assert.deepEqual([strip.seconds, strip.fresh], [1, true]);
  // Ein späterer Snapshot mit demselben Alarm verlängert die Lebensdauer nicht.
  h.advance(60000);
  h.event(snap({ revision: 3, observedAtUnixMs: NOW + 90000, sighting: sighting() }));
  assert.equal(h.c.sightingReceivedAt(), NOW + 30000);
});

test('a live event gets its local receipt even when its sensor timestamp is older than 180 s', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1 }) });
  await h.c.connect();
  h.event(snap({ revision: 2, sighting: sighting({ timestamp: NOW / 1000 - 600 }) }));
  assert.equal(h.c.sightingReceivedAt(), NOW);
  assert.notEqual(T.sightingStrip(h.c.get(), NOW + 1000, h.c.sightingReceivedAt()), null);
});

test('an alert that is already older than the strip lifetime on first sight never shows a strip', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1, sighting: sighting({ timestamp: NOW / 1000 - 600 }) }) });
  await h.c.connect();
  assert.equal(h.c.sightingReceivedAt(), null);
  assert.equal(T.sightingStrip(h.c.get(), NOW, h.c.sightingReceivedAt()), null);
});

test('a new session gives the same sensor timestamp its own receipt', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1, sighting: sighting() }) });
  await h.c.connect();
  const first = h.c.sightingReceivedAt();
  h.advance(5000);
  h.event(snap({ revision: 2, sessionKey: 'g2', sighting: sighting() }));
  assert.equal(h.c.sightingReceivedAt(), first + 5000);
});

test('a live frame that is already 1 s old on arrival stays visible for the full 3.5 s after arrival', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1, probability: null }) });
  await h.c.connect();
  assert.equal(h.c.probabilityReceivedAt(), null, 'no frame, no receipt');
  h.advance(1000); // Sensor-Zeitstempel (NOW) liegt beim Eingang 1 s zurück
  h.event(snap({ revision: 2, observedAtUnixMs: NOW + 1000 }));
  const arrived = h.c.probabilityReceivedAt();
  assert.equal(arrived, NOW + 1000, 'the lifetime starts at arrival, not at the payload timestamp');
  const mode = (age) => T.heatmapPlan(h.c.get(), { nowMs: arrived + age, gameLive: true, probabilityReceivedAt: h.c.probabilityReceivedAt() }).mode;
  assert.equal(mode(0), 'cells');
  assert.equal(mode(2500), 'cells', 'the sensor timestamp alone would have expired it here');
  assert.equal(mode(3499), 'cells');
  assert.equal(mode(3500), 'hidden');
  assert.equal(T.nextHeatDeadlineMs(h.c.get(), null, arrived + 1000, h.c.probabilityReceivedAt()), 2500, 'the re-render deadline follows the receipt');
});

test('the heatmap view keeps a frame that arrived 1 s after its sensor timestamp up until 3.5 s after arrival', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1, probability: null }) });
  await h.c.connect();
  h.advance(1000);
  h.event(snap({ revision: 2, observedAtUnixMs: NOW + 1000 })); // Frame-Zeitstempel NOW, Eingang NOW + 1000
  const arrived = NOW + 1000;
  const el = () => ({ hidden: true, style: {}, textContent: '' });
  const layer = el();
  let clock = arrived, wake = null, clears = 0;
  const view = T.createHeatmapView({
    layer, canvas: el(), respawn: el(), chip: el(), tag: el(), controller: h.c, now: () => clock, dpr: () => 1,
    getOrigin: () => ({ x: 0, y: 0, scale: 1 }),
    renderer: { paint() {}, clear() { clears++; }, dispose() {} },
    schedule: (fn, ms) => { wake = ms; return 1; }, unschedule() {},
  });
  try {
    view.render();
    assert.equal(layer.hidden, false);
    assert.ok(wake >= 3500 && wake < 3600, `the hide is scheduled 3.5 s after arrival (got ${wake} ms)`);
    for (const age of [2500, 3499]) {
      clock = arrived + age;
      view.render();
      assert.equal(layer.hidden, false, `still visible ${age} ms after arrival`);
    }
    assert.equal(clears, 0);
    clock = arrived + 3500;
    view.render();
    assert.equal(layer.hidden, true);
    assert.equal(clears, 1, 'the canvas is cleared exactly when the frame expires');
  } finally { view.dispose(); }
});

test('only a new frame renews the frame receipt: not an unchanged repeat, a re-render or a cleared session', async () => {
  const h = controllerHarness({ initial: snap({ revision: 1 }) });
  await h.c.connect();
  assert.equal(h.c.probabilityReceivedAt(), NOW);
  h.advance(2000);
  h.event(snap({ revision: 2, observedAtUnixMs: NOW + 2000 })); // dasselbe Frame in einem späteren Snapshot
  assert.equal(h.c.probabilityReceivedAt(), NOW, 'an unchanged repeat does not renew');
  const plan = () => T.heatmapPlan(h.c.get(), { nowMs: NOW + 3500, gameLive: true, probabilityReceivedAt: h.c.probabilityReceivedAt() }).mode;
  assert.equal(plan(), 'hidden', 'repeats and re-renders do not extend the lifetime');
  h.advance(1000);
  h.event(snap({ revision: 3, probability: frame({ timestamp: NOW / 1000 + 1 }) }));
  assert.equal(h.c.probabilityReceivedAt(), NOW + 3000, 'a new timestamp is a new frame');
  h.advance(500);
  h.event(snap({ revision: 4, probability: frame({ timestamp: NOW / 1000 + 1, cells: [] }) }));
  assert.equal(h.c.probabilityReceivedAt(), NOW + 3500, 'the same timestamp with different content is a new frame');
  h.advance(500);
  h.event(snap({ revision: 5, sessionKey: 'g2', probability: frame({ timestamp: NOW / 1000 + 1, cells: [] }) }));
  assert.equal(h.c.probabilityReceivedAt(), NOW + 4000, 'a new session starts its own receipt');
  h.event(snap({ revision: 6, sessionKey: 'g2', probability: null }));
  assert.equal(h.c.probabilityReceivedAt(), null, 'no frame, no receipt');
  h.advance(1000);
  h.event(snap({ revision: 7, sessionKey: 'g2', probability: frame({ timestamp: NOW / 1000 + 1, cells: [] }) }));
  assert.equal(h.c.probabilityReceivedAt(), NOW + 4000, 'an identical copy re-sent after a gap is a repeat and gets no new lifetime');
});

test('a hydrated or command-delivered frame older than 3.5 s gets no receipt; a live event always does', async () => {
  const old = frame({ timestamp: NOW / 1000 - 10 });
  const hydrated = controllerHarness({ initial: snap({ revision: 1, probability: old }) });
  await hydrated.c.connect();
  assert.equal(hydrated.c.probabilityReceivedAt(), null);
  const shown = T.heatmapPlan(hydrated.c.get(), { nowMs: NOW, gameLive: true, probabilityReceivedAt: hydrated.c.probabilityReceivedAt() });
  assert.deepEqual(plain(shown), { mode: 'hidden', reason: 'expired' });
  const command = controllerHarness({ initial: snap({ revision: 1, probability: null }), saveImpl: (config) => snap({ revision: 50, config, probability: old }) });
  await command.c.connect();
  await command.c.setConfig({ lostAfterSeconds: 20 });
  assert.equal(command.c.get().probability.timestamp, old.timestamp);
  assert.equal(command.c.probabilityReceivedAt(), null);
  const live = controllerHarness({ initial: snap({ revision: 1, probability: null }) });
  await live.c.connect();
  live.event(snap({ revision: 2, probability: old }));
  assert.equal(live.c.probabilityReceivedAt(), NOW, 'a live event is received now, whatever its sensor age');
  const recent = controllerHarness({ initial: snap({ revision: 1, probability: frame({ timestamp: NOW / 1000 - 3 }) }) });
  await recent.c.connect();
  assert.equal(recent.c.probabilityReceivedAt(), NOW, 'a hydrated frame still inside the TTL is received now');
});

function speechHarness({ available = true, lang = 'en', throwOnSpeak = false } = {}) {
  const spoken = [];
  class Utterance { constructor(text) { this.text = text; } }
  const synth = { speak(u) { if (throwOnSpeak) throw new Error('no voice'); spoken.push(u); } };
  const speech = T.createSpeech({ synth: available ? synth : undefined, Utterance: available ? Utterance : undefined, getLang: () => lang, now: () => NOW + 1000 });
  return { speech, spoken };
}
const spokenSnap = (extra = {}, sightingExtra = {}) => T.validateSnapshot(snap({ sighting: sighting(sightingExtra), ...extra }));

test('only an "appeared" event speaks, exactly once per session and sensor timestamp', () => {
  const { speech, spoken } = speechHarness();
  assert.equal(speech.consider(spokenSnap(), { source: 'event' }), 'spoken');
  assert.equal(speech.consider(spokenSnap({ revision: 2 }), { source: 'event' }), 'duplicate');
  assert.equal(spoken.length, 1);
  assert.equal(spoken[0].text, 'Enemy jungler spotted, dragon pit.');
  assert.equal(speech.consider(spokenSnap({}, { reason: 'moved', timestamp: NOW / 1000 + 5 }), { source: 'event' }), 'silent');
  assert.equal(speech.consider(spokenSnap({ sessionKey: 'g2' }), { source: 'event' }), 'spoken', 'same timestamp in a new session is a new alert');
  assert.equal(spoken.length, 2);
});

test('hydrated alerts (getter or command response) are remembered but never spoken', () => {
  const { speech, spoken } = speechHarness();
  assert.equal(speech.consider(spokenSnap(), { source: 'snapshot' }), 'hydrated');
  assert.equal(speech.consider(spokenSnap({ revision: 2 }), { source: 'event' }), 'duplicate');
  assert.equal(spoken.length, 0);
});

test('callouts follow the config, the master switch and a 10 s freshness window', () => {
  const off = speechHarness();
  assert.equal(off.speech.consider(spokenSnap({ config: { ...CONFIG, calloutsEnabled: false } }), { source: 'event' }), 'disabled');
  const master = speechHarness();
  assert.equal(master.speech.consider(spokenSnap(), { source: 'event', allowed: false }), 'disabled');
  const tracker = speechHarness();
  assert.equal(tracker.speech.consider(spokenSnap({ config: { ...CONFIG, enabled: false } }), { source: 'event' }), 'disabled');
  const late = speechHarness();
  assert.equal(late.speech.consider(spokenSnap({}, { timestamp: NOW / 1000 - 30 }), { source: 'event' }), 'stale');
  assert.equal(off.spoken.length + master.spoken.length + tracker.spoken.length + late.spoken.length, 0);
});

test('every spoken place exists in all three languages; unsupported locales fall back to English; unknown places stay literal', () => {
  const places = Object.keys(T.SPEECH.locations.en);
  assert.equal(places.length, 61);
  for (const lang of ['es', 'fr']) {
    assert.deepEqual(plain(places.filter((place) => !(place in T.SPEECH.locations[lang]))), [], `${lang} covers every place`);
    assert.equal(Object.keys(T.SPEECH.locations[lang]).length, places.length);
  }
  assert.equal(T.speechText('Dragon Pit', 'es'), 'Jungla enemigo visto en el foso del dragón.');
  assert.equal(T.speechText('Dragon Pit', 'fr'), 'Jungler ennemi repéré, la fosse du dragon.');
  assert.equal(T.speechText('Blue Top Outer Turret', 'fr'), 'Jungler ennemi repéré, la tourelle extérieure de la top lane du côté bleu.');
  assert.equal(T.speechText('Dragon Pit', 'de'), 'Enemy jungler spotted, dragon pit.');
  assert.equal(T.speechText('Dragon Pit', 'ko'), 'Enemy jungler spotted, dragon pit.');
  assert.equal(T.speechText('Somewhere New', 'en'), 'Enemy jungler spotted, Somewhere New.');
});

test('missing speech support is reported, never faked as a successful callout', () => {
  const { speech } = speechHarness({ available: false });
  assert.equal(speech.getState().status, 'unavailable');
  assert.equal(speech.consider(spokenSnap(), { source: 'event' }), 'unavailable');
  const broken = speechHarness({ throwOnSpeak: true });
  assert.equal(broken.speech.consider(spokenSnap(), { source: 'event' }), 'error');
  assert.equal(broken.speech.getState().status, 'error');
  assert.match(broken.speech.getState().error, /no voice/);
});

test('a detected minimap frame is validated and merged without losing other layouts or unrelated anchors', () => {
  assert.equal(T.validateProposal({ layoutKey: 'k', rect: { x: 0, y: 0, width: 10, height: 10 }, confidence: 0.5 }), null);
  assert.equal(T.validateProposal({ layoutKey: '', rect: { x: 0, y: 0, width: 300, height: 300 }, confidence: 0.5 }), null);
  const proposal = T.validateProposal({ layoutKey: 'A', rect: { x: 1500, y: 700, width: 380, height: 380 }, confidence: 0.9 });
  const anchors = { 'inhib:T1:C': { x: 0.1, y: 0.2 } };
  const same = T.mergeCalibration({ A: { rect: { x: 1502, y: 699, width: 381, height: 380 }, anchors }, B: { rect: { x: 1, y: 2, width: 300, height: 300 }, anchors: {} } }, proposal);
  assert.deepEqual(plain(same.A), { rect: { x: 1500, y: 700, width: 380, height: 380 }, anchors }, 'near-identical frame keeps its anchors');
  assert.deepEqual(plain(same.B), { rect: { x: 1, y: 2, width: 300, height: 300 }, anchors: {} });
  const moved = T.mergeCalibration({ A: { rect: { x: 1000, y: 300, width: 380, height: 380 }, anchors } }, proposal);
  assert.deepEqual(plain(moved.A.anchors), {}, 'a different frame invalidates frame-relative anchors');
  assert.deepEqual(plain(T.mergeCalibration(null, proposal)), { A: { rect: { x: 1500, y: 700, width: 380, height: 380 }, anchors: {} } });
});

function settingsHarness({ detectImpl } = {}) {
  const ids = ['jungle-enabled', 'jungle-heatmap', 'jungle-callouts', 'jungle-lost-after', 'jungle-lost-after-val',
    'jungle-status', 'jungle-callouts-status', 'jungle-open-minimap', 'jungle-detect', 'jungle-calibration-status',
    'jungle-proposal', 'jungle-proposal-text', 'jungle-confirm', 'jungle-discard'];
  const dom = new JSDOM(ids.map(id => `<${id.includes('enabled') || id.includes('heatmap') || id.includes('callouts') || id === 'jungle-lost-after' ? 'input' : 'button'} id="${id}"></${id.includes('enabled') || id.includes('heatmap') || id.includes('callouts') || id === 'jungle-lost-after' ? 'input' : 'button'}>`).join(''));
  const h = controllerHarness(), writes = [];
  let context = { layoutKey: 'A', clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, liveSessionKey: 'g1', gameId: 123 };
  const proposal = { layoutKey: 'A', rect: { x: 1520, y: 680, width: 380, height: 380 }, confidence: 0.9 };
  let visible = true;
  const view = T.bindSettings(dom.window.document, { controller: h.c, getInGame: () => true, getCalibrationContext: () => context,
    isVisible: () => visible,
    detect: detectImpl || (async () => proposal), storage: { read: () => ({}), write: value => writes.push(plain(value)), flush: async () => {} } });
  return { ...h, dom, view, writes, proposal, setContext(value) { context = value; }, setVisible(value) { visible = value; },
    async click(id) { dom.window.document.getElementById(id).click(); await new Promise(resolve => setImmediate(resolve)); },
    close() { view.dispose(); h.c.dispose(); dom.window.close(); } };
}

test('detection never saves until explicit confirmation and a changed session cannot save the proposal', async () => {
  const h = settingsHarness();
  try {
    await h.c.connect();
    await h.click('jungle-detect');
    assert.equal(h.writes.length, 0);
    assert.equal(h.dom.window.document.getElementById('jungle-proposal').hidden, false);
    h.event(snap({ revision: 2, sessionKey: 'g2' }));
    await h.click('jungle-confirm');
    assert.deepEqual(h.writes, []);
    assert.equal(h.dom.window.document.getElementById('jungle-proposal').hidden, true);
  } finally { h.close(); }
});

test('a HUD layout change during detection discards its result and a valid confirmation saves that layout', async () => {
  let resolveDetection;
  const h = settingsHarness({ detectImpl: () => new Promise(resolve => { resolveDetection = resolve; }) });
  try {
    await h.c.connect();
    await h.click('jungle-detect');
    h.setContext({ layoutKey: 'B', clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, liveSessionKey: 'g1', gameId: 123 });
    resolveDetection(h.proposal);
    await new Promise(resolve => setImmediate(resolve));
    await h.click('jungle-confirm');
    assert.deepEqual(h.writes, []);
    assert.equal(h.dom.window.document.getElementById('jungle-proposal').hidden, true);
  } finally { h.close(); }
  const valid = settingsHarness();
  try {
    await valid.c.connect(); await valid.click('jungle-detect'); await valid.click('jungle-confirm');
    assert.deepEqual(valid.writes, [{ A: { rect: valid.proposal.rect, anchors: {} } }]);
  } finally { valid.close(); }
});

test('hidden settings skip DOM work; becoming visible catches up with exactly one render (M4)', async () => {
  const h = settingsHarness();
  try {
    await h.c.connect();
    const doc = h.dom.window.document, status = doc.getElementById('jungle-status');
    const mutations = [];
    const observer = new h.dom.window.MutationObserver((records) => mutations.push(...records));
    observer.observe(doc.body, { subtree: true, childList: true, characterData: true, attributes: true });
    h.setVisible(false);
    status.textContent = 'stale';
    await Promise.resolve();
    mutations.length = 0;
    h.event(snap({ revision: 2, status: 'waiting_game', sessionKey: null }));
    h.view.render();
    await Promise.resolve();
    assert.equal(mutations.length, 0, 'no DOM mutation while hidden');
    assert.equal(status.textContent, 'stale');
    h.setVisible(true);
    h.view.render();
    await Promise.resolve();
    assert.equal(status.textContent, 'jungle.status.waiting_game');
    observer.disconnect();
  } finally { h.close(); }
});

test('a hidden context change A -> B -> A cannot make an invalid calibration proposal confirmable again (M4)', async () => {
  const h = settingsHarness();
  try {
    await h.c.connect();
    await h.click('jungle-detect');
    const doc = h.dom.window.document;
    assert.equal(doc.getElementById('jungle-proposal').hidden, false);
    assert.equal(doc.getElementById('jungle-confirm').disabled, false);
    h.setVisible(false);
    h.setContext({ layoutKey: 'B', clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, liveSessionKey: 'g1', gameId: 123 });
    h.view.render();
    h.setContext({ layoutKey: 'A', clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, liveSessionKey: 'g1', gameId: 123 });
    h.view.render();
    h.setVisible(true);
    h.view.render();
    assert.equal(doc.getElementById('jungle-proposal').hidden, true, 'the stale proposal is gone');
    assert.equal(doc.getElementById('jungle-confirm').disabled, true);
    await h.click('jungle-confirm');
    assert.deepEqual(h.writes, [], 'nothing is saved from an invalidated proposal');
    assert.equal(doc.getElementById('jungle-calibration-status').textContent, 'jungle.detect.stale');
  } finally { h.close(); }
});

function statusCardHarness() {
  const dom = new JSDOM('<section id="jungle-live-card"><span id="jungle-live-chip"></span><div id="jungle-live-body"></div></section>');
  const h = controllerHarness();
  let visible = false;
  const intervals = new Set();
  const view = T.bindStatusCard(dom.window.document, { controller: h.c, now: () => NOW, isVisible: () => visible,
    every: (fn) => { const id = intervals.size + 1; intervals.add(id); return id; }, stop: (id) => intervals.delete(id),
    schedule: () => 1, unschedule() {} });
  const body = dom.window.document.getElementById('jungle-live-body');
  let rebuilds = 0;
  const replace = body.replaceChildren.bind(body);
  body.replaceChildren = (...nodes) => { rebuilds++; replace(...nodes); };
  return { ...h, dom, view, body, intervals, rebuilds: () => rebuilds, setVisible(value) { visible = value; },
    close() { view.dispose(); h.c.dispose(); dom.window.close(); } };
}

test('the hidden status card builds no DOM and runs no timer; becoming visible renders exactly once (M4)', async () => {
  const h = statusCardHarness();
  try {
    await h.c.connect();
    h.view.render();
    h.event(snap({ revision: 2 }));
    h.view.render();
    assert.equal(h.rebuilds(), 0, 'no DOM rebuild while hidden');
    assert.equal(h.intervals.size, 0, 'no one-second timer while hidden');
    h.setVisible(true);
    h.view.render();
    assert.equal(h.rebuilds(), 1, 'one catch-up render');
    assert.ok(h.body.childNodes.length > 0);
  } finally { h.close(); }
});

test('the overlay explains missing calibration instead of presenting a fake jungler state', async () => {
  const dom = new JSDOM('<div id="jungler"></div>');
  const h = controllerHarness({ initial: snap({ status: 'needs_calibration', reason: 'No saved frame for this HUD', geometry: null, probability: null }) });
  let view;
  try {
    await h.c.connect();
    const node = dom.window.document.getElementById('jungler');
    view = T.createPanelView({ node, doc: dom.window.document, controller: h.c, now: () => NOW,
      schedule: () => 1, unschedule() {} });
    view.render();
    assert.equal(node.hidden, false);
    assert.match(node.textContent, /No saved frame for this HUD/);
    assert.equal(node.querySelector('.ov-jungler__chip'), null);
  } finally { view?.dispose(); h.c.dispose(); dom.window.close(); }
});

test('display model separates waiting, stale, unavailable and tracking truthfully', async () => {
  const model = (s, live = true, error = null) => T.describeTracker(s && T.validateSnapshot(s), error, NOW, live);
  assert.equal(model(null).state, 'loading');
  assert.equal(model(null, false, 'boom').state, 'unavailable');
  assert.equal(model(snap({ status: 'disabled', sessionKey: null })).state, 'disabled');
  assert.equal(model(snap({ status: 'waiting_game', sessionKey: null })).state, 'waiting_game');
  assert.equal(model(snap(), false).state, 'stale');
  const tracking = T.describeTracker(T.validateSnapshot(snap({ sighting: sighting() })), null, NOW, true, NOW, NOW);
  assert.equal(tracking.state, 'tracking');
  assert.equal(tracking.jungler.status.kind, 'unseen');
  assert.equal(tracking.heatmapActive, true);
  assert.equal(T.describeTracker(T.validateSnapshot(snap({ sighting: sighting() })), null, NOW, true, NOW).heatmapActive, false, 'no frame receipt, no estimate note');
  assert.equal(tracking.strip.location, 'Dragon Pit');
  assert.equal(model(snap({ sighting: sighting() })).strip, null, 'no receipt, no strip');
});
