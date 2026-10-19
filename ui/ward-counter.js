// Kontrollaugen-Verbrauchszähler des eigenen Teams (Overlay-Panel „wards“).
//
// Klassisches Skript (kein ES-Modul, kein Build-Step), geladen vor overlay.js.
// Exportiert genau zwei Funktionen:
//   - update(state, live): reine, synchrone Fortschreibung des Zählzustands.
//   - render(host, state): reines DOM-Zeichnen, ohne den Zustand zu verändern.
// Beobachtung (update) und Sichtbarkeit (render) sind bewusst getrennt: die
// Integration ruft update bei JEDEM passenden Live-Event, auch bei verstecktem
// Dokument, ausgeschaltetem Feature oder Hold/Move; render folgt der Sichtbarkeit.
//
// Ehrliche Semantik: gezählt werden Inventarrückgänge des Kontrollauges (ID 2055)
// zwischen zwei Polls — kein Platzierungsnachweis. Verkäufe können mitzählen;
// Kauf plus Einsatz zwischen zwei Polls mit gleichem Nettobestand bleiben
// ungezählt. Darum heißt die Anzeige „Kontrollaugen verbraucht“, nie „gesetzt“.
//
// 2055-Inventarrückgänge und Support-Ausschluss nach OP.GG 3.1.4 (LoL-Bundle
// 4431, 4490–4557); Sessionreset, unbekannte Inventare und vollständige
// Spielerkeys sind Companion-Vertrag.
(() => {
  "use strict";

  const CONTROL_WARD_ID = 2055;
  // Exakt diese acht Supportitems (OP.GG-Liste); 3868 gehört bewusst NICHT dazu.
  // Einmalig als Set gebaut, nicht pro Spieler/Tick.
  const SUPPORT_ITEM_IDS = [3865, 3866, 3867, 3869, 3870, 3871, 3876, 3877];
  const SUPPORT_SET = new Set(SUPPORT_ITEM_IDS);
  const TEAMS = new Set(["ORDER", "CHAOS"]);
  const MAX_SLOT = 6;
  const DASH = "—";

  // EN-Fallback, damit das Modul auch ohne I18N-Wörterbucheintrag lesbar bleibt.
  // Die vier Sprachen pflegt die Integration (i18n.js); hier keine zweite
  // Übersetzungsverwaltung.
  const FALLBACK_TEXT = Object.freeze({
    "overlay.panel.wards": "Control wards used",
    "overlay.wards.hint": "Since observation began",
    "overlay.wards.limitations": "Counts inventory decreases, not proven placements. Sales may count; purchases and use between updates can cancel out.",
    "overlay.wards.untrackable": "Not trackable with a support item",
    "overlay.wards.unknown": "Inventory unavailable",
    "overlay.wards.used": "Control wards used",
  });

  // ---- update ---------------------------------------------------------------

  function emptyState() {
    return { sessionKey: null, team: null, players: Object.create(null), order: [] };
  }

  function isUsableState(state) {
    return !!state && typeof state === "object" && !!state.players && typeof state.players === "object" && Array.isArray(state.order);
  }

  function isValidLive(live) {
    return (
      !!live &&
      live.inGame === true &&
      typeof live.sessionKey === "string" &&
      live.sessionKey !== "" &&
      TEAMS.has(live.team) &&
      Array.isArray(live.players)
    );
  }

  // Kontrollaugenbestand = Summe der count aller 2055-Einträge. null = Inventar
  // unbekannt (null, kein Array oder verletzter T2.1-Vertrag). Bei Vertragsbruch
  // wird das GANZE Inventar verworfen statt teilweise gezählt.
  function readInventory(items) {
    if (!Array.isArray(items)) return null;
    const slots = new Set();
    let controlWards = 0;
    let hasSupport = false;
    for (const item of items) {
      if (!item || typeof item !== "object") return null;
      const { id, count, slot } = item;
      if (!Number.isInteger(id) || id <= 0) return null;
      if (!Number.isSafeInteger(count) || count < 0) return null;
      if (!Number.isInteger(slot) || slot < 0 || slot > MAX_SLOT || slots.has(slot)) return null;
      slots.add(slot);
      if (id === CONTROL_WARD_ID) controlWards += count;
      // Vorhandene Support-ID genügt, unabhängig vom count (Membership-Test).
      if (SUPPORT_SET.has(id)) hasSupport = true;
    }
    return { controlWards, hasSupport };
  }

  function foldPlayer(previous, row) {
    const player = previous
      ? { ...previous }
      : { key: row.key, champion: "", championKey: null, previousCount: null, used: 0, trackable: true, inventoryKnown: false };
    // Metadaten aus dem aktuellen gültigen Roster; Identität bleibt der Key.
    if (typeof row.champion === "string") player.champion = row.champion;
    player.championKey = typeof row.championKey === "string" && row.championKey !== "" ? row.championKey : null;

    const inventory = readInventory(row.items);
    if (!inventory) {
      // Unbekannt ist kein Verkauf: Vorbestand, Zähler und Ausschluss bleiben.
      player.inventoryKnown = false;
      return player;
    }
    if (player.previousCount !== null) {
      player.used += Math.max(0, player.previousCount - inventory.controlWards);
    }
    player.previousCount = inventory.controlWards;
    player.inventoryKnown = true;
    // Sticky bis zum Sessionreset: auch Verkauf des Supportitems reaktiviert nicht.
    player.trackable = player.trackable && !inventory.hasSupport;
    return player;
  }

  function update(state, live) {
    const current = isUsableState(state) ? state : null;
    if (!isValidLive(live)) return current || emptyState();

    // Neue Partie: zuerst ALLES verwerfen, dann erst das neue Roster baselinen.
    let base;
    if (!current || current.sessionKey !== live.sessionKey) {
      base = { sessionKey: live.sessionKey, team: live.team, players: Object.create(null), order: [] };
    } else if (current.team !== live.team) {
      // Teamwechsel innerhalb derselben Session ist mehrdeutig: nichts umhängen.
      return current;
    } else {
      base = current;
    }

    const rows = [];
    const seen = new Set();
    for (const row of live.players) {
      if (!row || typeof row !== "object" || row.team !== live.team) continue;
      // Fehlender oder doppelter eigener Key macht den gesamten Rostertick ungültig.
      if (typeof row.key !== "string" || row.key === "" || seen.has(row.key)) return base;
      seen.add(row.key);
      rows.push(row);
    }

    // Nullprototyp-Dictionary: Keys wie "__proto__" sind normale Spielerkeys.
    const players = Object.create(null);
    for (const key of Object.keys(base.players)) players[key] = base.players[key];
    const order = [];
    for (const row of rows) {
      players[row.key] = foldPlayer(players[row.key], row);
      order.push(row.key);
    }
    // Fehlende Spieler bleiben intern erhalten (players), verschwinden nur aus order.
    return { sessionKey: base.sessionKey, team: base.team, players, order };
  }

  // ---- render ---------------------------------------------------------------

  function tr(key) {
    let value;
    if (typeof I18N !== "undefined" && I18N && typeof I18N.t === "function") {
      try {
        value = I18N.t(key);
      } catch {
        value = undefined;
      }
    }
    return typeof value === "string" && value !== "" && value !== key ? value : FALLBACK_TEXT[key] || key;
  }

  // Slug aus dem Roster → ID über den Katalog; nie ein geratener Slug aus dem
  // Championnamen. Der Katalog ist nach numerischer ID indiziert.
  function portraitUrl(championKey) {
    if (!championKey || typeof LolData === "undefined" || !LolData || !LolData.champs) return null;
    if (typeof LolData.champIconUrl !== "function") return null;
    for (const [id, champ] of Object.entries(LolData.champs)) {
      if (champ && champ.slug === championKey) {
        const url = LolData.champIconUrl(champ.id != null ? champ.id : Number(id));
        return typeof url === "string" && url !== "" ? url : null;
      }
    }
    return null;
  }

  function controlWardIconUrl() {
    if (typeof LolData === "undefined" || !LolData || typeof LolData.itemIconUrl !== "function") return null;
    const url = LolData.itemIconUrl(CONTROL_WARD_ID);
    return typeof url === "string" && url !== "" ? url : null;
  }

  function buildCell(player) {
    const name = player.champion || "";
    const cell = el("div", "ward-counter__cell");
    let meaning;
    if (!player.trackable) {
      // Vorrang vor „unbekannt“: ausgeschlossen bleibt ausgeschlossen.
      cell.classList.add("is-untrackable");
      cell.append(el("span", "", DASH));
      meaning = tr("overlay.wards.untrackable");
    } else if (!player.inventoryKnown) {
      // Historischer Zähler bleibt im State, wird aber nicht als aktuell ausgegeben.
      cell.classList.add("is-unknown");
      cell.append(el("span", "", DASH));
      meaning = tr("overlay.wards.unknown");
    } else {
      const used = String(player.used);
      meaning = `${tr("overlay.wards.used")}: ${used}`;
      if (player.used > 0) {
        const url = controlWardIconUrl();
        if (url) {
          const icon = imgEl(url, "ward-counter__icon", "");
          icon.setAttribute("aria-hidden", "true");
          cell.append(icon);
        }
        cell.append(el("span", "ward-counter__count", used));
      }
      // used === 0: bewusst leeres Feld, weder Icon noch sichtbare 0.
    }
    const label = name ? `${name}, ${meaning}` : meaning;
    // Das Feld trägt die vollständige Bedeutung; Kinder sind dekorativ.
    cell.setAttribute("role", "img");
    cell.setAttribute("aria-label", label);
    cell.title = label;
    return cell;
  }

  function buildPortrait(player) {
    const url = portraitUrl(player.championKey);
    let portrait;
    if (url) {
      portrait = imgEl(url, "ward-counter__portrait", "");
    } else {
      // Leere Fläche statt src="" oder Raten; der Name steht am Wardfeld.
      portrait = el("div", "ward-counter__portrait");
    }
    portrait.setAttribute("aria-hidden", "true");
    return portrait;
  }

  function render(host, state) {
    if (!host) return;
    host.replaceChildren();
    const rows = [];
    if (state && Array.isArray(state.order) && state.players) {
      for (const key of state.order) {
        const player = state.players[key];
        if (player) rows.push(player);
      }
    }
    if (!rows.length) {
      host.hidden = true;
      return;
    }

    const root = el("div", "ward-counter");
    root.append(el("h3", "ward-counter__title", tr("overlay.panel.wards")));
    const hint = el("div", "ward-counter__hint", tr("overlay.wards.hint"));
    const limitations = tr("overlay.wards.limitations");
    hint.title = limitations;
    hint.setAttribute("aria-description", limitations);
    root.append(hint);

    const list = el("div", "ward-counter__list");
    list.setAttribute("role", "list");
    for (const player of rows) {
      const row = el("div", "ward-counter__row");
      row.setAttribute("role", "listitem");
      row.setAttribute("data-player-key", player.key);
      row.append(buildPortrait(player), buildCell(player));
      list.append(row);
    }
    root.append(list);
    host.append(root);
    host.hidden = false;
  }

  window.WardCounter = Object.freeze({ update, render });
})();
