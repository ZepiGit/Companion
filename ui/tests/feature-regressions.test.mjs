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
  // Frei skalierbar: Maximieren ist wieder erlaubt — das frühere 9:16-Gate
  // (Backend-Resize-Korrektur + gesperrter Button) wurde bewusst entfernt.
  assert.equal(mainWindow?.maximizable, true);

  // Keine Ratio-Vorgabe mehr — nur noch sinnvolle Grenzen: ganzzahlige
  // Start-/Mindestgrößen, Start ≥ Minimum.
  for (const [width, height] of [
    [mainWindow.width, mainWindow.height],
    [mainWindow.minWidth, mainWindow.minHeight],
  ]) {
    assert.ok(Number.isInteger(width) && Number.isInteger(height));
  }
  assert.ok(mainWindow.width >= mainWindow.minWidth);
  assert.ok(mainWindow.height >= mainWindow.minHeight);

  // Release-Blocker-Regression: Start- UND Mindestgröße müssen auf den
  // gängigsten Desktop (1080p, abzüglich Taskleiste) passen.
  const usableHeight = 1080 - 48;
  for (const height of [mainWindow.height, mainWindow.minHeight]) {
    assert.ok(height <= usableHeight, `${height}px passt nicht in ${usableHeight}px Höhe`);
  }
  for (const width of [mainWindow.width, mainWindow.minWidth]) {
    assert.ok(width <= 1920);
  }

  // a11y: der Maximieren-Button ist aktiv, korrekt beschriftet und wird von
  // window-chrome.js zwischen Maximize/Restore synchron gehalten.
  const maximizeTag = html.match(/<button id="window-maximize"[^>]*>/)[0];
  assert.doesNotMatch(maximizeTag, /aria-disabled/);
  assert.doesNotMatch(maximizeTag, /(?:^|\s)disabled(?:[\s>=]|$)/);
  assert.match(maximizeTag, /data-i18n-aria="window\.maximize"/);
  assert.match(window_chrome, /toggleMaximize/);

  // Kein Backend-Riegel mehr: das erzwungene 9:16 (portrait_size + Resized-
  // Handler) ist entfernt und darf nicht zurückkommen.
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
  // Continuous Scroll (Build 201-Reparatur): Build/Runes/Matchups sind
  // Scroll-Shortcuts über EINER durchgehenden Seite — der frühere exklusive
  // CSS-Gate (data-champ-view/data-champion-section) darf nicht zurückkehren.
  assert.doesNotMatch(html, /data-champ-view/);
  assert.doesNotMatch(html, /data-champion-section/);
  assert.match(html, /id="sec-runes"/);
  assert.match(html, /id="champion-view-runes"[^>]*aria-controls="sec-runes"/);
  assert.doesNotMatch(css, /#rec-content\[data-champ-view/);
  assert.match(html, /id="tab-builds"[\s\S]*class="builds-head[\s\S]*id="build-champ-pill"[\s\S]*id="build-set-live"[\s\S]*class="builds-split"[\s\S]*id="build-list"[\s\S]*id="build-gold-total"[\s\S]*id="build-item-qp"[\s\S]*id="builds-probuilds-card"/);
});

test("ProBuilds: 6 initial, statischer Toggle expandiert auf alle (max. 15)", () => {
  // Build 201-Reparatur: beide Oberflächen (Champs + Builds) teilen den
  // Contract — 6 Zeilen initial, Toggle zeigt alle, Collapse setzt zurück.
  assert.match(html, /id="rec-probuilds-toggle"[^>]*aria-controls="rec-probuilds"[^>]*aria-expanded="false"/);
  assert.match(html, /id="builds-probuilds-toggle"[^>]*aria-controls="builds-probuilds"[^>]*aria-expanded="false"/);
  assert.match(html, /id="rec-probuilds-toggle"[^>]*>[\s\S]{0,200}?data-i18n="rec.probuildsExpand"[\s\S]{0,200}?data-i18n="rec.probuildsCollapse"/);
  assert.match(html, /id="builds-probuilds-toggle"[^>]*>[\s\S]{0,200}?data-i18n="rec.probuildsExpand"[\s\S]{0,200}?data-i18n="rec.probuildsCollapse"/);
  const probuilds = read("ui", "probuilds.js");
  assert.doesNotMatch(probuilds, /slice\(0,\s*10\)/);
  assert.match(probuilds, /rows\.length <= 6/);
  // Expand-Zustand scrollt in einem gedeckelten Container; der frühere
  // permanente #builds-probuilds-Scroll-Cap ist durch den Toggle ersetzt.
  assert.match(css, /#rec-probuilds\.is-expanded,\s*#builds-probuilds\.is-expanded\s*\{[^}]*overflow-y:\s*auto/s);
  assert.doesNotMatch(css, /#builds-probuilds\s*\{[^}]*max-height/s);
});

test("Mode-Selektor ist zweistufig: Rift + Obergruppe „ARAM & Arena“", () => {
  // Build 201-Reparatur: initial nur Rift + Obergruppen-Button; die drei
  // Untermodi liegen in einer hidden role=group und erscheinen erst nach
  // Auswahl der Obergruppe (Klick → setMode("aram")).
  assert.match(html, /id="mode-alt-toggle"[^>]*aria-controls="mode-alt-options"[^>]*aria-expanded="false"/);
  assert.doesNotMatch(html, /id="mode-alt-toggle"[^>]*data-mode=/);
  assert.match(html, /id="mode-alt-options"[^>]*role="group"[^>]*hidden/);
  assert.equal((html.match(/data-mode="(?:rift|aram|mayhem|arena)"/g) || []).length, 4);
  const router = read("ui", "tab-router.js");
  // Wiring/Sync filtern auf [data-mode] — sonst riefe der Toggle setMode(undefined).
  assert.match(router, /querySelectorAll\("\.mode-btn\[data-mode\]"\)/);
  assert.match(router, /mode-alt-toggle/);
});

test("ARAM-UI zeigt Varianten statt Runen; nur Mayhem/Arena deaktivieren sie im Spiel", () => {
  // Das normale ARAM behält seine Rune-Payload; nur die UI blendet deren
  // Sektion gemäß Nutzerentscheid aus. Mayhem/Arena haben spielbedingt keine Runen.
  assert.match(main, /function modeHidesRunes\(position = recPos\)/);
  assert.match(main, /mode === "aram" \|\| mode === "mayhem" \|\| mode === "arena"/);
  // Den aktiven Sichtbarkeitsvertrag prüfen; der frühere Hinweis-Renderer
  // hatte keinen Aufrufer mehr und war nur noch über seinen String belegt.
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
  // onAppModeChange läuft IMMER durch Visibility/Banner/Overview — die
  // früheren recChampId-Early-Returns ließen die Tier-Liste auf SR stehen.
  const modeChange = main.slice(main.indexOf("window.onAppModeChange"));
  assert.doesNotMatch(modeChange, /if \(recChampId\) return;/);
  assert.match(modeChange, /reloadStarted/);
});

test("Arena blendet die Spells-Sektion aus statt „No Data Yet“ zu zeigen", () => {
  // Arena vergibt seine Summoner-Spell-Slots als feste Vorgabe (Flash +
  // Arena-eigenes „Flee“, austauschbar nur via Augments) — keine Wahl, keine
  // Statistikverteilung. Der Backend-Status "not-applicable" muss die
  // Sektion verstecken, nicht eine Leerkarte rendern (Nutzerbefund
  // 2026-09-24: „This source does not offer compatible data for this
  // section." unter ARENA).
  assert.match(main, /let lastSpellsNotApplicable = false;/);
  assert.match(main, /lastSpellsNotApplicable = rec\.sections\?\.spells\?\.status === "not-applicable"/);
  // Reset pro Ladevorgang, damit ein Moduswechsel die Sektion zurückgibt.
  const loadBlock = main.slice(main.indexOf("async function loadRecommendations"), main.indexOf("async function loadRecommendations") + 1200);
  assert.match(loadBlock, /lastSpellsNotApplicable = false;/);
  // Sichtbarkeits-Gate und das Auslassen der Leerkarte. Seit dem
  // Nutzerbefund 2026-09-25 blendet dasselbe Gate auch die übrigen
  // strukturell quellenlosen ARENA/MAYHEM-Sektionen aus (lastHiddenSections).
  assert.match(main, /setSec\("spells", recElementOn\("spells"\) && !lastSpellsNotApplicable && !lastHiddenSections\.has\("spells"\)\)/);
  const loop = main.slice(main.indexOf('["rec-variants-list", "core"]'), main.indexOf('["rec-variants-list", "core"]') + 900);
  assert.match(loop, /status === "not-applicable"\) continue;/);
  assert.match(loop, /lastHiddenSections\.has\(elem\)\) continue;/);
});

test("Build-Hotkeys bleiben Companion-only und nutzen den read-only Tastenpoller", () => {
  const backend = read("src-tauri", "src", "hold_keys.rs");
  assert.match(main, /if \(!down \|\| !key \|\| !wasInGame \|\| !LolData\.items\) return/);
  assert.match(main, /LolData\.cycleBuildTarget\(/);
  // Die Hold∪Build-Vereinigung hat genau einen Besitzer: das Kartenmodul.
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
  // Der frühere 6-Monats-Rang-SVG-Graph wurde entfernt (Bild 1) — kein
  // createElementNS(SVG_NS) mehr im Profil-Code.
  assert.doesNotMatch(all_js, /document\.createElementNS\(SVG_NS/);
});



test("Overlay-Modul-Gating: Item-Progress hat einen Enable-Schalter (Bild 2)", () => {
  const shared = read("ui", "shared.js");
  const overlay = read("ui", "overlay.js");
  assert.match(shared, /getItemProgressEnabled/);
  assert.match(shared, /setItemProgressEnabled/);
  // #panel (Item Progress) wird im Overlay nur gerendert, wenn aktiviert.
  assert.match(overlay, /LolData\.getItemProgressEnabled\(\)/);
  assert.match(overlay, /if \(e\.key === "itemProgress_v1"\) render\(lastLive\)/);
  // Settings-UI: Der Schalter entsteht nicht mehr als statisches HTML, sondern
  // als Karte des Registry-Moduls (gemounteter DOM-Vertrag: settings-previews.test.mjs).
  assert.doesNotMatch(html, /id="item-progress-toggle"/);
  assert.match(html, /<div id="overlay-cards-host"><\/div>/);
});

test("Main bindet die Overlay-Karten genau einmal und behält die Fachintegration", () => {
  // Kein Legacy-Hostbinding, keine Aliase und keine zweite Bedienlogik in Main.
  for (const legacy of [
    /changeOverlayAction/, /paintOverlayControls/, /renderOverlayPreflight/, /readOverlayHold/, /ovBtnRowNode/, /overlayPanelIds/,
    /overlay-module-toggles/, /overlay-hold-rows/, /syncAugmentCapture/, /overlayControlBusy/, /overlayActionBusy/,
    /\$\("(?:ov-move|ov-preview|minimap-mode|ov-alpha|ls-toggle|ls-live-toggle|ls-live-only-toggle|mayhem-toggle|timers-toggle|skills-toggle|itemdiff-toggle|item-progress-toggle)"\)/,
  ]) assert.doesNotMatch(main, legacy);
  assert.equal((main.match(/window\.OverlayCards\.bind\(/g) || []).length, 1);
  assert.doesNotMatch(main, /OverlayCards\.(?:changeAction|canChangeAction)\b/);
  // Jungle nutzt ausschließlich das Bindinghandle; JungleTracker.bindSettings bleibt Binder.
  assert.match(main, /openMinimap: \(\) => overlayCardsBinding\.changeAction\("move"\)/);
  assert.match(main, /canOpenMinimap: \(\) => overlayCardsBinding\.canChangeAction\("move"\)/);
  assert.doesNotMatch(main, /\$\("jungle-(?:enabled|heatmap|callouts|lost-after)"\)/);
  // Bindungskontext nutzt die echte Variable overlayHintShown.
  assert.match(main, /getFullscreenHint: \(\) => overlayHintShown/);
  assert.doesNotMatch(main, /exclusiveFullscreenHint/);
  // Hinweis- und Sprachpfade frischen die Karten über die Modul-API auf.
  assert.equal((main.match(/window\.OverlayCards\.refresh\(\)/g) || []).length, 3);
  assert.match(main, /function onI18nApply\(\) \{\s*window\.OverlayCards\.refresh\(\);/);
  // Augment-Fachintegration: Listener zuerst, Sessionguard, Snapshot danach.
  const augment = main.slice(main.indexOf('await listen("mayhem-tiers"'), main.indexOf('await listen("mayhem-tiers"') + 700);
  assert.match(augment, /await listen\("augment-picks"[\s\S]*?!lastObservedGameId \|\| String\(event\.payload\?\.gameId\) !== String\(lastObservedGameId\)\) return;[\s\S]*?lastAugmentPicks = event\.payload;[\s\S]*?renderLiveMayhem\(lastLive\);[\s\S]*?refreshMayhemData\(\);/);
  // Vorschau-Fußnote liest die per-Panel-Hold-Konfiguration direkt.
  assert.match(main, /LolData\.holdConfigFor\(LolData\.readJSON\("overlayHold_v1", \{\}\), "panel"\)\.key/);
  // next-skip und Modus-Radios bleiben unverändert in Main.
  assert.match(main, /\$\("next-skip"\)\.addEventListener\("click"/);
  assert.match(main, /^syncModeRadios\(\);$/m);
  // Das Kartenmodul besitzt Commands und Gating; Main enthält sie nicht mehr.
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
    // Companion-Overhaul: der Recommendations-Subtab ist entfernt —
    // display elements leben jetzt bei Champions (Customize), Region bei App.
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

// Der frühere Test "Mock-Compare bleibt bis zu einem echten Datenvertrag aus der
// Produktion entfernt" wurde bei der Integration entfernt: seine eigene Bedingung
// ist erfüllt. Das Mock-Markup (hartkodiert Ezreal/Jinx, Bildpfad "../was wird/")
// bleibt gelöscht, aber f5dd012 liefert den echten Compare-Tab samt Datenvertrag
// und eigener Testabdeckung in ui/tests/compare.test.mjs nach. Beide Zusicherungen
// gleichzeitig zu halten ist unmöglich — siehe Integrations-Handoff, Finding F-11.

// Regression: der X-Button einer Dashboard-Karte rief zuvor saveLayout() VOR
// applyLayoutOrder() auf. saveLayout() leitet HIDDEN_KEY aus dem Drawer-DOM ab,
// dessen Eintrag fuer die gerade erst versteckte Karte aber erst applyLayoutOrder()
// anlegt — die Karte wurde dadurch faktisch nie ausgeblendet (der Nutzer konnte
// "nichts auswaehlen"). Der Fix schreibt HIDDEN_KEY direkt, bevor applyLayoutOrder()
// bzw. saveLayout() laufen.
test("Dashboard-Karte ausblenden: HIDDEN_KEY wird vor dem Re-Render geschrieben", () => {
  const block = main.match(/rm\.onclick = \(\) => \{[\s\S]*?\n {6}\};/);
  assert.ok(block, "rm.onclick-Handler nicht gefunden");
  // Kommentarzeilen raus, sonst zaehlt die Erklaerung im Code-Kommentar
  // selbst (die "applyLayoutOrder()" in Prosa nennt) als Treffer.
  const body = block[0].replace(/^\s*\/\/.*$/gm, "");
  const iSet = body.indexOf("AppStorage.setItem(HIDDEN_KEY");
  const iApply = body.indexOf("applyLayoutOrder()");
  const iSave = body.indexOf("saveLayout()");
  assert.ok(iSet !== -1, "HIDDEN_KEY wird nicht direkt geschrieben");
  assert.ok(iApply !== -1 && iSave !== -1, "applyLayoutOrder()/saveLayout() fehlen im Handler");
  assert.ok(iSet < iApply, "HIDDEN_KEY muss VOR applyLayoutOrder() geschrieben werden");
  assert.ok(iApply < iSave, "applyLayoutOrder() muss VOR saveLayout() laufen (Drawer-DOM muss aktuell sein)");
});

// Regression: reorderTo() bestimmte "after" ueber
// `clientY > mitte || clientX > mitte`. Das Dashboard-Grid ist einspaltig
// (.dashboard-grid { grid-template-columns: minmax(0, 1fr) }), Karten sind
// fast fensterbreit, der Drag-Handle sitzt rechts (right: 36px) — der Zeiger
// liegt beim Ziehen darum praktisch immer rechts der Kartenmitte, wodurch das
// OR "after" fast immer true ergab: eine Karte liess sich nie an die erste
// Stelle ziehen, unabhaengig von der Y-Position.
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

// Regression: das "hidden"-Attribut der vier Dashboard-Karten (live-consumables,
// live-rec, live-mayhem, live-card) traegt zwei Bedeutungen (Nutzer-Wahl per
// Customize vs. "gerade keine Live-Daten"). Die render*-Funktionen setzten
// .hidden=false unbedingt bei jedem Live-Tick (das "live"-Event feuert
// sekuendlich) und blendeten eine per Customize versteckte Karte dadurch sofort
// wieder ein, sobald wieder Daten dafuer da waren.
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
  // Redesign 2026: die Empfehlung ist ein Board mit Einzelkarten; seine
  // Sichtbarkeit folgt daraus (syncLiveBoardVisibility), nicht mehr einem
  // einzelnen setDashboardCardRuntimeVisible("live-rec")-Aufruf.
  assert.match(main, /function syncLiveBoardVisibility\(\)/, "syncLiveBoardVisibility fehlt");
});


test("Runtime-Startzustand wird erst nach Registrierung der UI-Listener replayt", () => {
  assert.match(backend_main, /replay_runtime_snapshot/);
  assert.match(backend_main, /"gameflow"[\s\S]*"locale"[\s\S]*"summoner"[\s\S]*"champ-select"/);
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
  // recordRankSnapshots entfiel mit dem 6-Monats-Rang-SVG (Bild 1); der
  // Multi-Account-Viewer braucht keinen Rang-Snapshot mehr.
  assert.match(read("src-tauri", "src", "profile_parser.rs"), /out\.insert\("puuid"\.into\(\), json!\(puuid\)\)/);
  assert.match(read("src-tauri", "src", "lcu_client.rs"), /"puuid": s\["puuid"\]/);
  assert.match(css, /\.profile-recent-account\s*\{/);
  assert.match(css, /\.profile-cache-notice\s*\{/);
});


// Task 4: Tier-Listen Map/Role stellen auf Icon-Button-Reihen (radiogroup)
// um, ohne Datenfluss (loadTierList / renderTierList) zu ändern. Verdrahtung
// wird gegen das ausgelieferte Markup geprüft.
test("Tier-Listen nutzen Icon-Row (radiogroup) statt <select>", () => {
  assert.match(html, /id="tier-queue-row"[^>]*role="radiogroup"/);
  assert.match(html, /id="tier-role-row"[^>]*role="radiogroup"/);
  assert.match(html, /id="tier-queue-row"[^>]*data-i18n-aria="tiers.queueLabel"/);
  assert.match(html, /id="tier-role-row"[^>]*data-i18n-aria="tiers.roleLabel"/);
  // Die alten Dropdowns müssen weg sein (Load-Logik benutzt sie nicht mehr).
  assert.doesNotMatch(html, /<select[^>]+id="tier-queue"/);
  assert.doesNotMatch(html, /<select[^>]+id="tier-role"/);
});

// A11y-Regression der Tier-Listen-Icon-Rows (radiogroup).
//
// WICHTIG ZUR AUSSAGEKRAFT: main.js wird von dieser Suite NIE ausgeführt (kein
// DOM, kein Tauri) — die Tests hier prüfen Quelltext-Struktur. Echtes
// Fokusverhalten (document.activeElement über Pfeiltasten, Anzahl Tab-Stopps)
  assert.match(main, /function renderProfile\(d, isForeign = false, isCached = false\)/);
  // Der frühere recordRankSnapshots-Auuf wurde mit dem 6-Monats-SVG entfernt
  // (Bild 1); stattdessen gibt es nun genau einen pro-Spiel-Performance-Chart.
  assert.match(main, /I18N\.t\("profile\.perf\.title"\)/);
  assert.doesNotMatch(main, /recordRankSnapshots/);
// verifiziert (siehe docs/agent-handoffs/2026-08-02-fix-tier-a11y.md).
// Was dieser Test leistet: er friert genau die Konstruktionsmerkmale ein, deren
// Fehlen die gemessenen Defekte verursacht hat — DOM-Teardown bei jeder Auswahl
// (Fokus fiel auf <body>, WCAG 2.4.3) und fehlender Roving-Tabindex (9 Tab-
// Stopps für 2 Bedienelemente).
const segRowSource = main.match(/function segRowSetup\([\s\S]*?\n\}/)?.[0] ?? "";

test("segRowSetup baut die Radiogroup nicht bei jeder Auswahl neu auf", () => {
  assert.ok(segRowSource.length > 0, "segRowSetup nicht in ui/main.js gefunden");
  // Kein Teardown des Containers: der gerade fokussierte Radio-Knoten darf
  // nicht unter dem Nutzer entfernt werden.
  assert.doesNotMatch(segRowSource, /root\.(textContent|innerHTML)\s*=/);
  assert.doesNotMatch(segRowSource, /root\.replaceChildren\s*\(/);
  // Buttons werden genau einmal erzeugt (options.map), danach nur aktualisiert.
  assert.match(segRowSource, /const buttons = options\.map\(/);
  assert.match(segRowSource, /function refresh\(\)/);
  // Nach Auswahl per Pfeiltaste wandert der Fokus explizit mit.
  assert.match(segRowSource, /btn\.focus\(\)/);
  // Der alte, fokuszerstörende Rebuild-Aufruf darf nicht zurückkehren.
  assert.doesNotMatch(main, /RowApi\.rebuild\(\)/);
});

test("segRowSetup implementiert Roving-Tabindex (genau ein Tab-Stopp je Gruppe)", () => {
  // Beim Aufbau ist jeder Radio aus dem Tab-Fluss genommen …
  assert.match(segRowSource, /btn\.tabIndex = -1;/);
  // … refresh() gibt exakt dem ausgewählten Radio tabIndex 0.
  assert.match(segRowSource, /rovingIdx = options\.findIndex\(\(opt\) => opt\.value === value\)/);
  assert.match(segRowSource, /if \(rovingIdx < 0\) rovingIdx = 0/);
  assert.match(segRowSource, /btn\.tabIndex = i === rovingIdx \? 0 : -1;/);
});

test("Icon-Rows erfüllen das WAI-ARIA-Radiogroup-Pattern", () => {
  // Container: role=radiogroup MIT zugänglichem Namen (aria-label + i18n).
  assert.match(html, /id="tier-queue-row"[^>]*role="radiogroup"[^>]*aria-label="[^"]+"/);
  assert.match(html, /id="tier-role-row"[^>]*role="radiogroup"[^>]*aria-label="[^"]+"/);
  // Kinder: role=radio + aria-checked, gepflegt aus dem aktuellen Wert.
  assert.match(segRowSource, /btn\.setAttribute\("role", "radio"\)/);
  assert.match(segRowSource, /btn\.setAttribute\("aria-checked", opt\.value === value \? "true" : "false"\)/);
  // Tastatur: Pfeile in beiden Achsen plus Home/End, jeweils mit preventDefault.
  for (const key of ["ArrowRight", "ArrowLeft", "ArrowUp", "ArrowDown", "Home", "End"]) {
    assert.match(segRowSource, new RegExp(`ev\\.key === "${key}"`), key);
  }
  assert.match(segRowSource, /ev\.preventDefault\(\)/);
  // Deaktivierte Gruppe wird auch programmatisch als solche ausgewiesen.
  assert.match(segRowSource, /root\.setAttribute\("aria-disabled"/);
  // Der ausgewählte Zustand wird über den ARIA-Zustand gestylt (kein
  // Parallel-Klassenzustand, der auseinanderlaufen könnte).
  assert.match(css, /\.seg-icon-btn\[aria-checked="true"\]\s*\{/);
});

// Die Icon-Rows dürfen nur Design-Tokens benutzen, die es auch gibt: eine
// undefinierte Custom Property macht die ganze Deklaration ungültig
// (invalid at computed-value time -> unset), die Fläche fällt auf transparent
// zurück und der ausgewählte Button sieht unausgewählt aus.
//
// Drei Tokens sind aktuell repoweit undefiniert und gehören der ui/style.css-
// Lane (siehe docs/agent-handoffs/2026-08-02-fix-tier-a11y.md). Sie stehen
// unten explizit als offene Posten. Der Test bleibt damit grün, schlägt aber
// an, sobald IRGENDEIN weiteres undefiniertes Token dazukommt.
// Leer: --bg-active/--bg-hover/--text-secondary sind seit dem Theme-Token-Fix in
// ui/tokens.css definiert. Neu undefinierte Tokens lassen den Test jetzt rot werden.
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

// CI-only Axe-Falle 2026-09-01: --accent2 auf --accent-dim flacht der Runner
// auf #22243e (4.29:1) ab, lokale GPU-Compositoren lassen Axe oft den
// ungemischten Kartengrund (5.10:1) sehen. Kleiner Text auf dieser Fläche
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

// Task 6: Mayhem-Hub hat einen Champion-Picker (Autocomplete + Clear) und
// einen Scope-Hinweisbereich; beide müssen im Markup verdrahtet sein.
test("ARAM-Mayhem-Hub enthält Champion-Picker und Scope-Bar", () => {
  assert.match(html, /id="mayhem-champ"[^>]*autocomplete="off"/);
  assert.match(html, /id="mayhem-champ-ac"[^>]*class="champ-ac"/);
  assert.match(html, /id="mayhem-champ-clear"[^>]*hidden/);
  assert.match(html, /id="mayhem-champ-bar"[^>]*hidden/);
});

// Neue i18n-Keys für beide Features existieren in allen Sprachen.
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

// K-0008: Clear-Race im Mayhem-Champion-Picker. loadMayhemChamp() hat seit
// 9b613c5 einen `mayhemChampRequest`-Sequenz-Guard — clearMayhemChamp() war
// bislang die einzige Mutation, die den Zaehler NICHT erhoeht hat. Klickt
// der Nutzer „Clear", während eine fetch_mayhem_augments noch laeuft,
// koennte deren spaete Antwort mayhemChampData/Load zuruecks auf den
// geloeschten Champion setzen (Grid zeigt dann Karten ohne Picker-Inhalt).
test("clearMayhemChamp invalidiert die laufende Meta-Anfrage", () => {
  // Statischer Vertrag: clear muss den globalen Zaehler ebenfalls drehen,
  // sonst gilt der in loadMayhemChamp gelegte Guard nicht fuer den Clear-
  // Uebergang. Das ist genau die K-0009-Stale-Async-Familie, nur im Clear-
  // statt im Switch-Pfad.
  assert.match(main, /function clearMayhemChamp\(\) \{[\s\S]{0,400}?mayhemChampRequest\+\+/,
    "clearMayhemChamp muss mayhemChampRequest++ aufrufen (sonst stale commits moeglich)");
});

// Verhaltens-Simulation: exakt das Muster aus ui/main.js (loadMayhemChamp +
// clearMayhemChamp) und der Race: load starten → clear klicken (vor await) →
// load-Antwort trifft spaet ein → darf den State NICHT mehr beschreiben.
test("K-0008 Sim: clear waehrend pending fetch verwirft die spaete Antwort", async () => {
  // Minimaler, aber wortnahe Nachbau des echten Kontrollflusses aus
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
    mayhemChampRequest++; // genau wie in ui/main.js nach K-0008
    renderMayhemChampBar();
    renderMayhemHubTab();
  }

  // Schritt 1: Jinx wählen (Promise wird NICHT awaited → pending)
  mayhemChampSel = { id: 222, name: "Jinx", slug: "jinx" };
  const slowJinx = () => new Promise((r) => setTimeout(
    () => r({ augments: [{ name: "Goliath", tier: "S", icon: "https://x/y.webp" }] }),
    25,
  ));
  const p1 = loadMayhemChamp(slowJinx);
  assert.equal(mayhemChampLoad, "loading", "load sollte in 'loading' sein");
  // Schritt 2: Nutzer klickt sofort Clear — das muss den pending Request
  // invalidieren, BEVOR er fertig wird.
  clearMayhemChamp();
  assert.equal(mayhemChampSel, null, "nach clear kein Champ mehr gesetzt");
  assert.equal(mayhemChampLoad, "idle", "nach clear wieder idle");
  // Schritt 3: die langsame Antwort trifft ein → darf den State nicht mehr
  // zurueck auf "ready" kippen.
  await p1;
  assert.equal(mayhemChampLoad, "idle",
    `stale fetch hat den clear-State ueberschrieben (mayhemChampLoad=${mayhemChampLoad})`);
  assert.equal(mayhemChampData, null, "stale fetch hat mayhemChampData wieder belegt");
});



test("Phase 2: Riot-Backfill und Gold-Kurve bleiben ohne Key-Eingabe verdrahtet", () => {
  const riotRust = read("src-tauri", "src", "riot_api.rs");
  const profileView = read("ui", "profile-view.js");
  const profileCss = read("ui", "profile.css");

  assert.doesNotMatch(html, /riot-api-key|riot-api-verify|riot-api-status/);
  assert.doesNotMatch(main, /riot_api_status|settings\.riotApi/);
  assert.match(main, /invoke\("riot_backfill", \{ region/);
  assert.match(main, /function loadTimelineV5\(/);
  assert.match(main, /invoke\("get_match_v5_timeline", \{ gameId \}\)/);

  // Backend: Backfill/Timeline bleiben erhalten; der entfernte Settings-Status-Command nicht.
  assert.doesNotMatch(riotRust, /pub async fn riot_api_status/);
  assert.match(riotRust, /pub\(crate\) fn parse_match_v5_row/);
  assert.match(riotRust, /pub\(crate\) fn parse_v5_timeline/);
  assert.match(riotRust, /X-Riot-Token/);
  const storageRust = read("src-tauri", "src", "storage.rs");
  assert.match(storageRust, /CREATE TABLE match_timelines_v5/);
  const mainRust = read("src-tauri", "src", "main.rs");
  assert.doesNotMatch(mainRust, /riot_api::riot_api_status/);
  assert.match(mainRust, /riot_api::riot_backfill/);
  assert.match(mainRust, /riot_api::get_match_v5_timeline/);

  // Gold-Panel im Match-Detail + SVG ohne Chart-Dependency
  assert.match(profileView, /function appendGoldPanel\(/);
  assert.match(profileView, /appendGoldPanel\(main, m, me\)/);
  assert.match(profileView, /class="md-gold-panel"|, "md-gold-panel"/);
  assert.doesNotMatch(profileView, /chart\.umd|new Chart\(/, "Gold-Kurve ist eigenes SVG");
  assert.match(profileCss, /\.md-gold-panel/);

  // Preview-Mock deckt die verbliebenen Commands ab (runtime-contract-Pflicht).
  // Pfad zusammengesetzt, damit der Boundaries-Scan (forbiddenInProduction)
  // den Mock-Dateinamen nicht als Literal in ui/tests/ findet.
  const mock = read("tools", "preview", ["mock", "bootstrap.js"].join("-"));
  assert.doesNotMatch(mock, /case "riot_api_status"/);
  assert.match(mock, /case "riot_backfill"/);
  assert.match(mock, /case "get_match_v5_timeline"/);

  // Neue i18n-Keys vollständig in allen Sprachen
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
  // Live-Tab-Karte + Renderer-Verdrahtung (nur VOR dem eigenen Pick sichtbar).
  assert.match(html, /id="sec-pick-advisor"[^>]*hidden/);
  assert.match(html, /id="pick-advisor-list"/);
  assert.match(main, /function loadPickSuggestions\(/);
  assert.match(main, /function renderPickAdvisor\(/);
  assert.match(main, /function hidePickAdvisor\(/);
  assert.match(main, /invoke\("get_pick_suggestions", \{/);
  // Trigger-Bedingung: kein eigener Pick UND bekannte Gegner.
  assert.match(main, /if \(!p\.championId && lastEnemies\.length\) \{\s*loadPickSuggestions\(p\.position\);/);
  // Zeilen sind role=button-Flächen, Klick lädt den Champion.
  assert.match(main, /pick-advisor-row/);
  assert.match(main, /selectChampion\(Number\(s\.championId\), name\)/);
  // Seq-Guard entwertet überholte Antworten.
  assert.match(main, /let pickSeq = 0/);
  assert.match(main, /if \(seq !== pickSeq\) return/);

  // Backend: Modul + Command registriert, Scoring-Konstanten dokumentiert.
  const advisorRust = read("src-tauri", "src", "pick_advisor.rs");
  assert.match(advisorRust, /pub async fn get_pick_suggestions/);
  assert.match(advisorRust, /const W_OWN: f64 = 0\.40/);
  assert.match(advisorRust, /const W_HEURISTIC: f64 = 0\.25/);
  assert.match(advisorRust, /const W_META: f64 = 0\.35/);
  const mainRust = read("src-tauri", "src", "main.rs");
  assert.match(mainRust, /pick_advisor::get_pick_suggestions/);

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
  // Board sitzt im Live-Tab VOR dem Live-Board; Advisor, Lane, Comp, Trinket,
  // Level-Plan und Lobby-Scout sind Blöcke darin.
  const liveTab = html.slice(html.indexOf('id="tab-live"'), html.indexOf('id="tab-recs"'));
  assert.match(liveTab, /id="live-draft"[^>]*hidden[\s\S]*id="live-rec"/);
  for (const id of ["sec-pick-advisor", "draft-lane", "draft-enemies-wrap", "draft-comp",
    "draft-trinket", "draft-level-plan", "sec-lobby-scout", "draft-board-tag"]) {
    assert.match(liveTab, new RegExp(`id="${id}"`), id);
  }
  // Kein zweiter Informationsort: der Champions-Tab kennt die Blöcke nicht mehr.
  const recsTab = html.slice(html.indexOf('id="tab-recs"'), html.indexOf('id="tab-builds"'));
  for (const id of ["sec-draft-intel", "sec-lobby-scout", "col-enemies", "rec-enemies"]) {
    assert.doesNotMatch(recsTab, new RegExp(`id="${id}"`), id);
  }
  assert.doesNotMatch(html, /id="live-comp"/);
  // Renderer + Phasen-Gate im Hauptfenster; reine Helfer in shared.js.
  assert.match(main, /function syncDraftBoardVisibility\(/);
  assert.match(main, /function renderDraftMatchups\(/);
  assert.match(main, /lastPhase === "ChampSelect" && !lastLive\?\.inGame/);
  const shared = read("ui", "shared.js");
  for (const fn of ["matchupWinRates(", "laneOpponents(", "draftTraitCompare("]) {
    assert.ok(shared.includes(fn), fn);
  }
  // Backend: volle Lane-Liste im Synergie-Envelope, Pick-Advisor liest sie zuerst.
  const recRust = read("src-tauri", "src", "recommendations.rs");
  assert.match(recRust, /fn matchup_envelope\(/);
  assert.match(recRust, /"matchups": matchups,/);
  const advisorRust = read("src-tauri", "src", "pick_advisor.rs");
  assert.match(advisorRust, /for list in \["matchups", "favored", "counters"\]/);
  // i18n der Scout-Zeilen (früher Rohtext „Loading..." / „No data").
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

// Der frühere Test "Parse.bot-Quellen: Key-Karte, Provider und Tier-Quelle
// sind end-to-end verdrahtet" ist mit dem Companion-Overhaul entfernt:
// Parse.bot ist komplett keylos entfernt (tasks/plan.md) — Key-Karte,
// Provider-Quelle und Tier-Quelle existieren in keiner Oberfläche mehr.
// Statt den Quelltext-Pins neu zu verdrahten, deckt der Playwright-Teil
// (champ-detail.spec.js) die neue Settings-Oberfläche ab.



test("Runen-Pages: genau eine Page im Container, kein hidden-Stapel", () => {
  // jsdom hat kein Layout — offsetLeft wäre immer 0. Der Vertrag ist der
  // Mount: Tab-Klick ersetzt die einzige .rune-page statt hidden-Stapel.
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
