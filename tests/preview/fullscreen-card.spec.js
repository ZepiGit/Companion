// Browser probes for the non-switchable fullscreen info card. The proxies only
// trigger the existing main buttons. game.cfg effects are mock responses and are
// explicitly not proof of native fullscreen output.
import { expect, test } from "./live-suite.fixture.js";

const CONFIG_COMMANDS = ["check_game_config", "get_game_window_mode", "set_borderless_windowed", "restore_game_config"];
const configCalls = (page) => page.evaluate((names) => previewRuntime.invokeCalls.filter((c) => names.includes(c.command)).map((c) => c.command), CONFIG_COMMANDS);

async function openOverlaySettings(page) {
  await page.goto("/?preview=dashboard&pet=off");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
}

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`grid has 11 card switches plus one info card with exactly 3 proxies at ${viewport.width}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openOverlaySettings(page);
    const toggleIds = await page.evaluate(() => window.OverlayCards.list().map((def) => def.toggleId));
    expect(toggleIds).toHaveLength(11);
    for (const id of toggleIds) await expect(page.locator(`#${id}`), id).toHaveCount(1);
    const info = page.locator("#overlay-card-fullscreen");
    await expect(info).toHaveAttribute("data-overlay-info", "true");
    await expect(page.locator("#overlay-card-grid > .overlay-card").last()).toHaveId("overlay-card-fullscreen");
    await expect(info.locator("button")).toHaveCount(3);
    await expect(info.locator('input, select, [role="switch"], .overlay-card-customize, .hold-row')).toHaveCount(0);
    await info.scrollIntoViewIfNeeded();
    await expect(info).toBeVisible();
    for (const id of ["#fullscreen-limit", "#fullscreen-restart"]) await expect(page.locator(id)).toBeVisible();
    const box = await info.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
    expect(await info.evaluate((node) => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1)).toBe(true);
    // Opening, refreshing, and switching language send no config commands.
    await page.evaluate(() => { window.OverlayCards.refresh(); I18N.setLang("de"); I18N.setLang("en"); });
    expect(await configCalls(page)).toEqual([]);
  });
}

test("pointer, Enter and Space on each proxy reach exactly one existing command path; restore cancel sends nothing", async ({ page }) => {
  await page.setViewportSize({ width: 1568, height: 1029 });
  await openOverlaySettings(page);
  const dialogs = [];
  let acceptRestore = false;
  page.on("dialog", async (dialog) => {
    dialogs.push([dialog.type(), dialog.message()]);
    if (dialog.type() === "confirm" && !acceptRestore) await dialog.dismiss(); else await dialog.accept();
  });
  const status = page.locator("#fullscreen-action-status");
  const t = (key) => page.evaluate((k) => I18N.t(k), key);
  const check = page.locator("#fullscreen-check");
  await check.scrollIntoViewIfNeeded();
  await expect(check).toBeEnabled();
  await check.click();
  await expect(status).toHaveText(await t("fullscreen.configMissing"));
  expect(await configCalls(page)).toEqual(["check_game_config"]);
  await check.focus(); await page.keyboard.press("Enter");
  await expect.poll(() => configCalls(page)).toEqual(["check_game_config", "check_game_config"]);
  await page.locator("#fullscreen-apply-borderless").focus(); await page.keyboard.press(" ");
  await expect.poll(() => configCalls(page)).toEqual(["check_game_config", "check_game_config", "set_borderless_windowed"]);
  await expect(status).toHaveText(await t("fullscreen.already"));
  expect(dialogs.at(-1)).toEqual(["alert", await t("fullscreen.already")]);
  // Restore asks for a localized confirm. Cancelling must not invoke the command.
  await page.locator("#fullscreen-restore").click();
  await expect.poll(() => dialogs.length).toBe(2);
  expect(dialogs.at(-1)).toEqual(["confirm", await t("fullscreen.restoreConfirm")]);
  expect(await configCalls(page)).not.toContain("restore_game_config");
  acceptRestore = true;
  await page.locator("#fullscreen-restore").focus(); await page.keyboard.press("Enter");
  await expect.poll(() => configCalls(page)).toContain("restore_game_config");
  await expect(status).toHaveText(await t("fullscreen.restored"));
  expect((await configCalls(page)).filter((c) => c === "restore_game_config")).toHaveLength(1);
});

test("four languages and fr show no raw keys; limit and restart text stay visible; language change invokes nothing", async ({ page }) => {
  await openOverlaySettings(page);
  for (const lang of ["en", "de", "es", "ko", "fr"]) {
    await page.evaluate((code) => I18N.setLang(code), lang);
    const info = page.locator("#overlay-card-fullscreen");
    for (const key of ["fullscreen.description", "fullscreen.limit", "fullscreen.restart"]) {
      await expect(info.locator(`[data-i18n="${key}"]`)).toHaveText(await page.evaluate((k) => I18N.t(k), key));
    }
    expect(await info.textContent()).not.toMatch(/\bfullscreen\.[a-zA-Z]+|settings\.[a-zA-Z.]+/);
    await expect(page.locator("#fullscreen-limit")).toBeVisible();
    await expect(page.locator("#fullscreen-restart")).toBeVisible();
  }
  await page.evaluate(() => I18N.setLang("en"));
  expect(await configCalls(page)).toEqual([]);
});
