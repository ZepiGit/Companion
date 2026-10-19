#!/usr/bin/env node
// Generiert die drei Standalone-HTMLs aus den LIVE-Quellen in ui/.
// Einzige Wahrheitsquelle ist ui/** — die HTMLs sind reine Artefakte.
//
//   node scripts/build-standalone.mjs           einmal bauen
//   node scripts/build-standalone.mjs --watch   bei jeder Quelltextaenderung neu bauen
//   node scripts/build-standalone.mjs --check   Exit 1, wenn Artefakte veraltet sind
//
// Jedes Artefakt traegt einen Hash aller Eingaben (data-source-hash am <html>),
// damit "veraltet" pruefbar ist statt geraten werden zu muss.

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (rel) => fs.readFileSync(path.join(repo, rel), "utf8");
const readBin = (rel) => fs.readFileSync(path.join(repo, rel));

const OPEN = "<" + "script>";
const CLOSE = "</" + "script>";
// Ein "</script>" im JS-Text wuerde den umgebenden Tag vorzeitig schliessen.
const escapeForInline = (code) => code.split("</" + "script").join("<\\/" + "script");
const tag = (code) => OPEN + "\n" + escapeForInline(code) + "\n" + CLOSE;

const CSS_FILES = ["tokens.css", "style.css", "themes.css", "variants.css", "settings.css", "profile.css", "terminal.css", "draft.css", "loading-view.css", "jungle-tracker.css", "overlay-cards.css", "item-diff.css", "jungle-route.css"];
const JS_FILES = [
  "chart.umd.js", "shared.js", "i18n.js", "theme.js", "dom.js", "overlay-control.js", "overlay-cards.js", "augment-selection.js", "probuilds.js",
  "window-chrome.js", "tab-router.js", "live-matchup.js", "profile-view.js",
  "main.js", "trends.js", "loading-view.js", "pet.js", "minimap-geometry.js", "minimap-timers.js", "item-diff.js", "ward-counter.js",
  "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "jungle-tracker.js", "overlay.js", "loadscreen.js", "storage.js",
];
const HTML_FILES = ["index.html", "overlay.html", "loadscreen.html"];
const TOOL_FILES = [
  "tools/standalone/backend.js",
  "tools/standalone/loldata-fallback.js",
  "tools/standalone/asset-shim.js",
];

const OUTPUTS = {
  main: "lolcompanion_app.html",
  overlay: "lolcompanion_overlay.html",
  loadscreen: "lolcompanion_loadscreen.html",
};

function assetInventory() {
  const out = [];
  const walk = (rel) => {
    for (const entry of fs.readdirSync(path.join(repo, rel), { withFileTypes: true })) {
      const child = rel + "/" + entry.name;
      if (entry.isDirectory()) walk(child);
      else if (!entry.name.endsWith(".md")) out.push(child);
    }
  };
  walk("ui/previews");
  walk("ui/assets");
  return out;
}

function sourceInventory() {
  const files = [
    ...CSS_FILES.map((f) => "ui/" + f),
    ...JS_FILES.map((f) => "ui/" + f),
    ...HTML_FILES.map((f) => "ui/" + f),
    ...TOOL_FILES,
    "scripts/build-standalone.mjs",
    ...assetInventory(),
  ];
  return files.sort();
}

function sourceHash() {
  const hash = crypto.createHash("sha256");
  for (const rel of sourceInventory()) {
    hash.update(rel);
    hash.update(readBin(rel));
  }
  return hash.digest("hex").slice(0, 16);
}

// Alle lokalen Bild-Assets als Data-URI einbetten: previews/ UND assets/
// (Provider-Icons, Rang-Icons). Ohne assets/ bleiben ~32 Bilder tot.
function assetDataUris() {
  const mimeOf = (f) =>
    f.endsWith(".svg") ? "image/svg+xml"
      : f.endsWith(".jpg") || f.endsWith(".jpeg") ? "image/jpeg"
      : f.endsWith(".ico") ? "image/x-icon"
      : "image/png";
  const map = {};
  for (const rel of assetInventory()) {
    // ui/previews/x.svg -> previews/x.svg ; ui/assets/ranks/y.svg -> assets/ranks/y.svg
    const key = rel.replace(/^ui\//, "");
    map[key] = "data:" + mimeOf(rel) + ";base64," + readBin(rel).toString("base64");
  }
  // Laengste Keys zuerst ersetzen, damit Teilpfade nichts zerschneiden.
  return Object.fromEntries(Object.entries(map).sort((a, b) => b[0].length - a[0].length));
}

// storage.js bleibt 1:1 — nur der dynamische boot() entfaellt, weil die
// Entrypoint-Skripte in der Einzeldatei bereits inline stehen. Alles andere
// (Change-Event-Form, pending/remote-Logik, degraded-Fallback) bleibt echt.
function standaloneStorage() {
  const src = read("ui/storage.js");
  const bootTail =
    "  const entrypoint = document.currentScript?.dataset.entry;\n" +
    "  if (entrypoint) boot(entrypoint);";
  if (!src.includes(bootTail)) {
    throw new Error("storage.js: boot()-Aufruf nicht gefunden — Generator an storage.js anpassen.");
  }
  return src.replace(
    bootTail,
    [
      "  // [standalone] boot() laedt die Entrypoint-Skripte per script.src nach;",
      "  // in der Einzeldatei liegen sie bereits inline. Deshalb nur init() + Loader.",
      "  window.__APP_STORAGE_BOOTSTRAP__ = async () => {",
      '    try { await AppStorage.init(); } catch (e) { console.error("AppStorage.init failed", e); }',
      '    const loader = document.getElementById("app-loading-screen");',
      '    if (loader) { loader.classList.add("fade-out"); setTimeout(() => loader.remove(), 600); }',
      "  };",
    ].join("\n")
  );
}

function build() {
  const hash = sourceHash();
  const assets = assetDataUris();
  const assetShim = read("tools/standalone/asset-shim.js");
  // Nur die dynamisch zusammengesetzten Pfade (assets/ranks, assets/providers)
  // brauchen die Laufzeit-Map. previews/* sind bereits als Text ersetzt und
  // wuerden hier nur ~2 MB pro Datei doppelt einbetten.
  const runtimeAssets = Object.fromEntries(
    Object.entries(assets).filter(([key]) => key.startsWith("assets/"))
  );
  const assetMapScript = OPEN + "window.__STANDALONE_ASSETS__=" + JSON.stringify(runtimeAssets) + ";" + CLOSE;
  const backend = read("tools/standalone/backend.js");
  const fallback = read("tools/standalone/loldata-fallback.js");
  const storage = standaloneStorage();
  const initCall = OPEN + "window.__APP_STORAGE_BOOTSTRAP__ && window.__APP_STORAGE_BOOTSTRAP__();" + CLOSE;
  const js = Object.fromEntries(JS_FILES.map((f) => [f, read("ui/" + f)]));
  const css = Object.fromEntries(CSS_FILES.map((f) => [f, read("ui/" + f)]));

  const banner = (entry) =>
    "<!-- Generiert von scripts/build-standalone.mjs aus ui/** — nicht von Hand editieren.\n" +
    "     Entry: " + entry + " | Quell-Hash: " + hash + "\n" +
    "     Neu bauen: npm run standalone -->";

  // Reihenfolge exakt wie ENTRYPOINTS in ui/storage.js.
  const chain = (entryScripts) =>
    [
      assetMapScript,
      tag(assetShim),
      tag(backend),
      tag(storage),
      initCall,
      tagAssets(js["shared.js"]),
      tag(fallback),
      // Wie in ui/storage.js: Die Main-Karten werden synchron direkt nach overlay-cards.js
      // gemountet, damit loading-view.js (bindet einmalig auf vorhandene IDs) sie findet.
      ...entryScripts.flatMap((f) => f === "overlay-cards.js"
        ? [tagAssets(js[f]), tag('window.OverlayCards.mount(document.getElementById("overlay-cards-host"));')]
        : [tagAssets(js[f])]),
    ].join("\n");

  const inlineCss = (html) => {
    for (const f of CSS_FILES) {
      html = html.replace('<link rel="stylesheet" href="' + f + '" />', "<style>" + css[f] + "</style>");
    }
    return html;
  };
  // WICHTIG: Assets werden in HTML-Shell und JS-Quellen ersetzt, NIEMALS in
  // assetMapScript — sonst ueberschreibt die Ersetzung die Keys der Map selbst
  // und der Laufzeit-Shim findet nichts mehr.
  const inlineAssets = (text) => {
    for (const [rel, uri] of Object.entries(assets)) text = text.split(rel).join(uri);
    return text;
  };
  const tagAssets = (code) => tag(inlineAssets(code));
  const stamp = (html, entry) =>
    html
      .replace("<html", banner(entry) + "\n<html")
      .replace(/<html([^>]*)>/, '<html$1 data-standalone="' + entry + '" data-source-hash="' + hash + '">');

  // ---- main ----
  let main = inlineAssets(inlineCss(read("ui/index.html")))
    .replace("<" + 'script src="chart.umd.js"></' + "script>", tag(js["chart.umd.js"]))
    .replace(
      "<" + 'script src="storage.js" data-entry="main"></' + "script>",
      chain(["i18n.js", "theme.js", "dom.js", "overlay-control.js", "overlay-cards.js", "augment-selection.js", "loading-view.js", "probuilds.js", "window-chrome.js", "tab-router.js", "live-matchup.js", "profile-view.js", "minimap-geometry.js", "minimap-timers.js", "jungle-tracker.js", "main.js", "trends.js", "pet.js"])
    );
  main = stamp(main, "main");

  // ---- overlay ----
  let overlay = inlineAssets(inlineCss(read("ui/overlay.html"))).replace(
    "<" + 'script src="storage.js" data-entry="overlay"></' + "script>",
    chain(["theme.js", "i18n.js", "dom.js", "overlay-control.js", "augment-selection.js", "minimap-geometry.js", "minimap-timers.js",
      "item-diff.js", "ward-counter.js", "inhibitor-timers.js", "aram-heal-timers.js", "jungle-route.js", "jungle-tracker.js", "overlay.js"])
  );
  // Ingame liegt das Spiel hinter dem transparenten Fenster; standalone waere
  // sonst nichts zu sehen.
  overlay = overlay.replace(
    "</head>",
    "<style>html,body{background:radial-gradient(circle at 30% 25%,#16323c,#050a0e 70%)!important;}</style>\n</head>"
  );
  overlay = stamp(overlay, "overlay");

  // ---- loadscreen ----
  let loadscreen = inlineAssets(read("ui/loadscreen.html")).replace(
    "<" + 'script src="storage.js" data-entry="loadscreen"></' + "script>",
    chain(["i18n.js", "dom.js", "overlay-control.js", "loadscreen.js"])
  );
  loadscreen = loadscreen.replace(
    "</head>",
    "<style>html,body{background:linear-gradient(180deg,#0a1428,#010a13 60%)!important;}</style>\n</head>"
  );
  loadscreen = stamp(loadscreen, "loadscreen");

  return { hash, files: { [OUTPUTS.main]: main, [OUTPUTS.overlay]: overlay, [OUTPUTS.loadscreen]: loadscreen } };
}

function writeAll({ hash, files }) {
  for (const [name, html] of Object.entries(files)) fs.writeFileSync(path.join(repo, name), html, "utf8");
  return { hash, sizes: Object.fromEntries(Object.entries(files).map(([n, h]) => [n, h.length])) };
}

function checkFresh() {
  const hash = sourceHash();
  const stale = [];
  for (const name of Object.values(OUTPUTS)) {
    const file = path.join(repo, name);
    if (!fs.existsSync(file)) { stale.push(name + " (fehlt)"); continue; }
    const head = fs.readFileSync(file, "utf8").slice(0, 800);
    if (!head.includes('data-source-hash="' + hash + '"')) stale.push(name + " (veraltet)");
  }
  return { hash, stale };
}

const args = process.argv.slice(2);
if (args.includes("--check")) {
  const { hash, stale } = checkFresh();
  if (stale.length) {
    console.error("Standalone-HTMLs sind nicht synchron mit ui/** (Hash " + hash + "):");
    for (const s of stale) console.error("  - " + s);
    console.error("Beheben mit: npm run standalone");
    process.exit(1);
  }
  console.log("Standalone-HTMLs sind synchron (Hash " + hash + ").");
} else if (args.includes("--watch")) {
  const run = () => {
    try {
      const r = writeAll(build());
      console.log(new Date().toLocaleTimeString() + "  neu gebaut, Hash " + r.hash);
    } catch (e) {
      console.error("Build fehlgeschlagen:", e.message);
    }
  };
  run();
  let timer = null;
  const schedule = () => { clearTimeout(timer); timer = setTimeout(run, 120); };
  for (const dir of ["ui", "ui/previews", "tools/standalone"]) {
    fs.watch(path.join(repo, dir), { persistent: true }, schedule);
  }
  console.log("Beobachte ui/, ui/previews/, tools/standalone/ — Strg+C beendet.");
} else {
  console.log(JSON.stringify(writeAll(build()), null, 2));
}
