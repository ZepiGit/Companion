/**
 * Design-sync build for LoLCompanion: a tokens-only design system.
 *
 * LoLCompanion is a Dioxus app with no React, no dist/, and no .d.ts exports.
 * The design-sync skill's standard converter assumes a React package, so this
 * script builds the layout with the repo's own files. The skill allows that
 * for a repo "genuinely outside the converter's envelope". The gates still run.
 * There are no component previews to grade, because the system has no
 * components.
 *
 * Output layout (the contract the claude.ai/design app reads):
 *   styles.css           Entry. Only its @import list reaches designs.
 *   tokens/tokens.css    All design tokens (from the app's assets/tokens.css).
 *   tokens/themes.css    Fixed terminal theme (from assets/themes.css).
 *   _ds_bundle.css       Component stylesheet (copy of assets/style.css).
 *   grid-overlay.css     Alignment helper (design system only, not from ui/).
 *   README.md            Conventions header for the design agent.
 *   _ds_needs_recompile  Sentinel that triggers the app's self-check.
 *
 * _ds_bundle.js is not regenerated. It is an empty bundle body
 * (components: []) and is already correct in the project.
 */
import { mkdirSync, copyFileSync, writeFileSync, readFileSync, rmSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..');
const out = join(repo, 'ds-bundle');

// Guard for [OUT_UNSAFE]: only a directory named ds-bundle may be deleted,
// never the repo root or anything above it.
if (existsSync(out)) {
  if (!out.endsWith('ds-bundle')) throw new Error(`refusing to rm ${out}`);
  rmSync(out, { recursive: true });
}
mkdirSync(join(out, 'tokens'), { recursive: true });

// The shell decides which files are copied and in what order: `SHELL_CSS` of
// crates/companion-app/src/app.rs concatenates the sheets in cascade order. A
// hand-kept list drifts from it, so none is kept.
const shellSource = readFileSync(join(repo, 'crates/companion-app/src/app.rs'), 'utf8');
const appCss = [...shellSource.matchAll(/include_str!\("\.\.\/assets\/([\w-]+\.css)"\)/g)].map(m => m[1]);
if (appCss.length === 0) throw new Error('[NO_SHEETS] app.rs names no stylesheet');
const bundleCss = file => file === 'style.css' ? '_ds_bundle.css'
  : ['tokens.css', 'themes.css'].includes(file) ? `tokens/${file}` : file;
const APP_STYLESHEETS = appCss.map(bundleCss);
const copies = [
  ...appCss.map(file => [`crates/companion-app/assets/${file}`, bundleCss(file)]),
  ['.design-sync/grid-overlay.css', 'grid-overlay.css'],
];
for (const [src, dst] of copies) {
  const from = join(repo, src);
  if (!existsSync(from)) throw new Error(`[NO_SRC] ${src} fehlt`);
  copyFileSync(from, join(out, dst));
  console.log(`  copy  ${src} → ${dst}`);
}

// Entry stylesheet. The import order must match SHELL_CSS of app.rs exactly.
// The order matters: themes.css overrides tuning on
// purpose, and profile.css comes last. Reordering creates cascade conflicts
// the app does not have. Designs receive only this @import list, so anything
// not linked here does not exist for a rendered design.
writeFileSync(join(out, 'styles.css'),
  `/* LoLCompanion design system — entry stylesheet.
   Import order mirrors SHELL_CSS in crates/companion-app/src/app.rs exactly,
   so the cascade here matches the real app. The grid overlay is appended last: it is
   a design-system review aid and has no counterpart in the app. */
${APP_STYLESHEETS.map(f => `@import url("${f}");`).join('\n')}
@import url("grid-overlay.css");
`);
console.log(`  write styles.css (${APP_STYLESHEETS.length} App-Stylesheets + Grid)`);

// conventions.md is copied to README.md. The design agent gets this file in
// its system prompt, and it is the agent's only guide to this design system.
const conventions = join(here, 'conventions.md');
if (!existsSync(conventions)) throw new Error('[NO_CONVENTIONS] .design-sync/conventions.md fehlt');
copyFileSync(conventions, join(out, 'README.md'));
console.log('  write README.md (aus .design-sync/conventions.md)');

// Sentinel. It fences off the app's manifest and copy machinery during upload
// and triggers the self-check on the next open.
writeFileSync(join(out, '_ds_needs_recompile'), JSON.stringify({ by: 'design-sync-cli' }));
console.log('  write _ds_needs_recompile');

const errs = [];
const entry = readFileSync(join(out, 'styles.css'), 'utf8');

// [CSS_IMPORT_MISSING]: every @import reference must exist on disk.
for (const m of entry.matchAll(/@import url\("([^"]+)"\)/g)) {
  if (!existsSync(join(out, m[1]))) errs.push(`[CSS_IMPORT_MISSING] styles.css → ${m[1]}`);
}
// [CSS_BUNDLE_UNREACHABLE]: component CSS must be reachable from styles.css.
if (!entry.includes('_ds_bundle.css')) errs.push('[CSS_BUNDLE_UNREACHABLE] styles.css importiert _ds_bundle.css nicht');
// [APP_COVERAGE]: every sheet app.rs names must be imported by the entry
// stylesheet and present in the bundle.
const covered = APP_STYLESHEETS.filter(f => entry.includes(`"${f}"`) && existsSync(join(out, f)));
if (covered.length !== APP_STYLESHEETS.length) {
  const missing = APP_STYLESHEETS.filter(f => !covered.includes(f));
  errs.push(`[APP_COVERAGE] styles.css fehlen: ${missing.join(', ')}`);
}

console.log(`  coverage: ${covered.length}/${APP_STYLESHEETS.length} App-Stylesheets aus app.rs übernommen`);

const tokens = readFileSync(join(out, 'tokens/tokens.css'), 'utf8');
// Guards the CSP: the app may not load remote fonts (the shipped-CSP test
// in crates/companion-app/tests/desktop_shell.rs pins font-src 'self').
if (/fonts\.googleapis|fonts\.gstatic/.test(tokens)) errs.push('[FONT_REMOTE] tokens.css lädt Remote-Fonts — CSP verbietet das');
// Guards WCAG: the old --off value was below AA.
if (/--off:\s*#6c6c7c/.test(tokens)) errs.push('[A11Y] --off steht auf dem alten Wert #6c6c7c (3.88:1, unter AA)');
// The @kind markers must still be present.
const kinds = (tokens.match(/@kind/g) || []).length;
if (kinds === 0) errs.push('[KIND_MISSING] keine @kind-Marker in tokens.css');

console.log(`\n  tokens: ${(tokens.match(/^\s*--[\w-]+:/gm) || []).length} definiert, ${kinds} @kind-Marker`);
if (errs.length) { console.error('\n' + errs.join('\n')); process.exit(1); }
console.log('  validate: clean\n');
