// Main window: listens for backend events, build import and gold display.
// Item and gold logic lives in shared.js (LolData) and is shared with the overlay.

/**
 * @typedef {import('./tauri-types').invoke} TauriInvoke
 * @typedef {import('./tauri-types').listen} TauriListen
 */

/** @type {import('@tauri-apps/api/event').listen} */
const { listen } = window.__TAURI__.event;
/** @type {import('@tauri-apps/api/core').invoke} */
const { invoke } = window.__TAURI__.core;

// Helpers such as $, el and fmtTime come from dom.js.
// Null on pages without a log element.
const logEl = $("log");

// Small header badge that appears when the backend (check_update) reports a newer GitHub release. Clicking opens the release page in the default browser.
let updateInfo = null; // { current, latest, url } when an update is available.

function applyUpdateBadge() {
  const b = $("update-badge");
  if (!updateInfo) {
    b.hidden = true;
    return;
  }
  b.textContent = I18N.t("update.available").replace("{v}", "v" + updateInfo.latest);
  // The tooltip mentions a ready Windows installer (assetUrl from the release API). The click still opens the release page. An in-app updater (signatures, latest.json) is out of scope; see README (Distribution).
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

// The backend detects exclusive fullscreen heuristically (FSO off): the overlay stays behind the game window despite reassertion. The hint badge is shown once per match; clicking hides it.
let overlayHintShown = false; // True while the fullscreen hint badge is visible.
let fullscreenModalShown = false; // Show the modal only once per session.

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
    window.OverlayCards.refresh(); // Refresh the fullscreen row of the preflight checklist.
    log(I18N.t("overlay.hintTooltip"));
    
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
  window.OverlayCards.refresh();
  
  // Clicking the badge reopens the modal.
  const modal = $("fullscreen-warning-modal");
  if (modal) {
    modal.hidden = false;
  }
});

const closeFullscreenModalBtn = $("close-fullscreen-warning");
if (closeFullscreenModalBtn) {
  closeFullscreenModalBtn.addEventListener("click", () => {
    $("fullscreen-warning-modal").hidden = true;
  });
}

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
    .catch(() => {}); // Best effort: offline or rate limited means no hint.
}

// The champion banner shows the detected champion, role or phase, and the live matchup. The second line shows only a valid role or a localized phase, never the raw state "None".
let bannerChamp = null; // { id, name }, set from champ select.
let lastPhase = ""; // Raw gameflow phase string, used for the second banner line.

// Valid Summoner's Rift roles, in the server format used by lastLive.position.
const SR_ROLES = new Set(["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"]);

// Phase whitelist: only these phases appear, localized, in the second banner line. Anything else (lobby, None, ...) stays hidden instead of showing raw text.
const BANNER_PHASE_KEYS = { ChampSelect: "banner.phase.ChampSelect", InProgress: "banner.phase.InProgress", GameComplete: "banner.phase.GameComplete" };

// Champion id for the banner icon, using the same lookup as the live matchup logic (LolData.champId on the live name).
function liveChampId() {
  if (!lastLive?.inGame || !lastLive?.champion) return null;
  return LolData.champId(lastLive.champion);
}

// The role takes precedence over the phase. An unknown or empty role hides the line instead of showing "None".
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
    // Outside a match, role and phase, the line shows the map label of the selected mode.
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

// Resolve the banner champion through the fallback chain: live game, champ select, last picked, last played (own profile).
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

// Refresh the whole banner: champion name, role or phase, icon and matchup block.
function refreshBannerChampion() {
  const c = resolveBannerChampion();
  $("champ").textContent = c?.name || I18N.t("banner.noPick");
  applyBannerSecondLine(c?.id ?? null);
  refreshBannerMatchup();
}

// Compact live matchup in the banner ("own pick [+ partner] VS opponent"). Without opponents the block is hidden instead of left empty.
function refreshBannerMatchup() {
  const host = $("banner-matchup");
  if (!host) return;
  let spec = null;
  if (lastLive?.inGame && Array.isArray(lastLive.players)) {
    spec = LiveMatchup.resolve(lastLive, (n) => LolData.champId(n));
  } else if (lastEnemies.length) {
    const ownId = resolveBannerChampion()?.id;
    if (ownId != null) {
      // Champ select provides assignedPosition separately. Only a unique lane opponent may replace the compact "Mid vs Zed" line. Bot duos and unclear modes keep the full VS chips.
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
  // With exactly one lane opponent, show "· Mid vs Zed" as muted text beside the name instead of the VS chips. Multi-opponent cases (ARAM, missing lane info) keep the chips.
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

// Champ select reported a pick: update bannerChamp and refresh the banner.
function updateBanner(championId, name) {
  if (championId) bannerChamp = { id: championId, name };
  refreshBannerChampion();
}
// The header shows the patch actually loaded, not the newest manifest version. Data Dragon keeps the three-part asset version internally.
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

// Fill champion icons in static markup.
// Concept views write data-champ-icon="<championId>" instead of a fixed URL.
// Data Dragon is the only image host the CSP allows, and its URL needs the champion slug from the loaded meta. Without meta the img keeps no src, so it stays empty instead of showing a broken icon.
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
    // Connection and identity are independent: local profiles survive logout.
    profileClientConnected = connected;
    if (!connected) {
      resetProfileTab();
      // When the client disconnects, the profile-based quick pick falls back to favorites and the last pick.
      profileForQuickPick = null;
      refreshQuickPick();
    }
  }
  log(`${source}: ${state}`);
});

// Game language from the backend (LCU region locale). Reload the item DB if needed.
listen("locale", (e) => {
  lastMatchupSig = null; // A language change forces the labels to re-render.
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
  // The draft board only shows during champ select.
  if (lastPhase !== "ChampSelect") clearDraftBoard();
  if (!["ChampSelect", "GameStart", "InProgress", "Reconnect"].includes(lastPhase)) {
    activeMatchContext = null; liveRecSeq++; liveRecKey = "";
    clearLiveRecommendations();
    liveAugmentSeq++;
  }
  syncDraftBoardVisibility();
});

// Map an LCU assignedPosition ("top", "utility", ...) to a canonical lane.
function mapAssignedPos(p) {
  const role = LolData.normalizeRole(p);
  return ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"].includes(role) ? role : null;
}

listen("champ-select", (e) => {
  const p = e.payload;
  // Every LCU snapshot (pick, hover, ban, timer) is applied in order. An older snapshot must never overwrite a newer one.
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
  // Expensive analyses (recommendation, intel, scout, advisor) run only when their inputs change, not on every timer tick or foreign hover.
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
    switchTab("live"); // The live tab is the main in-game view.
  }
  lastEnemies = (p.enemies || []).filter((x) => x.championId);
  if (lastEnemies.length) log(`Gegner: ${lastEnemies.map((x) => x.name).join(", ")}`);
  // Enemy lanes come from theirTeam.assignedPosition, so the enemy bot duo is known before the game starts.
  lastEnemyPositions = p.enemyPositions || [];
  lastDraftPosition = String(p.position || "");
  const csEnemyDuo = LolData.deriveBotDuo(lastEnemyPositions);
  if (csEnemyDuo) {
    log(`Gegner-Botlane: ${csEnemyDuo.carry.name} + ${csEnemyDuo.support.name}`);
  }
  // Refresh the banner matchup with the new enemies. It hides itself when no enemies are known.
  if (p.championId) refreshBannerChampion(); else refreshBannerMatchup();
  // Refresh the draft board's lane matchup and enemy strip. lastSyn was just cleared in loadRecommendations, so the previous champion's win rates cannot leak in here.
  renderDraftMatchups();
  // Draft intel loads only for our own pick, once recSeq and lastEnemies are current. A missing allies field in older payloads becomes [].
  if (p.championId) {
    const allyIds = (p.allies || []).map((x) => Number(x.championId)).filter(Boolean);
    const enemyIds = lastEnemies.map((x) => Number(x.championId)).filter(Boolean);
    loadDraftIntel(p.championId, allyIds, enemyIds, p.position);
    loadLobbyScout(p.allies || []);
  } else {
    // Pick withdrawn or still open: drop any analysis of an earlier pick.
    clearDraftIntel();
    clearLobbyScout();
  }
  // Pick advisor: only before our own pick and with known enemies. Once the pick is set, the normal recommendation takes over.
  if (!p.championId && lastEnemies.length) {
    loadPickSuggestions(p.position);
  } else {
    hidePickAdvisor();
  }
  syncDraftBoardVisibility();
});

// The draft board is the only champ-select surface in the live tab (#live-draft). It shows only during ChampSelect, and the live board replaces it in game. Blocks without data hide themselves. Never show empty placeholders or invented values.
const DRAFT_BLOCK_IDS = [
  "draft-waiting", "draft-pick-card", "draft-their-team", "draft-my-team", "draft-bans", "draft-spells",
  "sec-pick-advisor", "draft-lane", "draft-enemies-wrap", "draft-comp",
  "draft-trinket", "draft-level-plan", "sec-lobby-scout",
];
let lastDraftPosition = ""; // assignedPosition from the champ-select event (LCU spelling).

// Reads only the LCU snapshot (myTeam, theirTeam, actions, bans, timer) and renders it synchronously. Each pick, hover and ban appears with the next event. Unknown slots stay unknown. The clock runs locally so it does not freeze between snapshots.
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

// locked = pick confirmed, locking = own pick action running, hovering = intent.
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
  // Background tabs do not tick: the deadline stays absolute (Date.now() comparison), and returning to the live tab catches up.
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

// Dominant pick card: our own pick, locked or intended. A different intent is dimmed beside it. The win rate against the lane opponent appears once our champion's matchup data is loaded.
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
  // The right analysis column shows only when trinket or level plan has content. Otherwise the team comp block takes the full width (CSS :has).
  const laneCol = $("draft-lane-plan-col");
  if (laneCol) laneCol.hidden = !(shown("draft-trinket") || shown("draft-level-plan"));
  const hasContent = DRAFT_BLOCK_IDS.some(shown);
  board.hidden = !(draftPhaseActive() && hasContent);
  // The "no game" hint yields to the draft board.
  const empty = $("live-empty");
  if (empty && !board.hidden) empty.hidden = true;
}

// Board tag: data context of the op.gg win rates ("Mid · Emerald+"), like the matchup card tag. Without a lane (ARAM, Arena, AUTO) only the rank.
function draftBoardTag() {
  const roleKey = {
    TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid", ADC: "pos.adc", SUPPORT: "pos.sup",
  }[activeMatchContext?.mode === "RIFT" ? activeMatchContext.role || lastLiveRec?.position : null];
  const tier = lastLiveSyn?.context?.tier || activeMatchContext?.tier || recTier();
  const rankOption = RANK_OPTIONS.find((option) => option.value === tier);
  return [roleKey ? I18N.t(roleKey) : "", rankOption ? rankOption.label() : tier]
    .filter(Boolean).join(" · ");
}

// Win-rate cell for an opponent: op.gg WR and games. No entry shows "–", never an invented value. Same good/bad semantics as the matchup card.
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

// Heuristic verdict (draft_intel) for an opponent: a chip and early/late arrows, only on a real signal (±1). No intel gives an empty cell, and the caller omits it.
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

// Render the lane matchup and enemy strip from current state. It is idempotent and reads only committed data (lastEnemies and lastEnemyPositions from the champ-select event, lastSyn and lastDraftIntel after the recSeq guard), so it needs no seq guard of its own.
function renderDraftMatchups() {
  const lane = $("draft-lane");
  const enemiesWrap = $("draft-enemies-wrap");
  const strip = $("draft-enemies");
  if (!lane || !enemiesWrap || !strip) return;
  const tag = $("draft-board-tag");
  if (tag) tag.textContent = draftBoardTag();

  // Champion meta (Data Dragon) is usually loaded by champ select. If not, the event name fills the row and the icon stays empty.
  const ownId = activeMatchContext?.championId;
  const me = ownId ? (LolData.champById(ownId) || { name: bannerChamp?.name || `#${ownId}` }) : null;
  const activeRole = activeMatchContext?.mode === "RIFT" ? activeMatchContext.role || lastLiveRec?.position : null;
  const wr = me ? LolData.matchupWinRates(lastLiveSyn, activeRole) : {};
  const intelById = {};
  for (const m of lastDraftIntel?.matchups || []) intelById[Number(m.championId)] = m;

  // Lane row: our pick against the lane opponent (solo) or the bot duo.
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

  // Enemy strip: all known picks, win rate only when we have a pick and data. If every known enemy already appears in the lane row, the strip would only repeat it, so it stays hidden.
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
  // The pick card win rate depends on the same matchup data.
  if (lastDraftSnapshot) renderDraftPickCard(lastDraftSnapshot.myTeam.find((x) => x.isLocal) || null, lastDraftSnapshot.actions || []);
  syncDraftBoardVisibility();
}

// Pick advisor: "Who should I pick?" before our own pick. It combines our pool (SQLite win rate), the heuristic (draft_intel) and op.gg matchup consensus in the backend (pick_advisor.rs). Clicking a row loads that champion into the recommendation.
let pickSeq = 0;
function hidePickAdvisor() {
  const sec = $("sec-pick-advisor");
  if (sec) sec.hidden = true;
  pickSeq++; // Invalidate pending responses.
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
    // Without history or account, the section disappears quietly. The advisor is a bonus and must never break champ select.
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
    // Score bar, relative to the best suggestion.
    const bar = el("span", "pick-advisor-bar");
    const fill = el("span", "pick-advisor-fill");
    fill.style.width = `${Math.round(((Number(s.score) || 0) / max) * 100)}%`;
    bar.appendChild(fill);
    row.appendChild(bar);
    // Metrics: own WR (with games), meta WR, heuristic chip.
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

// The skill panel in the match detail (profile-view.js, appendSkillPanel) reads the timeline through one cached fetch per game.

// Cache the match timeline per game: one fetch for all participants. The promise is stored, so concurrent clicks do not fetch twice.
const timelineCache = new Map(); // Maps gameId to Promise<timeline|null>.
function loadTimeline(gameId) {
  if (timelineCache.has(gameId)) return timelineCache.get(gameId);
  // Cap the cache at 50 entries and evict the oldest.
  if (timelineCache.size >= 50 && !timelineCache.has(gameId)) {
    const oldest = timelineCache.keys().next().value;
    if (oldest !== undefined) timelineCache.delete(oldest);
  }
  const promise = invoke("get_match_timeline", { gameId });
  // A failed fetch drops the cache entry, so a later click can retry.
  promise.catch(() => timelineCache.delete(gameId));
  timelineCache.set(gameId, promise);
  return promise;
}

// V5 timeline (Riot web API). Same promise-cache rules as loadTimeline: one fetch per game for all gold curves and kill events. It returns null without a key or cache, so the UI omits the panel instead of showing a fake.
const timelineV5Cache = new Map(); // Maps gameId to Promise<v5timeline|null>.
function loadTimelineV5(gameId) {
  if (timelineV5Cache.has(gameId)) return timelineV5Cache.get(gameId);
  // Same cap as loadTimeline. Null results stay cached.
  if (timelineV5Cache.size >= 50 && !timelineV5Cache.has(gameId)) {
    const oldest = timelineV5Cache.keys().next().value;
    if (oldest !== undefined) timelineV5Cache.delete(oldest);
  }
  const promise = invoke("get_match_v5_timeline", { gameId })
    .catch(() => null);
  timelineV5Cache.set(gameId, promise);
  return promise;
}

// Compact summary of the loaded matches: record, win rate, average KDA over all matches, and the top three most played champions.
function profileRecap(matches) {
  const sec = profileSection(I18N.t("profile.recap").replace("{n}", matches.length));
  const box = el("div", "profile-recap");

  let wins = 0, results = 0, kdaGames = 0, k = 0, d = 0, a = 0;
  // Each stat uses only complete, matching observations.
  let cs = 0, durSec = 0;
  const byChamp = new Map(); // championId -> { games, wins }.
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

  // Record: large win rate, with the W/L line below (colors as in the rank card).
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

  // Average KDA over all matches.
  const kdaCol = el("div", "recap-kda");
  kdaCol.appendChild(el("div", "recap-kda-ratio", ratio));
  kdaCol.appendChild(el("div", "recap-kda-label", I18N.t("profile.avgKda")));
  kdaCol.appendChild(el("div", "profile-side-meta", replaceTokens(I18N.t("profile.stats.sample"), { n: kdaGames, total: matches.length })));
  box.appendChild(kdaCol);

  // Average CS/min only when at least one game has a duration. Otherwise it would divide by zero or show a made-up 0.0.
  if (durSec > 0) {
    const csCol = el("div", "recap-cs");
    csCol.appendChild(el("div", "recap-cs-value", (cs / (durSec / 60)).toFixed(1)));
    csCol.appendChild(el("div", "recap-cs-label", I18N.t("profile.avgCsMin")));
    box.appendChild(csCol);
  }

  // Top 3 most played champions in these matches: icon, games, win rate.
  const top = [...byChamp.entries()].sort((x, y) => y[1].games - x[1].games).slice(0, 3);
  const champs = el("div", "recap-champs");
  for (const [champId, c] of top) {
    const champ = LolData.champs?.[champId];
    // Clickable tile: opens the champion and the Trends tab. It gives the profile a visible way into Trends.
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

  // Plain-text summary: one line puts the numbers in context. It shows only observed values and makes no trend claims about the window direction.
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

// isForeign = true: a foreign profile from the summoner search. No search trigger on the name, but a back row to our own cached profile. isCached = true: a locally stored snapshot. Never record it as a fresh rank point, because its timestamp describes the cache, not the current client state.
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

  // Foreign profile: back row to our own profile at the top.
  if (isForeign) body.appendChild(profileBackRow());

  // Header: large icon, name #TAG and level, inside a hero that shows the summoner's chosen splash with a dark gradient. Without a background, a neutral fallback is used.
  const bgUrl = profileBackgroundUrl(d);
  const hero = el("div", "profile-hero" + (bgUrl ? "" : " plain"));
  hero.setAttribute("role", "presentation");
  if (bgUrl) {
    const bg = imgEl(bgUrl, "profile-hero-bg", "");
    bg.addEventListener("load", () => hero.classList.add("has-bg"), { once: true });
    bg.addEventListener("error", () => hero.classList.remove("has-bg"), { once: true });
    hero.appendChild(bg); // Opacity stays 0 until .has-bg is set.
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

  // Keep search reachable while browsing between foreign profiles.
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
    heroContent.appendChild(searchRow);
  }

  hero.appendChild(heroContent);
  body.appendChild(hero);
  const seasonContent = el("div", "profile-season-content");
  heroContent.appendChild(seasonContent);
  // All season results (LCU current and previous year, local history, archive).
  // Cached results show immediately. A response replaces them only when it has real season rows.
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

  // Foreign profile (summoner search): one column with rank, mastery and the LCU live match list.
  // Sidebar aggregates are left out on purpose: the local SQLite only holds our own history.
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

  // Own profile: a Blitz-style layout with subtabs (overview, champion pool, LP history).
  // Sidebar aggregates come from the local SQLite (get_profile_stats) and rank snapshots (get_rank_history), both fetched in parallel.
  // profileSession drops late responses (sequence guard).
  const session = profileSession;
  let activeSubtab = "overview";
  let statsData = null;
  let rankHistoryData = null;
  let statsLoaded = false;

  const subtabHost = el("div");
  const viewHost = el("div", "profile-subview");
  body.append(subtabHost, favorites, viewHost);

  // Overview v2: the left column has rank cards with LP history, most played and teammates. The right column has history (queue filter, performance, recap, match list). Below 900px the CSS grid stacks both columns.
  const renderOverview = () => {
    const layout = el("div", "profile-overview-grid profile-layout");
    const sidebar = el("div", "profile-sidebar");
    const main = el("div", "profile-main");

    // The client window and local history stay separate sources. Each label names its real population.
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
      // The collection tab loads its own data (LCU inventories, cache in profile-view). It has no statsLoaded gate, and collectionView owns its loading state.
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

  // Load aggregate data in the background. Only the newest profile session renders.
  (async () => {
    const puuid = validPuuid(d.puuid);
    try {
      // Up to 100 games. The card meta names the real population, not the requested window size.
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
      // Aggregates are a convenience. The profile stays fully usable without them.
      log(`Profil-Statistiken nicht verfügbar: ${err}`);
      statsData = null;
      rankHistoryData = seedRankHistoryFromRanked(null, d.ranked);
    }
    // Only the newest profile session with a connected view host may render the result. A stale response or a removed profile tab aborts quietly, on both the try and catch path.
    if (session !== profileSession || !viewHost.isConnected) return;
    statsLoaded = true;
    renderSubview();
  })();
}

// Recap line and match list for a finished match selection. Shared by local history and the live list of a foreign profile.
function matchesSection(matches) {
  const wrap = document.createDocumentFragment();
  
  // Performance graph v2: own SVG. KDA relative to the window average (±1.0 on the left), damage absolute (right), win/loss dots, last-five champion labels. It replaces the Chart.js canvas in the profile; chart.umd.js stays for the Trends view. Capped at the last 50 games; the list and recap below keep the full selection.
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
  // .match-list is the OpenDesign class name, next to the existing .profile-matches layer. Both target the same list.
  const list = el("div", "profile-matches match-list");
  list.tabIndex = 0;
  list.setAttribute("role", "region");
  list.setAttribute("aria-label", I18N.t("profile.matches"));
  for (const m of matches) list.appendChild(matchRow(m));
  sec.appendChild(list);
  wrap.appendChild(sec);
  return wrap;
}

// The profile tab reads history from state.sqlite3 first. It survives the LCU's sliding 20-game window and can filter by queue.
// If that store is empty (fresh install, DB unavailable, filter with no hits), the view falls back to the live list from get_profile. The view always shows what is actually there.

// Maximum number of matches to read. The backend also caps at 200. 100 is what the stats line can carry without the list growing endlessly.
const HISTORY_LIMIT = 100;

// queueId -> label key. null = all queues. Order = dropdown order; the IDs match QUEUE_KEYS.
const HISTORY_FILTERS = [
  { id: null, key: "history.all" },
  { id: 420, key: "queue.solo" },
  { id: 440, key: "queue.flex" },
  { id: 450, key: "queue.aram" },
  { id: 1700, key: "queue.arena" },
];

const historyState = { queueId: null, syncing: false };
// History load sequence: only the newest request may render, same convention as recSeq and profileSession. Fast queue changes must not overwrite each other.
let historySeq = 0;

// Build the history section (filter bar, recap, list) and fill it.
function renderHistory(host, liveMatches) {
  host.innerHTML = "";
  const body = el("div", "history-body");
  host.appendChild(historyBar(body, liveMatches));
  host.appendChild(body);
  fillHistory(body, liveMatches);
}

// Filter bar: queue choice, manual sync and status line.
function historyBar(body, liveMatches) {
  const bar = el("div", "history-bar");

  const label = el("label", "history-filter-label", I18N.t("history.filter"));
  label.htmlFor = "history-queue";
  const select = el("select", "history-queue");
  select.id = "history-queue";
  for (const f of HISTORY_FILTERS) {
    const opt = el("option", "", I18N.t(f.key));
    // The empty string is the sentinel for all queues. value cannot hold null, and "null" as text would be a valid but misleading number.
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

  // Riot backfill (phase 2): pull the full history through the Riot web API. Visible only with a key set. GLOBAL is not a Riot concept, so a region is required.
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
  // Screen readers announce changes to the sync result and counter.
  note.setAttribute("aria-live", "polite");
  bar.appendChild(note);
  return bar;
}

// Manual sync. The button stays disabled during a run, so a second click cannot pull the same pages in parallel.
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

// Riot V5 backfill (phase 2): takes longer than the LCU sync because of rate limits, so it has its own status text in history-note. On error the progress stays (upsert_game makes it idempotent).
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

// Fill the recap and list from the DB. An empty DB or an error falls back to the live list.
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
    // Not a hard error: the live list carries the view.
    log(`Match-Historie: ${err}`);
  }
  // A stale response must not overwrite a newer state (for example after a fast queue change), and a detached panel renders nothing.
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
    setHistoryNote(""); // Otherwise the source note of the previous selection would stay.
    return;
  }
  body.appendChild(matchesSection(matches));
  // The source of the numbers matters: "12 games, 41% win rate" reads differently when only the client's live window stands behind it.
  setHistoryNote(
    fromDb
      ? I18N.t("history.stored").replace("{n}", matches.length)
      : I18N.t("history.live")
  );
}


let recPos = "AUTO";
let recChampId = null;
let recSeq = 0; // Only the newest request may render.
// The level plan draws from two async sources for the same pick: the skill order (recommendation) and the early/late aggregate (draft intel).
// Both are cached with their seq tag. Whichever finishes last renders the plan.
// Only if both match the current recSeq.
let planSkillOrder = null, planSkillSeq = -1;
let planAdv = null, planAdvSeq = -1;
// Which i18n key sits in #rec-empty. It is re-translated on language change.
// null means a dynamic error text, which must not be overwritten.
let recEmptyKey = "rec.empty";
let lastEnemies = []; // Enemies from champ select, used for matchups.
let lastEnemyPositions = []; // Enemy positions from theirTeam.assignedPosition.
let lastRec = null; // Last loaded recommendation, used to re-render the live panel.
let lastRecChampObj = null; // Champion for that recommendation ({slug, name}).
// Browsing does not change the running match or its response generation.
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
  activeMatchContext = { ...context, gamePatch: payload.gamePatch ?? null, sessionKey: payload.sessionKey ?? null, gameId: payload.gameId ?? null, generation: payload.contextGeneration ?? null,
    region: recRegion(), tier: recTier(), assetVersion: LolData.itemVersion || LolData.version };
  if (previous && (previous.championId !== context.championId || previous.mode !== context.mode
    || previous.sessionKey !== activeMatchContext.sessionKey || previous.generation !== activeMatchContext.generation
    || previous.gameId !== activeMatchContext.gameId)) {
    lastAugmentPicks = null; lastObservedGameId = null; liveAugmentSeq++;
  }
  loadLiveRecommendations(activeMatchContext);
  refreshBannerChampion();
}
let lastSyn = null; // Last synergies and counters loaded, used for live matchups.
let liveSource = "fav"; // Live source: "rec" (recommendation) or "fav" (pro build).
let mayhemData = null; // Preloaded augment tiers (ARAM Mayhem / Arena).
let lastDraftIntel = null; // Last draft intel norm, used for live comp warnings.
let liveAugmentSeq = 0;


// Rank filter (Ranked Solo/Duo), default Emerald+.
function recTier() {
  return AppStorage.getItem("recTier_v1") || "emerald";
}

// Region filter for OP.GG data (default GLOBAL).
function recRegion() {
  return AppStorage.getItem("recRegion_v1") || "GLOBAL";
}

// AUTO only gets a provider lane after the recommendation response. A rank change may reuse that resolved lane, but never the lane of the previously chosen champion.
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

// Replaces the native <select> because each option shows an icon. Storage keys stay the same, so the backend and the loader (recTier()) see no difference.
// Pattern: APG select-only combobox. The button (role=combobox) keeps focus, aria-activedescendant marks the active option, and the popup is a role=listbox. DOM only through el()/imgEl()/svgEl(), never innerHTML with data.
// options: [{ value, label(), icon() }]. label() returns an i18n-capable string, icon() a fresh DOM node inserted into both the button and the list. labelKey is the i18n key for the button's title and aria-label.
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
      // mousedown instead of click: the click must not trigger blur or close before the selection applies.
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
      onChange(value); // Same effect as the old <select> change: save and reload.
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
        close(); // Close, and let focus move on normally.
        break;
    }
  });
  // A click outside closes the popup.
  document.addEventListener("mousedown", (ev) => {
    if (!root.contains(ev.target)) close();
  });

  renderButton();
  return {
    // Language change: refresh the button label and title and, if open, the options.
    refresh() {
      renderButton();
      if (!list.hidden) buildList();
    },
  };
}

// Rank choices: CommunityDragon ranked mini crests plus backend values. The labels are intentionally English in every language. Only "All ranks" goes through i18n. Default stays Emerald (see recTier()).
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
    // All ranks: neutral inline SVG (three dots), not a rank emblem.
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

// Each recommendation section toggles on its own. Alt modes replace the rune area with mode-specific item build variants.
// The old "items" key was dropped in the champs dedup (build order moved to the Builds tab).
// On first load the migration moves the old items-from-intent setting onto starter, completed and variants, but only while the new keys were never set.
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
let lastNoRunes = false; // Alt modes show build variants instead of rune pages.
// Arena fixes the summoner spells (Flash permanently, Arena's own "Flee"): there is no choice and no statistics to distribute. Status "not-applicable" hides the section instead of showing "No Data Yet".
let lastSpellsNotApplicable = false;
// ARENA and MAYHEM have no source for build variants, spells, starters or skills (backend status "unavailable"). Blitz provides only item tiers, and a Mayhem-to-ARAM fallback stays forbidden. Instead of empty "No Data Yet" cards, these sections are hidden. The honest origin stays in the expandable "Data status". Rift and ARAM keep the visible empty or error state, because a gap there can be a temporary provider state.
let lastHiddenSections = new Set();
// Alt game mode (ARAM, Mayhem, Arena): either the body flag from a mode button or the position reported by champ select. The champ-select handler sets only recPos, so features that rely only on the body flag are unreachable in a real game (see variants and augments).
function isAltGameMode() {
  const mode = typeof currentMode === "function" ? currentMode() : "rift";
  return mode === "aram" || mode === "mayhem" || mode === "arena"
    || recPos === "ARAM"
    || recPos === "ARENA"
    || recPos === "MAYHEM";
}
// ARAM runes still exist in the game payload, but the ARAM UI uses that space for build variants.
// Only Mayhem and Arena disable runes as a game rule.
function modeHidesRunes(position = recPos) {
  const mode = typeof currentMode === "function" ? currentMode() : "rift";
  return mode === "aram" || mode === "mayhem" || mode === "arena"
    || position === "ARAM"
    || position === "ARENA"
    || position === "MAYHEM";
}
let matchupsHaveData = false; // Whether the synergy request returned data.

function setSec(elem, on) {
  // Scoped to #rec-content on purpose: the customize toggles (#rec-toggles) carry the same data-elem attributes and must not be hidden with the sections.
  // BuildsLive sets dataset.empty="1" on sections without content. A toggle change must not show them again.
  document.querySelectorAll(`#rec-content [data-elem="${elem}"]`).forEach((n) => (n.hidden = !on || n.dataset.empty === "1"));
}
function applyMatchupsVisibility() {
  $("sec-matchups").hidden = !(recElementOn("matchups") && matchupsHaveData);
}
function applyElementVisibility() {
  // Runes stay only in rift mode (alt modes show the build variants section instead). The variants section exists in all modes.
  const noRunes = modeHidesRunes();
  setSec("runes", recElementOn("runes") && !noRunes);
  setSec("spells", recElementOn("spells") && !lastSpellsNotApplicable && !lastHiddenSections.has("spells"));
  setSec("skills", recElementOn("skills") && !lastHiddenSections.has("skills"));
  setSec("variants", recElementOn("variants") && !lastHiddenSections.has("variants"));
  setSec("starter", recElementOn("starter") && !lastHiddenSections.has("starter"));
  setSec("completed", recElementOn("completed"));
  setSec("probuilds", recElementOn("probuilds") && !isAltGameMode());
  // Alt modes have no runes: the rune shortcut leads to build variants there. Matchups exist only in rift.
  const viewButton = $("champion-view-runes");
  const viewKey = noRunes ? "champions.view.variants" : "champions.view.runes";
  viewButton.setAttribute("data-i18n", viewKey);
  viewButton.textContent = I18N.t(viewKey);
  viewButton.setAttribute("aria-controls", noRunes ? "rec-variants-sec" : "sec-runes");
  $("champion-view-matchups").hidden = isAltGameMode();
  applyMatchupsVisibility();
  // Let the live-tab matchups follow this switch immediately.
  if (typeof renderLiveMatchups === "function") renderLiveMatchups();
}

// Preload champion meta. The former <datalist> was replaced by a custom autocomplete (attachChampAutocomplete). Here only the meta is loaded, so autocomplete and quick pick have names and icons, and the quick pick is refreshed afterwards.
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
  // Partial match as a convenience: the shortest unique match.
  let best = null;
  for (const [id, c] of Object.entries(LolData.champs)) {
    const cn = LolData.normalize(c.name);
    if (cn.includes(n) && (!best || cn.length < best.len)) {
      best = { id: Number(id), ...c, len: cn.length };
    }
  }
  return best;
}

// Central champion selection for the champions view, used by search, quick pick and the restore on start. It mirrors the banner and scope, persists currentChamp and lastChamp, and loads recommendations.
// persist=false during the start restore (lastChamp is already set).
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
  // Trends shares champion, lane and rank with this tab. The module loads only in the open Trends subpage, but it receives the new pick immediately.
  syncChampionTrends(id, name);
  refreshQuickPick(); // Reflect the last pick immediately.
  updateRecChampionHead();
  // A champion pick jumps the right side to the build view (tier chip, search, quick pick). The tier list on the left stays visible.
  // Boot restore passes view:null and keeps the last view.
  if (view === "build") window.ChampionTrends?.showBuild?.("build");
}

// Resolve a typed name without a dropdown pick (blur or enter fallback). Do not reload a champion that is already loaded, which prevents a double fetch after a pick.
$("rec-champ").addEventListener("change", () => {
  const c = champByName($("rec-champ").value);
  if (!c || c.id === recChampId) return;
  selectChampion(c.id, c.name);
});

const LAST_CHAMP_KEY = "lastChamp_v1"; // Last champion: { id, name }.
const FAV_CHAMPS_KEY = "favChamps_v1"; // Favorites: list of championIds.
const QP_OPEN_KEY = "quickPickOpen_v1"; // Quick pick open state: "1" = expanded (all champions).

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

// Quick pick: compact tiles. Favorites first, then the last pick, then the four most played (recent matches), filled up with the highest mastery points.
// Without a profile (LCU disconnected) only favorites and the last pick remain.
let profileForQuickPick = null; // Profile for the quick pick (best effort; { mastery?, matches? } from get_profile).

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

// Champion ids for the compact mode: deduplicated, in spec order, at most 8.
function quickPickChampIds() {
  const seen = new Set();
  const out = [];
  const push = (id) => {
    id = Number(id);
    if (!id || seen.has(id) || !LolData.champs?.[id]) return;
    seen.add(id);
    out.push(id);
  };
  getFavChamps().forEach(push); // Favorites always first.
  const last = getLastChamp();
  if (last) push(last.id); // Last pick.
  const prof = profileForQuickPick;
  if (prof) {
    const counts = new Map(); // Most played from recent matches.
    for (const m of prof.matches || []) {
      const id = m.championId;
      if (id) counts.set(id, (counts.get(id) || 0) + 1);
    }
    [...counts.entries()]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 4)
      .forEach(([id]) => push(id));
    [...(prof.mastery || [])] // Fill up with mastery points.
      .sort((a, b) => (b.points || 0) - (a.points || 0))
      .forEach((m) => push(m.championId));
  }
  return out.slice(0, 8);
}

// Toggle the favorite star (persisted, rebuild the panel so favorites come first).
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

// One champion tile: the tile is role=button (selection). The star is its own button (favorite, aria-pressed) with stopPropagation, so the click does not select the champion. No nested <button> (a11y and HTML validity).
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
    ev.stopPropagation(); // Star is not a champion selection.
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

// Expanded: ALL champions alphabetically, favorites first (scrollbar via CSS).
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

// Rebuild the panel and control its visibility. Without compact suggestions the panel stays hidden; the empty state covers first-time users through search.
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

// Champion autocomplete (replaces <datalist>).
// Reusable for #rec-champ (champions) and #build-champ (builds).
// Filtered suggestion list with icon and name. Keyboard: up and down, Enter, Escape. Mouse selection.
// ARIA combobox pattern (role=combobox, listbox, option + aria-activedescendant).
function filterChamps(query, limit = 8) {
  if (!LolData.champs) return [];
  const q = LolData.normalize(query || "");
  if (!q) return []; // Empty input gives no list; quick pick takes over.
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
  let items = []; // Current suggestions.
  let active = -1; // Highlighted index.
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
    // An earlier blur must not close a list that was reopened in the meantime.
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
      // mousedown instead of click: the click must not trigger blur and close the list before the selection applies.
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
  // ARAM and Arena run provider-independent (backend: op.gg mode API, no lolalytics fallback), so they need no provider check or lock.
  if (reload && recChampId) loadRecommendations(recChampId);
  if (recChampId) {
    window.ChampionTrends?.setContext({ championId: recChampId, position: recPos, tier: recTier() });
  }
}

document.querySelectorAll(".pos-tab").forEach((t) =>
  t.addEventListener("click", () => setRecPos(t.dataset.pos))
);

// Action bar above the recommendation. Statically wired once. Visibility and the meta line are set per loaded recommendation. Save proxies to the #rec-adopt handler wired in renderItemsInto, so the same core logic applies in both places.
// Reference header of the right champion column: portrait, name and context line (card, role, rank, patch) above the detail tabs. Filled on each champion pick and each loaded recommendation, hidden without a champion.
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

// Automatic selection replaces the provider switch, not the provenance record.
// Each adopted section keeps its actual context. It must not carry the requested region or rank filter over to global or KR data.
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
  // Hidden sections (structurally sourceless in Arena and Mayhem) stay visible in the disclosure, as status and reason instead of an empty card, so that the origin in Data status is not only a promise.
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
// Overlay actions go straight to the redesigned overlay tab. The existing subtab logic remains the only source of focus and visibility state.
function openOverlaySettings() {
  switchTab("settings");
  document.querySelector('#settings-subtabs .subtab[data-subtab="overlay"]')?.click();
}
$("rec-act-overlay").addEventListener("click", openOverlaySettings);
$("live-act-overlay").addEventListener("click", openOverlaySettings);

// First-run empty state: magnifier illustration, title and hint text (all i18n). Rendered for the rec.empty state. Loading and error texts overwrite the content through textContent and remove the hero class.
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
    // The asset version is only known after the cold start, once metadata has loaded.
    // Only the user's selection must stay unchanged up to this point.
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

// Rendering helpers el, imgEl and pct live in dom.js (shared). itemIconRow and statTag stay here (recommendation-specific).
function itemIconRow(ids, withArrow) {
  const row = el("div", "icon-row");
  ids.forEach((id, i) => {
    if (withArrow && i > 0) row.appendChild(el("span", "arrow", "→"));
    // iconUrl needs the image field from item.json. If it is missing (preview mock, or item.json not loaded yet), src stays empty and the row shows only alt text. itemIconUrl builds the URL from the id alone and is meant as a fallback, not a replacement (the image field differs for some items).
    const url = LolData.iconUrl(id) || LolData.itemIconUrl(id);
    const item = LolData.items?.[id];
    row.appendChild(imgEl(url, "rec-item-icon", item?.name || `Item ${id}`));
    if (["arena-offer", "transformation"].includes(item?.acquisition)) row.appendChild(el("span", "item-acquisition", I18N.t(item.acquisition === "arena-offer" ? "items.acquisition.offer" : "items.acquisition.transformation")));
  });
  return row;
}

function statTag(r, opts) {
  opts = opts || {};
  // Win rate only when present (pro builds have none, so no NaN).
  const hasWr = typeof r.winRate === "number" && isFinite(r.winRate);
  const rest = [];
  // Pick rate only when it is a real rate (0–1), not a raw game counter that some providers write into the same field.
  if (r.pickRate > 0 && r.pickRate <= 1) rest.push(`Pick ${pct(r.pickRate)}`);
  // Game count: hidden in the compact spell stats, kept for runes, skills and items (only spells drop it).
  if (r.games && !opts.noGames) rest.push(`${r.games.toLocaleString(I18N.getLang())} ${I18N.t("stat.games")}`);
  // Legacy behavior (all earlier callers): everything as one text node.
  if (!opts.rich) {
    const parts = hasWr ? [`WR ${pct(r.winRate)}`] : [];
    return el("span", "stat", parts.concat(rest).join(" · "));
  }
  // Blitz chips: only the WR figure is wrapped as <strong class="stat-wr"> so style.css can bold and accent it. The rest of the chip stays a text node.
  // el() cannot build bare text nodes, so this uses createTextNode (no innerHTML).
  const tag = el("span", "stat");
  if (hasWr) tag.appendChild(el("strong", "stat-wr", `WR ${pct(r.winRate)}`));
  if (rest.length) {
    if (hasWr) tag.appendChild(document.createTextNode(" · "));
    tag.appendChild(document.createTextNode(rest.join(" · ")));
  }
  return tag;
}

// skillMatrix and fullSkillOrder live in dom.js (shared with ProBuilds).

// Rune page in the style of the real display (op.gg, Blitz): full rune board per page. The primary tree shows ALL runes of the four slot rows (from LolData.runeTrees). Selected runes are highlighted, the rest is heavily dimmed (CSS filter, no second icon source). Next to it, the secondary tree (only the three relevant slot rows) and the three stat shards as a third column.
// If tree resolution fails (runeTrees not loaded, unknown rune id), the compact view (selected runes only) renders instead. No data is lost.
// headSlot (optional): the header container from index.html. If present, the keystone chips of the FIRST page move beside the section heading (U.GG reference from the design port). Other pages keep their chips inline, otherwise it is unclear which page they belong to.
// One rune page as its own board. Mounted one at a time: the former hidden stack centered both pages on top of each other in the live grid.
function buildRunePage(page) {
  const div = el("div", "rune-page blitz");
  const runes = page.runes || [];
  const sec = page.secondary || [];
  // Boards and shards sit in a 3-column grid. The path bar renders runeBoard() per column. The fallback branches below render into the same grid; their logic is unchanged.
  const primTreeId = LolData.runes?.[runes[0]]?.tree;
  const grid = el("div", "rune-page-grid");
  const primTree = LolData.runeTrees && runes.length
    ? LolData.runeTrees.find((t) => t.id === primTreeId)
    : null;
  // Primary tree: full board if the tree resolved, otherwise compact.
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
  // The secondary tree and the stat shards form ONE right column on purpose: the three secondary rows (nine options) on top, the three shard rows (nine options) below. Both paths stay symmetric, and the shards no longer float as a third mini column beside the board.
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

function renderRunesInto(container, rec, headSlot = null) {
  container.innerHTML = "";
  if (headSlot) headSlot.innerHTML = "";
  const pages = rec.runePages || [];
  if (!pages.length) return;
  // Page tabs: several rune pages must never stack. Exactly one .rune-page sits in the container, and a tab click replaces it.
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

// One page tab in the rune header: keystone icon on the left, win rate and games stacked on the right. A click activates the matching rune page.
// Number formats match statTag, so tab and stat displays do not drift apart. pct() returns the percentage including the percent sign.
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

// Full rune board for one tree: each slot row shows ALL runes (tree -> slots -> runes from LolData.runeTrees). Chosen runes (in selectedIds) get .on.
// Tree id -> tint token (tokens.css, prototype TREES[*].tint) for the ring of the chosen runes in each board.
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
  // Path bar per column: every tree as an icon, the own tree marked, with the 1px divider below (CSS .rune-paths).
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

// Stat-shard board: three rows of three options. shardIds is position-bound [offense, flex, defense], so each row is compared on its own instead of using includes(). 5008 and 5001 appear in more than one row on purpose.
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
  // Row look from the design port: framed pair rows instead of a bare list.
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
    // The design artifact shows the spells only as icons and puts the names in title/alt. The label stays visible here anyway; feature-regressions.test.mjs asserts it on purpose (UI polish keeps spell labels stable). Silently dropping a guarded feature would be worse than this documented deviation.
    if (names.length) div.appendChild(el("span", "spell-label", names.join(" · ")));
    // WR% and game count (op.gg model): spell combos carry pickRate, winRate and games in the rec object (top_rates provides games). As their own chips rather than statTag, so the row matches the rune and skill headers.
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

// headSlot (optional): carries the WR chip and plain-text explanation beside the section heading, so the grid below gets the full width.
function renderSkillsInto(container, rec, champ, headSlot = null) {
  container.innerHTML = "";
  if (headSlot) headSlot.innerHTML = "";
  if (rec.skills && rec.skills.priority?.length) {
    const p = rec.skills.priority;
    // Head: WR chip and explanation sentence. Without a slot both stay above the grid. The champion and live views provide the slot; ProBuilds does not.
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

    // Main body (U.GG reference): the max-priority chain on the left as ability tiles, and on the right an 18x4 grid with the ability icon as the row header. The old layout used a number header row across four rows, which made the link between row and ability hard to read.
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
        // Ability color through classes (--ability-*), not inline styles.
        // Corner badge on the ability face, icon border in the same tone.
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
    // Header row: champion icon plus level numbers 1–18.
    const lvRow = el("div");
    // Built from the slug, not via LolData.champIconUrl: the rec champ comes from LolData.champs[id] and has slug and name, but no id.
    const champUrl = champ?.slug && LolData.version
      ? `https://ddragon.leagueoflegends.com/cdn/${LolData.version}/img/champion/${champ.slug}.png`
      : null;
    if (champUrl) lvRow.appendChild(imgEl(champUrl, "g-head champ", champ?.name));
    else lvRow.appendChild(el("span", "g-head"));
    for (let n = 1; n <= 18; n++) lvRow.appendChild(el("span", "loadout-skill-lv", String(n)));
    grid.appendChild(lvRow);
    // One row per ability. Taken levels carry the existing .rsm-cell classes, so the current coloring applies unchanged.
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

// One source for ability images: championFull.json holds the real file names. Many champions (for example Nautilus) do not follow the previously guessed {Champion}{Key}.png pattern.
function abilityIconUrl(champ, key) {
  return LolData.abilityIconUrl(champ, key);
}

// recSkillMatrix() used to live here: the old level matrix with a number header over four ability rows. The 18x4 grid in renderSkillsInto replaced it (the row header now carries the ability icon instead of a letter). It had no caller left and was removed rather than left as dead code.
// The .rsm-cell and .rsk-* cell classes live on: the new grid uses them, so the existing coloring applies unchanged. The shared skillMatrix() in dom.js is unaffected (ProBuild detail still renders the old layout).

// Shared item renderer (champions and live tab). Four clearly titled sections (op.gg and Blitz model) from the existing rec fields:
// Starting Items from rec.starter.
// Build Order from rec.core, in order with arrow separators.
// Completed Items from rec.boots.
// Situational Items from rec.late.
// A missing category hides its section (nothing is invented). interactive=true (champions tab): core rows are selectable. A click picks the core that Save as build takes over, and it wires the prominent adopt button. interactive=false (live tab, default): read-only, first core row highlighted, no click logic, and the adopt button is left alone.
// Hidden live compatibility host: no second interactive core selection.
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
  // Removed; the patch appears once globally in the header.
  // Alt modes use this area for item build variants instead of rune pages.
  lastNoRunes = modeHidesRunes(rec.position || recPos);
  lastSpellsNotApplicable = rec.sections?.spells?.status === "not-applicable";
  // Hide structurally empty sections in ARENA and MAYHEM (see lastHiddenSections). completed stays untouched there: the published item tiers take over the area.
  lastHiddenSections = new Set();
  if (["ARENA", "MAYHEM"].includes(rec.position || recPos)) {
    for (const [elem, section] of [["variants", "core"], ["starter", "starter"], ["spells", "spells"], ["skills", "skills"]]) {
      const status = rec.sections?.[section]?.status;
      // item-context-unverified is temporary (item context unchecked) and stays as a visible empty or error card. Only structural sourcelessness hides a section.
      if (status === "not-applicable"
        || (status === "unavailable" && rec.sections?.[section]?.reason !== "item-context-unverified")) {
        lastHiddenSections.add(elem);
      }
    }
  }
  document.querySelectorAll(".pos-tab").forEach((t) =>
    t.classList.toggle(
      "active",
      recPos === "AUTO" ? t.dataset.pos === "AUTO" : t.dataset.pos === rec.position
    )
  );
  // Set the lane tabs to the actually loaded lane (show the AUTO resolution).
  // AUTO is resolved to a real lane only after the provider response. Trends then never queries a nonexistent AUTO route.
  window.ChampionTrends?.setContext({
    championId: recChampId,
    name: champ.name,
    position: rec.position || recPos,
    tier: recTier(),
  });

  renderRunesInto($("rec-runes"), rec, $("rec-rune-head"));
  for (const [elem, hostId] of [["spells", "rec-spells"], ["skills", "rec-skills"], ["variants", "rec-variants-list"], ["starter", "rec-starter"]]) {
    if (lastHiddenSections.has(elem)) $(hostId).replaceChildren();
  }
  if (lastHiddenSections.has("variants")) {
    // Reset the state left from the previous render: adopt.hidden and onclick come from the previous render, and renderBuildVariantsInto does not run here.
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
    // Provider rating as an ordered tier ranking:
    // It is explicitly not a purchase-frequency or build-order signal. The hint above explains it.
    const byTier = new Map();
    for (const item of tiers) {
      const key = item.tier || "?";
      if (!byTier.has(key)) byTier.set(key, []);
      byTier.get(key).push(item);
    }
    const scroll = el("div", "rec-item-tiers-scroll");
    scroll.tabIndex = 0;
    // role=region makes the aria-label valid (axe: aria-prohibited-attr on a generic div) and marks the port as a navigable region.
    scroll.setAttribute("role", "region");
    scroll.setAttribute("aria-label", I18N.t("rec.itemTiers"));
    for (const tier of ["S", "A", "B", "C", "D", "?"]) {
      const rows = byTier.get(tier);
      if (!rows?.length) continue;
      const group = el("div", "rec-item-tier-group");
      const heading = el("div", "rec-item-tier-heading");
      heading.append(
        el("span", `tier-badge t-${tier}`, tier === "?" ? "–" : tier),
        el("span", "rec-item-tier-label sr-only",
          replaceTokens(I18N.t("rec.itemTierGroup"), { tier: tier === "?" ? "–" : tier })),
        el("span", "rec-item-tier-count", String(rows.length))
      );
      const items = el("div", "rec-item-tier-items");
      group.append(heading, items);
      for (const item of rows) {
        const row = el("div", "item-line");
        const data = LolData.items?.[item.id];
        const tierLabel = replaceTokens(I18N.t("rec.itemTierGroup"), { tier: tier === "?" ? "–" : tier });
        row.title = `${data?.name || `Item ${item.id}`} · ${tierLabel}${data?.gold ? ` · ${data.gold} ${I18N.t("profile.gold")}` : ""}`;
        const icon = itemIconRow([item.id], false);
        const acquisition = icon.querySelector(".item-acquisition");
        if (acquisition) {
          row.title += ` · ${acquisition.textContent}`;
          acquisition.classList.add("sr-only");
        }
        row.tabIndex = 0;
        row.setAttribute("role", "group");
        row.setAttribute("aria-label", row.title);
        row.append(icon);
        items.appendChild(row);
      }
      scroll.appendChild(group);
    }
    host.appendChild(scroll);
  }
  for (const [id, section] of [["rec-variants-list", "core"], ["rec-starter", "starter"], ["rec-completed", "late"], ["rec-spells", "spells"], ["rec-skills", "skills"]]) {
    const host = $(id);
    // Sections not applicable to the mode (for example Arena spells) stay empty and applyElementVisibility hides them. No No Data Yet card is shown for something the mode does not have. The same holds for structurally sourceless sections in ARENA and MAYHEM.
    if (rec.sections?.[section]?.status === "not-applicable") continue;
    const elem = { core: "variants", starter: "starter", late: "completed", spells: "spells", skills: "skills" }[section];
    if (lastHiddenSections.has(elem)) continue;
    if (!host.childElementCount || (section === "core" && !rec.core?.length) || (section === "skills" && !rec.skills)) {
      host.replaceChildren(stateCard("nodata", "state.nodata", "rec.sectionUnavailable"));
      host.dataset.dataState = rec.sections?.[section]?.status || "unavailable";
    }
  }
  // Visibility stays per section; real partial data survives missing sections.
  applyElementVisibility();

  // Action bar: meta line (provider, patch, lane) plus save, only with a core.
  updateRecActionMeta(rec);
  $("rec-act-save").hidden = !(rec.core && rec.core.length);

  $("rec-empty").hidden = true;
  $("rec-content").hidden = false;
}

// Live tab: the same recommendation in compact form. If a favorite build exists for the champion, only that one is shown (spec #4). Otherwise runes, spells, skills and items.
// Build a rec-like object from a saved pro build (probuildstats match), so runes, spells, skills and items render identically.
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

// Redesign 2026 live cards: specialized, data-driven renderings.
// The champions view keeps its existing containers until step 5. These helpers serve only the live hosts for now.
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

// Live recommendation: always shows full sections (runes, spells, skills, items and matchups). If a favorite pro build exists, a bar appears to switch between the normal recommendation and the pro build.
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

  // In alt modes the live rune card is left out entirely. The ARAM UI hides it on purpose; the variant card serves that purpose.
  const hideRunes = context.mode !== "RIFT"; // Hidden on purpose, not disabled by game state.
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

  // Compatibility action for the existing adopt handler: invisible, but functional for keyboard and automation paths outside the board.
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
  // Real source combinations keep neutral variant names.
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
  // Gate on the game mode (not only the body flag), consistent with hideRunes.
  const alt = ["ARAM", "MAYHEM", "ARENA"].includes(recommendationMode(rec));
  const cores = Array.isArray(rec?.core) ? rec.core.slice(0, 3) : [];
  if (!alt || cores.length < 2) {
    sec.hidden = true;
    list.innerHTML = "";
    return;
  }
  list.innerHTML = "";
  cores.forEach((c, i) => {
    const card = el("div", "build-variant" + (i === 0 ? " primary" : ""));
    const head = el("div", "build-variant-head");
    const label = I18N.t("live.variantN").replace("{n}", String(i + 1));
    head.appendChild(el("span", "build-variant-name", label));
    // Empty guard as in comboChip: without WR or games, a blank chip would appear here.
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

function renderLiveAugmentList(data, context) {
  const sec = $("live-augments");
  const list = $("live-augments-list");
  if (!sec || !list) return;
  list.innerHTML = "";
  const rows = (data.augments || []).filter((a) => a && a.name).slice(0, 9);
  if (!rows.length) {
    sec.hidden = true;
    return;
  }
  const provenance = el("p", "settings-hint", "Blitz · ");
  const scopeKey = data.sourcePopulation === "champion-mode" ? "overlay.augments.championTierShort" : "overlay.augments.modeTierShort";
  const scopeLabel = el("span", null, I18N.t(scopeKey));
  scopeLabel.dataset.i18n = scopeKey;
  provenance.appendChild(scopeLabel);
  list.appendChild(provenance);
  for (const a of rows) {
    const row = el("div", "live-augment");
    if (a.icon) row.appendChild(imgEl(a.icon, "", a.name));
    const txt = el("span");
    txt.appendChild(document.createTextNode(a.name));
    txt.appendChild(el("span", "live-augment-tier", window.AugmentSelection.tierLabel(a, data, context)));
    row.appendChild(txt);
    list.appendChild(row);
  }
  sec.hidden = false;
}

let liveAugmentKey = "", liveAugmentRetryAt = 0;
function renderLiveAugments(champ) {
  const sec = $("live-augments");
  const context = activeMatchContext;
  const key = JSON.stringify([dataContextKey(context), context?.gamePatch]);
  if (!context || !["ARENA", "MAYHEM"].includes(context.mode) || !Number.isSafeInteger(context.championId) || context.championId <= 0) {
    liveAugmentSeq++; liveAugmentKey = ""; sec.hidden = true; return;
  }
  if (key === liveAugmentKey && Date.now() < liveAugmentRetryAt) return;
  liveAugmentKey = key; liveAugmentRetryAt = Date.now() + 60_000;
  const seq = ++liveAugmentSeq;
  sec.hidden = true;
  const mode = context.mode.toLowerCase();
  const variant = context.modeVariant;
  invoke("fetch_champion_augment_tiers", { championId: context.championId, mode, modeVariant: variant })
    .then(data => {
      if (seq !== liveAugmentSeq || key !== JSON.stringify([dataContextKey(activeMatchContext), activeMatchContext?.gamePatch])) return;
      if (!window.AugmentSelection.sourceMatches(data, context) || data.sourcePopulation !== "champion-mode" || !Array.isArray(data.augments)) {
        $("live-augments-list").replaceChildren(stateCard("unavailable", "rec.sources", "rec.sectionUnavailable"));
        sec.hidden = false;
        return;
      }
      liveAugmentRetryAt = Math.min(data.retrievedAtUnixSeconds + data.ttlSeconds, data.sourceGeneratedAtUnixSeconds + data.sourceMaxAgeSeconds) * 1000;
      renderLiveAugmentList(data, context);
      if (!data.augments?.length) {
        $("live-augments-list").replaceChildren(stateCard("nodata", "rec.sources", "rec.sectionUnavailable"));
        sec.hidden = false;
      }
    }).catch(() => {
      if (seq !== liveAugmentSeq || key !== JSON.stringify([dataContextKey(activeMatchContext), activeMatchContext?.gamePatch])) return;
      $("live-augments-list").replaceChildren(stateCard("error", "state.error", "rec.sectionUnavailable"));
      sec.hidden = false;
    });
}

// Team-Comp-Block des Draft-Boards: Warnungen (comp.*, Schwellen im Backend)
// plus forecast and trait comparison. The block shows only with at least one
// real content item, never as an empty card. It is also rebuilt on language
// change (onI18nApply), because all of its text is dynamic.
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

// Trait comparison of both teams, one line per trait: 2 Engage 1, with the larger side highlighted. Only with known champions on BOTH sides, since counts are unreliable with zero revealed picks.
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


// The op.gg response is scoped to the requested or detected role. Older cache entries carried the position on the response only, newer ones also per counter. Both are unified here. For ADC, synergies stay strictly on SUPPORT, with no mid or jungle duo entries in the bot lane list.
function scopedMatchupData(syn, role = null) {
  const activeRole = role || (recPos === "AUTO" ? (lastRec?.position || syn?.position) : recPos);
  return LolData.scopeMatchups(syn, activeRole);
}

// Shared matchup card (live and champions): favored | counters, at most four per side.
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
    // Tag as Mid · Emerald+, with the role label (pos.*) and the rank label (RANK_OPTIONS), not the raw values MID · emerald.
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
    // Hiding invalidates the signature: after re-enabling (or after clearLiveRecommendations) the next run must rebuild and restore the runtime visibility, otherwise the card would stay hidden.
    lastMatchupSig = null;
    return;
  }
  // Signature gate: unchanged data (syn and role) does not rebuild the matchup card, so the one-second live ticks cost no DOM rebuild. The UI language and rank filter feed in, because both change rendered labels without a syn or role change.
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

// Draft intelligence (team traits and lane matchups).
// Heuristic draft analysis (draft_intel.rs) in the live tab's draft board.
// Modeled after renderRunesInto: small reusable part renderers plus one main renderer that hides empty blocks instead of showing placeholders.
// Trinket recommendation and ward tips. They need the lane position from the champ-select event. Without a position (blind pick, ARAM) both helpers return nothing and the block stays hidden. enemyTraits (norm.enemy) drives the burst and engage conditions and may be missing (then counted as 0).

// Main renderer. intel is the raw backend response. normalizeDraftIntel decides defensively whether anything shows (null means the section stays off). position is the lane from champ select, for trinket and wards. Without it only this sub-block stays empty.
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

function renderDraftIntelInto(intel, position) {
  const norm = LolData.normalizeDraftIntel(intel);
  if (!norm) {
    clearDraftIntel();
    return;
  }
  lastDraftIntel = norm;

  // Note on unknown champions (only if > 0).
  const unknown = LolData.draftTeamUnknown(norm.ally) + LolData.draftTeamUnknown(norm.enemy);
  const un = $("draft-unknown");
  if (unknown > 0) {
    un.textContent = I18N.t("draft.unknown").replace("{n}", unknown);
    un.hidden = false;
  } else {
    un.hidden = true;
  }

  // Lane row: verdicts per opponent sit beside the op.gg win rate.
  renderDraftMatchups();

  // Trinket recommendation and ward tips (position-dependent, otherwise hidden).
  renderTrinketWards(position, norm.enemy);

  // Cache the early/late aggregate of this pick and render it when the skill order is already there. recSeq is current here, and the call is seq-coupled.
  planAdv = LolData.aggregateMatchupAdv(norm.matchups);
  planAdvSeq = liveRecSeq;
  maybeRenderLevelPlan(liveRecSeq);

  // Team comp: warnings, forecast and trait comparison (this reveals the board).
  renderLiveComp();
}

// Game prediction: two phase chips (early and late, verdict colors) and one strategic tip. Without a reliable team comparison (a team with 0 known champions) the block stays off. Invents nothing. Returns whether it rendered.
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

// Render the level plan once BOTH sources (skill order and early/late aggregate) exist for the same pick. If one is missing (unknown champion, no skill data), the block stays silent. The seq guard protects against late responses for an earlier pick.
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

// 18-level timeline: one cell per level, advantage shown through the verdict colors (favored, even, unfavored). Spikes get their own border and glow. The action text is the title attribute of EVERY cell (full context on hover). Cells stay narrow so all 18 levels fit into half the board width (1080 px). Spikes carry their hint in the title.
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

// Hide the level plan block and empty it (never show leftovers of an earlier pick).
function hideLevelPlan() {
  const block = $("draft-level-plan");
  if (!block) return;
  block.hidden = true;
  const row = $("draft-level-plan-row");
  if (row) row.innerHTML = "";
  syncDraftBoardVisibility();
}

// Lobby scout: rank, win rate and top mastery of the teammates (LCU, read-only) in the draft board. One row per teammate with a puuid. Each row loads on its own, so a slow profile does not block the others. scoutSeq drops responses from an earlier champ select, so old lobby data does not land in the new round.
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
        // Top mastery: champion and level (profile_parser provides level and points).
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
  scoutSeq++; // Invalidate pending profile responses.
  const sec = $("sec-lobby-scout");
  const list = $("lobby-scout-list");
  if (sec) sec.hidden = true;
  if (list) list.innerHTML = "";
  syncDraftBoardVisibility();
}

// Draft intel for the current pick: load and render. Errors or no data (backend maybe not ready yet) hide the section quietly. Coupled to recSeq, so a late response cannot render over a newer pick.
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

// Hide and empty the draft board's analysis blocks (never show leftovers of an earlier champion). The lane and enemy strip stay: they hang on the champ-select event, not on the intel, but they lose their verdict chips.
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

// Drag and drop: reorder live-tab cards and persist them.
// Pointer events (instead of HTML5 DnD) work reliably in the WebView and react to mouse and touch. The card lifts slightly while dragged.
const LAYOUT_KEY = "liveLayout_v1";
const HIDDEN_KEY = "liveHidden_v1";
// Redesign 2026: one persisted, column-wise order. The first three IDs form the left column, the rest the right. The state therefore needs exactly one ordered array (plus a hidden set) and can still move cards across columns by drop.
const LAYOUT_DEFAULT = [
  "live-runes-card", "live-skills-card", "live-matchups",
  "live-card", "live-spells-card", "live-power-card",
];
const LIVE_LEFT_COUNT = 3;

// Toast plus one-step undo for layout changes.
// Take the snapshot BEFORE every mutation (AppStorage still holds the old state). Undo restores both keys and rebuilds the grid.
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

// msgKey is the i18n key of the message. withUndo shows the undo button.
// Auto-dismiss after 5 s. A new message replaces the old one (one toast slot).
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

// On the live cards the HTML hidden attribute carries two independent meanings: the user's choice and runtime data. A live tick must never overwrite the user's choice.
function isWidgetUserHidden(id) {
  return LolData.readJSON(HIDDEN_KEY, []).includes(id);
}

const dashboardRuntimeVisible = new Map(LAYOUT_DEFAULT.map((id) => [id, false]));

function syncLiveBoardVisibility() {
  // Only the real redesign board (with two columns) is managed here. Without columns (jsdom harness or fallback) the old flat semantics stay.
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
  // Fallback (for example jsdom tests without the redesign board): flat order.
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
    // Fallback without the redesign board (jsdom harness): old flat semantics.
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

  // Visible edit mode status on the customize button (aria-pressed and label).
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
        applyLayoutOrder(); // Fill the drawer with the hidden widgets.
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
    // Assignment instead of addEventListener: setupDashboard() runs again after a language change and must not stack focus traps.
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
    // Fallback (jsdom harness without the board): direct DOM move.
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
      // One global order drives both columns. The upper or lower half of the next card decides before or after; mountLiveOrder then distributes the first three IDs left and the rest right.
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
    // Accent edge cleanup for the target card that was dragged over last. Otherwise it stays stuck after the drop.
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
        // Write HIDDEN_KEY directly first. saveLayout() derives the hidden list from
        // the drawer DOM (drawer.querySelectorAll(".drawer-widget")), but the drawer
        // entry for THIS card only exists after applyLayoutOrder() has built it.
        // Calling saveLayout() first (the old order) persisted a HIDDEN_KEY WITHOUT
        // this card. applyLayoutOrder() then read it back and showed the card again
        // straight away, which made the X button ineffective.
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

    // Keyboard alternative to drag: up and down arrows move the card one position among the VISIBLE cards. Real buttons, so reachable by Tab. Focus moves with the card (the button stays its child).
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

// Icon button rows (role=radiogroup, role=radio, arrow keys).
// Values and labels match the old selects.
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

// WAI-ARIA radiogroup pattern. The row is built once and updated in place, never torn down.
// A rebuild on each selection removed the focused node, so document.activeElement fell back to body and keyboard position was lost on every arrow key (WCAG 2.4.3).
// Roving tabindex: exactly one radio in the group has tabIndex 0 (the selected one), all others -1. The group is one tab stop. Arrow keys, Home and End move the selection and the focus together.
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
    // Click and Space/Enter (native button activation) select. The node persists, and focus is set explicitly so the roving tabindex holds on platforms that do not focus buttons on click.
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
    if (rovingIdx < 0) rovingIdx = 0; // Unknown value: the group stays reachable.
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
    // No rebuild means the node still lives, so activeElement stays on the radio.
    btn.focus();
  });

  return { refresh };
}

let tierQueueRowApi = null;
let tierRoleRowApi = null;
function tierRoleDisabled() { return tierQueue !== "SR"; }

function tierListSelection() {
  // The Parse.bot sources are removed entirely (redesign 2026-09-08). The backend resolver picks the source from queue, role, tier and region, so the frontend sends only the context.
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
  // The state card sets role=status or alert itself, so the container gets no second role.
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
  // No provider name, only mode and role.
  meta.textContent = replaceTokens(I18N.t("tiers.source"), {
    mode: I18N.t(`tiers.queue.${String(tierListData.queue || "SR").toLowerCase()}`),
    role: roleKey ? I18N.t(roleKey) : I18N.t("tiers.allModes"),
  });
  const source = [tierListData.patch, tierListData.region, tierListData.tier, tierListData.stale ? I18N.t("rec.metaStale") : ""].filter(Boolean).join(" · ");
  if (source) meta.appendChild(el("div", "data-source-note", source));
  root.appendChild(meta);

  // Reference fidelity: a dense table instead of chip rows. No delta column is invented.
  // normalized_tier_entry provides no rank delta (recommendations.rs, read-only).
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
  // The backend already sorts S to D; keep that order.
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

// Content of the champions overview subtab per game mode: Mayhem shows the augment hub, all other modes the tier list. The queue follows the mode (rift to SR, aram to ARAM, arena to ARENA) but stays switchable by hand. CSS controls host visibility via body[data-mode].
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

let mayhemLoadState = "idle";
let mayhemLoadError = null;
// Generation counter like mayhemChampRequest: only the newest response may overwrite mayhemData, and late parallel runs drop out.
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
    if (requestId !== mayhemRequest) return; // Superseded if a newer request started in the meantime.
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
    if (requestId !== mayhemRequest) return;
    // A stale failed run must not set the shared load state to error.
    mayhemLoadState = "error";
    mayhemLoadError = err;
    updateMayhemStatus();
    renderMayhemHubTab();
    log(`${I18N.t("mayhem.status.error")}: ${err}`);
  }
}

// Per-champion picker. When one is chosen, the UI loads the champion-specific tiers from blitz.gg (backend command fetch_mayhem_augments) instead of the general ARAM pool and re-renders the grid. Card structure stays the same; source and value semantics change.
let mayhemChampSel = null; // Selected champion: { id, name, slug }.
let mayhemChampData = null; // Last result from the backend.
let mayhemChampLoad = "idle"; // Load states: idle, loading, ready, error, unavailable.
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

// Invalidate a running load: a late fetch_mayhem_augments response sent before Clear would restore the cleared champion's data and lock the grid again.
function clearMayhemChamp() {
  mayhemChampSel = null;
  mayhemChampData = null;
  mayhemChampLoad = "idle";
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
  // The scope note sits outside the scroll container, so it stays put while the augment list scrolls.
  const noteHost = $("mayhem-scope-note");
  if (noteHost) noteHost.hidden = true;

  // Source choice: a champion selection activates the champion-specific list; otherwise the general ARAM pool (existing mayhemData). Loading and error states are kept per scope.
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
    // Champion case: the message contains the name ({champion}), so the body is set manually (no data-i18n; onI18nApply re-renders the hub anyway).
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

  // Scope note (mode ranking vs. for the champion) above the list.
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
    const wr = "–"; // Riot prohibits augment win rates on all surfaces, so only the pick rate is shown.
    const pr = Number.isFinite(pickRate) && pickRate > 0 ? pct(pickRate) : "–";
    const card = document.createElement("button");
    card.className = "aug-card";
    card.type = "button";
    // Key on the element: closeDeepDive finds the card again to return focus when the grid has re-rendered in the meantime.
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


// Signature of the last shown augment list. The live event arrives every second, but the list changes only when tier data reloads or an augment is dismissed. Without this check the list (incl. new buttons) would be rebuilt every second for nothing.
let lastLive = null;

// The EOG contains only the augments actually picked, never the offered cards.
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
window.addEventListener("pagehide", () => liveSelection.dispose(), { once: true });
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
    const label = liveSelection.rating(choice);
    row.append(el("span", "tier-badge", label), el("span", "maug-name", choice.localizedName));
    if (label !== "–") row.appendChild(el("span", "settings-hint", `Blitz · ${I18N.t(choice.rating.scope === "mode" ? "overlay.augments.modeTierShort" : "overlay.augments.championTierShort")}`));
    list.appendChild(row);
  }
  const details = el("details", "data-provenance");
  details.append(el("summary", "", I18N.t("rec.sources")), el("p", "settings-hint", I18N.t("overlay.augments.baseTier")));
  const rating = snapshot.choices.find(choice => liveSelection.rating(choice) !== "–")?.rating;
  if (rating) details.appendChild(el("p", "", [rating.provider,
    I18N.t(rating.scope === "mode" ? "overlay.augments.modeTierShort" : "overlay.augments.championTierShort"),
    rating.sourceVariant, rating.sourcePatch || I18N.t("rec.patchUnknown"), rating.region]
    .filter(Boolean).join(" · ")));
  list.appendChild(details);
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
  // The concrete opponents (with WR from the full lane list) now live only on the draft board. The champions card shows champion-wide pages.
  renderDraftMatchups();
  matchupsHaveData = hasSides;
  applyMatchupsVisibility();
  renderLiveMatchups();
  refreshBannerMatchup();
}


// Save a pro build as a favorite (spec #5): finalBuild becomes a named build in the champion scope, marked exclusively as favorite, so the live tab uses it automatically.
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

  // Toggle: if this exact pro build is already the active favorite, deselect it.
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

  // Store the full pro data, so the live tab can render this build's runes, spells, skills and items like a normal recommendation.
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
  liveSource = "fav"; // Show the pro build on the live tab right away.
  LolData.setFavorite(recChampId, idx);
  const champ = LolData.champs?.[recChampId];
  uiScope = { type: "champ", id: recChampId, name: champ?.name };
  enableChampScope(recChampId, champ?.name);
  log(`★ Favorit gesetzt: "${name}" (${ids.length} Items) — im Live-Tab aktiv.`);
  showDashboardToast("builds.favToast", false);
  renderManager();
  if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
  updateGoldTarget(lastGold);
}

// Adopt the recommended build: starter, core, boots and late items as a new named build in the champion scope, active right away.
// The source is shown neutrally, also for new providers. The internal src value stays unchanged for routing and diagnostics.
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
  // Remove unknown items (patch drift) and consumables (potions and wards from starter sets). They do not belong in gold planning.
  const clean = ids.filter(
    (id) => LolData.itemAvailability(id, context, "recommendation").legal && !LolData.items[id]?.consumable
  );
  if (!clean.length) return;
  const builds = LolData.getBuilds();
  const c = LolData.scopeContainer({ type: "champ", id: championId }, builds);
  // Build name without provider: neutral category.
  const name = `${neutralSourceLabel(rec.provider)} ${rec.position}`;
  const existing = c.builds.findIndex((b) => b.name === name);
  // Keep the source's patch stamp without comparing it to the independent Data Dragon asset version.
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
  switchTab("builds"); // Show what was adopted right away.
}


let ownedIds = []; // Current item IDs from the live game.
// Scope edited in the manager: what is shown and changed. Default until a champion pick is known.
let uiScope = { type: "default" };

// Container (builds plus active) of the scope being edited.
function uiContainer(builds) {
  return LolData.scopeContainer(uiScope, builds);
}
function uiActiveBuild(builds) {
  const c = uiContainer(builds);
  return c.builds[c.active];
}

// Mirror the champion into the builds tab search field once a pick is known.
function enableChampScope(id, name) {
  const inp = $("build-champ");
  if (inp && name) inp.value = name;
}

// Redraw the whole manager UI. Builds are champion-centric (no default scope): without a selected champion only the search and a hint show.
function renderManager() {
  const hasChamp = uiScope.type === "champ";
  $("build-empty").hidden = hasChamp;
  $("build-manager").hidden = !hasChamp;
  $("build-source").textContent = hasChamp ? uiScope.name : "–";
  // Reference header: champion pill (24 px icon and name) beside the search.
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
  // Active-build marker: visible only with a champion scope. Active means the selected build is also the favorite (live and overlay source).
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
let lastBuildsProChampId = null; // Memo key: the champion that lastBuildsPro belongs to.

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
    // Scope without a champion (global or role): drop the memo, so switching back to the same champion fetches fresh data.
    lastBuildsPro = null;
    lastBuildsProChampId = null;
    return;
  }
  card.hidden = false;
  // renderManager() runs on every build mutation (new, rename, tags, fav, import, adopt) and on every language change. Without a memo each render fired a new fetch_probuilds and replaced the list with the loading card (network spam and flicker). The same champion renders from the memo, which also picks up new i18n labels.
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
      // Do not memoise errors: the next render may retry.
      lastBuildsPro = null;
      lastBuildsProChampId = null;
      host.innerHTML = "";
      const card = stateCard("error", "state.error");
      card.appendChild(el("div", "state-card-body", `${I18N.t("builds.origin.pro")}: ${providerDiagnosticText(err)}`));
      host.appendChild(card);
      log(`Builds-ProBuilds: ${err}`);
    });
}

// Render the pro build list and import button from one response. A separate function keeps the fetch and memo paths from drifting apart.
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


// Tags classify builds (SoloQ, Pro, ARAM, Splitpush). Presets are toggle chips; custom tags are added by prompt. Stored per build in builds_v2.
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
  // Custom tags (not in the presets) as removable chips.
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

// Build chips of the champion: click to activate. The star marks the favorite, which the live tab uses.
function renderChips() {
  const wrap = $("build-chips");
  wrap.innerHTML = "";
  const c = uiContainer();
  c.builds.forEach((b, i) => {
    const chip = document.createElement("button");
    chip.className = "chip" + (i === c.active ? " active" : "") + (b.fav ? " fav" : "");
    // Favorite star (exclusive per champion).
    const fav = el("span", "chip-fav" + (b.fav ? " on" : ""), "★");
    fav.title = I18N.t(b.fav ? "builds.favTitleOn" : "builds.favTitleOff");
    const onFav = (ev) => {
      ev.stopPropagation();
      ev.preventDefault();
      if (uiScope.type !== "champ") return;
      LolData.toggleFavorite(uiScope.id, i);
      // Read the new state from storage (b.fav would be the old, copied value).
      const nowFav = LolData.getFavoriteBuild(uiScope.id);
      const isFav = !!(nowFav && nowFav.index === i);
      renderManager();
      updateGoldTarget(lastGold);
      if (lastRec && lastRecChampObj) renderLivePanel(lastRec, lastRecChampObj);
      log(`Favorit ${isFav ? "gesetzt" : "aufgehoben"}: ${b.name}`);
    };
    // pointerdown in addition to click, reliable even when the button click would be swallowed by the span.
    fav.addEventListener("click", onFav);
    chip.appendChild(fav);
    chip.appendChild(el("span", "chip-name", b.name));
    // Clear favorite label on the chip (not only the small star).
    if (b.fav) chip.appendChild(el("span", "chip-fav-badge", I18N.t("builds.favBadge")));
    chip.appendChild(el("span", "chip-count", String(b.items.length)));
    // Origin (provider, ProBuild or import) comes from b.src. Without a source, a hand-made build is labeled Custom.
    chip.appendChild(el("span", "chip-src", neutralSourceLabel(b.src)));
    // The stated stats patch is not an asset patch. Without a matching current source version, no artificial staleness is claimed.
    if (b.patch) {
      chip.appendChild(el("span", "tag", I18N.t("builds.savedVersion").replace("{patch}", b.patch)));
    }
    // Show tags on the chip (max 2, rest as +N).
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

// Active-build button: only sets the active build as favorite (clearing goes via the chip star). Same follow-up steps as the favorite path.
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
    // Never delete the last build, only clear it.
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


// Builds tab champion search: picks the champion whose builds are edited (ahead of creation). It replaces the removed default scope.
$("build-champ").addEventListener("change", () => {
  const c = champByName($("build-champ").value);
  if (!c) return;
  $("build-champ").value = c.name;
  // An autocomplete already set this scope. A blur must not remove the clicked item from the DOM between pointerdown and click.
  if (uiScope.type === "champ" && Number(uiScope.id) === Number(c.id)) return;
  uiScope = { type: "champ", id: c.id, name: c.name };
  renderManager();
  updateGoldTarget(lastGold);
});


const searchInput = $("item-search");
searchInput.addEventListener("input", () => renderSearch());
// Enter: take the best match directly.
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

// Append the search hit to the end of the active build.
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


function parseBuildInput() {
  if (!LolData.items) {
    log("Item-DB noch nicht geladen, kurz warten.");
    return null;
  }
  const raw = $("build-input").value;
  // Try the LoL item set JSON (client export) first.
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
  b.off = []; // Old off-positions do not fit the new build.
  b.src = "Import";
  LolData.saveBuilds(builds);
  log(`In Build "${b.name}" geladen: ${ids.length} Items`);
  showDashboardToast("builds.importedToast", false);
  $("build-input").value = "";
  renderManager();
  updateGoldTarget(lastGold);
});

// Auto-import button: send runes and spells from the current recommendation straight to the LCU.
const btnAutoImport = $("btn-auto-import");
if (btnAutoImport) {
  btnAutoImport.addEventListener("click", () => {
    if (!lastRec || !lastRecChampObj) {
      log("Keine Empfehlung zum Importieren gefunden.");
      return;
    }
    const name = `Companion: ${lastRecChampObj.name} ${lastRec.position || ""}`.trim();
    
    // Runes: the normalized provider contract is called runePages (4 primary, 2 secondary, 3 shards). The old access to lastRec.runes was dead since provider normalization, so auto-import silently did nothing.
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


function renderBuild() {
  const listEl = $("build-list");
  listEl.innerHTML = "";
  if (!LolData.items) return;
  // build-source shows the edited champion (champion-centric).
  $("build-source").textContent = uiScope.type === "champ" ? uiScope.name : "–";

  // Shows and edits the build of the UI scope.
  const b = uiActiveBuild();
  // Mark the active build's origin clearly (adopted or own).
  const origin = $("build-origin");
  if (b && b.src) {
    origin.hidden = false;
    origin.textContent = neutralSourceLabel(b.src);
  } else {
    origin.hidden = true;
  }
  const list = b ? b.items : [];
  const off = b ? b.off || [] : [];
  // Reference footer (4-builds.png): total gold of the active rows. Items deselected from planning via checkbox do not count.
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

// Shift off indices along after an a-to-b position move.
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

// The quick pick draws on the recommendation of the builds champion, not on the one from the champions tab (lastRec). It has its own small cache; the global recommendation stays untouched. When the response arrives, the quick pick renders again and keeps the carry-over.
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
    // Even a metadata error ends the loading state, even if a newer manifest version was seen earlier.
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
    // Single-item populations are not mixed with build combinations.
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

// Move an item in the active build by one position (dir = -1 or +1).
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

// Set a manual target (click or companion hotkey) and switch mode.
// Only hotkey targets are discarded automatically at match end.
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

// Toggle the checkbox: exactly this occurrence (position) in the UI build.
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

// Delete the entry at a position from the UI build; off indices after it shift down.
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

// Accessible gold progress track from the shared recipe model.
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

  // Component gold through the shared logic (shared.js componentGoldRows). The in-game overlay and the settings preview use the same scoring.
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

  // The hotkey diagram and the settings inline preview stay on the same target and gold state.
  updateOverlayDiagram(target, missing, build);
  renderOverlayInlinePreview();
}

// The diagram shows the real target chain of the active build and the real gold deficit, not static i18n literals. data-i18n is removed so a language change does not reset the dynamic text.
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

// Inline preview of the overlay in settings, with real content (active build, gold bar, component gold via the shared shared.js logic). The box fills the card width instead of letterboxing. Footnote: star = build, opacity %, hold key.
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
    holdKey = LolData.holdConfigFor(LolData.readJSON("overlayHold_v1", {}), "panel").key || holdKey;
  } catch { }
  host.appendChild(el("p", "settings-hint ov-prev-note", `★ ${fav?.build?.name || item.name} · ${alpha}% · hold ${holdKey}`));
  host.style.backgroundColor = LolData.overlayBgColor(alpha);
}

// The settings diagram is a pure preview. It changes neither the live target nor build persistence, and the next real live render replaces it.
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


let wasInGame = false;
listen("live", (e) => {
  const p = e.payload;
  lastLive = p;
  // Same pattern as renderLiveMayhem below: no render cost when neither window nor live tab is visible. switchTab() catches up.
  if (liveTabVisible()) renderLiveMatchups();
  window.LoLPet?.setMatchActive(Boolean(p.inGame) || ["GameStart", "InProgress", "Reconnect"].includes(lastPhase));
  refreshBannerChampion();
  $("badge-live").classList.toggle("on", p.inGame);
  setDashboardCardRuntimeVisible("live-card", p.inGame);
  // The no-game hint shows only when no game runs and no recommendation exists.
  $("live-empty").hidden = p.inGame || !$("live-rec").hidden;
  // The draft board disappears with the game start and overrides the hint in the draft.
  syncDraftBoardVisibility();
  // Mayhem and purchase cards are part of the live tab: no render cost while neither window nor live tab is visible. The backend keeps ticking. switchTab() and visibilitychange catch up on return.
  if (liveTabVisible()) renderLiveMayhem(p);
  if (p.inGame) {
    if (!wasInGame) {
      lastAugmentPicks = null; lastObservedGameId = null;
      log("Spiel erkannt");
      // Skips, dismissed augments and the purchase tracker apply per match.
      LolData.clearSkips();
      switchTab("live");
      // Hide the fullscreen hint of the last match. The backend reports it again for this round if it still applies.
      overlayHintShown = false;
      applyOverlayHintBadge();
    }
    wasInGame = true;
    // A live ARAM or Arena game was detected: load the mode recommendation automatically (instead of by lane). Runs exactly once, as soon as recPos does not fit yet.
    updateMatchContext(p);
    // The existing live tick refreshes only after the used source has expired.
    // The champion path stays usable without a build recommendation. No timer and no extra poller is created.
    renderLiveAugments();
    if (Number(p.gameId) > 0) lastObservedGameId = Number(p.gameId);
    if (activeMatchContext.championId) LolData.setCurrentChamp({ id: activeMatchContext.championId, name: p.champion });
    $("live-champ").textContent = p.champion;
    $("live-time").textContent = fmtTime(p.gameTime);
    $("live-gold").textContent = `${Math.floor(p.gold)} G`;
    const prevOwned = ownedIds.join(",");
    ownedIds = p.items || [];
    if (prevOwned !== ownedIds.join(",")) renderBuild();
    // A manual target was bought? Then return to the build order.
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

// Global key edges are read only by the backend. A build hotkey changes only the companion target and is ignored outside a match.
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

// The cards were mounted synchronously after overlay-cards.js (storage.js or standalone chain). Master, preflight, move and preview, opacity, hotkeys and all module, loadscreen and jungler switches belong to the module. Main supplies only the business context.
const overlayCardsBinding = window.OverlayCards.bind({
  invoke, listen,
  getInGame: () => wasInGame,
  getFullscreenHint: () => overlayHintShown,
  renderInlinePreview: () => renderOverlayInlinePreview(),
  cycleSettingsPreview: direction => cycleSettingsPreview(direction),
  log,
  onControlStateChanged: () => {
    window.jungleUi?.refresh();
    renderLiveMayhem(lastLive);
  },
});

// Settings and the live status card. State belongs to the backend: this code only shows answers from get_/set_jungle_tracker_config and guesses nothing.
// Speech output happens only in the overlay window.
// Visibility: the status card shows only while the live tab is active, and the settings only while the settings tab is active. Both also require the window to be visible. tab-router.js calls the render on tab switch and when the window becomes visible again, via window.jungleUi.refresh().
window.jungleUi = (() => {
  const tracker = window.JungleTracker, controller = window.jungleTracker;
  if (!tracker || !controller) return null;
  const settings = tracker.bindSettings(document, {
    controller,
    isVisible: () => !document.hidden && $("tab-settings").classList.contains("active"),
    getInGame: () => wasInGame,
    getCalibrationContext: () => ({
      layoutKey: window.MinimapGeometry?.layoutKey(lastLive),
      clientRect: lastLive?.hud?.gameClientRectPx,
      liveSessionKey: lastLive?.sessionKey ?? null,
      gameId: lastLive?.gameId ?? null,
    }),
    openMinimap: () => overlayCardsBinding.changeAction("move"),
    canOpenMinimap: () => overlayCardsBinding.canChangeAction("move"),
    detect: () => invoke("detect_jungle_tracker_calibration"),
    storage: {
      read: () => LolData.readJSON(tracker.CALIBRATION_STORAGE_KEY, {}),
      write: (value) => AppStorage.setItem(tracker.CALIBRATION_STORAGE_KEY, JSON.stringify(value)),
      flush: () => AppStorage.flush(),
    },
    speechAvailable: () => typeof window.speechSynthesis !== "undefined" && typeof window.SpeechSynthesisUtterance === "function",
  });
  const card = tracker.bindStatusCard(document, { controller, isVisible: liveTabVisible, iconUrl: (id) => LolData.champIconUrl?.(id) ?? null });
  const refresh = () => { settings?.render(); card?.render(); };
  // Settings subscribe themselves via controller.onChange(render). Only the status card needs its own subscriber here.
  controller.onChange(() => card?.render());
  listen("live", refresh);
  window.addEventListener("pagehide", () => { settings?.dispose(); card?.dispose(); }, { once: true });
  refresh();
  return { refresh };
})();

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
    // Show the next whole item. Skip all open purchase steps up to and including this item, so Have it advances to the next target instead of one invisible component.
    for (const id of build) {
      LolData.addSkip(id);
      if (id === target) break;
    }
    log("Ziel erledigt: " + LolData.items[target]?.name);
  }
  renderBuild();
  updateGoldTarget(lastGold);
});

// Mayhem tier overlay: the toggle and capture release belong to the overlay card (overlay-cards.js). Only the domain integration remains here: tier and pick data.
{
  // Register the listener first, then read the snapshot, so a fast cache event at startup is not lost between the two steps.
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

syncModeRadios();

// Customize button toggles edit mode: per-element hide buttons on the sections, plus a restore grid. Same recElem keys as before in Settings. Switches and X buttons stay in sync both ways.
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

  // Per-element hide in edit mode: X on each section (CSS shows the buttons only under body.champs-edit-mode). Restore goes via the switches in the grid. Buttons are created once instead of re-DOM on each toggle.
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

// Restore the last chosen champion and load recommendations automatically, so existing users never see the empty state on start. lastChamp is preferred. currentChamp covers users who have no lastChamp yet (an earlier pick from champ select).
{
  const cur = getLastChamp() || LolData.getCurrentChamp();
  if (cur && cur.id) {
    selectChampion(cur.id, cur.name, { persist: false, view: null });
  }
}

renderManager();
preloadChampMeta();
attachChampAutocomplete($("build-champ"), $("build-champ-ac"), (c) => {
  // Builds tab: the selection mirrors the champion scope, like the change handler.
  uiScope = { type: "champ", id: c.id, name: c.name };
  renderManager();
  updateGoldTarget(lastGold);
}, 6);
refreshProfileForQuickPick(); // Best-effort profile load for the quick pick.

// Language system: fill the selection and show the UI in the saved language.
// onI18nApply runs after every translation (including a language change) and refreshes dynamically set text that does not go through data-i18n.
function onI18nApply() {
  window.OverlayCards.refresh();
  // Re-translate the config status only (hoisted function, var state guard).
  renderGameConfigStatus();
  // #champ is dynamic (pick name): restore it correctly on language change.
  const cur = LolData.getCurrentChamp && LolData.getCurrentChamp();
  $("champ").textContent = cur ? cur.name : I18N.t("banner.noPick");
  // #rec-empty carries no data-i18n because it is dynamic: re-translate the matching key, unless a dynamic error text is inside (recEmptyKey === null).
  // The first-use empty state (rec.empty) is rebuilt as a hero.
  if (recEmptyKey && $("rec-content").hidden) {
    if (recEmptyKey === "rec.empty") renderRecEmpty();
    else $("rec-empty").textContent = I18N.t(recEmptyKey);
  }
  // Re-translate the quick pick labels (star title, expand label).
  refreshQuickPick();
  // Re-translate the rank dropdown: button title and the All ranks label.
  tierDD.refresh();
  // Rebuild the action bar meta line (patch and lane).
  if (lastRec) updateRecActionMeta(lastRec);
  applyElementVisibility();
  if (typeof renderLiveComp === "function") renderLiveComp();
  // Draft board: lane and enemy strip (role label, games), trinket texts and level plan title are dynamic, so rebuild them from cached state.
  renderDraftMatchups();
  if (lastDraftIntel) {
    renderTrinketWards(lastDraftPosition, lastDraftIntel.enemy);
    maybeRenderLevelPlan(liveRecSeq);
  }
  if (lastRec && typeof renderLiveBuildVariants === "function") renderLiveBuildVariants(lastRec);

  // Update badge has no data-i18n (dynamic version): re-translate it.
  applyUpdateBadge();
  // The fullscreen hint badge likewise has no data-i18n: refresh it on language change.
  applyOverlayHintBadge();
  // Dynamic views have no static data-i18n nodes and are rebuilt from cached data, without network access.
  // Icon rows update their labels in place (no rebuild, no focus loss), so the queue row must be triggered here too.
  tierQueueRowApi?.refresh();
  syncTierRoleControl();
  if (tierListData || tierListError) renderTierList();
  updateMayhemStatus();
  renderMayhemHubTab();
  // An open augment drawer has translated labels and hint, which are dynamic: redraw the content from the same data (focus stays in the drawer).
  if (deepDiveIsOpen() && deepDiveEntry) {
    const diveContent = $("deep-dive-content");
    if (diveContent) renderAugmentDeepDiveContent(diveContent, deepDiveEntry);
  }
  // Rebuild the build chips (favorite, custom, stale labels).
  renderManager();
  renderLiveMayhem(lastLive);
  // Matchup card as well: role and games labels are dynamic. The signature gate includes the language, so this run rebuilds.
  if (liveTabVisible()) renderLiveMatchups();
  if (lastSyn) renderSynergies(lastSyn);
  if (displayedProfileData && (profileView === "own" || profileView === "foreign")) {
    renderProfile(displayedProfileData, displayedProfileForeign);
  }
  // Banner matchup and patch pill use dynamic i18n values, so refresh the banner matchup on language change, like the profile above.
  refreshBannerMatchup();
  refreshBannerChampion();
  // Loading view tab: rebuild dynamic i18n texts (team labels, hints).
  // Before LoadingView.init() this call is a safe no-op.
  window.LoadingView?.sync();
  window.LoLPet?.refresh();
}
I18N.initSelector();
I18N.apply();
  setupDashboard();

// Animation toggle (design settings).
{
  const cb = $("anim-toggle");
  cb.checked = Theme.animOn();
  cb.addEventListener("change", () => {
    Theme.setAnim(cb.checked);
    log(cb.checked ? "Animationen an." : "Animationen aus.");
  });
}
// Window scaling (on by default, persisted in theme.js as uiAutoscale_v1). Terminal is fixed, so the tight and scale palette are dropped.
{
  const scale = $("autoscale-toggle");
  scale.checked = Theme.autoscaleOn();
  scale.addEventListener("change", () => Theme.setAutoscale(scale.checked));
}
$("layout-reset").addEventListener("click", resetLayout);

// Searches the visible card text. A subtab switch clears hidden cards, and the filter is re-applied to the new panel. The switch itself runs via hidden and active; the MutationObserver here is pure UI sync, not persistence.
{
  const tab = $("tab-settings");
  const input = $("settings-search");
  const clearBtn = $("settings-search-clear");
  const status = $("settings-search-status");
  if (tab && input && clearBtn && status) {
    const activeCards = () => {
      const panel = tab.querySelector(".subtab-panel:not([hidden])");
      if (panel) return [...panel.querySelectorAll("section.card")];
      return [...tab.querySelectorAll("section.card")];
    };
    const applyFilter = () => {
      // Reset previous filters; cards keep their other-hidden states.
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
    // Subtab switch: re-apply the filter to the new panel.
    // Observe only the tab panels: the filter sets hidden on cards itself and on the clear button. A subtree observer would wake itself endlessly.
    const observer = new MutationObserver(applyFilter);
    tab.querySelectorAll(".subtab-panel").forEach((panel) => observer.observe(panel, {
      attributes: true,
      attributeFilter: ["hidden"],
    }));
  }
}

// Design and general companion behavior have their own tabs. Own subtab logic, separate from switchTab. Roving tabindex plus arrow keys (APG). The last chosen tab is remembered (default Overlay).
{
  const nav = $("settings-subtabs");
  const btns = Array.from(nav.querySelectorAll(".subtab"));
  const KEY = "settingsSubtab_v3";

  function selectSubtab(name, focus) {
    btns.forEach((b) => {
      const on = b.dataset.subtab === name;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", on ? "true" : "false");
      b.tabIndex = on ? 0 : -1; // Roving tabindex: only the active tab is focusable.
      if (on && focus) b.focus();
    });
    document.querySelectorAll(".subtab-panel").forEach((p) => {
      const on = p.id === `subtab-${name}`;
      p.classList.toggle("active", on);
      p.hidden = !on; // hidden keeps hidden panels out of the a11y tree.
    });
    try { AppStorage.setItem(KEY, name); } catch (e) {}
  }

  nav.addEventListener("click", (ev) => {
    const btn = ev.target.closest(".subtab");
    if (btn) selectSubtab(btn.dataset.subtab, false);
  });

  // Arrow keys switch tabs (Home and End jump to the edges). House style: ignore auto-repeat so holding a key does not rattle through.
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
      // v2 split only design and general. The four-part IA migrates Design to Appearance and everything general safely to the Overlay start tab.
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
// Fill icons in the static markup (tier lists, quick compare, dashboard) once the champion meta is there.
hydrateChampIcons();

log("UI bereit, warte auf Backend-Events.");

// SQLite can delay the rest of the script boot noticeably. Meanwhile already-arrived one-shot LCU events are requested again, in order, after all listeners are registered. LoadingView.init() registers its listeners and triggers the replay itself (also in the preview via the mock). This fallback applies only when loading-view.js did not load.
window.LoadingView?.init();
if (!window.LoadingView) {
  invoke("replay_runtime_snapshot").catch((error) => {
    log(`Runtime-Startzustand konnte nicht geladen werden: ${error}`);
  });
}

// One-time, subtle update check against GitHub releases (best effort).
checkForUpdate();

// The drawer is non-modal: the close button, Escape (tab-router) and clicking the same augment again close it. The header stays a static Augment details title; the augment name belongs in the hero. The drawer must not lose its header behind the title bar: CSS (.side-drawer) starts below the 44 px title bar, whose z-index of 400 would otherwise eat the clicks.
let deepDiveKey = null;
let deepDiveTrigger = null;
let deepDiveEntry = null;
let deepDiveHideTimer = 0;

function deepDiveIsOpen() {
  const drawer = document.getElementById("deep-dive-drawer");
  return !!drawer && !drawer.hidden && drawer.classList.contains("open");
}

/// Opens the drawer for a new key. The same key toggles it closed. build(content) draws the content; trigger is the card for focus return and aria-expanded.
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
  void drawer.offsetWidth; // Force a reflow so the transition runs.
  drawer.classList.add("open");
  // Focus into the drawer (close button). Escape or tab-router closes it again.
  $("close-deep-dive")?.focus();
}

function closeDeepDive() {
  const drawer = document.getElementById("deep-dive-drawer");
  if (!drawer || drawer.hidden) return;
  drawer.classList.remove("open");
  clearTimeout(deepDiveHideTimer);
  // Hide only after the visible transition (--dur-trans 350ms). A quick re-open cancels the timer instead of rendering into the empty drawer.
  deepDiveHideTimer = setTimeout(() => {
    drawer.hidden = true;
    deepDiveKey = null;
    deepDiveEntry = null;
  }, 360);
  if (deepDiveTrigger?.isConnected) {
    deepDiveTrigger.removeAttribute("aria-expanded");
    deepDiveTrigger.focus?.();
  } else if (deepDiveKey) {
    // The grid may have re-rendered between open and close (search, language change, data refresh). Find the card by its key instead of letting focus fall back to body.
    document.querySelector(`[data-deep-dive-key="${CSS.escape(deepDiveKey)}"]`)?.focus?.();
  }
  deepDiveTrigger = null;
}

$("close-deep-dive")?.addEventListener("click", closeDeepDive);

/// Detail view of an augment: plain-text description and the top champions the provider publishes, from the same Blitz card as name and tier. No second source and no invented rates.
function openAugmentDeepDive(entry, trigger) {
  const scope = mayhemChampSel ? "champ" : "mode";
  const key = `${scope}:${entry.id ?? entry.name}:${entry.tier ?? ""}`;
  // Store the entry: onI18nApply rebuilds the open drawer with the same data (labels and hint are translated, name and description stay data).
  deepDiveEntry = entry;
  openDeepDive(key, trigger, (content) => renderAugmentDeepDiveContent(content, entry));
}

function renderAugmentDeepDiveContent(content, entry) {
  // The renderer is the only source of the drawer content and clears it itself. Otherwise the i18n rebuild would double the content instead of replacing it.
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

  // Riot prohibits augment win rates on all surfaces. The provider supplies neither WR nor PR here. The honest hint stays while both metrics are missing. The description does not replace a statistic.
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

const checkGameConfigBtn = $("check-game-config");
const applyBorderlessBtn = $("apply-borderless");
const restoreConfigBtn = $("restore-config");
const configStatus = $("config-status");

// app_state is the backing store of every AppStorage key, so the export covers all settings (themes, builds, overlay layout, keys). Import writes to SQLite without reloading running windows. The imported values are applied at the next app start.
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
    settingsImportFile.value = ""; // Let the same file be picked again.
    if (!file) return;
    // Merge is the safe default: only the keys from the file are overwritten, local extras stay. Replace only after confirmation.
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
// Single config writer: only these three user buttons trigger check, apply and restore. The fullscreen info card (overlay-cards.js) proxies only real clicks here and mirrors text, disabled and aria-busy.
// Status as {key, values, tone}. A language change only re-translates and never runs a command again. gameConfigStatusState is var (hoisted, undefined) because onI18nApply can run before this section (TDZ guard).
var gameConfigStatusState;
let gameConfigBusy = false;
function renderGameConfigStatus() {
  if (!gameConfigStatusState) return;
  if (!configStatus) return;
  const { key, values, tone } = gameConfigStatusState;
  let text = key ? I18N.t(key) : "";
  for (const [name, value] of Object.entries(values || {})) {
    const resolved = value && typeof value === "object" ? I18N.t(value.key) : String(value);
    text = text.split(`{${name}}`).join(resolved);
  }
  configStatus.textContent = text;
  configStatus.style.color = tone === "success" ? "var(--state-success)" : tone === "danger" ? "var(--state-danger)" : "";
  if (gameConfigBusy) configStatus.setAttribute("aria-busy", "true");
  else configStatus.removeAttribute("aria-busy");
}
function setGameConfigStatus(key, values = {}, tone = null) {
  gameConfigStatusState = { key, values, tone };
  renderGameConfigStatus();
}
// Locks exactly the three existing buttons together (no parallel writes).
function setGameConfigBusy(busy) {
  gameConfigBusy = busy;
  for (const button of [checkGameConfigBtn, applyBorderlessBtn, restoreConfigBtn]) {
    if (!button) continue;
    button.disabled = busy;
    if (busy) button.setAttribute("aria-busy", "true");
    else button.removeAttribute("aria-busy");
  }
}
// Riot WindowMode: only exactly numeric 0, 1 or 2. null, strings and anything else stay unknown.
function gameWindowModeKey(mode) {
  if (typeof mode !== "number") return "champ.unknown";
  return ({ 0: "settings.windowMode.fullscreen", 1: "settings.windowMode.windowed", 2: "settings.windowMode.borderless" })[mode] || "champ.unknown";
}
const gameConfigFailed = (error) => ({ error: String(error) });
if (configStatus) {
  configStatus.setAttribute("role", "status");
  configStatus.setAttribute("aria-live", "polite");
  setGameConfigStatus(null);
}

if (checkGameConfigBtn && configStatus) {
  checkGameConfigBtn.addEventListener("click", async () => {
    if (gameConfigBusy) return;
    setGameConfigBusy(true);
    setGameConfigStatus("fullscreen.busy");
    try {
      const canFind = await invoke("check_game_config");
      if (canFind === true) {
        const mode = await invoke("get_game_window_mode");
        setGameConfigStatus("fullscreen.configFound", { mode: { key: gameWindowModeKey(mode) } }, "success");
      } else if (canFind === false) {
        setGameConfigStatus("fullscreen.configMissing", {}, "danger");
      } else {
        setGameConfigStatus("fullscreen.failed", gameConfigFailed(canFind), "danger");
      }
    } catch (error) {
      setGameConfigStatus("fullscreen.failed", gameConfigFailed(error), "danger");
    } finally {
      setGameConfigBusy(false);
      renderGameConfigStatus();
    }
  });
}

if (applyBorderlessBtn) {
  applyBorderlessBtn.addEventListener("click", async () => {
    if (gameConfigBusy) return;
    setGameConfigBusy(true);
    setGameConfigStatus("fullscreen.busy");
    try {
      const changed = await invoke("set_borderless_windowed");
      if (changed === true) setGameConfigStatus("fullscreen.applied", {}, "success");
      else if (changed === false) setGameConfigStatus("fullscreen.already", {}, "success");
      else setGameConfigStatus("fullscreen.failed", gameConfigFailed(changed), "danger");
    } catch (error) {
      setGameConfigStatus("fullscreen.failed", gameConfigFailed(error), "danger");
    } finally {
      setGameConfigBusy(false);
      renderGameConfigStatus();
    }
    // Keep the existing hint dialog, with the same localized content as the status.
    alert(configStatus ? configStatus.textContent : "");
  });
}

if (restoreConfigBtn) {
  restoreConfigBtn.addEventListener("click", async () => {
    if (gameConfigBusy) return;
    // Confirmation only from this user action. Cancelling sends nothing.
    if (!confirm(I18N.t("fullscreen.restoreConfirm"))) return;
    setGameConfigBusy(true);
    setGameConfigStatus("fullscreen.busy");
    try {
      await invoke("restore_game_config");
      setGameConfigStatus("fullscreen.restored", {}, "success");
    } catch (error) {
      setGameConfigStatus("fullscreen.failed", gameConfigFailed(error), "danger");
    } finally {
      setGameConfigBusy(false);
      renderGameConfigStatus();
    }
    alert(configStatus ? configStatus.textContent : "");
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
  let modal = document.getElementById("keyboard-help-modal");
  
  if (!modal) {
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
  // The mode chip ALWAYS drives the recommendation scope, even without a loaded champion (scope is set, reload follows on load), and also on the way back to rift. Before, recPos stayed on ARAM or ARENA, and runes and spells never came back.
  lastNoRunes = modeHidesRunes();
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
  // D1: the visible champions overview follows the mode (tier list or hub).
  window.ChampionTrends?.refreshOverview?.();
  // If a fresh reload is running, do not repaint the old lastRec.
  // loadRecommendations renders itself (recSeq guard). Without a reload (for example aram to mayhem, recPos stays ARAM) both surfaces are repainted, so the champs runes (#rec-runes) follow the mode, not only the live panel.
  if (recChampId && !reloadStarted) loadRecommendations(recChampId);
};
if (typeof currentMode === "function" && currentMode() !== "rift") {
  window.onAppModeChange(currentMode());
}
