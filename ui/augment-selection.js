// Snapshot-Consumer: Auswahlzustand gehört dem Backend. Der Client trennt
// offene Gelegenheit von frischer sichtbarer Evidenz und löscht nichts bei Alt-Tab.
(function () {
  "use strict";
  const integer = value => Number.isSafeInteger(value) && value >= 0;
  const finite = Number.isFinite;
  const rect = r => r && [r.x, r.y, r.width, r.height].every(finite) && r.width > 0 && r.height > 0;
  function cardAnchor(snapshot, choice, origin) {
    const g = snapshot?.geometry, r = choice?.cardRectPx;
    if (!g || !rect(g.gameClientRectPx) || !rect(r) || !origin || ![origin.x, origin.y, origin.scale].every(finite) || origin.scale <= 0 || !(g.captureWidthPx > 0) || !(g.captureHeightPx > 0)) return null;
    const client = g.gameClientRectPx;
    return {
      left: (client.x + (r.x + r.width / 2) * client.width / g.captureWidthPx - origin.x) / origin.scale,
      top: (client.y + r.y * client.height / g.captureHeightPx - origin.y) / origin.scale,
    };
  }
  function create(options = {}) {
    const now = options.now || (() => performance.now());
    const wallNow = options.wallNow || (() => Date.now() / 1000);
    const schedule = options.schedule || ((callback, delay) => setTimeout(callback, delay));
    const cancel = options.cancel || clearTimeout;
    let current = null, deadline = 0, visibilityDeadline = 0, timer = null, disposed = false;
    let generation = -1, revision = -1, unlisten = null, connecting = false;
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
      if (value.generation < generation || (value.generation === generation && value.revision <= revision)) return false;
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
      const patchMatches = !r?.sourcePatch || !current?.gamePatch || r.sourcePatch === current.gamePatch;
      const sourceAge = wallNow() - r?.evaluatedAtUnixSeconds;
      const sourceFresh = integer(r?.evaluatedAtUnixSeconds) && integer(r?.ttlSeconds) && r.ttlSeconds > 0 && sourceAge >= 0 && sourceAge < r.ttlSeconds && typeof r.dataVersion === "string" && r.dataVersion.length > 0;
      const scopeMatches = r?.scope === "champion" ? r.championId === current?.championId : r?.scope === "mode" && r.championId == null;
      const variantMatches = typeof current?.modeVariant === "string" && current.modeVariant.length > 0
        ? r?.modeVariant === current.modeVariant && r?.sourceVariant === current.modeVariant
        : current?.modeVariant === null
          && ((current.mode === "arena" && [1700, 1710].includes(current.queueId))
            || (current.mode === "mayhem" && current.queueId === 2400)) && r?.scope === "mode"
          && r?.modeVariant === null && r?.sourceVariant === null;
      return open() && current.choices.includes(choice) && consistent && patchMatches && sourceFresh && scopeMatches && variantMatches && choice.key && choice.identityConfidence >= 0.99 && r?.status === "available" && r.mode === current.mode && r.provider && r.scale === "S/A/B/C/D" && r.applicability === "base-only" && ["S", "A", "B", "C", "D"].includes(r.label) ? r.label : "–";
    }
    function dispose() { disposed = true; if (timer !== null) cancel(timer); unlisten?.(); unlisten = null; listeners.clear(); current = null; }
    return Object.freeze({ accept, connect, get: () => current, isOpen: () => !!open(), isVisible: overlayVisible, rating, onChange(fn) { listeners.add(fn); fn(current); return () => listeners.delete(fn); }, dispose });
  }
  window.AugmentSelection = Object.freeze({ create, cardAnchor });
})();
