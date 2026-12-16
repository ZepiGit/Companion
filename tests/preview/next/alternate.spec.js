import { DICTIONARY, emit, expect, invokeCalls, overrideCommands, test } from "../live-suite.fixture.js";

async function expectTeamDamage(page) {
  const damage = page.locator("#team-damage");
  await expect(damage).toBeVisible();
  for (const [team, shares] of [["ally", ["60%", "35%", "5%"]], ["enemy", ["20%", "70%", "10%"]]]) {
    const row = damage.locator(`[data-team="${team}"]`);
    await expect(row).toHaveAttribute("data-source", "observed");
    await expect(row.locator(".team-damage-legend b")).toHaveText(shares);
  }
}

test("regular ARAM opens Ahri's standard build and both teams' damage without an augment offer", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await page.goto("/?preview=ingame-aram&pet=off");
  await expect(page.locator("#live-rec")).toBeVisible();
  const aram = page.locator("#live-aram");
  await expect(aram.locator(".alt-mode")).toHaveText("ARAM");
  await expect(aram.locator(".alt-champion")).toHaveText("Ahri");
  const build = aram.locator("#live-items-build");
  await expect(build.locator('img[src$="/1052.png"]').first()).toBeVisible();
  const core = build.locator('.item-line:has(img[src$="/6631.png"])').first();
  await expect(core.locator("img")).toHaveCount(3);
  await expect(core.locator("img").nth(1)).toHaveAttribute("src", /\/3073\.png$/);
  await expect(core.locator("img").nth(2)).toHaveAttribute("src", /\/6333\.png$/);
  await expectTeamDamage(page);
  await expect(page.locator("#live-mayhem")).toBeHidden();
  await expect(aram.locator(".loadout-skill-grid")).toBeVisible();
  const choices = aram.locator(".alt-core-choice");
  await choices.nth(1).click();
  await expect(choices.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(build.locator("#live-alt-selected-core img").last()).toHaveAttribute("src", /\/3065\.png$/);
  await aram.locator("#live-alt-pro-load").click();
  const pro = aram.locator("#live-alt-pro-detail");
  await expect(pro.locator("h4").first()).toHaveText("Faker");
  await aram.locator(".alt-pro-choice").nth(1).click();
  await expect(pro.locator("h4").first()).toHaveText("Chovy");
  await expect(pro.locator(".alt-pro-build img").first()).toHaveAttribute("src", /\/3003\.png$/);
  const overflow = await aram.locator(".alt-live-build, .alt-live-side, .loadout-skill-grid").evaluateAll((nodes) =>
    nodes.filter((node) => node.scrollWidth > node.clientWidth + 2).map((node) => node.className));
  expect(overflow).toEqual([]);
});

test("ARAM Mayhem keeps the observed offer alongside team damage", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  const offer = page.locator("#live-mayhem");
  await expect(offer).toBeVisible();
  await expect(offer.locator("#live-mayhem-mode")).toHaveText(DICTIONARY["queue.mayhem"].en);
  await expect(offer.locator(".maug-name")).toHaveText(["Preview first augment", "Preview second augment", "Preview third augment"]);
  await expectTeamDamage(page);
});

test("Arena shows its prismatic item and keeps the current offer when an older revision arrives", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const arena = page.locator("#live-arena");
  await expect(arena).toBeVisible();
  await expect(arena.locator(".alt-mode")).toHaveText(DICTIONARY["queue.arena"].en);
  await expect(arena.locator('#live-items-build img[src$="/447100.png"]')).toBeVisible();
  await expect(page.locator("#team-damage")).toBeHidden();
  const offer = page.locator("#live-mayhem");
  await expect(offer).toBeVisible();
  await expect(offer.locator("#live-mayhem-mode")).toHaveText(DICTIONARY["queue.arena"].en);
  const first = offer.locator(".maug-name").first();
  await expect(first).toHaveText("Preview first augment");
  await page.evaluate(() => {
    const { augmentSelectionSnapshot } = window.__LOLCOMPANION_PREVIEW_FIXTURES__;
    window.previewRuntime.emit("augment-selection", augmentSelectionSnapshot(50, "reopened"));
    window.previewRuntime.emit("augment-selection", augmentSelectionSnapshot(49, "visible"));
  });
  await expect(first).toHaveText("Preview rerolled augment");
  await expect(offer.locator(".tier-badge")).toHaveText(["C", "B", "A"]);
});

test("the completed ARAM game opens its own review once, even if the live feed ends first", async ({ page }) => {
  // The catalog's only detailed match is Classic. Keep its scoreboard and bind the local row to this ARAM session.
  await overrideCommands(page, {
    get_match_detail: `(answer, args) => {
      const { scenarios, matchDetail, ownProfile } = window.__LOLCOMPANION_PREVIEW_FIXTURES__;
      const events = Object.fromEntries(scenarios["ingame-aram"]);
      const { gameId, queueId, gameMode, championId } = events.live;
      if (args.gameId !== gameId) return answer;
      return { ...matchDetail, gameId, queueId, gameMode, participants: matchDetail.participants.map(player =>
        player.puuid === ownProfile.puuid ? { ...player, puuid: events.summoner.puuid, championId } : player
      ) };
    }`,
  });
  await page.goto("/?preview=ingame-aram&pet=off");
  await expect(page.locator("#live-aram")).toBeVisible();
  await page.evaluate(() => window.previewRuntime.replaySettled());
  await emit(page, "live", { inGame: false });
  await expect(page.locator("#badge-live")).toHaveClass(/off/);
  await emit(page, "gameflow", { phase: "EndOfGame" });
  const review = page.locator("#postgame-review");
  await expect(review).toBeVisible();
  await expect(review.locator(".postgame-heading h2")).toHaveText("ARAM · Ahri");
  await expect(review.locator(".postgame-win")).toHaveText(DICTIONARY["profile.match.victory"].en);
  await expect(review.locator(".postgame-heading span")).toHaveText("31:00");
  await expect(review.locator(".postgame-stats dd").first()).toHaveText("10 / 8 / 5");
  await expect(review.locator(".postgame-hero .postgame-damage")).toHaveText("18900");
  await expect(review.locator(".postgame-player")).toHaveCount(10);
  await review.locator("#postgame-close").click();
  await expect(review).toHaveCount(0);
  await emit(page, "gameflow", { phase: "EndOfGame" });
  await emit(page, "gameflow", { phase: "GameComplete" });
  await expect(page.locator("#phase")).toHaveText("Ending");
  await expect(review).toBeHidden();
  expect(await invokeCalls(page, "get_match_detail")).toEqual([{ gameId: 900020 }]);
});
