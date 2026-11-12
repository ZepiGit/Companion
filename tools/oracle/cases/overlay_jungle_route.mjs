// Golden cases for the `overlay_jungle_route` module of companion-core (the
// pure side of the static jungle route, ui/jungle-route.js).
//
// jungle-route.js assigns window.JungleRoute inside an IIFE, so the shared
// loadUi() sandbox (which has no window) cannot see it. Like cases/minimap.mjs
// this module loads the real script into its own sandbox { window: {} }.
// scripts stays empty so run.mjs's loadUi call is a no-op. The controller
// (create/observe), the renderer and the DOM stay with ticket 34; the oracle
// records only the pure functions the porting map names: admitLive,
// validateResponse, computePoints, plus the camp locator table, the marker
// geometry and the clock format those functions feed.
//
// The pure functions are closures of the IIFE, so the oracle bridge is appended
// to the script source and runs in that same scope. The frozen public API
// (window.JungleRoute) is not touched. Every case calls the real functions.
// args[0] names the function, args[1..] are its inputs. The Rust test
// dispatches on args[0].

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const SOURCE = readFileSync(join(CASES_DIR, "..", "..", "..", "ui", "jungle-route.js"), "utf8");

// Inserted before the IIFE closes, so the bridge shares the closures' scope.
// The assignment to window.JungleRoute above it stays exactly as shipped.
const BRIDGE = `
  Date.__jungleRouteOracle = function (name) {
    const args = Array.prototype.slice.call(arguments, 1);
    if (name === "admitLive") return admitLive(args[0], args[1]);
    if (name === "validateResponse") return validateResponse(args[0]);
    if (name === "computePoints") return computePoints(args[0], args[1], args[2], args[3]);
    if (name === "campLocators") return CAMP_LOCATORS;
    if (name === "formatClock") return formatClock(args[0]);
    if (name === "markerMetrics") return markerMetrics(args[0], args[1]);
    throw new Error("unknown jungle route oracle function " + name);
  };
  // Marker geometry of buildMarkers, without the DOM: radii, fonts, line width,
  // ring box and the two colours. Ticket 34 draws these numbers.
  function markerMetrics(steps, scaleBase) {
    const S = 0.0031 * scaleBase;
    const radii = steps.map((_, i) => Math.max(7, 13 * S * (i === 0 ? 1 : 0.9)));
    const fonts = steps.map((_, i) => Math.max(10, 16 * S * (i === 0 ? 1 : 0.9)));
    const ringR = radii[0] + 5 * S;
    return {
      S: S, radii: radii, fonts: fonts, strokeWidth: 3.5 * S,
      colors: steps.map((_, i) => (i === 0 ? ORANGE : WHITE)),
      ring: { radius: ringR, size: 2 * ringR + 2, scale0: radii[0] / ringR },
    };
  }
`;

const CLOSE = "})();";
const closeAt = SOURCE.lastIndexOf(CLOSE);
if (closeAt < 0) throw new Error("jungle-route.js: IIFE-Ende nicht gefunden");
const sandbox = { window: {}, console, Date };
vm.createContext(sandbox);
vm.runInContext(
  `${SOURCE.slice(0, closeAt)}\n${BRIDGE}\n${SOURCE.slice(closeAt)}`,
  sandbox,
  { filename: "ui/jungle-route.js" },
);

const ORACLE = "Date.__jungleRouteOracle";

const player = (extra = {}) => ({
  key: "Me#EUW", isMe: true, championKey: "LeeSin", team: "ORDER", position: "JUNGLE",
  spells: ["SummonerFlash", "SummonerSmite"], ...extra,
});
const live = (extra = {}, me = {}) => ({
  inGame: true, sessionKey: "lcd:42:1", gameTime: 100, mode: "RIFT", mapNumber: 11, mapId: 11,
  observedAtUnixMs: 1_800_000_000_000, events: [],
  players: [player(me), { key: "Enemy#EUW", isMe: false, championKey: "Diana", team: "CHAOS", spells: ["SummonerSmite", "SummonerFlash"] }],
  hud: { gameClientRectPx: { x: 0, y: 0, width: 1920, height: 1080 }, gameForeground: true },
  ...extra,
});

const LEE_BLUE = [{ campId: 4, expectedTime: 105 }, { campId: 3, expectedTime: 119 }, { campId: 13, expectedTime: 152 }];
const ok = (steps, fetchedAtUnixMs = 1_700_000_000_000) => ({ status: "ok", source: "blitz-junglePaths", fetchedAtUnixMs, steps });

const admit = (id, snapshot, needObserved) => ({ id, fn: ORACLE, args: ["admitLive", snapshot, needObserved] });
const validate = (id, response) => ({ id, fn: ORACLE, args: ["validateResponse", response] });

const cases = [
  admit("admit-lee-blue", live(), true),
  admit("admit-red-side", live({}, { team: "CHAOS" }), true),
  admit("admit-smite-first-slot", live({}, { spells: ["SummonerSmite", "SummonerFlash"] }), true),
  admit("admit-smite-avatar", live({}, { spells: ["SummonerSmiteAvatarOffensive", "SummonerFlash"] }), true),
  admit("admit-smite-ganker", live({}, { spells: ["SummonerFlash", "SummonerSmitePlayerGanker"] }), true),
  admit("admit-top-position", live({}, { position: "TOP" }), true),
  admit("admit-empty-position", live({}, { position: "" }), true),
  admit("admit-no-position", live({}, { position: undefined }), true),
  admit("admit-mode-aram-still-map11", live({ mode: "ARAM" }), true),
  admit("admit-no-events", live({ events: undefined }), true),
  admit("admit-null-events", live({ events: null }), true),
  admit("admit-unrelated-event", live({ events: [{ name: "GameStart" }] }), true),
  admit("admit-non-object-event", live({ events: [null, 5, "x"] }), true),
  admit("admit-renderer-skips-observed", live({ observedAtUnixMs: undefined }), false),

  admit("admit-reject-not-ingame", live({ inGame: false }), true),
  admit("admit-reject-ingame-string", live({ inGame: "true" }), true),
  admit("admit-reject-empty-session", live({ sessionKey: "" }), true),
  admit("admit-reject-number-session", live({ sessionKey: 42 }), true),
  admit("admit-reject-negative-game-time", live({ gameTime: -1 }), true),
  admit("admit-reject-string-game-time", live({ gameTime: "100" }), true),
  admit("admit-reject-nan-game-time", live({ gameTime: NaN }), true),
  admit("admit-reject-map-number-null", live({ mapNumber: null }), true),
  admit("admit-reject-map-number-string", live({ mapNumber: "11" }), true),
  admit("admit-reject-map-id-string", live({ mapId: "11" }), true),
  admit("admit-reject-map-12", live({ mapNumber: 12, mapId: 12 }), true),
  admit("admit-reject-map-mismatch", live({ mapNumber: 11, mapId: 12 }), true),
  admit("admit-reject-mode-stands-in", live({ mapNumber: null, mapId: null, mode: "RIFT" }), true),
  admit("admit-reject-game-end", live({ events: [{ name: "GameStart" }, { name: "GameEnd" }] }), true),
  admit("admit-reject-events-object", live({ events: {} }), true),
  admit("admit-reject-players-object", live({ players: {} }), true),
  admit("admit-reject-no-isme", live({}, { isMe: false }), true),
  admit("admit-reject-isme-string", live({}, { isMe: "true" }), true),
  admit("admit-reject-two-isme", { ...live(), players: [player(), { ...player(), key: "Twin#EUW" }] }, true),
  admit("admit-reject-empty-player-key", live({}, { key: "" }), true),
  admit("admit-reject-missing-player-key", live({}, { key: undefined }), true),
  admit("admit-reject-empty-champion", live({}, { championKey: "" }), true),
  admit("admit-reject-null-champion", live({}, { championKey: null }), true),
  admit("admit-reject-spaced-champion", live({}, { championKey: "Lee Sin" }), true),
  admit("admit-reject-apostrophe-champion", live({}, { championKey: "Kha'Zix" }), true),
  admit("admit-reject-long-champion", live({}, { championKey: "A".repeat(65) }), true),
  admit("admit-reject-number-champion", live({}, { championKey: 64 }), true),
  admit("admit-accept-64-char-champion", live({}, { championKey: "A".repeat(64) }), true),
  admit("admit-reject-empty-team", live({}, { team: "" }), true),
  admit("admit-reject-neutral-team", live({}, { team: "NEUTRAL" }), true),
  admit("admit-reject-lowercase-team", live({}, { team: "order" }), true),
  admit("admit-reject-smite-on-enemy-only", live({}, { spells: ["SummonerFlash", "SummonerHeal"] }), true),
  admit("admit-reject-lowercase-smite", live({}, { spells: ["summonersmite", "SummonerFlash"] }), true),
  admit("admit-reject-display-name", live({}, { spells: ["Smite", "Strafen"] }), true),
  admit("admit-reject-numeric-spell", live({}, { spells: [11, 4] }), true),
  admit("admit-reject-spells-string", live({}, { spells: "SummonerSmite" }), true),
  admit("admit-reject-three-spells", live({}, { spells: ["SummonerSmite", "SummonerFlash", "SummonerHeal"] }), true),
  admit("admit-reject-one-spell", live({}, { spells: ["SummonerSmite"] }), true),
  admit("admit-reject-null-spells", live({}, { spells: [null, null] }), true),
  admit("admit-reject-no-observed", live({ observedAtUnixMs: undefined }), true),
  admit("admit-reject-string-observed", live({ observedAtUnixMs: "1800000000000" }), true),
  admit("admit-reject-infinity-observed", live({ observedAtUnixMs: Infinity }), true),
  admit("admit-reject-null", null, true),
  admit("admit-reject-array", [], true),

  validate("validate-ok", ok(LEE_BLUE)),
  validate("validate-six-steps", ok([[1, 90], [2, 120], [3, 150], [4, 180], [5, 210], [13, 240]].map(([campId, expectedTime]) => ({ campId, expectedTime })))),
  validate("validate-unavailable-keeps-time", { status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: 1_700_000_000_000, steps: [] }),
  validate("validate-unavailable-null-time", { status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: null, steps: [] }),
  validate("validate-unavailable-bad-time", { status: "unavailable", source: "blitz-junglePaths", fetchedAtUnixMs: 1.5, steps: [] }),
  validate("validate-empty-steps", ok([])),
  validate("validate-null-steps", ok(null)),
  validate("validate-unknown-camp", ok([{ campId: 6, expectedTime: 90 }])),
  validate("validate-absent-camp-12", ok([{ campId: 12, expectedTime: 90 }])),
  validate("validate-string-camp", ok([{ campId: "4", expectedTime: 90 }])),
  validate("validate-fractional-camp", ok([{ campId: 4.5, expectedTime: 90 }])),
  validate("validate-negative-time", ok([{ campId: 4, expectedTime: -1 }])),
  validate("validate-zero-time", ok([{ campId: 4, expectedTime: 0 }])),
  validate("validate-missing-time", ok([{ campId: 4 }])),
  validate("validate-one-bad-step", ok([{ campId: 4, expectedTime: 90 }, { campId: 99, expectedTime: 100 }])),
  validate("validate-no-fetch-time", ok(LEE_BLUE, null)),
  validate("validate-fractional-fetch-time", ok(LEE_BLUE, 1.5)),
  validate("validate-unrepresentable-fetch-time", ok(LEE_BLUE, 8_640_000_000_000_001)),
  validate("validate-max-date", ok(LEE_BLUE, 8_640_000_000_000_000)),
  validate("validate-negative-fetch-time", ok(LEE_BLUE, -1)),
  validate("validate-foreign-source", { ...ok(LEE_BLUE), source: "other" }),
  validate("validate-unknown-status", { ...ok(LEE_BLUE), status: "stale" }),
  validate("validate-null", null),
  validate("validate-string", "route"),
  validate("validate-array", []),
  validate("validate-extra-step-fields", ok([{ campId: 4, expectedTime: 90, note: "ignored" }])),

  { id: "camp-locators", fn: ORACLE, args: ["campLocators"] },

  { id: "points-world-formula", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 1520, y: 680, width: 380, height: 380 }, anchors: {} },
    live({ hud: { gameClientRectPx: { x: 40, y: 25 } } }),
    { x: 0, y: 0, scale: 1 }] },
  { id: "points-dpi-and-negative-origin", fn: ORACLE, args: ["computePoints",
    [{ campId: 4, expectedTime: 90 }],
    { physical: { x: 0, y: 0, width: 280, height: 280 }, anchors: {} },
    live({ hud: { gameClientRectPx: { x: -1880, y: -275 } } }),
    { x: -1920, y: -300, scale: 1.5 }] },
  { id: "points-anchor-wins", fn: ORACLE, args: ["computePoints",
    [{ campId: 4, expectedTime: 105 }, { campId: 3, expectedTime: 119 }],
    { physical: { x: 1500, y: 700, width: 300, height: 320 }, anchors: { "jungle:OrderRedBuff1": { x: 0.25, y: 0.75 } } },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }),
    { x: 10, y: 20, scale: 1.5 }] },
  { id: "points-anchor-boundary", fn: ORACLE, args: ["computePoints",
    [{ campId: 4, expectedTime: 90 }],
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": { x: 0, y: 1 } } },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }),
    { x: 0, y: 0, scale: 1 }] },
  { id: "points-anchor-outside", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": { x: 2, y: 0.5 } } },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-anchor-nan", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": { x: NaN, y: 0.5 } } },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-anchor-not-object", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: { "jungle:OrderRedBuff1": 3 } },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-overflow", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 1.7e308, y: 0, width: 1.7e308, height: 300 }, anchors: {} },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-zero-width", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 0, y: 0, width: 0, height: 300 }, anchors: {} },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-nan-physical", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: NaN, y: 0, width: 300, height: 300 }, anchors: {} },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-no-physical", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { anchors: {} }, live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-no-client", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: {} },
    live({ hud: {} }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-no-hud", fn: ORACLE, args: ["computePoints", LEE_BLUE,
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: {} },
    live({ hud: null }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-null-geometry", fn: ORACLE, args: ["computePoints", LEE_BLUE, null,
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-anchors-null", fn: ORACLE, args: ["computePoints",
    [{ campId: 4, expectedTime: 90 }],
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: null },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },
  { id: "points-empty-steps", fn: ORACLE, args: ["computePoints", [],
    { physical: { x: 0, y: 0, width: 300, height: 300 }, anchors: {} },
    live({ hud: { gameClientRectPx: { x: 0, y: 0 } } }), { x: 0, y: 0, scale: 1 }] },

  { id: "clock-zero", fn: ORACLE, args: ["formatClock", 0] },
  { id: "clock-exact-minute", fn: ORACLE, args: ["formatClock", 60] },
  { id: "clock-ceil", fn: ORACLE, args: ["formatClock", 104.1] },
  { id: "clock-exact-second", fn: ORACLE, args: ["formatClock", 119] },
  { id: "clock-pad", fn: ORACLE, args: ["formatClock", 65] },
  { id: "clock-over-hour", fn: ORACLE, args: ["formatClock", 3661.2] },

  { id: "markers-large", fn: ORACLE, args: ["markerMetrics", LEE_BLUE, 300] },
  { id: "markers-small-clamps", fn: ORACLE, args: ["markerMetrics", LEE_BLUE, 100] },
  { id: "markers-single-step", fn: ORACLE, args: ["markerMetrics", [{ campId: 14, expectedTime: 100 }], 300] },
];

export default { module: "overlay_jungle_route", scripts: [], cases };
