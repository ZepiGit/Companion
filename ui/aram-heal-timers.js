// ARAM-Heilrelikt-Countdowns (Map12): zeigt ausschließlich beobachtete
// present→absent-Übergänge aus dem `relic-timers`-Snapshot (WGC-Capture, Backend
// relic_tracker.rs). Kein Erstspawn, kein manueller Start, keine eigene Uhr.
//
// Zwei strikt getrennte Teile:
//  - model(snapshot, live): reine Funktion, kein DOM, kein Speicher zwischen Aufrufen.
//  - render(host, timers, geometry): einzige DOM-Fläche; nimmt nur Modellzeilen und
//    die unveränderte Rückgabe von MinimapGeometry.resolveGeometry.
//
// Integrationsgrenze: Event-Abo `relic-timers`, Getter-Hydration, Revision-/Session-/
// Frischegates (TTL 1200 ms), Master-/Hold-/Sichtbarkeitsprüfung und Host-Position
// gehören T2.9. Dieses Modul registriert keine Listener, startet keine Intervalle,
// ruft kein Tauri auf und liest keine Wanduhr.
//
// Blitz-Legacy-Zahlstil nach spec-aram-heal.md §7/9: ceil, Sekunden unter 60, vier
// diagonale physische 1px-Schatten. Schriftfamilie Companion-Fallback; die sichtbare
// Datenquelle und Anker stammen nicht aus Blitz-Speicher.
(() => {
  "use strict";

  const IDS = Object.freeze(["heal:1", "heal:2", "heal:3", "heal:4"]);
  const ASSUMPTION = "wiki-beam-2.5s";
  // 2.5 s Strahlphase (Wikiannahme, Code `wiki-beam-2.5s`) + 90 s Respawn ab Pickup.
  // Nur zur Konsistenzprüfung des Backendwertes; die UI erzeugt nie eine Deadline.
  const SPAWN_OFFSET = 92.5;
  const TOLERANCE = 1e-9;
  // Blitz-Legacy-Farben (spec-aram-heal.md §9): hell normal, gold unter 30 s.
  const COLOR_NORMAL = "#E2E4E9";
  const COLOR_GOLD = "#F0BD69";
  const CLASS_NAME = "aram-heal-timer";
  // Schriftgröße = 5 % der physischen Minimapbreite (Stilziel, keine Koordinatenquelle).
  const FONT_RATIO = 0.05;
  // Companion-Fallback: Blitz-Schriftfamilie und -gewicht sind nicht belegt.
  const FONT_FAMILY = "Consolas, monospace";
  const FONT_WEIGHT = "400";
  const OUTLINE_COLOR = "#000000";

  const finite = x => typeof x === "number" && Number.isFinite(x);
  const isObject = x => x !== null && typeof x === "object" && !Array.isArray(x);
  const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const nonEmptyString = x => typeof x === "string" && x.length > 0;

  // Format erst NACH einmaligem ceil: unter 60 reine Sekunden, sonst m:ss ohne
  // führende Minutennull. Native Quelle rundet vor dem Zahlzeichner auf
  // (spec-aram-heal.md:189), deshalb zeigt Rest 29.1 noch "30" und 59.1 "1:00".
  function labelFor(seconds) {
    if (seconds < 60) return String(seconds);
    const rest = seconds % 60;
    return Math.floor(seconds / 60) + ":" + (rest < 10 ? "0" : "") + rest;
  }
  // Grenze 30 strikt: 30 bleibt normal, 29 ist gold.
  const colorFor = seconds => (seconds < 30 ? COLOR_GOLD : COLOR_NORMAL);

  function liveContext(live) {
    if (!isObject(live) || live.inGame !== true) return null;
    // Kein Fallback auf mapId: fehlende oder abweichende mapNumber zeigt nichts.
    if (live.mapNumber !== 12 || live.mapId !== live.mapNumber) return null;
    if (!nonEmptyString(live.sessionKey) || !finite(live.gameTime) || live.gameTime < 0) return null;
    return { sessionKey: live.sessionKey, gameTime: live.gameTime };
  }

  // Eine Relikt-Zeile -> Modelleintrag oder null. Fail-closed: nichts wird repariert,
  // und die UI berechnet keine neue Deadline.
  function timerFrom(row, ctx) {
    if (row.state !== "absent" || row.assumption !== ASSUMPTION) return null;
    const pickup = row.pickupGameTime, next = row.nextSpawnGameTime;
    if (!finite(pickup) || !finite(next) || pickup < 0 || pickup > ctx.gameTime) return null;
    if (!(Math.abs(next - (pickup + SPAWN_OFFSET)) <= TOLERANCE)) return null;
    // Rohdifferenz zur Spielzeit; Spielpause hält die Spielzeit und damit den Countdown an.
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
    // Sessionidentität ausschließlich über sessionKey, nie über gameId/Map/Wanduhr.
    if (!ctx || !nonEmptyString(snapshot.sessionKey) || snapshot.sessionKey !== ctx.sessionKey) return [];
    const byId = new Map();
    for (const row of snapshot.relics) {
      if (!isObject(row) || !IDS.includes(row.id)) continue;
      // Doppelte ID ist widersprüchlich: beide Zeilen dieser ID fallen weg.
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

  // Modellzeile prüfen. Beschädigte Fremdzeilen werden nie gezeichnet; Label und
  // Farbe müssen exakt zu `seconds` passen (keine zweite Formatierungswahrheit).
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

  // Geometrie -> Darstellungsmaße oder null. Nur gemessene/nutzergesetzte Quellen;
  // Formel- oder fehlende Geometrie liefert nie Reliktpositionen.
  function viewFrom(geometry) {
    if (!isObject(geometry) || (geometry.source !== "user" && geometry.source !== "measured")) return null;
    const { physical, css, anchors } = geometry;
    if (!validRect(physical) || !validRect(css) || !isObject(anchors)) return null;
    // css ist clientlokal und bereits durch dpi geteilt. DPI nur für physische
    // Schrift-/Outlineeinheiten; beide Achsen müssen dasselbe Verhältnis liefern.
    const dpi = physical.width / css.width;
    const dpiY = physical.height / css.height;
    if (!finite(dpi) || dpi <= 0 || !finite(dpiY) || Math.abs(dpi - dpiY) > TOLERANCE) return null;
    // Native Rundung zur ganzen physischen Pixelgröße vor der CSS-Skalierung; kein Clamp.
    const fontPx = Math.round(FONT_RATIO * physical.width) / dpi;
    if (!finite(fontPx) || fontPx <= 0) return null;
    return { css, anchors, fontPx, outline: 1 / dpi };
  }

  // Vier diagonale Schatten à 1 physisches Pixel (CSS-Offset 1/dpi), Blur 0, schwarz.
  // Kein Textstroke, kein achtfacher Schatten.
  function outlineShadow(o) {
    const n = -o + "px", p = o + "px";
    return [[n, n], [p, n], [n, p], [p, p]].map(d => d[0] + " " + d[1] + " 0 " + OUTLINE_COLOR).join(", ");
  }

  function placeFor(view, id) {
    if (!hasOwn(view.anchors, id)) return null;
    const a = view.anchors[id];
    if (!isObject(a) || !finite(a.x) || !finite(a.y) || a.x < 0 || a.x > 1 || a.y < 0 || a.y > 1) return null;
    // Punktzentrum direkt aus dem normierten Anker; kein +12, kein 280er-Offset, kein Spiegeln.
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
    // Herkunft ist WGC-Capture, nie Live-API oder manuell.
    node.dataset.relicId = d.timer.id;
    node.dataset.source = "capture";
    node.dataset.assumption = d.timer.assumption;
  }

  function render(host, timers, geometry) {
    if (!host || typeof host !== "object" || !host.children || typeof host.appendChild !== "function") return;
    const view = viewFrom(geometry);
    const wanted = new Map();
    for (const d of drawables(timers, view)) wanted.set(d.timer.id, d);
    // Keyed Abgleich: nur eigene Spans anfassen, fremde Hostgeschwister bleiben.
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
      // Label immer per textContent (el()), nie als HTML.
      if (node.textContent !== d.timer.label) node.textContent = d.timer.label;
      style(node, d, view, shadow);
      if (!node.parentNode) host.appendChild(node);
    }
    host.hidden = wanted.size === 0;
  }

  window.AramHealTimers = Object.freeze({ model, render });
})();
