import { expect, test } from "@playwright/test";

// The data layer of the Dioxus app against the preview mock: the item DB and
// the static meta load through the Backend seam once the storage snapshot is
// in, and again when the client locale changes. The web build publishes the
// outcome as window.__companionData (the counterpart of the LolData global of
// the old UI); the mock's invokeCalls prove which commands ran with which
// locale. The file runs inside the manifest-registered project family "next".

async function bootedApp(page) {
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
}

const callsOf = (page, command) =>
  page.evaluate(
    (name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args),
    command
  );

test("the app loads the item DB and the static meta from the preview mock", async ({ page }) => {
  await bootedApp(page);
  // The mock answers from the item fixtures the page ships.
  await expect.poll(() => page.evaluate(() => window.__companionData?.itemCount ?? 0)).toBeGreaterThan(0);
  const loaded = await page.evaluate(() => window.__companionData);
  expect(loaded.version).toMatch(/^\d+\.\d+\.\d+$/);
  expect(loaded.patch).toBe(loaded.version.split(".").slice(0, 2).join("."));
  // The meta carries the runesReforged trees next to the flat rune index.
  expect(loaded.runeTreeCount).toBeGreaterThan(0);
  // Exactly one load of each command at boot, each carrying a locale argument
  // and asking for the load status next to the catalog.
  expect(await callsOf(page, "get_item_db")).toHaveLength(1);
  expect(await callsOf(page, "get_static_meta")).toHaveLength(1);
  expect((await callsOf(page, "get_item_db"))[0]).toHaveProperty("locale");
  expect((await callsOf(page, "get_item_db"))[0]).toHaveProperty("withStatus", true);
  expect((await callsOf(page, "get_static_meta"))[0]).toHaveProperty("withStatus", true);
  // The status the answers carried: the newest patch and a complete table.
  expect(loaded.latestVersion).toBe(loaded.version);
  expect(loaded.itemStatus).toBe("available");
});

test("a language switch reloads both catalogs for the new locale", async ({ page }) => {
  await bootedApp(page);
  await expect.poll(() => page.evaluate(() => window.__companionData?.itemCount ?? 0)).toBeGreaterThan(0);
  const before = (await callsOf(page, "get_item_db")).length;

  await page.evaluate(() => window.previewRuntime.emit("locale", { locale: "de_DE" }));
  await expect.poll(() => page.evaluate(() => window.__companionData?.locale)).toBe("de_DE");
  const itemCalls = await callsOf(page, "get_item_db");
  const metaCalls = await callsOf(page, "get_static_meta");
  expect(itemCalls).toHaveLength(before + 1);
  expect(itemCalls.at(-1)).toEqual({ locale: "de_DE", withStatus: true, allowFallback: false, version: "16.18.1" });
  expect(metaCalls.at(-1)).toEqual({ locale: "de_DE", withStatus: true, allowFallback: false, version: "16.18.1" });

  // The same locale again does not start another load: the table and the
  // meta of that language are fresh.
  await page.evaluate(() => window.previewRuntime.emit("locale", { locale: "de_DE" }));
  await page.waitForTimeout(300);
  expect(await callsOf(page, "get_item_db")).toHaveLength(before + 1);
  expect(await callsOf(page, "get_static_meta")).toHaveLength(metaCalls.length);
});
