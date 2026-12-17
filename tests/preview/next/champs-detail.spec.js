import { DICTIONARY, bootedApp, expect, expectInViewport, expectStableScreenshot, invokeCalls as callsOf, setMode, setUiLang, test } from "../live-suite.fixture.js";

// The right column of the Champs tab of the Dioxus app against the preview
// mock: the continuous champion page with its jump anchors, the visibility per
// mode and per element, the actions (Auto-Import, save as build, Live, overlay
// settings), the ProBuilds rows and the language switch. The race cases carry
// over the champion-page cases of context-repair.spec.js: every load carries a
// sequence number, and an answer of a load that a newer champion, mode or
// region replaced never renders, whether it succeeded or failed. The old cases
// reach into `LolData` internals of the old UI (load, version, scope
// containers); here the commands themselves are held at the IPC boundary. The
// file runs inside the manifest-registered project family "app".

// Holds the requests of the listed commands until the test settles them.
// Installed before the mock bridge exists, so the boot requests can be held
// too; `window.__hold.commands` can change at any time. `storage` joins the
// storage snapshot the app boots with.
async function holdCommands(page, commands = [], storage = {}) {
  await page.addInitScript(({ initial, storage }) => {
    const hold = { commands: new Set(initial), pending: [] };
    window.__hold = hold;
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = (command, args) => {
          if (command === "storage_initialize") return Promise.resolve(invoke(command, args)).then((snapshot) => ({ ...snapshot, ...storage }));
          if (!hold.commands.has(command)) return invoke(command, args);
          return new Promise((resolve, reject) =>
            hold.pending.push({
              command,
              args: structuredClone(args ?? {}),
              released: false,
              answer: () => invoke(command, args),
              resolve,
              reject,
            })
          );
        };
        installed = value;
      },
    });
  }, { initial: commands, storage });
}

const setHeld = (page, commands) => page.evaluate((list) => (window.__hold.commands = new Set(list)), commands);

const heldCount = (page, command, match = {}) =>
  page.evaluate(
    ({ command, match }) =>
      window.__hold.pending.filter(
        (entry) => !entry.released && entry.command === command && Object.entries(match).every(([key, value]) => entry.args[key] === value)
      ).length,
    { command, match }
  );

// Settles the held requests of `command` whose args carry `match`: with the
// mock's answer, the answer changed by `patch`, or a rejection with `fail`.
async function settle(page, command, match = {}, { fail = null, patch = null } = {}) {
  await expect.poll(() => heldCount(page, command, match)).toBeGreaterThan(0);
  await page.evaluate(
    async ({ command, match, fail, patch }) => {
      const change = patch ? new Function("value", `return (${patch})(value);`) : (value) => value;
      const entries = window.__hold.pending.filter(
        (entry) => !entry.released && entry.command === command && Object.entries(match).every(([key, value]) => entry.args[key] === value)
      );
      for (const entry of entries) {
        entry.released = true;
        if (fail) entry.reject(fail);
        else entry.resolve(change(structuredClone(await entry.answer())));
      }
      // The answer's microtasks and the paint after them, not a guessed delay.
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    },
    { command, match, fail, patch: patch?.toString() ?? null }
  );
}

const stored = (page, key) =>
  page.evaluate(async (name) => (await window.__TAURI__.core.invoke("storage_initialize", {}))[name] ?? null, key);

async function openRecommendations(page, scenario = "champ-select-ahri") {
  // The pet is an ambient overlay on every page; keeping it out makes these
  // snapshots about the champion page and stable when its pose loop lands.
  await bootedApp(page, `${scenario}&pet=off`);
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#build-view-recommendations")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#build-recommendations")).toBeVisible();
}

async function showChampionDetails(page) {
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await page.locator("#champs-view-details").click();
  await expect(page.locator("#champs-view-details")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#champion-details-panel")).toBeVisible();
}

async function pick(page, name) {
  await page.locator("#rec-champ").fill(name);
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: name }).first().click();
  await expect(page.locator("#rec-champion-name")).toHaveText(name);
}

async function openPage(page, name = "Ahri", scenario) {
  await openRecommendations(page, scenario);
  await pick(page, name);
  await expect(page.locator("#rec-content")).toBeVisible();
}

// The client switches its locale the way the language switch does it.
const emitGermanLocale = (page) => page.evaluate(() => window.previewRuntime.emit("locale", { locale: "de_DE" }));

// Another window of the app stores the region (`app-storage-changed`).
const syncRegionFromOtherWindow = (page) =>
  page.evaluate(() =>
    window.previewRuntime.emit("app-storage-changed", { key: "recRegion_v1", value: "KR", sourceId: "context-repair-other-window" })
  );

const shownChampion = (page) => page.evaluate(() => window.lastRec?.championId ?? null);

test("the champion page is one continuous page; the anchors scroll and only Trends swaps the panel", async ({ page }) => {
  // The anchors scroll smoothly unless the user asks for reduced motion; the
  // screenshot at the end needs the scroll to have arrived, not a frame of it.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await openPage(page);
  for (const selector of ["#sec-runes", "#rec-spells", "#rec-variants-sec", "#rec-starter", "#rec-completed", "#rec-probuilds"]) {
    await expect(page.locator(selector)).toBeVisible();
  }
  const [runesY, probuildsY] = await page.evaluate(() =>
    ["sec-runes", "rec-probuilds"].map((id) => document.getElementById(id).getBoundingClientRect().y)
  );
  expect(runesY).toBeLessThan(probuildsY);
  await expect(page.locator("#sec-matchups")).toHaveCount(0);
  const nav = page.locator("#champion-detail-tabs");
  await expect(nav).toHaveAttribute("aria-label", "Champion detail sections");
  await expect(nav.locator(".inner-tab")).toHaveText(["Builds", "Runes"]);
  await page.locator("#champion-view-runes").click();
  await expectInViewport(page, "#sec-runes");
  await expect(page.locator("#champion-view-runes")).toHaveAttribute("aria-controls", "sec-runes");
  await page.locator("#champion-view-build").click();
  await expectInViewport(page, "#champion-build-panel");

  await showChampionDetails(page);
  await expect(page.locator("#rec-champion-name")).toHaveText("Ahri");
  await expect(nav.locator(".inner-tab")).toHaveText(["Builds", "Matchups", "Trends"]);
  await expect(page.locator("#sec-runes")).toHaveCount(0);
  await page.locator("#champion-view-matchups").click();
  await expectInViewport(page, "#sec-matchups");
  await expect(page.locator("#champion-view-matchups")).toHaveAttribute("aria-current", "page");
  await expect(page.locator("#champion-view-build")).not.toHaveAttribute("aria-current", "page");
  await page.locator("#champion-view-trends").click();
  await expect(page.locator("#champion-matchups-panel")).toBeHidden();
  // The preview mock has no trend series; next/trends.spec.js covers charts.
  await expect(page.locator("#champion-trends-panel")).not.toHaveAttribute("hidden");
  await expect(page.locator("#champion-trends-content .trends-state.unavailable")).toBeVisible();
  await expect(page.locator("#champion-view-trends")).toHaveAttribute("aria-expanded", "true");
  await page.locator("#champion-view-matchups").click();
  await expectInViewport(page, "#sec-matchups");
  await expect(page.locator("#champion-matchups-panel")).toBeVisible();
  await expect(page.locator("#champion-trends-panel")).toHaveAttribute("hidden");
  await expect(page.locator("#champion-view-trends")).toHaveAttribute("aria-expanded", "false");
  await page.locator("#champion-view-trends").click();
  await expect(page.locator("#champion-matchups-panel")).toBeHidden();
  await page.locator("#champion-view-build").click();
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await expect(page.locator("#rec-champion-name")).toHaveText("Ahri");
  await expect(page.locator("#champion-build-panel")).toBeVisible();
  await expect(page.locator("#sec-runes")).toBeVisible();

  await expectStableScreenshot(page, "champs-continuous-ahri.png");
});

test("the head names the champion, and the variants, spells and items follow the recommendation", async ({ page }) => {
  await openPage(page);
  await expect(page.locator("#rec-champion-head")).toBeVisible();
  await expect(page.locator("#rec-champion-icon")).toHaveAttribute("src", /\/img\/champion\/Ahri\.png$/);
  const variants = page.locator("#rec-variants-list .build-variant");
  await expect(variants).toHaveCount(2);
  await expect(page.locator("#rec-variants-list .build-variant-name")).toHaveText(["Build 1", "Build 2"]);
  await expect(variants.first()).toHaveAttribute("aria-pressed", "true");
  await variants.nth(1).click();
  await expect(variants.nth(1)).toHaveAttribute("aria-pressed", "true");
  await expect(variants.first()).toHaveAttribute("aria-pressed", "false");
  await expect(variants.nth(1)).toHaveClass(/primary/);
  await expect(page.locator("#rec-spells img")).not.toHaveCount(0);
  await expect(page.locator('#rec-starter img[src$="/1052.png"]')).not.toHaveCount(0);
  await expect(page.locator("#rec-act-save")).toBeVisible();
  await expect(page.locator("#rec-content img[src='']")).toHaveCount(0);
});

test("ARAM, Mayhem and Arena show what their sources carry and hide the rest", async ({ page }) => {
  await openPage(page);
  const variants = page.locator("#rec-variants-list .build-variant");
  await setMode(page, "aram");
  await expect(page.locator("body")).toHaveAttribute("data-mode", "aram");
  await expect(page.locator("#sec-runes")).toBeHidden();
  await expect(variants).toHaveCount(4);
  await expect(page.locator("#rec-variants-list .build-variant-name")).toHaveText(["Build 1", "Build 2", "Build 3", "Build 4"]);
  await expect(page.locator("#rec-variants-list .arrow")).not.toHaveCount(0);
  await expect(page.locator('.rec-section[data-elem="probuilds"]')).toBeHidden();
  await expect(page.locator("#champion-view-runes")).toHaveText("Variants");
  await expect(page.locator("#champion-view-runes")).toHaveAttribute("aria-controls", "rec-variants-sec");
  await showChampionDetails(page);
  await expect(page.locator("#champion-view-matchups")).toBeHidden();
  await page.locator("#champion-view-build").click();
  await expect(page.locator("#build-recommendations")).toBeVisible();

  await setMode(page, "mayhem");
  await expect(variants).toHaveCount(0);
  await expect(page.locator("#sec-runes")).toBeHidden();
  for (const elem of ["variants", "starter", "spells", "skills"]) {
    await expect(page.locator(`.rec-section[data-elem="${elem}"]`)).toBeHidden();
  }
  for (const selector of ["#rec-variants-list", "#rec-starter", "#rec-spells", "#rec-skills"]) {
    await expect(page.locator(selector)).toBeEmpty();
  }
  await expect(page.locator("#rec-completed .rec-item-tier-heading .tier-badge")).toHaveText(["S", "B"]);
  await expect(page.locator("#rec-completed .settings-hint")).toContainText("not purchase frequency or a build order");
  await expect(page.locator("#rec-completed .arrow")).toHaveCount(0);
  await expect(page.locator("#rec-act-save")).toBeHidden();
  await expect(page.locator("#rec-adopt")).toBeHidden();

  await setMode(page, "arena");
  await expect(variants).toHaveCount(4);
  await expect(page.locator('#rec-completed img[src*="447100"]')).toHaveCount(1);
  await expect(page.locator("#rec-act-save")).toBeVisible();

  await setMode(page, "rift");
  await expect(variants).toHaveCount(2);
  await expect(page.locator("#sec-runes")).toBeVisible();
  await expect(page.locator("#champion-view-runes")).toHaveText("Runes");
  await expect(page.locator('.rec-section[data-elem="probuilds"]')).toBeVisible();
});

test("Nautilus' skill order shows the four ability icons of the manifest", async ({ page }) => {
  await openPage(page, "Nautilus", "champ-select-nautilus");
  const heads = page.locator("#rec-skills .loadout-skill-grid .g-head:not(.champ)");
  await expect(heads).toHaveCount(4);
  await expect
    .poll(() => heads.evaluateAll((images) => images.map((image) => ({ file: new URL(image.src).pathname.split("/").pop(), width: image.naturalWidth }))))
    .toEqual([
      { file: "NautilusAnchorDrag.png", width: 1 },
      { file: "NautilusPiercingGaze.png", width: 1 },
      { file: "NautilusSplashZone.png", width: 1 },
      { file: "NautilusGrandLine.png", width: 1 },
    ]);
});

test("the shared champion chain asks recommendation and ProBuilds once", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations", "fetch_probuilds"]);
  // No live pick: count the shared browse chain, not a simultaneous live request.
  await openRecommendations(page, "disconnected");
  await pick(page, "Ahri");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { championId: 103 })).toBe(1);
  await settle(page, "fetch_recommendations", { championId: 103 });
  await expect.poll(() => heldCount(page, "fetch_probuilds", { championId: 103 })).toBe(1);
  await expect(page.locator("#rec-probuilds .state-card--loading")).toBeVisible();
  await settle(page, "fetch_probuilds", { championId: 103 });
  await expect(page.locator("#rec-probuilds .pb-row")).toHaveCount(15);
  expect((await callsOf(page, "fetch_recommendations")).filter((args) => args.championId === 103)).toHaveLength(1);
  expect((await callsOf(page, "fetch_probuilds")).filter((args) => args.championId === 103)).toHaveLength(1);
});

test("a late answer of an earlier champion never replaces the shown one, whether it succeeds or fails", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await pick(page, "Ahri");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { championId: 103 })).toBeGreaterThan(0);
  await pick(page, "Jinx");
  await settle(page, "fetch_recommendations", { championId: 222 });
  await expect(page.locator("#rec-content")).toBeVisible();
  expect(await shownChampion(page)).toBe(222);
  await settle(page, "fetch_recommendations", { championId: 103 });
  await expect(page.locator("#rec-champion-name")).toHaveText("Jinx");
  expect(await shownChampion(page)).toBe(222);

  // A failing late answer shows no error card over the shown champion either.
  await pick(page, "Ahri");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { championId: 103 })).toBeGreaterThan(0);
  await pick(page, "Jinx");
  await settle(page, "fetch_recommendations", { championId: 222 });
  await settle(page, "fetch_recommendations", { championId: 103 }, { fail: "provider down" });
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-empty")).toBeHidden();
  await expect(page.locator("#rec-empty .state-card--error")).toHaveCount(0);
  expect(await shownChampion(page)).toBe(222);
});

test("a mode switch drops the running answer and shows the new mode's", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await pick(page, "Ahri");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { position: "AUTO" })).toBeGreaterThan(0);
  await setMode(page, "aram");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { position: "ARAM" })).toBeGreaterThan(0);
  await settle(page, "fetch_recommendations", { position: "AUTO" });
  await expect(page.locator("#rec-content")).toBeHidden();
  await expect(page.locator("#rec-empty .state-card--loading")).toBeVisible();
  await settle(page, "fetch_recommendations", { position: "ARAM" });
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-variants-list .build-variant")).toHaveCount(4);

  // Back to Rift, then Mayhem: the failing Rift answer arrives last and changes nothing.
  await setMode(page, "rift");
  await setMode(page, "mayhem");
  await settle(page, "fetch_recommendations", { position: "MAYHEM" });
  await settle(page, "fetch_recommendations", { position: "AUTO" }, { fail: "late rift failure" });
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-completed .rec-item-tier-heading .tier-badge")).toHaveText(["S", "B"]);
  await expect(page.locator("#rec-empty .state-card--error")).toHaveCount(0);
});

test("all rejected provider candidates show the localized unavailable card, and its retry asks again", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await pick(page, "Ahri");
  await settle(page, "fetch_recommendations", { championId: 103 }, {
    patch: (rec) => ({
      championId: 103,
      position: rec.position,
      context: rec.context,
      status: "unavailable",
      patch: null,
      diagnostics: [{ reason: "source-mode-mismatch" }],
      core: [],
      starter: [],
      boots: [],
      spells: [],
      runePages: [],
      skills: null,
    }),
  });
  const unavailable = page.locator("#rec-empty .state-card--unavailable");
  await expect(unavailable).toBeVisible();
  await expect(page.locator("#rec-content")).toBeHidden();
  await expect(unavailable.locator(".state-card-label")).toHaveText("No compatible recommendations from the available sources");
  await expect(page.locator("#rec-empty details")).not.toHaveAttribute("open");
  await unavailable.locator("button").click();
  await expect.poll(() => heldCount(page, "fetch_recommendations", { championId: 103 })).toBeGreaterThan(0);
  await settle(page, "fetch_recommendations", { championId: 103 });
  await expect(page.locator("#rec-content")).toBeVisible();
});

test("a failing recommendation shows the error card, and its retry loads the page", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await pick(page, "Ahri");
  await settle(page, "fetch_recommendations", { championId: 103 }, { fail: "provider down" });
  const card = page.locator("#rec-empty .state-card--error");
  await expect(card).toBeVisible();
  await expect(card.locator(".provider-diagnostic")).toHaveText("provider down");
  await card.locator("button").click();
  await settle(page, "fetch_recommendations", { championId: 103 });
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-empty")).toBeHidden();
});

// The cold start: the last champion comes back from the storage before the
// first names load (the manifest version) has resolved. The load waits for
// that load and then finishes.
test("a champion restored before the first names load resolves loads its page once they are in", async ({ page }) => {
  await holdCommands(page, ["get_static_meta"], { lastChamp_v1: JSON.stringify({ id: 103, name: "Ahri" }) });
  await page.goto("/?preview=disconnected");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await expect.poll(() => heldCount(page, "get_static_meta")).toBeGreaterThan(0);
  await expect(page.locator("#rec-empty .state-card--loading")).toBeVisible();
  await page.waitForTimeout(300);
  expect(await callsOf(page, "fetch_recommendations")).toEqual([]);
  expect(await page.evaluate(() => window.__companionData?.version ?? null)).toBeNull();

  await settle(page, "get_static_meta");
  await expect.poll(async () => (await callsOf(page, "fetch_recommendations")).filter((args) => args.championId === 103).length).toBeGreaterThan(0);
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-empty")).toBeHidden();
  await expect(page.locator("#rec-champion-name")).toHaveText("Ahri");
  await expect(page.locator('#rec-content img[src$="/3089.png"]').first()).toBeVisible();
});

test("a load that starts while the names load again does not leave the page loading", async ({ page }) => {
  await holdCommands(page, []);
  await openPage(page);
  // The client switches its locale: the catalogs load again, the meta is held.
  await setHeld(page, ["get_static_meta"]);
  await emitGermanLocale(page);
  await expect.poll(() => heldCount(page, "get_static_meta")).toBeGreaterThan(0);
  const asked = async () => (await callsOf(page, "fetch_recommendations")).filter((args) => args.championId === 103 && args.position === "ARAM").length;
  // The ARAM load joins the running meta load and asks only after it.
  await setMode(page, "aram");
  await expect(page.locator("#rec-empty .state-card--loading")).toBeVisible();
  await page.waitForTimeout(300);
  expect(await asked()).toBe(0);
  await settle(page, "get_static_meta");
  await expect.poll(asked).toBeGreaterThan(0);
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-variants-list .build-variant")).toHaveCount(4);
  await expect(page.locator("#rec-champion-name")).toHaveText("Ahri");
});

test("a mode switch while the item table loads cannot publish the previous Rift build", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await pick(page, "Ahri");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { championId: 103 })).toBeGreaterThan(0);
  // A locale switch of the client reloads the item table, which stays held.
  await setHeld(page, ["fetch_recommendations", "get_item_db"]);
  await emitGermanLocale(page);
  await expect.poll(() => heldCount(page, "get_item_db")).toBeGreaterThan(0);
  await settle(page, "fetch_recommendations", { championId: 103 });
  await setMode(page, "mayhem");
  await settle(page, "get_item_db");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { position: "MAYHEM" })).toBeGreaterThan(0);
  await expect(page.locator("#rec-content")).toBeHidden();
  await expect(page.locator('.mode-btn[data-mode="mayhem"]')).toHaveAttribute("aria-pressed", "true");
  await settle(page, "fetch_recommendations", { position: "MAYHEM" });
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-completed .rec-item-tier-heading .tier-badge")).toHaveText(["S", "B"]);
});

test("a region synchronized while the item table loads rejects the obsolete provider answer", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await pick(page, "Ahri");
  await expect.poll(() => heldCount(page, "fetch_recommendations", { region: "GLOBAL" })).toBeGreaterThan(0);
  await setHeld(page, ["fetch_recommendations", "get_item_db"]);
  await emitGermanLocale(page);
  await expect.poll(() => heldCount(page, "get_item_db")).toBeGreaterThan(0);
  await settle(page, "fetch_recommendations", { region: "GLOBAL" });
  await syncRegionFromOtherWindow(page);
  await settle(page, "get_item_db");
  // The obsolete answer never renders; the load asks again for the new region.
  await expect.poll(() => heldCount(page, "fetch_recommendations", { region: "KR" })).toBeGreaterThan(0);
  await expect(page.locator("#rec-content")).toBeHidden();
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
  await settle(page, "fetch_recommendations", { region: "KR" });
  await expect(page.locator("#rec-content")).toBeVisible();
});

test("late ProBuilds cannot publish after a region change or a champion switch", async ({ page }) => {
  await holdCommands(page, ["fetch_probuilds"]);
  await openPage(page);
  await expect.poll(() => heldCount(page, "fetch_probuilds", { championId: 103 })).toBeGreaterThan(0);
  await expect(page.locator("#rec-probuilds .state-card--loading")).toBeVisible();
  await syncRegionFromOtherWindow(page);
  await settle(page, "fetch_probuilds", { championId: 103 }, { patch: (value) => ({ ...value, matches: [{ ...value.matches[0], name: "Obsolete pro" }] }) });
  await expect(page.locator("#rec-probuilds .pb-name").filter({ hasText: "Obsolete pro" })).toHaveCount(0);
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");

  // A champion switch: the earlier champion's answer fails late and the
  // current one's list stays.
  await pick(page, "Jinx");
  await expect.poll(() => heldCount(page, "fetch_probuilds", { championId: 222 })).toBeGreaterThan(0);
  await pick(page, "Ahri");
  await settle(page, "fetch_probuilds", { championId: 103 });
  await expect(page.locator("#rec-probuilds .pb-row")).toHaveCount(15);
  await settle(page, "fetch_probuilds", { championId: 222 }, { fail: "pro source down" });
  await expect(page.locator("#rec-probuilds .pb-row")).toHaveCount(15);
  await expect(page.locator("#rec-probuilds .state-card--error")).toHaveCount(0);
});

test("late synergies cannot publish after a region change", async ({ page }) => {
  await holdCommands(page, ["fetch_synergies"]);
  await bootedApp(page, "champ-select-ahri&pet=off");
  await showChampionDetails(page);
  await pick(page, "Ahri");
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect.poll(() => heldCount(page, "fetch_synergies")).toBeGreaterThan(0);
  await syncRegionFromOtherWindow(page);
  await settle(page, "fetch_synergies", {}, {
    patch: (value) => ({ ...value, favored: [{ championId: 86, position: value.position, winRate: 0.999, games: 1 }], counters: [] }),
  });
  await expect(page.locator("#rec-favored .live-matchup-name").filter({ hasText: "Garen" })).toHaveCount(0);
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
  // A fresh pick in the synchronized region shows its answer.
  await pick(page, "Jinx");
  await settle(page, "fetch_synergies", { region: "KR" });
  await expect(page.locator("#rec-favored .live-matchup-name").filter({ hasText: "Garen" })).toHaveCount(1);
});

test("Auto-Import writes to the client only on the click and reports through the toast", async ({ page, runtimeFailures }) => {
  await openPage(page);
  await expect(page.locator("#rec-runes .rune-page").first()).toBeVisible();
  await page.waitForTimeout(300);
  expect(await callsOf(page, "import_runes")).toEqual([]);
  expect(await callsOf(page, "import_spells")).toEqual([]);

  await page.locator("#btn-auto-import").click();
  await expect.poll(() => callsOf(page, "import_spells")).toEqual([{ spell1: 4, spell2: 14 }]);
  const runes = await callsOf(page, "import_runes");
  expect(runes).toEqual([
    { name: "Companion: Ahri MID", primaryStyle: 8100, subStyle: 8000, perks: [8112, 8126, 8137, 8135, 8009, 8014, 5005, 5008, 5011] },
  ]);
  const toast = page.locator("#dashboard-toast");
  await expect(toast).toBeVisible();
  await expect(toast).toHaveText("Runes and summoner spells sent to the client");

  // Each command reports its own outcome: the runes fail, the spells go out.
  await page.evaluate(() => window.previewRuntime.setCommandFailure("import_runes", "LCU not connected"));
  await page.locator("#btn-auto-import").click();
  await expect.poll(async () => (await callsOf(page, "import_runes")).length).toBe(2);
  await expect(toast).toHaveText("Summoner spells sent; runes failed \u2014 is the League client open?");
  // The spells fail, the runes go out.
  await page.evaluate(() => {
    window.previewRuntime.setCommandFailure("import_runes", null);
    window.previewRuntime.setCommandFailure("import_spells", "LCU not connected");
  });
  await page.locator("#btn-auto-import").click();
  await expect.poll(async () => (await callsOf(page, "import_runes")).length).toBe(3);
  await expect(toast).toHaveText("Runes sent; summoner spells failed \u2014 is the League client open?");
  // Both fail.
  await page.evaluate(() => window.previewRuntime.setCommandFailure("import_runes", "LCU not connected"));
  await page.locator("#btn-auto-import").click();
  await expect.poll(async () => (await callsOf(page, "import_runes")).length).toBe(4);
  await expect(toast).toHaveText("Import failed \u2014 is the League client open?");
  expect(runtimeFailures.unexpected()).toEqual([]);
});

// The recommendation of the load, changed by `patch` on its way.
async function openPatchedPage(page, patch, mode) {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  if (mode) await setMode(page, mode);
  await pick(page, "Ahri");
  await settle(page, "fetch_recommendations", { championId: 103 }, { patch });
  await expect(page.locator("#rec-content")).toBeVisible();
  await setHeld(page, []);
}

async function importAndRead(page) {
  const before = { runes: (await callsOf(page, "import_runes")).length, spells: (await callsOf(page, "import_spells")).length };
  await page.locator("#btn-auto-import").click();
  const toast = page.locator("#dashboard-toast");
  await expect(toast).toBeVisible();
  await page.waitForTimeout(200);
  return {
    runes: (await callsOf(page, "import_runes")).length - before.runes,
    spells: (await callsOf(page, "import_spells")).length - before.spells,
    toast: (await toast.textContent()).trim(),
  };
}

test("Auto-Import names only what it sent: runes alone", async ({ page }) => {
  await openPatchedPage(page, (rec) => ({ ...rec, spells: [] }));
  expect(await importAndRead(page)).toEqual({ runes: 1, spells: 0, toast: "Runes sent to the client" });
});

test("Auto-Import names only what it sent: spells alone in a mode without a rune page", async ({ page }) => {
  await openPatchedPage(page, (rec) => ({ ...rec, runePages: [] }), "aram");
  expect(await importAndRead(page)).toEqual({ runes: 0, spells: 1, toast: "Summoner spells sent to the client" });
});

test("Auto-Import says when the rune page is incomplete and only the spells went out", async ({ page }) => {
  await openPatchedPage(page, (rec) => ({ ...rec, runePages: [{ runes: [8112], secondary: [], shards: [] }] }));
  expect(await importAndRead(page)).toEqual({
    runes: 0,
    spells: 1,
    toast: "Summoner spells sent \u2014 rune page incomplete, runes not imported",
  });
});

test("Auto-Import says when there is nothing to import", async ({ page }) => {
  await holdCommands(page, ["fetch_recommendations"]);
  await openRecommendations(page);
  await setMode(page, "aram");
  await pick(page, "Ahri");
  await settle(page, "fetch_recommendations", { championId: 103 }, { patch: (rec) => ({ ...rec, runePages: [], spells: [] }) });
  await expect(page.locator("#rec-content")).toBeVisible();
  expect(await importAndRead(page)).toEqual({ runes: 0, spells: 0, toast: "Nothing to import \u2014 no complete rune page or spell pair" });
});

test("save as build stores the chosen variant for the champion and opens the builds tab", async ({ page }) => {
  await openPage(page);
  await page.locator("#rec-variants-list .build-variant").nth(1).click();
  await page.locator("#rec-act-save").click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#build-view-editor")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#build-editor")).toBeVisible();
  await expect(page.locator("#dashboard-toast")).toHaveText("Build saved \u2014 active for this champion");
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Ahri");
  await expect
    .poll(async () => {
      const raw = await stored(page, "builds_v2");
      const scope = raw && JSON.parse(raw).perChamp?.["103"];
      return scope ? { active: scope.active, build: scope.builds[scope.active] } : null;
    })
    .toEqual({
      active: 1,
      build: { name: "Meta MID", items: [1052, 3003, 3020, 3089, 6653], off: [], src: "Preview", patch: "16.18.1" },
    });
  // A second save of the same name replaces the build instead of adding one.
  await page.locator("#build-view-recommendations").click();
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await page.locator("#rec-act-save").click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#build-editor")).toBeVisible();
  await expect
    .poll(async () => JSON.parse(await stored(page, "builds_v2")).perChamp["103"].builds.map((build) => build.name))
    .toEqual(["Build 1", "Meta MID"]);
});

test("Use in Live opens the live tab and the overlay action the overlay settings", async ({ page }) => {
  await openPage(page);
  await page.locator("#rec-act-live").click();
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await showChampionDetails(page);
  await page.locator("#rec-act-live").click();
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await page.locator('.tab[data-tab="builds"]').click();
  await page.locator("#build-view-recommendations").click();
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await page.locator("#rec-act-overlay").click();
  await expect(page.locator("#tab-settings")).toHaveClass(/active/);
  await expect(page.locator('#settings-subtabs .subtab[data-subtab="overlay"]')).toHaveAttribute("aria-selected", "true");
});

test("the hide buttons act only in the edit mode and the switches bring the section back", async ({ page }) => {
  await openPage(page);
  const runes = page.locator('#rec-content [data-elem="runes"]');
  const hide = runes.locator("> .card-hide-btn");
  await expect(hide).toHaveAttribute("aria-label", "Hide widget");
  // Outside the edit mode the button is not shown and a click does nothing.
  await expect(hide).toBeHidden();
  await hide.dispatchEvent("click");
  await expect(runes).toBeVisible();
  expect(await stored(page, "recElem_runes_v1")).toBeNull();

  await page.locator("#champs-customize-btn").click();
  await expect(page.locator("body")).toHaveClass(/champs-edit-mode/);
  await hide.click();
  await expect(runes).toBeHidden();
  await expect(page.locator("#champion-view-runes")).toBeHidden();
  await expect.poll(() => stored(page, "recElem_runes_v1")).toBe("0");
  const toggle = page.locator('#rec-toggles input[data-elem="runes"]');
  await expect(toggle).not.toBeChecked();
  await toggle.check();
  await expect(runes).toBeVisible();
  await expect(page.locator("#champion-view-runes")).toBeVisible();
  await expect.poll(() => stored(page, "recElem_runes_v1")).toBe("1");
});

test("the matchup card lists favored picks and counters of the lane", async ({ page }) => {
  await bootedApp(page, "champ-select-ahri&pet=off");
  await showChampionDetails(page);
  await pick(page, "Ahri");
  await expect(page.locator("#rec-favored .live-matchup-name")).toHaveText(["Garen", "Lee Sin", "Yasuo", "Sivir"]);
  await expect(page.locator("#rec-counters .live-matchup-name")).not.toHaveCount(0);
  await expect(page.locator("#sec-matchups")).toBeVisible();
});

test("a pro row opens as an accordion and Escape closes it on the champion page", async ({ page }) => {
  await openPage(page);
  const rows = page.locator("#rec-probuilds .pb-row");
  await expect(rows).toHaveCount(15);
  await rows.nth(0).locator(".pb-head").click();
  await expect(rows.nth(0)).toHaveClass(/open/);
  await rows.nth(1).locator(".pb-head").click();
  await expect(rows.nth(1)).toHaveClass(/open/);
  await expect(page.locator("#rec-probuilds .pb-row.open")).toHaveCount(1);
  // The focus rests on the page: the document listener closes the row.
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press("Escape");
  await expect(page.locator("#rec-probuilds .pb-row.open")).toHaveCount(0);
  // From a field of the shell as well.
  await rows.nth(2).locator(".pb-head").click();
  await expect(rows.nth(2)).toHaveClass(/open/);
  await page.locator("#rec-champ").focus();
  await page.keyboard.press("Escape");
  await expect(page.locator("#rec-probuilds .pb-row.open")).toHaveCount(0);
});

test("Escape closes only the visible pro row and preserves the other tab's selection", async ({ page }) => {
  await openPage(page);
  const recommendationsOpen = page.locator("#rec-probuilds .pb-row.open");
  const editorOpen = page.locator("#builds-probuilds .pb-row.open");
  const openBoth = async () => {
    await expect(page.locator("#build-recommendations")).toBeVisible();
    await page.locator("#rec-probuilds .pb-head").first().click();
    await expect(recommendationsOpen).toHaveCount(1);
    await page.locator("#build-view-editor").click();
    await expect(page.locator("#build-editor")).toBeVisible();
    await expect(page.locator("#rec-probuilds")).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => !!window.__companionProRowEscape)).toBe(false);
    await page.locator("#builds-probuilds .pb-head").first().click();
    await expect(editorOpen).toHaveCount(1);
  };

  const escapeInOrder = async () => {
    await page.keyboard.press("Escape");
    await expect(editorOpen).toHaveCount(0);
    await page.locator("#build-view-recommendations").click();
    await expect(recommendationsOpen).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(recommendationsOpen).toHaveCount(0);
  };

  // From a field of the shell.
  await openBoth();
  await page.locator("#item-search").focus();
  await escapeInOrder();

  // With the focus on the page.
  await openBoth();
  await page.evaluate(() => document.activeElement?.blur());
  await escapeInOrder();
});

// A load that passes its names empties #rec-probuilds (outside Rift the list
// stays empty) and builds new rows when a pro answer arrives: no row of the
// old list stays open, also not for the Escape key.
test("a load that empties the pro list leaves no open row behind", async ({ page }) => {
  await holdCommands(page, []);
  await openPage(page);
  await page.locator("#rec-probuilds .pb-head").first().click();
  await expect(page.locator("#rec-probuilds .pb-row.open")).toHaveCount(1);
  await setMode(page, "aram");
  await expect(page.locator('.rec-section[data-elem="probuilds"]')).toBeHidden();
  await expect(page.locator("#rec-probuilds .pb-row")).toHaveCount(0);

  // Only the active editor asks for rows until we return to recommendations.
  await setHeld(page, ["fetch_probuilds"]);
  await page.locator("#build-view-editor").click();
  await expect(page.locator("#build-editor")).toBeVisible();
  await setMode(page, "rift");
  await expect.poll(() => heldCount(page, "fetch_probuilds", { championId: 103 })).toBe(1);
  await settle(page, "fetch_probuilds", { championId: 103 });
  const buildsRow = page.locator("#builds-probuilds .pb-row").first();
  await buildsRow.locator(".pb-head").click();
  await expect(buildsRow).toHaveClass(/open/);
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press("Escape");
  await expect(page.locator("#builds-probuilds .pb-row.open")).toHaveCount(0);

  // Back on the champion page the new list has no open row.
  expect(await heldCount(page, "fetch_probuilds", { championId: 103 })).toBe(0);
  await page.locator("#build-view-recommendations").click();
  await settle(page, "fetch_probuilds", { championId: 103 });
  await expect(page.locator("#rec-probuilds .pb-row")).toHaveCount(15);
  await expect(page.locator("#rec-probuilds .pb-row.open")).toHaveCount(0);
  await expect(page.locator("#rec-probuilds .pb-detail .rune-icon")).toHaveCount(0);
});

// The second names load of the client locale renames the keystone (and gives
// it an icon no other image of the page uses) and the first row's opponent.
async function renameOnLocale(page) {
  await page.addInitScript(() => {
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          const answer = await invoke(command, args);
          if (command === "get_static_meta" && args?.locale === "de_DE") {
            answer.runes[8112] = { ...answer.runes[8112], name: "Renamed keystone", icon: "perk-images/Renamed/Keystone.png" };
            answer.champions[222] = { ...answer.champions[222], name: "Renamed opponent" };
          }
          return answer;
        };
        installed = value;
      },
    });
  });
}

// A request counter for one image whose every load fails (a body that is no
// image): the first attempt, the retry after 700 ms, then the image hides.
async function breakImage(page, pattern) {
  const requests = { count: 0 };
  await page.route(pattern, (route) => {
    requests.count += 1;
    return route.fulfill({ status: 200, contentType: "image/png", body: "not an image" });
  });
  return requests;
}

test("a pro detail is built on its first opening with the names of then and only hidden when it collapses", async ({ page }) => {
  await renameOnLocale(page);
  await openPage(page);
  const row = page.locator("#rec-probuilds .pb-row").first();
  await expect(row.locator(".pb-vs-icon")).toHaveAttribute("title", "Jinx");
  await expect(row.locator(".pb-detail .rune-icon")).toHaveCount(0);
  await emitGermanLocale(page);
  await expect.poll(() => page.evaluate(() => window.__companionData?.locale)).toBe("de_DE");

  const keystone = await breakImage(page, /Renamed\/Keystone\.png/);
  await row.locator(".pb-head").click();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveAttribute("title", "Renamed keystone");
  await expect(row.locator(".pb-vs-icon")).toHaveAttribute("title", "Jinx");
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveClass(/img-missing/);
  expect(keystone.count).toBe(2);

  // Collapsed, the detail stays in the document; reopened, nothing loads again.
  await row.locator(".pb-head").click();
  await expect(row).not.toHaveClass(/open/);
  await expect(row.locator(".pb-detail")).toBeHidden();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveCount(1);
  await row.locator(".pb-head").click();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveClass(/img-missing/);
  await page.waitForTimeout(1000);
  expect(keystone.count).toBe(2);
});

test("the language switch retranslates the page", async ({ page }) => {
  await openPage(page);
  await setUiLang(page, "de");
  await expect(page.locator("#champion-view-runes")).toHaveText("Runen");
  await expect(page.locator("#champion-detail-tabs")).toHaveAttribute("aria-label", "Champion-Details");
  await expect(page.locator("#rec-act-live")).toHaveText("Im Live-Tab nutzen");
  await expect(page.locator('[data-elem="probuilds"] h3')).toHaveText("ProBuilds");
  await expect(page.locator('#rec-content [data-elem="runes"] > .card-hide-btn')).toHaveAttribute("aria-label", "Widget ausblenden");
  await expect(page.locator("#rec-content [data-elem] > .card-hide-btn").first()).toHaveAttribute("title", "Widget ausblenden");
  // Every marked text and attribute of the column carries the German text of its key.
  const marked = await page.locator(".champs-right").evaluate((root) =>
    [...root.querySelectorAll("[data-i18n], [data-i18n-aria], [data-i18n-title]")].flatMap((node) => [
      ...(node.dataset.i18n && node.children.length === 0 ? [[node.dataset.i18n, node.textContent.trim()]] : []),
      ...(node.dataset.i18nAria ? [[node.dataset.i18nAria, node.getAttribute("aria-label")]] : []),
      ...(node.dataset.i18nTitle ? [[node.dataset.i18nTitle, node.getAttribute("title")]] : []),
    ])
  );
  expect(marked.length).toBeGreaterThan(20);
  for (const [key, text] of marked) {
    expect(text, key).toBe(DICTIONARY[key]?.de ?? DICTIONARY[key]?.en);
  }
});

// The item table loads before a recommendation renders: a partial table is
// fresh for a minute; the first load of the page
// after it asks for the table again before it renders, without any language
// switch. A load that a newer champion replaced while it waited for the
// table never renders.
test("a recommendation a minute after a partial item table loads the table again first", async ({ page }) => {
  await page.addInitScript(() => {
    window.__skewMs = 0;
    const realNow = Date.now.bind(Date);
    Date.now = () => realNow() + window.__skewMs;
    // The mock's table without the optional evidence (`partial`, checked
    // again in a minute); a held item request waits for its release.
    const hold = { commands: new Set(), pending: [] };
    window.__hold = hold;
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        const partial = async (command, args) => {
          const answer = await invoke(command, args);
          return command === "get_item_db" && args?.withStatus === true
            ? { ...answer, evidenceComplete: false, evidenceRecheckAfterMs: 60_000 }
            : answer;
        };
        value.core.invoke = (command, args) => {
          if (!hold.commands.has(command)) return partial(command, args);
          return new Promise((resolve, reject) =>
            hold.pending.push({ command, args: structuredClone(args ?? {}), released: false, answer: () => partial(command, args), resolve, reject })
          );
        };
        installed = value;
      },
    });
  });
  await openPage(page, "Ahri");
  expect(await page.evaluate(() => window.__companionData?.itemStatus)).toBe("partial");
  const items = async () => (await callsOf(page, "get_item_db")).length;
  const before = await items();

  await page.evaluate(() => {
    window.__skewMs = 61_000;
  });
  await setHeld(page, ["get_item_db"]);
  await pick(page, "Jinx");
  // The answer of Jinx waits for the item table it asked for again: no
  // recommendation shows meanwhile.
  await expect.poll(() => heldCount(page, "get_item_db")).toBe(1);
  await page.waitForTimeout(300);
  expect(await shownChampion(page)).toBeNull();
  // A newer champion replaces the waiting load; its answer never renders.
  await pick(page, "Ahri");
  await setHeld(page, []);
  await settle(page, "get_item_db");
  await expect.poll(() => shownChampion(page)).toBe(103);
  await page.waitForTimeout(300);
  expect(await shownChampion(page)).toBe(103);
  expect(await callsOf(page, "fetch_recommendations")).toEqual(
    expect.arrayContaining([expect.objectContaining({ championId: 222 })])
  );
  expect(await items()).toBe(before + 1);
  expect((await callsOf(page, "get_static_meta")).length).toBe(1);

  // A load of Jinx now renders with the reloaded table and asks for nothing more.
  await pick(page, "Jinx");
  await expect.poll(() => shownChampion(page)).toBe(222);
  expect(await items()).toBe(before + 1);
});
