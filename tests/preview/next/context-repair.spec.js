import { expect, test } from "../live-suite.fixture.js";

// The Builds-tab cases of context-repair.spec.js against the Dioxus app: the
// quick pick of the browsed champion asks for its recommendation, and an
// answer of an earlier champion or mode never replaces the newer one. The old
// cases seed `LolData` internals (extra champions, scope containers); here the
// same seeds go in at the IPC boundary — Diana and Olaf join the static meta,
// the stored builds document carries their fixture builds — and only the
// recommendation requests are held. The champion-page cases of the old file
// live in next/champs-detail.spec.js. The file runs inside the manifest-
// registered project family "app".

// `cold` restores Jinx from the storage and holds the first names load (the
// manifest version) until the test releases it with `releaseMeta`.
async function openBuilds(page, { cold = false } = {}) {
  await page.addInitScript((cold) => {
    const hold = { pending: [], meta: [] };
    window.contextRepair = hold;
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          if (command === "get_static_meta") {
            if (cold && !hold.metaReleased) await new Promise((resolve) => hold.meta.push(resolve));
            // Extra champion metadata stays local to this test.
            const meta = await invoke(command, args);
            meta.champions[131] = { ...meta.champions[103], name: "Diana", slug: "Diana" };
            meta.champions[2] = { ...meta.champions[86], name: "Olaf", slug: "Olaf" };
            return meta;
          }
          if (command === "storage_initialize") {
            const snapshot = await invoke(command, args);
            const builds = JSON.parse(snapshot.builds_v2 || '{"default":{"builds":[],"active":0},"perChamp":{}}');
            for (const id of [131, 2, 222]) builds.perChamp[id] = { builds: [{ name: "Context fixture", items: [], off: [] }], active: 0 };
            const restored = cold ? { lastChamp_v1: JSON.stringify({ id: 222, name: "Jinx" }) } : {};
            return { ...snapshot, ...restored, builds_v2: JSON.stringify(builds) };
          }
          if (command !== "fetch_recommendations") return invoke(command, args);
          return new Promise((resolve) =>
            hold.pending.push({ command, args: structuredClone(args ?? {}), template: invoke(command, args), resolve, released: false })
          );
        };
        installed = value;
      },
    });
  }, cold);
  await page.goto("/?preview=disconnected");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await page.locator("#build-view-editor").click();
  await expect(page.locator("#build-editor")).toBeVisible();
  if (!cold) await expect.poll(() => page.evaluate(() => window.__companionData?.itemCount ?? 0)).toBeGreaterThan(0);
}

async function chooseChampion(page, name) {
  await page.locator("#build-champ").fill(name);
  await page.locator("#build-champ-ac .champ-ac-opt").filter({ hasText: name }).click();
  await expect(page.locator("#build-champ-pill-name")).toHaveText(name);
}

async function pending(page, championId, position = null) {
  await expect
    .poll(() =>
      page.evaluate(
        ({ championId, position }) =>
          window.contextRepair.pending.filter(
            (entry) => !entry.released && entry.args.championId === championId && (position === null || entry.args.position === position)
          ).length,
        { championId, position }
      )
    )
    .toBeGreaterThan(0);
}

async function release(page, championId, ids, position = null, coreOnly = false) {
  await pending(page, championId, position);
  await page.evaluate(
    async ({ championId, ids, position, coreOnly }) => {
      const entries = window.contextRepair.pending.filter(
        (entry) => !entry.released && entry.args.championId === championId && (position === null || entry.args.position === position)
      );
      for (const entry of entries) {
        entry.released = true;
        const rec = structuredClone(await entry.template);
        rec.itemPopularity = coreOnly
          ? []
          : ids.map((id, index) => ({ id, pickRate: 0.8 - index * 0.1, games: 1000, metric: "item-pick-rate", source: "context-test" }));
        rec.sections = { ...rec.sections, itemPopularity: { status: coreOnly ? "unavailable" : "available" } };
        if (coreOnly) {
          rec.core = [{ ids, pickRate: 0.91, winRate: 0.64, games: 1000 }];
          rec.boots = [{ ids: [ids[0]], pickRate: 0.88, games: 900 }];
        }
        entry.resolve(rec);
      }
      // The answer's microtasks and their paint, not a guessed delay.
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    },
    { championId, ids, position, coreOnly }
  );
}

const quickPickIds = (page) =>
  page.locator("#build-item-qp-grid img").evaluateAll((images) => images.map((image) => Number(/\/(\d+)\.png(?:\?|$)/.exec(image.src)?.[1])));

async function expectQuickPicks(page, ids) {
  await expect.poll(() => quickPickIds(page)).toEqual(ids);
}

async function selectMode(page, mode) {
  if (mode !== "rift" && !(await page.locator("#mode-alt-options").isVisible())) {
    await page.locator("#mode-alt-toggle").click();
  }
  await page.locator(`.mode-btn[data-mode="${mode}"]`).click();
  await expect(page.locator(`.mode-btn[data-mode="${mode}"]`)).toHaveAttribute("aria-pressed", "true");
}

test("late Diana and Olaf replies cannot overwrite Jinx quick picks or the browsed build", async ({ page }) => {
  await openBuilds(page);
  await chooseChampion(page, "Diana");
  await pending(page, 131);
  await chooseChampion(page, "Olaf");
  await pending(page, 2);
  await expectQuickPicks(page, []);
  await chooseChampion(page, "Jinx");
  await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  await release(page, 2, [3071]);
  await release(page, 131, [3089]);
  await expectQuickPicks(page, [3031]);
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");

  await page.evaluate(() =>
    window.previewRuntime.emit("live", {
      inGame: true, championId: 131, champion: "Diana", queueId: 420, gameMode: "CLASSIC", mapId: 11,
      gameId: 7001, sessionKey: "context-live-1", contextGeneration: 20, position: "MID",
      gameTime: 360, gold: 900, items: [], inventory: [], players: [], events: [], abilities: {},
    })
  );
  // The game opens Live. Its Diana answer must leave the browsed Jinx build intact.
  await expect(page.locator("#tab-live")).toHaveClass(/active/);
  await expect(page.locator("#build-champ-pill-name")).toHaveCount(0);
  await release(page, 131, [3089]);
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#build-view-editor")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
  await expectQuickPicks(page, [3031]);
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
});

test("mode changes invalidate quick picks immediately and reject reversed ARAM and Mayhem replies", async ({ page }) => {
  await openBuilds(page);
  await chooseChampion(page, "Jinx");
  await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  await selectMode(page, "aram");
  await pending(page, 222, "ARAM");
  await expectQuickPicks(page, []);
  await selectMode(page, "mayhem");
  await pending(page, 222, "MAYHEM");
  await expectQuickPicks(page, []);
  await selectMode(page, "arena");
  await pending(page, 222, "ARENA");
  await expectQuickPicks(page, []);
  // Use the Arena shop itself, not the unmounted champion page's debug catalog.
  const shop = page.locator('#search-results .item-cell:not(.comp) img:not([src$="/3031.png"])').first();
  await expect(shop).toHaveAttribute("src", /\/\d+\.png/);
  const arenaItem = Number(/\/(\d+)\.png/.exec(await shop.getAttribute("src"))[1]);
  await release(page, 222, [arenaItem], "ARENA");
  await expectQuickPicks(page, [arenaItem]);
  await release(page, 222, [3071], "MAYHEM");
  await release(page, 222, [3089], "ARAM");
  await expectQuickPicks(page, [arenaItem]);
  await expect(page.locator('.mode-btn[data-mode="arena"]')).toHaveAttribute("aria-pressed", "true");
  await selectMode(page, "rift");
  await expectQuickPicks(page, []);
  await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
});

test("autocomplete refocus cancels an older blur close while a genuine outside blur still closes", async ({ page }) => {
  await page.clock.install();
  await openBuilds(page);
  await chooseChampion(page, "Diana");
  await release(page, 131, [3089]);
  await expectQuickPicks(page, [3089]);

  // Focus moves to another field and back before the old 120 ms blur closes.
  await page.clock.pauseAt(await page.evaluate(() => Date.now() + 1000));
  await page.locator("#item-search").focus();
  await page.locator("#build-champ").fill("Olaf");
  await page.clock.runFor(150);
  const option = page.locator("#build-champ-ac .champ-ac-opt").filter({ hasText: "Olaf" });
  await expect(option).toBeVisible();
  await expect(page.locator("#build-champ")).toHaveAttribute("aria-expanded", "true");
  await page.clock.resume();
  await option.click();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Olaf");
  await release(page, 2, [3031]);
  await expectQuickPicks(page, [3031]);

  // Re-typing the same name must not switch the champion on a real blur.
  await page.locator("#build-champ").fill("Olaf");
  await expect(page.locator("#build-champ-ac")).toBeVisible();
  await page.locator("#item-search").focus();
  await page.clock.fastForward(150);
  await expect(page.locator("#build-champ-ac")).toBeHidden();
  await expect(page.locator("#build-champ")).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Olaf");
});

test("core combination frequencies never become item popularity and popular tiles do not duplicate the catalog", async ({ page }) => {
  await openBuilds(page);
  await chooseChampion(page, "Diana");
  await release(page, 131, [3031, 3089], null, true);
  await expectQuickPicks(page, []);
  await expect(page.locator("#build-item-qp-empty")).toBeVisible();
  await expect(page.locator("#build-item-qp-empty")).toHaveAttribute("data-i18n", "builds.popularityUnavailable");
  await page.locator("#item-search").fill("Infinity Edge");
  await expect(page.locator('#search-results img[src$="/3031.png"]')).toHaveCount(1);
  await chooseChampion(page, "Olaf");
  await release(page, 2, [3031]);
  await expectQuickPicks(page, [3031]);
  await expect(page.locator('#search-results img[src$="/3031.png"]')).toHaveCount(0);
  // The first click after the autocomplete buys.
  await page.locator("#build-item-qp-grid button").click();
  await expect(page.locator('#build-list img[src$="/3031.png"]')).toHaveCount(1);
  await expectQuickPicks(page, []);
  await expect(page.locator("#build-item-qp-empty")).toHaveAttribute("data-i18n", "builds.popularityIncluded");
});

async function releaseMeta(page) {
  await expect.poll(() => page.evaluate(() => window.contextRepair.meta.length)).toBeGreaterThan(0);
  await page.evaluate(() => {
    window.contextRepair.metaReleased = true;
    for (const resolve of window.contextRepair.meta.splice(0)) resolve();
  });
}

// The old case clears `LolData.version` before Jinx is selected: the first
// load of the champion starts while the manifest version is unresolved. Here
// Jinx comes back from the storage before the first names load answers.
test("cold manifest resolution finishes the browsed champion item quick picks", async ({ page }) => {
  await openBuilds(page, { cold: true });
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
  await expect.poll(() => page.evaluate(() => window.contextRepair.meta.length)).toBeGreaterThan(0);
  await page.waitForTimeout(300);
  // No version yet, so no request and no quick picks.
  expect(await page.evaluate(() => window.__companionData?.version ?? null)).toBeNull();
  expect(await page.evaluate(() => window.contextRepair.pending.length)).toBe(0);
  await expectQuickPicks(page, []);

  await releaseMeta(page);
  await expect.poll(() => page.evaluate(() => window.__companionData?.version ?? null)).toBe("16.18.1");
  await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  await expect(page.locator("#build-item-qp-empty")).toBeHidden();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
});

test("a meta reload while a champion is browsed finishes the champion's item quick picks", async ({ page }) => {
  await openBuilds(page);
  await chooseChampion(page, "Jinx");
  await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  // The client switches its locale: the catalogs load again from cold.
  await page.evaluate(() => window.previewRuntime.emit("locale", { locale: "de_DE" }));
  await expect.poll(() => page.evaluate(() => window.__companionData?.locale)).toBe("de_DE");
  const asked = await page.evaluate(() => window.contextRepair.pending.some((entry) => !entry.released && entry.args.championId === 222));
  if (asked) await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  await expect(page.locator("#build-item-qp-empty")).toBeHidden();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
});
