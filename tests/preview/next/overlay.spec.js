import { expect, test } from "@playwright/test";

// The overlay settings of the Dioxus app against the preview mock: what the
// cards write, which commands they run and how they follow the backend. The
// cases of the old UI (settings-previews, fullscreen-card, overlay-control)
// run beside this file through the parity manifest; these cover what the
// Dioxus build adds or does differently: the write queue behind every
// switch, the polled keys, the live-page switches and the
// calibration proposal. The file runs inside the manifest-registered project
// family "app".

async function openOverlay(page, scenario = "dashboard") {
  await page.goto(`/?preview=${scenario}&pet=off`);
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
  // The cards are bound once the master state is known.
  await expect(page.locator("#overlay-master-toggle")).toBeEnabled();
}

const stored = (page, key) => page.evaluate((name) => AppStorage.getItem(name), key);
// The jungle config is written by the backend, so it is read from the backend's store, not the page's mirror.
const backendStored = (page, key) =>
  page.evaluate(async (name) => (await window.__TAURI__.core.invoke("storage_initialize", {}))[name] ?? null, key);

const callsOf = (page, command) =>
  page.evaluate(
    (name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args),
    command
  );

test("a switch whose write fails keeps its confirmed state and shows the failure until the next good write", async ({ page }) => {
  await openOverlay(page);
  const toggle = page.locator("#timers-toggle");
  await expect(toggle).toBeChecked();
  await page.evaluate(() => window.previewRuntime.setCommandFailure("storage_set", "disk full"));
  await toggle.click();
  await expect(page.locator("#overlay-card-timers-status")).toHaveText("Enabled — Could not save this setting.");
  await expect(toggle).toBeChecked();
  await expect(toggle).toBeEnabled();
  await expect(page.locator("#overlay-card-timers")).toHaveAttribute("data-error", "true");
  expect(await stored(page, "timers_v1")).toBeNull();
  await page.evaluate(() => window.previewRuntime.setCommandFailure("storage_set", null));
  await toggle.click();
  await expect(page.locator("#overlay-card-timers-status")).toHaveText("Disabled");
  await expect(toggle).not.toBeChecked();
  expect(await stored(page, "timers_v1")).toBe("0");
  await expect(page.locator("#overlay-card-timers")).toHaveAttribute("data-error", "false");
});

test("a switch locks while its write runs and takes the confirmed value afterwards", async ({ page }) => {
  await openOverlay(page);
  await page.evaluate(() => window.previewRuntime.setCommandDelay("storage_set", 1500));
  const toggle = page.locator("#skills-toggle");
  await toggle.click();
  await expect(toggle).toBeDisabled();
  await expect(toggle).toHaveAttribute("aria-busy", "true");
  await expect(page.locator("#overlay-card-skills-status")).toContainText("Saving");
  await expect(toggle).toBeEnabled();
  await expect(toggle).not.toBeChecked();
  await expect(page.locator("#overlay-card-skills-status")).toHaveText("Disabled");
});

test("hold rows and hotkeys write their keys and hand the polled keys to the backend", async ({ page }) => {
  await openOverlay(page);
  await expect.poll(() => callsOf(page, "set_monitored_keys")).toEqual([{ keys: ["Tab"] }]);
  await page.locator("#overlay-card-timers-customize").click();
  const row = page.locator('#overlay-card-timers-details .hold-row');
  await row.locator(".hold-key").selectOption("V");
  await expect.poll(() => stored(page, "overlayHold_v1")).toBe('{"timers":{"mode":"hold","key":"V"}}');
  await expect.poll(() => callsOf(page, "set_monitored_keys")).toEqual([{ keys: ["Tab"] }, { keys: ["Tab", "V"] }]);
  await row.locator(".hold-mode").selectOption("always");
  await expect(row.locator(".hold-key")).toBeDisabled();
  await page.locator("#build-hotkey-previous").selectOption("F5");
  await expect.poll(() => stored(page, "buildHotkeys_v1")).toBe('{"previous":"F5","next":""}');
  await expect(page.locator("#build-hotkeys-status")).toHaveText(/Hotkeys saved/);
  await expect.poll(() => callsOf(page, "set_monitored_keys").then((calls) => calls.at(-1))).toEqual({ keys: ["Tab", "F5"] });
  // The same key twice clears the other direction.
  await page.locator("#build-hotkey-next").selectOption("F5");
  await expect(page.locator("#build-hotkeys-status")).toHaveText(/different key/);
  await expect(page.locator("#build-hotkey-previous")).toHaveValue("");
  await expect(page.locator("#build-hotkey-next")).toHaveValue("F5");
});

test("the opacity slider writes overlayOpacity_v1 and the preview follows it", async ({ page }) => {
  await openOverlay(page);
  await page.locator("#overlay-card-items-customize").click();
  await expect(page.locator("#ov-alpha-val")).toHaveText("55");
  await page.locator("#ov-alpha").fill("75");
  await expect.poll(() => stored(page, "overlayOpacity_v1")).toBe("75");
  await expect(page.locator("#ov-alpha-val")).toHaveText("75");
  await expect(page.locator("#overlay-inline-preview .ov-prev-note")).toContainText("75%");
  await expect(page.locator("#overlay-inline-preview")).toHaveAttribute("style", /rgba\(0, 0, 0, 0\.75\)/);
  await page.locator("#ov-alpha").fill("55");
});

test("the master off cancels preview and move, keeps the module choices and survives the checklist", async ({ page }) => {
  await openOverlay(page);
  await page.locator("#timers-toggle").uncheck();
  await expect(page.locator("#overlay-card-timers-status")).toHaveText("Disabled");
  await expect(page.locator("#overlay-preflight-modules")).toContainText("5 overlay modules enabled");
  await page.locator("#ov-move").click();
  await expect(page.locator("#ov-move")).toHaveText("Save position");
  await page.locator("#overlay-master-toggle").uncheck();
  await expect(page.locator("#overlay-master-status")).toContainText("Overlays off");
  await expect(page.locator("#ov-move")).toHaveText("Move overlay");
  await expect(page.locator("#ov-move")).toBeDisabled();
  await expect(page.locator("#overlay-preflight-result")).toHaveText(/WILL NOT SHOW/i);
  // The choice stays saved.
  expect(await stored(page, "timers_v1")).toBe("0");
  await page.locator("#overlay-master-toggle").check();
  await expect(page.locator("#ov-move")).toBeEnabled();
});

const MODULE_KEYS = ["skills_v1", "mayhemTier_v1", "overlayHold_v1"];

test("the master off disables preview and move, keeps every stored choice and stays off after a reload", async ({ page }) => {
  await openOverlay(page);
  await page.locator("#skills-toggle").uncheck();
  await expect.poll(() => stored(page, "skills_v1")).toBe("0");
  const choices = await page.evaluate((keys) => keys.map((key) => AppStorage.getItem(key)), MODULE_KEYS);
  await page.locator("#overlay-master-toggle").uncheck();
  await expect(page.locator("#overlay-master-status")).toContainText("Overlays off");
  await expect(page.locator("#ov-preview")).toBeDisabled();
  await expect(page.locator("#ov-move")).toBeDisabled();
  await expect(page.locator("#skills-toggle")).not.toBeChecked();
  expect(await page.evaluate((keys) => keys.map((key) => AppStorage.getItem(key)), MODULE_KEYS)).toEqual(choices);
  // A stale "on" announcement from the same window never turns it back on.
  await page.evaluate(() => previewRuntime.emit("overlay-control", { enabled: true, revision: 0 }));
  await expect(page.locator("#overlay-master-toggle")).not.toBeChecked();
  await page.reload();
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
  await expect(page.locator("#overlay-master-toggle")).not.toBeChecked();
  await expect(page.locator("#overlay-master-status")).toContainText("Overlays off");
  await page.locator("#overlay-master-toggle").check();
  await expect(page.locator("#overlay-master-toggle")).toBeChecked();
  await expect(page.locator("#ov-move")).toBeEnabled();
});

test("a delayed initial snapshot cannot overwrite a newer off event", async ({ page }) => {
  await page.goto("/?preview=dashboard&pet=off&overlaySnapshotDelay=5000");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await page.locator('.tab[data-tab="settings"]').click();
  await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
  // The state is unknown until the answer arrives.
  await expect(page.locator("#overlay-master-toggle")).toBeDisabled();
  await page.evaluate(() => previewRuntime.invoke("set_overlay_control", { enabled: false }));
  await expect(page.locator("#overlay-master-status")).toContainText("Overlays off");
  await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 5500)));
  // The delayed answer carries the older revision and was dropped.
  await expect(page.locator("#overlay-master-toggle")).not.toBeChecked();
  await expect(page.locator("#overlay-master-toggle")).toBeEnabled();
  await expect(page.locator("#overlay-master-status")).toContainText("Overlays off");
  await expect(page.locator("#ov-preview")).toBeDisabled();
  await expect(page.locator("#ov-move")).toBeDisabled();
});

test("master off leaves the live-page switches of the loading screen usable", async ({ page }) => {
  await openOverlay(page, "loading-live");
  await page.evaluate(() => previewRuntime.invoke("set_overlay_control", { enabled: false }));
  await expect(page.locator("#overlay-master-toggle")).not.toBeChecked();
  await expect(page.locator("#ls-live-toggle")).toBeEnabled();
  await expect(page.locator("#ls-live-toggle")).toBeChecked();
});

test("without an open build target the preview is a sample and the diagram buttons are off", async ({ page }) => {
  await openOverlay(page);
  const preview = page.locator("#overlay-inline-preview");
  await expect(preview.locator(".ov-prev-name")).toHaveText("Sample build target");
  await expect(preview.locator(".ov-prev-total")).toHaveCount(0);
  await expect(page.locator("#hk-cycle-prev")).toBeDisabled();
  await expect(page.locator("#hk-cycle-next")).toBeDisabled();
  await expect(page.locator("#build-hotkeys-status")).toHaveText("No open item target is available in the active build.");
  await expect(page.locator(".hk-chain")).toHaveText(/Infinity Edge/);
});

test("the preview shows the real build target and the diagram buttons cycle a preview-only target through the build", async ({ page }) => {
  await openOverlay(page, "ingame-gold-short");
  const preview = page.locator("#overlay-inline-preview");
  await expect(preview.locator(".ov-prev-total")).toBeAttached();
  const chips = page.locator(".hk-chain .hk-chain-item");
  await expect(chips).toHaveCount(3);
  await expect(page.locator("#hk-cycle-next")).toBeEnabled();
  const names = await chips.locator(".hk-chain-name").allTextContents();
  const current = () => preview.locator(".ov-prev-name").textContent();
  const marked = () => page.locator(".hk-chain-item.on .hk-chain-name").textContent();
  const first = await current();
  expect(names).toContain(first);
  expect(await marked()).toBe(first);
  // The note names the favourite build of the pick and the star prefix.
  await expect(preview.locator(".ov-prev-note")).toContainText("Preview Build");
  await expect(preview.locator(".live-component-row .live-component").first()).toBeAttached();

  // Forward through the whole chain and back to the start.
  const seen = [first];
  for (let step = 0; step < names.length; step++) {
    await page.locator("#hk-cycle-next").click();
    await expect.poll(current).not.toBe(seen[seen.length - 1]);
    seen.push(await current());
    expect(await marked()).toBe(seen[seen.length - 1]);
    await expect(page.locator(".hk-example")).toContainText(seen[seen.length - 1]);
  }
  expect(seen.at(-1)).toBe(first);
  expect(new Set(seen).size).toBe(names.length);
  await expect(preview).toHaveAttribute("data-preview-target", /^\d+$/);
  await page.locator("#hk-cycle-prev").click();
  await expect.poll(current).toBe(seen.at(-2));

  // A preview changes neither the live target nor anything stored.
  expect(await stored(page, "flexTarget_v1")).toBeNull();
  expect(await stored(page, "targetMode_v1")).toBeNull();
  // The opacity redraws the preview box with the real target again; the
  // diagram keeps the chain.
  await page.locator("#overlay-card-items-customize").click();
  await page.locator("#ov-alpha").fill("80");
  await expect(preview.locator(".ov-prev-note")).toContainText("80%");
  await expect(page.locator(".hk-chain-item.on")).toHaveCount(1);
});

test("the next live snapshot of the game replaces a preview-only target, even an identical one", async ({ page }) => {
  await openOverlay(page, "ingame-gold-short");
  const preview = page.locator("#overlay-inline-preview");
  await expect(preview.locator(".ov-prev-total")).toBeAttached();
  const current = () => preview.locator(".ov-prev-name").textContent();
  const real = await current();
  await page.locator("#hk-cycle-next").click();
  await expect.poll(current).not.toBe(real);
  await expect(preview).toHaveAttribute("data-preview-target", /^\d+$/);
  // The scenario's own snapshot once more: nothing in it is new.
  await page.evaluate(() => {
    const live = __LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-gold-short"].find(([event]) => event === "live")[1];
    previewRuntime.emit("live", structuredClone(live));
  });
  await expect.poll(current).toBe(real);
  await expect(page.locator(".hk-chain-item.on .hk-chain-name")).toHaveText(real);
});

test("the augment switch hands the stored value to the capture backend", async ({ page }) => {
  await openOverlay(page);
  await expect.poll(() => callsOf(page, "set_augment_overlay_enabled")).toEqual([{ enabled: false }]);
  await page.locator("#mayhem-toggle").check();
  await expect.poll(() => stored(page, "mayhemTier_v1")).toBe("1");
  await expect.poll(() => callsOf(page, "set_augment_overlay_enabled")).toEqual([{ enabled: false }, { enabled: true }]);
  await expect(page.locator("#overlay-card-augments-status")).toHaveText("Enabled");
  // A refusal takes the stored value back and shows the failure.
  await page.evaluate(() => window.previewRuntime.setCommandFailure("set_augment_overlay_enabled", "capture denied"));
  await page.locator("#mayhem-toggle").click();
  await expect(page.locator("#overlay-card-augments-status")).toHaveText("Enabled — Could not save this setting.");
  await expect.poll(() => stored(page, "mayhemTier_v1")).toBe("1");
  await page.evaluate(() => window.previewRuntime.setCommandFailure("set_augment_overlay_enabled", null));
});

test("the live page switches run their commands and live-only follows the live page", async ({ page }) => {
  await openOverlay(page, "loading-live");
  await page.locator("#overlay-card-loadscreen-customize").click();
  const live = page.locator("#ls-live-toggle");
  const only = page.locator("#ls-live-only-toggle");
  await expect(live).toBeChecked();
  await expect(only).not.toBeChecked();
  await only.check();
  await expect(only).toBeChecked();
  expect(await callsOf(page, "set_loadscreen_live_only_enabled")).toEqual([{ enable: true }]);
  await live.uncheck();
  await expect(live).not.toBeChecked();
  await expect(only).not.toBeChecked();
  await expect(only).toBeDisabled();
  expect(await callsOf(page, "set_loadscreen_live_enabled")).toEqual([{ enable: false }]);
  // The window switch is its own command.
  await page.locator("#ls-toggle").uncheck();
  await expect(page.locator("#overlay-card-loadscreen-status")).toHaveText("Disabled");
  expect(await callsOf(page, "set_loadscreen_enabled")).toEqual([{ enable: false }]);
});

test("the relic card follows the snapshots of the backend and its switch only asks the command", async ({ page }) => {
  await openOverlay(page);
  await expect(page.locator("#overlay-card-aram-heal-status")).toHaveText("Disabled");
  await page.locator("#relic-enabled").check();
  await expect(page.locator("#overlay-card-aram-heal-status")).toHaveText("Enabled");
  expect(await callsOf(page, "set_relic_tracker_enabled")).toEqual([{ enabled: true }]);
  await page.locator("#overlay-card-aram-heal-customize").click();
  await expect(page.locator("#relic-status")).toHaveText("Waiting for a supported match");
  await page.evaluate(() => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.w2.relicDefault();
    snapshot.revision = 40;
    snapshot.status = "needs_calibration";
    previewRuntime.relic.set(snapshot);
  });
  await expect(page.locator("#relic-status")).toContainText("calibration");
});

test("a calibration is only proposed by the detection and written when the user confirms it", async ({ page }) => {
  await openOverlay(page, "ingame-jungler");
  await page.locator("#overlay-card-jungler-customize").click();
  await expect(page.locator("#jungle-enabled")).toBeChecked();
  const detect = page.locator("#jungle-detect");
  await expect(detect).toBeEnabled();
  await detect.click();
  await expect(page.locator("#jungle-proposal")).toBeVisible();
  await expect(page.locator("#jungle-proposal-text")).toContainText("1520");
  expect(await stored(page, "minimapCalibration_v1")).toBeNull();
  await page.locator("#jungle-discard").click();
  await expect(page.locator("#jungle-proposal")).toBeHidden();
  expect(await stored(page, "minimapCalibration_v1")).toBeNull();
  await detect.click();
  await expect(page.locator("#jungle-confirm")).toBeEnabled();
  await page.locator("#jungle-confirm").click();
  await expect.poll(() => stored(page, "minimapCalibration_v1")).toContain('"rect":{"x":1520,"y":680,"width":380,"height":380}');
  await expect(page.locator("#jungle-calibration-status")).toContainText("saved");
});

test("the jungle minute limit is confirmed by the backend and can return to the whole game", async ({ page }) => {
  await openOverlay(page, "ingame-jungler");
  await page.locator("#overlay-card-jungler-customize").click();
  const until = page.locator("#jungle-active-until");
  await expect(until).toBeEnabled();
  await expect(until).toHaveValue("");
  await until.selectOption("15");
  await expect.poll(() => callsOf(page, "set_jungle_tracker_config").then((calls) => calls.at(-1)?.config.activeUntilMinute)).toBe(15);
  await expect.poll(() => backendStored(page, "jungleTracker_v1").then((value) => JSON.parse(value)?.activeUntilMinute)).toBe(15);
  await expect(until).toHaveValue("15");
  await until.selectOption("");
  await expect.poll(() => callsOf(page, "set_jungle_tracker_config").then((calls) => calls.at(-1)?.config.activeUntilMinute)).toBeUndefined();
  await expect.poll(() => backendStored(page, "jungleTracker_v1").then((value) => JSON.parse(value)?.activeUntilMinute)).toBeUndefined();
  await expect(until).toHaveValue("");
});

test("the spoken callout slider follows what the webview can speak", async ({ page }) => {
  await openOverlay(page, "ingame-jungler");
  await page.locator("#overlay-card-jungler-customize").click();
  await expect(page.locator("#jungle-callouts")).toBeChecked();
  await expect(page.locator("#jungle-lost-after")).toBeEnabled();
  await expect(page.locator("#jungle-callouts-status")).toHaveText("");

  // A webview without speech synthesis: the hint shows and the slider stays locked.
  const mute = await page.context().newPage();
  await mute.addInitScript(() => {
    Object.defineProperty(window, "speechSynthesis", { value: undefined, configurable: true });
  });
  await openOverlay(mute, "ingame-jungler");
  await mute.locator("#overlay-card-jungler-customize").click();
  await expect(mute.locator("#jungle-callouts")).toBeChecked();
  await expect(mute.locator("#jungle-callouts-status")).toContainText("speech voice");
  await expect(mute.locator("#jungle-lost-after")).toBeDisabled();
});

test("the search counts the thirteen overlay cards and filters the hidden detail text", async ({ page }) => {
  await openOverlay(page);
  const search = page.locator("#settings-search");
  await search.fill("zzzz-no-match");
  await expect(page.locator("#settings-search-status")).toHaveText("No matches in this section");
  await search.fill("Opacity");
  await expect(page.locator("#settings-search-status")).toHaveText("1 of 13 cards match");
  await expect(page.locator("#overlay-globals")).toBeVisible();
  await expect(page.locator("#overlay-card-grid > .overlay-card:not([hidden])")).toHaveCount(0);
  await page.locator("#settings-search-clear").click();
  await expect(page.locator("#overlay-card-grid > .overlay-card:not([hidden])")).toHaveCount(12);
});
