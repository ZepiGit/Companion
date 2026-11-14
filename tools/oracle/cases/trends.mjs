// Golden cases for the `trends` module of companion-core (the context
// pipeline and data derivations behind ui/trends.js).
//
// trends.js is an IIFE that only publishes window.ChampionTrends — its
// normalizeContext/sameContext internals are closed over, and the module
// renders through DOM at load time (init()). Like cases/minimap.mjs this
// module therefore loads the real scripts into its own private sandbox,
// shaped exactly like the harness of ui/tests/trends.test.mjs (FakeElement,
// real shared.js normalizeContext/normalizeRole/modeLabel, a Chart stub that
// records configs). scripts stays empty so run.mjs's loadUi call is a no-op.
//
// Sequences are async (load() awaits invoke), so every case is pre-run once
// at import time (top-level await) and the dispatcher only looks the result
// up by id. The recorded data per case:
//   invokes      — the fetch_champion_trends args, in call order (the context
//                  contract: normalizeContext + sameContext dedup + the
//                  AUTO/UNKNOWN gates of load())
//   charts       — per recorded Chart config: labels, dataset data (nulls
//                  preserved), spanGaps, x title and the y-axis bounds
//   ranks        — rendered rank nodes: class (the rankTone contract) + text
//                  (the ordinal contract)
//   descriptions — the sr-only data lists: "<label>: <percent>[, #rank]"
// The Rust port recomputes every part from pure functions and compares.

import { FixedDate } from "../load-ui.mjs";
import { DAILY_ARENA, LOW_PICKRATE, RANK_TONE, makeHarness, settle, trendContract } from "./_trends_env.mjs";

// Walks the rendered tree for rank nodes and data descriptions.
function collect(root, out) {
  for (const child of root?.children || []) {
    if (typeof child.className === "string" && child.className.includes("trend-rank")) {
      out.ranks.push({ className: child.className, text: child.textContent });
    }
    if (typeof child.className === "string" && child.className.includes("trend-chart-data")) out.descriptions.push(child.textContent);
    collect(child, out);
  }
}

// One case run: drive setContext/open steps, then snapshot the data contract.
async function runCase(spec) {
  const pending = new Promise(() => {});
  const data = spec.data === undefined ? pending : spec.data;
  const harness = makeHarness({ invokeImpl: () => data, storageSeed: spec.storageSeed || {} });
  for (const step of spec.steps) {
    if (step.set) harness.api.setContext(step.set);
    if (step.open) harness.api.open();
    await settle();
  }
  await settle();
  const out = {
    invokes: harness.invokes.map((inv) => ({ command: inv.command, args: inv.args })),
    charts: harness.chartConfigs.map((config) => ({
      labels: config.data.labels,
      data: config.data.datasets[0].data,
      spanGaps: config.data.datasets[0].spanGaps,
      xTitle: config.options.scales.x.title.text,
      yMin: config.options.scales.y.min,
      yMax: config.options.scales.y.max,
    })),
    ranks: [],
    descriptions: [],
  };
  collect(harness.elements.get("champion-trends-content"), out);
  return out;
}

// Pre-run every case once at import; the dispatcher only looks results up.
const specs = [];
const results = new Map();

// ---- case table ------------------------------------------------------------

const AATROX_ADC = { championId: 266, position: "ADC", tier: "emerald" };

const caseSpecs = [
  // Context pipeline: normalizeContext gates and sameContext dedup.
  { id: "auto-waits-for-role", steps: [{ set: { championId: 266, position: "AUTO", tier: "emerald" } }, { open: true }] },
  { id: "adc-loads-once", steps: [{ set: { ...AATROX_ADC } }, { open: true }] },
  { id: "same-context-no-refetch", steps: [{ set: { ...AATROX_ADC } }, { open: true }, { set: { ...AATROX_ADC } }] },
  { id: "tier-change-reloads", steps: [{ set: { ...AATROX_ADC } }, { open: true }, { set: { championId: 266, position: "ADC", tier: "diamond" } }] },
  { id: "aram-own-mode", steps: [{ set: { championId: 266, position: "ARAM", tier: "diamond" } }, { open: true }] },
  { id: "region-change-reloads", steps: [{ set: { championId: 266, position: "ARAM", tier: "emerald", region: "EUW" } }, { open: true }, { set: { championId: 266, position: "ARAM", tier: "emerald", region: "KR" } }] },
  { id: "unknown-position-waits", steps: [{ set: { championId: 266, position: "UNKNOWN", tier: "emerald" } }, { open: true }] },
  { id: "unknown-champion-empty", steps: [{ set: { championId: 999, position: "ADC", tier: "emerald" } }, { open: true }] },
  { id: "stored-tier-fallback", steps: [{ set: { championId: 266, position: "ADC" } }, { open: true }] },
  { id: "stored-region-fallback", steps: [{ set: { championId: 266, position: "ADC", tier: "emerald" } }, { open: true }], storageSeed: { recRegion_v1: "KR" } },
  { id: "mayhem-own-mode", steps: [{ set: { championId: 266, position: "MAYHEM" } }, { open: true }] },
  // Data derivations behind the render: labels, null gaps, axes, rank tone.
  { id: "rift-series", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: trendContract("ADC", "emerald") },
  { id: "daily-arena-null-gaps", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], data: DAILY_ARENA },
  { id: "low-pickrate-axis", steps: [{ set: { championId: 266, position: "ARENA", tier: "all" } }, { open: true }], data: LOW_PICKRATE },
  { id: "rank-tone-good", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: RANK_TONE(10) },
  { id: "rank-tone-neutral", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: RANK_TONE(20) },
  { id: "rank-tone-bad", steps: [{ set: { ...AATROX_ADC } }, { open: true }], data: RANK_TONE(40) },
];

for (const spec of caseSpecs) {
  specs.push(spec);
  results.set(spec.id, await runCase(spec));
}

FixedDate.__trendsOracle = (id) => results.get(id);

const c = (id) => ({ id, fn: "Date.__trendsOracle", args: [id, specs.find((s) => s.id === id)] });

export default {
  module: "trends",
  scripts: [],
  cases: caseSpecs.map((spec) => c(spec.id)),
};
