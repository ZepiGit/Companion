import { expect, test } from "./live-suite.fixture.js";

// Fenster-Regeln (Nutzervorgabe 2026-08-22): Basis & feste Untergrenze
// 1080×720 (3:2, Zweitbildschirm-Szenario 1080×1920 — volle Breite oben,
// darunter 1080×1200 für Zweit-Apps); native = OP.GG-Desktop-Referenz
// 1568×1029. Unter 1080 skaliert die echte App das Fenster nicht mehr
// kleiner — der Preview testet genau die zwei verbindlichen Größen.
const MAIN_VIEWPORTS = Object.freeze([
  { name: "minimum", width: 1080, height: 720 },
  { name: "native", width: 1568, height: 1029 },
]);

const MAIN_ROUTES = Object.freeze([
  { route: "/?preview=dashboard", visible: "#tabs-nav" },
  { route: "/?preview=disconnected", visible: "#tabs-nav" },
  { route: "/?preview=lobby", visible: "#tabs-nav" },
  { route: "/?preview=champ-select-ahri", visible: "#tabs-nav" },
  { route: "/?preview=champ-select-nautilus", visible: "#tabs-nav" },
  { route: "/?preview=champ-select-jinx", visible: "#tabs-nav" },
  { route: "/?preview=matchmaking", visible: "#tabs-nav" },
  { route: "/?preview=ready-check", visible: "#tabs-nav" },
  { route: "/?preview=end-of-game", visible: "#tabs-nav" },
  { route: "/?preview=ingame-aram-mayhem", visible: "#tabs-nav" },
  { route: "/?preview=ingame-jinx", visible: "#tabs-nav" },
]);
const AUXILIARY_ROUTES = Object.freeze([
  { route: "/loadscreen.html?preview=loadscreen", visible: "#stage", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=overlay-visible", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-early", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-mid", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-late", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-gold-short", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-full-build", hidden: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=overlay-hidden", hidden: "#panel", viewport: { width: 1920, height: 1080 } },
]);

async function assertNoPageOverflow(page, scenario) {
  await page.goto(scenario.route);
  if (scenario.visible) await expect(page.locator(scenario.visible), scenario.route).toBeVisible();
  if (scenario.hidden) await expect(page.locator(scenario.hidden), scenario.route).toBeHidden();
  const layout = await page.evaluate(() => ({
    document: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
    body: [document.body.scrollWidth, document.body.clientWidth],
  }));
  expect(layout.document[0], `${scenario.route} document overflow`).toBeLessThanOrEqual(layout.document[1]);
  expect(layout.body[0], `${scenario.route} body overflow`).toBeLessThanOrEqual(layout.body[1]);
}

for (const viewport of MAIN_VIEWPORTS) {
  test(`all main preview scenarios fit the ${viewport.name} Tauri viewport`, async ({ page }) => {
    await page.setViewportSize(viewport);
    for (const scenario of MAIN_ROUTES) await assertNoPageOverflow(page, scenario);
  });
}

test("fullscreen overlay and loadscreen scenarios fit a representative game viewport", async ({ page }) => {
  for (const scenario of AUXILIARY_ROUTES) {
    await page.setViewportSize(scenario.viewport);
    await assertNoPageOverflow(page, scenario);
  }
});
