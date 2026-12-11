import { readFileSync } from "node:fs";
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
export async function expectStableScreenshot(page, name) {
  await page.addStyleTag({ content: `
    *, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }
    img, #dev-preview-badge, [id$="-updated"] { visibility: hidden !important; }
    #pet-sky, #pet-layer, #pet-interactions { display: none !important; }
  ` });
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
