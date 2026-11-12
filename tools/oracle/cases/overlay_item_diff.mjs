// Golden cases for the `overlay_item_diff` module of companion-core
// (ItemDiff.compute of ui/item-diff.js). Same bridge technique as
// cases/minimap.mjs: item-diff.js assigns window.ItemDiff at load time, so the
// shared loadUi() sandbox (no window) cannot load it. The real script runs in
// a private sandbox { window, console, Date: FixedDate }, and a dispatcher on
// the shared FixedDate class is the only thing run.mjs's sandbox can reach.
// scripts stays empty so run.mjs's loadUi call is a no-op.
//
// Cases record fn "Date.__itemDiffOracle" with args [live, catalog]; the
// result is the real compute() output (null when the snapshot is unusable).
// All args are JSON literals. JSON cannot carry NaN, so a NaN catalog price
// is recorded as null, which the JS and the Rust port both read as "unknown".
// ItemDiff.render is DOM work and lives in the render tickets.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_ITEM_DIFF = join(CASES_DIR, "..", "..", "..", "ui", "item-diff.js");

const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_ITEM_DIFF, "utf8"), sandbox, { filename: "ui/item-diff.js" });
const ItemDiff = sandbox.window.ItemDiff;
FixedDate.__itemDiffOracle = (liveSnapshot, catalog) => ItemDiff.compute(liveSnapshot, catalog);

const CATALOG = {
  1001: { gold: 300, name: "Boots" },
  1055: { gold: 450, name: "Doran's Blade" },
  2003: { gold: 50, name: "Health Potion" },
  2055: { gold: 75, name: "Control Ward" },
  3031: { gold: 3400, name: "Infinity Edge" },
  3340: { gold: 0, name: "Stealth Ward" },
  // Invalid price shapes: rejected, never guessed.
  9001: { gold: null, name: "NaN price (JSON null)" },
  9002: { gold: -5, name: "Negative price" },
  9003: { gold: { total: 500 }, name: "Raw DD shape (not normalised)" },
};

const item = (id, count = 1, slot = 0) => ({ id, count, slot });
const player = (team, n, items, extra = {}) => ({
  key: `${team}:${n}`, isMe: false, champion: `Champ ${team}${n}`, championKey: null, team,
  kills: 0, deaths: 0, assists: 0, items, ...extra,
});
const squad = (team, make, extra = () => ({})) =>
  [0, 1, 2, 3, 4].map((i) => player(team, i, make(i), extra(i)));
const live = (team, players) => ({ inGame: true, sessionKey: "s", team, players });
const c = (id, liveSnapshot, catalog = CATALOG) => ({
  id, fn: "Date.__itemDiffOracle", args: [liveSnapshot, catalog],
});
// A live snapshot with one probe player on ORDER and an empty CHAOS partner.
const probe = (items, extra) =>
  live("ORDER", [player("ORDER", 0, items, extra), player("CHAOS", 0, [])]);

// "5v5" of the JS test: roles and champions contradict the input order and
// the two teams are interleaved.
const orderSquad = squad("ORDER", (i) => [item(1001, i + 1)], (i) => ({
  kills: i + 1,
  champion: ["Zed", "Ahri", "Jinx", "Thresh", "Garen"][4 - i],
  position: ["UTILITY", "TOP", "MIDDLE", "BOTTOM", "JUNGLE"][i],
}));
const chaosSquad = squad("CHAOS", (i) => [item(1055, i + 1)], (i) => ({ kills: 2 * i }));
const interleaved = [];
for (let i = 0; i < 5; i += 1) interleaved.push(chaosSquad[i], orderSquad[i]);

const empties = () => [...squad("ORDER", () => []), ...squad("CHAOS", () => [])];

export default {
  module: "overlay_item_diff",
  scripts: [],
  cases: [
    // 5v5: own team left, input order kept within each team, delta sign flips.
    c("5v5-order-own", live("ORDER", interleaved)),
    c("5v5-chaos-own", live("CHAOS", interleaved)),
    c("tie-delta-zero-leader-equal",
      live("ORDER", [...squad("ORDER", () => [item(3031)]), ...squad("CHAOS", () => [item(3031)])])),

    // Value = DD gold x count; foreign price fields never count.
    c("value-gold-times-count-noisy-fields",
      live("ORDER", [
        player("ORDER", 0, [
          { ...item(1001, 2, 0), price: 7777, itemGold: 88888, currentGold: 99999, gold: 4242 },
          { ...item(2055, 3, 1), price: 7777, itemGold: 88888, currentGold: 99999, gold: 4242 },
          { ...item(3340, 1, 6), price: 7777, itemGold: 88888, currentGold: 99999, gold: 4242 },
          { ...item(2003, 5, 2), price: 7777, itemGold: 88888, currentGold: 99999, gold: 4242 },
        ], { itemGold: 123456, price: 5, currentGold: 31337 }),
        ...squad("ORDER", () => []).slice(1),
        ...squad("CHAOS", () => []),
      ])),
    c("value-foreign-price-fields-never-substitute",
      live("ORDER", [
        player("ORDER", 0, [{ ...item(9001, 1, 0), price: 7777, itemGold: 88888 }]),
        ...squad("ORDER", () => []).slice(1),
        ...squad("CHAOS", () => []),
      ]),
      { 9001: { gold: { total: 500 }, price: 7777, itemGold: 88888, currentGold: 99999, netCost: 4242, name: "x" } }),
    ...[9001, 9002, 9003].map((id) =>
      c(`price-shape-unknown-${id}`, live("ORDER", [player("ORDER", 0, [item(id)]), player("CHAOS", 0, [])]))),

    // Fixed Blitz value rules, with and without a catalog.
    ...[["null", null], ["empty", {}], ["overridden", { 2419: { gold: 9999 }, 2423: { gold: 1 }, 2421: { gold: 5 }, 2424: { gold: 7 } }]]
      .flatMap(([label, catalog]) => [
        c(`flat-2419-${label}`, probe([item(2419, 1)]), catalog),
        c(`flat-2421x3-${label}`, probe([item(2421, 3)]), catalog),
        c(`flat-2424x2-${label}`, probe([item(2424, 2)]), catalog),
        c(`flat-2423-${label}`, probe([item(2423, 1)]), catalog),
        c(`flat-2423x2-${label}`, probe([item(2423, 2)]), catalog),
      ]),

    // An unknown regular id makes the player value unknown, the team incomplete.
    c("unknown-id-incomplete-team",
      live("ORDER", [
        ...squad("ORDER", (i) => (i === 2 ? [item(1001), item(777777, 1, 1)] : [item(1001)])),
        ...squad("CHAOS", () => [item(1001)]),
      ])),

    // items:null is unknown, items:[] is known empty.
    c("items-null-unknown-no-catalog", live("ORDER", [player("ORDER", 0, null), player("CHAOS", 0, null)]), null),
    c("items-empty-known-no-catalog", live("ORDER", [player("ORDER", 0, []), player("CHAOS", 0, [])]), null),
    c("five-empty-inventories-complete-zero", live("ORDER", empties()), null),
    c("catalog-null-with-real-item", live("ORDER", [player("ORDER", 0, [item(1001)]), player("CHAOS", 0, [])]), null),
    c("one-null-inventory-makes-team-incomplete",
      live("ORDER", [...squad("ORDER", (i) => (i === 0 ? null : [])), ...squad("CHAOS", () => [])]), null),
    c("items-not-an-array", probe({ 0: item(1001) })),

    // Invalid or duplicate slots and missing mandatory fields.
    ...Object.entries({
      "slot-7": [item(1001, 1, 7)],
      "slot-minus-1": [item(1001, 1, -1)],
      "slot-1-5": [item(1001, 1, 1.5)],
      "slot-missing": [{ id: 1001, count: 1 }],
      "slot-duplicate": [item(1001, 1, 2), item(1055, 1, 2)],
      "count-missing": [{ id: 1001, slot: 0 }],
      "count-negative": [item(1001, -1, 0)],
      "count-fraction": [item(1001, 0.5, 0)],
      "id-missing": [{ count: 1, slot: 0 }],
      "id-string": [{ id: "1001", count: 1, slot: 0 }],
      "entry-null": [null],
      "entry-number": [5],
    }).map(([label, items]) => c(`malformed-${label}`, probe(items))),

    // count 0 and id 0 add nothing and take no slot.
    c("count-zero-and-id-zero-skip",
      probe([item(1001, 0, 0), item(777777, 0, 1), item(0, 1, 2), { id: 0, count: 0, slot: 3 }, item(1055, 2, 4)])),
    c("id-zero-without-other-fields", probe([{ id: 0 }, item(1001, 1, 1)])),

    // Slots follow the slot field, not the source order.
    c("slots-follow-slot-field",
      live("ORDER", [
        player("ORDER", 0, [item(3340, 1, 6), item(2055, 1, 3), item(1001, 2, 0)]),
        player("CHAOS", 0, [item(1055, 1, 5)]),
      ])),

    // Fail closed when the snapshot cannot form a comparison.
    c("no-live", null),
    c("not-in-game", { inGame: false }),
    c("not-in-game-with-roster", { ...live("ORDER", empties()), inGame: false }),
    c("team-missing", { inGame: true, players: empties() }),
    c("team-foreign-code", live("BLUE", empties())),
    c("only-own-half", live("ORDER", squad("ORDER", () => []))),
    c("only-enemy-half", live("ORDER", squad("CHAOS", () => []))),
    c("empty-players", live("ORDER", [])),
    c("players-missing", { inGame: true, team: "ORDER" }),
    c("players-not-an-array", { inGame: true, team: "ORDER", players: { length: 1 } }),

    // Partial and oversized teams.
    c("four-own-players-incomplete",
      live("ORDER", [...squad("ORDER", () => [item(1001)]).slice(0, 4), ...squad("CHAOS", () => [item(1001)])])),
    c("six-own-players-fail-closed",
      live("ORDER", [...squad("ORDER", () => []), player("ORDER", 5, []), ...squad("CHAOS", () => [])])),
    c("six-own-players-as-chaos-fail-closed",
      live("CHAOS", [...squad("ORDER", () => []), player("ORDER", 5, []), ...squad("CHAOS", () => [])])),

    // A foreign team code is neither the enemy nor part of any sum.
    c("stray-team-is-no-enemy",
      live("ORDER", [...squad("ORDER", () => []), player("NEUTRAL", 0, [item(3031, 4)], { kills: 99 })])),
    c("stray-team-ignored-in-sums",
      live("ORDER", [
        player("NEUTRAL", 0, [item(3031, 4)], { kills: 99 }),
        ...squad("ORDER", () => [item(1001)], () => ({ kills: 1 })),
        ...squad("CHAOS", () => [item(1001)]),
      ])),

    // Player metadata coercion: wrong-typed fields fall back, non-objects are skipped.
    c("metadata-coercion",
      live("ORDER", [
        { team: "ORDER", key: 7, champion: 8, championKey: 9, isMe: "yes", kills: "3", deaths: null, assists: 2.5, items: [] },
        { team: "ORDER", key: "k", champion: "Ahri", championKey: "Ahri", isMe: true, kills: 4, deaths: 1, assists: 2, items: [item(1001)] },
        null,
        "player",
        player("CHAOS", 0, []),
      ])),
  ],
};
