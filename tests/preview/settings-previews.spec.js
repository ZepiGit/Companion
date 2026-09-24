import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "./live-suite.fixture.js";

const toggles = [
  ["item-progress", "itemProgress_v1"], ["skills", "skills_v1"],
  ["itemdiff", "itemdiff_v1"], ["timers", "timers_v1"], ["mayhem", "mayhemTier_v1"],
];

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`Settings graphics fit and retain toggle behavior at ${viewport.width}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/?preview=dashboard&pet=off");
    await page.locator('.tab[data-tab="settings"]').click();
    const figures = page.locator("#subtab-overlay .settings-preview");
    await expect(figures).toHaveCount(6);
    for (const figure of await figures.all()) {
      await figure.scrollIntoViewIfNeeded();
      await expect(figure).toBeVisible();
      expect(await figure.evaluate(node => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
      const box = await figure.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
    }
    for (const [id, key] of toggles) {
      const checkbox = page.locator(`#${id}-toggle`);
      const original = await checkbox.isChecked();
      await checkbox.focus();
      await checkbox.press("Space");
      await expect(checkbox).toBeChecked({ checked: !original });
      await expect.poll(() => page.evaluate(k => AppStorage.getItem(k), key)).toBe(original ? "0" : "1");
      await checkbox.press("Space");
      await expect(checkbox).toBeChecked({ checked: original });
    }
    const loading = page.locator("#ls-toggle");
    const enabled = await loading.isChecked();
    await loading.focus();
    await loading.press("Space");
    await expect(loading).toBeChecked({ checked: !enabled });
    await loading.press("Space");
    await expect(loading).toBeChecked({ checked: enabled });
    const a11y = await new AxeBuilder({ page }).include("#subtab-overlay").analyze();
    expect(a11y.violations).toEqual([]);
    await page.addStyleTag({ content: "#pet-sky, #pet-layer, #dev-preview-badge { display:none !important; } #overlay-inline-preview img { visibility:hidden; }" });
    await expect(page.locator(".settings-overlay-grid")).toHaveScreenshot(`settings-graphics-${viewport.width}.png`, { animations: "disabled" });
  });
}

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

test("Settings keeps four panel hold controls and separate augment detection opt-in", async ({ page }) => {
  await page.goto("/?preview=dashboard&pet=off");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  await expect(page.locator("#overlay-hold-rows .hold-row")).toHaveCount(4);
  await expect(page.locator("#hold-label-mayhem")).toHaveCount(0);
  for (const id of ["panel", "skills", "itemdiff", "timers"]) {
    const row = page.locator(".hold-row").filter({ has: page.locator("#hold-label-" + id) });
    const mode = row.locator(".hold-mode"), key = row.locator(".hold-key");
    await mode.selectOption("always");
    await expect(key).toBeDisabled();
    await mode.selectOption("hold");
    await expect(key).toBeEnabled();
    await key.selectOption("V");
    await expect.poll(() => page.evaluate(id => JSON.parse(AppStorage.getItem("overlayHold_v1"))[id], id)).toEqual({ mode: "hold", key: "V" });
  }
  const toggle = page.locator("#mayhem-toggle");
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

test("Settings preview captions and SVG labels follow every existing language", async ({ page }) => {
  await page.goto("/?preview=dashboard&pet=off");
  await page.locator('.tab[data-tab="settings"]').click();
  for (const lang of ["de", "es", "ko", "fr", "en"]) {
    await page.evaluate(code => I18N.setLang(code), lang);
    for (const figure of await page.locator("#subtab-overlay .settings-preview").all()) {
      const caption = figure.locator("figcaption");
      await expect(caption).toContainText(await page.evaluate(() => I18N.t("settings.preview.illustrative")));
      expect(await figure.locator("[data-i18n]").evaluateAll(nodes => nodes.every(n => n.textContent === I18N.t(n.dataset.i18n)))).toBe(true);
      expect(await figure.evaluate(node => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
    }
  }
});
