// Gegnerischer Jungler-Tracker (Frontend). Ein klassisches Skript, geladen in
// Hauptfenster UND Overlay. Es kennt nur die zwei Commands
// get_jungle_tracker_snapshot / set_jungle_tracker_config, das Event
// "jungle-tracker" und das read-only Kalibrier-Command
// detect_jungle_tracker_calibration. Der Zustand kommt ausschließlich aus dem
// Backend-Snapshot; das Frontend erfindet keine Beobachtungen. Alles, was die
// Heatmap zeigt, ist eine SCHÄTZUNG und wird so beschriftet.
//
// Persistenz: der Schlüssel jungleTracker_v1 gehört dem Backend. Das Frontend
// schreibt ihn nie selbst (kein Doppel-Schreiben, keine Echo-Schleifen); es
// zeigt immer den Stand der letzten Backend-Antwort.
(function () {
  "use strict";

  const SCHEMA_VERSION = 1;
  const STATUSES = Object.freeze(["disabled", "waiting_game", "unsupported", "needs_calibration", "loading_icons", "tracking", "unavailable"]);
  // Zustände, in denen eine Partie läuft (Frische wird zusätzlich geprüft).
  const LIVE_STATUSES = new Set(["unsupported", "needs_calibration", "loading_icons", "tracking"]);
  const CONFIG_STORAGE_KEY = "jungleTracker_v1"; // Besitzer: Backend
  const CALIBRATION_STORAGE_KEY = "minimapCalibration_v1"; // wie minimap-timers.js
  const DEFAULT_CONFIG = Object.freeze({ enabled: false, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 });
  // Sichtbarer Regler 10..30 in 5er-Schritten; das Backend akzeptiert 10..300.
  const LOST_AFTER = Object.freeze({ min: 10, max: 30, step: 5, backendMin: 10, backendMax: 300 });
  const PANEL = Object.freeze({ id: "jungler", nameKey: "jungle.panel.title" });

  const HEAT = Object.freeze({
    minGameTime: 75, // Heatmap erst ab 1:15
    frameTtlMs: 3500, // Wahrscheinlichkeitsframe verfällt, gezählt ab lokalem Eingang (wie Scoutr)
    gameStaleMs: 15000, // Spieluhr bewegt sich nicht mehr -> Partie gilt als vorbei
    fadeMs: 350,
    drawHz: 30, // Zwischenbilder der Überblendung höchstens mit 30 Hz zeichnen
    radiusRatio: 0.07,
    spreadFull: 0.3, spreadFloor: 0.25,
    unseenFull: 2.5, unseenFloor: 0.05,
    centerMax: 0.45, canvasMax: 0.55,
    colorLow: [255, 184, 77], colorHigh: [255, 59, 71],
  });
  const DRAW_INTERVAL_MS = 1000 / HEAT.drawHz;
  const STRIP = Object.freeze({ expireMs: 180000, freshMs: 5000 });
  const MIA_DANGER_SECONDS = 45;
  const SPEECH_MAX_AGE_MS = 10000;

  // Gesprochene Texte: statische Tabelle aus der Referenzanalyse (en/es/fr).
  // Unbekannte Sprache -> en; fehlt ein Ort in es/fr, fällt er auf den
  // englischen Eintrag zurück (kein erfundener Text).
  const SPEECH = Object.freeze({
    templates: { en: "Enemy jungler spotted, {location}.", es: "Jungla enemigo visto en {location}.", fr: "Jungler ennemi repéré, {location}." },
    langTags: { en: "en-US", es: "es-ES", fr: "fr-FR" },
    locations: {
      en: {"Dragon Pit":"dragon pit","Baron Pit":"baron pit","Blue Red Buff":"blue side red buff","Blue Blue Buff":"blue side blue buff","Red Red Buff":"red side red buff","Red Blue Buff":"red side blue buff","Blue Raptors":"blue side raptors","Blue Wolves":"blue side wolves","Blue Gromp":"blue side gromp","Blue Krugs":"blue side krugs","Red Raptors":"red side raptors","Red Wolves":"red side wolves","Red Gromp":"red side gromp","Red Krugs":"red side krugs","Top Scuttler":"top scuttle crab","Bot Scuttler":"bot scuttle crab","Top River":"top river","Bot River":"bot river","Top Tri-bush":"top tribush","Bot Tri-bush":"bot tribush","Top Lane Bush":"top lane bush","Mid Top Bush":"mid lane, top side bush","Mid Bot Bush":"mid lane, bot side bush","Bot Lane Bush":"bot lane bush","Top Alcove":"top alcove","Bot Alcove":"bot alcove","Blue Top Outer Turret":"blue top outer turret","Blue Top Inner Turret":"blue top inner turret","Blue Mid Outer Turret":"blue mid outer turret","Blue Mid Inner Turret":"blue mid inner turret","Blue Bot Outer Turret":"blue bot outer turret","Blue Bot Inner Turret":"blue bot inner turret","Red Top Outer Turret":"red top outer turret","Red Top Inner Turret":"red top inner turret","Red Mid Outer Turret":"red mid outer turret","Red Mid Inner Turret":"red mid inner turret","Red Bot Outer Turret":"red bot outer turret","Red Bot Inner Turret":"red bot inner turret","Blue Top Lane (outer-inner)":"blue top lane, between the outer and inner turrets","Blue Mid Lane (outer-inner)":"blue mid lane, between the outer and inner turrets","Blue Bot Lane (outer-inner)":"blue bot lane, between the outer and inner turrets","Red Top Lane (outer-inner)":"red top lane, between the outer and inner turrets","Red Mid Lane (outer-inner)":"red mid lane, between the outer and inner turrets","Red Bot Lane (outer-inner)":"red bot lane, between the outer and inner turrets","Blue Top Lane (inner-inhib)":"blue top lane, inner turret to inhibitor","Blue Mid Lane (inner-inhib)":"blue mid lane, inner turret to inhibitor","Blue Bot Lane (inner-inhib)":"blue bot lane, inner turret to inhibitor","Red Top Lane (inner-inhib)":"red top lane, inner turret to inhibitor","Red Mid Lane (inner-inhib)":"red mid lane, inner turret to inhibitor","Red Bot Lane (inner-inhib)":"red bot lane, inner turret to inhibitor","Blue Top Inhibitor":"blue top inhibitor","Blue Mid Inhibitor":"blue mid inhibitor","Blue Bot Inhibitor":"blue bot inhibitor","Red Top Inhibitor":"red top inhibitor","Red Mid Inhibitor":"red mid inhibitor","Red Bot Inhibitor":"red bot inhibitor","Top Lane Center":"top lane center","Mid Lane Center":"mid lane center","Bot Lane Center":"bot lane center","Blue Nexus":"blue nexus","Red Nexus":"red nexus"},
      es: {"Dragon Pit":"el foso del dragón","Baron Pit":"el foso de Barón","Blue Red Buff":"el rojo del lado azul","Blue Blue Buff":"el azul del lado azul","Red Red Buff":"el rojo del lado rojo","Red Blue Buff":"el azul del lado rojo","Blue Raptors":"las rapaces del lado azul","Blue Wolves":"los lobos del lado azul","Blue Gromp":"el gromp del lado azul","Blue Krugs":"los krugs del lado azul","Red Raptors":"las rapaces del lado rojo","Red Wolves":"los lobos del lado rojo","Red Gromp":"el gromp del lado rojo","Red Krugs":"los krugs del lado rojo","Top Scuttler":"el cangrejo de arriba","Bot Scuttler":"el cangrejo de abajo","Top River":"el río de arriba","Bot River":"el río de abajo","Top Tri-bush":"el tribush de arriba","Bot Tri-bush":"el tribush de abajo","Top Lane Bush":"el arbusto de top","Mid Top Bush":"el arbusto de mid, lado de arriba","Mid Bot Bush":"el arbusto de mid, lado de abajo","Bot Lane Bush":"el arbusto de bot","Top Alcove":"la alcoba de top","Bot Alcove":"la alcoba de bot","Blue Top Outer Turret":"la torre exterior de top del lado azul","Blue Top Inner Turret":"la torre interior de top del lado azul","Blue Mid Outer Turret":"la torre exterior de mid del lado azul","Blue Mid Inner Turret":"la torre interior de mid del lado azul","Blue Bot Outer Turret":"la torre exterior de bot del lado azul","Blue Bot Inner Turret":"la torre interior de bot del lado azul","Red Top Outer Turret":"la torre exterior de top del lado rojo","Red Top Inner Turret":"la torre interior de top del lado rojo","Red Mid Outer Turret":"la torre exterior de mid del lado rojo","Red Mid Inner Turret":"la torre interior de mid del lado rojo","Red Bot Outer Turret":"la torre exterior de bot del lado rojo","Red Bot Inner Turret":"la torre interior de bot del lado rojo","Blue Top Lane (outer-inner)":"top, entre torres del lado azul","Blue Mid Lane (outer-inner)":"mid, entre torres del lado azul","Blue Bot Lane (outer-inner)":"bot, entre torres del lado azul","Red Top Lane (outer-inner)":"top, entre torres del lado rojo","Red Mid Lane (outer-inner)":"mid, entre torres del lado rojo","Red Bot Lane (outer-inner)":"bot, entre torres del lado rojo","Blue Top Lane (inner-inhib)":"top, de la torre interior al inhibidor, lado azul","Blue Mid Lane (inner-inhib)":"mid, de la torre interior al inhibidor, lado azul","Blue Bot Lane (inner-inhib)":"bot, de la torre interior al inhibidor, lado azul","Red Top Lane (inner-inhib)":"top, de la torre interior al inhibidor, lado rojo","Red Mid Lane (inner-inhib)":"mid, de la torre interior al inhibidor, lado rojo","Red Bot Lane (inner-inhib)":"bot, de la torre interior al inhibidor, lado rojo","Blue Top Inhibitor":"el inhibidor de top del lado azul","Blue Mid Inhibitor":"el inhibidor de mid del lado azul","Blue Bot Inhibitor":"el inhibidor de bot del lado azul","Red Top Inhibitor":"el inhibidor de top del lado rojo","Red Mid Inhibitor":"el inhibidor de mid del lado rojo","Red Bot Inhibitor":"el inhibidor de bot del lado rojo","Top Lane Center":"el centro de top","Mid Lane Center":"el centro de mid","Bot Lane Center":"el centro de bot","Blue Nexus":"el nexo azul","Red Nexus":"el nexo rojo"},
      fr: {"Dragon Pit":"la fosse du dragon","Baron Pit":"la fosse du Baron","Blue Red Buff":"le buff rouge du côté bleu","Blue Blue Buff":"le buff bleu du côté bleu","Red Red Buff":"le buff rouge du côté rouge","Red Blue Buff":"le buff bleu du côté rouge","Blue Raptors":"les corbins du côté bleu","Blue Wolves":"les loups du côté bleu","Blue Gromp":"le gromp du côté bleu","Blue Krugs":"les krugs du côté bleu","Red Raptors":"les corbins du côté rouge","Red Wolves":"les loups du côté rouge","Red Gromp":"le gromp du côté rouge","Red Krugs":"les krugs du côté rouge","Top Scuttler":"le carapateur du haut","Bot Scuttler":"le carapateur du bas","Top River":"la rivière du haut","Bot River":"la rivière du bas","Top Tri-bush":"le triple buisson du haut","Bot Tri-bush":"le triple buisson du bas","Top Lane Bush":"le buisson de la top lane","Mid Top Bush":"le buisson de la mid lane, côté haut","Mid Bot Bush":"le buisson de la mid lane, côté bas","Bot Lane Bush":"le buisson de la bot lane","Top Alcove":"l'alcôve du haut","Bot Alcove":"l'alcôve du bas","Blue Top Outer Turret":"la tourelle extérieure de la top lane du côté bleu","Blue Top Inner Turret":"la tourelle intérieure de la top lane du côté bleu","Blue Mid Outer Turret":"la tourelle extérieure de la mid lane du côté bleu","Blue Mid Inner Turret":"la tourelle intérieure de la mid lane du côté bleu","Blue Bot Outer Turret":"la tourelle extérieure de la bot lane du côté bleu","Blue Bot Inner Turret":"la tourelle intérieure de la bot lane du côté bleu","Red Top Outer Turret":"la tourelle extérieure de la top lane du côté rouge","Red Top Inner Turret":"la tourelle intérieure de la top lane du côté rouge","Red Mid Outer Turret":"la tourelle extérieure de la mid lane du côté rouge","Red Mid Inner Turret":"la tourelle intérieure de la mid lane du côté rouge","Red Bot Outer Turret":"la tourelle extérieure de la bot lane du côté rouge","Red Bot Inner Turret":"la tourelle intérieure de la bot lane du côté rouge","Blue Top Lane (outer-inner)":"la top lane, entre les tourelles du côté bleu","Blue Mid Lane (outer-inner)":"la mid lane, entre les tourelles du côté bleu","Blue Bot Lane (outer-inner)":"la bot lane, entre les tourelles du côté bleu","Red Top Lane (outer-inner)":"la top lane, entre les tourelles du côté rouge","Red Mid Lane (outer-inner)":"la mid lane, entre les tourelles du côté rouge","Red Bot Lane (outer-inner)":"la bot lane, entre les tourelles du côté rouge","Blue Top Lane (inner-inhib)":"la top lane, devant l'inhibiteur bleu","Blue Mid Lane (inner-inhib)":"la mid lane, devant l'inhibiteur bleu","Blue Bot Lane (inner-inhib)":"la bot lane, devant l'inhibiteur bleu","Red Top Lane (inner-inhib)":"la top lane, devant l'inhibiteur rouge","Red Mid Lane (inner-inhib)":"la mid lane, devant l'inhibiteur rouge","Red Bot Lane (inner-inhib)":"la bot lane, devant l'inhibiteur rouge","Blue Top Inhibitor":"l'inhibiteur de la top lane du côté bleu","Blue Mid Inhibitor":"l'inhibiteur de la mid lane du côté bleu","Blue Bot Inhibitor":"l'inhibiteur de la bot lane du côté bleu","Red Top Inhibitor":"l'inhibiteur de la top lane du côté rouge","Red Mid Inhibitor":"l'inhibiteur de la mid lane du côté rouge","Red Bot Inhibitor":"l'inhibiteur de la bot lane du côté rouge","Top Lane Center":"le centre de la top lane","Mid Lane Center":"le centre de la mid lane","Bot Lane Center":"le centre de la bot lane","Blue Nexus":"le nexus bleu","Red Nexus":"le nexus rouge"},
    },
  });

  // ---- Hilfen ---------------------------------------------------------------
  const finite = (x) => typeof x === "number" && Number.isFinite(x);
  const clamp01 = (x) => Math.min(1, Math.max(0, x));
  const str = (x) => (typeof x === "string" ? x : null);
  const strOrNull = (x) => (typeof x === "string" && x.length ? x : null);
  const pad2 = (n) => String(n).padStart(2, "0");
  const clockText = (seconds) => `${Math.floor(seconds / 60)}:${pad2(Math.floor(seconds % 60))}`;
  function format(text, vars) {
    return String(text).replace(/\{(\w+)\}/g, (match, name) => (vars && name in vars ? String(vars[name]) : match));
  }
  function tr(key, vars) {
    const text = typeof I18N !== "undefined" && I18N && typeof I18N.t === "function" ? I18N.t(key) : key;
    return format(text, vars);
  }
  function messageOf(cause) {
    return String((cause && cause.message) || cause);
  }
  function rectOf(r) {
    if (!r || typeof r !== "object" || !finite(r.x) || !finite(r.y) || !finite(r.width) || !finite(r.height) || r.width <= 0 || r.height <= 0) return null;
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  }

  // ---- Konfiguration & Snapshot ---------------------------------------------
  function normalizeConfig(value) {
    if (!value || typeof value !== "object") return null;
    if (typeof value.enabled !== "boolean" || typeof value.heatmapEnabled !== "boolean" || typeof value.calloutsEnabled !== "boolean") return null;
    if (!finite(value.lostAfterSeconds)) return null;
    return Object.freeze({
      enabled: value.enabled,
      heatmapEnabled: value.heatmapEnabled,
      calloutsEnabled: value.calloutsEnabled,
      lostAfterSeconds: Math.min(LOST_AFTER.backendMax, Math.max(LOST_AFTER.backendMin, Math.round(value.lostAfterSeconds))),
    });
  }
  // Ausgehende Konfiguration: Patch auf Basis, streng validiert (kein stilles Raten).
  function buildConfig(patch, base) {
    const merged = { ...(base || DEFAULT_CONFIG), ...(patch || {}) };
    // Ausgehende Werte werden nie stillschweigend korrigiert.
    if (!finite(merged.lostAfterSeconds) || merged.lostAfterSeconds < LOST_AFTER.backendMin || merged.lostAfterSeconds > LOST_AFTER.backendMax) {
      throw new Error("lostAfterSeconds must be between 10 and 300");
    }
    const config = normalizeConfig(merged);
    if (!config) throw new Error("Invalid jungle tracker config");
    return config;
  }

  function normalizeJungler(j) {
    if (!j || typeof j !== "object") return null;
    return Object.freeze({
      champion: str(j.champion) || "",
      championId: Number.isInteger(j.championId) ? j.championId : 0,
      isDead: j.isDead === true,
      respawnSeconds: finite(j.respawnSeconds) ? j.respawnSeconds : null,
      location: strOrNull(j.location),
      region: strOrNull(j.region),
      lastKnownLocation: strOrNull(j.lastKnownLocation),
      miaDuration: finite(j.miaDuration) && j.miaDuration > 0 ? j.miaDuration : 0,
      isMia: j.isMia === true,
      lastSeenAtGameTime: finite(j.lastSeenAtGameTime) ? j.lastSeenAtGameTime : null,
    });
  }
  function normalizeProbability(p) {
    if (!p || typeof p !== "object" || p.type !== "jungler_probability" || !Array.isArray(p.cells)) return null;
    if (!finite(p.spread) || !finite(p.unseen_s) || !finite(p.timestamp)) return null;
    const cells = [];
    for (const c of p.cells) if (c && finite(c.x) && finite(c.y) && finite(c.p)) cells.push({ x: c.x, y: c.y, p: c.p });
    return Object.freeze({
      type: "jungler_probability",
      champion: str(p.champion) || "",
      cells: Object.freeze(cells),
      spread: p.spread,
      unseen_s: p.unseen_s,
      is_dead: p.is_dead === true,
      respawn_in_s: finite(p.respawn_in_s) ? p.respawn_in_s : null,
      game_time: finite(p.game_time) ? p.game_time : null,
      timestamp: p.timestamp, // Unix-Sekunden, Sensor-Empfang
    });
  }
  function normalizeSighting(s) {
    if (!s || typeof s !== "object" || s.type !== "jungler_sighting") return null;
    if (typeof s.location !== "string" || !s.location || !finite(s.timestamp)) return null;
    if (s.reason !== "appeared" && s.reason !== "moved") return null;
    return Object.freeze({
      type: "jungler_sighting",
      champion: str(s.champion) || "",
      location: s.location,
      region: str(s.region) || "",
      unseen_s: finite(s.unseen_s) ? s.unseen_s : 0,
      game_time: finite(s.game_time) ? s.game_time : null,
      timestamp: s.timestamp,
      reason: s.reason,
    });
  }
  function validateSnapshot(raw) {
    if (!raw || typeof raw !== "object" || raw.schemaVersion !== SCHEMA_VERSION) return null;
    if (!Number.isSafeInteger(raw.revision) || raw.revision < 0 || !STATUSES.includes(raw.status)) return null;
    const config = normalizeConfig(raw.config);
    if (!config) return null;
    if (raw.sessionKey != null && typeof raw.sessionKey !== "string") return null;
    if (!finite(raw.observedAtUnixMs) || raw.observedAtUnixMs < 0) return null;
    let geometry = null;
    if (raw.geometry && typeof raw.geometry === "object") {
      const client = rectOf(raw.geometry.gameClientRectPx), minimap = rectOf(raw.geometry.minimapRectPx);
      if (client && minimap) geometry = Object.freeze({ gameClientRectPx: client, minimapRectPx: minimap });
    }
    // Nach "disabled"/"waiting_game" wird nichts aus einer früheren Partie weitergereicht.
    const carry = raw.status !== "disabled" && raw.status !== "waiting_game";
    return Object.freeze({
      schemaVersion: SCHEMA_VERSION,
      revision: raw.revision,
      sessionKey: raw.sessionKey == null ? null : raw.sessionKey,
      gameTime: finite(raw.gameTime) ? raw.gameTime : null,
      status: raw.status,
      reason: strOrNull(raw.reason),
      config,
      observedAtUnixMs: raw.observedAtUnixMs,
      geometry,
      jungler: carry ? normalizeJungler(raw.jungler) : null,
      probability: carry ? normalizeProbability(raw.probability) : null,
      sighting: carry ? normalizeSighting(raw.sighting) : null,
    });
  }

  // ---- Jungler-Status (Präzedenz wie in der Referenz) ------------------------
  // Unbekannt/nie gesehen ist UNSEEN, nicht MIA: MIA braucht einen Beleg
  // (letzter Ort, letzte Sichtzeit oder gemessene Dauer).
  function deriveJunglerStatus(j) {
    if (!j) return { kind: "none", level: "muted", location: null, seconds: 0 };
    if (j.isDead) {
      return { kind: "dead", level: "safe", location: j.lastKnownLocation, seconds: j.respawnSeconds === null ? null : Math.max(0, Math.ceil(j.respawnSeconds)) };
    }
    if (j.location !== null) return { kind: "spotted", level: "info", location: j.location, seconds: 0 };
    const evidence = j.lastKnownLocation !== null || j.lastSeenAtGameTime !== null || j.miaDuration > 0;
    if (j.isMia && evidence) {
      return { kind: "mia", level: j.miaDuration >= MIA_DANGER_SECONDS ? "danger" : "warning", location: j.lastKnownLocation, seconds: Math.floor(j.miaDuration) };
    }
    if (j.miaDuration > 0 && j.lastKnownLocation !== null) {
      return { kind: "fading", level: "info", location: j.lastKnownLocation, seconds: Math.floor(j.miaDuration) };
    }
    return { kind: "unseen", level: "muted", location: null, seconds: 0 };
  }
  function describeJungler(status, t) {
    const lastSeen = (location) => t("jungle.panel.lastSeen", { location });
    switch (status.kind) {
      case "none": return { level: "muted", chip: null, detail: t("jungle.panel.none") };
      case "dead": return { level: status.level, chip: t("jungle.panel.dead"), detail: status.seconds === null ? t("jungle.panel.respawnUnknown") : t("jungle.panel.respawnIn", { seconds: status.seconds }) };
      case "spotted": return { level: status.level, chip: t("jungle.panel.spotted"), detail: status.location };
      case "mia": return { level: status.level, chip: `${t("jungle.panel.mia")} ${clockText(status.seconds)}`, detail: status.location === null ? t("jungle.panel.notSeen") : lastSeen(status.location) };
      case "fading": return { level: status.level, chip: t("jungle.panel.agoShort", { time: `${status.seconds}s` }), detail: lastSeen(status.location) };
      default: return { level: "muted", chip: null, detail: t("jungle.panel.notSeen") };
    }
  }

  // ---- Heatmap-Mathematik ----------------------------------------------------
  function spreadFactor(spread) {
    if (!(spread > 0)) return 1;
    if (spread >= HEAT.spreadFull) return HEAT.spreadFloor;
    return 1 - (spread / HEAT.spreadFull) * (1 - HEAT.spreadFloor);
  }
  function unseenFactor(unseenS) {
    if (!(unseenS > 0)) return HEAT.unseenFloor;
    if (unseenS >= HEAT.unseenFull) return 1;
    return HEAT.unseenFloor + (unseenS / HEAT.unseenFull) * (1 - HEAT.unseenFloor);
  }
  const frameFactor = (frame) => spreadFactor(frame.spread) * unseenFactor(frame.unseen_s);
  function heatColor(p) {
    const t = clamp01(p), a = HEAT.colorLow, b = HEAT.colorHigh;
    return [0, 1, 2].map((i) => Math.round(a[i] + (b[i] - a[i]) * t));
  }
  function maxProbability(cells) {
    let max = 0;
    for (const c of cells) { const p = clamp01(c.p); if (p > max) max = p; }
    return max;
  }
  // Zeitunabhängiger Anteil der Mittelpunkt-Deckkraft: (p / maxP) * (centerMax / canvasMax).
  // Der zeitabhängige Faktor wird danach multipliziert (gleiche Reihenfolge wie zuvor).
  function centerBase(p, maxP) {
    return (clamp01(p) / maxP) * (HEAT.centerMax / HEAT.canvasMax);
  }
  function blobAlpha(base, factor) {
    if (factor <= 0) return 0;
    return Math.min(1, base * factor);
  }
  function centerAlpha(p, maxP, factor) {
    if (maxP <= 0) return 0;
    return blobAlpha(centerBase(p, maxP), factor);
  }
  // Alles, was nur von Zellen und Größe abhängt (Position, Radius, Farbe, Basis-Deckkraft).
  // Zellen sind normierte Minimap-Positionen (kein Transponieren, keine Spiegelung).
  function prepareBlobs(cells, size) {
    const maxP = maxProbability(cells), radius = size.width * HEAT.radiusRatio, prepared = [];
    if (maxP <= 0) return prepared;
    for (const c of cells) {
      const color = heatColor(c.p);
      prepared.push({ x: c.x * size.width, y: c.y * size.height, radius, color, rgb: color.join(", "), base: centerBase(c.p, maxP) });
    }
    return prepared;
  }
  function blobSpecs(cells, size, factor) {
    const specs = [];
    for (const b of prepareBlobs(cells, size)) {
      const alpha = blobAlpha(b.base, factor);
      if (alpha <= 0) continue;
      specs.push({ x: b.x, y: b.y, radius: b.radius, color: b.color, alpha });
    }
    return specs;
  }
  function drawBlobs(ctx, prepared, factor) {
    for (const b of prepared) {
      const alpha = blobAlpha(b.base, factor);
      if (alpha <= 0) continue;
      const gradient = ctx.createRadialGradient(b.x, b.y, 0, b.x, b.y, b.radius);
      gradient.addColorStop(0, `rgba(${b.rgb}, ${alpha})`);
      gradient.addColorStop(1, `rgba(${b.rgb}, 0)`);
      ctx.fillStyle = gradient;
      ctx.beginPath();
      ctx.arc(b.x, b.y, b.radius, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  function cellsEqual(a, b) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (a[i].x !== b[i].x || a[i].y !== b[i].y || a[i].p !== b[i].p) return false;
    return true;
  }
  // Derselbe Frame = gleicher Sensor-Zeitstempel UND gleicher Inhalt. validateSnapshot
  // legt je Snapshot ein neues Frame-Objekt an, Objektidentität erkennt eine
  // unveränderte Wiederholung daher nie. Gleicher Zeitstempel mit anderem Inhalt
  // (z. B. der Leer-Frame des Schätzers, der den letzten Zeitstempel behält) ist
  // ein eigener, neuer Frame.
  function sameProbabilityFrame(a, b) {
    return a.timestamp === b.timestamp && a.champion === b.champion && a.spread === b.spread && a.unseen_s === b.unseen_s
      && a.is_dead === b.is_dead && a.respawn_in_s === b.respawn_in_s && a.game_time === b.game_time && cellsEqual(a.cells, b.cells);
  }

  // Zeichnet Frames mit 350-ms-Überblendung. Alles Zeitabhängige ist injiziert.
  function createHeatmapRenderer({ canvas, now = () => performance.now(), raf = (cb) => requestAnimationFrame(cb), caf = (id) => cancelAnimationFrame(id), reducedMotion = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches }) {
    let committed = null; // zuletzt vollständig gezeichneter Zustand
    let backing = null; // { width, height, dpr }
    let anim = null; // { id }
    const ctx2d = () => canvas.getContext("2d");

    function cancelAnim() {
      if (anim) { caf(anim.id); anim = null; }
    }
    function sizeCanvas(size, dpr) {
      const width = Math.max(1, Math.round(size.width * dpr)), height = Math.max(1, Math.round(size.height * dpr));
      if (backing && backing.width === width && backing.height === height && backing.dpr === dpr) return false;
      canvas.width = width; canvas.height = height;
      backing = { width, height, dpr };
      return true;
    }
    function clear() {
      cancelAnim();
      committed = null;
      const ctx = ctx2d();
      if (ctx && backing) { ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, backing.width, backing.height); }
    }
    // Position, Radius und Farbe der Blobs eines Ziels (`{ cells, factor }`) hängen nur
    // von Zellen und Größe ab: einmal je Ziel und Größe vorbereiten, nicht je Frame.
    function blobsFor(target, size) {
      const cached = target.prepared;
      if (!cached || cached.width !== size.width || cached.height !== size.height) {
        target.prepared = { width: size.width, height: size.height, blobs: prepareBlobs(target.cells, size) };
      }
      return target.prepared.blobs;
    }
    function draw(ctx, size, dpr, from, to, progress) {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size.width, size.height);
      if (from && progress < 1) drawBlobs(ctx, blobsFor(from, size), from.factor * (1 - progress));
      drawBlobs(ctx, blobsFor(to, size), to.factor * progress);
    }
    function paint(frame, size, dpr) {
      if (!frame || !size) { clear(); return; }
      const ctx = ctx2d();
      if (!ctx) return;
      const resized = sizeCanvas(size, dpr);
      if (resized) { cancelAnim(); committed = null; }
      const next = { cells: frame.cells, factor: frameFactor(frame) };
      if (committed && !anim && cellsEqual(committed.cells, next.cells)) {
        // Gleiche Zellen: nur Streuung/Unseen-Faktor hat sich geändert -> sofort nachziehen.
        if (committed.factor !== next.factor) { draw(ctx, size, dpr, null, next, 1); committed = next; }
        return;
      }
      // Erneutes Zeichnen desselben Ziels (z. B. durch Live-Updates) darf eine
      // laufende Überblendung nicht neu starten.
      if (anim && anim.target.factor === next.factor && cellsEqual(anim.target.cells, next.cells)) return;
      cancelAnim();
      const from = committed;
      if (!from || reducedMotion()) {
        draw(ctx, size, dpr, null, next, 1);
        committed = next;
        return;
      }
      const start = now();
      // Zeichnen auf höchstens 30 Hz, phasenstabil relativ zum Fade-Start: der erste
      // Callback und der Abschluss (progress >= 1) zeichnen immer, dazwischen nur der
      // erste Callback ab dem jeweils nächsten Termin k * (1000/30) ms.
      let nextDue = -Infinity;
      const step = () => {
        const elapsed = now() - start;
        const progress = Math.min(1, Math.max(0, elapsed / HEAT.fadeMs));
        if (progress >= 1 || elapsed >= nextDue) {
          draw(ctx, size, dpr, from, next, progress);
          nextDue = (Math.floor(Math.max(0, elapsed) / DRAW_INTERVAL_MS) + 1) * DRAW_INTERVAL_MS;
        }
        if (progress < 1) anim = { id: raf(step), target: next };
        else { anim = null; committed = next; }
      };
      anim = { id: raf(step), target: next };
    }
    return { paint, clear, dispose: clear, isAnimating: () => anim !== null };
  }

  // ---- Frische & Sichtbarkeit (rein) ----------------------------------------
  // Ein Wahrscheinlichkeitsframe lebt genau frameTtlMs ab seinem lokalen Eingang
  // (receivedAt, Unix-ms, vom Controller) und nie ab dem Sensor-Zeitstempel im
  // Payload (Scoutr mn()). Ohne Eingang (null) gilt der Frame als abgelaufen.
  // Kleine negative Alter (lokale Uhr springt kurz zurück) bleiben gültig.
  function probabilityFresh(receivedAt, nowMs) {
    if (!finite(receivedAt)) return false;
    const age = nowMs - receivedAt;
    return age >= -1000 && age < HEAT.frameTtlMs;
  }
  // Entscheidet, was auf der Minimap gezeigt wird. Rückgabe.mode:
  // "hidden" | "respawn" | "cells".
  function heatmapPlan(snapshot, { nowMs, gameLive, probabilityReceivedAt = null, moving = false, allowed = true }) {
    const hidden = (reason) => ({ mode: "hidden", reason });
    if (!allowed) return hidden("overlay-off");
    if (moving) return hidden("edit");
    if (!snapshot) return hidden("no-snapshot");
    if (!snapshot.config.enabled || !snapshot.config.heatmapEnabled) return hidden("config");
    if (snapshot.status !== "tracking") return hidden("status");
    if (!snapshot.geometry) return hidden("no-geometry");
    if (!gameLive) return hidden("stale-game");
    const frame = snapshot.probability;
    if (!frame) return hidden("no-frame");
    if (!probabilityFresh(probabilityReceivedAt, nowMs)) return hidden("expired");
    if (frame.game_time === null || frame.game_time < HEAT.minGameTime) return hidden("early");
    if (frame.is_dead) {
      return { mode: "respawn", seconds: frame.respawn_in_s === null ? null : Math.max(0, Math.round(frame.respawn_in_s)) };
    }
    if (frame.cells.length === 0) return hidden("no-cells");
    return { mode: "cells", frame };
  }
  // Physische Pixel (Minimap client-relativ, Client global) -> CSS-Pixel dieses
  // Overlay-Fensters über den vorhandenen Ursprung + Skalierung.
  function minimapCssRect(geometry, origin) {
    if (!geometry || !origin || !finite(origin.x) || !finite(origin.y) || !finite(origin.scale) || origin.scale <= 0) return null;
    const c = geometry.gameClientRectPx, m = geometry.minimapRectPx, s = origin.scale;
    return { left: (c.x + m.x - origin.x) / s, top: (c.y + m.y - origin.y) / s, width: m.width / s, height: m.height / s };
  }
  // Nächster Zeitpunkt, an dem sich die Heatmap-Entscheidung ohne neuen Snapshot ändert.
  function nextHeatDeadlineMs(snapshot, clock, nowMs, probabilityReceivedAt = null) {
    const candidates = [];
    if (snapshot && snapshot.probability && finite(probabilityReceivedAt)) candidates.push(probabilityReceivedAt + HEAT.frameTtlMs);
    if (clock) candidates.push(clock.at + HEAT.gameStaleMs);
    const future = candidates.filter((t) => t > nowMs);
    return future.length ? Math.min(...future) - nowMs : null;
  }

  // ---- Sichtungs-Streifen ----------------------------------------------------
  // Alter und Verfall zählen ab dem lokalen Eingang (receivedAt, Unix-ms), nicht
  // ab dem Sensor-Zeitstempel. Ohne Eingang (null) gibt es keinen Streifen.
  function sightingStrip(snapshot, nowMs, receivedAt) {
    const s = snapshot && snapshot.sighting;
    if (!s || !snapshot.sessionKey || !finite(receivedAt)) return null;
    const elapsed = Math.max(0, nowMs - receivedAt);
    if (elapsed > STRIP.expireMs) return null;
    return { location: s.location, seconds: Math.max(0, Math.floor(elapsed / 1000)), fresh: elapsed < STRIP.freshMs, reason: s.reason };
  }

  // ---- Controller -------------------------------------------------------------
  function createController({ subscribe, load, save, now = () => Date.now(), retryMs = 5000, schedule = (fn, ms) => setTimeout(fn, ms), unschedule = (id) => clearTimeout(id) }) {
    let current = null, error = null, configError = null, pending = null;
    let unlisten = null, connecting = false, disposed = false, sequence = 0, clock = null, retryTimer = null;
    const listeners = new Set(), snapshotListeners = new Set();
    // Erster lokaler Eingang je Sitzung + Sensor-Zeitstempel (wie Scoutr:
    // receivedAt = Date.now()). Nur ein nicht per Live-Event eingegangener
    // Altstand (Hydrierung/Command-Antwort), der schon älter als die
    // Streifen-Lebensdauer ist, bekommt keinen Eingang.
    const receipts = new Map();
    function noteReceipt(snapshot, source) {
      const s = snapshot.sighting;
      if (!s || !snapshot.sessionKey) return;
      const key = `${snapshot.sessionKey}|${s.timestamp}`;
      if (receipts.has(key)) return;
      const t = now();
      receipts.set(key, source !== "event" && t - s.timestamp * 1000 > STRIP.expireMs ? null : t);
      if (receipts.size > 64) receipts.delete(receipts.keys().next().value);
    }
    const receivedAtOf = (snapshot) => {
      const s = snapshot && snapshot.sighting;
      if (!s || !snapshot.sessionKey) return null;
      const t = receipts.get(`${snapshot.sessionKey}|${s.timestamp}`);
      return t === undefined ? null : t;
    };
    // Lokaler Eingang des Wahrscheinlichkeitsframes (wie Scoutr mn(): der Frame
    // lebt HEAT.frameTtlMs ab Ankunft, der Sensor-Zeitstempel im Payload zählt
    // nicht). Neu ist ein Frame bei anderer Sitzung, anderem Zeitstempel oder, bei
    // gleichem Zeitstempel, anderem Inhalt. Eine unveränderte Wiederholung in einem
    // späteren Snapshot und jedes lokale Neuzeichnen erneuern den Eingang nicht.
    // Nur ein nicht per Live-Event eingegangener Altstand (Hydrierung/Command-
    // Antwort), dessen Zeitstempel schon älter als frameTtlMs ist, bekommt keinen
    // Eingang (at === null) und bleibt verborgen.
    // Der zuletzt gesehene Frame bleibt auch über Snapshots ohne Frame hinweg
    // gemerkt (wie die Map bei den Sichtungen): eine später erneut gesendete,
    // identische Kopie bekommt keine neue Lebensdauer.
    let probabilityReceipt = null; // { sessionKey, frame, at }
    function noteProbabilityReceipt(snapshot, source) {
      const frame = snapshot.probability, last = probabilityReceipt;
      if (!frame) return;
      if (last && last.sessionKey === snapshot.sessionKey && sameProbabilityFrame(last.frame, frame)) return;
      const t = now();
      probabilityReceipt = { sessionKey: snapshot.sessionKey, frame, at: source !== "event" && t - frame.timestamp * 1000 > HEAT.frameTtlMs ? null : t };
    }
    // Eingang des Frames im aktuellen Snapshot; null ohne Frame oder ohne Eingang.
    const probabilityReceivedAt = () => (current && current.probability && probabilityReceipt ? probabilityReceipt.at : null);
    const emit = () => { for (const fn of [...listeners]) fn(); };

    function trackClock(snapshot) {
      const t = now();
      const reference = snapshot.observedAtUnixMs > 0 ? Math.min(t, snapshot.observedAtUnixMs) : t;
      if (!clock || clock.session !== snapshot.sessionKey || clock.gameTime !== snapshot.gameTime) {
        clock = { session: snapshot.sessionKey, gameTime: snapshot.gameTime, at: reference };
      }
    }
    // Revisionen sind streng monoton; ältere oder gleiche Stände werden verworfen.
    function accept(raw, source = "event") {
      if (disposed) return false;
      const snapshot = validateSnapshot(raw);
      if (!snapshot || (current && snapshot.revision <= current.revision)) return false;
      current = snapshot;
      error = null;
      trackClock(snapshot);
      noteReceipt(snapshot, source);
      noteProbabilityReceipt(snapshot, source);
      for (const fn of [...snapshotListeners]) fn(snapshot, source);
      emit();
      return true;
    }
    function armRetry() {
      if (disposed || !retryMs || retryTimer !== null || current) return;
      retryTimer = schedule(() => { retryTimer = null; connect(); }, retryMs);
    }
    async function connect() {
      if (connecting || disposed) return;
      connecting = true;
      try {
        if (!unlisten) {
          const stop = await subscribe((event) => accept(event && event.payload, "event"));
          if (disposed) { stop(); return; }
          unlisten = stop;
        }
        accept(await load(), "snapshot");
        if (!current) throw new Error("Invalid jungle tracker snapshot");
      } catch (cause) {
        if (!disposed && !current) { error = messageOf(cause); emit(); armRetry(); }
      } finally {
        connecting = false;
      }
    }
    async function setConfig(patch) {
      if (disposed) throw new Error("Jungle tracker disposed");
      if (!current) throw new Error(error || "Jungle tracker state is not loaded yet");
      const desired = buildConfig(patch, pending ? pending.config : current.config);
      const mine = ++sequence;
      pending = { config: desired, sequence: mine };
      configError = null;
      emit();
      try {
        const snapshot = validateSnapshot(await save(desired));
        if (disposed) return current;
        if (!snapshot) throw new Error("Invalid jungle tracker response");
        accept(snapshot, "command");
        if (mine === sequence) { pending = null; emit(); }
        return current;
      } catch (cause) {
        if (mine === sequence) { pending = null; configError = messageOf(cause); emit(); }
        throw cause;
      }
    }
    function isGameLive(nowMs = now()) {
      if (!current || !LIVE_STATUSES.has(current.status) || current.sessionKey === null) return false;
      const reference = current.gameTime !== null && clock ? clock.at : current.observedAtUnixMs;
      return nowMs - reference <= HEAT.gameStaleMs;
    }
    return Object.freeze({
      connect, setConfig, accept, isGameLive,
      sightingReceivedAt: (snapshot = current) => receivedAtOf(snapshot),
      probabilityReceivedAt,
      get: () => current,
      getError: () => error,
      getConfigError: () => configError,
      isPending: () => pending !== null,
      effectiveConfig: () => (pending ? pending.config : current ? current.config : null),
      clock: () => clock,
      onChange(fn) { listeners.add(fn); return () => listeners.delete(fn); },
      onSnapshot(fn) { snapshotListeners.add(fn); return () => snapshotListeners.delete(fn); },
      dispose() {
        disposed = true;
        if (unlisten) { unlisten(); unlisten = null; }
        if (retryTimer !== null) { unschedule(retryTimer); retryTimer = null; }
        listeners.clear(); snapshotListeners.clear();
      },
    });
  }

  // ---- Sprachausgabe (nur ein Overlay-Konsument) -------------------------------
  function speechText(location, lang) {
    const code = SPEECH.templates[lang] ? lang : "en";
    const label = (SPEECH.locations[code] && SPEECH.locations[code][location]) || SPEECH.locations.en[location] || location;
    return format(SPEECH.templates[code], { location: label });
  }
  // Spricht ausschließlich reason === "appeared", genau einmal je
  // Sitzung + Sensor-Zeitstempel. Hydrierte (Getter/Command-)Stände und
  // veraltete Alarme merken sich nur den Schlüssel.
  function createSpeech({ synth, Utterance, getLang = () => "en", now = () => Date.now(), maxAgeMs = SPEECH_MAX_AGE_MS }) {
    const available = !!synth && typeof synth.speak === "function" && typeof Utterance === "function";
    const state = { status: available ? "ready" : "unavailable", error: available ? null : "speechSynthesis unavailable", spoken: 0 };
    const seen = [];
    const listeners = new Set();
    const notify = () => { for (const fn of [...listeners]) fn(); };
    function remember(key) {
      seen.push(key);
      if (seen.length > 64) seen.shift();
    }
    function consider(snapshot, { source = "event", allowed = true } = {}) {
      const s = snapshot && snapshot.sighting;
      if (!s || !snapshot.sessionKey) return "none";
      const key = `${snapshot.sessionKey}|${s.timestamp}`;
      if (seen.includes(key)) return "duplicate";
      remember(key);
      if (source !== "event") return "hydrated";
      if (s.reason !== "appeared") return "silent";
      if (!allowed || !snapshot.config.enabled || !snapshot.config.calloutsEnabled) return "disabled";
      if (now() - s.timestamp * 1000 > maxAgeMs) return "stale";
      if (!available) return "unavailable";
      try {
        const lang = getLang();
        const utterance = new Utterance(speechText(s.location, lang));
        utterance.lang = SPEECH.langTags[SPEECH.templates[lang] ? lang : "en"];
        utterance.onerror = (event) => {
          const reason = event && event.error;
          if (reason === "canceled" || reason === "interrupted") return;
          state.status = "error"; state.error = String(reason || "speech error"); notify();
        };
        synth.speak(utterance);
        state.status = "ready"; state.error = null; state.spoken += 1;
        notify();
        return "spoken";
      } catch (cause) {
        state.status = "error"; state.error = messageOf(cause); notify();
        return "error";
      }
    }
    return Object.freeze({ consider, getState: () => ({ ...state }), onState(fn) { listeners.add(fn); return () => listeners.delete(fn); } });
  }

  // ---- Anzeige-Modell (rein) -----------------------------------------------------
  function describeTracker(snapshot, error, nowMs, gameLive, receivedAt = null, probabilityReceivedAt = null) {
    if (!snapshot) return error ? { state: "unavailable", error, inGame: false, strip: null, jungler: null } : { state: "loading", inGame: false, strip: null, jungler: null };
    const base = { reason: snapshot.reason, strip: null, jungler: null, inGame: false, error: null };
    if (snapshot.status === "disabled") return { ...base, state: "disabled" };
    if (snapshot.status === "waiting_game") return { ...base, state: "waiting_game" };
    if (snapshot.status === "unavailable") return { ...base, state: "unavailable", error: snapshot.reason };
    if (!gameLive) return { ...base, state: "stale" };
    const model = {
      ...base, state: snapshot.status, inGame: true,
      strip: sightingStrip(snapshot, nowMs, receivedAt),
      jungler: snapshot.jungler ? { champion: snapshot.jungler.champion, championId: snapshot.jungler.championId, status: deriveJunglerStatus(snapshot.jungler) } : null,
    };
    if (snapshot.status === "tracking") {
      const plan = heatmapPlan(snapshot, { nowMs, gameLive, probabilityReceivedAt, moving: false, allowed: true });
      model.heatmapActive = plan.mode === "cells";
    }
    return model;
  }

  // ---- DOM-Bausteine -------------------------------------------------------------
  function h(doc, tag, cls, text) {
    const node = doc.createElement(tag);
    if (cls) node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  }
  function setText(node, text) {
    if (node && node.textContent !== text) node.textContent = text;
  }
  function buildJunglerBlock(doc, model, t, { iconUrl, speechState, calloutsEnabled } = {}) {
    const nodes = [];
    const described = describeJungler(model.jungler ? model.jungler.status : { kind: "none" }, t);
    const wrap = h(doc, "div", `ov-jungler ov-jungler--${described.level}`);
    if (model.jungler) {
      const head = h(doc, "div", "ov-jungler__head");
      const url = iconUrl && model.jungler.championId ? iconUrl(model.jungler.championId) : null;
      if (url) {
        const icon = h(doc, "img", "ov-jungler__icon");
        icon.alt = ""; icon.decoding = "async"; icon.src = url;
        icon.addEventListener("error", () => { icon.hidden = true; });
        head.append(icon);
      }
      head.append(h(doc, "span", "ov-jungler__name", model.jungler.champion));
      if (described.chip) head.append(h(doc, "span", "ov-jungler__chip", described.chip));
      wrap.append(head);
    }
    wrap.append(h(doc, "div", model.jungler ? "ov-jungler__detail" : "ov-jungler__none", described.detail));
    nodes.push(wrap);
    if (model.strip) {
      const strip = h(doc, "div", `gank-sighting${model.strip.fresh ? " gank-sighting--fresh" : ""}`);
      strip.append(t("jungle.strip.seen", { location: model.strip.location }) + " ");
      strip.append(h(doc, "span", "gank-sighting__ago", t("jungle.strip.ago", { seconds: model.strip.seconds })));
      nodes.push(strip);
    }
    if (model.heatmapActive) nodes.push(h(doc, "div", "ov-jungler__note", t("jungle.estimate.note")));
    if (calloutsEnabled && speechState && speechState.status !== "ready") {
      const key = speechState.status === "unavailable" ? "jungle.speech.unavailable" : "jungle.speech.error";
      const note = h(doc, "div", "ov-jungler__note ov-jungler__note--error", t(key, { error: speechState.error || "" }));
      note.setAttribute("role", "status");
      nodes.push(note);
    }
    return nodes;
  }
  const STATE_NOTE = Object.freeze({
    loading: ["jungle.status.loading", "state-chip--stale"],
    unavailable: ["jungle.status.unavailable", "state-chip--danger"],
    waiting_game: ["jungle.status.waiting_game", "state-chip--stale"],
    stale: ["jungle.status.stale", "state-chip--stale"],
    unsupported: ["jungle.status.unsupported", "state-chip--warn"],
    needs_calibration: ["jungle.status.needs_calibration", "state-chip--warn"],
    loading_icons: ["jungle.status.loading_icons", "state-chip--stale"],
    tracking: ["jungle.status.tracking", "state-chip--live"],
  });

  // Einmal-Timer für den Zeitpunkt, an dem die Partie ohne neuen Snapshot als
  // veraltet gilt (Spieluhr 15 s unverändert) -> erneut rendern.
  function createStaleWatch(controller, render, now, schedule, unschedule) {
    let id = null;
    return {
      arm() {
        if (id !== null) { unschedule(id); id = null; }
        const clock = controller.clock();
        if (!clock || !controller.isGameLive(now())) return;
        const wait = clock.at + HEAT.gameStaleMs - now();
        if (wait > 0) id = schedule(() => { id = null; render(); }, wait + 5);
      },
      dispose() { if (id !== null) { unschedule(id); id = null; } },
    };
  }

  // Overlay-Panel (verschiebbar, Hold-Gating macht overlay.js).
  function createPanelView({ node, controller, isAllowed = () => true, isMoving = () => false, iconUrl, speech, now = () => Date.now(), doc = document, every = (fn, ms) => setInterval(fn, ms), stop = (id) => clearInterval(id), schedule = (fn, ms) => setTimeout(fn, ms), unschedule = (id) => clearTimeout(id) }) {
    let timer = null;
    const watch = createStaleWatch(controller, () => render(), now, schedule, unschedule);
    function render() {
      if (isMoving()) { // Move-Modus zeigt Platzhalter
        if (timer !== null) { stop(timer); timer = null; }
        watch.dispose();
        return;
      }
      const snapshot = controller.get(), t = now();
      const model = describeTracker(snapshot, controller.getError(), t, controller.isGameLive(t), controller.sightingReceivedAt(), controller.probabilityReceivedAt());
      const visible = isAllowed() && !!snapshot && snapshot.config.enabled && model.inGame;
      node.hidden = !visible;
      watch.arm();
      if (!visible) {
        node.replaceChildren();
        if (timer !== null) { stop(timer); timer = null; }
        return;
      }
      const block = model.state === "tracking"
        ? buildJunglerBlock(doc, model, tr, { iconUrl, speechState: speech ? speech.getState() : null, calloutsEnabled: snapshot.config.calloutsEnabled })
        : [h(doc, "div", "ov-jungler__note", tr(STATE_NOTE[model.state][0])),
          h(doc, "div", "ov-jungler__detail", model.reason || tr(`jungle.status.${model.state}Body`))];
      const prefix = h(doc, "div", "op-title", tr("jungle.panel.title"));
      node.replaceChildren(prefix, ...block);
      if (model.strip && timer === null) timer = every(render, 1000);
      if (!model.strip && timer !== null) { stop(timer); timer = null; }
    }
    return { render, dispose() { if (timer !== null) stop(timer); timer = null; watch.dispose(); } };
  }

  // Minimap-Heatmap-Ebene im Overlay.
  function createHeatmapView({ layer, canvas, respawn, chip, tag, controller, getOrigin, isMoving = () => false, isAllowed = () => true, now = () => Date.now(), dpr = () => (typeof window !== "undefined" && window.devicePixelRatio) || 1, renderer, schedule = (fn, ms) => setTimeout(fn, ms), unschedule = (id) => clearTimeout(id) }) {
    const painter = renderer || createHeatmapRenderer({ canvas });
    let timer = null;
    function hide() {
      layer.hidden = true;
      painter.clear();
      respawn.hidden = true;
    }
    function render() {
      if (timer !== null) { unschedule(timer); timer = null; }
      const snapshot = controller.get(), t = now();
      const receivedAt = controller.probabilityReceivedAt();
      const plan = heatmapPlan(snapshot, { nowMs: t, gameLive: controller.isGameLive(t), probabilityReceivedAt: receivedAt, moving: isMoving(), allowed: isAllowed() });
      const css = plan.mode === "hidden" ? null : minimapCssRect(snapshot.geometry, getOrigin());
      if (!css) { hide(); } else {
        layer.hidden = false;
        layer.style.left = `${css.left}px`; layer.style.top = `${css.top}px`;
        layer.style.width = `${css.width}px`; layer.style.height = `${css.height}px`;
        if (plan.mode === "respawn") {
          painter.clear();
          canvas.hidden = true; tag.hidden = true; respawn.hidden = false;
          setText(chip, plan.seconds === null ? tr("jungle.heatmap.respawningUnknown") : tr("jungle.heatmap.respawning", { seconds: plan.seconds }));
        } else {
          respawn.hidden = true; canvas.hidden = false; tag.hidden = false;
          setText(tag, tr("jungle.estimate.tag"));
          painter.paint(plan.frame, { width: css.width, height: css.height }, dpr());
        }
      }
      const wait = nextHeatDeadlineMs(snapshot, controller.clock(), t, receivedAt);
      // Nur Frische-/Spieluhr-Fristen können die Entscheidung ohne neuen Snapshot
      // ändern; bei geschlossenen Sichtbarkeitsgates kommt das Wiedereinblenden
      // immer über ein neues render() (Schalter, Move-Ende, Snapshot).
      const gated = plan.mode === "hidden" && ["overlay-off", "edit", "config", "status", "no-geometry"].includes(plan.reason);
      if (!gated && wait !== null && snapshot && snapshot.status === "tracking") timer = schedule(render, wait + 5);
    }
    return { render, dispose() { if (timer !== null) unschedule(timer); painter.dispose(); } };
  }

  // Statuskarte im Live-Tab des Hauptfensters.
  // `isVisible`: unsichtbar (Tab inaktiv, Fenster verborgen) wird weder das DOM neu
  // aufgebaut noch der Sekundentimer betrieben; beim Sichtbarwerden ruft der Aufrufer
  // `render()` genau einmal nach.
  function bindStatusCard(doc, { controller, now = () => Date.now(), iconUrl, isVisible = () => true, every = (fn, ms) => setInterval(fn, ms), stop = (id) => clearInterval(id), schedule = (fn, ms) => setTimeout(fn, ms), unschedule = (id) => clearTimeout(id) }) {
    const card = doc.getElementById("jungle-live-card");
    if (!card) return null;
    const body = doc.getElementById("jungle-live-body");
    const chipNode = doc.getElementById("jungle-live-chip");
    let timer = null;
    const watch = createStaleWatch(controller, () => render(), now, schedule, unschedule);
    function render() {
      if (!isVisible()) {
        if (timer !== null) { stop(timer); timer = null; }
        watch.dispose();
        return;
      }
      const snapshot = controller.get(), t = now();
      const model = describeTracker(snapshot, controller.getError(), t, controller.isGameLive(t), controller.sightingReceivedAt(), controller.probabilityReceivedAt());
      const visible = model.state !== "disabled";
      watch.arm();
      card.hidden = !visible;
      if (!visible) { body.replaceChildren(); if (timer !== null) { stop(timer); timer = null; } return; }
      const note = STATE_NOTE[model.state];
      chipNode.className = `state-chip ${note[1]}`;
      setText(chipNode, tr(note[0]));
      const nodes = [];
      if (model.state === "unavailable") {
        nodes.push(h(doc, "p", "settings-hint", tr("jungle.status.unavailableBody", { error: model.error || "" })));
      } else if (model.state === "tracking" || model.state === "needs_calibration" || model.state === "loading_icons" || model.state === "unsupported") {
        if (model.state !== "tracking" && model.reason) nodes.push(h(doc, "p", "settings-hint", model.reason));
        else if (model.state !== "tracking") nodes.push(h(doc, "p", "settings-hint", tr(`jungle.status.${model.state}Body`)));
        if (model.state === "tracking") nodes.push(...buildJunglerBlock(doc, model, tr, { iconUrl }));
      } else {
        nodes.push(h(doc, "p", "settings-hint", tr(`jungle.status.${model.state}Body`)));
      }
      body.replaceChildren(...nodes);
      if (model.strip && timer === null) timer = every(render, 1000);
      if (!model.strip && timer !== null) { stop(timer); timer = null; }
    }
    return { render, dispose() { if (timer !== null) stop(timer); timer = null; watch.dispose(); } };
  }

  // ---- Kalibrierungsvorschlag ------------------------------------------------------
  // Der Vorschlag ist read-only und wird NIE automatisch übernommen.
  function validateProposal(raw) {
    if (!raw || typeof raw !== "object" || typeof raw.layoutKey !== "string" || !raw.layoutKey) return null;
    const r = raw.rect;
    if (!r || ![r.x, r.y, r.width, r.height].every(finite) || r.x < 0 || r.y < 0 || r.width < 64 || r.height < 64 || r.width > 1200 || r.height > 1200) return null;
    if (!finite(raw.confidence) || raw.confidence < 0 || raw.confidence > 100) return null;
    return Object.freeze({ layoutKey: raw.layoutKey, rect: Object.freeze({ x: r.x, y: r.y, width: r.width, height: r.height }), confidence: raw.confidence });
  }
  const confidencePercent = (c) => Math.round(c <= 1 ? c * 100 : c);
  function rectsClose(a, b) {
    const tolerance = 0.03 * Math.max(a.width, b.width);
    return Math.abs(a.x - b.x) <= tolerance && Math.abs(a.y - b.y) <= tolerance && Math.abs(a.width - b.width) <= tolerance && Math.abs(a.height - b.height) <= tolerance;
  }
  // Übernimmt den bestätigten Rahmen in minimapCalibration_v1: andere
  // Layout-Schlüssel bleiben unverändert; Anker des Layouts bleiben nur, wenn
  // der neue Rahmen praktisch derselbe ist (sie sind relativ zum Rahmen).
  function mergeCalibration(all, proposal) {
    const previous = all && typeof all === "object" && !Array.isArray(all) ? all : {};
    const out = {};
    for (const [key, value] of Object.entries(previous)) if (key !== proposal.layoutKey) out[key] = value;
    const old = previous[proposal.layoutKey];
    const sameFrame = old && old.rect && [old.rect.x, old.rect.y, old.rect.width, old.rect.height].every(finite) && rectsClose(old.rect, proposal.rect);
    const anchors = sameFrame && old.anchors && typeof old.anchors === "object" && !Array.isArray(old.anchors) ? { ...old.anchors } : {};
    out[proposal.layoutKey] = { rect: { x: proposal.rect.x, y: proposal.rect.y, width: proposal.rect.width, height: proposal.rect.height }, anchors };
    for (const key of Object.keys(out)) {
      if (Object.keys(out).length <= 20) break;
      if (key !== proposal.layoutKey) delete out[key];
    }
    return out;
  }

  // ---- Einstellungen (Hauptfenster) ----------------------------------------------------
  // `isVisible`: nur die DOM-Arbeit ist an die Sichtbarkeit (Einstellungstab aktiv,
  // Fenster nicht verborgen) gebunden. Die Kontextprüfung samt Invalidierung eines
  // veralteten Kalibrierungsvorschlags läuft immer, damit ein verborgener
  // Kontextwechsel A -> B -> A einen ungültigen Vorschlag nicht wieder bestätigbar macht.
  function bindSettings(doc, { controller, getInGame = () => false, getCalibrationContext = () => null, openMinimap, canOpenMinimap = () => true, detect, storage, speechAvailable = () => true, isVisible = () => true }) {
    const $id = (id) => doc.getElementById(id);
    const refs = {
      enabled: $id("jungle-enabled"), heatmap: $id("jungle-heatmap"), callouts: $id("jungle-callouts"),
      lost: $id("jungle-lost-after"), lostVal: $id("jungle-lost-after-val"),
      status: $id("jungle-status"), calloutsStatus: $id("jungle-callouts-status"),
      open: $id("jungle-open-minimap"), detect: $id("jungle-detect"), calStatus: $id("jungle-calibration-status"),
      proposal: $id("jungle-proposal"), proposalText: $id("jungle-proposal-text"),
      confirm: $id("jungle-confirm"), discard: $id("jungle-discard"),
    };
    if (Object.values(refs).some((node) => !node)) return null;
    let detecting = false, confirming = false, proposal = null, proposalContext = null, calMessage = null, previewing = false, disposed = false;

    function calibrationContext() {
      const snapshot = controller.get(), live = getCalibrationContext();
      const client = rectOf(live && live.clientRect);
      if (!snapshot?.config.enabled || !snapshot.sessionKey || !controller.isGameLive() || !getInGame() || !canOpenMinimap()
        || !live?.layoutKey || !client) return null;
      return { sessionKey: snapshot.sessionKey, layoutKey: live.layoutKey, clientRect: client,
        liveSessionKey: live.liveSessionKey ?? null, gameId: live.gameId ?? null };
    }
    const sameContext = (a, b) => !!a && !!b && JSON.stringify(a) === JSON.stringify(b);
    function invalidateProposal() {
      proposal = null; proposalContext = null;
      calMessage = tr("jungle.detect.stale");
    }

    function statusText() {
      const snapshot = controller.get();
      if (!snapshot && controller.getError()) return tr("jungle.status.unavailableBody", { error: controller.getError() });
      if (controller.getConfigError()) return tr("jungle.save.failed", { error: controller.getConfigError() });
      if (controller.isPending()) return tr("jungle.save.saving");
      if (!snapshot) return tr("jungle.status.loading");
      const base = tr(`jungle.status.${snapshot.status}`);
      return snapshot.reason ? `${base} — ${snapshot.reason}` : base;
    }
    function render() {
      const context = calibrationContext();
      if (proposal && !sameContext(proposalContext, context)) invalidateProposal();
      if (!isVisible()) return;
      const config = controller.effectiveConfig();
      const known = !!config, busy = controller.isPending();
      refs.enabled.checked = !!config && config.enabled;
      refs.heatmap.checked = !!config && config.heatmapEnabled;
      refs.callouts.checked = !!config && config.calloutsEnabled;
      for (const node of [refs.enabled, refs.heatmap, refs.callouts]) node.disabled = !known || busy;
      refs.lost.disabled = !known || busy || !config.calloutsEnabled || !speechAvailable();
      if (config && !previewing) {
        refs.lost.value = String(Math.min(LOST_AFTER.max, Math.max(LOST_AFTER.min, config.lostAfterSeconds)));
        setText(refs.lostVal, String(config.lostAfterSeconds));
      }
      setText(refs.status, statusText());
      setText(refs.calloutsStatus, config && config.calloutsEnabled && !speechAvailable() ? tr("jungle.speech.unavailableMain") : "");
      refs.open.disabled = !canOpenMinimap();
      const canDetect = known && !busy && !!context && !detecting && !confirming;
      refs.detect.disabled = !canDetect;
      refs.confirm.disabled = !proposal || busy || confirming || !sameContext(proposalContext, context);
      let message = calMessage;
      if (!message && !proposal) message = !known ? "" : !config.enabled ? tr("jungle.detect.needsEnabled") : !getInGame() ? tr("jungle.detect.needsGame") : "";
      setText(refs.calStatus, message || "");
      refs.proposal.hidden = !proposal;
      if (proposal) {
        setText(refs.proposalText, tr("jungle.detect.proposal", {
          layout: proposal.layoutKey, x: Math.round(proposal.rect.x), y: Math.round(proposal.rect.y),
          w: Math.round(proposal.rect.width), h: Math.round(proposal.rect.height), c: confidencePercent(proposal.confidence),
        }));
      }
    }
    const commit = (patch) => { controller.setConfig(patch).catch(() => {}); };
    refs.enabled.addEventListener("change", () => commit({ enabled: refs.enabled.checked }));
    refs.heatmap.addEventListener("change", () => commit({ heatmapEnabled: refs.heatmap.checked }));
    refs.callouts.addEventListener("change", () => commit({ calloutsEnabled: refs.callouts.checked }));
    refs.lost.addEventListener("input", () => { previewing = true; setText(refs.lostVal, refs.lost.value); });
    refs.lost.addEventListener("change", () => { previewing = false; commit({ lostAfterSeconds: Number(refs.lost.value) }); });
    refs.open.addEventListener("click", () => { if (openMinimap) openMinimap(); });
    refs.detect.addEventListener("click", async () => {
      const context = calibrationContext();
      if (detecting || confirming || controller.isPending() || !context) return;
      detecting = true; proposal = null; proposalContext = null; calMessage = tr("jungle.detect.running"); render();
      try {
        const result = validateProposal(await detect());
        if (disposed) return;
        if (!sameContext(context, calibrationContext())) { invalidateProposal(); return; }
        if (!result || result.layoutKey !== context.layoutKey || result.rect.x + result.rect.width > context.clientRect.width
          || result.rect.y + result.rect.height > context.clientRect.height) throw new Error(tr("jungle.detect.invalid"));
        proposal = result; proposalContext = context; calMessage = null;
      } catch (cause) {
        calMessage = tr("jungle.detect.failed", { error: messageOf(cause) });
      } finally {
        detecting = false; if (!disposed) render();
      }
    });
    refs.discard.addEventListener("click", () => { if (confirming) return; proposal = null; proposalContext = null; calMessage = null; render(); });
    refs.confirm.addEventListener("click", async () => {
      if (!proposal || confirming || controller.isPending()) return;
      if (!sameContext(proposalContext, calibrationContext())) { invalidateProposal(); render(); return; }
      const chosen = proposal;
      confirming = true;
      render();
      try {
        storage.write(mergeCalibration(storage.read(), chosen));
        await storage.flush();
        if (disposed) return;
        calMessage = tr("jungle.detect.saved", { layout: chosen.layoutKey });
        proposal = null; proposalContext = null;
      } catch (cause) {
        calMessage = tr("jungle.detect.confirmFailed", { error: messageOf(cause) });
      } finally {
        confirming = false; if (!disposed) render();
      }
    });
    const off = controller.onChange(render);
    render();
    return { render, dispose() { disposed = true; off(); } };
  }

  const api = Object.freeze({
    SCHEMA_VERSION, STATUSES, LIVE_STATUSES, CONFIG_STORAGE_KEY, CALIBRATION_STORAGE_KEY, DEFAULT_CONFIG, LOST_AFTER, PANEL, HEAT, STRIP, SPEECH,
    normalizeConfig, buildConfig, validateSnapshot, deriveJunglerStatus, describeJungler, describeTracker,
    spreadFactor, unseenFactor, heatColor, centerAlpha, blobSpecs, drawBlobs, cellsEqual, frameFactor,
    probabilityFresh, heatmapPlan, minimapCssRect, nextHeatDeadlineMs, sightingStrip,
    createController, createSpeech, speechText, createHeatmapRenderer,
    createPanelView, createHeatmapView, bindStatusCard, bindSettings,
    validateProposal, mergeCalibration, confidencePercent, clockText, format,
  });

  if (typeof window !== "undefined") {
    window.JungleTracker = api;
    // Resolve on every call: the native bridge may arrive after this script.
    // Do not install/overwrite Tauri globals; use the actual v2 transport.
    function invokeNative(command, args) {
      if (window.__TAURI__?.core?.invoke) return window.__TAURI__.core.invoke(command, args);
      if (window.__TAURI_INTERNALS__?.invoke) return window.__TAURI_INTERNALS__.invoke(command, args);
      throw new Error("Tauri command transport unavailable");
    }
    async function subscribeNative(callback) {
      if (window.__TAURI__?.event?.listen) return window.__TAURI__.event.listen("jungle-tracker", callback);
      const bridge = window.__TAURI_INTERNALS__;
      if (!bridge?.invoke || !bridge.transformCallback) throw new Error("Tauri event transport unavailable");
      const handler = bridge.transformCallback(callback);
      try {
        const eventId = await bridge.invoke("plugin:event|listen", { event: "jungle-tracker", target: { kind: "Any" }, handler });
        return () => {
          bridge.unregisterCallback?.(handler);
          bridge.invoke("plugin:event|unlisten", { event: "jungle-tracker", eventId }).catch(() => {});
        };
      } catch (cause) { bridge.unregisterCallback?.(handler); throw cause; }
    }
    const controller = createController({
      subscribe: subscribeNative,
      load: () => invokeNative("get_jungle_tracker_snapshot"),
      save: (config) => invokeNative("set_jungle_tracker_config", { config }),
    });
    window.jungleTracker = controller;
    if (typeof window.addEventListener === "function") controller.connect();
    if (typeof window.addEventListener === "function") window.addEventListener("pagehide", () => controller.dispose(), { once: true });
  }
})();
