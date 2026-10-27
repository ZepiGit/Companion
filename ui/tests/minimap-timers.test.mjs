import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

// Read the required sources directly: a missing file fails the test loudly.
const read = name => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
const geometrySource = read('minimap-geometry.js');
const source = read('minimap-timers.js');
function setup() {
  let time = 0;
  const context = vm.createContext({ window: {}, performance: { now: () => time }, Date });
  vm.runInContext(geometrySource, context);
  vm.runInContext(source, context);
  return { api: context.window.MinimapTimers, geometry: context.window.MinimapGeometry,
    advance(ms) { time += ms; }, now: () => time, wallNow: () => 100000 + time };
}
function live(extra = {}) {
  return { inGame: true, gameId: 42, sessionKey: 'lcd:42:1', gameTime: 600, gameMode: 'KIWI', mapId: 12, mapNumber: 12, queueId: 3270,
    mapTerrain: 'Default', gamePatch: '16.20', observedAtUnixMs: 100000, players: [], events: [],
    hud: { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 }, flipMinimap: false, gameForeground: true,
      minimapScaleMilli: 1470, globalScaleMilli: 550 }, ...extra };
}
const sr = (extra = {}) => live({ mapId: 11, mapNumber: 11, gameMode: 'CLASSIC', queueId: 420, ...extra });
const plain = x => JSON.parse(JSON.stringify(x));
const inhibEvent = { id: 3, name: 'InhibKilled', time: 540, inhib: 'Barracks_T1_C1', killerTeam: 'CHAOS', inhibTeam: 'ORDER', inhibLane: 'mid' };

test('minimap timers expose exactly the post-cutover API', () => {
  const s = setup();
  assert.deepEqual(Object.keys(s.api).sort(), ['clockText', 'create', 'createView', 'targets', 'timerRowsData', 'ttlMs']);
});

test('inhibitors leave the legacy timeline and the legacy minimap frame (owned by InhibitorTimers now)', () => {
  const s = setup(), c = s.api.create(s);
  const p = live({ events: [inhibEvent] });
  assert.deepEqual(plain(s.api.timerRowsData(p)), [], 'no raw Barracks parser and no +300 here');
  c.observe(p);
  assert.deepEqual(plain(c.frame({ enabled: true, holdVisible: true, visible: true, calibrations: {} }).markers), []);
  const rift = sr({ events: [inhibEvent] });
  assert.deepEqual(plain(s.api.timerRowsData(rift)), []);
});

test('heal relics are calibration targets only: no manual start and no marker', () => {
  const s = setup(), c = s.api.create(s); c.observe(live());
  const heals = s.api.targets(live()).filter(t => t.kind === 'heal');
  assert.deepEqual(plain(heals.map(t => t.id)), ['heal:1', 'heal:2', 'heal:3', 'heal:4']);
  assert.ok(heals.every(t => !t.manual));
  assert.equal(c.start('heal:1', 90, {}), false);
  assert.deepEqual(plain(c.frame({ enabled: true, holdVisible: true, visible: true, calibrations: {} }).markers), []);
});

test('new inhibitor/heal targets require raw numeric mapNumber equal to mapId', () => {
  const s = setup();
  for (const mapNumber of [undefined, null, '12', 11]) {
    assert.deepEqual(plain(s.api.targets(live({ mapNumber }))), [], String(mapNumber));
  }
  const rift = s.api.targets(sr());
  assert.equal(rift.filter(t => t.kind === 'inhibitor').length, 6);
  for (const mapNumber of [undefined, null, '11', 12]) {
    const targets = s.api.targets(sr({ mapNumber }));
    assert.equal(targets.filter(t => t.kind === 'inhibitor').length, 0, String(mapNumber));
    assert.ok(targets.some(t => t.id === 'jungle:OrderBlueBuff1'), 'manual camps stay available');
  }
});

test('stale evidence, master, hold and unknown geometry all fail closed', () => {
  const s = setup(), c = s.api.create(s), p = sr();
  const key = s.geometry.layoutKey(p), calibrations = { [key]: { rect: { x: 1900, y: 900, width: 500, height: 500 }, anchors: {} } };
  c.observe(p); assert.equal(c.start('jungle:OrderBlueBuff1', 300, calibrations), true);
  const opts = { enabled: true, holdVisible: true, visible: true, calibrations };
  assert.equal(c.frame(opts).markers.length, 1);
  for (const off of [{ enabled: false }, { holdVisible: false }, { visible: false }]) {
    assert.equal(c.frame({ ...opts, ...off }).markers.length, 0);
  }
  s.advance(1201); assert.equal(c.frame(opts).markers.length, 0);
  c.observe(sr({ observedAtUnixMs: 101201, hud: null })); assert.equal(c.frame(opts).markers.length, 0);
});

test('a calibration never leaks across HUD scale, client size or minimap side', () => {
  const s = setup(), p = sr(), key = s.geometry.layoutKey(p);
  const saved = { [key]: { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: {} } };
  assert.equal(s.geometry.resolveGeometry(p, saved, { dpi: 1 }).physical.x, 100);
  for (const hud of [{ ...p.hud, flipMinimap: true }, { ...p.hud, minimapScaleMilli: 1000 },
    { ...p.hud, gameClientRectPx: { ...p.hud.gameClientRectPx, width: 1920 } }]) {
    assert.notEqual(s.geometry.layoutKey(sr({ hud })), key);
    assert.notEqual(s.geometry.resolveGeometry(sr({ hud }), saved, { dpi: 1 })?.source, 'user');
  }
});

test('the Map11 formula never unlocks legacy objectives or manual camps without a confirmed reference', () => {
  const s = setup(), c = s.api.create(s);
  const p = sr({ events: [{ name: 'BaronKill', time: 500 }], timerHistoryComplete: true });
  assert.equal(s.geometry.resolveGeometry(p, {}, { dpi: 1 }).source, 'formula');
  c.observe(p);
  assert.equal(c.start('jungle:OrderBlueBuff1', 300, {}), false);
  assert.deepEqual(plain(c.frame({ enabled: true, holdVisible: true, visible: true, calibrations: {} }).markers), []);
});

test('future, invalid and unknown events create no automatic timer', () => {
  const s = setup();
  const rows = s.api.timerRowsData(sr({ events: [
    { name: 'BaronKill', time: 601 },
    { name: 'DragonKill', time: NaN, dragon: 'Fire' },
    { name: 'InhibKilled', time: 550, inhib: 'not-an-inhibitor' },
    { name: 'JungleKill', time: 550, camp: 'red' },
  ] }));
  assert.deepEqual(plain(rows), []);
});

test('SR jungle needs explicit calibration and a user-supplied duration', () => {
  const s = setup(), c = s.api.create(s), p = sr();
  c.observe(p); assert.equal(c.start('jungle:OrderBlueBuff1', 300, {}), false);
  const key = s.geometry.layoutKey(p), saved = { [key]: { rect: { x: 1900, y: 900, width: 500, height: 500 }, anchors: {} } };
  assert.equal(c.start('jungle:OrderBlueBuff1', null, saved), false);
  assert.equal(c.start('jungle:OrderBlueBuff1', 300, saved), true);
  const frame = c.frame({ enabled: true, holdVisible: true, visible: true, calibrations: saved });
  assert.equal(frame.markers[0].source, 'manual');
  assert.equal(frame.markers[0].text, 'M 5:00');
  assert.equal(frame.markers[0].remainingSeconds, 300);
  assert.ok(frame.markers[0].xPx > 2000 && frame.markers[0].xPx < 2100);
  assert.ok(frame.markers[0].yPx > 1100 && frame.markers[0].yPx < 1200);
  c.observe(sr({ gameId: 43, sessionKey: 'lcd:43:2' }));
  assert.equal(c.frame({ enabled: true, calibrations: saved }).markers.length, 0, 'session change resets manual camps');
});

test('Minimap dragon changes to Elder only with complete unambiguous soul history', () => {
  const s = setup(), c = s.api.create(s);
  const events = [50, 100, 150, 400].map(time => ({ name: 'DragonKill', time, dragon: 'Fire', killerTeam: 'ORDER' }));
  const p = sr({ timerHistoryComplete: true, events });
  const key = s.geometry.layoutKey(p), calibrations = { [key]: { rect: { x: 1900, y: 900, width: 500, height: 500 }, anchors: {} } };
  c.observe(p);
  const opts = { enabled: true, calibrations };
  assert.equal(c.frame(opts).markers[0].remainingSeconds, 160);
  for (const changed of [{ timerHistoryComplete: false }, { queueId: 480 }, { queueId: 99999 },
    { events: events.map((e, i) => i === 0 ? { ...e, killerTeam: null } : e) },
    { events: events.map(e => ({ ...e, id: 0 })) }]) {
    c.observe({ ...p, ...changed }); assert.equal(c.frame(opts).markers.length, 0);
  }
  const terrain = { ...p, mapTerrain: 'unverified-terrain' };
  c.observe(terrain);
  assert.equal(c.frame({ ...opts, calibrations: { [s.geometry.layoutKey(terrain)]: calibrations[key] } }).markers.length, 0);
  assert.equal(s.api.timerRowsData(p)[0].rem, 100); // The existing timeline stays compatible.
});

// Real view in JSDOM. The calibration tool follows isCalibrationEnabled, while the numbers
// and the native frame still follow only isEnabled. Heal targets offer no start action.
function view({ timersOn = false, moving = true, p = live() } = {}) {
  const dom = new JSDOM('<!doctype html><body><div id="layer"></div><section id="tool"></section></body>', { runScripts: 'outside-only', pretendToBeVisual: true });
  const w = dom.window, frames = [], values = new Map();
  w.performance.now = () => 0; w.Date.now = () => 100000;
  w.LolData = { readJSON: (key, fallback) => (values.has(key) ? JSON.parse(values.get(key)) : fallback) };
  w.AppStorage = { getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, String(value)) };
  w.I18N = { t: key => key };
  w.eval(read('dom.js')); w.eval(geometrySource); w.eval(source);
  const controller = w.MinimapTimers.create({ now: () => 0, wallNow: () => 100000 });
  controller.observe(p);
  const v = w.MinimapTimers.createView({ controller, layer: w.document.getElementById('layer'), tool: w.document.getElementById('tool'),
    getLive: () => p, getOrigin: () => ({ x: 0, y: 0, scale: 1 }), isMoving: () => moving,
    isEnabled: () => timersOn, isCalibrationEnabled: () => true, holdVisible: () => true, finish() {}, onFrame: frame => frames.push(frame) });
  v.render();
  return { w, doc: w.document, frames, values, close: () => w.close() };
}

test('calibration tool is available without the timers opt-in while numbers stay off', () => {
  const h = view({ timersOn: false });
  try {
    assert.equal(h.doc.getElementById('tool').hidden, false, 'tool visible in move mode via isCalibrationEnabled');
    assert.equal(h.doc.getElementById('minimap-calibration').hidden, false, 'measured Map12 frame is shown for calibration');
    assert.ok(h.doc.querySelector('.minimap-target[data-target="heal:1"]'), 'heal point stays calibratable');
    assert.equal(h.frames.at(-1).markers.length, 0);
    const start = h.doc.getElementById('minimap-start'), duration = h.doc.getElementById('minimap-duration');
    assert.equal(start.disabled, true); assert.equal(start.hidden, true);
    assert.equal(duration.disabled, true); assert.equal(duration.hidden, true);
    h.doc.querySelector('.minimap-target[data-target="heal:1"]').click();
    assert.equal(h.doc.getElementById('minimap-target').value, 'heal:1');
    assert.equal(h.doc.getElementById('layer').childElementCount, 0, 'clicking a relic marker never starts a timer');
  } finally { h.close(); }
  const off = view({ timersOn: true, moving: false });
  try { assert.equal(off.doc.getElementById('tool').hidden, true, 'outside move mode the tool stays hidden'); } finally { off.close(); }
});

test('manual SR camps keep start, duration field and M label in the real view', () => {
  const p = sr();
  const h = view({ timersOn: true, p });
  try {
    const select = h.doc.getElementById('minimap-target');
    assert.equal(select.value.startsWith('jungle:'), true);
    assert.equal(h.doc.getElementById('minimap-start').hidden, false);
    assert.equal(h.doc.getElementById('minimap-duration').hidden, false);
  } finally { h.close(); }
});
