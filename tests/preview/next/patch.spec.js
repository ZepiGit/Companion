import { bootedApp, expect, invokeCalls, test } from "../live-suite.fixture.js";

// The Patch tab (feature 06) against the preview mock: the start badge
// follows the patchSeen_v1 waterline against the mock manifest family
// (16.18), the personal block sits above the full article, and the two
// official-page buttons go through open_patch_notes. The saved-profile
// scenario carries the own account, so the patch tab's most-played block
// ranks the stored history rows (Jinx: 3 games, ahead of Sivir on wins).

const patchTab = (page) => page.locator('.tab[data-tab="patch"]');
const badge = (page) => page.locator('.tab[data-tab="patch"] .tab-new-badge');

test("the patch badge appears for a newer manifest family, clears on open and stays cleared", async ({ page }) => {
  // Stored waterline one family behind the mock manifest (16.18): the start
  // evaluation persists 16.18 at once and shows the session badge. The
  // seed is only the previous install's waterline — the persisted value
  // asserted below must come from the evaluation's own write.
  await bootedApp(page, "saved-profile&patchSeen=16.17&pet=off");
  await expect(badge(page)).toBeVisible();
  await expect
    .poll(async () =>
      (await invokeCalls(page, "storage_set")).some(
        (args) => args.key === "patchSeen_v1" && args.value === "16.18",
      ),
    )
    .toBe(true);

  // Opening the tab consumes the badge for this session.
  await patchTab(page).click();
  await expect(page.locator("#tab-patch")).toHaveClass(/active/);
  await expect(badge(page)).toHaveCount(0);

  // Second real start over the persisted mock store (the mock keeps
  // patchSeen_v1 in localStorage across the reload): no seed, and the
  // family the first start wrote leaves no badge.
  await page.goto("/?preview=saved-profile&pet=off");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await expect(badge(page)).toHaveCount(0);
});

test("the mock patch outcomes render stale, unavailable and error states", async ({ page }) => {
  // Stale: the cached article renders with its out-of-date notice. The
  // patch-specific classes keep the shared state-card styles from
  // matching the other mounted panels' cards.
  await bootedApp(page, "saved-profile&pet=off&patchNotes=stale");
  await patchTab(page).click();
  await expect(page.locator("#tab-patch .patch-notes")).toBeVisible();
  await expect(page.locator("#tab-patch .patch-stale-notice")).toContainText("cached patch notes");

  // Unavailable reasons render their own line above the index offer.
  await bootedApp(page, "saved-profile&pet=off&patchNotes=unavailable-articleNotFound");
  await patchTab(page).click();
  await expect(page.locator("#tab-patch .patch-unavailable")).toContainText("patch article was not found");

  await bootedApp(page, "saved-profile&pet=off&patchNotes=unavailable-unsupportedSeason");
  await patchTab(page).click();
  await expect(page.locator("#tab-patch .patch-unavailable")).toContainText("No patch notes for this season yet");

  // A failing command renders the error card with its retry.
  await bootedApp(page, "saved-profile&pet=off&patchNotes=error");
  await patchTab(page).click();
  await expect(page.locator("#tab-patch .patch-error")).toContainText("could not be loaded");
  await expect(page.locator("#tab-patch .patch-error .chip")).toBeVisible();
});

test("the personal top block sits above the full notes and the open buttons reach the backend", async ({ page }) => {
  await bootedApp(page, "saved-profile&pet=off");
  await patchTab(page).click();
  await expect(page.locator("#tab-patch")).toHaveClass(/active/);

  // Ready state: personal block first, full article below it.
  await expect(page.locator(".patch-top")).toBeVisible();
  await expect(page.locator(".patch-notes")).toBeVisible();
  const topBox = await page.locator(".patch-top").boundingBox();
  const notesBox = await page.locator(".patch-notes").boundingBox();
  expect(topBox.y).toBeLessThan(notesBox.y);

  // The most-played champion of the fixture history carries its article
  // section into the personal block.
  const jinxCard = page.locator(".patch-top-card").filter({ hasText: "Jinx" });
  await expect(jinxCard).toBeVisible();
  await expect(jinxCard.locator(".patch-change-title")).toHaveText("Jinx");
  await expect(jinxCard.getByText("Zap! (Q) bonus damage against champions increased")).toBeVisible();

  // Full article: the fixture title carries the display number (16.18 -> 26.18).
  await expect(page.locator(".patch-notes .patch-article-title")).toContainText("26.18");
  await expect(page.locator(".patch-notes").getByText("Patch 26.18 highlights")).toBeVisible();

  for (const name of ["Jinx", "W – Zap!", "Infinity Edge", "Flash"]) {
    const heading = page.locator(".patch-notes").getByRole("heading", { name, exact: true });
    await expect(heading.locator("img")).toHaveCount(1);
  }
  await expect(page.locator(".patch-notes").getByRole("heading", { name: "Items", exact: true }).locator("img")).toHaveCount(0);

  // Open article and open index go through open_patch_notes with the
  // trained family and target; retry reloads the notes.
  const opens = () => invokeCalls(page, "open_patch_notes");
  await page.locator(".patch-article-head .chip").click();
  await expect.poll(async () => (await opens()).filter((args) => args.target === "article").length).toBe(1);
  await page.locator(".patch-actions .chip").first().click();
  await expect.poll(async () => (await opens()).filter((args) => args.target === "index").length).toBe(1);
  expect((await opens())[0]).toMatchObject({ family: "16.18" });

  const notesBefore = (await invokeCalls(page, "get_patch_notes")).length;
  await page.locator(".patch-actions .chip").nth(1).click();
  await expect.poll(async () => (await invokeCalls(page, "get_patch_notes")).length).toBeGreaterThan(notesBefore);
});
