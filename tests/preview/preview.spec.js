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
  await page.goto("/?preview=disconnected&pet=off");
  await expect(page.locator("#dev-preview-badge")).toContainText("DEV PREVIEW");
  await expect(page.locator("#tabs-nav")).toBeVisible();
  await expect(page.locator("#badge-lcu")).not.toHaveClass(/on/);
  // Without a role or whitelisted phase, the line shows the map label of the
  // selected mode, never a raw "None".
  await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
  await expectStableScreenshot(page, "dashboard-disconnected.png");

  // Without a match, the two empty-state buttons lead to Champs and Builds.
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

// Five entries in every mode. The tier list and the Mayhem hub live in the
// Champions > Overview subtab, which depends on the mode.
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
      // Eleven feature cards plus the non-toggleable fullscreen info card make
      // 12 grid children, 11 of them customizable. Global controls appear once.
      await expect(overlay.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
      await expect(overlay.locator("#overlay-card-grid .overlay-card-customize")).toHaveCount(11);
      await expect(overlay.locator('#overlay-card-grid > .overlay-card[data-overlay-info="true"]')).toHaveCount(1);
      await expect(overlay.locator("#overlay-card-grid .hold-row")).toHaveCount(8);
      await expect(overlay.locator("#overlay-cards-host")).toHaveCount(1);
      for (const id of ["overlay-globals", "overlay-master-toggle", "overlay-preflight", "ov-move", "ov-preview", "ov-alpha", "build-hotkey-previous", "build-hotkey-next"]) {
        await expect(overlay.locator("#" + id), id).toHaveCount(1);
      }
      for (const id of ["overlay-module-toggles", "overlay-hold-rows"]) await expect(page.locator("#" + id)).toHaveCount(0);
      await expect(overlay.locator(".settings-overlay-grid")).toHaveCount(1);
      await expect(overlay).not.toContainText(/settings\.overlay\.cards\./);
    }
  }

  // The tier list stays in the left column. The mode decides what it shows:
  // the augment hub for Mayhem, the tier list for Rift.
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#champion-overview-panel")).toBeVisible();
  await expect(page.locator("#ov-tiers-host")).toBeVisible();
  await expect(page.locator("#ov-mayhem-host")).toBeHidden();
  // Mayhem sits in a hidden subgroup, so open the parent group first or the
  // actionability check fails.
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

// The live and rec buttons open Settings > Overlay directly, not General. The live
// button sits in a hidden compatibility host, so it is clicked programmatically.
for (const button of ["rec-act-overlay", "live-act-overlay"]) {
  test(`${button} opens the Overlay settings subtab with the mounted cards`, async ({ page }) => {
    await page.goto("/?preview=dashboard");
    await page.locator('.tab[data-tab="live"]').click();
    await page.evaluate(id => document.getElementById(id).click(), button);
    await expect(page.locator("#tab-settings")).toHaveClass(/active/);
    await expect(page.locator("#subtab-btn-overlay")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#subtab-overlay")).toBeVisible();
    await expect(page.locator("#subtab-appear")).toBeHidden();
    await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
  });
}

test("Overlay opacity slider updates the colocated inline preview", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();

  const slider = page.locator("#ov-alpha");
  const preview = page.locator("#overlay-inline-preview");
  // The real build preview lives in the items details, which start collapsed.
  await expect(preview).toBeHidden();
  await page.locator("#overlay-card-items-customize").click();
  await expect(preview).toBeVisible();
  await expect(preview.locator(".live-buy-target")).toHaveCount(1);
  // Opacity is global (#overlay-globals), while the preview belongs to the items card.
  // Both appear once in the card host and are never moved into the same card.
  expect(await page.evaluate(() => {
    const host = document.querySelector("#overlay-cards-host");
    const slider = document.querySelector("#ov-alpha"), preview = document.querySelector("#overlay-inline-preview");
    return {
      sliderCount: document.querySelectorAll("#ov-alpha").length,
      previewCount: document.querySelectorAll("#overlay-inline-preview").length,
      sliderInGlobals: document.querySelector("#overlay-globals")?.contains(slider) === true,
      previewInItems: document.querySelector("[data-overlay-card='items']")?.contains(preview) === true,
      sliderInCard: slider.closest("[data-overlay-card]") !== null,
      inHost: host.contains(slider) && host.contains(preview),
    };
  })).toEqual({ sliderCount: 1, previewCount: 1, sliderInGlobals: true, previewInItems: true, sliderInCard: false, inHost: true });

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
    await LolData.load();
    const context = LolData.normalizeContext({ championId: 103, queueId: 420, gameMode: "CLASSIC", mapId: 11, assetVersion: LolData.itemVersion || LolData.version });
    LolData.setCurrentChamp({ id: 103, name: "Ahri" });
    const builds = LolData.getBuilds();
    builds.perChamp[103] = {
      active: 0,
      builds: [{ name: "Preview", items: [6653, 3020, 3089], off: [] }],
    };
    LolData.saveBuilds(builds);
    renderOverlayInlinePreview();
    const build = LolData.getBuild("Ahri", context);
    const target = LolData.resolveTarget(build, [], context);
    updateOverlayDiagram(target, Math.max(0, LolData.netCost(target, [], context)), build);
  });

  await page.locator("#overlay-card-items-customize").click();
  await expect(page.locator("#overlay-inline-preview")).toBeVisible();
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
  // Fixed minimum 1080×720 (3:2), and the native OP.GG reference 1568×1029.
  // See responsive.spec.js for the rationale.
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
    // Internal nav scrolling is no longer an invariant: with fewer tabs the row
    // fits at native width. What matters is that the body never overflows
    // horizontally and the nav stays inside its container.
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

test("browse champion and mode remain separate from the authoritative live pick", async ({ page }) => {
  await page.goto("/?preview=champ-select-ahri&pet=off");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(page.locator("#live-rec")).toBeVisible();
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#rec-champ").fill("Jinx");
  await page.locator("#rec-champ").press("Tab");
  await expect(page.locator("#rec-champion-name")).toHaveText("Jinx");
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="aram"]').click();
  await page.locator('.tab[data-tab="live"]').click();
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(page.locator("#live-rec-meta")).toContainText("Ahri");
  await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
  await page.evaluate(() => {
    for (const [name, payload] of window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["champ-select-nautilus"]) {
      window.previewRuntime.emit(name, payload);
    }
  });
  await expect(page.locator("#champ")).toHaveText("Nautilus");
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
  await expect(page.locator("#rec-champion-name")).toHaveText("Jinx");
});

test("champion-select fixtures render Ahri and Jinx recommendations", async ({ page }) => {
  for (const [scenario, champion] of [["champ-select-ahri", "Ahri"], ["champ-select-jinx", "Jinx"]]) {
    await page.goto(`/?preview=${scenario}&pet=off`);
    await expect(page.locator("#champ")).toHaveText(champion);
    await expect(page.locator("#live-rec")).toBeVisible();
    await expect(page.locator("#live-rec-meta")).toContainText(champion);
    await expect(page.locator("#live-items .item-group")).not.toHaveCount(0);
    await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
    // The lane verdict (draft_intel) and the level plan (skill order and intel)
    // load asynchronously. The screenshot is only stable once both are in, since
    // CI runners are slow enough that they would otherwise land after the image.
    await expect(page.locator("#draft-lane .verdict-chip")).not.toHaveCount(0);
    await expect(page.locator(".draft-plan-cell")).toHaveCount(18);
    if (scenario === "champ-select-ahri") await expectStableScreenshot(page, "champ-select-ahri.png");
  }
});

// Terminal is the fixed design, set through markup attributes rather than a
// switch. Only window scaling (data-autoscale, applied as CSS zoom on <html>)
// stays a setting, and it defaults to on.
test("Terminal is the fixed design and autoscale toggles from Settings", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-theme", "terminal");
  await expect(html).toHaveAttribute("data-tight", "1");
  await expect(html).toHaveAttribute("data-autoscale", "1");
  // 1280×720 (Playwright default): 0.4·(1280/1080) + 0.6·(720/720) = 1.07.
  const zoom = () => page.evaluate(() => document.documentElement.style.zoom);
  expect(await zoom()).toBe("1.07");
  // terminal.css applies: cards are transparent and default buttons use an outline.
  expect(await page.evaluate(() => getComputedStyle(document.querySelector("#live-rec, .card")).backgroundColor))
    .toBe("rgba(0, 0, 0, 0)");

  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  // The palette, variant, and tight switches are gone.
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

  // The ?scale=0 override stays available for preview and debugging.
  await page.goto("/?preview=dashboard&scale=0");
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await zoom()).toBe("");
  // Overlay and loadscreen never scale: no script, no attribute, no zoom.
  for (const route of ["/overlay.html?preview=overlay-visible", "/loadscreen.html?preview=loadscreen"]) {
    await page.goto(route);
    expect(await page.evaluate(() => [document.documentElement.dataset.autoscale ?? null, document.documentElement.style.zoom]))
      .toEqual([null, ""]);
  }
});

// The ambient companion runs only in the main window. It mounts its own
// settings in Settings > Appearance and stores everything in petSettings_v1.
// It is on by default, and ?pet=off turns it off.
test("companion crawler mounts, exposes its settings card, and switches off persistently", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#pet-layer")).toHaveCount(1);
  await expect(page.locator("#pet-sky")).toHaveCount(1);
  await expect(page.locator("#pet-layer")).toHaveAttribute("aria-hidden", "true");
  await expect.poll(() => page.evaluate(() => window.LoLPet?.state().mode)).toBe("normal");
  // Occupancy is measured for real: hard rectangles and walkable cells must exist.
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

  // Overlay and loadscreen have no companion, since their script chain does not include it.
  await page.goto("/overlay.html?preview=overlay-visible");
  await expect(page.locator("#pet-layer")).toHaveCount(0);
  await page.goto("/?preview=dashboard&pet=off");
  await expect.poll(() => page.evaluate(() => window.LoLPet?.state().mode)).toBe("off");
});

// In-game Rift match, live tab, Terminal tight look at 1080×720.
// Reference: screenshots/01-live-ingame-jinx.jpg.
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
  // theirTeam[].assignedPosition reaches the UI. The enemy bot duo is already
  // set in the draft, not only once the game starts.
  await expect(page.locator("#log")).toContainText("Gegner-Botlane: Caitlyn + Lulu");
});

test("degraded backend keeps the UI usable and surfaces the failure", async ({ page }) => {
  await page.goto("/?preview=degraded-backend");

  // Champ select loads normally. Only the recommendation backends fail.
  await expect(page.locator("#champ")).toHaveText("Ahri");

  // The live area must not show a stale or partial recommendation.
  await expect(page.locator("#live-rec")).toBeHidden();
  await expect(page.locator("#rec-content")).toBeHidden();

  // Browse is independent of the live pick. Only an explicit selection requests
  // this tab's recommendations, and it may surface their errors.
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#rec-champ").fill("Ahri");
  await page.locator("#rec-champ").press("Tab");
  const recEmpty = page.locator("#rec-empty");
  await expect(recEmpty).toBeVisible();
  const labels = await page.evaluate(() => ({
    title: I18N.t("state.error"), body: I18N.t("rec.failed"),
    diagnostics: I18N.t("state.diagnostics"), retry: I18N.t("state.retry"),
  }));
  const errorCard = recEmpty.locator('.state-card[role="alert"]');
  await expect(errorCard).toBeVisible();
  await expect(errorCard.locator(".state-card-label")).toHaveText(labels.title);
  await expect(errorCard.locator(".state-card-body")).toHaveText(labels.body);
  const diagnostics = errorCard.locator("details");
  const raw = "Error: preview backend unavailable (simulated)";
  await expect(diagnostics.locator("summary")).toHaveText(labels.diagnostics);
  await expect(diagnostics).not.toHaveAttribute("open");
  await expect(diagnostics.locator("pre")).toHaveText(raw);
  await expect(diagnostics.locator("pre")).toBeHidden();
  expect(await recEmpty.innerText()).not.toContain(raw);
  await diagnostics.locator("summary").click();
  await expect(diagnostics.locator("pre")).toBeVisible();
  await expect(diagnostics.locator("pre")).toHaveText(raw);

  // Retry is an actual request, not merely an enabled decorative button.
  const requestsBefore = await page.evaluate(() => previewRuntime.invokeCalls.filter((call) => call.command === "fetch_recommendations").length);
  await errorCard.getByRole("button", { name: labels.retry, exact: true }).click();
  await expect.poll(() => page.evaluate(() => previewRuntime.invokeCalls.filter((call) => call.command === "fetch_recommendations").length)).toBe(requestsBefore + 1);
  await expect(errorCard.locator(".state-card-body")).toHaveText(labels.body);
  await expect(diagnostics).not.toHaveAttribute("open");
  await expect(diagnostics.locator("pre")).toHaveText(raw);
  await expect(diagnostics.locator("pre")).toBeHidden();
  expect(await recEmpty.innerText()).not.toContain(raw);
  await expect(page.locator("#rec-content")).toBeHidden();

  // Failed recommendations must not take the navigation down with them. The left
  // column shows the tier error state, and the Mayhem hub stays reachable.
  await expect(page.locator("#champion-overview-panel")).toBeVisible();
  await expect(page.locator("#tier-list-container .state-card")).toBeVisible();
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator("#ov-mayhem-host")).toBeVisible();

  // A simulated backend outage is an expected error. It must not produce a
  // console.error or an uncaught exception.
});

test("loadscreen fixture renders both teams", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/loadscreen.html?preview=loadscreen");
  // Terminal track: one data track per client card, with our own team on top.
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
  // Gold delta uses the wallet format "−201 g", with a lowercase g.
  await expect(page.locator("#panel .gold").first()).toHaveText(/−[\d\s.,]+\sg/);

  await page.goto("/overlay.html?preview=ingame-full-build");
  await expect(page.locator("#panel")).toBeHidden();

  await page.goto("/overlay.html?preview=overlay-hidden");
  await expect(page.locator("#panel")).toBeHidden();
});

test("saved build with unknown or unverified item context is never labeled missing or complete", async ({ page }) => {
  await page.goto("/overlay.html?preview=overlay-visible");
  await expect(page.locator("#panel")).toBeVisible();
  await page.evaluate(() => window.previewRuntime.emit("live", {
    inGame: true, champion: "Ahri", championId: 103, queueId: 99999, gameMode: "UNKNOWN", mapId: 11,
    gold: 900, items: [], inventory: [], players: [], events: [], gameTime: 10,
  }));
  await expect(page.locator("#panel .orow").first()).toContainText(await page.evaluate(() => I18N.t("live.buildContextUnknown")));
  await page.evaluate(() => window.previewRuntime.emit("live", {
    inGame: true, champion: "Ahri", championId: 103, queueId: 420, gameMode: "CLASSIC", mapId: 11,
    gold: 900, items: [], inventory: [], players: [], events: [], gameTime: 11,
  }));
  await expect(page.locator("#panel .orow").first()).not.toContainText(await page.evaluate(() => I18N.t("live.noBuild")));
});

async function emitAugmentStage(page, revision, stage, mode = "arena") {
  return page.evaluate(({ revision, stage, mode }) => {
    const snapshot = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(revision, stage, mode);
    window.previewRuntime.emit("augment-selection", snapshot);
    return snapshot;
  }, { revision, stage, mode });
}

// Same Blitz badge formula as augment-selection.js. The literals are pinned in
// ui/tests/augment-badge-layout.test.mjs; here the tests compute with the same
// client and DPR parameters.
const augmentRound2 = value => Math.round(value * 100) / 100;
const augmentClamp = (value, min, max) => Math.min(max, Math.max(min, value));
function augmentMetrics(client, scale) {
  const s = augmentClamp(0.5 * (client.width / 3840 + client.height / 2400), 0.4, 1.0);
  const icon = augmentRound2(Math.trunc(50 * s) / scale);
  const tierFont = icon;
  const textHeight = augmentRound2(0.7 * tierFont);
  const padding = augmentRound2(0.7 * textHeight);
  const gap = augmentRound2(0.5 * textHeight);
  const contextFont = augmentRound2(Math.max(textHeight / 2, 10));
  const contextLine = augmentRound2(contextFont * 14 / 12);
  const sourceFont = augmentRound2(Math.max(textHeight * 11 / 24, 10));
  const sourceLine = augmentRound2(sourceFont * 12 / 11);
  const minWidth = augmentRound2(icon + 2 * padding + 3);
  const compactThreshold = augmentRound2(minWidth + gap + 65 * contextFont / 12);
  return { icon, tierFont, textHeight, padding, gap, contextFont, contextLine,
    sourceFont, sourceLine, minWidth, compactThreshold };
}
function augmentExpected(client, card, scale, viewport, capture) {
  const metrics = augmentMetrics(client, scale);
  const cardWidth = card.width * client.width / capture.width / scale;
  const cardHeight = card.height * client.height / capture.height / scale;
  const cardTop = (client.y + card.y * client.height / capture.height) / scale;
  const cardCenter = (client.x + (card.x + card.width / 2) * client.width / capture.width) / scale;
  const first = Math.max(8, cardCenter - cardWidth / 2 + 8);
  const last = Math.min(viewport.width - 8, cardCenter + cardWidth / 2 - 8);
  const maxWidth = augmentRound2(last - first);
  const compact = maxWidth < metrics.compactThreshold;
  const content = compact ? metrics.icon
    : Math.max(metrics.icon, augmentRound2(metrics.contextLine + metrics.sourceLine));
  const height = augmentRound2(content + 2 * metrics.padding + 2);
  const descBottom = cardTop + 0.85 * cardHeight;
  const clientBottom = (client.y + client.height) / scale;
  const highestTop = Math.max(8, client.y / scale + 8);
  const lowestTop = Math.min(viewport.height, clientBottom) - 8 - height;
  const top = augmentRound2(Math.min(lowestTop, Math.max(highestTop, descBottom - 0.2 * height)));
  return { metrics, maxWidth, height, top,
    cardLeft: cardCenter - cardWidth / 2, cardRight: cardCenter + cardWidth / 2,
    cardBottom: cardTop + cardHeight, clientBottom, descBottom };
}

for (const viewport of [
  { width: 1080, height: 720, dpr: 1.25 },
  { width: 1568, height: 1029, dpr: 1.5 },
]) {
  test.describe("augment badge client layout at " + viewport.width, () => {
    test.use({ viewport: { width: viewport.width, height: viewport.height }, deviceScaleFactor: viewport.dpr });
    for (const language of ["en", "de"]) {
      test("three readable augment badges stay separated inside client viewport " + language, async ({ page }) => {
        await page.goto("/overlay.html?preview=ingame-augment-choice");
        await expect(page.locator("#panel")).toBeVisible();
        const input = await page.evaluate(async language => {
          I18N.setLang(language);
          await document.fonts.ready;
          const snapshot = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(50);
          const scale = window.devicePixelRatio;
          // The capture stays 1920×1080. The actual game client size is reported
          // in physical pixels, independent of the CSS viewport.
          snapshot.geometry.gameClientRectPx = {
            x: 0, y: 0,
            width: Math.round(window.innerWidth * scale),
            height: Math.round(window.innerHeight * scale),
          };
          window.previewRuntime.emit("augment-selection", snapshot);
          return { snapshot, scale, labels: {
            champion: I18N.t("overlay.augments.badgeForChampion").replace("{champion}", snapshot.championName),
            mode: I18N.t("overlay.augments.badgeGeneral"),
            pickRate: I18N.t("overlay.augments.pickRate"),
          } };
        }, language);
        const layer = page.locator("#augment-badges");
        await expect(layer).toBeVisible();
        await expect(layer.locator(".tier-badge")).toHaveText(["S", "B", "A"]);
        const boxes = await layer.locator(".aug-badge").evaluateAll(nodes => nodes.map(node => {
          const tier = node.querySelector(".tier-badge");
          return {
            box: node.getBoundingClientRect().toJSON(),
            text: node.textContent,
            context: node.querySelector(".aug-badge-context")?.textContent,
            source: node.querySelector(".aug-badge-source")?.textContent,
            fontSize: parseFloat(getComputedStyle(tier).fontSize),
            textFits: node.scrollWidth <= node.clientWidth + 1 && tier.scrollWidth <= tier.clientWidth + 1,
            pointerEvents: getComputedStyle(node).pointerEvents,
          };
        }));
        expect(boxes).toHaveLength(3);
        const client = input.snapshot.geometry.gameClientRectPx;
        const capture = { width: input.snapshot.geometry.captureWidthPx, height: input.snapshot.geometry.captureHeightPx };
        for (const [index, badge] of boxes.entries()) {
          const choice = input.snapshot.choices[index].cardRectPx;
          const expected = augmentExpected(client, choice, input.scale, viewport, capture);
          expect(badge.box.width).toBeGreaterThan(0);
          expect(badge.box.width).toBeLessThanOrEqual(expected.maxWidth + 0.5);
          expect(badge.box.width).toBeGreaterThanOrEqual(expected.metrics.minWidth - 0.5);
          expect(badge.box.left).toBeGreaterThanOrEqual(client.x / input.scale);
          expect(badge.box.right).toBeLessThanOrEqual((client.x + client.width) / input.scale);
          expect(badge.box.top).toBeGreaterThanOrEqual(client.y / input.scale);
          expect(badge.box.bottom).toBeLessThanOrEqual(expected.clientBottom);
          expect(badge.box.top).toBeCloseTo(expected.descBottom - 0.2 * expected.height, 1);
          expect(badge.box.height).toBeCloseTo(expected.height, 1);
          expect(badge.box.left).toBeGreaterThanOrEqual(expected.cardLeft + 7.9);
          expect(badge.box.right).toBeLessThanOrEqual(expected.cardRight - 7.9);
          expect(badge.box.bottom).toBeLessThanOrEqual(expected.cardBottom - 7.9);
          expect(badge.box.bottom).toBeLessThanOrEqual(Math.min(viewport.height, expected.clientBottom) - 8 + 0.5);
          expect(Math.abs(badge.box.left + badge.box.width / 2 - (expected.cardLeft + expected.cardRight) / 2)).toBeLessThanOrEqual(1);
          if (index) expect(boxes[index - 1].box.right).toBeLessThanOrEqual(badge.box.left);
          const scope = input.snapshot.choices[index].rating?.scope;
          expect(badge.text).toContain(input.labels[scope]);
          // The Arena champion rating shows the Blitz scope on line 1 and the pick
          // rate on line 2. The mode rating has no pick rate.
          expect(badge.context).toBe(scope === "champion" ? `Blitz · ${input.labels.champion}` : input.labels[scope]);
          expect(badge.source).toBe(scope === "champion" ? `${input.labels.pickRate} 9.59%` : "Blitz");
          expect(badge.fontSize).toBeCloseTo(expected.metrics.tierFont, 1);
          expect(badge.textFits).toBe(true);
          expect(badge.pointerEvents).toBe("none");
        }
        console.info(JSON.stringify({ badgeLayout: { width: viewport.width, language, dpr: input.scale, widths: boxes.map(b => b.box.width), gaps: boxes.slice(1).map((b, i) => b.box.left - boxes[i].box.right) } }));
      });
    }
  });
}

test("augment tiers sit inside three detected cards and stale evidence hides badges", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/overlay.html?preview=ingame-augment-choice");
  await expect(page.locator("#panel")).toBeVisible();
  const layer = page.locator("#augment-badges");
  const tiers = layer.locator(".tier-badge");
  const snapshot = await emitAugmentStage(page, 50, "visible");
  // The native client origin is read asynchronously. Only the visible state may
  // be measured, never the DOM content left over from the previous emit.
  await expect(layer).toBeVisible();
  await expect(tiers).toHaveText(["S", "B", "A"]);
  const { badges, scale } = await layer.evaluate(node => ({
    scale: window.devicePixelRatio || 1,
    badges: [...node.querySelectorAll(".aug-badge")].map(badge => ({
      box: badge.getBoundingClientRect().toJSON(),
      maxWidth: badge.style.maxWidth,
      tierFont: parseFloat(getComputedStyle(badge.querySelector(".tier-badge")).fontSize),
    })),
  }));
  expect(await layer.evaluate(node => getComputedStyle(node).pointerEvents)).toBe("none");
  await expect(layer.locator("input,button,a")).toHaveCount(0);
  await expect(layer).not.toContainText("preview-fixture");
  await expect(layer).not.toContainText(/\bWR\b|win\s*rate/i);
  // Percentages appear only as the colored pick-rate value of the two Arena champion ratings.
  await expect(layer.locator(".aug-badge-pick-rate-value")).toHaveText(["9.59%", "9.59%"]);
  expect((await layer.textContent()).match(/%/g)).toHaveLength(2);
  await expect(page.locator("#mayhem")).toHaveCount(0);
  // Pinned values at 1920×1080, dpr 1. Cards: y=180, h=530, so descBottom is 630.5.
  // top = 630.5 − 0.2*47.54 = 620.992, rounded to 620.99. Height 47.54.
  // bottom = 668.53, which is at most the card bottom at 710. maxWidth is 307, and
  // the tier font is 23 px. Fixture card x positions are 444/797/1154 with width 323,
  // so centers are 605.5/958.5/1315.5. The gaps are 353 and 357, not a uniform 355.
  const centers = [605.5, 958.5, 1315.5];
  snapshot.choices.forEach((choice, index) => {
    const card = choice.cardRectPx, client = snapshot.geometry.gameClientRectPx;
    const capture = { width: snapshot.geometry.captureWidthPx, height: snapshot.geometry.captureHeightPx };
    const expected = augmentExpected(client, card, scale, { width: 1920, height: 1080 }, capture);
    const box = badges[index].box;
    expect(box.x + box.width / 2).toBeCloseTo(centers[index], 1);
    expect(box.y).toBeCloseTo(620.99, 1);
    expect(box.height).toBeCloseTo(47.54, 1);
    expect(box.y + box.height).toBeCloseTo(668.53, 1);
    expect(badges[index].maxWidth).toBe("307px");
    expect(badges[index].tierFont).toBeCloseTo(23, 1);
    expect(box.width).toBeLessThanOrEqual(307.5);
    expect(box.width).toBeGreaterThanOrEqual(48.54 - 0.5);
    expect(box.left).toBeGreaterThanOrEqual(expected.cardLeft + 7.9);
    expect(box.right).toBeLessThanOrEqual(expected.cardRight - 7.9);
    expect(box.bottom).toBeLessThanOrEqual(expected.cardBottom - 7.9);
    expect(box.bottom).toBeLessThanOrEqual(Math.min(1080, expected.clientBottom) - 8 + 0.5);
    if (index) expect(badges[index - 1].box.right).toBeLessThanOrEqual(box.left);
  });
  await expect(layer.locator(".aug-badge-context")).toHaveText(["Blitz · For Ahri", "General", "Blitz · For Ahri"]);
  await expect(layer.locator(".aug-badge-source")).toHaveText(["Pick Rate 9.59%", "Blitz", "Pick Rate 9.59%"]);
  // An unrated slot gets no badge plate at all, not even a dash badge.
  await emitAugmentStage(page, 51, "unknown");
  await expect(tiers).toHaveText(["S", "B"]);
  await emitAugmentStage(page, 52, "reroll");
  await expect(tiers).toHaveText(["B", "A"]);
  await emitAugmentStage(page, 53, "hidden");
  await expect(layer).toBeHidden();
  await emitAugmentStage(page, 54, "reopened");
  await expect(layer).toBeVisible();
  await expect(tiers).toHaveText(["C", "B", "A"]);
  // Visibility ends when no new evidence arrives. This is explicitly not a pick.
  await expect(layer).toBeHidden({ timeout: 3000 });
});

test("live augment offers require a positive matching current game identity", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const card = page.locator("#live-mayhem");
  await expect(card).toBeVisible();
  const sendLiveIdentity = async (gameId, revision) => page.evaluate(({ gameId, revision }) => {
    const fixture = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-augment-choice"].find(([name]) => name === "live")[1];
    const live = { ...fixture };
    if (gameId == null) delete live.gameId;
    else live.gameId = gameId;
    window.previewRuntime.emit("live", live);
    // Evidence is always fresh, so the rejection has to come from match identity,
    // not from an accidentally expired TTL or mismatched champion or mode data.
    window.previewRuntime.emit("augment-selection", window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(revision));
  }, { gameId, revision });
  await sendLiveIdentity(null, 50);
  await expect(card).toBeHidden();
  await sendLiveIdentity(900099, 51);
  await expect(card).toBeHidden();
  await sendLiveIdentity(900021, 52);
  await expect(card).toBeVisible();
  await expect(card.locator(".maug-name")).toHaveText(["Preview first augment", "Preview second augment", "Preview third augment"]);
});

test("live retains hidden augment choices until explicit resolution or game end", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const card = page.locator("#live-mayhem");
  const names = card.locator(".maug-name");
  await expect(card).toBeVisible();
  await emitAugmentStage(page, 50, "reroll");
  await expect(names).toHaveText(["Preview rerolled augment", "Preview second augment", "Preview third augment"]);
  const observed = await names.allTextContents();
  await emitAugmentStage(page, 51, "hidden");
  await expect(card).toBeVisible();
  await expect(names).toHaveText(observed);
  await expect(card.locator("#live-mayhem-list > .settings-hint").first()).toHaveText(await page.evaluate(() => I18N.t("live.augments.hidden")));
  await emitAugmentStage(page, 52, "reopened");
  await expect(names).toHaveText(observed);
  await expect(card.locator(".tier-badge")).toHaveText(["C", "B", "A"]);
  await emitAugmentStage(page, 53, "resolved");
  await expect(card).toBeHidden();
  await emitAugmentStage(page, 54, "late");
  await expect(card).toBeVisible();
  await expect(names).toHaveCount(3);
  await page.evaluate(() => window.previewRuntime.emit("live", { inGame: false }));
  await expect(card).toBeHidden();
  await emitAugmentStage(page, 55, "visible");
  await expect(card).toBeHidden();
});

async function completeMayhemGame(page, gameId) {
  await page.evaluate(gameId => {
    const fixture = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-aram-mayhem"].find(([name]) => name === "live")[1];
    window.previewRuntime.emit("live", { ...fixture, gameId, sessionKey: "preview-game-" + gameId });
    window.previewRuntime.emit("live", { inGame: false });
  }, gameId);
}

async function emitMayhemPicks(page, gameId, players) {
  await page.evaluate(({ gameId, players }) => window.previewRuntime.emit("augment-picks", { mode: "mayhem", gameId, players }), { gameId, players });
}

const localPickedAugment = name => ({ name: "Preview local", champion: "Ahri", championId: 103, local: true, ids: [1041], names: [name] });

test("EOG shows confirmed local picks for the completed observed Mayhem game", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await completeMayhemGame(page, 101);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 101, [localPickedAugment("Game A selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Game A selected augment"]);
  await expect(page.locator("#live-mayhem-list .mayhem-champ-tiers-head")).toHaveText(await page.evaluate(() => I18N.t("live.augments.picked")));
  await expect(page.locator("#live-mayhem-list .tier-badge")).toHaveCount(0);
});

test("EOG from game A cannot leak into same-champion same-mode game B", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await completeMayhemGame(page, 101);
  await emitMayhemPicks(page, 101, [localPickedAugment("Game A selected augment")]);
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Game A selected augment"]);
  await completeMayhemGame(page, 102);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 101, [localPickedAugment("Late game A selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 102, [localPickedAugment("Game B selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Game B selected augment"]);
});

test("continuous live connection cannot carry game A EOG into unidentified game B", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  const card = page.locator("#live-mayhem");
  await expect(card).toBeVisible();
  await page.evaluate(() => {
    const fixture = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-aram-mayhem"].find(([name]) => name === "live")[1];
    window.previewRuntime.emit("live", { ...fixture, gameId: 101, sessionKey: "s1", contextGeneration: 1, gameTime: 600 });
    // Game 2999 stays reachable: no inGame:false between the two observed local
    // sessions. The new match does not have a Riot game ID yet.
    window.previewRuntime.emit("live", { ...fixture, gameId: null, sessionKey: "s2", contextGeneration: 2, gameTime: 5 });
  });
  await expect(card).toBeHidden();
  await emitMayhemPicks(page, 101, [localPickedAugment("Late game A selected augment")]);
  await expect(card).toBeHidden();
  await page.evaluate(() => window.previewRuntime.emit("live", { inGame: false }));
  await expect(card).toBeHidden();
});

test("EOG never substitutes a non-local player for the local Mayhem picks", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await completeMayhemGame(page, 102);
  const other = { ...localPickedAugment("Another player's selected augment"), name: "Preview other", local: false };
  await emitMayhemPicks(page, 102, [other]);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 102, [other, localPickedAugment("Local game B selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Local game B selected augment"]);
});

test("every control-panel scenario boots its requested stable state", async ({ page }) => {
  // Twenty scenarios run in one loop. The default 30 s budget is too short on the
  // GitHub runner.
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
      await expect(page.locator("#onboarding-overlay")).toBeVisible();
    } else if (link.scenario === "champ-select-prepick") {
      await expect(page.locator("#sec-pick-advisor")).toBeVisible();
    } else if (link.scenario.startsWith("champ-select") || link.scenario === "degraded-backend") {
      // Lane resolution matches the fixture (middle becomes Mid, bottom becomes ADC).
      // The second banner line shows the role, not the raw phase text.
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
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-my-team")).toBeVisible();
      await expect(page.locator("#draft-their-team")).toBeVisible();
      await expect(page.locator("#draft-my-team-grid .draft-team-cell")).toHaveCount(5);
      await expect(page.locator("#draft-timer")).toBeVisible();
    } else if (link.scenario === "draft-empty") {
      // Nothing picked or banned yet: an honest waiting state instead of an empty grid.
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-waiting")).toBeVisible();
      await expect(page.locator("#draft-my-team")).toBeHidden();
    } else if (link.scenario === "draft-ended") {
      await expect(page.locator("#live-draft")).toBeHidden();
    } else if (link.scenario === "loading-live") {
      await expect(page.locator("#live-loading")).toBeVisible();
      await expect(page.locator("#live-loading .lv-row")).toHaveCount(10);
    } else if (link.scenario === "loading-roster" || link.scenario === "loading-ended") {
      // Without the live switch, or after the session ends, the live tab stays normal.
      await expect(page.locator("#live-loading")).toBeHidden();
    } else if (link.scenario === "saved-profile") {
      await page.locator('.tab[data-tab="profile"]').click();
      await expect(page.locator("#profile-body .profile-name")).toHaveText("Zeptarus");
      await expect(page.locator("#profile-body .profile-favorite-entry")).not.toHaveCount(0);
    } else if (link.scenario === "tier-top20") {
      await page.locator('.tab[data-tab="recs"]').click();
      await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(20);
      await expect(page.locator("#tier-list-container .tier-list-toggle")).toBeVisible();
    } else if (link.scenario === "ingame-jinx") {
      await expect(page.locator("#phase")).toContainText("Summoner's Rift");
    } else if (link.scenario === "ingame-aram-mayhem") {
      // The live event can arrive before this check runs, so the state is not fixed in time.
      await expect(page.locator("#phase")).toContainText("Howling Abyss");
    } else {
      // MainMenu, Lobby and None are no longer shown as phase strings. Without a
      // role or whitelisted phase, the line shows the mode's map label, never a raw "None".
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
