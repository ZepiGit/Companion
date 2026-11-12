// Golden cases for the `overlay_panels` module of companion-core (the panel
// position and hold helpers of ui/shared.js).
//
// shared.js declares const LolData at top level, so loadUi() puts it in the
// context's lexical scope and the runner's dotted path resolves it. Every case
// calls a real method: clampPanelPos, holdConfigFor, panelHoldVisible and
// distinctHoldKeys. panelHoldVisible takes a Set, which JSON cannot carry, so
// those cases go through a one-line wrapper that shared.js does not have. The
// wrapper is declared as a lexical const in the same context by the source
// below, which the runner loads because it is listed in scripts — no: the
// runner only loads files under ui/. So the wrapper lives in ui? No. It lives
// here and the cases that need it name a function this module installs.
//
// Practical resolution: the runner evaluates the case function inside the
// sandbox loadUi built from `scripts`. A function only exists there if a loaded
// script declared it. shared.js does not declare one. The Set cases are
// therefore recorded by calling panelHoldVisible with a Set that the case
// builds inline — a case `fn` may be any expression, and the runner evaluates
// `(${fn}).apply(receiver, args)`. An arrow expression has no useful receiver
// but calls LolData by name, which the lexical scope resolves.

const call = (id, fn, args) => ({ id, fn, args });

// Evaluated in the loadUi context, where LolData is a lexical const. The arrow
// ignores its receiver and calls the real method.
const HOLD = "(mode, key, down) => LolData.panelHoldVisible({ mode, key }, new Set(down))";

const cases = [
  call("clamp-inside", "LolData.clampPanelPos", [100, 50, 200, 60, 1920, 1080]),
  call("clamp-past-edges", "LolData.clampPanelPos", [1900, 1060, 200, 60, 1920, 1080]),
  call("clamp-negative", "LolData.clampPanelPos", [-30, -5, 200, 60, 1920, 1080]),
  call("clamp-panel-larger-than-view", "LolData.clampPanelPos", [50, 50, 300, 200, 200, 100]),
  call("clamp-exact-edge", "LolData.clampPanelPos", [1720, 1020, 200, 60, 1920, 1080]),
  call("clamp-zero-panel", "LolData.clampPanelPos", [10, 10, 0, 0, 1920, 1080]),
  call("clamp-nan", "LolData.clampPanelPos", [NaN, 10, 200, 60, 1920, 1080]),

  call("hold-missing", "LolData.holdConfigFor", [{}, "panel"]),
  call("hold-null-store", "LolData.holdConfigFor", [null, "panel"]),
  call("hold-always", "LolData.holdConfigFor", [{ panel: { mode: "always", key: "Shift" }, timers: { mode: "hold", key: "X" } }, "panel"]),
  call("hold-custom-key", "LolData.holdConfigFor", [{ panel: { mode: "always", key: "Shift" }, timers: { mode: "hold", key: "X" } }, "timers"]),
  call("hold-broken-mode", "LolData.holdConfigFor", [{ panel: { mode: "weird" } }, "panel"]),
  call("hold-empty-key", "LolData.holdConfigFor", [{ panel: { mode: "always", key: "" } }, "panel"]),
  call("hold-jungle-route-default", "LolData.holdConfigFor", [{}, "jungle-route"]),
  call("hold-jungle-route-stored", "LolData.holdConfigFor", [{ "jungle-route": { mode: "always", key: "X" } }, "jungle-route"]),
  call("hold-inhibitors-default", "LolData.holdConfigFor", [{}, "inhibitors"]),
  call("hold-inhibitors-stored", "LolData.holdConfigFor", [{ inhibitors: { mode: "always", key: "X" } }, "inhibitors"]),
  call("hold-number-key", "LolData.holdConfigFor", [{ panel: { mode: "hold", key: 9 } }, "panel"]),

  call("visible-always", HOLD, ["always", "Tab", []]),
  call("visible-hold-up", HOLD, ["hold", "Tab", []]),
  call("visible-hold-down", HOLD, ["hold", "Tab", ["Tab"]]),
  call("visible-other-key", HOLD, ["hold", "Tab", ["Shift"]]),

  call("keys-dedup", "LolData.distinctHoldKeys", [
    { panel: { mode: "hold", key: "Tab" }, skills: { mode: "hold", key: "Tab" }, itemdiff: { mode: "always", key: "Shift" }, timers: { mode: "hold", key: "X" } },
    ["panel", "skills", "itemdiff", "timers"],
  ]),
  call("keys-default-tab", "LolData.distinctHoldKeys", [{}, ["panel", "timers"]]),
  call("keys-jungle-route", "LolData.distinctHoldKeys", [
    { "jungle-route": { mode: "hold", key: "F9" } },
    ["panel", "skills", "itemdiff", "wards", "timers", "inhibitors", "jungler", "jungle-route"],
  ]),
  call("keys-empty", "LolData.distinctHoldKeys", [{}, []]),
];

export default { module: "overlay_panels", scripts: ["shared.js"], cases };
