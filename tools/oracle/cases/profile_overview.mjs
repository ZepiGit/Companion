// Golden cases for the `profile_overview` module of companion-core: the
// account bookkeeping, the rank card, the season stripe and the LP sparkline
// of the profile overview (ui/profile-view.js).
//
// The scripts are loaded the same way cases/profile.mjs does it (shared.js,
// then profile-view.js with minimal browser stubs), but into their own
// sandbox so the two case modules stay independent. The DOM helpers of dom.js
// (el, imgEl, svgEl) are replaced by a recording fake: the builders return
// plain node trees, and the projections below turn them into the semantic
// fields the Rust view models reproduce. The i18n stub returns the key, so a
// recorded text such as "254profile.wins" names the key the Rust side passes
// through its own translator.
//
// The storage-backed helpers run against a Map the driver resets per case; a
// case records the raw strings left in the storage, which pins the stored
// JSON byte for byte (key order and omitted undefined fields included). The
// pinned clock (cases/profile.mjs FixedDate) stamps lastSeenAt and
// cachedAt; the season stripe needs the current year, so its cases switch the
// clock through __nowMs.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");

function fakeNode(tag, cls, text) {
  const node = {
    tag,
    className: cls || "",
    textContent: text == null ? "" : String(text),
    attrs: {},
    children: [],
    title: "",
    classList: {
      add(name) {
        node.className = node.className ? `${node.className} ${name}` : name;
      },
    },
    setAttribute(key, value) { node.attrs[key] = String(value); },
    removeAttribute(key) { delete node.attrs[key]; },
    appendChild(child) { node.children.push(child); return child; },
    append(...children) { node.children.push(...children); },
  };
  return node;
}

const documentStub = {
  getElementById: () => null,
  querySelector: () => null,
  querySelectorAll: () => [],
  createElement: () => ({ style: {}, classList: { add() {}, remove() {}, toggle() {} }, setAttribute() {}, appendChild() {}, addEventListener() {} }),
  addEventListener: () => {},
  body: { classList: { add() {}, remove() {}, contains: () => false } },
  createTextNode: (value) => ({ textContent: String(value) }),
};

const sandbox = {
  window: {
    addEventListener: () => {},
    __TAURI__: { event: { listen: async () => () => {} } },
  },
  document: documentStub,
  console: { log() {}, warn() {}, error() {} },
  AppStorage: {
    getItem: (key) => (sandbox.__store.has(key) ? sandbox.__store.get(key) : null),
    setItem: (key, value) => { sandbox.__store.set(key, String(value)); },
    removeItem: (key) => { sandbox.__store.delete(key); },
  },
  setTimeout: () => 0,
  clearTimeout: () => {},
  I18N: { getLang: () => "en", t: (key) => key },
  el: (tag, cls, text) => fakeNode(tag, cls, text),
  imgEl: (url, cls, title) => {
    const node = fakeNode("img", cls);
    node.src = url;
    node.title = title || "";
    return node;
  },
  svgEl: (viewBox, shapes, cls, size) => {
    const node = fakeNode("svg", "");
    node.attrs.viewBox = viewBox;
    if (size) { node.attrs.width = size; node.attrs.height = size; }
    if (cls) node.attrs.class = cls;
    node.attrs["aria-hidden"] = "true";
    node.children = shapes.map((shape) => ({ tag: shape.tag, attrs: { ...shape.attrs } }));
    return node;
  },
  __store: new Map(),
  __nowMs: 1700000000000,
};
// The pinned clock of the oracle (cases/profile.mjs) answers Date.now(); the
// season stripe also reads new Date().getFullYear(), which this class derives
// from the same switchable instant.
class PinnedDate extends Date {
  constructor(...args) {
    super(...(args.length > 0 ? args : [sandbox.__nowMs]));
  }
  static now() { return sandbox.__nowMs; }
}
sandbox.Date = PinnedDate;
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(readFileSync(join(UI_DIR, "shared.js"), "utf8"), sandbox, { filename: "ui/shared.js" });
vm.runInContext(readFileSync(join(UI_DIR, "profile-view.js"), "utf8"), sandbox, { filename: "ui/profile-view.js" });

function call(name, args) {
  sandbox.__name = name;
  sandbox.__args = args;
  return vm.runInContext("globalThis[__name].apply(globalThis, globalThis.__args)", sandbox, { filename: `oracle:${name}` });
}

const plain = (value) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));
const storeObject = () => Object.fromEntries(sandbox.__store);

// Projections of the DOM the JS builds into plain data the Rust side can compare.

function projectRankCard(card) {
  const [main, spark] = card.children;
  const icon = main.children.find((child) => child.tag === "img") ?? null;
  const copy = main.children.find((child) => child.className === "rank-card-copy");
  let sparkOut = null;
  if (spark) {
    const [head, svg] = spark.children;
    const [label, delta] = head.children;
    sparkOut = {
      cls: spark.className,
      label: label.textContent,
      delta: delta ? { cls: delta.className, text: delta.textContent } : null,
      aria: { role: svg.attrs.role ?? null, label: svg.attrs["aria-label"] ?? null, hidden: svg.attrs["aria-hidden"] ?? null },
    };
  }
  return {
    cls: card.className,
    icon: icon ? { src: icon.src, title: icon.title, cls: icon.className } : null,
    copy: copy.children.map((child) => ({
      cls: child.className,
      text: child.textContent,
      kids: child.children.map((kid) => ({ cls: kid.className, text: kid.textContent })),
    })),
    spark: sparkOut,
  };
}

function projectStripe(stripe) {
  if (!stripe) return [];
  return stripe.children[0].children.map((badge) => {
    const img = badge.children.find((child) => child.tag === "img") ?? null;
    return {
      label: badge.attrs["aria-label"],
      title: badge.title,
      role: badge.attrs.role,
      year: badge.children[0].textContent,
      emblem: img ? img.src : null,
      rank: badge.children[badge.children.length - 1].textContent,
    };
  });
}

function projectSparkline(result) {
  if (!result) return null;
  return {
    count: result.count,
    delta: result.delta,
    viewBox: result.svg.attrs.viewBox,
    cls: result.svg.attrs.class,
    preserveAspectRatio: result.svg.attrs.preserveAspectRatio,
    shapes: result.svg.children,
  };
}

// Host-side bridge: args[0] names the recorded function. Storage-backed
// functions record the storage they left behind next to their return value.
FixedDate.__profileOverviewOracle = (name, ...args) => {
  const [first] = args;
  switch (name) {
    case "rankCard":
      return projectRankCard(call("rankCard", args));
    case "seasonRankStripe": {
      sandbox.__nowMs = Date.UTC(first.year, 5, 15);
      try {
        return projectStripe(call("seasonRankStripe", [first.rows]));
      } finally {
        sandbox.__nowMs = 1700000000000;
      }
    }
    case "lpSparklineV2":
      return projectSparkline(call("lpSparklineV2", args));
    case "validPuuid":
    case "profileDisplayName":
      return plain(call(name, args));
    case "storage": {
      // { store, call, args }: seed the storage, run the named helper, return
      // its result and the raw storage left behind.
      sandbox.__store = new Map(Object.entries(first.store));
      const result = call(first.call, expandFiller(first.args));
      return { result: plain(result), store: storeObject() };
    }
    default:
      throw new Error(`profile_overview oracle: unknown function ${name}`);
  }
};

// A case that needs a huge string records "$FILL<n>" instead (the golden file
// stays small); the driver expands it to n characters before the call.
function expandFiller(value) {
  if (typeof value === "string" && value.startsWith("$FILL")) return "x".repeat(Number(value.slice(5)));
  if (Array.isArray(value)) return value.map(expandFiller);
  if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, expandFiller(item)]));
  return value;
}

const c = (id, ...args) => ({ id, fn: "Date.__profileOverviewOracle", args });
const storage = (id, store, fn, ...fnArgs) => c(id, "storage", { store, call: fn, args: fnArgs });

const GOLD_I = { tier: "GOLD", division: "I", lp: 79, wins: 94, losses: 90 };
const lpRows = (values, tier = "PLATINUM") => values.map((lp, index) => ({ tier, division: "IV", lp, capturedAt: 1000 + index }));

const account = (puuid, extra = {}) => ({ puuid, gameName: `Name ${puuid}`, tagLine: "EUW", profileIconId: 29, lastSeenAt: 1000, cachedAt: 900, ...extra });
const recentList = (count) => Array.from({ length: count }, (_, index) => account(`p${index}`));
const cacheKeys = (count) => Object.fromEntries(Array.from({ length: count }, (_, index) => [`profile_cache_v1_p${index}`, `{"puuid":"p${index}"}`]));
const bigProfile = { puuid: "big", gameName: "Big", tagLine: "EUW", filler: "$FILL900001" };

const cases = [
  // validPuuid / profileDisplayName: the identity guards every storage helper
  // builds on.
  c("puuid-plain", "validPuuid", "abc"),
  c("puuid-trimmed", "validPuuid", "  abc  "),
  c("puuid-empty", "validPuuid", ""),
  c("puuid-null", "validPuuid", null),
  c("puuid-number", "validPuuid", 42),
  c("puuid-128", "validPuuid", "a".repeat(128)),
  c("puuid-129", "validPuuid", "a".repeat(129)),
  c("name-full", "profileDisplayName", { gameName: "Zeptarus", tagLine: "EUW" }),
  c("name-hash-tag", "profileDisplayName", { gameName: "Zeptarus", tagLine: "#EUW" }),
  c("name-no-tag", "profileDisplayName", { gameName: "Zeptarus" }),
  c("name-blank", "profileDisplayName", { gameName: "  ", tagLine: "EUW" }),
  c("name-null", "profileDisplayName", null),
  c("name-trim", "profileDisplayName", { gameName: " Zeptarus ", tagLine: " EUW " }),

  // rankCard: label, entry and the LP series below it.
  c("rank-gold", "rankCard", "profile.solo", GOLD_I, null),
  c("rank-apex-no-division", "rankCard", "profile.solo", { tier: "MASTER", division: "I", lp: 120, wins: 30, losses: 10 }, null),
  c("rank-unranked", "rankCard", "profile.flex", null, null),
  c("rank-no-tier", "rankCard", "profile.flex", { lp: 5, wins: 1, losses: 1 }, null),
  c("rank-iron-no-emblem", "rankCard", "profile.solo", { tier: "IRON", division: "IV", lp: 3, wins: 2, losses: 3 }, null),
  c("rank-unknown-lp", "rankCard", "profile.solo", { tier: "SILVER", division: "II", wins: 10, losses: 12 }, null),
  c("rank-unknown-record", "rankCard", "profile.solo", { tier: "SILVER", division: "II", lp: 40 }, null),
  c("rank-negative-wins", "rankCard", "profile.solo", { tier: "SILVER", division: "II", lp: 40, wins: -3, losses: 4 }, null),
  c("rank-zero-games", "rankCard", "profile.solo", { tier: "SILVER", division: "II", lp: 0, wins: 0, losses: 0 }, null),
  c("rank-lower-case-tier", "rankCard", "profile.solo", { tier: "gold", division: "II", lp: 10, wins: 1, losses: 3 }, null),
  c("rank-fraction-lp", "rankCard", "profile.solo", { tier: "GOLD", division: "II", lp: 10.5, wins: 1, losses: 3 }, null),
  c("rank-with-spark-delta", "rankCard", "profile.solo", GOLD_I, lpRows([42, 55, 48, 63])),
  c("rank-with-spark-negative", "rankCard", "profile.solo", GOLD_I, lpRows([63, 58, 40])),
  c("rank-with-spark-flat", "rankCard", "profile.solo", GOLD_I, lpRows([40, 70, 40])),
  c("rank-spark-mixed-tier", "rankCard", "profile.solo", GOLD_I, [{ tier: "SILVER", lp: 90 }, { tier: "GOLD", lp: 10 }]),
  c("rank-spark-single-point", "rankCard", "profile.solo", GOLD_I, lpRows([40])),

  // lpSparklineV2: the last 24 numeric points, drawn over a 220x44 box.
  c("spark-two-points", "lpSparklineV2", lpRows([10, 30])),
  c("spark-rising", "lpSparklineV2", lpRows([42, 55, 48, 63, 58, 71, 66, 79, 74, 83])),
  c("spark-flat-line", "lpSparklineV2", lpRows([50, 50, 50])),
  c("spark-one-point", "lpSparklineV2", lpRows([50])),
  c("spark-none", "lpSparklineV2", []),
  c("spark-null", "lpSparklineV2", null),
  c("spark-skips-missing-lp", "lpSparklineV2", [{ tier: "GOLD" }, { tier: "GOLD", lp: 10 }, { tier: "GOLD", lp: null }, { tier: "GOLD", lp: 25 }]),
  c("spark-window-of-24", "lpSparklineV2", lpRows(Array.from({ length: 30 }, (_, index) => (index * 7) % 100))),
  c("spark-mixed-tier-no-delta", "lpSparklineV2", [{ tier: "SILVER", lp: 90 }, { tier: "GOLD", lp: 10 }]),
  c("spark-missing-tier-no-delta", "lpSparklineV2", [{ lp: 10 }, { tier: "GOLD", lp: 20 }]),
  c("spark-fraction-lp", "lpSparklineV2", lpRows([10, 12.5, 11.25])),

  // seasonRankStripe: the best finished rank per past calendar year.
  c("stripe-fixture", "seasonRankStripe", { year: 2026, rows: [
    { queue: "solo", season: "2026", tier: "PLATINUM", division: "IV", wins: 142, losses: 110, current: true },
    { queue: "flex", season: "2026", tier: "EMERALD", division: "IV", wins: 64, losses: 68, current: true },
    { queue: "solo", season: "2025", tier: "GOLD", division: "I", current: false },
    { queue: "flex", season: "2025", tier: "SILVER", division: "II", current: false },
    { queue: "solo", season: "2024", tier: "GOLD", division: "III", current: false },
  ] }),
  c("stripe-empty", "seasonRankStripe", { year: 2026, rows: [] }),
  c("stripe-not-array", "seasonRankStripe", { year: 2026, rows: null }),
  c("stripe-only-current", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2026", tier: "GOLD", current: true }] }),
  c("stripe-future-year-skipped", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2027", tier: "GOLD", current: false }, { queue: "solo", season: "2026", tier: "GOLD", current: false }] }),
  c("stripe-year-before-2011", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2010", tier: "GOLD" }, { queue: "solo", season: "2011", tier: "GOLD" }] }),
  c("stripe-non-integer-season", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024.5", tier: "GOLD" }, { queue: "solo", season: "abc", tier: "GOLD" }, { queue: "solo", season: " 2023 ", tier: "GOLD" }] }),
  c("stripe-numeric-season", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: 2024, tier: "SILVER", division: "I" }] }),
  c("stripe-unknown-queue", "seasonRankStripe", { year: 2026, rows: [{ queue: "arena", season: "2024", tier: "GOLD" }, { queue: "solo", season: "2024", tier: "SILVER" }] }),
  c("stripe-unknown-tier", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "WOOD" }, { queue: "flex", season: "2024", tier: "IRON", division: "IV" }] }),
  c("stripe-higher-tier-wins", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "GOLD", division: "I" }, { queue: "flex", season: "2024", tier: "PLATINUM", division: "IV" }] }),
  c("stripe-better-division-wins", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "GOLD", division: "IV" }, { queue: "flex", season: "2024", tier: "GOLD", division: "II" }] }),
  c("stripe-numeric-division", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "GOLD", division: "3" }, { queue: "flex", season: "2024", tier: "GOLD", division: "2" }] }),
  c("stripe-lp-breaks-tie", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "GOLD", division: "II", lp: 10 }, { queue: "solo", season: "2024", tier: "GOLD", division: "II", lp: 80 }] }),
  c("stripe-unknown-lp-keeps-first", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "GOLD", division: "II", lp: 10 }, { queue: "solo", season: "2024", tier: "GOLD", division: "II" }] }),
  c("stripe-lp-zero-is-known", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2024", tier: "GOLD", division: "II", lp: 0 }, { queue: "solo", season: "2024", tier: "GOLD", division: "II", lp: 5 }] }),
  c("stripe-apex-no-division", "seasonRankStripe", { year: 2026, rows: [{ queue: "solo", season: "2023", tier: "master", lp: 200 }] }),
  c("stripe-sorted-descending", "seasonRankStripe", { year: 2026, rows: [
    { queue: "solo", season: "2022", tier: "BRONZE", division: "I" },
    { queue: "solo", season: "2025", tier: "SILVER", division: "I" },
    { queue: "solo", season: "2023", tier: "GOLD", division: "I" },
  ] }),
  c("stripe-year-boundary-2025", "seasonRankStripe", { year: 2025, rows: [{ queue: "solo", season: "2025", tier: "GOLD" }, { queue: "solo", season: "2024", tier: "GOLD" }] }),
  c("stripe-null-row", "seasonRankStripe", { year: 2026, rows: [null, { queue: "solo", season: "2024", tier: "GOLD" }] }),

  // Own account, favorites, recent accounts and the profile cache: the stored
  // JSON stays byte-equal to the old UI (storage keys are shared).
  storage("own-remember", {}, "rememberOwnProfile", { puuid: "me", gameName: "Zeptarus", tagLine: "EUW", profileIconId: 4568, level: 215, ranked: {} }),
  storage("own-remember-missing-fields", {}, "rememberOwnProfile", { puuid: "me", gameName: "Zeptarus" }),
  storage("own-remember-invalid-puuid", {}, "rememberOwnProfile", { puuid: "   ", gameName: "Zeptarus" }),
  storage("own-read", { profile_own_account_v1: '{"puuid":"me","gameName":"Z"}' }, "ownProfileAccount"),
  storage("own-read-invalid", { profile_own_account_v1: '{"puuid":""}' }, "ownProfileAccount"),
  storage("own-read-corrupt", { profile_own_account_v1: "{oops" }, "ownProfileAccount"),
  storage("favorites-read-dedupe", { profile_favorites_v1: JSON.stringify([{ puuid: "a" }, { puuid: " a " }, { puuid: "" }, { puuid: "b" }, null, 7]) }, "favoriteProfileAccounts"),
  storage("favorites-read-not-array", { profile_favorites_v1: '{"a":1}' }, "favoriteProfileAccounts"),
  storage("favorites-read-corrupt", { profile_favorites_v1: "[" }, "favoriteProfileAccounts"),
  storage("favorites-add", {}, "setProfileFavorite", { puuid: "a", gameName: "Alpha", tagLine: "EUW", profileIconId: 5 }, true),
  storage("favorites-add-moves-to-end", { profile_favorites_v1: JSON.stringify([{ puuid: "a", gameName: "Old" }, { puuid: "b" }]) }, "setProfileFavorite", { puuid: "a", gameName: "Alpha", tagLine: "EUW", profileIconId: 5 }, true),
  storage("favorites-add-omits-undefined", {}, "setProfileFavorite", { puuid: "a" }, true),
  storage("favorites-remove", { profile_favorites_v1: JSON.stringify([{ puuid: "a" }, { puuid: "b" }]) }, "setProfileFavorite", { puuid: "a" }, false),
  storage("favorites-invalid-puuid", {}, "setProfileFavorite", { puuid: "" }, true),
  storage("recent-read-dedupe-and-cap", { profile_recent_accounts_v1: JSON.stringify([...recentList(14), account("p0")]) }, "recentProfileAccounts"),
  storage("recent-read-not-array", { profile_recent_accounts_v1: '"x"' }, "recentProfileAccounts"),
  storage("recent-read-corrupt", { profile_recent_accounts_v1: "{" }, "recentProfileAccounts"),
  storage("recent-remember-new", {}, "rememberProfileAccount", { puuid: "me", gameName: "Zeptarus", tagLine: "#EUW", profileIconId: 4568 }),
  storage("recent-remember-with-cache-time", {}, "rememberProfileAccount", { puuid: "me", gameName: "Zeptarus", tagLine: "EUW" }, 1699999999999),
  storage("recent-remember-keeps-previous", { profile_recent_accounts_v1: JSON.stringify([account("me", { gameName: "Old", tagLine: "NA1", profileIconId: 7, cachedAt: 555 })]) }, "rememberProfileAccount", { puuid: "me" }),
  storage("recent-remember-moves-first", { profile_recent_accounts_v1: JSON.stringify([account("a"), account("me"), account("b")]) }, "rememberProfileAccount", { puuid: "me", gameName: "Me" }),
  storage("recent-remember-invalid", {}, "rememberProfileAccount", { puuid: "" }),
  storage("recent-evicts-cache-over-cap", { profile_recent_accounts_v1: JSON.stringify(recentList(12)), ...cacheKeys(12) }, "rememberProfileAccount", { puuid: "new", gameName: "New" }),
  storage("recent-eviction-spares-favorite", {
    profile_recent_accounts_v1: JSON.stringify(recentList(12)),
    profile_favorites_v1: JSON.stringify([{ puuid: "p11" }]),
    ...cacheKeys(12),
  }, "rememberProfileAccount", { puuid: "new" }),
  storage("recent-eviction-spares-own", {
    profile_recent_accounts_v1: JSON.stringify(recentList(12)),
    profile_own_account_v1: JSON.stringify({ puuid: "p11" }),
    ...cacheKeys(12),
  }, "rememberProfileAccount", { puuid: "new" }),
  storage("recent-forget", { profile_recent_accounts_v1: JSON.stringify([account("a"), account("b")]), profile_cache_v1_a: "{}", profile_cache_v1_b: "{}" }, "forgetProfileAccount", "a"),
  storage("recent-forget-invalid", { profile_recent_accounts_v1: JSON.stringify([account("a")]) }, "forgetProfileAccount", ""),
  storage("cache-store", {}, "cacheProfile", { puuid: "me", gameName: "Zeptarus", tagLine: "EUW", level: 215, profileIconId: 4568, ranked: { solo: GOLD_I }, matches: [{ gameId: 1, win: true }] }),
  storage("cache-store-trims-puuid", {}, "cacheProfile", { puuid: " me ", gameName: "Zeptarus" }),
  storage("cache-store-with-season-ranks", {}, "cacheProfile", { puuid: "me", gameName: "Zeptarus", seasonRanks: [{ queue: "solo", season: "2025", tier: "GOLD", current: false }] }),
  storage("cache-invalid-puuid", {}, "cacheProfile", { puuid: "" }),
  storage("cache-too-large-keeps-account", {}, "cacheProfile", bigProfile),
  storage("cache-read-hit", { profile_cache_v1_me: '{"puuid":"me","cachedAt":5}' }, "getCachedProfile", "me"),
  storage("cache-read-wrong-puuid", { profile_cache_v1_me: '{"puuid":"other"}' }, "getCachedProfile", "me"),
  storage("cache-read-corrupt", { profile_cache_v1_me: "{" }, "getCachedProfile", "me"),
  storage("cache-read-missing", {}, "getCachedProfile", "me"),
];

export default {
  module: "profile_overview",
  scripts: [],
  cases,
};
