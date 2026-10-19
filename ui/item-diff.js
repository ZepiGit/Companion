// Item-Wert-Vergleich (Blitz-artiges Layout, Terminal-Optik): rechnet den
// getragenen Inventarwert je Team aus Live-Items × normalisiertem Data-Dragon-
// Gesamtpreis und zeichnet Summen, Delta, Teamkills und fünf Paarzeilen.
// Klassisches Skript, kein Build-Step: exportiert nur `window.ItemDiff`.
// Beim Laden passiert nichts — kein Listener, Timer, Fetch oder Storage-Zugriff.
// T2.9 verdrahtet `compute(lastLive, LolData.items)` → `render(host, model)`
// und ruft nach Live-, Katalog- und Sprachwechsel erneut auf. Das Modul
// cached bewusst nichts: gleiche Summen bei anderen Items/Kills/Namen/Texten
// müssen trotzdem neu gezeichnet werden.
(() => {
  const SLOT_COUNT = 7; // Slots 0..5 = Items, Slot 6 = Trinket
  const TRINKET_SLOT = 6;
  const TEAM_SIZE = 5;

  // Vier feste Wertregeln des Blitz-Zweigs (blitz_league.dll, VA
  // 0x180028565–0x1800285df, Overrides 0x1800285ab–0x1800285c7; PLAN §1/§2.1):
  // 2419/2421/2424 tragen 0 bei, 2423 trägt 650. Sie gelten unabhängig davon,
  // ob der Itemkatalog die ID kennt. Der nicht rekonstruierte 500er-Override
  // (VA 0x180028a62–0x180028b0d) ist bewusst NICHT umgesetzt.
  const FLAT_VALUE = new Map([[2419, 0], [2421, 0], [2424, 0], [2423, 650]]);

  // Pfeilpfad wörtlich aus OP.GG (9634.a1adb646.bundle.js:713, dokumentiert in
  // spec-item-diff.md:247-253); das React-Element ist durch svgEl ersetzt.
  const ARROW_PATH = "M6 12L11 8L6 4L6 12Z";

  // Englische Rückfalltexte, damit das Modul vor dem i18n-Eintrag durch T2.9
  // lesbar bleibt. `const I18N` ist KEIN window.I18N → typeof-Guard.
  const EN = {
    "overlay.panel.itemdiff": "Item difference",
    "overlay.itemdiff.ally": "Your team",
    "overlay.itemdiff.enemy": "Enemy team",
    "overlay.itemdiff.value": "Item value",
    "overlay.itemdiff.difference": "Item value difference",
    "overlay.itemdiff.kills": "Kills",
    "overlay.itemdiff.incomplete": "Incomplete",
    "overlay.itemdiff.unknown": "Item value unknown",
    "overlay.itemdiff.missingData": "Incomplete data",
    "overlay.itemdiff.emptySlot": "Empty slot",
    "overlay.itemdiff.trinket": "Trinket",
  };

  function tr(key) {
    // I18N.t liefert bei fehlendem Key den Key selbst zurück → ebenfalls EN.
    const text = typeof I18N !== "undefined" && I18N && typeof I18N.t === "function" ? I18N.t(key) : null;
    return typeof text === "string" && text !== "" && text !== key ? text : (EN[key] ?? key);
  }

  const isTeam = (team) => team === "ORDER" || team === "CHAOS";
  const nonNegInt = (n) => Number.isInteger(n) && n >= 0;

  // ---- compute (rein) -------------------------------------------------------

  // Gold je Itemstück oder null (unbekannt). Ausschließlich die vier festen
  // Konstanten oder `items[id].gold` (bereits normalisiertes DD-gold.total,
  // shared.js normalizeItemData). Kein API-Preis-/itemGold-Fallback.
  function unitValue(id, items) {
    if (FLAT_VALUE.has(id)) return FLAT_VALUE.get(id);
    if (!items || typeof items !== "object" || !Object.prototype.hasOwnProperty.call(items, id)) return null;
    const gold = items[id]?.gold;
    return typeof gold === "number" && Number.isFinite(gold) && gold >= 0 ? gold : null;
  }

  // items:null = unbekannt (nie eine vollständige Null), [] = bekannt leer.
  // Fehlerhafte Einträge (Pflichtfeld fehlt, Slot ungültig/doppelt) machen das
  // ganze Inventar unbekannt, statt Preis oder Slot zu raten. ID 0 = leerer
  // Slot der Quelle und count 0 = nichts getragen: beide ohne Beitrag/Icon.
  function inventory(raw, items) {
    const unknown = { value: null, slots: new Array(SLOT_COUNT).fill(null) };
    if (!Array.isArray(raw)) return unknown;
    const slots = new Array(SLOT_COUNT).fill(null);
    for (const entry of raw) {
      if (!entry || typeof entry !== "object") return unknown;
      const { id, count, slot } = entry;
      if (id === 0) continue;
      if (!Number.isInteger(id) || id < 0 || !nonNegInt(count) || !nonNegInt(slot) || slot >= SLOT_COUNT) return unknown;
      if (count === 0) continue;
      if (slots[slot]) return unknown;
      slots[slot] = { id, count, slot };
    }
    let value = 0;
    for (const slot of slots) {
      if (!slot) continue;
      const unit = unitValue(slot.id, items);
      const part = unit === null ? NaN : unit * slot.count;
      if (!Number.isFinite(part)) return { value: null, slots };
      value += part;
    }
    return { value: Number.isFinite(value) ? value : null, slots };
  }

  function playerModel(p, items) {
    const inv = inventory(p.items, items);
    const count = (n) => (typeof n === "number" && Number.isFinite(n) ? n : 0);
    return {
      key: typeof p.key === "string" ? p.key : "",
      champion: typeof p.champion === "string" ? p.champion : "",
      championKey: typeof p.championKey === "string" ? p.championKey : null,
      isMe: p.isMe === true,
      kills: count(p.kills),
      deaths: count(p.deaths),
      assists: count(p.assists),
      value: inv.value,
      slots: inv.slots,
    };
  }

  function teamTotals(team, players) {
    let knownValue = 0;
    let known = 0;
    let kills = 0;
    for (const p of players) {
      kills += p.kills;
      if (p.value !== null) {
        knownValue += p.value;
        known += 1;
      }
    }
    // Weniger als fünf reale Spieler bleibt unvollständig, auch bei lauter bekannten Inventaren.
    return { team, knownValue, complete: players.length === TEAM_SIZE && known === TEAM_SIZE, kills };
  }

  // Inventarwert und Index-Paarung nach OP.GG; unbekannte Preise bleiben unbekannt gemäß PLAN §1/3.
  // Eigenes Team steht immer links, Eingangsreihenfolge je Team bleibt erhalten
  // (keine Sortierung nach Rolle/Name/Gold); Gegner ist exakt das andere
  // bekannte Team, fremde Teamcodes zählen nirgends mit.
  function compute(live, items) {
    if (!live || live.inGame !== true || !isTeam(live.team) || !Array.isArray(live.players)) return null;
    const own = live.team;
    const other = own === "ORDER" ? "CHAOS" : "ORDER";
    const left = [];
    const right = [];
    for (const p of live.players) {
      if (!p || typeof p !== "object") continue;
      if (p.team === own) left.push(playerModel(p, items));
      else if (p.team === other) right.push(playerModel(p, items));
    }
    // Fehlende Hälfte oder >5 Spieler: fail-closed, damit Summen und Zeilen nie auseinanderlaufen.
    if (!left.length || !right.length || left.length > TEAM_SIZE || right.length > TEAM_SIZE) return null;
    const l = teamTotals(own, left);
    const r = teamTotals(other, right);
    const delta = l.complete && r.complete ? l.knownValue - r.knownValue : null;
    const leader = delta === null ? null : delta > 0 ? "left" : delta < 0 ? "right" : "equal";
    const rows = [];
    for (let index = 0; index < TEAM_SIZE; index += 1) rows.push({ index, left: left[index] ?? null, right: right[index] ?? null });
    return { left: l, right: r, delta, leader, rows };
  }

  // ---- render ---------------------------------------------------------------

  const lol = () => (typeof LolData !== "undefined" ? LolData : null);
  const whole = (n) => String(Math.round(n));

  function itemName(id) {
    const name = lol()?.items?.[id]?.name;
    return typeof name === "string" && name ? name : String(id);
  }

  function itemIcon(id) {
    const data = lol();
    return data && typeof data.itemIconUrl === "function" ? data.itemIconUrl(id) : null;
  }

  // Numerische Champion-ID nur über den exakten championKey↔slug-Treffer;
  // kein CDN-Slug aus lokalisierten Namen erfinden.
  function portraitUrl(championKey) {
    const data = lol();
    if (!championKey || !data?.champs || typeof data.champIconUrl !== "function") return null;
    for (const [id, champ] of Object.entries(data.champs)) {
      if (champ && champ.slug === championKey) return data.champIconUrl(Number(id));
    }
    return null;
  }

  function slotNode(slot, index, inventoryUnknown) {
    const frame = el("div", "item-diff__slot" + (index === TRINKET_SLOT ? " item-diff__slot--trinket" : ""));
    frame.dataset.slot = String(index);
    if (slot) {
      const name = itemName(slot.id);
      frame.classList.add("item-diff__slot--filled");
      frame.title = name;
      frame.append(imgEl(itemIcon(slot.id), "item-diff__icon", name));
      if (slot.count > 1) frame.append(el("span", "item-diff__count", String(slot.count)));
      return frame;
    }
    const label = inventoryUnknown ? tr("overlay.itemdiff.unknown") : tr("overlay.itemdiff.emptySlot");
    if (inventoryUnknown) frame.classList.add("item-diff__slot--unknown");
    frame.title = index === TRINKET_SLOT ? `${tr("overlay.itemdiff.trinket")}: ${label}` : label;
    return frame;
  }

  function playerNode(player, side) {
    const cell = el("div", `item-diff__player item-diff__player--${side}`);
    if (!player) {
      cell.classList.add("item-diff__player--empty");
      return cell;
    }
    if (player.isMe) cell.classList.add("item-diff__player--me");
    const meta = el("div", "item-diff__meta");
    const url = portraitUrl(player.championKey);
    meta.append(url ? imgEl(url, "item-diff__portrait") : el("span", "item-diff__portrait item-diff__portrait--empty"));
    const name = el("span", "item-diff__name", player.champion);
    name.title = player.champion;
    const value = el("span", "item-diff__value");
    if (player.value === null) {
      value.classList.add("item-diff__value--unknown");
      value.textContent = "—";
      value.title = tr("overlay.itemdiff.unknown");
      value.setAttribute("aria-label", tr("overlay.itemdiff.unknown"));
    } else {
      value.textContent = whole(player.value);
      value.title = tr("overlay.itemdiff.value");
    }
    meta.append(name, value);
    // Ohne einen einzigen belegten Slot und ohne Wert ist das ganze Inventar unbekannt.
    const slots = Array.isArray(player.slots) ? player.slots : [];
    const unknown = player.value === null && !slots.some(Boolean);
    const inv = el("div", "item-diff__inv");
    for (let i = 0; i < SLOT_COUNT; i += 1) inv.append(slotNode(slots[i] ?? null, i, unknown));
    cell.append(meta, inv);
    return cell;
  }

  function teamNode(side, totals, label) {
    const cell = el("div", `item-diff__team item-diff__team--${side}`);
    const sum = el("div", "item-diff__sum", whole(totals.knownValue));
    sum.title = tr("overlay.itemdiff.value");
    cell.append(sum, el("div", "item-diff__team-label", label));
    if (!totals.complete) cell.append(el("div", "item-diff__incomplete", tr("overlay.itemdiff.incomplete")));
    return cell;
  }

  function deltaNode(model) {
    const label = tr("overlay.itemdiff.difference");
    const cell = el("div", "item-diff__delta");
    cell.setAttribute("role", "group");
    if (typeof model.delta !== "number" || !Number.isFinite(model.delta)) {
      // Unvollständige Daten: weder Zahl noch Pfeil, nur die Meldung.
      const text = tr("overlay.itemdiff.missingData");
      cell.classList.add("item-diff__delta--incomplete");
      cell.append(el("span", "item-diff__delta-text", text));
      cell.title = `${label}: ${text}`;
      cell.setAttribute("aria-label", `${label}: ${text}`);
      return cell;
    }
    const lead = model.delta > 0 ? "left" : model.delta < 0 ? "right" : "equal";
    const text = model.delta > 0 ? `+${whole(model.delta)}` : model.delta < 0 ? `\u2212${whole(-model.delta)}` : "0";
    cell.classList.add(lead === "left" ? "item-diff__delta--lead" : lead === "right" ? "item-diff__delta--behind" : "item-diff__delta--equal");
    cell.title = `${label}: ${text}`;
    cell.setAttribute("aria-label", `${label}: ${text}`);
    if (lead !== "equal") {
      // Rechts ungedreht, links um das Zentrum (8,8) um 180° gedreht; zeigt zum führenden Team.
      const attrs = { d: ARROW_PATH, fill: "currentColor" };
      if (lead === "left") attrs.transform = "rotate(180 8 8)";
      cell.append(svgEl("0 0 16 16", [{ tag: "path", attrs }], `item-diff__arrow item-diff__arrow--${lead}`, 16));
    }
    cell.append(el("span", "item-diff__delta-text", text));
    return cell;
  }

  function render(host, model) {
    host.replaceChildren();
    if (!model) {
      host.hidden = true;
      return;
    }
    const root = el("div", "item-diff");
    const title = tr("overlay.panel.itemdiff");
    root.setAttribute("role", "group");
    root.setAttribute("aria-label", title);
    root.append(el("div", "item-diff__title", title));

    const totals = el("div", "item-diff__totals");
    totals.append(
      teamNode("left", model.left, tr("overlay.itemdiff.ally")),
      deltaNode(model),
      teamNode("right", model.right, tr("overlay.itemdiff.enemy")),
    );
    root.append(totals);

    const kills = el("div", "item-diff__kills");
    kills.append(
      el("span", "item-diff__kills-left", String(model.left.kills)),
      el("span", "item-diff__kills-label", tr("overlay.itemdiff.kills")),
      el("span", "item-diff__kills-right", String(model.right.kills)),
    );
    root.append(kills);

    for (let i = 0; i < TEAM_SIZE; i += 1) {
      const pair = model.rows?.[i];
      const row = el("div", "item-diff__row");
      row.dataset.index = String(i);
      row.append(playerNode(pair?.left ?? null, "left"), el("div", "item-diff__gap"), playerNode(pair?.right ?? null, "right"));
      root.append(row);
    }
    host.append(root);
    host.hidden = false;
  }

  window.ItemDiff = Object.freeze({ compute, render });
})();
