import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';

// Always load the source, with no fallback: if the module is missing, the test must fail loudly.
const source = readFileSync(new URL('../minimap-geometry.js', import.meta.url), 'utf8');
function load() {
  const context = vm.createContext({ window: {} });
  vm.runInContext(source, context);
  return context.window.MinimapGeometry;
}
const G = load();
// Copy cross-realm objects into plain objects of the test realm before deepEqual.
const plain = x => JSON.parse(JSON.stringify(x));
const near = (actual, expected, label = '') => {
  assert.ok(Number.isFinite(actual) && Math.abs(actual - expected) <= 1e-9, `${label} ${actual} != ${expected}`);
};
const rectIs = (r, [x, y, w, h], label = '') => {
  near(r.x, x, `${label} x`); near(r.y, y, `${label} y`); near(r.width, w, `${label} width`); near(r.height, h, `${label} height`);
};
function deepFreeze(v) {
  if (v && typeof v === 'object' && !Object.isFrozen(v)) { Object.freeze(v); Object.values(v).forEach(deepFreeze); }
  return v;
}
function isDeepFrozen(v) {
  return !v || typeof v !== 'object' || (Object.isFrozen(v) && Object.values(v).every(isDeepFrozen));
}
const client1080 = { x: 0, y: 0, width: 1920, height: 1080 };
const rf = (clientRect, minimapScale, flip, dpi = 1) => G.minimapRect({ clientRect, minimapScale, flip, dpi });
function live(extra = {}, hud = {}) {
  return { mapId: 11, mapTerrain: 'Default',
    hud: { gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 }, gameForeground: true, flipMinimap: false,
      minimapScaleMilli: 1000, globalScaleMilli: 550, ...hud }, ...extra };
}
function live12(hud = {}, extra = {}) {
  return live({ mapId: 12, ...extra }, { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 },
    minimapScaleMilli: 1470, globalScaleMilli: 550, ...hud });
}
const MEASURED_KEY = '12:Default:2560:1440:1470:550:0';

test('1 surface: all functions and four deep-frozen tables, module is a frozen classic script', () => {
  for (const name of ['minimapRect', 'projectAnchor280', 'projectWorld', 'layoutKey', 'validReference', 'resolveGeometry']) {
    assert.equal(typeof G[name], 'function', name);
  }
  for (const name of ['INHIBITOR_ANCHORS_280', 'MAP12_MEASURED_PROFILE', 'OPGG_ARAM_HEAL_ANCHORS_280', 'WORLD_SIZE_BY_MAP']) {
    assert.ok(G[name] && typeof G[name] === 'object', name);
    assert.ok(isDeepFrozen(G[name]), `${name} deep frozen`);
  }
  assert.ok(Object.isFrozen(G));
  assert.deepEqual(Object.keys(G).sort(), ['INHIBITOR_ANCHORS_280', 'MAP12_MEASURED_PROFILE', 'OPGG_ARAM_HEAL_ANCHORS_280',
    'WORLD_SIZE_BY_MAP', 'layoutKey', 'minimapRect', 'projectAnchor280', 'projectWorld', 'resolveGeometry', 'validReference']);
});

test('1 purity: frozen inputs are accepted, results are fresh objects detached from the tables', () => {
  const l = deepFreeze(live12());
  const cal = deepFreeze({ [MEASURED_KEY]: { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { 'heal:1': { x: 0.25, y: 0.75 } } } });
  assert.doesNotThrow(() => {
    G.minimapRect(deepFreeze({ clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, minimapScale: 1, flip: false, dpi: 1 }));
    G.projectAnchor280(deepFreeze({ x: 0, y: 0, width: 280, height: 280 }), deepFreeze({ left: 1, top: 1, width: 24 }));
    G.projectWorld(deepFreeze({ x: 0, y: 0, width: 280, height: 280 }), deepFreeze({ x: 1, z: 1 }), 11);
    G.layoutKey(l); G.validReference(cal[MEASURED_KEY], l); G.resolveGeometry(l, cal, deepFreeze({ dpi: 1 }));
  });
  // Mutating the returned value must affect neither the tables nor later calls.
  const a = G.resolveGeometry(live12(), {}, { dpi: 1 });
  a.physical.x = -1; a.css.width = -1; a.anchors['heal:1'].x = 99; delete a.anchors['inhib:T1:C'];
  const b = G.resolveGeometry(live12(), {}, { dpi: 1 });
  rectIs(b.physical, [2164, 1042, 381, 383]);
  near(b.anchors['heal:1'].x, 142 / 381);
  assert.ok(b.anchors['inhib:T1:C']);
  near(G.MAP12_MEASURED_PROFILE.anchors['heal:1'].x, 142 / 381);
  assert.notEqual(a.physical, G.MAP12_MEASURED_PROFILE.rect);
  const p = G.projectAnchor280({ x: 0, y: 0, width: 280, height: 280 }, G.INHIBITOR_ANCHORS_280['ORDER:top']);
  p.left = 999;
  assert.equal(G.INHIBITOR_ANCHORS_280['ORDER:top'].left, 21);
});

test('2 formula: right/left docking for M0, M1, M3 without rounding', () => {
  const cases = [[1, false, [1640, 800, 280, 280]], [1, true, [0, 800, 280, 280]],
    [0, false, [1710, 870, 210, 210]], [0, true, [0, 870, 210, 210]],
    [3, false, [1500, 660, 420, 420]], [3, true, [0, 660, 420, 420]]];
  for (const [m, flip, want] of cases) {
    const r = rf(client1080, m, flip);
    assert.ok(r, `M${m} flip ${flip}`);
    rectIs(r.physical, want, `physical M${m}${flip}`);
    rectIs(r.css, want, `css M${m}${flip}`);
  }
});

test('3 dpi: physical stays identical, css divides exactly once, client origin is not added', () => {
  const base = rf(client1080, 1, false);
  for (const [dpi, want] of [[1.25, [1312, 640, 224, 224]],
    [1.5, [1093.3333333333333, 533.3333333333334, 186.66666666666666, 186.66666666666666]], [2, [820, 400, 140, 140]]]) {
    const r = rf(client1080, 1, false, dpi);
    rectIs(r.physical, [1640, 800, 280, 280], `physical dpi${dpi}`);
    rectIs(r.css, want, `css dpi${dpi}`);
    assert.deepEqual(plain(r.physical), plain(base.physical));
  }
  rectIs(rf(client1080, 1, true, 2).css, [0, 400, 140, 140]);
  const moved = rf({ x: -1920, y: 100, width: 1920, height: 1080 }, 1, false, 2);
  rectIs(moved.physical, [1640, 800, 280, 280]);
  rectIs(moved.css, [820, 400, 140, 140]);
});

test('4 inhibitor anchors: raw values preserved, six exact boxes, left+12 centre, top edge', () => {
  const raw = { 'ORDER:top': [21, 202], 'ORDER:mid': [56, 207], 'ORDER:bot': [61, 240],
    'CHAOS:top': [196, 26], 'CHAOS:mid': [202, 61], 'CHAOS:bot': [236, 66] };
  assert.deepEqual(Object.keys(G.INHIBITOR_ANCHORS_280), Object.keys(raw));
  for (const [k, [left, top]] of Object.entries(raw)) assert.deepEqual(plain(G.INHIBITOR_ANCHORS_280[k]), { left, top, width: 24 });
  const rect = { x: 1640, y: 800, width: 280, height: 280 };
  const want = [[1661, 1002, 24, 1673], [1696, 1007, 24, 1708], [1701, 1040, 24, 1713],
    [1836, 826, 24, 1848], [1842, 861, 24, 1854], [1876, 866, 24, 1888]];
  Object.keys(raw).forEach((k, i) => {
    const p = G.projectAnchor280(rect, G.INHIBITOR_ANCHORS_280[k]);
    assert.deepEqual(Object.keys(p).sort(), ['centerX', 'left', 'top', 'width']);
    [p.left, p.top, p.width, p.centerX].forEach((v, j) => near(v, want[i][j], `${k}[${j}]`));
  });
  const box = (r, k) => { const p = G.projectAnchor280(r, G.INHIBITOR_ANCHORS_280[k]); return [p.left, p.top, p.width, p.centerX]; };
  const check = (got, want2) => want2.forEach((v, i) => near(got[i], v, `box[${i}]`));
  check(box({ x: 0, y: 800, width: 280, height: 280 }, 'ORDER:top'), [21, 1002, 24, 33]);
  check(box({ x: 1500, y: 660, width: 420, height: 420 }, 'ORDER:top'), [1531.5, 963, 36, 1549.5]);
  check(box({ x: 1000, y: 440, width: 280, height: 280 }, 'ORDER:top'), [1021, 642, 24, 1033]);
  check(box({ x: 10, y: 20, width: 280, height: 560 }, 'ORDER:top'), [31, 424, 24, 43]);
});

test('5 world projection: map 11 only, 14850 surface, no mirror, no clamping', () => {
  const rect = { x: 1640, y: 800, width: 280, height: 280 };
  const pt = (x, z, id = 11, r = rect) => G.projectWorld(r, { x, z }, id);
  assert.deepEqual(plain(G.WORLD_SIZE_BY_MAP), { 11: { x: 14850, z: 14850 } });
  assert.equal(Object.prototype.hasOwnProperty.call(G.WORLD_SIZE_BY_MAP, 12), false);
  for (const [got, want] of [[pt(0, 0), [1640, 1080]], [pt(14850, 14850), [1920, 800]], [pt(7425, 7425), [1780, 940]],
    [pt(3821.488525, 7901.054199), [1640 + 3821.488525 * 280 / 14850, 1080 - 7901.054199 * 280 / 14850]],
    [pt(0, 0, 11, { x: 0, y: 800, width: 280, height: 280 }), [0, 1080]]]) {
    near(got.x, want[0]); near(got.y, want[1]);
  }
  for (const id of [12, 14, 0, 1, '11', '12', null, NaN, 11.5]) assert.equal(pt(100, 100, id), null, String(id));
  assert.equal(G.projectWorld(rect, { x: 1, z: 1 }), null);
});

test('6 layout key: exact format, independent of client origin and dpi, sensitive to everything else', () => {
  assert.equal(G.layoutKey(live12()), MEASURED_KEY);
  const moved = live12({ gameClientRectPx: { x: -1920, y: 77, width: 2560, height: 1440 } });
  assert.equal(G.layoutKey(moved), MEASURED_KEY);
  assert.equal(G.layoutKey(live()), '11:Default:1920:1080:1000:550:0');
  const changed = [live12({}, { mapId: 11 }), live12({}, { mapTerrain: 'Other' }),
    live12({ gameClientRectPx: { x: 0, y: 0, width: 2561, height: 1440 } }), live12({ gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1441 } }),
    live12({ minimapScaleMilli: 1471 }), live12({ globalScaleMilli: 551 }), live12({ flipMinimap: true })];
  for (const l of changed) { const k = G.layoutKey(l); assert.ok(k); assert.notEqual(k, MEASURED_KEY); }
  assert.equal(new Set(changed.map(G.layoutKey)).size, changed.length);
  for (const bad of [null, undefined, {}, [], live12({}, { hud: null }), live12({ globalScaleMilli: null }), live12({ minimapScaleMilli: null }),
    live12({ minimapScaleMilli: 0 }), live12({ globalScaleMilli: 0 }), live12({ minimapScaleMilli: 1470.5 }), live12({ flipMinimap: null }),
    live12({ flipMinimap: 0 }), live12({ gameClientRectPx: { x: 0, y: 0, width: 639, height: 1440 } }),
    live12({ gameClientRectPx: { x: 0, y: 0, width: 2560, height: 479 } }), live12({ gameClientRectPx: { x: NaN, y: 0, width: 2560, height: 1440 } }),
    live12({ gameClientRectPx: null }), live12({}, { mapTerrain: null }), live12({}, { mapId: 14 }), live12({}, { mapId: '12' })]) {
    assert.equal(G.layoutKey(bad), null);
  }
});

test('7 measured profile: exact non-square rect, six anchors with fractional heal2, dpi applied once', () => {
  const g = G.resolveGeometry(live12(), {}, { dpi: 1 });
  assert.equal(g.source, 'measured');
  assert.equal(g.key, MEASURED_KEY);
  rectIs(g.physical, [2164, 1042, 381, 383]);
  rectIs(g.css, [2164, 1042, 381, 383]);
  assert.deepEqual(Object.keys(g.anchors).sort(), ['heal:1', 'heal:2', 'heal:3', 'heal:4', 'inhib:T1:C', 'inhib:T2:C']);
  const norm = { 'heal:1': [142, 262], 'heal:2': [175, 225.5], 'heal:3': [224, 177], 'heal:4': [262, 145],
    'inhib:T1:C': [92, 284], 'inhib:T2:C': [286, 96] };
  for (const [id, [a, b]] of Object.entries(norm)) { near(g.anchors[id].x, a / 381, id); near(g.anchors[id].y, b / 383, id); }
  const point = (r, id) => ({ x: r.x + g.anchors[id].x * r.width, y: r.y + g.anchors[id].y * r.height });
  for (const [id, [x, y]] of Object.entries({ 'heal:1': [2306, 1304], 'heal:2': [2339, 1267.5], 'heal:3': [2388, 1219],
    'heal:4': [2426, 1187], 'inhib:T1:C': [2256, 1326], 'inhib:T2:C': [2450, 1138] })) {
    const p = point(g.physical, id); near(p.x, x, id); near(p.y, y, id);
  }
  const g2 = G.resolveGeometry(live12(), {}, { dpi: 2 });
  rectIs(g2.physical, [2164, 1042, 381, 383]);
  rectIs(g2.css, [1082, 521, 190.5, 191.5]);
  const h2 = point(g2.css, 'heal:2'); near(h2.x, 1169.5); near(h2.y, 633.75);
  assert.deepEqual(plain(G.MAP12_MEASURED_PROFILE).key, MEASURED_KEY);
  assert.deepEqual(plain(G.MAP12_MEASURED_PROFILE).rect, { x: 2164, y: 1042, width: 381, height: 383 });
  // Raw heal reference kept separate: only left and bottom, no invented fields.
  assert.deepEqual(plain(G.OPGG_ARAM_HEAL_ANCHORS_280), { 'blue:front': { left: 118, bottom: 97 }, 'blue:back': { left: 96, bottom: 72 },
    'red:front': { left: 152, bottom: 129 }, 'red:back': { left: 177, bottom: 151 } });
  for (const v of Object.values(G.OPGG_ARAM_HEAL_ANCHORS_280)) assert.deepEqual(Object.keys(v).sort(), ['bottom', 'left']);
  // No profile transfer to other contexts.
  for (const other of [live12({ flipMinimap: true }), live12({ minimapScaleMilli: 1000 }), live12({ globalScaleMilli: 700 }),
    live12({ gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 } }), live12({}, { mapTerrain: 'Other' })]) {
    assert.equal(G.resolveGeometry(other, {}, { dpi: 1 }), null);
  }
  // Moving the window keeps the profile.
  const moved = G.resolveGeometry(live12({ gameClientRectPx: { x: -2560, y: 30, width: 2560, height: 1440 } }), {}, { dpi: 1 });
  assert.equal(moved.source, 'measured');
});

test('8 user profile wins, damaged entries block fallbacks, inherited entries are ignored', () => {
  const entry = { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { 'heal:1': { x: 0.25, y: 0.75 } } };
  const g = G.resolveGeometry(live12(), { [MEASURED_KEY]: entry }, { dpi: 1 });
  assert.equal(g.source, 'user');
  assert.equal(g.key, MEASURED_KEY);
  rectIs(g.physical, [100, 100, 200, 200]);
  assert.deepEqual(plain(g.anchors), { 'heal:1': { x: 0.25, y: 0.75 } });
  const pt = (r) => ({ x: r.x + g.anchors['heal:1'].x * r.width, y: r.y + g.anchors['heal:1'].y * r.height });
  near(pt(g.physical).x, 150); near(pt(g.physical).y, 250);
  const g2 = G.resolveGeometry(live12(), { [MEASURED_KEY]: entry }, { dpi: 2 });
  rectIs(g2.css, [50, 50, 100, 100]);
  near(pt(g2.css).x, 75); near(pt(g2.css).y, 125);
  // The return value is a copy of the input.
  g.anchors['heal:1'].x = 0.9; assert.equal(entry.anchors['heal:1'].x, 0.25);
  // Existing invalid entries give null, with no fallback to measurement or formula.
  for (const bad of [null, undefined, 'x', [], {}, { rect: { x: 0, y: 0, width: 63, height: 100 } }]) {
    assert.equal(G.resolveGeometry(live12(), { [MEASURED_KEY]: bad }, { dpi: 1 }), null);
    assert.equal(G.resolveGeometry(live(), { '11:Default:1920:1080:1000:550:0': bad }, { dpi: 1 }), null);
  }
  // An invalid anchor removes only that anchor.
  const partial = G.validReference({ rect: entry.rect, anchors: { a: { x: 1.01, y: 0.5 }, b: { x: 0, y: 1 }, c: { x: 0.5, y: -0.01 },
    d: { x: NaN, y: 0 }, e: null, f: 'x', g: { x: '0.5', y: 0.5 }, h: [0.5, 0.5], i: { x: 0.5, y: 0.5 } } }, live12());
  assert.deepEqual(plain(partial.anchors), { b: { x: 0, y: 1 }, i: { x: 0.5, y: 0.5 } });
  // Missing, null, non-object and array anchors count as empty.
  for (const anchors of [undefined, null, 'x', 5, [{ x: 0.5, y: 0.5 }]]) {
    assert.deepEqual(plain(G.validReference({ rect: entry.rect, anchors }, live12()).anchors), {});
  }
  // An inherited entry is ignored, so the measured profile or the formula applies.
  const inherited = Object.create({ [MEASURED_KEY]: entry });
  assert.equal(G.resolveGeometry(live12(), inherited, { dpi: 1 }).source, 'measured');
  assert.equal(G.resolveGeometry(live12(), 'kaputt', { dpi: 1 }).source, 'measured');
  assert.equal(G.resolveGeometry(live12(), null, { dpi: 1 }).source, 'measured');
  // Bounds: 64 and 1200 are valid, 63 and 1201 are not. Outside the client is invalid. Normalized 0 and 1 are valid.
  const ref = (rect) => G.validReference({ rect, anchors: {} }, live12());
  assert.ok(ref({ x: 0, y: 0, width: 64, height: 64 }));
  assert.ok(ref({ x: 0, y: 0, width: 1200, height: 1200 }));
  assert.ok(ref({ x: 1360, y: 240, width: 1200, height: 1200 }));
  for (const rect of [{ x: 0, y: 0, width: 63, height: 64 }, { x: 0, y: 0, width: 64, height: 63 }, { x: 0, y: 0, width: 1201, height: 64 },
    { x: 0, y: 0, width: 64, height: 1201 }, { x: -1, y: 0, width: 64, height: 64 }, { x: 0, y: -1, width: 64, height: 64 },
    { x: 2497, y: 0, width: 64, height: 64 }, { x: 0, y: 1377, width: 64, height: 64 }, { x: 0, y: 0, width: '100', height: 100 },
    { x: 0, y: 0, width: Infinity, height: 100 }, null, [], 5]) {
    assert.equal(ref(rect), null, JSON.stringify(rect));
  }
  assert.equal(G.validReference(null, live12()), null);
  assert.equal(G.validReference(entry, null), null);
  assert.equal(G.validReference(entry, { hud: null }), null);
  assert.deepEqual(plain(G.validReference({ rect: entry.rect }, live12())), { rect: entry.rect, anchors: {} });
});

test('9 automatic map 11 formula, priority and fail-closed inputs', () => {
  const f = (l, cal = {}, dpi = 1) => G.resolveGeometry(l, cal, { dpi });
  let g = f(live());
  assert.equal(g.source, 'formula');
  assert.equal(g.key, '11:Default:1920:1080:1000:550:0');
  rectIs(g.physical, [1640, 800, 280, 280]);
  assert.deepEqual(plain(g.anchors), {});
  rectIs(f(live({}, { flipMinimap: true })).physical, [0, 800, 280, 280]);
  rectIs(f(live({}, { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 } })).physical, [6560 / 3, 3200 / 3, 1120 / 3, 1120 / 3]);
  rectIs(f(live({}, { minimapScaleMilli: 3000 })).physical, [1500, 660, 420, 420]);
  g = f(live({ mapTerrain: 'Anderes' }));
  assert.equal(g.source, 'formula'); rectIs(g.physical, [1640, 800, 280, 280]);
  g = f(live({ mapTerrain: null }));
  assert.equal(g.source, 'formula'); assert.equal(g.key, null);
  // GlobalScale changes only the key.
  g = f(live({}, { globalScaleMilli: 700 }));
  assert.equal(g.key, '11:Default:1920:1080:1000:700:0'); rectIs(g.physical, [1640, 800, 280, 280]);
  g = f(live({}, { globalScaleMilli: null }));
  assert.equal(g.source, 'formula'); assert.equal(g.key, null); rectIs(g.physical, [1640, 800, 280, 280]);
  g = f(live({}, { gameClientRectPx: { x: 0, y: 0, width: 640, height: 360 } }));
  assert.equal(g.source, 'formula'); assert.equal(g.key, null); rectIs(g.physical, [1640 / 3, 800 / 3, 280 / 3, 280 / 3]);
  g = f(live({}, { minimapScaleMilli: 0 }));
  assert.equal(g.source, 'formula'); assert.equal(g.key, null); rectIs(g.physical, [1710, 870, 210, 210]);
  // dpi applied once, client origin not added.
  g = f(live({}, { gameClientRectPx: { x: -1920, y: 5, width: 1920, height: 1080 } }), {}, 2);
  rectIs(g.physical, [1640, 800, 280, 280]); rectIs(g.css, [820, 400, 140, 140]);
  // Missing formula inputs give null, with no null-to-0 cast.
  for (const bad of [live({ hud: null }), live({ hud: undefined }), live({}, { gameClientRectPx: null }), live({}, { gameClientRectPx: undefined }),
    live({}, { gameClientRectPx: { x: 0, y: 0, width: 0, height: 1080 } }), live({}, { gameClientRectPx: { x: 0, y: 0, width: 1920, height: -1 } }),
    live({}, { gameClientRectPx: { x: NaN, y: 0, width: 1920, height: 1080 } }), live({}, { gameClientRectPx: { x: 0, y: 0, width: '1920', height: 1080 } }),
    live({}, { minimapScaleMilli: null }), live({}, { minimapScaleMilli: undefined }), live({}, { minimapScaleMilli: '1000' }),
    live({}, { minimapScaleMilli: -1 }), live({}, { minimapScaleMilli: Infinity }), live({}, { flipMinimap: null }), live({}, { flipMinimap: 0 }),
    live({}, { flipMinimap: 'false' }), live({}, { minimapScaleMilli: 1e9 })]) {
    assert.equal(f(bad), null, JSON.stringify(bad));
  }
  // Map 12 and other maps: no formula fallback.
  assert.equal(f(live12({ minimapScaleMilli: 1000 })), null);
  assert.equal(f(live({ mapId: 14 })), null);
  assert.equal(f(live({ mapId: '11' })), null);
  assert.equal(f(live({ mapId: null })), null);
  // Priority: user profile over formula. A valid user profile on Map 12 applies, and an invalid one blocks the formula.
  const entry = { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: {} };
  g = f(live(), { '11:Default:1920:1080:1000:550:0': entry });
  assert.equal(g.source, 'user'); rectIs(g.physical, [100, 100, 200, 200]);
  assert.equal(f(live(), { '11:Default:1920:1080:1000:550:0': { rect: { x: 0, y: 0, width: 10, height: 10 } } }), null);
  g = f(live12({ flipMinimap: true }), { '12:Default:2560:1440:1470:550:1': entry });
  assert.equal(g.source, 'user');
  // Without a profile key (GlobalScale missing), a user profile cannot be selected and the formula stays.
  assert.equal(f(live({}, { globalScaleMilli: null }), { '11:Default:1920:1080:1000:null:0': entry }).source, 'formula');
  // The source is always one of the three literals. There is no confirmation option.
  assert.ok(['user', 'measured', 'formula'].includes(g.source));
  assert.deepEqual(Object.keys(f(live())).sort(), ['anchors', 'css', 'key', 'physical', 'source']);
  assert.equal(G.resolveGeometry(live(), {}, { dpi: 1, confirmedFormulaKey: 'x' }).source, 'formula');
});

test('10 fail-closed table for all functions', () => {
  const okClient = { x: 0, y: 0, width: 1920, height: 1080 };
  const base = { clientRect: okClient, minimapScale: 1, flip: false, dpi: 1 };
  assert.ok(G.minimapRect(base));
  const bad = [undefined, null, [], 'x', 5, {}];
  for (const b of bad) assert.equal(G.minimapRect(b), null);
  assert.equal(G.minimapRect(), null);
  const variants = [{ clientRect: undefined }, { clientRect: null }, { clientRect: [] }, { clientRect: { x: 0, y: 0, width: 0, height: 1080 } },
    { clientRect: { x: 0, y: 0, width: 1920, height: -5 } }, { clientRect: { x: NaN, y: 0, width: 1920, height: 1080 } },
    { clientRect: { x: 0, y: Infinity, width: 1920, height: 1080 } }, { clientRect: { x: 0, y: 0, width: '1920', height: 1080 } },
    { clientRect: { x: 0, y: 0, width: 100, height: 1080 } }, { clientRect: { x: 0, y: 0, width: 1920, height: 1e308 } },
    { clientRect: { x: 0, y: 0, width: Infinity, height: 1080 } },
    { minimapScale: -0.001 }, { minimapScale: NaN }, { minimapScale: Infinity }, { minimapScale: '1' }, { minimapScale: null }, { minimapScale: undefined },
    { minimapScale: 100 }, { flip: 0 }, { flip: 1 }, { flip: 'false' }, { flip: null }, { flip: undefined },
    { dpi: 0 }, { dpi: -1 }, { dpi: NaN }, { dpi: Infinity }, { dpi: '1' }, { dpi: null }, { dpi: undefined }];
  for (const v of variants) assert.equal(G.minimapRect({ ...base, ...v }), null, JSON.stringify(v));
  assert.ok(G.minimapRect({ ...base, clientRect: { x: -5000, y: -5000, width: 1920, height: 1080 } }));
  const { dpi: _dpi, ...noDpi } = base;
  assert.equal(G.minimapRect(noDpi), null);
  // A square larger than the client. Wider than tall is fine, taller or narrower is not.
  assert.equal(G.minimapRect({ ...base, clientRect: { x: 0, y: 0, width: 200, height: 1080 } }), null);

  const rect = { x: 0, y: 0, width: 280, height: 280 }, anchor = { left: 21, top: 202, width: 24 };
  assert.ok(G.projectAnchor280(rect, anchor));
  for (const r of [undefined, null, [], 'x', { x: 0, y: 0, width: 0, height: 280 }, { x: 0, y: 0, width: 280, height: -1 },
    { x: NaN, y: 0, width: 280, height: 280 }, { x: 0, y: 0, width: '280', height: 280 }, { x: 0, y: 0, width: Infinity, height: 280 }, { physical: rect, css: rect }]) {
    assert.equal(G.projectAnchor280(r, anchor), null);
  }
  for (const a of [undefined, null, [], 'x', {}, { left: -1, top: 0, width: 24 }, { left: 0, top: -1, width: 24 }, { left: 0, top: 0, width: 0 },
    { left: 0, top: 0, width: -1 }, { left: 257, top: 0, width: 24 }, { left: 0, top: 281, width: 24 }, { left: NaN, top: 0, width: 24 },
    { left: 0, top: Infinity, width: 24 }, { left: '21', top: 202, width: 24 }, { left: 21, top: 202 }]) {
    assert.equal(G.projectAnchor280(rect, a), null, JSON.stringify(a));
  }
  assert.ok(G.projectAnchor280(rect, { left: 256, top: 280, width: 24 }));
  assert.equal(G.projectAnchor280({ x: 1.7e308, y: 0, width: 1.7e308, height: 280 }, { left: 256, top: 0, width: 24 }), null);

  assert.ok(G.projectWorld(rect, { x: 0, z: 14850 }, 11));
  for (const w of [undefined, null, [], 'x', {}, { x: -0.001, z: 0 }, { x: 0, z: -0.001 }, { x: 14850.001, z: 0 }, { x: 0, z: 14850.001 },
    { x: NaN, z: 0 }, { x: 0, z: Infinity }, { x: '1', z: 0 }, { x: 0 }, { z: 0 }]) {
    assert.equal(G.projectWorld(rect, w, 11), null, JSON.stringify(w));
  }
  for (const r of [undefined, null, [], { x: 0, y: 0, width: 0, height: 1 }, { x: 0, y: NaN, width: 1, height: 1 }, { x: 0, y: 0, width: 1, height: '1' }]) {
    assert.equal(G.projectWorld(r, { x: 1, z: 1 }, 11), null);
  }
  assert.equal(G.projectWorld({ x: 1.7e308, y: 0, width: 1.7e308, height: 1 }, { x: 14850, z: 0 }, 11), null);

  assert.equal(G.validReference(), null);
  assert.equal(G.resolveGeometry(), null);
  assert.equal(G.layoutKey(), null);
  for (const dpi of [0, -1, NaN, Infinity, '1', null, undefined]) assert.equal(G.resolveGeometry(live12(), {}, { dpi }), null);
  assert.equal(G.resolveGeometry(live12(), {}), null);
  assert.equal(G.resolveGeometry(live12(), {}, null), null);
  assert.equal(G.resolveGeometry(live12()), null);
  for (const l of [undefined, null, [], 'x', {}]) assert.equal(G.resolveGeometry(l, {}, { dpi: 1 }), null);
  // No global state: a valid call before does not change the result of the invalid call after it.
  assert.ok(G.resolveGeometry(live12(), {}, { dpi: 1 }));
  assert.equal(G.resolveGeometry(live12({ flipMinimap: true }), {}, { dpi: 1 }), null);
  assert.ok(G.minimapRect(base));
  assert.equal(G.minimapRect({ ...base, dpi: 0 }), null);
});

// Parameterized fail-closed matrix. Each numeric field is set on its own to NaN, +/-Infinity and a numeric string.
// The unchanged base case must stay valid, otherwise null would be trivially true.
const BAD_NUMBERS = [['NaN', NaN], ['Infinity', Infinity], ['-Infinity', -Infinity], ['"1" string', '1']];
const withField = (obj, field, value) => ({ ...obj, [field]: value });

test('11 fail-closed matrix: minimapRect numeric fields', () => {
  const base = { clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, minimapScale: 1, flip: false, dpi: 1 };
  assert.ok(G.minimapRect(base));
  for (const field of ['x', 'y', 'width', 'height']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.minimapRect({ ...base, clientRect: withField(base.clientRect, field, bad) }), null, `clientRect.${field}=${label}`);
    }
  }
  for (const field of ['minimapScale', 'dpi']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.minimapRect(withField(base, field, bad)), null, `${field}=${label}`);
    }
  }
});

test('11 fail-closed matrix: projectAnchor280 rect and anchor fields', () => {
  const rect = { x: 0, y: 0, width: 280, height: 280 }, anchor = { left: 21, top: 202, width: 24 };
  assert.ok(G.projectAnchor280(rect, anchor));
  for (const field of ['x', 'y', 'width', 'height']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.projectAnchor280(withField(rect, field, bad), anchor), null, `rect.${field}=${label}`);
    }
  }
  for (const field of ['left', 'top', 'width']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.projectAnchor280(rect, withField(anchor, field, bad)), null, `anchor.${field}=${label}`);
    }
  }
});

test('11 fail-closed matrix: projectWorld rect and world fields', () => {
  const rect = { x: 0, y: 0, width: 280, height: 280 }, world = { x: 100, z: 100 };
  assert.ok(G.projectWorld(rect, world, 11));
  for (const field of ['x', 'y', 'width', 'height']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.projectWorld(withField(rect, field, bad), world, 11), null, `rect.${field}=${label}`);
    }
  }
  for (const field of ['x', 'z']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.projectWorld(rect, withField(world, field, bad), 11), null, `world.${field}=${label}`);
    }
  }
});

test('11 fail-closed matrix: layoutKey client rect and milli fields', () => {
  assert.equal(G.layoutKey(live12()), MEASURED_KEY);
  for (const field of ['x', 'y', 'width', 'height']) {
    for (const [label, bad] of BAD_NUMBERS) {
      const client = withField({ x: 0, y: 0, width: 2560, height: 1440 }, field, bad);
      assert.equal(G.layoutKey(live12({ gameClientRectPx: client })), null, `gameClientRectPx.${field}=${label}`);
    }
  }
  for (const field of ['minimapScaleMilli', 'globalScaleMilli']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.layoutKey(live12({ [field]: bad })), null, `${field}=${label}`);
    }
  }
});

test('11 fail-closed matrix: validReference rect, client and anchor fields', () => {
  const rect = { x: 100, y: 100, width: 200, height: 200 };
  const anchors = { keep: { x: 0.25, y: 0.75 }, other: { x: 0, y: 1 } };
  assert.deepEqual(plain(G.validReference({ rect, anchors }, live12())), { rect, anchors });
  // An invalid rect field discards the whole reference.
  for (const field of ['x', 'y', 'width', 'height']) {
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.validReference({ rect: withField(rect, field, bad), anchors }, live12()), null, `rect.${field}=${label}`);
    }
  }
  // Invalid client sizes (the counterpart of the bounds check) are discarded too.
  for (const field of ['width', 'height']) {
    for (const [label, bad] of BAD_NUMBERS) {
      const l = live12({ gameClientRectPx: withField({ x: 0, y: 0, width: 2560, height: 1440 }, field, bad) });
      assert.equal(G.validReference({ rect, anchors }, l), null, `client.${field}=${label}`);
    }
  }
  // A single invalid anchor is discarded. The other anchors and the rect stay.
  for (const field of ['x', 'y']) {
    for (const [label, bad] of BAD_NUMBERS) {
      const got = G.validReference({ rect, anchors: { ...anchors, broken: withField({ x: 0.5, y: 0.5 }, field, bad) } }, live12());
      assert.ok(got, `anchor.${field}=${label} keeps profile`);
      assert.deepEqual(plain(got), { rect, anchors }, `anchor.${field}=${label}`);
    }
  }
});

test('11 fail-closed matrix: resolveGeometry dpi on user, measured and formula branches', () => {
  const entry = { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { 'heal:1': { x: 0.25, y: 0.75 } } };
  const branches = [['user', () => live12(), { [MEASURED_KEY]: entry }], ['measured', () => live12(), {}], ['formula', () => live(), {}]];
  for (const [name, mk, cal] of branches) {
    assert.equal(G.resolveGeometry(mk(), cal, { dpi: 1 }).source, name);
    for (const [label, bad] of BAD_NUMBERS) {
      assert.equal(G.resolveGeometry(mk(), cal, { dpi: bad }), null, `${name} dpi=${label}`);
    }
  }
});

test('11 dpi overflow: css result that is not finite fails closed', () => {
  const client = { x: 0, y: 0, width: 1920, height: 1080 };
  assert.ok(G.minimapRect({ clientRect: client, minimapScale: 1, flip: false, dpi: 1 }));
  // Number.MIN_VALUE is greater than 0 and finite, but physical / dpi overflows to Infinity.
  for (const flip of [false, true]) {
    assert.equal(G.minimapRect({ clientRect: client, minimapScale: 1, flip, dpi: Number.MIN_VALUE }), null, `minimapRect flip=${flip}`);
  }
  const entry = { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: {} };
  assert.equal(G.resolveGeometry(live12(), { [MEASURED_KEY]: entry }, { dpi: 1 }).source, 'user');
  assert.equal(G.resolveGeometry(live12(), { [MEASURED_KEY]: entry }, { dpi: Number.MIN_VALUE }), null, 'user profile');
  assert.equal(G.resolveGeometry(live12(), {}, { dpi: 1 }).source, 'measured');
  assert.equal(G.resolveGeometry(live12(), {}, { dpi: Number.MIN_VALUE }), null, 'measured profile');
  assert.equal(G.resolveGeometry(live(), {}, { dpi: 1 }).source, 'formula');
  assert.equal(G.resolveGeometry(live(), {}, { dpi: Number.MIN_VALUE }), null, 'formula');
});
