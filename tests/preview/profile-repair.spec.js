import { expect, test } from "./live-suite.fixture.js";

async function profile(page, scale = 1) {
  await page.goto(`/?preview=dashboard&scale=${scale}`);
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // The initial cached view is deliberately immediate. Wait for its actual
  // local response and sidebar before injecting a stress profile; otherwise
  // the still-pending initial request replaces the test's profile mid-measurement.
  await expect.poll(() => page.evaluate(() => displayedProfileCached)).toBe(false);
  await expect(page.locator(".teammate-row")).toHaveCount(3);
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

const viewports = [{ width: 1080, height: 720 }, { width: 1280, height: 800 }, { width: 1568, height: 1029 }, { width: 1080, height: 1920 }];
for (const viewport of viewports) for (const scale of [0, 1]) {
  test(`profile values and focus stay inside cards at ${viewport.width}x${viewport.height} scale=${scale}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await profile(page, scale);
    await expect(page.locator("html")).toHaveAttribute("data-autoscale", String(scale));
    await page.evaluate(() => {
      const match = { ...displayedProfileData.matches[1], kills: 99, deaths: 99, assists: 99 };
      const entry = matchRow(match);
      entry.dataset.repairStress = "true";
      document.querySelector(".profile-matches").prepend(entry);
    });
    const entry = page.locator('[data-repair-stress="true"]');
    const row = entry.locator(".match-row");
    await row.scrollIntoViewIfNeeded();
    await expect(row.locator(".match-kda")).toHaveText("99/99/99");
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
    expect(await row.locator(".match-caret").evaluate(node => getComputedStyle(node).transform)).toBe("none");

    // Exercise the renderer with a long Riot-ID and wide stats,
    // rather than changing text after layout (which would miss renderer truncation).
    await entry.locator(".md-side").evaluate(side => {
      const original = matchDetailCache.get(displayedProfileData.matches[1].gameId);
      const data = structuredClone(original);
      data.participants[0].name = "AnExtremelyLongRiotIdentifier #LONG5";
      data.participants[0].kills = 99;
      data.participants[0].deaths = 99;
      data.participants[0].assists = 99;
      const m = displayedProfileData.matches[1];
      const context = LolData.normalizeContext({ ...m, ...data });
      side.replaceWith(mdSideTeams(data.participants, findSelfParticipant(data.participants, m), m.gameId, { entry: null, btn: null }, context));
    });
    const portrait = entry.locator(".md-player-icon-btn").first();
    await portrait.focus();
    await page.keyboard.press("Enter");
    await expect(portrait).toHaveAttribute("aria-expanded", "true");
    const shape = await portrait.evaluate(node => {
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
    await expect(entry.locator(".md-player-name-btn").first()).toHaveText("AnExtremelyLongRiotIdentifier #LONG5");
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
    const clipped = await detail.evaluate(host => [...host.querySelectorAll(".md-player-name-btn, .md-player-name, .md-player-kda, .pd-item, .md-rune-option")].filter(node => {
      const rect = node.getBoundingClientRect(), bounds = host.getBoundingClientRect();
      return rect.left < bounds.left - 1 || rect.right > bounds.right + 1 || rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1 || node.scrollWidth > node.clientWidth + 1;
    }).map(node => node.className));
    expect(clipped).toEqual([]);
    await page.keyboard.press("Enter");
    await expect(portrait).toHaveAttribute("aria-expanded", "false");
  });
}

for (const account of ["own", "foreign", "cached"]) for (const hasRanks of [false, true]) {
  test(`identity actions precede historical ranks and tabs: ${account}, ranks=${hasRanks}`, async ({ page }) => {
    if (!hasRanks) {
      // Replace only the fixture response before main.js captures invoke.
      await page.addInitScript(() => {
        Object.defineProperty(window, "__TAURI__", {
          configurable: true,
          set(value) {
            const invoke = value.core.invoke;
            value.core.invoke = (command, args) => command === "get_season_ranks" ? Promise.resolve([]) : invoke(command, args);
            Object.defineProperty(window, "__TAURI__", { configurable: true, writable: true, value });
          },
        });
      });
    }
    await profile(page);
    if (hasRanks) await expect(page.locator(".profile-season-content")).toBeVisible();
    await page.evaluate(({ account, hasRanks }) => {
      const data = { ...displayedProfileData, gameName: "AnExtremelyLongRiotIdentifier", tagLine: "LONG5", seasonRanks: hasRanks ? displayedProfileData.seasonRanks : [] };
      if (account === "foreign") data.puuid = "preview-foreign-layout";
      profileView = account === "foreign" ? "foreign" : "own";
      renderProfile(data, account === "foreign", account === "cached");
    }, { account, hasRanks });
    await expect(page.locator(".profile-name")).toHaveText("AnExtremelyLongRiotIdentifier");
    const head = page.locator(".profile-head"), hero = page.locator(".profile-hero");
    for (const selector of [".profile-name", ".profile-tag", ".profile-head-icon", ".profile-favorite-toggle"]) {
      inside(await head.locator(selector).boundingBox(), await hero.boundingBox(), selector);
    }
    await separateChildren(head, ":scope > *");
    if (hasRanks) await expect(page.locator(".profile-season-content")).toBeVisible();
    else await expect(page.locator(".profile-season-content")).toBeHidden();
    expect(await page.evaluate(({ hasRanks, account }) => {
      const head = document.querySelector(".profile-head"), ranks = document.querySelector(".profile-season-content"), tabs = document.querySelector(".profile-subtabs");
      const favorites = document.querySelector(".profile-favorites");
      const follows = (a, b) => !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
      const content = account === "foreign" ? document.querySelector(".profile-ranks") : document.querySelector(".profile-subview");
      const order = follows(head, ranks) && follows(ranks, favorites) && follows(favorites, content)
        && (account === "foreign" ? !tabs : follows(ranks, tabs) && follows(tabs, favorites));
      const firstAfterHero = tabs || favorites;
      return order && (!hasRanks || head.getBoundingClientRect().bottom <= ranks.getBoundingClientRect().top)
        && document.querySelector(".profile-hero").getBoundingClientRect().bottom <= firstAfterHero.getBoundingClientRect().top;
    }, { hasRanks, account })).toBe(true);
    await expect(page.locator(".profile-favorite-toggle")).toBeVisible();
    if (account === "cached") await expect(page.locator(".profile-cache-notice")).toBeVisible();
    if (account === "foreign") await expect(page.locator(".profile-back-btn")).toBeVisible();
  });
}

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`profile history contains wheel and keyboard scrolling at ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await profile(page);
    const history = page.locator(".profile-matches");
    await history.evaluate(list => {
      const matches = displayedProfileData.matches;
      list.replaceChildren(...Array.from({ length: 100 }, (_, index) =>
        matchRow({ ...matches[index % matches.length], gameId: 9_000_000 + index })));
      document.querySelector("main").scrollTop = 0;
    });
    await expect(history).toHaveAttribute("tabindex", "0");
    await expect(history).toHaveAttribute("role", "region");
    const state = () => page.evaluate(() => ({
      page: document.querySelector("main").scrollTop,
      history: document.querySelector(".profile-matches").scrollTop,
    }));
    const bounds = await history.evaluate(list => ({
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

    await history.evaluate(list => list.scrollIntoView({ block: "start" }));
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
    await history.evaluate(list => { list.scrollTop = list.scrollHeight; });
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
