// Snapshot-Consumer der Augment-Auswahl (Backend augment_overlay.rs). Das
// Overlay zeichnet damit die Tiers über die drei Karten; Frische, Generation
// und Revision entscheiden hier, nicht im Renderer.
(function () {
  "use strict";
  function create(options = {}) {
    const now = options.now || (() => performance.now());
    const schedule = options.schedule || ((callback, delay) => setTimeout(callback, delay));
    const cancel = options.cancel || clearTimeout;
    let current = null, deadline = 0, visibilityDeadline = 0, timer = null, disposed = false;
    let generation = -1, revision = -1, unlisten = null, connecting = false;
    const listeners = new Set();
    const integer = (value) => Number.isSafeInteger(value) && value >= 0;
    const finite = (value) => Number.isFinite(value);
    function rect(r) {
      return r && [r.x, r.y, r.width, r.height].every(finite) && r.width > 0 && r.height > 0;
    }
    function open() { return !disposed && current && now() < deadline && ["pending_visible", "pending_hidden"].includes(current.phase); }
    function overlayVisible() {
      return !!(open() && now() < visibilityDeadline && current.phase === "pending_visible" && current.dialogVisibility === "visible" && current.gameForeground && !current.gameMinimized && rect(current.geometry?.gameClientRectPx));
    }
    function emit() { for (const fn of listeners) fn(current); }
    function expire() {
      timer = null;
      if (current && now() >= deadline) {
        current = { ...current, phase: "unknown", dialogVisibility: "unknown", choices: [], geometry: null, uncertaintyReason: "transport_evidence_expired" };
      }
      emit();
      if (current && now() < deadline) timer = schedule(expire, deadline - now());
    }
    function accept(value, transportAge = 0) {
      if (disposed || !value || value.schemaVersion !== 1 || !integer(value.generation) || !integer(value.revision)) return false;
      if (value.generation < generation || (value.generation === generation && value.revision <= revision)) return false;
      generation = value.generation; revision = value.revision;
      if (timer !== null) cancel(timer);
      timer = null;
      const ttl = Math.min(value.evidenceTtlMs ?? 1200, 1200);
      let valid = ["mayhem", "arena"].includes(value.mode) && typeof value.offerId === "string" && value.offerId.length > 0 && typeof value.matchSessionId === "string" && value.matchSessionId.length > 0 && Number.isSafeInteger(value.championId) && value.championId > 0;
      valid = valid && integer(value.freshnessAgeMs) && finite(ttl) && ttl > 0 && finite(transportAge) && transportAge >= 0;
      valid = valid && Array.isArray(value.choices) && value.choices.length === 3 && value.choices.every((c, i) => c && c.slot === i && typeof c.key === "string" && typeof c.localizedName === "string" && c.localizedName.length > 0 && finite(c.identityConfidence) && c.identityConfidence >= 0 && c.identityConfidence <= 1);
      valid = valid && ((value.phase === "pending_visible" && value.dialogVisibility === "visible") || (value.phase === "pending_hidden" && value.dialogVisibility === "hidden"));
      if (valid && value.phase === "pending_visible") {
        const g = value.geometry;
        valid = !!g && g.coordinateSpace === "capture_px" && rect(g.gameClientRectPx) && finite(g.captureWidthPx) && g.captureWidthPx > 0 && finite(g.captureHeightPx) && g.captureHeightPx > 0 && integer(value.visibilityAgeMs);
        valid = valid && value.choices.every((c, i, choices) => {
          const r = c.cardRectPx;
          return rect(r) && r.x >= 0 && r.y >= 0 && r.x + r.width <= g.captureWidthPx && r.y + r.height <= g.captureHeightPx && (!i || choices[i - 1].cardRectPx.x + choices[i - 1].cardRectPx.width <= r.x);
        });
      }
      deadline = valid ? now() + Math.max(0, ttl - value.freshnessAgeMs - transportAge) : 0;
      visibilityDeadline = valid && integer(value.visibilityAgeMs) ? now() + Math.max(0, ttl - value.visibilityAgeMs - transportAge) : 0;
      current = valid && deadline > now() ? JSON.parse(JSON.stringify(value)) : {
        schemaVersion: 1, generation, revision,
        phase: ["idle", "resolved", "unknown"].includes(value.phase) ? value.phase : "unknown",
        dialogVisibility: "unknown", choices: [], geometry: null,
        uncertaintyReason: value.uncertaintyReason || "invalid_or_expired_snapshot",
      };
      emit();
      if (open()) timer = schedule(expire, Math.max(0, Math.min(deadline, visibilityDeadline > now() ? visibilityDeadline : deadline) - now()));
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
      return open() && consistent && patchMatches && choice?.key && choice.identityConfidence >= 0.99 && r?.status === "available" && r.championId === current.championId && r.mode === current.mode && r.provider && r.scale && typeof r.label === "string" && ["champion", "base-only"].includes(r.scope) ? r.label : "–";
    }
    function dispose() { disposed = true; if (timer !== null) cancel(timer); unlisten?.(); unlisten = null; listeners.clear(); current = null; }
    return Object.freeze({ accept, connect, get: () => current, isOpen: () => !!open(), isVisible: overlayVisible, rating, onChange(fn) { listeners.add(fn); fn(current); return () => listeners.delete(fn); }, dispose });
  }
  window.AugmentSelection = Object.freeze({ create });
})();
