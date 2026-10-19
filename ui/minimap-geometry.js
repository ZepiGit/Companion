// Gemeinsame Minimap-Geometrie: reine Rechteck-/Ankerberechnung ohne DOM, Tauri,
// Storage, Zeit oder Netzwerk. Konsumenten (Timer, Jungle, Heilrelikt) rufen nur
// dieses Modul auf; Ladereihenfolge und Cutover der Altpfade gehören zu T2.9.
//
// Koordinatenräume (bewusst getrennt, nie vermischen):
//  - "physical": Gameclient-Pixel, Ursprung = linke obere Ecke des Gameclients.
//    Der Clientursprung auf dem Desktop (hud.gameClientRectPx.x/y) wird hier NIE
//    addiert. Desktoppunkt = Clientursprung + clientlokaler Punkt.
//  - "css": physical / dpi (dpi = Overlay-CSS-Skalierungsfaktor, KEIN 96/144-Wert).
//    Overlay-CSS-Punkt = (Desktoppunkt - Overlay-Innenposition) / dpi. DPI wird
//    genau einmal angewendet, und zwar hier, nie zusätzlich im Konsumenten.
//  - Normierte Anker {x,y} in 0..1 beziehen sich auf das jeweilige Rect und sind
//    ungespiegelt (Flip verschiebt nur das Rect, nie die Anker).
(() => {
  "use strict";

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

  // Ein Rect {x,y,width,height} mit endlichen Zahlen und positiven Seiten.
  const validRect = r => isObject(r) && finite(r.x) && finite(r.y)
    && finite(r.width) && finite(r.height) && r.width > 0 && r.height > 0;
  const rectCopy = r => ({ x: r.x, y: r.y, width: r.width, height: r.height });
  const allFinite = (...v) => v.every(finite);

  // JSON.parse kann einen eigenen Schlüssel "__proto__" liefern; defineProperty
  // setzt ihn als normales Datenfeld statt den Prototyp zu verändern.
  function setOwn(target, key, value) {
    Object.defineProperty(target, key, { value, enumerable: true, writable: true, configurable: true });
  }

  // OP.GG-280er-Textlabelreferenz, keine vermessenen Welt-/Gebäudezentren.
  // Rohpositionen links/oben (Referenzpixel in einem 280x280-Container) der sechs
  // Inhibitor-Timerlabels der Summoner's Rift (Map11), Breite 24 (`.timer`,
  // horizontal zentriert; Textmitte = left + 12). `top` ist die obere Textboxkante,
  // keine Baseline und kein Mittelpunkt; eine Labelhöhe ist nicht belegt.
  // Quelle: OP.GG LoL.c4a25cd8.bundle.js:4921 (O1), Spec spec-inhib.md §7.2
  // (:128-139). Kein Map12-Fallback: die ARAM-Labelklassen haben andere Positionen.
  const INHIBITOR_ANCHORS_280 = deepFreeze({
    "ORDER:top": { left: 21, top: 202, width: 24 },
    "ORDER:mid": { left: 56, top: 207, width: 24 },
    "ORDER:bot": { left: 61, top: 240, width: 24 },
    "CHAOS:top": { left: 196, top: 26, width: 24 },
    "CHAOS:mid": { left: 202, top: 61, width: 24 },
    "CHAOS:bot": { left: 236, top: 66, width: 24 },
  });

  // Companion-Bestandsmessung aus b25-game.png und b25-reroll-proof.png,
  // ui/minimap-timers.js:125-133; ausschließlich dieses Map12/Default/HUD-Profil
  // (2560x1440, MinimapScale 1.47, GlobalScale 0.55, rechts). Keine neue
  // Bildverifikation und keine Weltkoordinaten. Das Rect ist clientlokal physisch
  // und bewusst nichtquadratisch (Ränder inklusive); die Anker sind Punktzentren,
  // normiert auf dieses Rect. heal:1..4 sind NICHT blue/red/front/back zugeordnet
  // (im Bestand offen, ist-aram-heal.md:149).
  const at = (a, b) => ({ x: (a - 44) / 381, y: (b - 42) / 383 });
  const MAP12_MEASURED_PROFILE = deepFreeze({
    key: "12:Default:2560:1440:1470:550:0",
    rect: { x: 2164, y: 1042, width: 381, height: 383 },
    anchors: {
      "inhib:T1:C": at(136, 326), "inhib:T2:C": at(330, 138),
      "heal:1": at(186, 304), "heal:2": at(219, 267.5),
      "heal:3": at(268, 219), "heal:4": at(306, 187),
    },
  });

  // OP.GG-280er-Textlabelreferenz, keine vermessenen Welt-/Gebäudezentren; reine
  // Herkunftstabelle der ARAM-Heilrelikt-Timer (Map12). left/bottom einer variablen
  // Timerbox; Höhe und Zuordnung zu Companion-heal-IDs nicht belegt. Deshalb
  // KEIN top/width/centerX, keine Umrechnung in heal:1..4 und keine automatische
  // Anwendung (nicht mit projectAnchor280 verwenden). Quelle: OP.GG
  // LoL.c4a25cd8.bundle.js:5636/5639 (Formel :6029-6039), spec-aram-heal.md:114-136.
  const OPGG_ARAM_HEAL_ANCHORS_280 = deepFreeze({
    "blue:front": { left: 118, bottom: 97 },
    "blue:back": { left: 96, bottom: 72 },
    "red:front": { left: 152, bottom: 129 },
    "red:back": { left: 177, bottom: 151 },
  });

  // Weltfläche der Minimap in Welteinheiten. Nur Map11: Riot-Locators und die
  // Default-MapSkin aus dem öffentlichen CommunityDragon-16.20-Datensatz
  // (map11.bin.json, MapLocatorArray {a250382e}), vgl. ui/minimap-timers.js:67-86.
  // Für Map12 ist keine Weltfläche belegt (nur vermessene Bildanker) -> kein Eintrag.
  const WORLD_SIZE_BY_MAP = deepFreeze({ 11: { x: 14850, z: 14850 } });

  // OP.GG-Formel (LoL.c4a25cd8.bundle.js:5033-5060, spec-inhib.md:146-181), hier als
  // eigenständige Referenzrechteck-Form:
  //   S = (M/6 + 1/2) * (7/18) * H;  rechts: x = W-S, links (Flip): x = 0;  y = H-S
  // GlobalScale kommt bewusst nicht vor (OP.GG übergibt es nicht an die Formel).
  // Keine Rundung; die Ergebnisse sind algebraische Geometrie, keine neu
  // vermessene Riot-Minimap. Auf Map11 gibt resolveGeometry sie bei vollständigen
  // HUD-/Clientdaten automatisch frei (Orchestratorentscheidung 2026-10-16).
  function minimapRect(options) {
    if (!isObject(options)) return null;
    const { clientRect, minimapScale, flip, dpi } = options;
    if (!isObject(clientRect) || !allFinite(clientRect.x, clientRect.y, clientRect.width, clientRect.height)
      || clientRect.width <= 0 || clientRect.height <= 0) return null;
    if (!finite(minimapScale) || minimapScale < 0 || typeof flip !== "boolean" || !finite(dpi) || dpi <= 0) return null;
    const W = clientRect.width, H = clientRect.height;
    const S = (minimapScale / 6 + 1 / 2) * (7 / 18) * H;
    if (!finite(S) || S <= 0 || S > W || S > H) return null;
    const physical = { x: flip ? 0 : W - S, y: H - S, width: S, height: S };
    const css = { x: physical.x / dpi, y: physical.y / dpi, width: S / dpi, height: S / dpi };
    if (!allFinite(physical.x, physical.y, css.x, css.y, css.width, css.height)) return null;
    return { physical, css };
  }

  // Projiziert einen 280er-Referenzanker in ein einzelnes Rect (physisch ODER css;
  // die Einheit der Rückgabe folgt dem Rect). X und Y skalieren getrennt, weil das
  // Bestandsprofil 381x383 nicht quadratisch ist. `top` bleibt die obere Textboxkante.
  function projectAnchor280(rect, anchor) {
    if (!validRect(rect) || !isObject(anchor)) return null;
    const { left, top, width } = anchor;
    if (!allFinite(left, top, width) || left < 0 || top < 0 || width <= 0 || left + width > 280 || top > 280) return null;
    const sx = rect.width / 280, sy = rect.height / 280;
    const out = { left: rect.x + left * sx, top: rect.y + top * sy, width: width * sx,
      centerX: rect.x + (left + width / 2) * sx };
    return allFinite(out.left, out.top, out.width, out.centerX) ? out : null;
  }

  // Weltpunkt (Welteinheiten) -> Punkt im Rect. Nur Map11; kein Flip (Flip steckt
  // schon im Rect) und kein Clamping: Punkte außerhalb der Weltfläche -> null.
  function projectWorld(rect, world, mapId) {
    if (typeof mapId !== "number" || !hasOwn(WORLD_SIZE_BY_MAP, mapId) || !validRect(rect) || !isObject(world)) return null;
    const size = WORLD_SIZE_BY_MAP[mapId];
    if (!finite(world.x) || !finite(world.z) || world.x < 0 || world.x > size.x || world.z < 0 || world.z > size.z) return null;
    const u = world.x / size.x, v = 1 - world.z / size.z;
    const out = { x: rect.x + u * rect.width, y: rect.y + v * rect.height };
    return allFinite(out.x, out.y) ? out : null;
  }

  // Kalibrier-Key, unverändert zu ui/minimap-timers.js:104-110. Clientursprung und
  // DPI sind absichtlich kein Keyteil (Fensterbewegung darf kein Profil verlieren);
  // GlobalScale bleibt im Key, geht aber nie in die Geometrie ein.
  function layoutKey(live) {
    if (!isObject(live)) return null;
    const h = live.hud, r = isObject(h) ? h.gameClientRectPx : null;
    if (live.mapId !== 11 && live.mapId !== 12) return null;
    if (!isObject(r) || !allFinite(r.x, r.y, r.width, r.height) || r.width < 640 || r.height < 480) return null;
    if (typeof h.flipMinimap !== "boolean" || !Number.isInteger(h.minimapScaleMilli) || !Number.isInteger(h.globalScaleMilli)
      || h.minimapScaleMilli <= 0 || h.globalScaleMilli <= 0 || typeof live.mapTerrain !== "string") return null;
    return [live.mapId, live.mapTerrain, r.width, r.height, h.minimapScaleMilli, h.globalScaleMilli, +h.flipMinimap].join(":");
  }

  // Nutzerkalibrierung prüfen (ui/minimap-timers.js:112-120). Ungültiges Rect
  // verwirft die ganze Referenz, ungültige Anker fallen einzeln heraus.
  function validReference(value, live) {
    if (!isObject(value) || !isObject(live)) return null;
    const r = value.rect, client = isObject(live.hud) ? live.hud.gameClientRectPx : null;
    if (!isObject(r) || !isObject(client) || !allFinite(r.x, r.y, r.width, r.height, client.width, client.height)
      || r.x < 0 || r.y < 0 || r.width < 64 || r.height < 64 || r.width > 1200 || r.height > 1200
      || r.x + r.width > client.width || r.y + r.height > client.height) return null;
    const anchors = {};
    if (isObject(value.anchors)) {
      for (const id of Object.keys(value.anchors)) {
        const p = value.anchors[id];
        if (isObject(p) && allFinite(p.x, p.y) && p.x >= 0 && p.x <= 1 && p.y >= 0 && p.y <= 1) setOwn(anchors, id, { x: p.x, y: p.y });
      }
    }
    return { rect: rectCopy(r), anchors };
  }

  function geometryFrom(key, source, physical, anchors, dpi) {
    const css = { x: physical.x / dpi, y: physical.y / dpi, width: physical.width / dpi, height: physical.height / dpi };
    if (!allFinite(css.x, css.y, css.width, css.height)) return null;
    return { key, source, physical, css, anchors };
  }

  // Reihenfolge: Nutzerprofil > exakt vermessenes Map12-Profil > automatische
  // Formel nur auf Map11 > null. Ein vorhandener, aber ungültiger Nutzereintrag
  // blockiert jeden Fallback. Die Formel braucht keinen Profil-Key und keine
  // Nutzerbestätigung; sie wird nur durch vollständige HUD-/Clientdaten freigegeben
  // und über source:"formula" von gemessener/gespeicherter Geometrie unterscheidbar.
  function resolveGeometry(live, calibrations = {}, options = {}) {
    const dpi = isObject(options) ? options.dpi : undefined;
    if (!finite(dpi) || dpi <= 0 || !isObject(live) || (live.mapId !== 11 && live.mapId !== 12)) return null;
    const key = layoutKey(live);
    if (key !== null) {
      if (isObject(calibrations) && hasOwn(calibrations, key)) {
        const ref = validReference(calibrations[key], live);
        return ref ? geometryFrom(key, "user", ref.rect, ref.anchors, dpi) : null;
      }
      if (key === MAP12_MEASURED_PROFILE.key) {
        const anchors = {};
        for (const id of Object.keys(MAP12_MEASURED_PROFILE.anchors)) {
          const p = MAP12_MEASURED_PROFILE.anchors[id];
          setOwn(anchors, id, { x: p.x, y: p.y });
        }
        return geometryFrom(key, "measured", rectCopy(MAP12_MEASURED_PROFILE.rect), anchors, dpi);
      }
    }
    if (live.mapId !== 11) return null;
    const hud = live.hud, client = isObject(hud) ? hud.gameClientRectPx : null;
    if (!isObject(client) || !allFinite(client.x, client.y, client.width, client.height) || client.width <= 0 || client.height <= 0
      || !finite(hud.minimapScaleMilli) || hud.minimapScaleMilli < 0 || typeof hud.flipMinimap !== "boolean") return null;
    const rect = minimapRect({ clientRect: client, minimapScale: hud.minimapScaleMilli / 1000, flip: hud.flipMinimap, dpi });
    return rect ? { key, source: "formula", physical: rect.physical, css: rect.css, anchors: {} } : null;
  }

  window.MinimapGeometry = Object.freeze({
    minimapRect, projectAnchor280, projectWorld, layoutKey, validReference, resolveGeometry,
    INHIBITOR_ANCHORS_280, MAP12_MEASURED_PROFILE, OPGG_ARAM_HEAL_ANCHORS_280, WORLD_SIZE_BY_MAP,
  });
})();
