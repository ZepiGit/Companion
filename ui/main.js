// Hauptfenster: lauscht auf Backend-Events, Build-Import, Gold-Anzeige.
// Item-/Gold-Logik liegt in shared.js (LolData), geteilt mit dem Overlay.

/**
 * @typedef {import('./tauri-types').invoke} TauriInvoke
 * @typedef {import('./tauri-types').listen} TauriListen
 */

/** @type {import('@tauri-apps/api/event').listen} */
const { listen } = window.__TAURI__.event;
/** @type {import('@tauri-apps/api/core').invoke} */
const { invoke } = window.__TAURI__.core;

// $, el, imgEl, pct, fmtTime, timeAgo, skillMatrix, fullSkillOrder: dom.js
// Log-Element für das Dashboard (optional)
const logEl = $("log");
// log() ist jetzt global in dom.js definiert und wird von allen Fenstern geteilt

// ---- Update-Hinweis ------------------------------------------------------
// Dezenter Badge im Header, sobald das Backend (check_update) ein neueres
// GitHub-Release meldet. Klick öffnet die Release-Seite im Standardbrowser.
let updateInfo = null; // { current, latest, url } bei verfügbarem Update

function applyUpdateBadge() {
  const b = $("update-badge");
  if (!updateInfo) {
    b.hidden = true;
    return;
  }
  b.textContent = I18N.t("update.available").replace("{v}", "v" + updateInfo.latest);
  // Liegt ein fertiges Windows-Artefakt bereit (assetUrl aus der Release-API),
  // sagt der Tooltip das — der Klick öffnet weiterhin die Release-Seite. Ein
  // echter In-App-Updater (Signaturen, latest.json) ist bewusst nicht Teil
  // dieser Phase; siehe README (Distribution).
  b.title = updateInfo.assetUrl
    ? I18N.t("update.tooltipInstaller")
    : I18N.t("update.tooltip");
  b.hidden = false;
}

$("update-badge").addEventListener("click", () => {
  if (updateInfo?.url) {
    invoke("open_release", { url: updateInfo.url }).catch((e) => log(`Update-Link: ${e}`));
  }
});

// ---- Vollbild-Hinweis -----------------------------------------------------
// Backend erkennt pragmatisch "echtes exklusives Vollbild" (FSO aus): Overlay
// liegt trotz Reassert nicht über dem Spielfenster in der Z-Reihenfolge. Dann
// einmalig pro Partie ein dezenter Hinweis-Badge, klicken blendet ihn aus.
let overlayHintShown = false; // true, solange der Vollbild-Hinweis-Badge steht
let fullscreenModalShown = false; // Verhindert mehrfaches Aufploppen in einer Session

function applyOverlayHintBadge() {
  const b = $("overlay-hint-badge");
  if (!overlayHintShown) {
    b.hidden = true;
    return;
  }
  b.textContent = I18N.t("overlay.hintBadge");
  b.title = I18N.t("overlay.hintTooltip");
  b.hidden = false;
}

listen("overlay-hint", (e) => {
  if (e.payload?.kind === "exclusive_fullscreen") {
    overlayHintShown = true;
    applyOverlayHintBadge();
    renderOverlayPreflight(); // Vollbild-Zeile der Preflight-Checkliste aktualisieren
    log(I18N.t("overlay.hintTooltip"));
    
    // Neues Feature: Prominentes Modal anzeigen
    if (!fullscreenModalShown) {
      const modal = $("fullscreen-warning-modal");
      if (modal) {
        modal.hidden = false;
        fullscreenModalShown = true;
      }
    }
  }
});

$("overlay-hint-badge").addEventListener("click", () => {
  overlayHintShown = false;
  applyOverlayHintBadge();
  renderOverlayPreflight();
  
  // Wenn der Badge geklickt wird, zeigen wir das Modal nochmals an zur Klärung
  const modal = $("fullscreen-warning-modal");
  if (modal) {
    modal.hidden = false;
  }
});

// Event Listener für Modal Close Button
const closeFullscreenModalBtn = $("close-fullscreen-warning");
if (closeFullscreenModalBtn) {
  closeFullscreenModalBtn.addEventListener("click", () => {
    $("fullscreen-warning-modal").hidden = true;
  });
}

// Auch Klick auf den Hintergrund schließt das Modal
const fullscreenModal = $("fullscreen-warning-modal");
if (fullscreenModal) {
  fullscreenModal.addEventListener("click", (e) => {
    if (e.target === fullscreenModal) {
      fullscreenModal.hidden = true;
    }
  });
}
function checkForUpdate() {
  invoke("check_update")
    .then((upd) => {
      if (!upd || !upd.latest) return;
      updateInfo = upd;
      applyUpdateBadge();
      log(`Update verfügbar: v${upd.latest} (installiert v${upd.current}).`);
    })
    .catch(() => {}); // best-effort: offline/Rate-Limit ⇒ kein Hinweis
}

// Champion-Banner: aktuell erkannter Champion + Rolle/Phase + Live-Matchup.
// Statt eines rohen Picks zeigt die zweite Zeile nur dann eine valide Rolle
// bzw. eine lokalisierte Phase — niemals den rohen Zustand "None".
let bannerChamp = null; // { id, name } — aus Champ-Select gesetzt
let lastPhase = ""; // roher gameflow-Phase-String (für die 2. Banner-Zeile)

// Gültige Summoner's-Rift-Rollen (Server-Form wie in lastLive/live.position).
const SR_ROLES = new Set(["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"]);

// Phase-Whitelist: nur diese werden (lokalisiert) als 2. Banner-Zeile gezeigt,
// alles andere (Lobby, None, …) bleibt ausgeblendet, statt rohen Text zu zeigen.
const BANNER_PHASE_KEYS = { ChampSelect: "banner.phase.ChampSelect", InProgress: "banner.phase.InProgress", GameComplete: "banner.phase.GameComplete" };

// Champion-Id (falls bekannt) fürs Banner-Icon zurückgeben — nutzt die gleiche
// Auflösung wie die Live-Matchup-Logik (LolData.champId auf den Live-Namen).
function liveChampId() {
  if (!lastLive?.inGame || !lastLive?.champion) return null;
  return LolData.champId(lastLive.champion);
}

// Zweite Banner-Zeile + Icon bestimmen. Rolle hat Vorrang vor Phase; eine
// unbekannte/leere Rolle blendet die Zeile aus (statt "None" zu zeigen).
function applyBannerSecondLine(champId) {
  const phase = $("phase");
  let line = "";
  const role = activeMatchContext?.mode === "RIFT" ? activeMatchContext.role || lastLiveRec?.position || "" : "";
  if (lastLive?.inGame) {
    const mode = activeMatchContext?.mode || LolData.normalizeContext(lastLive).mode;
    const map = I18N.t(({RIFT:"map.rift",ARAM:"map.aram",MAYHEM:"map.aram",ARENA:"map.arena"})[mode] || "queue.unknown");
    line = map + " · " + fmtTime(lastLive.gameTime || 0);
  } else if (role) {
    const roleKey = { TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", ADC: "pos.adc", SUPPORT: "pos.sup" }[role];
    line = roleKey ? I18N.t(roleKey) : role;
  } else if (lastPhase && BANNER_PHASE_KEYS[lastPhase]) {
    line = I18N.t(BANNER_PHASE_KEYS[lastPhase]) || lastPhase;
  } else {
    // Handoff §2 Mode-Matrix: außerhalb von Spiel/Rolle/Phase zeigt die Zeile
    // das Map-Label des gewählten Modus (Chip-getrieben statt nur live).
    const mode = typeof currentMode === "function" ? currentMode() : "rift";
    line = mode === "aram" || mode === "mayhem"
      ? "Howling Abyss"
      : mode === "arena"
        ? "Rings of Wrath"
        : "Summoner's Rift";
  }
  if (line) {
    phase.textContent = line;
    phase.hidden = false;
  } else {
    phase.textContent = "";
    phase.hidden = true;
  }
  const icon = $("banner-icon");
  const setIcon = () => {
    const url = champId ? LolData.champIconUrl(champId) : null;
    setImgSrc(icon, url);
  };
  if (LolData.champs) setIcon();
  else LolData.loadMeta().then(setIcon).catch(() => {});
}

// Champion für die Banner-erste-Zeile nach der Fallback-Kette auflösen:
// Live-Spiel → Champ-Select → zuletzt gewählt → zuletzt gespielt (eigenes Profil).
function resolveBannerChampion() {
  if (lastLive?.inGame && lastLive?.champion) {
    const id = liveChampId();
    if (id != null) return { id, name: LolData.champs?.[id]?.name || lastLive.champion };
  }
  if (activeMatchContext) {
    const id = activeMatchContext.championId;
    return id ? { id, name: LolData.champs?.[id]?.name || lastDraftSnapshot?.name || "" } : null;
  }
  if (bannerChamp) return bannerChamp;
  const last = getLastChamp();
  if (last?.id) return last;
  const recent = displayedProfileData?.matches?.[0]?.championId;
  if (recent != null) return { id: recent, name: LolData.champs?.[recent]?.name || "" };
  return null;
}

// Banner komplett auffrischen: Champion-Name, Rolle/Phase, Icon + Matchup-Block.
function refreshBannerChampion() {
  const c = resolveBannerChampion();
  $("champ").textContent = c?.name || I18N.t("banner.noPick");
  applyBannerSecondLine(c?.id ?? null);
  refreshBannerMatchup();
}

// Kompaktes Live-Matchup im Banner rendern (eigene Auswahl [+ Partner] VS
// Gegner). Ohne Gegner → Block verbergen (kein dauerhaft leeres "ENEMIES –").
function refreshBannerMatchup() {
  const host = $("banner-matchup");
  if (!host) return;
  let spec = null;
  if (lastLive?.inGame && Array.isArray(lastLive.players)) {
    spec = LiveMatchup.resolve(lastLive, (n) => LolData.champId(n));
  } else if (lastEnemies.length) {
    const ownId = resolveBannerChampion()?.id;
    if (ownId != null) {
      // Champ-Select liefert assignedPosition separat. Nur ein eindeutiger
      // Lane-Gegner darf die kompakte „Mid vs Zed“-Zeile ersetzen; Bot-Duos
      // und unklare Modi behalten bewusst die vollständigen VS-Chips.
      const lanePosition = {
        MID: "MIDDLE", ADC: "BOTTOM", SUPPORT: "UTILITY",
      }[recPos] || recPos;
      const laneOpponents = SR_ROLES.has(recPos)
        ? lastEnemyPositions
            .filter((entry) => String(entry.position || "").toUpperCase() === lanePosition)
            .map((entry) => ({ id: Number(entry.championId), role: recPos }))
            .filter((entry) => entry.id)
        : [];
      const hasLane = laneOpponents.length === 1;
      spec = {
        ownId,
        role: hasLane ? recPos : "",
        hasLane,
        allies: [{ id: ownId, role: hasLane ? recPos : "" }],
        opponents: hasLane
          ? laneOpponents
          : lastEnemies.map((entry) => ({ id: Number(entry.championId), role: "" })).filter((entry) => entry.id),
      };
    }
  }
  // Handoff §1 Kontextleiste: bei genau einem Lane-Gegner "· Mid vs Zed" als
  // Muted-Text neben dem Namen statt der VS-Chips; Mehr-Gegner-Fälle (ARAM,
  // fehlende Lane-Info) behalten die Chip-Darstellung.
  const vsEl = $("champ-vs");
  const lane = spec?.hasLane && spec.opponents.length === 1 ? spec.opponents[0] : null;
  const oppName = lane ? (LolData.champs?.[lane.id]?.name || "") : "";
  if (vsEl) {
    if (oppName) {
      const roleLbl = spec.role ? (I18N.t("pos." + spec.role.toLowerCase()) || spec.role) : "";
      vsEl.textContent = "· " + (roleLbl ? roleLbl + " " : "") + (I18N.t("banner.vs") || "vs") + " " + oppName;
      vsEl.hidden = false;
    } else {
      vsEl.textContent = "";
      vsEl.hidden = true;
    }
  }
  if (!spec || oppName) { LiveMatchup.renderBanner(host, null, {}); return; }
  const scoped = lastSyn ? scopedMatchupData(lastSyn) : null;
  const wr = {};
  for (const c of scoped?.counters || []) wr[Number(c.championId)] = c.winRate;
  LiveMatchup.renderBanner(host, spec, wr);
}

// Champ-Select hat einen Pick gemeldet — Banner aktualisieren (setzt bannerChamp).
function updateBanner(championId, name) {
  if (championId) bannerChamp = { id: championId, name };
  refreshBannerChampion();
}
// Der Header zeigt den tatsächlich geladenen Patch statt der neuesten
// Manifest-Version; Data-Dragon behält intern die dreiteilige Assetversion.
function refreshPatchPill() {
  const pill = $("patch-pill");
  if (!pill) return;
  const version = LolData.itemVersion || LolData.metaVersion || LolData.version;
  const patch = /^\d+\.\d+/.exec(version || "")?.[0];
  if (patch) {
    pill.textContent = I18N.t("version.patch").replace("{version}", patch);
    pill.title = I18N.t("version.patchHint");
    pill.hidden = false;
  } else {
    pill.hidden = true;
  }
}

// Champion-Icons in statischem Markup nachziehen.
// Die Konzept-Views (Tier Lists, Quick Compare, Dashboard, Deep-Dive) schreiben
// ihre Icons als `data-champ-icon="<championId>"` statt als feste URL: Data
// Dragon ist der EINZIGE in der CSP erlaubte Bild-Host (img-src), und dessen
// URL braucht den Champion-Slug aus der geladenen Meta — die beim Parsen des
// HTML noch nicht da ist. Ohne Meta bleibt das <img> ohne src, also leer statt
// als kaputtes Platzhalter-Icon.
function hydrateChampIcons(root = document) {
  const imgs = Array.from(root.querySelectorAll("img[data-champ-icon]"));
  if (!imgs.length) return;
  const fill = () => {
    for (const img of imgs) {
      const url = LolData.champIconUrl(Number(img.dataset.champIcon));
      setImgSrc(img, url);
    }
  };
  if (LolData.champs) fill();
  else LolData.loadMeta().then(fill).catch(() => {});
}

listen("status", (e) => {
  const { source, state } = e.payload;
  if (source === "lcu") {
    const connected = state === "connected";
    $("badge-lcu").classList.toggle("on", connected);
    // Verbindung und Identität sind unabhängig: lokale Profile überleben Logout.
    profileClientConnected = connected;
    if (!connected) {
      resetProfileTab();
      // Client getrennt → Profil-basierte Schnellauswahl degradiert (nur
      // Favoriten + zuletzt gewählt bleiben).
      profileForQuickPick = null;
      refreshQuickPick();
    }
  }
  log(`${source}: ${state}`);
});

// Spielsprache vom Backend (LCU region-locale) — Item-DB ggf. neu laden
listen("locale", (e) => {
  lastMatchupSig = null; // Sprachwechsel erzwingt Neu-Rendern der Labels
  const loc = e.payload.locale;
  log(`Spielsprache: ${loc}`);
  LolData.setLocale(
    loc,
    (ver, count) => {
      log(`Item-DB neu geladen (${LolData.localeFile}, Patch ${ver}, ${count} Items)`);
      renderManager();
      refreshPatchPill();
    },
    (err) => log(`Item-DB fehlgeschlagen: ${err}. Erneuter Versuch nach der begrenzten Rückwartezeit.`)
  );
});

listen("gameflow", (e) => {
  const previousPhase = lastPhase;
  lastPhase = String(e.payload.phase ?? "");
  if (lastPhase === "ChampSelect" && previousPhase !== "ChampSelect") {
    lastAugmentPicks = null; lastObservedGameId = null; liveAugmentSeq++;
    setDashboardCardRuntimeVisible("live-mayhem", false);
  }
  window.LoLPet?.setMatchActive(["GameStart", "InProgress", "Reconnect"].includes(lastPhase));
  log(`gameflow: ${lastPhase}`);
  refreshBannerChampion();
  // Draft-Board ist phasengebunden: nur in ChampSelect sichtbar.
  if (lastPhase !== "ChampSelect") clearDraftBoard();
  if (!["ChampSelect", "GameStart", "InProgress", "Reconnect"].includes(lastPhase)) {
    activeMatchContext = null; liveRecSeq++; liveRecKey = "";
    clearLiveRecommendations();
    liveAugmentSeq++;
  }
  syncDraftBoardVisibility();
});

// LCU-assignedPosition ("top", "utility", …) → kanonische Lane
function mapAssignedPos(p) {
  const role = LolData.normalizeRole(p);
  return ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"].includes(role) ? role : null;
}

listen("champ-select", (e) => {
  const p = e.payload;
  // Jeder LCU-Snapshot (Pick, Hover, Ban, Timer) läuft in Reihenfolge; ein
  // älterer Snapshot darf einen neueren nie überschreiben.
  if (Number.isFinite(p.seq)) {
    if (p.seq <= draftSeq) return;
    draftSeq = p.seq;
  }
  if (p.active === false) {
    activeMatchContext = null;
    liveRecKey = ""; liveRecSeq++;
    clearLiveRecommendations();
    lastAugmentPicks = null; lastObservedGameId = null; liveAugmentSeq++;
  } else {
    updateMatchContext(p);
  }
  renderDraftBoard(p);
  // Teure Analysen (Empfehlung, Intel, Scout, Advisor) nur, wenn sich ihre
  // Eingaben ändern — nicht bei jedem Timer-Tick oder fremden Hover.
  const analysisKey = p.active === false ? "ended" : [
    p.championId || 0, p.position || "", p.mode || "",
    (p.allies || []).map((x) => x.championId).join(","),
    (p.enemies || []).map((x) => x.championId).join(","),
    (p.enemyPositions || []).map((x) => `${x.championId}:${x.position}`).join(","),
  ].join("|");
  if (analysisKey === draftAnalysisKey) return;
  draftAnalysisKey = analysisKey;
  if (p.championId) {
    updateBanner(p.championId, p.name);
    LolData.setCurrentChamp({ id: p.championId, name: p.name });
    updateMatchContext(p);
    log(`champ-select: ${p.name} (${p.championId})`);
    switchTab("live"); // Live-Tab ist die In-Game-Hauptansicht (Spec #4)
  }
  lastEnemies = (p.enemies || []).filter((x) => x.championId);
  if (lastEnemies.length) log(`Gegner: ${lastEnemies.map((x) => x.name).join(", ")}`);
  // R1: Lane-Zuordnung der Gegner (theirTeam.assignedPosition) — damit steht
  // das gegnerische Bot-Duo schon vor Spielstart fest, nicht erst in-game.
  lastEnemyPositions = p.enemyPositions || [];
  lastDraftPosition = String(p.position || "");
  const csEnemyDuo = LolData.deriveBotDuo(lastEnemyPositions);
  if (csEnemyDuo) {
    log(`Gegner-Botlane: ${csEnemyDuo.carry.name} + ${csEnemyDuo.support.name}`);
  }
  // Banner-Matchup-Block mit den neuen Gegnern auffrischen (verbirgt sich
  // selbst, wenn keine Gegner bekannt — statt des früheren leeren "ENEMIES –").
  if (p.championId) refreshBannerChampion(); else refreshBannerMatchup();
  // Draft-Board: Lane-Matchup + Gegner-Leiste mit den (neuen) Gegnern
  // auffrischen. lastSyn wurde in loadRecommendations gerade geleert, die
  // Winrates des VORIGEN Champions können hier also nicht mehr durchrutschen.
  renderDraftMatchups();
  // Draft-Intel (heuristisch) nur bei eigenem Pick laden — jetzt, da recSeq
  // (via loadRecommendations oben) und lastEnemies aktuell sind. Re-feuert das
  // Event bei Pick-Änderungen, wird die Sektion neu geladen (seq-gekoppelt).
  // `allies` kann im alten Event-Payload fehlen → dann [] (Team-Spalte fällt weg).
  if (p.championId) {
    const allyIds = (p.allies || []).map((x) => Number(x.championId)).filter(Boolean);
    const enemyIds = lastEnemies.map((x) => Number(x.championId)).filter(Boolean);
    loadDraftIntel(p.championId, allyIds, enemyIds, p.position);
    loadLobbyScout(p.allies || []);
  } else {
    // Pick zurückgenommen/noch offen: keine Analyse eines fremden Picks stehen lassen.
    clearDraftIntel();
    clearLobbyScout();
  }
  // Pick-Advisor (Phase 4): NUR vor dem eigenen Pick mit bekannten Gegnern —
  // sobald der Pick steht, übernimmt die normale Empfehlung die Bühne.
  if (!p.championId && lastEnemies.length) {
    loadPickSuggestions(p.position);
  } else {
    hidePickAdvisor();
  }
  syncDraftBoardVisibility();
});

// ---- Draft-Board (P1-Slice 1) ----------------------------------------------
// EINE Champ-Select-Fläche im Live-Tab (#live-draft). Sichtbar nur, solange
// die Gameflow-Phase ChampSelect ist und kein Spiel läuft — in-game übernimmt
// das Live-Board (Next buy, Runen, Skills), das Draft-Board verschwindet. Die
// Blöcke darin blenden sich ohne Daten selbst aus; das Board zeigt sich, sobald
// mindestens ein Block Inhalt hat. Nie leere Platzhalter, nie erfundene Werte.
const DRAFT_BLOCK_IDS = [
  "draft-waiting", "draft-pick-card", "draft-their-team", "draft-my-team", "draft-bans", "draft-spells",
  "sec-pick-advisor", "draft-lane", "draft-enemies-wrap", "draft-comp",
  "draft-trinket", "draft-level-plan", "sec-lobby-scout",
];
let lastDraftPosition = ""; // assignedPosition aus dem champ-select-Event (LCU-Schreibweise)

// ---- Live-Draft (Gameflow-Referenz): Teams, Bans, Timer, Pick-Karte --------
// Liest ausschließlich den LCU-Snapshot (myTeam/theirTeam/actions/bans/timer)
// und rendert ihn synchron — jeder Pick, Hover und Ban im Client erscheint
// mit dem nächsten Event. Unbekannte Slots bleiben ehrlich unbekannt; die
// Uhr läuft lokal weiter, damit sie zwischen zwei Snapshots nicht einfriert.
let draftSeq = -1;
let draftAnalysisKey = null;
let draftTimerHandle = 0;
let draftTimerDeadline = 0;
let lastDraftSnapshot = null;

function draftChampionOf(p) {
  for (const key of ["championId", "championPickIntent", "championIdHovered"]) {
    const id = Number(p?.[key]);
    if (id > 0) return { id, intent: key !== "championId" };
  }
  return { id: 0, intent: false };
}

function draftPickAction(actions, cellId) {
  return actions.find((a) => a.type === "pick" && Number(a.actorCellId) === Number(cellId)) || null;
}

// locked = Pick bestätigt, locking = eigene Pick-Aktion läuft, hovering = Absicht.
function draftPickState(p, actions) {
  const { id, intent } = draftChampionOf(p);
  if (!id) return { id, state: "" };
  const action = draftPickAction(actions, p.cellId);
  if (!intent || action?.completed) return { id, state: "locked" };
  return { id, state: action?.isInProgress ? "locking" : "hovering" };
}

function draftSquare(id, { state = "", key = false, unknown = false } = {}) {
  const square = el("div", "draft-champ-square");
  if (id > 0) {
    const champ = LolData.champById(id);
    square.appendChild(imgEl(LolData.champIconUrl(id), "", champ?.name || `#${id}`));
    square.title = champ?.name || `#${id}`;
    if (state && state !== "locked") square.classList.add("hovered");
    if (key) square.classList.add("key");
    if (state) square.appendChild(el("span", `draft-square-state ${state}`, I18N.t(`draft.state.${state}`)));
  } else {
    square.classList.add(unknown ? "unknown" : "empty");
    square.textContent = unknown ? "?" : "–";
    square.setAttribute("aria-label", I18N.t(unknown ? "draft.slot.unknown" : "draft.slot.empty"));
  }
  return square;
}

function draftTeamCell(p, actions, mine) {
  const cell = el("div", "draft-team-cell" + (p.isLocal ? " is-local" : ""));
  const { id, state } = draftPickState(p, actions);
  cell.appendChild(draftSquare(id, { state, key: p.isLocal && id > 0, unknown: !id && !mine }));
  const line = el("div", "draft-team-cell-name" + (id ? "" : " unknown"));
  const roleKey = { TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", ADC: "pos.adc", SUPPORT: "pos.sup" }[
    mapAssignedPos(p.assignedPosition || p.selectedPosition)
  ];
  if (roleKey) line.appendChild(el("span", "draft-lane-role", I18N.t(roleKey)));
  line.appendChild(el("span", "draft-team-champ-name" + (id ? "" : " unknown"),
    id ? (LolData.champById(id)?.name || `#${id}`) : I18N.t(mine ? "draft.slot.empty" : "draft.slot.unknown")));
  cell.appendChild(line);
  const summoner = p.isLocal ? I18N.t("draft.you") : (p.gameName || p.name || "");
  if (summoner) {
    const who = el("div", "draft-team-summoner", summoner);
    who.title = summoner;
    cell.appendChild(who);
  }
  return cell;
}

function renderDraftTeam(hostId, gridId, team, actions, mine) {
  const host = $(hostId);
  const grid = $(gridId);
  if (!host || !grid) return;
  grid.replaceChildren(...team.slice().sort((a, b) => Number(a.slot) - Number(b.slot)).map((p) => draftTeamCell(p, actions, mine)));
  host.hidden = team.length === 0;
}

function renderDraftBans(bans) {
  const host = $("draft-bans");
  if (!host) return;
  const ids = (list) => (Array.isArray(list) ? list : []).map(Number).filter((id) => id > 0);
  const mine = ids(bans?.myTeamBans);
  const theirs = ids(bans?.theirTeamBans);
  for (const [rowId, list] of [["draft-bans-mine", mine], ["draft-bans-theirs", theirs]]) {
    const row = $(rowId);
    if (!row) continue;
    row.querySelectorAll(".draft-champ-square").forEach((node) => node.remove());
    for (const id of list) row.appendChild(draftSquare(id));
    row.hidden = list.length === 0;
  }
  host.hidden = !mine.length && !theirs.length;
}

function stopDraftTimer() {
  clearInterval(draftTimerHandle);
  draftTimerHandle = 0;
  const host = $("draft-timer");
  if (host) host.hidden = true;
}

function draftTimerTick() {
  // Hintergrund-Tabs zahlen keinen Tick: die Deadline bleibt absolut
  // (Date.now()-Vergleich), die Rückkehr in den Live-Tab holt den Stand nach.
  if (!liveTabVisible()) return;
  const host = $("draft-timer");
  const clock = host?.querySelector(".draft-timer-clock");
  if (!clock) return stopDraftTimer();
  const left = Math.max(0, Math.round((draftTimerDeadline - Date.now()) / 1000));
  clock.textContent = left >= 60 ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` : String(left);
  clock.classList.toggle("low", left <= 10);
}

function renderDraftTimer(timer) {
  const host = $("draft-timer");
  if (!host) return;
  const ms = Number(timer?.adjustedTimeLeftInPhase);
  if (!timer?.phase || timer.isFinished || !Number.isFinite(ms)) return stopDraftTimer();
  const phaseKey = `draft.timer.${String(timer.phase).toLowerCase()}`;
  host.replaceChildren(
    el("span", "draft-timer-phase", I18N.DICT[phaseKey] ? I18N.t(phaseKey) : String(timer.phase)),
    el("span", "draft-timer-clock", ""),
  );
  host.hidden = false;
  draftTimerDeadline = Date.now() + ms;
  draftTimerTick();
  clearInterval(draftTimerHandle);
  draftTimerHandle = setInterval(draftTimerTick, 1000);
}

function renderDraftSpells(me) {
  const host = $("draft-spells");
  if (!host) return;
  const ids = [me?.spell1Id, me?.spell2Id].map(Number).filter((id) => id > 0);
  host.replaceChildren();
  if (!ids.length) { host.hidden = true; return; }
  host.appendChild(el("span", "draft-spells-hint", I18N.t("rec.spells")));
  for (const id of ids) {
    const spell = LolData.spells?.[id];
    host.appendChild(imgEl(LolData.spellIconUrl(id), "draft-spell-icon", spell?.name || `#${id}`));
  }
  host.hidden = false;
}

// Dominante Pick-Karte: eigener Pick (bestätigt oder beabsichtigt), eine
// abweichende Absicht gedimmt daneben, Winrate gegen den Lane-Gegner sobald
// die Matchup-Daten des eigenen Champions da sind.
function renderDraftPickCard(me, actions) {
  const card = $("draft-pick-card");
  const row = $("draft-pick-square-row");
  if (!card || !row) return;
  const { id, state } = me ? draftPickState(me, actions) : { id: 0, state: "" };
  if (!id) { card.hidden = true; return; }
  row.replaceChildren(draftSquare(id, { state, key: true }));
  const intent = Number(me.championPickIntent) || Number(me.championIdHovered) || 0;
  if (state === "locked" && intent > 0 && intent !== id) row.appendChild(draftSquare(intent, { state: "hovering" }));
  const champ = LolData.champById(id);
  const roleKey = { TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", ADC: "pos.adc", SUPPORT: "pos.sup" }[
    mapAssignedPos(me.assignedPosition || me.selectedPosition)
  ];
  $("draft-pick-sub").textContent = [champ?.name || `#${id}`, roleKey ? I18N.t(roleKey) : "", I18N.t(`draft.state.${state}`)]
    .filter(Boolean).join(" · ");
  const wr = $("draft-pick-wr");
  const activeRole = activeMatchContext?.mode === "RIFT" ? activeMatchContext.role || lastLiveRec?.position : null;
  const opponents = LolData.laneOpponents(LolData.normalizeRole(activeRole), lastEnemyPositions);
  const rates = activeMatchContext?.championId === id ? LolData.matchupWinRates(lastLiveSyn, activeRole) : {};
  const opp = opponents.find((o) => Number.isFinite(rates[o.championId]?.winRate));
  if (opp) {
    $("draft-pick-wr-value").textContent = pct(rates[opp.championId].winRate);
    $("draft-pick-wr-value").className = "draft-pick-wr-value " + (rates[opp.championId].winRate >= 0.5 ? "good" : "bad");
    $("draft-pick-wr-sub").textContent = LolData.champById(opp.championId)?.name || opp.name || "";
    wr.hidden = false;
  } else {
    wr.hidden = true;
  }
  card.hidden = false;
}

function clearDraftBoard() {
  lastDraftSnapshot = null;
  stopDraftTimer();
  for (const id of ["draft-waiting", "draft-pick-card", "draft-their-team", "draft-my-team", "draft-bans", "draft-spells"]) {
    const node = $(id);
    if (node) node.hidden = true;
  }
  for (const id of ["draft-their-team-grid", "draft-my-team-grid", "draft-pick-square-row", "draft-spells"]) $(id)?.replaceChildren();
}

function renderDraftBoard(p) {
  if (!p || p.active === false || !Array.isArray(p.myTeam)) return clearDraftBoard();
  lastDraftSnapshot = p;
  const actions = Array.isArray(p.actions) ? p.actions : [];
  const myTeam = p.myTeam;
  const theirTeam = Array.isArray(p.theirTeam) ? p.theirTeam : [];
  const me = myTeam.find((x) => x.isLocal) || null;
  const known = [...myTeam, ...theirTeam].some((x) => draftChampionOf(x).id > 0)
    || (p.bans?.myTeamBans || []).length || (p.bans?.theirTeamBans || []).length;
  const waiting = $("draft-waiting");
  if (waiting) {
    waiting.textContent = I18N.t("draft.waiting");
    waiting.hidden = !!known;
  }
  renderDraftPickCard(me, actions);
  renderDraftTeam("draft-their-team", "draft-their-team-grid", known ? theirTeam : [], actions, false);
  renderDraftTeam("draft-my-team", "draft-my-team-grid", known ? myTeam : [], actions, true);
  renderDraftBans(p.bans);
  renderDraftSpells(me);
  renderDraftTimer(p.timer);
  syncDraftBoardVisibility();
}

function draftPhaseActive() {
  return lastPhase === "ChampSelect" && !lastLive?.inGame;
}

function syncDraftBoardVisibility() {
  const board = $("live-draft");
  if (!board) return;
  const shown = (id) => {
    const block = $(id);
    return !!block && !block.hidden;
  };
  // Rechte Analyse-Spalte nur, wenn Trinket oder Level-Plan Inhalt haben —
  // sonst nimmt der Team-Comp-Block die volle Breite (CSS :has).
  const laneCol = $("draft-lane-plan-col");
  if (laneCol) laneCol.hidden = !(shown("draft-trinket") || shown("draft-level-plan"));
  const hasContent = DRAFT_BLOCK_IDS.some(shown);
  board.hidden = !(draftPhaseActive() && hasContent);
  // Der „Keine Partie"-Hinweis konkurriert nicht mit dem Draft-Board.
  const empty = $("live-empty");
  if (empty && !board.hidden) empty.hidden = true;
}

// Board-Tag: Datenkontext der op.gg-Winrates („Mid · Emerald+"), analog zum
// Matchup-Karten-Tag. Ohne Lane (ARAM/Arena/AUTO) nur der Rang.
function draftBoardTag() {
  const roleKey = {
    TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", ADC: "pos.adc", SUPPORT: "pos.sup",
  }[activeMatchContext?.mode === "RIFT" ? activeMatchContext.role || lastLiveRec?.position : null];
  const tier = lastLiveSyn?.context?.tier || activeMatchContext?.tier || recTier();
  const rankOption = RANK_OPTIONS.find((option) => option.value === tier);
  return [roleKey ? I18N.t(roleKey) : "", rankOption ? rankOption.label() : tier]
    .filter(Boolean).join(" · ");
}

// Winrate-Zelle eines Gegners: op.gg-WR + Spiele, ohne Eintrag „–" (nie
// erfinden). Dieselbe good/bad-Semantik wie die Matchup-Karte.
function draftWrCell(entry) {
  const cell = el("span", "draft-wr");
  if (entry && Number.isFinite(entry.winRate)) {
    cell.classList.add(entry.winRate >= 0.5 ? "good" : "bad");
    cell.appendChild(el("strong", "draft-wr-pct", pct(entry.winRate)));
    if (entry.games) {
      cell.appendChild(
        el("span", "draft-wr-games", entry.games.toLocaleString(I18N.getLang()) + " " + I18N.t("stat.games"))
      );
    }
  } else {
    cell.classList.add("na");
    cell.appendChild(el("strong", "draft-wr-pct", "–"));
  }
  return cell;
}

// Heuristik-Verdikt (draft_intel) für einen Gegner: Chip + Early/Late-Pfeile
// nur bei echtem Signal (±1). Kein Intel → leer (Aufrufer lässt es weg).
function draftVerdictCell(m) {
  if (!m) return null;
  const wrap = el("span", "draft-verdict");
  const vk = "draft.verdict." + m.verdict;
  const chip = el("span", "verdict-chip " + LolData.matchupVerdictClass(m.verdict), I18N.DICT[vk] ? I18N.t(vk) : m.verdict);
  chip.title = I18N.t("draft.heuristic");
  wrap.appendChild(chip);
  for (const [labelKey, val] of [["draft.early", m.early], ["draft.late", m.late]]) {
    if (val === 1 || val === -1) {
      wrap.appendChild(el("span", "draft-phase " + (val > 0 ? "up" : "down"), `${I18N.t(labelKey)} ${val > 0 ? "▲" : "▼"}`));
    }
  }
  return wrap;
}

function draftChampSide(id, name, role) {
  const side = el("div", "draft-lane-side");
  side.appendChild(imgEl(LolData.champIconUrl(id), "draft-lane-icon", name));
  const copy = el("div", "draft-lane-copy");
  copy.appendChild(el("strong", "draft-lane-name", name));
  const roleKey = { TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", ADC: "pos.adc", SUPPORT: "pos.sup" }[role];
  if (roleKey) copy.appendChild(el("span", "draft-lane-role", I18N.t(roleKey)));
  side.appendChild(copy);
  return side;
}

// Lane-Matchup + Gegner-Leiste aus dem aktuellen Zustand rendern. Idempotent:
// liest nur bereits committete Daten (lastEnemies/lastEnemyPositions vom
// champ-select-Event, lastSyn nach recSeq-Guard, lastDraftIntel nach
// recSeq-Guard) — deshalb braucht der Aufruf selbst keinen Seq-Guard.
function renderDraftMatchups() {
  const lane = $("draft-lane");
  const enemiesWrap = $("draft-enemies-wrap");
  const strip = $("draft-enemies");
  if (!lane || !enemiesWrap || !strip) return;
  const tag = $("draft-board-tag");
  if (tag) tag.textContent = draftBoardTag();

  // Champion-Meta (Data Dragon) ist beim Champ Select normalerweise längst da;
  // falls nicht, trägt der Event-Name die Zeile (Icon bleibt leer, nie kaputt).
  const ownId = activeMatchContext?.championId;
  const me = ownId ? (LolData.champById(ownId) || { name: bannerChamp?.name || `#${ownId}` }) : null;
  const activeRole = activeMatchContext?.mode === "RIFT" ? activeMatchContext.role || lastLiveRec?.position : null;
  const wr = me ? LolData.matchupWinRates(lastLiveSyn, activeRole) : {};
  const intelById = {};
  for (const m of lastDraftIntel?.matchups || []) intelById[Number(m.championId)] = m;

  // Lane-Zeile: eigener Pick vs. Lane-Gegner (Solo) bzw. Bot-Duo.
  lane.innerHTML = "";
  const myRole = LolData.normalizeRole(activeRole);
  const opponents = me ? LolData.laneOpponents(myRole, lastEnemyPositions) : [];
  if (me && opponents.length) {
    lane.appendChild(draftChampSide(ownId, me.name, myRole));
    lane.appendChild(el("span", "draft-lane-vs", I18N.t("banner.vs") || "vs"));
    for (const opp of opponents) {
      const champ = LolData.champById(opp.championId);
      const side = draftChampSide(opp.championId, champ?.name || opp.name || `#${opp.championId}`, opp.role);
      side.classList.add("opp");
      side.appendChild(draftWrCell(wr[opp.championId]));
      const verdict = draftVerdictCell(intelById[opp.championId]);
      if (verdict) side.appendChild(verdict);
      lane.appendChild(side);
    }
    lane.hidden = false;
  } else {
    lane.hidden = true;
  }

  // Gegner-Leiste: alle bekannten Picks, WR nur mit eigenem Pick + Daten.
  // Steht JEDER bekannte Gegner schon in der Lane-Zeile, wiederholt die
  // Leiste nur — dann bleibt sie aus (eine Entscheidung pro Blick).
  strip.innerHTML = "";
  let beyondLane = false;
  for (const e of lastEnemies) {
    const id = Number(e.championId);
    const champ = LolData.champById(id);
    const chip = el("div", "draft-enemy");
    if (opponents.some((opp) => opp.championId === id)) chip.classList.add("is-lane");
    else beyondLane = true;
    chip.appendChild(imgEl(LolData.champIconUrl(id), "draft-enemy-icon", champ?.name || e.name || ""));
    chip.appendChild(el("span", "draft-enemy-name", champ?.name || e.name || `#${id}`));
    if (me) chip.appendChild(draftWrCell(wr[id]));
    strip.appendChild(chip);
  }
  enemiesWrap.hidden = !beyondLane;
  // Winrate der Pick-Karte hängt an denselben Matchup-Daten.
  if (lastDraftSnapshot) renderDraftPickCard(lastDraftSnapshot.myTeam.find((x) => x.isLocal) || null, lastDraftSnapshot.actions || []);
  syncDraftBoardVisibility();
}

// ---- Pick-Advisor (Phase 4) ------------------------------------------------
// „Wen soll ich picken?" vor dem eigenen Pick: eigener Pool (SQLite-Winrate) +
// Heuristik (draft_intel) + op.gg-Matchup-Konsens, kombiniert im Backend
// (pick_advisor.rs). Klick auf eine Zeile lädt den Champion in die Empfehlung.
let pickSeq = 0;
function hidePickAdvisor() {
  const sec = $("sec-pick-advisor");
  if (sec) sec.hidden = true;
  pickSeq++; // laufende Antworten entwerten
  syncDraftBoardVisibility();
}

async function loadPickSuggestions(rawPosition) {
  const seq = ++pickSeq;
  const sec = $("sec-pick-advisor");
  const list = $("pick-advisor-list");
  if (!sec || !list) return;
  sec.hidden = false;
  list.innerHTML = "";
  list.appendChild(stateCard("loading", "state.loading", "advisor.loading"));
  syncDraftBoardVisibility();
  try {
    const enemyIds = lastEnemies.map((x) => Number(x.championId)).filter(Boolean);
    const res = await invoke("get_pick_suggestions", {
      enemyIds,
      position: mapAssignedPos(rawPosition) || null,
      tier: recTier(),
      region: recRegion(),
    });
    if (seq !== pickSeq) return;
    renderPickAdvisor(res);
  } catch (e) {
    if (seq !== pickSeq) return;
    list.innerHTML = "";
    // Ohne Historie/Account still verschwinden — der Advisor ist ein Bonus,
    // nie eine Fehlerquelle im Champ Select.
    sec.hidden = true;
    syncDraftBoardVisibility();
    log(`Pick-Advisor: ${e}`);
  }
}

function renderPickAdvisor(res) {
  const sec = $("sec-pick-advisor");
  const list = $("pick-advisor-list");
  const suggestions = res?.suggestions || [];
  if (!suggestions.length) {
    sec.hidden = true;
    syncDraftBoardVisibility();
    return;
  }
  list.innerHTML = "";
  const max = Math.max(...suggestions.map((s) => Number(s.score) || 0), 0.001);
  for (const s of suggestions.slice(0, 5)) {
    const champ = LolData.champById(s.championId);
    const row = el("div", "pick-advisor-row");
    row.setAttribute("role", "button");
    row.tabIndex = 0;
    const activate = () => {
      const name = champ?.name || s.name || `#${s.championId}`;
      selectChampion(Number(s.championId), name);
      switchTab("recs");
    };
    row.addEventListener("click", activate);
    row.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); activate(); }
    });
    row.appendChild(imgEl(LolData.champIconUrl(s.championId), "champ-icon", champ?.name));
    row.appendChild(el("span", "pick-advisor-name", champ?.name || s.name || `#${s.championId}`));
    // Score-Balken relativ zum besten Vorschlag.
    const bar = el("span", "pick-advisor-bar");
    const fill = el("span", "pick-advisor-fill");
    fill.style.width = `${Math.round(((Number(s.score) || 0) / max) * 100)}%`;
    bar.appendChild(fill);
    row.appendChild(bar);
    // Metriken: eigene WR (mit Spielen), Meta-WR, Heuristik-Chip.
    if (s.ownWinRate != null && s.ownGames >= 3) {
      row.appendChild(el("span", "pick-advisor-stat", `${pct(s.ownWinRate)} · ${s.ownGames}`));
    } else {
      row.appendChild(el("span", "pick-advisor-stat na", `– · ${s.ownGames ?? 0}`));
    }
    if (s.metaWinRate != null) {
      row.appendChild(el("span", "pick-advisor-stat meta", pct(s.metaWinRate)));
    }
    const chipKind = s.heuristic === "FAVORED" ? "success" : s.heuristic === "UNFAVORED" ? "danger" : "heuristic";
    if (s.heuristic && s.heuristic !== "UNKNOWN") {
      row.appendChild(el("span", `state-chip state-chip--${chipKind}`, I18N.t(`advisor.${s.heuristic.toLowerCase()}`)));
    }
    list.appendChild(row);
  }
  sec.hidden = false;
  syncDraftBoardVisibility();
}

// ---- Teilnehmer-Detail-Helfer (Match-Timeline) -----------------------------
// Das Skill-Panel im Match-Detail (profile-view.js, appendSkillPanel) zieht
// die Timeline über diesen EINEN gecachten Fetch pro Spiel. Die früheren
// Renderer für Skill-Kette und Itemverlauf des Spieler-Details sind mit dem
// OpenDesign-Endstand entfallen (kompakte pd-Leiste, Contract V6).

// Match-Timeline pro Spiel cachen: EIN Fetch für alle Teilnehmer. Gespeichert
// wird das Promise, damit gleichzeitige Klicks nicht mehrfach anfragen.
const timelineCache = new Map(); // gameId → Promise<timeline|null>
function loadTimeline(gameId) {
  if (timelineCache.has(gameId)) return timelineCache.get(gameId);
  // RAM-Deckel (Cap 50, Insertion-Order-Eviction): ältester Eintrag weicht.
  if (timelineCache.size >= 50 && !timelineCache.has(gameId)) {
    const oldest = timelineCache.keys().next().value;
    if (oldest !== undefined) timelineCache.delete(oldest);
  }
  const promise = invoke("get_match_timeline", { gameId });
  // Fehlschlag entwertet den Cache-Eintrag → ein späterer Klick darf neu laden.
  promise.catch(() => timelineCache.delete(gameId));
  timelineCache.set(gameId, promise);
  return promise;
}

// V5-Timeline (Riot-Web-API, Phase 2) — gleiche Promise-Cache-Disziplin wie
// loadTimeline: EIN Fetch pro Spiel für alle Gold-Kurven/Kill-Events. Liefert
// null ohne Key/Cache (UI lässt das Panel dann weg — kein Fake).
const timelineV5Cache = new Map(); // gameId → Promise<v5timeline|null>
function loadTimelineV5(gameId) {
  if (timelineV5Cache.has(gameId)) return timelineV5Cache.get(gameId);
  // RAM-Deckel wie loadTimeline (Null-Caching bleibt — nur der Umfang).
  if (timelineV5Cache.size >= 50 && !timelineV5Cache.has(gameId)) {
    const oldest = timelineV5Cache.keys().next().value;
    if (oldest !== undefined) timelineV5Cache.delete(oldest);
  }
  const promise = invoke("get_match_v5_timeline", { gameId })
    .catch(() => null);
  timelineV5Cache.set(gameId, promise);
  return promise;
}

// Kompakte Zusammenfassung der geladenen Matches (op.gg-artig): Bilanz +
// Winrate, Ø-KDA über alle Matches und die Top-3 meistgespielten Champions.
function profileRecap(matches) {
  const sec = profileSection(I18N.t("profile.recap").replace("{n}", matches.length));
  const box = el("div", "profile-recap");

  let wins = 0, results = 0, kdaGames = 0, k = 0, d = 0, a = 0;
  // Jede Kennzahl verwendet ausschließlich vollständige, passende Beobachtungen.
  let cs = 0, durSec = 0;
  const byChamp = new Map(); // championId → { games, wins }
  for (const m of matches) {
    if (typeof m.win === "boolean") { results++; if (m.win) wins++; }
    if (profileKda(m) != null) { kdaGames++; k += m.kills; d += m.deaths; a += m.assists; }
    if (profileDurationMinutes(m.durationSec) != null && profileNumber(m.cs) != null && LolData.normalizeContext(m).mode !== "ARENA") {
      cs += m.cs;
      durSec += m.durationSec;
    }
    const c = byChamp.get(m.championId) || { games: 0, wins: 0, results: 0 };
    c.games++;
    if (typeof m.win === "boolean") { c.results++; if (m.win) c.wins++; }
    byChamp.set(m.championId, c);
  }
  const losses = results - wins;
  const wr = results ? Math.round((wins / results) * 100) : null;
  const ratio = kdaGames ? ((k + a) / Math.max(1, d)).toFixed(2) : "–";

  // Bilanz: Winrate groß, S/N-Zeile darunter (Farben wie in der Rang-Karte)
  const wl = el("div", "recap-wl");
  wl.appendChild(el("div", "recap-wr", `${wr == null ? "–" : wr + "%"} ${I18N.t("profile.winrate")}`));
  wl.appendChild(el("div", "profile-side-meta", replaceTokens(I18N.t("profile.stats.sample"), { n: results, total: matches.length })));
  const rec = el("div", "recap-record");
  rec.append(
    el("span", "rank-w", `${wins}${I18N.t("profile.wins")}`),
    el("span", "rank-l", `${losses}${I18N.t("profile.losses")}`)
  );
  wl.appendChild(rec);
  box.appendChild(wl);

  // Ø-KDA über alle Matches
  const kdaCol = el("div", "recap-kda");
  kdaCol.appendChild(el("div", "recap-kda-ratio", ratio));
  kdaCol.appendChild(el("div", "recap-kda-label", I18N.t("profile.avgKda")));
  kdaCol.appendChild(el("div", "profile-side-meta", replaceTokens(I18N.t("profile.stats.sample"), { n: kdaGames, total: matches.length })));
  box.appendChild(kdaCol);

  // Ø CS/min — nur wenn mindestens eine Partie eine Dauer mitbringt; sonst
  // bliebe eine Division durch 0 (bzw. eine erfundene 0,0).
  if (durSec > 0) {
    const csCol = el("div", "recap-cs");
    csCol.appendChild(el("div", "recap-cs-value", (cs / (durSec / 60)).toFixed(1)));
    csCol.appendChild(el("div", "recap-cs-label", I18N.t("profile.avgCsMin")));
    box.appendChild(csCol);
  }

  // Top-3 meistgespielte Champions dieser Matches (Icon, Spiele, Winrate)
  const top = [...byChamp.entries()].sort((x, y) => y[1].games - x[1].games).slice(0, 3);
  const champs = el("div", "recap-champs");
  for (const [champId, c] of top) {
    const champ = LolData.champs?.[champId];
    // Klickbare Kachel: öffnet Champion + Trends-Reiter (Einstieg Profil→Trends,
    // UX-Audit §3 — Trends braucht einen sichtbaren Einstieg aus dem Profil).
    const chip = el("button", "recap-champ");
    chip.type = "button";
    chip.title = I18N.t("profile.openTrends");
    chip.appendChild(imgEl(LolData.champIconUrl(champId), "recap-champ-icon", champ?.name));
    const info = el("div", "recap-champ-info");
    info.append(
      el("span", "recap-champ-games", I18N.t("profile.games").replace("{n}", c.games)),
      el("span", "recap-champ-wr", c.results ? `${Math.round((c.wins / c.results) * 100)}%` : "–")
    );
    chip.appendChild(info);
    chip.addEventListener("click", () => {
      if (!champ) return;
      selectChampion(champId, champ.name);
      switchTab("recs");
      $("champion-view-trends")?.click();
    });
    champs.appendChild(chip);
  }
  box.appendChild(champs);

  // Klartext-Zusammenfassung (UX-Audit §3): eine Zeile ordnet die Zahlen ein —
  // nur belegte Werte, keine Trend-Spekulation über die Fensterrichtung.
  const topEntry = top[0];
  const topChamp = topEntry ? LolData.champs?.[topEntry[0]] : null;
  const summaryText = replaceTokens(I18N.t(topChamp ? "profile.recapSummary" : "profile.recapSummaryNoChamp"), {
    n: matches.length,
    wr: wr ?? "–",
    kda: ratio,
    champ: topChamp?.name || "",
    games: topEntry ? topEntry[1].games : 0,
    cwr: topEntry?.[1].results ? Math.round((topEntry[1].wins / topEntry[1].results) * 100) : "–",
  });
  sec.appendChild(el("p", "recap-summary", summaryText));
  sec.appendChild(box);
  return sec;
}

// isForeign = true → fremdes Profil (aus der Beschwörer-Suche): kein Such-
// Trigger am Namen, dafür eine „zurück"-Zeile zum eigenen (gecachten) Profil.
// isCached = true → lokal gespeicherter Snapshot: nie als frischen Rangpunkt
// aufzeichnen, denn sein Zeitstempel beschreibt den Cache und nicht den
// aktuellen Riot-Client-Stand.
function renderProfile(d, isForeign = false, isCached = false) {
  const body = $("profile-body");
  body.innerHTML = "";
  displayedProfileData = d;
  displayedProfileForeign = isForeign;
  displayedProfileCached = isCached;
  const renderSeq = ++profileRenderSeq;
  updateProfileChip(d);
  const favorites = profileFavorites();
  if (isCached) showCachedProfileNotice(d);

  // Fremdes Profil: Zurück-Zeile zum eigenen Profil ganz oben.
  if (isForeign) body.appendChild(profileBackRow());

  // Kopf: großes Icon, Name #TAG, Level — eingebettet in ein Profil-Hero,
  // das das vom Summoner gewählte Hintergrund-Splash (Bild 6) mit dunklem
  // Gradient trägt. Ohne Hintergrund → neutraler Fallback (plain).
  const bgUrl = profileBackgroundUrl(d);
  const hero = el("div", "profile-hero" + (bgUrl ? "" : " plain"));
  hero.setAttribute("role", "presentation");
  if (bgUrl) {
    const bg = imgEl(bgUrl, "profile-hero-bg", "");
    bg.addEventListener("load", () => hero.classList.add("has-bg"), { once: true });
    bg.addEventListener("error", () => hero.classList.remove("has-bg"), { once: true });
    hero.appendChild(bg); // opacity 0 bis .has-bg → sanfter Fallback
  }
  const heroContent = el("div", "profile-hero-content");

  const head = el("div", "profile-head");
  head.appendChild(profileIconImage(d.profileIconId, "profile-head-icon", d.gameName));
  const hi = el("div", "profile-head-info");
  const nameLine = el("div", "profile-head-name");
  nameLine.append(
    el("span", "profile-name", d.gameName || "?"),
    el("span", "profile-tag", `#${d.tagLine || "?"}`)
  );
  hi.appendChild(nameLine);
  if (d.level != null) hi.appendChild(el("div", "profile-head-level", I18N.t("profile.level").replace("{n}", d.level)));
  if (validPuuid(d.puuid)) hi.appendChild(profileFavoriteButton(d));
  head.appendChild(hi);
  heroContent.appendChild(head);

  // Suche bleibt auch beim Navigieren zwischen Fremdprofilen erreichbar.
  {
    const searchRow = renderProfileSearchRow(nameLine);
    nameLine.classList.add("profile-name-search");
    nameLine.tabIndex = 0;
    nameLine.setAttribute("role", "button");
    nameLine.setAttribute("aria-expanded", "false");
    nameLine.setAttribute("aria-controls", "profile-search-row");
    nameLine.title = I18N.t("profile.search.toggleTitle");
    const searchIcon = el("span", "profile-name-searchicon", "🔍");
    searchIcon.setAttribute("aria-hidden", "true");
    nameLine.appendChild(searchIcon);

    const toggle = () => toggleProfileSearch(nameLine, searchRow);
    nameLine.addEventListener("click", toggle);
    nameLine.addEventListener("keydown", (ev) => {
      if (ev.repeat) return;
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        toggle();
      }
    });
    heroContent.appendChild(searchRow); // direkt unter dem Kopf im Hero
  }

  hero.appendChild(heroContent);
  body.appendChild(hero);
  const seasonContent = el("div", "profile-season-content");
  heroContent.appendChild(seasonContent);
  // Alle Saison-Endstände (LCU aktuell/Vorjahr + lokale Historie + Archiv).
  // Gecachte Stände zeigen sofort; die Antwort ersetzt sie nur, wenn sie
  // echte Saisonzeilen trägt — sonst bleibt der letzte bekannte Stand stehen.
  const seasonSession = profileSession;
  const showSeasons = (ranks) => {
    seasonContent.textContent = "";
    const stripe = seasonRankStripe(ranks);
    if (stripe) seasonContent.appendChild(stripe);
    seasonContent.hidden = !stripe;
  };
  showSeasons(d.seasonRanks || []);
  invoke("get_season_ranks", { puuid: validPuuid(d.puuid) ?? null }).then((ranks) => {
    if (seasonSession !== profileSession || renderSeq !== profileRenderSeq || !seasonContent.isConnected) return;
    const realRows = Array.isArray(ranks) ? ranks.filter((row) => row?.season) : [];
    if (realRows.length) {
      d.seasonRanks = ranks;
      if (!isCached) cacheProfile(d);
    }
    showSeasons(realRows.length ? ranks : d.seasonRanks || ranks);
  }).catch(() => {
    if (seasonSession !== profileSession || renderSeq !== profileRenderSeq || !seasonContent.isConnected) return;
    showSeasons(d.seasonRanks || []);
  });

  // Fremdes Profil (Beschwörer-Suche): unverändert einspaltig — Rang, Mastery,
  // Live-Matchliste der LCU. Sidebar-Aggregate gibt es hier bewusst nicht:
  // die lokale SQLite enthält nur die EIGENE Historie.
  if (isForeign) {
    body.appendChild(favorites);
    const ranks = el("div", "profile-ranks");
    ranks.append(
      rankCard(I18N.t("profile.solo"), d.ranked?.solo),
      rankCard(I18N.t("profile.flex"), d.ranked?.flex)
    );
    body.appendChild(ranks);
    if (d.mastery?.length) {
      const sec = profileSection(I18N.t("profile.mastery"));
      const row = el("div", "profile-mastery");
      for (const m of d.mastery.slice(0, 5)) row.appendChild(masteryCell(m));
      sec.appendChild(row);
      body.appendChild(sec);
    }
    if (d.matches?.length) body.appendChild(matchesSection(d.matches.slice(0, 100)));
    return;
  }

  // Eigenes Profil: Blitz-artiges Layout mit Untertabs (Overview / Champion
  // Pool / LP History). Die Sidebar-Aggregate kommen aus der lokalen SQLite
  // (get_profile_stats) + Rang-Snapshots (get_rank_history) — beide laufen
  // parallel; profileSession entwertet späte Antworten (Seq-Guard-Muster).
  const session = profileSession;
  let activeSubtab = "overview";
  let statsData = null;
  let rankHistoryData = null;
  let statsLoaded = false;

  const subtabHost = el("div");
  const viewHost = el("div", "profile-subview");
  body.append(subtabHost, favorites, viewHost);

  // Overview v2 (OpenDesign f87cb27d, Contract E/F/G): links Rang-Karten mit
  // LP-Verlauf + Meistgespielt + Mitspieler, rechts die Historie (Queue-
  // Filterleiste + Performance + Recap + Matchliste). Die Mastery-Karte und
  // die v1-Sidebar-Aggregate sind mit dem Endstand entfallen (Contract V5);
  // das Fremdprofil behält seine bisherige Ansicht. Unter 900px Fenster-
  // breite stapelt das CSS-Grid beide Spalten untereinander.
  const renderOverview = () => {
    const layout = el("div", "profile-overview-grid profile-layout");
    const sidebar = el("div", "profile-sidebar");
    const main = el("div", "profile-main");

    // Client-Fenster und lokale Historie bleiben als getrennte Quellen sichtbar;
    // die Beschriftung nennt jeweils die tatsächliche Grundgesamtheit.
    const windowLabel = I18N.t(isCached ? "profile.window.cachedClient" : "profile.window.client").replace("{n}", String(Math.min(100, (d.matches || []).length)));

    const ranks = el("div", "profile-ranks");
    ranks.append(
      rankCard(I18N.t("profile.solo"), d.ranked?.solo, rankHistoryData?.solo),
      rankCard(I18N.t("profile.flex"), d.ranked?.flex, rankHistoryData?.flex)
    );
    sidebar.appendChild(ranks);

    sidebar.appendChild(mostPlayedCard((d.matches || []).slice(0, 100), windowLabel));
    if (!statsLoaded) {
      sidebar.appendChild(stateCard("loading", "profile.side.playedWith", "profile.side.statsLoading"));
    } else {
      const teammateWindow = Number(statsData?.teammateWindow?.games);
      const teammateLabel = Number.isInteger(teammateWindow) && teammateWindow >= 0
        ? I18N.t("profile.window.local").replace("{n}", String(teammateWindow)) : "";
      sidebar.appendChild(teammatesCard(statsData?.recentlyPlayedWith, teammateLabel));
    }

    const host = el("div", "profile-history");
    host.id = "profile-history";
    main.appendChild(host);
    renderHistory(host, d.matches || []);

    layout.append(sidebar, main);
    return layout;
  };

  const renderSubview = () => {
    viewHost.textContent = "";
    if (activeSubtab === "pool") {
      viewHost.appendChild(el("p", "settings-hint", I18N.t("profile.window.pool")));
      viewHost.appendChild(
        statsLoaded
          ? championPoolView(statsData)
          : stateCard("loading", "profile.tabs.pool", "profile.side.statsLoading")
      );
    } else if (activeSubtab === "collection") {
      // Sammlung lädt ihre Daten selbst (LCU-Inventare, Cache in profile-view)
      // — kein statsLoaded-Gate, eigener Ladezustand in collectionView.
      viewHost.appendChild(collectionView(d.puuid));
    } else {
      viewHost.appendChild(renderOverview());
    }
  };

  const switchTo = (id) => {
    activeSubtab = id;
    subtabHost.textContent = "";
    subtabHost.appendChild(profileSubTabs(id, switchTo));
    renderSubview();
  };
  switchTo("overview");

  // Aggregat-Daten nachladen; nur die jüngste Profil-Session rendert.
  (async () => {
    const puuid = validPuuid(d.puuid);
    try {
      // Bis zu 100 Spiele; die Karten-Meta nennt die tatsächlich verfügbare
      // Grundgesamtheit statt die angeforderte Fenstergröße.
      const [stats, solo, flex] = await Promise.all([
        invoke("get_profile_stats", { puuid: puuid ?? null, limit: 100 }),
        puuid ? invoke("get_rank_history", { puuid, queue: "solo", limit: 200 }) : Promise.resolve([]),
        puuid ? invoke("get_rank_history", { puuid, queue: "flex", limit: 200 }) : Promise.resolve([]),
      ]);
      statsData = stats || null;
      rankHistoryData = seedRankHistoryFromRanked({
        solo: Array.isArray(solo) ? solo : [],
        flex: Array.isArray(flex) ? flex : [],
      }, d.ranked);
    } catch (err) {
      // Aggregate sind Komfort — das Profil bleibt ohne sie voll nutzbar.
      log(`Profil-Statistiken nicht verfügbar: ${err}`);
      statsData = null;
      rankHistoryData = seedRankHistoryFromRanked(null, d.ranked);
    }
    // Nur die jüngste Profil-Session mit verbundenem ViewHost darf den
    // Abschluss rendern — eine veraltete Antwort oder ein inzwischen
    // ausgebauter Profil-Tab bricht hier still ab (try- UND catch-Pfad).
    if (session !== profileSession || !viewHost.isConnected) return;
    statsLoaded = true;
    renderSubview();
  })();
}

// Recap-Zeile + Match-Liste für eine fertige Match-Auswahl. Gemeinsam genutzt
// von der lokalen Historie und der Live-Liste eines fremden Profils.
function matchesSection(matches) {
  const wrap = document.createDocumentFragment();
  
  // Performance-Graph v2 (OpenDesign f87cb27d, Contract V15): eigenes SVG —
  // KDA relativ zum Fenster-Ø (±1.0 links), Schaden absolut (rechts),
  // Win/Loss-Punkte, letzte-5-Champion-Labels. Ersetzt den Chart.js-Canvas
  // im Profil (chart.umd.js bleibt für die Trends-Ansicht). Gedeckelt auf
  // die letzten 50 Spiele — Liste + Recap darunter behalten die volle Auswahl.
  if (matches.length > 0) {
    const chart = perfChartV2(matches);
    if (chart) {
      const chartSec = profileSection(I18N.t("profile.perf.title"));
      const chartWrap = el("div", "profile-chart-wrap");
      chartWrap.appendChild(chart);
      chartSec.appendChild(chartWrap);
      wrap.appendChild(chartSec);
    }
  }

  wrap.appendChild(profileRecap(matches));
  const sec = profileSection(I18N.t("profile.matches"));
  // .match-list = OpenDesign-Klassenname (Cluster H) neben der bestehenden
  // .profile-matches-Schicht — beide adressieren dieselbe Liste.
  const list = el("div", "profile-matches match-list");
  for (const m of matches) list.appendChild(matchRow(m));
  sec.appendChild(list);
  wrap.appendChild(sec);
  return wrap;
}

// ---- Lokale Match-Historie ------------------------------------------------
// Der Profil-Tab liest die Historie bevorzugt aus state.sqlite3: sie überlebt
// das gleitende 20-Spiele-Fenster der LCU und lässt sich nach Queue filtern.
// Steht dort noch nichts (frische Installation, DB nicht verfügbar, Filter
// ohne Treffer in der DB), fällt die Ansicht auf die Live-Liste aus
// get_profile zurück — angezeigt wird immer, was tatsächlich da ist.

// Wie viele Partien höchstens gelesen werden. Das Backend deckelt zusätzlich
// auf 200; 100 ist die Menge, die die Statistik-Zeile sinnvoll trägt, ohne die
// Liste ins Endlose wachsen zu lassen.
const HISTORY_LIMIT = 100;

// queueId → Label-Key. null = alle Queues. Reihenfolge = Reihenfolge im
// Dropdown; die IDs sind dieselben wie in QUEUE_KEYS.
const HISTORY_FILTERS = [
  { id: null, key: "history.all" },
  { id: 420, key: "queue.solo" },
  { id: 440, key: "queue.flex" },
  { id: 450, key: "queue.aram" },
  { id: 1700, key: "queue.arena" },
];

const historyState = { queueId: null, syncing: false };
// Lade-Sequenz der History: nur die jüngste Anfrage darf rendern (gleiche
// Konvention wie recSeq/profileSession) — schnelle Queue-Wechsel dürfen sich
// nicht gegenseitig überschreiben.
let historySeq = 0;

// Historie-Bereich (Filterleiste + Recap + Liste) aufbauen und füllen.
function renderHistory(host, liveMatches) {
  host.innerHTML = "";
  const body = el("div", "history-body");
  host.appendChild(historyBar(body, liveMatches));
  host.appendChild(body);
  fillHistory(body, liveMatches);
}

// Filterleiste: Queue-Auswahl + manueller Sync + Statuszeile.
function historyBar(body, liveMatches) {
  const bar = el("div", "history-bar");

  const label = el("label", "history-filter-label", I18N.t("history.filter"));
  label.htmlFor = "history-queue";
  const select = el("select", "history-queue");
  select.id = "history-queue";
  for (const f of HISTORY_FILTERS) {
    const opt = el("option", "", I18N.t(f.key));
    // Der leere String ist der Sentinel für „alle Queues" — value kennt kein
    // null, und "null" als Text wäre eine gültige, aber irreführende Zahl.
    opt.value = f.id == null ? "" : String(f.id);
    if (f.id === historyState.queueId) opt.selected = true;
    select.appendChild(opt);
  }
  select.addEventListener("change", () => {
    historyState.queueId = select.value === "" ? null : Number(select.value);
    fillHistory(body, liveMatches);
  });
  bar.append(label, select);

  const sync = el("button", "history-sync", I18N.t("history.sync"));
  sync.type = "button";
  sync.addEventListener("click", () => runSync(sync, body, liveMatches));
  bar.appendChild(sync);

  // Riot-Backfill (Phase 2): komplette Historie über die Riot-Web-API ziehen —
  // nur sichtbar mit gesetztem Key; GLOBAL ist kein Riot-Konzept (Region nötig).
  const region = AppStorage.getItem("recRegion_v1") || "GLOBAL";
  const hasKey = !!(AppStorage.getItem("riotApiKey_v1") || "").trim();
  if (hasKey && region !== "GLOBAL") {
    const backfill = el("button", "history-sync", I18N.t("history.riotBackfill"));
    backfill.type = "button";
    backfill.id = "history-riot-backfill";
    backfill.addEventListener("click", () => runRiotBackfill(backfill, body, liveMatches));
    bar.appendChild(backfill);
  }

  const note = el("div", "history-note");
  note.id = "history-note";
  // Screenreader: Sync-Ergebnis/Zähler wechseln dynamisch (Design Z. 1516).
  note.setAttribute("aria-live", "polite");
  bar.appendChild(note);
  return bar;
}

// Manueller Sync. Der Button bleibt während des Laufs deaktiviert, damit ein
// zweiter Klick nicht parallel dieselben Seiten zieht.
async function runSync(button, body, liveMatches) {
  if (historyState.syncing) return;
  historyState.syncing = true;
  button.disabled = true;
  const before = button.textContent;
  button.textContent = I18N.t("history.syncing");
  try {
    const res = await invoke("sync_match_history");
    if (res?.error) {
      setHistoryNote(res.error === "disconnected"
        ? I18N.t("history.disconnected")
        : I18N.t("history.unavailable"));
    } else {
      const n = res?.synced ?? 0;
      setHistoryNote(n > 0
        ? I18N.t("history.syncedN").replace("{n}", n)
        : I18N.t("history.upToDate"));
      await fillHistory(body, liveMatches);
    }
  } catch (err) {
    setHistoryNote(`${I18N.t("history.failed")}: ${err}`);
    log(`Match-Historie: ${err}`);
  } finally {
    historyState.syncing = false;
    button.disabled = false;
    button.textContent = before;
  }
}

function setHistoryNote(text) {
  const note = $("history-note");
  if (note) note.textContent = text;
}

// Riot-V5-Backfill (Phase 2): läuft länger als der LCU-Sync (Ratenlimits),
// deshalb eigener Status-Text über history-note; bei Fehler mit Partial-
// Ergebnis bleibt der Fortschritt stehen (Idempotenz über upsert_game).
async function runRiotBackfill(button, body, liveMatches) {
  if (historyState.syncing) return;
  historyState.syncing = true;
  button.disabled = true;
  const before = button.textContent;
  button.textContent = I18N.t("history.riotBackfilling");
  try {
    const region = AppStorage.getItem("recRegion_v1") || "GLOBAL";
    const res = await invoke("riot_backfill", { region, count: 100 });
    if (res?.error) {
      setHistoryNote(`${I18N.t("history.riotBackfillPartial")}: ${res.error}`);
    } else {
      const n = res?.synced ?? 0;
      setHistoryNote(n > 0
        ? I18N.t("history.riotBackfillDone").replace("{n}", n)
        : I18N.t("history.upToDate"));
    }
    await fillHistory(body, liveMatches);
  } catch (err) {
    setHistoryNote(`${I18N.t("history.riotBackfillFailed")}: ${err}`);
    log(`Riot-Backfill: ${err}`);
  } finally {
    historyState.syncing = false;
    button.disabled = false;
    button.textContent = before;
  }
}

// Recap + Liste aus der DB füllen; leere DB (oder Fehler) ⇒ Live-Liste.
async function fillHistory(body, liveMatches) {
  const seq = ++historySeq;
  let stored = null;
  try {
    stored = await invoke("get_match_history", {
      limit: HISTORY_LIMIT,
      offset: 0,
      queueId: historyState.queueId,
    });
  } catch (err) {
    // Kein harter Fehler: die Live-Liste trägt die Ansicht weiter.
    log(`Match-Historie: ${err}`);
  }
  // Ein veralteter Response darf den aktuelleren Stand nicht überschreiben
  // (z. B. nach schnellem Queue-Wechsel), und ein getrenntes Panel rendert
  // niemand mehr.
  if (seq !== historySeq || !body.isConnected) return;

  const fromDb = Array.isArray(stored) && stored.length > 0;
  const matches = fromDb
    ? stored
    : liveMatches.filter(
        (m) => historyState.queueId == null || m.queueId === historyState.queueId
      ).slice(0, 100);

  body.innerHTML = "";
  if (!matches.length) {
    body.appendChild(stateCard("nodata", "state.nodata", "history.empty"));
    setHistoryNote(""); // sonst bliebe die Herkunftsangabe der vorigen Auswahl stehen
    return;
  }
  body.appendChild(matchesSection(matches));
  // Woher die Zahlen stammen, ist keine Nebensache: „12 Spiele, 41 % Winrate"
  // liest sich anders, wenn dahinter nur das Live-Fenster des Clients steckt.
  setHistoryNote(
    fromDb
      ? I18N.t("history.stored").replace("{n}", matches.length)
      : I18N.t("history.live")
  );
}

// ---- Empfehlungen (Runen, Spells, Skills, Items, Synergien) --------------

let recPos = "AUTO"; // gewählte Lane
let recChampId = null; // Champion der aktuellen Empfehlung
let recSeq = 0; // Lade-Sequenz: nur die jüngste Anfrage darf rendern
// Level-Plan speist sich aus ZWEI asynchronen Quellen desselben Picks: der
// Skill-Reihenfolge (Empfehlung) und dem Early/Late-Aggregat (Draft-Intel).
// Beide cachen wir seq-getaggt; wer zuletzt fertig wird, rendert den Plan —
// aber nur, wenn beide zur aktuellen recSeq vorliegen.
let planSkillOrder = null, planSkillSeq = -1;
let planAdv = null, planAdvSeq = -1;
// Welcher i18n-Key in #rec-empty steht (für Re-Übersetzung bei Sprachwechsel);
// null = dynamische Fehlermeldung, die NICHT überschrieben werden darf.
let recEmptyKey = "rec.empty";
let lastEnemies = []; // [{championId, name}] aus dem Champ Select (für Matchups)
let lastEnemyPositions = []; // [{championId, name, position}] — theirTeam.assignedPosition (R1)
let lastRec = null; // zuletzt geladene Empfehlung (für Re-Render des Live-Panels)
let lastRecChampObj = null; // zugehöriger Champion ({slug,name})
// Browsen verändert weder die laufende Partie noch deren Antwortgeneration.
let activeMatchContext = null, liveRecKey = "", liveRecSeq = 0;
let lastLiveRec = null, lastLiveRecChamp = null, lastLiveSyn = null;
function browseDataContext(championId = recChampId) {
  const mode = currentMode().toUpperCase();
  return { championId: Number(championId) || null, mode, modeVariant: null,
    role: mode === "RIFT" && recPos !== "AUTO" ? LolData.normalizeRole(recPos) : null,
    position: mode === "RIFT" ? recPos : mode,
    region: recRegion(), tier: recTier(), assetVersion: LolData.itemVersion || LolData.version };
}
function dataContextKey(context, withAssets = true) {
  return JSON.stringify([context?.championId, context?.mode, context?.modeVariant ?? null,
    context?.role ?? null, context?.position ?? null, context?.region, context?.tier, withAssets ? context?.assetVersion : null,
    context?.sessionKey ?? null, context?.gameId ?? null, context?.generation ?? null]);
}
function recommendationMode(rec) {
  const value = String(rec?.context?.mode || rec?.context?.queue || rec?.queue || rec?.position || "").toUpperCase();
  return value === "SR" || ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT", "AUTO"].includes(value) ? "RIFT" : value;
}
function compatibleRecommendation(rec, context) {
  const result = { ...rec, sections: { ...(rec.sections || {}) } };
  const itemContext = { ...context, assetVersion: LolData.itemVersion || LolData.version };
  for (const section of ["core", "starter", "boots", "prism"]) {
    result[section] = (rec[section] || []).filter(row => Array.isArray(row.ids) && row.ids.length
      && row.ids.every(id => LolData.itemAvailability(id, itemContext, "recommendation").legal))
      .map(row => context.mode === "ARENA" ? { ...row, winRate: null } : row);
    if (rec[section]?.length && !result[section].length) result.sections[section] = { status: "unavailable", reason: "item-context-unverified" };
  }
  result.late = (rec.late || []).filter(id => LolData.itemAvailability(id, itemContext, "recommendation").legal);
  result.itemRecommendations = (rec.itemRecommendations || []).filter(row => LolData.itemAvailability(row.id, itemContext, "recommendation").legal);
  return result;
}
function recommendationMatches(rec, context) {
  if (!rec || !context || context.mode === "UNKNOWN") return false;
  const id = Number(rec.championId ?? rec.context?.championId);
  return id === context.championId && recommendationMode(rec) === context.mode
    && (context.modeVariant ?? null) === (rec.context?.modeVariant ?? null)
    && (context.mode !== "RIFT" || !context.role || LolData.normalizeRole(rec.position) === context.role);
}
function clearLiveRecommendations() {
  lastLiveRec = null; lastLiveRecChamp = null; lastLiveSyn = null;
  planSkillOrder = null; planSkillSeq = -1; planAdv = null; planAdvSeq = -1; hideLevelPlan();
  for (const id of ["live-runes-card", "live-spells-card", "live-skills-card", "live-power-card", "live-matchups"]) setDashboardCardRuntimeVisible(id, false);
  $("live-variants").hidden = true; $("live-augments").hidden = true;
  $("live-rec-meta").textContent = "";
}
async function loadLiveRecommendations(context) {
  const key = dataContextKey(context);
  if (key === liveRecKey) return;
  liveRecKey = key;
  const seq = ++liveRecSeq;
  clearLiveRecommendations();
  if (!context?.championId || context.mode === "UNKNOWN") return;
  try {
    await LolData.loadMeta();
    if (seq !== liveRecSeq) return;
    const champ = LolData.champs?.[context.championId];
    if (!champ) return;
    const rec = await invoke("fetch_recommendations", { slug: champ.slug, championId: context.championId,
      position: context.mode === "RIFT" ? context.role || "AUTO" : context.mode,
      tier: context.tier, region: context.region, modeVariant: context.modeVariant });
    if (seq !== liveRecSeq || key !== dataContextKey(activeMatchContext) || !recommendationMatches(rec, context)) return;
    if (rec.status === "unavailable") {
      $("live-rec-meta").textContent = I18N.t("rec.liveUnavailable");
      return;
    }
    await LolData.load();
    if (seq !== liveRecSeq || key !== dataContextKey(activeMatchContext)) return;
    lastLiveRec = compatibleRecommendation(rec, context); lastLiveRecChamp = champ;
    if (rec.skills?.priority?.length) {
      planSkillOrder = fullSkillOrder(rec.skills.order, rec.skills.priority);
      planSkillSeq = seq;
      LolData.setSkillOrder(context.championId, { order: planSkillOrder, priority: rec.skills.priority, context });
      maybeRenderLevelPlan(seq);
    }
    renderLivePanel(rec, champ);
    if (context.mode === "RIFT") {
      invoke("fetch_synergies", { slug: champ.slug, position: rec.position || context.role || "AUTO", tier: context.tier, region: context.region })
        .then(syn => {
          if (seq !== liveRecSeq || key !== dataContextKey(activeMatchContext)) return;
          lastLiveSyn = syn;
          renderLiveMatchups(); renderDraftMatchups();
        }).catch(error => { if (seq === liveRecSeq) log("Live matchups: " + error); });
    }
  } catch (error) {
    if (seq !== liveRecSeq) return;
    $("live-rec-meta").textContent = I18N.t("rec.liveUnavailable");
    log(`Live recommendation: ${error}`);
  }
}
function updateMatchContext(payload) {
  const championId = Number(payload.championId) || LolData.champId(payload.champion) || null;
  const context = LolData.normalizeContext({ ...payload, championId });
  const previous = activeMatchContext;
  activeMatchContext = { ...context, sessionKey: payload.sessionKey ?? null, gameId: payload.gameId ?? null, generation: payload.contextGeneration ?? null,
    region: recRegion(), tier: recTier(), assetVersion: LolData.itemVersion || LolData.version };
  if (previous && (previous.championId !== context.championId || previous.mode !== context.mode
    || previous.sessionKey !== activeMatchContext.sessionKey || previous.generation !== activeMatchContext.generation
    || previous.gameId !== activeMatchContext.gameId)) {
    lastAugmentPicks = null; lastObservedGameId = null; liveAugmentSeq++;
  }
  loadLiveRecommendations(activeMatchContext);
  refreshBannerChampion();
}
let lastSyn = null; // zuletzt geladene Synergien/Counter (für Live-Matchups)
let liveSource = "fav"; // Live-Quelle: "rec" (Empfehlung) | "fav" (Pro-Build)
let mayhemData = null; // vorgeladene Augment-Tiers (ARAM Mayhem / Arena)
let lastDraftIntel = null; // letzte Draft-Intel-Norm für Live-Comp-Warnungen
let liveAugmentSeq = 0;


// Rang-Filter (Ranked Solo/Duo): Default Emerald+
function recTier() {
  return AppStorage.getItem("recTier_v1") || "emerald";
}

// Regionsfilter für OP.GG-Daten (Default GLOBAL)
function recRegion() {
  return AppStorage.getItem("recRegion_v1") || "GLOBAL";
}

// AUTO besitzt erst nach der Recommendation-Antwort eine Provider-Lane. Für
// Rangwechsel darf Trends diese bereits aufgelöste Lane wiederverwenden, aber
// niemals die Lane des zuvor gewählten Champions.
function trendsPositionFor(championId = recChampId) {
  if (recPos !== "AUTO") return recPos;
  const champ = LolData.champs?.[Number(championId)];
  return champ && lastRecChampObj?.slug === champ.slug ? (lastRec?.position || "AUTO") : "AUTO";
}

function syncChampionTrends(championId = recChampId, name = null) {
  if (!championId) return;
  window.ChampionTrends?.setContext({
    championId,
    name: name || LolData.champs?.[Number(championId)]?.name,
    position: trendsPositionFor(championId),
    tier: recTier(),
    region: recRegion(),
  });
}

// ── Icon-Dropdown (Provider- & Rang-Auswahl) ───────────────────────────────
// Ersetzt die nativen <select>, weil pro Option ein Icon gezeigt werden soll
// (Rang-Emblem). Persistenz-Keys bleiben identisch — Backend und Ladelogik
// (recTier()) sehen keinen Unterschied.
// Muster: APG „Select-Only Combobox" — der Button (role=combobox) behält den
// Fokus, aria-activedescendant zeigt die aktive Option; das Popup ist eine
// role=listbox. DOM nur über el()/imgEl()/svgEl(), nie innerHTML mit Daten.
//   options: [{ value, label(), icon() }]  label() → String (i18n-fähig),
//   icon() → frischer DOM-Knoten (wird in Button UND Liste eingehängt).
//   labelKey → i18n-Key für title/aria-label des Buttons.
function createIconDropdown(root, options, current, labelKey, onChange) {
  const btn = el("button", "dd-btn");
  btn.type = "button";
  btn.setAttribute("role", "combobox");
  btn.setAttribute("aria-haspopup", "listbox");
  btn.setAttribute("aria-expanded", "false");
  const list = el("div", "dd-list");
  list.id = `${root.id}-list`;
  list.setAttribute("role", "listbox");
  list.hidden = true;
  btn.setAttribute("aria-controls", list.id);

  const btnIcon = el("span", "dd-btn-icon");
  const btnLabel = el("span", "dd-btn-label");
  const caret = el("span", "dd-caret");
  caret.setAttribute("aria-hidden", "true");
  caret.textContent = "▾";
  btn.append(btnIcon, btnLabel, caret);
  root.append(btn, list);

  let value = current;
  let active = -1;

  const optOf = (v) => options.find((o) => o.value === v) || options[0];

  function renderButton() {
    const o = optOf(value);
    btnIcon.textContent = "";
    btnIcon.appendChild(o.icon());
    btnLabel.textContent = o.label();
    const lbl = I18N.t(labelKey);
    btn.title = lbl;
    btn.setAttribute("aria-label", lbl);
  }

  function buildList() {
    list.textContent = "";
    options.forEach((o, i) => {
      const opt = el("div", "dd-opt");
      opt.id = `${list.id}-opt-${i}`;
      opt.setAttribute("role", "option");
      const sel = o.value === value;
      opt.setAttribute("aria-selected", sel ? "true" : "false");
      if (sel) opt.classList.add("selected");
      const ic = el("span", "dd-opt-icon");
      ic.appendChild(o.icon());
      opt.append(ic, el("span", "dd-opt-label", o.label()));
      // mousedown statt click: der Klick darf nicht erst Blur/Close auslösen,
      // bevor die Auswahl greift.
      opt.addEventListener("mousedown", (ev) => {
        ev.preventDefault();
        choose(i);
      });
      list.appendChild(opt);
    });
  }

  function setActive(i) {
    const opts = list.children;
    if (!opts.length) return;
    active = (i + opts.length) % opts.length;
    for (let k = 0; k < opts.length; k++) opts[k].classList.toggle("active", k === active);
    const cur = opts[active];
    btn.setAttribute("aria-activedescendant", cur.id);
    cur.scrollIntoView({ block: "nearest" });
  }

  function open() {
    if (!list.hidden) return;
    buildList();
    list.hidden = false;
    btn.setAttribute("aria-expanded", "true");
    const idx = options.findIndex((o) => o.value === value);
    setActive(idx < 0 ? 0 : idx);
  }

  function close() {
    if (list.hidden) return;
    list.hidden = true;
    list.textContent = "";
    btn.setAttribute("aria-expanded", "false");
    btn.removeAttribute("aria-activedescendant");
    active = -1;
  }

  function choose(i) {
    const o = options[i];
    close();
    btn.focus();
    if (o && o.value !== value) {
      value = o.value;
      renderButton();
      onChange(value); // Effekt wie der frühere <select>-change: speichern + neu laden
    }
  }

  btn.addEventListener("click", () => (list.hidden ? open() : close()));
  btn.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    switch (ev.key) {
      case "ArrowDown":
        ev.preventDefault();
        if (list.hidden) open();
        else setActive(active + 1);
        break;
      case "ArrowUp":
        ev.preventDefault();
        if (list.hidden) open();
        else setActive(active - 1);
        break;
      case "Home":
        if (!list.hidden) { ev.preventDefault(); setActive(0); }
        break;
      case "End":
        if (!list.hidden) { ev.preventDefault(); setActive(list.children.length - 1); }
        break;
      case "Enter":
      case " ":
        ev.preventDefault();
        if (list.hidden) open();
        else if (active >= 0) choose(active);
        break;
      case "Escape":
        if (!list.hidden) { ev.preventDefault(); close(); }
        break;
      case "Tab":
        close(); // schließen, Fokus normal weiterwandern lassen
        break;
    }
  });
  // Klick außerhalb schließt das Popup.
  document.addEventListener("mousedown", (ev) => {
    if (!root.contains(ev.target)) close();
  });

  renderButton();
  return {
    // Bei Sprachwechsel: Button-Label/Titel + (falls offen) Options neu setzen.
    refresh() {
      renderButton();
      if (!list.hidden) buildList();
    },
  };
}

// Rang-Auswahl: CommunityDragon-Ranked-Mini-Crests + Backend-Werte. Die Anzeige-
// Labels sind BEWUSST in allen Sprachen hart englisch (User-Entscheid) — nur
// „All ranks" läuft über i18n. Default bleibt Emerald (siehe recTier()).
const rankCrest = (t, name) => () => imgEl(`assets/ranks/${t}.svg`, "dd-icon-img", name);
const RANK_OPTIONS = [
  { value: "gold", label: () => "Gold+", icon: rankCrest("gold", "Gold") },
  { value: "platinum", label: () => "Platinum+", icon: rankCrest("platinum", "Platinum") },
  { value: "emerald", label: () => "Emerald+", icon: rankCrest("emerald", "Emerald") },
  { value: "diamond", label: () => "Diamond+", icon: rankCrest("diamond", "Diamond") },
  { value: "master", label: () => "Master+", icon: rankCrest("master", "Master") },
  { value: "grandmaster", label: () => "Grandmaster", icon: rankCrest("grandmaster", "Grandmaster") },
  { value: "challenger", label: () => "Challenger", icon: rankCrest("challenger", "Challenger") },
  {
    value: "all",
    label: () => I18N.t("champions.tier.all"),
    // „Alle Ränge": neutrales Inline-SVG (drei Punkte), kein Rang-Emblem.
    icon: () =>
      svgEl(
        "0 0 24 24",
        [
          { tag: "circle", attrs: { cx: "5", cy: "12", r: "2.1", fill: "currentColor" } },
          { tag: "circle", attrs: { cx: "12", cy: "12", r: "2.1", fill: "currentColor" } },
          { tag: "circle", attrs: { cx: "19", cy: "12", r: "2.1", fill: "currentColor" } },
        ],
        "dd-icon-svg",
        "18"
      ),
  },
];

const tierDD = createIconDropdown($("rec-tier"), RANK_OPTIONS, recTier(), "champions.tierLabel", (v) => {
  AppStorage.setItem("recTier_v1", v);
  syncChampionTrends();
  if (recChampId) loadRecommendations(recChampId);
});

const regionSelect = $("rec-region");
if (regionSelect) {
  regionSelect.value = recRegion();
  regionSelect.addEventListener("change", (e) => {
    AppStorage.setItem("recRegion_v1", e.target.value);
    syncChampionTrends();
    if (recChampId) loadRecommendations(recChampId);
    loadTierList();
  });
}

// ---- Anzeige-Elemente (Champs-Customize) --------------------------------
// Pro Empfehlungssektion unabhängig ein/aus (Settings-Regler sind nach
// Champs migriert). Alt-Modi ersetzen die klassische Runenfläche durch
// modusgerechte Item-Build-Varianten. „items" ist mit der Champs-Dedup
// (Build Order → Builds-Tab) entfallen; die Migration überträgt die alte
// Items-aus-Intent einmalig auf starter/completed/variants — nur solange
// die neuen Keys noch nie gesetzt wurden (kein blindes Zurücksetzen).
const REC_ELEMENTS = ["runes", "spells", "skills", "variants", "starter", "completed", "probuilds", "matchups"];
function recElementOn(elem) {
  return AppStorage.getItem(`recElem_${elem}_v1`) !== "0";
}
{
  const LEGACY_ITEMS_KEY = "recElem_items_v1";
  if (AppStorage.getItem(LEGACY_ITEMS_KEY) === "0") {
    for (const elem of ["starter", "completed", "variants"]) {
      const key = `recElem_${elem}_v1`;
      if (AppStorage.getItem(key) === null) AppStorage.setItem(key, "0");
    }
  }
}
let lastNoRunes = false; // Alt-Modi zeigen Build-Varianten statt Rune-Pages
// ARENA vergibt seine Summoner-Spell-Slots als feste Vorgabe (Flash dauerhaft,
// Arena-eigenes „Flee“) — keine Wahl, keine Statistikverteilung. Der Backend-
// Status "not-applicable" blendet die Sektion aus, statt „No Data Yet“ zu zeigen.
let lastSpellsNotApplicable = false;
// ARENA/MAYHEM haben für Build-Varianten, Spells, Starter und Skills
// strukturell keine Quelle (Backend-Status "unavailable"; Blitz liefert nur
// Item-Tiers, ein Mayhem→ARAM-Fallback bleibt unzulässig, D-56). Statt
// „No Data Yet“-Leerkarten (Nutzerbefund 2026-09-24/25) werden diese
// Sektionen ausgeblendet — die ehrliche Herkunft bleibt im aufklappbaren
// „Data status“. Rift/ARAM behalten die sichtbare Leer-/Fehlerdarstellung,
// weil dort eine Lücke ein vorübergehender Provider-Zustand sein kann.
let lastHiddenSections = new Set();
// Alt-Spielmodus (ARAM/Mayhem/Arena): entweder per Mode-Button gesetztes Body-Flag
// ODER die vom Champ-Select gemeldete Position. Der Champ-Select-Handler setzt
// NUR recPos — Features, die allein am Body-Flag hängen, sind im echten Spiel
// unerreichbar (siehe Varianten/Augmente).
function isAltGameMode() {
  const mode = typeof currentMode === "function" ? currentMode() : "rift";
  return mode === "aram" || mode === "mayhem" || mode === "arena"
    || recPos === "ARAM"
    || recPos === "ARENA"
    || recPos === "MAYHEM";
}
// Nutzerentscheid 2026-09-01: ARAM-Runen existieren im Spiel und bleiben im
// Backend-Payload, doch die ARAM-UI nutzt diesen Platz für Build-Varianten.
// Nur Mayhem und Arena deaktivieren Runen als Spielregel (D-08/D-56).
function modeHidesRunes(position = recPos) {
  const mode = typeof currentMode === "function" ? currentMode() : "rift";
  return mode === "aram" || mode === "mayhem" || mode === "arena"
    || position === "ARAM"
    || position === "ARENA"
    || position === "MAYHEM";
}
// Fehlen Build-Varianten, erklärt ein modusgerechter Hinweis die leere Fläche.
function runesHintKey() {
  const mode = typeof currentMode === "function" ? currentMode() : "rift";
  if (mode === "mayhem") return "live.runesHint.mayhem";
  if (mode === "arena" || recPos === "ARENA") return "live.runesHint.arena";
  return "live.runesHint.aram";
}
function renderRunesHintInto(container, headSlot = null) {
  container.innerHTML = "";
  if (headSlot) headSlot.innerHTML = "";
  container.appendChild(el("p", "settings-hint", I18N.t(runesHintKey())));
}
let matchupsHaveData = false; // ob die Synergien-Anfrage Daten lieferte

function setSec(elem, on) {
  // Bewusst auf #rec-content gescoped: die Customize-Schalter (#rec-toggles)
  // tragen dieselben data-elem-Attribute und dürfen nicht mitgeblendet
  // werden (sonst verschwinden in MAYHEM vier Schalter samt Auswahlzustand).
  // dataset.empty="1" setzt BuildsLive bei inhaltslosen Sektionen — ein
  // Schalter-Umschwung darf sie nicht wieder einblenden.
  document.querySelectorAll(`#rec-content [data-elem="${elem}"]`).forEach((n) => (n.hidden = !on || n.dataset.empty === "1"));
}
function applyMatchupsVisibility() {
  $("sec-matchups").hidden = !(recElementOn("matchups") && matchupsHaveData);
}
function applyElementVisibility() {
  // Runen bleiben nur im Rift-Modus (Alt-Modi zeigen stattdessen die eigene
  // Build-Variants-Sektion); die Variants-Sektion existiert in ALLEN Modi.
  const noRunes = modeHidesRunes();
  setSec("runes", recElementOn("runes") && !noRunes);
  setSec("spells", recElementOn("spells") && !lastSpellsNotApplicable && !lastHiddenSections.has("spells"));
  setSec("skills", recElementOn("skills") && !lastHiddenSections.has("skills"));
  setSec("variants", recElementOn("variants") && !lastHiddenSections.has("variants"));
  setSec("starter", recElementOn("starter") && !lastHiddenSections.has("starter"));
  setSec("completed", recElementOn("completed"));
  setSec("probuilds", recElementOn("probuilds") && !isAltGameMode());
  // Alt-Modi haben keine Runen: der Runen-Shortcut führt dort zu den
  // Build-Varianten, Matchups gibt es nur im Rift.
  const viewButton = $("champion-view-runes");
  const viewKey = noRunes ? "champions.view.variants" : "champions.view.runes";
  viewButton.setAttribute("data-i18n", viewKey);
  viewButton.textContent = I18N.t(viewKey);
  viewButton.setAttribute("aria-controls", noRunes ? "rec-variants-sec" : "sec-runes");
  $("champion-view-matchups").hidden = isAltGameMode();
  applyMatchupsVisibility();
  // Live-Tab-Matchups denselben Schalter sofort folgen lassen
  if (typeof renderLiveMatchups === "function") renderLiveMatchups();
}

// Champion-Metadaten vorladen. Die frühere <datalist> wurde durch ein
// Custom-Autocomplete ersetzt (attachChampAutocomplete) — hier wird nur noch
// Meta geladen, damit Autocomplete + Schnellauswahl Namen/Icons haben, und die
// Schnellauswahl danach aufgefrischt.
async function preloadChampMeta() {
  try {
    await LolData.loadMeta();
  } catch (e) {
    log(`Champion-Liste: ${e}`);
    return;
  }
  refreshQuickPick();
  refreshPatchPill();
}

function champByName(input) {
  if (!LolData.champs) return null;
  const n = LolData.normalize(input);
  if (!n) return null;
  for (const [id, c] of Object.entries(LolData.champs)) {
    if (LolData.normalize(c.name) === n) return { id: Number(id), ...c };
  }
  // Teiltreffer als Komfort (eindeutig kürzester)
  let best = null;
  for (const [id, c] of Object.entries(LolData.champs)) {
    const cn = LolData.normalize(c.name);
    if (cn.includes(n) && (!best || cn.length < best.len)) {
      best = { id: Number(id), ...c, len: cn.length };
    }
  }
  return best;
}

// Zentrale Champion-Auswahl für die Champions-Ansicht — genutzt von Suche,
// Schnellauswahl und der Wiederherstellung beim Start. Spiegelt Banner + Scope,
// persistiert (currentChamp + lastChamp) und lädt die Empfehlungen.
// persist=false bei der Start-Wiederherstellung (lastChamp steht schon).
function selectChampion(id, name, { persist = true, view = "build" } = {}) {
  id = Number(id);
  $("rec-champ").value = name;
  updateBanner(id, name);
  if (!activeMatchContext) LolData.setCurrentChamp({ id, name });
  enableChampScope(id, name);
  uiScope = { type: "champ", id, name };
  renderManager();
  if (persist) saveLastChamp(id, name);
  loadRecommendations(id);
  // Trends teilt sich Champion, Lane und Rang mit diesem Tab. Das Modul lädt
  // nur im geöffneten Trends-Unterpunkt, erhält den neuen Pick aber sofort.
  syncChampionTrends(id, name);
  refreshQuickPick(); // „zuletzt gewählt" sofort widerspiegeln
  updateRecChampionHead();
  // Eine Champion-Auswahl springt rechts zur Build-Ansicht (Tier-Chip, Suche,
  // Quick-Pick); die Tier-Liste links bleibt davon unberührt sichtbar.
  // Boot-Restore übergibt view:null und lässt die letzte View stehen.
  if (view === "build") window.ChampionTrends?.showBuild?.("build");
}

// Getippten Namen ohne Dropdown-Auswahl auflösen (Blur/Enter-Fallback). Bereits
// geladenen Champion nicht erneut laden (verhindert Doppel-Fetch nach Pick).
$("rec-champ").addEventListener("change", () => {
  const c = champByName($("rec-champ").value);
  if (!c || c.id === recChampId) return;
  selectChampion(c.id, c.name);
});

// ── Persistenz: zuletzt gewählter Champion + Favoriten + Panel-Zustand ──────
const LAST_CHAMP_KEY = "lastChamp_v1"; // { id, name }
const FAV_CHAMPS_KEY = "favChamps_v1"; // [championId]
const QP_OPEN_KEY = "quickPickOpen_v1"; // "1" = aufgeklappt (alle Champions)

function saveLastChamp(id, name) {
  try {
    AppStorage.setItem(LAST_CHAMP_KEY, JSON.stringify({ id: Number(id), name }));
  } catch (e) {}
}
function getLastChamp() {
  const c = LolData.readJSON(LAST_CHAMP_KEY, null);
  return c && c.id ? { id: Number(c.id), name: c.name } : null;
}
function getFavChamps() {
  const a = LolData.readJSON(FAV_CHAMPS_KEY, []);
  return Array.isArray(a) ? a.map(Number).filter(Boolean) : [];
}
function getQpOpen() {
  return AppStorage.getItem(QP_OPEN_KEY) === "1";
}

// ── Schnellauswahl (Quick-Pick) ─────────────────────────────────────────────
// Kompakte Kacheln: Favoriten zuerst, dann zuletzt gewählt, dann die 4
// meistgespielten (Recent Matches), aufgefüllt mit den Mastery-Punkte-Spitzen.
// Ohne Profil (LCU getrennt) bleiben nur Favoriten + zuletzt gewählt.
let profileForQuickPick = null; // { mastery?, matches? } aus get_profile (best-effort)

// Profil best-effort für die Schnellauswahl laden (braucht verbundenen Client).
async function refreshProfileForQuickPick() {
  try {
    await LolData.loadMeta();
    const data = await invoke("get_profile");
    profileForQuickPick = data && (data.mastery || data.matches) ? data : null;
  } catch (e) {
    profileForQuickPick = null;
  }
  refreshQuickPick();
}

// Champion-IDs für den Kompakt-Modus (dedupliziert, in Spec-Reihenfolge, max 8).
function quickPickChampIds() {
  const seen = new Set();
  const out = [];
  const push = (id) => {
    id = Number(id);
    if (!id || seen.has(id) || !LolData.champs?.[id]) return;
    seen.add(id);
    out.push(id);
  };
  getFavChamps().forEach(push); // Favoriten immer zuerst
  const last = getLastChamp();
  if (last) push(last.id); // zuletzt gewählt
  const prof = profileForQuickPick;
  if (prof) {
    const counts = new Map(); // meistgespielt aus Recent Matches
    for (const m of prof.matches || []) {
      const id = m.championId;
      if (id) counts.set(id, (counts.get(id) || 0) + 1);
    }
    [...counts.entries()]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 4)
      .forEach(([id]) => push(id));
    [...(prof.mastery || [])] // Mastery-Punkte auffüllen
      .sort((a, b) => (b.points || 0) - (a.points || 0))
      .forEach((m) => push(m.championId));
  }
  return out.slice(0, 8);
}

// Favoriten-Stern umschalten (persistiert, Panel neu aufbauen → Favoriten vorne).
function toggleFavChamp(id) {
  id = Number(id);
  const favs = getFavChamps();
  const i = favs.indexOf(id);
  if (i >= 0) favs.splice(i, 1);
  else favs.push(id);
  try {
    AppStorage.setItem(FAV_CHAMPS_KEY, JSON.stringify(favs));
  } catch (e) {}
  refreshQuickPick();
}

// Eine Champion-Kachel: Kachel = role=button (Auswahl), Stern = eigener Button
// (Favorit, aria-pressed) mit stopPropagation, damit der Klick die Auswahl nicht
// auslöst. Keine verschachtelten <button> (A11y/HTML-Validität).
function quickPickTile(id, isFav) {
  const champ = LolData.champs?.[id];
  const name = champ?.name || String(id);
  const tile = el("div", "qp-tile");
  tile.setAttribute("aria-label", name);
  tile.appendChild(imgEl(LolData.champIconUrl(id), "qp-tile-icon", name));
  tile.appendChild(el("span", "qp-tile-name", name));
  tile.addEventListener("click", () => selectChampion(id, name));
  tile.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    if (ev.key === "Enter" || ev.key === " ") {
      ev.preventDefault();
      selectChampion(id, name);
    }
  });

  const star = el("button", "qp-star" + (isFav ? " on" : ""));
  star.type = "button";
  star.setAttribute("aria-pressed", isFav ? "true" : "false");
  const favLabel = I18N.t(isFav ? "qp.unfav" : "qp.fav");
  star.setAttribute("aria-label", favLabel);
  star.title = favLabel;
  star.appendChild(el("span", "qp-star-glyph", "★"));
  star.addEventListener("click", (ev) => {
    ev.stopPropagation(); // Stern ≠ Champion-Auswahl
    ev.preventDefault();
    toggleFavChamp(id);
  });
  tile.appendChild(star);
  return tile;
}

function renderQpGrid(container, ids) {
  container.textContent = "";
  const favs = new Set(getFavChamps());
  for (const id of ids) container.appendChild(quickPickTile(id, favs.has(Number(id))));
}

// Aufgeklappt: ALLE Champions alphabetisch, Favoriten zuerst (Scrollbalken via CSS).
function renderQpAll() {
  if (!LolData.champs) return;
  const favs = new Set(getFavChamps());
  const all = Object.entries(LolData.champs).map(([id, c]) => ({ id: Number(id), name: c.name }));
  all.sort((a, b) => {
    const fa = favs.has(a.id);
    const fb = favs.has(b.id);
    if (fa !== fb) return fa ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
  renderQpGrid($("qp-all-grid"), all.map((c) => c.id));
}

// Panel neu aufbauen + Sichtbarkeit steuern. Ohne Kompakt-Vorschläge bleibt das
// Panel ausgeblendet (der leere Zustand deckt Erstnutzer über die Suche ab).
function refreshQuickPick() {
  const panel = $("quick-pick");
  if (!panel) return;
  const ids = quickPickChampIds();
  if (!ids.length) {
    panel.hidden = true;
    return;
  }
  panel.hidden = false;
  renderQpGrid($("qp-grid"), ids);

  const open = getQpOpen();
  const toggle = $("qp-toggle");
  toggle.setAttribute("aria-expanded", open ? "true" : "false");
  toggle.querySelector(".qp-toggle-label").textContent = I18N.t(open ? "qp.hideAll" : "qp.showAll");
  $("qp-all").hidden = !open;
  if (open) renderQpAll();
}

$("qp-toggle").addEventListener("click", () => {
  const open = !getQpOpen();
  try {
    AppStorage.setItem(QP_OPEN_KEY, open ? "1" : "0");
  } catch (e) {}
  refreshQuickPick();
});

// ── Champion-Autocomplete (ersetzt <datalist>) ──────────────────────────────
// Wiederverwendbar für #rec-champ (Champions) und #build-champ (Builds):
// gefilterte Vorschlagsliste mit Icon + Name, Tastatur (↑/↓, Enter, Escape),
// Maus-Auswahl. ARIA-Combobox-Muster (role=combobox/listbox/option +
// aria-activedescendant).
function filterChamps(query, limit = 8) {
  if (!LolData.champs) return [];
  const q = LolData.normalize(query || "");
  if (!q) return []; // leere Eingabe → keine Liste (Schnellauswahl übernimmt)
  const starts = [];
  const contains = [];
  for (const [id, c] of Object.entries(LolData.champs)) {
    const n = LolData.normalize(c.name);
    if (n.startsWith(q)) starts.push({ id: Number(id), name: c.name });
    else if (n.includes(q)) contains.push({ id: Number(id), name: c.name });
  }
  const cmp = (a, b) => a.name.localeCompare(b.name);
  starts.sort(cmp);
  contains.sort(cmp);
  return starts.concat(contains).slice(0, limit);
}

function attachChampAutocomplete(input, listbox, onPick, maxHits = 8) {
  let items = []; // aktuelle Vorschläge
  let active = -1; // hervorgehobener Index
  let blurCloseTimer = null;

  function cancelBlurClose() {
    if (blurCloseTimer == null) return;
    clearTimeout(blurCloseTimer);
    blurCloseTimer = null;
  }

  input.setAttribute("role", "combobox");
  input.setAttribute("aria-autocomplete", "list");
  input.setAttribute("aria-expanded", "false");
  input.setAttribute("aria-controls", listbox.id);
  listbox.setAttribute("role", "listbox");

  function close() {
    cancelBlurClose();
    listbox.hidden = true;
    listbox.textContent = "";
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
    active = -1;
    items = [];
  }

  function setActive(i) {
    const opts = listbox.children;
    if (!opts.length) return;
    active = (i + opts.length) % opts.length;
    for (let k = 0; k < opts.length; k++) {
      const on = k === active;
      opts[k].classList.toggle("active", on);
      opts[k].setAttribute("aria-selected", on ? "true" : "false");
    }
    const opt = opts[active];
    input.setAttribute("aria-activedescendant", opt.id);
    opt.scrollIntoView({ block: "nearest" });
  }

  function open(query) {
    // Ein früherer Blur darf eine inzwischen neu geöffnete Liste nicht schließen.
    cancelBlurClose();
    items = filterChamps(query, maxHits);
    listbox.textContent = "";
    if (!items.length) {
      close();
      return;
    }
    items.forEach((c, i) => {
      const opt = el("div", "champ-ac-opt");
      opt.id = `${listbox.id}-opt-${i}`;
      opt.setAttribute("role", "option");
      opt.setAttribute("aria-selected", "false");
      opt.appendChild(imgEl(LolData.champIconUrl(c.id), "champ-ac-icon", c.name));
      opt.appendChild(el("span", "champ-ac-name", c.name));
      // mousedown statt click: der Klick darf nicht erst Blur auslösen und die
      // Liste schließen, bevor die Auswahl greift.
      opt.addEventListener("mousedown", (ev) => {
        ev.preventDefault();
        pick(c);
      });
      listbox.appendChild(opt);
    });
    listbox.hidden = false;
    input.setAttribute("aria-expanded", "true");
    setActive(0);
  }

  function pick(c) {
    input.value = c.name;
    close();
    onPick(c);
  }

  input.addEventListener("input", () => open(input.value));
  input.addEventListener("focus", () => {
    cancelBlurClose();
    if (input.value) open(input.value);
  });
  input.addEventListener("blur", () => {
    cancelBlurClose();
    blurCloseTimer = setTimeout(close, 120);
  });
  input.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    if (ev.key === "ArrowDown") {
      ev.preventDefault();
      if (listbox.hidden) open(input.value);
      else setActive(active + 1);
    } else if (ev.key === "ArrowUp") {
      if (listbox.hidden) return;
      ev.preventDefault();
      setActive(active - 1);
    } else if (ev.key === "Enter") {
      if (!listbox.hidden && active >= 0 && items[active]) {
        ev.preventDefault();
        pick(items[active]);
      }
    } else if (ev.key === "Escape") {
      if (!listbox.hidden) {
        ev.preventDefault();
        close();
      }
    }
  });
}

attachChampAutocomplete($("rec-champ"), $("rec-champ-ac"), (c) => selectChampion(c.id, c.name));

function setRecPos(pos, reload = true) {
  recPos = pos;
  document
    .querySelectorAll(".pos-tab")
    .forEach((t) => t.classList.toggle("active", t.dataset.pos === pos));
  // ARAM/Arena laufen providerunabhängig (Backend: op.gg-Modus-API, kein
  // lolalytics-Fallback mehr) — kein Provider-Zwang/keine Sperre nötig.
  if (reload && recChampId) loadRecommendations(recChampId);
  if (recChampId) {
    window.ChampionTrends?.setContext({ championId: recChampId, position: recPos, tier: recTier() });
  }
}

document.querySelectorAll(".pos-tab").forEach((t) =>
  t.addEventListener("click", () => setRecPos(t.dataset.pos))
);

// ── Aktionsleiste über der Empfehlung (UX-Audit P0) ─────────────────────────
// Statisch verdrahtet (einmal); Sichtbarkeit + Meta-Zeile setzt
// renderRecommendations pro geladener Empfehlung. „Speichern" proxied den in
// renderItemsInto verdrahteten #rec-adopt-Handler — damit gilt IMMER der dort
// ausgewählte Core (eine Speicher-Logik, zwei Platzierungen).
// Referenz-Header der rechten Champions-Spalte: Porträt + Name + Kontextzeile
// (Karte · Rolle · Rang · Patch) über den Detail-Tabs — gefüllt bei jeder
// Champion-Wahl und je geladener Empfehlung, versteckt ohne Champion.
function updateRecChampionHead(rec = null) {
  const head = $("rec-champion-head");
  if (!head) return;
  if (!recChampId) { head.hidden = true; return; }
  const champ = LolData.champs?.[recChampId];
  const icon = $("rec-champion-icon");
  const iconUrl = LolData.champIconUrl(recChampId);
  if (icon) setImgSrc(icon, iconUrl);
  $("rec-champion-name").textContent = champ?.name || $("rec-champ")?.value || "";
  const mode = typeof currentMode === "function" ? currentMode() : "rift";
  const map = mode === "aram" || mode === "mayhem"
    ? "Howling Abyss"
    : mode === "arena" ? "Rings of Wrath" : "Summoner's Rift";
  const parts = [map];
  const roleKey = {
    TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", MIDDLE: "pos.mid",
    ADC: "pos.adc", BOTTOM: "pos.adc", SUPPORT: "pos.sup", UTILITY: "pos.sup",
  }[String(rec?.position || recPos || "").toUpperCase()];
  if (roleKey) parts.push(I18N.t(roleKey) || rec?.position || recPos);
  const actualTier = rec?.context?.tier || (rec ? null : recTier());
  const rankOption = mode === "rift" ? RANK_OPTIONS.find((option) => option.value === actualTier) : null;
  if (rankOption) parts.push(rankOption.label());
  else if (actualTier && mode === "rift") parts.push(actualTier);
  if (rec?.context?.region) parts.push(rec.context.region);
  const patch = rec?.patch;
  if (patch) parts.push(I18N.t("rec.metaPatch").replace("{patch}", patch));
  $("rec-champion-context").textContent = parts.join(" · ");
  head.hidden = false;
}

function updateRecActionMeta(rec) {
  updateRecChampionHead(rec);
  const meta = $("rec-action-meta");
  if (!meta) return;
  if (!rec) { meta.textContent = ""; return; }
  const parts = [rec.patch ? I18N.t("rec.metaPatch").replace("{patch}", rec.patch) : I18N.t("rec.patchUnknown"), LolData.modeLabel(recommendationMode(rec))];
  if (recommendationMode(rec) === "RIFT" && rec.position !== "AUTO") parts.push(rec.position);
  if (rec.context?.region) parts.push(rec.context.region);
  if (rec.context?.tier) parts.push(rec.context.tier);
  if (rec.stale) parts.push(I18N.t("rec.metaStale"));
  parts.push(I18N.t(rec.patchStatus === "stale" ? "rec.patchOutdated" : rec.patchStatus === "current" ? "rec.current" : "rec.freshnessUnknown"));
  meta.textContent = `${I18N.t("rec.data")}: ${parts.filter(Boolean).join(" · ")}`;
  renderRecommendationProvenance(rec);
}

// Automatische Auswahl ersetzt den Anbieter-Schalter, nicht den Herkunftsnachweis.
// Jede übernommene Sektion trägt ihren tatsächlichen Kontext statt still den
// angefragten Regions-/Rangfilter auf globale oder KR-Daten zu übertragen.
function renderRecommendationProvenance(rec, live = false) {
  if (!rec) return;
  const sourceText = (entry = {}) => [
    entry.provider || rec.provider,
    entry.patch || rec.patch || I18N.t("rec.patchUnknown"),
    entry.region || rec.context?.region,
    entry.tier || rec.context?.tier,
    entry.queue || rec.context?.queue,
    (entry.stale || rec.stale) ? I18N.t("rec.metaStale") : "",
    rec.patchStatus === "stale" ? I18N.t("rec.patchOutdated") : "",
  ].filter(Boolean).join(" · ");
  if (live) {
    const cards = [["live-runes-card", "runePages"], ["live-spells-card", "spells"],
      ["live-skills-card", "skills"], ["live-power-card", "core"]];
    for (const [id, section] of cards) {
      const card = $(id);
      if (!card) continue;
      let note = card.querySelector(":scope > .data-source-note");
      if (!note) { note = el("details", "data-source-note"); card.appendChild(note); }
      note.replaceChildren(el("summary", "", I18N.t("rec.sources")), el("span", "", sourceText(rec.provenance?.[section])));
    }
    return;
  }
  const host = $("rec-action-meta");
  if (!host) return;
  host.querySelector(".data-provenance")?.remove();
  const details = el("details", "data-provenance");
  const summary = el("summary", "", I18N.t("rec.sources"));
  details.appendChild(summary);
  const labels = { runePages: "rec.runes", spells: "rec.spells", skills: "rec.skills", starter: "items.starting", boots: "items.boots", core: "rec.variants", late: "items.completed", itemRecommendations: "rec.itemTiers", itemPopularity: "builds.itemPopularity" };
  const list = el("dl", "data-provenance-list");
  for (const [section, label] of Object.entries(labels)) {
    const data = rec[section];
    if (!data || (Array.isArray(data) && !data.length)) continue;
    list.append(el("dt", "", I18N.t(label)), el("dd", "", sourceText(rec.provenance?.[section])));
  }
  // Versteckte Sektionen (strukturell quellenlos in ARENA/MAYHEM) bleiben in
  // der Disclosure sichtbar — Status + Grund statt Leerkarte, damit „die
  // Herkunft bleibt im Data status" nicht nur ein Versprechen ist.
  const hiddenLabels = { variants: ["rec.variants", "core"], starter: ["items.starting", "starter"], spells: ["rec.spells", "spells"], skills: ["rec.skills", "skills"] };
  for (const [elem, [label, section]] of Object.entries(hiddenLabels)) {
    if (!lastHiddenSections.has(elem)) continue;
    const state = rec.sections?.[section] || { status: "unavailable" };
    list.append(el("dt", "", I18N.t(label)),
      el("dd", "", `${state.status}${state.reason ? ` (${state.reason})` : ""}`));
  }
  details.appendChild(list);
  host.appendChild(details);
}
$("rec-act-save").addEventListener("click", () => {
  const fn = $("rec-adopt").onclick;
  if (typeof fn === "function") fn();
});
$("rec-act-live").addEventListener("click", () => switchTab("live"));
// Overlay-Aktionen landen direkt im Redesign-Overlay-Reiter; die bestehende
// Subtab-Logik bleibt die einzige Quelle für Fokus- und Sichtbarkeitszustand.
function openOverlaySettings() {
  switchTab("settings");
  document.querySelector('#settings-subtabs .subtab[data-subtab="overlay"]')?.click();
}
$("rec-act-overlay").addEventListener("click", openOverlaySettings);
$("live-act-overlay").addEventListener("click", openOverlaySettings);

// Freundlicher Erstnutzer-Leerzustand: Lupe-Illustration + Titel + Hinweistext
// (alles i18n). Wird für den „rec.empty"-Zustand gerendert; Lade-/Fehlertexte
// überschreiben den Inhalt per textContent und entfernen die Hero-Klasse.
function renderRecEmpty() {
  const box = $("rec-empty");
  box.textContent = "";
  box.classList.add("rec-empty-hero");
  box.appendChild(
    svgEl(
      "0 0 24 24",
      [
        { tag: "circle", attrs: { cx: 11, cy: 11, r: 7 } },
        { tag: "path", attrs: { d: "M21 21l-4.3-4.3" } },
      ],
      "rec-empty-icon",
      44
    )
  );
  box.appendChild(el("div", "rec-empty-title", I18N.t("rec.emptyTitle")));
  box.appendChild(el("div", "rec-empty-text", I18N.t("rec.empty")));
}

async function loadRecommendations(championId) {
  const seq = ++recSeq;
  recChampId = championId;
  let requested = browseDataContext(championId);
  lastRec = null; lastRecChampObj = null;
  lastNoRunes = modeHidesRunes(requested.position);
  lastSpellsNotApplicable = false;
  lastHiddenSections = new Set();
  matchupsHaveData = false;
  lastSyn = null;
  const recBox = $("rec-empty");
  recBox.hidden = false;
  recBox.classList.remove("rec-empty-hero");
  recBox.textContent = "";
  recBox.appendChild(stateCard("loading", "state.loading", "rec.loading"));
  recEmptyKey = null;
  $("rec-content").hidden = true;
  try {
    await LolData.loadMeta();
    if (seq !== recSeq) return;
    if (dataContextKey(requested, false) !== dataContextKey(browseDataContext(), false)) return loadRecommendations(recChampId);
    // Die Assetversion entsteht beim Kaltstart erst durch die Metadaten.
    // Nur die Nutzerauswahl muss davor unverändert geblieben sein.
    requested = browseDataContext(championId);
    const key = dataContextKey(requested);
    const current = () => seq === recSeq && key === dataContextKey(browseDataContext());
    const champ = LolData.champs[championId];
    if (!champ) throw new Error("unknown-champion");
    const proHost = $("rec-probuilds");
    proHost.innerHTML = "";
    if (requested.mode === "RIFT") {
      proHost.appendChild(stateCard("loading", "state.loading", "rec.probuildsLoading"));
      invoke("fetch_probuilds", { slug: champ.slug, championId })
        .then(pb => { if (current()) renderProBuilds(pb); })
        .catch(error => {
          if (!current()) return;
          proHost.innerHTML = "";
          const card = stateCard("error", "state.error");
          card.append(el("div", "state-card-body", I18N.t("rec.failed")), providerDiagnostic(error));
          console.warn("Pro match data:", error);
          proHost.appendChild(card);
        });
    }
    let rec = await invoke("fetch_recommendations", {
      slug: champ.slug, championId, position: requested.position,
      tier: requested.tier, region: requested.region, modeVariant: requested.modeVariant,
    });
    if (seq !== recSeq) return;
    if (!current()) return loadRecommendations(recChampId);
    if (!recommendationMatches(rec, requested)) throw new Error("incompatible-context");
    if (rec.status === "unavailable") {
      lastRec = null;
      recBox.replaceChildren(stateCard("unavailable", "rec.noCompatibleSource", null, {
        labelKey: "state.retry", onClick: () => loadRecommendations(championId),
      }));
      if (rec.diagnostics?.length) recBox.appendChild(providerDiagnostic(JSON.stringify(rec.diagnostics)));
      $("rec-content").hidden = true;
      return;
    }
    await LolData.load();
    if (seq !== recSeq) return;
    if (!current()) return loadRecommendations(recChampId);
    rec = compatibleRecommendation(rec, requested);
    lastRec = rec;
    lastRecChampObj = champ;
    renderRecommendations(rec, champ);
    renderLivePanel(rec, champ);
    if (requested.mode === "RIFT") {
      invoke("fetch_synergies", { slug: champ.slug, position: rec.position || requested.position, tier: requested.tier, region: requested.region })
        .then(syn => { if (current()) renderSynergies(syn); })
        .catch(error => { if (current()) log("Synergien: " + error); });
    }
  } catch (error) {
    if (seq !== recSeq) return;
    if (dataContextKey(requested, false) !== dataContextKey(browseDataContext(), false)) return loadRecommendations(recChampId);
    recEmptyKey = null;
    recBox.textContent = "";
    const card = stateCard("error", "state.error", null, {
      labelKey: "state.retry", onClick: () => loadRecommendations(championId),
    });
    card.insertBefore(el("p", "state-card-body", I18N.t("rec.failed")), card.lastChild);
    card.appendChild(providerDiagnostic(error));
    recBox.appendChild(card);
    log("Empfehlungen: " + error);
  }
}

// Rendering-Helfer el/imgEl/pct liegen in dom.js (geteilt). itemIconRow und
// statTag bleiben hier (empfehlungsspezifisch).
function itemIconRow(ids, withArrow) {
  const row = el("div", "icon-row");
  ids.forEach((id, i) => {
    if (withArrow && i > 0) row.appendChild(el("span", "arrow", "→"));
    // iconUrl braucht das `image`-Feld aus item.json; fehlt es (Preview-Mock,
    // oder item.json noch nicht geladen), blieb das src leer und die Zeile
    // zeigte nur Alt-Text. itemIconUrl baut die URL allein aus der ID und ist
    // genau dafür gedacht — als Rückfall, nicht als Ersatz (das image-Feld
    // trägt bei einigen Items abweichende Dateinamen).
    const url = LolData.iconUrl(id) || LolData.itemIconUrl(id);
    const item = LolData.items?.[id];
    row.appendChild(imgEl(url, "rec-item-icon", item?.name || `Item ${id}`));
    if (["arena-offer", "transformation"].includes(item?.acquisition)) row.appendChild(el("span", "item-acquisition", I18N.t(item.acquisition === "arena-offer" ? "items.acquisition.offer" : "items.acquisition.transformation")));
  });
  return row;
}

function statTag(r, opts) {
  opts = opts || {};
  // WR nur, wenn vorhanden (Pro-Builds liefern keine Winrate → kein "NaN")
  const hasWr = typeof r.winRate === "number" && isFinite(r.winRate);
  const rest = [];
  // Pickrate nur zeigen, wenn es eine echte Rate ist (0–1), nicht ein
  // roher Spiele-Zähler, den manche Provider ins selbe Feld schreiben
  if (r.pickRate > 0 && r.pickRate <= 1) rest.push(`Pick ${pct(r.pickRate)}`);
  // Spiele-Anzahl: für die kompakte Zauber-Statistik ausgeblendet (Bild 3+8),
  // bei Runen/Skill/Items dagegen behalten (nur Spells fallen weg).
  if (r.games && !opts.noGames) rest.push(`${r.games.toLocaleString(I18N.getLang())} ${I18N.t("stat.games")}`);
  // Alt-Verhalten (alle bisherigen Aufrufer): alles als EIN Textknoten.
  if (!opts.rich) {
    const parts = hasWr ? [`WR ${pct(r.winRate)}`] : [];
    return el("span", "stat", parts.concat(rest).join(" · "));
  }
  // Blitz-Chips: nur die WR-Angabe als <strong class="stat-wr"> auszeichnen,
  // damit style.css sie fett/akzentuiert setzen kann — der Rest des Chips
  // bleibt ein Textknoten. el() kann keine nackten Textknoten bauen, daher
  // hier createTextNode (kein innerHTML).
  const tag = el("span", "stat");
  if (hasWr) tag.appendChild(el("strong", "stat-wr", `WR ${pct(r.winRate)}`));
  if (rest.length) {
    if (hasWr) tag.appendChild(document.createTextNode(" · "));
    tag.appendChild(document.createTextNode(rest.join(" · ")));
  }
  return tag;
}

// skillMatrix + fullSkillOrder liegen in dom.js (geteilt mit ProBuilds).

// ---- Wiederverwendbare Sektion-Renderer (Champions- UND Live-Tab) --------
// Rune-Page im Stil der echten Anzeige (op.gg/Blitz): volles Runen-Board pro
// Seite — der Primärbaum zeigt ALLE Runen der 4 Slot-Reihen (aus
// LolData.runeTrees), gewählte werden hervorgehoben, der Rest stark abgedunkelt
// (CSS-Filter, KEINE zweite Icon-Quelle). Daneben der Sekundärbaum (nur die 3
// relevanten Slot-Reihen) und die 3 Stat-Shards als dritte Spalte. Fällt die
// Baum-Auflösung aus (runeTrees nicht geladen / unbekannte Rune-ID), rendern
// wir auf die kompakte Ansicht (nur gewählte Runen) zurück — es gehen keine
// Daten verloren.
// `headSlot` (optional): der Kopf-Container aus index.html. Ist er da, wandern
// die Keystone-Chips der ERSTEN Page neben die Bereichsüberschrift (U.GG-
// Referenz aus dem Design-Port) statt über das Board. Weitere Pages behalten
// ihre Chips inline — sonst wüsste man nicht mehr, zu welcher Seite sie gehören.
// Eine Rune-Page als eigenes Board. Wird einzeln gemountet — der frühere
// hidden-Stapel hat im Live-Grid beide Pages übereinander zentriert.
function buildRunePage(page) {
  const div = el("div", "rune-page blitz");
  const runes = page.runes || [];
  const sec = page.secondary || [];
  // Boards + Shards liegen im 3-Spalten-Grid; die Pfad-Leiste rendert
  // runeBoard() je Spalte (Handoff §3). Die Fallback-Zweige unten rendern
  // in dasselbe Grid — die Fallback-Logik selbst ist unverändert.
  const primTreeId = LolData.runes?.[runes[0]]?.tree;
  const grid = el("div", "rune-page-grid");
  const primTree = LolData.runeTrees && runes.length
    ? LolData.runeTrees.find((t) => t.id === primTreeId)
    : null;
  // Primärbaum: volles Board, falls der Baum aufgelöst ist, sonst kompakt.
  if (primTree) {
    grid.appendChild(runeBoard(primTree, runes, true));
  } else {
    const prim = el("div", "rune-tree primary");
    if (runes[0] != null) {
      prim.appendChild(imgEl(LolData.runeIconUrl(runes[0]), "rune-icon keystone", LolData.runes?.[runes[0]]?.name));
    }
    const pr = el("div", "rune-row");
    runes.slice(1).forEach((id) =>
      pr.appendChild(imgEl(LolData.runeIconUrl(id), "rune-icon", LolData.runes?.[id]?.name))
    );
    prim.appendChild(pr);
    grid.appendChild(prim);
  }
  // Sekundärbaum + Stat-Shards bilden bewusst EINE rechte Spalte: oben die
  // drei Sekundärreihen (9 Optionen), darunter die drei Shard-Reihen (9
  // Optionen). So bleiben beide Pfade symmetrisch und Shards schweben nicht
  // mehr als dritte Mini-Spalte neben dem Board.
  const secondaryStack = el("div", "rune-secondary-stack");
  if (sec.length) {
    const secTree = LolData.runeTrees
      ? LolData.runeTrees.find((t) => t.id === LolData.runes?.[sec[0]]?.tree)
      : null;
    if (secTree) {
      secondaryStack.appendChild(runeBoard(secTree, sec, false));
    } else {
      const st = el("div", "rune-tree secondary");
      const sr = el("div", "rune-row");
      sec.forEach((id) =>
        sr.appendChild(imgEl(LolData.runeIconUrl(id), "rune-icon", LolData.runes?.[id]?.name))
      );
      st.appendChild(sr);
      secondaryStack.appendChild(st);
    }
  }
  if ((page.shards || []).length) {
    secondaryStack.appendChild(runeShards(page.shards));
  }
  if (secondaryStack.childElementCount) grid.appendChild(secondaryStack);
  div.appendChild(grid);
  return div;
}

// ihre Chips inline — sonst wüsste man nicht mehr, zu welcher Seite sie gehören.
function renderRunesInto(container, rec, headSlot = null) {
  container.innerHTML = "";
  if (headSlot) headSlot.innerHTML = "";
  const pages = rec.runePages || [];
  if (!pages.length) return;
  // Seiten-Tabs (Handoff §3): Mehrere Rune-Pages dürfen nie gestapelt
  // erscheinen. Genau EINE .rune-page hängt im Container; Tab-Klick ersetzt sie.
  const tabbed = pages.length > 1 || pages.some(
    (p) => (typeof p.winRate === "number" && isFinite(p.winRate)) || p.games
  );
  let tabs = null;
  const show = (idx) => {
    const current = container.querySelector(":scope > .rune-page");
    if (current) current.remove();
    container.appendChild(buildRunePage(pages[idx]));
    if (tabs) [...tabs.children].forEach((tab, i) => {
      const active = i === idx;
      tab.classList.toggle("active", active);
      tab.setAttribute("aria-pressed", String(active));
    });
  };
  if (tabbed) {
    tabs = el("div", "rune-combos");
    pages.forEach((page, idx) => tabs.appendChild(runePageTab(page, () => show(idx))));
    if (headSlot) headSlot.appendChild(tabs);
    else container.appendChild(tabs);
  }
  show(0);
}

// Ein Seiten-Tab der Runen-Kopfzeile (Handoff §3): Keystone-Icon links, WR +
// Spielzahl rechts untereinander; Klick aktiviert die zugehörige Rune-Page.
// Zahlenformate identisch zu statTag, damit Tab und Stat-Anzeigen nicht
// auseinanderlaufen. pct() liefert den Prozentwert inklusive "%".
function runePageTab(page, onSelect) {
  const tab = el("button", "loadout-keychip");
  tab.type = "button";
  tab.setAttribute("aria-pressed", "false");
  const keystoneId = (page.runes || [])[0];
  const iconUrl = keystoneId != null ? LolData.runeIconUrl(keystoneId) : null;
  if (iconUrl) tab.appendChild(imgEl(iconUrl, null, LolData.runes?.[keystoneId]?.name));
  const col = el("div", "k-col");
  if (typeof page.winRate === "number" && isFinite(page.winRate)) {
    col.appendChild(el("span", "wr", pct(page.winRate)));
  }
  if (page.games) {
    col.appendChild(el(
      "span",
      "games",
      `${page.games.toLocaleString(I18N.getLang())} ${I18N.t("stat.games")}`
    ));
  }
  if (col.childElementCount) tab.appendChild(col);
  tab.addEventListener("click", onSelect);
  return tab;
}

// Volles Runen-Board eines Baums: je Slot-Reihe ALLE Runen (Baum -> Slots ->
// Runen aus LolData.runeTrees), gewählte (in selectedIds) erhalten `.on`.
// Primär rendert alle 4 Reihen (Slot 0 = Keystone, größer), Sekundär nur die
// 3 relevanten Reihen. Board-Name/Icon kommen aus dem Baum selbst.
// Baum-Id → Farbton-Token (tokens.css, Prototyp TREES[*].tint) für den Ring
// gewählter Runen im jeweiligen Board.
const TREE_TINT_TOKENS = {
  8000: "--tree-precision",
  8100: "--tree-domination",
  8200: "--tree-sorcery",
  8300: "--tree-inspiration",
  8400: "--tree-resolve",
};

function runeBoard(tree, selectedIds, isPrimary) {
  const board = el("div", "rune-board" + (isPrimary ? " primary" : " secondary"));
  const tintToken = TREE_TINT_TOKENS[tree.id];
  if (tintToken) board.style.setProperty("--tree-tint", `var(${tintToken})`);
  // Pfad-Leiste je Spalte (Handoff §3): alle Bäume als Icon, der eigene Baum
  // markiert, darunter der 1px-Trenner (CSS .rune-paths).
  if (LolData.runeTrees?.length) {
    const paths = el("div", "rune-paths");
    for (const t of LolData.runeTrees) {
      const cls = "rune-path-icon"
        + (t.id === tree.id ? (isPrimary ? " path-on-primary" : " path-on-secondary") : "");
      paths.appendChild(imgEl(LolData.runeIconUrl(t.id), cls, t.name));
    }
    board.appendChild(paths);
  }
  board.appendChild(el("div", "rune-board-name", tree.name));
  const slots = isPrimary ? tree.slots : tree.slots.slice(1);
  slots.forEach((slot, i) => {
    const isKeystone = isPrimary && i === 0;
    const row = el("div", "rune-slot" + (isKeystone ? " keystone" : ""));
    for (const r of slot.runes || []) {
      const on = selectedIds.indexOf(r.id) !== -1;
      const choice = el("span", "rune-option" + (on ? " is-selected" : ""));
      const cls = "rune-icon"
        + (on ? " on" : "")
        + (isKeystone ? " keystone" : "");
      choice.appendChild(imgEl(LolData.runeIconUrl(r.id), cls, r.name));
      if (on) {
        const mark = el("span", "rune-selected-mark", "✓");
        mark.setAttribute("aria-hidden", "true");
        choice.appendChild(mark);
      }
      row.appendChild(choice);
    }
    board.appendChild(row);
  });
  return board;
}

// Stat-Shard-Board: drei Reihen à drei Optionen. `shardIds` ist positions-
// gebunden [offense, flex, defense]; deshalb wird pro Reihe verglichen statt
// `includes()` — 5008/5001 kommen absichtlich in mehreren Reihen vor.
function runeShards(shardIds) {
  const col = el("div", "rune-shards");
  LolData.SHARD_ROWS.forEach((ids, rowIndex) => {
    const row = el("div", "rune-shard-row");
    const selected = Number(shardIds[rowIndex]);
    ids.forEach((id) => {
      const on = id === selected;
      const choice = el("span", "rune-shard-option" + (on ? " is-selected" : ""));
      const url = LolData.runeShardIconUrl(id);
      const label = LolData.SHARDS[id] || `Shard ${id}`;
      if (url) choice.appendChild(imgEl(url, "shard-icon" + (on ? " on" : ""), label));
      else choice.appendChild(el("span", "shard-dot" + (on ? " on" : ""), label));
      if (on) {
        const mark = el("span", "rune-selected-mark", "✓");
        mark.setAttribute("aria-hidden", "true");
        choice.appendChild(mark);
      }
      row.appendChild(choice);
    });
    col.appendChild(row);
  });
  return col;
}

function renderSpellsInto(container, rec) {
  container.innerHTML = "";
  // Zeilen-Optik aus dem Design-Port: gerahmte Paar-Zeilen statt nackter Liste.
  container.classList.add("loadout-spellrows");
  for (const s of rec.spells || []) {
    const div = el("div", "spell-row loadout-spells");
    const icons = el("div", "spell-icons");
    const names = [];
    for (const id of s.ids || []) {
      const spell = LolData.spells?.[id];
      icons.appendChild(imgEl(LolData.spellIconUrl(id), "spell-icon", spell?.name));
      if (spell?.name) names.push(spell.name);
    }
    div.appendChild(icons);
    // ABWEICHUNG vom Design: das Artefakt zeigt die Zauber nur als Icons und
    // legt die Namen in title/alt. Das Label bleibt hier trotzdem sichtbar —
    // feature-regressions.test.mjs sichert es ausdrücklich ab ("UI-Politur
    // hält Spell-Labels stabil"). Ein abgesichertes Feature still zu streichen
    // wäre schlechter als diese dokumentierte Abweichung.
    if (names.length) div.appendChild(el("span", "spell-label", names.join(" · ")));
    // WR% + Spiele-Zahl (op.gg-Vorbild): Spell-Kombis tragen pickRate/winRate/
    // games im rec-Objekt (top_rates liefert games). Als eigene Chips statt als
    // statTag, damit die Zeile dem Runen-/Skill-Kopf optisch entspricht.
    const hasWr = typeof s.winRate === "number" && isFinite(s.winRate);
    if (hasWr) div.appendChild(el("span", "wr", pct(s.winRate)));
    if (s.games) {
      div.appendChild(el(
        "span",
        "games",
        `${s.games.toLocaleString(I18N.getLang())} ${I18N.t("stat.games")}`
      ));
    }
    container.appendChild(div);
  }
}

// `headSlot` (optional): trägt WR-Chip und Klartext-Erklärung neben die
// Bereichsüberschrift, damit das Grid darunter die volle Breite bekommt.
function renderSkillsInto(container, rec, champ, headSlot = null) {
  container.innerHTML = "";
  if (headSlot) headSlot.innerHTML = "";
  if (rec.skills && rec.skills.priority?.length) {
    const p = rec.skills.priority;
    // Kopf: WR-Chip + Erklärsatz. Ohne Slot bleibt beides über dem Grid —
    // die Champions-/Live-Ansicht liefert den Slot, ProBuilds nicht.
    const head = headSlot || container;
    const hasWr = typeof rec.skills.winRate === "number" && isFinite(rec.skills.winRate);
    if (hasWr || rec.skills.games) {
      const chip = el("div", "loadout-chip");
      if (hasWr) chip.appendChild(el("span", "wr", pct(rec.skills.winRate)));
      if (rec.skills.games) {
        chip.appendChild(el(
          "span",
          "games",
          `${rec.skills.games.toLocaleString(I18N.getLang())} ${I18N.t("stat.games")}`
        ));
      }
      head.appendChild(chip);
    }
    const expl = I18N.t("rec.skillPriority").replace("{skills}", p.join(" → "));
    head.appendChild(el("div", "skill-expl", expl));

    // Hauptteil (U.GG-Referenz): links die Max-Prioritätskette als Ability-
    // Kacheln, rechts ein 18×4-Raster mit Ability-Icon als Zeilenkopf. Vorher
    // war es eine Nummernkopfzeile über vier Zeilen — die Zuordnung Zeile ↔
    // Fähigkeit musste man sich über die Buchstabenspalte erschließen.
    const wrap = el("div", "loadout-skill");
    const prio = el("div", "loadout-skill-prio");
    prio.setAttribute("aria-label", `${I18N.t("rec.skillPrioAria")}: ${p.join(" › ")}`);
    p.forEach((k, i) => {
      if (i > 0) {
        const sep = el("span", "sep", "›");
        sep.setAttribute("aria-hidden", "true");
        prio.appendChild(sep);
      }
      const icon = abilityIconUrl(champ, k);
      if (icon) {
        // Ability-Farbe über Klassen (--ability-*), nicht Inline-Styles —
        // Eck-Badge in der Ability-Fläche, Icon-Rand im selben Ton (Handoff §3).
        const box = el("span", "abil-k abil-" + k.toLowerCase());
        const img = imgEl(icon, null, k);
        const badge = el("b", null, k);
        box.append(img, badge);
        prio.appendChild(box);
      } else {
        prio.appendChild(el("span", `skill-key sk-${k}`, k));
      }
    });

    const grid = el("div", "loadout-skill-grid");
    grid.setAttribute("role", "img");
    grid.setAttribute("aria-label", I18N.t("rec.skillGridAria"));
    // Kopfzeile: Champion-Icon + die Levelnummern 1–18.
    const lvRow = el("div");
    // Aus dem Slug gebaut, nicht über LolData.champIconUrl: das rec-`champ`
    // stammt aus LolData.champs[id] und trägt slug/name, aber KEINE id.
    const champUrl = champ?.slug && LolData.version
      ? `https://ddragon.leagueoflegends.com/cdn/${LolData.version}/img/champion/${champ.slug}.png`
      : null;
    if (champUrl) lvRow.appendChild(imgEl(champUrl, "g-head champ", champ?.name));
    else lvRow.appendChild(el("span", "g-head"));
    for (let n = 1; n <= 18; n++) lvRow.appendChild(el("span", "loadout-skill-lv", String(n)));
    grid.appendChild(lvRow);
    // Je Fähigkeit eine Zeile; genommene Level tragen die bestehenden
    // .rsm-cell-Klassen, damit die vorhandene Färbung unverändert greift.
    const full = fullSkillOrder(rec.skills.order, p);
    for (const key of ["Q", "W", "E", "R"]) {
      const row = el("div");
      const icon = abilityIconUrl(champ, key);
      if (icon) {
        const img = imgEl(icon, "g-head", key);
        img.style.borderColor = `var(--sk-${key.toLowerCase()})`;
        row.appendChild(img);
      } else {
        row.appendChild(el("span", `g-head-fallback rsk-${key}`, key));
      }
      for (let lvl = 0; lvl < 18; lvl++) {
        const taken = full[lvl] === key;
        row.appendChild(el("span", `rsm-cell${taken ? ` on rsk-${key}` : ""}`, taken ? key : ""));
      }
      grid.appendChild(row);
    }
    wrap.append(prio, grid);
    container.appendChild(wrap);
  } else {
    container.appendChild(stateCard("nodata", "state.nodata", "rec.sectionUnavailable"));
  }
}

// Eine Quelle fuer Ability-Bilder: championFull.json traegt die echten
// Dateinamen. Viele Champions (z. B. Nautilus) folgen NICHT dem frueher
// geratenen `{Champion}{Taste}.png`-Muster.
function abilityIconUrl(champ, key) {
  return LolData.abilityIconUrl(champ, key);
}

// recSkillMatrix() stand hier: die alte Level-Matrix mit Nummernkopf über vier
// Ability-Zeilen. Sie wurde vom 18×4-Raster in renderSkillsInto abgelöst (der
// Zeilenkopf trägt jetzt das Ability-Icon statt eines Buchstabens) und hatte
// danach keinen Aufrufer mehr — entfernt statt tot liegen zu lassen.
// Die Zellklassen `.rsm-cell`/`.rsk-*` leben weiter: das neue Raster nutzt sie,
// damit die bestehende Färbung unverändert greift. Das geteilte skillMatrix()
// in dom.js ist davon unberührt (ProBuild-Detail rendert weiter das Alt-Layout).

// Gemeinsamer Item-Renderer (Champions- UND Live-Tab). Vier klar betitelte
// Sektionen (op.gg/Blitz-Vorbild) aus den vorhandenen rec-Feldern:
//   'Starting Items'   ← rec.starter
//   'Build Order'      ← rec.core   (Reihenfolge mit Pfeil-Separator)
//   'Completed Items'  ← rec.boots
//   'Situational Items'← rec.late
// Fehlt eine Kategorie im rec, wird ihre Sektion ausgeblendet (es wird nichts
// erfunden). interactive=true (Champions-Tab): Core-Zeilen sind anwählbar —
// Klick wählt den Core, der beim „Als Build speichern" übernommen wird — und
// verdrahtet den prominenten Übernahme-Knopf ($("rec-adopt")). interactive=
// false (Live-Tab, Default): read-only, erste Core-Zeile optisch hervorgehoben,
// keine Klick-Logik und der Adopt-Knopf wird nicht angefasst.
// Versteckter Live-Kompatibilitäts-Host: keine zweite interaktive Core-Auswahl.
function renderItemsInto(container, rec) {
  container.replaceChildren();
  for (const [label,rows] of [["items.starting",rec.starter],["rec.variants",rec.core],["items.completed",rec.boots],["items.prismatic",rec.prism],["items.situational",rec.late?.length?[{ids:rec.late}]:[]]]) {
    if (!rows?.length) continue;
    const group=el("div","item-group");
    group.appendChild(el("div","item-group-label",I18N.t(label)));
    const options=el("div");
    renderItemOptions(options, rows, rec);
    group.appendChild(options);
    container.appendChild(group);
  }
}

function renderRecommendations(rec, champ) {
  // aktualisiert) wurden entfernt; der Patch erscheint einmal global im Header.
  // Alt-Modi nutzen diese Fläche für Item-Build-Varianten statt Rune-Pages.
  lastNoRunes = modeHidesRunes(rec.position || recPos);
  lastSpellsNotApplicable = rec.sections?.spells?.status === "not-applicable";
  // Strukturell leere Sektionen im ARENA/MAYHEM-Modus ausblenden (s.
  // lastHiddenSections-Kommentar). "completed" bleibt unangetastet: dort
  // übernehmen die Published Item Tiers die Fläche.
  lastHiddenSections = new Set();
  if (["ARENA", "MAYHEM"].includes(rec.position || recPos)) {
    for (const [elem, section] of [["variants", "core"], ["starter", "starter"], ["spells", "spells"], ["skills", "skills"]]) {
      const status = rec.sections?.[section]?.status;
      // item-context-unverified ist vorübergehend (Item-Kontext ungeprüft)
      // und bleibt als sichtbare Leer-/Fehlerkarte stehen — versteckt wird
      // nur strukturelle Quellenlosigkeit.
      if (status === "not-applicable"
        || (status === "unavailable" && rec.sections?.[section]?.reason !== "item-context-unverified")) {
        lastHiddenSections.add(elem);
      }
    }
  }
  // Lane-Tabs auf tatsächlich geladene Lane setzen (AUTO-Auflösung zeigen)
  document.querySelectorAll(".pos-tab").forEach((t) =>
    t.classList.toggle(
      "active",
      recPos === "AUTO" ? t.dataset.pos === "AUTO" : t.dataset.pos === rec.position
    )
  );
  // Erst nach der Provider-Antwort ist AUTO auf eine echte Lane aufgelöst.
  // So fragt Trends nie irrtümlich eine nicht vorhandene AUTO-Route ab.
  window.ChampionTrends?.setContext({
    championId: recChampId,
    name: champ.name,
    position: rec.position || recPos,
    tier: recTier(),
  });

  renderRunesInto($("rec-runes"), rec, $("rec-rune-head"));
  // Versteckte Sektionen leeren statt veralteten Inhalt zu behalten (ARAM-
  // Restbestand würde im DOM bleiben); sichtbare Sektionen rendern frisch —
  // die Renderer malen sonst selbst „No Data Yet“-Karten in die
  // ausgeblendeten Flächen.
  for (const [elem, hostId] of [["spells", "rec-spells"], ["skills", "rec-skills"], ["variants", "rec-variants-list"], ["starter", "rec-starter"]]) {
    if (lastHiddenSections.has(elem)) $(hostId).replaceChildren();
  }
  if (lastHiddenSections.has("variants")) {
    // Ahnen-Zustand zurücksetzen: adopt.hidden/onclick kommen aus dem
    // vorherigen Render und renderBuildVariantsInto läuft hier nicht.
    const adopt = $("rec-adopt");
    if (adopt) { adopt.hidden = true; adopt.onclick = null; }
  }
  if (lastHiddenSections.has("skills")) $("rec-skill-head")?.replaceChildren();
  if (!lastHiddenSections.has("spells")) renderSpellsInto($("rec-spells"), rec);
  if (!lastHiddenSections.has("skills")) renderSkillsInto($("rec-skills"), rec, champ, $("rec-skill-head"));
  if (!lastHiddenSections.has("variants")) renderBuildVariantsInto($("rec-variants-list"), rec);
  if (!lastHiddenSections.has("starter")) renderItemOptions($("rec-starter"), rec.starter || []);
  renderItemOptions($("rec-completed"), [
    ...(rec.boots || []), ...(rec.prism || []),
    ...(rec.late?.length ? [{ids: rec.late}] : []),
  ]);

  const tiers = rec.itemRecommendations || [];
  if (tiers.length) {
    const host = $("rec-completed");
    host.append(el("h3", "", I18N.t("rec.itemTiers")), el("p", "settings-hint", I18N.t("rec.itemTiersHint")));
    // Provider-Rating als geordnetes Tier-Ranking (Nutzerbefund 2026-09-25):
    // Gruppen S→D, Unbekannt zuletzt; innerhalb der Gruppe bleibt die
    // Provider-Reihenfolge. Bleibt ausdrücklich kein Kaufhäufigkeits- oder
    // Build-Reihenfolge-Signal (D-61) — der Hint oben erklärt es.
    const byTier = new Map();
    for (const item of tiers) {
      const key = item.tier || "?";
      if (!byTier.has(key)) byTier.set(key, []);
      byTier.get(key).push(item);
    }
    const scroll = el("div", "rec-item-tiers-scroll");
    scroll.tabIndex = 0;
    // role=region macht das aria-label gültig (axe: aria-prohibited-attr auf
    // generischen div) und markiert den Port als navigierbare Region.
    scroll.setAttribute("role", "region");
    scroll.setAttribute("aria-label", I18N.t("rec.itemTiers"));
    for (const tier of ["S", "A", "B", "C", "D", "?"]) {
      const rows = byTier.get(tier);
      if (!rows?.length) continue;
      const group = el("div", "rec-item-tier-group");
      const heading = el("div", "rec-item-tier-heading");
      heading.append(
        el("span", `tier-badge t-${tier}`, tier === "?" ? "–" : tier),
        el("span", "rec-item-tier-label",
          replaceTokens(I18N.t("rec.itemTierGroup"), { tier: tier === "?" ? "–" : tier })),
        el("span", "rec-item-tier-count", String(rows.length))
      );
      group.appendChild(heading);
      for (const item of rows) {
        const row = el("div", "item-line");
        row.append(itemIconRow([item.id], false));
        group.appendChild(row);
      }
      scroll.appendChild(group);
    }
    host.appendChild(scroll);
  }
  for (const [id, section] of [["rec-variants-list", "core"], ["rec-starter", "starter"], ["rec-completed", "late"], ["rec-spells", "spells"], ["rec-skills", "skills"]]) {
    const host = $(id);
    // Modusbedingt nicht anwendbare Sektionen (z. B. Arena-Spells) bleiben
    // leer und werden von applyElementVisibility ausgeblendet — keine
    // „No Data Yet“-Karte für etwas, das der Modus nicht hat. Dasselbe gilt
    // für strukturell quellenlose Sektionen in ARENA/MAYHEM.
    if (rec.sections?.[section]?.status === "not-applicable") continue;
    const elem = { core: "variants", starter: "starter", late: "completed", spells: "spells", skills: "skills" }[section];
    if (lastHiddenSections.has(elem)) continue;
    if (!host.childElementCount || (section === "core" && !rec.core?.length) || (section === "skills" && !rec.skills)) {
      host.replaceChildren(stateCard("nodata", "state.nodata", "rec.sectionUnavailable"));
      host.dataset.dataState = rec.sections?.[section]?.status || "unavailable";
    }
  }
  // Sichtbarkeit bleibt pro Sektion; echte Teildaten überleben fehlende Abschnitte.
  applyElementVisibility();

  // Aktionsleiste: Meta-Zeile (Provider · Patch · Lane) + Save nur mit Core
  updateRecActionMeta(rec);
  $("rec-act-save").hidden = !(rec.core && rec.core.length);

  $("rec-empty").hidden = true;
  $("rec-content").hidden = false;
}

// Live-Tab: dieselbe Empfehlung kompakt. Existiert ein Favorit-Build für den
// Champion, wird NUR dieser gezeigt (Spec #4), sonst Runen/Spells/Skills/Items.
// Aus einem gespeicherten Pro-Build (probuildstats-Match) ein rec-artiges
// Objekt bauen, damit Runen/Spells/Skills/Items identisch gerendert werden.
function recFromPro(pro) {
  const order = (pro.skillOrder || []).filter(Boolean);
  const counts = {};
  const priority = [];
  for (const k of order) {
    if (k === "R") continue;
    counts[k] = (counts[k] || 0) + 1;
    if (counts[k] === 5 && !priority.includes(k)) priority.push(k);
  }
  for (const k of ["Q", "W", "E"]) if (!priority.includes(k)) priority.push(k);
  const r = pro.runes || {};
  return {
    provider: "ProBuild",
    position: "",
    patch: "",
    runePages: [{ runes: r.primary || [], secondary: r.secondary || [], shards: r.shards || [] }],
    spells: (pro.spells || []).length ? [{ ids: pro.spells }] : [],
    skills: { priority, order },
    starter: [],
    core: (pro.finalBuild || []).length ? [{ ids: pro.finalBuild }] : [],
    boots: [],
    late: [],
  };
}

// Redesign-2026-Live-Karten: spezialisierte, datengetriebene Darstellungen.
// Die Champions-Ansicht behaelt bis Step 5 ihre bestehenden Container; diese
// Helfer bedienen zunaechst nur die Live-Hosts.
function renderLiveSpellCombos(rec) {
  const host = $("live-spells");
  host.textContent = "";
  const combos = (rec?.spells || []).slice(0, 2);
  if (!combos.length) {
    setDashboardCardRuntimeVisible("live-spells-card", false);
    return;
  }
  const list = el("div", "live-spell-list");
  combos.forEach((combo, index) => {
    const row = el("div", "live-spell-combo" + (index === 0 ? " active" : ""));
    const icons = el("div", "live-spell-icons");
    const names = [];
    for (const id of combo.ids || []) {
      const spell = LolData.spells?.[id];
      names.push(spell?.name || String(id));
      icons.appendChild(imgEl(LolData.spellIconUrl(id), null, spell?.name || String(id)));
    }
    const copy = el("div", "live-spell-copy");
    copy.append(
      el("span", "live-spell-name", names.join(" · ")),
      el("span", "live-spell-note", I18N.t("live.spellRationale"))
    );
    const stats = el("div", "live-spell-stats");
    if (Number.isFinite(combo.pickRate)) stats.appendChild(el("span", "live-spell-pick", pct(combo.pickRate)));
    if (Number.isFinite(combo.winRate)) stats.appendChild(el("span", "live-spell-wr", pct(combo.winRate)));
    row.append(icons, copy, stats);
    list.appendChild(row);
  });
  host.appendChild(list);
  setDashboardCardRuntimeVisible("live-spells-card", true);
}

function renderLivePowerSpikes(rec) {
  const host = $("live-power-spikes");
  const meta = $("live-power-meta");
  host.textContent = "";
  meta.textContent = "";
  const primary = rec?.core?.[0];
  const candidates = [...(primary?.ids || []), ...(rec?.late || [])];
  const seen = new Set();
  const ids = candidates.filter((id) => id && !seen.has(id) && seen.add(id)).slice(0, 4);
  if (!ids.length) {
    setDashboardCardRuntimeVisible("live-power-card", false);
    return;
  }
  if (Number.isFinite(primary?.winRate) || primary?.games) {
    const parts = [];
    if (recommendationMode(rec) !== "ARENA" && Number.isFinite(primary?.winRate)) parts.push(pct(primary.winRate));
    if (primary?.games) parts.push(primary.games.toLocaleString(I18N.getLang()) + " " + I18N.t("stat.games"));
    meta.textContent = parts.join(" · ");
  }
  ids.forEach((id, index) => {
    const item = LolData.items?.[id];
    const fallback = "Item " + id;
    const row = el("div", "live-power-row");
    row.append(
      imgEl(LolData.iconUrl(id) || LolData.itemIconUrl(id), null, item?.name || fallback),
      el("span", null, item?.name || fallback),
      el("span", null, item?.gold ? item.gold.toLocaleString(I18N.getLang()) + " g" : "#" + (index + 1))
    );
    host.appendChild(row);
  });
  setDashboardCardRuntimeVisible("live-power-card", true);
}

function liveBuildLabel(liveName) {
  const source = LolData.activeBuildSource(liveName);
  if (source.champId != null) {
    const favorite = LolData.getFavoriteBuild(source.champId);
    if (favorite?.build?.name) return "★ " + favorite.build.name;
    const builds = LolData.getBuilds();
    const container = builds.perChamp?.[source.champId];
    const active = container?.builds?.[container.active];
    if (active?.name) return "★ " + active.name;
  }
  return I18N.t("live.activeBuild");
}

// Live-Empfehlung: zeigt IMMER volle Sektionen (Runen/Spells/Skills/Items +
// Matchups). Existiert ein favorisierter Pro-Build, erscheint eine Leiste zum
// Umschalten zwischen normaler Empfehlung und dem Pro-Build.
function renderLivePanel(rec, champ) {
  if (activeMatchContext) {
    rec = lastLiveRec; champ = lastLiveRecChamp;
    if (!recommendationMatches(rec, activeMatchContext) || !champ) return;
  }
  if (!rec || !champ) return;
  const context = activeMatchContext || browseDataContext(rec.championId ?? recChampId);
  const fav = LolData.getFavoriteBuild(context.championId);
  const hasPro = context.mode === "RIFT" && !!(fav && fav.build.pro);
  const bar = $("live-source");
  if (hasPro) {
    if (liveSource !== "rec" && liveSource !== "fav") liveSource = "fav";
    bar.hidden = false;
    bar.textContent = "";
    const makeSourceButton = (id, label) => {
      const button = el("button", "live-src-btn" + (liveSource === id ? " on" : ""), label);
      button.addEventListener("click", () => {
        liveSource = id;
        renderLivePanel(lastRec || rec, lastRecChampObj || champ);
      });
      return button;
    };
    bar.append(makeSourceButton("rec", I18N.t("rec.recommendation")), makeSourceButton("fav", "★ " + fav.build.name));
  } else {
    bar.hidden = true;
    liveSource = "rec";
  }

  const usePro = hasPro && liveSource === "fav";
  const effective = usePro ? recFromPro(fav.build.pro) : rec;
  $("live-rec-meta").textContent = usePro
    ? "★ " + fav.build.name
    : (champ.name + " " + (rec.position || "")).trim();

  // Nutzerentscheid 2026-09-01: In Alt-Modi entfällt die Live-Runenkarte
  // vollständig; die bestehende Variantenkarte übernimmt ihren Zweck.
  const hideRunes = context.mode !== "RIFT"; // ARAM-UI bewusst verborgen, nicht spielbedingt deaktiviert.
  if (hideRunes) {
    setDashboardCardRuntimeVisible("live-runes-card", false);
  } else {
    renderRunesInto($("live-runes"), effective, $("live-rune-head"));
    setDashboardCardRuntimeVisible(
      "live-runes-card",
      Array.isArray(effective.runePages) && effective.runePages.length > 0
    );
  }

  renderSkillsInto($("live-skills"), effective, champ, $("live-skill-head"));
  setDashboardCardRuntimeVisible("live-skills-card", !!effective.skills?.priority?.length);
  renderLiveSpellCombos(effective);
  renderLivePowerSpikes(effective);
  renderItemsInto($("live-items"), effective);
  renderLiveBuildVariants(effective);
  renderLiveAugments(champ);
  renderLiveMatchups();
  renderLiveComp();
  renderRecommendationProvenance(effective, true);
  window.LoadingView?.sync();

  // Kompatibilitaets-Aktion fuer den bestehenden Adopt-Handler: unsichtbar,
  // aber funktional fuer Tastatur-/Automationspfade ausserhalb des Boards.
  const liveSave = $("live-act-save");
  const canSave = !usePro && !!(effective.core && effective.core.length);
  liveSave.hidden = !canSave;
  liveSave.onclick = canSave ? () => adoptBuild(effective, effective.core[0]) : null;

  syncLiveBoardVisibility();
  $("live-empty").hidden = !$("live-rec").hidden;
  updateGoldTarget(lastGold);
}

function renderItemOptions(host, options, rec = lastRec) {
  host.replaceChildren();
  for (const option of options) {
    if (!Array.isArray(option?.ids) || !option.ids.length) continue;
    const row = el("div", "item-line");
    row.append(itemIconRow(option.ids, false));
    const stats = recommendationMode(rec) === "ARENA" ? { ...option, winRate: null } : option;
    if (Number.isFinite(stats.winRate) || Number.isFinite(stats.pickRate) || stats.games > 0) row.append(statTag(stats));
    host.appendChild(row);
  }
}

function renderBuildVariantsInto(container, rec, headSlot = null) {
  if (!container) return;
  container.replaceChildren();
  if (headSlot) headSlot.replaceChildren();
  const cores = Array.isArray(rec?.core) ? rec.core : [];
  const interactive = container.id === "rec-variants-list";
  const adopt = interactive ? $("rec-adopt") : null;
  if (adopt) { adopt.hidden = !cores.length; adopt.onclick = null; }
  if (!cores.length) { container.appendChild(stateCard("nodata", "state.nodata")); return; }
  // Reale Quellkombinationen behalten neutrale Varianten-Namen.
  const keys = cores.map((core) => (core.ids || []).join(","));
  let selected = Math.max(0, keys.indexOf(container.dataset.selectedCore));
  const cards = [];
  const select = (index) => {
    selected = index;
    container.dataset.selectedCore = keys[index];
    cards.forEach((card, i) => {
      card.classList.toggle("primary", i === index);
      if (interactive) card.setAttribute("aria-pressed", String(i === index));
    });
    if (adopt) adopt.onclick = () => adoptBuild(rec, cores[index]);
  };
  cores.forEach((core, index) => {
    const card = el(interactive ? "button" : "div", "build-variant");
    if (interactive) { card.type = "button"; card.addEventListener("click", () => select(index)); }
    const head = el("span", "build-variant-head");
    const label = I18N.t("live.variantN").replace("{n}", String(index + 1));
    head.appendChild(el("span", "build-variant-name", label));
    if (Number.isFinite(core.winRate) || core.games > 0) head.appendChild(statTag(recommendationMode(rec) === "ARENA" ? { ...core, winRate: null } : core, {rich: true}));
    card.append(head, itemIconRow(core.ids || [], currentMode() !== "mayhem"));
    cards.push(card);
    container.appendChild(card);
  });
  select(selected);
}

function renderLiveBuildVariants(rec) {
  const sec = $("live-variants");
  const list = $("live-variants-list");
  if (!sec || !list) return;
  // Gate auf den Spielmodus (nicht nur das Body-Flag) — konsistent zu hideRunes.
  const alt = ["ARAM", "MAYHEM", "ARENA"].includes(recommendationMode(rec));
  const cores = Array.isArray(rec?.core) ? rec.core.slice(0, 3) : [];
  if (!alt || cores.length < 2) {
    sec.hidden = true;
    list.innerHTML = "";
    return;
  }
  list.innerHTML = "";
  // Reale Quellkombinationen behalten neutrale Varianten-Namen.
  cores.forEach((c, i) => {
    const card = el("div", "build-variant" + (i === 0 ? " primary" : ""));
    const head = el("div", "build-variant-head");
    const label = I18N.t("live.variantN").replace("{n}", String(i + 1));
    head.appendChild(el("span", "build-variant-name", label));
    // Leer-Guard wie in comboChip: ohne WR/Games hinge hier ein leerer Chip.
    const hasStats = Number.isFinite(c?.winRate) || !!c?.games;
    if (hasStats && typeof statTag === "function") head.appendChild(statTag(recommendationMode(rec) === "ARENA" ? { ...c, winRate: null } : c, { rich: true }));
    card.appendChild(head);
    if (typeof itemIconRow === "function") {
      card.appendChild(itemIconRow(c.ids || [], currentMode() !== "mayhem"));
    }
    list.appendChild(card);
  });
  sec.hidden = false;
}

function renderLiveAugmentList(augments) {
  const sec = $("live-augments");
  const list = $("live-augments-list");
  if (!sec || !list) return;
  list.innerHTML = "";
  const rows = (augments || []).filter((a) => a && a.name).slice(0, 9);
  if (!rows.length) {
    sec.hidden = true;
    return;
  }
  for (const a of rows) {
    const row = el("div", "live-augment");
    if (a.icon) row.appendChild(imgEl(a.icon, "", a.name));
    const txt = el("span");
    txt.appendChild(document.createTextNode(a.name));
    if (a.tier) txt.appendChild(el("span", "live-augment-tier", String(a.tier)));
    row.appendChild(txt);
    list.appendChild(row);
  }
  sec.hidden = false;
}

let liveAugmentKey = "", liveAugmentRetryAt = 0;
function renderLiveAugments(champ) {
  const sec = $("live-augments");
  const context = activeMatchContext;
  const key = dataContextKey(context);
  if (!context || !["ARENA", "MAYHEM"].includes(context.mode)) {
    liveAugmentSeq++; liveAugmentKey = ""; sec.hidden = true; return;
  }
  if (key === liveAugmentKey && Date.now() < liveAugmentRetryAt) return;
  liveAugmentKey = key; liveAugmentRetryAt = Date.now() + 60_000;
  const seq = ++liveAugmentSeq;
  sec.hidden = true;
  const mode = context.mode.toLowerCase();
  const variant = context.modeVariant;
  if (!variant) {
    $("live-augments-list").replaceChildren(stateCard("nodata", "rec.sources", "rec.variantUnknown"));
    sec.hidden = false;
    return;
  }
  invoke("fetch_champion_augment_tiers", { championId: context.championId, mode, modeVariant: variant })
    .then(data => {
      if (seq !== liveAugmentSeq || key !== dataContextKey(activeMatchContext) || data?.championId !== context.championId || data.mode !== mode || data.modeVariant !== variant) return;
      liveAugmentRetryAt = Date.now() + Math.min(3600, Number(data.ttlSeconds) || 300) * 1000;
      renderLiveAugmentList(data.augments || []);
      if (!data.augments?.length) {
        $("live-augments-list").replaceChildren(stateCard("nodata", "rec.sources", "rec.sectionUnavailable"));
        sec.hidden = false;
      }
    }).catch(() => {
      if (seq !== liveAugmentSeq) return;
      $("live-augments-list").replaceChildren(stateCard("error", "state.error", "rec.sectionUnavailable"));
      sec.hidden = false;
    });
}

// Team-Comp-Block des Draft-Boards: Warnungen (comp.*, Schwellen im Backend)
// + Prognose + Trait-Vergleich. Der Block zeigt sich nur mit mindestens einem
// echten Inhalt — nie als leere Karte. Wird auch beim Sprachwechsel neu
// aufgebaut (onI18nApply), weil alle Texte dynamisch sind.
function renderLiveComp() {
  const sec = $("draft-comp");
  const box = $("draft-comp-warnings");
  if (!sec || !box) return;
  const warnings = lastDraftIntel?.warnings || [];
  box.innerHTML = "";
  for (const key of warnings) {
    box.appendChild(el("div", "comp-warning", I18N.t(key)));
  }
  const hasPrediction = renderGamePrediction(lastDraftIntel?.ally, lastDraftIntel?.enemy);
  const hasTraits = renderDraftTraitCompare(lastDraftIntel?.ally, lastDraftIntel?.enemy);
  sec.hidden = !(warnings.length || hasPrediction || hasTraits);
  syncDraftBoardVisibility();
}

// Trait-Vergleich beider Teams als eine Zeile je Trait: „2 Engage 1", die
// größere Seite hervorgehoben. Nur mit bekannten Champs auf BEIDEN Seiten —
// bei 0 aufgedeckten Picks sind die Zähler nicht belastbar.
function renderDraftTraitCompare(ally, enemy) {
  const host = $("draft-traits");
  if (!host) return false;
  host.innerHTML = "";
  const rows = LolData.draftTeamKnown(ally) > 0 && LolData.draftTeamKnown(enemy) > 0
    ? LolData.draftTraitCompare(ally, enemy)
    : null;
  if (!rows) {
    host.hidden = true;
    return false;
  }
  for (const row of rows) {
    const cell = el("div", "draft-trait-cell");
    cell.title = `${I18N.t("draft.ally")} ${row.ally} · ${I18N.t("draft.enemy")} ${row.enemy}`;
    cell.append(
      el("span", "draft-trait-n ally" + (row.edge > 0 ? " edge" : ""), String(row.ally)),
      el("span", "draft-trait-name", I18N.t(`trait.${row.key}`)),
      el("span", "draft-trait-n enemy" + (row.edge < 0 ? " edge" : ""), String(row.enemy))
    );
    host.appendChild(cell);
  }
  host.hidden = false;
  return true;
}


// Die op.gg-Antwort ist auf die angefragte/erkannte Rolle gescoped. Ältere
// Cache-Einträge hatten die Position nur am Response, neuere zusätzlich pro
// Counter. Beides wird hier vereinheitlicht. Bei ADC bleiben Synergien strikt
// auf SUPPORT — keine Mid-/Jungle-Duo-Einträge in der Botlane-Liste.
function scopedMatchupData(syn, role = null) {
  const activeRole = role || (recPos === "AUTO" ? (lastRec?.position || syn?.position) : recPos);
  return LolData.scopeMatchups(syn, activeRole);
}

// Geteilte Matchup-Karte (Live + Champions): Favored | Counters, max. 4 je Seite.
function splitMatchupSides(scoped) {
  const favored = scoped.favored.length
    ? scoped.favored
    : scoped.counters.filter((entry) => Number(entry.winRate) >= 0.5).sort((a, b) => b.winRate - a.winRate);
  const counters = scoped.counters.filter((entry) => !favored.includes(entry));
  return { favored, counters };
}

function fillMatchupSide(host, entries) {
  if (!host) return false;
  host.textContent = "";
  const list = el("div", "live-matchup-list");
  for (const entry of entries.slice(0, 4)) {
    const id = Number(entry.championId);
    const champion = LolData.champById(id);
    const row = el("div", "live-matchup-row");
    const copy = el("span", "live-matchup-copy");
    copy.append(
      el("span", "live-matchup-name", champion?.name || String(id)),
      el("span", "live-matchup-games", entry.games ? entry.games.toLocaleString(I18N.getLang()) + " " + I18N.t("stat.games") : "–")
    );
    row.append(
      imgEl(LolData.champIconUrl(id), null, champion?.name || String(id)),
      copy,
      el("span", "live-matchup-wr", Number.isFinite(entry.winRate) ? pct(entry.winRate) : "–")
    );
    list.appendChild(row);
  }
  host.appendChild(list);
  return entries.length > 0;
}

function mountMatchupsCard(ids, syn, role = null) {
  const scoped = scopedMatchupData(syn, role);
  const sides = splitMatchupSides(scoped);
  const hasFavored = fillMatchupSide($(ids.favored), sides.favored);
  const hasCounters = fillMatchupSide($(ids.counters), sides.counters);
  const favoredCol = $(ids.favoredCol);
  const countersCol = $(ids.countersCol);
  if (favoredCol) favoredCol.hidden = !hasFavored;
  if (countersCol) countersCol.hidden = !hasCounters;
  const meta = $(ids.meta);
  if (meta) {
    // Handoff §3: Tag als "Mid · Emerald+" — Rollen-Label (pos.*) und
    // Rang-Label (RANK_OPTIONS) statt der Rohwerte "MID · emerald".
    const roleKey = {
      TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", MIDDLE: "pos.mid",
      ADC: "pos.adc", BOTTOM: "pos.adc", SUPPORT: "pos.sup", UTILITY: "pos.sup",
    }[String(scoped.role || "").toUpperCase()];
    const roleLabel = roleKey ? (I18N.t(roleKey) || scoped.role) : scoped.role;
    const rankOption = RANK_OPTIONS.find((option) => option.value === recTier());
    meta.textContent = [roleLabel, rankOption ? rankOption.label() : recTier()]
      .filter(Boolean).join(" · ");
  }
  return hasFavored || hasCounters;
}

let lastMatchupSig = null;
function renderLiveMatchups() {
  const draftOpen = Array.isArray(lastEnemies) && lastEnemies.length > 0;
  const syn = activeMatchContext ? lastLiveSyn : lastSyn;
  if ((activeMatchContext && activeMatchContext.mode !== "RIFT") || (!lastLive?.inGame && !draftOpen) || !syn || !recElementOn("matchups")) {
    setDashboardCardRuntimeVisible("live-matchups", false);
    // Verbergen invalidiert die Signatur: nach Wieder-Einschalten (oder nach
    // clearLiveRecommendations) muss der nächste Lauf neu bauen und die
    // Runtime-Sichtbarkeit wiederherstellen — sonst bliebe die Karte verborgen
    // (Review Wave 3).
    lastMatchupSig = null;
    return;
  }
  // Signatur-Gate: unveränderte Daten (Syn + Rolle) bauen die Matchup-Karte
  // nicht neu auf — die 1-s-Live-Ticks kosten dann kein DOM-Rebuild. UI-Sprache
  // und Rang-Filter fließen ein, weil beide gerenderte Labels ändern, ohne
  // dass syn/role wechselt (Review Wave 3).
  const role = activeMatchContext ? activeMatchContext.role || lastLiveRec?.position : null;
  const sig = JSON.stringify([syn, role, I18N.getLang(), recTier()]);
  if (sig === lastMatchupSig) return;
  lastMatchupSig = sig;
  const hasData = mountMatchupsCard({
    favored: "live-favored",
    counters: "live-counters",
    favoredCol: "live-col-favored",
    countersCol: "live-col-ctr",
    meta: "live-matchup-meta",
  }, syn, role);
  setDashboardCardRuntimeVisible("live-matchups", hasData);
}

// ---- Draft-Intelligenz (Team-Traits + Lane-Matchups) ---------------------
// Heuristische Draft-Analyse (draft_intel.rs) im Draft-Board des Live-Tabs.
// Modelliert nach renderRunesInto: kleine, wiederverwendbare Teil-Renderer +
// ein Haupt-Renderer, der leere Blöcke ausblendet statt Platzhalter zu zeigen.
// Die Lane-Matchup-Verdikte je Gegner rendert renderDraftMatchups direkt in
// die Lane-Zeile (draftVerdictCell); Traits laufen als Vergleich beider Teams
// (renderDraftTraitCompare) — keine getrennten Team-Spalten mehr.

// Trinket-Empfehlung + Ward-Tipps rendern. Braucht die Lane-Position aus dem
// champ-select-Event; ohne Position (Blind Pick/ARAM) liefern beide Helfer
// nichts → Block ausgeblendet. enemyTraits (norm.enemy) steuert Burst-/Engage-
// Bedingungen und darf fehlen (dann als 0 gewertet).
function renderTrinketWards(position, enemyTraits) {
  const box = $("draft-trinket");
  const advice = LolData.trinketAdvice(position, enemyTraits);
  const tips = LolData.wardTips(position, enemyTraits);
  if (!advice && !tips.length) {
    box.hidden = true;
    return;
  }
  const adviceEl = $("draft-trinket-advice");
  adviceEl.innerHTML = "";
  if (advice) {
    adviceEl.append(
      el("span", "draft-trinket-name", I18N.t(`draft.trinket.${advice.trinket}`)),
      el("span", "draft-trinket-reason", I18N.t(advice.reasonKey))
    );
  }
  adviceEl.hidden = !advice;
  const list = $("draft-ward-tips");
  list.innerHTML = "";
  for (const key of tips) list.appendChild(el("li", "draft-ward-tip", I18N.t(key)));
  list.hidden = tips.length === 0;
  box.hidden = false;
}

// Haupt-Renderer. intel = rohe Backend-Antwort; normalizeDraftIntel entscheidet
// defensiv, ob überhaupt etwas gezeigt wird (null → Sektion aus). position =
// Lane aus dem champ-select-Event (für Trinket/Wards); fehlt sie, bleibt nur
// dieser Unterblock leer.
function renderDraftIntelInto(intel, position) {
  const norm = LolData.normalizeDraftIntel(intel);
  if (!norm) {
    clearDraftIntel();
    return;
  }
  lastDraftIntel = norm;

  // Hinweis auf nicht erkannte Champions (nur wenn > 0)
  const unknown = LolData.draftTeamUnknown(norm.ally) + LolData.draftTeamUnknown(norm.enemy);
  const un = $("draft-unknown");
  if (unknown > 0) {
    un.textContent = I18N.t("draft.unknown").replace("{n}", unknown);
    un.hidden = false;
  } else {
    un.hidden = true;
  }

  // Lane-Zeile: Verdikte je Gegner sitzen neben der op.gg-Winrate.
  renderDraftMatchups();

  // Trinket-Empfehlung + Ward-Tipps (positionsabhängig, sonst ausgeblendet).
  renderTrinketWards(position, norm.enemy);

  // Level-Plan: Early/Late-Aggregat dieses Picks cachen und (falls Skill-Order
  // schon da) rendern. recSeq ist hier aktuell — der Aufruf ist seq-gekoppelt.
  planAdv = LolData.aggregateMatchupAdv(norm.matchups);
  planAdvSeq = liveRecSeq;
  maybeRenderLevelPlan(liveRecSeq);

  // Team-Comp: Warnungen + Prognose + Trait-Vergleich (blendet das Board ein).
  renderLiveComp();
}

// Game Prediction: zwei Phasen-Chips (Early/Late, Verdikt-Farben) + ein
// strategischer Tipp. Ohne belastbaren Teamvergleich (ein Team 0 bekannte
// Champs) bleibt der Block aus — nichts erfinden. Gibt zurück, ob gerendert.
function renderGamePrediction(ally, enemy) {
  const block = $("draft-prediction");
  if (!block) return false;
  const pred = LolData.gamePrediction(ally, enemy);
  if (!pred) {
    block.hidden = true;
    return false;
  }
  const advClass = (a) => (a > 0 ? "verdict-favored" : a < 0 ? "verdict-unfavored" : "verdict-even");
  const advLabel = (a) => I18N.t(a > 0 ? "draft.pred.adv.up" : a < 0 ? "draft.pred.adv.down" : "draft.pred.adv.even");
  const row = $("draft-prediction-row");
  row.innerHTML = "";
  row.appendChild(el("span", "verdict-chip " + advClass(pred.early), `${I18N.t("draft.pred.early")}: ${advLabel(pred.early)}`));
  row.appendChild(el("span", "verdict-chip " + advClass(pred.late), `${I18N.t("draft.pred.late")}: ${advLabel(pred.late)}`));
  $("draft-prediction-tip").textContent = I18N.t(pred.tipKey);
  block.hidden = false;
  return true;
}

// Level-Plan rendern, sobald BEIDE Quellen (Skill-Order + Early/Late-Aggregat)
// für denselben Pick vorliegen. Fehlt eine — unbekannter Champ, keine Skill-
// Daten — bleibt der Block still aus. seq-Guard gegen späte Antworten eines
// überholten Picks.
function maybeRenderLevelPlan(seq) {
  if (seq !== liveRecSeq || activeMatchContext?.mode !== "RIFT") return;
  if (planSkillSeq !== seq || planAdvSeq !== seq || !planSkillOrder || !planAdv) {
    hideLevelPlan();
    return;
  }
  const plan = LolData.generateLevelPlan(planSkillOrder, planAdv.earlyAdv, planAdv.lateAdv);
  if (!plan) {
    hideLevelPlan();
    return;
  }
  renderLevelPlanInto($("draft-level-plan"), plan);
}

// 18-Level-Timeline: eine Zelle je Level, Vorteil über die Verdikt-Farben
// (favored/even/unfavored), Spikes mit eigenem Rahmen/Glow hervorgehoben. Der
// Aktionstext steht als `title` auf JEDER Zelle (voller Kontext beim Hover);
// die Zellen bleiben einheitlich schmal, damit alle 18 Level in die halbe
// Board-Breite (1080 px) passen — Spikes tragen den Hinweis im Titel.
function renderLevelPlanInto(block, plan) {
  const row = $("draft-level-plan-row");
  row.innerHTML = "";
  const advClass = (a) => (a > 0 ? "verdict-favored" : a < 0 ? "verdict-unfavored" : "verdict-even");
  for (const p of plan) {
    const cell = el("div", "draft-plan-cell " + advClass(p.advantage) + (p.spike ? " spike" : ""));
    cell.appendChild(el("span", "draft-plan-lvl", String(p.level)));
    const action = I18N.t(p.actionKey);
    let title = `${I18N.t("draft.plan.level")} ${p.level} · ${action}`;
    if (p.spike) title = `${I18N.t("draft.plan.spike")} · ${title}`;
    cell.title = title;
    row.appendChild(cell);
  }
  block.hidden = false;
  syncDraftBoardVisibility();
}

// Level-Plan-Block ausblenden + leeren (nie Reste eines vorigen Picks zeigen).
function hideLevelPlan() {
  const block = $("draft-level-plan");
  if (!block) return;
  block.hidden = true;
  const row = $("draft-level-plan-row");
  if (row) row.innerHTML = "";
  syncDraftBoardVisibility();
}

// Lobby Scout: Rang/Winrate/Top-Mastery der Mitspieler (LCU, read-only) im
// Draft-Board. Eine Zeile je Mitspieler mit puuid; jede Zeile lädt für sich
// (ein langsames Profil blockiert die anderen nicht). scoutSeq entwertet
// Antworten eines vorigen Champ Selects — sonst landen alte Lobby-Daten in
// der neuen Runde.
let scoutSeq = 0;
function scoutRankText(profile) {
  const solo = profile?.ranked?.solo;
  if (!solo?.tier) return I18N.t("scout.unranked");
  const games = (Number(solo.wins) || 0) + (Number(solo.losses) || 0);
  const rank = [solo.tier, solo.division].filter(Boolean).join(" ");
  return games > 0 ? `${rank} · ${pct((Number(solo.wins) || 0) / games)}` : rank;
}

function loadLobbyScout(allies) {
  const container = $("lobby-scout-list");
  const sec = $("sec-lobby-scout");
  if (!container || !sec) return;
  const seq = ++scoutSeq;
  const rows = (allies || []).filter((ally) => ally && ally.puuid);
  if (!rows.length) {
    clearLobbyScout();
    return;
  }
  container.innerHTML = "";
  for (const ally of rows) {
    const id = Number(ally.championId);
    const champ = LolData.champById(id);
    const name = champ?.name || ally.name || `#${id}`;
    const row = el("div", "scout-row");
    row.appendChild(imgEl(LolData.champIconUrl(id), "scout-icon", name));
    row.appendChild(el("strong", "scout-name", name));
    const stat = el("span", "scout-stat muted", I18N.t("scout.loading"));
    row.appendChild(stat);
    container.appendChild(row);

    invoke("get_profile_for", { puuid: ally.puuid })
      .then((profile) => {
        if (seq !== scoutSeq) return;
        if (!profile) {
          stat.textContent = I18N.t("scout.noData");
          return;
        }
        stat.classList.remove("muted");
        stat.textContent = scoutRankText(profile);
        // Top-Mastery: Champion + Stufe (profile_parser liefert level/points).
        const top = Array.isArray(profile.mastery) ? profile.mastery[0] : null;
        if (top?.championId) {
          const topChamp = LolData.champById(top.championId);
          const label = [topChamp?.name, top.level ? `${I18N.t("scout.level")} ${top.level}` : ""]
            .filter(Boolean).join(" ");
          if (label) row.appendChild(el("span", "scout-mastery", `${I18N.t("scout.topMastery")}: ${label}`));
        }
      })
      .catch((e) => {
        if (seq !== scoutSeq) return;
        stat.textContent = I18N.t("scout.error");
        log(`Scout: ${e}`);
      });
  }
  sec.hidden = false;
  syncDraftBoardVisibility();
}

function clearLobbyScout() {
  scoutSeq++; // laufende Profil-Antworten entwerten
  const sec = $("sec-lobby-scout");
  const list = $("lobby-scout-list");
  if (sec) sec.hidden = true;
  if (list) list.innerHTML = "";
  syncDraftBoardVisibility();
}

// Draft-Intel für den aktuellen Pick laden + rendern. Fehler oder keine Daten
// (Backend evtl. noch nicht bereit) → Sektion still ausblenden. An recSeq
// gekoppelt, damit eine späte Antwort nicht über einen neueren Pick rendert.
let draftIntelSeq = 0;
function loadDraftIntel(myChampionId, allyIds, enemyIds, position) {
  const seq = ++draftIntelSeq;
  invoke("get_draft_intel", {
    myChampionId,
    allyIds: allyIds || [],
    enemyIds: enemyIds || [],
  })
    .then((intel) => {
      if (seq === draftIntelSeq && activeMatchContext?.championId === myChampionId) renderDraftIntelInto(intel, position);
    })
    .catch((e) => {
      if (seq !== draftIntelSeq) return;
      clearDraftIntel();
      log(`Draft-Intel: ${e}`);
    });
}

// Analyse-Blöcke des Draft-Boards ausblenden + leeren (nie Reste eines
// vorigen Champions zeigen). Lane-/Gegner-Leiste bleiben — sie hängen am
// champ-select-Event, nicht am Intel — verlieren aber ihre Verdikt-Chips.
function clearDraftIntel() {
  draftIntelSeq++;
  lastDraftIntel = null;
  const un = $("draft-unknown");
  if (un) un.hidden = true;
  $("draft-trinket").hidden = true;
  $("draft-trinket-advice").innerHTML = "";
  $("draft-ward-tips").innerHTML = "";
  $("draft-prediction").hidden = true;
  $("draft-prediction-row").innerHTML = "";
  $("draft-prediction-tip").textContent = "";
  hideLevelPlan();
  renderDraftMatchups();
  renderLiveComp();
}

// ---- Drag-&-Drop: Live-Tab-Karten umsortieren + persistieren -------------
// Pointer-Events (statt HTML5-DnD) — funktioniert zuverlässig im WebView und
// reagiert auf Maus + Touch. Die Karte wird beim Ziehen leicht angehoben.
const LAYOUT_KEY = "liveLayout_v1";
const HIDDEN_KEY = "liveHidden_v1";
// Redesign 2026: eine persistierte, spaltenweise Reihenfolge. Die ersten drei
// IDs bilden die linke Spalte; der Rest die rechte. Damit braucht der State
// exakt EIN geordnetes Array (plus Hidden-Set), kann Karten aber trotzdem per
// Drop ueber Spalten hinweg verschieben.
const LAYOUT_DEFAULT = [
  "live-runes-card", "live-skills-card", "live-matchups",
  "live-card", "live-spells-card", "live-power-card",
];
const LIVE_LEFT_COUNT = 3;

// ── Toast + Ein-Schritt-Undo für Layout-Änderungen (UX-Audit P1) ────────────
// Snapshot IMMER vor der Mutation ziehen (AppStorage hält dort noch den alten
// Stand). Undo stellt beide Keys wieder her und baut das Grid neu auf.
let dashboardToastTimer = null;
let pendingLayoutUndo = null; // { layout: string|null, hidden: string|null }

function snapshotLayoutForUndo() {
  pendingLayoutUndo = {
    layout: AppStorage.getItem(LAYOUT_KEY),
    hidden: AppStorage.getItem(HIDDEN_KEY),
  };
}

function undoLayoutChange() {
  if (!pendingLayoutUndo) return;
  const { layout, hidden } = pendingLayoutUndo;
  pendingLayoutUndo = null;
  if (layout == null) AppStorage.removeItem(LAYOUT_KEY);
  else AppStorage.setItem(LAYOUT_KEY, layout);
  if (hidden == null) AppStorage.removeItem(HIDDEN_KEY);
  else AppStorage.setItem(HIDDEN_KEY, hidden);
  applyLayoutOrder();
  showDashboardToast("customize.restoredToast", false);
}

// msgKey → i18n-Key der Meldung; withUndo blendet den Rückgängig-Knopf ein.
// Auto-Dismiss nach 5 s; eine neue Meldung ersetzt die alte (ein Toast-Slot).
function showDashboardToast(msgKey, withUndo) {
  const host = $("dashboard-toast");
  if (!host) return;
  clearTimeout(dashboardToastTimer);
  host.textContent = "";
  const msg = el("span", "dashboard-toast-msg", I18N.t(msgKey));
  msg.dataset.i18n = msgKey;
  host.appendChild(msg);
  if (withUndo) {
    const undo = el("button", "mini", I18N.t("ui.undo"));
    undo.dataset.i18n = "ui.undo";
    undo.addEventListener("click", () => {
      host.hidden = true;
      undoLayoutChange();
    });
    host.appendChild(undo);
  }
  host.hidden = false;
  dashboardToastTimer = setTimeout(() => { host.hidden = true; }, 5000);
}

// Das HTML-Attribut "hidden" traegt auf den Live-Karten zwei unabhaengige
// Bedeutungen: Nutzerwahl und Runtime-Daten. Ein Live-Tick darf die Nutzerwahl
// niemals ueberschreiben.
function isWidgetUserHidden(id) {
  return LolData.readJSON(HIDDEN_KEY, []).includes(id);
}

const dashboardRuntimeVisible = new Map(LAYOUT_DEFAULT.map((id) => [id, false]));

function syncLiveBoardVisibility() {
  // Nur das echte Redesign-Board (mit zwei Spalten) wird hier verwaltet;
  // ohne Spalten (jsdom-Harness/Fallback) bleibt die alte Flach-Semantik.
  const columns = liveDashboardColumns();
  if (!columns) return;
  const board = $("live-rec");
  if (!board) return;
  const editing = document.body.classList.contains("edit-mode");
  board.hidden = !editing && ![...LAYOUT_DEFAULT, "live-mayhem"].some((id) => {
    const card = $(id);
    return card && !card.hidden;
  });
}

function applyDashboardCardVisibility(id) {
  const card = $(id);
  if (!card) return;
  const editing = document.body.classList.contains("edit-mode");
  card.hidden = isWidgetUserHidden(id)
    || (!editing && dashboardRuntimeVisible.get(id) !== true);
  syncLiveBoardVisibility();
}

function setDashboardCardRuntimeVisible(id, visible) {
  dashboardRuntimeVisible.set(id, !!visible);
  applyDashboardCardVisibility(id);
}

function applyDashboardRuntimeVisibility() {
  for (const id of LAYOUT_DEFAULT) applyDashboardCardVisibility(id);
  syncLiveBoardVisibility();
}

function liveDashboardColumns() {
  const board = $("live-rec");
  if (!board) return null;
  const left = board.querySelector('[data-live-column="left"]');
  const right = board.querySelector('[data-live-column="right"]');
  return left && right ? { left, right } : null;
}

function liveOrderedCards() {
  const columns = liveDashboardColumns();
  if (columns) {
    return [
      ...columns.left.querySelectorAll('[data-reorder]'),
      ...columns.right.querySelectorAll('[data-reorder]'),
    ];
  }
  // Fallback (z. B. jsdom-Tests ohne Redesign-Board): flache Reihenfolge.
  const c = $("tab-live");
  return c ? [...c.querySelectorAll("[data-reorder]")] : [];
}

function sanitizeLiveOrder(candidate, cards = liveOrderedCards()) {
  const ids = cards.map((card) => card.dataset.reorder).filter((id) => LAYOUT_DEFAULT.includes(id));
  const requested = Array.isArray(candidate) ? candidate : [];
  return [
    ...requested.filter((id, index) => ids.includes(id) && requested.indexOf(id) === index),
    ...LAYOUT_DEFAULT.filter((id) => ids.includes(id) && !requested.includes(id)),
  ];
}

function mountLiveOrder(order) {
  const columns = liveDashboardColumns();
  if (!columns) return;
  const cards = liveOrderedCards();
  const byId = new Map(cards.map((card) => [card.dataset.reorder, card]));
  sanitizeLiveOrder(order, cards).forEach((id, index) => {
    const card = byId.get(id);
    if (card) (index < LIVE_LEFT_COUNT ? columns.left : columns.right).appendChild(card);
  });
}

function saveLayout() {
  const order = liveOrderedCards().map((node) => node.dataset.reorder);
  AppStorage.setItem(LAYOUT_KEY, JSON.stringify(order));

  const drawer = $("drawer-widgets");
  if (drawer) {
    const hiddenWidgets = [...drawer.querySelectorAll(".drawer-widget")].map((widget) => widget.dataset.id);
    AppStorage.setItem(HIDDEN_KEY, JSON.stringify(hiddenWidgets));
  }
}

function drawerWidgetFor(card, id, finalOrder) {
  const widget = el("div", "drawer-widget");
  widget.dataset.id = id;
  const title = card.querySelector("h2") || card.querySelector("h3");
  let label = id;
  if (title) {
    const clone = title.cloneNode(true);
    [...clone.querySelectorAll(".tag")].forEach((tag) => tag.remove());
    label = clone.innerText.trim();
  }
  widget.textContent = label;
  const add = el("button", "mini", I18N.t("customize.addWidget"));
  add.dataset.i18n = "customize.addWidget";
  add.onclick = () => {
    const nextHidden = LolData.readJSON(HIDDEN_KEY, []).filter((hiddenId) => hiddenId !== id);
    AppStorage.setItem(HIDDEN_KEY, JSON.stringify(nextHidden));
    applyLayoutOrder(finalOrder);
    saveLayout();
  };
  widget.appendChild(add);
  return widget;
}

function applyLayoutOrder(order) {
  const drawer = $("drawer-widgets");
  if (drawer) drawer.innerHTML = "";
  const columns = liveDashboardColumns();
  const cards = liveOrderedCards();
  const saved = order || LolData.readJSON(LAYOUT_KEY, LAYOUT_DEFAULT) || LAYOUT_DEFAULT;
  const hidden = LolData.readJSON(HIDDEN_KEY, []);

  if (columns) {
    const final = sanitizeLiveOrder(saved, cards);
    mountLiveOrder(final);
    const hiddenSet = new Set(hidden.filter((id) => final.includes(id)));
    for (const card of cards) {
      card.hidden = hiddenSet.has(card.dataset.reorder);
      if (card.hidden && drawer) drawer.appendChild(drawerWidgetFor(card, card.dataset.reorder, final));
    }
  } else {
    // Fallback ohne Redesign-Board (jsdom-Harness): alte flache Semantik.
    const c = $("tab-live");
    const ids = cards.map((card) => card.dataset.reorder);
    const final = [...saved.filter((id) => ids.includes(id)), ...ids.filter((id) => !saved.includes(id) && !hidden.includes(id))];
    for (const id of final) {
      const card = cards.find((candidate) => candidate.dataset.reorder === id);
      if (card) {
        card.hidden = false;
        c.appendChild(card);
      }
    }
    for (const id of hidden) {
      const card = cards.find((candidate) => candidate.dataset.reorder === id);
      if (!card) continue;
      card.hidden = true;
      if (drawer) drawer.appendChild(drawerWidgetFor(card, id, saved));
    }
    const empty = $("live-empty");
    if (empty) c.appendChild(empty);
  }
  applyDashboardRuntimeVisibility();
}

function resetLayout() {
  snapshotLayoutForUndo();
  AppStorage.removeItem(LAYOUT_KEY);
  AppStorage.removeItem(HIDDEN_KEY);
  applyLayoutOrder(LAYOUT_DEFAULT);
  showDashboardToast("customize.resetToast", true);
  log("Layout zurückgesetzt.");
}

function setupDashboard() {
  applyLayoutOrder();

  const btn = $("customize-btn");
  const drawer = $("customize-drawer");
  const closeBtn = $("close-drawer-btn");
  let lastFocusedElement = null;

  // Sichtbarer Edit-Modus-Status am Customize-Knopf (aria-pressed + Label).
  const syncCustomizeBtn = () => {
    if (!btn) return;
    const editing = document.body.classList.contains("edit-mode");
    btn.setAttribute("aria-pressed", editing ? "true" : "false");
    btn.dataset.i18n = editing ? "customize.done" : "customize.button";
    btn.textContent = I18N.t(btn.dataset.i18n);
  };
  syncCustomizeBtn();

  const closeCustomizeDrawer = () => {
    document.body.classList.remove("edit-mode");
    if (drawer) {
      drawer.classList.remove("open");
      drawer.hidden = true;
    }
    saveLayout();
    applyDashboardRuntimeVisibility();
    syncCustomizeBtn();
    const focusTarget = lastFocusedElement && lastFocusedElement !== document.body
      ? lastFocusedElement
      : btn;
    focusTarget?.focus();
    lastFocusedElement = null;
  };

  if (btn && drawer) {
    btn.onclick = () => {
      document.body.classList.toggle("edit-mode");
      if (document.body.classList.contains("edit-mode")) {
        lastFocusedElement = document.activeElement;
        applyLayoutOrder(); // drawer mit ausgeblendeten Widgets füllen
        drawer.classList.add("open");
        drawer.hidden = false;
        syncCustomizeBtn();
        const liveTab = document.querySelector('.tab[data-tab="live"]');
        if (liveTab && !liveTab.classList.contains("active")) liveTab.click();
        closeBtn?.focus();
      } else {
        closeCustomizeDrawer();
      }
    };
  }

  if (closeBtn) {
    closeBtn.onclick = closeCustomizeDrawer;
  }

  if (drawer) {
    // Assignment statt addEventListener: setupDashboard() läuft nach einem
    // Sprachwechsel erneut und darf dabei keine Focus-Traps stapeln.
    drawer.onkeydown = (ev) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        closeCustomizeDrawer();
        return;
      }

      if (ev.key !== "Tab") return;
      const focusable = [...drawer.querySelectorAll(
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])'
      )].filter((element) => !element.disabled && !element.hidden);
      if (!focusable.length) return;
      const firstFocusable = focusable[0];
      const lastFocusable = focusable[focusable.length - 1];
      if (ev.shiftKey && document.activeElement === firstFocusable) {
        ev.preventDefault();
        lastFocusable.focus();
      } else if (!ev.shiftKey && document.activeElement === lastFocusable) {
        ev.preventDefault();
        firstFocusable.focus();
      }
    };
  }

  const cards = liveOrderedCards();
  let drag = null;

  function moveCardRelative(card, targetCard, after) {
    const order = liveOrderedCards().map((node) => node.dataset.reorder);
    const id = card.dataset.reorder;
    const targetId = targetCard.dataset.reorder;
    const from = order.indexOf(id);
    if (from < 0) return;
    order.splice(from, 1);
    const targetIndex = order.indexOf(targetId);
    if (targetIndex < 0) return;
    order.splice(targetIndex + (after ? 1 : 0), 0, id);
    if (liveDashboardColumns()) {
      mountLiveOrder(order);
      return;
    }
    // Fallback (jsdom-Harness ohne Board): direkte DOM-Verschiebung.
    const container = $("tab-live");
    container.insertBefore(card, after ? targetCard.nextSibling : targetCard);
  }

  function reorderTo(clientX, clientY) {
    if (!drag) return;
    const card = drag.card;
    const others = liveOrderedCards().filter((candidate) => candidate !== card && !candidate.hidden);
    let closest = null;
    let minSquareDist = Infinity;
    
    for (const sib of others) {
      const r = sib.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      const dist = (clientX - cx) ** 2 + (clientY - cy) ** 2;
      if (dist < minSquareDist) {
        minSquareDist = dist;
        closest = sib;
      }
    }
    
    if (closest) {
      const r = closest.getBoundingClientRect();
      // Eine globale Reihenfolge steuert beide Spalten. Ober-/Unterhaelfte
      // des naechsten Cards bestimmt before/after; mountLiveOrder verteilt
      // danach die ersten drei IDs links und den Rest rechts.
      const after = clientY > (r.top + r.height / 2);
      for (const candidate of others) candidate.classList.remove("drop-target");
      closest.classList.add("drop-target");
      moveCardRelative(card, closest, after);
    }
  }

  function onMove(ev) {
    if (!drag) return;
    ev.preventDefault();
    if (!drag.moved && Math.abs(ev.clientY - drag.startY) < 4 && Math.abs(ev.clientX - drag.startX) < 4) return;
    drag.moved = true;
    reorderTo(ev.clientX, ev.clientY);
  }

  function endDrag() {
    if (!drag) return;
    const card = drag.card;
    try { drag.handle.releasePointerCapture(drag.pointerId); } catch (_) {}
    card.classList.remove("dragging");
    // Audit-Nachbefund: Akzentkante der zuletzt überfahrenen Zielkarte
    // aufräumen — sonst bleibt sie nach dem Drop dauerhaft stehen.
    for (const candidate of liveOrderedCards()) candidate.classList.remove("drop-target");
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", endDrag);
    window.removeEventListener("pointercancel", endDrag);
    if (drag.moved) {
      snapshotLayoutForUndo();
      saveLayout();
      showDashboardToast("customize.reorderToast", true);
    }
    drag = null;
  }

  for (const card of cards) {
    card.classList.add("reorder-card");
    
    if (!card.querySelector(".card-remove-btn")) {
      const rm = el("button", "card-remove-btn", "✕");
      rm.type = "button";
      rm.title = I18N.t("customize.hideWidget");
      rm.dataset.i18nTitle = "customize.hideWidget";
      rm.setAttribute("aria-label", I18N.t("customize.hideWidget"));
      rm.dataset.i18nAria = "customize.hideWidget";
      rm.onclick = () => {
        if (!document.body.classList.contains("edit-mode")) return;
        snapshotLayoutForUndo();
        // HIDDEN_KEY zuerst direkt schreiben: saveLayout() leitet die
        // Hidden-Liste aus dem Drawer-DOM ab (drawer.querySelectorAll(".drawer-widget")),
        // aber der Drawer-Eintrag fuer GENAU diese Karte existiert erst,
        // nachdem applyLayoutOrder() ihn baut. Rief man saveLayout() zuerst
        // auf (wie zuvor), persistierte es eine HIDDEN_KEY OHNE diese Karte;
        // applyLayoutOrder() las das anschliessend zurueck und blendete die
        // Karte sofort wieder ein — der X-Button war dadurch wirkungslos.
        const id = card.dataset.reorder;
        const hiddenIds = LolData.readJSON(HIDDEN_KEY, []);
        if (!hiddenIds.includes(id)) {
          hiddenIds.push(id);
          AppStorage.setItem(HIDDEN_KEY, JSON.stringify(hiddenIds));
        }
        card.hidden = true;
        applyLayoutOrder();
        saveLayout();
        showDashboardToast("customize.hiddenToast", true);
      };
      card.insertBefore(rm, card.firstChild);
    }

    if (!card.querySelector(".card-drag-handle")) {
      const h = el("div", "card-drag-handle", "⠿");
      h.title = I18N.t("customize.dragHint");
      h.dataset.i18nTitle = "customize.dragHint";
      h.addEventListener("pointerdown", (ev) => {
        if (drag || !document.body.classList.contains("edit-mode")) return;
        ev.preventDefault();
        drag = { card, handle: h, pointerId: ev.pointerId, startX: ev.clientX, startY: ev.clientY, moved: false };
        card.classList.add("dragging");
        try { h.setPointerCapture(ev.pointerId); } catch (_) {}
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", endDrag);
        window.addEventListener("pointercancel", endDrag);
      });
      card.insertBefore(h, card.firstChild);
    }

    // Tastatur-Alternative zum Drag (UX-Audit P1): ▲/▼ verschieben die Karte
    // um eine Position unter den SICHTBAREN Karten. Echte <button>s → per Tab
    // erreichbar; der Fokus wandert mit der Karte (Button bleibt ihr Kind).
    if (!card.querySelector(".card-move-btn")) {
      const move = (dir) => {
        if (!document.body.classList.contains("edit-mode")) return;
        const visible = liveOrderedCards().filter((candidate) => !candidate.hidden);
        const index = visible.indexOf(card);
        const target = visible[index + dir];
        if (!target) return;
        snapshotLayoutForUndo();
        moveCardRelative(card, target, dir > 0);
        saveLayout();
        showDashboardToast("customize.reorderToast", true);
      };
      const mkMove = (dir, glyph, key) => {
        const b = el("button", "card-move-btn " + (dir < 0 ? "card-move-up" : "card-move-down"), glyph);
        b.type = "button";
        b.title = I18N.t(key);
        b.dataset.i18nTitle = key;
        b.setAttribute("aria-label", I18N.t(key));
        b.dataset.i18nAria = key;
        b.addEventListener("click", () => move(dir));
        return b;
      };
      card.insertBefore(mkMove(1, "▼", "customize.moveDown"), card.firstChild);
      card.insertBefore(mkMove(-1, "▲", "customize.moveUp"), card.firstChild);
    }
  }
}

// ---- Echte Champion-Tier-Listen (SR / ARAM / Arena) ----------------------
let tierListData = null;
let tierListError = null;
let tierListRequest = 0;
const tierListCache = new Map();

// Icon-Button-Reihen (A11y: role=radiogroup + role=radio + ArrowKeys) für
// Map/Role. Werte/Labels bleiben identisch zu den bisherigen <select>s; die
// Buttons spiegeln SelectionState persistent in denselben Variablen.
const TIER_QUEUE_OPTIONS = [
  { value: "SR", labelKey: "tiers.queue.sr", icon: () => svgEl("0 0 24 24", [
      { tag: "path", attrs: { d: "M4 18 L10 10 L14 14 L20 5", stroke: "currentColor", "stroke-width": "2", fill: "none", "stroke-linecap": "round", "stroke-linejoin": "round" } },
      { tag: "path", attrs: { d: "M2 21 L22 21", stroke: "currentColor", "stroke-width": "1.4", "stroke-linecap": "round" } },
    ], "seg-icon-svg", "22") },
  { value: "ARAM", labelKey: "tiers.queue.aram", icon: () => svgEl("0 0 24 24", [
      { tag: "circle", attrs: { cx: "7", cy: "9", r: "2.1", fill: "currentColor" } },
      { tag: "circle", attrs: { cx: "12", cy: "9", r: "2.1", fill: "currentColor" } },
      { tag: "circle", attrs: { cx: "17", cy: "9", r: "2.1", fill: "currentColor" } },
      { tag: "path", attrs: { d: "M4 16 Q12 20 20 16", stroke: "currentColor", "stroke-width": "2", fill: "none", "stroke-linecap": "round" } },
    ], "seg-icon-svg", "22") },
  { value: "ARENA", labelKey: "tiers.queue.arena", icon: () => svgEl("0 0 24 24", [
      { tag: "circle", attrs: { cx: "12", cy: "12", r: "7.5", stroke: "currentColor", "stroke-width": "2", fill: "none" } },
      { tag: "circle", attrs: { cx: "12", cy: "12", r: "2.4", fill: "currentColor" } },
    ], "seg-icon-svg", "22") },
];
const TIER_ROLE_OPTIONS = [
  { value: "ALL", labelKey: "tiers.role.all" },
  { value: "TOP", labelKey: "tiers.role.top" },
  { value: "JUNGLE", labelKey: "tiers.role.jungle" },
  { value: "MID", labelKey: "tiers.role.mid" },
  { value: "ADC", labelKey: "tiers.role.adc" },
  { value: "SUPPORT", labelKey: "tiers.role.support" },
];

let tierQueue = "SR";
let tierRole = "ALL";

// WAI-ARIA-Radiogroup-Pattern, bewusst OHNE DOM-Teardown:
//
//   Die erste Fassung baute die Reihe bei jeder Auswahl komplett neu auf
//   (`root.textContent = ""` + createElement). Damit wurde exakt der Knoten
//   entfernt, auf dem der Fokus gerade lag — `document.activeElement` fiel auf
//   <body> zurück und die Tastaturposition war bei JEDEM Pfeiltastendruck weg
//   (WCAG 2.4.3 Focus Order). Deshalb: Buttons einmal erzeugen, danach nur noch
//   in-place aktualisieren (aria-checked / tabIndex / disabled / Label).
//
//   Roving Tabindex: genau EIN Radio der Gruppe trägt tabIndex 0 (das
//   ausgewählte), alle anderen -1. Die Gruppe ist damit ein einziger Tab-Stopp;
//   innerhalb der Gruppe navigieren Pfeiltasten/Home/End und verschieben
//   Auswahl UND Fokus gemeinsam ("selection follows focus").
function segRowSetup(root, options, getValue, setValue, { disabledFn } = {}) {
  if (!root) return null;

  const labelNodes = [];
  const buttons = options.map((opt) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "seg-icon-btn";
    btn.dataset.value = opt.value;
    btn.setAttribute("role", "radio");
    btn.setAttribute("aria-checked", "false");
    btn.tabIndex = -1;
    if (typeof opt.icon === "function") {
      const wrap = document.createElement("span");
      wrap.className = "seg-icon";
      wrap.setAttribute("aria-hidden", "true");
      const ic = opt.icon();
      if (ic) wrap.appendChild(ic);
      btn.appendChild(wrap);
    }
    const lab = document.createElement("span");
    lab.className = "seg-label";
    btn.appendChild(lab);
    labelNodes.push(lab);
    // Klick sowie Space/Enter (native Button-Aktivierung) wählen aus. Der
    // Knoten bleibt bestehen, der Fokus wird explizit gesetzt, damit der
    // Roving-Tabindex auch auf Plattformen stimmt, die Buttons beim Klick
    // nicht selbst fokussieren.
    btn.addEventListener("click", () => {
      if (btn.disabled) return;
      if (getValue() !== opt.value) setValue(opt.value);
      refresh();
      btn.focus();
    });
    root.appendChild(btn);
    return btn;
  });

  function refresh() {
    const disabled = disabledFn ? disabledFn() : false;
    root.setAttribute("aria-disabled", disabled ? "true" : "false");
    const value = getValue();
    let rovingIdx = options.findIndex((opt) => opt.value === value);
    if (rovingIdx < 0) rovingIdx = 0; // unbekannter Wert: Gruppe bleibt erreichbar
    options.forEach((opt, i) => {
      const btn = buttons[i];
      btn.setAttribute("aria-checked", opt.value === value ? "true" : "false");
      btn.tabIndex = i === rovingIdx ? 0 : -1;
      btn.disabled = disabled;
      const label = I18N.t(opt.labelKey);
      btn.title = label;
      if (labelNodes[i].textContent !== label) labelNodes[i].textContent = label;
    });
  }
  refresh();

  root.addEventListener("keydown", (ev) => {
    const enabled = buttons.filter((b) => !b.disabled);
    if (!enabled.length) return;
    let curIdx = enabled.indexOf(document.activeElement);
    if (curIdx < 0) curIdx = enabled.findIndex((b) => b.getAttribute("aria-checked") === "true");
    if (curIdx < 0) curIdx = 0;
    let next = null;
    if (ev.key === "ArrowRight" || ev.key === "ArrowDown") next = (curIdx + 1) % enabled.length;
    else if (ev.key === "ArrowLeft" || ev.key === "ArrowUp") next = (curIdx - 1 + enabled.length) % enabled.length;
    else if (ev.key === "Home") next = 0;
    else if (ev.key === "End") next = enabled.length - 1;
    else return;
    ev.preventDefault();
    const btn = enabled[next];
    const v = btn.dataset.value;
    if (v && getValue() !== v) setValue(v);
    refresh();
    // Kein Rebuild == der Knoten lebt noch: activeElement bleibt das Radio.
    btn.focus();
  });

  return { refresh };
}

let tierQueueRowApi = null;
let tierRoleRowApi = null;
function tierRoleDisabled() { return tierQueue !== "SR"; }

function tierListSelection() {
  // Parse.bot-Quellen sind vollständig entfernt (Redesign 2026-09-08): Der
  // Auto-Resolver im Backend entscheidet die Quelle allein aus Queue/Rolle/
  // Tier/Region — das Frontend schickt nur noch den Kontext ohne source.
  return {
    queue: tierQueue,
    role: tierQueue === "SR" ? tierRole : "ALL",
    tier: recTier(),
    region: recRegion(),
  };
}

function syncTierRoleControl() {
  if (tierRoleRowApi) {
    tierRoleRowApi.refresh();
    const root = $("tier-role-row");
    if (root) {
      const disabled = tierRoleDisabled();
      root.title = disabled ? I18N.t("tiers.roleUnavailable") : I18N.t("tiers.roleLabel");
    }
  }
}


function renderTierListStatus(key) {
  const root = $("tier-list-container");
  root.innerHTML = "";
  // State-Card trägt role=status/alert selbst — kein Doppel-Role am Container.
  root.removeAttribute("role");
  const kind = key === "tiers.loading" ? "loading" : key === "tiers.failed" ? "error" : "nodata";
  const action = kind === "error"
    ? { labelKey: "state.retry", onClick: () => loadTierList(true) }
    : null;
  root.appendChild(stateCard(kind, `state.${kind}`, key, action));
}

async function loadTierList(force = false) {
  const selection = tierListSelection();
  syncTierRoleControl();
  const cacheKey = `${selection.queue}:${selection.role}:${selection.tier}:${selection.region}`;
  if (cacheKey !== tierListViewKey) { tierListExpanded = false; tierListViewKey = cacheKey; }
  if (!force && tierListCache.has(cacheKey)) {
    tierListData = tierListCache.get(cacheKey);
    tierListError = null;
    renderTierList();
    return;
  }
  const seq = ++tierListRequest;
  tierListError = null;
  renderTierListStatus("tiers.loading");
  try {
    const [, data] = await Promise.all([
      LolData.loadMeta(),
      invoke("fetch_tier_list", selection),
    ]);
    if (seq !== tierListRequest) return;
    tierListData = data;
    tierListCache.set(cacheKey, data);
    renderTierList();

  } catch (err) {
    if (seq !== tierListRequest) return;
    tierListData = null;
    tierListError = err;
    renderTierListStatus("tiers.failed");

    log(`${I18N.t("tiers.failed")}: ${err}`);
  }
}

let tierListExpanded = false;
let tierListViewKey = "";

function renderTierList() {
  const root = $("tier-list-container");
  if (!root) return;
  if (tierListError) {
    renderTierListStatus("tiers.failed");
    return;
  }
  if (!tierListData) {
    renderTierListStatus("tiers.loading");
    return;
  }
  root.innerHTML = "";
  root.setAttribute("role", "region");
  root.setAttribute("aria-label", I18N.t("tiers.title"));
  const query = LolData.normalize($("tier-search")?.value || "");
  const champions = (Array.isArray(tierListData.champions) ? tierListData.champions : [])
    .filter((entry) => {
      const champ = LolData.champs?.[entry.championId];
      return !query || (champ && LolData.normalize(champ.name).includes(query));
    });
  if (!champions.length) {
    root.appendChild(stateCard("nodata", "state.nodata", "tiers.empty"));
    return;
  }

  const meta = el("div", "tier-list-meta");
  const roleKey = tierListData.queue === "SR" && tierListData.position
    ? `tiers.role.${String(tierListData.position).toLowerCase()}`
    : null;
  // Handoff §8 (Audit P43): keine Provider-Nennung — nur Modus · Rolle.
  meta.textContent = replaceTokens(I18N.t("tiers.source"), {
    mode: I18N.t(`tiers.queue.${String(tierListData.queue || "SR").toLowerCase()}`),
    role: roleKey ? I18N.t(roleKey) : I18N.t("tiers.allModes"),
  });
  const source = [tierListData.patch, tierListData.region, tierListData.tier, tierListData.stale ? I18N.t("rec.metaStale") : ""].filter(Boolean).join(" · ");
  if (source) meta.appendChild(el("div", "data-source-note", source));
  root.appendChild(meta);

  // Referenz-Fidelity: dichte Tabelle statt Chip-Zeilen. Kein Δ-Spalten-Erfinden —
  // normalized_tier_entry liefert kein Rank-Delta (recommendations.rs, read-only).
  const table = el("table", "tier-table");
  const thead = el("thead");
  const headRow = el("tr");
  headRow.appendChild(el("th", "tier-table-col-tier", I18N.t("tiers.col.tier")));
  headRow.appendChild(el("th", null, I18N.t("tiers.col.champion")));
  headRow.appendChild(el("th", "tier-table-num", I18N.t("tiers.col.wr")));
  headRow.appendChild(el("th", "tier-table-num", I18N.t("tiers.col.pick")));
  thead.appendChild(headRow);
  table.appendChild(thead);
  const tbody = el("tbody");
  // Backend liefert bereits S→D sortiert; Reihenfolge unverändert übernehmen.
  for (const entry of (tierListExpanded ? champions : champions.slice(0, 20))) {
    const champ = LolData.champs?.[entry.championId];
    if (!champ) continue;
    const tier = String(entry.tier || "").toUpperCase();
    const tr = el("tr", "tier-table-row");
    tr.tabIndex = 0;
    tr.setAttribute("role", "button");
    tr.title = replaceTokens(I18N.t("tiers.openChampion"), { champion: champ.name });
    tr.appendChild(el("td", `tier-label tier-${tier}`, tier));
    const champCell = el("td", "tier-table-champ");
    champCell.appendChild(imgEl(LolData.champIconUrl(entry.championId), "tier-table-icon", champ.name));
    champCell.appendChild(el("span", "tier-table-name", champ.name));
    tr.appendChild(champCell);
    const wr = typeof entry.winRate === "number" ? entry.winRate : NaN;
    const pick = typeof entry.pickRate === "number" ? entry.pickRate : NaN;
    tr.appendChild(el("td", "tier-table-num", Number.isFinite(wr) ? pct(wr) : "–"));
    tr.appendChild(el("td", "tier-table-num", Number.isFinite(pick) ? pct(pick) : "–"));
    const open = () => {
      const pos = tierListData.queue === "SR"
        ? (tierListData.position && tierListData.position !== "ALL" ? tierListData.position : "AUTO")
        : tierListData.queue;
      setRecPos(pos, false);
      selectChampion(entry.championId, champ.name);
      switchTab("recs");
    };
    tr.addEventListener("click", open);
    tr.addEventListener("keydown", (ev) => {
      if (ev.key !== "Enter" && ev.key !== " ") return;
      ev.preventDefault();
      open();
    });
    tbody.appendChild(tr);
  }
  table.appendChild(tbody);
  root.appendChild(table);
  if (champions.length > 20) {
    const toggle = el("button", "mini tier-list-toggle", I18N.t(tierListExpanded ? "tiers.collapse" : "tiers.expand").replace("{n}", String(champions.length)));
    toggle.type = "button";
    toggle.setAttribute("aria-expanded", String(tierListExpanded));
    toggle.setAttribute("aria-controls", "tier-list-container");
    toggle.addEventListener("click", () => { tierListExpanded = !tierListExpanded; renderTierList(); $("tier-list-container").querySelector(".tier-list-toggle")?.focus(); });
    root.appendChild(toggle);
  }
}

{
  const queueRow = $("tier-queue-row");
  const roleRow = $("tier-role-row");
  tierQueueRowApi = segRowSetup(queueRow, TIER_QUEUE_OPTIONS, () => tierQueue, (v) => {
    if (v === tierQueue) return;
    tierQueue = v;
    syncTierRoleControl();
    loadTierList();
  });
  tierRoleRowApi = segRowSetup(roleRow, TIER_ROLE_OPTIONS, () => tierRole, (v) => {
    if (v === tierRole) return;
    tierRole = v;
    if (!tierRoleDisabled()) loadTierList();
  }, { disabledFn: tierRoleDisabled });
  syncTierRoleControl();

  $("tier-search")?.addEventListener("input", () => { tierListExpanded = false; renderTierList(); });
}

// D1 (Handoff §5): Inhalt des Champions-Overview-Subtabs je Spielmodus —
// Mayhem zeigt den Augment-Hub, alle anderen Modi die Tier-Liste. Die
// Queue-Auswahl folgt dem Modus (rift→SR, aram→ARAM, arena→ARENA), bleibt
// aber manuell umschaltbar (kein Zustand geht verloren, nur der Einstieg
// wird vorgewählt). Sichtbarkeit der Hosts regelt CSS über body[data-mode].
function renderChampionOverview() {
  const mode = currentMode();
  if (mode === "mayhem") {
    renderMayhemHubTab();
    return;
  }
  const wanted = mode === "aram" ? "ARAM" : mode === "arena" ? "ARENA" : "SR";
  if (tierQueue !== wanted) {
    tierQueue = wanted;
    tierQueueRowApi?.refresh();
    syncTierRoleControl();
  }
  loadTierList();
}

// ---- Mayhem-Augment-Tiers (Live-Tab; Wegklick-Steuerung) -----------------
let mayhemLoadState = "idle";
let mayhemLoadError = null;
// Generations-Zähler wie mayhemChampRequest: nur die jüngste Antwort darf
// mayhemData überschreiben (verspätete Parallel-Läufe verwerfen sich).
let mayhemRequest = 0;

function updateMayhemStatus() {
  const status = $("mayhem-status");
  if (!status) return;
  if (mayhemLoadState === "loading") {
    status.textContent = I18N.t("mayhem.status.loading");
    return;
  }
  if (mayhemLoadState === "error") {
    status.textContent = I18N.t("mayhem.status.error");
    return;
  }
  const aram = Array.isArray(mayhemData?.aram) ? mayhemData.aram.length : 0;
  const arena = Array.isArray(mayhemData?.arena) ? mayhemData.arena.length : 0;
  const key = aram && arena && mayhemLoadState !== "partial"
    ? "mayhem.status.ready"
    : aram || arena ? "mayhem.status.partial" : "mayhem.status.empty";
  status.textContent = replaceTokens(I18N.t(key), { aram, arena });
}

async function refreshMayhemData() {
  const requestId = ++mayhemRequest;
  mayhemLoadState = "loading";
  mayhemLoadError = null;
  updateMayhemStatus();
  renderMayhemHubTab();
  try {
    const data = await invoke("get_mayhem_tiers");
    if (requestId !== mayhemRequest) return; // inzwischen erneut angefragt
    mayhemData = {
      ...(data && typeof data === "object" ? data : {}),
      aram: Array.isArray(data?.aram) ? data.aram : [],
      arena: Array.isArray(data?.arena) ? data.arena : [],
    };
    const poolError = data?.status?.aram?.error || data?.status?.arena?.error;
    mayhemLoadState = mayhemData.aram.length || mayhemData.arena.length
      ? (poolError ? "partial" : "ready")
      : "empty";
    updateMayhemStatus();
    renderLiveMayhem(lastLive);
    renderMayhemHubTab();
  } catch (err) {
    if (requestId !== mayhemRequest) return; // veralteter Fehllauf darf den
    // gemeinsamen Ladezustand nicht auf error zurückdrehen (Review Wave 3)
    mayhemLoadState = "error";
    mayhemLoadError = err;
    updateMayhemStatus();
    renderMayhemHubTab();
    log(`${I18N.t("mayhem.status.error")}: ${err}`);
  }
}

// ---- Mayhem: Champion-bezogene Augment-Tiers -----------------------------
// Per-Champion-Picker. Wenn gewählt, lädt die UI statt des allgemeinen ARAM-
// Pools die champion-spezifischen Tiers von blitz.gg (Backend-Command
// fetch_mayhem_augments) und rendert die Grid dynamisch neu. Die Struktur der
// Karten bleibt identisch — Quelle und Wert-Semantik ändern sich (s. Note).
let mayhemChampSel = null; // { id, name, slug }
let mayhemChampData = null; // letztes backend-Ergebnis { augments, source, ... }
let mayhemChampLoad = "idle"; // idle | loading | ready | error | unavailable
let mayhemChampRequest = 0;

function mayhemScopeNote() {
  return mayhemChampSel
    ? replaceTokens(I18N.t("mayhem.scope.champion"), { champion: mayhemChampSel.name })
    : I18N.t("mayhem.scope.general");
}

function renderMayhemChampBar() {
  const bar = $("mayhem-champ-bar");
  if (!bar) return;
  bar.innerHTML = "";
  if (!mayhemChampSel) {
    bar.hidden = true;
    return;
  }
  bar.hidden = false;
  const summary = el("div", "mayhem-champ-summary");
  const iconUrl = LolData.champIconUrl?.(mayhemChampSel.id);
  if (iconUrl) summary.appendChild(imgEl(iconUrl, "mayhem-champ-icon", mayhemChampSel.name));
  const col = el("div");
  col.style.display = "flex";
  col.style.flexDirection = "column";
  col.appendChild(el("strong", null, mayhemChampSel.name));
  col.appendChild(el("span", "settings-hint", I18N.t("mayhem.champ.note")));
  summary.appendChild(col);
  bar.appendChild(summary);
}

async function loadMayhemChamp() {
  if (!mayhemChampSel) {
    mayhemChampData = null;
    mayhemChampLoad = "idle";
    renderMayhemChampBar();
    renderMayhemHubTab();
    return;
  }
  const seq = ++mayhemChampRequest;
  mayhemChampLoad = "loading";
  renderMayhemChampBar();
  renderMayhemHubTab();
  try {
    const slug = (mayhemChampSel.slug || mayhemChampSel.name || "").toString();
    const data = await invoke("fetch_mayhem_augments", {
      slug,
      championId: Number(mayhemChampSel.id) || 0,
    });
    if (seq !== mayhemChampRequest) return;
    mayhemChampData = data && typeof data === "object" ? data : null;
    mayhemChampLoad = mayhemChampData && Array.isArray(mayhemChampData.augments) && mayhemChampData.augments.length
      ? "ready"
      : "unavailable";
  } catch (err) {
    if (seq !== mayhemChampRequest) return;
    mayhemChampLoad = /404|keine Mayhem-Daten|keine Augment-Karten/.test(String(err))
      ? "unavailable"
      : "error";
    mayhemChampData = null;
    log(`${I18N.t("mayhem.champ.failed")}: ${err}`);
  }
  renderMayhemChampBar();
  renderMayhemHubTab();
}

function clearMayhemChamp() {
  mayhemChampSel = null;
  mayhemChampData = null;
  mayhemChampLoad = "idle";
  // Laufendes Laden invalidieren: sonst kann eine späte fetch_mayhem_augments-
  // Antwort (Request war noch unterwegs, als der Nutzer auf „Clear" klickte)
  // mayhemChampData/-Load zurück auf den geleerten Champion setzen — das Grid
  // würde nach dem Löschen wieder einzelne Karten zeigen/sperren.
  mayhemChampRequest++;
  const input = $("mayhem-champ");
  if (input) input.value = "";
  const clearBtn = $("mayhem-champ-clear");
  if (clearBtn) clearBtn.hidden = true;
  renderMayhemChampBar();
  renderMayhemHubTab();
}

$("mayhem-champ-clear")?.addEventListener("click", clearMayhemChamp);
attachChampAutocomplete($("mayhem-champ"), $("mayhem-champ-ac"), (c) => {
  mayhemChampSel = { id: Number(c.id), name: c.name, slug: c.slug || c.name };
  const clearBtn = $("mayhem-champ-clear");
  if (clearBtn) clearBtn.hidden = false;
  loadMayhemChamp();
});

function renderMayhemHubTab() {
  const grid = $("mayhem-augment-grid");
  if (!grid) return;
  grid.innerHTML = "";
  // Scope-Notiz lebt außerhalb des Scroll-Containers, damit sie beim
  // Durchscrollen der Augment-Liste stehen bleibt.
  const noteHost = $("mayhem-scope-note");
  if (noteHost) noteHost.hidden = true;

  // Quellenwahl: Champion-Auswahl aktiv → champ-spezifische Liste; sonst
  // globaler ARAM-Pool (bestehende mayhemData). Lade-/Fehlerzustände je Scope.
  let sourceList, sourceLoading, sourceError;
  if (mayhemChampSel) {
    sourceList = mayhemChampData?.augments || [];
    sourceLoading = mayhemChampLoad === "loading" || mayhemChampLoad === "idle";
    sourceError = mayhemChampLoad === "error";
  } else {
    sourceList = mayhemData?.aram || [];
    sourceLoading = mayhemLoadState === "loading" || mayhemLoadState === "idle";
    sourceError = mayhemLoadState === "error";
  }

  if (sourceLoading) {
    // Champion-Fall: Meldung enthält den Namen ({champion}) — Body manuell
    // setzen (kein data-i18n; onI18nApply ruft renderMayhemHubTab ohnehin neu).
    const card = stateCard("loading", "state.loading", mayhemChampSel ? null : "mayhem.status.loading");
    if (mayhemChampSel) {
      card.appendChild(el("p", "state-card-body",
        replaceTokens(I18N.t("mayhem.champ.loading"), { champion: mayhemChampSel.name })));
    }
    grid.appendChild(card);
    return;
  }
  if (sourceError) {
    grid.appendChild(stateCard("error", "state.error", mayhemChampSel ? "mayhem.champ.failed" : "mayhem.status.error", {
      labelKey: "state.retry",
      onClick: () => (mayhemChampSel ? loadMayhemChamp() : refreshMayhemData()),
    }));
    return;
  }
  if (mayhemChampSel && mayhemChampLoad === "unavailable") {
    grid.appendChild(stateCard("unavailable", "state.unavailable", "mayhem.champ.unavailable"));
    return;
  }

  // Scope-Notiz (Modus-Rangliste vs. Für <Champion>) über der Trefferliste.
  if (noteHost) {
    noteHost.textContent = mayhemScopeNote();
    noteHost.hidden = false;
  }

  const filterText = LolData.normalize($("mayhem-search")?.value || "");
  const augments = sourceList.filter((a) =>
    !filterText || LolData.normalize(String(a.name || "")).includes(filterText)
  );
  if (!augments.length) {
    grid.appendChild(stateCard("nodata", "state.nodata", "mayhem.empty"));
    return;
  }

  for (const a of augments) {
    const pickRate = Number(a.pickRate);
    const wr = "–"; // Riot untersagt Augment-Winrates auf allen Oberflächen.
    const pr = Number.isFinite(pickRate) && pickRate > 0 ? pct(pickRate) : "–";
    const card = document.createElement("button");
    card.className = "aug-card";
    card.type = "button";
    // Key am Element: closeDeepDive findet die Karte für die Fokus-Rückgabe
    // wieder, wenn das Grid inzwischen neu gerendert hat.
    card.dataset.deepDiveKey = `${mayhemChampSel ? "champ" : "mode"}:${a.id ?? a.name}:${a.tier ?? ""}`;
    const head = el("div", "aug-card-head");
    const identity = el("div", "aug-card-identity");
    const iconBox = el("span", "aug-card-iconbox");
    if (typeof a.icon === "string" && a.icon.startsWith("https://")) {
      iconBox.appendChild(imgEl(a.icon, "aug-card-icon", a.name || ""));
    } else {
      iconBox.appendChild(el("span", "aug-card-symbol", "✦"));
    }
    const labels = el("span", "aug-card-labels");
    labels.append(
      el("span", "aug-card-name", a.name || I18N.t("mayhem.augment")),
      el("span", "aug-card-type", I18N.t("mayhem.augment"))
    );
    identity.append(iconBox, labels);
    head.append(identity, el("span", `tier-badge${a.tier ? ` t-${a.tier}` : ""}`, a.tier || "–"));
    card.appendChild(head);
    if (wr !== "–" || pr !== "–") {
      const stats = el("div", "aug-card-stats");
      if (wr !== "–") stats.appendChild(el("span", "aug-stat winrate", `${I18N.t("stat.winrateShort")} ${wr}`));
      if (pr !== "–") stats.appendChild(el("span", "aug-stat", `${I18N.t("stat.pickrateShort")} ${pr}`));
      card.appendChild(stats);
    }
    card.setAttribute("aria-controls", "deep-dive-drawer");
    card.addEventListener("click", () => openAugmentDeepDive(a, card));
    grid.appendChild(card);
  }
}

$("mayhem-search")?.addEventListener("input", renderMayhemHubTab);


// Signatur der zuletzt gezeigten Augment-Liste — das "live"-Event kommt jede
// Sekunde, die Liste ändert sich aber nur beim Neuladen der Tier-Daten oder
// wenn ein Augment weggeklickt wird. Ohne diesen Check würde die Liste (inkl.
// neuer Buttons) jede Sekunde umsonst neu gebaut.
let lastLive = null;

// EOG enthält nur belegte gewählte Augments, niemals die angebotenen Karten.
let lastAugmentPicks = null, lastObservedGameId = null;

function renderPickedAugments(picks) {
  const card = $("live-mayhem");
  const listEl = $("live-mayhem-list");
  if (!card || !listEl || !picks?.players?.length || !lastObservedGameId || String(picks.gameId) !== String(lastObservedGameId)) {
    setDashboardCardRuntimeVisible("live-mayhem", false); return;
  }
  const local = picks.players.find((player) => player.local);
  if (!local) return;
  const labels = (local.names || []).map((name, index) => name || `#${local.ids?.[index] ?? ""}`).filter(Boolean);
  if (!labels.length) return;
  setDashboardCardRuntimeVisible("live-mayhem", true);
  const mode = $("live-mayhem-mode");
  if (mode) mode.textContent = picks.mode === "arena" ? I18N.t("tiers.queue.arena") : I18N.t("mayhem.mode.aram");
  listEl.innerHTML = "";
  listEl.appendChild(el("div", "mayhem-champ-tiers-head", I18N.t("live.augments.picked")));
  for (const name of labels) listEl.appendChild(el("div", "maug-row", name));
}

const liveSelection = window.AugmentSelection.create();
liveSelection.onChange(() => { if (typeof lastLive !== "undefined") renderLiveMayhem(lastLive); });
liveSelection.connect(callback => listen("augment-selection", callback), () => invoke("get_augment_selection_snapshot"));

function renderLiveMayhem(p) {
  const list = $("live-mayhem-list");
  if (!p?.inGame) {
    if (lastAugmentPicks) renderPickedAugments(lastAugmentPicks);
    else setDashboardCardRuntimeVisible("live-mayhem", false);
    return;
  }
  const context = LolData.normalizeContext({ ...p, championId: Number(p.championId) || LolData.champId(p.champion) });
  const snapshot = liveSelection.get();
  const gameId = Number(p.gameId);
  const same = Number.isSafeInteger(gameId) && gameId > 0 && context.augmentsApplicable && snapshot?.mode === context.mode.toLowerCase()
    && snapshot.championId === context.championId
    && snapshot.matchSessionId === `${gameId}:${context.championId}`
    && liveSelection.isOpen();
  if (!same || !LolData.getMayhemEnabled()) { setDashboardCardRuntimeVisible("live-mayhem", false); return; }
  setDashboardCardRuntimeVisible("live-mayhem", true);
  $("live-mayhem-mode").textContent = LolData.modeLabel(context.mode);
  list.replaceChildren(el("p", "settings-hint", I18N.t(snapshot.phase === "pending_visible" ? "live.augments.offer" : "live.augments.hidden")));
  for (const choice of snapshot.choices) {
    const row = el("div", "maug-row");
    row.append(el("span", "tier-badge", liveSelection.rating(choice)), el("span", "maug-name", choice.localizedName));
    list.appendChild(row);
  }
  const details = el("details", "data-provenance");
  details.append(el("summary", "", I18N.t("rec.sources")), el("p", "settings-hint", I18N.t("overlay.augments.baseTier")));
  const rating = snapshot.choices.find(choice => choice.rating)?.rating;
  if (rating) details.appendChild(el("p", "", [rating.provider,
    I18N.t(rating.scope === "mode" ? "overlay.augments.modeTierShort" : "overlay.augments.baseTierShort"),
    rating.sourceVariant, rating.sourcePatch || I18N.t("rec.patchUnknown"), rating.region]
    .filter(Boolean).join(" · ")));
  list.appendChild(details);
}

// Tier-Rang für Sortierung (S=5 … D=1, unbekannt=0) — Spiegel des Rust-
// mm_tier_rank, damit Frontend-Sortierung derselben Ordnung folgt.
function mmTierRank(tier) {
  return { S: 5, A: 4, B: 3, C: 2, D: 1 }[String(tier).toUpperCase()] || 0;
}

function renderSynergies(syn) {
  lastSyn = syn;
  const hasSides = mountMatchupsCard({
    favored: "rec-favored",
    counters: "rec-counters",
    favoredCol: "rec-col-favored",
    countersCol: "rec-col-ctr",
    meta: "rec-matchup-meta",
  }, syn);
  // Die konkreten Gegner (mit WR aus der vollen Lane-Liste) leben seit dem
  // Draft-Board nur noch dort; die Champions-Karte zeigt champion-weite Seiten.
  renderDraftMatchups();
  matchupsHaveData = hasSides;
  applyMatchupsVisibility();
  renderLiveMatchups();
  refreshBannerMatchup();
}

// ---- ProBuilds: renderProBuilds + buildProDetail liegen in probuilds.js ----

// ProBuild als Favorit speichern (Spec #5): finalBuild als benannter Build im
// Champion-Scope, exklusiv als Favorit markiert → automatisch im Live-Tab aktiv.
function saveProAsFavorite(m) {
  if (!recChampId || !LolData.items) {
    log("Kein Champion/Item-DB — Favorit nicht gespeichert.");
    return;
  }
  const ids = (m.finalBuild || []).filter(
    (id) => LolData.items[id] && !LolData.items[id].consumable
  );
  if (!ids.length) {
    log("Pro-Build leer oder nur unbekannte Items.");
    return;
  }
  const builds = LolData.getBuilds();
  const c = LolData.scopeContainer({ type: "champ", id: recChampId }, builds);
  const name = `Pro: ${m.name || "Match"}`;
  let idx = c.builds.findIndex((b) => b.name === name);

  // Toggle: ist genau dieser Pro-Build bereits der aktive Favorit → abwählen.
  const curFav = LolData.getFavoriteBuild(recChampId);
  if (idx >= 0 && curFav && curFav.index === idx) {
    LolData.setFavorite(recChampId, -1);
    liveSource = "rec";
    log(`★ Favorit aufgehoben: "${name}".`);
    showDashboardToast("builds.favRemovedToast", false);
    renderManager();
    if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
    updateGoldTarget(lastGold);
    return;
  }

  // Vollständige Pro-Daten mitspeichern → Live-Tab kann Runen/Spells/Skills/
  // Items dieses Builds genauso rendern wie eine normale Empfehlung.
  const pro = {
    name: m.name || "Match",
    runes: m.runes || {},
    spells: m.spells || [],
    skillOrder: m.skillOrder || [],
    finalBuild: m.finalBuild || [],
  };
  const build = { name, items: ids, off: [], src: "ProBuild", pro, patch: m.patch || null, assetVersion: LolData.itemVersion || LolData.version || null };
  if (idx >= 0) c.builds[idx] = build;
  else {
    c.builds.push(build);
    idx = c.builds.length - 1;
  }
  LolData.saveBuilds(builds);
  liveSource = "fav"; // direkt den Pro-Build im Live-Tab zeigen
  LolData.setFavorite(recChampId, idx); // exklusiv + aktiv
  const champ = LolData.champs?.[recChampId];
  uiScope = { type: "champ", id: recChampId, name: champ?.name };
  enableChampScope(recChampId, champ?.name);
  log(`★ Favorit gesetzt: "${name}" (${ids.length} Items) — im Live-Tab aktiv.`);
  showDashboardToast("builds.favToast", false);
  renderManager();
  if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
  updateGoldTarget(lastGold);
}

// Empfohlenen Build übernehmen: Start + Core + Stiefel + späte Items als
// neuer benannter Build im Champion-Scope, direkt aktiv
// Herkunft sichtbar neutral kategorisieren, auch für neue Anbieter. Der
// interne src-Wert bleibt für Routing und Diagnose unverändert gespeichert.
function neutralSourceLabel(src) {
  if (!src) return I18N.t("builds.origin.custom");
  if (/probuild/i.test(src)) return I18N.t("builds.origin.pro");
  return I18N.t("builds.origin.meta");
}

function adoptBuild(rec, core) {
  const championId = Number(rec.championId ?? rec.context?.championId);
  const context = { ...rec.context, championId, mode: recommendationMode(rec), assetVersion: LolData.itemVersion || LolData.version };
  const champ = LolData.champs?.[championId];
  if (!champ) return;
  const ids = [];
  for (const s of (rec.starter || []).slice(0, 1)) for (const id of s.ids) ids.push(id);
  for (const id of core.ids) ids.push(id);
  for (const b of (rec.boots || []).slice(0, 1)) for (const id of b.ids) if (!ids.includes(id)) ids.push(id);
  for (const id of (rec.late || []).slice(0, 3)) if (!ids.includes(id)) ids.push(id);
  // Unbekannte Items (Patch-Drift) und Verbrauchsgüter (Tränke/Wards aus
  // Starter-Sets) aussortieren — die gehören nicht in die Gold-Planung
  const clean = ids.filter(
    (id) => LolData.itemAvailability(id, context, "recommendation").legal && !LolData.items[id]?.consumable
  );
  if (!clean.length) return;
  const builds = LolData.getBuilds();
  const c = LolData.scopeContainer({ type: "champ", id: championId }, builds);
  // Handoff §8 (Audit P43): Build-Name ohne Provider — neutrale Kategorie.
  const name = `${neutralSourceLabel(rec.provider)} ${rec.position}`;
  const existing = c.builds.findIndex((b) => b.name === name);
  // Den belegten Patch-Stand der Quelle erhalten, ohne ihn mit der
  // unabhängigen Data-Dragon-Assetversion zu vergleichen.
  const stamp = rec.patch || null;
  if (existing >= 0) {
    c.builds[existing] = { name, items: clean, off: [], src: rec.provider, patch: stamp };
    c.active = existing;
  } else {
    c.builds.push({ name, items: clean, off: [], src: rec.provider, patch: stamp });
    c.active = c.builds.length - 1;
  }
  LolData.saveBuilds(builds);
  uiScope = { type: "champ", id: championId, name: champ.name };
  enableChampScope(championId, champ.name);
  log(`Build "${name}" übernommen (${clean.length} Items).`);
  showDashboardToast("builds.savedToast", false);
  renderManager();
  updateGoldTarget(lastGold);
  switchTab("builds"); // direkt zeigen, was übernommen wurde
}

// ---- Build-Manager -----------------------------------------------------

let ownedIds = []; // aktuelle Item-IDs aus dem Live-Spiel
// Im Manager bearbeiteter Scope (was angezeigt/editiert wird). Standard bis
// ein Champ-Pick bekannt ist.
let uiScope = { type: "default" };

// Container (builds[]+active) des aktuell bearbeiteten Scopes
function uiContainer(builds) {
  return LolData.scopeContainer(uiScope, builds);
}
function uiActiveBuild(builds) {
  const c = uiContainer(builds);
  return c.builds[c.active];
}

// Champion im Builds-Tab-Suchfeld spiegeln, sobald ein Pick bekannt ist
function enableChampScope(id, name) {
  const inp = $("build-champ");
  if (inp && name) inp.value = name;
}

// Komplettes Manager-UI neu zeichnen. Builds sind champion-zentriert
// (kein Standard-Scope): ohne gewählten Champion nur die Suche + Hinweis.
function renderManager() {
  const hasChamp = uiScope.type === "champ";
  $("build-empty").hidden = hasChamp;
  $("build-manager").hidden = !hasChamp;
  $("build-source").textContent = hasChamp ? uiScope.name : "–";
  // Referenz-Kopfzeile: Champion-Pill (24px-Icon + Name) neben der Suche.
  const pill = $("build-champ-pill");
  if (pill) {
    pill.hidden = !hasChamp;
    if (hasChamp) {
      $("build-champ-pill-name").textContent = uiScope.name || "";
      const pillIcon = $("build-champ-pill-icon");
      const pillUrl = LolData.champIconUrl(uiScope.id);
      if (pillIcon) setImgSrc(pillIcon, pillUrl);
    }
  }
  // Aktiv-Build-Marker: nur mit Champion-Scope sichtbar; „aktiv" heißt der
  // gerade ausgewählte Build ist zugleich der Favorit (Live/Overlay-Quelle).
  const setLiveBtn = $("build-set-live");
  if (setLiveBtn) {
    setLiveBtn.hidden = !hasChamp;
    if (hasChamp) {
      const fav = LolData.getFavoriteBuild(uiScope.id);
      setLiveBtn.classList.toggle("is-active", !!fav && fav.index === uiContainer().active);
    }
  }
  if (!hasChamp) {
    const proCard = $("builds-probuilds-card");
    if (proCard) proCard.hidden = true;
    return;
  }
  renderChips();
  renderTags();
  renderSearch();
  renderBuild();
  loadBuildsProbuilds(uiScope.id);
}

let buildsProSeq = 0;
let lastBuildsPro = null;
let lastBuildsProChampId = null; // Memo-Schlüssel: für welchen Champion lastBuildsPro gilt

function importProBuildToActive(m) {
  if (!m || uiScope.type !== "champ") return;
  const ids = (m.finalBuild || []).filter(
    (id) => LolData.items?.[id] && !LolData.items[id].consumable
  );
  if (!ids.length) {
    log("Pro-Build leer oder nur unbekannte Items.");
    return;
  }
  const builds = LolData.getBuilds();
  const c = LolData.scopeContainer(uiScope, builds);
  let b = c.builds[c.active];
  if (!b) {
    b = { name: `Pro: ${m.name || "Match"}`, items: ids, off: [], src: "ProBuild" };
    c.builds.push(b);
    c.active = c.builds.length - 1;
  } else {
    b.items = ids;
    b.src = b.src || "ProBuild";
  }
  LolData.saveBuilds(builds);
  showDashboardToast("builds.savedToast", false);
  renderManager();
  updateGoldTarget(lastGold);
}

function loadBuildsProbuilds(championId) {
  const card = $("builds-probuilds-card");
  const host = $("builds-probuilds");
  if (!card || !host) return;
  if (currentMode() !== "rift") { ++buildsProSeq; card.hidden = true; host.replaceChildren(); return; }
  if (!championId) {
    card.hidden = true;
    // Scope ohne Champion (Global/Rolle): Memo verwerfen, damit ein Wechsel
    // zurück auf denselben Champion wieder frische Daten holt.
    lastBuildsPro = null;
    lastBuildsProChampId = null;
    return;
  }
  card.hidden = false;
  // renderManager() läuft bei JEDER Build-Mutation (new/rename/tags/fav/import/
  // adopt) UND bei jedem Sprachwechsel. Ohne Memo feuerte jeder dieser Renders
  // ein neues fetch_probuilds und ersetzte die Liste kurz durch die
  // Loading-Karte (Netzwerk-Spam + Flackern). Gleicher Champion → aus dem Memo
  // rendern; der Re-Render zieht dabei auch neue i18n-Labels nach.
  if (championId === lastBuildsProChampId && lastBuildsPro) {
    renderBuildsProResult(lastBuildsPro);
    return;
  }
  const actions = $("builds-pro-actions");
  const champ = LolData.champs?.[championId];
  host.innerHTML = "";
  host.appendChild(stateCard("loading", "state.loading", "rec.probuildsLoading"));
  if (actions) actions.hidden = true;
  const seq = ++buildsProSeq;
  invoke("fetch_probuilds", { slug: champ?.slug || "", championId: Number(championId) })
    .then((pb) => {
      if (seq !== buildsProSeq || currentMode() !== "rift" || Number(championId) !== buildsScopeChampId()) return;
      lastBuildsPro = pb;
      lastBuildsProChampId = championId;
      renderBuildsProResult(pb);
    })
    .catch((err) => {
      if (seq !== buildsProSeq || currentMode() !== "rift" || Number(championId) !== buildsScopeChampId()) return;
      // Fehler NICHT memoisieren — der nächste Render darf es neu versuchen.
      lastBuildsPro = null;
      lastBuildsProChampId = null;
      host.innerHTML = "";
      const card = stateCard("error", "state.error");
      card.appendChild(el("div", "state-card-body", `${I18N.t("builds.origin.pro")}: ${providerDiagnosticText(err)}`));
      host.appendChild(card);
      log(`Builds-ProBuilds: ${err}`);
    });
}

// Liste + Import-Knopf aus einer Pro-Build-Antwort rendern. Eigene Funktion,
// damit Fetch- und Memo-Pfad nicht auseinanderdriften.
function renderBuildsProResult(pb) {
  const actions = $("builds-pro-actions");
  renderProBuilds(pb, "builds-probuilds");
  const top = pb?.matches?.[0];
  if (actions) {
    actions.hidden = !top;
    const btn = $("builds-pro-import");
    if (btn) btn.onclick = () => importProBuildToActive(top);
  }
}


// ---- Build-Tags --------------------------------------------------------
// Tags klassifizieren Builds (SoloQ/Pro/ARAM/Splitpush). Presets sind
// Toggle-Chips, eigene Tags per Prompt. Gespeichert pro Build in builds_v2.
const TAG_PRESETS = ["SoloQ", "Pro", "ARAM", "Splitpush", "Flex"];

function renderTags() {
  const wrap = $("build-tags");
  if (!wrap) return;
  wrap.innerHTML = "";
  const b = uiActiveBuild();
  if (!b) return;
  const tags = b.tags || [];
  for (const t of TAG_PRESETS) {
    const on = tags.includes(t);
    const chip = el("button", "tag-chip" + (on ? " on" : ""), t);
    chip.title = on ? "Tag entfernen" : "Tag setzen";
    chip.addEventListener("click", () => toggleTag(t));
    wrap.appendChild(chip);
  }
  // Eigene Tags (nicht in den Presets) als entfernbare Chips
  for (const t of tags.filter((x) => !TAG_PRESETS.includes(x))) {
    const chip = el("button", "tag-chip on custom", `${t} ×`);
    chip.title = "Eigenen Tag entfernen";
    chip.addEventListener("click", () => toggleTag(t));
    wrap.appendChild(chip);
  }
  const add = el("button", "tag-chip add", "+ eigener");
  add.title = "Eigenen Tag hinzufügen";
  add.addEventListener("click", () => {
    const t = (prompt(I18N.t("builds.tagPrompt")) || "").trim();
    if (t) toggleTag(t, true);
  });
  wrap.appendChild(add);
}

function toggleTag(t, addOnly) {
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  if (!b) return;
  b.tags = b.tags || [];
  const i = b.tags.indexOf(t);
  if (i >= 0 && !addOnly) b.tags.splice(i, 1);
  else if (i < 0) b.tags.push(t);
  LolData.saveBuilds(builds);
  renderTags();
  renderChips();
}

// Build-Chips des Champions: anklicken = aktiv; ★ = Favorit (Live-Tab nutzt ihn)
function renderChips() {
  const wrap = $("build-chips");
  wrap.innerHTML = "";
  const c = uiContainer();
  c.builds.forEach((b, i) => {
    const chip = document.createElement("button");
    chip.className = "chip" + (i === c.active ? " active" : "") + (b.fav ? " fav" : "");
    // Favorit-Stern (exklusiv pro Champion)
    const fav = el("span", "chip-fav" + (b.fav ? " on" : ""), "★");
    fav.title = I18N.t(b.fav ? "builds.favTitleOn" : "builds.favTitleOff");
    const onFav = (ev) => {
      ev.stopPropagation();
      ev.preventDefault();
      if (uiScope.type !== "champ") return;
      LolData.toggleFavorite(uiScope.id, i);
      // Neuen Zustand aus dem Speicher lesen (b.fav wäre der alte, kopierte Wert)
      const nowFav = LolData.getFavoriteBuild(uiScope.id);
      const isFav = !!(nowFav && nowFav.index === i);
      renderManager();
      updateGoldTarget(lastGold);
      if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
      log(`Favorit ${isFav ? "gesetzt" : "aufgehoben"}: ${b.name}`);
    };
    // pointerdown zusätzlich zu click → zuverlässig auch wenn der Button-Klick
    // den Span-Klick sonst „verschluckt".
    fav.addEventListener("click", onFav);
    chip.appendChild(fav);
    chip.appendChild(el("span", "chip-name", b.name));
    // Deutliches Favorit-Label am Chip (nicht nur der kleine Stern)
    if (b.fav) chip.appendChild(el("span", "chip-fav-badge", I18N.t("builds.favBadge")));
    chip.appendChild(el("span", "chip-count", String(b.items.length)));
    // Herkunft klar markieren: Provider/ProBuild/Import aus b.src; ohne
    // Quelle ist es ein von Hand angelegter Build → „Custom".
    chip.appendChild(el("span", "chip-src", neutralSourceLabel(b.src)));
    // Der belegte Statistikpatch ist kein Assetpatch. Ohne passende aktuelle
    // Quellversion wird keine künstliche Veraltung behauptet.
    if (b.patch) {
      chip.appendChild(el("span", "tag", I18N.t("builds.savedVersion").replace("{patch}", b.patch)));
    }
    // Tags am Chip andeuten (max. 2, Rest als +N)
    (b.tags || []).slice(0, 2).forEach((t) => chip.appendChild(el("span", "chip-tag", t)));
    if ((b.tags || []).length > 2) chip.appendChild(el("span", "chip-tag", `+${b.tags.length - 2}`));
    chip.addEventListener("click", () => selectBuild(i));
    wrap.appendChild(chip);
  });
}

function selectBuild(i) {
  const builds = LolData.getBuilds();
  uiContainer(builds).active = i;
  LolData.saveBuilds(builds);
  if (uiScope.type === "champ") LolData.setFavorite(uiScope.id, i);
  renderManager();
  updateGoldTarget(lastGold);
  if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
}

// Aktiv-Build-Knopf: setzt den aktiven Build als Favorit (nur setzen — der
// Chip-★ bleibt der Weg zum Abwählen), gleiche Folgeschritte wie der Fav-Pfad.
$("build-set-live")?.addEventListener("click", () => {
  if (uiScope.type !== "champ") return;
  LolData.setFavorite(uiScope.id, uiContainer().active);
  renderManager();
  updateGoldTarget(lastGold);
  if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
});

$("build-new").addEventListener("click", () => {
  const builds = LolData.getBuilds();
  const c = uiContainer(builds);
  const name = (prompt(I18N.t("builds.newPrompt"), `Build ${c.builds.length + 1}`) || "").trim();
  if (!name) return;
  c.builds.push({ name, items: [], off: [] });
  c.active = c.builds.length - 1;
  LolData.saveBuilds(builds);
  log(`Neuer Build "${name}" angelegt.`);
  renderManager();
  updateGoldTarget(lastGold);
});

$("build-rename").addEventListener("click", () => {
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  if (!b) return;
  const name = (prompt(I18N.t("builds.renamePrompt"), b.name) || "").trim();
  if (!name) return;
  b.name = name;
  LolData.saveBuilds(builds);
  renderManager();
});

$("build-delete").addEventListener("click", () => {
  const builds = LolData.getBuilds();
  const c = uiContainer(builds);
  if (c.builds.length <= 1) {
    // Letzten Build nicht löschen, nur leeren
    c.builds[0] = { name: c.builds[0].name, items: [], off: [] };
    LolData.saveBuilds(builds);
    log("Build geleert.");
  } else {
    const [del] = c.builds.splice(c.active, 1);
    c.active = Math.max(0, c.active - 1);
    LolData.saveBuilds(builds);
    log(`Build "${del.name}" gelöscht.`);
  }
  renderManager();
  updateGoldTarget(lastGold);
});

// ---- Scope-Tabs --------------------------------------------------------

// Builds-Tab Champion-Suche: wählt den Champion, dessen Builds bearbeitet
// werden (Vorab-Erstellung), ersetzt den entfernten Standard-Scope.
$("build-champ").addEventListener("change", () => {
  const c = champByName($("build-champ").value);
  if (!c) return;
  $("build-champ").value = c.name;
  // Autocomplete hat diesen Scope bereits gesetzt. Ein Blur darf das gerade
  // angeklickte Item nicht zwischen Pointerdown und Click aus dem DOM entfernen.
  if (uiScope.type === "champ" && Number(uiScope.id) === Number(c.id)) return;
  uiScope = { type: "champ", id: c.id, name: c.name };
  renderManager();
  updateGoldTarget(lastGold);
});

// ---- Item-Suche --------------------------------------------------------

const searchInput = $("item-search");
searchInput.addEventListener("input", () => renderSearch());
// Enter: besten Treffer direkt übernehmen
searchInput.addEventListener("keydown", (ev) => {
  if (ev.key !== "Enter" || !LolData.items) return;
  const top = LolData.searchItems(searchInput.value, 1, buildsDataContext())[0];
  if (top) addItemToBuild(top.id);
});
$("search-clear").addEventListener("click", () => {
  searchInput.value = "";
  renderSearch();
  searchInput.focus();
});

function renderSearch() {
  const grid = $("search-results");
  grid.innerHTML = "";
  if (!LolData.items) return;
  const highlighted = new Set(popularItemsNotInBuild(uiActiveBuild()?.items || []).map(row => row.id));
  const results = LolData.searchItems(searchInput.value, 400, buildsDataContext()).filter(row => !highlighted.has(row.id));
  for (const r of results) {
    const cell = document.createElement("button");
    cell.className = "item-cell" + (r.final ? "" : " comp");
    cell.title = `${r.name} — ${r.gold} G${r.final ? "" : " (Komponente)"}`;
    const url = LolData.iconUrl(r.id) || LolData.itemIconUrl(r.id);
    if (url) cell.appendChild(imgEl(url, null, r.name));
    const g = document.createElement("span");
    g.className = "cost";
    g.textContent = r.gold;
    cell.appendChild(g);
    cell.addEventListener("click", () => addItemToBuild(r.id));
    grid.appendChild(cell);
  }
  if (!results.length) {
    const empty = document.createElement("div");
    empty.className = "grid-empty";
    empty.textContent = "Keine Treffer.";
    grid.appendChild(empty);
  }
}

// Such-Treffer ans Ende des aktiven Builds hängen
function addItemToBuild(id) {
  if (!LolData.itemAvailability(id, buildsDataContext(), "shop").legal) return;
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  b.items.push(id);
  LolData.saveBuilds(builds);
  log(`Hinzugefügt: ${LolData.items[id]?.name || id}`);
  renderChips();
  renderBuild();
  updateGoldTarget(lastGold);
}

// ---- Text-/JSON-Import (Fallback) --------------------------------------

function parseBuildInput() {
  if (!LolData.items) {
    log("Item-DB noch nicht geladen, kurz warten.");
    return null;
  }
  const raw = $("build-input").value;
  // LoL-Item-Set-JSON (Export aus dem Client) zuerst probieren
  const set = LolData.parseItemSet(raw.trim(), buildsDataContext());
  if (set) {
    const names = set.ids.map((id) => LolData.items[id]?.name).join(", ");
    log(`Item-Set "${set.title || "?"}" erkannt: ${names}`);
    return set.ids;
  }
  const lines = raw
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  const ids = [];
  for (const line of lines) {
    const id = LolData.matchItem(line, buildsDataContext());
    if (id) ids.push(id);
    else log(`Item nicht erkannt: "${line}"`);
  }
  if (!ids.length) log("Kein Item erkannt — nichts gespeichert.");
  return ids.length ? ids : null;
}

$("build-import").addEventListener("click", () => {
  const ids = parseBuildInput();
  if (!ids) {
    showDashboardToast("builds.importFailed", false);
    return;
  }
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  b.items = ids;
  b.off = []; // alte Abwahl-Positionen passen nicht auf neuen Build
  b.src = "Import";
  LolData.saveBuilds(builds);
  log(`In Build "${b.name}" geladen: ${ids.length} Items`);
  showDashboardToast("builds.importedToast", false);
  $("build-input").value = "";
  renderManager();
  updateGoldTarget(lastGold);
});

// Auto-Import Button: Runen und Spells aus der aktuellen Empfehlung direkt an den LCU schicken
const btnAutoImport = $("btn-auto-import");
if (btnAutoImport) {
  btnAutoImport.addEventListener("click", () => {
    if (!lastRec || !lastRecChampObj) {
      log("Keine Empfehlung zum Importieren gefunden.");
      return;
    }
    const name = `Companion: ${lastRecChampObj.name} ${lastRec.position || ""}`.trim();
    
    // Runen: der normalisierte Provider-Vertrag heißt runePages (4 Primär,
    // 2 Sekundär, 3 Shards). Der alte Zugriff auf lastRec.runes war seit der
    // Provider-Normalisierung tot und ließ Auto-Import still nichts tun.
    const page = lastRec.runePages?.[0];
    const primaryRunes = Array.isArray(page?.runes) ? page.runes.slice(0, 4) : [];
    const secondaryRunes = Array.isArray(page?.secondary) ? page.secondary.slice(0, 2) : [];
    const shards = Array.isArray(page?.shards) ? page.shards.slice(0, 3) : [];
    const primaryStyle = LolData.runes?.[primaryRunes[0]]?.tree;
    const subStyle = LolData.runes?.[secondaryRunes[0]]?.tree;
    const perks = [...primaryRunes, ...secondaryRunes, ...shards];

    if (primaryStyle && subStyle && perks.length === 9) {
      invoke("import_runes", { name, primaryStyle, subStyle, perks })
        .then(() => log("Runen erfolgreich importiert."))
        .catch((e) => log(`Fehler beim Runen-Import: ${e}`));
    } else if (!modeHidesRunes(lastRec.position)) {
      log("Runen-Import übersprungen: Empfehlung ist unvollständig.");
    }
    
    // Spells
    if (lastRec.spells && lastRec.spells.length > 0) {
      const s = lastRec.spells[0];
      if (s.ids && s.ids.length >= 2) {
        invoke("import_spells", { spell1: s.ids[0], spell2: s.ids[1] })
          .then(() => log("Spells erfolgreich importiert."))
          .catch((e) => log(`Fehler beim Spell-Import: ${e}`));
      }
    }
  });
}

// ---- Build-Liste -------------------------------------------------------

function renderBuild() {
  const listEl = $("build-list");
  listEl.innerHTML = "";
  if (!LolData.items) return;
  // build-source zeigt den bearbeiteten Champion (champion-zentriert)
  $("build-source").textContent = uiScope.type === "champ" ? uiScope.name : "–";

  // Angezeigt/editiert wird der Build des UI-Scopes
  const b = uiActiveBuild();
  // Herkunft des aktiven Builds deutlich markieren (übernommen vs. eigen)
  const origin = $("build-origin");
  if (b && b.src) {
    origin.hidden = false;
    origin.textContent = neutralSourceLabel(b.src);
  } else {
    origin.hidden = true;
  }
  const list = b ? b.items : [];
  const off = b ? b.off || [] : [];
  // Referenz-Fußzeile (4-builds.png): Gesamtgold der aktiven Zeilen — Items,
  // die per Checkbox aus der Planung genommen wurden, zählen nicht mit.
  const totalEl = $("build-gold-total");
  if (totalEl) {
    const goldTotal = list.reduce(
      (sum, id, i) => (off.includes(i) || !LolData.itemAvailability(id, buildsDataContext(), "target").legal ? sum : sum + (Number(LolData.items[id]?.gold) || 0)),
      0
    );
    totalEl.textContent = list.length
      ? goldTotal.toLocaleString(I18N.getLang()) + " g"
      : "–";
  }
  const active = LolData.effectiveBuild(list.filter((_, i) => !off.includes(i)));
  const counts = LolData.ownedCounts(ownedIds);
  const next = LolData.nextBuildItem(active, ownedIds);
  let nextMarked = false;
  list.forEach((id, i) => {
    const li = document.createElement("li");
    li.draggable = true;
    li.dataset.index = String(i);
    const isOff = off.includes(i);
    const available = LolData.itemAvailability(id, buildsDataContext(), "target").legal;
    li.classList.toggle("item-unavailable", !available);
    if (!available) li.title = I18N.t("builds.itemUnavailable");

    const handle = el("span", "build-drag-handle", "⋮⋮");
    handle.title = I18N.t("builds.modeBuild");
    li.appendChild(handle);
    li.appendChild(el("span", "build-idx", String(i + 1)));

    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = !isOff;
    cb.disabled = !available;
    cb.title = available ? I18N.t("builds.includeItem") : I18N.t("builds.itemUnavailable");
    cb.addEventListener("change", () => toggleBuildItem(i));
    li.appendChild(cb);

    const icon = LolData.iconUrl(id) || LolData.itemIconUrl(id);
    if (icon) li.appendChild(imgEl(icon, "li-icon", ""));

    const name = document.createElement("span");
    name.textContent = LolData.items[id]?.name || `Item ${id}`;
    name.className = "item-name";
    name.title = available ? I18N.t("builds.setTarget") : I18N.t("builds.itemUnavailable");
    if (available) name.addEventListener("click", () => setManualTarget(id));
    li.appendChild(name);
    if (!available) li.appendChild(el("span", "item-acquisition", I18N.t("builds.itemUnavailable")));
    const gold = available ? Number(LolData.items[id]?.gold) : NaN;
    if (Number.isFinite(gold) && gold > 0) {
      li.appendChild(el("span", "build-gold", gold.toLocaleString(I18N.getLang()) + " g"));
    }
    if (
      LolData.getTargetMode() === "manual" &&
      LolData.getFlexTarget() === id
    ) {
      li.classList.add("target");
      li.appendChild(el("span", "badge", I18N.t("builds.target")));
    }

    if (isOff) {
      li.classList.add("off");
    } else if (counts[id] > 0) {
      counts[id]--;
      li.classList.add("owned");
    } else if (id === next && !nextMarked) {
      li.classList.add("next");
      nextMarked = true;
    }

    const up = document.createElement("button");
    up.textContent = "↑";
    up.className = "move";
    up.title = "Nach oben";
    up.addEventListener("click", () => moveInBuild(i, -1));
    const down = document.createElement("button");
    down.textContent = "↓";
    down.className = "move";
    down.title = "Nach unten";
    down.addEventListener("click", () => moveInBuild(i, 1));
    li.append(up, down);

    const rm = document.createElement("button");
    rm.textContent = "×";
    rm.className = "remove";
    rm.title = "Aus dem Build entfernen";
    rm.addEventListener("click", () => removeFromBuild(i));
    li.appendChild(rm);

    li.addEventListener("dragstart", (ev) => {
      ev.dataTransfer.setData("text/plain", String(i));
      ev.dataTransfer.effectAllowed = "move";
      li.classList.add("dragging");
    });
    li.addEventListener("dragend", () => li.classList.remove("dragging"));
    li.addEventListener("dragover", (ev) => {
      ev.preventDefault();
      li.classList.add("drop-target");
    });
    li.addEventListener("dragleave", () => li.classList.remove("drop-target"));
    li.addEventListener("drop", (ev) => {
      ev.preventDefault();
      li.classList.remove("drop-target");
      const from = Number(ev.dataTransfer.getData("text/plain"));
      if (Number.isFinite(from) && from !== i) moveBuildTo(from, i);
    });
    listEl.appendChild(li);
  });
  renderBuildItemQuickPick(list);
}

// Off-Indizes nach einer Positionsverschiebung von a→b mitnehmen
function remapOff(off, a, b) {
  return off.map((i) => (i === a ? b : i === b ? a : i));
}

function moveBuildTo(from, to) {
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  if (!b || from === to || from < 0 || to < 0 || from >= b.items.length || to >= b.items.length) return;
  const [item] = b.items.splice(from, 1);
  b.items.splice(to, 0, item);
  const off = b.off || [];
  b.off = off.map((i) => {
    if (i === from) return to;
    if (from < to && i > from && i <= to) return i - 1;
    if (to < from && i >= to && i < from) return i + 1;
    return i;
  });
  LolData.saveBuilds(builds);
  renderBuild();
  updateGoldTarget(lastGold);
}

// Audit P32: Die Schnellauswahl speist sich aus der Empfehlung DES
// Build-Champions — nicht aus der des Champions-Tabs (lastRec). Eigener
// kleiner Cache; die globale Empfehlung bleibt unangetastet. Trifft die
// Antwort ein, rendert die Schnellauswahl nach (Nachrücken bleibt erhalten).
let buildsQpRec = null, buildsQpChampId = null, buildsQpSeq = 0, lastQpBuildIds = [];
let buildsQpKey = "", buildsQpStatus = "unavailable", buildsQpExpires = 0;
function buildsScopeChampId() {
  return uiScope?.type === "champ" && uiScope.id ? Number(uiScope.id) : null;
}
function buildsDataContext() { return browseDataContext(buildsScopeChampId()); }
function quickPickRec() {
  let context = buildsDataContext();
  let key = dataContextKey(context);
  if (key === buildsQpKey && (buildsQpStatus === "loading" || Date.now() < buildsQpExpires)) return buildsQpRec;
  buildsQpKey = key; buildsQpChampId = context.championId; buildsQpRec = null;
  const seq = ++buildsQpSeq;
  buildsQpStatus = context.championId ? "loading" : "unavailable";
  buildsQpExpires = Date.now() + 60_000;
  if (!context.championId) return null;
  LolData.loadMeta().then(() => {
    if (seq !== buildsQpSeq) return null;
    const hydrated = buildsDataContext();
    if (dataContextKey(context, false) !== dataContextKey(hydrated, false)) {
      renderBuildItemQuickPick(lastQpBuildIds); return null;
    }
    context = hydrated; key = dataContextKey(context); buildsQpKey = key;
    const champ = LolData.champs?.[context.championId];
    if (!champ) throw new Error("unknown-champion");
    return invoke("fetch_recommendations", { slug: champ.slug, championId: context.championId,
      position: context.position, tier: context.tier, region: context.region, modeVariant: context.modeVariant });
  }).then(rec => {
    if (seq !== buildsQpSeq) return;
    if (key !== dataContextKey(buildsDataContext())) {
      renderBuildItemQuickPick(lastQpBuildIds); return;
    }
    if (!recommendationMatches(rec, context)) throw new Error("incompatible-context");
    buildsQpRec = rec;
    buildsQpStatus = rec.sections?.itemPopularity?.status || (rec.itemPopularity?.length ? "available" : "unavailable");
    buildsQpExpires = Date.now() + 300_000;
    renderBuildItemQuickPick(lastQpBuildIds);
    renderSearch();
  }).catch(error => {
    if (seq !== buildsQpSeq) return;
    const current = buildsDataContext();
    if (dataContextKey(context, false) !== dataContextKey(current, false)) {
      renderBuildItemQuickPick(lastQpBuildIds); return;
    }
    // Auch ein Metadatenfehler beendet den Ladezustand, selbst wenn zuvor
    // schon eine neue Manifestversion bekannt wurde.
    buildsQpKey = dataContextKey(current);
    buildsQpStatus = "error"; buildsQpRec = null;
    buildsQpExpires = Date.now() + 60_000;
    log("Item popularity: " + error);
    renderBuildItemQuickPick(lastQpBuildIds);
  });
  return null;
}

function popularItemsNotInBuild(buildIds) {
  const inBuild = new Set((buildIds || []).map(Number));
  const rec = quickPickRec();
  const context = buildsDataContext();
  const best = new Map();
  for (const row of rec?.itemPopularity || []) {
    const id = Number(row.id);
    if (!Number.isFinite(row.pickRate) || row.pickRate < 0 || !["buy-rate", "last-item-pick-rate", "item-pick-rate"].includes(row.metric) || (row.metric !== "buy-rate" && row.pickRate > 1)) continue;
    if (inBuild.has(id) || !LolData.itemAvailability(id, context, "shop").legal || LolData.items[id]?.consumable) continue;
    // Einzelitem-Populationen werden nicht mit Buildkombinationen vermischt.
    if (!best.has(id)) best.set(id, { ...row, id, name: LolData.items[id].name, gold: LolData.items[id].gold });
  }
  return [...best.values()].sort((a, b) => b.pickRate - a.pickRate || a.id - b.id).slice(0, 8);
}

function renderBuildItemQuickPick(buildIds) {
  const panel = $("build-item-qp");
  const grid = $("build-item-qp-grid");
  const empty = $("build-item-qp-empty");
  if (!panel || !grid || !empty) return;
  lastQpBuildIds = Array.isArray(buildIds) ? [...buildIds] : [];
  if (!uiActiveBuild() || !LolData.items) {
    panel.hidden = true;
    return;
  }
  panel.hidden = false;
  grid.textContent = "";
  const rows = popularItemsNotInBuild(buildIds);
  const metric = buildsQpRec?.itemPopularity?.[0]?.metric;
  const labelKey = metric === "buy-rate" ? "builds.itemQp" : metric === "last-item-pick-rate" ? "builds.lastItemPicks" : metric === "item-pick-rate" ? "builds.itemPickRate" : "builds.itemPopularity";
  const label = $("build-item-popularity-label");
  if (label) { label.dataset.i18n = labelKey; label.textContent = I18N.t(labelKey); }
  empty.hidden = rows.length > 0;
  const emptyKey = buildsQpStatus === "loading" ? "builds.popularityLoading"
    : buildsQpStatus === "error" ? "builds.popularityError"
    : buildsQpRec?.itemPopularity?.length ? "builds.popularityIncluded" : "builds.popularityUnavailable";
  empty.dataset.i18n = emptyKey; empty.textContent = I18N.t(emptyKey);
  for (const row of rows) {
    const tile = el("button", "qp-tile");
    tile.type = "button";
    const rate = row.metric === "buy-rate" ? I18N.t("items.buyRate").replace("{n}", row.pickRate.toFixed(2)) : I18N.t("items.pickRate").replace("{n}", pct(row.pickRate));
    tile.title = [row.name, rate, row.gold ? row.gold.toLocaleString(I18N.getLang()) + " g" : ""]
      .filter(Boolean).join(" · ");
    tile.appendChild(imgEl(
      LolData.iconUrl(row.id) || LolData.itemIconUrl(row.id),
      "qp-tile-icon",
      row.name
    ));
    tile.appendChild(el("span", "qp-tile-name", row.name));
    tile.addEventListener("click", () => addItemToBuild(row.id));
    grid.appendChild(tile);
  }
}

// Item im aktiven Build um eine Position verschieben (dir = -1 oder +1)
function moveInBuild(pos, dir) {
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  const j = pos + dir;
  if (!b || j < 0 || j >= b.items.length) return;
  [b.items[pos], b.items[j]] = [b.items[j], b.items[pos]];
  b.off = remapOff(b.off || [], pos, j);
  LolData.saveBuilds(builds);
  renderBuild();
  updateGoldTarget(lastGold);
}

// Manuelles Ziel setzen (Klick oder Companion-Hotkey) und Modus umschalten.
// Nur Hotkey-Ziele werden am Spielende automatisch verworfen.
let hotkeyTargetActive = false;
function setManualTarget(id, source = "click") {
  if (!LolData.itemAvailability(id, activeMatchContext || buildsDataContext(), "target").legal) {
    showDashboardToast("builds.itemUnavailable", false);
    return;
  }
  LolData.setFlexTarget(id);
  LolData.setTargetMode("manual");
  hotkeyTargetActive = source === "hotkey";
  syncModeRadios();
  const item = LolData.items[id]?.name || id;
  log(source === "hotkey"
    ? I18N.t("settings.hotkeys.targetChanged").replace("{item}", item)
    : `Manuelles Ziel: ${item}`);
  renderBuild();
  updateGoldTarget(lastGold);
}

function syncModeRadios() {
  const mode = LolData.getTargetMode();
  document
    .querySelectorAll('input[name="tmode"]')
    .forEach((r) => (r.checked = r.value === mode));
}

document.querySelectorAll('input[name="tmode"]').forEach((r) =>
  r.addEventListener("change", () => {
    LolData.setTargetMode(r.value);
    hotkeyTargetActive = false;
    if (r.value === "build") LolData.setFlexTarget(null);
    log(
      r.value === "manual"
        ? "Manuelles Ziel: Item in der Liste anklicken."
        : "Zurück zur Build-Reihenfolge."
    );
    renderBuild();
    updateGoldTarget(lastGold);
  })
);

// Haken umschalten: genau dieses Vorkommen (Position) im UI-Build togglen
function toggleBuildItem(pos) {
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  if (!b) return;
  b.off = b.off || [];
  const idx = b.off.indexOf(pos);
  if (idx === -1) b.off.push(pos);
  else b.off.splice(idx, 1);
  LolData.saveBuilds(builds);
  const id = b.items[pos];
  log(
    `${LolData.items[id]?.name || id}: ${idx === -1 ? "ausgeblendet" : "wieder berücksichtigt"}`
  );
  renderBuild();
  updateGoldTarget(lastGold);
}

// Eintrag an Position aus dem UI-Build löschen; Off-Indizes dahinter rücken nach
function removeFromBuild(pos) {
  const builds = LolData.getBuilds();
  const b = uiActiveBuild(builds);
  if (!b || pos < 0 || pos >= b.items.length) return;
  const [id] = b.items.splice(pos, 1);
  b.off = (b.off || [])
    .filter((i) => i !== pos)
    .map((i) => (i > pos ? i - 1 : i));
  LolData.saveBuilds(builds);
  log(`Aus Build entfernt: ${LolData.items[id]?.name || id}`);
  renderChips();
  renderBuild();
  updateGoldTarget(lastGold);
}

let lastGold = 0;

// Barrierefreier Goldfortschritt aus dem gemeinsamen Rezeptmodell.
function goldProgressTrack(cost, available, label, className = "component-gold-track") {
  const pct = cost > 0 ? Math.min(100, Math.max(0, available / cost * 100)) : 100;
  const track = el("div", className);
  track.setAttribute("role", "progressbar");
  track.setAttribute("aria-label", label);
  track.setAttribute("aria-valuemin", "0");
  track.setAttribute("aria-valuemax", "100");
  track.setAttribute("aria-valuenow", String(Math.round(pct)));
  const fill = el("span");
  fill.style.width = `${pct}%`;
  track.appendChild(fill);
  return track;
}

function componentGoldRow(r) {
  const row = el("div", "live-component" + (r.affordable ? " affordable" : ""));
  row.appendChild(imgEl(LolData.iconUrl(r.id) || LolData.itemIconUrl(r.id), "", r.name));
  const body = el("div", "component-copy");
  const header = el("div", "component-head");
  const text = r.owned ? I18N.t("live.componentOwned") : r.affordable ? I18N.t("live.buyable") : I18N.t("live.goldToGo").replace("{g}", Math.ceil(r.missing).toLocaleString(I18N.getLang()));
  header.append(el("span", "component-name", r.name), el("span", "component-missing", text));
  body.append(header, goldProgressTrack(r.cost, r.goldBefore, `${r.name} · ${text}`));
  row.appendChild(body);
  return row;
}

function updateGoldTarget(currentGold) {
  lastGold = Number(currentGold) || 0;
  const row = $("next-row");
  const componentsWrap = $("next-components-wrap");
  const thenWrap = $("next-then-wrap");
  const liveName = wasInGame ? $("live-champ").textContent : null;
  const build = LolData.items ? LolData.getBuild(liveName, activeMatchContext || buildsDataContext()) : [];
  let target = null;
  if (LolData.items && LolData.getTargetMode() === "manual") {
    const manual = LolData.getFlexTarget();
    if (manual != null && LolData.itemAvailability(manual, activeMatchContext || buildsDataContext(), "target").legal) target = manual;
  }
  if (target == null && LolData.items) target = LolData.resolveTarget(build, ownedIds, activeMatchContext || buildsDataContext());

  if (target == null || !LolData.itemAvailability(target, activeMatchContext || buildsDataContext(), "target").legal) {
    row.hidden = true;
    componentsWrap.hidden = true;
    thenWrap.hidden = true;
    updateOverlayDiagram(null, 0, build);
    renderOverlayInlinePreview();
    return;
  }

  const item = LolData.items[target];
  const netCost = Math.max(0, LolData.netCost(target, ownedIds, activeMatchContext || buildsDataContext()));
  const missing = Math.max(0, netCost - lastGold);
  const progress = netCost > 0 ? Math.min(100, Math.max(0, (lastGold / netCost) * 100)) : 100;
  row.hidden = false;
  $("next-name").textContent = item.name;
  $("next-total").textContent = (Number(item.gold) || netCost).toLocaleString(I18N.getLang()) + " g";
  $("next-gold").textContent = missing <= 0
    ? I18N.t("live.buyable")
    : I18N.t("live.goldToGo").replace("{g}", Math.ceil(missing));
  $("next-progress").style.width = progress + "%";
  const track = $("next-progress").parentElement;
  track.removeAttribute("aria-hidden");
  track.setAttribute("role", "progressbar");
  track.setAttribute("aria-label", `${item.name} · ${$("next-gold").textContent}`);
  track.setAttribute("aria-valuemin", "0");
  track.setAttribute("aria-valuemax", "100");
  track.setAttribute("aria-valuenow", String(Math.round(progress)));
  const icon = $("next-icon");
  const iconUrl = LolData.iconUrl(target) || LolData.itemIconUrl(target);
  setImgSrc(icon, iconUrl);
  icon.alt = item.name;
  $("live-build-tag").textContent = liveBuildLabel(liveName);

  // Komponenten-Gold über die geteilte Logik (shared.js componentGoldRows) —
  // dieselbe Bewertung nutzt das In-Game-Overlay und die Settings-Preview.
  const componentHost = $("next-components");
  componentHost.textContent = "";
  for (const r of LolData.componentGoldRows(target, ownedIds, lastGold, activeMatchContext || buildsDataContext())) {
    componentHost.appendChild(componentGoldRow(r));
  }
  componentsWrap.hidden = componentHost.childElementCount === 0;
  $("next-held").textContent = I18N.t("live.heldGold").replace("{g}", Math.floor(lastGold).toLocaleString(I18N.getLang()));

  const thenHost = $("next-then");
  thenHost.textContent = "";
  const remaining = LolData.remainingBuildTargets(build, ownedIds);
  const targetIndex = remaining.indexOf(target);
  const thenIds = targetIndex >= 0 ? remaining.slice(targetIndex + 1) : remaining;
  for (const id of thenIds) {
    const next = LolData.items[id];
    thenHost.appendChild(imgEl(LolData.iconUrl(id) || LolData.itemIconUrl(id), null, next?.name || String(id)));
  }
  thenWrap.hidden = thenHost.childElementCount === 0;

  // Handoff §8: Hotkey-Diagramm + Settings-Inline-Vorschau am selben Ziel-
  // und Goldstand halten (Audit 47f/P45).
  updateOverlayDiagram(target, missing, build);
  renderOverlayInlinePreview();
}

// Handoff §8 (Audit 47f): Diagramm zeigt die ECHTE Zielkette des aktiven
// Builds und das reale Gold-Defizit statt statischer i18n-Literale. data-i18n
// wird entfernt, damit ein Sprachwechsel die dynamischen Texte nicht
// zurücksetzt.
function updateOverlayDiagram(target, missing, build) {
  const chain = document.querySelector(".hk-chain");
  const example = document.querySelector(".hk-example");
  if (!chain || !example) return;
  const remaining = LolData.items && Array.isArray(build)
    ? LolData.remainingBuildTargets(build, ownedIds)
    : [];
  chain.textContent = "";
  if (remaining.length) {
    chain.removeAttribute("data-i18n");
    for (const id of remaining) {
      const item = LolData.items[id];
      const chip = el("span", "hk-chain-item" + (id === target ? " on" : ""));
      const iconUrl = LolData.iconUrl(id) || LolData.itemIconUrl(id);
      if (iconUrl) chip.appendChild(imgEl(iconUrl, "hk-chain-icon", item?.name || String(id)));
      chip.appendChild(el("span", "hk-chain-name", item?.name || String(id)));
      chain.appendChild(chip);
    }
  } else {
    chain.dataset.i18n = "settings.overlay.diagram.chain";
    chain.textContent = I18N.t("settings.overlay.diagram.chain");
  }
  if (target != null && LolData.items?.[target]) {
    example.removeAttribute("data-i18n");
    example.textContent = replaceTokens(I18N.t("settings.overlay.diagram.until"), {
      g: Math.ceil(Math.max(0, missing)).toLocaleString(I18N.getLang()),
      item: LolData.items[target].name,
    });
  }
}

// Handoff §8 (Audit P45): Inline-Vorschau des Overlays in den Settings —
// echter Inhalt (aktiver Build, Goldleiste, Komponenten-Gold über die
// geteilte shared.js-Logik); die Box füllt die Kartenbreite statt zu
// letterboxen. Fußnote: ★ Build · Opacity% · hold Taste.
function renderOverlayInlinePreview(targetOverride = null) {
  const host = $("overlay-inline-preview");
  if (!host) return;
  host.textContent = "";
  const alpha = Number(AppStorage.getItem("overlayOpacity_v1")) || 55;
  const champName = LolData.getCurrentChamp?.()?.name || lastRecChampObj?.name || null;
  const build = LolData.items ? LolData.getBuild(champName, activeMatchContext || buildsDataContext()) : [];
  const targets = LolData.items ? LolData.remainingBuildTargets(build, ownedIds) : [];
  const canCycle = targets.length > 0;
  for (const button of [$("hk-cycle-prev"), $("hk-cycle-next")]) {
    if (button) button.disabled = !canCycle;
  }
  if (!canCycle) {
    const status = $("build-hotkeys-status");
    if (status) {
      status.dataset.i18n = "settings.hotkeys.noTarget";
      status.textContent = I18N.t("settings.hotkeys.noTarget");
    }
  }
  const target = targetOverride != null
    ? Number(targetOverride)
    : LolData.items ? LolData.resolveTarget(build, ownedIds, activeMatchContext || buildsDataContext()) : null;
  if (target == null || !LolData.itemAvailability(target, activeMatchContext || buildsDataContext(), "target").legal) {
    host.hidden = false;
    const head = el("div", "live-buy-target");
    const main = el("div", "live-buy-main");
    const nameRow = el("div", "live-buy-name-row");
    nameRow.appendChild(el("span", "ov-prev-name", I18N.t("settings.previewSample")));
    const track = el("div", "live-gold-track");
    const fill = el("span");
    fill.style.width = "60%";
    track.appendChild(fill);
    main.append(nameRow, track);
    head.appendChild(main);
    host.append(
      head,
      el("p", "settings-hint ov-prev-note", `★ ${I18N.t("settings.previewSample")} · ${alpha}%`)
    );
    host.style.backgroundColor = LolData.overlayBgColor(alpha);
    return;
  }
  host.hidden = false;
  const item = LolData.items[target];
  const netCost = Math.max(0, LolData.netCost(target, ownedIds, activeMatchContext || buildsDataContext()));
  const progress = netCost > 0 ? Math.min(100, Math.max(0, (lastGold / netCost) * 100)) : 100;
  const head = el("div", "live-buy-target");
  const iconUrl = LolData.iconUrl(target) || LolData.itemIconUrl(target);
  if (iconUrl) head.appendChild(imgEl(iconUrl, "live-buy-icon", item.name));
  const main = el("div", "live-buy-main");
  const nameRow = el("div", "live-buy-name-row");
  nameRow.append(
    el("span", "ov-prev-name", item.name),
    el("span", "ov-prev-total", (Number(item.gold) || netCost).toLocaleString(I18N.getLang()) + " g")
  );
  const track = el("div", "live-gold-track");
  const fill = el("span");
  fill.style.width = progress + "%";
  track.appendChild(fill);
  main.append(nameRow, track);
  head.appendChild(main);
  host.appendChild(head);
  const comps = el("div", "live-component-row");
  for (const r of LolData.componentGoldRows(target, ownedIds, lastGold, activeMatchContext || buildsDataContext())) {
    comps.appendChild(componentGoldRow(r));
  }
  if (comps.childElementCount) host.appendChild(comps);
  const fav = LolData.getFavoriteBuild(recChampId);
  let holdKey = "Tab";
  try {
    const hold = readOverlayHold();
    if (hold && typeof hold.key === "string" && hold.key) holdKey = hold.key;
  } catch { /* Default Tab */ }
  host.appendChild(el("p", "settings-hint ov-prev-note", `★ ${fav?.build?.name || item.name} · ${alpha}% · hold ${holdKey}`));
  host.style.backgroundColor = LolData.overlayBgColor(alpha);
}

// Settings-Diagramm bleibt eine reine Vorschau: Es ändert weder das Live-Ziel
// noch die Build-Persistenz und wird vom nächsten echten Live-Render ersetzt.
function cycleSettingsPreview(direction) {
  const host = $("overlay-inline-preview");
  const status = $("build-hotkeys-status");
  const champName = LolData.getCurrentChamp?.()?.name || lastRecChampObj?.name || null;
  const build = LolData.items ? LolData.getBuild(champName, activeMatchContext || buildsDataContext()) : [];
  const storedTarget = Number(host?.dataset.previewTarget);
  const current = Number.isFinite(storedTarget) && LolData.items?.[storedTarget]
    ? storedTarget
    : LolData.items ? LolData.resolveTarget(build, ownedIds, activeMatchContext || buildsDataContext()) : null;
  const next = LolData.items
    ? LolData.cycleBuildTarget(build, ownedIds, current, direction, activeMatchContext || buildsDataContext())
    : null;
  if (next == null) {
    for (const button of [$("hk-cycle-prev"), $("hk-cycle-next")]) {
      if (button) button.disabled = true;
    }
    if (status) {
      status.dataset.i18n = "settings.hotkeys.noTarget";
      status.textContent = I18N.t("settings.hotkeys.noTarget");
    }
    return;
  }

  if (host) host.dataset.previewTarget = String(next);
  const missing = Math.max(0, LolData.netCost(next, ownedIds, activeMatchContext || buildsDataContext()) - lastGold);
  updateOverlayDiagram(next, missing, build);
  renderOverlayInlinePreview(next);
}

// ---- Live-Events -------------------------------------------------------

let wasInGame = false;
listen("live", (e) => {
  const p = e.payload;
  lastLive = p;
  // Gleiches Muster wie renderLiveMayhem unten: kein Render-Aufwand, wenn
  // weder Fenster noch Live-Tab sichtbar sind; switchTab() holt nach.
  if (liveTabVisible()) renderLiveMatchups();
  window.LoLPet?.setMatchActive(Boolean(p.inGame) || ["GameStart", "InProgress", "Reconnect"].includes(lastPhase));
  refreshBannerChampion();
  $("badge-live").classList.toggle("on", p.inGame);
  setDashboardCardRuntimeVisible("live-card", p.inGame);
  // "Keine Partie"-Hinweis nur, wenn weder Spiel läuft noch eine Empfehlung steht
  $("live-empty").hidden = p.inGame || !$("live-rec").hidden;
  // Draft-Board verschwindet mit Spielstart (und verdrängt den Hinweis im Draft).
  syncDraftBoardVisibility();
  // Mayhem-/Käufe-Karten sind Teil des Live-Tabs: kein Render-Aufwand, wenn
  // weder Fenster noch Live-Tab gerade sichtbar sind — das Backend tickt
  // trotzdem weiter. switchTab()/visibilitychange holen den Stand beim
  // Zurückkehren nach (siehe oben).
  if (liveTabVisible()) renderLiveMayhem(p);
  if (p.inGame) {
    if (!wasInGame) {
      lastAugmentPicks = null; lastObservedGameId = null;
      log("Spiel erkannt");
      // Skips, weggeklickte Augmente + Kauf-Tracker gelten pro Partie
      LolData.clearSkips();
      switchTab("live");
      // Vollbild-Hinweis der letzten Partie ausblenden — das Backend meldet
      // ihn für diese neue Runde ohnehin erneut, falls er wieder zutrifft.
      overlayHintShown = false;
      applyOverlayHintBadge();
    }
    wasInGame = true;
    // Laufendes ARAM/Arena-Spiel erkannt → automatisch Mode-Empfehlung laden
    // (statt Lane). Läuft genau einmal, sobald recPos noch nicht passt.
    updateMatchContext(p);
    if (Number(p.gameId) > 0) lastObservedGameId = Number(p.gameId);
    if (activeMatchContext.championId) LolData.setCurrentChamp({ id: activeMatchContext.championId, name: p.champion });
    $("live-champ").textContent = p.champion;
    $("live-time").textContent = fmtTime(p.gameTime);
    $("live-gold").textContent = `${Math.floor(p.gold)} G`;
    const prevOwned = ownedIds.join(",");
    ownedIds = p.items || [];
    if (prevOwned !== ownedIds.join(",")) renderBuild();
    // Manuelles Ziel gekauft? Dann zurück zur Build-Reihenfolge
    if (LolData.getTargetMode() === "manual") {
      const ft = LolData.getFlexTarget();
      if (ft != null && LolData.items) {
        const counts = LolData.ownedCounts(ownedIds);
        for (const id of ownedIds) LolData.creditTree(id, counts);
        if (counts[ft] > 0) {
          LolData.setFlexTarget(null);
          LolData.setTargetMode("build");
          hotkeyTargetActive = false;
          syncModeRadios();
          log(
            `${LolData.items[ft]?.name} gekauft — zurück zur Build-Reihenfolge.`
          );
          renderBuild();
        }
      }
    }
    updateGoldTarget(p.gold);
  } else if (wasInGame) {
    wasInGame = false;
    activeMatchContext = null; liveRecKey = ""; liveRecSeq++;
    clearLiveRecommendations();
    liveAugmentSeq++;
    if (hotkeyTargetActive) {
      LolData.setFlexTarget(null);
      LolData.setTargetMode("build");
      hotkeyTargetActive = false;
      syncModeRadios();
      renderBuild();
    }
    log("Spiel beendet");
  }
});

// Globale Tastenflanken werden vom Backend ausschließlich gelesen. Ein Build-
// Hotkey ändert nur das Companion-Ziel und wird außerhalb einer Partie ignoriert.
listen("global-key", (e) => {
  const { key, down } = e.payload || {};
  if (!down || !key || !wasInGame || !LolData.items) return;
  const hotkeys = LolData.getBuildHotkeys();
  const direction = key === hotkeys.previous ? -1 : key === hotkeys.next ? 1 : 0;
  if (!direction) return;

  const liveName = $("live-champ").textContent;
  const build = LolData.getBuild(liveName, activeMatchContext || buildsDataContext());
  const current = LolData.getTargetMode() === "manual"
    ? LolData.getFlexTarget()
    : LolData.resolveTarget(build, ownedIds, activeMatchContext || buildsDataContext());
  const target = LolData.cycleBuildTarget(build, ownedIds, current, direction, activeMatchContext || buildsDataContext());
  if (target == null) {
    log(I18N.t("settings.hotkeys.noTarget"));
    return;
  }
  setManualTarget(target, "hotkey");
});

// ---- Overlay-Position --------------------------------------------------

let previewOn = false;
let moveOn = false;

// Drag-Modus: Overlay greifbar machen und frei ziehen; das Backend
// speichert die Fensterposition beim Beenden des Modus
$("ov-move").addEventListener("click", async () => {
  moveOn = !moveOn;
  await invoke("set_overlay_move_mode", { enable: moveOn });
  $("ov-move").textContent = moveOn ? "Position speichern" : "Overlay verschieben";
  log(moveOn ? 'Overlay ziehen, dann "Position speichern" klicken.' : "Overlay-Position gespeichert.");
});

$("next-skip").addEventListener("click", () => {
  const liveName = wasInGame ? $("live-champ").textContent : null;
  if (!LolData.items) return;
  if (LolData.getTargetMode() === "manual") {
    const manual = LolData.getFlexTarget();
    if (manual == null) return;
    LolData.setFlexTarget(null);
    LolData.setTargetMode("build");
    log("Ziel erledigt: " + LolData.items[manual]?.name);
  } else {
    const build = LolData.getBuild(liveName, activeMatchContext || buildsDataContext());
    const target = LolData.resolveTarget(build, ownedIds, activeMatchContext || buildsDataContext());
    if (target == null) return;
    // Angezeigt wird das naechste ganze Item. Alle offenen Kauf-Schritte bis
    // einschliesslich dieses Items ueberspringen, damit "Have it" sichtbar
    // zum naechsten Target fortschaltet statt nur eine unsichtbare Komponente.
    for (const id of build) {
      LolData.addSkip(id);
      if (id === target) break;
    }
    log("Ziel erledigt: " + LolData.items[target]?.name);
  }
  renderBuild();
  updateGoldTarget(lastGold);
});

// Overlay-Deckkraft: SQLite-State wird mit dem Overlay-Fenster geteilt,
// das AppStorage-Event aktualisiert es live
{
  const slider = $("ov-alpha");
  slider.value = AppStorage.getItem("overlayOpacity_v1") || "55";
  $("ov-alpha-val").textContent = slider.value;
  slider.addEventListener("input", () => {
    $("ov-alpha-val").textContent = slider.value;
    AppStorage.setItem("overlayOpacity_v1", slider.value);
    renderOverlayInlinePreview();
  });
}

// Ladebildschirm-Overlay an/aus (persistiert im Backend)
{
  const cb = $("ls-toggle");
  invoke("get_loadscreen_enabled")
    .then((on) => (cb.checked = on))
    .catch(() => (cb.checked = true));
  cb.addEventListener("change", async () => {
    const desired = cb.checked;
    cb.disabled = true;
    try {
      await invoke("set_loadscreen_enabled", { enable: desired });
      log(
        desired
          ? "Ladebildschirm-Stats aktiviert."
          : "Ladebildschirm-Stats deaktiviert."
      );
    } catch (error) {
      cb.checked = !desired;
      cb.title = "Einstellung konnte nicht gespeichert werden.";
      log(`Ladebildschirm-Einstellung konnte nicht gespeichert werden: ${error}`);
    } finally {
      cb.disabled = false;
    }
  });
}

// Beide Live-Schalter bilden eine Transaktion: solange gespeichert wird,
// keine konkurrierende Änderung zulassen; bei Fehler beide Ansichten erhalten.
{
  const live = $("ls-live-toggle"), only = $("ls-live-only-toggle");
  let enabled = false, exclusive = false, busy = true;
  const paint = () => {
    live.checked = enabled; live.disabled = busy;
    only.checked = enabled && exclusive; only.disabled = busy || !enabled;
  };
  paint();
  Promise.all([invoke("get_loadscreen_live_enabled"), invoke("get_loadscreen_live_only_enabled")])
    .then(([on, justLive]) => { enabled = !!on; exclusive = enabled && !!justLive; })
    .catch((error) => log(`Ladebildschirm-Einstellungen: ${error}`))
    .finally(() => { busy = false; paint(); });
  const change = async (parent) => {
    if (busy) { paint(); return; }
    const desired = parent ? live.checked : only.checked;
    busy = true; paint();
    try {
      await invoke(parent ? "set_loadscreen_live_enabled" : "set_loadscreen_live_only_enabled", { enable: desired });
      if (parent) { enabled = desired; if (!enabled) exclusive = false; }
      else exclusive = desired;
      live.removeAttribute("title"); only.removeAttribute("title");
      if (parent) window.dispatchEvent(new CustomEvent("loading-view:enabled-changed", { detail: { enabled } }));
    } catch (error) {
      (parent ? live : only).title = I18N.t("settings.backup.failed");
      log(`Ladebildschirm-Einstellung konnte nicht gespeichert werden: ${error}`);
    } finally { busy = false; paint(); }
  };
  live.addEventListener("change", () => change(true));
  only.addEventListener("change", () => change(false));
}

// Loading-Screen Feld-Schalter (Rang/Champ-WR/Form/KDA/Rolle, Default an).
// Geteilt mit dem Loadscreen-Fenster via SQLite (AppStorage-Event).
document.querySelectorAll(".ls-field").forEach((cb) => {
  const key = `lsField_${cb.dataset.field}`;
  cb.checked = AppStorage.getItem(key) !== "0";
  cb.addEventListener("change", () => {
    AppStorage.setItem(key, cb.checked ? "1" : "0");
    log(`Ladebildschirm-Feld ${cb.dataset.field}: ${cb.checked ? "an" : "aus"}`);
  });
});

// Mayhem Tier Overlay: Schalter (Default aus) + Augment-Tiers vorladen.
// Schalter teilt sich SQLite-State mit dem Overlay (AppStorage-Event spiegelt).
{
  const cb = $("mayhem-toggle");
  cb.checked = LolData.getMayhemEnabled();
  // Der Schalter gibt auch die Kartenbeobachtung frei: ohne ihn nimmt das
  // Backend in Arena/Mayhem nichts auf (augment_overlay.rs).
  const syncAugmentCapture = () =>
    invoke("set_augment_overlay_enabled", { enabled: LolData.getMayhemEnabled() })
      .catch((err) => log(`${I18N.t("mayhem.status.error")}: ${err}`));
  syncAugmentCapture();
  cb.addEventListener("change", () => {
    LolData.setMayhemEnabled(cb.checked);
    syncAugmentCapture();
    log(cb.checked ? "Mayhem Tier Overlay aktiviert." : "Mayhem Tier Overlay deaktiviert.");
    renderLiveMayhem(lastLive);
  });
  // Listener zuerst sicher registrieren, dann den Snapshot lesen. So kann das
  // schnelle Cache-Event beim Start nicht zwischen beiden Schritten verloren gehen.
  (async () => {
    try {
      await listen("mayhem-tiers", () => refreshMayhemData());
      await listen("augment-picks", (event) => {
        if (!lastObservedGameId || String(event.payload?.gameId) !== String(lastObservedGameId)) return;
        lastAugmentPicks = event.payload;
        renderLiveMayhem(lastLive);
      });
    } catch (err) {
      log(`${I18N.t("mayhem.status.error")}: ${err}`);
    }
    refreshMayhemData();
  })();
}

// Objektiv- & Death-Timer-Overlay an/aus (Default an)
{
  const cb = $("timers-toggle");
  cb.checked = LolData.getTimersEnabled();
  cb.addEventListener("change", () => {
    LolData.setTimersEnabled(cb.checked);
    log(cb.checked ? "Timer-Overlay an." : "Timer-Overlay aus.");
  });
}

// Skill-Order-Overlay an/aus (Default an)
{
  const cb = $("skills-toggle");
  cb.checked = LolData.getSkillsEnabled();
  cb.addEventListener("change", () => {
    LolData.setSkillsEnabled(cb.checked);
    log(cb.checked ? "Skill-Order-Overlay an." : "Skill-Order-Overlay aus.");
  });
}

// Item-Wert-Differenz-Overlay an/aus (Default an)
{
  const cb = $("itemdiff-toggle");
  cb.checked = LolData.getItemDiffEnabled();
  cb.addEventListener("change", () => {
    LolData.setItemDiffEnabled(cb.checked);
    log(cb.checked ? "Item-Differenz-Overlay an." : "Item-Differenz-Overlay aus.");
  });
}

// Item-Progress-Overlay an/aus (Default an) — früher hatte #panel keinen Schalter.
{
  const cb = $("item-progress-toggle");
  cb.checked = LolData.getItemProgressEnabled();
  cb.addEventListener("change", () => {
    LolData.setItemProgressEnabled(cb.checked);
    log(cb.checked ? "Item-Fortschritt-Overlay an." : "Item-Fortschritt-Overlay aus.");
  });
}

// Ein einziger read-only Poller versorgt Overlay-Hold und Itemziel-Hotkeys. Die
// UI meldet stets die Vereinigungsmenge, damit keine Einstellung die andere
// versehentlich aus dem Backend entfernt.
const NAMED_KEY_OPTIONS = [
  { value: "Tab", k: "key.tab" },
  { value: "Shift", k: "key.shift" },
  { value: "Ctrl", k: "key.ctrl" },
  { value: "Alt", k: "key.alt" },
  { value: "Space", k: "key.space" },
  { value: "CapsLock", k: "key.capslock" },
];
const BUILD_HOTKEY_OPTIONS = [
  { value: "", k: "settings.hotkeys.unassigned" },
  ...NAMED_KEY_OPTIONS,
  ...Array.from({ length: 12 }, (_, i) => ({ value: `F${i + 1}` })),
  ...Array.from({ length: 26 }, (_, i) => ({ value: String.fromCharCode(65 + i) })),
];
const readOverlayHold = () => LolData.readJSON("overlayHold_v1", {});
const overlayPanelIds = LolData.OVERLAY_PANELS.map((p) => p.id);
function pushMonitoredKeys() {
  const keys = LolData.distinctMonitoredKeys(
    readOverlayHold(),
    overlayPanelIds,
    LolData.getBuildHotkeys()
  );
  return invoke("set_monitored_keys", { keys }).catch(() => {});
}
function appendKeyOptions(select, options) {
  for (const opt of options) {
    const o = document.createElement("option");
    o.value = opt.value;
    if (opt.k) {
      o.dataset.i18n = opt.k;
      o.textContent = I18N.t(opt.k);
    } else {
      o.textContent = opt.value;
    }
    select.appendChild(o);
  }
}

// Hold-to-Show pro Overlay-Panel: Modus (immer / nur bei gedrückter Taste)
// + Taste. Persistiert in overlayHold_v1 und meldet danach die gemeinsame
// Tastenliste ans Backend. Default je Panel: Tab-gated.
{
  // value = Kontrakt-Taste (Backend/Overlay), k = i18n-Label; Buchstaben ohne k.
  const HOLD_KEYS = [
    ...NAMED_KEY_OPTIONS,
    { value: "X" }, { value: "C" }, { value: "V" }, { value: "Y" },
  ];
  const wrap = $("overlay-hold-rows");

  for (const p of LolData.OVERLAY_PANELS) {
    const cfg = LolData.holdConfigFor(readOverlayHold(), p.id);
    const row = document.createElement("div");
    row.className = "hold-row";

    const name = document.createElement("span");
    name.className = "hold-name";
    name.dataset.i18n = p.nameKey; // I18N.apply() übersetzt bei Sprachwechsel neu
    name.textContent = I18N.t(p.nameKey);

    const modeSel = document.createElement("select");
    modeSel.className = "hold-mode";
    for (const [val, key] of [["always", "overlay.hold.always"], ["hold", "overlay.hold.hold"]]) {
      const o = document.createElement("option");
      o.value = val;
      o.dataset.i18n = key;
      o.textContent = I18N.t(key);
      modeSel.appendChild(o);
    }
    modeSel.value = cfg.mode;

    const keySel = document.createElement("select");
    keySel.className = "hold-key";
    name.id = `hold-label-${p.id}`;
    modeSel.setAttribute("aria-labelledby", name.id);
    keySel.setAttribute("aria-labelledby", name.id);
    appendKeyOptions(keySel, HOLD_KEYS);
    keySel.value = cfg.key;
    keySel.disabled = cfg.mode !== "hold"; // Taste nur im Hold-Modus relevant

    const save = () => {
      const all = readOverlayHold();
      all[p.id] = { mode: modeSel.value, key: keySel.value };
      AppStorage.setItem("overlayHold_v1", JSON.stringify(all));
      keySel.disabled = modeSel.value !== "hold";
      pushMonitoredKeys();
      log(
        modeSel.value === "hold"
          ? `${I18N.t(p.nameKey)}: nur bei „${keySel.value}".`
          : `${I18N.t(p.nameKey)}: immer sichtbar.`
      );
    };
    modeSel.addEventListener("change", save);
    keySel.addEventListener("change", save);

    row.append(name, modeSel, keySel);
    wrap.appendChild(row);
  }

}

// Konfigurierbare Vor/Zurück-Tasten für das aktuelle Companion-Itemziel.
// Beide Richtungen müssen verschieden sein; Standard ist bewusst unbelegt.
{
  const previous = $("build-hotkey-previous");
  const next = $("build-hotkey-next");
  const status = $("build-hotkeys-status");
  appendKeyOptions(previous, BUILD_HOTKEY_OPTIONS);
  appendKeyOptions(next, BUILD_HOTKEY_OPTIONS);

  const supported = new Set(BUILD_HOTKEY_OPTIONS.map((o) => o.value));
  const stored = LolData.getBuildHotkeys();
  previous.value = supported.has(stored.previous) ? stored.previous : "";
  next.value = supported.has(stored.next) ? stored.next : "";

  const setStatus = (key) => {
    status.dataset.i18n = key;
    status.textContent = I18N.t(key);
  };
  const save = (changed) => {
    let conflict = false;
    if (previous.value && previous.value === next.value) {
      conflict = true;
      if (changed === previous) next.value = "";
      else previous.value = "";
    }
    LolData.setBuildHotkeys({ previous: previous.value, next: next.value });
    pushMonitoredKeys();
    setStatus(conflict ? "settings.hotkeys.conflict" : "settings.hotkeys.saved");
  };
  previous.addEventListener("change", () => save(previous));
  next.addEventListener("change", () => save(next));
  $("hk-cycle-prev").addEventListener("click", () => cycleSettingsPreview(-1));
  $("hk-cycle-next").addEventListener("click", () => cycleSettingsPreview(1));

  // Beim Start Hold- und Hotkey-Konfiguration gemeinsam anmelden.
  pushMonitoredKeys();
  renderOverlayInlinePreview();
}

// Overlay-Item-Anzeige: Name oder nur Bild. Schreibt SQLite-State; das
// AppStorage-Event aktualisiert das Overlay-Fenster live.
{
  const mode = LolData.getOverlayItemMode();
  document
    .querySelectorAll('input[name="ovitem"]')
    .forEach((r) => (r.checked = r.value === mode));
  document.querySelectorAll('input[name="ovitem"]').forEach((r) =>
    r.addEventListener("change", () => {
      LolData.setOverlayItemMode(r.value);
      log(r.value === "icon" ? "Overlay zeigt nur Item-Bilder." : "Overlay zeigt Item-Namen.");
    })
  );
}

$("ov-preview").addEventListener("click", async () => {
  // Im Spiel steuert der Watcher die Sichtbarkeit, Vorschau dann unnötig
  if (wasInGame) {
    log("Spiel läuft — Overlay ist bereits sichtbar.");
    return;
  }
  previewOn = !previewOn;
  await invoke("preview_overlay", { show: previewOn });
  // i18n statt hartkodiertem Deutsch; data-i18n mitführen, damit ein
  // Sprachwechsel den Zustand nicht auf „Show preview" zurücksetzt.
  const key = previewOn ? "settings.previewHide" : "settings.preview";
  $("ov-preview").setAttribute("data-i18n", key);
  $("ov-preview").textContent = I18N.t(key);
});

syncModeRadios();

// ── Overlay-Preflight (UX-Audit P2, abgespeckt): EIN Statusblock beantwortet
// „wird mein Overlay im Spiel sichtbar sein?" aus vorhandenen Signalen —
// aktive Module, Hold-to-Show-Konfiguration, zuletzt erkanntes exklusives
// Vollbild. Primäraktion bleibt der bestehende Vorschau-Knopf (#ov-preview).
// Zusätzlich speist derselbe Zustand die kleine Status-Pill im Live-Tab.
function overlayModulesEnabledCount() {
  return [
    LolData.getItemProgressEnabled(),
    LolData.getSkillsEnabled(),
    LolData.getItemDiffEnabled(),
    LolData.getTimersEnabled(),
    LolData.getMayhemEnabled(),
  ].filter(Boolean).length;
}

function preflightRow(kind, text, action = null) {
  const row = el("div", "preflight-row");
  row.appendChild(el("span", `state-chip state-chip--${kind}`, I18N.t(kind === "warn" ? "settings.preflight.check" : "settings.preflight.ok")));
  row.appendChild(el("span", "preflight-text", text));
  // Handoff §8 (Audit 47b): Warnzeilen tragen eine direkte Change-Aktion.
  if (action) {
    const btn = el("button", "mini preflight-action", I18N.t(action.labelKey));
    btn.type = "button";
    btn.addEventListener("click", action.onClick);
    row.appendChild(btn);
  }
  return row;
}

let ovBtnRowNode = null; // Preflight adoptiert den Button-Block (Listener bleiben)
function renderOverlayPreflight() {
  const host = $("overlay-preflight");
  const modules = overlayModulesEnabledCount();
  const hold = readOverlayHold();
  const holdCount = overlayPanelIds.filter(
    (id) => LolData.holdConfigFor(hold, id).mode === "hold"
  ).length;
  if (host) {
    host.textContent = "";
    host.appendChild(preflightRow(
      modules > 0 ? "ok" : "warn",
      replaceTokens(I18N.t(modules > 0 ? "settings.preflight.modules" : "settings.preflight.modulesOff"), { n: modules })
    ));
    // Handoff §8 (Audit 47b): Hold-Zeile spiegelt den ECHTEN Zustand (warn,
    // wenn Panels erst bei gehaltener Taste erscheinen) und bietet Change an.
    host.appendChild(preflightRow(
      holdCount > 0 ? "warn" : "ok",
      holdCount > 0
        ? replaceTokens(I18N.t("settings.preflight.hold"), { n: holdCount })
        : I18N.t("settings.preflight.holdAlways"),
      holdCount > 0
        ? {
            labelKey: "settings.preflight.change",
            onClick: () => {
              const rows = $("overlay-hold-rows");
              if (!rows) return;
              rows.closest(".card")?.scrollIntoView({ behavior: "smooth", block: "start" });
              rows.querySelector("select, input, button")?.focus({ preventScroll: true });
            },
          }
        : null
    ));
    host.appendChild(preflightRow(
      overlayHintShown ? "warn" : "ok",
      I18N.t(overlayHintShown ? "settings.preflight.fullscreenWarn" : "settings.preflight.fullscreenOk")
    ));
    // Handoff §8 (Audit 47c): Statuszeile „WILL SHOW IN GAME" in --ok.
    const willShow = modules > 0 && !overlayHintShown;
    host.appendChild(el(
      "div",
      "preflight-status" + (willShow ? "" : " off"),
      I18N.t(willShow ? "settings.preflight.willShow" : "settings.preflight.willNot")
    ));
    // Handoff §8 (Audit 47d): Hide preview + Move overlay gehören in die
    // Preflight-Box — denselben (einmal verdrahteten) Button-Block adoptieren.
    if (!ovBtnRowNode) ovBtnRowNode = $("ov-btn-row");
    if (ovBtnRowNode) host.appendChild(ovBtnRowNode);
    renderOverlayInlinePreview();
  }
}

// Ein Delegations-Listener statt fünf Einzel-Hooks: jede Änderung an den
// Modul-Schaltern bzw. Hold-Zeilen frischt Checkliste + Pill auf.
$("overlay-module-toggles")?.addEventListener("change", () => renderOverlayPreflight());
$("overlay-hold-rows")?.addEventListener("change", () => renderOverlayPreflight());
renderOverlayPreflight();

// Champs-Customize: Knopf schaltet den Edit-Modus (per-Element-Hide-Buttons
// auf den Sektionen + Restore-Raster). Gleiche recElem_*_v1-Keys wie vorher
// in Settings; Schalter und ✕-Buttons synchronisieren beidseitig.
{
  const btn = $("champs-customize-btn");
  const grid = $("rec-toggles");
  const EDIT_CLASS = "champs-edit-mode";
  const syncSwitches = () => {
    document.querySelectorAll("#rec-toggles input[data-elem]").forEach((cb) => {
      cb.checked = recElementOn(cb.dataset.elem);
    });
  };
  const syncBtn = () => {
    const editing = document.body.classList.contains(EDIT_CLASS);
    btn.setAttribute("aria-pressed", editing ? "true" : "false");
    btn.setAttribute("aria-expanded", editing ? "true" : "false");
    btn.dataset.i18n = editing ? "customize.done" : "champions.customize";
    btn.textContent = I18N.t(btn.dataset.i18n);
    grid.hidden = !editing;
  };
  if (btn && grid) {
    btn.addEventListener("click", () => {
      document.body.classList.toggle(EDIT_CLASS);
      syncSwitches();
      syncBtn();
    });
    syncBtn();
  }
  document.querySelectorAll("#rec-toggles input[data-elem]").forEach((cb) => {
    cb.checked = recElementOn(cb.dataset.elem);
    cb.addEventListener("change", () => {
      AppStorage.setItem(`recElem_${cb.dataset.elem}_v1`, cb.checked ? "1" : "0");
      applyElementVisibility();
      log(`Anzeige ${cb.dataset.elem}: ${cb.checked ? "an" : "aus"}`);
    });
  });

  // Per-Element-Hide im Edit-Modus: ✕ auf jeder Sektion (CSS zeigt die
  // Buttons nur unter body.champs-edit-mode). Restore über die Schalter im
  // Raster; einmal erzeugte Buttons statt Re-DOM pro Umschaltung.
  document.querySelectorAll("#rec-content [data-elem]").forEach((sec) => {
    const rm = el("button", "card-hide-btn", "✕");
    rm.type = "button";
    rm.title = I18N.t("customize.hideWidget");
    rm.dataset.i18nTitle = "customize.hideWidget";
    rm.setAttribute("aria-label", I18N.t("customize.hideWidget"));
    rm.dataset.i18nAria = "customize.hideWidget";
    rm.onclick = () => {
      if (!document.body.classList.contains(EDIT_CLASS)) return;
      AppStorage.setItem(`recElem_${sec.dataset.elem}_v1`, "0");
      syncSwitches();
      applyElementVisibility();
      log(`Anzeige ${sec.dataset.elem}: aus`);
    };
    sec.insertBefore(rm, sec.firstChild);
  });
}

// Zuletzt gewählten Champion wiederherstellen und Empfehlungen automatisch
// laden — so sehen Bestandsnutzer beim Start nie den leeren Zustand. lastChamp
// bevorzugt; Fallback currentChamp deckt Nutzer ab, die noch kein lastChamp
// gespeichert haben (früherer Pick aus dem Champ Select).
{
  const cur = getLastChamp() || LolData.getCurrentChamp();
  if (cur && cur.id) {
    // view:null — der Start-Restore erzwingt keinen Subtab-Wechsel (D1).
    selectChampion(cur.id, cur.name, { persist: false, view: null });
  }
}

renderManager();
preloadChampMeta();
attachChampAutocomplete($("build-champ"), $("build-champ-ac"), (c) => {
  // Builds-Tab: Auswahl spiegelt den Champion-Scope (wie der change-Handler).
  uiScope = { type: "champ", id: c.id, name: c.name };
  renderManager();
  updateGoldTarget(lastGold);
}, 6);
refreshProfileForQuickPick(); // Profil best-effort für die Schnellauswahl laden

// Sprachsystem: Auswahl füllen + UI in der gespeicherten Sprache anzeigen.
// onI18nApply läuft nach jeder Übersetzung (auch bei Sprachwechsel) und
// frischt dynamisch gesetzte Texte auf, die nicht über data-i18n laufen.
function onI18nApply() {
  // #champ ist dynamisch (Pick-Name) — bei Sprachwechsel korrekt wiederherstellen
  const cur = LolData.getCurrentChamp && LolData.getCurrentChamp();
  $("champ").textContent = cur ? cur.name : I18N.t("banner.noPick");
  // #rec-empty trägt kein data-i18n (dynamisch) — passenden Key neu übersetzen,
  // außer es steht ein dynamischer Fehlertext drin (recEmptyKey === null).
  // Der Erstnutzer-Leerzustand (rec.empty) wird als Hero neu aufgebaut.
  if (recEmptyKey && $("rec-content").hidden) {
    if (recEmptyKey === "rec.empty") renderRecEmpty();
    else $("rec-empty").textContent = I18N.t(recEmptyKey);
  }
  // Schnellauswahl-Beschriftungen (Stern-Titel, Aufklapp-Label) mitübersetzen
  refreshQuickPick();
  // Rang-Dropdown: Button-Titel + „All ranks"-Label neu übersetzen
  tierDD.refresh();
  // Meta-Zeile der Aktionsleiste (Patch · Lane) neu aufbauen
  if (lastRec) updateRecActionMeta(lastRec);
  applyElementVisibility();
  if (typeof renderLiveComp === "function") renderLiveComp();
  // Draft-Board: Lane-/Gegner-Leiste (Rollen-Label, „Spiele"), Trinket-Texte
  // und Level-Plan-Titel sind dynamisch → aus dem gecachten Zustand neu bauen.
  renderDraftMatchups();
  if (lastDraftIntel) {
    renderTrinketWards(lastDraftPosition, lastDraftIntel.enemy);
    maybeRenderLevelPlan(liveRecSeq);
  }
  if (lastRec && typeof renderLiveBuildVariants === "function") renderLiveBuildVariants(lastRec);

  // Update-Badge trägt kein data-i18n (dynamische Version) — neu übersetzen
  applyUpdateBadge();
  // Vollbild-Hinweis-Badge ebenso (kein data-i18n) — bei Sprachwechsel auffrischen
  applyOverlayHintBadge();
  // Dynamische Views besitzen keine statischen data-i18n-Knoten und werden
  // deshalb aus ihren gecachten Daten neu aufgebaut — ohne Netzwerkzugriff.
  // Die Icon-Rows aktualisieren ihre Labels in-place (kein Rebuild, kein
  // Fokusverlust), deshalb muss die Queue-Row hier mit angestoßen werden.
  tierQueueRowApi?.refresh();
  syncTierRoleControl();
  if (tierListData || tierListError) renderTierList();
  updateMayhemStatus();
  renderMayhemHubTab();
  // Offener Augment-Drawer: übersetzte Labels/Hinweis sind dynamisch →
  // Inhalt mit denselben Daten neu zeichnen (Fokus bleibt im Drawer).
  if (deepDiveIsOpen() && deepDiveEntry) {
    const diveContent = $("deep-dive-content");
    if (diveContent) renderAugmentDeepDiveContent(diveContent, deepDiveEntry);
  }
  // Build-Chips (FAVORIT/Custom/Stale-Labels) neu übersetzen
  renderManager();
  renderLiveMayhem(lastLive);
  // Matchup-Karte ebenfalls: Rollen-/„Spiele"-Labels sind dynamisch; das
  // Signatur-Gate enthält die Sprache, daher baut dieser Lauf neu.
  if (liveTabVisible()) renderLiveMatchups();
  if (lastSyn) renderSynergies(lastSyn);
  if (displayedProfileData && (profileView === "own" || profileView === "foreign")) {
    renderProfile(displayedProfileData, displayedProfileForeign);
  }
  // Banner-Matchup + Patch-Pill nutzen dynamische i18n-Werte → Sprachwechsel
  // auffrischen (wie das Profil oben).
  refreshBannerMatchup();
  refreshBannerChampion();
  // Lade-Tab-Ansicht: dynamische i18n-Texte (Team-Labels, Hints) neu bauen.
  // Vor LoadingView.init() ist der Aufruf ein sicherer No-op.
  window.LoadingView?.sync();
  window.LoLPet?.refresh();
}
I18N.initSelector();
I18N.apply();
  setupDashboard(); // Dashboard Layout Initialisierung

// Animationen-Schalter (Design-Settings)
{
  const cb = $("anim-toggle");
  cb.checked = Theme.animOn();
  cb.addEventListener("change", () => {
    Theme.setAnim(cb.checked);
    log(cb.checked ? "Animationen an." : "Animationen aus.");
  });
}
// Design-Handoff WP2: Fensterskalierung (Default an, Persistenz in theme.js
// uiAutoscale_v1). Terminal ist fix — Tight/Skalierungs-Palette entfallen.
{
  const scale = $("autoscale-toggle");
  scale.checked = Theme.autoscaleOn();
  scale.addEventListener("change", () => Theme.setAutoscale(scale.checked));
}
// Layout zurücksetzen
$("layout-reset").addEventListener("click", resetLayout);

// ---- Settings-Suche: Karten im aktiven Subtab filtern (Refined-Parität) ----
// Sucht über den sichtbaren Kartentext; Subtab-Wechsel hebt versteckte
// Karten zurück und wendet den Filter auf das neue Panel erneut an. Der
// Wechsel selbst läuft über hidden/active — die MutationObserver-Watch hier
// ist reine UI-Synchronisation, keine Persistenz.
{
  const tab = $("tab-settings");
  const input = $("settings-search");
  const clearBtn = $("settings-search-clear");
  const status = $("settings-search-status");
  if (tab && input && clearBtn && status) {
    const activeCards = () => {
      const panel = tab.querySelector(".subtab-panel:not([hidden])");
      if (panel) return [...panel.querySelectorAll("section.card")];
      return [...tab.querySelectorAll(".settings-col > section.card, .settings-wide-card")];
    };
    const applyFilter = () => {
      // Vorherige Filter zurücksetzen — Cards behalten ihre other-hidden-Zustände.
      tab.querySelectorAll("[data-search-hidden]").forEach((card) => {
        card.hidden = false;
        delete card.dataset.searchHidden;
      });
      const q = (input.value || "").trim().toLowerCase();
      clearBtn.hidden = !q;
      if (!q) {
        status.textContent = "";
        return;
      }
      const cards = activeCards();
      let visible = 0;
      for (const card of cards) {
        const match = (card.textContent || "").toLowerCase().includes(q);
        if (match) visible++;
        else {
          card.dataset.searchHidden = "1";
          card.hidden = true;
        }
      }
      status.textContent = visible
        ? replaceTokens(I18N.t("settings.search.matchCount"), { n: visible, total: cards.length })
        : I18N.t("settings.search.none");
    };
    input.addEventListener("input", applyFilter);
    clearBtn.addEventListener("click", () => {
      input.value = "";
      applyFilter();
      input.focus();
    });
    // Subtab-Wechsel: Filter auf das neue Panel erneut anwenden.
    // Nur Tab-Panels beobachten: der Filter setzt selbst hidden auf Cards
    // und Clear-Button. Ein Subtree-Observer würde sich endlos selbst wecken.
    const observer = new MutationObserver(applyFilter);
    tab.querySelectorAll(".subtab-panel").forEach((panel) => observer.observe(panel, {
      attributes: true,
      attributeFilter: ["hidden"],
    }));
  }
}

// ---- Einstellungen: Sub-Tabs -------------------------------------------
// Design und allgemeines Companion-Verhalten haben eigene Reiter. Eigene
// .subtab*-Logik, getrennt von switchTab. Roving tabindex + Pfeiltasten (APG),
// zuletzt gewählter Reiter wird gemerkt (Default „Overlay").
{
  const nav = $("settings-subtabs");
  const btns = Array.from(nav.querySelectorAll(".subtab"));
  const KEY = "settingsSubtab_v3";

  function selectSubtab(name, focus) {
    btns.forEach((b) => {
      const on = b.dataset.subtab === name;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", on ? "true" : "false");
      b.tabIndex = on ? 0 : -1; // roving tabindex: nur der aktive Reiter ist fokussierbar
      if (on && focus) b.focus();
    });
    document.querySelectorAll(".subtab-panel").forEach((p) => {
      const on = p.id === `subtab-${name}`;
      p.classList.toggle("active", on);
      p.hidden = !on; // hidden hält versteckte Panels aus dem A11y-Baum
    });
    try { AppStorage.setItem(KEY, name); } catch (e) {}
  }

  nav.addEventListener("click", (ev) => {
    const btn = ev.target.closest(".subtab");
    if (btn) selectSubtab(btn.dataset.subtab, false);
  });

  // Pfeiltasten wechseln den Reiter (Home/End springen an den Rand). House-Style:
  // Auto-Repeat ignorieren, damit Halten nicht durchrattert.
  nav.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    const idx = btns.indexOf(document.activeElement);
    if (idx < 0) return;
    let next = -1;
    if (ev.key === "ArrowLeft") next = (idx - 1 + btns.length) % btns.length;
    else if (ev.key === "ArrowRight") next = (idx + 1) % btns.length;
    else if (ev.key === "Home") next = 0;
    else if (ev.key === "End") next = btns.length - 1;
    if (next < 0) return;
    ev.preventDefault();
    selectSubtab(btns[next].dataset.subtab, true);
  });

  const saved = (() => {
    try {
      const current = AppStorage.getItem(KEY);
      if (current) return current;
      // v2 trennte nur Design/General. Die vierteilige IA migriert Design
      // nach Appearance und alles Allgemeine sicher zum Overlay-Startreiter.
      const legacyV2 = AppStorage.getItem("settingsSubtab_v2");
      if (legacyV2 === "design") return "appear";
      if (legacyV2 === "general") return "overlay";
      const legacyV1 = AppStorage.getItem("settingsSubtab_v1");
      if (legacyV1 === "general") return "appear";
      if (legacyV1 === "champions" || legacyV1 === "overlay") return "overlay";
      return null;
    } catch (e) {
      return null;
    }
  })();
  selectSubtab(btns.some((b) => b.dataset.subtab === saved) ? saved : "overlay", false);
}

LolData.load(
  (ver, count) => {
    log(`Item-DB geladen (Patch ${ver}, ${count} Items)`);
    renderManager();
    refreshPatchPill();
  },
  (err) => log(`Item-DB fehlgeschlagen: ${err}. Erneuter Versuch nach der begrenzten Rückwartezeit.`)
);
// Icons im statischen Markup (Tier Lists, Quick Compare, Dashboard) füllen,
// sobald die Champion-Meta da ist.
hydrateChampIcons();

log("UI bereit, warte auf Backend-Events.");

// SQLite kann den restlichen Skript-Boot deutlich verzögern. Währenddessen
// bereits eingetroffene one-shot LCU-Ereignisse nach Registrierung aller
// Listener geordnet erneut anfordern. LoadingView.init() registriert seinen
// Listener und stößt das Replay selbst an (auch im Preview über den Mock);
// dieser Fallback greift nur, wenn loading-view.js nicht geladen wurde.
window.LoadingView?.init();
if (!window.LoadingView) {
  invoke("replay_runtime_snapshot").catch((error) => {
    log(`Runtime-Startzustand konnte nicht geladen werden: ${error}`);
  });
}

// Einmaliger, dezenter Update-Check gegen GitHub Releases (best-effort).
checkForUpdate();

// --- Deep Dive Drawer Logic ---
// Der Drawer ist nicht-modal: der Close-Knopf, Escape (tab-router) und das
// erneute Anklicken desselben Augments schließen ihn. Die Kopfzeile bleibt
// statisch „Augment details" — der Augment-Name gehört in den Hero. Der
// Drawer darf die eigene Kopfzeile nicht hinter der Titelleiste verlieren:
// CSS (.side-drawer) startet deshalb unterhalb der 44-px-Titelbar, deren
// z-index 400 die Klicks sonst frisst (Nutzerbefund 2026-09-25).
let deepDiveKey = null;
let deepDiveTrigger = null;
let deepDiveEntry = null;
let deepDiveHideTimer = 0;

function deepDiveIsOpen() {
  const drawer = document.getElementById("deep-dive-drawer");
  return !!drawer && !drawer.hidden && drawer.classList.contains("open");
}

/// Öffnet den Drawer für einen neuen Schlüssel; derselbe Schlüssel togglet
/// zu. `build(content)` zeichnet den Inhalt, `trigger` ist die Karte für
/// Fokus-Rückgabe und aria-expanded.
function openDeepDive(key, trigger, build) {
  const drawer = document.getElementById("deep-dive-drawer");
  const content = document.getElementById("deep-dive-content");
  if (!drawer || !content) return;
  if (deepDiveIsOpen() && key === deepDiveKey) {
    closeDeepDive();
    return;
  }
  clearTimeout(deepDiveHideTimer);
  deepDiveKey = key;
  if (trigger !== deepDiveTrigger) {
    deepDiveTrigger?.removeAttribute("aria-expanded");
    if (trigger) trigger.setAttribute("aria-expanded", "true");
    deepDiveTrigger = trigger || null;
  }
  content.innerHTML = "";
  build(content);
  drawer.hidden = false;
  void drawer.offsetWidth; // Trigger reflow
  drawer.classList.add("open");
  // Fokus in den Drawer (Close-Knopf) — Escape/tab-router schließt ihn wieder.
  $("close-deep-dive")?.focus();
}

function closeDeepDive() {
  const drawer = document.getElementById("deep-dive-drawer");
  if (!drawer || drawer.hidden) return;
  drawer.classList.remove("open");
  clearTimeout(deepDiveHideTimer);
  // hidden erst nach der sichtbaren Transition (--dur-trans 350ms) — ein
  // schneller Re-Open bricht den Timer ab, statt in den leeren Drawer zu
  // rendern.
  deepDiveHideTimer = setTimeout(() => {
    drawer.hidden = true;
    deepDiveKey = null;
    deepDiveEntry = null;
  }, 360);
  if (deepDiveTrigger?.isConnected) {
    deepDiveTrigger.removeAttribute("aria-expanded");
    deepDiveTrigger.focus?.();
  } else if (deepDiveKey) {
    // Das Grid kann zwischen Öffnen und Schließen neu gerendert haben
    // (Suche/Sprachwechsel/Datenrefresh) — die Karte über ihren Key
    // wiederfinden statt den Fokus auf body fallen zu lassen.
    document.querySelector(`[data-deep-dive-key="${CSS.escape(deepDiveKey)}"]`)?.focus?.();
  }
  deepDiveTrigger = null;
}

$("close-deep-dive")?.addEventListener("click", closeDeepDive);

/// Detailansicht eines Augments: Klartext-Beschreibung und die vom Provider
/// veröffentlichten Top-Champions kommen aus derselben Blitz-Karte wie Name/
/// Tier (keine zweite Quelle, keine erfundenen Raten — D-56/D-57).
function openAugmentDeepDive(entry, trigger) {
  const scope = mayhemChampSel ? "champ" : "mode";
  const key = `${scope}:${entry.id ?? entry.name}:${entry.tier ?? ""}`;
  // Entry merken: onI18nApply baut den offenen Drawer mit denselben Daten
  // neu auf (Labels/Hinweis sind übersetzt, Name/Beschreibung bleiben Daten).
  deepDiveEntry = entry;
  openDeepDive(key, trigger, (content) => renderAugmentDeepDiveContent(content, entry));
}

function renderAugmentDeepDiveContent(content, entry) {
  // Der Renderer ist die einzige Quelle des Drawer-Inhalts und leert selbst —
  // sonst verdoppelt der i18n-Rebuild den Inhalt statt ihn zu ersetzen.
  content.replaceChildren();
  const name = entry.name || I18N.t("mayhem.augment");
  const hero = el("div", "deep-dive-hero");
  const iconBox = el("div", "deep-dive-iconbox");
  if (typeof entry.icon === "string" && entry.icon.startsWith("https://")) {
    iconBox.appendChild(imgEl(entry.icon, "deep-dive-icon", name));
  } else {
    iconBox.appendChild(el("span", "deep-dive-symbol", "✦"));
  }
  const labels = el("div", "deep-dive-labels");
  labels.append(
    el("div", "deep-dive-name", name),
    el("div", "deep-dive-type", `${I18N.t("mayhem.augment")} · ${replaceTokens(I18N.t("mayhem.tier"), { tier: entry.tier || "–" })}`)
  );
  hero.append(iconBox, labels);
  content.appendChild(hero);

  if (entry.description) {
    const section = el("div", "deep-dive-section");
    section.append(
      el("span", "deep-dive-stat-label", I18N.t("mayhem.description")),
      el("p", "deep-dive-description", entry.description)
    );
    content.appendChild(section);
  }

  const topChampions = Array.isArray(entry.topChampions) ? entry.topChampions : [];
  if (topChampions.length) {
    const section = el("div", "deep-dive-section");
    section.appendChild(el("span", "deep-dive-stat-label", I18N.t("mayhem.topChampions")));
    const chips = el("div", "deep-dive-top-champions");
    for (const champion of topChampions) chips.appendChild(el("span", "deep-dive-chip", champion));
    section.appendChild(chips);
    content.appendChild(section);
  }

  // Riot untersagt Augment-Winrates auf allen Oberflächen; der Provider
  // liefert hier weder WR noch PR. Der ehrliche Hinweis bleibt, solange
  // beide Metriken fehlen — die Beschreibung ersetzt keine Statistik.
  const pickRate = Number(entry.pickRate);
  const wr = "–";
  const pr = Number.isFinite(pickRate) && pickRate > 0 ? pct(pickRate) : "–";
  if (wr !== "–" || pr !== "–") {
    const stats = el("div", "deep-dive-stats");
    const addStat = (label, value, className = "") => {
      if (value === "–") return;
      const box = el("div", `deep-dive-stat ${className}`);
      box.append(el("span", "deep-dive-stat-label", label), el("strong", "deep-dive-stat-value", value));
      stats.appendChild(box);
    };
    addStat(I18N.t("stat.winrate"), wr, "winrate");
    addStat(I18N.t("stat.pickrate"), pr);
    content.appendChild(stats);
  } else {
    content.appendChild(el("p", "deep-dive-note", I18N.t("mayhem.detailsNoStats")));
  }
}

// ---- Overlay Settings Handlers ----
const checkGameConfigBtn = $("check-game-config");
const applyBorderlessBtn = $("apply-borderless");
const restoreConfigBtn = $("restore-config");
const configStatus = $("config-status");

// ---- Settings-Export/Import (Phase 5) ----
// app_state IST der Backing-Store jedes AppStorage-Keys — der Export deckt
// damit alle Einstellungen ab (Themes, Builds, Overlay-Layout, Keys). Der
// Import schreibt nach SQLite, ohne laufende Fenster neu zu laden. Die
// importierten Werte werden beim nächsten App-Start übernommen.
const settingsExportBtn = $("settings-export");
const settingsImportBtn = $("settings-import");
const settingsImportFile = $("settings-import-file");
const settingsBackupStatus = $("settings-backup-status");

function setBackupStatus(text, tone = "muted") {
  if (!settingsBackupStatus) return;
  settingsBackupStatus.textContent = text;
  settingsBackupStatus.style.color = `var(--${tone})`;
}

if (settingsExportBtn) {
  settingsExportBtn.addEventListener("click", async () => {
    try {
      const json = await invoke("export_settings");
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `lolcompanion-settings-${new Date().toISOString().slice(0, 10)}.json`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      setBackupStatus(I18N.t("settings.backup.exported"), "ok");
    } catch (error) {
      setBackupStatus(`${I18N.t("settings.backup.failed")}: ${error}`, "danger");
    }
  });
}

if (settingsImportBtn && settingsImportFile) {
  settingsImportBtn.addEventListener("click", () => settingsImportFile.click());
  settingsImportFile.addEventListener("change", async () => {
    const file = settingsImportFile.files?.[0];
    settingsImportFile.value = ""; // gleiche Datei erneut wählbar lassen
    if (!file) return;
    // Merge ist der sichere Default: nur die Keys aus der Datei werden
    // überschrieben, lokale Extras bleiben. Replace nur nach Rückfrage.
    const replace = confirm(I18N.t("settings.backup.replacePrompt"));
    try {
      const text = await file.text();
      const res = await invoke("import_settings", {
        jsonStr: text,
        mode: replace ? "replace" : "merge",
      });
      setBackupStatus(
        I18N.t("settings.backup.imported").replace("{n}", res?.imported ?? 0),
      );
    } catch (error) {
      setBackupStatus(`${I18N.t("settings.backup.failed")}: ${error}`, "danger");
    }
  });
}
// ---- Overlay Settings: game config ----
if (checkGameConfigBtn && configStatus) {
  checkGameConfigBtn.addEventListener("click", async () => {
    try {
      const canFind = await invoke("check_game_config");
      if (canFind) {
        const mode = await invoke("get_game_window_mode");
        const modeText = mode === 0 ? "Windowed" : mode === 1 ? "Borderless" : "Fullscreen";
        configStatus.textContent = `✓ Config found. Current mode: ${modeText}`;
        configStatus.style.color = "var(--success)";
      } else {
        configStatus.textContent = "✗ LoL config not found";
        configStatus.style.color = "var(--danger)";
      }
    } catch (error) {
      configStatus.textContent = `Error: ${error}`;
      configStatus.style.color = "var(--danger)";
    }
  });
}

if (applyBorderlessBtn) {
  applyBorderlessBtn.addEventListener("click", async () => {
    try {
      const changed = await invoke("set_borderless_windowed");
      if (changed) {
        alert("✓ League converted to borderless windowed mode. Restart League for changes to take effect.");
      } else {
        alert("League is already in borderless windowed mode.");
      }
    } catch (error) {
      alert(`Failed to apply borderless mode: ${error}`);
    }
  });
}

if (restoreConfigBtn) {
  restoreConfigBtn.addEventListener("click", async () => {
    if (!confirm("Restore original League settings from backup?")) return;
    
    try {
      await invoke("restore_game_config");
      alert("✓ Original settings restored. Restart League for changes to take effect.");
    } catch (error) {
      alert(`Failed to restore config: ${error}`);
    }
  });
}

// ---- Accessibility: Keyboard shortcuts help (press ? to show) ----
document.addEventListener("keydown", (ev) => {
  if (ev.target.matches('input, textarea, select')) return;
  
  if (ev.key === "?" || (ev.shiftKey && ev.key === "/")) {
    ev.preventDefault();
    showKeyboardHelp();
  }
});

function showKeyboardHelp() {
  // Check if help modal already exists
  let modal = document.getElementById("keyboard-help-modal");
  
  if (!modal) {
    // Create help modal
    modal = document.createElement("div");
    modal.id = "keyboard-help-modal";
    modal.className = "modal-backdrop";
    modal.setAttribute("role", "dialog");
    modal.setAttribute("aria-modal", "true");
    modal.setAttribute("aria-labelledby", "keyboard-help-title");
    
    modal.innerHTML = `
      <div class="modal-content">
        <div class="modal-header">
          <h3 id="keyboard-help-title">Keyboard Shortcuts</h3>
        </div>
        <div class="modal-body">
          <div style="display: grid; grid-template-columns: auto 1fr; gap: 12px 24px; align-items: baseline;">
            <strong>1-5</strong><span>Switch to tabs 1-5 (Live, Champions, Builds, Profile, Settings)</span>
            <strong>←/→</strong><span>Navigate between tabs</span>
            <strong>Home/End</strong><span>Jump to first/last tab</span>
            <strong>Tab</strong><span>Navigate through interactive elements</span>
            <strong>Shift+Tab</strong><span>Navigate backwards</span>
            <strong>Esc</strong><span>Close modals and drawers</span>
            <strong>?</strong><span>Show this help</span>
          </div>
        </div>
        <div class="modal-footer">
          <button id="close-keyboard-help" class="btn primary">Close</button>
        </div>
      </div>
    `;
    
    document.body.appendChild(modal);
    
    const closeBtn = modal.querySelector("#close-keyboard-help");
    const lastFocus = document.activeElement;
    
    const closeModal = () => {
      modal.remove();
      if (lastFocus && lastFocus !== document.body) {
        lastFocus.focus();
      }
    };
    
    closeBtn.addEventListener("click", closeModal);
    
    modal.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        closeModal();
      }
    });
    
    modal.addEventListener("click", (ev) => {
      if (ev.target === modal) {
        closeModal();
      }
    });
    
    closeBtn.focus();
  }
}

window.onAppModeChange = (mode) => {
  const next = typeof normalizeMode === "function" ? normalizeMode(mode) : mode;
  // Handoff §2: Der Mode-Chip treibt den Empfehlungs-Scope IMMER — auch ohne
  // geladenen Champion (Scope wird gesetzt, Reload folgt beim Laden) und auch
  // auf dem Rückweg zu Rift (vorher blieb recPos auf ARAM/ARENA hängen und
  // Runen/Spells kamen nie zurück — Audit A1).
  lastNoRunes = modeHidesRunes();
  // Guards von Build 201 entfernt: applyElementVisibility/Banner/Overview
  // liefen bei geladenem Champion nie — Tier-Liste blieb auf SR stehen.
  let reloadStarted = false;
  if (next === "arena") {
    if (recPos !== "ARENA") { setRecPos("ARENA", true); reloadStarted = Boolean(recChampId); }
  } else if (next === "aram") {
    if (recPos !== "ARAM") { setRecPos("ARAM", true); reloadStarted = Boolean(recChampId); }
  } else if (next === "mayhem") {
    if (recPos !== "MAYHEM") { setRecPos("MAYHEM", true); reloadStarted = Boolean(recChampId); }
  } else if (recPos === "ARAM" || recPos === "ARENA" || recPos === "MAYHEM") {
    setRecPos("AUTO", true);
    reloadStarted = Boolean(recChampId);
  }
  applyElementVisibility();
  renderBuild(); renderSearch(); loadBuildsProbuilds(buildsScopeChampId());
  refreshBannerChampion();
  // D1: sichtbares Champions-Overview folgt dem Modus (Tier-Liste ↔ Hub).
  window.ChampionTrends?.refreshOverview?.();
  // Läuft ein frischer Reload, den alten lastRec nicht erneut malen —
  // loadRecommendations rendert selbst (recSeq-Guard). Ohne Reload (z. B.
  // aram→mayhem, recPos bleibt ARAM) beide Oberflächen neu malen, damit
  // Champs-Runen (#rec-runes) dem Modus folgen — nicht nur das Live-Panel.
  if (recChampId && !reloadStarted) loadRecommendations(recChampId);
};
if (typeof currentMode === "function" && currentMode() !== "rift") {
  window.onAppModeChange(currentMode());
}

