// Snapshot consumer: the backend owns the selection state. The client keeps an
// open offer apart from fresh visible evidence and clears nothing on alt-tab.
(function () {
  "use strict";
  const integer = value => Number.isSafeInteger(value) && value >= 0;
  const finite = Number.isFinite;
  const rect = r => r && [r.x, r.y, r.width, r.height].every(finite) && r.width > 0 && r.height > 0;
  const tiers = ["S", "A", "B", "C", "D"];
  const mode = value => ({ arena: "arena", mayhem: "mayhem", "aram-mayhem": "mayhem" })[String(value || "").toLowerCase()] || null;
  const patch = value => typeof value === "string" ? value.match(/^(\d+\.\d+)(?:\.|$)/)?.[1] || null : null;
  function sourceMatches(value, context, now = Date.now() / 1000) {
    if (!value || !context || value.metadataSchema !== 3 || (value.provider || value.source) !== "blitz.gg"
        || value.status !== "available" || !mode(value.mode) || mode(value.mode) !== mode(context.mode)
        || value.applicability !== "base-only" || value.modeVariant !== null || value.sourceVariant !== null) return false;
    // The provider population is rated per champion and mode, or per mode alone.
    // An unknown or named game variant is not an invented source filter.
    const champion = ["champion", "champion-base-only"].includes(value.scope);
    const population = champion
      ? value.sourcePopulation === "champion-mode" && integer(context.championId) && context.championId > 0 && value.championId === context.championId
      : value.scope === "mode" && value.sourcePopulation === "mode" && value.championId === null;
    const sourcePatch = patch(value.sourcePatch);
    const livePatch = context.gamePatch;
    const scale = Array.isArray(value.scale) ? value.scale.join("/") : value.scale;
    const generated = value.sourceGeneratedAtUnixSeconds, retrieved = value.retrievedAtUnixSeconds, evaluated = value.evaluatedAtUnixSeconds;
    const query = mode(value.mode) === "arena" ? "arena" : "aram_mayhem";
    const sourceUrl = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/" + query
      + (champion ? `_champion?champion_id=${value.championId}` : "_augments");
    return !!(population && sourcePatch && (!livePatch || patch(livePatch) === sourcePatch) && scale === tiers.join("/")
      && typeof value.dataVersion === "string" && value.dataVersion.length > 0
      && value.sourceUrl === sourceUrl
      && [generated, retrieved, evaluated, value.ttlSeconds, value.sourceMaxAgeSeconds].every(integer)
      && finite(now) && generated <= retrieved && retrieved <= evaluated && evaluated <= now
      && value.ttlSeconds > 0 && value.ttlSeconds <= 3600 && now - retrieved < value.ttlSeconds
      && value.sourceMaxAgeSeconds > 0 && value.sourceMaxAgeSeconds <= 172800 && now - generated < value.sourceMaxAgeSeconds);
  }
  function tierLabel(entry, source, context, now) {
    return sourceMatches(source, context, now) && integer(entry?.id) && entry.id > 0
      && (!entry.provider || entry.provider === "blitz.gg") && tiers.includes(entry.tier) ? entry.tier : "–";
  }
  const round2 = value => Math.round(value * 100) / 100;
  const clamp = (value, min, max) => Math.min(max, Math.max(min, value));
  // Blitz Legacy scales its selection plate with the client resolution
  // (blitz-overlay.dll RVA 0xA4DB0–0xA4E33). The League UI scale cannot be read
  // without a new data source, so uiScale = 1.0.
  const RESOLUTION_W = 3840, RESOLUTION_H = 2400;
  // Blitz anchors to Augment_Desc. Companion has no game UI node, so the bottom of
  // the description is estimated at 85 % of the card (between 80 % and 90 %), based on
  // a title band measured at 38–62 % of the card.
  const DESC_BOTTOM_FRACTION = 0.85;
  // Blitz' measured 'Tier' text height is about 70 % of the em box.
  const TEXT_HEIGHT_FRACTION = 0.7;
  const ICON_RATIO = 50;                       // RVA 0x3AFA5–0x3B063
  const PADDING_RATIO = 0.7, GAP_RATIO = 0.5;  // RVA 0x3BD95–0x3BE11
  const MIN_TEXT_CSS = 10;                     // Legibility floor in CSS px
  function scaleMetrics(geometry, origin) {
    const client = geometry?.gameClientRectPx;
    if (!rect(client) || !origin || ![origin.x, origin.y, origin.scale].every(finite) || origin.scale <= 0) return null;
    // Blitz works in backbuffer pixels, while the overlay draws CSS px =
    // physical px / origin.scale. Divide once here, never twice.
    const resolutionScale = clamp(0.5 * (client.width / RESOLUTION_W + client.height / RESOLUTION_H), 0.4, 1.0);
    const icon = round2(Math.trunc(ICON_RATIO * resolutionScale) / origin.scale);
    const tierFont = icon;
    const textHeight = round2(TEXT_HEIGHT_FRACTION * tierFont);
    const padding = round2(PADDING_RATIO * textHeight);
    const gap = round2(GAP_RATIO * textHeight);
    const contextFont = round2(Math.max(textHeight / 2, MIN_TEXT_CSS));
    const contextLine = round2(contextFont * 14 / 12);
    const sourceFont = round2(Math.max(textHeight * 11 / 24, MIN_TEXT_CSS));
    const sourceLine = round2(sourceFont * 12 / 11);
    // border-box: the 2 px tier edge on the left and the 1 px border on the right sit
    // inside the box but use width, or the icon field would be clipped.
    const minWidth = round2(icon + 2 * padding + 3);
    // 65 is the minimum copy width of the old 164-wide plate at 12 px
    // (112 − 28 icon − 12 padding − 7 gap). It scales with the context font.
    const compactThreshold = round2(minWidth + gap + 65 * contextFont / 12);
    return { resolutionScale, icon, tierFont, textHeight, padding, gap,
      contextFont, contextLine, sourceFont, sourceLine, minWidth, compactThreshold };
  }
  function cardAnchor(snapshot, choice, origin) {
    const g = snapshot?.geometry, r = choice?.cardRectPx;
    if (!g || !rect(g.gameClientRectPx) || !rect(r) || !origin || ![origin.x, origin.y, origin.scale].every(finite) || origin.scale <= 0 || !(g.captureWidthPx > 0) || !(g.captureHeightPx > 0)) return null;
    const client = g.gameClientRectPx;
    return {
      left: (client.x + (r.x + r.width / 2) * client.width / g.captureWidthPx - origin.x) / origin.scale,
      top: (client.y + r.y * client.height / g.captureHeightPx - origin.y) / origin.scale,
    };
  }
  function badgeLayout(snapshot, choice, origin, viewport) {
    const anchor = cardAnchor(snapshot, choice, origin);
    const geometry = snapshot?.geometry, r = choice?.cardRectPx;
    if (!anchor || !geometry || !r || !viewport || ![viewport.width, viewport.height].every(finite)) return null;
    const metrics = scaleMetrics(geometry, origin);
    if (!metrics) return null;
    const client = geometry.gameClientRectPx;
    const cardWidth = r.width * client.width / geometry.captureWidthPx / origin.scale;
    const cardHeight = r.height * client.height / geometry.captureHeightPx / origin.scale;
    // The card and the visible viewport share the same CSS pixels. The margin stays 8.
    const first = Math.max(8, anchor.left - cardWidth / 2 + 8);
    const last = Math.min(viewport.width - 8, anchor.left + cardWidth / 2 - 8);
    const maxWidth = round2(last - first);
    if (maxWidth < metrics.minWidth) return null;
    const compact = maxWidth < metrics.compactThreshold;
    const content = compact ? metrics.icon
      : Math.max(metrics.icon, round2(metrics.contextLine + metrics.sourceLine));
    // border-box: the 1 px top and bottom border sits inside the box but uses space.
    // Without it the drawn plate would be 2 px taller than height.
    const height = round2(content + 2 * metrics.padding + 2);
    // Blitz Legacy anchors to the bottom edge of the description rectangle (20 % of
    // the plate height above it, 80 % below). Companion derives that edge from the
    // measured card rect, never from a game UI node.
    const descBottom = anchor.top + DESC_BOTTOM_FRACTION * cardHeight;
    const clientTop = (client.y - origin.y) / origin.scale;
    const clientBottom = (client.y + client.height - origin.y) / origin.scale;
    const highestTop = Math.max(8, clientTop + 8);
    const lowestTop = Math.min(viewport.height, clientBottom) - 8 - height;
    if (lowestTop < highestTop) return null;
    const top = round2(Math.min(lowestTop, Math.max(highestTop, descBottom - 0.2 * height)));
    // At the symmetric description center the clamp does nothing. It only keeps a
    // narrow or wide viewport from pushing the plate out of the card.
    const left = round2(Math.min(last - maxWidth / 2, Math.max(first + maxWidth / 2, anchor.left)));
    return { left, top, maxWidth, height, compact, metrics };
  }
  // A pick rate exists only for Blitz's populated Arena champion population.
  // The other source, freshness and identity guards already live in the
  // ratingLabel callback.
  function pickRateOf(snapshot, rating) {
    return snapshot?.mode === "arena" && rating?.mode === "arena" && rating.scope === "champion"
      && rating.sourcePopulation === "champion-mode" && rating.provider === "blitz.gg"
      && Number.isFinite(rating.pickRate) && rating.pickRate >= 0 && rating.pickRate <= 1
      ? rating.pickRate : null;
  }
  const neutralColor = "var(--fg, var(--text))";
  function pickRateColor(tierId) {
    // Legacy Blitz colors only the pick-rate value, by the numeric source tier ID.
    // Letter labels are not a color cue.
    if (!Number.isInteger(tierId)) return neutralColor;
    if (tierId === 1 || tierId === 2) return "#24E8CC";
    if (tierId === 3) return "#BCC1C5";
    if (tierId === 4 || tierId === 5) return "#FC5C5C";
    return neutralColor;
  }
  function renderBadge(snapshot, choice, options) {
    const opts = options || {};
    // The consumer's validated label is the only rating source. Without a valid
    // S/A/B/C/D, no DOM is created and no placeholder is rendered.
    if (typeof opts.ratingLabel !== "function") return null;
    const label = opts.ratingLabel(choice);
    if (!tiers.includes(label)) return null;
    // Contract is HTMLElement|null: a foreign label provider must never throw without a rating.
    const rating = choice?.rating;
    if (!rating) return null;
    const layout = badgeLayout(snapshot, choice, opts.origin, opts.viewport);
    if (!layout) return null;
    const t = typeof opts.t === "function" ? opts.t
      : typeof I18N !== "undefined" && typeof I18N.t === "function" ? key => I18N.t(key) : key => key;
    const champion = typeof snapshot.championName === "string" ? snapshot.championName.trim() : "";
    const scope = rating.scope === "mode" ? t("overlay.augments.badgeGeneral")
      : champion ? t("overlay.augments.badgeForChampion").replace("{champion}", champion)
        : t("overlay.augments.badgeChampion");
    const pickRate = pickRateOf(snapshot, rating);

    const badge = el("div", "aug-badge" + (layout.compact ? " aug-badge--compact" : ""));
    badge.dataset.slot = String(choice.slot);
    badge.dataset.tier = label;
    badge.dataset.mode = snapshot.mode;
    const m = layout.metrics;
    badge.style.left = `${layout.left}px`;
    badge.style.top = `${layout.top}px`;
    badge.style.maxWidth = `${layout.maxWidth}px`;
    badge.style.setProperty("--aug-icon", `${m.icon}px`);
    badge.style.setProperty("--aug-tier-font", `${m.tierFont}px`);
    badge.style.setProperty("--aug-pad", `${m.padding}px`);
    badge.style.setProperty("--aug-gap", `${m.gap}px`);
    badge.style.setProperty("--aug-context-font", `${m.contextFont}px`);
    badge.style.setProperty("--aug-context-line", `${m.contextLine}px`);
    badge.style.setProperty("--aug-source-font", `${m.sourceFont}px`);
    badge.style.setProperty("--aug-source-line", `${m.sourceLine}px`);
    badge.appendChild(el("span", `aug-badge-tier tier-badge t-${label}`, label));
    // Source and freshness details stay in the live window. Compact hides the text
    // lines through CSS, so it stays tier-only.
    const copy = el("span", "aug-badge-copy");
    if (pickRate === null) {
      copy.appendChild(el("span", "aug-badge-context", scope));
      copy.appendChild(el("span", "aug-badge-source", "Blitz"));
    } else {
      copy.appendChild(el("span", "aug-badge-context", `Blitz · ${scope}`));
      const row = el("span", "aug-badge-source aug-badge-pick-rate");
      row.style.setProperty("color", neutralColor);
      row.appendChild(el("span", "aug-badge-pick-rate-label", `${t("overlay.augments.pickRate")} `));
      const value = el("span", "aug-badge-pick-rate-value", `${(pickRate * 100).toFixed(2)}%`);
      value.style.setProperty("color", pickRateColor(rating.tierId));
      row.appendChild(value);
      copy.appendChild(row);
    }
    badge.appendChild(copy);
    return badge;
  }
  function create(options = {}) {
    const now = options.now || (() => performance.now());
    const wallNow = options.wallNow || (() => Date.now() / 1000);
    const schedule = options.schedule || ((callback, delay) => setTimeout(callback, delay));
    const cancel = options.cancel || clearTimeout;
    let current = null, deadline = 0, visibilityDeadline = 0, timer = null, disposed = false;
    let generation = -1, revision = -1, unlisten = null, connecting = false;
    let enabled = options.enabled !== false, blockedGeneration = -1;
    const listeners = new Set();
    function open() { return !disposed && current && ["pending_visible", "pending_hidden"].includes(current.phase); }
    function overlayVisible() {
      return !!(open() && now() < deadline && now() < visibilityDeadline && current.phase === "pending_visible" && current.dialogVisibility === "visible" && current.gameForeground === true && current.gameMinimized === false && rect(current.geometry?.gameClientRectPx));
    }
    function emit() { for (const fn of listeners) fn(current); }
    function obscure(reason) {
      if (open()) current = { ...current, phase: "pending_hidden", dialogVisibility: "unknown", geometry: null,
        choices: current.choices.map(choice => ({ ...choice, cardRectPx: null })), uncertaintyReason: reason };
    }
    function expire() {
      timer = null;
      if (now() >= deadline || now() >= visibilityDeadline) obscure("transport_evidence_expired");
      emit();
    }
    function accept(value, transportAge = 0) {
      if (disposed || !value || value.schemaVersion !== 1 || !integer(value.generation) || !integer(value.revision)) return false;
      if (value.generation <= blockedGeneration) return false;
      if (value.generation < generation || (value.generation === generation && value.revision <= revision)) return false;
      if (!enabled) {
        // A new stream can arrive before the master event. Record its revision, but
        // buffer no cards and do not lock the generation. Only a real session end
        // raises the off barrier.
        generation = value.generation; revision = value.revision;
        if (value.phase === "idle" && value.matchSessionId === null) blockedGeneration = Math.max(blockedGeneration, generation);
        return false;
      }
      const sameGeneration = value.generation === generation;
      generation = value.generation; revision = value.revision;
      if (timer !== null) cancel(timer);
      timer = null;
      const ttl = Math.min(value.evidenceTtlMs ?? 1200, 1200);
      let valid = ["mayhem", "arena"].includes(value.mode) && (value.modeVariant === null || (typeof value.modeVariant === "string" && value.modeVariant.length > 0)) && typeof value.offerId === "string" && value.offerId.length > 0 && typeof value.matchSessionId === "string" && value.matchSessionId.length > 0 && Number.isSafeInteger(value.championId) && value.championId > 0;
      if (sameGeneration && current?.matchSessionId && ["pending_visible", "pending_hidden"].includes(value.phase)) {
        valid = valid && ["matchSessionId", "championId", "mode", "modeVariant"].every(key => value[key] === current[key]);
      }
      valid = valid && integer(value.freshnessAgeMs) && finite(ttl) && ttl > 0 && finite(transportAge) && transportAge >= 0;
      valid = valid && Array.isArray(value.choices) && value.choices.length === 3 && value.choices.every((c, i) => c && c.slot === i && typeof c.key === "string" && typeof c.localizedName === "string" && c.localizedName.length > 0 && finite(c.identityConfidence) && c.identityConfidence >= 0 && c.identityConfidence <= 1);
      valid = valid && ((value.phase === "pending_visible" && value.dialogVisibility === "visible") || (value.phase === "pending_hidden" && ["hidden", "unknown"].includes(value.dialogVisibility)));
      if (valid && value.phase === "pending_visible") {
        const g = value.geometry;
        valid = !!g && g.coordinateSpace === "capture_px" && rect(g.gameClientRectPx) && finite(g.captureWidthPx) && g.captureWidthPx > 0 && finite(g.captureHeightPx) && g.captureHeightPx > 0 && integer(value.visibilityAgeMs) && integer(value.identityAgeMs);
        valid = valid && value.choices.every((c, i, choices) => {
          const r = c.cardRectPx;
          return rect(r) && r.x >= 0 && r.y >= 0 && r.x + r.width <= g.captureWidthPx && r.y + r.height <= g.captureHeightPx && (!i || choices[i - 1].cardRectPx.x + choices[i - 1].cardRectPx.width <= r.x);
        });
      }
      deadline = valid ? now() + Math.max(0, ttl - value.freshnessAgeMs - transportAge) : 0;
      visibilityDeadline = valid && integer(value.visibilityAgeMs) && integer(value.identityAgeMs) ? now() + Math.max(0, ttl - Math.max(value.visibilityAgeMs, value.identityAgeMs) - transportAge) : 0;
      current = valid ? JSON.parse(JSON.stringify(value)) : {
        schemaVersion: 1, generation, revision,
        phase: ["idle", "resolved", "unknown"].includes(value.phase) ? value.phase : "unknown",
        dialogVisibility: "unknown", choices: [], geometry: null,
        uncertaintyReason: value.uncertaintyReason || "invalid_snapshot",
      };
      if (valid && (deadline <= now() || (current.phase === "pending_visible" && visibilityDeadline <= now()))) obscure("transport_evidence_expired");
      emit();
      if (overlayVisible()) timer = schedule(expire, Math.min(deadline, visibilityDeadline) - now());
      return true;
    }
    async function connect(subscribe, loadSnapshot) {
      if (unlisten || disposed || connecting) return;
      connecting = true;
      try {
        const stop = await subscribe((event) => accept(event.payload));
        if (disposed) { stop(); return; }
        unlisten = stop;
        const started = now();
        try { accept(await loadSnapshot(), now() - started); }
        catch { if (!current) emit(); }
      } finally { connecting = false; }
    }
    function rating(choice) {
      const r = choice?.rating;
      const consistent = current?.choices.filter(c => c.rating?.status === "available").every(c => c.rating.provider === r?.provider && c.rating.scale === r?.scale);
      return open() && current.choices.includes(choice) && consistent && sourceMatches(r, current, wallNow())
        && choice.key && choice.identityConfidence >= 0.99 && tiers.includes(r.label) ? r.label : "–";
    }
    function dispose() { disposed = true; if (timer !== null) cancel(timer); unlisten?.(); unlisten = null; listeners.clear(); current = null; }
    function setEnabled(value, authoritative = true) {
      // A confirmed off also invalidates queued cards. On the first unknown boot
      // state, however, the initial snapshot may hydrate.
      if (!value && authoritative) blockedGeneration = Math.max(blockedGeneration, generation);
      enabled = value === true;
      if (!enabled) {
        if (timer !== null) cancel(timer);
        timer = null; current = null; deadline = 0; visibilityDeadline = 0;
      }
      emit();
    }
    return Object.freeze({ accept, connect, setEnabled, get: () => current, isOpen: () => !!open(), isVisible: overlayVisible, rating, onChange(fn) { listeners.add(fn); fn(current); return () => listeners.delete(fn); }, dispose });
  }
  window.AugmentSelection = Object.freeze({ create, cardAnchor, badgeLayout, renderBadge, sourceMatches, tierLabel });
})();
