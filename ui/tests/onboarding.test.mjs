// Unit-Tests für das Erststart-Onboarding (ui/onboarding.js).
// onboarding.js ist ein klassisches Browser-Skript ohne Exporte: die IIFE
// baut das Overlay direkt ins DOM und hält alle Interna (close, onKeydown,
// retranslate) closures-private. Testbar ist deshalb nur das Beobachtbare:
// DOM-Zustand (#onboarding-overlay, aria-Attribute), AppStorage-Writes und
// das Verhalten synthetischer Key-/Change-Events. Harness-Muster wie in
// released-interactions.test.mjs: jsdom-Fenster, gestubbte Fenster-Globals
// (AppStorage/I18N/Theme), Skript per vm in den Fenster-Kontext geladen.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "onboarding.js"), "utf8");

// Minimales Hauptfenster-Markup: ein focusables Element AUSSERHALB des
// späteren Overlays (für die Fokusfalle) und das Settings-Region-Select
// #rec-region, aus dem das Onboarding seine Optionslabels kopiert.
const BASE_HTML = `<!doctype html><html><body>
  <button id="main-ui-btn" type="button">Haupt-UI</button>
  <select id="rec-region">
    <option value="GLOBAL">Global</option>
    <option value="EUW">EU West</option>
  </select>
</body></html>`;

// Region-Labels pro (Stub-)Sprache — simuliert, was I18N.apply() mit dem
// statischen Markup von #rec-region macht, wenn setLang() die Sprache wechselt.
const REGION_LABELS = {
  en: { GLOBAL: "Global", EUW: "EU West" },
  de: { GLOBAL: "Global (DE)", EUW: "EU-West (DE)" },
};

function bootOnboarding({ onboarded = false } = {}) {
  const dom = new JSDOM(BASE_HTML, {
    url: "https://tauri.localhost/",
    pretendToBeVisual: true,
    runScripts: "outside-only",
  });
  const { window } = dom;
  const document = window.document;

  const storage = new Map();
  if (onboarded) storage.set("onboarded_v1", "1");
  window.AppStorage = {
    getItem: (key) => (storage.has(key) ? storage.get(key) : null),
    setItem: (key, value) => storage.set(String(key), String(value)),
    removeItem: (key) => storage.delete(key),
  };

  let currentLang = "en";
  window.I18N = {
    LANGS: [
      { code: "en", flag: "🇬🇧", name: "English" },
      { code: "de", flag: "🇩🇪", name: "Deutsch" },
    ],
    getLang: () => currentLang,
    setLang(code) {
      currentLang = code;
      // Simuliert I18N.apply() nach dem Sprachwechsel: die data-i18n-Options
      // von #rec-region bekommen neue Labels — retranslate() muss sie ins
      // Onboarding-Select übernehmen (Fix P1).
      const labels = REGION_LABELS[code];
      for (const option of document.getElementById("rec-region").options) {
        option.textContent = labels[option.value] || option.textContent;
      }
    },
    t: (key) => `t:${key}`,
  };

  vm.runInContext(SRC, dom.getInternalVMContext(), { filename: "onboarding.js" });
  return { window, document, storage };
}

const dispatchKey = (window, key, { shiftKey = false } = {}) =>
  window.document.dispatchEvent(
    new window.KeyboardEvent("keydown", { key, shiftKey, bubbles: true, cancelable: true })
  );

// ---- One-Shot-Flag ---------------------------------------------------------

test("One-Shot: onboarded_v1 gesetzt → IIFE returnt sofort, kein Overlay", () => {
  const { document } = bootOnboarding({ onboarded: true });
  assert.equal(document.getElementById("onboarding-overlay"), null);
  assert.equal(document.querySelector(".onboarding-overlay"), null);
  assert.equal(document.getElementById("onboarding-skip"), null);
  assert.equal(document.getElementById("onboarding-done"), null);
  // Hauptfenster bleibt unberührt.
  assert.ok(document.getElementById("main-ui-btn"));
});

// ---- close() über Skip/Done ------------------------------------------------

test("close(): Skip setzt onboarded_v1 und entfernt das Overlay", () => {
  const { document, storage } = bootOnboarding();
  assert.ok(document.getElementById("onboarding-overlay"));
  document.getElementById("onboarding-skip").click();
  assert.equal(storage.get("onboarded_v1"), "1");
  assert.equal(document.getElementById("onboarding-overlay"), null);
  assert.equal(document.querySelector(".onboarding-overlay"), null);
});

test("close(): Done setzt onboarded_v1 und entfernt das Overlay", () => {
  const { document, storage } = bootOnboarding();
  document.getElementById("onboarding-done").click();
  assert.equal(storage.get("onboarded_v1"), "1");
  assert.equal(document.getElementById("onboarding-overlay"), null);
});

// ---- Escape ----------------------------------------------------------------

test("Escape ruft close(): Flag gesetzt, Overlay weg, Listener abgebaut", () => {
  const { window, document, storage } = bootOnboarding();
  assert.ok(document.getElementById("onboarding-overlay"));
  dispatchKey(window, "Escape");
  assert.equal(storage.get("onboarded_v1"), "1");
  assert.equal(document.getElementById("onboarding-overlay"), null);
  // Listener muss abgebaut sein: zweites Escape ist ein No-Op ohne Throw.
  dispatchKey(window, "Escape");
  assert.equal(storage.get("onboarded_v1"), "1");
});

// ---- Fokusfalle ------------------------------------------------------------

test("Fokusfalle: abgerutschter Fokus (activeElement außerhalb) wird beim Tab zurückgeholt", () => {
  const { window, document } = bootOnboarding();
  const overlay = document.getElementById("onboarding-overlay");
  assert.ok(overlay);
  // Simuliert Backdrop-Klick-Folge: Fokus sitzt im Haupt-UI HINTER dem
  // modalen Overlay.
  const mainBtn = document.getElementById("main-ui-btn");
  mainBtn.focus();
  assert.equal(document.activeElement, mainBtn);
  // Tab wird abgefangen (cancelable) und der Fokus auf das ERSTE Element
  // des Dialogs gezogen — nicht in die Haupt-UI laufen lassen.
  const notDefaulted = dispatchKey(window, "Tab");
  assert.equal(notDefaulted, false, "Tab musste preventDefault bekommen");
  assert.equal(document.activeElement, document.getElementById("onboarding-lang"));
});

test("Fokusfalle: Wrap bleibt intakt (Shift+Tab am ersten → letztes, Tab am letzten → erstes)", () => {
  const { window, document } = bootOnboarding();
  const overlay = document.getElementById("onboarding-overlay");
  const focusables = overlay.querySelectorAll("button, select");
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  assert.equal(first.id, "onboarding-lang");
  assert.equal(last.id, "onboarding-done");

  first.focus();
  dispatchKey(window, "Tab", { shiftKey: true });
  assert.equal(document.activeElement, last);

  dispatchKey(window, "Tab");
  assert.equal(document.activeElement, first);
});

// ---- Accessible Names ------------------------------------------------------

test("Beide Selects tragen aria-labelledby auf existierende Block-Titel-ids", () => {
  const { document } = bootOnboarding();
  const lang = document.getElementById("onboarding-lang");
  const region = document.getElementById("onboarding-region");

  const langRef = lang.getAttribute("aria-labelledby");
  const regionRef = region.getAttribute("aria-labelledby");
  assert.equal(langRef, "onboarding-lang-title");
  assert.equal(regionRef, "onboarding-region-title");

  const langTitle = document.getElementById(langRef);
  const regionTitle = document.getElementById(regionRef);
  assert.ok(langTitle, "verknüpfte id muss existieren");
  assert.ok(regionTitle, "verknüpfte id muss existieren");
  assert.equal(langTitle.className, "onboarding-block-title");
  assert.equal(regionTitle.className, "onboarding-block-title");
});

// ---- retranslate(): Region-Optionslabels (Fix P1) --------------------------

test("Sprachwechsel zieht die kopierten Region-Optionslabels nach", () => {
  const { window, document } = bootOnboarding();
  const langSelect = document.getElementById("onboarding-lang");
  const regionSelect = document.getElementById("onboarding-region");

  assert.equal(regionSelect.options[0].textContent, "Global");
  assert.equal(regionSelect.options[1].textContent, "EU West");

  // Sprachwechsel im Overlay simulieren: #rec-region-Labels werden (per
  // I18N.apply()-Stub) frisch übersetzt, retranslate() kopiert sie ins
  // Onboarding-Select.
  langSelect.value = "de";
  langSelect.dispatchEvent(new window.Event("change", { bubbles: true }));

  assert.equal(regionSelect.options[0].textContent, "Global (DE)");
  assert.equal(regionSelect.options[1].textContent, "EU-West (DE)");
  // Werte bleiben unangetastet — nur die Labels wechseln.
  assert.equal(regionSelect.options[1].value, "EUW");
});
