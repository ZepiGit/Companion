// Golden cases for the `overlay_skills` module of companion-core: the skill
// order panel (`#skills`) of ui/overlay.js, with the readers it uses in
// ui/shared.js (`getSkillOrder`, `normalizeContext`, `champId`) and ui/i18n.js.
//
// The panel is DOM work, so the real source runs against a small fake DOM: the
// bridge slices `renderSkills` out of ui/overlay.js and evaluates it in a
// private context that also holds the real shared.js and i18n.js. The recorded
// value is what the function leaves in the fake `#skills` box. Nothing in the
// bridge computes a result of its own.
//
// Case shape follows cases/build.mjs: every case calls one host bridge
// attached to the shared FixedDate class, fn "Date.__skillsOracle", args
// [spec]. `spec`:
//
//   store      key -> raw string, as AppStorage keeps it
//   champs     { championId: { slug, name } } for LolData.champs (default: unset)
//   steps      the ticks handed to renderSkills() one after the other:
//              { live, store? } where `store` changes keys before that tick
//              (null removes one); the last tick is recorded

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");

const SHARED = read("shared.js");
const I18N_SOURCE = read("i18n.js");
const OVERLAY = read("overlay.js");

function between(source, from, to, label) {
  const start = source.indexOf(from);
  const end = source.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`oracle: ${label} moved in its source file`);
  return source.slice(start, end);
}

// SK_CAP, the signature cache and renderSkills.
const RENDER_SOURCE = between(
  OVERLAY,
  "const SK_CAP =",
  "// Item value comparison",
  "the skill order render",
);

// Just enough DOM for the panel code: elements with a class name, children
// (strings included, `append` takes text), text and the hidden flag.
function makeElement(tag) {
  return {
    tagName: tag,
    className: "",
    hidden: false,
    textContent: "",
    children: [],
    set innerHTML(value) {
      if (value !== "") throw new Error("oracle DOM: innerHTML only clears");
      this.children.length = 0;
    },
    append(...nodes) {
      this.children.push(...nodes);
    },
    appendChild(node) {
      this.children.push(node);
      return node;
    },
  };
}

// A fresh context per case: real shared.js and i18n.js, the champion table
// installed, the store seeded.
function contextFor(spec) {
  const store = { ...(spec.store ?? {}) };
  const box = makeElement("div");
  box.hidden = true;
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
    document: {
      createElement: makeElement,
      getElementById: (id) => {
        if (id !== "skills") throw new Error(`oracle DOM: unexpected id ${id}`);
        return box;
      },
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(SHARED, sandbox, { filename: "ui/shared.js" });
  vm.runInContext(I18N_SOURCE, sandbox, { filename: "ui/i18n.js" });
  sandbox.__champs = spec.champs ? structuredClone(spec.champs) : null;
  vm.runInContext("LolData.champs = __champs;", sandbox);
  vm.runInContext(
    `let moving = false;
     const overlaysAllowed = () => true;
     ${RENDER_SOURCE}`,
    sandbox,
    { filename: "ui/overlay.js" },
  );
  return { sandbox, store, box };
}

// What the fake box holds, in the terms the Rust model uses.
function project(box) {
  if (box.hidden || box.children.length === 0) {
    return { hidden: true, title: null, keys: [], line: null, bold: null };
  }
  const [title, keys, next] = box.children;
  const tokens = (node) => node.className.split(/\s+/);
  const bold = next.children.find((child) => typeof child !== "string") ?? null;
  return {
    hidden: false,
    title: title.textContent,
    keys: keys.children.map((cell) => ({
      key: cell.textContent,
      next: tokens(cell).includes("next"),
      max: tokens(cell).includes("max"),
    })),
    line: next.children.length === 0
      ? next.textContent
      : next.children.map((child) => (typeof child === "string" ? child : child.textContent)).join(""),
    bold: bold ? bold.textContent : null,
  };
}

FixedDate.__skillsOracle = (spec) => {
  const { sandbox, store, box } = contextFor(spec);
  for (const step of spec.steps) {
    for (const [key, value] of Object.entries(step.store ?? {})) {
      if (value === null) delete store[key];
      else store[key] = value;
    }
    sandbox.__live = structuredClone(step.live);
    vm.runInContext("renderSkills(__live)", sandbox);
  }
  return project(box);
};

const json = JSON.stringify;
const call = (id, spec) => ({ id, fn: "Date.__skillsOracle", args: [spec] });

// The order the main window saves (ui/main.js:1475): `fullSkillOrder` output,
// 18 entries, R at 6, 11 and 16.
const ORDER = ["Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W"];
// `LolData.normalizeContext` of a Summoner's Rift game, as saved next to the order.
const RIFT = {
  championId: 103, mode: "RIFT", queueId: 420, gameMode: "CLASSIC", modeVariant: null, mapId: 11,
  role: null, region: null, tier: null, sourcePatch: null, assetVersion: null,
  runesApplicable: true, augmentsApplicable: false,
};
const CHAMPS = {
  103: { slug: "Ahri", name: "Ahri" },
  145: { slug: "Kaisa", name: "Kai'Sa" },
  62: { slug: "MonkeyKing", name: "Wukong" },
  20: { slug: "Nunu", name: "Nunu & Willump" },
  222: { slug: "Jinx", name: "Jinx" },
};
const entry = (over = {}) => ({ order: ORDER, priority: ["Q", "E", "W"], context: RIFT, ...over });
const orderStore = (over = {}, id = 103) => ({ skillOrder_v1: json({ [id]: entry(over) }) });
const abilities = (Q = 0, W = 0, E = 0, R = 0) => ({ Q, W, E, R, level: Q + W + E + R });
const LIVE = {
  inGame: true, mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11,
  championId: 103, champion: "Ahri", gold: 900, items: [], gameTime: 360,
  abilities: abilities(1, 1, 1, 0),
};
const live = (extra = {}) => ({ ...LIVE, ...extra });
const tick = (id, payload, extra = {}) =>
  call(id, { store: orderStore(), champs: CHAMPS, steps: [{ live: payload }], ...extra });
const withStore = (extra, base = orderStore()) => ({ ...base, ...extra });

const cases = [
  // Which skill is next: the sum of the spent points indexes the order.
  tick("level-one-takes-q", live({ abilities: abilities() })),
  tick("after-q-comes-w", live({ abilities: abilities(1) })),
  tick("preview-ingame-early", live({ abilities: { Q: 2, W: 2, E: 1, R: 1, level: 6 } })),
  tick("next-is-r-at-six", live({ abilities: abilities(3, 1, 1, 0) })),
  tick("next-is-e", live({ abilities: abilities(1, 1, 0, 0) })),
  tick("q-maxed-mid-game", live({ abilities: abilities(5, 1, 1, 0) })),
  tick("w-and-e-maxed", live({ abilities: abilities(1, 5, 5, 1) })),
  tick("r-maxed-at-three", live({ abilities: abilities(3, 3, 3, 3) })),
  tick("every-skill-maxed", live({ abilities: { Q: 5, W: 5, E: 5, R: 3, level: 40 } })),
  tick("all-points-spent-below-the-caps", live({ abilities: abilities(6, 6, 3, 3) })),
  tick("one-point-left", live({ abilities: abilities(5, 5, 5, 2) })),
  tick("short-order-is-maxed-at-its-length", live({ abilities: abilities(4, 4, 4, 4) }), {
    store: orderStore({ order: ORDER.slice(0, 16) }),
  }),
  tick("more-points-than-the-order", live({ abilities: abilities(5, 5, 5, 3) }), {
    store: orderStore({ order: ORDER.slice(0, 10) }),
  }),
  tick("abilities-null-fields-count-as-zero", live({ abilities: { Q: null, W: undefined, E: 0, R: 0 } })),
  tick("abilities-empty-object", live({ abilities: {} })),
  tick("abilities-empty-array", live({ abilities: [] })),
  tick("fractional-points-have-no-next-skill", live({ abilities: abilities(0.5) })),
  tick("negative-points-have-no-next-skill", live({ abilities: abilities(-1) })),

  // Hidden: nothing is guessed.
  tick("not-in-game", live({ inGame: false })),
  tick("in-game-missing", { ...live(), inGame: undefined }),
  tick("in-game-truthy-number", live({ inGame: 1 })),
  tick("in-game-string-true-is-truthy", live({ inGame: "true" })),
  tick("no-abilities", { ...live(), abilities: undefined }),
  tick("abilities-null", live({ abilities: null })),
  tick("abilities-zero-is-falsy", live({ abilities: 0 })),
  tick("no-saved-order", live(), { store: {} }),
  tick("order-of-another-champion", live(), { store: orderStore({}, 222) }),
  tick("empty-order", live(), { store: orderStore({ order: [] }) }),
  tick("order-is-null", live(), { store: orderStore({ order: null }) }),
  tick("order-is-a-number", live(), { store: orderStore({ order: 18 }) }),
  tick("order-is-an-object", live(), { store: orderStore({ order: { 0: "Q" } }) }),
  tick("entry-is-null", live(), { store: { skillOrder_v1: json({ 103: null }) } }),
  tick("entry-is-a-string", live(), { store: { skillOrder_v1: json({ 103: "QWE" }) } }),
  tick("entry-is-an-array", live(), { store: { skillOrder_v1: json({ 103: ORDER }) } }),
  tick("store-is-corrupt", live(), { store: { skillOrder_v1: "{nope" } }),
  tick("store-is-null", live(), { store: { skillOrder_v1: "null" } }),
  tick("store-is-an-array", live(), { store: { skillOrder_v1: json([null, null]) } }),
  tick("store-is-a-number", live(), { store: { skillOrder_v1: "5" } }),
  tick("unknown-champion", live({ champion: "Teemo" })),
  tick("champion-missing", { ...live(), champion: undefined }),
  tick("champion-null", live({ champion: null })),
  tick("no-champion-table", live(), { champs: null }),

  // The context of the saved order has to be the one of the running game.
  tick("other-mode-saved", live(), { store: orderStore({ context: { ...RIFT, mode: "ARAM" } }) }),
  tick("aram-game-with-aram-order", live({ gameMode: "ARAM", queueId: 450, mapId: 12, abilities: abilities() }), {
    store: orderStore({ context: { ...RIFT, mode: "ARAM", queueId: 450, gameMode: "ARAM", mapId: 12 } }),
  }),
  tick("aram-game-with-rift-order", live({ gameMode: "ARAM", queueId: 450, mapId: 12 })),
  tick("mode-variant-matches", live({ modeVariant: "project_jade" }), {
    store: orderStore({ context: { ...RIFT, modeVariant: "project_jade" } }),
  }),
  tick("mode-variant-live-only", live({ modeVariant: "project_jade" })),
  tick("mode-variant-saved-only", live(), { store: orderStore({ context: { ...RIFT, modeVariant: "project_jade" } }) }),
  tick("mode-variant-other", live({ modeVariant: "other" }), {
    store: orderStore({ context: { ...RIFT, modeVariant: "project_jade" } }),
  }),
  tick("saved-variant-key-absent", live(), {
    store: orderStore({ context: { mode: "RIFT", queueId: 420 } }),
  }),
  tick("saved-context-missing", live(), { store: { skillOrder_v1: json({ 103: { order: ORDER } }) } }),
  tick("saved-context-null", live(), { store: orderStore({ context: null }) }),
  tick("saved-context-is-a-string", live(), { store: orderStore({ context: "RIFT" }) }),
  tick("saved-mode-lowercase", live(), { store: orderStore({ context: { ...RIFT, mode: "rift" } }) }),
  tick("live-mode-from-queue-not-from-the-mode-field", live({ mode: "ARAM" })),
  tick("unknown-queue-never-matches-a-rift-order", live({ queueId: 99999, gameMode: "UNKNOWN", mapId: null })),
  tick("saved-unknown-mode-matches-an-unknown-game", live({ queueId: 99999, gameMode: "UNKNOWN", mapId: null }), {
    store: orderStore({ context: { ...RIFT, mode: "UNKNOWN", queueId: 99999 } }),
  }),

  // A gap in the order is not guessed. The saved order has an empty entry
  // where a provider and the priority list ran out (`fullSkillOrder`). The
  // JS lets an empty string and any run of letters through its `includes`
  // check, so it draws "Next: " with nothing behind it.
  tick("gap-hides-the-panel", live({ abilities: abilities(1, 1, 0, 0) }), {
    store: orderStore({ order: [...ORDER.slice(0, 2), "", ...ORDER.slice(3)] }),
  }),
  tick("gap-only-matters-when-it-is-next", live({ abilities: abilities(1, 0, 0, 0) }), {
    store: orderStore({ order: [...ORDER.slice(0, 2), "", ...ORDER.slice(3)] }),
  }),
  tick("gap-trailing-empties-after-the-last-point", live({ abilities: abilities(5, 5, 5, 3) }), {
    store: orderStore({ order: [...ORDER.slice(0, 15), "", "", ""] }),
  }),
  tick("entry-with-two-letters", live({ abilities: abilities(1, 0, 0, 0) }), {
    store: orderStore({ order: ["Q", "QW", ...ORDER.slice(2)] }),
  }),
  tick("entry-with-an-unknown-letter", live({ abilities: abilities(1, 0, 0, 0) }), {
    store: orderStore({ order: ["Q", "X", ...ORDER.slice(2)] }),
  }),
  tick("entry-in-lower-case", live({ abilities: abilities(1, 0, 0, 0) }), {
    store: orderStore({ order: ["Q", "w", ...ORDER.slice(2)] }),
  }),
  tick("entry-is-null-in-the-order", live({ abilities: abilities(1, 0, 0, 0) }), {
    store: orderStore({ order: ["Q", null, ...ORDER.slice(2)] }),
  }),
  tick("entry-is-a-number-in-the-order", live({ abilities: abilities(1, 0, 0, 0) }), {
    store: orderStore({ order: ["Q", 5, ...ORDER.slice(2)] }),
  }),
  tick("order-as-a-string", live({ abilities: abilities(1, 1, 1, 0) }), {
    store: orderStore({ order: ORDER.join("") }),
  }),
  tick("order-as-a-string-maxed", live({ abilities: abilities(5, 5, 5, 3) }), {
    store: orderStore({ order: ORDER.join("") }),
  }),

  // The champion is found by its name or its slug, the way champId does.
  tick("champion-by-name-with-apostrophe", live({ champion: "Kai'Sa", championId: 145 }), {
    store: orderStore({ context: { ...RIFT, championId: 145 } }, 145),
  }),
  tick("champion-by-slug", live({ champion: "Kaisa", championId: 145 }), { store: orderStore({}, 145) }),
  tick("champion-ignores-case-and-dots", live({ champion: "K.A.I'SA", championId: 145 }), { store: orderStore({}, 145) }),
  tick("champion-wukong-by-name", live({ champion: "Wukong" }), { store: orderStore({}, 62) }),
  tick("champion-wukong-by-slug", live({ champion: "MonkeyKing" }), { store: orderStore({}, 62) }),
  tick("champion-with-spaces-and-ampersand", live({ champion: "Nunu & Willump" }), { store: orderStore({}, 20) }),
  tick("champion-slug-of-a-two-name-champion", live({ champion: "Nunu" }), { store: orderStore({}, 20) }),
  tick("champion-with-hyphen-and-space", live({ champion: " Ka i-Sa " }), { store: orderStore({}, 145) }),
  tick("champion-numeric-id-is-no-name", live({ champion: 103 })),
  tick("later-champion-wins-a-shared-name", live({ champion: "Echo" }), {
    champs: { 5: { slug: "Echo", name: "Echo" }, 9: { slug: "Other", name: "E.cho" }, 103: CHAMPS[103] },
    store: orderStore({}, 9),
  }),
  tick("earlier-champion-loses-a-shared-name", live({ champion: "Echo" }), {
    champs: { 5: { slug: "Echo", name: "Echo" }, 9: { slug: "Other", name: "E.cho" }, 103: CHAMPS[103] },
    store: orderStore({}, 5),
  }),
  tick("slug-of-a-later-id-wins-over-the-name-of-an-earlier-one", live({ champion: "Zed" }), {
    champs: { 7: { slug: "Other", name: "Zed" }, 12: { slug: "Zed", name: "Shadow" }, 103: CHAMPS[103] },
    store: orderStore({}, 12),
  }),
  tick("name-and-slug-of-one-id-share-a-key", live({ champion: "Zed" }), {
    champs: { 12: { slug: "Zed", name: "Zed" }, 103: CHAMPS[103] },
    store: orderStore({}, 12),
  }),

  // Language of the texts: only a stored uiLang_v1 code counts.
  ...["en", "de", "es", "ko", "fr"].flatMap((lang) => [
    tick(`language-${lang}-next`, live(), { store: withStore({ uiLang_v1: lang }) }),
    tick(`language-${lang}-maxed`, live({ abilities: abilities(5, 5, 5, 3) }), { store: withStore({ uiLang_v1: lang }) }),
  ]),
  tick("language-missing-is-english", live()),
  tick("language-invalid-is-english", live(), { store: withStore({ uiLang_v1: "xx" }) }),
  tick("language-regional-code-is-english", live(), { store: withStore({ uiLang_v1: "de_DE" }) }),
  tick("language-uppercase-is-english", live(), { store: withStore({ uiLang_v1: "DE" }) }),
  tick("language-empty-is-english", live(), { store: withStore({ uiLang_v1: "" }) }),

  // Ticks in a row. A changed order or a level-up redraws; the language is
  // not part of the cache key, so the JS keeps the text it drew first.
  call("order-changes-between-ticks", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [
      { live: live() },
      { live: live(), store: orderStore({ order: ["W", "Q", ...ORDER.slice(2)] }) },
    ],
  }),
  call("level-up-between-ticks", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live({ abilities: abilities(1, 1, 1, 0) }) }, { live: live({ abilities: abilities(2, 1, 1, 0) }) }],
  }),
  call("gold-tick-leaves-the-panel-alone", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live({ gold: 100 }) }, { live: live({ gold: 4000 }) }],
  }),
  call("hidden-then-shown-again", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live() }, { live: live({ inGame: false }) }, { live: live() }],
  }),
  call("shown-then-hidden", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live() }, { live: live({ inGame: false }) }],
  }),
  call("saved-order-removed-between-ticks", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live() }, { live: live(), store: { skillOrder_v1: null } }],
  }),
  call("stale-language-after-the-switch", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live() }, { live: live(), store: { uiLang_v1: "de" } }],
  }),
  call("language-switch-with-a-level-up-redraws", {
    store: orderStore(),
    champs: CHAMPS,
    steps: [{ live: live() }, { live: live({ abilities: abilities(2, 1, 1, 0) }), store: { uiLang_v1: "de" } }],
  }),
];

export default { module: "overlay_skills", scripts: [], cases };
