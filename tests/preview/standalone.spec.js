import { expect, test } from "@playwright/test";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

// The single file that `npm run standalone` writes must
// open from `file://` — no server, no mock routes — and show the six tabs of
// the Dioxus app. The page carries the wasm bundle, the glue, the stylesheet
// assets and `tools/standalone/backend.js`; everything it needs is inside it.
const standalone = resolve("lolcompanion_app.html");

function pageUrl(query) {
  return pathToFileURL(standalone).href + (query ? `?${query}` : "");
}

test.beforeAll(() => {
  expect(existsSync(standalone), "npm run standalone writes lolcompanion_app.html").toBe(true);
});

test("the standalone file opens from file:// and shows the six tabs", async ({ page }) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(pageUrl());
  await expect(page.locator("#tabs-nav .tab")).toHaveCount(6);
  for (const [tab, label] of [
    ["live", "Live"],
    ["recs", "Champs"],
    ["builds", "Builds"],
    ["profile", "Profile"],
    ["settings", "Settings"],
  ]) {
    await expect(page.locator(`.tab[data-tab="${tab}"] .tab-label`)).toHaveText(label);
  }
  // The patch tab sits between Builds and Profile in the rail; its label
  // comes from the i18n catalog, so only its rail entry is pinned here.
  await expect(page.locator('.tab[data-tab="patch"] .tab-label')).toBeAttached();
  expect(errors).toEqual([]);
});

test("every tab opens its panel in the standalone file", async ({ page }) => {
  await page.goto(pageUrl());
  await expect(page.locator("#tabs-nav .tab")).toHaveCount(6);
  for (const tab of ["recs", "builds", "patch", "profile", "settings", "live"]) {
    await page.locator(`.tab[data-tab="${tab}"]`).click();
    await expect(page.locator(`.tab[data-tab="${tab}"]`)).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(`#tab-${tab}`)).toHaveClass(/active/);
    if (tab === "recs") {
      await expect(page.locator("#champion-overview-panel")).toBeVisible();
      await page.locator("#champs-view-details").click();
      await expect(page.locator("#champion-details-panel")).toBeVisible();
      await expect(page.locator("#rec-champ")).toBeVisible();
    } else if (tab === "builds") {
      await expect(page.locator("#build-recommendations")).toBeVisible();
      await expect(page.locator("#rec-champ")).toBeVisible();
      await page.locator("#build-view-editor").click();
      await expect(page.locator("#build-editor")).toBeVisible();
      await expect(page.locator("#build-champ")).toBeVisible();
    }
  }
});

test("the default page plays the classic scenario", async ({ page }) => {
  await page.goto(pageUrl());
  // The backend replays its scenario over the event stream: the in-game badge
  // turns on and the banner names the running game's champion (Jinx).
  await expect(page.locator("#badge-live")).toHaveClass(/on/, { timeout: 30_000 });
  await expect(page.locator("#champ")).toHaveText("Jinx", { timeout: 30_000 });
});

test("?mode=aram starts the simulated aram game", async ({ page }) => {
  await page.goto(pageUrl("mode=aram"));
  await expect(page.locator("#tabs-nav .tab")).toHaveCount(6);
  // Same replay, other scenario: the ARAM game of the preview oracle runs
  // Ahri, so the banner proves the mode picked its own game.
  await expect(page.locator("#badge-live")).toHaveClass(/on/, { timeout: 30_000 });
  await expect(page.locator("#champ")).toHaveText("Ahri", { timeout: 30_000 });
});
