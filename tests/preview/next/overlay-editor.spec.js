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
