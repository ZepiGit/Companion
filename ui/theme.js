// Theme handling. The Terminal design is fixed: data-theme, data-variant and
// data-tight are set statically in the window markup. This file only manages
// the remaining user settings (animations, window autoscale).
const Theme = {
  ANIM_KEY: "uiAnim_v1",
  animOn() {
    return AppStorage.getItem(this.ANIM_KEY) !== "0";
  },
  setAnim(on) {
    AppStorage.setItem(this.ANIM_KEY, on ? "1" : "0");
    this.applyAnim();
  },
  // The no-anim class on <html> turns off all transitions and animations in CSS.
  applyAnim() {
    document.documentElement.classList.toggle("no-anim", !this.animOn());
  },

  // The ?scale=0|1 query flag overrides the saved setting. Tauri loads without
  // a query, so there the saved setting is the only one that counts.
  urlFlag(name) {
    const v = new URLSearchParams(location.search).get(name);
    return v === "0" ? false : v === "1" ? true : null;
  },

  // Only the main window has LayoutScale (CSS zoom 1…2 on <html>, set up in
  // index.html). Overlay and loadscreen have neither, so this is a no-op there.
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

  // Keys of the removed palette, variant and tight switches. They are deleted
  // so settings exports do not carry dead entries. Safe to run in every window.
  REMOVED_KEYS: ["uiTheme_v1", "uiVariant_v1", "themeTight_v1"],
  migrateRemovedSelections() {
    for (const key of this.REMOVED_KEYS) {
      try { AppStorage.removeItem(key); } catch (e) { /* Storage is read-only; ignore. */ }
    }
  },
};

Theme.migrateRemovedSelections();
Theme.applyAnim();
Theme.applyAutoscale();

// Keep the windows in sync (main window and overlay). Only the remaining
// settings can change at runtime.
AppStorage.addEventListener("change", (e) => {
  if (e.key === Theme.ANIM_KEY) {
    Theme.applyAnim();
  } else if (e.key === Theme.AUTOSCALE_KEY) {
    Theme.applyAutoscale();
  }
});
