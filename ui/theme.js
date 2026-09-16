// Zentrales Theme-Management. Seit dem Terminal-Redesign 2026-09-08 ist
// „Terminal" das PERMANENTE App-Design: data-theme/data-variant/data-tight
// stehen statisch im Markup der Fenster — Paletten, Design-Varianten und der
// Tight-Schalter wurden entfernt (Beschluss: kein Alias, kein Zurückschalten).
// Diese Datei verwaltet nur noch die überlebenden Benutzereinstellungen —
// Animationen und Fensterskalierung — und migriert einmalig die
// Auswahl-Keys der entfernten Design-Selektionen.
const Theme = {
  // ── Animationen global an/aus (Default an) ──────────────────────────────
  ANIM_KEY: "uiAnim_v1",
  animOn() {
    return AppStorage.getItem(this.ANIM_KEY) !== "0";
  },
  setAnim(on) {
    AppStorage.setItem(this.ANIM_KEY, on ? "1" : "0");
    this.applyAnim();
  },
  // .no-anim auf <html> deaktiviert alle Transitions/Animations (CSS).
  applyAnim() {
    document.documentElement.classList.toggle("no-anim", !this.animOn());
  },

  // Preview-/Debug-Override wie im Prototyp (?scale=0|1): schlägt die
  // gespeicherte Einstellung. Tauri lädt ohne Query — dort zählt sie allein.
  urlFlag(name) {
    const v = new URLSearchParams(location.search).get(name);
    return v === "0" ? false : v === "1" ? true : null;
  },

  // ── Fensterskalierung (Default an) — nur Hauptfenster ──────────────────
  // index.html stellt LayoutScale.fit() (CSS zoom 1…2 am <html>) bereit;
  // Overlay und Loadscreen haben weder Skript noch Attribut → no-op.
  AUTOSCALE_KEY: "uiAutoscale_v1",
  autoscaleOn() {
    const override = this.urlFlag("scale");
    return override ?? AppStorage.getItem(this.AUTOSCALE_KEY) !== "0";
  },
  setAutoscale(on) {
    AppStorage.setItem(this.AUTOSCALE_KEY, on ? "1" : "0");
    this.applyAutoscale();
  },
  applyAutoscale() {
    if (!window.LayoutScale) return;
    document.documentElement.dataset.autoscale = this.autoscaleOn() ? "1" : "0";
    window.LayoutScale.fit();
  },

  // ── Migration der entfernten Design-Selektionen ─────────────────────────
  // uiTheme_v1/uiVariant_v1/themeTight_v1 gehörten zum entfernten
  // Palette-/Varianten-/Tight-Schalter. Terminal ist fix; die Keys werden
  // einmalig entfernt, damit Settings-Exporte keinen toten Ballast tragen.
  // Idempotent: läuft im Hauptfenster und allen Overlay-Fenstern harmlos.
  REMOVED_KEYS: ["uiTheme_v1", "uiVariant_v1", "themeTight_v1"],
  migrateRemovedSelections() {
    for (const key of this.REMOVED_KEYS) {
      try { AppStorage.removeItem(key); } catch (e) { /* read-only Fallback */ }
    }
  },
};

Theme.migrateRemovedSelections();
Theme.applyAnim();
Theme.applyAutoscale();

// Fensterübergreifend synchron halten (Hauptfenster ↔ Overlay): nur die
// verbliebenen Einstellungen ändern zur Laufzeit ihren Zustand.
AppStorage.addEventListener("change", (e) => {
  if (e.key === Theme.ANIM_KEY) {
    Theme.applyAnim();
  } else if (e.key === Theme.AUTOSCALE_KEY) {
    Theme.applyAutoscale();
  }
});
