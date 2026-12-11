import { expect, inside, separateChildren, test } from "./live-suite.fixture.js";

async function profile(page, scale = 1) {
  await page.goto(`/?preview=dashboard&scale=${scale}`);
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // The initial cached view is deliberately immediate. Wait for its actual
  // local response and sidebar before injecting a stress profile; otherwise
  // the still-pending initial request replaces the test's profile mid-measurement.
  await expect.poll(() => page.evaluate(() => displayedProfileCached)).toBe(false);
  await expect(page.locator(".teammate-row")).toHaveCount(3);
  await page.evaluate(async () => {
    await document.fonts.ready;
    const animations = document.getAnimations().filter((animation) =>
      animation.effect?.target?.closest?.("#tab-profile") && animation.effect.getTiming().iterations !== Infinity);
    await Promise.allSettled(animations.map((animation) => animation.finished));
  });
}

for (const account of ["own", "foreign", "cached"]) for (const hasRanks of [false, true]) {
  test(`identity actions precede historical ranks and tabs: ${account}, ranks=${hasRanks}`, async ({ page }) => {
    if (!hasRanks) {
      // Replace only the fixture response before main.js captures invoke.
      await page.addInitScript(() => {
        Object.defineProperty(window, "__TAURI__", {
          configurable: true,
          set(value) {
            const invoke = value.core.invoke;
            value.core.invoke = (command, args) => command === "get_season_ranks" ? Promise.resolve([]) : invoke(command, args);
            Object.defineProperty(window, "__TAURI__", { configurable: true, writable: true, value });
          },
        });
      });
    }
    await profile(page);
    if (hasRanks) await expect(page.locator(".profile-season-content")).toBeVisible();
    await page.evaluate(({ account, hasRanks }) => {
      const data = { ...displayedProfileData, gameName: "AnExtremelyLongRiotIdentifier", tagLine: "LONG5", seasonRanks: hasRanks ? displayedProfileData.seasonRanks : [] };
      if (account === "foreign") data.puuid = "preview-foreign-layout";
      profileView = account === "foreign" ? "foreign" : "own";
      renderProfile(data, account === "foreign", account === "cached");
    }, { account, hasRanks });
    await expect(page.locator(".profile-name")).toHaveText("AnExtremelyLongRiotIdentifier");
    const head = page.locator(".profile-head"), hero = page.locator(".profile-hero");
    for (const selector of [".profile-name", ".profile-tag", ".profile-head-icon", ".profile-favorite-toggle"]) {
      inside(await head.locator(selector).boundingBox(), await hero.boundingBox(), selector);
    }
    await separateChildren(head, ":scope > *");
    if (hasRanks) await expect(page.locator(".profile-season-content")).toBeVisible();
    else await expect(page.locator(".profile-season-content")).toBeHidden();
    expect(await page.evaluate(({ hasRanks, account }) => {
      const head = document.querySelector(".profile-head"), ranks = document.querySelector(".profile-season-content"), tabs = document.querySelector(".profile-subtabs");
      const favorites = document.querySelector(".profile-favorites");
      const follows = (a, b) => !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
      const content = account === "foreign" ? document.querySelector(".profile-ranks") : document.querySelector(".profile-subview");
      const order = follows(head, ranks) && follows(ranks, favorites) && follows(favorites, content)
        && (account === "foreign" ? !tabs : follows(ranks, tabs) && follows(tabs, favorites));
      const firstAfterHero = tabs || favorites;
      return order && (!hasRanks || head.getBoundingClientRect().bottom <= ranks.getBoundingClientRect().top)
        && document.querySelector(".profile-hero").getBoundingClientRect().bottom <= firstAfterHero.getBoundingClientRect().top;
    }, { hasRanks, account })).toBe(true);
    await expect(page.locator(".profile-favorite-toggle")).toBeVisible();
    if (account === "cached") await expect(page.locator(".profile-cache-notice")).toBeVisible();
    if (account === "foreign") await expect(page.locator(".profile-back-btn")).toBeVisible();
  });
}
