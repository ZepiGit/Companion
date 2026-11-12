// Golden cases for the `i18n` module of companion-core (the I18N global of
// ui/i18n.js). Case format follows cases/minimap.mjs, with the sandbox
// difference documented here.
//
// ui/i18n.js itself loads cleanly in the shared loadUi() sandbox, but a case
// cannot drive it there: I18N.t() reads the language from
// AppStorage("uiLang_v1") through the sandbox-internal store, and the const
// global is invisible to the host. Like cases/minimap.mjs, this module
// therefore runs the real script in its own sandbox — shaped like the loadUi
// one (same stubs, same pinned FixedDate) plus a host-reachable AppStorage
// store — and dispatches through the shared FixedDate class. scripts stays
// empty so run.mjs's loadUi call is a no-op. The pinned clock is irrelevant
// to i18n but keeps the oracle sandbox family identical.
//
// Bridge ops (tests/i18n.rs dispatches on them):
//   ["t", key, lang]     I18N.t for one key under one language; null lang
//                        removes uiLang_v1 first, the default-English path
//   ["baguettify", text] the Easter-Egg transform
//   ["keyCount"]         the real DICT size (captured before the synthetic
//                        fixtures), pinned by the Rust count test
//
// The real DICT has no entry missing a language (all 1020 keys carry
// en/de/es/ko — verified at export time), so the lang -> en fallback of `t`
// cannot be exercised on real data alone. Two synthetic entries are added to
// THIS sandbox's DICT only — never written to ui/i18n.js or the export — to
// pin the fallback: one entry with en only, one with an explicit null
// translation.
//
// Coverage (ticket 19): 60 keys x 5 languages (the ten format/placeholder
// keys plus an even spread over the sorted catalog), an unknown key under
// every language, the two synthetic entries, direct baguettify cases with
// the ECMAScript \s edge characters, and the DICT size.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_I18N = join(CASES_DIR, "..", "..", "..", "ui", "i18n.js");

// Own sandbox; the store mirrors the loadUi AppStorage stub but stays
// reachable so the bridge can switch the language per case.
const store = {};
const sandbox = {
  AppStorage: {
    getItem: (k) => (Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null),
    setItem: (k, v) => {
      store[k] = String(v);
    },
    removeItem: (k) => {
      delete store[k];
    },
  },
  navigator: { language: "en_US" },
  fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
  setTimeout: () => 0,
  clearTimeout: () => {},
  console,
  Date: FixedDate,
};
vm.createContext(sandbox);
vm.runInContext(readFileSync(UI_I18N, "utf8"), sandbox, { filename: "ui/i18n.js" });

// The real DICT size, captured before the synthetic fixtures below join the
// sandbox DICT: the count test pins the export against exactly this number.
const realKeyCount = vm.runInContext("Object.keys(I18N.DICT).length", sandbox, {
  filename: "oracle:i18n-count",
});

// Synthetic fallback fixtures, this sandbox only (see header).
vm.runInContext(
  'I18N.DICT["oracle.onlyEn"] = { en: "Fallback works" };' +
    'I18N.DICT["oracle.nullDe"] = { en: "English only", de: null, es: "Solo inglés", ko: "영어만" };',
  sandbox,
  { filename: "oracle:i18n-fixtures" },
);

const i18n = vm.runInContext("I18N", sandbox, { filename: "oracle:i18n" });

// Host-side bridge: called inside run.mjs's sandbox as Date.__i18nOracle and
// executes the real I18N methods in the sandbox above. Language switching
// writes the same storage key the language selector uses.
FixedDate.__i18nOracle = (op, ...args) => {
  if (op === "t") {
    const [key, lang] = args;
    if (lang == null) delete store.uiLang_v1;
    else store.uiLang_v1 = lang;
    return i18n.t(key);
  }
  if (op === "baguettify") return i18n.baguettify(args[0]);
  if (op === "keyCount") return realKeyCount;
  throw new Error(`unknown i18n oracle op: ${op}`);
};

// 60 keys: the format keys with parameters ({n}/{total}), then an even spread
// over the sorted catalog so every key family is sampled.
const PLACEHOLDER_KEYS = [
  "settings.search.matchCount",
  "tiers.expand",
  "items.pickRate",
  "items.buyRate",
  "settings.search.placeholder",
  "trends.stale",
  "champions.customize",
  "loadingView.unknownName",
  "relic.reason.unknown",
  "overlay.augments.pickRate",
];
const dictKeys = Object.keys(i18n.DICT).sort();
const sample = [...new Set(PLACEHOLDER_KEYS)];
for (let i = 0; sample.length < 60 && i < dictKeys.length; i += 1) {
  const picked = dictKeys[Math.floor((i * dictKeys.length) / 60)];
  if (!sample.includes(picked)) sample.push(picked);
}

// The selector order of I18N.LANGS, including the fr Easter Egg.
const langs = i18n.LANGS.map((l) => l.code);

const cases = [];
const t = (key, lang) =>
  cases.push({ id: `t-${key}-${lang ?? "unset"}`, fn: "Date.__i18nOracle", args: ["t", key, lang] });
const baguettify = (id, text) =>
  cases.push({ id, fn: "Date.__i18nOracle", args: ["baguettify", text] });

for (const key of sample) {
  for (const lang of langs) t(key, lang);
}
// An unknown key records the key-itself fallback under every language and
// with the language unset.
for (const lang of [...langs, null]) t("oracle.no.such.key", lang);
// The synthetic entries pin the missing-language fallback (de/es/ko fall to
// en) and the fr transform over the en base.
for (const lang of langs) t("oracle.onlyEn", lang);
t("oracle.nullDe", "de");
t("oracle.nullDe", "fr");

// baguettify keeps whitespace runs and replaces every non-whitespace token;
// U+FEFF is JS whitespace, U+0085 is not — the quirk context.rs pins too.
baguettify("baguettify-plain", "Win rate over time");
baguettify("baguettify-multi-space", "  double  spaced ");
baguettify("baguettify-tabs-newlines", "a\tb\nc");
baguettify("baguettify-nbsp", "Blade\u00A0of\u00A0Ruins");
baguettify("baguettify-feff", "\uFEFFleading");
baguettify("baguettify-nel", "\u0085nel");
baguettify("baguettify-empty", "");
baguettify("baguettify-korean", "순위 없음");

// The Rust count test pins the embedded catalog against this number.
cases.push({ id: "dict-key-count", fn: "Date.__i18nOracle", args: ["keyCount"] });

export default {
  module: "i18n",
  scripts: [],
  cases,
};
