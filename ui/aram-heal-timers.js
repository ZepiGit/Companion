// ARAM heal relic countdowns (Map12). Shows only observed present-to-absent
// transitions from the `relic-timers` snapshot (WGC capture, backend relic_tracker.rs).
// No first spawn, no manual start, no clock of its own.
//
//
//  - model(snapshot, live): pure function. No DOM, no state kept between calls.
//  - render(host, timers, geometry): the only DOM surface. It takes model rows and
//    the geometry object returned unchanged by the MinimapGeometry lookup.
//
// Integration boundary: the `relic-timers` event subscription, getter hydration,
// revision, session and freshness gates (TTL 1200 ms), master, hold and visibility
// checks, and the host position belong to the integration layer. This module
// registers no listeners, starts no intervals, calls no Tauri API and reads no wall clock.
//
// Blitz-Legacy-Zahlstil nach spec-aram-heal.md §7/9: ceil, Sekunden unter 60, vier
// diagonale physische 1px-Schatten. Schriftfamilie Companion-Fallback; die sichtbare
// Datenquelle und Anker stammen nicht aus Blitz-Speicher.
(() => {
  "use strict";

  const IDS = Object.freeze(["heal:1", "heal:2", "heal:3", "heal:4"]);
  const ASSUMPTION = "wiki-beam-2.5s";
  // 2.5 s beam phase (wiki assumption, code `wiki-beam-2.5s`) plus 90 s respawn from pickup.
  // Used only to check the backend value; the UI never creates a deadline.
  const SPAWN_OFFSET = 92.5;
  const TOLERANCE = 1e-9;
  // Blitz legacy colours (spec-aram-heal.md §9): normal, gold below 30 s.
  const COLOR_NORMAL = "#E2E4E9";
  const COLOR_GOLD = "#F0BD69";
  const CLASS_NAME = "aram-heal-timer";
  // Font size: 5 % of the physical minimap width (a style target, not a coordinate source).
  const FONT_RATIO = 0.05;
  // Companion fallback: the Blitz font family and weight are not documented.
  const FONT_FAMILY = "Consolas, monospace";
  const FONT_WEIGHT = "400";
  const OUTLINE_COLOR = "#000000";

  const finite = x => typeof x === "number" && Number.isFinite(x);
  const isObject = x => x !== null && typeof x === "object" && !Array.isArray(x);
  const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const nonEmptyString = x => typeof x === "string" && x.length > 0;

  // Format is applied after one ceil: under 60 plain seconds, otherwise m:ss without a
  // leading minute zero. The native source rounds before formatting (spec-aram-heal.md:189),
  // so a remainder of 29.1 still shows "30" and 59.1 shows "1:00".
  function labelFor(seconds) {
    if (seconds < 60) return String(seconds);
    const rest = seconds % 60;
    return Math.floor(seconds / 60) + ":" + (rest < 10 ? "0" : "") + rest;
  }
  // Boundary 30 is strict: 30 stays normal, 29 is gold.
  const colorFor = seconds => (seconds < 30 ? COLOR_GOLD : COLOR_NORMAL);

  function liveContext(live) {
    if (!isObject(live) || live.inGame !== true) return null;
    // No fallback to mapId: a missing or mismatched mapNumber shows nothing.
    if (live.mapNumber !== 12 || live.mapId !== live.mapNumber) return null;
    if (!nonEmptyString(live.sessionKey) || !finite(live.gameTime) || live.gameTime < 0) return null;
    return { sessionKey: live.sessionKey, gameTime: live.gameTime };
  }

  // One relic row to a model entry, or null. Fail closed: nothing is repaired,
  // and the UI computes no new deadline.
  function timerFrom(row, ctx) {
    if (row.state !== "absent" || row.assumption !== ASSUMPTION) return null;
    const pickup = row.pickupGameTime, next = row.nextSpawnGameTime;
    if (!finite(pickup) || !finite(next) || pickup < 0 || pickup > ctx.gameTime) return null;
    if (!(Math.abs(next - (pickup + SPAWN_OFFSET)) <= TOLERANCE)) return null;
    // Raw difference to game time. A game pause holds game time, so the countdown holds too.
    const remaining = next - ctx.gameTime;
    if (!finite(remaining) || !(remaining > 0)) return null;
    const seconds = Math.ceil(remaining);
    return Object.freeze({
      id: row.id, sessionKey: ctx.sessionKey, pickupGameTime: pickup, nextSpawnGameTime: next,
      assumption: ASSUMPTION, remaining, seconds, label: labelFor(seconds), color: colorFor(seconds),
    });
  }

  function model(snapshot, live) {
    if (!isObject(snapshot) || snapshot.schemaVersion !== 1 || snapshot.status !== "tracking"
      || !Array.isArray(snapshot.relics) || !Number.isSafeInteger(snapshot.revision) || snapshot.revision < 0) return [];
    const ctx = liveContext(live);
    // Session identity comes only from sessionKey, never from gameId, map or wall clock.
    if (!ctx || !nonEmptyString(snapshot.sessionKey) || snapshot.sessionKey !== ctx.sessionKey) return [];
    const byId = new Map();
    for (const row of snapshot.relics) {
      if (!isObject(row) || !IDS.includes(row.id)) continue;
      // A duplicate ID is contradictory: both rows with that ID are dropped.
      byId.set(row.id, byId.has(row.id) ? null : row);
    }
    const out = [];
    for (const id of IDS) {
      const row = byId.get(id);
      const timer = row ? timerFrom(row, ctx) : null;
      if (timer) out.push(timer);
    }
    return out;
  }

  // Check a model row. Corrupt rows are never drawn; label and colour must match
  // `seconds` exactly (one formatting source of truth).
  function validTimer(t) {
    if (!isObject(t) || !IDS.includes(t.id) || t.assumption !== ASSUMPTION) return false;
    if (!finite(t.remaining) || !(t.remaining > 0) || !Number.isSafeInteger(t.seconds) || t.seconds <= 0) return false;
    if (Math.ceil(t.remaining) !== t.seconds) return false;
    return t.label === labelFor(t.seconds) && t.color === colorFor(t.seconds);
  }

  function validRect(r) {
    return isObject(r) && finite(r.x) && finite(r.y) && finite(r.width) && finite(r.height)
      && r.width > 0 && r.height > 0;
  }

  // Geometry to draw measures, or null. Only measured or user sources qualify;
  // formula or missing geometry never yields relic positions.
  function viewFrom(geometry) {
    if (!isObject(geometry) || (geometry.source !== "user" && geometry.source !== "measured")) return null;
    const { physical, css, anchors } = geometry;
    if (!validRect(physical) || !validRect(css) || !isObject(anchors)) return null;
    // css is client-local and already divided by dpi. DPI is used only for physical
    // font and outline units; both axes must give the same ratio.
    const dpi = physical.width / css.width;
    const dpiY = physical.height / css.height;
    if (!finite(dpi) || dpi <= 0 || !finite(dpiY) || Math.abs(dpi - dpiY) > TOLERANCE) return null;
    // Native rounding to whole physical pixels before CSS scaling. No clamp.
    const fontPx = Math.round(FONT_RATIO * physical.width) / dpi;
    if (!finite(fontPx) || fontPx <= 0) return null;
    return { css, anchors, fontPx, outline: 1 / dpi };
  }

  // Four diagonal shadows, each 1 physical pixel (CSS offset 1/dpi), blur 0, black.
  // No text stroke and no eight-way shadow.
  function outlineShadow(o) {
    const n = -o + "px", p = o + "px";
    return [[n, n], [p, n], [n, p], [p, p]].map(d => d[0] + " " + d[1] + " 0 " + OUTLINE_COLOR).join(", ");
  }

  function placeFor(view, id) {
    if (!hasOwn(view.anchors, id)) return null;
    const a = view.anchors[id];
    if (!isObject(a) || !finite(a.x) || !finite(a.y) || a.x < 0 || a.x > 1 || a.y < 0 || a.y > 1) return null;
    // Centre point taken directly from the normalised anchor. No +12, no 280-px offset, no mirroring.
    return { left: view.css.x + a.x * view.css.width, top: view.css.y + a.y * view.css.height };
  }

  function drawables(timers, view) {
    if (!view || !Array.isArray(timers)) return [];
    const seen = new Map();
    for (const t of timers) {
      if (!isObject(t) || !IDS.includes(t.id)) continue;
      seen.set(t.id, seen.has(t.id) ? null : t);
    }
    const out = [];
    for (const id of IDS) {
      const t = seen.get(id);
      if (!t || !validTimer(t)) continue;
      const place = placeFor(view, id);
      if (place) out.push({ timer: t, left: place.left, top: place.top });
    }
    return out;
  }

  function style(node, d, view, shadow) {
    const s = node.style;
    s.position = "absolute";
    s.display = "block";
    s.left = d.left + "px";
    s.top = d.top + "px";
    s.transform = "translate(-50%, -50%)";
    s.whiteSpace = "nowrap";
    s.lineHeight = "1";
    s.fontFamily = FONT_FAMILY;
    s.fontWeight = FONT_WEIGHT;
    s.fontSize = view.fontPx + "px";
    s.color = d.timer.color;
    s.textAlign = "center";
    s.textShadow = shadow;
    s.pointerEvents = "none";
    // Origin is WGC capture, never the live API or manual.
    node.dataset.relicId = d.timer.id;
    node.dataset.source = "capture";
    node.dataset.assumption = d.timer.assumption;
  }

  function render(host, timers, geometry) {
    if (!host || typeof host !== "object" || !host.children || typeof host.appendChild !== "function") return;
    const view = viewFrom(geometry);
    const wanted = new Map();
    for (const d of drawables(timers, view)) wanted.set(d.timer.id, d);
    // Keyed reconciliation: touch only our own spans; sibling nodes in the host stay.
    const existing = new Map();
    for (const node of Array.from(host.children)) {
      if (!node.classList || !node.classList.contains(CLASS_NAME)) continue;
      const id = node.dataset ? node.dataset.relicId : undefined;
      if (wanted.has(id) && !existing.has(id)) existing.set(id, node);
      else node.remove();
    }
    const shadow = view ? outlineShadow(view.outline) : "";
    for (const [id, d] of wanted) {
      const node = existing.get(id) || el("span", CLASS_NAME, d.timer.label);
      // Label always via textContent (el()), never as HTML.
      if (node.textContent !== d.timer.label) node.textContent = d.timer.label;
      style(node, d, view, shadow);
      if (!node.parentNode) host.appendChild(node);
    }
    host.hidden = wanted.size === 0;
  }

  window.AramHealTimers = Object.freeze({ model, render });
})();
