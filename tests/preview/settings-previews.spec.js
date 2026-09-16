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
