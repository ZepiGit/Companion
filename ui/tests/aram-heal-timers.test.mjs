// T2.6: ARAM-Heal-Frontend. Echte Quellen werden zwingend per readFileSync geladen
// (kein Leerstring-Fallback): fehlt eine Datei, scheitert der Test laut.
// Revision-/Frische-/Sessiongates und Wanduhr-TTL sind T2.9-Integrationstests und
// werden hier bewusst nicht scheinbar nachgestellt.
import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const read = name => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
const healSource = read('aram-heal-timers.js');
const geometrySource = read('minimap-geometry.js');
const domSource = read('dom.js');

// Cross-Realm-Werte vor deepEqual in Plain-Objekte der Test-Realm überführen.
const plain = x => JSON.parse(JSON.stringify(x));
const near = (actual, expected, label = '') => {
  assert.ok(Number.isFinite(actual) && Math.abs(actual - expected) <= 1e-9, `${label} ${actual} != ${expected}`);
};
function deepFreeze(v) {
  if (v && typeof v === 'object' && !Object.isFrozen(v)) { Object.freeze(v); Object.values(v).forEach(deepFreeze); }
  return v;
}

// Modell: nur `window`, ausdrücklich ohne DOM/Date/performance/Tauri/I18N/AppStorage.
function loadModel() {
  const context = vm.createContext({ window: {} });
  vm.runInContext(healSource, context);
  return context.window.AramHealTimers;
}
const M = loadModel();

const IDS = ['heal:1', 'heal:2', 'heal:3', 'heal:4'];
const row = (id, pickup, extra = {}) => ({
  id, state: 'absent', pickupGameTime: pickup, nextSpawnGameTime: pickup + 92.5, assumption: 'wiki-beam-2.5s', ...extra,
});
const unknownRow = id => ({ id, state: 'unknown', pickupGameTime: null, nextSpawnGameTime: null, assumption: null });
const snap = (relics, extra = {}) => ({
  schemaVersion: 1, sessionKey: 'A', revision: 3, status: 'tracking', reason: null, relics,
  observedAtUnixMs: 1000, ...extra,
});
const liveAt = (gameTime, extra = {}) => ({ inGame: true, mapNumber: 12, mapId: 12, sessionKey: 'A', gameTime, ...extra });
const one = (pickup, gameTime) => M.model(snap([row('heal:1', pickup)]), liveAt(gameTime));

// ---------------------------------------------------------------- 1
test('1 surface: frozen classic script, loads without DOM/Date/performance/Tauri/I18N, model keeps inputs untouched', () => {
  assert.ok(Object.isFrozen(M));
  assert.deepEqual(Object.keys(M).sort(), ['model', 'render']);
  assert.equal(typeof M.model, 'function');
  assert.equal(typeof M.render, 'function');
  assert.doesNotMatch(healSource, /^\s*(import|export)\s/m);
  const s = deepFreeze(snap([row('heal:1', 110), unknownRow('heal:2')]));
  const l = deepFreeze(liveAt(150));
  const before = JSON.stringify([s, l]);
  const out = M.model(s, l);
  assert.equal(out.length, 1);
  assert.equal(JSON.stringify([s, l]), before);
  // Default-Unknown (T2.5), present ohne Zeiten, absent ohne beobachteten Pickup: leer.
  assert.deepEqual(plain(M.model(snap(IDS.map(unknownRow), { status: 'off', sessionKey: null }), liveAt(150))), []);
  assert.deepEqual(plain(M.model(snap(IDS.map(unknownRow)), liveAt(150))), []);
  const present = IDS.map(id => ({ id, state: 'present', pickupGameTime: null, nextSpawnGameTime: null, assumption: null }));
  assert.deepEqual(plain(M.model(snap(present), liveAt(150))), []);
  const noPickup = IDS.map(id => ({ id, state: 'absent', pickupGameTime: null, nextSpawnGameTime: null, assumption: null }));
  assert.deepEqual(plain(M.model(snap(noPickup), liveAt(150))), []);
  // Kein Erstspawn bei Spielzeit 105 / 150 und keine Defaults.
  for (const t of [105, 150]) assert.deepEqual(plain(M.model(snap(noPickup), liveAt(t))), []);
  assert.deepEqual(plain(M.model(snap([]), liveAt(105))), []);
});

// ---------------------------------------------------------------- 2
test('2 label and colour boundaries after a single ceil (pickup 110, deadline 202.5)', () => {
  const cases = [
    // [Uhr, Rest, seconds, Label, Farbe]
    [110, 92.5, 93, '1:33', '#E2E4E9'],
    [142.5, 60, 60, '1:00', '#E2E4E9'],
    [143.4, 59.1, 60, '1:00', '#E2E4E9'],
    [143.5, 59, 59, '59', '#E2E4E9'],
    [172.5, 30, 30, '30', '#E2E4E9'],
    [173.4, 29.1, 30, '30', '#E2E4E9'],
    [173.5, 29, 29, '29', '#F0BD69'],
    [202.4, 0.1, 1, '1', '#F0BD69'],
  ];
  for (const [clock, remaining, seconds, label, color] of cases) {
    const out = plain(one(110, clock));
    assert.equal(out.length, 1, `clock ${clock}`);
    near(out[0].remaining, remaining, `remaining @${clock}`);
    assert.equal(out[0].seconds, seconds, `seconds @${clock}`);
    assert.equal(out[0].label, label, `label @${clock}`);
    assert.equal(out[0].color, color, `color @${clock}`);
  }
  for (const clock of [202.5, 203, 500]) assert.deepEqual(plain(one(110, clock)), [], `expired @${clock}`);
  // Weitere Formatfälle: zweistellige Restsekunden, keine Minutennull, nie "0"/"0:00".
  assert.equal(plain(one(110, 110 + 92.5 - 61))[0].label, '1:01');
  assert.equal(plain(one(0, 0))[0].label, '1:33');
  for (let t = 110; t < 202.5; t += 0.25) {
    const out = plain(one(110, t));
    assert.equal(out.length, 1);
    assert.doesNotMatch(out[0].label, /^(0|0:00|M .*)$/);
    assert.doesNotMatch(out[0].label, /^0:/);
    if (out[0].seconds < 60) assert.doesNotMatch(out[0].label, /:/);
  }
  // Vollständiger Eintrag: Pflichtfelder, keine Behauptung source:'live'.
  const full = plain(one(110, 110))[0];
  assert.deepEqual(Object.keys(full).sort(), ['assumption', 'color', 'id', 'label', 'nextSpawnGameTime', 'pickupGameTime',
    'remaining', 'seconds', 'sessionKey']);
  assert.equal(full.sessionKey, 'A');
  assert.equal(full.assumption, 'wiki-beam-2.5s');
  assert.equal(full.pickupGameTime, 110);
  assert.equal(full.nextSpawnGameTime, 202.5);
});

// ---------------------------------------------------------------- 3
test('3 four independent rows in stable order, duplicates drop only their id, present ends immediately', () => {
  const rows = [row('heal:4', 140), row('heal:3', 130), row('heal:2', 120), row('heal:1', 110)];
  assert.deepEqual(plain(M.model(snap(rows), liveAt(150))).map(t => t.id), IDS);
  assert.deepEqual(plain(M.model(snap(rows.slice().reverse()), liveAt(150))).map(t => t.id), IDS);
  const dup = [row('heal:1', 110), row('heal:2', 120), row('heal:2', 125), row('heal:3', 130), row('heal:4', 140)];
  assert.deepEqual(plain(M.model(snap(dup), liveAt(150))).map(t => t.id), ['heal:1', 'heal:3', 'heal:4']);
  // Dasselbe Duplikat in umgekehrter Reihenfolge verhält sich identisch.
  assert.deepEqual(plain(M.model(snap(dup.slice().reverse()), liveAt(150))).map(t => t.id), ['heal:1', 'heal:3', 'heal:4']);
  // Unbekannte IDs (auch OP.GG-/GEP-Namen) werden ignoriert, nie übersetzt.
  const foreign = [row('heal:1', 110), { ...row('heal:5', 110) }, { ...row('blue:front', 110) }, { ...row('heal:0', 110) }, null, 7];
  assert.deepEqual(plain(M.model(snap(foreign), liveAt(150))).map(t => t.id), ['heal:1']);
  // present/unknown mit versehentlich mitgelieferter Deadline erzeugt keine Zahl.
  for (const state of ['present', 'unknown']) {
    assert.deepEqual(plain(M.model(snap([row('heal:1', 110, { state })]), liveAt(150))), [], state);
  }
  // Rückkehr present beendet sofort (kein Weiterzählen der alten 92.5 s).
  assert.equal(M.model(snap([row('heal:1', 110)]), liveAt(120)).length, 1);
  assert.deepEqual(plain(M.model(snap([{ id: 'heal:1', state: 'present', pickupGameTime: null, nextSpawnGameTime: null, assumption: null }]),
    liveAt(120.1))), []);
});

// ---------------------------------------------------------------- 4
test('4 rejection matrix: snapshot/live gates empty everything, per-row gates drop only that id', () => {
  const good = [row('heal:1', 110), row('heal:2', 120)];
  const L = liveAt(150);
  assert.equal(M.model(snap(good), L).length, 2);
  const snapBad = {
    'schema 2': snap(good, { schemaVersion: 2 }), 'schema missing': snap(good, { schemaVersion: undefined }),
    'status waiting': snap(good, { status: 'waiting' }), 'status off': snap(good, { status: 'off' }),
    'status needs_calibration': snap(good, { status: 'needs_calibration' }), 'status unavailable': snap(good, { status: 'unavailable' }),
    'relics missing': snap(good, { relics: undefined }), 'relics object': snap(good, { relics: { 0: good[0] } }),
    'revision 1.5': snap(good, { revision: 1.5 }), 'revision -1': snap(good, { revision: -1 }),
    'revision unsafe': snap(good, { revision: 2 ** 53 }), 'revision string': snap(good, { revision: '3' }),
    'revision NaN': snap(good, { revision: NaN }), 'revision missing': snap(good, { revision: undefined }),
    'session null': snap(good, { sessionKey: null }), 'session empty': snap(good, { sessionKey: '' }),
    'session other': snap(good, { sessionKey: 'B' }),
  };
  for (const [name, s] of Object.entries(snapBad)) assert.deepEqual(plain(M.model(s, L)), [], name);
  assert.deepEqual(plain(M.model(null, L)), []);
  assert.deepEqual(plain(M.model('x', L)), []);
  assert.deepEqual(plain(M.model(undefined, undefined)), []);
  const liveBad = {
    'map 11': liveAt(150, { mapNumber: 11, mapId: 11 }), 'map 14': liveAt(150, { mapNumber: 14, mapId: 14 }),
    'number string 12': liveAt(150, { mapNumber: '12' }), 'mapNumber missing': liveAt(150, { mapNumber: undefined }),
    'mapNumber null': liveAt(150, { mapNumber: null }), 'mapId differs': liveAt(150, { mapId: 11 }),
    'mapId missing (no fallback)': liveAt(150, { mapId: undefined }), 'inGame false': liveAt(150, { inGame: false }),
    'inGame truthy': liveAt(150, { inGame: 1 }),
    'session missing': liveAt(150, { sessionKey: undefined }), 'session empty': liveAt(150, { sessionKey: '' }),
    'session foreign': liveAt(150, { sessionKey: 'B' }), 'session number': liveAt(150, { sessionKey: 5 }),
    'time null': liveAt(150, { gameTime: null }), 'time string': liveAt(150, { gameTime: '150' }),
    'time NaN': liveAt(150, { gameTime: NaN }), 'time Infinity': liveAt(150, { gameTime: Infinity }),
    'time negative': liveAt(150, { gameTime: -1 }), 'time missing': liveAt(150, { gameTime: undefined }),
  };
  for (const [name, l] of Object.entries(liveBad)) assert.deepEqual(plain(M.model(snap(good), l)), [], name);
  assert.deepEqual(plain(M.model(snap(good), null)), []);
  // Zeitnull ist erlaubt (>= 0), liefert aber nur Zeilen mit pickup 0.
  assert.deepEqual(plain(M.model(snap([row('heal:1', 0)]), liveAt(0))).map(t => t.id), ['heal:1']);

  // Zeilenebene: nur diese ID fällt weg, die andere bleibt.
  const rowBad = {
    'future pickup': row('heal:1', 151), 'negative pickup': row('heal:1', -1, { nextSpawnGameTime: 91.5 }),
    'null pickup': row('heal:1', 110, { pickupGameTime: null }), 'string pickup': row('heal:1', 110, { pickupGameTime: '110' }),
    'NaN pickup': row('heal:1', 110, { pickupGameTime: NaN }), 'Infinity pickup': row('heal:1', 110, { pickupGameTime: Infinity }),
    'deadline +90 instead of +92.5': row('heal:1', 110, { nextSpawnGameTime: 200 }),
    'deadline +92.6': row('heal:1', 110, { nextSpawnGameTime: 202.6 }),
    'deadline null': row('heal:1', 110, { nextSpawnGameTime: null }),
    'deadline NaN': row('heal:1', 110, { nextSpawnGameTime: NaN }),
    'deadline Infinity': row('heal:1', 110, { nextSpawnGameTime: Infinity }),
    'deadline string': row('heal:1', 110, { nextSpawnGameTime: '202.5' }),
    'assumption null': row('heal:1', 110, { assumption: null }),
    'assumption other': row('heal:1', 110, { assumption: 'wiki-beam-3s' }),
    'assumption missing': row('heal:1', 110, { assumption: undefined }),
    'state missing': row('heal:1', 110, { state: undefined }),
    'state ABSENT': row('heal:1', 110, { state: 'ABSENT' }),
    'expired': row('heal:1', 50),
  };
  for (const [name, bad] of Object.entries(rowBad)) {
    const out = plain(M.model(snap([bad, row('heal:2', 120)]), L)).map(t => t.id);
    assert.deepEqual(out, ['heal:2'], name);
  }
  // Toleranz 1e-9 konkret: darunter akzeptiert, darüber verworfen; nichts wird repariert.
  const within = M.model(snap([row('heal:1', 110, { nextSpawnGameTime: 202.5 + 5e-10 })]), L);
  assert.equal(within.length, 1);
  assert.equal(within[0].nextSpawnGameTime, 202.5 + 5e-10);
  assert.deepEqual(plain(M.model(snap([row('heal:1', 110, { nextSpawnGameTime: 202.5 + 1.5e-9 })]), L)), []);
  assert.deepEqual(plain(M.model(snap([row('heal:1', 110, { nextSpawnGameTime: 202.5 - 1.5e-9 })]), L)), []);
  // Pickup genau Spielzeit ist erlaubt (0 <= pickup <= gameTime).
  assert.equal(M.model(snap([row('heal:1', 150)]), liveAt(150)).length, 1);
});

// ---------------------------------------------------------------- 5
test('5 interruptions: the module keeps no session, deadline or wall clock copy', () => {
  const s = snap([row('heal:1', 110)]);
  const first = plain(M.model(s, liveAt(150)));
  assert.equal(first.length, 1);
  // Dazwischenliegende Aufrufe mit anderen Quellen verändern spätere Ergebnisse nicht.
  assert.deepEqual(plain(M.model(snap(IDS.map(unknownRow)), liveAt(150))), []);
  assert.deepEqual(plain(M.model(snap([row('heal:1', 110)], { status: 'off' }), liveAt(150))), []);
  assert.deepEqual(plain(M.model(snap([row('heal:1', 110)], { status: 'unavailable' }), liveAt(150))), []);
  assert.deepEqual(plain(M.model(snap([row('heal:1', 110)], { sessionKey: 'B' }), liveAt(150))), []);
  assert.deepEqual(plain(M.model(s, liveAt(150, { sessionKey: 'B' }))), []);
  assert.deepEqual(plain(M.model(s, liveAt(150, { inGame: false }))), []);
  // Session B mit eigenem Snapshot übernimmt nichts aus Session A.
  assert.deepEqual(plain(M.model(snap([unknownRow('heal:1')], { sessionKey: 'B' }), liveAt(150, { sessionKey: 'B' }))), []);
  // Spieluhrgleich -> Ergebnisgleich (Spielpause hält den Countdown an), keine Wanduhr.
  assert.deepEqual(plain(M.model(s, liveAt(150))), first);
  assert.deepEqual(plain(M.model(s, liveAt(150))), plain(M.model(s, liveAt(150))));
  assert.equal(plain(M.model(s, liveAt(150)))[0].label, first[0].label);
  // Neue Spielzeit derselben Session berechnet den Rest neu.
  near(plain(M.model(s, liveAt(160)))[0].remaining, 42.5);
  // Quelltext: keine Wanduhr, Zeitgeber, Listener, Tauri, Storage oder I18N (Kommentare ausgenommen).
  const code = healSource.split('\n').filter(line => !/^\s*\/\//.test(line)).join('\n');
  for (const forbidden of ['Date', 'performance', 'setInterval', 'setTimeout', 'requestAnimationFrame', 'addEventListener', 'invoke(',
    '__TAURI__', 'AppStorage', 'I18N', 'localStorage', 'sessionStorage', 'innerHTML', 'projectAnchor280', 'projectWorld',
    'resolveGeometry', 'text-stroke', 'textStroke']) {
    assert.equal(code.includes(forbidden), false, forbidden);
  }
});

// ---------------------------------------------------------------- DOM helpers
function env() {
  const dom = new JSDOM('<!doctype html><body></body>', { runScripts: 'outside-only', url: 'https://tauri.localhost/' });
  const w = dom.window;
  w.eval(domSource);
  w.eval(geometrySource);
  w.eval(healSource);
  const host = w.document.createElement('div');
  w.document.body.appendChild(host);
  return { w, host, H: w.AramHealTimers, G: w.MinimapGeometry };
}
function liveHud(extra = {}, hud = {}) {
  return { mapId: 12, mapTerrain: 'Default', ...extra,
    hud: { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 }, gameForeground: true, flipMinimap: false,
      minimapScaleMilli: 1470, globalScaleMilli: 550, ...hud } };
}
const MEASURED_KEY = '12:Default:2560:1440:1470:550:0';
const pxNum = v => { assert.match(v, /^-?\d+(\.\d+)?(e-?\d+)?px$/, v); return parseFloat(v); };
const spans = host => Array.from(host.children).filter(n => n.classList.contains('aram-heal-timer'));
const byId = (host, id) => spans(host).find(n => n.dataset.relicId === id);
const timersAt = (gameTime, pickups = [110, 120, 130, 140]) => plain(M.model(snap(pickups.map((p, i) => row(IDS[i], p))), liveAt(gameTime)));
const hexToRgb = hex => { const n = parseInt(hex.slice(1), 16); return `rgb(${n >> 16}, ${(n >> 8) & 255}, ${n & 255})`; };
function shadows(node) {
  const text = node.style.textShadow;
  const parts = text.split(/,(?![^(]*\))/).map(s => s.trim());
  return parts.map(p => {
    const m = /^(-?[\d.]+)px (-?[\d.]+)px 0(?:px)? (.+)$/.exec(p);
    assert.ok(m, `shadow "${p}"`);
    return { x: parseFloat(m[1]), y: parseFloat(m[2]), color: m[3] };
  });
}

// ---------------------------------------------------------------- 6
test('6 measured Map12 profile, no user profile: DPI1 and DPI2 centre positions, font and outline', () => {
  const { host, H, G } = env();
  const timers = timersAt(150);
  assert.equal(timers.length, 4);
  const expected1 = [[2306, 1304], [2339, 1267.5], [2388, 1219], [2426, 1187]];
  const g1 = G.resolveGeometry(liveHud(), {}, { dpi: 1 });
  assert.equal(g1.source, 'measured');
  H.render(host, timers, g1);
  assert.equal(host.hidden, false);
  assert.equal(spans(host).length, 4);
  IDS.forEach((id, i) => {
    const n = byId(host, id);
    near(pxNum(n.style.left), expected1[i][0], `${id} left`);
    near(pxNum(n.style.top), expected1[i][1], `${id} top`);
    assert.equal(n.style.transform, 'translate(-50%, -50%)');
    near(pxNum(n.style.fontSize), 19, `${id} font`); // round(0.05 * 381)
    const sh = shadows(n);
    assert.equal(sh.length, 4);
    assert.deepEqual(sh.map(s => [s.x, s.y]), [[-1, -1], [1, -1], [-1, 1], [1, 1]]);
  });
  // Spans sind in stabiler ID-Reihenfolge im Host.
  assert.deepEqual(spans(host).map(n => n.dataset.relicId), IDS);

  const expected2 = [[1153, 652], [1169.5, 633.75], [1194, 609.5], [1213, 593.5]];
  const g2 = G.resolveGeometry(liveHud(), {}, { dpi: 2 });
  H.render(host, timers, g2);
  assert.equal(spans(host).length, 4);
  IDS.forEach((id, i) => {
    const n = byId(host, id);
    near(pxNum(n.style.left), expected2[i][0], `${id} left dpi2`);
    near(pxNum(n.style.top), expected2[i][1], `${id} top dpi2`);
    near(pxNum(n.style.fontSize), 9.5, `${id} font dpi2`);
    assert.deepEqual(shadows(n).map(s => [s.x, s.y]), [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]]);
  });
  // Nichtquadratisch (381 x 383): x und y skalieren getrennt, kein +12.
  assert.equal(g1.physical.width, 381);
  assert.equal(g1.physical.height, 383);
});

// ---------------------------------------------------------------- 7
test('7 user profile wins; same key with negative client origin is identical; missing anchor draws nothing; flip without profile clears', () => {
  const { host, H, G } = env();
  const cal = { [MEASURED_KEY]: { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { 'heal:1': { x: 0.25, y: 0.75 } } } };
  const timers = timersAt(150);
  const l = liveHud();
  const g1 = G.resolveGeometry(l, cal, { dpi: 1 });
  assert.equal(g1.source, 'user');
  H.render(host, timers, g1);
  assert.deepEqual(spans(host).map(n => n.dataset.relicId), ['heal:1']); // heal:2..4 fehlen im Nutzerprofil
  let n = byId(host, 'heal:1');
  near(pxNum(n.style.left), 150);
  near(pxNum(n.style.top), 250);
  near(pxNum(n.style.fontSize), 10);
  assert.equal(n.style.transform, 'translate(-50%, -50%)');
  assert.equal(host.hidden, false);
  // Das exakte Messprofil wird nicht hineingemischt: nirgends ein Messprofilpunkt.
  assert.equal(byId(host, 'heal:2'), undefined);

  H.render(host, timers, G.resolveGeometry(l, cal, { dpi: 2 }));
  n = byId(host, 'heal:1');
  near(pxNum(n.style.left), 75);
  near(pxNum(n.style.top), 125);
  near(pxNum(n.style.fontSize), 5);
  assert.deepEqual(shadows(n).map(s => [s.x, s.y]), [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]]);

  // Negativer Clientdesktopursprung: derselbe Key, dieselben clientlokalen Werte.
  const shifted = liveHud({}, { gameClientRectPx: { x: -1920, y: -200, width: 2560, height: 1440 } });
  assert.equal(G.layoutKey(shifted), MEASURED_KEY);
  H.render(host, timers, G.resolveGeometry(shifted, cal, { dpi: 1 }));
  n = byId(host, 'heal:1');
  near(pxNum(n.style.left), 150);
  near(pxNum(n.style.top), 250);

  // Anderer Key (Flip) ohne Profil: Geometrie null -> Host leer und versteckt, kein Spiegeln.
  const flipped = liveHud({}, { flipMinimap: true });
  const gFlip = G.resolveGeometry(flipped, {}, { dpi: 1 });
  assert.equal(gFlip, null);
  H.render(host, timers, gFlip);
  assert.equal(spans(host).length, 0);
  assert.equal(host.hidden, true);
  // Kein Mirror x -> 1-x: mit Nutzerprofil für den Flip-Key bleibt der Anker ungespiegelt.
  const flipKey = G.layoutKey(flipped);
  const calFlip = { [flipKey]: { rect: { x: 100, y: 100, width: 200, height: 200 }, anchors: { 'heal:1': { x: 0.25, y: 0.75 } } } };
  H.render(host, timers, G.resolveGeometry(flipped, calFlip, { dpi: 1 }));
  near(pxNum(byId(host, 'heal:1').style.left), 150);
});

// ---------------------------------------------------------------- 8
test('8 style: 14px at physical 280, colours, exactly four black shadows, no decoration, capture provenance', () => {
  const { host, H, G } = env();
  const cal = { [MEASURED_KEY]: { rect: { x: 10, y: 10, width: 280, height: 280 },
    anchors: { 'heal:1': { x: 0.5, y: 0.5 }, 'heal:2': { x: 0.2, y: 0.2 } } } };
  const g = G.resolveGeometry(liveHud(), cal, { dpi: 1 });
  assert.equal(g.physical.width, 280);
  // heal:2: pickup 80 -> Deadline 172.5 -> Rest 29 bei Uhr 143.5 (gold); heal:1: Rest 59 (normal).
  const t2 = plain(M.model(snap([row('heal:1', 110), row('heal:2', 80)]), liveAt(143.5)));
  assert.equal(t2.length, 2);
  assert.deepEqual(t2.map(t => [t.id, t.seconds, t.color]), [['heal:1', 59, '#E2E4E9'], ['heal:2', 29, '#F0BD69']]);
  H.render(host, t2, g);
  const a = byId(host, 'heal:1'), b = byId(host, 'heal:2');
  for (const n of [a, b]) {
    near(pxNum(n.style.fontSize), 14);
    assert.equal(n.style.fontFamily, 'Consolas, monospace');
    assert.equal(n.style.fontWeight, '400');
    assert.equal(n.style.position, 'absolute');
    assert.equal(n.style.display, 'block');
    assert.equal(n.style.whiteSpace, 'nowrap');
    assert.equal(n.style.lineHeight, '1');
    assert.equal(n.style.textAlign, 'center');
    assert.equal(n.style.pointerEvents, 'none');
    for (const prop of ['padding', 'border', 'background', 'backgroundColor', 'borderRadius', 'animation', 'transition',
      'webkitTextStroke', 'boxShadow', 'outline', 'width', 'height', 'filter']) {
      assert.equal(n.style[prop] || '', '', prop);
    }
    const sh = shadows(n);
    assert.equal(sh.length, 4);
    for (const s of sh) { assert.ok(/^(#000000|#000|rgb\(0, 0, 0\))$/.test(s.color), s.color); assert.equal(Math.abs(s.x), 1); assert.equal(Math.abs(s.y), 1); }
    assert.deepEqual(sh.map(s => [s.x, s.y]).sort(), [[-1, -1], [-1, 1], [1, -1], [1, 1]].sort());
    assert.equal(n.dataset.source, 'capture');
    assert.equal(n.dataset.assumption, 'wiki-beam-2.5s');
    assert.equal(n.children.length, 0);
    assert.equal(n.className, 'aram-heal-timer');
  }
  assert.equal(a.textContent, '59');
  assert.equal(b.textContent, '29');
  assert.equal(a.style.color, hexToRgb('#E2E4E9'));
  assert.equal(b.style.color, hexToRgb('#F0BD69'));
  // Grenze 30 normal.
  const t30 = plain(M.model(snap([row('heal:1', 80)]), liveAt(142.5)));
  assert.equal(t30[0].seconds, 30);
  H.render(host, t30, g);
  assert.equal(byId(host, 'heal:1').style.color, hexToRgb('#E2E4E9'));
  // Keine OP.GG-/Blitzfont-Behauptung, keine OP.GG-Blau/Rot-Farben im Quelltext.
  for (const forbidden of [/#(?:0b|1e|3b|4a)[0-9a-f]{4}\b/i, /\bred\b/i, /\bblue\b/i, /extrahiert/i]) {
    assert.doesNotMatch(healSource.split('\n').filter(line => !/^\s*\/\//.test(line)).join('\n'), forbidden);
  }
  // Der Herkunftskommentar ist im Quelltext umbrochen; Zeilenumbruch samt `//` wird normalisiert.
  const flatSource = healSource.replace(/\s*\n\s*\/\/\s*/g, ' ');
  assert.match(flatSource, /Blitz-Legacy-Zahlstil nach spec-aram-heal\.md §7\/9: ceil, Sekunden unter 60, vier diagonale physische 1px-Schatten\. Schriftfamilie Companion-Fallback; die sichtbare Datenquelle und Anker stammen nicht aus Blitz-Speicher\./);
});

// ---------------------------------------------------------------- 9
test('9 render: idempotent, clears on any loss, ignores a missing host, rejects corrupt rows, uses textContent', () => {
  const { w, host, H, G } = env();
  const g = G.resolveGeometry(liveHud(), {}, { dpi: 1 });
  const timers = timersAt(150);
  H.render(host, timers, g);
  H.render(host, timers, g);
  assert.equal(spans(host).length, 4);
  for (const id of IDS) assert.equal(spans(host).filter(n => n.dataset.relicId === id).length, 1, id);
  const firstNode = byId(host, 'heal:1');
  H.render(host, timers, g);
  assert.equal(byId(host, 'heal:1'), firstNode); // keyed Abgleich, keine Neuerzeugung

  // Label-/Farbwechsel aktualisieren denselben Span.
  // Uhr 173.5: heal:1 (Deadline 202.5) hat Rest 29 -> "29" in Gold.
  H.render(host, timersAt(173.5), g);
  assert.equal(byId(host, 'heal:1'), firstNode);
  assert.equal(firstNode.textContent, '29');
  assert.equal(firstNode.style.color, hexToRgb('#F0BD69'));

  // Fremde Hostgeschwister bleiben unangetastet.
  const foreign = w.document.createElement('i');
  foreign.className = 'other';
  host.appendChild(foreign);
  H.render(host, timers, g);
  assert.equal(foreign.parentNode, host);
  assert.equal(spans(host).length, 4);

  // Entfernen einzelner Zeilen entfernt nur deren Span.
  H.render(host, timers.filter(t => t.id !== 'heal:2'), g);
  assert.deepEqual(spans(host).map(n => n.dataset.relicId), ['heal:1', 'heal:3', 'heal:4']);

  // Verlust von Modell/Geometrie/Quelle/DPI/Anker leert alte Spans und versteckt den Host.
  const base = g;
  const clone = x => JSON.parse(JSON.stringify(x));
  const losses = {
    'empty model': [[], base], 'non-array model': [null, base], 'geometry null': [timers, null], 'geometry undefined': [timers, undefined],
    'source formula': [timers, { ...clone(base), source: 'formula' }],
    'dpi ratio mismatch': [timers, { ...clone(base), css: { ...clone(base).css, height: base.css.height * 1.01 } }],
    'zero css width': [timers, { ...clone(base), css: { ...clone(base).css, width: 0 } }],
    'negative physical height': [timers, { ...clone(base), physical: { ...clone(base).physical, height: -1 } }],
    'NaN css x': [timers, { ...clone(base), css: { ...clone(base).css, x: NaN } }],
    'anchors missing': [timers, { ...clone(base), anchors: undefined }],
  };
  for (const [name, [t, geo]] of Object.entries(losses)) {
    H.render(host, timersAt(150), base);
    assert.equal(spans(host).length, 4, `${name} precondition`);
    H.render(host, t, geo);
    assert.equal(spans(host).length, 0, name);
    assert.equal(host.hidden, true, name);
    assert.equal(foreign.parentNode, host, `${name} foreign`);
  }
  // Ungültiger Anker: nur diese ID entfällt (kein Formel-/Messfallback).
  const badAnchor = clone(base);
  badAnchor.anchors['heal:2'] = { x: 2, y: 0.5 };
  badAnchor.anchors['heal:3'] = { x: NaN, y: 0.5 };
  delete badAnchor.anchors['heal:4'];
  H.render(host, timers, badAnchor);
  assert.deepEqual(spans(host).map(n => n.dataset.relicId), ['heal:1']);
  assert.equal(host.hidden, false);

  // Beschädigte Fremdzeilen werden nicht gezeichnet; Label per textContent.
  const ok = timersAt(150)[0];
  const corrupt = [
    { ...ok, id: 'heal:9' }, { ...ok, id: 'blue:front' }, { ...ok, remaining: NaN }, { ...ok, remaining: 0 }, { ...ok, remaining: -1 },
    { ...ok, seconds: 0 }, { ...ok, seconds: Infinity }, { ...ok, seconds: 93.5 }, { ...ok, color: '#FF0000' },
    { ...ok, color: undefined }, { ...ok, label: undefined }, { ...ok, label: '' }, { ...ok, label: '0:00' },
    { ...ok, label: '<img src=x onerror=alert(1)>' }, { ...ok, assumption: null }, null, 'x', 7,
  ];
  for (const c of corrupt) {
    H.render(host, [c], g);
    assert.equal(spans(host).length, 0, JSON.stringify(c));
    assert.equal(host.hidden, true);
  }
  assert.equal(host.querySelector('img'), null);
  // Doppelte Modellzeile derselben ID: widersprüchlich, nichts gezeichnet.
  H.render(host, [ok, ok], g);
  assert.equal(spans(host).length, 0);
  H.render(host, [ok], g);
  assert.equal(spans(host).length, 1);
  assert.equal(spans(host)[0].textContent, '53'); // pickup 110, Uhr 150 -> Rest 52.5 -> ceil 53
  assert.equal(spans(host)[0].children.length, 0);

  // Fehlender Host: kein Wurf, keine Seiteneffekte.
  for (const bad of [null, undefined, 0, '', {}, 'host']) assert.doesNotThrow(() => H.render(bad, timers, g));
  assert.equal(spans(host).length, 1);
});
