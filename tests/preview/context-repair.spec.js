import { expect, test } from "./live-suite.fixture.js";

// Nur die bestehende Preview-API wird verzögert. Die echten UI-Handler,
// Kontext-Guards und Renderer laufen unverändert im Browser.
async function deferredRecommendations(page, additionalCommands = []) {
  await page.addInitScript((additionalCommands) => {
    window.contextRepair = { pending: [], liveEvents: 0 };
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = (command, args) => {
          if (command !== "fetch_recommendations" && !additionalCommands.includes(command)) return invoke(command, args);
          const template = invoke(command, args);
          return new Promise(resolve => window.contextRepair.pending.push({
            command, args: structuredClone(args), template, resolve, released: false,
          }));
        };
        value.event.listen("live", () => window.contextRepair.liveEvents++);
        Object.defineProperty(window, "__TAURI__", { configurable: true, writable: true, value });
      },
    });
  }, additionalCommands);
}

async function openBuilds(page, additionalCommands = []) {
  await deferredRecommendations(page, additionalCommands);
  await page.goto("/?preview=disconnected");
  await expect.poll(() => page.evaluate(() => window.contextRepair?.liveEvents || 0)).toBeGreaterThanOrEqual(2);
  await page.evaluate(async () => {
    await LolData.load();
    // Zusätzliche Champion-Metadaten bleiben lokale Test-Fixtures.
    LolData.champs[131] = { ...LolData.champs[103], name: "Diana", slug: "Diana" };
    LolData.champs[2] = { ...LolData.champs[86], name: "Olaf", slug: "Olaf" };
    const builds = LolData.getBuilds();
    for (const id of [131, 2, 222]) {
      const scope = LolData.scopeContainer({ type: "champ", id }, builds);
      scope.builds = [{ name: "Context fixture", items: [], off: [] }];
      scope.active = 0;
    }
    LolData.saveBuilds(builds);
  });
  await page.locator('.tab[data-tab="builds"]').click();
}

async function chooseChampion(page, name) {
  await page.locator("#build-champ").fill(name);
  await page.locator("#build-champ-ac .champ-ac-opt").filter({ hasText: name }).click();
  await expect(page.locator("#build-champ-pill-name")).toHaveText(name);
}

async function pending(page, championId, position = null) {
  await expect.poll(() => page.evaluate(({ championId, position }) =>
    window.contextRepair.pending.filter(entry => !entry.released
      && entry.command === "fetch_recommendations" && entry.args.championId === championId
      && (position === null || entry.args.position === position)).length,
  { championId, position })).toBeGreaterThan(0);
}

async function release(page, championId, ids, position = null, coreOnly = false) {
  await pending(page, championId, position);
  await page.evaluate(async ({ championId, ids, position, coreOnly }) => {
    const entries = window.contextRepair.pending.filter(entry => !entry.released
      && entry.command === "fetch_recommendations" && entry.args.championId === championId
      && (position === null || entry.args.position === position));
    for (const entry of entries) {
      entry.released = true;
      const rec = structuredClone(await entry.template);
      rec.itemPopularity = coreOnly ? [] : ids.map((id, index) => ({
        id, pickRate: 0.8 - index * 0.1, games: 1000, metric: "item-pick-rate", source: "context-test",
      }));
      rec.sections = { ...rec.sections, itemPopularity: { status: coreOnly ? "unavailable" : "available" } };
      if (coreOnly) {
        rec.core = [{ ids, pickRate: 0.91, winRate: 0.64, games: 1000 }];
        rec.boots = [{ ids: [ids[0]], pickRate: 0.88, games: 900 }];
      }
      entry.resolve(rec);
    }
    // Antwort-Microtasks und deren DOM-Paint abwarten, nicht eine geratenen Latenz.
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  }, { championId, ids, position, coreOnly });
}

async function quickPickIds(page) {
  return page.locator("#build-item-qp-grid img").evaluateAll(images => images.map(image =>
    Number(/\/(\d+)\.png(?:\?|$)/.exec(image.src)?.[1])));
}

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

  await page.evaluate(() => window.previewRuntime.emit("live", {
    inGame: true, championId: 131, champion: "Diana", queueId: 420, gameMode: "CLASSIC", mapId: 11,
    gameId: 7001, sessionKey: "context-live-1", contextGeneration: 20, position: "MID",
    gameTime: 360, gold: 900, items: [], inventory: [], players: [], events: [], abilities: {},
  }));
  await release(page, 131, [3089]);
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
  await expectQuickPicks(page, [3031]);
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
});

test("mode changes invalidate quick picks immediately and reject reversed ARAM and Mayhem replies", async ({ page }) => {
  await openBuilds(page);
  await chooseChampion(page, "Jinx");
  await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  const arenaItem = await page.evaluate(() => Number(Object.entries(LolData.items).find(([id, item]) =>
    !item.consumable && Number(id) !== 3031 && LolData.itemAvailability(Number(id),
      { championId: 222, mode: "ARENA", assetVersion: LolData.itemVersion || LolData.version }, "shop").legal)?.[0]));
  expect(arenaItem, "fixture must contain an actual legal Arena shop item").toBeTruthy();
  await selectMode(page, "aram");
  await pending(page, 222, "ARAM");
  await expectQuickPicks(page, []);
  await selectMode(page, "mayhem");
  await pending(page, 222, "MAYHEM");
  await expectQuickPicks(page, []);
  await selectMode(page, "arena");
  await pending(page, 222, "ARENA");
  await expectQuickPicks(page, []);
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

  // Exakter Trace-Fall: anderes Feld erhält Fokus, dann dieselbe Combobox
  // wieder, bevor ihr alter120ms-Blur schließt. Nur die Browserzeit ist gesteuert;
  // Fokus-, Eingabe-, Auswahl- und Click-Handler sind die produktiven Handler.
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

  // Derselbe Name vermeidet einen neuen Championwechsel beim echten Blur.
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
  // Genau der erste Klick nach Autocomplete muss kaufen: ein redundanter
  // change-Render beim Blur darf das Klickziel nicht vor click entfernen.
  await page.locator("#build-item-qp-grid button").click();
  await expect(page.locator('#build-list img[src$="/3031.png"]')).toHaveCount(1);
  await expectQuickPicks(page, []);
  await expect(page.locator("#build-item-qp-empty")).toHaveAttribute("data-i18n", "builds.popularityIncluded");
});

async function openBrowse(page, additionalCommands = []) {
  await openBuilds(page, additionalCommands);
  await page.locator('.tab[data-tab="recs"]').click();
}

async function chooseBrowseChampion(page, name) {
  await page.locator("#rec-champ").fill(name);
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: name }).click();
}

async function clearManifestVersion(page) {
  await page.evaluate(() => {
    // Reproduziert die erste Manifestauflösung bei vorhandener Champion-Auswahl.
    // Keine Ersatz-Renderer: loadMeta/loadVersion laden die echte Preview-Antwort.
    LolData.version = null;
    LolData._versionNextCheck = 0;
  });
}

async function metadataSettled(page) {
  await expect.poll(() => page.evaluate(() => !!LolData.version && !LolData._metaLoading)).toBe(true);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

async function deferItemLoad(page) {
  await page.evaluate(() => {
    const load = LolData.load;
    window.contextRepair.assets = [];
    LolData.load = function (...args) {
      return new Promise((resolve, reject) => window.contextRepair.assets.push({
        released: false,
        release: () => { Promise.resolve(load.apply(this, args)).then(resolve, reject); },
      }));
    };
  });
}

async function releaseItemLoads(page) {
  await page.evaluate(async () => {
    for (const entry of window.contextRepair.assets.filter(entry => !entry.released)) {
      entry.released = true;
      entry.release();
    }
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function syncRegionFromOtherWindow(page) {
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", {
    key: "recRegion_v1", value: "KR", sourceId: "context-repair-other-window",
  }));
}

async function waitForCommand(page, command) {
  await expect.poll(() => page.evaluate(command => window.contextRepair.pending
    .filter(entry => !entry.released && entry.command === command).length, command)).toBeGreaterThan(0);
}

async function releaseSecondary(page, command) {
  await waitForCommand(page, command);
  await page.evaluate(async command => {
    for (const entry of window.contextRepair.pending.filter(entry => !entry.released && entry.command === command)) {
      entry.released = true;
      const value = structuredClone(await entry.template);
      if (command === "fetch_probuilds") value.matches = [{ ...value.matches[0], name: "SS05 obsolete pro" }];
      else {
        value.favored = [{ championId: 86, position: value.position, winRate: 0.999, games: 1 }];
        value.counters = [];
      }
      entry.resolve(value);
    }
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  }, command);
}

test("all rejected provider candidates show localized unavailable state without fake section data", async ({ page }) => {
  await openBrowse(page);
  await chooseBrowseChampion(page, "Ahri");
  await pending(page, 103);
  await page.evaluate(async () => {
    for (const entry of window.contextRepair.pending.filter(entry => !entry.released && entry.args.championId === 103)) {
      entry.released = true;
      const rec = structuredClone(await entry.template);
      entry.resolve({ championId: 103, position: rec.position, context: rec.context,
        status: "unavailable", patch: null, diagnostics: [{ reason: "source-mode-mismatch" }],
        core: [], starter: [], boots: [], spells: [], runePages: [], skills: null });
    }
  });
  const unavailable = page.locator('#rec-empty .state-card--unavailable');
  await expect(unavailable).toBeVisible();
  await expect(page.locator('#rec-content')).toBeHidden();
  await expect(unavailable.locator('.state-card-label')).toHaveText(await page.evaluate(() => I18N.t('rec.noCompatibleSource')));
  await expect(page.locator('#rec-empty details')).not.toHaveAttribute('open');
  await unavailable.locator('button').click();
  await pending(page, 103);
});

test("SS10 cold manifest resolution does not leave champion browsing permanently loading", async ({ page }) => {
  await openBrowse(page);
  await clearManifestVersion(page);
  await chooseBrowseChampion(page, "Ahri");
  await release(page, 103, [3089]);
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#rec-empty")).toBeHidden();
  await expect(page.locator("#rec-champion-name")).toHaveText("Ahri");
  await expect(page.locator('#rec-content img[src$="/3089.png"]').first()).toBeVisible();
});

test("SS10 cold manifest resolution finishes the browsed champion item quick picks", async ({ page }) => {
  await openBuilds(page);
  await clearManifestVersion(page);
  await chooseChampion(page, "Jinx");
  await metadataSettled(page);
  const requested = await page.evaluate(() => window.contextRepair.pending.some(entry =>
    !entry.released && entry.command === "fetch_recommendations" && entry.args.championId === 222));
  if (requested) await release(page, 222, [3031]);
  await expectQuickPicks(page, [3031]);
  await expect(page.locator("#build-item-qp-empty")).toBeHidden();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
});

test("SS05 a mode switch during post-provider item loading cannot publish the previous Rift build", async ({ page }) => {
  await openBrowse(page);
  await deferItemLoad(page);
  await chooseBrowseChampion(page, "Ahri");
  await release(page, 103, [3089]);
  await expect.poll(() => page.evaluate(() => window.contextRepair.assets.filter(entry => !entry.released).length)).toBeGreaterThan(0);
  await selectMode(page, "mayhem");
  await pending(page, 103, "MAYHEM");
  await releaseItemLoads(page);
  await expect(page.locator("#rec-content")).toBeHidden();
  await expect(page.locator('.mode-btn[data-mode="mayhem"]')).toHaveAttribute("aria-pressed", "true");
  await release(page, 103, [3074], "MAYHEM");
  await releaseItemLoads(page);
  await expect(page.locator("#rec-content")).toBeVisible();
});

test("SS05 same-mode region synchronization during item loading rejects the obsolete provider response", async ({ page }) => {
  await openBrowse(page);
  await deferItemLoad(page);
  await chooseBrowseChampion(page, "Ahri");
  await release(page, 103, [3089]);
  await expect.poll(() => page.evaluate(() => window.contextRepair.assets.filter(entry => !entry.released).length)).toBeGreaterThan(0);
  await syncRegionFromOtherWindow(page);
  await releaseItemLoads(page);
  await expect(page.locator("#rec-content")).toBeHidden();
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
});

test("SS05 late ProBuilds cannot publish after a same-mode region context change", async ({ page }) => {
  await openBrowse(page, ["fetch_probuilds"]);
  await chooseBrowseChampion(page, "Ahri");
  await release(page, 103, [3089]);
  await expect(page.locator("#rec-content")).toBeVisible();
  await waitForCommand(page, "fetch_probuilds");
  await syncRegionFromOtherWindow(page);
  await releaseSecondary(page, "fetch_probuilds");
  await expect(page.locator("#rec-probuilds .pb-name").filter({ hasText: "SS05 obsolete pro" })).toHaveCount(0);
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
});

test("SS05 late synergies cannot publish after a same-mode region context change", async ({ page }) => {
  await openBrowse(page, ["fetch_synergies"]);
  await chooseBrowseChampion(page, "Ahri");
  await release(page, 103, [3089]);
  await expect(page.locator("#rec-content")).toBeVisible();
  await waitForCommand(page, "fetch_synergies");
  await syncRegionFromOtherWindow(page);
  await releaseSecondary(page, "fetch_synergies");
  await expect(page.locator("#rec-favored .live-matchup-name").filter({ hasText: "Garen" })).toHaveCount(0);
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toHaveAttribute("aria-pressed", "true");
});

test("live SelectionState retains hidden offers but ordinary ARAM and other champions never inherit them", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice");
  await expect(page.locator("#live-mayhem .maug-row")).toHaveCount(3);
  await page.evaluate(() => {
    const fixtures = window.__LOLCOMPANION_PREVIEW_FIXTURES__;
    window.contextSelection = fixtures.augmentSelectionEvents("arena");
    for (const [, snapshot] of Object.values(window.contextSelection)) {
      snapshot.generation = 20;
      snapshot.matchSessionId = "7701:103";
    }
    window.contextLive = {
      inGame: true, championId: 103, champion: "Ahri", queueId: 1740, gameMode: "CHERRY", mapId: 30,
      gameId: 7701, sessionKey: "selection-20", contextGeneration: 20, position: null,
      gameTime: 360, gold: 900, items: [], inventory: [], players: [], events: [], abilities: {},
    };
    window.previewRuntime.emit("live", window.contextLive);
    window.previewRuntime.emit(...window.contextSelection.visible);
  });
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await selectMode(page, "rift");
  await expect(page.locator("#live-mayhem .maug-name")).toHaveText([
    "Preview first augment", "Preview second augment", "Preview third augment",
  ]);
  await page.evaluate(() => window.previewRuntime.emit(...window.contextSelection.hidden));
  await expect(page.locator("#live-mayhem .maug-name")).toHaveText([
    "Preview rerolled augment", "Preview second augment", "Preview third augment",
  ]);
  await page.evaluate(() => window.previewRuntime.emit(...window.contextSelection.visible));
  await expect(page.locator("#live-mayhem .maug-name").first()).toHaveText("Preview rerolled augment");
  await page.evaluate(() => window.previewRuntime.emit(...window.contextSelection.reopened));
  await expect(page.locator("#live-mayhem .tier-badge").first()).toHaveText("C");
  await page.evaluate(() => window.previewRuntime.emit("live", { ...window.contextLive, queueId: 450, gameMode: "ARAM", mapId: 12 }));
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await expect(page.locator("#live-augments")).toBeHidden();
  await page.evaluate(() => window.previewRuntime.emit("live", { ...window.contextLive, championId: 222, champion: "Jinx" }));
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await page.evaluate(() => {
    window.previewRuntime.emit("live", window.contextLive);
    window.previewRuntime.emit(...window.contextSelection.resolved);
  });
  await expect(page.locator("#live-mayhem")).toBeHidden();
});
