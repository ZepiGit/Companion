// Regression tests for the DOM image helpers. A failed image must neither
// reload the current page (`src=""`) nor show the browser's broken-image glyph.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import test from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";

const __dirname = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(__dirname, "..", "dom.js"), "utf8");

function harness() {
  const dom = new JSDOM("<!doctype html><body><div id=log></div></body>", {
    runScripts: "outside-only",
    url: "https://tauri.localhost/",
  });
  dom.window.eval(`${source}\nglobalThis.__imgEl = imgEl;\nglobalThis.__setImgSrc = setImgSrc;`);
  return dom.window;
}

test("imgEl lässt bei fehlender URL das src-Attribut weg", () => {
  const window = harness();
  const image = window.__imgEl(null, null, "Unbekanntes Symbol");

  assert.equal(image.hasAttribute("src"), false);
  assert.equal(image.hasAttribute("class"), false);
  assert.equal(image.hidden, true);
  assert.equal(image.alt, "Unbekanntes Symbol");
});

test("imgEl blendet ein endgültig fehlgeschlagenes Bild statt Broken-Image-Glyph aus", async () => {
  const window = harness();
  const image = window.__imgEl("https://ddragon.leagueoflegends.com/missing.png", "asset", "Symbol");
  window.document.body.appendChild(image);

  image.dispatchEvent(new window.Event("error"));
  await new Promise((resolve) => window.setTimeout(resolve, 900));
  image.dispatchEvent(new window.Event("error"));

  assert.equal(image.hasAttribute("src"), false);
  assert.equal(image.hidden, true);
  assert.equal(image.classList.contains("img-missing"), true);
});

test("ein alter Bild-Retry überschreibt keine neuere Quelle", async () => {
  const window = harness();
  const image = window.__imgEl("https://ddragon.leagueoflegends.com/old.png", "asset", "Symbol");
  window.document.body.appendChild(image);
  image.dispatchEvent(new window.Event("error"));
  window.__setImgSrc(image, "https://ddragon.leagueoflegends.com/new.png");

  await new Promise((resolve) => window.setTimeout(resolve, 900));
  assert.equal(image.src, "https://ddragon.leagueoflegends.com/new.png");
});

test("imgEl wechselt nach dem begrenzten Primär-Retry auf die Bild-Fallbackquelle", async () => {
  const window = harness();
  const fallback = "https://raw.communitydragon.org/latest/fallback.jpg";
  const image = window.__imgEl(
    "https://ddragon.leagueoflegends.com/missing.png",
    "asset",
    "Symbol",
    fallback,
  );
  window.document.body.appendChild(image);

  image.dispatchEvent(new window.Event("error"));
  await new Promise((resolve) => window.setTimeout(resolve, 900));
  image.dispatchEvent(new window.Event("error"));

  assert.equal(image.src, fallback);
  assert.equal(image.hidden, false);
  assert.equal(image.classList.contains("img-missing"), false);
});
