import { DICTIONARY, emit, expect, test } from "../live-suite.fixture.js";

const tr = (key, lang) => DICTIONARY[key]?.[lang] ?? DICTIONARY[key]?.en ?? key;

// The draft board of the live tab in the Dioxus app against the preview mock:
// the champ-select surface (teams, bans, spells, timer, the waiting state),
// the pick advisor, the lane matchup with the op.gg win rate and the
// heuristic verdict, the team analysis, trinket and wards, the level plan,
// the lobby scout and the topbar matchup. The race cases hold commands at the
// IPC boundary: every request carries the counter of its chain, and an answer
// of a replaced request never renders, whether it succeeded or failed. The
// cases of champ-detail.spec.js and preview.spec.js that also read the live
// board (Ticket 55) or the overlay windows are carried over without those
// parts.

async function holdCommands(page, commands = []) {
  await page.addInitScript(({ initial }) => {
    const hold = { commands: new Set(initial), pending: [] };
    window.__hold = hold;
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = (command, args) => {
          if (!hold.commands.has(command)) return invoke(command, args);
          return new Promise((resolve, reject) =>
            hold.pending.push({ command, args: structuredClone(args ?? {}), released: false, answer: () => invoke(command, args), resolve, reject })
          );
        };
        installed = value;
      },
    });
  }, { initial: commands });
}

const heldCount = (page, command) =>
  page.evaluate((name) => window.__hold.pending.filter((entry) => !entry.released && entry.command === name).length, command);

// Settles the held requests of `command` (the oldest first), with the mock's
// answer or a rejection with `fail`.
async function settle(page, command, { fail = null, index = null } = {}) {
  await expect.poll(() => heldCount(page, command)).toBeGreaterThan(0);
  await page.evaluate(
    async ({ command, fail, index }) => {
      const open = window.__hold.pending.filter((entry) => !entry.released && entry.command === command);
      const entries = index === null ? open : [open[index]];
      for (const entry of entries) {
        entry.released = true;
        if (fail) entry.reject(fail);
        else entry.resolve(structuredClone(await entry.answer()));
      }
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    },
    { command, fail, index }
  );
}

// Finish both initial emissions before replacing the draft with a manual event.
const scenarioEvents = (page, name) =>
  page.evaluate(async (scenario) => {
    await window.previewRuntime.replaySettled();
    return window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios[scenario];
  }, name);

test("the draft board condenses champ select into one surface of the live tab", async ({ page }) => {
  await page.goto("/?preview=champ-select-prepick");
  const board = page.locator("#live-draft");
  await expect(board).toBeVisible();
  await expect(page.locator("#sec-pick-advisor")).toBeVisible();
  // Before the pick both known enemies are context, without win rates.
  await expect(page.locator("#draft-enemies .draft-enemy")).toHaveCount(2);
  await expect(page.locator("#draft-enemies .draft-wr")).toHaveCount(0);
  await expect(page.locator("#draft-lane")).toBeHidden();

  // After the pick: the lane row Ahri vs Yasuo with the op.gg numbers and the
  // heuristic verdict; the enemy strip would only repeat it.
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(board).toBeVisible();
  await expect(page.locator("#sec-pick-advisor")).toBeHidden();
  const lane = page.locator("#draft-lane");
  await expect(lane).toBeVisible();
  await expect(lane.locator(".draft-lane-side")).toHaveCount(2);
  await expect(lane.locator(".draft-lane-side.opp .draft-lane-name")).toHaveText("Yasuo");
  await expect(lane.locator(".draft-lane-side.opp .draft-wr-pct")).toHaveText("53.6%");
  await expect(lane.locator(".draft-lane-side.opp .draft-wr-games")).toContainText("6,280");
  await expect(lane.locator(".draft-lane-side.opp .verdict-chip")).toHaveText(tr("draft.verdict.FAVORED", "en"));
  await expect(page.locator("#draft-enemies-wrap")).toBeHidden();
  await expect(page.locator("#draft-board-tag")).toHaveText("Mid · Emerald+");
  await expect(page.locator("#draft-comp-warnings .comp-warning")).toHaveCount(1);
  await expect(page.locator("#draft-traits .draft-trait-cell")).toHaveCount(5);
  await expect(page.locator("#draft-trinket")).toBeVisible();
  await expect(page.locator("#draft-trinket-advice .draft-trinket-name")).toBeVisible();
  await expect(page.locator("#draft-ward-tips .draft-ward-tip")).toHaveCount(3);
  await expect(page.locator(".draft-plan-cell")).toHaveCount(18);
  // The heuristic blocks say so.
  await expect(page.locator("#draft-comp .draft-badge")).toHaveText(tr("draft.heuristic", "en"));
  await expect(page.locator("#draft-level-plan .draft-badge")).toHaveText(tr("draft.heuristic", "en"));
  // No second information source: the Champions tab has none of it.
  await expect(page.locator("#tab-recs #sec-draft-intel, #tab-recs #sec-lobby-scout, #tab-recs #col-enemies")).toHaveCount(0);
});

test("the ARAM bench and team-needs consequence stay in champ select only", async ({ page }) => {
  await page.goto("/?preview=draft-aram-bench");
  await expect(page.locator("#draft-choices")).toBeVisible();
  await expect(page.locator("#draft-choices [data-champion-id]")).toHaveCount(12);
  await expect(page.locator("#draft-choices .draft-aram-needs")).toBeVisible();
  await expect(page.locator("#draft-choices .draft-choice-fit")).toHaveCount(1);
  await expect(page.locator("#draft-choices .draft-choice-fit")).toContainText(tr("live.aram.addMagic", "en"));
  await page.goto("/?preview=ingame-aram");
  await expect(page.locator("#draft-choices")).toBeHidden();
  await expect(page.locator("#team-damage")).toBeVisible();
  await expect(page.locator("#team-damage .team-damage-consequence")).not.toHaveCount(0);
  await expect(page.locator("#live-aram-needs")).toBeVisible();
  await expect(page.locator("#live-aram-needs li")).not.toHaveCount(0);
});

test("outside champ select the draft board stays hidden", async ({ page }) => {
  await page.goto("/?preview=ingame-mid");
  await expect(page.locator("#badge-live")).toHaveClass(/on/);
  await expect(page.locator("#live-draft")).toBeHidden();
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#live-draft")).toBeHidden();
});

test("the draft scenarios boot their board states", async ({ page }) => {
  await page.goto("/?preview=draft-active");
  await expect(page.locator("#live-draft")).toBeVisible();
  await expect(page.locator("#draft-my-team")).toBeVisible();
  await expect(page.locator("#draft-their-team")).toBeVisible();
  await expect(page.locator("#draft-my-team-grid .draft-team-cell")).toHaveCount(5);
  await expect(page.locator("#draft-timer")).toBeVisible();
  // Our pick locked with a different hover beside it, the own cell marked.
  await expect(page.locator("#draft-pick-square-row .draft-champ-square")).toHaveCount(2);
  await expect(page.locator("#draft-pick-sub")).toHaveText(`Ahri · ${tr("pos.mid", "en")} · ${tr("draft.state.locked", "en")}`);
  await expect(page.locator("#draft-my-team-grid .draft-team-cell.is-local .draft-team-summoner")).toHaveText(tr("draft.you", "en"));
  // Unrevealed enemies stay unknown, never revealed.
  await expect(page.locator("#draft-their-team-grid .draft-champ-square.unknown")).toHaveCount(3);
  await expect(page.locator("#draft-bans-mine .draft-champ-square")).toHaveCount(1);
  await expect(page.locator("#draft-bans-theirs .draft-champ-square")).toHaveCount(2);
  await expect(page.locator("#draft-spells .draft-spell-icon")).toHaveCount(2);

  await page.goto("/?preview=draft-empty");
  await expect(page.locator("#live-draft")).toBeVisible();
  await expect(page.locator("#draft-waiting")).toBeVisible();
  await expect(page.locator("#draft-waiting")).toHaveText(tr("draft.waiting", "en"));
  await expect(page.locator("#draft-my-team")).toBeHidden();

  await page.goto("/?preview=draft-ended");
  await expect(page.locator("#live-draft")).toBeHidden();

  for (const [scenario, role] of [["champ-select-ahri", "Mid"], ["champ-select-jinx", "ADC"], ["champ-select-nautilus", "Sup"], ["degraded-backend", "Mid"]]) {
    await page.goto(`/?preview=${scenario}`);
    // The second banner line shows the lane, not the raw phase.
    await expect(page.locator("#phase")).toHaveText(role);
    await expect(page.locator("#champ")).not.toHaveText("No pick");
  }
});

test("the phase clock counts down while the live tab shows and catches up at once on return", async ({ page }) => {
  await page.clock.install();
  await page.goto("/?preview=draft-active");
  const clock = page.locator("#draft-timer .draft-timer-clock");
  const seconds = async () => Number(await clock.textContent());
  await expect(page.locator("#draft-timer .draft-timer-phase")).toHaveText(tr("draft.timer.ban_pick", "en"));
  await expect(clock).toHaveText(/^(22|21|20)$/);
  await expect.poll(seconds).toBeLessThan(20);
  // From here no timer fires unless the test runs the clock, so only the
  // switch itself can move the clock after the return.
  await page.clock.pauseAt(await page.evaluate(() => Date.now() + 100));
  const before = await seconds();
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator('.tab[data-tab="profile"]')).toHaveAttribute("aria-selected", "true");
  // Five seconds on another tab: its interval ticks draw nothing.
  await page.clock.runFor(5000);
  expect(await seconds()).toBe(before);
  await page.locator('.tab[data-tab="live"]').click();
  await expect(page.locator('.tab[data-tab="live"]')).toHaveAttribute("aria-selected", "true");
  // The last tick before the pause drew `before` up to a second early.
  await expect(clock).toHaveText(new RegExp(`^(${before - 5}|${before - 6})$`), { timeout: 500 });
});

test("an older champ-select snapshot never overwrites a newer one", async ({ page }) => {
  await page.goto("/?preview=draft-active");
  await expect(page.locator("#draft-my-team-grid .draft-team-cell")).toHaveCount(5);
  const [, active] = (await scenarioEvents(page, "draft-active")).find(([name]) => name === "champ-select");
  const [, empty] = (await scenarioEvents(page, "draft-empty")).find(([name]) => name === "champ-select");
  // A newer empty draft, then the older full one arriving late.
  await emit(page, "champ-select", { ...empty, seq: active.seq + 5 });
  await expect(page.locator("#draft-waiting")).toBeVisible();
  await emit(page, "champ-select", { ...active, seq: active.seq + 1 });
  await expect(page.locator("#draft-waiting")).toBeVisible();
  await expect(page.locator("#draft-my-team")).toBeHidden();
  // The same number again changes nothing either.
  await emit(page, "champ-select", { ...active, seq: active.seq + 5 });
  await expect(page.locator("#draft-my-team")).toBeHidden();
  await emit(page, "champ-select", { ...active, seq: active.seq + 6 });
  await expect(page.locator("#draft-my-team")).toBeVisible();
});

test("a late advisor answer after the own pick is dropped, success or failure", async ({ page }) => {
  await holdCommands(page, ["get_pick_suggestions"]);
  await page.goto("/?preview=champ-select-prepick");
  await expect(page.locator("#sec-pick-advisor .state-card--loading")).toBeVisible();
  await expect.poll(() => heldCount(page, "get_pick_suggestions")).toBe(1);
  // A second open draft with other enemies asks again; then the pick.
  const [, prepick] = (await scenarioEvents(page, "champ-select-prepick")).find(([name]) => name === "champ-select");
  await emit(page, "champ-select", { ...prepick, enemies: prepick.enemies.slice(0, 1), enemyPositions: prepick.enemyPositions.slice(0, 1) });
  await expect.poll(() => heldCount(page, "get_pick_suggestions")).toBe(2);
  await settle(page, "get_pick_suggestions", { index: 0 });
  await expect(page.locator("#sec-pick-advisor .state-card--loading")).toBeVisible();
  const [, ahri] = (await scenarioEvents(page, "champ-select-ahri")).find(([name]) => name === "champ-select");
  await emit(page, "champ-select", ahri);
  await expect(page.locator("#sec-pick-advisor")).toBeHidden();
  await settle(page, "get_pick_suggestions", { fail: "late" });
  await expect(page.locator("#sec-pick-advisor")).toBeHidden();
  await expect(page.locator(".pick-advisor-row")).toHaveCount(0);
});

test("a late analysis of the previous pick never lands on the new one", async ({ page }) => {
  await holdCommands(page, ["get_draft_intel"]);
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect.poll(() => heldCount(page, "get_draft_intel")).toBe(1);
  const [, jinx] = (await scenarioEvents(page, "champ-select-jinx")).find(([name]) => name === "champ-select");
  await emit(page, "champ-select", jinx);
  await expect(page.locator("#champ")).toHaveText("Jinx");
  await expect.poll(() => heldCount(page, "get_draft_intel")).toBe(2);
  // Ahri's analysis arrives late: no verdict, no trinket for Jinx from it.
  await settle(page, "get_draft_intel", { index: 0 });
  await expect(page.locator("#draft-trinket")).toBeHidden();
  await expect(page.locator("#draft-lane .verdict-chip")).toHaveCount(0);
  await settle(page, "get_draft_intel");
  await expect(page.locator("#draft-trinket")).toBeVisible();
  await expect(page.locator("#draft-lane .verdict-chip")).toHaveCount(2);
});

test("a scout answer belongs to the row that asked, and a failure shows on that row", async ({ page }) => {
  await holdCommands(page, ["get_profile_for"]);
  await page.goto("/?preview=champ-select-jinx");
  const [, jinx] = (await scenarioEvents(page, "champ-select-jinx")).find(([name]) => name === "champ-select");
  await expect.poll(() => heldCount(page, "get_profile_for")).toBe(1);
  // A second teammate joins: the lobby is asked anew, two rows.
  await emit(page, "champ-select", { ...jinx, allies: [...jinx.allies, { championId: 40, name: "Janna", puuid: "preview-ally-janna" }] });
  const rows = page.locator("#lobby-scout-list .scout-row");
  await expect(rows).toHaveCount(2);
  await expect.poll(() => heldCount(page, "get_profile_for")).toBe(3);
  // The first lobby's late answer changes nothing.
  await settle(page, "get_profile_for", { index: 0 });
  await expect(rows.nth(0).locator(".scout-stat")).toHaveText(tr("scout.loading", "en"));
  // The new lobby: Janna fails, Thresh answers.
  await settle(page, "get_profile_for", { index: 1, fail: "lcu 500" });
  await expect(rows.nth(1).locator(".scout-stat")).toHaveText(tr("scout.error", "en"));
  await expect(rows.nth(0).locator(".scout-stat")).toHaveText(tr("scout.loading", "en"));
  await settle(page, "get_profile_for");
  await expect(rows.nth(0).locator(".scout-stat")).toHaveText("GOLD II · 55.0%");
  await expect(rows.nth(0).locator(".scout-mastery")).toContainText("Thresh");
});

test("the topbar shows the champ-select matchup as chips", async ({ page }) => {
  await page.goto("/?preview=champ-select-jinx");
  await expect(page.locator("#champ")).toHaveText("Jinx");
  const chips = page.locator("#banner-matchup .mu-chip");
  await expect(page.locator("#banner-matchup")).toBeVisible();
  await expect(chips).toHaveCount(3);
  await expect(chips.nth(0).locator(".mu-name")).toHaveText("Jinx");
  await expect(chips.nth(1).locator(".mu-name")).toHaveText("Caitlyn");
  await expect(chips.nth(2).locator(".mu-name")).toHaveText("Lulu");
  await expect(page.locator("#banner-matchup .mu-vs")).toHaveText(tr("compare.vs", "en"));
  await expect(page.locator("#champ-vs")).toBeHidden();
});

test("a language switch redraws the board in the new language", async ({ page }) => {
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator(".draft-plan-cell")).toHaveCount(18);
  await expect(page.locator("#draft-lane .verdict-chip")).toHaveText(tr("draft.verdict.FAVORED", "en"));
  await page.evaluate(() => window.__TAURI__.core.invoke("storage_set", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await expect(page.locator("#draft-lane .verdict-chip")).toHaveText(tr("draft.verdict.FAVORED", "de"));
  await expect(page.locator("#draft-lane-plan-col .draft-trinket-name")).toHaveText(tr("draft.trinket.yellow", "de"));
  await expect(page.locator("#draft-comp .draft-badge")).toHaveText(tr("draft.heuristic", "de"));
  await expect(page.locator("#draft-level-plan .draft-plan-cell").first()).toHaveAttribute("title", new RegExp(`^${tr("draft.plan.level", "de")} 1 · `));
  for (const key of ["draft.board", "draft.trinket.title", "draft.plan.title", "draft.teamTraits"]) {
    await expect(page.locator(`#live-draft [data-i18n="${key}"]`).first()).toHaveText(tr(key, "de"));
  }
});

test("Enter and Space on an advisor row select its champion once, other keys nothing, and Space does not scroll", async ({ page }) => {
  await page.goto("/?preview=champ-select-prepick");
  const rows = page.locator(".pick-advisor-row");
  await expect(rows).toHaveCount(3);
  const advisorKeys = () => page.evaluate(() => Boolean(window.__companionPickAdvisorKeys));
  await expect.poll(advisorKeys).toBe(true);
  await page.evaluate(() => {
    window.__keys = [];
    window.addEventListener("keydown", (event) => window.__keys.push([event.key, event.defaultPrevented]));
  });
  // One activation is one selection: `selectChampion` stores the pick in
  // lastChamp_v1 once.
  const asked = (id) =>
    page.evaluate((champion) => window.previewRuntime.invokeCalls
      .filter((call) => call.command === "storage_set" && call.args.key === "lastChamp_v1" && JSON.parse(call.args.value).id === champion).length, id);
  const scrolled = () => page.evaluate(() => document.getElementById("main").scrollTop);

  await rows.nth(0).focus();
  for (const key of ["a", "Escape", "Tab"]) await page.keyboard.press(key);
  await page.waitForTimeout(300);
  await expect(page.locator("#tab-live")).toBeVisible();
  expect(await asked(103)).toBe(0);

  await rows.nth(0).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("#tab-recs")).toBeVisible();
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#rec-champ")).toHaveValue("Ahri");
  await expect.poll(() => asked(103)).toBe(1);
  await expect.poll(advisorKeys).toBe(false);
  await page.waitForTimeout(300);
  expect(await asked(103)).toBe(1);

  await page.locator('.tab[data-tab="live"]').click();
  const top = await scrolled();
  await rows.nth(1).focus();
  await page.keyboard.press(" ");
  await expect(page.locator("#tab-recs")).toBeVisible();
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
  await expect.poll(() => asked(222)).toBe(1);
  await page.waitForTimeout(300);
  expect(await asked(222)).toBe(1);
  await page.locator('.tab[data-tab="live"]').click();
  expect(await scrolled()).toBe(top);
  const keys = await page.evaluate(() => window.__keys);
  expect(keys.filter(([key]) => key === "Enter")).toEqual([["Enter", true]]);
  expect(keys.filter(([key]) => key === " ")).toEqual([[" ", true]]);
  expect(keys.filter(([key]) => key === "a")).toEqual([["a", false]]);
});

test("a hidden document stops the clock and showing it catches up at once", async ({ page }) => {
  await page.goto("/?preview=draft-active");
  const clock = page.locator("#draft-timer .draft-timer-clock");
  await expect(clock).toHaveText(/^\d+$/);
  await page.evaluate(() => {
    Object.defineProperty(document, "hidden", { configurable: true, get: () => window.__hidden === true });
    window.__hidden = true;
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await page.waitForTimeout(200);
  const hiddenAt = Number(await clock.textContent());
  await page.waitForTimeout(2600);
  expect(Number(await clock.textContent())).toBe(hiddenAt);
  await page.evaluate(() => {
    window.__hidden = false;
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await expect.poll(async () => Number(await clock.textContent()), { timeout: 250 }).toBeLessThanOrEqual(hiddenAt - 2);
});
