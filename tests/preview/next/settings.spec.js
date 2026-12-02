import { expect, test } from "@playwright/test";

// The settings tab and the first-start dialog of the Dioxus app against the
// preview mock: the sub-tab bar with its persisted choice, the card search,
// the App and Appearance controls, the game-config actions (writes only after
// a click), the settings backup and the onboarding overlay. The file runs
// inside the manifest-registered project family "app". The web build
// publishes the read surface of the old AppStorage global for the specs that
// prove what was persisted.

async function bootedApp(page, scenario = "dashboard") {
  await page.goto(`/?preview=${scenario}`);
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
}

async function openSettings(page, subtab, scenario = "dashboard") {
  await bootedApp(page, scenario);
  await page.locator('.tab[data-tab="settings"]').click();
  if (subtab) await page.locator(`#subtab-btn-${subtab}`).click();
}

const stored = (page, key) => page.evaluate((name) => AppStorage.getItem(name), key);

const callsOf = (page, command) =>
  page.evaluate(
    (name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args),
    command
  );

test("Overlay is the start sub-tab; a click selects, persists and moves the tab order", async ({ page }) => {
  await openSettings(page);
  await expect(page.locator("#subtab-btn-overlay")).toHaveAttribute("aria-selected", "true");
  // The overlay section is a hull until the overlay cards land in it: it has
  // no height yet, so its state is read from the class and the hidden attribute.
  await expect(page.locator("#subtab-overlay")).toHaveClass(/active/);
  await expect(page.locator("#subtab-overlay")).not.toHaveAttribute("hidden", /.*/);
  await expect(page.locator("#subtab-appear")).toBeHidden();
  await expect(page.locator("#subtab-app")).toBeHidden();
  await expect(page.locator("#overlay-cards-host")).toHaveCount(1);
  await expect(page.locator("#subtab-btn-appear")).toHaveAttribute("tabindex", "-1");

  await page.locator("#subtab-btn-app").click();
  await expect(page.locator("#subtab-btn-app")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("#subtab-btn-app")).toHaveAttribute("tabindex", "0");
  await expect(page.locator("#subtab-btn-overlay")).toHaveAttribute("tabindex", "-1");
  await expect(page.locator("#subtab-app")).toBeVisible();
  await expect(page.locator("#subtab-overlay")).toHaveAttribute("hidden", /.*/);
  await expect.poll(() => stored(page, "settingsSubtab_v3")).toBe("app");
});

test("arrow keys, Home and End move the sub-tab selection and the focus together", async ({ page }) => {
  await openSettings(page, "appear");
  await page.locator("#subtab-btn-appear").focus();

  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#subtab-btn-app")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("#subtab-btn-app")).toBeFocused();
  // Wraps from the last tab to the first.
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#subtab-btn-overlay")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("#subtab-btn-overlay")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator("#subtab-btn-app")).toBeFocused();
  await page.keyboard.press("Home");
  await expect(page.locator("#subtab-btn-overlay")).toBeFocused();
  await page.keyboard.press("End");
  await expect(page.locator("#subtab-btn-app")).toBeFocused();
  await expect.poll(() => stored(page, "settingsSubtab_v3")).toBe("app");
});

test("the search filters the cards of the active section and keeps its status line", async ({ page }) => {
  await openSettings(page, "app");
  const search = page.locator("#settings-search");
  const status = page.locator("#settings-search-status");
  const clear = page.locator("#settings-search-clear");
  await expect(clear).toBeHidden();
  await expect(page.locator("#subtab-app > section.card")).toHaveCount(8);

  await search.fill("borderless");
  await expect(status).toHaveText("1 of 8 cards match");
  await expect(clear).toBeVisible();
  await expect(page.locator("#subtab-app > section.card[data-search-hidden='1']")).toHaveCount(7);
  await expect(page.locator("#subtab-app > section.card:not([data-search-hidden])")).toHaveCount(1);
  await expect(page.locator("#check-game-config")).toBeVisible();
  await expect(page.locator("#rec-region")).toBeHidden();

  // The query is trimmed and case-insensitive.
  await search.fill("  REGION ");
  await expect(status).toHaveText("1 of 8 cards match");
  await expect(page.locator("#rec-region")).toBeVisible();

  await search.fill("zzzz-no-card");
  await expect(status).toHaveText("No matches in this section");
  await expect(page.locator("#subtab-app > section.card[data-search-hidden='1']")).toHaveCount(8);

  // A sub-tab switch applies the query to the new section.
  await search.fill("region");
  await page.locator("#subtab-btn-appear").click();
  await expect(status).toHaveText("No matches in this section");
  await search.fill("animations");
  await expect(status).toHaveText("1 of 1 cards match");

  // Clear empties the field, restores every card and returns the focus.
  await page.locator("#subtab-btn-app").click();
  await search.fill("borderless");
  await clear.click();
  await expect(search).toHaveValue("");
  await expect(search).toBeFocused();
  await expect(status).toHaveText("");
  await expect(clear).toBeHidden();
  await expect(page.locator("#subtab-app > section.card[data-search-hidden]")).toHaveCount(0);
});

test("the region and language pickers write their storage keys", async ({ page }) => {
  await openSettings(page, "app");
  await expect(page.locator("#rec-region")).toHaveValue("GLOBAL");
  await expect(page.locator("#rec-region option")).toHaveCount(13);
  await page.locator("#rec-region").selectOption("EUW");
  await expect.poll(() => stored(page, "recRegion_v1")).toBe("EUW");

  await expect(page.locator("#ui-lang")).toHaveValue("en");
  await page.locator("#ui-lang").selectOption("de");
  await expect.poll(() => stored(page, "uiLang_v1")).toBe("de");
  // The whole surface retranslates at once.
  await expect(page.locator("#subtab-btn-appear")).toHaveText("Darstellung");
  await expect(page.locator("#subtab-app h2").first()).toHaveText("Region");
  await expect(page.locator("#check-game-config")).toHaveText("Spielkonfiguration prüfen");
  // The document language follows the switch: `:lang()` and screen readers
  // read it, and the old `I18N.apply()` updated it on every change.
  await expect
    .poll(() => page.evaluate(() => document.documentElement.lang))
    .toBe("de");
});

test("the desktop switches are stored prefs: the start switch is disabled in the web build", async ({ page }) => {
  await openSettings(page, "app");
  await expect(page.locator("#auto-start")).toBeDisabled();
  await expect(page.locator("#auto-start")).not.toBeChecked();
  await expect(page.locator("#minimize-tray")).toBeEnabled();
  await expect(page.locator("#minimize-tray")).not.toBeChecked();
  await expect(page.locator("#minimize-tray")).toHaveAttribute("role", "switch");

  await page.locator("#minimize-tray").check();
  await expect.poll(() => stored(page, "minimizeTray_v1")).toBe("1");
  await page.locator("#minimize-tray").uncheck();
  await expect.poll(() => stored(page, "minimizeTray_v1")).toBe("0");
  // The disabled switch never wrote anything.
  expect(await stored(page, "autoStart_v1")).toBeNull();
});

test("About shows a real version and no stale text or build label", async ({ page }) => {
  // The value itself is pinned against the runtime's version by the registered
  // versions.spec.js case.
  await openSettings(page, "app");
  await expect(page.locator("#about-version")).toHaveText(/^\d+\.\d+\.\d+$/);
  await expect(page.locator("#subtab-app")).not.toContainText("Build 146+");
  // Without a CI build number there is no build label at all.
  await expect(page.locator("#about-build")).toHaveCount(0);
});

test("Terminal is the fixed design and the autoscale switch toggles from Settings", async ({ page }) => {
  await bootedApp(page);
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-theme", "terminal");
  await expect(html).toHaveAttribute("data-tight", "1");
  await expect(html).toHaveAttribute("data-autoscale", "1");
  // 1280×720 (Playwright default): 0.4·(1280/1080) + 0.6·(720/720) = 1.07.
  const zoom = () => page.evaluate(() => document.documentElement.style.zoom);
  expect(await zoom()).toBe("1.07");
  // terminal.css applies: cards are transparent.
  expect(await page.evaluate(() => getComputedStyle(document.querySelector("#live-rec, .card")).backgroundColor)).toBe(
    "rgba(0, 0, 0, 0)"
  );

  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-appear").click();
  // The palette, variant, and tight switches are gone.
  await expect(page.locator("#tight-toggle, .theme-tile, #variant-select, #theme-select")).toHaveCount(0);
  const scale = page.locator("#autoscale-toggle");
  await expect(scale).toBeChecked();
  await expect(scale).toHaveAttribute("role", "switch");

  await scale.uncheck();
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await zoom()).toBe("");
  await expect.poll(() => stored(page, "uiAutoscale_v1")).toBe("0");
  await scale.check();
  await expect(html).toHaveAttribute("data-autoscale", "1");
  expect(await zoom()).toBe("1.07");

  // The ?scale=0 override stays available for preview and debugging.
  await page.goto("/?preview=dashboard&scale=0");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await zoom()).toBe("");
});

test("a ?scale override moves the autoscale switch and the shell to the same value", async ({ page }) => {
  const html = page.locator("html");
  const zoom = () => page.evaluate(() => document.documentElement.style.zoom);
  // The mock storage lives per page load, so the stored choice that opposes the
  // override arrives as a storage change after boot, like a write of the backend.
  const withOverride = async (query, storedValue) => {
    await page.goto(`/?preview=dashboard${query}`);
    await expect(page.locator("#app-loading-screen")).toHaveCount(0);
    await page.evaluate((value) => {
      window.previewRuntime.emit("app-storage-changed", { key: "uiAutoscale_v1", value, sourceId: "backend" });
    }, storedValue);
    await expect.poll(() => stored(page, "uiAutoscale_v1")).toBe(storedValue);
    await page.locator('.tab[data-tab="settings"]').click();
    await page.locator("#subtab-btn-appear").click();
  };

  // Stored off, ?scale=1 on: the shell scales and the switch says so.
  await withOverride("&scale=1", "0");
  await expect(html).toHaveAttribute("data-autoscale", "1");
  expect(await zoom()).toBe("1.07");
  await expect(page.locator("#autoscale-toggle")).toBeChecked();

  // Stored on, ?scale=0 off: the shell stays unscaled and the switch is off.
  await withOverride("&scale=0", "1");
  await expect(html).toHaveAttribute("data-autoscale", "0");
  expect(await zoom()).toBe("");
  await expect(page.locator("#autoscale-toggle")).not.toBeChecked();
});

test("the animation switch writes uiAnim_v1 and the shell follows", async ({ page }) => {
  await openSettings(page, "appear");
  const anim = page.locator("#anim-toggle");
  await expect(anim).toBeChecked();
  await expect(anim).toHaveAttribute("role", "switch");
  await anim.uncheck();
  await expect(page.locator("html")).toHaveClass(/no-anim/);
  await expect.poll(() => stored(page, "uiAnim_v1")).toBe("0");
  await anim.check();
  await expect(page.locator("html")).not.toHaveClass(/no-anim/);
  await expect.poll(() => stored(page, "uiAnim_v1")).toBe("1");
  // The log keeps the German line of the old UI.
  await page.locator("#subtab-btn-app").click();
  await page.locator("#app-log-details summary").click();
  await expect(page.locator("#log")).toContainText("Animationen an.");
});

test("game config: nothing writes before a click; check, apply and restore report their status", async ({ page }) => {
  await openSettings(page, "app");
  const status = page.locator("#config-status");
  await expect(status).toHaveAttribute("role", "status");
  await expect(status).toHaveAttribute("aria-live", "polite");
  await expect(status).toHaveText("");
  for (const command of ["check_game_config", "get_game_window_mode", "set_borderless_windowed", "restore_game_config"]) {
    expect(await callsOf(page, command), `${command} before any click`).toHaveLength(0);
  }

  // The preview mock reports no config: the check says so and never asks the mode.
  await page.locator("#check-game-config").click();
  await expect(status).toHaveText("League config not found.");
  expect(await callsOf(page, "check_game_config")).toHaveLength(1);
  expect(await callsOf(page, "get_game_window_mode")).toHaveLength(0);
  expect(await callsOf(page, "set_borderless_windowed")).toHaveLength(0);

  // Apply writes after its own click and repeats the status in a dialog.
  const dialogs = [];
  page.on("dialog", async (dialog) => {
    dialogs.push({ type: dialog.type(), message: dialog.message() });
    await dialog.dismiss();
  });
  await page.locator("#apply-borderless").click();
  await expect(status).toHaveText("League is already configured for borderless mode.");
  expect(await callsOf(page, "set_borderless_windowed")).toHaveLength(1);
  await expect.poll(() => dialogs.length).toBe(1);
  expect(dialogs[0]).toEqual({ type: "alert", message: "League is already configured for borderless mode." });

  // Restore asks first: cancelling sends nothing.
  await page.locator("#restore-config").click();
  await expect.poll(() => dialogs.length).toBe(2);
  expect(dialogs[1]).toEqual({ type: "confirm", message: "Restore the original League config from its backup?" });
  expect(await callsOf(page, "restore_game_config")).toHaveLength(0);
  await expect(status).toHaveText("League is already configured for borderless mode.");
});

test("game config: a confirmed restore runs once and a failure is reported", async ({ page }) => {
  await openSettings(page, "app");
  page.on("dialog", (dialog) => dialog.accept());
  const status = page.locator("#config-status");
  await page.locator("#restore-config").click();
  await expect(status).toHaveText("Original config restored. Restart League to apply it.");
  expect(await callsOf(page, "restore_game_config")).toHaveLength(1);

  await page.evaluate(() => window.previewRuntime.setCommandFailure("restore_game_config", "no backup"));
  await page.locator("#restore-config").click();
  await expect(status).toHaveText("Game config action failed: no backup");
  expect(await callsOf(page, "restore_game_config")).toHaveLength(2);
  // The three buttons are released again.
  for (const id of ["check-game-config", "apply-borderless", "restore-config"]) {
    await expect(page.locator(`#${id}`)).toBeEnabled();
  }
});

test("backup: export downloads the dated file, import merges by default and replaces on confirmation", async ({ page }) => {
  await openSettings(page, "app");
  const status = page.locator("#settings-backup-status");

  const download = page.waitForEvent("download");
  await page.locator("#settings-export").click();
  const file = await download;
  expect(file.suggestedFilename()).toMatch(/^lolcompanion-settings-\d{4}-\d{2}-\d{2}\.json$/);
  await expect(status).toHaveText("✓ Settings exported");
  expect(await callsOf(page, "export_settings")).toHaveLength(1);

  const payload = JSON.stringify({ version: 1, keys: { recTier_v1: "EMERALD_PLUS", uiAnim_v1: "0" } });
  const importFile = { name: "settings.json", mimeType: "application/json", buffer: Buffer.from(payload) };

  // Cancel at the prompt: merge.
  page.once("dialog", (dialog) => dialog.dismiss());
  await page.locator("#settings-import-file").setInputFiles(importFile);
  await expect(status).toHaveText("✓ 2 settings imported — restart the app to apply them");
  expect((await callsOf(page, "import_settings")).at(-1).mode).toBe("merge");
  expect((await callsOf(page, "import_settings")).at(-1).jsonStr).toBe(payload);

  // Confirm at the prompt: replace.
  page.once("dialog", (dialog) => {
    expect(dialog.message()).toContain("Replace ALL current settings");
    return dialog.accept();
  });
  await page.locator("#settings-import-file").setInputFiles(importFile);
  await expect.poll(async () => (await callsOf(page, "import_settings")).length).toBe(2);
  expect((await callsOf(page, "import_settings")).at(-1).mode).toBe("replace");
  // The file input is cleared, so the same file can be picked again.
  await expect(page.locator("#settings-import-file")).toHaveValue("");

  // A failing import reports in the danger colour.
  await page.evaluate(() => window.previewRuntime.setCommandFailure("import_settings", "kaputt"));
  page.once("dialog", (dialog) => dialog.dismiss());
  await page.locator("#settings-import-file").setInputFiles(importFile);
  await expect(status).toHaveText("Backup failed: kaputt");
  expect(await status.evaluate((node) => node.style.color)).toBe("var(--danger)");
});

test("backup: a slow earlier import neither overwrites the later status nor loses its own file", async ({ page }) => {
  await openSettings(page, "app");
  const status = page.locator("#settings-backup-status");
  const fileOf = (name, keys) => ({
    name,
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify({ version: 1, keys })),
  });
  const one = fileOf("one.json", { recTier_v1: "EMERALD_PLUS" });
  const three = fileOf("three.json", { a_v1: "1", b_v1: "2", c_v1: "3" });

  // The first import_settings answer is held back by the test; the second one
  // goes straight through.
  await page.evaluate(() => {
    const core = window.__TAURI__.core;
    const original = core.invoke.bind(core);
    let imports = 0;
    window.__imports = [];
    window.__firstImportDone = false;
    core.invoke = async (command, args) => {
      if (command !== "import_settings") return original(command, args);
      window.__imports.push(args.jsonStr);
      const answer = await original(command, args);
      if (imports++ === 0) {
        await new Promise((resolve) => (window.__releaseFirstImport = resolve));
        window.__firstImportDone = true;
      }
      return answer;
    };
  });
  page.on("dialog", (dialog) => dialog.dismiss());

  await page.locator("#settings-import-file").setInputFiles(one);
  await expect.poll(() => page.evaluate(() => window.__imports.length)).toBe(1);
  await page.locator("#settings-import-file").setInputFiles(three);
  await expect(status).toHaveText("✓ 3 settings imported — restart the app to apply them");

  await page.evaluate(() => window.__releaseFirstImport());
  await expect.poll(() => page.evaluate(() => window.__firstImportDone)).toBe(true);
  // Give the late answer time to (wrongly) render; the newer status stays.
  await page.waitForTimeout(300);
  await expect(status).toHaveText("✓ 3 settings imported — restart the app to apply them");
  // Each import sent the file it was started with, once.
  const sent = await page.evaluate(() => window.__imports);
  expect(sent).toHaveLength(2);
  expect(JSON.parse(sent[0]).keys).toEqual({ recTier_v1: "EMERALD_PLUS" });
  expect(JSON.parse(sent[1]).keys).toEqual({ a_v1: "1", b_v1: "2", c_v1: "3" });
});

test("reset layout removes the saved order and the hidden widgets", async ({ page }) => {
  await openSettings(page, "app");
  await page.evaluate(() => {
    window.previewRuntime.emit("app-storage-changed", { key: "liveLayout_v1", value: '["live-card"]', sourceId: "backend" });
    window.previewRuntime.emit("app-storage-changed", { key: "liveHidden_v1", value: '["live-skills-card"]', sourceId: "backend" });
  });
  await expect.poll(() => stored(page, "liveLayout_v1")).toBe('["live-card"]');
  await page.locator("#layout-reset").click();
  await expect.poll(() => stored(page, "liveLayout_v1")).toBeNull();
  expect(await stored(page, "liveHidden_v1")).toBeNull();
  const removed = (await callsOf(page, "storage_remove")).map((call) => call.key);
  expect(removed).toEqual(expect.arrayContaining(["liveLayout_v1", "liveHidden_v1"]));
  await expect(page.locator("#layout-reset-status")).toHaveText("Layout reset");
});

test("the technical-details log opens and starts empty", async ({ page }) => {
  // A scenario without a gameflow event: like the old page, the app logs
  // every gameflow phase it hears (`gameflow: MainMenu`).
  await openSettings(page, "app", "overlay-hidden");
  await expect(page.locator("#app-log-details")).not.toHaveAttribute("open", "");
  await expect(page.locator("#log")).toHaveText("");
});

test.describe("first-start onboarding", () => {
  test("shows once with a trapped focus; the region choice reaches the settings picker", async ({ page }) => {
    await bootedApp(page, "onboarding");
    const overlay = page.locator("#onboarding-overlay");
    await expect(overlay).toBeVisible();
    await expect(overlay).toHaveAttribute("aria-modal", "true");
    await expect(overlay).toHaveAttribute("role", "dialog");
    await expect(page.locator("#onboarding-lang")).toBeVisible();
    await expect(page.locator(".onboarding-theme")).toHaveCount(0);
    await expect(page.locator("#onboarding-region")).toBeVisible();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "terminal");
    await expect(page.locator("#onboarding-done")).toBeFocused();

    // Tab at the last stop wraps to the first, Shift+Tab at the first to the last.
    await page.keyboard.press("Tab");
    await expect(page.locator("#onboarding-lang")).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(page.locator("#onboarding-done")).toBeFocused();

    await page.locator("#onboarding-region").selectOption("EUW");
    await expect(page.locator("#rec-region")).toHaveValue("EUW");
    await expect.poll(() => stored(page, "recRegion_v1")).toBe("EUW");

    await page.locator("#onboarding-done").click();
    await expect(overlay).toHaveCount(0);
    await expect.poll(() => stored(page, "onboarded_v1")).toBe("1");

    await page.goto("/?preview=dashboard");
    await expect(page.locator("#app-loading-screen")).toHaveCount(0);
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
  });

  test("a language change inside the dialog retranslates it and the shell", async ({ page }) => {
    await bootedApp(page, "onboarding");
    await expect(page.locator("#onboarding-title")).toHaveText("Welcome to LoL Companion");
    await page.locator("#onboarding-lang").selectOption("de");
    await expect(page.locator("#onboarding-title")).toHaveText("Willkommen bei LoL Companion");
    await expect(page.locator("#onboarding-skip")).toHaveText("Überspringen");
    await expect(page.locator("#onboarding-region-title")).toHaveText("Region");
    await expect.poll(() => stored(page, "uiLang_v1")).toBe("de");
    // The region labels are the plain texts of the picker, in every language.
    await expect(page.locator("#onboarding-region option").first()).toHaveText("Global (All Regions)");
  });

  test("Escape and Skip close it for good and set the key", async ({ page }) => {
    await bootedApp(page, "onboarding");
    await expect(page.locator("#onboarding-overlay")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
    await expect.poll(() => stored(page, "onboarded_v1")).toBe("1");

    await bootedApp(page, "onboarding");
    await page.locator("#onboarding-skip").click();
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
    await expect.poll(() => stored(page, "onboarded_v1")).toBe("1");
  });

  test("focus that slipped behind the dialog is pulled back on the next Tab", async ({ page }) => {
    await bootedApp(page, "onboarding");
    // A click on the backdrop (below the titlebar, beside the card) moves
    // the focus off every stop.
    await page.locator("#onboarding-overlay").click({ position: { x: 4, y: 300 } });
    await expect(page.locator("#onboarding-done")).not.toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.locator("#onboarding-lang")).toBeFocused();
    // The tabs behind the overlay did not take the key.
    await expect(page.locator('.tab[data-tab="live"]')).toHaveAttribute("aria-selected", "true");
  });

  // The dialog traps the keyboard from the whole document: a real focus on
  // the main UI behind it (the rail, the titlebar) is pulled back on Tab and
  // Escape still closes it, as ui/onboarding.js does with its document listener.
  for (const [name, selector] of [
    ["a rail tab", '.tab[data-tab="live"]'],
    ["a titlebar button", "#window-minimize"],
  ]) {
    test(`focus on ${name} behind the dialog is pulled back on Tab`, async ({ page }) => {
      await bootedApp(page, "onboarding");
      await page.locator(selector).focus();
      await expect(page.locator(selector)).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(page.locator("#onboarding-lang")).toBeFocused();
      await page.locator(selector).focus();
      await page.keyboard.press("Shift+Tab");
      await expect(page.locator("#onboarding-lang")).toBeFocused();
      await expect(page.locator("#onboarding-overlay")).toBeVisible();
    });

    test(`Escape closes the dialog while the focus sits on ${name}`, async ({ page }) => {
      await bootedApp(page, "onboarding");
      await page.locator(selector).focus();
      await page.keyboard.press("Escape");
      await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
      await expect.poll(() => stored(page, "onboarded_v1")).toBe("1");
    });
  }

  test("a click on a titlebar surface that holds no focus does not free the keyboard", async ({ page }) => {
    await bootedApp(page, "onboarding");
    // The title text is no focus target, so the click leaves the focus on <body>.
    await page.locator(".window-titlebar-title").click();
    await expect(page.locator("#onboarding-done")).not.toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.locator("#onboarding-lang")).toBeFocused();
    await page.locator(".window-titlebar-title").click();
    await page.keyboard.press("Escape");
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
  });

  // The listener has to cancel Tab and move the focus inside the keydown
  // itself (an answer from Rust comes after the next key), so a synthetic
  // keydown, whose own default does nothing, shows exactly where it cancels
  // and where the focus stands the moment it returns. The expectation is the
  // decision table Rust builds from `settings_model::focus_trap` and the
  // overlay carries as `data-focus-trap` (the table the script is made from):
  // every focus position times both directions, no hand-written case.
  test("the document listener cancels Tab exactly where the dialog steers it", async ({ page }) => {
    await bootedApp(page, "onboarding");
    const keydown = (from, key, shift) =>
      page.evaluate(
        ({ from, key, shift }) => {
          if (from) document.getElementById(from).focus();
          else document.activeElement.blur();
          const cancelled = !document.activeElement.dispatchEvent(
            new KeyboardEvent("keydown", { key, shiftKey: shift, bubbles: true, cancelable: true })
          );
          return { cancelled, focus: document.activeElement.id || null };
        },
        { from, key, shift }
      );
    // The listener arrives with the first message round trip of the page.
    await expect.poll(async () => (await keydown("onboarding-done", "Tab", false)).cancelled).toBe(true);

    const table = JSON.parse(await page.locator("#onboarding-overlay").getAttribute("data-focus-trap"));
    expect(table.stops).toHaveLength(4);
    // Slot 0 is the focus outside the stops (<body>), slot n + 1 the stop n.
    const positions = [null, ...table.stops];
    expect(table.tab).toHaveLength(positions.length);
    expect(table.shift).toHaveLength(positions.length);
    for (const [slot, from] of positions.entries()) {
      for (const shift of [false, true]) {
        const target = table[shift ? "shift" : "tab"][slot];
        const expected =
          target === null ? { cancelled: false, focus: from } : { cancelled: true, focus: table.stops[target] };
        const label = `${from ?? "body"} ${shift ? "Shift+" : ""}Tab`;
        expect(await keydown(from, "Tab", shift), label).toEqual(expected);
      }
    }

    // Other keys are no business of the dialog (the digits of the page still
    // route, see below); Escape is.
    expect(await keydown("onboarding-region", "ArrowDown", false)).toEqual({
      cancelled: false,
      focus: "onboarding-region",
    });
    expect((await keydown(null, "Escape", false)).cancelled).toBe(true);
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
  });

  // Two Tabs typed before any answer can come back each start from the result
  // of the one before. Both keydowns are dispatched in one task, and a Tab the
  // listener leaves alone moves the focus by one stop, as the browser would.
  for (const [name, from, shift, first, second] of [
    ["Tab from the last stop", "onboarding-done", false, "onboarding-lang", "onboarding-region"],
    ["Shift+Tab from the first stop", "onboarding-lang", true, "onboarding-done", "onboarding-skip"],
  ]) {
    test(`two ${name} typed back to back land on the second stop`, async ({ page }) => {
      await bootedApp(page, "onboarding");
      const twice = () =>
        page.evaluate(
          ({ from, shift }) => {
            const stops = ["onboarding-lang", "onboarding-region", "onboarding-skip", "onboarding-done"];
            document.getElementById(from).focus();
            return [0, 1].map(() => {
              const cancelled = !document.activeElement.dispatchEvent(
                new KeyboardEvent("keydown", { key: "Tab", shiftKey: shift, bubbles: true, cancelable: true })
              );
              if (!cancelled) {
                const index = stops.indexOf(document.activeElement.id) + (shift ? -1 : 1);
                document.getElementById(stops[index] ?? "")?.focus();
              }
              return document.activeElement.id;
            });
          },
          { from, shift }
        );
      // The listener arrives with the first message round trip of the page.
      await expect.poll(async () => (await twice())[0]).toBe(first);
      expect(await twice()).toEqual([first, second]);
      // No late answer pulls the focus off the second stop.
      await page.waitForTimeout(300);
      await expect(page.locator(`#${second}`)).toBeFocused();
    });
  }

  test("closing the dialog takes the document listener away", async ({ page }) => {
    await bootedApp(page, "onboarding");
    await expect.poll(() => page.evaluate(() => typeof window.__companionOnboardingTrap)).toBe("function");
    await page.locator("#onboarding-skip").click();
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => window.__companionOnboardingTrap === undefined)).toBe(true);
    const cancelled = await page.evaluate(() =>
      ["Tab", "Escape"].map(
        (key) => !document.body.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }))
      )
    );
    expect(cancelled).toEqual([false, false]);
  });

  // ui/tab-router.js listens on the document and does not know the dialog, so a
  // digit on a dialog button still routes the rail, and the trap then catches
  // the focus that moved behind the dialog.
  test("a digit on Done routes the rail like the old UI; Tab and Escape still belong to the dialog", async ({ page }) => {
    await bootedApp(page, "onboarding");
    await expect(page.locator("#onboarding-done")).toBeFocused();
    await page.keyboard.press("2");
    await expect(page.locator('.tab[data-tab="recs"]')).toHaveAttribute("aria-selected", "true");
    await expect(page.locator('.tab[data-tab="recs"]')).toBeFocused();
    await expect(page.locator("#onboarding-overlay")).toBeVisible();

    await page.keyboard.press("Tab");
    await expect(page.locator("#onboarding-lang")).toBeFocused();

    await page.locator("#onboarding-done").focus();
    await page.keyboard.press("3");
    await expect(page.locator('.tab[data-tab="builds"]')).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
    await expect.poll(() => stored(page, "onboarded_v1")).toBe("1");
  });

  test("a stored onboarded_v1 never shows the dialog", async ({ page }) => {
    await bootedApp(page, "dashboard");
    await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
  });
});
