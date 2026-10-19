// ---- Tab-Navigation + Spielmodus-Umschalter ------------------------------

// Live-Tab-Karten (Mayhem, Live-Käufe) werden von jedem Backend-Tick
// angefasst, sind aber nutzlos, solange weder das Fenster sichtbar noch der
// Live-Tab aktiv ist — genau dann überspringen die Renderer ihre Arbeit
// (siehe listen("live", …) unten).
function liveTabVisible() {
  return !document.hidden && $("tab-live").classList.contains("active");
}

// Spielmodi. Seit D1 sind alle Rail-Tabs data-mode="both" (Handoff §1:
// Live · Champs · Builds · Profile · Settings); der Modus steuert nur noch
// Inhalte (Champions › Overview: Tier-Liste vs. Mayhem-Hub) statt
// Tab-Sichtbarkeit.
const KNOWN_MODES = ["rift", "aram", "mayhem", "arena"];

function normalizeMode(mode) {
  if (mode === "alt") return "aram";
  return KNOWN_MODES.includes(mode) ? mode : "rift";
}

function currentMode() {
  return normalizeMode(document.body.dataset.mode);
}

// Alle momentan sichtbaren .tab-Buttons (Modus-filter, Reihenfolge wie im DOM).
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
  // Zweistufiger Selektor (Build 201): die Untergruppe ist genau dann
  // sichtbar, wenn der aktuelle Modus ein Alt-Modus ist — kein eigener
  // Auf/Zu-Zustand; Rift schließt. Null-sicher: Overlay/Loadscreen laden
  // tab-router nicht, aber defensiv bleiben.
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
  // Drawer-Overlay gehört zum vorherigen Modus-Kontext (Augment-Liste des
  // Hubs) — beim Moduswechsel schließen statt über der neuen Rangliste
  // stehen zu bleiben (P3-Review Build 22).
  if (typeof closeDeepDive === "function") closeDeepDive();
  // Aktiver Tab im neuen Modus nicht sichtbar? → auf Live zurückfallen
  // (gehört beiden Modis an, ist nie versteckt).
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
// Obergruppe „ARAM & Arena": wählt ARAM (Default der Gruppe); Enter/Space
// liefert der native Button. Sichtbarkeit der Gruppe steuert syncModeButtons.
$("mode-alt-toggle")?.addEventListener("click", () => setMode("aram"));

// ---- Session-Tab-Pin (Draft-Redesign) --------------------------------------
// Champ Select gehört Live: die Phase darf den Live-Tab automatisch setzen,
// aber eine manuelle Rail-Navigation des Nutzers gewinnt für die Session
// (Referenz Gameflow §02: „manual rail click pins the tab for this session").
// Auto-Wechsel (opts.auto) respektiert den Pin; Nutzer-Wechsel setzen ihn.
let manualTabPin = null;
function clearTabPin() { manualTabPin = null; }
window.clearTabPin = clearTabPin;

function switchTab(name, opts) {
  const auto = opts && opts.auto === true;
  // Auto-Wechsel darf einen gesetzten Pin nicht überschreiben (außer auf
  // denselben Tab — dann ist der Wechsel ohnehin kein Opfer des Pins).
  if (auto && manualTabPin && manualTabPin !== name) return;
  if (!auto) manualTabPin = name;
  // Der Deep-Dive-Drawer gehört der Champions-Ansicht; ein Tab-Wechsel
  // lässt ihn sonst als fixed Fläche über der neuen Ansicht stehen
  // (P3-Review Build 22). Bewusst VOR der Panel-Umschaltung: die Fokus-
  // Rückgabe darf nicht in das gerade verlassene Panel springen.
  // Boot-Zeitpunkt: Drawer ist hidden → No-op.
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

  // Live-Tab war evtl. inaktiv und bekam deshalb keine Backend-Ticks gerendert
  // — beim Zurückwechseln sofort den aktuellen Stand nachholen statt bis zum
  // nächsten Tick (max. 1 s) zu warten.
  if (name === "live") {
    renderLiveMayhem(lastLive);
    // Matchup-Karte nachholen (Signatur-Gate rendert bei unveränderten Daten
    // ohnehin als No-op durch); global in main.js definiert.
    renderLiveMatchups();
    // Draft-Timer sofort auf aktuellen Stand: inaktive Ticks haben nichts
    // gezeichnet, und ohne Partie-Event kann der nächste Tick weit weg sein.
    draftTimerTick();
    window.LoadingView?.sync();
  }
  // Champions-Tab: Overview-Default/-Refresh entscheidet der Subtab-Router
  // in trends.js (Overview lädt Tier-Liste bzw. Mayhem-Hub lazy).
  if (name === "recs" && typeof window.onChampsTabActivated === "function") {
    window.onChampsTabActivated();
  }
  // Jungler-Statuskarte (Live) und -Einstellungen (Settings) rendern nur sichtbar;
  // beim Aktivieren genau einmal den aktuellen Stand nachholen (main.js, window.jungleUi).
  if (name === "live" || name === "settings") window.jungleUi?.refresh();
  // Profil-Tab: eigenes Profil frisch laden — ein Fremdprofil (aus der Suche)
  // bleibt beim Tab-Wechsel dagegen stehen.
  if (name === "profile" && profileView !== "foreign") loadOwnProfile();
}

document.querySelectorAll(".tab").forEach((t) =>
  t.addEventListener("click", () => switchTab(t.dataset.tab))
);

// Sprung aus dem leeren Live-Tab (Referenz Refined: Recovery-Strip): Katalog
// bzw. lokale Builds öffnen — normale Nutzernavigation, setzt den Session-Pin.
$("live-browse-champions")?.addEventListener("click", () => switchTab("recs"));
$("live-open-builds")?.addEventListener("click", () => switchTab("builds"));

// Keyboard navigation for tabs (operates on visible tabs only — mode-scoped)
const tabsNav = document.querySelector('#tabs-nav [role="tablist"]');
if (tabsNav) {
  tabsNav.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    const tabs = visibleTabs();
    const currentIndex = tabs.indexOf(document.activeElement);
    if (currentIndex < 0) return;

    let nextIndex = -1;
    // Rail ist vertikal (Redesign 2026): Auf/Ab sind die primären Pfeile,
    // Links/Rechts bleiben als Gewohnheits-Fallback erhalten.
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

// Globale Tastaturkürzel: Ziffern 1..N schalten die sichtbaren Tabs um,
// Escape schließt Modals. Sichtbare Tabs werden live je Modus berechnet.
document.addEventListener("keydown", (ev) => {
  // Nicht auslösen, während in Eingabefelder getippt wird.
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

  // Escape schließt offene Overlays in fester Priorität: Customize-Drawer →
  // Deep-Dive-Drawer → Vollbild-Warnmodal.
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
        // Knopf-Zustand synchron halten (Pendant zu syncCustomizeBtn in
        // setupDashboard — dieser Pfad läuft, wenn der Fokus außerhalb liegt).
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

// Modus beim Start wiederherstellen (voreingestellt Rift). Muss VOR dem ersten
// Tab-Aktivieren stehen, damit die modus-gesteuerte CSS-Sichtbarkeit greift,
// bevor der Nutzer ein Kürzel drückt.
{
  const mode = normalizeMode(AppStorage.getItem("mode_v1") || "rift");
  document.body.dataset.mode = mode;
  syncModeButtons(mode);
}

// Fenster war minimiert/versteckt (z. B. während der Spieler nur das Overlay
// sieht) und wird wieder sichtbar — aus demselben Grund nachholen.
document.addEventListener("visibilitychange", () => {
  // Jungler-Karte/-Einstellungen: die Renderer prüfen Tab und Sichtbarkeit selbst.
  window.jungleUi?.refresh();
  if (liveTabVisible()) {
    renderLiveMayhem(lastLive);
    // Matchups + Draft-Timer ebenso nachholen: inaktive Ticks haben nichts
    // gerendert bzw. nichts gezeichnet (Review Gesamtsicht).
    renderLiveMatchups();
    draftTimerTick();
    // Während document.hidden empfangene Loading-Snapshots wurden nicht
    // gerendert, und das Backend liefert für denselben Stand keine neue
    // Revision — ohne dieses Nachholen bliebe die Ansicht leer/veraltet.
    window.LoadingView?.sync();
  }
});
