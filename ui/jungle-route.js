// Statische eigene Jungle-Route (T3.2): nur der eigene Map-11-Spieler mit Smite sieht nach
// bewusstem Opt-in eine EMPFOHLENE Campfolge mit Nummern und Sollzeiten.
//
// Herkunft und Grenzen (Warum):
//  - Die Route ist eine statische öffentliche Empfehlung (Blitz junglePaths, vom Backend per
//    get_jungle_route geliefert). Es gibt bewusst KEINE nativen Fortschrittsdaten: Das Modul
//    behauptet nie, ein Camp sei erreicht oder erledigt, rechnet keine Restzeit und färbt
//    nichts nach vergangener Sollzeit um (Nichts-erfinden-Regel, DECISIONS D-04).
//  - Der bestehende Gegner-Jungle-Tracker (ui/jungle-tracker.js) wird weder gelesen noch
//    verändert; die Campzuordnung hier ist unabhängig von dessen Campindizes.
//  - Dieses Modul registriert und startet sich nicht selbst: kein Tauri-, Storage- oder
//    Timerzugriff beim Laden. Controller bekommt den Provider injiziert; T3.5 verdrahtet ihn.
//
// Zeichenverhältnisse: 13*S (Radius), 16*S (Schrift), 3.5*S (Linie) und 5*S (Ring) stammen aus
// den öffentlichen Blitz-Zeichenverhältnissen (spec-jungle-route.md:208-216). Die Minima 7/10
// px sind eine Companion-Lesbarkeitsklemme, keine Fremdspielkonstante.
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

  // Original-Riot-Locators (CommunityDragon 16.20, map11.bin.json), identisch zu
  // ui/minimap-timers.js:67-86. Schlüssel = Blitz-campId; id OHNE "jungle:"-Präfix, der
  // Profilanker heißt `jungle:${id}`. Es gibt bewusst keine campId 6/12 (nicht belegt).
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
  // Date-darstellbar: sonst wirft toISOString() einen RangeError.
  const validFetchedAt = t => typeof t === "number" && Number.isSafeInteger(t) && t >= 0 && t <= MAX_DATE_MS;

  // Vollständige Schrittprüfung; ein ungültiger Eintrag verwirft die ganze Route (keine
  // umnummerierte Teilroute). Gibt eine unabhängige Kopie zurück.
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

  // Fachliche Zulassung des Livesnapshots (ohne Gates/Frische). needObserved: der Controller
  // braucht die Quellenzeit für sein Eingangsledger, der Renderer hat keine eigene Zeitquelle.
  function admitLive(live, needObserved) {
    if (!isObject(live) || live.inGame !== true) return null;
    if (typeof live.sessionKey !== "string" || live.sessionKey === "") return null;
    if (!finite(live.gameTime) || live.gameTime < 0) return null;
    // Nur eine echte, zu mapId konsistente Zahl 11; weder mapId noch mode ersetzen mapNumber.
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
    // Unbekanntes Team ist KEIN Red; nur exakt ORDER/CHAOS.
    const side = me.team === "ORDER" ? "blue" : me.team === "CHAOS" ? "red" : null;
    if (side === null) return null;
    // Smite ist der Nachweis (Position JUNGLE ist keine Pflicht): roher Live-Client-Spellkey,
    // case-sensitive, nur der eigene Spieler, kein Anzeigename/ID-Fallback.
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

  // Antwort des Backends (T3.1) streng prüfen; alles Unklare ist "unavailable" ohne Ersatzroute.
  function validateResponse(r) {
    const unavailable = fetchedAt => ({ status: "unavailable", fetchedAt, steps: [] });
    if (!isObject(r) || r.source !== SOURCE) return unavailable(null);
    const time = validFetchedAt(r.fetchedAtUnixMs) ? r.fetchedAtUnixMs : null;
    if (r.status === "ok") {
      const steps = time === null ? null : copySteps(r.steps);
      return steps ? { status: "ready", fetchedAt: time, steps } : unavailable(null);
    }
    // Ausdrücklich unavailable: deren gültige Quellenzeit darf erhalten bleiben.
    return r.status === "unavailable" ? unavailable(time) : unavailable(null);
  }

  function create(options) {
    const opts = isObject(options) ? options : {};
    if (typeof opts.fetchRoute !== "function") throw new TypeError("JungleRoute.create: fetchRoute fehlt");
    const fetchRoute = opts.fetchRoute;
    const nowUnix = typeof opts.nowUnixMs === "function" ? opts.nowUnixMs : () => Date.now();
    const nowMono = typeof opts.nowMonoMs === "function" ? opts.nowMonoMs : () => performance.now();

    let disposed = false;
    let gen = 0;               // Generationstoken: entwertet ausstehende Promise-Ergebnisse
    let mode = "disabled";     // ohne Auswahl: "disabled" | "waiting_game"
    let sel = null;            // aktuelle Auswahl (Tuple + Status + Route)
    let gatesOn = false;
    // Privates Eingangsledger [Tuple, observedAtUnixMs, arrivalMonoMs, gameTime]. Es wird
    // NICHT durch Gate-/Routenresets gelöscht: Off->On mit demselben Livewert darf alte
    // Evidenz nicht frisch machen. Quellenzeit wird nie selbst geschrieben.
    let ledger = null;
    const listeners = new Set();

    function ledgerFresh(tupleKey) {
      if (!ledger || ledger.tupleKey !== tupleKey) return false;
      const wall = nowUnix(), mono = nowMono();
      if (!finite(wall) || !finite(mono) || !finite(ledger.arrivalMono)) return false;
      const sourceAge = wall - ledger.observedAt, monoAge = mono - ledger.arrivalMono;
      return sourceAge >= 0 && sourceAge <= TTL_MS && monoAge >= 0 && monoAge <= TTL_MS;
    }

    // true = Uhr-Rückgang innerhalb desselben Tuples.
    function recordLedger(admit) {
      const prev = ledger;
      const same = prev !== null && prev.tupleKey === admit.tupleKey;
      if (same && prev.observedAt === admit.observedAt) return false; // Replay erneuert nichts
      ledger = { tupleKey: admit.tupleKey, observedAt: admit.observedAt, arrivalMono: nowMono(), gameTime: admit.gameTime };
      return same && admit.gameTime < prev.gameTime;
    }

    function snapshot() {
      if (disposed) return emptySnapshot("disabled");
      if (!sel) return emptySnapshot(mode);
      // Frischegate allein verändert keine Sessionidentität: nur die Ausgabe wird leer.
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
      // Höchster Sollwert, nicht blind das letzte Arrayelement; Gleichheit ist noch sichtbar.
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
        // Livefrische zwischenzeitlich abgelaufen: Antwort verwerfen und Inflight beenden,
        // damit der nächste frische observe neu anfordern darf.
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

  // ───────────────────────── Renderer ─────────────────────────

  // Letzter gerenderter Inhalt je Host: identischer Inhalt wird nicht neu aufgebaut, damit die
  // 1-s-Ringanimation bei den 1-s-Livetakten nicht ständig neu startet.
  const rendered = new WeakMap();

  const clearNode = node => { while (node.firstChild) node.removeChild(node.firstChild); };

  function deny(panel, layer, ctx) {
    // Im Move-Modus gehört der neutrale Titelplatzhalter dem gemeinsamen Positioniersystem
    // (ui/overlay.js:183-216): nur eigene Routenliste entfernen, Platzhalter/hidden nicht anfassen.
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

  // Campankerpunkte in Overlay-CSS-Pixeln oder null (dann bleibt der Layer leer). Flip steckt
  // schon im Geometrierect; u/v werden NIE gespiegelt. DPI wird genau einmal angewendet.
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
        // Nutzerprofilanker haben Vorrang; ein vorhandener, aber ungültiger Anker leert den Layer.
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
    // S wie in der Blitz-Zeichnung; 13*S/16*S/3.5*S bleiben, nur die Minima sind Companion-Klemmen.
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
    // Ring nur am ersten Marker (r -> r+5*S per CSS-Animation, kein JS-rAF). Das Attribut r
    // ist der ruhige Endzustand für .no-anim / prefers-reduced-motion.
    shapes.push({ tag: "circle", attrs: { class: "jungle-route__ring", cx: points[0].x, cy: points[0].y,
      r: radii[0] + 5 * S, fill: "none", stroke: ORANGE, "stroke-width": 2,
      style: `--jr-r0:${radii[0]}px;--jr-r1:${radii[0] + 5 * S}px` } });
    // svgEl verlangt eine viewBox; der Layer liegt aber 1:1 in Overlay-CSS-Pixeln, also entfernen.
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
      // Schwarzer Schatten als Kontur hinter der Füllung, damit die Ziffer auf jeder Karte lesbar bleibt.
      text.setAttribute("stroke", "#000");
      text.setAttribute("stroke-width", Math.max(2, font * 0.22));
      text.setAttribute("stroke-linejoin", "round");
      text.setAttribute("paint-order", "stroke");
      text.textContent = String(i + 1);
      svg.appendChild(text);
    });
    clearNode(layer);
    layer.appendChild(svg);
  }

  // render(panel, layer, snapshot, {live, geometry, origin, visible, moving, t}). Der Aufrufer
  // übergibt direkt controller.get(); dessen Quellen-/monotones Frischegate ist maßgeblich.
  // Kein observe/fetch, keine eigene Zeitquelle, kein Loading-/Fehlerpanel im Spiel.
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
        if (!(cached && cached.sig === sig && cached.node.parentNode === layer && layer.childNodes.length === 1)) {
          buildMarkers(layer, steps, points, scaleBase);
          rendered.set(layer, { sig, node: layer.firstChild });
        }
        layer.hidden = false;
      }
    }
  }

  window.JungleRoute = Object.freeze({ create, render, CAMP_LOCATORS, ttlMs: TTL_MS });
})();
