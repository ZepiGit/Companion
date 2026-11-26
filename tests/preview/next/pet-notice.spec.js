// The notices and milestones of the Dioxus build. These cases read
// `state().notice`, the presence channel `window.__companionPetPresence` and
// the milestone shape of `petBond_v1`; the legacy page (`ui/pet.js`) has no
// counterpart, because its solid pet never refuses a meal, never reports a
// phase and never wrote those milestones in one run. The route rewrite seeds
// the store before the hook reads it, exactly like `pet-bond.spec.js` does.
import { expect, test } from "../live-suite.fixture.js";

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
