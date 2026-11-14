// Golden cases for the `assets_url` module of companion-core: the URL builders
// of ui/shared.js (iconUrl, itemIconUrl, champById, champIconUrl, abilityIconUrl,
// runeIconUrl, runeShardIconUrl, spellIconUrl) and the three profile builders of
// ui/profile-view.js:294-325 (profileIconUrl, profileIconFallbackUrl,
// profileBackgroundUrl).
//
// Case shape follows cases/items.mjs: fn "Date.__assetsUrlOracle", args
// [op, spec, ...rest]. The bridge installs the LolData state the spec describes
// and calls one builder, so every recorded result is the output of the running
// JS. `spec` carries exactly the fields the builders read:
//
//   version      LolData.version      (default null)
//   itemVersion  LolData.itemVersion  (default null)
//   metaVersion  LolData.metaVersion  (default null)
//   items        { id: { image, assetVersion } }
//   champs       { id: { slug, name, title, abilities } }
//   runes        { id: { icon } }
//   spells       { id: { img } }
//
// The profile builders are free functions of the classic-script scope, not
// LolData methods; the bridge routes their ops accordingly.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate, loadUi } from "../load-ui.mjs";

// shared.js is a const-global script with nothing at load time; profile-view.js
// registers two event listeners and a tab click handler at load time, so the
// oracle stubs the surfaces those touch and loads the real file afterwards.
const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");
const sandbox = loadUi(["shared.js"]);
sandbox.window = {
  __TAURI__: { event: { listen: () => {} }, core: { invoke: async () => null } },
};
sandbox.document = { querySelector: () => null };
vm.runInContext(readFileSync(join(UI_DIR, "profile-view.js"), "utf8"), sandbox, {
  filename: "ui/profile-view.js",
});

// LolData is a const-declared global of the context's lexical scope, not a
// sandbox property; resolve it the way cases/items.mjs does.
const LolData = vm.runInContext("LolData", sandbox);

// Installs the spec state. Ids stay string-keyed like every JS object; the
// Rust side parses them as integers.
function install(spec) {
  LolData.version = spec.version ?? null;
  LolData.itemVersion = spec.itemVersion ?? null;
  LolData.metaVersion = spec.metaVersion ?? null;
  LolData.items = spec.items ? table(spec.items) : null;
  LolData.champs = spec.champs ? table(spec.champs) : null;
  LolData.runes = spec.runes ? table(spec.runes) : null;
  LolData.spells = spec.spells ? table(spec.spells) : null;
}

function table(rows) {
  return Object.fromEntries(Object.entries(rows).map(([id, row]) => [String(id), row]));
}

FixedDate.__assetsUrlOracle = (op, spec, ...args) => {
  install(spec ?? {});
  if (op.startsWith("profile")) {
    // Free functions of the shared classic-script scope (ui/profile-view.js);
    // function declarations land on the context global the sandbox mirrors.
    return sandbox[op](...args);
  }
  return LolData[op](...args);
};

const op = (id, name, spec, ...args) => ({ id, fn: "Date.__assetsUrlOracle", args: [name, spec, ...args] });
const CDN = "https://ddragon.leagueoflegends.com";
const RAW = "https://raw.communitydragon.org";
const V = "16.18.1";

// One populated state. 3040 pins the per-item assetVersion override, 3133 the
// falsy-image guard, 1053 a row without assetVersion, 222 a champion whose row
// has no abilities (the preview mock's Garen), 15 the JADE-offset base.
const FULL = {
  version: V,
  itemVersion: V,
  metaVersion: V,
  items: {
    3074: { image: "3074.png", assetVersion: V },
    3040: { image: "3040.png", assetVersion: "16.17.1" },
    3133: { image: "" },
    1053: { image: "1053.png" },
  },
  champs: {
    131: { slug: "Diana", name: "Diana", title: "Scorn of the Moon", abilities: { Q: "DianaQ.png", W: "DianaW.png" } },
    15: { slug: "Sivir", name: "Sivir", title: "the Battle Mistress", abilities: {} },
    222: { slug: "Jinx", name: "Jinx", title: "the Loose Cannon" },
  },
  runes: { 8112: { icon: "perk-images/Styles/Domination/Electrocute/Electrocute.png" } },
  spells: { 14: { img: "SummonerIgnite.png" } },
};

// A champion whose display name and Data Dragon id differ.
const WUKONG = {
  version: V,
  champs: { 62: { slug: "MonkeyKing", name: "Wukong", title: "the Monkey King" } },
};

// Everything empty: the builders must all refuse.
const EMPTY = { version: null, itemVersion: null, metaVersion: null };

// --- iconUrl (the full item DB row; ui/shared.js:399) -----------------------

const iconCases = [
  op("icon-empty-state", "iconUrl", EMPTY, 3074),
  op("icon-loaded", "iconUrl", FULL, 3074),
  op("icon-item-asset-version-wins", "iconUrl", FULL, 3040),
  op("icon-falls-back-to-item-version", "iconUrl",
    { itemVersion: V, items: { 1053: { image: "1053.png" } } }, 1053),
  op("icon-falls-back-to-version", "iconUrl",
    { version: V, items: { 1053: { image: "1053.png" } } }, 1053),
  op("icon-empty-image-is-null", "iconUrl", FULL, 3133),
  op("icon-unknown-item", "iconUrl", FULL, 999999),
  op("icon-no-version", "iconUrl", { items: { 3074: { image: "3074.png" } } }, 3074),
];

// --- itemIconUrl (from the ID alone; ui/shared.js:429) ----------------------

const itemIconCases = [
  op("itemicon-by-id-alone", "itemIconUrl", FULL, 999999),
  op("itemicon-item-asset-version-wins", "itemIconUrl", FULL, 3040),
  op("itemicon-zero", "itemIconUrl", FULL, 0),
  op("itemicon-negative", "itemIconUrl", FULL, -1),
  op("itemicon-no-version", "itemIconUrl", EMPTY, 3074),
];

// --- champById (JADE offset; ui/shared.js:633) ------------------------------

const champByIdCases = [
  op("champ-by-id-direct", "champById", FULL, 131),
  op("champ-by-id-unknown", "champById", FULL, 999),
  op("champ-by-id-jade-offset", "champById", FULL, 60015),
  op("champ-by-id-jade-unknown-base", "champById", FULL, 60999),
  op("champ-by-id-below-offset", "champById", FULL, 59999),
  // The offset window is 60000..60999 inclusive: its last id still resolves,
  // the first id past it does not.
  op("champ-by-id-jade-window-end", "champById",
    { champs: { 999: { slug: "Edge", name: "Edge", title: "", abilities: {} } } }, 60999),
  op("champ-by-id-past-jade-window", "champById",
    { champs: { 1000: { slug: "Past", name: "Past", title: "", abilities: {} } } }, 61000),
  op("champ-by-id-zero", "champById", FULL, 0),
  op("champ-by-id-no-champs", "champById", EMPTY, 131),
];

// --- champIconUrl (ui/shared.js:643) ----------------------------------------

const champIconCases = [
  op("champicon-loaded", "champIconUrl", FULL, 131),
  op("champicon-unknown", "champIconUrl", FULL, 999),
  op("champicon-meta-version-wins", "champIconUrl",
    { version: "16.19.1", metaVersion: V, champs: { 131: { slug: "Diana" } } }, 131),
  op("champicon-falls-back-to-version", "champIconUrl",
    { version: V, champs: { 131: { slug: "Diana" } } }, 131),
  op("champicon-no-version", "champIconUrl", { champs: { 131: { slug: "Diana" } } }, 131),
];

// --- abilityIconUrl (ui/shared.js:654; both the id and the object path) -----

const abilityCases = [
  op("ability-by-id-lowercase-key", "abilityIconUrl", FULL, 131, "q"),
  op("ability-by-id-uppercase-key", "abilityIconUrl", FULL, 131, "W"),
  op("ability-by-id-missing-key", "abilityIconUrl", FULL, 131, "R"),
  op("ability-by-id-null-key", "abilityIconUrl", FULL, 131, null),
  op("ability-by-id-unknown-champ", "abilityIconUrl", FULL, 999, "q"),
  op("ability-by-id-no-abilities", "abilityIconUrl", FULL, 222, "q"),
  op("ability-object-path", "abilityIconUrl", FULL, { slug: "Jinx", abilities: { W: "JinxW.png" } }, "w"),
  op("ability-object-path-missing-key", "abilityIconUrl", FULL, { slug: "Jinx" }, "q"),
  op("ability-falls-back-to-version", "abilityIconUrl",
    { version: V, champs: { 131: { slug: "Diana", abilities: { Q: "DianaQ.png" } } } }, 131, "q"),
  op("ability-no-version", "abilityIconUrl",
    { champs: { 131: { slug: "Diana", abilities: { Q: "DianaQ.png" } } } }, 131, "q"),
];

// --- runeIconUrl (no version in the URL; ui/shared.js:665) ------------------

const runeCases = [
  op("rune-loaded", "runeIconUrl", FULL, 8112),
  op("rune-unknown", "runeIconUrl", FULL, 9999),
  op("rune-builds-without-any-version", "runeIconUrl",
    { runes: { 8112: { icon: "perk-images/Styles/Domination/Electrocute/Electrocute.png" } } }, 8112),
];

// --- runeShardIconUrl (static file map; ui/shared.js:672) -------------------

const SHARD_IDS = [5001, 5002, 5003, 5005, 5007, 5008, 5010, 5011, 5013];
const shardCases = [
  ...SHARD_IDS.map((id) => op(`shard-${id}`, "runeShardIconUrl", EMPTY, id)),
  op("shard-unknown", "runeShardIconUrl", FULL, 9999),
];

// --- spellIconUrl (ui/shared.js:679) ----------------------------------------

const spellCases = [
  op("spell-loaded", "spellIconUrl", FULL, 14),
  op("spell-unknown", "spellIconUrl", FULL, 21),
  op("spell-falls-back-to-version", "spellIconUrl",
    { version: V, spells: { 14: { img: "SummonerIgnite.png" } } }, 14),
  op("spell-no-version", "spellIconUrl", { spells: { 14: { img: "SummonerIgnite.png" } } }, 14),
];

// --- profileIconUrl / profileIconFallbackUrl (ui/profile-view.js:291) -------

const profileCases = [
  op("profileicon-loaded", "profileIconUrl", FULL, 3),
  op("profileicon-zero", "profileIconUrl", FULL, 0),
  op("profileicon-negative", "profileIconUrl", FULL, -1),
  op("profileicon-ignores-meta-version", "profileIconUrl", { metaVersion: V }, 3),
  op("profileicon-fallback", "profileIconFallbackUrl", EMPTY, 3),
  op("profileicon-fallback-zero", "profileIconFallbackUrl", FULL, 0),
];

// --- profileBackgroundUrl (splash by backgroundSkinId; ui/profile-view.js:318)

const splashCases = [
  op("splash-skin-zero", "profileBackgroundUrl", FULL, { backgroundSkinId: 222000 }),
  op("splash-skin-hundred", "profileBackgroundUrl", FULL, { backgroundSkinId: 131001 }),
  op("splash-unknown-champ", "profileBackgroundUrl", FULL, { backgroundSkinId: 999000 }),
  op("splash-id-zero", "profileBackgroundUrl", FULL, { backgroundSkinId: 0 }),
  op("splash-id-negative", "profileBackgroundUrl", FULL, { backgroundSkinId: -1 }),
  op("splash-no-champs", "profileBackgroundUrl", EMPTY, { backgroundSkinId: 222000 }),
  // Wukong's Data Dragon id is MonkeyKing: the file is named after the slug,
  // never after the display name (the other champions here have slug == name).
  op("splash-slug-differs-from-name", "profileBackgroundUrl", WUKONG, { backgroundSkinId: 62001 }),
  op("splash-slug-differs-from-name-base-skin", "profileBackgroundUrl", WUKONG, { backgroundSkinId: 62000 }),
];

export default {
  module: "assets_url",
  scripts: [],
  cases: [
    ...iconCases,
    ...itemIconCases,
    ...champByIdCases,
    ...champIconCases,
    ...abilityCases,
    ...runeCases,
    ...shardCases,
    ...spellCases,
    ...profileCases,
    ...splashCases,
  ],
};
