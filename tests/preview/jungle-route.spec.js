// Browser probes for the jungle route, run in Vite preview against the mock.
// There is no live game or network source: get_jungle_route is answered from
// synthetic fixtures. Only the static plan is checked, not progress.
import { expect, test } from "./live-suite.fixture.js";

const steps = (page) => page.locator("#jungle-route .jungle-route__step");
const campIds = (page) => steps(page).evaluateAll((rows) => rows.map((row) => Number(row.dataset.campId)));
const routeCalls = (page) => page.evaluate(() => previewRuntime.invokeCalls.filter((call) => call.command === "get_jungle_route").map((call) => call.args));
const emitLive = (page, overrides = {}) => page.evaluate((o) => {
  const side = previewRuntime.scenario.endsWith("-red") ? "red" : "blue";
  previewRuntime.emit("live", __LOLCOMPANION_PREVIEW_FIXTURES__.jungleRouteLive({ side, gameTime: 120, observedAtUnixMs: Date.now(), ...o }));
}, overrides);

test.beforeEach(async ({ page }) => {
  // The mock transport must never reach the public Blitz endpoint.
  await page.route(/utils\.iesdev\.com/, (route) => { throw new Error(`unexpected endpoint request ${route.request().url()}`); });
  page.on("request", (request) => expect(request.url()).not.toContain("iesdev.com"));
});

for (const [scenario, side, camps] of [["ingame-jungle-route", "blue", [4, 3, 13]], ["ingame-jungle-route-red", "red", [10, 9, 14]]]) {
  test(`${scenario}: static list, 3 numbered markers and 2 links in the real overlay entry`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto(`/overlay.html?preview=${scenario}`);
    await expect(steps(page)).toHaveCount(3);
    expect(await campIds(page)).toEqual(camps);
    const layer = page.locator("#jungle-route-minimap");
    await expect(layer).toBeVisible();
    await expect(layer).toHaveAttribute("aria-hidden", "true");
    await expect(layer).toHaveCSS("pointer-events", "none");
    await expect(layer.locator(".jungle-route__dot")).toHaveCount(3);
    await expect(layer.locator(".jungle-route__link")).toHaveCount(2);
    expect(await layer.locator(".jungle-route__digit").allTextContents()).toEqual(["1", "2", "3"]);
    const t = (key) => page.evaluate((k) => I18N.t(k), key);
    const panel = page.locator("#jungle-route");
    await expect(panel).toContainText(await t("jungleRoute.title"));
    await expect(panel).toContainText(await t("jungleRoute.static"));
    await expect(panel).toContainText(`${await t("jungleRoute.expected")} 1:45`);
    await expect(panel).toContainText(await t("jungleRoute.source"));
    // The original synthetic fixture time is kept and never replaced by the current time.
    await expect(panel).toContainText((await t("jungleRoute.fetched")).replace("{time}", new Date(1792108800000).toISOString()));
    await expect(panel).not.toContainText(/done|completed|current|erledigt|aktuell|✓/i);
    // Still visible past the 1200 ms freshness window, because the mock ticks on the existing 1 s path.
    await page.waitForTimeout(2600);
    await expect(steps(page)).toHaveCount(3);
    expect(await routeCalls(page)).toEqual([{ championKey: "LeeSin", side }]);
    // The enemy tracker is untouched and gets no implicit opt-in.
    expect(await page.evaluate(() => previewRuntime.invokeCalls.some((call) => call.command === "set_jungle_tracker_config"))).toBe(false);
    expect(String(await page.evaluate(() => AppStorage.getItem("jungleTracker_v1")))).not.toContain('"enabled":true');
  });
}

test("new session, off, TTL, unknown champion and malformed map hide the route; a deferred old answer cannot revive it", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/overlay.html?preview=ingame-jungle-route&liveFrozen");
  await expect(steps(page)).toHaveCount(3);
  // TTL: the frozen live path expires after 1200 ms without a new tick.
  await expect(steps(page)).toHaveCount(0, { timeout: 2500 });
  await expect(page.locator("#jungle-route-minimap .jungle-route__dot")).toHaveCount(0);
  await emitLive(page);
  await expect(steps(page)).toHaveCount(3);
  // Malformed map: mapNumber as a string, or a conflict with mapId.
  for (const bad of [{ mapNumber: "11" }, { mapNumber: 12 }, { mapNumber: null }]) {
    await emitLive(page, bad);
    await expect(steps(page)).toHaveCount(0);
    await emitLive(page);
  }
  // Unknown champion gives unavailable: nothing is shown and no fallback plan is used.
  await page.evaluate(() => {
    const live = __LOLCOMPANION_PREVIEW_FIXTURES__.jungleRouteLive({ observedAtUnixMs: Date.now(), sessionKey: "preview-unknown-champ" });
    live.players = live.players.map((p) => (p.isMe ? { ...p, championKey: "Diana", champion: "Diana" } : p));
    previewRuntime.emit("live", live);
  });
  await expect.poll(() => routeCalls(page)).toContainEqual({ championKey: "Diana", side: "blue" });
  await page.waitForTimeout(200);
  await expect(steps(page)).toHaveCount(0);
  // A delayed answer from a new session, then a session switch: the old answer stays silent.
  await page.evaluate(() => previewRuntime.setCommandDelay("get_jungle_route", 600));
  await emitLive(page, { sessionKey: "preview-session-a" });
  await emitLive(page, { sessionKey: "preview-session-b" });
  await page.evaluate(() => previewRuntime.setCommandDelay("get_jungle_route", 0));
  await page.waitForTimeout(700);
  await emitLive(page, { sessionKey: "preview-session-b" });
  await expect(steps(page)).toHaveCount(3);
  // Off takes effect at once. A late answer after Off revives nothing.
  await page.evaluate(() => previewRuntime.setCommandDelay("get_jungle_route", 400));
  await emitLive(page, { sessionKey: "preview-session-c" });
  await page.evaluate(() => AppStorage.setItem("jungleRoute_v1", "0"));
  await expect(steps(page)).toHaveCount(0);
  await page.waitForTimeout(600);
  await emitLive(page, { sessionKey: "preview-session-c" });
  await expect(steps(page)).toHaveCount(0);
});

test("dashboard keeps the route off; the switch works by pointer and keyboard and persists across reload", async ({ page }) => {
  await page.goto("/?preview=dashboard&pet=off");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  const toggle = page.locator("#jungle-route-toggle");
  await toggle.scrollIntoViewIfNeeded();
  await expect(toggle).toBeEnabled();
  await expect(toggle).not.toBeChecked();
  expect(await page.evaluate(() => AppStorage.getItem("jungleRoute_v1"))).toBe(null);
  await page.locator('label[for="jungle-route-toggle"]').click();
  await expect(toggle).toBeChecked();
  await expect.poll(() => page.evaluate(() => AppStorage.getItem("jungleRoute_v1"))).toBe("1");
  await toggle.focus();
  await toggle.press("Space");
  await expect(toggle).not.toBeChecked();
  await expect.poll(() => page.evaluate(() => AppStorage.getItem("jungleRoute_v1"))).toBe("0");
  await toggle.press("Space");
  await expect(toggle).toBeChecked();
  await expect.poll(() => page.evaluate(() => AppStorage.getItem("jungleRoute_v1"))).toBe("1");
  // The main window has no route controller and never requests a route.
  expect(await page.evaluate(() => previewRuntime.invokeCalls.some((call) => call.command === "get_jungle_route"))).toBe(false);
  // Persistence: the confirmed value reached the storage backend command.
  const persisted = await page.evaluate(() => previewRuntime.invokeCalls
    .filter((call) => call.command === "storage_set" && call.args.key === "jungleRoute_v1").map((call) => call.args.value));
  expect(persisted).toEqual(["1", "0", "1"]);
  // Reload: the mock keeps SQLite only in page memory. As in pet-bond.spec.js, the
  // last persisted value is replayed before the card module runs, so the chain is real.
  const last = persisted.at(-1);
  await page.route("**/overlay-cards.js", async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: `AppStorage.setItem("jungleRoute_v1", ${JSON.stringify(last)});\n${await response.text()}` });
  });
  await page.reload();
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  await page.locator("#jungle-route-toggle").scrollIntoViewIfNeeded();
  await expect(page.locator("#jungle-route-toggle")).toBeChecked();
  expect(await page.evaluate(() => previewRuntime.invokeCalls.some((call) => call.command === "get_jungle_route"))).toBe(false);
});
