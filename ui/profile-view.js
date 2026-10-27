// The backend detects the account and reports it through the "summoner" event.

let summonerInfo = null; // last reported own account
// profileView selects what the profile tab shows: "none" (empty hint), "own"
// (own profile) or "foreign" (searched profile). Switching tabs reloads only
// "own" and "none"; a foreign profile stays until the back button or the chip is used.
let profileView = "none"; // "none" | "own" | "foreign"
let profileSession = 0; // bumped on every (re)load; invalidates in-flight fetches
let profileRenderSeq = 0; // also bumped by i18n and sidebar rebuilds; invalidates old subviews
let ownProfileData = null; // cached own profile, used by the back button without refetching
let profileSearchBusy = false; // summoner search in progress; ignore double submits
let displayedProfileData = null;
let displayedProfileForeign = false;
const RECENT_PROFILE_ACCOUNTS_KEY = "profile_recent_accounts_v1";
const PROFILE_CACHE_PREFIX = "profile_cache_v1_";
const OWN_PROFILE_ACCOUNT_KEY = "profile_own_account_v1";
const PROFILE_FAVORITES_KEY = "profile_favorites_v1";
let profileClientConnected = false;
let displayedProfileCached = false;

function ownProfileAccount() {
  try {
    const account = JSON.parse(AppStorage.getItem(OWN_PROFILE_ACCOUNT_KEY) || "null");
    return validPuuid(account?.puuid) ? account : null;
  } catch { return null; }
}

function rememberOwnProfile(data) {
  if (!validPuuid(data?.puuid)) return;
  AppStorage.setItem(OWN_PROFILE_ACCOUNT_KEY, JSON.stringify({
    puuid: data.puuid, gameName: data.gameName, tagLine: data.tagLine,
    profileIconId: data.profileIconId, level: data.level,
  }));
}

function favoriteProfileAccounts() {
  try {
    const rows = JSON.parse(AppStorage.getItem(PROFILE_FAVORITES_KEY) || "[]");
    const seen = new Set();
    return Array.isArray(rows) ? rows.filter((row) => {
      const id = validPuuid(row?.puuid);
      if (!id || seen.has(id)) return false;
      seen.add(id);
      return true;
    }) : [];
  } catch { return []; }
}

function isFavoriteProfile(puuid) {
  return favoriteProfileAccounts().some((row) => row.puuid === puuid);
}

function setProfileFavorite(data, favorite) {
  const puuid = validPuuid(data?.puuid);
  if (!puuid) return;
  const rows = favoriteProfileAccounts().filter((row) => row.puuid !== puuid);
  if (favorite) rows.push({ puuid, gameName: data.gameName, tagLine: data.tagLine, profileIconId: data.profileIconId });
  AppStorage.setItem(PROFILE_FAVORITES_KEY, JSON.stringify(rows));
  for (const host of document.querySelectorAll(".profile-favorites")) populateProfileFavorites(host);
  for (const toggle of document.querySelectorAll(".profile-favorite-toggle")) {
    const active = isFavoriteProfile(toggle.dataset.puuid);
    toggle.setAttribute("aria-pressed", String(active));
    toggle.textContent = I18N.t(active ? "profile.favorite.remove" : "profile.favorite.add");
  }
}

function profileFavoriteButton(data) {
  const button = el("button", "profile-favorite-toggle");
  button.type = "button";
  button.dataset.puuid = data.puuid;
  button.setAttribute("aria-pressed", String(isFavoriteProfile(data.puuid)));
  button.textContent = I18N.t(isFavoriteProfile(data.puuid) ? "profile.favorite.remove" : "profile.favorite.add");
  button.addEventListener("click", () => setProfileFavorite(data, !isFavoriteProfile(data.puuid)));
  return button;
}

function populateProfileFavorites(host) {
  host.textContent = "";
  host.appendChild(el("h3", "profile-favorites-title", I18N.t("profile.favorite.title")));
  const rows = favoriteProfileAccounts();
  if (!rows.length) {
    host.appendChild(el("p", "profile-favorites-empty", I18N.t("profile.favorite.empty")));
    return;
  }
  const list = el("div", "profile-favorites-list");
  for (const account of rows) {
    const item = el("div", "profile-favorite-entry");
    const open = el("button", "profile-favorite-open", profileDisplayName(account));
    open.type = "button";
    open.dataset.puuid = account.puuid;
    open.addEventListener("click", () => openForeignProfile(account.puuid));
    const remove = el("button", "profile-favorite-remove", "×");
    remove.type = "button";
    remove.dataset.puuid = account.puuid;
    remove.setAttribute("aria-label", `${I18N.t("profile.favorite.remove")}: ${profileDisplayName(account)}`);
    remove.addEventListener("click", () => setProfileFavorite(account, false));
    item.append(open, remove);
    list.appendChild(item);
  }
  host.appendChild(list);
}

function profileFavorites() {
  const host = el("section", "profile-favorites");
  populateProfileFavorites(host);
  return host;
}

function restoreOwnProfile() {
  const identity = ownProfileAccount();
  const puuid = validPuuid(summonerInfo?.puuid) || validPuuid(identity?.puuid);
  const data = puuid && (ownProfileData?.puuid === puuid ? ownProfileData : getCachedProfile(puuid));
  if (!data) return false;
  summonerInfo = summonerInfo || identity;
  ownProfileData = data;
  profileView = "own";
  renderProfile(data, false, true);
  return true;
}

function renderProfileWelcome() {
  profileView = "none";
  displayedProfileData = null;
  const body = $("profile-body");
  body.textContent = "";
  body.appendChild(profileFavorites());
  body.appendChild(stateCard("nodata", "profile.welcome.title", "profile.welcome.body"));
  const trigger = el("button");
  const search = renderProfileSearchRow(trigger);
  search.hidden = false;
  populateRecentProfileAccounts(search.querySelector(".profile-recent-accounts"));
  body.appendChild(search);
}
const MAX_RECENT_PROFILE_ACCOUNTS = 12;
const MAX_CACHED_PROFILE_BYTES = 900_000;

function profileDisplayName(d) {
  const gameName = String(d?.gameName || "").trim();
  const tagLine = String(d?.tagLine || "").trim().replace(/^#/, "");
  if (!gameName) return "–";
  return tagLine ? `${gameName} #${tagLine}` : gameName;
}

function cachedProfileKey(puuid) {
  return `${PROFILE_CACHE_PREFIX}${puuid}`;
}

function validPuuid(value) {
  const puuid = String(value || "").trim();
  return puuid.length > 0 && puuid.length <= 128 ? puuid : null;
}

function recentProfileAccounts() {
  try {
    const raw = AppStorage.getItem(RECENT_PROFILE_ACCOUNTS_KEY);
    const accounts = raw ? JSON.parse(raw) : [];
    if (!Array.isArray(accounts)) return [];
    const seen = new Set();
    return accounts.filter((account) => {
      const puuid = validPuuid(account?.puuid);
      if (!puuid || seen.has(puuid)) return false;
      seen.add(puuid);
      return true;
    }).slice(0, MAX_RECENT_PROFILE_ACCOUNTS);
  } catch (error) {
    console.warn("Lokale Accountliste konnte nicht gelesen werden:", error);
    return [];
  }
}

function writeRecentProfileAccounts(accounts) {
  try {
    AppStorage.setItem(RECENT_PROFILE_ACCOUNTS_KEY, JSON.stringify(accounts));
  } catch (error) {
    console.warn("Lokale Accountliste konnte nicht gespeichert werden:", error);
  }
}

// Stores only accounts the user has seen in the local LCU or opened on purpose.
// The PUUID prevents wrong merges after a Riot ID change. The list is LRU-capped
// and drops old snapshots along the way.
function rememberProfileAccount(data, cachedAt = null) {
  const puuid = validPuuid(data?.puuid);
  if (!puuid) return null;
  const now = Date.now();
  const previous = recentProfileAccounts().find((account) => account.puuid === puuid) || {};
  const account = {
    puuid,
    gameName: String(data?.gameName || previous.gameName || "").trim(),
    tagLine: String(data?.tagLine || previous.tagLine || "").trim().replace(/^#/, ""),
    profileIconId: data?.profileIconId ?? previous.profileIconId ?? null,
    lastSeenAt: now,
    cachedAt: cachedAt ?? previous.cachedAt ?? null,
  };
  const accounts = [account, ...recentProfileAccounts().filter((item) => item.puuid !== puuid)];
  const evicted = accounts.slice(MAX_RECENT_PROFILE_ACCOUNTS);
  writeRecentProfileAccounts(accounts.slice(0, MAX_RECENT_PROFILE_ACCOUNTS));
  for (const removed of evicted) {
    // Favorites and the own identity outlive the recents list.
    if (isFavoriteProfile(removed.puuid) || ownProfileAccount()?.puuid === removed.puuid) continue;
    try { AppStorage.removeItem(cachedProfileKey(removed.puuid)); } catch { /* best effort */ }
  }
  return account;
}

function cacheProfile(data) {
  const puuid = validPuuid(data?.puuid);
  if (!puuid) return false;
  const cachedAt = Date.now();
  const snapshot = { ...data, puuid, cachedAt };
  try {
    const serialized = JSON.stringify(snapshot);
    // The SQLite store caps single values. An oversized or corrupt profile stays
    // in the recents list but is not saved partially; it can be reopened live later.
    if (serialized.length > MAX_CACHED_PROFILE_BYTES) {
      console.warn("Profil-Snapshot ist zu groß und wird nicht zwischengespeichert.");
      rememberProfileAccount(data);
      return false;
    }
    AppStorage.setItem(cachedProfileKey(puuid), serialized);
    rememberProfileAccount(data, cachedAt);
    return true;
  } catch (error) {
    console.warn("Profil-Snapshot konnte nicht gespeichert werden:", error);
    rememberProfileAccount(data);
    return false;
  }
}

function getCachedProfile(puuid) {
  try {
    const raw = AppStorage.getItem(cachedProfileKey(puuid));
    const profile = raw ? JSON.parse(raw) : null;
    return validPuuid(profile?.puuid) === puuid ? profile : null;
  } catch (error) {
    console.warn("Profil-Snapshot konnte nicht gelesen werden:", error);
    return null;
  }
}

function forgetProfileAccount(puuid) {
  const valid = validPuuid(puuid);
  if (!valid) return;
  writeRecentProfileAccounts(recentProfileAccounts().filter((account) => account.puuid !== valid));
  try { AppStorage.removeItem(cachedProfileKey(valid)); } catch { /* best effort */ }
}

function formatCachedAt(timestamp) {
  const date = new Date(Number(timestamp));
  if (!Number.isFinite(date.getTime())) return I18N.t("profile.cache.unknownAge");
  try {
    return new Intl.DateTimeFormat(I18N.getLang(), {
      dateStyle: "medium", timeStyle: "short",
    }).format(date);
  } catch {
    return date.toLocaleString();
  }
}

function showCachedProfileNotice(profile) {
  const notice = el("div", "profile-cache-notice");
  notice.setAttribute("role", "status");
  notice.append(
    el("strong", "profile-cache-notice-title", I18N.t("profile.cache.offline")),
    el("span", "profile-cache-notice-copy", replaceTokens(I18N.t("profile.cache.updated"), {
      date: formatCachedAt(profile?.cachedAt),
    }))
  );
  $("profile-body").prepend(notice);
}

// Single source for the event, own, foreign and back paths. The account lives as
// the summoner icon on the rail profile entry; the name is in the profile header.
// The button title carries the name as a tooltip.
function updateProfileChip(d) {
  if (!d) return;
  const icon = $("profile-chip-icon");
  if (!icon) return;
  const setIcon = () => {
    const url = profileIconUrl(d.profileIconId);
    const fallback = profileIconFallbackUrl(d.profileIconId);
    setImgSrc(icon, url, fallback);
  };
  if (LolData.version) setIcon();
  else LolData.loadMeta().then(setIcon).catch(() => {});
  const railBtn = icon.closest(".tab");
  if (railBtn) railBtn.title = profileDisplayName(d);
}

// Profile icon URL on Data Dragon. Needs the loaded patch (LolData.version).
function profileIconUrl(id) {
  const iconId = Number(id);
  return Number.isInteger(iconId) && iconId > 0 && LolData.version
    ? `https://ddragon.leagueoflegends.com/cdn/${LolData.version}/img/profileicon/${iconId}.png`
    : null;
}

// New profile icons can be a patch ahead of Data Dragon. The predictable CDragon
// metadata path is therefore only an image fallback. Identity and icon ID still
// come solely from the local LCU contract.
function profileIconFallbackUrl(id) {
  const iconId = Number(id);
  return Number.isInteger(iconId) && iconId > 0
    ? `https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/${iconId}.jpg`
    : null;
}

function profileIconImage(id, cls, title = "") {
  return imgEl(profileIconUrl(id), cls, title, profileIconFallbackUrl(id));
}

// Profile background chosen by the summoner in the League client.
// backgroundSkinId encodes championId*1000 + skinNum. The splash URL follows the
// Data Dragon scheme on the host already allowed in the CSP img-src. If the ID
// does not resolve to a champion, this returns null and the frontend shows a
// neutral fallback. The file name uses Riot's `id`/slug (MonkeyKing), never the
// localized display name (Wukong).
function profileBackgroundUrl(d) {
  const id = Number(d?.backgroundSkinId);
  if (!Number.isInteger(id) || id <= 0) return null;
  const champId = Math.floor(id / 1000);
  const skinNum = id % 1000;
  const champ = LolData.champById(champId);
  if (!champ) return null;
  return `https://ddragon.leagueoflegends.com/cdn/img/champion/splash/${champ.slug}_${skinNum}.jpg`;
}

// Replaces {key} placeholders in an i18n template. main.js uses this too, through
// the shared classic-script scope.
function replaceTokens(template, values) {
  return Object.entries(values).reduce((out, [key, value]) => out.replaceAll(`{${key}}`, String(value)), template);
}

// Compact, localized number format (250000 becomes "250K" or "250 k" depending on the language).
function fmtCompact(n) {
  const v = Number(n) || 0;
  try {
    return new Intl.NumberFormat(I18N.getLang(), {
      notation: "compact",
      maximumFractionDigits: 1,
    }).format(v);
  } catch {
    return String(v);
  }
}

// Only known queues get a detail label. UNKNOWN stays explicitly unknown.
const QUEUE_KEYS = {
  420: "queue.solo", 440: "queue.flex", 450: "queue.aram",
  400: "queue.normal", 430: "queue.normal", 490: "queue.normal",
  1700: "queue.arena", 900: "queue.urf", 1900: "queue.urf",
};
function queueLabel(m) {
  const context = LolData.normalizeContext(m);
  if (["ARAM", "MAYHEM", "ARENA"].includes(context.mode)) return LolData.modeLabel(context.mode);
  if (context.mode === "UNKNOWN") return LolData.modeLabel(context.mode);
  const key = QUEUE_KEYS[m.queueId];
  return key ? I18N.t(key) : LolData.modeLabel(context.mode);
}

// This file loads before main.js, which declares the shared `listen` binding.
// The two boot-time listeners go through Tauri directly, so an early
// ReferenceError cannot stop the script before the chip handler and the
// match-detail cache are set up.
window.__TAURI__.event.listen("summoner", (e) => {
  const incoming = e.payload;
  if (!validPuuid(incoming?.puuid)) return;
  const changed = summonerInfo?.puuid !== incoming.puuid;
  if (changed) {
    profileSession++;
    ownProfileData = null;
  }
  summonerInfo = incoming;
  profileClientConnected = true;
  rememberOwnProfile(incoming);
  if (changed && profileView === "own") loadOwnProfile();
  // The LCU connect is a local account detection the user triggers. The account
  // shows in recents even if the profile fetch fails later; an offline snapshot
  // is only written after a successful fetch.
  rememberProfileAccount(summonerInfo);
  // A later own-account tick must not overwrite a foreign profile the user opened.
  if (profileView !== "foreign") updateProfileChip(summonerInfo);
  log(`Account erkannt: ${summonerInfo.gameName} #${summonerInfo.tagLine}`);
  // refreshProfileForQuickPick() is already called from main.js.
});

// The backend syncs match history on its own: when the client connects and after
// a game ends (EndOfGame). New matches then update the visible list, but only on
// the own profile. A foreign profile the user is viewing would otherwise jump back
// in the middle of reading.
window.__TAURI__.event.listen("match-history", () => {
  if (profileView !== "own") return;
  const host = $("profile-history");
  if (host) renderHistory(host, ownProfileData?.matches || []);
});

// CDN metadata is optional enrichment. Local LCU and cache data stay readable
// when asset requests fail or are refused. Late assets only update LolData, and
// the next normal render picks them up. A CDN callback never rebuilds the whole
// profile, because that would discard the tab, input and focus.
async function loadProfileMeta() {
  try {
    await LolData.loadMeta();
  } catch (error) {
    console.warn("Profile metadata unavailable", error);
  }
}

// Loads the own profile into the profile tab. The session guard drops a fetch
// that was superseded by a newer load or search.
async function loadOwnProfile() {
  const session = ++profileSession;
  // Show the cached copy right away, even if the client or metadata do not answer.
  const restored = restoreOwnProfile();
  if (!restored) renderProfileSkeleton();
  try {
    void loadProfileMeta();
    const data = await invoke("get_profile");
    if (session !== profileSession) return; // superseded by a newer load or search
    if (!data) {
      if (!restoreOwnProfile()) renderProfileWelcome();
      return;
    }
    // The backend response is the current client account. An older summoner
    // identity must not discard it, or the page would stay in the loading state.
    summonerInfo = data;
    profileClientConnected = true;
    rememberOwnProfile(data);
    ownProfileData = data;
    cacheProfile(data);
    profileView = "own";
    renderProfile(data);

  } catch (err) {
    if (session !== profileSession) return;
    if (!restoreOwnProfile()) renderProfileWelcome();
    log(`Profil: ${err}`);
  }
}

// A disconnect invalidates pending requests, never the confirmed local identity.
function resetProfileTab() {
  profileSession++;
  if (profileView === "foreign" && displayedProfileData) {
    renderProfile(displayedProfileData, true, true);
  } else if (!restoreOwnProfile()) {
    const identity = ownProfileAccount();
    if (identity) summonerInfo = identity;
    renderProfileWelcome();
  }
}

// Clicking the rail profile entry while a foreign profile is open returns to the
// own profile. The tab-router handler runs first and calls switchTab("profile")
// without loading for "foreign", so this branch does the load. That keeps it to
// exactly one get_profile per click.
document.querySelector('.tab[data-tab="profile"]')?.addEventListener("click", () => {
  if (profileView !== "foreign") return;
  profileView = "none";
  if (summonerInfo) updateProfileChip(summonerInfo);
  else if (ownProfileData) updateProfileChip(ownProfileData);
  loadOwnProfile();
});

// Loading state: a stateCard inside .profile-state. stateCard sets role=status and aria-live itself.
function renderProfileSkeleton() {
  const body = $("profile-body");
  body.innerHTML = "";
  const state = el("div", "profile-state");
  state.appendChild(stateCard("loading", "profile.state.loading", "profile.state.loadingBody"));
  body.appendChild(state);
}

// Error state with a retry action. stateCard sets role=alert; the action is the way out.
function renderProfileError(detail) {
  const body = $("profile-body");
  body.innerHTML = "";
  const state = el("div", "profile-state error");
  state.appendChild(stateCard("error", "profile.state.error", "profile.state.errorBody", {
    labelKey: "profile.retry",
    onClick: () => loadOwnProfile(),
  }));
  if (detail) state.appendChild(providerDiagnostic(detail));
  body.appendChild(state);
}

function renderProfileNote(text) {
  const body = $("profile-body");
  body.innerHTML = "";
  body.appendChild(el("div", "profile-note", text));
}

function profileSection(title) {
  const sec = el("div", "profile-section");
  sec.appendChild(el("h3", "profile-section-title", title));
  return sec;
}

// rankCard is defined further down in the overview v2 block. Foreign profiles call it without history.

function masteryCell(m) {
  const cell = el("div", "mastery-cell");
  const champ = LolData.champById(m.championId);
  cell.appendChild(imgEl(LolData.champIconUrl(m.championId), "mastery-icon", champ?.name));
  cell.appendChild(el("span", "mastery-level", `M${m.level ?? 0}`));
  cell.appendChild(el("span", "mastery-points", fmtCompact(m.points)));
  return cell;
}

// Session cache of match details (gameId to backend detail). A match is not fetched again when reopened.
const matchDetailCache = new Map();

// Maps a history match's lane to an i18n label. ARAM, Arena, older games and the
// LCU live list have no position, so the result is empty.
function matchLaneLabel(position) {
  if (!position) return "";
  const map = {
    TOP: "pos.top", JUNGLE: "pos.jungle", MID: "pos.mid",
    ADC: "pos.adc", SUPPORT: "pos.sup", BOTTOM: "pos.adc", UTILITY: "pos.sup",
  };
  const key = map[position] || null;
  return key ? I18N.t(key) : position;
}

// Normalizes the rune contract. The backend sends the full form (keystone, primary,
// secondary, primaryStyle, secondaryStyle, shards; see parse_participant_runes).
// Older or mirrored sources only send the compact legacy form (primaryStyle,
// subStyle, perks = keystone + 3 primary + 2 secondary). Both map to one internal
// form, so every renderer shares the same code.
function normalizeRunes(runes) {
  if (!runes || typeof runes !== "object") return null;
  const arr = (v) => (Array.isArray(v) ? v.map(Number).filter((x) => Number.isInteger(x) && x > 0) : []);
  const primary = arr(runes.primary);
  const secondary = arr(runes.secondary);
  const shards = arr(runes.shards).filter((id) => id >= 5000 && id < 6000);
  let keystone = Number(runes.keystone) || primary[0] || null;
  if (!primary.length && Array.isArray(runes.perks)) {
    // Legacy: perks = [keystone, 3 primary, 2 secondary], split by position as in the backend.
    const perks = arr(runes.perks).filter((id) => !(id >= 5000 && id < 6000));
    keystone = perks[0] ?? null;
    primary.push(...perks.slice(0, 4));
    secondary.push(...perks.slice(4, 6));
  }
  if (keystone == null && !primary.length && !secondary.length && !shards.length) return null;
  return {
    keystone,
    primary,
    secondary,
    shards,
    primaryStyle: Number(runes.primaryStyle) || null,
    secondaryStyle: Number(runes.secondaryStyle) || Number(runes.subStyle) || null,
  };
}

// Rune preview for the match row: keystone icon with an accent ring, next to the
// name and a row of mini icons (3 primary | 2 secondary | 3 shards). The tooltip
// lists every rune name because the minis are too small to read. Without a
// resolved keystone icon (no LolData.runes data), this returns null and the row
// shows only spells and items.
function matchRunesPreview(runes) {
  const r = normalizeRunes(runes);
  if (!r || r.keystone == null) return null;
  const keyName = LolData.runes?.[r.keystone]?.name || "";
  const keyUrl = LolData.runeIconUrl(r.keystone);
  if (!keyUrl) return null;
  const names = keyName ? [keyName] : [];

  const box = el("div", "match-runes");
  box.appendChild(imgEl(keyUrl, "match-rune-key", keyName));
  const copy = el("div", "match-rune-copy");
  if (keyName) copy.appendChild(el("span", "match-rune-name", keyName));
  const minis = el("div", "match-rune-minis");
  for (const id of r.primary.slice(1, 4)) {
    const url = LolData.runeIconUrl(id);
    if (!url) continue;
    const name = LolData.runes?.[id]?.name;
    if (name) names.push(name);
    minis.appendChild(imgEl(url, "match-rune-mini", name));
  }
  if (r.secondary.length) {
    minis.appendChild(el("span", "match-rune-sep"));
    for (const id of r.secondary.slice(0, 2)) {
      const url = LolData.runeIconUrl(id);
      if (!url) continue;
      const name = LolData.runes?.[id]?.name;
      if (name) names.push(name);
      minis.appendChild(imgEl(url, "match-rune-mini sec", name));
    }
  }
  for (const id of r.shards.slice(0, 3)) {
    const url = LolData.runeShardIconUrl(id);
    const label = LolData.SHARDS[id] || `Shard ${id}`;
    names.push(label);
    minis.appendChild(imgEl(url, "match-rune-shard", label));
  }
  copy.appendChild(minis);
  box.appendChild(copy);
  if (names.length) box.title = names.join(" · ");
  return box;
}

// Unknown stays unknown: Number(null), empty strings and negative values are not stats.
// Durations outside 1 min to 3 h carry no rate.
function profileNumber(value) {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null;
}

function profileTimeAgo(timestamp) {
  return profileNumber(timestamp) != null && timestamp > 0 && Number.isFinite(new Date(timestamp).getTime())
    ? timeAgo(timestamp) : "–";
}

function profileKda(m) {
  const values = [m?.kills, m?.deaths, m?.assists].map(profileNumber);
  return values.some((v) => v == null) ? null : (values[0] + values[2]) / Math.max(1, values[1]);
}

function profileAggregateKda(c) {
  if (profileNumber(c.kda) != null) return c.kda;
  const sample = c.kdaGames ?? c.games;
  if (!Number.isInteger(sample) || sample <= 0 || profileKda(c) == null) return null;
  return ((c.kills + c.assists) * sample) / Math.max(1, c.deaths * sample);
}

function profileDurationMinutes(seconds) {
  return profileNumber(seconds) != null && seconds >= 60 && seconds <= 10800 ? seconds / 60 : null;
}

function profileMatchResult(m, context = LolData.normalizeContext(m)) {
  const state = m?.win === true ? "win" : m?.win === false ? "loss" : "unknown";
  const result = I18N.t(state === "win" ? "profile.match.victory" : state === "loss" ? "profile.match.defeat" : "profile.match.unknownResult");
  const placement = context.mode === "ARENA" && Number.isInteger(m?.placement) && m.placement > 0
    ? replaceTokens(I18N.t("profile.match.placement"), { n: m.placement }) : null;
  return { state, label: placement ? placement + " · " + result : result };
}

function matchRow(m) {
  // Wrapper: the row and its lazily built detail panel stack vertically. The
  // win/loss class also tints the left edge of the detail panel.
  const context = LolData.normalizeContext(m);
  const result = profileMatchResult(m, context);
  const entry = el("div", "match-entry " + result.state);
  const row = el("div", "match-row " + result.state);
  // Column order (grid in profile.css): champ, meta, build focus (runes, spells,
  // items), stats, KDA and details. The append order must match the grid tracks.
  const champ = LolData.champById(m.championId);
  // Champion icon with a level badge. Only the local history has the level; the LCU live list does not, so no badge.
  const champBox = el("div", "match-champbox");
  champBox.appendChild(imgEl(LolData.champIconUrl(m.championId), "match-champ", champ?.name));
  if (m.level != null) champBox.appendChild(el("span", "match-level", String(m.level)));
  row.appendChild(champBox);

  const meta = el("div", "match-meta");
  const metaChildren = [
    el("span", "match-queue", queueLabel(m)),
    el("span", "match-result", result.label),
    el("span", "match-time", profileTimeAgo(m.createdAt)),
  ];
  // The lane chip appears only when the history has a position. No empty placeholder, so no layout jump for ARAM or older games.
  if (context.role) metaChildren.push(el("span", "match-lane", matchLaneLabel(context.role)));
  meta.append(...metaChildren);

  // Up to two badges under queue and time, computed locally from the match's own values. Defined in matchBadges().
  const badges = matchBadges(m);
  if (badges.length) {
    const strip = el("div", "match-badges");
    for (const key of badges) {
      const chip = el("span", "match-badge", I18N.t(key));
      chip.dataset.i18n = key;
      strip.appendChild(chip);
    }
    meta.appendChild(strip);
  }
  row.appendChild(meta);

  // Build focus: rune preview, summoner spells and items. Runes come only from
  // the LCU history (new contract); spells and items come only from the local
  // history. The block is omitted when all three are missing.
  const runesPreview = context.runesApplicable ? matchRunesPreview(m.runes) : null;
  const spells = spellNodes(m.spells);
  const items = itemNodes(m.items);
  if (runesPreview || spells.length || items.length) {
    const build = el("div", "match-build");
    if (runesPreview) build.appendChild(runesPreview);
    if (spells.length) {
      const sp = el("div", "match-spells");
      spells.forEach((s) => sp.appendChild(s));
      build.appendChild(sp);
    }
    if (items.length) {
      const it = el("div", "match-items");
      items.forEach((i) => it.appendChild(i));
      build.appendChild(it);
    }
    row.appendChild(build);
  }

  // Stats (CS, gold, duration) sit right-aligned before the KDA. The KDA box is the primary number; stats give the context.
  const stats = el("div", "match-stats");
  // CS with CS/min after it. Without a duration (or at 0), only the raw value is shown; no rate is invented.
  const mins = profileDurationMinutes(m.durationSec);
  const cs = profileNumber(m.cs);
  const gold = profileNumber(m.gold);
  const damage = profileNumber(m.damageDealt);
  const csText = cs == null ? "–" : mins == null ? String(cs) : cs + " (" + (cs / mins).toFixed(1) + " /min)";
  stats.append(
    el("span", "match-stat", csText + " " + I18N.t("profile.cs")),
    el("span", "match-stat", (gold == null ? "–" : fmtCompact(gold)) + " " + I18N.t("profile.gold")),
    el("span", "match-stat", profileNumber(m.durationSec) != null && m.durationSec > 0 && m.durationSec <= 10800 ? fmtTime(m.durationSec) : "–")
  );
  if (mins != null) {
    if (damage != null) stats.appendChild(el("span", "match-stat match-dpm", Math.round(damage / mins) + " " + I18N.t("profile.dpm")));
    if (gold != null) stats.appendChild(el("span", "match-stat match-gpm", Math.round(gold / mins) + " " + I18N.t("profile.gpm")));
  }
  row.appendChild(stats);

  const k = profileNumber(m.kills) ?? "–";
  const d = profileNumber(m.deaths) ?? "–";
  const a = profileNumber(m.assists) ?? "–";
  const kdaBox = el("div", "match-kdabox");
  const kda = el("div", "match-kda");
  kda.append(
    el("span", "kda-k", String(k)),
    el("span", "kda-sep", "/"),
    el("span", "kda-d", String(d)),
    el("span", "kda-sep", "/"),
    el("span", "kda-a", String(a))
  );
  kdaBox.appendChild(kda);
  const ratio = profileKda(m)?.toFixed(2) ?? "–";
  kdaBox.appendChild(el("div", "match-ratio", `${ratio} ${I18N.t("profile.kda")}`));
  row.appendChild(kdaBox);
  entry.appendChild(row);

  // Expandable detail view, possible only with a gameId (backend contract).
  // Without a gameId the row is display-only and has no click affordance.
  if (m.gameId != null) {
    row.classList.add("expandable");
    row.tabIndex = 0;
    row.setAttribute("role", "button");
    row.setAttribute("aria-expanded", "false");
    row.title = I18N.t("profile.detail.expand");
    const caret = el("span", "match-caret");
    caret.append(el("span", "match-chevron", "▾"), document.createTextNode(` ${I18N.t("profile.detail.chip")}`));
    caret.setAttribute("aria-hidden", "true");
    // The caret goes inside the KDA track (last grid track). As its own grid child
    // it would open a sixth column and break the five-column grid.
    kdaBox.appendChild(caret);

    const toggle = () => toggleMatchDetail(entry, row, m);
    row.addEventListener("click", toggle);
    row.addEventListener("keydown", (ev) => {
      if (ev.repeat) return;
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        toggle();
      }
    });
  }
  return entry;
}

// Expands or collapses a match row. The first open builds the panel and loads
// the details. The panel then stays in the DOM and is only shown or hidden, so
// there is no second fetch. The open class goes on both the row and the entry:
// the row carries the hover area, the entry carries the caret rotation
// (`.match-entry.open .match-caret` in profile.css).
function toggleMatchDetail(entry, row, m) {
  const isOpen = row.getAttribute("aria-expanded") === "true";
  if (isOpen) {
    row.setAttribute("aria-expanded", "false");
    row.classList.remove("open");
    entry.classList.remove("open");
    row.title = I18N.t("profile.detail.expand");
    const panel = entry.querySelector(".match-detail");
    if (panel) panel.hidden = true;
    return;
  }
  row.setAttribute("aria-expanded", "true");
  row.classList.add("open");
  entry.classList.add("open");
  row.title = I18N.t("profile.detail.collapse");

  let panel = entry.querySelector(".match-detail");
  if (panel) {
    // Already built. Show it again; this avoids a double fetch.
    panel.hidden = false;
    return;
  }
  panel = el("div", "match-detail");
  panel.id = `match-detail-${m.gameId}`;
  row.setAttribute("aria-controls", panel.id);
  entry.appendChild(panel);

  const cached = matchDetailCache.get(m.gameId);
  if (cached) {
    renderMatchDetail(panel, cached, m);
    return;
  }
  panel.appendChild(el("div", "match-detail-note", I18N.t("profile.detail.loading")));
  loadMatchDetail(panel, m);
}

async function loadMatchDetail(panel, m) {
  try {
    // Rune, spell and champion names for the details. Loaded lazily and deduplicated.
    void loadProfileMeta();
    // LCU first, then the local mirror. Since schema v10, observed runes stay
    // available offline. Older rows with missing runes are a separate data state,
    // not evidence that the mode has no runes.
    let detail = await invoke("get_match_detail", { gameId: m.gameId });
    if (detail == null) {
      detail = await invoke("get_match_details", { gameId: m.gameId }).catch(() => null);
    }
    if (detail == null) {
      panel.innerHTML = "";
      panel.appendChild(el("div", "match-detail-note", I18N.t("profile.detail.notAvailable")));
      return;
    }
    // RAM cap, same approach as timelineCache in main.js: 50 entries, evicted in insertion order.
    // Without it, match details would pile up without limit.
    if (matchDetailCache.size >= 50 && !matchDetailCache.has(m.gameId)) {
      const oldest = matchDetailCache.keys().next().value;
      if (oldest !== undefined) matchDetailCache.delete(oldest);
    }
    matchDetailCache.set(m.gameId, detail);
    // The panel may have been discarded during the fetches. A match-history
    // refresh rebuilds the list, and a profile reload empties #profile-body.
    // Without this guard, renderMatchDetail would fire the follow-up fetches
    // (get_match_timeline plus the V5 timeline, which uses the Riot rate budget)
    // and build DOM nobody can see. The cache write stays above the guard on
    // purpose, so reopening the match hits the cache.
    if (!panel.isConnected) return;
    renderMatchDetail(panel, detail, m);
  } catch (err) {
    panel.innerHTML = "";
    panel.append(
      stateCard("error", "profile.detail.failed", "profile.detail.notAvailable"),
      providerDiagnostic(err)
    );
    console.warn("Match detail request failed", err);
  }
}

// Fills the detail panel in two columns:
//   .md-main  = the player's own rune board (all options, chosen ones marked),
//               with the skill panel (max priority and the 18-level grid) below it,
//   .md-side  = the actual teams and subteams, with a loadout mini per player.
//               The champion icon expands the compact rune strip (pd-*), and the
//               name opens the foreign profile.
// Any field may be missing, so render defensively and never throw.
function renderMatchDetail(panel, detail, m) {
  panel.innerHTML = "";
  const parts = Array.isArray(detail.participants) ? detail.participants : [];
  if (!parts.length) {
    panel.appendChild(el("div", "match-detail-note", I18N.t("profile.match.noDetail")));
    return;
  }
  const me = findSelfParticipant(parts, m);
  // Open state of the player details. Only one player per panel is expanded at a
  // time. The closure lives as long as the panel DOM.
  const openState = { entry: null, btn: null };

  const context = LolData.normalizeContext({ ...m, ...detail });
  const main = el("div", "md-main");
  if (context.runesApplicable) {
    const board = mdRuneBoardV2(me?.runes);
    if (board) main.appendChild(board);
    else main.appendChild(stateCard("nodata", "profile.match.runes", "profile.match.runesMissing"));
  }
  panel.classList.toggle("no-runes", !context.runesApplicable);
  appendSkillPanel(main, m, me);
  appendGoldPanel(main, m, me);

  panel.append(main, mdSideTeams(parts, me, m.gameId, openState, context));
}

// Client-style rune board (classes md-tree, md-ks, md-well, md-shard). Each slot
// row lists ALL options. Chosen ones get the .on glow and the rest are dimmed.
// Primary tree on the left (tree row, keystone row, 3 well rows). Secondary tree
// on the right, without the primary tree in its tree row, plus the stat shard
// board. Without runesReforged trees, fall back to compact rows of chosen runes only.
function mdRuneBoardV2(runes) {
  const r = normalizeRunes(runes);
  if (!r || (r.keystone == null && !r.primary.length && !r.secondary.length)) return null;
  const trees = Array.isArray(LolData.runeTrees) ? LolData.runeTrees : [];
  const primTreeId = r.primaryStyle ?? LolData.runes?.[r.keystone]?.tree ?? null;
  const secTreeId = r.secondaryStyle ?? LolData.runes?.[r.secondary[0]]?.tree ?? null;

  const board = el("div", "md-rune-board");
  board.setAttribute("role", "img");
  const names = [r.keystone, ...r.primary.slice(1), ...r.secondary]
    .map((id) => LolData.runes?.[id]?.name)
    .filter(Boolean);
  const shardNames = r.shards.map((id) => LolData.SHARDS[id]).filter(Boolean);
  board.setAttribute(
    "aria-label",
    `${I18N.t("profile.match.runes")}: ${names.join(" · ") || "–"}${shardNames.length ? ` · ${shardNames.join(", ")}` : ""}`
  );

  const rowline = (cls) => el("div", `md-rune-rowline${cls ? " " + cls : ""}`);
  const optionImg = (id, cls, on) => {
    const choice = el("span", "md-rune-option" + (on ? " is-selected" : ""));
    choice.appendChild(imgEl(
      LolData.runeIconUrl(id),
      cls + (on ? " on" : ""),
      LolData.runes?.[id]?.name
    ));
    if (on) {
      const mark = el("span", "rune-selected-mark", "✓");
      mark.setAttribute("aria-hidden", "true");
      choice.appendChild(mark);
    }
    return choice;
  };

  const primCol = el("div", "md-rune-col");
  const secCol = el("div", "md-rune-col");
  const primTree = trees.find((t) => t.id === primTreeId) || null;
  const secTree = trees.find((t) => t.id === secTreeId) || null;

  if (trees.length && (primTree || secTree)) {
    // Tree row on the left: all trees, with the active one marked.
    const pTrees = rowline("trees");
    for (const t of trees) {
      pTrees.appendChild(imgEl(LolData.runeIconUrl(t.id), "md-tree" + (t.id === primTreeId ? " on" : ""), t.name));
    }
    primCol.appendChild(pTrees);
    if (primTree) {
      (primTree.slots || []).forEach((slot, i) => {
        const row = rowline(i === 0 ? "keys" : "wells");
        for (const opt of slot.runes || []) {
          const on = i === 0 ? opt.id === r.keystone : r.primary.includes(opt.id);
          row.appendChild(optionImg(opt.id, i === 0 ? "md-ks" : "md-well", on));
        }
        primCol.appendChild(row);
      });
    } else if (r.keystone != null) {
      const row = rowline("keys");
      row.appendChild(optionImg(r.keystone, "md-ks", true));
      primCol.appendChild(row);
    }

    // Tree row on the right, without the primary tree (design matchTreeRow).
    const sTrees = rowline("trees");
    for (const t of trees.filter((t) => t.id !== primTreeId)) {
      sTrees.appendChild(imgEl(LolData.runeIconUrl(t.id), "md-tree" + (t.id === secTreeId ? " on" : ""), t.name));
    }
    secCol.appendChild(sTrees);
    if (secTree) {
      (secTree.slots || []).slice(1).forEach((slot) => {
        const row = rowline("wells");
        for (const opt of slot.runes || []) {
          row.appendChild(optionImg(opt.id, "md-well", r.secondary.includes(opt.id)));
        }
        secCol.appendChild(row);
      });
    } else if (r.secondary.length) {
      const row = rowline("wells");
      r.secondary.forEach((id) => row.appendChild(optionImg(id, "md-well", true)));
      secCol.appendChild(row);
    }
  } else {
    // No tree metadata: compact rows of chosen runes only.
    if (r.keystone != null) {
      const row = rowline("keys");
      row.appendChild(optionImg(r.keystone, "md-ks", true));
      primCol.appendChild(row);
    }
    if (r.primary.length > 1) {
      const row = rowline("wells");
      r.primary.slice(1).forEach((id) => row.appendChild(optionImg(id, "md-well", true)));
      primCol.appendChild(row);
    }
    if (r.secondary.length) {
      const row = rowline("wells");
      r.secondary.forEach((id) => row.appendChild(optionImg(id, "md-well", true)));
      secCol.appendChild(row);
    }
  }

  // Stat shard board below the secondary tree: every option in each row.
  if (r.shards.length) {
    const shards = el("div", "md-rune-shards");
    LolData.SHARD_ROWS.forEach((rowIds, rowIndex) => {
      const row = rowline("");
      for (const id of rowIds) {
        const on = Number(r.shards[rowIndex]) === id;
        const url = LolData.runeShardIconUrl(id);
        const label = LolData.SHARDS[id] || `Shard ${id}`;
        const choice = el("span", "md-rune-option" + (on ? " is-selected" : ""));
        if (url) choice.appendChild(imgEl(url, "md-shard" + (on ? " on" : ""), label));
        else choice.appendChild(el("span", "shard-dot" + (on ? " on" : ""), label));
        if (on) {
          const mark = el("span", "rune-selected-mark", "✓");
          mark.setAttribute("aria-hidden", "true");
          choice.appendChild(mark);
        }
        row.appendChild(choice);
      }
      if (row.childElementCount) shards.appendChild(row);
    });
    if (shards.childElementCount) secCol.appendChild(shards);
  }

  if (primCol.childElementCount) board.appendChild(primCol);
  if (secCol.childElementCount) board.appendChild(secCol);
  return board.childElementCount ? board : null;
}

// The stat shard rows live in LolData.SHARD_ROWS, so match details and the
// recommendation board show the same 3x3 options.

// Maps slot 1-4 to its skill letter (timeline contract). Defined here instead of
// sharing SKILL_SLOT from main.js: a top-level const is a global lexical binding,
// so a local name avoids any ordering or redeclaration trap.
const PART_SKILL_SLOT = { 1: "Q", 2: "W", 3: "E", 4: "R" };

// Ability tile: the real championFull image as an <img> (with the central retry),
// plus the visible letter as a permanent fallback and key hint.
function mdAbilityTile(champ, key, small) {
  const tile = el("span", "md-abil" + (small ? " sm" : ""));
  tile.style.setProperty("--ac", `var(--sk-${key.toLowerCase()})`);
  const url = LolData.abilityIconUrl(champ, key);
  if (url) tile.appendChild(imgEl(url, "md-abil-image", key));
  tile.title = key;
  tile.appendChild(el("b", "", key));
  return tile;
}

// Inserts the skill panel and fills it asynchronously. It shows max priority as a
// tile chain, a subtitle with the actual R levels, and the 18-level grid on the
// right. Priority is the order of skill points spent, with ties going to the skill
// picked first. It comes from the match timeline, not a provider statistic.
// Without timeline data the panel is removed.
function appendSkillPanel(host, m, me) {
  if (m.gameId == null || me?.participantId == null) return;
  const panel = el("div", "md-skill-panel");
  panel.appendChild(el("div", "match-detail-note", I18N.t("profile.detail.loading")));
  host.appendChild(panel);
  loadTimeline(m.gameId)
    .then((tl) => {
      if (!panel.isConnected) return;
      const skills = tl?.participants?.[String(me.participantId)]?.skills;
      const list = Array.isArray(skills) ? [...skills].sort((a, b) => (a.t ?? 0) - (b.t ?? 0)) : [];
      const raw = list.map((s) => PART_SKILL_SLOT[s.slot]).filter(Boolean);
      if (!raw.length) {
        panel.remove();
        return;
      }
      panel.textContent = "";

      const counts = { Q: 0, W: 0, E: 0 };
      const firstAt = {};
      raw.forEach((k, i) => {
        if (k !== "R") counts[k] = (counts[k] || 0) + 1;
        if (firstAt[k] == null) firstAt[k] = i;
      });
      const prio = ["Q", "W", "E"]
        .filter((k) => counts[k] > 0)
        .sort((a, b) => counts[b] - counts[a] || firstAt[a] - firstAt[b]);
      const rLevels = raw
        .map((k, i) => (k === "R" ? i + 1 : null))
        .filter(Boolean)
        .slice(0, 3);
      const champ = LolData.champById(me.championId);

      const lead = el("div", "md-skill-lead");
      const title = el("div", "md-skill-title", I18N.t("profile.match.skillOrder"));
      title.dataset.i18n = "profile.match.skillOrder";
      lead.appendChild(title);
      if (rLevels.length) {
        lead.appendChild(el("div", "md-skill-sub",
          replaceTokens(I18N.t("profile.skill.sub"), { levels: rLevels.join(" / ") })));
      }
      const prioRow = el("div", "md-skill-prio");
      prioRow.setAttribute("aria-hidden", "true"); // duplicates the grid label
      prio.forEach((k, i) => {
        prioRow.appendChild(mdAbilityTile(champ, k, false));
        if (i < prio.length - 1) prioRow.appendChild(el("span", "md-skill-arrow", "›"));
      });
      if (prioRow.childElementCount) lead.appendChild(prioRow);
      panel.appendChild(lead);

      const order = fullSkillOrder(raw, prio);
      const grid = el("div", "md-skill-grid");
      grid.setAttribute("role", "img");
      grid.setAttribute(
        "aria-label",
        `${I18N.t("profile.match.skillOrder")}: ${prio.join(" › ") || "–"}${rLevels.length ? ` · R ${rLevels.join(" / ")}` : ""}`
      );
      grid.appendChild(el("span"));
      for (let lvl = 1; lvl <= 18; lvl++) grid.appendChild(el("span", "lv", String(lvl)));
      for (const key of ["Q", "W", "E", "R"]) {
        grid.appendChild(mdAbilityTile(champ, key, true));
        for (let lvl = 0; lvl < 18; lvl++) {
          const taken = order[lvl] === key;
          grid.appendChild(el("span", `md-skill-cell${taken ? ` on sk-${key}` : ""}`, taken ? key : ""));
        }
      }
      panel.appendChild(grid);
    })
    .catch(() => {
      if (panel.isConnected) panel.remove();
    });
}

// Gold curve panel, built from the Riot V5 timeline. An SVG line chart of the
// player's gold over time, with kill markers. Hand-drawn like perfChartV2, with
// no Chart.js dependency. It appears only with V5 data. Without a Riot key or
// backfill there are no gold frames, and the panel is omitted entirely.
function appendGoldPanel(host, m, me) {
  if (m.gameId == null || me?.participantId == null) return;
  const gameId = m.gameId;
  const pid = String(me.participantId);
  const render = (tl) => {
    const gold = tl?.participants?.[pid]?.gold;
    if (!Array.isArray(gold) || gold.length < 2 || !host.isConnected) return;
    // Dedup guard: reopening the same match detail (a matchDetailCache hit), or a
    // loadTimelineV5 that resolves late, must not add a second curve to the same
    // md-main. If a gold panel already exists, keep it. The append is idempotent
    // and does not rely on today's single-call paths.
    if (host.querySelector(".md-gold-panel")) return;
    const events = tl.participants[pid].events || [];

    const W = 600, H = 110;
    const tmax = Math.max(1, ...gold.map((p) => p.t || 0));
    const gmax = Math.max(1, ...gold.map((p) => p.g || 0));
    const x = (t) => (6 + ((t / tmax) * (W - 12))).toFixed(1);
    const y = (g) => (H - 6 - (g / gmax) * (H - 14)).toFixed(1);

    const panel = el("div", "md-gold-panel");
    const title = el("div", "md-skill-title", I18N.t("profile.match.goldCurve"));
    title.dataset.i18n = "profile.match.goldCurve";
    panel.appendChild(title);

    const shapes = [
      { tag: "line", attrs: { x1: "0", y1: "2", x2: String(W), y2: "2", stroke: "var(--line)", "stroke-width": "1" } },
      { tag: "line", attrs: { x1: "0", y1: String(H - 2), x2: String(W), y2: String(H - 2), stroke: "var(--line)", "stroke-width": "1" } },
      { tag: "polyline", attrs: {
        points: gold.map((p) => `${x(p.t)},${y(p.g)}`).join(" "),
        fill: "none", stroke: "var(--gold)", "stroke-width": "2.5",
        "stroke-linecap": "round", "stroke-linejoin": "round",
      } },
    ];
    // Kill markers: circles on the curve at the event time, with gold interpolated.
    for (const event of events) {
      if (event?.type !== "kill" || event.victimId == null) continue;
      const t = event.t || 0;
      const g = goldAt(gold, t);
      if (g == null) continue;
      shapes.push({ tag: "circle", attrs: {
        cx: x(t), cy: y(g), r: "3.5",
        fill: "var(--state-success)", stroke: "var(--bg)", "stroke-width": "1.5",
      } });
    }
    const svg = svgEl(`0 0 ${W} ${H}`, shapes, "md-gold-svg");
    svg.removeAttribute("aria-hidden");
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", `${I18N.t("profile.match.goldCurve")}: ${gold.length} ${I18N.t("profile.match.goldPoints")}`);
    panel.appendChild(svg);

    const labels = el("div", "md-gold-labels");
    labels.appendChild(el("span", "", fmtMinutes(tmax)));
    labels.appendChild(el("span", "", fmtCompact(gmax)));
    panel.appendChild(labels);
    host.appendChild(panel);
  };
  loadTimelineV5(gameId).then(render);
}

// Interpolates the gold value at time t from the curve. Frames are on a one-minute
// grid and kills fall between them. Returns null before the first frame.
function goldAt(gold, t) {
  let prev = null;
  for (const point of gold) {
    if ((point.t || 0) === t) return point.g;
    if ((point.t || 0) > t) {
      if (!prev) return null;
      const span = point.t - prev.t || 1;
      const frac = (t - prev.t) / span;
      return Math.round(prev.g + frac * ((point.g || 0) - prev.g));
    }
    prev = point;
  }
  return null;
}

function fmtMinutes(seconds) {
  const mins = Math.round(seconds / 60);
  return `${mins} min`;
}

// Older formats have different team counts. Arena uses only populated subteam IDs,
// never the two LCU transport teams as if they were a duo.
function mdSideTeams(parts, me, gameId, openState, context) {
  const side = el("div", "md-side");
  const arena = context.mode === "ARENA";
  const groupId = (p) => {
    const id = arena ? p?.subteamId : p?.teamId;
    return Number.isInteger(id) && id > 0 ? id : null;
  };
  const myTeam = groupId(me);
  const teams = new Map();
  for (const p of parts) {
    const id = groupId(p);
    if (!teams.has(id)) teams.set(id, []);
    teams.get(id).push(p);
  }
  const order = [...teams.keys()].sort((a, b) => {
    if (myTeam != null) {
      if (a === myTeam) return -1;
      if (b === myTeam) return 1;
    }
    if (a == null) return 1;
    if (b == null) return -1;
    return a - b;
  });
  for (const id of order) {
    const players = teams.get(id);
    const mine = id != null && id === myTeam;
    const team = el("div", "md-team");
    if (id != null) team.dataset.teamId = String(id);
    else team.dataset.unknownTeam = "true";
    const head = el("div", "md-team-head");
    const label = id == null ? I18N.t("profile.match.unknownTeam")
      : mine ? I18N.t("profile.match.yourTeam")
      : !arena && myTeam != null && teams.size === 2 && !teams.has(null) ? I18N.t("profile.match.enemyTeam")
      : replaceTokens(I18N.t("profile.detail.team"), { n: id });
    head.appendChild(el("span", "md-team-name" + (mine ? " mine" : ""), label));
    if (id != null && (arena || mine || myTeam == null)) {
      const wins = players.map((p) => p.win);
      const win = wins.every((v) => v === true) ? true : wins.every((v) => v === false) ? false : null;
      const placements = players.map((p) => p.placement);
      const placement = placements.every((v) => Number.isInteger(v) && v > 0 && v === placements[0]) ? placements[0] : null;
      const result = profileMatchResult({ win, placement }, context);
      head.appendChild(el("span", "md-team-result result " + result.state, result.label));
    }
    team.appendChild(head);
    const list = el("div");
    list.setAttribute("role", "list");
    for (const p of players) list.appendChild(mdPlayerEntry(p, p === me, gameId, openState, context));
    team.appendChild(list);
    side.appendChild(team);
  }
  return side;
}

// Loadout minis for a player row: keystone and secondary icon | 2 spells | every
// filled historical item slot. The secondary icon prefers the first secondary rune,
// otherwise the tree icon from secondaryStyle. Without data the block is omitted.
function mdPlayerLoadout(p, context) {
  const box = el("span", "md-player-loadout");
  box.setAttribute("aria-label", I18N.t("profile.loadout.aria"));
  const runes = context?.runesApplicable ? normalizeRunes(p.runes) : null;
  if (runes?.keystone != null) {
    const keyUrl = LolData.runeIconUrl(runes.keystone);
    if (keyUrl) box.appendChild(imgEl(keyUrl, "lo-key", LolData.runes?.[runes.keystone]?.name));
    const secId = runes.secondary[0] ?? runes.secondaryStyle;
    const secUrl = secId != null ? LolData.runeIconUrl(secId) : null;
    if (secUrl) {
      const img = imgEl(secUrl, "lo-rune", LolData.runes?.[secId]?.name);
      img.alt = ""; // decorative, next to the keystone
      box.appendChild(img);
    }
  }
  const spells = (Array.isArray(p.spells) ? p.spells : []).slice(0, 2);
  const spellImgs = spells
    .map((id) => (id != null && LolData.spellIconUrl(id))
      ? imgEl(LolData.spellIconUrl(id), "lo-spell", LolData.spells?.[id]?.name)
      : null)
    .filter(Boolean);
  if (spellImgs.length && box.childElementCount) box.appendChild(sepEl("lo-sep"));
  spellImgs.forEach((s) => box.appendChild(s));
  const items = (Array.isArray(p.items) ? p.items : []).filter((id) => Number.isInteger(id) && id > 0);
  const itemImgs = items
    .map((id) => LolData.itemIconUrl(id)
      ? imgEl(LolData.itemIconUrl(id), "lo-item", LolData.items?.[id]?.name)
      : null)
    .filter(Boolean);
  if (itemImgs.length && box.childElementCount) box.appendChild(sepEl("lo-sep"));
  itemImgs.forEach((i) => box.appendChild(i));
  return box.childElementCount ? box : null;
}

function sepEl(cls) {
  const sep = el("span", cls);
  sep.setAttribute("aria-hidden", "true");
  return sep;
}

// One player row: champ icon (button that opens the pd strip) | name (button that
// opens the foreign profile; "You" for yourself) | loadout minis | KDA | damage.
// The legacy classes md-champbtn and detail-part stay for the existing test and
// contract scans.
function mdPlayerEntry(p, isMe, gameId, openState, context) {
  const entry = el("div", "md-player-wrap");
  entry.setAttribute("role", "listitem");
  const row = el("div", "md-player detail-part" + (isMe ? " me" : ""));
  const champ = LolData.champById(p.championId);
  const displayName = p.name || champ?.name || "–";

  const champImg = imgEl(LolData.champIconUrl(p.championId), "md-champ", champ?.name);
  if (gameId != null && p.participantId != null) {
    const champBtn = el("button", "md-player-icon-btn md-champbtn");
    champBtn.type = "button";
    champBtn.setAttribute("aria-expanded", "false");
    const label = I18N.t("profile.detail.expandParticipant");
    champBtn.title = label;
    champBtn.setAttribute("aria-label", `${label}: ${displayName}`);
    const panelId = `md-player-detail-${gameId}-${p.participantId}`;
    champBtn.setAttribute("aria-controls", panelId);
    champBtn.appendChild(champImg);
    champBtn.addEventListener("click", () => mdTogglePlayerDetail(entry, champBtn, p, gameId, openState, context));
    row.appendChild(champBtn);
  } else {
    row.appendChild(champImg);
  }

  const copy = el("span", "md-player-copy");
  if (isMe) {
    copy.appendChild(el("span", "md-player-name", I18N.t("profile.match.you")));
  } else if (p.puuid) {
    const nameBtn = el("button", "md-player-name-btn detail-part-link", displayName);
    nameBtn.type = "button";
    const label = I18N.t("profile.detail.openProfile");
    nameBtn.title = label;
    nameBtn.setAttribute("aria-label", `${label}: ${displayName}`);
    nameBtn.addEventListener("click", () => openForeignProfile(p.puuid));
    copy.appendChild(nameBtn);
  } else {
    copy.appendChild(el("span", "md-player-name", displayName));
  }
  copy.appendChild(el("span", "md-player-sub", champ?.name || ""));
  if (context.mode === "ARENA" && Number.isInteger(p.placement) && p.placement > 0) {
    copy.appendChild(el("span", "md-player-placement", replaceTokens(I18N.t("profile.match.placement"), { n: p.placement })));
  }
  row.appendChild(copy);

  const loadout = mdPlayerLoadout(p, context);
  if (loadout) row.appendChild(loadout);

  row.appendChild(el("span", "md-player-kda",
    `${profileNumber(p.kills) ?? "–"}/${profileNumber(p.deaths) ?? "–"}/${profileNumber(p.assists) ?? "–"}`));
  const dmg = el("span", "md-player-dmg", profileNumber(p.damageDealt) == null ? "–" : fmtCompact(p.damageDealt));
  dmg.title = I18N.t("profile.match.damage");
  row.appendChild(dmg);

  entry.appendChild(row);
  return entry;
}

// Expands or collapses a player's detail strip. Only one player per match panel
// is open at a time (openState). Each match keeps its own state.
function mdTogglePlayerDetail(entry, btn, p, gameId, openState, context) {
  const isOpen = btn.getAttribute("aria-expanded") === "true";
  if (isOpen) {
    btn.setAttribute("aria-expanded", "false");
    const panel = entry.querySelector(".md-player-detail");
    if (panel) panel.hidden = true;
    if (openState.entry === entry) {
      openState.entry = null;
      openState.btn = null;
    }
    return;
  }
  // Collapse the previously opened player. Only one can be open per panel.
  if (openState.btn && openState.btn !== btn && openState.entry) {
    openState.btn.setAttribute("aria-expanded", "false");
    const prev = openState.entry.querySelector(".md-player-detail");
    if (prev) prev.hidden = true;
  }
  btn.setAttribute("aria-expanded", "true");
  openState.entry = entry;
  openState.btn = btn;
  let panel = entry.querySelector(".md-player-detail");
  if (panel) {
    panel.hidden = false; // already built; show it again
    return;
  }
  panel = mdPlayerDetailStrip(p, context);
  panel.id = `md-player-detail-${gameId}-${p.participantId ?? "x"}`;
  entry.appendChild(panel);
}

// Expanded rune strip: keystone, remaining runes, shards. Spells and items appear
// only in the player row.
function mdPlayerDetailStrip(p, context) {
  const strip = el("div", "md-player-detail");
  // The champion is already in the row header, so this strip shows details only.
  const runes = context?.runesApplicable ? normalizeRunes(p.runes) : null;
  if (runes?.keystone != null) {
    const keyUrl = LolData.runeIconUrl(runes.keystone);
    if (keyUrl) strip.appendChild(imgEl(keyUrl, "pd-key", LolData.runes?.[runes.keystone]?.name));
    for (const id of [...runes.primary.slice(1), ...runes.secondary]) {
      const url = LolData.runeIconUrl(id);
      if (url) strip.appendChild(imgEl(url, "pd-rune", LolData.runes?.[id]?.name));
    }
    if (runes.shards.length) {
      strip.appendChild(sepEl("pd-sep"));
      for (const id of runes.shards.slice(0, 3)) {
        const url = LolData.runeShardIconUrl(id);
        const label = LolData.SHARDS[id] || `Shard ${id}`;
        if (url) strip.appendChild(imgEl(url, "pd-shard", label));
      }
    }
  }
  if (context?.runesApplicable && !runes) {
    strip.prepend(el("span", "pd-missing", I18N.t("profile.match.runesMissing")));
  }
  if (!strip.childElementCount) strip.appendChild(el("span", "pd-missing", I18N.t("profile.match.noDetail")));
  return strip;
}

// The displayed account is not necessarily the logged-in account. PUUID and
// participantId outrank names. The champion fallback applies only when unambiguous.
function findSelfParticipant(parts, m) {
  const account = typeof displayedProfileData === "object" ? displayedProfileData : null;
  const puuid = m.puuid || account?.puuid;
  if (puuid) {
    const byId = parts.find((p) => p.puuid === puuid);
    if (byId) return byId;
  }
  if (m.participantId != null) {
    const byParticipant = parts.find((p) => p.participantId === m.participantId);
    if (byParticipant && (!puuid || !byParticipant.puuid || byParticipant.puuid === puuid)) return byParticipant;
  }
  if (account?.gameName && account?.tagLine) {
    const norm = (s) => String(s || "").replace(/\s+/g, "").toLowerCase();
    const riotId = norm(account.gameName + "#" + account.tagLine);
    const byName = parts.filter((p) => (!puuid || !p.puuid || p.puuid === puuid) && norm(p.name) === riotId);
    if (byName.length === 1) return byName[0];
  }
  if (puuid && parts.some((p) => p.puuid)) return null;
  const candidates = parts.filter((p) => m.championId != null && p.championId === m.championId);
  return candidates.length === 1 ? candidates[0] : null;
}

// Spell and item icon chains used by the match rows and player minis. Runes go
// through normalizeRunes, matchRunesPreview and mdRuneBoardV2.
function spellNodes(spells) {
  const out = [];
  for (const id of spells || []) {
    if (id == null) continue;
    const url = LolData.spellIconUrl(id);
    if (url) out.push(imgEl(url, "detail-spell", LolData.spells?.[id]?.name));
  }
  return out;
}

// Items in slot order; empty slots (0) are skipped. itemIconUrl needs only the
// patch, not the full item DB. Names may be empty, which leaves alt empty.
function itemNodes(items) {
  const out = [];
  for (const id of items || []) {
    if (!id) continue;
    const url = LolData.itemIconUrl(id);
    if (url) out.push(imgEl(url, "detail-item", LolData.items?.[id]?.name));
  }
  return out;
}

// Clicking your own name shows a compact search bar. A hit (search_summoner, then
// openForeignProfile) renders the foreign profile in the same tab. A back button
// restores the cached own profile.

// The search bar, hidden at first: input, button and note line. nameLine is passed
// on so Escape can close the bar and restore focus.
function renderProfileSearchRow(nameLine) {
  const row = el("div", "profile-search");
  row.id = "profile-search-row";
  row.hidden = true;

  const bar = el("div", "profile-search-bar");
  const input = el("input", "profile-search-input");
  input.type = "text";
  input.placeholder = I18N.t("profile.search.placeholder");
  input.setAttribute("aria-label", I18N.t("profile.search.placeholder"));
  input.autocomplete = "off";
  input.spellcheck = false;
  const btn = el("button", "profile-search-go", I18N.t("profile.search.go"));
  btn.type = "button";
  bar.append(input, btn);
  row.appendChild(bar);

  // Inline note (not found, unavailable, loading) below the bar.
  const note = el("div", "profile-search-note");
  note.setAttribute("role", "status"); // screen readers announce loading and error changes
  note.setAttribute("aria-live", "polite");
  note.hidden = true;
  row.appendChild(note);

  // Recently seen or deliberately opened accounts. They are not Riot login switches.
  // With the LCU running they reload fresh; otherwise they fall back to the local
  // snapshot, which is marked as such.
  const accounts = el("div", "profile-recent-accounts");
  accounts.setAttribute("aria-label", I18N.t("profile.recent.title"));
  row.appendChild(accounts);

  const submit = () => submitProfileSearch(input, note);
  btn.addEventListener("click", submit);
  input.addEventListener("keydown", (ev) => {
    if (ev.repeat) return;
    if (ev.key === "Escape") {
      // Close only the search bar, without passing Escape on to parent handlers.
      // The profile tab stays visible.
      ev.stopPropagation();
      closeProfileSearch(nameLine, row);
    } else if (ev.key === "Enter") {
      ev.preventDefault();
      submit();
    }
  });

  return row;
}

function populateRecentProfileAccounts(container) {
  container.innerHTML = "";
  const accounts = recentProfileAccounts();
  if (!accounts.length) return;

  container.appendChild(el("div", "profile-recent-title", I18N.t("profile.recent.title")));
  const list = el("div", "profile-recent-list");
  for (const account of accounts) {
    const item = el("div", "profile-recent-account");
    const open = el("button", "profile-recent-open");
    open.type = "button";
    const name = profileDisplayName(account);
    open.setAttribute("aria-label", replaceTokens(I18N.t("profile.recent.open"), { name }));
    const iconUrl = profileIconUrl(account.profileIconId);
    if (iconUrl || profileIconFallbackUrl(account.profileIconId)) {
      open.appendChild(profileIconImage(account.profileIconId, "profile-recent-icon"));
    }
    const copy = el("span", "profile-recent-copy");
    copy.appendChild(el("span", "profile-recent-name", name));
    copy.appendChild(el(
      "span",
      "profile-recent-meta",
      account.cachedAt
        ? replaceTokens(I18N.t("profile.recent.cached"), { date: formatCachedAt(account.cachedAt) })
        : I18N.t("profile.recent.noSnapshot")
    ));
    open.appendChild(copy);
    open.addEventListener("click", () => openForeignProfile(account.puuid));
    item.appendChild(open);

    const forget = el("button", "profile-recent-forget", "×");
    forget.type = "button";
    forget.title = I18N.t("profile.recent.forget");
    forget.setAttribute("aria-label", replaceTokens(I18N.t("profile.recent.forgetNamed"), { name }));
    forget.addEventListener("click", () => {
      forgetProfileAccount(account.puuid);
      populateRecentProfileAccounts(container);
    });
    item.appendChild(forget);
    list.appendChild(item);
  }
  container.appendChild(list);
}

// Toggles the search bar. The trigger is the player's own name line.
function toggleProfileSearch(nameLine, searchRow) {
  if (nameLine.getAttribute("aria-expanded") === "true") {
    closeProfileSearch(nameLine, searchRow);
    return;
  }
  nameLine.setAttribute("aria-expanded", "true");
  searchRow.hidden = false;
  const accounts = searchRow.querySelector(".profile-recent-accounts");
  if (accounts) populateRecentProfileAccounts(accounts);
  searchRow.querySelector(".profile-search-input")?.focus();
}

function closeProfileSearch(nameLine, searchRow) {
  nameLine.setAttribute("aria-expanded", "false");
  searchRow.hidden = true;
  if (nameLine.isConnected) nameLine.focus(); // Return focus to the name line
}

// Loads another player's profile into the profile tab, from the search or a click on a match participant.
// profileView is set to "foreign" first, so switchTab does not reload the own profile.
async function openForeignProfile(puuid) {
  puuid = validPuuid(puuid);
  if (!puuid) return;
  profileView = "foreign";
  switchTab("profile");
  const session = ++profileSession;
  renderProfileSkeleton();
  try {
    void loadProfileMeta();
    const prof = await invoke("get_profile_for", { puuid });
    if (session !== profileSession) return; // Superseded by a reload or tab switch
    if (!prof) {
      const cached = getCachedProfile(puuid);
      if (cached) {
        renderProfile(cached, true, true);
        showCachedProfileNotice(cached);
      } else {
        renderProfileNote(I18N.t("profile.search.notAvailable"));
      }
      return;
    }
    cacheProfile(prof);
    renderProfile(prof, true);

  } catch (err) {
    if (session !== profileSession) return;
    const cached = getCachedProfile(puuid);
    if (cached) {
      renderProfile(cached, true, true);
      showCachedProfileNotice(cached);
    } else {
      renderProfileNote(I18N.t("profile.search.notAvailable"));
    }
    log(`Fremdprofil: ${err}`);
  }
}

// Submits the search (search_summoner, then openForeignProfile). Errors and empty results stay as an inline note in the search bar.
async function submitProfileSearch(input, note) {
  if (profileSearchBusy) return; // Ignore a second submit while a search runs
  const query = input.value.trim();
  if (!query) {
    input.focus();
    return;
  }

  profileSearchBusy = true;
  // Remember the session: a reload or tab switch invalidates this result,
  // so a late response cannot overwrite the current profile.
  const session = profileSession;
  showSearchNote(note, I18N.t("profile.search.loading"));
  try {
    const hit = await invoke("search_summoner", { query });
    if (session !== profileSession) return; // Profile tab was reloaded or switched
    if (!hit || !hit.puuid) {
      showSearchNote(note, I18N.t("profile.search.notFound"));
      return;
    }
    await openForeignProfile(hit.puuid);
  } catch (err) {
    if (session !== profileSession) return;
    note.replaceChildren(stateCard("error", "profile.search.notAvailable"), providerDiagnostic(err));
    note.hidden = false;
    console.warn("Profile search request failed", err);
  } finally {
    profileSearchBusy = false;
  }
}

function showSearchNote(note, text) {
  note.textContent = text;
  note.hidden = false;
}

// "Back to my profile" re-renders the cached own profile.
function profileBackRow() {
  const row = el("div", "profile-back");
  const btn = el("button", "profile-back-btn", `← ${I18N.t("profile.search.back")}`);
  btn.type = "button";
  btn.addEventListener("click", () => {
    if (ownProfileData) {
      profileView = "own";
      renderProfile(ownProfileData, false);
    }
  });
  row.appendChild(btn);
  return row;
}

// Sidebar and sub-view building blocks, fed by get_profile_stats and get_rank_history.
// Missing or empty sections render an empty state or are dropped; nothing is invented.

// Win rate in percent, rounded. Returns null without games, so the display is dropped.
function statsWinrate(wins, games) {
  if (!Number.isInteger(games) || games <= 0 || !Number.isInteger(wins) || wins < 0 || wins > games) return null;
  return Math.round((wins / games) * 100);
}

// Win rate color class, using the semantic state tokens and never raw colors:
// 55% and above is success, 45% and below is danger, anything between is neutral.
function winrateClass(wr) {
  if (wr == null) return "";
  if (wr >= 55) return " wr-good";
  if (wr <= 45) return " wr-bad";
  return "";
}

// Compact "W - L" record, formatted the same way across the sidebar.
function recordSpan(wins, games, cls = "side-record") {
  if (statsWinrate(wins, games) == null) return el("span", cls, "–");
  return el("span", cls, `${wins}${I18N.t("profile.wins")} - ${games - wins}${I18N.t("profile.losses")}`);
}

// Card with a title row. Base block for every sidebar section.
function sideCard(titleKey, extraClass = "") {
  const card = el("section", `card side-card${extraClass ? " " + extraClass : ""}`);
  const h = el("h3", "side-card-title", I18N.t(titleKey));
  h.dataset.i18n = titleKey;
  card.appendChild(h);
  return card;
}

// LP sparkline of the last queue snapshots. The curve shows raw LP, which is only comparable within one tier,
// so the delta chip appears only when the first and last visible snapshots share a tier.
function lpSparklineV2(entries) {
  const rows = (entries || [])
    .filter((e) => typeof e?.lp === "number" && Number.isFinite(e.lp))
    .slice(-24);
  if (rows.length < 2) return null;
  const points = rows.map((e) => Number(e.lp));
  const min = Math.min(...points);
  const max = Math.max(...points);
  const span = Math.max(1, max - min);
  const W = 220, H = 44, pad = 4;
  const step = (W - pad * 2) / (points.length - 1);
  const xy = points.map((lp, i) => [
    pad + i * step,
    H - pad - ((lp - min) / span) * (H - pad * 2),
  ]);
  const line = xy.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  const area = `M${xy.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" L")} L${xy[xy.length - 1][0].toFixed(1)},${H} L${xy[0][0].toFixed(1)},${H} Z`;
  const [lx, ly] = xy[xy.length - 1];
  const svg = svgEl(`0 0 ${W} ${H}`, [
    { tag: "path", attrs: { d: area, fill: "var(--accent2)", "fill-opacity": "0.12", stroke: "none" } },
    { tag: "polyline", attrs: { points: line, fill: "none", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", "stroke-linejoin": "round" } },
    { tag: "circle", attrs: { cx: lx.toFixed(1), cy: ly.toFixed(1), r: "2.5", fill: "currentColor" } },
  ], "lp-sparkline");
  svg.setAttribute("preserveAspectRatio", "none");

  // Delta over the visible window. Only shown when both ends are in the same tier.
  const first = rows[0];
  const last = rows[rows.length - 1];
  const comparable = first?.tier && last?.tier && first.tier === last.tier;
  const delta = comparable ? Number(last.lp) - Number(first.lp) : null;
  return { svg, delta, count: rows.length };
}

// Only these tiers have their own emblem images (Contract V10).
// Other tiers show no image; the tier text carries the information.
const RANK_EMBLEM_TIERS = new Set(["GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"]);
function rankTierIconUrl(tier) {
  const t = String(tier || "").toUpperCase();
  return RANK_EMBLEM_TIERS.has(t) ? `assets/ranks/${t.toLowerCase()}.svg` : null;
}

// One rank card (Solo/Duo or Flex): emblem, queue, tier, LP and record, with the LP history and delta chip below.
// A missing entry renders "Unranked" without a history.
function rankCard(label, r, historyEntries) {
  const card = el("div", "rank-card");
  const main = el("div", "rank-card-main");
  const iconUrl = rankTierIconUrl(r?.tier);
  if (iconUrl) main.appendChild(imgEl(iconUrl, "rank-card-icon", r?.tier ? `${r.tier}-Rangabzeichen` : ""));
  const copy = el("div", "rank-card-copy");
  copy.appendChild(el("div", "rank-queue", label));
  if (!r || !r.tier) {
    card.classList.add("unranked");
    copy.appendChild(el("div", "rank-tier muted", I18N.t("profile.unranked")));
    main.appendChild(copy);
    card.appendChild(main);
    return card;
  }
  const tier = String(r.tier).toUpperCase();
  const apex = ["MASTER", "GRANDMASTER", "CHALLENGER"].includes(tier);
  const div = apex ? "" : r.division ? ` ${r.division}` : "";
  copy.appendChild(el("div", `rank-tier t-${tier}`, `${I18N.t(`profile.tier.${tier}`)}${div}`));
  copy.appendChild(el("div", "rank-lp", `${typeof r.lp === "number" && Number.isFinite(r.lp) ? r.lp : "–"} LP`));
  const wins = profileNumber(r.wins);
  const losses = profileNumber(r.losses);
  const total = wins != null && losses != null ? wins + losses : null;
  const rec = el("div", "rank-record");
  rec.append(
    el("span", "rank-w", `${wins ?? "–"}${I18N.t("profile.wins")}`),
    el("span", "rank-l", `${losses ?? "–"}${I18N.t("profile.losses")}`)
  );
  if (statsWinrate(wins, total) != null) {
    rec.appendChild(el("span", "rank-wr", `${Math.round((wins / total) * 100)}% ${I18N.t("profile.winrate")}`));
  }
  copy.appendChild(rec);
  main.appendChild(copy);
  card.appendChild(main);

  const spark = lpSparklineV2(historyEntries);
  if (spark) {
    const wrap = el("div", "lp-spark-wrap rank-card-spark");
    const head = el("div", "lp-spark-head");
    head.appendChild(el("span", "lp-spark-label",
      replaceTokens(I18N.t("profile.lp.window"), { n: spark.count })));
    if (spark.delta != null) {
      const sign = spark.delta > 0 ? "+" : spark.delta < 0 ? "−" : "±";
      const chip = el("span", `lp-delta${spark.delta > 0 ? " pos" : spark.delta < 0 ? " neg" : ""}`,
        `${sign}${Math.abs(spark.delta)} LP`);
      head.appendChild(chip);
    }
    wrap.appendChild(head);
    spark.svg.removeAttribute("aria-hidden");
    spark.svg.setAttribute("role", "img");
    spark.svg.setAttribute("aria-label",
      `${label}: ${replaceTokens(I18N.t("profile.lp.window"), { n: spark.count })}`);
    wrap.appendChild(spark.svg);
    card.appendChild(wrap);
  }
  return card;
}

// Most-played champions, aggregated per queue tab (Solo=420, Flex=440) over the local match window,
// independent of the global queue filter. Top 5 by games; ties go to known wins, then champion ID. KDA = (Σk+Σa)/max(1,Σd).
function championSummaryFromMatches(rows) {
  const grouped = new Map();
  const seen = new Set();
  for (const m of rows || []) {
    const id = m?.championId;
    if (id == null || (m.gameId != null && seen.has(m.gameId))) continue;
    if (m.gameId != null) seen.add(m.gameId);
    const cur = grouped.get(id) || { championId: id, games: 0, wins: 0, resultGames: 0, kdaGames: 0, k: 0, d: 0, a: 0 };
    cur.games += 1;
    if (typeof m.win === "boolean") { cur.resultGames++; if (m.win) cur.wins++; }
    if (profileKda(m) != null) { cur.kdaGames++; cur.k += m.kills; cur.d += m.deaths; cur.a += m.assists; }
    grouped.set(id, cur);
  }
  return [...grouped.values()].map((c) => ({ ...c,
    wins: c.resultGames === c.games ? c.wins : null,
    kda: c.kdaGames ? (c.k + c.a) / Math.max(1, c.d) : null,
  })).sort((x, y) => y.games - x.games || (y.wins ?? -1) - (x.wins ?? -1) || x.championId - y.championId);
}

function profileMetricSample(count, total) {
  return Number.isInteger(count) && count < total
    ? " · " + replaceTokens(I18N.t("profile.stats.sample"), { n: count, total }) : "";
}

// Short queue labels ("Solo/Duo", "Flex"), because the long queue.* labels overflow the segment control.
const MOST_PLAYED_QUEUES = [
  { id: 420, key: "profile.solo" },
  { id: 440, key: "profile.flex" },
];

function mostPlayedCard(matches, windowLabel) {
  const card = sideCard("profile.most.title", "profile-side-card most-played-card");
  const head = card.querySelector(".side-card-title");
  const headRow = el("div", "profile-side-head");
  head.replaceWith(headRow);
  headRow.appendChild(head);
  headRow.appendChild(el("span", "profile-side-meta", windowLabel));
  card.prepend(headRow);

  let active = 420;
  const seg = el("div", "profile-segment");
  seg.setAttribute("role", "tablist");
  seg.setAttribute("aria-label", I18N.t("profile.most.tabsAria"));
  const listHost = el("div");
  const buttons = [];

  const renderList = () => {
    listHost.textContent = "";
    const rows = championSummaryFromMatches((matches || []).filter((m) => m.queueId === active)).slice(0, 5);
    if (!rows.length) {
      listHost.appendChild(stateCard("nodata", "profile.most.title", "profile.most.empty"));
      return;
    }
    const list = el("div", "most-played-list");
    list.setAttribute("role", "list");
    for (const c of rows) {
      const row = el("div", "most-played-row");
      row.setAttribute("role", "listitem");
      const champ = LolData.champById(c.championId);
      row.appendChild(imgEl(LolData.champIconUrl(c.championId), "most-played-icon", champ?.name));
      const copy = el("span", "most-played-copy");
      copy.appendChild(el("span", "most-played-name", champ?.name || I18N.t("champ.unknown")));
      const kda = c.kda?.toFixed(2) ?? "–";
      copy.appendChild(el("span", "most-played-kda",
        `${kda} ${I18N.t("profile.kda")}${profileMetricSample(c.kdaGames, c.games)} · ${I18N.t("profile.games").replace("{n}", String(c.games))}`));
      row.appendChild(copy);
      const wr = statsWinrate(c.wins, c.games);
      // Wins at 50% or more count as good; anything below is shown as bad.
      row.appendChild(el("span", `most-played-wr ${wr == null ? "" : wr >= 50 ? "wr-up" : "wr-down"}`,
        wr != null ? `${wr}%` : "–"));
      listHost.appendChild(list);
      list.appendChild(row);
    }
  };

  MOST_PLAYED_QUEUES.forEach((qdef, idx) => {
    const btn = el("button", "profile-segment-btn" + (qdef.id === active ? " active" : ""), I18N.t(qdef.key));
    btn.type = "button";
    btn.dataset.i18n = qdef.key;
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", qdef.id === active ? "true" : "false");
    btn.tabIndex = qdef.id === active ? 0 : -1;
    const activate = (id) => {
      active = id;
      buttons.forEach((b, i) => {
        const on = MOST_PLAYED_QUEUES[i].id === id;
        b.classList.toggle("active", on);
        b.setAttribute("aria-selected", on ? "true" : "false");
        b.tabIndex = on ? 0 : -1;
      });
      renderList();
    };
    btn.addEventListener("click", () => activate(qdef.id));
    btn.addEventListener("keydown", (ev) => {
      const dir = ev.key === "ArrowRight" ? 1 : ev.key === "ArrowLeft" ? -1 : 0;
      if (!dir) return;
      ev.preventDefault();
      const next = (idx + dir + MOST_PLAYED_QUEUES.length) % MOST_PLAYED_QUEUES.length;
      buttons[next].focus();
      activate(MOST_PLAYED_QUEUES[next].id);
    });
    buttons.push(btn);
    seg.appendChild(btn);
  });

  card.append(seg, listHost);
  renderList();
  return card;
}

// Recently played with, from get_profile_stats(limit:100).recentlyPlayedWith (same team, at least 2 shared games, never the player itself).
// Sorted by games, then last played, then a stable identity; top 4. A missing profile icon falls back to a monogram.
function teammatesCard(recentlyPlayedWith, windowLabel) {
  const identity = (p) => p.puuid && !String(p.puuid).startsWith("#")
    ? "p:" + p.puuid : "n:" + (p.name || "") + "#" + (p.tagLine || "");
  const seen = new Set();
  const rows = (recentlyPlayedWith || [])
    .filter((p) => Number.isInteger(p?.games) && p.games >= 2 && p.games <= 100)
    .slice()
    .sort((x, y) => y.games - x.games
      || (Number(y.lastPlayedAt) || 0) - (Number(x.lastPlayedAt) || 0)
      || (identity(x) < identity(y) ? -1 : identity(x) > identity(y) ? 1 : 0))
    .filter((p) => {
      const key = identity(p);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .slice(0, 4);
  const card = sideCard("profile.side.playedWith", "profile-side-card teammates-card");
  const head = card.querySelector(".side-card-title");
  const headRow = el("div", "profile-side-head");
  head.replaceWith(headRow);
  headRow.appendChild(head);
  headRow.appendChild(el("span", "profile-side-meta", windowLabel));
  card.prepend(headRow);

  if (!rows.length) {
    card.appendChild(stateCard("nodata", "profile.side.playedWith", "profile.mates.empty"));
    return card;
  }
  const list = el("div", "teammate-list");
  list.setAttribute("role", "list");
  list.setAttribute("aria-label", I18N.t("profile.mates.aria"));
  for (const p of rows) {
    const row = el("div", "teammate-row");
    row.setAttribute("role", "listitem");
    const name = p.tagLine ? `${p.name || "–"} #${p.tagLine}` : String(p.name || "–");
    const avatar = el("span", "teammate-avatar");
    avatar.setAttribute("aria-hidden", "true");
    const iconUrl = profileIconUrl(p.profileIconId);
    const iconFallback = profileIconFallbackUrl(p.profileIconId);
    if (iconUrl || iconFallback) {
      avatar.appendChild(profileIconImage(p.profileIconId, "teammate-avatar-image"));
    } else {
      avatar.appendChild(el(
        "span",
        "teammate-avatar-fallback",
        String(p.name || "?").trim().charAt(0).toUpperCase()
      ));
    }
    row.appendChild(avatar);
    const copy = el("span", "teammate-copy");
    copy.appendChild(el("span", "teammate-name", name));
    copy.appendChild(el("span", "teammate-games",
      replaceTokens(I18N.t("profile.mates.games"), { n: Number(p.games) || 0 })));
    row.appendChild(copy);
    const wr = statsWinrate(p.wins, p.games);
    row.appendChild(el("span", `teammate-wr ${wr == null ? "" : wr >= 50 ? "wr-up" : "wr-down"}`,
      wr != null ? `${wr}% ${I18N.t("profile.winrate")}` : "–"));
    list.appendChild(row);
  }
  card.appendChild(list);
  return card;
}

// Performance chart: raw KDA on the left axis, champion damage on the right. Each null value breaks the line.
// No relative axis, no clamping, and no zero baseline for unknown values; a measured 0 still counts.
function perfChartV2(matches) {
  const games = [...(matches || [])].slice(0, 50).reverse();
  const n = games.length;
  if (!n) return null;
  const W = 600, H = 92;
  const kdas = games.map(profileKda);
  const damages = games.map((m) => profileNumber(m.damageDealt));
  const hasKda = kdas.some((v) => v != null);
  const hasDmg = damages.some((v) => v != null);
  const kmax = Math.max(1, Math.ceil(Math.max(0, ...kdas.filter((v) => v != null))));
  const dmax = Math.max(1, ...damages.filter((v) => v != null));
  const x = (i) => (8 + (i * (W - 16)) / Math.max(1, n - 1)).toFixed(1);
  const y = (value, max) => (H - 4 - (value / max) * (H - 8)).toFixed(1);
  const block = el("div", "perf-block");
  const legend = el("div", "perf-legend");
  for (const [present, cls, key] of [
    [hasDmg, "dmg", "profile.perf.damage"], [hasKda, "kda", "profile.perf.kdaRaw"],
  ]) {
    if (!present) continue;
    const item = el("span", "perf-legend-item");
    item.append(sepSwatch("perf-swatch " + cls), el("span", "", I18N.t(key)));
    legend.appendChild(item);
  }
  block.appendChild(legend);
  block.appendChild(el("div", "perf-axes-note", I18N.t("profile.perf.axes")));
  const grid = el("div", "perf-grid");
  const axLeft = el("div", "perf-ax left");
  for (const f of [1, 0.75, 0.5, 0.25, 0]) axLeft.appendChild(el("span", "", hasKda ? (kmax * f).toFixed(1) : "–"));
  grid.appendChild(axLeft);
  const shapes = [4, H / 2, H - 4].map((yy) => ({
    tag: "line", attrs: { x1: "0", y1: String(yy), x2: String(W), y2: String(yy), stroke: "var(--line)", "stroke-width": "1" },
  }));
  const series = (values, max, name, color) => {
    let segment = [];
    const flush = () => {
      if (segment.length > 1) shapes.push({ tag: "polyline", attrs: {
        points: segment.join(" "), "data-series": name,
        fill: "none", stroke: color, "stroke-width": "2", "stroke-linejoin": "round",
      } });
      segment = [];
    };
    values.forEach((value, i) => {
      if (value == null) { flush(); return; }
      const cy = y(value, max);
      segment.push(x(i) + "," + cy);
      const stateColor = games[i].win === true ? "var(--state-success)" : games[i].win === false ? "var(--state-danger)" : "var(--muted)";
      shapes.push({ tag: "circle", attrs: {
        cx: x(i), cy, r: "2", fill: name === "kda" ? stateColor : color,
        "data-series": name, "data-value": String(value), "data-game-index": String(i),
      } });
    });
    flush();
  };
  series(damages, dmax, "damage", "var(--gold)");
  series(kdas, kmax, "kda", "var(--accent2)");
  const svg = svgEl("0 0 " + W + " " + H, shapes, "perf-svg");
  svg.setAttribute("preserveAspectRatio", "none");
  svg.removeAttribute("aria-hidden");
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", I18N.t("profile.perf.title") + ": " + I18N.t("profile.perf.axes"));
  grid.appendChild(svg);
  const axRight = el("div", "perf-ax right");
  for (const f of [1, 0.75, 0.5, 0.25, 0]) axRight.appendChild(el("span", "", hasDmg ? fmtCompact(Math.round(dmax * f)) : "–"));
  grid.appendChild(axRight);
  block.appendChild(grid);
  const labels = el("div", "perf-labels");
  for (const m of games.slice(-5)) labels.appendChild(el("span", "", LolData.champById?.(m.championId)?.name || I18N.t("champ.unknown")));
  block.appendChild(labels);
  return block;
}

function sepSwatch(cls) {
  const s = el("span", cls);
  s.setAttribute("aria-hidden", "true");
  return s;
}

// Champion pool sub-tab: the full list with CS/min and damage/min when the backend provides them.
// Each row is a button (role=button, Enter or Space) that expands mastery, average stats, recent games and a builds shortcut.
function championPoolView(stats) {
  const all = (stats?.championPerformance || []).filter((c) => (Number(c?.games) || 0) > 0);
  if (!all.length) {
    return stateCard("nodata", "profile.tabs.pool", "profile.pool.empty");
  }
  const wrap = el("div", "champ-pool");
  for (const c of all) {
    const entry = el("div", "champ-pool-entry");
    const row = el("div", "side-row champ-pool-row");
    const scopeId = String(c.championId);
    row.id = `champ-pool-row-${scopeId}`;
    row.tabIndex = 0;
    row.setAttribute("role", "button");
    row.setAttribute("aria-expanded", "false");
    row.setAttribute("aria-controls", `champ-pool-detail-${scopeId}`);
    row.title = I18N.t("profile.pool.expand");
    const champ = LolData.champById(c.championId);
    row.appendChild(imgEl(LolData.champIconUrl(c.championId), "side-champ-icon", champ?.name));
    const mid = el("span", "side-label champ-perf-mid");
    mid.appendChild(el("span", "champ-perf-name", champ?.name || I18N.t("champ.unknown")));
    const kdaRatio = profileAggregateKda(c);
    const detail = [(kdaRatio?.toFixed(1) ?? "–") + " " + I18N.t("profile.kda") + profileMetricSample(c.kdaGames, c.games)];
    if (profileNumber(c.csPerMin) != null) detail.push(c.csPerMin.toFixed(1) + " " + I18N.t("profile.csmin") + profileMetricSample(c.csGames, c.games));
    if (profileNumber(c.damagePerMin) != null) detail.push(Math.round(c.damagePerMin) + " " + I18N.t("profile.dpm") + profileMetricSample(c.damageGames, c.games));
    mid.appendChild(el("span", "champ-perf-kda", detail.join(" · ")));
    row.appendChild(mid);
    const right = el("span", "side-value");
    const wr = statsWinrate(c.wins, c.games);
    if (wr != null) right.appendChild(el("span", `side-wr${winrateClass(wr)}`, `${wr}%`));
    right.appendChild(recordSpan(c.wins, c.games));
    row.appendChild(right);
    // Decorative caret. The expanded state is carried by aria-expanded.
    const caret = el("span", "champ-pool-caret", "▾");
    caret.setAttribute("aria-hidden", "true");
    right.appendChild(caret);

    const toggle = () => {
      const isOpen = row.getAttribute("aria-expanded") === "true";
      row.setAttribute("aria-expanded", isOpen ? "false" : "true");
      let panel = entry.querySelector(".champ-pool-detail");
      if (!panel) {
        panel = championPoolDetail(c, champ);
        panel.id = `champ-pool-detail-${scopeId}`;
        entry.appendChild(panel);
      }
      panel.hidden = isOpen;
    };
    row.addEventListener("click", toggle);
    row.addEventListener("keydown", (ev) => {
      if (ev.repeat) return;
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        toggle();
      }
    });
    entry.appendChild(row);
    wrap.appendChild(entry);
  }
  return wrap;
}

// Detail panel for one pool champion. All values come from data already loaded
// (stats aggregate, profile mastery, profile match list). No extra fetch. Missing values are left out.
function championPoolDetail(c, champ) {
  const panel = el("div", "champ-pool-detail");
  panel.hidden = true;

  const mastery = (displayedProfileData?.mastery || []).find(
    (m) => Number(m.championId) === Number(c.championId)
  );
  const head = el("div", "cp-head");
  if (mastery) {
    const badge = el("span", "cp-mastery", `M${mastery.level ?? 0}`);
    badge.title = `${I18N.t("profile.mastery")} · ${fmtCompact(mastery.points)}`;
    head.appendChild(badge);
  }
  const games = Number(c.games) || 0;
  const wins = c.wins;
  const wr = statsWinrate(wins, games);
  if (wr != null) {
    const wrBox = el("div", "cp-wr");
    const bar = el("div", "cp-wr-bar");
    const fill = el("div", `cp-wr-fill${winrateClass(wr)}`);
    fill.style.width = `${wr}%`;
    bar.appendChild(fill);
    wrBox.append(
      el("span", `cp-wr-value${winrateClass(wr)}`, `${wr}%`),
      bar,
      el("span", "cp-wr-record", `${wins}${I18N.t("profile.wins")} ${games - wins}${I18N.t("profile.losses")}`)
    );
    head.appendChild(wrBox);
  }
  if (head.childNodes.length) panel.appendChild(head);

  const kdaRatio = profileAggregateKda(c);
  const stats = el("div", "cp-stats");
  stats.appendChild(el("span", "cp-stat-label", I18N.t("profile.pool.stats")));
  const statItems = [
    [[c.kills, c.deaths, c.assists].map((v) => profileNumber(v) ?? "–").join("/") + " · " + (kdaRatio?.toFixed(1) ?? "–"), I18N.t("profile.kda") + profileMetricSample(c.kdaGames, games)],
    profileNumber(c.csPerMin) != null ? [c.csPerMin.toFixed(1), I18N.t("profile.csmin") + profileMetricSample(c.csGames, games)] : null,
    profileNumber(c.damagePerMin) != null ? [String(Math.round(c.damagePerMin)), I18N.t("profile.dpm") + profileMetricSample(c.damageGames, games)] : null,
    profileNumber(c.goldPerMin) != null ? [String(Math.round(c.goldPerMin)), I18N.t("profile.gpm") + profileMetricSample(c.goldGames, games)] : null,
  ].filter(Boolean);
  for (const [value, label] of statItems) {
    const item = el("span", "cp-stat");
    item.append(el("b", "", value), el("small", "", label));
    stats.appendChild(item);
  }
  panel.appendChild(stats);

  const onChamp = (displayedProfileData?.matches || [])
    .filter((m) => Number(m.championId) === Number(c.championId)
      && ![1700, 1710, 1740, 2400, 3270].includes(m.queueId)
      && !["CHERRY", "ARENA", "KIWI", "MAYHEM", "ARAM_MAYHEM"].includes(String(m.gameMode || "").trim().toUpperCase()))
    .slice(0, 5);
  const list = el("div", "cp-matches");
  list.appendChild(
    el("span", "cp-stat-label", replaceTokens(I18N.t("profile.pool.matches"), {
      champ: champ?.name || I18N.t("champ.unknown"),
    }))
  );
  if (onChamp.length) {
    for (const m of onChamp) {
      const result = profileMatchResult(m);
      const item = el("span", `cp-match ${result.state}`);
      const k = profileNumber(m.kills) ?? "–";
      const d = profileNumber(m.deaths) ?? "–";
      const a = profileNumber(m.assists) ?? "–";
      item.append(
        el("b", "cp-match-result", result.label),
        el("span", "cp-match-queue", queueLabel(m)),
        el("span", "cp-match-kda", `${k}/${d}/${a}`),
        el("span", "cp-match-when", profileTimeAgo(m.createdAt))
      );
      item.title = `${queueLabel(m)} · ${k}/${d}/${a}`;
      list.appendChild(item);
    }
  } else {
    list.appendChild(el("span", "cp-match-empty", I18N.t("profile.pool.noMatches")));
  }
  panel.appendChild(list);

  // selectChampion and switchTab are globals from main.js and tab-router.js (classic scripts,
  // shared scope). The typeof guard keeps the node tests running without a UI.
  const openBuilds = el("button", "cp-builds-btn");
  openBuilds.type = "button";
  openBuilds.textContent = I18N.t("profile.pool.openBuilds");
  openBuilds.setAttribute(
    "aria-label",
    `${I18N.t("profile.pool.openBuilds")}: ${champ?.name || ""}`.trim()
  );
  openBuilds.addEventListener("click", (ev) => {
    ev.stopPropagation(); // Do not toggle the row again
    if (typeof selectChampion !== "function" || typeof switchTab !== "function") return;
    selectChampion(Number(c.championId), champ?.name || LolData.champById(c.championId)?.name || "");
    switchTab("recs");
  });
  panel.appendChild(openBuilds);
  return panel;
}

// Merges the current LCU rank into the snapshot series without inventing LP.
// If there is no history at all, the current rank is still shown.
function seedRankHistoryFromRanked(history, ranked) {
  const out = {
    solo: Array.isArray(history?.solo) ? history.solo.slice() : [],
    flex: Array.isArray(history?.flex) ? history.flex.slice() : [],
  };
  if (!ranked || typeof ranked !== "object") return out;
  for (const key of ["solo", "flex"]) {
    const cur = ranked[key];
    if (!cur || typeof cur !== "object" || !cur.tier) continue;
    const last = out[key][out[key].length - 1];
    const same = last
      && last.tier === cur.tier
      && last.division === cur.division
      && Number(last.lp) === Number(cur.lp);
    if (same) continue;
    out[key].push({
      tier: cur.tier,
      division: cur.division,
      lp: cur.lp,
      wins: cur.wins,
      losses: cur.losses,
      capturedAt: Math.floor(Date.now() / 1000),
    });
  }
  return out;
}


// Profile sub-tabs as a tablist with roving focus, using the same keyboard behaviour as the settings sub-tabs.
// The LP history tab was removed; LP history now lives as a sparkline and delta in the rank cards.
const PROFILE_SUBTABS = [
  { id: "overview", key: "profile.tabs.overview" },
  { id: "pool", key: "profile.tabs.pool" },
  { id: "collection", key: "profile.tabs.collection" },
];

function profileSubTabs(active, onSwitch) {
  const nav = el("div", "profile-subtabs");
  nav.setAttribute("role", "tablist");
  nav.setAttribute("aria-label", I18N.t("profile.tabs.label"));
  const buttons = [];
  PROFILE_SUBTABS.forEach((tab, idx) => {
    const btn = el("button", "profile-subtab" + (tab.id === active ? " active" : ""), I18N.t(tab.key));
    btn.type = "button";
    btn.id = `profile-subtab-btn-${tab.id}`;
    btn.dataset.i18n = tab.key;
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", tab.id === active ? "true" : "false");
    btn.tabIndex = tab.id === active ? 0 : -1;
    btn.addEventListener("click", () => onSwitch(tab.id));
    btn.addEventListener("keydown", (ev) => {
      const dir = ev.key === "ArrowRight" ? 1 : ev.key === "ArrowLeft" ? -1 : 0;
      if (dir) {
        ev.preventDefault();
        const next = (idx + dir + PROFILE_SUBTABS.length) % PROFILE_SUBTABS.length;
        buttons[next].focus();
        onSwitch(PROFILE_SUBTABS[next].id);
      } else if (ev.key === "Home" || ev.key === "End") {
        ev.preventDefault();
        const next = ev.key === "Home" ? 0 : PROFILE_SUBTABS.length - 1;
        buttons[next].focus();
        onSwitch(PROFILE_SUBTABS[next].id);
      }
    });
    buttons.push(btn);
    nav.appendChild(btn);
  });
  return nav;
}

// Match row badges, computed from the player's own row values. No team comparisons, since team data
// only loads with the detail panel. Thresholds are deliberately conservative, with at most 2 chips per row.
function matchBadges(m) {
  const context = LolData.normalizeContext(m);
  const mins = profileDurationMinutes(m?.durationSec);
  // Rift thresholds do not apply to Arena or Mayhem economies, or to short remakes.
  if (!["RIFT", "ARAM"].includes(context.mode) || mins == null || mins < 5) return [];
  const badges = [];
  const kda = profileKda(m);
  if (kda != null && kda >= 4 && m.kills + m.assists >= 10) badges.push("badge.highKda");
  if (context.mode === "RIFT") {
    if (profileNumber(m.cs) != null && m.cs / mins >= 8) badges.push("badge.csMaster");
    if (profileNumber(m.damageDealt) != null && m.damageDealt / mins >= 700) badges.push("badge.goodDamage");
    if (profileNumber(m.gold) != null && m.gold / mins >= 450) badges.push("badge.cashMoney");
  }
  return badges.slice(0, 2);
}

// Season stripe in the profile hero and the collection sub-tab. Both are DOM building blocks
// that renderProfile in main.js mounts. Data comes from the Tauri commands get_season_ranks and get_collection (game_watcher.rs).

// Past seasons in the hero: the highest rank reached in any queue or split.
// Unknown LP is not zero and does not decide a tie.
function seasonRankStripe(ranks) {
  const tiers = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"];
  const divisions = { I: 4, II: 3, III: 2, IV: 1, "1": 4, "2": 3, "3": 2, "4": 1 };
  const rows = Array.isArray(ranks) ? ranks : [];
  const currentYear = new Date().getFullYear();
  const byYear = new Map();
  const strength = (row) => [tiers.indexOf(String(row.tier).toUpperCase()), divisions[row.division] || 0];
  for (const row of rows) {
    const year = Number(row?.season);
    if (!Number.isInteger(year) || year < 2011 || year >= currentYear || row.current ||
        !["solo", "flex"].includes(row.queue) || strength(row)[0] < 0) continue;
    const previous = byYear.get(year);
    const a = strength(row), b = previous ? strength(previous) : [-1, -1];
    const knownLp = (r) => r?.lp != null && r.lp !== "" && Number.isFinite(Number(r.lp));
    if (!previous || a[0] > b[0] || (a[0] === b[0] && (a[1] > b[1] ||
        (a[1] === b[1] && knownLp(row) && knownLp(previous) && Number(row.lp) > Number(previous.lp))))) {
      byYear.set(year, row);
    }
  }
  if (!byYear.size) return null;
  const stripe = el("div", "season-stripe");
  stripe.setAttribute("aria-label", I18N.t("profile.season.title"));
  const items = el("div", "season-stripe-items");
  for (const [year, row] of [...byYear].sort((a, b) => b[0] - a[0])) {
    const tier = String(row.tier).toUpperCase();
    const queue = I18N.t(row.queue === "flex" ? "profile.flex" : "profile.solo");
    const rank = tier + (row.division ? " " + row.division : "");
    const label = `${year} · ${queue} · ${rank}`;
    const badge = el("span", "season-badge");
    badge.setAttribute("role", "img");
    badge.setAttribute("aria-label", label);
    badge.title = label;
    badge.appendChild(el("span", "season-year", String(year)));
    const emblem = rankTierIconUrl(tier);
    if (emblem) badge.appendChild(imgEl(emblem, "", ""));
    badge.appendChild(el("span", "season-tier", rank));
    items.appendChild(badge);
  }
  stripe.appendChild(items);
  return stripe;
}

// rankTierIconUrl (Contract V10) is defined in the overview v2 block and reused by the season stripe.

// Collection (skins, icons, ward skins, emotes), loaded on each open and cached per session in a module-level map.
// The full catalog has its own cache key and is fetched on the first "show all" toggle, because the payload is larger.
const collectionCache = new Map(); // `${puuid|"me"}|${catalog}` -> {data, error}

async function fetchCollection(puuid, withCatalog = false) {
  const key = `${validPuuid(puuid) || "me"}|${withCatalog ? 1 : 0}`;
  if (collectionCache.has(key)) return collectionCache.get(key);
  const entry = { data: null, error: null };
  try {
    entry.data = await invoke("get_collection", {
      puuid: validPuuid(puuid) ?? null,
      catalog: withCatalog || null,
    });
  } catch (err) {
    entry.error = String(err);
  }
  collectionCache.set(key, entry);
  return entry;
}

// Skin art URLs (Data Dragon). Cards use the splash cropped to 308/508, the lightbox the full-width splash.
// The slug comes from the loaded champion metadata; without it the image is omitted and name and rarity remain.
function skinLoadingUrl(championId, num) {
  const champ = LolData.champs?.[Number(championId)];
  if (!champ) return null;
  return `https://ddragon.leagueoflegends.com/cdn/img/champion/loading/${champ.slug}_${num}.jpg`;
}

function skinSplashUrl(championId, num) {
  const champ = LolData.champs?.[Number(championId)];
  if (!champ) return null;
  return `https://ddragon.leagueoflegends.com/cdn/img/champion/splash/${champ.slug}_${num}.jpg`;
}

// Rarity order, highest value first (decided 2026-09-01). `mythic` leads because kMythic, kExalted and kTranscendent fold into it:
// Sanctum and Hall of Legends skins, not buyable with RP. Then ultimate (3250 RP), prestige (Mythic Essence or Battle Pass only), legendary (1820 RP), epic (1350 RP), rare (up to 975 RP).
const COL_RARITY_ORDER = ["mythic", "ultimate", "prestige", "legendary", "epic", "rare"];

// Rarity bucket for a skin row. Prestige skins arrive as kMythic from the backend, so they are detected by their real name prefix.
function collectionRarityBucket(s) {
  if (/^Prestige\b/i.test(String(s?.name || ""))) return "prestige";
  // Unknown future CDragon tiers stay visible in the default group instead of disappearing from the collection without an i18n group key.
  return COL_RARITY_ORDER.includes(s?.rarity) ? s.rarity : "rare";
}

// Fetches the ward emblem as a data URI. This is the fallback when the metadata has no raw CDN path.
// The CDN host is not allowed for img in the CSP, so get_collection_asset whitelists it on the server.
function hydrateWardImage(host, wardId) {
  invoke("get_collection_asset", { url: `https://cdn.communitydragon.org/latest/ward/${wardId}` })
    .then((dataUri) => {
      if (typeof dataUri === "string" && dataUri.startsWith("data:") && host.isConnected) {
        host.insertBefore(imgEl(dataUri, "", ""), host.firstChild);
      }
    })
    .catch(() => {}); // Best effort: the card keeps its monogram
}

// Two-column collection view: the left rail holds counts, search and the champion picker; the right column lists the catalog.
// Category and filters live in closure state, not AppStorage, so they reset on each open.
function collectionView(puuid) {
  const wrap = el("section", "col-page");
  wrap.setAttribute("aria-label", I18N.t("profile.tabs.collection"));

  let cat = "skins"; // skins | icons | wards | emotes
  let group = "champ"; // champ | rarity (skins only)
  let champ = "all"; // "all" | championId
  let query = "";
  let showAll = false;
  let data = null; // Owned items (get_collection)
  let catalogRows = null; // Full catalog, fetched on the first toggle
  let catalogLoading = false;

  const topbar = el("div", "col-topbar");
  const body = el("div", "col-body");
  const rail = el("aside", "col-rail");
  rail.setAttribute("aria-label", I18N.t("profile.col.railAria"));
  const content = el("div", "col-content");
  body.append(rail, content);
  wrap.append(topbar, body);

  const ownedSkins = () => (Array.isArray(data?.skins) ? data.skins : []);
  const ownedChampIds = () => {
    const set = new Set();
    for (const s of ownedSkins()) set.add(Number(s.championId));
    return set;
  };
  const catList = () => ({
    skins: ownedSkins(),
    icons: Array.isArray(data?.icons) ? data.icons : [],
    wards: Array.isArray(data?.wards) ? data.wards : [],
    emotes: Array.isArray(data?.emotes) ? data.emotes : [],
  })[cat] || [];

  const champName = (id) => LolData.champById?.(Number(id))?.name || `#${id}`;
  const q = () => query.trim().toLowerCase();
  const hit = (a, b) => !q()
    || String(a || "").toLowerCase().includes(q())
    || String(b || "").toLowerCase().includes(q());

  // Both paths build new rows. Only this selection is sorted, so the inventory
  // and the catalog keep their backend order.
  const normalizedSkinNum = (s) => {
    const num = Number(s?.num);
    return Number.isFinite(num) ? num : 0;
  };
  const compareSkinRows = (a, b) => {
    const championOrder = champName(a.championId).localeCompare(champName(b.championId));
    if (championOrder) return championOrder;
    const numberOrder = normalizedSkinNum(a) - normalizedSkinNum(b);
    if (numberOrder) return numberOrder;
    return String(a.name || "").localeCompare(String(b.name || ""));
  };

  // Skin rows for the selection. Switch off: owned skins only. Switch on: the full CDragon catalog with owned skins marked.
  const skinRows = () => {
    const champIds = champ === "all" ? null : new Set([Number(champ)]);
    const inChamp = (s) => !champIds || champIds.has(Number(s.championId));
    if (showAll && Array.isArray(catalogRows)) {
      const owned = new Set(ownedSkins().map((s) => Number(s.skinId)));
      return catalogRows
        .filter(inChamp)
        .filter((s) => hit(s.name, champName(s.championId)))
        .map((s) => ({ ...s, owned: owned.has(Number(s.skinId)) }))
        .sort(compareSkinRows);
    }
    return ownedSkins()
      .filter(inChamp)
      .filter((s) => hit(s.name, champName(s.championId)))
      .map((s) => ({ ...s, owned: true }))
      .sort(compareSkinRows);
  };

  const rarityLabel = (r) => I18N.t(`profile.collection.rarity.${r || "rare"}`);

  function skinCard(s) {
    const bucket = collectionRarityBucket(s);
    const card = el("article", `col-card r-${bucket}${s.owned ? "" : " not-owned"}`);
    const art = el("div", "col-art");
    const url = skinSplashUrl(s.championId, s.num);
    if (url) {
      const img = imgEl(url, "", s.name || "");
      img.loading = "lazy";
      img.decoding = "async";
      art.appendChild(img);
    }
    if (Number(s.chromas) > 0) {
      const badge = el("span", "col-badge", `◈ ${s.chromas}`);
      badge.title = replaceTokens(I18N.t("profile.col.chromas"), { n: s.chromas });
      art.appendChild(badge);
    }
    const cap = el("div", "col-cap");
    const name = el("div", "col-name", s.name || champName(s.championId));
    if (s.name) name.title = s.name;
    cap.appendChild(name);
    const sub = el("div", "col-sub");
    const gem = el("span", "col-gem");
    gem.setAttribute("aria-hidden", "true");
    sub.appendChild(gem);
    sub.appendChild(el("span", "", s.owned ? rarityLabel(bucket) : I18N.t("profile.col.notOwned")));
    cap.appendChild(sub);
    art.appendChild(cap);
    card.appendChild(art);
    const preview = el("button", "col-preview");
    preview.type = "button";
    preview.append(el("em", "", "▶"), document.createTextNode(I18N.t("profile.col.preview")));
    preview.setAttribute("aria-label", replaceTokens(I18N.t("profile.col.previewAria"), { name: s.name || champName(s.championId) }));
    preview.addEventListener("click", () => openLightbox(s, bucket, preview));
    card.appendChild(preview);
    return card;
  }

  function plainCard(artCls, imgUrl, name, sub, monoChar) {
    const card = el("article", "col-card");
    const art = el("div", artCls);
    if (imgUrl) {
      const img = imgEl(imgUrl, "", name || "");
      img.loading = "lazy";
      img.decoding = "async";
      art.appendChild(img);
    } else if (monoChar) {
      const mono = el("span", "col-mono", monoChar);
      mono.setAttribute("aria-hidden", "true");
      art.appendChild(mono);
    }
    const cap = el("div", "col-cap");
    if (name) {
      const n = el("div", "col-name", name);
      n.title = name;
      cap.appendChild(n);
    }
    if (sub) {
      const s = el("div", "col-sub");
      s.appendChild(el("span", "", sub));
      cap.appendChild(s);
    }
    if (name || sub) art.appendChild(cap);
    card.appendChild(art);
    return card;
  }

  // Icon entries are enriched ({id, img?}) or a bare ID (older fixtures, offline path). The backend's CDragon "latest" path
  // is preferred, because Data Dragon gets new icons a patch later. Only the LCU store catalog has names, so cards have no title.
  function iconCard(entry) {
    const id = typeof entry === "object" ? entry.id : entry;
    const url = (typeof entry === "object" && entry.img) || profileIconUrl(id);
    const card = plainCard("col-art square", url, "", I18N.t("profile.col.cat.icons"));
    card.title = `#${id}`;
    return card;
  }

  function wardCard(w) {
    const id = typeof w === "object" ? w.id : w;
    const name = (typeof w === "object" && w.name) || "";
    const sub = (typeof w === "object" && w.group) || I18N.t("profile.collection.wards");
    const card = plainCard("col-art ward", typeof w === "object" ? w.img : null, name, sub, name ? name.charAt(0).toUpperCase() : "?");
    if (!(typeof w === "object" && w.img)) hydrateWardImage(card.querySelector(".col-art"), id);
    return card;
  }

  function emoteCard(e) {
    const name = (typeof e === "object" && e.name) || "";
    return plainCard(
      "col-art square",
      typeof e === "object" ? e.img : null,
      name,
      I18N.t("profile.collection.emotes"),
      name ? name.charAt(0).toUpperCase() : "?"
    );
  }

  // Unit label with singular and plural ("1 skin" / "2 skins").
  const unitLabel = (n, unitKey) => `${n} ${I18N.t(n === 1 ? `${unitKey}.one` : unitKey)}`;

  // Groups rows by any key. A fixed order is optional. Each group has a title and a count.
  function groupBy(rows, keyOf, order, toCard, unitKey, gridMod) {
    const bucket = new Map();
    const seen = [];
    for (const r of rows) {
      const k = keyOf(r);
      if (!bucket.has(k)) {
        bucket.set(k, []);
        seen.push(k);
      }
      bucket.get(k).push(r);
    }
    return (order || seen)
      .filter((k) => bucket.get(k)?.length)
      .map((k) => {
        const section = el("section", "col-group");
        section.setAttribute("aria-label", k);
        const head = el("div", "col-group-head");
        head.append(
          el("h3", "col-group-title", k),
          el("span", "col-group-count", unitLabel(bucket.get(k).length, unitKey))
        );
        section.appendChild(head);
        const grid = el("div", "col-grid" + (gridMod ? ` ${gridMod}` : ""));
        for (const r of bucket.get(k)) grid.appendChild(toCard(r));
        section.appendChild(grid);
        return section;
      });
  }

  // Splash lightbox. Focus is trapped inside it. Escape and a backdrop click close it,
  // and focus returns to the element that opened it.
  function openLightbox(s, bucket, trigger) {
    const overlay = el("div", "col-lightbox");
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-label", I18N.t("profile.col.zoomAria"));
    const inner = el("div", "col-lb-inner");
    const splash = skinSplashUrl(s.championId, s.num);
    if (splash) inner.appendChild(imgEl(splash, "", replaceTokens(I18N.t("profile.col.previewAria"), { name: s.name || "" })));
    const bar = el("div", `col-lb-bar r-${bucket}`);
    bar.appendChild(el("span", "t", s.name || champName(s.championId)));
    const sub = el("span", "col-sub");
    const gem = el("span", "col-gem");
    gem.setAttribute("aria-hidden", "true");
    sub.append(gem, el("span", "", s.owned ? rarityLabel(bucket) : I18N.t("profile.col.notOwned")));
    bar.appendChild(sub);
    const close = el("button", "col-lb-close", I18N.t("profile.col.close"));
    close.type = "button";
    bar.appendChild(close);
    inner.appendChild(bar);
    overlay.appendChild(inner);

    const dispose = () => {
      overlay.remove();
      document.removeEventListener("keydown", onKey, true);
      if (trigger?.isConnected) trigger.focus();
    };
    const onKey = (ev) => {
      if (ev.key === "Escape") {
        ev.stopPropagation();
        dispose();
      } else if (ev.key === "Tab") {
        // The close button is the only focusable element, so focus stays on it.
        ev.preventDefault();
        close.focus();
      }
    };
    close.addEventListener("click", dispose);
    // Any click closes the lightbox, including on the image and the rarity strip.
    overlay.addEventListener("click", dispose);
    document.addEventListener("keydown", onKey, true);
    document.body.appendChild(overlay);
    close.focus();
  }

  function renderTopbar() {
    topbar.textContent = "";
    const seg = el("div", "col-seg");
    seg.setAttribute("role", "group");
    seg.setAttribute("aria-label", I18N.t("profile.col.catAria"));
    const cats = [
      ["skins", "profile.collection.skins"],
      ["icons", "profile.collection.icons"],
      ["wards", "profile.collection.wards"],
      ["emotes", "profile.collection.emotes"],
    ];
    for (const [id, key] of cats) {
      const btn = el("button", "", I18N.t(key));
      btn.type = "button";
      btn.dataset.i18n = key;
      btn.setAttribute("aria-pressed", cat === id ? "true" : "false");
      btn.addEventListener("click", () => {
        if (cat === id) return;
        cat = id;
        render();
      });
      seg.appendChild(btn);
    }
    topbar.appendChild(seg);
    if (cat === "skins") {
      const gseg = el("div", "col-seg right");
      gseg.setAttribute("role", "group");
      gseg.setAttribute("aria-label", I18N.t("profile.col.groupAria"));
      const groups = [
        ["champ", "profile.col.groupChamp"],
        ["rarity", "profile.col.groupRarity"],
      ];
      for (const [id, key] of groups) {
        const btn = el("button", "", I18N.t(key));
        btn.type = "button";
        btn.dataset.i18n = key;
        btn.setAttribute("aria-pressed", group === id ? "true" : "false");
        btn.addEventListener("click", () => {
          if (group === id) return;
          group = id;
          render();
        });
        gseg.appendChild(btn);
      }
      topbar.appendChild(gseg);
    }
  }

  let champGridHost = null;
  function renderRail() {
    rail.textContent = "";

    const sum = el("div", "col-sum");
    const b1 = el("div");
    b1.append(
      el("div", "col-sum-label", I18N.t(`profile.col.sum.${cat}`)),
      el("div", "col-sum-val", String(catList().length))
    );
    const b2 = el("div");
    if (cat === "skins") {
      const val = el("div", "col-sum-val", String(ownedChampIds().size));
      val.appendChild(el("small", "", I18N.t("profile.col.sum.champsUnit")));
      b2.append(el("div", "col-sum-label", I18N.t("profile.col.sum.champs")), val);
    } else {
      const val = el("div", "col-sum-val", String(filteredRowsCount()));
      val.appendChild(el("small", "", I18N.t("profile.col.sum.shownUnit")));
      b2.append(el("div", "col-sum-label", I18N.t("profile.col.sum.shown")), val);
    }
    sum.append(b1, b2);
    rail.appendChild(sum);

    if (cat === "skins") {
      // Rarity counts: the real distribution of owned skins. These are unfiltered on purpose,
      // a fixed figure for the rail rather than a search result.
      const grid = el("div", "col-rarity-grid");
      grid.setAttribute("role", "list");
      grid.setAttribute("aria-label", I18N.t("profile.col.rarityAria"));
      for (const r of COL_RARITY_ORDER) {
        const n = ownedSkins().filter((s) => collectionRarityBucket(s) === r).length;
        const cell = el("div", `col-rarity-cell r-${r}${n ? "" : " zero"}`);
        cell.setAttribute("role", "listitem");
        const gem = el("span", "col-gem");
        gem.setAttribute("aria-hidden", "true");
        cell.append(gem, el("b", "", String(n)), el("span", "", rarityLabel(r)));
        grid.appendChild(cell);
      }
      rail.appendChild(grid);
    }

    const search = el("input", "col-search");
    search.type = "text";
    search.autocomplete = "off";
    search.spellcheck = false;
    search.placeholder = I18N.t(cat === "skins" ? "profile.col.search.skins" : "profile.col.search.generic");
    search.setAttribute("aria-label", I18N.t("profile.col.search.generic"));
    search.value = query;
    let debounce = 0;
    search.addEventListener("input", () => {
      clearTimeout(debounce);
      debounce = setTimeout(() => {
        query = search.value;
        // Search only updates the champion picker and the catalog. The search input stays in the DOM,
        // so typing does not lose focus.
        renderChampGrid();
        renderContent();
      }, 150);
    });
    rail.appendChild(search);

    if (cat === "skins") {
      rail.appendChild(el("div", "col-rail-label", I18N.t("profile.col.champLabel")));
      champGridHost = el("div", "col-champ-grid");
      champGridHost.setAttribute("role", "group");
      champGridHost.setAttribute("aria-label", I18N.t("profile.col.champAria"));
      rail.appendChild(champGridHost);
      renderChampGrid();
    } else {
      champGridHost = null;
    }
  }

  // Champion picker: "All" plus the full list. Champions the player does not own are dimmed, and portraits load lazily.
  // The search filters the list. With no matches, the full list stays visible.
  function renderChampGrid() {
    if (!champGridHost) return;
    champGridHost.textContent = "";
    const owned = ownedChampIds();
    const all = Object.entries(LolData.champs || {})
      .map(([id, c]) => ({ id: Number(id), name: c?.name || `#${id}` }))
      .sort((a, b) => a.name.localeCompare(b.name));
    const hits = all.filter((c) => hit(c.name));
    const list = hits.length ? hits : all;

    const allBtn = el("button", "col-champ");
    allBtn.type = "button";
    allBtn.title = I18N.t("profile.col.all");
    allBtn.setAttribute("aria-pressed", champ === "all" ? "true" : "false");
    const star = el("span", "all", "✳");
    star.setAttribute("aria-hidden", "true");
    allBtn.append(star, el("span", "", I18N.t("profile.col.all")));
    allBtn.addEventListener("click", () => {
      champ = "all";
      renderChampGrid();
      renderContent();
    });
    champGridHost.appendChild(allBtn);

    for (const c of list) {
      const btn = el("button", "col-champ" + (owned.has(c.id) ? "" : " dim"));
      btn.type = "button";
      btn.title = c.name;
      btn.setAttribute("aria-pressed", champ === c.id ? "true" : "false");
      const img = imgEl(LolData.champIconUrl(c.id), "", "");
      img.loading = "lazy";
      img.decoding = "async";
      btn.append(img, el("span", "", c.name));
      btn.addEventListener("click", () => {
        champ = champ === c.id ? "all" : c.id;
        renderChampGrid();
        renderContent();
      });
      champGridHost.appendChild(btn);
    }
  }

  const iconId = (entry) => (typeof entry === "object" ? entry.id : entry);

  function filteredRowsCount() {
    if (cat === "skins") return skinRows().length;
    if (cat === "icons") return catList().filter((i) => hit(String(iconId(i)))).length;
    if (cat === "wards") return catList().filter((w) => hit(w?.name, w?.group)).length;
    return catList().filter((e) => hit(e?.name)).length;
  }

  function renderContent() {
    content.textContent = "";
    const head = el("div", "col-content-head");
    head.appendChild(el("span", "cat", I18N.t(`profile.col.cat.${cat}`)));
    const hitsEl = el("span", "hits");
    content.appendChild(head);

    let groups = [];
    let hitsText = "";
    if (cat === "skins") {
      const rows = skinRows();
      const ownedShown = rows.filter((s) => s.owned).length;
      hitsText = showAll
        ? replaceTokens(I18N.t("profile.col.hits.all"), { n: rows.length, owned: ownedShown })
        : replaceTokens(I18N.t("profile.col.hits.owned"), { n: rows.length, total: ownedSkins().length });
      const toCard = (s) => skinCard(s);
      if (group === "rarity") {
        const order = COL_RARITY_ORDER.map(rarityLabel).concat([I18N.t("profile.col.notOwned")]);
        groups = groupBy(
          rows,
          (s) => (s.owned ? rarityLabel(collectionRarityBucket(s)) : I18N.t("profile.col.notOwned")),
          order,
          toCard,
          "profile.col.unit.skins"
        );
      } else {
        const ids = champ === "all"
          ? [...new Set(rows.map((s) => Number(s.championId)))]
          : [Number(champ)];
        ids.sort((a, b) => champName(a).localeCompare(champName(b)));
        groups = groupBy(rows, (s) => champName(s.championId), ids.map(champName), toCard, "profile.col.unit.skins");
      }
      // The "show all skins" switch appears only for skins, in the sticky header.
      const sw = el("button", "col-switch");
      sw.type = "button";
      sw.setAttribute("aria-pressed", showAll ? "true" : "false");
      sw.append(document.createTextNode(I18N.t("profile.col.showAll")), el("i", ""));
      sw.querySelector("i").setAttribute("aria-hidden", "true");
      sw.addEventListener("click", toggleShowAll);
      head.append(hitsEl, sw);
      if (catalogLoading) {
        content.appendChild(stateCard("loading", "profile.tabs.collection", "profile.col.catalogLoading"));
      }
    } else if (cat === "icons") {
      const rows = catList().filter((i) => hit(String(iconId(i))));
      hitsText = replaceTokens(I18N.t("profile.col.hits.owned"), { n: rows.length, total: catList().length });
      groups = rows.length
        ? [iconsGroup(rows)]
        : [];
      head.appendChild(hitsEl);
    } else if (cat === "wards") {
      const rows = catList().filter((w) => hit(w?.name, w?.group));
      hitsText = replaceTokens(I18N.t("profile.col.hits.owned"), { n: rows.length, total: catList().length });
      groups = groupBy(rows, (w) => w?.group || I18N.t("profile.collection.wards"), null, wardCard, "profile.col.unit.wards");
      head.appendChild(hitsEl);
    } else {
      const rows = catList().filter((e) => hit(e?.name));
      hitsText = replaceTokens(I18N.t("profile.col.hits.owned"), { n: rows.length, total: catList().length });
      groups = rows.length
        ? [emotesGroup(rows)]
        : [];
      head.appendChild(hitsEl);
    }
    hitsEl.textContent = hitsText;

    if (!groups.length && !catalogLoading) {
      const empty = stateCard("nodata", "profile.tabs.collection", "profile.collection.empty", {
        labelKey: "profile.col.resetSearch",
        onClick: () => {
          query = "";
          champ = "all";
          render();
        },
      });
      empty.classList.add("profile-state");
      content.appendChild(empty);
      return;
    }
    for (const g of groups) content.appendChild(g);
  }

  function iconsGroup(rows) {
    const section = el("section", "col-group");
    section.setAttribute("aria-label", I18N.t("profile.col.cat.icons"));
    const head = el("div", "col-group-head");
    head.append(
      el("h3", "col-group-title", I18N.t("profile.col.cat.icons")),
      el("span", "col-group-count", unitLabel(rows.length, "profile.col.unit.icons"))
    );
    const grid = el("div", "col-grid tiles");
    for (const id of rows) grid.appendChild(iconCard(id));
    section.append(head, grid);
    return section;
  }

  function emotesGroup(rows) {
    const section = el("section", "col-group");
    section.setAttribute("aria-label", I18N.t("profile.collection.emotes"));
    const head = el("div", "col-group-head");
    head.append(
      el("h3", "col-group-title", I18N.t("profile.collection.emotes")),
      el("span", "col-group-count", unitLabel(rows.length, "profile.col.unit.emotes"))
    );
    const grid = el("div", "col-grid tiles");
    for (const e of rows) grid.appendChild(emoteCard(e));
    section.append(head, grid);
    return section;
  }

  // The catalog is fetched on the first toggle, then served from the session cache.
  function toggleShowAll() {
    showAll = !showAll;
    if (showAll && catalogRows == null && !catalogLoading) {
      catalogLoading = true;
      renderContent();
      fetchCollection(puuid, true).then(({ data: full, error }) => {
        catalogLoading = false;
        if (!wrap.isConnected) return;
        if (!error && Array.isArray(full?.catalog)) catalogRows = full.catalog;
        else catalogRows = []; // Catalog unavailable: the owned items stay visible
        renderContent();
      });
      return;
    }
    renderContent();
  }

  function render() {
    renderTopbar();
    renderRail();
    renderContent();
  }

  // Loading state first, then the data. Abort guards use wrap.isConnected:
  // a sub-tab switch removes the whole view, so no sequence counter is needed.
  content.appendChild(stateCard("loading", "profile.tabs.collection", "profile.collection.loading"));
  fetchCollection(puuid).then(({ data: d, error }) => {
    if (!wrap.isConnected) return;
    if (error) {
      content.textContent = "";
      content.appendChild(stateCard("unavailable", "profile.tabs.collection", "profile.collection.unavailable"));
      log(`Sammlung: ${error}`);
      return;
    }
    data = d && typeof d === "object" ? d : null;
    if (!data || !Object.keys(data).length) {
      content.textContent = "";
      content.appendChild(stateCard("nodata", "profile.tabs.collection", "profile.collection.empty"));
      return;
    }
    render();
  });
  return wrap;
}
