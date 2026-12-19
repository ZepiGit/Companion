import { DICTIONARY, expect, invokeCalls, stored, test } from "../live-suite.fixture.js";

test("personal performance is opt-in and keyboard reachable", async ({ page }) => {
  await page.goto("/?preview=ingame-jinx&pet=off");
  await expect(page.locator("#live-performance-card")).toBeHidden();
  await page.locator("#customize-btn").click();
  const toggle = page.locator("#customize-progress-toggle");
  await toggle.focus();
  await page.keyboard.press("Space");
  await expect.poll(() => stored(page, "liveProgress_v1")).toBe("1");
  await page.locator("#close-drawer-btn").click();
  await expect(page.locator("#live-performance-card")).toBeVisible();
  await page.locator("#live-performance-details > summary").focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("#live-performance-details")).toHaveAttribute("open", "");
});

async function optIn(page, scenario) {
  await page.goto(`/?preview=${scenario}&pet=off`);
  await page.locator("#customize-btn").click();
  await page.locator("#customize-progress-toggle").check();
  await page.locator("#close-drawer-btn").click();
  await expect(page.locator("#live-performance-card")).toBeVisible();
  return page.locator("#live-performance-card .live-performance-stat dt");
}

test("alternate modes omit Rift-only performance lines", async ({ page }) => {
  const riftOnly = [DICTIONARY["live.progress.wards"].en, DICTIONARY["live.progress.spike"].en];
  // Control: on the Rift the ward line exists, so the selector really finds the lines.
  const rift = await optIn(page, "ingame-jinx");
  await expect(rift.filter({ hasText: DICTIONARY["live.progress.wards"].en })).toHaveCount(1);
  const aram = await optIn(page, "ingame-aram");
  for (const label of riftOnly) {
    await expect(aram.filter({ hasText: label })).toHaveCount(0);
  }
});

test("the build window line comes from the player's own earlier games, on the Rift only", async ({ page }) => {
  const source = DICTIONARY["live.progress.windowSource"].en.replace("{n}", "6");
  const line = page.locator("#live-performance-card .live-performance-window");
  // Rift control: six own matching games (the foreign-account row is dropped) give the window.
  await optIn(page, "ingame-jinx");
  await expect(line).toBeVisible();
  await expect(line).toHaveAttribute("data-window-games", "6");
  await expect(line.locator(".live-performance-source")).toHaveText(source);
  await expect(line.locator("dt")).toHaveText(DICTIONARY["live.progress.window"].en.replace("{item}", "Infinity Edge"));
  await expect(line.locator("dd").first()).toContainText("16:15\u201318:45");
  await expect(line.locator("dd").first()).toContainText("23:00");
  // One timeline per own matching game, each asked once; never the foreign row's game.
  const timelines = (await invokeCalls(page, "get_match_timeline")).map((args) => args.gameId).sort();
  expect(timelines).toEqual([9_100_001, 9_100_002, 9_100_003, 9_100_004, 9_100_005, 9_100_006]);
  // ARAM: the line does not exist and no history is read for it.
  await optIn(page, "ingame-aram");
  await expect(line).toHaveCount(0);
  // Other pages may read the unfiltered history; the window always asks for its queue.
  const queued = (calls) => calls.filter((args) => args.queueId != null);
  expect(queued(await invokeCalls(page, "get_match_history"))).toEqual([]);
});

test("a switched-off performance card reads no history", async ({ page }) => {
  await page.goto("/?preview=ingame-jinx&pet=off");
  await expect(page.locator("#next-row")).toBeVisible();
  await page.evaluate(() => window.previewRuntime.replaySettled());
  await expect(page.locator("#live-performance-card")).toBeHidden();
  const history = await invokeCalls(page, "get_match_history");
  expect(history.filter((args) => args.queueId != null)).toEqual([]);
  expect(await invokeCalls(page, "get_match_timeline")).toEqual([]);
});
