/**
 * Render check for the grid overlay.
 *
 * color-mix() inside repeating-linear-gradient() is a construct that silently
 * draws nothing instead of failing. An overlay that does not render looks the
 * same as "grid is off", so nobody notices. That is why this checks rendering
 * instead of assuming it.
 *
 * It reads the computed ::after background in real Chromium. The background
 * must contain gradients and resolved rgb() colors, with no unresolved
 * color-mix() and no empty string.
 */
import { chromium } from '@playwright/test';
import { writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { pathToFileURL } from 'node:url';

const out = join(dirname(fileURLToPath(import.meta.url)), '..', 'ds-bundle');

// The check page is dot-prefixed in the bundle, so the skill never uploads it.
const page = `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="styles.css"></head>
<body style="padding:var(--s-4)">
  <div class="card"><h2>Grid Check</h2>
    <span class="chip active">Ahri <span class="chip-count">62%</span></span>
    <span class="badge on">Live</span><span class="tier-badge t-S">S</span>
    <span class="verdict-chip verdict-favored">Favored</span>
    <p class="stat">Win rate last 20 games</p>
  </div>
</body></html>`;
writeFileSync(join(out, '.grid-check.html'), page);

const browser = await chromium.launch();
const p = await browser.newPage({ viewport: { width: 1080, height: 720 } });
const errs = [];
p.on('pageerror', e => errs.push(String(e)));

await p.goto(pathToFileURL(join(out, '.grid-check.html')).href);

/** Returns the computed ::after background for one data-grid value. */
async function probe(value) {
  await p.evaluate(v => {
    if (v === null) document.documentElement.removeAttribute('data-grid');
    else document.documentElement.setAttribute('data-grid', v);
  }, value);
  return p.evaluate(() =>
    getComputedStyle(document.documentElement, '::after').backgroundImage);
}

const results = {};
for (const v of ['', 'columns', 'baseline']) results[v || 'both'] = await probe(v);
const off = await probe(null);

const fails = [];
for (const [name, bg] of Object.entries(results)) {
  const gradients = (bg.match(/repeating-linear-gradient/g) || []).length;
  const expected = name === 'both' ? 4 : 2;
  if (gradients !== expected) fails.push(`${name}: ${gradients} Gradients, erwartet ${expected}`);
  if (/color-mix/.test(bg)) fails.push(`${name}: color-mix() wurde nicht aufgelöst`);
  if (!/rgba?\(/.test(bg)) fails.push(`${name}: keine aufgelöste Farbe im Gradient`);
  console.log(`  data-grid="${name}": ${gradients} Gradients, Farben aufgelöst`);
}
// With the attribute removed, nothing may be drawn. Otherwise the grid sticks to designs.
if (/gradient/.test(off)) fails.push(`ohne data-grid wird trotzdem gezeichnet: ${off.slice(0, 80)}`);
else console.log('  ohne data-grid: kein Overlay (korrekt)');

// The card must be styled. This shows that the @import list loads its stylesheets.
const cardBg = await p.evaluate(() =>
  getComputedStyle(document.querySelector('.card')).backgroundColor);
if (cardBg === 'rgba(0, 0, 0, 0)') fails.push('.card ist ungestylt — styles.css trägt nicht');
else console.log(`  .card background: ${cardBg}`);

// Evidence screenshot with the grid on. The off-state check above removed the
// attribute, so it must be restored first or the image shows no grid.
await probe('');
await p.screenshot({ path: join(out, '.grid-check.png') });
await browser.close();

if (errs.length) fails.push(`pageerror: ${errs[0]}`);
if (fails.length) { console.error('\n' + fails.join('\n')); process.exit(1); }
console.log('\n  grid render-check: clean\n');
