// Golden cases for the `overlay_timeline` module of companion-core: the
// objective, death and inhibitor timeline (`#timers`) of ui/overlay.js, which
// merges the rows of ui/minimap-timers.js and ui/inhibitor-timers.js and lays
// them out on the axis. The bridge is shared with `overlay_timeline_gates`
// (see _timeline.mjs); here the two group decisions are given, so the model is
// pinned without the shell's gates.

import "./_timeline.mjs";

const call = (id, spec) => ({ id, fn: "Date.__timelineOracle", args: [spec] });

// The context of the w2 inhibitor fixture of tools/preview/fixtures.js.
const LIVE = {
  inGame: true, mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, mapNumber: 11,
  mapTerrain: "Default", gameId: 42, sessionKey: "lcd:42:1", gameTime: 900, team: "ORDER",
  players: [], events: [], hud: { gameForeground: true }, observedAtUnixMs: 1,
};
const live = (extra = {}) => ({ ...LIVE, ...extra });
const aram = (extra = {}) => live({ mapId: 12, mapNumber: 12, gameMode: "ARAM", queueId: 450, ...extra });
const kiwi = (extra = {}) => aram({ gameMode: "KIWI", queueId: 2400, ...extra });

const drake = (time, dragon = "Infernal", killerTeam = "ORDER", extra = {}) =>
  ({ id: 1, name: "DragonKill", time, dragon, inhib: "", killerTeam, inhibTeam: null, inhibLane: null, ...extra });
const baron = (time, extra = {}) =>
  ({ id: 2, name: "BaronKill", time, dragon: "", inhib: "", killerTeam: "CHAOS", inhibTeam: null, inhibLane: null, ...extra });
const kill = (team, lane, time, extra = {}) =>
  ({ id: 3, name: "InhibKilled", time, dragon: "", inhib: "Barracks", killerTeam: null, inhibTeam: team, inhibLane: lane, ...extra });
const respawn = (team, lane, time, extra = {}) => kill(team, lane, time, { name: "InhibRespawned", ...extra });
const dead = (champion, team, respawnIn) => ({ champion, team, respawn: respawnIn });

// At gameTime 900: ORDER bot has 0:50 left, CHAOS top 1:40, ORDER mid is back
// (respawned at 600), CHAOS mid was killed and came back at the same moment.
const SR_INHIBITORS = [
  kill("ORDER", "mid", 300), respawn("ORDER", "mid", 600),
  kill("ORDER", "bot", 650), kill("CHAOS", "top", 700),
  kill("CHAOS", "mid", 800), respawn("CHAOS", "mid", 800),
];

const both = { timers: true, inhibitors: true };
const render = (id, lives, extra = {}) =>
  call(id, { lives: Array.isArray(lives) ? lives : [lives], ...both, ...extra });

export default {
  module: "overlay_timeline",
  scripts: [],
  cases: [
    // Nothing to show.
    render("empty-events-hide-the-axis", live()),
    render("not-in-game", live({ inGame: false, events: [drake(850)] })),
    render("live-null", null),
    render("live-empty-object", {}),
    render("in-game-1-is-truthy-for-the-timers", live({ inGame: 1, events: [drake(850)] })),
    render("in-game-string-is-truthy-for-the-timers", live({ inGame: "yes", events: [drake(850)] })),
    render("in-game-0-is-falsy", live({ inGame: 0, events: [drake(850)] })),
    render("expired-dragon", live({ events: [drake(500)] })),
    render("expired-baron", live({ events: [baron(500)] })),

    // The modes of the timeline.
    ...["CLASSIC", "ARAM", "KIWI"].map((gameMode) =>
      render(`mode-${gameMode}-shows-rows`, live({ gameMode, events: [drake(850)] }))),
    ...["SWIFTPLAY", "CHERRY", "URF", "TUTORIAL", "", null].map((gameMode) =>
      render(`mode-${String(gameMode) || "empty"}-hides-the-panel`, live({ gameMode, events: [drake(850)] }))),
    render("mode-missing-hides-the-panel", live({ gameMode: undefined, events: [drake(850)] })),

    // Objective rows: quiet below the event threshold, a row at 30 s and below.
    render("dragon-quiet", live({ events: [drake(850)] })),
    render("dragon-and-baron-quiet", live({ events: [drake(850), baron(900)] })),
    render("dragon-soon", live({ events: [drake(630)] })),
    render("dragon-exactly-30-s-is-an-event", live({ events: [drake(630)], gameTime: 900 })),
    render("dragon-31-s-is-quiet", live({ events: [drake(631)], gameTime: 900 })),
    render("dragon-one-second-left", live({ events: [drake(601)] })),
    render("dragon-elder-360", live({ events: [drake(700, "Elder")] })),
    render("dragon-latest-wins", live({ events: [drake(500), drake(840), drake(700)] })),
    render("dragon-fraction-ceils", live({ gameTime: 900.4, events: [drake(850)] })),
    render("baron-soon", live({ events: [baron(570)] })),
    render("baron-at-the-horizon-top", live({ events: [baron(900)] })),
    render("baron-just-killed-sits-at-the-top", live({ gameTime: 900, events: [baron(900)] })),
    render("objectives-soon-sort-by-remaining-time", live({ events: [baron(560), drake(640)] })),
    render("objectives-soon-both-stack-from-the-bottom", live({ events: [drake(620), baron(590)] })),
    render("future-and-junk-events-are-ignored", live({ events: [
      baron(901), { name: "DragonKill", time: null, dragon: "Fire" }, null, 5, "x",
      { name: "BaronKill", time: -1 }, { name: "BaronKill", time: "500" }, { name: "JungleKill", time: 850 },
    ] })),

    // Death rows.
    render("death-ally", live({ players: [dead("Ahri", "ORDER", 12)] })),
    render("death-enemy", live({ players: [dead("Zed", "CHAOS", 25)] })),
    render("death-without-own-team-has-no-class", live({ team: undefined, players: [dead("Zed", "CHAOS", 25)] })),
    render("death-with-empty-team-has-no-class", live({ team: "", players: [dead("Zed", "CHAOS", 25)] })),
    render("deaths-sorted-by-remaining-time", live({ players: [
      dead("Ahri", "ORDER", 10), dead("Zed", "CHAOS", 25), dead("Jinx", "ORDER", 0), dead("Lux", "CHAOS", null),
      dead("Garen", "ORDER", 14.2), dead("Ekko", "CHAOS", 30),
    ] })),
    render("deaths-equal-respawn-keep-the-roster-order", live({ players: [
      dead("Zed", "CHAOS", 20), dead("Ahri", "ORDER", 20), dead("Lux", "CHAOS", 20),
    ] })),
    render("deaths-fractions-ceil", live({ players: [dead("Ahri", "ORDER", 14.2), dead("Zed", "CHAOS", 59.01), dead("Lux", "CHAOS", 0.2)] })),
    render("death-champion-missing-is-a-question-mark", live({ players: [{ team: "ORDER", respawn: 9 }, { champion: "", team: "CHAOS", respawn: 8 }] })),
    render("death-beyond-the-horizon-clamps-to-the-top", live({ players: [dead("Ahri", "ORDER", 400), dead("Zed", "CHAOS", 380)] })),
    render("death-exactly-at-the-horizon", live({ players: [dead("Ahri", "ORDER", 360)] })),
    // Beyond the horizon the rows pile up at the top edge (the JS clamps y at 0).
    render("deaths-all-at-the-top-overlap", live({ players: [
      dead("A", "ORDER", 400), dead("B", "ORDER", 399), dead("C", "CHAOS", 398), dead("D", "CHAOS", 397), dead("E", "CHAOS", 396),
    ] })),
    render("death-non-object-players-are-skipped", live({ players: [5, "x", dead("Ahri", "ORDER", 10)] })),
    render("death-with-objective-and-inhibitor", live({
      events: [drake(850), ...SR_INHIBITORS],
      players: [dead("Ahri", "ORDER", 10), dead("Zed", "CHAOS", 45)],
    })),
    render("death-row-beside-a-quiet-objective", live({ events: [baron(800)], players: [dead("Zed", "CHAOS", 25)] })),

    // Inhibitor rows.
    render("inhibitors-sr", live({ events: SR_INHIBITORS })),
    render("inhibitors-sr-with-dragon", live({ events: [...SR_INHIBITORS, drake(850)] })),
    render("inhibitor-soon-is-a-row", live({ events: [kill("CHAOS", "bot", 620)] })),
    render("inhibitor-exactly-30-s-is-an-event", live({ events: [kill("CHAOS", "bot", 630)] })),
    render("inhibitor-31-s-is-quiet", live({ events: [kill("CHAOS", "bot", 631)] })),
    render("inhibitor-expires-at-300-s", live({ events: [kill("CHAOS", "bot", 600)] })),
    render("inhibitor-one-second-before-expiry", live({ events: [kill("CHAOS", "bot", 601)] })),
    render("inhibitor-just-killed-is-300-s", live({ events: [kill("ORDER", "top", 900)] })),
    render("inhibitor-respawn-ends-the-row", live({ events: [kill("ORDER", "bot", 650), respawn("ORDER", "bot", 700)] })),
    render("inhibitor-later-kill-restarts-the-row", live({ events: [kill("ORDER", "bot", 650), respawn("ORDER", "bot", 700), kill("ORDER", "bot", 850)] })),
    render("inhibitors-all-six", live({ events: [
      kill("ORDER", "top", 740), kill("ORDER", "mid", 760), kill("ORDER", "bot", 780),
      kill("CHAOS", "top", 800), kill("CHAOS", "mid", 820), kill("CHAOS", "bot", 840),
    ] })),
    render("inhibitors-all-six-soon-stack", live({ events: [
      kill("ORDER", "top", 620), kill("ORDER", "mid", 625), kill("ORDER", "bot", 630),
      kill("CHAOS", "top", 635), kill("CHAOS", "mid", 640), kill("CHAOS", "bot", 645),
    ] })),
    render("inhibitors-aram-mid-only", aram({ events: [kill("CHAOS", "mid", 700), kill("ORDER", "top", 700), kill("ORDER", "mid", 760)] })),
    render("inhibitors-kiwi-mid", kiwi({ events: [kill("CHAOS", "mid", 700)] })),
    render("inhibitors-raw-without-normalised-fields", live({ events: SR_INHIBITORS.map((e) => ({ ...e, inhibTeam: null, inhibLane: null })) })),
    render("inhibitor-junk-events-are-ignored", live({ events: [
      kill("ORDER", "bot", 650), null, 5, kill("ORDER", "bot", "700"), kill("NOPE", "bot", 700), kill("ORDER", "middle", 700),
      { name: "InhibKilled", time: 700 },
    ] })),

    // The evidence gates of the inhibitor group (each one alone).
    ...[
      ["map-number-missing", { mapNumber: undefined }],
      ["map-number-null", { mapNumber: null }],
      ["map-number-string", { mapNumber: "11" }],
      ["map-number-other-map", { mapNumber: 12 }],
      ["map-id-differs", { mapId: 12 }],
      ["map-id-missing", { mapId: undefined }],
      ["terrain-not-default", { mapTerrain: "Other" }],
      ["terrain-null", { mapTerrain: null }],
      ["mode-swiftplay", { gameMode: "SWIFTPLAY" }],
      ["queue-unknown", { queueId: 1700 }],
      ["queue-missing", { queueId: undefined }],
      ["session-key-empty", { sessionKey: "" }],
      ["session-key-missing", { sessionKey: undefined }],
      ["session-key-number", { sessionKey: 5 }],
      ["game-id-zero", { gameId: 0 }],
      ["game-id-negative", { gameId: -3 }],
      ["game-id-missing", { gameId: undefined }],
      ["game-id-fraction", { gameId: 4.5 }],
      ["game-id-string", { gameId: "42" }],
      ["not-in-foreground", { hud: { gameForeground: false } }],
      ["foreground-string", { hud: { gameForeground: "true" } }],
      ["no-hud", { hud: undefined }],
    ].map(([name, change]) =>
      render(`gate-${name}-hides-the-inhibitors-and-keeps-the-dragon`, live({ events: [...SR_INHIBITORS, drake(850)], ...change }))),
    render("gate-game-time-negative-hides-everything", live({ gameTime: -1, events: [...SR_INHIBITORS, drake(850)], players: [dead("Zed", "CHAOS", 25)] })),
    render("gate-game-time-missing-hides-everything", live({ gameTime: undefined, events: [...SR_INHIBITORS, drake(850)] })),
    render("gate-aram-needs-map-number-12", aram({ mapNumber: 11, events: [kill("CHAOS", "mid", 700)] })),
    render("gate-aram-queue-unknown", aram({ queueId: 420, events: [kill("CHAOS", "mid", 700)] })),
    render("gate-aram-terrain-not-default", aram({ mapTerrain: "Other", events: [kill("CHAOS", "mid", 700)] })),
    render("gate-in-game-true-is-strict-for-inhibitors", live({ inGame: 1, events: [...SR_INHIBITORS, drake(850)] })),
    render("gate-clock-runs-backwards", [live({ gameTime: 900, events: [...SR_INHIBITORS, drake(850)] }), live({ gameTime: 899, events: [...SR_INHIBITORS, drake(850)] })]),
    render("gate-clock-runs-backwards-recovers-on-the-next-tick", [
      live({ gameTime: 900, events: SR_INHIBITORS }), live({ gameTime: 899, events: SR_INHIBITORS }), live({ gameTime: 900, events: SR_INHIBITORS }),
    ]),
    render("gate-clock-same-time-is-not-backwards", [live({ gameTime: 900, events: SR_INHIBITORS }), live({ gameTime: 900, events: SR_INHIBITORS })]),
    render("gate-clock-in-another-session-is-not-backwards", [
      live({ gameTime: 900, events: SR_INHIBITORS }), live({ gameTime: 100, sessionKey: "lcd:43:2", events: SR_INHIBITORS }),
    ]),
    render("gate-clock-after-a-non-game-payload", [live({ gameTime: 900 }), { inGame: false }, live({ gameTime: 100, events: [kill("ORDER", "bot", 0)] })]),
    render("gate-clock-previous-without-a-time", [{ ...live(), gameTime: undefined }, live({ gameTime: 100, events: [kill("ORDER", "bot", 0)] })]),
    render("gate-clock-session-keys-of-equal-number", [
      live({ gameTime: 900, sessionKey: 7, events: SR_INHIBITORS }), live({ gameTime: 899, sessionKey: 7, events: SR_INHIBITORS }),
    ]),
    render("gate-clock-session-keys-both-missing", [
      live({ gameTime: 900, sessionKey: undefined, events: SR_INHIBITORS }), live({ gameTime: 899, sessionKey: undefined, events: SR_INHIBITORS }),
    ]),

    // The two groups on their own.
    render("group-timers-only", live({ events: [...SR_INHIBITORS, drake(850)], players: [dead("Zed", "CHAOS", 25)] }), { inhibitors: false }),
    render("group-inhibitors-only", live({ events: [...SR_INHIBITORS, drake(850)], players: [dead("Zed", "CHAOS", 25)] }), { timers: false }),
    render("group-both-off", live({ events: [...SR_INHIBITORS, drake(850)], players: [dead("Zed", "CHAOS", 25)] }), { timers: false, inhibitors: false }),
    render("group-timers-only-without-timer-rows-hides", live({ events: SR_INHIBITORS }), { inhibitors: false }),
    render("group-inhibitors-only-without-inhibitor-rows-hides", live({ events: [drake(850)] }), { timers: false }),
    render("group-inhibitors-only-keeps-no-deaths", live({ events: SR_INHIBITORS, players: [dead("Zed", "CHAOS", 25)] }), { timers: false }),

    // The axis follows the window height.
    ...[360, 540, 720, 900, 1080, 1200, 1440, 2160].map((innerHeight) =>
      render(`height-${innerHeight}`, live({
        events: [drake(850), baron(900), ...SR_INHIBITORS, kill("ORDER", "top", 620)],
        players: [dead("Ahri", "ORDER", 10), dead("Zed", "CHAOS", 45), dead("Lux", "CHAOS", 200)],
      }), { innerHeight })),
    render("height-1-px-takes-the-minimums", live({ events: [drake(630)] }), { innerHeight: 1 }),
    render("height-half-way-rounds-up", live({ events: [drake(630), baron(580)] }), { innerHeight: 1040 }),

    // A later tick takes the in-place path; the result matches a fresh render.
    render("in-place-second-tick", [live({ gameTime: 900, events: [drake(850), kill("ORDER", "bot", 650)] }), live({ gameTime: 901, events: [drake(850), kill("ORDER", "bot", 650)] })]),
    render("in-place-event-opens-a-row", [live({ gameTime: 899, events: [drake(630)] }), live({ gameTime: 900, events: [drake(630)] })]),
    render("in-place-row-count-changes", [live({ gameTime: 900, players: [dead("Ahri", "ORDER", 10)] }), live({ gameTime: 901, players: [dead("Ahri", "ORDER", 9), dead("Zed", "CHAOS", 20)] })]),
    render("in-place-all-gone", [live({ gameTime: 900, events: [drake(850)] }), live({ gameTime: 901, events: [] })]),

    // The labels follow the UI language, and the quiet text is upper-cased.
    ...["en", "de", "es", "ko"].map((lang) =>
      render(`language-${lang}-inhibitor-labels`, live({ events: SR_INHIBITORS }), { store: { uiLang_v1: lang } })),
    render("language-regional-code-reads-as-english", live({ events: SR_INHIBITORS }), { store: { uiLang_v1: "de_DE" } }),
    render("language-es-soon-row", live({ events: [kill("CHAOS", "bot", 620)] }), { store: { uiLang_v1: "es" } }),
    render("language-de-quiet-text-is-upper-case", live({ events: [kill("CHAOS", "top", 700)] }), { store: { uiLang_v1: "de" } }),
  ],
};
