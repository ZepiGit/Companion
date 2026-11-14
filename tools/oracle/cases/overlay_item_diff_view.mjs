// Golden cases for the `overlay_item_diff_view` module of companion-core: the
// item value panel (`#itemdiff`) as ui/overlay.js and ui/item-diff.js leave it
// in the DOM.
//
// `renderItemValue` is sliced out of ui/overlay.js and runs against the real
// shared.js, i18n.js, dom.js and item-diff.js inside a jsdom window that holds
// the `#itemdiff` host, so every text, number, icon URL and marker the panel
// shows comes from the running JS. The recorded value is a projection of that
// DOM in the terms the Rust view uses; nothing in the bridge computes a result
// of its own. The item table is the preview catalog the Playwright overlay
// specs use (ui/tests/fixtures/items-preview-16.18.1.json), normalized by the
// real normalizeItemData.
//
// Case shape: fn "Date.__itemDiffViewOracle", args [spec] (the bridge hangs on
// the shared FixedDate class, like the other modules). `spec`:
//
//   store      key -> raw string, as AppStorage keeps it
//   live       the `live` payload handed to renderItemValue()
//   itemEdits  edits on LolData.items after normalization, { path, set } |
//              { path, delete: true }, dotted paths (cases/items.mjs)
//   champs     { championId: slug } for LolData.champs (default: unset)
//   versions   { version, itemVersion, metaVersion } of LolData after
//              normalization; metaVersion is unset unless given
//   noItems    LolData.items and the patch versions are not loaded yet
//   noItemTable  only LolData.items is missing; the patch versions stay

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { JSDOM } from "jsdom";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const V = "16.18.1";
const FIXTURE = JSON.parse(read("tests/fixtures/items-preview-16.18.1.json"));

const SHARED = read("shared.js");
const I18N_SOURCE = read("i18n.js");
const DOM = read("dom.js");
const ITEM_DIFF = read("item-diff.js");
const OVERLAY = read("overlay.js");

function between(source, from, to, label) {
  const start = source.indexOf(from);
  const end = source.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`oracle: ${label} moved in its source file`);
  return source.slice(start, end);
}

// The adapter around ItemDiff and the mode set it gates on.
const RENDER_SOURCE =
  between(OVERLAY, "const TIMER_MODES", "\n", "the timer mode set") +
  "\n" +
  between(OVERLAY, "function renderItemValue(", "// Control wards", "renderItemValue");

// The same preview scenarios the Playwright specs emit.
const PREVIEW = (() => {
  const sandbox = { window: {}, console, Date: FixedDate };
  vm.createContext(sandbox);
  vm.runInContext(read("../tools/preview/fixtures.js"), sandbox, {
    filename: "tools/preview/fixtures.js",
  });
  return sandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;
})();

function applyEdits(root, edits) {
  for (const edit of edits ?? []) {
    const keys = edit.path.split(".");
    const last = keys.pop();
    let node = root;
    for (const key of keys) node = node[key];
    if ("set" in edit) node[last] = structuredClone(edit.set);
    else if (edit.delete) delete node[last];
    else throw new Error(`unknown edit ${JSON.stringify(edit)}`);
  }
}

// A fresh window per case: the host element, the real scripts, the preview
// catalog installed and the store seeded.
function contextFor(spec) {
  const dom = new JSDOM('<!doctype html><body><div id="itemdiff" class="opanel" hidden></div></body>', {
    runScripts: "outside-only",
  });
  const store = { ...(spec.store ?? {}) };
  dom.window.AppStorage = {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
    setItem: (key, value) => {
      store[key] = String(value);
    },
    removeItem: (key) => {
      delete store[key];
    },
  };
  const run = (code, filename) => vm.runInContext(code, dom.getInternalVMContext(), { filename });
  run(SHARED, "ui/shared.js");
  run(I18N_SOURCE, "ui/i18n.js");
  run(DOM, "ui/dom.js");
  run(ITEM_DIFF, "ui/item-diff.js");
  dom.window.__fixture = structuredClone(FIXTURE);
  dom.window.__champs = spec.champs
    ? Object.fromEntries(Object.entries(spec.champs).map(([id, slug]) => [id, { slug, name: slug }]))
    : null;
  run(
    `{
      const next = LolData.normalizeItemData(__fixture.dataDragon, __fixture.evidence, "${V}", "en_US");
      LolData.items = next.items;
      LolData.nameIndex = next.nameIndex;
      LolData.version = "${V}";
      LolData.itemVersion = "${V}";
      LolData.champs = __champs;
    }`,
    "oracle",
  );
  dom.window.__edits = spec.itemEdits ?? [];
  dom.window.__applyEdits = applyEdits;
  run("__applyEdits(LolData.items, __edits)", "oracle");
  if (spec.versions) {
    run(
      `LolData.version = ${JSON.stringify(spec.versions.version)};
       LolData.itemVersion = ${JSON.stringify(spec.versions.itemVersion)};
       LolData.metaVersion = ${JSON.stringify(spec.versions.metaVersion ?? null)};`,
      "oracle",
    );
  }
  if (spec.noItemTable) run("LolData.items = null;", "oracle");
  if (spec.noItems) run("LolData.items = null; LolData.version = null; LolData.itemVersion = null;", "oracle");
  run(
    `let moving = false;
     const overlaysAllowed = () => true;
     function applyPanelPositions() {}
     ${RENDER_SOURCE}`,
    "ui/overlay.js",
  );
  return dom;
}

const text = (node, selector) => node.querySelector(selector)?.textContent ?? null;
const has = (node, name) => node.classList.contains(name);

function projectSlot(slot) {
  const image = slot.querySelector("img");
  return {
    trinket: has(slot, "item-diff__slot--trinket"),
    filled: has(slot, "item-diff__slot--filled"),
    unknown: has(slot, "item-diff__slot--unknown"),
    title: slot.title,
    icon: image ? image.getAttribute("src") : null,
    alt: image ? image.alt : null,
    count: text(slot, ".item-diff__count"),
  };
}

function projectPlayer(cell) {
  if (has(cell, "item-diff__player--empty")) return null;
  const portrait = cell.querySelector(".item-diff__portrait");
  const value = cell.querySelector(".item-diff__value");
  const name = cell.querySelector(".item-diff__name");
  return {
    me: has(cell, "item-diff__player--me"),
    portrait: portrait.tagName === "IMG" ? portrait.getAttribute("src") : null,
    name: name.textContent,
    nameTitle: name.title,
    value: {
      text: value.textContent,
      title: value.title,
      unknown: has(value, "item-diff__value--unknown"),
      aria: value.getAttribute("aria-label"),
    },
    slots: [...cell.querySelectorAll(".item-diff__slot")].map(projectSlot),
  };
}

function projectTeam(root, side) {
  const team = root.querySelector(`.item-diff__team--${side}`);
  return {
    sum: text(team, ".item-diff__sum"),
    sumTitle: team.querySelector(".item-diff__sum").title,
    label: text(team, ".item-diff__team-label"),
    incomplete: text(team, ".item-diff__incomplete"),
  };
}

function projectDelta(root) {
  const delta = root.querySelector(".item-diff__delta");
  const kind = ["incomplete", "lead", "behind", "equal"].find((name) => has(delta, `item-diff__delta--${name}`));
  const arrow = delta.querySelector("svg");
  const path = arrow?.querySelector("path");
  return {
    kind,
    text: text(delta, ".item-diff__delta-text"),
    title: delta.title,
    aria: delta.getAttribute("aria-label"),
    arrow: arrow ? (has(arrow, "item-diff__arrow--left") ? "left" : "right") : null,
    rotated: path ? path.getAttribute("transform") : null,
  };
}

function renderOp(spec) {
  const dom = contextFor(spec);
  dom.window.__live = structuredClone(spec.live);
  vm.runInContext("renderItemValue(__live)", dom.getInternalVMContext());
  const host = dom.window.document.getElementById("itemdiff");
  if (host.hidden) {
    if (host.childElementCount !== 0) throw new Error("oracle: a hidden #itemdiff still holds children");
    return { hidden: true };
  }
  const root = host.querySelector(".item-diff");
  return {
    hidden: false,
    title: text(root, ".item-diff__title"),
    left: projectTeam(root, "left"),
    right: projectTeam(root, "right"),
    delta: projectDelta(root),
    kills: [...root.querySelector(".item-diff__kills").children].map((child) => child.textContent),
    rows: [...root.querySelectorAll(".item-diff__row")].map((row) => ({
      left: projectPlayer(row.querySelector(".item-diff__player--left")),
      right: projectPlayer(row.querySelector(".item-diff__player--right")),
    })),
  };
}

FixedDate.__itemDiffViewOracle = (spec) => renderOp(spec);

const item = (id, count = 1, slot = 0) => ({ id, count, slot });
const player = (team, n, items, extra = {}) => ({
  key: `${team}:${n}`, isMe: false, champion: `Champ ${team}${n}`, championKey: null, team,
  kills: 0, deaths: 0, assists: 0, items, ...extra,
});
const squad = (team, make, extra = () => ({})) =>
  [0, 1, 2, 3, 4].map((i) => player(team, i, make(i), extra(i)));
const live = (team, players, extra = {}) => ({
  inGame: true, sessionKey: "s", gameMode: "CLASSIC", team, players, ...extra,
});
const render = (id, liveSnapshot, extra = {}) => ({
  id, fn: "Date.__itemDiffViewOracle", args: [{ live: liveSnapshot, ...extra }],
});
const withLang = (code, extra = {}) => ({ store: { uiLang_v1: code }, ...extra });
// A probe player on ORDER with an empty CHAOS partner.
const probe = (items, extra) =>
  live("ORDER", [player("ORDER", 0, items, extra), player("CHAOS", 0, [])]);

// The ten champions of the preview roster, keyed like the preview static meta.
const ROSTER_CHAMPS = {
  86: "Garen", 64: "LeeSin", 103: "Ahri", 81: "Ezreal", 40: "Janna",
  24: "Jax", 120: "Hecarim", 157: "Yasuo", 51: "Caitlyn", 117: "Lulu",
};
const w2 = (options = {}) => PREVIEW.w2.items({ observedAtUnixMs: 1700000000000, ...options });
const roster = (options, extra = {}) => ({ champs: ROSTER_CHAMPS, ...extra, live: w2(options) });
const renderRoster = (id, options, extra) => ({
  id, fn: "Date.__itemDiffViewOracle", args: [roster(options, extra)],
});

// "5v5" of ui/tests/item-diff.test.mjs: roles and champions contradict the
// input order and the two teams are interleaved.
const orderSquad = squad("ORDER", (i) => [item(1001, i + 1)], (i) => ({
  kills: i + 1,
  champion: ["Zed", "Ahri", "Jinx", "Thresh", "Garen"][4 - i],
  championKey: ["Zed", "Ahri", "Jinx", "Thresh", "Garen"][4 - i],
}));
const chaosSquad = squad("CHAOS", (i) => [item(1055, i + 1)], (i) => ({ kills: 2 * i }));
const interleaved = [];
for (let i = 0; i < 5; i += 1) interleaved.push(chaosSquad[i], orderSquad[i]);

// Standard of the JS DOM tests: boots stacked by row, a trinket, enemy items
// across the slots.
const standard = (own = "ORDER") =>
  live(own, [
    ...squad("ORDER", (i) => [item(1001, i + 1, 0), item(2423, 1, 6)], (i) => ({ champion: `Ally${i}`, kills: i })),
    ...squad("CHAOS", (i) => [item(1055, 1, i)], (i) => ({ champion: `Foe${i}`, kills: 1 })),
  ]);
const duel = (leftItem, rightItem, extra = {}) =>
  live("ORDER", [...squad("ORDER", () => [item(leftItem)]), ...squad("CHAOS", () => [item(rightItem)])], extra);
const empties = () => [...squad("ORDER", () => []), ...squad("CHAOS", () => [])];

const cases = [
  // The preview scenario of the Playwright spec and its variants.
  renderRoster("w2-base", {}),
  renderRoster("w2-slots-and-kills-alt", { variant: "slots", kills: "alt" }),
  renderRoster("w2-swap", { variant: "swap" }),
  renderRoster("w2-count", { variant: "count" }),
  renderRoster("w2-order-swapped", { order: "swapped" }),
  renderRoster("w2-unknown-enemy", { unknownKey: "W2Enemy1#EUW" }),
  renderRoster("w2-unknown-own", { unknownKey: "Zeptarus#EUW" }),
  renderRoster("w2-without-roster-table", {}, { champs: null }),
  renderRoster("w2-german", {}, withLang("de")),
  renderRoster("w2-korean-unknown-enemy", { unknownKey: "W2Enemy1#EUW" }, withLang("ko")),

  // Own team left, input order kept, the sign flips with the own team.
  render("5v5-order-own", live("ORDER", interleaved)),
  render("5v5-chaos-own", live("CHAOS", interleaved)),
  render("standard-lead-left", duel(3031, 1001)),
  render("standard-behind-right", duel(1001, 3031)),
  render("standard-tie", duel(1001, 1001)),
  render("standard", standard()),
  render("standard-chaos-own", standard("CHAOS")),
  render("tie-zero-sums", live("ORDER", empties())),
  render("big-delta-grouping", live("ORDER", [
    ...squad("ORDER", () => [item(3031, 3, 0), item(3089, 3, 1)]),
    ...squad("CHAOS", () => []),
  ])),
  render("kills-in-the-totals", live("ORDER", [
    ...squad("ORDER", () => [], (i) => ({ kills: i * 3 + 0.5 })),
    ...squad("CHAOS", () => [], (i) => ({ kills: i + 1.5 })),
  ])),

  // Unknown and incomplete inventories.
  render("unknown-id-incomplete-team", live("ORDER", [
    ...squad("ORDER", (i) => (i === 2 ? [item(1001), item(777777, 1, 1)] : [item(1001)])),
    ...squad("CHAOS", () => [item(1001)]),
  ])),
  render("items-null-is-unknown", live("ORDER", [
    ...squad("ORDER", (i) => (i === 0 ? null : [])),
    ...squad("CHAOS", () => []),
  ])),
  render("items-empty-is-a-real-zero", live("ORDER", [
    ...squad("ORDER", () => []),
    ...squad("CHAOS", () => []),
  ])),
  render("every-inventory-unknown", live("ORDER", [
    ...squad("ORDER", () => null),
    ...squad("CHAOS", () => null),
  ])),
  render("unknown-price-keeps-the-known-slots", live("ORDER", [
    ...squad("ORDER", (i) => (i === 1 ? [item(1001, 1, 0), item(777777, 2, 3)] : [item(1001)])),
    ...squad("CHAOS", () => [item(1001)]),
  ])),
  render("malformed-entry-voids-the-inventory", live("ORDER", [
    ...squad("ORDER", (i) => (i === 0 ? [item(1001, 1, 0), { id: 1001, count: 1 }] : [item(1001)])),
    ...squad("CHAOS", () => [item(1001)]),
  ])),
  render("duplicate-slot-voids-the-inventory", live("ORDER", [
    ...squad("ORDER", (i) => (i === 4 ? [item(1001, 1, 2), item(1055, 1, 2)] : [])),
    ...squad("CHAOS", () => []),
  ])),
  render("fewer-than-five-players", live("ORDER", [
    ...squad("ORDER", () => [item(1001)]).slice(0, 3),
    ...squad("CHAOS", () => [item(1001)]),
  ])),
  render("one-player-per-team", live("ORDER", [player("ORDER", 0, [item(1001)]), player("CHAOS", 0, [])])),
  render("incomplete-enemy-team", live("ORDER", [
    ...squad("ORDER", () => []),
    ...squad("CHAOS", () => []).slice(0, 4),
  ])),
  render("no-item-table", duel(1001, 3031), { noItems: true }),
  render("flat-values-without-a-table", live("ORDER", [
    ...squad("ORDER", () => [item(2423, 2, 6), item(2419, 1, 5)]),
    ...squad("CHAOS", () => [item(2421, 3), item(2424, 1, 1)]),
  ]), { noItems: true }),

  // Slots and counts.
  render("slots-follow-the-slot-field", live("ORDER", [
    player("ORDER", 0, [item(2423, 1, 6), item(3031, 1, 3), item(1001, 2, 0)]),
    player("CHAOS", 0, [item(1055, 1, 5)]),
  ])),
  render("count-zero-and-id-zero-take-no-slot", live("ORDER", [
    player("ORDER", 0, [item(1001, 0, 0), item(777777, 0, 1), item(0, 1, 2), { id: 0, count: 0, slot: 3 }, item(1055, 2, 4)]),
    player("CHAOS", 0, []),
  ])),
  render("count-badge-from-two", live("ORDER", [
    player("ORDER", 0, [item(1001, 1, 0), item(1055, 2, 1), item(1036, 12, 2)]),
    player("CHAOS", 0, []),
  ])),

  // Names and icons of the items.
  render("item-name-falls-back-to-the-id", probe([item(1001)]), {
    itemEdits: [{ path: "1001.name", set: "" }],
  }),
  render("item-icon-uses-its-own-asset-version", probe([item(1001), item(1055, 1, 1)]), {
    itemEdits: [{ path: "1001.assetVersion", set: "16.17.1" }],
  }),
  render("item-outside-the-table-keeps-its-icon", probe([item(1001), item(777777, 1, 1)])),
  // An item outside the table has no patch of its own: the installed item
  // patch comes first, then the latest one.
  ...[
    ["item-patch-before-latest", { version: "16.18.2", itemVersion: "16.18.1" }],
    ["latest-when-the-item-patch-is-empty", { version: "16.18.2", itemVersion: "" }],
    ["latest-when-the-item-patch-is-unset", { version: "16.18.2", itemVersion: null }],
    ["no-patch-at-all", { version: null, itemVersion: null }],
    ["item-patch-without-a-latest", { version: null, itemVersion: "16.18.1" }],
  ].map(([label, versions]) =>
    render(`patch-${label}`, live("ORDER", [
      player("ORDER", 0, [item(1001), item(777777, 1, 1)], { championKey: "Ahri" }),
      player("CHAOS", 0, []),
    ]), { versions, champs: { 103: "Ahri" } })),
  // The portrait follows the champion snapshot (`metaVersion || version`), the
  // icons follow the item snapshot; the two patches can differ. Item 1001 sits
  // in the table (its own asset patch is the preview's 16.18.1), 777777 does not.
  ...[
    ["meta-differs-from-item-and-latest", { version: "16.18.2", itemVersion: "16.18.1", metaVersion: "16.18.0" }],
    ["meta-empty-falls-to-latest", { version: "16.18.2", itemVersion: "16.18.1", metaVersion: "" }],
    ["meta-and-item-empty-fall-to-latest", { version: "16.18.2", itemVersion: "", metaVersion: "" }],
    ["meta-without-a-latest", { version: null, itemVersion: "16.18.1", metaVersion: "16.18.0" }],
    ["meta-alone", { version: null, itemVersion: null, metaVersion: "16.18.0" }],
    ["latest-alone", { version: "16.18.2", itemVersion: null, metaVersion: null }],
  ].map(([label, versions]) =>
    render(`patch-${label}`, live("ORDER", [
      player("ORDER", 0, [item(1001), item(777777, 1, 1)], { championKey: "Ahri" }),
      player("CHAOS", 0, []),
    ]), { versions, champs: { 103: "Ahri" } })),
  // An empty asset patch on the item itself passes to the installed item patch,
  // then to the latest.
  ...[
    ["item-patch", { version: "16.18.2", itemVersion: "16.18.1" }],
    ["latest", { version: "16.18.2", itemVersion: null }],
    ["nothing", { version: null, itemVersion: null }],
  ].map(([label, versions]) =>
    render(`patch-empty-own-asset-falls-to-${label}`, probe([item(1001), item(1055, 1, 1)]), {
      itemEdits: [{ path: "1001.assetVersion", set: "" }],
      versions,
    })),
  // No item table, but the patches are known: the icons still build, the names
  // fall back to the ids.
  ...[
    ["item-and-latest", { version: "16.18.2", itemVersion: "16.18.1", metaVersion: "16.18.0" }],
    ["latest-only", { version: "16.18.2", itemVersion: null, metaVersion: null }],
    ["item-only", { version: null, itemVersion: "16.18.1", metaVersion: null }],
    ["empty-item-patch", { version: "16.18.2", itemVersion: "", metaVersion: null }],
  ].map(([label, versions]) =>
    render(`patch-no-table-${label}`, probe([item(1001), item(777777, 1, 1)]), {
      noItemTable: true,
      versions,
    })),
  // The champion table (`LolData.champs`, set by `loadMeta`) and the item table
  // (`load`) arrive apart: with the items missing, a portrait still builds from
  // the champion snapshot's patch, and without the champions it does not.
  render("portrait-without-an-item-table", probe([item(1001), item(777777, 1, 1)], { championKey: "Ahri" }), {
    noItemTable: true,
    champs: { 103: "Ahri" },
    versions: { version: "16.18.2", itemVersion: null, metaVersion: "16.18.0" },
  }),
  render("no-portrait-without-the-champion-table", probe([item(1001)], { championKey: "Ahri" }), {
    noItemTable: true,
    versions: { version: "16.18.2", itemVersion: null, metaVersion: "16.18.0" },
  }),
  render("item-name-is-text", probe([item(1001)]), {
    itemEdits: [{ path: "1001.name", set: '<img src=x onerror="1">' }],
  }),

  // Champions: only an exact slug match shows a portrait.
  render("portrait-exact-slug-only", live("ORDER", [
    ...squad("ORDER", () => [], (i) => ({
      championKey: ["Aatrox", "aatrox", "Unknown", null, "Ahri"][i],
      champion: `Name ${i}`,
    })),
    ...squad("CHAOS", () => [], (i) => (i === 0 ? { championKey: "Ahri" } : {})),
  ]), { champs: { 266: "Aatrox", 103: "Ahri" } }),
  render("champion-name-is-text", probe([], { champion: '<b>"Zed"</b>', isMe: true })),
  render("own-player-is-marked", live("ORDER", [
    ...squad("ORDER", () => [], (i) => ({ isMe: i === 2 })),
    ...squad("CHAOS", () => [], (i) => ({ isMe: i === 0 })),
  ])),

  // Languages: the texts and nothing else follow `uiLang_v1`.
  ...["de", "es", "ko", "fr", "en", "xx", "de_DE", ""].map((code) =>
    render(`language-${code || "empty"}`, live("ORDER", [
      ...squad("ORDER", (i) => (i === 0 ? [item(777777)] : [item(1001)])),
      ...squad("CHAOS", (i) => (i === 1 ? null : [item(1001)])),
    ]), withLang(code))),
  ...["de", "es", "ko", "fr"].map((code) =>
    render(`language-${code}-lead`, standard(), withLang(code))),
  ...["de", "es"].map((code) =>
    render(`language-${code}-behind`, duel(1001, 3031), withLang(code))),

  // When the panel is not drawn at all.
  render("not-in-game", { inGame: false }),
  render("no-live-payload", null),
  render("in-game-flag-must-be-true", { ...standard(), inGame: 1 }),
  render("no-own-team", { ...standard(), team: null }),
  render("foreign-own-team", { ...standard(), team: "BLUE" }),
  render("no-players", { ...standard(), players: null }),
  render("empty-players", { ...standard(), players: [] }),
  render("no-enemy-half", live("ORDER", squad("ORDER", () => []))),
  render("no-own-half", live("ORDER", squad("CHAOS", () => []))),
  render("six-players-fail-closed", live("ORDER", [
    ...squad("ORDER", () => []), player("ORDER", 5, []), ...squad("CHAOS", () => []),
  ])),
  render("foreign-team-code-is-ignored", live("ORDER", [
    player("NEUTRAL", 0, [item(3031, 4)], { kills: 99 }),
    ...squad("ORDER", () => [item(1001)], () => ({ kills: 1 })),
    ...squad("CHAOS", () => [item(1001)]),
  ])),
  ...["CLASSIC", "ARAM", "KIWI"].map((mode) =>
    render(`mode-${mode}-draws`, { ...standard(), gameMode: mode })),
  ...[["UNKNOWN", "UNKNOWN"], ["TFT", "TFT"], ["lowercase", "classic"], ["empty", ""], ["null", null]].map(
    ([label, mode]) => render(`mode-${label}-hides`, { ...standard(), gameMode: mode })),
  render("mode-missing-hides", (() => {
    const { gameMode, ...rest } = standard();
    return rest;
  })()),
];

export default { module: "overlay_item_diff_view", scripts: [], cases };
