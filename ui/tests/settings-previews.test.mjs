import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";

const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const i18n = readFileSync(new URL("../i18n.js", import.meta.url), "utf8");
// mayhem bleibt der Opt-in für Karten-Erkennung, nicht für ein Listenpanel.
const modules = ["item-progress", "skills", "itemdiff", "timers", "mayhem", "ls"];

// Die Illustration darf nicht wieder die entfernte vertikale Auswahlliste
// zeigen: genau drei Performance-Badges gehören nebeneinander zu drei Karten.
test("augment opt-in illustrates three separate horizontal card badges", () => {
  const dom = new JSDOM(html);
  try {
    const doc = dom.window.document;
    const toggle = doc.getElementById("mayhem-toggle");
    const caption = doc.getElementById(toggle.getAttribute("aria-describedby"));
    const figure = caption.closest("figure");
    const badges = [...figure.querySelectorAll("svg text")].filter(node => /^[SABCD–]$/.test(node.textContent.trim()));
    assert.equal(badges.length, 3);
    const horizontalPosition = (node) => {
      let x = Number(node.getAttribute("x") || 0);
      for (let parent = node.parentElement; parent && parent.localName !== "svg"; parent = parent.parentElement) {
        const translate = /translate\(\s*([-\d.]+)/.exec(parent.getAttribute("transform") || "");
        if (translate) x += Number(translate[1]);
      }
      return x;
    };
    const positions = badges.map(horizontalPosition);
    assert.ok(positions[0] < positions[1] && positions[1] < positions[2], "badges must occupy distinct card columns, not legacy list rows");
    assert.equal(figure.querySelector("input, button, a"), null);
    assert.doesNotMatch(figure.querySelector("svg").textContent, /\bWR\b|win\s*rate|%/i);
  } finally { dom.window.close(); }
});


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
