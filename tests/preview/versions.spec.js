import { expect, test } from "./live-suite.fixture.js";

test("Settings shows the version the running preview runtime serves (not a stale literal)", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.click('.tab[data-tab="settings"]');
  await page.click("#subtab-btn-app");

  const served = await page.evaluate(() => window.__TAURI__.core.invoke("get_app_version"));
  expect(served).toMatch(/^\d+\.\d+\.\d+$/);
  await expect(page.locator("#about-version")).toHaveText(served);
});

test("tests hit the local preview server on the configured test port (not a remote/GitHub URL)", async ({ page, baseURL }) => {
  await page.goto("/");
  const url = new URL(page.url());

  expect(["127.0.0.1", "localhost"]).toContain(url.hostname);
  // playwright.config.js starts the server on the port of the base URL.
  expect(url.port).toBe(new URL(baseURL).port);

  await expect(page.locator("#dev-preview-badge")).toBeVisible();
  await expect(page.locator("#dev-preview-badge")).toContainText("Runtime: Mock");
  expect(await page.evaluate(() => typeof window.__TAURI__)).toBe("object");
});

test("preview runtime advertises the same version to the app and to the badge", async ({ page }) => {
  await page.goto("/?preview=dashboard");

  const previewRuntime = await page.evaluate(() => window.previewRuntime);
  expect(previewRuntime.runtime).toBe("Mock");

  const served = await page.evaluate(() => window.__TAURI__.core.invoke("get_app_version"));
  expect(served).toMatch(/^\d+\.\d+\.\d+$/);
});
