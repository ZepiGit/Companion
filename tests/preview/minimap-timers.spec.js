import { expect, test } from './live-suite.fixture.js';

test('the settings entry opens and closes only Companion timer mode', async ({ page }) => {
  await page.goto('/?preview=dashboard&pet=off');
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator('#overlay-master-toggle')).toBeEnabled();
  // Seit T1.5 liegt der Einstieg in den (initial geschlossenen) Details der Timerkarte.
  await page.locator('#overlay-card-timers-customize').click();
  await page.locator('#minimap-mode').click();
  await expect(page.locator('#ov-move')).toHaveText('Save position');
  await page.locator('#minimap-mode').click();
  await expect(page.locator('#ov-move')).toHaveText('Move overlay');
});

async function openTimers(page) {
  await page.setViewportSize({ width: 2560, height: 1440 });
  await page.goto('/overlay.html?preview=ingame-augment-choice');
  await expect(page.locator('#panel')).toBeVisible();
  await page.evaluate(() => {
    // Vollständiges KIWI-Livepayload mit roher numerischer mapNumber (T2.1).
    window.__timerLive = { inGame: true, gameId: 42, sessionKey: 'timer-browser:42', gameTime: 600,
      gameMode: 'KIWI', mapId: 12, mapNumber: 12, queueId: 3270, mapTerrain: 'Default', gamePatch: '16.20', gold: 1400,
      champion: 'Lucian', players: [], items: [], inventory: [], events: [],
      hud: { gameClientRectPx: { x: 0, y: 0, width: 2560, height: 1440 }, gameForeground: true,
        flipMinimap: false, minimapScaleMilli: 1470, globalScaleMilli: 550 } };
    window.__timerTicks = 0;
    const tick = () => { window.__timerTicks++; previewRuntime.emit('live', { ...window.__timerLive, observedAtUnixMs: Date.now() }); };
    tick(); window.__timerTick = setInterval(tick, 250);
    previewRuntime.emit('move-mode', { on: true });
  });
  await expect.poll(() => page.evaluate(() => window.__timerTicks)).toBeGreaterThanOrEqual(3);
}

test('relic numbers come only from a synthetic capture snapshot and obey hold, master and match boundaries', async ({ page }) => {
  await openTimers(page);
  await expect(page.locator('#minimap-tool')).toBeVisible();
  // Kein manueller Heilstart mehr: Ziel wählbar (Kalibrierung), Start/Dauer verborgen.
  await page.locator('#minimap-target').selectOption('heal:1');
  await expect(page.locator('#minimap-start')).toBeHidden();
  await expect(page.locator('#minimap-duration')).toBeHidden();
  await page.evaluate(() => previewRuntime.emit('move-mode', { on: false }));
  await expect(page.locator('#minimap-timers [data-source="manual"]')).toHaveCount(0);
  // Synthetischer Capture-Snapshot (keine echte Erkennung): Pickup 590 → Deadline 682.5.
  await page.evaluate(() => {
    const w2 = __LOLCOMPANION_PREVIEW_FIXTURES__.w2;
    const rows = w2.relicRows('countdown').map(row => row.id === 'heal:1'
      ? { ...row, pickupGameTime: 590, nextSpawnGameTime: 682.5 } : row);
    window.__relicTick = setInterval(() => previewRuntime.relic.set(w2.relicSnapshot({
      revision: 100 + window.__timerTicks, sessionKey: window.__timerLive.sessionKey, relics: rows, observedAtUnixMs: Date.now() })), 250);
  });
  const badge = page.locator('#aram-heal-timers [data-relic-id="heal:1"]');
  await expect(badge).toHaveText('1:23');
  await expect(badge).toHaveAttribute('data-source', 'capture');
  await expect(page.locator('#minimap-timers [data-kind="heal"]')).toHaveCount(0, { timeout: 500 });
  await expect(badge).toHaveCSS('pointer-events', 'none');
  await page.evaluate(() => AppStorage.setItem('overlayHold_v1', JSON.stringify({ timers: { mode: 'hold', key: 'X' } })));
  await expect(badge).toHaveCount(0);
  await page.evaluate(() => previewRuntime.emit('global-key', { key: 'X', down: true }));
  await expect(badge).toHaveText('1:23');
  await page.evaluate(() => previewRuntime.emit('overlay-control', { enabled: false, revision: 200 }));
  await expect(badge).toHaveCount(0);
  await page.evaluate(() => {
    window.__timerLive.gameId = 43; window.__timerLive.sessionKey = 'timer-browser:43';
    previewRuntime.emit('overlay-control', { enabled: true, revision: 201 });
    AppStorage.setItem('overlayHold_v1', JSON.stringify({ timers: { mode: 'always', key: 'Tab' } }));
  });
  // Neue Session: der Snapshot folgt der aktuellen Live-Session, eine alte Session zeichnet nichts.
  await page.evaluate(() => { clearInterval(window.__relicTick); });
  await page.evaluate(() => previewRuntime.relic.set(__LOLCOMPANION_PREVIEW_FIXTURES__.w2.relicSnapshot({
    revision: 10_000, sessionKey: 'timer-browser:42', observedAtUnixMs: Date.now() })));
  await expect(page.locator('#aram-heal-timers .aram-heal-timer')).toHaveCount(0);
});

test('manual jungle camps stay manual, labeled and session-bound', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto('/overlay.html?preview=ingame-augment-choice');
  await expect(page.locator('#panel')).toBeVisible();
  await page.evaluate(() => {
    window.__timerLive = { ...__LOLCOMPANION_PREVIEW_FIXTURES__.w2.inhibSr({ events: [] }) };
    const tick = () => previewRuntime.emit('live', { ...window.__timerLive, observedAtUnixMs: Date.now() });
    tick(); window.__timerTick = setInterval(tick, 250);
    AppStorage.setItem('overlayHold_v1', JSON.stringify({ timers: { mode: 'always', key: 'Tab' }, inhibitors: { mode: 'always', key: 'Tab' } }));
    previewRuntime.emit('move-mode', { on: true });
  });
  await expect(page.locator('#minimap-tool')).toBeVisible();
  await page.locator('#minimap-save').click();
  await page.locator('#minimap-target').selectOption('jungle:OrderBlueBuff1');
  await expect(page.locator('#minimap-start')).toBeVisible();
  await page.locator('#minimap-duration').fill('90');
  await page.locator('#minimap-start').click();
  await expect(page.locator('#minimap-tool .minimap-status')).toHaveText('Manual timer');
  await page.evaluate(() => previewRuntime.emit('move-mode', { on: false }));
  const badge = page.locator('#minimap-timers [data-source="manual"]');
  await expect(badge).toHaveText(/^M 1:(30|29|28)$/);
  await page.evaluate(() => { window.__timerLive.gameId += 1; window.__timerLive.sessionKey = 'preview-w2-sr-b'; });
  await expect(badge).toHaveCount(0);
});

test('calibration stores only the current HUD context and an inhibitor anchor', async ({ page }) => {
  await openTimers(page);
  await page.evaluate(() => { window.__timerLive.hud.minimapScaleMilli = 1000; });
  await expect(page.locator('#minimap-tool')).toBeVisible();
  await expect(page.locator('#minimap-x')).toHaveValue('2160');
  await page.locator('#minimap-x').fill('2000'); await page.locator('#minimap-y').fill('1000');
  await page.locator('#minimap-width').fill('400'); await page.locator('#minimap-height').fill('400');
  await page.locator('#minimap-save').click();
  await page.locator('#minimap-target').selectOption('inhib:T1:C');
  await page.locator('#minimap-anchor').click();
  await page.mouse.click(2100, 1300);
  await page.evaluate(() => {
    // Normalisiertes T2.1-Ereignis; die Zahl zeichnet der neue Inhibitor-Layer.
    window.__timerLive.events = [{ id: 1, name: 'InhibKilled', time: 540, dragon: '', inhib: 'Barracks_T1_C1',
      killerTeam: 'CHAOS', inhibTeam: 'ORDER', inhibLane: 'mid' }];
    previewRuntime.emit('move-mode', { on: false });
  });
  await expect(page.locator('#minimap-timers [data-kind="inhibitor"]')).toHaveCount(0);
  const badge = page.locator('#inhibitor-timers [data-key="ORDER:mid"]');
  await expect(badge).toHaveText('4:00');
  const rect = await badge.boundingBox();
  expect(rect.x + rect.width / 2).toBeCloseTo(2100, 0);
  expect(rect.y + rect.height / 2).toBeCloseTo(1300, 0);
  await page.evaluate(() => { window.__timerLive.hud.flipMinimap = true; });
  await expect(badge).toHaveCount(0);
});
