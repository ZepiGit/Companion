// Alle Fenster beziehen dieselbe native Freigabe. Vor dem ersten belegten
// Snapshot bleibt sie unbekannt; ältere IPC-Antworten dürfen Events nicht kippen.
(function () {
  "use strict";
  function create() {
    let current = null, error = null, unlisten = null, connecting = false, disposed = false, saveSequence = 0;
    const listeners = new Set();
    const emit = () => { for (const fn of listeners) fn(current, error); };
    function accept(value) {
      if (disposed || !value || typeof value.enabled !== "boolean" || !Number.isSafeInteger(value.revision) || value.revision < 0
          || (current && value.revision <= current.revision)) return false;
      current = Object.freeze({ enabled: value.enabled, revision: value.revision });
      error = null;
      emit();
      return true;
    }
    async function connect(subscribe, loadSnapshot) {
      if (unlisten || connecting || disposed) return;
      connecting = true;
      try {
        const stop = await subscribe(event => accept(event.payload));
        if (disposed) { stop(); return; }
        unlisten = stop;
        if (!accept(await loadSnapshot()) && !current) throw new Error("Invalid overlay control snapshot");
      } catch (cause) {
        if (!disposed && !current) { error = String(cause?.message || cause); emit(); }
      } finally { connecting = false; }
    }
    async function setEnabled(enabled, save) {
      const sequence = ++saveSequence, startedRevision = current?.revision;
      try {
        const value = await save(enabled);
        if (disposed) return current;
        if (!value || typeof value.enabled !== "boolean" || !Number.isSafeInteger(value.revision) || value.revision < 0) throw new Error("Invalid overlay control snapshot");
        if (!accept(value) && sequence === saveSequence && current?.revision === startedRevision) { error = null; emit(); }
        return current;
      } catch (cause) {
        if (!disposed && sequence === saveSequence && current?.revision === startedRevision) {
          error = String(cause?.message || cause);
          emit();
        }
        throw cause;
      }
    }
    return Object.freeze({ accept, connect, setEnabled, get: () => current, getError: () => error,
      isEnabled: () => current?.enabled === true,
      onChange(fn) { listeners.add(fn); fn(current, error); return () => listeners.delete(fn); },
      dispose() { disposed = true; unlisten?.(); unlisten = null; listeners.clear(); } });
  }
  window.OverlayControl = Object.freeze({ create });
  const control = window.overlayControl = create();
  window.addEventListener?.("pagehide", () => control.dispose(), { once: true });
  const tauri = window.__TAURI__;
  if (tauri?.event?.listen && tauri.core?.invoke) {
    control.connect(callback => tauri.event.listen("overlay-control", callback), () => tauri.core.invoke("get_overlay_control"));
  }
})();
