import { expect, inside, profilePage as profile, separateChildren, test } from "./live-suite.fixture.js";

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
