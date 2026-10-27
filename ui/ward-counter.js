// Control ward usage counter for the player's own team (overlay panel "wards").
//
// Classic script (not an ES module, no build step), loaded before overlay.js.
// It exports exactly two functions:
//   - update(state, live): pure, synchronous advance of the counter state.
//   - render(host, state): pure DOM drawing that does not change the state.
// Observation (update) and visibility (render) are deliberately separate: the
// integration calls update on EVERY matching live event, even with a hidden
// document, the feature turned off, or hold/move; render follows visibility.
//
// Honest semantics: what is counted is inventory decreases of the control ward
// (ID 2055) between two polls, not proof of placement. Sales can count too; a
// purchase plus a use between two polls with the same net inventory stays
// uncounted. So the display says "Kontrollaugen verbraucht" (control wards
// used), never "gesetzt" (placed).
//
// The 2055 inventory decreases and the support exclusion follow OP.GG 3.1.4
// (LoL bundle 4431, 4490–4557). The session reset, unknown inventories and
// complete player keys are part of the Companion contract.
(() => {
  "use strict";

  const CONTROL_WARD_ID = 2055;
  // The eight support items from the OP.GG list. 3868 is deliberately not included.
  // Built once as a set, not per player or per tick.
  const SUPPORT_ITEM_IDS = [3865, 3866, 3867, 3869, 3870, 3871, 3876, 3877];
  const SUPPORT_SET = new Set(SUPPORT_ITEM_IDS);
  const TEAMS = new Set(["ORDER", "CHAOS"]);
  const MAX_SLOT = 6;
  const DASH = "—";

  // English fallback, so the module still reads without an I18N dictionary entry.
  // The integration maintains the translations in i18n.js; there is no second store here.
  const FALLBACK_TEXT = Object.freeze({
    "overlay.panel.wards": "Control wards used",
    "overlay.wards.hint": "Since observation began",
    "overlay.wards.limitations": "Counts inventory decreases, not proven placements. Sales may count; purchases and use between updates can cancel out.",
    "overlay.wards.untrackable": "Not trackable with a support item",
    "overlay.wards.unknown": "Inventory unavailable",
    "overlay.wards.used": "Control wards used",
  });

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

  // Control ward count: the sum of count over all 2055 entries. null means the
  // inventory is unknown (null, not an array, or a broken contract). On a contract
  // violation the whole inventory is discarded rather than counted in part.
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
      // Any support id counts, regardless of its count (membership test).
      if (SUPPORT_SET.has(id)) hasSupport = true;
    }
    return { controlWards, hasSupport };
  }

  function foldPlayer(previous, row) {
    const player = previous
      ? { ...previous }
      : { key: row.key, champion: "", championKey: null, previousCount: null, used: 0, trackable: true, inventoryKnown: false };
    // Metadata comes from the current valid roster; identity stays the key.
    if (typeof row.champion === "string") player.champion = row.champion;
    player.championKey = typeof row.championKey === "string" && row.championKey !== "" ? row.championKey : null;

    const inventory = readInventory(row.items);
    if (!inventory) {
      // Unknown is not a sale: the previous count, the counter and the exclusion stay.
      player.inventoryKnown = false;
      return player;
    }
    if (player.previousCount !== null) {
      player.used += Math.max(0, player.previousCount - inventory.controlWards);
    }
    player.previousCount = inventory.controlWards;
    player.inventoryKnown = true;
    // Sticky until the session resets: selling the support item does not re-enable tracking.
    player.trackable = player.trackable && !inventory.hasSupport;
    return player;
  }

  function update(state, live) {
    const current = isUsableState(state) ? state : null;
    if (!isValidLive(live)) return current || emptyState();

    // New game: discard everything first, then baseline the new roster.
    let base;
    if (!current || current.sessionKey !== live.sessionKey) {
      base = { sessionKey: live.sessionKey, team: live.team, players: Object.create(null), order: [] };
    } else if (current.team !== live.team) {
      // A team change within the same session is ambiguous, so nothing is reattached.
      return current;
    } else {
      base = current;
    }

    const rows = [];
    const seen = new Set();
    for (const row of live.players) {
      if (!row || typeof row !== "object" || row.team !== live.team) continue;
      // A missing or duplicate own key invalidates the whole roster tick.
      if (typeof row.key !== "string" || row.key === "" || seen.has(row.key)) return base;
      seen.add(row.key);
      rows.push(row);
    }

    // Null-prototype dictionary: keys such as "__proto__" are ordinary player keys.
    const players = Object.create(null);
    for (const key of Object.keys(base.players)) players[key] = base.players[key];
    const order = [];
    for (const row of rows) {
      players[row.key] = foldPlayer(players[row.key], row);
      order.push(row.key);
    }
    // Missing players stay in players and drop out only of order.
    return { sessionKey: base.sessionKey, team: base.team, players, order };
  }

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

  // The roster slug is looked up in the catalogue to get the ID. Never guess a slug
  // from the champion name. The catalogue is indexed by numeric ID.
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
      // Untrackable takes precedence over unknown: excluded stays excluded.
      cell.classList.add("is-untrackable");
      cell.append(el("span", "", DASH));
      meaning = tr("overlay.wards.untrackable");
    } else if (!player.inventoryKnown) {
      // The historical counter stays in the state but is not reported as current.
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
      // used === 0: the cell is empty on purpose, with no icon and no visible 0.
    }
    const label = name ? `${name}, ${meaning}` : meaning;
    // The cell carries the full meaning; its children are decorative.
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
      // An empty box instead of src="" or a guess. The name is on the ward cell.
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
