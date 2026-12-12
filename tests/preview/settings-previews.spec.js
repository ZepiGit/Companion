import AxeBuilder from "@axe-core/playwright";
import { VIEWPORTS, expect, openOverlaySettings, test } from "./live-suite.fixture.js";

const toggles = [
  ["item-progress", "itemProgress_v1"], ["skills", "skills_v1"],
  ["itemdiff", "itemdiff_v1"], ["timers", "timers_v1"], ["inhibitors", "inhibitors_v1"], ["mayhem", "mayhemTier_v1"], ["wards", "wards_v1"],
  ["jungle-route", "jungleRoute_v1"],
];
// Overlay cards that have a disclosure button. The fullscreen info card has none.
const cardIds = ["items", "skills", "itemdiff", "timers", "inhibitors", "augments", "loadscreen", "jungler", "wards", "aram-heal", "jungle-route"];
const GRID_CHILDREN = 12; // Expected count, set independently of the DOM and the registry.

const disclosure = (page, id) => page.locator(`#overlay-card-${id}-customize`);
async function openDetails(page, id) {
  const button = disclosure(page, id);
  await button.scrollIntoViewIfNeeded();
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(`#overlay-card-${id}-details`)).toBeVisible();
}

for (const viewport of VIEWPORTS) {
  test(`Settings graphics fit and retain toggle behavior at ${viewport.width}`, async ({ page }, testInfo) => {
    // The case drives every control of the grid, scans the tall page twice with axe and
    // screenshots it: 31-35 s on the Dioxus build, so the 30 s limit cuts it off in the
    // screenshot. Only the Dioxus project gets the longer limit, like the language case below.
    test.slow(testInfo.project.name.startsWith("app:"), "every control, two axe scans, one tall screenshot");
    await page.setViewportSize(viewport);
    await openOverlaySettings(page);
    // The global section comes once before the grid, which has two computed columns.
    const layout = await page.evaluate(() => {
      const host = document.querySelector("#overlay-cards-host"), grid = document.querySelector("#overlay-card-grid");
      return {
        order: [...host.children].map(node => node.id),
        columns: getComputedStyle(grid).gridTemplateColumns.split(" ").length,
        orderInGrid: [...grid.children].map(node => node.dataset.overlayCard ?? node.dataset.i18n),
        headingsSpanGrid: [...grid.querySelectorAll(":scope > h2")].every(node => node.offsetWidth === grid.clientWidth),
        globals: document.querySelectorAll("#overlay-globals").length,
        overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
      };
    });
    expect(layout.order).toEqual(["overlay-globals", "overlay-card-grid"]);
    expect(layout.columns).toBe(2);
    expect(layout.orderInGrid).toEqual([
      "mode.rift", "items", "skills", "itemdiff", "timers", "inhibitors", "jungler", "wards", "jungle-route", "loadscreen",
      "mode.alt", "augments", "aram-heal",
      "settings.gameConfig", "fullscreen",
    ]);
    expect(layout.headingsSpanGrid).toBe(true);
    expect(layout.globals).toBe(1);
    expect(layout.overflow).toBe(false);
    // The fullscreen info card has its own action bar and no module switch.
    const figures = page.locator('#overlay-card-grid .overlay-card:not([data-overlay-info="true"]) > .settings-preview');
    await expect(figures).toHaveCount(cardIds.length);
    const infoFigure = page.locator('#overlay-card-fullscreen > .settings-preview');
    await infoFigure.scrollIntoViewIfNeeded();
    await expect(infoFigure).toBeVisible();
    expect(await infoFigure.evaluate(node => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
    for (const figure of await figures.all()) {
      await figure.scrollIntoViewIfNeeded();
      await expect(figure).toBeVisible();
      expect(await figure.evaluate(node => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
      const box = await figure.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
      // The heading and purpose precede the example; both actions follow it.
      const order = await figure.evaluate(node => {
        const root = node.parentElement;
        const bounds = selector => root.querySelector(selector).getBoundingClientRect();
        return bounds(".overlay-card-heading").bottom <= bounds(".overlay-card-description").top + 1
          && (bounds(".overlay-card-description").bottom <= node.getBoundingClientRect().top + 1
            || bounds(".overlay-card-description").right <= node.getBoundingClientRect().left)
          && node.getBoundingClientRect().bottom <= bounds(".overlay-card-actions").top + 1;
      });
      expect(order).toBe(true);
    }
    for (const [id, key] of toggles) {
      const checkbox = page.locator(`#${id}-toggle`);
      await checkbox.scrollIntoViewIfNeeded();
      const original = await checkbox.isChecked();
      await checkbox.focus();
      await checkbox.press("Space");
      await expect(checkbox).toBeChecked({ checked: !original });
      await expect.poll(() => page.evaluate(k => AppStorage.getItem(k), key)).toBe(original ? "0" : "1");
      await checkbox.press("Space");
      await expect(checkbox).toBeChecked({ checked: original });
    }
    const loading = page.locator("#ls-toggle");
    await loading.scrollIntoViewIfNeeded();
    await expect(loading).toBeEnabled();
    const enabled = await loading.isChecked();
    await loading.focus();
    await loading.press("Space");
    await expect(loading).toBeChecked({ checked: !enabled });
    await loading.press("Space");
    await expect(loading).toBeChecked({ checked: enabled });
    // Jungler: only the existing controller writes; the state comes back confirmed.
    const jungler = page.locator("#jungle-enabled");
    await jungler.scrollIntoViewIfNeeded();
    await expect(jungler).toBeEnabled();
    const jungleOriginal = await jungler.isChecked();
    await jungler.focus();
    await jungler.press("Space");
    await expect(jungler).toBeChecked({ checked: !jungleOriginal });
    await expect.poll(() => page.evaluate(() => window.jungleTracker.get()?.config.enabled)).toBe(!jungleOriginal);
    await jungler.press("Space");
    await expect(jungler).toBeChecked({ checked: jungleOriginal });
    await expect.poll(() => page.evaluate(() => window.jungleTracker.get()?.config.enabled)).toBe(jungleOriginal);
    // Heal relic: the backend owns the opt-in, set only through a command; confirmation comes from the snapshot.
    const relic = page.locator("#relic-enabled");
    await relic.scrollIntoViewIfNeeded();
    await expect(relic).toBeEnabled();
    await expect(relic).not.toBeChecked();
    await expect(page.locator("#relic-enabled-hint")).toBeVisible();
    await relic.focus();
    await relic.press("Space");
    await expect(relic).toBeChecked();
    await expect.poll(() => page.evaluate(() => AppStorage.getItem("relicTracker_v1"))).toBe('{"enabled":true}');
    await relic.press("Space");
    await expect(relic).not.toBeChecked();
    await expect.poll(() => page.evaluate(() => AppStorage.getItem("relicTracker_v1"))).toBe('{"enabled":false}');
    // The timer minimap action sits in the card's details, which start hidden, below the figure and the actions.
    const minimap = page.locator("#minimap-mode");
    await expect(minimap).toBeHidden();
    await openDetails(page, "timers");
    await expect(minimap).toBeVisible();
    const card = page.locator('[data-overlay-card="timers"]');
    expect(await card.evaluate(root => root.querySelector("#overlay-card-timers-details").contains(root.querySelector("#minimap-mode")))).toBe(true);
    const timerFigure = page.locator("figure[aria-labelledby='timers-preview-caption']");
    const buttonBox = await minimap.boundingBox(), figureBox = await timerFigure.boundingBox();
    expect(buttonBox.x).toBeGreaterThanOrEqual(0);
    expect(buttonBox.x + buttonBox.width).toBeLessThanOrEqual(viewport.width);
    expect(buttonBox.y).toBeGreaterThanOrEqual(figureBox.y + figureBox.height);
    const a11y = await new AxeBuilder({ page }).include("#subtab-overlay").analyze();
    expect(a11y.violations).toEqual([]);
    for (const id of cardIds) if (id !== "timers") await openDetails(page, id);
    const a11yOpen = await new AxeBuilder({ page }).include("#subtab-overlay").analyze();
    expect(a11yOpen.violations).toEqual([]);
    // Focus is visible (2px accent) and small targets are at least 24px.
    const targets = await page.evaluate(() => [...document.querySelectorAll("#overlay-cards-host :is(button, select, input[type=checkbox], input[type=radio], input[type=range], summary)")]
      .filter(node => node.getClientRects().length)
      .map(node => ({ id: node.id || node.className, w: node.getBoundingClientRect().width, h: node.getBoundingClientRect().height }))
      .filter(node => node.w < 24 || node.h < 24));
    expect(targets).toEqual([]);
    // Keyboard modality: focus the previous control, then Tab to the disclosure button.
    // Only then does :focus-visible apply (style.css, after mouse clicks).
    await page.locator("#item-progress-toggle").focus();
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => document.activeElement?.id)).toBe("overlay-card-items-customize");
    // Window scaling (CSS zoom on <html>) snaps outline widths to whole device pixels.
    // The expected width is 2 CSS px, snapped the same way the browser does it.
    const focus = await page.evaluate(() => {
      const style = getComputedStyle(document.activeElement);
      const zoom = Number(getComputedStyle(document.documentElement).zoom) || 1;
      const device = 2 * zoom * window.devicePixelRatio;
      return { style: style.outlineStyle, width: parseFloat(style.outlineWidth),
        expected: Math.max(1, Math.floor(device + 1e-6)) / (zoom * window.devicePixelRatio) };
    });
    expect(focus.style).toBe("solid");
    expect(focus.width).toBeCloseTo(focus.expected, 4);
    // Close all disclosures before the screenshot so the image is deterministic.
    for (const id of cardIds) {
      const button = disclosure(page, id);
      if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
      await expect(button).toHaveAttribute("aria-expanded", "false");
    }
    await page.addStyleTag({ content: "#pet-sky, #pet-layer, #dev-preview-badge { display:none !important; } #overlay-inline-preview img { visibility:hidden; }"
      // The grid is several viewports tall and scrolls inside #main (overflow:auto, CSS zoom).
      // Scrolling it section by section produced unsnapped black tiles and stamped the titlebar
      // into the image. For the capture the document scrolls instead; column widths stay unchanged.
      + " html, body, .app-shell, .app-content, #main { height:auto !important; max-height:none !important; overflow:visible !important; }"
      + " .window-titlebar { position:static !important; }" });
    // The element is 1419x5168 at the wide viewport: taking and comparing the image alone
    // takes about 2.5 s, so the default 5 s expectation times out on a busy machine before
    // it reaches the comparison. The comparison itself stays exact (default threshold).
    await expect(page.locator("#overlay-cards-host")).toHaveScreenshot(`settings-graphics-${viewport.width}.png`, { animations: "disabled", timeout: 20_000 });
  });
}

test("Overlay cards collapse to one column below 900px without horizontal overflow", async ({ page }) => {
  await page.setViewportSize({ width: 880, height: 900 });
  await openOverlaySettings(page);
  const result = await page.evaluate(() => ({
    columns: getComputedStyle(document.querySelector("#overlay-card-grid")).gridTemplateColumns.split(" ").length,
    overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
  }));
  expect(result).toEqual({ columns: 1, overflow: false });
});

test("Examples show a second scenario without enabling overlays or starting capture", async ({ page }) => {
  await openOverlaySettings(page);
  await page.locator("#overlay-master-toggle").uncheck();
  await expect(page.locator("#ov-preview")).toBeDisabled();
  const settings = () => page.evaluate(() => ({
    switches: [...document.querySelectorAll('#overlay-cards-host [role="switch"]')].map(node => node.checked),
    writes: previewRuntime.invokeCalls.filter(({ command }) => /^(set_|start_|storage_set|overlay_)/.test(command)).length,
  }));
  const before = await settings();
  for (const id of cardIds) {
    const card = page.locator(`[data-overlay-card="${id}"]`);
    const button = card.locator(".overlay-card-test");
    const caption = card.locator("figcaption");
    const graphic = card.locator(".settings-preview svg");
    const initial = await caption.textContent();
    const drawing = await graphic.innerHTML();
    await button.press("Enter");
    await expect(button).toHaveAttribute("aria-pressed", "true");
    await expect(caption).not.toHaveText(initial);
    await expect(caption).toHaveAttribute("data-i18n", /^settings\.preview\.test\./);
    expect(await graphic.innerHTML()).not.toBe(drawing);
    await expect(card.locator(".overlay-card-details")).toBeHidden();
    await button.press("Space");
    await expect(caption).toHaveText(initial);
    await expect(button).toHaveAttribute("aria-pressed", "false");
    expect(await graphic.innerHTML()).toBe(drawing);
  }
  expect(await settings()).toEqual(before);
});

test("Every overlay disclosure is closed initially, keyboard operable and closes with Escape back to its button", async ({ page }) => {
  await openOverlaySettings(page);
  for (const id of cardIds) {
    const button = disclosure(page, id), details = page.locator(`#overlay-card-${id}-details`);
    await expect(button).toHaveAttribute("aria-expanded", "false");
    await expect(button).toHaveAttribute("aria-controls", `overlay-card-${id}-details`);
    await expect(details).toBeHidden();
    expect(await details.evaluate(node => [...node.querySelectorAll("button, input, select, summary")].every(control => control.getClientRects().length === 0))).toBe(true);
    await button.scrollIntoViewIfNeeded();
    await button.focus();
    await button.press("Enter");
    await expect(button).toHaveAttribute("aria-expanded", "true");
    await expect(details).toBeVisible();
    // Escape comes from a detail control. Augment details hold only status text, so there
    // the key is dispatched on the detail container instead.
    const inner = details.locator("button:enabled, input:enabled, select:enabled").first();
    if (await inner.count()) {
      await inner.focus();
      await expect(inner).toBeFocused();
      await inner.press("Escape");
    } else {
      await details.evaluate(node => node.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })));
    }
    await expect(button).toHaveAttribute("aria-expanded", "false");
    await expect(details).toBeHidden();
    await expect(button).toBeFocused();
    await button.press("Space");
    await expect(button).toHaveAttribute("aria-expanded", "true");
    await button.press("Space");
    await expect(button).toHaveAttribute("aria-expanded", "false");
  }
  await expect(page.locator("#overlay-card-grid .overlay-card-details .overlay-card-close, #overlay-card-grid [data-overlay-close]")).toHaveCount(0);
});

test("Loadscreen calibration inputs are bound by the early mount and persist, display and reset", async ({ page }) => {
  await openOverlaySettings(page);
  await openDetails(page, "loadscreen");
  await expect(page.locator("#ls-live-toggle")).toBeVisible();
  const summary = page.locator(".loading-calibration > summary");
  await summary.scrollIntoViewIfNeeded();
  await summary.click();
  await expect(page.locator(".loading-calibration")).toHaveJSProperty("open", true);
  const stored = () => page.evaluate(() => JSON.parse(AppStorage.getItem("loadingCalibration_v1") || "null"));
  await page.locator("#ls-calibration-on").check();
  await expect.poll(stored).toMatchObject({ enabled: true });
  await page.locator("#ls-calibration-scale").fill("150");
  await page.locator("#ls-calibration-x").fill("12");
  await page.locator("#ls-calibration-y").fill("-20");
  await expect.poll(stored).toMatchObject({ enabled: true, scale: 150, x: 12, y: -20 });
  await expect(page.locator("#ls-calibration-scale-value")).toHaveText("150%");
  await expect(page.locator("#ls-calibration-x-value")).toHaveText("12%");
  await expect(page.locator("#ls-calibration-y-value")).toHaveText("-20%");
  await page.locator("#ls-calibration-reset").click();
  await expect.poll(stored).toBeNull();
  await expect(page.locator("#ls-calibration-on")).not.toBeChecked();
  await expect(page.locator("#ls-calibration-scale-value")).toHaveText("100%");
});

test("Settings App log keeps untranslated diagnostics closed behind a localized disclosure", async ({ page }) => {
  await page.goto("/?preview=dashboard&pet=off");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-app").click();
  const log = page.locator("#log");
  await expect(log).toBeHidden();
  const details = page.locator("#app-log-details"), summary = details.locator("summary");
  const raw = "LCU nicht verbunden: Originaldiagnose unverändert\nFehlercode: 503";
  await page.evaluate((message) => window.log(message), raw);
  for (const language of ["en", "es", "ko"]) {
    await page.locator("#ui-lang").selectOption(language);
    const labels = await page.evaluate(() => ({ diagnostics: I18N.t("state.diagnostics"), log: I18N.t("settings.log") }));
    await expect(details.locator("xpath=..").locator("h2")).toHaveText(labels.log);
    await expect(summary).toHaveText(labels.diagnostics);
    await expect(summary).toBeVisible();
    await expect(details).not.toHaveAttribute("open");
    await expect(log).toBeHidden();
    expect(await log.textContent()).toContain(raw);
    expect(await page.locator("#subtab-app").innerText()).not.toContain(raw);
    await summary.focus();
    await summary.press("Enter");
    await expect(details).toHaveAttribute("open", "");
    await expect(log).toBeVisible();
    expect(await log.textContent()).toContain(raw);
    await summary.press("Enter");
    await expect(details).not.toHaveAttribute("open");
    await expect(log).toBeHidden();
    expect(await log.textContent()).toContain(raw);
  }
});

test("Settings offers a keyboard-operable hold control for every overlay panel and a separate augment detection opt-in", async ({ page }) => {
  await openOverlaySettings(page);
  const panelIds = await page.evaluate(() => LolData.OVERLAY_PANELS.map(panel => panel.id));
  // Exactly these eight hold panels as a set. The registry order in shared.js is not part of this contract.
  expect([...panelIds].sort()).toEqual(["inhibitors", "itemdiff", "jungle-route", "jungler", "panel", "skills", "timers", "wards"]);
  expect(panelIds).toHaveLength(8);
  // One hold row per registry panel (wards included), each in its card's details.
  // None for Mayhem or the loading screen, and none for heal relics.
  await expect(page.locator("#overlay-card-grid .hold-row")).toHaveCount(8);
  await expect(page.locator("#hold-label-mayhem")).toHaveCount(0);
  await expect(page.locator('[data-overlay-card="augments"] .hold-row, [data-overlay-card="loadscreen"] .hold-row, [data-overlay-card="aram-heal"] .hold-row')).toHaveCount(0);
  await expect(page.locator('#overlay-card-wards-details .hold-row')).toHaveCount(1);
  await expect(page.locator('#overlay-card-inhibitors-details .hold-row[data-panel="inhibitors"]')).toHaveCount(1);
  for (const id of panelIds) {
    const row = page.locator("#overlay-card-grid .hold-row").filter({ has: page.locator("#hold-label-" + id) });
    const card = row.locator("xpath=ancestor::section[contains(@class,'overlay-card')]");
    await card.locator(".overlay-card-customize").scrollIntoViewIfNeeded();
    if ((await card.locator(".overlay-card-customize").getAttribute("aria-expanded")) !== "true") await card.locator(".overlay-card-customize").click();
    const mode = row.locator(".hold-mode"), key = row.locator(".hold-key");
    if (id === "itemdiff") {
      await expect(mode).toHaveCount(0);
      await key.selectOption("V");
      continue;
    }
    await expect(mode).toBeVisible();
    await mode.selectOption("always");
    await expect(key).toBeDisabled();
    await mode.selectOption("hold");
    await expect(key).toBeEnabled();
    await key.selectOption("V");
    await expect.poll(() => page.evaluate(id => JSON.parse(AppStorage.getItem("overlayHold_v1"))[id], id)).toEqual({ mode: "hold", key: "V" });
  }
  const toggle = page.locator("#mayhem-toggle");
  await toggle.scrollIntoViewIfNeeded();
  const original = await toggle.isChecked();
  await toggle.focus();
  await toggle.press("Space");
  await expect(toggle).toBeChecked({ checked: !original });
  await expect.poll(() => page.evaluate(() => AppStorage.getItem("mayhemTier_v1"))).toBe(original ? "0" : "1");
  const figure = page.locator('figure[aria-labelledby="mayhem-preview-caption"]');
  await expect(figure).toBeVisible();
  const boxes = await figure.locator("svg text").evaluateAll(nodes => nodes
    .filter(node => /^[SABCD–]$/.test(node.textContent.trim()))
    .map(node => node.getBoundingClientRect().toJSON()));
  expect(boxes).toHaveLength(3);
  expect(boxes[0].x + boxes[0].width).toBeLessThan(boxes[1].x);
  expect(boxes[1].x + boxes[1].width).toBeLessThan(boxes[2].x);
  await expect(figure.locator("svg")).not.toContainText(/\bWR\b|win\s*rate|%/i);
});

test("Settings preview captions and card texts follow every existing language, closed and opened", async ({ page }, testInfo) => {
  // About 900 browser round trips: 28-35 s on the old UI and the Dioxus build alike, so the 30 s limit
  // leaves no room for a busy machine. Only the Dioxus project gets the longer limit.
  test.slow(testInfo.project.name.startsWith("app:"), "about 900 browser round trips");
  await openOverlaySettings(page);
  const checkLanguage = async () => {
    for (const figure of await page.locator("#overlay-card-grid .settings-preview").all()) {
      const caption = figure.locator("figcaption");
      await expect(figure.locator(".overlay-preview-location > :last-child")).toHaveText(await page.evaluate(() => I18N.t("settings.preview.sampleTag")));
      await expect(caption).toHaveText(await caption.evaluate(node => I18N.t(node.dataset.i18n)));
      expect(await figure.locator("[data-i18n]").evaluateAll(nodes => nodes.every(n => n.textContent === I18N.t(n.dataset.i18n)))).toBe(true);
      expect(await figure.evaluate(node => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
    }
    const result = await page.evaluate(() => {
      const nodes = [...document.querySelectorAll("#overlay-cards-host [data-i18n]")];
      return {
        clipped: [...document.querySelectorAll("#overlay-card-grid svg text")].filter(node => {
          const box = node.getBBox(), view = node.ownerSVGElement.viewBox.baseVal;
          if (box.x < 0 || box.y < 0 || box.x + box.width > view.width || box.y + box.height > view.height) return true;
          return [...node.ownerSVGElement.querySelectorAll("text")].some(other => {
            if (other === node) return false;
            const b = other.getBBox();
            return box.x < b.x + b.width && b.x < box.x + box.width && box.y < b.y + b.height && b.y < box.y + box.height;
          });
        }).map(node => node.textContent),
        raw: nodes.filter(n => n.textContent.trim() === n.dataset.i18n || /^settings\.overlay\.cards\./.test(n.textContent.trim())).map(n => n.dataset.i18n),
        stale: nodes.filter(n => n.textContent !== I18N.t(n.dataset.i18n)).map(n => n.dataset.i18n),
        overflow: [...document.querySelectorAll("#overlay-card-grid .overlay-card")].filter(n => n.scrollWidth > n.clientWidth + 1).map(n => n.id),
        page: document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
      };
    });
    expect(result).toEqual({ clipped: [], raw: [], stale: [], overflow: [], page: false });
  };
  for (const lang of ["de", "es", "ko", "fr", "en"]) {
    await page.evaluate(code => I18N.setLang(code), lang);
    await checkLanguage();
    for (const id of cardIds) await openDetails(page, id);
    await checkLanguage();
    // A language change does not remount and does not reset the disclosures.
    for (const id of cardIds) await expect(disclosure(page, id)).toHaveAttribute("aria-expanded", "true");
    for (const id of cardIds) await disclosure(page, id).click();
  }
});

test("Settings search finds hidden detail text, clears again and keeps working after refresh and language change", async ({ page }) => {
  await openOverlaySettings(page);
  const search = page.locator("#settings-search"), cards = page.locator("#overlay-card-grid > .overlay-card");
  const visibleIds = () => page.evaluate(() => [...document.querySelectorAll("#overlay-card-grid > .overlay-card")].filter(n => !n.hidden).map(n => n.dataset.overlayCard));
  const headings = page.locator("#overlay-card-grid > h2:visible");
  await expect(headings).toHaveText(["Summoner's Rift", "ARAM & Arena", "Game config"]);
  await search.fill("Arena");
  await expect(headings).toHaveText(["ARAM & Arena"]);
  await expect(page.locator("#overlay-card-augments")).toBeVisible();
  await expect(page.locator("#overlay-card-aram-heal")).toBeVisible();
  await search.fill("Game config");
  await expect(headings).toHaveText(["Game config"]);
  await expect.poll(visibleIds).toEqual(["fullscreen"]);
  // The text exists only in the closed details of the loading-screen card.
  const needle = await page.evaluate(() => I18N.t("calibration.hint").slice(0, 24).toLowerCase());
  await expect(page.locator("#overlay-card-loadscreen-details")).toBeHidden();
  await search.fill(needle);
  await expect.poll(visibleIds).toEqual(["loadscreen"]);
  await expect(headings).toHaveText(["Summoner's Rift"]);
  await expect(page.locator("#overlay-card-loadscreen-details")).toBeHidden();
  await disclosure(page, "loadscreen").click();
  await expect(page.locator("#overlay-card-loadscreen-details")).toBeVisible();
  // A refresh (language or hint path) must not change the search results.
  await page.evaluate(() => window.OverlayCards.refresh());
  expect(await visibleIds()).toEqual(["loadscreen"]);
  await page.locator("#settings-search-clear").click();
  await expect(cards).toHaveCount(GRID_CHILDREN);
  await expect.poll(visibleIds).toHaveLength(GRID_CHILDREN);
  // A language change keeps working while a search is active.
  await search.fill("zzzz-no-match");
  await expect.poll(visibleIds).toEqual([]);
  await expect(headings).toHaveCount(0);
  await page.evaluate(() => I18N.setLang("de"));
  await page.locator("#settings-search-clear").click();
  await expect.poll(visibleIds).toHaveLength(GRID_CHILDREN);
  await expect(headings).toHaveText(["Summoner's Rift", "ARAM & Arena", "Spielkonfiguration"]);
  await page.evaluate(() => I18N.setLang("en"));
});

test("Heal card: consent outside details, status text, calibration proxy uses the existing move action, no own hold", async ({ page }) => {
  await openOverlaySettings(page);
  const hint = page.locator("#relic-enabled-hint");
  await expect(hint).toBeVisible();
  expect(await hint.evaluate(node => !!node.closest(".overlay-card-details"))).toBe(false);
  expect((await page.locator("#relic-enabled").getAttribute("aria-describedby")).split(" ")).toEqual(expect.arrayContaining(["relic-enabled-hint", "relic-preview-caption"]));
  await openDetails(page, "aram-heal");
  const status = page.locator("#relic-status");
  await expect(status).toHaveAttribute("role", "status");
  await expect(status).toHaveText(await page.evaluate(() => I18N.t("relic.status.off")));
  await expect(page.locator("#overlay-card-aram-heal-details")).toContainText(await page.evaluate(() => I18N.t("relic.assumption")));
  await expect(page.locator("#overlay-card-aram-heal-details input, #overlay-card-aram-heal-details select")).toHaveCount(0);
  const proxy = page.locator("#relic-open-minimap");
  await expect(proxy).toBeEnabled();
  await proxy.click();
  await expect(page.locator("#ov-move")).toHaveText("Save position");
  await proxy.click();
  await expect(page.locator("#ov-move")).toHaveText("Save position", { timeout: 1000 });
  await page.locator("#ov-move").click();
  await expect(page.locator("#ov-move")).toHaveText("Move overlay");
  // On a setter failure the state stays at the last confirmed value and the error is shown.
  await page.evaluate(() => previewRuntime.setCommandFailure("set_relic_tracker_enabled", "disk full"));
  const toggle = page.locator("#relic-enabled");
  await toggle.scrollIntoViewIfNeeded();
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await expect(page.locator("#overlay-card-aram-heal-status")).toContainText(await page.evaluate(() => I18N.t("settings.overlay.cards.failed")));
  await page.evaluate(() => previewRuntime.setCommandFailure("set_relic_tracker_enabled", null));
});
