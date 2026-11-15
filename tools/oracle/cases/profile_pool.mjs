// Golden cases for the `profile_pool` module of companion-core: the champion
// pool sub-tab of the profile (`championPoolView` and `championPoolDetail` of
// ui/profile-view.js) with its rows, its expanded detail panels and the builds
// shortcut.
//
// The real scripts run in a jsdom window (cases/_profile_window.mjs) under the
// real English i18n, with the preview fixtures that stand in for
// `get_profile_stats` and `get_profile` (tools/preview/fixtures.js is a
// browser IIFE, see cases/profile_payloads.mjs). The projections below turn
// the DOM into the fields the Rust view model carries; the texts are the real
// translations, so the Rust side compares them through its own `t`.
//
// Ops (the first argument of `Date.__profilePoolOracle`):
//   view     the pool of `stats` for the profile `profile`, with the rows of
//            `expand` clicked open in that order, projected from the DOM
//   toggle   the same, then the row of `toggle` clicked again (closes it),
//            to record the expanded state of both clicks
//   builds   the builds shortcut of one open row: what it selects and which
//            tab it opens
//   keys     Enter, Space and a repeated Enter on a row

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";
import { makeProfileWindow, ORACLE_NOW_MS, projectCard, projectImg, text, VERSION } from "./_profile_window.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");

const fixtureSandbox = { window: {}, console, Date: FixedDate };
vm.createContext(fixtureSandbox);
vm.runInContext(readFileSync(join(UI_DIR, "..", "tools", "preview", "fixtures.js"), "utf8"), fixtureSandbox, {
  filename: "tools/preview/fixtures.js",
});
const FIXTURES = fixtureSandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;
const plain = (value) => JSON.parse(JSON.stringify(value));

const CHAMPS = {
  15: { slug: "Sivir", name: "Sivir" },
  40: { slug: "Janna", name: "Janna" },
  51: { slug: "Caitlyn", name: "Caitlyn" },
  62: { slug: "MonkeyKing", name: "Wukong" },
  103: { slug: "Ahri", name: "Ahri" },
  222: { slug: "Jinx", name: "Jinx" },
};

function windowFor(spec) {
  return makeProfileWindow({ lang: spec.lang ?? "en", champs: spec.catalog === undefined ? CHAMPS : spec.catalog });
}

function mount(win, spec) {
  win.run(`displayedProfileData = ${JSON.stringify(spec.profile ?? null)};`);
  const host = win.document.getElementById("host");
  host.appendChild(win.run(`championPoolView(${JSON.stringify(spec.stats ?? null)})`));
  return host;
}

function projectDetail(panel) {
  const head = panel.querySelector(".cp-head");
  const mastery = panel.querySelector(".cp-mastery");
  const wrBox = panel.querySelector(".cp-wr");
  const statsBox = panel.querySelector(".cp-stats");
  const matchesBox = panel.querySelector(".cp-matches");
  const builds = panel.querySelector(".cp-builds-btn");
  return {
    id: panel.id,
    hidden: panel.hidden,
    head: head ? {
      mastery: mastery ? { text: mastery.textContent, title: mastery.title } : null,
      wr: wrBox ? {
        value: { cls: wrBox.querySelector(".cp-wr-value").className, text: text(wrBox.querySelector(".cp-wr-value")) },
        fill: { cls: wrBox.querySelector(".cp-wr-fill").className, width: wrBox.querySelector(".cp-wr-fill").style.width },
        record: text(wrBox.querySelector(".cp-wr-record")),
      } : null,
    } : null,
    statsLabel: text(statsBox.querySelector(".cp-stat-label")),
    stats: [...statsBox.querySelectorAll(".cp-stat")].map((item) => ({
      value: text(item.querySelector("b")),
      label: text(item.querySelector("small")),
    })),
    matchesLabel: text(matchesBox.querySelector(".cp-stat-label")),
    matches: [...matchesBox.querySelectorAll(".cp-match")].map((item) => ({
      cls: item.className,
      result: text(item.querySelector(".cp-match-result")),
      queue: text(item.querySelector(".cp-match-queue")),
      kda: text(item.querySelector(".cp-match-kda")),
      when: text(item.querySelector(".cp-match-when")),
      title: item.title,
    })),
    empty: text(matchesBox.querySelector(".cp-match-empty")),
    builds: { text: builds.textContent, aria: builds.getAttribute("aria-label"), type: builds.type },
  };
}

function projectPool(host) {
  const card = host.querySelector(":scope > .state-card");
  if (card) return { state: projectCard(card), rows: [] };
  const rows = [...host.querySelectorAll(".champ-pool-entry")].map((entry) => {
    const row = entry.querySelector(".champ-pool-row");
    const detail = entry.querySelector(".champ-pool-detail");
    const value = row.querySelector(".side-value");
    const wr = value.querySelector(".side-wr");
    const record = value.querySelector(".side-record");
    return {
      id: row.id,
      cls: row.className,
      tabindex: row.getAttribute("tabindex"),
      role: row.getAttribute("role"),
      expanded: row.getAttribute("aria-expanded"),
      controls: row.getAttribute("aria-controls"),
      title: row.title,
      icon: projectImg(row.querySelector(".side-champ-icon")),
      name: text(row.querySelector(".champ-perf-name")),
      detail: text(row.querySelector(".champ-perf-kda")),
      wr: wr ? { cls: wr.className, text: wr.textContent } : null,
      record: { cls: record.className, text: record.textContent },
      caret: { text: text(value.querySelector(".champ-pool-caret")), hidden: value.querySelector(".champ-pool-caret").getAttribute("aria-hidden") },
      panel: detail ? projectDetail(detail) : null,
    };
  });
  return {
    state: null,
    wrap: host.querySelector(".champ-pool").className,
    rows,
  };
}

const click = (win, selector) => win.document.querySelector(selector).dispatchEvent(new win.MouseEvent("click", { bubbles: true }));

Date.__profilePoolOracle = (op, spec) => {
  // The catalog the cases run against (and the pinned clock), for the Rust side.
  if (op === "catalog") return { version: VERSION, champs: CHAMPS, nowMs: ORACLE_NOW_MS };
  const win = windowFor(spec);
  const host = mount(win, spec);
  switch (op) {
    case "view":
      for (const id of spec.expand ?? []) click(win, `#champ-pool-row-${id}`);
      return projectPool(host);
    case "toggle": {
      for (const id of spec.expand ?? []) click(win, `#champ-pool-row-${id}`);
      const afterOpen = projectPool(host);
      click(win, `#champ-pool-row-${spec.toggle}`);
      return { afterOpen, afterClose: projectPool(host) };
    }
    case "builds": {
      click(win, `#champ-pool-row-${spec.row}`);
      const button = win.document.querySelector(`#champ-pool-detail-${spec.row} .cp-builds-btn`);
      button.dispatchEvent(new win.MouseEvent("click", { bubbles: true }));
      return {
        selected: plain(win.__selected),
        switched: plain(win.__switched),
        expanded: win.document.querySelector(`#champ-pool-row-${spec.row}`).getAttribute("aria-expanded"),
      };
    }
    case "keys": {
      const row = win.document.querySelector(`#champ-pool-row-${spec.row}`);
      const state = () => row.getAttribute("aria-expanded");
      const press = (key, repeat = false) => {
        const event = new win.KeyboardEvent("keydown", { key, repeat, bubbles: true, cancelable: true });
        row.dispatchEvent(event);
        return { state: state(), prevented: event.defaultPrevented };
      };
      return [press("Enter"), press(" "), press("Enter", true), press("a"), press("Enter")];
    }
    default:
      throw new Error(`profile_pool oracle: unknown op ${op}`);
  }
};

const c = (id, op, spec) => ({ id, fn: "Date.__profilePoolOracle", args: [op, spec] });

const stats = plain(FIXTURES.profileStats);
const profile = plain(FIXTURES.ownProfile);
const NOW = 1700000000000;
const ago = (ms) => NOW - ms;
const HOUR = 3600_000;

const row = (over = {}) => ({
  championId: 222, games: 10, wins: 6, resultGames: 10, kdaGames: 10, kills: 7.5, deaths: 3.2, assists: 8.1,
  kda: 4.88, csGames: 10, damageGames: 10, goldGames: 10, csPerMin: 7.4, damagePerMin: 812.3, goldPerMin: 402.8,
  ...over,
});
const game = (over = {}) => ({
  gameId: 1, championId: 222, queueId: 420, gameMode: "CLASSIC", win: true, kills: 8, deaths: 2, assists: 9,
  createdAt: ago(2 * HOUR), ...over,
});

export default {
  module: "profile_pool",
  scripts: [],
  cases: [
    c("catalog", "catalog", {}),
    c("fixture-stats", "view", { stats, profile }),
    c("fixture-stats-open-all", "view", { stats, profile, expand: [222, 15, 40, 51] }),
    c("fixture-stats-toggle", "toggle", { stats, profile, expand: [222], toggle: 222 }),
    c("fixture-stats-de", "view", { stats, profile, lang: "de", expand: [222] }),
    c("fixture-stats-ko", "view", { stats, profile, lang: "ko", expand: [15] }),
    c("empty-no-stats", "view", { stats: null, profile }),
    c("empty-stats-without-rows", "view", { stats: {}, profile }),
    c("empty-rows-without-games", "view", { stats: { championPerformance: [row({ games: 0 }), row({ championId: 15, games: "x" }), row({ championId: 40, games: null })] }, profile }),
    c("games-zero-filtered-others-kept", "view", { stats: { championPerformance: [row({ games: 0 }), row({ championId: 15, games: 4, wins: 1 })] }, profile }),
    c("row-complete", "view", { stats: { championPerformance: [row()] }, profile }),
    c("row-complete-open", "view", { stats: { championPerformance: [row()] }, profile, expand: [222] }),
    c("row-wins-null", "view", { stats: { championPerformance: [row({ wins: null, resultGames: 7 })] }, profile, expand: [222] }),
    c("row-wr-neutral-50", "view", { stats: { championPerformance: [row({ wins: 5 })] }, profile, expand: [222] }),
    c("row-wr-good-55", "view", { stats: { championPerformance: [row({ games: 20, wins: 11 })] }, profile, expand: [222] }),
    c("row-wr-bad-45", "view", { stats: { championPerformance: [row({ games: 20, wins: 9 })] }, profile, expand: [222] }),
    c("row-wr-54-neutral", "view", { stats: { championPerformance: [row({ games: 100, wins: 54 })] }, profile, expand: [222] }),
    c("row-wr-46-neutral", "view", { stats: { championPerformance: [row({ games: 100, wins: 46 })] }, profile, expand: [222] }),
    c("row-wins-over-games", "view", { stats: { championPerformance: [row({ wins: 11 })] }, profile, expand: [222] }),
    c("row-no-kda-fields", "view", { stats: { championPerformance: [{ championId: 222, games: 3, wins: 2, resultGames: 3, kdaGames: 0, csGames: 0, damageGames: 0, goldGames: 0 }] }, profile, expand: [222] }),
    c("row-kda-from-totals", "view", { stats: { championPerformance: [row({ kda: undefined, kills: 20, deaths: 5, assists: 10, kdaGames: 4 })] }, profile, expand: [222] }),
    c("row-kda-zero-deaths", "view", { stats: { championPerformance: [row({ kda: undefined, kills: 6, deaths: 0, assists: 2 })] }, profile, expand: [222] }),
    c("row-kda-partial-sample", "view", { stats: { championPerformance: [row({ kdaGames: 6, csGames: 3, damageGames: 9, goldGames: 1 })] }, profile, expand: [222] }),
    c("row-kda-full-sample-no-suffix", "view", { stats: { championPerformance: [row({ kdaGames: 10, csGames: 10, damageGames: 10 })] }, profile, expand: [222] }),
    c("row-negative-values-unknown", "view", { stats: { championPerformance: [row({ kda: -1, kills: -4, csPerMin: -2, damagePerMin: -3, goldPerMin: -5 })] }, profile, expand: [222] }),
    c("row-rates-rounding", "view", { stats: { championPerformance: [row({ csPerMin: 7.449, damagePerMin: 812.5, goldPerMin: 402.49 })] }, profile, expand: [222] }),
    c("row-rates-zero-measured", "view", { stats: { championPerformance: [row({ csPerMin: 0, damagePerMin: 0, goldPerMin: 0 })] }, profile, expand: [222] }),
    c("row-unknown-champion", "view", { stats: { championPerformance: [row({ championId: 9999 })] }, profile, expand: [9999] }),
    c("row-no-catalog", "view", { stats: { championPerformance: [row()] }, profile, catalog: {}, expand: [222] }),
    c("row-jade-offset-champion", "view", { stats: { championPerformance: [row({ championId: 60015 })] }, profile, expand: [60015] }),
    c("order-kept-as-sent", "view", { stats: { championPerformance: [row({ championId: 15, games: 3, wins: 1 }), row({ championId: 222, games: 9 }), row({ championId: 40, games: 3, wins: 2 })] }, profile }),
    c("mastery-found", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, mastery: [{ championId: 222, level: 7, points: 121000 }] }, expand: [222] }),
    c("mastery-level-missing", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, mastery: [{ championId: 222, points: 5 }] }, expand: [222] }),
    c("mastery-points-compact", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, mastery: [{ championId: 222, level: 5, points: 1250000 }] }, expand: [222] }),
    c("mastery-points-compact-de", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, mastery: [{ championId: 222, level: 5, points: 1250000 }] }, lang: "de", expand: [222] }),
    c("mastery-other-champion", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, mastery: [{ championId: 15, level: 7, points: 9 }] }, expand: [222] }),
    c("mastery-absent-profile", "view", { stats: { championPerformance: [row()] }, profile: null, expand: [222] }),
    c("head-absent-without-mastery-and-wr", "view", { stats: { championPerformance: [row({ wins: null })] }, profile: { ...profile, mastery: [] }, expand: [222] }),
    c("matches-five-newest", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: Array.from({ length: 8 }, (_, i) => game({ gameId: i, kills: i, createdAt: ago((i + 1) * HOUR) })) }, expand: [222] }),
    c("matches-fixture-jinx", "view", { stats, profile, expand: [222] }),
    c("matches-fixture-sivir", "view", { stats, profile, expand: [15] }),
    c("matches-none", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ championId: 15 })] }, expand: [222] }),
    c("matches-profile-without-matches", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: undefined }, expand: [222] }),
    c("matches-excluded-queues", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [1700, 1710, 1740, 2400, 3270, 420].map((queueId, i) => game({ gameId: i, queueId })) }, expand: [222] }),
    c("matches-excluded-modes", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: ["CHERRY", " arena ", "KIWI", "MAYHEM", "ARAM_MAYHEM", "CLASSIC"].map((gameMode, i) => game({ gameId: i, gameMode })) }, expand: [222] }),
    c("matches-result-unknown", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ win: null }), game({ gameId: 2, win: "yes" }), game({ gameId: 3, win: false })] }, expand: [222] }),
    c("matches-kda-unknown", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ kills: null, deaths: -1, assists: undefined }), game({ gameId: 2, kills: 0, deaths: 0, assists: 0 })] }, expand: [222] }),
    c("matches-queue-labels", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [[420, "CLASSIC"], [440, "CLASSIC"], [450, "ARAM"], [400, "CLASSIC"], [900, "URF"], [480, "SWIFTPLAY"], [null, "CLASSIC"], [null, "ARAM"], [null, "weird"]].map(([queueId, gameMode], i) => game({ gameId: i, queueId, gameMode })).slice(0, 5) }, expand: [222] }),
    c("matches-queue-labels-more", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [[480, "SWIFTPLAY"], [null, "CLASSIC"], [null, "ARAM"], [null, "weird"], [430, "CLASSIC"]].map(([queueId, gameMode], i) => game({ gameId: i, queueId, gameMode })) }, expand: [222] }),
    c("matches-when-unknown", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ createdAt: null }), game({ gameId: 2, createdAt: 0 }), game({ gameId: 3, createdAt: -5 }), game({ gameId: 4, createdAt: ago(30 * 1000) }), game({ gameId: 5, createdAt: ago(3 * 24 * HOUR) })] }, expand: [222] }),
    c("matches-when-de", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ createdAt: ago(5 * 60 * 1000) }), game({ gameId: 2, createdAt: ago(26 * HOUR) })] }, lang: "de", expand: [222] }),
    c("matches-arena-placement-excluded-by-queue", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ queueId: 1700, gameMode: "CHERRY", placement: 2 }), game({ gameId: 2, queueId: 420, gameMode: "CHERRY", placement: 3 })] }, expand: [222] }),
    c("matches-arena-placement-kept", "view", { stats: { championPerformance: [row()] }, profile: { ...profile, matches: [game({ queueId: null, gameMode: "CLASSIC", placement: 2 })] }, expand: [222] }),
    c("two-open-at-once", "view", { stats, profile, expand: [222, 15] }),
    c("toggle-closes", "toggle", { stats, profile, expand: [222, 15], toggle: 222 }),
    // The case of ui/tests/profile-data.test.mjs: one aggregate per champion, the recent games across
    // the eligible queues only, an unknown result and a null CS rate shown as unknown.
    c("node-pool-aggregate", "view", {
      catalog: { 103: { slug: "Ahri", name: "Ahri" }, 950: { slug: "Naafiri", name: "Naafiri" } },
      stats: { championPerformance: [
        { championId: 103, games: 5, wins: null, kdaGames: 1, kda: 2, kills: 1, deaths: 1, assists: 1, csPerMin: null },
        { championId: 950, games: 1, wins: 0, kdaGames: 0 },
      ] },
      profile: { mastery: [], matches: [
        ...[1700, 1710, 1740, 2400, 3270].map((queueId) => ({ queueId, gameMode: "CLASSIC" })),
        ...["CHERRY", "ARENA", "KIWI", "MAYHEM", " aram_mayhem "].map((gameMode) => ({ queueId: 420, gameMode })),
        { championId: 950, queueId: 420 },
        ...[420, 440, 400, 450, 900].map((queueId, i) => ({ championId: 103, queueId, kills: i + 1, deaths: 1, assists: 1 })),
      ].map((m) => (m.championId ? m : { ...m, championId: 103, kills: 99, deaths: 1, assists: 1 })) },
      expand: [103, 950],
    }),
    c("builds-shortcut", "builds", { stats, profile, row: 222 }),
    c("builds-shortcut-unknown-name", "builds", { stats: { championPerformance: [row({ championId: 9999 })] }, profile, row: 9999 }),
    c("keys-enter-space-repeat", "keys", { stats, profile, row: 222 }),
  ],
};
