// Golden cases for the `overlay_cards` module of companion-core: the overlay
// cards of the settings page as ui/overlay-cards.js builds and drives them.
//
// The real ui/index.html runs in a jsdom window with the real dom.js,
// shared.js, i18n.js, overlay-control.js, jungle-tracker.js, overlay-cards.js
// and loading-view.js (see _overlay_cards_env.mjs); every recorded value is a
// projection of that DOM or of the module's own return values, never a result
// computed in this file. Each case is pre-run once at import time (top-level
// await) and the dispatcher only looks the result up by id, like the
// loadscreen oracle: fn "Date.__overlayCardsOracle", args [id, spec]. The Rust
// tests replay the spec against the pure ports.
//
// Case families (the id prefix names the family):
//   registry/*       the card definitions and the hold rows
//   illustration/*   the preview SVG of every card, as canonical lines
//   tree/*           the card host as canonical lines (one line per node)
//   texts/*          the text content of every settings card
//   record/*         the switch state machine of one card
//   controls/*       master switch, move/preview and the move-mode event
//   relic/*          the heal-relic card
//   loadscreen/*     the loading-screen card and its live switches
//   hold/*, hotkeys/*, monitor/*   hold rows, build hotkeys, polled keys
//   preflight/*      the checklist
//   jungle/*         the controller and the settings binder
//   calibration/*    the loading-screen calibration controls

import { FixedDate } from "../load-ui.mjs";
import { makeEnv, tick, tree, deferred, relicSnapshot } from "./_overlay_cards_env.mjs";

// ---- canonical lines -----------------------------------------------------
// One line per node, indented by depth: an element is `<name attr="value">`
// with its attributes in name order, a text node is its JSON string. The
// closing tags are implied by the indentation.
const BOOLEAN_LINE = new Set(["hidden", "disabled", "checked", "open", "selected", "required", "readonly"]);
function lines(node, depth = 0, out = []) {
  const pad = "  ".repeat(depth);
  if (typeof node === "string") {
    if (node !== "") out.push(`${pad}${JSON.stringify(node)}`);
    return out;
  }
  const attrs = Object.entries(node.a)
    .map(([name, value]) => (value === "" && BOOLEAN_LINE.has(name) ? ` ${name}` : ` ${name}=${JSON.stringify(value)}`)).join("");
  out.push(`${pad}<${node.t}${attrs}>`);
  const merged = [];
  for (const child of node.c || []) {
    if (typeof child === "string" && typeof merged[merged.length - 1] === "string") merged[merged.length - 1] += child;
    else merged.push(child);
  }
  for (const child of merged) lines(child, depth + 1, out);
  return out;
}
const hostLines = (env) => lines(tree(env.host));
const cardTexts = (env) => [...env.host.querySelectorAll("section.card")].map((card) => card.textContent);

const cases = [];
const runners = new Map();
function addCase(id, spec, run) { cases.push({ id, spec }); runners.set(id, run); }

const LANGS = ["en", "de", "es", "ko", "fr"];
const KINDS = ["items", "skills", "itemdiff", "timers", "inhibitors", "augments", "loadscreen", "jungler", "wards", "aram-heal", "jungle-route", "fullscreen"];
const PREFIX = "settings.overlay.cards.";

// ---- DOM observations ------------------------------------------------------
const switchOf = (doc, id) => {
  const node = doc.getElementById(id);
  return {
    checked: node.checked, disabled: node.disabled, busy: node.getAttribute("aria-busy"),
    title: node.getAttribute("title"), titleKey: node.dataset.i18nTitle ?? null,
  };
};
const textOf = (doc, id) => doc.getElementById(id)?.textContent ?? null;
const cardOf = (doc, rootId, toggleId, statusId) => {
  const root = doc.getElementById(rootId);
  return { state: root.dataset.state, error: root.dataset.error, rootBusy: root.getAttribute("aria-busy"), toggle: switchOf(doc, toggleId), status: textOf(doc, statusId) };
};

// The page as main.js wires it: cards mounted first, the loading-screen
// calibration script next, then the binding of the cards and the jungle
// settings binder.
async function boundEnv({ lang = "en", values = {}, setup = () => {}, withJungle = true, jungleOptions = {} } = {}) {
  const env = makeEnv({ lang, values });
  setup(env);
  env.mount();
  env.runLoadingView();
  await env.controller.connect();
  await env.bind();
  if (withJungle) env.settings = bindJungle(env, jungleOptions);
  await tick();
  return env;
}

function bindJungle(env, options = {}) {
  const state = { inGame: false, canOpen: true, speech: true, opened: 0, detect: null, context: null, ...options };
  env.jungleState = state;
  const settings = env.w.JungleTracker.bindSettings(env.doc, {
    controller: env.controller,
    isVisible: () => true,
    getInGame: () => state.inGame,
    getCalibrationContext: () => state.context,
    openMinimap: () => { state.opened++; },
    canOpenMinimap: () => state.canOpen,
    detect: () => { state.detect = deferred(); return state.detect.promise; },
    storage: {
      read: () => env.w.testLolData.readJSON("minimapCalibration_v1", {}),
      write: (value) => env.w.AppStorage.setItem("minimapCalibration_v1", JSON.stringify(value)),
      flush: () => env.w.AppStorage.flush(),
    },
    speechAvailable: () => state.speech,
  });
  return settings;
}

// ---- registry ---------------------------------------------------------------
addCase("registry/definitions", {}, async () => {
  const env = makeEnv();
  env.mount();
  const grid = env.doc.getElementById("overlay-card-grid");
  const defs = env.cards.list();
  const cardsOut = defs.map((def) => {
    const root = env.doc.querySelector(`[data-overlay-card="${def.id}"]`);
    const caption = root.querySelector("figcaption");
    const actions = root.querySelector(".overlay-card-actions");
    const hint = [...root.children].find((node) => node.localName === "p" && node.id === "relic-enabled-hint");
    return {
      id: def.id, titleKey: def.titleKey, descriptionKey: def.descriptionKey, toggleId: def.toggleId,
      rootId: root.id, titleId: root.getAttribute("aria-labelledby"),
      captionId: caption.id, captionKey: caption.querySelector("span:last-child").dataset.i18n,
      switchKey: actions.querySelector("label span").dataset.i18n,
      hint: hint ? { id: hint.id, key: hint.dataset.i18n } : null,
      detailsId: root.querySelector(".overlay-card-details")?.id ?? null,
      customizeId: root.querySelector(".overlay-card-customize")?.id ?? null,
    };
  });
  const holdRows = [...env.doc.querySelectorAll(".hold-row")].map((row) => ({
    panel: row.dataset.panel, labelId: row.querySelector(".hold-name").id, titleKey: row.querySelector(".hold-name").dataset.i18n,
    card: row.closest("[data-overlay-card]").dataset.overlayCard,
  }));
  const panels = env.w.testLolData.OVERLAY_PANELS.map((panel) => ({ id: panel.id, nameKey: panel.nameKey, movable: panel.movable !== false }));
  const info = env.doc.getElementById("overlay-card-fullscreen");
  const options = (select) => [...select.options].map((option) => ({ value: option.value, key: option.dataset.i18n ?? null }));
  const out = {
    cards: cardsOut, holdRows, panels, gridOrder: [...grid.children].map((node) => node.dataset.overlayCard),
    fullscreen: {
      id: info.id, titleKey: info.querySelector("h3").dataset.i18n, titleId: info.querySelector("h3").id,
      captionId: info.querySelector("figcaption").id,
      proxies: [...info.querySelectorAll("button")].map((button) => ({ id: button.id, key: button.dataset.i18n, cls: button.className, describedBy: button.getAttribute("aria-describedby") })),
    },
    counts: { definitions: defs.length, gridChildren: grid.children.length, holdRows: holdRows.length, disclosures: env.doc.querySelectorAll(".overlay-card-customize").length },
    holdKeys: options(env.doc.querySelector(".hold-key")),
    holdModes: options(env.doc.querySelector(".hold-mode")),
    buildKeys: options(env.doc.getElementById("build-hotkey-previous")),
  };
  env.close();
  return out;
});

// ---- illustrations -----------------------------------------------------------
for (const kind of KINDS) {
  addCase(`illustration/${kind}`, { kind }, async () => {
    const env = makeEnv();
    env.mount();
    const svg = env.doc.querySelector(`[data-overlay-card="${kind}"] figure svg`);
    const out = lines(tree(svg));
    env.close();
    return out;
  });
}

// ---- trees and texts -----------------------------------------------------------
addCase("tree/unbound", { lang: "en" }, async () => {
  const env = makeEnv();
  env.mount();
  env.runLoadingView();
  const out = hostLines(env);
  env.close();
  return out;
});
addCase("tree/bound", { lang: "en" }, async () => {
  const env = await boundEnv();
  const out = hostLines(env);
  env.close();
  return out;
});
for (const lang of LANGS) {
  addCase(`texts/unbound/${lang}`, { lang }, async () => {
    const env = makeEnv({ lang });
    env.mount();
    env.runLoadingView();
    const out = cardTexts(env);
    env.close();
    return out;
  });
  addCase(`texts/bound/${lang}`, { lang }, async () => {
    const env = await boundEnv({ lang });
    const out = cardTexts(env);
    env.close();
    return out;
  });
}

// ---- record: the switch state machine of one card ---------------------------------
// A custom card over scripted reads and writes, the way the module's own tests
// drive it. Ops: change {checked}, resolve {value}, reject, read {value},
// refresh, lang {lang}. `value` is true, false, null or "void" (a setter that
// confirms nothing).
function extensionCard(state) {
  return {
    id: "ext", titleKey: "overlay.panel.items", descriptionKey: `${PREFIX}itemsDescription`, toggleId: "ext-toggle",
    renderPreview(target, helpers) { target.appendChild(helpers.svgEl("0 0 280 120", [])); },
    readEnabled: () => state.value,
    writeEnabled: () => { state.pending = deferred(); return state.pending.promise; },
    subscribe(callback) { state.notify = callback; return () => {}; },
  };
}
const recordView = (env) => cardOf(env.doc, "overlay-card-ext", "ext-toggle", "overlay-card-ext-status");
function addRecordCase(id, spec) {
  addCase(`record/${id}`, spec, async (wire) => {
    const env = makeEnv({ lang: wire.lang || "en" });
    const state = { value: wire.initial ?? null, pending: null, notify: null };
    env.cards.define(extensionCard(state));
    env.mount();
    if (wire.bind !== false) await env.bind();
    const views = [recordView(env)];
    for (const op of wire.ops) {
      if (op.op === "change") env.change("ext-toggle", op.checked);
      else if (op.op === "resolve") state.pending.resolve(op.value === "void" ? undefined : op.value);
      else if (op.op === "reject") state.pending.reject(new Error("write failed"));
      else if (op.op === "read") { state.value = op.value; state.notify?.(); }
      else if (op.op === "refresh") env.cards.refresh();
      else if (op.op === "lang") { env.setLang(op.lang); env.cards.refresh(); }
      await tick();
      views.push(recordView(env));
    }
    env.close();
    return views;
  });
}
addRecordCase("unbound-stays-unknown", { initial: true, bind: false, ops: [{ op: "change", checked: false }, { op: "refresh" }] });
addRecordCase("bound-confirms-read", { initial: true, ops: [] });
addRecordCase("bound-unknown-read", { initial: null, ops: [{ op: "change", checked: true }, { op: "read", value: true }] });
addRecordCase("write-ok", { initial: false, ops: [{ op: "change", checked: true }, { op: "resolve", value: true }] });
addRecordCase("write-confirms-the-actual-value", { initial: false, ops: [{ op: "change", checked: true }, { op: "resolve", value: false }] });
addRecordCase("write-void-is-a-failure", { initial: false, ops: [{ op: "change", checked: true }, { op: "resolve", value: "void" }, { op: "refresh" }] });
addRecordCase("write-reject-keeps-the-failure", { initial: true, ops: [{ op: "change", checked: false }, { op: "reject" }, { op: "refresh" }, { op: "lang", lang: "de" }] });
addRecordCase("double-change-is-ignored", { initial: false, ops: [{ op: "change", checked: true }, { op: "change", checked: false }, { op: "resolve", value: true }] });
addRecordCase("remote-update-during-write-reconciles", { initial: false, ops: [{ op: "change", checked: true }, { op: "read", value: true }, { op: "reject" }, { op: "refresh" }, { op: "read", value: true }] });
addRecordCase("remote-update-during-ok-write", { initial: false, ops: [{ op: "change", checked: true }, { op: "read", value: false }, { op: "resolve", value: true }] });
addRecordCase("failure-clears-on-a-confirmed-update", { initial: true, ops: [{ op: "change", checked: false }, { op: "reject" }, { op: "read", value: true }, { op: "read", value: null }] });
addRecordCase("read-null-after-failure", { initial: true, ops: [{ op: "change", checked: false }, { op: "reject" }, { op: "read", value: null }, { op: "refresh" }] });
addRecordCase("refresh-skips-an-errored-record", { initial: true, ops: [{ op: "change", checked: false }, { op: "reject" }, { op: "read", value: false }, { op: "refresh" }] });
addRecordCase("languages", { initial: false, ops: [{ op: "lang", lang: "de" }, { op: "lang", lang: "es" }, { op: "lang", lang: "ko" }, { op: "lang", lang: "fr" }, { op: "change", checked: true }, { op: "lang", lang: "de" }] });

// ---- controls: master switch, move/preview, the move-mode event ------------------------
// Ops: control {payload}, master {checked}, settle-master {value}|{error},
// action {kind}, settle-action {error?}, move-mode {payload}, game {value},
// relic-open, minimap, refresh, lang {lang}, calls. The invoke order is part
// of the observation.
async function controlsEnv(wire) {
  const pending = {};
  const env = makeEnv({ lang: wire.lang || "en" });
  if (wire.control) env.w.overlayControl.accept(wire.control);
  // null: no snapshot yet, the state the page starts in.
  if (wire.control === null) env.w.overlayControl = env.w.OverlayControl.create();
  env.setInvoke((command) => {
    if (command === "set_overlay_control") { pending.master = deferred(); return pending.master.promise; }
    if (command === "preview_overlay" || command === "set_overlay_move_mode") { pending.action = deferred(); return pending.action.promise; }
    return undefined;
  });
  env.mount();
  env.handle = await env.bind();
  env.pending = pending;
  return env;
}
const controlsView = (env) => {
  const doc = env.doc, status = doc.getElementById("overlay-master-status");
  return {
    toggle: switchOf(doc, "overlay-master-toggle"),
    statusKey: status.dataset.i18n, statusText: status.textContent, statusError: status.dataset.error,
    preview: { disabled: doc.getElementById("ov-preview").disabled, key: doc.getElementById("ov-preview").dataset.i18n },
    move: { disabled: doc.getElementById("ov-move").disabled, key: doc.getElementById("ov-move").dataset.i18n },
    minimap: doc.getElementById("minimap-mode").disabled, relicOpen: doc.getElementById("relic-open-minimap").disabled,
    calls: env.calls.map((call) => call.command).filter((name) => name === "set_overlay_control" || name === "preview_overlay" || name === "set_overlay_move_mode"),
  };
};
function addControlsCase(id, spec) {
  addCase(`controls/${id}`, spec, async (wire) => {
    const env = await controlsEnv(wire);
    const views = [controlsView(env)];
    for (const op of wire.ops) {
      if (op.op === "control") env.w.overlayControl.accept(op.payload);
      else if (op.op === "master") env.change("overlay-master-toggle", op.checked);
      else if (op.op === "settle-master") { if (op.error) env.pending.master.reject(new Error(op.error)); else env.pending.master.resolve(op.value); }
      else if (op.op === "action") { env.handle.changeAction(op.kind).catch(() => {}); }
      else if (op.op === "settle-action") { if (op.error) env.pending.action.reject(new Error(op.error)); else env.pending.action.resolve(null); }
      else if (op.op === "move-mode") env.emit("move-mode", op.payload);
      else if (op.op === "game") env.setGame(op.value);
      else if (op.op === "relic-open") env.click("relic-open-minimap");
      else if (op.op === "minimap") env.click("minimap-mode");
      else if (op.op === "preview") env.click("ov-preview");
      else if (op.op === "move") env.click("ov-move");
      else if (op.op === "refresh") env.cards.refresh();
      else if (op.op === "lang") { env.setLang(op.lang); env.cards.refresh(); }
      await tick();
      views.push(controlsView(env));
    }
    env.close();
    return views;
  });
}
addControlsCase("initial-known", { ops: [] });
addControlsCase("initial-unknown-control", { control: null, ops: [] });
addControlsCase("master-off-ok", { ops: [{ op: "master", checked: false }, { op: "settle-master", value: { enabled: false, revision: 1 } }] });
addControlsCase("master-reject-keeps-the-error", { ops: [{ op: "master", checked: false }, { op: "settle-master", error: "disk full" }, { op: "refresh" }] });
addControlsCase("master-invalid-reply", { ops: [{ op: "master", checked: false }, { op: "settle-master", value: { enabled: "no", revision: 1 } }] });
addControlsCase("master-stale-reply-drops", { ops: [{ op: "master", checked: false }, { op: "control", payload: { enabled: false, revision: 5 } }, { op: "settle-master", value: { enabled: true, revision: 2 } }] });
addControlsCase("master-event-during-save-then-reject", { ops: [{ op: "master", checked: false }, { op: "control", payload: { enabled: true, revision: 3 } }, { op: "settle-master", error: "late" }] });
addControlsCase("master-double-change", { ops: [{ op: "master", checked: false }, { op: "master", checked: true }, { op: "settle-master", value: { enabled: false, revision: 1 } }] });
addControlsCase("master-event-turns-off", { ops: [{ op: "refresh" }, { op: "control", payload: { enabled: false, revision: 1 } }, { op: "control", payload: { enabled: true, revision: 2 } }] });
addControlsCase("master-event-same-revision-is-dropped", { ops: [{ op: "refresh" }, { op: "control", payload: { enabled: false, revision: 3 } }, { op: "control", payload: { enabled: true, revision: 3 } }, { op: "control", payload: { enabled: true, revision: 2 } }] });
addControlsCase("move-ok", { ops: [{ op: "move" }, { op: "settle-action" }, { op: "move" }, { op: "settle-action" }] });
addControlsCase("preview-ok", { ops: [{ op: "preview" }, { op: "settle-action" }, { op: "preview" }, { op: "settle-action" }] });
addControlsCase("preview-needs-no-game", { ops: [{ op: "game", value: true }, { op: "refresh" }, { op: "preview" }, { op: "move" }, { op: "settle-action" }] });
addControlsCase("action-reject", { ops: [{ op: "move" }, { op: "settle-action", error: "denied" }, { op: "refresh" }, { op: "lang", lang: "de" }] });
addControlsCase("action-reply-after-master-off-is-dropped", { ops: [{ op: "preview" }, { op: "control", payload: { enabled: false, revision: 1 } }, { op: "settle-action" }, { op: "control", payload: { enabled: true, revision: 2 } }] });
addControlsCase("action-reply-after-a-new-revision-is-dropped", { ops: [{ op: "move" }, { op: "control", payload: { enabled: true, revision: 1 } }, { op: "settle-action" }] });
addControlsCase("action-reject-after-a-new-revision-is-dropped", { ops: [{ op: "move" }, { op: "control", payload: { enabled: true, revision: 1 } }, { op: "settle-action", error: "late" }] });
addControlsCase("action-blocked-while-master-saves", { ops: [{ op: "master", checked: false }, { op: "move" }, { op: "settle-master", value: { enabled: false, revision: 1 } }] });
addControlsCase("move-mode-event", { ops: [{ op: "move-mode", payload: { on: true } }, { op: "move-mode", payload: { on: false } }, { op: "move-mode", payload: { on: "yes" } }, { op: "move-mode", payload: null }] });
addControlsCase("move-mode-event-while-master-saves", { ops: [{ op: "master", checked: false }, { op: "move-mode", payload: { on: true } }, { op: "settle-master", value: { enabled: true, revision: 1 } }] });
addControlsCase("move-mode-event-with-master-off", { control: { enabled: false, revision: 4 }, ops: [{ op: "move-mode", payload: { on: true } }, { op: "control", payload: { enabled: true, revision: 5 } }, { op: "move-mode", payload: { on: true } }, { op: "control", payload: { enabled: false, revision: 6 } }] });
addControlsCase("calibration-proxy", { ops: [{ op: "relic-open" }, { op: "settle-action" }, { op: "relic-open" }, { op: "minimap" }, { op: "settle-action" }] });
addControlsCase("master-off-clears-preview", { ops: [{ op: "preview" }, { op: "settle-action" }, { op: "move" }, { op: "settle-action" }, { op: "control", payload: { enabled: false, revision: 1 } }, { op: "control", payload: { enabled: true, revision: 2 } }] });
addControlsCase("languages", { ops: [{ op: "lang", lang: "de" }, { op: "master", checked: false }, { op: "lang", lang: "ko" }, { op: "lang", lang: "fr" }] });

// ---- relic ---------------------------------------------------------------------------------------
// Ops: event {snapshot}, hydrate {snapshot}, setter {enabled}, settle {snapshot}|{error},
// now {ms}, live, refresh, lang {lang}. `delay` holds the getter back until a hydrate op.
const ORACLE_NOW = FixedDate.now();
async function relicEnv(wire) {
  const pending = {};
  const env = makeEnv({ lang: wire.lang || "en" });
  env.setInvoke((command) => {
    if (command === "get_relic_timers_snapshot") {
      if (wire.delay) { pending.get = deferred(); return pending.get.promise; }
      return Promise.resolve(wire.initial);
    }
    if (command === "set_relic_tracker_enabled") { pending.set = deferred(); return pending.set.promise; }
    return undefined;
  });
  env.mount();
  await env.bind();
  env.pending = pending;
  return env;
}
const relicView = (env) => ({
  ...cardOf(env.doc, "overlay-card-aram-heal", "relic-enabled", "overlay-card-aram-heal-status"),
  relicStatus: textOf(env.doc, "relic-status"),
  relicOpen: env.doc.getElementById("relic-open-minimap").disabled,
});
function addRelicCase(id, spec) {
  addCase(`relic/${id}`, spec, async (wire) => {
    const env = await relicEnv(wire);
    const views = [relicView(env)];
    for (const op of wire.ops) {
      if (op.op === "event") env.emit("relic-timers", op.snapshot);
      else if (op.op === "hydrate") env.pending.get.resolve(op.snapshot);
      else if (op.op === "setter") env.change("relic-enabled", op.enabled);
      else if (op.op === "settle") { if (op.error) env.pending.set.reject(new Error(op.error)); else env.pending.set.resolve(op.snapshot); }
      else if (op.op === "now") env.setNow(op.ms);
      else if (op.op === "live") env.emit("live", {});
      else if (op.op === "refresh") env.cards.refresh();
      else if (op.op === "lang") { env.setLang(op.lang); env.cards.refresh(); }
      await tick();
      views.push(relicView(env));
    }
    env.close();
    return views;
  });
}
const off = (revision) => relicSnapshot("off", revision);
addRelicCase("hydration-off", { initial: off(0), ops: [] });
addRelicCase("hydration-invalid-stays-unknown", { initial: { revision: 1 }, ops: [{ op: "refresh" }] });
addRelicCase("hydration-undefined-stays-unknown", { ops: [] });
addRelicCase("waiting-with-reason", { initial: relicSnapshot("waiting", 1, { reason: "not_foreground" }), ops: [{ op: "lang", lang: "de" }] });
addRelicCase("every-status", { initial: off(0), ops: ["off", "waiting", "needs_calibration", "tracking", "unavailable"].map((status, i) => ({ op: "event", snapshot: relicSnapshot(status, i + 1) })) });
addRelicCase("every-reason", { initial: off(0), ops: ["unsupported_context", "calibration_read_failed", "missing_geometry", "not_foreground", "capture_error", "stale_live", "stale_frame", "clock_stalled", "invalid_live_clock", "unsupported_platform", "master_disabled", "live_unavailable", "something_else"].map((reason, i) => ({ op: "event", snapshot: relicSnapshot("waiting", i + 1, { reason }) })) });
addRelicCase("higher-revision-only", { initial: relicSnapshot("waiting", 5), ops: [{ op: "event", snapshot: off(4) }, { op: "event", snapshot: off(5) }, { op: "event", snapshot: off(6) }] });
addRelicCase("invalid-events-are-dropped", { initial: off(0), ops: [
  { op: "event", snapshot: null }, { op: "event", snapshot: { ...off(1), schemaVersion: 2 } }, { op: "event", snapshot: { ...off(1), status: "bogus" } },
  { op: "event", snapshot: { ...off(1), revision: -1 } }, { op: "event", snapshot: { ...off(1), revision: 1.5 } }, { op: "event", snapshot: { ...off(1), relics: [] } },
  { op: "event", snapshot: { ...off(1), sessionKey: 5 } }, { op: "event", snapshot: { ...off(1), reason: 7 } }, { op: "event", snapshot: { ...off(1), observedAtUnixMs: "1" } },
  { op: "event", snapshot: { ...off(1), relics: [1, 2, 3, 4].map((i) => ({ id: `heal:${i === 2 ? 9 : i}`, state: "unknown", pickupGameTime: null, nextSpawnGameTime: null, assumption: null })) } },
  { op: "event", snapshot: { ...off(1), relics: [1, 2, 3, 4].map((i) => ({ id: `heal:${i}`, state: "gone", pickupGameTime: null, nextSpawnGameTime: null, assumption: null })) } },
  { op: "event", snapshot: { ...off(1), relics: [1, 2, 3, 4].map((i) => ({ id: `heal:${i}`, state: "present", pickupGameTime: "x", nextSpawnGameTime: null, assumption: null })) } },
  { op: "event", snapshot: { ...off(1), relics: [1, 2, 3, 4].map((i) => ({ id: `heal:${i}`, state: "present", pickupGameTime: 1, nextSpawnGameTime: 2, assumption: "wiki-beam-2.5s" })) } },
  { op: "event", snapshot: { ...off(2), relics: [1, 2, 3, 4].map((i) => ({ id: `heal:${i}`, state: "present", pickupGameTime: 1, nextSpawnGameTime: 2, assumption: "other" })) } },
] });
addRelicCase("event-before-hydration-wins", { delay: true, ops: [{ op: "event", snapshot: relicSnapshot("waiting", 3) }, { op: "hydrate", snapshot: off(2) }] });
addRelicCase("hydration-before-event", { delay: true, ops: [{ op: "hydrate", snapshot: off(2) }, { op: "event", snapshot: relicSnapshot("waiting", 3) }] });
addRelicCase("setter-ok", { initial: off(0), ops: [{ op: "setter", enabled: true }, { op: "settle", snapshot: relicSnapshot("waiting", 1) }, { op: "setter", enabled: false }, { op: "settle", snapshot: off(2) }] });
addRelicCase("setter-reject", { initial: off(0), ops: [{ op: "setter", enabled: true }, { op: "settle", error: "disk full" }, { op: "refresh" }, { op: "event", snapshot: relicSnapshot("waiting", 1) }] });
addRelicCase("setter-invalid-reply", { initial: off(0), ops: [{ op: "setter", enabled: true }, { op: "settle", snapshot: { revision: 1 } }] });
addRelicCase("setter-stale-reply-keeps-the-newer-state", { initial: off(0), ops: [{ op: "setter", enabled: true }, { op: "event", snapshot: relicSnapshot("waiting", 4) }, { op: "settle", snapshot: off(3) }] });
addRelicCase("setter-while-unknown", { ops: [{ op: "setter", enabled: true }] });
addRelicCase("tracking-expires", { initial: off(0), ops: [
  { op: "event", snapshot: relicSnapshot("tracking", 1, { observedAtUnixMs: ORACLE_NOW }) },
  { op: "now", ms: ORACLE_NOW + 1200 }, { op: "live" }, { op: "now", ms: ORACLE_NOW + 1201 }, { op: "live" },
  { op: "now", ms: ORACLE_NOW - 1 }, { op: "live" }, { op: "event", snapshot: relicSnapshot("tracking", 2, { observedAtUnixMs: null }) },
  { op: "event", snapshot: relicSnapshot("tracking", 3, { observedAtUnixMs: ORACLE_NOW - 1, reason: "capture_error" }) },
] });
addRelicCase("languages", { initial: relicSnapshot("waiting", 1, { reason: "capture_error" }), ops: ["de", "es", "ko", "fr"].map((lang) => ({ op: "lang", lang })) });

// ---- loadscreen ---------------------------------------------------------------------------------------------
// Ops: change-ls {checked}, settle-ls {error?}, change-live {which, checked},
// settle-live {error?}, refresh, lang {lang}. `enabled`: true, false or
// {error}; `live`: [live, only], {error} or a malformed reply.
async function loadscreenEnv(wire) {
  const pending = {};
  const env = makeEnv({ lang: wire.lang || "en" });
  env.events = [];
  env.w.addEventListener("loading-view:enabled-changed", (event) => env.events.push(event.detail.enabled));
  env.setInvoke((command) => {
    if (command === "get_loadscreen_enabled") return wire.enabled?.error ? Promise.reject(new Error(wire.enabled.error)) : Promise.resolve(wire.enabled);
    if (command === "get_loadscreen_live_enabled") return wire.live?.error ? Promise.reject(new Error(wire.live.error)) : Promise.resolve(wire.live?.[0]);
    if (command === "get_loadscreen_live_only_enabled") return Promise.resolve(wire.live?.[1]);
    if (command === "set_loadscreen_enabled") { pending.ls = deferred(); return pending.ls.promise; }
    if (command === "set_loadscreen_live_enabled" || command === "set_loadscreen_live_only_enabled") { pending.live = deferred(); return pending.live.promise; }
    return undefined;
  });
  env.mount();
  await env.bind();
  env.pending = pending;
  return env;
}
const loadscreenView = (env) => ({
  ...cardOf(env.doc, "overlay-card-loadscreen", "ls-toggle", "overlay-card-loadscreen-status"),
  live: switchOf(env.doc, "ls-live-toggle"), only: switchOf(env.doc, "ls-live-only-toggle"),
  events: [...env.events],
  calls: env.calls.map((call) => call.command + (call.args && "enable" in call.args ? `:${call.args.enable}` : "")).filter((name) => name.includes("loadscreen")),
});
function addLoadscreenCase(id, spec) {
  addCase(`loadscreen/${id}`, spec, async (wire) => {
    const env = await loadscreenEnv(wire);
    const views = [loadscreenView(env)];
    for (const op of wire.ops) {
      if (op.op === "change-ls") env.change("ls-toggle", op.checked);
      else if (op.op === "settle-ls") { if (op.error) env.pending.ls.reject(new Error(op.error)); else env.pending.ls.resolve(null); }
      else if (op.op === "change-live") env.change(op.which === "only" ? "ls-live-only-toggle" : "ls-live-toggle", op.checked);
      else if (op.op === "settle-live") { if (op.error) env.pending.live.reject(new Error(op.error)); else env.pending.live.resolve(null); }
      else if (op.op === "refresh") env.cards.refresh();
      else if (op.op === "lang") { env.setLang(op.lang); env.cards.refresh(); }
      await tick();
      views.push(loadscreenView(env));
    }
    env.close();
    return views;
  });
}
addLoadscreenCase("hydrated", { enabled: true, live: [true, true], ops: [] });
addLoadscreenCase("hydrated-live-off", { enabled: true, live: [false, true], ops: [] });
addLoadscreenCase("hydrated-only-off", { enabled: false, live: [true, false], ops: [] });
addLoadscreenCase("enabled-failure-stays-unknown", { enabled: { error: "offline" }, live: [true, true], ops: [{ op: "change-ls", checked: true }, { op: "refresh" }] });
addLoadscreenCase("enabled-malformed-stays-unknown", { enabled: "yes", live: [true, true], ops: [] });
addLoadscreenCase("live-failure", { enabled: true, live: { error: "offline" }, ops: [{ op: "change-live", which: "live", checked: false }, { op: "refresh" }] });
addLoadscreenCase("live-malformed", { enabled: true, live: ["yes", true], ops: [] });
addLoadscreenCase("window-switch-ok", { enabled: true, live: [true, true], ops: [{ op: "change-ls", checked: false }, { op: "settle-ls" }, { op: "change-ls", checked: true }, { op: "settle-ls" }] });
addLoadscreenCase("window-switch-reject", { enabled: true, live: [true, true], ops: [{ op: "change-ls", checked: false }, { op: "settle-ls", error: "denied" }, { op: "refresh" }] });
addLoadscreenCase("live-switch-ok", { enabled: true, live: [true, true], ops: [{ op: "change-live", which: "live", checked: false }, { op: "settle-live" }, { op: "change-live", which: "live", checked: true }, { op: "settle-live" }] });
addLoadscreenCase("live-switch-reject-keeps-the-title", { enabled: true, live: [true, true], ops: [{ op: "change-live", which: "live", checked: false }, { op: "settle-live", error: "failed" }, { op: "lang", lang: "de" }, { op: "change-live", which: "live", checked: false }, { op: "settle-live" }] });
addLoadscreenCase("only-switch-ok", { enabled: true, live: [true, true], ops: [{ op: "change-live", which: "only", checked: false }, { op: "settle-live" }, { op: "change-live", which: "only", checked: true }, { op: "settle-live" }] });
addLoadscreenCase("only-switch-reject", { enabled: true, live: [true, false], ops: [{ op: "change-live", which: "only", checked: true }, { op: "settle-live", error: "needs live" }] });
addLoadscreenCase("live-off-clears-only", { enabled: true, live: [true, true], ops: [{ op: "change-live", which: "live", checked: false }, { op: "settle-live" }, { op: "change-live", which: "only", checked: true }] });
addLoadscreenCase("changes-are-locked-while-a-live-write-runs", { enabled: true, live: [true, true], ops: [{ op: "change-live", which: "live", checked: false }, { op: "change-live", which: "only", checked: false }, { op: "change-live", which: "live", checked: true }, { op: "settle-live" }] });
addLoadscreenCase("window-switch-and-live-switch-are-independent", { enabled: true, live: [true, true], ops: [{ op: "change-ls", checked: false }, { op: "change-live", which: "live", checked: false }, { op: "settle-ls" }, { op: "settle-live" }] });
addLoadscreenCase("languages", { enabled: true, live: [true, true], ops: ["de", "es", "ko", "fr"].map((lang) => ({ op: "lang", lang })) });

// ---- hold rows, hotkeys, polled keys ----------------------------------------------------------------------------
// monitor/*: the keys the module hands to set_monitored_keys after a bind, for
// stored hold and hotkey values.
const monitorSeeds = {
  default: {}, "hold-default-corrupt-entry": { overlayHold_v1: JSON.stringify({ panel: { mode: "weird", key: 5 } }) },
  always: { overlayHold_v1: JSON.stringify({ panel: { mode: "always", key: "Tab" } }) },
  "all-always": { overlayHold_v1: JSON.stringify(Object.fromEntries(["panel", "skills", "itemdiff", "wards", "timers", "inhibitors", "jungler", "jungle-route"].map((id) => [id, { mode: "always", key: "C" }]))) },
  distinct: { overlayHold_v1: JSON.stringify({ panel: { mode: "hold", key: "X" }, skills: { mode: "hold", key: "C" }, timers: { mode: "hold", key: "X" }, wards: { mode: "hold", key: "V" } }) },
  empty: { overlayHold_v1: "{}" },
  hotkeys: { buildHotkeys_v1: JSON.stringify({ previous: "F5", next: "F6" }) },
  "hotkeys-equal": { buildHotkeys_v1: JSON.stringify({ previous: "F5", next: "F5" }) },
  "hotkeys-and-always": { overlayHold_v1: JSON.stringify({ panel: { mode: "always", key: "Y" } }), buildHotkeys_v1: JSON.stringify({ previous: "Tab", next: "X" }) },
  "hotkeys-bad-type": { buildHotkeys_v1: JSON.stringify({ previous: 4, next: ["x"] }) },
  "hold-not-json": { overlayHold_v1: "{nope" },
  "hold-null": { overlayHold_v1: "null" },
  "hold-array": { overlayHold_v1: "[1,2]" },
};
for (const [name, values] of Object.entries(monitorSeeds)) {
  addCase(`monitor/bind-${name}`, { values }, async (wire) => {
    const env = makeEnv({ values: wire.values });
    env.mount();
    await env.bind();
    const out = {
      keys: env.calls.filter((call) => call.command === "set_monitored_keys").map((call) => [...call.args.keys]),
      holdStored: env.store.get("overlayHold_v1") ?? null,
      hotkeysStored: env.store.get("buildHotkeys_v1") ?? null,
      rows: [...env.doc.querySelectorAll(".hold-row")].map((row) => ({ panel: row.dataset.panel, mode: row.querySelector(".hold-mode").value, key: row.querySelector(".hold-key").value, keyDisabled: row.querySelector(".hold-key").disabled })),
      selects: ["previous", "next"].map((direction) => env.doc.getElementById(`build-hotkey-${direction}`).value),
    };
    env.close();
    return out;
  });
}
// monitor/sequence: storage changes after the bind. Ops: remote {key, value}, fail {on}, set-hold / set-hotkey through the controls.
addCase("monitor/signature", {
  ops: [
    { op: "remote", key: "overlayHold_v1", value: JSON.stringify({ panel: { mode: "hold", key: "C" } }) },
    { op: "remote", key: "overlayHold_v1", value: JSON.stringify({ panel: { mode: "hold", key: "C" }, skills: { mode: "hold", key: "Tab" } }) },
    { op: "remote", key: "overlayHold_v1", value: JSON.stringify({ panel: { mode: "hold", key: "C" } }) },
    { op: "remote", key: "buildHotkeys_v1", value: JSON.stringify({ previous: "F1", next: "" }) },
    { op: "remote", key: "buildHotkeys_v1", value: JSON.stringify({ previous: "F1", next: "" }) },
    { op: "remote", key: "overlayOpacity_v1", value: "70" },
    { op: "remote", key: "overlayHold_v1", value: null },
  ],
}, async (wire) => {
  const env = makeEnv();
  env.mount();
  await env.bind();
  const steps = [];
  for (const op of wire.ops) {
    env.remote(op.key, op.value);
    await tick();
    steps.push(env.calls.filter((call) => call.command === "set_monitored_keys").map((call) => [...call.args.keys]));
  }
  env.close();
  return steps;
});
addCase("monitor/failed-push-retries", {}, async () => {
  const env = makeEnv();
  let fail = true;
  env.setInvoke((command) => (command === "set_monitored_keys" && fail ? Promise.reject("no hold poller") : undefined));
  env.mount();
  await env.bind();
  const afterBind = { calls: env.count("set_monitored_keys"), status: textOf(env.doc, "build-hotkeys-status"), statusKey: env.doc.getElementById("build-hotkeys-status").dataset.i18n ?? null, logs: [...env.logs] };
  env.remote("overlayHold_v1", JSON.stringify({ panel: { mode: "hold", key: "Tab" } }));
  await tick();
  fail = false;
  env.remote("overlayHold_v1", JSON.stringify({ panel: { mode: "hold", key: "Tab" }, skills: { mode: "hold", key: "Tab" } }));
  await tick();
  const out = { afterBind, calls: env.calls.filter((call) => call.command === "set_monitored_keys").map((call) => [...call.args.keys]), logs: [...env.logs] };
  env.close();
  return out;
});

// hold/save: a row's selects write overlayHold_v1. Ops: row {panel, mode, key}.
function addHoldCase(id, spec) {
  addCase(`hold/${id}`, spec, async (wire) => {
    const env = makeEnv({ values: wire.values || {} });
    env.mount();
    await env.bind();
    const steps = [];
    for (const op of wire.ops) {
      const row = [...env.doc.querySelectorAll(".hold-row")].find((candidate) => candidate.dataset.panel === op.panel);
      const target = row.querySelector(op.select === "key" ? ".hold-key" : ".hold-mode");
      target.value = op.value;
      target.dispatchEvent(new env.w.Event("change"));
      await tick();
      steps.push({
        stored: env.store.get("overlayHold_v1") ?? null,
        rows: [...env.doc.querySelectorAll(".hold-row")].map((candidate) => [candidate.querySelector(".hold-mode").value, candidate.querySelector(".hold-key").value, candidate.querySelector(".hold-key").disabled]),
        keys: env.calls.filter((call) => call.command === "set_monitored_keys").map((call) => [...call.args.keys]),
        cardStatus: textOf(env.doc, `overlay-card-${row.closest("[data-overlay-card]").dataset.overlayCard}-status`),
        cardState: row.closest("[data-overlay-card]").dataset.state,
      });
    }
    env.close();
    return steps;
  });
}
addHoldCase("mode-always", { ops: [{ panel: "panel", select: "mode", value: "always" }] });
addHoldCase("mode-back-to-hold", { ops: [{ panel: "skills", select: "mode", value: "always" }, { panel: "skills", select: "mode", value: "hold" }] });
addHoldCase("key-per-panel", { ops: [{ panel: "timers", select: "key", value: "V" }, { panel: "wards", select: "key", value: "Space" }, { panel: "jungle-route", select: "key", value: "CapsLock" }] });
addHoldCase("existing-document-is-kept", { values: { overlayHold_v1: JSON.stringify({ itemdiff: { mode: "always", key: "X" }, extra: { mode: "hold", key: "Q" } }) }, ops: [{ panel: "panel", select: "key", value: "Y" }] });
addHoldCase("corrupt-document-is-replaced", { values: { overlayHold_v1: "{nope" }, ops: [{ panel: "inhibitors", select: "key", value: "Ctrl" }] });
addHoldCase("array-document", { values: { overlayHold_v1: "[1]" }, ops: [{ panel: "jungler", select: "mode", value: "always" }] });
addHoldCase("null-document-is-empty", { values: { overlayHold_v1: "null" }, ops: [{ panel: "timers", select: "mode", value: "always" }] });
addHoldCase("every-panel", { ops: ["panel", "skills", "itemdiff", "timers", "inhibitors", "jungler", "wards", "jungle-route"].map((panel) => ({ panel, select: "key", value: "C" })) });

// hotkeys/change: the two selects. Ops: select {which, value}.
function addHotkeyCase(id, spec) {
  addCase(`hotkeys/${id}`, spec, async (wire) => {
    const env = makeEnv({ values: wire.values || {}, lang: wire.lang || "en" });
    env.mount();
    await env.bind();
    const steps = [];
    for (const op of wire.ops) {
      const select = env.doc.getElementById(`build-hotkey-${op.which}`);
      select.value = op.value;
      select.dispatchEvent(new env.w.Event("change"));
      await tick();
      const status = env.doc.getElementById("build-hotkeys-status");
      steps.push({
        previous: env.doc.getElementById("build-hotkey-previous").value, next: env.doc.getElementById("build-hotkey-next").value,
        stored: env.store.get("buildHotkeys_v1") ?? null, statusKey: status.dataset.i18n ?? null, status: status.textContent,
        keys: env.calls.filter((call) => call.command === "set_monitored_keys").map((call) => [...call.args.keys]),
      });
    }
    env.close();
    return steps;
  });
}
addHotkeyCase("assign-and-clear", { ops: [{ which: "previous", value: "F5" }, { which: "next", value: "F6" }, { which: "previous", value: "" }] });
addHotkeyCase("conflict-clears-the-other", { ops: [{ which: "previous", value: "X" }, { which: "next", value: "X" }, { which: "previous", value: "X" }] });
addHotkeyCase("conflict-on-the-unassigned-pair-is-none", { ops: [{ which: "previous", value: "" }, { which: "next", value: "" }] });
addHotkeyCase("stored-values", { values: { buildHotkeys_v1: JSON.stringify({ previous: "Tab", next: "Shift" }) }, ops: [{ which: "next", value: "Tab" }] });
addHotkeyCase("stored-unknown-key-shows-unassigned", { values: { buildHotkeys_v1: JSON.stringify({ previous: "F13", next: "Z" }) }, ops: [{ which: "previous", value: "A" }] });
addHotkeyCase("languages", { lang: "de", ops: [{ which: "previous", value: "F1" }, { which: "next", value: "F1" }] });

// ---- preflight ------------------------------------------------------------------------------------------------------------
// Seeds: the stored values, the loading-screen switch, the jungle config, the
// master state and the fullscreen hint.
function addPreflightCase(id, spec) {
  addCase(`preflight/${id}`, spec, async (wire) => {
    const env = makeEnv({ lang: wire.lang || "en", values: wire.values || {} });
    if (wire.control) env.w.overlayControl.accept(wire.control);
    if (wire.control === null) env.w.overlayControl = env.w.OverlayControl.create();
    env.setFullscreen(!!wire.fullscreen);
    env.setInvoke((command) => (command === "get_loadscreen_enabled" ? Promise.resolve(wire.loadscreen ?? true) : undefined));
    if (wire.jungle) env.setJungleLoad(async () => env.jungleSnapshot({ config: { enabled: true, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 }, status: "waiting_game", revision: 1 }));
    env.mount();
    await env.controller.connect();
    await env.bind();
    const row = (id) => {
      const node = env.doc.getElementById(id);
      return { chip: node.children[0].className, chipText: node.children[0].textContent, chipKey: node.children[0].dataset.i18n ?? null, text: node.children[1].textContent };
    };
    const out = {
      modules: row("overlay-preflight-modules"), hold: row("overlay-preflight-hold"), fullscreen: row("overlay-preflight-fullscreen"),
      changeHidden: env.doc.getElementById("overlay-preflight-change").hidden,
      result: { cls: env.doc.getElementById("overlay-preflight-result").className, key: env.doc.getElementById("overlay-preflight-result").dataset.i18n, text: textOf(env.doc, "overlay-preflight-result") },
    };
    env.close();
    return out;
  });
}
const allOff = { itemProgress_v1: "0", skills_v1: "0", itemdiff_v1: "0", timers_v1: "0", inhibitors_v1: "0", mayhemTier_v1: "0", wards_v1: "0", jungleRoute_v1: "0" };
addPreflightCase("defaults", {});
addPreflightCase("all-modules-off", { values: allOff, loadscreen: false });
addPreflightCase("all-modules-on", { values: { mayhemTier_v1: "1", wards_v1: "1", jungleRoute_v1: "1" }, jungle: true, loadscreen: true });
addPreflightCase("only-loadscreen", { values: allOff, loadscreen: true });
addPreflightCase("only-jungle", { values: allOff, loadscreen: false, jungle: true });
addPreflightCase("master-off", { control: { enabled: false, revision: 3 } });
addPreflightCase("master-unknown", { control: null });
addPreflightCase("fullscreen-hint", { fullscreen: true });
addPreflightCase("fullscreen-and-master-off", { fullscreen: true, control: { enabled: false, revision: 1 } });
addPreflightCase("all-always", { values: { overlayHold_v1: JSON.stringify(Object.fromEntries(["panel", "skills", "itemdiff", "wards", "timers", "inhibitors", "jungler", "jungle-route"].map((id) => [id, { mode: "always", key: "Tab" }]))) } });
addPreflightCase("some-hold", { values: { overlayHold_v1: JSON.stringify({ panel: { mode: "always", key: "Tab" }, skills: { mode: "always", key: "Tab" } }) } });
addPreflightCase("one-module", { values: { ...allOff, skills_v1: "1" }, loadscreen: false });
addPreflightCase("languages-de", { lang: "de", values: { skills_v1: "0" } });
addPreflightCase("languages-ko", { lang: "ko", fullscreen: true });
addPreflightCase("languages-es", { lang: "es", values: allOff, loadscreen: false });

// ---- jungle: the controller ---------------------------------------------------------------------------------------------------
// Ops: event {snapshot}, connect {load}, set {id, patch}, settle {id, snapshot}|{id, error}, now {ms}.
const jungleConfig = (patch = {}) => ({ enabled: false, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15, ...patch });
const jsnap = (revision, patch = {}) => ({
  schemaVersion: 1, revision, sessionKey: null, gameTime: null, status: "disabled", reason: null, config: jungleConfig(),
  observedAtUnixMs: 0, geometry: null, jungler: null, probability: null, sighting: null, ...patch,
});
const controllerView = (env) => {
  const current = env.controller.get();
  return {
    current: current && { revision: current.revision, status: current.status, reason: current.reason, sessionKey: current.sessionKey, gameTime: current.gameTime, config: current.config, observedAtUnixMs: current.observedAtUnixMs },
    error: env.controller.getError(), configError: env.controller.getConfigError(), pending: env.controller.isPending(), effective: env.controller.effectiveConfig(),
    live: env.controller.isGameLive(env.jungleNow()),
  };
};
function addControllerCase(id, spec) {
  addCase(`jungle/controller-${id}`, spec, async (wire) => {
    const env = makeEnv();
    env.jungleNow = () => (wire.now ?? ORACLE_NOW);
    let nowMs = wire.now ?? ORACLE_NOW;
    env.setJungleNow(nowMs);
    env.jungleNow = () => nowMs;
    const saves = new Map();
    env.setJungleSave((config) => { const d = deferred(); saves.set(config, d); return d.promise; });
    // The outcome of every setConfig call, written when its promise settles.
    const outcomes = {};
    const views = [controllerView(env)];
    for (const op of wire.ops) {
      let extra = null;
      if (op.op === "event") extra = { accepted: env.controller.accept(op.snapshot, "event") };
      else if (op.op === "snapshot") extra = { accepted: env.controller.accept(op.snapshot, "snapshot") };
      else if (op.op === "connect") {
        env.setJungleLoad(async () => { if (op.load?.error) throw new Error(op.load.error); return op.load?.snapshot; });
        await env.controller.connect();
      } else if (op.op === "set") {
        env.controller.setConfig(op.patch).then(
          (value) => { outcomes[op.id] = { ok: true, revision: value?.revision ?? null }; },
          (error) => { outcomes[op.id] = { ok: false, message: String(error.message || error) }; },
        );
        extra = { synchronous: saves.size };
      } else if (op.op === "settle") {
        const key = [...saves.keys()][op.index];
        if (op.error) saves.get(key).reject(new Error(op.error)); else saves.get(key).resolve(op.snapshot);
      } else if (op.op === "now") { nowMs = op.ms; env.setJungleNow(op.ms); }
      await tick();
      views.push({ ...controllerView(env), extra, settled: { ...outcomes }, savedConfigs: [...saves.keys()].map((config) => ({ ...config })) });
    }
    env.close();
    return views;
  });
}
addControllerCase("hydration", { ops: [{ op: "connect", load: { snapshot: jsnap(0) } }] });
addControllerCase("hydration-failure-sets-the-error", { ops: [{ op: "connect", load: { error: "offline" } }] });
addControllerCase("hydration-invalid-sets-the-error", { ops: [{ op: "connect", load: { snapshot: { revision: 1 } } }] });
addControllerCase("accepts-only-newer-revisions", { ops: [{ op: "event", snapshot: jsnap(3) }, { op: "event", snapshot: jsnap(3) }, { op: "event", snapshot: jsnap(2) }, { op: "event", snapshot: jsnap(4) }] });
addControllerCase("invalid-snapshots-are-dropped", { ops: [
  { op: "event", snapshot: null }, { op: "event", snapshot: { ...jsnap(1), schemaVersion: 2 } }, { op: "event", snapshot: { ...jsnap(1), status: "bogus" } },
  { op: "event", snapshot: { ...jsnap(1), revision: -1 } }, { op: "event", snapshot: { ...jsnap(1), config: { enabled: true } } },
  { op: "event", snapshot: { ...jsnap(1), observedAtUnixMs: -5 } }, { op: "event", snapshot: { ...jsnap(1), sessionKey: 3 } },
  { op: "event", snapshot: { ...jsnap(1), config: jungleConfig({ lostAfterSeconds: "x" }) } }, { op: "event", snapshot: jsnap(1, { config: jungleConfig({ lostAfterSeconds: 4 }) }) },
  { op: "event", snapshot: jsnap(2, { config: jungleConfig({ lostAfterSeconds: 999 }) }) }, { op: "event", snapshot: jsnap(3, { config: jungleConfig({ lostAfterSeconds: 12.6 }) }) },
] });
addControllerCase("set-before-load-fails", { ops: [{ op: "set", id: "a", patch: { enabled: true } }] });
addControllerCase("set-ok", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { enabled: true } }, { op: "settle", index: 0, snapshot: jsnap(2, { config: jungleConfig({ enabled: true }), status: "waiting_game" }) }] });
addControllerCase("set-reject-keeps-the-error", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { heatmapEnabled: false } }, { op: "settle", index: 0, error: "denied" }] });
addControllerCase("set-invalid-reply", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { enabled: true } }, { op: "settle", index: 0, snapshot: { revision: 2 } }] });
addControllerCase("set-validates-the-patch", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { lostAfterSeconds: 5 } }, { op: "set", id: "b", patch: { lostAfterSeconds: 301 } }, { op: "set", id: "c", patch: { lostAfterSeconds: 20 } }] });
addControllerCase("set-patches-stack-on-the-pending-config", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { enabled: true } }, { op: "set", id: "b", patch: { calloutsEnabled: false } }, { op: "settle", index: 0, snapshot: jsnap(2, { config: jungleConfig({ enabled: true }) }) }, { op: "settle", index: 1, snapshot: jsnap(3, { config: jungleConfig({ enabled: true, calloutsEnabled: false }) }) }] });
addControllerCase("set-older-reply-after-a-newer-one", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { enabled: true } }, { op: "set", id: "b", patch: { heatmapEnabled: false } }, { op: "settle", index: 1, snapshot: jsnap(3, { config: jungleConfig({ enabled: true, heatmapEnabled: false }) }) }, { op: "settle", index: 0, snapshot: jsnap(2, { config: jungleConfig({ enabled: true }) }) }] });
addControllerCase("set-older-failure-after-a-newer-one", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { enabled: true } }, { op: "set", id: "b", patch: { heatmapEnabled: false } }, { op: "settle", index: 0, error: "stale" }, { op: "settle", index: 1, snapshot: jsnap(2, { config: jungleConfig({ enabled: true, heatmapEnabled: false }) }) }] });
addControllerCase("set-newer-failure-after-an-older-ok", { ops: [{ op: "event", snapshot: jsnap(1) }, { op: "set", id: "a", patch: { enabled: true } }, { op: "set", id: "b", patch: { heatmapEnabled: false } }, { op: "settle", index: 0, snapshot: jsnap(2, { config: jungleConfig({ enabled: true }) }) }, { op: "settle", index: 1, error: "disk" }] });
addControllerCase("game-live", { ops: [
  { op: "event", snapshot: jsnap(1, { status: "tracking", sessionKey: "s1", gameTime: 100, observedAtUnixMs: ORACLE_NOW }) },
  { op: "now", ms: ORACLE_NOW + 15000 }, { op: "now", ms: ORACLE_NOW + 15001 },
  { op: "event", snapshot: jsnap(2, { status: "tracking", sessionKey: "s1", gameTime: 101, observedAtUnixMs: ORACLE_NOW + 15001 }) },
  { op: "event", snapshot: jsnap(3, { status: "waiting_game", sessionKey: "s1", gameTime: 102, observedAtUnixMs: ORACLE_NOW + 15001 }) },
  { op: "event", snapshot: jsnap(4, { status: "needs_calibration", sessionKey: null, gameTime: 102, observedAtUnixMs: ORACLE_NOW + 15001 }) },
  { op: "event", snapshot: jsnap(5, { status: "loading_icons", sessionKey: "s2", gameTime: null, observedAtUnixMs: ORACLE_NOW + 10000 }) },
  { op: "now", ms: ORACLE_NOW + 25000 }, { op: "now", ms: ORACLE_NOW + 25001 },
  { op: "event", snapshot: jsnap(6, { status: "unsupported", sessionKey: "s2", gameTime: 5, observedAtUnixMs: 0 }) },
] });
addControllerCase("game-clock-follows-the-reported-time", { ops: [
  { op: "event", snapshot: jsnap(1, { status: "tracking", sessionKey: "s1", gameTime: 10, observedAtUnixMs: ORACLE_NOW - 5000 }) },
  { op: "now", ms: ORACLE_NOW + 10000 }, { op: "event", snapshot: jsnap(2, { status: "tracking", sessionKey: "s1", gameTime: 10, observedAtUnixMs: ORACLE_NOW + 10000 }) },
  { op: "now", ms: ORACLE_NOW + 20000 }, { op: "event", snapshot: jsnap(3, { status: "tracking", sessionKey: "s1", gameTime: 11, observedAtUnixMs: ORACLE_NOW + 19000 }) },
  { op: "event", snapshot: jsnap(4, { status: "tracking", sessionKey: "s2", gameTime: 11, observedAtUnixMs: ORACLE_NOW + 40000 }) },
] });

// jungle/validate-proposal, merge-calibration, confidence: the pure helpers.
const proposals = {
  ok: { layoutKey: "1920x1080", rect: { x: 10, y: 20, width: 200, height: 210 }, confidence: 0.91 },
  "percent-confidence": { layoutKey: "1920x1080", rect: { x: 10, y: 20, width: 200, height: 210 }, confidence: 87.4 },
  "confidence-one": { layoutKey: "a", rect: { x: 0, y: 0, width: 64, height: 64 }, confidence: 1 },
  "confidence-zero": { layoutKey: "a", rect: { x: 0, y: 0, width: 1200, height: 1200 }, confidence: 0 },
  "no-layout": { layoutKey: "", rect: { x: 0, y: 0, width: 100, height: 100 }, confidence: 0.5 },
  "layout-not-string": { layoutKey: 4, rect: { x: 0, y: 0, width: 100, height: 100 }, confidence: 0.5 },
  "negative-x": { layoutKey: "a", rect: { x: -1, y: 0, width: 100, height: 100 }, confidence: 0.5 },
  "too-small": { layoutKey: "a", rect: { x: 0, y: 0, width: 63, height: 100 }, confidence: 0.5 },
  "too-large": { layoutKey: "a", rect: { x: 0, y: 0, width: 100, height: 1201 }, confidence: 0.5 },
  "confidence-over": { layoutKey: "a", rect: { x: 0, y: 0, width: 100, height: 100 }, confidence: 100.5 },
  "confidence-negative": { layoutKey: "a", rect: { x: 0, y: 0, width: 100, height: 100 }, confidence: -0.1 },
  "rect-missing": { layoutKey: "a", confidence: 0.5 },
  "rect-text": { layoutKey: "a", rect: { x: "0", y: 0, width: 100, height: 100 }, confidence: 0.5 },
  "not-an-object": null,
  extra: { layoutKey: "k", rect: { x: 1.5, y: 2.5, width: 100.25, height: 99.75, other: 1 }, confidence: 0.333, more: true },
};
for (const [name, value] of Object.entries(proposals)) {
  addCase(`jungle/proposal-${name}`, { value }, async (wire) => {
    const env = makeEnv();
    const api = env.w.JungleTracker;
    const result = api.validateProposal(wire.value);
    const out = { valid: result ? JSON.parse(JSON.stringify(result)) : null, percent: result ? api.confidencePercent(result.confidence) : null };
    env.close();
    return out;
  });
}
const mergeSeeds = {
  empty: [{}, "1920x1080", { x: 5, y: 6, width: 200, height: 210 }],
  "keeps-others": [{ a: { rect: { x: 1, y: 1, width: 100, height: 100 }, anchors: { x: 1 } } }, "b", { x: 5, y: 6, width: 200, height: 210 }],
  "keeps-anchors-for-a-close-frame": [{ k: { rect: { x: 10, y: 10, width: 200, height: 200 }, anchors: { drag: [1, 2] } } }, "k", { x: 12, y: 11, width: 203, height: 202 }],
  "drops-anchors-for-a-far-frame": [{ k: { rect: { x: 10, y: 10, width: 200, height: 200 }, anchors: { drag: [1, 2] } } }, "k", { x: 30, y: 11, width: 203, height: 202 }],
  "tolerance-edge": [{ k: { rect: { x: 0, y: 0, width: 100, height: 100 }, anchors: { n: 1 } } }, "k", { x: 3, y: 3, width: 103, height: 103 }],
  "tolerance-over-the-edge": [{ k: { rect: { x: 0, y: 0, width: 100, height: 100 }, anchors: { n: 1 } } }, "k", { x: 3.5, y: 3, width: 103, height: 103 }],
  "old-without-rect": [{ k: { anchors: { n: 1 } } }, "k", { x: 1, y: 1, width: 100, height: 100 }],
  "old-rect-not-numbers": [{ k: { rect: { x: "1", y: 1, width: 100, height: 100 }, anchors: { n: 1 } } }, "k", { x: 1, y: 1, width: 100, height: 100 }],
  "anchors-is-an-array": [{ k: { rect: { x: 1, y: 1, width: 100, height: 100 }, anchors: [1] } }, "k", { x: 1, y: 1, width: 100, height: 100 }],
  "array-document": [[1, 2], "k", { x: 1, y: 1, width: 100, height: 100 }],
  "null-document": [null, "k", { x: 1, y: 1, width: 100, height: 100 }],
  "twenty-one-layouts": [Object.fromEntries(Array.from({ length: 20 }, (_, i) => [`l${i}`, { rect: { x: i, y: i, width: 100, height: 100 }, anchors: {} }])), "new", { x: 1, y: 1, width: 100, height: 100 }],
  "replacing-at-twenty": [Object.fromEntries(Array.from({ length: 20 }, (_, i) => [`l${i}`, { rect: { x: i, y: i, width: 100, height: 100 }, anchors: {} }])), "l7", { x: 1, y: 1, width: 100, height: 100 }],
  "twenty-five-layouts": [Object.fromEntries(Array.from({ length: 25 }, (_, i) => [`l${i}`, { rect: { x: i, y: i, width: 100, height: 100 }, anchors: {} }])), "l3", { x: 1, y: 1, width: 100, height: 100 }],
  "numeric-keys": [{ "5": { rect: { x: 1, y: 1, width: 100, height: 100 }, anchors: {} }, a: { rect: { x: 1, y: 1, width: 100, height: 100 }, anchors: {} } }, "7", { x: 1, y: 1, width: 100, height: 100 }],
};
for (const [name, [all, layoutKey, rect]] of Object.entries(mergeSeeds)) {
  addCase(`jungle/merge-${name}`, { all, layoutKey, rect }, async (wire) => {
    const env = makeEnv();
    const merged = env.w.JungleTracker.mergeCalibration(wire.all, { layoutKey: wire.layoutKey, rect: wire.rect, confidence: 0.9 });
    const out = { text: JSON.stringify(merged), keys: Object.keys(merged) };
    env.close();
    return out;
  });
}

// ---- jungle: the settings binder -----------------------------------------------------------------------------------------------------------------
// Ops: snapshot {snapshot}, toggle {which, checked}, save-settle {index, snapshot}|{index, error}, lost-input {value}, lost-change {value},
// open, detect, detect-settle {value}|{error}, confirm, discard, context {value}, game {inGame, canOpen, speech}, live,
// flush-fail {on}, lang {lang}, now {ms}.
const calContext = (patch = {}) => ({ layoutKey: "1920x1080", clientRect: { x: 0, y: 0, width: 1920, height: 1080 }, liveSessionKey: "ls", gameId: 7, ...patch });
const trackingSnapshot = (revision, patch = {}) => jsnap(revision, { status: "tracking", sessionKey: "sess", gameTime: 120, observedAtUnixMs: ORACLE_NOW, config: jungleConfig({ enabled: true }), ...patch });
const settingsView = (env) => {
  const doc = env.doc, at = (id) => doc.getElementById(id);
  const node = (id) => ({ checked: at(id).checked, disabled: at(id).disabled });
  return {
    enabled: node("jungle-enabled"), heatmap: node("jungle-heatmap"), callouts: node("jungle-callouts"),
    lost: { value: at("jungle-lost-after").value, disabled: at("jungle-lost-after").disabled, text: textOf(doc, "jungle-lost-after-val") },
    status: textOf(doc, "jungle-status"), calloutsStatus: textOf(doc, "jungle-callouts-status"),
    open: at("jungle-open-minimap").disabled, detect: at("jungle-detect").disabled, calStatus: textOf(doc, "jungle-calibration-status"),
    proposalHidden: at("jungle-proposal").hidden, proposalText: textOf(doc, "jungle-proposal-text"), confirm: at("jungle-confirm").disabled,
    card: cardOf(doc, "jungle-settings", "jungle-enabled", "overlay-card-jungler-status"),
    opened: env.jungleState.opened,
    saves: env.jungleSaves.map((config) => ({ ...config })),
    calibration: env.store.get("minimapCalibration_v1") ?? null,
  };
};
function addSettingsCase(id, spec) {
  addCase(`jungle/settings-${id}`, spec, async (wire) => {
    const hold = [];
    const env = makeEnv({ lang: wire.lang || "en", values: wire.values || {} });
    env.setJungleNow(ORACLE_NOW);
    env.setJungleSave((config) => { const d = deferred(); hold.push(d); return wire.autoSave === false ? d.promise : Promise.resolve(env.jungleSnapshot({ ...wire.saveReply?.(config), config, revision: 100 + hold.length, status: config.enabled ? "waiting_game" : "disabled" })); });
    env.setJungleLoad(async () => wire.initial ?? jsnap(0));
    env.mount();
    env.runLoadingView();
    await env.controller.connect();
    await env.bind();
    env.settings = bindJungle(env, { ...(wire.state || {}), context: wire.context ?? null });
    await tick();
    const views = [settingsView(env)];
    const state = env.jungleState;
    for (const op of wire.ops) {
      if (op.op === "snapshot") env.jungleEvent(op.snapshot);
      else if (op.op === "toggle") env.change(`jungle-${op.which === "enabled" ? "enabled" : op.which}`, op.checked);
      else if (op.op === "save-settle") { if (op.error) hold[op.index].reject(new Error(op.error)); else hold[op.index].resolve(op.snapshot); }
      else if (op.op === "lost-input") { const slider = env.doc.getElementById("jungle-lost-after"); slider.value = op.value; slider.dispatchEvent(new env.w.Event("input")); }
      else if (op.op === "lost-change") { const slider = env.doc.getElementById("jungle-lost-after"); slider.value = op.value; slider.dispatchEvent(new env.w.Event("change")); }
      else if (op.op === "open") env.click("jungle-open-minimap");
      else if (op.op === "detect") env.click("jungle-detect");
      else if (op.op === "detect-settle") { if (op.error) state.detect.reject(new Error(op.error)); else state.detect.resolve(op.value); }
      else if (op.op === "confirm") env.click("jungle-confirm");
      else if (op.op === "discard") env.click("jungle-discard");
      else if (op.op === "context") { state.context = op.value; env.settings.render(); }
      else if (op.op === "game") { Object.assign(state, { inGame: op.inGame ?? state.inGame, canOpen: op.canOpen ?? state.canOpen, speech: op.speech ?? state.speech }); env.settings.render(); }
      else if (op.op === "live") env.settings.render();
      else if (op.op === "flush-fail") env.setFlush(op.on ? () => Promise.reject(new Error("disk")) : async () => {});
      else if (op.op === "lang") { env.setLang(op.lang); env.cards.refresh(); env.settings.render(); }
      else if (op.op === "now") env.setJungleNow(op.ms);
      await tick();
      views.push(settingsView(env));
    }
    env.close();
    return views;
  });
}
const trackingOn = trackingSnapshot(1);
addSettingsCase("initial", { ops: [] });
addSettingsCase("initial-enabled", { initial: trackingOn, ops: [{ op: "live" }] });
addSettingsCase("initial-speech-unavailable", { initial: trackingOn, state: { speech: false }, ops: [{ op: "live" }] });
addSettingsCase("toggles-save", { ops: [{ op: "toggle", which: "enabled", checked: true }, { op: "toggle", which: "heatmap", checked: false }, { op: "toggle", which: "callouts", checked: false }] });
addSettingsCase("toggle-pending-then-ok", { autoSave: false, ops: [{ op: "toggle", which: "enabled", checked: true }, { op: "save-settle", index: 0, snapshot: jsnap(1, { config: jungleConfig({ enabled: true }), status: "waiting_game" }) }] });
addSettingsCase("toggle-pending-then-reject", { autoSave: false, ops: [{ op: "toggle", which: "heatmap", checked: false }, { op: "save-settle", index: 0, error: "denied" }, { op: "lang", lang: "de" }] });
addSettingsCase("slider-preview-then-commit", { initial: trackingOn, ops: [{ op: "lost-input", value: "25" }, { op: "live" }, { op: "lost-change", value: "25" }] });
addSettingsCase("slider-clamps-a-long-timeout", { initial: trackingSnapshot(1, { config: jungleConfig({ enabled: true, lostAfterSeconds: 120 }) }), ops: [{ op: "live" }] });
addSettingsCase("status-per-state", { ops: ["waiting_game", "unsupported", "needs_calibration", "loading_icons", "tracking", "unavailable"].map((status, i) => ({ op: "snapshot", snapshot: jsnap(i + 1, { status, reason: i % 2 ? "because" : null }) })) });
addSettingsCase("open-minimap", { ops: [{ op: "game", canOpen: false }, { op: "open" }, { op: "game", canOpen: true }, { op: "open" }] });
addSettingsCase("detect-needs-enabled-and-game", { ops: [{ op: "detect" }, { op: "snapshot", snapshot: trackingSnapshot(1) }, { op: "game", inGame: true }, { op: "context", value: calContext() }, { op: "detect" }] });
const ready = { initial: trackingSnapshot(1), state: { inGame: true }, context: calContext() };
addSettingsCase("detect-ok-then-confirm", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "confirm" }] });
addSettingsCase("detect-ok-then-discard", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "discard" }] });
addSettingsCase("detect-failure", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", error: "no minimap" }, { op: "lang", lang: "de" }] });
addSettingsCase("detect-invalid-proposal", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals["too-small"] }] });
addSettingsCase("detect-wrong-layout", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: { ...proposals.ok, layoutKey: "other" } }] });
addSettingsCase("detect-outside-the-client", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: { layoutKey: "1920x1080", rect: { x: 1800, y: 0, width: 200, height: 200 }, confidence: 0.9 } }] });
addSettingsCase("detect-context-changes-while-running", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "context", value: calContext({ gameId: 8 }) }, { op: "detect-settle", value: proposals.ok }] });
addSettingsCase("proposal-invalidated-by-a-new-context", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "context", value: calContext({ gameId: 9 }) }, { op: "confirm" }, { op: "context", value: calContext() }] });
addSettingsCase("proposal-invalidated-by-leaving-the-game", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "game", inGame: false }, { op: "game", inGame: true }] });
addSettingsCase("proposal-percent-confidence", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals["percent-confidence"] }] });
addSettingsCase("confirm-merges-into-existing-calibration", { ...ready, values: { minimapCalibration_v1: JSON.stringify({ other: { rect: { x: 1, y: 2, width: 100, height: 100 }, anchors: {} } }) }, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "confirm" }] });
addSettingsCase("confirm-keeps-anchors-of-a-close-frame", { ...ready, values: { minimapCalibration_v1: JSON.stringify({ "1920x1080": { rect: { x: 10, y: 20, width: 200, height: 210 }, anchors: { drag: [3, 4] } } }) }, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "confirm" }] });
addSettingsCase("confirm-flush-failure", { ...ready, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "flush-fail", on: true }, { op: "confirm" }, { op: "lang", lang: "ko" }] });
addSettingsCase("detect-blocked-while-saving", { ...ready, autoSave: false, ops: [{ op: "live" }, { op: "toggle", which: "heatmap", checked: false }, { op: "detect" }, { op: "save-settle", index: 0, snapshot: trackingSnapshot(2, { config: jungleConfig({ enabled: true, heatmapEnabled: false }) }) }, { op: "detect" }] });
addSettingsCase("corrupt-calibration-store", { ...ready, values: { minimapCalibration_v1: "{nope" }, ops: [{ op: "live" }, { op: "detect" }, { op: "detect-settle", value: proposals.ok }, { op: "confirm" }] });
addSettingsCase("languages", { ...ready, ops: [{ op: "live" }, { op: "lang", lang: "de" }, { op: "lang", lang: "es" }, { op: "lang", lang: "ko" }, { op: "lang", lang: "fr" }] });

// ---- calibration: the loading-screen controls -----------------------------------------------------------------------------------------------------------
// Seeds: the stored loadingCalibration_v1 text. Ops: on {checked}, input {key, value}, reset.
const calibrationView = (env) => {
  const doc = env.doc, at = (id) => doc.getElementById(id);
  return {
    on: at("ls-calibration-on").checked,
    inputs: ["scale", "x", "y"].map((key) => at(`ls-calibration-${key}`).value),
    outputs: ["scale", "x", "y"].map((key) => at(`ls-calibration-${key}-value`).textContent),
    preview: lines(tree(at("ls-calibration-preview"))),
    stored: env.store.get("loadingCalibration_v1") ?? null,
  };
};
function addCalibrationCase(id, spec) {
  addCase(`calibration/${id}`, spec, async (wire) => {
    const env = makeEnv({ values: wire.values || {} });
    env.mount();
    env.runLoadingView();
    const views = [calibrationView(env)];
    for (const op of wire.ops) {
      if (op.op === "on") env.change("ls-calibration-on", op.checked);
      else if (op.op === "input") { const input = env.doc.getElementById(`ls-calibration-${op.key}`); input.value = op.value; input.dispatchEvent(new env.w.Event("input", { bubbles: true })); }
      else if (op.op === "reset") env.click("ls-calibration-reset");
      else if (op.op === "remote") env.remote(op.key, op.value);
      views.push(calibrationView(env));
    }
    env.close();
    return views;
  });
}
addCalibrationCase("defaults", { ops: [] });
addCalibrationCase("enable-and-scale", { ops: [{ op: "on", checked: true }, { op: "input", key: "scale", value: "150" }, { op: "input", key: "x", value: "12.5" }, { op: "input", key: "y", value: "-20" }] });
addCalibrationCase("reset", { ops: [{ op: "on", checked: true }, { op: "input", key: "scale", value: "75" }, { op: "reset" }] });
addCalibrationCase("stored-bounds", { values: { loadingCalibration_v1: JSON.stringify({ enabled: true, scale: 500, x: -80, y: 99 }) }, ops: [] });
addCalibrationCase("stored-low-bounds", { values: { loadingCalibration_v1: JSON.stringify({ enabled: true, scale: 1, x: -50, y: 50 }) }, ops: [] });
addCalibrationCase("stored-not-numbers", { values: { loadingCalibration_v1: JSON.stringify({ enabled: "yes", scale: "150", x: null, y: [] }) }, ops: [] });
addCalibrationCase("stored-corrupt", { values: { loadingCalibration_v1: "{nope" }, ops: [] });
addCalibrationCase("stored-null", { values: { loadingCalibration_v1: "null" }, ops: [] });
addCalibrationCase("stored-array", { values: { loadingCalibration_v1: "[1]" }, ops: [] });
addCalibrationCase("disabled-ignores-the-numbers", { values: { loadingCalibration_v1: JSON.stringify({ enabled: false, scale: 150, x: 10, y: 10 }) }, ops: [] });
addCalibrationCase("remote-change-redraws", { ops: [{ op: "remote", key: "loadingCalibration_v1", value: JSON.stringify({ enabled: true, scale: 60, x: 5, y: -5 }) }, { op: "remote", key: "loadingCalibration_v1", value: null }] });
addCalibrationCase("out-of-range-input", { ops: [{ op: "on", checked: true }, { op: "input", key: "scale", value: "9999" }, { op: "input", key: "x", value: "-9999" }] });
addCalibrationCase("fractional-values", { ops: [{ op: "on", checked: true }, { op: "input", key: "scale", value: "33" }, { op: "input", key: "x", value: "0.5" }, { op: "input", key: "y", value: "-0.5" }] });
addCalibrationCase("input-before-enable", { ops: [{ op: "input", key: "scale", value: "120" }, { op: "on", checked: true }] });

// ---- preview/* --------------------------------------------------------------------------------------------------------------
// The settings preview with a populated item and build context: the inline
// preview of the first card, the hotkey diagram with its chain and example,
// and the preview-only target cycling. Ops: page {owned, gold, match, builds,
// inGame} sets the page state, gold {gold} is updateGoldTarget (diagram and
// preview), inline is renderOverlayInlinePreview alone, cycle {dir} is the
// diagram button and store {key, value} writes through AppStorage (the cards
// re-render the preview for the display keys). A language change is left out:
// the old page repaints the preview texts only with its next live render, the
// port repaints at once.
const V = "16.18.1";
const BUILDS = {
  default: { builds: [{ name: "Standard", items: [1001, 3031], off: [] }], active: 0 },
  perChamp: {
    103: { builds: [{ name: "Spare", items: [3089], off: [] }, { name: "Hydra rush", items: [1036, 3077, 3074, 3031], off: [], fav: true }], active: 0 },
  },
};
const CHAMP = { id: 103, name: "Ahri" };
const RIFT = { mode: "RIFT", championId: 103, modeVariant: null, assetVersion: V };
const previewSemantic = (doc) => {
  const host = doc.getElementById("overlay-inline-preview");
  const img = (node) => (node ? node.getAttribute("src") : null);
  const text = (node) => (node ? node.textContent : null);
  const head = host.querySelector(".live-buy-target");
  const fill = host.querySelector(".live-buy-main > .live-gold-track > span");
  const chain = doc.querySelector(".hk-chain"), example = doc.querySelector(".hk-example"), status = doc.getElementById("build-hotkeys-status");
  return {
    hidden: host.hidden, text: host.textContent, background: host.style.backgroundColor,
    icon: img(head?.querySelector(".live-buy-icon")), name: text(host.querySelector(".ov-prev-name")), total: text(host.querySelector(".ov-prev-total")),
    scale: fill ? fill.style.transform : null,
    components: [...host.querySelectorAll(".live-component")].map((row) => ({
      affordable: row.classList.contains("affordable"), icon: img(row.querySelector("img")), title: row.querySelector("img")?.title ?? null,
      name: text(row.querySelector(".component-name")), missing: text(row.querySelector(".component-missing")),
      label: row.querySelector("[role=progressbar]").getAttribute("aria-label"), now: row.querySelector("[role=progressbar]").getAttribute("aria-valuenow"),
      width: row.querySelector("[role=progressbar] > span").style.width,
    })),
    note: text(host.querySelector(".ov-prev-note")),
    prevDisabled: doc.getElementById("hk-cycle-prev").disabled, nextDisabled: doc.getElementById("hk-cycle-next").disabled,
    statusKey: status.dataset.i18n ?? null, status: status.textContent,
    chainKey: chain.dataset.i18n ?? null, chainText: chain.childElementCount ? null : chain.textContent,
    chips: [...chain.querySelectorAll(".hk-chain-item")].map((chip) => ({ on: chip.classList.contains("on"), icon: img(chip.querySelector("img")), name: text(chip.querySelector(".hk-chain-name")) })),
    exampleKey: example.dataset.i18n ?? null, example: example.textContent,
    previewTarget: host.dataset.previewTarget ?? null,
  };
};
const previewLines = (env) => [
  ...lines(tree(env.doc.getElementById("overlay-inline-preview"))), "--",
  ...lines(tree(env.doc.querySelector(".hotkey-diagram"))), ...lines(tree(env.doc.querySelector(".hk-example"))),
  ...lines(tree(env.doc.getElementById("build-hotkeys-status"))),
];
function addPreviewCase(id, spec) {
  addCase(`preview/${id}`, spec, async (wire) => {
    const env = makeEnv({ values: wire.values || {}, lang: wire.lang || "en" });
    if (wire.items) env.installItems();
    env.mount();
    await env.bind();
    const step = () => ({ view: previewSemantic(env.doc), lines: previewLines(env) });
    const steps = [step()];
    for (const op of wire.ops) {
      if (op.op === "page") env.w.__page.set(op.page);
      else if (op.op === "gold") env.w.__page.updateGoldTarget(op.gold);
      else if (op.op === "inline") env.w.__page.renderInline();
      else if (op.op === "cycle") env.click(op.dir < 0 ? "hk-cycle-prev" : "hk-cycle-next");
      else if (op.op === "store") { if (op.value === null) env.w.AppStorage.removeItem(op.key); else env.w.AppStorage.setItem(op.key, op.value); }
      else if (op.op === "lang") env.setLang(op.code);
      await tick();
      steps.push(step());
    }
    env.close();
    return steps;
  });
}
const withBuilds = { builds_v2: JSON.stringify(BUILDS), currentChamp: JSON.stringify(CHAMP) };
const rift = (page = {}) => ({ op: "page", page: { builds: RIFT, recChampId: 103, ...page } });
addPreviewCase("no-catalog", { ops: [{ op: "gold", gold: 100 }, { op: "inline" }] });
addPreviewCase("catalog-without-a-build", { items: true, ops: [rift({ owned: [] }), { op: "gold", gold: 500 }] });
addPreviewCase("build-target", { items: true, values: withBuilds, ops: [rift(), { op: "gold", gold: 500 }] });
addPreviewCase("gold-and-progress", { items: true, values: withBuilds, ops: [rift({ owned: [1036] }), { op: "gold", gold: 1200 }, { op: "gold", gold: 5000 }, { op: "gold", gold: 0 }] });
addPreviewCase("components-owned", { items: true, values: withBuilds, ops: [rift({ owned: [3077, 1053] }), { op: "gold", gold: 700 }] });
addPreviewCase("a-recipe-with-one-component-twice", { items: true, values: { builds_v2: JSON.stringify({ default: { builds: [{ name: "Standard", items: [3089, 1001], off: [] }], active: 0 }, perChamp: {} }) }, ops: [rift(), { op: "gold", gold: 1500 }, { op: "cycle", dir: 1 }] });
addPreviewCase("favorite-and-hold-note", { items: true, values: { ...withBuilds, overlayHold_v1: JSON.stringify({ panel: { mode: "hold", key: "Z" } }), overlayOpacity_v1: "80" }, ops: [rift(), { op: "gold", gold: 100 }] });
addPreviewCase("default-build-without-a-champion", { items: true, values: { builds_v2: JSON.stringify(BUILDS) }, ops: [{ op: "page", page: { builds: RIFT } }, { op: "gold", gold: 300 }] });
addPreviewCase("live-champion-other-than-the-pick-uses-the-default-build", { items: true, values: withBuilds, ops: [rift({ liveChampion: "Garen" }), { op: "gold", gold: 300 }, { op: "inline" }] });
addPreviewCase("a-lost-target-keeps-the-example-line", { items: true, values: withBuilds, ops: [rift(), { op: "gold", gold: 500 }, { op: "page", page: { owned: [3031, 3074] } }, { op: "gold", gold: 500 }] });
addPreviewCase("fractional-gold", { items: true, values: withBuilds, ops: [rift({ owned: [1036] }), { op: "gold", gold: 1234.5 }, { op: "gold", gold: "oops" }] });
addPreviewCase("cycle-forward-and-wrap", { items: true, values: withBuilds, ops: [rift(), { op: "gold", gold: 500 }, { op: "cycle", dir: 1 }, { op: "cycle", dir: 1 }, { op: "cycle", dir: 1 }, { op: "cycle", dir: 1 }] });
addPreviewCase("cycle-backward", { items: true, values: withBuilds, ops: [rift(), { op: "gold", gold: 500 }, { op: "cycle", dir: -1 }, { op: "cycle", dir: -1 }] });
addPreviewCase("cycle-before-any-render-of-the-target", { items: true, values: withBuilds, ops: [rift(), { op: "cycle", dir: 1 }, { op: "cycle", dir: 1 }] });
addPreviewCase("a-live-tick-replaces-the-preview-but-the-cycle-goes-on", { items: true, values: withBuilds, ops: [rift(), { op: "gold", gold: 500 }, { op: "cycle", dir: 1 }, { op: "gold", gold: 520 }, { op: "cycle", dir: 1 }] });
addPreviewCase("opacity-redraws-the-preview-only", { items: true, values: withBuilds, ops: [rift(), { op: "gold", gold: 500 }, { op: "cycle", dir: 1 }, { op: "store", key: "overlayOpacity_v1", value: "80" }, { op: "store", key: "overlayHold_v1", value: JSON.stringify({ panel: { mode: "hold", key: "Q" } }) }] });
addPreviewCase("cycle-without-a-target-disables-the-buttons", { items: true, ops: [rift(), { op: "cycle", dir: 1 }] });
addPreviewCase("everything-bought", { items: true, values: withBuilds, ops: [rift({ owned: [3031, 3074] }), { op: "gold", gold: 100 }, { op: "cycle", dir: 1 }] });
addPreviewCase("manual-target", { items: true, values: { ...withBuilds, targetMode_v1: "manual", flexTarget_v1: "3031" }, ops: [rift(), { op: "gold", gold: 2000 }] });
addPreviewCase("manual-target-that-is-illegal-falls-back", { items: true, values: { ...withBuilds, targetMode_v1: "manual", flexTarget_v1: "999999" }, ops: [rift(), { op: "gold", gold: 2000 }] });
addPreviewCase("skipped-steps", { items: true, values: { ...withBuilds, skips_v1: JSON.stringify([1036, 3077]) }, ops: [rift(), { op: "gold", gold: 2000 }] });
addPreviewCase("match-context-decides-the-rules", { items: true, values: withBuilds, ops: [{ op: "page", page: { builds: RIFT, match: { mode: "ARENA", championId: 103, assetVersion: V } } }, { op: "gold", gold: 2000 }] });
addPreviewCase("aram-context", { items: true, values: withBuilds, ops: [{ op: "page", page: { builds: { mode: "ARAM", championId: 103, modeVariant: null, assetVersion: V } } }, { op: "gold", gold: 2000 }] });
for (const code of ["de", "es", "ko", "fr"]) addPreviewCase(`language-${code}`, { items: true, lang: code, values: withBuilds, ops: [rift({ owned: [1036] }), { op: "gold", gold: 3300 }, { op: "cycle", dir: 1 }] });

// ---- run -----------------------------------------------------------------------------------------------------------------------------------------------------------
const recorded = new Map();
for (const { id, spec } of cases) {
  // JSON round trip: the spec the golden records is exactly what Rust replays.
  const wire = JSON.parse(JSON.stringify(spec));
  recorded.set(id, await runners.get(id)(wire));
}

FixedDate.__overlayCardsOracle = (id) => recorded.get(id);

export default {
  module: "overlay_cards",
  scripts: [],
  cases: cases.map(({ id, spec }) => ({ id, fn: "Date.__overlayCardsOracle", args: [id, spec] })),
};
