import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";

const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const i18n = readFileSync(new URL("../i18n.js", import.meta.url), "utf8");
const modules = ["item-progress", "skills", "itemdiff", "timers", "mayhem", "ls"];

for (const module of modules) {
  test(`${module} toggle has its own accessible illustrative graphic`, () => {
    const dom = new JSDOM(html, { runScripts: "outside-only" });
    const { document } = dom.window;
    const toggle = document.getElementById(`${module}-toggle`);
    const caption = document.getElementById(toggle.getAttribute("aria-describedby"));
    assert.ok(caption, "toggle must describe its associated preview");
    const figure = caption.closest("figure");
    assert.ok(figure, "preview must have a semantic caption");
    assert.ok(figure.querySelector("svg, img, #overlay-inline-preview"), "preview must be graphical");
    assert.equal(figure.querySelectorAll("input, button, a, [tabindex]").length, 0);
    assert.equal(figure.closest(".settings-module-preview")?.contains(toggle), true);
    dom.window.AppStorage = { getItem: () => "en" };
    dom.window.eval(`${i18n}\nwindow.previewI18n = I18N;`);
    const translator = dom.window.previewI18n;
    for (const lang of ["en", "de", "es", "ko", "fr"]) {
      dom.window.AppStorage.getItem = () => lang;
      translator.apply();
      assert.ok(caption.textContent.trim());
      for (const node of figure.querySelectorAll("[data-i18n]")) {
        const key = node.dataset.i18n;
        assert.ok(translator.DICT[key], key);
        if (lang !== "fr") assert.ok(translator.DICT[key][lang], `${key}: ${lang}`);
        assert.notEqual(node.textContent, key);
      }
      assert.equal(figure.querySelector('[data-i18n="settings.preview.illustrative"]').textContent,
        translator.t("settings.preview.illustrative"));
    }
    dom.window.close();
  });
}
