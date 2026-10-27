import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const overlay = readFileSync(new URL('../overlay.js', import.meta.url), 'utf8');
test('a changed recommendation redraws at identical skill points and storage events need no live tick', async () => {
  const dom = new JSDOM(readFileSync(new URL('../overlay.html', import.meta.url), 'utf8'), { runScripts: 'outside-only', pretendToBeVisual: true });
  const win = dom.window, handlers = new Map(), changes = [];
  let order = ['Q', 'W', 'E'];
  win.LolData = {
    load() {}, items: {}, version: '16.18', requestedLocale: () => 'en_US', getItemProgressEnabled: () => false,
    OVERLAY_PANELS: [], readJSON: () => ({}), champs: { 84: {} },
    champId: () => 84, getSkillOrder: () => ({ order }), getSkillsEnabled: () => true,
    normalizeContext: () => ({ mode: 'RIFT', modeVariant: null }),
    getTimersEnabled: () => false, getInhibitorsEnabled: () => false, getItemDiffEnabled: () => false, getMayhemEnabled: () => false, getWardsEnabled: () => false, getJungleRouteEnabled: () => false,
  };
  win.AppStorage = { getItem: () => null, addEventListener: (_name, fn) => changes.push(fn) };
  win.I18N = { t: key => key };
  win.overlayControl = { isEnabled: () => true, onChange() {} };
  win.AugmentSelection = { create: () => ({ get: () => null, isVisible: () => false, onChange() {}, connect() {}, setEnabled() {} }) };
  win.__TAURI__ = { event: { listen: (name, fn) => { handlers.set(name, fn); return Promise.resolve(() => {}); } }, core: { invoke: async () => null } };
  try {
    win.eval(readFileSync(new URL('../dom.js', import.meta.url), 'utf8'));
    // Real overlay dependencies, loaded in boot order (ui/storage.js ENTRYPOINTS.overlay).
    for (const name of ['minimap-geometry.js', 'minimap-timers.js', 'item-diff.js', 'ward-counter.js', 'inhibitor-timers.js', 'aram-heal-timers.js', 'jungle-route.js']) {
      win.eval(readFileSync(new URL(`../${name}`, import.meta.url), 'utf8'));
    }
    win.eval(overlay);
    await new Promise(resolve => setImmediate(resolve));
    const payload = { inGame: true, champion: 'Akali', abilities: { Q: 0, W: 0, E: 0, R: 0 } };
    handlers.get('live')({ payload });
    assert.equal(win.document.querySelector('.sk-key.next').textContent, 'Q');
    order = ['W', 'Q', 'E'];
    handlers.get('live')({ payload });
    assert.equal(win.document.querySelector('.sk-key.next').textContent, 'W');
    order = ['E', 'W', 'Q'];
    for (const change of changes) change({ key: 'skillOrder_v1' });
    assert.equal(win.document.querySelector('.sk-key.next').textContent, 'E');
  } finally { dom.window.close(); }
});
