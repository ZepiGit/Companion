import { expect, test } from './live-suite.fixture.js';

async function settings(page, scenario = 'dashboard') {
  await page.goto(`/?preview=${scenario}&pet=off`);
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator('#overlay-master-toggle')).toBeEnabled();
}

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
