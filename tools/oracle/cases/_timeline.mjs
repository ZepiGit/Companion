// Shared bridge of the timeline cases (`overlay_timeline`, which feeds the
// pure model, and `overlay_timeline_gates`, which feeds the shell's gates).
//
// `#timers` of ui/overlay.js is DOM work, so the real source runs against a
// small fake DOM: the bridge slices the timeline block (`timerRowsData`,
// `axisGeom`, `axisY`, `isEvent`, `placeEvents`, `renderTimers`), the evidence
// gates (`liveEvidenceAllowed`, `inhibContextAllowed`, `inhibitorTimers`), the
// hold readers and the clock-direction check of the `live` listener out of
// ui/overlay.js and evaluates them in a private context that also holds the
// real shared.js, i18n.js, minimap-timers.js and inhibitor-timers.js. What the
// functions leave in the fake `#timers` is what gets recorded. Nothing in the
// bridge computes a result of its own.
//
// One op, `Date.__timelineOracle(spec)`. `spec`:
//
//   lives        the `live` payloads handed over one after the other (the
//                in-place update path of a later tick); the last one is
//                recorded, `liveClockBackwards` follows the real listener
//   innerHeight  `window.innerHeight`, which scales the axis
//   store        key -> raw string, as AppStorage keeps it
//   timers, inhibitors
//                set: the two group decisions are given (switch and hold both
//                open); absent: the real getters read `store` and `downKeys`
//   downKeys     keys held down (absent decisions only)
//   master       `overlaysAllowed()` (default true)
//   fresh        `liveRemainingMs() !== null` (default true)

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");
const read = (name) => readFileSync(join(UI_DIR, name), "utf8");

const SHARED = read("shared.js");
const I18N_SOURCE = read("i18n.js");
const MINIMAP_TIMERS = read("minimap-timers.js");
const INHIBITOR_TIMERS = read("inhibitor-timers.js");
const OVERLAY = read("overlay.js");

function between(source, from, to, label) {
  const start = source.indexOf(from);
  const end = source.indexOf(to, start);
  if (start < 0 || end < 0) throw new Error(`oracle: ${label} moved in its source file`);
  return source.slice(start, end);
}

const TIMELINE_SOURCE = between(OVERLAY, "const TIMER_MODES", "// Skill order (read-only)", "the timeline");
const EVIDENCE_SOURCE = between(
  OVERLAY,
  "// mapNumber is the raw map gate.",
  "function validRelicSnapshot",
  "the evidence gates",
);
const HOLD_SOURCE = between(
  OVERLAY,
  "function timersHoldVisible()",
  "// Apply DPI exactly once",
  "the hold readers",
);
const BACKWARDS_SOURCE = between(
  OVERLAY,
  "  // A game clock that runs backwards",
  "  // Observation runs independently of the display",
  "the clock direction check",
);

// Just enough DOM for the timeline code: elements with a class name, children,
// text and a style bag. The code only ever touches these members.
function makeElement(tag) {
  return {
    tagName: tag,
    className: "",
    hidden: false,
    textContent: "",
    style: {},
    children: [],
    set innerHTML(value) {
      if (value !== "") throw new Error("oracle DOM: innerHTML only clears");
      this.children.length = 0;
    },
    appendChild(node) {
      this.children.push(node);
      return node;
    },
  };
}

const px = (value) => Number(String(value).replace(/px$/, ""));
const classes = (node) => node.className.split(/\s+/).filter(Boolean);

// What the fake `#timers` shows, in the terms the Rust model uses: the axis
// height, the three grid ticks, the quiet markers with their text, and the
// event rows with the marker beside each.
function project(box) {
  if (box.hidden || box.children.length === 0) return { hidden: true };
  const [axis] = box.children;
  const out = { hidden: false, height: px(axis.style.height), grid: [], nowLabel: null, quiets: [], events: [] };
  const nodes = axis.children;
  for (let i = 0; i < nodes.length; i++) {
    const [kind, ...rest] = classes(nodes[i]);
    if (kind === "tmx-grid") out.grid.push(px(nodes[i].style.top));
    else if (kind === "tmx-nowlbl") out.nowLabel = nodes[i].textContent;
    else if (kind === "tmx-mark") {
      const mark = nodes[i];
      const next = nodes[++i];
      const [nextKind, ...nextRest] = classes(next);
      if (nextKind === "tmx-quiet") {
        out.quiets.push({ y: px(next.style.top), markY: px(mark.style.top), markCls: rest.join(" "), text: next.textContent });
      } else {
        out.events.push({
          cls: nextRest.join(" "),
          markCls: rest.join(" "),
          y: px(next.style.top),
          height: px(next.style.height),
          markY: px(mark.style.top),
          lbl: next.children[0].textContent,
          val: next.children[1].textContent,
        });
      }
    }
  }
  return out;
}

function render(spec) {
  const store = { ...(spec.store ?? {}) };
  const box = makeElement("div");
  box.hidden = true;
  const window = { innerHeight: spec.innerHeight ?? 1080 };
  const sandbox = {
    AppStorage: {
      getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
      setItem: (key, value) => {
        store[key] = String(value);
      },
      removeItem: (key) => {
        delete store[key];
      },
    },
    navigator: { language: "en_US" },
    fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
    setTimeout: () => 0,
    clearTimeout: () => {},
    console,
    Date: FixedDate,
    window,
    document: { createElement: makeElement, getElementById: (id) => (id === "timers" ? box : null) },
    __master: spec.master ?? true,
    __fresh: spec.fresh ?? true,
    __downKeys: spec.downKeys ?? [],
    __lives: structuredClone(spec.lives),
  };
  vm.createContext(sandbox);
  vm.runInContext(SHARED, sandbox, { filename: "ui/shared.js" });
  vm.runInContext(I18N_SOURCE, sandbox, { filename: "ui/i18n.js" });
  vm.runInContext(MINIMAP_TIMERS, sandbox, { filename: "ui/minimap-timers.js" });
  vm.runInContext(INHIBITOR_TIMERS, sandbox, { filename: "ui/inhibitor-timers.js" });

  const given = "timers" in spec || "inhibitors" in spec;
  // Given decisions replace the real getters and hold readers; the other
  // gates (map, session, foreground, clock) stay the real code.
  const decisions = given
    ? `LolData.getTimersEnabled = () => ${JSON.stringify(spec.timers ?? false)};
       LolData.getInhibitorsEnabled = () => ${JSON.stringify(spec.inhibitors ?? false)};
       const timersHoldVisible = () => true;
       const inhibitorsHoldVisible = () => true;`
    : HOLD_SOURCE;
  vm.runInContext(
    `let moving = false;
     const overlaysAllowed = () => __master;
     let lastLive = null;
     let liveClockBackwards = false;
     const downKeys = new Set(__downKeys);
     function liveRemainingMs() { return __fresh ? 500 : null; }
     ${decisions}
     ${TIMELINE_SOURCE}
     ${EVIDENCE_SOURCE}
     for (const payload of __lives) {
       const previous = lastLive;
       lastLive = payload;
       ${BACKWARDS_SOURCE}
       renderTimers(lastLive);
     }`,
    sandbox,
    { filename: "ui/overlay.js" },
  );
  return project(box);
}

FixedDate.__timelineOracle = render;
