import { readFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, test as base } from "@playwright/test";

function formatFailure(failure) {
  const details = [failure.type];
  if (failure.status) details.push(String(failure.status));
  if (failure.method) details.push(failure.method);
  if (failure.resourceType) details.push(failure.resourceType);
  if (failure.url) details.push(failure.url);
  if (failure.message) details.push(failure.message);
  return details.join(" | ");
}

function matchesPattern(failure, pattern) {
  return Object.entries(pattern).every(([key, value]) => failure[key] === value);
}

export class RuntimeFailureCollector {
  #failures = [];

  record(failure) {
    this.#failures.push({ ...failure, expected: false });
  }

  async expect(pattern, action) {
    if (!pattern || typeof pattern !== "object" || Array.isArray(pattern)) {
      throw new TypeError("runtimeFailures.expect requires an exact field pattern object");
    }
    const before = this.#failures.length;
    const result = await action();
    await Promise.resolve();
    const produced = this.#failures.slice(before);
    const matches = produced.filter((failure) => matchesPattern(failure, pattern));
    if (matches.length !== 1) {
      throw new Error(
        `Expected exactly one runtime failure matching ${JSON.stringify(pattern)}, got ${matches.length}.\n` +
        produced.map(formatFailure).join("\n"),
      );
    }
    matches[0].expected = true;
    return result;
  }

  unexpected() {
    return this.#failures.filter((failure) => !failure.expected);
  }

  assertComplete() {
    const unexpected = this.unexpected();
    expect(unexpected, unexpected.map(formatFailure).join("\n")).toEqual([]);
  }
}

function attachRuntimeFailureListeners(page, collector) {
  const onConsole = (message) => {
    if (message.type() !== "error") return;
    collector.record({
      type: "console.error",
      message: message.text(),
      url: message.location().url || page.url(),
    });
  };
  const onPageError = (error) => collector.record({
    type: "pageerror",
    message: error.message,
    url: page.url(),
  });
  const onResponse = (response) => {
    if (response.status() < 400) return;
    const request = response.request();
    collector.record({
      type: "http",
      status: response.status(),
      method: request.method(),
      resourceType: request.resourceType(),
      url: response.url(),
    });
  };
  const onRequestFailed = (request) => collector.record({
    type: "requestfailed",
    message: request.failure()?.errorText || "request failed",
    method: request.method(),
    resourceType: request.resourceType(),
    url: request.url(),
  });

  page.on("console", onConsole);
  page.on("pageerror", onPageError);
  page.on("response", onResponse);
  page.on("requestfailed", onRequestFailed);

  return () => {
    page.off("console", onConsole);
    page.off("pageerror", onPageError);
    page.off("response", onResponse);
    page.off("requestfailed", onRequestFailed);
  };
}

// A 1x1 PNG (68 bytes) stands in for CDN images. Failed image loads would
// otherwise count as requestfailed and make the suite flaky. Screenshots hide
// img anyway (expectStableScreenshot).
export const PNG_1X1 = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  "base64",
);

export const test = base.extend({
  runtimeFailures: [async ({ page }, use) => {
    const collector = new RuntimeFailureCollector();
    const detach = attachRuntimeFailureListeners(page, collector);
    // Stub image requests to the five CSP image hosts only (the img-src list
    // of the shipped desktop index). Anything else, such as an accidental
    // API call there, must still fail visibly.
    await page.route(/https:\/\/(ddragon\.leagueoflegends\.com|raw\.communitydragon\.org|cdn\.communitydragon\.org|blitz-cdn(?:-plain)?\.blitz\.gg)\//, (route) => {
      if (route.request().resourceType() !== "image") return route.continue();
      return route.fulfill({ status: 200, contentType: "image/png", body: PNG_1X1 });
    });
    await use(collector);
    detach();
    collector.assertComplete();
  }, { auto: true }],
});

export { expect };

// The i18n dictionary as the oracle exports it for the Rust side; specs read
// expected strings from the shipped catalog instead of pinning literals.
export const DICTIONARY = JSON.parse(readFileSync("crates/companion-core/assets/i18n.json", "utf8"));

// The arguments of every recorded invoke of one command, in call order.
export const invokeCalls = (page, command) =>
  page.evaluate((name) => window.previewRuntime.invokeCalls.filter((call) => call.command === name).map((call) => call.args), command);

// Switches the interface language the way another window of the app does:
// the stored uiLang_v1 value plus the app-storage-changed event.
export async function setUiLang(page, value) {
  await page.evaluate((v) => window.__TAURI__.core.invoke("storage_set", { key: "uiLang_v1", value: v, sourceId: "backend" }), value);
  await page.evaluate((v) => window.previewRuntime.emit("app-storage-changed", { key: "uiLang_v1", value: v, sourceId: "backend" }), value);
}

// Screenshot with every nondeterministic layer hidden: animations and
// transitions off, images, the preview badge, the "updated" stamps and the
// pet (pose, time of day and star field are not deterministic) invisible.
export async function expectStableScreenshot(page, name, { hidePet = true, extraCss = "" } = {}) {
  await page.addStyleTag({ content: `
    *, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }
    img, #dev-preview-badge, [id$="-updated"] { visibility: hidden !important; }
${hidePet ? "    #pet-sky, #pet-layer, #pet-interactions { display: none !important; }\n" : ""}${extraCss}  ` });
  // A preceding anchor click scrolls smoothly, and the scroll is dispatched
  // through an async eval, so it may start a few frames late; wait until every
  // scroll container has held its position for about half a second, or a
  // capture can land before or mid-scroll and differ between runs.
  await page.evaluate(() => new Promise((resolve, reject) => {
    const offsets = () => [document.scrollingElement, ...document.querySelectorAll("*")]
      .filter((node) => node && (node.scrollTop || node.scrollLeft))
      .map((node) => `${node.scrollTop},${node.scrollLeft}`)
      .join("|");
    let last = offsets();
    let still = 0;
    let frames = 0;
    const tick = () => {
      const now = offsets();
      still = now === last ? still + 1 : 0;
      last = now;
      frames += 1;
      if (still >= 30) resolve();
      // An endless scroller must fail with its offsets, not hang until the test timeout.
      else if (frames >= 600) reject(new Error(`scroll never settled: ${now}`));
      else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }));
  await page.waitForTimeout(300);
  await expect(page).toHaveScreenshot(name, { animations: "disabled", fullPage: true });
}

// Waits until the target is at least partly in the viewport. scrollIntoView
// scrolls smoothly without reduced motion, so poll instead of measuring once.
export async function expectInViewport(page, selector) {
  await expect
    .poll(async () => {
      const box = await page.locator(selector).boundingBox();
      if (!box) return false;
      const viewport = page.viewportSize();
      return box.y < viewport.height && box.y + box.height > 0;
    }, { message: `${selector} not scrolled into viewport` })
    .toBe(true);
}

export function inside(inner, outer, message) {
  expect(inner, `${message}: visible bounds`).not.toBeNull();
  expect(outer, `${message}: container bounds`).not.toBeNull();
  expect(inner.x, `${message}: left`).toBeGreaterThanOrEqual(outer.x - 1);
  expect(inner.y, `${message}: top`).toBeGreaterThanOrEqual(outer.y - 1);
  expect(inner.x + inner.width, `${message}: right`).toBeLessThanOrEqual(outer.x + outer.width + 1);
  expect(inner.y + inner.height, `${message}: bottom`).toBeLessThanOrEqual(outer.y + outer.height + 1);
}

export async function separateChildren(container, selector) {
  const overlaps = await container.evaluate((host, selector) => {
    const nodes = [...host.querySelectorAll(selector)].filter((node) => node.getClientRects().length);
    const failures = [];
    for (let i = 0; i < nodes.length; i++) for (let j = i + 1; j < nodes.length; j++) {
      const a = nodes[i].getBoundingClientRect(), b = nodes[j].getBoundingClientRect();
      if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1) {
        failures.push([nodes[i].className, nodes[j].className]);
      }
    }
    return failures;
  }, selector);
  expect(overlaps).toEqual([]);
}

// The page's storage mirror (AppStorage), as the page itself reads it. The
// backend snapshot read (storage_initialize) is a different semantic and
// stays local to the specs that need it.
export const stored = (page, key) => page.evaluate((name) => AppStorage.getItem(name), key);

// Emits one preview event the way the backend pushes it.
export async function emit(page, event, payload) {
  await page.evaluate(([name, value]) => window.previewRuntime.emit(name, value), [event, payload]);
}

// Boots the app in a scenario and waits out the loader. The preview runtime
// registers the event stream once the storage snapshot is in; the loader
// leaves the DOM right after that (fade-out delay 600 ms), so events emitted
// later always find their listeners. Follow-up clicks stay in the specs.
export async function bootedApp(page, scenario = "dashboard") {
  await page.goto(`/?preview=${scenario}`);
  await expect(page.locator("#app-loading-screen")).toHaveCount(0);
}

// The mode switch of the champion page: alternate modes sit in a subgroup
// that has to open first, and Rift closes it again.
export async function setMode(page, mode) {
  if (mode !== "rift" && (await page.locator("#mode-alt-options").isHidden())) await page.locator("#mode-alt-toggle").click();
  await page.locator(`.mode-btn[data-mode="${mode}"]`).click();
  await expect(page.locator(`.mode-btn[data-mode="${mode}"]`)).toHaveAttribute("aria-pressed", "true");
  if (mode === "rift") await expect(page.locator("#mode-alt-options")).toBeHidden();
}

// Rewrites the answer of commands before the app sees it: each override is the
// source of a function (answer, args) => value, which may be async.
export async function overrideCommands(page, overrides) {
  await page.addInitScript((sources) => {
    const patches = Object.fromEntries(Object.entries(sources).map(([command, source]) => [command, (0, eval)(`(${source})`)]));
    let tauri;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => tauri,
      set: (value) => {
        const invoke = value.core.invoke;
        value.core.invoke = async (command, args) => {
          const answer = await invoke(command, args);
          return patches[command] ? patches[command](answer, args) : answer;
        };
        tauri = value;
      },
    });
  }, overrides);
}

export async function openProfilePage(page, { waitMatchRow = false } = {}) {
  await page.goto("/?preview=dashboard");
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  // Teammate aggregates load late; the overview is count-stable once they arrive.
  await expect(page.locator(".teammate-row").first()).toBeVisible();
  if (waitMatchRow) await expect(page.locator(".match-row").first()).toBeVisible();
}

// The stress-profile boot of profile-repair/history: the initial cached view
// is deliberately immediate, so wait for the actual local response before a
// test injects its profile; otherwise the still-pending initial request
// replaces the injected profile mid-measurement.
export async function profilePage(page, scale = 1, { waitMatchRow = false } = {}) {
  await page.goto(`/?preview=dashboard&scale=${scale}`);
  await page.locator('.tab[data-tab="profile"]').click();
  await expect(page.locator(".profile-overview-grid")).toBeVisible();
  await expect.poll(() => page.evaluate(() => displayedProfileCached)).toBe(false);
  await expect(page.locator(".teammate-row")).toHaveCount(3);
  if (waitMatchRow) await expect(page.locator(".match-row").first()).toBeVisible();
  await page.evaluate(async () => {
    await document.fonts.ready;
    const animations = document.getAnimations().filter((animation) =>
      animation.effect?.target?.closest?.("#tab-profile") && animation.effect.getTiming().iterations !== Infinity);
    await Promise.allSettled(animations.map((animation) => animation.finished));
  });
}

export async function openOverlaySettings(page, url = "/?preview=dashboard&pet=off") {
  await page.goto(url);
  await page.locator('.tab[data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  await expect(page.locator("#overlay-card-grid > .overlay-card")).toHaveCount(12);
}

export const VIEWPORTS = [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }];

export const WCAG_TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

// One axe scan. `settle` waits out fonts and finite animations first, the
// way the specs whose panels fade in at scan time need it; `selector`
// restricts the scan to one subtree.
export async function axeScan(page, { settle = false, selector } = {}) {
  if (settle) {
    await page.evaluate(async () => {
      await document.fonts.ready;
      const animations = document.getAnimations().filter((animation) => animation.effect?.getTiming().iterations !== Infinity);
      await Promise.allSettled(animations.map((animation) => animation.finished));
    });
  }
  const builder = new AxeBuilder({ page });
  if (selector) builder.include(selector);
  return (await builder.withTags(WCAG_TAGS).analyze()).violations;
}

// No element of the named containers (plus, unless `document: false`, the
// document itself) may be wider than its box, allowing 2px of rounding.
export async function overflowGate(page, selectors, { document: includeDocument = true } = {}) {
  return page.evaluate(({ selectors, includeDocument }) => {
    const out = [];
    for (const sel of selectors) {
      for (const el of document.querySelectorAll(sel)) {
        if (el.scrollWidth > el.clientWidth + 2) out.push({ sel, sw: el.scrollWidth, cw: el.clientWidth });
      }
    }
    if (includeDocument && document.documentElement.scrollWidth > document.documentElement.clientWidth + 2) {
      out.push({ sel: "document", sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth });
    }
    return out;
  }, { selectors, includeDocument });
}

// The pet's settings seed. `extra` overrides single keys of the base record.
export function petSettingsSeed(extra = {}) {
  const settings = { on: true, e5: true, e1: false, e6: false, horizon: false, reduce: "on", ...extra };
  return `AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});`;
}

export const petState = (page) => page.evaluate(() => window.LoLPet.state());
export const petGrass = (page) => page.locator("[data-pet-grass]:visible").first();
export const petTouch = (page) => page.locator("#pet-touch");

export async function petDrag(page, valid) {
  const from = await petGrass(page).boundingBox();
  const to = await petTouch(page).boundingBox();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(valid ? to.x + to.width / 2 : 500, valid ? to.y + to.height / 2 : 400, { steps: 8 });
  await page.mouse.up();
}

// Boots the pet with only its initial store seeded; the page hook and the
// real storage chain stay active. A `body` seed is routed verbatim before
// the page script; without one, the `grass0` surface seeds the bond snapshot
// and the settings from the options, and `wait: "none"` seeds nothing.
// `wait` names the settled surface the spec polls for next.
export async function openPet(page, { meals = 0, firstTouch = false, reduced = true, width = 1080, height = 720, bond, body, wait = "grass0", scenario = "dashboard&pethour=12" } = {}) {
  await page.setViewportSize({ width, height });
  let snapshot;
  if (body !== undefined) {
    await page.route("**/pet.js", async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, body: `${body}\n${await response.text()}` });
    });
  } else if (wait === "grass0") {
    snapshot = bond ?? { schemaVersion: 1, mealsAccepted: meals, firstTouch, milestones: {} };
    const settings = { on: true, e5: true, e1: false, e6: false, horizon: false, reduce: reduced ? "on" : "off" };
    // The test sets only the initial state; the real storage and pet chain stays active.
    await page.route("**/pet.js", async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, body: `AppStorage.setItem('petBond_v1', ${JSON.stringify(JSON.stringify(snapshot))});AppStorage.setItem('petSettings_v1', ${JSON.stringify(JSON.stringify(settings))});\n${await response.text()}` });
    });
  }
  await page.goto(`/?preview=${scenario}`);
  await page.waitForFunction(() => window.LoLPet && !document.getElementById("app-loading-screen"));
  if (wait === "pixel") {
    await page.waitForFunction(() => !document.getElementById("pet-touch").hidden);
    await expect(page.locator("#pet-layer i[data-k]")).toHaveCount(1);
  } else if (wait === "grassFirst") {
    await page.waitForFunction(() => !document.getElementById("pet-touch").hidden);
    await expect(page.locator("[data-pet-grass]:visible").first()).toBeVisible();
  } else if (wait === "grass0") {
    await expect(page.locator('[data-pet-grass="0"]')).toBeVisible();
  }
  return { async saveSnapshot() { snapshot = JSON.parse(await page.evaluate(() => AppStorage.getItem("petBond_v1"))); } };
}
