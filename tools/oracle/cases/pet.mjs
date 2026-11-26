// Golden cases for the `pet` module of companion-core. The functions under
// test live inside the IIFE of ui/pet.js, so this module lifts them into a
// private sandbox (no window, no clock, no storage) and records what the
// real source returns. A moved marker fails the import loudly.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_PET = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui", "pet.js");
const source = readFileSync(UI_PET, "utf8");

function slice(start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw new Error(`pet.js marker missing: ${start} … ${end}`);
  return source.slice(from, to);
}

// The sprite compositor is pure: `frame(key)` answers the `box-shadow` list
// the page assigns, so the golden records the pixel art itself, not a copy.
const compositor = `
${slice("const PW = 24, PH = 14;", "const POOP = [")}
${slice("function spriteFor", "function setFace")}
function sprite(key) { return frame(key); }
function spriteTable(keys) { return keys.map((key) => frame(key)); }
function idleFrames(times) { return times.map((time) => spriteFor("idle", time)); }
`;

// The gesture steps are literals inside `planActivity`, which needs the grid,
// the plan and the page clock. The cases read the two `case "…": s.plan.push(…)`
// lines out of the source instead, so the recorded sequence is the page's own
// list and a repainted gesture cannot drift from the Rust data.
const gestures = `
const gestureSource = ${JSON.stringify(source)};
function pageGesture(name) {
  const line = gestureSource.split("\\n").find((row) => row.includes('case "' + name + '": s.plan.push('));
  if (!line) throw new Error("pet.js gesture missing: " + name);
  const steps = [];
  const step = /\\{ t: "(face|pose)", (?:face: "([LR])"|pose: "([a-z0-9]+)", d: ([0-9.]+)) \\}/g;
  for (const match of line.matchAll(step)) {
    if (match[1] === "face") steps.push({ kind: "face", face: match[2] });
    else steps.push({ kind: "pose", pose: match[3], seconds: Number(match[4]) });
  }
  if (!steps.length) throw new Error("pet.js gesture parsed empty: " + name);
  return steps;
}
`;

const lifted = `
${compositor}
${gestures}
${slice("const CELL = 4", "const s = {")}
function buildOccupancy(width, height, hard) {
  const g = { W: width, H: height, mainR: { x: 0, y: 0, w: width, h: height }, media: [], cards: [], hard };
  const m = buildGrid(g);
  return { gw: m.gw, gh: m.gh, walk: [...m.walk], cost: [...m.cost], quiet: m.quietList.length };
}
function findPath(width, height, hard, from, to) {
  const g = { W: width, H: height, mainR: { x: 0, y: 0, w: width, h: height }, media: [], cards: [], hard };
  M = buildGrid(g);
  const path = astar(from, to);
  return path && [...path];
}
// The coverage rule of "rebuild" (ui/pet.js:614,858): the standing cell first
// ("walkAt"), then the closest free cell of "nearestWalkable", else fail-closed.
function covered(width, height, hard, x, y, radius) {
  const g = { W: width, H: height, mainR: { x: 0, y: 0, w: width, h: height }, media: [], cards: [], hard };
  M = buildGrid(g);
  const cell = M.cellOf(x, y);
  if (cell >= 0 && M.walk[cell]) return { cover: "free", cell };
  const nearest = nearestWalkable(x, y, radius);
  return nearest >= 0 ? { cover: "escape", cell: nearest } : { cover: "trapped", cell: null };
}
${slice("function offDuration()", "function reactTo")}
const budgetTarget = () => ({ rare: 0.45, normal: 0.65, often: 0.8 })[S.freq] || 0.65;
function presenceOff(freq, inTarget, vis, behind, off) {
  S = { freq };
  s.inTarget = inTarget;
  s.budget = { vis, behind, off };
  return offDuration();
}
`;

const sandbox = { console, Date: FixedDate, M: null, S: { freq: "normal" }, s: { inTarget: 45, budget: { vis: 0, behind: 0, off: 0 } }, BOND: { mealsAccepted: 0 } };
vm.createContext(sandbox);
vm.runInContext(lifted, sandbox, { filename: "ui/pet.js" });

FixedDate.__petOracle = (name, ...args) => sandbox[name](...args);

const c = (id, name, args) => ({ id, fn: "Date.__petOracle", args: [name, ...args] });

export default {
  module: "pet",
  scripts: [],
  cases: [
    c("empty-grid", "buildOccupancy", [80, 40, []]),
    c("one-obstacle", "buildOccupancy", [80, 40, [{ x: 20, y: 8, w: 16, h: 12 }]]),
    c("diagonal", "findPath", [80, 40, [], 8 * 20 + 8, 9 * 20 + 9]),
    c("open-diagonal", "findPath", [200, 200, [], 8 * 50 + 8, 9 * 50 + 9]),
    c("soft-costs", "buildOccupancy", [80, 40, [{ x: 28, y: 8, w: 8, h: 8 }]]),
    c("off-short", "presenceOff", ["normal", 47.5, 10, 0, 0]),
    c("off-rare", "presenceOff", ["rare", 47.5, 40, 0, 10]),
    c("off-often", "presenceOff", ["often", 47.5, 40, 5, 10]),
    // The idle cadence of `spriteFor("idle", t)`: two idles and the blink of
    // each 3.4 s window, sampled around every edge.
    c("idleFrames", "idleFrames", [[0, 0.4, 0.79, 0.8, 1.2, 1.59, 1.6, 2.4, 3.19, 3.2, 3.21, 3.39, 3.4, 4.2]]),
    c("gesture-greet", "pageGesture", ["greet"]),
    c("gesture-inspectSpot", "pageGesture", ["inspectSpot"]),
    // A newly covering control: the pose inside the obstacle loses its cell;
    // the closest free cell below the wall is the escape, and a page of content
    // is a trap.
    c("covered-free", "covered", [200, 80, [{ x: 0, y: 0, w: 200, h: 40 }], 100, 60, 40]),
    c("covered-escape", "covered", [200, 80, [{ x: 0, y: 0, w: 200, h: 40 }], 100, 20, 40]),
    c("covered-trapped", "covered", [200, 80, [{ x: 0, y: 0, w: 200, h: 80 }], 100, 20, 40]),
    c("sprite-idle0", "sprite", ["idle0"]),
    // Every named pose, so a typo in any frame of the art fails the golden
    // instead of waiting for a caller that paints it.
    c("sprite-table", "spriteTable", [[
      "idle0", "idle1", "blink", "walk0", "walk1", "walk2", "walk3",
      "inspect", "curious", "happy0", "happy1", "wave0", "wave1",
      "shy", "clean0", "clean1", "rest0", "rest1", "sleep0", "sleep1",
      "startled", "nibble0", "nibble1",
    ]]),
    c("sprite-unknown", "sprite", ["no-such-pose"]),
  ],
};
