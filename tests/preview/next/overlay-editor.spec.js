import { bootedApp, expect, test, stored } from "../live-suite.fixture.js";

// The overlay layout editor (settings/overlay/editor.rs) against the
// preview mock: a real pointer drag on the stage moves the items panel,
// Save persists exactly one guarded overlayProfiles_v1 document with the
// new placement shares, and the seeded document keeps its other fields.

const profilesDoc = async (page) => {
  const raw = await stored(page, "overlayProfiles_v1");
  return raw ? JSON.parse(raw) : null;
};

test("dragging a panel on the stage and saving persists its new placement", async ({ page }) => {
  await bootedApp(page, "dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator("#subtab-overlay")).toBeVisible();

  const stage = page.locator("#overlay-editor-stage");
  const panel = page.locator("#overlay-editor-panel-panel");
  await expect(stage).toBeVisible();
  await expect(panel).toBeVisible();

  const before = await profilesDoc(page);
  const beforePlacement = before?.defaultLayout?.placements?.panel ?? null;

  // The editor sits far below the fold of the settings page: scroll it
  // into the viewport first, or the raw mouse coordinates land outside
  // the window and no pointer event ever reaches the stage.
  await stage.scrollIntoViewIfNeeded();
  await expect(panel).toBeVisible();

  const stageBox = await stage.boundingBox();
  const panelBox = await panel.boundingBox();
  expect(stageBox).not.toBeNull();
  expect(panelBox).not.toBeNull();

  const startX = panelBox.x + panelBox.width / 2;
  const startY = panelBox.y + panelBox.height / 2;
  await page.mouse.move(startX, startY);
  await page.mouse.down();
  await page.mouse.move(startX + 70, startY + 45, { steps: 12 });
  await expect.poll(async () => (await panel.boundingBox()).x).toBeGreaterThan(panelBox.x + 50);
  await expect.poll(async () => (await panel.boundingBox()).y).toBeGreaterThan(panelBox.y + 30);
  await page.mouse.up();

  await page.locator("#overlay-editor-save").click();
  await expect(page.locator("#overlay-editor-status")).toContainText(/saved/i);

  await expect
    .poll(async () => (await profilesDoc(page))?.defaultLayout?.placements?.panel?.u ?? null)
    .not.toBeNull();

  const after = await profilesDoc(page);
  const placement = after.defaultLayout.placements.panel;
  expect(placement.u).toBeGreaterThanOrEqual(0);
  expect(placement.u).toBeLessThanOrEqual(1);
  expect(placement.v).toBeGreaterThanOrEqual(0);
  expect(placement.v).toBeLessThanOrEqual(1);
  expect(placement.scale).toBeGreaterThan(0);

  // The drag moved the panel right and down from wherever it stood.
  if (beforePlacement) {
    expect(placement.u).toBeGreaterThan(beforePlacement.u);
    expect(placement.v).toBeGreaterThan(beforePlacement.v);
  } else {
    expect(placement.u).toBeGreaterThan(0);
    expect(placement.v).toBeGreaterThan(0);
  }
});

test("clicking a scale handle without moving keeps an inherited placement absent", async ({ page }) => {
  await bootedApp(page, "dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  const stage = page.locator("#overlay-editor-stage");
  const handle = page.locator("#overlay-editor-scale-handle-panel");
  await stage.scrollIntoViewIfNeeded();
  expect((await profilesDoc(page))?.defaultLayout?.placements?.panel).toBeUndefined();
  const box = await handle.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect(page.locator("#overlay-editor-drag-surface")).toBeVisible();
  await page.mouse.up();
  await page.locator("#overlay-editor-save").click();
  await expect(page.locator("#overlay-editor-status")).toContainText(/no changes to save/i);
  expect((await profilesDoc(page))?.defaultLayout?.placements?.panel).toBeUndefined();
});

test("aborting a scale drag restores the whole panel without materializing a placement", async ({ page }) => {
  await bootedApp(page, "dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  const stage = page.locator("#overlay-editor-stage");
  const panel = page.locator("#overlay-editor-panel-panel");
  const handle = page.locator("#overlay-editor-scale-handle-panel");
  await stage.scrollIntoViewIfNeeded();
  const style = () => panel.evaluate(node => node.parentElement.style.cssText);
  const before = await style();
  const original = (await profilesDoc(page))?.defaultLayout?.placements?.panel ?? null;
  for (const cancel of ["escape", "pointercancel", "leave"]) {
    await stage.scrollIntoViewIfNeeded();
    const width = (await panel.boundingBox()).width;
    const box = await handle.boundingBox();
    const x = box.x + box.width / 2;
    const y = box.y + box.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 40, y, { steps: 6 });
    await expect.poll(async () => (await panel.boundingBox()).width).toBeGreaterThan(width);
    if (cancel === "escape") await page.keyboard.press("Escape");
    if (cancel === "pointercancel") await page.locator("#overlay-editor-drag-surface").dispatchEvent("pointercancel");
    if (cancel === "leave") await page.mouse.move(1, 1);
    await expect.poll(style).toBe(before);
    await page.mouse.up();
  }
  await page.locator("#overlay-editor-save").click();
  await expect(page.locator("#overlay-editor-status")).not.toBeEmpty();
  expect((await profilesDoc(page))?.defaultLayout?.placements?.panel ?? null).toEqual(original);
});

test("a layer drop commits once and keyboard edits stay locked until its ACK", async ({ page }) => {
  await bootedApp(page, "dashboard");
  await page.locator('.tab[data-tab="settings"]').click();
  const options = page.locator("#overlay-editor-layers [role=option]");
  const order = () => options.evaluateAll(rows => rows.map(row => row.id));
  const before = await order();
  const expected = [...before.slice(1, 3), before[0], ...before.slice(3)];
  await options.first().dragTo(options.nth(2));
  await expect.poll(order).toEqual(expected);
  await page.evaluate(() => window.previewRuntime.setCommandDelay("storage_set", 1500));
  const save = page.locator("#overlay-editor-save");
  await save.click();
  await expect(save).toBeDisabled();
  await expect(page.locator("#overlay-editor-automatic")).toBeDisabled();
  await expect(page.locator("#overlay-editor-target")).toBeDisabled();
  const panel = page.locator("#overlay-editor-panel-panel");
  const position = await panel.evaluate(node => node.parentElement.style.cssText);
  await panel.press("ArrowRight");
  await options.first().press("Control+ArrowDown");
  expect(await order()).toEqual(expected);
  expect(await panel.evaluate(node => node.parentElement.style.cssText)).toBe(position);
  await expect(save).toBeEnabled();
  await expect(page.locator("#overlay-editor-status")).toContainText(/saved/i);
  expect((await profilesDoc(page)).defaultLayout.order).toEqual(
    expected.map(id => id.replace("overlay-editor-option-", "")).reverse(),
  );
});
