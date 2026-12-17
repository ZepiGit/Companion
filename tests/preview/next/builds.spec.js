import { DICTIONARY, VIEWPORTS, bootedApp, expect, invokeCalls as callsOf, overrideCommands, setMode, setUiLang, test } from "../live-suite.fixture.js";

// The Builds tab of the Dioxus build against the preview mock: several builds
// per champion, the item search and quick pick, ordering by mouse and
// keyboard, text import, the live-build marker and the pro builds card. The
// stored `builds_v2` is read back through the mock's storage, so the tests
// see the bytes the old UI and the overlays would read. The file runs inside
// the manifest-registered project family "app".

async function openBuilds(page, scenario) {
  await bootedApp(page, scenario);
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#build-view-recommendations")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#build-recommendations")).toBeVisible();
  await page.locator("#build-view-editor").click();
  await expect(page.locator("#build-view-editor")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#build-editor")).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.__companionData?.itemCount ?? 0)).toBeGreaterThan(0);
}

async function chooseChampion(page, typed, name = typed) {
  await page.locator("#build-champ").fill(typed);
  await expect(page.locator("#build-champ-ac")).toBeVisible();
  await page.locator("#build-champ-ac .champ-ac-opt", { hasText: name }).first().click();
  await expect(page.locator("#build-manager")).toBeVisible();
}

// A tab with the champion chosen and the first build created.
async function withChampion(page, typed = "Ahri", scenario) {
  await openBuilds(page, scenario);
  await chooseChampion(page, typed);
}

const stored = (page, key) =>
  page.evaluate(async (name) => (await window.__TAURI__.core.invoke("storage_initialize", {}))[name] ?? null, key);

const storedBuilds = async (page) => JSON.parse(await stored(page, "builds_v2"));

const proFetches = (page) => callsOf(page, "fetch_probuilds").then((calls) => calls.length);

// Creates a build through the + Build dialog, accepting the proposed name.
async function createBuild(page, name) {
  page.once("dialog", (dialog) => dialog.accept(name));
  await page.locator("#build-new").click();
}

// Breaks every load of one image (a body that is no image) and counts them.
async function breakElectrocute(page, requests, headers) {
  await page.route(/Electrocute\.png/, (route) => {
    requests.count += 1;
    return route.fulfill({ status: 200, contentType: "image/png", ...(headers ? { headers } : {}), body: "not an image" });
  });
}

// Opens the first pro row and returns its head.
async function openFirstProRow(page) {
  await withChampion(page);
  const head = page.locator("#builds-probuilds .pb-head").first();
  await head.click();
  await expect(head).toHaveAttribute("aria-expanded", "true");
  return head;
}

// The page updates before the write reaches the storage, so stored values are
// polled, never read once.
async function expectStoredBuilds(page, pick, expected) {
  await expect
    .poll(async () => {
      const raw = await stored(page, "builds_v2");
      return raw === null ? null : pick(JSON.parse(raw));
    })
    .toEqual(expected);
}

// Items are added through the search: the name finds exactly one Rift item.
// The quick pick of the preview champions (Ahri: Liandry's, Rabadon's and the
// Sorcerer's Shoes) leaves its items out of the results, so these tests add
// Archangel's Staff, Ravenous Hydra and Infinity Edge.
async function addBySearch(page, name) {
  await page.locator("#item-search").fill(name);
  await page.locator("#search-results .item-cell").first().click();
}

const rowNames = (page) => page.locator("#build-list li .item-name").allTextContents();

const ARENA_BUILD = {
  prismatics: [{
    id: 223153,
    name: "Dragonheart",
    tier: "S",
    pickRate: 0.621,
    icon: "https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/criticalmissile_large.webp",
  }],
  common: [],
  starting: [],
  augments: [],
};

const specialRecommendation = `async (answer, args) => {
  const rec = await answer;
  if (args?.position === "ARENA") return { ...rec, arenaBuild: ${JSON.stringify(ARENA_BUILD)} };
  if (args?.position === "MAYHEM") return { ...rec, core: [], itemRecommendations: [
    { id: 6631, tier: "S", metric: "provider-tier", source: "preview-fixture" },
    { id: 3073, tier: "B", metric: "provider-tier", source: "preview-fixture" },
  ] };
  return rec;
}`

// A visible target alone isn't enough: scrolling the document can bring it
// into view while pushing the entire rail above the window.
async function shellBounds(page) {
  return page.evaluate(() => {
    const bounds = (selector) => document.querySelector(selector).getBoundingClientRect();
    return {
      root: window.scrollY,
      railTop: bounds("#tabs-nav").top,
      settingsBottom: bounds('.tab[data-tab="settings"]').bottom,
      mainBottom: bounds("#main").bottom,
    };
  });
}

for (const viewport of VIEWPORTS) {
  test(`Builds: Variants, tier-only and Arena transitions preserve the shell at ${viewport.width}×${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.emulateMedia({ reducedMotion: "reduce" });
    await overrideCommands(page, { fetch_recommendations: specialRecommendation });
    await bootedApp(page, "disconnected&pet=off");
    await page.locator('.tab[data-tab="builds"]').click();
    await setMode(page, "aram");
    await page.locator("#rec-champ").fill("Caitlyn");
    await page.locator("#rec-champ-ac .champ-ac-opt", { hasText: "Caitlyn" }).click();
    await expect(page.locator("#rec-champion-name")).toHaveText("Caitlyn");
    const cards = page.locator("#rec-variants-list .build-variant");
    const shortcut = page.locator("#champion-view-runes");
    const builds = page.locator("#champion-view-build");
    await expect(cards).toHaveCount(4);
    const shell = await shellBounds(page);
    expect(shell.root).toBe(0);
    expect(shell.mainBottom).toBeCloseTo(viewport.height, 0);

    await expect(shortcut).toHaveText("Variants");
    await shortcut.click();
    await expect(shortcut).toHaveAttribute("aria-current", "page");
    await expect.poll(async () => page.evaluate(() => {
      const main = document.getElementById("main");
      const section = document.getElementById("rec-variants-sec");
      const target = section.getBoundingClientRect();
      const port = main.getBoundingClientRect();
      const margin = parseFloat(getComputedStyle(section).scrollMarginTop) || 0;
      const offset = target.top - port.top;
      const scaledMargin = margin * port.height / main.clientHeight;
      return main.scrollTop > 0 && Math.abs(offset - scaledMargin) <= 2;
    })).toBe(true);
    await expect(cards.first()).toBeInViewport({ ratio: 1 });
    expect(await shellBounds(page)).toEqual(shell);
    await cards.nth(1).click();
    await expect(cards.nth(1)).toHaveAttribute("aria-pressed", "true");

    await setMode(page, "mayhem");
    await expect(page.locator("#rec-completed .tier-badge")).toHaveText(["S", "B"]);
    expect(await page.locator("#rec-action-meta").innerText()).toContain("Mayhem");
    await expect(page.locator(".rec-section[data-elem=\"variants\"] .state-card--nodata")).toHaveCount(0);
    await expect(cards).toHaveCount(0);
    await expect(page.locator("#rec-variants-sec")).toBeHidden();
    await expect(shortcut).toHaveText("Completed Items");
    await expect(shortcut).toHaveAttribute("aria-controls", "rec-completed");
    await expect(builds).toBeVisible();
    await expect(page.locator("#rec-act-save")).toBeHidden();
    await shortcut.click();
    await expect(shortcut).toHaveAttribute("aria-current", "page");
    await expect(page.locator("#rec-completed .tier-badge").first()).toBeInViewport({ ratio: 1 });
    await expect.poll(async () => page.evaluate(() => {
      const main = document.getElementById("main");
      const target = document.getElementById("rec-completed");
      const port = main.getBoundingClientRect();
      const offset = target.getBoundingClientRect().top - port.top;
      const margin = parseFloat(getComputedStyle(target).scrollMarginTop) || 0;
      // A short tier list cannot scroll to the top edge; then #main stops at its end.
      const atEnd = main.scrollTop >= main.scrollHeight - main.clientHeight - 1;
      return atEnd || Math.abs(offset - margin * port.height / main.clientHeight) <= 2;
    })).toBe(true);
    expect(await shellBounds(page)).toEqual(shell);

    await setMode(page, "aram");
    await expect(cards).toHaveCount(4);
    await expect(builds).toHaveAttribute("aria-current", "page");
    await shortcut.click();
    await expect(cards.first()).toBeInViewport({ ratio: 1 });
    await expect(shortcut).toHaveAttribute("aria-current", "page");
    await setMode(page, "arena");
    await expect(shortcut).toBeHidden();
    await expect(builds).toHaveAttribute("aria-controls", "champion-build-panel");
    await expect(page.locator(".arena-build [data-arena-group=\"prismatics\"] .arena-pick")).toHaveAttribute("data-id", "223153");
    await expect(page.locator(".arena-build .arena-pick .arena-rate")).toContainText("62.1%");
    expect(await shellBounds(page)).toEqual(shell);

    await setMode(page, "rift");
    await expect(shortcut).toHaveText("Runes");
    await expect(shortcut).toHaveAttribute("aria-controls", "sec-runes");
    await expect(builds).toHaveAttribute("aria-current", "page");
    expect(await shellBounds(page)).toEqual(shell);
  });
}

// The elements of the Arena page that would scroll sideways first: the groups,
// their pick grids and the 18-column skill table.
async function arenaOverflow(page, scope) {
  return page.evaluate((scope) => {
    const main = document.getElementById("main");
    const nodes = [...document.querySelectorAll(`${scope} .arena-build, ${scope} .arena-build section, ${scope} .arena-picks, ${scope} .arena-skills`)];
    return {
      document: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      main: main.scrollWidth - main.clientWidth,
      nodes: nodes.filter((node) => node.scrollWidth > node.clientWidth + 1).map((node) => node.className || node.dataset.arenaGroup),
    };
  }, scope);
}

for (const viewport of VIEWPORTS) {
  test(`Builds: Arena shows the provider's picks in the reference layout without sideways scrolling at ${viewport.width}×${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await bootedApp(page, "disconnected&pet=off");
    await page.locator('.tab[data-tab="builds"]').click();
    await setMode(page, "arena");
    await page.locator("#rec-champ").fill("Caitlyn");
    await page.locator("#rec-champ-ac .champ-ac-opt", { hasText: "Caitlyn" }).click();
    await expect(page.locator("#rec-champion-name")).toHaveText("Caitlyn");
    const arena = page.locator("#build-recommendations .arena-build");
    await expect(arena).toBeVisible();
    const expected = await page.evaluate(() => window.__LOLCOMPANION_PREVIEW_FIXTURES__.arenaBuildCaitlyn);

    for (const group of ["prismatics", "common", "starting", "augments"]) {
      const section = arena.locator(`[data-arena-group="${group}"]`);
      await expect(section).toBeVisible();
      await expect(section.locator("h3")).toHaveText(DICTIONARY[`rec.arena.${group}`].en);
      const rows = expected[group];
      const picks = section.locator(".arena-pick");
      await expect(picks).toHaveCount(rows.length);
      // The backend's display order, the tier letter on the shield and the pick
      // rate with one decimal above its PR label.
      expect(await picks.evaluateAll((nodes) => nodes.map((node) => Number(node.dataset.id)))).toEqual(rows.map((row) => row.id));
      await expect(section.locator(".arena-shield")).toHaveText(rows.map((row) => row.tier));
      await expect(section.locator(".arena-rate")).toHaveText(rows.map((row) => `${(row.pickRate * 100).toFixed(1)}%`));
      await expect(section.locator(".arena-pick abbr")).toHaveText(rows.map(() => "PR"));
    }
    await expect(arena.locator('[data-arena-group="prismatics"] .arena-rate').first()).toHaveText("29.3%");
    await expect(arena.locator('[data-arena-group="starting"] .arena-shield')).toHaveText("D");

    // Augment frames carry the tier color: an S frame matches its shield and differs from an A frame.
    const frames = await arena.locator('[data-arena-group="augments"] .arena-pick').evaluateAll((nodes) => nodes.map((node) => ({
      tier: node.dataset.tier,
      frame: getComputedStyle(node.querySelector(".arena-face")).borderTopColor,
      shield: getComputedStyle(node.querySelector(".arena-shield")).backgroundColor,
    })));
    for (const frame of frames) expect(frame.frame).toBe(frame.shield);
    expect(frames.find((frame) => frame.tier === "S").frame).not.toBe(frames.find((frame) => frame.tier === "A").frame);

    const skills = arena.locator('[data-arena-group="skills"] #rec-skills');
    await expect(skills).toBeVisible();
    await expect(skills.locator('th[scope="col"]')).toHaveText(Array.from({ length: 18 }, (_, index) => String(index + 1)));
    // Ability rows head with the ability icon, or with its letter where the catalog has no icon file.
    await expect(skills.locator('tr[data-key] th[scope="row"]')).toHaveText(["Q", "W", "E", "R"]);
    for (const [key, levels] of [["Q", 5], ["W", 5], ["E", 5], ["R", 3]]) {
      await expect(skills.locator(`tr[data-key="${key}"] td.on`)).toHaveText(Array(levels).fill(key));
      await expect(skills.locator(`tr[data-key="${key}"] td`)).toHaveCount(18);
    }

    // Two equal columns while the groups get 760px, one column below.
    const boxes = await page.evaluate(() => Object.fromEntries(["prismatics", "common", "starting", "skills", "augments"].map((group) => {
      const rect = document.querySelector(`#build-recommendations [data-arena-group="${group}"]`).getBoundingClientRect();
      return [group, { left: rect.left, top: rect.top, width: rect.width }];
    })));
    const width = (await arena.boundingBox()).width;
    if (width >= 760) {
      expect(boxes.common.top).toBeCloseTo(boxes.prismatics.top, 0);
      expect(boxes.common.left).toBeGreaterThan(boxes.prismatics.left + boxes.prismatics.width);
      expect(boxes.common.width).toBeCloseTo(boxes.prismatics.width, 0);
      expect(boxes.skills.top).toBeCloseTo(boxes.starting.top, 0);
      expect(boxes.skills.left).toBeCloseTo(boxes.common.left, 0);
    } else {
      expect(boxes.common.left).toBeCloseTo(boxes.prismatics.left, 0);
      expect(boxes.common.top).toBeGreaterThan(boxes.prismatics.top);
    }
    expect(boxes.starting.top).toBeGreaterThan(boxes.prismatics.top);
    expect(boxes.augments.top).toBeGreaterThan(boxes.skills.top);
    expect(boxes.augments.width).toBeCloseTo(width, 0);
    expect(await arenaOverflow(page, "#build-recommendations")).toEqual({ document: 0, main: 0, nodes: [] });
  });
}

test("the builds tab shows the hint until a champion is chosen", async ({ page }) => {
  await openBuilds(page);
  await expect(page.locator("#build-empty")).toBeVisible();
  await expect(page.locator("#build-manager")).toBeHidden();
  await expect(page.locator("#build-set-live")).toBeHidden();
  await expect(page.locator("#build-champ-pill")).toBeHidden();
  await expect(page.locator("#build-source")).toHaveText("\u2013");
  // The pro card hides together with the manager.
  await expect(page.locator("#builds-probuilds-card")).toBeHidden();
  await expect(page.locator("#build-recommendations")).toBeHidden();
  await page.locator("#build-view-recommendations").click();
  await expect(page.locator("#build-view-recommendations")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#build-recommendations #rec-champ")).toBeVisible();
  await expect(page.locator("#build-editor")).toBeHidden();
});

test("the champion search suggests by keyboard and mouse and opens the manager", async ({ page }) => {
  await openBuilds(page);
  const input = page.locator("#build-champ");
  await expect(input).toHaveAttribute("role", "combobox");
  await expect(input).toHaveAttribute("aria-expanded", "false");
  await input.fill("a");
  await expect(page.locator("#build-champ-ac")).toBeVisible();
  await expect(input).toHaveAttribute("aria-expanded", "true");
  const options = page.locator("#build-champ-ac .champ-ac-opt");
  // Prefix matches first, in name order; the list stops at six.
  await expect(options.first()).toHaveText("Aatrox");
  expect(await options.count()).toBeLessThanOrEqual(6);
  await expect(options.first()).toHaveClass(/active/);
  await expect(input).toHaveAttribute("aria-activedescendant", "build-champ-ac-opt-0");
  await page.keyboard.press("ArrowDown");
  await expect(options.nth(1)).toHaveClass(/active/);
  await page.keyboard.press("ArrowUp");
  await expect(options.first()).toHaveClass(/active/);
  await page.keyboard.press("Escape");
  await expect(page.locator("#build-champ-ac")).toBeHidden();

  await input.fill("ahr");
  await page.keyboard.press("Enter");
  await expect(page.locator("#build-manager")).toBeVisible();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Ahri");
  await expect(input).toHaveValue("Ahri");
  await expect(page.locator("#build-source")).toHaveText("Ahri");
  await expect(page.locator("#build-empty")).toBeHidden();
  // The pick edits the builds only; the champions tab selection stays.
  expect(await stored(page, "currentChamp")).toBeNull();
  // A first build exists in the view, the document is not written yet.
  await expect(page.locator("#build-chips .chip")).toHaveCount(1);
  await expect(page.locator("#build-chips .chip-name")).toHaveText("Build 1");
  expect(await stored(page, "builds_v2")).toBeNull();
});

test("a typed name resolves on commit like the old change handler", async ({ page }) => {
  await openBuilds(page);
  await page.locator("#build-champ").fill("lee");
  await page.locator("#build-champ").blur();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Lee Sin");
  await expect(page.locator("#build-champ")).toHaveValue("Lee Sin");
});

test("+ Build asks for a name, activates the new build and persists it", async ({ page }) => {
  await withChampion(page);
  let asked;
  page.once("dialog", async (dialog) => {
    asked = { message: dialog.message(), proposed: dialog.defaultValue() };
    await dialog.accept("  Frisch  ");
  });
  await page.locator("#build-new").click();
  await expect(page.locator("#build-chips .chip")).toHaveCount(2);
  expect(asked.proposed).toBe("Build 2");
  await expect(page.locator("#build-chips .chip.active .chip-name")).toHaveText("Frisch");
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].active, 1);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds.map((build) => build.name), ["Build 1", "Frisch"]);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[1], { name: "Frisch", items: [], off: [] });

  // A cancelled prompt changes nothing.
  page.once("dialog", (dialog) => dialog.dismiss());
  await page.locator("#build-new").click();
  await expect(page.locator("#build-chips .chip")).toHaveCount(2);
});

test("rename changes the active build and delete clears the last one", async ({ page }) => {
  await withChampion(page);
  page.once("dialog", (dialog) => dialog.accept("Umbenannt"));
  await page.locator("#build-rename").click();
  await expect(page.locator("#build-chips .chip-name")).toHaveText("Umbenannt");
  await addBySearch(page, "Archangel");
  await expect(page.locator("#build-list li")).toHaveCount(1);

  // The only build is cleared, not deleted, and keeps its name.
  await page.locator("#build-delete").click();
  await expect(page.locator("#build-chips .chip")).toHaveCount(1);
  await expect(page.locator("#build-chips .chip-name")).toHaveText("Umbenannt");
  await expect(page.locator("#build-list li")).toHaveCount(0);
  await expect(page.locator("#build-gold-total")).toHaveText("\u2013");

  // With two builds, delete removes the active one.
  await createBuild(page, "Zweiter");
  await expect(page.locator("#build-chips .chip")).toHaveCount(2);
  await page.locator("#build-delete").click();
  await expect(page.locator("#build-chips .chip")).toHaveCount(1);
  await expect(page.locator("#build-chips .chip-name")).toHaveText("Umbenannt");
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds.length, 1);
});

test("search results add an item, the total sums the gold and Enter takes the best match", async ({ page }) => {
  await withChampion(page);
  // The empty query lists finished items of at least 2200 gold only.
  const cells = page.locator("#search-results .item-cell");
  await expect(cells.first()).toBeVisible();
  expect(await page.locator("#search-results .item-cell.comp").count()).toBe(0);

  await addBySearch(page, "Archangel");
  await expect(page.locator("#build-list li")).toHaveCount(1);
  await expect(page.locator("#build-list li .item-name")).toHaveText("Archangel's Staff");
  await expect(page.locator("#build-list li .build-gold")).toHaveText("2,900 g");
  await expect(page.locator("#build-gold-total")).toHaveText("2,900 g");
  await expect(page.locator("#build-chips .chip-count")).toHaveText("1");

  // Enter adds the top hit; a component is searchable too.
  await page.locator("#item-search").fill("tiamat");
  await expect(page.locator("#search-results .item-cell.comp")).toHaveCount(1);
  await page.locator("#item-search").press("Enter");
  await expect(page.locator("#build-list li")).toHaveCount(2);
  await expect(page.locator("#build-gold-total")).toHaveText("4,100 g");

  // Clear empties the field and keeps the focus there.
  await page.locator("#search-clear").click();
  await expect(page.locator("#item-search")).toHaveValue("");
  await expect(page.locator("#item-search")).toBeFocused();

  await page.locator("#item-search").fill("zzzz");
  await expect(page.locator("#search-results .grid-empty")).toBeVisible();
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].items, [3003, 3077]);
});

test("the include checkbox, the arrow buttons and remove edit one build", async ({ page }) => {
  await withChampion(page);
  for (const name of ["Archangel", "Hydra", "Infinity"]) await addBySearch(page, name);
  await expect(page.locator("#build-list li")).toHaveCount(3);
  expect(await rowNames(page)).toEqual(["Archangel's Staff", "Ravenous Hydra", "Infinity Edge"]);
  // The first open step carries the next mark.
  await expect(page.locator("#build-list li").first()).toHaveClass(/next/);

  const rows = page.locator("#build-list li");
  await rows.nth(0).locator('input[type="checkbox"]').uncheck();
  await expect(rows.nth(0)).toHaveClass(/off/);
  await expect(rows.nth(1)).toHaveClass(/next/);
  // The switched-off row no longer counts.
  await expect(page.locator("#build-gold-total")).toHaveText("6,800 g");

  // Moving a row takes its off flag along.
  await rows.nth(0).hover();
  await rows.nth(0).locator("button.move", { hasText: "\u2193" }).click();
  expect(await rowNames(page)).toEqual(["Ravenous Hydra", "Archangel's Staff", "Infinity Edge"]);
  await expect(rows.nth(1)).toHaveClass(/off/);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].off, [1]);

  await rows.nth(2).hover();
  await rows.nth(2).locator("button.remove").click();
  await expect(rows).toHaveCount(2);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].items, [3074, 3003]);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].off, [1]);
});

test("rows reorder by drag and drop with the mouse", async ({ page }) => {
  await withChampion(page);
  for (const name of ["Archangel", "Hydra", "Infinity"]) await addBySearch(page, name);
  const rows = page.locator("#build-list li");
  await expect(rows).toHaveCount(3);
  await expect(rows.first()).toHaveAttribute("draggable", "true");
  await rows.nth(0).dragTo(rows.nth(2));
  await expect.poll(() => rowNames(page)).toEqual(["Ravenous Hydra", "Infinity Edge", "Archangel's Staff"]);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].items, [3074, 3031, 3003]);
  // The drag marks are gone once the drop is done.
  await expect(page.locator("#build-list li.dragging, #build-list li.drop-target")).toHaveCount(0);
});

test("rows reorder by keyboard and the focus follows the item", async ({ page }) => {
  await withChampion(page);
  for (const name of ["Archangel", "Hydra", "Infinity"]) await addBySearch(page, name);
  const rows = page.locator("#build-list li");
  await expect(rows).toHaveCount(3);
  await rows.nth(0).locator('input[type="checkbox"]').focus();
  await page.keyboard.press("Alt+ArrowDown");
  await expect.poll(() => rowNames(page)).toEqual(["Ravenous Hydra", "Archangel's Staff", "Infinity Edge"]);
  await expect(rows.nth(1).locator('input[type="checkbox"]')).toBeFocused();
  await page.keyboard.press("Alt+ArrowDown");
  await expect.poll(() => rowNames(page)).toEqual(["Ravenous Hydra", "Infinity Edge", "Archangel's Staff"]);
  await expect(rows.nth(2).locator('input[type="checkbox"]')).toBeFocused();
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(() => rowNames(page)).toEqual(["Ravenous Hydra", "Archangel's Staff", "Infinity Edge"]);
  // The ends refuse: the order stays and nothing is written beyond the list.
  await rows.nth(0).locator('input[type="checkbox"]').focus();
  await page.keyboard.press("Alt+ArrowUp");
  expect(await rowNames(page)).toEqual(["Ravenous Hydra", "Archangel's Staff", "Infinity Edge"]);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].items, [3074, 3003, 3031]);
});

test("clicking an item name sets the manual target and the radios follow", async ({ page }) => {
  await withChampion(page);
  for (const name of ["Archangel", "Hydra"]) await addBySearch(page, name);
  await expect(page.locator('input[name="tmode"][value="build"]')).toBeChecked();
  await page.locator("#build-list li .item-name", { hasText: "Hydra" }).click();
  await expect(page.locator('input[name="tmode"][value="manual"]')).toBeChecked();
  await expect(page.locator("#build-list li.target")).toHaveCount(1);
  await expect(page.locator("#build-list li.target .badge")).toBeVisible();
  await expect.poll(() => stored(page, "flexTarget_v1")).toBe("3074");
  await expect.poll(() => stored(page, "targetMode_v1")).toBe("manual");
  // Back to the build order clears the manual target.
  await page.locator('input[name="tmode"][value="build"]').check();
  await expect(page.locator("#build-list li.target")).toHaveCount(0);
  await expect.poll(() => stored(page, "flexTarget_v1")).toBeNull();
  await expect.poll(() => stored(page, "targetMode_v1")).toBe("build");
});

test("chips switch builds, mark the favorite and the live button follows", async ({ page }) => {
  await withChampion(page);
  await createBuild(page, "Zweiter");
  const chips = page.locator("#build-chips .chip");
  await expect(chips).toHaveCount(2);
  // Source labels are neutral, never a provider.
  await expect(chips.first().locator(".chip-src")).toHaveText("Custom");

  // Setting live marks the active build as the exclusive favorite.
  await expect(page.locator("#build-set-live")).not.toHaveClass(/is-active/);
  await page.locator("#build-set-live").click();
  await expect(chips.nth(1)).toHaveClass(/fav/);
  await expect(chips.nth(1).locator(".chip-fav-badge")).toBeVisible();
  await expect(page.locator("#build-set-live")).toHaveClass(/is-active/);
  await expect(page.locator("#build-origin")).toBeHidden();

  // Selecting the other chip makes it active and the favorite.
  await chips.nth(0).click();
  await expect(chips.nth(0)).toHaveClass(/active/);
  await expect(chips.nth(0)).toHaveClass(/fav/);
  await expect(chips.nth(1)).not.toHaveClass(/fav/);
  // The star clears the favorite without moving the active build.
  await chips.nth(0).locator(".chip-fav").click();
  await expect(chips.nth(0)).not.toHaveClass(/fav/);
  await expect(chips.nth(0)).toHaveClass(/active/);
  await expect(page.locator("#build-set-live")).not.toHaveClass(/is-active/);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds.map((build) => build.fav), [false, false]);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].active, 0);
});

test("tags toggle on the active build and a custom tag is asked by prompt", async ({ page }) => {
  await withChampion(page);
  const tags = page.locator("#build-tags .tag-chip");
  await expect(tags).toHaveCount(6);
  await tags.filter({ hasText: "SoloQ" }).click();
  await expect(tags.filter({ hasText: "SoloQ" })).toHaveClass(/on/);
  await expect(page.locator("#build-chips .chip-tag")).toHaveText("SoloQ");
  page.once("dialog", (dialog) => dialog.accept("  Eigen  "));
  await page.locator("#build-tags .tag-chip.add").click();
  await expect(page.locator("#build-tags .tag-chip.custom")).toHaveText("Eigen \u00d7");
  await page.locator("#build-tags .tag-chip.custom").click();
  await expect(page.locator("#build-tags .tag-chip.custom")).toHaveCount(0);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0].tags, ["SoloQ"]);
});

test("text import replaces the items and an unrecognized text is refused", async ({ page }) => {
  await withChampion(page);
  await addBySearch(page, "Tiamat");
  await page.locator(".import-box summary").click();
  await page.locator("#build-input").fill("Rabadon's Deathcap\n  Liandry's Torment \n\nnot an item\n3031");
  await page.locator("#build-import").click();
  await expect.poll(() => rowNames(page)).toEqual(["Rabadon's Deathcap", "Liandry's Torment", "Infinity Edge"]);
  await expect(page.locator("#build-input")).toHaveValue("");
  await expect(page.locator("#dashboard-toast")).toBeVisible();
  await expect(page.locator("#dashboard-toast")).toHaveText(/imported|saved|loaded/i);
  await expect(page.locator("#build-origin")).toBeVisible();
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0], {
    name: "Build 1",
    items: [3089, 6653, 3031],
    off: [],
    src: "Import",
  });

  // Nothing recognized: the failure toast shows and the build stays.
  await page.locator("#build-input").fill("nonsense");
  await page.locator("#build-import").click();
  await expect(page.locator("#dashboard-toast")).toHaveText("Import failed — no items recognized");
  expect(await rowNames(page)).toEqual(["Rabadon's Deathcap", "Liandry's Torment", "Infinity Edge"]);
});

test("an item-set JSON imports in purchase order", async ({ page }) => {
  await withChampion(page);
  await page.locator(".import-box summary").click();
  const set = JSON.stringify({
    title: "Carry",
    associatedChampions: [103],
    blocks: [{ type: "Core", items: [{ id: "1052", count: 1 }, { id: "3089", count: 1 }, { id: "2003", count: 5 }] }],
  });
  await page.locator("#build-input").fill(set);
  await page.locator("#build-import").click();
  await expect.poll(() => rowNames(page)).toEqual(["Amplifying Tome", "Rabadon's Deathcap"]);
});

test("the stored document keeps the key order and the fields the old UI reads", async ({ page }) => {
  await withChampion(page);
  await createBuild(page, "Zweiter");
  await addBySearch(page, "Archangel");
  await page.locator("#build-set-live").click();
  await expect.poll(async () => (await stored(page, "builds_v2")) ?? "").toContain('"fav":true');
  const raw = await stored(page, "builds_v2");
  // Exactly the bytes JSON.stringify writes for this document.
  expect(raw).toBe(JSON.stringify(JSON.parse(raw)));
  expect(raw).toBe(
    '{"default":{"builds":[{"name":"Standard","items":[],"off":[]}],"active":0},' +
      '"perChamp":{"103":{"builds":[{"name":"Build 1","items":[],"off":[],"fav":false},' +
      '{"name":"Zweiter","items":[3003],"off":[],"fav":true}],"active":1}}}',
  );
});

test("a champion added later lands in integer key order in the stored document", async ({ page }) => {
  await withChampion(page, "Jinx");
  await addBySearch(page, "Archangel");
  await chooseChampion(page, "Ahri");
  await addBySearch(page, "Hydra");
  await expect.poll(async () => Object.keys((await storedBuilds(page)).perChamp)).toEqual(["103", "222"]);
});

test("the quick pick offers the champion's popular items and adds one", async ({ page }) => {
  await withChampion(page);
  const panel = page.locator("#build-item-qp");
  await expect(panel).toBeVisible();
  const tiles = page.locator("#build-item-qp-grid .qp-tile");
  await expect(tiles).toHaveCount(3);
  // Ordered by popularity; the item the table lacks stays out.
  expect(await page.locator("#build-item-qp-grid .qp-tile-name").allTextContents()).toEqual([
    "Liandry's Torment",
    "Rabadon's Deathcap",
    "Sorcerer's Shoes",
  ]);
  await expect(page.locator("#build-item-popularity-label")).toHaveAttribute("data-i18n", "builds.itemPickRate");
  await expect(page.locator("#build-item-qp-empty")).toBeHidden();
  const calls = await callsOf(page, "fetch_recommendations");
  expect(calls).toHaveLength(1);
  expect(calls[0]).toMatchObject({ slug: "Ahri", championId: 103, position: "AUTO", region: "GLOBAL", tier: "emerald" });

  await tiles.first().click();
  await expect(page.locator("#build-list li .item-name")).toHaveText("Liandry's Torment");
  // The item in the build leaves the quick pick and the results.
  await expect(tiles).toHaveCount(2);
  await expect(page.locator("#build-item-qp-grid .qp-tile-name", { hasText: "Liandry" })).toHaveCount(0);
  // Re-rendering after the edit does not ask for the recommendation again.
  const again = (await callsOf(page, "fetch_recommendations")).length;
  expect(again).toBe(1);
});

test("a champion switch asks for that champion's recommendation once", async ({ page }) => {
  await withChampion(page);
  await expect(page.locator("#build-item-qp-grid .qp-tile")).toHaveCount(3);
  await chooseChampion(page, "Jinx");
  await expect(page.locator("#build-item-qp-grid .qp-tile-name").first()).toHaveText("Yun Tal Wildarrows");
  const slugs = (await callsOf(page, "fetch_recommendations")).map((args) => args.slug);
  expect(slugs).toEqual(["Ahri", "Jinx"]);
});

test("the pro card loads once per champion, shows six rows and expands", async ({ page }) => {
  await openBuilds(page);
  await expect(page.locator("#builds-probuilds-card")).toBeHidden();
  await chooseChampion(page, "Ahri");
  const card = page.locator("#builds-probuilds-card");
  await expect(card).toBeVisible();
  const rows = page.locator("#builds-probuilds .pb-row");
  await expect(rows).toHaveCount(15);
  await expect(page.locator("#builds-probuilds .pb-row:visible")).toHaveCount(6);
  const toggle = page.locator("#builds-probuilds-toggle");
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(toggle).toHaveAttribute("aria-controls", "builds-probuilds");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#builds-probuilds")).toHaveClass(/is-expanded/);
  await expect(page.locator("#builds-probuilds .pb-row:visible")).toHaveCount(15);
  await toggle.click();
  await expect(page.locator("#builds-probuilds .pb-row:visible")).toHaveCount(6);

  // A build edit re-renders without asking again.
  await addBySearch(page, "Archangel");
  await expect(rows).toHaveCount(15);
  const calls = await callsOf(page, "fetch_probuilds");
  expect(calls).toEqual([{ slug: "Ahri", championId: 103 }]);
  // Another champion fetches again.
  await chooseChampion(page, "Jinx");
  await expect.poll(() => proFetches(page)).toBe(2);
});

test("a pro row opens as an accordion by mouse and keyboard and Escape closes it", async ({ page }) => {
  await withChampion(page);
  const heads = page.locator("#builds-probuilds .pb-head");
  await expect(heads.first()).toBeVisible();
  await expect(heads.first()).toHaveAttribute("role", "button");
  await expect(heads.first()).toHaveAttribute("aria-expanded", "false");
  await heads.first().click();
  await expect(heads.first()).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#builds-probuilds .pb-row.open .pb-detail")).toBeVisible();
  await expect(page.locator("#builds-probuilds .pb-row.open .skill-matrix .sm-row")).toHaveCount(4);
  // Opening another row closes the first one.
  await heads.nth(1).focus();
  await page.keyboard.press("Enter");
  await expect(heads.nth(1)).toHaveAttribute("aria-expanded", "true");
  await expect(heads.first()).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("Escape");
  await expect(heads.nth(1)).toHaveAttribute("aria-expanded", "false");
  // A click inside the open detail closes it again.
  await heads.nth(2).click();
  await page.locator("#builds-probuilds .pb-row.open .pb-detail").click();
  await expect(page.locator("#builds-probuilds .pb-row.open")).toHaveCount(0);
});

// The old listener sits on the document, so the key works wherever the focus
// went after the row opened.
test("Escape closes the open pro row after the focus moved into the item search", async ({ page }) => {
  const head = await openFirstProRow(page);
  await page.locator("#item-search").focus();
  await page.keyboard.press("Escape");
  await expect(head).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("#builds-probuilds .pb-row.open")).toHaveCount(0);
});

test("Escape closes the open pro row when no element holds the focus", async ({ page }) => {
  const head = await openFirstProRow(page);
  await page.evaluate(() => document.activeElement?.blur());
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(head).toHaveAttribute("aria-expanded", "false");
});

// The document listener of the web build covers the same keys, so a listener
// above the shell root that swallows the event takes it away from the
// document and leaves the root handler alone in charge (the desktop renderer).
test("the shell root handler closes the open pro row without the document listener", async ({ page }) => {
  const head = await openFirstProRow(page);
  await page.evaluate(() => document.body.addEventListener("keydown", (event) => event.stopPropagation()));
  await page.locator("#item-search").focus();
  await page.keyboard.press("Escape");
  await expect(head).toHaveAttribute("aria-expanded", "false");
});

// The pro-builds card builds a row's detail on its first opening and only
// hides it when the row collapses: the images in it are not loaded again.
test("a pro detail is built on its first opening and only hidden when it collapses", async ({ page }) => {
  await withChampion(page);
  const row = page.locator("#builds-probuilds .pb-row").first();
  await expect(row).toBeVisible();
  await expect(row.locator(".pb-detail .rune-icon")).toHaveCount(0);
  const requests = { count: 0 };
  await breakElectrocute(page, requests);
  await row.locator(".pb-head").click();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveClass(/img-missing/);
  expect(requests.count).toBe(2);
  await row.locator(".pb-head").click();
  await expect(row.locator(".pb-detail")).toBeHidden();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveCount(1);
  await row.locator(".pb-head").click();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveClass(/img-missing/);
  await page.waitForTimeout(1000);
  expect(requests.count).toBe(2);
});

test("Escape without an open pro row leaves the page alone", async ({ page }) => {
  await withChampion(page);
  await page.locator("#item-search").fill("Archangel");
  await page.keyboard.press("Escape");
  await expect(page.locator("#item-search")).toHaveValue("Archangel");
  await expect(page.locator("#builds-probuilds .pb-row.open")).toHaveCount(0);
});

// The onboarding dialog and the pro-builds card each keep a document
// listener without stopPropagation, so one Escape ends both. The two bridges of the Dioxus
// build must not release or swallow each other. The dialog covers the page,
// so the open row is prepared with dispatched events.
test("one Escape closes the first-start dialog and the open pro row together", async ({ page }) => {
  await bootedApp(page, "onboarding");
  await expect(page.locator("#onboarding-overlay")).toBeVisible();
  // The Live tab behind the dialog names items, so the boot loads the item
  // table once; the editor below uses that table instead of asking again.
  await expect.poll(async () => (await callsOf(page, "get_item_db")).length).toBe(1);
  await page.locator('.tab[data-tab="builds"]').dispatchEvent("click");
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await page.locator("#build-view-editor").dispatchEvent("click");
  await expect(page.locator("#build-editor")).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.__companionData?.itemCount ?? 0)).toBeGreaterThan(0);
  expect(await callsOf(page, "get_item_db")).toHaveLength(1);
  await page.locator("#build-champ").fill("Ahri");
  await page.locator("#build-champ-ac .champ-ac-opt", { hasText: "Ahri" }).first().dispatchEvent("mousedown");
  await expect(page.locator("#build-manager")).toBeVisible();
  const head = page.locator("#builds-probuilds .pb-head").first();
  await expect(head).toBeAttached();
  await head.dispatchEvent("click");
  await expect(head).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#onboarding-overlay")).toBeVisible();

  await page.keyboard.press("Escape");
  await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
  await expect(head).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("#builds-probuilds .pb-row.open")).toHaveCount(0);

  // The listener of the closed dialog is released and the row bridge is
  // still installed: a row opened afterwards closes on Escape as before.
  await head.click();
  await expect(head).toHaveAttribute("aria-expanded", "true");
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press("Escape");
  await expect(head).toHaveAttribute("aria-expanded", "false");
});

test("import top build replaces the items with the pro's known final build", async ({ page }) => {
  await withChampion(page);
  await expect(page.locator("#builds-pro-actions")).toBeVisible();
  await page.locator("#builds-pro-import").click();
  // The mock's final build has three items the table knows.
  await expect.poll(() => rowNames(page)).toEqual(["Liandry's Torment", "Sorcerer's Shoes", "Rabadon's Deathcap"]);
  await expect(page.locator("#dashboard-toast")).toBeVisible();
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds[0], {
    name: "Build 1",
    items: [6653, 3020, 3089],
    off: [],
    src: "ProBuild",
  });
});

test("the favorite button saves a pro match as a build and a second press clears it", async ({ page }) => {
  await withChampion(page);
  const chovy = page.locator("#builds-probuilds .pb-row").nth(1);
  await expect(chovy.locator(".pb-name")).toHaveText("Chovy");
  await chovy.locator(".pb-fav").click();
  const chips = page.locator("#build-chips .chip");
  await expect(chips).toHaveCount(2);
  await expect(chips.nth(1).locator(".chip-name")).toHaveText("Pro: Chovy");
  await expect(chips.nth(1)).toHaveClass(/fav/);
  await expect(chips.nth(1)).toHaveClass(/active/);
  await expect(chips.nth(1).locator(".chip-src")).toHaveText("Pro");
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds.length, 2);
  await expect.poll(async () => (await storedBuilds(page)).perChamp["103"].builds[1].fav).toBe(true);
  const saved = (await storedBuilds(page)).perChamp["103"].builds[1];
  expect(saved).toMatchObject({ name: "Pro: Chovy", items: [3003, 3020, 3089], off: [], src: "ProBuild", fav: true });
  await expect(page.locator("#build-list li .item-name")).toHaveText(["Archangel's Staff", "Sorcerer's Shoes", "Rabadon's Deathcap"]);
  expect(Object.keys(saved.pro)).toEqual(["name", "runes", "spells", "skillOrder", "finalBuild"]);
  expect(saved.pro.finalBuild).toEqual([3003, 3020, 3089, 3135, 4645, 3157, 3041]);
  expect(saved.assetVersion).toMatch(/^\d+\.\d+\.\d+$/);

  await chovy.locator(".pb-fav").click();
  await expect(chips.nth(1)).not.toHaveClass(/fav/);
  await expectStoredBuilds(page, (builds) => builds.perChamp["103"].builds.map((build) => build.fav), [false, false]);
});

test("outside Rift the pro card hides and a returning Rift shows it again without a new request", async ({ page }) => {
  await withChampion(page);
  await expect(page.locator("#builds-probuilds-card")).toBeVisible();
  await page.locator("#mode-alt-toggle").click();
  await expect(page.locator("#builds-probuilds-card")).toBeHidden();
  await page.locator('.mode-btn[data-mode="rift"]').click();
  await expect(page.locator("#builds-probuilds-card")).toBeVisible();
  await expect(page.locator("#builds-probuilds .pb-row")).toHaveCount(15);
  const calls = await proFetches(page);
  expect(calls).toBe(1);
});

// renderManager() rebuilds the memoized pro list (loadBuildsProbuilds →
// renderBuildsProResult → renderProBuilds): six rows, none open, the toggle
// collapsed, no detail until a row opens again. It runs on a mode switch, on
// the build mutations that redraw the manager and on a language change; item
// edits only redraw the build list.
async function expandAndOpen(page) {
  const list = page.locator("#builds-probuilds");
  await expect(list.locator(".pb-row")).toHaveCount(15);
  await page.locator("#builds-probuilds-toggle").click();
  await expect(page.locator("#builds-probuilds-toggle")).toHaveAttribute("aria-expanded", "true");
  await list.locator(".pb-row").nth(7).locator(".pb-head").click();
  await expect(list.locator(".pb-row").nth(7)).toHaveClass(/open/);
  await expect(list.locator(".pb-row").nth(7).locator(".pb-detail .pbd-block")).not.toHaveCount(0);
}

async function expectRebuiltList(page) {
  const list = page.locator("#builds-probuilds");
  await expect(list.locator(".pb-row:visible")).toHaveCount(6);
  await expect(page.locator("#builds-probuilds-toggle")).toHaveAttribute("aria-expanded", "false");
  await expect(list).not.toHaveClass(/is-expanded/);
  await expect(list.locator(".pb-row.open")).toHaveCount(0);
  await expect(list.locator(".pb-detail .pbd-block")).toHaveCount(0);
}

// The list as expandAndOpen left it: nothing redrew it.
async function expectUntouchedList(page) {
  await page.waitForTimeout(300);
  await expect(page.locator("#builds-probuilds-toggle")).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#builds-probuilds .pb-row").nth(7)).toHaveClass(/open/);
  await expect(page.locator("#builds-probuilds .pb-row.open .pb-detail .pbd-block")).not.toHaveCount(0);
}

// Holds or fails the catalog commands the test names; installed before the
// mock bridge exists. `Date.now` can be moved forward (the lock after a failed
// names load counts on it).
async function controlCatalogs(page) {
  await page.addInitScript(() => {
    const control = { hold: new Set(), fail: new Set(), pending: [], calls: {} };
    window.__catalogs = control;
    window.__skewMs = 0;
    const realNow = Date.now.bind(Date);
    Date.now = () => realNow() + window.__skewMs;
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = (command, args) => {
          control.calls[command] = (control.calls[command] || 0) + 1;
          if (control.fail.has(command)) return Promise.reject(`${command} unavailable`);
          if (!control.hold.has(command)) return invoke(command, args);
          return new Promise((resolve, reject) => control.pending.push({ command, release: () => Promise.resolve(invoke(command, args)).then(resolve, reject) }));
        };
        installed = value;
      },
    });
  });
}

const catalogCalls = (page, command) => page.evaluate((name) => window.__catalogs.calls[name] || 0, command);

async function releaseCatalog(page, command) {
  await expect.poll(() => page.evaluate((name) => window.__catalogs.pending.filter((entry) => entry.command === name).length, command)).toBeGreaterThan(0);
  await page.evaluate((name) => {
    window.__catalogs.hold.delete(name);
    for (const entry of window.__catalogs.pending.filter((entry) => entry.command === name)) entry.release();
    window.__catalogs.pending = window.__catalogs.pending.filter((entry) => entry.command !== name);
  }, command);
}

test("after a trip to ARAM the memoized pro list comes back collapsed with no row open", async ({ page }) => {
  // Every load of the keystone icon fails, and nothing caches the failure.
  const requests = { count: 0 };
  await breakElectrocute(page, requests, { "cache-control": "no-store" });
  await withChampion(page);
  await expandAndOpen(page);
  await expect(page.locator("#builds-probuilds .pb-row.open .rune-icon.keystone")).toHaveClass(/img-missing/);
  expect(requests.count).toBe(2);
  await page.locator("#mode-alt-toggle").click();
  await expect(page.locator("#builds-probuilds-card")).toBeHidden();
  await page.locator('.mode-btn[data-mode="rift"]').click();
  await expect(page.locator("#builds-probuilds-card")).toBeVisible();
  await expectRebuiltList(page);
  expect(await proFetches(page)).toBe(1);
  // The first opening builds a new detail with new image attempts.
  const row = page.locator("#builds-probuilds .pb-row").first();
  await row.locator(".pb-head").click();
  await expect(row.locator(".pb-detail .rune-icon.keystone")).toHaveClass(/img-missing/);
  expect(requests.count).toBe(4);
});

test("a manager redraw rebuilds the memoized pro list, an item edit does not", async ({ page }) => {
  await withChampion(page);
  // An item edit only redraws the build list.
  await expandAndOpen(page);
  await addBySearch(page, "Archangel");
  await expect(page.locator("#build-list li")).not.toHaveCount(0);
  await expect(page.locator("#builds-probuilds .pb-row.open")).toHaveCount(1);
  await expect(page.locator("#builds-probuilds-toggle")).toHaveAttribute("aria-expanded", "true");

  // A new build redraws the manager.
  await createBuild(page, "Second");
  await expect(page.locator("#build-chips .chip")).toHaveCount(2);
  await expectRebuiltList(page);

  // So does choosing a build chip.
  await expandAndOpen(page);
  await page.locator("#build-chips .chip").first().click();
  await expectRebuiltList(page);

  // And a language change.
  await expandAndOpen(page);
  await setUiLang(page, "de");
  await expect(page.locator('[data-i18n="builds.orderTitle"]')).toHaveText("Build-Reihenfolge");
  await expectRebuiltList(page);
  expect(await proFetches(page)).toBe(1);
});

// The locale switch loads the items and the names apart; the item callback
// redraws the manager, installing the names does not.
test("a catalog reload redraws the pro list when its items are in, not when the names leave or arrive", async ({ page }) => {
  await controlCatalogs(page);
  await withChampion(page);
  await expandAndOpen(page);
  await page.evaluate(() => {
    window.__catalogs.hold.add("get_item_db");
    window.__catalogs.hold.add("get_static_meta");
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  // The items are out, the names are gone: no redraw yet.
  await expect.poll(() => page.evaluate(() => window.__catalogs.pending.length)).toBeGreaterThan(0);
  await expectUntouchedList(page);
  // The items arrive: the manager redraws.
  await releaseCatalog(page, "get_item_db");
  await expectRebuiltList(page);
  // The names arrive later: no redraw.
  await expandAndOpen(page);
  await releaseCatalog(page, "get_static_meta");
  await expect.poll(() => page.evaluate(() => window.__companionData?.locale)).toBe("de_DE");
  await expectUntouchedList(page);
  expect(await proFetches(page)).toBe(1);
});

test("a names load on its own neither redraws the pro list nor fetches it again", async ({ page }) => {
  await controlCatalogs(page);
  await withChampion(page);
  // The names of a new client locale fail; the items of that load still arrive (a redraw).
  await page.evaluate(() => {
    window.__catalogs.fail.add("get_static_meta");
    window.previewRuntime.emit("locale", { locale: "de_DE" });
  });
  await expect.poll(() => catalogCalls(page, "get_static_meta")).toBe(2);
  await expandAndOpen(page);
  const itemLoads = await catalogCalls(page, "get_item_db");

  // After the lock, the tier list (on its activation or its retry) loads the
  // names alone.
  await page.evaluate(() => {
    window.__catalogs.fail.delete("get_static_meta");
    window.__skewMs += 61_000;
  });
  await page.locator('.tab[data-tab="recs"]').click();
  const card = page.locator("#tier-list-container .state-card--error");
  await expect
    .poll(async () => (await catalogCalls(page, "get_static_meta")) === 3 || (await card.isVisible()))
    .toBe(true);
  if ((await catalogCalls(page, "get_static_meta")) < 3) await card.getByRole("button").click();
  await expect.poll(() => catalogCalls(page, "get_static_meta")).toBe(3);
  await expect(page.locator("#tier-list-container .tier-table-row").first()).toBeVisible();
  expect(await catalogCalls(page, "get_item_db")).toBe(itemLoads);

  await page.locator('.tab[data-tab="builds"]').click();
  await expectUntouchedList(page);
  expect(await proFetches(page)).toBe(1);
});

// The handlers trim the prompt and return on a blank name before the manager
// redraws; a valid name redraws even when it changes nothing.
test("a blank build name redraws nothing, the same name again redraws the manager", async ({ page }) => {
  await withChampion(page);
  await expandAndOpen(page);
  await createBuild(page, "   ");
  await expect(page.locator("#build-chips .chip")).toHaveCount(1);
  await expectUntouchedList(page);
  page.once("dialog", (dialog) => dialog.accept(""));
  await page.locator("#build-rename").click();
  await expectUntouchedList(page);
  const current = (await page.locator("#build-chips .chip.active .chip-name").textContent()).trim();
  page.once("dialog", (dialog) => dialog.accept(current));
  await page.locator("#build-rename").click();
  await expectRebuiltList(page);
  await expect(page.locator("#build-chips .chip.active .chip-name")).toHaveText(current);
});

test("a failing pro request shows an error card and never the provider name", async ({ page }) => {
  await openBuilds(page);
  await page.evaluate(() => window.previewRuntime.setCommandFailure("fetch_probuilds", "probuildstats.com: HTTP 503"));
  await chooseChampion(page, "Ahri");
  const error = page.locator("#builds-probuilds .state-card--error");
  await expect(error).toBeVisible();
  await expect(error).toHaveAttribute("role", "alert");
  await expect(error).toContainText("HTTP 503");
  await expect(error).not.toContainText("probuildstats");
  await expect(page.locator("#builds-probuilds .pb-row")).toHaveCount(0);
  await expect(page.locator("#builds-probuilds-toggle")).toBeHidden();
  // A failure is not remembered: the next champion asks again and succeeds.
  await page.evaluate(() => window.previewRuntime.setCommandFailure("fetch_probuilds", null));
  await chooseChampion(page, "Jinx");
  await expect(page.locator("#builds-probuilds .pb-row")).toHaveCount(15);
});

test("the restored champion and the live inventory mark owned rows and the next step", async ({ page }) => {
  // The scenario stores currentChamp (Ahri) and a favorite build
  // [6653, 3020, 3089], and its live snapshot carries the same three items.
  await openBuilds(page, "ingame-full-build");
  await expect(page.locator("#build-manager")).toBeVisible();
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Ahri");
  const rows = page.locator("#build-list li");
  await expect(rows).toHaveCount(3);
  for (const index of [0, 1, 2]) await expect(rows.nth(index)).toHaveClass(/owned/);
  await expect(page.locator("#build-chips .chip")).toHaveClass(/fav/);
  // A step the inventory does not cover is the next one.
  await addBySearch(page, "Infinity");
  await expect(rows).toHaveCount(4);
  await expect(rows.nth(3)).toHaveClass(/next/);
  await expect(rows.nth(0)).toHaveClass(/owned/);
});

test("the age of a pro match follows the UI language", async ({ page }) => {
  await withChampion(page);
  const age = page.locator("#builds-probuilds .pb-row .pb-time").first();
  await expect(age).toHaveText(/ days ago$/);
  const switchTo = (lang) => setUiLang(page, lang);
  await switchTo("de");
  await expect(age).toHaveText(/^vor [\d.]+ Tagen$/);
  await switchTo("es");
  await expect(age).toHaveText(/^hace [\d.]+ d\u00edas$/);
  await switchTo("ko");
  await expect(age).toHaveText(/^[\d,]+\uc77c \uc804$/);
  await switchTo("fr");
  await expect(age).toHaveText("Baguette Baguette Baguette");
  await switchTo("en");
  await expect(age).toHaveText(/ days ago$/);
});

// The old page renders a memoised answer again on every render and reads the
// clock each time, so the age keeps pace with the page instead of staying at
// the moment the answer arrived.
test("the age of a pro match counts from the time of each render", async ({ page }) => {
  await withChampion(page);
  const age = page.locator("#builds-probuilds .pb-row .pb-time").first();
  await expect(age).toHaveText(/^\d+ days ago$/);
  const days = Number((await age.textContent()).match(/^(\d+)/)[1]);
  const requests = () => proFetches(page);
  expect(await requests()).toBe(1);
  // Three days pass on the page's clock.
  await page.evaluate(() => {
    const now = Date.now;
    Date.now = () => now() + 3 * 24 * 3600 * 1000;
  });
  // A language switch renders the card again from its memo.
  await setUiLang(page, "de");
  await expect(age).toHaveText(`vor ${days + 3} Tagen`);
  expect(await requests(), "the memo answered, nothing was fetched again").toBe(1);
});

test("the language switch retranslates the tab", async ({ page }) => {
  await withChampion(page);
  await setUiLang(page, "de");
  await expect(page.locator('[data-i18n="builds.orderTitle"]')).toHaveText("Build-Reihenfolge");
  await expect(page.locator("#build-delete")).toHaveText("L\u00f6schen");
  await expect(page.locator("#build-champ")).toHaveAttribute("placeholder", /Champion/);
});

// The item table loads before a recommendation shows: a partial table is
// fresh for a minute; the first quick pick after it
// asks for the table again, without any language switch.
test("a quick pick a minute after a partial item table loads the table again", async ({ page }) => {
  await page.addInitScript(() => {
    window.__skewMs = 0;
    const realNow = Date.now.bind(Date);
    Date.now = () => realNow() + window.__skewMs;
    // The mock's table without the optional evidence: `partial`, checked
    // again in a minute.
    let tauri;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => tauri,
      set(value) {
        const original = value.core.invoke;
        value.core.invoke = async (name, args) => {
          const answer = await original(name, args);
          return name === "get_item_db" && args?.withStatus === true
            ? { ...answer, evidenceComplete: false, evidenceRecheckAfterMs: 60_000 }
            : answer;
        };
        tauri = value;
      },
    });
  });
  const calls = async (command) => (await callsOf(page, command)).length;
  await withChampion(page);
  await expect(page.locator("#build-item-qp-grid .qp-tile")).toHaveCount(3);
  expect(await page.evaluate(() => window.__companionData?.itemStatus)).toBe("partial");
  expect(await calls("get_item_db")).toBe(1);

  await page.evaluate(() => {
    window.__skewMs = 61_000;
  });
  await chooseChampion(page, "Jinx");
  await expect(page.locator("#build-item-qp-grid .qp-tile-name").first()).toHaveText("Yun Tal Wildarrows");
  await expect.poll(() => calls("get_item_db")).toBe(2);
  expect(await calls("get_static_meta")).toBe(1);
  expect((await callsOf(page, "get_item_db"))[1])
    .toEqual({ locale: expect.any(String), withStatus: true, allowFallback: false, version: "16.18.1" });
});
