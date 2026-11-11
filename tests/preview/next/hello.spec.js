import { expect, test } from "@playwright/test";

// Dioxus shell spike (Ticket 09): the web build is served statically from
// dist-next/ (project "next", port 5174). It renders the real window chrome
// ids, so the same selectors as the Tauri UI keep working. #window-close is
// asserted explicitly — the SSR oracle mutation probe relies on both tests
// going red when that id changes.
test("Dioxus shell shows the window titlebar and the main placeholder", async ({ page }) => {
  await page.goto("/");

  const titlebar = page.locator("#window-titlebar");
  await expect(titlebar).toBeVisible();
  await expect(titlebar).toContainText("LOL COMPANION");

  await expect(page.locator("#window-minimize")).toBeAttached();
  await expect(page.locator("#window-maximize")).toBeAttached();
  await expect(page.locator("#window-close")).toBeAttached();

  await expect(page.locator("#main")).toHaveText("Companion next");
});
