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
  { route: "/?preview=ingame-jungler", visible: "#jungle-live-card" },
]);
const AUXILIARY_ROUTES = Object.freeze([
  { route: "/loadscreen.html?preview=loadscreen", visible: "#stage", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=overlay-visible", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-early", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-mid", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-late", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-gold-short", visible: "#panel", viewport: { width: 1920, height: 1080 } },
  { route: "/overlay.html?preview=ingame-jungler", visible: "#jungler", viewport: { width: 1920, height: 1080 } },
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


// Die Runen müssen im tatsächlich gerenderten Host und ihren Baumgrenzen
// bleiben. Seiten-Overflow allein übersieht Abschneiden oder Überlappung
// innerhalb eines schmalen Live-/Champion-/ProBuild-Containers.
async function assertRuneLayout(runes, host, label) {
  await expect(runes, label + " visible rune page").toBeVisible();
  await runes.evaluate(async root => {
    await document.fonts.ready;
    const transitions = document.getAnimations().filter(animation => {
      const target = animation.effect?.target;
      return target instanceof Element && (target.contains(root) || root.contains(target)) && animation.effect.getTiming().iterations !== Infinity;
    });
    await Promise.allSettled(transitions.map(animation => animation.finished));
  });
  const hostBox = await host.boundingBox();
  const measurement = await runes.evaluate(root => {
    const box = root.getBoundingClientRect();
    const icons = [...root.querySelectorAll(".rune-icon, .shard-icon")].filter(node => node.getClientRects().length);
    const outside = [], overlaps = [];
    for (const [index, icon] of icons.entries()) {
      const rect = icon.getBoundingClientRect();
      // Unberahmte Zeilen dürfen Dekoration in freien Paddingraum tragen.
      // Entscheidend sind Karten-/Baumgrenzen und tatsächlich abschneidende Vorfahren.
      const containers = new Set([root, icon.closest(".rune-board, .rune-shards")].filter(Boolean));
      for (let parent = icon.parentElement; parent && parent !== root; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        if (style.overflowX !== "visible" || style.overflowY !== "visible") containers.add(parent);
      }
      for (const container of containers) {
        const bounds = container.getBoundingClientRect();
        if (rect.left < bounds.left - 1 || rect.right > bounds.right + 1 || rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1) {
          outside.push({ icon: icon.alt, container: container.className, iconBox: rect.toJSON(), containerBox: bounds.toJSON(), overflowX: getComputedStyle(container).overflowX, overflowY: getComputedStyle(container).overflowY });
        }
      }
      for (const other of icons.slice(index + 1)) {
        const b = other.getBoundingClientRect();
        if (Math.min(rect.right, b.right) - Math.max(rect.left, b.left) > 1 && Math.min(rect.bottom, b.bottom) - Math.max(rect.top, b.top) > 1) overlaps.push([icon.alt, other.alt]);
      }
    }
    const clipped = [...root.querySelectorAll(".rune-board, .rune-slot, .rune-row, .rune-shards, .rune-shard-row")]
      .filter(node => node.getClientRects().length && node.scrollWidth > node.clientWidth + 1
        && (node.matches(".rune-board, .rune-shards") || getComputedStyle(node).overflowX !== "visible")).map(node => node.className);
    return { box: box.toJSON(), outside, overlaps, clipped, minIconWidth: Math.min(...icons.map(icon => icon.getBoundingClientRect().width)) };
  });
  expect(measurement.box.left, label + " host left").toBeGreaterThanOrEqual(hostBox.x - 1);
  expect(measurement.box.right, label + " host right").toBeLessThanOrEqual(hostBox.x + hostBox.width + 1);
  expect(measurement.box.top, label + " host top").toBeGreaterThanOrEqual(hostBox.y - 1);
  expect(measurement.box.bottom, label + " host bottom").toBeLessThanOrEqual(hostBox.y + hostBox.height + 1);
  // Unabhängige Renderer müssen auch nach einem Geometriefehler messbar
  // bleiben; soft assertions halten den Test rot, statt Folgeflächen zu überspringen.
  expect.soft(measurement.outside, label + " icon containment").toEqual([]);
  expect.soft(measurement.overlaps, label + " separated icons").toEqual([]);
  expect.soft(measurement.clipped, label + " internal horizontal overflow").toEqual([]);
  expect(measurement.minIconWidth, label + " readable icons").toBeGreaterThanOrEqual(12);
}

const RUNE_VIEWPORTS = [
  { width: 1080, height: 720 }, { width: 1280, height: 800 },
  { width: 1568, height: 1029 }, { width: 1080, height: 1920 },
];
for (const viewport of RUNE_VIEWPORTS) for (const scale of [0, 1]) {
  test("actual rune renderers fit " + viewport.width + "x" + viewport.height + " scale=" + scale, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/?preview=champ-select-ahri&pet=off&scale=" + scale);
    await expect(page.locator("html")).toHaveAttribute("data-autoscale", String(scale));
    const live = page.locator("#live-runes .rune-page:visible").first();
    await expect(live.locator(".rune-board.primary .is-selected")).toHaveCount(4);
    await expect(live.locator(".rune-board.secondary .is-selected")).toHaveCount(2);
    await expect(live.locator(".rune-shard-option.is-selected")).toHaveCount(3);
    await assertRuneLayout(live, page.locator("#live-runes-card"), "Live");

    await page.locator('.tab[data-tab="recs"]').click();
    await page.locator("#rec-champ").fill("Ahri");
    await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: "Ahri" }).click();
    const champion = page.locator("#rec-runes .rune-page:visible").first();
    await expect(champion.locator(".rune-board.primary .is-selected")).toHaveCount(4);
    await expect(champion.locator(".rune-board.secondary .is-selected")).toHaveCount(2);
    await expect(champion.locator(".rune-shard-option.is-selected")).toHaveCount(3);
    await assertRuneLayout(champion, page.locator("#sec-runes"), "Champion");

    // Kein losgelöstes Test-DOM: positive ProBuild-Fixture über den normalen
    // Datenpfad laden und die echte eingebettete Match-Zeile per Tastatur öffnen.
    const pro = page.locator("#rec-probuilds .pb-row").first();
    const head = pro.locator(".pb-head");
    await head.focus();
    await head.press("Enter");
    await expect(head).toHaveAttribute("aria-expanded", "true");
    const embedded = pro.locator(".pb-detail .rune-page");
    await expect(embedded.locator(".rune-icon")).toHaveCount(6);
    await expect(embedded.locator(".shard-icon")).toHaveCount(3);
    await assertRuneLayout(embedded, pro.locator(".pb-detail"), "ProBuild");
    await head.press("Escape");
    await expect(head).toHaveAttribute("aria-expanded", "false");
  });
}

for (const viewport of MAIN_VIEWPORTS) {
  // Each route is its own test. Twelve sequential navigations share one 30 s
  // Playwright budget and the later routes never reach their overflow check.
  for (const scenario of MAIN_ROUTES) {
    const preview = new URLSearchParams(scenario.route.split("?")[1]).get("preview");
    test(`${preview} fits the ${viewport.name} Tauri viewport`, async ({ page }) => {
      await page.setViewportSize(viewport);
      await assertNoPageOverflow(page, scenario);
    });
  }
}

test("fullscreen overlay and loadscreen scenarios fit a representative game viewport", async ({ page }) => {
  for (const scenario of AUXILIARY_ROUTES) {
    await page.setViewportSize(scenario.viewport);
    await assertNoPageOverflow(page, scenario);
  }
});
