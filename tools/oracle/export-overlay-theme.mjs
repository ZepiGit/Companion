// Records the colours the overlay windows really compute, for the Rust tests of
// companion-overlay (crates/companion-overlay/tests/golden/overlay_theme.json).
//
//   node tools/oracle/export-overlay-theme.mjs          write
//   node tools/oracle/export-overlay-theme.mjs --check  compare, exit 1 on drift
//
// Why a browser: ui/overlay.html does not carry `data-theme`, so the terminal
// block of ui/themes.css never applies there, and a hand-built cascade (the
// old tests/theme.rs) answered for a window that does not exist. Chromium
// resolves the real cascade: the stylesheets the page links, its inline style
// and every element-level rule. Scripts are not run (they would only reach for
// Tauri); the page is served from memory under a fixed origin so the result
// does not depend on file:// handling.
//
// Each probe is a small piece of markup with the class structure the renderers
// of ui/overlay.js, ui/item-diff.js and ui/ward-counter.js build, appended to
// the real document; the computed colour of one property of one element is
// recorded. A colour is "#rrggbb", or "#rrggbbaa" when it is translucent.

import { existsSync, readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, extname, join } from "node:path";
import { chromium } from "@playwright/test";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(ORACLE_DIR, "..", "..");
const UI_DIR = join(ROOT, "ui");
const GOLDEN_PATH = join(
  ROOT,
  "crates",
  "companion-overlay",
  "tests",
  "golden",
  "overlay_theme.json",
);
const CHECK = process.argv.includes("--check");
const ORIGIN = "http://oracle.invalid";

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".ttf": "font/ttf",
};

// Custom properties of the overlay document, read through `color: var(--x)`
// so the value is the computed colour whatever way the token is spelled.
const OVERLAY_TOKENS = [
  "bg",
  "bg2",
  "card",
  "line",
  "line-soft",
  "line-strong",
  "text",
  "muted",
  "off",
  "accent",
  "accent2",
  "ok",
  "warn",
  "danger",
  "gold",
  "state-success",
  "state-warning",
  "state-danger",
  "state-disabled",
];

// The ink variables of the loadscreen's own style scope (ui/loadscreen.html).
const LOADSCREEN_TOKENS = ["ink", "ink2", "ink3", "run", "dim", "rule", "edge", "hot"];

const NEXT_BUY = (cls, child) =>
  `<div id="panel"><div class="${cls}">${child}</div></div>`;
const SKILLS = (child) => `<div id="skills" class="opanel">${child}</div>`;
const TIMERS = (child) => `<div id="timers"><div class="tmx">${child}</div></div>`;
const WARDS = (child) =>
  `<div id="wards" class="opanel"><div class="ward-counter">${child}</div></div>`;
const ITEM_DIFF = (child) => `<div id="itemdiff" class="opanel"><div class="item-diff">${child}</div></div>`;

// key -> [markup, selector of the element inside it (null: the markup root),
// computed property]. Keys are the Rust side's names, grouped by panel.
const OVERLAY_PROBES = {
  "plate.border": ['<div id="panel"></div>', null, "borderTopColor"],
  "plate.text": ['<div id="panel"></div>', null, "color"],
  "plate.background": ['<div id="panel"></div>', null, "backgroundColor"],
  "move.hint": ['<div class="op-move-hint"></div>', null, "color"],
  "move.outline": ['<div id="panel"></div>', null, "outlineColor", "moving"],

  "next_buy.name": [NEXT_BUY("orow", '<span class="name"></span>'), ".name", "color"],
  "next_buy.component_name": [
    NEXT_BUY("orow comp", '<span class="name"></span>'),
    ".name",
    "color",
  ],
  "next_buy.icon_border": [NEXT_BUY("orow", '<img class="icon">'), ".icon", "borderTopColor"],
  "next_buy.ready_icon_border": [
    NEXT_BUY("orow comp ready", '<img class="icon">'),
    ".icon",
    "borderTopColor",
  ],
  "next_buy.bar_background": [
    NEXT_BUY("orow", '<div class="bar"><div class="fill"></div></div>'),
    ".bar",
    "backgroundColor",
  ],
  "next_buy.bar_fill": [
    NEXT_BUY("orow", '<div class="bar"><div class="fill"></div></div>'),
    ".fill",
    "backgroundColor",
  ],
  "next_buy.ready_bar_fill": [
    NEXT_BUY("orow ready", '<div class="bar"><div class="fill"></div></div>'),
    ".fill",
    "backgroundColor",
  ],
  "next_buy.gold": [NEXT_BUY("orow", '<span class="gold"></span>'), ".gold", "color"],
  "next_buy.ready_gold": [NEXT_BUY("orow ready", '<span class="gold"></span>'), ".gold", "color"],

  "skills.title": [SKILLS('<div class="op-title"></div>'), ".op-title", "color"],
  "skills.title_rule": [SKILLS('<div class="op-title"></div>'), ".op-title", "borderBottomColor"],
  "skills.key_border": [SKILLS('<div class="sk-keys"><div class="sk-key"></div></div>'), ".sk-key", "borderTopColor"],
  "skills.key": [SKILLS('<div class="sk-keys"><div class="sk-key"></div></div>'), ".sk-key", "color"],
  "skills.next_border": [
    SKILLS('<div class="sk-keys"><div class="sk-key next"></div></div>'),
    ".sk-key",
    "borderTopColor",
  ],
  "skills.next": [SKILLS('<div class="sk-keys"><div class="sk-key next"></div></div>'), ".sk-key", "color"],
  "skills.line": [SKILLS('<div class="sk-next"><b></b></div>'), ".sk-next", "color"],
  "skills.line_key": [SKILLS('<div class="sk-next"><b></b></div>'), "b", "color"],

  "timers.line": [TIMERS('<span class="tmx-line"></span>'), ".tmx-line", "backgroundColor"],
  "timers.grid": [TIMERS('<span class="tmx-grid"></span>'), ".tmx-grid", "backgroundColor"],
  "timers.now": [TIMERS('<span class="tmx-now"></span>'), ".tmx-now", "backgroundColor"],
  "timers.now_label": [TIMERS('<span class="tmx-nowlbl"></span>'), ".tmx-nowlbl", "color"],
  "timers.mark": [TIMERS('<span class="tmx-mark"></span>'), ".tmx-mark", "backgroundColor"],
  "timers.mark_ally": [TIMERS('<span class="tmx-mark ally"></span>'), ".tmx-mark", "backgroundColor"],
  "timers.mark_soon": [TIMERS('<span class="tmx-mark soon"></span>'), ".tmx-mark", "backgroundColor"],
  "timers.mark_enemy": [TIMERS('<span class="tmx-mark enemy"></span>'), ".tmx-mark", "backgroundColor"],
  "timers.quiet": [TIMERS('<span class="tmx-quiet"></span>'), ".tmx-quiet", "color"],
  "timers.row_fill": [TIMERS('<div class="tmx-row"></div>'), ".tmx-row", "backgroundColor"],
  "timers.row_border": [TIMERS('<div class="tmx-row"></div>'), ".tmx-row", "borderTopColor"],
  "timers.label": [TIMERS('<div class="tmx-row"><span class="tmx-lbl"></span></div>'), ".tmx-lbl", "color"],
  "timers.value": [TIMERS('<div class="tmx-row"><span class="tmx-val"></span></div>'), ".tmx-val", "color"],
  "timers.value_soon": [
    TIMERS('<div class="tmx-row soon"><span class="tmx-val"></span></div>'),
    ".tmx-val",
    "color",
  ],
  "timers.value_enemy": [
    TIMERS('<div class="tmx-row enemy"><span class="tmx-val"></span></div>'),
    ".tmx-val",
    "color",
  ],

  "wards.border": [WARDS(""), ".ward-counter", "borderTopColor"],
  "wards.background": [WARDS(""), ".ward-counter", "backgroundColor"],
  "wards.text": [WARDS('<h3 class="ward-counter__title"></h3>'), ".ward-counter__title", "color"],
  "wards.hint": [WARDS('<div class="ward-counter__hint"></div>'), ".ward-counter__hint", "color"],
  "wards.field": [
    WARDS('<div class="ward-counter__cell"></div>'),
    ".ward-counter__cell",
    "backgroundColor",
  ],
  "wards.cell_text": [WARDS('<div class="ward-counter__cell"></div>'), ".ward-counter__cell", "color"],
  "wards.cell_untrackable": [
    WARDS('<div class="ward-counter__cell is-untrackable"></div>'),
    ".ward-counter__cell",
    "color",
  ],
  "wards.cell_unknown": [
    WARDS('<div class="ward-counter__cell is-unknown"></div>'),
    ".ward-counter__cell",
    "color",
  ],
  "wards.badge": [
    WARDS('<div class="ward-counter__cell"><span class="ward-counter__count"></span></div>'),
    ".ward-counter__count",
    "backgroundColor",
  ],
  "wards.badge_text": [
    WARDS('<div class="ward-counter__cell"><span class="ward-counter__count"></span></div>'),
    ".ward-counter__count",
    "color",
  ],

  "item_diff.plate": [ITEM_DIFF(""), ".item-diff", "backgroundColor"],
  "item_diff.line": [ITEM_DIFF(""), ".item-diff", "borderTopColor"],
  "item_diff.text": [ITEM_DIFF(""), ".item-diff", "color"],
  // Not the last row: `.item-diff__row:last-child` takes the rule away.
  "item_diff.line_soft": [
    ITEM_DIFF('<div class="item-diff__row"></div><div class="item-diff__row"></div>'),
    ".item-diff__row",
    "borderBottomColor",
  ],
  "item_diff.line_strong": [
    ITEM_DIFF('<div class="item-diff__slot item-diff__slot--trinket"></div>'),
    ".item-diff__slot--trinket",
    "borderLeftColor",
  ],
  "item_diff.muted": [
    ITEM_DIFF('<div class="item-diff__kills"><span class="item-diff__kills-label"></span></div>'),
    ".item-diff__kills-label",
    "color",
  ],
  "item_diff.gold": [
    ITEM_DIFF('<div class="item-diff__team"><div class="item-diff__sum"></div></div>'),
    ".item-diff__sum",
    "color",
  ],
  "item_diff.accent": [
    ITEM_DIFF(
      '<div class="item-diff__team item-diff__team--right"><div class="item-diff__team-label"></div></div>',
    ),
    ".item-diff__team-label",
    "color",
  ],
  "item_diff.background": [
    ITEM_DIFF('<div class="item-diff__slot"></div>'),
    ".item-diff__slot",
    "backgroundColor",
  ],
  "item_diff.warning": [
    ITEM_DIFF('<div class="item-diff__incomplete"></div>'),
    ".item-diff__incomplete",
    "color",
  ],
  "item_diff.success": [
    ITEM_DIFF('<div class="item-diff__delta item-diff__delta--lead"></div>'),
    ".item-diff__delta",
    "color",
  ],
  "item_diff.danger": [
    ITEM_DIFF('<div class="item-diff__delta item-diff__delta--behind"></div>'),
    ".item-diff__delta",
    "color",
  ],
  "item_diff.disabled": [
    ITEM_DIFF('<div class="item-diff__meta"><span class="item-diff__value item-diff__value--unknown"></span></div>'),
    ".item-diff__value",
    "color",
  ],
  "item_diff.unknown_slot_border": [
    ITEM_DIFF('<div class="item-diff__slot item-diff__slot--unknown"></div>'),
    ".item-diff__slot",
    "borderTopColor",
  ],
};

// The same for ui/loadscreen.html, whose style scope is its own (ink variables,
// no app tokens). The `.trk` markup follows ui/loadscreen.js.
const TRACK = (cls, child) => `<div id="stage"><div class="${cls}">${child}</div></div>`;
const LOADSCREEN_PROBES = {
  "role": [TRACK("trk", '<div class="f f-role"></div>'), ".f-role", "color"],
  "role_lane": [TRACK("trk lane", '<div class="f f-role"></div>'), ".f-role", "color"],
  "rule": [TRACK("trk", '<div class="rule"></div>'), ".rule", "backgroundColor"],
  "rank": [TRACK("trk", '<div class="f f-rank"></div>'), ".f-rank", "color"],
  "winrate": [TRACK("trk", '<div class="f f-wr"></div>'), ".f-wr", "color"],
  "form": [TRACK("trk", '<div class="f f-form"></div>'), ".f-form", "color"],
  "kda": [TRACK("trk", '<div class="f f-kda"></div>'), ".f-kda", "color"],
  "run": [TRACK("trk", '<div class="f f-run"></div>'), ".f-run", "color"],
  "tick": [TRACK("trk", '<div class="trk-tick"></div>'), ".trk-tick", "borderTopColor"],
};

// Runs in the page. Returns the recorded colours of one document.
function measure({ tokens, probes }) {
  const toHex = (value) => {
    const channels = value.match(/-?\d*\.?\d+(?:e-?\d+)?/g)?.map(Number) ?? [];
    let rgb;
    let alpha = 1;
    if (value.startsWith("color(")) {
      rgb = channels.slice(0, 3).map((c) => Math.round(c * 255));
      if (channels.length > 3) alpha = channels[3];
    } else {
      rgb = channels.slice(0, 3).map(Math.round);
      if (channels.length > 3) alpha = channels[3];
    }
    if (rgb.length !== 3 || rgb.some((c) => Number.isNaN(c))) {
      throw new Error(`not a colour: ${value}`);
    }
    const hex = (n) => n.toString(16).padStart(2, "0");
    return `#${rgb.map(hex).join("")}${alpha < 1 ? hex(Math.round(alpha * 255)) : ""}`;
  };

  const sink = document.createElement("div");
  document.body.append(sink);
  const out = { dataTheme: document.documentElement.getAttribute("data-theme"), tokens: {}, elements: {} };

  for (const name of tokens) {
    const probe = document.createElement("div");
    probe.style.color = `var(--${name})`;
    sink.append(probe);
    out.tokens[`--${name}`] = toHex(getComputedStyle(probe).color);
    probe.remove();
  }

  for (const [key, [markup, selector, property, bodyClass]] of Object.entries(probes)) {
    const holder = document.createElement("div");
    holder.innerHTML = markup;
    sink.append(holder);
    const target = selector ? holder.querySelector(selector) : holder.firstElementChild;
    if (!target) throw new Error(`probe ${key}: no element for ${selector}`);
    if (bodyClass) document.body.classList.add(bodyClass);
    out.elements[key] = toHex(getComputedStyle(target)[property]);
    if (bodyClass) document.body.classList.remove(bodyClass);
    holder.remove();
  }
  sink.remove();
  return out;
}

async function measureDocument(browser, file, tokens, probes) {
  const context = await browser.newContext({ javaScriptEnabled: true });
  const page = await context.newPage();
  await page.route(`${ORIGIN}/**`, async (route) => {
    const path = new URL(route.request().url()).pathname.slice(1);
    const full = join(UI_DIR, path);
    if (!full.startsWith(UI_DIR) || !existsSync(full)) return route.fulfill({ status: 404 });
    // Scripts stay out: they would only reach for the Tauri bridge and the
    // measurement is about stylesheets.
    if (extname(full) === ".js") return route.fulfill({ status: 200, contentType: "text/javascript", body: "" });
    return route.fulfill({
      status: 200,
      contentType: MIME[extname(full)] ?? "application/octet-stream",
      body: readFileSync(full),
    });
  });
  await page.goto(`${ORIGIN}/${file}`);
  await page.evaluate(() => document.fonts.ready);
  const result = await page.evaluate(measure, { tokens, probes });
  await context.close();
  return result;
}

const browser = await chromium.launch();
let golden;
try {
  const overlay = await measureDocument(browser, "overlay.html", OVERLAY_TOKENS, OVERLAY_PROBES);
  const loadscreen = await measureDocument(browser, "loadscreen.html", LOADSCREEN_TOKENS, LOADSCREEN_PROBES);
  golden = {
    document: "ui/overlay.html and ui/loadscreen.html, computed by Chromium",
    overlay,
    loadscreen,
  };
} finally {
  await browser.close();
}
const text = JSON.stringify(golden, null, 2) + "\n";

if (!CHECK) {
  mkdirSync(dirname(GOLDEN_PATH), { recursive: true });
  writeFileSync(GOLDEN_PATH, text);
  console.log(
    `wrote overlay_theme.json (${Object.keys(golden.overlay.tokens).length} tokens, ` +
      `${Object.keys(golden.overlay.elements).length} elements, ` +
      `${Object.keys(golden.loadscreen.tokens).length} loadscreen inks)`,
  );
} else if (existsSync(GOLDEN_PATH) && readFileSync(GOLDEN_PATH, "utf8") === text) {
  console.log("overlay_theme.json ok");
} else {
  console.error("overlay_theme.json diverges from the computed overlay document");
  process.exit(1);
}
