import { DICTIONARY, bootedApp, expect, invokeCalls, test } from "../live-suite.fixture.js";

// The build-source comparison disclosure (champs/detail/comparison.rs)
// against the preview mock: the champ-select-ahri recommendation carries
// two source rows (op.gg and lolalytics, agreeing except on the third
// core item). Opening the disclosure only unfolds the already-loaded
// answer — it never fetches a provider again.

test("the source comparison disclosure unfolds both providers without a new fetch", async ({ page }) => {
  await bootedApp(page, "champ-select-ahri&pet=off");
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await page.locator("#rec-champ").fill("Ahri");
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: "Ahri" }).first().click();
  await expect(page.locator("#rec-content")).toBeVisible();

  const disclosure = page.locator("details#rec-source-comparison.src-cmp");
  await expect(disclosure).toBeVisible();
  await expect(disclosure.locator("summary")).toContainText(DICTIONARY["rec.sources.title"].en);
  await expect(page.locator(".src-cmp-chip")).toHaveCount(2);
  await expect(page.locator(".src-cmp-chip").nth(0)).toContainText("op.gg");
  await expect(page.locator(".src-cmp-chip").nth(0)).toContainText("EUW");
  await expect(page.locator(".src-cmp-chip").nth(1)).toContainText("lolalytics");
  await expect(page.locator(".src-cmp-chip").nth(1)).toContainText("GLOBAL");

  expect(await disclosure.evaluate((element) => element.open)).toBe(false);
  const fetchesBefore = (await invokeCalls(page, "fetch_recommendations")).length;

  await disclosure.locator("summary").click();
  await expect.poll(() => disclosure.evaluate((element) => element.open)).toBe(true);

  // Agreement is a glyph, not a colour: shared core items carry ✓, the
  // differing third core item carries ≠.
  const marks = await page.locator("#rec-source-comparison .src-cmp-mark").allTextContents();
  expect(marks.some((mark) => mark.includes("✓"))).toBe(true);
  expect(marks.some((mark) => mark.includes("≠"))).toBe(true);
  await expect(page.locator("#rec-source-comparison .src-cmp-chip .src-cmp-token")).toHaveCount(6);
  await expect(page.locator("#rec-source-comparison .src-cmp-hint")).toContainText(
    DICTIONARY["rec.sources.coreDiffers"].en,
  );

  // Opening rendered the held answer only: no provider was asked again.
  expect((await invokeCalls(page, "fetch_recommendations")).length).toBe(fetchesBefore);
});
