import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { JSDOM } from 'jsdom';
import { readFileSync } from 'node:fs';
const source = readFileSync(new URL('../augment-selection.js', import.meta.url), 'utf8');
const controlSource = readFileSync(new URL('../overlay-control.js', import.meta.url), 'utf8');
const domSource = readFileSync(new URL('../dom.js', import.meta.url), 'utf8');
// Echte Overlay-Abhängigkeiten in Bootreihenfolge (ui/storage.js ENTRYPOINTS.overlay).
const overlayDeps = ['minimap-geometry.js', 'minimap-timers.js', 'item-diff.js', 'ward-counter.js', 'inhibitor-timers.js', 'aram-heal-timers.js', 'jungle-route.js']
  .map(name => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8'));
function loadOverlay(win, overlay) { win.eval(domSource); for (const dep of overlayDeps) win.eval(dep); win.eval(overlay); }
function setup() {
  let time = 0;
  const timers = new Map(); let id = 0;
  const context = vm.createContext({ window: {}, performance: { now: () => time }, setTimeout, clearTimeout });
  vm.runInContext(source, context);
  const client = context.window.AugmentSelection.create({ now: () => time, wallNow: () => 1000 + time / 1000, schedule(fn, delay) { timers.set(++id, { fn, at: time + delay }); return id; }, cancel(id) { timers.delete(id); } });
  return { client, cardAnchor: context.window.AugmentSelection.cardAnchor, advance(ms) { time += ms; for (const [id, t] of [...timers]) if (t.at <= time) { timers.delete(id); t.fn(); } }, timers };
}
function snap(extra = {}) {
  const rating = { metadataSchema: 3, sourcePopulation: 'champion-mode', evaluatedAtUnixSeconds: 1000,
    retrievedAtUnixSeconds: 1000, sourceGeneratedAtUnixSeconds: 900, sourceMaxAgeSeconds: 172800,
    ttlSeconds: 3600, dataVersion: 'fixture', modeVariant: null, sourceVariant: null, sourcePatch: '16.20',
    sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=84',
    applicability: 'base-only', status: 'available', label: 'S', provider: 'blitz.gg', scale: 'S/A/B/C/D', championId: 84, mode: 'mayhem', scope: 'champion',
    // Testlokale Darstellungswerte (T2.7-Felder), keine behaupteten Anbieterantworten.
    tierId: 1, pickRate: null };
  return { schemaVersion: 1, generation: 1, revision: 1, matchSessionId: 'm', offerId: 'offer1', offerRevision: 1, ratingRevision: 0, championId: 84, mode: 'mayhem', modeVariant: 'standard', phase: 'pending_visible', dialogVisibility: 'visible', gameForeground: true, gameMinimized: false, evidenceTtlMs: 1200, freshnessAgeMs: 0, visibilityAgeMs: 0, identityAgeMs: 0, geometry: { coordinateSpace: 'capture_px', captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: -1920, y: 0, width: 1920, height: 1080 } }, choices: [0, 1, 2].map(slot => ({ slot, key: `id${slot}`, localizedName: `Card ${slot}`, identityConfidence: 1, cardRectPx: { x: 200 + slot * 300, y: 100, width: 200, height: 400 }, rating: { ...rating } })), ...extra };
}

test('native master clears choices and permits only a fresh generation after enabling again', () => {
  const { client } = setup();
  client.accept(snap());
  assert.equal(typeof client.setEnabled, 'function');
  client.setEnabled(false);
  assert.equal(client.get(), null);
  client.accept(snap({ revision: 20 }));
  assert.equal(client.isVisible(), false);
  client.setEnabled(true);
  client.accept(snap({ revision: 21 }));
  assert.equal(client.isVisible(), false);
  client.accept(snap({ generation: 2 }));
  assert.equal(client.isVisible(), true);
});

test('a new visible generation arriving before master-on accepts its next fresh revision', () => {
  const { client } = setup();
  client.accept(snap({ revision: 200 }));
  client.setEnabled(false);
  client.accept(snap({ generation: 2, revision: 1, phase: 'idle', matchSessionId: null, choices: [], geometry: null }));
  client.accept(snap({ generation: 3, revision: 1 }));
  assert.equal(client.get(), null);
  client.setEnabled(true);
  assert.equal(client.isVisible(), false, 'enabling never replays buffered choices');
  assert.equal(client.accept(snap({ generation: 2, revision: 2 })), false, 'the ended generation stays blocked');
  assert.equal(client.accept(snap({ generation: 3, revision: 1 })), false, 'the buffered observation is not new evidence');
  assert.equal(client.accept(snap({ generation: 3, revision: 2 })), true);
  assert.equal(client.isVisible(), true);
});

test('idle from a newly started session is not mistaken for the stopped session', () => {
  const { client } = setup();
  client.accept(snap());
  client.setEnabled(false);
  client.accept(snap({ generation: 2, phase: 'idle', matchSessionId: null, choices: [], geometry: null }));
  client.accept(snap({ generation: 3, phase: 'idle', choices: [], geometry: null }));
  client.setEnabled(true);
  assert.equal(client.accept(snap({ generation: 3, revision: 2 })), true);
  assert.equal(client.isVisible(), true);
});

test('uncertain collapse retains offer through TTL and reopens only on fresh visible geometry', () => {
  const { client, advance } = setup();
  client.accept(snap());
  client.accept(snap({ revision: 2, phase: 'pending_hidden', dialogVisibility: 'unknown', geometry: null, uncertaintyReason: 'cards_not_visible' }));
  advance(10000);
  assert.equal(client.isOpen(), true);
  assert.equal(client.isVisible(), false);
  client.accept(snap({ revision: 3 }));
  assert.equal(client.get().offerId, 'offer1');
  assert.equal(client.isVisible(), true);
  client.accept(snap({ revision: 4, phase: 'resolved', choices: [] }));
  assert.equal(client.isOpen(), false);
});
test('unknown live variant admits a proven champion-mode basis population', () => {
  const { client } = setup();
  const snapshot = snap({ modeVariant: null });
  snapshot.choices.forEach(choice => { choice.rating.modeVariant = null; choice.rating.sourceVariant = null; });
  assert.equal(client.accept(snapshot), true);
  assert.equal(client.isOpen(), true);
  assert.equal(client.isVisible(), true);
  assert.deepEqual(Array.from(client.get().choices, choice => choice.localizedName), ['Card 0', 'Card 1', 'Card 2']);
  assert.deepEqual(Array.from(client.get().choices, choice => client.rating(choice)), ['S', 'S', 'S']);
});

test('Arena, Bravery and Custom Mayhem admit proven mode-wide basis tiers without inventing variants', () => {
  for (const queueId of [1700, 1710, 1740, 2400, 3270]) {
    const { client } = setup();
    const snapshot = snap({ mode: [2400, 3270].includes(queueId) ? 'mayhem' : 'arena', modeVariant: null, queueId });
    const sourceUrl = 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/' + (snapshot.mode === 'arena' ? 'arena' : 'aram_mayhem') + '_augments';
    Object.assign(snapshot.choices[0].rating, { mode: snapshot.mode, scope: 'mode', sourcePopulation: 'mode', sourceUrl, championId: null, modeVariant: null, sourceVariant: null });
    snapshot.choices[1].rating = null;
    snapshot.choices[2].rating = null;
    client.accept(snapshot);
    assert.equal(client.rating(client.get().choices[0]), 'S');
    const foreign = snap({ mode: snapshot.mode, modeVariant: null, queueId, generation: 2 });
    Object.assign(foreign.choices[0].rating, { mode: snapshot.mode, scope: 'mode', sourcePopulation: 'mode', sourceUrl, championId: null, modeVariant: null, sourceVariant: 'standard' });
    foreign.choices[1].rating = null;
    foreign.choices[2].rating = null;
    client.accept(foreign);
    assert.equal(client.rating(client.get().choices[0]), '–');
  }
});

test('mode-wide scope stays distinct and missing provenance or foreign variants are unrated', () => {
  const { client } = setup(); const s = snap();
  Object.assign(s.choices[0].rating, { scope: 'mode', sourcePopulation: 'mode', championId: null, sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments' });
  s.choices[1].rating.modeVariant = 'bravery';
  delete s.choices[2].rating.dataVersion;
  client.accept(s);
  assert.equal(client.rating(client.get().choices[0]), 'S');
  assert.equal(client.get().choices[0].rating.championId, null);
  assert.equal(client.rating(client.get().choices[1]), '–');
  assert.equal(client.rating(client.get().choices[2]), '–');
});
test('unknown scale labels, rarity labels and expired sources never become performance tiers', () => {
  for (const mutate of [r => { r.label = 'gold'; }, r => { r.label = 'S+'; }, r => { r.ttlSeconds = 0; }, r => { r.evaluatedAtUnixSeconds = 1001; }, r => { r.evaluatedAtUnixSeconds = 0; r.ttlSeconds = 100; }]) {
    const { client } = setup(); const s = snap(); mutate(s.choices[0].rating); client.accept(s);
    assert.equal(client.rating(client.get().choices[0]), '–');
  }
});
test('reroll cannot render a rating through a saved choice from an older revision', () => {
  const { client } = setup(); client.accept(snap()); const old = client.get().choices[0];
  const next = snap({ revision: 2, offerRevision: 2 });
  next.choices[0].key = 'replacement'; next.choices[0].rating = null;
  client.accept(next);
  assert.equal(client.rating(old), '–');
  assert.equal(client.rating(client.get().choices[0]), '–');
});
test('same generation cannot silently switch champion or session', () => {
  const { client } = setup(); client.accept(snap());
  client.accept(snap({ revision: 2, championId: 222 }));
  assert.equal(client.isVisible(), false);
  client.accept(snap({ generation: 2, revision: 1, championId: 222, matchSessionId: 'next' }));
  assert.equal(client.get().championId, 222);
  assert.equal(client.isVisible(), true);
});
test('capture coordinates convert to client then monitor CSS pixels independently of game DPI', () => {
  const { cardAnchor } = setup(); const s = snap();
  s.geometry.gameClientRectPx = { x: -2560, y: 120, width: 2560, height: 1440 };
  const position = cardAnchor(s, s.choices[0], { x: -2560, y: 0, scale: 1.5 });
  assert.equal(position.left, 400 / 1.5);
  assert.equal(position.top, (120 + 100 * 1440 / 1080) / 1.5);
  assert.equal(cardAnchor(s, s.choices[0], { x: 0, y: 0, scale: 0 }), null);
});

// Test-lokaler Caller wie ihn T2.9 in overlay.js verdrahtet: echtes Overlay-HTML/CSS,
// echtes dom.js und augment-selection.js, aber kein overlay.js (dort bleibt der alte Pfad).
function badgeHarness(translations = {}) {
  const html = readFileSync(new URL('../overlay.html', import.meta.url), 'utf8');
  const dom = new JSDOM(html, { runScripts: 'outside-only', pretendToBeVisual: true });
  const win = dom.window;
  const copy = { 'overlay.augments.badgeChampion': 'Champion', 'overlay.augments.badgeForChampion': 'For {champion}',
    'overlay.augments.badgeGeneral': 'General', 'overlay.augments.pickRate': 'Pick Rate', ...translations };
  win.eval(domSource); win.eval(source);
  const client = win.AugmentSelection.create({ wallNow: () => 1000 });
  const layer = win.document.getElementById('augment-badges');
  const origin = { x: 0, y: 0, scale: 1 }, viewport = { width: 1920, height: 1080 };
  const render = (snapshot, tr = key => copy[key] || key) => {
    layer.replaceChildren(...snapshot.choices.map(choice => win.AugmentSelection.renderBadge(snapshot, choice,
      { origin, viewport, ratingLabel: value => client.rating(value), t: tr })).filter(Boolean));
    return layer;
  };
  return { win, client, layer, render, origin, viewport, copy };
}
function arenaSnap(rating = {}, extra = {}) {
  const s = snap({ mode: 'arena', queueId: 1700, championName: 'Aatrox', geometry: { coordinateSpace: 'capture_px', captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 } }, ...extra });
  s.choices.forEach(c => Object.assign(c.rating, { mode: 'arena', sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=84', pickRate: 0.09594457988939763, tierId: 1 }, rating));
  return s;
}
const lines = layer => Array.from(layer.querySelectorAll('.aug-badge'), b => Array.from(b.querySelectorAll('.aug-badge-copy > span'), n => n.textContent));
const PR = 'span.aug-badge-pick-rate-value';

test('renderBadge draws two slot-correct clickthrough badges and nothing for an unrated slot', () => {
  const { win, client, layer, render } = badgeHarness();
  const s = snap({ championName: 'Akali', geometry: { coordinateSpace: 'capture_px', captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 } } });
  s.choices[1].rating = null;
  Object.assign(s.choices[2].rating, { scope: 'mode', championId: null, sourcePopulation: 'mode', sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments' });
  client.accept(s);
  try {
    render(client.get());
    assert.equal(layer.children.length, 2, 'unrated Slot 1 yields no plate');
    assert.deepEqual(Array.from(layer.children, b => b.dataset.slot), ['0', '2']);
    assert.deepEqual(lines(layer), [['For Akali', 'Blitz'], ['General', 'Blitz']]);
    assert.equal(layer.querySelector('.unrated'), null);
    assert.equal(layer.textContent.includes('–'), false);
    assert.equal(layer.textContent.includes('Unrated'), false);
    assert.equal(win.getComputedStyle(layer).pointerEvents, 'none');
    assert.equal(layer.querySelector('input,button,a'), null);
    assert.equal(layer.textContent.includes('winRate'), false);
    assert.equal(layer.textContent.includes('Card 0'), false, 'the game already displays the augment name');
    // jsdom löst var() nicht auf; die vom Renderer gesetzten Maße sind der Vertrag.
    assert.equal(layer.children[0].style.getPropertyValue('--aug-tier-font'), '23px');
    assert.equal(layer.children[0].style.getPropertyValue('--aug-icon'), '23px');
    assert.equal(layer.querySelectorAll('.aug-badge-pick-rate').length, 0, 'Mayhem has no pick rate');
    const first = layer.children[0];
    assert.equal(first.className, 'aug-badge');
    assert.equal(first.dataset.tier, 'S'); assert.equal(first.dataset.mode, 'mayhem');
    assert.equal(first.querySelector('.aug-badge-tier').className, 'aug-badge-tier tier-badge t-S');
    assert.equal(first.style.maxWidth, '184px');
    assert.equal(first.style.left, '300px'); assert.equal(first.style.top, '430.49px');
    assert.equal(first.style.getPropertyValue('--aug-pad'), '11.27px');
    assert.equal(first.style.getPropertyValue('--aug-gap'), '8.05px');
    assert.equal(first.style.getPropertyValue('--aug-context-font'), '10px');
    assert.equal(first.style.getPropertyValue('--aug-source-font'), '10px');
  } finally { win.close(); }
});

test('renderBadge returns null without DOM when the consumer label is unusable', () => {
  const { win, client } = badgeHarness();
  client.accept(snap());
  const s = client.get(), choice = s.choices[0];
  try {
    const opts = { origin: { x: 0, y: 0, scale: 1 }, viewport: { width: 1920, height: 1080 } };
    const created = [];
    const original = win.document.createElement.bind(win.document);
    win.document.createElement = tag => { created.push(tag); return original(tag); };
    for (const ratingLabel of [undefined, 'S', value => '–', value => 's', value => 'S+', value => null, value => undefined]) {
      assert.equal(win.AugmentSelection.renderBadge(s, choice, { ...opts, ratingLabel }), null);
    }
    assert.equal(win.AugmentSelection.renderBadge(s, choice), null);
    for (const rating of [null, undefined]) {
      assert.equal(win.AugmentSelection.renderBadge(s, { ...choice, rating }, { ...opts, ratingLabel: () => 'S' }), null);
    }
    assert.equal(created.length, 0, 'no element is created before the label is validated');
    // Echter Consumer: alte Choice nach Reroll darf kein Badge mehr legitimieren.
    const next = snap({ revision: 2, offerRevision: 2 });
    next.choices[0].key = 'replacement'; next.choices[0].rating = null;
    client.accept(next);
    assert.equal(win.AugmentSelection.renderBadge(client.get(), choice, { ...opts, ratingLabel: value => client.rating(value) }), null);
    // Layout null (Karte ohne Rechteck) ergibt ebenfalls null und keinen Ersatz.
    const noRect = client.get().choices[1];
    assert.equal(win.AugmentSelection.renderBadge({ ...client.get(), geometry: null }, noRect, { ...opts, ratingLabel: () => 'S' }), null);
    // Ein unbekanntes rohes rating.label darf nie als Ersatz dienen.
    assert.equal(win.AugmentSelection.renderBadge(client.get(), { ...noRect, rating: { ...noRect.rating, label: 'S' } }, { ...opts, ratingLabel: () => '–' }), null);
  } finally { win.close(); }
});

test('Arena champion rating shows Blitz scope on line one and the exact two-decimal pick rate on line two', () => {
  const { win, client, layer, render } = badgeHarness();
  client.accept(arenaSnap());
  try {
    render(client.get());
    assert.equal(layer.children.length, 3);
    assert.deepEqual(lines(layer)[0], ['Blitz · For Aatrox', 'Pick Rate 9.59%']);
    const row = layer.querySelector('.aug-badge-source.aug-badge-pick-rate');
    assert.equal(row.querySelector('.aug-badge-pick-rate-label').textContent, 'Pick Rate ');
    assert.equal(row.querySelector(PR).textContent, '9.59%');
    assert.equal(layer.querySelectorAll('.aug-badge-copy > span').length, 6, 'exactly two lines per plate');
    assert.equal(layer.textContent.includes('Card 0'), false);
    assert.equal(layer.textContent.includes('WR'), false);
    let revision = 2;
    for (const [pickRate, text] of [[0, '0.00%'], [1, '100.00%'], [0.5, '50.00%'], [0.0001, '0.01%']]) {
      client.accept(arenaSnap({ pickRate }, { revision: revision++ }));
      render(client.get());
      assert.equal(layer.querySelector(PR).textContent, text);
    }
    // Modusweite Ratings tragen nie eine Championpickrate, selbst mit eingesetztem Testwert.
    const general = arenaSnap({}, { revision: revision++ });
    Object.assign(general.choices[0].rating, { scope: 'mode', championId: null, sourcePopulation: 'mode', sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_augments' });
    client.accept(general); render(client.get());
    assert.deepEqual(lines(layer)[0], ['General', 'Blitz'], 'mode-wide scope never carries a champion pick rate');
    assert.equal(layer.children[0].querySelector('.aug-badge-pick-rate'), null);
    assert.deepEqual(lines(layer)[1], ['Blitz · For Aatrox', 'Pick Rate 9.59%']);
  } finally { win.close(); }
});

test('missing, invalid and out-of-range pick rates keep a valid tier plate without a pick-rate node', () => {
  const { win, client, layer, render } = badgeHarness();
  try {
    let revision = 2;
    for (const pickRate of [null, undefined, '0.1', true, NaN, Infinity, -Infinity, -0.01, 1.0001, {}, [0.1]]) {
      const s = arenaSnap({ pickRate }, { revision: revision++ });
      if (pickRate === undefined) s.choices.forEach(c => delete c.rating.pickRate);
      client.accept(s); render(client.get());
      assert.equal(layer.children.length, 3, String(pickRate));
      assert.deepEqual(lines(layer)[0], ['For Aatrox', 'Blitz'], String(pickRate));
      assert.equal(layer.querySelector('.aug-badge-pick-rate,.aug-badge-pick-rate-value,.aug-badge-pick-rate-label'), null);
      assert.equal(layer.textContent.includes('%'), false, '0% or unknown placeholders are not invented');
      assert.equal(layer.children[0].dataset.tier, 'S');
    }
    // Mayhem bleibt auch mit eingesetztem Testwert ohne PR.
    // (Neue Generation: der Consumer lässt in derselben Generation keinen Moduswechsel zu.)
    const mayhem = snap({ generation: 2, revision: 1, matchSessionId: 'mayhem-session', geometry: arenaSnap().geometry });
    mayhem.choices.forEach(c => { c.rating.pickRate = 0.09594457988939763; });
    client.accept(mayhem); render(client.get());
    assert.equal(layer.children.length, 3);
    assert.equal(layer.querySelector('.aug-badge-pick-rate'), null);
    assert.equal(layer.textContent.includes('%'), false);
    // Arena-Snapshot mit Mayhem-Rating (oder umgekehrt) fällt schon im Consumer aus; PR nie ohne Arena-Rating.
    const crossed = arenaSnap({}, { generation: 3, revision: 1, matchSessionId: 'arena-session' });
    crossed.choices[0].rating.mode = 'mayhem';
    client.accept(crossed); render(client.get());
    assert.deepEqual(Array.from(layer.children, b => b.dataset.slot), ['1', '2']);
  } finally { win.close(); }
});

test('only the pick-rate value is coloured and only by the numeric Blitz tier id', () => {
  const { win, client, layer, render } = badgeHarness();
  const colorOf = (rating, label = 'S') => {
    const s = arenaSnap({ ...rating, label }, { revision: ++colorOf.rev });
    if (!('tierId' in rating)) s.choices.forEach(c => delete c.rating.tierId);
    client.accept(s); render(client.get());
    return layer.querySelector(PR).style.color;
  };
  colorOf.rev = 1;
  const rgb = hex => `rgb(${[1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)).join(', ')})`;
  try {
    for (const tierId of [1, 2]) assert.equal(colorOf({ tierId }), rgb('#24E8CC'));
    assert.equal(colorOf({ tierId: 3 }), rgb('#BCC1C5'));
    for (const tierId of [4, 5]) assert.equal(colorOf({ tierId }), rgb('#FC5C5C'));
    // Widersprüchliche Testwerte beweisen die Bindung: Buchstabe S + 4 -> rot, S + null -> neutral, D + 1 -> türkis.
    assert.equal(colorOf({ tierId: 4 }, 'S'), rgb('#FC5C5C'));
    assert.equal(colorOf({ tierId: null }, 'S'), 'var(--fg, var(--text))');
    assert.equal(colorOf({ tierId: 1 }, 'D'), rgb('#24E8CC'));
    assert.equal(colorOf({ tierId: 5 }, 'S'), rgb('#FC5C5C'));
    for (const tierId of [null, undefined, '1', '4', 0, 6, 1.5, 2.5, -1, NaN, Infinity, true, [], {}]) {
      assert.equal(colorOf(tierId === undefined ? {} : { tierId }), 'var(--fg, var(--text))', String(tierId));
    }
    for (const letter of ['S', 'A', 'B', 'C', 'D']) assert.equal(colorOf({ tierId: 4 }, letter), rgb('#FC5C5C'), 'the letter never changes the colour');
    // Nur der Wert ist gefärbt: Tier, Plattenwurzel, Kontext, Zeile und Label bleiben unberührt.
    colorOf({ tierId: 4 });
    const badge = layer.children[0];
    assert.equal(badge.getAttribute('style').includes('color'), false);
    assert.equal(badge.querySelector('.aug-badge-tier').getAttribute('style'), null);
    assert.equal(badge.querySelector('.aug-badge-context').getAttribute('style'), null);
    assert.equal(badge.querySelector('.aug-badge-pick-rate-label').getAttribute('style'), null);
    assert.equal(badge.querySelector('.aug-badge-pick-rate').style.color, 'var(--fg, var(--text))');
    assert.equal(badge.querySelector('.aug-badge-tier').className, 'aug-badge-tier tier-badge t-S');
    assert.equal(badge.dataset.tier, 'S');
  } finally { win.close(); }
});

test('compact plates are tier-only through the existing CSS and never grow a third line', () => {
  const { win, client, layer, render } = badgeHarness();
  const s = arenaSnap();
  // 100 CSS-px Karte → maxWidth 84: eindeutig zwischen Mindestbreite 48.54
  // und compactThreshold 110.76, also nicht an der Grenze (120 wäre schon compact).
  s.choices.forEach(c => { c.cardRectPx.width = 100; });
  client.accept(s);
  try {
    render(client.get());
    assert.equal(layer.children.length, 3);
    for (const badge of layer.children) {
      assert.equal(badge.className, 'aug-badge aug-badge--compact');
      assert.equal(win.getComputedStyle(badge.querySelector('.aug-badge-copy')).display, 'none');
      assert.equal(badge.style.getPropertyValue('--aug-tier-font'), '23px');
      assert.equal(badge.querySelectorAll('.aug-badge-copy > span').length, 2);
      assert.equal(parseFloat(badge.style.maxWidth), 84);
      assert.equal(badge.querySelector('input,button,a'), null);
    }
  } finally { win.close(); }
});

test('all four translation sets render two lines; names and translations are text, never HTML', () => {
  const { win, client, layer, render } = badgeHarness();
  const sets = { en: ['Pick Rate', 'For {champion}'], de: ['Pickrate', 'Für {champion}'], es: ['Selección', 'Para {champion}'], ko: ['선택률', '{champion} 기준'] };
  const long = 'Aurelion Sol – deliberately long champion name for ellipsis';
  try {
    let revision = 2;
    for (const [lang, [pickRate, forChampion]] of Object.entries(sets)) {
      const tr = key => ({ 'overlay.augments.pickRate': pickRate, 'overlay.augments.badgeForChampion': forChampion })[key] || key;
      client.accept(arenaSnap({}, { revision: revision++, championName: long }));
      render(client.get(), tr);
      assert.deepEqual(lines(layer)[0], [`Blitz · ${forChampion.replace('{champion}', long)}`, `${pickRate} 9.59%`], lang);
      assert.equal(layer.querySelectorAll('.aug-badge-copy > span').length, 6);
    }
    client.accept(arenaSnap({}, { revision: revision++, championName: '  <img src=x onerror=alert(1)><b>Evil</b>  ' }));
    render(client.get());
    assert.equal(layer.querySelector('img,b'), null);
    assert.equal(layer.querySelector('.aug-badge-context').textContent, 'Blitz · For <img src=x onerror=alert(1)><b>Evil</b>');
    client.accept(arenaSnap({}, { revision: revision++, championName: '   ' }));
    render(client.get());
    assert.equal(layer.querySelector('.aug-badge-context').textContent, 'Blitz · Champion');
  } finally { win.close(); }
});

test('renderBadge falls back to I18N and then to keys, and loads without a document', () => {
  const context = vm.createContext({ window: {} });
  vm.runInContext(source, context);
  assert.equal(typeof context.window.AugmentSelection.renderBadge, 'function');
  const { win, client } = badgeHarness();
  try {
    client.accept(arenaSnap());
    const s = client.get();
    const opts = { origin: { x: 0, y: 0, scale: 1 }, viewport: { width: 1920, height: 1080 }, ratingLabel: value => client.rating(value) };
    const bare = win.AugmentSelection.renderBadge(s, s.choices[0], opts);
    assert.equal(bare.querySelector('.aug-badge-context').textContent, 'Blitz · overlay.augments.badgeForChampion'.replace('{champion}', 'Aatrox'));
    assert.equal(bare.querySelector('.aug-badge-pick-rate-label').textContent, 'overlay.augments.pickRate ');
    win.I18N = { t: key => key === 'overlay.augments.pickRate' ? 'Pickrate' : key === 'overlay.augments.badgeForChampion' ? 'Für {champion}' : key };
    const viaGlobal = win.AugmentSelection.renderBadge(s, s.choices[0], opts);
    assert.deepEqual(Array.from(viaGlobal.querySelectorAll('.aug-badge-copy > span'), n => n.textContent), ['Blitz · Für Aatrox', 'Pickrate 9.59%']);
  } finally { win.close(); }
});

for (const manifestState of ['available', 'stale']) {
test(`long-lived overlay retries unavailable and stale items with ${manifestState} manifest only after backoff`, async () => {
  const html = readFileSync(new URL('../overlay.html', import.meta.url), 'utf8');
  const overlay = readFileSync(new URL('../overlay.js', import.meta.url), 'utf8');
  const dom = new JSDOM(html, { runScripts: 'outside-only', pretendToBeVisual: true });
  const win = dom.window;
  let clock = 10_000, calls = 0;
  const handlers = new Map();
  win.Date.now = () => clock;
  win.LolData = { load(onReady) { calls++; if (calls === 2) { this.items = { 3074: {} }; this.version = '16.18.1'; this.itemStatus = { state: 'stale' }; this.versionStatus = { state: manifestState }; this._versionNextCheck = clock + 60_000; this._itemFailedKey = '16.18.1:en_US'; this._itemFailedUntil = clock + 60_000; this._itemNextCheck = clock + 6 * 60 * 60_000; } else if (calls > 2) { this._itemFailedKey = null; this.itemStatus = { state: 'available' }; this.versionStatus = { state: 'available' }; onReady?.(); } },
    items: null, itemStatus: { state: 'unavailable' }, _versionNextCheck: clock + 60_000, _itemFailedUntil: clock + 60_000,
    REVALIDATE_BACKOFF_MS: 60_000, OVERLAY_PANELS: [], readJSON: () => ({}), requestedLocale: () => 'en_US', getMayhemEnabled: () => false,
    getItemProgressEnabled: () => false, getSkillsEnabled: () => false,
    getItemDiffEnabled: () => false, getTimersEnabled: () => false, getInhibitorsEnabled: () => false, getWardsEnabled: () => false, getJungleRouteEnabled: () => false };
  win.AppStorage = { addEventListener() {}, getItem: () => null };
  win.I18N = { t: key => key };
  win.__TAURI__ = { event: { listen: async (name, fn) => { handlers.set(name, fn); return () => {}; } },
    core: { invoke: async () => null }, window: { getCurrentWindow: () => ({ innerPosition: async () => ({ x: 0, y: 0 }), scaleFactor: async () => 1 }) } };
  try {
    win.eval(controlSource); win.overlayControl.accept({ enabled: true, revision: 0 }); win.eval(source); loadOverlay(win, overlay);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(calls, 1, 'startup request');
    const live = handlers.get('live');
    assert.ok(live);
    const payload = { inGame: true, champion: 'Ahri', gameMode: 'CLASSIC', queueId: 420, gold: 100, items: [], gameTime: 50 };
    live({ payload });
    assert.equal(calls, 1, 'live event before cooldown must not retry');
    clock += 60_001;
    live({ payload });
    assert.equal(calls, 2, 'one retry after cooldown');
    live({ payload });
    assert.equal(calls, 2, 'failed refresh stays backed off');
    clock += 60_001;
    live({ payload });
    assert.equal(calls, 3, 'stale item evidence recovers after cooldown');
    live({ payload });
    assert.equal(calls, 3, 'healthy item data stops retrying');
  } finally { win.dispatchEvent(new win.Event('pagehide')); win.close(); }
});
}

test('overlay does not let the previous item key cooldown block a new patch', async () => {
  const html = readFileSync(new URL('../overlay.html', import.meta.url), 'utf8');
  const overlay = readFileSync(new URL('../overlay.js', import.meta.url), 'utf8');
  const dom = new JSDOM(html, { runScripts: 'outside-only', pretendToBeVisual: true });
  const win = dom.window; const handlers = new Map();
  let clock = 10_000, calls = 0;
  win.Date.now = () => clock;
  win.LolData = {
    load() { calls++; }, items: { 3074: {} }, version: '16.19.1',
    itemStatus: { state: 'stale' }, versionStatus: { state: 'available' },
    _itemFailedKey: '16.18.1:en_US', _itemFailedUntil: clock + 30 * 60_000,
    REVALIDATE_BACKOFF_MS: 60_000, OVERLAY_PANELS: [], readJSON: () => ({}),
    requestedLocale: () => 'en_US', getMayhemEnabled: () => false, getItemProgressEnabled: () => false,
    getSkillsEnabled: () => false, getItemDiffEnabled: () => false,
    getTimersEnabled: () => false, getInhibitorsEnabled: () => false, getWardsEnabled: () => false, getJungleRouteEnabled: () => false,
  };
  win.AppStorage = { addEventListener() {}, getItem: () => null };
  win.I18N = { t: key => key };
  win.__TAURI__ = { event: { listen: async (name, fn) => { handlers.set(name, fn); return () => {}; } },
    core: { invoke: async () => null }, window: { getCurrentWindow: () => ({ innerPosition: async () => ({ x: 0, y: 0 }), scaleFactor: async () => 1 }) } };
  try {
    win.eval(controlSource); win.overlayControl.accept({ enabled: true, revision: 0 }); win.eval(source); loadOverlay(win, overlay);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(calls, 1, 'startup load');
    clock += 60_001;
    const live = handlers.get('live');
    assert.ok(live);
    live({ payload: { inGame: true, gameMode: 'CLASSIC', queueId: 420, team: null } });
    assert.equal(calls, 2, 'new patch is not held by old key Retry-After');
  } finally { win.dispatchEvent(new win.Event('pagehide')); win.close(); }
});

test('no current selection before confirmed snapshot', () => { const { client } = setup(); assert.equal(client.isOpen(), false); assert.equal(client.isVisible(), false); });
test('visible and hidden preserve left to right order but not overlay visibility', () => {
  const { client } = setup(); client.accept(snap()); assert.equal(client.isVisible(), true);
  client.accept(snap({ revision: 2, phase: 'pending_hidden', dialogVisibility: 'hidden', geometry: null, gameForeground: false }));
  assert.equal(client.isOpen(), true); assert.equal(client.isVisible(), false); assert.equal(client.get().choices[2].key, 'id2');
});
test('alt tab hides overlay without ending live selection', () => { const { client } = setup(); client.accept(snap({ gameForeground: false })); assert.equal(client.isVisible(), false); assert.equal(client.isOpen(), true); });
test('expired transport hides badges but does not invent a completed pick', () => { const { client, advance } = setup(); client.accept(snap()); const id = client.get().offerId; advance(1201); assert.equal(client.isVisible(), false); assert.equal(client.isOpen(), true); assert.equal(client.get().offerId, id); assert.equal(client.get().choices[0].key, 'id0'); assert.equal(client.get().geometry, null); });
test('same content higher revision renews evidence', () => { const { client, advance } = setup(); client.accept(snap()); advance(1000); client.accept(snap({ revision: 2 })); advance(1000); assert.equal(client.isOpen(), true); });
test('higher rating revision cannot renew old observation ages', () => { const { client, advance } = setup(); client.accept(snap()); advance(1000); client.accept(snap({ revision: 2, ratingRevision: 1, freshnessAgeMs: 1000, visibilityAgeMs: 1000 })); advance(201); assert.equal(client.isVisible(), false); assert.equal(client.isOpen(), true); });
test('terminal snapshot overrules late hydration and events', () => { const { client } = setup(); client.accept(snap({ revision: 5, phase: 'resolved', choices: [] })); assert.equal(client.accept(snap({ revision: 4 })), false); assert.equal(client.isOpen(), false); });
test('new generation accepts low revision and rejects older session', () => { const { client } = setup(); client.accept(snap({ revision: 50 })); client.accept(snap({ generation: 2, revision: 1 })); assert.equal(client.accept(snap({ revision: 51 })), false); assert.equal(client.get().generation, 2); });
test('invalid slots and out of frame rectangles fail closed', () => {
  for (const mutate of [s => { s.choices[2].slot = 1; }, s => { s.choices[0].cardRectPx.x = -1; }, s => { s.geometry.captureWidthPx = 1; }, s => { s.visibilityAgeMs = null; }]) {
    const { client } = setup(), s = snap(); mutate(s); client.accept(s); assert.equal(client.isOpen(), false);
  }
});
test('unknown identity and foreign rating never produce positive badge', () => { const { client } = setup(); const s = snap(); s.choices[0].key = ''; s.choices[1].rating.championId = 222; client.accept(s); assert.equal(client.rating(client.get().choices[0]), '–'); assert.equal(client.rating(client.get().choices[1]), '–'); assert.equal(client.rating(client.get().choices[2]), 'S'); });
test('listener registration completes before hydration and newer event wins', async () => {
  const { client } = setup(); let callback; let register; let resolveSnapshot; let invoked = false;
  const registration = new Promise(resolve => { register = resolve; });
  const started = client.connect(async (fn) => { callback = fn; await registration; return () => {}; }, () => { invoked = true; return new Promise(resolve => { resolveSnapshot = resolve; }); });
  assert.equal(invoked, false); register(); await new Promise(resolve => setImmediate(resolve));
  callback({ payload: snap({ revision: 9, phase: 'resolved', choices: [] }) }); resolveSnapshot(snap({ revision: 1 })); await started;
  assert.equal(client.isOpen(), false); assert.equal(client.get().revision, 9);
});
test('slow hydration discounts elapsed request time', async () => { const { client, advance } = setup(); await client.connect(async () => () => {}, async () => { advance(1300); return snap(); }); assert.equal(client.isVisible(), false); assert.equal(client.isOpen(), true); });
test('concurrent connect registers once and permits retry after failure', async () => {
  const { client } = setup(); let registrations = 0; let release;
  const subscribe = () => { registrations++; return new Promise(resolve => { release = resolve; }); };
  const a = client.connect(subscribe, async () => snap());
  const b = client.connect(subscribe, async () => snap());
  assert.equal(registrations, 1);
  release(() => {}); await Promise.all([a, b]); client.dispose();
  const other = setup().client;
  await assert.rejects(other.connect(async () => { throw new Error('offline'); }, async () => snap()));
  await other.connect(async () => () => {}, async () => snap());
  assert.equal(other.isOpen(), true);
});
test('wrong patch and mixed provider scales are not rendered as positive tiers', () => {
  const { client } = setup(); const s = snap({ gamePatch: '16.18' });
  s.choices[0].rating.sourcePatch = '16.17'; s.choices[1].rating.scale = '1-5';
  client.accept(s);
  for (const c of client.get().choices) assert.equal(client.rating(c), '–');
});
test('dispose cancels timers and pending registration', async () => { const { client, timers } = setup(); client.accept(snap()); let stop = 0; let release; const p = client.connect(() => new Promise(r => { release = r; }), () => { throw new Error('must not hydrate after dispose'); }); client.dispose(); release(() => { stop++; }); await p; assert.equal(stop, 1); assert.equal(timers.size, 0); assert.equal(client.get(), null); });
