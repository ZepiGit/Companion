import { expect, test } from "@playwright/test";
import { bootedApp, emit } from "../live-suite.fixture.js";

// DOM contract of the Dioxus shell against the preview mock: keyboard routing
// of the rail, theme reactivity on the storage keys, and the height chain that
// keeps the rail full height, pushes the settings entry to the bottom edge and
// makes #main the only scroll container. The file runs inside the manifest-
// registered project family "app" against the Dioxus web build.

test("arrow keys move the active tab and the roving focus together", async ({ page }) => {
  await bootedApp(page);
  await page.locator('.tab[data-tab="builds"]').click();
  await page.keyboard.press("ArrowDown");
  await expect(page.locator('.tab[data-tab="patch"]')).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('.tab[data-tab="patch"]')).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.locator('.tab[data-tab="profile"]')).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('.tab[data-tab="profile"]')).toBeFocused();
  await page.keyboard.press("Home");
  await expect(page.locator('.tab[data-tab="live"]')).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('.tab[data-tab="live"]')).toBeFocused();
  await page.keyboard.press("End");
  await expect(page.locator('.tab[data-tab="settings"]')).toBeFocused();
});

test("digits 1-6 switch tabs, move the focus and respect every form field type", async ({ page }) => {
  await bootedApp(page);
  // Every shortcut lands on its tab AND moves the roving focus there.
  // Rail order: Live · Champs · Builds · Patch · Profile · Settings.
  await page.keyboard.press("2");
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await expect(page.locator('.tab[data-tab="recs"]')).toBeFocused();
  await page.keyboard.press("4");
  await expect(page.locator("#tab-patch")).toHaveClass(/active/);
  await expect(page.locator('.tab[data-tab="patch"]')).toBeFocused();
  await page.keyboard.press("5");
  await expect(page.locator("#tab-profile")).toHaveClass(/active/);
  await expect(page.locator('.tab[data-tab="profile"]')).toBeFocused();
  await page.keyboard.press("6");
  await expect(page.locator("#tab-settings")).toHaveClass(/active/);
  await expect(page.locator('.tab[data-tab="settings"]')).toBeFocused();
  await page.keyboard.press("1");
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await expect(page.locator('.tab[data-tab="live"]')).toBeFocused();

  // Keys typed into form fields never route tabs — over every guarded element
  // type (input, textarea, select) — and the fields keep their normal input
  // behaviour: the digit lands in the field, the select moves its native
  // selection, and the active tab and the focus stay untouched.
  await page.evaluate(() => {
    const input = document.createElement("input");
    input.id = "shell-guard-input";
    const textarea = document.createElement("textarea");
    textarea.id = "shell-guard-textarea";
    const select = document.createElement("select");
    select.id = "shell-guard-select";
    // The option text starts with the typed digit: Chromium's select typeahead
    // matches on the option text, not its value.
    for (const [value, label] of [["alpha", "Alpha"], ["second", "2nd option"]]) {
      const option = document.createElement("option");
      option.value = value;
      option.textContent = label;
      select.append(option);
    }
    // Defined starting selection: the first option, not the typeahead target.
    select.value = "alpha";
    document.getElementById("main").append(input, textarea, select);
  });

  await page.locator("#shell-guard-input").focus();
  await page.keyboard.press("2");
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await expect(page.locator("#shell-guard-input")).toBeFocused();
  expect(await page.locator("#shell-guard-input").inputValue()).toBe("2");

  await page.locator("#shell-guard-textarea").focus();
  await page.keyboard.press("2");
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await expect(page.locator("#shell-guard-textarea")).toBeFocused();
  expect(await page.locator("#shell-guard-textarea").inputValue()).toBe("2");

  await page.locator("#shell-guard-select").focus();
  await page.keyboard.press("2");
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await expect(page.locator("#shell-guard-select")).toBeFocused();
  // The native select behaviour survives: the typeahead moved the selection
  // from the starting option to the one starting with the typed digit.
  expect(await page.locator("#shell-guard-select").inputValue()).toBe("second");
  expect(await page.evaluate(() => document.getElementById("shell-guard-select").selectedIndex)).toBe(1);

  await page.evaluate(() => {
    for (const id of ["shell-guard-input", "shell-guard-textarea", "shell-guard-select"]) {
      document.getElementById(id).remove();
    }
  });
});

test("the theme reacts to uiAnim_v1 and uiAutoscale_v1 storage changes", async ({ page }) => {
  await bootedApp(page);
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-autoscale", "1");

  await emit(page, "app-storage-changed", { key: "uiAnim_v1", value: "0", sourceId: "backend" });
  await expect(html).toHaveClass(/no-anim/);
  await emit(page, "app-storage-changed", { key: "uiAnim_v1", value: "1", sourceId: "backend" });
  await expect(html).not.toHaveClass(/no-anim/);

  await emit(page, "app-storage-changed", { key: "uiAutoscale_v1", value: "0", sourceId: "backend" });
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await page.evaluate(() => document.documentElement.style.zoom)).toBe("");
  await emit(page, "app-storage-changed", { key: "uiAutoscale_v1", value: "1", sourceId: "backend" });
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
      railPaddingBottom: parseFloat(getComputedStyle(rail).paddingBottom),
      settingsBottom: settings.getBoundingClientRect().bottom,
      mainClient: main.clientHeight,
      mainScroll: main.scrollHeight,
    };
  });
  // The shell spans the window below the titlebar and the rail fills it.
  expect(layout.shellBottom).toBeGreaterThanOrEqual(layout.viewport - 1);
  expect(layout.railTop).toBeGreaterThanOrEqual(layout.shellTop - 1);
  expect(layout.railBottom).toBeGreaterThanOrEqual(layout.shellBottom - 1);
  // margin-top: auto pushes the settings entry against the rail's content
  // edge: its bottom sits exactly at the rail bottom minus the rail padding.
  expect(Math.abs(layout.settingsBottom - (layout.railBottom - layout.railPaddingBottom))).toBeLessThanOrEqual(2);
  // #main is bounded and scrolls internally instead of growing the shell.
  expect(layout.mainScroll).toBeLessThanOrEqual(layout.mainClient);
  const scrolled = await page.evaluate(() => {
    const main = document.getElementById("main");
    const filler = document.createElement("div");
    filler.style.height = "2000px";
    filler.id = "shell-scroll-filler";
    main.append(filler);
    const maxScroll = main.scrollHeight - main.clientHeight;
    main.scrollTop = 100;
    const moved = main.scrollTop;
    main.scrollTop = 10000;
    const clamped = main.scrollTop;
    return {
      client: main.clientHeight,
      scroll: main.scrollHeight,
      moved,
      clamped,
      maxScroll,
      bottom: main.getBoundingClientRect().bottom,
    };
  });
  expect(scrolled.scroll).toBeGreaterThan(scrolled.client);
  // The scroll container really moves — a main that grows with its content
  // would clamp every assignment back to 0. The page runs under the autoscale
  // zoom, so Chromium quantizes scrollTop to device pixels: the assertion
  // tolerates that rounding instead of demanding the exact assignment.
  expect(scrolled.moved).toBeGreaterThan(90);
  expect(scrolled.moved).toBeLessThanOrEqual(100);
  // The content bounds the scroll: it clamps at the content end (within the
  // device-pixel rounding the autoscale zoom applies to scrollTop).
  expect(scrolled.clamped).toBeGreaterThanOrEqual(scrolled.maxScroll - 2);
  expect(scrolled.clamped).toBeLessThanOrEqual(scrolled.maxScroll);
  expect(scrolled.bottom).toBeLessThanOrEqual(layout.viewport);
  await page.evaluate(() => {
    const main = document.getElementById("main");
    main.scrollTop = 0;
    document.getElementById("shell-scroll-filler").remove();
  });
});
