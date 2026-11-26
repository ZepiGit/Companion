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
function sprite(key) { return frame(key); }
function spriteTable(keys) { return keys.map((key) => frame(key)); }
`;

const lifted = `
${compositor}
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
const budgetTarget = () => ({ rare: 0.45, normal: 0.65, often: 0.8 })[S.freq] || 0.65;
${slice("function offDuration()", "function reactTo")}
function presenceOff(freq, inTarget, vis, behind, off) {
  S = { freq };
  s.inTarget = inTarget;
  s.budget = { vis, behind, off };
  return offDuration();
}
function biteDelay(meals) {
  BOND = { mealsAccepted: meals };
  return meals >= 6 ? .45 : meals >= 3 ? .65 : meals ? .8 : .95;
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
    c("bite-stranger", "biteDelay", [0]),
    c("bite-familiar", "biteDelay", [3]),
    c("bite-tame", "biteDelay", [6]),
  ],
};
