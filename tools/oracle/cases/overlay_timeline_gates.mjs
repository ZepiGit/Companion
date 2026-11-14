// Golden cases for the shell's decision about the two row groups of `#timers`:
// the switches (`timers_v1`, `inhibitors_v1`), the hold keys (`overlayHold_v1`
// with the `global-key` set), the master switch and the evidence age. The real
// getters of ui/shared.js and the real `renderTimers` of ui/overlay.js run
// (bridge in _timeline.mjs) and the recorded value is what the axis shows. The
// overlay crate checks that its gates open exactly the rows recorded here;
// `overlay_timeline` pins the rows themselves.

import "./_timeline.mjs";

const call = (id, spec) => ({ id, fn: "Date.__timelineOracle", args: [spec] });

// One live payload with both groups: a quiet dragon (4:10), a dead enemy
// (0:25) and two inhibitors (ORDER bot 0:50, CHAOS top 1:40).
const LIVE = {
  inGame: true, mode: "RIFT", gameMode: "CLASSIC", queueId: 420, mapId: 11, mapNumber: 11,
  mapTerrain: "Default", gameId: 42, sessionKey: "lcd:42:1", gameTime: 900, team: "ORDER",
  players: [{ champion: "Zed", team: "CHAOS", respawn: 25 }],
  events: [
    { id: 1, name: "DragonKill", time: 850, dragon: "Infernal", inhib: "", killerTeam: "ORDER", inhibTeam: null, inhibLane: null },
    { id: 4, name: "InhibKilled", time: 650, dragon: "", inhib: "Barracks", killerTeam: "CHAOS", inhibTeam: "ORDER", inhibLane: "bot" },
    { id: 5, name: "InhibKilled", time: 700, dragon: "", inhib: "Barracks", killerTeam: "ORDER", inhibTeam: "CHAOS", inhibLane: "top" },
  ],
  hud: { gameForeground: true }, observedAtUnixMs: 1,
};

const json = JSON.stringify;
const hold = (timers, inhibitors) => json({ timers, inhibitors });
const always = { mode: "always", key: "Tab" };
const holdOn = (key) => ({ mode: "hold", key });
const gate = (id, extra) => call(id, { lives: [LIVE], ...extra });

export default {
  module: "overlay_timeline_gates",
  scripts: [],
  cases: [
    // Switches: default on, off only at the literal "0".
    gate("both-always", { store: { overlayHold_v1: hold(always, always) } }),
    gate("timers-switch-off", { store: { overlayHold_v1: hold(always, always), timers_v1: "0" } }),
    gate("inhibitors-switch-off", { store: { overlayHold_v1: hold(always, always), inhibitors_v1: "0" } }),
    gate("both-switches-off", { store: { overlayHold_v1: hold(always, always), timers_v1: "0", inhibitors_v1: "0" } }),
    gate("switch-value-one-is-on", { store: { overlayHold_v1: hold(always, always), timers_v1: "1", inhibitors_v1: "1" } }),
    gate("switch-value-garbage-is-on", { store: { overlayHold_v1: hold(always, always), timers_v1: "off", inhibitors_v1: "" } }),
    gate("timers-switch-off-inhibitors-key-missing", { store: { overlayHold_v1: hold(always, always), timers_v1: "0" } }),

    // Holds: default hold on Tab, one key per group.
    gate("no-hold-config-and-no-key", {}),
    gate("no-hold-config-tab-opens-both", { downKeys: ["Tab"] }),
    gate("separate-keys-none-down", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")) } }),
    gate("separate-keys-timer-key", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")) }, downKeys: ["Tab"] }),
    gate("separate-keys-inhibitor-key", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")) }, downKeys: ["X"] }),
    gate("separate-keys-both-down", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")) }, downKeys: ["Tab", "X"] }),
    gate("separate-keys-other-key", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")) }, downKeys: ["F8"] }),
    gate("timers-always-inhibitors-hold-no-key", { store: { overlayHold_v1: hold(always, holdOn("X")) } }),
    gate("timers-hold-inhibitors-always-no-key", { store: { overlayHold_v1: hold(holdOn("Tab"), always) } }),
    gate("one-key-shared-by-both", { store: { overlayHold_v1: hold(holdOn("F9"), holdOn("F9")) }, downKeys: ["F9"] }),
    gate("hold-entry-missing-for-inhibitors", { store: { overlayHold_v1: json({ timers: always }) } }),
    gate("hold-entry-missing-for-timers", { store: { overlayHold_v1: json({ inhibitors: always }) } }),
    gate("hold-mode-unknown-reads-as-hold", { store: { overlayHold_v1: hold({ mode: "sometimes", key: "Tab" }, { mode: "sometimes", key: "Tab" }) } }),
    gate("hold-key-not-a-string-reads-as-tab", { store: { overlayHold_v1: hold({ mode: "hold", key: 5 }, { mode: "hold", key: "" }) }, downKeys: ["Tab"] }),
    gate("hold-config-is-not-json", { store: { overlayHold_v1: "{" }, downKeys: ["Tab"] }),
    gate("hold-config-is-not-json-no-key", { store: { overlayHold_v1: "{" } }),
    gate("hold-config-is-an-array", { store: { overlayHold_v1: "[]" }, downKeys: ["Tab"] }),
    gate("timers-hold-open-timers-switch-off", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")), timers_v1: "0" }, downKeys: ["Tab"] }),
    gate("inhibitors-hold-open-inhibitors-switch-off", { store: { overlayHold_v1: hold(holdOn("Tab"), holdOn("X")), inhibitors_v1: "0" }, downKeys: ["X"] }),

    // Master switch and evidence age.
    gate("master-off", { store: { overlayHold_v1: hold(always, always) }, master: false }),
    gate("stale-evidence-keeps-the-timer-rows-and-drops-the-inhibitors", { store: { overlayHold_v1: hold(always, always) }, fresh: false }),
    gate("stale-evidence-inhibitors-only-hides", { store: { overlayHold_v1: hold(always, always), timers_v1: "0" }, fresh: false }),
    gate("stale-evidence-timers-only", { store: { overlayHold_v1: hold(always, always), inhibitors_v1: "0" }, fresh: false }),
  ],
};
