// Medians per label from the ledger desktop.mjs writes: the cold run on its
// own, the warm runs as medians. Labels in the order given, or all.
//
//   node scripts/perf/summary.mjs [--ledger <file>] [label ...]
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const argv = process.argv.slice(2);
const at = argv.indexOf("--ledger");
const ledger = resolve(at >= 0 ? argv[at + 1] : ".scratch/perf-hillclimb/ledger.jsonl");
const wanted = argv.filter((arg, i) => arg !== "--ledger" && argv[i - 1] !== "--ledger");
const records = readFileSync(ledger, "utf8")
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line))
  .filter((record) => !record.error);
const labels = wanted.length ? wanted : [...new Set(records.map((record) => record.label))];

const median = (values) => {
  const sorted = values.filter((value) => typeof value === "number" && Number.isFinite(value)).sort((a, b) => a - b);
  if (!sorted.length) return null;
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
};
const kb = (record, phase) =>
  Math.round((record.net ?? []).filter((row) => row.phase === phase).reduce((sum, row) => sum + row.up + row.down, 0) / 1024);
const role = (record, name) => record.idle?.byRole?.find((row) => row.role === name);
const tabFrames = (record) => Object.values(record.tabs ?? {}).flatMap((tab) => tab.frame);

const metrics = {
  exeMB: (r) => Math.round((r.exeBytes / 1048576) * 10) / 10,
  cdpMs: (r) => r.cdp,
  navMs: (r) => r.nav,
  readyMs: (r) => r.ready,
  firstImageMs: (r) => r.firstImage,
  settledMs: (r) => r.settled,
  bootKB: (r) => kb(r, "boot"),
  idleKB: (r) => kb(r, "idle"),
  interactKB: (r) => kb(r, "interact"),
  idleCpuMsPerS: (r) => r.idle?.cpuMsPerS,
  mainCpu: (r) => role(r, "main")?.cpuMsPerS,
  rendererCpu: (r) => role(r, "renderer")?.cpuMsPerS,
  gpuCpu: (r) => role(r, "gpu-process")?.cpuMsPerS,
  privateMB: (r) => r.idle?.privateMB,
  mainPrivateMB: (r) => r.idle?.mainPrivateMB,
  tabMedianMs: (r) => median(tabFrames(r)),
  tabMaxMs: (r) => (tabFrames(r).length ? Math.max(...tabFrames(r)) : null),
  domNodes: (r) => r.dom?.nodes,
  heapMB: (r) => r.heapMB,
  shutdownMs: (r) => r.shutdown,
};

const rows = {};
for (const label of labels) {
  const mine = records.filter((record) => record.label === label);
  const cold = mine.filter((record) => record.kind === "cold");
  const warm = mine.filter((record) => record.kind === "warm");
  rows[`${label} cold(${cold.length})`] = Object.fromEntries(
    Object.entries(metrics).map(([name, read]) => [name, median(cold.map(read))]),
  );
  rows[`${label} warm(${warm.length})`] = Object.fromEntries(
    Object.entries(metrics).map(([name, read]) => [name, median(warm.map(read))]),
  );
}
const names = Object.keys(rows);
const table = Object.fromEntries(
  Object.keys(metrics).map((metric) => [metric, Object.fromEntries(names.map((name) => [name, rows[name][metric]]))]),
);
console.table(table);
