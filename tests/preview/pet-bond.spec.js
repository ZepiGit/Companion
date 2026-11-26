import { stat, utimes } from "node:fs/promises";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "./live-suite.fixture.js";

async function openPet(page, { meals = 0, firstTouch = false, reduced = true, width = 1080, height = 720, bond } = {}) {
  await page.setViewportSize({ width, height });
  let snapshot = bond || { schemaVersion: 1, mealsAccepted: meals, firstTouch, milestones: {} };
  await page.route("**/pet.js", async (route) => {
    const response = await route.fetch();
    const settings = { on: true, e5: true, e1: false, e6: false, horizon: false, reduce: reduced ? "on" : "off" };
    // The test sets only the initial state; the real storage and pet chain stays active.
    await route.fulfill({ response, body: `AppStorage.setItem('petBond_v1', ${JSON.stringify(JSON.stringify(snapshot))});AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});\n${await response.text()}` });
  });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect(page.locator('[data-pet-grass="0"]')).toBeVisible();
  return { async saveSnapshot() { snapshot = JSON.parse(await page.evaluate(() => AppStorage.getItem("petBond_v1"))); } };
}
const state = (page) => page.evaluate(() => window.LoLPet.state());
const grass = (page) => page.locator("[data-pet-grass]:visible").first();
const touch = (page) => page.locator("#pet-touch");

async function drag(page, valid) {
  const from = await grass(page).boundingBox();
  const to = await touch(page).boundingBox();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(valid ? to.x + to.width / 2 : 500, valid ? to.y + to.height / 2 : 400, { steps: 8 });
  await page.mouse.up();
}

test("grass click and keyboard share the bite; unlock requires a new touch and survives reload", async ({ page }) => {
  const fixture = await openPet(page, { meals: 5 });
  await grass(page).focus(); await page.keyboard.press("Enter");
  await page.keyboard.press("Tab"); await expect(touch(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(6);
  expect((await state(page)).bond.firstTouch).toBe(false);
  await expect.poll(async () => (await state(page)).activity).toBe("idle");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await state(page)).bond.firstTouch).toBe(true);
  await expect(page.locator(".pet-heart")).toHaveCount(1);
  await fixture.saveSnapshot(); await page.reload();
  await expect.poll(async () => (await state(page)).bond.firstTouch).toBe(true);
  expect((await state(page)).input).toBe("none");
  expect((await state(page)).bond.mealsAccepted).toBe(6);
});

test("captured grass returns on invalid drop and commits once under window scaling", async ({ page }) => {
  await openPet(page, { meals: 5, width: 1568, height: 1029 });
  const id = await grass(page).getAttribute("data-food-id");
  const pet = await page.evaluateHandle(() => window.LoLPet);
  const source = join(process.cwd(), "ui", "pet.js"), original = await stat(source);
  try {
    // Change only the timestamp. A watching dev server would reload in the middle of the drag.
    await utimes(source, original.atime, new Date(Math.max(Date.now(), original.mtimeMs + 1000)));
    await drag(page, false);
    await expect(grass(page)).toHaveAttribute("data-food-id", id);
    expect((await state(page)).bond.mealsAccepted).toBe(5);
    await drag(page, true);
    await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(6);
    expect((await state(page)).bond.firstTouch).toBe(false);
    expect((await state(page)).food).toHaveLength(0);
    expect(await page.evaluate((originalPet) => window.LoLPet === originalPet, pet)).toBe(true);
  } finally {
    await utimes(source, original.atime, original.mtime);
    await pet.dispose();
  }
});

test("Escape, modal and disable clean input; accessible target layers do not block app controls", async ({ page }) => {
  await openPet(page);
  await grass(page).click(); await page.keyboard.press("Escape");
  expect((await state(page)).input).toBe("none");
  await grass(page).click();
  await page.locator("#customize-btn").click();
  await expect(page.locator("#customize-drawer")).toBeVisible();
  await expect(touch(page)).toBeHidden();
  expect((await state(page)).input).toBe("none");
  await page.keyboard.press("Escape");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  await page.locator("#pet-on").uncheck();
  await expect(touch(page)).toBeHidden();
  await expect(grass(page)).toHaveCount(0);
  const violations = (await new AxeBuilder({ page }).include("#pet-settings-card").include("#pet-interactions").withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"]).analyze()).violations;
  expect(violations).toEqual([]);
  await expect(page.locator("#pet-layer")).toHaveAttribute("aria-hidden", "true");
});

test("appearance toggles preserve grass and feeding instead of restarting the pet", async ({ page }) => {
  await openPet(page);
  await page.locator('.tab[data-tab="settings"]').click(); await page.locator("#subtab-btn-appear").click();
  await page.waitForFunction(() => !document.getElementById("pet-touch").hidden);
  const original = (await state(page)).food;
  for (const key of ["reduce", "bubbles", "e1", "e4", "e6", "horizon"]) {
    const before = await state(page);
    await page.locator(`#pet-${key}`).click();
    await expect(grass(page)).toBeVisible();
    const after = await state(page);
    expect(after.food.map((f) => f.id)).toEqual(original.map((f) => f.id));
    expect(after.op).toBe(1);
    if (key === "reduce") { expect(Math.abs(after.x - before.x)).toBeLessThan(8); expect(Math.abs(after.y - before.y)).toBeLessThan(8); }
  }
  await page.locator("#pet-reduce").check();
  await grass(page).click(); await touch(page).click();
  await page.locator("#pet-horizon").click();
  await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(1);
  await expect.poll(async () => (await state(page)).activity).toBe("idle");
  await page.locator("#pet-reduce").uncheck();
  await page.locator("#anim-toggle").uncheck();
  await expect.poll(async () => (await state(page)).mode).toBe("static-quiet");
  const resting = await state(page);
  await page.locator("#anim-toggle").check();
  await expect.poll(async () => (await state(page)).mode).toBe("normal");
  const resumed = await state(page);
  expect(resumed.op).toBe(1); expect(resumed.food).toHaveLength(0);
  expect(Math.abs(resumed.x - resting.x)).toBeLessThan(8);
  expect(Math.abs(resumed.y - resting.y)).toBeLessThan(8);
});

test("grass has no mouse-selection frame and keeps a keyboard focus indicator", async ({ page }) => {
  await openPet(page);
  await grass(page).click();
  const outline = () => grass(page).evaluate((node) => getComputedStyle(node).outlineStyle);
  expect(await outline()).toBe("none");
  const box = await grass(page).boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 25, box.y + box.height / 2 - 25, { steps: 3 });
  expect(await outline()).toBe("none"); await page.mouse.up();
  await grass(page).focus(); await page.keyboard.press("Tab"); await page.keyboard.press("Shift+Tab");
  await expect(grass(page)).toBeFocused(); expect(await outline()).toBe("dashed");
});

test.describe("touch input", () => {
  test.use({ hasTouch: true });
  test("real touch capture ignores a second finger, cancels cleanly, then accepts tap selection", async ({ page, context }) => {
    await openPet(page);
    const node = grass(page), id = await node.getAttribute("data-food-id"), from = await node.boundingBox();
    const session = await context.newCDPSession(page);
    const finger = { x: from.x + from.width / 2, y: from.y + from.height / 2, id: 1 };
    await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [finger] });
    expect((await state(page)).input).toBe("pressed");
    await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [finger, { x: 500, y: 400, id: 2 }] });
    expect((await state(page)).input).toBe("pressed");
    await session.send("Input.dispatchTouchEvent", { type: "touchCancel", touchPoints: [] });
    expect((await state(page)).input).toBe("none");
    await expect(node).toHaveAttribute("data-food-id", id);
    expect((await state(page)).bond.mealsAccepted).toBe(0);
    await session.detach();
    await node.tap(); expect((await state(page)).input).toBe("selected");
    await touch(page).tap();
    await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(1);
  });
});

test("animated first petting produces three pixel hearts and keeps the original sprite footprint", async ({ page }) => {
  await openPet(page, { meals: 6, reduced: false });
  await touch(page).waitFor({ state: "visible" }); await touch(page).focus(); await page.keyboard.press("Enter");
  await expect.poll(async () => (await state(page)).bond.firstTouch).toBe(true);
  await expect(page.locator(".pet-heart")).toHaveCount(3);
  const size = await page.locator("#pet-layer i[data-k]").evaluate((pixel) => ({ width: pixel.parentElement.style.width, height: pixel.parentElement.style.height }));
  expect(size).toEqual({ width: "24px", height: "14px" });
});

// The body has to be painted: the pose, the state and the bond can all be
// right while the layer is an empty box. The paint is one `box-shadow` list of
// 1 px squares (`ui/pet.js:120`), so an unpainted sprite is a `none` and a
// stray single shadow is not the art.
test("the sprite paints its pixel frame as a bounded shadow list", async ({ page }) => {
  await openPet(page);
  const paint = () => page.locator("#pet-layer i[data-k]").evaluate((pixel) => {
    const painted = getComputedStyle(pixel).boxShadow;
    return { painted, stops: painted.split(",").length };
  });
  // The first paint can trail the mount in the animated build, so the sample
  // is polled instead of read once.
  await expect.poll(async () => (await paint()).stops).toBeGreaterThan(100);
  const { painted, stops } = await paint();
  expect(painted).not.toBe("none");
  // The bound is the serialized DOM value, where every hex colour becomes
  // `rgb(r, g, b)`: the idle frame is 3304 characters in the page source and
  // 5634 here. A list of a different art or a runaway stop count still fails.
  expect(painted.length).toBeLessThan(8000);
  expect(painted).toContain("rgb(");
});

// `ui/pet.js:459` refuses a second meal inside FEED_COOLDOWN (30 s) and keeps
// the tuft. The stamp travels in the record (`lastMealAt`, ui/pet.js:299), so
// the cooldown survives a reload rather than starting over with the hook.
test("a meal inside the cooldown keeps the tuft and says the pet is full", async ({ page }) => {
  await openPet(page, { bond: { schemaVersion: 1, mealsAccepted: 0, firstTouch: false, milestones: {}, lastMealAt: Date.now() } });
  const id = await grass(page).getAttribute("data-food-id");
  // The keys run the same offer as a drop, without the 40 px rule of a drag.
  await grass(page).focus(); await page.keyboard.press("Enter");
  await touch(page).focus(); await page.keyboard.press("Enter");
  await expect.poll(async () => (await state(page)).notice).toBe("pet.full");
  const after = await state(page);
  expect(after.bond.mealsAccepted).toBe(0);
  expect(after.bond.firstTouch).toBe(false);
  expect(after.food).toHaveLength(1);
  expect(after.food[0].reserved).toBe(false);
  await expect(grass(page)).toHaveAttribute("data-food-id", id);
});

// `ui/pet.js:467,509` writes the two milestones of a meal and a touch into the
// bond. They have to land in `petBond_v1`, not only in the hook's own copy of
// the record. The invitation is its own case below (`:227`), because it needs
// an away pet.
test("a meal and the first touch record their milestones", async ({ page }) => {
  const stored = () => page.evaluate(() => JSON.parse(AppStorage.getItem("petBond_v1")));
  await openPet(page, { meals: 5 });
  await grass(page).focus(); await page.keyboard.press("Enter");
  await page.keyboard.press("Tab"); await page.keyboard.press("Enter");
  await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(6);
  await expect.poll(async () => (await stored()).milestones.firstMeal).toBe(true);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await state(page)).bond.firstTouch).toBe(true);
  await expect.poll(async () => (await stored()).milestones.firstTouch).toBe(true);
  expect((await stored()).milestones).toEqual({ firstMeal: true, firstTouch: true });
});

// The pet is away: grass offered then invites it back (`pet.invite`,
// ui/pet.js:719) and the invitation is a milestone of its own. The presence
// flag is the shell's own channel (`window.__companionPetPresence`), which the
// desk presence clock sets; the sample drives it instead of waiting out the
// 45 s stay.
test("grass offered while the pet is away invites it and records the invitation", async ({ page }) => {
  await openPet(page);
  await page.evaluate(() => { window.__companionPetPresence = "off"; window.__companionPetPresenceChanged?.(); });
  await expect.poll(async () => (await state(page)).phase).toBe("off");
  await grass(page).click();
  await expect.poll(async () => (await state(page)).notice).toBe("pet.invite");
  const stored = () => page.evaluate(() => JSON.parse(AppStorage.getItem("petBond_v1")));
  await expect.poll(async () => (await stored()).milestones.invitation).toBe(true);
  expect((await state(page)).bond.mealsAccepted).toBe(0);
  expect((await state(page)).food).toHaveLength(1);
});

// A touch before six meals is the shy reaction of `ui/pet.js:504`, not a
// silent no-op: the notice names it and the bond stays as it was.
test("a touch before six meals says the pet is shy", async ({ page }) => {
  await openPet(page);
  await touch(page).click();
  await expect.poll(async () => (await state(page)).notice).toBe("pet.shy");
  const after = await state(page);
  expect(after.bond.mealsAccepted).toBe(0);
  expect(after.bond.firstTouch).toBe(false);
  await expect(page.locator(".pet-heart")).toHaveCount(0);
});
