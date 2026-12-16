import { readFileSync } from "node:fs";
import { DICTIONARY, VIEWPORTS, axeScan, bootedApp, expect, invokeCalls as calls, setMode, stored, test } from "../live-suite.fixture.js";

// The trends view of the champion page in the Dioxus app: win, pick and ban
// rate by patch and the win rate by game length as SVG charts, the summary
// cards, the states (loading, empty, unavailable, failed with a retry), the
// race rules (an answer of an earlier champion lane, rank, region or of a
// closed panel never renders, `Ok` or `Err`) and the trends link. The cases
// carry over the Node suite of the old page (ui/tests/trends.test.mjs, 11
// cases); the old page drew a canvas through Chart.js, so no case reads one —
// the charts are `svg.trend-chart` inside the same `.trend-canvas-wrap`. The
// mock answers `unavailable` for every series, so the commands are held at the
// IPC boundary and the tests answer them. The file runs inside the manifest-
// registered project family "app".

const SVG = "http://www.w3.org/2000/svg";

// Holds the requests of the listed commands until the test settles them.
// Installed before the mock bridge exists, so the boot requests can be held too.
async function holdCommands(page, commands) {
  await page.addInitScript((initial) => {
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
  }, commands);
}

const held = (page, command) =>
  page.evaluate((name) => window.__hold.pending.filter((entry) => entry.command === name).map((entry) => entry.args), command);

const heldCount = async (page, command) => (await held(page, command)).length;

// Settles the `nth` held request of `command` (0-based, in the order they
// were asked): with `ok` or with a rejection `err`.
async function answer(page, command, nth, { ok = null, err = null }) {
  await expect.poll(() => heldCount(page, command)).toBeGreaterThan(nth);
  await page.evaluate(
    async ({ command, nth, ok, err }) => {
      const entry = window.__hold.pending.filter((candidate) => candidate.command === command)[nth];
      entry.released = true;
      if (err !== null) entry.reject(err);
      else entry.resolve(ok);
      // The answer's microtasks and the paint after them, not a guessed delay.
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    },
    { command, nth, ok, err }
  );
}

async function openChamps(page, hash = "") {
  await bootedApp(page, `champ-select-ahri${hash}`);
}

async function pick(page, name) {
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await page.locator("#champs-view-details").click();
  await page.locator("#rec-champ").fill(name);
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: name }).first().click();
  await expect(page.locator("#rec-champion-name")).toHaveText(name);
}

async function openPage(page, name = "Ahri") {
  await openChamps(page);
  await pick(page, name);
  await expect(page.locator("#rec-content")).toBeVisible();
}

// Another window of the app stores a setting (`app-storage-changed`).
const storeFromOtherWindow = (page, key, value) =>
  page.evaluate(
    ({ key, value }) => window.previewRuntime.emit("app-storage-changed", { key, value, sourceId: "trends-other-window" }),
    { key, value }
  );

// The rank dropdown of the champs tab: its handler stores the rank, hands it
// to the trends view and reloads the champion page.
async function chooseRank(page, label) {
  await page.locator("#rec-tier .dd-btn").click();
  await page.locator("#rec-tier-list .dd-opt").filter({ hasText: label }).click();
  await expect(page.locator("#rec-tier .dd-btn .dd-btn-label")).toHaveText(label);
}

const widthBridge = (page) => page.evaluate(() => Boolean(window.__companionTrendsWidth));

async function chooseRegion(page, value) {
  await expect.poll(() => widthBridge(page)).toBe(true);
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-app").click();
  await expect.poll(() => widthBridge(page)).toBe(false);
  await expect(content(page)).toHaveCount(0);
  await page.locator("#rec-region").selectOption(value);
  await expect.poll(() => stored(page, "recRegion_v1")).toBe(value);
  expect(await heldCount(page, "fetch_champion_trends")).toBe(1);
  expect((await calls(page, "fetch_recommendations")).filter((args) => args.region === value)).toEqual([]);
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await expect(page.locator("#champion-trends-panel")).toBeVisible();
  await expect.poll(() => widthBridge(page)).toBe(true);
}

const content = (page) => page.locator("#champion-trends-content");
const openTrends = async (page) => {
  await page.locator("#champion-view-trends").click();
  await expect(page.locator("#champion-trends-panel")).toBeVisible();
};

async function openBuildRecommendations(page) {
  await page.locator("#champion-view-build").click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await expect(page.locator("#champion-build-panel")).toBeVisible();
}

async function returnToTrends(page) {
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#champs-view-details").click();
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#champion-view-trends")).toHaveAttribute("aria-expanded", "false");
  await openTrends(page);
}

// The provider's answer for a lane: two patches in each rate series and the
// five game-length buckets, as the backend writes them.
const series = (base, ranks = [12, 10]) => [
  { version: "16.14", rate: base - 0.2, rank: ranks[0] },
  { version: "16.15", rate: base, rank: ranks[1] },
];
const ALTERNATE = ["ARAM", "MAYHEM", "ARENA"];
const contract = (position, tier = "emerald", extra = {}) => ({
  status: "available",
  source: "op.gg",
  championId: 103,
  mode: ALTERNATE.includes(position) ? position : "RIFT",
  position: ALTERNATE.includes(position) ? null : position,
  patch: "16.15",
  seriesKind: "patch",
  tier,
  region: "GLOBAL",
  population: 44,
  summary: { winRate: 52, pickRate: 7, banRate: 2, rankDelta: { winRate: -2, pickRate: 1, banRate: 0 } },
  metrics: { winRate: series(52), pickRate: series(7), banRate: series(2) },
  gameLength: [0, 25, 30, 35, 40].map((gameLength, index) => ({ game_length: gameLength, rate: 49 + index, average: 50, rank: 20 - index })),
  ...extra,
});

const DAILY = {
  status: "available", mode: "ARENA", championId: 103, patch: "16.19", seriesKind: "daily", position: null, population: null,
  context: { tier: "all", region: "GLOBAL" },
  metrics: {
    winRate: [
      { version: "2026-09-21", rate: 51, rank: null },
      { version: "2026-09-22", rate: null, rank: null },
      { version: "2026-09-23", rate: 0, rank: null },
    ],
    pickRate: [], banRate: [],
  },
  gameLength: [],
};

async function openHeldModeTrends(page, mode) {
  await holdCommands(page, ["fetch_champion_trends"]);
  await openPage(page);
  await setMode(page, mode);
  await openTrends(page);
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBeGreaterThan(0);
  return held(page, "fetch_champion_trends");
}

// The Trends tab of an open champion page, asking for the lane the page resolved.
async function openHeldTrends(page) {
  await holdCommands(page, ["fetch_champion_trends"]);
  await openPage(page);
  await openTrends(page);
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(1);
}

test("the Trends tab asks for the resolved lane and draws the series as SVG charts", async ({ page }) => {
  await openHeldTrends(page);
  const [args] = await held(page, "fetch_champion_trends");
  expect(args).toEqual({ championId: 103, slug: "Ahri", position: "MID", tier: "emerald", region: "GLOBAL" });
  await expect(content(page).locator(".trends-state.loading")).toBeVisible();
  await expect(page.locator("#champion-trends-panel")).toHaveAttribute("aria-busy", "true");

  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
  await expect(page.locator("#champion-trends-panel")).toHaveAttribute("aria-busy", "false");
  await expect(content(page).locator(".trends-title")).toHaveText("Ahri Trends");
  await expect(content(page).locator(".trends-context")).toContainText("Mid");
  await expect(content(page).locator(".trends-context")).toContainText("16.15");
  await expect(content(page).locator(".trends-summary-card")).toHaveCount(3);
  await expect(content(page).locator(".trends-summary-arrow")).toHaveText(["▲ 2", "▼ 1", "—"]);
  await expect(content(page).locator(".trend-chart-card")).toHaveCount(4);
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
  await expect(content(page).locator("canvas")).toHaveCount(0);
  await expect(content(page).locator(".trend-canvas-wrap > svg")).toHaveCount(4);

  // Every chart is a named image, described by the list of its values.
  const first = content(page).locator("svg.trend-chart").first();
  await expect(first).toHaveAttribute("role", "img");
  await expect(first).toHaveAttribute("aria-label", "Mid Ahri Win rate");
  await expect(page.getByRole("img", { name: "Mid Ahri Win rate", exact: true })).toBeVisible();
  const described = await first.getAttribute("aria-describedby");
  await expect(page.locator(`#${described} li`)).toHaveText(["16.14: 51.80%, #12", "16.15: 52.00%, #10"]);
  await expect(content(page).locator(".trend-chart-card").last().locator("svg")).toHaveAttribute("aria-label", "Mid Ahri Win rate by game length");

  // Each point carries an SVG <title> (not an HTML one) with its values.
  const titles = await content(page).locator("svg.trend-chart").first().locator(".trend-dot > title").evaluateAll((nodes) =>
    nodes.map((node) => ({ ns: node.namespaceURI, text: node.textContent }))
  );
  expect(titles).toEqual([
    { ns: SVG, text: "16.14\nWin rate: 51.80% · 12th" },
    { ns: SVG, text: "16.15\nWin rate: 52.00% · 10th" },
  ]);
  const lengthTitles = await content(page).locator("svg.trend-chart").last().locator(".trend-dot > title").evaluateAll((nodes) =>
    nodes.map((node) => node.textContent)
  );
  expect(lengthTitles[0]).toBe("0-25\nWin rate: 49.00% · 20th\nChampion average: 50.00%");
  expect(lengthTitles).toHaveLength(5);

  // The curve and the colours: the series colour is a token, the fill is the token too.
  const colours = await content(page).locator("svg.trend-chart").evaluateAll((nodes) =>
    nodes.map((node) => ({
      series: node.style.getPropertyValue("--series"),
      stroke: getComputedStyle(node.querySelector(".trend-line")).stroke,
    }))
  );
  expect(colours.map((colour) => colour.series)).toEqual(["var(--trend-win)", "var(--trend-pick)", "var(--trend-ban)", "var(--trend-length)"]);
  expect(colours.map((colour) => colour.stroke)).toEqual(["rgb(200, 170, 110)", "rgb(82, 182, 232)", "rgb(216, 108, 118)", "rgb(155, 124, 255)"]);
  const rank = content(page).locator(".trend-chart-card").first().locator(".trend-rank");
  await expect(rank).toHaveText("10th");
  await expect(rank).toHaveClass(/good/);
  await expect(content(page).locator(".trend-chart-current").first()).toContainText("/ 44");
});

// Settles every held request of `command` that is still open and whose
// arguments `matches` accepts, with the mock's answer changed by `patch`.
async function answerWhere(page, command, matches, patch) {
  await page.evaluate(
    async ({ name, matches, patch }) => {
      const accept = new Function("args", `return (${matches})(args);`);
      const change = new Function("value", `return (${patch})(value);`);
      for (const entry of window.__hold.pending.filter((candidate) => candidate.command === name && !candidate.released && accept(candidate.args))) {
        entry.released = true;
        entry.resolve(change(structuredClone(await entry.answer())));
      }
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    },
    { name: command, matches: matches.toString(), patch: patch.toString() }
  );
}

test("a lane that is not resolved waits; an equal context does not ask again; a new rank asks once", async ({ page }) => {
  // The provider names no lane: the page shows the recommendation, the lane stays AUTO.
  await holdCommands(page, ["fetch_recommendations"]);
  await openChamps(page);
  await pick(page, "Ahri");
  // The champ select of the scenario has the live panel ask for its own
  // recommendation first (the lane the draft names, MID — `loadLiveRecommendations`,
  // like the old page); the champion page's loads are the ones in the AUTO scope.
  // Each of them is answered without a lane, however many there are by now.
  await expect.poll(async () => {
    await answerWhere(page, "fetch_recommendations", (args) => args.position === "AUTO", (rec) => ({ ...rec, position: null }));
    return page.locator("#rec-content").isVisible();
  }).toBe(true);
  await expect(page.locator('.pos-tab[data-pos="AUTO"]')).toHaveClass(/active/);
  await openTrends(page);
  await expect(content(page).locator(".trends-state.empty")).toContainText(DICTIONARY["trends.notRanked"].en);
  await expect(content(page).locator(".trends-state")).toHaveAttribute("role", "status");
  expect(await calls(page, "fetch_champion_trends")).toEqual([]);

  // A lane tab resolves it.
  await page.locator('.pos-tab[data-pos="MID"]').click();
  await expect.poll(async () => (await calls(page, "fetch_champion_trends")).length).toBe(1);
  expect((await calls(page, "fetch_champion_trends"))[0]).toEqual({ championId: 103, slug: "Ahri", position: "MID", tier: "emerald", region: "GLOBAL" });

  // The same rank again is no new context.
  await chooseRank(page, "Emerald+");
  await page.waitForTimeout(300);
  expect(await calls(page, "fetch_champion_trends")).toHaveLength(1);

  await chooseRank(page, "Diamond+");
  await expect.poll(async () => (await calls(page, "fetch_champion_trends")).length).toBe(2);
  expect((await calls(page, "fetch_champion_trends"))[1].tier).toBe("diamond");

  // A rank another window stored reaches no handler here: nothing asks.
  await storeFromOtherWindow(page, "recTier_v1", "master");
  await page.waitForTimeout(300);
  expect(await calls(page, "fetch_champion_trends")).toHaveLength(2);
});

// Settles every held request of `command` that is still open with the mock's
// own answer (the live panel of the scenario asks for recommendations too).
async function releaseAll(page, command) {
  await page.evaluate(async (name) => {
    for (const entry of window.__hold.pending.filter((candidate) => candidate.command === name && !candidate.released)) {
      entry.released = true;
      entry.resolve(await entry.answer());
    }
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  }, command);
}

test("a new rank asks for the lane AUTO resolved to at once, even while the recommendation is held and fails", async ({ page }) => {
  await holdCommands(page, ["fetch_champion_trends", "fetch_recommendations"]);
  await openChamps(page);
  await pick(page, "Ahri");
  // The live panel also asks for Ahri, but only the browse request resolves AUTO.
  const browseRequest = (args) => args.championId === 103 && args.position === "AUTO";
  await expect.poll(async () => (await held(page, "fetch_recommendations")).some(browseRequest)).toBe(true);
  await releaseAll(page, "fetch_recommendations");
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator('.pos-tab[data-pos="AUTO"]')).toHaveClass(/active/);
  await openTrends(page);
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(1);
  expect((await held(page, "fetch_champion_trends"))[0].position).toBe("MID");

  await chooseRank(page, "Diamond+");
  // The reload of the champion page waits for its recommendation; the view asks at once.
  const diamondReload = (args) => browseRequest(args) && args.tier === "diamond";
  await expect.poll(async () => (await held(page, "fetch_recommendations")).some(diamondReload)).toBe(true);
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(2);
  expect((await held(page, "fetch_champion_trends"))[1]).toEqual({ championId: 103, slug: "Ahri", position: "MID", tier: "diamond", region: "GLOBAL" });
  // The selected panel still loads, but the recommendation hides its content.
  await expect(page.locator("#champion-trends-panel")).toHaveAttribute("aria-busy", "true");
  await expect(content(page)).toHaveCount(0);
  await expect.poll(() => widthBridge(page)).toBe(false);

  const reload = (await held(page, "fetch_recommendations")).findIndex(diamondReload);
  await answer(page, "fetch_recommendations", reload, { err: "provider down" });
  const error = page.locator("#rec-empty .state-card--error");
  await expect(error).toBeVisible();
  expect(await heldCount(page, "fetch_champion_trends")).toBe(2);
  await answer(page, "fetch_champion_trends", 1, { ok: contract("MID", "diamond", { patch: "16.19" }) });
  await expect(page.locator("#champion-trends-panel")).toHaveAttribute("aria-busy", "false");
  await expect(content(page)).toHaveCount(0);
  expect(await widthBridge(page)).toBe(false);
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions/103/trends/mid?region=GLOBAL&tier=diamond");

  const beforeRetry = await heldCount(page, "fetch_recommendations");
  await error.locator("button").click();
  await expect.poll(async () => (await held(page, "fetch_recommendations")).slice(beforeRetry).some(diamondReload)).toBe(true);
  await releaseAll(page, "fetch_recommendations");
  await expect(content(page).locator(".trends-context")).toBeVisible();
  await expect(content(page).locator(".trends-context")).toContainText("16.19");
  await expect.poll(() => widthBridge(page)).toBe(true);
  expect(await heldCount(page, "fetch_champion_trends")).toBe(2);
});

test("an alternate mode asks for its own series", async ({ page }) => {
  const asked = await openHeldModeTrends(page, "aram");
  expect(asked.at(-1).position).toBe("ARAM");
  await answer(page, "fetch_champion_trends", asked.length - 1, { ok: contract("ARAM", "all") });
  await expect(content(page).locator(".trends-context")).toContainText("ARAM");
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
});

for (const late of ["ok", "err"]) {
  test(`a late answer of an earlier rank never renders (${late})`, async ({ page }) => {
    await openHeldTrends(page);
    await chooseRank(page, "Diamond+");
    await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(2);
    expect((await held(page, "fetch_champion_trends"))[1]).toMatchObject({ position: "MID", tier: "diamond" });

    await answer(page, "fetch_champion_trends", 1, { ok: contract("MID", "diamond", { patch: "16.19" }) });
    await expect(content(page).locator(".trends-context")).toContainText("16.19");
    const shown = await content(page).innerHTML();
    await answer(page, "fetch_champion_trends", 0, late === "ok" ? { ok: contract("MID", "emerald", { patch: "16.01" }) } : { err: "provider down" });
    expect(await content(page).innerHTML()).toBe(shown);
    await expect(content(page).locator(".trends-state")).toHaveCount(0);
  });

  test(`a late answer of an earlier lane never renders (${late})`, async ({ page }) => {
    await openHeldTrends(page);
    await page.locator('.pos-tab[data-pos="TOP"]').click();
    await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(2);
    expect((await held(page, "fetch_champion_trends"))[1].position).toBe("TOP");

    await answer(page, "fetch_champion_trends", 1, { ok: contract("TOP") });
    await expect(content(page).locator(".trends-context")).toContainText("Top");
    const shown = await content(page).innerHTML();
    await answer(page, "fetch_champion_trends", 0, late === "ok" ? { ok: contract("MID") } : { err: "provider down" });
    expect(await content(page).innerHTML()).toBe(shown);
  });

  test(`a late answer after a region change never renders (${late})`, async ({ page }) => {
    await openHeldTrends(page);
    await chooseRegion(page, "KR");
    await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(2);
    expect((await held(page, "fetch_champion_trends"))[1]).toMatchObject({ position: "MID", region: "KR" });

    await answer(page, "fetch_champion_trends", 1, { ok: contract("MID", "emerald", { region: "KR", patch: "16.22" }) });
    await expect(content(page).locator(".trends-context")).toBeVisible();
    await expect(content(page).locator(".trends-context")).toContainText("KR");
    await expect(content(page).locator(".trends-context")).toContainText("16.22");
    await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions/103/trends/mid?region=KR&tier=emerald");
    const shown = await content(page).innerHTML();
    // The older answer comes from another mode, too: it would also fail the identity check.
    await answer(page, "fetch_champion_trends", 0, late === "ok" ? { ok: contract("TOP") } : { err: "provider down" });
    expect(await content(page).innerHTML()).toBe(shown);
  });

  test(`an answer that comes after the build view is back never renders (${late})`, async ({ page }) => {
    await openHeldTrends(page);
    await openBuildRecommendations(page);
    await answer(page, "fetch_champion_trends", 0, late === "ok" ? { ok: contract("MID") } : { err: "provider down" });
    await expect(content(page).locator("svg.trend-chart")).toHaveCount(0);
    await expect(content(page).locator(".trends-state.error")).toHaveCount(0);
    await expect(page.locator("#champion-trends-panel")).toBeHidden();
    await expect.poll(() => widthBridge(page)).toBe(false);
    await expect(content(page)).toHaveCount(0);
    await returnToTrends(page);
    await expect(content(page).locator(".trends-state.loading")).toBeVisible();
    await answer(page, "fetch_champion_trends", 1, { ok: contract("MID", "emerald", { patch: "16.21" }) });
    await expect(content(page).locator(".trends-context")).toContainText("16.21");
  });
}

test("a lane the page cannot resolve any more empties an older in-flight load", async ({ page }) => {
  await openHeldTrends(page);
  // Another champion without a resolved lane: the lane tab says AUTO again.
  await page.locator('.pos-tab[data-pos="AUTO"]').click();
  await page.locator("#rec-champ").fill("Jinx");
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: "Jinx" }).first().click();
  await expect(page.locator("#rec-champion-name")).toHaveText("Jinx");
  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(0);
  await expect(content(page).locator(".trends-title")).toHaveCount(0);
});

test("a failed load names the failure, keeps the raw text closed and retries", async ({ page }) => {
  await openHeldTrends(page);
  await answer(page, "fetch_champion_trends", 0, { err: "OP.GG offline 503" });
  const box = content(page).locator(".trends-state.error");
  await expect(box).toBeVisible();
  await expect(box).toHaveAttribute("role", "status");
  await expect(box).toHaveAttribute("aria-live", "assertive");
  await expect(box.locator(".trends-state-title")).toHaveText(DICTIONARY["trends.failed"].en);
  await expect(box.locator(".trends-state-title")).not.toContainText(/offline 503|op\.?gg/i);
  const details = box.locator("details.data-provenance");
  expect(await details.evaluate((node) => node.open)).toBe(false);
  await expect(details.locator("pre")).toBeHidden();
  await details.locator("summary").click();
  await expect(details.locator("pre")).toHaveText("OP.GG offline 503");

  // Build navigation stays available while the view shows the failure.
  await openBuildRecommendations(page);
  await returnToTrends(page);
  // Opening again asks again (a new load of the same context); answer it by the retry button instead.
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(2);
  await answer(page, "fetch_champion_trends", 1, { err: "OP.GG offline 503" });
  await content(page).locator("button.trends-retry").click();
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(3);
  await answer(page, "fetch_champion_trends", 2, { ok: contract("MID") });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
});

test("an unavailable mode is not a failure and an error status keeps its retry without a disclosure", async ({ page }) => {
  await openHeldTrends(page);
  await answer(page, "fetch_champion_trends", 0, { ok: { status: "unavailable", mode: "RIFT", position: "MID", reason: "mode-trends-unavailable" } });
  const box = content(page).locator(".trends-state.unavailable");
  await expect(box).toBeVisible();
  await expect(box).toHaveAttribute("role", "status");
  await expect(box.locator("button")).toHaveCount(0);
  await expect(box.locator(".trends-state-title")).toHaveText(DICTIONARY["trends.unavailable"].en);
  await openBuildRecommendations(page);
  await returnToTrends(page);
  await answer(page, "fetch_champion_trends", 1, { ok: { status: "error", reason: "transport", mode: "RIFT", position: "MID" } });
  const failed = content(page).locator(".trends-state.error");
  await expect(failed.locator("button.trends-retry")).toBeVisible();
  await expect(failed.locator("details")).toHaveCount(0);
});

test("an answer for another champion or another mode never becomes visible trend data", async ({ page }) => {
  await openHeldTrends(page);
  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID", "emerald", { championId: 2 }) });
  const wrong = content(page).locator(".trends-state.error");
  await expect(wrong).toBeVisible();
  await expect(wrong.locator(".trends-state-title")).toHaveText(DICTIONARY["trends.failed"].en);
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(0);
  await wrong.locator("details summary").click();
  await expect(wrong.locator("pre")).toHaveText(`Error: ${DICTIONARY["trends.invalid"].en}`);

  // Another mode's series for this lane.
  await wrong.locator("button.trends-retry").click();
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(2);
  await answer(page, "fetch_champion_trends", 1, { ok: contract("ARAM", "all") });
  await expect(content(page).locator(".trends-state.error")).toBeVisible();
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(0);
});

test("a daily Arena series keeps its gaps and invents no rank", async ({ page }) => {
  const asked = await openHeldModeTrends(page, "arena");
  expect(asked.at(-1).position).toBe("ARENA");
  await answer(page, "fetch_champion_trends", asked.length - 1, { ok: DAILY });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(1);
  await expect(content(page).locator(".trend-dot")).toHaveCount(2);
  await expect(content(page).locator(".trend-marker")).toHaveCount(0);
  const list = content(page).locator(".trend-chart-data li");
  await expect(list).toHaveText(["2026-09-21: 51.00%", "2026-09-22: —", "2026-09-23: 0.00%"]);
  await expect(content(page).locator(".trend-axis-title")).toHaveText(DICTIONARY["trends.date"].en);
  await expect(content(page).locator(".trends-context")).toContainText(DICTIONARY["trends.daily"].en);
  const text = await content(page).innerText();
  expect(text).not.toMatch(/#0|0th|null/);
  await expect(content(page).locator(".trend-chart-current").first()).not.toContainText("/");
});

test("a low pick rate is drawn on an axis that resolves it, without a negative rate", async ({ page }) => {
  const asked = await openHeldModeTrends(page, "arena");
  await answer(page, "fetch_champion_trends", asked.length - 1, {
    ok: {
      ...DAILY,
      metrics: {
        winRate: [],
        pickRate: [{ version: "2026-09-21", rate: 1.1 }, { version: "2026-09-22", rate: 1.3 }, { version: "2026-09-23", rate: 1.2 }],
        banRate: [],
      },
    },
  });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(1);
  const ticks = await content(page).locator(".trend-axis-y").allTextContents();
  const values = ticks.map((tick) => Number.parseFloat(tick));
  expect(ticks.every((tick) => /^\d+(\.\d+)?%$/.test(tick))).toBe(true);
  expect(Math.min(...values)).toBe(0);
  expect(Math.max(...values)).toBeGreaterThanOrEqual(1.3);
  expect(Math.max(...values)).toBeLessThan(10);
});

test("the route follows the Trends tab and the build view", async ({ page }) => {
  await openHeldTrends(page);
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions/103/trends/mid?region=GLOBAL&tier=emerald");
  await chooseRank(page, "Diamond+");
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions/103/trends/mid?region=GLOBAL&tier=diamond");
  await page.locator("#champion-view-matchups").click();
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions");
  await openTrends(page);
  await expect.poll(() => page.evaluate(() => location.hash)).toContain("#/champions/103/trends/mid");
  await openBuildRecommendations(page);
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions");
  await page.locator("#champion-view-runes").click();
  await expect(page.locator("#sec-runes")).toBeVisible();
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions");
});

test("a trends link opens the champs tab, the champion, the lane and the Trends view", async ({ page }) => {
  await holdCommands(page, ["fetch_champion_trends"]);
  await openChamps(page, "#/champions/103/trends/mid?region=kr&tier=diamond");
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await expect(page.locator("#champs-view-details")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#champion-trends-panel")).toBeVisible();
  await expect(page.locator("#champion-view-trends")).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#rec-champ")).toHaveValue("Ahri");
  await expect(page.locator('.pos-tab[data-pos="MID"]')).toHaveClass(/active/);
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBeGreaterThan(0);
  await page.waitForTimeout(500);
  // `setRecPos` and `selectChampion` replace the link's rank and region with
  // the stored ones before the view opens: the link's own never load.
  expect(await held(page, "fetch_champion_trends")).toEqual([{ championId: 103, slug: "Ahri", position: "MID", tier: "emerald", region: "GLOBAL" }]);
  await expect.poll(() => page.evaluate(() => location.hash)).toBe("#/champions/103/trends/mid?region=GLOBAL&tier=emerald");
});

test("a trends link while the view shows another champion asks in the old order and ends on the stored rank and region", async ({ page }) => {
  await openHeldTrends(page);
  // Ahri MID is open; a link names Jinx (222) with its own rank and region.
  const id = 222;
  await page.evaluate((target) => { location.hash = `#/champions/${target}/trends/adc?region=kr&tier=diamond`; }, id);
  await expect.poll(() => heldCount(page, "fetch_champion_trends")).toBe(4);
  await page.waitForTimeout(300);
  const asked = await held(page, "fetch_champion_trends");
  expect(asked).toHaveLength(4);
  // `setRecPos("ADC")` re-asks for the shown champion in the new lane (the panel is open),
  // `selectChampion` asks for Jinx, `showBuild` closes and `openTrends` asks again.
  expect(asked.slice(1).map(({ championId, position, tier, region }) => ({ championId, position, tier, region }))).toEqual([
    { championId: 103, position: "ADC", tier: "emerald", region: "GLOBAL" },
    { championId: id, position: "ADC", tier: "emerald", region: "GLOBAL" },
    { championId: id, position: "ADC", tier: "emerald", region: "GLOBAL" },
  ]);
  await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#/champions/${id}/trends/adc?region=GLOBAL&tier=emerald`);
  await expect(page.locator("#champion-trends-panel")).toBeVisible();
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
});

test("a hash that is no trends link and a champion that does not exist change nothing", async ({ page }) => {
  await holdCommands(page, ["fetch_champion_trends"]);
  await openChamps(page, "#/champions/999/trends/mid");
  await expect(page.locator(".tab.active")).toHaveAttribute("data-tab", "live");
  await page.evaluate(() => { location.hash = "#/profile"; });
  await page.waitForTimeout(300);
  await expect(page.locator(".tab.active")).toHaveAttribute("data-tab", "live");
  expect(await heldCount(page, "fetch_champion_trends")).toBe(0);
});

test("a language change keeps the drawn page until the next load draws it in the new language", async ({ page }) => {
  await openHeldTrends(page);
  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
  await expect(content(page).locator(".trends-summary-label").first()).toHaveText(DICTIONARY["trends.winRate"].en);
  // The markup without the points' tooltips, and the tooltips on their own.
  const drawnWithoutTitles = () => content(page).evaluate((host) => {
    const copy = host.cloneNode(true);
    copy.querySelectorAll("title").forEach((title) => title.remove());
    return copy.innerHTML;
  });
  const lengthTitles = () => content(page).locator("svg.trend-chart").last().locator(".trend-dot > title").allTextContents();
  const drawn = await drawnWithoutTitles();
  const before = await lengthTitles();
  expect(before[0]).toBe(`0-25\n${DICTIONARY["trends.winRate"].en}: 49.00% · 20th\n${DICTIONARY["trends.championAverage"].en}: 50.00%`);
  await storeFromOtherWindow(page, "uiLang_v1", "es");
  // The marked nodes around the panel follow at once (the tab that names the panel) …
  await expect(page.locator("#champion-view-trends")).toHaveText(DICTIONARY["champions.view.trends"].es);
  await expect(page.locator("#champion-trends-panel")).toHaveAccessibleName(DICTIONARY["champions.view.trends"].es);
  // … the drawn page keeps the language it was drawn in, like the old page's plain text …
  await page.waitForTimeout(300);
  expect(await drawnWithoutTitles()).toBe(drawn);
  await expect(content(page).locator(".trend-axis-title").first()).toHaveText(DICTIONARY["trends.patch"].en);
  // … except the average line of a hover: the old tooltip reads its name when it shows,
  // while the point's line keeps the metric name the chart was drawn with.
  await expect.poll(lengthTitles).toEqual(before.map((title) =>
    title.replace(`${DICTIONARY["trends.championAverage"].en}:`, `${DICTIONARY["trends.championAverage"].es}:`)));
  expect((await lengthTitles())[0]).toContain(`\n${DICTIONARY["trends.winRate"].en}: 49.00%`);

  // The next load draws in the new language.
  await openBuildRecommendations(page);
  await returnToTrends(page);
  await expect(content(page).locator(".trends-state.loading")).toHaveText(DICTIONARY["trends.loading"].es);
  await answer(page, "fetch_champion_trends", 1, { ok: contract("MID") });
  await expect(content(page).locator(".trends-summary-label").first()).toHaveText(DICTIONARY["trends.winRate"].es);
  await expect(content(page).locator(".trends-summary-value").first()).toContainText("52.00%");
  await expect(content(page).locator(".trend-axis-title").first()).toHaveText(DICTIONARY["trends.patch"].es);
});

// What the old responsive canvas took, computed apart from the app's bridge:
// the container's content width in layout pixels (the computed style, before
// the page zoom of the autoscale) rounded to a tenth like Chart.js, its fixed
// 205px height, and the page zoom the drawing is scaled by.
const chartSizes = (page) => content(page).locator(".trend-canvas-wrap").evaluateAll((wraps) => wraps.map((wrap) => {
  const tenth = (value) => Math.round(10 * value) / 10;
  const svg = wrap.querySelector("svg");
  const box = svg.getBoundingClientRect();
  const style = getComputedStyle(wrap);
  return {
    canvas: tenth(parseFloat(style.width)),
    // The zoomed layout can leave the 205px a hair short (204.99); the library rounds it to a tenth.
    wrapHeight: tenth(parseFloat(style.height)),
    zoom: parseFloat(getComputedStyle(document.documentElement).zoom) || 1,
    width: Number(svg.getAttribute("width")),
    height: Number(svg.getAttribute("height")),
    viewBox: svg.getAttribute("viewBox"),
    drawn: [box.width, box.height],
  };
}));
const chartsFit = (all) => all.length > 0 && all.every((size) => size.width === size.canvas && size.height === 205
  && size.viewBox === `0 0 ${size.canvas} 205` && size.wrapHeight === 205
  && Math.abs(size.drawn[0] - size.canvas * size.zoom) < 1 && Math.abs(size.drawn[1] - 205 * size.zoom) < 1);

for (const { viewport, zoom } of [{ viewport: { width: 1080, height: 720 }, zoom: 1 }, { viewport: { width: 1568, height: 1029 }, zoom: 1.44 }]) {
  test(`the charts lay out at the width of their container, 205px high, and follow a resize at ${viewport.width}x${viewport.height} (zoom ${zoom})`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openHeldTrends(page);
    await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
    await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
    await expect.poll(async () => (await chartSizes(page))[0]?.zoom).toBe(zoom);
    await expect.poll(async () => chartsFit(await chartSizes(page))).toBe(true);
    const wide = (await chartSizes(page))[0].canvas;

    // A narrower column lays the charts out again at the new width.
    await content(page).evaluate((host) => { host.style.width = "400px"; });
    await expect.poll(async () => (await chartSizes(page))[0].width).toBeLessThan(wide);
    await expect.poll(async () => chartsFit(await chartSizes(page))).toBe(true);
    const xLabels = await content(page).locator("svg.trend-chart").last().locator(".trend-axis-x").count();
    expect(xLabels).toBe(5);
  });
}

test("at autoscale 1.44 the axes are the ones the bundled Chart.js picks in the same container", async ({ page }) => {
  await page.setViewportSize({ width: 1568, height: 1029 });
  await openHeldTrends(page);
  // Forty patches: the labels Chart.js keeps depend on the canvas width (every
  // third at ~465 layout px, every second at the zoomed ~669 screen px).
  const patches = Array.from({ length: 40 }, (_, at) => ({ version: `16.${at + 1}`, rate: 50 + (at % 7) / 3, rank: 5 }));
  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID", "emerald", { metrics: { winRate: patches, pickRate: [], banRate: [] }, gameLength: [] }) });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(1);
  await expect.poll(async () => (await chartSizes(page))[0]?.zoom).toBe(1.44);
  await expect.poll(async () => chartsFit(await chartSizes(page))).toBe(true);

  // The old chart, built by the bundled library with makeTrendChart's options,
  // in a second container of the same card.
  // The Chart.js bundle the old page shipped, frozen under the test fixtures
  // when `ui/` was deleted: the case proves the axes the bundled library
  // picked in the same container.
  await page.addScriptTag({ content: readFileSync("tests/preview/fixtures/chart.umd.js", "utf8") });
  const reference = async () => page.evaluate((rates) => {
    if (!window.__referenceChart) {
      const card = document.querySelector("#champion-trends-content .trend-chart-card");
      const wrap = document.createElement("div");
      wrap.className = "trend-canvas-wrap";
      wrap.id = "reference-wrap";
      const canvas = document.createElement("canvas");
      canvas.height = 205;
      wrap.appendChild(canvas);
      card.appendChild(wrap);
      const values = rates.map((point) => point.rate);
      window.__referenceChart = new Chart(canvas.getContext("2d"), {
        type: "line",
        data: { labels: rates.map((point) => point.version), datasets: [{ data: values, borderWidth: 2, pointRadius: 3.5, fill: true, tension: 0.28 }] },
        options: {
          responsive: true, maintainAspectRatio: false, animation: false,
          layout: { padding: { top: 22, right: 8, left: 2 } },
          scales: {
            x: { ticks: { maxRotation: 0, font: { size: 10 } }, grid: { display: false }, title: { display: true, text: "Patch" } },
            y: { ticks: { callback: (value) => `${value}%`, font: { size: 10 } },
              min: Math.max(0, Math.floor(Math.min(...values) - 2)), max: Math.min(100, Math.ceil(Math.max(...values) + 2)), grace: "3%" },
          },
          plugins: { legend: { display: false } },
        },
      });
    }
    const chart = window.__referenceChart;
    return {
      width: chart.width,
      contentBox: Math.round(10 * parseFloat(getComputedStyle(document.getElementById("reference-wrap")).width)) / 10,
      x: chart.scales.x.ticks.map((tick) => chart.data.labels[tick.value]),
      y: chart.scales.y.ticks.map((tick) => tick.label),
    };
  }, patches);
  // The library settles on its observer's content box (the attach measures the zoomed box first).
  await expect.poll(async () => { const ref = await reference(); return ref.width === ref.contentBox; }).toBe(true);
  const ref = await reference();
  const svg = content(page).locator("svg.trend-chart").first();
  expect(Number(await svg.getAttribute("width"))).toBe(ref.width);
  expect(ref.x).toHaveLength(14);
  expect(await svg.locator(".trend-axis-x").allTextContents()).toEqual(ref.x);
  expect(await svg.locator(".trend-axis-y").allTextContents()).toEqual(ref.y);
});

test("the charts keep their drawing", async ({ page }) => {
  await openHeldTrends(page);
  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
  // No animations, no caret, the images hidden: the baselines are the Dioxus build's (`-next-…-linux.png`).
  await page.addStyleTag({
    content: `
    *, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }
    img, #dev-preview-badge, [id$="-updated"] { visibility: hidden !important; }
  `,
  });
  await page.waitForTimeout(300);
  // The column scrolls inside the window, so each card is shot on its own.
  const cards = content(page).locator(".trend-chart-card");
  await expect(cards.first()).toHaveScreenshot("trends-win-rate.png", { animations: "disabled" });
  await expect(cards.last()).toHaveScreenshot("trends-game-length.png", { animations: "disabled" });
});

test("the trends page has no WCAG violations", async ({ page }) => {
  await openHeldTrends(page);
  await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
  await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
  expect(await axeScan(page, { settle: true })).toEqual([]);
});

for (const viewport of VIEWPORTS) {
  test(`the charts fit the column without horizontal overflow at ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openHeldTrends(page);
    await answer(page, "fetch_champion_trends", 0, { ok: contract("MID") });
    await expect(content(page).locator("svg.trend-chart")).toHaveCount(4);
    const overflow = await page.evaluate(() => {
      const panel = document.getElementById("champion-trends-panel");
      const bounds = panel.getBoundingClientRect();
      return {
        page: document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
        panel: panel.scrollWidth > panel.clientWidth + 1,
        clipped: [...panel.querySelectorAll("svg.trend-chart")].filter((svg) => {
          const box = svg.getBoundingClientRect();
          return box.left < bounds.left - 1 || box.right > bounds.right + 1;
        }).length,
        heights: [...panel.querySelectorAll("svg.trend-chart")].map((svg) => Math.round(svg.getBoundingClientRect().height)),
      };
    });
    expect(overflow.page).toBe(false);
    expect(overflow.panel).toBe(false);
    expect(overflow.clipped).toBe(0);
    for (const height of overflow.heights) expect(height).toBeGreaterThan(120);
  });
}
