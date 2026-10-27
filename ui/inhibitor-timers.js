// Inhibitor timers for the minimap. `model` is pure: game time is an argument and every
// deadline is Riot EventTime + 300 s on both maps. Team and lane come from the backend
// normalizer (live_client.rs: inhibTeam / inhibLane). The raw `inhib` field is kept for
// backward compatibility and is never read.
//
// Geometry is used as delivered by MinimapGeometry.resolveGeometry (CSS px, client-local),
// which alone applies flip, DPI and GlobalScale. The caller places the host at the CSS
// client origin. `el` and `window.MinimapGeometry` are resolved only at render time.
(() => {
  "use strict";

  const DURATION_S = 300;
  const TEAMS = ["ORDER", "CHAOS"];
  const LANES = ["top", "mid", "bot"];
  // Stable output order: ORDER top/mid/bot, then CHAOS top/mid/bot.
  const KEYS = TEAMS.flatMap(team => LANES.map(lane => `${team}:${lane}`));
  // Anchor keys match the calibrations in ui/minimap-timers.js:
  // T1 = ORDER, T2 = CHAOS, L/C/R = top/mid/bot.
  const ANCHOR_TEAM = { ORDER: "T1", CHAOS: "T2" };
  const ANCHOR_LANE = { top: "L", mid: "C", bot: "R" };
  // OP.GG text outline: eight directions, blur 0 (LoL.c4a25cd8.bundle.js:4921).
  const SHADOW_DIRS = [[-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0]];

  const finite = x => typeof x === "number" && Number.isFinite(x);
  const isObject = x => x !== null && typeof x === "object" && !Array.isArray(x);
  const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const validRect = r => isObject(r) && finite(r.x) && finite(r.y)
    && finite(r.width) && finite(r.height) && r.width > 0 && r.height > 0;

  // m:ss without a leading zero on minutes. remaining > 0 guarantees seconds >= 1,
  // so it never shows 0:00.
  function formatLabel(remaining) {
    const seconds = Math.ceil(remaining);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  }

  // Only a numeric `live.mapNumber` selects the map, and it must match `live.mapId`.
  // There is no fallback to an LCU map. The caller owns the mode, queue and session
  // gates. The input is not modified.
  function model(live, nowGameTime) {
    if (!finite(nowGameTime) || nowGameTime < 0) return [];
    if (!isObject(live) || live.inGame !== true || !Array.isArray(live.events)) return [];
    const map = live.mapNumber;
    if ((map !== 11 && map !== 12) || live.mapId !== map) return [];

    // Per canonical team:lane the event with the latest time wins, regardless of
    // array order, raw alias or event ID. On a tie, respawn wins (the conservative choice).
    const latest = new Map();
    for (const ev of live.events) {
      if (!isObject(ev)) continue;
      const respawn = ev.name === "InhibRespawned";
      if (!respawn && ev.name !== "InhibKilled") continue;
      if (!finite(ev.time) || ev.time < 0 || ev.time > nowGameTime) continue;
      if (!TEAMS.includes(ev.inhibTeam) || !LANES.includes(ev.inhibLane)) continue;
      if (map === 12 && ev.inhibLane !== "mid") continue;
      const key = `${ev.inhibTeam}:${ev.inhibLane}`;
      const prev = latest.get(key);
      if (!prev || ev.time > prev.time || (ev.time === prev.time && respawn && !prev.respawn)) {
        latest.set(key, { time: ev.time, respawn });
      }
    }

    const timers = [];
    for (const key of KEYS) {
      const last = latest.get(key);
      if (!last || last.respawn) continue;
      const expiresAtGameTime = last.time + DURATION_S;
      const remaining = expiresAtGameTime - nowGameTime;
      if (!finite(expiresAtGameTime) || !finite(remaining) || remaining <= 0) continue;
      const [team, lane] = key.split(":");
      timers.push({
        key, team, lane, mapId: map,
        anchorKey: `inhib:${ANCHOR_TEAM[team]}:${ANCHOR_LANE[lane]}`,
        expiresAtGameTime, remaining, label: formatLabel(remaining),
      });
    }
    return timers;
  }

  function validTimer(t) {
    return isObject(t) && typeof t.key === "string" && KEYS.includes(t.key)
      && (t.mapId === 11 || t.mapId === 12) && typeof t.anchorKey === "string"
      && finite(t.remaining) && t.remaining > 0 && typeof t.label === "string" && t.label !== "";
  }

  // Timer position in CSS px inside the host. Point anchors (user or Map12 measure
  // points) win and mark the center. Without a point, only Map11 falls back to the
  // OP.GG 280-unit text box (`top` is its upper edge). Otherwise null, no substitute.
  function placement(timer, geometry, G) {
    const css = geometry.css;
    const point = isObject(geometry.anchors) && hasOwn(geometry.anchors, timer.anchorKey)
      ? geometry.anchors[timer.anchorKey] : null;
    if (isObject(point) && finite(point.x) && finite(point.y)
      && point.x >= 0 && point.x <= 1 && point.y >= 0 && point.y <= 1) {
      return { left: css.x + point.x * css.width, top: css.y + point.y * css.height,
        transform: "translate(-50%, -50%)" };
    }
    if (timer.mapId !== 11) return null;
    const box = G.projectAnchor280(css, G.INHIBITOR_ANCHORS_280[timer.key]);
    if (!box) return null;
    return { left: box.centerX, top: box.top, width: box.width, transform: "translateX(-50%)" };
  }

  // OP.GG inhibitor style (LoL.c4a25cd8.bundle.js:4921): eight scaled shadows and
  // 280-unit text boxes. The deadline still comes from Riot EventTime, not from the
  // local receive time. `host` belongs only to this renderer. Each call replaces its
  // children completely, so a stale state never stays behind.
  function render(host, timers, geometry) {
    if (!host) return;
    const spans = [];
    if (Array.isArray(timers) && isObject(geometry) && validRect(geometry.css)) {
      const G = window.MinimapGeometry;
      const q = geometry.css.width / 280;
      const seen = new Set();
      for (const timer of timers) {
        if (!validTimer(timer) || seen.has(timer.key)) continue;
        const pos = placement(timer, geometry, G);
        if (!pos) continue;
        seen.add(timer.key);
        const span = el("span", "inhibitor-timer", timer.label);
        span.dataset.key = timer.key;
        span.dataset.source = "live";
        const s = span.style;
        s.position = "absolute";
        s.left = `${pos.left}px`;
        s.top = `${pos.top}px`;
        s.width = `${pos.width !== undefined ? pos.width : 24 * q}px`;
        s.transform = pos.transform;
        s.fontSize = `${10 * q}px`;
        s.fontWeight = "bold";
        s.color = "#fff";
        s.fontFamily = "Roboto, sans-serif";
        s.lineHeight = "normal";
        s.textAlign = "center";
        s.textShadow = SHADOW_DIRS.map(([dx, dy]) => `${dx * q}px ${dy * q}px 0px #1c1c1f`).join(", ");
        s.pointerEvents = "none";
        spans.push(span);
      }
    }
    host.replaceChildren(...spans);
    host.hidden = spans.length === 0;
  }

  window.InhibitorTimers = Object.freeze({ model, render });
})();
