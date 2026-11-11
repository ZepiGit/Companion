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
  ],
};
