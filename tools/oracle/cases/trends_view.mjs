// Golden cases for the render path of the trends page (`trends::page` of
// companion-core): what #champion-trends-content shows after every step of a
// sequence, the Chart.js configs the real ui/trends.js hands to the chart
// library, the history route it writes and the hand-offs of a restored deep
// link.
//
// The module runs the real ui/trends.js in the harness of ui/tests/trends.test.mjs
// (see _trends_env.mjs). Nothing is written by hand: the rendered tree is read
// from the harness DOM, and each chart is described by evaluating what the
// recorded config carries — the tick callback, the tooltip callbacks and the two
// canvas plugins (rank markers, 50% line) are called against a recording
// context. Every case is pre-run once at import (the sequences are async) and
// the dispatcher only looks the result up by id.
//
// Step vocabulary (JSON, so the Rust replay reads the same specs):
//   { set }            ChampionTrends.setContext(next)
//   { open }           ChampionTrends.open()
//   { click: "trends" | "build" | "runes" | "matchups" }   a detail tab
//   { retry }          the retry button of the shown message
//   { answer: [n, { ok } | { err }] }   settles the n-th fetch_champion_trends
//   { hashchange }     the hash changed and `hashchange` fired
// A case with `data` answers every fetch at once with it; a case with
// `held: true` answers only through `answer` steps; a case with neither never
// answers (the loading state).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";
import {
  DAILY_ARENA, LOW_PICKRATE, RANK_TONE, makeHarness, settle, trendContract,
} from "./_trends_env.mjs";

// ---- the bundled Chart.js -----------------------------------------------------
//
// The axes are what ui/chart.umd.js computes for a recorded config, not a
// guess: the library runs in its own context (no window, so it takes its basic
// platform and lays out synchronously) on a canvas of the size the old page
// gave it. `.trend-canvas-wrap` is 205px high and, at the 1080x720 window,
// 460px wide (measured in the running old UI; 465px at 1568x1029, where the
// column stops growing). Text is measured with the advance widths of
// Helvetica, the first family of Chart.js's default font; Arial and the Linux
// fallbacks are metric-compatible with it, and the widths reproduce the chart
// areas the browser computed.

const CHART_WIDTH = 460;
const CHART_HEIGHT = 205;
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const ChartJs = (() => {
  const context = vm.createContext({});
  vm.runInContext(readFileSync(join(ROOT, "ui", "chart.umd.js"), "utf8"), context, { filename: "ui/chart.umd.js" });
  // The layout does not depend on the animation; without it nothing waits for a frame.
  context.Chart.defaults.animation = false;
  return context.Chart;
})();

// Helvetica advance widths in 1/1000 em (the AFM of the standard font).
const HELVETICA = (() => {
  const widths = {};
  const rows = [
    [" !\"#$%&'()*+,-./", [278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278]],
    ["0123456789:;<=>?@", [556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015]],
    ["ABCDEFGHIJKLMNOPQRSTUVWXYZ", [667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611]],
    ["[\\]^_`", [278, 278, 278, 469, 556, 333]],
    ["abcdefghijklmnopqrstuvwxyz", [556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500]],
    ["{|}~", [334, 260, 334, 584]],
  ];
  for (const [chars, values] of rows) [...chars].forEach((char, index) => { widths[char] = values[index]; });
  return widths;
})();

function measureText(font, text) {
  const size = Number(/(\d+(?:\.\d+)?)px/.exec(font)?.[1] || 10);
  let width = 0;
  for (const char of String(text)) width += (HELVETICA[char] ?? 556) * size / 1000;
  return { width };
}

// A 2D context that measures text and draws nothing.
function measuringCanvas(width) {
  const state = { font: "10px sans-serif" };
  const canvas = { width, height: CHART_HEIGHT, style: {} };
  const ctx = new Proxy(state, {
    get(target, name) {
      if (name === "measureText") return (text) => measureText(target.font, text);
      if (name === "canvas") return canvas;
      if (name in target) return target[name];
      return () => {};
    },
    set(target, name, value) { target[name] = value; return true; },
  });
  canvas.getContext = () => ctx;
  return canvas;
}

// The chart area and the ticks both axes keep, after the library's tick
// generation and its auto-skip, on a canvas `width` wide (the responsive chart
// takes the width of its container; the height stays 205).
function chartLayout(config, width = CHART_WIDTH) {
  const chart = new ChartJs(measuringCanvas(width), config);
  const { left, top, right, bottom } = chart.chartArea;
  const layout = {
    size: [chart.width, chart.height],
    area: [left, top, right, bottom],
    yTicks: chart.scales.y.ticks.map((tick) => ({ value: tick.value, label: tick.label })),
    xTicks: chart.scales.x.ticks.map((tick) => ({ index: tick.value, label: tick.label })),
  };
  chart.destroy();
  return layout;
}

const OWN_PROPS = ["id", "src", "alt", "title", "type", "open", "height"];

// The rendered tree in a plain form: tag, class, attributes, own properties,
// own text and children (a text node is just its text).
function serialize(node) {
  if (node == null || typeof node !== "object") return { x: String(node) };
  if (!node.tagName) return { x: node.textContent };
  const out = { t: node.tagName.toLowerCase() };
  if (typeof node.className === "string" && node.className) out.c = node.className;
  const attrs = Object.fromEntries([...node.attributes.entries()].sort(([a], [b]) => a.localeCompare(b)));
  if (Object.keys(attrs).length) out.a = attrs;
  const props = {};
  for (const name of OWN_PROPS) {
    const value = node[name];
    if (value !== undefined && value !== "" && value !== false) props[name] = value;
  }
  if (Object.keys(props).length) out.p = props;
  if (node._text) out.x = node._text;
  if (node.children.length) out.k = node.children.map(serialize);
  return out;
}

// A canvas context that records what the plugins draw.
function recordingContext() {
  const calls = [];
  const ctx = new Proxy({}, {
    get: (_target, name) => (...args) => { calls.push([String(name), ...args]); },
    set: (_target, name, value) => { calls.push(["set", String(name), value]); return true; },
  });
  return { ctx, calls };
}

// What a Chart config carries, evaluated instead of copied: the tick labels the
// y callback makes, the tooltip lines, the rank markers and the 50% line the
// plugins draw. The tooltip runs at hover time, so its callbacks are called
// again after a language switch (`hoverAfter`, `hoverLabel`): what they read
// then is what a hover shows. `widths` lays the chart out at more container
// widths than the base one.
function describeChart(config, { widths = [], setLang }) {
  const [dataset] = config.data.datasets;
  const { x, y } = config.options.scales;
  const labels = Array.from(config.data.labels);
  const plugin = config.plugins[0];
  const { ctx, calls } = recordingContext();
  const chart = {
    data: config.data,
    options: config.options,
    ctx,
    chartArea: { left: 0, right: 100 },
    scales: { y: { getPixelForValue: (value) => value } },
    getDatasetMeta: () => ({ data: labels.map((_, index) => ({ x: index * 10, y: 100 - index })) }),
  };
  plugin.afterDatasetsDraw(chart);
  const markers = calls.filter((call) => call[0] === "fillText").map((call) => ({ index: call[2] / 10, text: call[1] }));
  const marker = { font: calls.find((c) => c[0] === "set" && c[1] === "font")?.[2], baseline: calls.find((c) => c[0] === "set" && c[1] === "textBaseline")?.[2] };
  calls.length = 0;
  plugin.beforeDatasetsDraw(chart);
  const baseline = config.options.plugins.lolCompanionBaseline
    ? {
      from: calls.find((c) => c[0] === "moveTo").slice(1),
      to: calls.find((c) => c[0] === "lineTo").slice(1),
      dash: calls.find((c) => c[0] === "setLineDash")[1],
      lineWidth: calls.find((c) => c[0] === "set" && c[1] === "lineWidth")[2],
    }
    : null;
  const { callbacks } = config.options.plugins.tooltip;
  const tooltips = labels.map((_, index) => ({
    label: callbacks.label({ dataIndex: index }),
    after: callbacks.afterLabel({ dataIndex: index }),
  }));
  setLang("es");
  const hover = labels.map((_, index) => ({
    label: callbacks.label({ dataIndex: index }),
    after: callbacks.afterLabel({ dataIndex: index }),
  }));
  setLang("en");
  // Last: the library takes the config over (it resolves the options in place).
  const layout = chartLayout(config);
  const byWidth = Object.fromEntries(widths.map((width) => [String(width), chartLayout(config, width)]));
  return {
    type: config.type,
    labels,
    data: Array.from(dataset.data),
    spanGaps: dataset.spanGaps,
    datasetLabel: dataset.label,
    borderColor: dataset.borderColor,
    backgroundColor: dataset.backgroundColor,
    borderWidth: dataset.borderWidth,
    pointRadius: dataset.pointRadius,
    pointHoverRadius: dataset.pointHoverRadius,
    fill: dataset.fill,
    tension: dataset.tension,
    layoutPadding: config.options.layout.padding,
    xTitle: { display: x.title.display, text: x.title.text },
    xGrid: x.grid.display,
    yMin: y.min,
    yMax: y.max,
    yTicks: [0, 1, 12.5, 50, 100].map((value) => y.ticks.callback(value)),
    legend: config.options.plugins.legend.display,
    markers,
    marker,
    baseline,
    tooltips,
    hoverTooltips: hover,
    layout,
    ...(widths.length ? { layoutsByWidth: byWidth } : {}),
  };
}

const AATROX_ADC = { championId: 266, position: "ADC", tier: "emerald" };

async function runCase(spec) {
  const pending = [];
  const answerNow = spec.data !== undefined;
  const harness = makeHarness({
    storageSeed: spec.storageSeed || {},
    hash: spec.hash || "",
    outer: spec.outer || null,
    invokeImpl: () => {
      if (answerNow) return spec.data;
      return new Promise((resolve, reject) => pending.push({ resolve, reject }));
    },
  });
  const content = () => harness.elements.get("champion-trends-content");
  const panel = harness.elements.get("champion-trends-panel");
  const frame = () => ({
    hash: harness.location.hash,
    busy: panel.getAttribute("aria-busy"),
    panelHidden: panel.hidden,
    buildHidden: harness.elements.get("champion-build-panel").hidden,
    invokes: harness.invokes.map((invoke) => invoke.args),
    tabSwitches: [...harness.tabSwitches],
    roleChanges: [...harness.roleChanges],
    championChanges: [...harness.championChanges],
    // With the champion page around the view: the champions it started to load.
    ...(spec.outer ? { recLoads: [...harness.recLoads] } : {}),
    content: content().children.map(serialize),
  });
  const frames = [];
  await settle();
  if (spec.hash) frames.push({ step: "init", ...frame() });
  for (const step of spec.steps) {
    if (step.set) harness.api.setContext(step.set);
    if (step.open) harness.api.open();
    if (step.click) harness.tabs.find((tab) => tab.dataset.championView === step.click).click();
    if (step.retry) {
      const message = content().children[0];
      message.children.find((child) => child.className === "btn trends-retry").click();
    }
    if (step.answer) {
      const [index, outcome] = step.answer;
      if ("ok" in outcome) pending[index].resolve(outcome.ok);
      else pending[index].reject(outcome.err);
    }
    if (step.hashchange) {
      harness.location.hash = step.hashchange;
      harness.windowListeners.get("hashchange")();
    }
    await settle();
    frames.push({ step: Object.keys(step)[0], ...frame() });
  }
  await settle();
  const live = harness.chartConfigs.slice(harness.destroyed());
  return { frames, charts: live.map((config) => describeChart(config, { widths: spec.widths, setLang: harness.setLang })) };
}

const held = (extra) => ({ held: true, ...extra });
const rate = (version, value, rank, extra = {}) => ({ version, rate: value, rank, ...extra });

const caseSpecs = [
  // The rendered page for each shape of answer.
  { id: "rift-adc-data", steps: [{ set: AATROX_ADC }, { open: true }], data: trendContract("ADC", "emerald") },
  { id: "rift-stale-answer", steps: [{ set: AATROX_ADC }, { open: true }], data: { ...trendContract("ADC", "emerald"), stale: true, patch: null } },
  { id: "rift-answer-names-its-context", steps: [{ set: { championId: 266, position: "ADC", tier: "emerald", region: "EUW" } }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), context: { tier: "diamond", region: "KR" }, region: "EUW" } },
  { id: "rift-answer-position-label", steps: [{ set: { championId: 266, position: "MID", tier: "all" } }, { open: true }],
    data: { ...trendContract("MID", "all"), position: "SUPPORT" } },
  { id: "rift-answer-without-position", steps: [{ set: { championId: 266, position: "JUNGLE", tier: "gold" } }, { open: true }],
    data: { ...trendContract("JUNGLE", "gold"), position: undefined } },
  { id: "aram-answer", steps: [{ set: { championId: 266, position: "ARAM", tier: "master" } }, { open: true }], data: trendContract("ARAM", "master") },
  { id: "daily-arena-null-gaps", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], data: DAILY_ARENA },
  { id: "low-pickrate-axis", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], data: LOW_PICKRATE },
  { id: "rank-tone-good", steps: [{ set: AATROX_ADC }, { open: true }], data: RANK_TONE(10) },
  { id: "rank-tone-neutral", steps: [{ set: AATROX_ADC }, { open: true }], data: RANK_TONE(20) },
  { id: "rank-tone-bad", steps: [{ set: AATROX_ADC }, { open: true }], data: RANK_TONE(40) },
  { id: "rank-tone-without-population", steps: [{ set: AATROX_ADC }, { open: true }], data: { ...RANK_TONE(10), population: null } },
  { id: "summary-deltas", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), summary: { winRate: 52, pickRate: 7, banRate: null, rankDelta: { winRate: -3.9, pickRate: 2.6, banRate: 0 } } } },
  { id: "summary-without-delta", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), summary: { winRate: 52.126, pickRate: null, banRate: 300 } } },
  { id: "summary-empty-series-falls-back", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), summary: { winRate: 51.5, pickRate: 6.25, banRate: 1 },
      metrics: { winRate: [rate("16.15", 52, 10)], pickRate: [], banRate: [rate("16.15", null, null)] } } },
  { id: "rates-out-of-range", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [],
      metrics: { winRate: [rate("16.13", 120, 4), rate("16.14", -1, 3), rate("16.15", 51, 0, { average: 130 })], pickRate: [], banRate: [] } } },
  { id: "ranks-null-zero-missing", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [],
      metrics: { winRate: [rate("16.13", 50, null), rate("16.14", 51, 0), { version: "16.15", rate: 52 }, rate("16.16", 53, 11), rate("16.17", 54, 22), rate("16.18", 55, 3)], pickRate: [], banRate: [] } } },
  { id: "single-point-series", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [], metrics: { winRate: [rate("16.15", 50, 7)], pickRate: [], banRate: [] } } },
  { id: "all-null-rates-axis", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [], metrics: { winRate: [rate("16.14", null, null), rate("16.15", null, null)], pickRate: [], banRate: [] } } },
  { id: "axis-near-the-bounds", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [],
      metrics: { winRate: [rate("16.14", 99.2, 1), rate("16.15", 100, 1)], pickRate: [rate("16.14", 0.3, 40), rate("16.15", 0, 41)], banRate: [rate("16.14", 33, 5), rate("16.15", 36.4, 4)] } } },
  { id: "game-length-only", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), metrics: { winRate: [], pickRate: [], banRate: [] } } },
  { id: "game-length-odd-buckets", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), metrics: { winRate: [], pickRate: [], banRate: [] }, population: null,
      gameLength: [{ game_length: 0, rate: 49 }, { game_length: "25", rate: 50, average: null, rank: 3 }, { game_length: 42, rate: 52.5, average: 50, rank: 2 }, { game_length: null, rate: 51 }, { rate: 48 }] } },
  { id: "metrics-without-game-length-list", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: undefined } },
  // Axes the library thins: more patches or days than labels fit, and a rate
  // range with more grid steps than the axis height holds.
  { id: "many-patches-thin-the-x-axis", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [],
      metrics: { winRate: Array.from({ length: 40 }, (_, i) => rate(`16.${i + 1}`, i === 17 ? null : 50 + (i % 7) / 3, 5 + (i % 4))), pickRate: [], banRate: [] } } },
  { id: "thirty-days-thin-the-x-axis", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }],
    data: { ...DAILY_ARENA, metrics: { winRate: Array.from({ length: 30 }, (_, i) => ({ version: `2026-09-${String(i + 1).padStart(2, "0")}`, rate: 50 + (i % 5) / 2, rank: null })), pickRate: [], banRate: [] } } },
  { id: "wide-rate-range-thins-the-y-axis", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), gameLength: [],
      metrics: { winRate: [rate("16.14", 40, 3), rate("16.15", 54, 2)], pickRate: [rate("16.14", 0.05, 30), rate("16.15", 0.4, 29)], banRate: [rate("16.14", 12.25, 9), rate("16.15", 27.75, 8)] } } },

  // States that are not data.
  { id: "auto-waits-for-a-role", steps: [{ set: { championId: 266, position: "AUTO", tier: "emerald" } }, { open: true }] },
  { id: "unknown-champion-is-empty", steps: [{ set: { championId: 999, position: "ADC", tier: "emerald" } }, { open: true }] },
  { id: "loading-state", steps: [{ set: AATROX_ADC }, { open: true }] },
  { id: "mayhem-unavailable", steps: [{ set: { championId: 266, position: "MAYHEM" } }, { open: true }],
    data: { status: "unavailable", mode: "MAYHEM", reason: "mode-trends-unavailable" } },
  { id: "not-applicable-section-status", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { sections: { trends: { status: "not-applicable" } }, mode: "RIFT", position: "ADC" } },
  { id: "error-status-keeps-retry", steps: [{ set: AATROX_ADC }, { open: true }, { retry: true }],
    data: { status: "error", reason: "network", mode: "RIFT", position: "ADC" } },
  { id: "no-series-at-all", steps: [{ set: AATROX_ADC }, { open: true }],
    data: { ...trendContract("ADC", "emerald"), metrics: { winRate: [], pickRate: [], banRate: [] }, gameLength: [] } },
  { id: "invalid-shape-without-metrics", steps: [{ set: AATROX_ADC }, { open: true }], data: { mode: "RIFT", position: "ADC", gameLength: [] } },
  { id: "invalid-shape-without-game-length", steps: [{ set: AATROX_ADC }, { open: true }], data: { mode: "RIFT", position: "ADC", metrics: { winRate: [], pickRate: [], banRate: [] } } },
  { id: "wrong-champion-answer", steps: [{ set: { championId: 266, position: "ARAM" } }, { open: true }], data: { ...trendContract("ARAM", "all"), championId: 2 } },
  { id: "right-champion-answer", steps: [{ set: { championId: 266, position: "ARAM" } }, { open: true }], data: { ...trendContract("ARAM", "all"), championId: 266 } },
  { id: "champion-id-as-text-is-wrong", steps: [{ set: { championId: 266, position: "ARAM" } }, { open: true }], data: { ...trendContract("ARAM", "all"), championId: "266" } },
  { id: "foreign-mode-answer", steps: [{ set: { championId: 266, position: "ARENA" } }, { open: true }], data: trendContract("TOP", "all") },
  { id: "answer-without-mode-in-an-alternate-mode", steps: [{ set: { championId: 266, position: "ARAM" } }, { open: true }], data: { ...trendContract("ARAM", "all"), mode: undefined } },
  { id: "foreign-position-answer", steps: [{ set: AATROX_ADC }, { open: true }], data: trendContract("TOP", "emerald") },

  // Answers that arrive after the context moved on.
  { id: "late-answer-after-an-unsupported-context", steps: [{ set: { championId: 266, position: "TOP", tier: "emerald" } }, { open: true }, { set: { championId: 266, position: "UNKNOWN", tier: "emerald" } }, { answer: [0, { ok: trendContract("TOP", "emerald") }] }], held: true },
  { id: "late-ok-after-a-region-change", steps: [{ set: { championId: 266, position: "ARAM", region: "EUW" } }, { open: true }, { set: { championId: 266, position: "ARAM", region: "KR" } },
    { answer: [1, { ok: { ...trendContract("ARAM", "all"), championId: 266 } }] }, { answer: [0, { ok: trendContract("TOP", "all") }] }], held: true },
  { id: "late-err-after-a-region-change", steps: [{ set: { championId: 266, position: "ARAM", region: "EUW" } }, { open: true }, { set: { championId: 266, position: "ARAM", region: "KR" } },
    { answer: [1, { ok: { ...trendContract("ARAM", "all"), championId: 266 } }] }, { answer: [0, { err: "provider down" }] }], held: true },
  { id: "late-ok-after-a-rank-change", steps: [{ set: AATROX_ADC }, { open: true }, { set: { championId: 266, position: "ADC", tier: "diamond" } },
    { answer: [0, { ok: trendContract("ADC", "emerald") }] }, { answer: [1, { ok: trendContract("ADC", "diamond") }] }], held: true },
  { id: "late-err-after-a-champion-change", steps: [{ set: AATROX_ADC }, { open: true }, { set: { championId: 103, position: "ADC", tier: "emerald" } },
    { answer: [0, { err: "provider down" }] }, { answer: [1, { ok: { ...trendContract("ADC", "emerald"), championId: 103 } }] }], held: true },
  { id: "late-ok-after-a-lane-change", steps: [{ set: AATROX_ADC }, { open: true }, { set: { championId: 266, position: "TOP", tier: "emerald" } },
    { answer: [1, { ok: trendContract("TOP", "emerald") }] }, { answer: [0, { ok: trendContract("ADC", "emerald") }] }], held: true },
  { id: "late-answer-after-the-build-view", steps: [{ set: AATROX_ADC }, { open: true }, { click: "build" }, { answer: [0, { ok: trendContract("ADC", "emerald") }] }], held: true },
  { id: "late-err-after-the-build-view", steps: [{ set: AATROX_ADC }, { open: true }, { click: "build" }, { answer: [0, { err: "provider down" }] }], held: true },
  { id: "context-cleared-while-loading", steps: [{ set: AATROX_ADC }, { open: true }, { set: { championId: 999, position: "ADC" } }, { answer: [0, { ok: trendContract("ADC", "emerald") }] }], held: true },
  { id: "equal-context-keeps-the-answer-valid", steps: [{ set: AATROX_ADC }, { open: true }, { set: AATROX_ADC }, { answer: [0, { ok: trendContract("ADC", "emerald") }] }], held: true },
  { id: "name-change-keeps-the-answer-and-renames-the-page", steps: [{ set: AATROX_ADC }, { open: true }, { set: { ...AATROX_ADC, name: "The Darkin Blade" } }, { answer: [0, { ok: trendContract("ADC", "emerald") }] }], held: true },

  // Retry, the route and the tabs.
  { id: "retry-after-a-failed-load", steps: [{ set: AATROX_ADC }, { open: true }, { answer: [0, { err: "OP.GG offline 503" }] }, { retry: true }, { answer: [1, { ok: trendContract("ADC", "emerald") }] }], held: true },
  { id: "failed-load-shows-its-text-as-given", steps: [{ set: AATROX_ADC }, { open: true }, { answer: [0, { err: "OP.GG offline 503" }] }], held: true },
  { id: "route-follows-open-and-back-to-build", steps: [{ set: { championId: 266, position: "ADC", tier: "diamond", region: "euw" } }, { click: "trends" }, { click: "build" }], data: trendContract("ADC", "diamond") },
  { id: "route-replaced-when-the-position-stops-being-ranked", steps: [{ set: AATROX_ADC }, { click: "trends" }, { set: { championId: 266, position: "AUTO", tier: "emerald" } }], data: trendContract("ADC", "emerald") },
  { id: "inactive-context-change-does-not-load", steps: [{ set: AATROX_ADC }, { set: { championId: 266, position: "TOP", tier: "emerald" } }, { open: true }], data: trendContract("TOP", "emerald") },
  { id: "tab-click-runes-leaves-trends", steps: [{ set: AATROX_ADC }, { click: "trends" }, { click: "runes" }], data: trendContract("ADC", "emerald") },
  { id: "tab-click-matchups-leaves-trends", steps: [{ set: AATROX_ADC }, { click: "trends" }, { click: "matchups" }], data: trendContract("ADC", "emerald") },
  { id: "reopening-after-build-asks-again", steps: [{ set: AATROX_ADC }, { click: "trends" }, { click: "build" }, { click: "trends" }], data: trendContract("ADC", "emerald") },

  // Deep links.
  { id: "deep-link-at-start", hash: "#/champions/266/trends/adc?region=global&tier=diamond", steps: [], data: trendContract("ADC", "diamond") },
  { id: "deep-link-without-query", hash: "#/champions/266/trends/aram", steps: [], data: trendContract("ARAM", "emerald") },
  { id: "deep-link-unknown-champion", hash: "#/champions/999/trends/adc", steps: [], data: trendContract("ADC", "emerald") },
  { id: "deep-link-unknown-role", hash: "#/champions/266/trends/baron", steps: [], data: trendContract("ADC", "emerald") },
  { id: "deep-link-upper-case-role", hash: "#/champions/266/trends/MID?tier=bogus&region=kr", steps: [], data: trendContract("MID", "emerald") },
  { id: "deep-link-after-start", steps: [{ hashchange: "#/champions/103/trends/support?tier=platinum" }], data: { ...trendContract("SUPPORT", "platinum"), championId: 103 } },
  { id: "deep-link-leaves-other-hashes-alone", steps: [{ hashchange: "#/profile" }], data: trendContract("ADC", "emerald") },

  // Deep links with the champion page's real hand-offs around the view
  // (`outer`): `setRecPos` and `selectChampion` replace the link's context
  // from the stored rank and region before `openTrends` loads.
  { id: "deep-link-takes-the-stored-rank-and-region", outer: {}, storageSeed: { recTier_v1: "emerald", recRegion_v1: "EUW" },
    hash: "#/champions/266/trends/adc?region=kr&tier=diamond", steps: [], data: trendContract("ADC", "emerald") },
  { id: "deep-link-while-another-champion-is-shown", outer: { shown: { id: 103, name: "Ahri" } }, storageSeed: { recTier_v1: "platinum" },
    hash: "#/champions/266/trends/adc?tier=diamond&region=kr", steps: [], data: trendContract("ADC", "platinum") },
  { id: "deep-link-for-the-shown-champion", outer: { shown: { id: 266, name: "Aatrox" } },
    hash: "#/champions/266/trends/mid?tier=master", steps: [], data: trendContract("MID", "emerald") },
  { id: "deep-link-while-trends-is-open", outer: { shown: { id: 103, name: "Ahri" } }, storageSeed: { recRegion_v1: "EUW" },
    steps: [{ set: { championId: 103, position: "MID" } }, { open: true }, { hashchange: "#/champions/266/trends/adc?tier=diamond&region=kr" }],
    data: trendContract("ADC", "emerald") },

  // The responsive chart lays out at the width of its container: labels that
  // fit at one width are thinned a pixel narrower.
  { id: "sixteen-patches-around-the-skip-threshold", steps: [{ set: AATROX_ADC }, { open: true }], widths: [440, 459, 460, 461, 464, 464.6, 464.9, 465, 465.3, 466, 520],
    data: { ...trendContract("ADC", "emerald"), gameLength: [],
      metrics: { winRate: Array.from({ length: 16 }, (_, i) => rate(`16.${i + 1}`, 50 + (i % 4) / 2, 6)), pickRate: [], banRate: [] } } },
  { id: "thirty-days-at-container-widths", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], widths: [300, 400, 460, 465, 600, 800],
    data: { ...DAILY_ARENA, metrics: { winRate: Array.from({ length: 30 }, (_, i) => ({ version: `2026-09-${String(i + 1).padStart(2, "0")}`, rate: 50 + (i % 5) / 2, rank: null })), pickRate: [], banRate: [] } } },
  { id: "game-length-at-container-widths", steps: [{ set: AATROX_ADC }, { open: true }], widths: [200, 300, 465],
    data: { ...trendContract("ADC", "emerald"), metrics: { winRate: [], pickRate: [], banRate: [] } } },
];

const specs = [];
const results = new Map();
for (const spec of caseSpecs) {
  specs.push(spec);
  results.set(spec.id, await runCase(spec));
}

FixedDate.__trendsViewOracle = (id) => results.get(id);

// `args[1]` is the spec itself: the Rust replay drives its page with the same
// steps and answers.
export default {
  module: "trends_view",
  scripts: [],
  cases: caseSpecs.map((spec) => ({ id: spec.id, fn: "Date.__trendsViewOracle", args: [spec.id, specs.find((s) => s.id === spec.id)] })),
};
