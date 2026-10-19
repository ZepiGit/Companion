// Tests für ui/item-diff.js (T2.2): reine compute-Logik per vm ohne DOM,
// Renderer per jsdom mit echtem dom.js. I18N und LolData sind reine
// Resolver-Testdoubles — kein Netzwerk, keine Integration in overlay.js (T2.9).
import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { createContext, runInContext } from "node:vm";
import { JSDOM } from "jsdom";

const read = name => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
const MODULE = read("item-diff.js");
const DOM_SRC = read("dom.js");
const CSS_RAW = read("item-diff.css");
// Cross-Realm-Werte vor deepEqual in Plain-Objekte der Test-Realm überführen.
const plain = x => JSON.parse(JSON.stringify(x));

// ---- Fixtures ---------------------------------------------------------------

const CATALOG = {
  1001: { gold: 300, name: "Boots" },
  1055: { gold: 450, name: "Doran's Blade" },
  2003: { gold: 50, name: "Health Potion" },
  2055: { gold: 75, name: "Control Ward" },
  3031: { gold: 3400, name: "Infinity Edge" },
  3340: { gold: 0, name: "Stealth Ward" },
  // Verbotene Preisformen: ungültig statt geraten.
  9001: { gold: Number.NaN, name: "NaN price" },
  9002: { gold: -5, name: "Negative price" },
  9003: { gold: { total: 500 }, name: "Roh-DD-Form (nicht normalisiert)" },
};

const item = (id, count = 1, slot = 0) => ({ id, count, slot });
const player = (team, n, items, extra = {}) => ({
  key: `${team}:${n}`, isMe: false, champion: `Champ ${team}${n}`, championKey: null, team,
  kills: 0, deaths: 0, assists: 0, items, ...extra,
});
// Fünf Spieler eines Teams; `make(i)` liefert die Items je Index.
const squad = (team, make, extra = () => ({})) => [0, 1, 2, 3, 4].map(i => player(team, i, make(i), extra(i)));
const live = (team, players) => ({ inGame: true, sessionKey: "s", team, players });
const deepFreeze = o => {
  if (o && typeof o === "object" && !Object.isFrozen(o)) {
    Object.freeze(o);
    for (const v of Object.values(o)) deepFreeze(v);
  }
  return o;
};

// Reiner Ladeweg: absichtlich ohne document/el/I18N — compute darf nichts davon brauchen.
function loadPure() {
  const sandbox = { window: {} };
  createContext(sandbox);
  runInContext(MODULE, sandbox);
  return sandbox.window.ItemDiff;
}
const { compute } = loadPure();
const calc = (liveSnapshot, items = CATALOG) => plain(compute(liveSnapshot, items));

// ---- compute ----------------------------------------------------------------

test("Export: genau compute und render, eingefroren, ohne Top-Level-Arbeit", () => {
  const api = loadPure();
  assert.deepEqual(Object.keys(api).sort(), ["compute", "render"]);
  assert.ok(Object.isFrozen(api));
});

test("5v5: ORDER und CHAOS als eigenes Team → Summen, Kills, Delta, Richtung, Eingangsindex", () => {
  // Rollen/Champions widersprechen der Eingangsreihenfolge absichtlich.
  const order = squad("ORDER", i => [item(1001, i + 1)], i => ({ kills: i + 1, champion: ["Zed", "Ahri", "Jinx", "Thresh", "Garen"][4 - i], position: ["UTILITY", "TOP", "MIDDLE", "BOTTOM", "JUNGLE"][i] }));
  const chaos = squad("CHAOS", i => [item(1055, i + 1)], i => ({ kills: 2 * i }));
  // Eingang verschränkt: Teamfilterung muss die Reihenfolge je Team erhalten.
  const players = [];
  for (let i = 0; i < 5; i += 1) players.push(chaos[i], order[i]);

  const asOrder = calc(live("ORDER", players));
  assert.equal(asOrder.left.team, "ORDER");
  assert.equal(asOrder.right.team, "CHAOS");
  assert.equal(asOrder.left.knownValue, 300 * 15);
  assert.equal(asOrder.right.knownValue, 450 * 15);
  assert.equal(asOrder.left.complete && asOrder.right.complete, true);
  assert.equal(asOrder.left.kills, 15);
  assert.equal(asOrder.right.kills, 20);
  assert.equal(asOrder.delta, 4500 - 6750);
  assert.equal(asOrder.leader, "right");
  assert.equal(asOrder.rows.length, 5);
  assert.deepEqual(asOrder.rows.map(r => r.index), [0, 1, 2, 3, 4]);
  assert.deepEqual(asOrder.rows.map(r => r.left.key), ["ORDER:0", "ORDER:1", "ORDER:2", "ORDER:3", "ORDER:4"]);
  assert.deepEqual(asOrder.rows.map(r => r.right.key), ["CHAOS:0", "CHAOS:1", "CHAOS:2", "CHAOS:3", "CHAOS:4"]);
  assert.equal(asOrder.rows[0].left.champion, "Garen");

  // Eigenes Team CHAOS steht ebenfalls links, Vorzeichen kippen.
  const asChaos = calc(live("CHAOS", players));
  assert.equal(asChaos.left.team, "CHAOS");
  assert.equal(asChaos.right.team, "ORDER");
  assert.equal(asChaos.delta, 2250);
  assert.equal(asChaos.leader, "left");
  assert.deepEqual(asChaos.rows.map(r => r.left.key), ["CHAOS:0", "CHAOS:1", "CHAOS:2", "CHAOS:3", "CHAOS:4"]);
  assert.equal(asChaos.left.kills, 20);
});

test("Gleichstand ergibt delta 0 und leader equal", () => {
  const model = calc(live("ORDER", [...squad("ORDER", () => [item(3031)]), ...squad("CHAOS", () => [item(3031)])]));
  assert.equal(model.delta, 0);
  assert.equal(model.leader, "equal");
});

test("Wert = DD-gold × count; Komponenten, 2055, Trinket, Katalogpreis 0; fremde Preisfelder zählen nicht", () => {
  const noisy = { price: 7777, itemGold: 88888, currentGold: 99999, gold: 4242 };
  const p = player("ORDER", 0, [
    { ...item(1001, 2, 0), ...noisy },        // 600
    { ...item(2055, 3, 1), ...noisy },        // 225 (Verbrauchsgut/Ward zählt)
    { ...item(3340, 1, 6), ...noisy },        // 0 (Trinket, Katalogwert 0 ist gültig)
    { ...item(2003, 5, 2), ...noisy },        // 250
  ], { itemGold: 123456, price: 5, currentGold: 31337 });
  const model = calc(live("ORDER", [p, ...squad("ORDER", () => []).slice(1), ...squad("CHAOS", () => [])]));
  assert.equal(model.rows[0].left.value, 600 + 225 + 0 + 250);
  assert.equal(model.rows[0].left.slots[1].count, 3);
  // Ohne numerisches Katalog-gold darf kein fremdes Preisfeld einspringen.
  const catalog = { 9001: { gold: { total: 500 }, price: 7777, itemGold: 88888, currentGold: 99999, netCost: 4242, name: "x" } };
  const priced = player("ORDER", 0, [{ ...item(9001, 1, 0), price: 7777, itemGold: 88888 }]);
  const fallback = calc(live("ORDER", [priced, ...squad("ORDER", () => []).slice(1), ...squad("CHAOS", () => [])]), catalog);
  assert.equal(fallback.rows[0].left.value, null);
});

test("Roh-DD-Form gold.total, NaN und negative Preise sind unbekannt, nie 0", () => {
  for (const id of [9001, 9002, 9003]) {
    const model = calc(live("ORDER", [player("ORDER", 0, [item(id)]), player("CHAOS", 0, [])]));
    assert.equal(model.rows[0].left.value, null, `ID ${id}`);
    assert.equal(model.left.knownValue, 0);
    assert.equal(model.left.complete, false);
    assert.equal(model.delta, null);
  }
});

test("Sonder-IDs: 2419/2421/2424 → 0, 2423 → 650 × count, auch ohne Katalog", () => {
  const items = deepFreeze({ 2419: { gold: 9999 }, 2423: { gold: 1 }, 2421: { gold: 5 }, 2424: { gold: 7 } });
  for (const catalog of [null, undefined, {}, items]) {
    const p = (id, count) => calc(live("ORDER", [player("ORDER", 0, [item(id, count)]), player("CHAOS", 0, [])]), catalog).rows[0].left.value;
    assert.equal(p(2419, 1), 0);
    assert.equal(p(2421, 3), 0);
    assert.equal(p(2424, 2), 0);
    assert.equal(p(2423, 1), 650);
    assert.equal(p(2423, 2), 1300);
  }
});

test("Unbekannte normale ID → Spielerwert null, Team unvollständig, Delta null, keine Nullsumme", () => {
  const order = squad("ORDER", i => (i === 2 ? [item(1001), item(777777, 1, 1)] : [item(1001)]));
  const chaos = squad("CHAOS", () => [item(1001)]);
  const model = calc(live("ORDER", [...order, ...chaos]));
  assert.equal(model.rows[2].left.value, null);
  // Die bekannten Items des unbekannten Spielers bleiben als Slots sichtbar.
  assert.equal(model.rows[2].left.slots[0].id, 1001);
  assert.equal(model.left.knownValue, 4 * 300);
  assert.equal(model.left.complete, false);
  assert.equal(model.right.complete, true);
  assert.equal(model.delta, null);
  assert.equal(model.leader, null);
});

test("items:null ist unbekannt, items:[] ist bekannt leer — auch ohne Katalog", () => {
  const unknown = calc(live("ORDER", [player("ORDER", 0, null), player("CHAOS", 0, null)]), null).rows[0].left;
  assert.equal(unknown.value, null);
  assert.deepEqual(unknown.slots, new Array(7).fill(null));
  const empty = calc(live("ORDER", [player("ORDER", 0, []), player("CHAOS", 0, [])]), null).rows[0].left;
  assert.equal(empty.value, 0);
  assert.deepEqual(empty.slots, new Array(7).fill(null));

  // Fünf bekannt leere Inventare: vollständige echte Null, kein Unbekannt.
  const zero = calc(live("ORDER", [...squad("ORDER", () => []), ...squad("CHAOS", () => [])]), null);
  assert.equal(zero.left.complete && zero.right.complete, true);
  assert.equal(zero.delta, 0);
  assert.equal(zero.leader, "equal");

  // Katalog null + echtes Item: unbekannt statt 0.
  const noCatalog = calc(live("ORDER", [player("ORDER", 0, [item(1001)]), player("CHAOS", 0, [])]), null);
  assert.equal(noCatalog.rows[0].left.value, null);
  // Ein Spieler mit items:null macht die Teamsumme unvollständig, nie 0-vollständig.
  const mixed = calc(live("ORDER", [...squad("ORDER", i => (i === 0 ? null : [])), ...squad("CHAOS", () => [])]), null);
  assert.equal(mixed.left.complete, false);
  assert.equal(mixed.delta, null);
});

test("Ungültiger/doppelter Slot und fehlende Pflichtfelder → Spielerwert null statt Raten", () => {
  const cases = {
    "Slot 7": [item(1001, 1, 7)],
    "Slot -1": [item(1001, 1, -1)],
    "Slot 1.5": [item(1001, 1, 1.5)],
    "Slot fehlt": [{ id: 1001, count: 1 }],
    "Slot doppelt": [item(1001, 1, 2), item(1055, 1, 2)],
    "count fehlt": [{ id: 1001, slot: 0 }],
    "count negativ": [item(1001, -1, 0)],
    "count Bruch": [item(1001, 0.5, 0)],
    "id fehlt": [{ count: 1, slot: 0 }],
    "id String": [{ id: "1001", count: 1, slot: 0 }],
    "Eintrag null": [null],
  };
  for (const [label, items] of Object.entries(cases)) {
    const row = calc(live("ORDER", [player("ORDER", 0, items), player("CHAOS", 0, [])])).rows[0].left;
    assert.equal(row.value, null, label);
  }
});

test("count 0 und ID 0 tragen nichts bei und belegen keinen Slot", () => {
  const p = player("ORDER", 0, [item(1001, 0, 0), item(777777, 0, 1), item(0, 1, 2), { id: 0, count: 0, slot: 3 }, item(1055, 2, 4)]);
  const row = calc(live("ORDER", [p, player("CHAOS", 0, [])])).rows[0].left;
  assert.equal(row.value, 900);
  assert.deepEqual(row.slots.map(s => s && s.id), [null, null, null, null, 1055, null, null]);
});

test("Slots folgen dem slot-Feld, nicht der Quellreihenfolge; Quellen bleiben unverändert", () => {
  const source = deepFreeze(live("ORDER", [
    player("ORDER", 0, [item(3340, 1, 6), item(2055, 1, 3), item(1001, 2, 0)]),
    player("CHAOS", 0, [item(1055, 1, 5)]),
  ]));
  const catalog = deepFreeze(JSON.parse(JSON.stringify(CATALOG)));
  const before = JSON.stringify([source, catalog]);
  const model = calc(source, catalog);
  assert.deepEqual(model.rows[0].left.slots.map(s => s && s.id), [1001, null, null, 2055, null, null, 3340]);
  assert.deepEqual(model.rows[0].left.slots[0], { id: 1001, count: 2, slot: 0 });
  assert.equal(JSON.stringify([source, catalog]), before);
  // Spielermodell teilt keine Slotobjekte mit der Quelle.
  const direct = compute(source, catalog);
  assert.notEqual(direct.rows[0].left.slots[0], source.players[0].items[2]);
});

test("Kein aktives Spiel, fehlendes Team, fehlende Hälfte → null", () => {
  const full = [...squad("ORDER", () => []), ...squad("CHAOS", () => [])];
  assert.equal(compute(null, CATALOG), null);
  assert.equal(compute(undefined, CATALOG), null);
  assert.equal(compute({ inGame: false }, CATALOG), null);
  assert.equal(compute({ ...live("ORDER", full), inGame: false }, CATALOG), null);
  assert.equal(compute({ inGame: true, players: full }, CATALOG), null);
  assert.equal(compute(live("BLUE", full), CATALOG), null);
  assert.equal(compute(live("ORDER", squad("ORDER", () => [])), CATALOG), null);
  assert.equal(compute(live("ORDER", squad("CHAOS", () => [])), CATALOG), null);
  assert.equal(compute(live("ORDER", []), CATALOG), null);
  assert.equal(compute({ inGame: true, team: "ORDER" }, CATALOG), null);
});

test("Team mit weniger als fünf Spielern: Summe unvollständig, Partnerzelle null", () => {
  const order = squad("ORDER", () => [item(1001)]).slice(0, 4);
  const model = calc(live("ORDER", [...order, ...squad("CHAOS", () => [item(1001)])]));
  assert.equal(model.left.knownValue, 1200);
  assert.equal(model.left.complete, false);
  assert.equal(model.right.complete, true);
  assert.equal(model.delta, null);
  assert.equal(model.rows.length, 5);
  assert.equal(model.rows[4].left, null);
  assert.equal(model.rows[4].right.key, "CHAOS:4");
});

test("Mehr als fünf Spieler eines Teams → fail-closed null", () => {
  const six = [...squad("ORDER", () => []), player("ORDER", 5, [])];
  assert.equal(compute(live("ORDER", [...six, ...squad("CHAOS", () => [])]), CATALOG), null);
  assert.equal(compute(live("CHAOS", [...six, ...squad("CHAOS", () => [])]), CATALOG), null);
});

test("Fremder Teamcode wird weder Gegner noch zählt er in Summen oder Kills", () => {
  const stray = player("NEUTRAL", 0, [item(3031, 4)], { kills: 99 });
  const noEnemy = [...squad("ORDER", () => []), stray];
  assert.equal(compute(live("ORDER", noEnemy), CATALOG), null);
  const model = calc(live("ORDER", [stray, ...squad("ORDER", () => [item(1001)], () => ({ kills: 1 })), ...squad("CHAOS", () => [item(1001)])]));
  assert.equal(model.right.team, "CHAOS");
  assert.equal(model.right.kills, 0);
  assert.equal(model.left.kills, 5);
  assert.equal(model.left.knownValue, 1500);
  assert.equal(model.delta, 0);
});

// ---- Render-Harness ---------------------------------------------------------

const EN_TEXT = {
  title: "Item difference", ally: "Your team", enemy: "Enemy team", value: "Item value",
  difference: "Item value difference", kills: "Kills", incomplete: "Incomplete",
  unknown: "Item value unknown", missing: "Incomplete data", empty: "Empty slot", trinket: "Trinket",
};
const DE_DICT = {
  "overlay.panel.itemdiff": "Item-Differenz", "overlay.itemdiff.ally": "Eigenes Team",
  "overlay.itemdiff.enemy": "Gegnerteam", "overlay.itemdiff.kills": "Kills",
  "overlay.itemdiff.incomplete": "Unvollständig", "overlay.itemdiff.unknown": "Inventarwert unbekannt",
  "overlay.itemdiff.missingData": "Daten unvollständig", "overlay.itemdiff.difference": "Inventarwert-Differenz",
  "overlay.itemdiff.emptySlot": "Leerer Slot", "overlay.itemdiff.value": "Inventarwert",
  "overlay.itemdiff.trinket": "Schmuckstück",
};

function harness({ i18n = true, dict = {}, champs, items = CATALOG } = {}) {
  const dom = new JSDOM('<!doctype html><body><div id="host"></div></body>', { runScripts: "outside-only", pretendToBeVisual: true });
  const w = dom.window;
  const forbidden = [];
  const spy = (obj, name) => { obj[name] = (...args) => { forbidden.push(name); throw new Error(`Unerwartet: ${name}(${args.length})`); }; };
  const run = code => runInContext(code, dom.getInternalVMContext());
  // dom.js und jsdoms Selektor-Engine (nwsapi, hängt beim ersten querySelector
  // Listener an) dürfen vorab laufen; ab hier gehört alles dem Modul.
  run(DOM_SRC);
  w.document.querySelector("div");
  for (const name of ["fetch", "setTimeout", "setInterval", "requestAnimationFrame", "addEventListener", "XMLHttpRequest", "EventSource", "WebSocket"]) spy(w, name);
  spy(w.document, "addEventListener");
  w.__dict = dict;
  // Lexikalisches `const I18N` wie im Produktivcode: KEIN window.I18N.
  if (i18n) run("const I18N = { t(key) { return window.__dict && key in window.__dict ? window.__dict[key] : key; } };");
  const iconCalls = [];
  const portraitCalls = [];
  w.LolData = {
    items,
    champs: champs ?? { 266: { slug: "Aatrox", name: "Aatrox" }, 103: { slug: "Ahri", name: "Ahri" } },
    itemIconUrl(id) { iconCalls.push(id); return id === 3340 ? null : `https://cdn.test/item/${id}.png`; },
    champIconUrl(id) { portraitCalls.push(id); return `https://cdn.test/champ/${id}.png`; },
  };
  run(MODULE);
  const host = w.document.getElementById("host");
  return {
    w, host, forbidden, iconCalls, portraitCalls, run,
    compute: (l, c = items) => w.ItemDiff.compute(l, c),
    render: m => w.ItemDiff.render(host, m),
    root: () => host.querySelector(".item-diff"),
    text: sel => host.querySelector(sel)?.textContent,
  };
}

const standard = (own = "ORDER") => live(own, [
  ...squad("ORDER", i => [item(1001, i + 1, 0), item(3340, 1, 6)], i => ({ champion: `Ally${i}`, kills: i })),
  ...squad("CHAOS", i => [item(1055, 1, i)], i => ({ champion: `Foe${i}`, kills: 1 })),
]);

// ---- DOM --------------------------------------------------------------------

test("Laden führt nichts aus: kein Listener, Timer, Fetch; window.I18N bleibt undefiniert", () => {
  const h = harness();
  assert.deepEqual(h.forbidden, []);
  assert.equal(h.w.I18N, undefined);
  assert.deepEqual(Object.keys(h.w.ItemDiff).sort(), ["compute", "render"]);
  assert.equal(h.host.childElementCount, 0);
  assert.deepEqual(h.iconCalls, []);
});

test("DOM-Reihenfolge Titel → Totals → Kills → fünf Paarzeilen, je 14 Slotrahmen", () => {
  const h = harness();
  h.render(h.compute(standard()));
  assert.equal(h.host.hidden, false);
  const root = h.root();
  assert.deepEqual([...root.children].map(c => c.className), [
    "item-diff__title", "item-diff__totals", "item-diff__kills",
    "item-diff__row", "item-diff__row", "item-diff__row", "item-diff__row", "item-diff__row",
  ]);
  assert.equal(h.text(".item-diff__title"), EN_TEXT.title);
  const totals = root.querySelector(".item-diff__totals");
  assert.equal(totals.querySelector(".item-diff__team--left .item-diff__sum").textContent, String(300 * 15));
  assert.equal(totals.querySelector(".item-diff__team--right .item-diff__sum").textContent, String(450 * 5));
  assert.equal(totals.querySelector(".item-diff__team--left .item-diff__team-label").textContent, EN_TEXT.ally);
  assert.equal(totals.querySelector(".item-diff__team--right .item-diff__team-label").textContent, EN_TEXT.enemy);
  assert.equal(totals.querySelector(".item-diff__incomplete"), null);
  const kills = [...root.querySelector(".item-diff__kills").children].map(c => c.textContent);
  assert.deepEqual(kills, ["10", EN_TEXT.kills, "5"]);
  const rows = root.querySelectorAll(".item-diff__row");
  for (const row of rows) {
    const slots = row.querySelectorAll(".item-diff__slot");
    assert.equal(slots.length, 14);
    assert.deepEqual([...row.querySelectorAll(".item-diff__player--left .item-diff__slot")].map(s => s.dataset.slot), ["0", "1", "2", "3", "4", "5", "6"]);
    // Rechte Hälfte nicht gespiegelt: gleiche 0→6-Reihenfolge.
    assert.deepEqual([...row.querySelectorAll(".item-diff__player--right .item-diff__slot")].map(s => s.dataset.slot), ["0", "1", "2", "3", "4", "5", "6"]);
    assert.equal(row.querySelectorAll(".item-diff__slot--trinket").length, 2);
  }
});

test("Itemicons nur über LolData.itemIconUrl, Counts nur ab 2, nie src=\"\"", () => {
  const h = harness();
  h.render(h.compute(standard()));
  // Ally i: Item 1001 ×(i+1) in Slot 0, Trinket 3340 (URL null) in Slot 6; Foe: 1055 in Slot i.
  assert.ok(h.iconCalls.includes(1001) && h.iconCalls.includes(1055) && h.iconCalls.includes(3340));
  assert.deepEqual([...new Set(h.iconCalls)].sort(), [1001, 1055, 3340]);
  const imgs = [...h.host.querySelectorAll("img")];
  assert.ok(imgs.length > 0);
  for (const img of imgs) assert.notEqual(img.getAttribute("src"), "");
  const first = h.root().querySelector(".item-diff__row");
  const icon = first.querySelector('.item-diff__player--left .item-diff__slot[data-slot="0"] img');
  assert.equal(icon.getAttribute("src"), "https://cdn.test/item/1001.png");
  assert.equal(icon.title, "Boots");
  assert.equal(icon.alt, "Boots");
  // Fehlende URL (Trinket 3340): Rahmen bleibt, aber ohne src-Attribut und versteckt.
  const trinket = first.querySelector('.item-diff__player--left .item-diff__slot[data-slot="6"]');
  assert.equal(trinket.querySelector("img").hasAttribute("src"), false);
  assert.equal(trinket.querySelector("img").hidden, true);
  // Count-Badge nur bei count>1.
  const badges = [...h.root().querySelectorAll(".item-diff__row")].map(r => r.querySelector(".item-diff__player--left .item-diff__count")?.textContent ?? null);
  assert.deepEqual(badges, [null, "2", "3", "4", "5"]);
  assert.equal(h.root().querySelectorAll(".item-diff__player--right .item-diff__count").length, 0);
});

test("Itemname fällt ohne Katalogeintrag auf String(id) zurück", () => {
  const h = harness({ items: { ...CATALOG, 1001: { gold: 300 } } });
  h.render(h.compute(live("ORDER", [player("ORDER", 0, [item(1001)]), player("CHAOS", 0, [])])));
  const img = h.root().querySelector(".item-diff__slot--filled img");
  assert.equal(img.title, "1001");
});

test("Portrait nur über exakten championKey↔slug-Treffer und champIconUrl(numerische ID)", () => {
  const h = harness();
  const order = squad("ORDER", () => [], i => ({ championKey: i === 0 ? "Aatrox" : i === 1 ? "aatrox" : i === 2 ? "Unbekannt" : null, champion: `Name ${i}` }));
  h.render(h.compute(live("ORDER", [...order, ...squad("CHAOS", () => [], i => (i === 0 ? { championKey: "Ahri" } : {}))])));
  assert.deepEqual(h.portraitCalls, [266, 103]);
  const rows = h.root().querySelectorAll(".item-diff__row");
  assert.equal(rows[0].querySelector(".item-diff__player--left .item-diff__portrait").getAttribute("src"), "https://cdn.test/champ/266.png");
  // Nicht gefunden: Portraitfläche leer, Name bleibt sichtbar.
  for (const i of [1, 2, 3]) {
    const portrait = rows[i].querySelector(".item-diff__player--left .item-diff__portrait");
    assert.equal(portrait.tagName, "SPAN");
    assert.equal(rows[i].querySelector(".item-diff__player--left .item-diff__name").textContent, `Name ${i}`);
  }
  assert.equal(rows[0].querySelector(".item-diff__player--right .item-diff__portrait").getAttribute("src"), "https://cdn.test/champ/103.png");
});

test("Fehlende LolData/Champs erzeugt keinen Fehler und keine Bilder", () => {
  const h = harness();
  h.w.LolData = { items: CATALOG };
  h.render(h.compute(live("ORDER", [player("ORDER", 0, [item(1001)], { championKey: "Ahri" }), player("CHAOS", 0, [])])));
  assert.equal(h.root().querySelectorAll("img").length > 0, true); // Slot-Img existiert versteckt ohne src
  for (const img of h.root().querySelectorAll("img")) assert.equal(img.hasAttribute("src"), false);
});

test("Unbekannt: Strich mit übersetztem Titel, unbekannte Rahmen; echte 0 bleibt sichtbare 0", () => {
  const h = harness();
  const order = squad("ORDER", i => (i === 0 ? null : []));
  h.render(h.compute(live("ORDER", [...order, ...squad("CHAOS", () => [])])));
  const rows = h.root().querySelectorAll(".item-diff__row");
  const unknown = rows[0].querySelector(".item-diff__player--left .item-diff__value");
  assert.equal(unknown.textContent, "—");
  assert.equal(unknown.title, EN_TEXT.unknown);
  assert.equal(unknown.getAttribute("aria-label"), EN_TEXT.unknown);
  assert.equal(rows[0].querySelectorAll(".item-diff__player--left .item-diff__slot--unknown").length, 7);
  const zero = rows[1].querySelector(".item-diff__player--left .item-diff__value");
  assert.equal(zero.textContent, "0");
  assert.equal(rows[1].querySelectorAll(".item-diff__player--left .item-diff__slot--unknown").length, 0);
  assert.equal(rows[1].querySelector(".item-diff__player--left .item-diff__slot").title, EN_TEXT.empty);
});

test("Unvollständige Teamsumme: Teilsumme plus sichtbarer Hinweis; Delta ohne Zahl und Pfeil", () => {
  const h = harness();
  const order = squad("ORDER", i => (i === 0 ? [item(777777)] : [item(1001)]));
  h.render(h.compute(live("ORDER", [...order, ...squad("CHAOS", () => [item(1001)])])));
  const left = h.root().querySelector(".item-diff__team--left");
  assert.equal(left.querySelector(".item-diff__sum").textContent, "1200");
  assert.equal(left.querySelector(".item-diff__incomplete").textContent, EN_TEXT.incomplete);
  assert.equal(h.root().querySelector(".item-diff__team--right .item-diff__incomplete"), null);
  const delta = h.root().querySelector(".item-diff__delta");
  assert.equal(delta.querySelector("svg"), null);
  assert.equal(delta.textContent, EN_TEXT.missing);
  assert.doesNotMatch(delta.textContent, /\d/);
  assert.match(delta.getAttribute("aria-label"), /Incomplete data/);
});

test("Weniger als fünf Spieler: leere Partnerzelle bleibt, kein Gegnerersatz", () => {
  const h = harness();
  const order = squad("ORDER", () => [item(1001)]).slice(0, 3);
  h.render(h.compute(live("ORDER", [...order, ...squad("CHAOS", () => [item(1001)])])));
  const rows = h.root().querySelectorAll(".item-diff__row");
  assert.equal(rows.length, 5);
  assert.equal(rows[3].querySelector(".item-diff__player--left").classList.contains("item-diff__player--empty"), true);
  assert.equal(rows[3].querySelectorAll(".item-diff__player--left .item-diff__slot").length, 0);
  assert.equal(rows[3].querySelectorAll(".item-diff__player--right .item-diff__slot").length, 7);
  assert.equal(h.root().querySelector(".item-diff__team--left .item-diff__incomplete").textContent, EN_TEXT.incomplete);
});

test("Pfeil: links bei Führung (180° um 8,8), rechts bei Rückstand ungedreht, bei Gleichstand keiner", () => {
  const h = harness();
  const build = (leftItem, rightItem) => live("ORDER", [...squad("ORDER", () => [item(leftItem)]), ...squad("CHAOS", () => [item(rightItem)])]);

  h.render(h.compute(build(3031, 1001)));
  let delta = h.root().querySelector(".item-diff__delta");
  let svg = delta.querySelector("svg");
  assert.equal(svg.getAttribute("viewBox"), "0 0 16 16");
  assert.equal(svg.getAttribute("width"), "16");
  assert.equal(svg.getAttribute("height"), "16");
  assert.equal(svg.getAttribute("aria-hidden"), "true");
  assert.equal(delta.querySelectorAll("svg").length, 1);
  let path = svg.querySelector("path");
  assert.equal(path.getAttribute("d"), "M6 12L11 8L6 4L6 12Z");
  assert.equal(path.getAttribute("fill"), "currentColor");
  assert.equal(path.getAttribute("transform"), "rotate(180 8 8)");
  assert.equal(svg.classList.contains("item-diff__arrow--left"), true);
  assert.equal(delta.classList.contains("item-diff__delta--lead"), true);
  assert.equal(delta.classList.contains("item-diff__delta--behind"), false);
  assert.equal(delta.querySelector(".item-diff__delta-text").textContent, `+${5 * (3400 - 300)}`);
  assert.match(delta.getAttribute("aria-label"), /^Item value difference: \+15500$/);

  h.render(h.compute(build(1001, 3031)));
  delta = h.root().querySelector(".item-diff__delta");
  svg = delta.querySelector("svg");
  path = svg.querySelector("path");
  assert.equal(path.hasAttribute("transform"), false);
  assert.equal(svg.classList.contains("item-diff__arrow--right"), true);
  assert.equal(delta.classList.contains("item-diff__delta--behind"), true);
  assert.equal(delta.classList.contains("item-diff__delta--lead"), false);
  // Unicode-Minus, nicht ASCII-Bindestrich.
  assert.equal(delta.querySelector(".item-diff__delta-text").textContent, "\u221215500");
  assert.match(delta.getAttribute("aria-label"), /\u221215500$/);

  h.render(h.compute(build(1001, 1001)));
  delta = h.root().querySelector(".item-diff__delta");
  assert.equal(delta.querySelector("svg"), null);
  assert.equal(delta.querySelector(".item-diff__delta-text").textContent, "0");
  assert.equal(delta.classList.contains("item-diff__delta--equal"), true);
  assert.equal(delta.classList.contains("item-diff__delta--lead") || delta.classList.contains("item-diff__delta--behind"), false);
});

test("CSS: Entwurfsmaße und Terminal-Token, keine Rohfarben, kein Radius, keine Interaktion", () => {
  const CSS = CSS_RAW.replace(/\/\*[\s\S]*?\*\//g, "");
  assert.match(CSS, /\.item-diff \{[^}]*width: 560px;/);
  assert.match(CSS, /padding: 12px;/);
  // Totals+Paarzeilen teilen eine Regel, Kills hat eine eigene → zwei Vorkommen.
  assert.equal((CSS.match(/grid-template-columns: 235px 64px 235px/g) || []).length, 2);
  assert.match(CSS, /\.item-diff__row \{[^}]*min-height: 58px;/);
  for (const token of ["--state-success", "--state-danger", "--state-warning", "--state-disabled", "--gold", "--accent", "--line-soft", "--font-mono", "--bg2"]) {
    assert.ok(CSS.includes(`var(${token})`), token);
  }
  assert.equal(/var\(--fg\)/.test(CSS), false);
  assert.equal(/#[0-9a-fA-F]{3,8}\b/.test(CSS), false, "Rohfarbe (hex)");
  assert.equal(/\brgba?\(|\bhsla?\(/.test(CSS), false, "Rohfarbe (rgb/hsl)");
  const radii = [...CSS.matchAll(/border-radius:\s*([^;]+);/g)].map(m => m[1].trim());
  assert.ok(radii.length > 0);
  assert.deepEqual([...new Set(radii)], ["0"]);
  assert.equal(/:hover|transition|animation|@keyframes|cursor:|\.ivrow/.test(CSS), false);
  // Jede Regel liegt im .item-diff-Namensraum.
  const selectors = CSS.split("{").slice(0, -1).map(chunk => chunk.split("}").pop().trim()).filter(Boolean);
  for (const group of selectors) for (const sel of group.split(",")) assert.match(sel.trim(), /^\.item-diff/, sel);
});

test("Gleiche Summen: Itemwechsel, Kills-only-Update und Spielertausch aktualisieren das DOM", () => {
  const h = harness();
  const base = (items0, items1, kills0) => live("ORDER", [
    player("ORDER", 0, items0, { champion: "Alpha", kills: kills0 }),
    player("ORDER", 1, items1, { champion: "Beta" }),
    player("CHAOS", 0, [item(1001)], { champion: "Foe" }),
  ]);
  const snapshot = () => h.host.innerHTML;
  const sums = () => [h.text(".item-diff__team--left .item-diff__sum"), h.text(".item-diff__team--right .item-diff__sum")];

  h.render(h.compute(base([item(1001)], [item(1055)], 0)));
  const first = snapshot();
  const firstSums = sums();

  // Gleiche Gesamtsumme (750), anderes Item in anderem Slot.
  h.render(h.compute(base([item(1001, 1, 3)], [item(1055)], 0)));
  assert.deepEqual(sums(), firstSums);
  assert.notEqual(snapshot(), first);
  assert.ok(h.root().querySelector('.item-diff__row .item-diff__slot[data-slot="3"] img'));

  // Nur Kills ändern sich.
  const beforeKills = snapshot();
  h.render(h.compute(base([item(1001, 1, 3)], [item(1055)], 4)));
  assert.deepEqual(sums(), firstSums);
  assert.notEqual(snapshot(), beforeKills);
  assert.equal(h.root().querySelector(".item-diff__kills-left").textContent, "4");

  // Spielertausch bei gleichen Totals: Namen wechseln die Zeile.
  const swapped = live("ORDER", [
    player("ORDER", 1, [item(1055)], { champion: "Beta" }),
    player("ORDER", 0, [item(1001, 1, 3)], { champion: "Alpha", kills: 4 }),
    player("CHAOS", 0, [item(1001)], { champion: "Foe" }),
  ]);
  const names = () => [...h.root().querySelectorAll(".item-diff__row .item-diff__player--left .item-diff__name")].map(n => n.textContent);
  assert.deepEqual(names().slice(0, 2), ["Alpha", "Beta"]);
  h.render(h.compute(swapped));
  assert.deepEqual(names().slice(0, 2), ["Beta", "Alpha"]);
  assert.deepEqual(sums(), firstSums);
});

test("Erneutes render nach I18N-Wechsel übersetzt Texte; fehlende Keys fallen auf EN zurück", () => {
  const h = harness({ dict: {} });
  const model = h.compute(live("ORDER", [...squad("ORDER", i => (i === 0 ? [item(777777)] : [])), ...squad("CHAOS", () => [])]));
  h.render(model);
  const texts = () => ({
    title: h.text(".item-diff__title"), ally: h.text(".item-diff__team--left .item-diff__team-label"),
    incomplete: h.text(".item-diff__incomplete"), kills: h.text(".item-diff__kills-label"),
    missing: h.text(".item-diff__delta-text"), unknown: h.root().querySelector(".item-diff__value--unknown").title,
  });
  // I18N liefert bei fehlendem Key den Key selbst → EN-Fallback.
  assert.deepEqual(texts(), { title: EN_TEXT.title, ally: EN_TEXT.ally, incomplete: EN_TEXT.incomplete, kills: EN_TEXT.kills, missing: EN_TEXT.missing, unknown: EN_TEXT.unknown });

  h.w.__dict = DE_DICT;
  h.render(model);
  assert.deepEqual(texts(), { title: "Item-Differenz", ally: "Eigenes Team", incomplete: "Unvollständig", kills: "Kills", missing: "Daten unvollständig", unknown: "Inventarwert unbekannt" });

  // Teilweise übersetzt: nur der vorhandene Key wird deutsch, der Rest EN.
  h.w.__dict = { "overlay.itemdiff.ally": "Eigenes Team" };
  h.render(model);
  assert.equal(h.text(".item-diff__team--left .item-diff__team-label"), "Eigenes Team");
  assert.equal(h.text(".item-diff__title"), EN_TEXT.title);
});

test("Ohne I18N-Global rendert das Modul Englisch, ohne window.I18N zu benötigen", () => {
  const h = harness({ i18n: false });
  assert.equal(h.w.I18N, undefined);
  h.render(h.compute(standard()));
  assert.equal(h.text(".item-diff__title"), EN_TEXT.title);
  assert.equal(h.text(".item-diff__kills-label"), EN_TEXT.kills);
  assert.equal(h.text(".item-diff__team--right .item-diff__team-label"), EN_TEXT.enemy);
});

test("Fehlendes window.I18N allein reicht nicht aus: lexikalisches I18N wird verwendet", () => {
  const h = harness({ dict: DE_DICT });
  assert.equal(h.w.I18N, undefined);
  h.render(h.compute(standard()));
  assert.equal(h.text(".item-diff__team--left .item-diff__team-label"), "Eigenes Team");
});

test("render(host, null) leert und versteckt; gültiges Modell zeigt wieder", () => {
  const h = harness();
  h.render(h.compute(standard()));
  assert.equal(h.host.hidden, false);
  assert.ok(h.host.childElementCount > 0);
  h.render(null);
  assert.equal(h.host.childElementCount, 0);
  assert.equal(h.host.hidden, true);
  h.render(h.compute({ inGame: false }));
  assert.equal(h.host.hidden, true);
  h.render(h.compute(standard()));
  assert.equal(h.host.hidden, false);
  assert.equal(h.host.querySelectorAll(".item-diff").length, 1);
});

test("Rendern ist idempotent: wiederholtes render erzeugt keine doppelten Panels", () => {
  const h = harness();
  const model = h.compute(standard());
  h.render(model);
  const once = h.host.innerHTML;
  h.render(model);
  h.render(model);
  assert.equal(h.host.innerHTML, once);
});

test("Namen und Itemnamen bleiben Text; kein neuer Listener, Timer oder Fetch beim Rendern", () => {
  const evil = '<img src=x onerror="window.__pwned=1">';
  const h = harness({ items: { ...CATALOG, 1001: { gold: 300, name: evil } } });
  const order = squad("ORDER", i => [item(1001, 2)], i => ({ champion: i === 0 ? evil : `A${i}`, key: i === 0 ? evil : `k${i}` }));
  h.render(h.compute(live("ORDER", [...order, ...squad("CHAOS", () => [])])));
  assert.equal(h.text(".item-diff__row .item-diff__name"), evil);
  assert.equal(h.root().querySelector(".item-diff__row .item-diff__name").title, evil);
  assert.equal(h.root().querySelector(".item-diff__slot--filled img").title, evil);
  assert.equal(h.host.querySelectorAll("[onerror]").length, 0);
  assert.equal(h.host.querySelectorAll("img").length, h.host.querySelectorAll("img.item-diff__icon, img.item-diff__portrait").length);
  assert.equal(h.w.__pwned, undefined);
  assert.deepEqual(h.forbidden, []);
});

test("Renderer schreibt nur Kinder und hidden am Host, keine Styles oder Attribute", () => {
  const h = harness();
  h.host.setAttribute("data-hold", "1");
  h.host.style.left = "12px";
  h.render(h.compute(standard()));
  assert.equal(h.host.getAttribute("data-hold"), "1");
  assert.equal(h.host.style.left, "12px");
  assert.deepEqual([...h.host.attributes].map(a => a.name).sort(), ["data-hold", "id", "style"]);
  h.render(null);
  assert.deepEqual([...h.host.attributes].map(a => a.name).sort(), ["data-hold", "hidden", "id", "style"]);
});
