import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "../live-suite.fixture.js";

// The match history of the Dioxus build against the preview mock: the filter
// bar, the sync and backfill buttons, the list with its stored-first source
// rule, the expandable rows and their detail, and the long-row, scroll,
// overflow and accessibility gates of profile-repair.spec.js and
// profile-v2-contract.spec.js. Those two specs read JS globals the Dioxus
// build cannot offer (matchRow, matchDetailCache, mdSideTeams), so their
// history cases run here against the rendered DOM instead; the cases that need
// no global (the overview counts, the client windows, the match detail) run
// unchanged through the manifest. The mock's `get_match_history` answers an
// empty list, so the history shows the client's window unless a test makes the
// store answer.

const invokeCalls = (page, command) =>
  page.evaluate((name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args), command);

// Rewrites the answer of commands before the app sees it: each override is the
// source of a function (answer, args) => value.
async function overrideCommands(page, overrides) {
  await page.addInitScript((sources) => {
    const patches = Object.fromEntries(Object.entries(sources).map(([command, source]) => [command, (0, eval)(`(${source})`)]));
    let tauri;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => tauri,
      set: (value) => {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          const answer = await invoke(command, args);
          return patches[command] ? patches[command](answer, args) : answer;
        };
        tauri = value;
      },
    });
  }, overrides);
}

async function openProfile(page, scenario = "dashboard", query = "") {
  await page.goto(`/?preview=${scenario}${query}`);
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // Teammate aggregates load late; the overview is count-stable once they arrive.
  await expect(page.locator(".teammate-row").first()).toBeVisible();
  await expect(page.locator(".match-row").first()).toBeVisible();
}

// The fixture window: eight games — one ARAM (450), five solo (420), two flex (440).
const ROWS = 8;

test("the filter bar asks the store with the chosen queue and keeps the client window as fallback", async ({ page }) => {
  await openProfile(page);
  await expect(page.locator("#history-queue")).toHaveValue("");
  await expect(page.locator(".match-row")).toHaveCount(ROWS);
  await expect(page.locator("#history-note")).toHaveText("Live from client — not synced yet");
  expect((await invokeCalls(page, "get_match_history")).at(-1)).toEqual({ limit: 100, offset: 0, queueId: null });

  await page.locator("#history-queue").selectOption("420");
  await expect(page.locator(".match-row")).toHaveCount(5);
  expect((await invokeCalls(page, "get_match_history")).at(-1)).toEqual({ limit: 100, offset: 0, queueId: 420 });
  await page.locator("#history-queue").selectOption("450");
  await expect(page.locator(".match-row")).toHaveCount(1);
  // The recap and the chart follow the same selection as the list.
  await expect(page.locator(".recap-summary")).toContainText("1 games");

  await page.locator("#history-queue").selectOption("1700");
  await expect(page.locator(".match-row")).toHaveCount(0);
  await expect(page.locator(".history-body .state-card--nodata")).toBeVisible();
  await expect(page.locator("#history-note")).toHaveText("");
  await expect(page.locator(".perf-block")).toHaveCount(0);

  await page.locator("#history-queue").selectOption("");
  await expect(page.locator(".match-row")).toHaveCount(ROWS);
});

const SLOW = "async (answer) => { await new Promise((resolve) => setTimeout(resolve, 600)); return answer; }";

test("the sync button asks the client, holds both buttons while it runs, and reloads the list", async ({ page }) => {
  // The mock answers sync commands at once; a slow answer makes the run visible.
  await overrideCommands(page, { sync_match_history: SLOW });
  await openProfile(page);
  const loads = (await invokeCalls(page, "get_match_history")).length;
  const sync = page.locator(".history-sync").first();
  await sync.click();
  await expect(sync).toBeDisabled();
  await expect(sync).toHaveText("Syncing…");
  await expect(sync).toBeEnabled();
  await expect(sync).toHaveText("Sync");
  expect(await invokeCalls(page, "sync_match_history")).toEqual([{}]);
  expect((await invokeCalls(page, "get_match_history")).length).toBe(loads + 1);
  await expect(page.locator(".match-row")).toHaveCount(ROWS);
});

test("a failed sync names the error and keeps the list", async ({ page }) => {
  await openProfile(page);
  await page.evaluate(() => window.previewRuntime.setCommandFailure("sync_match_history", "disconnected"));
  const loads = (await invokeCalls(page, "get_match_history")).length;
  await page.locator(".history-sync").first().click();
  await expect(page.locator("#history-note")).toHaveText("Sync failed: disconnected");
  expect((await invokeCalls(page, "get_match_history")).length).toBe(loads);
  await expect(page.locator(".match-row")).toHaveCount(ROWS);
  await expect(page.locator(".history-sync").first()).toBeEnabled();
});

test("the sync answer of the client may report a problem without failing", async ({ page }) => {
  await overrideCommands(page, { sync_match_history: "() => ({ error: 'disconnected' })" });
  await openProfile(page);
  await page.locator(".history-sync").first().click();
  await expect(page.locator("#history-note")).toHaveText("Client not connected — cannot sync");
  await expect(page.locator(".match-row")).toHaveCount(ROWS);
});

const KEY_AND_REGION = "(answer) => ({ ...answer, riotApiKey_v1: 'RGAPI-test-secret', recRegion_v1: 'EUW' })";

test("the Riot backfill needs a key and a Riot region, and the key never travels with a command", async ({ page }) => {
  await openProfile(page);
  await expect(page.locator("#history-riot-backfill")).toHaveCount(0);

  const withKey = await page.context().newPage();
  await overrideCommands(withKey, { storage_initialize: KEY_AND_REGION, riot_backfill: SLOW });
  await openProfile(withKey);
  const backfill = withKey.locator("#history-riot-backfill");
  await expect(backfill).toBeVisible();
  await expect(backfill).toHaveText("Full history (Riot API)");
  await expect(withKey.locator("#history-queue, .history-sync")).toHaveCount(3);
  await backfill.click();
  await expect(backfill).toBeDisabled();
  await expect(withKey.locator(".history-sync").first()).toBeEnabled();
  await expect(backfill).toBeEnabled();
  expect(await invokeCalls(withKey, "riot_backfill")).toEqual([{ region: "EUW", count: 100 }]);
  const everything = await withKey.evaluate(() => JSON.stringify(window.previewRuntime.invokeCalls));
  expect(everything).not.toContain("RGAPI");
  expect(await withKey.locator("body").innerHTML()).not.toContain("RGAPI");

  const global = await page.context().newPage();
  await overrideCommands(global, { storage_initialize: "(answer) => ({ ...answer, riotApiKey_v1: 'RGAPI-test-secret', recRegion_v1: 'GLOBAL' })" });
  await openProfile(global);
  await expect(global.locator("#history-riot-backfill")).toHaveCount(0);
});

const STORED = `(answer, args) => args.queueId == null || args.queueId === 420
  ? [9001, 9002, 9003].map((gameId, index) => ({
      gameId, puuid: "preview-own-puuid", championId: 222, queueId: 420, gameMode: "CLASSIC", win: index !== 1,
      kills: 5 + index, deaths: 2, assists: 6, level: 14, cs: 180, gold: 11000, damageDealt: 20000,
      durationSec: 1700, createdAt: Date.now() - (index + 1) * 3600_000, items: [3153], spells: [4, 7],
    }))
  : []`;

test("the stored history wins over the client window, and the recap and the note follow it", async ({ page }) => {
  await overrideCommands(page, { get_match_history: STORED });
  await openProfile(page);
  await expect(page.locator(".match-row")).toHaveCount(3);
  await expect(page.locator("#history-note")).toHaveText("3 games stored locally");
  await expect(page.locator(".profile-recap").locator("xpath=ancestor::div[contains(@class,'profile-section')]").locator(".profile-section-title")).toHaveText("Last 3 games");
  await expect(page.locator(".recap-summary")).toContainText("3 games");
  // The sidebar card still names the client window it is built from.
  await expect(page.locator(".most-played-card .profile-side-meta")).toContainText("8");

  // A filter without stored games falls back to the client's window of that queue.
  await page.locator("#history-queue").selectOption("450");
  await expect(page.locator(".match-row")).toHaveCount(1);
  await expect(page.locator("#history-note")).toHaveText("Live from client — not synced yet");
});

test("the match-history event reloads the own list and leaves a foreign profile alone", async ({ page }) => {
  await openProfile(page);
  const own = (await invokeCalls(page, "get_match_history")).length;
  await page.evaluate(() => window.previewRuntime.emit("match-history", {}));
  await expect.poll(async () => (await invokeCalls(page, "get_match_history")).length).toBe(own + 1);
  await expect(page.locator(".match-row")).toHaveCount(ROWS);
  await expect(page.locator("#history-note")).toHaveText("Live from client — not synced yet");

  await page.evaluate(() => renderProfile(displayedProfileData, true));
  await expect(page.locator(".profile-back-btn")).toBeVisible();
  const before = (await invokeCalls(page, "get_match_history")).length;
  await page.evaluate(() => window.previewRuntime.emit("match-history", {}));
  await page.waitForTimeout(200);
  expect((await invokeCalls(page, "get_match_history")).length).toBe(before);
  await expect(page.locator(".history-bar")).toHaveCount(0);
});

// The store answers only once the test says so, so a list that changes after
// the event can only come from a request the bar made after it.
const STORED_LATER = `(answer, args) => window.__stored ? (${STORED})(answer, args) : answer`;

test("after the match-history event a queue change still updates the list and the note", async ({ page }) => {
  await overrideCommands(page, { get_match_history: STORED_LATER });
  await openProfile(page);
  const own = (await invokeCalls(page, "get_match_history")).length;
  await page.evaluate(() => window.previewRuntime.emit("match-history", {}));
  await expect.poll(async () => (await invokeCalls(page, "get_match_history")).length).toBe(own + 1);
  await expect(page.locator(".match-row")).toHaveCount(ROWS);

  await page.evaluate(() => { window.__stored = true; });
  await page.locator("#history-queue").selectOption("420");
  await expect(page.locator(".match-row")).toHaveCount(3);
  await expect(page.locator("#history-note")).toHaveText("3 games stored locally");
  await expect(page.locator(".recap-summary")).toContainText("3 games");
  await expect(page.locator(".perf-block")).toHaveCount(1);
});

test("after the match-history event the sync button still reloads the list and the note", async ({ page }) => {
  await overrideCommands(page, { get_match_history: STORED_LATER });
  await openProfile(page);
  const own = (await invokeCalls(page, "get_match_history")).length;
  await page.evaluate(() => window.previewRuntime.emit("match-history", {}));
  await expect.poll(async () => (await invokeCalls(page, "get_match_history")).length).toBe(own + 1);
  await expect(page.locator(".match-row")).toHaveCount(ROWS);

  await page.evaluate(() => { window.__stored = true; });
  const sync = page.locator(".history-sync").first();
  await sync.click();
  await expect(page.locator(".match-row")).toHaveCount(3);
  await expect(page.locator("#history-note")).not.toHaveText("Live from client — not synced yet");
  await expect(page.locator(".recap-summary")).toContainText("3 games");
  await expect(sync).toBeEnabled();
});

test("a row opens with Enter and Space, and showing it again does not fetch it again", async ({ page }) => {
  await openProfile(page);
  // The second row is gameId 9_000_001: the fixtures provide its detail and timelines.
  const row = page.locator(".match-row.expandable").nth(1);
  await expect(row).toHaveAttribute("role", "button");
  await expect(row).toHaveAttribute("tabindex", "0");
  await expect(row).toHaveAttribute("aria-expanded", "false");
  await expect(row).not.toHaveAttribute("aria-controls", /.+/);
  await row.focus();
  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("aria-expanded", "true");
  await expect(row).toHaveAttribute("aria-controls", "match-detail-9000001");
  await expect(page.locator("#match-detail-9000001 .md-team")).toHaveCount(2);
  await expect(page.locator(".match-entry.open")).toHaveCount(1);
  expect(await invokeCalls(page, "get_match_detail")).toEqual([{ gameId: 9_000_001 }]);

  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("#match-detail-9000001")).toBeHidden();
  await page.keyboard.press(" ");
  await expect(row).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#match-detail-9000001")).toBeVisible();
  await page.mouse.click(5, 5);
  await row.click();
  await expect(row).toHaveAttribute("aria-expanded", "false");
  expect(await invokeCalls(page, "get_match_detail"), "the panel stays built and is only shown or hidden").toHaveLength(1);
  expect(await invokeCalls(page, "get_match_timeline")).toHaveLength(1);
  expect(await invokeCalls(page, "get_match_v5_timeline")).toHaveLength(1);
});

test("a detail the client cannot give says so, and a failing one keeps its raw text apart", async ({ page }) => {
  await openProfile(page);
  // Any other row has no detail in the mock: neither the client nor the store knows it.
  const other = page.locator(".match-row.expandable").nth(3);
  await other.click();
  await expect(page.locator(".match-detail").last().locator(".match-detail-note")).toHaveText("Details not available");
  expect(await invokeCalls(page, "get_match_details")).toHaveLength(1);

  await page.evaluate(() => window.previewRuntime.setCommandFailure("get_match_detail", "LCU down"));
  await page.locator(".match-row.expandable").nth(4).click();
  const failed = page.locator(".match-detail").last();
  await expect(failed.locator(".state-card--error")).toContainText("Could not load details");
  await expect(failed.locator("details.data-provenance pre")).toHaveText("LCU down");
  await expect(failed.locator("details.data-provenance")).not.toHaveAttribute("open", /.*/);
});

test("a player name opens that player's profile, and the champion icon opens one rune strip at a time", async ({ page }) => {
  await openProfile(page);
  await page.locator(".match-row.expandable").nth(1).click();
  const detail = page.locator("#match-detail-9000001");
  await expect(detail.locator(".md-team")).toHaveCount(2);
  const first = detail.locator(".md-player-icon-btn").first();
  const second = detail.locator(".md-player-icon-btn").nth(1);
  // The loadout mini keeps its items and spells inline; the strip adds runes only and never repeats them.
  const items = await detail.locator(".md-player-loadout .lo-item").count();
  const spells = await detail.locator(".md-player-loadout .lo-spell").count();
  expect(items).toBeGreaterThan(0);
  expect(spells).toBeGreaterThan(0);
  await first.click();
  await expect(first).toHaveAttribute("aria-expanded", "true");
  await expect(detail.locator(".md-player-detail:visible")).toHaveCount(1);
  await expect(detail.locator(".md-player-detail:visible .pd-key")).toHaveCount(1);
  await expect(detail.locator(".md-player-detail:visible .pd-rune")).not.toHaveCount(0);
  await expect(detail.locator(".md-player-detail .pd-item, .md-player-detail .pd-spell")).toHaveCount(0);
  await expect(detail.locator(".md-player-loadout .lo-item")).toHaveCount(items);
  await expect(detail.locator(".md-player-loadout .lo-spell")).toHaveCount(spells);
  await second.click();
  await expect(first).toHaveAttribute("aria-expanded", "false");
  await expect(second).toHaveAttribute("aria-expanded", "true");
  await expect(detail.locator(".md-player-detail:visible")).toHaveCount(1);
  await second.click();
  await expect(detail.locator(".md-player-detail:visible")).toHaveCount(0);

  await detail.locator(".md-player-name-btn").first().click();
  await expect(page.locator(".profile-note, .profile-back-btn").first()).toBeVisible();
  expect(await invokeCalls(page, "get_profile_for")).toEqual([{ puuid: "preview-blue-1" }]);
});

test("the chart draws the two series of the selection, one dot per game", async ({ page }) => {
  await openProfile(page);
  const chart = page.locator(".perf-block");
  await expect(chart).toHaveCount(1);
  await expect(chart.locator(".perf-legend-item")).toHaveCount(2);
  await expect(chart.locator("svg[role=img]")).toHaveAttribute("viewBox", "0 0 600 92");
  await expect(chart.locator('circle[data-series="damage"]')).toHaveCount(ROWS);
  await expect(chart.locator('circle[data-series="kda"]')).toHaveCount(ROWS);
  await expect(chart.locator("polyline")).toHaveCount(2);
  await expect(chart.locator(".perf-ax.left span")).toHaveCount(5);
  await expect(chart.locator(".perf-ax.right span")).toHaveCount(5);
  await expect(chart.locator(".perf-labels span")).toHaveCount(5);
  // A won game is green and a lost one red on the KDA series.
  const fills = await chart.locator('circle[data-series="kda"]').evaluateAll((dots) => [...new Set(dots.map((dot) => dot.getAttribute("fill")))]);
  expect(fills.sort()).toEqual(["var(--state-danger)", "var(--state-success)"]);
});

// A failed image is reported twice: as a failed request and as a console
// error naming the same URL.
test("a row image that fails once is retried with a cache-buster", async ({ page, runtimeFailures }) => {
  // An item icon: the champions tab lists every champion from the first render,
  // so a champion icon is asked for long before the history exists (and the
  // row reuses the loaded image), while only a row asks for this item.
  const requests = [];
  await page.route(/\/img\/item\/3153\.png/, (route) => {
    requests.push(route.request().url());
    return requests.length === 1 ? route.abort("failed") : route.fallback();
  });
  await page.goto("/?preview=dashboard");
  await expect.poll(() => page.evaluate(() => window.__companionData?.version ?? "")).toMatch(/^\d+\.\d+\.\d+$/);
  const version = await page.evaluate(() => window.__companionData.version);
  const plain = `https://ddragon.leagueoflegends.com/cdn/${version}/img/item/3153.png`;
  await runtimeFailures.expect({ type: "requestfailed", resourceType: "image", url: plain }, () =>
    runtimeFailures.expect({ type: "console.error", url: plain }, async () => {
      await page.locator('.tab[data-tab="profile"]').click();
      await expect(page.locator(".match-row").first()).toBeVisible();
      await expect.poll(() => requests.some((url) => url.includes("_lolc_retry=1"))).toBe(true);
    }));
  expect(requests[0]).toBe(plain);
  expect(requests.find((url) => url.includes("_lolc_retry=1"))).toBe(`${plain}?_lolc_retry=1`);
});

// The long-row, scroll, overflow and accessibility gates of the two old specs.

async function profile(page, scale = 1) {
  await page.goto(`/?preview=dashboard&scale=${scale}`);
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // The initial cached view is deliberately immediate. Wait for its actual
  // local response and sidebar before injecting a stress profile.
  await expect.poll(() => page.evaluate(() => displayedProfileCached)).toBe(false);
  await expect(page.locator(".teammate-row")).toHaveCount(3);
  await expect(page.locator(".match-row").first()).toBeVisible();
  await page.evaluate(async () => {
    await document.fonts.ready;
    const animations = document.getAnimations().filter((animation) =>
      animation.effect?.target?.closest?.("#tab-profile") && animation.effect.getTiming().iterations !== Infinity);
    await Promise.allSettled(animations.map((animation) => animation.finished));
  });
}

function inside(inner, outer, message) {
  expect(inner, `${message}: visible bounds`).not.toBeNull();
  expect(outer, `${message}: container bounds`).not.toBeNull();
  expect(inner.x, `${message}: left`).toBeGreaterThanOrEqual(outer.x - 1);
  expect(inner.y, `${message}: top`).toBeGreaterThanOrEqual(outer.y - 1);
  expect(inner.x + inner.width, `${message}: right`).toBeLessThanOrEqual(outer.x + outer.width + 1);
  expect(inner.y + inner.height, `${message}: bottom`).toBeLessThanOrEqual(outer.y + outer.height + 1);
}

async function separateChildren(container, selector) {
  const overlaps = await container.evaluate((host, selector) => {
    const nodes = [...host.querySelectorAll(selector)].filter((node) => node.getClientRects().length);
    const failures = [];
    for (let i = 0; i < nodes.length; i++) for (let j = i + 1; j < nodes.length; j++) {
      const a = nodes[i].getBoundingClientRect(), b = nodes[j].getBoundingClientRect();
      if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1) {
        failures.push([nodes[i].className, nodes[j].className]);
      }
    }
    return failures;
  }, selector);
  expect(overlaps).toEqual([]);
}

const LONG_NAME = "AnExtremelyLongRiotIdentifier #LONG5";
const viewports = [{ width: 1080, height: 720 }, { width: 1280, height: 800 }, { width: 1568, height: 1029 }, { width: 1080, height: 1920 }];
for (const viewport of viewports) for (const scale of [0, 1]) {
  test(`long values and focus stay inside the row and its detail at ${viewport.width}x${viewport.height} scale=${scale}`, async ({ page }) => {
    // The detail of the second game comes with a long Riot ID and wide stats, so
    // the renderer itself has to keep them inside (a text changed after layout
    // would miss its truncation).
    await overrideCommands(page, {
      get_match_detail: `(answer, args) => {
        if (!answer || args.gameId !== 9000001) return answer;
        const data = structuredClone(answer);
        Object.assign(data.participants[0], { name: ${JSON.stringify(LONG_NAME)}, kills: 99, deaths: 99, assists: 99 });
        return data;
      }`,
    });
    await page.setViewportSize(viewport);
    await profile(page, scale);
    await expect(page.locator("html")).toHaveAttribute("data-autoscale", String(scale));
    await page.evaluate(() => {
      const matches = displayedProfileData.matches.map((match, index) => (index === 1 ? { ...match, kills: 99, deaths: 99, assists: 99 } : match));
      renderProfile({ ...displayedProfileData, matches });
    });
    const entry = page.locator(".match-entry").nth(1);
    const row = entry.locator(".match-row");
    await expect(row.locator(".match-kda")).toHaveText("99/99/99");
    await row.scrollIntoViewIfNeeded();
    const rowBox = await row.boundingBox();
    for (const selector of [".match-champbox", ".match-meta", ".match-build", ".match-stats", ".match-kdabox", ".match-kda"]) {
      inside(await row.locator(selector).boundingBox(), rowBox, selector);
    }
    await separateChildren(row, ":scope > *");
    await row.focus();
    await page.keyboard.press("Enter");
    await expect(row).toHaveAttribute("aria-expanded", "true");
    await expect(entry.locator(".md-player-icon-btn").first()).toBeVisible();
    await expect(entry.locator(".md-skill-grid .lv")).toHaveCount(18);
    await expect(entry.locator(".md-gold-panel")).toHaveCount(1);
    expect(await row.locator(".match-caret").evaluate((node) => getComputedStyle(node).transform)).toBe("none");

    const portrait = entry.locator(".md-player-icon-btn").first();
    await portrait.focus();
    await page.keyboard.press("Enter");
    await expect(portrait).toHaveAttribute("aria-expanded", "true");
    const shape = await portrait.evaluate((node) => {
      const button = getComputedStyle(node), image = getComputedStyle(node.querySelector("img"));
      return { button: button.borderRadius, image: image.borderRadius, outline: button.outlineStyle };
    });
    expect(shape.button).toBe(shape.image);
    expect(shape.button).not.toBe("50%");
    expect(shape.outline).not.toBe("none");
    const buttonBox = await portrait.boundingBox(), imageBox = await portrait.locator("img").boundingBox();
    expect(Math.abs(buttonBox.width - imageBox.width)).toBeLessThanOrEqual(1);
    expect(Math.abs(buttonBox.height - imageBox.height)).toBeLessThanOrEqual(1);
    await expect(entry.locator(".md-player-detail .pd-label")).toHaveCount(0);
    await expect(entry.locator(".md-player-name-btn").first()).toHaveText(LONG_NAME);
    await expect(entry.locator(".md-player-kda").first()).toHaveText("99/99/99");

    const detail = entry.locator(".match-detail"), detailBox = await detail.boundingBox();
    for (const selector of [".md-main", ".md-side", ".md-rune-board", ".md-skill-panel"]) {
      inside(await detail.locator(selector).boundingBox(), detailBox, selector);
    }
    await separateChildren(detail, ":scope > *");
    for (const player of await detail.locator(".md-player").all()) {
      const box = await player.boundingBox();
      for (const child of await player.locator(":scope > *").all()) inside(await child.boundingBox(), box, "participant child");
      await separateChildren(player, ":scope > *");
    }
    const clipped = await detail.evaluate((host) => [...host.querySelectorAll(".md-player-name-btn, .md-player-name, .md-player-kda, .pd-item, .md-rune-option")].filter((node) => {
      const rect = node.getBoundingClientRect(), bounds = host.getBoundingClientRect();
      return rect.left < bounds.left - 1 || rect.right > bounds.right + 1 || rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1 || node.scrollWidth > node.clientWidth + 1;
    }).map((node) => node.className));
    expect(clipped).toEqual([]);
    await page.keyboard.press("Enter");
    await expect(portrait).toHaveAttribute("aria-expanded", "false");
  });
}

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`the history contains wheel and keyboard scrolling at ${viewport.width}x${viewport.height}`, async ({ page }) => {
    // 100 rendered rows and real wheel input: 6-8 s idle, 3x that next to a Rust build.
    test.slow(true, "100 rows, real wheel input");
    await page.setViewportSize(viewport);
    await profile(page);
    await page.evaluate(() => {
      const matches = displayedProfileData.matches;
      renderProfile({
        ...displayedProfileData,
        matches: Array.from({ length: 100 }, (_, index) => ({ ...matches[index % matches.length], gameId: 9_000_000 + index })),
      });
      document.querySelector("main").scrollTop = 0;
    });
    const history = page.locator(".profile-matches");
    await expect(page.locator(".match-row")).toHaveCount(100);
    await expect(history).toHaveAttribute("tabindex", "0");
    await expect(history).toHaveAttribute("role", "region");
    const state = () => page.evaluate(() => ({
      page: document.querySelector("main").scrollTop,
      history: document.querySelector(".profile-matches").scrollTop,
    }));
    const bounds = await history.evaluate((list) => ({
      height: list.clientHeight, content: list.scrollHeight,
      pageHeight: document.querySelector("main").scrollHeight,
      overscroll: getComputedStyle(list).overscrollBehaviorY,
    }));
    expect(bounds.height).toBeLessThanOrEqual(380);
    expect(bounds.content).toBeGreaterThan(bounds.height * 10);
    expect(bounds.pageHeight).toBeLessThan(3000);
    expect(bounds.overscroll).toBe("contain");

    await page.mouse.move(180, 360);
    await page.mouse.wheel(0, 320);
    await expect.poll(async () => (await state()).page).toBeGreaterThan(0);
    expect((await state()).history).toBe(0);

    await history.evaluate((list) => list.scrollIntoView({ block: "start" }));
    const box = await history.boundingBox();
    await page.mouse.move(box.x + box.width / 2, Math.min(viewport.height - 100, box.y + 80));
    const before = await state();
    await page.mouse.wheel(0, 320);
    await expect.poll(async () => (await state()).history).toBeGreaterThan(before.history);
    expect((await state()).page).toBe(before.page);

    const lastTeammate = page.locator(".teammate-row").last();
    await lastTeammate.scrollIntoViewIfNeeded();
    const teammate = await lastTeammate.boundingBox();
    expect(teammate.y).toBeGreaterThanOrEqual(44);
    expect(teammate.y + teammate.height).toBeLessThanOrEqual(viewport.height);
    expect((await state()).history).toBeLessThan(bounds.content - bounds.height - 100);

    await history.focus();
    await history.evaluate((list) => { list.scrollTop = list.scrollHeight; });
    const edge = await state();
    const edgeBox = await history.boundingBox();
    await page.mouse.move(edgeBox.x + edgeBox.width / 2, Math.min(viewport.height - 100, edgeBox.y + 80));
    await page.mouse.wheel(0, 320);
    // Wheel delivery is asynchronous even at an already-reached edge.
    await page.waitForTimeout(150);
    expect((await state()).page).toBe(edge.page);
    await page.keyboard.press("Home");
    await expect.poll(async () => (await state()).history).toBe(0);
    await page.keyboard.press("PageDown");
    await expect.poll(async () => (await state()).history).toBeGreaterThan(0);
  });
}

// Overflow gate: no horizontal overflow in the overview with an open detail,
// at both the base and the reference viewport.
for (const vp of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`the history with an open detail has no horizontal overflow at ${vp.width}x${vp.height}`, async ({ page }) => {
    await page.setViewportSize(vp);
    await openProfile(page);
    await page.locator(".match-row.expandable").nth(1).click();
    await expect(page.locator(".md-skill-grid .lv")).toHaveCount(18);
    const overflowing = await page.evaluate(() => {
      const out = [];
      const sels = [
        ".profile-overview-grid", ".profile-sidebar", ".profile-main", ".profile-history", ".history-bar", ".perf-block",
        ".profile-matches", ".match-row", ".match-detail", ".md-main", ".md-side", ".md-rune-board", ".md-skill-grid",
      ];
      for (const sel of sels) {
        for (const el of document.querySelectorAll(sel)) {
          if (el.scrollWidth > el.clientWidth + 2) out.push({ sel, sw: el.scrollWidth, cw: el.clientWidth });
        }
      }
      if (document.documentElement.scrollWidth > document.documentElement.clientWidth + 2) {
        out.push({ sel: "document", sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth });
      }
      return out;
    });
    expect(overflowing).toEqual([]);
  });
}

// Accessibility gate: no WCAG A/AA violations in the history with an open
// detail, an open rune strip, and in the foreign profile's list.
test("the history has no axe violations with an open detail", async ({ page }) => {
  await openProfile(page);
  await page.locator(".match-row.expandable").nth(1).click();
  await expect(page.locator(".md-skill-grid .lv")).toHaveCount(18);
  await page.locator("#match-detail-9000001 .md-player-icon-btn").first().click();
  const scan = async () => (await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze()).violations;
  expect(await scan(), "own history + detail").toEqual([]);
  await page.evaluate(() => renderProfile(displayedProfileData, true));
  await expect(page.locator(".profile-matches .match-row")).toHaveCount(ROWS);
  expect(await scan(), "foreign list").toEqual([]);
});
