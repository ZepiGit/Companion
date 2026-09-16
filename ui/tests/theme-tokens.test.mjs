/* Regressionsschutz für das gemeinsame Token-System (tokens.css + themes.css).
   Hält zwei Zusagen fest, die sich sonst still wieder verlieren:
   1) Zustands-Token, die Komponenten konsumieren, sind definiert — ein
      undefiniertes --bg-active rendert transparent, ein ausgewähltes Element
      sieht dann unausgewählt aus.
   2) --off (Tertiärtext: Placeholder, Leerzustände, Rang-Labels) erfüllt in
      JEDEM Theme das WCAG-AA-Minimum von 4.5:1 gegen die Fläche, auf der es
      steht — inklusive der dunkelsten Karte (--card-hi). */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const read = (...parts) => readFileSync(join(root, ...parts), "utf8");

const tokens = read("ui", "tokens.css");
const themes = read("ui", "themes.css");
const styles = read("ui", "style.css");

/* ---- WCAG-Kontrast (relative Luminanz nach WCAG 2.x) --------------------- */
function toRgb(hex) {
  const raw = hex.trim().replace("#", "");
  const full = raw.length === 3 ? raw.split("").map((c) => c + c).join("") : raw;
  return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16));
}
function channel(value) {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}
function luminance(rgb) {
  return 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2]);
}
function contrast(a, b) {
  const [x, y] = [luminance(toRgb(a)), luminance(toRgb(b))];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/* ---- Token-Werte je Theme einsammeln ------------------------------------ */
function declaredIn(block, name) {
  const match = block.match(new RegExp(`${name}\\s*:\\s*([^;]+);`));
  return match ? match[1].trim() : null;
}
const rootBlock = tokens.slice(tokens.indexOf(":root {"), tokens.indexOf("}", tokens.indexOf(":root {")));
const themeBlocks = { pro: rootBlock };
for (const match of themes.matchAll(/:root\[data-theme="([a-z]+)"\]\s*\{([^}]*)\}/g)) {
  themeBlocks[match[1]] = match[2];
}

test("tokens.css definiert die Zustands-Token, die Komponenten konsumieren", () => {
  for (const name of ["--bg-active", "--bg-hover", "--text-secondary"]) {
    assert.ok(
      declaredIn(rootBlock, name),
      `${name} fehlt in :root — Konsumenten rendern sonst transparent`,
    );
  }
  // Aliase, keine zweite Palette: sie zeigen auf bestehende Token und ziehen
  // damit in jedem Theme automatisch mit.
  assert.match(declaredIn(rootBlock, "--bg-active"), /var\(--accent-dim\)/);
  assert.match(declaredIn(rootBlock, "--bg-hover"), /var\(--hover\)/);
  assert.match(declaredIn(rootBlock, "--text-secondary"), /var\(--muted\)/);
});

test("jedes Theme, das --accent-dim/--hover/--muted überschreibt, versorgt damit auch die Aliase", () => {
  for (const [name, block] of Object.entries(themeBlocks)) {
    if (name === "pro") continue;
    for (const base of ["--accent-dim", "--hover", "--muted"]) {
      assert.ok(declaredIn(block, base), `Theme "${name}" überschreibt ${base} nicht`);
    }
  }
});

test("Terminal (vormals EL Weather) hält die parser-flache rote Terminal-Palette fest", () => {
  const block = themeBlocks.terminal;
  assert.ok(block, "Theme terminal fehlt oder sein erster Token-Block ist nicht parser-flach");
  const expected = {
    "--bg": "#000000",
    "--bg2": "#000000",
    "--card": "#0A0A0A",
    "--card-hi": "#111111",
    "--line": "#222222",
    "--line-soft": "#181818",
    "--line-strong": "#2A2A2A",
    "--text": "#FFFFFF",
    "--muted": "#8c8c8c",
    "--off": "#848484",
    "--accent": "#FF4444",
    "--accent2": "#FF6B6B",
    "--accent2-strong": "#FFB0B0",
    "--accent-grad": "linear-gradient(#FF4444, #AA2222)",
    "--danger": "#f06d6d",
  };
  for (const [name, value] of Object.entries(expected)) {
    assert.equal(declaredIn(block, name), value, `Terminal ${name}`);
  }
});

test("--off erfüllt WCAG AA (4.5:1) auf allen Flächen — in jedem Theme", () => {
  const surfaces = ["--bg", "--bg2", "--card", "--card-hi"];
  for (const [name, block] of Object.entries(themeBlocks)) {
    const off = declaredIn(block, "--off");
    assert.ok(off, `Theme "${name}" definiert --off nicht`);
    for (const surface of surfaces) {
      const value = declaredIn(block, surface);
      // Glass nutzt für die erhöhten Flächen rgba() über --bg; solche Werte
      // lassen sich hier nicht statisch messen und werden übersprungen.
      if (!value || !value.startsWith("#")) continue;
      const ratio = contrast(off, value);
      assert.ok(
        ratio >= 4.5,
        `Theme "${name}": --off ${off} auf ${surface} ${value} = ${ratio.toFixed(2)}:1 (<4.5:1)`,
      );
    }
  }
});

test("--muted erfüllt WCAG AA (4.5:1) auf allen Flächen — in jedem Theme", () => {
  const surfaces = ["--bg", "--bg2", "--card", "--card-hi"];
  for (const [name, block] of Object.entries(themeBlocks)) {
    const muted = declaredIn(block, "--muted");
    assert.ok(muted, `Theme "${name}" definiert --muted nicht`);
    for (const surface of surfaces) {
      const value = declaredIn(block, surface);
      if (!value || !value.startsWith("#")) continue;
      const ratio = contrast(muted, value);
      assert.ok(
        ratio >= 4.5,
        `Theme "${name}": --muted ${muted} auf ${surface} ${value} = ${ratio.toFixed(2)}:1 (<4.5:1)`,
      );
    }
  }
});

test("prefers-reduced-motion schaltet Dauern global ab, nicht nur scroll-behavior", () => {
  const guard = tokens.slice(tokens.indexOf("@media (prefers-reduced-motion: reduce)"));
  for (const property of ["animation-duration", "transition-duration", "scroll-behavior"]) {
    assert.match(guard, new RegExp(`${property}:[^;]+!important`));
  }
  // style.css darf seine gezielten Downgrades behalten; sie dürfen nur nicht
  // verschwinden, ohne dass es jemand merkt.
  assert.ok(
    styles.split("@media (prefers-reduced-motion: reduce)").length - 1 >= 5,
    "style.css hat seine komponentenspezifischen reduced-motion-Blöcke verloren",
  );
});
