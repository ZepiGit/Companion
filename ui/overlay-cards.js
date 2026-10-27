// Structure only until the settings owner calls mount(), then bind().
// JungleTracker and loading-view keep exclusive ownership of their calibration controls.
(function () {
  "use strict";

  const PREFIX = "settings.overlay.cards.";
  const definitions = [], records = new Map(), metadata = new Map();
  const namedKeys = ["Tab", "Shift", "Ctrl", "Alt", "Space", "CapsLock"];
  const namedKeyNames = ["tab", "shift", "ctrl", "alt", "space", "capslock"];
  const holdKeys = [...namedKeys, "X", "C", "V", "Y"];
  const buildKeys = ["", ...namedKeys,
    ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`),
    ...Array.from({ length: 26 }, (_, i) => String.fromCharCode(65 + i))];
  let host = null, grid = null, globals = null, binding = null;
  let fullscreenInfo = null;
  const fullscreenActions = [
    ["fullscreen-check", "check-game-config", "checkConfig", "secondary"],
    ["fullscreen-apply-borderless", "apply-borderless", "applyBorderless", "primary"],
    ["fullscreen-restore", "restore-config", "restoreConfig", "secondary"],
  ];
  let loadscreenEnabled = null, loadscreenHydration = 0, loadscreenRequest = null;
  const liveSettings = { enabled: null, exclusive: null, busy: false, hydrated: false, request: null };
  let monitoringSignature = null, augmentSynchronized = false, augmentSync = null;
  let previewOn = false, moveOn = false, masterBusy = false, actionBusy = false;
  let actionError = false, globalError = false, actionSequence = 0, masterRevision = -1;
  const structuralDisposers = [];
  // The heal relic opt-in belongs to the backend (relicTracker_v1, backend-owned).
  // Only a valid snapshot counts as confirmed; until then the switch stays unknown.
  const RELIC_STATUSES = ["off", "waiting", "needs_calibration", "tracking", "unavailable"];
  const RELIC_REASONS = { unsupported_context: "context", calibration_read_failed: "calibrationRead", missing_geometry: "geometry",
    not_foreground: "foreground", capture_error: "capture", stale_live: "stale", stale_frame: "stale", clock_stalled: "clock",
    invalid_live_clock: "clock", unsupported_platform: "platform", master_disabled: "master", live_unavailable: "live" };
  const relic = { snapshot: null, highwater: -1 };

  const t = key => typeof I18N !== "undefined" ? I18N.t(key) : key;
  const node = (tag, cls, id) => {
    const result = el(tag, cls);
    if (id) result.id = id;
    return result;
  };
  function text(tag, key, cls, id) {
    const result = node(tag, cls, id);
    translate(result, key);
    return result;
  }
  function translate(target, key) {
    target.dataset.i18n = key;
    target.textContent = t(key);
  }
  function button(id, key, cls) {
    const result = text("button", key, cls, id);
    result.type = "button";
    return result;
  }
  function checkbox(id, describedBy) {
    const result = node("input", "", id);
    result.type = "checkbox";
    result.setAttribute("role", "switch");
    if (describedBy) result.setAttribute("aria-describedby", describedBy);
    return result;
  }
  function labeledSwitch(parent, id, key, describedBy, disabled = false) {
    const input = checkbox(id, describedBy);
    input.disabled = disabled;
    const label = node("label", "switch-row");
    label.htmlFor = id;
    label.append(input, text("span", key));
    parent.appendChild(label);
    return input;
  }
  function status(id, cls = "settings-hint") {
    const result = node("p", cls, id);
    result.setAttribute("role", "status");
    result.setAttribute("aria-live", "polite");
    return result;
  }
  function options(select, values, mode = false) {
    for (const value of values) {
      const option = node("option");
      option.value = value;
      const index = namedKeys.indexOf(value);
      const key = mode ? `overlay.hold.${value}` : value === "" ? "settings.hotkeys.unassigned"
        : index >= 0 ? `key.${namedKeyNames[index]}` : null;
      if (key) translate(option, key);
      else option.textContent = value;
      select.appendChild(option);
    }
  }
  function on(target, event, listener, disposers) {
    target.addEventListener(event, listener);
    disposers.push(() => target.removeEventListener(event, listener));
  }
  function safeRead(def) {
    try {
      const value = def.readEnabled();
      return typeof value === "boolean" ? value : null;
    } catch { return null; }
  }
  function report(error) {
    binding?.ctx.log(`${t(PREFIX + "failed")} ${String(error)}`);
  }
  function storageSubscription(key, callback) {
    const changed = event => { if (event.key === key) callback(); };
    AppStorage.addEventListener("change", changed);
    return () => AppStorage.removeEventListener("change", changed);
  }
  function validRelicSnapshot(s) {
    const nullableNumber = v => v === null || (typeof v === "number" && Number.isFinite(v));
    return !!s && typeof s === "object" && s.schemaVersion === 1 && Number.isSafeInteger(s.revision) && s.revision >= 0
      && RELIC_STATUSES.includes(s.status) && (s.sessionKey === null || typeof s.sessionKey === "string")
      && (s.reason === null || typeof s.reason === "string") && nullableNumber(s.observedAtUnixMs)
      && Array.isArray(s.relics) && s.relics.length === 4
      && s.relics.every((row, i) => row && row.id === `heal:${i + 1}` && ["present", "absent", "unknown"].includes(row.state)
        && nullableNumber(row.pickupGameTime) && nullableNumber(row.nextSpawnGameTime)
        && (row.assumption === null || row.assumption === "wiki-beam-2.5s"));
  }
  // One accept function for the event, the getter and the setter reply. Only a higher
  // revision replaces the state; an older reply rolls nothing back.
  function acceptRelic(s) {
    if (!validRelicSnapshot(s) || s.revision <= relic.highwater) return false;
    relic.highwater = s.revision; relic.snapshot = s;
    paintRelicStatus();
    return true;
  }
  function relicEnabled() {
    return relic.snapshot ? relic.snapshot.status !== "off" : null;
  }
  // Status and translated cause. Raw reason codes are never shown.
  // Writes neither checked nor disabled (paintCard keeps that).
  // No timer of its own (the card module stays timer-free). It repaints on every
  // relic or live event, on refresh, and on language change.
  function paintRelicStatus() {
    const target = host?.querySelector("#relic-status");
    if (!target) return;
    const s = relic.snapshot;
    if (!s) { target.textContent = t(PREFIX + "unknown"); return; }
    let reason = s.reason === null ? null : `relic.reason.${RELIC_REASONS[s.reason] || "unknown"}`;
    if (s.status === "tracking") {
      // After the local TTL only the status text changes to expired; the opt-in stays.
      const age = typeof s.observedAtUnixMs === "number" ? Date.now() - s.observedAtUnixMs : Infinity;
      if (!(age >= 0 && age <= 1200)) reason = "relic.reason.stale";
    }
    target.textContent = t(`relic.status.${s.status}`) + (reason ? ` — ${t(reason)}` : "");
  }
  function requireBinding() {
    if (!binding?.active) throw new Error("OverlayCards.bind() is required for native actions");
    return binding.ctx;
  }

  // Each preview builds only local SVG nodes. Its only input is the translator.
  // Every preview answers the same three questions in the same order: where it
  // appears (screen miniature on the left), what it looks like (magnifier on the
  // right) and what the colors mean (legend bottom left). Color and weight come
  // only from the preview-* classes, never from attributes.
  function illustration(kind, target, helpers) {
    const shapes = [];
    const shape = (tag, attrs) => shapes.push({ tag, attrs });
    const rect = (x, y, width, height, cls) => shape("rect", { x, y, width, height, class: cls });
    const line = (x1, y1, x2, y2, cls) => shape("line", { x1, y1, x2, y2, class: cls });
    const circle = (cx, cy, r, cls) => shape("circle", { cx, cy, r, class: cls });
    const path = (d, cls) => shape("path", { d, class: cls });
    const labels = [];
    const label = (x, y, value, cls = "preview-text", key = null, anchor = "start") => {
      shape("text", { x, y, class: cls, "text-anchor": anchor });
      labels.push({ index: shapes.length - 1, value, key });
    };
    const keyed = (x, y, key, anchor = "start", cls = "preview-label") => label(x, y, "", cls, key, anchor);
    // Header row, screen miniature and the two in-game HUD landmarks. Loading screen
    // and fullscreen are not in-game HUDs, so they skip the landmarks. The minimap
    // landmark takes the class that tells whether the minimap is the main location.
    const skeleton = (anchorId, hud = true, minimapClass = "preview-outline") => {
      keyed(4, 11, "settings.preview.anchor." + anchorId);
      keyed(276, 11, "settings.preview.sampleTag", "end");
      rect(4, 18, 72, 40, "preview-frame");
      if (hud) { rect(26, 53, 20, 5, "preview-outline"); rect(65, 47, 11, 11, minimapClass); }
    };
    const magnifier = () => rect(88, 18, 188, 98, "preview-guide");
    // Legend row i sits on baseline 74 + 12 * i. The swatch shape follows the shape it
    // explains: "bar" is a line drawn as a fill so the timeline keeps its line count.
    const legend = (i, key, cls, form = "rect") => {
      const baseline = 74 + 12 * i;
      if (form === "circle") circle(7, baseline - 3, 3, cls);
      else if (form === "bar") rect(4, baseline - 5, 7, 1.5, cls);
      else rect(4, baseline - 7, 7, 7, cls);
      keyed(14, baseline, "settings.preview.legend." + key);
    };
    if (kind === "items") {
      skeleton("items");
      rect(44, 43, 16, 8, "preview-accent-fill");
      magnifier();
      rect(100, 28, 164, 76, "preview-frame");
      rect(108, 36, 16, 16, "preview-outline");
      rect(130, 37, 60, 4, "preview-muted-fill");
      rect(130, 46, 80, 4, "preview-outline"); rect(130, 46, 48, 4, "preview-value-fill");
      label(256, 50, "\u2212842 g", "preview-text", null, "end");
      rect(120, 60, 12, 12, "preview-outline");
      rect(138, 61, 44, 3, "preview-muted-fill");
      rect(138, 67, 72, 3, "preview-outline"); rect(138, 67, 72, 3, "preview-value-fill");
      label(256, 71, "\u2713", "preview-text", null, "end");
      rect(120, 80, 12, 12, "preview-outline");
      rect(138, 81, 36, 3, "preview-muted-fill");
      rect(138, 87, 72, 3, "preview-outline"); rect(138, 87, 29, 3, "preview-value-fill");
      label(256, 91, "\u2212575 g", "preview-text", null, "end");
      legend(0, "location", "preview-accent-fill");
      legend(1, "progress", "preview-value-fill");
    } else if (kind === "skills") {
      skeleton("skills");
      rect(28, 46, 18, 5, "preview-accent-fill");
      magnifier();
      rect(112, 30, 140, 72, "preview-frame");
      keyed(122, 44, "overlay.panel.skills");
      ["Q", "W", "E", "R"].forEach((value, i) => {
        const x = 122 + i * 32, next = value === "E";
        rect(x, 52, 24, 22, next ? "preview-accent" : "preview-outline");
        label(x + 12, 67, value, next ? "preview-text" : "preview-muted-text", null, "middle");
      });
      keyed(122, 92, "settings.preview.next");
      legend(0, "location", "preview-accent-fill");
      legend(1, "next", "preview-accent");
    } else if (kind === "itemdiff") {
      skeleton("itemdiff");
      rect(6, 22, 16, 8, "preview-accent-fill");
      magnifier();
      rect(94, 22, 176, 90, "preview-frame");
      keyed(100, 33, "overlay.panel.itemdiff");
      label(100, 49, "12400", "preview-text");
      path("M160 46L166 42L166 50Z", "preview-accent-fill");
      label(172, 49, "+2300", "preview-accent-text");
      label(264, 49, "10100", "preview-text", null, "end");
      keyed(100, 61, "overlay.itemdiff.ally");
      keyed(264, 61, "overlay.itemdiff.enemy", "end");
      label(100, 74, "7", "preview-text");
      keyed(182, 74, "overlay.itemdiff.kills", "middle");
      label(264, 74, "5", "preview-text", null, "end");
      // Five pair rows: portrait and item slots per side, placeholders only.
      for (let row = 0; row < 5; row++) {
        const y = 80 + row * 6;
        rect(100, y, 5, 5, "preview-outline"); rect(108, y + 1, 50, 3, "preview-muted-fill");
        rect(206, y + 1, 50, 3, "preview-muted-fill"); rect(259, y, 5, 5, "preview-outline");
      }
      legend(0, "location", "preview-accent-fill");
      legend(1, "difference", "preview-accent-fill");
    } else if (kind === "timers") {
      skeleton("timers", true, "preview-accent");
      rect(6, 26, 4, 21, "preview-accent-fill");
      magnifier();
      line(104, 26, 104, 96, "preview-frame");
      line(98, 96, 112, 96, "preview-frame");
      rect(104, 79, 11, 1, "preview-outline");
      label(122, 83, "1:24", "preview-label"); keyed(150, 83, "minimap.dragon");
      rect(104, 59, 11, 1, "preview-outline");
      label(122, 63, "3:10", "preview-label"); keyed(150, 63, "minimap.baron");
      line(104, 93, 116, 93, "preview-accent");
      rect(116, 86, 150, 14, "preview-frame");
      rect(122, 91, 56, 4, "preview-muted-fill");
      label(260, 97, "0:18", "preview-accent-text", null, "end");
      keyed(104, 108, "overlay.timers.now");
      legend(0, "location", "preview-accent-fill");
      legend(1, "alsoHere", "preview-accent");
      legend(2, "enemy", "preview-accent-fill", "bar");
    } else if (kind === "inhibitors") {
      // The overlay draws only the number on the minimap, so there are no building
      // or destroyed symbols. Both times stay neutral because only the timeline row
      // is colored in the real overlay.
      skeleton("inhibitors", true, "preview-accent-fill");
      rect(6, 26, 4, 21, "preview-accent");
      magnifier();
      rect(140, 24, 84, 84, "preview-outline");
      rect(142, 96, 10, 10, "preview-outline");
      rect(212, 26, 10, 10, "preview-outline");
      label(160, 94, "0:28", "preview-text", null, "middle");
      // x 198 instead of the label anchor 200 keeps the time clear of the red base square.
      label(198, 40, "4:12", "preview-text", null, "middle");
      legend(0, "location", "preview-accent-fill");
      legend(1, "alsoHere", "preview-accent");
    } else if (kind === "augments") {
      skeleton("augments");
      for (const x of [25, 33, 41]) rect(x, 26, 6, 14, "preview-accent-fill");
      magnifier();
      for (const x of [100, 158, 216]) {
        rect(x, 24, 50, 86, "preview-outline");
        circle(x + 25, 46, 10, "preview-outline");
        rect(x + 8, 64, 34, 3, "preview-muted-fill");
      }
      // The tier edge is a filled 2-unit rect like the real left border, so no
      // outline class is needed for the badges.
      ["S", "S", "A"].forEach((tier, i) => {
        const x = 104 + i * 58, tone = "preview-tier-" + tier.toLowerCase();
        rect(x, 88, 42, 14, "preview-frame");
        rect(x, 88, 2, 14, tone);
        label(x + 10, 99, tier, tone, null, "middle");
        rect(x + 18, 93, 20, 3, "preview-muted-fill");
      });
      legend(0, "location", "preview-accent-fill");
      legend(1, "tier", "preview-tier-s");
    } else if (kind === "loadscreen") {
      // Own window over the loading screen, so there is no HUD. Card grid follows the
      // real card geometry; own team is always the top row.
      skeleton("loadscreen", false);
      const columns = [13, 24, 35, 46, 57];
      for (const y of [20.5, 40]) for (const x of columns) rect(x, y, 9.5, 14, "preview-outline");
      for (const y1 of [21.5, 41]) for (const x of columns) line(x + 1, y1, x + 1, y1 + 12, "preview-accent");
      magnifier();
      rect(150, 24, 64, 86, "preview-outline");
      circle(198, 52, 12, "preview-outline");
      rect(188, 96, 20, 3, "preview-muted-fill");
      rect(150, 24, 32, 86, "preview-frame");
      label(166, 38, "M", "preview-text", null, "middle");
      label(166, 52, "E2", "preview-text", null, "middle");
      label(166, 66, "54%", "preview-text", null, "middle");
      label(166, 80, "3/5", "preview-text", null, "middle");
      label(166, 94, "3.4", "preview-text", null, "middle");
      label(166, 106, "+.++.", "preview-label", null, "middle");
      legend(0, "location", "preview-accent-fill");
    } else if (kind === "jungler") {
      skeleton("jungler", true, "preview-accent");
      rect(31, 24, 16, 6, "preview-accent-fill");
      magnifier();
      // The title is a full-width heading above the panel/minimap split, so the long
      // German title cannot run from the panel into the minimap.
      keyed(94, 30, "jungle.panel.title");
      rect(94, 34, 104, 40, "preview-frame");
      rect(100, 40, 14, 14, "preview-outline");
      rect(120, 43, 36, 4, "preview-muted-fill");
      rect(160, 41, 32, 10, "preview-outline");
      label(176, 49, "24s", "preview-label", null, "middle");
      rect(100, 61, 70, 3, "preview-muted-fill");
      rect(206, 34, 64, 64, "preview-outline");
      // Dashed outline marks an estimate. The real heatmap layer paints only
      // probability cells, so there is no discrete observed position on the minimap.
      path("M214 62L232 50L252 58L254 76L236 88L216 80Z", "preview-estimate");
      legend(0, "location", "preview-accent-fill");
      legend(1, "alsoHere", "preview-accent");
      legend(2, "estimate", "preview-estimate");
    } else if (kind === "wards") {
      skeleton("wards");
      rect(12, 40, 8, 12, "preview-accent-fill");
      magnifier();
      rect(120, 22, 140, 90, "preview-frame");
      rect(128, 29, 72, 4, "preview-muted-fill");
      rect(128, 40, 100, 3, "preview-muted-fill");
      // A zero count is an empty cell in the real panel, so only 2 and the dash show.
      rect(160, 52, 16, 16, "preview-outline"); rect(182, 52, 16, 16, "preview-outline");
      label(197, 66, "2", "preview-text", null, "end");
      rect(160, 72, 16, 16, "preview-outline"); rect(182, 72, 16, 16, "preview-outline");
      rect(160, 92, 16, 16, "preview-outline"); rect(182, 92, 16, 16, "preview-outline");
      label(190, 104, "\u2014", "preview-muted-text", null, "middle");
      legend(0, "location", "preview-accent-fill");
      legend(1, "decreases", "preview-outline");
    } else if (kind === "aram-heal") {
      skeleton("aramHeal", true, "preview-accent-fill");
      magnifier();
      rect(140, 24, 84, 84, "preview-outline");
      line(146, 102, 194, 54, "preview-outline");
      // Relic points follow the measured ARAM profile; the accent ones have an observed pickup.
      circle(171, 82, 3, "preview-outline");
      circle(179, 74, 3, "preview-accent");
      circle(189, 63, 3, "preview-outline");
      circle(198, 56, 3, "preview-accent");
      label(160, 72, "29", "preview-text", null, "end");
      label(222, 50, "1:12", "preview-text", null, "end");
      legend(0, "location", "preview-accent-fill");
      legend(1, "relic", "preview-accent", "circle");
    } else if (kind === "jungle-route") {
      // Static schema: no clock, source, percent or done values, so camp names and
      // expected times stay placeholders.
      skeleton("jungleRoute", true, "preview-accent-fill");
      rect(49, 19, 14, 6, "preview-accent-fill");
      magnifier();
      rect(94, 24, 82, 82, "preview-frame");
      rect(100, 31, 56, 4, "preview-muted-fill");
      [[52, 46, 40, 51], [70, 64, 34, 69], [88, 82, 30, 87]].forEach(([textY, nameY, nameWidth, timeY], i) => {
        label(104, textY, String(i + 1), "preview-text", null, "middle");
        rect(114, nameY, nameWidth, 3, "preview-muted-fill");
        rect(114, timeY, 24, 2, "preview-muted-fill");
      });
      rect(100, 97, 64, 2, "preview-muted-fill");
      rect(182, 24, 88, 88, "preview-outline");
      line(210, 69, 217, 75, "preview-outline");
      line(225, 84, 229, 91, "preview-outline");
      [[205, 65], [222, 79], [232, 96]].forEach(([cx, cy], i) => {
        circle(cx, cy, 6, i === 0 ? "preview-accent" : "preview-outline");
        label(cx, cy + 4, String(i + 1), "preview-text", null, "middle");
      });
      legend(0, "location", "preview-accent-fill");
      legend(1, "start", "preview-accent");
    } else if (kind === "fullscreen") {
      // Own windows on top of the game, not part of it. Dashed means not guaranteed.
      skeleton("fullscreen", false);
      line(40, 58, 40, 62, "preview-outline");
      rect(8, 22, 64, 32, "preview-outline");
      rect(40, 26, 28, 18, "preview-window");
      rect(40, 26, 28, 4, "preview-accent-fill");
      magnifier();
      keyed(94, 30, "settings.windowMode.borderless");
      rect(94, 36, 84, 52, "preview-outline");
      rect(132, 44, 40, 26, "preview-window");
      rect(132, 44, 40, 5, "preview-accent-fill");
      keyed(270, 30, "settings.windowMode.fullscreen", "end");
      rect(186, 36, 84, 52, "preview-frame");
      rect(224, 44, 40, 26, "preview-estimate");
      label(136, 104, "\u2713", "preview-text", null, "middle");
      label(228, 104, "?", "preview-muted-text", null, "middle");
      legend(0, "ownWindow", "preview-window");
      legend(1, "game", "preview-outline");
      legend(2, "mayHide", "preview-estimate");
    }
    const svg = helpers.svgEl("0 0 280 120", shapes, "overlay-card-illustration");
    svg.setAttribute("focusable", "false");
    for (const entry of labels) {
      const labelNode = svg.children[entry.index];
      labelNode.textContent = entry.key ? helpers.t(entry.key) : entry.value;
      if (entry.key) labelNode.dataset.i18n = entry.key;
    }
    target.appendChild(svg);
  }

  function holdRow(target, panelId, titleKey) {
    const row = node("div", "hold-row");
    row.dataset.panel = panelId;
    const name = text("span", titleKey, "hold-name", `hold-label-${panelId}`);
    const mode = node("select", "hold-mode"), key = node("select", "hold-key");
    for (const select of [mode, key]) select.setAttribute("aria-labelledby", name.id);
    options(mode, ["always", "hold"], true); options(key, holdKeys);
    mode.value = "hold"; key.value = "Tab";
    row.append(name, mode, key);
    target.append(text("p", "overlay.hold.desc", "settings-hint"), row);
  }
  function itemDetails(target) {
    const modes = node("div", "mode-row");
    modes.appendChild(text("span", "settings.itemDisplay", "mode-label"));
    for (const value of ["name", "icon"]) {
      const label = node("label", "switch-row"), input = node("input");
      input.type = "radio"; input.name = "ovitem"; input.value = value;
      label.append(input, text("span", value === "name" ? "settings.itemName" : "settings.itemIcon"));
      modes.appendChild(label);
    }
    target.append(modes, node("div", "ov-inline-preview", "overlay-inline-preview"));
    holdRow(target, "panel", "overlay.panel.items");
  }
  function loadingDetails(target) {
    target.appendChild(text("p", "settings.loadscreenHint", "settings-hint"));
    const fields = node("div", "ls-fields");
    for (const field of ["rank", "champwr", "form", "kda", "role"]) {
      const label = node("label", "switch-row sub"), input = checkbox();
      input.className = "ls-field"; input.dataset.field = field;
      label.append(input, text("span", `settings.ls.${field}`)); fields.appendChild(label);
    }
    target.appendChild(fields);
    labeledSwitch(target, "ls-live-toggle", "settings.loadscreenLiveDesc", "ls-live-desc", true);
    target.appendChild(text("p", "settings.loadscreenLiveHint", "settings-hint", "ls-live-desc"));
    const only = node("div", "ls-fields");
    labeledSwitch(only, "ls-live-only-toggle", "settings.loadscreenLiveOnlyDesc", "ls-live-only-desc", true);
    target.append(only, text("p", "settings.loadscreenLiveOnlyHint", "settings-hint", "ls-live-only-desc"));
    const calibration = node("details", "loading-calibration");
    calibration.append(text("summary", "calibration.title"), text("p", "calibration.hint", "settings-hint"));
    labeledSwitch(calibration, "ls-calibration-on", "calibration.enable");
    const controls = node("div", "calibration-controls");
    for (const key of ["scale", "x", "y"]) {
      const id = `ls-calibration-${key}`, label = text("label", `calibration.${key}`);
      label.htmlFor = id;
      const input = node("input", "", id);
      input.type = "range"; input.min = key === "scale" ? "25" : "-50";
      input.max = key === "scale" ? "200" : "50"; input.step = key === "scale" ? "1" : "0.5";
      const output = node("output", "", `${id}-value`);
      output.htmlFor = id;
      controls.append(label, input, output);
    }
    const preview = svgEl("0 0 320 180", []);
    preview.id = "ls-calibration-preview"; preview.setAttribute("focusable", "false");
    calibration.append(controls, preview, text("p", "calibration.preview", "settings-hint"), button("ls-calibration-reset", "calibration.reset"));
    target.appendChild(calibration);
  }
  function jungleDetails(target) {
    labeledSwitch(target, "jungle-heatmap", "jungle.heatmap", "jungle-heatmap-hint", true);
    target.appendChild(text("p", "jungle.heatmapHint", "settings-hint", "jungle-heatmap-hint"));
    labeledSwitch(target, "jungle-callouts", "jungle.callouts", "jungle-callouts-hint jungle-callouts-status", true);
    target.append(text("p", "jungle.calloutsHint", "settings-hint", "jungle-callouts-hint"), status("jungle-callouts-status"));
    const row = node("div", "jungle-slider-row"), label = text("label", "jungle.lostAfter");
    label.htmlFor = "jungle-lost-after";
    const value = node("span"); value.append(node("span", "", "jungle-lost-after-val"), document.createTextNode(" s"));
    value.firstChild.textContent = "15"; row.append(label, value);
    const slider = node("input", "", "jungle-lost-after");
    slider.type = "range"; slider.min = "10"; slider.max = "30"; slider.step = "5"; slider.value = "15"; slider.disabled = true;
    slider.setAttribute("aria-describedby", "jungle-lost-after-hint");
    target.append(row, slider, text("p", "jungle.lostAfterHint", "settings-hint", "jungle-lost-after-hint"),
      text("h3", "jungle.calibration.title"), text("p", "jungle.calibration.hint", "settings-hint"));
    const actions = node("div", "settings-actions");
    const open = button("jungle-open-minimap", "jungle.calibration.open"), detect = button("jungle-detect", "jungle.detect.button");
    open.disabled = true; detect.disabled = true; actions.append(open, detect);
    target.append(actions, status("jungle-calibration-status"));
    const proposal = node("div", "jungle-proposal", "jungle-proposal"); proposal.hidden = true;
    const proposalActions = node("div", "settings-actions");
    proposalActions.append(button("jungle-confirm", "jungle.detect.confirm"), button("jungle-discard", "jungle.detect.discard"));
    proposal.append(node("p", "", "jungle-proposal-text"), proposalActions);
    target.appendChild(proposal);
    holdRow(target, "jungler", "jungle.panel.title");
  }

  function preflightPart(id) {
    const row = node("div", "preflight-row", id), chip = node("span", "state-chip");
    row.append(chip, node("span", "preflight-text"));
    return row;
  }
  function mountGlobals() {
    globals = node("section", "card overlay-globals", "overlay-globals");
    globals.appendChild(text("h2", "settings.preflight"));
    labeledSwitch(globals, "overlay-master-toggle", "settings.overlay.master", "overlay-master-hint overlay-master-status", true);
    globals.append(text("p", "settings.overlay.masterHint", "settings-hint", "overlay-master-hint"), status("overlay-master-status"));
    translate(globals.lastChild, "settings.overlay.loading");
    const preflight = node("div", "overlay-preflight", "overlay-preflight");
    preflight.append(preflightPart("overlay-preflight-modules"), preflightPart("overlay-preflight-hold"), preflightPart("overlay-preflight-fullscreen"),
      node("div", "preflight-status", "overlay-preflight-result"));
    preflight.children[1].appendChild(button("overlay-preflight-change", "settings.preflight.change", "mini preflight-action"));
    globals.appendChild(preflight);
    const actions = node("div", "btn-row", "ov-btn-row");
    actions.append(button("ov-move", "settings.move"), button("ov-preview", "settings.preview"));
    for (const child of actions.children) child.disabled = true;
    globals.appendChild(actions);
    const opacity = node("div", "settings-grid settings-control-block"), label = node("label");
    label.htmlFor = "ov-alpha";
    const value = node("span", "", "ov-alpha-val"); value.textContent = "55";
    label.append(text("span", "settings.opacity"), document.createTextNode(" ("), value, document.createTextNode("%)"));
    const slider = node("input", "", "ov-alpha"); slider.type = "range"; slider.min = "10"; slider.max = "100"; slider.step = "5"; slider.value = "55";
    opacity.append(label, slider); globals.appendChild(opacity);
    globals.append(text("h2", "settings.hotkeys.heading"), text("p", "settings.hotkeys.hint", "settings-hint", "build-hotkeys-hint"));
    const hotkeys = node("div", "hotkey-grid"); hotkeys.setAttribute("aria-describedby", "build-hotkeys-hint");
    for (const direction of ["previous", "next"]) {
      const id = `build-hotkey-${direction}`, name = text("label", `settings.hotkeys.${direction}`);
      name.htmlFor = id;
      const select = node("select", "lang-select", id); select.setAttribute("aria-describedby", "build-hotkeys-hint build-hotkeys-status");
      options(select, buildKeys); hotkeys.append(name, select);
    }
    const diagram = node("div", "hotkey-diagram");
    diagram.append(button("hk-cycle-prev", "settings.overlay.diagram.previous", "hk-chip"), text("span", "settings.overlay.diagram.chain", "hk-chain"), button("hk-cycle-next", "settings.overlay.diagram.next", "hk-chip"));
    globals.append(hotkeys, status("build-hotkeys-status", "settings-status"), diagram, text("p", "settings.overlay.diagram.example", "settings-hint hk-example"));
    host.appendChild(globals);
  }

  // The fullscreen card is its own window, not a native League renderer. It is an
  // informational item only: no entry in the module count or preflight, and no
  // opt-in or hold state of its own.
  function mountFullscreenInfo(grid) {
    if (fullscreenInfo) return;
    fullscreenInfo = node("section", "card overlay-card", "overlay-card-fullscreen");
    fullscreenInfo.dataset.overlayCard = "fullscreen";
    fullscreenInfo.dataset.overlayInfo = "true";
    fullscreenInfo.setAttribute("aria-labelledby", "overlay-card-fullscreen-title");
    const figure = node("figure", "settings-preview");
    figure.setAttribute("aria-labelledby", "fullscreen-preview-caption");
    // Same builder as the module cards, so the SVG gets the illustration class
    // (the preview-* rules are scoped to it) and focusable="false" from one place.
    illustration("fullscreen", figure, { svgEl, t });
    const caption = node("figcaption", "", "fullscreen-preview-caption");
    caption.append(text("span", "settings.preview.illustrative"), document.createTextNode(" — "), text("span", "fullscreen.preview"));
    figure.appendChild(caption);
    const actions = node("div", "settings-actions settings-control-block");
    for (const [id, , label, cls] of fullscreenActions) {
      const proxy = button(id, `settings.overlay.${label}`, `btn ${cls}`);
      proxy.disabled = true;
      if (id !== "fullscreen-check") proxy.setAttribute("aria-describedby", id === "fullscreen-restore" ? "fullscreen-restart" : "fullscreen-restart fullscreen-limit");
      actions.appendChild(proxy);
    }
    fullscreenInfo.append(figure, text("h3", "settings.windowMode.fullscreen", "", "overlay-card-fullscreen-title"),
      text("p", "fullscreen.description", "overlay-card-description"),
      text("p", "fullscreen.limit", "settings-hint", "fullscreen-limit"),
      text("p", "fullscreen.restart", "settings-hint", "fullscreen-restart"), actions,
      status("fullscreen-action-status", "overlay-card-status"));
    grid.appendChild(fullscreenInfo);
  }
  function paintFullscreenInfo() {
    if (!fullscreenInfo) return;
    for (const [id, targetId] of fullscreenActions) {
      const proxy = document.getElementById(id), target = document.getElementById(targetId);
      proxy.disabled = !binding?.active || !target || target.disabled;
      if (target?.getAttribute("aria-busy") === "true") proxy.setAttribute("aria-busy", "true");
      else proxy.removeAttribute("aria-busy");
    }
    const source = document.getElementById("config-status"), target = document.getElementById("fullscreen-action-status");
    target.textContent = source?.textContent || "";
    if (source?.getAttribute("aria-busy") === "true") target.setAttribute("aria-busy", "true");
    else target.removeAttribute("aria-busy");
  }
  function bindFullscreenInfo(owner) {
    for (const [id, targetId] of fullscreenActions) on(document.getElementById(id), "click", () => {
      if (!owner.active) return;
      // Even before the observer delivers its callback, the real button decides.
      const target = document.getElementById(targetId);
      paintFullscreenInfo();
      if (target && !target.disabled) target.click();
    }, owner.disposers);
    const observer = new MutationObserver(() => { if (owner.active) paintFullscreenInfo(); });
    for (const id of [...fullscreenActions.map(([, targetId]) => targetId), "config-status"]) {
      const target = document.getElementById(id);
      if (target) observer.observe(target, { childList: true, characterData: true, subtree: true,
        attributes: true, attributeFilter: ["disabled", "aria-busy"] });
    }
    owner.disposers.push(() => { observer.disconnect(); paintFullscreenInfo(); });
    paintFullscreenInfo();
  }

  function disclose(record, open) {
    if (!record.details) return;
    if (!open && record.details.contains(document.activeElement)) record.customize.focus();
    record.details.hidden = !open;
    record.customize.setAttribute("aria-expanded", String(open));
  }
  function mountCard(def) {
    const meta = metadata.get(def) || {};
    const root = node("section", "card overlay-card", meta.external ? "jungle-settings" : `overlay-card-${def.id}`);
    root.dataset.overlayCard = def.id;
    const titleId = meta.external ? "jungle-settings-title" : `overlay-card-${def.id}-title`;
    root.setAttribute("aria-labelledby", titleId);
    const captionId = meta.captionId || `overlay-card-${def.id}-caption`;
    const figure = node("figure", "settings-preview"); figure.setAttribute("aria-labelledby", captionId);
    def.renderPreview(figure, { el, svgEl, t });
    const caption = node("figcaption", "", captionId);
    caption.append(text("span", "settings.preview.illustrative"), document.createTextNode(" — "), text("span", meta.captionKey || def.descriptionKey));
    figure.appendChild(caption);
    const description = text("p", def.descriptionKey, "overlay-card-description", `overlay-card-${def.id}-description`);
    const state = status(`overlay-card-${def.id}-status`, "overlay-card-status");
    const extra = meta.external ? " jungle-enabled-hint jungle-status" : meta.hint ? ` ${meta.hint.id}` : "";
    const input = checkbox(def.toggleId, `${description.id} ${captionId} ${state.id}${extra}`);
    input.disabled = true; input.setAttribute("aria-labelledby", titleId);
    const label = node("label", "switch-row"); label.htmlFor = input.id;
    label.append(input, text("span", meta.external ? "jungle.enable" : meta.switchKey || def.titleKey));
    const actions = node("div", "overlay-card-actions"); actions.append(label, state);
    root.append(figure, text("h2", def.titleKey, "", titleId), description, actions);
    const record = { def, root, input, status: state, confirmed: null, busy: false, error: false, liveError: false, details: null, customize: null };
    if (meta.external) root.append(text("p", "jungle.enableHint", "settings-hint", "jungle-enabled-hint"), status("jungle-status"));
    // The consent hint stays visible outside the hidden details.
    if (meta.hint) root.append(text("p", meta.hint.key, "settings-hint", meta.hint.id));
    if (def.renderDetails) {
      record.customize = button(`overlay-card-${def.id}-customize`, PREFIX + "customize", "overlay-card-customize");
      record.details = node("div", "overlay-card-details", `overlay-card-${def.id}-details`);
      record.details.hidden = true;
      record.customize.setAttribute("aria-expanded", "false"); record.customize.setAttribute("aria-controls", record.details.id);
      def.renderDetails(record.details); actions.appendChild(record.customize); root.appendChild(record.details);
      on(record.customize, "click", () => disclose(record, record.details.hidden), structuralDisposers);
      on(record.details, "keydown", event => {
        if (event.key !== "Escape" || record.details.hidden) return;
        event.preventDefault(); event.stopPropagation(); disclose(record, false); record.customize.focus();
      }, structuralDisposers);
    }
    records.set(def.id, record); grid.insertBefore(root, fullscreenInfo); paintCard(record);
    if (binding?.active) bindCard(record, binding);
  }
  function define(def) {
    if (!def || typeof def !== "object") throw new TypeError("Invalid overlay card definition");
    for (const key of ["id", "titleKey", "descriptionKey", "toggleId"]) {
      if (typeof def[key] !== "string" || !def[key].trim()) throw new TypeError(`Invalid card ${key}`);
    }
    for (const key of ["renderPreview", "readEnabled", "writeEnabled"]) {
      if (typeof def[key] !== "function") throw new TypeError(`Invalid card ${key}`);
    }
    for (const key of ["subscribe", "renderDetails"]) {
      if (def[key] !== undefined && typeof def[key] !== "function") throw new TypeError(`Invalid card ${key}`);
    }
    if (definitions.some(existing => existing.id === def.id || existing.toggleId === def.toggleId)) throw new TypeError("Duplicate overlay card id or toggleId");
    const copy = Object.freeze({ ...def });
    if (metadata.has(def)) metadata.set(copy, metadata.get(def));
    definitions.push(copy);
    if (host) { mountCard(copy); refresh(); }
  }
  function mount(target) {
    if (!(target instanceof HTMLElement) || target.ownerDocument !== document) throw new TypeError("Overlay card host must be an HTMLElement");
    if (host) {
      if (host !== target) throw new TypeError("Overlay cards already have a host");
      return;
    }
    host = target; mountGlobals(); grid = node("div", "settings-overlay-grid", "overlay-card-grid"); host.appendChild(grid);
    for (const def of definitions) mountCard(def);
    mountFullscreenInfo(grid);
    on(window, "pagehide", () => {
      disposeBinding();
      for (const dispose of structuralDisposers.splice(0)) dispose();
    }, structuralDisposers);
  }

  function paintCard(record) {
    const meta = metadata.get(record.def) || {}, controller = meta.external && binding?.active ? window.jungleTracker : null;
    const busy = meta.external ? controller?.isPending() === true : record.busy;
    const failed = record.error || record.liveError || (meta.external && !!(controller?.getConfigError() || controller?.getError?.()));
    const value = record.confirmed;
    const key = value === null ? "unknown" : value ? "enabled" : "disabled";
    record.root.dataset.state = busy ? "busy" : key;
    record.root.dataset.error = String(!!failed);
    // The external binder alone owns Jungle checked/disabled, including its speech guards.
    if (!meta.external) {
      record.input.checked = value === true; record.input.disabled = value === null || busy;
    }
    const busyTarget = meta.external ? record.root : record.input;
    if (busy) busyTarget.setAttribute("aria-busy", "true");
    else busyTarget.removeAttribute("aria-busy");
    record.status.textContent = `${busy ? t(PREFIX + "busy") + " — " : ""}${t(PREFIX + key)}${failed ? " — " + t(PREFIX + "failed") : ""}`;
    if (!meta.external) {
      if (failed) { record.input.title = t(PREFIX + "failed"); record.input.dataset.i18nTitle = PREFIX + "failed"; }
      else { record.input.removeAttribute("title"); delete record.input.dataset.i18nTitle; }
    }
  }
  function refreshRecord(record, confirmedUpdate = false) {
    if (record.busy && confirmedUpdate) record.pendingConfirmation = true;
    if (!record.busy && (!record.error || confirmedUpdate)) {
      record.confirmed = safeRead(record.def);
      if (confirmedUpdate && record.confirmed !== null
        && (!metadata.get(record.def)?.external || !window.jungleTracker?.isPending())) record.error = false;
    }
    paintCard(record);
  }
  function bindCard(record, owner) {
    const meta = metadata.get(record.def) || {};
    if (!meta.external) on(record.input, "change", async () => {
      if (record.busy || record.confirmed === null) { paintCard(record); return; }
      const desired = record.input.checked;
      record.pendingConfirmation = false;
      record.busy = true; paintCard(record); paintPreflight();
      try {
        const confirmed = await record.def.writeEnabled(desired);
        if (typeof confirmed !== "boolean") throw new TypeError("Card setter must confirm a boolean");
        record.confirmed = confirmed; record.error = false;
      } catch (error) {
        record.error = true; report(error);
      } finally {
        record.busy = false;
        // A remote update that arrives during the write counts as confirmed, even if
        // this write fails. The error flag stays separate.
        if (record.pendingConfirmation) record.confirmed = safeRead(record.def);
        record.pendingConfirmation = false;
        if (owner.active && binding === owner) { paintCard(record); paintPreflight(); owner.ctx.onControlStateChanged(); }
      }
    }, owner.disposers);
    if (record.def.subscribe) {
      const dispose = record.def.subscribe(() => {
        if (!owner.active) return;
        refreshRecord(record, true); paintPreflight();
        if (!record.busy && record.def.id === "augments" && metadata.has(record.def)) owner.ctx.onControlStateChanged();
      });
      if (typeof dispose !== "function") throw new TypeError("Card subscription must return a disposer");
      owner.disposers.push(dispose);
    }
    refreshRecord(record);
  }

  const byId = id => host?.querySelector(`#${id}`);
  const readHold = () => LolData.readJSON("overlayHold_v1", {});
  function hydrateDetails() {
    if (!binding?.active) return;
    const opacity = AppStorage.getItem("overlayOpacity_v1") || "55";
    byId("ov-alpha").value = opacity; byId("ov-alpha-val").textContent = opacity;
    for (const radio of host.querySelectorAll('input[name="ovitem"]')) radio.checked = radio.value === LolData.getOverlayItemMode();
    for (const input of host.querySelectorAll(".ls-field")) input.checked = AppStorage.getItem(`lsField_${input.dataset.field}`) !== "0";
    const hold = readHold();
    for (const row of host.querySelectorAll(".hold-row")) {
      const config = LolData.holdConfigFor(hold, row.dataset.panel);
      row.querySelector(".hold-mode").value = config.mode;
      const key = row.querySelector(".hold-key"); key.value = config.key; key.disabled = config.mode !== "hold";
    }
    const hotkeys = LolData.getBuildHotkeys();
    for (const direction of ["previous", "next"]) byId(`build-hotkey-${direction}`).value = buildKeys.includes(hotkeys[direction]) ? hotkeys[direction] : "";
  }
  function canChangeAction(kind) {
    return (kind === "move" || kind === "preview") && !!binding?.active && window.overlayControl?.isEnabled() === true
      && !masterBusy && !actionBusy && (kind !== "preview" || !binding.ctx.getInGame());
  }
  function paintControls() {
    if (!binding?.active) return;
    const control = window.overlayControl, known = !!control?.get(), enabled = control?.isEnabled() === true;
    const toggle = byId("overlay-master-toggle"), state = byId("overlay-master-status");
    toggle.checked = enabled; toggle.disabled = !known || masterBusy;
    if (masterBusy) toggle.setAttribute("aria-busy", "true"); else toggle.removeAttribute("aria-busy");
    const key = control?.getError() ? known ? "settings.overlay.failed" : "settings.overlay.unavailable"
      : masterBusy ? "settings.overlay.saving" : actionError ? "settings.overlay.actionFailed"
        : globalError ? PREFIX + "failed" : !known ? "settings.overlay.loading" : enabled ? "settings.overlay.enabled" : "settings.overlay.disabled";
    translate(state, key);
    state.dataset.error = String(!!control?.getError() || actionError || globalError);
    byId("ov-preview").disabled = !canChangeAction("preview");
    for (const id of ["ov-move", "minimap-mode", "relic-open-minimap"]) { const button = byId(id); if (button) button.disabled = !canChangeAction("move"); }
    translate(byId("ov-preview"), previewOn ? "settings.previewHide" : "settings.preview");
    translate(byId("ov-move"), moveOn ? "settings.moveSave" : "settings.move");
  }
  function paintPreflight() {
    if (!binding?.active) return;
    const modules = definitions.filter(def => {
      const record = records.get(def.id);
      return (record?.busy || record?.error ? record.confirmed : safeRead(def)) === true;
    }).length;
    const hold = readHold(), panelIds = LolData.OVERLAY_PANELS.map(panel => panel.id);
    const holdCount = panelIds.filter(id => LolData.holdConfigFor(hold, id).mode === "hold").length;
    const fullscreen = binding.ctx.getFullscreenHint();
    const paint = (id, warning, key, count) => {
      const row = byId(id);
      row.firstChild.className = `state-chip state-chip--${warning ? "warn" : "ok"}`;
      translate(row.firstChild, warning ? "settings.preflight.check" : "settings.preflight.ok");
      row.children[1].textContent = t(key).replace(/\{n\}/g, String(count));
    };
    paint("overlay-preflight-modules", modules === 0, modules ? "settings.preflight.modules" : "settings.preflight.modulesOff", modules);
    paint("overlay-preflight-hold", holdCount > 0, holdCount ? "settings.preflight.hold" : "settings.preflight.holdAlways", holdCount);
    byId("overlay-preflight-change").hidden = holdCount === 0;
    paint("overlay-preflight-fullscreen", !!fullscreen, fullscreen ? "settings.preflight.fullscreenWarn" : "settings.preflight.fullscreenOk");
    const willShow = window.overlayControl?.isEnabled() === true && modules > 0 && !fullscreen;
    const result = byId("overlay-preflight-result"); result.className = `preflight-status${willShow ? "" : " off"}`;
    translate(result, willShow ? "settings.preflight.willShow" : "settings.preflight.willNot");
  }
  function refresh() {
    if (!host) return;
    for (const target of host.querySelectorAll("[data-i18n]")) target.textContent = t(target.dataset.i18n);
    for (const target of host.querySelectorAll("[data-i18n-title]")) target.title = t(target.dataset.i18nTitle);
    for (const record of records.values()) {
      if (binding?.active) refreshRecord(record);
      else paintCard(record);
    }
    hydrateDetails(); paintControls(); paintPreflight(); paintRelicStatus(); paintFullscreenInfo();
  }
  function pushMonitoredKeys(owner) {
    const keys = LolData.distinctMonitoredKeys(readHold(), LolData.OVERLAY_PANELS.map(panel => panel.id), LolData.getBuildHotkeys());
    const signature = JSON.stringify(keys);
    if (monitoringSignature === signature) return;
    monitoringSignature = signature;
    Promise.resolve().then(() => {
      if (owner.active && binding === owner) {
        owner.monitoringStarted = true;
        return owner.ctx.invoke("set_monitored_keys", { keys });
      }
    }).catch(error => {
      if (monitoringSignature === signature) monitoringSignature = null;
      if (!binding?.active) return;
      translate(byId("build-hotkeys-status"), PREFIX + "failed"); report(error);
    });
  }
  async function persistDetails(save, record) {
    try {
      save(); await AppStorage.flush();
      if (record) { record.error = false; refreshRecord(record); }
      else { globalError = false; paintControls(); }
    } catch (error) {
      if (record) { record.error = true; refreshRecord(record); }
      else { globalError = true; paintControls(); }
      report(error);
    }
  }
  function bindDetails(owner) {
    const add = (target, type, listener) => on(target, type, listener, owner.disposers);
    add(byId("ov-alpha"), "input", () => {
      const value = byId("ov-alpha").value; byId("ov-alpha-val").textContent = value;
      persistDetails(() => AppStorage.setItem("overlayOpacity_v1", value)); owner.ctx.renderInlinePreview();
    });
    for (const radio of host.querySelectorAll('input[name="ovitem"]')) add(radio, "change", () => {
      if (radio.checked) persistDetails(() => LolData.setOverlayItemMode(radio.value), records.get("items"));
    });
    for (const input of host.querySelectorAll(".ls-field")) add(input, "change", () => {
      persistDetails(() => AppStorage.setItem(`lsField_${input.dataset.field}`, input.checked ? "1" : "0"), records.get("loadscreen"));
    });
    for (const row of host.querySelectorAll(".hold-row")) {
      const save = () => {
        const all = readHold();
        all[row.dataset.panel] = { mode: row.querySelector(".hold-mode").value, key: row.querySelector(".hold-key").value };
        persistDetails(() => AppStorage.setItem("overlayHold_v1", JSON.stringify(all)), records.get(row.closest("[data-overlay-card]").dataset.overlayCard));
      };
      add(row.querySelector(".hold-mode"), "change", save); add(row.querySelector(".hold-key"), "change", save);
    }
    for (const direction of ["previous", "next"]) {
      const changed = byId(`build-hotkey-${direction}`);
      add(changed, "change", async () => {
        const previous = byId("build-hotkey-previous"), next = byId("build-hotkey-next");
        const conflict = previous.value !== "" && previous.value === next.value;
        if (conflict) (changed === previous ? next : previous).value = "";
        try {
          LolData.setBuildHotkeys({ previous: previous.value, next: next.value }); await AppStorage.flush();
          if (owner.active) translate(byId("build-hotkeys-status"), conflict ? "settings.hotkeys.conflict" : "settings.hotkeys.saved");
        } catch (error) {
          if (owner.active) { hydrateDetails(); translate(byId("build-hotkeys-status"), PREFIX + "failed"); report(error); }
        }
      });
    }
    add(byId("hk-cycle-prev"), "click", () => owner.ctx.cycleSettingsPreview(-1));
    add(byId("hk-cycle-next"), "click", () => owner.ctx.cycleSettingsPreview(1));
    add(byId("overlay-preflight-change"), "click", () => {
      const first = LolData.OVERLAY_PANELS[0]?.id;
      const row = [...host.querySelectorAll(".hold-row")].find(candidate => candidate.dataset.panel === first);
      if (!row) return;
      const record = records.get(row.closest("[data-overlay-card]").dataset.overlayCard);
      disclose(record, true); record.root.scrollIntoView?.({ block: "start" }); row.querySelector(".hold-mode").focus({ preventScroll: true });
    });
    add(AppStorage, "change", event => {
      if (!owner.active) return;
      const key = event.key;
      if (["overlayOpacity_v1", "overlayItemMode_v1", "overlayHold_v1", "buildHotkeys_v1", "uiLang_v1"].includes(key) || key?.startsWith("lsField_")) {
        hydrateDetails(); paintPreflight();
        if (key === "overlayHold_v1" || key === "buildHotkeys_v1") pushMonitoredKeys(owner);
        if (["overlayOpacity_v1", "overlayItemMode_v1", "overlayHold_v1"].includes(key)) owner.ctx.renderInlinePreview();
        if (key === "uiLang_v1") refresh();
      }
    });
    add(AppStorage, "persistence-error", event => {
      if (event.key === "overlayOpacity_v1") { globalError = true; paintControls(); }
    });
    pushMonitoredKeys(owner); hydrateDetails(); owner.ctx.renderInlinePreview();
  }
  function bindLiveSettings(owner) {
    const live = byId("ls-live-toggle"), only = byId("ls-live-only-toggle");
    const state = liveSettings;
    const paint = () => {
      live.checked = state.enabled === true; live.disabled = state.busy || state.enabled === null;
      only.checked = state.enabled === true && state.exclusive === true;
      only.disabled = state.busy || state.enabled !== true || state.exclusive === null;
      for (const input of [live, only]) {
        if (state.busy) input.setAttribute("aria-busy", "true"); else input.removeAttribute("aria-busy");
      }
    };
    if (!state.hydrated && !state.request) {
      state.busy = true;
      const request = Promise.resolve().then(() => owner.active && binding === owner ? Promise.all([
        owner.ctx.invoke("get_loadscreen_live_enabled"), owner.ctx.invoke("get_loadscreen_live_only_enabled"),
      ]) : null).then(result => {
        if (!owner.active || binding !== owner || !result) return;
        const [on, justLive] = result;
        if (typeof on !== "boolean" || typeof justLive !== "boolean") throw new TypeError("Invalid loading live settings");
        state.enabled = on; state.exclusive = on && justLive; state.hydrated = true;
        records.get("loadscreen").liveError = false;
      }).catch(error => {
        if (owner.active && binding === owner) { records.get("loadscreen").liveError = true; report(error); }
      }).finally(() => {
        if (state.request === request) { state.busy = false; state.request = null; }
      });
      state.request = request;
    }
    paint();
    state.request?.then(() => { if (owner.active) { paint(); paintCard(records.get("loadscreen")); } });
    const change = async parent => {
      if (state.busy || state.enabled === null || state.exclusive === null || (!parent && !state.enabled)) { paint(); return; }
      const desired = (parent ? live : only).checked;
      const write = {}; state.write = write;
      const current = () => owner.active && binding === owner && state.write === write;
      state.busy = true; paint();
      try {
        await owner.ctx.invoke(parent ? "set_loadscreen_live_enabled" : "set_loadscreen_live_only_enabled", { enable: desired });
        // A disposed owner confirms nothing. disposeBinding() has already started
        // the successor's rehydration.
        if (!current()) return;
        if (parent) { state.enabled = desired; if (!desired) state.exclusive = false; }
        else state.exclusive = desired;
        for (const input of [live, only]) { input.removeAttribute("title"); delete input.dataset.i18nTitle; }
        records.get("loadscreen").liveError = false;
        if (parent) window.dispatchEvent(new CustomEvent("loading-view:enabled-changed", { detail: { enabled: state.enabled } }));
      } catch (error) {
        if (!current()) return;
        const input = parent ? live : only;
        input.dataset.i18nTitle = PREFIX + "failed"; input.title = t(PREFIX + "failed");
        records.get("loadscreen").liveError = true; report(error);
      } finally {
        if (current()) { state.write = null; state.busy = false; paint(); paintCard(records.get("loadscreen")); }
      }
    };
    on(live, "change", () => change(true), owner.disposers); on(only, "change", () => change(false), owner.disposers);
  }
  async function changeAction(kind) {
    if (!canChangeAction(kind)) return;
    const owner = binding, desired = !(kind === "preview" ? previewOn : moveOn);
    const sequence = ++actionSequence, revision = window.overlayControl.get().revision;
    actionBusy = true; actionError = false; paintControls(); owner.ctx.onControlStateChanged();
    try {
      await owner.ctx.invoke(kind === "preview" ? "preview_overlay" : "set_overlay_move_mode", kind === "preview" ? { show: desired } : { enable: desired });
      if (!owner.active || sequence !== actionSequence || revision !== window.overlayControl.get()?.revision || !window.overlayControl.isEnabled()) return;
      if (kind === "preview") previewOn = desired; else moveOn = desired;
    } catch (error) {
      if (owner.active && sequence === actionSequence) { actionError = true; report(error); }
    } finally {
      if (owner.active && sequence === actionSequence) { actionBusy = false; paintControls(); owner.ctx.onControlStateChanged(); }
    }
  }
  function disposeBinding() {
    if (!binding) return;
    binding.active = false;
    // Work that never started belongs to the old context. It must not block the
    // hydration of the next bind() through global latches.
    if (!binding.monitoringStarted) monitoringSignature = null;
    loadscreenHydration++; loadscreenRequest = null;
    // A live write still running from the old owner leaves the values unconfirmed.
    if (liveSettings.write) liveSettings.hydrated = false;
    liveSettings.request = null; liveSettings.write = null; liveSettings.busy = false;
    augmentSync = null;
    for (const dispose of binding.disposers.splice(0).reverse()) dispose();
    binding = null; actionSequence++; actionBusy = false;
  }
  function bind(ctx) {
    if (!host) throw new TypeError("OverlayCards.mount() must precede bind()");
    for (const key of ["invoke", "listen", "getInGame", "getFullscreenHint", "renderInlinePreview", "cycleSettingsPreview", "log", "onControlStateChanged"]) {
      if (typeof ctx?.[key] !== "function") throw new TypeError(`Invalid overlay binding ${key}`);
    }
    disposeBinding();
    const owner = { ctx, active: true, disposers: [] }; binding = owner;
    for (const record of records.values()) bindCard(record, owner);
    bindDetails(owner); bindLiveSettings(owner); bindFullscreenInfo(owner);
    on(byId("overlay-master-toggle"), "change", async () => {
      const control = window.overlayControl;
      if (masterBusy || !control?.get()) { paintControls(); return; }
      const desired = byId("overlay-master-toggle").checked;
      masterBusy = true; actionError = false; paintControls(); owner.ctx.onControlStateChanged();
      try { await control.setEnabled(desired, enabled => owner.ctx.invoke("set_overlay_control", { enabled })); }
      catch (error) { if (binding?.active) report(error); }
      finally {
        masterBusy = false;
        if (binding?.active) { paintControls(); paintPreflight(); binding.ctx.onControlStateChanged(); }
      }
    }, owner.disposers);
    for (const [id, kind] of [["ov-preview", "preview"], ["ov-move", "move"], ["minimap-mode", "move"]]) on(byId(id), "click", () => changeAction(kind), owner.disposers);
    // Calibration proxy for the heal card: same move action as minimap-mode.
    // If move is already on, the existing tool stays visible.
    on(byId("relic-open-minimap"), "click", () => { if (!moveOn) changeAction("move"); }, owner.disposers);
    Promise.resolve(owner.ctx.listen("move-mode", event => {
      if (!owner.active || typeof event.payload?.on !== "boolean") return;
      moveOn = window.overlayControl?.isEnabled() === true && !masterBusy && event.payload.on; paintControls();
    })).then(dispose => {
      if (typeof dispose !== "function") throw new TypeError("Event listener must return a disposer");
      if (owner.active) owner.disposers.push(dispose); else dispose();
    }).catch(error => { if (owner.active) { actionError = true; paintControls(); report(error); } });
    if (window.overlayControl) owner.disposers.push(window.overlayControl.onChange(snapshot => {
      if (!owner.active) return;
      if (snapshot && snapshot.revision !== masterRevision) {
        masterRevision = snapshot.revision; actionSequence++; actionBusy = false;
      }
      if (!window.overlayControl.isEnabled()) { previewOn = false; moveOn = false; }
      paintControls(); paintPreflight(); owner.ctx.onControlStateChanged();
    }));
    if (loadscreenEnabled === null && !loadscreenRequest) {
      const hydration = ++loadscreenHydration;
      const request = Promise.resolve().then(() => owner.active && binding === owner ? owner.ctx.invoke("get_loadscreen_enabled") : null).then(value => {
        if (!owner.active || binding !== owner || hydration !== loadscreenHydration) return;
        if (typeof value !== "boolean") throw new TypeError("Invalid loading overlay setting");
        loadscreenEnabled = value; refreshRecord(records.get("loadscreen"), true); paintPreflight();
      }).catch(error => {
        if (!owner.active || binding !== owner || hydration !== loadscreenHydration) return;
        records.get("loadscreen").error = true;
        refreshRecord(records.get("loadscreen"), true); paintPreflight(); report(error);
      }).finally(() => { if (loadscreenRequest === request) loadscreenRequest = null; });
      loadscreenRequest = request;
    }
    if (!augmentSynchronized && !augmentSync) {
      const request = Promise.resolve().then(async () => {
        if (!owner.active || binding !== owner) return;
        await owner.ctx.invoke("set_augment_overlay_enabled", { enabled: LolData.getMayhemEnabled() });
        if (owner.active && binding === owner) augmentSynchronized = true;
      })
        .catch(error => {
          if (!owner.active || binding !== owner) return;
          const record = records.get("augments"); record.error = true; paintCard(record); report(error);
        })
        .finally(() => { if (augmentSync === request) augmentSync = null; });
      augmentSync = request;
    }
    refresh();
    return actionHandle;
  }
  const actionHandle = Object.freeze({ changeAction, canChangeAction });

  function builtin(id, titleKey, description, toggleId, getter, setter, key, details, captionId, captionKey) {
    const def = {
      id, titleKey, descriptionKey: PREFIX + description, toggleId,
      renderPreview: (target, helpers) => illustration(id, target, helpers),
      readEnabled: () => typeof LolData === "undefined" ? null : LolData[getter](),
      writeEnabled: async enabled => {
        const ctx = id === "augments" ? requireBinding() : null;
        if (ctx && augmentSync) await augmentSync;
        const previous = LolData[getter]();
        LolData[setter](enabled); await AppStorage.flush();
        if (ctx) {
          // Any later change to the key, even to the same value, is confirmed by
          // someone else and must not be overwritten by the rollback.
          let superseded = false;
          const dispose = storageSubscription(key, () => { superseded = true; });
          try { await ctx.invoke("set_augment_overlay_enabled", { enabled: LolData[getter]() }); }
          catch (error) {
            // A storage change alone does not confirm the native write.
            if (!superseded) { LolData[setter](previous); await AppStorage.flush(); }
            throw error;
          } finally { dispose(); }
        }
        return LolData[getter]();
      },
      subscribe: callback => storageSubscription(key, callback), renderDetails: details,
    };
    metadata.set(def, { captionId, captionKey }); define(def);
  }
  builtin("items", "overlay.panel.items", "itemsDescription", "item-progress-toggle", "getItemProgressEnabled", "setItemProgressEnabled", "itemProgress_v1", itemDetails, "item-progress-preview-caption", "settings.preview.items");
  builtin("skills", "overlay.panel.skills", "skillsDescription", "skills-toggle", "getSkillsEnabled", "setSkillsEnabled", "skills_v1", target => holdRow(target, "skills", "overlay.panel.skills"), "skills-preview-caption", "settings.preview.skills");
  builtin("itemdiff", "overlay.panel.itemdiff", "itemdiffDescription", "itemdiff-toggle", "getItemDiffEnabled", "setItemDiffEnabled", "itemdiff_v1", target => holdRow(target, "itemdiff", "overlay.panel.itemdiff"), "itemdiff-preview-caption", "settings.preview.itemdiff");
  builtin("timers", "overlay.panel.timers", "timersDescription", "timers-toggle", "getTimersEnabled", "setTimersEnabled", "timers_v1", target => {
    target.appendChild(button("minimap-mode", "minimap.open")); holdRow(target, "timers", "overlay.panel.timers");
  }, "timers-preview-caption", "settings.preview.timers");
  builtin("inhibitors", "overlay.panel.inhibitors", "inhibitorsDescription", "inhibitors-toggle", "getInhibitorsEnabled", "setInhibitorsEnabled", "inhibitors_v1", target => {
    target.appendChild(text("p", "overlay.inhibitors.limitations", "settings-hint"));
    holdRow(target, "inhibitors", "overlay.panel.inhibitors");
  }, "inhibitors-preview-caption", PREFIX + "inhibitorsIllustration");
  builtin("augments", "overlay.panel.mayhem", "augmentsDescription", "mayhem-toggle", "getMayhemEnabled", "setMayhemEnabled", "mayhemTier_v1", target => target.appendChild(status("mayhem-status")), "mayhem-preview-caption", "settings.preview.augments");
  const loading = {
    id: "loadscreen", titleKey: "settings.loadscreen", descriptionKey: PREFIX + "loadscreenDescription", toggleId: "ls-toggle",
    renderPreview: (target, helpers) => illustration("loadscreen", target, helpers),
    renderDetails: loadingDetails, readEnabled: () => loadscreenEnabled,
    writeEnabled: async enabled => {
      const ctx = requireBinding(); ++loadscreenHydration;
      await ctx.invoke("set_loadscreen_enabled", { enable: enabled }); loadscreenEnabled = enabled; return enabled;
    },
  };
  metadata.set(loading, { captionId: "ls-preview-caption", captionKey: "settings.preview.loading" }); define(loading);
  const jungle = {
    id: "jungler", titleKey: "jungle.settings.title", descriptionKey: PREFIX + "junglerDescription", toggleId: "jungle-enabled",
    renderPreview: (target, helpers) => illustration("jungler", target, helpers), renderDetails: jungleDetails,
    readEnabled: () => {
      const value = window.jungleTracker?.get()?.config.enabled;
      return typeof value === "boolean" ? value : null;
    },
    writeEnabled: async enabled => {
      await window.jungleTracker.setConfig({ enabled });
      const value = window.jungleTracker.get()?.config.enabled;
      if (typeof value !== "boolean") throw new TypeError("Invalid jungle config confirmation");
      return value;
    },
    subscribe: callback => window.jungleTracker?.onChange(callback) || (() => {}),
  };
  metadata.set(jungle, { external: true, captionId: "jungle-preview-caption", captionKey: PREFIX + "junglerIllustration" }); define(jungle);
  builtin("wards", "overlay.panel.wards", "wardsDescription", "wards-toggle", "getWardsEnabled", "setWardsEnabled", "wards_v1", target => {
    target.append(text("p", "overlay.wards.hint", "settings-hint"), text("p", "overlay.wards.limitations", "settings-hint"));
    holdRow(target, "wards", "overlay.panel.wards");
  }, "wards-preview-caption", PREFIX + "wardsIllustration");
  const aramHeal = {
    id: "aram-heal", titleKey: "overlay.panel.aramHeal", descriptionKey: PREFIX + "relicDescription", toggleId: "relic-enabled",
    renderPreview: (target, helpers) => illustration("aram-heal", target, helpers),
    // No second hold pair: the numbers use the timers hold.
    renderDetails: target => {
      const calibrate = button("relic-open-minimap", "relic.calibrate");
      calibrate.disabled = true;
      target.append(text("p", "relic.assumption", "settings-hint"), text("p", "relic.holdHint", "settings-hint"), calibrate, status("relic-status"));
    },
    readEnabled: relicEnabled,
    writeEnabled: async enabled => {
      const snapshot = await requireBinding().invoke("set_relic_tracker_enabled", { enabled });
      if (!validRelicSnapshot(snapshot)) throw new TypeError("Invalid relic tracker snapshot");
      acceptRelic(snapshot);
      return relicEnabled();
    },
    // Listener first, then getter, both through the same accept function. The
    // disposer belongs to the bind context (rebind or pagehide); late replies stay silent.
    subscribe: callback => {
      const ctx = requireBinding();
      let active = true;
      const disposers = [];
      const keep = dispose => { if (typeof dispose !== "function") return; if (active) disposers.push(dispose); else dispose(); };
      const deliver = snapshot => { if (active && acceptRelic(snapshot)) callback(); };
      Promise.resolve(ctx.listen("relic-timers", event => deliver(event?.payload))).then(dispose => {
        keep(dispose);
        return active ? ctx.invoke("get_relic_timers_snapshot") : null;
      }).then(snapshot => { if (snapshot !== null) deliver(snapshot); }).catch(error => { if (active) report(error); });
      // Live ticks only refresh the status text (TTL expiry) and leave the state untouched.
      Promise.resolve(ctx.listen("live", () => { if (active) paintRelicStatus(); })).then(keep).catch(error => { if (active) report(error); });
      return () => { active = false; for (const dispose of disposers.splice(0)) dispose(); };
    },
  };
  metadata.set(aramHeal, { captionId: "relic-preview-caption", captionKey: PREFIX + "relicIllustration", switchKey: "relic.enable",
    hint: { id: "relic-enabled-hint", key: "relic.enableHint" } });
  define(aramHeal);
  // Static jungle route card. The frontend owns the jungleRoute_v1 opt-in, which is
  // off by default. The card never calls the provider (no fetch or live data on
  // mount, preview or read). The overlay sees the new value only after the confirmed
  // app-storage-changed event that follows the SQLite commit (flush).
  const jungleRouteCard = {
    id: "jungle-route", titleKey: "jungleRoute.title", descriptionKey: "jungleRoute.description", toggleId: "jungle-route-toggle",
    renderPreview: (target, helpers) => illustration("jungle-route", target, helpers),
    renderDetails: target => holdRow(target, "jungle-route", "jungleRoute.title"),
    readEnabled: () => typeof LolData === "undefined" ? null : LolData.getJungleRouteEnabled(),
    writeEnabled: async enabled => {
      LolData.setJungleRouteEnabled(enabled); await AppStorage.flush();
      return LolData.getJungleRouteEnabled();
    },
    subscribe: callback => storageSubscription("jungleRoute_v1", callback),
  };
  metadata.set(jungleRouteCard, { captionId: "jungle-route-preview-caption", captionKey: "settings.preview.jungleRoute" });
  define(jungleRouteCard);
  window.OverlayCards = Object.freeze({ define, mount, bind, refresh, list: () => definitions.slice() });
})();
