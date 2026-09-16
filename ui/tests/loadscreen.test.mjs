// Ladebildschirm-Spur (ui/loadscreen.js): Sichtbarkeits- und Geometrie-
// Vertrag. Das Skript ist eine IIFE ohne Exporte; beobachtbar sind das
// hidden-Attribut der #stage, die gerenderten .trk-Spuren und ihre
// Positionen. Der Tauri-Event-Kanal wird gestubbt, damit das Skript sein
// loading-screen-Event genau wie in Produktion über `listen` empfängt.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SRC = readFileSync(join(__dirname, "..", "loadscreen.js"), "utf8");
const SHARED = readFileSync(join(__dirname, "..", "shared.js"), "utf8");
const DOM = readFileSync(join(__dirname, "..", "dom.js"), "utf8");

function roster() {
  return Array.from({ length: 10 }, (_, i) => ({
    team: i < 5 ? 1 : 2,
    slot: i % 5,
    self: i === 2,
    championId: 100 + i,
    name: `P${i}`,
    tier: "GOLD",
    division: "II",
    mainRole: ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"][i % 5],
  }));
}

function boot({ width, height, storage = new Map() } = {}) {
  const dom = new JSDOM(`<!doctype html><html><body><div id="stage" hidden></div></body></html>`, {
    url: "https://tauri.localhost/",
    pretendToBeVisual: true,
    runScripts: "outside-only",
  });
  const { window } = dom;
  Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
  const listeners = new Map();
  window.AppStorage = {
    getItem: (key) => (storage.has(key) ? storage.get(key) : null),
    setItem: (key, value) => storage.set(String(key), String(value)),
    removeItem: (key) => storage.delete(key),
    addEventListener: (type, fn) => listeners.set(type, fn),
  };
  window.I18N = { t: (key) => key };
  let receive = null;
  window.__TAURI__ = {
    event: { listen: (_name, fn) => { receive = fn; return Promise.resolve(() => {}); } },
    core: { invoke: () => Promise.resolve(null) },
  };
  const ctx = dom.getInternalVMContext();
  // dom.js (el/$) und shared.js (LolData.loadingCalibration) wie im Fenster.
  vm.runInContext(DOM, ctx, { filename: "dom.js" });
  vm.runInContext(SHARED, ctx, { filename: "shared.js" });
  vm.runInContext(SRC, ctx, { filename: "loadscreen.js" });
  return {
    window,
    stage: window.document.getElementById("stage"),
    storage,
    emit: (payload) => receive({ payload }),
    storageChange: (key) => listeners.get("change")?.({ key }),
  };
}

test("16:9-Fenster rendert zehn Spuren, eigenes Team oben, Lane-Gegner markiert", async () => {
  const app = boot({ width: 1920, height: 1080 });
  await new Promise((r) => setTimeout(r, 0));
  app.emit({ active: true, generation: 1, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, false);
  const tracks = [...app.stage.querySelectorAll(".trk")];
  assert.equal(tracks.length, 10);
  // Eigenes Team (1) steht in der oberen Reihe, Gegner unten.
  const top = (trk) => parseFloat(trk.style.top);
  assert.ok(tracks.filter((t) => t.dataset.team === "1").every((t) => top(t) < top(tracks.find((o) => o.dataset.team === "2"))));
  assert.equal(app.stage.querySelectorAll(".trk.lane").length, 1, "genau ein Lane-Gegner (gleiche Hauptrolle)");
  // Skalierung folgt der Fensterhöhe: 1080/1440.
  assert.equal(app.window.document.documentElement.style.getPropertyValue("--s"), String(1080 / 1440));
});

test("abweichendes Format zeigt ohne Kalibrierung nichts (fail closed), mit Kalibrierung das zentrierte Raster", async () => {
  const storage = new Map();
  const app = boot({ width: 2560, height: 1080, storage });
  await new Promise((r) => setTimeout(r, 0));
  app.emit({ active: true, generation: 1, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, true, "21:9 ohne Kalibrierung: keine geratene Spur");

  storage.set("loadingCalibration_v1", JSON.stringify({ enabled: true, scale: 100, x: 0, y: 0 }));
  app.storageChange("loadingCalibration_v1");
  assert.equal(app.stage.hidden, false);
  const first = app.stage.querySelector('.trk[data-team="1"][data-slot="0"]');
  // Basisraster 2560×1440 auf 2560×1080: Skalierung 0.75, horizontal um (2560-1920)/2 zentriert.
  const scale = 0.75;
  assert.equal(parseFloat(first.style.left), (2560 - 2560 * scale) / 2 + 316 * scale + scale);

  // Versatz verschiebt alle Spuren gleich; Werte außerhalb der Grenzen werden gekappt.
  storage.set("loadingCalibration_v1", JSON.stringify({ enabled: true, scale: 999, x: 10, y: -500 }));
  app.storageChange("loadingCalibration_v1");
  const clamped = app.stage.querySelector('.trk[data-team="1"][data-slot="0"]');
  const maxScale = 0.75 * 2; // scale wird auf 200 % gekappt
  assert.equal(parseFloat(clamped.style.left), (2560 - 2560 * maxScale) / 2 + 2560 * 0.1 + 316 * maxScale + maxScale);
  // y wird auf -50 % gekappt, nicht auf -500 %.
  assert.equal(parseFloat(clamped.style.top), (1080 - 1440 * maxScale) / 2 - 1080 * 0.5 + (91 + 4) * maxScale);
});

test("veraltete oder beendete Sessions reaktivieren die Spur nie", async () => {
  const app = boot({ width: 1920, height: 1080 });
  await new Promise((r) => setTimeout(r, 0));
  app.emit({ active: true, generation: 2, revision: 3, players: roster() });
  assert.equal(app.stage.hidden, false);
  // Ältere Revision derselben Generation und ältere Generation: ignoriert.
  app.emit({ active: false, generation: 2, revision: 2 });
  app.emit({ active: false, generation: 1, revision: 9 });
  assert.equal(app.stage.hidden, false);
  // Ende der Session räumt; ein späteres aktives Paket derselben Generation bleibt tot.
  app.emit({ active: false, generation: 2, revision: 4 });
  assert.equal(app.stage.hidden, true);
  app.emit({ active: true, generation: 2, revision: 5, players: roster() });
  assert.equal(app.stage.hidden, true);
  // Erst die nächste Generation zeigt wieder.
  app.emit({ active: true, generation: 3, revision: 1, players: roster() });
  assert.equal(app.stage.hidden, false);
});
