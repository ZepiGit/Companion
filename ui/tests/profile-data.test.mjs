import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { JSDOM } from "jsdom";

// Runs the production scripts instead of copied formulas or source-text assertions.
function profileDom(t) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>", {
    runScripts: "outside-only", url: "https://tauri.localhost/",
  });
  t.after(() => dom.window.close());
  const values = new Map();
  dom.window.AppStorage = {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, value),
    removeItem: (key) => values.delete(key),
  };
  dom.window.__TAURI__ = { event: { listen: async () => () => {} } };
  dom.window.invoke = async () => null;
  const context = dom.getInternalVMContext();
  for (const file of ["dom.js", "i18n.js", "shared.js", "profile-view.js"]) {
    vm.runInContext(readFileSync(new URL(`../${file}`, import.meta.url), "utf8"), context, { filename: file });
  }
  vm.runInContext(`
    LolData.version = "16.18.1";
    LolData.champs = { 103: { name: "Ahri", slug: "Ahri" }, 950: { name: "Naafiri", slug: "Naafiri" } };
    LolData.runes = { 8005: { name: "Press the Attack", icon: "rune.png", tree: 8000 }, 8126: { name: "Cheap Shot", icon: "rune2.png", tree: 8100 } };
    LolData.items = { 999999: { name: "Historical Item", image: "999999.png" } };
    LolData.spells = {};
  `, context);
  return { window: dom.window, run: (code) => vm.runInContext(code, context) };
}

const match = { queueId: 420, gameMode: "CLASSIC", championId: 103, durationSec: 1200, kills: 10, deaths: 0, assists: 10 };
const runes = { keystone: 8005, primary: [8005], secondary: [8126], primaryStyle: 8000, secondaryStyle: 8100 };

for (const language of ["en", "es", "ko"]) for (const surface of ["profile", "detail", "search"]) {
  test("profile errors isolate raw diagnostics: " + surface + " resolves in " + language, async (t) => {
    const { window: w, run } = profileDom(t);
    const raw = "LCU nicht verbunden: Daten konnten nicht geladen werden.\nRiot-Status: 503";
    const host = w.document.createElement("div");
    host.id = surface === "profile" ? "profile-body" : "error-surface";
    w.document.body.appendChild(host);
    run('I18N.setLang("de"); LolData.loadMeta = async () => {};');
    let rejectRequest;
    w.invoke = () => new Promise((resolve, reject) => { rejectRequest = reject; });
    let pending;
    if (surface === "detail") pending = w.loadMatchDetail(host, { gameId: 7654321 });
    if (surface === "search") {
      const input = w.document.createElement("input");
      input.value = "RealName#EUW";
      pending = w.submitProfileSearch(input, host);
    }
    // Change the locale while the real request is waiting on its backend.
    run('I18N.setLang("' + language + '")');
    if (surface === "profile") w.renderProfileError(raw);
    else { rejectRequest(raw); await pending; }
    const diagnostic = host.querySelector("details");
    assert(diagnostic, "raw backend error belongs in a diagnostic disclosure");
    assert.equal(diagnostic.open, false, "diagnostics are closed by default");
    assert.equal(diagnostic.querySelector("pre").textContent, raw, "preserve exact original backend evidence");
    assert.equal(diagnostic.querySelector("summary").textContent, run('I18N.t("state.diagnostics")'));
    const labelKey = surface === "profile" ? "profile.state.error" : surface === "detail" ? "profile.detail.failed" : "profile.search.notAvailable";
    const expected = run('I18N.DICT["' + labelKey + '"]["' + language + '"]');
    assert.equal(typeof expected, "string");
    assert.equal(host.querySelector(".state-card-label").textContent, expected);
    const visibleCopy = host.cloneNode(true);
    visibleCopy.querySelectorAll("details:not([open]) > :not(summary)").forEach((node) => node.remove());
    assert(!visibleCopy.textContent.includes("LCU nicht verbunden"), "no mixed-language raw error outside closed diagnostics");
    diagnostic.open = true;
    assert.equal(diagnostic.querySelector("pre").textContent, raw, "opening preserves the diagnostic instead of discarding it");
  });
}

test("unknown stats render as missing, actual zero and zero-death KDA remain measured", (t) => {
  const { window: w } = profileDom(t);
  const unknown = w.matchRow({ championId: 103, queueId: 420, durationSec: 1200 });
  assert.equal(unknown.querySelector(".match-kda").textContent, "–/–/–");
  assert.equal(unknown.querySelector(".match-ratio").textContent, "– KDA");
  assert(unknown.classList.contains("unknown"));
  assert.equal(unknown.querySelector(".match-time").textContent, "–", "missing date is not formatted as a known age");
  assert.equal(unknown.querySelector(".match-dpm"), null);
  assert.match(unknown.querySelector(".match-stats").textContent, /– CS/);
  const zero = w.matchRow({ ...match, kills: 0, deaths: 0, assists: 0, cs: 0, gold: 0, damageDealt: 0, win: false });
  assert.equal(zero.querySelector(".match-kda").textContent, "0/0/0");
  assert.equal(zero.querySelector(".match-ratio").textContent, "0.00 KDA");
  assert.match(zero.querySelector(".match-dpm").textContent, /^0 /);
  assert.equal(w.profileKda(match), 20);
  for (const invalid of [null, undefined, "", "2", -1, NaN, Infinity]) assert.equal(w.profileNumber(invalid), null);
  for (const invalid of [null, 0, 1, 59, 10801, 1800000]) assert.equal(w.profileDurationMinutes(invalid), null);
  assert.equal(w.profileDurationMinutes(60), 1);
  assert.equal(w.profileDurationMinutes(10800), 180);
});

test("performance chart breaks both lines at null, retains raw high KDA and real zero", (t) => {
  const { window: w } = profileDom(t);
  const chronological = [
    { ...match, kills: 0, assists: 0, damageDealt: 0, win: true },
    { ...match, kills: 2, assists: 0, damageDealt: 100, win: false },
    { ...match, kills: null, damageDealt: null, win: null },
    { ...match, kills: 40, assists: 0, damageDealt: 400 },
    { ...match, kills: 80, assists: 0, damageDealt: 800, win: true },
  ];
  const chart = w.perfChartV2(chronological.reverse());
  for (const series of ["kda", "damage"]) {
    const lines = [...chart.querySelectorAll(`polyline[data-series="${series}"]`)];
    assert.equal(lines.length, 2, "missing middle match splits the line");
    assert(lines.every((line) => line.getAttribute("points").split(" ").length === 2));
    const dots = [...chart.querySelectorAll(`circle[data-series="${series}"]`)];
    assert.deepEqual(dots.map((p) => Number(p.dataset.gameIndex)), [0, 1, 3, 4]);
  }
  const dots = [...chart.querySelectorAll('circle[data-series="kda"]')];
  assert.deepEqual(dots.map((p) => Number(p.dataset.value)), [0, 2, 40, 80]);
  assert(Number(dots[2].getAttribute("cy")) > Number(dots[3].getAttribute("cy")), "distinct high values must not clamp together");
  assert.equal(Number(chart.querySelector(".perf-ax.left span").textContent), 80);
  assert([...chart.querySelectorAll(".perf-ax.left span")].every((n) => Number(n.textContent) >= 0));
  assert.equal(dots[2].getAttribute("fill"), "var(--muted)", "unknown result is not a loss");
});

test("performance window contains the latest fifty matches", (t) => {
  const { window: w } = profileDom(t);
  const rows = Array.from({ length: 51 }, (_, i) => ({ ...match, kills: i + 1, assists: 0, damageDealt: null }));
  const chart = w.perfChartV2(rows);
  const values = [...chart.querySelectorAll('circle[data-series="kda"]')].map((n) => Number(n.dataset.value));
  assert.equal(values.length, 50);
  assert.equal(values[0], 50);
  assert.equal(values[49], 1);
  assert(!values.includes(51));
});

test("Arena groups observed duos, not transport teams or a fixed player count", (t) => {
  const { window: w, run } = profileDom(t);
  const context = run('LolData.normalizeContext({ queueId: 1740, gameMode: "CHERRY" })');
  const parts = Array.from({ length: 6 }, (_, i) => ({
    participantId: i + 1, puuid: `p-${i}`, name: `Player ${i}`, championId: 103,
    teamId: 100, subteamId: i < 4 ? Math.floor(i / 2) + 1 : null,
    placement: i < 2 ? 2 : 1, win: i < 4 ? true : null,
    runes, items: [999999],
  }));
  const side = w.mdSideTeams(parts, parts[0], 42, { entry: null, btn: null }, context);
  assert.equal(side.querySelectorAll(".md-team").length, 3);
  assert.equal(side.querySelector('[data-team-id="1"]').querySelectorAll(".md-player").length, 2);
  assert.equal(side.querySelector('[data-team-id="2"]').querySelectorAll(".md-player").length, 2);
  const unknown = side.querySelector('[data-unknown-team="true"]');
  assert.equal(unknown.querySelectorAll(".md-player").length, 2);
  assert.equal(unknown.querySelector(".md-team-result"), null);
  assert.match(side.querySelector('[data-team-id="1"] .md-team-result').textContent, /2/);
  assert(side.querySelector('[data-team-id="1"] .md-team-result').classList.contains("win"));
  assert.equal(side.querySelectorAll(".lo-key, .lo-rune").length, 0);
  assert.equal(side.querySelectorAll(".lo-item").length, 6, "historical items must not be filtered by current legality");
  const toggle = side.querySelector(".md-player-icon-btn");
  toggle.click();
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  assert.equal(side.querySelectorAll(".pd-key, .pd-rune:not(.sq), .pd-shard").length, 0);
  assert.equal(side.querySelectorAll(".md-player-detail .pd-item").length, 0);
  assert.equal(side.querySelectorAll(".lo-item").length, 6);
});

test("runes apply to Rift and ARAM only, missing history is not not-applicable", (t) => {
  const { window: w, run } = profileDom(t);
  for (const [queueId, gameMode, applicable] of [[420, "CLASSIC", true], [450, "ARAM", true], [2400, "KIWI", false], [1740, "CHERRY", false], [99999, "CLASSIC", false], [420, "CHERRY", false]]) {
    const data = { ...match, queueId, gameMode, position: "TOP", runes };
    const row = w.matchRow(data);
    assert.equal(!!row.querySelector(".match-runes"), applicable);
    assert.equal(!!row.querySelector(".match-lane"), queueId === 420 && gameMode === "CLASSIC");
    const context = run(`LolData.normalizeContext(${JSON.stringify(data)})`);
    const loadout = w.mdPlayerLoadout({ runes, items: [999999] }, context);
    assert.equal(!!loadout.querySelector(".lo-key"), applicable);
    const detail = w.mdPlayerDetailStrip({ runes, items: [999999] }, context);
    assert.equal(!!detail.querySelector(".pd-key"), applicable);
    const missing = w.mdPlayerDetailStrip({ items: [999999] }, context);
    const stateKey = applicable ? "profile.match.runesMissing" : "profile.match.noDetail";
    assert.equal(missing.textContent, run(`I18N.t(${JSON.stringify(stateKey)})`));
  }
});

test("missing rune history shows a data state only where runes are applicable", (t) => {
  const { window: w, run } = profileDom(t);
  run('displayedProfileData = { puuid: "me" };');
  for (const [queueId, gameMode, applicable] of [[420, "CLASSIC", true], [450, "ARAM", true], [1740, "CHERRY", false], [2400, "KIWI", false]]) {
    const panel = w.document.createElement("div");
    w.renderMatchDetail(panel, { queueId, gameMode, participants: [{ puuid: "me", teamId: 100, championId: 103 }] }, { championId: 103 });
    assert.equal(!!panel.querySelector(".md-main .state-card"), applicable);
    assert.equal(panel.classList.contains("no-runes"), !applicable);
  }
});

test("champion pool shows one aggregate and recent eligible games across queues", (t) => {
  const { window: w, run } = profileDom(t);
  const eligible = [420, 440, 400, 450, 900].map((queueId, i) => ({
    championId: 103, queueId, kills: i + 1, deaths: 1, assists: 1,
  }));
  const excluded = [
    ...[1700, 1710, 1740, 2400, 3270].map((queueId) => ({ queueId, gameMode: "CLASSIC" })),
    ...["CHERRY", "ARENA", "KIWI", "MAYHEM", " aram_mayhem "].map((gameMode) => ({ queueId: 420, gameMode })),
  ].map((m) => ({ ...m, championId: 103, kills: 99, deaths: 1, assists: 1 }));
  run('displayedProfileData = ' + JSON.stringify({ mastery: [], matches: [...excluded, { championId: 950, queueId: 420 }, ...eligible] }));
  const pool = w.championPoolView({ championPerformance: [
    { championId: 103, games: 5, wins: null, kdaGames: 1, kda: 2, kills: 1, deaths: 1, assists: 1, csPerMin: null },
    { championId: 950, games: 1, wins: 0, kdaGames: 0 },
  ] });
  const rows = [...pool.querySelectorAll(".champ-pool-row")];
  assert.deepEqual(rows.map((row) => row.querySelector(".champ-perf-name").textContent), ["Ahri", "Naafiri"]);
  rows.forEach((row) => row.click());
  const panels = [...pool.querySelectorAll(".champ-pool-detail")];
  assert.deepEqual([...panels[0].querySelectorAll(".cp-match-kda")].map((m) => m.textContent), ["1/1/1", "2/1/1", "3/1/1", "4/1/1", "5/1/1"]);
  assert.equal(panels[0].querySelector(".cp-wr"), null);
  assert.equal(panels[1].querySelector(".cp-wr-value").textContent, "0%");
  assert.equal(panels[0].querySelectorAll(".cp-stat").length, 1, "null CS rate is not displayed as 0.0");
  assert.match(panels[1].querySelector(".cp-stat b").textContent, /–\/–\/–/);
});

test("expanding a match player retains inline items and spells without repeating them", (t) => {
  const { window: w, run } = profileDom(t);
  run('LolData.spells = { 4: { name: "Flash", img: "SummonerFlash.png" } };');
  const context = run('LolData.normalizeContext({ queueId: 420, gameMode: "CLASSIC" })');
  const player = { championId: 103, participantId: 1, name: "Ahri", items: [999999], spells: [4], runes };
  const entry = w.mdPlayerEntry(player, true, 42, { entry: null, btn: null }, context);
  const items = [...entry.querySelectorAll('.lo-item')];
  const spells = [...entry.querySelectorAll('.lo-spell')];
  assert.equal(items.length, 1);
  assert.equal(spells.length, 1);
  entry.querySelector('.md-player-icon-btn').click();
  assert.equal(entry.querySelectorAll('img[src="' + items[0].getAttribute('src') + '"]').length, 1);
  assert.equal(entry.querySelectorAll('img[src="' + spells[0].getAttribute('src') + '"]').length, 1);
  assert(entry.querySelector('.md-player-detail .pd-key'), "expanded rune details remain available");
  assert(entry.querySelector('.md-player-detail .pd-rune'));
});

test("self identity follows displayed PUUID across accounts and rejects ambiguous champions", (t) => {
  const { window: w, run } = profileDom(t);
  run('summonerInfo = { puuid: "logged-in", gameName: "Same", tagLine: "EUW" }; displayedProfileData = { puuid: "foreign", gameName: "Renamed", tagLine: "NA1" };');
  const parts = [
    { participantId: 1, championId: 103, name: "Same #EUW", puuid: "logged-in" },
    { participantId: 2, championId: 103, name: "Old #NA1", puuid: "foreign" },
  ];
  assert.equal(w.findSelfParticipant(parts, { championId: 103 }), parts[1]);
  assert.equal(w.findSelfParticipant(parts, { championId: 103, puuid: "absent" }), null);
  run('displayedProfileData = null');
  assert.equal(w.findSelfParticipant([{ championId: 103 }, { championId: 103 }], { championId: 103 }), null);
});

test("teammate threshold precedes limit; unknown results and identity ties are honest", (t) => {
  const { window: w } = profileDom(t);
  const rows = [
    { puuid: "one", name: "One", games: 1, wins: 1 },
    { puuid: "invalid", name: "Invalid", games: 101, wins: 70 },
    { puuid: "b", name: "Same", games: 2, wins: null, resultGames: 1, lastPlayedAt: 50 },
    { puuid: "a", name: "Renamed", games: 2, wins: 1, lastPlayedAt: 50 },
    { puuid: "top", name: "Top", games: 3, wins: 0, lastPlayedAt: 1 },
    { puuid: "a", name: "Stale duplicate", games: 2, wins: 1, lastPlayedAt: 40 },
  ];
  const card = w.teammatesCard(rows, "Last 100");
  assert.deepEqual([...card.querySelectorAll(".teammate-name")].map((n) => n.textContent), ["Top", "Renamed", "Same"]);
  const rates = [...card.querySelectorAll(".teammate-wr")].map((n) => n.textContent);
  assert.match(rates[0], /^0% /);
  assert.match(rates[1], /^50% /);
  assert.equal(rates[2], "–");
  assert.equal(w.statsWinrate(null, 2), null);
  assert.equal(w.statsWinrate(3, 2), null);
});

test("teammates retain 51 through 100 shared games and reject 101", (t) => {
  const { window: w } = profileDom(t);
  const card = w.teammatesCard([
    { puuid: "over", name: "Outside window", games: 101, wins: 101 },
    { puuid: "boundary", name: "Full window", games: 100, wins: 60 },
    { puuid: "expanded", name: "Beyond old window", games: 51, wins: 51 },
  ], "Last 100");
  assert.deepEqual([...card.querySelectorAll(".teammate-name")].map((n) => n.textContent),
    ["Full window", "Beyond old window"]);
  assert.deepEqual([...card.querySelectorAll(".teammate-games")].map((n) => Number(n.textContent.match(/\d+/)[0])),
    [100, 51]);
  assert.match(card.querySelector(".teammate-wr").textContent, /^60% /);
});

test("aggregate KDA uses only complete triples; awards require mode and credible duration", (t) => {
  const { window: w } = profileDom(t);
  const rows = [
    { ...match, gameId: 1, win: true },
    { ...match, gameId: 1, win: true },
    { ...match, gameId: 2, kills: null, win: null },
    { ...match, gameId: 3, kills: 2, deaths: 1, assists: 3, win: false },
  ];
  const c = w.championSummaryFromMatches(rows)[0];
  assert.equal(c.games, 3);
  assert.equal(c.kdaGames, 2);
  assert.equal(c.kda, 25);
  assert.equal(c.wins, null);
  assert.equal(w.profileAggregateKda({ kills: 2, deaths: 0.2, assists: 3, games: 10 }), 25);
  assert.equal(w.matchBadges({ ...match, durationSec: 1 }).length, 0);
  assert.equal(w.matchBadges({ ...match, queueId: 1740, gameMode: "CHERRY", cs: 999 }).length, 0);
  assert.equal(w.matchBadges({ ...match, queueId: 2400, gameMode: "KIWI", cs: 999 }).length, 0);
  assert.deepEqual(Array.from(w.matchBadges(match)), ["badge.highKda"]);
  assert.equal(w.matchBadges({ ...match, kills: null, cs: null, damageDealt: null, gold: null }).length, 0);
});
