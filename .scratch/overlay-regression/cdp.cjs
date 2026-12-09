// Throwaway: drives the running Companion window over CDP. Clicks are DOM
// events inside WebView2 and never move OS focus away from League.
// Usage: node cdp.cjs state | click <css>... | toggle <id> <on|off>
const { chromium } = require("@playwright/test");

const TOGGLES = ["overlay-master-toggle", "item-progress-toggle", "skills-toggle", "itemdiff-toggle",
  "timers-toggle", "inhibitors-toggle", "mayhem-toggle", "wards-toggle", "jungle-route-toggle", "ls-toggle"];

async function settingsOverlay(page) {
  await page.locator('#tabs-nav [data-tab="settings"]').click();
  await page.locator("#subtab-btn-overlay").click();
  await page.locator("#overlay-master-toggle").waitFor({ timeout: 5000 });
}

(async () => {
  const browser = await chromium.connectOverCDP("http://127.0.0.1:9333");
  const page = browser.contexts()[0].pages()[0];
  const [cmd, ...args] = process.argv.slice(2);
  const onboarding = page.locator("#onboarding-overlay");
  if (await onboarding.isVisible().catch(() => false)) await page.locator("#onboarding-skip").click();
  await settingsOverlay(page);
  if (cmd === "click") {
    for (const sel of args) {
      await page.locator(sel).click();
      await page.waitForTimeout(400);
      console.log("clicked", sel);
    }
  } else if (cmd === "dump") {
    const rows = await page.evaluate(() => [...document.querySelectorAll("#overlay-cards-host input, #overlay-cards-host select")]
      .map((el) => `${el.id || "(no id)"} ${el.type || el.tagName} ${el.type === "checkbox" ? el.checked : el.value} ${el.disabled ? "disabled" : ""}`));
    console.log(rows.join("\n"));
  } else if (cmd === "hold") {
    // hold <toggleId> <always|hold>: the first hold-mode select in that toggle's card.
    const [id, mode] = args;
    const card = page.locator(`#${id}`).locator("xpath=ancestor::*[contains(@class,'overlay-card')][1]");
    const select = card.locator("select").first();
    await select.scrollIntoViewIfNeeded();
    await select.selectOption(mode);
    await page.waitForTimeout(400);
    console.log(id, "hold =", await select.inputValue());
  } else if (cmd === "toggle") {
    const [id, want] = args;
    const box = page.locator(`#${id}`);
    await box.scrollIntoViewIfNeeded();
    if ((await box.isChecked()) !== (want === "on")) await box.click();
    await page.waitForTimeout(400);
    console.log(id, "=", await box.isChecked());
  }
  const state = {};
  for (const id of TOGGLES) {
    const box = page.locator(`#${id}`);
    state[id] = (await box.count()) ? await box.isChecked().catch(() => "n/a") : "absent";
  }
  state.move = await page.locator("#ov-move").textContent().catch(() => null);
  state.preflight = await page.locator("#overlay-preflight-result").textContent().catch(() => null);
  console.log(JSON.stringify(state));
  await browser.close();
})().catch((e) => { console.error("ERR", e.message); process.exit(1); });
