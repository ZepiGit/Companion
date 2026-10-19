// T1.1: structure only until the settings owner explicitly calls mount(), then bind().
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
  // Heilrelikt-Opt-in gehört dem Backend (relicTracker_v1, backend-owned).
  // Bestätigt ist nur ein gültiger Snapshot; bis dahin bleibt der Schalter Unknown.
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
  // Eine Annahmefunktion für Event, Getter und Setterantwort: nur eine größere
  // Revision ersetzt den Stand, eine ältere Antwort rollt nichts zurück.
  function acceptRelic(s) {
    if (!validRelicSnapshot(s) || s.revision <= relic.highwater) return false;
    relic.highwater = s.revision; relic.snapshot = s;
    paintRelicStatus();
    return true;
  }
  function relicEnabled() {
    return relic.snapshot ? relic.snapshot.status !== "off" : null;
  }
  // Status + übersetzte Ursache; technische Reasoncodes werden nie roh gezeigt.
  // Schreibt weder checked noch disabled (das bleibt paintCard vorbehalten).
  // Kein eigener Timer (Kartenmodul bleibt timerfrei): neu gemalt wird bei
  // jedem Relic-/Live-Ereignis, Refresh und Sprachwechsel.
  function paintRelicStatus() {
    const target = host?.querySelector("#relic-status");
    if (!target) return;
    const s = relic.snapshot;
    if (!s) { target.textContent = t(PREFIX + "unknown"); return; }
    let reason = s.reason === null ? null : `relic.reason.${RELIC_REASONS[s.reason] || "unknown"}`;
    if (s.status === "tracking") {
      // Nach lokaler TTL nur der Statustext „abgelaufen“; der Opt-in bleibt.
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
  function illustration(kind, target, helpers) {
    const shapes = [];
    const shape = (tag, attrs) => shapes.push({ tag, attrs });
    const rect = (x, y, width, height, cls = "preview-line") => shape("rect", { x, y, width, height, class: cls });
    const line = (x1, y1, x2, y2, cls = "preview-line") => shape("line", { x1, y1, x2, y2, class: cls });
    const circle = (cx, cy, r, cls = "preview-line") => shape("circle", { cx, cy, r, class: cls });
    const labels = [];
    const label = (x, y, value, cls = "preview-text", key = null, anchor = "start") => {
      shape("text", { x, y, class: cls, "text-anchor": anchor });
      labels.push({ index: shapes.length - 1, value, key });
    };
    if (kind === "items") {
      rect(24, 24, 232, 72); rect(36, 36, 28, 28, "preview-outline");
      rect(76, 36, 108, 1, "preview-muted-fill"); rect(76, 43, 76, 1, "preview-muted-fill");
      label(244, 43, "842 g", "preview-text", null, "end");
      rect(76, 54, 168, 6); rect(76, 54, 100.8, 6, "preview-accent-fill");
      for (const x of [76, 104, 132]) rect(x, 74, 18, 18);
    } else if (kind === "skills") {
      rect(52, 24, 176, 72);
      ["Q", "W", "E", "R"].forEach((value, i) => {
        const x = 68 + i * 36;
        rect(x, 42, 28, 28, value === "E" ? "preview-accent" : "preview-outline");
        label(x + 14, 61, value, "preview-text", null, "middle");
      });
      rect(150, 78, 8, 3, "preview-accent-fill");
    } else if (kind === "itemdiff") {
      rect(20, 28, 240, 64);
      label(64, 45, "", "preview-muted-text", "settings.preview.team", "middle");
      label(140, 45, "", "preview-muted-text", "settings.preview.team", "middle");
      ["12.4k", "10.1k", "+2.3k"].forEach((value, i) => label(64 + i * 76, 67, value, "preview-text", null, "middle"));
      rect(36, 76, 56, 3, "preview-muted-fill"); rect(118, 76, 44, 3, "preview-muted-fill");
      rect(194, 76, 44, 2, "preview-accent-fill");
    } else if (kind === "timers") {
      const keys = ["dragon", "baron", null];
      ["1:24", "3:10", "0:18"].forEach((value, i) => {
        const y = 30 + i * 26;
        if (i === 2) circle(29, y + 5, 6, "preview-outline");
        else rect(23, y - 1, 12, 12, "preview-outline");
        if (keys[i]) label(46, y + 9, "", "preview-muted-text", `settings.preview.${keys[i]}`);
        line(20, y + 17, 260, y + 17);
        label(254, y + 9, value, i === 2 ? "preview-accent-text" : "preview-text", null, "end");
      });
    } else if (kind === "inhibitors") {
      // Schematische Minimap, je Basis drei Inhibitor-Quadrate; ein zerstörter
      // Mid-Inhibitor (Akzent, unter 30 s) und ein Top-Inhibitor mit Restzeit.
      rect(70, 14, 140, 92);
      for (const [x, y] of [[78, 74], [90, 80], [96, 92]]) rect(x, y, 6, 6, x === 90 ? "preview-accent" : "preview-outline");
      for (const [x, y] of [[178, 22], [184, 34], [196, 40]]) rect(x, y, 6, 6, x === 178 ? "preview-line" : "preview-outline");
      label(93, 72, "0:28", "preview-accent-text", null, "middle");
      label(170, 28, "4:12", "preview-text", null, "end");
    } else if (kind === "augments") {
      ["S", "S", "A"].forEach((tier, i) => {
        const x = 34 + i * 76;
        rect(x, 44, 60, 54); rect(x + 16, 20, 28, 18, `preview-tier-${tier.toLowerCase()}-outline`);
        label(x + 30, 33, tier, `preview-tier-${tier.toLowerCase()}`, null, "middle");
        line(x + 10, 64, x + 50, 64); line(x + 10, 76, x + 42, 76);
      });
    } else if (kind === "loadscreen") {
      for (const start of [16, 148]) for (let i = 0; i < 5; i++) {
        const x = start + i * 24;
        rect(x, 28, 20, 64); circle(x + 10, 42, 6, "preview-outline");
        line(x + 4, 64, x + 16, 64, "preview-outline"); line(x + 4, 75, x + 13, 75, "preview-outline");
      }
      shape("path", { d: "M16 36V28H24 M28 28H36V36 M16 84V92H24 M28 92H36V84", class: "preview-accent" });
      line(16, 104, 264, 104); line(16, 104, 62, 104, "preview-accent");
    } else if (kind === "wards") {
      // Neutrale Beispielzeilen ohne echte Spielernamen: Portraitfläche links,
      // Kontrollaugen-Zelle rechts mit illustrativen Zählwerten 0/1/2.
      [0, 1, 2].forEach((value, i) => {
        const y = 28 + i * 28;
        rect(36, y, 32, 24, "preview-outline");
        rect(96, y, 24, 24);
        label(116, y + 20, String(value), "preview-text", null, "end");
      });
    } else if (kind === "aram-heal") {
      // Minimapartiger Rahmen, vier neutrale Reliktpunkte, zwei Beispielzeiten.
      rect(70, 14, 140, 92);
      for (const [cx, cy] of [[96, 82], [120, 64], [152, 48], [178, 31]]) circle(cx, cy, 3, "preview-outline");
      label(96, 100, "1:33", "preview-text", null, "middle");
      label(178, 25, "29", "preview-accent-text", null, "middle");
    } else if (kind === "jungle-route") {
      // Statisches Schema: Minimaprahmen, zwei Verbindungen und drei nummerierte
      // Kreise (erster im Terminal-Akzent, weitere neutral). Keine Uhr, Quelle,
      // Prozent- oder Erledigt-Werte.
      rect(70, 14, 140, 92);
      const points = [[104, 80], [138, 62], [118, 34]];
      line(...points[0], ...points[1]); line(...points[1], ...points[2]);
      points.forEach(([cx, cy], i) => {
        shape("circle", { cx, cy, r: 9, class: i === 0 ? "preview-accent" : "preview-outline" });
        label(cx, cy + 4, String(i + 1), "preview-text", null, "middle");
      });
    } else if (kind === "jungler") {
      rect(20, 16, 88, 88);
      shape("path", { d: "M24 96L100 24 M28 36L84 92 M30 28L96 84", class: "preview-line" });
      for (const [x, y] of [[58, 48], [74, 48], [74, 64]]) shape("rect", { x, y, width: 12, height: 12, class: "preview-outline", "stroke-dasharray": "3 4" });
      rect(132, 76, 36, 12, "preview-outline");
      circle(55, 72, 4, "preview-accent-fill");
      rect(132, 39, 108, 2, "preview-muted-fill"); rect(132, 59, 76, 2, "preview-muted-fill");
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

  // L-13 (DECISION-LOG.md:38), spec-fullscreen.md:5-10: eigene Fenster,
  // kein nativer League-Renderer. L-19: Infoartefakt, daher weder Definition
  // im Modulcount/Preflight noch eigener Opt-in oder Holdzustand.
  function mountFullscreenInfo(grid) {
    if (fullscreenInfo) return;
    fullscreenInfo = node("section", "card overlay-card", "overlay-card-fullscreen");
    fullscreenInfo.dataset.overlayCard = "fullscreen";
    fullscreenInfo.dataset.overlayInfo = "true";
    fullscreenInfo.setAttribute("aria-labelledby", "overlay-card-fullscreen-title");
    const figure = node("figure", "settings-preview");
    figure.setAttribute("aria-labelledby", "fullscreen-preview-caption");
    const svg = svgEl("0 0 280 120", [
      { tag: "rect", attrs: { x: 24, y: 12, width: 232, height: 84, class: "preview-outline" } },
      { tag: "line", attrs: { x1: 140, y1: 96, x2: 140, y2: 108, class: "preview-line" } },
      { tag: "line", attrs: { x1: 104, y1: 108, x2: 176, y2: 108, class: "preview-line" } },
      { tag: "rect", attrs: { x: 44, y: 28, width: 192, height: 52, class: "preview-line" } },
      { tag: "rect", attrs: { x: 164, y: 20, width: 80, height: 36, class: "preview-accent" } },
      { tag: "line", attrs: { x1: 164, y1: 30, x2: 244, y2: 30, class: "preview-accent" } },
    ]);
    svg.setAttribute("focusable", "false");
    const caption = node("figcaption", "", "fullscreen-preview-caption");
    caption.append(text("span", "settings.preview.illustrative"), document.createTextNode(" — "), text("span", "fullscreen.preview"));
    figure.append(svg, caption);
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
      // Auch vor Zustellung des Observers ist allein der Mainbutton maßgeblich.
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
    // Einwilligungshinweis sichtbar außerhalb der verborgenen Details.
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
        // Ein Remote-Update während des Schreibens ist bestätigt, auch wenn der
        // eigene Schreibversuch scheitert. Fehlerhinweis bleibt davon getrennt.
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
        // Ein entsorgter Owner bestätigt nichts; disposeBinding() hat die
        // Rehydration des Nachfolgers bereits angestoßen.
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
    // Nicht gestartete Arbeit gehört dem alten Kontext und darf die Hydration
    // des unmittelbar folgenden bind() nicht durch globale Latches sperren.
    if (!binding.monitoringStarted) monitoringSignature = null;
    loadscreenHydration++; loadscreenRequest = null;
    // Ein laufender Live-Write des alten Owners lässt die Werte unbestätigt.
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
    // Kalibrier-Proxy der Heilkarte: dieselbe Move-Aktion wie minimap-mode.
    // Ist Move schon an, bleibt das vorhandene Werkzeug einfach sichtbar.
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
          // Jede spätere Änderung des Schlüssels (auch auf denselben Wert) ist
          // fremd bestätigt und darf durch den Rollback nicht überschrieben werden.
          let superseded = false;
          const dispose = storageSubscription(key, () => { superseded = true; });
          try { await ctx.invoke("set_augment_overlay_enabled", { enabled: LolData[getter]() }); }
          catch (error) {
            // Die Speicheränderung allein bestätigt noch keine native Aufnahme.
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
    // Kein zweites Holdpaar: die Zahlen nutzen den timers-Hold.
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
    // Listener zuerst, dann Getter; dieselbe Annahmefunktion. Der Disposer
    // gehört dem Bind-Kontext (Wiederbind/Pagehide), späte Antworten bleiben stumm.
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
      // Live-Takt nur für den Statustext (TTL-Ablauf), ohne Zustand zu ändern.
      Promise.resolve(ctx.listen("live", () => { if (active) paintRelicStatus(); })).then(keep).catch(error => { if (active) report(error); });
      return () => { active = false; for (const dispose of disposers.splice(0)) dispose(); };
    },
  };
  metadata.set(aramHeal, { captionId: "relic-preview-caption", captionKey: PREFIX + "relicIllustration", switchKey: "relic.enable",
    hint: { id: "relic-enabled-hint", key: "relic.enableHint" } });
  define(aramHeal);
  // Eigene statische Jungle-Route (T3.5). Frontend-owned Opt-in jungleRoute_v1,
  // Default aus; die Karte selbst ruft nie den Provider (kein Fetch/Live beim
  // Mount/Preview/Lesen). Das Overlay sieht den neuen Wert erst über das
  // bestätigte app-storage-changed nach dem SQLite-Commit (flush).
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
  metadata.set(jungleRouteCard, { captionId: "jungle-route-preview-caption", captionKey: "jungleRoute.static" });
  define(jungleRouteCard);
  window.OverlayCards = Object.freeze({ define, mount, bind, refresh, list: () => definitions.slice() });
})();
