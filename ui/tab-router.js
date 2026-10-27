// Live-tab cards (Mayhem, live purchases) are touched on every backend tick,
// but they are only useful while the window is visible and the live tab is
// active. The renderers skip their work otherwise.
function liveTabVisible() {
  return !document.hidden && $("tab-live").classList.contains("active");
}

// Game modes. Every rail tab is data-mode="both", so the mode only changes
// content (champions overview: tier list or Mayhem hub), not tab visibility.
const KNOWN_MODES = ["rift", "aram", "mayhem", "arena"];

function normalizeMode(mode) {
  if (mode === "alt") return "aram";
  return KNOWN_MODES.includes(mode) ? mode : "rift";
}

function currentMode() {
  return normalizeMode(document.body.dataset.mode);
}

// Visible .tab buttons for the current mode, in DOM order.
function visibleTabs() {
  const mode = currentMode();
  return Array.from(document.querySelectorAll(".tab")).filter((t) => {
    const m = t.dataset.mode;
    return !m || m === "both" || m === mode;
  });
}

function syncModeButtons(mode) {
  document.querySelectorAll(".mode-btn[data-mode]").forEach((b) => {
    const active = b.dataset.mode === mode;
    b.classList.toggle("active", active);
    b.setAttribute("aria-pressed", active ? "true" : "false");
  });
  // The alt-mode group is visible only when the current mode is an alt mode.
  // It has no open/close state of its own, so rift hides it. The null checks
  // are defensive: overlay and loadscreen do not load this file.
  const altActive = mode === "aram" || mode === "mayhem" || mode === "arena";
  const altOptions = $("mode-alt-options");
  if (altOptions) altOptions.hidden = !altActive;
  const altToggle = $("mode-alt-toggle");
  if (altToggle) {
    altToggle.classList.toggle("active", altActive);
    altToggle.setAttribute("aria-expanded", altActive ? "true" : "false");
    altToggle.setAttribute("aria-pressed", altActive ? "true" : "false");
  }
}

function setMode(mode) {
  mode = normalizeMode(mode);
  AppStorage.setItem("mode_v1", mode);
  document.body.dataset.mode = mode;
  syncModeButtons(mode);
  // The deep-dive drawer shows the previous mode's augment list, so close it
  // on a mode switch instead of leaving it over the new ranking.
  if (typeof closeDeepDive === "function") closeDeepDive();
  // If the active tab is hidden in the new mode, fall back to live. Live is
  // shown in every mode.
  const active = document.querySelector(".tab.active");
  if (active && !visibleTabs().includes(active)) {
    switchTab("live");
  }
  if (typeof window.onAppModeChange === "function") window.onAppModeChange(mode);
}

document.querySelectorAll(".mode-btn[data-mode]").forEach((b) => {
  b.addEventListener("click", () => {
    if (b.disabled) return;
    setMode(b.dataset.mode);
  });
});
// The "ARAM & Arena" parent group selects ARAM, its default. Enter and Space
// come from the native button. syncModeButtons controls the group's visibility.
$("mode-alt-toggle")?.addEventListener("click", () => setMode("aram"));

// Champ select belongs to the live tab. The game phase may switch to the live
// tab automatically, but a manual rail click pins the tab for the session.
// Automatic switches (opts.auto) respect the pin; manual switches set it.
let manualTabPin = null;
function clearTabPin() { manualTabPin = null; }
window.clearTabPin = clearTabPin;

function switchTab(name, opts) {
  const auto = opts && opts.auto === true;
  // An automatic switch must not override the pin, except to the pinned tab.
  if (auto && manualTabPin && manualTabPin !== name) return;
  if (!auto) manualTabPin = name;
  // The deep-dive drawer belongs to the champions view. Without this call it
  // would stay as a fixed overlay on the new view. It runs before the panel
  // switch so that focus does not return into the panel being left. At boot
  // the drawer is hidden, so this is a no-op.
  if (typeof closeDeepDive === "function") closeDeepDive();
  document.querySelectorAll(".tab").forEach((t) => {
    const isActive = t.dataset.tab === name;
    t.classList.toggle("active", isActive);
    t.setAttribute("aria-selected", isActive ? "true" : "false");
    t.setAttribute("tabindex", isActive ? "0" : "-1");
  });
  document.querySelectorAll(".tab-panel").forEach((p) =>
    p.classList.toggle("active", p.id === `tab-${name}`)
  );

  const custBtn = $("customize-btn");
  if (custBtn) custBtn.hidden = (name !== "live");

  if (name !== "live" && document.body.classList.contains("edit-mode")) {
    document.body.classList.remove("edit-mode");
    const drawer = $("customize-drawer");
    if (drawer) {
      drawer.classList.remove("open");
      drawer.hidden = true;
    }
    if (typeof saveLayout === "function") saveLayout();
    if (typeof applyDashboardRuntimeVisibility === "function") {
      applyDashboardRuntimeVisibility();
    }
  }

  // The live tab may have been inactive and skipped backend ticks. Catch up on
  // the current state now instead of waiting up to 1 s for the next tick.
  if (name === "live") {
    renderLiveMayhem(lastLive);
    // The signature gate makes this a no-op when the data is unchanged.
    // renderLiveMatchups is defined globally in main.js.
    renderLiveMatchups();
    // Inactive ticks drew nothing, and without a match event the next tick can
    // be far off, so update the draft timer now.
    draftTimerTick();
    window.LoadingView?.sync();
  }
  // The subtab router in trends.js decides the champions overview default and
  // refresh. The overview loads the tier list or the Mayhem hub lazily.
  if (name === "recs" && typeof window.onChampsTabActivated === "function") {
    window.onChampsTabActivated();
  }
  // The jungler status card (live) and settings render only while visible.
  // Refresh them once on activation (window.jungleUi in main.js).
  if (name === "live" || name === "settings") window.jungleUi?.refresh();
  // Profile tab: reload your own profile. A foreign profile (from search) stays
  // as it is when switching tabs.
  if (name === "profile" && profileView !== "foreign") loadOwnProfile();
}

document.querySelectorAll(".tab").forEach((t) =>
  t.addEventListener("click", () => switchTab(t.dataset.tab))
);

// Jump from the empty live tab to the catalog or local builds. This is normal
// navigation, so it sets the session pin.
$("live-browse-champions")?.addEventListener("click", () => switchTab("recs"));
$("live-open-builds")?.addEventListener("click", () => switchTab("builds"));

// Arrow keys and Home/End move between the visible tabs of the current mode.
const tabsNav = document.querySelector('#tabs-nav [role="tablist"]');
if (tabsNav) {
  tabsNav.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    const tabs = visibleTabs();
    const currentIndex = tabs.indexOf(document.activeElement);
    if (currentIndex < 0) return;

    let nextIndex = -1;
    // The rail is vertical, so Up/Down are the primary keys. Left/Right stay as
    // a fallback.
    if (ev.key === "ArrowLeft" || ev.key === "ArrowUp") {
      nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    } else if (ev.key === "ArrowRight" || ev.key === "ArrowDown") {
      nextIndex = (currentIndex + 1) % tabs.length;
    } else if (ev.key === "Home") {
      nextIndex = 0;
    } else if (ev.key === "End") {
      nextIndex = tabs.length - 1;
    }

    if (nextIndex >= 0) {
      ev.preventDefault();
      tabs[nextIndex].focus();
      tabs[nextIndex].click();
    }
  });
}

// Global shortcuts: digits 1..N switch to the visible tabs, and Escape closes
// modals. The visible tabs are computed on each key press.
document.addEventListener("keydown", (ev) => {
  // Ignore keys typed into form fields.
  if (ev.target.matches('input, textarea, select')) return;

  const tabs = visibleTabs();
  const n = tabs.length;
  if (n > 0 && ev.key >= "1" && ev.key <= String(n)) {
    const idx = Number(ev.key) - 1;
    if (idx >= 0 && idx < n) {
      ev.preventDefault();
      switchTab(tabs[idx].dataset.tab);
      tabs[idx].focus();
      return;
    }
  }

  // Escape closes open overlays in this order: customize drawer, deep-dive
  // drawer, fullscreen warning modal.
  if (ev.key === "Escape") {
    const drawer = $("customize-drawer");
    if (drawer && !drawer.hidden) {
      ev.preventDefault();
      drawer.hidden = true;
      document.body.classList.remove("edit-mode");
      drawer.classList.remove("open");
      if (typeof saveLayout === "function") saveLayout();
      if (typeof applyDashboardRuntimeVisibility === "function") {
        applyDashboardRuntimeVisibility();
      }
      const custBtn = $("customize-btn");
      if (custBtn) {
        // Keep the button state in sync, as syncCustomizeBtn in setupDashboard
        // does. This path runs when focus is outside the drawer.
        custBtn.setAttribute("aria-pressed", "false");
        custBtn.dataset.i18n = "customize.button";
        custBtn.textContent = I18N.t("customize.button");
        custBtn.focus();
      }
      return;
    }
    const dive = $("deep-dive-drawer");
    if (dive && !dive.hidden) {
      ev.preventDefault();
      if (typeof closeDeepDive === "function") closeDeepDive();
      return;
    }
    const modal = $("fullscreen-warning-modal");
    if (modal && !modal.hidden) {
      ev.preventDefault();
      modal.hidden = true;
    }
  }
});

// Restore the saved mode at startup (default: rift). This must run before the
// first tab activation so that the mode-driven CSS visibility applies before any
// shortcut is pressed.
{
  const mode = normalizeMode(AppStorage.getItem("mode_v1") || "rift");
  document.body.dataset.mode = mode;
  syncModeButtons(mode);
}

// The window was minimized or hidden (for example while the player only sees
// the overlay) and is visible again. Catch up on what was skipped.
document.addEventListener("visibilitychange", () => {
  // The jungler renderers check the tab and visibility themselves.
  window.jungleUi?.refresh();
  if (liveTabVisible()) {
    renderLiveMayhem(lastLive);
    // Matchups and the draft timer need the same catch-up: inactive ticks drew
    // nothing.
    renderLiveMatchups();
    draftTimerTick();
    // Loading snapshots received while the document was hidden were not
    // rendered, and the backend sends no new revision for the same state.
    // Without this catch-up the view would stay empty or stale.
    window.LoadingView?.sync();
  }
});
