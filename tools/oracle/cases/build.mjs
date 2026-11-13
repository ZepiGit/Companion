// Golden cases for the `build` module of companion-core: the gold and build
// target maths of ui/shared.js (effectiveBuild, remainingBuildTargets,
// cycleBuildTarget, componentDiscount, creditTree, nextTargets, netCost,
// componentGoldRows).
//
// Case shape follows cases/items.mjs. Every case calls one host bridge,
// attached to the shared FixedDate class (the only host object reachable
// inside run.mjs's sandbox): fn "Date.__buildOracle", args [op, spec, ...rest].
// The bridge runs the real LolData in its own sandbox, so every recorded
// result is the output of the running JS.
//
// The item DB is NOT repeated in every case. `spec` describes it:
//
//   items   { [id]: { name, gold, from, final, consumable?, acquisition? } }
//           the hand-built table the tests of shared.test.mjs use. gold may
//           be omitted (the JS then reads undefined).
//   skips   ids stored under skips_v1, consumed by effectiveBuild. Absent
//           means the key is unset.
//
// Context arguments are JSON literals. JS `undefined` (no context, no gold)
// cannot be recorded; where the source treats it like a missing value
// (`context !== undefined`, `Number(gold) || 0`) the case simply omits the
// argument, and the golden file stores null for it.
//
// Ids name the JS test they replay (`shared-NN`, 1-based position of the
// test() in ui/tests/shared.test.mjs) plus a letter where one test became
// several cases, so tests/build.rs can check that every one is present. Cases
// after the ported tests (`extra-*`) pin the inventories and gold levels the
// ticket asks for and the JS tests never touched.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");

// The bridge is a host function, so it cannot see the const globals of the
// runner's context. It loads the real shared.js into a private context exactly
// like ui/tests/shared.test.mjs and hands the const global out through
// globalThis. Nothing in shared.js runs at load time.
const sandbox = {
  AppStorage: {
    getItem: (key) =>
      Object.prototype.hasOwnProperty.call(sandbox.__store, key) ? sandbox.__store[key] : null,
    setItem: (key, value) => {
      sandbox.__store[key] = String(value);
    },
    removeItem: (key) => {
      delete sandbox.__store[key];
    },
  },
  navigator: { language: "en_US" },
  fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
  setTimeout: () => 0,
  clearTimeout: () => {},
  console,
  __store: {},
};
vm.createContext(sandbox);
vm.runInContext(
  readFileSync(join(UI_DIR, "shared.js"), "utf8") + "\nglobalThis.__LolData = LolData;",
  sandbox,
  { filename: "ui/shared.js" },
);

// The fixture of ui/tests/shared.test.mjs: CompA and CompB build ItemC, CompA
// and CompX build ItemD. ItemC and ItemD share CompA (the wave-2 case).
const FIXTURE = {
  1: { name: "CompA", gold: 300, from: [], final: false },
  2: { name: "CompB", gold: 400, from: [], final: false },
  3: { name: "CompX", gold: 500, from: [], final: false },
  10: { name: "ItemC", gold: 900, from: [1, 2], final: true },
  11: { name: "ItemD", gold: 1000, from: [1, 3], final: true },
};

// Installs the spec's item table and skip list. Each case starts from a clean
// store, so skips of one case never leak into the next.
function install(spec) {
  sandbox.__store = {};
  if (spec.skips) sandbox.__store.skips_v1 = JSON.stringify(spec.skips);
  sandbox.__LolData.items = structuredClone(spec.items);
}

FixedDate.__buildOracle = (op, spec, ...args) => {
  // componentDiscount consumes the counts it is given. The runner records
  // `args` after the call, so the case keeps its own object and the bridge
  // works on a copy.
  args = structuredClone(args);
  install(spec);
  // Two credits in one call: the JS tests never stack them, and a single
  // recorded call can only show one. The counts come back because creditTree
  // itself returns nothing.
  if (op === "creditTreeTwice") {
    const counts = {};
    sandbox.__LolData.creditTree(args[0], counts);
    sandbox.__LolData.creditTree(args[0], counts);
    return counts;
  }
  const value = sandbox.__LolData[op](...args);
  if (op === "creditTree") return args[1];
  return value;
};

const spec = (items, skips) => (skips ? { items, skips } : { items });
const op = (id, name, items, ...args) => ({
  id,
  fn: "Date.__buildOracle",
  args: [name, spec(items), ...args],
});
const opSkips = (id, name, items, skips, ...args) => ({
  id,
  fn: "Date.__buildOracle",
  args: [name, spec(items, skips), ...args],
});

const counts = (entries) => Object.fromEntries(entries);

export default {
  module: "build",
  scripts: [],
  cases: [
    // --- creditTree (shared.test.mjs test 4) ---
    // The finished item credits its components, never itself.
    op("shared-04-itemc", "creditTree", FIXTURE, 10, {}),
    // A component has no recipe, so it credits nothing.
    op("extra-credit-component", "creditTree", FIXTURE, 1, {}),
    // An id absent from the table touches nothing.
    op("extra-credit-unknown", "creditTree", FIXTURE, 999, {}),
    // Two calls stack: owning the item twice credits its components twice.
    {
      id: "extra-credit-twice",
      fn: "Date.__buildOracle",
      args: ["creditTreeTwice", spec(FIXTURE), 10],
    },

    // --- componentDiscount (tests 5 and 6) ---
    op("shared-05a-one-component", "componentDiscount", FIXTURE, 10, counts([[1, 1]])),
    op("shared-05b-both-components", "componentDiscount", FIXTURE, 10, counts([[1, 1], [2, 1]])),
    op("shared-05c-nothing-owned", "componentDiscount", FIXTURE, 10, {}),
    // Two copies owned, but the recipe needs only one.
    op("shared-06-consumed-once", "componentDiscount", FIXTURE, 10, counts([[1, 2]])),
    // The recipe lists the same component twice, so two copies both count.
    op(
      "extra-discount-duplicate-from",
      "componentDiscount",
      { ...FIXTURE, 60: { name: "Double", gold: 800, from: [1, 1], final: true } },
      60,
      counts([[1, 2]]),
    ),
    // An unknown item and a component discount nothing.
    op("extra-discount-unknown", "componentDiscount", FIXTURE, 999, counts([[1, 1]])),
    op("extra-discount-no-recipe", "componentDiscount", FIXTURE, 1, counts([[1, 1]])),

    // --- netCost (tests 7, 8 and the C3 case, test 9) ---
    op("shared-07a-nothing-owned", "netCost", FIXTURE, 10, []),
    op("shared-07b-one-component", "netCost", FIXTURE, 10, [1]),
    op("shared-07c-both-components", "netCost", FIXTURE, 10, [1, 2]),
    op("shared-08-unknown-item", "netCost", FIXTURE, 999, [1]),
    // ItemC is owned. It contains CompA, which ItemD also needs, but the shop
    // discounts only what is physically in the inventory.
    op("shared-09-no-credit-discount", "netCost", FIXTURE, 11, [10]),
    // Gold exactly the component price, and an item priced 0.
    op("extra-net-zero-gold", "netCost", { 14: { name: "Zero", gold: 0, from: [], final: false } }, 14, []),
    // A missing gold field reads as 0, so an owned component drives the cost
    // below zero. The source does this; the port keeps it.
    op(
      "extra-net-missing-gold",
      "netCost",
      { 1: FIXTURE[1], 13: { name: "NoGold", from: [1], final: true } },
      13,
      [1],
    ),
    // Offers and transformations never price, even without a context.
    op(
      "extra-net-not-purchase",
      "netCost",
      {
        15: { name: "Potion", gold: 50, from: [], final: false, consumable: true, acquisition: "purchase" },
        16: { name: "Seraph", gold: 3000, from: [], final: true, acquisition: "transformation" },
      },
      16,
      [],
    ),

    // --- nextTargets (tests 12, 13, 14) ---
    // Empty build, one component, two identical components, a finished item.
    op("extra-next-empty", "nextTargets", FIXTURE, [], []),
    op("extra-next-one-component", "nextTargets", FIXTURE, [1], []),
    op("extra-next-two-identical", "nextTargets", FIXTURE, [1, 1], []),
    op("extra-next-two-identical-one-owned", "nextTargets", FIXTURE, [1, 1], [1]),
    op("extra-next-finished", "nextTargets", FIXTURE, [10], []),
    op("shared-11-step-and-final", "nextTargets", FIXTURE, [1, 10], []),
    op("shared-12-credit-skips", "nextTargets", FIXTURE, [10, 11], [10]),
    op("shared-13-complete", "nextTargets", FIXTURE, [10], [10]),
    // The shared component: owning one CompA finishes the CompA step of both
    // recipes only once; ItemC still needs CompB.
    op("extra-next-shared-component", "nextTargets", FIXTURE, [1, 10, 11], [1]),
    // A build with no finished item has a step and no final.
    op("extra-next-no-final", "nextTargets", FIXTURE, [1, 2], []),
    // An id the table does not know is not a step.
    op("extra-next-unknown-id", "nextTargets", FIXTURE, [999, 1], []),

    // --- effectiveBuild (test 15) ---
    opSkips("extra-effective-empty", "effectiveBuild", FIXTURE, [], []),
    opSkips("extra-effective-no-skip", "effectiveBuild", FIXTURE, [], [1, 1, 10]),
    opSkips("shared-14-one-skip", "effectiveBuild", FIXTURE, [1], [1, 1, 10]),
    opSkips("extra-effective-two-skips", "effectiveBuild", FIXTURE, [1, 1], [1, 1, 10]),
    // A skip with no matching entry removes nothing.
    opSkips("extra-effective-unknown-skip", "effectiveBuild", FIXTURE, [99], [1, 10]),
    // More skips than entries empties the build.
    opSkips("extra-effective-extra-skip", "effectiveBuild", FIXTURE, [1, 1, 1], [1, 1]),

    // --- remainingBuildTargets (test 19) ---
    op("extra-remaining-empty", "remainingBuildTargets", FIXTURE, [], []),
    op("extra-remaining-one", "remainingBuildTargets", FIXTURE, [1], []),
    // Duplicates collapse to one entry.
    op("extra-remaining-two-identical", "remainingBuildTargets", FIXTURE, [1, 1], []),
    op("extra-remaining-finished", "remainingBuildTargets", FIXTURE, [10], []),
    op("extra-remaining-finished-owned", "remainingBuildTargets", FIXTURE, [10], [10]),
    op("shared-18-credit-and-dedup", "remainingBuildTargets", FIXTURE, [1, 2, 10, 11, 11], [10]),
    // Owning one of two identical entries leaves the other.
    op("extra-remaining-one-of-two", "remainingBuildTargets", FIXTURE, [1, 1, 10, 10], [1]),

    // --- cycleBuildTarget (tests 20 and 21) ---
    op("shared-19a-forward", "cycleBuildTarget", FIXTURE, [1, 10, 11], [], 10, 1),
    op("shared-19b-wrap-forward", "cycleBuildTarget", FIXTURE, [1, 10, 11], [], 11, 1),
    op("shared-19c-backward", "cycleBuildTarget", FIXTURE, [1, 10, 11], [], 1, -1),
    op("shared-19d-no-current-backward", "cycleBuildTarget", FIXTURE, [1, 10, 11], [], null, -1),
    op("shared-20-none-open", "cycleBuildTarget", FIXTURE, [1, 2, 10], [10], null, 1),
    op("extra-cycle-empty", "cycleBuildTarget", FIXTURE, [], [], null, 1),
    op("extra-cycle-single", "cycleBuildTarget", FIXTURE, [1], [], null, 1),
    // A direction of 0 counts as forward, like every non-negative direction.
    op("extra-cycle-direction-zero", "cycleBuildTarget", FIXTURE, [1, 10], [], 1, 0),
    // A current target that is not open starts from the ends.
    op("extra-cycle-unknown-current", "cycleBuildTarget", FIXTURE, [1, 10, 11], [], 99, 1),

    // --- componentGoldRows (gold levels the ticket asks for) ---
    // Cheapest component first. Gold 0, just under the cheaper component,
    // exactly on it, between the two, exactly both, and above both.
    op("extra-rows-gold-zero", "componentGoldRows", FIXTURE, 10, [], 0),
    op("extra-rows-just-under", "componentGoldRows", FIXTURE, 10, [], 299),
    op("extra-rows-exact-cheaper", "componentGoldRows", FIXTURE, 10, [], 300),
    op("extra-rows-between", "componentGoldRows", FIXTURE, 10, [], 500),
    op("extra-rows-exact-both", "componentGoldRows", FIXTURE, 10, [], 700),
    op("extra-rows-above", "componentGoldRows", FIXTURE, 10, [], 1000),
    // One component owned, both owned, two identical owned.
    op("extra-rows-one-owned", "componentGoldRows", FIXTURE, 10, [1], 0),
    op("extra-rows-both-owned", "componentGoldRows", FIXTURE, 10, [1, 2], 0),
    op("extra-rows-two-identical-owned", "componentGoldRows", FIXTURE, 10, [1, 1], 100),
    // Owning the finished item does not discount its own components.
    op("extra-rows-finished-owned", "componentGoldRows", FIXTURE, 10, [10], 1000),
    // A component has no rows; an unknown target has none either.
    op("extra-rows-no-components", "componentGoldRows", FIXTURE, 1, [], 0),
    op("extra-rows-unknown-target", "componentGoldRows", FIXTURE, 999, [], 100),
    // Equal net costs keep the recipe order (the sort is stable).
    op(
      "extra-rows-equal-cost",
      "componentGoldRows",
      {
        20: { name: "A", gold: 100, from: [], final: false },
        21: { name: "B", gold: 100, from: [], final: false },
        22: { name: "Parent", gold: 300, from: [21, 20], final: true },
      },
      22,
      [],
      0,
    ),
    // One owned sub-component may discount only one of two sibling recipes.
    op(
      "extra-rows-shared-sibling",
      "componentGoldRows",
      {
        ...FIXTURE,
        4: { name: "Shared", gold: 250, from: [], final: false },
        30: { name: "Left", gold: 700, from: [1, 4], final: false },
        31: { name: "Right", gold: 800, from: [1, 2], final: false },
        32: { name: "Both", gold: 1800, from: [30, 31], final: true },
      },
      32,
      [1],
      10000,
    ),
    // The live purse is a double. What is left after a cheaper component keeps
    // the fraction, and so do `goldBefore` and `missing`.
    op("extra-rows-fractional-just-under", "componentGoldRows", FIXTURE, 10, [], 299.5),
    op("extra-rows-fractional-between", "componentGoldRows", FIXTURE, 10, [], 500.5),
    op("extra-rows-fractional-both", "componentGoldRows", FIXTURE, 10, [], 700.25),
    op("extra-rows-fractional-with-owned", "componentGoldRows", FIXTURE, 10, [1], 150.75),
    // Negative, non-numeric and absent gold all price against an empty purse.
    op("extra-rows-negative-gold", "componentGoldRows", FIXTURE, 10, [], -50),
    op("extra-rows-non-numeric-gold", "componentGoldRows", FIXTURE, 10, [], "nope"),
    // The argument is omitted on purpose: JSON records it as null, and
    // `Number(null) || 0` is the same empty purse as a missing argument.
    op("extra-rows-null-gold", "componentGoldRows", FIXTURE, 10, [], null),
  ],
};
