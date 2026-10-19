// Synchrones Frontend-Abbild der SQLite-Persistenz.
//
// Alle App-Skripte werden erst nach init() geladen. Dadurch behalten bestehende
// Renderpfade synchrone getItem/setItem-Aufrufe, waehrend SQLite im Tauri-
// Backend die dauerhafte Single Source of Truth ist.
(function () {
  "use strict";

  const ENTRYPOINTS = {
    main: ["shared.js", "i18n.js", "theme.js", "dom.js", "overlay-control.js", "overlay-cards.js", "augment-selection.js", "loading-view.js", "probuilds.js", "window-chrome.js", "tab-router.js", "live-matchup.js", "profile-view.js", "minimap-geometry.js", "minimap-timers.js", "jungle-tracker.js", "main.js", "trends.js", "onboarding.js", "pet.js"],
    overlay: ["shared.js", "theme.js", "i18n.js", "dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js", "minimap-timers.js", "item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "jungle-tracker.js", "overlay.js"],
    loadscreen: ["shared.js", "i18n.js", "dom.js", "overlay-control.js", "loadscreen.js"],
  };

  const STORAGE_INIT_TIMEOUT_MS = 5000;
  const values = new Map();
  const changes = new EventTarget();
  const sourceId = window.__APP_STORAGE_SOURCE__ || document.currentScript?.dataset.entry || "window";
  const pendingByKey = new Map();
  let writeQueue = Promise.resolve();
  let writeFailures = [];




  function createDegradedStorage() {
    const values = new Map();
    const localChanges = new EventTarget();
    return {
      isDegraded: true,
      get length() { return values.size; },
      key(index) { return [...values.keys()][index] ?? null; },
      getItem(key) { key = String(key); return values.has(key) ? values.get(key) : null; },
      setItem(key, value) { key = String(key); value = String(value); const old = this.getItem(key); if (old !== value) { values.set(key, value); localChanges.dispatchEvent(new CustomEvent("storage", { detail: { key, oldValue: old, newValue: value } })); } },
      removeItem(key) { key = String(key); const old = this.getItem(key); if (old != null) { values.delete(key); localChanges.dispatchEvent(new CustomEvent("storage", { detail: { key, oldValue: old, newValue: null } })); } },
      addEventListener(type, listener, options) { localChanges.addEventListener(type, listener, options); },
      removeEventListener(type, listener, options) { localChanges.removeEventListener(type, listener, options); },
      async flush() {},
    };
  }


  function legacyEntries() {
    const entries = {};
    try {
      // Einziger Zugriff auf den alten Browser-Speicher: einmalige Migration.
      const legacy = window.localStorage;
      for (let index = 0; index < legacy.length; index += 1) {
        const key = legacy.key(index);
        const value = key == null ? null : legacy.getItem(key);
        if (key != null && value != null) entries[key] = value;
      }
      return { entries, readSucceeded: true };
    } catch (error) {
      console.warn("Alter localStorage konnte nicht gelesen werden:", error);
      return { entries, readSucceeded: false };
    }
  }

  function clearLegacy(keys) {
    try {
      const legacy = window.localStorage;
      for (const key of keys) legacy.removeItem(key);
    } catch (error) {
      // Die SQLite-Uebernahme war bereits erfolgreich; ein blockiertes Loeschen
      // darf den App-Start nicht verhindern. Beim naechsten Start gewinnt SQLite.
      console.warn("Migrierter localStorage konnte nicht geleert werden:", error);
    }
  }

  function dispatchChange(key, oldValue, newValue) {
    const event = new Event("change");
    Object.defineProperties(event, {
      key: { value: key, enumerable: true },
      oldValue: { value: oldValue, enumerable: true },
      newValue: { value: newValue, enumerable: true },
    });
    changes.dispatchEvent(event);
  }

  function applyRemoteChange(change) {
    if (!change || typeof change.key !== "string") return;
    const pending = pendingByKey.get(change.key);
    if (change.sourceId === sourceId) {
      if (pending?.length) pending.shift();
      if (!pending?.length) pendingByKey.delete(change.key);
      return;
    }
    // Ein lokaler Write ist bereits optimistisch sichtbar und wird nach diesem
    // fremden Event seriell im Backend ausgefuehrt. Sein Wert gewinnt daher.
    if (pending?.length) return;
    const oldValue = values.has(change.key) ? values.get(change.key) : null;
    const newValue = change.value == null ? null : String(change.value);
    if (newValue == null) values.delete(change.key);
    else values.set(change.key, newValue);
    if (oldValue !== newValue) dispatchChange(change.key, oldValue, newValue);
  }

  function removePending(operation) {
    const pending = pendingByKey.get(operation.key) || [];
    const index = pending.indexOf(operation);
    if (index >= 0) pending.splice(index, 1);
    if (!pending.length) pendingByKey.delete(operation.key);
    return { pending, index };
  }

  function showPersistenceError(operation, error) {
    const event = new Event("persistence-error");
    Object.defineProperties(event, {
      key: { value: operation.key, enumerable: true },
      error: { value: error, enumerable: true },
    });
    changes.dispatchEvent(event);

    // Der Fehler muss auch ohne geoeffnete Entwicklerkonsole sichtbar sein.
    if (!document?.body || typeof document.createElement !== "function") return;
    let banner = document.getElementById("app-storage-error");
    if (!banner) {
      banner = document.createElement("div");
      banner.id = "app-storage-error";
      banner.setAttribute("role", "alert");
      banner.style.cssText = "position:fixed;left:16px;right:16px;bottom:16px;z-index:20000;padding:12px 16px;border:1px solid #ff8a8a;border-radius:8px;background:#3a1010;color:#fff;box-shadow:0 8px 24px #0008;";
      document.body.appendChild(banner);
    }
    banner.textContent = "Einstellung konnte nicht gespeichert werden. Bitte versuche es erneut.";
  }

  function persist(command, args, operation) {
    const { invoke } = window.__TAURI__.core;
    const pending = pendingByKey.get(args.key) || [];
    pending.push(operation);
    pendingByKey.set(args.key, pending);
    const run = writeQueue.then(async () => {
      try {
        await invoke(command, { ...args, sourceId });
        removePending(operation);
      } catch (error) {
        const current = pendingByKey.get(operation.key) || [];
        const index = current.indexOf(operation);
        const hasNewerOperation = index >= 0 && index < current.length - 1;
        removePending(operation);

        // Nur zurueckrollen, wenn dieser fehlgeschlagene Write noch der lokal
        // sichtbare Wunsch ist. Ein bereits eingereihter neuerer Write gewinnt.
        const visible = values.has(operation.key) ? values.get(operation.key) : null;
        if (!hasNewerOperation && visible === operation.desiredValue) {
          if (operation.oldValue == null) values.delete(operation.key);
          else values.set(operation.key, operation.oldValue);
          if (visible !== operation.oldValue) {
            dispatchChange(operation.key, visible, operation.oldValue);
          }
        }
        writeFailures.push(error);
        console.error(`SQLite-Schreibfehler (${command}):`, error);
        showPersistenceError(operation, error);
      }
    });
    // Die Ausfuehrungskette bleibt nach einem Fehler benutzbar; flush() liest
    // die separat gesammelten Fehler und verwirft sie nicht stillschweigend.
    writeQueue = run.catch(() => {});
  }

  const AppStorage = {
    async init() {
      const { invoke } = window.__TAURI__.core;
      const { listen } = window.__TAURI__.event;
      const legacy = legacyEntries();
      const bufferedChanges = [];
      let snapshotLoaded = false;
      // boot() bricht per Timeout in den Degraded-Modus ab — ohne abortInit
      // bliebe der Listener als Waise hängen und ein späteres Vollenden würde
      // den bereits ersetzten Store weiter befüllen.
      let unlisten = null;
      let aborted = false;
      AppStorage.abortInit = () => {
        aborted = true;
        if (unlisten) { unlisten(); unlisten = null; }
      };
      unlisten = await listen("app-storage-changed", (event) => {
        if (snapshotLoaded) applyRemoteChange(event.payload);
        else bufferedChanges.push(event.payload);
      });
      if (aborted) { unlisten(); return false; }
      const snapshot = await invoke("storage_initialize", {
        legacyEntries: legacy.entries,
        legacyReadSucceeded: legacy.readSucceeded,
      });
      // Boot-Timeout WÄHREND des Invokes: auch dann sofort aufhören, bevor
      // der verwaiste Store befüllt oder der Legacy-Bestand geleert wird
      // (Review Wave 3).
      if (aborted) return false;
      values.clear();
      for (const [key, value] of Object.entries(snapshot || {})) {
        values.set(key, String(value));
      }
      snapshotLoaded = true;
      for (const change of bufferedChanges) applyRemoteChange(change);
      if (legacy.readSucceeded) clearLegacy(Object.keys(legacy.entries));
    },

    get length() {
      return values.size;
    },

    key(index) {
      return [...values.keys()][index] ?? null;
    },

    getItem(key) {
      key = String(key);
      return values.has(key) ? values.get(key) : null;
    },

    setItem(key, value) {
      key = String(key);
      value = String(value);
      const oldValue = this.getItem(key);
      if (oldValue === value) return;
      values.set(key, value);
      dispatchChange(key, oldValue, value);
      persist("storage_set", { key, value }, { key, oldValue, desiredValue: value });
    },

    removeItem(key) {
      key = String(key);
      const oldValue = this.getItem(key);
      if (oldValue == null) return;
      values.delete(key);
      dispatchChange(key, oldValue, null);
      persist("storage_remove", { key }, { key, oldValue, desiredValue: null });
    },

    addEventListener(type, listener, options) {
      changes.addEventListener(type, listener, options);
    },

    removeEventListener(type, listener, options) {
      changes.removeEventListener(type, listener, options);
    },

    async flush() {
      await writeQueue;
      if (writeFailures.length) {
        const failures = writeFailures;
        writeFailures = [];
        throw new AggregateError(failures, "Mindestens ein SQLite-Schreibvorgang ist fehlgeschlagen");
      }
    },
  };

  function loadScript(source) {
    return new Promise((resolve, reject) => {
      const script = document.createElement("script");
      script.src = source;
      script.onload = resolve;
      script.onerror = () => reject(new Error(`Skript konnte nicht geladen werden: ${source}`));
      document.body.appendChild(script);
    });
  }

  async function boot(entrypoint) {
    const loader = document.getElementById("app-loading-screen");
    
    const timeoutPromise = new Promise((_, reject) => {
      setTimeout(() => reject(new Error(`storage_initialize timed out after ${STORAGE_INIT_TIMEOUT_MS}ms`)), STORAGE_INIT_TIMEOUT_MS);
    });
    
    try {
      await Promise.race([AppStorage.init(), timeoutPromise]);
    } catch (error) {
      console.error("SQLite-Initialisierung fehlgeschlagen:", error);
      // Wartende init() abmelden: verwaister Listener + verspätetes Vollenden
      // sterben hier, der Degraded-Modus bleibt davon unberührt.
      AppStorage.abortInit?.();
      const degraded = createDegradedStorage();
      for (const key of Object.keys(window.AppStorage)) {
        if (!(key in degraded)) degraded[key] = window.AppStorage[key];
      }
      window.AppStorage = degraded;
      const message = document.createElement("pre");
      message.textContent = `Persistenter Speicher nicht verfuegbar. In-Memory-Fallback aktiv.\n${error}`;
      message.style.cssText = "margin:24px;padding:16px;color:#ffb4b4;background:#260b0b;white-space:pre-wrap;position:relative;z-index:10000;margin-top:40px;";
      document.body.appendChild(message);
    }
    
    for (const source of ENTRYPOINTS[entrypoint] || []) {
      await loadScript(source);
      // Die Loading-Kalibrierung (loading-view.js) bindet einmalig auf bereits
      // existierende IDs und kehrt sonst still zurück. Darum entstehen alle
      // Main-Karten samt Details synchron direkt nach overlay-cards.js, vor dem
      // nächsten Skript – nicht erst bei DOMContentLoaded oder im Main-Bind.
      if (entrypoint === "main" && source === "overlay-cards.js") {
        window.OverlayCards.mount(document.getElementById("overlay-cards-host"));
      }
    }

    if (loader) {
      loader.classList.add("fade-out");
      setTimeout(() => loader.remove(), 600);
    }
  }

  window.AppStorage = AppStorage;
  const entrypoint = document.currentScript?.dataset.entry;
  if (entrypoint) boot(entrypoint);
})();
