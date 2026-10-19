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
