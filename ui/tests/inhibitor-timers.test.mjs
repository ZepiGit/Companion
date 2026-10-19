import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

// Module zwingend laden (kein Fallback): fehlt eine Datei, scheitert der Test laut.
const read = name => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
const timersSource = read('inhibitor-timers.js');
const geometrySource = read('minimap-geometry.js');
const domSource = read('dom.js');

// Modellharness: nur `window`, absichtlich ohne document/AppStorage/Tauri/I18N und ohne Uhr.
function loadModel() {
  const context = vm.createContext({ window: {} });
  vm.runInContext(timersSource, context);
  return context.window.InhibitorTimers;
}
// Renderharness: echtes dom.js (`el`) + echte minimap-geometry.js in einem jsdom-Fenster.
function loadRender() {
  const dom = new JSDOM('<!doctype html><body><div id="host"></div></body>', { runScripts: 'outside-only' });
  dom.window.eval(domSource);
  dom.window.eval(geometrySource);
  dom.window.eval(timersSource);
  return { win: dom.window, host: dom.window.document.getElementById('host'),
    T: dom.window.InhibitorTimers, G: dom.window.MinimapGeometry };
}
const M = loadModel();
const plain = x => JSON.parse(JSON.stringify(x));
// VM-Realm-Arrays/Objekte in die Test-Realm überführen, damit deepEqual/Prototypen stimmen.
const mdl = (l, now) => plain(M.model(l, now));
const near = (actual, expected, label = '') => {
  assert.ok(Number.isFinite(actual) && Math.abs(actual - expected) <= 1e-9, `${label} ${actual} != ${expected}`);
};
const px = (value, label) => {
  assert.match(String(value), /^-?\d+(\.\d+)?(e-?\d+)?px$/, label);
  return parseFloat(value);
};
function deepFreeze(v) {
  if (v && typeof v === 'object' && !Object.isFrozen(v)) { Object.freeze(v); Object.values(v).forEach(deepFreeze); }
  return v;
}

const kill = (team, lane, time, extra = {}) => ({ id: null, name: 'InhibKilled', time, inhib: 'raw', inhibTeam: team, inhibLane: lane, ...extra });
const respawn = (team, lane, time, extra = {}) => ({ id: null, name: 'InhibRespawned', time, inhib: 'raw', inhibTeam: team, inhibLane: lane, ...extra });
const live = (events, extra = {}) => ({ inGame: true, mapNumber: 11, mapId: 11, events, ...extra });
const live12 = (events, extra = {}) => live(events, { mapNumber: 12, mapId: 12, ...extra });
const KEYS = ['ORDER:top', 'ORDER:mid', 'ORDER:bot', 'CHAOS:top', 'CHAOS:mid', 'CHAOS:bot'];

test('1 surface: frozen classic-script API, model loads and runs without document/storage/Tauri/clock', () => {
  assert.equal(Object.isFrozen(M), true);
  assert.deepEqual(Object.keys(M).sort(), ['model', 'render']);
  assert.equal(typeof M.model, 'function');
  assert.equal(typeof M.render, 'function');
  assert.equal(timersSource.includes('Date.now'), false);
  assert.equal(timersSource.includes('performance.now'), false);
  assert.deepEqual(plain(mdl(live([]), 100)), []);
});

test('2 six Map11 kills at 540 with clock 600: keys, anchors, order, deadline 840, remaining 240, label 4:00', () => {
  // Absichtlich ungeordnete Eingabe und wechselnde Rohaliasse derselben Lane.
  const events = [
    kill('CHAOS', 'bot', 540, { inhib: 'Barracks_T2_R1' }), kill('ORDER', 'mid', 540, { inhib: 'Inhib_TOrder_C1_P1_9' }),
    kill('CHAOS', 'top', 540), kill('ORDER', 'bot', 540), kill('ORDER', 'top', 540), kill('CHAOS', 'mid', 540),
    kill('ORDER', 'mid', 540, { inhib: 'Barracks_T1_C1' }),
  ];
  const out = mdl(live(events), 600);
  assert.equal(out.length, 6);
  assert.deepEqual(out.map(t => t.key), KEYS);
  const anchors = ['inhib:T1:L', 'inhib:T1:C', 'inhib:T1:R', 'inhib:T2:L', 'inhib:T2:C', 'inhib:T2:R'];
  out.forEach((t, i) => {
    assert.equal(t.team, KEYS[i].split(':')[0]);
    assert.equal(t.lane, KEYS[i].split(':')[1]);
    assert.equal(t.mapId, 11);
    assert.equal(t.anchorKey, anchors[i]);
    near(t.expiresAtGameTime, 840, 'deadline');
    near(t.remaining, 240, 'remaining');
    assert.equal(t.label, '4:00');
  });
});

test('3 latest event per team:lane wins independent of array order and event id', () => {
  const a = kill('ORDER', 'top', 100, { id: 9 });
  const b = kill('ORDER', 'top', 200, { id: 1 }); // kleinere ID, neuere Zeit -> gewinnt
  for (const events of [[a, b], [b, a]]) {
    const out = mdl(live(events), 250);
    assert.equal(out.length, 1);
    near(out[0].expiresAtGameTime, 500);
    near(out[0].remaining, 250);
    assert.equal(out[0].label, '4:10');
  }
  // Größere ID bei älterer Zeit überschreibt nicht.
  const out = mdl(live([kill('ORDER', 'top', 200, { id: 1 }), kill('ORDER', 'top', 100, { id: 99 })]), 250);
  near(out[0].expiresAtGameTime, 500);
});

test('4 respawn ends the timer, a later kill restarts it, other lane/team respawn does not interfere', () => {
  assert.deepEqual(plain(mdl(live([kill('ORDER', 'top', 200), respawn('ORDER', 'top', 210)]), 250)), []);
  assert.deepEqual(plain(mdl(live([respawn('ORDER', 'top', 210), kill('ORDER', 'top', 200)]), 250)), []);
  const again = mdl(live([kill('ORDER', 'top', 200), respawn('ORDER', 'top', 210), kill('ORDER', 'top', 220)]), 250);
  assert.equal(again.length, 1);
  near(again[0].expiresAtGameTime, 520);
  near(again[0].remaining, 270);
  assert.equal(again[0].label, '4:30');
  const other = mdl(live([kill('ORDER', 'top', 200), respawn('ORDER', 'mid', 210), respawn('CHAOS', 'top', 210)]), 250);
  assert.deepEqual(other.map(t => t.key), ['ORDER:top']);
});

test('5 equal time: respawn conservatively beats kill in both input orders', () => {
  assert.deepEqual(plain(mdl(live([kill('ORDER', 'top', 220), respawn('ORDER', 'top', 220)]), 250)), []);
  assert.deepEqual(plain(mdl(live([respawn('ORDER', 'top', 220), kill('ORDER', 'top', 220)]), 250)), []);
  // Identische Duplikate ändern nichts.
  const dup = mdl(live([kill('ORDER', 'top', 220), kill('ORDER', 'top', 220, { id: 5 })]), 250);
  assert.equal(dup.length, 1);
  near(dup[0].remaining, 270);
});

test('6 label boundaries: ceil, no leading minute zero, never 0:00, expired timers dropped', () => {
  const at = now => mdl(live([kill('ORDER', 'top', 540)]), now);
  assert.equal(at(540)[0].label, '5:00');
  assert.notEqual(at(540)[0].label, '05:00');
  assert.equal(at(839)[0].label, '0:01');
  near(at(839)[0].remaining, 1);
  const frac = at(839.1);
  near(frac[0].remaining, 0.9);
  assert.equal(frac[0].label, '0:01');
  assert.deepEqual(plain(at(840)), []);
  assert.deepEqual(plain(at(841)), []);
  assert.equal(at(780)[0].label, '1:00');
  assert.equal(at(781)[0].label, '0:59');
  assert.equal(at(600)[0].label, '4:00');
  assert.equal(at(570.5)[0].label, '4:30');
});

test('7 Map12 only mid, deadline is exactly time+300 (not the OP.GG 250), top/bot dropped', () => {
  const events = [kill('ORDER', 'mid', 540), kill('CHAOS', 'mid', 540), kill('ORDER', 'top', 540), kill('CHAOS', 'bot', 540)];
  const out = mdl(live12(events), 600);
  assert.deepEqual(out.map(t => t.key), ['ORDER:mid', 'CHAOS:mid']);
  for (const t of out) {
    assert.equal(t.mapId, 12);
    near(t.expiresAtGameTime, 840);
    near(t.remaining, 240);
    assert.equal(t.label, '4:00');
  }
  assert.equal(out[0].anchorKey, 'inhib:T1:C');
  assert.equal(out[1].anchorKey, 'inhib:T2:C');
});

test('8 map gate: numeric mapNumber required and equal to mapId, no LCU fallback', () => {
  const ev = [kill('ORDER', 'mid', 540)];
  const bad = [
    live(ev, { mapNumber: 14, mapId: 14 }), live(ev, { mapNumber: '11', mapId: 11 }), live(ev, { mapNumber: '11', mapId: '11' }),
    live(ev, { mapNumber: undefined }), live(ev, { mapNumber: null }), live(ev, { mapNumber: 11, mapId: 12 }),
    live(ev, { mapNumber: 12, mapId: 11 }), live(ev, { mapNumber: 11, mapId: undefined }), live(ev, { mapNumber: 11, mapId: null }),
    live(ev, { mapNumber: NaN, mapId: NaN }),
  ];
  bad.forEach((l, i) => assert.deepEqual(plain(mdl(l, 600)), [], `case ${i}`));
  const noMapNumber = live(ev); delete noMapNumber.mapNumber;
  assert.deepEqual(plain(mdl(noMapNumber, 600)), []);
  assert.equal(mdl(live(ev), 600).length, 1);
});

test('9 invalid live/clock/event inputs yield nothing; unusable events are ignored individually', () => {
  const ev = [kill('ORDER', 'top', 540)];
  assert.deepEqual(plain(mdl(live(ev, { inGame: false }), 600)), []);
  assert.deepEqual(plain(mdl(live(ev, { inGame: 'true' }), 600)), []);
  assert.deepEqual(plain(mdl(live(ev, { inGame: undefined }), 600)), []);
  assert.deepEqual(plain(mdl(live(null), 600)), []);
  assert.deepEqual(plain(mdl(live(undefined), 600)), []);
  assert.deepEqual(plain(mdl(live({ length: 1, 0: ev[0] }), 600)), []);
  assert.deepEqual(plain(mdl(null, 600)), []);
  assert.deepEqual(plain(mdl(undefined, 600)), []);
  for (const clock of [NaN, Infinity, -Infinity, -1, '600', null, undefined]) {
    assert.deepEqual(plain(mdl(live(ev), clock)), [], `clock ${String(clock)}`);
  }
  const base = kill('ORDER', 'top', 540);
  const junk = [
    { ...base, time: NaN }, { ...base, time: Infinity }, { ...base, time: -1 }, { ...base, time: 601 },
    { ...base, time: '540' }, { ...base, time: null }, { ...base, name: 'InhibRespawningSoon' }, { ...base, name: 'InhibKilledX' },
    { ...base, inhibTeam: 'order' }, { ...base, inhibTeam: 'BLUE' }, { ...base, inhibTeam: null }, { ...base, inhibLane: 'middle' },
    { ...base, inhibLane: 'TOP' }, { ...base, inhibLane: null }, { ...base, inhibTeam: undefined }, null, 5, 'x',
  ];
  junk.forEach((e, i) => assert.deepEqual(plain(mdl(live([e]), 600)), [], `junk ${i}`));
  // Gültiges Roh-ID, aber nicht normalisierte Felder -> kein UI-Parser, kein Timer.
  const rawOnly = { id: 1, name: 'InhibKilled', time: 540, inhib: 'Barracks_T1_C1', inhibTeam: null, inhibLane: null };
  assert.deepEqual(plain(mdl(live([rawOnly]), 600)), []);
  const rawNoFields = { id: 1, name: 'InhibKilled', time: 540, inhib: 'Barracks_T1_C1' };
  assert.deepEqual(plain(mdl(live([rawNoFields]), 600)), []);
  // Einzelne kaputte Events stoppen gültige Nachbarn nicht.
  const mixed = mdl(live([{ ...base, time: NaN }, kill('CHAOS', 'bot', 540)]), 600);
  assert.deepEqual(mixed.map(t => t.key), ['CHAOS:bot']);
  // Unbekanntes Respawn-Ziel beendet nichts.
  const keep = mdl(live([kill('ORDER', 'top', 540), respawn(null, null, 560), respawn('ORDER', 'x', 560)]), 600);
  assert.deepEqual(keep.map(t => t.key), ['ORDER:top']);
  // Zukünftiges Respawn (>nowGameTime) wird ignoriert, der Kill bleibt aktiv.
  assert.deepEqual(mdl(live([kill('ORDER', 'top', 540), respawn('ORDER', 'top', 700)]), 600).map(t => t.key), ['ORDER:top']);
  // Zeit 0 ist gültig.
  near(mdl(live([kill('ORDER', 'top', 0)]), 10)[0].remaining, 290);
});

test('10 pure and repeatable: frozen input untouched, identical outputs, new session with empty history leaves nothing', () => {
  const l = deepFreeze(live([kill('ORDER', 'top', 540), respawn('CHAOS', 'mid', 500), kill('CHAOS', 'mid', 400)]));
  const first = plain(mdl(l, 600));
  const second = plain(mdl(l, 600));
  assert.deepEqual(first, second);
  assert.deepEqual(first.map(t => t.key), ['ORDER:top']);
  assert.deepEqual(plain(mdl(live([]), 600)), []);
  // Kein Zustand zwischen Aufrufen: kleinere Uhr danach liefert wieder Kill 540 ungültig (future) -> leer.
  assert.deepEqual(plain(mdl(l, 100)), []);
  assert.deepEqual(plain(mdl(l, 600)), first);
});

// ---------------------------------------------------------------- Renderer

const rect11 = (x, y, w, h) => ({ css: { x, y, width: w, height: h }, anchors: {} });
const timer = (key, extra = {}) => ({ key, team: key.split(':')[0], lane: key.split(':')[1], mapId: 11,
  anchorKey: `inhib:${key.startsWith('ORDER') ? 'T1' : 'T2'}:${{ top: 'L', mid: 'C', bot: 'R' }[key.split(':')[1]]}`,
  expiresAtGameTime: 840, remaining: 240, label: '4:00', ...extra });
const all11 = () => KEYS.map(k => timer(k));
const spanOf = (host, key) => [...host.children].find(c => c.dataset.key === key);

test('11 Map11 standard geometry: OP.GG text boxes, upper-edge top, translateX only', () => {
  const { host, T } = loadRender();
  T.render(host, all11(), rect11(1640, 800, 280, 280));
  assert.equal(host.hidden, false);
  assert.equal(host.children.length, 6);
  const expected = { 'ORDER:top': [1673, 1002], 'ORDER:mid': [1708, 1007], 'ORDER:bot': [1713, 1040],
    'CHAOS:top': [1848, 826], 'CHAOS:mid': [1854, 861], 'CHAOS:bot': [1888, 866] };
  assert.deepEqual([...host.children].map(c => c.dataset.key), KEYS);
  for (const key of KEYS) {
    const s = spanOf(host, key);
    near(px(s.style.left, `${key} left`), expected[key][0], `${key} centerX`);
    near(px(s.style.top, `${key} top`), expected[key][1], `${key} top`);
    near(px(s.style.width, `${key} width`), 24, `${key} width`);
    near(px(s.style.fontSize, `${key} font`), 10, `${key} font`);
    assert.equal(s.style.transform, 'translateX(-50%)');
    assert.equal(s.textContent, '4:00');
    assert.equal(s.dataset.source, 'live');
    assert.equal(s.className, 'inhibitor-timer');
    assert.equal(s.tagName, 'SPAN');
  }
});

test('12 scaled rect (1500,660,420,420) scales position, width, font and shadow by q=1.5', () => {
  const { host, T } = loadRender();
  T.render(host, [timer('ORDER:top')], rect11(1500, 660, 420, 420));
  const s = host.children[0];
  near(px(s.style.left), 1549.5);
  near(px(s.style.top), 963);
  near(px(s.style.width), 36);
  near(px(s.style.fontSize), 15);
  const shadows = s.style.textShadow.match(/-?\d+(\.\d+)?px/g).map(parseFloat);
  assert.ok(shadows.every(v => Math.abs(Math.abs(v) - 1.5) < 1e-9 || v === 0));
  assert.ok(shadows.some(v => Math.abs(v - 1.5) < 1e-9));
});

test('13 DPI 2 CSS rect (820,400,140,140) and left flip: no re-applied DPI/flip, no 247', () => {
  const { host, T } = loadRender();
  T.render(host, [timer('ORDER:top')], rect11(820, 400, 140, 140));
  let s = host.children[0];
  near(px(s.style.left), 836.5);
  near(px(s.style.top), 501);
  near(px(s.style.width), 12);
  near(px(s.style.fontSize), 5);
  assert.ok(/\b0\.5px/.test(s.style.textShadow), s.style.textShadow);
  T.render(host, [timer('ORDER:top')], rect11(0, 800, 280, 280));
  s = host.children[0];
  near(px(s.style.left), 33);
  near(px(s.style.top), 1002);
  assert.notEqual(Math.round(px(s.style.left)), 247);
  // Negativer clientlokaler Offset bleibt unverändert, der Renderer addiert keinen Desktopursprung.
  T.render(host, [timer('ORDER:top')], rect11(-100, 50, 280, 280));
  near(px(host.children[0].style.left), -67);
});

test('14 text style: white bold Roboto, 8 zero-blur #1c1c1f shadows in OP.GG order, no badge styling', () => {
  const { host, T } = loadRender();
  T.render(host, [timer('ORDER:mid')], rect11(100, 100, 560, 560));
  const s = host.children[0];
  assert.equal(s.style.color, 'rgb(255, 255, 255)');
  assert.equal(s.style.fontWeight, 'bold');
  assert.match(s.style.fontFamily, /^Roboto, sans-serif$/);
  assert.equal(s.style.lineHeight, 'normal');
  assert.equal(s.style.position, 'absolute');
  assert.equal(s.style.pointerEvents, 'none');
  assert.equal(s.style.textAlign, 'center');
  for (const prop of ['background', 'backgroundColor', 'border', 'borderRadius', 'padding', 'animation', 'boxShadow']) {
    assert.equal(s.style[prop] || '', '', prop);
  }
  const q = 2;
  const layers = s.style.textShadow.split(/,(?![^(]*\))/).map(x => x.trim());
  assert.equal(layers.length, 8);
  const dirs = [[-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0]];
  layers.forEach((layer, i) => {
    const m = layer.match(/^(-?\d+(?:\.\d+)?)px (-?\d+(?:\.\d+)?)px 0(?:px)? (?:#1c1c1f|rgb\(28, 28, 31\))$/);
    assert.ok(m, `layer ${i}: ${layer}`);
    near(parseFloat(m[1]), dirs[i][0] * q, `layer ${i} dx`);
    near(parseFloat(m[2]), dirs[i][1] * q, `layer ${i} dy`);
  });
  near(px(s.style.fontSize), 20);
  assert.equal(s.hasAttribute('title'), false);
  assert.equal(s.children.length, 0);
});

test('15 Map12 measured points: centered both axes, no +12, width/font from 381/280', () => {
  const { host, T, G } = loadRender();
  const l = { mapId: 12, mapTerrain: 'Default', hud: { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 },
    flipMinimap: false, minimapScaleMilli: 1470, globalScaleMilli: 550 } };
  const geometry = G.resolveGeometry(l, {}, { dpi: 1 });
  assert.equal(geometry.source, 'measured');
  const timers = mdl(live12([kill('ORDER', 'mid', 540), kill('CHAOS', 'mid', 540)]), 600);
  T.render(host, JSON.parse(JSON.stringify(timers)), geometry);
  assert.equal(host.children.length, 2);
  const q = 381 / 280;
  const o = spanOf(host, 'ORDER:mid'), c = spanOf(host, 'CHAOS:mid');
  near(px(o.style.left), 2256); near(px(o.style.top), 1326);
  near(px(c.style.left), 2450); near(px(c.style.top), 1138);
  for (const s of [o, c]) {
    assert.equal(s.style.transform, 'translate(-50%, -50%)');
    near(px(s.style.width), 24 * q);
    near(px(s.style.fontSize), 10 * q);
  }
});

test('16 user point anchors win on both maps; Map12 without point and non-measured profile draws nothing', () => {
  const { host, T, G } = loadRender();
  // Nutzerprofil auf Map12 (Rect 100,100,200,200; ORDER-Mid (.25,.75)), DPI 1 und 2.
  const hud = { gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 }, flipMinimap: false, minimapScaleMilli: 1000, globalScaleMilli: 550 };
  const l12 = { mapId: 12, mapTerrain: 'Default', hud };
  const key12 = G.layoutKey(l12);
  const cal = { [key12]: { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { 'inhib:T1:C': { x: 0.25, y: 0.75 } } } };
  const t12 = [timer('ORDER:mid', { mapId: 12 }), timer('CHAOS:mid', { mapId: 12 })];
  T.render(host, t12, G.resolveGeometry(l12, cal, { dpi: 1 }));
  assert.equal(host.children.length, 1, 'CHAOS:mid has no user anchor on Map12 and must not borrow another profile');
  assert.equal(host.children[0].dataset.key, 'ORDER:mid');
  near(px(host.children[0].style.left), 150); near(px(host.children[0].style.top), 250);
  assert.equal(host.children[0].style.transform, 'translate(-50%, -50%)');
  T.render(host, t12, G.resolveGeometry(l12, cal, { dpi: 2 }));
  near(px(host.children[0].style.left), 75); near(px(host.children[0].style.top), 125);
  near(px(host.children[0].style.width), 24 * (100 / 280));
  // Map12 ohne jeden Punkt: keine SR-Box, keine OP.GG-ARAM-Box -> Host leer und versteckt.
  T.render(host, t12, rect11(1640, 800, 280, 280));
  assert.equal(host.children.length, 0);
  assert.equal(host.hidden, true);
  // Map11: Nutzerpunkt überschreibt die Tabelle ohne +12 und ohne translateX.
  const l11 = { mapId: 11, mapTerrain: 'Default', hud };
  const cal11 = { [G.layoutKey(l11)]: { rect: { x: 100, y: 100, width: 280, height: 280 }, anchors: { 'inhib:T1:L': { x: 0.5, y: 0.5 } } } };
  T.render(host, all11(), G.resolveGeometry(l11, cal11, { dpi: 1 }));
  const top = spanOf(host, 'ORDER:top');
  near(px(top.style.left), 240); near(px(top.style.top), 240);
  assert.equal(top.style.transform, 'translate(-50%, -50%)');
  // Die übrigen fünf fallen auf die Tabelle zurück (ORDER:mid: 100 + 56 + 12).
  assert.equal(host.children.length, 6);
  near(px(spanOf(host, 'ORDER:mid').style.left), 168);
  near(px(spanOf(host, 'ORDER:mid').style.top), 307);
  assert.equal(spanOf(host, 'ORDER:mid').style.transform, 'translateX(-50%)');
});

test('17 formula geometry from resolveGeometry on Map11 renders six boxes with DPI applied once', () => {
  const { host, T, G } = loadRender();
  const l = { mapId: 11, mapTerrain: 'Default', hud: { gameClientRectPx: { x: 50, y: 70, width: 1920, height: 1080 },
    flipMinimap: false, minimapScaleMilli: 1000, globalScaleMilli: 550 } };
  const g1 = G.resolveGeometry(l, {}, { dpi: 1 });
  const g2 = G.resolveGeometry(l, {}, { dpi: 2 });
  T.render(host, all11(), g1);
  const w1 = px(host.children[0].style.width), x1 = px(host.children[0].style.left), y1 = px(host.children[0].style.top);
  near(w1, 24 * g1.css.width / 280);
  near(x1, g1.css.x + (21 + 12) * g1.css.width / 280);
  near(y1, g1.css.y + 202 * g1.css.height / 280);
  T.render(host, all11(), g2);
  near(px(host.children[0].style.width), w1 / 2);
  near(px(host.children[0].style.left), x1 / 2);
  near(px(host.children[0].style.top), y1 / 2);
});

test('18 missing data/geometry clears old markers and hides host; repeated render never duplicates', () => {
  const { host, T } = loadRender();
  const geo = rect11(1640, 800, 280, 280);
  T.render(host, all11(), geo);
  T.render(host, all11(), geo);
  assert.equal(host.children.length, 6);
  assert.equal(host.hidden, false);
  const cases = [[[], geo], [null, geo], [undefined, geo], [all11(), null], [all11(), undefined], [all11(), {}],
    [all11(), { css: { x: 0, y: 0, width: 0, height: 0 }, anchors: {} }], [all11(), { css: { x: NaN, y: 0, width: 280, height: 280 } }]];
  cases.forEach(([timers, geometry], i) => {
    T.render(host, all11(), geo);
    assert.equal(host.children.length, 6);
    T.render(host, timers, geometry);
    assert.equal(host.children.length, 0, `case ${i}`);
    assert.equal(host.hidden, true, `case ${i}`);
  });
  // Geänderte Geometrie übernimmt nie das alte Rect.
  T.render(host, all11(), geo);
  T.render(host, all11(), rect11(0, 0, 560, 560));
  near(px(spanOf(host, 'ORDER:top').style.left), 66);
  // Geschwisterlayer bleiben unangetastet (Host wird nur über seine eigenen Kinder bedient).
  const sibling = host.ownerDocument.createElement('i');
  host.parentNode.appendChild(sibling);
  T.render(host, [], null);
  assert.equal(sibling.parentNode, host.parentNode);
  assert.doesNotThrow(() => T.render(null, all11(), geo));
});

test('19 render drops corrupt rows and duplicates instead of inventing values; labels go through textContent', () => {
  const { host, T } = loadRender();
  const geo = rect11(1640, 800, 280, 280);
  const good = timer('ORDER:top');
  const bad = [
    null, 5, 'x', timer('ORDER:mid', { mapId: 14 }), timer('ORDER:bot', { mapId: undefined }), timer('NOPE:top'), timer('ORDER:top:x'),
    timer('CHAOS:top', { remaining: 0 }), timer('CHAOS:mid', { remaining: -3 }), timer('CHAOS:bot', { remaining: NaN }),
    timer('CHAOS:bot', { remaining: Infinity }), timer('CHAOS:bot', { label: 240 }), timer('CHAOS:bot', { label: undefined }),
    timer('CHAOS:bot', { label: '' }), timer('CHAOS:bot', { anchorKey: undefined }),
  ];
  T.render(host, [...bad, good, { ...good, label: '9:99' }], geo);
  assert.equal(host.children.length, 1);
  assert.equal(host.children[0].textContent, '4:00');
  T.render(host, [timer('ORDER:top', { label: '<b>x</b>' })], geo);
  assert.equal(host.children[0].textContent, '<b>x</b>');
  assert.equal(host.children[0].children.length, 0);
  T.render(host, bad, geo);
  assert.equal(host.children.length, 0);
  assert.equal(host.hidden, true);
});

test('20 model output feeds the renderer end to end on Map11 and re-renders with the next tick label', () => {
  const { host, T } = loadRender();
  const geo = rect11(1640, 800, 280, 280);
  const l = live([kill('CHAOS', 'bot', 540)]);
  T.render(host, mdl(l, 600), geo);
  assert.equal(host.children.length, 1);
  assert.equal(host.children[0].textContent, '4:00');
  near(px(host.children[0].style.left), 1888);
  T.render(host, mdl(l, 839.5), geo);
  assert.equal(host.children[0].textContent, '0:01');
  T.render(host, mdl(l, 840), geo);
  assert.equal(host.children.length, 0);
  assert.equal(host.hidden, true);
});
