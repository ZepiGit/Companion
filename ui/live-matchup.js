// Automatic live matchup. It replaces the former "Quick Compare" page
// (#tab-champion). The pure top-level functions (resolve, key) have no DOM or
// LolData dependency, so ui/tests/live-matchup.test.mjs can run them directly
// through vm, the same pattern compare.js used.
//
// `live` is the payload of the "live" event (poll_live_client in
// src-tauri/src/live_client.rs):
//   { inGame, champion, team, position, players: [{champion, team, position, …}] }
// `resolveChampId(name)` maps a champion name to its id (normally
// LolData.champId). In ARAM, Arena and custom games the players have no
// `position`, so the whole enemy team is offered as the choice instead.

const LiveMatchup = (() => {
  // Bot-lane roles. ADC and support share the bottom lane and are treated as a pair.
  const BOT_ROLES = new Set(["ADC", "SUPPORT", "BOTTOM", "UTILITY"]);

  function partnerRole(role) {
    if (role === "ADC" || role === "BOTTOM") return "SUPPORT";
    if (role === "SUPPORT" || role === "UTILITY") return "ADC";
    return null;
  }

  // Finds the lane opponent (or the enemy bot duo) from the live event.
  //   hasLane=true:  position is set on both teams. Either one clear lane
  //                  opponent (solo lane) or the enemy bot duo.
  //   hasLane=false: no position data (ARAM, Arena, custom). The whole enemy
  //                  team is the choice.
  // Returns null when no game is running or the own champion is unknown.
  function resolve(live, resolveChampId) {
    if (!live || !live.inGame || !live.champion || typeof resolveChampId !== "function") return null;
    const ownId = resolveChampId(live.champion);
    if (ownId == null) return null;
    const players = Array.isArray(live.players) ? live.players : [];
    const myTeam = live.team;
    const role = String(live.position || "");

    // Group the players by team and position. Names map to ids; unknown ones are skipped.
    const idOf = (pl) => (pl && pl.champion ? resolveChampId(pl.champion) : null);
    const enemies = players.filter((pl) => pl && pl.team && pl.team !== myTeam);
    const allies = players.filter((pl) => pl && pl.team && pl.team === myTeam);

    if (!role) {
      // No lane info: the enemy team is the choice, and the partner is unknown.
      const oppIds = enemies.map(idOf).filter((id) => id != null);
      if (!oppIds.length) return null;
      return {
        ownId,
        role: "",
        hasLane: false,
        allies: [{ id: ownId, role: "" }],
        opponents: oppIds.map((id) => ({ id, role: "" })),
      };
    }

    // Bot duo: ADC and support. The opponents are both enemy bot players, and
    // the own partner is the matching ally bot player.
    const partner = partnerRole(role);
    if (partner) {
      const allyPartner = allies.find((pl) => pl.position === partner);
      const oppDuo = enemies.filter((pl) => BOT_ROLES.has(String(pl.position || "")));
      const allyIds = [{ id: ownId, role }];
      const partnerId = idOf(allyPartner);
      if (partnerId != null) allyIds.push({ id: partnerId, role: partner });
      const oppIds = oppDuo.map(idOf).filter((id) => id != null);
      return {
        ownId,
        role,
        hasLane: true,
        allies: allyIds,
        opponents: oppIds.map((id) => ({ id, role: "" })),
      };
    }

    // Solo lane: the enemy player in the same position.
    const opp = enemies.find((pl) => pl.position === role);
    const oppId = idOf(opp);
    return {
      ownId,
      role,
      hasLane: true,
      allies: [{ id: ownId, role }],
      opponents: oppId != null ? [{ id: oppId, role }] : [],
    };
  }

  // Stable key for "still the same detected match". It changes when the own
  // pick or the enemy lineup changes.
  function key(match) {
    if (!match) return null;
    const ally = (match.allies || []).map((a) => a.id).sort((x, y) => x - y).join(",");
    const opp = (match.opponents || []).map((o) => o.id).sort((x, y) => x - y).join(",");
    return `${match.ownId}|${ally}|${opp}|${match.hasLane ? "lane" : "team"}`;
  }

  // Builds the compact matchup row: own pick [+ partner] VS opponents.
  // `winRates` maps championId to winRate in [0..1] (from op.gg counters).
  // With no opponents the block is hidden, so it never stays empty.

  function roleLabel(role) {
    if (!role) return "";
    const map = {
      TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid",
      ADC: "pos.adc", SUPPORT: "pos.sup", BOTTOM: "pos.adc", UTILITY: "pos.sup",
    };
    const k = map[role] || null;
    return k ? I18N.t(k) : role;
  }

  function champChip(entry, withRole, wr) {
    const chip = el("div", "mu-chip");
    const icon = imgEl(LolData.champIconUrl(entry.id), "mu-icon", LolData.champs?.[entry.id]?.name || "");
    chip.appendChild(icon);
    const txt = el("div", "mu-chip-text");
    txt.appendChild(el("span", "mu-name", LolData.champs?.[entry.id]?.name || `#${entry.id}`));
    if (withRole && entry.role) txt.appendChild(el("span", "mu-role", roleLabel(entry.role)));
    if (typeof wr === "number" && isFinite(wr)) {
      const badge = el("span", `mu-wr ${wr >= 0.5 ? "good" : "bad"}`, pct(wr));
      badge.title = I18N.t("stat.winrate");
      txt.appendChild(badge);
    }
    chip.appendChild(txt);
    return chip;
  }

  function renderBanner(container, spec, winRates) {
    if (!container) return;
    container.innerHTML = "";
    if (!spec || !spec.opponents || !spec.opponents.length) {
      container.hidden = true;
      return;
    }
    winRates = winRates || {};
    container.hidden = false;

    // Own side: the player [+ partner].
    const own = el("div", "mu-side");
    own.appendChild(champChip({ id: spec.ownId, role: spec.role }, true));
    const partners = (spec.allies || []).filter((a) => a.id !== spec.ownId);
    if (partners.length) {
      own.appendChild(el("span", "mu-plus", "+"));
      own.appendChild(champChip(partners[0], true));
    }
    container.appendChild(own);

    container.appendChild(el("span", "mu-vs", I18N.t("compare.vs") || "VS"));

    // Opponent side: one or more chips (lane opponent, bot duo, or the whole
    // enemy team when there is no lane info).
    const opp = el("div", "mu-side");
    for (const o of spec.opponents) {
      opp.appendChild(champChip(o, !spec.hasLane, winRates[o.id]));
    }
    container.appendChild(opp);
  }

  return { resolve, key, renderBanner };
})();

// Classic script in the shared scope (no module system, see storage.js).
// LiveMatchup is exposed as a top-level global for main.js.
