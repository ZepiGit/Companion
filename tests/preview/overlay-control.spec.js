import { expect, test } from './live-suite.fixture.js';

async function settings(page, scenario = 'dashboard') {
  await page.goto(`/?preview=${scenario}&pet=off`);
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator('#overlay-master-toggle')).toBeEnabled();
}

test('master synchronizes native surfaces, preserves choices and stays off after reload', async ({ page, context }) => {
  await settings(page);
  await page.locator('#skills-toggle').uncheck();
  const preferences = await page.evaluate(() => ['skills_v1', 'mayhemTier_v1', 'overlayHold_v1'].map(key => AppStorage.getItem(key)));
  const overlay = await context.newPage(), loading = await context.newPage();
  await overlay.goto('/overlay.html?preview=ingame-augment-choice');
  await loading.setViewportSize({ width: 1920, height: 1080 });
  await loading.goto('/loadscreen.html?preview=loadscreen');
  await expect(overlay.locator('#panel')).toBeVisible();
  await expect(loading.locator('#stage')).toBeVisible();
  await overlay.evaluate(() => previewRuntime.emit('augment-selection', __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(50)));
  await expect(overlay.locator('#augment-badges')).toBeVisible();
  await page.locator('#overlay-master-toggle').uncheck();
  await expect(overlay.locator('#panel')).toBeHidden();
  await expect(overlay.locator('#augment-badges')).toBeHidden();
  await expect(loading.locator('#stage')).toBeHidden();
  await expect(page.locator('#ov-preview')).toBeDisabled();
  await expect(page.locator('#ov-move')).toBeDisabled();
  await expect(page.locator('#skills-toggle')).not.toBeChecked();
  expect(await page.evaluate(() => ['skills_v1', 'mayhemTier_v1', 'overlayHold_v1'].map(key => AppStorage.getItem(key)))).toEqual(preferences);
  await overlay.evaluate(() => {
    previewRuntime.emit('augment-selection', __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(90));
    previewRuntime.emit('move-mode', { on: true });
    previewRuntime.emit('overlay-control', { enabled: true, revision: 0 });
  });
  await expect(overlay.locator('#augment-badges')).toBeHidden();
  await expect(overlay.locator('body')).not.toHaveClass(/moving/);
  await page.reload();
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator('#overlay-master-toggle')).not.toBeChecked();
  await expect(page.locator('#overlay-master-status')).toContainText('Overlays off');
  await page.locator('#overlay-master-toggle').check();
  await expect(overlay.locator('#panel')).toBeVisible();
  await expect(loading.locator('#stage')).toBeVisible();
  await expect(overlay.locator('#augment-badges')).toBeHidden();
  await overlay.evaluate(() => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(91);
    previewRuntime.emit('augment-selection', snapshot);
  });
  await expect(overlay.locator('#augment-badges')).toBeHidden();
  await overlay.evaluate(() => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(1);
    snapshot.generation += 1;
    previewRuntime.emit('augment-selection', snapshot);
  });
  await expect(overlay.locator('#augment-badges')).toBeVisible();
});

test('delayed initial snapshot cannot reveal overlays after a newer off event', async ({ page }) => {
  await page.goto('/overlay.html?preview=overlay-visible&overlaySnapshotDelay=900');
  await expect.poll(() => page.evaluate(() => !!window.overlayControl)).toBe(true);
  await expect(page.locator('#panel')).toBeHidden();
  await page.evaluate(() => previewRuntime.invoke('set_overlay_control', { enabled: false }));
  await page.evaluate(() => new Promise(resolve => setTimeout(resolve, 1000)));
  await expect(page.locator('#panel')).toBeHidden();
  expect(await page.evaluate(() => overlayControl.get())).toEqual({ enabled: false, revision: 1 });
});

test('failed master persistence restores its authoritative check state and exposes the error', async ({ page }) => {
  await settings(page);
  await page.evaluate(() => previewRuntime.setCommandFailure('set_overlay_control', 'disk full'));
  await page.locator('#overlay-master-toggle').click();
  await expect(page.locator('#overlay-master-toggle')).toBeChecked();
  await expect(page.locator('#overlay-master-toggle')).toBeEnabled();
  await expect(page.locator('#overlay-master-status')).toContainText('could not be saved');
  await expect(page.locator('#ov-move')).toBeEnabled();
  await page.evaluate(() => previewRuntime.setCommandFailure('set_overlay_control', null));
  await page.locator('#overlay-master-toggle').uncheck();
  await expect(page.locator('#overlay-master-status')).toContainText('Overlays off');
});

for (const [button, command] of [['ov-preview', 'preview_overlay'], ['ov-move', 'set_overlay_move_mode']]) {
  test(`off invalidates a delayed ${command} response`, async ({ page }) => {
    await settings(page, 'disconnected');
    await page.evaluate(command => previewRuntime.setCommandDelay(command, 700), command);
    await page.locator(`#${button}`).click();
    await page.locator('#overlay-master-toggle').uncheck();
    await page.evaluate(() => new Promise(resolve => setTimeout(resolve, 800)));
    await expect(page.locator(`#${button}`)).toBeDisabled();
    await page.locator('#overlay-master-toggle').check();
    await expect(page.locator(`#${button}`)).toHaveText(button === 'ov-preview' ? 'Show preview' : 'Move overlay');
  });
}

test('master off leaves the loading view in the Live tab usable', async ({ page }) => {
  await page.goto('/?preview=loading-live&pet=off');
  await expect(page.locator('#live-loading')).toBeVisible();
  await page.evaluate(() => previewRuntime.invoke('set_overlay_control', { enabled: false }));
  await expect(page.locator('#live-loading')).toBeVisible();
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator('#ls-live-toggle')).toBeEnabled();
  await expect(page.locator('#ls-live-toggle')).toBeChecked();
});
