import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { createContext, runInContext } from "node:vm";
import { JSDOM } from "jsdom";

const read = name => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
const html = read("index.html");
const storageSource = read("storage.js");
const scripts = Object.fromEntries(["dom.js", "shared.js", "i18n.js", "overlay-cards.js", "loading-view.js"].map(name => [name, read(name)]));
const prefix = "settings.overlay.cards.";
const languages = ["en", "de", "es", "ko"];
// One toggle id per card. The mayhem toggle stays the opt-in for augment detection.
// The fullscreen info card is not a definition; it always comes last in the grid.
const cards = [
  ["items", "item-progress-toggle"], ["skills", "skills-toggle"], ["itemdiff", "itemdiff-toggle"], ["timers", "timers-toggle"], ["inhibitors", "inhibitors-toggle"],
  ["augments", "mayhem-toggle"], ["loadscreen", "ls-toggle"], ["jungler", "jungle-enabled"],
  ["wards", "wards-toggle"], ["aram-heal", "relic-enabled"], ["jungle-route", "jungle-route-toggle"],
];
// Route and fullscreen info texts, each in en/de/es/ko (fr is the Baguette transform).
const w3Keys = ["jungleRoute.title", "jungleRoute.description", "jungleRoute.static", "jungleRoute.expected", "jungleRoute.source",
  "jungleRoute.fetched", "jungleRoute.geometryMissing", "fullscreen.description", "fullscreen.limit", "fullscreen.preview",
  "fullscreen.restart", "fullscreen.configFound", "fullscreen.configMissing", "fullscreen.busy", "fullscreen.applied",
  "fullscreen.already", "fullscreen.restoreConfirm", "fullscreen.restored", "fullscreen.failed"];
const cardKeys = ["customize", "enabled", "disabled", "busy", "unknown", "failed", "itemsDescription", "skillsDescription", "itemdiffDescription",
  "timersDescription", "inhibitorsDescription", "inhibitorsIllustration", "augmentsDescription", "loadscreenDescription", "junglerDescription", "junglerIllustration",
  "wardsDescription", "wardsIllustration", "relicDescription", "relicIllustration"];

// Real scripts in boot order; AppStorage is a plain test stub.
function boot({ lang = "en", mount = true, withLoadingView = false, mountBeforeLoadingView = true } = {}) {
  const dom = new JSDOM(html, { runScripts: "outside-only" });
  const w = dom.window, values = new Map([["uiLang_v1", lang]]), events = new w.EventTarget();
  const emit = (key, oldValue, newValue) => {
    const event = new w.Event("change"); Object.assign(event, { key, oldValue, newValue }); events.dispatchEvent(event);
  };
  w.AppStorage = {
    getItem: key => values.get(key) ?? null,
    setItem(key, value) { const old = values.get(key) ?? null; values.set(key, String(value)); emit(key, old, String(value)); },
    removeItem(key) { const old = values.get(key) ?? null; values.delete(key); emit(key, old, null); },
    addEventListener: (...args) => events.addEventListener(...args),
    removeEventListener: (...args) => events.removeEventListener(...args),
    async flush() {},
  };
  const run = code => runInContext(code, dom.getInternalVMContext());
  run(scripts["dom.js"]); run(scripts["shared.js"]); run(scripts["i18n.js"] + "\nwindow.testI18n = I18N;");
  run(scripts["overlay-cards.js"]);
  const mountCards = () => w.OverlayCards.mount(w.document.getElementById("overlay-cards-host"));
  if (withLoadingView && !mountBeforeLoadingView) run(scripts["loading-view.js"]);
  if (mount) mountCards();
  if (withLoadingView && mountBeforeLoadingView) run(scripts["loading-view.js"]);
  return { dom, w, doc: w.document, values, i18n: w.testI18n, mountCards, close: () => w.close() };
}

test("the overlay subtab contains exactly one card host and no static legacy overlay markup", () => {
  const doc = new JSDOM(html).window.document;
  const panel = doc.getElementById("subtab-overlay");
  assert.equal(panel.getAttribute("role"), "tabpanel");
  assert.equal(panel.getAttribute("aria-labelledby"), "subtab-btn-overlay");
  assert.equal(panel.classList.contains("active"), true);
  assert.equal(doc.querySelectorAll("#overlay-cards-host").length, 1);
  assert.equal(panel.querySelector("#overlay-cards-host").parentElement, panel);
  assert.equal(panel.children.length, 1);
  for (const [, toggle] of cards) assert.equal(doc.getElementById(toggle), null, `${toggle} may only be created by the module`);
  for (const selector of [".settings-overlay-grid", ".settings-col", ".settings-module-preview", "#overlay-module-toggles", "#overlay-hold-rows", "#overlay-inline-preview", "#overlay-master-toggle", "#ov-alpha", ".hold-row"]) {
    assert.equal(doc.querySelector(selector), null, selector);
  }
  // The general game config stays a manual action in the app card; nothing is applied automatically.
  for (const id of ["check-game-config", "apply-borderless", "restore-config"]) assert.ok(doc.getElementById(id), id);
});

test("mounting creates the global section before ten direct sibling cards plus the fullscreen info with unique ids", () => {
  const h = boot();
  try {
    const host = h.doc.getElementById("overlay-cards-host");
    assert.equal(host.children[0].id, "overlay-globals");
    assert.equal(h.doc.querySelectorAll("#overlay-globals").length, 1);
    const grid = h.doc.getElementById("overlay-card-grid");
    assert.equal(grid.parentElement, host);
    assert.deepEqual(Array.from(grid.children, node => node.dataset.overlayCard), [...cards.map(([id]) => id), "fullscreen"]);
    assert.deepEqual(Array.from(h.w.OverlayCards.list(), def => def.id), cards.map(([id]) => id), "fullscreen info is not a module");
    assert.equal(h.doc.querySelectorAll(".overlay-card").length, 12);
    assert.equal(h.doc.querySelectorAll('.overlay-card[data-overlay-info="true"]').length, 1);
    assert.equal(h.doc.querySelectorAll("#overlay-card-grid .overlay-card-customize").length, 11, "ten disclosures, none for fullscreen");
    for (const [, toggle] of cards) assert.equal(h.doc.querySelectorAll(`#${toggle}`).length, 1, toggle);
    assert.equal(grid.querySelectorAll(".overlay-card .overlay-card").length, 0);
    const ids = [...h.doc.querySelectorAll("[id]")].map(node => node.id);
    assert.equal(new Set(ids).size, ids.length, "all ids are unique");
    // Master, preflight, move/preview, opacity and build hotkeys each appear once, before the grid.
    const globals = h.doc.getElementById("overlay-globals");
    for (const id of ["overlay-master-toggle", "overlay-preflight", "ov-move", "ov-preview", "ov-alpha", "build-hotkey-previous", "build-hotkey-next"]) {
      assert.equal(h.doc.querySelectorAll(`#${id}`).length, 1, id);
      assert.equal(globals.contains(h.doc.getElementById(id)), true, `${id} is global`);
    }
    assert.equal(h.doc.querySelector("#overlay-card-items-details #build-hotkey-previous"), null);
    // Driven by the registry: one hold pair per overlay panel, ward exactly once, heal has none.
    assert.deepEqual([...h.doc.querySelectorAll(".hold-row")].map(row => row.dataset.panel), ["panel", "skills", "itemdiff", "timers", "inhibitors", "jungler", "wards", "jungle-route"]);
    assert.equal(h.doc.querySelectorAll('#overlay-card-jungle-route-details .hold-row .hold-mode').length, 1);
    assert.equal(h.doc.querySelectorAll('#overlay-card-jungle-route-details .hold-row .hold-key').length, 1);
    assert.equal(h.doc.querySelector('[data-overlay-card="fullscreen"] .hold-row'), null);
    assert.equal(h.doc.querySelectorAll('.hold-row[data-panel="wards"]').length, 1);
    assert.equal(h.doc.querySelector('[data-overlay-card="aram-heal"] .hold-row'), null);
    assert.equal(h.doc.querySelectorAll("#overlay-inline-preview").length, 1);
    assert.equal(h.doc.querySelector('[data-overlay-card="items"] #overlay-inline-preview') !== null, true);
    assert.equal(h.doc.getElementById("ov-alpha").closest("[data-overlay-card]"), null);
  } finally { h.close(); }
});

test("every switch has one label, description and illustrative caption and a figure without controls", () => {
  const h = boot();
  try {
    for (const [id, toggleId] of cards) {
      const toggle = h.doc.getElementById(toggleId), root = h.doc.querySelector(`[data-overlay-card="${id}"]`);
      assert.ok(toggle && root.contains(toggle), toggleId);
      assert.equal(toggle.getAttribute("role"), "switch");
      assert.equal(toggle.type, "checkbox");
      assert.equal(h.doc.querySelectorAll(`label[for="${toggleId}"]`).length, 1, `${toggleId} label`);
      const described = toggle.getAttribute("aria-describedby").split(/\s+/);
      for (const ref of described) assert.ok(h.doc.getElementById(ref), `${toggleId} -> ${ref}`);
      const caption = h.doc.getElementById(described.find(ref => h.doc.getElementById(ref).localName === "figcaption"));
      assert.ok(caption, `${toggleId} caption`);
      const figure = caption.closest("figure");
      assert.ok(figure && root.contains(figure));
      assert.ok(figure.querySelector("svg"), "preview is graphical");
      assert.equal(figure.querySelectorAll("input, button, a, select, [tabindex]").length, 0);
      assert.ok(described.some(ref => h.doc.getElementById(ref).classList.contains("overlay-card-description")));
      // The illustration comes before the title and action row.
      assert.equal(root.firstElementChild, figure);
    }
  } finally { h.close(); }
});

// The illustration must not show the removed vertical choice list again:
// exactly three performance badges sit side by side, one per card.
test("augment opt-in illustrates three separate horizontal card badges", () => {
  const h = boot();
  try {
    const figure = h.doc.getElementById("mayhem-preview-caption").closest("figure");
    const badges = [...figure.querySelectorAll("svg text")].filter(node => /^[SABCD–]$/.test(node.textContent.trim()));
    assert.equal(badges.length, 3);
    const xs = badges.map(node => Number(node.getAttribute("x")));
    assert.ok(xs[0] < xs[1] && xs[1] < xs[2], "badges must occupy distinct card columns, not legacy list rows");
    assert.equal(new Set(badges.map(node => node.getAttribute("y"))).size, 1, "same row, no vertical list");
    assert.equal(figure.querySelector("input, button, a"), null);
    assert.doesNotMatch(figure.querySelector("svg").textContent, /\bWR\b|win\s*rate|%/i);
  } finally { h.close(); }
});

test("the shared preview grammar keys exist in en/de/es/ko", () => {
  const probe = boot({ mount: false });
  try {
    const keys = ["settings.preview.sampleTag", "settings.preview.jungleRoute",
      ...["location", "alsoHere", "progress", "next", "difference", "tier", "estimate", "decreases", "relic", "start", "ownWindow", "game", "enemy", "mayHide"]
        .map(name => `settings.preview.legend.${name}`),
      ...["items", "skills", "itemdiff", "timers", "inhibitors", "augments", "loadscreen", "jungler", "wards", "aramHeal", "jungleRoute", "fullscreen"]
        .map(name => `settings.preview.anchor.${name}`)];
    for (const key of keys) for (const lang of languages) assert.ok(probe.i18n.DICT[key]?.[lang]?.trim(), `${key}:${lang}`);
    // The legend column is x 14..80 at font size 10, which fits 11 Latin characters.
    for (const key of Object.keys(probe.i18n.DICT).filter(name => name.startsWith("settings.preview.legend."))) {
      for (const lang of ["en", "de", "es"]) assert.ok([...probe.i18n.DICT[key][lang]].length <= 11, `${key}:${lang}`);
    }
  } finally { probe.close(); }
});

test("all card keys exist in en/de/es/ko and no language shows raw keys after I18N.apply and refresh", () => {
  const probe = boot();
  try {
    for (const key of cardKeys) for (const lang of languages) assert.ok(probe.i18n.DICT[prefix + key]?.[lang]?.trim(), `${prefix}${key}:${lang}`);
    assert.deepEqual(Object.keys(probe.i18n.DICT).filter(key => key.startsWith(prefix)).map(key => key.slice(prefix.length)).sort(), [...cardKeys].sort());
    for (const key of w3Keys) for (const lang of languages) assert.ok(probe.i18n.DICT[key]?.[lang]?.trim(), `${key}:${lang}`);
    // Also check dynamic error, status and tooltip texts, which the initial mount
    // does not show all at once. The English fallback does not count.
    const featurePrefixes = ["settings.overlay.", "settings.windowMode.", "overlay.itemdiff.", "overlay.wards.", "overlay.inhibitors.",
      "overlay.panel.", "overlay.timer.lane.", "relic.", "jungleRoute.", "fullscreen."];
    const featureKeys = Object.keys(probe.i18n.DICT).filter(key => featurePrefixes.some(start => key.startsWith(start)));
    featureKeys.push("overlay.augments.pickRate", "minimap.help");
    for (const key of featureKeys) for (const lang of languages) assert.ok(probe.i18n.DICT[key]?.[lang]?.trim(), `${key}:${lang}`);
    assert.deepEqual(Object.keys(probe.i18n.DICT).filter(key => key.startsWith("jungleRoute.") || key.startsWith("fullscreen.")).sort(), [...w3Keys].sort());
    // Placeholders must survive in every language; fr is the Baguette transform of the English base.
    for (const [key, token] of [["jungleRoute.fetched", "{time}"], ["fullscreen.configFound", "{mode}"], ["fullscreen.failed", "{error}"]]) {
      for (const lang of languages) assert.ok(probe.i18n.DICT[key][lang].includes(token), `${key}:${lang}`);
    }
    probe.values.set("uiLang_v1", "fr");
    for (const key of w3Keys) assert.match(probe.i18n.t(key), /^Baguette( Baguette)*$/, `fr ${key}`);
  } finally { probe.close(); }
  for (const lang of [...languages, "fr"]) {
    const h = boot({ lang });
    try {
      h.i18n.apply(); h.w.OverlayCards.refresh();
      const translated = [...h.doc.querySelectorAll("#overlay-cards-host [data-i18n]")];
      assert.ok(translated.length > 60);
      for (const node of translated) {
        const key = node.dataset.i18n;
        assert.ok(h.i18n.DICT[key], key);
        if (lang !== "fr") assert.ok(h.i18n.DICT[key][lang], `${key}:${lang}`);
        assert.notEqual(node.textContent.trim(), key, `${key} (${lang}) shows a raw key`);
        assert.notEqual(node.textContent.trim(), "", `${key} (${lang}) is empty`);
      }
      for (const node of h.doc.querySelectorAll("#overlay-cards-host :is(p, h2, h3, label, button, summary, figcaption)")) {
        assert.doesNotMatch(node.textContent.trim(), /^[a-z]+(?:\.[A-Za-z]+)+$/, `raw key text in ${lang}`);
      }
      // A language change updates state texts without remounting or collapsing the disclosure.
      const customize = h.doc.getElementById("overlay-card-items-customize");
      customize.click();
      const details = h.doc.getElementById("overlay-card-items-details");
      assert.equal(details.hidden, false);
      const host = h.doc.getElementById("overlay-cards-host"), firstChild = host.firstElementChild;
      h.values.set("uiLang_v1", lang === "de" ? "ko" : "de"); h.i18n.apply(); h.w.OverlayCards.refresh();
      assert.equal(host.firstElementChild, firstChild);
      assert.equal(details.hidden, false);
      assert.equal(customize.getAttribute("aria-expanded"), "true");
      assert.equal(h.doc.getElementById("overlay-card-items-status").textContent.includes(h.i18n.t(prefix + "unknown")), true);
    } finally { h.close(); }
  }
});

// Real storage.js in a vm context: load order and mount position come from production code.
async function bootStorage(entry) {
  const events = [];
  let sandbox;
  const host = { token: "overlay-cards-host" };
  const document = {
    currentScript: { dataset: { entry } },
    body: {
      appendChild(script) {
        events.push(`load:${script.src}`);
        if (script.src === "overlay-cards.js") sandbox.OverlayCards = { mount: target => events.push(target === host ? "mount:host" : "mount:wrong") };
        queueMicrotask(() => script.onload());
      },
    },
    createElement: () => ({}),
    getElementById: id => id === "overlay-cards-host" ? host : null,
  };
  sandbox = {
    document, console, Event, EventTarget, setTimeout: () => 0, clearTimeout() {},
    localStorage: { length: 0, key: () => null, getItem: () => null, removeItem() {} },
    __TAURI__: { core: { invoke: async () => ({}) }, event: { listen: async () => () => {} } },
  };
  sandbox.window = sandbox;
  runInContext(storageSource, createContext(sandbox));
  for (let i = 0; i < 80; i++) await Promise.resolve();
  return events;
}

test("storage.js mounts the cards synchronously between loading overlay-cards.js and the next script (main only)", async () => {
  const main = await bootStorage("main");
  const at = main.indexOf("load:overlay-cards.js");
  assert.ok(at > 0);
  assert.equal(main[at + 1], "mount:host", "mount must follow the load immediately");
  assert.equal(main[at + 2], "load:augment-selection.js", "no other script may load before the mount");
  assert.ok(main.indexOf("mount:host") < main.indexOf("load:loading-view.js"));
  assert.equal(main.filter(item => item.startsWith("mount")).length, 1);
  for (const other of ["overlay", "loadscreen"]) assert.equal((await bootStorage(other)).some(item => item.startsWith("mount")), false, `${other} has no card mount`);
  // Geometry loads before the timers in main; the overlay loads its feature modules right before jungle-tracker and overlay.
  assert.ok(main.indexOf("load:minimap-geometry.js") >= 0 && main.indexOf("load:minimap-geometry.js") < main.indexOf("load:minimap-timers.js"));
  for (const renderer of ["item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js"]) assert.equal(main.includes(`load:${renderer}`), false, renderer);
  const overlay = (await bootStorage("overlay")).filter(item => item.startsWith("load:")).map(item => item.slice(5));
  const tail = ["dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js", "minimap-timers.js", "item-diff.js",
    "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "jungle-tracker.js", "overlay.js"];
  assert.deepEqual(overlay.slice(-tail.length), tail);
  assert.equal(main.includes("load:jungle-route.js"), false, "main window owns no route controller");
  assert.deepEqual(overlay.slice(0, 3), ["shared.js", "theme.js", "i18n.js"]);
  assert.equal(new Set(overlay).size, overlay.length, "no duplicate scripts");
  assert.deepEqual((await bootStorage("loadscreen")).filter(item => item.startsWith("load:")).map(item => item.slice(5)),
    ["shared.js", "i18n.js", "dom.js", "overlay-control.js", "loadscreen.js"]);
});

test("loading-view calibration binds to the mounted detail controls (real loading-view.js)", () => {
  const h = boot({ withLoadingView: true });
  try {
    const on = h.doc.getElementById("ls-calibration-on"), reset = h.doc.getElementById("ls-calibration-reset");
    const input = key => h.doc.getElementById(`ls-calibration-${key}`), output = key => h.doc.getElementById(`ls-calibration-${key}-value`);
    assert.equal(output("scale").textContent, "100%");
    on.checked = true; on.dispatchEvent(new h.w.Event("change", { bubbles: true }));
    assert.deepEqual(JSON.parse(h.values.get("loadingCalibration_v1")), { enabled: true, scale: 100, x: 0, y: 0 });
    for (const [key, value] of [["scale", "150"], ["x", "12.5"], ["y", "-20"]]) {
      input(key).value = value; input(key).dispatchEvent(new h.w.Event("input", { bubbles: true }));
    }
    assert.deepEqual(JSON.parse(h.values.get("loadingCalibration_v1")), { enabled: true, scale: 150, x: 12.5, y: -20 });
    assert.deepEqual(["scale", "x", "y"].map(key => output(key).textContent), ["150%", "12.5%", "-20%"]);
    assert.ok(h.doc.getElementById("ls-calibration-preview").children.length > 0);
    reset.click();
    assert.equal(h.values.has("loadingCalibration_v1"), false);
    assert.equal(on.checked, false);
    assert.deepEqual(["scale", "x", "y"].map(key => output(key).textContent), ["100%", "0%", "0%"]);
  } finally { h.close(); }
});

test("calibration listeners stay inert when loading-view.js runs before the mount", () => {
  const h = boot({ withLoadingView: true, mountBeforeLoadingView: false });
  try {
    const on = h.doc.getElementById("ls-calibration-on");
    on.checked = true; on.dispatchEvent(new h.w.Event("change", { bubbles: true }));
    assert.equal(h.values.has("loadingCalibration_v1"), false, "a late mount leaves the controls unbound");
  } finally { h.close(); }
});
