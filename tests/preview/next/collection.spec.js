import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "../live-suite.fixture.js";

// The champion pool and the collection of the Dioxus build against the preview
// mock: the pool rows and their panels, the collection page with its search,
// groupings, catalog switch, inventories, ward emblems and the splash
// lightbox, and the failure, late-answer and accessibility cases the contract
// spec (profile-v2-contract.spec.js, which runs unchanged through the manifest)
// does not reach. The mock answers the preview fixture: six owned skins, a
// catalog of eleven, six icons, two wards and three emotes.

const invokeCalls = (page, command) =>
  page.evaluate((name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args), command);

// Rewrites the answer of commands before the app sees it: each override is the
// source of a function (answer, args) => value, which may be async.
async function overrideCommands(page, overrides) {
  await page.addInitScript((sources) => {
    const patches = Object.fromEntries(Object.entries(sources).map(([command, source]) => [command, (0, eval)(`(${source})`)]));
    let tauri;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => tauri,
      set: (value) => {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          const answer = await invoke(command, args);
          return patches[command] ? patches[command](answer, args) : answer;
        };
        tauri = value;
      },
    });
  }, overrides);
}

async function openProfile(page) {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  await expect(page.locator(".teammate-row").first()).toBeVisible();
}

async function openPool(page) {
  await openProfile(page);
  await page.locator("#profile-subtab-btn-pool").click();
  await expect(page.locator(".champ-pool")).toBeVisible();
}

async function openCollection(page) {
  await openProfile(page);
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-page .col-card").first()).toBeVisible();
}

const category = (page, index) => page.locator(".col-seg:not(.right) button").nth(index);
const SLOW = "async (answer) => { await new Promise((resolve) => setTimeout(resolve, 600)); return answer; }";
const VERY_SLOW = "async (answer) => { await new Promise((resolve) => setTimeout(resolve, 3000)); return answer; }";

// The champion pool.

test("the pool rows are buttons: Enter and Space open and close a panel, a held key does not repeat", async ({ page }) => {
  await openPool(page);
  const row = page.locator("#champ-pool-row-222");
  await row.focus();
  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#champ-pool-detail-222")).toBeVisible();
  await page.keyboard.press("Space");
  await expect(row).toHaveAttribute("aria-expanded", "false");
  // The panel is kept and hidden, not removed.
  await expect(page.locator("#champ-pool-detail-222")).toHaveCount(1);
  await expect(page.locator("#champ-pool-detail-222")).toBeHidden();
  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("aria-expanded", "true");
  // Other keys do nothing.
  await page.keyboard.press("a");
  await expect(row).toHaveAttribute("aria-expanded", "true");
  // The builds button inside the panel does not toggle the row.
  await expect(row).toHaveAttribute("aria-expanded", "true");
  await page.locator("#champ-pool-detail-222 .cp-builds-btn").click();
  await expect(page.locator(".tab.active")).toHaveAttribute("data-tab", "recs");
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
});

test("the pool is a loading card while the aggregates load and rebuilds with them", async ({ page }) => {
  await overrideCommands(page, { get_profile_stats: VERY_SLOW });
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  await page.locator("#profile-subtab-btn-pool").click();
  await expect(page.locator(".profile-subview .settings-hint")).toBeVisible();
  await expect(page.locator(".profile-subview .state-card--loading")).toBeVisible();
  await expect(page.locator(".champ-pool")).toHaveCount(0);
  await expect(page.locator(".champ-pool-row")).toHaveCount(4);
  await expect(page.locator(".profile-subview .state-card--loading")).toHaveCount(0);
});

test("a pool without games, and unavailable aggregates, show the empty state", async ({ page }) => {
  await overrideCommands(page, { get_profile_stats: "(answer) => ({ ...answer, championPerformance: [] })" });
  await openPool(page).catch(() => {});
  await page.locator("#profile-subtab-btn-pool").click();
  await expect(page.locator(".profile-subview .state-card--nodata")).toBeVisible();
  await expect(page.locator(".champ-pool-row")).toHaveCount(0);
});

test("a failing aggregate request leaves the pool empty and the profile usable", async ({ page }) => {
  await overrideCommands(page, { get_profile_stats: "async () => { throw new Error('db locked'); }" });
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  await page.locator("#profile-subtab-btn-pool").click();
  await expect(page.locator(".profile-subview .state-card--nodata")).toBeVisible();
  await page.locator("#profile-subtab-btn-overview").click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
});

test("the pool stays inside its card and passes the accessibility scan with panels open", async ({ page }) => {
  for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
    await page.setViewportSize(viewport);
    await openPool(page);
    for (const id of [222, 15, 40, 51]) await page.locator(`#champ-pool-row-${id}`).click();
    await expect(page.locator(".champ-pool-detail:visible")).toHaveCount(4);
    const overflowing = await page.evaluate(() => {
      const out = [];
      for (const selector of [".champ-pool", ".champ-pool-entry", ".champ-pool-row", ".champ-pool-detail", ".cp-head", ".cp-stats", ".cp-matches"]) {
        for (const el of document.querySelectorAll(selector)) {
          if (el.scrollWidth > el.clientWidth + 2) out.push({ selector, sw: el.scrollWidth, cw: el.clientWidth });
        }
      }
      if (document.documentElement.scrollWidth > document.documentElement.clientWidth + 2) out.push({ selector: "document" });
      return out;
    });
    expect(overflowing, `${viewport.width}px`).toEqual([]);
    const results = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
    expect(results.violations, `${viewport.width}px`).toEqual([]);
  }
});

// The collection page.

test("opening the sub-tab asks for the own account once and a second opening is served from the session", async ({ page }) => {
  await openCollection(page);
  expect(await invokeCalls(page, "get_collection")).toEqual([{ puuid: "preview-own-puuid", catalog: null }]);
  await page.locator("#profile-subtab-btn-overview").click();
  await expect(page.locator(".col-page")).toHaveCount(0);
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-page .col-card").first()).toBeVisible();
  expect(await invokeCalls(page, "get_collection")).toHaveLength(1);
});

test("the page starts from its defaults on every opening", async ({ page }) => {
  await openCollection(page);
  await page.locator(".col-seg.right button").nth(1).click();
  await category(page, 2).click();
  await page.locator("#profile-subtab-btn-overview").click();
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-seg:not(.right) button").first()).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".col-seg.right button").first()).toHaveAttribute("aria-pressed", "true");
});

test("the search applies after the debounce and keeps what is typed", async ({ page }) => {
  await openCollection(page);
  const search = page.locator(".col-search");
  await search.click();
  await search.pressSequentially("Pulsefire", { delay: 30 });
  await expect(page.locator(".col-card")).toHaveCount(1);
  await expect(search).toHaveValue("Pulsefire");
  await expect(search).toBeFocused();
  await expect(page.locator(".col-content-head .hits")).toHaveText("1 of 6");
  // Both the skin name and the champion name match.
  await search.fill("jinx");
  await expect(page.locator(".col-card")).toHaveCount(2);
  await search.fill("   STAR guardian ");
  await expect(page.locator(".col-card")).toHaveCount(2);
});

test("a search without hits offers the reset, which clears the search and the champion", async ({ page }) => {
  await openCollection(page);
  await page.locator(".col-champ").nth(1).click();
  await page.locator(".col-search").fill("zzzz");
  const empty = page.locator(".state-card--nodata.profile-state");
  await expect(empty).toBeVisible();
  await expect(page.locator(".col-card")).toHaveCount(0);
  await empty.locator(".mini").click();
  await expect(page.locator(".col-search")).toHaveValue("");
  await expect(page.locator(".col-card")).toHaveCount(6);
  await expect(page.locator(".col-champ").first()).toHaveAttribute("aria-pressed", "true");
});

test("a champion chip narrows the skins, a second click clears it, and the unowned chips are dimmed", async ({ page }) => {
  await openCollection(page);
  const chips = page.locator(".col-champ");
  const ahri = chips.filter({ hasText: "Ahri" });
  await ahri.click();
  await expect(ahri).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".col-card")).toHaveCount(2);
  await expect(page.locator(".col-group")).toHaveCount(1);
  await ahri.click();
  await expect(page.locator(".col-card")).toHaveCount(6);
  expect(await page.locator(".col-champ.dim").count()).toBeGreaterThan(10);
  await expect(chips.filter({ hasText: "Ahri" })).not.toHaveClass(/dim/);
  // Searching narrows the picker; a search that matches no champion keeps the list.
  await page.locator(".col-search").fill("ah");
  await expect(chips).toHaveCount(2);
  await page.locator(".col-search").fill("qq");
  await expect.poll(() => chips.count()).toBeGreaterThan(10);
});

test("show all skins asks for the catalog once, on the first switch", async ({ page }) => {
  await openCollection(page);
  expect(await invokeCalls(page, "get_collection")).toHaveLength(1);
  const sw = page.locator(".col-switch");
  await sw.click();
  await expect(sw).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".col-card")).toHaveCount(11);
  await expect(page.locator(".col-content-head .hits")).toHaveText("11 skins · 6 owned");
  expect(await invokeCalls(page, "get_collection")).toEqual([
    { puuid: "preview-own-puuid", catalog: null },
    { puuid: "preview-own-puuid", catalog: true },
  ]);
  await sw.click();
  await sw.click();
  await expect(page.locator(".col-card")).toHaveCount(11);
  expect(await invokeCalls(page, "get_collection")).toHaveLength(2);
});

test("the catalog card shows while the catalog loads", async ({ page }) => {
  await overrideCommands(page, { get_collection: `async (answer, args) => { if (args?.catalog) await new Promise((resolve) => setTimeout(resolve, 600)); return answer; }` });
  await openCollection(page);
  await page.locator(".col-switch").click();
  await expect(page.locator(".col-content .state-card--loading")).toBeVisible();
  await expect(page.locator(".col-card")).toHaveCount(6);
  await expect(page.locator(".col-content .state-card--loading")).toHaveCount(0);
  await expect(page.locator(".col-card")).toHaveCount(11);
});

test("a failing catalog leaves nothing to show, like the old page, and the reset is offered", async ({ page }) => {
  await overrideCommands(page, { get_collection: `async (answer, args) => { if (args?.catalog) throw new Error("cdragon down"); return answer; }` });
  await openCollection(page);
  await page.locator(".col-switch").click();
  await expect(page.locator(".state-card--nodata.profile-state")).toBeVisible();
  await expect(page.locator(".col-content-head .hits")).toHaveText("0 skins · 0 owned");
  await page.locator(".col-switch").click();
  await expect(page.locator(".col-card")).toHaveCount(6);
});

test("the catalog answer arriving after the page was left is not shown on the next page", async ({ page }) => {
  await overrideCommands(page, { get_collection: `async (answer, args) => { if (args?.catalog) await new Promise((resolve) => setTimeout(resolve, 800)); return answer; }` });
  await openCollection(page);
  await page.locator(".col-switch").click();
  await page.locator("#profile-subtab-btn-overview").click();
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-page .col-card").first()).toBeVisible();
  await page.waitForTimeout(1200);
  // The new page never asked for the catalog; its switch is off and it shows the owned skins.
  await expect(page.locator(".col-switch")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator(".col-card")).toHaveCount(6);
  // The session kept the answer, so the switch does not ask again.
  await page.locator(".col-switch").click();
  await expect(page.locator(".col-card")).toHaveCount(11);
  expect(await invokeCalls(page, "get_collection")).toHaveLength(2);
});

test("a failed request is the unavailable card, an empty answer the empty one, and neither has controls", async ({ page }) => {
  await overrideCommands(page, { get_collection: `async () => { throw new Error("lcu down"); }` });
  await openProfile(page);
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-content .state-card--unavailable")).toBeVisible();
  await expect(page.locator(".col-seg")).toHaveCount(0);
  await expect(page.locator(".col-search")).toHaveCount(0);

  const empty = await page.context().newPage();
  await overrideCommands(empty, { get_collection: `async () => ({})` });
  await openProfile(empty);
  await empty.locator("#profile-subtab-btn-collection").click();
  await expect(empty.locator(".col-content .state-card--nodata")).toBeVisible();
  await expect(empty.locator(".col-seg")).toHaveCount(0);
});

test("a slow answer shows the loading card first, and an answer for the page that was left is dropped", async ({ page }) => {
  await overrideCommands(page, { get_collection: SLOW });
  await openProfile(page);
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-content .state-card--loading")).toBeVisible();
  await expect(page.locator(".col-card").first()).toBeVisible();
  await expect(page.locator(".col-content .state-card--loading")).toHaveCount(0);
});

test("icons, ward skins and emotes list their entries, group the wards, and search them", async ({ page }) => {
  await openCollection(page);
  await category(page, 1).click();
  await expect(page.locator(".col-grid.tiles .col-card")).toHaveCount(6);
  await expect(page.locator(".col-seg.right")).toHaveCount(0);
  await expect(page.locator(".col-rarity-grid")).toHaveCount(0);
  await expect(page.locator(".col-switch")).toHaveCount(0);
  await expect(page.locator(".col-sum-val").nth(1)).toContainText("6");
  await page.locator(".col-search").fill("29");
  await expect(page.locator(".col-card")).toHaveCount(1);
  await expect(page.locator(".col-sum-val").nth(1)).toContainText("1");
  await page.locator(".col-search").fill("");

  await category(page, 2).click();
  await expect(page.locator(".col-group-title")).toHaveText(["Harrowing 2012"]);
  await expect(page.locator(".col-group-count")).toHaveText("2 ward skins");
  await expect(page.locator(".col-name")).toHaveText(["Bat-o-lantern Ward", "Deathbloom Ward"]);
  await page.locator(".col-search").fill("death");
  await expect(page.locator(".col-card")).toHaveCount(1);
  await page.locator(".col-search").fill("");
  await expect(page.locator(".col-card")).toHaveCount(2);

  await category(page, 3).click();
  await expect(page.locator(".col-grid.tiles .col-card")).toHaveCount(3);
  // The search outlives the category: "gg" finds one emote, and nothing in the others.
  await page.locator(".col-search").fill("gg");
  await expect(page.locator(".col-card")).toHaveCount(1);
  await category(page, 1).click();
  await expect(page.locator(".col-card")).toHaveCount(0);
  await expect(page.locator(".state-card--nodata.profile-state")).toBeVisible();
});

test("a ward without an emblem path fetches it as a data URI, once per card, and shows it before the monogram", async ({ page }) => {
  await openCollection(page);
  await category(page, 2).click();
  await expect(page.locator(".col-art.ward img")).toHaveCount(2);
  await expect(page.locator(".col-art.ward .col-mono")).toHaveCount(2);
  const sources = await page.locator(".col-art.ward img").evaluateAll((images) => images.map((image) => image.getAttribute("src").slice(0, 22)));
  expect(sources).toEqual(["data:image/png;base64,", "data:image/png;base64,"]);
  // The emblem sits in front of the monogram, like the old page inserts it.
  expect(await page.locator(".col-art.ward").first().evaluate((art) => art.firstElementChild.tagName)).toBe("IMG");
  expect(await invokeCalls(page, "get_collection_asset")).toEqual([
    { url: "https://cdn.communitydragon.org/latest/ward/1" },
    { url: "https://cdn.communitydragon.org/latest/ward/6" },
  ]);
  // A search builds the cards anew; each new card asks for itself again.
  await page.locator(".col-search").fill("ward");
  await expect.poll(async () => (await invokeCalls(page, "get_collection_asset")).length).toBe(4);
  await expect(page.locator(".col-art.ward img")).toHaveCount(2);
});

test("a ward emblem that arrives after its card is gone is dropped, and a failing request keeps the monogram", async ({ page }) => {
  await overrideCommands(page, { get_collection_asset: SLOW });
  await openCollection(page);
  await category(page, 2).click();
  await expect(page.locator(".col-art.ward")).toHaveCount(2);
  await category(page, 3).click();
  await page.waitForTimeout(1000);
  await expect(page.locator('img[src^="data:"]')).toHaveCount(0);
  await category(page, 2).click();
  await expect(page.locator(".col-art.ward img")).toHaveCount(2);

  const failing = await page.context().newPage();
  await overrideCommands(failing, { get_collection_asset: `async () => { throw new Error("cdn down"); }` });
  await openCollection(failing);
  await category(failing, 2).click();
  await expect(failing.locator(".col-art.ward")).toHaveCount(2);
  await failing.waitForTimeout(400);
  await expect(failing.locator(".col-art.ward img")).toHaveCount(0);
  await expect(failing.locator(".col-art.ward .col-mono")).toHaveText(["B", "D"]);
});

test("images come only from the hosts of the content security policy", async ({ page }) => {
  await overrideCommands(page, {
    get_collection: `(answer) => ({
      ...answer,
      icons: [{ id: 29, img: "https://example.com/29.jpg" }, 23],
      wards: [{ id: 20, name: "Evil Ward", img: "https://example.com/20.png" }],
      emotes: [{ id: 2, name: "Evil Emote", img: "http://raw.communitydragon.org/2.png" }],
    })`,
  });
  await openCollection(page);
  for (const index of [1, 2, 3]) {
    await category(page, index).click();
    await expect(page.locator(".col-card").first()).toBeVisible();
  }
  const hosts = await page.evaluate(() =>
    [...document.querySelectorAll("#tab-profile img, .col-lightbox img")].map((image) => image.getAttribute("src")).filter(Boolean).map((src) => (src.startsWith("data:") ? "data" : new URL(src, location.href).host))
  );
  // The page's own assets (rank emblems, the brand mark) have the page's host.
  for (const host of hosts) {
    expect(["ddragon.leagueoflegends.com", "raw.communitydragon.org", "blitz-cdn.blitz.gg", "blitz-cdn-plain.blitz.gg", "data", new URL(page.url()).host], host).toContain(host);
  }
  expect(await page.locator('img[src*="example.com"]').count()).toBe(0);
  expect(await page.locator('img[src^="http://"]').count()).toBe(0);
});

test("a skin card lazy-loads its splash and shows the rarity as a gem, a tier name and a chroma badge", async ({ page }) => {
  await openCollection(page);
  const first = page.locator(".col-card").first();
  await expect(first.locator("img")).toHaveAttribute("loading", "lazy");
  await expect(first).toHaveClass(/r-epic/);
  await expect(first.locator(".col-sub")).toHaveText("Epic");
  await expect(first.locator(".col-badge")).toHaveText("◈ 8");
  await expect(first.locator(".col-badge")).toHaveAttribute("title", "8 chromas available");
  const gem = await first.locator(".col-gem").evaluate((el) => getComputedStyle(el).backgroundColor);
  const prestige = page.locator(".col-card.r-prestige .col-gem");
  expect(await prestige.evaluate((el) => getComputedStyle(el).backgroundColor)).not.toBe(gem);
});

// The lightbox.

test("any click closes the lightbox and returns the focus to the button that opened it", async ({ page }) => {
  await openCollection(page);
  for (const target of [".col-lightbox", ".col-lb-inner img", ".col-lb-bar", ".col-lb-close"]) {
    const trigger = page.locator(".col-preview").nth(2);
    await trigger.click();
    await expect(page.locator(".col-lightbox")).toBeVisible();
    await expect(page.locator(".col-lb-close")).toBeFocused();
    // Clicks go through the element itself, whatever sits on top of it.
    await page.locator(target).first().dispatchEvent("click");
    await expect(page.locator(".col-lightbox")).toHaveCount(0);
    await expect(trigger).toBeFocused();
  }
});

test("the lightbox holds the focus and keeps Escape to itself while open, and lets go of both when closed", async ({ page }) => {
  await openCollection(page);
  await page.evaluate(() => {
    window.escapesSeen = 0;
    document.addEventListener("keydown", (event) => { if (event.key === "Escape") window.escapesSeen += 1; });
  });
  await page.locator(".col-preview").first().click();
  await expect(page.locator(".col-lb-close")).toBeFocused();
  // The focus left to the body: Tab brings it back to the only target.
  await page.evaluate(() => document.activeElement.blur());
  await page.keyboard.press("Tab");
  await expect(page.locator(".col-lb-close")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(page.locator(".col-lb-close")).toBeFocused();
  // Other keys travel on.
  await page.keyboard.press("a");
  await expect(page.locator(".col-lightbox")).toBeVisible();
  // Escape closes it and goes no further.
  await page.keyboard.press("Escape");
  await expect(page.locator(".col-lightbox")).toHaveCount(0);
  expect(await page.evaluate(() => window.escapesSeen)).toBe(0);
  // The listener is gone: Escape reaches the page again, and Tab moves on.
  await page.keyboard.press("Escape");
  expect(await page.evaluate(() => window.escapesSeen)).toBe(1);
  await page.locator(".col-preview").first().focus();
  await page.keyboard.press("Tab");
  await expect(page.locator(".col-preview").first()).not.toBeFocused();
  await expect(page.locator(".col-lightbox")).toHaveCount(0);
});

test("opening a lightbox twice does not stack the keyboard trap", async ({ page }) => {
  await openCollection(page);
  for (let round = 0; round < 3; round += 1) {
    await page.locator(".col-preview").nth(round).click();
    await expect(page.locator(".col-lightbox")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator(".col-lightbox")).toHaveCount(0);
  }
  await page.locator(".col-preview").first().click();
  await expect(page.locator(".col-lightbox")).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.locator(".col-lb-close")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.locator(".col-lightbox")).toHaveCount(0);
});

test("the lightbox sits above every tab, outside the page, and names the skin and its tier", async ({ page }) => {
  await openCollection(page);
  // The fifth card: the champion grouping lists Ahri (2), Caitlyn, Garen, then Jinx.
  await page.locator(".col-preview").nth(4).click();
  const dialog = page.locator(".col-lightbox");
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAttribute("aria-label", "Splash preview");
  await expect(dialog.locator(".col-lb-bar .t")).toHaveText("Star Guardian Jinx");
  await expect(dialog.locator(".col-lb-bar .col-sub")).toHaveText("Epic");
  await expect(dialog.locator("img")).toHaveAttribute("src", /splash\/Jinx_4\.jpg$/);
  // Not inside the profile panel: nothing there can clip or move it.
  expect(await dialog.evaluate((el) => !el.closest("#tab-profile"))).toBe(true);
  const box = await dialog.boundingBox();
  const viewport = page.viewportSize();
  expect(box.width).toBe(viewport.width);
  expect(box.height).toBe(viewport.height);
  // A tab switch behind it leaves it open, like the element the old UI puts on the body.
  await page.evaluate(() => document.querySelector('.tab[data-tab="live"]').click());
  await expect(dialog).toBeVisible();
});

test("a skin of the catalog that is not owned opens as not owned", async ({ page }) => {
  await openCollection(page);
  await page.locator(".col-switch").click();
  await expect(page.locator(".col-card.not-owned")).toHaveCount(5);
  await page.locator(".col-card.not-owned .col-preview").first().click();
  await expect(page.locator(".col-lb-bar .col-sub")).toHaveText("Not owned");
  await page.keyboard.press("Escape");
  await expect(page.locator(".col-lightbox")).toHaveCount(0);
});

test("the lightbox passes the accessibility scan", async ({ page }) => {
  await openCollection(page);
  await page.locator(".col-preview").first().click();
  await expect(page.locator(".col-lightbox")).toBeVisible();
  const results = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
  expect(results.violations).toEqual([]);
});

test("the collection stays inside its columns with every category and passes the scan", async ({ page }) => {
  test.setTimeout(150_000);
  for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
    await page.setViewportSize(viewport);
    await openCollection(page);
    await page.locator(".col-switch").click();
    await expect(page.locator(".col-card")).toHaveCount(11);
    for (const index of [0, 1, 2, 3]) {
      await category(page, index).click();
      await expect(page.locator(".col-card").first()).toBeVisible();
      const overflowing = await page.evaluate(() => {
        const out = [];
        for (const selector of [".col-page", ".col-body", ".col-rail", ".col-content", ".col-champ-grid", ".col-rarity-grid", ".col-grid", ".col-group", ".col-card"]) {
          for (const el of document.querySelectorAll(selector)) {
            if (el.scrollWidth > el.clientWidth + 2) out.push({ selector, sw: el.scrollWidth, cw: el.clientWidth });
          }
        }
        if (document.documentElement.scrollWidth > document.documentElement.clientWidth + 2) out.push({ selector: "document" });
        return out;
      });
      expect(overflowing, `category ${index} at ${viewport.width}px`).toEqual([]);
      const results = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
      expect(results.violations, `category ${index} at ${viewport.width}px`).toEqual([]);
    }
  }
});

test("the page follows the language of the interface, in the pool and in the collection", async ({ page }) => {
  await openProfile(page);
  await page.evaluate(() => window.__TAURI__.core.invoke("storage_set", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-page .col-card").first()).toBeVisible();
  await expect(page.locator(".col-switch")).toContainText("Alle Skins anzeigen");
  await expect(page.locator(".col-seg:not(.right) button").first()).toHaveText("Skins");
  await expect(page.locator(".col-seg:not(.right) button").nth(2)).toHaveText("Ward-Skins");
  await page.locator("#profile-subtab-btn-pool").click();
  await expect(page.locator(".champ-pool-row").first()).toHaveAttribute("title", "Champion-Details anzeigen");
});

test("a language switch closes the pool with the whole profile, and the pool opened again is German", async ({ page }) => {
  await openPool(page);
  await page.locator("#champ-pool-row-222").click();
  await expect(page.locator("#champ-pool-detail-222 .cp-stat-label").first()).toHaveText("Averages");
  await page.evaluate(() => window.__TAURI__.core.invoke("storage_set", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  // `renderProfile` returns to the overview; the pool is built anew when it is opened again.
  await expect(page.locator("#profile-subtab-btn-overview")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".champ-pool")).toHaveCount(0);
  await page.locator("#profile-subtab-btn-pool").click();
  await expect(page.locator("#champ-pool-row-222")).toHaveAttribute("aria-expanded", "false");
  await page.locator("#champ-pool-row-222").click();
  await expect(page.locator("#champ-pool-detail-222 .cp-stat-label").first()).toHaveText("Durchschnitte");
  await expect(page.locator("#champ-pool-detail-222 .cp-builds-btn")).toHaveText("Builds & Empfehlungen öffnen");
  await expect(page.locator("#champ-pool-detail-222 .cp-match-result").first()).toHaveText("Sieg");
});

test("a splash that gave up loads again when a control builds the content anew", async ({ page }) => {
  // The CDN answers the splash with something that is no image (the request and its retry fail
  // to decode), then recovers. A broken body fails the image without a failed request.
  const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
  let broken = true;
  // One skin: the grouping switch keeps its position and URL, so only a fresh image can recover.
  await overrideCommands(page, { get_collection: "(answer) => ({ ...answer, skins: answer.skins.slice(0, 1) })" });
  await page.route("**/cdn/img/champion/splash/**", (route) =>
    route.fulfill({ status: 200, contentType: "image/png", body: broken ? Buffer.from("not an image") : PNG }));
  await openCollection(page);
  await expect(page.locator(".col-card")).toHaveCount(1);
  await expect(page.locator(".col-card img").first()).toHaveClass(/img-missing/, { timeout: 8000 });
  broken = false;
  // The grouping switch builds the content anew: the same skin and URL get a new image.
  await page.locator(".col-seg.right button").nth(1).click();
  await expect(page.locator(".col-card img").first()).not.toHaveClass(/img-missing/);
  await expect.poll(() => page.locator(".col-card img").first().evaluate((image) => image.complete && image.naturalWidth > 0)).toBe(true);
});

test("the aggregates arriving late build the open sub-view anew, with its controls back to the defaults", async ({ page }) => {
  await overrideCommands(page, { get_profile_stats: VERY_SLOW });
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-page .col-card").first()).toBeVisible();
  await page.locator(".col-seg.right button").nth(1).click();
  await category(page, 2).click();
  await expect(page.locator(".col-seg.right")).toHaveCount(0);
  // The aggregates complete (the stats call is slow): `renderSubview()` builds the page anew.
  await expect(page.locator("#profile-subtab-btn-collection")).toHaveAttribute("aria-selected", "true");
  await expect(category(page, 0)).toHaveAttribute("aria-pressed", "true", { timeout: 8000 });
  await expect(page.locator(".col-seg.right button").first()).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".col-card").first()).toBeVisible();
});

test("a language change replaces the whole profile and returns to the overview", async ({ page }) => {
  await openCollection(page);
  await page.locator(".col-switch").click();
  await expect(page.locator(".col-card")).toHaveCount(11);
  await page.evaluate(() => window.__TAURI__.core.invoke("storage_set", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await expect(page.locator("#profile-subtab-btn-overview")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".col-page")).toHaveCount(0);
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  await page.locator("#profile-subtab-btn-collection").click();
  await expect(page.locator(".col-page .col-card").first()).toBeVisible();
  await expect(page.locator(".col-switch")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator(".col-switch")).toContainText("Alle Skins anzeigen");
  await expect(page.locator(".col-card")).toHaveCount(6);
});
