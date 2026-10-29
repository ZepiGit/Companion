// Static jungle route for the player. Only the local map 11 player who has Smite sees a recommended camp
// sequence with numbers and target times, and only after an explicit opt-in.
//
// Origin and limits:
//  - The route is a static public recommendation (Blitz junglePaths, delivered by the backend through
//    get_jungle_route). The module has no native progress data. It never claims a camp is reached or cleared,
//    computes no remaining time, and never recolors a step once its target time has passed. Companion does not
//    invent state it cannot observe.
//  - The enemy jungle tracker (ui/jungle-tracker.js) is neither read nor changed. The camp mapping here is
//    independent of that tracker's camp indices.
//  - This module does not register or start itself. Loading it touches no Tauri, storage or timer APIs. The
//    controller receives the provider by injection.
//
// Drawing ratios: 13*S (radius), 16*S (font), 3.5*S (line) and 5*S (ring) come from the public Blitz drawing
// ratios. The 7 and 10 px minimums are a readability floor of Companion's own, not a constant from another product.
(() => {
  "use strict";

  const SOURCE = "blitz-junglePaths";
  const TTL_MS = 1200;
  const TIMEOUT_GRACE_S = 45;
  const WORLD_SIZE = 14850;
  const MAX_DATE_MS = 8640000000000000;
  const ORANGE = `rgba(255,148,23,${120 / 255})`;
  const WHITE = `rgba(255,255,255,${120 / 255})`;
  const SVG_NS = "http://www.w3.org/2000/svg";

  const finite = x => typeof x === "number" && Number.isFinite(x);
  const isObject = x => x !== null && typeof x === "object" && !Array.isArray(x);
  const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);

  function deepFreeze(value) {
    if (value !== null && typeof value === "object" && !Object.isFrozen(value)) {
      Object.freeze(value);
      for (const k of Object.keys(value)) deepFreeze(value[k]);
    }
    return value;
  }

  // Original Riot camp locators (CommunityDragon 16.20, map11.bin.json), identical to
  // ui/minimap-timers.js:67-86. Keys are Blitz campIds. The id has no "jungle:" prefix; the profile anchor is
  // `jungle:${id}`. campIds 6 and 12 are deliberately absent because they are not used.
  const CAMP_ROWS = [
    [1, "OrderBlueBuff1", 3821.488525, 7901.054199, "minimap.blueBuff"],
    [2, "OrderWolves1", 3780.627930, 6443.983887, "minimap.wolves"],
    [3, "OrderVultures1", 6706.678223, 5521.043945, "minimap.raptors"],
    [4, "OrderRedBuff1", 7765.244141, 4020.187012, "minimap.redBuff"],
    [5, "OrderGolems1", 8482.470703, 2705.947998, "minimap.krugs"],
    [7, "ChaosBlueBuff1", 11031.728516, 6990.844238, "minimap.blueBuff"],
    [8, "ChaosWolves1", 11008.152344, 8387.408203, "minimap.wolves"],
    [9, "ChaosVultures1", 7986.997070, 9471.388672, "minimap.raptors"],
    [10, "ChaosRedBuff1", 7101.869141, 10900.546875, "minimap.redBuff"],
    [11, "ChaosGolems1", 6317.092285, 12146.458008, "minimap.krugs"],
    [13, "OrderOwlBear", 2110.627930, 8450.984375, "minimap.gromp"],
    [14, "ChaosOwlBear", 12703.628906, 6443.983887, "minimap.gromp"],
  ];
  const CAMP_LOCATORS = (() => {
    const out = {};
    for (const [campId, id, x, z, labelKey] of CAMP_ROWS) out[campId] = { id, x, z, labelKey };
    return deepFreeze(out);
  })();

  const isCampId = id => typeof id === "number" && Number.isInteger(id) && hasOwn(CAMP_LOCATORS, String(id));
  // Must be representable as a Date, otherwise toISOString() throws a RangeError.
  const validFetchedAt = t => typeof t === "number" && Number.isSafeInteger(t) && t >= 0 && t <= MAX_DATE_MS;

  // Full step validation. One invalid entry discards the whole route, because a renumbered partial route would
  // mislead. Returns an independent copy.
  function copySteps(steps) {
    if (!Array.isArray(steps) || steps.length === 0) return null;
    const out = [];
    for (const s of steps) {
      if (!isObject(s) || !isCampId(s.campId) || !finite(s.expectedTime) || s.expectedTime < 0) return null;
      out.push({ campId: s.campId, expectedTime: s.expectedTime });
    }
    return out;
  }
  const lastExpected = steps => Math.max(...steps.map(s => s.expectedTime));

  // Domain admission of a live snapshot, without the gates or freshness. needObserved: the controller needs the
  // source time for its intake ledger. The renderer has no time source of its own.
  function admitLive(live, needObserved) {
    if (!isObject(live) || live.inGame !== true) return null;
    if (typeof live.sessionKey !== "string" || live.sessionKey === "") return null;
    if (!finite(live.gameTime) || live.gameTime < 0) return null;
    // Only a real number 11 that matches mapId. Neither mapId nor mode may stand in for mapNumber.
    if (typeof live.mapNumber !== "number" || live.mapNumber !== 11 || live.mapId !== live.mapNumber) return null;
    if (live.events !== undefined && live.events !== null) {
      if (!Array.isArray(live.events)) return null;
      for (const ev of live.events) if (isObject(ev) && ev.name === "GameEnd") return null;
    }
    if (!Array.isArray(live.players)) return null;
    let me = null, count = 0;
    for (const p of live.players) if (isObject(p) && p.isMe === true) { me = p; count += 1; }
    if (count !== 1) return null;
    if (typeof me.key !== "string" || me.key === "") return null;
    if (typeof me.championKey !== "string" || !/^[A-Za-z0-9]{1,64}$/.test(me.championKey)) return null;
    // An unknown team is NOT red. Only exactly ORDER or CHAOS is accepted.
    const side = me.team === "ORDER" ? "blue" : me.team === "CHAOS" ? "red" : null;
    if (side === null) return null;
    // Smite is the evidence. Position JUNGLE is not required. The raw live-client spell key is matched
    // case-sensitively, only for the local player, with no display-name or ID fallback.
    if (!Array.isArray(me.spells) || me.spells.length !== 2
      || !me.spells.some(s => typeof s === "string" && s.includes("SummonerSmite"))) return null;
    if (needObserved && !finite(live.observedAtUnixMs)) return null;
    return {
      sessionKey: live.sessionKey, playerKey: me.key, championKey: me.championKey, side,
      tupleKey: JSON.stringify([live.sessionKey, me.key, me.championKey, side]),
      gameTime: live.gameTime, observedAt: live.observedAtUnixMs,
    };
  }

  function emptySnapshot(status) {
    return { status, sessionKey: null, playerKey: null, championKey: null, side: null, source: SOURCE,
      fetchedAtUnixMs: null, gameTime: null, steps: [] };
  }

  // Check the backend response strictly. Anything unclear becomes "unavailable" with no substitute route.
  function validateResponse(r) {
    const unavailable = fetchedAt => ({ status: "unavailable", fetchedAt, steps: [] });
    if (!isObject(r) || r.source !== SOURCE) return unavailable(null);
    const time = validFetchedAt(r.fetchedAtUnixMs) ? r.fetchedAtUnixMs : null;
    if (r.status === "ok") {
      const steps = time === null ? null : copySteps(r.steps);
      return steps ? { status: "ready", fetchedAt: time, steps } : unavailable(null);
    }
    // An explicit unavailable keeps its valid source time.
    return r.status === "unavailable" ? unavailable(time) : unavailable(null);
  }

  function create(options) {
    const opts = isObject(options) ? options : {};
    if (typeof opts.fetchRoute !== "function") throw new TypeError("JungleRoute.create: fetchRoute fehlt");
    const fetchRoute = opts.fetchRoute;
    const nowUnix = typeof opts.nowUnixMs === "function" ? opts.nowUnixMs : () => Date.now();
    const nowMono = typeof opts.nowMonoMs === "function" ? opts.nowMonoMs : () => performance.now();

    let disposed = false;
    let gen = 0;               // generation token: invalidates pending promise results
    let mode = "disabled";     // without a selection: "disabled" | "waiting_game"
    let sel = null;            // current selection (tuple, status, route)
    let gatesOn = false;
    // Private intake ledger [tuple, observedAtUnixMs, arrivalMonoMs, gameTime]. Gate or route resets do NOT clear
    // it: switching off and on again with the same live value must not make old evidence look fresh.
    // The source time is never written by this module.
    let ledger = null;
    const listeners = new Set();

    function ledgerFresh(tupleKey) {
      if (!ledger || ledger.tupleKey !== tupleKey) return false;
      const wall = nowUnix(), mono = nowMono();
      if (!finite(wall) || !finite(mono) || !finite(ledger.arrivalMono)) return false;
      const sourceAge = wall - ledger.observedAt, monoAge = mono - ledger.arrivalMono;
      return sourceAge >= 0 && sourceAge <= TTL_MS && monoAge >= 0 && monoAge <= TTL_MS;
    }

    // Returns true when the clock went backwards within the same tuple.
    function recordLedger(admit) {
      const prev = ledger;
      const same = prev !== null && prev.tupleKey === admit.tupleKey;
      if (same && prev.observedAt === admit.observedAt) return false; // a replay refreshes nothing
      ledger = { tupleKey: admit.tupleKey, observedAt: admit.observedAt, arrivalMono: nowMono(), gameTime: admit.gameTime };
      return same && admit.gameTime < prev.gameTime;
    }

    function snapshot() {
      if (disposed) return emptySnapshot("disabled");
      if (!sel) return emptySnapshot(mode);
      // The freshness gate alone does not change session identity; only the output is emptied.
      if (!ledgerFresh(sel.tupleKey)) return emptySnapshot("waiting_game");
      return {
        status: sel.status, sessionKey: sel.sessionKey, playerKey: sel.playerKey, championKey: sel.championKey,
        side: sel.side, source: SOURCE, fetchedAtUnixMs: sel.fetchedAt, gameTime: sel.gameTime,
        steps: sel.status === "ready" ? sel.steps.map(s => ({ campId: s.campId, expectedTime: s.expectedTime })) : [],
      };
    }
    const signature = () => JSON.stringify(snapshot());

    function notify() {
      for (const cb of Array.from(listeners)) {
        if (!listeners.has(cb)) continue;
        try { cb(); } catch (e) { if (typeof console !== "undefined" && console.error) console.error(e); }
      }
    }
    function emitIfChanged(before) { if (signature() !== before) notify(); }

    function drop(nextMode) { gen += 1; sel = null; mode = nextMode; }

    function applyTimeout() {
      // Use the highest expected time, not blindly the last array element. Equality is still visible.
      if (sel.gameTime > lastExpected(sel.steps) + TIMEOUT_GRACE_S) { sel.status = "timed_out"; sel.steps = []; }
    }

    function startRequest(admit) {
      const token = ++gen;
      sel = { tupleKey: admit.tupleKey, sessionKey: admit.sessionKey, playerKey: admit.playerKey,
        championKey: admit.championKey, side: admit.side, status: "loading", fetchedAt: null,
        gameTime: ledger.gameTime, steps: [] };
      let pending;
      try { pending = Promise.resolve(fetchRoute({ championKey: admit.championKey, side: admit.side })); }
      catch (e) { pending = Promise.reject(e); }
      pending.then(r => commit(token, r), () => commit(token, null));
    }

    function commit(token, response) {
      if (disposed || token !== gen || !sel || sel.status !== "loading") return;
      const before = signature();
      if (!gatesOn || !ledgerFresh(sel.tupleKey)) {
        // Live freshness expired while the request was in flight. Discard the response and end the in-flight
        // state, so the next fresh observe may request again.
        drop("waiting_game");
      } else {
        const v = validateResponse(response);
        sel.status = v.status;
        sel.fetchedAt = v.fetchedAt;
        sel.steps = v.steps;
        if (sel.status === "ready") applyTimeout();
      }
      emitIfChanged(before);
    }

    function observe(live, gates) {
      if (disposed) return;
      const before = signature();
      const admit = admitLive(live, true);
      const rewind = admit ? recordLedger(admit) : false;
      gatesOn = isObject(gates) && gates.enabled === true && gates.masterEnabled === true;
      if (!gatesOn) drop("disabled");
      else if (!admit) drop("waiting_game");
      else {
        if (sel && (sel.tupleKey !== admit.tupleKey || rewind)) drop("waiting_game");
        const fresh = ledgerFresh(admit.tupleKey);
        if (!sel) {
          if (fresh) startRequest(admit); else mode = "waiting_game";
        } else if (fresh) {
          sel.gameTime = ledger.gameTime;
          if (sel.status === "ready") applyTimeout();
        }
      }
      emitIfChanged(before);
    }

    function reset() {
      if (disposed) return;
      const before = signature();
      drop("disabled");
      gatesOn = false;
      emitIfChanged(before);
    }

    function dispose() {
      if (disposed) return;
      disposed = true;
      gen += 1;
      sel = null;
      ledger = null;
      listeners.clear();
    }

    function onChange(cb) {
      if (disposed || typeof cb !== "function") return () => {};
      listeners.add(cb);
      return () => { listeners.delete(cb); };
    }

    return { observe, get: snapshot, onChange, reset, dispose };
  }

  // Last rendered content per host. Identical content is not rebuilt, so the 1 s ring animation
  // does not restart on every 1 s live tick.
  const rendered = new WeakMap();

  const clearNode = node => { while (node.firstChild) node.removeChild(node.firstChild); };

  function deny(panel, layer, ctx) {
    // In move mode the neutral title placeholder belongs to the shared positioning system
    // (ui/overlay.js:183-216). Remove only this module's route list, and leave the placeholder and hidden alone.
    const keep = panel && panel.dataset && panel.dataset.placeholder === "1" && isObject(ctx) && ctx.moving;
    if (panel) {
      if (keep) {
        for (const child of Array.from(panel.children)) if (child.classList.contains("jungle-route__body")) panel.removeChild(child);
      } else {
        clearNode(panel);
        panel.hidden = true;
      }
      rendered.delete(panel);
    }
    if (layer) {
      clearNode(layer);
      layer.hidden = true;
      rendered.delete(layer);
    }
  }

  function validGeometry(g) {
    if (!isObject(g) || !isObject(g.physical)) return false;
    const p = g.physical;
    return finite(p.x) && finite(p.y) && finite(p.width) && finite(p.height) && p.width > 0 && p.height > 0;
  }

  // Camp anchor points in overlay CSS pixels, or null (the layer then stays empty). The flip is already in the
  // geometry rect, and u/v are NEVER mirrored. DPI is applied exactly once.
  function computePoints(steps, geometry, live, origin) {
    if (!validGeometry(geometry)) return null;
    const client = isObject(live.hud) ? live.hud.gameClientRectPx : null;
    if (!isObject(client) || !finite(client.x) || !finite(client.y)) return null;
    const phys = geometry.physical;
    const anchors = isObject(geometry.anchors) ? geometry.anchors : null;
    const points = [];
    for (const step of steps) {
      const loc = CAMP_LOCATORS[step.campId];
      const key = `jungle:${loc.id}`;
      let u, v;
      if (anchors && hasOwn(anchors, key)) {
        // A user profile anchor takes precedence. A present but invalid anchor empties the layer.
        const a = anchors[key];
        if (!isObject(a) || !finite(a.x) || !finite(a.y) || a.x < 0 || a.x > 1 || a.y < 0 || a.y > 1) return null;
        u = a.x; v = a.y;
      } else {
        u = loc.x / WORLD_SIZE;
        v = 1 - loc.z / WORLD_SIZE;
      }
      const px = client.x + phys.x + u * phys.width;
      const py = client.y + phys.y + v * phys.height;
      const point = { x: (px - origin.x) / origin.scale, y: (py - origin.y) / origin.scale };
      if (!finite(point.x) || !finite(point.y)) return null;
      points.push(point);
    }
    return points;
  }

  const pad2 = n => (n < 10 ? "0" : "") + n;
  function formatClock(seconds) {
    const total = Math.ceil(seconds);
    return `${Math.floor(total / 60)}:${pad2(total % 60)}`;
  }

  function buildMarkers(layer, steps, points, scaleBase) {
    // S as in the Blitz drawing. 13*S, 16*S and 3.5*S stay. Only the minimums are Companion clamps.
    const S = 0.0031 * scaleBase;
    const radii = steps.map((_, i) => Math.max(7, 13 * S * (i === 0 ? 1 : 0.9)));
    const shapes = [];
    for (let i = 0; i < points.length - 1; i++) {
      shapes.push({ tag: "line", attrs: { class: "jungle-route__link", x1: points[i].x, y1: points[i].y,
        x2: points[i + 1].x, y2: points[i + 1].y, stroke: i === 0 ? ORANGE : WHITE,
        "stroke-width": 3.5 * S, "stroke-linecap": "round" } });
    }
    points.forEach((p, i) => shapes.push({ tag: "circle", attrs: { class: "jungle-route__dot", "data-step": i + 1,
      cx: p.x, cy: p.y, r: radii[i], fill: i === 0 ? ORANGE : WHITE } }));
    // svgEl requires a viewBox, but the layer sits 1:1 in overlay CSS pixels, so the attribute is removed.
    const svg = svgEl("0 0 1 1", shapes, "jungle-route__svg");
    svg.removeAttribute("viewBox");
    const doc = layer.ownerDocument;
    points.forEach((p, i) => {
      const font = Math.max(10, 16 * S * (i === 0 ? 1 : 0.9));
      const text = doc.createElementNS(SVG_NS, "text");
      text.setAttribute("class", "jungle-route__digit");
      text.setAttribute("x", p.x);
      text.setAttribute("y", p.y);
      text.setAttribute("font-size", font);
      text.setAttribute("text-anchor", "middle");
      text.setAttribute("dominant-baseline", "central");
      text.setAttribute("fill", "#fff");
      // Black outline behind the fill, so the digit stays readable on any background.
      text.setAttribute("stroke", "#000");
      text.setAttribute("stroke-width", Math.max(2, font * 0.22));
      text.setAttribute("stroke-linejoin", "round");
      text.setAttribute("paint-order", "stroke");
      text.textContent = String(i + 1);
      svg.appendChild(text);
    });
    // The ring exists only on the first marker. It is an HTML element because Chromium composites transform and
    // opacity animations only for HTML elements; an SVG circle would re-run layout every frame. Its box is the
    // old stroke's outer circle (r1 + 1) so the 2 px border sits where the centered stroke did, and the CSS
    // animation scales it up from the dot radius via --jr-s0 (= r0/r1).
    const ringR = radii[0] + 5 * S;
    const ringSize = 2 * ringR + 2;
    const ring = el("div", "jungle-route__ring");
    ring.setAttribute("aria-hidden", "true");
    ring.style.left = `${points[0].x - ringSize / 2}px`;
    ring.style.top = `${points[0].y - ringSize / 2}px`;
    ring.style.width = ring.style.height = `${ringSize}px`;
    ring.style.border = `2px solid ${ORANGE}`;
    ring.style.setProperty("--jr-s0", String(radii[0] / ringR));
    clearNode(layer);
    layer.append(svg, ring);
  }

  // render(panel, layer, snapshot, {live, geometry, origin, visible, moving, t}). The caller passes controller.get()
  // directly, and its source-time and monotonic freshness gate is authoritative. No observe or fetch, no time
  // source of its own, and no loading or error panel in the game.
  function render(panel, layer, snap, ctx) {
    const c = isObject(ctx) ? ctx : {};
    const live = c.live;
    const steps = isObject(snap) && snap.status === "ready" && snap.source === SOURCE ? copySteps(snap.steps) : null;
    const admit = steps ? admitLive(live, false) : null;
    const origin = c.origin;
    let allowed = c.visible === true && !c.moving && admit !== null
      && validFetchedAt(snap.fetchedAtUnixMs) && finite(snap.gameTime) && snap.gameTime >= 0
      && snap.sessionKey === admit.sessionKey && snap.playerKey === admit.playerKey
      && snap.championKey === admit.championKey && snap.side === admit.side
      && isObject(live.hud) && live.hud.gameForeground === true
      && isObject(origin) && finite(origin.x) && finite(origin.y) && finite(origin.scale) && origin.scale > 0;
    if (allowed) {
      const limit = lastExpected(steps) + TIMEOUT_GRACE_S;
      allowed = snap.gameTime <= limit && admit.gameTime <= limit;
    }
    if (!allowed) { deny(panel, layer, c); return; }

    const t = typeof c.t === "function" ? key => String(c.t(key)) : key => key;
    const points = computePoints(steps, c.geometry, live, origin);
    const iso = new Date(snap.fetchedAtUnixMs).toISOString();
    const fetchedTemplate = t("jungleRoute.fetched");
    const texts = {
      title: t("jungleRoute.title"), static: t("jungleRoute.static"), source: t("jungleRoute.source"),
      fetched: fetchedTemplate.includes("{time}") ? fetchedTemplate.split("{time}").join(iso) : `${fetchedTemplate} ${iso}`,
      expected: t("jungleRoute.expected"), note: points ? "" : t("jungleRoute.geometryMissing"),
      rows: steps.map(s => ({ campId: s.campId, name: t(CAMP_LOCATORS[s.campId].labelKey), clock: formatClock(s.expectedTime) })),
    };
    const scaleBase = points ? c.geometry.physical.width / origin.scale : 0;
    const sig = JSON.stringify([texts, points, scaleBase]);

    if (panel) {
      const cached = rendered.get(panel);
      if (!(cached && cached.sig === sig && cached.node.parentNode === panel && panel.childNodes.length === 1)) {
        const list = el("ol", "jungle-route__list");
        texts.rows.forEach((row, i) => {
          const li = el("li", "jungle-route__step");
          li.dataset.campId = String(row.campId);
          li.append(el("span", "jungle-route__num", String(i + 1)), el("span", "jungle-route__name", row.name),
            el("span", "jungle-route__time", `${texts.expected} ${row.clock}`));
          list.appendChild(li);
        });
        const body = el("div", "jungle-route__body");
        body.append(el("div", "jungle-route__title", texts.title), el("div", "jungle-route__static", texts.static), list,
          el("div", "jungle-route__meta", texts.source), el("div", "jungle-route__meta", texts.fetched));
        if (texts.note) body.appendChild(el("div", "jungle-route__note", texts.note));
        clearNode(panel);
        panel.appendChild(body);
        rendered.set(panel, { sig, node: body });
      }
      panel.hidden = false;
    }

    if (layer) {
      layer.setAttribute("aria-hidden", "true");
      if (!points) {
        clearNode(layer);
        layer.hidden = true;
        rendered.delete(layer);
      } else {
        const cached = rendered.get(layer);
        if (!(cached && cached.sig === sig && cached.node.parentNode === layer && layer.childNodes.length === 2)) {
          buildMarkers(layer, steps, points, scaleBase);
          rendered.set(layer, { sig, node: layer.firstChild });
        }
        layer.hidden = false;
      }
    }
  }

  window.JungleRoute = Object.freeze({ create, render, CAMP_LOCATORS, ttlMs: TTL_MS });
})();
