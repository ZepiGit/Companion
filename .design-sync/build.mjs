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
 *   tokens/themes.css   festes Terminal-Theme (aus ui/themes.css)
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

// Das Markup bestimmt Dateien UND Reihenfolge. Zwei zusätzliche handgepflegte
// Listen waren bereits auseinander gelaufen (Terminal, Draft und Loading fehlten).
const indexHtml = readFileSync(join(repo, 'ui/index.html'), 'utf8');
const appCss = [...indexHtml.matchAll(/href="([^"]+\.css)"/g)].map(m => m[1]);
const bundleCss = file => file === 'style.css' ? '_ds_bundle.css'
  : ['tokens.css', 'themes.css'].includes(file) ? `tokens/${file}` : file;
const APP_STYLESHEETS = appCss.map(bundleCss);
const copies = [
  ...appCss.map(file => [`ui/${file}`, bundleCss(file)]),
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

console.log(`  coverage: ${appCss.length}/${appCss.length} App-Stylesheets aus dem Markup übernommen`);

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
