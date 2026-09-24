import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { JSDOM } from 'jsdom';
import { readFileSync } from 'node:fs';
const source = readFileSync(new URL('../augment-selection.js', import.meta.url), 'utf8');
function setup() {
  let time = 0;
  const timers = new Map(); let id = 0;
  const context = vm.createContext({ window: {}, performance: { now: () => time }, setTimeout, clearTimeout });
  vm.runInContext(source, context);
  const client = context.window.AugmentSelection.create({ now: () => time, wallNow: () => 1000 + time / 1000, schedule(fn, delay) { timers.set(++id, { fn, at: time + delay }); return id; }, cancel(id) { timers.delete(id); } });
  return { client, cardAnchor: context.window.AugmentSelection.cardAnchor, advance(ms) { time += ms; for (const [id, t] of [...timers]) if (t.at <= time) { timers.delete(id); t.fn(); } }, timers };
}
function snap(extra = {}) {
  return { schemaVersion: 1, generation: 1, revision: 1, matchSessionId: 'm', offerId: 'offer1', offerRevision: 1, ratingRevision: 0, championId: 84, mode: 'mayhem', modeVariant: 'standard', phase: 'pending_visible', dialogVisibility: 'visible', gameForeground: true, gameMinimized: false, evidenceTtlMs: 1200, freshnessAgeMs: 0, visibilityAgeMs: 0, identityAgeMs: 0, geometry: { coordinateSpace: 'capture_px', captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: -1920, y: 0, width: 1920, height: 1080 } }, choices: [0, 1, 2].map(slot => ({ slot, key: `id${slot}`, localizedName: `Card ${slot}`, identityConfidence: 1, cardRectPx: { x: 200 + slot * 300, y: 100, width: 200, height: 400 }, rating: { evaluatedAtUnixSeconds: 1000, ttlSeconds: 3600, dataVersion: 'fixture', modeVariant: 'standard', sourceVariant: 'standard', applicability: 'base-only', status: 'available', label: 'S', provider: 'test-only', scale: 'S/A/B/C/D', championId: 84, mode: 'mayhem', scope: 'champion' } })), ...extra };
}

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
test('unknown variant preserves visible choices but cannot rate null against null', () => {
  const { client } = setup();
  const snapshot = snap({ modeVariant: null });
  snapshot.choices.forEach(choice => { choice.rating.modeVariant = null; choice.rating.sourceVariant = null; });
  assert.equal(client.accept(snapshot), true);
  assert.equal(client.isOpen(), true);
  assert.equal(client.isVisible(), true);
  assert.deepEqual(Array.from(client.get().choices, choice => choice.localizedName), ['Card 0', 'Card 1', 'Card 2']);
  assert.deepEqual(Array.from(client.get().choices, choice => client.rating(choice)), ['–', '–', '–']);
});

test('documented Arena and Mayhem queues admit explicit mode-wide tiers without inventing variants', () => {
  for (const queueId of [1700, 1710, 1740, 2400, 3270]) {
    const { client } = setup();
    const snapshot = snap({ mode: [2400, 3270].includes(queueId) ? 'mayhem' : 'arena', modeVariant: null, queueId });
    Object.assign(snapshot.choices[0].rating, { mode: snapshot.mode, scope: 'mode', championId: null, modeVariant: null, sourceVariant: null });
    snapshot.choices[1].rating = null;
    snapshot.choices[2].rating = null;
    client.accept(snapshot);
    assert.equal(client.rating(client.get().choices[0]), [1700, 1710, 2400].includes(queueId) ? 'S' : '–');
    const foreign = snap({ mode: snapshot.mode, modeVariant: null, queueId, generation: 2 });
    Object.assign(foreign.choices[0].rating, { mode: snapshot.mode, scope: 'mode', championId: null, modeVariant: null, sourceVariant: 'standard' });
    foreign.choices[1].rating = null;
    foreign.choices[2].rating = null;
    client.accept(foreign);
    assert.equal(client.rating(client.get().choices[0]), '–');
  }
});

test('mode-wide scope stays distinct and missing provenance or foreign variants are unrated', () => {
  const { client } = setup(); const s = snap();
  Object.assign(s.choices[0].rating, { scope: 'mode', championId: null });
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

test('overlay renders three clickthrough badges without a legacy list or requests', async () => {
  const html = readFileSync(new URL('../overlay.html', import.meta.url), 'utf8');
  const overlay = readFileSync(new URL('../overlay.js', import.meta.url), 'utf8');
  const dom = new JSDOM(html, { runScripts: 'outside-only', pretendToBeVisual: true });
  const win = dom.window; const handlers = new Map(); const calls = [];
  const snapshot = snap();
  snapshot.geometry.gameClientRectPx.x = 0;
  snapshot.choices.forEach(c => { c.rating.evaluatedAtUnixSeconds = Math.floor(Date.now() / 1000); });
  win.LolData = { load() {}, OVERLAY_PANELS: [], readJSON: () => ({}), getMayhemEnabled: () => true };
  win.AppStorage = { addEventListener() {}, getItem: () => null };
  win.I18N = { t: key => key };
  win.__TAURI__ = {
    event: { listen: async (name, fn) => { handlers.set(name, fn); return () => handlers.delete(name); } },
    core: { invoke: async (name) => { calls.push(name); return snapshot; } },
    window: { getCurrentWindow: () => ({ innerPosition: async () => ({ x: 0, y: 0 }), scaleFactor: async () => 1 }) },
  };
  try {
    win.eval(source); win.eval(overlay);
    await new Promise(resolve => setImmediate(resolve));
    const layer = win.document.getElementById('augment-badges');
    assert.equal(layer.hidden, false);
    assert.equal(layer.children.length, 3);
    assert.equal(win.getComputedStyle(layer).pointerEvents, 'none');
    assert.equal(layer.querySelector('input,button,a'), null);
    assert.equal(win.document.getElementById('mayhem'), null);
    assert.equal(calls.includes('get_mayhem_tiers'), false);
    assert.equal(handlers.has('mayhem-tiers'), false);
    assert.equal(layer.textContent.includes('winRate'), false);
    handlers.get('augment-selection')({ payload: { ...snapshot, revision: 2 } });
    assert.equal(layer.hidden, false, 'unchanged fresh offer stays painted while origin refresh is pending');
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(layer.hidden, false);
    handlers.get('augment-selection')({ payload: { ...snapshot, revision: 3, gameForeground: false } });
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(layer.hidden, true);
  } finally { win.dispatchEvent(new win.Event('pagehide')); win.close(); }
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
    getItemDiffEnabled: () => false, getTimersEnabled: () => false };
  win.AppStorage = { addEventListener() {}, getItem: () => null };
  win.I18N = { t: key => key };
  win.__TAURI__ = { event: { listen: async (name, fn) => { handlers.set(name, fn); return () => {}; } },
    core: { invoke: async () => null }, window: { getCurrentWindow: () => ({ innerPosition: async () => ({ x: 0, y: 0 }), scaleFactor: async () => 1 }) } };
  try {
    win.eval(source); win.eval(overlay);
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
    getTimersEnabled: () => false,
  };
  win.AppStorage = { addEventListener() {}, getItem: () => null };
  win.I18N = { t: key => key };
  win.__TAURI__ = { event: { listen: async (name, fn) => { handlers.set(name, fn); return () => {}; } },
    core: { invoke: async () => null }, window: { getCurrentWindow: () => ({ innerPosition: async () => ({ x: 0, y: 0 }), scaleFactor: async () => 1 }) } };
  try {
    win.eval(source); win.eval(overlay);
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
