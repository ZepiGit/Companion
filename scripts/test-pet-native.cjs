const { chromium } = require('@playwright/test');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const assert = require('node:assert/strict');

const root = path.resolve(__dirname, '..');
const artifact = path.join(root, '.playwright-mcp', 'native-pet-build11');
fs.mkdirSync(artifact, { recursive: true });
const executable = path.join(root, 'src-tauri', 'target', 'release', 'lol-companion.exe');
const proc = spawn(executable, [], {
  cwd: root,
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-address=127.0.0.1 --remote-debugging-port=9227', WEBVIEW2_USER_DATA_FOLDER: path.join(artifact, 'webview-profile') },
  stdio: ['ignore', 'pipe', 'pipe'],
});
let browser;
const output = fs.createWriteStream(path.join(artifact, 'native.log'));
proc.stdout.pipe(output); proc.stderr.pipe(output);
const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
(async () => {
  const deadline = Date.now() + 30000;
  while (Date.now() < deadline) {
    if (proc.exitCode !== null) throw new Error(`Native app exited: ${proc.exitCode}`);
    try { const r = await fetch('http://127.0.0.1:9227/json/version'); if (r.ok) break; } catch {}
    await delay(250);
  }
  browser = await chromium.connectOverCDP('http://127.0.0.1:9227');
  let page;
  while (Date.now() < deadline) {
    page = browser.contexts().flatMap((c) => c.pages()).find((p) => /tauri\.localhost\/(?:$|[?#])/.test(p.url()));
    if (page) break;
    await delay(100);
  }
  assert.ok(page, 'native main webview found');
  await page.waitForFunction(() => window.LoLPet && !document.getElementById('app-loading-screen'));
  const initial = await page.evaluate(() => ({ settings: LoLPet.settings(), mode: LoLPet.state().mode, systemReduced: matchMedia('(prefers-reduced-motion: reduce)').matches, globalAnimations: !document.documentElement.classList.contains('no-anim') }));
  const embedded = await page.evaluate(async () => await (await fetch('pet.js')).text());
  const source = fs.readFileSync(path.join(root, 'ui', 'pet.js'), 'utf8');
  const hash = (text) => crypto.createHash('sha256').update(text).digest('hex');
  assert.equal(hash(embedded), hash(source), 'release embeds the same pet source as preview');
  // Only the test overrides these keys in the frontend snapshot. SQLite is left unchanged.
  await page.evaluate(() => {
    const originalGet = AppStorage.getItem.bind(AppStorage), originalSet = AppStorage.setItem.bind(AppStorage);
    const values = new Map([
      ['petSettings_v1', JSON.stringify({ on: true, e5: true, reduce: 'on', bubbles: false, e1: true, e4: true, e6: true, horizon: true })],
      ['petBond_v1', JSON.stringify({ schemaVersion: 1, mealsAccepted: 6, firstTouch: false, milestones: {} })], ['uiAnim_v1', '1'],
    ]);
    AppStorage.getItem = (key) => values.has(key) ? values.get(key) : originalGet(key);
    AppStorage.setItem = (key, value) => values.has(key) ? values.set(key, value) : originalSet(key, value);
    Theme.applyAnim(); LoLPet.destroy();
  });
  await page.addScriptTag({ url: 'pet.js' });
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator('#subtab-btn-appear').click();
  await page.locator('[data-pet-grass="0"]').waitFor({ state: 'visible' });
  const before = await page.evaluate(() => LoLPet.state());
  for (const key of ['reduce', 'bubbles', 'e1', 'e4', 'e6', 'horizon']) {
    await page.locator(`#pet-${key}`).click();
    assert.equal(await page.locator('[data-pet-grass="0"]').isVisible(), true, `grass visible after ${key}`);
    const state = await page.evaluate(() => LoLPet.state());
    assert.deepEqual(state.food.map((food) => food.id), before.food.map((food) => food.id));
  }
  await page.locator('#pet-reduce').check();
  await page.locator('#pet-reduce').uncheck();
  const frames = await page.evaluate(async () => {
    const frames = [];
    for (let i = 0; i < 24; i++) {
      frames.push({ sprite: document.querySelector('#pet-layer i[data-k]').dataset.k, ...LoLPet.state() });
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    return frames.map(({ sprite, x, y }) => ({ sprite, x, y }));
  });
  assert.ok(new Set(frames.map((f) => JSON.stringify(f))).size > 1, 'native animation actually advances');
  await page.locator('[data-pet-grass="0"]').click();
  assert.equal(await page.locator('[data-pet-grass="0"]').evaluate((node) => getComputedStyle(node).outlineStyle), 'none');
  await page.screenshot({ path: path.join(artifact, 'native-grass-no-frame.png') });
  const result = { passed: true, executable, initial, embeddedPetHash: hash(embedded), tested: ['six appearance switches preserve food', 'reduce motion roundtrip', 'native animation frames advance', 'mouse selection without frame'], frames };
  fs.writeFileSync(path.join(artifact, 'result.json'), JSON.stringify(result, null, 2));
  console.log(JSON.stringify(result));
})().catch((error) => { console.error(error); process.exitCode = 1; }).finally(async () => {
  if (browser) await browser.close().catch(() => {});
  if (proc.exitCode === null) proc.kill();
  output.end();
});
