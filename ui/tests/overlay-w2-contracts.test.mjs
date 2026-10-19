// T2.9: Boot-/Asset-/Registry-/I18N-/Transportverträge. Bootketten werden über
// den echten Bootloader (storage.js im vm) und den echten Standalone-Generator
// (Ausgabe abgefangen, keine Artefakte) geprüft; Mocks werden tatsächlich aufgerufen.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createContext, runInContext } from "node:vm";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { JSDOM } from "jsdom";

const repo = fileURLToPath(new URL("../../", import.meta.url));
const read = (rel) => readFileSync(new URL(`../../${rel}`, import.meta.url), "utf8");
const settle = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); };

// Echtes storage.js: gibt die Reihenfolge geladener Skripte und den Mountpunkt zurück.
async function bootOrder(entry) {
  const events = [];
  let sandbox;
  const host = {};
  sandbox = {
    document: {
      currentScript: { dataset: { entry } },
      body: { appendChild(script) {
        events.push(script.src);
        if (script.src === "overlay-cards.js") sandbox.OverlayCards = { mount: (target) => events.push(target === host ? "<mount>" : "<wrong>") };
        queueMicrotask(() => script.onload());
      } },
      createElement: () => ({}),
      getElementById: (id) => (id === "overlay-cards-host" ? host : null),
    },
    console, Event, EventTarget, setTimeout: () => 0, clearTimeout() {},
    localStorage: { length: 0, key: () => null, getItem: () => null, removeItem() {} },
    __TAURI__: { core: { invoke: async () => ({}) }, event: { listen: async () => () => {} } },
  };
  sandbox.window = sandbox;
  runInContext(read("ui/storage.js"), createContext(sandbox));
  for (let i = 0; i < 120; i++) await Promise.resolve();
  return events;
}

// Echter Standalone-Generator in einem Kindprozess. fs.writeFileSync wird dort
// abgefangen: es entstehen keine Artefakte, die Ausgabe kommt als JSON zurück.
function standaloneOrder() {
  const generator = new URL("../../scripts/build-standalone.mjs", import.meta.url).href;
  const script = `
    import fs from "node:fs";
    const out = {};
    fs.writeFileSync = (file, data) => { out[String(file).split(/[\\\\/]/).pop()] = String(data); };
    console.log = () => {};
    process.argv = [process.argv[0], "build-standalone.mjs"];
    await import(${JSON.stringify(generator)});
    process.stdout.write(JSON.stringify(out));
  `;
  return JSON.parse(execFileSync(process.execPath, ["--input-type=module", "-e", script], { cwd: repo, encoding: "utf8", maxBuffer: 512 * 1024 * 1024 }));
}
// Reihenfolge eindeutiger Kopfkommentare je ui/-Quelle in der Einzeldatei.
function inlineOrder(htmlText, names) {
  const at = names.map((name) => [name, htmlText.indexOf(read(`ui/${name}`).slice(0, 160))]);
  for (const [name, index] of at) assert.ok(index >= 0, `${name} inlined`);
  return at.sort((a, b) => a[1] - b[1]).map(([name]) => name);
}

const OVERLAY_TAIL = ["dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js", "minimap-timers.js",
  "item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "jungle-tracker.js", "overlay.js"];
// W3 (T3.5): jungle-route.js ist wie die W2-Renderer ausschließlich Overlay.
const RENDERERS = ["item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js"];

test("real boot chains: overlay order, main keeps the synchronous card mount before loading-view, loadscreen unchanged", async () => {
  const overlay = await bootOrder("overlay");
  assert.deepEqual(overlay.slice(0, 3), ["shared.js", "theme.js", "i18n.js"]);
  assert.deepEqual(overlay.slice(3), OVERLAY_TAIL);
  const main = await bootOrder("main");
  assert.equal(main[main.indexOf("overlay-cards.js") + 1], "<mount>");
  assert.ok(main.indexOf("<mount>") < main.indexOf("loading-view.js"));
  assert.ok(main.indexOf("minimap-geometry.js") < main.indexOf("minimap-timers.js"));
  for (const renderer of RENDERERS) assert.equal(main.includes(renderer), false, `${renderer} is overlay-only`);
  assert.deepEqual(await bootOrder("loadscreen"), ["shared.js", "i18n.js", "dom.js", "overlay-control.js", "loadscreen.js"]);
  for (const list of [overlay, main]) assert.equal(new Set(list).size, list.length, "no duplicate scripts");
});

test("standalone build inlines the same order, item-diff.css and exactly one card mount", () => {
  const out = standaloneOrder();
  const overlay = out["lolcompanion_overlay.html"], main = out["lolcompanion_app.html"], loadscreen = out["lolcompanion_loadscreen.html"];
  assert.deepEqual(inlineOrder(overlay, OVERLAY_TAIL), OVERLAY_TAIL);
  assert.ok(overlay.includes(read("ui/item-diff.css").slice(0, 200)), "item-diff.css inlined into overlay");
  assert.equal(overlay.includes('href="item-diff.css"'), false);
  assert.ok(overlay.includes(read("ui/jungle-route.css").slice(0, 200)), "jungle-route.css inlined into overlay");
  assert.equal(overlay.includes('href="jungle-route.css"'), false);
  assert.equal(main.includes(read("ui/jungle-route.css").slice(0, 200)), false, "main draws no route");
  assert.deepEqual(inlineOrder(main, ["overlay-cards.js", "loading-view.js", "minimap-geometry.js", "minimap-timers.js", "main.js"]),
    ["overlay-cards.js", "loading-view.js", "minimap-geometry.js", "minimap-timers.js", "main.js"]);
  // Genau ein eigener Inline-Mount-Tag (storage.js trägt den Aufruf nur in boot()).
  const mountTag = '<' + 'script>\nwindow.OverlayCards.mount(document.getElementById("overlay-cards-host"));\n</' + 'script>';
  assert.equal(main.split(mountTag).length - 1, 1);
  const mountAt = main.indexOf(mountTag);
  assert.ok(main.indexOf(read("ui/overlay-cards.js").slice(0, 160)) < mountAt && mountAt < main.indexOf(read("ui/loading-view.js").slice(0, 160)));
  for (const renderer of RENDERERS) assert.equal(main.includes(read(`ui/${renderer}`).slice(0, 160)), false, renderer);
  assert.equal(loadscreen.includes(read("ui/minimap-geometry.js").slice(0, 160)), false);
  // Der Quell-Hash deckt alle neuen Eingaben: jede Quelldatei ist inline enthalten.
  for (const name of ["minimap-geometry.js", ...RENDERERS]) assert.ok(overlay.includes(read(`ui/${name}`).slice(0, 160)), name);
});

test("overlay.html: one host each, item-diff stylesheet, no dead unrated/ivrow CSS", () => {
  const doc = new JSDOM(read("ui/overlay.html")).window.document;
  for (const id of ["wards", "inhibitor-timers", "aram-heal-timers", "itemdiff", "augment-badges", "jungle-route", "jungle-route-minimap"]) assert.equal(doc.querySelectorAll(`#${id}`).length, 1, id);
  assert.equal(doc.getElementById("jungle-route").hidden, true);
  assert.equal(doc.getElementById("jungle-route-minimap").hidden, true);
  assert.equal(doc.getElementById("jungle-route-minimap").getAttribute("aria-hidden"), "true");
  assert.equal(doc.querySelectorAll('link[rel="stylesheet"][href="jungle-route.css"]').length, 1);
  assert.equal(doc.getElementById("wards").className, "opanel");
  for (const id of ["inhibitor-timers", "aram-heal-timers"]) {
    const host = doc.getElementById(id);
    assert.equal(host.getAttribute("aria-hidden"), "true"); assert.equal(host.hidden, true);
    assert.equal(host.classList.contains("minimap-timer"), false);
  }
  assert.equal(doc.querySelectorAll('link[rel="stylesheet"][href="item-diff.css"]').length, 1);
  const css = [...doc.querySelectorAll("style")].map((s) => s.textContent).join("\n");
  assert.equal(css.includes(".aug-badge.unrated"), false);
  assert.equal(css.includes(".ivrow"), false);
  const ids = [...doc.querySelectorAll("[id]")].map((n) => n.id);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal((read("ui/overlay.html").match(/<script/g) || []).length, 1, "only the bootloader script tag");
});

// shared.js + i18n.js im JSDOM.
function shared(values = new Map()) {
  const dom = new JSDOM("<!doctype html><body></body>", { runScripts: "outside-only" });
  const w = dom.window;
  w.AppStorage = { getItem: (k) => values.get(k) ?? null, setItem: (k, v) => values.set(k, String(v)), addEventListener() {}, removeEventListener() {} };
  runInContext(read("ui/shared.js") + "\nwindow.LolData = LolData;", dom.getInternalVMContext());
  runInContext(read("ui/i18n.js") + "\nwindow.I18N = I18N;", dom.getInternalVMContext());
  return { w, values };
}

test("registry has exactly one wards entry after itemdiff; wards_v1 defaults off and broken values stay off", () => {
  const { w, values } = shared();
  const ids = w.LolData.OVERLAY_PANELS.map((p) => p.id);
  // W3 (T3.5) hängt genau die eigene Route nach den W2-Panels an; T5.1 ergänzt den
  // reinen Hold-Eintrag der Inhibitoren (acht Einträge).
  assert.deepEqual([...ids], ["panel", "skills", "itemdiff", "wards", "timers", "inhibitors", "jungler", "jungle-route"]);
  assert.deepEqual({ ...w.LolData.OVERLAY_PANELS[3] }, { id: "wards", nameKey: "overlay.panel.wards" });
  assert.equal(w.LolData.getWardsEnabled(), false);
  for (const broken of ["", "true", "on", "0", "2"]) { values.set("wards_v1", broken); assert.equal(w.LolData.getWardsEnabled(), false, broken); }
  w.LolData.setWardsEnabled(true); assert.equal(values.get("wards_v1"), "1"); assert.equal(w.LolData.getWardsEnabled(), true);
  w.LolData.setWardsEnabled(false); assert.equal(values.get("wards_v1"), "0");
  assert.deepEqual({ ...w.LolData.holdConfigFor({}, "wards") }, { mode: "hold", key: "Tab" });
  assert.equal(ids.includes("aram-heal"), false, "heal has no panel, position or hold of its own");
  // Inhibitor: Hold-Registry ohne verschiebbares DOM-Panel (movable:false).
  assert.deepEqual({ ...w.LolData.OVERLAY_PANELS[5] }, { id: "inhibitors", nameKey: "overlay.panel.inhibitors", movable: false });
  assert.deepEqual([...w.LolData.OVERLAY_PANELS.filter((p) => p.movable === false).map((p) => p.id)], ["inhibitors"]);
  assert.deepEqual({ ...w.LolData.holdConfigFor({}, "inhibitors") }, { mode: "hold", key: "Tab" });
  // Der Getter liest nur inhibitors_v1 und fällt nie auf timers_v1 zurück.
  values.clear();
  assert.equal(w.LolData.getInhibitorsEnabled(), true);
  values.set("timers_v1", "0");
  assert.equal(w.LolData.getInhibitorsEnabled(), true);
  values.delete("timers_v1");
  for (const [stored, expected] of [["0", false], ["1", true], ["x", true]]) {
    values.set("inhibitors_v1", stored);
    assert.equal(w.LolData.getInhibitorsEnabled(), expected, stored);
  }
  w.LolData.setInhibitorsEnabled(false); assert.equal(values.get("inhibitors_v1"), "0");
  w.LolData.setInhibitorsEnabled(true); assert.equal(values.get("inhibitors_v1"), "1");
});

test("every W2 i18n key exists in en/de/es/ko and reason codes never leak raw", () => {
  const { w } = shared();
  const keys = [
    "overlay.panel.wards", "overlay.panel.inhibitors", "overlay.inhibitors.limitations", "overlay.wards.hint", "overlay.wards.limitations", "overlay.wards.untrackable", "overlay.wards.unknown", "overlay.wards.used",
    ...["ally", "enemy", "value", "difference", "kills", "incomplete", "unknown", "missingData", "emptySlot", "trinket"].map((k) => `overlay.itemdiff.${k}`),
    "overlay.augments.pickRate", "overlay.panel.aramHeal", "relic.enable", "relic.enableHint", "relic.assumption", "relic.holdHint", "relic.calibrate",
    ...["off", "waiting", "needs_calibration", "tracking", "unavailable"].map((k) => `relic.status.${k}`),
    ...["context", "calibrationRead", "geometry", "foreground", "capture", "stale", "clock", "platform", "master", "live", "unknown"].map((k) => `relic.reason.${k}`),
    "overlay.timer.lane.top", "overlay.timer.lane.mid", "overlay.timer.lane.bot", "minimap.help",
    ...["wardsDescription", "wardsIllustration", "inhibitorsDescription", "inhibitorsIllustration", "relicDescription", "relicIllustration"].map((k) => `settings.overlay.cards.${k}`),
  ];
  for (const key of keys) for (const lang of ["en", "de", "es", "ko"]) assert.ok(w.I18N.DICT[key]?.[lang]?.trim(), `${key}:${lang}`);
  assert.deepEqual(["en", "de", "es", "ko"].map((l) => w.I18N.DICT["overlay.augments.pickRate"][l]), ["Pick Rate", "Pickrate", "Selección", "선택률"]);
  assert.ok(w.I18N.DICT["overlay.augments.badgeUnrated"], "badgeUnrated stays for other views");
  // Keine Anleitung zu manuellen Reliktstarts mehr: nur Jungle-Camps sind manuell.
  assert.match(w.I18N.DICT["minimap.help"].en, /Only jungle camps can be started manually/);
  assert.match(w.I18N.DICT["minimap.help"].de, /Nur Jungle-Camps lassen sich manuell starten/);
  for (const lang of ["en", "de", "es", "ko"]) assert.doesNotMatch(w.I18N.DICT["minimap.help"][lang], /click Start or their marker|mit Start oder/);
});

// ---- Mocks tatsächlich aufrufen -------------------------------------------
function previewMock({ storage = {} } = {}) {
  const dom = new JSDOM("<!doctype html><body></body>", { runScripts: "outside-only", url: "http://localhost/overlay.html?preview=overlay-w2-items" });
  const w = dom.window;
  w.structuredClone = structuredClone;
  w.fetch = async () => { throw new Error("no network in contract tests"); };
  const run = (code) => runInContext(code, dom.getInternalVMContext());
  run(read("tools/preview/fixtures.js"));
  run(read("tools/preview/mock-bootstrap.js"));
  for (const [k, v] of Object.entries(storage)) w.previewRuntime.invoke("storage_set", { key: k, value: v });
  return w;
}
function standaloneMock() {
  const listeners = new Map();
  const context = createContext({
    window: { addEventListener() {}, open() { return null; } }, localStorage: { getItem: () => null, setItem() {} },
    location: { search: "" }, URLSearchParams, console, Date, structuredClone, setTimeout() {}, setInterval() {},
    LolData: { version: null, loadMeta() {} },
  });
  runInContext(read("tools/standalone/backend.js"), context);
  const tauri = context.window.__TAURI__;
  return { invoke: tauri.core.invoke, listen: tauri.event.listen, listeners };
}
const DEFAULT_RELICS = ["heal:1", "heal:2", "heal:3", "heal:4"].map((id) => ({ id, state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null }));
const shape = (s) => Object.keys(s).sort().join();
const SNAPSHOT_KEYS = ["schemaVersion", "sessionKey", "revision", "status", "reason", "relics", "observedAtUnixMs"].sort().join();

for (const [name, make] of [["preview", () => { const w = previewMock(); return { invoke: w.previewRuntime.invoke, listen: w.__TAURI__.event.listen, runtime: w.previewRuntime }; }], ["standalone", standaloneMock]]) {
  test(`${name} relic responders: default off, setter true/false, invalid argument, events and persistence`, async () => {
    const mock = make();
    const relicEvents = [], storageEvents = [];
    await mock.listen("relic-timers", (e) => relicEvents.push(e.payload));
    await mock.listen("app-storage-changed", (e) => storageEvents.push(e.payload));
    const initial = JSON.parse(JSON.stringify(await mock.invoke("get_relic_timers_snapshot")));
    assert.deepEqual(initial, { schemaVersion: 1, sessionKey: null, revision: 0, status: "off", reason: null, relics: DEFAULT_RELICS, observedAtUnixMs: null });
    await assert.rejects(mock.invoke("set_relic_tracker_enabled", { enabled: "true" }), /Invalid relic tracker state/);
    await assert.rejects(mock.invoke("set_relic_tracker_enabled", {}), /Invalid relic tracker state/);
    assert.equal(storageEvents.length, 0, "invalid argument persists nothing");
    const on = JSON.parse(JSON.stringify(await mock.invoke("set_relic_tracker_enabled", { enabled: true })));
    assert.equal(shape(on), SNAPSHOT_KEYS);
    assert.ok(["waiting", "tracking", "needs_calibration", "unavailable"].includes(on.status));
    const off = JSON.parse(JSON.stringify(await mock.invoke("set_relic_tracker_enabled", { enabled: false })));
    assert.equal(off.status, "off"); assert.equal(off.sessionKey, null);
    assert.equal(on.revision, 1); assert.equal(on.status, "waiting");
    assert.equal(off.revision, 2);
    assert.deepEqual(off.relics, DEFAULT_RELICS);
    assert.deepEqual(storageEvents.map((e) => [e.key, e.value]), [["relicTracker_v1", '{"enabled":true}'], ["relicTracker_v1", '{"enabled":false}']]);
    assert.deepEqual(JSON.parse(JSON.stringify(relicEvents.at(-1))), off, "setter answer equals the published event");
    assert.deepEqual(JSON.parse(JSON.stringify(await mock.invoke("get_relic_timers_snapshot"))), off, "getter is side-effect free");
  });
}

test("preview relic failure/delay controls provoke reject, rollback and getter races", async () => {
  const w = previewMock();
  const rt = w.previewRuntime;
  const events = [];
  await w.__TAURI__.event.listen("relic-timers", (e) => events.push(e.payload));
  const before = JSON.parse(JSON.stringify(await rt.invoke("get_relic_timers_snapshot")));
  rt.setCommandFailure("set_relic_tracker_enabled", "disk full");
  await assert.rejects(rt.invoke("set_relic_tracker_enabled", { enabled: !(before.status !== "off") }), /disk full/);
  assert.deepEqual(JSON.parse(JSON.stringify(await rt.invoke("get_relic_timers_snapshot"))), before, "rejected setter keeps the old state");
  assert.equal(events.length, 0);
  rt.setCommandFailure("set_relic_tracker_enabled", null);
  // Getter mit Verzögerung: ein Event mit höherer Revision kann zuerst ankommen.
  rt.setCommandDelay("get_relic_timers_snapshot", 5);
  const getter = rt.invoke("get_relic_timers_snapshot");
  const pushed = rt.relic.set(w.__LOLCOMPANION_PREVIEW_FIXTURES__.w2.relicSnapshot({ revision: before.revision + 5 }));
  const late = await getter;
  assert.ok(late.revision < pushed.revision, "delayed getter returns the older snapshot read before the event");
  assert.equal(events.at(-1).revision, pushed.revision);
});

test("fixtures: W2 scenarios exist with raw numeric mapNumber, fresh observedAt and synthetic relic snapshots only", () => {
  const dom = new JSDOM("<!doctype html><body></body>", { runScripts: "outside-only" });
  runInContext(read("tools/preview/fixtures.js"), dom.getInternalVMContext());
  const fx = dom.window.__LOLCOMPANION_PREVIEW_FIXTURES__;
  for (const name of ["overlay-w2-items", "overlay-w2-wards", "overlay-w2-inhib-sr", "overlay-w2-inhib-aram", "overlay-w2-relic", "overlay-w2-relic-unknown", "overlay-w2-relic-stale"]) {
    const entries = fx.scenarios[name];
    assert.ok(entries, name);
    const liveEntry = entries.find(([event]) => event === "live");
    const live = typeof liveEntry[1] === "function" ? liveEntry[1]({ nowMs: 123 }) : liveEntry[1];
    assert.equal(typeof live.mapNumber, "number"); assert.equal(live.mapNumber, live.mapId);
    assert.ok(live.gameId > 0 && live.sessionKey); assert.equal(live.observedAtUnixMs, 123);
    assert.equal(live.hud.gameForeground, true); assert.equal(live.mapTerrain, "Default");
    for (const [event, payload] of entries.filter(([e]) => e === "relic-timers")) {
      const snapshot = payload({ nowMs: 123, revision: 4 });
      assert.equal(shape(snapshot), SNAPSHOT_KEYS, event);
      assert.equal(snapshot.relics.length, 4);
    }
  }
  const countdown = fx.w2.relicSnapshot();
  assert.deepEqual({ ...countdown.relics[0] }, { id: "heal:1", state: "absent", pickupGameTime: 110, nextSpawnGameTime: 202.5, assumption: "wiki-beam-2.5s" });
  const arena = fx.augmentSelectionSnapshot();
  for (const choice of arena.choices) {
    assert.ok(Object.prototype.hasOwnProperty.call(choice.rating, "tierId") && Object.prototype.hasOwnProperty.call(choice.rating, "pickRate"));
  }
  assert.equal(arena.choices[0].rating.pickRate, 0.09594457988939763);
  assert.equal(arena.choices[1].rating.pickRate, null, "mode-wide rating has no pick rate");
  const mayhem = fx.augmentSelectionSnapshot(3, "visible", "mayhem");
  assert.ok(mayhem.choices.every((c) => c.rating === null || c.rating.pickRate === null));
});

// ---- Karten: elf eindeutige Definitionen ----------------------------------
test("cards module defines eleven unique cards in order (W2 + W3 route + T5.1 inhibitors); wards/heal/route/inhibitor toggles and captions", () => {
  const dom = new JSDOM('<!doctype html><body><div id="overlay-cards-host"></div></body>', { runScripts: "outside-only" });
  const w = dom.window, values = new Map();
  w.AppStorage = { getItem: (k) => values.get(k) ?? null, setItem: (k, v) => values.set(k, String(v)), addEventListener() {}, removeEventListener() {}, async flush() {} };
  const run = (code) => runInContext(code, dom.getInternalVMContext());
  for (const name of ["dom.js", "shared.js", "i18n.js", "overlay-control.js", "overlay-cards.js"]) run(read(`ui/${name}`));
  const list = w.OverlayCards.list();
  assert.deepEqual([...list.map((d) => d.id)], ["items", "skills", "itemdiff", "timers", "inhibitors", "augments", "loadscreen", "jungler", "wards", "aram-heal", "jungle-route"]);
  assert.equal(new Set(list.map((d) => d.toggleId)).size, 11);
  assert.deepEqual(Object.keys(w.OverlayCards).sort(), ["bind", "define", "list", "mount", "refresh"]);
  w.OverlayCards.mount(w.document.getElementById("overlay-cards-host"));
  assert.equal(w.document.querySelectorAll("#overlay-card-grid .overlay-card-customize").length, 11);
  assert.ok(w.document.getElementById("inhibitors-preview-caption"));
  assert.ok(w.document.getElementById("wards-preview-caption")); assert.ok(w.document.getElementById("relic-preview-caption"));
  assert.ok(w.document.getElementById("jungle-route-preview-caption"));
  const relic = list.find((d) => d.id === "aram-heal");
  assert.equal(relic.readEnabled(), null, "unknown until an authoritative snapshot");
  assert.equal(values.has("relicTracker_v1"), false);
});
