// Golden cases for the `context` module of companion-core (the LolData helpers
// of ui/shared.js). Each case records fn(args) as plain JSON; `fn` is a dotted
// path resolved inside the vm context (const globals included), `project` is
// an optional host-side mapping of the raw result to plain JSON (for Map, Set,
// undefined). Args must stay JSON literals: undefined there would be dropped
// by JSON.stringify and shift the golden record.
//
// normalize is the shared name key for items and champions; the cases pin the
// full contract: case folding, the stripped class ['’\s\-.] (including the
// ECMAScript \s quirks such as U+00A0/U+FEFF in, U+0085 out) and the empty
// string. At least eight cases are the porting contract (ticket 10).
//
// normalizeRole and normalizeContext are the ticket-11 additions. The
// normalizeRole cases pin the alias table (BOT/BOTTOM = ADC, UTILITY =
// SUPPORT, MIDDLE = MID), the champ-select lowercase spellings ("top",
// "jungle", … — the values ui/main.js passes), trim plus case folding, the
// String(value || "") null path and the unknown pass-through ("AUTO", which
// ui/trends.js feeds in). The normalizeContext cases turn every entry of
// src-tauri/src/fixtures/mode-context.json into one case — the same inputs
// the backend fixture test reads — so the golden file pins the full JS output
// where the fixture only pins a field subset; plus the two augmentMode inputs
// of the shared.test.mjs contract test ("ARAM" stays null, "KIWI" becomes
// "mayhem") and the `input = {}` default parameter.
//
// shared.js runs in the shared loadUi() sandbox: it is a const-global script
// that runs nothing at load time, so no window stub is needed (unlike
// minimap-geometry.js in cases/minimap.mjs).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const MODE_CONTEXT = JSON.parse(
  readFileSync(
    join(CASES_DIR, "..", "..", "..", "src-tauri", "src", "fixtures", "mode-context.json"),
    "utf8",
  ),
);

// One case per fixture entry, in file order; the id keeps the 1-based line
// position so a red --check names the entry.
const fixtureCases = MODE_CONTEXT.map((entry, index) => ({
  id: `fixture-${String(index + 1).padStart(2, "0")}`,
  fn: "LolData.normalizeContext",
  args: [entry.input],
}));

export default {
  module: "context",
  scripts: ["shared.js"],
  cases: [
    { id: "plain-lowercase", fn: "LolData.normalize", args: ["Goredrinker"] },
    { id: "upper-and-space", fn: "LolData.normalize", args: ["BLADE OF THE RUINED KING"] },
    { id: "mixed-case-and-space", fn: "LolData.normalize", args: ["Blade of The Ruined King"] },
    { id: "apostrophe", fn: "LolData.normalize", args: ["Berserker's Greaves"] },
    { id: "right-single-quote", fn: "LolData.normalize", args: ["Wit’s End"] },
    { id: "hyphen", fn: "LolData.normalize", args: ["Infinity-Edge"] },
    { id: "period", fn: "LolData.normalize", args: ["Kraken Slayer."] },
    { id: "umlauts-mixed-case", fn: "LolData.normalize", args: ["ÄÖÜ äöü ß STRASSE"] },
    { id: "empty-string", fn: "LolData.normalize", args: [""] },
    { id: "only-stripped", fn: "LolData.normalize", args: ["  '-.\t "] },
    { id: "tabs-and-newlines", fn: "LolData.normalize", args: ["Youmuu's\n\tGhostblade"] },
    { id: "non-breaking-space", fn: "LolData.normalize", args: ["Blade\u00A0of\u00A0Ruins"] },

    { id: "role-alias-bot", fn: "LolData.normalizeRole", args: ["BOT"] },
    { id: "role-alias-bottom", fn: "LolData.normalizeRole", args: ["BOTTOM"] },
    { id: "role-alias-utility", fn: "LolData.normalizeRole", args: ["UTILITY"] },
    { id: "role-alias-middle", fn: "LolData.normalizeRole", args: ["MIDDLE"] },
    { id: "role-canonical-top", fn: "LolData.normalizeRole", args: ["TOP"] },
    { id: "role-canonical-jungle", fn: "LolData.normalizeRole", args: ["JUNGLE"] },
    { id: "role-canonical-mid", fn: "LolData.normalizeRole", args: ["MID"] },
    { id: "role-canonical-adc", fn: "LolData.normalizeRole", args: ["ADC"] },
    { id: "role-canonical-support", fn: "LolData.normalizeRole", args: ["SUPPORT"] },
    { id: "role-champ-select-top", fn: "LolData.normalizeRole", args: ["top"] },
    { id: "role-champ-select-jungle", fn: "LolData.normalizeRole", args: ["jungle"] },
    { id: "role-champ-select-middle", fn: "LolData.normalizeRole", args: ["middle"] },
    { id: "role-champ-select-bottom", fn: "LolData.normalizeRole", args: ["bottom"] },
    { id: "role-champ-select-utility", fn: "LolData.normalizeRole", args: ["utility"] },
    { id: "role-trims-and-folds", fn: "LolData.normalizeRole", args: ["  Bottom "] },
    { id: "role-empty-string", fn: "LolData.normalizeRole", args: [""] },
    { id: "role-null-input", fn: "LolData.normalizeRole", args: [null] },
    { id: "role-unknown-passes-through", fn: "LolData.normalizeRole", args: ["AUTO"] },

    ...fixtureCases,
    { id: "augment-aram-null", fn: "LolData.normalizeContext", args: [{ gameMode: "ARAM" }] },
    { id: "augment-kiwi-mayhem", fn: "LolData.normalizeContext", args: [{ gameMode: "KIWI" }] },
    { id: "no-input-default", fn: "LolData.normalizeContext", args: [] },
  ],
};
