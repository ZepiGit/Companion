import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { existsSync, readFileSync } from 'node:fs';

const path = new URL('../overlay-control.js', import.meta.url);
function setup() {
  const context = vm.createContext({ window: {} });
  vm.runInContext(existsSync(path) ? readFileSync(path, 'utf8') : '', context);
  assert.equal(typeof context.window.OverlayControl?.create, 'function', 'shared overlay control consumer is available');
  return context.window.OverlayControl.create();
}

test('native overlay permission starts unknown and ignores malformed or older revisions', () => {
  const control = setup();
  assert.equal(control.isEnabled(), false);
  assert.equal(control.get(), null);
  control.accept({ enabled: true, revision: 3 });
  control.accept({ enabled: false, revision: 2 });
  control.accept({ enabled: false, revision: 3 });
  control.accept({ enabled: 'false', revision: 4 });
  assert.equal(control.isEnabled(), true);
  control.accept({ enabled: false, revision: 4 });
  assert.equal(control.isEnabled(), false);
});

test('listener registration precedes hydration and a newer off event beats a delayed on snapshot', async () => {
  const control = setup();
  let register, snapshot, callback, requested = false;
  const connected = control.connect(fn => { callback = fn; return new Promise(resolve => { register = resolve; }); }, () => {
    requested = true;
    return new Promise(resolve => { snapshot = resolve; });
  });
  assert.equal(requested, false);
  register(() => {});
  await new Promise(resolve => setImmediate(resolve));
  callback({ payload: { enabled: false, revision: 2 } });
  snapshot({ enabled: true, revision: 0 });
  await connected;
  assert.equal(control.isEnabled(), false);
  assert.equal(control.get().revision, 2);
});

test('failed persistence preserves the latest authoritative state and reports an error', async () => {
  const control = setup();
  control.accept({ enabled: true, revision: 1 });
  await assert.rejects(control.setEnabled(false, async () => { throw new Error('disk full'); }), /disk full/);
  assert.equal(control.isEnabled(), true);
  assert.equal(control.getError(), 'disk full');
  await control.setEnabled(false, async () => ({ enabled: false, revision: 2 }));
  assert.equal(control.isEnabled(), false);
  assert.equal(control.getError(), null);
});

test('late setter response cannot override a newer event', async () => {
  const control = setup();
  control.accept({ enabled: true, revision: 1 });
  let finish;
  const saving = control.setEnabled(true, () => new Promise(resolve => { finish = resolve; }));
  control.accept({ enabled: false, revision: 4 });
  finish({ enabled: true, revision: 2 });
  await saving;
  assert.equal(control.isEnabled(), false);
  assert.equal(control.get().revision, 4);
});

test('invalid hydration stays fail closed and exposes its failure', async () => {
  const control = setup();
  await control.connect(async () => () => {}, async () => null);
  assert.equal(control.isEnabled(), false);
  assert.ok(control.getError());
});

test('a failed hydration cannot discredit a newer authoritative event', async () => {
  const control = setup();
  await control.connect(async callback => {
    callback({ payload: { enabled: false, revision: 4 } });
    return () => {};
  }, async () => { throw new Error('old request failed'); });
  assert.equal(control.isEnabled(), false);
  assert.equal(control.getError(), null);
});

test('disposing during listener registration releases it and blocks late state', async () => {
  const control = setup();
  let finish, callback, stopped = false, requested = false;
  const connecting = control.connect(fn => {
    callback = fn;
    return new Promise(resolve => { finish = resolve; });
  }, async () => { requested = true; return { enabled: true, revision: 0 }; });
  control.dispose();
  finish(() => { stopped = true; });
  await connecting;
  callback({ payload: { enabled: true, revision: 1 } });
  assert.equal(stopped, true);
  assert.equal(requested, false);
  assert.equal(control.isEnabled(), false);
});

test('a newer event prevents an old failed save from leaving an obsolete error', async () => {
  const control = setup();
  control.accept({ enabled: true, revision: 1 });
  let reject;
  const saving = control.setEnabled(false, () => new Promise((_resolve, fail) => { reject = fail; }));
  control.accept({ enabled: false, revision: 4 });
  reject(new Error('old request failed'));
  await assert.rejects(saving, /old request failed/);
  assert.equal(control.get().revision, 4);
  assert.equal(control.getError(), null);
});

test('a save failing after disposal cannot mutate or notify the consumer', async () => {
  const control = setup();
  control.accept({ enabled: true, revision: 1 });
  let reject, changes = 0;
  control.onChange(() => { changes++; });
  const saving = control.setEnabled(false, () => new Promise((_resolve, fail) => { reject = fail; }));
  control.dispose();
  reject(new Error('late failure'));
  await assert.rejects(saving, /late failure/);
  assert.equal(control.getError(), null);
  assert.equal(changes, 1);
});

// applyPanelPositions lives in overlay.js, which has no module seam, so the function and its
// anchor table are sliced out of the source and run against fake panels.
test('panel positions read every size before the first style write and place panels as before', () => {
  const src = readFileSync(new URL('../overlay.js', import.meta.url), 'utf8');
  const from = src.indexOf('const PANEL_ANCHOR');
  const to = src.indexOf('// Clamping can move panels');
  assert.ok(from > 0 && to > from, 'applyPanelPositions slice found');
  const clampPanelPos = (x, y, w, h, vw, vh) => ({
    x: Math.max(0, Math.min(x, Math.max(0, vw - w))), y: Math.max(0, Math.min(y, Math.max(0, vh - h))),
  });
  const ids = ['timers', 'panel', 'skills', 'wards', 'stackA', 'stackB', 'jungler', 'stackC'];
  const sizes = { timers: [200, 90], panel: [0, 0], skills: [300, 40], wards: [120, 50], stackA: [180, 70], stackB: [0, 0], jungler: [160, 100], stackC: [150, 30] };
  const saved = { skills: { x: 5000, y: -20 }, stackB: { x: 12, y: 34 }, bogus: { x: 1, y: 2 } };
  const vw = 1600, vh = 900;
  const anchors = vm.runInContext(`${src.slice(from, src.indexOf('function applyPanelPositions'))}; PANEL_ANCHOR`, vm.createContext({}));

  function panels(log) {
    return Object.fromEntries(ids.map((id) => {
      const style = {};
      for (const prop of ['left', 'top']) Object.defineProperty(style, prop, { get: () => style[`_${prop}`], set: (v) => { log.push(`write:${id}`); style[`_${prop}`] = v; } });
      return [id, { style, get offsetWidth() { log.push(`read:${id}`); return sizes[id][0]; }, get offsetHeight() { log.push(`read:${id}`); return sizes[id][1]; } }];
    }));
  }
  function run(apply) {
    const log = [], els = panels(log);
    apply(els);
    return { log, pos: Object.fromEntries(ids.map((id) => [id, [els[id].style.left, els[id].style.top]])) };
  }

  const ctx = vm.createContext({
    window: { innerWidth: vw, innerHeight: vh }, PANEL_IDS: ids, PANEL_GAP: 4,
    LolData: { clampPanelPos }, readPanelPos: () => saved, document: {},
  });
  vm.runInContext(src.slice(from, to), ctx);
  const now = run((els) => { ctx.document.getElementById = (id) => els[id]; ctx.applyPanelPositions(); });

  // Reference: the interleaved read/write loop this function used before.
  const before = run((els) => {
    let stackY = 8;
    const startX = Math.round(vw * 0.62);
    for (const id of ids) {
      const el = els[id], w = el.offsetWidth || 160, h = el.offsetHeight || 60, s = saved[id];
      let p;
      if (s && typeof s.x === 'number' && typeof s.y === 'number') p = clampPanelPos(s.x, s.y, w, h, vw, vh);
      else {
        const a = anchors[id];
        p = a ? clampPanelPos(Math.round(vw * a.fx), Math.round(vh * a.fy), w, h, vw, vh) : clampPanelPos(startX, stackY, w, h, vw, vh);
        if (!a) stackY += h + 4;
      }
      el.style.left = `${p.x}px`;
      el.style.top = `${p.y}px`;
    }
  });

  assert.deepEqual(now.pos, before.pos);
  assert.deepEqual(now.pos.skills, ['1300px', '0px'], 'saved position wins and is clamped');
  assert.deepEqual(now.pos.stackB, ['12px', '34px'], 'saved position beats the stack');
  assert.deepEqual(now.pos.stackA, ['992px', '8px'], 'unanchored panels start the stack');
  assert.deepEqual(now.pos.stackC, ['992px', '82px'], 'stack advances by height + gap and skips anchored and saved panels');
  assert.equal(now.log.filter((e) => e.startsWith('read:')).length, ids.length * 2);
  assert.equal(now.log.length, ids.length * 4);
  const firstWrite = now.log.findIndex((e) => e.startsWith('write:'));
  assert.ok(now.log.slice(0, firstWrite).every((e) => e.startsWith('read:')) && firstWrite === ids.length * 2, 'all sizes are read before any write');
  assert.ok(before.log.findIndex((e) => e.startsWith('write:')) < ids.length * 2, 'reference loop interleaves, so this check can fail');
});
