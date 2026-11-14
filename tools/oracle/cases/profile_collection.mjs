// Golden cases for the `profile_collection` module of companion-core: the
// collection sub-tab of the profile (`collectionView`, `fetchCollection`,
// `collectionRarityBucket`, `skinSplashUrl`, the ward hydration and the
// splash lightbox of ui/profile-view.js).
//
// The real scripts run in a jsdom window (cases/_profile_window.mjs) under the
// real English i18n; `get_collection` and `get_collection_asset` are scripted,
// and every call the page makes is recorded with its arguments. A page case
// drives the real view with a list of actions (a click on the nth element of a
// selector, a typed search that fires its debounce) and records what the DOM
// shows after the page opened and after every action. The projections turn the
// DOM into the fields the Rust view model carries; the texts are the real
// translations, so the Rust side compares them through its own `t`.
//
// Ops (the first argument of `Date.__profileCollectionOracle`):
//   rarity     `collectionRarityBucket` of a list of skin rows
//   splash     `skinSplashUrl` for pairs of champion id and skin number
//   page       a page over the scripted answers, projected after the open and
//              after every action; `reopen` opens a second page over the same
//              session cache (the recorded calls show what it asked again)
//   lightbox   a page whose nth preview was clicked, then key and click
//              actions on the lightbox: the DOM, the focus and the event flow
//              after each

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";
import { makeProfileWindow, projectCard, projectImg, settle, text, VERSION } from "./_profile_window.mjs";

const UI_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "ui");

const fixtureSandbox = { window: {}, console, Date: FixedDate };
vm.createContext(fixtureSandbox);
vm.runInContext(readFileSync(join(UI_DIR, "..", "tools", "preview", "fixtures.js"), "utf8"), fixtureSandbox, {
  filename: "tools/preview/fixtures.js",
});
const FIXTURES = fixtureSandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;
const plain = (value) => JSON.parse(JSON.stringify(value));

const CHAMPS = {
  15: { slug: "Sivir", name: "Sivir" },
  51: { slug: "Caitlyn", name: "Caitlyn" },
  62: { slug: "MonkeyKing", name: "Wukong" },
  86: { slug: "Garen", name: "Garen" },
  103: { slug: "Ahri", name: "Ahri" },
  222: { slug: "Jinx", name: "Jinx" },
  412: { slug: "Thresh", name: "Thresh" },
};
const DATA_URI = "data:image/png;base64,iVBORw0KGgo=";

// A command named in `hold` answers only when a `release` action says so (in
// call order); after the release every answer is immediate again. This is how a
// case lets a newer request overtake an older one.
function windowFor(spec) {
  const owned = spec.owned === undefined ? plain(FIXTURES.collection) : spec.owned;
  const catalog = spec.catalog === undefined ? plain(FIXTURES.collection) : spec.catalog;
  const held = [];
  let holding = new Set(spec.hold ?? []);
  const answer = (command, value) => {
    if (value && typeof value === "object" && "reject" in value) {
      return holding.has(command) ? new Promise((_, reject) => held.push(() => reject(value.reject))) : value;
    }
    return holding.has(command) ? new Promise((resolve) => held.push(() => resolve(value))) : value;
  };
  const win = makeProfileWindow({
    lang: spec.lang ?? "en",
    champs: spec.champs === undefined ? CHAMPS : spec.champs,
    script: {
      get_collection: (args) => answer("get_collection", args?.catalog ? catalog : owned),
      get_collection_asset: () => answer("get_collection_asset", spec.asset === undefined ? DATA_URI : spec.asset),
    },
  });
  win.release = () => {
    holding = new Set();
    for (const settle of held.splice(0)) settle();
  };
  return win;
}

const attr = (node, name) => (node ? node.getAttribute(name) : null);

function projectSub(sub) {
  if (!sub) return null;
  return { gem: !!sub.querySelector(".col-gem"), text: text(sub.querySelector("span:not(.col-gem)")) };
}

function projectCollectionCard(card) {
  const art = card.querySelector(":scope > div");
  const img = art.querySelector("img");
  const mono = art.querySelector(".col-mono");
  const badge = art.querySelector(".col-badge");
  const cap = art.querySelector(".col-cap");
  const name = cap ? cap.querySelector(".col-name") : null;
  const preview = card.querySelector(":scope > .col-preview");
  return {
    tag: card.tagName.toLowerCase(),
    cls: card.className,
    title: card.title,
    art: {
      cls: art.className,
      img: img ? { ...projectImg(img), loading: img.loading, decoding: img.decoding } : null,
      mono: mono ? { text: mono.textContent, hidden: attr(mono, "aria-hidden") } : null,
      badge: badge ? { text: badge.textContent, title: badge.title } : null,
      cap: cap ? { name: name ? { text: name.textContent, title: name.title } : null, sub: projectSub(cap.querySelector(".col-sub")) } : null,
    },
    preview: preview ? { text: preview.textContent, aria: attr(preview, "aria-label"), type: preview.type } : null,
  };
}

function projectButton(button) {
  return {
    text: button.textContent,
    i18n: button.dataset.i18n ?? null,
    pressed: attr(button, "aria-pressed"),
    type: button.type,
  };
}

function projectPage(win) {
  const page = win.document.querySelector(".col-page");
  const topbar = page.querySelector(".col-topbar");
  const rail = page.querySelector(".col-rail");
  const content = page.querySelector(".col-content");
  const rarityGrid = rail.querySelector(".col-rarity-grid");
  const search = rail.querySelector(".col-search");
  const champGrid = rail.querySelector(".col-champ-grid");
  const head = content.querySelector(".col-content-head");
  const sw = head ? head.querySelector(".col-switch") : null;
  return {
    label: attr(page, "aria-label"),
    topbar: [...topbar.querySelectorAll(":scope > .col-seg")].map((seg) => ({
      cls: seg.className,
      role: attr(seg, "role"),
      label: attr(seg, "aria-label"),
      buttons: [...seg.querySelectorAll("button")].map(projectButton),
    })),
    rail: {
      label: attr(rail, "aria-label"),
      sum: [...rail.querySelectorAll(".col-sum > div")].map((box) => {
        const value = box.querySelector(".col-sum-val");
        return {
          label: text(box.querySelector(".col-sum-label")),
          value: value.childNodes[0].textContent,
          unit: text(value.querySelector("small")),
        };
      }),
      rarity: rarityGrid ? {
        role: attr(rarityGrid, "role"),
        label: attr(rarityGrid, "aria-label"),
        cells: [...rarityGrid.querySelectorAll(".col-rarity-cell")].map((cell) => ({
          cls: cell.className,
          role: attr(cell, "role"),
          n: text(cell.querySelector("b")),
          label: text(cell.querySelector("span:not(.col-gem)")),
          gem: attr(cell.querySelector(".col-gem"), "aria-hidden"),
        })),
      } : null,
      search: search ? {
        placeholder: search.placeholder,
        label: attr(search, "aria-label"),
        value: search.value,
        type: search.type,
        autocomplete: search.autocomplete,
        spellcheck: search.spellcheck,
      } : null,
      champLabel: text(rail.querySelector(".col-rail-label")),
      champs: champGrid ? {
        role: attr(champGrid, "role"),
        label: attr(champGrid, "aria-label"),
        buttons: [...champGrid.querySelectorAll("button")].map((button) => {
          const img = button.querySelector("img");
          return {
            cls: button.className,
            title: button.title,
            pressed: attr(button, "aria-pressed"),
            text: text(button.querySelector("span:last-child")),
            star: text(button.querySelector(".all")),
            img: img ? { ...projectImg(img), loading: img.loading, decoding: img.decoding } : null,
          };
        }),
      } : null,
    },
    content: {
      head: head ? {
        cat: text(head.querySelector(".cat")),
        hits: text(head.querySelector(".hits")),
        switch: sw ? { ...projectButton(sw), text: sw.firstChild.textContent, hidden: attr(sw.querySelector("i"), "aria-hidden") } : null,
      } : null,
      cards: [...content.querySelectorAll(":scope > .state-card")].map((card) => ({ ...projectCard(card), cls: card.className })),
      groups: [...content.querySelectorAll(":scope > .col-group")].map((group) => ({
        label: attr(group, "aria-label"),
        title: text(group.querySelector(".col-group-title")),
        count: text(group.querySelector(".col-group-count")),
        grid: group.querySelector(".col-grid").className,
        cards: [...group.querySelectorAll(".col-grid > .col-card")].map(projectCollectionCard),
      })),
    },
  };
}

function projectLightbox(win) {
  const overlay = win.document.querySelector(".col-lightbox");
  if (!overlay) return null;
  const inner = overlay.querySelector(".col-lb-inner");
  const bar = inner.querySelector(".col-lb-bar");
  const close = bar.querySelector(".col-lb-close");
  return {
    parent: overlay.parentElement.tagName,
    role: attr(overlay, "role"),
    modal: attr(overlay, "aria-modal"),
    label: attr(overlay, "aria-label"),
    img: projectImg(inner.querySelector("img")),
    bar: { cls: bar.className, title: text(bar.querySelector(".t")), sub: projectSub(bar.querySelector(".col-sub")) },
    close: { text: close.textContent, type: close.type },
  };
}

function focusOf(win) {
  const active = win.document.activeElement;
  if (!active || active === win.document.body) return "body";
  if (active.classList.contains("col-lb-close")) return "close";
  if (active.classList.contains("col-preview")) {
    return `preview:${[...win.document.querySelectorAll(".col-preview")].indexOf(active)}`;
  }
  return active.className || active.tagName.toLowerCase();
}

async function open(win, puuid) {
  const page = win.run(`collectionView(${JSON.stringify(puuid ?? null)})`);
  win.document.getElementById("host").appendChild(page);
  return page;
}

async function act(win, action) {
  const nth = (selector) => win.document.querySelectorAll(selector)[action.nth ?? 0];
  switch (action.op) {
    case "click": nth(action.sel).dispatchEvent(new win.MouseEvent("click", { bubbles: true })); break;
    case "type": {
      const input = win.document.querySelector(".col-search");
      input.value = action.value;
      input.dispatchEvent(new win.Event("input", { bubbles: true }));
      break;
    }
    case "debounce": win.flushTimers(); break;
    case "leave": win.document.querySelector(".col-page").remove(); break;
    case "reopen": await open(win, action.puuid); break;
    case "release": win.release(); break;
    default: throw new Error(`profile_collection oracle: unknown action ${action.op}`);
  }
  await settle();
}

Date.__profileCollectionOracle = async (op, spec) => {
  switch (op) {
    // The catalog the cases run against, for the Rust side.
    case "catalog": return { version: VERSION, champs: CHAMPS };
    // The preview fixture the page cases run over unless they bring their own.
    case "fixture": return plain(FIXTURES.collection);
    case "rarity": {
      const win = windowFor(spec);
      return spec.skins.map((skin) => win.run(`collectionRarityBucket(${JSON.stringify(skin)})`));
    }
    case "splash": {
      const win = windowFor(spec);
      return spec.pairs.map(([championId, num]) => win.run(`skinSplashUrl(${JSON.stringify(championId)}, ${JSON.stringify(num)})`));
    }
    case "page": {
      const win = windowFor(spec);
      await open(win, spec.puuid);
      await settle();
      const steps = [projectPage(win)];
      for (const action of spec.actions ?? []) {
        await act(win, action);
        steps.push(win.document.querySelector(".col-page") ? projectPage(win) : null);
      }
      return { steps, calls: plain(win.__calls) };
    }
    case "lightbox": {
      const win = windowFor(spec);
      await open(win, spec.puuid);
      await settle();
      for (const action of spec.before ?? []) await act(win, action);
      win.document.querySelectorAll(".col-preview")[spec.preview ?? 0].focus();
      win.document.querySelectorAll(".col-preview")[spec.preview ?? 0].click();
      const reached = { count: 0 };
      win.document.body.addEventListener("keydown", () => { reached.count += 1; });
      const steps = [{ lightbox: projectLightbox(win), focus: focusOf(win), body: win.document.body.children.length }];
      for (const action of spec.actions ?? []) {
        let prevented = null;
        reached.count = 0;
        if (action.key !== undefined) {
          const event = new win.KeyboardEvent("keydown", { key: action.key, bubbles: true, cancelable: true });
          (win.document.activeElement ?? win.document.body).dispatchEvent(event);
          prevented = event.defaultPrevented;
        } else if (action.click !== undefined) {
          const target = {
            overlay: ".col-lightbox", inner: ".col-lb-inner", image: ".col-lb-inner img", bar: ".col-lb-bar", close: ".col-lb-close",
          }[action.click];
          win.document.querySelector(target).dispatchEvent(new win.MouseEvent("click", { bubbles: true }));
        } else if (action.focusBody) {
          win.document.activeElement.blur();
        }
        await settle();
        steps.push({ action, prevented, reachedBody: reached.count, lightbox: projectLightbox(win), focus: focusOf(win) });
      }
      return { steps, calls: plain(win.__calls) };
    }
    default:
      throw new Error(`profile_collection oracle: unknown op ${op}`);
  }
};

const c = (id, op, spec) => ({ id, fn: "Date.__profileCollectionOracle", args: [op, spec] });

const base = plain(FIXTURES.collection);
const skin = (skinId, over = {}) => ({ skinId, championId: Math.floor(skinId / 1000), num: skinId % 1000, name: `Skin ${skinId}`, rarity: "epic", ...over });
const click = (sel, nth = 0) => ({ op: "click", sel, nth });
const topSeg = (index) => `.col-seg:nth-child(${index})`;
const CATS = (index) => click(".col-seg:not(.right) button", index);
const GROUPS = (index) => click(".col-seg.right button", index);

const rarityRows = [
  skin(1001, { rarity: "mythic" }), skin(1002, { rarity: "ultimate" }), skin(1003, { rarity: "legendary" }), skin(1004, { rarity: "epic" }),
  skin(1005, { rarity: "rare" }), skin(1006, { rarity: "kMythic" }), skin(1007, { rarity: "" }), skin(1008, { rarity: null }),
  skin(1009, { rarity: undefined }), skin(1010, { rarity: "transcendent" }), skin(1011, { rarity: "prestige" }),
  skin(1012, { rarity: "legendary", name: "Prestige Cat" }), skin(1013, { rarity: "epic", name: "prestige lowercase" }),
  skin(1014, { rarity: "epic", name: "Prestigious" }), skin(1015, { rarity: "epic", name: "PRESTIGE_x" }),
  skin(1016, { rarity: "epic", name: " Prestige leading space" }), skin(1017, { rarity: "mythic", name: "Prestige Mythic" }),
  skin(1018, { rarity: "rare", name: undefined }), skin(1019, { rarity: "epic", name: null }), skin(1020, { rarity: "Epic" }),
  skin(1021, { rarity: "epic", name: "Prestige" }), skin(1022, { rarity: "epic", name: "Prestige-Edition" }),
  skin(1023, { rarity: "epic", name: "The Prestige" }), skin(1024, { rarity: 5 }),
];

const manySkins = [
  skin(103014, { name: "Star Guardian Ahri", rarity: "epic", chromas: 8 }),
  skin(103027, { name: "Spirit Blossom Ahri", rarity: "legendary" }),
  skin(222004, { name: "Star Guardian Jinx", rarity: "epic", chromas: 6 }),
  skin(222040, { name: "Prestige Battle Cat Jinx", rarity: "legendary" }),
  skin(51011, { name: "Pulsefire Caitlyn", rarity: "epic" }),
  skin(86013, { name: "God-King Garen", rarity: "legendary" }),
  skin(15002, { name: "Warrior Princess Sivir", rarity: "rare" }),
  skin(62003, { name: "Jade Dragon Wukong", rarity: "ultimate" }),
  skin(412001, { name: "Blood Moon Thresh", rarity: "mythic" }),
];

const itemsFixture = {
  skins: [base.skins[0]],
  icons: [{ id: 29, img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/29.jpg" }, 23, { id: 7 }],
  wards: [{ id: 1, name: "Bat-o-lantern Ward", group: "Harrowing 2012" }, { id: 6, name: "Deathbloom Ward", group: "Harrowing 2012" }, { id: 9, name: "Plain Ward" }, { id: 12 }, 15,
    { id: 20, name: "Imaged Ward", group: "Event", img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/ward-skins/20.png" }],
  emotes: [{ id: 1547, name: "Mastery 7" }, { id: 2, name: "Nice Try", img: "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/emotes/2.png" }, { id: 3 }, 4],
};

export default {
  module: "profile_collection",
  scripts: [],
  cases: [
    c("catalog", "catalog", {}),
    c("fixture-collection", "fixture", {}),
    c("rarity-buckets", "rarity", { skins: rarityRows }),
    c("splash-urls", "splash", { pairs: [[103, 14], [62, 1], [62, 0], [999, 1], [103, 0], [86, 13], [60015, 3]] }),
    c("splash-no-catalog", "splash", { champs: {}, pairs: [[103, 14]] }),

    // The fixture of the preview: the same data the Live Suite shows.
    c("fixture-open", "page", {}),
    c("fixture-group-rarity", "page", { actions: [GROUPS(1)] }),
    c("fixture-group-rarity-and-back", "page", { actions: [GROUPS(1), GROUPS(0)] }),
    c("fixture-group-same-chip-twice", "page", { actions: [GROUPS(0)] }),
    c("fixture-show-all", "page", { actions: [click(".col-switch")] }),
    c("fixture-show-all-and-back", "page", { actions: [click(".col-switch"), click(".col-switch")] }),
    c("fixture-show-all-group-rarity", "page", { actions: [click(".col-switch"), GROUPS(1)] }),
    c("fixture-show-all-search", "page", { actions: [click(".col-switch"), { op: "type", value: "Pulsefire" }, { op: "debounce" }] }),
    c("fixture-search-owned", "page", { actions: [{ op: "type", value: "Pulsefire" }, { op: "debounce" }] }),
    c("fixture-search-before-debounce", "page", { actions: [{ op: "type", value: "Pulsefire" }] }),
    c("fixture-search-champion-name", "page", { actions: [{ op: "type", value: "jinx" }, { op: "debounce" }] }),
    c("fixture-search-trimmed-and-cased", "page", { actions: [{ op: "type", value: "  STAR guardian " }, { op: "debounce" }] }),
    c("fixture-search-no-hits", "page", { actions: [{ op: "type", value: "zzzz" }, { op: "debounce" }] }),
    c("fixture-search-no-hits-reset", "page", { actions: [{ op: "type", value: "zzzz" }, { op: "debounce" }, click(".state-card .mini")] }),
    c("fixture-search-champ-grid-filter", "page", { actions: [{ op: "type", value: "ah" }, { op: "debounce" }] }),
    c("fixture-search-champ-grid-no-hit-keeps-all", "page", { actions: [{ op: "type", value: "qq" }, { op: "debounce" }] }),
    c("fixture-pick-champion", "page", { actions: [click(".col-champ", 1)] }),
    c("fixture-pick-champion-twice-clears", "page", { actions: [click(".col-champ", 1), click(".col-champ", 1)] }),
    c("fixture-pick-champion-then-all", "page", { actions: [click(".col-champ", 2), click(".col-champ", 0)] }),
    c("fixture-pick-unowned-champion", "page", { actions: [click(".col-champ", 4)] }),
    c("fixture-pick-champion-rarity", "page", { actions: [click(".col-champ", 1), GROUPS(1)] }),
    c("fixture-pick-champion-show-all", "page", { actions: [click(".col-champ", 1), click(".col-switch")] }),
    c("fixture-icons", "page", { actions: [CATS(1)] }),
    c("fixture-wards", "page", { actions: [CATS(2)] }),
    c("fixture-emotes", "page", { actions: [CATS(3)] }),
    c("fixture-icons-search-id", "page", { actions: [CATS(1), { op: "type", value: "29" }, { op: "debounce" }] }),
    c("fixture-wards-search-group", "page", { actions: [CATS(2), { op: "type", value: "harrowing" }, { op: "debounce" }] }),
    c("fixture-emotes-search", "page", { actions: [CATS(3), { op: "type", value: "gg" }, { op: "debounce" }] }),
    c("fixture-emotes-search-no-hits", "page", { actions: [CATS(3), { op: "type", value: "qqq" }, { op: "debounce" }] }),
    c("fixture-category-back-to-skins", "page", { actions: [CATS(1), CATS(0)] }),
    c("fixture-category-same-twice", "page", { actions: [CATS(0)] }),
    c("fixture-search-survives-category", "page", { actions: [{ op: "type", value: "Pulsefire" }, { op: "debounce" }, CATS(1), CATS(0)] }),
    c("fixture-reopen-uses-session-cache", "page", { actions: [{ op: "leave" }, { op: "reopen" }] }),
    c("fixture-reopen-resets-view-state", "page", { actions: [GROUPS(1), click(".col-switch"), { op: "leave" }, { op: "reopen" }] }),
    c("fixture-reopen-other-puuid", "page", { puuid: "own", actions: [{ op: "leave" }, { op: "reopen", puuid: "other" }] }),
    c("fixture-reopen-with-catalog-cached", "page", { actions: [click(".col-switch"), { op: "leave" }, { op: "reopen" }, click(".col-switch")] }),
    c("fixture-puuid-padded", "page", { puuid: "  abc  " }),
    c("fixture-puuid-empty", "page", { puuid: "   " }),
    c("fixture-de", "page", { lang: "de", actions: [GROUPS(1), click(".col-switch")] }),
    c("fixture-ko-icons", "page", { lang: "ko", actions: [CATS(1)] }),

    // What the backend can answer instead.
    c("data-error", "page", { owned: { reject: "lcu down" } }),
    c("data-error-reopen-stays-cached", "page", { owned: { reject: "lcu down" }, actions: [{ op: "leave" }, { op: "reopen" }] }),
    c("data-empty-object", "page", { owned: {} }),
    c("data-null", "page", { owned: null }),
    c("data-string", "page", { owned: "nope" }),
    c("data-only-icons", "page", { owned: { icons: [1, 2, 3] } }),
    c("data-only-icons-skins-tab", "page", { owned: { icons: [1, 2, 3] }, actions: [] }),
    c("data-only-total-skins", "page", { owned: { totalSkins: 12 } }),
    c("data-skins-not-array", "page", { owned: { skins: "x", icons: [1] } }),
    c("data-no-champion-catalog", "page", { champs: {}, actions: [click(".col-switch")] }),
    c("data-unknown-champion-names", "page", { owned: { skins: [skin(9001), skin(9002)] }, actions: [{ op: "type", value: "#9001" }, { op: "debounce" }] }),
    c("data-skin-without-name", "page", { owned: { skins: [skin(103001, { name: undefined }), skin(103002, { name: "" })] } }),
    c("data-skin-raw-cdragon-rarity-token", "page", { owned: { skins: [{ skinId: 103005, championId: 103, num: 5, rarity: "kLegendary" }] } }),
    c("data-skin-num-sort-and-name-tie", "page", { owned: { skins: [skin(103030, { name: "B" }), skin(103002, { name: "Z" }), skin(103010, { name: "M", num: 2 }), skin(103011, { name: "A", num: 2 })] } }),
    c("data-chromas", "page", { owned: { skins: [skin(103001, { chromas: 3 }), skin(103002, { chromas: 0 }), skin(103003, { chromas: -1 })] } }),
    c("data-rarity-tokens", "page", { owned: { skins: rarityRows.slice(0, 12) }, actions: [GROUPS(1)] }),
    c("data-all-six-rarities", "page", { owned: { skins: manySkins }, actions: [GROUPS(1)] }),
    c("data-all-six-rarities-by-champ", "page", { owned: { skins: manySkins } }),
    c("data-single-skin-singular", "page", { owned: { skins: [skin(103014)] } }),
    c("data-single-skin-rarity-singular", "page", { owned: { skins: [skin(103014)] }, actions: [GROUPS(1)] }),
    c("data-many-in-one-group", "page", { owned: { skins: Array.from({ length: 12 }, (_, i) => skin(103001 + i, { name: `Ahri ${i}` })) } }),
    c("data-catalog-unavailable", "page", { catalog: { reject: "cdragon down" }, actions: [click(".col-switch")] }),
    c("data-catalog-empty-object", "page", { catalog: {}, actions: [click(".col-switch")] }),
    c("data-catalog-not-array", "page", { catalog: { catalog: "x" }, actions: [click(".col-switch")] }),
    c("data-catalog-owned-marked", "page", { owned: { skins: [skin(103014)] }, catalog: { catalog: [skin(103014), skin(103015), skin(222001)] }, actions: [click(".col-switch")] }),
    c("data-catalog-rarity-groups", "page", { owned: { skins: [skin(103014, { rarity: "legendary" })] }, catalog: { catalog: [skin(103014, { rarity: "legendary" }), skin(103015), skin(222001, { rarity: "mythic" })] }, actions: [click(".col-switch"), GROUPS(1)] }),
    c("data-catalog-while-loading-toggled-off", "page", { owned: { skins: [skin(103014)] }, catalog: { catalog: [skin(103014), skin(103015)] }, actions: [click(".col-switch"), click(".col-switch"), click(".col-switch")] }),

    // Inventories: bare ids, enriched entries, wards and the hydration chain.
    c("inventories-all", "page", { owned: itemsFixture, actions: [CATS(1)] }),
    c("inventories-wards", "page", { owned: itemsFixture, actions: [CATS(2)] }),
    c("inventories-emotes", "page", { owned: itemsFixture, actions: [CATS(3)] }),
    c("inventories-wards-group-order", "page", { owned: { wards: [{ id: 1, name: "A", group: "Zeta" }, { id: 2, name: "B", group: "Alpha" }, { id: 3, name: "C", group: "Zeta" }, { id: 4, name: "D" }] }, actions: [CATS(2)] }),
    c("inventories-icons-empty-category", "page", { owned: { skins: [skin(103014)] }, actions: [CATS(1)] }),
    c("inventories-wards-search-name", "page", { owned: itemsFixture, actions: [CATS(2), { op: "type", value: "bat" }, { op: "debounce" }] }),
    c("inventories-wards-search-no-hits", "page", { owned: itemsFixture, actions: [CATS(2), { op: "type", value: "qqq" }, { op: "debounce" }] }),
    c("ward-asset-not-a-data-uri", "page", { owned: itemsFixture, asset: "https://example.com/x.png", actions: [CATS(2)] }),
    c("ward-asset-null", "page", { owned: itemsFixture, asset: null, actions: [CATS(2)] }),
    c("ward-asset-rejected", "page", { owned: itemsFixture, asset: { reject: "nope" }, actions: [CATS(2)] }),
    c("ward-asset-rerender-asks-again", "page", { owned: itemsFixture, actions: [CATS(2), { op: "type", value: "ward" }, { op: "debounce" }] }),
    c("ward-asset-held-then-answered", "page", { owned: itemsFixture, hold: ["get_collection_asset"], actions: [CATS(2), { op: "release" }] }),
    c("ward-asset-card-gone-before-answer", "page", { owned: itemsFixture, hold: ["get_collection_asset"], actions: [CATS(2), CATS(0), { op: "release" }] }),
    c("ward-asset-card-rebuilt-before-answer", "page", { owned: itemsFixture, hold: ["get_collection_asset"], actions: [CATS(2), { op: "type", value: "ward" }, { op: "debounce" }, { op: "release" }] }),
    c("ward-asset-late-answer-after-leaving", "page", { owned: itemsFixture, hold: ["get_collection_asset"], actions: [CATS(2), { op: "leave" }, { op: "release" }] }),

    // Answers that arrive late: the page that asked may be gone, another one may have taken over.
    c("held-open-then-answered", "page", { hold: ["get_collection"], actions: [{ op: "release" }] }),
    c("held-open-left-before-answer", "page", { hold: ["get_collection"], actions: [{ op: "leave" }, { op: "release" }] }),
    c("held-open-left-and-reopened", "page", { hold: ["get_collection"], actions: [{ op: "leave" }, { op: "reopen" }, { op: "release" }] }),
    c("held-open-error-left-and-reopened", "page", { owned: { reject: "late" }, hold: ["get_collection"], actions: [{ op: "leave" }, { op: "reopen" }, { op: "release" }] }),
    c("held-open-left-then-cached-for-next-open", "page", { hold: ["get_collection"], actions: [{ op: "leave" }, { op: "release" }, { op: "reopen" }] }),
    c("held-catalog-answered", "page", { hold: ["get_collection"], actions: [{ op: "release" }, click(".col-switch")] }),

    // The lightbox.
    c("lightbox-open", "lightbox", {}),
    c("lightbox-second-preview", "lightbox", { preview: 2 }),
    c("lightbox-escape-restores-focus", "lightbox", { actions: [{ key: "Escape" }] }),
    c("lightbox-tab-stays-on-close", "lightbox", { actions: [{ key: "Tab" }, { key: "Tab" }] }),
    c("lightbox-other-keys-do-nothing", "lightbox", { actions: [{ key: "a" }, { key: "Enter" }, { key: "ArrowRight" }, { key: " " }] }),
    c("lightbox-tab-after-focus-left", "lightbox", { actions: [{ focusBody: true }, { key: "Tab" }] }),
    c("lightbox-click-overlay-closes", "lightbox", { actions: [{ click: "overlay" }] }),
    c("lightbox-click-image-closes", "lightbox", { actions: [{ click: "image" }] }),
    c("lightbox-click-bar-closes", "lightbox", { actions: [{ click: "bar" }] }),
    c("lightbox-click-inner-closes", "lightbox", { actions: [{ click: "inner" }] }),
    c("lightbox-click-close-closes", "lightbox", { actions: [{ click: "close" }] }),
    c("lightbox-keys-after-close-do-nothing", "lightbox", { actions: [{ key: "Escape" }, { key: "Escape" }, { key: "Tab" }] }),
    c("lightbox-reopen-after-escape", "lightbox", { actions: [{ key: "Escape" }], preview: 1 }),
    c("lightbox-prestige-by-name", "lightbox", { preview: 3 }),
    c("lightbox-not-owned-catalog", "lightbox", { before: [click(".col-switch")], preview: 5 }),
    c("lightbox-without-champion-catalog", "lightbox", { champs: {} }),
    c("lightbox-skin-without-name", "lightbox", { owned: { skins: [skin(103001, { name: undefined })] } }),
    c("lightbox-de", "lightbox", { lang: "de" }),
    c("lightbox-rarity-view", "lightbox", { before: [GROUPS(1)], preview: 0 }),
  ],
};
