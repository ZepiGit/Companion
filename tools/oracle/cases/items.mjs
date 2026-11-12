// Golden cases for the `items` module of companion-core: the item database
// and availability rules of ui/shared.js (normalizeItemData, itemAvailability,
// canPriceItem, searchItems, parseItemSet, matchItem).
//
// Case shape follows cases/minimap.mjs. Every case calls one host bridge,
// attached to the shared FixedDate class (the only host object reachable
// inside run.mjs's sandbox): fn "Date.__itemsOracle", args [op, spec, ...rest].
// The bridge runs the real LolData in its own sandbox, so every recorded
// result is the output of the running JS.
//
// The item DB is NOT repeated in every case. `spec` describes how the DB is
// built from the committed fixture ui/tests/fixtures/items-16.18.1.json
// (real Data Dragon item.json plus CommunityDragon evidence, patch 16.18.1):
//
//   dataEdits      edits on fixture.dataDragon before normalizeItemData
//   evidence       null: normalizeItemData gets no evidence (default: fixture's)
//   evidenceEdits  edits on the evidence object
//   assetVersion   the `version` argument of normalizeItemData (default 16.18.1)
//   locale         the `locale` argument (default en_US)
//   itemEdits      edits on LolData.items after normalization (the tests of
//                  shared.test.mjs poke items like this: maps, requiredChampion…)
//   champs         { championId: slug } for LolData.champs (default: unset)
//   version        LolData.version      (default 16.18.1, null allowed)
//   itemVersion    LolData.itemVersion  (default 16.18.1, null allowed)
//   pick           normalizeItemData only: record just these item ids
//   only           normalizeItemData only: "nameIndex" records just the index
//
// An edit is { path, set } | { path, delete: true } | { path, copyFrom }, the
// paths dotted and resolved from the edited root (arrays by index; copyFrom is
// a path from the same root). The Rust test applies the same edit list to the
// same fixture, so both sides build identical DBs from a few bytes of spec.
//
// Context arguments are JSON literals. JS `undefined` (no context) cannot be
// recorded; `null` is its stand-in where JS treats both alike (`context || {}`),
// and canPriceItem distinguishes the two by the argument count instead.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate, loadUi } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const FIXTURE = JSON.parse(
  readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "tests", "fixtures", "items-16.18.1.json"), "utf8"),
);
const V = "16.18.1";

// shared.js is a const-global script with nothing at load time: the shared
// loadUi() sandbox is enough, no window stub (cases/context.mjs says the same).
const sandbox = loadUi(["shared.js"]);
const LolData = vm.runInContext("LolData", sandbox);

function applyEdits(root, edits) {
  for (const edit of edits ?? []) {
    const keys = edit.path.split(".");
    const last = keys.pop();
    let node = root;
    for (const key of keys) node = node[key];
    if ("set" in edit) node[last] = structuredClone(edit.set);
    else if (edit.delete) delete node[last];
    else if ("copyFrom" in edit) {
      let source = root;
      for (const key of edit.copyFrom.split(".")) source = source[key];
      node[last] = structuredClone(source);
    } else throw new Error(`unknown edit ${JSON.stringify(edit)}`);
  }
}

// Builds the evidence and Data Dragon inputs of a spec (fresh clones: the
// fixture is shared by all cases).
function inputsOf(spec) {
  const dataDragon = structuredClone(FIXTURE.dataDragon);
  applyEdits(dataDragon, spec.dataEdits);
  let evidence = null;
  if (spec.evidence !== null) {
    evidence = structuredClone(FIXTURE.evidence);
    applyEdits(evidence, spec.evidenceEdits);
  }
  return { dataDragon, evidence };
}

// Puts LolData into the state the spec describes. A throwing normalizeItemData
// is left to the caller (the normalize op records it, the others never expect it).
function install(spec) {
  const { dataDragon, evidence } = inputsOf(spec);
  const next = LolData.normalizeItemData(dataDragon, evidence, spec.assetVersion ?? V, spec.locale ?? "en_US");
  LolData.items = next.items;
  LolData.nameIndex = next.nameIndex;
  LolData.version = "version" in spec ? spec.version : V;
  LolData.itemVersion = "itemVersion" in spec ? spec.itemVersion : V;
  LolData.champs = spec.champs
    ? Object.fromEntries(Object.entries(spec.champs).map(([id, slug]) => [id, { slug, name: slug }]))
    : null;
  applyEdits(LolData.items, spec.itemEdits);
}

FixedDate.__itemsOracle = (op, spec, ...args) => {
  if (op === "normalizeItemData") {
    const { dataDragon, evidence } = inputsOf(spec);
    let next;
    try {
      next = LolData.normalizeItemData(dataDragon, evidence, spec.assetVersion ?? V, spec.locale ?? "en_US");
    } catch (error) {
      return { error: error.message };
    }
    if (spec.only === "nameIndex") return { nameIndex: next.nameIndex };
    if (!spec.pick) return next;
    return { items: Object.fromEntries(spec.pick.map((id) => [id, next.items[id]])) };
  }
  install(spec);
  return LolData[op](...args);
};

const op = (id, name, spec, ...args) => ({ id, fn: "Date.__itemsOracle", args: [name, spec, ...args] });
const ctx = (mode, extra = {}) => ({ mode, championId: 131, assetVersion: V, sourcePatch: "16.19", ...extra });
const MODES = ["RIFT", "ARAM", "MAYHEM", "ARENA"];
const PURPOSES = ["shop", "recommendation", "target"];
const ITEM_IDS = [1053, 1221, 3003, 3040, 3074, 3077, 3133, 220007, 223074, 444636, 447100, 447102, 773074];
const pluginIndex = (id) => FIXTURE.evidence.plugin.findIndex((row) => row.id === id);
const set = (path, value) => ({ path, set: value });
const del = (path) => ({ path, delete: true });

// --- normalizeItemData ------------------------------------------------------

const normalizeCases = [
  op("normalize-full-fixture", "normalizeItemData", {}),
  op("normalize-without-evidence", "normalizeItemData", { evidence: null }),
  op("normalize-wrong-cdragon-patch", "normalizeItemData",
    { evidenceEdits: [set("patch", "16.17")], pick: [3074, 3040, 447100, 773074] }),
  op("normalize-catalog-entry-missing", "normalizeItemData",
    { evidenceEdits: [del("catalog.Items/447100")], pick: [447100, 3074] }),
  op("normalize-catalog-not-in-store", "normalizeItemData",
    { evidenceEdits: [set("catalog.Items/3074.mItemDataAvailability.mInStore", false)], pick: [3074, 3003] }),
  op("normalize-catalog-level-99", "normalizeItemData",
    { evidenceEdits: [set("catalog.Items/3074.mRequiredLevel", 99)], pick: [3074] }),
  op("normalize-catalog-item-id-mismatch", "normalizeItemData",
    { evidenceEdits: [set("catalog.Items/3074.itemID", 1)], pick: [3074] }),
  op("normalize-catalog-type-mismatch", "normalizeItemData",
    { evidenceEdits: [set("catalog.Items/3074.__type", "Other")], pick: [3074] }),
  op("normalize-catalog-empty", "normalizeItemData",
    { evidenceEdits: [set("catalog", {})], pick: [3074, 447100] }),
  op("normalize-plugin-empty", "normalizeItemData",
    { evidenceEdits: [set("plugin", [])], pick: [3074, 3040, 773074] }),
  op("normalize-jade-icon-only", "normalizeItemData",
    { dataEdits: [set("data.773074.description", "")], pick: [773074] }),
  op("normalize-jade-markup-only", "normalizeItemData",
    { dataEdits: [set("data.3074.description", "<mainText><jadeUnique>x</jadeUnique></mainText>")], pick: [3074] }),
  op("normalize-jade-markup-uppercase", "normalizeItemData",
    { dataEdits: [set("data.3074.description", "<JADEUnique>x")], pick: [3074] }),
  op("normalize-locale-and-version", "normalizeItemData",
    { assetVersion: "16.18.2", locale: "de_DE", dataEdits: [del("version")], pick: [3074, 3040] }),
  op("normalize-data-version-absent", "normalizeItemData", { dataEdits: [del("version")], pick: [3074] }),
  op("normalize-plugin-instore-false", "normalizeItemData",
    { evidenceEdits: [set(`plugin.${pluginIndex(3074)}.inStore`, false)], pick: [3074] }),
  op("normalize-data-instore-false", "normalizeItemData",
    { dataEdits: [set("data.3074.inStore", false)], pick: [3074] }),
  op("normalize-special-recipe-string", "normalizeItemData",
    { evidenceEdits: [set(`plugin.${pluginIndex(3040)}.specialRecipe`, "3003")], pick: [3040] }),
  op("normalize-special-recipe-garbage", "normalizeItemData",
    { evidenceEdits: [set(`plugin.${pluginIndex(3040)}.specialRecipe`, "abc")], pick: [3040] }),
  op("normalize-plugin-id-string", "normalizeItemData",
    { evidenceEdits: [set(`plugin.${pluginIndex(3040)}.id`, "3040")], pick: [3040] }),
  op("normalize-required-champion-from-plugin", "normalizeItemData",
    { evidenceEdits: [set(`plugin.${pluginIndex(3074)}.requiredChampion`, "Kalista")], pick: [3074] }),
  op("normalize-required-champion-data-wins", "normalizeItemData",
    { dataEdits: [set("data.3074.requiredChampion", "Ahri")],
      evidenceEdits: [set(`plugin.${pluginIndex(3074)}.requiredChampion`, "Kalista")], pick: [3074] }),
  op("normalize-required-ally", "normalizeItemData",
    { evidenceEdits: [set(`plugin.${pluginIndex(3074)}.requiredAlly`, "Janna")], pick: [3074] }),
  op("normalize-consumed-flag", "normalizeItemData",
    { dataEdits: [set("data.3074.consumed", true)], pick: [3074] }),
  op("normalize-consumed-blocks-arena-offer", "normalizeItemData",
    { dataEdits: [set("data.447100.consumed", true)], pick: [447100] }),
  op("normalize-boots-final-at-900", "normalizeItemData",
    { dataEdits: [set("data.1053.tags", ["Boots"]), set("data.1053.gold.total", 900)], pick: [1053] }),
  op("normalize-boots-not-final-at-899", "normalizeItemData",
    { dataEdits: [set("data.1053.tags", ["Boots"]), set("data.1053.gold.total", 899)], pick: [1053] }),
  op("normalize-final-with-empty-into", "normalizeItemData",
    { dataEdits: [set("data.1053.into", [])], pick: [1053] }),
  op("normalize-maps-missing", "normalizeItemData", { dataEdits: [del("data.3074.maps")], pick: [3074] }),
  op("normalize-tags-missing", "normalizeItemData", { dataEdits: [del("data.3074.tags")], pick: [3074] }),
  op("normalize-image-missing", "normalizeItemData", { dataEdits: [del("data.3074.image")], pick: [3074] }),
  op("normalize-from-as-numbers", "normalizeItemData",
    { dataEdits: [set("data.3074.from", [3077, "1053"])], pick: [3074] }),
  op("normalize-duplicate-names-index", "normalizeItemData",
    { dataEdits: [{ path: "data.999", copyFrom: "data.3074" }, { path: "data.4000", copyFrom: "data.3074" }, set("data.4000.name", "ravenous  HYDRA.")], only: "nameIndex" }),
  op("normalize-purchasable-false-in-data", "normalizeItemData",
    { dataEdits: [set("data.3074.gold.purchasable", false)], pick: [3074] }),
  op("normalize-error-empty-data", "normalizeItemData", { dataEdits: [set("data", {})] }),
  op("normalize-error-array-data", "normalizeItemData", { dataEdits: [set("data", [])] }),
  op("normalize-error-null-data", "normalizeItemData", { dataEdits: [set("data", null)] }),
  op("normalize-error-version-mismatch", "normalizeItemData", { dataEdits: [set("version", "16.17.1")] }),
  op("normalize-error-item-without-gold", "normalizeItemData", { dataEdits: [del("data.1053.gold")] }),
  op("normalize-error-gold-total-string", "normalizeItemData", { dataEdits: [set("data.1053.gold.total", "900")] }),
  op("normalize-error-gold-total-missing", "normalizeItemData", { dataEdits: [del("data.1053.gold.total")] }),
  op("normalize-error-name-not-string", "normalizeItemData", { dataEdits: [set("data.1053.name", 5)] }),
  op("normalize-error-item-null", "normalizeItemData", { dataEdits: [set("data.3074", null)] }),
];

// --- itemAvailability -------------------------------------------------------

// Every fixture item in every mode and purpose: the full legality table.
const matrixCases = [];
for (const mode of MODES) {
  for (const purpose of PURPOSES) {
    for (const id of ITEM_IDS) {
      matrixCases.push(op(`availability-${mode.toLowerCase()}-${purpose}-${id}`, "itemAvailability", {}, id, ctx(mode), purpose));
    }
  }
}

const khalista = { champs: { 429: "Kalista", 131: "Diana" } };
const availabilityCases = [
  // Default purpose is "recommendation" (the argument is left out).
  op("availability-default-purpose-recommendation", "itemAvailability", {}, 3040, ctx("RIFT")),
  op("availability-default-purpose-arena-offer", "itemAvailability", {}, 447100, ctx("ARENA")),
  // Contexts that never name a known mode go through normalizeContext.
  ...[
    ["null", null], ["empty", {}], ["unknown-mode", { mode: "UNKNOWN" }], ["classic-gamemode", { gameMode: "CLASSIC" }],
    ["unknown-queue-aram", { queueId: 99999, gameMode: "ARAM" }], ["string", "RIFT"], ["lowercase-mode", { mode: "rift" }],
  ].map(([name, context]) => op(`availability-context-${name}`, "itemAvailability", {}, 3074, context)),
  op("availability-normalized-rift-queue", "itemAvailability", {}, 3074,
    { queueId: 420, gameMode: "CLASSIC", mapId: 11, assetVersion: V }),
  op("availability-normalized-aram-queue", "itemAvailability", {}, 3074, { queueId: 450, gameMode: "ARAM", mapId: 12, assetVersion: V }),
  op("availability-normalized-mayhem-queue", "itemAvailability", {}, 3074, { queueId: 2400, gameMode: "KIWI", mapId: 12, assetVersion: V }),
  op("availability-normalized-arena-queue", "itemAvailability", {}, 223074, { queueId: 1700, gameMode: "CHERRY", mapId: 30, assetVersion: V }),
  op("availability-normalized-rift-wrong-map", "itemAvailability", {}, 3074, { queueId: 420, gameMode: "CLASSIC", mapId: 12 }),
  op("availability-normalized-champion-and-variant", "itemAvailability", {}, 3074,
    { queueId: 420, championId: 131, position: "MIDDLE", modeVariant: "Jade", assetVersion: V }),
  // Map identity.
  op("availability-map-mismatch-aram-30", "itemAvailability", {}, 3074, ctx("ARAM", { mapId: 30 })),
  op("availability-map-mismatch-rift-12", "itemAvailability", {}, 3074, ctx("RIFT", { mapId: 12 })),
  op("availability-map-match-mayhem-12", "itemAvailability", {}, 3074, ctx("MAYHEM", { mapId: 12 })),
  op("availability-map-null-is-open", "itemAvailability", {}, 3074, ctx("RIFT", { mapId: null })),
  op("availability-map-string-mismatch", "itemAvailability", {}, 3074, ctx("RIFT", { mapId: "11" })),
  // Check order: mode, then map, then purpose, then item.
  op("availability-unknown-purpose", "itemAvailability", {}, 3074, ctx("RIFT"), "bogus"),
  op("availability-unknown-purpose-capitalised", "itemAvailability", {}, 3074, ctx("RIFT"), "Shop"),
  op("availability-unknown-purpose-after-unknown-mode", "itemAvailability", {}, 3074, { mode: "UNKNOWN" }, "bogus"),
  op("availability-unknown-purpose-after-map-mismatch", "itemAvailability", {}, 3074, ctx("RIFT", { mapId: 30 }), "bogus"),
  op("availability-unknown-purpose-before-unknown-item", "itemAvailability", {}, 999999, ctx("RIFT"), "bogus"),
  op("availability-unknown-item", "itemAvailability", {}, 999999, ctx("RIFT")),
  op("availability-item-zero", "itemAvailability", {}, 0, ctx("RIFT")),
  // Asset version: context, then itemVersion, then version.
  op("availability-context-version-newer", "itemAvailability", {}, 3074, ctx("RIFT", { assetVersion: "16.19.1" })),
  op("availability-context-without-version-uses-item-version", "itemAvailability", {}, 3074,
    { mode: "RIFT", championId: 131 }),
  op("availability-no-version-anywhere", "itemAvailability", { version: null, itemVersion: null }, 3074,
    { mode: "RIFT", championId: 131 }),
  op("availability-falls-back-to-version", "itemAvailability", { itemVersion: null }, 3074, { mode: "RIFT" }),
  op("availability-item-version-newer-than-items", "itemAvailability", { itemVersion: "16.19.1" }, 3074, { mode: "RIFT" }),
  op("availability-context-version-vs-item-version", "itemAvailability", { itemVersion: "16.19.1" }, 3074, ctx("RIFT")),
  op("availability-empty-context-version-falls-through", "itemAvailability", {}, 3074, ctx("RIFT", { assetVersion: "" })),
  op("availability-statistics-patch-is-independent", "itemAvailability", {}, 3074, ctx("RIFT", { sourcePatch: "99.99" })),
  // Map flags must be literally true.
  op("availability-map-flag-only-12", "itemAvailability", { itemEdits: [set("3074.maps", { 12: true })] }, 3074, ctx("RIFT")),
  op("availability-map-flag-string-true", "itemAvailability",
    { itemEdits: [set("3074.maps", { 11: "true", 12: false })] }, 3074, ctx("RIFT")),
  op("availability-map-flag-string-true-aram", "itemAvailability",
    { itemEdits: [set("3074.maps", { 11: "true", 12: false })] }, 3074, ctx("ARAM")),
  op("availability-map-flag-number-one", "itemAvailability", { itemEdits: [set("3074.maps", { 11: 1 })] }, 3074, ctx("RIFT")),
  op("availability-map-flags-empty", "itemAvailability", { itemEdits: [set("3074.maps", {})] }, 3074, ctx("RIFT")),
  // Variants.
  ...["jade", "project_jade", "League_Classic", "league_classic", "JADE", "aram_mayhem_classic", ""].map((variant) =>
    op(`availability-variant-${variant || "empty"}`, "itemAvailability", {}, 3074, ctx("MAYHEM", { modeVariant: variant }))),
  op("availability-variant-null-in-rift", "itemAvailability", {}, 3074, ctx("RIFT", { modeVariant: null })),
  op("availability-jade-item-in-aram", "itemAvailability", {}, 773074, ctx("ARAM")),
  op("availability-variant-unverified-no-catalog", "itemAvailability",
    { evidenceEdits: [del("catalog.Items/3074")] }, 3074, ctx("MAYHEM")),
  op("availability-variant-unverified-no-catalog-rift-ok", "itemAvailability",
    { evidenceEdits: [del("catalog.Items/3074")] }, 3074, ctx("RIFT")),
  op("availability-variant-unverified-no-catalog-aram-ok", "itemAvailability",
    { evidenceEdits: [del("catalog.Items/3074")] }, 3074, ctx("ARAM")),
  op("availability-variant-unverified-no-icon", "itemAvailability",
    { evidenceEdits: [set(`plugin.${pluginIndex(3074)}.iconPath`, "")] }, 3074, ctx("MAYHEM")),
  op("availability-variant-unverified-no-plugin", "itemAvailability", { evidenceEdits: [set("plugin", [])] }, 223074, ctx("ARENA")),
  op("availability-wrong-patch-evidence-rift", "itemAvailability", { evidenceEdits: [set("patch", "16.17")] }, 3074, ctx("RIFT")),
  op("availability-wrong-patch-evidence-mayhem", "itemAvailability", { evidenceEdits: [set("patch", "16.17")] }, 3074, ctx("MAYHEM")),
  op("availability-wrong-patch-evidence-arena-offer", "itemAvailability", { evidenceEdits: [set("patch", "16.17")] }, 447100, ctx("ARENA")),
  op("availability-no-evidence-rift", "itemAvailability", { evidence: null }, 3074, ctx("RIFT")),
  op("availability-no-evidence-arena", "itemAvailability", { evidence: null }, 223074, ctx("ARENA")),
  op("availability-no-evidence-transformation", "itemAvailability", { evidence: null }, 3040, ctx("RIFT")),
  // Binary evidence overrules Data Dragon.
  ...["not-in-store", "level-99"].flatMap((failure) => {
    const edit = failure === "not-in-store"
      ? set("catalog.Items/3074.mItemDataAvailability.mInStore", false)
      : set("catalog.Items/3074.mRequiredLevel", 99);
    return ["RIFT", "ARAM", "MAYHEM"].flatMap((mode) => ["shop", "target", "recommendation"].map((purpose) =>
      op(`availability-${failure}-${mode.toLowerCase()}-${purpose}`, "itemAvailability", { evidenceEdits: [edit] }, 3074, ctx(mode), purpose)));
  }),
  op("availability-epicness-9-blocks-purchase", "itemAvailability",
    { evidenceEdits: [set("catalog.Items/3074.epicness", 9)] }, 3074, ctx("RIFT")),
  op("availability-level-98-keeps-purchase", "itemAvailability",
    { evidenceEdits: [set("catalog.Items/3074.mRequiredLevel", 98)] }, 3074, ctx("RIFT")),
  op("availability-level-string-keeps-purchase", "itemAvailability",
    { evidenceEdits: [set("catalog.Items/3074.mRequiredLevel", "5")] }, 3074, ctx("RIFT")),
  op("availability-neighbour-stays-buyable", "itemAvailability",
    { evidenceEdits: [set("catalog.Items/3074.mRequiredLevel", 99)] }, 3003, ctx("RIFT"), "shop"),
  op("availability-force-load-catalog-entry-is-no-purchase", "itemAvailability", {}, 3040, ctx("RIFT"), "shop"),
  // Required champion and ally.
  op("availability-champion-restriction-no-champs", "itemAvailability", { itemEdits: [set("3074.requiredChampion", "Kalista")] }, 3074, ctx("RIFT")),
  op("availability-champion-restriction-wrong", "itemAvailability", { ...khalista, itemEdits: [set("3074.requiredChampion", "Kalista")] }, 3074, ctx("RIFT")),
  op("availability-champion-restriction-right", "itemAvailability",
    { ...khalista, itemEdits: [set("3074.requiredChampion", "Kalista")] }, 3074, ctx("RIFT", { championId: 429 })),
  op("availability-champion-restriction-null-champion", "itemAvailability",
    { ...khalista, itemEdits: [set("3074.requiredChampion", "Kalista")] }, 3074, ctx("RIFT", { championId: null })),
  op("availability-champion-restriction-unknown-champion", "itemAvailability",
    { ...khalista, itemEdits: [set("3074.requiredChampion", "Kalista")] }, 3074, ctx("RIFT", { championId: 777 })),
  op("availability-champion-restriction-normalised-slug", "itemAvailability",
    { champs: { 429: "Kai'Sa" }, itemEdits: [set("3074.requiredChampion", "kaisa")] }, 3074, ctx("RIFT", { championId: 429 })),
  op("availability-champion-restriction-from-plugin", "itemAvailability",
    { ...khalista, evidenceEdits: [set(`plugin.${pluginIndex(3074)}.requiredChampion`, "Kalista")] }, 3074, ctx("RIFT", { championId: 429 })),
  op("availability-ally-restriction", "itemAvailability", { itemEdits: [set("3074.requiredAlly", "Janna")] }, 3074, ctx("RIFT")),
  op("availability-ally-restriction-from-plugin", "itemAvailability",
    { evidenceEdits: [set(`plugin.${pluginIndex(3074)}.requiredAlly`, "Janna")] }, 3074, ctx("RIFT")),
  op("availability-ally-before-champion", "itemAvailability",
    { itemEdits: [set("3074.requiredAlly", "Janna"), set("3074.requiredChampion", "Kalista")] }, 3074, ctx("RIFT")),
  // Consumables are shop-only.
  ...PURPOSES.map((purpose) => op(`availability-consumable-flag-${purpose}`, "itemAvailability",
    { itemEdits: [set("3074.consumable", true)] }, 3074, ctx("RIFT"), purpose)),
  // Transformations need a legal base.
  op("availability-transformation-base-without-map", "itemAvailability", { itemEdits: [set("3003.maps", {})] }, 3040, ctx("RIFT")),
  op("availability-transformation-base-missing", "itemAvailability", { itemEdits: [set("3040.specialRecipe", 999999)] }, 3040, ctx("RIFT")),
  op("availability-transformation-base-zero", "itemAvailability", { itemEdits: [set("3040.specialRecipe", 0)] }, 3040, ctx("RIFT")),
  op("availability-transformation-base-consumable-is-shop-legal", "itemAvailability", { itemEdits: [set("3003.consumable", true)] }, 3040, ctx("RIFT")),
  op("availability-transformation-base-itself", "itemAvailability", { itemEdits: [set("3040.specialRecipe", 3040)] }, 3040, ctx("RIFT")),
  op("availability-transformation-in-aram", "itemAvailability", {}, 3040, ctx("ARAM")),
  op("availability-transformation-in-arena", "itemAvailability", {}, 3040, ctx("ARENA")),
  op("availability-transformation-base-not-purchasable", "itemAvailability", { itemEdits: [set("3003.purchasable", false)] }, 3040, ctx("RIFT")),
  // Plain purchase gates.
  op("availability-not-purchasable", "itemAvailability", { itemEdits: [set("3074.purchasable", false)] }, 3074, ctx("RIFT")),
  op("availability-not-in-store", "itemAvailability", { itemEdits: [set("3074.inStore", false)] }, 3074, ctx("RIFT")),
  op("availability-acquisition-unavailable", "itemAvailability", { itemEdits: [set("3074.acquisition", "unavailable")] }, 3074, ctx("RIFT")),
  op("availability-acquisition-purchase-restored", "itemAvailability", { itemEdits: [set("3040.acquisition", "purchase")] }, 3040, ctx("RIFT"), "shop"),
  op("availability-offer-in-rift", "itemAvailability", { itemEdits: [set("3074.acquisition", "arena-offer")] }, 3074, ctx("RIFT")),
  op("availability-offer-in-arena-target", "itemAvailability", {}, 447100, ctx("ARENA"), "target"),
  op("availability-offer-in-arena-shop", "itemAvailability", {}, 447100, ctx("ARENA"), "shop"),
  op("availability-offer-dropped-without-catalog", "itemAvailability", { evidenceEdits: [del("catalog.Items/447100")] }, 447100, ctx("ARENA")),
  op("availability-arena-prism-consumable-anvil", "itemAvailability", {}, 220007, ctx("ARENA"), "target"),
  op("availability-arena-prism-consumable-anvil-shop", "itemAvailability", {}, 220007, ctx("ARENA"), "shop"),
];

// --- canPriceItem -----------------------------------------------------------

const canPriceCases = [
  // No context argument: historic gold math stays callable.
  ...ITEM_IDS.map((id) => op(`can-price-no-context-${id}`, "canPriceItem", {}, id)),
  op("can-price-no-context-unknown-item", "canPriceItem", {}, 999999),
  op("can-price-no-context-consumable-flag", "canPriceItem", { itemEdits: [set("3074.consumable", true)] }, 3074),
  op("can-price-no-context-acquisition-purchase", "canPriceItem", { itemEdits: [set("3040.acquisition", "purchase")] }, 3040),
  op("can-price-no-context-offer", "canPriceItem", {}, 447100),
  // An explicit context, even null, switches to the target rules.
  ...ITEM_IDS.map((id) => op(`can-price-rift-${id}`, "canPriceItem", {}, id, ctx("RIFT"))),
  ...ITEM_IDS.map((id) => op(`can-price-arena-${id}`, "canPriceItem", {}, id, ctx("ARENA"))),
  op("can-price-aram-hydra", "canPriceItem", {}, 3074, ctx("ARAM")),
  op("can-price-mayhem-hydra", "canPriceItem", {}, 3074, ctx("MAYHEM")),
  op("can-price-null-context", "canPriceItem", {}, 3074, null),
  op("can-price-empty-context", "canPriceItem", {}, 3074, {}),
  op("can-price-unknown-mode", "canPriceItem", {}, 3074, { mode: "UNKNOWN" }),
  op("can-price-wrong-map", "canPriceItem", {}, 3074, ctx("RIFT", { mapId: 12 })),
  op("can-price-unknown-item-with-context", "canPriceItem", {}, 999999, ctx("RIFT")),
];

// --- searchItems ------------------------------------------------------------

const searchCases = [
  // No context: nothing is legal, so nothing is found (also with the default limit).
  op("search-no-context-default-limit", "searchItems", {}, "Hydra"),
  op("search-null-context", "searchItems", {}, "Hydra", 10, null),
  op("search-unknown-mode", "searchItems", {}, "Hydra", 10, { mode: "UNKNOWN" }),
  op("search-gamemode-classic-only", "searchItems", {}, "Hydra", 10, { gameMode: "CLASSIC" }),
  op("search-unknown-queue", "searchItems", {}, "Hydra", 10, { queueId: 99999, gameMode: "ARAM" }),
  ...MODES.flatMap((mode) => [
    op(`search-empty-${mode.toLowerCase()}`, "searchItems", {}, "", 400, ctx(mode)),
    op(`search-null-query-${mode.toLowerCase()}`, "searchItems", {}, null, 400, ctx(mode)),
    op(`search-hydra-${mode.toLowerCase()}`, "searchItems", {}, "Hydra", 10, ctx(mode)),
    op(`search-full-name-${mode.toLowerCase()}`, "searchItems", {}, "Ravenous Hydra", 20, ctx(mode)),
    op(`search-vowel-${mode.toLowerCase()}`, "searchItems", {}, "e", 400, ctx(mode)),
  ]),
  op("search-case-insensitive", "searchItems", {}, "rAvEnOuS", 10, ctx("RIFT")),
  op("search-punctuation-stripped", "searchItems", {}, "archangel's staff.", 10, ctx("RIFT")),
  op("search-spaces-stripped", "searchItems", {}, "  ra ven ous  ", 10, ctx("RIFT")),
  op("search-only-stripped-chars-is-empty-query", "searchItems", {}, " '-. ", 400, ctx("RIFT")),
  op("search-no-match", "searchItems", {}, "zzzz", 10, ctx("RIFT")),
  op("search-component-by-name", "searchItems", {}, "tiamat", 10, ctx("RIFT")),
  op("search-component-hidden-without-query", "searchItems", {}, "", 10, ctx("RIFT")),
  op("search-limit-one", "searchItems", {}, "a", 1, ctx("RIFT")),
  op("search-limit-two", "searchItems", {}, "a", 2, ctx("RIFT")),
  op("search-limit-zero", "searchItems", {}, "a", 0, ctx("RIFT")),
  op("search-limit-beyond-result", "searchItems", {}, "a", 1000, ctx("RIFT")),
  op("search-consumable-never-listed", "searchItems", {}, "prismatic", 10, ctx("ARENA")),
  op("search-consumable-flag-hides-item", "searchItems", { itemEdits: [set("3074.consumable", true)] }, "hydra", 10, ctx("RIFT")),
  op("search-offers-are-not-shop-items", "searchItems", {}, "mirage", 10, ctx("ARENA")),
  op("search-transformation-is-not-shop-item", "searchItems", {}, "seraph", 10, ctx("RIFT")),
  op("search-jade-twin-never-listed", "searchItems", {}, "hydra", 10, ctx("MAYHEM")),
  // The 2200 gold threshold of the empty search.
  ...[2199, 2200, 2201].map((gold) =>
    op(`search-threshold-${gold}`, "searchItems", { itemEdits: [set("3003.gold", gold)] }, "", 400, ctx("RIFT"))),
  op("search-threshold-needs-final", "searchItems", { itemEdits: [set("3003.final", false)] }, "", 400, ctx("RIFT")),
  op("search-threshold-non-final-expensive-by-name", "searchItems", { itemEdits: [set("3003.final", false)] }, "archangel", 400, ctx("RIFT")),
  // Ordering: finals first, then gold descending, then id ascending.
  op("search-order-ties-by-id", "searchItems",
    { itemEdits: [{ path: "999", copyFrom: "3074" }, { path: "2", copyFrom: "3074" }] }, "hydra", 400, ctx("RIFT")),
  op("search-order-gold-descending", "searchItems",
    { itemEdits: [set("3003.gold", 3301), set("3003.name", "Ravenous Staff")] }, "ravenous", 400, ctx("RIFT")),
  op("search-order-finals-before-components", "searchItems",
    { itemEdits: [set("3077.gold", 9999), set("3077.name", "Ravenous Tiamat")] }, "ravenous", 400, ctx("RIFT")),
  op("search-order-non-finals-by-gold", "searchItems", {}, "t", 400, ctx("RIFT")),
  op("search-asset-version-mismatch", "searchItems", {}, "hydra", 10, ctx("RIFT", { assetVersion: "16.19.1" })),
  op("search-champion-restricted-item", "searchItems",
    { champs: { 429: "Kalista", 131: "Diana" }, itemEdits: [set("3074.requiredChampion", "Kalista")] }, "hydra", 10, ctx("RIFT")),
];

// --- parseItemSet -----------------------------------------------------------

const itemSet = (items, extra = {}) => ({ title: "Set", associatedChampions: [131], blocks: [{ type: "Core", items }], ...extra });
const ids = (...list) => list.map((id) => ({ id: String(id), count: 1 }));
const json = (value) => JSON.stringify(value);

const parseCases = [
  op("parse-simple-set", "parseItemSet", {}, json(itemSet(ids(1053, 3003, 3074))), ctx("RIFT")),
  op("parse-numeric-ids-without-count", "parseItemSet", {}, json(itemSet([{ id: 3074 }, { id: 3003 }])), ctx("RIFT")),
  op("parse-keeps-components-and-order", "parseItemSet", {}, json(itemSet(ids(3074, 3077, 1053, 3133))), ctx("RIFT")),
  op("parse-same-name-ids-per-mode-rift", "parseItemSet", {}, json({ blocks: [{ items: [3074, 773074, 223074].map((id) => ({ id })) }] }), ctx("RIFT")),
  op("parse-same-name-ids-per-mode-aram", "parseItemSet", {}, json({ blocks: [{ items: [3074, 773074, 223074].map((id) => ({ id })) }] }), ctx("ARAM")),
  op("parse-same-name-ids-per-mode-mayhem", "parseItemSet", {}, json({ blocks: [{ items: [3074, 773074, 223074].map((id) => ({ id })) }] }), ctx("MAYHEM")),
  op("parse-same-name-ids-per-mode-arena", "parseItemSet", {}, json({ blocks: [{ items: [3074, 773074, 223074].map((id) => ({ id })) }] }), ctx("ARENA")),
  op("parse-only-jade-item", "parseItemSet", {}, json({ blocks: [{ items: [{ id: 773074 }] }] }), ctx("MAYHEM")),
  op("parse-arena-recommendation-offer", "parseItemSet", {}, json(itemSet(ids(447100, 223074))), ctx("ARENA")),
  op("parse-transformation-kept", "parseItemSet", {}, json(itemSet(ids(3003, 3040))), ctx("RIFT")),
  op("parse-unknown-items-dropped", "parseItemSet", {}, json(itemSet(ids(999999, 3074))), ctx("RIFT")),
  op("parse-unbuyable-quest-item-dropped", "parseItemSet", {}, json(itemSet(ids(1221, 3074))), ctx("RIFT")),
  op("parse-consumable-dropped", "parseItemSet", {}, json(itemSet(ids(3074, 220007))), ctx("ARENA")),
  op("parse-consumable-flag-dropped", "parseItemSet", { itemEdits: [set("3003.consumable", true)] }, json(itemSet(ids(3003, 3074))), ctx("RIFT")),
  op("parse-zero-gold-dropped", "parseItemSet", { itemEdits: [set("3003.gold", 0)] }, json(itemSet(ids(3003, 3074))), ctx("RIFT")),
  op("parse-starter-dropped", "parseItemSet", { itemEdits: [set("1053.final", true), set("1053.gold", 450)] }, json(itemSet(ids(1053, 3074))), ctx("RIFT")),
  op("parse-final-at-500-kept", "parseItemSet", { itemEdits: [set("1053.final", true), set("1053.gold", 500)] }, json(itemSet(ids(1053, 3074))), ctx("RIFT")),
  op("parse-non-final-cheap-kept", "parseItemSet", { itemEdits: [set("1053.gold", 450)] }, json(itemSet(ids(1053, 3074))), ctx("RIFT")),
  op("parse-count-three", "parseItemSet", {}, json(itemSet([{ id: 3077, count: 3 }, { id: 3074 }])), ctx("RIFT")),
  op("parse-count-zero-is-one", "parseItemSet", {}, json(itemSet([{ id: 3077, count: 0 }])), ctx("RIFT")),
  op("parse-count-string", "parseItemSet", {}, json(itemSet([{ id: 3077, count: "2" }])), ctx("RIFT")),
  op("parse-count-fraction", "parseItemSet", {}, json(itemSet([{ id: 3077, count: 2.5 }])), ctx("RIFT")),
  op("parse-count-negative", "parseItemSet", {}, json(itemSet([{ id: 3077, count: -1 }, { id: 3074 }])), ctx("RIFT")),
  op("parse-count-garbage", "parseItemSet", {}, json(itemSet([{ id: 3077, count: "x" }, { id: 3074 }])), ctx("RIFT")),
  op("parse-count-null-is-one", "parseItemSet", {}, json(itemSet([{ id: 3077, count: null }])), ctx("RIFT")),
  op("parse-id-string-with-zero-padding-misses", "parseItemSet", {}, json(itemSet([{ id: "03074" }, { id: 3003 }])), ctx("RIFT")),
  op("parse-id-float-integral", "parseItemSet", {}, '{"blocks":[{"items":[{"id":3074.0}]}]}', ctx("RIFT")),
  op("parse-id-fraction-misses", "parseItemSet", {}, json(itemSet([{ id: 3074.5 }, { id: 3003 }])), ctx("RIFT")),
  op("parse-id-missing", "parseItemSet", {}, json(itemSet([{ count: 2 }, { id: 3003 }])), ctx("RIFT")),
  op("parse-title-and-champions", "parseItemSet", {}, json(itemSet(ids(3074), { title: "Hydra rush", associatedChampions: [131, 429] })), ctx("RIFT")),
  op("parse-title-missing", "parseItemSet", {}, json({ blocks: [{ items: [{ id: 3074 }] }] }), ctx("RIFT")),
  op("parse-title-empty-string-is-null", "parseItemSet", {}, json(itemSet(ids(3074), { title: "" })), ctx("RIFT")),
  op("parse-champions-missing", "parseItemSet", {}, json({ title: "T", blocks: [{ items: [{ id: 3074 }] }] }), ctx("RIFT")),
  op("parse-champions-null", "parseItemSet", {}, json(itemSet(ids(3074), { associatedChampions: null })), ctx("RIFT")),
  op("parse-several-blocks", "parseItemSet", {}, json({ title: "T", blocks: [{ items: [{ id: 3077 }] }, { items: [{ id: 3074 }] }, {}] }), ctx("RIFT")),
  op("parse-array-of-sets", "parseItemSet", {},
    json([itemSet(ids(3077), { title: "First", associatedChampions: [1] }), itemSet(ids(3074), { title: "Second", associatedChampions: [2, 3] })]), ctx("RIFT")),
  op("parse-first-set-without-title-second-supplies", "parseItemSet", {},
    json([itemSet(ids(3077), { title: "" }), itemSet(ids(3074), { title: "Second" })]), ctx("RIFT")),
  op("parse-set-without-blocks-skipped", "parseItemSet", {},
    json([{ title: "Skipped", associatedChampions: [9], blocks: "no" }, itemSet(ids(3074), { title: "Used" })]), ctx("RIFT")),
  op("parse-null-set-in-array", "parseItemSet", {}, json([null, itemSet(ids(3074))]), ctx("RIFT")),
  op("parse-surrounding-double-quotes", "parseItemSet", {}, `"${json(itemSet(ids(3074)))}"`, ctx("RIFT")),
  op("parse-surrounding-single-quotes", "parseItemSet", {}, `''${json(itemSet(ids(3074)))}'`, ctx("RIFT")),
  op("parse-leading-quote-only", "parseItemSet", {}, `"${json(itemSet(ids(3074)))}`, ctx("RIFT")),
  op("parse-surrounding-whitespace", "parseItemSet", {}, `  \n${json(itemSet(ids(3074)))}\t `, ctx("RIFT")),
  op("parse-invalid-json", "parseItemSet", {}, "Ravenous Hydra\nTiamat", ctx("RIFT")),
  op("parse-empty-text", "parseItemSet", {}, "", ctx("RIFT")),
  op("parse-only-quotes", "parseItemSet", {}, "\"'\"", ctx("RIFT")),
  op("parse-json-number", "parseItemSet", {}, "5", ctx("RIFT")),
  op("parse-json-null", "parseItemSet", {}, "null", ctx("RIFT")),
  op("parse-json-string", "parseItemSet", {}, '"x"', ctx("RIFT")),
  op("parse-empty-array", "parseItemSet", {}, "[]", ctx("RIFT")),
  op("parse-empty-blocks", "parseItemSet", {}, json({ title: "T", blocks: [] }), ctx("RIFT")),
  op("parse-blocks-without-items", "parseItemSet", {}, json({ title: "T", blocks: [{}, { items: [] }] }), ctx("RIFT")),
  op("parse-no-legal-item-is-null", "parseItemSet", {}, json(itemSet(ids(999999, 1221))), ctx("RIFT")),
  op("parse-no-context", "parseItemSet", {}, json(itemSet(ids(3074))), null),
  op("parse-unknown-mode", "parseItemSet", {}, json(itemSet(ids(3074))), { mode: "UNKNOWN" }),
  op("parse-wrong-map", "parseItemSet", {}, json(itemSet(ids(3074))), ctx("RIFT", { mapId: 12 })),
  op("parse-normalized-queue-context", "parseItemSet", {}, json(itemSet(ids(3074, 3003))), { queueId: 420, gameMode: "CLASSIC", mapId: 11, assetVersion: V }),
  op("parse-asset-version-mismatch", "parseItemSet", {}, json(itemSet(ids(3074))), ctx("RIFT", { assetVersion: "16.19.1" })),
  op("parse-json-escapes-in-title", "parseItemSet", {}, json(itemSet(ids(3074), { title: "Ärger \"x\" \u00e9 \ud83d\ude00" })), ctx("RIFT")),
];

// --- matchItem --------------------------------------------------------------

const matchCases = [
  ...MODES.flatMap((mode) => {
    const lower = mode.toLowerCase();
    return [
      op(`match-name-${lower}`, "matchItem", {}, "Ravenous Hydra", ctx(mode)),
      op(`match-jade-id-never-bent-${lower}`, "matchItem", {}, "773074", ctx(mode)),
      op(`match-id-3074-${lower}`, "matchItem", {}, "3074", ctx(mode)),
      op(`match-id-223074-${lower}`, "matchItem", {}, "223074", ctx(mode)),
    ];
  }),
  op("match-name-lowercase", "matchItem", {}, "ravenous hydra", ctx("RIFT")),
  op("match-name-punctuation", "matchItem", {}, "Archangel's Staff", ctx("RIFT")),
  op("match-name-without-apostrophe", "matchItem", {}, "archangels staff", ctx("RIFT")),
  op("match-substring", "matchItem", {}, "hydra", ctx("RIFT")),
  op("match-line-contains-name", "matchItem", {}, "buy ravenous hydra now", ctx("RIFT")),
  op("match-shorter-name-wins-among-substrings", "matchItem", {}, "a", ctx("RIFT")),
  op("match-exact-beats-longer", "matchItem",
    { itemEdits: [set("3133.name", "Tiamat Plus")] }, "tiamat", ctx("RIFT")),
  op("match-id-with-spaces", "matchItem", {}, "  3074  ", ctx("RIFT")),
  op("match-id-zero-padded", "matchItem", {}, "0003074", ctx("RIFT")),
  op("match-id-with-inner-spaces", "matchItem", {}, "30 74", ctx("RIFT")),
  op("match-id-unknown", "matchItem", {}, "999999", ctx("RIFT")),
  op("match-id-huge", "matchItem", {}, "99999999999999999999", ctx("RIFT")),
  op("match-id-not-legal-in-mode", "matchItem", {}, "3074", ctx("ARENA")),
  op("match-id-recommendation-purpose-allows-transformation", "matchItem", {}, "3040", ctx("RIFT")),
  op("match-id-fullwidth-digits-are-no-id", "matchItem", {}, "３０７４", ctx("RIFT")),
  op("match-id-with-letters-is-a-name", "matchItem", {}, "3074x", ctx("RIFT")),
  op("match-no-match", "matchItem", {}, "zzzz", ctx("RIFT")),
  op("match-empty-line", "matchItem", {}, "", ctx("RIFT")),
  op("match-null-line", "matchItem", {}, null, ctx("RIFT")),
  op("match-whitespace-line", "matchItem", {}, "  \t ", ctx("RIFT")),
  op("match-only-stripped-chars", "matchItem", {}, "'-.", ctx("RIFT")),
  op("match-no-context", "matchItem", {}, "Ravenous Hydra", null),
  op("match-unknown-mode", "matchItem", {}, "Ravenous Hydra", { mode: "UNKNOWN" }),
  op("match-wrong-map", "matchItem", {}, "Ravenous Hydra", ctx("RIFT", { mapId: 12 })),
  op("match-normalized-queue-context", "matchItem", {}, "Ravenous Hydra", { queueId: 420, gameMode: "CLASSIC", mapId: 11, assetVersion: V }),
  op("match-asset-version-mismatch", "matchItem", {}, "Ravenous Hydra", ctx("RIFT", { assetVersion: "16.19.1" })),
  // Two legal items with one name stay unknown.
  op("match-ambiguous-name", "matchItem", { itemEdits: [{ path: "999", copyFrom: "3074" }] }, "Ravenous Hydra", ctx("RIFT")),
  op("match-ambiguous-substring", "matchItem", { itemEdits: [{ path: "999", copyFrom: "3074" }] }, "hydra", ctx("RIFT")),
  op("match-ambiguous-id-still-resolves", "matchItem", { itemEdits: [{ path: "999", copyFrom: "3074" }] }, "999", ctx("RIFT")),
  op("match-ambiguous-resolved-by-mode", "matchItem", { itemEdits: [{ path: "999", copyFrom: "3074" }, set("999.maps", { 12: true })] }, "Ravenous Hydra", ctx("RIFT")),
  op("match-ambiguous-not-resolved-in-shared-mode", "matchItem", { itemEdits: [{ path: "999", copyFrom: "3074" }, set("999.maps", { 12: true })] }, "Ravenous Hydra", ctx("ARAM")),
  op("match-same-name-in-two-names-differs-by-length", "matchItem",
    { itemEdits: [set("3133.name", "Ravenous Hydra Deluxe")] }, "Ravenous Hydra", ctx("RIFT")),
  op("match-ambiguous-longer-tie-still-unique-exact", "matchItem",
    { itemEdits: [set("3133.name", "Ravenous Hydra Deluxe"), set("3077.name", "Ravenous Hydra Deluxe")] }, "Ravenous Hydra", ctx("RIFT")),
  op("match-ambiguous-non-exact-tie", "matchItem",
    { itemEdits: [set("3133.name", "Mighty Hydra"), set("3077.name", "Mighty  hydra"), set("3074.name", "Zzz")] }, "hydra", ctx("RIFT")),
  // An item whose name normalizes to "" is contained in every line.
  op("match-empty-normalized-name-loses-to-exact", "matchItem", { itemEdits: [set("3133.name", "'.-")] }, "Ravenous Hydra", ctx("RIFT")),
  op("match-empty-normalized-name-matches-anything", "matchItem", { itemEdits: [set("3133.name", "'.-")] }, "zzzz", ctx("RIFT")),
  // name.length counts UTF-16 code units: an astral symbol is two, so these tie.
  op("match-length-counts-utf16-units", "matchItem",
    { itemEdits: [set("3133.name", "ab"), set("3077.name", "\u{1F600}")] }, "ab\u{1F600}", ctx("RIFT")),
  op("match-length-counts-utf16-units-shorter-wins", "matchItem",
    { itemEdits: [set("3133.name", "abc"), set("3077.name", "\u{1F600}")] }, "abc\u{1F600}", ctx("RIFT")),
  op("match-unicode-lowercase", "matchItem", { itemEdits: [set("3133.name", "ÄRGER")] }, "ärger", ctx("RIFT")),
];

export default {
  module: "items",
  scripts: [],
  cases: [...normalizeCases, ...matrixCases, ...availabilityCases, ...canPriceCases, ...searchCases, ...parseCases, ...matchCases],
};
