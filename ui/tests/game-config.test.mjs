// Real click handlers of the only config writer (ui/main.js, section
// "Overlay Settings: game config"), using the real i18n.js dictionary. The boundary
// (invoke/confirm/alert) is injected. No game.cfg, no League client.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const main = readFileSync(new URL('../main.js', import.meta.url), 'utf8');
const i18nSource = readFileSync(new URL('../i18n.js', import.meta.url), 'utf8');
const handler = main.slice(main.indexOf('// ---- Overlay Settings: game config ----'), main.indexOf('// ---- Accessibility: Keyboard shortcuts help'));
const settle = async () => { for (let i = 0; i < 20; i++) await new Promise(resolve => setImmediate(resolve)); };
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

function harness(lang = 'en') {
  const dom = new JSDOM('<button id="check-game-config"></button><button id="apply-borderless"></button><button id="restore-config"></button><span id="config-status"></span>', { runScripts: 'outside-only' });
  const win = dom.window, doc = win.document;
  const values = new Map([['uiLang_v1', lang]]);
  win.AppStorage = { getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, String(value)) };
  win.eval(i18nSource + '\nwindow.I18N = I18N;');
  win.checkGameConfigBtn = doc.getElementById('check-game-config');
  win.applyBorderlessBtn = doc.getElementById('apply-borderless');
  win.restoreConfigBtn = doc.getElementById('restore-config');
  win.configStatus = doc.getElementById('config-status');
  const calls = [], alerts = [], confirms = [];
  let respond = async () => null, accept = true;
  win.invoke = (command, args) => { calls.push(command); return respond(command, args); };
  win.alert = message => alerts.push(message);
  win.confirm = message => { confirms.push(message); return accept; };
  win.eval(handler);
  const t = key => win.I18N.t(key);
  return {
    win, doc, calls, alerts, confirms, t, values,
    status: () => win.configStatus.textContent,
    buttons: () => [win.checkGameConfigBtn, win.applyBorderlessBtn, win.restoreConfigBtn],
    respond(fn) { respond = fn; }, accept(value) { accept = value; },
    setLang(code) { values.set('uiLang_v1', code); win.renderGameConfigStatus(); },
    close: () => win.close(),
  };
}

test('status node is a polite live region and stays empty until a user action; loading the section invokes nothing', () => {
  const h = harness();
  try {
    assert.equal(h.win.configStatus.getAttribute('role'), 'status');
    assert.equal(h.win.configStatus.getAttribute('aria-live'), 'polite');
    assert.equal(h.status(), '');
    assert.deepEqual(h.calls, []);
    h.setLang('de');
    assert.equal(h.status(), '');
    assert.deepEqual(h.calls, [], 'language refresh never runs a command');
  } finally { h.close(); }
});

test('check maps only numeric 0/1/2 to window modes; null, strings and others stay unknown', async () => {
  const h = harness();
  try {
    for (const [mode, key] of [[0, 'settings.windowMode.fullscreen'], [1, 'settings.windowMode.windowed'], [2, 'settings.windowMode.borderless'],
      [null, 'champ.unknown'], ['2', 'champ.unknown'], [3, 'champ.unknown'], [undefined, 'champ.unknown'], [true, 'champ.unknown']]) {
      h.calls.length = 0;
      h.respond(async command => command === 'check_game_config' ? true : mode);
      h.win.checkGameConfigBtn.click();
      await settle();
      assert.equal(h.status(), h.t('fullscreen.configFound').replace('{mode}', h.t(key)), String(mode));
      assert.deepEqual(h.calls, ['check_game_config', 'get_game_window_mode']);
    }
    assert.deepEqual(h.alerts, [], 'check shows no dialog');
  } finally { h.close(); }
});

test('check asks the window mode only after an explicit true and never infers a mode', async () => {
  const h = harness();
  try {
    h.respond(async () => false);
    h.win.checkGameConfigBtn.click(); await settle();
    assert.equal(h.status(), h.t('fullscreen.configMissing'));
    assert.deepEqual(h.calls, ['check_game_config']);
    h.calls.length = 0;
    h.respond(async () => 'yes');
    h.win.checkGameConfigBtn.click(); await settle();
    assert.deepEqual(h.calls, ['check_game_config'], 'non-boolean answer is no proof of a config');
    assert.equal(h.status(), h.t('fullscreen.failed').replace('{error}', 'yes'));
    h.calls.length = 0;
    h.respond(async command => { if (command === 'check_game_config') return true; throw new Error('WindowMode missing'); });
    h.win.checkGameConfigBtn.click(); await settle();
    assert.equal(h.status(), h.t('fullscreen.failed').replace('{error}', 'Error: WindowMode missing'));
    for (const mode of ['fullscreen', 'windowed', 'borderless']) assert.equal(h.status().includes(h.t(`settings.windowMode.${mode}`)), false);
  } finally { h.close(); }
});

test('apply writes only on click: true → applied, false → already, other or rejection → failed; alert mirrors the status', async () => {
  const h = harness();
  try {
    for (const [answer, expected] of [[true, h.t('fullscreen.applied')], [false, h.t('fullscreen.already')], [null, h.t('fullscreen.failed').replace('{error}', 'null')]]) {
      h.calls.length = 0; h.alerts.length = 0;
      h.respond(async () => answer);
      h.win.applyBorderlessBtn.click(); await settle();
      assert.deepEqual(h.calls, ['set_borderless_windowed']);
      assert.equal(h.status(), expected);
      assert.deepEqual(h.alerts, [expected]);
    }
    h.alerts.length = 0;
    h.respond(async () => { throw new Error('read-only'); });
    h.win.applyBorderlessBtn.click(); await settle();
    assert.equal(h.status(), h.t('fullscreen.failed').replace('{error}', 'Error: read-only'));
    assert.deepEqual(h.alerts, [h.status()]);
    assert.ok(h.t('fullscreen.applied').includes('League'), 'restart hint is explicit');
  } finally { h.close(); }
});

test('restore confirms with the localized prompt; cancel invokes nothing, accept restores or reports failure', async () => {
  const h = harness('de');
  try {
    h.accept(false);
    h.win.restoreConfigBtn.click(); await settle();
    assert.deepEqual(h.confirms, [h.t('fullscreen.restoreConfirm')]);
    assert.match(h.confirms[0], /Backup/);
    assert.deepEqual(h.calls, []); assert.deepEqual(h.alerts, []); assert.equal(h.status(), '');
    h.accept(true);
    h.respond(async () => null);
    h.win.restoreConfigBtn.click(); await settle();
    assert.deepEqual(h.calls, ['restore_game_config']);
    assert.equal(h.status(), h.t('fullscreen.restored'));
    assert.deepEqual(h.alerts, [h.t('fullscreen.restored')]);
    h.respond(async () => { throw new Error('no backup'); });
    h.win.restoreConfigBtn.click(); await settle();
    assert.equal(h.status(), h.t('fullscreen.failed').replace('{error}', 'Error: no backup'));
  } finally { h.close(); }
});

test('one shared busy state serializes all three actions and disables exactly the three buttons', async () => {
  const h = harness();
  try {
    const pending = deferred();
    h.respond(() => pending.promise);
    h.win.applyBorderlessBtn.click();
    assert.ok(h.buttons().every(button => button.disabled), 'all three locked');
    assert.ok(h.buttons().every(button => button.getAttribute('aria-busy') === 'true'));
    assert.equal(h.status(), h.t('fullscreen.busy'));
    assert.equal(h.win.configStatus.getAttribute('aria-busy'), 'true');
    // Even when disabled is released again (for example in a proxy race), nothing starts.
    h.buttons().forEach(button => { button.disabled = false; });
    h.win.checkGameConfigBtn.click(); h.win.restoreConfigBtn.click(); h.win.applyBorderlessBtn.click();
    assert.deepEqual(h.calls, ['set_borderless_windowed']);
    assert.deepEqual(h.confirms, [], 'no confirm while busy');
    pending.resolve(true); await settle();
    assert.ok(h.buttons().every(button => !button.disabled && !button.hasAttribute('aria-busy')));
    assert.equal(h.win.configStatus.hasAttribute('aria-busy'), false);
    assert.equal(h.status(), h.t('fullscreen.applied'));
    // A rejection also releases busy.
    const failing = deferred();
    h.respond(() => failing.promise);
    h.win.checkGameConfigBtn.click();
    assert.ok(h.buttons().every(button => button.disabled));
    failing.reject(new Error('io')); await settle();
    assert.ok(h.buttons().every(button => !button.disabled));
  } finally { h.close(); }
});

test('language change re-translates the stored status in en/de/es/ko and fr without repeating any command', async () => {
  const h = harness();
  try {
    h.respond(async command => command === 'check_game_config' ? true : 1);
    h.win.checkGameConfigBtn.click(); await settle();
    const before = h.calls.length;
    for (const lang of ['de', 'es', 'ko', 'fr', 'en']) {
      h.setLang(lang);
      assert.equal(h.status(), h.t('fullscreen.configFound').replace('{mode}', h.t('settings.windowMode.windowed')), lang);
      assert.equal(h.status().includes('fullscreen.'), false, `${lang} shows no raw key`);
    }
    h.setLang('fr');
    assert.match(h.status(), /^Baguette( Baguette)*$/);
    assert.equal(h.calls.length, before, 'no invoke on language refresh');
  } finally { h.close(); }
});
