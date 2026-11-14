// Golden cases for the `relative_time` module of companion-core: `timeAgo` of
// ui/dom.js in every UI language.
//
// cases/format.mjs pins the English strings only, because its sandbox has no
// I18N and dom.js then falls back to "en". The rows of the ProBuilds card show
// their age in the language of the UI, so this module loads the real
// ui/i18n.js next to ui/dom.js and sets `uiLang_v1` per case: dom.js asks
// `I18N.getLang()`, builds `Intl.RelativeTimeFormat(lang, { numeric: "auto" })`
// with the ICU data of the running node, and for "fr" formats in English and
// baguettifies. The recorded strings are therefore exactly what that ICU
// answers; the Rust port rebuilds them from the golden (no `Intl` in Rust).
//
// The sandbox shares the pinned clock of the other modules (`FixedDate`), and
// the Rust tests replay every case with now = 1700000000000.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");

const store = {};
const sandbox = {
  window: {},
  console,
  Date: FixedDate,
  AppStorage: {
    getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
  },
};
vm.createContext(sandbox);
for (const file of ["i18n.js", "dom.js"]) {
  vm.runInContext(readFileSync(join(UI_DIR, file), "utf8"), sandbox, { filename: `ui/${file}` });
}

// Called inside run.mjs's sandbox as Date.__relativeTimeOracle: sets the UI
// language, then runs the real timeAgo(ts) of dom.js.
FixedDate.__relativeTimeOracle = (lang, ts) => {
  store.uiLang_v1 = lang;
  sandbox.__timeAgoArg = ts;
  return vm.runInContext("timeAgo(globalThis.__timeAgoArg)", sandbox, {
    filename: "oracle:timeAgo",
  });
};

const NOW = 1700000000000;
const SEC = 1000;
const MIN = 60 * SEC;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

// [label, offset from now in ms]; negative offsets are the past.
const OFFSETS = [
  ["sub-second-ago", -500],
  ["0s", 0],
  ["1s-ago", -1 * SEC],
  ["2s-ago", -2 * SEC],
  ["5s-ago", -5 * SEC],
  ["59s-ago", -59 * SEC],
  ["1min-ago", -MIN],
  ["2min-ago", -2 * MIN],
  ["5min-ago", -5 * MIN],
  ["21min-ago", -21 * MIN],
  ["59min-ago", -59 * MIN],
  ["1h-ago", -HOUR],
  ["2h-ago", -2 * HOUR],
  ["5h-ago", -5 * HOUR],
  ["23h-ago", -23 * HOUR],
  ["1d-ago", -DAY],
  ["2d-ago", -2 * DAY],
  ["3d-ago", -3 * DAY],
  ["7d-ago", -7 * DAY],
  ["21d-ago", -21 * DAY],
  ["100d-ago", -100 * DAY],
  ["999d-ago", -999 * DAY],
  ["1000d-ago", -1000 * DAY],
  ["1234d-ago", -1234 * DAY],
  ["9999d-ago", -9999 * DAY],
  ["10000d-ago", -10000 * DAY],
  ["123456d-ago", -123456 * DAY],
  // A future timestamp always lands in the seconds bucket (dom.js quirk).
  ["sub-second-ahead", 500],
  ["1s-ahead", 1 * SEC],
  ["2s-ahead", 2 * SEC],
  ["30s-ahead", 30 * SEC],
  ["120s-ahead", 2 * MIN],
  ["3600s-ahead", HOUR],
  ["86400s-ahead", DAY],
  ["1000000s-ahead", 1_000_000 * SEC],
  ["2000000s-ahead", 2_000_000 * SEC],
];

const LANGS = ["en", "de", "es", "ko", "fr"];

export default {
  module: "relative_time",
  scripts: [],
  cases: LANGS.flatMap((lang) =>
    OFFSETS.map(([label, offset]) => ({
      id: `${lang}-${label}`,
      fn: "Date.__relativeTimeOracle",
      args: [lang, NOW + offset],
    })),
  ),
};
