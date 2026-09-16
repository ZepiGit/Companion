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

// 1×1-PNG (68 Bytes) als Stellvertreter für CDN-Bilder: fehlgeschlagene
// ddragon-/communitydragon-/blitz-Bildladungen würden sonst als requestfailed
// die Suite flaken. Screenshots blenden img ohnehin aus (expectStableScreenshot).
const PNG_1X1 = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  "base64",
);

export const test = base.extend({
  runtimeFailures: [async ({ page }, use) => {
    const collector = new RuntimeFailureCollector();
    const detach = attachRuntimeFailureListeners(page, collector);
    // Nur Bild-Requests an die drei CSP-Bildhosts stubben — alles andere
    // (z. B. versehentliche API-Calls dorthin) soll weiterhin sichtbar scheitern.
    await page.route(/https:\/\/(ddragon\.leagueoflegends\.com|raw\.communitydragon\.org|blitz-cdn(?:-plain)?\.blitz\.gg)\//, (route) => {
      if (route.request().resourceType() !== "image") return route.continue();
      return route.fulfill({ status: 200, contentType: "image/png", body: PNG_1X1 });
    });
    await use(collector);
    detach();
    collector.assertComplete();
  }, { auto: true }],
});

export { expect };
