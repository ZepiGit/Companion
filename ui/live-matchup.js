// Automatisches Live-Matchup — ersetzt die frühere "Quick Compare"-Page
// (#tab-champion). Reine, top-level Funktionen (resolve, key) sind bewusst
// ohne DOM-/LolData-Abhängigkeit gehalten, damit ui/tests/live-matchup.test.mjs
// sie per vm direkt testen kann (gleicher Muster wie compare.js zuvor).
//
// `live` ist das Payload des "live"-Events (poll_live_client in
// src-tauri/src/live_client.rs):
//   { inGame, champion, team, position, players: [{champion, team, position, …}] }
// `resolveChampId(name)` bildet einen Champion-Namen auf seine Id ab
// (normalerweise LolData.champId). Bei ARAM/Arena/Custom fehlt `position`
// auf den Spieler-Objekten → das ganze gegnerische Team wird als Auswahl
// angeboten, damit die Live-Integration nicht komplett ausfällt.

const LiveMatchup = (() => {
  // ---- Reine Logik ---------------------------------------------------------

  // Lanes, die als Duo (Bot) zusammengefasst werden: ADC + Support teilen
  // sich die Bottom-Lane und werden im Matchup als Paar geführt.
  const BOT_ROLES = new Set(["ADC", "SUPPORT", "BOTTOM", "UTILITY"]);

  function partnerRole(role) {
    if (role === "ADC" || role === "BOTTOM") return "SUPPORT";
    if (role === "SUPPORT" || role === "UTILITY") return "ADC";
    return null;
  }

  // Erkennt den Lane-Gegner (oder das Bot-Duo) aus dem Live-Event.
  //   hasLane=true  → position auf beiden Teams vorhanden: EIN klarer
  //                  Lane-Gegner (Solo-Lane) ODER das gegnerische Bot-Duo.
  //   hasLane=false → keine Positionsdaten (ARAM/Arena/Custom): gesamtes
  //                  gegnerisches Team als Auswahl.
  // Rückgabe null, wenn kein laufendes Spiel / eigener Champion unbekannt.
  function resolve(live, resolveChampId) {
    if (!live || !live.inGame || !live.champion || typeof resolveChampId !== "function") return null;
    const ownId = resolveChampId(live.champion);
    if (ownId == null) return null;
    const players = Array.isArray(live.players) ? live.players : [];
    const myTeam = live.team;
    const role = String(live.position || "");

    // Spieler pro Team/Position gruppieren (Namen → Id, unbekannte überspringen).
    const idOf = (pl) => (pl && pl.champion ? resolveChampId(pl.champion) : null);
    const enemies = players.filter((pl) => pl && pl.team && pl.team !== myTeam);
    const allies = players.filter((pl) => pl && pl.team && pl.team === myTeam);

    if (!role) {
      // Keine Lane-Info → gegnerisches Team als Auswahl, Partner unbekannt.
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

    // Bot-Duo: ADC ↔ Support. Gegner = beide gegnerischen Bot-Spieler,
    // eigener Partner = der passende Bot-Verbündete.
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

    // Solo-Lane: genau der gegnerische Spieler derselben Position.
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

  // Stabiler Schlüssel für "ist das noch dasselbe erkannte Match". Wechselt
  // bei neuem eigenen Pick oder neuer Gegnerkonstellation.
  function key(match) {
    if (!match) return null;
    const ally = (match.allies || []).map((a) => a.id).sort((x, y) => x - y).join(",");
    const opp = (match.opponents || []).map((o) => o.id).sort((x, y) => x - y).join(",");
    return `${match.ownId}|${ally}|${opp}|${match.hasLane ? "lane" : "team"}`;
  }

  // ---- DOM-Rendering -------------------------------------------------------
  // Baut die kompakte Matchup-Reihe (eigene Auswahl [+ Partner] VS Gegner).
  // `winRates` = { championId -> winRate[0..1] } (aus op.gg-Countern). Ohne
  // Gegner → Block verbergen (kein dauerhaft leeres "ENEMIES –").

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

    // Eigene Seite: ich [+ Partner].
    const own = el("div", "mu-side");
    own.appendChild(champChip({ id: spec.ownId, role: spec.role }, true));
    const partners = (spec.allies || []).filter((a) => a.id !== spec.ownId);
    if (partners.length) {
      own.appendChild(el("span", "mu-plus", "+"));
      own.appendChild(champChip(partners[0], true));
    }
    container.appendChild(own);

    container.appendChild(el("span", "mu-vs", I18N.t("compare.vs") || "VS"));

    // Gegner-Seite: ein oder mehrere Chips (Lane-Gegner bzw. Bot-Duo bzw.
    // gesamtes gegnerisches Team bei fehlender Lane-Info).
    const opp = el("div", "mu-side");
    for (const o of spec.opponents) {
      opp.appendChild(champChip(o, !spec.hasLane, winRates[o.id]));
    }
    container.appendChild(opp);
  }

  return { resolve, key, renderBanner };
})();

// Klassisches Skript (gemeinsamer Scope, kein Modul-System, siehe storage.js):
// LiveMatchup als Top-Level-Global für main.js bereitgestellt.
