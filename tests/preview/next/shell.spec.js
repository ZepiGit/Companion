import { expect, test } from "@playwright/test";

// DOM contract of the Dioxus shell against the preview mock: keyboard routing
// of the rail, theme reactivity on the storage keys, and the height chain that
// keeps the rail full height, pushes the settings entry to the bottom edge and
// makes #main the only scroll container. The file runs inside the manifest-
// registered project family "next" against the Dioxus web build.

async function bootedApp(page) {
  await page.goto("/?preview=dashboard");
  // The preview runtime registers the event stream once the storage snapshot
  // is in; the loader leaves the DOM right after that (fade-out delay 600 ms),
  // so storage events emitted later always find their listeners.
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
}

test("arrow keys move the active tab and the roving focus together", async ({ page }) => {
  await bootedApp(page);
  await page.locator('.tab[data-tab="builds"]').click();
  await page.keyboard.press("ArrowDown");
  await expect(page.locator('.tab[data-tab="profile"]')).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('.tab[data-tab="profile"]')).toBeFocused();
  await page.keyboard.press("Home");
  await expect(page.locator('.tab[data-tab="live"]')).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('.tab[data-tab="live"]')).toBeFocused();
  await page.keyboard.press("End");
  await expect(page.locator('.tab[data-tab="settings"]')).toBeFocused();
});

test("digits 1-5 switch tabs from anywhere outside form fields", async ({ page }) => {
  await bootedApp(page);
  await page.keyboard.press("2");
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await page.keyboard.press("5");
  await expect(page.locator("#tab-settings")).toHaveClass(/active/);
  await page.keyboard.press("1");
  await expect(page.locator("#tab-live")).toHaveClass(/active/);

  // Keys typed into form fields never route tabs (tab-router.js guards
  // input, textarea and select targets).
  await page.evaluate(() => {
    const input = document.createElement("input");
    input.id = "shell-shortcuts-guard";
    document.getElementById("main").append(input);
  });
  await page.locator("#shell-shortcuts-guard").focus();
  await page.keyboard.press("2");
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await expect(page.locator("#shell-shortcuts-guard")).toBeFocused();
  await page.evaluate(() => document.getElementById("shell-shortcuts-guard").remove());
});

test("the theme reacts to uiAnim_v1 and uiAutoscale_v1 storage changes", async ({ page }) => {
  await bootedApp(page);
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-autoscale", "1");

  await page.evaluate(() =>
    window.previewRuntime.emit("app-storage-changed", { key: "uiAnim_v1", value: "0", sourceId: "backend" })
  );
  await expect(html).toHaveClass(/no-anim/);
  await page.evaluate(() =>
    window.previewRuntime.emit("app-storage-changed", { key: "uiAnim_v1", value: "1", sourceId: "backend" })
  );
  await expect(html).not.toHaveClass(/no-anim/);

  await page.evaluate(() =>
    window.previewRuntime.emit("app-storage-changed", { key: "uiAutoscale_v1", value: "0", sourceId: "backend" })
  );
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await page.evaluate(() => document.documentElement.style.zoom)).toBe("");
  await page.evaluate(() =>
    window.previewRuntime.emit("app-storage-changed", { key: "uiAutoscale_v1", value: "1", sourceId: "backend" })
  );
  await expect(html).toHaveAttribute("data-autoscale", "1");
  // The Playwright default 1280×720 viewport pins the autoscale golden case.
  expect(await page.evaluate(() => document.documentElement.style.zoom)).toBe("1.07");
});

test("the shell fills the window: rail full height, settings at the bottom edge, main the only scroll container", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const layout = await page.evaluate(() => {
    const rail = document.querySelector("#tabs-nav");
    const shell = document.querySelector(".app-shell");
    const settings = document.querySelector('.tab[data-tab="settings"]');
    const main = document.querySelector("#main");
    return {
      viewport: window.innerHeight,
      shellTop: shell.getBoundingClientRect().top,
      shellBottom: shell.getBoundingClientRect().bottom,
      railTop: rail.getBoundingClientRect().top,
      railBottom: rail.getBoundingClientRect().bottom,
      settingsTop: settings.getBoundingClientRect().top,
      mainClient: main.clientHeight,
      mainScroll: main.scrollHeight,
    };
  });
  // The shell spans the window below the titlebar and the rail fills it.
  expect(layout.shellBottom).toBeGreaterThanOrEqual(layout.viewport - 1);
  expect(layout.railTop).toBeGreaterThanOrEqual(layout.shellTop - 1);
  expect(layout.railBottom).toBeGreaterThanOrEqual(layout.shellBottom - 1);
  // margin-top: auto pushes the settings entry into the rail's lower half —
  // with an auto-height rail the whole stack sits at the top instead.
  expect(layout.settingsTop).toBeGreaterThanOrEqual((layout.railTop + layout.railBottom) / 2);
  // #main is bounded and scrolls internally instead of growing the shell.
  expect(layout.mainScroll).toBeLessThanOrEqual(layout.mainClient);
  const grows = await page.evaluate(() => {
    const filler = document.createElement("div");
    filler.style.height = "2000px";
    filler.id = "shell-scroll-filler";
    document.getElementById("main").append(filler);
    const main = document.getElementById("main");
    return {
      client: main.clientHeight,
      scroll: main.scrollHeight,
      bottom: main.getBoundingClientRect().bottom,
    };
  });
  expect(grows.scroll).toBeGreaterThan(grows.client);
  expect(grows.bottom).toBeLessThanOrEqual(layout.viewport);
  await page.evaluate(() => document.getElementById("shell-scroll-filler").remove());
});
