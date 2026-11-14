// Records the colours the overlay windows really compute, for the Rust tests of
// companion-overlay (crates/companion-overlay/tests/golden/overlay_theme.json).
//
//   node tools/oracle/export-overlay-theme.mjs          write
//   node tools/oracle/export-overlay-theme.mjs --check  compare, exit 1 on drift
//
// Why a browser: ui/overlay.html does not carry `data-theme`, so the terminal
// block of ui/themes.css never applies there, and a hand-built cascade (the
// old tests/theme.rs) answered for a window that does not exist. Chromium
// resolves the real cascade: the stylesheets the page links, its inline style
// and every element-level rule.
//
// The windows run their own scripts. ui/overlay.html and ui/loadscreen.html
// are served from memory under a fixed origin with the browser preview runtime
// (tools/preview/fixtures.js and mock-bootstrap.js, the pair the Vite dev
// server injects) in front of them, so the real renderers of ui/overlay.js,
// ui/item-diff.js, ui/ward-counter.js and ui/loadscreen.js build the DOM from
// the preview fixtures. A scene is one page in one state; its steps drive the
// page the way the live suite does (`previewRuntime.emit`, `AppStorage`), wait
// for the element the state produces, and read the computed colour of one
// property of the elements the Rust panels paint. A selector that matches
// nothing fails the run: a renderer change that drops a state must not
// silently shrink the golden. A colour is "#rrggbb", or "#rrggbbaa" when it is
// translucent.
//
// Not reproduced by a renderer: the colour tokens (read through
// `color: var(--x)` on a probe element appended to the body for the reading,
// which asks the stylesheet cascade only) and the item catalogue images (every
// image request is answered with a one-pixel PNG; no colour depends on them).

import { existsSync, readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, extname, join } from "node:path";
import { chromium } from "@playwright/test";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(ORACLE_DIR, "..", "..");
const UI_DIR = join(ROOT, "ui");
const PREVIEW_DIR = join(ROOT, "tools", "preview");
const GOLDEN_PATH = join(
  ROOT,
  "crates",
  "companion-overlay",
  "tests",
  "golden",
  "overlay_theme.json",
);
const CHECK = process.argv.includes("--check");
const ORIGIN = "http://oracle.invalid";

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".ttf": "font/ttf",
  ".json": "application/json",
};

const ONE_PIXEL_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
  "base64",
);

// Custom properties of the overlay document.
const OVERLAY_TOKENS = [
  "bg",
  "bg2",
  "card",
  "line",
  "line-soft",
  "line-strong",
  "text",
  "muted",
  "off",
  "accent",
  "accent2",
  "ok",
  "warn",
  "danger",
  "gold",
  "state-success",
  "state-warning",
  "state-danger",
  "state-disabled",
];

// The ink variables of the loadscreen's own style scope (ui/loadscreen.html).
const LOADSCREEN_TOKENS = ["ink", "ink2", "ink3", "run", "dim", "rule", "edge", "hot"];

// ---------------------------------------------------------------------------
// Page-side drivers. Each runs inside the page, so it closes over nothing.

// A scenario's `live` payload, stamped fresh, as the live suite builds them.
function liveOf(scenario, edit) {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  const live = JSON.parse(JSON.stringify(F.scenarios[scenario].find((entry) => entry[0] === "live")[1]));
  live.observedAtUnixMs = Date.now();
  if (edit) edit(live);
  return live;
}

// Dragon about to return, two dead players, two inhibitors down: every kind of
// marker and row the axis draws (ui/overlay.js `renderTimers`).
function driveBusyTimers() {
  const inhibitor = (team, lane, time) => ({
    id: 3, name: "InhibKilled", time, dragon: "", inhib: "Barracks",
    killerTeam: null, inhibTeam: team, inhibLane: lane,
  });
  const live = liveOf("ingame-mid", (payload) => {
    payload.gameId = 42;
    payload.mapTerrain = "Default";
    payload.hud = { gameForeground: true };
    payload.events = [
      { id: 1, name: "DragonKill", time: 1230, dragon: "Infernal", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null },
      inhibitor("ORDER", "mid", 1400),
      inhibitor("CHAOS", "top", 1300),
    ];
    for (const player of payload.players) {
      if (player.champion === "Jax") player.respawn = 120;
      if (player.champion === "Garen") player.respawn = 90;
    }
  });
  previewRuntime.emit("live", live);
}

// The saved skill order the main window keeps, once the champion catalogue is
// in (the overlay reads champion ids from it).
async function driveSkills() {
  await LolData.loadMeta();
  const live = liveOf("ingame-early");
  const order = ["Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W"];
  AppStorage.setItem("skillOrder_v1", JSON.stringify({
    103: { order, priority: ["Q", "E", "W"], context: LolData.normalizeContext(live) },
  }));
}

function driveIconMode() {
  AppStorage.setItem("overlayItemMode_v1", "icon");
}

// The control ward counter, opted in: two wards used by the own player (a net
// inventory decrease), then the inventory turning unknown.
async function driveWardsUsed() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  AppStorage.setItem("wards_v1", "1");
  previewRuntime.emit("live", F.w2.wards({ controlWards: 2, session: "A", observedAtUnixMs: Date.now() }));
  await new Promise((resolve) => setTimeout(resolve, 300));
  previewRuntime.emit("live", F.w2.wards({ controlWards: 0, session: "A", observedAtUnixMs: Date.now() }));
}

function driveWardsUnknown() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  previewRuntime.emit("live", F.w2.wards({ controlWards: null, session: "A", observedAtUnixMs: Date.now() }));
}

function driveItemsBehind() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  const live = F.w2.items({ observedAtUnixMs: Date.now() });
  for (const player of live.players) if (player.team === "ORDER") player.items = [];
  previewRuntime.emit("live", live);
}

function driveItemsEqual() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  const live = F.w2.items({ observedAtUnixMs: Date.now() });
  const own = live.players.filter((player) => player.team === "ORDER");
  live.players.filter((player) => player.team === "CHAOS").forEach((player, index) => {
    player.items = own[index].items.map((item) => ({ ...item }));
  });
  previewRuntime.emit("live", live);
}

function driveItemsIncomplete() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  previewRuntime.emit("live", F.w2.items({ unknownKey: "W2Enemy1#EUW", observedAtUnixMs: Date.now() }));
}

// One augment offer through the preview runtime: a fixture snapshot of the
// preview scenario's stage in `mode`, optionally with the first card rated D
// (the fixtures carry S, A, B and, on a reopened offer, C).
function augmentOf(revision, stage, mode, generation, rated) {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  const snapshot = JSON.parse(JSON.stringify(F.augmentSelectionSnapshot(revision, stage, mode, generation)));
  if (rated) Object.assign(snapshot.choices[0].rating, rated);
  previewRuntime.emit("augment-selection", snapshot);
}

const driveAugmentsArena = () => augmentOf(50, "visible", "arena", 1);
const driveAugmentsArenaC = () => augmentOf(51, "reopened", "arena", 1);
const driveAugmentsArenaD = () => augmentOf(52, "visible", "arena", 1, { label: "D", tierId: 5 });
const driveAugmentsMayhem = () => augmentOf(53, "visible", "mayhem", 2);
const driveAugmentsMayhemC = () => augmentOf(54, "reopened", "mayhem", 2);
const driveAugmentsMayhemD = () => augmentOf(55, "visible", "mayhem", 2, { label: "D", tierId: 5 });

function driveMoveMode() {
  previewRuntime.emit("move-mode", { on: true });
}

// A tracker snapshot of the preview rift scenario in `variant`, stamped now,
// with a sighting that just happened; `edit` may change it before it goes out.
function jungleOf(revision, variant, edit) {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  const nowMs = Date.now();
  const snapshot = JSON.parse(JSON.stringify(F.jungleSnapshot({ variant, revision, nowMs, sightingAtS: Math.floor(nowMs / 1000) })));
  if (edit) edit(snapshot);
  previewRuntime.emit("jungle-tracker", snapshot);
}

// The card without a jungler: the tracker works and has not identified one.
const driveJunglerNone = () => jungleOf(900, "tracking", (snapshot) => { snapshot.jungler = null; });

// The minimap layer on the W2 Rift scenario: a saved frame for the W2 HUD
// (1920x1080, minimap scale 1000, global scale 1000) confirms the minimap, so
// the legacy baron marker draws next to the observed inhibitor labels. Live
// ticks keep the evidence fresh while the page is read.
function driveMinimapMarkers() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  AppStorage.setItem("overlayHold_v1", JSON.stringify({
    timers: { mode: "always", key: "Tab" }, inhibitors: { mode: "always", key: "Tab" },
  }));
  AppStorage.setItem("minimapCalibration_v1", JSON.stringify({
    "11:Default:1920:1080:1000:1000:0": { rect: { x: 1640, y: 800, width: 280, height: 280 }, anchors: {} },
  }));
  const baron = { id: 10, name: "BaronKill", time: 800, dragon: "", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null };
  const tick = () => previewRuntime.emit("live", F.w2.inhibSr({
    events: [...F.w2.inhibSrEvents(), baron], observedAtUnixMs: Date.now(),
  }));
  tick();
  globalThis.__minimapTick = setInterval(tick, 250);
}

// The calibration tool, its frame and the target buttons: move mode.
function driveMinimapTool() {
  previewRuntime.emit("move-mode", { on: true });
}

// A camp started by hand from its target button, then move mode off: the
// manual marker.
function driveManualCamp() {
  document.getElementById("minimap-duration").value = "90";
  document.querySelector('.minimap-target[data-target="jungle:OrderBlueBuff1"]').click();
  previewRuntime.emit("move-mode", { on: false });
}

// The minimap frame of the W2 HUD gets an invalid rectangle: the geometry is
// missing, so the route list shows its notice instead of the minimap path.
function driveRouteNote() {
  AppStorage.setItem("minimapCalibration_v1", JSON.stringify({
    "11:Default:1920:1080:1000:1000:0": { rect: { x: 1640, y: 800, width: 0, height: 280 }, anchors: {} },
  }));
}

// The heal relic layer on the W2 ARAM scenario: an observed pickup of heal:1
// at 110 s (next spawn 202.5 s), with fresh live and relic evidence while the
// page is read. At 150 s the number has 53 s left, at 175 s 28 s (gold).
// Each driver runs alone in the page, so the two carry the same body.
function driveRelicsNormal() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  AppStorage.setItem("overlayHold_v1", JSON.stringify({ timers: { mode: "always", key: "Tab" } }));
  clearInterval(globalThis.__relicTick);
  globalThis.__relicRevision = globalThis.__relicRevision ?? 500;
  const tick = () => {
    previewRuntime.emit("live", F.w2.relicLive({ gameTime: 150, observedAtUnixMs: Date.now() }));
    previewRuntime.relic.set(F.w2.relicSnapshot({ revision: globalThis.__relicRevision++, observedAtUnixMs: Date.now() }));
  };
  tick();
  globalThis.__relicTick = setInterval(tick, 200);
}

function driveRelicsGold() {
  const F = globalThis.__LOLCOMPANION_PREVIEW_FIXTURES__;
  clearInterval(globalThis.__relicTick);
  const tick = () => {
    previewRuntime.emit("live", F.w2.relicLive({ gameTime: 175, observedAtUnixMs: Date.now() }));
    previewRuntime.relic.set(F.w2.relicSnapshot({ revision: globalThis.__relicRevision++, observedAtUnixMs: Date.now() }));
  };
  tick();
  globalThis.__relicTick = setInterval(tick, 200);
}

// ---------------------------------------------------------------------------
// Scenes. `measure` maps a key (the Rust side's name) to
// [selector, computed property]; `wait` is the selector the driven state
// produces.

const OVERLAY_SCENES = [
  {
    id: "next buy, item names",
    scenario: "ingame-early",
    tokens: true,
    steps: [
      {
        wait: "#panel > .orow.comp.ready > .name",
        measure: {
          "plate.border": ["#panel", "borderTopColor"],
          "plate.text": ["#panel", "color"],
          "plate.background": ["#panel", "backgroundColor"],
          "next_buy.border": ["#panel", "borderTopColor"],
          "next_buy.name": ["#panel > .orow:not(.comp):not(.ready) > .name", "color"],
          "next_buy.component_name": ["#panel > .orow.comp:not(.ready) > .name", "color"],
          "next_buy.bar_background": ["#panel > .orow:not(.ready) > .bar", "backgroundColor"],
          "next_buy.bar_fill": ["#panel > .orow:not(.ready) > .bar > .fill", "backgroundColor"],
          "next_buy.ready_bar_fill": ["#panel > .orow.ready > .bar > .fill", "backgroundColor"],
          "next_buy.gold": ["#panel > .orow:not(.ready) > .gold", "color"],
          "next_buy.ready_gold": ["#panel > .orow.ready > .gold", "color"],
        },
      },
    ],
  },
  {
    id: "next buy, item icons",
    scenario: "ingame-early",
    steps: [
      {
        run: driveIconMode,
        wait: "#panel > .orow.icon-mode.comp.ready > img.icon",
        measure: {
          "next_buy.icon_border": ["#panel > .orow.icon-mode:not(.comp) > img.icon", "borderTopColor"],
          "next_buy.component_icon_border": ["#panel > .orow.icon-mode.comp:not(.ready) > img.icon", "borderTopColor"],
          "next_buy.ready_icon_border": ["#panel > .orow.icon-mode.comp.ready > img.icon", "borderTopColor"],
        },
      },
    ],
  },
  {
    id: "skills",
    scenario: "ingame-early",
    steps: [
      {
        run: driveSkills,
        wait: "#skills > .sk-keys > .sk-key.next",
        measure: {
          "skills.border": ["#skills", "borderTopColor"],
          "skills.title": ["#skills > .op-title", "color"],
          "skills.title_rule": ["#skills > .op-title", "borderBottomColor"],
          "skills.key_border": ["#skills > .sk-keys > .sk-key:not(.next)", "borderTopColor"],
          "skills.key": ["#skills > .sk-keys > .sk-key:not(.next)", "color"],
          "skills.next_border": ["#skills > .sk-keys > .sk-key.next", "borderTopColor"],
          "skills.next": ["#skills > .sk-keys > .sk-key.next", "color"],
          "skills.line": ["#skills > .sk-next", "color"],
          "skills.line_key": ["#skills > .sk-next > b", "color"],
        },
      },
    ],
  },
  {
    id: "move mode",
    scenario: "ingame-early",
    steps: [
      {
        run: driveMoveMode,
        wait: 'body.moving #skills[data-placeholder="1"] > .op-move-hint',
        measure: {
          "move.hint": ['#skills[data-placeholder="1"] > .op-move-hint', "color"],
          "move.outline": ['body.moving #skills[data-placeholder="1"]', "outlineColor"],
        },
      },
    ],
  },
  {
    id: "timers",
    scenario: "ingame-mid",
    steps: [
      {
        run: driveBusyTimers,
        wait: "#timers .tmx > .tmx-row.soon",
        measure: {
          "timers.line": ["#timers .tmx > .tmx-line", "backgroundColor"],
          "timers.grid": ["#timers .tmx > .tmx-grid", "backgroundColor"],
          "timers.now": ["#timers .tmx > .tmx-now", "backgroundColor"],
          "timers.now_label": ["#timers .tmx > .tmx-nowlbl", "color"],
          "timers.mark": ["#timers .tmx > .tmx-mark:not(.ally):not(.enemy):not(.soon)", "backgroundColor"],
          "timers.mark_ally": ["#timers .tmx > .tmx-mark.ally", "backgroundColor"],
          "timers.mark_soon": ["#timers .tmx > .tmx-mark.soon", "backgroundColor"],
          "timers.mark_enemy": ["#timers .tmx > .tmx-mark.enemy", "backgroundColor"],
          "timers.quiet": ["#timers .tmx > .tmx-quiet", "color"],
          "timers.row_fill": ["#timers .tmx > .tmx-row.ally", "backgroundColor"],
          "timers.row_border": ["#timers .tmx > .tmx-row.ally", "borderTopColor"],
          "timers.label": ["#timers .tmx-row.ally > .tmx-lbl", "color"],
          "timers.value": ["#timers .tmx-row.ally > .tmx-val", "color"],
          "timers.value_soon": ["#timers .tmx-row.soon > .tmx-val", "color"],
          "timers.value_enemy": ["#timers .tmx-row.enemy > .tmx-val", "color"],
        },
      },
    ],
  },
  {
    id: "control wards",
    scenario: "overlay-w2-wards",
    steps: [
      {
        run: driveWardsUsed,
        wait: "#wards .ward-counter__cell > .ward-counter__count",
        measure: {
          "wards.border": ["#wards > .ward-counter", "borderTopColor"],
          "wards.background": ["#wards > .ward-counter", "backgroundColor"],
          "wards.text": ["#wards .ward-counter > .ward-counter__title", "color"],
          "wards.hint": ["#wards .ward-counter > .ward-counter__hint", "color"],
          "wards.field": ['#wards .ward-counter__list > .ward-counter__row[data-player-key="Zeptarus#EUW"] > .ward-counter__cell', "backgroundColor"],
          "wards.cell_text": ['#wards .ward-counter__list > .ward-counter__row[data-player-key="Zeptarus#EUW"] > .ward-counter__cell', "color"],
          "wards.badge": ["#wards .ward-counter__cell > .ward-counter__count", "backgroundColor"],
          "wards.badge_text": ["#wards .ward-counter__cell > .ward-counter__count", "color"],
          "wards.cell_untrackable": ["#wards .ward-counter__row > .ward-counter__cell.is-untrackable > span", "color"],
        },
      },
      {
        run: driveWardsUnknown,
        wait: "#wards .ward-counter__row > .ward-counter__cell.is-unknown",
        measure: {
          "wards.cell_unknown": ["#wards .ward-counter__row > .ward-counter__cell.is-unknown > span", "color"],
        },
      },
    ],
  },
  {
    id: "item value",
    scenario: "overlay-w2-items",
    steps: [
      {
        wait: "#itemdiff .item-diff__delta--lead",
        measure: {
          "item_diff.plate": ["#itemdiff > .item-diff", "backgroundColor"],
          "item_diff.line": ["#itemdiff > .item-diff", "borderTopColor"],
          "item_diff.text": ["#itemdiff > .item-diff", "color"],
          "item_diff.title": ["#itemdiff .item-diff > .item-diff__title", "color"],
          "item_diff.line_soft": ['#itemdiff .item-diff > .item-diff__row[data-index="0"]', "borderBottomColor"],
          "item_diff.line_strong": ['#itemdiff .item-diff__row[data-index="0"] .item-diff__inv > .item-diff__slot--trinket', "borderLeftColor"],
          "item_diff.slot_border": ['#itemdiff .item-diff__row[data-index="0"] .item-diff__inv > .item-diff__slot[data-slot="2"]', "borderTopColor"],
          "item_diff.background": ['#itemdiff .item-diff__row[data-index="0"] .item-diff__inv > .item-diff__slot[data-slot="2"]', "backgroundColor"],
          "item_diff.muted": ["#itemdiff .item-diff__kills > .item-diff__kills-label", "color"],
          "item_diff.kills_left": ["#itemdiff .item-diff__kills > .item-diff__kills-left", "color"],
          "item_diff.kills_right": ["#itemdiff .item-diff__kills > .item-diff__kills-right", "color"],
          "item_diff.kills_rule": ["#itemdiff .item-diff > .item-diff__kills", "borderBottomColor"],
          "item_diff.gold": ["#itemdiff .item-diff__totals > .item-diff__team--left > .item-diff__sum", "color"],
          "item_diff.team_left": ["#itemdiff .item-diff__totals > .item-diff__team--left > .item-diff__team-label", "color"],
          "item_diff.accent": ["#itemdiff .item-diff__totals > .item-diff__team--right > .item-diff__team-label", "color"],
          "item_diff.name_left": ['#itemdiff .item-diff__row[data-index="0"] > .item-diff__player--left .item-diff__name', "color"],
          "item_diff.name_right": ['#itemdiff .item-diff__row[data-index="0"] > .item-diff__player--right .item-diff__name', "color"],
          "item_diff.value": ['#itemdiff .item-diff__row[data-index="0"] > .item-diff__player--left .item-diff__value', "color"],
          "item_diff.portrait_left": ['#itemdiff .item-diff__row[data-index="0"] > .item-diff__player--left .item-diff__portrait', "borderTopColor"],
          "item_diff.portrait_right": ['#itemdiff .item-diff__row[data-index="0"] > .item-diff__player--right .item-diff__portrait', "borderTopColor"],
          "item_diff.portrait_empty": ['#itemdiff .item-diff__row[data-index="0"] > .item-diff__player--left .item-diff__portrait--empty', "backgroundColor"],
          "item_diff.count_background": ["#itemdiff .item-diff__slot--filled > .item-diff__count", "backgroundColor"],
          "item_diff.count_text": ["#itemdiff .item-diff__slot--filled > .item-diff__count", "color"],
          "item_diff.success": ["#itemdiff .item-diff__totals > .item-diff__delta--lead", "color"],
        },
      },
      {
        run: driveItemsBehind,
        wait: "#itemdiff .item-diff__delta--behind",
        measure: {
          "item_diff.danger": ["#itemdiff .item-diff__totals > .item-diff__delta--behind", "color"],
        },
      },
      {
        run: driveItemsEqual,
        wait: "#itemdiff .item-diff__delta--equal",
        measure: {
          "item_diff.delta_equal": ["#itemdiff .item-diff__totals > .item-diff__delta--equal", "color"],
        },
      },
      {
        run: driveItemsIncomplete,
        wait: "#itemdiff .item-diff__delta--incomplete",
        measure: {
          "item_diff.warning": ["#itemdiff .item-diff__team--right > .item-diff__incomplete", "color"],
          "item_diff.delta_incomplete": ["#itemdiff .item-diff__totals > .item-diff__delta--incomplete", "color"],
          "item_diff.disabled": ["#itemdiff .item-diff__meta > .item-diff__value--unknown", "color"],
          "item_diff.unknown_slot_border": ["#itemdiff .item-diff__inv > .item-diff__slot--unknown", "borderTopColor"],
        },
      },
    ],
  },
  {
    id: "minimap layer and calibration tool",
    scenario: "overlay-w2-inhib-sr",
    steps: [
      {
        run: driveMinimapMarkers,
        wait: '#minimap-timers > .minimap-timer[data-source="live"]',
        measure: {
          "minimap.marker_fill": ['#minimap-timers > .minimap-timer[data-source="live"]', "backgroundColor"],
          "minimap.marker_border": ['#minimap-timers > .minimap-timer[data-source="live"]', "borderTopColor"],
          "minimap.marker_text": ['#minimap-timers > .minimap-timer[data-source="live"]', "color"],
          "minimap.inhibitor_text": ["#inhibitor-timers > .inhibitor-timer", "color"],
          "minimap.inhibitor_shadow": ["#inhibitor-timers > .inhibitor-timer", "textShadow"],
        },
      },
      {
        run: driveMinimapTool,
        wait: ".minimap-target-layer:not([hidden]) > .minimap-target",
        measure: {
          "minimap.tool_fill": ["#minimap-tool", "backgroundColor"],
          "minimap.tool_border": ["#minimap-tool", "borderTopColor"],
          "minimap.tool_text": ["#minimap-tool", "color"],
          "minimap.control_fill": ["#minimap-save", "backgroundColor"],
          "minimap.control_border": ["#minimap-save", "borderTopColor"],
          "minimap.control_text": ["#minimap-save", "color"],
          "minimap.input_fill": ["#minimap-x", "backgroundColor"],
          "minimap.input_border": ["#minimap-x", "borderTopColor"],
          "minimap.frame_border": [".minimap-calibration", "borderTopColor"],
          "minimap.frame_fill": [".minimap-calibration", "backgroundColor"],
          "minimap.handle_fill": [".minimap-calibration > .minimap-resize", "backgroundColor"],
          "minimap.handle_border": [".minimap-calibration > .minimap-resize", "borderTopColor"],
          "minimap.target_fill": [".minimap-target-layer > .minimap-target", "backgroundColor"],
          "minimap.target_text": [".minimap-target-layer > .minimap-target", "color"],
          "minimap.target_border": [".minimap-target-layer > .minimap-target", "borderTopColor"],
        },
      },
      {
        run: driveManualCamp,
        wait: '#minimap-timers > .minimap-timer[data-source="manual"]',
        measure: {
          "minimap.manual_border": ['#minimap-timers > .minimap-timer[data-source="manual"]', "borderTopColor"],
        },
      },
    ],
  },
  {
    // The preview scenario seeds the opt-in and the hold; the mock answers
    // `get_jungle_route` for the Lee Sin of the blue side. The path has two
    // lines and three dots, so the first and the other tone of each exist.
    id: "static jungle route",
    scenario: "ingame-jungle-route",
    steps: [
      {
        wait: "#jungle-route-minimap .jungle-route__ring",
        measure: {
          "jungle_route.border": ["#jungle-route", "borderTopColor"],
          "jungle_route.background": ["#jungle-route", "backgroundColor"],
          "jungle_route.text": ["#jungle-route", "color"],
          "jungle_route.title": ["#jungle-route .jungle-route__title", "color"],
          "jungle_route.static": ["#jungle-route .jungle-route__static", "color"],
          "jungle_route.static_rule": ["#jungle-route .jungle-route__static", "borderBottomColor"],
          "jungle_route.number": ["#jungle-route .jungle-route__step > .jungle-route__num", "color"],
          "jungle_route.name": ["#jungle-route .jungle-route__step > .jungle-route__name", "color"],
          "jungle_route.time": ["#jungle-route .jungle-route__step > .jungle-route__time", "color"],
          "jungle_route.meta": ["#jungle-route .jungle-route__meta", "color"],
          "jungle_route.meta_rule": ["#jungle-route .jungle-route__list + .jungle-route__meta", "borderTopColor"],
          "jungle_route.link_first": ["#jungle-route-minimap .jungle-route__link:nth-child(1)", "stroke"],
          "jungle_route.link_other": ["#jungle-route-minimap .jungle-route__link:nth-child(2)", "stroke"],
          "jungle_route.dot_first": ['#jungle-route-minimap .jungle-route__dot[data-step="1"]', "fill"],
          "jungle_route.dot_other": ['#jungle-route-minimap .jungle-route__dot[data-step="2"]', "fill"],
          "jungle_route.digit": ["#jungle-route-minimap .jungle-route__digit", "fill"],
          "jungle_route.digit_outline": ["#jungle-route-minimap .jungle-route__digit", "stroke"],
          "jungle_route.ring": ["#jungle-route-minimap .jungle-route__ring", "borderTopColor"],
        },
      },
      {
        run: driveRouteNote,
        wait: "#jungle-route .jungle-route__note",
        measure: {
          "jungle_route.note": ["#jungle-route .jungle-route__note", "color"],
        },
      },
    ],
  },
  {
    id: "heal relics",
    scenario: "overlay-w2-relic",
    steps: [
      {
        run: driveRelicsNormal,
        wait: '#aram-heal-timers > .aram-heal-timer[data-relic-id="heal:1"]',
        measure: {
          "minimap.heal_normal": ['#aram-heal-timers > .aram-heal-timer[data-relic-id="heal:1"]', "color"],
          "minimap.heal_outline": ['#aram-heal-timers > .aram-heal-timer[data-relic-id="heal:1"]', "textShadow"],
        },
      },
      {
        run: driveRelicsGold,
        wait: "#aram-heal-timers > .aram-heal-timer:not([style*='226, 228, 233'])",
        measure: {
          "minimap.heal_gold": ['#aram-heal-timers > .aram-heal-timer[data-relic-id="heal:1"]', "color"],
        },
      },
    ],
  },
];

// The augment plates over the selection cards (ui/overlay.html `.aug-badge`):
// the plate, its border, its three text colours and the accent edge of every
// tier on both scales. The fixture offer lives 1.2 s, so each step drives a
// fresh snapshot and reads at once.
const plate = (slot) => `#augment-badges .aug-badge[data-slot="${slot}"]`;
const edges = (scale, mode, tiers) =>
  Object.fromEntries(
    tiers.map(([key, slot, tier]) => [
      `augment.edge_${scale}_${key}`,
      [`${plate(slot)}[data-mode="${mode}"][data-tier="${tier}"]`, "borderLeftColor"],
    ]),
  );
const AUGMENT_SCENES = [
  {
    id: "augment plates",
    scenario: "ingame-augment-choice",
    steps: [
      {
        run: driveAugmentsArena,
        wait: `${plate(0)}[data-mode="arena"][data-tier="S"]`,
        measure: {
          "augment.background": [plate(1), "backgroundColor"],
          "augment.border": [plate(1), "borderTopColor"],
          "augment.border_right": [plate(1), "borderRightColor"],
          "augment.tier": [`${plate(0)} > .aug-badge-tier`, "color"],
          "augment.context": [`${plate(1)} .aug-badge-context`, "color"],
          "augment.source": [`${plate(1)} .aug-badge-source`, "color"],
          "augment.pick_rate_label": [`${plate(0)} .aug-badge-pick-rate-label`, "color"],
          "augment.pick_rate_value": [`${plate(0)} .aug-badge-pick-rate-value`, "color"],
          ...edges("arena", "arena", [["s", 0, "S"], ["b", 1, "B"], ["a", 2, "A"]]),
        },
      },
      {
        run: driveAugmentsArenaC,
        wait: `${plate(0)}[data-mode="arena"][data-tier="C"]`,
        measure: edges("arena", "arena", [["c", 0, "C"]]),
      },
      {
        run: driveAugmentsArenaD,
        wait: `${plate(0)}[data-mode="arena"][data-tier="D"]`,
        measure: edges("arena", "arena", [["d", 0, "D"]]),
      },
      {
        run: driveAugmentsMayhem,
        wait: `${plate(0)}[data-mode="mayhem"][data-tier="S"]`,
        measure: edges("mayhem", "mayhem", [["s", 0, "S"], ["b", 1, "B"], ["a", 2, "A"]]),
      },
      {
        run: driveAugmentsMayhemC,
        wait: `${plate(0)}[data-mode="mayhem"][data-tier="C"]`,
        measure: edges("mayhem", "mayhem", [["c", 0, "C"]]),
      },
      {
        run: driveAugmentsMayhemD,
        wait: `${plate(0)}[data-mode="mayhem"][data-tier="D"]`,
        measure: edges("mayhem", "mayhem", [["d", 0, "D"]]),
      },
    ],
  },
];

const LOADSCREEN_SCENES = [
  {
    id: "loadscreen",
    scenario: "loading-live",
    tokens: true,
    steps: [
      {
        wait: "#stage > .trk.lane > .trk-tick",
        measure: {
          role: ["#stage > .trk:not(.lane) > .f.f-role", "color"],
          role_lane: ["#stage > .trk.lane > .f.f-role", "color"],
          rule: ["#stage > .trk:not(.lane) > .f.rule", "backgroundColor"],
          rank: ["#stage > .trk:not(.lane) > .f.f-rank", "color"],
          winrate: ["#stage > .trk:not(.lane) > .f.f-wr", "color"],
          form: ["#stage > .trk:not(.lane) > .f.f-form", "color"],
          kda: ["#stage > .trk:not(.lane) > .f.f-kda", "color"],
          run: ["#stage > .trk:not(.lane) > .f.f-run", "color"],
          tick: ["#stage > .trk.lane > .trk-tick", "borderTopColor"],
        },
      },
    ],
  },
];

// The enemy jungler (ui/jungle-tracker.css): the plate, the card in each of its
// five levels, the strip, the notes and the layer's tag and respawn chip. The
// preview scenario is a running game; `jungleFrozen` keeps the page from
// replacing the snapshot it shows while it is read.
const junglerLevel = (level) => {
  const card = `#jungler .ov-jungler--${level}`;
  return {
    [`jungler.${level}_border`]: [card, "borderTopColor"],
    [`jungler.${level}_gradient`]: [card, "backgroundImage"],
    [`jungler.${level}_chip`]: [`${card} .ov-jungler__chip`, "color"],
    [`jungler.${level}_chip_border`]: [`${card} .ov-jungler__chip`, "borderTopColor"],
  };
};
const JUNGLER_SCENES = [
  {
    id: "enemy jungler, estimate and sighting",
    scenario: "ingame-jungler",
    query: "jungle=tracking&jungleFrozen",
    steps: [
      {
        // The preview has no champion catalogue; the card gets an icon once the
        // catalogue knows the champion, so one is given here and the card is
        // drawn again with a snapshot that carries a sighting that just happened.
        run: () => {
          LolData.champIconUrl = () => "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
          jungleOf(901, "tracking");
        },
        wait: "#jungler .ov-jungler--warning .ov-jungler__icon",
        measure: {
          "jungler.strip_rule": ["#jungler .gank-sighting", "borderTopColor"],
          "jungler.strip": ["#jungler .gank-sighting", "color"],
          "jungler.strip_ago": ["#jungler .gank-sighting__ago", "color"],
          "jungler.plate_border": ["#jungler", "borderTopColor"],
          "jungler.plate_text": ["#jungler", "color"],
          "jungler.title": ["#jungler > .op-title", "color"],
          "jungler.title_rule": ["#jungler > .op-title", "borderBottomColor"],
          "jungler.icon_border": ["#jungler .ov-jungler__icon", "borderTopColor"],
          "jungler.name": ["#jungler .ov-jungler__name", "color"],
          "jungler.detail": ["#jungler .ov-jungler__detail", "color"],
          "jungler.note": ["#jungler > .ov-jungler__note", "color"],
          "jungler.heat_tag_fill": ["#jungler-heatmap-tag", "backgroundColor"],
          "jungler.heat_tag": ["#jungler-heatmap-tag", "color"],
          "jungler.heat_chip_fill": ["#jungler-heatmap-chip", "backgroundColor"],
          "jungler.heat_chip": ["#jungler-heatmap-chip", "color"],
          ...junglerLevel("warning"),
        },
      },
    ],
  },
  { id: "enemy jungler, danger", scenario: "ingame-jungler", query: "jungle=mia&jungleFrozen", steps: [{ wait: "#jungler .ov-jungler--danger", measure: junglerLevel("danger") }] },
  { id: "enemy jungler, info", scenario: "ingame-jungler", query: "jungle=spotted&jungleFrozen", steps: [{ wait: "#jungler .ov-jungler--info", measure: junglerLevel("info") }] },
  { id: "enemy jungler, safe", scenario: "ingame-jungler", query: "jungle=dead&jungleFrozen", steps: [{ wait: "#jungler .ov-jungler--safe", measure: junglerLevel("safe") }] },
  {
    id: "enemy jungler, muted",
    scenario: "ingame-jungler",
    query: "jungle=early&jungleFrozen",
    steps: [
      {
        wait: "#jungler .ov-jungler--muted",
        measure: {
          "jungler.muted_border": ["#jungler .ov-jungler--muted", "borderTopColor"],
          "jungler.muted_background": ["#jungler .ov-jungler--muted", "backgroundColor"],
          "jungler.muted_text": ["#jungler .ov-jungler--muted", "color"],
        },
      },
      {
        run: driveJunglerNone,
        wait: "#jungler .ov-jungler__none",
        measure: { "jungler.none": ["#jungler .ov-jungler__none", "color"] },
      },
    ],
  },
  {
    // The WebView has a speech engine; this one has none, which the card says.
    id: "enemy jungler, no speech engine",
    scenario: "ingame-jungler",
    query: "jungle=tracking&jungleFrozen",
    init: () => Object.defineProperty(window, "speechSynthesis", { value: undefined, configurable: true }),
    steps: [{ wait: "#jungler .ov-jungler__note--error", measure: { "jungler.note_error": ["#jungler .ov-jungler__note--error", "color"] } }],
  },
  {
    id: "enemy jungler, glow",
    scenario: "ingame-jungler",
    query: "jungle=mia&jungleFrozen",
    steps: [{ wait: "#jungler .ov-jungler--danger", measure: { "jungler.glow": ["#jungler .ov-jungler--danger", "boxShadow", "::after"] } }],
  },
];

// ---------------------------------------------------------------------------
// Move mode. What `body.moving` (ui/overlay.html) and the move-mode listener of
// ui/overlay.js do to every movable panel, read from the real page before,
// during and after the mode: whether the panel is displayed, whether it keeps
// the content its renderer built or shows the name placeholder, which outline
// it gets and how big the box is. The Rust shell decides the same things in
// `PanelGate::move_view`; its tests replay these facts.

const MOVE_PANEL_IDS = ["panel", "skills", "itemdiff", "wards", "timers", "jungler", "jungle-route"];

// Runs in the page.
function readMoveFacts(ids) {
  const round = (value) => Math.round(value * 100) / 100;
  const facts = {};
  for (const id of ids) {
    const element = document.getElementById(id);
    const style = getComputedStyle(element);
    const box = element.getBoundingClientRect();
    const hint = element.querySelector(":scope > .op-move-hint");
    facts[id] = {
      display: style.display,
      outline: style.outlineStyle === "none" ? "none" : `${style.outlineWidth} ${style.outlineStyle}`,
      content: [...element.children].filter((child) => child !== hint).length,
      placeholder: element.dataset.placeholder === "1",
      hint: hint ? hint.textContent : null,
      hidden: element.hasAttribute("hidden"),
      holdHidden: element.hasAttribute("data-holdhidden"),
      width: round(box.width),
      height: round(box.height),
    };
  }
  return facts;
}

// Every panel but the two timeline row groups on the default hold (Tab, no key
// held), so the renderers have built their content and `data-holdhidden` hides
// it.
function driveHoldBack() {
  AppStorage.setItem("overlayHold_v1", JSON.stringify({
    timers: { mode: "always", key: "Tab" }, inhibitors: { mode: "always", key: "Tab" },
  }));
}

// The timeline row groups held back as well: no key is down, so the rows are
// filtered out and the renderer clears the panel.
function driveTimelineHeld() {
  AppStorage.setItem("overlayHold_v1", JSON.stringify({
    timers: { mode: "hold", key: "Tab" }, inhibitors: { mode: "hold", key: "Tab" },
  }));
}

async function driveSkillsHeldBack() {
  await driveSkills();
  driveHoldBack();
}

// The skill panel switched off after it was built.
// The window is hidden, then the game ends in a live update that the page
// does not render.
async function driveSkillsThenHideAndEnd() {
  await driveSkills();
  Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
  document.dispatchEvent(new Event("visibilitychange"));
  previewRuntime.emit("live", { ...liveOf("ingame-early"), inGame: false });
}

// The window shows again while the mode is on.
function showTheWindow() {
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  document.dispatchEvent(new Event("visibilitychange"));
}

async function driveSkillsOff() {
  await driveSkills();
  AppStorage.setItem("skills_v1", "0");
}

// `models` names the panels whose node holds content when the mode begins, the
// "has content" the Rust side keeps per panel (`move_mode::Retained`); the page
// decides it by what its renderers built last, so a switch that emptied a node
// leaves the panel out and a hold that only hid it does not. The Rust test
// feeds it to the gate and compares with what the page did. `afterEnter` runs
// in the page after the mode began, before it is read.
const MOVE_SCENES = [
  {
    id: "nothing to show",
    scenario: "lobby",
    wait: "#panel[hidden]",
    models: [],
  },
  {
    id: "filled panels",
    scenario: "ingame-early",
    run: driveSkills,
    wait: "#skills > .sk-keys",
    models: ["panel", "skills", "itemdiff"],
  },
  {
    id: "filled panels behind their hold",
    scenario: "ingame-early",
    run: driveSkillsHeldBack,
    wait: "#skills[data-holdhidden] > .sk-keys",
    models: ["panel", "skills", "itemdiff"],
  },
  {
    id: "skills switched off",
    scenario: "ingame-early",
    run: driveSkillsOff,
    wait: "#skills[hidden]",
    models: ["panel", "itemdiff"],
  },
  {
    // overlay.js:763-767 — a hidden window skips the render: the live update
    // that ends the game changes nothing in the nodes, the mode keeps what
    // they held, and the renderers still return when the window shows again.
    id: "window hidden through the update",
    scenario: "ingame-early",
    run: driveSkillsThenHideAndEnd,
    wait: "#skills > .sk-keys",
    models: ["panel", "skills", "itemdiff"],
    afterEnter: showTheWindow,
  },
  {
    // overlay.js:366-369 — the switch only hides `#panel`, its children stay.
    id: "item progress switched off",
    scenario: "ingame-early",
    run: () => AppStorage.setItem("itemProgress_v1", "0"),
    wait: "#panel[hidden]",
    models: ["panel", "itemdiff"],
  },
  {
    // overlay.js:358-361 — nor does the end of the game empty it.
    id: "left the game",
    scenario: "ingame-early",
    run: () => previewRuntime.emit("live", { ...liveOf("ingame-early"), inGame: false }),
    wait: "#panel[hidden]",
    models: ["panel"],
  },
  {
    // overlay.js:397-401 — the one hiding that empties it.
    id: "build fully bought",
    scenario: "ingame-full-build",
    wait: "#panel[hidden]",
    models: ["itemdiff"],
  },
  {
    id: "control wards",
    scenario: "overlay-w2-wards",
    run: driveWardsUsed,
    wait: "#wards .ward-counter__cell > .ward-counter__count",
    models: ["panel", "itemdiff", "wards"],
  },
  {
    id: "item value",
    scenario: "overlay-w2-items",
    wait: "#itemdiff .item-diff__delta--lead",
    models: ["panel", "itemdiff"],
  },
  {
    id: "timeline",
    scenario: "ingame-mid",
    run: driveBusyTimers,
    wait: "#timers .tmx > .tmx-row.soon",
    models: ["panel", "itemdiff", "timers"],
  },
  {
    id: "timeline behind its hold",
    scenario: "ingame-mid",
    run: () => { driveTimelineHeld(); driveBusyTimers(); },
    wait: "#timers[hidden]",
    // The timeline model is built from the rows the hold lets through, so it
    // has none here.
    models: ["panel", "itemdiff"],
  },
];

async function measureMoveMode(browser) {
  const states = {};
  for (const scene of MOVE_SCENES) {
    const context = await browser.newContext({ viewport: { width: 1920, height: 1080 } });
    const page = await context.newPage();
    const problems = [];
    page.on("pageerror", (error) => problems.push(error.message));
    await serve(page);
    await page.goto(`${ORIGIN}/overlay.html?preview=${scene.scenario}`);
    await page.addStyleTag({ content: "*, *::before, *::after { transition: none !important; animation: none !important; }" });
    try {
      await page.waitForFunction(() => document.getElementById("panel")?.style.left, undefined, { timeout: 15000 });
      await page.evaluate(() => previewRuntime.replaySettled());
      await page.evaluate(`globalThis.liveOf = ${liveOf.toString()}`);
      for (const helper of [driveSkills, driveHoldBack, driveTimelineHeld, driveBusyTimers, driveWardsUsed]) {
        await page.evaluate(`globalThis.${helper.name} = ${helper.toString()}`);
      }
      if (scene.run) await page.evaluate(scene.run);
      await page.waitForSelector(scene.wait, { state: "attached", timeout: 15000 });
      // The panels have rendered; a short pause lets the one-second paths settle.
      await page.waitForTimeout(400);
      const before = await page.evaluate(readMoveFacts, MOVE_PANEL_IDS);
      await page.evaluate(driveMoveMode);
      await page.waitForSelector("body.moving", { state: "attached", timeout: 15000 });
      if (scene.afterEnter) await page.evaluate(scene.afterEnter);
      await page.waitForTimeout(400);
      const during = await page.evaluate(readMoveFacts, MOVE_PANEL_IDS);
      await page.evaluate(() => previewRuntime.emit("move-mode", { on: false }));
      await page.waitForSelector("body:not(.moving)", { state: "attached", timeout: 15000 });
      await page.waitForTimeout(400);
      const after = await page.evaluate(readMoveFacts, MOVE_PANEL_IDS);
      states[scene.id] = {
        models: scene.models,
        // The scene changes what the data says while the mode is on; at its
        // end the page draws that, so "after" is not "before".
        caughtUp: Boolean(scene.afterEnter),
        before,
        during,
        after,
      };
    } catch (error) {
      throw new Error(`move mode scene "${scene.id}": ${error.message}\n${problems.join("\n")}`);
    } finally {
      await context.close();
    }
  }
  return states;
}

// ---------------------------------------------------------------------------
// Runner.

// Computed colour string to "#rrggbb" / "#rrggbbaa". Runs in the page.
function readColours({ measure, tokens }) {
  const toHex = (value) => {
    const channels = value.match(/-?\d*\.?\d+(?:e-?\d+)?/g)?.map(Number) ?? [];
    const scale = value.startsWith("color(") ? 255 : 1;
    const rgb = channels.slice(0, 3).map((channel) => Math.round(channel * scale));
    const alpha = channels.length > 3 ? channels[3] : 1;
    if (rgb.length !== 3 || rgb.some((channel) => Number.isNaN(channel))) {
      throw new Error(`not a colour: ${value}`);
    }
    const hex = (channel) => channel.toString(16).padStart(2, "0");
    return `#${rgb.map(hex).join("")}${alpha < 1 ? hex(Math.round(alpha * 255)) : ""}`;
  };
  const found = { tokens: {}, elements: {} };
  for (const [key, [selector, property, pseudo]] of Object.entries(measure)) {
    const element = document.querySelector(selector);
    if (!element) throw new Error(`${key}: nothing matches ${selector}`);
    let value = getComputedStyle(element, pseudo)[property];
    // A vertical two-stop gradient (`linear-gradient(a, b)`): its two colours,
    // top and bottom.
    if (property === "backgroundImage") {
      const stops = value.match(/rgba?\([^)]*\)/g);
      if (value.startsWith("linear-gradient(") === false || stops?.length !== 2) throw new Error(`${key}: not a two-stop gradient: ${value}`);
      found.elements[`${key}.top`] = toHex(stops[0]);
      found.elements[`${key}.bottom`] = toHex(stops[1]);
      continue;
    }
    // A shadow lists its colour next to the offsets and the blur.
    if (property === "boxShadow") value = value.match(/(?:rgba?|color)\([^)]*\)/)[0];
    // A text shadow lists offsets next to its colour; every layer the
    // minimap scripts write shares one colour, the first one is read.
    if (property === "textShadow") {
      const first = value.match(/(?:rgba?|color)\([^)]*\)/);
      if (!first) throw new Error(`${key}: no shadow colour in ${value}`);
      value = first[0];
    }
    found.elements[key] = toHex(value);
  }
  // A probe element, appended only for the reading, asks the cascade for the
  // token alone.
  for (const name of tokens) {
    const probe = document.createElement("div");
    probe.style.color = `var(--${name})`;
    document.body.append(probe);
    found.tokens[`--${name}`] = toHex(getComputedStyle(probe).color);
    probe.remove();
  }
  found.dataTheme = document.documentElement.getAttribute("data-theme");
  return found;
}

function serve(page) {
  const runtime = `${readFileSync(join(PREVIEW_DIR, "fixtures.js"), "utf8")}\n${readFileSync(
    join(PREVIEW_DIR, "mock-bootstrap.js"),
    "utf8",
  )}`;
  return page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== ORIGIN) {
      // The windows ask the CDN for item and champion images; the fetch calls
      // are answered by the preview runtime, the images are not needed.
      if (route.request().resourceType() === "image") {
        return route.fulfill({ status: 200, contentType: "image/png", body: ONE_PIXEL_PNG });
      }
      return route.abort();
    }
    if (url.pathname === "/dev/preview-runtime.js") {
      return route.fulfill({ status: 200, contentType: MIME[".js"], body: runtime });
    }
    const full = join(UI_DIR, url.pathname.slice(1));
    if (!full.startsWith(UI_DIR) || !existsSync(full)) return route.fulfill({ status: 404 });
    let body = readFileSync(full);
    if (extname(full) === ".html") {
      body = Buffer.from(
        body.toString("utf8").replace("<head>", '<head><script src="/dev/preview-runtime.js"></script>'),
      );
    }
    return route.fulfill({
      status: 200,
      contentType: MIME[extname(full)] ?? "application/octet-stream",
      body,
    });
  });
}

async function runScene(browser, file, scene, into, tokenList) {
  const context = await browser.newContext({ viewport: { width: 1920, height: 1080 } });
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (error) => problems.push(error.message));
  await serve(page);
  // A scene may change the browser before the page's scripts run.
  if (scene.init) await page.addInitScript(scene.init);
  // ORACLE_REPLAY_GAP_MS stretches the pause between the runtime's two
  // replays; the result must not change with it (a check on the oracle itself).
  const gap = process.env.ORACLE_REPLAY_GAP_MS;
  await page.goto(
    `${ORIGIN}/${file}?preview=${scene.scenario}${scene.query ? `&${scene.query}` : ""}${gap ? `&replayGap=${Number(gap)}` : ""}`,
  );
  // Colours never animate; the entry animations of the tracks and the width
  // transitions of the bars only delay the settled state.
  await page.addStyleTag({ content: "*, *::before, *::after { transition: none !important; animation: none !important; }" });
  try {
    // The scripts load after the storage snapshot, and the preview runtime
    // replays the scenario twice once the window listens; a driver that emits
    // before the second replay has returned would be overwritten by it. The
    // overlay places `#panel` as the last step of its start-up, so by then the
    // listeners exist and the replay is scheduled or done; the runtime says
    // when it is done, however late its timers run.
    if (file === "overlay.html") {
      await page.waitForFunction(() => document.getElementById("panel")?.style.left, undefined, {
        timeout: 15000,
      });
      await page.evaluate(() => previewRuntime.replaySettled());
    }
    // The drivers share this helper; they run in the page and see it as a global.
    await page.evaluate(`globalThis.liveOf = ${liveOf.toString()}`);
    await page.evaluate(`globalThis.augmentOf = ${augmentOf.toString()}`);
    await page.evaluate(`globalThis.jungleOf = ${jungleOf.toString()}`);
    for (const step of scene.steps) {
      if (step.run) await page.evaluate(step.run);
      await page.waitForSelector(step.wait, { state: "attached", timeout: 15000 });
      const found = await page.evaluate(readColours, {
        measure: step.measure,
        tokens: scene.tokens ? tokenList : [],
      });
      Object.assign(into.elements, found.elements);
      if (scene.tokens) {
        Object.assign(into.tokens, found.tokens);
        into.dataTheme = found.dataTheme;
      }
    }
  } catch (error) {
    throw new Error(`scene "${scene.id}" (${file}?preview=${scene.scenario}): ${error.message}\n${problems.join("\n")}`);
  } finally {
    await context.close();
  }
}

async function measureDocument(browser, file, scenes, tokenList) {
  const into = { dataTheme: undefined, tokens: {}, elements: {} };
  for (const scene of scenes) await runScene(browser, file, scene, into, tokenList);
  return { dataTheme: into.dataTheme, tokens: into.tokens, elements: into.elements };
}

// ---------------------------------------------------------------------------
// The jungle route's ring: the one thing the overlay animates that is not a
// colour. Chromium runs `jungle-route-ring 1s ease-out infinite`
// (ui/jungle-route.css) on the real element; the page's animation is paused at
// fixed moments and the computed transform and opacity are read, so the Rust
// keyframes are compared with what the browser interpolates. `uiAnim_v1 = "0"`
// (html.no-anim) and the system's reduced-motion preference switch it off.

// Runs in the page: the animation of the ring at the given moments, or the
// element as it stands when there is none.
function readRing(moments) {
  const ring = document.querySelector("#jungle-route-minimap .jungle-route__ring");
  const style = getComputedStyle(ring);
  const scaleOf = () => {
    const matrix = style.transform.match(/^matrix\(([^,]+),/);
    return matrix ? Number(matrix[1]) : 1;
  };
  const read = () => ({ scale: scaleOf(), opacity: Number(style.opacity) });
  const animation = ring.getAnimations()[0] ?? null;
  const found = {
    animationName: style.animationName,
    duration: style.animationDuration,
    timing: style.animationTimingFunction,
    iterations: style.animationIterationCount,
    scale0: Number(ring.style.getPropertyValue("--jr-s0")),
    border: style.borderTopWidth,
    running: animation !== null,
  };
  if (!animation) return { ...found, still: read(), samples: [] };
  animation.pause();
  const samples = moments.map((milliseconds) => {
    animation.currentTime = milliseconds;
    return { milliseconds, ...read() };
  });
  return { ...found, still: null, samples };
}

async function measureRing(browser) {
  const open = async (options) => {
    const context = await browser.newContext({ viewport: { width: 1920, height: 1080 }, ...options });
    const page = await context.newPage();
    await serve(page);
    await page.goto(`${ORIGIN}/overlay.html?preview=ingame-jungle-route`);
    await page.waitForFunction(() => document.getElementById("panel")?.style.left, undefined, { timeout: 15000 });
    await page.evaluate(() => previewRuntime.replaySettled());
    await page.waitForSelector("#jungle-route-minimap .jungle-route__ring", { state: "attached", timeout: 15000 });
    return { context, page };
  };
  const moments = [...Array.from({ length: 20 }, (_, step) => step * 50), 999];
  const found = {};
  const animated = await open({ reducedMotion: "no-preference" });
  try {
    found.animated = await animated.page.evaluate(readRing, moments);
    // The Windows animation switch of the main window: the same preference
    // the page's `html.no-anim` follows.
    await animated.page.evaluate(() => AppStorage.setItem("uiAnim_v1", "0"));
    await animated.page.waitForSelector("html.no-anim", { state: "attached", timeout: 15000 });
    found.noAnim = await animated.page.evaluate(readRing, moments);
    // Switched back on after the ring stood still for longer than a pulse's
    // half: removing `animation: none` starts a new animation on the same
    // element, at its first keyframe and not where a running one would be.
    await animated.page.waitForTimeout(750);
    await animated.page.evaluate(() => AppStorage.setItem("uiAnim_v1", "1"));
    await animated.page.waitForFunction(
      () => !document.documentElement.classList.contains("no-anim"),
      undefined,
      { timeout: 15000 },
    );
    found.reEnabled = await animated.page.evaluate(() => {
      const ring = document.querySelector("#jungle-route-minimap .jungle-route__ring");
      const animation = ring.getAnimations()[0] ?? null;
      const style = getComputedStyle(ring);
      return {
        animationName: style.animationName,
        running: animation !== null,
        // A resumed animation would be 750 ms or more into its period.
        beginsAtFirstKeyframe: animation !== null && animation.currentTime < 500,
      };
    });
  } finally {
    await animated.context.close();
  }
  const reduced = await open({ reducedMotion: "reduce" });
  try {
    found.reducedMotion = await reduced.page.evaluate(readRing, moments);
  } finally {
    await reduced.context.close();
  }
  return found;
}

// ---------------------------------------------------------------------------
// The enemy jungler's animations, its canvas and its boxes. Chromium runs the
// two CSS animations of the card on the real elements (`jungle-pulse` of the
// MIA glow, `jungle-sighting-pulse` of a fresh strip); each is paused at fixed
// moments and the computed value is read, so the Rust curves are compared with
// what the browser interpolates. The canvas is drawn by the real renderer and
// read back pixel by pixel.

// Runs in the page: the glow of the danger card, as animated or as it stands.
function readGlow(moments) {
  const card = document.querySelector("#jungler .ov-jungler--danger");
  const after = getComputedStyle(card, "::after");
  const animation = document.getAnimations().find((a) => a.effect?.target === card && a.effect.pseudoElement === "::after") ?? null;
  const found = {
    animationName: after.animationName,
    duration: after.animationDuration,
    direction: after.animationDirection,
    iterations: after.animationIterationCount,
    timing: after.animationTimingFunction,
    boxShadow: after.boxShadow,
    inset: [after.top, after.right, after.bottom, after.left],
    position: getComputedStyle(card).position,
    pointerEvents: after.pointerEvents,
    running: animation !== null,
    animatedProperties: animation
      ? [...new Set(animation.effect.getKeyframes().flatMap((frame) => Object.keys(frame)))]
        .filter((name) => !["offset", "easing", "composite", "computedOffset"].includes(name))
      : [],
  };
  if (!animation) return { ...found, still: { opacity: Number(after.opacity) }, samples: [] };
  animation.pause();
  const samples = moments.map((milliseconds) => {
    animation.currentTime = milliseconds;
    return { milliseconds, opacity: Number(getComputedStyle(card, "::after").opacity) };
  });
  return { ...found, still: null, samples };
}

// Runs in the page: the pulse of a fresh sighting strip.
function readStripPulse(moments) {
  const strip = document.querySelector("#jungler .gank-sighting--fresh");
  const style = getComputedStyle(strip);
  const animation = strip.getAnimations()[0] ?? null;
  const rgba = (text) => (text.match(/-?\d*\.?\d+/g) ?? []).map(Number);
  const found = {
    animationName: style.animationName,
    duration: style.animationDuration,
    iterations: style.animationIterationCount,
    timing: style.animationTimingFunction,
    running: animation !== null,
  };
  if (!animation) return { ...found, still: rgba(style.backgroundColor), samples: [] };
  animation.pause();
  const samples = moments.map((milliseconds) => {
    animation.currentTime = milliseconds;
    return { milliseconds, rgba: rgba(getComputedStyle(strip).backgroundColor) };
  });
  return { ...found, still: null, samples };
}

// Runs in the page: the boxes of the elements the card and the layer are made of.
function readBoxes() {
  const boxOf = (element) => {
    const box = element.getBoundingClientRect();
    return { x: box.x, y: box.y, width: box.width, height: box.height };
  };
  const rect = (selector) => {
    const element = document.querySelector(selector);
    return element ? boxOf(element) : null;
  };
  return {
    plate: rect("#jungler"), title: rect("#jungler > .op-title"), card: rect("#jungler .ov-jungler"),
    head: rect("#jungler .ov-jungler__head"), icon: rect("#jungler .ov-jungler__icon"),
    name: rect("#jungler .ov-jungler__name"), chip: rect("#jungler .ov-jungler__chip"),
    detail: rect("#jungler .ov-jungler__detail"), none: rect("#jungler .ov-jungler__none"),
    strip: rect("#jungler .gank-sighting"),
    notes: [...document.querySelectorAll("#jungler > .ov-jungler__note")].map(boxOf),
    layer: rect("#jungler-heatmap"), layerChip: rect("#jungler-heatmap-chip"), layerTag: rect("#jungler-heatmap-tag"),
  };
}

// Runs in the page: the pixels of the canvas the renderer drew.
function readCanvas(points) {
  const canvas = document.getElementById("jungler-heatmap-canvas");
  const context = canvas.getContext("2d");
  // The sensor's stamp is the page's clock when the frame was built.
  const frame = { ...window.jungleTracker.get().probability, timestamp: 0 };
  return {
    opacity: Number(getComputedStyle(canvas).opacity),
    width: canvas.width,
    height: canvas.height,
    cssWidth: canvas.getBoundingClientRect().width,
    frame,
    samples: points.map(([x, y]) => ({ x, y, rgba: [...context.getImageData(x, y, 1, 1).data] })),
  };
}

const JUNGLE_PAGE = "overlay.html?preview=ingame-jungler&pet=off";

async function openJungler(browser, query, options = {}) {
  const context = await browser.newContext({ viewport: { width: 1920, height: 1080 }, ...options });
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (error) => problems.push(error.message));
  await serve(page);
  await page.goto(`${ORIGIN}/${JUNGLE_PAGE}&${query}`);
  await page.waitForFunction(() => document.getElementById("panel")?.style.left, undefined, { timeout: 15000 });
  await page.evaluate(() => previewRuntime.replaySettled());
  await page.evaluate(`globalThis.jungleOf = ${jungleOf.toString()}`);
  return { context, page, problems };
}

// The catalogue the preview does not load: any champion has an icon.
function giveIcons() {
  LolData.champIconUrl = () => "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
}

async function measureJungler(browser) {
  const glowMoments = [...Array.from({ length: 31 }, (_, step) => step * 100), 999, 1001, 1999, 2001];
  const stripMoments = [...Array.from({ length: 27 }, (_, step) => step * 100), 599, 601, 1199, 1201, 1799, 1801, 2399, 2401];
  const found = {};
  const animated = await openJungler(browser, "jungle=mia&jungleFrozen", { reducedMotion: "no-preference" });
  try {
    const { page } = animated;
    // Both animations begin when the page builds the card, so build it now.
    await page.evaluate(() => jungleOf(901, "mia"));
    await page.waitForSelector("#jungler .ov-jungler--danger", { state: "attached", timeout: 15000 });
    await page.waitForSelector("#jungler .gank-sighting--fresh", { state: "attached", timeout: 15000 });
    found.glow = await page.evaluate(readGlow, glowMoments);
    found.strip = await page.evaluate(readStripPulse, stripMoments);
    // The Windows animation switch of the main window: the stylesheet the
    // overlay loads has no rule for it on this card.
    await page.evaluate(() => AppStorage.setItem("uiAnim_v1", "0"));
    await page.waitForSelector("html.no-anim", { state: "attached", timeout: 15000 });
    await page.evaluate(() => jungleOf(902, "mia"));
    await page.waitForSelector("#jungler .gank-sighting--fresh", { state: "attached", timeout: 15000 });
    found.noAnim = { glow: await page.evaluate(readGlow, [0, 500]), strip: await page.evaluate(readStripPulse, [0, 600]) };
  } finally {
    await animated.context.close();
  }
  const reduced = await openJungler(browser, "jungle=mia&jungleFrozen", { reducedMotion: "reduce" });
  try {
    await reduced.page.evaluate(() => jungleOf(901, "mia"));
    await reduced.page.waitForSelector("#jungler .gank-sighting--fresh", { state: "attached", timeout: 15000 });
    found.reducedMotion = {
      glow: await reduced.page.evaluate(readGlow, [0, 500]),
      strip: await reduced.page.evaluate(readStripPulse, [0, 600]),
    };
  } finally {
    await reduced.context.close();
  }
  // The renderer's canvas, at points that sit on cells, between two that
  // overlap, on the edge of a blob and far from all of them.
  const heat = await openJungler(browser, "jungle=tracking&jungleFrozen");
  try {
    await heat.page.evaluate(giveIcons);
    await heat.page.evaluate(() => jungleOf(903, "tracking", (snapshot) => { snapshot.probability.spread = 0.2; }));
    await heat.page.waitForSelector("#jungler-heatmap:not([hidden])", { state: "attached", timeout: 15000 });
    const points = [
      [236, 144], [220, 167], [266, 114], [190, 190], [137, 236], [106, 266], [304, 76], [171, 114],
      [228, 155], [250, 144], [236, 118], [236, 170], [20, 360], [376, 4], [190, 223],
    ];
    found.canvas = await heat.page.evaluate(readCanvas, points);
  } finally {
    await heat.context.close();
  }
  // The boxes of every state the card has.
  found.boxes = {};
  for (const [name, variant, edit] of [
    ["warning", "tracking"], ["danger", "mia"], ["info", "spotted"], ["safe", "dead"], ["muted", "early"],
    ["none", "tracking", "none"], ["needs_calibration", "needs_calibration"], ["unsupported", "unsupported"],
  ]) {
    const state = await openJungler(browser, `jungle=${variant}&jungleFrozen`);
    try {
      await state.page.evaluate(giveIcons);
      await state.page.evaluate(
        ([shown, none]) => jungleOf(901, shown, none ? (snapshot) => { snapshot.jungler = null; } : undefined),
        [variant, edit === "none"],
      );
      await state.page.waitForSelector("#jungler .op-title", { state: "attached", timeout: 15000 });
      found.boxes[name] = await state.page.evaluate(readBoxes);
    } finally {
      await state.context.close();
    }
  }
  // The card in move mode: `body.moving #jungler` has `min-width: 90px` where
  // the plate otherwise has 190. A card whose content is narrower than 190
  // shrinks, one that is wider does not.
  found.moveBoxes = {};
  for (const [name, variant, reason] of [["compact", "loading_icons", "Wait"], ["wide", "tracking", undefined]]) {
    const state = await openJungler(browser, `jungle=${variant}&jungleFrozen`);
    try {
      await state.page.evaluate(
        ([shown, text]) => jungleOf(901, shown, text ? (snapshot) => { snapshot.reason = text; } : undefined),
        [variant, reason],
      );
      await state.page.waitForSelector("#jungler .op-title", { state: "attached", timeout: 15000 });
      const normal = await state.page.evaluate(readBoxes);
      await state.page.evaluate(() => previewRuntime.emit("move-mode", { on: true }));
      await state.page.waitForSelector("body.moving", { state: "attached", timeout: 15000 });
      const moving = await state.page.evaluate(readBoxes);
      found.moveBoxes[name] = { normal, moving };
    } finally {
      await state.context.close();
    }
  }
  return found;
}

const browser = await chromium.launch();
let golden;
try {
  const overlay = await measureDocument(
    browser,
    "overlay.html",
    [...OVERLAY_SCENES, ...AUGMENT_SCENES, ...JUNGLER_SCENES],
    OVERLAY_TOKENS,
  );
  const loadscreen = await measureDocument(browser, "loadscreen.html", LOADSCREEN_SCENES, LOADSCREEN_TOKENS);
  const moveMode = await measureMoveMode(browser);
  golden = {
    document: "ui/overlay.html and ui/loadscreen.html with their own scripts, computed by Chromium",
    overlay,
    loadscreen,
    jungleRouteRing: await measureRing(browser),
    jungler: await measureJungler(browser),
    moveMode,
  };
} finally {
  await browser.close();
}
const text = JSON.stringify(golden, null, 2) + "\n";

if (!CHECK) {
  mkdirSync(dirname(GOLDEN_PATH), { recursive: true });
  writeFileSync(GOLDEN_PATH, text);
  console.log(
    `wrote overlay_theme.json (${Object.keys(golden.overlay.tokens).length} tokens, ` +
      `${Object.keys(golden.overlay.elements).length} elements, ` +
      `${Object.keys(golden.loadscreen.tokens).length} loadscreen inks, ` +
      `${Object.keys(golden.loadscreen.elements).length} loadscreen elements)`,
  );
} else if (existsSync(GOLDEN_PATH) && readFileSync(GOLDEN_PATH, "utf8") === text) {
  console.log("overlay_theme.json ok");
} else {
  console.error("overlay_theme.json diverges from the computed overlay document");
  process.exit(1);
}
