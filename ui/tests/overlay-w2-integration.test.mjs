// T2.9: echte overlay.html + dom.js + shared.js + i18n.js + overlay-control.js +
// T1.2-/T2-Module + overlay.js in JSDOM. Gesteuert werden nur die Grenzen der
// App (Tauri-Events/-Invokes, Storage, monotone Uhr, Wanduhr, Fensterursprung).
// Fachlogik wird hier nicht nachgebaut: erwartete Positionen kommen aus
// MinimapGeometry, erwartete Zahlen aus den W2-Fixtures.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInContext } from "node:vm";
import { JSDOM } from "jsdom";

const read = (rel) => readFileSync(new URL(`../${rel}`, import.meta.url), "utf8");
const html = read("overlay.html");
const catalog = JSON.parse(read("tests/fixtures/items-preview-16.18.1.json"));
// Bootreihenfolge exakt wie ui/storage.js ENTRYPOINTS.overlay (ohne Theme/Jungletracker:
// overlay.js bindet den Gegnertracker nur, wenn er geladen ist). jungle-route.js (W3)
// ist dagegen eine echte Bootabhängigkeit von overlay.js und wird real geladen.
const chain = ["shared.js", "i18n.js", "dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js",
  "minimap-timers.js", "item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "overlay.js"];
const sources = Object.fromEntries(chain.map((name) => [name, read(name)]));
const fixturesSource = readFileSync(new URL("../../tools/preview/fixtures.js", import.meta.url), "utf8");
const settle = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); };

function boot({ storage = {}, origin = { x: 0, y: 0 }, dpr = 1, relicGetter = null, master = true, gateRelicListen = false } = {}) {
  const dom = new JSDOM(html, { runScripts: "outside-only", pretendToBeVisual: true, url: "http://localhost/overlay.html" });
  const w = dom.window;
  const run = (code) => runInContext(code, dom.getInternalVMContext());
  // ---- Uhren und Timer (deterministisch) ----
  const clock = { mono: 1_000, wall: 1_800_000_000_000 };
  const timers = new Map(); let timerId = 0;
  w.performance.now = () => clock.mono;
  w.Date.now = () => clock.wall;
  w.setTimeout = (fn, ms = 0) => { const id = ++timerId; timers.set(id, { at: clock.mono + Math.max(0, ms), fn }); return id; };
  w.clearTimeout = (id) => { timers.delete(id); };
  const advance = (ms) => {
    const end = clock.mono + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      clock.wall += due[1].at - clock.mono; clock.mono = due[1].at;
      timers.delete(due[0]); due[1].fn();
    }
    clock.wall += end - clock.mono; clock.mono = end;
  };
  Object.defineProperty(w, "devicePixelRatio", { configurable: true, get: () => dpr });
  // Overlayfenster in Referenzgröße (Augmentkarten liegen bis x≈1477 CSS-px).
  Object.defineProperty(w, "innerWidth", { configurable: true, get: () => 1920 });
  Object.defineProperty(w, "innerHeight", { configurable: true, get: () => 1080 });
  let hidden = false;
  Object.defineProperty(w.document, "hidden", { configurable: true, get: () => hidden });
  // ---- Storage ----
  const values = new Map(Object.entries({ itemProgress_v1: "0", skills_v1: "0", ...storage }));
  const changes = new w.EventTarget();
  const setValue = (key, value) => {
    if (value === null) values.delete(key); else values.set(key, String(value));
    const event = new w.Event("change"); Object.assign(event, { key, newValue: value }); changes.dispatchEvent(event);
  };
  w.AppStorage = {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => setValue(key, value),
    removeItem: (key) => setValue(key, null),
    addEventListener: (...args) => changes.addEventListener(...args),
    removeEventListener: (...args) => changes.removeEventListener(...args),
    async flush() {},
  };
  // ---- Tauri-Grenze ----
  const listeners = new Map(), calls = [], unlistened = [];
  let listenGate = null, openGate = null;
  if (gateRelicListen) listenGate = new Promise((resolve) => { openGate = resolve; });
  const emit = (event, payload) => { for (const cb of [...(listeners.get(event) || [])]) cb({ event, payload }); };
  w.__TAURI__ = {
    event: {
      async listen(event, cb) {
        if (event === "relic-timers" && listenGate) await listenGate;
        const set = listeners.get(event) || new Set(); set.add(cb); listeners.set(event, set);
        return () => { unlistened.push(event); set.delete(cb); };
      },
    },
    core: {
      async invoke(command, args) {
        calls.push({ command, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
        if (command === "get_overlay_control") return { enabled: master, revision: 0 };
        if (command === "get_relic_timers_snapshot") return relicGetter ? relicGetter() : null;
        return null;
      },
    },
    window: {
      getCurrentWindow: () => ({
        innerPosition: async () => ({ ...origin }), scaleFactor: async () => dpr,
        onMoved() {}, onScaleChanged() {},
      }),
    },
  };
  run(fixturesSource);
  const fx = w.__LOLCOMPANION_PREVIEW_FIXTURES__;
  // ---- Echte Skripte in Bootreihenfolge ----
  const loads = [];
  for (const name of chain) {
    if (name === "overlay.js") {
      // LolData-Testadapter: Katalogladen ist Netzwerk; der Rückruf bleibt echt.
      run("LolData.load = (onReady) => { window.__loads.push(onReady); };");
      w.LolData.items = w.LolData.normalizeItemData(catalog.dataDragon, null, catalog.dataDragon.version, "en_US").items;
    }
    if (name === "shared.js") { w.__loads = loads; }
    run(sources[name] + (name === "shared.js" ? "\nwindow.LolData = LolData;" : name === "i18n.js" ? "\nwindow.I18N = I18N;" : ""));
  }
  const $ = (sel) => w.document.querySelector(sel);
  const $$ = (sel) => [...w.document.querySelectorAll(sel)];
  const live = (payload) => emit("live", payload);
  const stamp = (payload) => ({ ...payload, observedAtUnixMs: clock.wall });
  return {
    dom, w, fx, clock, advance, emit, live, stamp, calls, values, loads, unlistened, $, $$, setValue,
    setHidden(value) { hidden = value; w.document.dispatchEvent(new w.Event("visibilitychange")); },
    openRelicListen() { listenGate = null; openGate?.(); },
    count: (command) => calls.filter((c) => c.command === command).length,
    close() { w.dispatchEvent(new w.Event("pagehide")); w.close(); },
  };
}
const always = (...ids) => JSON.stringify(Object.fromEntries(ids.map((id) => [id, { mode: "always", key: "Tab" }])));

// ---------------------------------------------------------------------------
// 1. Ward
test("ward observation continues while hidden, disabled, hold-hidden, moving or master off", async () => {
  const h = boot();
  try {
    await h.settle?.(); await settle();
    const wards = (o) => h.stamp(h.fx.w2.wards(o));
    const my = () => h.$('#wards [data-player-key="Zeptarus#EUW"] .ward-counter__cell');
    // Default aus: Panel bleibt leer, Beobachtung läuft.
    assert.equal(h.values.has("wards_v1"), false);
    h.live(wards({ controlWards: 2 }));
    assert.equal(h.$("#wards").hidden, true);
    h.setHidden(true); h.live(wards({ controlWards: 1 })); h.setHidden(false);
    h.emit("move-mode", { on: true });
    assert.ok(h.$("#wards .op-move-hint"), "move placeholder for the ward panel");
    h.setValue("wards_v1", "1");
    h.live(wards({ controlWards: 1 }));
    assert.ok(h.$("#wards .op-move-hint"), "renderer never overwrites the move placeholder");
    h.emit("move-mode", { on: false });
    h.emit("overlay-control", { enabled: false, revision: 5 });
    h.live(wards({ controlWards: 0 }));
    assert.equal(h.$("#wards").hidden, true);
    h.emit("overlay-control", { enabled: true, revision: 6 });
    h.live(wards({ controlWards: 0 }));
    assert.equal(h.$("#wards").hidden, false);
    assert.equal(my().querySelector(".ward-counter__count").textContent, "2", "2→1→0 counted across every gate");
    // Hold versteckt nur per Attribut; der Zähler läuft weiter.
    assert.equal(h.$("#wards").hasAttribute("data-holdhidden"), true, "missing hold config → hold+Tab");
    h.setValue("overlayHold_v1", always("wards"));
    assert.equal(h.$("#wards").hasAttribute("data-holdhidden"), false);
    // Nullinventar hält Baseline, [] ist echter Nullbestand.
    h.live(wards({ controlWards: null }));
    assert.equal(my().classList.contains("is-unknown"), true);
    h.live(wards({ controlWards: 0 }));
    assert.equal(my().querySelector(".ward-counter__count").textContent, "2");
    // inGame:false blendet aus und behält den Verlauf.
    h.live({ inGame: false });
    assert.equal(h.$("#wards").hidden, true);
    h.live(wards({ controlWards: 0 }));
    assert.equal(my().querySelector(".ward-counter__count").textContent, "2");
    // Support 3868 bleibt zählbar, 3865 sticky ausgeschlossen.
    assert.equal(h.$('#wards [data-player-key="W2Ally1#EUW"] .ward-counter__cell').classList.contains("is-untrackable"), false);
    assert.equal(h.$('#wards [data-player-key="W2Ally5#EUW"] .ward-counter__cell').classList.contains("is-untrackable"), true);
    // Neue Session B zählt ab 0.
    h.live(wards({ controlWards: 2, session: "B" }));
    h.live(wards({ controlWards: 1, session: "B" }));
    assert.equal(my().querySelector(".ward-counter__count").textContent, "1");
    // Toggle aus/an setzt nichts zurück.
    h.setValue("wards_v1", "0"); assert.equal(h.$("#wards").hidden, true);
    h.setValue("wards_v1", "1"); assert.equal(my().querySelector(".ward-counter__count").textContent, "1");
    assert.equal(h.$$("#wards .ward-counter").length, 1);
  } finally { h.close(); }
});

// ---------------------------------------------------------------------------
// 2. Itemdiff
test("item diff redraws on equal sums for slot/item/count/kills/order/language/catalog changes", async () => {
  const h = boot();
  try {
    await settle();
    const items = (o) => h.stamp(h.fx.w2.items(o));
    h.live(items());
    const root = () => h.$("#itemdiff .item-diff");
    assert.ok(root(), "ItemDiff renders into #itemdiff");
    assert.equal(h.$$("#itemdiff .item-diff__row").length, 5);
    assert.equal(h.$("#itemdiff .ivrow"), null, "legacy ivrow is gone");
    const sums = () => h.$$("#itemdiff .item-diff__sum").map((n) => n.textContent);
    const base = sums();
    const snapshot = () => root().outerHTML;
    let before = snapshot();
    for (const variant of [{ variant: "slots" }, { variant: "swap" }, { variant: "count" }, { kills: "alt" }, { order: "swapped" }]) {
      h.live(items(variant));
      assert.deepEqual(sums(), base, `${JSON.stringify(variant)} keeps equal sums`);
      assert.notEqual(snapshot(), before, `${JSON.stringify(variant)} redraws`);
      before = snapshot();
    }
    // Sprache: gleiche Daten, neuer Text.
    h.live(items());
    const title = h.$("#itemdiff .item-diff__title").textContent;
    h.setValue("uiLang_v1", "de");
    assert.notEqual(h.$("#itemdiff .item-diff__title").textContent, title);
    // Katalog: neuer Name bei gleichem Gold wird nach dem Ladecallback sichtbar.
    h.w.LolData.items[3006] = { ...h.w.LolData.items[3006], name: "Renamed Greaves" };
    for (const done of h.loads.splice(0)) done();
    assert.ok(h.$$('#itemdiff .item-diff__slot[title="Renamed Greaves"]').length > 0);
    // Unbekanntes Inventar: unvollständig, kein Delta, kein Pfeil.
    h.live(items({ unknownKey: "W2Enemy1#EUW" }));
    assert.ok(h.$("#itemdiff .item-diff__delta--incomplete"));
    assert.equal(h.$("#itemdiff .item-diff__arrow"), null);
    assert.ok(h.$("#itemdiff .item-diff__incomplete"));
  } finally { h.close(); }
});

// ---------------------------------------------------------------------------
// 3. Inhibitoren: Layer und Zeitachse teilen das T2.4-Modell
function inhibHarness(extra = {}) {
  const h = boot({ storage: { overlayHold_v1: always("timers", "inhibitors"), ...extra } });
  return h;
}
const layerLabels = (h) => h.$$("#inhibitor-timers .inhibitor-timer").map((n) => `${n.dataset.key}=${n.textContent}`).sort();
const axisText = (h) => h.$("#timers").textContent;
// Das Standard-Drachenereignis (time 420) ist bei gameTime 900 bereits abgelaufen;
// mit time 850 bleibt die Achsenzeile "4:10 DRACHE" sichtbar.
const dragonSr = (h) => h.fx.w2.inhibSr({
  events: [...h.fx.w2.inhibSrEvents(), { id: 9, name: "DragonKill", time: 850, dragon: "Infernal", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null }],
});

test("Map11 and Map12 inhibitor kills render one layer and one timeline row with the same deadline", async () => {
  const h = inhibHarness();
  try {
    await settle();
    h.live(h.stamp(h.fx.w2.inhibSr()));
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
    assert.match(axisText(h), /0:50 INHIBITOR BLUE BOT/);
    assert.match(axisText(h), /1:40 INHIBITOR RED TOP/);
    assert.equal(h.$("#inhibitor-timers").getAttribute("aria-hidden"), "true");
    assert.equal(h.w.getComputedStyle(h.$("#inhibitor-timers")).pointerEvents, "none");
    assert.equal(h.$("#inhibitor-timers .minimap-timer"), null);
    // Respawn entfernt beide Darstellungen.
    const events = [...h.fx.w2.inhibSrEvents(), { id: 9, name: "InhibRespawned", time: 900, dragon: "", inhib: "", killerTeam: null, inhibTeam: "ORDER", inhibLane: "bot" }];
    h.live(h.stamp(h.fx.w2.inhibSr({ events })));
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40"]);
    assert.doesNotMatch(axisText(h), /BLUE BOT/);
    // Map12 ARAM und KIWI: nur Mid, vermessenes Profil ohne Kalibrierung.
    for (const gameMode of ["ARAM", "KIWI"]) {
      h.live(h.stamp(h.fx.w2.inhibAram({ gameMode })));
      assert.deepEqual(layerLabels(h), ["CHAOS:mid=3:20"], gameMode);
      assert.match(axisText(h), /3:20 INHIBITOR RED MID/);
    }
    // Sprache: Zeitachse übernimmt neue Labels trotz gleicher Keys.
    h.setValue("uiLang_v1", "de");
    assert.match(axisText(h), /3:20 INHIBITOR ROT MITTE/);
  } finally { h.close(); }
});

test("raw strings without normalized fields and every single broken gate produce no new inhibitor number", async () => {
  const h = inhibHarness();
  try {
    await settle();
    const raw = h.fx.w2.inhibSrEvents().map((e) => ({ ...e, inhibTeam: null, inhibLane: null }));
    h.live(h.stamp(h.fx.w2.inhibSr({ events: raw })));
    assert.deepEqual(layerLabels(h), []);
    assert.doesNotMatch(axisText(h), /INHIBITOR/);
    const negatives = [
      { mapNumber: undefined }, { mapNumber: null }, { mapNumber: "11" }, { mapNumber: 12 }, { mapId: 12 },
      { mapTerrain: "Other" }, { gameMode: "SWIFTPLAY" }, { queueId: 1700 }, { sessionKey: "" }, { gameId: 0 },
      { hud: { gameForeground: false } }, { gameTime: -1 },
    ];
    for (const change of negatives) {
      h.live(h.stamp(h.fx.w2.inhibSr()));
      assert.equal(layerLabels(h).length, 2, "positive control");
      h.live(h.stamp(h.fx.w2.inhibSr(change)));
      assert.deepEqual(layerLabels(h), [], JSON.stringify(change));
      assert.doesNotMatch(axisText(h), /INHIBITOR/, JSON.stringify(change));
    }
    // Map12-Gegenrichtung.
    h.live(h.stamp(h.fx.w2.inhibAram({ mapNumber: 11 })));
    assert.deepEqual(layerLabels(h), []);
    // Uhr rückwärts in derselben Session.
    h.live(h.stamp(h.fx.w2.inhibSr({ gameTime: 900 })));
    h.live(h.stamp(h.fx.w2.inhibSr({ gameTime: 899 })));
    assert.deepEqual(layerLabels(h), []);
    // TTL: 1200 frisch, 1201 leer, ohne weiteren Liveevent.
    h.live(h.stamp(h.fx.w2.inhibSr()));
    h.advance(1200);
    assert.equal(layerLabels(h).length, 2);
    h.advance(1);
    assert.deepEqual(layerLabels(h), []);
    assert.doesNotMatch(axisText(h), /INHIBITOR/);
    // Zukünftige oder fehlende Epochzeit ist ungültig.
    h.live({ ...h.fx.w2.inhibSr(), observedAtUnixMs: h.clock.wall + 1 });
    assert.deepEqual(layerLabels(h), []);
    h.live({ ...h.fx.w2.inhibSr(), observedAtUnixMs: null });
    assert.deepEqual(layerLabels(h), []);
    // Zeitachse und Layer bleiben von timers_v1 unabhängig (T5.1, siehe unten).
  } finally { h.close(); }
});

test("inhibitors_v1 off blocks layer and timeline inhibitor rows while timers_v1 keeps the dragon row", async () => {
  const h = inhibHarness({ inhibitors_v1: "0" });
  try {
    await settle();
    h.live(h.stamp(dragonSr(h)));
    assert.deepEqual(layerLabels(h), []);
    assert.doesNotMatch(axisText(h), /INHIBITOR/);
    assert.match(axisText(h), /4:10 DRACHE/);
    // Wieder an: beide Gruppen, ohne dass timers_v1 angefasst wird.
    h.setValue("inhibitors_v1", "1");
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
    assert.match(axisText(h), /0:50 INHIBITOR BLUE BOT/);
    assert.match(axisText(h), /4:10 DRACHE/);
  } finally { h.close(); }
});

test("timers_v1 off no longer hides inhibitor numbers; the timeline then holds inhibitor rows only", async () => {
  const h = inhibHarness({ timers_v1: "0", inhibitors_v1: "1" });
  try {
    await settle();
    h.live(h.stamp(dragonSr(h)));
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
    assert.match(axisText(h), /0:50 INHIBITOR BLUE BOT/);
    assert.match(axisText(h), /1:40 INHIBITOR RED TOP/);
    assert.doesNotMatch(axisText(h), /DRACHE/);
    // Beide Schalter aus: Zeitachse und Layer leer.
    h.setValue("inhibitors_v1", "0");
    assert.deepEqual(layerLabels(h), []);
    assert.equal(h.$("#timers").hidden, true);
    // Ein fehlender Inhibitor-Schalter bedeutet an, auch bei timers_v1 = 0.
    h.setValue("inhibitors_v1", null);
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
  } finally { h.close(); }
});

test("timers and inhibitors holds act per row group on the shared timeline panel", async () => {
  const hold = JSON.stringify({ timers: { mode: "hold", key: "Tab" }, inhibitors: { mode: "hold", key: "X" } });
  const h = inhibHarness({ overlayHold_v1: hold });
  try {
    await settle();
    h.live(h.stamp(dragonSr(h)));
    const key = (name, down) => h.emit("global-key", { key: name, down });
    // (i) keine Taste: Panel hold-versteckt, nichts sichtbar.
    assert.equal(h.$("#timers").hasAttribute("data-holdhidden"), true);
    assert.deepEqual(layerLabels(h), []);
    assert.equal(axisText(h), "");
    // (ii) nur X: Inhibitorzeilen und Layer, keine Drachenzeile.
    key("X", true);
    assert.equal(h.$("#timers").hasAttribute("data-holdhidden"), false);
    assert.match(axisText(h), /0:50 INHIBITOR BLUE BOT/);
    assert.match(axisText(h), /1:40 INHIBITOR RED TOP/);
    assert.doesNotMatch(axisText(h), /DRACHE/);
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
    // (iii) X los: sofort leer, ohne neuen Live-Tick.
    key("X", false);
    assert.equal(axisText(h), "");
    assert.deepEqual(layerLabels(h), []);
    assert.equal(h.$("#timers").hasAttribute("data-holdhidden"), true);
    // (iv) nur Tab: Drachenzeile, keine Inhibitoren.
    key("Tab", true);
    assert.equal(h.$("#timers").hasAttribute("data-holdhidden"), false);
    assert.match(axisText(h), /4:10 DRACHE/);
    assert.doesNotMatch(axisText(h), /INHIBITOR/);
    assert.deepEqual(layerLabels(h), []);
    // (v) Tab los: Drachenzeile sofort weg.
    key("Tab", false);
    assert.doesNotMatch(axisText(h), /DRACHE/);
    assert.equal(h.$("#timers").hasAttribute("data-holdhidden"), true);
    // (vi) beide gedrückt: beide Gruppen.
    key("Tab", true); key("X", true);
    assert.match(axisText(h), /4:10 DRACHE/);
    assert.match(axisText(h), /0:50 INHIBITOR BLUE BOT/);
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
  } finally { h.close(); }
});

test("timers hold always with a separate inhibitor hold shows inhibitor numbers only while X is held", async () => {
  const hold = JSON.stringify({ timers: { mode: "always", key: "Tab" }, inhibitors: { mode: "hold", key: "X" } });
  const h = inhibHarness({ overlayHold_v1: hold });
  try {
    await settle();
    h.live(h.stamp(dragonSr(h)));
    assert.match(axisText(h), /4:10 DRACHE/);
    assert.doesNotMatch(axisText(h), /INHIBITOR/);
    assert.deepEqual(layerLabels(h), []);
    h.emit("global-key", { key: "X", down: true });
    assert.match(axisText(h), /4:10 DRACHE/);
    assert.match(axisText(h), /INHIBITOR/);
    assert.deepEqual(layerLabels(h), ["CHAOS:top=1:40", "ORDER:bot=0:50"]);
    h.emit("global-key", { key: "X", down: false });
    assert.match(axisText(h), /4:10 DRACHE/);
    assert.doesNotMatch(axisText(h), /INHIBITOR/);
    assert.deepEqual(layerLabels(h), []);
  } finally { h.close(); }
});

test("the inhibitors hold has no DOM panel: no element, no move placeholder", async () => {
  const h = inhibHarness();
  try {
    await settle();
    assert.equal(h.$("#inhibitors"), null);
    h.emit("move-mode", { on: true });
    assert.equal(h.$("#inhibitors"), null);
    assert.equal(h.$$("[data-placeholder]").some((node) => node.id === "inhibitors"), false);
    assert.ok(h.$("#timers .op-move-hint"), "the timers panel keeps its own placeholder");
    h.emit("move-mode", { on: false });
    assert.equal(h.$("#inhibitors"), null);
  } finally { h.close(); }
});

// ---------------------------------------------------------------------------
// 4. Heilrelikt
function relicHarness(options = {}) {
  return boot({ ...options, storage: { overlayHold_v1: always("timers"), ...(options.storage || {}) } });
}
const healLabels = (h) => h.$$("#aram-heal-timers .aram-heal-timer").map((n) => `${n.dataset.relicId}=${n.textContent}`);

test("relic listener first; newer event beats older getter; terminal revision blocks late ones; duplicates renew nothing", async () => {
  let resolveGetter;
  const h = relicHarness({ relicGetter: () => new Promise((resolve) => { resolveGetter = resolve; }) });
  try {
    await settle();
    const listenIndex = 0;
    assert.ok(h.count("get_relic_timers_snapshot") === 1, "getter after listener");
    h.live(h.stamp(h.fx.w2.relicLive()));
    h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 8, observedAtUnixMs: h.clock.wall }));
    assert.deepEqual(healLabels(h), ["heal:1=53"]);
    resolveGetter(h.fx.w2.relicSnapshot({ revision: 7, relics: h.fx.w2.relicRows("unknown"), observedAtUnixMs: h.clock.wall }));
    await settle();
    assert.deepEqual(healLabels(h), ["heal:1=53"], "older getter answer never overlays the newer event");
    h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 9, status: "off", sessionKey: null, relics: h.fx.w2.relicDefault().relics, observedAtUnixMs: null }));
    assert.deepEqual(healLabels(h), []);
    h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 8, observedAtUnixMs: h.clock.wall }));
    assert.deepEqual(healLabels(h), [], "late revision 8 is blocked by off revision 9");
    // Duplikat erneuert kein Eingangsalter.
    const ten = h.fx.w2.relicSnapshot({ revision: 10, observedAtUnixMs: h.clock.wall });
    h.emit("relic-timers", ten);
    assert.deepEqual(healLabels(h), ["heal:1=53"]);
    h.advance(1000);
    h.live(h.stamp(h.fx.w2.relicLive()));
    h.emit("relic-timers", JSON.parse(JSON.stringify(ten)));
    h.advance(201);
    assert.deepEqual(healLabels(h), [], "relic stream expires at 1201 ms although live is fresh");
    // Höhere Revision mit alter, zukünftiger oder fehlender Epochzeit bleibt unsichtbar.
    h.live(h.stamp(h.fx.w2.relicLive()));
    for (const [revision, observedAtUnixMs] of [[11, h.fx.w2.STALE_OBSERVED_AT_UNIX_MS], [12, h.clock.wall + 5], [13, null]]) {
      h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision, observedAtUnixMs }));
      assert.deepEqual(healLabels(h), [], String(observedAtUnixMs));
    }
    // Ungültige Shapes werden nicht angenommen.
    h.emit("relic-timers", { ...h.fx.w2.relicSnapshot({ revision: 20 }), extra: true });
    h.emit("relic-timers", { ...h.fx.w2.relicSnapshot({ revision: 21 }), schemaVersion: 2 });
    h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 14, observedAtUnixMs: h.clock.wall }));
    assert.deepEqual(healLabels(h), ["heal:1=53"], "rejected shapes did not raise the highwater");
    void listenIndex;
  } finally { h.close(); }
});

test("heal relics follow only the timers hold: Tab shows them, the inhibitors key alone never does", async () => {
  const hold = JSON.stringify({ timers: { mode: "hold", key: "Tab" }, inhibitors: { mode: "hold", key: "X" } });
  const h = relicHarness({ storage: { overlayHold_v1: hold } });
  try {
    await settle();
    h.live(h.stamp(h.fx.w2.relicLive()));
    h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 1, observedAtUnixMs: h.clock.wall }));
    assert.deepEqual(healLabels(h), [], "no key held");
    h.emit("global-key", { key: "X", down: true });
    assert.deepEqual(healLabels(h), [], "inhibitors key alone");
    h.emit("global-key", { key: "Tab", down: true });
    assert.deepEqual(healLabels(h), ["heal:1=53"], "timers key");
    h.emit("global-key", { key: "Tab", down: false });
    assert.deepEqual(healLabels(h), [], "timers key released while X stays down");
  } finally { h.close(); }
});

test("heal numbers need same session, tracking, fresh live+relic, foreground, master, timers hold and no move — not timers_v1", async () => {
  const h = relicHarness({ storage: { timers_v1: "0", inhibitors_v1: "0" } });
  try {
    await settle();
    let revision = 1;
    const show = (o = {}) => {
      h.live(h.stamp(h.fx.w2.relicLive(o.live)));
      h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: revision++, observedAtUnixMs: h.clock.wall, ...(o.relic || {}) }));
    };
    show();
    assert.deepEqual(healLabels(h), ["heal:1=53"], "timers_v1 off does not disable heal");
    const span = h.$("#aram-heal-timers .aram-heal-timer");
    assert.equal(span.dataset.source, "capture");
    assert.equal(span.dataset.assumption, "wiki-beam-2.5s");
    // Pausierte Spieluhr zählt lokal nicht weiter.
    h.advance(900); assert.deepEqual(healLabels(h), ["heal:1=53"]);
    for (const [name, o] of [
      ["unknown", { relic: { relics: h.fx.w2.relicRows("unknown") } }],
      ["other session", { relic: { sessionKey: "other" } }],
      ["off", { relic: { status: "off" } }],
      ["foreground", { live: { hud: { gameForeground: false } } }],
      ["mapNumber null", { live: { mapNumber: null } }],
      ["mapNumber string", { live: { mapNumber: "12" } }],
      ["mapId mismatch", { live: { mapId: 11 } }],
      ["queue", { live: { queueId: 400 } }],
    ]) {
      show(); assert.equal(healLabels(h).length, 1, `positive before ${name}`);
      show(o); assert.deepEqual(healLabels(h), [], name);
    }
    show();
    h.emit("move-mode", { on: true }); assert.deepEqual(healLabels(h), [], "move");
    h.emit("move-mode", { on: false }); show(); assert.equal(healLabels(h).length, 1);
    h.setValue("overlayHold_v1", JSON.stringify({ timers: { mode: "hold", key: "X" } }));
    assert.deepEqual(healLabels(h), [], "timers hold hides heal");
    h.emit("global-key", { key: "X", down: true }); assert.equal(healLabels(h).length, 1, "same timers hold shows heal");
    h.emit("overlay-control", { enabled: false, revision: 7 }); assert.deepEqual(healLabels(h), [], "master off");
    // Masteraus leert gedrückte Tasten; danach muss die Holdtaste erneut kommen.
    h.emit("overlay-control", { enabled: true, revision: 8 }); show(); assert.deepEqual(healLabels(h), []);
    h.emit("global-key", { key: "X", down: true }); assert.equal(healLabels(h).length, 1);
    // Live-Strom allein verlängert die Relikt-Evidenz nicht und umgekehrt.
    h.advance(1000); h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: revision++, observedAtUnixMs: h.clock.wall }));
    h.advance(201); assert.deepEqual(healLabels(h), [], "stale live removes heal although relic is fresh");
    h.setHidden(true); show(); assert.deepEqual(healLabels(h), [], "document hidden");
  } finally { h.close(); }
});

test("pagehide disposes the relic consumer; late listener and getter stay silent", async () => {
  const h = relicHarness({ gateRelicListen: true });
  try {
    await settle();
    h.w.dispatchEvent(new h.w.Event("pagehide"));
    h.openRelicListen(); await settle();
    assert.ok(h.unlistened.includes("relic-timers"), "late registration is disposed");
    assert.equal(h.count("get_relic_timers_snapshot"), 0, "no hydration after pagehide");
    h.live(h.stamp(h.fx.w2.relicLive()));
    h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 3, observedAtUnixMs: h.clock.wall }));
    assert.deepEqual(healLabels(h), []);
  } finally { h.w.close(); }
});

// ---------------------------------------------------------------------------
// 5. Geometrie: Desktoptranslation genau einmal, DPI genau einmal, kein +12
for (const dpr of [1, 1.5, 2]) {
  test(`negative monitor origin with DPI ${dpr}: host translation only, feature coordinates from MinimapGeometry`, async () => {
    const origin = { x: -2560, y: -200 };
    const h = relicHarness({ origin, dpr });
    try {
      await settle();
      const payload = h.stamp(h.fx.w2.relicLive({ hud: { gameClientRectPx: { x: -2560, y: 0, width: 2560, height: 1440 } } }));
      h.live(payload);
      h.emit("relic-timers", h.fx.w2.relicSnapshot({ revision: 2, observedAtUnixMs: h.clock.wall }));
      const host = h.$("#aram-heal-timers");
      assert.equal(parseFloat(host.style.left), (-2560 - origin.x) / dpr);
      assert.equal(parseFloat(host.style.top), (0 - origin.y) / dpr);
      assert.equal(parseFloat(host.style.width), 2560 / dpr);
      const geometry = h.w.MinimapGeometry.resolveGeometry(payload, {}, { dpi: dpr });
      assert.equal(geometry.source, "measured");
      const anchor = geometry.anchors["heal:1"];
      const span = h.$('#aram-heal-timers [data-relic-id="heal:1"]');
      assert.equal(parseFloat(span.style.left), geometry.css.x + anchor.x * geometry.css.width, "no +12, no second DPI division");
      assert.equal(parseFloat(span.style.top), geometry.css.y + anchor.y * geometry.css.height);
      // Gespeicherter Nutzerpunkt hat Vorrang; fehlender Punkt erzeugt keine Zahl.
      const key = h.w.MinimapGeometry.layoutKey(payload);
      h.setValue("minimapCalibration_v1", JSON.stringify({ [key]: { rect: { x: 2100, y: 1000, width: 400, height: 400 }, anchors: { "heal:1": { x: 0.25, y: 0.75 } } } }));
      const user = h.w.MinimapGeometry.resolveGeometry(payload, JSON.parse(h.values.get("minimapCalibration_v1")), { dpi: dpr });
      assert.equal(parseFloat(h.$('#aram-heal-timers [data-relic-id="heal:1"]').style.left), user.css.x + 0.25 * user.css.width);
      h.setValue("minimapCalibration_v1", JSON.stringify({ [key]: { rect: { x: 2100, y: 1000, width: 400, height: 400 }, anchors: {} } }));
      assert.deepEqual(healLabels(h), [], "missing user point → no number");
    } finally { h.close(); }
  });
}

test("Map11 formula draws new inhibitors only; legacy objectives/manual camps and native frames get no new numbers", async () => {
  const h = inhibHarness();
  try {
    await settle();
    const baron = { id: 10, name: "BaronKill", time: 800, dragon: "", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null };
    const payload = { ...h.stamp(h.fx.w2.inhibSr({ events: [...h.fx.w2.inhibSrEvents(), baron] })), evidenceBinding: { token: "native-1" } };
    h.live(payload);
    assert.equal(h.w.MinimapGeometry.resolveGeometry(payload, {}, { dpi: 1 }).source, "formula");
    assert.equal(layerLabels(h).length, 2);
    assert.equal(h.$$("#minimap-timers .minimap-timer").length, 0, "formula grants no legacy baron marker");
    const frames = h.calls.filter((c) => c.command === "publish_native_overlay_minimap");
    for (const frame of frames) {
      assert.deepEqual(frame.args.frame.evidenceBinding, { token: "native-1" });
      for (const marker of frame.args.frame.markers) {
        assert.ok(!["inhibitor", "heal"].includes(marker.kind));
        assert.ok(["live", "manual"].includes(marker.source));
      }
    }
  } finally { h.close(); }
});

// ---------------------------------------------------------------------------
// 6. Augment-Badges ausschließlich über AugmentSelection.renderBadge
test("augment badges redraw on PR-only, tier-id-only, mode and language changes; unrated has no plate", async () => {
  const h = boot({ storage: { mayhemTier_v1: "1" } });
  try {
    await settle();
    const layer = h.$("#augment-badges");
    let revision = 10;
    const send = (mutate = () => {}, generation = 1, mode = "arena") => {
      const snapshot = h.fx.augmentSelectionSnapshot(revision++, "visible", mode, generation);
      mutate(snapshot);
      h.emit("augment-selection", snapshot);
    };
    send();
    await settle();
    assert.equal(layer.hidden, false);
    const values = () => h.$$("#augment-badges .aug-badge-pick-rate-value").map((n) => `${n.textContent}|${n.style.color}`);
    const first = values();
    assert.deepEqual(first.map((v) => v.split("|")[0]), ["9.59%", "9.59%"]);
    send((s) => { s.choices[0].rating.pickRate = 0.2; });
    assert.equal(values()[0].split("|")[0], "20.00%", "PR-only change redraws");
    send((s) => { s.choices[0].rating.pickRate = 0.2; s.choices[0].rating.tierId = 4; });
    assert.notEqual(values()[0].split("|")[1], first[0].split("|")[1], "tier-id-only change recolours");
    h.setValue("uiLang_v1", "de");
    assert.match(h.$("#augment-badges .aug-badge-pick-rate-label").textContent, /Pickrate/);
    // Unbewertet: kein Badge, keine Platte.
    send((s) => { s.choices[1].rating = null; });
    assert.equal(h.$$("#augment-badges .aug-badge").length, 2);
    assert.equal(h.$("#augment-badges .unrated"), null);
    assert.equal(layer.textContent.includes("–"), false);
    // Moduswechsel (neue Generation, Mayhem): ohne Pickrate.
    send(() => {}, 2, "mayhem");
    assert.equal(h.$$("#augment-badges .aug-badge-pick-rate").length, 0);
    assert.ok(h.$$("#augment-badges .aug-badge").every((b) => b.dataset.mode === "mayhem"));
    // Alt-Tab und verstecktes Fenster blenden aus, ohne leere Platte.
    send((s) => { s.gameForeground = false; }, 2, "mayhem");
    assert.equal(layer.hidden, true);
    assert.equal(layer.childElementCount, 0);
    send(() => {}, 2, "mayhem");
    assert.equal(layer.hidden, false);
    h.setHidden(true); await settle(); // Sichtbarkeitswechsel liest den Ursprung asynchron neu
    assert.equal(layer.hidden, true);
    // Alle Choices unbewertet: Host hidden ohne Kinder.
    h.setHidden(false); await settle();
    send((s) => s.choices.forEach((c) => { c.rating = null; }), 2, "mayhem");
    assert.equal(layer.childElementCount, 0);
    assert.equal(layer.hidden, true);
  } finally { h.close(); }
});
