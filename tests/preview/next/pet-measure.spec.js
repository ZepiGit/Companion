// The measure pass answers over the eval channel. A pass whose answer the
// shell cannot read closes the channel; the shell then asked for the next
// pass over `resize` with no bound, so the page never went idle on a tall
// viewport. `state().passes` counts the passes that started. The URL opt-out
// and the mount/release pair live here too: both decide whether a pass, a
// clock or a listener exists at all.
import { expect, test } from "../live-suite.fixture.js";

test("a measure pass the shell cannot read stops after the capped retries", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect.poll(async () => page.evaluate(() => window.LoLPet.state().passes)).toBeGreaterThan(0);
  // A page whose text rectangles the JSON bridge rejects: every pass answers,
  // the shell cannot read the answer (a BigInt beyond u64), and the channel
  // closes exactly like a broken measure. The counter is the pass the shell
  // started, not the answer it got, so it moves even without a grid update.
  const before = await page.evaluate(() => {
    Range.prototype.getClientRects = function () {
      return [{ x: 0, y: 0, width: 2n ** 64n, height: 1 }];
    };
    return window.LoLPet.state().passes;
  });
  await page.evaluate(() => window.dispatchEvent(new Event("resize")));
  // The bound is not a schedule: one extra queued request re-arms the three
  // retries and a pass may be counted eight times. Only the floor matters,
  // and that the chain ends instead of re-arming itself forever.
  await page.waitForTimeout(7000);
  const settled = (await page.evaluate(() => window.LoLPet.state().passes)) - before;
  expect(settled).toBeGreaterThanOrEqual(2);
  // The chain is done: no retry schedules itself after the cap.
  await page.waitForTimeout(1500);
  expect((await page.evaluate(() => window.LoLPet.state().passes)) - before).toBe(settled);
});

test("?pet=off renders no pet, starts no pass and mounts no hook", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pet=off");
  await page.waitForFunction(() => !document.getElementById("app-loading-screen"));
  // The opt-out renders nothing: no layer, no root, no page machine and no
  // clock, so the page carries neither a pet hook nor a pet interval.
  await expect(page.locator("#pet-root")).toHaveCount(0);
  expect(await page.evaluate(() => window.LoLPet ?? null)).toBeNull();
  expect(await page.evaluate(() => window.__companionPetHook ?? null)).toBeNull();
  expect(await page.evaluate(() => window.__companionPetShell ?? null)).toBeNull();
  // A resize asks for a pass; a pet that does not exist starts none.
  await page.evaluate(() => window.dispatchEvent(new Event("resize")));
  await page.waitForTimeout(1500);
  expect(await page.evaluate(() => window.__companionPetPasses ?? 0)).toBe(0);
});

test("a wheel over the pet's targets scrolls the page under them", async ({ page }) => {
  // The targets sit on the fixed layer above the app: the wheel they receive
  // must reach the scrollable content under the point, like a wheel over the
  // page itself — otherwise the page under the cursor goes dead.
  await page.setViewportSize({ width: 1568, height: 1029 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".match-row").first()).toBeVisible();
  await expect.poll(async () => page.evaluate(() => window.LoLPet.state().passes)).toBeGreaterThan(0);
  const scrollable = await page.evaluate(
    () => document.getElementById("main").scrollHeight - document.getElementById("main").clientHeight,
  );
  expect(scrollable).toBeGreaterThan(100);
  const wheelAt = async (point) => {
    await page.evaluate(() => { document.getElementById("main").scrollTop = 0; });
    await page.mouse.move(point.x, point.y);
    await page.mouse.wheel(0, 320);
    await page.waitForTimeout(120);
    return page.evaluate(() => document.getElementById("main").scrollTop);
  };
  const away = { x: 1200, y: 500 };
  expect(await wheelAt(away)).toBeGreaterThan(0);
  for (const locator of ["[data-pet-grass]:visible", "#pet-touch"]) {
    const box = await page.locator(locator).first().boundingBox();
    if (!box) continue;
    const scrolled = await wheelAt({ x: box.x + box.width / 2, y: box.y + box.height / 2 });
    expect(scrolled, `${locator} lets the page under it scroll`).toBeGreaterThan(0);
  }
});

test("one mount owns one interval and one listener set", async ({ page }) => {
  // Every page interval is counted from the outside too: a released machine
  // leaves none of its own behind, which its own counter could not show.
  await page.addInitScript(() => {
    const live = new Set();
    const start = window.setInterval;
    const stop = window.clearInterval;
    window.setInterval = (...args) => {
      const id = start(...args);
      live.add(id);
      return id;
    };
    window.clearInterval = (id) => {
      live.delete(id);
      return stop(id);
    };
    window.__liveIntervals = () => live.size;
  });
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  const first = await page.evaluate(() => window.LoLPet.state());
  expect(first.intervals).toBe(1);
  expect(first.listeners).toBeGreaterThan(0);
  // The appearance switch drops the page machine and mounts the next one: the
  // same release/mount pair the component runs when it is unmounted. Both
  // samples are taken on the same tab, so no other surface starts a timer
  // between them.
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  const before = await page.evaluate(() => window.__liveIntervals());
  await page.locator("#pet-on").uncheck();
  await expect.poll(() => page.evaluate(() => Boolean(window.LoLPet))).toBe(false);
  expect(await page.evaluate(() => Boolean(window.__companionPetHook))).toBe(false);
  await expect.poll(() => page.evaluate(() => window.__liveIntervals())).toBe(before - 1);
  await page.locator("#pet-on").check();
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("pet-touch").hidden);
  const again = await page.evaluate(() => window.LoLPet.state());
  expect(again.intervals).toBe(1);
  expect(again.listeners).toBe(first.listeners);
  expect(await page.evaluate(() => window.__liveIntervals())).toBe(before);
});

// A running match has to reach the page machine. `ui/main.js:5816` calls
// `window.LoLPet.setMatchActive` on every live snapshot; the shell hands the
// same flag over from `state.in_game()`. Without it a switch of the settings
// card runs the machine's `applyMode()` with an unknown match and unhides
// `#pet-root` above the game.
test("a running match stays off across a settings switch", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=ingame-jinx&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect.poll(() => page.evaluate(() => window.__companionMatch)).toBe(true);
  await expect(page.locator("#pet-root")).toBeHidden();
  const during = await page.evaluate(() => window.LoLPet.state());
  expect(during.op).toBe(0);
  expect(during.mode).toBe("off");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  await page.locator("#pet-e1").click();
  await expect(page.locator("#pet-root")).toBeHidden();
  const after = await page.evaluate(() => window.LoLPet.state());
  expect(after.op).toBe(0);
  expect(after.mode).toBe("off");
  // The end of the match releases the pet: the flag is the whole state, not a
  // latch, so the stored mode is back once the match is gone.
  await page.evaluate(() => window.LoLPet.setMatchActive(false));
  await expect.poll(() => page.evaluate(() => window.LoLPet.state().mode)).not.toBe("off");
});

// dioxus-web appends its `dioxus.close()` after the script body, so a throw
// skipped it: the answer never arrived, `measuring` stayed set and every later
// resize was swallowed. The body is guarded and answers an empty list, so one
// throw is one answered pass and the next request measures again.
test("a throwing measure answers and leaves the next pass possible", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect.poll(async () => page.evaluate(() => window.LoLPet.state().passes)).toBeGreaterThan(0);
  const before = await page.evaluate(() => {
    Range.prototype.getClientRects = function () {
      throw new Error("no layout");
    };
    return window.LoLPet.state().passes;
  });
  await page.evaluate(() => window.dispatchEvent(new Event("resize")));
  await expect.poll(async () => page.evaluate(() => window.LoLPet.state().passes)).toBeGreaterThan(before);
  const thrown = await page.evaluate(() => window.LoLPet.state().passes);
  // The receiver was released, so a second request starts another pass. A
  // hanging pass would leave this count unchanged.
  await page.evaluate(() => window.dispatchEvent(new Event("resize")));
  await expect.poll(async () => page.evaluate(() => window.LoLPet.state().passes)).toBeGreaterThan(thrown);
});

// A running match a preview can end: the shell derives `in_game()` from the
// `live` event (`state.rs`, `LivePayload`), so the marker `{"inGame": false}`
// releases it and a full snapshot starts it. The snapshot is the scenario's own
// `ingame-jinx` payload: the contract (`ActiveLiveSnapshot`) needs every field
// the backend emits, and a hand-made one is dropped unparsed.
const matchPayload = (page) => page.evaluate(() => {
  const entries = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-jinx"];
  return entries.find(([event]) => event === "live")[1];
});

// The pose used to change only inside a measure pass, so the Scuttler stood
// still between passes and the Ziel ("läuft über die Oberfläche") held only on
// a resize. The shell now steps the measured path every 120 ms
// (`ui/pet.js:745`) and writes `data-k`, `box-shadow` and `transform` only
// when the frame changed.
test("the scuttler walks its measured path and stands still while a match runs", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect(page.locator("#pet-touch")).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.LoLPet.state().passes)).toBeGreaterThan(0);
  // One sample per ~100 ms: the stride key and the sprite's place. A repeated
  // value is a frame the shell did not write.
  const sample = (rounds) => page.evaluate(async (count) => {
    const seen = new Set();
    for (let i = 0; i < count; i += 1) {
      const key = document.querySelector("#pet-sprite i[data-k]").dataset.k;
      const place = document.getElementById("pet-sprite").style.transform;
      seen.add(`${key}|${place}`);
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    return [...seen];
  }, rounds);
  const walked = await sample(20);
  expect(walked.length).toBeGreaterThan(2);
  expect(walked.some((value) => value.startsWith("walk"))).toBe(true);
  // A match pauses the walk: the sprite keeps its frame and its place for as
  // long as the game runs.
  const match = await matchPayload(page);
  await page.evaluate((payload) => window.previewRuntime.emit("live", payload), match);
  await expect.poll(() => page.evaluate(() => window.__companionMatch), { timeout: 10000 }).toBe(true);
  expect(await sample(10)).toHaveLength(1);
});

// The shell's clock is the only side that learns a match ended, and the page
// machine reads the phase from its push. Without that push the machine kept the
// `off` of the match start until the 45 s stay ran out: `#pet-touch` stayed
// hidden, `state()` reported a sprite that paints nothing, and a feed took the
// `invite()` path instead of counting the meal (`ui/pet.js:876` resumes at once).
test("the end of a match brings the pet back at once", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect(page.locator("#pet-touch")).toBeVisible();
  const match = await matchPayload(page);
  await page.evaluate((payload) => window.previewRuntime.emit("live", payload), match);
  await expect.poll(() => page.evaluate(() => window.__companionMatch), { timeout: 10000 }).toBe(true);
  await expect.poll(() => page.evaluate(() => window.__companionPetPresence), { timeout: 10000 }).toBe("off");
  const during = await page.evaluate(() => window.LoLPet.state());
  expect(during.phase).toBe("off");
  expect(during.op).toBe(0);
  await page.evaluate(() => window.previewRuntime.emit("live", { inGame: false }));
  await expect.poll(() => page.evaluate(() => window.LoLPet.state().phase), { timeout: 10000 }).toBe("in");
  await expect(page.locator("#pet-touch")).toBeVisible();
  expect((await page.evaluate(() => window.LoLPet.state())).op).toBe(1);
});

// The tuft's target hangs on the pose (`transforms`), while `state()` used to
// report a fixed page coordinate nothing painted. The report is the origin of
// the target that shows the tuft, read in one task so a walk step cannot slip
// between the two reads.
test("the reported tuft is the target that shows it", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=dashboard&pethour=12");
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  await expect(page.locator("[data-pet-grass]:visible").first()).toBeVisible();
  const report = await page.evaluate(() => {
    const { food } = window.LoLPet.state();
    const node = document.querySelector("[data-pet-grass]:not([hidden])");
    const box = node.getBoundingClientRect();
    return { food, id: node.dataset.foodId, box: { x: Math.round(box.x), y: Math.round(box.y) } };
  });
  expect(report.food).toHaveLength(1);
  expect(report.food[0].id).toBe(report.id);
  expect(report.food[0].pos).toEqual(report.box);
});

