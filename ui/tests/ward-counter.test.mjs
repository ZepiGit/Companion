// Tests für ui/ward-counter.js (Kontrollaugen-Verbrauchszähler, T2.3).
// Das Modul ist ein klassisches IIFE-Skript. Es läuft hier zusammen mit
// ui/dom.js (el/imgEl) in einem JSDOM-Fenster; LolData/I18N sind Testdoubles.
// Alle Zustände werden tief eingefroren, damit jede Mutation von Eingaben
// sofort als TypeError (strict mode) auffällt.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import test from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";

const __dirname = dirname(fileURLToPath(import.meta.url));
const DOM_SRC = readFileSync(join(__dirname, "..", "dom.js"), "utf8");
const WARD_SRC = readFileSync(join(__dirname, "..", "ward-counter.js"), "utf8");

const SUPPORT_IDS = [3865, 3866, 3867, 3869, 3870, 3871, 3876, 3877];

// ---- Harness ---------------------------------------------------------------

function load({ withDom = true } = {}) {
  const dom = new JSDOM("<!doctype html><body><div id=host></div></body>", {
    runScripts: "outside-only",
    url: "https://tauri.localhost/",
  });
  const { window } = dom;
  if (withDom) window.eval(DOM_SRC);
  window.eval(WARD_SRC);
  return { window, WardCounter: window.WardCounter, host: window.document.getElementById("host") };
}

function deepFreeze(value) {
  if (value && typeof value === "object" && !Object.isFrozen(value)) {
    Object.freeze(value);
    for (const key of Object.keys(value)) deepFreeze(value[key]);
  }
  return value;
}

// Reihenfolge-stabile Klartext-Sicht (Nullprototyp-Dictionary, __proto__-sicher).
function plain(state) {
  return {
    sessionKey: state.sessionKey,
    team: state.team,
    order: [...state.order],
    players: Object.keys(state.players)
      .sort()
      .map((key) => [key, { ...state.players[key] }]),
  };
}

const item = (id, count = 1, slot = 0) => ({ id, count, slot });
const ward = (count, slot = 0) => item(2055, count, slot);

function row(key, items, extra = {}) {
  return { key, team: "ORDER", champion: `Champ ${key}`, championKey: `Slug${key}`, items, ...extra };
}

function live(players, extra = {}) {
  return { inGame: true, sessionKey: "S1", team: "ORDER", players, ...extra };
}

// Führt eine Folge von Live-Snapshots aus; jeder Zustand wird eingefroren.
function run(WardCounter, snapshots, start) {
  let state = start;
  for (const snapshot of snapshots) {
    state = deepFreeze(WardCounter.update(state, deepFreeze(snapshot)));
  }
  return state;
}

// ---- Exporte / Reinheit ------------------------------------------------------

test("exportiert exakt update und render, eingefroren", () => {
  const { WardCounter } = load();
  assert.deepEqual(Object.keys(WardCounter).sort(), ["render", "update"]);
  assert.equal(Object.isFrozen(WardCounter), true);
  assert.equal(typeof WardCounter.update, "function");
  assert.equal(typeof WardCounter.render, "function");
});

test("Laden, update und render brauchen keine Uhr, Timer, Netz, Storage oder Listener", () => {
  const { window, WardCounter, host } = load();
  const trap = (name) => () => {
    throw new Error(`verbotener Zugriff: ${name}`);
  };
  window.Date.now = trap("Date.now");
  for (const name of ["setTimeout", "setInterval", "requestAnimationFrame", "fetch", "addEventListener"]) {
    window[name] = trap(name);
  }
  window.document.addEventListener = trap("document.addEventListener");
  const state = WardCounter.update(undefined, live([row("a", [ward(2)]), row("b", [ward(1)])]));
  const next = WardCounter.update(state, live([row("a", [ward(1)]), row("b", [ward(1)])]));
  WardCounter.render(host, next);
  assert.equal(next.players.a.used, 1);
});

// ---- Startzustand / ungültige Snapshots --------------------------------------

test("update(undefined, live) erzeugt Nullprototyp-Startzustand und baselinet", () => {
  const { WardCounter } = load();
  const empty = WardCounter.update(undefined, null);
  assert.deepEqual(plain(empty), { sessionKey: null, team: null, order: [], players: [] });
  assert.equal(Object.getPrototypeOf(empty.players), null);

  const state = WardCounter.update(undefined, live([row("a", [ward(2)])]));
  assert.equal(Object.getPrototypeOf(state.players), null);
  assert.deepEqual(plain(state).players[0][1], {
    key: "a",
    champion: "Champ a",
    championKey: "Sluga",
    previousCount: 2,
    used: 0,
    trackable: true,
    inventoryKnown: true,
  });
});

test("ungültige Snapshots und inGame:false geben den bestehenden State identisch zurück", () => {
  const { WardCounter } = load();
  const state = run(WardCounter, [live([row("a", [ward(3)])])]);
  const bad = [
    undefined,
    null,
    {},
    { inGame: false },
    { inGame: false, sessionKey: "S2", team: "CHAOS", players: [] },
    live([], { inGame: "true" }),
    live([], { sessionKey: "" }),
    live([], { sessionKey: 7 }),
    live([], { team: "NEUTRAL" }),
    live([], { team: null }),
    live([], { players: null }),
    live([], { players: {} }),
  ];
  for (const snapshot of bad) {
    assert.equal(WardCounter.update(state, snapshot), state, JSON.stringify(snapshot));
  }
  // inGame:false ist KEIN Reset: derselbe Spieler setzt danach am Bestand fort.
  const resumed = run(WardCounter, [{ inGame: false }, live([row("a", [ward(1)])])], state);
  assert.equal(resumed.players.a.used, 2);
});

// ---- Verbrauchszählung ---------------------------------------------------------

test("Erstbestand 2 ist Baseline, keine historischen Nutzungen", () => {
  const { WardCounter } = load();
  const state = run(WardCounter, [live([row("a", [ward(2)])])]);
  assert.equal(state.players.a.previousCount, 2);
  assert.equal(state.players.a.used, 0);
});

test("Nettorückgänge 2→1, 1→2, 2→0 zählen max(0, previous-current)", () => {
  const { WardCounter } = load();
  const feed = (count) => live([row("a", count === null ? [] : [ward(count)])]);
  let state = run(WardCounter, [feed(2)]);
  state = run(WardCounter, [feed(1)], state);
  assert.equal(state.players.a.used, 1);
  state = run(WardCounter, [feed(2)], state);
  assert.equal(state.players.a.used, 1, "Kauf erhöht nichts");
  state = run(WardCounter, [feed(null)], state); // [] = echter Bestand 0
  assert.equal(state.players.a.used, 3);
  assert.equal(state.players.a.previousCount, 0);
});

test("derselbe Tick wiederholt zählt nicht doppelt", () => {
  const { WardCounter } = load();
  const first = live([row("a", [ward(2)])]);
  const drop = live([row("a", [ward(1)])]);
  const once = run(WardCounter, [first, drop]);
  const many = run(WardCounter, [first, drop, drop, drop]);
  assert.deepEqual(plain(many), plain(once));
  assert.equal(many.players.a.used, 1);
});

test("mehrere 2055-Stacks werden summiert; andere Items und Slotanzahl zählen nicht", () => {
  const { WardCounter } = load();
  const stacks = (a, b) => live([row("a", [ward(a, 0), item(1055, 9, 1), ward(b, 4), item(3340, 1, 6)])]);
  let state = run(WardCounter, [stacks(1, 1)]);
  assert.equal(state.players.a.previousCount, 2);
  state = run(WardCounter, [stacks(1, 0)], state);
  assert.equal(state.players.a.used, 1);
  // Stack verschiebt sich in anderen Slot, Summe gleich → kein Verbrauch.
  state = run(WardCounter, [live([row("a", [item(1055, 9, 1), ward(1, 2)])])], state);
  assert.equal(state.players.a.used, 1);
  // Ein 2055-Eintrag mit count 0 beeinflusst die Summe nicht.
  state = run(WardCounter, [live([row("a", [ward(0, 0)])])], state);
  assert.equal(state.players.a.used, 2);
  assert.equal(state.players.a.previousCount, 0);
});

// ---- Unbekannte Inventare ------------------------------------------------------

test("items:null erzeugt weder Verbrauch noch überschreibt es Vorbestand", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(3)])])]);
  state = run(WardCounter, [live([row("a", null)])], state);
  assert.equal(state.players.a.inventoryKnown, false);
  assert.equal(state.players.a.previousCount, 3);
  assert.equal(state.players.a.used, 0);
  // Nettoabfall über die Lücke zählt allein gegen den letzten bekannten Bestand.
  state = run(WardCounter, [live([row("a", [ward(1)])])], state);
  assert.equal(state.players.a.inventoryKnown, true);
  assert.equal(state.players.a.used, 2);
});

test("items:null bei Erstbeobachtung: previousCount null, erster bekannter Bestand ist Baseline", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", null)])]);
  assert.equal(state.players.a.previousCount, null);
  assert.equal(state.players.a.used, 0);
  assert.equal(state.players.a.inventoryKnown, false);
  assert.equal(state.players.a.trackable, true);
  state = run(WardCounter, [live([row("a", [ward(4)])])], state);
  assert.equal(state.players.a.used, 0);
  assert.equal(state.players.a.previousCount, 4);
});

test("Nullinventar kann weder ausschließen noch reaktivieren", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(1)]), row("b", [item(3865)])])]);
  assert.equal(state.players.b.trackable, false);
  state = run(WardCounter, [live([row("a", null), row("b", null)])], state);
  assert.equal(state.players.a.trackable, true);
  assert.equal(state.players.b.trackable, false);
  assert.equal(state.players.b.inventoryKnown, false);
});

test("verletzter Inventarvertrag wird komplett wie null behandelt", () => {
  const { WardCounter } = load();
  const base = live([row("a", [ward(3)])]);
  const violations = [
    [ward(0), item(1055, 1, 0)], // doppelter Slot
    [ward(0, 7)], // Slot außerhalb 0..6
    [ward(0, -1)],
    [item(2055, -1, 0)],
    [item(2055, 1.5, 0)],
    [item(2055, "2", 0)],
    [item(0, 1, 0), ward(0, 1)], // ID 0 / ungültige ID
    [item(-5, 1, 0)],
    [null],
    [{ id: 2055, count: 1 }], // slot fehlt
    { 0: ward(0) }, // kein Array
    "2055",
  ];
  for (const items of violations) {
    const state = run(WardCounter, [base, live([row("a", items)])]);
    assert.equal(state.players.a.inventoryKnown, false, JSON.stringify(items));
    assert.equal(state.players.a.used, 0, JSON.stringify(items));
    assert.equal(state.players.a.previousCount, 3, JSON.stringify(items));
  }
  // Auch ein Support-Item im verworfenen Inventar schließt nicht aus.
  const state = run(WardCounter, [base, live([row("a", [item(3865, 1, 0), item(1, 1, 0)])])]);
  assert.equal(state.players.a.trackable, true);
});

// ---- Supportausschluss ---------------------------------------------------------

test("genau die acht Support-IDs schließen aus, 3868 und Nachbarn nicht", () => {
  const { WardCounter } = load();
  for (const id of SUPPORT_IDS) {
    const state = run(WardCounter, [live([row("a", [item(id)])])]);
    assert.equal(state.players.a.trackable, false, String(id));
  }
  for (const id of [3868, 3864, 3872, 3875, 3878, 2055, 3340]) {
    const state = run(WardCounter, [live([row("a", [item(id)])])]);
    assert.equal(state.players.a.trackable, true, String(id));
  }
});

test("Supportausschluss ist sticky, unabhängig vom count und zählt Deltas weiter", () => {
  const { WardCounter } = load();
  // count 0 genügt (reine Membership), auch bei Erstbeobachtung.
  let state = run(WardCounter, [live([row("a", [item(3870, 0, 0), ward(3, 1)])])]);
  assert.equal(state.players.a.trackable, false);
  state = run(WardCounter, [live([row("a", [ward(1, 1)])])], state); // Item verkauft
  assert.equal(state.players.a.trackable, false);
  assert.equal(state.players.a.used, 2, "Delta läuft intern weiter");
  state = run(WardCounter, [live([row("a", [])])], state);
  assert.equal(state.players.a.trackable, false);
});

test("Support später im Spiel: Zähler bleibt, trackable fällt ab da", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(2)])]), live([row("a", [ward(1)])])]);
  assert.equal(state.players.a.trackable, true);
  state = run(WardCounter, [live([row("a", [ward(1), item(3877, 1, 1)])])], state);
  assert.equal(state.players.a.trackable, false);
  assert.equal(state.players.a.used, 1);
});

// ---- Session / Team ------------------------------------------------------------

test("neuer sessionKey löscht Zähler, Ausschlüsse, Reihenfolge; derselbe Key erbt nichts", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [
    live([row("a", [ward(3), item(3865, 1, 1)]), row("b", [ward(2)])]),
    live([row("a", [ward(1), item(3865, 1, 1)]), row("b", [ward(1)])]),
  ]);
  assert.equal(state.players.a.used, 2);
  assert.equal(state.players.a.trackable, false);
  assert.equal(state.players.b.used, 1);

  state = run(WardCounter, [live([row("a", [ward(5)])], { sessionKey: "S2" })], state);
  assert.equal(state.sessionKey, "S2");
  assert.deepEqual([...state.order], ["a"]);
  assert.deepEqual(Object.keys(state.players), ["a"], "b aus Vorpartie ist weg");
  assert.equal(state.players.a.used, 0);
  assert.equal(state.players.a.trackable, true);
  assert.equal(state.players.a.previousCount, 5, "nur Baseline, kein Delta gegen Vorpartie");
});

test("Teamwechsel in derselben Session wird ignoriert (State identisch), mit neuer Session erlaubt", () => {
  const { WardCounter } = load();
  const state = run(WardCounter, [live([row("a", [ward(2)])])]);
  const swapped = live([row("x", [ward(9)], { team: "CHAOS" })], { team: "CHAOS" });
  assert.equal(WardCounter.update(state, deepFreeze(swapped)), state);

  const fresh = run(WardCounter, [{ ...swapped, sessionKey: "S2" }], state);
  assert.equal(fresh.team, "CHAOS");
  assert.deepEqual([...fresh.order], ["x"]);
  assert.equal(fresh.players.a, undefined);
});

// ---- Roster ---------------------------------------------------------------------

test("CHAOS als eigenes Team; Gegner und unbekannte Teamcodes werden ignoriert", () => {
  const { WardCounter } = load();
  const mixed = (own, enemy, weird) =>
    live(
      [
        row("c1", [ward(own)], { team: "CHAOS" }),
        row("o1", [ward(enemy)], { team: "ORDER" }),
        row("n1", [ward(enemy)], { team: "NEUTRAL" }),
        row("n2", [ward(enemy)], { team: undefined }),
        row("c2", [ward(own)], { team: "CHAOS" }),
        weird,
      ],
      { team: "CHAOS" },
    );
  const state = run(WardCounter, [mixed(2, 5, null), mixed(1, 0, 17)]);
  assert.deepEqual([...state.order], ["c1", "c2"]);
  assert.deepEqual(Object.keys(state.players).sort(), ["c1", "c2"]);
  assert.equal(state.players.c1.used, 1);
  assert.equal(state.players.c2.used, 1);
});

test("Reihenfolge des Eingangs bestimmt order; Zähler hängen an Keys, nicht an Positionen", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(2)]), row("b", [ward(2)]), row("c", [ward(2)])])]);
  assert.deepEqual([...state.order], ["a", "b", "c"]);
  state = run(WardCounter, [live([row("c", [ward(2)]), row("a", [ward(1)]), row("b", [ward(2)])])], state);
  assert.deepEqual([...state.order], ["c", "a", "b"]);
  assert.equal(state.players.a.used, 1);
  assert.equal(state.players.b.used, 0);
  assert.equal(state.players.c.used, 0);
});

test("gleiche Championnamen mit verschiedenen Keys bleiben unabhängig", () => {
  const { WardCounter } = load();
  const same = (a, b) =>
    live([
      row("Blue#EUW", [ward(a)], { champion: "Ahri", championKey: "Ahri" }),
      row("Red#EUW", [ward(b)], { champion: "Ahri", championKey: "Ahri" }),
    ]);
  const state = run(WardCounter, [same(3, 3), same(1, 3)]);
  assert.equal(state.players["Blue#EUW"].used, 2);
  assert.equal(state.players["Red#EUW"].used, 0);
});

test("fehlender Spieler bleibt intern erhalten, ist nicht sichtbar; Rückkehr setzt am letzten Bestand fort", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(3)]), row("b", [ward(1)])])]);
  state = run(WardCounter, [live([row("b", [ward(1)])])], state);
  assert.deepEqual([...state.order], ["b"]);
  assert.equal(state.players.a.previousCount, 3);
  state = run(WardCounter, [live([row("b", [ward(1)]), row("a", [ward(1)])])], state);
  assert.deepEqual([...state.order], ["b", "a"]);
  assert.equal(state.players.a.used, 2);
});

test("gültiges leeres Roster leert order, behält Spieler, erzeugt keine Verkäufe", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(3)])])]);
  state = run(WardCounter, [live([])], state);
  assert.deepEqual([...state.order], []);
  assert.equal(state.players.a.used, 0);
  assert.equal(state.players.a.previousCount, 3);
  state = run(WardCounter, [live([row("a", [ward(3)])])], state);
  assert.equal(state.players.a.used, 0);
  assert.deepEqual([...state.order], ["a"]);
});

test("doppelter oder fehlender eigener Key verwirft den ganzen Tick atomar", () => {
  const { WardCounter } = load();
  const start = run(WardCounter, [live([row("a", [ward(3)]), row("b", [ward(3)])])]);
  const broken = [
    [row("a", [ward(0)]), row("b", [ward(0)]), row("a", [ward(0)])],
    [row("a", [ward(0)]), row("b", [ward(0)]), { ...row("c", [ward(0)]), key: undefined }],
    [row("a", [ward(0)]), { ...row("c", [ward(0)]), key: "" }],
    [row("a", [ward(0)]), { ...row("c", [ward(0)]), key: 42 }],
    [row("b", [ward(0)]), row("a", [ward(0)]), { ...row("c", [ward(0)]), key: null }],
  ];
  for (const players of broken) {
    const next = WardCounter.update(start, deepFreeze(live(players)));
    assert.deepEqual(plain(next), plain(start));
  }
  // Doppelte oder fehlende Keys im GEGNERTEAM stören nicht.
  const enemyNoise = live([
    row("a", [ward(2)]),
    row("e", [ward(0)], { team: "CHAOS" }),
    row("e", [ward(0)], { team: "CHAOS" }),
    { ...row("z", []), team: "CHAOS", key: undefined },
  ]);
  const ok = run(WardCounter, [enemyNoise], start);
  assert.equal(ok.players.a.used, 1);
});

test("kaputtes Roster beim Spielwechsel gibt leeren Sessionstate zurück, keine Vorpartiedaten", () => {
  const { WardCounter } = load();
  const start = run(WardCounter, [live([row("a", [ward(3)])]), live([row("a", [ward(1)])])]);
  const next = WardCounter.update(
    start,
    deepFreeze(live([row("a", [ward(9)]), row("a", [ward(9)])], { sessionKey: "S2", team: "CHAOS" })),
  );
  assert.equal(next.sessionKey, "S2");
  assert.equal(next.team, "CHAOS");
  assert.deepEqual([...next.order], []);
  assert.deepEqual(Object.keys(next.players), []);
  // Erst das nächste gültige Roster baselinet.
  const after = run(WardCounter, [live([row("a", [ward(5)], { team: "CHAOS" })], { sessionKey: "S2", team: "CHAOS" })], next);
  assert.equal(after.players.a.used, 0);
  assert.equal(after.players.a.previousCount, 5);
});

test("Key __proto__ ist ein normaler Spielerkey", () => {
  const { WardCounter } = load();
  const feed = (count) => live([row("__proto__", [ward(count)]), row("constructor", [ward(count)]), row("a", [ward(count)])]);
  const state = run(WardCounter, [feed(2), feed(1)]);
  assert.deepEqual([...state.order], ["__proto__", "constructor", "a"]);
  assert.equal(Object.getPrototypeOf(state.players), null);
  assert.equal(state.players["__proto__"].used, 1);
  assert.equal(state.players["__proto__"].key, "__proto__");
  assert.equal(state.players.constructor.used, 1);
  assert.deepEqual(Object.keys(state.players).sort(), ["__proto__", "a", "constructor"]);
});

test("Metadaten folgen dem aktuellen Roster, Zähler bleiben stabil", () => {
  const { WardCounter } = load();
  let state = run(WardCounter, [live([row("a", [ward(2)], { champion: "Ahri", championKey: "Ahri" })])]);
  state = run(WardCounter, [live([row("a", [ward(1)], { champion: "Ari", championKey: undefined })])], state);
  assert.equal(state.players.a.champion, "Ari");
  assert.equal(state.players.a.championKey, null);
  assert.equal(state.players.a.used, 1);
  assert.equal(state.players.a.key, "a");
});

test("Eingaben bleiben unmutiert und zweiter update desselben Inputs ist wertgleich", () => {
  const { WardCounter } = load();
  const input = deepFreeze(live([row("a", [ward(2)]), row("b", [item(3865)])]));
  const first = deepFreeze(WardCounter.update(undefined, input));
  const second = WardCounter.update(first, input);
  assert.deepEqual(plain(second), plain(first));
  assert.notEqual(second, first, "neues Objekt statt Mutation");
  assert.notEqual(second.players.a, first.players.a);
  assert.notEqual(second.order, first.order);
});

// ---- Renderer -------------------------------------------------------------------

function stubs(window, { champs, itemUrl = "https://cdn.test/item/2055.png", i18n } = {}) {
  const calls = { champIcon: [], item: [] };
  window.eval(`globalThis.LolData = {};`);
  window.LolData.champs = champs === undefined ? { 103: { slug: "Ahri", name: "Ahri" }, 266: { slug: "Aatrox", name: "Aatrox" } } : champs;
  window.LolData.champIconUrl = (id) => {
    calls.champIcon.push(id);
    return `https://cdn.test/champ/${id}.png`;
  };
  window.LolData.itemIconUrl = (id) => {
    calls.item.push(id);
    return itemUrl;
  };
  if (i18n) {
    window.eval(`globalThis.I18N = { t(key) { return globalThis.__dict[key] ?? key; } };`);
    window.__dict = i18n;
  }
  return calls;
}

const DE = {
  "overlay.panel.wards": "Kontrollaugen verbraucht",
  "overlay.wards.hint": "Seit Beobachtungsbeginn",
  "overlay.wards.limitations": "Zählt Inventarrückgänge, keine nachgewiesenen Platzierungen.",
  "overlay.wards.untrackable": "Mit Supportitem nicht verfolgbar",
  "overlay.wards.unknown": "Inventar nicht verfügbar",
  "overlay.wards.used": "Kontrollaugen verbraucht",
};

function rendered(WardCounter, host, snapshots) {
  const state = run(WardCounter, snapshots);
  WardCounter.render(host, state);
  return state;
}

const cellOf = (host, key) => host.querySelector(`[data-player-key="${key}"] .ward-counter__cell`);

test("render: null-State oder leere order leert und versteckt den Host", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  host.textContent = "alt";
  WardCounter.render(host, null);
  assert.equal(host.childNodes.length, 0);
  assert.equal(host.hidden, true);

  const state = rendered(WardCounter, host, [live([row("a", [ward(2)])])]);
  assert.equal(host.hidden, false);
  assert.equal(host.querySelectorAll(".ward-counter__row").length, 1);

  const emptied = run(WardCounter, [live([])], state);
  WardCounter.render(host, emptied);
  assert.equal(host.childNodes.length, 0);
  assert.equal(host.hidden, true);
  WardCounter.render(host, undefined);
  assert.equal(host.hidden, true);
  assert.doesNotThrow(() => WardCounter.render(null, state));
});

test("render: Titel, Hinweis, Limitations-Title, eine Zeile pro order-Key in Reihenfolge", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  const players = [row("c", [ward(1)]), row("a", [ward(1)]), row("b", [ward(1)]), row("e", [ward(1)], { team: "CHAOS" })];
  rendered(WardCounter, host, [live(players)]);

  const root = host.querySelector(".ward-counter");
  assert.ok(root);
  assert.equal(host.querySelector(".ward-counter__title").textContent, "Control wards used");
  const hint = host.querySelector(".ward-counter__hint");
  assert.equal(hint.textContent, "Since observation began");
  assert.match(hint.title, /inventory decreases, not proven placements/);
  assert.match(hint.title, /Sales may count/);
  assert.match(hint.title, /purchases and use between updates can cancel out/);
  assert.equal(host.textContent.toLowerCase().includes("placed"), false);

  const rows = [...host.querySelectorAll(".ward-counter__list > .ward-counter__row")];
  assert.deepEqual(rows.map((r) => r.getAttribute("data-player-key")), ["c", "a", "b"]);
  for (const r of rows) {
    assert.equal(r.querySelectorAll(".ward-counter__portrait").length, 1);
    assert.equal(r.querySelectorAll(".ward-counter__cell").length, 1);
    assert.equal(r.children.length, 2);
  }
});

test("render: used 0 ist ein leeres Feld ohne Icon und ohne sichtbare 0", () => {
  const { window, WardCounter, host } = load();
  const calls = stubs(window);
  rendered(WardCounter, host, [live([row("a", [ward(2)], { champion: "Ahri", championKey: "Ahri" })])]);
  const cell = cellOf(host, "a");
  assert.equal(cell.childNodes.length, 0);
  assert.equal(cell.textContent, "");
  assert.equal(cell.querySelector("img"), null);
  assert.equal(cell.classList.contains("is-untrackable"), false);
  assert.equal(cell.classList.contains("is-unknown"), false);
  const label = cell.getAttribute("aria-label");
  assert.match(label, /Ahri/);
  assert.match(label, /Control wards used/);
  assert.match(label, /0/);
  assert.deepEqual(calls.item, [], "kein Icon-Lookup bei 0");
});

test("render: used>0 zeigt Control-Ward-Icon (2055) und Badge, aber nie den Bestand", () => {
  const { window, WardCounter, host } = load();
  const calls = stubs(window, { itemUrl: "https://cdn.test/item/2055.png" });
  // Bestand 7 → 4: used 3. Die 7 und die 4 dürfen nirgends sichtbar sein.
  rendered(WardCounter, host, [
    live([row("a", [ward(7)], { champion: "Ahri", championKey: "Ahri" })]),
    live([row("a", [ward(4)], { champion: "Ahri", championKey: "Ahri" })]),
  ]);
  const cell = cellOf(host, "a");
  const icon = cell.querySelector("img.ward-counter__icon");
  assert.ok(icon);
  assert.equal(icon.getAttribute("src"), "https://cdn.test/item/2055.png");
  assert.equal(icon.getAttribute("aria-hidden"), "true");
  assert.equal(icon.getAttribute("alt"), "");
  assert.deepEqual(calls.item, [2055]);
  const badge = cell.querySelector(".ward-counter__count");
  assert.equal(badge.textContent, "3");
  assert.equal(cell.textContent, "3");
  assert.equal(host.textContent.includes("7"), false);
  assert.equal(host.textContent.includes("4"), false);
  const label = cell.getAttribute("aria-label");
  assert.match(label, /Ahri/);
  assert.match(label, /Control wards used/);
  assert.match(label, /3/);
  assert.equal(cell.getAttribute("title"), label);
});

test("render: fehlende Item-URL lässt Badge erhalten, erzeugt aber kein src", () => {
  const { window, WardCounter, host } = load();
  stubs(window, { itemUrl: null });
  rendered(WardCounter, host, [live([row("a", [ward(2)])]), live([row("a", [ward(1)])])]);
  const cell = cellOf(host, "a");
  assert.equal(cell.querySelector(".ward-counter__count").textContent, "1");
  assert.equal(cell.querySelector("img[src]"), null);
  assert.equal(host.querySelector("[src='']"), null);
});

test("render: Supportspieler zeigt — mit Untrackable-Label, auch wenn used>0 gezählt wurde", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  rendered(WardCounter, host, [
    live([row("a", [ward(3), item(3865, 1, 1)], { champion: "Bard" })]),
    live([row("a", [ward(1), item(3865, 1, 1)], { champion: "Bard" })]),
  ]);
  const cell = cellOf(host, "a");
  assert.equal(cell.classList.contains("is-untrackable"), true);
  assert.equal(cell.textContent, "—");
  assert.equal(cell.querySelector("img"), null);
  assert.equal(cell.querySelector(".ward-counter__count"), null);
  assert.match(cell.getAttribute("aria-label"), /Not trackable with a support item/);
  assert.match(cell.title, /Bard/);
  assert.equal(host.textContent.includes("2"), false, "interne Zählung bleibt unsichtbar");
});

test("render: unbekanntes Inventar zeigt — mit eigenem Label; historische Zahl wird nicht ausgegeben", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  rendered(WardCounter, host, [
    live([row("a", [ward(3)])]),
    live([row("a", [ward(1)])]),
    live([row("a", null)]),
  ]);
  const cell = cellOf(host, "a");
  assert.equal(cell.classList.contains("is-unknown"), true);
  assert.equal(cell.classList.contains("is-untrackable"), false);
  assert.equal(cell.textContent, "—");
  assert.match(cell.getAttribute("aria-label"), /Inventory unavailable/);
  assert.equal(cell.querySelector("img"), null);
  assert.equal(/\d/.test(cell.getAttribute("aria-label").replace(/Champ a/, "")), false);
});

test("render: untrackable hat Vorrang vor unknown", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  rendered(WardCounter, host, [live([row("a", [item(3869)])]), live([row("a", null)])]);
  const cell = cellOf(host, "a");
  assert.equal(cell.classList.contains("is-untrackable"), true);
  assert.equal(cell.classList.contains("is-unknown"), false);
  assert.match(cell.getAttribute("aria-label"), /Not trackable/);
});

test("render: Portrait über exakten Slug-Treffer im Katalog, nie über den Championnamen", () => {
  const { window, WardCounter, host } = load();
  const calls = stubs(window);
  rendered(WardCounter, host, [
    live([
      row("a", [ward(1)], { champion: "Aatrox", championKey: "Aatrox" }),
      row("b", [ward(1)], { champion: "Aatrox", championKey: "aatrox" }), // Slug nicht exakt
      row("c", [ward(1)], { champion: "Ahri", championKey: null }),
      row("d", [ward(1)], { champion: "Ahri", championKey: "Unbekannt" }),
    ]),
  ]);
  const portrait = (key) => host.querySelector(`[data-player-key="${key}"] .ward-counter__portrait`);
  const img = portrait("a");
  assert.equal(img.tagName, "IMG");
  assert.equal(img.getAttribute("src"), "https://cdn.test/champ/266.png");
  assert.equal(img.getAttribute("aria-hidden"), "true");
  assert.deepEqual(calls.champIcon, [266], "genau ein Lookup, für den exakten Treffer");
  for (const key of ["b", "c", "d"]) {
    const node = portrait(key);
    assert.equal(node.hasAttribute("src"), false, key);
    assert.equal(node.querySelector("img"), null, key);
  }
  assert.equal(host.querySelector("[src='']"), null);
});

test("render: fehlender LolData-Katalog, Resolver oder URL lässt Portrait leer, Name bleibt am Feld", () => {
  const { window, WardCounter, host } = load();
  const state = run(WardCounter, [live([row("a", [ward(2)], { champion: "Ahri", championKey: "Ahri" })])]);

  for (const setup of [
    () => stubs(window, { champs: null }),
    () => {
      stubs(window);
      window.LolData.champIconUrl = () => null;
    },
    () => {
      stubs(window);
      window.LolData.champIconUrl = undefined;
    },
    () => {
      window.eval("globalThis.LolData = undefined;");
    },
  ]) {
    setup();
    assert.doesNotThrow(() => WardCounter.render(host, state));
    const portrait = host.querySelector(".ward-counter__portrait");
    assert.ok(portrait);
    assert.equal(portrait.hasAttribute("src"), false);
    assert.equal(host.querySelector("[src='']"), null);
    assert.match(cellOf(host, "a").getAttribute("aria-label"), /Ahri/);
  }
});

test("render: HTML-ähnliche Championnamen und Keys bleiben Text", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  const evil = '<img src=x onerror="window.__pwn=1"><b>Ahri</b>';
  rendered(WardCounter, host, [
    live([row('k"><script>', [ward(2)], { champion: evil, championKey: "Ahri" })]),
    live([row('k"><script>', [ward(1)], { champion: evil, championKey: "Ahri" })]),
  ]);
  assert.equal(host.querySelector("b"), null);
  assert.equal(host.querySelector("script"), null);
  assert.equal(window.__pwn, undefined);
  // Nur Portrait + Item-Icon sind Bilder; kein <img src=x> aus dem Namen.
  assert.equal(host.querySelector("img[src='x']"), null);
  const playerRow = host.querySelector(".ward-counter__row");
  assert.equal(playerRow.getAttribute("data-player-key"), 'k"><script>');
  const label = playerRow.querySelector(".ward-counter__cell").getAttribute("aria-label");
  assert.ok(label.includes(evil));
  assert.match(label, /Control wards used/);
  assert.match(label, /1/);
});

test("render: ohne I18N und ohne DOM-Wörterbuch greift der EN-Fallback, Keys erscheinen nie roh", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  rendered(WardCounter, host, [live([row("a", [ward(2)])])]);
  assert.equal(host.querySelector(".ward-counter__title").textContent, "Control wards used");
  assert.equal(host.textContent.includes("overlay."), false);
});

test("render: I18N, das den Key zurückgibt, fällt auf EN zurück; lexikalisches I18N (const) wird erkannt", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  // Lexikalische Deklaration wie in i18n.js: nicht auf window.* sichtbar.
  window.eval("const I18N = { t(key) { return key; } };");
  assert.equal(window.I18N, undefined);
  rendered(WardCounter, host, [live([row("a", [ward(2)])])]);
  assert.equal(host.querySelector(".ward-counter__title").textContent, "Control wards used");
  assert.equal(host.querySelector(".ward-counter__hint").textContent, "Since observation began");
});

test("render: Sprachwechsel wirkt nach erneutem Render mit erhaltenem State", () => {
  const { window, WardCounter, host } = load();
  stubs(window, { i18n: DE });
  const state = rendered(WardCounter, host, [live([row("a", [ward(2)])]), live([row("a", [ward(1)])])]);
  assert.equal(host.querySelector(".ward-counter__title").textContent, "Kontrollaugen verbraucht");
  assert.equal(host.querySelector(".ward-counter__hint").textContent, "Seit Beobachtungsbeginn");
  assert.match(host.querySelector(".ward-counter__hint").title, /Inventarrückgänge/);
  assert.match(cellOf(host, "a").getAttribute("aria-label"), /Kontrollaugen verbraucht/);

  window.__dict = {
    ...DE,
    "overlay.panel.wards": "Control wards used",
    "overlay.wards.used": "Wards consumed",
    "overlay.wards.hint": "Since the start",
  };
  WardCounter.render(host, state);
  assert.equal(host.querySelector(".ward-counter__title").textContent, "Control wards used");
  assert.equal(host.querySelector(".ward-counter__hint").textContent, "Since the start");
  assert.match(cellOf(host, "a").getAttribute("aria-label"), /Wards consumed/);
  assert.equal(host.querySelectorAll(".ward-counter").length, 1, "Render ersetzt, hängt nicht an");
});

test("render: Metadaten-/Katalogrefresh wird beim nächsten Render übernommen (kein Cache)", () => {
  const { window, WardCounter, host } = load();
  stubs(window, { champs: {} });
  const state = run(WardCounter, [live([row("a", [ward(2)], { championKey: "Ahri" })])]);
  WardCounter.render(host, state);
  assert.equal(host.querySelector(".ward-counter__portrait").hasAttribute("src"), false);
  window.LolData.champs = { 103: { slug: "Ahri", name: "Ahri" } };
  WardCounter.render(host, state);
  assert.equal(host.querySelector(".ward-counter__portrait").getAttribute("src"), "https://cdn.test/champ/103.png");
});

test("render verändert den State nicht und hat keine Handler oder Positionsattribute", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  const state = deepFreeze(
    run(WardCounter, [live([row("a", [ward(3)], { champion: "Ahri", championKey: "Ahri" })]), live([row("a", [ward(1)], { champion: "Ahri", championKey: "Ahri" })])]),
  );
  const before = JSON.stringify(plain(state));
  assert.doesNotThrow(() => {
    WardCounter.render(host, state);
    WardCounter.render(host, state);
  });
  assert.equal(JSON.stringify(plain(state)), before);
  assert.equal(host.querySelectorAll(".ward-counter__row").length, 1);
  for (const node of host.querySelectorAll("*")) {
    for (const attr of ["onclick", "onmouseover", "style", "draggable", "tabindex"]) {
      assert.equal(node.hasAttribute(attr), false, `${node.className} ${attr}`);
    }
  }
  assert.equal(host.hasAttribute("style"), false);
});

test("render: Pipeline update→render zeigt den Untrackable-Zustand dauerhaft, auch nach Verkauf des Supportitems", () => {
  const { window, WardCounter, host } = load();
  stubs(window);
  let state = run(WardCounter, [live([row("a", [item(3866, 1, 0), ward(2, 1)])])]);
  state = run(WardCounter, [live([row("a", [ward(2, 1)])])], state);
  WardCounter.render(host, state);
  assert.equal(cellOf(host, "a").textContent, "—");
  assert.equal(cellOf(host, "a").classList.contains("is-untrackable"), true);
});
