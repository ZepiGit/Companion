import { expect, test } from "./live-suite.fixture.js";

async function expectStableScreenshot(page, name) {
  await page.addStyleTag({ content: `
    *, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }
    img, #dev-preview-badge, [id$="-updated"] { visibility: hidden !important; }
    /* Begleiter (pet.js): Position, Tageszeit und Sternfeld sind nicht deterministisch. */
    #pet-sky, #pet-layer { display: none !important; }
    .trk { opacity: 1 !important; animation: none !important; }
  ` });
  await page.waitForTimeout(300);
  await expect(page).toHaveScreenshot(name, { animations: "disabled", fullPage: true });
}

test("main preview boots without Tauri and exposes navigation", async ({ page }) => {
  await page.goto("/?preview=disconnected");
  await expect(page.locator("#dev-preview-badge")).toContainText("DEV PREVIEW");
  await expect(page.locator("#tabs-nav")).toBeVisible();
  await expect(page.locator("#badge-lcu")).not.toHaveClass(/on/);
  // Ohne Rolle/whitelisted-Phase zeigt die Zeile das Map-Label des gewählten
  // Modus (Handoff §2 Mode-Matrix) — nie ein rohes "None".
  await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
  await expectStableScreenshot(page, "dashboard-disconnected.png");

  // Refined-Leerzustand: ohne Partie führen die beiden Knöpfe zu Champs/Builds.
  await expect(page.locator("#live-empty")).toBeVisible();
  await page.locator("#live-browse-champions").click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await page.locator('.tab[data-tab="live"]').click();
  await page.locator("#live-open-builds").click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
});

test("unknown preview scenarios use the disconnected fixture", async ({ page }) => {
  await page.goto("/?preview=not-a-real-scenario");
  await expect(page.locator("#dev-preview-badge")).toContainText("Scenario: not-a-real-scenario");
  await expect(page.locator("#badge-lcu")).not.toHaveClass(/on/);
  await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
});

// Rail nach D1 (Handoff §1): fünf Einträge in jedem Modus — Tier-Liste und
// Mayhem-Hub leben jetzt im Champions › Overview-Subtab (modusabhängig).
const MAIN_TABS = ["live", "recs", "builds", "profile", "settings"];

test("every main tab activates and renders without runtime errors", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#tabs-nav")).toBeVisible();

  for (const tab of MAIN_TABS) {
    await page.locator(`.tab[data-tab="${tab}"]`).click();
    const panel = page.locator(`#tab-${tab}`);
    await expect(panel, `panel for tab "${tab}"`).toHaveClass(/active/);
    await expect(panel, `panel for tab "${tab}"`).toBeVisible();
    await expect(page.locator(`.tab[data-tab="${tab}"]`)).toHaveAttribute("aria-selected", "true");
    if (tab === "settings") {
      await page.locator("#subtab-btn-overlay").click();
      const overlay = page.locator("#subtab-overlay");
      await expect(overlay).toBeVisible();
      await expect(overlay).not.toContainText("settings.title");
      await expect(overlay).not.toContainText("settings.overlay.");
      await expect(overlay).not.toContainText("settings.preflight.");
    }
  }

  // Referenz-Layout: die Tier-Liste steht permanent in der linken Spalte;
  // der Modus wählt ihren Inhalt (Mayhem → Augment-Hub, Rift → Tier-Liste).
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#champion-overview-panel")).toBeVisible();
  await expect(page.locator("#ov-tiers-host")).toBeVisible();
  await expect(page.locator("#ov-mayhem-host")).toBeHidden();
  // Zweistufiger Selektor (Build 201): Mayhem liegt in der hidden
  // Untergruppe — erst die Obergruppe öffnen, sonst Actionability-Fehler.
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator("#ov-mayhem-host")).toBeVisible();
  await expect(page.locator("#ov-tiers-host")).toBeHidden();
  await expect(page.locator("#mayhem-search")).toBeVisible();
});

test("Settings exposes only supported controls and an authoritative version", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-app").click();

  await expect(page.locator("#auto-start")).toHaveCount(0);
  await expect(page.locator("#minimize-tray")).toHaveCount(0);

  await expect(page.locator("#about-version")).toHaveText(/\d+\.\d+\.\d+/);
  await expect(page.locator("#subtab-app")).not.toContainText("Build 146+");
});

test("Overlay opacity slider updates the colocated inline preview", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();

  const slider = page.locator("#ov-alpha");
  const preview = page.locator("#overlay-inline-preview");
  await expect(preview).toBeVisible();
  await expect(preview.locator(".live-buy-target")).toHaveCount(1);
  expect(await page.evaluate(() => {
    const sliderCard = document.querySelector("#ov-alpha")?.closest(".card");
    return sliderCard === document.querySelector("#overlay-inline-preview")?.closest(".card");
  })).toBe(true);

  const alpha = async () => page.evaluate(() => {
    const color = getComputedStyle(document.querySelector("#overlay-inline-preview")).backgroundColor;
    const match = color.match(/rgba?\([^,]+,[^,]+,[^,]+(?:,\s*([^)]+))?\)/);
    return match?.[1] == null ? 1 : Number(match[1]);
  });

  await slider.fill("20");
  await expect.poll(alpha).toBeCloseTo(0.2, 2);
  await slider.fill("90");
  await expect.poll(alpha).toBeCloseTo(0.9, 2);
});

test("Overlay hotkey diagram previews real build targets and cycles them", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();

  await page.evaluate(async () => {
    await LolData.loadMeta();
    LolData.setCurrentChamp({ id: 103, name: "Ahri" });
    const builds = LolData.getBuilds();
    builds.perChamp[103] = {
      active: 0,
      builds: [{ name: "Preview", items: [6653, 3020, 3089], off: [] }],
    };
    LolData.saveBuilds(builds);
    renderOverlayInlinePreview();
    const build = LolData.getBuild("Ahri");
    const target = LolData.resolveTarget(build, []);
    updateOverlayDiagram(target, Math.max(0, LolData.netCost(target, []) - 0), build);
  });

  const chain = page.locator(".hk-chain .hk-chain-item");
  await expect(chain).toHaveCount(3);
  await expect(chain.locator("img")).toHaveCount(3);
  await expect(page.locator(".hk-chain .on")).toHaveCount(1);

  const activeBefore = await chain.evaluateAll((items) => items.findIndex((item) => item.classList.contains("on")));
  await page.locator("#hk-cycle-next").click();
  const activeAfter = await chain.evaluateAll((items) => items.findIndex((item) => item.classList.contains("on")));
  expect(activeAfter).not.toBe(activeBefore);
  await expect(page.locator("#overlay-inline-preview .ov-prev-name")).toHaveText(
    await page.locator(".hk-chain .on .hk-chain-name").textContent()
  );
});

for (const viewport of [
  // Fenster-Vorgabe 2026-08-22: feste Untergrenze 1080×720 (3:2), native
  // OP.GG-Referenz 1568×1029 — siehe responsive.spec.js für die Begründung.
  { name: "minimum", width: 1080, height: 720 },
  { name: "native", width: 1568, height: 1029 },
]) {
  test(`main navigation fits the ${viewport.name} Tauri viewport`, async ({ page }) => {
    await page.setViewportSize({ width: viewport.width, height: viewport.height });
    await page.goto("/?preview=dashboard");

    const layout = await page.evaluate(() => {
      const navigation = document.querySelector("#tabs-nav");
      const shell = navigation.parentElement;
      const customize = document.querySelector("#customize-btn");
      return {
        document: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
        internalScroll: navigation.scrollWidth > navigation.clientWidth,
        contained: navigation.getBoundingClientRect().right <= shell.getBoundingClientRect().right,
        customizeRight: customize.getBoundingClientRect().right,
      };
    });
    expect(layout.document[0]).toBeLessThanOrEqual(layout.document[1]);
    // internalScroll ist kein Invariant mehr: mit weniger Nav-Tabs (Bild 4) passt
    // die Zeile bei nativer Breite ohne inneres Scrollen; entscheidend ist, dass
    // der Body nie horizontal überläuft und die Navigationsleiste enthalten ist.
    expect(layout.contained).toBe(true);
    expect(layout.customizeRight).toBeLessThanOrEqual(viewport.width);
    await expect(page.locator("#customize-btn")).toBeVisible();
  });
}

test("dashboard DOM contains no unexpected duplicate element ids", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const duplicates = await page.evaluate(() => {
    const counts = new Map();
    for (const element of document.querySelectorAll("[id]")) {
      counts.set(element.id, (counts.get(element.id) || 0) + 1);
    }
    return [...counts].filter(([, count]) => count > 1).map(([id, count]) => `${id} x${count}`).sort();
  });

  expect(duplicates, "unexpected duplicate DOM ids").toEqual([]);
});

test("champion-select fixtures render Ahri and Jinx recommendations", async ({ page }) => {
  for (const [scenario, champion] of [["champ-select-ahri", "Ahri"], ["champ-select-jinx", "Jinx"]]) {
    await page.goto(`/?preview=${scenario}`);
    await expect(page.locator("#champ")).toHaveText(champion);
    await expect(page.locator("#live-rec")).toBeVisible();
    await expect(page.locator("#live-rec-meta")).toContainText(champion);
    await expect(page.locator("#live-items .item-group")).not.toHaveCount(0);
    await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
    // Draft-Board: Lane-Verdikt (draft_intel) und Level-Plan (Skill-Order +
    // Intel) kommen asynchron nach — erst mit ihnen ist der Screenshot stabil
    // (CI-Runner sind langsam genug, dass sie sonst NACH dem Bild landen).
    await expect(page.locator("#draft-lane .verdict-chip")).not.toHaveCount(0);
    await expect(page.locator(".draft-plan-cell")).toHaveCount(18);
    if (scenario === "champ-select-ahri") await expectStableScreenshot(page, "champ-select-ahri.png");
  }
});

// Terminal-Redesign 2026-09-08: „Terminal" ist das feste Design (Markup-
// Attribute, kein Schalter); nur die Fensterskalierung (data-autoscale →
// CSS zoom am <html>) bleibt eine Einstellung mit Standard „an".
test("Terminal is the fixed design and autoscale toggles from Settings", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-theme", "terminal");
  await expect(html).toHaveAttribute("data-tight", "1");
  await expect(html).toHaveAttribute("data-autoscale", "1");
  // 1280×720 (Playwright-Default): 0.4·(1280/1080) + 0.6·(720/720) = 1.07.
  const zoom = () => page.evaluate(() => document.documentElement.style.zoom);
  expect(await zoom()).toBe("1.07");
  // terminal.css greift: Karten sind transparent, Standard-Buttons Outline.
  expect(await page.evaluate(() => getComputedStyle(document.querySelector("#live-rec, .card")).backgroundColor))
    .toBe("rgba(0, 0, 0, 0)");

  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  // Kein Paletten-, Varianten- oder Tight-Schalter mehr.
  await expect(page.locator("#tight-toggle, .theme-tile, #variant-select, #theme-select")).toHaveCount(0);
  const scale = page.locator("#autoscale-toggle");
  await expect(scale).toBeChecked();
  await expect(scale).toHaveAttribute("role", "switch");

  await scale.uncheck();
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await zoom()).toBe("");
  expect(await page.evaluate(() => AppStorage.getItem("uiAutoscale_v1"))).toBe("0");
  await scale.check();
  await expect(html).toHaveAttribute("data-autoscale", "1");
  expect(await zoom()).toBe("1.07");

  // Prototyp-Override bleibt für Preview/Debug: ?scale=0.
  await page.goto("/?preview=dashboard&scale=0");
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await zoom()).toBe("");
  // Overlay und Loadscreen skalieren nie (kein Skript, kein Attribut, kein zoom).
  for (const route of ["/overlay.html?preview=overlay-visible", "/loadscreen.html?preview=loadscreen"]) {
    await page.goto(route);
    expect(await page.evaluate(() => [document.documentElement.dataset.autoscale ?? null, document.documentElement.style.zoom]))
      .toEqual([null, ""]);
  }
});

// Design-Handoff 2026-09-04 (WP3): der Ambient-Begleiter läuft nur im
// Hauptfenster, hängt seine Einstellungen selbst in Settings › Appearance und
// speichert ausschließlich petSettings_v1. Default an; ?pet=off schaltet ab.
test("companion crawler mounts, exposes its settings card, and switches off persistently", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#pet-layer")).toHaveCount(1);
  await expect(page.locator("#pet-sky")).toHaveCount(1);
  await expect(page.locator("#pet-layer")).toHaveAttribute("aria-hidden", "true");
  await expect.poll(() => page.evaluate(() => window.LoLPet?.state().mode)).toBe("normal");
  // Belegung wird real gemessen: harte Rechtecke und begehbare Zellen existieren.
  const state = await page.evaluate(() => window.LoLPet.state());
  expect(state.hard).toBeGreaterThan(0);
  expect(state.walkable).toBeGreaterThan(0);

  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  const card = page.locator("#pet-settings-card");
  await expect(card).toBeVisible();
  await expect(card.locator("h2")).toHaveText("Companion");
  await expect(page.locator("#pet-on")).toBeChecked();
  await page.locator("#pet-on").uncheck();
  await expect.poll(() => page.evaluate(() => window.LoLPet.state().mode)).toBe("off");
  expect(JSON.parse(await page.evaluate(() => AppStorage.getItem("petSettings_v1")))).toMatchObject({ on: false });
  await page.locator('input[name="petfreq"][value="rare"]').check();
  expect(JSON.parse(await page.evaluate(() => AppStorage.getItem("petSettings_v1")))).toMatchObject({ on: false, freq: "rare" });
  await page.locator("#pet-on").check();
  await expect.poll(() => page.evaluate(() => window.LoLPet.state().mode)).toBe("normal");

  // Overlay/Loadscreen: kein Begleiter (nicht in deren Skriptkette).
  await page.goto("/overlay.html?preview=overlay-visible");
  await expect(page.locator("#pet-layer")).toHaveCount(0);
  await page.goto("/?preview=dashboard&pet=off");
  await expect.poll(() => page.evaluate(() => window.LoLPet?.state().mode)).toBe("off");
});

// Handoff-Referenz 01 (screenshots/01-live-ingame-jinx.jpg): Live-Tab im
// laufenden Rift-Spiel, Terminal × Tight, 1080×720.
test("in-game Jinx fixture renders the live tab in the tight Terminal look", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=ingame-jinx");
  await expect(page.locator("#champ")).toHaveText("Jinx");
  await expect(page.locator("#phase")).toContainText("Summoner's Rift");
  await expect(page.locator("#live-rec")).toBeVisible();
  await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
  await expect(page.locator("#draft-lane .verdict-chip")).not.toHaveCount(0);
  await expectStableScreenshot(page, "live-ingame-jinx.png");
});

test("champ-select surfaces the enemy bot duo before the game starts", async ({ page }) => {
  await page.goto("/?preview=champ-select-jinx");
  await expect(page.locator("#champ")).toHaveText("Jinx");
  // R1: theirTeam[].assignedPosition erreicht die UI — das gegnerische Bot-Duo
  // steht schon im Draft fest, nicht erst im laufenden Spiel.
  await expect(page.locator("#log")).toContainText("Gegner-Botlane: Caitlyn + Lulu");
});

test("degraded backend keeps the UI usable and surfaces the failure", async ({ page }) => {
  await page.goto("/?preview=degraded-backend");

  // Champ Select kommt normal an; nur die Empfehlungs-Backends fallen aus.
  await expect(page.locator("#champ")).toHaveText("Ahri");

  // Der Live-Bereich darf keine veraltete/partielle Empfehlung zeigen.
  await expect(page.locator("#live-rec")).toBeHidden();
  await expect(page.locator("#rec-content")).toBeHidden();

  // Der zugehoerige Champions-Tab muss den Fehler sichtbar erklaeren.
  await page.locator('.tab[data-tab="recs"]').click();
  const recEmpty = page.locator("#rec-empty");
  await expect(recEmpty).toBeVisible();
  await expect(recEmpty).toContainText("Recommendations failed:");
  await expect(recEmpty).toContainText("preview backend unavailable (simulated)");

  // Fehlgeschlagene Empfehlungen duerfen die Navigation nicht mitreissen:
  // die linke Spalte zeigt den Tier-Fehlerzustand, Mayhem-Hub bleibt erreichbar.
  await expect(page.locator("#champion-overview-panel")).toBeVisible();
  await expect(page.locator("#tier-list-container .state-card")).toBeVisible();
  // Zweistufiger Selektor (Build 201): Untergruppe erst öffnen.
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator("#ov-mayhem-host")).toBeVisible();

  // Ein simulierter Backend-Ausfall ist ein erwarteter Fehler: er darf weder
  // console.error noch eine uncaught exception erzeugen.
});

test("loadscreen fixture renders both teams", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/loadscreen.html?preview=loadscreen");
  // Terminal-Spur: je Client-Karte eine Datenspur, das eigene Team oben.
  await expect(page.locator("#stage")).toBeVisible();
  await expect(page.locator(".trk")).toHaveCount(10);
  await expect(page.locator('.trk[data-team="1"]')).toHaveCount(5);
  await expect(page.locator('.trk[data-team="2"]')).toHaveCount(5);
  await expect(page.locator(".trk.lane")).toHaveCount(1);
  await expect(page.locator(".trk .f-rank").first()).not.toBeEmpty();
  await expectStableScreenshot(page, "loadscreen.png");
});

test("overlay fixtures render visible, gold-short, full-build, and hidden states", async ({ page }) => {
  await page.goto("/overlay.html?preview=overlay-visible");
  await expect(page.locator("#panel")).toBeVisible();
  await expectStableScreenshot(page, "overlay-visible.png");

  await page.goto("/overlay.html?preview=ingame-gold-short");
  await expect(page.locator("#panel .orow").first()).toContainText("Liandry");
  // Handoff §9: Delta-Format "−201 g" (Geldbeutel-Logik, Kleinbuchstaben-g).
  await expect(page.locator("#panel .gold").first()).toHaveText(/−[\d\s.,]+\sg/);

  await page.goto("/overlay.html?preview=ingame-full-build");
  await expect(page.locator("#panel")).toBeHidden();

  await page.goto("/overlay.html?preview=overlay-hidden");
  await expect(page.locator("#panel")).toBeHidden();
});

test("augment tiers sit above the detected cards and vanish when evidence expires", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/overlay.html?preview=ingame-augment-choice");
  // overlay.js lädt nach dem Storage-Bootloader; das Item-Panel zeigt, dass
  // seine Listener stehen.
  await expect(page.locator("#panel")).toBeVisible();
  // Emit und Messung in einem Schritt: der Snapshot verfällt absichtlich nach
  // 1,2 s, das Rendern im Listener ist synchron.
  const { snapshot, badges } = await page.evaluate(() => {
    const fresh = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(50);
    window.previewRuntime.emit("augment-selection", fresh);
    return {
      snapshot: fresh,
      badges: [...document.querySelectorAll("#augment-badges .aug-badge")].map((node) => ({
        box: node.getBoundingClientRect().toJSON(),
        tier: node.querySelector(".tier-badge")?.textContent,
        scope: node.querySelector(".aug-badge-scope")?.textContent ?? null,
        unrated: node.classList.contains("unrated"),
      })),
    };
  });
  // Champion-Tier, allgemeines Modus-Tier, unerkannte Karte ohne erfundenen Wert.
  expect(badges.map((badge) => badge.tier)).toEqual(["S", "B", "–"]);
  expect(badges.map((badge) => badge.scope)).toEqual(["Ahri", "Mode tier", null]);
  expect(badges.map((badge) => badge.unrated)).toEqual([false, false, true]);
  snapshot.choices.forEach((choice, index) => {
    const card = choice.cardRectPx;
    const { box } = badges[index];
    expect(Math.abs(box.x + box.width / 2 - (card.x + card.width / 2))).toBeLessThanOrEqual(1);
    expect(box.y + box.height).toBeLessThanOrEqual(card.y);
    expect(card.y - (box.y + box.height)).toBeLessThanOrEqual(12);
  });
  // Ohne neue Beobachtung verfällt die Evidenz nach 1,2 s: keine stehenden Badges
  // über einem längst geschlossenen Auswahldialog.
  await expect(page.locator("#augment-badges")).toBeHidden({ timeout: 3000 });
});

test("every control-panel scenario boots its requested stable state", async ({ page }) => {
  // 20 Szenarien in einer Schleife: das 30-s-Default-Budget reicht auf dem
  // GitHub-Runner nicht (Lauf 33571859169 brach bei end-of-game ab).
  test.setTimeout(180_000);
  await page.goto("/dev-preview.html");
  const links = await page.locator('a[href*="preview="]').evaluateAll((anchors) => anchors.map((anchor) => ({
    href: anchor.getAttribute("href"),
    scenario: new URL(anchor.href).searchParams.get("preview"),
  })));

  await page.goto("/?preview=dashboard");
  const scenarios = await page.evaluate(() => Object.keys(window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios));
  expect(links.map((link) => link.scenario).sort()).toEqual(scenarios.sort());

  for (const link of links) {
    await page.goto(link.href);
    await expect(page.locator("#dev-preview-badge")).toContainText(`Scenario: ${link.scenario}`);
    if (link.scenario === "loadscreen") {
      await expect(page.locator(".trk")).toHaveCount(10);
    } else if (link.href.startsWith("/overlay.html")) {
      const shouldBeHidden = link.scenario === "ingame-full-build" || link.scenario === "overlay-hidden";
      await expect(page.locator("#panel"))[shouldBeHidden ? "toBeHidden" : "toBeVisible"]();
    } else if (link.scenario === "onboarding") {
      // Phase 5: Erststart — das Overlay steht über der App.
      await expect(page.locator("#onboarding-overlay")).toBeVisible();
    } else if (link.scenario === "champ-select-prepick") {
      // Phase 4: VOR dem eigenen Pick — kein Champion, dafür der Pick-Advisor.
      await expect(page.locator("#sec-pick-advisor")).toBeVisible();
    } else if (link.scenario.startsWith("champ-select") || link.scenario === "degraded-backend") {
      // Analoge Lane-Auflösung wie das Fixture (middle→Mid, bottom→ADC):
      // die zweite Banner-Zeile zeigt die Rolle, nicht den rohen Phase-Text.
      const expectedRole = link.scenario === "champ-select-jinx"
        ? "ADC"
        : link.scenario === "champ-select-nautilus"
          ? "Sup"
          : "Mid";
      await expect(page.locator("#phase")).toHaveText(expectedRole);
      await expect(page.locator("#champ")).not.toHaveText("No pick");
    } else if (link.scenario === "end-of-game") {
      await expect(page.locator("#phase")).toHaveText("Ending");
    } else if (link.scenario === "draft-active") {
      // Live-Draft: das Board ist die Champ-Select-Fläche und zeigt beide Teams.
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-my-team")).toBeVisible();
      await expect(page.locator("#draft-their-team")).toBeVisible();
      await expect(page.locator("#draft-my-team-grid .draft-team-cell")).toHaveCount(5);
      await expect(page.locator("#draft-timer")).toBeVisible();
    } else if (link.scenario === "draft-empty") {
      // Noch nichts gepickt/gebannt: ehrlicher Wartezustand statt leerer Raster.
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-waiting")).toBeVisible();
      await expect(page.locator("#draft-my-team")).toBeHidden();
    } else if (link.scenario === "draft-ended") {
      await expect(page.locator("#live-draft")).toBeHidden();
    } else if (link.scenario === "loading-live") {
      // Ladephase im Live-Tab: beide Teams als lesbare Liste, Einzelkarten weg.
      await expect(page.locator("#live-loading")).toBeVisible();
      await expect(page.locator("#live-loading .lv-row")).toHaveCount(10);
    } else if (link.scenario === "loading-roster" || link.scenario === "loading-ended") {
      // Ohne Live-Schalter bzw. nach Sitzungsende bleibt der Live-Tab normal.
      await expect(page.locator("#live-loading")).toBeHidden();
    } else if (link.scenario === "saved-profile") {
      // Kein Client: das zuletzt gespeicherte Profil und die Favoriten stehen.
      await page.locator('.tab[data-tab="profile"]').click();
      await expect(page.locator("#profile-body .profile-name")).toHaveText("Zeptarus");
      await expect(page.locator("#profile-body .profile-favorite-entry")).not.toHaveCount(0);
    } else if (link.scenario === "tier-top20") {
      await page.locator('.tab[data-tab="recs"]').click();
      await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(20);
      await expect(page.locator("#tier-list-container .tier-list-toggle")).toBeVisible();
    } else if (link.scenario === "ingame-jinx") {
      // Laufendes Rift-Spiel (Handoff-Referenz 01): Map-Label + Spielzeit.
      await expect(page.locator("#phase")).toContainText("Summoner's Rift");
    } else if (link.scenario === "ingame-aram-mayhem") {
      // Laufendes ARAM-Spiel: Map-Label + Spielzeit. Lokal traf die frühere
      // „Summoner's Rift"-Erwartung nur den Zustand VOR dem live-Event;
      // auf dem Runner landet das Event zuerst (Lauf 33571859169, Retry).
      await expect(page.locator("#phase")).toContainText("Howling Abyss");
    } else {
      // MainMenu/Lobby/None sind keine sichtbaren Phase-Strings mehr — ohne
      // Rolle/whitelisted-Phase zeigt die Zeile das Map-Label des Modus
      // (Handoff §2 Mode-Matrix), nie ein rohes "None".
      await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
    }
  }
});

test("preview runtime emits events, coalesces replays, and rejects unknown commands", async ({ page, runtimeFailures }) => {
  await page.goto("/?preview=dashboard");
  await page.waitForTimeout(350);
  const counts = await page.evaluate(async () => {
    let firstStatusEvents = 0;
    let secondStatusEvents = 0;
    const firstUnlisten = await window.__TAURI__.event.listen("status", () => { firstStatusEvents += 1; });
    const secondUnlisten = await window.__TAURI__.event.listen("status", () => { secondStatusEvents += 1; });
    await new Promise((resolve) => setTimeout(resolve, 350));
    firstUnlisten();
    secondUnlisten();

    let payload = null;
    const unlisten = await window.__TAURI__.event.listen("preview-probe", (event) => { payload = event.payload; });
    window.previewRuntime.emit("preview-probe", { ready: true });
    unlisten();
    return { firstStatusEvents, secondStatusEvents, payload };
  });

  let error = "";
  await runtimeFailures.expect({
    type: "console.error",
    message: "[PreviewRuntime] Unhandled invoke command: unknown_preview_command",
  }, async () => {
    error = await page.evaluate(async () => {
      try {
        await window.previewRuntime.invoke("unknown_preview_command", {});
        return "";
      } catch (caught) {
        return caught.message;
      }
    });
  });

  expect(counts.firstStatusEvents).toBe(2);
  expect(counts.secondStatusEvents).toBe(2);
  expect(counts.payload).toEqual({ ready: true });
  expect(error).toBe("[PreviewRuntime] Unhandled invoke command: unknown_preview_command");
});
