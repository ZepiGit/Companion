// The pet's life on the page, driven against the Dioxus web build: the idle
// loop paints the pose keys and its two facings, a control that newly covers
// the pose sends the pet off, the pointer path finishes one drop and survives
// a layout rebuild, and a degraded store reports itself and writes nothing
// durable. The cases restore `pet-curiosity.test.mjs:75-99,139`,
// `pet-bond.test.mjs:129,183,209,276,305,315`.
import { expect, test } from "../live-suite.fixture.js";

const settings = { on: true, e5: true, e1: false, e6: false, horizon: false, reduce: "off" };
const bond = (meals) =>
  JSON.stringify({ schemaVersion: 1, mealsAccepted: meals, firstTouch: false, milestones: {} });

const state = (page) => page.evaluate(() => window.LoLPet.state());
const grass = (page) => page.locator("[data-pet-grass]:visible").first();
const touch = (page) => page.locator("#pet-touch");
const pixel = (page) => page.locator("#pet-layer i[data-k]");

async function openPet(page, seed = "") {
  await page.setViewportSize({ width: 1080, height: 720 });
  if (seed) {
    await page.route("**/pet.js", async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, body: `${seed}\n${await response.text()}` });
    });
  }
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await page.waitForFunction(() => !document.getElementById("pet-touch").hidden);
  await expect(pixel(page)).toHaveCount(1);
}

// The page's own draw decides the roam stretch and the gesture; pinning it
// makes the sample compare a sequence instead of a coincidence.
const pinDraw = (page) => page.evaluate(() => { Math.random = () => 0; });

test("the idle loop paints its keys with one frame each and both facings", async ({ page }) => {
  await openPet(page);
  await pinDraw(page);
  // The route opens with the one-second hold, walks a stretch of at most 25
  // cells and stands, holding the idle drawing for a second and playing a
  // gesture. Two stands show both gestures because the draw never repeats the
  // previous one.
  const samples = await page.evaluate(async () => {
    const node = document.querySelector("#pet-layer i[data-k]");
    const sprite = document.getElementById("pet-sprite");
    const out = [];
    const stop = performance.now() + 12000;
    while (performance.now() < stop) {
      out.push([node.dataset.k, node.style.boxShadow, sprite.style.transform.includes("scaleX(-1)")]);
      await new Promise((resolve) => setTimeout(resolve, 40));
    }
    return out;
  });
  const keys = [...new Set(samples.map(([key]) => key))];
  expect(keys).toContain("idle0");
  expect(keys).toContain("idle1");
  expect(keys.some((key) => key.startsWith("walk"))).toBe(true);
  expect(keys).toContain("curious");
  expect(keys.some((key) => key === "wave0" || key === "wave1" || key === "inspect")).toBe(true);

  // One key, one drawing: the sprite carries the pose's own shadow list, and a
  // repeated key never repaints a different art. The page's pose table gives
  // three keys one drawing — `walk1`, `walk3` and `idle1` are the same stand
  // stride at the same offset (`ui/pet.js:100`) — and `wave1` is the `inspect`
  // frame, so the count is one per drawing, not one per key.
  const art = new Map();
  for (const [key, shadow] of samples) {
    if (art.has(key)) expect(art.get(key)).toBe(shadow);
    else art.set(key, shadow);
  }
  for (const [, shadow] of art) expect(shadow.length).toBeGreaterThan(1000);
  const shared = [["idle1", "walk1"], ["walk1", "walk3"], ["inspect", "wave1"]];
  let drawings = art.size;
  for (const [one, other] of shared) {
    if (!art.has(one) || !art.has(other)) continue;
    expect(art.get(one)).toBe(art.get(other));
    drawings -= 1;
  }
  expect(new Set([...art.values()]).size).toBe(drawings);

  // The gestures turn the sprite: the look of `greet` faces left, then right.
  expect(samples.some(([, , mirrored]) => mirrored)).toBe(true);
  expect(samples.some(([, , mirrored]) => !mirrored)).toBe(true);
});

test("a control that newly covers the pose sends the pet off and back", async ({ page }) => {
  await openPet(page);
  await expect.poll(async () => (await state(page)).phase).toBe("in");
  const before = await state(page);
  expect(before.op).toBe(1);

  // A control over the pet's own footprint, and the pass a resize asks for.
  await page.evaluate(({ x, y }) => {
    const cover = document.createElement("button");
    cover.id = "pet-cover-sample";
    cover.textContent = "cover";
    cover.style.cssText = `position:fixed;left:${x - 60}px;top:${y - 60}px;width:120px;height:120px;z-index:70`;
    document.body.appendChild(cover);
    window.dispatchEvent(new Event("resize"));
  }, before);

  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("off");
  const covered = await state(page);
  expect(covered.op).toBe(0);
  expect(covered.notice).toBeNull();
  await expect(touch(page)).toBeHidden();
  await expect(page.locator("#pet-sprite")).toBeHidden();

  // Without the control the same place is free again, and the pet returns.
  await page.evaluate(() => {
    document.getElementById("pet-cover-sample").remove();
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("in");
  expect((await state(page)).op).toBe(1);
  await expect(page.locator("#pet-sprite")).toBeVisible();
});

test("a lost capture cancels the held drag, and a finished drop counts once", async ({ page }) => {
  await openPet(page, `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});`);

  // Held: the lost capture of this pointer is a cancel (ui/pet.js:583).
  const from = await grass(page).boundingBox();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + 40, from.y - 40, { steps: 4 });
  expect((await state(page)).input).toBe("dragging");
  await page.evaluate(() => {
    const node = document.getElementById("pet-grass");
    node.dispatchEvent(new PointerEvent("lostpointercapture", { pointerId: 1, bubbles: true }));
  });
  expect((await state(page)).input).toBe("none");
  await page.mouse.up();
  expect((await state(page)).bond.mealsAccepted).toBe(0);

  // Finished: the meal eats this tuft, so the target leaves the page; the
  // node stays and the same events behind the drop are no second meal.
  const again = await grass(page).boundingBox();
  const to = await touch(page).boundingBox();
  await page.mouse.move(again.x + again.width / 2, again.y + again.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 6 });
  await page.mouse.up();
  await page.evaluate(() => {
    const node = document.getElementById("pet-grass");
    node.dispatchEvent(new PointerEvent("lostpointercapture", { pointerId: 1, bubbles: true }));
    node.dispatchEvent(new PointerEvent("pointerup", { pointerId: 1, bubbles: true }));
    node.click();
    document.getElementById("pet-touch").click();
  });
  await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(1);
  await expect.poll(async () => (await state(page)).activity).toBe("idle");
  expect((await state(page)).bond.mealsAccepted).toBe(1);
});

test("a rebuild between down and up keeps the capture and the selection", async ({ page }) => {
  await openPet(page, `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});`);
  const from = await tuftPoint(page);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y - 60, { steps: 4 });

  // The layout moves under the held pointer: the pass re-measures and poses
  // the pet elsewhere, and the drop still lands on its new target.
  await page.evaluate(() => window.dispatchEvent(new Event("resize")));
  await expect.poll(async () => (await state(page)).input).toBe("dragging");
  await page.waitForTimeout(600);
  expect((await state(page)).input).toBe("dragging");
  const to = await touch(page).boundingBox();
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 6 });
  await page.mouse.up();
  await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(1);
});

test("a memory store keeps the session, says so and writes nothing durable", async ({ page }) => {
  // `AppStorage.isDegraded` (ui/storage.js:30): the shell fills a missing
  // global only, so this store stays the page's own memory map.
  await page.addInitScript(() => {
    const values = new Map();
    window.AppStorage = {
      isDegraded: true,
      getItem: (key) => (values.has(key) ? values.get(key) : null),
      setItem: (key, value) => { values.set(key, String(value)); },
      removeItem: (key) => { values.delete(key); },
      flush: async () => {},
    };
  });
  await openPet(page, `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});`);

  await expect.poll(async () => (await state(page)).storage).toBe("memory");
  expect((await state(page)).writable).toBe(true);
  expect((await state(page)).notice).toBe("pet.memoryOnly");
  await expect(page.locator("#pet-notice")).toBeVisible();
  const hint = await page.locator("#pet-notice").textContent();
  expect(hint.trim().length).toBeGreaterThan(0);

  // The meal counts in this session, and the shell's own store never sees it.
  await grass(page).click();
  await touch(page).click();
  await expect.poll(async () => (await state(page)).bond.mealsAccepted).toBe(1);
  await expect.poll(async () => (await state(page)).activity).toBe("idle");
  expect((await state(page)).storage).toBe("memory");
  expect((await state(page)).notice).toBe("pet.memoryOnly");
  const persistent = await page.evaluate(() =>
    window.__companionStore && Object.prototype.hasOwnProperty.call(window.__companionStore, "petBond_v1")
  );
  expect(persistent).toBe(false);
  expect(await page.evaluate(() => JSON.parse(AppStorage.getItem("petBond_v1")).mealsAccepted)).toBe(1);
  expect(await page.evaluate(() => AppStorage.isDegraded)).toBe(true);
});

// A static drawing is the page's own rule: `tick` of ui/pet.js:698-701 leaves
// the frame loop unless the mode is `normal`. The shell reads the same three
// inputs, so a reduced-motion system, an explicit `reduce` and the `no-anim`
// class each keep the sprite's key and place for as long as they hold, while
// the machine beside it still feeds.
const staticDrawings = [
  { name: "system reduced motion", media: "reduce", stored: { reduce: "auto" } },
  { name: "an explicit reduce", media: "no-preference", stored: { reduce: "on" } },
  { name: "the no-anim class", media: "no-preference", stored: { reduce: "off" }, noAnim: true },
];

test("a static drawing holds the sprite still and still takes a meal", async ({ page }) => {
  for (const drawing of staticDrawings) {
    await page.unroute("**/pet.js");
    await page.emulateMedia({ reducedMotion: drawing.media });
    await openPet(
      page,
      `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify({ ...settings, ...drawing.stored }))});`
    );
    if (drawing.noAnim) await page.evaluate(() => document.documentElement.classList.add("no-anim"));
    await expect.poll(async () => (await state(page)).mode).not.toBe("normal");
    // The first pass poses the sprite; from there the two seconds watch the
    // key and the transform the walk used to change every 120 ms.
    await expect.poll(async () => (await state(page)).passes).toBeGreaterThan(0);
    await page.waitForTimeout(400);
    const frames = await page.evaluate(async () => {
      const node = document.querySelector("#pet-layer i[data-k]");
      const sprite = document.getElementById("pet-sprite");
      const seen = new Set();
      const stop = performance.now() + 2000;
      while (performance.now() < stop) {
        seen.add(`${node.dataset.k}|${sprite.style.transform}`);
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
      return [...seen];
    });
    expect(frames, drawing.name).toHaveLength(1);
    // The machine never stopped: the keys of the same static page count a meal.
    await grass(page).focus();
    await page.keyboard.press("Enter");
    expect((await state(page)).input, drawing.name).toBe("selected");
    await touch(page).focus();
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await state(page)).bond.mealsAccepted, { timeout: 5000 }).toBe(1);
  }
});

// The tuft can hang over the viewport's bottom edge; a pointer has to stay
// inside the page to hit it, so the point is the centre clamped to the page.
async function tuftPoint(page) {
  const box = await grass(page).boundingBox();
  const size = page.viewportSize();
  return {
    x: Math.min(box.x + box.width / 2, size.width - 4),
    y: Math.min(box.y + box.height / 2, size.height - 4),
  };
}

// A control over the pose, and the pass a resize asks for.
async function coverPose(page) {
  return page.evaluate(() => {
    const spot = window.LoLPet.state();
    const cover = document.createElement("button");
    cover.id = "pet-cover-sample";
    cover.textContent = "cover";
    cover.style.cssText = `position:fixed;left:${spot.x - 60}px;top:${spot.y - 60}px;width:120px;height:120px;z-index:70`;
    document.body.appendChild(cover);
    window.dispatchEvent(new Event("resize"));
  });
}

// A cover takes the input with it (`ui/pet.js:614`, `cancelInteraction`): a
// selected tuft is returned, a held pointer is released, and neither counts a
// meal behind the control that hides the pet.
test("a cover during a selection returns the tuft and ends the input", async ({ page }) => {
  await openPet(page);
  await expect.poll(async () => (await state(page)).phase).toBe("in");
  // The keyboard door of the tuft: a selection, no pointer.
  await grass(page).focus();
  await page.keyboard.press("Enter");
  expect((await state(page)).input).toBe("selected");
  expect((await state(page)).food[0].reserved).toBe(true);
  await coverPose(page);
  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("off");
  const covered = await state(page);
  expect(covered.input).toBe("none");
  expect(covered.food[0].reserved).toBe(false);
  expect(covered.bond.mealsAccepted).toBe(0);
  await expect(touch(page)).toBeHidden();

  // The pointer door: a held drag that the same cover ends.
  await page.evaluate(() => {
    document.getElementById("pet-cover-sample").remove();
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("in");
  const from = await tuftPoint(page);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y - 60, { steps: 4 });
  expect((await state(page)).input).toBe("dragging");
  await coverPose(page);
  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("off");
  const held = await state(page);
  expect(held.input).toBe("none");
  expect(held.food[0].reserved).toBe(false);
  await page.mouse.up();
  expect((await state(page)).bond.mealsAccepted).toBe(0);
  expect((await state(page)).food[0].reserved).toBe(false);
});

// A trap drops the place, so the next pass skips the standing check. With no
// free pocket left, the old pose has to stay covered instead of returning: the
// coverage is lifted only after a pass installed a new pose.
test("a second pass under the cover installs no stale pose", async ({ page }) => {
  await openPet(page);
  await expect.poll(async () => (await state(page)).phase).toBe("in");
  // A control over the whole field: no free pocket anywhere, so the trap has
  // nothing to escape to.
  await page.evaluate(() => {
    const cover = document.createElement("button");
    cover.id = "pet-cover-full";
    cover.textContent = "cover";
    cover.style.cssText = "position:fixed;inset:0;z-index:70";
    document.body.appendChild(cover);
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("off");
  await expect(page.locator("#pet-sprite")).toBeHidden();
  const trapped = await state(page);
  expect(trapped.op).toBe(0);
  // The second and third measurement under the same cover: the stale pose of
  // the covered cell must not come back.
  for (let pass = 0; pass < 2; pass += 1) {
    const before = (await state(page)).passes;
    await page.evaluate(() => window.dispatchEvent(new Event("resize")));
    await expect.poll(() => page.evaluate(() => window.LoLPet.state().passes), { timeout: 10000 }).toBeGreaterThan(before);
    await page.waitForTimeout(400);
    const again = await state(page);
    expect(again.phase).toBe("off");
    expect(again.op).toBe(0);
    await expect(page.locator("#pet-sprite")).toBeHidden();
  }
  // A free cell again: the pass installs the new pose and lifts the cover.
  await page.evaluate(() => {
    document.getElementById("pet-cover-full").remove();
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(async () => (await state(page)).phase, { timeout: 10000 }).toBe("in");
  await expect(page.locator("#pet-sprite")).toBeVisible();
});

// An offered tuft is the invitation of ui/pet.js:719: the machine asks the
// shell's presence clock for the entry and keeps the tuft, so the offer that
// brought the pet back is the meal it eats. The stay of ui/pet.js:35 runs out
// on the shell's own clock, so this case waits it out instead of setting the
// presence flag; the reduction is on, because the entry has to work while the
// drawing stands still.
test("an offered tuft brings the away pet back and the held drop counts", async ({ page }) => {
  test.setTimeout(180_000);
  await openPet(
    page,
    `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify({ ...settings, reduce: "on" }))});`
  );
  await expect.poll(async () => (await state(page)).phase).toBe("in");
  await expect.poll(async () => (await state(page)).mode).toBe("static");
  await expect.poll(async () => (await state(page)).phase, { timeout: 90_000 }).toBe("off");
  const away = await state(page);
  expect(away.op).toBe(0);
  await expect(page.locator("#pet-sprite")).toBeHidden();

  // Held pointer on the tuft: the offer reserves it and asks the entry of the
  // shell's presence clock, which re-measures the page on the way in.
  const passes = (await state(page)).passes;
  const from = await tuftPoint(page);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  expect((await state(page)).food[0].reserved).toBe(true);
  await expect.poll(async () => (await state(page)).phase, { timeout: 20000 }).toBe("in");
  // The arrival poses the sprite in a fresh pass, and the capture survives it.
  await expect.poll(
    () => page.evaluate(() => window.LoLPet.state().passes),
    { timeout: 20000 }
  ).toBeGreaterThan(passes);
  await expect(touch(page)).toBeVisible();
  expect((await state(page)).input).not.toBe("none");
  // The touch target can hang over the bottom edge as well.
  const to = await page.locator("#pet-touch").boundingBox();
  const size = page.viewportSize();
  await page.mouse.move(
    Math.min(to.x + to.width / 2, size.width - 4),
    Math.min(to.y + to.height / 2, size.height - 4),
    { steps: 6 }
  );
  await page.mouse.up();
  await expect.poll(async () => (await state(page)).bond.mealsAccepted, { timeout: 10000 }).toBe(1);
  await expect.poll(async () => (await state(page)).activity).toBe("idle");
});
