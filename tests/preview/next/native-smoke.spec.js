// Desktop smoke over the running exe's WebView2. The web preview never starts
// this: without NATIVE_CDP_URL the test does not connect and does not fail.
const { test, expect, chromium } = require("@playwright/test");

const cdpUrl = process.env.NATIVE_CDP_URL;

test("the desktop window shows the titlebar, five tabs and the version", async () => {
  test.skip(!cdpUrl, "NATIVE_CDP_URL is set by the native-smoke job");
  const browser = await chromium.connectOverCDP(cdpUrl);
  const context = browser.contexts()[0];
  const page = context.pages()[0];
  const errors = [];
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("pageerror", (error) => errors.push(String(error)));

  await expect(page.locator("#window-titlebar")).toBeVisible();
  await expect(page.locator("[role=tab]")).toHaveCount(5);
  await page.locator("[data-tab=settings]").click();
  await expect(page.locator("#about-version")).toHaveText("0.2.0");
  expect(errors).toEqual([]);
  await browser.close();
});
