// The bond store seam of the Dioxus build, driven against the real `save()` of
// the page hook (`window.LoLPet`). A record of a newer app is never rewritten,
// and a write the queue rolled back does not count a meal. The Dioxus build
// starts the hook from `/ui/pet.js`; the route rewrite seeds the store before
// the hook reads it, exactly like `pet-bond.spec.js` does.
import { expect, test } from "../live-suite.fixture.js";

const settings = { on: true, e5: true, e1: false, e6: false, horizon: false, reduce: "on" };
const seed = `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});`;
const state = (page) => page.evaluate(() => window.LoLPet.state());
const stored = (page) => page.evaluate(() => AppStorage.getItem("petBond_v1"));

async function openPet(page, body) {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.route("**/pet.js", async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: `${body}\n${await response.text()}` });
  });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await page.waitForFunction(() => !document.getElementById("pet-touch").hidden);
  await expect(page.locator("[data-pet-grass]:visible").first()).toBeVisible();
}

test("a bond of a newer app survives the drag and the offer byte for byte", async ({ page }) => {
  const foreign = '{"schemaVersion":99,"mealsAccepted":77}';
  await openPet(
    page,
    `${seed}AppStorage.setItem('petBond_v1', ${JSON.stringify(foreign)});`
  );
  expect(await stored(page)).toBe(foreign);
  const view = await state(page);
  expect(view.writable).toBe(false);
  expect(view.notice).toBe("pet.invalidBond");
  expect(view.bond.mealsAccepted).toBe(0);

  const from = await page.locator("[data-pet-grass]:visible").first().boundingBox();
  const to = await page.locator("#pet-touch").boundingBox();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 });
  await page.mouse.up();
  await page.locator("#pet-touch").focus();
  await page.keyboard.press("Enter");
  await page.evaluate(() => window.LoLPet.offer());

  expect(await stored(page)).toBe(foreign);
  expect((await state(page)).bond.mealsAccepted).toBe(0);
  expect((await state(page)).writable).toBe(false);
});

// The machine's write and its flush travel on the shell's one channel. To make
// the store refuse it, the queued backend write is failed the way a rolled-back
// queue fails: `storage_set` rejects. Replacing `AppStorage` would prove
// nothing any more, because the machine no longer writes through its mirror.
async function refuseWrites(page) {
  await page.evaluate(() => {
    const core = window.__TAURI__.core;
    const original = core.invoke.bind(core);
    core.invoke = async (command, args) => {
      if (command === "storage_set" && args?.key === "petBond_v1") throw new Error("refused");
      return original(command, args);
    };
  });
}

// The refused queued write is the store's own report and the only runtime
// error these cases expect (`state.rs` logs a failed `storage_set` once).
const REFUSED = { type: "console.error", message: "storage write storage_set failed: refused" };

test("a store that rolls the write back keeps the meal out and returns the grass", async ({ page, runtimeFailures }) => {
  const bond = '{"schemaVersion":1,"mealsAccepted":5,"firstTouch":false,"milestones":{}}';
  // The real store seeds the page first; the wrapper then fails the bond's
  // queued write, the way a rolled-back queue does.
  await openPet(page, `${seed}AppStorage.setItem('petBond_v1', ${JSON.stringify(bond)});`);
  expect((await state(page)).bond.mealsAccepted).toBe(5);
  await refuseWrites(page);

  const food = await page.locator("[data-pet-grass]:visible").first().getAttribute("data-food-id");
  await runtimeFailures.expect(REFUSED, async () => {
    await page.locator("[data-pet-grass]:visible").first().click();
    await page.locator("#pet-touch").click();
    await expect.poll(async () => (await state(page)).activity).toBe("idle");
  });

  const after = await state(page);
  expect(after.bond.mealsAccepted).toBe(5);
  expect(after.bond.firstTouch).toBe(false);
  expect(after.food).toHaveLength(1);
  await expect(page.locator("[data-pet-grass]:visible").first()).toHaveAttribute("data-food-id", food);
  await expect.poll(() => stored(page)).toBe(bond);
});

// A refused write returns only the tuft that was bitten (ui/pet.js:474-476).
// Rebuilding `food` as one fresh tuft would drop a regrown second one and
// hand the returned tuft a new id, so the next drop would address another
// tuft than the one the page shows.
test("a refused write returns the bitten tuft and keeps the second one", async ({ page, runtimeFailures }) => {
  const bond = '{"schemaVersion":1,"mealsAccepted":5,"firstTouch":false,"milestones":{}}';
  await openPet(page, `${seed}AppStorage.setItem('petBond_v1', ${JSON.stringify(bond)});`);
  await refuseWrites(page);
  // The machine's own one-second tick grows the second tuft; its window is
  // 45-75 s, so the sample calls the tick instead of waiting it out.
  await page.evaluate(() => { for (let i = 0; i < 120; i += 1) window.LoLPet.regrow(); });
  const ids = (await state(page)).food.map((item) => item.id);
  expect(ids).toHaveLength(2);

  await runtimeFailures.expect(REFUSED, async () => {
    await page.locator("[data-pet-grass]:visible").first().click();
    await page.locator("#pet-touch").click();
    await expect.poll(async () => (await state(page)).activity).toBe("idle");
  });

  const after = await state(page);
  expect(after.bond.mealsAccepted).toBe(5);
  expect(after.food.map((item) => item.id)).toEqual(ids);
  expect(after.food.map((item) => item.slot)).toEqual([0, 1]);
  await expect(page.locator("[data-pet-grass]:visible").first()).toHaveAttribute("data-food-id", ids[0]);
  await expect.poll(() => stored(page)).toBe(bond);
});
