import { DICTIONARY, emit, expect, invokeCalls, overrideCommands, test } from "../live-suite.fixture.js";

async function expectNoLiveProBuilds(page) {
  const live = page.locator("#tab-live");
  await expect(live.locator('[id^="live-alt-pro"], .alt-pro-choice, .alt-pro-build')).toHaveCount(0);
  await expect(live.locator("#live-power-spikes, #live-power-meta")).toHaveCount(0);
  expect(await invokeCalls(page, "fetch_probuilds")).toHaveLength(0);
}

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
  await expectNoLiveProBuilds(page);
  await expect(page.locator("#live-card #live-variants")).toBeHidden();
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(aram).toHaveCount(0);
  await page.locator('.tab[data-tab="live"]').click();
  await expect(choices.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(build.locator("#live-alt-selected-core img").last()).toHaveAttribute("src", /\/3065\.png$/);
  await expect(aram.locator('[id^="live-alt-pro"], .alt-pro-choice')).toHaveCount(0);
  const overflow = await aram.locator(".alt-live-build, .alt-live-side, .loadout-skill-grid").evaluateAll((nodes) =>
    nodes.filter((node) => node.scrollWidth > node.clientWidth + 2).map((node) => node.className));
  expect(overflow).toEqual([]);
});

test("ARAM estimate-only data labels damage and exposes team needs", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-estimate&pet=off");
  const damage = page.locator("#team-damage");
  await expect(damage).toBeVisible();
  await expect(damage.locator('[data-team="ally"]')).toHaveAttribute("data-source", "estimated");
  await expect(damage.locator('[data-team="enemy"]')).toHaveAttribute("data-source", "estimated");
  await expect(damage.locator(".team-damage-consequence")).not.toHaveCount(0);
  // Each team's row names its own source.
  await expect(damage.locator('[data-source="estimated"] > small')).toContainText(
    Array(2).fill(DICTIONARY["live.damage.estimated"].en),
  );
  await expect(page.locator("#live-aram-needs")).toBeVisible();
  await expect(page.locator("#live-aram-needs li")).not.toHaveCount(0);
});

test("ARAM Mayhem keeps the observed offer alongside team damage", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  const offer = page.locator("#live-mayhem");
  await expect(offer).toBeVisible();
  await expect(offer.locator("#live-mayhem-mode")).toHaveText(DICTIONARY["queue.mayhem"].en);
  await expect(offer.locator(".maug-name")).toHaveText(["Preview first augment", "Preview second augment", "Preview third augment"]);
  await expect(offer.locator(".mayhem-offer-grid .mayhem-offer-slot")).toHaveCount(0);
  await expect(offer.locator("#live-mayhem-list .maug-row")).toHaveCount(3);
  await expectTeamDamage(page);
  await expectNoLiveProBuilds(page);

  // An identified offer with recognition is markable even without catalog text.
  await page.evaluate(async () => {
    await window.previewRuntime.replaySettled();
    const snapshot = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(50, "visible", "mayhem");
    snapshot.recognition = { method: "window-capture-ocr", matching: "exact-catalog", catalogPatch: "16.24", catalogLocale: "en_US" };
    snapshot.gamePatch = "16.24.1";
    snapshot.choices.forEach((choice, index) => {
      choice.key = String(1041 + index);
    });
    window.previewRuntime.emit("augment-selection", snapshot);
  });
  const marks = offer.locator("button.mayhem-mark");
  await expect(marks).toHaveCount(3);
  const second = offer.locator('.mayhem-offer-slot[data-slot="1"]');
  await second.locator("button.mayhem-mark").press("Enter");
  await expect(marks).toHaveCount(2);
  await second.locator("button.mayhem-unmark").press("Enter");
  await expect(marks).toHaveCount(3);
});

test("Mayhem enhanced offers show reason, risk, neutral identity, and one spotlight scroll", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem&pet=off");
  const card = page.locator("#live-mayhem");
  await expect(card).toBeVisible();
  const sameOffer = await page.evaluate(async () => {
    await window.previewRuntime.replaySettled();
    const snapshot = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(70, "visible", "mayhem");
    snapshot.recognition = { method: "window-capture-ocr", matching: "exact-catalog", catalogPatch: "16.24", catalogLocale: "en_US" };
    snapshot.gamePatch = "16.24.1";
    snapshot.choices[0].key = "1041";
    snapshot.choices[0].effect = { text: "Repeated spell hits scale this choice.", abilityRefs: ["Q"], stats: ["AP build"], danger: ["Lower survivability"] };
    snapshot.choices[1].key = "1042";
    snapshot.choices[1].identityConfidence = 0.4;
    snapshot.choices[1].effect = { text: "Should not render.", abilityRefs: [], stats: [], danger: ["Unknown risk"] };
    snapshot.choices[2].key = "";
    snapshot.choices[2].identityConfidence = 0;
    window.previewRuntime.emit("augment-selection", snapshot);
    return snapshot;
  });
  await expect(card.locator(".mayhem-offer-grid .mayhem-offer-slot")).toHaveCount(3);
  // An ability reference is a neutral fact, never a reason.
  await expect(card.locator(".mayhem-advice-why")).toHaveCount(0);
  await expect(card.locator('.mayhem-offer-slot[data-slot="0"] .mayhem-advice-more')).toContainText("Q");
  await expect(card.locator(".mayhem-advice-risk")).toContainText("Lower survivability");
  // A neutral slot says so in one muted line and carries no empty badge.
  await expect(card.locator('.mayhem-offer-slot[data-slot="1"] .tier-badge')).toHaveCount(0);
  await expect(card.locator('.mayhem-offer-slot[data-slot="1"] .mayhem-unrated')).toHaveText(DICTIONARY["live.augments.neutral"].en);
  await expect(card.locator(".mayhem-offer-grid ~ .data-provenance")).toHaveCount(1);
  await expect(card.locator('.mayhem-offer-slot[data-slot="1"] button')).toHaveCount(0);
  await expect(card.locator(".mayhem-identity")).toHaveText(`${DICTIONARY["live.augments.confidence"].en} 40%`);
  // Scroll the card out of view. The guard makes sure the scroll really
  // happened, otherwise a repeated spotlight scroll could not be observed.
  const away = await page.evaluate(() => {
    const main = document.getElementById("main");
    main.scrollTop = 320;
    const card = document.getElementById("live-mayhem").getBoundingClientRect();
    return { top: main.scrollTop, hidden: card.top < main.getBoundingClientRect().top };
  });
  // The autoscale zoom makes scrollTop fractional, so later reads compare with
  // the position the browser really took, not with the requested 320.
  expect(away.hidden).toBe(true);
  expect(away.top).toBeGreaterThan(300);
  // Newer stream revisions of the same offer (same offerId and offerRevision,
  // as every OCR tick sends them) must not pull the user back.
  for (const revision of [71, 72, 73]) {
    await emit(page, "augment-selection", { ...sameOffer, revision, observationSequence: revision });
    await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    expect(await page.evaluate(() => document.getElementById("main").scrollTop)).toBe(away.top);
  }
  // Two frames may be shorter than a render. One more snapshot of the same
  // offer changes a visible text; once that text is on screen, every earlier
  // snapshot has been applied, and none of them may have scrolled.
  sameOffer.choices[0].effect.text = "Same offer, later observation.";
  await emit(page, "augment-selection", { ...sameOffer, revision: 74, observationSequence: 74 });
  await expect(card.locator('.mayhem-offer-slot[data-slot="0"] .mayhem-offer-detail')).toHaveText("Same offer, later observation.");
  expect(await page.evaluate(() => document.getElementById("main").scrollTop)).toBe(away.top);
  // Control: a different offer (new offerId and offerRevision) scrolls once.
  await page.evaluate(() => {
    window.previewRuntime.emit("augment-selection", window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, "late", "mayhem"));
  });
  await expect.poll(() => page.evaluate(() => document.getElementById("main").scrollTop)).not.toBe(away.top);
});

test("Arena keeps the generic prismatic row without provider picks", async ({ page }) => {
  // The fallback: a recommendation without `arenaBuild` keeps the generic Arena item rows.
  await overrideCommands(page, { fetch_recommendations: `(answer) => { const { arenaBuild, ...rec } = answer; return { ...rec, prism: [{ ids: [447100], games: 1200 }] }; }` });
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const arena = page.locator("#live-arena");
  await expect(arena.locator('#live-items-build img[src$="/447100.png"]')).toBeVisible();
  await expect(arena.locator(".arena-build")).toHaveCount(0);
  await expect(arena.locator("#live-arena-decision")).toHaveCount(0);
  await expect(arena.locator(".loadout-skill-grid")).toBeVisible();
  await expectNoLiveProBuilds(page);
});

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`Arena shows the provider's picks in the Builds layout at ${viewport.width}×${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/?preview=ingame-augment-choice&pet=off");
    const arena = page.locator("#live-arena");
    const decision = arena.locator("#live-arena-decision");
    await expect(decision).toBeVisible();
    // The scenario starts with an empty inventory: no direction is claimed.
    await expect(decision.locator('[data-arena-note="live.arena.directionUnproven"]')).toHaveText(DICTIONARY["live.arena.directionUnproven"].en);
    await expect(decision.locator('[data-arena-section="direction"]')).toHaveCount(0);
    // Two owned items that share Ability Haste and Health: the next live tick
    // recomputes the decision and names the items, never tags or ids.
    await page.evaluate(() => {
      const live = structuredClone(Object.fromEntries(window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["ingame-augment-choice"]).live);
      live.items = [444636, 223073];
      live.inventory = live.items.map((id) => ({ id, count: 1 }));
      const me = live.players.find((player) => player.isMe);
      me.items = live.items.map((id, slot) => ({ id, count: 1, slot }));
      window.previewRuntime.emit("live", live);
    });
    await expect(decision.locator('[data-arena-section="direction"]')).toBeVisible();
    const reasons = decision.locator("[data-arena-reason]");
    await expect(reasons).toHaveCount(2);
    await expect(reasons.first()).toContainText(DICTIONARY["live.arena.direction.abilityHaste"].en);
    await expect(reasons.first()).toContainText("Experimental Hexplate");
    await expect(reasons.first()).toContainText("Night Harvester");
    for (const text of await reasons.allTextContents()) {
      expect(text).not.toMatch(/AbilityHaste|SpellDamage|\b\d{4,}\b/);
    }
    await expect(decision.locator("#live-arena-priorities [data-arena-priority]")).toHaveCount(3);
    const groups = arena.locator("#live-items-build .arena-build");
    await expect(groups).toBeVisible();
    await expect(arena).toHaveAttribute("data-champion", "Ahri");
    await expect(groups.locator('[data-arena-group="prismatics"] .arena-pick').first()).toHaveAttribute("data-id", "444636");
    const expected = await page.evaluate(() => window.__LOLCOMPANION_PREVIEW_FIXTURES__.arenaBuildAhri);
    for (const group of ["prismatics", "common", "starting", "augments"]) {
      const section = groups.locator(`[data-arena-group="${group}"]`);
      await expect(section.locator("h3")).toHaveText(DICTIONARY[`rec.arena.${group}`].en);
      await expect(section.locator(".arena-shield")).toHaveText(expected[group].map((row) => row.tier));
      await expect(section.locator(".arena-rate")).toHaveText(expected[group].map((row) => `${(row.pickRate * 100).toFixed(1)}%`));
    }
    // The skill order joins the groups; the generic list, the variant picker and the
    // separate grid stay out, and the Builds page keeps its own ids and hide buttons.
    const skills = groups.locator('[data-arena-group="skills"] .arena-skills');
    await expect(skills.locator('th[scope="col"]')).toHaveCount(18);
    await expect(skills.locator('tr[data-key="R"] td.on')).toHaveText(["R", "R", "R"]);
    // Ahri's catalog row carries all four ability files, so every ability row heads with its icon.
    await expect(skills.locator("tr[data-key] .arena-skill-icon")).toHaveCount(4);
    await expect(arena.locator('img[src$="/447100.png"]')).toHaveCount(0);
    await expect(arena.locator(".alt-core-choice, .loadout-skill-grid, #rec-skills, .card-hide-btn")).toHaveCount(0);
    await expectNoLiveProBuilds(page);
    const overflow = await page.evaluate(() => [
      document.documentElement,
      document.getElementById("main"),
      ...document.querySelectorAll("#live-arena .alt-live-build, #live-arena .arena-build, #live-arena .arena-build section, #live-arena .arena-picks, #live-arena .arena-skills"),
    ].filter((node) => node.scrollWidth > node.clientWidth + 1).map((node) => node.id || node.className));
    expect(overflow).toEqual([]);
  });
}

test("Arena keeps the current offer when an older revision arrives", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const arena = page.locator("#live-arena");
  await expect(arena).toBeVisible();
  await expect(arena.locator(".alt-mode")).toHaveText(DICTIONARY["queue.arena"].en);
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

test("Arena accepts a mark after focus loss without reviving priorities", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  const offer = page.locator("#live-mayhem");
  await expect(offer).toBeVisible();
  await page.evaluate(() => window.previewRuntime.replaySettled());
  for (const stage of ["reroll", "hidden"]) {
    await page.evaluate((stage) => {
      const snapshot = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(stage === "hidden" ? 51 : 50, stage);
      snapshot.recognition = { method: "window-capture-ocr", matching: "exact-catalog", catalogPatch: "16.24", catalogLocale: "en_US" };
      snapshot.gameForeground = stage !== "hidden";
      snapshot.choices[0].key = "30";
      window.previewRuntime.emit("augment-selection", snapshot);
    }, stage);
    if (stage === "reroll") {
      await expect(page.locator("#live-spotlight button.mayhem-mark")).toBeVisible();
      await expect(page.locator("#live-arena-priorities")).toBeVisible();
    }
  }
  await expect(offer.locator(".mayhem-held")).toBeVisible();
  await expect(page.locator("#live-arena-priorities")).toHaveCount(0);
  await offer.locator("button.mayhem-mark").press("Enter");
  await expect(offer.locator("button.mayhem-unmark")).toHaveCount(1);
  await expect(page.locator("#live-arena button.arena-unmark")).toHaveCount(0);
  await expect(page.locator("#live-arena-priorities")).toHaveCount(0);
});

test("Arena decision removes a marked augment by keyboard", async ({ page }) => {
  await page.goto("/?preview=ingame-augment-choice&pet=off");
  await expect(page.locator("#live-arena-decision")).toBeVisible();
  await page.evaluate(async () => {
    await window.previewRuntime.replaySettled();
    const fixtures = window.__LOLCOMPANION_PREVIEW_FIXTURES__;
    const live = structuredClone(Object.fromEntries(fixtures.scenarios["ingame-augment-choice"]).live);
    live.items = [444636];
    live.inventory = [{ id: 444636, count: 1 }];
    live.players.find(player => player.isMe).items = [{ id: 444636, count: 1, slot: 0 }];
    window.previewRuntime.emit("live", live);
    const snapshot = fixtures.augmentSelectionSnapshot(60, "visible", "arena");
    snapshot.recognition = { method: "window-capture-ocr", matching: "exact-catalog", catalogPatch: "16.24", catalogLocale: "en_US" };
    snapshot.gamePatch = "16.24.1";
    snapshot.choices.forEach((choice, index) => {
      choice.key = String(30 + index);
    });
    window.previewRuntime.emit("augment-selection", snapshot);
  });
  const mark = page.locator("#live-mayhem button.mayhem-mark").first();
  await expect(mark).toBeVisible();
  await mark.press("Enter");
  const remove = page.locator("#live-arena button.arena-unmark");
  // The current offer owns its single removal control in the offer card;
  // Arena lists only marks from earlier offers.
  await expect(remove).toHaveCount(0);
  const direction = page.locator('#live-arena [data-arena-direction="AbilityHaste"]');
  await expect(direction).toContainText("Preview first augment");
  await page.evaluate(() => {
    const next = window.__LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(61, "late", "arena");
    next.gamePatch = "16.24";
    next.recognition = { method: "window-capture-ocr", matching: "exact-catalog", catalogPatch: "16.24", catalogLocale: "en_US" };
    next.choices[0].key = "11";
    next.choices[0].localizedName = "New offer";
    window.previewRuntime.emit("augment-selection", next);
  });
  await expect(page.locator("#live-mayhem .maug-name").first()).toHaveText("New offer");
  await expect(remove).toHaveCount(1);
  await remove.press("Enter");
  await expect(remove).toHaveCount(0);
  await expect(direction).toHaveCount(0);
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
