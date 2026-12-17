import { expect, test } from "@playwright/test";
import { bootedApp, invokeCalls as callsOf } from "../live-suite.fixture.js";

// Champion statistics, the Mayhem augment hub and the champion picker in
// Details share the same selection and catalog across view changes.
async function openChamps(page, scenario = "dashboard") {
  await bootedApp(page, scenario);
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#champs-view-overview")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#champion-overview-panel")).toBeVisible();
  await expect(page.locator("#champion-details-panel")).toBeHidden();
}

async function showDetails(page) {
  await page.locator("#champs-view-details").click();
  await expect(page.locator("#champs-view-details")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#champion-overview-panel")).toBeHidden();
}

async function openChampsDetails(page, scenario) {
  await openChamps(page, scenario);
  await showDetails(page);
}

async function setMode(page, mode) {
  if (mode === "rift") {
    await page.locator('.mode-btn[data-mode="rift"]').click();
    return;
  }
  if (await page.locator("#mode-alt-options").isHidden()) await page.locator("#mode-alt-toggle").click();
  await page.locator(`.mode-btn[data-mode="${mode}"]`).click();
}

const storageWrites = (page, key) =>
  page.evaluate(
    (name) => window.previewRuntime.invokeCalls.filter((call) => call.command === "storage_set" && call.args.key === name).map((call) => call.args.value),
    key
  );

// Holds the requests of one command until the test releases them, so a late
// answer can arrive after a newer one. Everything else goes to the mock.
async function holdRequests(page, command, matches = () => true) {
  await page.evaluate(
    ({ command, source }) => {
      const matches = new Function("args", `return (${source})(args);`);
      const original = window.__TAURI__.core.invoke;
      window.__held = [];
      window.__TAURI__.core.invoke = (name, args) => {
        if (name !== command || !matches(args)) return original(name, args);
        return new Promise((resolve, reject) => window.__held.push({ args, resolve, reject }));
      };
    },
    { command, source: matches.toString() }
  );
}

test("the overview keeps champion statistics alongside the Mayhem augment hub", async ({ page }) => {
  await openChamps(page);
  // Rift: the tier list, not the hub. The hidden hub builds no augment cards.
  await expect(page.locator("#ov-tiers-host")).toBeVisible();
  await expect(page.locator("#ov-mayhem-host")).toBeHidden();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "rift");
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(0);
  // Mayhem sits in a hidden subgroup, so the parent group opens first.
  await page.locator("#mode-alt-toggle").click();
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "mayhem");
  await expect(page.locator("#ov-mayhem-host")).toBeVisible();
  await expect(page.locator("#ov-tiers-host")).toBeVisible();
  await expect(page.locator('#tier-queue-row [data-value="MAYHEM"]')).toHaveAttribute("aria-checked", "true");
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await expect(page.locator("#mayhem-search")).toBeVisible();
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
  await page.locator('.mode-btn[data-mode="rift"]').click();
  await expect(page.locator("#mode-alt-options")).toBeHidden();
  await expect(page.locator("#ov-tiers-host")).toBeVisible();
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(0);
});

const tiersReady = { ready: true, cached: true, status: { aram: { ready: true, cached: true, stale: false, error: null }, arena: { ready: true, cached: true, stale: false, error: null } }, error: null };

test("the Mayhem pools load with the first alternate mode, never in Rift", async ({ page }) => {
  await openChamps(page);
  // Rift shows no hub: nothing is fetched, not even on a mayhem-tiers event.
  await page.evaluate((payload) => window.previewRuntime.emit("mayhem-tiers", payload), tiersReady);
  await page.waitForTimeout(250);
  expect(await callsOf(page, "get_mayhem_tiers")).toHaveLength(0);
  // The ARAM & Arena group selects ARAM first, so the pools load before
  // Mayhem is picked.
  await page.locator("#mode-alt-toggle").click();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "aram");
  await expect.poll(async () => (await callsOf(page, "get_mayhem_tiers")).length).toBe(1);
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
  // Moving between the modes loads nothing again; a new event does. The
  // alternate group hides only after Rift is drawn, so wait for it before
  // setMode reopens it.
  await setMode(page, "rift");
  await expect(page.locator("body")).toHaveAttribute("data-mode", "rift");
  await expect(page.locator("#mode-alt-options")).toBeHidden();
  await setMode(page, "mayhem");
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
  expect(await callsOf(page, "get_mayhem_tiers")).toHaveLength(1);
  await page.evaluate((payload) => window.previewRuntime.emit("mayhem-tiers", payload), tiersReady);
  await expect.poll(async () => (await callsOf(page, "get_mayhem_tiers")).length).toBe(2);
});

test("the Top-20 scenario shows twenty rows and the toggle expands to all 25", async ({ page }) => {
  await openChamps(page, "tier-top20");
  const rows = page.locator("#tier-list-container .tier-table-row");
  await expect(rows).toHaveCount(20);
  const toggle = page.locator("#tier-list-container .tier-list-toggle");
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(toggle).toHaveText("Show all 25 champions");
  await toggle.click();
  await expect(rows).toHaveCount(25);
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(toggle).toHaveText("Show top 20");
  await expect(toggle).toBeFocused();
  // The backend order (S to D) is kept and every row names its champion.
  const tiers = await page.locator("#tier-list-container .tier-label").allTextContents();
  const rank = (tier) => "SABCD".indexOf(tier);
  expect([...tiers].sort((a, b) => rank(a) - rank(b))).toEqual(tiers);
  await toggle.click();
  await expect(rows).toHaveCount(20);
});

test("sorting includes rows outside the Top 20 and keeps their original ranks", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await openChamps(page, "tier-top20");
  const rows = page.locator("#tier-list-container .tier-table-row");
  const games = page.locator('#tier-list-container th[data-column="games"] button');
  await expect(rows).toHaveCount(20);
  await games.click();
  await expect(rows).toHaveCount(25);
  await expect(rows.first().locator('[data-column="games"]')).toHaveText("12,000");
  const table = page.locator("#tier-list-container .tier-table");
  const layout = await table.evaluate(el => ({
    fits: el.offsetWidth <= el.parentElement.clientWidth + 1,
    wrapped: [...el.querySelectorAll(".tier-table-name")]
      .filter(name => name.offsetHeight > parseFloat(getComputedStyle(name).fontSize) * 2)
      .map(name => name.textContent),
    filled: [...el.querySelectorAll("button")]
      .filter(button => getComputedStyle(button).backgroundColor !== "rgba(0, 0, 0, 0)")
      .map(button => button.textContent),
  }));
  expect(layout).toEqual({ fits: true, wrapped: [], filled: [] });
  await games.click();
  await expect(rows).toHaveCount(25);
  await expect(rows.first()).toHaveAttribute("data-champion-id", "254");
  await expect(rows.first().locator('[data-column="rank"]')).toHaveText("25");
  await games.click();
  await expect(rows).toHaveCount(20);
  await expect(rows.first()).toHaveAttribute("data-champion-id", "103");
});

test("the table names the champions and formats the rates like the old list", async ({ page }) => {
  await openChamps(page);
  const first = page.locator("#tier-list-container .tier-table-row").first();
  await expect(first).toHaveRole("row");
  await expect(first).toHaveAttribute("tabindex", "-1");
  await expect(first).toHaveAttribute("data-champion-id", "103");
  const open = first.locator('td[data-column="champion"] > button.tier-open');
  await expect(open).toHaveAccessibleName(/Ahri/);
  await expect(open.locator(".tier-table-name")).toHaveText("Ahri");
  await expect(first.locator('td[data-column="rank"]')).toHaveText("1");
  await expect(first.locator('td[data-column="position"]')).toHaveText("ALL");
  await expect(first.locator('td[data-column="tier"]')).toHaveText("S");
  await expect(first.locator('td[data-column="winRate"]')).toHaveText("53.4%");
  await expect(first.locator('td[data-column="pickRate"]')).toHaveText("12.1%");
  await expect(page.locator("#tier-list-container")).toHaveAttribute("role", "region");
  await expect(page.locator("#tier-list-container .tier-list-meta")).toContainText("Summoner's Rift");
  for (const [column, label] of [["rank", "Rank"], ["position", "Role"], ["champion", "Champion"], ["tier", "Tier"], ["winRate", "WR"], ["winRateChange", "Patch WR change"], ["banRate", "Ban rate"], ["pickRate", "Pick"], ["laneWinRate", "Lane WR"], ["games", "Matches"]]) {
    await expect(page.locator(`#tier-list-container th[data-column="${column}"]`)).toContainText(label);
  }
});

// The provider order is deliberately neither direction of any sort. Two
// champions tie and a fourth has no data, so reversing the whole list fails.
for (const [queue, column] of [
  ["SR", "tier"],
  ["ARAM", "winRate"],
  ["MAYHEM", "pickRate"],
  ["ARENA", "avgPlacement"],
]) {
  test(`${queue}: ${column} sorts best first, worst first, then restores provider order`, async ({ page }) => {
    await page.addInitScript(() => {
      let tauri;
      Object.defineProperty(window, "__TAURI__", {
        configurable: true,
        get: () => tauri,
        set(value) {
          const invoke = value.core.invoke;
          value.core.invoke = async (command, args) => {
            const answer = await invoke(command, args);
            if (command !== "fetch_tier_list") return answer;
            return {
              ...answer,
              champions: [
                { championId: 22, games: 99, rank: 1, tier: "S", winRate: 1, pickRate: 1, avgPlacement: 1 },
                { championId: 103, games: 100, rank: 2, tier: "B", winRate: 0.44, pickRate: 0.08, avgPlacement: 5.2 },
                { championId: 157, rank: 2, tier: null, winRate: null, pickRate: null, avgPlacement: null },
                { championId: 222, rank: 3, tier: "S", winRate: 0.58, pickRate: 0.22, avgPlacement: 2.8 },
                { championId: 51, rank: 4, tier: "S", winRate: 0.58, pickRate: 0.22, avgPlacement: 2.8 },
              ],
            };
          };
          tauri = value;
        },
      });
    });
    await bootedApp(page, "dashboard");
    await page.locator('.tab[data-tab="recs"]').click();
    const modes = page.locator("#tier-queue-row .seg-icon-btn");
    await expect(modes).toHaveText(["Ranked Solo/Duo", "ARAM", "Mayhem", "Arena"]);
    const mode = page.locator(`#tier-queue-row [data-value="${queue}"]`);
    await mode.click();
    await expect(mode).toHaveAttribute("aria-checked", "true");
    await expect(mode).toHaveAttribute("tabindex", "0");
    await expect(page.locator('#tier-queue-row [role="radio"][tabindex="0"]')).toHaveCount(1);
    await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).at(-1)).toEqual({
      queue, role: "ALL", tier: queue === "SR" ? "emerald" : "all", region: "GLOBAL",
    });
    const names = page.locator("#tier-list-container .tier-table-name");
    const original = ["Ahri", "Yasuo", "Jinx", "Caitlyn"];
    await expect(names).toHaveText(original);
    const table = page.locator("#tier-list-container table");
    await expect(table.locator("th[aria-sort]")).toHaveCount(0);
    await expect(table.locator('th[data-column="champion"] button')).toHaveCount(0);
    await expect(table.locator('th[data-column="position"]')).toHaveCount(queue === "SR" ? 1 : 0);
    await expect(table.locator('th[data-column="winRate"]')).toHaveCount(queue === "ARENA" ? 0 : 1);
    await expect(table.locator('td[data-column="rank"]').first()).toHaveText("1");
    const columns = await table.locator("th").count();
    for (const row of await table.locator("tbody tr").all()) {
      await expect(row.locator("td")).toHaveCount(columns);
    }
    const header = page.locator(`#tier-list-container th[data-column="${column}"]`);
    const sort = header.locator("button.tier-sort");
    await sort.click();
    const lowerFirst = column === "tier" || column === "avgPlacement";
    await expect(header).toHaveAttribute("aria-sort", lowerFirst ? "ascending" : "descending");
    await expect(names).toHaveText(["Jinx", "Caitlyn", "Ahri", "Yasuo"]);
    await sort.click();
    await expect(header).toHaveAttribute("aria-sort", lowerFirst ? "descending" : "ascending");
    await expect(names).toHaveText(["Ahri", "Jinx", "Caitlyn", "Yasuo"]);
    await sort.click();
    await expect(header).not.toHaveAttribute("aria-sort", /ascending|descending/);
    await expect(names).toHaveText(original);
    expect((await callsOf(page, "fetch_tier_list")).filter((args) => args.queue === queue)).toHaveLength(1);
  });
}

test("a tier search narrows the list by normalized name", async ({ page }) => {
  await openChamps(page, "tier-top20");
  await page.locator("#tier-search").fill("zzz");
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
  await expect(page.locator("#tier-list-container .state-card--nodata")).toBeVisible();
  await page.locator("#tier-search").fill("LEE s");
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveText([/Lee Sin/]);
  await page.locator("#tier-search").fill("ZE D");
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveText([/Zed/]);
  await page.locator("#tier-search").fill("");
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(20);
});

test("a row click selects the champion and the role; Enter does the same", async ({ page }) => {
  await openChamps(page, "tier-top20");
  const rows = page.locator("#tier-list-container .tier-table-row");
  await rows.nth(1).locator('td[data-column="champion"] > button.tier-open').click();
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#champion-overview-panel")).toBeHidden();
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
  // Position ALL of the list means AUTO for the champion.
  await expect(page.locator('.pos-tab[data-pos="AUTO"]')).toHaveClass(/active/);
  expect(await storageWrites(page, "lastChamp_v1")).toContain('{"id":222,"name":"Jinx"}');
  await page.locator("#champs-view-overview").click();
  await expect(page.locator("#champion-overview-panel")).toBeVisible();
  await rows.nth(2).locator("button.tier-open").press("Enter");
  await expect(page.locator("#champs-view-details")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#rec-champ")).toHaveValue("Yasuo");
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
});

test("the queue and role rows request the selection and keep one tab stop", async ({ page }) => {
  await openChamps(page);
  await expect.poll(() => callsOf(page, "fetch_tier_list")).toEqual([{ queue: "SR", role: "ALL", tier: "emerald", region: "GLOBAL" }]);
  const role = page.locator('#tier-role-row [data-value="TOP"]');
  await role.click();
  await expect(role).toHaveAttribute("aria-checked", "true");
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).at(-1)).toEqual({ queue: "SR", role: "TOP", tier: "emerald", region: "GLOBAL" });
  // Roving tabindex: the selected radio is the only tab stop of the group.
  await expect(page.locator('#tier-role-row [role="radio"][tabindex="0"]')).toHaveCount(1);
  await expect(role).toHaveAttribute("tabindex", "0");
  // Arrow keys move selection and focus together.
  await role.focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator('#tier-role-row [data-value="JUNGLE"]')).toBeFocused();
  await expect(page.locator('#tier-role-row [data-value="JUNGLE"]')).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("End");
  await expect(page.locator('#tier-role-row [data-value="SUPPORT"]')).toBeFocused();
  await page.keyboard.press("Home");
  await expect(page.locator('#tier-role-row [data-value="ALL"]')).toHaveAttribute("aria-checked", "true");
  // Even a selected lane must not leak into an unranked request.
  await role.click();
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  await expect(page.locator("#tier-role-row")).toBeHidden();
  await expect(page.locator('#tier-role-row [role="radio"]:visible')).toHaveCount(0);
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).at(-1)).toEqual({ queue: "ARAM", role: "ALL", tier: "all", region: "GLOBAL" });
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
});

test("the role filter of Summoner's Rift changes the table heading", async ({ page }) => {
  await openChamps(page);
  await page.locator('#tier-role-row [data-value="MID"]').click();
  await expect(page.locator(".tier-list-meta")).toContainText("Mid");
  const position = page.locator('#tier-list-container td[data-column="position"]').first();
  await expect(position).toHaveText("MID");
  await page.locator('#tier-role-row [data-value="ADC"]').click();
  await expect(page.locator(".tier-list-meta")).toContainText("ADC");
  await expect(position).toHaveText("ADC");
});

test("the mode chip moves the queue and the position scope", async ({ page }) => {
  await openChamps(page);
  for (const [mode, queue, position] of [["aram", "ARAM", "ARAM"], ["arena", "ARENA", "ARENA"], ["rift", "SR", "AUTO"]]) {
    await setMode(page, mode);
    await expect(page.locator(`#tier-queue-row [data-value="${queue}"]`)).toHaveAttribute("aria-checked", "true");
    if (mode === "aram") await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
    await showDetails(page);
    await expect(page.locator(`.pos-tab[data-pos="${position}"]`)).toHaveClass(/active/);
    await page.locator("#champs-view-overview").click();
    await expect(page.locator("#champion-overview-panel")).toBeVisible();
  }
});

test("the tier list shows the data origin and marks a stale cache", async ({ page }) => {
  await openChamps(page);
  await page.evaluate(() => {
    const original = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (name, args) =>
      name === "fetch_tier_list"
        ? {
            source: "op.gg", queue: args.queue, position: null, patch: "16.17", region: "EUW", tier: "gold", stale: true,
            champions: [{ championId: 103, tier: "S", winRate: 0.5, pickRate: 0.1, games: 100, rank: 1 }],
          }
        : original(name, args);
  });
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  await expect(page.locator(".tier-list-meta .data-source-note")).toHaveText("16.17 · EUW · gold · Offline Cache");
});

test("a late tier answer never replaces the newer list, whether it succeeds or fails", async ({ page }) => {
  for (const outcome of ["resolve", "reject"]) {
    await page.goto("/?preview=dashboard");
    await expect(page.locator("#app-loading-screen")).toHaveCount(0);
    await holdRequests(page, "fetch_tier_list", (args) => args.queue === "SR");
    await page.locator('.tab[data-tab="recs"]').click();
    // The Summoner's Rift request is held: the card shows loading.
    await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
    // A newer request (ARAM) is answered at once.
    await page.locator('#tier-queue-row [data-value="ARAM"]').click();
    await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
    await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
    // The held answer arrives late.
    await page.evaluate((outcome) => {
      const held = window.__held[0];
      if (outcome === "reject") held.reject(new Error("late failure"));
      else held.resolve({ queue: "SR", position: null, patch: "0.0", champions: [{ championId: 266, tier: "D", winRate: 0.4, pickRate: 0.01 }] });
    }, outcome);
    await page.waitForTimeout(250);
    await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
    await expect(page.locator("#tier-list-container .state-card--error")).toHaveCount(0);
    await expect(page.locator("#tier-list-container .tier-table-name", { hasText: "Aatrox" })).toHaveCount(0);
  }
});

test("a failed tier list shows the error card, retries, and keeps the hub reachable", async ({ page }) => {
  const consoleErrors = [];
  page.on("console", (message) => {
    if (message.type() === "error") consoleErrors.push(message.text());
  });
  await page.goto("/?preview=degraded-backend");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await page.locator('.tab[data-tab="recs"]').click();
  const card = page.locator("#tier-list-container .state-card--error");
  await expect(card).toBeVisible();
  await expect(card).toHaveAttribute("role", "alert");
  await expect(card.locator(".state-card-body")).toHaveText("Could not load tier data");
  await expect(page.locator("#tier-list-container")).not.toHaveAttribute("role", "region");
  const before = (await callsOf(page, "fetch_tier_list")).length;
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).length).toBe(before + 1);
  await expect(card).toBeVisible();
  // Failed lists must not take the navigation down: the hub stays reachable.
  await setMode(page, "mayhem");
  await expect(page.locator("#ov-mayhem-host")).toBeVisible();
  await expect(page.locator("#mayhem-augment-grid .state-card--error")).toBeVisible();
  // A simulated outage is an expected error: no console.error.
  expect(consoleErrors).toEqual([]);
});

test("a search autocomplete picks a champion by mouse and by keyboard", async ({ page }) => {
  await openChampsDetails(page);
  const input = page.locator("#rec-champ");
  await expect(input).toHaveAttribute("role", "combobox");
  await expect(input).toHaveAttribute("aria-expanded", "false");
  await input.fill("a");
  await expect(input).toHaveAttribute("aria-expanded", "true");
  const options = page.locator("#rec-champ-ac .champ-ac-opt");
  // Names starting with "a" first, sorted by name, then the names that contain it.
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  const names = await options.locator(".champ-ac-name").allTextContents();
  expect(names.length).toBeLessThanOrEqual(8);
  expect(names.slice(0, 4)).toEqual(["Aatrox", "Ahri", "Akali", "Ashe"]);
  await input.fill("Ahr");
  await options.filter({ hasText: "Ahri" }).click();
  await expect(input).toHaveValue("Ahri");
  await expect(input).toHaveAttribute("aria-expanded", "false");
  expect(await storageWrites(page, "currentChamp")).toContain('{"id":103,"name":"Ahri"}');
  expect(await storageWrites(page, "lastChamp_v1")).toContain('{"id":103,"name":"Ahri"}');
  // Keyboard: ArrowDown moves, Enter picks, Escape closes.
  await input.fill("j");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  await input.press("ArrowDown");
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(input).toHaveAttribute("aria-activedescendant", "rec-champ-ac-opt-1");
  await input.press("ArrowUp");
  await input.press("Enter");
  await expect(input).toHaveValue("Janna");
  await input.fill("zz");
  await expect(input).toHaveAttribute("aria-expanded", "false");
  await input.fill("ez");
  await expect(input).toHaveAttribute("aria-expanded", "true");
  await input.press("Escape");
  await expect(input).toHaveAttribute("aria-expanded", "false");
});

test("a typed champion name resolves on blur without a dropdown pick", async ({ page }) => {
  await openChampsDetails(page);
  await page.locator("#rec-champ").fill("Jinx");
  await page.locator("#rec-champ").press("Tab");
  await expect(page.locator("#rec-champ")).toHaveValue("Jinx");
  await expect.poll(() => storageWrites(page, "lastChamp_v1")).toEqual(['{"id":222,"name":"Jinx"}']);
  // The same champion again does not select twice.
  await page.locator("#rec-champ").focus();
  await page.locator("#rec-champ").press("Tab");
  await page.waitForTimeout(200);
  expect(await storageWrites(page, "lastChamp_v1")).toHaveLength(1);
});

test("the position tabs choose the scope", async ({ page }) => {
  await openChampsDetails(page);
  await expect(page.locator("#pos-tabs .pos-tab")).toHaveCount(8);
  await expect(page.locator('.pos-tab[data-pos="AUTO"]')).toHaveClass(/active/);
  await page.locator('.pos-tab[data-pos="JUNGLE"]').click();
  await expect(page.locator('.pos-tab[data-pos="JUNGLE"]')).toHaveClass(/active/);
  await expect(page.locator(".pos-tab.active")).toHaveCount(1);
  await expect(page.locator('.pos-tab[data-pos="ARAM"]')).toHaveAttribute("title", "ARAM");
  // Rift shows the lanes and hides the two mode scopes.
  await expect(page.locator('.pos-tab[data-pos="SUPPORT"]')).toBeVisible();
  await expect(page.locator('.pos-tab[data-pos="ARAM"]')).toBeHidden();
  await expect(page.locator("#rec-tier")).toBeVisible();
  await setMode(page, "aram");
  await expect(page.locator('.pos-tab[data-pos="ARAM"]')).toBeVisible();
  await expect(page.locator('.pos-tab[data-pos="JUNGLE"]')).toBeHidden();
  await expect(page.locator("#rec-tier")).toBeHidden();
  await setMode(page, "arena");
  await expect(page.locator("#pos-tabs")).toBeHidden();
});

test("the rank dropdown is an icon combobox that stores recTier_v1", async ({ page }) => {
  await openChamps(page);
  const button = page.locator("#rec-tier .dd-btn");
  await expect(button).toHaveAttribute("role", "combobox");
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await expect(button.locator(".dd-btn-label")).toHaveText("Emerald+");
  await expect(button).toHaveAttribute("aria-label", "Rank filter");
  await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  const options = page.locator("#rec-tier-list .dd-opt");
  await expect(options).toHaveCount(8);
  await expect(page.locator("#rec-tier-list .dd-opt.selected .dd-opt-label")).toHaveText("Emerald+");
  await expect(options.last().locator(".dd-opt-label")).toHaveText("All ranks");
  await options.filter({ hasText: "Diamond+" }).click();
  await expect(button.locator(".dd-btn-label")).toHaveText("Diamond+");
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await expect(button).toBeFocused();
  expect(await storageWrites(page, "recTier_v1")).toEqual(["diamond"]);
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).at(-1)).toEqual({ queue: "SR", role: "ALL", tier: "diamond", region: "GLOBAL" });
  // Keyboard: ArrowDown opens on the selected option, Home/End jump, Enter chooses.
  await button.press("ArrowDown");
  await expect(page.locator("#rec-tier-list .dd-opt.active .dd-opt-label")).toHaveText("Diamond+");
  await button.press("End");
  await button.press("Enter");
  await expect(button.locator(".dd-btn-label")).toHaveText("All ranks");
  await button.press("Escape");
  expect(await storageWrites(page, "recTier_v1")).toEqual(["diamond", "all"]);
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).at(-1)).toEqual({ queue: "SR", role: "ALL", tier: "all", region: "GLOBAL" });
  await showDetails(page);
  await expect(button.locator(".dd-btn-label")).toHaveText("All ranks");
});

test("the quick pick shows tiles, stars favorites and expands to all champions", async ({ page }) => {
  await openChampsDetails(page);
  const panel = page.locator("#quick-pick");
  await expect(panel).toBeVisible();
  const tiles = page.locator("#qp-grid .qp-tile");
  const count = await tiles.count();
  expect(count).toBeGreaterThan(0);
  expect(count).toBeLessThanOrEqual(8);
  await expect(page.locator("#qp-all")).toBeHidden();
  // A star never selects the champion.
  const firstName = await tiles.first().locator(".qp-tile-name").textContent();
  const star = tiles.first().locator(".qp-star");
  await expect(star).toHaveAttribute("aria-pressed", "false");
  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await expect(star).toHaveAttribute("aria-label", "Remove from favorites");
  await expect.poll(() => storageWrites(page, "favChamps_v1")).toHaveLength(1);
  expect(await storageWrites(page, "lastChamp_v1")).toEqual([]);
  // The favorite is the first tile; the tile still names the same champion.
  await expect(tiles.first().locator(".qp-tile-name")).toHaveText(firstName);
  // The tile selects the champion.
  await tiles.first().click();
  await expect(page.locator("#rec-champ")).toHaveValue(firstName);
  // Expand: all champions, favorites first, persisted in quickPickOpen_v1.
  const toggle = page.locator("#qp-toggle");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(toggle.locator(".qp-toggle-label")).toHaveText("Show fewer");
  await expect(page.locator("#qp-all")).toBeVisible();
  await expect(page.locator("#qp-all-grid .qp-tile").first().locator(".qp-tile-name")).toHaveText(firstName);
  expect(await page.locator("#qp-all-grid .qp-tile").count()).toBeGreaterThan(count);
  expect(await storageWrites(page, "quickPickOpen_v1")).toEqual(["1"]);
  await toggle.click();
  await expect(page.locator("#qp-all")).toBeHidden();
  expect(await storageWrites(page, "quickPickOpen_v1")).toEqual(["1", "0"]);
});

test("the quick pick stays hidden without a client profile or favorites", async ({ page }) => {
  await openChampsDetails(page, "disconnected");
  await expect(page.locator("#quick-pick")).toBeHidden();
});

// The old lists sort with `localeCompare` and no locale, so their order is the
// order of the WebView's default locale. Danish ends the alphabet with "Aa":
// "Aatrox" comes behind "Ashe" and behind "Zyra", where the root order puts it
// first.
test.describe("under a Danish browser locale", () => {
  test.use({ locale: "da-DK" });

  test("the autocomplete and the expanded quick pick follow the browser's collation", async ({ page }) => {
    await openChampsDetails(page);
    expect(await page.evaluate(() => new Intl.Collator().resolvedOptions().locale)).toBe("da-DK");

    // The WebView's order reaches the model shortly after the catalog loads;
    // typing again repaints the suggestions from the table.
    const input = page.locator("#rec-champ");
    const names = page.locator("#rec-champ-ac .champ-ac-opt .champ-ac-name");
    await expect
      .poll(async () => {
        await input.fill("");
        await input.fill("a");
        return (await names.allTextContents()).slice(0, 4);
      })
      .toEqual(["Ahri", "Akali", "Ashe", "Aatrox"]);
    await input.press("Escape");
    await expect(input).toHaveAttribute("aria-expanded", "false");

    const toggle = page.locator("#qp-toggle");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    const all = page.locator("#qp-all-grid .qp-tile .qp-tile-name");
    await expect.poll(async () => (await all.allTextContents()).slice(-2)).toEqual(["Zyra", "Aatrox"]);
  });
});

test("the customize switches store the section flags", async ({ page }) => {
  await openChampsDetails(page);
  const button = page.locator("#champs-customize-btn");
  await expect(page.locator("#rec-toggles")).toBeHidden();
  await button.click();
  await expect(button).toHaveAttribute("aria-pressed", "true");
  await expect(button).toHaveText("Done");
  await expect(page.locator("#rec-toggles")).toBeVisible();
  await expect(page.locator("body")).toHaveClass(/champs-edit-mode/);
  const runes = page.locator('#rec-toggles input[data-elem="runes"]');
  await expect(runes).toBeChecked();
  await runes.uncheck();
  expect(await storageWrites(page, "recElem_runes_v1")).toEqual(["0"]);
  await runes.check();
  expect(await storageWrites(page, "recElem_runes_v1")).toEqual(["0", "1"]);
  await button.click();
  await expect(page.locator("#rec-toggles")).toBeHidden();
  await expect(page.locator("body")).not.toHaveClass(/champs-edit-mode/);
});

test("the Mayhem hub lists the pool in a ten card window and filters by search", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  const cards = page.locator("#mayhem-augment-grid .aug-card");
  await expect(cards).toHaveCount(12);
  await expect(page.locator("#mayhem-scope-note")).toHaveText("Mode ranking");
  // Exactly ten cards are visible; the rest scrolls.
  const window = await page.locator("#mayhem-augment-grid").evaluate((grid) => ({
    scrolls: grid.scrollHeight > grid.clientHeight,
    visibleCards: [...grid.querySelectorAll(".aug-card")].filter((card) => {
      const box = card.getBoundingClientRect();
      const frame = grid.getBoundingClientRect();
      return box.top >= frame.top - 1 && box.bottom <= frame.bottom + 1;
    }).length,
  }));
  expect(window.scrolls, "the list scrolls beyond the ten card cap").toBe(true);
  expect(window.visibleCards).toBe(10);
  // Tier badges, the symbol for icon-less cards, and no win rate anywhere.
  await expect(cards.first().locator(".tier-badge")).toHaveText("S");
  await expect(cards.first().locator(".aug-card-name")).toHaveText("Critical Missile");
  await expect(cards.first().locator(".aug-card-icon")).toHaveCount(1);
  await expect(cards.nth(1).locator(".aug-card-symbol")).toHaveText("✦");
  await expect(page.locator("#mayhem-augment-grid")).not.toContainText(/\bWR\b|%/);
  // Search: normalized name.
  await page.locator("#mayhem-search").fill("BLUNT");
  await expect(cards).toHaveCount(1);
  await expect(cards.first().locator(".aug-card-name")).toHaveText("Blunt Force");
  await page.locator("#mayhem-search").fill("zzz");
  await expect(page.locator("#mayhem-augment-grid .state-card--nodata")).toBeVisible();
  await page.locator("#mayhem-search").fill("");
  await expect(cards).toHaveCount(12);
  expect(await callsOf(page, "get_mayhem_tiers")).toHaveLength(1);
});

test("the Mayhem hub filters by champion and the clear button restores the pool", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  await expect(page.locator("#mayhem-champ-clear")).toBeHidden();
  await page.locator("#mayhem-champ").fill("Ahr");
  await page.locator("#mayhem-champ-ac .champ-ac-opt").filter({ hasText: "Ahri" }).click();
  await expect(page.locator("#mayhem-champ")).toHaveValue("Ahri");
  await expect(page.locator("#mayhem-champ-clear")).toBeVisible();
  await expect(page.locator("#mayhem-champ-bar .mayhem-champ-summary strong")).toHaveText("Ahri");
  await expect(page.locator("#mayhem-scope-note")).toHaveText("For Ahri");
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(3);
  await expect(page.locator("#mayhem-augment-grid .aug-card-name")).toHaveText(["Preview Prismatic S", "Preview Gold A", "Preview Silver D"]);
  expect(await callsOf(page, "fetch_mayhem_augments")).toEqual([{ slug: "Ahri", championId: 103 }]);
  await page.locator("#mayhem-champ-clear").click();
  await expect(page.locator("#mayhem-champ-clear")).toBeHidden();
  await expect(page.locator("#mayhem-champ-bar")).toBeHidden();
  await expect(page.locator("#mayhem-champ")).toHaveValue("");
  await expect(page.locator("#mayhem-scope-note")).toHaveText("Mode ranking");
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
});

test("a champion without Mayhem data reads as unavailable, other failures retry", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  await page.evaluate(() => window.previewRuntime.setCommandFailure("fetch_mayhem_augments", "blitz.gg: keine Mayhem-Daten für ahri (404)"));
  await page.locator("#mayhem-champ").fill("Ahr");
  await page.locator("#mayhem-champ-ac .champ-ac-opt").filter({ hasText: "Ahri" }).click();
  await expect(page.locator("#mayhem-augment-grid .state-card--unavailable")).toBeVisible();
  await expect(page.locator("#mayhem-scope-note")).toBeHidden();
  await page.evaluate(() => window.previewRuntime.setCommandFailure("fetch_mayhem_augments", "blitz.gg Mayhem: HTTP 500"));
  await page.locator("#mayhem-champ").fill("Jinx");
  await page.locator("#mayhem-champ-ac .champ-ac-opt").filter({ hasText: "Jinx" }).click();
  const card = page.locator("#mayhem-augment-grid .state-card--error");
  await expect(card).toBeVisible();
  await page.evaluate(() => window.previewRuntime.setCommandFailure("fetch_mayhem_augments", null));
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(3);
});

test("a champion answer arriving after Clear does not bring the champion back", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  await holdRequests(page, "fetch_mayhem_augments");
  await page.locator("#mayhem-champ").fill("Ahr");
  await page.locator("#mayhem-champ-ac .champ-ac-opt").filter({ hasText: "Ahri" }).click();
  await expect(page.locator("#mayhem-augment-grid .state-card--loading")).toContainText("Ahri");
  await page.locator("#mayhem-champ-clear").click();
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
  await page.evaluate(() =>
    window.__held[0].resolve({
      source: "blitz.gg", mode: "aram-mayhem", championId: 103, slug: "Ahri",
      augments: [{ id: 1, name: "Ghost", tier: "S", icon: "", description: null, topChampions: [] }],
    })
  );
  await page.waitForTimeout(250);
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
  await expect(page.locator("#mayhem-augment-grid")).not.toContainText("Ghost");
  await expect(page.locator("#mayhem-champ-bar")).toBeHidden();
});

test("the mayhem-tiers event refreshes the pools; a late refresh answer is dropped", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
  await holdRequests(page, "get_mayhem_tiers");
  await page.evaluate(() => window.previewRuntime.emit("mayhem-tiers", { ready: true, cached: false, status: { aram: { ready: true, cached: false, stale: false, error: null }, arena: { ready: true, cached: false, stale: false, error: null } }, error: null }));
  await expect(page.locator("#mayhem-augment-grid .state-card--loading")).toBeVisible();
  await page.evaluate(() => window.previewRuntime.emit("mayhem-tiers", { ready: true, cached: true, status: { aram: { ready: true, cached: true, stale: false, error: null }, arena: { ready: true, cached: true, stale: false, error: null } }, error: null }));
  await expect.poll(() => page.evaluate(() => window.__held.length)).toBe(2);
  const pool = (name) => ({ aram: [{ id: 1, name, tier: "S", icon: "", description: null, topChampions: [] }], arena: [] });
  await page.evaluate((newer) => window.__held[1].resolve(newer), pool("Newest"));
  await expect(page.locator("#mayhem-augment-grid .aug-card-name")).toHaveText(["Newest"]);
  await page.evaluate((older) => window.__held[0].resolve(older), pool("Oldest"));
  await page.waitForTimeout(250);
  await expect(page.locator("#mayhem-augment-grid .aug-card-name")).toHaveText(["Newest"]);
});

test("a pool error keeps the cards of the ready source", async ({ page }) => {
  await openChamps(page);
  await page.evaluate(() => {
    const original = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (name, args) => {
      if (name !== "get_mayhem_tiers") return original(name, args);
      const pools = await original(name, args);
      return { ...pools, status: { aram: { ready: true, cached: false, stale: false, error: null }, arena: { ready: false, cached: false, stale: false, error: "blitz.gg: HTTP 503" } } };
    };
  });
  await page.evaluate(() => window.previewRuntime.emit("mayhem-tiers", { ready: true, cached: false, status: { aram: { ready: true, cached: false, stale: false, error: null }, arena: { ready: false, cached: false, stale: false, error: "x" } }, error: null }));
  await setMode(page, "mayhem");
  await expect(page.locator("#mayhem-augment-grid .aug-card")).toHaveCount(12);
});

test("the augment drawer shows the details, toggles on the card, and Escape returns the focus", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  const drawer = page.locator("#deep-dive-drawer");
  const cards = page.locator(".aug-card");
  await expect(cards).toHaveCount(12);
  await expect(drawer).toBeHidden();
  await cards.nth(0).click();
  await expect(drawer).toBeVisible();
  await expect(drawer).toHaveClass(/open/);
  await expect(page.locator("#deep-dive-title")).toHaveText("Augment details");
  await expect(page.locator("#deep-dive-content .deep-dive-name")).toHaveText("Critical Missile");
  await expect(page.locator("#deep-dive-content .deep-dive-type")).toHaveText("Augment · Tier S");
  await expect(page.locator("#deep-dive-content .deep-dive-description")).toContainText("missile");
  await expect(page.locator("#deep-dive-content .deep-dive-chip").first()).toHaveText("Jinx");
  await expect(page.locator("#deep-dive-content .deep-dive-note")).toBeVisible();
  await expect(cards.nth(0)).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#close-deep-dive")).toBeFocused();
  const closeBox = await page.locator("#close-deep-dive").boundingBox();
  expect(closeBox.y, "the close button clears the 44px titlebar").toBeGreaterThanOrEqual(44);
  await page.locator("#close-deep-dive").click();
  await expect(drawer).toBeHidden();
  await expect(cards.nth(0)).toBeFocused();
  await expect(cards.nth(0)).not.toHaveAttribute("aria-expanded", "true");
  // The same card toggles the drawer closed.
  await cards.nth(3).click();
  await expect(drawer).toBeVisible();
  await cards.nth(3).click();
  await expect(drawer).toBeHidden();
  // Another card replaces the content; Escape closes and returns the focus.
  await cards.nth(4).click();
  await expect(drawer).toBeVisible();
  await expect(page.locator("#deep-dive-content .deep-dive-name")).toHaveText("Blunt Force");
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(cards.nth(4)).toBeFocused();
  // A mode switch closes a drawer that still shows the previous list.
  await cards.nth(2).click();
  await expect(drawer).toBeVisible();
  await page.locator('.mode-btn[data-mode="aram"]').click();
  await expect(drawer).toBeHidden();
});

test("the drawer shows a pick rate when the source serves one and never invents a win rate", async ({ page }) => {
  await openChamps(page);
  await page.evaluate(() => {
    const original = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (name, args) =>
      name === "get_mayhem_tiers"
        ? { aram: [{ id: 7, name: "Rated Augment", tier: "B", icon: "", description: "Text", topChampions: [], pickRate: 0.096 }], arena: [] }
        : original(name, args);
  });
  await page.evaluate(() => window.previewRuntime.emit("mayhem-tiers", { ready: true, cached: false, status: { aram: { ready: true, cached: false, stale: false, error: null }, arena: { ready: true, cached: false, stale: false, error: null } }, error: null }));
  await setMode(page, "mayhem");
  const card = page.locator(".aug-card").first();
  await expect(card.locator(".aug-card-stats")).toHaveText("Pick 9.6%");
  await card.click();
  await expect(page.locator("#deep-dive-content .deep-dive-stat-value")).toHaveText("9.6%");
  await expect(page.locator("#deep-dive-content")).not.toContainText(/win rate/i);
  await expect(page.locator("#deep-dive-content .deep-dive-note")).toHaveCount(0);
});

test("Escape closes the drawer while the focus rests on the page, but not from a field", async ({ page }) => {
  await openChamps(page);
  await setMode(page, "mayhem");
  const drawer = page.locator("#deep-dive-drawer");
  const cards = page.locator(".aug-card");
  await expect(cards).toHaveCount(12);
  await cards.nth(1).click();
  await expect(drawer).toBeVisible();
  await expect(page.locator("#close-deep-dive")).toBeFocused();
  await expect.poll(() => page.evaluate(() => !!window.__companionEscape)).toBe(true);
  // Nothing holds the focus: the keydown target is <body>, outside the shell.
  await page.evaluate(() => document.activeElement?.blur());
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect.poll(() => page.evaluate(() => !!window.__companionEscape)).toBe(false);
  await expect(cards.nth(1)).toBeFocused();
  // The same drawer opens again for the field case.
  await cards.nth(1).click();
  await expect(drawer).toBeVisible();
  // A field keeps its own Escape.
  await page.locator("#mayhem-search").focus();
  await page.keyboard.press("Escape");
  await page.waitForTimeout(450);
  await expect(drawer).toBeVisible();
  await expect(drawer).toHaveClass(/open/);
  // With the drawer hidden, Escape on the body has nothing to close and nothing to cancel.
  await page.locator("#close-deep-dive").click();
  await expect(drawer).toBeHidden();
  await page.evaluate(() => document.activeElement?.blur());
  const prevented = await page.evaluate(
    () =>
      new Promise((resolve) => {
        document.addEventListener("keydown", (event) => setTimeout(() => resolve(event.defaultPrevented), 0), { once: true });
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      })
  );
  expect(prevented).toBe(false);
});

test("a search during a running fetch draws the list on screen, not the loading card", async ({ page }) => {
  await openChamps(page, "tier-top20");
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(20);
  await holdRequests(page, "fetch_tier_list", (args) => args.queue === "ARAM");
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  // The fetch start paints the loading card once.
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  // A search edit paints again from what is held: the previous list, filtered.
  await page.locator("#tier-search").fill("lee s");
  await expect(page.locator("#tier-list-container .state-card--loading")).toHaveCount(0);
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveText([/Lee Sin/]);
  // The answer for ARAM replaces it (the search no longer hides its one row).
  await page.locator("#tier-search").fill("");
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(20);
  expect(await page.evaluate(() => window.__held.length)).toBe(1);
  await page.evaluate(() => window.__held[0].resolve({ queue: "ARAM", position: null, patch: "16.17", champions: [{ championId: 266, tier: "A", winRate: 0.5, pickRate: 0.05 }] }));
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
});

test("the first load keeps its loading card through a search edit and a language switch", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
  await holdRequests(page, "fetch_tier_list");
  await page.locator('.tab[data-tab="recs"]').click();
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  await page.locator("#tier-search").fill("ahri");
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await expect(page.locator("#tier-search")).toHaveAttribute("placeholder", "Champion suchen…");
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
});

const ARAM_ANSWER = { queue: "ARAM", position: null, patch: "16.17", champions: [{ championId: 266, tier: "A", winRate: 0.5, pickRate: 0.05 }] };

// Every static meta load goes through the switch the test flips: it answers,
// fails, or is held until the test settles it.
async function controlMeta(page) {
  await page.evaluate(() => {
    const original = window.__TAURI__.core.invoke;
    window.__meta = { mode: "ok", held: [], calls: 0 };
    window.__TAURI__.core.invoke = (name, args) => {
      if (name === "get_static_meta") window.__meta.calls += 1;
      if (name !== "get_static_meta" || window.__meta.mode === "ok") return original(name, args);
      if (window.__meta.mode === "down") return Promise.reject(new Error("CDN down"));
      return new Promise((resolve, reject) => window.__meta.held.push({ resolve, reject }));
    };
  });
}

// The lock after a failed meta load is counted on Date.now(); the skew moves
// that clock by hand without touching the timers of the page.
async function skewClock(page) {
  await page.addInitScript(() => {
    window.__skewMs = 0;
    const realNow = Date.now.bind(Date);
    Date.now = () => realNow() + window.__skewMs;
  });
}

// A meta load of the new client language fails. The list on screen keeps its
// names: the catalog in use stays until another one installs (`LolData.champs`),
// so no card covers it. The next attempt (another queue) asks the meta of the
// new language inside the lock and fails at once, without a meta request.
async function failMetaOfTheNewLanguage(page) {
  await page.evaluate(() => {
    window.__meta.mode = "down";
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.calls)).toBe(1);
  await page.waitForTimeout(300);
  const card = page.locator("#tier-list-container .state-card--error");
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await expect(card).toHaveCount(0);
  return card;
}

async function attemptAnotherQueue(page, card) {
  const listCalls = (await callsOf(page, "fetch_tier_list")).length;
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
  await expect(card).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
}

test("a failed meta load keeps the list's names, an attempt and a retry inside the lock fail at once, and one after it starts the meta again", async ({ page }) => {
  await skewClock(page);
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await controlMeta(page);
  const card = await failMetaOfTheNewLanguage(page);

  // The source is back, but the failure locks new meta loads for a minute: the
  // next attempt fails at once, and so does its retry; no meta request goes out.
  await page.evaluate(() => {
    window.__meta.mode = "ok";
  });
  await attemptAnotherQueue(page, card);
  expect(await page.evaluate(() => window.__meta.calls)).toBe(1);
  let listCalls = (await callsOf(page, "fetch_tier_list")).length;
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
  await page.waitForTimeout(300);
  await expect(card).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
  expect(await page.evaluate(() => window.__meta.calls)).toBe(1);
  // Half a minute later the lock is still on.
  await page.evaluate(() => {
    window.__skewMs += 30_000;
  });
  listCalls = (await callsOf(page, "fetch_tier_list")).length;
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
  await page.waitForTimeout(300);
  await expect(card).toBeVisible();
  expect(await page.evaluate(() => window.__meta.calls)).toBe(1);

  // The lock is over: the retry starts the meta load itself and joins it.
  await page.evaluate(() => {
    window.__skewMs += 31_000;
  });
  listCalls = (await callsOf(page, "fetch_tier_list")).length;
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await expect(card).toHaveCount(0);
  expect((await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
  expect(await page.evaluate(() => window.__meta.calls)).toBe(2);
  const metaCalls = await callsOf(page, "get_static_meta");
  expect(metaCalls.at(-1)).toEqual({ locale: "de_DE", withStatus: true, allowFallback: false, version: "16.18.1" });
});

test("a failed restart locks the next attempts again, counted from its own failure", async ({ page }) => {
  await skewClock(page);
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await controlMeta(page);
  const card = await failMetaOfTheNewLanguage(page);
  await attemptAnotherQueue(page, card);
  expect(await page.evaluate(() => window.__meta.calls)).toBe(1);
  // The lock is over, but the source is still down: the restart fails too.
  await page.evaluate(() => {
    window.__skewMs += 61_000;
  });
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect.poll(async () => page.evaluate(() => window.__meta.calls)).toBe(2);
  await expect(card).toBeVisible();
  // The next retry is inside the lock of the second failure.
  await page.evaluate(() => {
    window.__meta.mode = "ok";
    window.__skewMs += 30_000;
  });
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await page.waitForTimeout(300);
  await expect(card).toBeVisible();
  expect(await page.evaluate(() => window.__meta.calls)).toBe(2);
  await page.evaluate(() => {
    window.__skewMs += 31_000;
  });
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  expect(await page.evaluate(() => window.__meta.calls)).toBe(3);
});

test("going back to a language whose meta load failed fails at once while the other language's load is held", async ({ page }) => {
  await skewClock(page);
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await controlMeta(page);
  // The first language fails; the list keeps its names.
  const card = await failMetaOfTheNewLanguage(page);
  // A second language starts and is held.
  await page.evaluate(() => {
    window.__meta.mode = "held";
    window.previewRuntime.emit("locale", { locale: "es_ES" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.held.length)).toBe(1);
  // The language goes back to the first one inside its lock: no third meta
  // request, and the next attempt fails at once.
  await page.evaluate(() => {
    window.__meta.mode = "ok";
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  await page.waitForTimeout(400);
  expect(await page.evaluate(() => window.__meta.calls)).toBe(2);
  await attemptAnotherQueue(page, card);
  expect(await page.evaluate(() => window.__meta.calls)).toBe(2);
  // The held load of the other language ends later and changes nothing.
  await page.evaluate(() => window.__meta.held[0].reject(new Error("CDN down")));
  await page.waitForTimeout(300);
  await expect(card).toBeVisible();
  expect(await page.evaluate(() => window.__meta.calls)).toBe(2);
  // Once the minute is over the retry starts the load again.
  await page.evaluate(() => {
    window.__skewMs += 61_000;
  });
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  expect(await page.evaluate(() => window.__meta.calls)).toBe(3);
  expect((await callsOf(page, "get_static_meta")).at(-1)).toEqual({ locale: "de_DE", withStatus: true, allowFallback: false, version: "16.18.1" });
});

test("an attempt waits for the meta load it joined even when a newer load overtakes it", async ({ page }) => {
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await controlMeta(page);
  // A locale reload is running (held): the attempt below joins it.
  await page.evaluate(() => {
    window.__meta.mode = "held";
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.held.length)).toBe(1);
  const listCalls = (await callsOf(page, "fetch_tier_list")).length;
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
  // Another language switch overtakes the held load and finishes at once.
  await page.evaluate(() => {
    window.__meta.mode = "ok";
    window.previewRuntime.emit("locale", { locale: "es_ES" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.calls)).toBe(2);
  // The held load has not answered: the attempt is not met, whatever the newer load did.
  await page.waitForTimeout(400);
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
  // The overtaken load answers, even with a failure, and resolves: the half is met.
  await page.evaluate(() => window.__meta.held[0].reject(new Error("CDN down")));
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await expect(page.locator("#tier-list-container .state-card--error")).toHaveCount(0);
  expect((await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
});

test("a meta load that fails after the attempt found the catalog loaded does not fail the attempt", async ({ page }) => {
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await controlMeta(page);
  // The ARAM list is requested with the catalog loaded, and its answer is held.
  await holdRequests(page, "fetch_tier_list", (args) => args.queue === "ARAM");
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  // A locale reload fails while the answer is out: another load, not this attempt's.
  await page.evaluate(() => {
    window.__meta.mode = "down";
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.calls)).toBe(1);
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  // The answer arrives: it counts and is cached, no retry involved.
  await page.evaluate((answer) => window.__held[0].resolve(answer), ARAM_ANSWER);
  // The names come back with the next successful load; the list was kept.
  await page.evaluate(() => {
    window.__meta.mode = "ok";
    window.previewRuntime.emit("locale", { locale: "en_US" });
  });
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
  await expect(page.locator("#tier-list-container .tier-table-name", { hasText: "Aatrox" })).toBeVisible();
  await expect(page.locator("#tier-list-container .state-card--error")).toHaveCount(0);
  const requests = async () => (await callsOf(page, "fetch_tier_list")).length + (await page.evaluate(() => window.__held.length));
  const before = await requests();
  // The list sits in the cache: leaving and coming back fetches nothing.
  await page.locator('#tier-queue-row [data-value="SR"]').click();
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
  await expect(page.locator("#tier-list-container .tier-table-name", { hasText: "Aatrox" })).toBeVisible();
  expect(await requests()).toBe(before);
});

test("an early tier answer stays provisional until the meta of its attempt is in, and a failing meta drops it", async ({ page }) => {
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await controlMeta(page);
  // A locale reload is running (held): the attempt below joins it.
  await page.evaluate(() => {
    window.__meta.mode = "held";
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.held.length)).toBe(1);
  const listCalls = (await callsOf(page, "fetch_tier_list")).length;
  await page.locator('#tier-queue-row [data-value="ARAM"]').click();
  // The mock answers the fetch at once, but the answer is not shown yet.
  await expect.poll(async () => (await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 1);
  await page.waitForTimeout(250);
  await expect(page.locator("#tier-list-container .state-card--loading")).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
  // The meta load fails: the attempt fails with it and nothing is cached.
  await page.evaluate(() => window.__meta.held[0].reject(new Error("CDN down")));
  const card = page.locator("#tier-list-container .state-card--error");
  await expect(card).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
  // The meta recovers on a load of its own: the card stays until a retry.
  await page.evaluate(() => {
    window.__meta.mode = "ok";
    window.previewRuntime.emit("locale", { locale: "en_US" });
  });
  await expect.poll(async () => page.evaluate(() => window.__meta.calls)).toBe(2);
  await page.waitForTimeout(400);
  await expect(card).toBeVisible();
  await expect(page.locator("#tier-list-container .tier-table-row")).toHaveCount(0);
  // The retry is a new attempt and loads normally.
  await card.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await expect(card).toHaveCount(0);
  expect((await callsOf(page, "fetch_tier_list")).length).toBe(listCalls + 2);
});

test("a language switch retranslates the column and keeps the data", async ({ page }) => {
  await openChamps(page);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await expect(page.locator("#champion-overview-panel")).toHaveAttribute("aria-label", "Overview");
  await page.evaluate(() => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: "de", sourceId: "backend" }));
  await expect(page.locator("#champion-overview-panel")).toHaveAttribute("aria-label", "Übersicht");
  await expect(page.locator("#tier-search")).toHaveAttribute("placeholder", "Champion suchen…");
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  await showDetails(page);
  await expect(page.locator("#qp-toggle .qp-toggle-label")).toHaveText("Alle Champions");
  await expect(page.locator("#quick-pick .qp-title")).toHaveText("Schnellauswahl");
  await expect(page.locator("#rec-champ")).toHaveAttribute("placeholder", "Champion suchen…");
});

test("a role selection repaints the radiogroup without rebuilding it", async ({ page }) => {
  await openChamps(page);
  const row = page.locator("#tier-role-row");
  await expect(row.locator('[role="radio"]')).toHaveCount(6);
  // Tag the group and every radio: a row that is built again loses the marks,
  // a repaint keeps them and only moves aria-checked and the tab stop.
  await row.evaluate((node) => {
    node.__keptThroughSelection = true;
    for (const radio of node.querySelectorAll('[role="radio"]')) radio.__keptThroughSelection = true;
  });
  await row.locator('[data-value="MID"]').click();
  await expect(row.locator('[data-value="MID"]')).toHaveAttribute("aria-checked", "true");
  await expect(row.locator('[role="radio"][tabindex="0"]')).toHaveCount(1);
  const kept = await row.evaluate((node) => ({
    group: node.__keptThroughSelection === true,
    radios: [...node.querySelectorAll('[role="radio"]')].map((radio) => radio.__keptThroughSelection === true),
  }));
  expect(kept.group, "the group node survives the selection").toBe(true);
  expect(kept.radios, "every radio node survives the selection").toEqual([true, true, true, true, true, true]);
});
