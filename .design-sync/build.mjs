/**
 * Design-Sync-Build für LoLCompanion — Tokens-only Design System.
 *
 * Warum ein eigenes Skript statt package-build.mjs: LoLCompanion ist eine
 * Vanilla-HTML/CSS/JS-Tauri-App ohne React, ohne dist/, ohne .d.ts-Exporte.
 * Der Standard-Konverter setzt ein React-Paket voraus. Die design-sync-SKILL
 * erlaubt für genau diesen Fall ("a repo genuinely outside the converter's
 * envelope") das Erzeugen des Layouts mit den Mitteln des Repos — die Gates
 * bleiben, aber es gibt hier keine Komponenten-Previews zu graden, weil es
 * keine Komponenten gibt.
 *
 * Ausgabe-Layout (der Vertrag, den die claude.ai/design-App liest):
 *   styles.css          Entry — nur dessen @import-Hülle erreicht Entwürfe
 *   tokens/tokens.css   alle Design-Tokens (aus ui/tokens.css)
 *   tokens/themes.css   4 Alternativ-Themes (aus ui/themes.css)
 *   _ds_bundle.css      Komponenten-Stylesheet (Kopie von ui/style.css)
 *   grid-overlay.css    Ausrichtungshilfe (DS-only, nicht aus ui/)
 *   README.md           Conventions-Header für den Design-Agenten
 *   _ds_needs_recompile Sentinel, der den Self-Check der App auslöst
 *
 * _ds_bundle.js wird NICHT neu erzeugt: es ist ein leerer Bundle-Body
 * (components: []) und im Projekt bereits korrekt vorhanden.
 */
import { mkdirSync, copyFileSync, writeFileSync, readFileSync, rmSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..');
const out = join(repo, 'ds-bundle');

// Sicherheitsnetz analog [OUT_UNSAFE]: nur ein Verzeichnis namens ds-bundle
// darf gelöscht werden, niemals das Repo-Root oder etwas darüber.
if (existsSync(out)) {
  if (!out.endsWith('ds-bundle')) throw new Error(`refusing to rm ${out}`);
  rmSync(out, { recursive: true });
}
mkdirSync(join(out, 'tokens'), { recursive: true });

/** Quelle → Ziel im Bundle.
 *
 * Die App lädt SIEBEN Stylesheets (siehe <link>-Reihenfolge in ui/index.html).
 * Ein früherer Sync hatte nur drei davon übertragen — variants/index/settings/
 * profile fehlten, allein profile.css mit 52 KB. Ergebnis: das DS beschrieb
 * knapp die Hälfte der App. Wer hier etwas ergänzt, muss es AUCH in
 * APP_STYLESHEETS unten eintragen, sonst wird es nicht importiert. */
const copies = [
  ['ui/tokens.css', 'tokens/tokens.css'],
  ['ui/themes.css', 'tokens/themes.css'],
  ['ui/style.css', '_ds_bundle.css'],
  ['ui/variants.css', 'variants.css'],
  ['ui/index.css', 'index.css'],
  ['ui/settings.css', 'settings.css'],
  ['ui/profile.css', 'profile.css'],
  ['.design-sync/grid-overlay.css', 'grid-overlay.css'],
];
for (const [src, dst] of copies) {
  const from = join(repo, src);
  if (!existsSync(from)) throw new Error(`[NO_SRC] ${src} fehlt`);
  copyFileSync(from, join(out, dst));
  console.log(`  copy  ${src} → ${dst}`);
}

// Entry-Stylesheet. Die Reihenfolge spiegelt die <link>-Folge in
// ui/index.html EINS ZU EINS — sie ist bedeutungstragend (themes.css
// überschreibt absichtlich Feintuning, profile.css kommt zuletzt). Ein
// Umsortieren erzeugt Kaskadenkonflikte, die in der App nicht existieren.
// Entwürfe erhalten NUR diese @import-Hülle — was hier nicht verlinkt ist,
// existiert für ein gerendertes Design nicht.
const APP_STYLESHEETS = [
  'tokens/tokens.css',  // ui/tokens.css
  '_ds_bundle.css',     // ui/style.css
  'tokens/themes.css',  // ui/themes.css
  'variants.css',
  'index.css',
  'settings.css',
  'profile.css',
];
writeFileSync(join(out, 'styles.css'),
  `/* LoLCompanion design system — entry stylesheet.
   Import order mirrors the <link> order in ui/index.html exactly, so the
   cascade here matches the real app. The grid overlay is appended last: it is
   a design-system review aid and has no counterpart in the app. */
${APP_STYLESHEETS.map(f => `@import url("${f}");`).join('\n')}
@import url("grid-overlay.css");
`);
console.log(`  write styles.css (${APP_STYLESHEETS.length} App-Stylesheets + Grid)`);

// Conventions-Header → README. Der Design-Agent bekommt diese Datei in den
// Systemprompt; sie ist seine einzige Anleitung zu diesem Design-System.
const conventions = join(here, 'conventions.md');
if (!existsSync(conventions)) throw new Error('[NO_CONVENTIONS] .design-sync/conventions.md fehlt');
copyFileSync(conventions, join(out, 'README.md'));
console.log('  write README.md (aus .design-sync/conventions.md)');

// Sentinel: fenced die Manifest-/Kopiermaschinerie der App während des
// Uploads und löst beim nächsten Öffnen den Self-Check aus.
writeFileSync(join(out, '_ds_needs_recompile'), JSON.stringify({ by: 'design-sync-cli' }));
console.log('  write _ds_needs_recompile');

// ── Validierung (die Gates, die hier greifen) ──────────────────────────────
const errs = [];
const entry = readFileSync(join(out, 'styles.css'), 'utf8');

// [CSS_IMPORT_MISSING]: jede @import-Referenz muss auf Platte existieren.
for (const m of entry.matchAll(/@import url\("([^"]+)"\)/g)) {
  if (!existsSync(join(out, m[1]))) errs.push(`[CSS_IMPORT_MISSING] styles.css → ${m[1]}`);
}
// [CSS_BUNDLE_UNREACHABLE]: Komponenten-CSS muss aus styles.css erreichbar sein.
if (!entry.includes('_ds_bundle.css')) errs.push('[CSS_BUNDLE_UNREACHABLE] styles.css importiert _ds_bundle.css nicht');

// [APP_COVERAGE] — der Grund, warum dieses Gate existiert:
// Ein früherer Sync übertrug nur 3 der 7 Stylesheets, die die App lädt. Das
// fiel niemandem auf, weil das DS für sich betrachtet plausibel aussah. Statt
// die Liste von Hand zu pflegen, wird sie aus ui/index.html abgeleitet — die
// einzige Quelle, die nicht lügen kann, weil die App selbst danach rendert.
const indexHtml = readFileSync(join(repo, 'ui/index.html'), 'utf8');
const appCss = [...indexHtml.matchAll(/href="([^"]+\.css)"/g)].map(m => m[1]);
// tokens/themes liegen im Bundle unter tokens/, der Rest flach.
const covered = new Set(APP_STYLESHEETS.map(f => f.replace(/^tokens\//, '')
  .replace('_ds_bundle.css', 'style.css')));
const missing = appCss.filter(f => !covered.has(f));
if (missing.length) {
  errs.push(`[APP_COVERAGE] ui/index.html lädt ${appCss.length} Stylesheets, im DS fehlen: ${missing.join(', ')}`
    + ' — in copies UND APP_STYLESHEETS eintragen');
}
console.log(`  coverage: ${appCss.length - missing.length}/${appCss.length} App-Stylesheets im DS`);

const tokens = readFileSync(join(out, 'tokens/tokens.css'), 'utf8');
// CSP-Regression: die App darf keine Remote-Fonts laden (tauri-config.spec).
if (/fonts\.googleapis|fonts\.gstatic/.test(tokens)) errs.push('[FONT_REMOTE] tokens.css lädt Remote-Fonts — CSP verbietet das');
// WCAG-Regression: der alte --off-Wert lag unter AA.
if (/--off:\s*#6c6c7c/.test(tokens)) errs.push('[A11Y] --off steht auf dem alten Wert #6c6c7c (3.88:1, unter AA)');
// @kind-Marker müssen überlebt haben.
const kinds = (tokens.match(/@kind/g) || []).length;
if (kinds === 0) errs.push('[KIND_MISSING] keine @kind-Marker in tokens.css');

console.log(`\n  tokens: ${(tokens.match(/^\s*--[\w-]+:/gm) || []).length} definiert, ${kinds} @kind-Marker`);
if (errs.length) { console.error('\n' + errs.join('\n')); process.exit(1); }
console.log('  validate: clean\n');
