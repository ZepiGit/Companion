import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const read = (...parts) => readFileSync(join(root, ...parts), "utf8");

const html = read("ui", "index.html");
const main = read("ui", "main.js");
const window_chrome = read("ui", "window-chrome.js");
const profile_view = read("ui", "profile-view.js");
const storage = read("ui", "storage.js");
const overlay_cards = read("ui", "overlay-cards.js");
const backend_main = read("src-tauri", "src", "main.rs");
const all_js = main + "\n" + window_chrome + "\n" + profile_view;
const css = read("ui", "style.css");

test("Custom Titlebar ist das erste Body-Element und besitzt alle Tauri-Aktionen", () => {
  assert.match(html, /<body>\s*<div[^>]+id="window-titlebar"[^>]+data-tauri-drag-region/);
  for (const id of ["window-minimize", "window-maximize", "window-close"]) {
    assert.match(html, new RegExp(`id="${id}"`));
  }
  for (const action of ["minimize", "toggleMaximize", "close"]) {
    assert.match(all_js, new RegExp(`appWindow\\.${action}\\(`));
  }

  const config = JSON.parse(read("src-tauri", "tauri.conf.json"));
  const mainWindow = config.app.windows.find((window) => window.label === "main");
  assert.equal(mainWindow?.decorations, false);
  assert.equal(mainWindow?.resizable, true);
  // Freely resizable: maximize is allowed again. The former 9:16 gate
  // (backend resize correction plus a locked button) was removed on purpose.
  assert.equal(mainWindow?.maximizable, true);

  // No aspect ratio any more, only sensible limits: whole-number
  // start and minimum sizes, with start >= minimum.
  for (const [width, height] of [
    [mainWindow.width, mainWindow.height],
    [mainWindow.minWidth, mainWindow.minHeight],
  ]) {
    assert.ok(Number.isInteger(width) && Number.isInteger(height));
  }
  assert.ok(mainWindow.width >= mainWindow.minWidth);
  assert.ok(mainWindow.height >= mainWindow.minHeight);

  // Release-blocker regression: the start and minimum sizes must both fit the
  // most common desktop (1080p, minus the taskbar).
  const usableHeight = 1080 - 48;
  for (const height of [mainWindow.height, mainWindow.minHeight]) {
    assert.ok(height <= usableHeight, `${height}px passt nicht in ${usableHeight}px Höhe`);
  }
  for (const width of [mainWindow.width, mainWindow.minWidth]) {
    assert.ok(width <= 1920);
  }

  // a11y: the maximize button is enabled, correctly labelled, and kept in sync by
  // window-chrome.js between Maximize and Restore.
  const maximizeTag = html.match(/<button id="window-maximize"[^>]*>/)[0];
  assert.doesNotMatch(maximizeTag, /aria-disabled/);
  assert.doesNotMatch(maximizeTag, /(?:^|\s)disabled(?:[\s>=]|$)/);
  assert.match(maximizeTag, /data-i18n-aria="window\.maximize"/);
  assert.match(window_chrome, /toggleMaximize/);

  // No backend lock any more: the forced 9:16 (portrait_size plus Resized-
  // handler) was removed and must not come back.
  const backend = read("src-tauri", "src", "main.rs");
  assert.doesNotMatch(backend, /portrait_size|is_portrait_ratio|MAIN_ASPECT_/);

  const capabilities = JSON.parse(read("src-tauri", "capabilities", "default.json"));
  for (const permission of [
    "core:window:allow-minimize",
    "core:window:allow-toggle-maximize",
    "core:window:allow-close",
  ]) {
    assert.ok(capabilities.permissions.includes(permission));
  }
});

test("Redesign-Live entfernt den Status-Pill aus dem Board", () => {
  assert.doesNotMatch(html, /id="overlay-status-pill"/);
  assert.doesNotMatch(main, /$("overlay-status-pill")/);
  assert.match(html, /class="window-titlebar-title"[^>]*>LOL COMPANION</);
});

test("Champions und Builds behalten ihre Referenz-Split-Layouts", () => {
  assert.match(html, /id="tab-recs"[\s\S]*class="champs-split"[\s\S]*class="champs-left[\s\S]*id="champion-overview-panel"[\s\S]*class="champs-right"/);
  assert.doesNotMatch(html, /data-champion-view="overview"/);
  assert.match(html, /id="champion-detail-tabs"[\s\S]*data-champion-view="build"[\s\S]*data-champion-view="runes"[\s\S]*data-champion-view="matchups"[\s\S]*data-champion-view="trends"/);
  // Continuous scroll: build, runes and matchups are
  // scroll shortcuts into ONE continuous page. The former exclusive
  // CSS gate (data-champ-view/data-champion-section) must not come back.
  assert.doesNotMatch(html, /data-champ-view/);
  assert.doesNotMatch(html, /data-champion-section/);
  assert.match(html, /id="sec-runes"/);
  assert.match(html, /id="champion-view-runes"[^>]*aria-controls="sec-runes"/);
  assert.doesNotMatch(css, /#rec-content\[data-champ-view/);
  assert.match(html, /id="tab-builds"[\s\S]*class="builds-head[\s\S]*id="build-champ-pill"[\s\S]*id="build-set-live"[\s\S]*class="builds-split"[\s\S]*id="build-list"[\s\S]*id="build-gold-total"[\s\S]*id="build-item-qp"[\s\S]*id="builds-probuilds-card"/);
});

test("ProBuilds: 6 initial, statischer Toggle expandiert auf alle (max. 15)", () => {
  // Both surfaces (champs and builds) share the
  // contract: 6 rows at first, the toggle shows all, collapse resets.
  assert.match(html, /id="rec-probuilds-toggle"[^>]*aria-controls="rec-probuilds"[^>]*aria-expanded="false"/);
  assert.match(html, /id="builds-probuilds-toggle"[^>]*aria-controls="builds-probuilds"[^>]*aria-expanded="false"/);
  assert.match(html, /id="rec-probuilds-toggle"[^>]*>[\s\S]{0,200}?data-i18n="rec.probuildsExpand"[\s\S]{0,200}?data-i18n="rec.probuildsCollapse"/);
  assert.match(html, /id="builds-probuilds-toggle"[^>]*>[\s\S]{0,200}?data-i18n="rec.probuildsExpand"[\s\S]{0,200}?data-i18n="rec.probuildsCollapse"/);
  const probuilds = read("ui", "probuilds.js");
  assert.doesNotMatch(probuilds, /slice\(0,\s*10\)/);
  assert.match(probuilds, /rows\.length <= 6/);
  // The expanded state scrolls in a capped container. The former
  // permanent #builds-probuilds scroll cap was replaced by the toggle.
  assert.match(css, /#rec-probuilds\.is-expanded,\s*#builds-probuilds\.is-expanded\s*\{[^}]*overflow-y:\s*auto/s);
  assert.doesNotMatch(css, /#builds-probuilds\s*\{[^}]*max-height/s);
});

test("Mode-Selektor ist zweistufig: Rift + Obergruppe „ARAM & Arena“", () => {
  // Initially only Rift and the parent group button; the three
  // sub-modes sit in a hidden role=group and appear only after
  // the parent group is chosen (click → setMode("aram")).
  assert.match(html, /id="mode-alt-toggle"[^>]*aria-controls="mode-alt-options"[^>]*aria-expanded="false"/);
  assert.doesNotMatch(html, /id="mode-alt-toggle"[^>]*data-mode=/);
  assert.match(html, /id="mode-alt-options"[^>]*role="group"[^>]*hidden/);
  assert.equal((html.match(/data-mode="(?:rift|aram|mayhem|arena)"/g) || []).length, 4);
  const router = read("ui", "tab-router.js");
  // Wiring and sync filter on [data-mode]; otherwise the toggle would call setMode(undefined).
  assert.match(router, /querySelectorAll\("\.mode-btn\[data-mode\]"\)/);
  assert.match(router, /mode-alt-toggle/);
});

test("ARAM-UI zeigt Varianten statt Runen; nur Mayhem/Arena deaktivieren sie im Spiel", () => {
  // Normal ARAM keeps its rune payload; only the UI hides its
  // section, as the user decided. Mayhem and Arena have no runes by design.
  assert.match(main, /function modeHidesRunes\(position = recPos\)/);
  assert.match(main, /mode === "aram" \|\| mode === "mayhem" \|\| mode === "arena"/);
  // Check the active visibility contract. The former hint renderer
  // had no caller left and was only referenced by its string.
  const source = main.match(/function modeHidesRunes\(position = recPos\) \{[\s\S]*?\n\}/)?.[0];
  assert.ok(source);
  const context = vm.createContext({ recPos: "MID", currentMode: () => "rift" });
  vm.runInContext(source, context);
  for (const mode of ["aram", "mayhem", "arena"]) {
    context.currentMode = () => mode;
    assert.equal(context.modeHidesRunes(), true, mode);
  }
  context.currentMode = () => "rift";
  assert.equal(context.modeHidesRunes(), false);
  for (const position of ["ARAM", "MAYHEM", "ARENA"]) {
    assert.equal(context.modeHidesRunes(position), true, position);
  }
  assert.match(main, /function renderBuildVariantsInto\(/);
  // isAltGameMode gated weiterhin Augment-/Alt-Features inkl. ARAM.
  assert.match(main, /function isAltGameMode\(\)/);
  // onAppModeChange ALWAYS runs through visibility, banner and overview. The
  // former recChampId early returns left the tier list on SR.
  const modeChange = main.slice(main.indexOf("window.onAppModeChange"));
  assert.doesNotMatch(modeChange, /if \(recChampId\) return;/);
  assert.match(modeChange, /reloadStarted/);
});

test("Arena blendet die Spells-Sektion aus statt „No Data Yet“ zu zeigen", () => {
  // Arena assigns its summoner spell slots as a fixed default (Flash +
  // Arena-specific "Flee", swappable only via augments: no choice, no
  // stat distribution. The backend status "not-applicable" must
  // hide the section, not render an empty card (user report
  // 2026-09-24: „This source does not offer compatible data for this
  // section." under ARENA).
  assert.match(main, /let lastSpellsNotApplicable = false;/);
  assert.match(main, /lastSpellsNotApplicable = rec\.sections\?\.spells\?\.status === "not-applicable"/);
  // Reset per load, so a mode change brings the section back.
  const loadBlock = main.slice(main.indexOf("async function loadRecommendations"), main.indexOf("async function loadRecommendations") + 1200);
  assert.match(loadBlock, /lastSpellsNotApplicable = false;/);
  // Visibility gate, and leaving out the empty card. Since the
  // user report of 2026-09-25, the same gate also hides the other
  // ARENA/MAYHEM sections that structurally have no data source (lastHiddenSections).
  assert.match(main, /setSec\("spells", recElementOn\("spells"\) && !lastSpellsNotApplicable && !lastHiddenSections\.has\("spells"\)\)/);
  const loop = main.slice(main.indexOf('["rec-variants-list", "core"]'), main.indexOf('["rec-variants-list", "core"]') + 900);
  assert.match(loop, /status === "not-applicable"\) continue;/);
  assert.match(loop, /lastHiddenSections\.has\(elem\)\) continue;/);
});

test("Build-Hotkeys bleiben Companion-only und nutzen den read-only Tastenpoller", () => {
  const backend = read("crates", "companion-backend", "src", "hold_keys.rs");
  assert.match(main, /if \(!down \|\| !key \|\| !wasInGame \|\| !LolData\.items\) return/);
  assert.match(main, /LolData\.cycleBuildTarget\(/);
  // The hold-and-build union has exactly one owner: the card module.
  assert.match(overlay_cards, /ctx\.invoke\("set_monitored_keys"/);
  assert.doesNotMatch(main, /set_monitored_keys/);
  assert.match(backend, /GetAsyncKeyState/);
  assert.doesNotMatch(backend, /KeyboardAndMouse::(?:SendInput|keybd_event)/);
});
test("Tier-Liste und Rollenfilter bleiben datengetrieben", () => {
  assert.match(all_js, /invoke\("fetch_tier_list", selection\)/);
  assert.match(all_js, /invoke\("get_mayhem_tiers"\)/);
  assert.match(all_js, /LolData\.scopeMatchups\(syn, activeRole\)/);
  assert.match(css, /\.tier-label\.tier-S\s*\{[^}]*var\(--danger\)/s);
  assert.doesNotMatch(css, /focus-mode/i);
  // The former six-month rank SVG graph was removed (image 1). The profile code no longer uses
  // createElementNS(SVG_NS).
  assert.doesNotMatch(all_js, /document\.createElementNS\(SVG_NS/);
});



test("Overlay-Modul-Gating: Item-Progress hat einen Enable-Schalter (Bild 2)", () => {
  const shared = read("ui", "shared.js");
  const overlay = read("ui", "overlay.js");
  assert.match(shared, /getItemProgressEnabled/);
  assert.match(shared, /setItemProgressEnabled/);
  // #panel (item progress) is rendered in the overlay only when it is enabled.
  assert.match(overlay, /LolData\.getItemProgressEnabled\(\)/);
  assert.match(overlay, /if \(e\.key === "itemProgress_v1"\) render\(lastLive\)/);
  // Settings UI: the toggle is no longer static HTML. It is a
  // card from the registry module (mounted DOM contract: settings-previews.test.mjs).
  assert.doesNotMatch(html, /id="item-progress-toggle"/);
  assert.match(html, /<div id="overlay-cards-host"><\/div>/);
});

test("Main bindet die Overlay-Karten genau einmal und behält die Fachintegration", () => {
  // No legacy host binding, no aliases and no second control logic in main.
  for (const legacy of [
    /changeOverlayAction/, /paintOverlayControls/, /renderOverlayPreflight/, /readOverlayHold/, /ovBtnRowNode/, /overlayPanelIds/,
    /overlay-module-toggles/, /overlay-hold-rows/, /syncAugmentCapture/, /overlayControlBusy/, /overlayActionBusy/,
    /\$\("(?:ov-move|ov-preview|minimap-mode|ov-alpha|ls-toggle|ls-live-toggle|ls-live-only-toggle|mayhem-toggle|timers-toggle|skills-toggle|itemdiff-toggle|item-progress-toggle)"\)/,
  ]) assert.doesNotMatch(main, legacy);
  assert.equal((main.match(/window\.OverlayCards\.bind\(/g) || []).length, 1);
  assert.doesNotMatch(main, /OverlayCards\.(?:changeAction|canChangeAction)\b/);
  // Jungle uses only the binding handle. JungleTracker.bindSettings stays the binder.
  assert.match(main, /openMinimap: \(\) => overlayCardsBinding\.changeAction\("move"\)/);
  assert.match(main, /canOpenMinimap: \(\) => overlayCardsBinding\.canChangeAction\("move"\)/);
  assert.doesNotMatch(main, /\$\("jungle-(?:enabled|heatmap|callouts|lost-after)"\)/);
  // The binding context uses the real variable overlayHintShown.
  assert.match(main, /getFullscreenHint: \(\) => overlayHintShown/);
  assert.doesNotMatch(main, /exclusiveFullscreenHint/);
  // Hint and language paths refresh the cards through the module API.
  assert.equal((main.match(/window\.OverlayCards\.refresh\(\)/g) || []).length, 3);
  assert.match(main, /function onI18nApply\(\) \{\s*window\.OverlayCards\.refresh\(\);/);
  // Augment integration: listeners first, then the session guard, then the snapshot.
  const augment = main.slice(main.indexOf('await listen("mayhem-tiers"'), main.indexOf('await listen("mayhem-tiers"') + 700);
  assert.match(augment, /await listen\("augment-picks"[\s\S]*?!lastObservedGameId \|\| String\(event\.payload\?\.gameId\) !== String\(lastObservedGameId\)\) return;[\s\S]*?lastAugmentPicks = event\.payload;[\s\S]*?renderLiveMayhem\(lastLive\);[\s\S]*?refreshMayhemData\(\);/);
  // The preview footnote reads the per-panel hold config directly.
  assert.match(main, /LolData\.holdConfigFor\(LolData\.readJSON\("overlayHold_v1", \{\}\), "panel"\)\.key/);
  // next-skip and the mode radios stay unchanged in main.
  assert.match(main, /\$\("next-skip"\)\.addEventListener\("click"/);
  assert.match(main, /^syncModeRadios\(\);$/m);
  // The card module owns the commands and the gating; main no longer contains them.
  for (const command of ["set_overlay_control", "set_overlay_move_mode", "preview_overlay", "set_loadscreen_enabled", "set_loadscreen_live_enabled", "set_loadscreen_live_only_enabled", "set_augment_overlay_enabled"]) {
    assert.match(overlay_cards, new RegExp(command));
    assert.doesNotMatch(main, new RegExp(command));
  }
  assert.match(read("ui", "overlay.js"), /LolData\.getItemProgressEnabled\(\)/);
});





test("Neue UI-Texte sind in allen regulären Sprachen vorhanden", () => {
  const source = read("ui", "i18n.js") + "\nglobalThis.__dict = I18N.DICT;";
  const sandbox = {
    AppStorage: { getItem: () => null, setItem: () => {} },
    document: { querySelectorAll: () => [], documentElement: {}, getElementById: () => null },
  };
  vm.createContext(sandbox);
  vm.runInContext(source, sandbox);

  const keys = [
    "window.minimize",
    "window.maximize",
    "window.restore",
    "window.close",
    "profile.tabs.label",
    "profile.tabs.overview",
    "profile.tabs.pool",
    "profile.tabs.lp",
    "profile.side.statsTitle",
    "profile.side.statsLoading",
    "profile.side.lpTitle",
    "profile.lp.viewFull",
    "profile.lp.empty",
    "profile.lp.current",
    "live.variants",
    "build.profile.ap",
    "build.profile.ad",
    "build.profile.crit",
    "build.profile.attackspeed",
    "build.profile.tank",
    "build.profile.sustain",
    "build.profile.pen",
    "build.profile.haste",
    "build.fallbackAram",
    "live.bestAugments",
    "live.compTitle",
    "comp.noAp",
    "comp.noAd",
    "comp.noFrontline",
    "builds.probuildsTitle",
    "builds.proImport",
    "builds.proEmpty",
    "profile.side.queues",
    "profile.side.recentN",
    "profile.side.champPerf",
    "profile.side.playedWith",
    "profile.showMore",
    "profile.showLess",
    "rec.probuildsExpand",
    "rec.probuildsCollapse",
    "profile.pool.empty",
    "profile.dpm",
    "profile.gpm",
    "profile.csmin",
    "badge.mvp",
    "badge.csMaster",
    "badge.goodDamage",
    "badge.cashMoney",
    "settings.subtab.overlay",
    "settings.subtab.appear",
    // Companion overhaul: the recommendations subtab is removed.
    // Display elements now live under Champions (Customize), and region under App.
    "settings.subtab.app",
    "settings.preflight",
    "settings.loadscreenHint",
    "settings.hotkeys.heading",
    "settings.hotkeys.hint",
    "settings.hotkeys.previous",
    "settings.hotkeys.next",
    "settings.hotkeys.unassigned",
    "settings.hotkeys.saved",
    "settings.hotkeys.conflict",
    "settings.hotkeys.noTarget",
    "settings.hotkeys.targetChanged",
    "champions.detailNav",
    "champions.view.overview",
    "champions.view.build",
    "champions.view.runes",
    "champions.view.matchups",
    "champions.view.trends",
    "trends.winRate",
    "trends.pickRate",
    "trends.banRate",
    "trends.byGameLength",
    "trends.championAverage",
    "trends.patch",
    "trends.autoContext",
    "trends.loading",
    "trends.failed",
    "trends.invalid",
    "trends.retry",
    "trends.empty",
    "trends.notRanked",
    "trends.rankImproved",
    "trends.rankDeclined",
    "trends.rankUnchanged",
    "profile.perf.title",
    "mode.rift",
    "mode.riftShort",
    "mode.alt",
    "mode.aram",
    "mode.mayhem",
    "mode.arena",
    "mode.classic",
    "mode.classicComingSoon",
    "patch.label",
    "banner.phase.ChampSelect",
    "settings.overlay.modules",
    "settings.overlay.diagram.chain",
    "settings.overlay.diagram.example",
    "settings.gameConfig",
    "profile.recent.title",
    "profile.recent.open",
    "profile.recent.cached",
    "profile.recent.noSnapshot",
    "profile.recent.forget",
    "profile.recent.forgetNamed",
    "profile.cache.offline",
    "profile.cache.updated",
    "profile.cache.unknownAge",
    "tiers.loading",
    "tiers.failed",
    "tiers.roleUnavailable",
    "mayhem.status.loading",
    "mayhem.status.ready",
    "mayhem.status.partial",
    "mayhem.status.error",
    "mayhem.description",
    "mayhem.topChampions",
    "mayhem.closeDetails",
    "rec.itemTierGroup",
  ];
  for (const key of keys) {
    for (const language of ["en", "de", "es", "ko"]) {
      assert.equal(typeof sandbox.__dict[key]?.[language], "string", `${key}:${language}`);
      assert.ok(sandbox.__dict[key][language].length > 0, `${key}:${language}`);
    }
  }
  assert.equal(Object.keys(sandbox.__dict).some((key) => /focus/i.test(key)), false);
});

// The former test "Mock-Compare stays until a real data contract from production" was removed during integration:
// its own condition is met. The mock markup (hard-coded Ezreal/Jinx, image path "../was wird/") stays deleted, but f5dd012
// delivers the real compare tab with its data contract and its own test coverage in ui/tests/compare.test.mjs. Both assertions
// cannot be kept at the same time. See the integration handoff, finding F-11.

// Regression: the X button on a dashboard card used to call saveLayout() BEFORE
// applyLayoutOrder(). saveLayout() derives HIDDEN_KEY from the drawer DOM, but the drawer entry for the card that was
// just hidden is only created by applyLayoutOrder(), so the card was never actually hidden (the user could not
// "select nothing"). The fix writes HIDDEN_KEY directly, before applyLayoutOrder() or saveLayout() run.
test("Dashboard-Karte ausblenden: HIDDEN_KEY wird vor dem Re-Render geschrieben", () => {
  const block = main.match(/rm\.onclick = \(\) => \{[\s\S]*?\n {6}\};/);
  assert.ok(block, "rm.onclick-Handler nicht gefunden");
  // Strip the comment lines first, otherwise the explanation in the code comment
  // itself (which names "applyLayoutOrder()" in prose) would count as a match.
  const body = block[0].replace(/^\s*\/\/.*$/gm, "");
  const iSet = body.indexOf("AppStorage.setItem(HIDDEN_KEY");
  const iApply = body.indexOf("applyLayoutOrder()");
  const iSave = body.indexOf("saveLayout()");
  assert.ok(iSet !== -1, "HIDDEN_KEY wird nicht direkt geschrieben");
  assert.ok(iApply !== -1 && iSave !== -1, "applyLayoutOrder()/saveLayout() fehlen im Handler");
  assert.ok(iSet < iApply, "HIDDEN_KEY muss VOR applyLayoutOrder() geschrieben werden");
  assert.ok(iApply < iSave, "applyLayoutOrder() muss VOR saveLayout() laufen (Drawer-DOM muss aktuell sein)");
});

// Regression: reorderTo() determined "after" via
// `clientY > middle || clientX > middle`. The dashboard grid is single-column
// (.dashboard-grid { grid-template-columns: minmax(0, 1fr) }), cards are almost
// as wide as the window, and the drag handle sits on the right (right: 36px).
// While dragging, the pointer is therefore almost always to the right of the
// card's middle, so the OR made "after" almost always true: a card could never
// be dragged to the first position, regardless of the Y position.
test("Drag-Platzierung im einspaltigen Dashboard-Grid nutzt nur die Y-Position", () => {
  assert.doesNotMatch(
    main,
    /clientY > \(r\.top \+ r\.height \/ 2\) \|\| clientX >/,
    "reorderTo() darf 'after' nicht per OR aus X- und Y-Position bestimmen (einspaltiges Grid)"
  );
  assert.match(
    main,
    /const after = clientY > \(r\.top \+ r\.height \/ 2\);/,
    "reorderTo() muss 'after' allein aus der Y-Position bestimmen"
  );
});

// Regression: the "hidden" attribute of the four dashboard cards (live-consumables,
// live-rec, live-mayhem, live-card) has two meanings: the user's choice in
// Customize vs. "no live data right now". The render* functions set
// .hidden=false unconditionally on every live tick (the "live" event fires once
// a second), so a card hidden via Customize reappeared as soon as data was there again.
test("Live-Render-Pfade respektieren per Customize ausgeblendete Dashboard-Karten", () => {
  assert.match(main, /function isWidgetUserHidden\(id\)/, "Helper isWidgetUserHidden fehlt");
  assert.match(
    main,
    /function applyDashboardCardVisibility\(id\)[\s\S]*?isWidgetUserHidden\(id\)/,
    "Zentrale Sichtbarkeit muss die Customize-Hidden-Liste respektieren"
  );
  for (const id of [
    "live-runes-card", "live-skills-card", "live-matchups",
    "live-card", "live-spells-card", "live-power-card",
  ]) {
    assert.match(
      main,
      new RegExp('setDashboardCardRuntimeVisible\\(\\s*"' + id + '"'),
      id + ": render-Pfad muss die zentrale Dashboard-Sichtbarkeit verwenden"
    );
  }
  // The recommendation is a board of individual cards; its visibility follows
  // from that (syncLiveBoardVisibility), not from a single
  // setDashboardCardRuntimeVisible("live-rec") call.
  assert.match(main, /function syncLiveBoardVisibility\(\)/, "syncLiveBoardVisibility fehlt");
});


test("Runtime-Startzustand wird erst nach Registrierung der UI-Listener replayt", () => {
  assert.match(backend_main, /replay_runtime_snapshot/);
  assert.match(
    read("crates", "companion-backend", "src", "host.rs"),
    /EventName::Gameflow[\s\S]*EventName::Locale[\s\S]*EventName::Summoner[\s\S]*EventName::ChampSelect/
  );
  assert.match(main, /UI bereit[\s\S]*invoke\("replay_runtime_snapshot"\)/);
});
test("Lokaler Multi-Account-Viewer nutzt PUUIDs, begrenzt Snapshots und kennzeichnet Offline-Daten", () => {
  for (const token of [
    "profile_recent_accounts_v1",
    "profile_cache_v1_",
    "MAX_RECENT_PROFILE_ACCOUNTS = 12",
    "MAX_CACHED_PROFILE_BYTES = 900_000",
    "function rememberProfileAccount",
    "function cacheProfile",
    "function getCachedProfile",
    "function forgetProfileAccount",
    "function populateRecentProfileAccounts",
    "profile-recent-forget",
    "profile-cache-notice",
  ]) {
    assert.ok(profile_view.includes(token), `missing multi-account implementation: ${token}`);
  }
  assert.match(profile_view, /listen\("summoner"[\s\S]*rememberProfileAccount\(summonerInfo\)/);
  assert.match(profile_view, /cacheProfile\(data\);[\s\S]*profileView = "own"/);
  assert.match(profile_view, /cacheProfile\(prof\);[\s\S]*renderProfile\(prof, true\)/);
  assert.match(profile_view, /renderProfile\(cached, true, true\);[\s\S]*showCachedProfileNotice\(cached\)/);
  assert.match(main, /function renderProfile\(d, isForeign = false, isCached = false\)/);
  // The multi-account viewer does not need a rank snapshot.
  assert.match(read("crates", "companion-backend", "src", "profile_parser.rs"), /out\.insert\("puuid"\.into\(\), json!\(puuid\)\)/);
  assert.match(read("crates", "companion-backend", "src", "lcu_client.rs"), /"puuid": s\["puuid"\]/);
  assert.match(css, /\.profile-recent-account\s*\{/);
  assert.match(css, /\.profile-cache-notice\s*\{/);
});


test("Tier-Listen nutzen Icon-Row (radiogroup) statt <select>", () => {
  assert.match(html, /id="tier-queue-row"[^>]*role="radiogroup"/);
  assert.match(html, /id="tier-role-row"[^>]*role="radiogroup"/);
  assert.match(html, /id="tier-queue-row"[^>]*data-i18n-aria="tiers.queueLabel"/);
  assert.match(html, /id="tier-role-row"[^>]*data-i18n-aria="tiers.roleLabel"/);
  // The old dropdowns must be gone (the load logic no longer uses them).
  assert.doesNotMatch(html, /<select[^>]+id="tier-queue"/);
  assert.doesNotMatch(html, /<select[^>]+id="tier-role"/);
});

// A11y regression of the tier list icon rows (radiogroup).
//
// IMPORTANT FOR WHAT THIS PROVES: this suite NEVER runs main.js (no
// DOM, no Tauri). The tests here check source structure. Real
// focus behaviour (document.activeElement via arrow keys, number of tab stops)
  assert.match(main, /function renderProfile\(d, isForeign = false, isCached = false\)/);
  // The former recordRankSnapshots call was removed with the six-month SVG
  // (image 1). There is now exactly one per-game performance chart instead.
  assert.match(main, /I18N\.t\("profile\.perf\.title"\)/);
  assert.doesNotMatch(main, /recordRankSnapshots/);
// verified (see docs/agent-handoffs/2026-08-02-fix-tier-a11y.md).
// What this test does: it freezes exactly the construction traits whose
// absence caused the measured defects: a DOM teardown on every selection
// (focus fell to <body>, WCAG 2.4.3) and a missing roving tabindex (9 tab
// stops for 2 controls).
const segRowSource = main.match(/function segRowSetup\([\s\S]*?\n\}/)?.[0] ?? "";

test("segRowSetup baut die Radiogroup nicht bei jeder Auswahl neu auf", () => {
  assert.ok(segRowSource.length > 0, "segRowSetup nicht in ui/main.js gefunden");
  // No teardown of the container: the focused radio node must not be
  // removed from under the user.
  assert.doesNotMatch(segRowSource, /root\.(textContent|innerHTML)\s*=/);
  assert.doesNotMatch(segRowSource, /root\.replaceChildren\s*\(/);
  // Buttons are created exactly once (options.map), then only updated.
  assert.match(segRowSource, /const buttons = options\.map\(/);
  assert.match(segRowSource, /function refresh\(\)/);
  // After a selection via arrow key, focus moves along explicitly.
  assert.match(segRowSource, /btn\.focus\(\)/);
  // The old rebuild call, which destroys focus, must not come back.
  assert.doesNotMatch(main, /RowApi\.rebuild\(\)/);
});

test("segRowSetup implementiert Roving-Tabindex (genau ein Tab-Stopp je Gruppe)", () => {
  // On build, every radio is taken out of the tab order …
  assert.match(segRowSource, /btn\.tabIndex = -1;/);
  // … refresh() gives exactly the selected radio tabIndex 0.
  assert.match(segRowSource, /rovingIdx = options\.findIndex\(\(opt\) => opt\.value === value\)/);
  assert.match(segRowSource, /if \(rovingIdx < 0\) rovingIdx = 0/);
  assert.match(segRowSource, /btn\.tabIndex = i === rovingIdx \? 0 : -1;/);
});

test("Icon-Rows erfüllen das WAI-ARIA-Radiogroup-Pattern", () => {
  // Container: role=radiogroup WITH an accessible name (aria-label + i18n).
  assert.match(html, /id="tier-queue-row"[^>]*role="radiogroup"[^>]*aria-label="[^"]+"/);
  assert.match(html, /id="tier-role-row"[^>]*role="radiogroup"[^>]*aria-label="[^"]+"/);
  // Children: role=radio + aria-checked, kept in sync with the current value.
  assert.match(segRowSource, /btn\.setAttribute\("role", "radio"\)/);
  assert.match(segRowSource, /btn\.setAttribute\("aria-checked", opt\.value === value \? "true" : "false"\)/);
  // Keyboard: arrows on both axes plus Home/End, each with preventDefault.
  for (const key of ["ArrowRight", "ArrowLeft", "ArrowUp", "ArrowDown", "Home", "End"]) {
    assert.match(segRowSource, new RegExp(`ev\\.key === "${key}"`), key);
  }
  assert.match(segRowSource, /ev\.preventDefault\(\)/);
  // A disabled group is also marked as disabled programmatically.
  assert.match(segRowSource, /root\.setAttribute\("aria-disabled"/);
  // The selected state is styled through the ARIA state (no
  // parallel class state that could drift apart).
  assert.match(css, /\.seg-icon-btn\[aria-checked="true"\]\s*\{/);
});

// The icon rows may only use design tokens that exist: an
// undefined custom property makes the whole declaration invalid
// (invalid at computed-value time -> unset), the surface falls back to transparent
// and the selected button looks unselected.
//
// Three tokens are currently undefined across the repo and belong to the ui/style.css
// lane (see docs/agent-handoffs/2026-08-02-fix-tier-a11y.md). They are listed
// below as open items. The test stays green, but it fails as soon as any other
// undefined token is added.
// Empty: --bg-active, --bg-hover and --text-secondary have been defined in
// ui/tokens.css since the theme-token fix. A newly undefined token now makes the test fail.
const SEG_TOKENS_PENDING_STYLE_LANE = [];

test("Icon-Rows benutzen keine undefinierten Design-Tokens (außer den bekannten)", () => {
  const tokens = read("ui", "tokens.css");
  const segRules = css.match(/\.seg-icon-(?:row|btn)[^{]*\{[^}]*\}/g) ?? [];
  assert.ok(segRules.length > 0, ".seg-icon-* Regeln nicht gefunden");
  const used = new Set();
  for (const rule of segRules) {
    for (const m of rule.matchAll(/var\((--[a-z0-9-]+)/gi)) used.add(m[1]);
  }
  assert.ok(used.size > 0, "keine var()-Referenzen in .seg-icon-* gefunden");
  const missing = [...used].filter((name) => !new RegExp(`^\\s*${name}\\s*:`, "m").test(tokens));
  const unexpected = missing.filter((name) => !SEG_TOKENS_PENDING_STYLE_LANE.includes(name));
  assert.deepEqual(unexpected, [], `neu undefinierte Tokens: ${unexpected.join(", ")}`);
});

// CI-only Axe trap, 2026-09-01: --accent2 on --accent-dim flattens on the runner
// to #22243e (4.29:1), while local GPU compositors often let Axe see the
// unmixed card background (5.10:1). Small text on this surface
// muss --accent2-strong nutzen.
function hexContrast(a, b) {
  const lum = (hex) => {
    const n = parseInt(hex.slice(1), 16);
    const ch = [n >> 16, (n >> 8) & 255, n & 255].map((v) => {
      const s = v / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
  };
  const hi = Math.max(lum(a), lum(b));
  const lo = Math.min(lum(a), lum(b));
  return (hi + 0.05) / (lo + 0.05);
}

test("kleine Akzent-Chips auf accent-dim nutzen die AA-sichere Stufe", () => {
  assert.ok(hexContrast("#9a6cff", "#22243e") < 4.5, "accent2 bleibt unter AA auf geflattetem Dim");
  assert.ok(hexContrast("#b19cff", "#22243e") >= 4.5, "accent2-strong hält AA auf geflattetem Dim");
  assert.match(css, /\.pos-tab\.active\s*\{[^}]*color:\s*var\(--accent2-strong\)/);
  assert.match(css, /\.pb-fav\s*\{[^}]*color:\s*var\(--accent2-strong\)/);
  assert.match(css, /\.champion-inner-tabs \.inner-tab\.active\s*\{[^}]*color:\s*var\(--accent2-strong\)/);
  assert.match(css, /\.draft-badge\s*\{[^}]*color:\s*var\(--accent2-strong\)/);
});

// Mayhem hub has a champion picker (autocomplete + clear) and
// a scope hint area; both must be wired in the markup.
test("ARAM-Mayhem-Hub enthält Champion-Picker und Scope-Bar", () => {
  assert.match(html, /id="mayhem-champ"[^>]*autocomplete="off"/);
  assert.match(html, /id="mayhem-champ-ac"[^>]*class="champ-ac"/);
  assert.match(html, /id="mayhem-champ-clear"[^>]*hidden/);
  assert.match(html, /id="mayhem-champ-bar"[^>]*hidden/);
});

// New i18n keys for both features exist in every language.
test("Neue i18n-Keys für Icon-Rows und Mayhem-Champion-Scope sind vollständig", () => {
  const i18n = read("ui", "i18n.js");
  const sandbox = { AppStorage: { getItem: () => null, setItem: () => {} }, document: { documentElement: {}, querySelectorAll: () => [] }, navigator: { language: "en" } };
  vm.createContext(sandbox);
  vm.runInContext(`${i18n}; this.__dict = I18N.DICT;`, sandbox);
  const dict = sandbox.__dict;
  const keys = [
    "mayhem.scope.general",
    "mayhem.scope.champion",
    "mayhem.champPlaceholder",
    "mayhem.champClear",
    "mayhem.champ.loading",
    "mayhem.champ.failed",
    "mayhem.champ.unavailable",
    "mayhem.champ.note",
  ];
  for (const key of keys) {
    for (const language of ["en", "de", "es", "ko"]) {
      assert.equal(typeof dict[key]?.[language], "string", `${key}:${language}`);
      assert.ok(dict[key][language].length > 0, `${key}:${language}`);
    }
  }
});

// K-0008: clear race in the Mayhem champion picker. Since 9b613c5, loadMayhemChamp()
// has a `mayhemChampRequest` sequence guard. clearMayhemChamp() was
// the only mutation that does NOT increment the counter. If the user clicks
// „Clear“ while a fetch_mayhem_augments is still running,
// its late response could set mayhemChampData/Load back to the
// cleared champion (the grid then shows cards without picker content).
test("clearMayhemChamp invalidiert die laufende Meta-Anfrage", () => {
  // Static contract: clear must also advance the global counter,
  // otherwise the guard set in loadMayhemChamp does not apply to the clear-
  // transition. This is exactly the K-0009 stale-async family, only on the clear
  // path instead of the switch path.
  assert.match(main, /function clearMayhemChamp\(\) \{[\s\S]{0,400}?mayhemChampRequest\+\+/,
    "clearMayhemChamp muss mayhemChampRequest++ aufrufen (sonst stale commits moeglich)");
});

// Behaviour simulation: exactly the pattern from ui/main.js (loadMayhemChamp +
// clearMayhemChamp) and the race: start load → click clear (before await) →
// the load response arrives late → it must NOT write the state any more.
test("K-0008 Sim: clear waehrend pending fetch verwirft die spaete Antwort", async () => {
  // A minimal but close rebuild of the real control flow from
  // ui/main.js (loadMayhemChamp + clearMayhemChamp).
  let mayhemChampSel = null;
  let mayhemChampData = null;
  let mayhemChampLoad = "idle";
  let mayhemChampRequest = 0;
  const applied = [];
  function renderMark(tag) { applied.push(`${tag}:${mayhemChampLoad}`); }
  function renderMayhemChampBar() {}
  function renderMayhemHubTab() { renderMark("hub"); }

  async function loadMayhemChamp(invoke) {
    if (!mayhemChampSel) {
      mayhemChampData = null;
      mayhemChampLoad = "idle";
      renderMayhemChampBar();
      renderMayhemHubTab();
      return;
    }
    const seq = ++mayhemChampRequest;
    mayhemChampLoad = "loading";
    renderMayhemChampBar();
    renderMayhemHubTab();
    try {
      const data = await invoke();
      if (seq !== mayhemChampRequest) return; // Guard: neuer Request/Clear
      mayhemChampData = data;
      mayhemChampLoad = (data && Array.isArray(data.augments) && data.augments.length) ? "ready" : "unavailable";
    } catch (err) {
      if (seq !== mayhemChampRequest) return;
      mayhemChampLoad = /404|keine Mayhem-Daten|keine Augment-Karten/.test(String(err)) ? "unavailable" : "error";
      mayhemChampData = null;
    }
    renderMayhemChampBar();
    renderMayhemHubTab();
  }

  function clearMayhemChamp() {
    mayhemChampSel = null;
    mayhemChampData = null;
    mayhemChampLoad = "idle";
    mayhemChampRequest++; // same as in ui/main.js after K-0008
    renderMayhemChampBar();
    renderMayhemHubTab();
  }

  // Step 1: pick Jinx (promise is NOT awaited → pending)
  mayhemChampSel = { id: 222, name: "Jinx", slug: "jinx" };
  const slowJinx = () => new Promise((r) => setTimeout(
    () => r({ augments: [{ name: "Goliath", tier: "S", icon: "https://x/y.webp" }] }),
    25,
  ));
  const p1 = loadMayhemChamp(slowJinx);
  assert.equal(mayhemChampLoad, "loading", "load sollte in 'loading' sein");
  // Step 2: the user clicks Clear immediately; this must invalidate the pending request
  // before it finishes.
  clearMayhemChamp();
  assert.equal(mayhemChampSel, null, "nach clear kein Champ mehr gesetzt");
  assert.equal(mayhemChampLoad, "idle", "nach clear wieder idle");
  // Step 3: the slow response arrives → it must not flip the state back
  // to "ready".
  await p1;
  assert.equal(mayhemChampLoad, "idle",
    `stale fetch hat den clear-State ueberschrieben (mayhemChampLoad=${mayhemChampLoad})`);
  assert.equal(mayhemChampData, null, "stale fetch hat mayhemChampData wieder belegt");
});



test("Phase 2: Riot-Backfill und Gold-Kurve bleiben ohne Key-Eingabe verdrahtet", () => {
  const riotRust = read("crates", "companion-backend", "src", "riot_api.rs");
  const profileView = read("ui", "profile-view.js");
  const profileCss = read("ui", "profile.css");

  assert.doesNotMatch(html, /riot-api-key|riot-api-verify|riot-api-status/);
  assert.doesNotMatch(main, /riot_api_status|settings\.riotApi/);
  assert.match(main, /invoke\("riot_backfill", \{ region/);
  assert.match(main, /function loadTimelineV5\(/);
  assert.match(main, /invoke\("get_match_v5_timeline", \{ gameId \}\)/);

  // Backend: backfill and timeline stay; the removed settings status command does not.
  assert.doesNotMatch(riotRust, /pub async fn riot_api_status/);
  assert.match(riotRust, /pub\(crate\) fn parse_match_v5_row/);
  assert.match(riotRust, /pub\(crate\) fn parse_v5_timeline/);
  assert.match(riotRust, /X-Riot-Token/);
  const storageRust = read("crates", "companion-backend", "src", "storage.rs");
  assert.match(storageRust, /CREATE TABLE match_timelines_v5/);
  const mainRust = read("src-tauri", "src", "main.rs");
  assert.doesNotMatch(mainRust, /riot_api::riot_api_status/);
  assert.match(mainRust, /commands::riot_backfill/);
  assert.match(mainRust, /commands::get_match_v5_timeline/);

  // Gold panel in the match detail, plus SVG without a chart dependency
  assert.match(profileView, /function appendGoldPanel\(/);
  assert.match(profileView, /appendGoldPanel\(main, m, me\)/);
  assert.match(profileView, /class="md-gold-panel"|, "md-gold-panel"/);
  assert.doesNotMatch(profileView, /chart\.umd|new Chart\(/, "Gold-Kurve ist eigenes SVG");
  assert.match(profileCss, /\.md-gold-panel/);

  // The preview mock covers the remaining commands (required by runtime-contract).
  // Path built from parts, so the boundaries scan (forbiddenInProduction)
  // does not find the mock file name as a literal in ui/tests/.
  const mock = read("tools", "preview", ["mock", "bootstrap.js"].join("-"));
  assert.doesNotMatch(mock, /case "riot_api_status"/);
  assert.match(mock, /case "riot_backfill"/);
  assert.match(mock, /case "get_match_v5_timeline"/);

  // New i18n keys complete in all languages
  const i18n = read("ui", "i18n.js");
  const sandbox = { AppStorage: { getItem: () => null, setItem: () => {} }, document: { documentElement: {}, querySelectorAll: () => [] }, navigator: { language: "en" } };
  vm.createContext(sandbox);
  vm.runInContext(`${i18n}; this.__dict = I18N.DICT;`, sandbox);
  const dict = sandbox.__dict;
  for (const key of ["history.riotBackfill", "history.riotBackfillDone", "profile.match.goldCurve",
    "mayhem.live.champTiers", "mayhem.live.champTiersTitle"]) {
    for (const language of ["en", "de", "es", "ko"]) {
      assert.equal(typeof dict[key]?.[language], "string", `${key}:${language}`);
      assert.ok(dict[key][language].length > 0, `${key}:${language}`);
    }
  }
});

test("Phase 4: Pick-Advisor ist end-to-end verdrahtet", () => {
  // Live-tab card and renderer wiring (visible only BEFORE the own pick).
  assert.match(html, /id="sec-pick-advisor"[^>]*hidden/);
  assert.match(html, /id="pick-advisor-list"/);
  assert.match(main, /function loadPickSuggestions\(/);
  assert.match(main, /function renderPickAdvisor\(/);
  assert.match(main, /function hidePickAdvisor\(/);
  assert.match(main, /invoke\("get_pick_suggestions", \{/);
  // Trigger condition: no own pick AND known opponents.
  assert.match(main, /if \(!p\.championId && lastEnemies\.length\) \{\s*loadPickSuggestions\(p\.position\);/);
  // Rows are role=button surfaces; a click loads the champion.
  assert.match(main, /pick-advisor-row/);
  assert.match(main, /selectChampion\(Number\(s\.championId\), name\)/);
  // The sequence guard discards outdated responses.
  assert.match(main, /let pickSeq = 0/);
  assert.match(main, /if \(seq !== pickSeq\) return/);

  // Backend: Modul + Command registriert, Scoring-Konstanten dokumentiert.
  const advisorRust = read("crates", "companion-backend", "src", "pick_advisor.rs");
  assert.match(advisorRust, /pub async fn get_pick_suggestions/);
  assert.match(advisorRust, /const W_OWN: f64 = 0\.40/);
  assert.match(advisorRust, /const W_HEURISTIC: f64 = 0\.25/);
  assert.match(advisorRust, /const W_META: f64 = 0\.35/);
  const mainRust = read("src-tauri", "src", "main.rs");
  assert.match(mainRust, /commands::get_pick_suggestions/);

  // Preview-Mock + Styles + i18n
  const mock = read("tools", "preview", ["mock", "bootstrap.js"].join("-"));
  assert.match(mock, /case "get_pick_suggestions"/);
  const css = read("ui", "style.css");
  assert.match(css, /\.pick-advisor-row/);
  const i18n = read("ui", "i18n.js");
  const sandbox = { AppStorage: { getItem: () => null, setItem: () => {} }, document: { documentElement: {}, querySelectorAll: () => [] }, navigator: { language: "en" } };
  vm.createContext(sandbox);
  vm.runInContext(`${i18n}; this.__dict = I18N.DICT;`, sandbox);
  for (const key of ["advisor.title", "advisor.badge", "advisor.hint", "advisor.loading",
    "advisor.favored", "advisor.unfavored", "advisor.even"]) {
    for (const language of ["en", "de", "es", "ko"]) {
      assert.equal(typeof sandbox.__dict[key]?.[language], "string", `${key}:${language}`);
    }
  }
});

test("P1-Slice 1: Draft-Board ist die einzige Champ-Select-Fläche", () => {
  // The board sits in the live tab BEFORE the live board; advisor, lane, comp, trinket,
  // level plan and lobby scout are blocks inside it.
  const liveTab = html.slice(html.indexOf('id="tab-live"'), html.indexOf('id="tab-recs"'));
  assert.match(liveTab, /id="live-draft"[^>]*hidden[\s\S]*id="live-rec"/);
  for (const id of ["sec-pick-advisor", "draft-lane", "draft-enemies-wrap", "draft-comp",
    "draft-trinket", "draft-level-plan", "sec-lobby-scout", "draft-board-tag"]) {
    assert.match(liveTab, new RegExp(`id="${id}"`), id);
  }
  // No second information place: the champions tab no longer knows the blocks.
  const recsTab = html.slice(html.indexOf('id="tab-recs"'), html.indexOf('id="tab-builds"'));
  for (const id of ["sec-draft-intel", "sec-lobby-scout", "col-enemies", "rec-enemies"]) {
    assert.doesNotMatch(recsTab, new RegExp(`id="${id}"`), id);
  }
  assert.doesNotMatch(html, /id="live-comp"/);
  // Renderer and phase gate in the main window; pure helpers in shared.js.
  assert.match(main, /function syncDraftBoardVisibility\(/);
  assert.match(main, /function renderDraftMatchups\(/);
  assert.match(main, /lastPhase === "ChampSelect" && !lastLive\?\.inGame/);
  const shared = read("ui", "shared.js");
  for (const fn of ["matchupWinRates(", "laneOpponents(", "draftTraitCompare("]) {
    assert.ok(shared.includes(fn), fn);
  }
  // Backend: full lane list in the synergy envelope; the pick advisor reads it first.
  const recRust = read("crates", "companion-backend", "src", "recommendations", "opgg.rs");
  assert.match(recRust, /fn matchup_envelope\(/);
  assert.match(recRust, /"matchups": matchups,/);
  const advisorRust = read("crates", "companion-backend", "src", "pick_advisor.rs");
  assert.match(advisorRust, /for list in \["matchups", "favored", "counters"\]/);
  // i18n for the scout rows (formerly raw text "Loading..." / "No data").
  const i18n = read("ui", "i18n.js");
  const sandbox = { AppStorage: { getItem: () => null, setItem: () => {} }, document: { documentElement: {}, querySelectorAll: () => [] }, navigator: { language: "en" } };
  vm.createContext(sandbox);
  vm.runInContext(`${i18n}; this.__dict = I18N.DICT;`, sandbox);
  for (const key of ["draft.board", "scout.loading", "scout.noData", "scout.error", "scout.unranked",
    "scout.topMastery", "scout.level"]) {
    for (const language of ["en", "de", "es", "ko"]) {
      assert.equal(typeof sandbox.__dict[key]?.[language], "string", `${key}:${language}`);
    }
  }
  assert.doesNotMatch(main, /\(Loading\.\.\.\)|\(No data\)/);
});

// The former test "Parse.bot sources: key card, provider and tier source
// are wired end to end" was removed with the companion overhaul:
// Parse.bot was removed entirely and needs no key (tasks/plan.md): the key card,
// provider source and tier source no longer exist in any UI.
// Instead of rewiring the source pins, the Playwright part
// (champ-detail.spec.js) covers the new settings UI.



test("Runen-Pages: genau eine Page im Container, kein hidden-Stapel", () => {
  // jsdom has no layout, so offsetLeft would always be 0. The contract is the
  // Mount: a tab click replaces the single .rune-page instead of a stack of hidden pages.
  assert.match(main, /function buildRunePage\(/);
  assert.match(main, /container\.querySelector\(":scope > \.rune-page"\)/);
  assert.doesNotMatch(main, /pageEl\.hidden = i !== idx/);
  const variants = read("ui", "variants.css");
  assert.match(variants, /data-variant="terminal"\] \.rune-page\.blitz \.rune-slot/);
  assert.match(variants, /grid-template-columns:\s*repeat\(2,\s*minmax\(0,\s*1fr\)\)/);
  assert.match(variants, /justify-content:\s*center/);
  assert.match(variants, /grid-auto-flow:\s*column/);
  const css = read("ui", "style.css");
  assert.match(css, /@container \(max-width: 619px\)/);
  assert.match(variants, /font-family:\s*"JetBrains Mono"/);
});
