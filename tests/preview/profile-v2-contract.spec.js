// Profil v2 (OpenDesign-Endstand f87cb27d): Interaktions-Contract, A11y und
// Überlauf-Gates für Overview, Match-Detail und Sammlung. Ergänzt den
// Dashboard-Scan aus interaction-contract.spec.js — der Profil-Inhalt rendert
// erst nach Navigation und braucht deshalb eigene, exakt gezählte Schritte.
import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "./live-suite.fixture.js";
import { profileInteractionManifest } from "./interaction-manifest.js";

async function openProfile(page) {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // Aggregate (Mitspieler-Karte) laden nach — erst mit ihnen ist der
  // Overview-Zustand vollständig und zählstabil.
  await expect(page.locator(".teammate-row").first()).toBeVisible();
}

function expectCounts(page, entries) {
  return Promise.all(
    entries.map((entry) =>
      expect(page.locator(entry.selector), entry.key).toHaveCount(entry.count)
    )
  );
}

test("profile overview v2 classifies every touchpoint with exact counts", async ({ page }) => {
  await openProfile(page);
  await expectCounts(page, profileInteractionManifest.overview);

  // Karten-Anatomie der Fixture: 2 Rang-Karten (Solo mit Sparkline+Delta),
  // 3 Meistgespielt-Zeilen (Solo-Tab), 3 Mitspieler-Zeilen.
  await expect(page.locator(".rank-card")).toHaveCount(2);
  await expect(page.locator(".rank-card-spark")).toHaveCount(1);
  await expect(page.locator(".lp-delta")).toHaveCount(1);
  await expect(page.locator(".most-played-row")).toHaveCount(3);
  await expect(page.locator(".teammate-row")).toHaveCount(3);
  // Der Backend-Vertrag trägt die zuletzt bekannte LCU-Profilicon-ID. Ein
  // Monogramm bleibt nur der ehrliche Fallback für Altdaten ohne Icon.
  await expect(page.locator(".teammate-avatar img")).toHaveCount(3);
  await expect(page.locator(".teammate-avatar-fallback")).toHaveCount(0);

  // Meistgespielt: Flex-Tab wechselt die Liste (2 Flex-Partien, 1 Champion).
  const flexTab = page.locator(".profile-segment-btn").nth(1);
  await flexTab.click();
  await expect(flexTab).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".most-played-row")).toHaveCount(1);
});

test("profile client windows include up to 100 games and report smaller samples honestly", async ({ page }) => {
  await openProfile(page);
  for (const available of [101, 37]) {
    const count = Math.min(100, available);
    await page.evaluate((available) => {
      const base = displayedProfileData.matches[0];
      const matches = Array.from({ length: available }, (_, i) => ({
        ...base, gameId: 8_000_000 + i, queueId: 420, gameMode: "CLASSIC",
        championId: i === 100 ? 103 : 21,
      }));
      renderProfile({ ...displayedProfileData, matches });
    }, available);
    await expect(page.locator(".teammate-row").first()).toBeVisible();
    await expect(page.locator(".most-played-row")).toHaveCount(1);
    await expect(page.locator(".most-played-kda")).toContainText(new RegExp(`\\b${count}\\b`));
    await expect(page.locator(".most-played-card .profile-side-meta")).toContainText(new RegExp(`\\b${count}\\b`));

    await page.evaluate(() => renderProfile(displayedProfileData, true));
    await expect(page.locator("#profile-body .match-row")).toHaveCount(count);
  }
});

test("profile skin background uses the Data-Dragon slug, not the localized name", async ({ page }) => {
  await openProfile(page);
  const url = await page.evaluate(() => {
    LolData.champs[62] = { slug: "MonkeyKing", name: "Wukong" };
    return profileBackgroundUrl({ backgroundSkinId: 62001 });
  });
  expect(url).toMatch(/\/splash\/MonkeyKing_1\.jpg$/);
});

test("match detail v2 renders board, skill panel, and both teams", async ({ page }) => {
  await openProfile(page);
  // Zweite Zeile = gameId 9_000_001 — dafür liefern die Fixtures Detail+Timeline.
  const row = page.locator(".match-row.expandable").nth(1);
  await row.click();
  await expect(row).toHaveAttribute("aria-expanded", "true");
  const detail = page.locator(".match-detail").last();
  await expect(detail.locator(".md-rune-board")).toHaveCount(1);
  await expect(detail.locator(".md-rune-board .md-rune-option.is-selected")).toHaveCount(9);
  await expect(detail.locator(".md-rune-shards .md-rune-rowline")).toHaveCount(3);
  await expect(detail.locator(".md-rune-shards .md-shard")).toHaveCount(9);
  await expect(detail.locator(".md-team")).toHaveCount(2);
  await expect(detail.locator(".md-team-result")).toHaveCount(1);
  // Skill-Panel füllt sich asynchron aus der Timeline (18 Level-Spalten).
  await expect(detail.locator(".md-skill-grid .lv")).toHaveCount(18);
  await expect(detail.locator(".md-skill-prio .md-abil")).toHaveCount(3);
  await expect(detail.locator(".md-skill-panel .md-abil-image")).toHaveCount(7);
  expect(await detail.locator(".md-skill-panel .md-abil-image").evaluateAll((images) =>
    images.every((image) => image.naturalWidth > 0)
  )).toBe(true);
  await expectCounts(detail, profileInteractionManifest.matchDetail);

  // Icon-Toggle: pd-Leiste exklusiv pro Panel, aria-expanded wandert mit.
  const firstIcon = detail.locator(".md-player-icon-btn").first();
  await firstIcon.click();
  await expect(firstIcon).toHaveAttribute("aria-expanded", "true");
  await expect(detail.locator(".md-player-detail:visible")).toHaveCount(1);
  const secondIcon = detail.locator(".md-player-icon-btn").nth(1);
  await secondIcon.click();
  await expect(firstIcon).toHaveAttribute("aria-expanded", "false");
  await expect(secondIcon).toHaveAttribute("aria-expanded", "true");
  await expect(detail.locator(".md-player-detail:visible")).toHaveCount(1);

  // Gold-Kurven-Panel (Phase 2): V5-Fixture liefert 8 Gold-Punkte + 1 Kill.
  await expect(detail.locator(".md-gold-panel")).toHaveCount(1);
  const goldPolyline = detail.locator(".md-gold-svg polyline");
  await expect(goldPolyline).toHaveCount(1);
  const killMarkers = await goldPolyline.evaluate(() =>
    document.querySelectorAll(".md-gold-svg circle").length);
  expect(killMarkers).toBe(1);
});

test("collection v2 classifies filters, groups by rarity, and shows the catalog", async ({ page }) => {
  await openProfile(page);
  await page.locator(".profile-subtab").nth(2).click();
  await expect(page.locator(".col-page")).toBeVisible();
  await expectCounts(page, profileInteractionManifest.collection);
  await expect(page.locator(".col-rarity-cell")).toHaveCount(6);

  // Gruppierung Champion → Seltenheit wechselt die Gruppentitel.
  await page.locator(".col-seg.right button").nth(1).click();
  await expect(page.locator(".col-group-title").first()).not.toHaveText(/Ahri/);

  // Die Vitrine zeigt erst die seltensten Stufen; Karten bleiben je Stufe
  // nach Champion und danach nach Skin-Nummer deterministisch geordnet.
  await expect(page.locator(".col-rarity-cell > span:not(.col-gem)")).toHaveText([
    "Mythic",
    "Ultimate",
    "Prestige",
    "Legendary",
    "Epic",
    "Rare",
  ]);
  await expect(page.locator(".col-group-title")).toHaveText(["Prestige", "Legendary", "Epic"]);
  const epicGroup = page.locator(".col-group").filter({
    has: page.locator(".col-group-title", { hasText: "Epic" }),
  });
  await expect(epicGroup.locator(".col-name")).toHaveText([
    "Star Guardian Ahri",
    "Pulsefire Caitlyn",
    "Star Guardian Jinx",
  ]);

  // „Alle Skins anzeigen": Katalog-Fixture bringt 5 nicht besessene Karten.
  const sw = page.locator(".col-switch");
  await sw.click();
  await expect(sw).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".col-card.not-owned")).toHaveCount(5);

  // Suche filtert Champion-Schiene und Katalog; Reset über den Leerzustand.
  await page.locator(".col-search").fill("Pulsefire");
  await expect(page.locator(".col-card:not(.not-owned)")).toHaveCount(1);
});

test("collection lightbox traps focus, closes with Escape, and restores focus", async ({ page }) => {
  await openProfile(page);
  await page.locator(".profile-subtab").nth(2).click();
  const trigger = page.locator(".col-preview").first();
  await trigger.click();
  const dialog = page.locator(".col-lightbox");
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAttribute("aria-modal", "true");
  await expectCounts(page, profileInteractionManifest.lightbox);
  await expect(page.locator(".col-lb-close")).toBeFocused();
  // Tab bleibt in der Falle (einziges fokussierbares Element).
  await page.keyboard.press("Tab");
  await expect(page.locator(".col-lb-close")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(trigger).toBeFocused();
});

test("champion pool rows expand to detail panels with mastery, stats, matches, and builds", async ({ page }) => {
  await openProfile(page);
  // Frühere Ränge stehen dezent im Hero, einmal je Jahr; der aktuelle Rang
  // bleibt in der Rangansicht und wird nicht als Vergangenheit wiederholt.
  await expect(page.locator(".profile-hero .season-stripe")).toBeVisible();
  const years = await page.locator(".season-badge .season-year").allTextContents();
  expect(years).toEqual(["2025", "2024"]);

  // Vier Champions: Sivirs Solo- und Flex-Partien ergeben eine gemeinsame Zeile.
  await page.locator(".profile-subtab").nth(1).click();
  await expect(page.locator(".champ-pool")).toBeVisible();
  await expectCounts(page, profileInteractionManifest.pool);
  expect(await page.locator(".champ-pool-row").evaluateAll((rows) => rows.map((row) => row.id)))
    .toEqual(["champ-pool-row-15", "champ-pool-row-222", "champ-pool-row-40", "champ-pool-row-51"]);

  // Jinx (drei Spiele) aufklappen: Panel sichtbar, Zeile offen.
  const row = page.locator("#champ-pool-row-222");
  await row.click();
  await expect(row).toHaveAttribute("aria-expanded", "true");
  const detail = page.locator("#champ-pool-detail-222");
  await expect(detail).toBeVisible();
  // Mastery-Badge (M7 aus ownProfile), WR-Balken für drei echte Solo-Siege, Kennzahlen
  // inkl. Gold/min und Build-Sprungbutton.
  await expect(detail.locator(".cp-mastery")).toHaveText("M7");
  await expect(detail.locator(".cp-wr-value")).toHaveText("100%");
  await expect(detail.locator(".cp-wr-record")).toHaveText("3W 0L");
  await expect(detail.locator(".cp-stat").first()).toContainText("KDA");
  await expect(detail.locator(".cp-builds-btn")).toHaveCount(1);
  // Letzte Partien auf Jinx: 3 der 8 Fixture-Matches laufen auf Champion 222.
  await expect(detail.locator(".cp-match")).toHaveCount(3);

  // Sivirs gemischte Queues: ein Solo-Verlust plus Flex-Sieg und -Verlust.
  const row2 = page.locator("#champ-pool-row-15");
  await row2.click();
  await expect(row2).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(".champ-pool-detail")).toHaveCount(2);
  const sivirDetail = page.locator("#champ-pool-detail-15");
  await expect(sivirDetail.locator(".cp-wr-record")).toHaveText("1W 2L");
  await expect(sivirDetail.locator(".cp-match")).toHaveCount(3);

  // Build-Sprungbutton wechselt auf den Champions-Tab und wählt Jinx aus.
  await detail.locator(".cp-builds-btn").click();
  await expect(page.locator(".tab.active")).toHaveAttribute("data-tab", "recs");
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
});

test("collection grid holds 5–8 skin card tracks per row on both viewports", async ({ page }) => {
  for (const vp of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
    await page.setViewportSize(vp);
    await openProfile(page);
    await page.locator(".profile-subtab").nth(2).click();
    await expect(page.locator(".col-page")).toBeVisible();
    // Gemessen werden die SPUREN des auto-fill-Grids (Kapazität), nicht die
    // Karten der kleinen Fixture — die Gruppierung teilt die 6 Skins je
    // Champion in kleine Raster, die Spurzahl bleibt davon unberührt.
    const tracks = await page.evaluate(() => {
      const grid = document.querySelector(".col-grid:not(.tiles)");
      return grid ? getComputedStyle(grid).gridTemplateColumns.split(" ").filter(Boolean).length : 0;
    });
    expect(tracks, `Skin-Karten-Spuren bei ${vp.width}px`).toBeGreaterThanOrEqual(5);
    expect(tracks, `Skin-Karten-Spuren bei ${vp.width}px`).toBeLessThanOrEqual(8);
  }
});

// Überlauf-Gate (§6 Beleg 2): kein horizontaler Überlauf in Overview,
// aufgeklapptem Detail und Sammlung — auf Basis- UND Referenz-Viewport.
for (const vp of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`profile v2 has no horizontal overflow at ${vp.width}x${vp.height}`, async ({ page }) => {
    await page.setViewportSize(vp);
    await openProfile(page);
    await page.locator(".match-row.expandable").nth(1).click();
    await expect(page.locator(".md-skill-grid .lv")).toHaveCount(18);

    const overflowing = await page.evaluate(() => {
      const out = [];
      const sels = [
        ".profile-overview-grid", ".profile-sidebar", ".profile-main",
        ".rank-card", ".most-played-list", ".teammate-list",
        ".match-detail", ".md-main", ".md-side", ".md-rune-board", ".md-skill-grid",
      ];
      for (const sel of sels) {
        for (const el of document.querySelectorAll(sel)) {
          if (el.scrollWidth > el.clientWidth + 2) out.push({ sel, sw: el.scrollWidth, cw: el.clientWidth });
        }
      }
      if (document.documentElement.scrollWidth > document.documentElement.clientWidth + 2) {
        out.push({ sel: "document", sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth });
      }
      return out;
    });
    expect(overflowing).toEqual([]);

    await page.locator(".profile-subtab").nth(2).click();
    await expect(page.locator(".col-page")).toBeVisible();
    const colOverflow = await page.evaluate(() => {
      const out = [];
      for (const sel of [".col-page", ".col-body", ".col-rail", ".col-content", ".col-champ-grid", ".col-rarity-grid", ".col-grid"]) {
        for (const el of document.querySelectorAll(sel)) {
          if (el.scrollWidth > el.clientWidth + 2) out.push({ sel, sw: el.scrollWidth, cw: el.clientWidth });
        }
      }
      return out;
    });
    expect(colOverflow).toEqual([]);
  });
}

// A11y-Gate (§6 Beleg 3-nah): keine WCAG-A/AA-Verstöße im Profil v2 —
// Overview mit geöffnetem Detail sowie Sammlung.
test("profile v2 overview and collection have no axe violations", async ({ page }) => {
  await openProfile(page);
  await page.locator(".match-row.expandable").nth(1).click();
  await expect(page.locator(".md-skill-grid .lv")).toHaveCount(18);
  const scan = async () => {
    const results = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    return results.violations;
  };
  expect(await scan(), "overview+detail").toEqual([]);
  await page.locator(".profile-subtab").nth(2).click();
  await expect(page.locator(".col-page")).toBeVisible();
  expect(await scan(), "collection").toEqual([]);
});
