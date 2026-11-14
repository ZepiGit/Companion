import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "../live-suite.fixture.js";

// The profile overview of the Dioxus build against the preview mock: identity,
// ranks with the LP sparkline, most played, recurring teammates, the recap and
// the account switcher with its search. These are the overview cases of
// profile-v2-contract.spec.js and profile-repair.spec.js that do not need the
// match history (the history filter, the match rows, the pool and the
// collection are covered by their own specs); the identity-order cases of
// profile-repair.spec.js run unchanged through the manifest. The web build
// publishes the JS globals those specs read (displayedProfileData,
// displayedProfileCached, profileView, renderProfile).

async function openProfile(page, scenario = "dashboard") {
  await page.goto(`/?preview=${scenario}`);
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // Teammate aggregates load late; the overview is count-stable once they arrive.
  await expect(page.locator(".teammate-row").first()).toBeVisible();
}

const invokeCalls = (page, command) =>
  page.evaluate((name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args), command);

test("the overview classifies its touchpoints with exact counts", async ({ page }) => {
  await openProfile(page);
  // Sub-tabs keep their ids and the roving tablist.
  await expect(page.locator(".profile-subtab")).toHaveCount(3);
  for (const id of ["overview", "pool", "collection"]) await expect(page.locator(`#profile-subtab-btn-${id}`)).toHaveCount(1);
  await expect(page.locator(".profile-segment-btn")).toHaveCount(2);
  await expect(page.locator(".recap-champ")).toHaveCount(3);
  await expect(page.locator(".profile-name-search")).toHaveCount(1);

  await expect(page.locator(".rank-card")).toHaveCount(2);
  await expect(page.locator(".rank-card-spark")).toHaveCount(1);
  await expect(page.locator(".lp-delta")).toHaveCount(1);
  await expect(page.locator(".most-played-row")).toHaveCount(3);
  await expect(page.locator(".teammate-row")).toHaveCount(3);
  // The backend sends the last known profile icon ID; the monogram is only the
  // fallback for older data without an icon.
  await expect(page.locator(".teammate-avatar img")).toHaveCount(3);
  await expect(page.locator(".teammate-avatar-fallback")).toHaveCount(0);

  const flexTab = page.locator(".profile-segment-btn").nth(1);
  await flexTab.click();
  await expect(flexTab).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".most-played-row")).toHaveCount(1);
  // Arrow keys move through the queue tabs like the old roving tablist.
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator(".profile-segment-btn").first()).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".most-played-row")).toHaveCount(3);
});

test("the past ranks sit quietly in the hero, one per year", async ({ page }) => {
  await openProfile(page);
  await expect(page.locator(".profile-hero .season-stripe")).toBeVisible();
  const years = await page.locator(".season-badge .season-year").allTextContents();
  expect(years).toEqual(["2025", "2024"]);
  await expect(page.locator(".season-badge").first()).toHaveAttribute("role", "img");
});

test("the LP sparkline is an SVG with the delta of one tier", async ({ page }) => {
  await openProfile(page);
  const card = page.locator(".rank-card").first();
  await expect(card.locator(".lp-sparkline")).toHaveAttribute("role", "img");
  await expect(card.locator(".lp-sparkline")).toHaveAttribute("viewBox", "0 0 220 44");
  await expect(card.locator(".lp-sparkline polyline")).toHaveCount(1);
  await expect(card.locator(".lp-sparkline circle")).toHaveCount(1);
  await expect(card.locator(".lp-delta")).toHaveText(/^[+−±]\d+ LP$/);
  // Flex has no snapshots yet: its card shows the current rank only.
  await expect(page.locator(".rank-card").nth(1).locator(".lp-sparkline")).toHaveCount(0);
});

test("the recap and the sample windows name their real population", async ({ page }) => {
  await openProfile(page);
  for (const available of [101, 37]) {
    const count = Math.min(100, available);
    await page.evaluate((available) => {
      const base = displayedProfileData.matches[0];
      const matches = Array.from({ length: available }, (_, i) => ({
        ...base, gameId: 8_000_000 + i, queueId: 420, gameMode: "CLASSIC",
        championId: i === 100 ? 103 : 21,
      }));
      renderProfile({ ...displayedProfileData, matches });
    }, available);
    await expect(page.locator(".teammate-row").first()).toBeVisible();
    await expect(page.locator(".most-played-row")).toHaveCount(1);
    await expect(page.locator(".most-played-kda")).toContainText(new RegExp(`\\b${count}\\b`));
    await expect(page.locator(".most-played-card .profile-side-meta")).toContainText(new RegExp(`\\b${count}\\b`));
    await expect(page.locator(".profile-recap .recap-wr")).toContainText("%");
    await expect(page.locator(".recap-summary")).toContainText(String(count));
  }
});

test("the profile skin background uses the Data-Dragon slug, not the localized name", async ({ page }) => {
  // The preview catalog has no champion whose display name differs from its
  // slug. Wukong is the original case (profile-v2-contract.spec.js): the file
  // is MonkeyKing_1.jpg. The static meta answer gets his row on its way into
  // the app, so the URL comes from the production path (catalog -> Assets ->
  // profile background).
  await page.addInitScript(() => {
    let tauri;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => tauri,
      set: (value) => {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          const answer = await invoke(command, args);
          if (command === "get_static_meta") {
            answer.champions[62] = { slug: "MonkeyKing", name: "Wukong", title: "the Monkey King", tags: [] };
          }
          return answer;
        };
        tauri = value;
      },
    });
  });
  await openProfile(page);
  await page.evaluate(() => renderProfile({ ...displayedProfileData, backgroundSkinId: 62001 }));
  const background = page.locator(".profile-hero-bg");
  await expect(background).toHaveAttribute("src", /\/img\/champion\/splash\/MonkeyKing_1\.jpg$/);
  expect(await background.getAttribute("src")).not.toContain("Wukong");
  await page.evaluate(() => renderProfile({ ...displayedProfileData, backgroundSkinId: 99999999 }));
  await expect(page.locator(".profile-hero")).toHaveClass(/plain/);
  await expect(page.locator(".profile-hero-bg")).toHaveCount(0);
});

// Teammate icon 29 is loaded by exactly one image, so a route on it can fail
// that image alone. The stub of the fixture serves every image that this
// route lets through.
const ICON_29 = /\/img\/profileicon\/29\.png/;
const ICON_29_FALLBACK = /\/profile-icons\/29\.jpg/;
const firstTeammateIcon = (page) => page.locator(".teammate-row").first().locator(".teammate-avatar img");

// A failed image load is reported twice: as a failed request and as a console
// error naming the same URL. Every URL in the list must produce exactly one of
// each; the nesting makes the collector check them one by one.
async function expectImageFailures(runtimeFailures, urls, action) {
  if (!urls.length) return action();
  const [url, ...rest] = urls;
  return runtimeFailures.expect({ type: "requestfailed", resourceType: "image", url }, () =>
    runtimeFailures.expect({ type: "console.error", url }, () =>
      expectImageFailures(runtimeFailures, rest, action)));
}

async function bootedDashboard(page) {
  await page.goto("/?preview=dashboard");
  await expect.poll(() => page.evaluate(() => window.__companionData?.version ?? "")).toMatch(/^\d+\.\d+\.\d+$/);
  return page.evaluate(() => window.__companionData.version);
}

async function openProfileTab(page) {
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".teammate-row").first()).toBeVisible();
}

test("an image that fails once is retried with a cache-buster before the fallback", async ({ page, runtimeFailures }) => {
  const primary = [];
  const fallback = [];
  await page.route(ICON_29, (route) => {
    primary.push(route.request().url());
    return primary.length === 1 ? route.abort("failed") : route.fallback();
  });
  await page.route(ICON_29_FALLBACK, (route) => {
    fallback.push(route.request().url());
    return route.fallback();
  });
  const version = await bootedDashboard(page);
  const plain = `https://ddragon.leagueoflegends.com/cdn/${version}/img/profileicon/29.png`;
  await expectImageFailures(runtimeFailures, [plain], async () => {
    await openProfileTab(page);
    await expect.poll(() => primary.length).toBe(2);
  });
  expect(primary).toEqual([plain, `${plain}?_lolc_retry=1`]);
  const icon = firstTeammateIcon(page);
  await expect(icon).toHaveAttribute("src", primary[1]);
  await expect(icon).not.toHaveClass(/img-missing/);
  await expect.poll(() => icon.evaluate((img) => img.complete && img.naturalWidth > 0)).toBe(true);
  await page.waitForTimeout(900);
  expect(primary, "the retry is not repeated").toHaveLength(2);
  expect(fallback, "the fallback source is never asked").toEqual([]);
});

test("an image whose retry fails as well moves on to the fallback source", async ({ page, runtimeFailures }) => {
  const primary = [];
  const fallback = [];
  await page.route(ICON_29, (route) => {
    primary.push(route.request().url());
    return route.abort("failed");
  });
  await page.route(ICON_29_FALLBACK, (route) => {
    fallback.push(route.request().url());
    return route.fallback();
  });
  const version = await bootedDashboard(page);
  const plain = `https://ddragon.leagueoflegends.com/cdn/${version}/img/profileicon/29.png`;
  await expectImageFailures(runtimeFailures, [plain, `${plain}?_lolc_retry=1`], async () => {
    await openProfileTab(page);
    await expect.poll(() => fallback.length).toBe(1);
  });
  expect(primary).toEqual([plain, `${plain}?_lolc_retry=1`]);
  const icon = firstTeammateIcon(page);
  await expect(icon).toHaveAttribute("src", fallback[0]);
  await expect(icon).not.toHaveClass(/img-missing/);
  await expect.poll(() => icon.evaluate((img) => img.complete && img.naturalWidth > 0)).toBe(true);
});

test("an image that fails on every source and retry hides itself", async ({ page, runtimeFailures }) => {
  const requested = [];
  for (const route of [ICON_29, ICON_29_FALLBACK]) {
    await page.route(route, (request) => {
      requested.push(request.request().url());
      return request.abort("failed");
    });
  }
  const version = await bootedDashboard(page);
  const plain = `https://ddragon.leagueoflegends.com/cdn/${version}/img/profileicon/29.png`;
  const fallbackPlain = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/29.jpg";
  const urls = [plain, `${plain}?_lolc_retry=1`, fallbackPlain, `${fallbackPlain}?_lolc_retry=1`];
  await expectImageFailures(runtimeFailures, urls, async () => {
    await openProfileTab(page);
    await expect.poll(() => requested.length).toBe(4);
    await expect(firstTeammateIcon(page)).toHaveClass(/img-missing/);
  });
  expect(requested).toEqual(urls);
  await expect(firstTeammateIcon(page)).toBeHidden();
});

test("the account switcher keeps favorites, recents and the snapshot under the old keys", async ({ page }) => {
  await openProfile(page);
  const writes = async () => (await invokeCalls(page, "storage_set")).reduce((all, call) => ({ ...all, [call.key]: call.value }), {});
  await expect.poll(async () => Object.keys(await writes()).sort()).toEqual(expect.arrayContaining([
    "profile_cache_v1_preview-own-puuid", "profile_own_account_v1", "profile_recent_accounts_v1",
  ]));
  const stored = await writes();
  expect(JSON.parse(stored.profile_own_account_v1)).toEqual({
    puuid: "preview-own-puuid", gameName: "Zeptarus", tagLine: "EUW", profileIconId: 4568, level: 215,
  });
  const snapshot = JSON.parse(stored["profile_cache_v1_preview-own-puuid"]);
  expect(snapshot.puuid).toBe("preview-own-puuid");
  expect(typeof snapshot.cachedAt).toBe("number");
  expect(snapshot.matches).toHaveLength(8);

  const toggle = page.locator(".profile-favorite-toggle");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".profile-favorite-open")).toHaveCount(1);
  await expect.poll(async () => (await writes()).profile_favorites_v1).toBe(
    '[{"puuid":"preview-own-puuid","gameName":"Zeptarus","tagLine":"EUW","profileIconId":4568}]',
  );
  await page.locator(".profile-favorite-remove").click();
  await expect(page.locator(".profile-favorite-open")).toHaveCount(0);
  await expect(page.locator(".profile-favorites-empty")).toBeVisible();
});

test("the name opens the summoner search; a miss stays an inline note", async ({ page }) => {
  await openProfile(page);
  const trigger = page.locator(".profile-name-search");
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("#profile-search-row")).toBeHidden();
  await trigger.click();
  await expect(trigger).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(".profile-search-input")).toBeFocused();

  // An empty query only returns the focus.
  await page.locator(".profile-search-go").click();
  await expect(page.locator(".profile-search-input")).toBeFocused();
  expect(await invokeCalls(page, "search_summoner")).toHaveLength(0);

  await page.locator(".profile-search-input").fill("Nobody#EUW");
  await page.locator(".profile-search-input").press("Enter");
  await expect(page.locator(".profile-search-note")).toContainText("Summoner not found");
  expect(await invokeCalls(page, "search_summoner")).toEqual([{ query: "Nobody#EUW" }]);

  // Escape closes only the bar and hands the focus back to the name.
  await page.locator(".profile-search-input").press("Escape");
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
  await expect(trigger).toBeFocused();
  await expect(page.locator(".tab.active")).toHaveAttribute("data-tab", "profile");
});

test("a failed search keeps the raw backend text in a closed disclosure", async ({ page }) => {
  await openProfile(page);
  const raw = "LCU nicht verbunden: Daten konnten nicht geladen werden.\nRiot-Status: 503";
  await page.evaluate((raw) => window.previewRuntime.setCommandFailure("search_summoner", raw), raw);
  await page.locator(".profile-name-search").click();
  await page.locator(".profile-search-input").fill("Real#EUW");
  await page.locator(".profile-search-go").click();
  const note = page.locator(".profile-search-note");
  await expect(note.locator(".state-card--error")).toBeVisible();
  const diagnostic = note.locator("details");
  await expect(diagnostic).toHaveJSProperty("open", false);
  await expect(diagnostic.locator("pre")).toHaveText(raw);
  // The mixed-language raw text is not part of the visible copy.
  await expect(note.locator(".state-card-label")).toHaveText("Profile not available");
});

test("a searched profile opens in the same tab and the back row returns without refetching", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          if (command === "search_summoner") return { puuid: "preview-nebula", gameName: "Nebula", tagLine: "EUW" };
          if (command === "get_profile_for" && args.puuid === "preview-nebula") {
            return {
              puuid: "preview-nebula", gameName: "Nebula", tagLine: "EUW", level: 156, profileIconId: 29,
              ranked: { solo: { tier: "DIAMOND", division: "IV", lp: 25, wins: 142, losses: 128 } },
              mastery: [{ championId: 222, level: 7, points: 250000 }],
              matches: [{ gameId: 1, championId: 222, queueId: 420, gameMode: "CLASSIC", win: true, kills: 1, deaths: 0, assists: 2 }],
            };
          }
          return invoke(command, args);
        };
        Object.defineProperty(window, "__TAURI__", { configurable: true, writable: true, value });
      },
    });
  });
  await openProfile(page);
  const profileFetches = (await invokeCalls(page, "get_profile")).length;
  await page.locator(".profile-name-search").click();
  await page.locator(".profile-search-input").fill("Nebula#EUW");
  await page.locator(".profile-search-go").click();

  await expect(page.locator(".profile-name")).toHaveText("Nebula");
  await expect(page.locator(".profile-back-btn")).toBeVisible();
  await expect(page.locator(".profile-subtabs")).toHaveCount(0);
  await expect(page.locator(".profile-ranks .rank-card")).toHaveCount(2);
  await expect(page.locator(".mastery-cell")).toHaveCount(1);
  await expect(page.locator(".mastery-points")).toHaveText("250K");
  await expect(page.locator(".profile-recap")).toBeVisible();
  // The searched account lands in the recents list with a snapshot.
  const recents = (await invokeCalls(page, "storage_set")).filter((call) => call.key === "profile_recent_accounts_v1").at(-1);
  expect(JSON.parse(recents.value)[0]).toMatchObject({ puuid: "preview-nebula", gameName: "Nebula" });
  // The rail avatar follows the displayed account.
  await expect(page.locator('.tab[data-tab="profile"]')).toHaveAttribute("title", "Nebula #EUW");

  await page.locator(".profile-back-btn").click();
  await expect(page.locator(".profile-name")).toHaveText("Zeptarus");
  await expect(page.locator(".profile-subtabs")).toHaveCount(1);
  expect((await invokeCalls(page, "get_profile")).length).toBe(profileFetches);
});

test("a disconnected client shows the welcome card, not an error (D-27)", async ({ page }) => {
  await page.goto("/?preview=disconnected");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".state-card--nodata")).toBeVisible();
  await expect(page.locator(".state-card--nodata .state-card-label")).toHaveText("No profile yet");
  await expect(page.locator(".state-card--error")).toHaveCount(0);
  // The search is open on the welcome card, the favorites list is empty.
  await expect(page.locator("#profile-search-row")).toBeVisible();
  await expect(page.locator(".profile-favorites-empty")).toBeVisible();
  await expect(page.locator(".profile-hero")).toHaveCount(0);
});

test("the saved profile survives a closed client: snapshot, favorites and recents", async ({ page }) => {
  await page.goto("/?preview=saved-profile");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-cache-notice")).toBeVisible();
  await expect(page.locator(".profile-name")).toHaveText("Zeptarus");
  await expect.poll(() => page.evaluate(() => displayedProfileCached)).toBe(true);
  await expect(page.locator(".profile-favorite-open")).toHaveCount(2);
  // The rail entry carries the saved account.
  await expect(page.locator('.tab[data-tab="profile"]')).toHaveAttribute("title", "Zeptarus #EUW");

  await page.locator(".profile-name-search").click();
  await expect(page.locator(".profile-recent-account")).toHaveCount(2);
  await expect(page.locator(".profile-recent-meta").first()).toContainText("Cached");

  // A favorite opens its stored snapshot while the client is closed.
  await page.locator('.profile-favorite-open[data-puuid="preview-nebula"]').click();
  await expect(page.locator(".profile-name")).toHaveText("Nebula");
  await expect(page.locator(".profile-cache-notice")).toBeVisible();
  await expect(page.locator(".profile-back-btn")).toBeVisible();
  await page.locator(".profile-back-btn").click();
  await expect(page.locator(".profile-name")).toHaveText("Zeptarus");

  // Forgetting a recent account removes it from the list.
  await page.locator(".profile-name-search").click();
  await page.locator(".profile-recent-forget").first().click();
  await expect(page.locator(".profile-recent-account")).toHaveCount(1);
});

test("a rail click returns from a foreign profile to the own account with one fetch", async ({ page }) => {
  await openProfile(page);
  await page.evaluate(() => renderProfile({ ...displayedProfileData, puuid: "preview-foreign", gameName: "Foreign" }, true));
  await expect(page.locator(".profile-back-btn")).toBeVisible();
  const before = (await invokeCalls(page, "get_profile")).length;
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-back-btn")).toHaveCount(0);
  await expect(page.locator(".profile-name")).toHaveText("Zeptarus");
  await expect.poll(async () => (await invokeCalls(page, "get_profile")).length).toBe(before + 1);
});

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`the overview has no horizontal overflow at ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openProfile(page);
    const overflowing = await page.evaluate(() => {
      const out = [];
      for (const sel of [".profile-overview-grid", ".profile-sidebar", ".profile-main", ".rank-card", ".most-played-list", ".teammate-list", ".profile-hero"]) {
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

test("the overview has no axe violations, with the search open and on the welcome card", async ({ page }) => {
  // Three full axe scans: 9-11 s idle, 2-3x that next to a Rust build.
  test.slow(true, "three full axe scans");
  const scan = async () => {
    // Panels and cards fade in; axe samples the settled colors.
    await page.evaluate(async () => {
      await document.fonts.ready;
      const animations = document.getAnimations().filter((animation) => animation.effect?.getTiming().iterations !== Infinity);
      await Promise.allSettled(animations.map((animation) => animation.finished));
    });
    return (await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze()).violations;
  };
  await openProfile(page);
  expect(await scan(), "overview").toEqual([]);
  await page.locator(".profile-name-search").click();
  await expect(page.locator(".profile-search-input")).toBeVisible();
  expect(await scan(), "overview with the search open").toEqual([]);

  await page.goto("/?preview=disconnected");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".state-card--nodata")).toBeVisible();
  expect(await scan(), "welcome card").toEqual([]);
});
