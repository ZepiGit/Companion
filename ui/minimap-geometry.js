// Shared minimap geometry: pure rectangle and anchor math with no DOM, Tauri,
// storage, clock or network. Consumers (timers, jungle, heal relics) call only this
// module. Load order and the cutover of the legacy paths belong to the integration layer.
//
// Coordinate spaces (kept apart, never mixed):
//  - "physical": game client pixels, origin at the top-left corner of the game client.
//    The client origin on the desktop (hud.gameClientRectPx.x/y) is NEVER added here.
//    Desktop point = client origin + client-local point.
//  - "css": physical / dpi (dpi is the overlay CSS scale factor, NOT a 96 or 144 value).
//    Overlay CSS point = (desktop point - overlay inner position) / dpi. DPI is applied
//    exactly once, here, and never again in a consumer.
//  - Normalised anchors {x,y} in 0..1 refer to their rect and are not mirrored
//    (a flip moves the rect only, never the anchors).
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

  // A rect {x,y,width,height} with finite numbers and positive sides.
  const validRect = r => isObject(r) && finite(r.x) && finite(r.y)
    && finite(r.width) && finite(r.height) && r.width > 0 && r.height > 0;
  const rectCopy = r => ({ x: r.x, y: r.y, width: r.width, height: r.height });
  const allFinite = (...v) => v.every(finite);

  // JSON.parse can produce an own key "__proto__"; defineProperty sets it as an
  // ordinary data field instead of changing the prototype.
  function setOwn(target, key, value) {
    Object.defineProperty(target, key, { value, enumerable: true, writable: true, configurable: true });
  }

  // OP.GG 280-px text-label reference, not measured world or building centres.
  // Raw left/top positions (reference pixels in a 280x280 container) of the six
  // inhibitor timer labels on Summoner's Rift (Map11), width 24 (`.timer`, centred
  // horizontally; text centre = left + 12). `top` is the top edge of the text box,
  // not a baseline or a midpoint; a label height is not documented.
  // Source: OP.GG LoL.c4a25cd8.bundle.js:4921 (O1), spec spec-inhib.md §7.2
  // (:128-139). No Map12 fallback: the ARAM label classes sit elsewhere.
  const INHIBITOR_ANCHORS_280 = deepFreeze({
    "ORDER:top": { left: 21, top: 202, width: 24 },
    "ORDER:mid": { left: 56, top: 207, width: 24 },
    "ORDER:bot": { left: 61, top: 240, width: 24 },
    "CHAOS:top": { left: 196, top: 26, width: 24 },
    "CHAOS:mid": { left: 202, top: 61, width: 24 },
    "CHAOS:bot": { left: 236, top: 66, width: 24 },
  });

  // Companion's existing measurement, taken from b25-game.png and b25-reroll-proof.png
  // (minimap-timers.js:125-133). Applies only to this Map12 / default / HUD profile
  // (2560x1440, MinimapScale 1.47, GlobalScale 0.55, right side). No new image
  // verification and no world coordinates. The rect is client-local, physical and
  // deliberately not square (edges included). The anchors are point centres,
  // normalised to this rect. heal:1..4 are NOT mapped to blue/red/front/back
  // (still open in the existing data, ist-aram-heal.md:149).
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

  // OP.GG 280-px text-label reference, not measured world or building centres. This is
  // only the origin table for the ARAM heal relic timers (Map12). left/bottom of a
  // variable timer box. Height and the mapping to Companion heal IDs are not documented.
  // So there is NO top, width or centerX, no conversion to heal:1..4, and no automatic
  // use (do not use with projectAnchor280). Source: OP.GG
  // LoL.c4a25cd8.bundle.js:5636/5639 (formula :6029-6039), spec-aram-heal.md:114-136.
  const OPGG_ARAM_HEAL_ANCHORS_280 = deepFreeze({
    "blue:front": { left: 118, bottom: 97 },
    "blue:back": { left: 96, bottom: 72 },
    "red:front": { left: 152, bottom: 129 },
    "red:back": { left: 177, bottom: 151 },
  });

  // Minimap world area in world units. Map11 only: the Riot locators and the default
  // MapSkin from the public CommunityDragon 16.20 dataset (map11.bin.json,
  // MapLocatorArray {a250382e}); see minimap-timers.js:67-86.
  // No world area is documented for Map12 (only measured image anchors), so there is no entry.
  const WORLD_SIZE_BY_MAP = deepFreeze({ 11: { x: 14850, z: 14850 } });

  // OP.GG formula (LoL.c4a25cd8.bundle.js:5033-5060, spec-inhib.md:146-181), here as a
  // standalone reference rect:
  //   S = (M/6 + 1/2) * (7/18) * H;  right: x = W-S, left (flip): x = 0;  y = H-S
  // GlobalScale is deliberately absent (OP.GG does not pass it to the formula).
  // No rounding. The results are algebraic geometry, not a newly measured Riot minimap.
  // On Map11 the lookup grants them automatically once the HUD and client data are complete
  // (orchestrator decision 2026-10-16).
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

  // Projects a 280-px reference anchor into a single rect (physical or css; the unit
  // of the result follows the rect). X and Y scale separately because the existing
  // 381x383 profile is not square. `top` stays the top edge of the text box.
  function projectAnchor280(rect, anchor) {
    if (!validRect(rect) || !isObject(anchor)) return null;
    const { left, top, width } = anchor;
    if (!allFinite(left, top, width) || left < 0 || top < 0 || width <= 0 || left + width > 280 || top > 280) return null;
    const sx = rect.width / 280, sy = rect.height / 280;
    const out = { left: rect.x + left * sx, top: rect.y + top * sy, width: width * sx,
      centerX: rect.x + (left + width / 2) * sx };
    return allFinite(out.left, out.top, out.width, out.centerX) ? out : null;
  }

  // World point (world units) to a point in the rect. Map11 only. No flip (the flip is
  // already in the rect) and no clamping: points outside the world area give null.
  function projectWorld(rect, world, mapId) {
    if (typeof mapId !== "number" || !hasOwn(WORLD_SIZE_BY_MAP, mapId) || !validRect(rect) || !isObject(world)) return null;
    const size = WORLD_SIZE_BY_MAP[mapId];
    if (!finite(world.x) || !finite(world.z) || world.x < 0 || world.x > size.x || world.z < 0 || world.z > size.z) return null;
    const u = world.x / size.x, v = 1 - world.z / size.z;
    const out = { x: rect.x + u * rect.width, y: rect.y + v * rect.height };
    return allFinite(out.x, out.y) ? out : null;
  }

  // Calibration key, unchanged from minimap-timers.js:104-110. Client origin and DPI
  // are deliberately not part of the key (moving the window must not lose a profile).
  // GlobalScale stays in the key but never enters the geometry.
  function layoutKey(live) {
    if (!isObject(live)) return null;
    const h = live.hud, r = isObject(h) ? h.gameClientRectPx : null;
    if (live.mapId !== 11 && live.mapId !== 12) return null;
    if (!isObject(r) || !allFinite(r.x, r.y, r.width, r.height) || r.width < 640 || r.height < 480) return null;
    if (typeof h.flipMinimap !== "boolean" || !Number.isInteger(h.minimapScaleMilli) || !Number.isInteger(h.globalScaleMilli)
      || h.minimapScaleMilli <= 0 || h.globalScaleMilli <= 0 || typeof live.mapTerrain !== "string") return null;
    return [live.mapId, live.mapTerrain, r.width, r.height, h.minimapScaleMilli, h.globalScaleMilli, +h.flipMinimap].join(":");
  }

  // Checks the user calibration (minimap-timers.js:112-120). An invalid rect drops the
  // whole reference; invalid anchors drop individually.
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

  // Order: user profile > exactly measured Map12 profile > automatic formula, Map11
  // only > null. An existing but invalid user entry blocks every fallback. The formula
  // needs no profile key and no user confirmation. Complete HUD and client data unlock
  // it, and source:"formula" tells it apart from measured or stored geometry.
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
