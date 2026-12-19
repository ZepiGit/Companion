import { DICTIONARY, emit, expect, overflowGate, overrideCommands, stored, test } from "../live-suite.fixture.js";

// The live board of the live tab in the Dioxus app against the preview mock:
// the cards of the running game and of the champ select (runes, skill order,
// matchups, next buy with its components, spells, power spikes), the no-game
// hint, the customize drawer with its order, hidden widgets, toast and undo,
// the keyboard and the drag reorder, and the lifecycle writes of the `live`
// listener.

const order = (page) =>
  page.evaluate(() =>
    ["left", "right"].map((side) =>
      [...document.querySelectorAll(`#live-rec [data-live-column="${side}"] > [data-reorder]`)].map((card) => card.dataset.reorder)
    )
  );

const scenarioLive = (page, name) =>
  page.evaluate((scenario) => window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios[scenario].find(([event, payload]) => event === "live" && payload.inGame)[1], name);

async function openBoard(page, scenario = "champ-select-ahri") {
  await page.goto(`/?preview=${scenario}&pet=off`);
  await expect(page.locator("#live-rec")).toBeVisible();
  await expect(page.locator("#live-runes .rune-page")).toHaveCount(1);
}

test("the running game fills the board: runes, skills, next buy with its gold bar, spells and power spikes", async ({ page }) => {
  await openBoard(page, "ingame-jinx");
  await expect(page.locator("#live-empty")).toBeHidden();
  const progress = page.locator("#live-card");
  await expect(progress).toBeVisible();
  await expect(page.locator("#live-power-card")).toHaveCount(0);
  await expect(progress.locator("#next-row")).toBeVisible();
  await expect(progress.locator("#next-skip")).toBeVisible();
  await expect(page.locator("#next-progress")).toHaveAttribute("style", /^transform: scaleX\([0-9.]+\);$/);
  const track = page.locator("#next-row .live-gold-track");
  await expect(track).toHaveAttribute("role", "progressbar");
  await expect(track).not.toHaveAttribute("aria-hidden", /.*/);
  await expect(page.locator("#live-skills .loadout-skill-grid")).toHaveCount(1);
  await expect(page.locator("#live-spells .live-spell-combo")).toHaveCount(2);
  await expect(progress.locator("#live-power-spikes .live-power-row").first()).toBeVisible();
  const sections = progress.locator("#next-row, #live-power-spikes, #live-variants, #live-augments");
  expect(await sections.evaluateAll((nodes) => nodes.map((node) => node.id))).toEqual([
    "next-row", "live-power-spikes", "live-variants", "live-augments",
  ]);
  await expect(page.locator("#badge-live")).toHaveClass(/on/);
});

test("live status opens by keyboard and the freshness marker returns focus to its summary", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  await openBoard(page, "ingame-jinx");
  const status = page.locator("#live-data-status");
  const summary = status.locator("summary");
  await summary.press("Enter");
  await expect(status).toHaveJSProperty("open", true);
  await summary.press("Space");
  await expect(status).toHaveJSProperty("open", false);
  const marker = page.locator("#live-card .live-source-mark");
  await expect(marker).toHaveAttribute("data-freshness", "unknown");
  // Icon-sized control in the card title: the state is its accessible name and tooltip.
  await expect(marker).toHaveText("");
  await expect(marker).toHaveAttribute("aria-label", new RegExp(`^${DICTIONARY["rec.freshnessUnknown"].en} · `));
  await expect(page.locator("#live-card > h2 .live-source-mark")).toHaveCount(1);
  const box = await marker.boundingBox();
  expect(box.height).toBeGreaterThanOrEqual(32);
  await marker.press("Enter");
  await expect(status).toHaveJSProperty("open", true);
  await expect(summary).toBeFocused();
  await expect(page.locator("#live-spike-remaining")).toContainText("2 items away");
  expect(await overflowGate(page, ["#live-rec", "#live-data-status", "#live-card"])).toEqual([]);
});

test("unknown gold removes affordability and an unknown inventory removes the purchase projection", async ({ page }) => {
  await openBoard(page, "ingame-gold-short");
  const live = await scenarioLive(page, "ingame-gold-short");
  const tick = { ...live, gold: 0, validity: { gold: false, abilities: true, scores: true } };
  await emit(page, "live", tick);
  await expect(page.locator("#next-gold")).toHaveText(DICTIONARY["live.buy.goldUnknown"].en);
  await expect(page.locator("#live-card [role=progressbar]")).toHaveCount(0);
  await expect(page.locator("#next-components-wrap")).toBeHidden();
  await emit(page, "live", { ...tick, validity: { ...tick.validity, gold: true } });
  await expect(page.locator("#next-row [role=progressbar]")).toHaveAttribute("aria-valuenow", "0");
  await emit(page, "live", { ...tick, players: tick.players.map(p => p.isMe ? { ...p, items: null } : p) });
  await expect(page.locator("#next-inventory")).toHaveText(DICTIONARY["live.buy.inventoryUnknown"].en);
  await expect(page.locator("#next-row")).toBeHidden();
  await expect(page.locator("#live-spike-remaining")).toHaveCount(0);
});

test("buy alternatives disclose their live evidence and patch by keyboard", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 720 });
  // Data Dragon 16.18.1: the preview slice lacks Void Staff and its jewel.
  await overrideCommands(page, {
    get_item_db: `(answer) => {
      const items = answer.items ?? answer;
      items[4630] = { ...items[1026], name: "Blighting Jewel", image: "4630.png", gold: 1100, from: [1052], tags: ["MagicPenetration", "SpellDamage"] };
      items[3135] = { ...items[3089], name: "Void Staff", image: "3135.png", gold: 3000, from: [4630, 1026], tags: ["MagicPenetration", "SpellDamage"] };
      return answer;
    }`,
  });
  await openBoard(page, "ingame-gold-short");
  const live = await scenarioLive(page, "ingame-gold-short");
  const enemies = live.players.filter(p => p.team !== live.team);
  for (const player of enemies.slice(0, 2)) player.items = [{ id: 3065, count: 1, slot: 0 }];
  await emit(page, "live", live);
  const alternatives = page.locator("#next-alternatives");
  await expect(alternatives.locator(".component-name")).toHaveText("Void Staff");
  await expect(alternatives.locator(".component-reason")).toHaveText(DICTIONARY["live.buy.enemyMagicResist"].en.replace("{n}", "2"));
  await expect(alternatives.locator(".component-missing")).toContainText("200");
  await alternatives.locator("summary").press("Enter");
  const source = alternatives.locator("details p");
  await expect(source).toBeVisible();
  await expect(source).toContainText(DICTIONARY["live.buy.inventorySource"].en);
  await expect(source).toContainText("16.18.1");
  expect(await overflowGate(page, ["#live-rec", "#live-card", "#next-alternatives", "#next-alternatives details"])).toEqual([]);
});

test("a running ARAM game owns skills and spells without duplicate dashboard cards", async ({ page }) => {
  await page.goto("/?preview=ingame-aram&pet=off");
  await expect(page.locator("#live-data-status")).toBeVisible();
  await expect(page.locator("#live-skills-card")).toBeHidden();
  await expect(page.locator("#live-spells-card")).toBeHidden();
  await expect(page.locator("#live-spells")).not.toContainText(DICTIONARY["live.spellRationale"].en);
});

test("champ select shows power spikes without a purchase row or skip action", async ({ page }) => {
  await openBoard(page);
  await expect(page.locator("#live-card #live-power-spikes .live-power-row").first()).toBeVisible();
  await expect(page.locator("#next-row, #next-skip, #live-build-tag")).toHaveCount(0);
});

test("a draft mode change replaces Rift spikes with variants or champion tiers, never a purchase", async ({ page }) => {
  await openBoard(page);
  const draft = await page.evaluate(async () => {
    await window.previewRuntime.replaySettled();
    const events = window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios["champ-select-ahri"];
    return events.find(([name]) => name === "champ-select")[1];
  });
  const pick = { ...draft, role: null, position: null, mapId: 12, enemies: [], enemyPositions: [] };
  const progress = page.locator("#live-card");
  await emit(page, "champ-select", { ...pick, mode: "ARAM", gameMode: "ARAM", queueId: 450 });
  await expect(progress.locator("#live-variants .build-variant").first()).toBeVisible();
  await expect(progress.locator("#live-power-spikes, #next-row")).toHaveCount(0);
  await emit(page, "champ-select", { ...pick, mode: "MAYHEM", gameMode: "KIWI", queueId: 2400 });
  await expect(progress.locator("#live-augments .live-augment").first()).toContainText("Preview Prismatic S");
  await expect(progress.locator("#live-augments")).toBeVisible();
  await expect(progress.locator("#live-variants")).toBeHidden();
  await expect(progress.locator("#live-power-spikes, #next-row")).toHaveCount(0);
});

test("the no-game hint opens the Champions and the Builds tab", async ({ page }) => {
  await page.goto("/?preview=disconnected");
  await expect(page.locator("#live-empty")).toBeVisible();
  await expect(page.locator("#live-rec")).toBeHidden();
  await page.locator("#live-browse-champions").click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await page.locator('.tab[data-tab="live"]').click();
  await page.locator("#live-open-builds").click();
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
});

test("customize opens, hides, restores, moves by keyboard and closes with the focus given back", async ({ page }) => {
  await openBoard(page);
  const button = page.locator("#customize-btn");
  const editing = () => page.evaluate(() => Boolean(window.__companionCustomize));
  expect(await editing()).toBe(false);
  expect(await page.evaluate(() => Boolean(window.__companionPickAdvisorKeys))).toBe(false);
  await button.focus();
  await button.click();
  await expect.poll(editing).toBe(true);
  await expect(page.locator("body")).toHaveClass(/edit-mode/);
  await expect(page.locator("#customize-drawer")).toBeVisible();
  await expect(page.locator("#customize-drawer")).toHaveClass(/open/);
  await expect(page.locator("#close-drawer-btn")).toBeFocused();
  await expect(button).toHaveAttribute("aria-pressed", "true");
  await expect(button).toHaveText("Done");

  await page.locator('[data-reorder="live-skills-card"] .card-remove-btn').click();
  await expect(page.locator("#live-skills-card")).toBeHidden();
  await expect.poll(() => stored(page, "liveHidden_v1")).toBe('["live-skills-card"]');
  const widget = page.locator('.drawer-widget[data-id="live-skills-card"]');
  await expect(widget).toContainText("Ability max order");
  // The drawer is a 100vw bottom sheet under the window's zoom, wider than
  // the viewport on the old page too: its controls are clicked in place.
  await widget.locator("button").dispatchEvent("click");
  await expect(page.locator("#live-skills-card")).toBeVisible();
  await expect.poll(() => stored(page, "liveHidden_v1")).toBe("[]");
  await expect(page.locator(".drawer-widget")).toHaveCount(0);

  // ▲ on the last card moves it one place up among the visible cards.
  const before = await order(page);
  expect(before).toEqual([["live-runes-card", "live-skills-card", "live-matchups"], ["live-card", "live-spells-card"]]);
  await page.locator('[data-reorder="live-spells-card"] .card-move-up').click();
  const after = [before[0], ["live-spells-card", "live-card"]];
  await expect.poll(() => order(page)).toEqual(after);
  await expect.poll(() => stored(page, "liveLayout_v1")).toBe(JSON.stringify(after.flat()));
  await expect(page.locator("#dashboard-toast")).toContainText("Layout updated");

  await page.keyboard.press("Escape");
  await expect(page.locator("#customize-drawer")).toBeHidden();
  await expect(page.locator("body")).not.toHaveClass(/edit-mode/);
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute("aria-pressed", "false");
  await expect(button).toHaveText("Customize");
  await expect.poll(editing).toBe(false);
  await expect(page.locator("#customize-drawer")).toHaveCount(0);
});

test("a keyboard move re-appends the cards: the focus falls back to the page like on the old board", async ({ page }) => {
  await openBoard(page);
  await page.locator("#customize-btn").click();
  const up = page.locator('[data-reorder="live-spells-card"] .card-move-up');
  await up.focus();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await order(page))[1]).toEqual(["live-spells-card", "live-card"]);
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
});

test("a stored order and hidden widgets come back when the board applies the layout again", async ({ page }) => {
  await openBoard(page);
  await page.locator("#customize-btn").click();
  await page.locator('[data-reorder="live-spells-card"] .card-move-up').click();
  await page.locator('[data-reorder="live-spells-card"] .card-move-up').click();
  await page.locator('[data-reorder="live-runes-card"] .card-remove-btn').click();
  await page.locator("#close-drawer-btn").dispatchEvent("click");
  const saved = await order(page);
  // Hiding a card applies the stored order again: the two moves stand.
  expect(saved).toEqual([["live-runes-card", "live-skills-card", "live-spells-card"], ["live-matchups", "live-card"]]);
  const layout = await stored(page, "liveLayout_v1");
  const hidden = await stored(page, "liveHidden_v1");
  expect(hidden).toBe('["live-runes-card"]');
  // A fresh page (the preview keeps its storage per load) gets the two keys
  // from the backend; opening the drawer applies them.
  await page.reload();
  await expect(page.locator("#live-runes-card")).toBeVisible();
  await emit(page, "app-storage-changed", { key: "liveLayout_v1", value: layout, sourceId: "backend" });
  await emit(page, "app-storage-changed", { key: "liveHidden_v1", value: hidden, sourceId: "backend" });
  // The fresh page starts in the default order.
  expect((await order(page))[1]).toEqual(["live-card", "live-spells-card"]);
  await page.locator("#customize-btn").click();
  await expect.poll(() => order(page)).toEqual(saved);
  await expect(page.locator("#live-runes-card")).toBeHidden();
  await expect(page.locator('.drawer-widget[data-id="live-runes-card"]')).toHaveCount(1);
});

test("a drag across the columns moves the very card and saves the order", async ({ page }) => {
  // Tall enough that both cards are on screen for the pointer.
  await page.setViewportSize({ width: 1568, height: 2400 });
  await openBoard(page);
  await page.locator("#customize-btn").click();
  await page.evaluate(() => { document.getElementById("live-skills-card").__marker = "kept"; });
  const handle = page.locator('[data-reorder="live-skills-card"] .card-drag-handle');
  const target = page.locator("#live-spells-card");
  const from = await handle.boundingBox();
  const to = await target.boundingBox();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await expect(page.locator(".dragging")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect.poll(() => page.evaluate(() => Boolean(window.__companionCustomize))).toBe(false);
  await page.mouse.up();
  await expect(page.locator(".dragging, .drop-target")).toHaveCount(0);
  await page.locator("#customize-btn").click();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + from.width / 2 + 10, from.y + from.height / 2 + 10, { steps: 2 });
  await page.mouse.move(to.x + to.width / 2, to.y + to.height - 4, { steps: 8 });
  await page.mouse.up();
  await expect.poll(async () => (await order(page))[1]).toContain("live-skills-card");
  expect(await page.evaluate(() => document.getElementById("live-skills-card").__marker)).toBe("kept");
  const now = await order(page);
  await expect.poll(() => stored(page, "liveLayout_v1")).toBe(JSON.stringify([...now[0], ...now[1]]));
  await expect(page.locator(".dragging, .drop-target")).toHaveCount(0);
  await expect(page.locator("#dashboard-toast")).toContainText("Layout updated");
});

test("the toast's undo restores the layout before the change", async ({ page }) => {
  await openBoard(page);
  await page.locator("#customize-btn").click();
  await page.locator('[data-reorder="live-spells-card"] .card-remove-btn').click();
  await expect(page.locator("#live-spells-card")).toBeHidden();
  const toast = page.locator("#dashboard-toast");
  await expect(toast).toContainText("Widget hidden");
  await toast.getByRole("button", { name: "Undo" }).click();
  await expect(page.locator("#live-spells-card")).toBeVisible();
  await expect(toast).toContainText("Layout restored");
  await expect(toast.getByRole("button")).toHaveCount(0);
});

test("Tab wraps inside the open drawer and Escape from outside closes it", async ({ page }) => {
  await openBoard(page);
  await page.locator("#customize-btn").click();
  await page.locator('[data-reorder="live-card"] .card-remove-btn').click();
  const close = page.locator("#close-drawer-btn");
  const add = page.locator('.drawer-widget[data-id="live-card"] button');
  await add.focus();
  await page.keyboard.press("Tab");
  await expect(close).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(add).toBeFocused();
  await page.locator('.tab[data-tab="live"]').focus();
  await page.keyboard.press("Escape");
  await expect(page.locator("#customize-drawer")).toBeHidden();
  await expect(page.locator("#customize-btn")).toBeFocused();
});

test("leaving the live tab ends the edit mode and hides the customize button", async ({ page }) => {
  await openBoard(page);
  await page.locator("#customize-btn").click();
  await page.locator('.tab[data-tab="builds"]').click();
  await expect(page.locator("#customize-drawer")).toBeHidden();
  await expect(page.locator("body")).not.toHaveClass(/edit-mode/);
  await expect(page.locator("#customize-btn")).toBeHidden();
});

test("a running game takes the stored pick, clears the last match's skips and ends a bought manual target", async ({ page }) => {
  await page.goto("/?preview=disconnected&pet=off");
  const live = await scenarioLive(page, "ingame-gold-short");
  for (const [key, value] of [
    ["currentChamp", JSON.stringify({ id: 222, name: "Jinx" })],
    ["skips_v1", "[6653]"],
    ["targetMode_v1", "manual"],
    ["flexTarget_v1", "3089"],
  ]) {
    await emit(page, "app-storage-changed", { key, value, sourceId: "backend" });
    await expect.poll(() => stored(page, key)).toBe(value);
  }
  await emit(page, "live", { ...live, items: [] });
  await expect.poll(() => stored(page, "currentChamp")).toBe('{"id":103,"name":"Ahri"}');
  await expect.poll(() => stored(page, "skips_v1")).toBeNull();
  expect(await stored(page, "targetMode_v1")).toBe("manual");
  await emit(page, "live", { ...live, items: [3089], gameTime: live.gameTime + 1 });
  await expect.poll(() => stored(page, "flexTarget_v1")).toBeNull();
  expect(await stored(page, "targetMode_v1")).toBe("build");
});

test("save as build stores the live recommendation's first core for the active champion and opens Builds", async ({ page }) => {
  await openBoard(page, "ingame-jinx");
  const save = page.locator("#live-act-save");
  await expect(save).toBeAttached();
  // The control stays hidden, as on the old page, but the click still adopts.
  await save.dispatchEvent("click");
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#build-champ-pill-name")).toHaveText("Jinx");
  await expect(page.locator("#build-chips .chip.active .chip-name")).toHaveText("Meta ADC");
  // ingame-jinx recommendation: starter 1055, first core 3032/3031/3085, boots
  // 3006; late repeats the core and drops out.
  const saved = [1055, 3032, 3031, 3085, 3006];
  await expect(page.locator("#build-list .item-name")).toHaveText([
    "Doran's Blade",
    "Yun Tal Wildarrows",
    "Infinity Edge",
    "Runaan's Hurricane",
    "Berserker's Greaves",
  ]);
  await expect
    .poll(async () => {
      const raw = await stored(page, "builds_v2");
      const scope = raw && JSON.parse(raw).perChamp?.["222"];
      return scope ? { active: scope.active, items: scope.builds[scope.active]?.items } : null;
    })
    .toEqual({ active: 1, items: saved });
});

test("loading-live shows the result sequence, not the win-rate fallback", async ({ page }) => {
  await page.goto("/?preview=loading-live&pet=off");
  await expect(page.locator("#live-loading")).toBeVisible();
  await expect(page.locator("#live-loading .lv-row")).toHaveCount(10);
  const top = page.locator("#live-loading .lv-row", { hasText: "TopLaner" });
  await expect(top.locator('[data-field="form"]')).toHaveText("3/5");
  await expect(top.locator(".lv-res")).toHaveText(["W", "L", "W", "L", "W"]);
});

test("loading-roster and loading-ended keep the live tab normal", async ({ page }) => {
  for (const scenario of ["loading-roster", "loading-ended"]) {
    await page.goto(`/?preview=${scenario}&pet=off`);
    await expect(page.locator("#live-loading")).toBeHidden();
  }
});

test("main window status card shares the pulse and shows no glow under .no-anim", async ({ page }) => {
  await page.setViewportSize({ width: 1568, height: 1029 });
  await page.goto("/?preview=ingame-jungler&jungle=mia&pet=off");
  await page.locator('.tab[data-tab="live"]').click();
  const danger = page.locator("#jungle-live-body .ov-jungler--danger");
  await expect(danger).toBeVisible();
  const live = await page.evaluate(() => {
    const el = document.querySelector("#jungle-live-body .ov-jungler--danger");
    const after = getComputedStyle(el, "::after");
    const animations = document.getAnimations().filter((a) => a.effect?.target === el && a.effect.pseudoElement === "::after");
    return {
      animationName: after.animationName,
      animatedProperties: [...new Set(animations.flatMap((a) => a.effect.getKeyframes().flatMap((k) => Object.keys(k))))]
        .filter((key) => !["offset", "easing", "composite", "computedOffset"].includes(key)),
    };
  });
  expect(live.animationName).toBe("jungle-pulse");
  expect(live.animatedProperties).toEqual(["opacity"]);
  await page.evaluate(() => document.documentElement.classList.add("no-anim"));
  const noAnim = await page.evaluate(() => {
    const el = document.querySelector("#jungle-live-body .ov-jungler--danger");
    const after = getComputedStyle(el, "::after");
    return { animationName: after.animationName, opacity: after.opacity };
  });
  expect(noAnim.animationName).toBe("none");
  expect(noAnim.opacity).toBe("0");
});

test("saving without a favorite points the next buy at the stored build before the next tick", async ({ page }) => {
  await openBoard(page, "ingame-jinx");
  const raw = await stored(page, "builds_v2");
  const data = JSON.parse(raw);
  for (const build of data.perChamp["222"].builds) delete build.fav;
  await emit(page, "app-storage-changed", { key: "builds_v2", value: JSON.stringify(data), sourceId: "backend" });
  await expect.poll(() => stored(page, "builds_v2")).toBe(JSON.stringify(data));
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.locator("#live-act-save").dispatchEvent("click");
  await expect(page.locator("#tab-builds")).toHaveClass(/active/);
  await expect(page.locator("#live-build-tag")).toHaveText("★ Meta ADC");
  await expect(page.locator("#next-name")).toHaveText("Doran's Blade");
});
