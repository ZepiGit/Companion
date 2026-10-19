// Eine Timerquelle für Zeitachse und Minimap. Manuelle Starts gehören nur
// dieser Sitzung und nur Jungle-Camps; CS und Nebel des Krieges liefern keine
// Startzeit. Inhibitoren (inhibitor-timers.js) und Heilrelikte
// (aram-heal-timers.js) zeichnet overlay.js in eigenen Fensterlayern; hier
// bleiben nur Dragon/Baron/Tod sowie die Punktkalibrierung ihrer Ziele.
// Geometrie und Kalibrierschlüssel kommen ausschließlich aus minimap-geometry.js.
(() => {
  const TTL = 1200;
  const finite = x => typeof x === "number" && Number.isFinite(x);
  const point = p => p && finite(p.x) && finite(p.y) && p.x >= 0 && p.x <= 1 && p.y >= 0 && p.y <= 1;
  const clockText = seconds => {
    const s = Math.max(0, Math.ceil(seconds));
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  };

  function timerRowsData(p, strictMinimap = false) {
    const now = p?.gameTime;
    if (!finite(now) || now < 0) return [];
    const sr = p.mapId === 11 && p.gameMode === "CLASSIC" && [400, 420, 430, 440, 490, 700].includes(p.queueId);
    const bridge = p.mapId === 12 && ["ARAM", "KIWI"].includes(p.gameMode) && [450, 720, 2400, 3270].includes(p.queueId);
    if (strictMinimap && (p.mapTerrain !== "Default" || (!sr && !bridge))) return [];
    const latest = new Map(), rows = [];
    for (const e of p.events || []) {
      if (!e || !finite(e.time) || e.time < 0 || e.time > now) continue;
      if (!["DragonKill", "BaronKill"].includes(e.name)) continue;
      if (!latest.has(e.name) || e.time > latest.get(e.name).time) latest.set(e.name, e);
    }
    function add(e, duration, ico, lbl, key, anchorKey, kind) {
      const rem = e.time + duration - now;
      if (rem > 0) rows.push({ key, anchorKey, source: "live", cls: rem <= 30 ? "soon" : "", ico, lbl,
        val: clockText(rem), rem, kind: "obj", markerKind: kind, expiresAtGameTime: e.time + duration });
    }
    const dragon = latest.get("DragonKill");
    if (dragon) {
      const elder = dragon.dragon === "Elder";
      let duration = elder ? 360 : 300;
      if (strictMinimap && !elder) {
        const unique = new Map(); let coherent = true;
        for (const event of (p.events || []).filter(e => e.name === "DragonKill")) {
          const key = event.id ?? `${event.time}:${event.dragon}:${event.killerTeam}`, old = unique.get(key);
          if (old && (old.time !== event.time || old.dragon !== event.dragon || old.killerTeam !== event.killerTeam)) coherent = false;
          unique.set(key, event);
        }
        const drakes = [...unique.values()];
        const complete = coherent && p.timerHistoryComplete === true && drakes.every(e => finite(e.time) && e.time >= 0 && e.time <= now
          && ["ORDER", "CHAOS"].includes(e.killerTeam)
          && ["Fire", "Water", "Air", "Earth", "Hextech", "Chemtech"].includes(e.dragon));
        if (!complete) duration = null;
        else if (["ORDER", "CHAOS"].some(team => drakes.filter(e => e.killerTeam === team).length >= 4)) duration = 360;
      }
      if (duration !== null) add(dragon, duration, "🐉", elder || duration === 360 ? "Elder" : "Drache", "obj:Dragon", "dragon-pit", "dragon");
    }
    const baron = latest.get("BaronKill");
    if (baron) add(baron, 360, "👑", "Baron", "obj:Baron", "baron-pit", "baron");
    const dead = (p.players || []).filter(x => finite(x.respawn) && x.respawn > 0).sort((a, b) => b.respawn - a.respawn);
    if (dead.length && rows.length) rows.push({ key: "sep", sep: true });
    for (const x of dead) rows.push({ key: `dead:${x.team}:${x.champion}`, cls: p.team ? (x.team === p.team ? "ally" : "enemy") : "",
      ico: "💀", lbl: x.champion || "?", val: clockText(x.respawn), rem: x.respawn, kind: "death" });
    return rows;
  }

  // Original-Riot-Locators, öffentlich über CommunityDragon 16.20:
  // /game/data/maps/shipping/map11/map11.bin.json, MapLocatorArray {a250382e}.
  // Die Default-MapSkin nennt eine Minimapfläche von 14850 x 14850 Welteinheiten.
  const srLocators = [
    ["OrderBlueBuff1", "blueBuff", "blue", 3821.488525, 7901.054199],
    ["OrderWolves1", "wolves", "blue", 3780.627930, 6443.983887],
    ["OrderVultures1", "raptors", "blue", 6706.678223, 5521.043945],
    ["OrderRedBuff1", "redBuff", "blue", 7765.244141, 4020.187012],
    ["OrderGolems1", "krugs", "blue", 8482.470703, 2705.947998],
    ["OrderOwlBear", "gromp", "blue", 2110.627930, 8450.984375],
    ["ChaosBlueBuff1", "blueBuff", "red", 11031.728516, 6990.844238],
    ["ChaosWolves1", "wolves", "red", 11008.152344, 8387.408203],
    ["ChaosVultures1", "raptors", "red", 7986.997070, 9471.388672],
    ["ChaosRedBuff1", "redBuff", "red", 7101.869141, 10900.546875],
    ["ChaosGolems1", "krugs", "red", 6317.092285, 12146.458008],
    ["ChaosOwlBear", "gromp", "red", 12703.628906, 6443.983887],
    ["DragonEelCamp", "riverCamp", null, 10500, 5170],
    ["BaronEelCamp", "riverCamp", null, 4400, 9600],
  ];
  const worldPoint = (x, z) => ({ x: x / 14850, y: 1 - z / 14850 });
  // mapNumber ist rohe fachliche Zulassung, der Geometriekey bleibt unverändert:
  // neue Inhibitor-/Reliktziele nur bei numerischem mapNumber === mapId.
  const mapNumberMatches = (p, map) => typeof p?.mapNumber === "number" && p.mapNumber === map && p.mapId === p.mapNumber;
  function targets(p) {
    if (p?.mapId === 11 && ["CLASSIC", "SWIFTPLAY"].includes(p.gameMode)) return [
      { id: "dragon-pit", kind: "dragon", labelKey: "minimap.dragon", point: worldPoint(9866.148438, 4414.014160) },
      { id: "baron-pit", kind: "baron", labelKey: "minimap.baron", point: worldPoint(5007.124023, 10471.446289) },
      ...(mapNumberMatches(p, 11) ? ["1", "2"].flatMap(team => ["L", "C", "R"].map(lane => ({ id: `inhib:T${team}:${lane}`, kind: "inhibitor",
        labelKey: "minimap.inhibitor", side: team === "1" ? "blue" : "red", lane, point: null }))) : []),
      ...srLocators.map(([name, label, side, x, z]) => ({ id: `jungle:${name}`, kind: "jungle", manual: true,
        labelKey: `minimap.${label}`, side, point: worldPoint(x, z) })),
    ];
    // Map12-Ziele dienen nur der Punktkalibrierung; kein Ziel ist manuell
    // startbar (Heilrelikte kommen ausschließlich aus beobachteter Aufnahme).
    if (p?.mapId === 12 && ["ARAM", "KIWI"].includes(p.gameMode) && mapNumberMatches(p, 12)) return [
      ...["1", "2"].map(team => ({ id: `inhib:T${team}:C`, kind: "inhibitor", labelKey: "minimap.inhibitor",
        side: team === "1" ? "blue" : "red", lane: "C", point: null })),
      ...[1, 2, 3, 4].map(i => ({ id: `heal:${i}`, kind: "heal", labelKey: "minimap.heal", index: i, point: null })),
    ];
    return [];
  }

  // Bestehende Objective-/Manualpfade brauchen eine bestätigte Referenz
  // (Nutzerkalibrierung oder vermessenes Profil). Die Map11-Formel aus
  // minimap-geometry.js schaltet hier bewusst nichts frei.
  function legacyReference(live, calibrations) {
    const geometry = window.MinimapGeometry.resolveGeometry(live, calibrations, { dpi: 1 });
    return geometry && (geometry.source === "user" || geometry.source === "measured")
      ? { rect: geometry.physical, anchors: geometry.anchors } : null;
  }

  function create({ now = () => performance.now(), wallNow = () => Date.now() } = {}) {
    let live = null, observed = -Infinity, session = null;
    const manual = new Map();
    const fresh = () => live && now() - observed < TTL && finite(live.observedAtUnixMs)
      && wallNow() >= live.observedAtUnixMs && wallNow() - live.observedAtUnixMs < TTL;
    function observe(p) {
      const valid = p?.inGame === true && Number.isSafeInteger(p.gameId) && p.gameId > 0
        && typeof p.sessionKey === "string" && p.sessionKey.length > 0 && finite(p.gameTime) && p.gameTime >= 0;
      const next = valid ? `${p.gameId}:${p.sessionKey}` : null;
      if (!next || next !== session || (live && p.gameTime < live.gameTime)) manual.clear();
      session = next; live = valid ? p : null; observed = now();
    }
    function start(id, duration, calibrations) {
      const ref = legacyReference(live, calibrations), target = targets(live).find(x => x.id === id && x.manual);
      if (!fresh() || !ref || !target || !point(ref.anchors[id] || target.point)
        || !Number.isInteger(duration) || duration < 1 || duration > 3600) return false;
      manual.set(id, { id, kind: target.kind, expiresAtGameTime: live.gameTime + duration });
      return true;
    }
    function frame({ enabled, holdVisible = true, visible = true, calibrations = {} } = {}) {
      const empty = { sessionId: live ? String(live.gameId) : "", gameId: live?.gameId || null,
        observedAtUnixMs: live?.observedAtUnixMs || 0, markers: [] };
      if (!enabled || !holdVisible || !visible || !fresh()) return empty;
      const ref = legacyReference(live, calibrations), client = live.hud?.gameClientRectPx;
      if (!ref || !client) return empty;
      const available = targets(live);
      // Swiftplay hat andere Objektivregeln. Bis ein eigener Quellenvertrag
      // vorliegt, bleibt die Automatik dort aus; manuelle Starts bleiben klar.
      const automatic = timerRowsData(live, true).filter(x => x.kind === "obj");
      const entries = automatic.map(row => ({ id: row.anchorKey, kind: row.markerKind, source: "live", rem: row.rem,
        expiresAtGameTime: row.expiresAtGameTime }));
      for (const [id, item] of manual) {
        const rem = item.expiresAtGameTime - live.gameTime;
        if (rem <= 0) { manual.delete(id); continue; }
        entries.push({ ...item, source: "manual", rem });
      }
      for (const item of entries) {
        const target = available.find(x => x.id === item.id), anchor = ref.anchors[item.id] || target?.point;
        if (!target || !point(anchor)) continue;
        const xPx = client.x + ref.rect.x + anchor.x * ref.rect.width;
        const yPx = client.y + ref.rect.y + anchor.y * ref.rect.height;
        empty.markers.push({ id: item.id, xPx, yPx, kind: item.kind, source: item.source,
          text: `${item.source === "manual" ? "M " : ""}${clockText(item.rem)}`,
          remainingSeconds: Math.ceil(item.rem), expiresAtGameTime: item.expiresAtGameTime });
      }
      empty.markers = empty.markers.slice(0, 32);
      return empty;
    }
    return { observe, start, frame, clearManual: () => manual.clear() };
  }
  // isEnabled gated Zahlen/Marker und die Nativeweitergabe; isCalibrationEnabled
  // nur Werkzeug/Rahmen/Ankerknöpfe. So bleibt bewusste Kalibrierung im
  // Move-Modus ohne Timer-/Capture-Opt-in möglich, ohne Zahlen zu aktivieren.
  function createView({ controller, layer, tool, getLive, getOrigin, isMoving, isEnabled, isCalibrationEnabled = isEnabled, holdVisible, finish, onFrame }) {
    const { layoutKey, validReference } = window.MinimapGeometry;
    const STORAGE_KEY = "minimapCalibration_v1", DURATION_KEY = "minimapDuration_v1";
    const read = () => LolData.readJSON(STORAGE_KEY, {});
    let draft = null, draftKey = null, locating = false;
    const text = key => I18N.t(key);
    const named = (tag, key, cls = "") => {
      const node = el(tag, cls, text(key)); node.dataset.i18n = key; return node;
    };
    const heading = named("h3", "minimap.title");
    const help = named("p", "minimap.help");
    const status = el("p", "minimap-status"); status.setAttribute("role", "status");
    // data-i18n lässt I18N.apply() den aktuellen Status bei Sprachwechsel nachziehen.
    const setStatus = key => { status.dataset.i18n = key; status.textContent = text(key); };
    const select = el("select"); select.id = "minimap-target";
    const choiceLabel = named("label", "minimap.target"); choiceLabel.htmlFor = select.id;
    const duration = el("input"); duration.id = "minimap-duration"; duration.type = "number";
    duration.min = "1"; duration.max = "3600"; duration.step = "1";
    duration.value = AppStorage.getItem(DURATION_KEY) || "";
    const durationLabel = named("label", "minimap.duration"); durationLabel.htmlFor = duration.id;
    const fields = el("div", "minimap-fields"), inputs = {};
    for (const [key, label] of [["x", "minimap.x"], ["y", "minimap.y"], ["width", "minimap.width"], ["height", "minimap.height"]]) {
      const wrap = el("div"), input = el("input"); input.id = `minimap-${key}`; input.type = "number"; input.step = "1";
      const caption = named("label", label); caption.htmlFor = input.id; wrap.append(caption, input); fields.append(wrap);
      inputs[key] = input;
      input.addEventListener("input", () => { if (draft) draft.rect[key] = Number(input.value); paintFrame(); });
    }
    const actions = el("div", "minimap-actions");
    function button(id, key, action) {
      const b = named("button", key); b.id = id; b.type = "button"; b.addEventListener("click", action); actions.append(b); return b;
    }
    const save = button("minimap-save", "minimap.save", () => saveDraft());
    const anchor = button("minimap-anchor", "minimap.anchor", () => { locating = true; setStatus("minimap.pickAnchor"); });
    const start = button("minimap-start", "minimap.start", () => startTarget(select.value));
    button("minimap-clear", "minimap.clear", () => { controller.clearManual(); render(); });
    button("minimap-finish", "minimap.finish", () => finish());
    tool.append(heading, help, status, fields, choiceLabel, select, durationLabel, duration, actions);
    const frameBox = el("div", "minimap-calibration"); frameBox.id = "minimap-calibration";
    frameBox.setAttribute("role", "group"); frameBox.setAttribute("aria-label", text("minimap.frame"));
    const resize = named("button", "minimap.resize", "minimap-resize"); resize.type = "button";
    frameBox.append(resize); document.body.append(frameBox);
    const targetLayer = el("div", "minimap-target-layer"); document.body.append(targetLayer);
    function label(target) {
      const side = target.side ? `${text(`minimap.${target.side}`)} ` : "";
      return `${side}${text(target.labelKey)}${target.index ? ` ${target.index}` : ""}${target.lane ? ` ${target.lane}` : ""}`;
    }
    function currentPoint(target) { return draft?.anchors?.[target.id] || target.point; }
    function clientToCss(x, y) {
      const o = getOrigin();
      return o && finite(o.scale) && o.scale > 0 ? { x: (x - o.x) / o.scale, y: (y - o.y) / o.scale, scale: o.scale } : null;
    }
    function updateFields() { for (const [key, input] of Object.entries(inputs)) input.value = draft ? String(Math.round(draft.rect[key])) : ""; }
    function saveDraft() {
      const p = getLive(), value = validReference(draft, p);
      if (!draftKey || !value) { setStatus("minimap.invalid"); return false; }
      const values = read(); values[draftKey] = value;
      while (Object.keys(values).length > 20) delete values[Object.keys(values)[0]];
      AppStorage.setItem(STORAGE_KEY, JSON.stringify(values)); setStatus("minimap.saved"); render(); return true;
    }
    function startTarget(id) {
      const seconds = Number(duration.value);
      if (!duration.value || !controller.start(id, seconds, read())) { setStatus("minimap.startMissing"); return; }
      AppStorage.setItem(DURATION_KEY, String(seconds)); setStatus("minimap.manual"); render();
    }
    select.addEventListener("change", () => { locating = false; paintFrame(); });
    function paintFrame() {
      const p = getLive(), client = p?.hud?.gameClientRectPx, valid = validReference(draft, p);
      const css = valid && client ? clientToCss(client.x + valid.rect.x, client.y + valid.rect.y) : null;
      const show = isMoving() && isCalibrationEnabled() && css;
      // Start und Dauer existieren nur für manuell startbare Ziele (Jungle-Camps).
      const manual = targets(p).some(x => x.id === select.value && x.manual);
      start.disabled = start.hidden = !manual;
      duration.disabled = duration.hidden = durationLabel.hidden = !manual;
      frameBox.hidden = !show; targetLayer.hidden = !show;
      targetLayer.replaceChildren();
      if (!show) return;
      frameBox.style.left = `${css.x}px`; frameBox.style.top = `${css.y}px`;
      frameBox.style.width = `${valid.rect.width / css.scale}px`; frameBox.style.height = `${valid.rect.height / css.scale}px`;
      for (const target of targets(p)) {
        const position = currentPoint(target);
        if (!point(position)) continue;
        const b = el("button", "minimap-target", label(target)); b.type = "button"; b.dataset.target = target.id;
        b.style.left = `${css.x + position.x * valid.rect.width / css.scale}px`;
        b.style.top = `${css.y + position.y * valid.rect.height / css.scale}px`;
        b.addEventListener("click", () => { select.value = target.id; if (target.manual) startTarget(target.id); else paintFrame(); });
        targetLayer.append(b);
      }
    }
    let drag = null;
    frameBox.addEventListener("pointerdown", event => {
      if (!draft || event.button !== 0) return;
      if (locating) {
        const r = frameBox.getBoundingClientRect(), target = targets(getLive()).find(x => x.id === select.value);
        const location = { x: (event.clientX - r.left) / r.width, y: (event.clientY - r.top) / r.height };
        if (target && point(location)) { draft.anchors[target.id] = location; locating = false; saveDraft(); }
        event.preventDefault(); return;
      }
      drag = { x: event.clientX, y: event.clientY, rect: { ...draft.rect }, resize: event.target === resize };
      frameBox.setPointerCapture(event.pointerId); event.preventDefault();
    });
    frameBox.addEventListener("pointermove", event => {
      if (!drag) return;
      const scale = getOrigin()?.scale || 1, dx = (event.clientX - drag.x) * scale, dy = (event.clientY - drag.y) * scale;
      const client = getLive()?.hud?.gameClientRectPx; if (!client) return;
      if (drag.resize) {
        draft.rect.width = Math.max(64, Math.min(1200, client.width - draft.rect.x, drag.rect.width + dx));
        draft.rect.height = Math.max(64, Math.min(1200, client.height - draft.rect.y, drag.rect.height + dy));
      } else {
        draft.rect.x = Math.max(0, Math.min(client.width - draft.rect.width, drag.rect.x + dx));
        draft.rect.y = Math.max(0, Math.min(client.height - draft.rect.height, drag.rect.y + dy));
      }
      updateFields(); paintFrame();
    });
    const endDrag = event => { drag = null; if (frameBox.hasPointerCapture(event.pointerId)) frameBox.releasePointerCapture(event.pointerId); };
    frameBox.addEventListener("pointerup", endDrag); frameBox.addEventListener("pointercancel", endDrag);
    function render() {
      const p = getLive(), key = layoutKey(p), options = targets(p);
      tool.hidden = !isMoving() || !isCalibrationEnabled() || document.hidden;
      if (key !== draftKey) {
        draftKey = key; locating = false;
        const ref = legacyReference(p, read());
        const client = p?.hud?.gameClientRectPx;
        // Dieser ungespeicherte Rahmen ist nur ein verschiebbares Werkzeug.
        // Ohne Bestätigung wird daraus niemals eine Minimaplage abgeleitet.
        draft = ref ? { rect: { ...ref.rect }, anchors: { ...ref.anchors } } : client && key
          ? { rect: { x: Math.max(0, client.width - 400), y: Math.max(0, client.height - 400), width: 380, height: 380 }, anchors: {} } : null;
        select.replaceChildren();
        for (const target of options) { const option = el("option", "", label(target)); option.value = target.id; select.append(option); }
        if (options.some(x => x.manual)) select.value = options.find(x => x.manual).id;
        updateFields(); setStatus(ref ? "minimap.ready" : key ? "minimap.needCalibration" : "minimap.needGame");
      }
      // Sprachwechsel: vorhandene Optionstexte nachziehen, ohne Eingabeknoten,
      // Auswahl, Draft oder Fokus zu ersetzen.
      for (const option of select.options) {
        const target = options.find(x => x.id === option.value);
        if (target && option.textContent !== label(target)) option.textContent = label(target);
      }
      frameBox.setAttribute("aria-label", text("minimap.frame"));
      save.disabled = !key; anchor.disabled = !key;
      for (const input of Object.values(inputs)) input.disabled = !key;
      paintFrame();
      const enabled = isEnabled();
      const frame = controller.frame({ enabled, holdVisible: enabled && (isMoving() || holdVisible()), visible: !document.hidden, calibrations: read() });
      const oldMarkers = new Map([...layer.children].map(node => [node.dataset.markerId, node]));
      for (const marker of frame.markers) {
        const pos = clientToCss(marker.xPx, marker.yPx); if (!pos) continue;
        const badge = oldMarkers.get(marker.id) || el("span", "minimap-timer");
        oldMarkers.delete(marker.id); badge.dataset.markerId = marker.id; badge.textContent = marker.text;
        badge.dataset.source = marker.source; badge.dataset.kind = marker.kind;
        badge.title = `${marker.source === "manual" ? text("minimap.manual") : text("minimap.observed")} · ${label(options.find(x => x.id === marker.id))}`;
        badge.style.left = `${pos.x}px`; badge.style.top = `${pos.y}px`;
        if (!badge.parentNode) layer.append(badge);
      }
      for (const node of oldMarkers.values()) node.remove();
      layer.hidden = !layer.childElementCount;
      onFrame?.(frame);
    }
    return { render };
  }
  window.MinimapTimers = { create, createView, timerRowsData, targets, clockText, ttlMs: TTL };
})();
