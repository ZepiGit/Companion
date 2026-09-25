import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "./live-suite.fixture.js";
import { interactionManifest } from "./interaction-manifest.js";

// Der Boot-Loader (#app-loading-screen, storage.js) blendet 600 ms nach dem
// letzten Entrypoint-Skript aus. Scannt Axe währenddessen, komponiert es die
// halbtransparente Loader-Fläche in JEDEN Hintergrund und meldet dadurch
// scheinbare Kontrastfehler. Erst warten, dann messen.
async function waitForBoot(page) {
  await page.waitForFunction(() => !document.getElementById("app-loading-screen"));
}

async function axeViolations(page) {
  await waitForBoot(page);
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  return results.violations;
}

test("every shipped main-window touchpoint is classified", async ({ page }) => {
  await page.goto("/?preview=dashboard");

  const classification = await page.evaluate((manifest) => {
    const classified = new Map();
    const countMismatches = [];
    const overlaps = [];
    for (const entry of manifest) {
      const elements = [...document.querySelectorAll(entry.selector)];
      if (elements.length !== entry.count) {
        countMismatches.push({ key: entry.key, expected: entry.count, actual: elements.length });
      }
      for (const element of elements) {
        if (classified.has(element)) overlaps.push({ key: entry.key, prior: classified.get(element), html: element.outerHTML });
        classified.set(element, entry.key);
      }
    }
    const touchpoints = [...document.querySelectorAll("button, a[href], input, select, textarea, summary")];
    return {
      countMismatches,
      overlaps,
      unclassified: touchpoints.filter((element) => !classified.has(element)).map((element) => element.outerHTML),
      classifiedCount: classified.size,
      touchpointCount: touchpoints.length,
    };
  }, interactionManifest);
  expect(classification.countMismatches).toEqual([]);
  expect(classification.overlaps).toEqual([]);
  expect(classification.unclassified).toEqual([]);
  expect(classification.classifiedCount).toBe(classification.touchpointCount);
});

test("main navigation and settings subtabs implement roving keyboard focus", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const liveTab = page.locator('.tab[data-tab="live"]');
  await liveTab.focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator('.tab[data-tab="recs"]')).toBeFocused();
  await expect(page.locator("#tab-recs")).toBeVisible();
  await page.keyboard.press("End");
  await expect(page.locator('.tab[data-tab="settings"]')).toBeFocused();
  await expect(page.locator("#tab-settings")).toBeVisible();
  await page.keyboard.press("Home");
  await expect(liveTab).toBeFocused();

  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#subtab-btn-appear")).toBeFocused();
  await expect(page.locator("#subtab-appear")).toBeVisible();
  await page.keyboard.press("End");
  await expect(page.locator("#subtab-btn-app")).toBeFocused();
  await expect(page.locator("#subtab-app")).toBeVisible();
  await page.keyboard.press("Home");
  await expect(page.locator("#subtab-btn-overlay")).toBeFocused();
});

test("customize drawer traps focus, closes with Escape, and restores focus", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const trigger = page.locator("#customize-btn");
  const drawer = page.locator("#customize-drawer");
  const close = page.locator("#close-drawer-btn");

  await trigger.focus();
  await trigger.click();
  await expect(drawer).toBeVisible();
  await expect(close).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(drawer.locator(":focus")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(trigger).toBeFocused();
});

// Regression: der Customize-Drawer ist ein Bottom-Sheet. Der frühere
// Seiten-Drawer (320px, margin-right auf main) quetschte den Inhalt des
// (Historie: 477px-Portrait) schmaler Fenster auf ~150px — Karten unlesbar, Werkzeugknöpfe
// überlappten die Action-Row der Live-Empfehlung.
test("customize drawer docks at the bottom and keeps cards full-width", async ({ page }) => {
  await page.goto("/?preview=ingame-early");
  await expect(page.locator("#live-rec")).toBeVisible();
  await page.locator("#customize-btn").click();
  await expect(page.locator("#customize-drawer")).toBeVisible();
  // Das Sheet fährt mit einer transform-Transition ein — erst messen, wenn die
  // Position zwei Frames in Folge stabil ist (sonst flackert der Bottom-Wert).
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
      drawerBottom: drawer.bottom,
      drawerTop: drawer.top,
      cardWidth: card.width,
      toolsOverlapActions: overlaps,
      hScroll: document.documentElement.scrollWidth > vw,
    };
  });

  // Sheet: volle Breite, am unteren Rand angedockt, obere Fensterhälfte frei.
  expect(geo.drawerWidth).toBeGreaterThanOrEqual(geo.vw - 1);
  expect(Math.abs(geo.drawerBottom - geo.vh)).toBeLessThanOrEqual(1);
  expect(geo.drawerTop).toBeGreaterThan(geo.vh / 2);
  // Karten behalten die volle Inhaltsbreite (kein Seitenpanel-Squeeze) …
  expect(geo.cardWidth).toBeGreaterThan(geo.vw * 0.8);
  // … und die Edit-Werkzeuge überdecken die Karten-Action-Row nicht.
  expect(geo.toolsOverlapActions).toBe(false);
  expect(geo.hScroll).toBe(false);
});

test("Deep-Dive-Drawer: Beschreibung, Close-Knopf, Karten-Toggle, Escape", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator(".aug-card")).toHaveCount(12);

  // Scroll-Cap: nur 10 Karten passen in den Port, der Rest bleibt per
  // Scroll erreichbar (Nutzerbefund 2026-09-25).
  const overflows = await page
    .locator("#mayhem-augment-grid")
    .evaluate((el) => el.scrollHeight > el.clientHeight);
  expect(overflows, "hub list scrolls beyond the 10-card cap").toBe(true);

  const drawer = page.locator("#deep-dive-drawer");
  const cards = page.locator(".aug-card");

  // Öffnen mit Beschreibung + Top-Champions; die Kopfzeile sitzt unter der
  // Titelbar (Close-Knopf nimmt echte Pointer-Klicks an — z-index-Contract).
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

  // Dieselbe Karte togglet zu; eine andere Karte ersetzt den Inhalt.
  await cards.nth(3).click();
  await expect(drawer).toBeVisible();
  await cards.nth(3).click();
  await expect(drawer).toBeHidden();
  await cards.nth(4).click();
  await expect(drawer).toBeVisible();
  await expect(page.locator("#deep-dive-content .deep-dive-name")).toHaveText("Blunt Force");

  // A11y der NEUEN Oberfläche: MAYHEM-Ansicht mit offenen Drawer und
  // Tier-Scroll-Port durch axe scannen (deckte der Default-Lauf nicht ab).
  const violations = await axeViolations(page);
  for (const v of violations) {
    console.log(`VIOLATION: ${v.id}:`);
    for (const n of v.nodes) console.log(`  Target: ${n.target.join(", ")} | ${n.failureSummary}`);
  }
  expect(violations, "mayhem view with open drawer").toEqual([]);

  // Escape schließt und gibt den Fokus auf die auslösende Karte zurück.
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(cards.nth(4)).toBeFocused();
});

test("main, loadscreen, and overlay previews have no WCAG A or AA axe violations", async ({ page }) => {
  test.setTimeout(120_000);
  const routes = [
    "/?preview=dashboard",
    "/?preview=ingame-early",
    "/?preview=champ-select-ahri",
    "/loadscreen.html?preview=loadscreen",
    "/overlay.html?preview=overlay-visible",
  ];
  // Terminal ist das feste Design des Hauptfensters (data-theme im Markup,
  // data-tight="1"); Overlay und Ladebildschirm tragen ihren eigenen
  // Terminal-Style-Scope ohne Theme-Attribut. Es gibt keine andere Palette.
  for (const route of routes) {
    await page.goto(route);
    if (route.startsWith("/?")) {
      expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe("terminal");
    }
    const violations = await axeViolations(page);
    for (const v of violations) {
      console.log(`VIOLATION: ${v.id} in ${route}:`);
      for (const n of v.nodes) {
        console.log(`  Target: ${n.target.join(", ")} | Message: ${n.failureSummary}`);
      }
    }
    expect(violations, route).toEqual([]);
  }
});
