// Golden cases for the `overlay_wards_panel` module of companion-core: what
// the control ward panel (`#wards`) shows for a sequence of `live` ticks.
//
// The panel is DOM work, so the real source runs against a small fake DOM:
// the real ward-counter.js (update and render), the real dom.js (el, imgEl),
// the real shared.js and i18n.js, and `renderWards` sliced out of
// ui/overlay.js. A case plays the ticks the way the `live` listener of
// ui/overlay.js handles them (update the state, then render) and records what
// the fake `#wards` holds after the last one. Nothing in the bridge computes a
// result of its own.
//
// One case is { id, fn: "Date.__wardPanelOracle", args: [spec] }. `spec`:
//
//   store      key -> raw string, as AppStorage keeps it (wards_v1 defaults on)
//   lives      the `live` payloads, in event order; the last one is rendered
//   catalog    "full" (default): the preview item table, the champion table of
//              `champs` and the patch; "no-version": the same tables without a
//              patch; "meta-only": the champion table without the item table
//              (the item load failed, the champion load did not); "none":
//              nothing loaded
//   champs     { championId: slug } for LolData.champs (default: unset)
//   versions   { version, itemVersion, metaVersion } of LolData, each one
//              replacing the patch of the catalog kind (null = unset); the
//              three are one value apart from it by default
//   itemEdits  edits on LolData.items after normalization, { path, set } |
//              { path, delete: true } | { path, copy: "<sibling key>" } on
//              dotted paths
//
// The item table is the preview catalog the Playwright overlay specs use
// (ui/tests/fixtures/items-preview-16.18.1.json), normalized by the real
// normalizeItemData.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");
const V = "16.18.1";
const FIXTURE = JSON.parse(read("tests/fixtures/items-preview-16.18.1.json"));

const SHARED = read("shared.js");
const I18N_SOURCE = read("i18n.js");
const DOM = read("dom.js");
const WARD_COUNTER = read("ward-counter.js");
const OVERLAY = read("overlay.js");

function between(source, from, to, label) {
  const start = source.indexOf(from);
  const end = source.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`oracle: ${label} moved in its source file`);
  return source.slice(start, end);
}

// The ward state and `renderWards`, up to the next function of overlay.js.
const RENDER_WARDS_SOURCE = between(
  OVERLAY,
  "let wardState = null;\nfunction renderWards(p) {",
  "// Re-evaluate all four panels",
  "renderWards",
);

// Just enough DOM for the ward counter and dom.js: elements with attributes, a
// class list, children, text and the properties dom.js sets on images.
function makeElement(tag) {
  const attributes = new Map();
  const element = {
    tagName: tag,
    className: "",
    hidden: false,
    textContent: "",
    title: "",
    alt: "",
    children: [],
    append(...nodes) {
      this.children.push(...nodes);
    },
    replaceChildren() {
      this.children.length = 0;
    },
    setAttribute(name, value) {
      attributes.set(name, String(value));
    },
    getAttribute(name) {
      return attributes.has(name) ? attributes.get(name) : null;
    },
    hasAttribute(name) {
      return attributes.has(name);
    },
    removeAttribute(name) {
      attributes.delete(name);
    },
    classList: {
      tokens() {
        return element.className.split(/\s+/).filter(Boolean);
      },
      contains(name) {
        return this.tokens().includes(name);
      },
      add(name) {
        if (!this.contains(name)) element.className = [...this.tokens(), name].join(" ");
      },
      remove(name) {
        element.className = this.tokens().filter((token) => token !== name).join(" ");
      },
    },
  };
  return element;
}

function applyEdits(root, edits) {
  for (const edit of edits ?? []) {
    const keys = edit.path.split(".");
    const last = keys.pop();
    let node = root;
    for (const key of keys) node = node[key];
    if ("set" in edit) node[last] = structuredClone(edit.set);
    else if ("copy" in edit) node[last] = structuredClone(node[edit.copy]);
    else if (edit.delete) delete node[last];
    else throw new Error(`unknown edit ${JSON.stringify(edit)}`);
  }
}

// A fresh context per case: the real scripts, the catalog installed as the
// spec says, the store seeded.
function contextFor(spec) {
  const store = { wards_v1: "1", ...(spec.store ?? {}) };
  const host = makeElement("div");
  host.hidden = true;
  const sandbox = {
    AppStorage: {
      getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
      setItem: (key, value) => {
        store[key] = String(value);
      },
      removeItem: (key) => {
        delete store[key];
      },
    },
    navigator: { language: "en_US" },
    fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
    setTimeout: () => 0,
    clearTimeout: () => {},
    console,
    Date: FixedDate,
    window: {},
    document: { createElement: makeElement, getElementById: () => host },
    URL,
  };
  vm.createContext(sandbox);
  vm.runInContext(SHARED, sandbox, { filename: "ui/shared.js" });
  vm.runInContext(I18N_SOURCE, sandbox, { filename: "ui/i18n.js" });
  vm.runInContext(DOM, sandbox, { filename: "ui/dom.js" });
  vm.runInContext(WARD_COUNTER, sandbox, { filename: "ui/ward-counter.js" });
  const catalog = spec.catalog ?? "full";
  if (catalog !== "none") {
    sandbox.__fixture = structuredClone(FIXTURE);
    sandbox.__champs = spec.champs
      ? Object.fromEntries(Object.entries(spec.champs).map(([id, slug]) => [id, { slug, name: slug }]))
      : null;
    const patch = catalog === "no-version" ? null : V;
    sandbox.__versions = { version: patch, itemVersion: patch, metaVersion: patch, ...(spec.versions ?? {}) };
    // `loadMeta` installs the champions and their patch whether or not the
    // items arrived; `load` installs the item table and its patch.
    sandbox.__withItems = catalog !== "meta-only";
    vm.runInContext(
      `{
        if (__withItems) {
          const next = LolData.normalizeItemData(__fixture.dataDragon, __fixture.evidence, "${V}", "en_US");
          LolData.items = next.items;
          LolData.nameIndex = next.nameIndex;
        }
        LolData.version = __versions.version;
        LolData.itemVersion = __versions.itemVersion;
        LolData.metaVersion = __versions.metaVersion;
        LolData.champs = __champs;
      }`,
      sandbox,
    );
    if (sandbox.__withItems) {
      sandbox.__edits = spec.itemEdits ?? [];
      sandbox.__applyEdits = applyEdits;
      vm.runInContext("__applyEdits(LolData.items, __edits)", sandbox);
    }
  }
  return { sandbox, host };
}

// The text a browser reports for `textContent`.
function textOf(node) {
  return node.children.length ? node.children.map(textOf).join("") : node.textContent;
}

// What the fake `#wards` shows, in the terms the Rust model uses.
function project(host) {
  if (host.hidden) return { hidden: true };
  const [root] = host.children;
  const [title, hint, list] = root.children;
  return {
    hidden: false,
    title: textOf(title),
    hint: textOf(hint),
    limitations: hint.title,
    ariaDescription: hint.getAttribute("aria-description"),
    rows: list.children.map((row) => {
      const [portrait, cell] = row.children;
      const icon = cell.children.find((child) => child.tagName === "img");
      const badge = cell.children.find((child) => child.className === "ward-counter__count");
      return {
        key: row.getAttribute("data-player-key"),
        portrait: portrait.tagName === "img" ? portrait.src : null,
        cell: cell.classList.contains("is-untrackable")
          ? "untrackable"
          : cell.classList.contains("is-unknown")
            ? "unknown"
            : "used",
        text: textOf(cell),
        icon: icon ? icon.src : null,
        count: badge ? textOf(badge) : null,
        label: cell.getAttribute("aria-label"),
        title: cell.title,
      };
    }),
  };
}

FixedDate.__wardPanelOracle = (spec) => {
  const { sandbox, host } = contextFor(spec);
  vm.runInContext(
    `let moving = false;
     const overlaysAllowed = () => true;
     function applyPanelPositions() {}
     let lastLive = null;
     ${RENDER_WARDS_SOURCE}
     // The \`live\` listener of ui/overlay.js: observe, then render.
     function onLive(payload) {
       lastLive = payload;
       wardState = window.WardCounter.update(wardState, lastLive);
       renderWards(lastLive);
     }`,
    sandbox,
    { filename: "ui/overlay.js" },
  );
  for (const live of spec.lives) {
    // Every tick takes a JSON round trip first, as the event payload does.
    sandbox.__live = live === undefined ? undefined : JSON.parse(JSON.stringify(live));
    vm.runInContext("onLive(__live)", sandbox);
  }
  return project(host);
};

const item = (id, count = 1, slot = 0) => ({ id, count, slot });
const ward = (count, slot = 0) => item(2055, count, slot);
const row = (key, items, extra = {}) => ({
  key, team: "ORDER", champion: `Champ ${key}`, championKey: "Ahri", items, ...extra,
});
const live = (players, extra = {}) => ({ inGame: true, sessionKey: "S1", team: "ORDER", players, ...extra });
const CHAMPS = { 1: "Annie", 103: "Ahri", 266: "Aatrox" };
const panel = (id, lives, extra = {}) => ({
  id,
  fn: "Date.__wardPanelOracle",
  args: [{ champs: CHAMPS, lives, ...extra }],
});
// One player "a" with a control ward count per tick; null count = items:null.
const feed = (count, extra = {}) => live([row("a", count === null ? null : [ward(count)], extra)]);
const team = () => [
  row("Blue#EUW", [ward(2)], { champion: "Ahri", championKey: "Ahri" }),
  row("Zed#EUW", [item(3865, 1, 0), ward(1, 1)], { champion: "Bard", championKey: "Bard" }),
  row("Cat#EUW", null, { champion: "Annie", championKey: "Annie" }),
  row("Jay#EUW", [ward(3)], { champion: "Aatrox", championKey: "Aatrox" }),
];
const teamAfter = () => [
  row("Blue#EUW", [ward(0)], { champion: "Ahri", championKey: "Ahri" }),
  row("Zed#EUW", [item(3865, 1, 0)], { champion: "Bard", championKey: "Bard" }),
  row("Cat#EUW", null, { champion: "Annie", championKey: "Annie" }),
  row("Jay#EUW", [ward(1)], { champion: "Aatrox", championKey: "Aatrox" }),
];

export default {
  module: "overlay_wards_panel",
  scripts: [],
  cases: [
    // Nothing to show: no tick, no game, no roster.
    panel("hidden-without-a-tick", []),
    panel("hidden-null-tick", [null]),
    panel("hidden-undefined-tick", [undefined]),
    panel("hidden-outside-a-game", [feed(2), { inGame: false }]),
    panel("hidden-not-in-game-before-any-roster", [{ inGame: false }]),
    panel("hidden-empty-roster", [live([])]),
    panel("hidden-roster-of-the-other-team-only", [live([row("e", [ward(1)], { team: "CHAOS" })])]),
    panel("hidden-in-game-string", [live([row("a", [ward(1)])], { inGame: "true" })]),
    panel("shown-again-after-the-game-returns", [feed(2), { inGame: false }, feed(1)]),

    // The field of one player.
    panel("baseline-is-an-empty-field", [feed(2)]),
    panel("one-used", [feed(2), feed(1)]),
    panel("three-used-of-seven", [feed(7), feed(4)]),
    panel("purchase-adds-nothing", [feed(1), feed(2)]),
    panel("sale-and-use-count-alike", [feed(2), feed(0), feed(3)]),
    panel("empty-inventory-is-a-count-of-zero", [feed(2), live([row("a", [])])]),
    panel("large-count", [feed(1200), feed(0)]),
    panel("unknown-inventory-keeps-nothing-visible", [feed(3), feed(1), feed(null)]),
    panel("unknown-on-first-sight", [feed(null)]),
    panel("unknown-then-known-again", [feed(3), feed(null), feed(1)]),
    panel("support-item-is-a-dash", [live([row("a", [item(3865), ward(2, 1)])])]),
    panel("support-dash-hides-the-count", [
      live([row("a", [ward(3), item(3865, 1, 1)])]),
      live([row("a", [ward(1), item(3865, 1, 1)])]),
    ]),
    panel("support-item-sold-stays-a-dash", [
      live([row("a", [item(3866, 1, 0), ward(2, 1)])]),
      live([row("a", [ward(2, 1)])]),
    ]),
    panel("support-item-bought-late", [feed(2), feed(1), live([row("a", [ward(1), item(3877, 1, 1)])])]),
    panel("support-beats-unknown", [live([row("a", [item(3869)])]), feed(null)]),
    panel("neighbour-of-a-support-id-is-counted", [live([row("a", [item(3868), ward(2, 1)])]), live([row("a", [item(3868)])])]),

    // A broken inventory is an unknown one.
    panel("broken-inventory-is-unknown", [feed(3), live([row("a", [ward(0), item(1055, 1, 0)])])]),

    // The team and its order.
    panel("team-in-roster-order", [live(team()), live(teamAfter())]),
    panel("chaos-is-the-own-team", [
      live([row("c1", [ward(2)], { team: "CHAOS" }), row("o1", [ward(5)])], { team: "CHAOS" }),
      live([row("c1", [ward(1)], { team: "CHAOS" }), row("o1", [ward(0)])], { team: "CHAOS" }),
    ]),
    panel("reordered-roster-keeps-the-counters", [
      live([row("a", [ward(2)]), row("b", [ward(2)]), row("c", [ward(2)])]),
      live([row("c", [ward(2)]), row("a", [ward(1)]), row("b", [ward(2)])]),
    ]),
    panel("a-missing-player-is-not-listed", [
      live([row("a", [ward(3)]), row("b", [ward(1)])]),
      live([row("b", [ward(1)])]),
    ]),
    panel("a-returning-player-continues-at-the-last-count", [
      live([row("a", [ward(3)]), row("b", [ward(1)])]),
      live([row("b", [ward(1)])]),
      live([row("b", [ward(1)]), row("a", [ward(1)])]),
    ]),
    panel("same-champion-two-keys", [
      live([row("Blue#EUW", [ward(3)]), row("Red#EUW", [ward(3)])]),
      live([row("Blue#EUW", [ward(1)]), row("Red#EUW", [ward(3)])]),
    ]),
    panel("broken-roster-keeps-the-last-screen", [
      live([row("a", [ward(3)]), row("b", [ward(3)])]),
      live([row("a", [ward(0)]), row("b", [ward(0)]), row("a", [ward(0)])]),
    ]),
    panel("proto-key", [
      live([row("__proto__", [ward(2)]), row("constructor", [ward(2)])]),
      live([row("__proto__", [ward(1)]), row("constructor", [ward(2)])]),
    ]),

    // A new game starts empty.
    panel("new-session-starts-empty", [
      live([row("a", [ward(3), item(3865, 1, 1)]), row("b", [ward(2)])]),
      live([row("a", [ward(1), item(3865, 1, 1)]), row("b", [ward(1)])]),
      live([row("a", [ward(5)])], { sessionKey: "S2" }),
    ]),
    panel("new-session-with-a-broken-roster-is-hidden", [
      live([row("a", [ward(3)])]),
      live([row("a", [ward(1)])]),
      live([row("a", [ward(9)]), row("a", [ward(9)])], { sessionKey: "S2" }),
    ]),
    panel("team-change-in-one-session-is-ignored", [
      live([row("a", [ward(2)])]),
      live([row("x", [ward(9)], { team: "CHAOS" })], { team: "CHAOS" }),
    ]),
    panel("team-change-with-a-new-session", [
      live([row("a", [ward(2)])]),
      live([row("x", [ward(9)], { team: "CHAOS" })], { team: "CHAOS", sessionKey: "S2" }),
    ]),
    panel("the-same-session-key-again-keeps-the-counters", [
      live([row("a", [ward(3)])]),
      { inGame: false },
      live([row("a", [ward(1)])]),
    ]),

    // Portraits come from an exact slug in the champion table.
    panel("portrait-exact-slug", [feed(1, { champion: "Aatrox", championKey: "Aatrox" })]),
    panel("portrait-slug-in-another-case", [feed(1, { championKey: "aatrox" })]),
    panel("portrait-without-a-slug", [feed(1, { championKey: null })]),
    panel("portrait-empty-slug", [feed(1, { championKey: "" })]),
    panel("portrait-slug-not-in-the-table", [feed(1, { championKey: "Unknown" })]),
    panel("portrait-name-is-not-a-slug", [feed(1, { champion: "Aatrox", championKey: undefined })]),
    panel("portrait-number-slug", [feed(1, { championKey: 7 })]),
    panel("portrait-without-a-champion-table", [feed(1)], { champs: undefined }),
    panel("portrait-follows-the-roster-slug", [
      feed(2, { championKey: "Ahri" }),
      feed(1, { championKey: "Annie" }),
    ]),

    // The catalog behind the images.
    panel("nothing-loaded", [feed(2), feed(1)], { catalog: "none" }),
    panel("no-patch-no-images", [feed(2), feed(1)], { catalog: "no-version" }),
    panel("control-ward-in-the-table-keeps-its-patch", [feed(2), feed(1)], {
      itemEdits: [
        { path: "2055", copy: "3089" },
        { path: "2055.assetVersion", set: "16.17.1" },
      ],
    }),
    panel("control-ward-without-a-patch-takes-the-table-patch", [feed(2), feed(1)], {
      itemEdits: [
        { path: "2055", copy: "3089" },
        { path: "2055.assetVersion", set: "" },
      ],
    }),

    // Item patch, latest patch and champion patch are three values: portraits
    // are named after `metaVersion || version`, the control ward after
    // `items[2055].assetVersion || itemVersion || version`.
    panel("patches-differ-portrait-takes-the-meta-patch", [feed(2), feed(1)], {
      versions: { version: "16.18.1", itemVersion: "16.17.1", metaVersion: "16.16.1" },
    }),
    panel("patches-differ-portrait-without-a-meta-patch-takes-the-latest", [feed(2), feed(1)], {
      versions: { version: "16.18.1", itemVersion: "16.17.1", metaVersion: null },
    }),
    panel("patches-differ-no-latest-patch-no-portrait-but-an-item-icon", [feed(2), feed(1)], {
      versions: { version: null, itemVersion: "16.17.1", metaVersion: null },
    }),
    panel("patches-differ-meta-patch-alone-is-enough-for-portraits", [feed(2), feed(1)], {
      versions: { version: null, itemVersion: null, metaVersion: "16.16.1" },
    }),
    panel("patches-differ-control-ward-row-keeps-its-own-patch", [feed(2), feed(1)], {
      versions: { version: "16.18.1", itemVersion: "16.17.1", metaVersion: "16.16.1" },
      itemEdits: [
        { path: "2055", copy: "3089" },
        { path: "2055.assetVersion", set: "16.15.1" },
      ],
    }),

    // The champion table and the item table load apart: a failed item load
    // takes neither the portraits nor, while a patch is known, the icon.
    panel("items-failed-portraits-and-icon-stay", [feed(2), feed(1)], {
      catalog: "meta-only",
      versions: { version: "16.18.1", itemVersion: null, metaVersion: "16.16.1" },
    }),
    panel("items-failed-icon-takes-the-item-patch-when-told", [feed(2), feed(1)], {
      catalog: "meta-only",
      versions: { version: "16.18.1", itemVersion: "16.17.1", metaVersion: "16.16.1" },
    }),
    panel("items-failed-no-patch-but-the-meta-patch-no-icon", [feed(2), feed(1)], {
      catalog: "meta-only",
      versions: { version: null, itemVersion: null, metaVersion: "16.16.1" },
    }),
    panel("items-failed-and-no-champion-table-shows-the-counts-only", [feed(2), feed(1)], {
      catalog: "meta-only",
      champs: undefined,
      versions: { version: "16.18.1", itemVersion: null, metaVersion: null },
    }),

    // Texts and names.
    panel("no-champion-name", [feed(2, { champion: undefined }), feed(1, { champion: undefined })]),
    panel("empty-champion-name", [feed(2, { champion: "" }), feed(1, { champion: "" })]),
    panel("champion-name-of-a-wrong-type-keeps-the-old-one", [
      feed(2, { champion: "Ahri" }),
      feed(1, { champion: 5 }),
    ]),
    panel("markup-in-names-stays-text", [
      live([row('k"><script>', [ward(2)], { champion: '<img src=x onerror="1"><b>Ahri</b>' })]),
      live([row('k"><script>', [ward(1)], { champion: '<img src=x onerror="1"><b>Ahri</b>' })]),
    ]),

    // The language of the texts.
    ...["en", "de", "es", "ko", "fr"].map((lang) =>
      panel(`language-${lang}-field`, [live(team()), live(teamAfter())], { store: { uiLang_v1: lang } }),
    ),
    panel("language-regional-code-is-english", [live(team()), live(teamAfter())], { store: { uiLang_v1: "de_DE" } }),
    panel("language-unknown-code-is-english", [live(team()), live(teamAfter())], { store: { uiLang_v1: "xx" } }),
    panel("language-empty-code-is-english", [live(team()), live(teamAfter())], { store: { uiLang_v1: "" } }),
    panel("language-follows-the-store-not-the-client", [live(team()), live(teamAfter())], {
      store: { uiLang_v1: "ko", locale_v1: "de" },
    }),
  ],
};
