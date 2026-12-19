import { expect, expectStableScreenshot, overrideCommands, setMode, test } from "./live-suite.fixture.js";

// The tracker layer is held at full opacity for the baselines; every other
// nondeterministic layer is hidden by the shared helper.
const TRK_CSS = "    .trk { opacity: 1 !important; animation: none !important; }\n";

test("main preview boots without Tauri and exposes navigation", async ({ page }) => {
  await page.goto("/?preview=disconnected&pet=off");
  await expect(page.locator("#dev-preview-badge")).toContainText("DEV PREVIEW");
  await expect(page.locator("#tabs-nav")).toBeVisible();
  await expect(page.locator("#badge-lcu")).not.toHaveClass(/on/);
  // Without a role or whitelisted phase, the line shows the map label of the
  // selected mode, never a raw "None".
  await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
  await expectStableScreenshot(page, "dashboard-disconnected.png", { extraCss: TRK_CSS });

  // Without a match, the two empty-state buttons lead to Champs and Builds.
  await expect(page.locator("#live-empty")).toBeVisible();
  await page.locator("#live-browse-champions").click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await page.locator('.tab[data-tab="live"]').click();
  await page.locator("#live-open-builds").click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
});

test("unknown preview scenarios use the disconnected fixture", async ({ page }) => {
  await page.goto("/?preview=not-a-real-scenario");
  await expect(page.locator("#dev-preview-badge")).toContainText("Scenario: not-a-real-scenario");
  await expect(page.locator("#badge-lcu")).not.toHaveClass(/on/);
  await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
});

// The live and rec buttons open Settings > Overlay directly, not General. The live
// button sits in a hidden compatibility host, so it is clicked programmatically.
for (const button of ["rec-act-overlay", "live-act-overlay"]) {
  test(`${button} opens the Overlay settings subtab with the mounted cards`, async ({ page }) => {
    await page.goto("/?preview=dashboard");
    const tab = button === "rec-act-overlay" ? "builds" : "live";
    await page.locator(`.tab[data-tab="${tab}"]`).click();
    await page.locator(`#${button}`).dispatchEvent("click");
    await expect(page.locator("#tab-settings")).toHaveClass(/active/);
    await expect(page.locator("#subtab-btn-overlay")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#subtab-overlay")).toBeVisible();
    await expect(page.locator("#subtab-appear")).toBeHidden();
    await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
  });
}

for (const viewport of [
  // Fixed minimum 1080×720 (3:2), and the native OP.GG reference 1568×1029.
  // See responsive.spec.js for the rationale.
  { name: "minimum", width: 1080, height: 720 },
  { name: "native", width: 1568, height: 1029 },
]) {
  test(`main navigation fits the ${viewport.name} Tauri viewport`, async ({ page }) => {
    await page.setViewportSize({ width: viewport.width, height: viewport.height });
    await page.goto("/?preview=dashboard");

    const layout = await page.evaluate(() => {
      const navigation = document.querySelector("#tabs-nav");
      const shell = navigation.parentElement;
      const customize = document.querySelector("#customize-btn");
      return {
        document: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
        internalScroll: navigation.scrollWidth > navigation.clientWidth,
        contained: navigation.getBoundingClientRect().right <= shell.getBoundingClientRect().right,
        customizeRight: customize.getBoundingClientRect().right,
      };
    });
    expect(layout.document[0]).toBeLessThanOrEqual(layout.document[1]);
    // Internal nav scrolling is no longer an invariant: with fewer tabs the row
    // fits at native width. What matters is that the body never overflows
    // horizontally and the nav stays inside its container.
    expect(layout.contained).toBe(true);
    expect(layout.customizeRight).toBeLessThanOrEqual(viewport.width);
    await expect(page.locator("#customize-btn")).toBeVisible();
  });
}

test("dashboard DOM contains no unexpected duplicate element ids", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  const duplicates = await page.evaluate(() => {
    const counts = new Map();
    for (const element of document.querySelectorAll("[id]")) {
      counts.set(element.id, (counts.get(element.id) || 0) + 1);
    }
    return [...counts].filter(([, count]) => count > 1).map(([id, count]) => `${id} x${count}`).sort();
  });

  expect(duplicates, "unexpected duplicate DOM ids").toEqual([]);
});

test("browse champion and mode remain separate from the authoritative live pick", async ({ page }) => {
  await page.goto("/?preview=champ-select-ahri&pet=off");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(page.locator("#live-rec")).toBeVisible();
  await page.locator('.tab[data-tab="builds"]').click();
  const recommendations = page.locator("#build-recommendations");
  const search = recommendations.locator("#rec-champ");
  await search.fill("Jinx");
  await search.press("Tab");
  await expect(recommendations.locator("#rec-champion-name")).toHaveText("Jinx");
  await expect(recommendations.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await setMode(page, "aram");
  await page.locator('.tab[data-tab="live"]').click();
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(page.locator("#phase")).toHaveText("Mid");
  await expect(page.locator("#live-rec-meta")).toContainText("Ahri");
  await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
  await page.evaluate(() => {
    for (const [name, payload] of window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["champ-select-nautilus"]) {
      window.previewRuntime.emit(name, payload);
    }
  });
  await expect(page.locator("#champ")).toHaveText("Nautilus");
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(search).toHaveValue("Jinx");
  await expect(recommendations.locator("#rec-champion-name")).toHaveText("Jinx");
});

test("champion-select fixtures render Ahri and Jinx recommendations", async ({ page }) => {
  for (const [scenario, champion] of [["champ-select-ahri", "Ahri"], ["champ-select-jinx", "Jinx"]]) {
    await page.goto(`/?preview=${scenario}&pet=off`);
    await expect(page.locator("#champ")).toHaveText(champion);
    await expect(page.locator("#live-rec")).toBeVisible();
    await expect(page.locator("#live-rec-meta")).toContainText(champion);
    await expect(page.locator("#live-items .item-group")).not.toHaveCount(0);
    await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
    // The lane verdict (draft_intel) and the level plan (skill order and intel)
    // load asynchronously. The screenshot is only stable once both are in, since
    // CI runners are slow enough that they would otherwise land after the image.
    await expect(page.locator("#draft-lane .verdict-chip")).not.toHaveCount(0);
    await expect(page.locator(".draft-plan-cell")).toHaveCount(18);
    if (scenario === "champ-select-ahri") await expectStableScreenshot(page, "champ-select-ahri.png", { extraCss: TRK_CSS });
  }
});

// In-game Rift match, live tab, Terminal tight look at 1080×720.
// Reference: screenshots/01-live-ingame-jinx.jpg.
test("in-game Jinx fixture renders the live tab in the tight Terminal look", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=ingame-jinx");
  await expect(page.locator("#champ")).toHaveText("Jinx");
  await expect(page.locator("#phase")).toContainText("Summoner's Rift");
  await expect(page.locator("#live-rec")).toBeVisible();
  await expect(page.locator("#live-runes .rune-page")).not.toHaveCount(0);
  await expect(page.locator("#draft-lane .verdict-chip")).not.toHaveCount(0);
  await expectStableScreenshot(page, "live-ingame-jinx.png", { extraCss: TRK_CSS });
});

test("five rune paths and both keystone counts stay centered inside the live board", async ({ page }) => {
  await overrideCommands(page, {
    get_static_meta: `(meta) => {
      for (const [id, name, file] of [[8300, 'Inspiration', '7203_Whimsy'], [8400, 'Resolve', '7204_Resolve'], [8200, 'Sorcery', '7202_Sorcery']]) {
        const icon = 'perk-images/Styles/' + file + '.png';
        meta.runes[id] = { name, icon };
        meta.runeTrees.push({ id, name, key: name, icon, slots: [] });
      }
      return meta;
    }`,
  });
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto('/?preview=ingame-jinx');
  for (const count of [4, 3]) {
    if (count === 3) await page.locator('#live-rune-head .loadout-keychip').nth(1).click();
    await expect(page.locator('#live-runes .rune-slot.keystone img')).toHaveCount(count);
    await expect(page.locator('#live-runes .rune-path-icon')).toHaveCount(10);
    const rows = await page.locator('#live-runes .rune-paths, #live-runes .rune-slot.keystone').evaluateAll((rows) => rows.map(row => {
      const box = row.getBoundingClientRect();
      const icons = Array.from(row.querySelectorAll('img'), img => img.getBoundingClientRect());
      return {
        left: icons[0].left - box.left, right: box.right - icons.at(-1).right,
        separate: icons.every((icon, i) => icon.width > 0 && Math.abs(icon.width - icon.height) < 1 && (!i || icon.left > icons[i - 1].right)),
      };
    }));
    expect(rows).toHaveLength(3);
    for (const row of rows) {
      expect(Math.min(row.left, row.right)).toBeGreaterThanOrEqual(-0.1);
      expect(Math.abs(row.left - row.right)).toBeLessThan(1);
      expect(row.separate).toBe(true);
    }
  }
});

test("champ-select surfaces the enemy bot duo before the game starts", async ({ page }) => {
  await page.goto("/?preview=champ-select-jinx");
  await expect(page.locator("#champ")).toHaveText("Jinx");
  // theirTeam[].assignedPosition reaches the UI. The enemy bot duo is already
  // set in the draft, not only once the game starts.
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-app").click();
  await page.locator("#app-log-details summary").click();
  await expect(page.locator("#log")).toContainText("Gegner-Botlane: Caitlyn + Lulu");
});

async function emitAugmentStage(page, revision, stage, mode = "arena") {
  return page.evaluate(({ revision, stage, mode }) => {
    const snapshot = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(revision, stage, mode);
    window.previewRuntime.emit("augment-selection", snapshot);
    return snapshot;
  }, { revision, stage, mode });
}

test("live augment offers require a positive matching current game identity", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const card = page.locator("#live-mayhem");
  await expect(card).toBeVisible();
  const sendLiveIdentity = async (gameId, revision) => page.evaluate(({ gameId, revision }) => {
    const fixture = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-augment-choice"].find(([name]) => name === "live")[1];
    const live = { ...fixture };
    if (gameId == null) delete live.gameId;
    else live.gameId = gameId;
    window.previewRuntime.emit("live", live);
    // Evidence is always fresh, so the rejection has to come from match identity,
    // not from an accidentally expired TTL or mismatched champion or mode data.
    window.previewRuntime.emit("augment-selection", window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(revision));
  }, { gameId, revision });
  await page.evaluate(() => window.previewRuntime.replaySettled());
  await sendLiveIdentity(null, 50);
  await expect(card).toBeHidden();
  await sendLiveIdentity(900099, 51);
  await expect(card).toBeHidden();
  await sendLiveIdentity(900021, 52);
  await expect(card).toBeVisible();
  await expect(card.locator(".maug-name")).toHaveText(["Preview first augment", "Preview second augment", "Preview third augment"]);
});

test("live retains hidden augment choices until explicit resolution or game end", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const card = page.locator("#live-mayhem");
  const names = card.locator(".maug-name");
  await expect(card).toBeVisible();
  await page.evaluate(() => window.previewRuntime.replaySettled());
  await emitAugmentStage(page, 50, "reroll");
  await expect(names).toHaveText(["Preview rerolled augment", "Preview second augment", "Preview third augment"]);
  const observed = await names.allTextContents();
  await emitAugmentStage(page, 51, "hidden");
  await expect(card).toBeVisible();
  await expect(names).toHaveText(observed);
  await expect(card.locator("#live-mayhem-list > .settings-hint").first()).toHaveText(await page.evaluate(() => I18N.t("live.augments.hidden")));
  await emitAugmentStage(page, 52, "reopened");
  await expect(names).toHaveText(observed);
  await expect(card.locator(".tier-badge")).toHaveText(["C", "B", "A"]);
  await emitAugmentStage(page, 53, "resolved");
  await expect(card).toBeHidden();
  await emitAugmentStage(page, 54, "late");
  await expect(card).toBeVisible();
  await expect(names).toHaveCount(3);
  await page.evaluate(() => window.previewRuntime.emit("live", { inGame: false }));
  await expect(card).toBeHidden();
  await emitAugmentStage(page, 55, "visible");
  await expect(card).toBeHidden();
});

async function completeMayhemGame(page, gameId) {
  await page.evaluate(async gameId => {
    // The second startup replay would otherwise put the finished game back in progress.
    await window.previewRuntime.replaySettled();
    const fixture = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-aram-mayhem"].find(([name]) => name === "live")[1];
    window.previewRuntime.emit("live", { ...fixture, gameId, sessionKey: "preview-game-" + gameId });
    window.previewRuntime.emit("live", { inGame: false });
  }, gameId);
}

async function emitMayhemPicks(page, gameId, players) {
  await page.evaluate(({ gameId, players }) => window.previewRuntime.emit("augment-picks", { mode: "mayhem", gameId, players }), { gameId, players });
}

const localPickedAugment = name => ({ name: "Preview local", champion: "Ahri", championId: 103, local: true, ids: [1041], names: [name] });

test("EOG shows confirmed local picks for the completed observed Mayhem game", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await completeMayhemGame(page, 101);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 101, [localPickedAugment("Game A selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Game A selected augment"]);
  await expect(page.locator("#live-mayhem-list .mayhem-champ-tiers-head")).toHaveText(await page.evaluate(() => I18N.t("live.augments.picked")));
  await expect(page.locator("#live-mayhem-list .tier-badge")).toHaveCount(0);
});

test("EOG from game A cannot leak into same-champion same-mode game B", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await completeMayhemGame(page, 101);
  await emitMayhemPicks(page, 101, [localPickedAugment("Game A selected augment")]);
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Game A selected augment"]);
  await completeMayhemGame(page, 102);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 101, [localPickedAugment("Late game A selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 102, [localPickedAugment("Game B selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Game B selected augment"]);
});

test("continuous live connection cannot carry game A EOG into unidentified game B", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  const card = page.locator("#live-mayhem");
  await expect(card).toBeVisible();
  await page.evaluate(async () => {
    await window.previewRuntime.replaySettled();
    const fixture = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-aram-mayhem"].find(([name]) => name === "live")[1];
    window.previewRuntime.emit("live", { ...fixture, gameId: 101, sessionKey: "s1", contextGeneration: 1, gameTime: 600 });
    // Game 2999 stays reachable: no inGame:false between the two observed local
    // sessions. The new match does not have a Riot game ID yet.
    window.previewRuntime.emit("live", { ...fixture, gameId: null, sessionKey: "s2", contextGeneration: 2, gameTime: 5 });
  });
  await expect(card).toBeHidden();
  await emitMayhemPicks(page, 101, [localPickedAugment("Late game A selected augment")]);
  await expect(card).toBeHidden();
  await page.evaluate(() => window.previewRuntime.emit("live", { inGame: false }));
  await expect(card).toBeHidden();
});

test("EOG never substitutes a non-local player for the local Mayhem picks", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await completeMayhemGame(page, 102);
  const other = { ...localPickedAugment("Another player's selected augment"), name: "Preview other", local: false };
  await emitMayhemPicks(page, 102, [other]);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await emitMayhemPicks(page, 102, [other, localPickedAugment("Local game B selected augment")]);
  await expect(page.locator("#live-mayhem")).toBeVisible();
  await expect(page.locator("#live-mayhem-list .maug-row")).toHaveText(["Local game B selected augment"]);
});

test("every control-panel scenario boots its requested stable state", async ({ page }) => {
  // All main-window scenarios boot in one loop, each with a fresh navigation.
  test.setTimeout(180_000);
  await page.goto("/dev-preview.html");
  const links = await page.locator('a[href*="preview="]').evaluateAll((anchors) => anchors.map((anchor) => ({
    href: anchor.getAttribute("href"),
    scenario: new URL(anchor.href).searchParams.get("preview"),
  })));

  await page.goto("/?preview=dashboard");
  // The overlay and loadscreen scenarios are native now: the own process draws
  // them, the browser family only walks the main-window scenarios.
  const nativeOnly = new Set([
    "ingame-augment-choice", "ingame-early", "ingame-full-build", "ingame-gold-short",
    "ingame-jungler", "ingame-mid", "loadscreen", "overlay-hidden",
  ]);
  const scenarios = await page.evaluate(() => Object.keys(window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios));
  expect(links.map((link) => link.scenario).sort()).toEqual(scenarios.filter((name) => !nativeOnly.has(name)).sort());

  for (const link of links) {
    await page.goto(link.href);
    await expect(page.locator("#dev-preview-badge")).toContainText(`Scenario: ${link.scenario}`);
    if (link.scenario === "onboarding") {
      await expect(page.locator("#onboarding-overlay")).toBeVisible();
    } else if (link.scenario === "champ-select-prepick") {
      await expect(page.locator("#sec-pick-advisor")).toBeVisible();
    } else if (link.scenario.startsWith("champ-select") || link.scenario === "degraded-backend") {
      // Lane resolution matches the fixture (middle becomes Mid, bottom becomes ADC).
      // The second banner line shows the role, not the raw phase text.
      const expectedRole = link.scenario === "champ-select-jinx"
        ? "ADC"
        : link.scenario === "champ-select-nautilus"
          ? "Sup"
          : "Mid";
      await expect(page.locator("#phase")).toHaveText(expectedRole);
      await expect(page.locator("#champ")).not.toHaveText("No pick");
    } else if (link.scenario === "end-of-game") {
      await expect(page.locator("#phase")).toHaveText("Ending");
    } else if (link.scenario === "draft-aram-bench") {
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-choices")).toHaveAttribute("data-mode", "ARAM");
    } else if (link.scenario === "draft-active") {
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-my-team")).toBeVisible();
      await expect(page.locator("#draft-their-team")).toBeVisible();
      await expect(page.locator("#draft-my-team-grid .draft-team-cell")).toHaveCount(5);
      await expect(page.locator("#draft-timer")).toBeVisible();
    } else if (link.scenario === "draft-empty") {
      // Nothing picked or banned yet: an honest waiting state instead of an empty grid.
      await expect(page.locator("#live-draft")).toBeVisible();
      await expect(page.locator("#draft-waiting")).toBeVisible();
      await expect(page.locator("#draft-my-team")).toBeHidden();
    } else if (link.scenario === "draft-ended") {
      await expect(page.locator("#live-draft")).toBeHidden();
    } else if (link.scenario === "loading-live") {
      await expect(page.locator("#live-loading")).toBeVisible();
      await expect(page.locator("#live-loading .lv-row")).toHaveCount(10);
    } else if (link.scenario === "loading-roster" || link.scenario === "loading-ended") {
      // Without the live switch, or after the session ends, the live tab stays normal.
      await expect(page.locator("#live-loading")).toBeHidden();
    } else if (link.scenario === "saved-profile") {
      await page.locator('.tab[data-tab="profile"]').click();
      await expect(page.locator("#profile-body .profile-name")).toHaveText("Zeptarus");
      await expect(page.locator("#profile-body .profile-favorite-entry")).not.toHaveCount(0);
    } else if (link.scenario === "tier-top20") {
      await page.locator('.tab[data-tab="recs"]').click();
      await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(20);
      await expect(page.locator("#tier-list-container .tier-list-toggle")).toBeVisible();
    } else if (link.scenario === "ingame-jinx") {
      await expect(page.locator("#phase")).toContainText("Summoner's Rift");
    } else if (link.scenario.startsWith("ingame-aram")) {
      await expect(page.locator("#phase")).toContainText("Howling Abyss");
      // Both queues share the map, but only Mayhem offers augments.
      if (link.scenario !== "ingame-aram-mayhem") {
        await expect(page.locator("#live-aram .alt-champion")).toHaveText("Ahri");
        await expect(page.locator("#live-mayhem")).toBeHidden();
      } else {
        await expect(page.locator("#live-mayhem")).toBeVisible();
        await expect(page.locator("#live-mayhem .maug-name")).toHaveCount(3);
      }
    } else {
      // MainMenu, Lobby and None are no longer shown as phase strings. Without a
      // role or whitelisted phase, the line shows the mode's map label, never a raw "None".
      await expect(page.locator("#phase")).toHaveText("Summoner's Rift");
    }
  }
});

test("preview runtime emits events, coalesces replays, and rejects unknown commands", async ({ page, runtimeFailures }) => {
  await page.goto("/?preview=dashboard");
  // The app's own subscriptions start a replay of their own. The probe has to
  // begin on a quiet runtime, or its listeners join that replay halfway and
  // count one event or none.
  await page.evaluate(() => window.previewRuntime.replaySettled());
  const counts = await page.evaluate(async () => {
    let firstStatusEvents = 0;
    let secondStatusEvents = 0;
    const firstUnlisten = await window.__TAURI__.event.listen("status", () => { firstStatusEvents += 1; });
    const secondUnlisten = await window.__TAURI__.event.listen("status", () => { secondStatusEvents += 1; });
    // The second listener joins the replay the first one started; both see
    // its two emissions, however late a busy page runs the replay's timers.
    await window.previewRuntime.replaySettled();
    firstUnlisten();
    secondUnlisten();

    let payload = null;
    const unlisten = await window.__TAURI__.event.listen("preview-probe", (event) => { payload = event.payload; });
    window.previewRuntime.emit("preview-probe", { ready: true });
    unlisten();
    return { firstStatusEvents, secondStatusEvents, payload };
  });

  let error = "";
  await runtimeFailures.expect({
    type: "console.error",
    message: "[PreviewRuntime] Unhandled invoke command: unknown_preview_command",
  }, async () => {
    error = await page.evaluate(async () => {
      try {
        await window.previewRuntime.invoke("unknown_preview_command", {});
        return "";
      } catch (caught) {
        return caught.message;
      }
    });
  });

  expect(counts.firstStatusEvents).toBe(2);
  expect(counts.secondStatusEvents).toBe(2);
  expect(counts.payload).toEqual({ ready: true });
  expect(error).toBe("[PreviewRuntime] Unhandled invoke command: unknown_preview_command");
});
