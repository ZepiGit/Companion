import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "./live-suite.fixture.js";

// The one version source (crates/companion-app/Cargo.toml). Playwright loads
// specs without import.meta, so the path runs from the repo root, where the
// npm scripts start Playwright (as in playwright.config.js).
const cargoVersion = readFileSync(resolve("crates/companion-app/Cargo.toml"), "utf8").match(/^version = "([^"]+)"/m)[1];

test("Settings shows the version of the app crate (not a stale literal)", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.click('.tab[data-tab="settings"]');
  await page.click("#subtab-btn-app");

  expect(cargoVersion).toMatch(/^\d+\.\d+\.\d+$/);
  await expect(page.locator("#about-version")).toHaveText(cargoVersion);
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
