// Inhibitor-Timer für die Minimap: reines Fachmodell (`model`) plus separater
// DOM-Renderer (`render`). Das Modell kennt weder DOM noch Storage, Tauri, I18N
// oder eine Uhr: die Spielzeit kommt explizit als Argument, jede Deadline ist
// Riot-EventTime + 300 s (Summoner's Rift UND ARAM, kein 250-s-Sonderfall).
// Es gibt hier bewusst KEINE Roh-ID-Auswertung: Team und Lane liefert der
// Backend-Normalisierer (`live_client.rs`: inhibTeam / inhibLane); das Rohfeld
// `inhib` bleibt nur rückwärtskompatible Information und wird nie gelesen.
//
// Geometrie kommt unverändert von `MinimapGeometry.resolveGeometry` (CSS-px,
// clientlokal). Flip, DPI und GlobalScale entstehen ausschließlich dort; der
// Host wird von der Integration (T2.9) auf den CSS-Clientursprung gesetzt.
// Klassisches Skript: `el` (ui/dom.js) und `window.MinimapGeometry` werden erst
// beim Rendern aufgelöst, das Modell lädt und läuft auch ohne `document`.
(() => {
  "use strict";

  const DURATION_S = 300;
  const TEAMS = ["ORDER", "CHAOS"];
  const LANES = ["top", "mid", "bot"];
  // Stabile Ausgabeordnung: ORDER top/mid/bot, dann CHAOS top/mid/bot.
  const KEYS = TEAMS.flatMap(team => LANES.map(lane => `${team}:${lane}`));
  // Bestandskalibrierungen (ui/minimap-timers.js): T1 = ORDER, T2 = CHAOS;
  // L/C/R = top/mid/bot. Reine Schlüsselzuordnung, keine Ereignisnormalisierung.
  const ANCHOR_TEAM = { ORDER: "T1", CHAOS: "T2" };
  const ANCHOR_LANE = { top: "L", mid: "C", bot: "R" };
  // OP.GG-Textkontur: acht Richtungen, Blur 0 (LoL.c4a25cd8.bundle.js:4921).
  const SHADOW_DIRS = [[-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0]];

  const finite = x => typeof x === "number" && Number.isFinite(x);
  const isObject = x => x !== null && typeof x === "object" && !Array.isArray(x);
  const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const validRect = r => isObject(r) && finite(r.x) && finite(r.y)
    && finite(r.width) && finite(r.height) && r.width > 0 && r.height > 0;

  // m:ss ohne führende Minutennull; remaining > 0 garantiert seconds >= 1, also nie 0:00.
  function formatLabel(remaining) {
    const seconds = Math.ceil(remaining);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  }

  // model(live, nowGameTime) -> InhibitorTimer[]
  // Nur numerisches `live.mapNumber` (T2.1) wählt die Map und muss mit `live.mapId`
  // übereinstimmen; kein Fallback auf eine LCU-Map. Mode/Queue/Session-Gates liegen
  // beim Aufrufer. Eingabe wird nicht verändert.
  function model(live, nowGameTime) {
    if (!finite(nowGameTime) || nowGameTime < 0) return [];
    if (!isObject(live) || live.inGame !== true || !Array.isArray(live.events)) return [];
    const map = live.mapNumber;
    if ((map !== 11 && map !== 12) || live.mapId !== map) return [];

    // Pro kanonischem Team:Lane zählt das Event mit der größten Zeit, unabhängig von
    // Arrayreihenfolge, Rohalias und Event-ID. Bei gleicher Zeit gewinnt Respawn
    // konservativ vor Kill.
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

  // Position eines Timers in CSS-px innerhalb des Hosts. Punktanker (Nutzer- oder
  // Map12-Messpunkt) haben Vorrang und sind Mittelpunkte. Ohne Punkt nur Map11 über
  // die OP.GG-280er-Textbox (`top` = obere Textkante). Sonst null: kein Ersatz.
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

  // render(host, timers, geometry) -> void
  // OP.GG-Inhibitorstil, LoL.c4a25cd8.bundle.js:4921; acht skalierte Schatten und
  // 280er-Textboxen. Timerdeadline stammt weiterhin aus Riot-EventTime, nicht aus
  // Empfangswanduhr. `host` gehört ausschließlich diesem Renderer; jeder Aufruf
  // ersetzt dessen Kinder vollständig, ein alter Stand bleibt nie stehen.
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
