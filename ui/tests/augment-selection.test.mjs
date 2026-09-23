import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';
const source = readFileSync(new URL('../augment-selection.js', import.meta.url), 'utf8');
function setup() {
  let time = 0;
  const timers = new Map(); let id = 0;
  const context = vm.createContext({ window: {}, performance: { now: () => time }, setTimeout, clearTimeout });
  vm.runInContext(source, context);
  const client = context.window.AugmentSelection.create({ now: () => time, schedule(fn, delay) { timers.set(++id, { fn, at: time + delay }); return id; }, cancel(id) { timers.delete(id); } });
  return { client, advance(ms) { time += ms; for (const [id, t] of [...timers]) if (t.at <= time) { timers.delete(id); t.fn(); } }, timers };
}
function snap(extra = {}) {
  return { schemaVersion: 1, generation: 1, revision: 1, matchSessionId: 'm', offerId: 'offer1', offerRevision: 1, ratingRevision: 0, championId: 84, mode: 'mayhem', phase: 'pending_visible', dialogVisibility: 'visible', gameForeground: true, gameMinimized: false, evidenceTtlMs: 1200, freshnessAgeMs: 0, visibilityAgeMs: 0, identityAgeMs: 0, geometry: { coordinateSpace: 'capture_px', captureWidthPx: 1920, captureHeightPx: 1080, gameClientRectPx: { x: -1920, y: 0, width: 1920, height: 1080 } }, choices: [0, 1, 2].map(slot => ({ slot, key: `id${slot}`, localizedName: `Card ${slot}`, identityConfidence: 1, cardRectPx: { x: 200 + slot * 300, y: 100, width: 200, height: 400 }, rating: { status: 'available', label: 'S', provider: 'test-only', scale: 'S/A/B/C/D', championId: 84, mode: 'mayhem', scope: 'champion' } })), ...extra };
}
test('no current selection before confirmed snapshot', () => { const { client } = setup(); assert.equal(client.isOpen(), false); assert.equal(client.isVisible(), false); });
test('visible and hidden preserve left to right order but not overlay visibility', () => {
  const { client } = setup(); client.accept(snap()); assert.equal(client.isVisible(), true);
  client.accept(snap({ revision: 2, phase: 'pending_hidden', dialogVisibility: 'hidden', geometry: null, gameForeground: false }));
  assert.equal(client.isOpen(), true); assert.equal(client.isVisible(), false); assert.equal(client.get().choices[2].key, 'id2');
});
test('alt tab hides overlay without ending live selection', () => { const { client } = setup(); client.accept(snap({ gameForeground: false })); assert.equal(client.isVisible(), false); assert.equal(client.isOpen(), true); });
test('expired transport evidence cannot remain indefinitely', () => { const { client, advance } = setup(); client.accept(snap()); advance(1201); assert.equal(client.isVisible(), false); assert.equal(client.isOpen(), false); assert.equal(client.get().choices.length, 0); });
test('same content higher revision renews evidence', () => { const { client, advance } = setup(); client.accept(snap()); advance(1000); client.accept(snap({ revision: 2 })); advance(1000); assert.equal(client.isOpen(), true); });
test('higher rating revision cannot renew old observation ages', () => { const { client, advance } = setup(); client.accept(snap()); advance(1000); client.accept(snap({ revision: 2, ratingRevision: 1, freshnessAgeMs: 1000, visibilityAgeMs: 1000 })); advance(201); assert.equal(client.isOpen(), false); });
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
test('slow hydration discounts elapsed request time', async () => { const { client, advance } = setup(); await client.connect(async () => () => {}, async () => { advance(1300); return snap(); }); assert.equal(client.isOpen(), false); });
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
