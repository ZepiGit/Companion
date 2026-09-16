// ---- Eigenes Fenster-Chrome ----------------------------------------------
// Die drei Controls verwenden ausschließlich Tauri-Fensterfunktionen. close()
// löst denselben CloseRequested-Pfad aus wie das frühere native X und bewahrt
// damit die bestehende Tray-/Exit-Semantik des Backends.
function setupWindowChrome() {
  const api = window.__TAURI__?.window;
  if (!api?.getCurrentWindow) return;
  const appWindow = api.getCurrentWindow();
  const minBtn = $("window-minimize");
  const maxBtn = $("window-maximize");
  const closeBtn = $("window-close");
  if (!minBtn || !maxBtn || !closeBtn) return;

  const report = (err) => log(`${I18N.t("window.actionFailed")}: ${err}`);
  // Der Maximieren-Button bleibt fokussierbar (aria-disabled statt disabled),
  // damit Screenreader die Begründung im Label überhaupt erreichen. Gesperrt
  // ist damit nur die Aktion, nicht die Ansage.
  const maximizeLocked = () => maxBtn.getAttribute("aria-disabled") === "true";
  const syncMaximized = async () => {
    if (maximizeLocked()) return;
    try {
      const maximized = await appWindow.isMaximized();
      maxBtn.classList.toggle("is-maximized", maximized);
      const key = maximized ? "window.restore" : "window.maximize";
      maxBtn.dataset.i18nAria = key;
      maxBtn.dataset.i18nTitle = key;
      maxBtn.setAttribute("aria-label", I18N.t(key));
      maxBtn.title = I18N.t(key);
    } catch (err) {
      report(err);
    }
  };

  minBtn.addEventListener("click", () => appWindow.minimize().catch(report));
  maxBtn.addEventListener("click", async (event) => {
    if (maximizeLocked()) {
      event.preventDefault();
      return;
    }
    try {
      await appWindow.toggleMaximize();
      await syncMaximized();
    } catch (err) {
      report(err);
    }
  });
  closeBtn.addEventListener("click", () => appWindow.close().catch(report));
  window.addEventListener("resize", syncMaximized);
  syncMaximized();
}

setupWindowChrome();

// ---- Fenster-Skalierung ---------------------------------------------------
// Bis Build 211 skalierte hier ein CSS-Zoom auf <body> ab 1440 px Breite
// (D-11, Audit P53). Seit dem Design-Handoff 2026-09-04 (D-48) übernimmt das
// Inline-Skript in index.html (zoom am <html>, Faktor aus Breite UND Höhe,
// Einstellung uiAutoscale_v1). Beide zugleich multiplizierten sich (1568×1029:
// 1.44 × 1.089 = 1.57 → Profil-Überlauf) — deshalb gibt es hier keinen Zoom mehr.
