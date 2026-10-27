// Minimize, maximize and close use only Tauri window APIs. close() takes the
// same CloseRequested path as the native X button, so the backend keeps its
// tray and exit behavior.
function setupWindowChrome() {
  const api = window.__TAURI__?.window;
  if (!api?.getCurrentWindow) return;
  const appWindow = api.getCurrentWindow();
  const minBtn = $("window-minimize");
  const maxBtn = $("window-maximize");
  const closeBtn = $("window-close");
  if (!minBtn || !maxBtn || !closeBtn) return;

  const report = (err) => log(`${I18N.t("window.actionFailed")}: ${err}`);
  // Maximize stays focusable (aria-disabled, not disabled) so screen readers
  // can still reach its label. Only the action is locked.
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
