// Unit tests for the first-start onboarding (ui/onboarding.js).
// onboarding.js is a classic browser script with no exports. The IIFE builds
// the overlay directly in the DOM and keeps its internals (close, onKeydown,
// retranslate) private in closures. The tests therefore check only what is
// observable: DOM state (#onboarding-overlay, aria attributes), AppStorage
// writes, and the reaction to synthetic key and change events. The harness
// follows released-interactions.test.mjs: a jsdom window with stubbed globals
// (AppStorage, I18N, Theme), with the script loaded into the window context via vm.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "onboarding.js"), "utf8");

// Minimal main-window markup: one focusable element outside the overlay (for
// the focus trap), and the #rec-region select, from which onboarding copies its
// option labels.
const BASE_HTML = `<!doctype html><html><body>
  <button id="main-ui-btn" type="button">Haupt-UI</button>
  <select id="rec-region">
    <option value="GLOBAL">Global</option>
    <option value="EUW">EU West</option>
  </select>
</body></html>`;

// Region labels per stub language. They simulate what I18N.apply() does to the
// static #rec-region markup when setLang() changes the language.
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
      // Simulates I18N.apply() after a language change: the data-i18n options of
      // #rec-region get new labels, and retranslate() must copy them into the
      // onboarding select.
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

test("One-Shot: onboarded_v1 gesetzt → IIFE returnt sofort, kein Overlay", () => {
  const { document } = bootOnboarding({ onboarded: true });
  assert.equal(document.getElementById("onboarding-overlay"), null);
  assert.equal(document.querySelector(".onboarding-overlay"), null);
  assert.equal(document.getElementById("onboarding-skip"), null);
  assert.equal(document.getElementById("onboarding-done"), null);
  // The main window is left untouched.
  assert.ok(document.getElementById("main-ui-btn"));
});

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

test("Escape ruft close(): Flag gesetzt, Overlay weg, Listener abgebaut", () => {
  const { window, document, storage } = bootOnboarding();
  assert.ok(document.getElementById("onboarding-overlay"));
  dispatchKey(window, "Escape");
  assert.equal(storage.get("onboarded_v1"), "1");
  assert.equal(document.getElementById("onboarding-overlay"), null);
  // The listener must be removed: a second Escape is a no-op and does not throw.
  dispatchKey(window, "Escape");
  assert.equal(storage.get("onboarded_v1"), "1");
});

test("Fokusfalle: abgerutschter Fokus (activeElement außerhalb) wird beim Tab zurückgeholt", () => {
  const { window, document } = bootOnboarding();
  const overlay = document.getElementById("onboarding-overlay");
  assert.ok(overlay);
  // Simulates the state after a backdrop click: focus sits in the main UI,
  // behind the modal overlay.
  const mainBtn = document.getElementById("main-ui-btn");
  mainBtn.focus();
  assert.equal(document.activeElement, mainBtn);
  // Tab is intercepted (cancelable) and focus moves to the FIRST element of the
  // dialog, instead of letting it reach the main UI.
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

test("Sprachwechsel zieht die kopierten Region-Optionslabels nach", () => {
  const { window, document } = bootOnboarding();
  const langSelect = document.getElementById("onboarding-lang");
  const regionSelect = document.getElementById("onboarding-region");

  assert.equal(regionSelect.options[0].textContent, "Global");
  assert.equal(regionSelect.options[1].textContent, "EU West");

  // Simulates a language change in the overlay. The #rec-region labels are
  // retranslated by the I18N.apply() stub, and retranslate() copies them into the
  // onboarding select.
  langSelect.value = "de";
  langSelect.dispatchEvent(new window.Event("change", { bubbles: true }));

  assert.equal(regionSelect.options[0].textContent, "Global (DE)");
  assert.equal(regionSelect.options[1].textContent, "EU-West (DE)");
  // The values stay unchanged. Only the labels change.
  assert.equal(regionSelect.options[1].value, "EUW");
});
