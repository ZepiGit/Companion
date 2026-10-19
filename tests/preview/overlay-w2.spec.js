// T2.9 Browserproben gegen die echten W2-Szenarien (Vite-Preview + Mock).
// Keine echte Bildschirmaufnahme: Relic-Snapshots sind synthetische Fixtures.
import { expect, test } from "./live-suite.fixture.js";

const w2 = (page, fn, arg) => page.evaluate(fn, arg);

test("item diff: five index-paired rows, own team left, equal sums still redraw on slot/kill/language changes", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/overlay.html?preview=overlay-w2-items");
  const host = page.locator("#itemdiff");
  await expect(host.locator(".item-diff")).toBeVisible();
  await expect(host.locator(".item-diff__row")).toHaveCount(5);
  await expect(host.locator(".ivrow")).toHaveCount(0);
  await expect(host.locator(".item-diff__player--left.item-diff__player--me")).toHaveCount(1);
  const sums = await host.locator(".item-diff__sum").allTextContents();
  const before = await host.innerHTML();
  await w2(page, () => previewRuntime.emit("live", __LOLCOMPANION_PREVIEW_FIXTURES__.w2.items({ variant: "slots", kills: "alt", observedAtUnixMs: Date.now() })));
  await expect.poll(() => host.innerHTML()).not.toBe(before);
  expect(await host.locator(".item-diff__sum").allTextContents()).toEqual(sums);
  await w2(page, () => I18N.setLang("de"));
  await expect(host.locator(".item-diff__title")).toHaveText(await page.evaluate(() => I18N.t("overlay.panel.itemdiff")));
  await w2(page, () => previewRuntime.emit("live", __LOLCOMPANION_PREVIEW_FIXTURES__.w2.items({ unknownKey: "W2Enemy1#EUW", observedAtUnixMs: Date.now() })));
  await expect(host.locator(".item-diff__delta--incomplete")).toBeVisible();
  await expect(host.locator(".item-diff__arrow")).toHaveCount(0);
  await w2(page, () => I18N.setLang("en"));
});

test("wards: default off, counts net decreases while off, own position and registry hold", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/overlay.html?preview=overlay-w2-wards");
  const host = page.locator("#wards");
  await expect(host.locator(".ward-counter")).toBeVisible();
  const emit = (controlWards, session = "A") => w2(page, ([count, s]) => previewRuntime.emit("live",
    __LOLCOMPANION_PREVIEW_FIXTURES__.w2.wards({ controlWards: count, session: s, observedAtUnixMs: Date.now() })), [controlWards, session]);
  const mine = host.locator('[data-player-key="Zeptarus#EUW"] .ward-counter__cell');
  // Aus: nichts sichtbar, Beobachtung läuft weiter.
  await w2(page, () => AppStorage.setItem("wards_v1", "0"));
  await expect(host).toBeHidden();
  await emit(1); await emit(0);
  await w2(page, () => AppStorage.setItem("wards_v1", "1"));
  await emit(0);
  await expect(mine.locator(".ward-counter__count")).toHaveText("2");
  await expect(host.locator('[data-player-key="W2Ally5#EUW"] .ward-counter__cell.is-untrackable')).toHaveCount(1);
  await expect(host.locator('[data-player-key="W2Ally1#EUW"] .ward-counter__cell.is-untrackable')).toHaveCount(0);
  const box = await host.boundingBox();
  expect(Math.round(box.x)).toBe(220);
  // Registry-Hold: Ward-Hold auf Taste X.
  await w2(page, () => AppStorage.setItem("overlayHold_v1", JSON.stringify({ wards: { mode: "hold", key: "X" } })));
  await expect(host).toBeHidden();
  await w2(page, () => previewRuntime.emit("global-key", { key: "X", down: true }));
  await expect(host).toBeVisible();
  await emit(2, "B"); await emit(1, "B");
  await expect(mine.locator(".ward-counter__count")).toHaveText("1");
});

test("inhibitors: Map11 and Map12 numbers appear in their own click-through layer and the timeline, and vanish on gate loss", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/overlay.html?preview=overlay-w2-inhib-sr");
  await w2(page, () => AppStorage.setItem("overlayHold_v1", JSON.stringify({ timers: { mode: "always", key: "Tab" }, inhibitors: { mode: "always", key: "Tab" } })));
  const tick = (options) => w2(page, (o) => previewRuntime.emit("live", __LOLCOMPANION_PREVIEW_FIXTURES__.w2[o.kind]({ ...o.args, observedAtUnixMs: Date.now() })), options);
  await tick({ kind: "inhibSr", args: {} });
  const layer = page.locator("#inhibitor-timers");
  await expect(layer.locator(".inhibitor-timer")).toHaveCount(2);
  await expect(layer.locator('[data-key="ORDER:bot"]')).toHaveText("0:50");
  await expect(layer).toHaveCSS("pointer-events", "none");
  await expect(page.locator("#timers")).toContainText("0:50 INHIBITOR BLUE BOT");
  await expect(page.locator('#minimap-timers [data-kind="inhibitor"]')).toHaveCount(0);
  // T5.1: eigener Inhibitor-Schalter leert Layer und Zeitachsenzeile, "1" stellt beides wieder her.
  await w2(page, () => AppStorage.setItem("inhibitors_v1", "0"));
  await expect(layer.locator(".inhibitor-timer")).toHaveCount(0);
  await expect(page.locator("#timers")).not.toContainText("INHIBITOR");
  await w2(page, () => AppStorage.setItem("inhibitors_v1", "1"));
  await expect(layer.locator('[data-key="ORDER:bot"]')).toHaveText("0:50");
  await expect(page.locator("#timers")).toContainText("0:50 INHIBITOR BLUE BOT");
  for (const args of [{ mapNumber: null }, { mapNumber: "11" }, { mapId: 12 }, { hud: { gameForeground: false } }]) {
    await tick({ kind: "inhibSr", args });
    await expect(layer.locator(".inhibitor-timer"), JSON.stringify(args)).toHaveCount(0);
    await tick({ kind: "inhibSr", args: {} });
    await expect(layer.locator(".inhibitor-timer")).toHaveCount(2);
  }
  // TTL: ohne weiteren Liveevent verschwindet die Zahl nach 1,2 s.
  await expect(layer.locator(".inhibitor-timer")).toHaveCount(0, { timeout: 3000 });
  await page.setViewportSize({ width: 2560, height: 1440 });
  await tick({ kind: "inhibAram", args: { gameMode: "KIWI" } });
  await expect(layer.locator(".inhibitor-timer")).toHaveText(["3:20"]);
});

test("ARAM heal: synthetic tracking snapshot shows the observed deadline; unknown and stale epochs draw nothing", async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 1440 });
  await page.goto("/overlay.html?preview=overlay-w2-relic");
  await w2(page, () => AppStorage.setItem("overlayHold_v1", JSON.stringify({ timers: { mode: "always", key: "Tab" } })));
  const keepFresh = () => w2(page, () => {
    const fx = __LOLCOMPANION_PREVIEW_FIXTURES__.w2;
    let revision = 500;
    window.__w2Tick = setInterval(() => {
      previewRuntime.emit("live", fx.relicLive({ observedAtUnixMs: Date.now() }));
      previewRuntime.relic.set(fx.relicSnapshot({ revision: revision++, observedAtUnixMs: Date.now(), relics: window.__w2Rows || fx.relicRows("countdown") }));
    }, 200);
  });
  await keepFresh();
  const heal = page.locator('#aram-heal-timers [data-relic-id="heal:1"]');
  await expect(heal).toHaveText("53");
  await expect(heal).toHaveAttribute("data-assumption", "wiki-beam-2.5s");
  await expect(page.locator("#aram-heal-timers")).toHaveCSS("pointer-events", "none");
  // Timer-Präferenz aus: Heal bleibt (eigener Opt-in), nutzt aber den timers-Hold.
  await w2(page, () => AppStorage.setItem("timers_v1", "0"));
  await expect(heal).toHaveText("53");
  await w2(page, () => AppStorage.setItem("overlayHold_v1", JSON.stringify({ timers: { mode: "hold", key: "X" } })));
  await expect(heal).toHaveCount(0);
  await w2(page, () => previewRuntime.emit("global-key", { key: "X", down: true }));
  await expect(heal).toHaveText("53");
  await w2(page, () => { window.__w2Rows = __LOLCOMPANION_PREVIEW_FIXTURES__.w2.relicRows("unknown"); });
  await expect(heal).toHaveCount(0);
  await w2(page, () => { clearInterval(window.__w2Tick); });
  await expect(page.locator("#aram-heal-timers .aram-heal-timer")).toHaveCount(0);
});

for (const scenario of ["overlay-w2-relic-unknown", "overlay-w2-relic-stale"]) {
  test(`${scenario} never shows a relic number`, async ({ page }) => {
    await page.setViewportSize({ width: 2560, height: 1440 });
    await page.goto(`/overlay.html?preview=${scenario}`);
    await w2(page, () => AppStorage.setItem("overlayHold_v1", JSON.stringify({ timers: { mode: "always", key: "Tab" } })));
    await expect(page.locator("#panel")).toBeAttached();
    await page.waitForTimeout(400);
    await expect(page.locator("#aram-heal-timers .aram-heal-timer")).toHaveCount(0);
  });
}

test("relic command errors keep the confirmed state; nine cards in every language", async ({ page }) => {
  await page.goto("/?preview=dashboard&pet=off");
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
  await expect(page.locator("#overlay-card-grid .overlay-card-customize")).toHaveCount(11);
  const toggle = page.locator("#relic-enabled");
  await toggle.scrollIntoViewIfNeeded();
  await expect(toggle).toBeEnabled();
  await page.evaluate(() => previewRuntime.setCommandFailure("set_relic_tracker_enabled", "disk full"));
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await expect.poll(() => page.evaluate(() => AppStorage.getItem("relicTracker_v1"))).toBe(null);
  await page.evaluate(() => previewRuntime.setCommandFailure("set_relic_tracker_enabled", null));
  // Verzögerte Setterantwort: Busy sperrt nur den eigenen Schalter.
  await page.evaluate(() => previewRuntime.setCommandDelay("set_relic_tracker_enabled", 400));
  await toggle.click();
  await expect(toggle).toBeDisabled();
  await expect(page.locator("#wards-toggle")).toBeEnabled();
  await expect(toggle).toBeChecked();
  await expect(toggle).toBeEnabled();
  await page.evaluate(() => previewRuntime.setCommandDelay("set_relic_tracker_enabled", 0));
  for (const lang of ["de", "es", "ko", "fr", "en"]) {
    await page.evaluate((code) => I18N.setLang(code), lang);
    const raw = await page.evaluate(() => [...document.querySelectorAll('[data-overlay-card="wards"] [data-i18n], [data-overlay-card="aram-heal"] [data-i18n]')]
      .filter((n) => n.textContent.trim() === n.dataset.i18n).map((n) => n.dataset.i18n));
    expect(raw, lang).toEqual([]);
    await expect(page.locator("#relic-enabled-hint")).toHaveText(await page.evaluate(() => I18N.t("relic.enableHint")));
  }
});
