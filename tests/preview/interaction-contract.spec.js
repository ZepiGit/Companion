import { axeScan, bootedApp, expect, test } from "./live-suite.fixture.js";
import { interactionManifest, profileInteractionManifest } from "./interaction-manifest.js";

test("every shipped main-window touchpoint is classified", async ({ page }) => {
  await bootedApp(page);
  const manifest = [...interactionManifest, ...Object.values(profileInteractionManifest).flat()];
  // Scan the whole document, including hidden controls and dialogs outside #main.
  // Persistent shell nodes count once; identical markup on two tabs counts twice.
  const scanner = await page.evaluateHandle((entries) => {
    const seen = new WeakSet();
    const counts = Object.fromEntries(entries.map(({ key }) => [key, 0]));
    return (surface) => {
      const classified = new Map();
      const overlaps = [];
      for (const { key, selector } of entries) {
        for (const element of document.querySelectorAll(selector)) {
          if (classified.has(element)) overlaps.push({ surface, key, prior: classified.get(element), html: element.outerHTML });
          classified.set(element, key);
          if (!seen.has(element)) {
            seen.add(element);
            counts[key]++;
          }
        }
      }
      const touchpoints = document.querySelectorAll(
        "button, a[href], input, select, textarea, summary, [role=button], [role=option], [role=tab], [role=radio], [role=switch], [role=combobox], .card-drag-handle, .qp-tile, .chip-fav, .col-lightbox",
      );
      const unclassified = [...touchpoints].filter((element) => !classified.has(element)).map((element) => element.outerHTML);
      return { counts, overlaps, unclassified, classifiedCount: classified.size, touchpointCount: touchpoints.length };
    };
  }, manifest.map(({ key, selector }) => ({ key, selector })));
  const scan = async (surface) => {
    const result = await scanner.evaluate((collect, name) => collect(name), surface);
    expect(result.overlaps, surface).toEqual([]);
    expect(result.unclassified, surface).toEqual([]);
    expect(result.classifiedCount, surface).toBe(result.touchpointCount);
    return result.counts;
  };
  const openTab = async (name) => {
    await page.locator(`.tab[data-tab="${name}"]`).click();
    await expect(page.locator(`#tab-${name}`)).toHaveClass(/\bactive\b/);
  };

  await expect(page.locator("#live-empty")).toBeVisible();
  await scan("live");
  await page.locator("#customize-btn").click();
  await expect(page.locator("#customize-drawer")).toBeVisible();
  await scan("live/customize");
  await page.locator("#close-drawer-btn").press("Enter");
  await expect(page.locator("#customize-drawer")).toBeHidden();

  await openTab("recs");
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  const rank = page.locator("#rec-tier .dd-btn");
  await rank.click();
  await expect(rank).toHaveAttribute("aria-expanded", "true");
  await scan("recs");
  await rank.press("Escape");
  await page.locator("#champs-view-details").click();
  await expect(page.locator("#qp-grid .qp-star").first()).toBeVisible();
  await scan("recs/details");

  await openTab("builds");
  await expect(page.locator("#build-recommendations #qp-grid .qp-star").first()).toBeVisible();
  await scan("builds/recommendations");
  await page.locator("#build-view-editor").click();
  await expect(page.locator("#build-empty")).toBeVisible();
  await scan("builds");
  await openTab("patch");
  await expect(page.locator(".patch-article-head .chip")).toBeVisible();
  await scan("patch");

  await openTab("settings");
  for (const section of ["overlay", "appear", "app"]) {
    await page.locator(`#subtab-btn-${section}`).press("Enter");
    await expect(page.locator(`#subtab-${section}`)).toBeVisible();
    if (section === "overlay") await expect(page.locator("#overlay-master-toggle")).toBeEnabled();
    await scan(`settings/${section}`);
  }

  await openTab("profile");
  await expect(page.locator(".teammate-row").first()).toBeVisible();
  await page.locator(".match-row.expandable").nth(1).click();
  await expect(page.locator(".md-player-icon-btn").first()).toBeVisible();
  await scan("profile/overview + match detail");
  await page.locator("#profile-subtab-btn-pool").click();
  await page.locator("#champ-pool-row-222").click();
  await expect(page.locator("#champ-pool-detail-222")).toBeVisible();
  await scan("profile/pool");
  await page.locator("#profile-subtab-btn-collection").click();
  await page.locator(".col-preview").first().click();
  await expect(page.locator(".col-lb-close")).toBeFocused();
  const counts = await scan("profile/collection + lightbox");
  await scanner.dispose();

  const countMismatches = manifest
    .filter(({ key, count, dynamic }) => !dynamic && counts[key] !== count)
    .map(({ key, count }) => ({ key, expected: count, actual: counts[key] }));
  expect(countMismatches).toEqual([]);
});

// Guards the bottom-sheet layout: the customize drawer must not become a side panel that
// squeezes the cards or lets the tool buttons overlap the live recommendation's action row.
test("customize drawer docks at the bottom and keeps cards full-width", async ({ page }) => {
  await page.goto("/?preview=ingame-early");
  await expect(page.locator("#live-rec")).toBeVisible();
  await page.locator("#customize-btn").click();
  await expect(page.locator("#customize-drawer")).toBeVisible();
  // The sheet slides in with a transform transition. Measure only after its position has
  // been stable for two frames in a row, or the bottom value flickers.
  await page.waitForFunction(() => {
    const el = document.querySelector("#customize-drawer");
    const top = el.getBoundingClientRect().top;
    const prev = el.__prevTop;
    el.__prevTop = top;
    return prev !== undefined && Math.abs(prev - top) < 0.5;
  });

  const geo = await page.evaluate(() => {
    const vw = document.documentElement.clientWidth;
    const vh = window.innerHeight;
    const drawer = document.querySelector("#customize-drawer").getBoundingClientRect();
    const card = document.querySelector("#live-rec").getBoundingClientRect();
    const btn = document.querySelector("#live-act-overlay").getBoundingClientRect();
    const tool = document.querySelector("#live-rec .card-drag-handle").getBoundingClientRect();
    const overlaps = !(btn.right < tool.left || btn.left > tool.right || btn.bottom < tool.top || btn.top > tool.bottom);
    return {
      vw, vh,
      drawerWidth: drawer.width,
      drawerRight: drawer.right,
      drawerBottom: drawer.bottom,
      drawerTop: drawer.top,
      cardWidth: card.width,
      toolsOverlapActions: overlaps,
      hScroll: document.documentElement.scrollWidth > vw,
    };
  });

  expect(geo.drawerWidth).toBeGreaterThanOrEqual(geo.vw - 1);
  // The sheet ends at the window edge; wider, its close button sits off-screen.
  expect(geo.drawerRight).toBeLessThanOrEqual(geo.vw + 1);
  expect(Math.abs(geo.drawerBottom - geo.vh)).toBeLessThanOrEqual(1);
  expect(geo.drawerTop).toBeGreaterThan(geo.vh / 2);
  expect(geo.cardWidth).toBeGreaterThan(geo.vw * 0.8);
  expect(geo.toolsOverlapActions).toBe(false);
  expect(geo.hScroll).toBe(false);
});

test("Deep-Dive-Drawer: Beschreibung, Close-Knopf, Karten-Toggle, Escape", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator(".aug-card")).toHaveCount(12);

  const overflows = await page
    .locator("#mayhem-augment-grid")
    .evaluate((el) => el.scrollHeight > el.clientHeight);
  expect(overflows, "hub list scrolls beyond the 10-card cap").toBe(true);

  const drawer = page.locator("#deep-dive-drawer");
  const cards = page.locator(".aug-card");

  // Opening shows the description and the top champions. The header sits below the titlebar,
  // and the close button takes real pointer clicks (z-index contract).
  await cards.nth(0).click();
  await expect(drawer).toBeVisible();
  await expect(page.locator("#deep-dive-title")).toHaveText("Augment details");
  await expect(page.locator("#deep-dive-content .deep-dive-name")).toHaveText("Critical Missile");
  await expect(page.locator("#deep-dive-content .deep-dive-description")).toContainText("missile");
  await expect(page.locator("#deep-dive-content .deep-dive-chip").first()).toHaveText("Jinx");
  const closeBox = await page.locator("#close-deep-dive").boundingBox();
  expect(closeBox.y, "close button clears the 44px titlebar").toBeGreaterThanOrEqual(44);
  await page.locator("#close-deep-dive").click();
  await expect(drawer).toBeHidden();

  await cards.nth(3).click();
  await expect(drawer).toBeVisible();
  await cards.nth(3).click();
  await expect(drawer).toBeHidden();
  await cards.nth(4).click();
  await expect(drawer).toBeVisible();
  await expect(page.locator("#deep-dive-content .deep-dive-name")).toHaveText("Blunt Force");

  // Scan the new surface with axe: the MAYHEM view with the drawer open and the tier scroll
  // port. The default run does not cover this state. The boot loader
  // (#app-loading-screen, storage.js) fades out 600 ms after the last entry
  // script; a scan in that window composites the half-transparent loader over
  // every background and reports false contrast failures, so wait it out first.
  await page.waitForFunction(() => !document.getElementById("app-loading-screen"));
  const violations = await axeScan(page);
  for (const v of violations) {
    console.log(`VIOLATION: ${v.id}:`);
    for (const n of v.nodes) console.log(`  Target: ${n.target.join(", ")} | ${n.failureSummary}`);
  }
  expect(violations, "mayhem view with open drawer").toEqual([]);

  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(cards.nth(4)).toBeFocused();
});
