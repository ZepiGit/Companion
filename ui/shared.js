// Shared item DB and gold logic for the main window and the overlay.
// AppStorage mirrors the SQLite state synchronously across all windows.
const LolData = {
  items: null, // id -> { name, gold, from: [ids], image }
  nameIndex: null, // normalized name -> IDs (context decides, no aliases)
  localeFile: null, // item locale currently loaded
  metaLocaleFile: null, // champion, rune and spell locale currently loaded
  version: null, // latest Data Dragon asset patch, NOT the statistics patch
  itemVersion: null, // item snapshot installed atomically
  metaVersion: null, // champion, rune and spell snapshot installed atomically

  // One shared calibration contract for settings and the game window.
  loadingCalibration() {
    const value = this.readJSON("loadingCalibration_v1", {});
    const bounded = (key, min, max, fallback) => Number.isFinite(value?.[key]) ? Math.min(max, Math.max(min, value[key])) : fallback;
    return { enabled: value?.enabled === true, scale: bounded("scale", 25, 200, 100), x: bounded("x", -50, 50, 0), y: bounded("y", -50, 50, 0) };
  },

  normalize(s) {
    return s.toLowerCase().replace(/['’\s\-.]/g, "");
  },

  // Providers use different names for the same lane. Shared normalization stops cache or API variants from
  // bypassing the role filter (BOT/BOTTOM = ADC, UTILITY = SUPPORT, MIDDLE = MID).
  normalizeRole(value) {
    const role = String(value || "").trim().toUpperCase();
    if (role === "BOT" || role === "BOTTOM") return "ADC";
    if (role === "UTILITY") return "SUPPORT";
    if (role === "MIDDLE") return "MID";
    return role;
  },

  // Same contract as game_context.rs. Shared JSON cases are tested on both sides.
  normalizeContext(input = {}) {
    const queueId = Number.isInteger(input.queueId) ? input.queueId : null;
    const gameMode = typeof input.gameMode === "string" ? input.gameMode : "";
    const raw = gameMode.trim().toUpperCase();
    const queued = [400, 420, 430, 440, 480, 490, 700, 830, 840, 850, 870, 880, 890].includes(queueId) ? "RIFT"
      : [450, 720].includes(queueId) ? "ARAM" : [2400, 3270].includes(queueId) ? "MAYHEM"
      : [1700, 1710, 1740].includes(queueId) ? "ARENA" : queueId == null ? "" : "UNKNOWN";
    const named = raw === "SWIFTPLAY" && queueId === 480 ? "RIFT"
      : ({ CLASSIC: "RIFT", RIFT: "RIFT", SR: "RIFT", ARAM: "ARAM", KIWI: "MAYHEM", MAYHEM: "MAYHEM", CHERRY: "ARENA", ARENA: "ARENA", "": "" })[raw] ?? "UNKNOWN";
    const mode = queued ? ((named === "" || queued === named || (queued === "MAYHEM" && named === "ARAM")) ? queued : "UNKNOWN")
      : raw === "CLASSIC" && input.mapId === 11 ? "RIFT"
      : named && named !== "RIFT" ? named : "UNKNOWN";
    const role = this.normalizeRole(input.position);
    const text = key => typeof input[key] === "string" ? input[key] : null;
    return { championId: Number.isInteger(input.championId) && input.championId > 0 ? input.championId : null,
      mode, queueId, gameMode, modeVariant: text("modeVariant"), mapId: Number.isInteger(input.mapId) ? input.mapId : null,
      role: mode === "RIFT" && ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"].includes(role) ? role : null,
      region: text("region"), tier: text("tier"), sourcePatch: text("sourcePatch"), assetVersion: text("assetVersion"),
      runesApplicable: mode === "RIFT" || mode === "ARAM", augmentsApplicable: mode === "MAYHEM" || mode === "ARENA" };
  },
  modeLabel(context) {
    const mode = typeof context === "string" ? context.toUpperCase() : this.normalizeContext(context).mode;
    const key = { RIFT: "queue.rift", ARAM: "queue.aram", MAYHEM: "queue.mayhem", ARENA: "queue.arena" }[mode] || "queue.unknown";
    return typeof I18N !== "undefined" ? I18N.t(key) : mode;
  },

  // Derives the enemy bot duo from the champ select enemy positions (theirTeam[].assignedPosition).
  // This works before the game starts. Input has the shape of the champ-select `enemyPositions` event:
  //   [{ championId, name, position }]  (position e.g. BOTTOM, UTILITY or "")
  // Returns { carry, support, pair }, or null when carry or support is missing.
  deriveBotDuo(positions) {
    if (!Array.isArray(positions)) return null;
    let carry = null;
    let support = null;
    for (const p of positions) {
      const pos = this.normalizeRole(p?.position);
      if (pos === "ADC" && !carry) carry = p;
      else if (pos === "SUPPORT" && !support) support = p;
    }
    if (!carry || !support) return null;
    return { carry, support, pair: [carry, support] };
  },

  // Pure, testable view of matchup data. Counters must belong to the active lane. In the bot lane, duo synergies
  // come only from real support entries. ARAM and Arena have no lane semantics.
  scopeMatchups(data, activeRole) {
    if (!data) return { role: "", synergies: [], favored: [], counters: [], matchups: [] };
    const role = this.normalizeRole(activeRole || data.position);
    const roleMatches = (item) => {
      const itemRole = this.normalizeRole(item?.position || data.position);
      return !role || role === "ARAM" || role === "ARENA" || itemRole === role;
    };
    const favored = (Array.isArray(data.favored) ? data.favored : []).filter(roleMatches);
    const counters = (Array.isArray(data.counters) ? data.counters : []).filter(roleMatches);
    // The full lane list (since the draft board). Older cache entries lack it, so it is empty and callers fall
    // back to favored and counters.
    const matchups = (Array.isArray(data.matchups) ? data.matchups : []).filter(roleMatches);
    const rawSynergies = Array.isArray(data.synergies) ? data.synergies : [];
    const synergies = role === "ADC"
      ? rawSynergies.filter((item) => this.normalizeRole(item?.position) === "SUPPORT")
      : rawSynergies;
    return { role, synergies, favored, counters, matchups };
  },

  // Win-rate lookup for specific opponents: championId → { winRate, games }. Source order is the full lane list,
  // then favored, then counters, and the first match wins. Opponents with no entry are absent from the object
  // (the UI shows a dash, never an invented value). Pure and testable.
  matchupWinRates(data, activeRole) {
    const scoped = this.scopeMatchups(data, activeRole);
    const out = {};
    for (const list of [scoped.matchups, scoped.favored, scoped.counters]) {
      for (const entry of list) {
        const id = Number(entry?.championId);
        if (!id || out[id] || !Number.isFinite(Number(entry.winRate))) continue;
        out[id] = { winRate: Number(entry.winRate), games: Number(entry.games) || 0 };
      }
    }
    return out;
  },

  // Lane opponents for the player's own pick, from the champ select enemy positions (`enemyPositions`,
  // theirTeam[].assignedPosition). Solo lanes return the opponent in the same lane. ADC and support return the
  // enemy bot duo (carry first). Without lane semantics (ARAM, Arena, blind pick with no assignment) it returns [].
  // Pure and testable. The order is deterministic.
  laneOpponents(role, enemyPositions) {
    const mine = this.normalizeRole(role);
    if (!mine || !Array.isArray(enemyPositions)) return [];
    const wanted = mine === "ADC" || mine === "SUPPORT" ? ["ADC", "SUPPORT"] : [mine];
    const out = [];
    for (const want of wanted) {
      for (const entry of enemyPositions) {
        if (!entry || !Number(entry.championId)) continue;
        if (this.normalizeRole(entry.position) === want) {
          out.push({ championId: Number(entry.championId), name: entry.name || "", role: want });
        }
      }
    }
    return out;
  },

  // Trait comparison of both teams for the draft board: one row per trait, with both counts and the sign of the
  // lead (1 = we lead, −1 = enemy leads, 0 = equal). If a team is missing entirely, it returns null and the block
  // is hidden. A count of 0 is real information and is kept.
  draftTraitCompare(ally, enemy) {
    const allyRows = this.draftTraitRows(ally);
    const enemyRows = this.draftTraitRows(enemy);
    if (!allyRows || !enemyRows) return null;
    return allyRows.map((row, i) => {
      const a = row.count;
      const e = enemyRows[i].count;
      return { key: row.key, ally: a, enemy: e, edge: a > e ? 1 : a < e ? -1 : 0 };
    });
  },

  // Maps a Riot locale (en_GB, de_DE, …) to the DB locales. German, Spanish and Korean have their own
  // entries. Anything else falls back to en_US.
  mapLocale(riotLocale) {
    const locale = String(riotLocale || "").toLowerCase();
    if (locale.startsWith("de")) return "de_DE";
    if (locale.startsWith("es")) return "es_ES";
    if (locale.startsWith("ko")) return "ko_KR";
    return "en_US";
  },

  // The manifest changes; assets are immutable per patch and locale.
  VERSION_TTL_MS: 6 * 60 * 60 * 1000,
  REVALIDATE_BACKOFF_MS: 60 * 1000,

  fetchJson(url, { cache, attempts = 3 } = {}) {
    this._jsonLoading ||= new Map();
    this._retryAfter ||= new Map();
    if (this._jsonLoading.has(url)) return this._jsonLoading.get(url);
    const immutable = /\/cdn\/\d+\.\d+\.\d+\//.test(url) || /raw\.communitydragon\.org\/\d+\.\d+\//.test(url);
    const task = (async () => {
      const maxAttempts = Math.max(1, Math.min(3, attempts));
      for (let attempt = 0; attempt < maxAttempts; attempt++) {
        const wait = Math.max(0, (this._retryAfter.get(url) || 0) - Date.now());
        if (wait > 10000) {
          const error = new Error(`CDN Retry-After: ${url}`);
          error.retryAt = this._retryAfter.get(url);
          throw error;
        }
        if (wait || attempt) await new Promise(resolve => setTimeout(resolve, Math.max(wait, attempt ? [0, 350, 900][attempt] : 0)));
        let timeout = null;
        try {
          const controller = typeof AbortController !== "undefined" ? new AbortController() : null;
          if (controller) timeout = setTimeout(() => controller.abort(), 10000);
          const response = await fetch(url, { cache: cache || (immutable ? "force-cache" : "no-cache"), signal: controller?.signal });
          if (!response.ok) {
            const error = new Error(`CDN HTTP ${response.status}: ${url}`);
            error.status = response.status;
            error.retryable = response.status === 408 || response.status === 429 || response.status >= 500;
            if (response.status === 429 || response.status === 503) {
              const header = response.headers?.get("Retry-After");
              const seconds = header == null ? NaN : Number(header);
              const delay = Number.isFinite(seconds) ? Math.max(0, seconds * 1000) : Math.max(0, Date.parse(header) - Date.now());
              error.retryAt = Date.now() + (Number.isFinite(delay) ? delay : 1000);
              this._retryAfter.set(url, error.retryAt);
            }
            throw error;
          }
          try {
            const data = await response.json();
            this._retryAfter.delete(url);
            return data;
          } catch (cause) {
            const error = new Error(`CDN JSON ungueltig: ${url}`, { cause });
            error.retryable = false;
            throw error;
          }
        } catch (error) {
          if (error?.retryable === false || attempt === maxAttempts - 1 || error?.retryAt > Date.now() + 10000) throw error;
        } finally {
          if (timeout != null) clearTimeout(timeout);
        }
      }
    })();
    this._jsonLoading.set(url, task);
    task.finally(() => { if (this._jsonLoading.get(url) === task) this._jsonLoading.delete(url); }).catch(() => {});
    return task;
  },

  loadVersion() {
    if (this._versionLoading) return this._versionLoading;
    if (Date.now() < (this._versionNextCheck || 0)) {
      if (this.version) return Promise.resolve(this.version);
      return Promise.reject(this._versionError || new Error("Data-Dragon-Version nicht verfügbar"));
    }
    const task = this.fetchJson("https://ddragon.leagueoflegends.com/api/versions.json", { cache: "no-cache" })
      .then(versions => {
        const version = Array.isArray(versions) ? String(versions[0] || "").trim() : "";
        if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error("Data Dragon lieferte keine gueltige Patch-Version");
        this.version = version;
        this.versions = versions.filter(value => typeof value === "string" && /^\d+\.\d+\.\d+$/.test(value));
        this._versionError = null;
        this._versionNextCheck = Date.now() + this.VERSION_TTL_MS;
        this.versionStatus = { state: "available", version, checkedAt: Date.now() };
        if (this.itemVersion && this.itemVersion !== version) this.itemStatus = { ...this.itemStatus, state: "stale" };
        if (this.metaVersion && this.metaVersion !== version) this.metaStatus = { ...this.metaStatus, state: "stale" };
        return version;
      })
      .catch(error => {
        this._versionError = error;
        this._versionNextCheck = Math.max(Date.now() + this.REVALIDATE_BACKOFF_MS, error.retryAt || 0);
        this.versionStatus = { ...this.versionStatus, state: this.version ? "stale" : "unavailable", version: this.version, error: String(error) };
        if (this.items) this.itemStatus = { ...this.itemStatus, state: "stale" };
        if (this.metaVersion) this.metaStatus = { ...this.metaStatus, state: "stale" };
        if (this.version) return this.version;
        throw error;
      })
      .finally(() => { if (this._versionLoading === task) this._versionLoading = null; });
    this._versionLoading = task;
    return task;
  },

  // Never treat the previously loaded locale as the requested one.
  requestedLocale() {
    return this.mapLocale(AppStorage.getItem("locale_v1") || navigator.language);
  },
  setLocale(riotLocale, onReady, onError) {
    AppStorage.setItem("locale_v1", riotLocale);
    this.load(onReady, onError);
    this.loadMeta().catch(error => onError?.(error));
  },

  // Two optional, versioned catalogs. No /latest and no retry timer.
  // Failures are cached briefly per patch so render calls do not flood the network.
  loadItemEvidence(version) {
    const patch = version.split(".").slice(0, 2).join(".");
    this._itemEvidence ||= new Map();
    const cached = this._itemEvidence.get(patch);
    if (cached && Date.now() < cached.until) return cached.task;
    const root = `https://raw.communitydragon.org/${patch}`;
    const urls = [`${root}/plugins/rcp-be-lol-game-data/global/default/v1/items.json`, `${root}/game/items.cdtb.bin.json`];
    const entry = { until: Infinity, task: null };
    entry.task = Promise.allSettled(urls.map(url => this.fetchJson(url, { attempts: 1 }))).then(results => {
      const pluginValid = results[0].status === "fulfilled" && Array.isArray(results[0].value) && results[0].value.length > 0;
      const catalogValid = results[1].status === "fulfilled" && results[1].value && !Array.isArray(results[1].value)
        && Object.values(results[1].value).some(row => row?.__type === "ItemData");
      // Keep successful patch-bound evidence when a fetch fails temporarily.
      const plugin = pluginValid ? results[0].value : cached?.value?.plugin || [];
      const catalog = catalogValid ? results[1].value : cached?.value?.catalog || {};
      const complete = plugin.length > 0 && Object.values(catalog).some(row => row?.__type === "ItemData");
      entry.until = Date.now() + (pluginValid && catalogValid ? this.VERSION_TTL_MS : this.REVALIDATE_BACKOFF_MS);
      entry.value = { plugin, catalog, patch, urls, complete, revalidateAt: entry.until };
      return entry.value;
    });
    this._itemEvidence.set(patch, entry);
    // Keep only the active and newest snapshots. Old IDs stay in the item DB.
    if (this._itemEvidence.size > 2) this._itemEvidence.delete(this._itemEvidence.keys().next().value);
    return entry.task;
  },

  normalizeItemData(data, evidence, version, locale) {
    if (!data?.data || typeof data.data !== "object" || Array.isArray(data.data) || !Object.keys(data.data).length || (data.version && data.version !== version)) throw new Error("Data Dragon item.json ohne passenden Datensatz");
    const matched = evidence?.patch === version.split(".").slice(0, 2).join(".");
    const plugin = new Map((matched ? evidence.plugin || [] : []).map(row => [Number(row.id), row]));
    const items = {};
    const nameIndex = {};
    for (const [id, raw] of Object.entries(data.data)) {
      if (!raw || typeof raw.name !== "string" || !raw.gold || !Number.isFinite(raw.gold.total)) throw new Error(`Ungültiges Item ${id}`);
      const extra = plugin.get(Number(id));
      const bin = matched ? evidence?.catalog?.[`Items/${id}`] : null;
      const verified = bin?.__type === "ItemData" && bin.itemID === Number(id);
      // Patch 16.18: the project_jade icon and markup mean League Classic, not KIWI.
      const jade = /project_jade/i.test(extra?.iconPath || "") || /<jade[a-z]*/i.test(raw.description || "");
      const tags = Array.isArray(raw.tags) ? raw.tags : [];
      const consumable = raw.consumed === true || tags.includes("Consumable");
      const specialRecipe = Number(extra?.specialRecipe) || 0;
      const offer = raw.maps?.["30"] === true && verified && bin.epicness === 9 && bin.mRequiredLevel === 99 && !consumable;
      const inStore = raw.inStore !== false && extra?.inStore !== false;
      const purchasable = raw.gold.purchasable === true && inStore;
      // Data Dragon covers normal Rift and ARAM purchases itself. A missing optional
      // catalog is not counter-evidence; an existing ItemData restriction still applies.
      const catalogPurchase = verified && bin.mItemDataAvailability?.mInStore === true
        && (bin.mRequiredLevel || 0) < 99 && bin.epicness !== 9;
      const acquisition = offer ? "arena-offer" : specialRecipe > 0 && !purchasable ? "transformation"
        : purchasable && (!verified || catalogPurchase) ? "purchase" : "unavailable";
      items[id] = {
        name: raw.name, gold: raw.gold.total, image: raw.image?.full,
        maps: { ...(raw.maps || {}) }, sr: raw.maps?.["11"] === true,
        from: (raw.from || []).map(Number), specialRecipe,
        final: !(raw.into && raw.into.length) || (tags.includes("Boots") && raw.gold.total >= 900),
        purchasable, inStore,
        tags, consumable, requiredChampion: raw.requiredChampion || extra?.requiredChampion || null,
        requiredAlly: extra?.requiredAlly || null, modeVariant: jade ? "project_jade" : null,
        acquisition, assetVersion: version, locale,
        provenance: { schema: "dd-item+cdragon-itemdata-v1", dataDragon: `https://ddragon.leagueoflegends.com/cdn/${version}/data/${locale}/item.json`,
          cdragonPatch: evidence?.patch || null, plugin: extra ? evidence.urls?.[0] || null : null,
          catalog: verified ? evidence.urls?.[1] || null : null, variantKnown: typeof extra?.iconPath === "string" && extra.iconPath.length > 0,
          epicness: verified ? bin.epicness ?? null : null, requiredLevel: verified ? bin.mRequiredLevel ?? 0 : null },
      };
      const name = this.normalize(raw.name);
      (nameIndex[name] ||= []).push(Number(id));
    }
    return { items, nameIndex };
  },
  async load(onReady, onError) {
    const locale = this.requestedLocale();
    let version = null;
    try {
      version = await this.loadVersion();
      if (locale !== this.requestedLocale()) return;
      const key = version + ":" + locale;
      this._itemDesiredKey = key;
      if (this.itemVersion === version && this.localeFile === locale && Date.now() < (this._itemNextCheck || 0)) {
        this.itemStatus = { ...this.itemStatus, state: this.versionStatus?.state === "stale" ? "stale" : this.itemStatus.evidenceComplete ? "available" : "partial" };
        onReady?.(version, Object.keys(this.items).length);
        return;
      }
      if (this._itemFailedKey === key && Date.now() < (this._itemFailedUntil || 0)) {
        if (this.items) onReady?.(this.itemVersion, Object.keys(this.items).length);
        return;
      }
      this._itemLoads ||= new Map();
      let task = this._itemLoads.get(key);
      if (!task) {
        task = (async () => {
          // On cold start, try at most the direct manifest predecessor.
          // A good snapshot that is already loaded is never replaced on failure.
          const previous = !this.itemVersion && this.versions?.find(candidate => candidate !== version);
          const candidates = previous ? [version, previous] : [version];
          let next, evidence, loadedVersion, currentError;
          for (const candidate of candidates) {
            try {
              const [data, metadata] = await Promise.all([
                this.fetchJson("https://ddragon.leagueoflegends.com/cdn/" + candidate + "/data/" + locale + "/item.json"),
                this.loadItemEvidence(candidate),
              ]);
              next = this.normalizeItemData(data, metadata, candidate, locale);
              evidence = metadata;
              loadedVersion = candidate;
              break;
            } catch (error) {
              currentError ||= error;
              if (candidate === candidates[candidates.length - 1]) throw currentError;
            }
          }
          if (this._itemDesiredKey !== key || locale !== this.requestedLocale() || version !== this.version) return;
          // Historic IDs stay readable but never count as new shop evidence.
          this.items = { ...(this.items || {}), ...next.items };
          this.nameIndex = next.nameIndex;
          this.localeFile = locale;
          this.itemVersion = loadedVersion;
          const fallback = loadedVersion !== version;
          this.itemStatus = { state: fallback || this.versionStatus?.state === "stale" ? "stale" : evidence.complete ? "available" : "partial", version: loadedVersion, locale, loadedAt: Date.now(), evidenceComplete: evidence.complete, ...(fallback ? { error: String(currentError) } : {}) };
          this._itemNextCheck = evidence.revalidateAt || Date.now() + (evidence.complete ? this.VERSION_TTL_MS : this.REVALIDATE_BACKOFF_MS);
          this._itemFailedKey = fallback ? key : null;
          this._itemFailedUntil = fallback ? Math.max(Date.now() + this.REVALIDATE_BACKOFF_MS, currentError?.retryAt || 0) : 0;
        })().finally(() => this._itemLoads.delete(key));
        this._itemLoads.set(key, task);
      }
      await task;
      if (this._itemDesiredKey === key && locale === this.requestedLocale() && version === this.version) onReady?.(this.itemVersion, Object.keys(this.items).length);
    } catch (error) {
      if (locale !== this.requestedLocale() || (version && version !== this.version)) return;
      this._itemFailedKey = this.version + ":" + locale;
      this._itemFailedUntil = Math.max(Date.now() + this.REVALIDATE_BACKOFF_MS, error.retryAt || 0);
      this.itemStatus = { ...this.itemStatus, state: this.items ? "stale" : "unavailable", error: String(error) };
      if (this.items) onReady?.(this.itemVersion, Object.keys(this.items).length);
      onError?.(error);
    }
  },

  // Item icon URL from Data Dragon. Null while the DB or version is not loaded.
  iconUrl(id) {
    const img = this.items?.[id]?.image;
    const version = this.items?.[id]?.assetVersion || this.itemVersion || this.version;
    return img && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/item/${img}`
      : null;
  },

  // Shared overlay background color for the main-window preview and the native
  // overlay. Light themes need at least 92 % opacity over the dark game so text
  // and icons stay WCAG AA readable.
  overlayBgColor(pct) {
    const value = getComputedStyle(document.documentElement).getPropertyValue("--bg2").trim();
    const match = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(value);
    const [r, g, b] = match
      ? [parseInt(match[1], 16), parseInt(match[2], 16), parseInt(match[3], 16)]
      : [17, 17, 24];
    const luma = 0.299 * r + 0.587 * g + 0.114 * b;
    const effectivePct = luma > 180 ? Math.max(pct, 92) : pct;
    return `rgba(${r}, ${g}, ${b}, ${effectivePct / 100})`;
  },

  // Item icon URL built from the ID alone (Data Dragon names item images `{id}.png`).
  // Needs only the patch (LolData.version), not the full item DB, so match details
  // show icons even before item.json has loaded.
  itemIconUrl(id) {
    const itemId = Number(id);
    const version = this.items?.[itemId]?.assetVersion || this.itemVersion || this.version;
    return Number.isInteger(itemId) && itemId > 0 && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/item/${itemId}.png`
      : null;
  },

  // Each profile appears at most once. Cards stay distinguishable despite shared
  // Mayhem items, and unclassified builds fall back to their build number.
  buildProfileKeys(builds) {
    if (!Array.isArray(builds)) return [];
    if (!this.items) return builds.map(() => null);
    const profiles = [
      { key: "ap", tags: ["SpellDamage"] },
      { key: "ad", tags: ["Damage"] },
      { key: "crit", tags: ["CriticalStrike"] },
      { key: "attackspeed", tags: ["AttackSpeed"] },
      { key: "tank", tags: ["Health", "Armor", "SpellBlock"] },
      { key: "sustain", tags: ["LifeSteal", "SpellVamp", "HealthRegen"] },
      { key: "pen", tags: ["ArmorPenetration", "MagicPenetration"] },
      { key: "haste", tags: ["AbilityHaste", "CooldownReduction"] },
    ];
    const assigned = new Set();
    return builds.map((build) => {
      const ids = Array.isArray(build?.ids) ? build.ids : [];
      const matches = profiles
        .map((profile, order) => ({
          ...profile,
          order,
          score: ids.filter((id) => {
            const tags = this.items[id]?.tags || [];
            // Magic items never count as AD, even when Data Dragon tags them with both.
            // Otherwise AD would displace the more specific AP profile.
            if (profile.key === "ad" && tags.includes("SpellDamage")) return false;
            return profile.tags.some((tag) => tags.includes(tag));
          }).length,
        }))
        .filter((profile) => profile.score > 0 && !assigned.has(profile.key))
        .sort((left, right) => right.score - left.score || left.order - right.order);
      const key = matches[0]?.key || null;
      if (key) assigned.add(key);
      return key;
    });
  },

  champs: null, // numeric ID -> { slug, name }
  runes: null, // runeId -> { icon, name }; also tree IDs (8000…)
  runeTrees: null, // raw runesReforged response: tree -> slots -> runes (for the rune board)
  spells: null, // numeric spell ID -> { img, name }

  // Stat shards are not in runesReforged. Since patch 14.2 each of the three rows
  // has exactly three options. Repeated IDs across rows are part of the Riot
  // contract and must not be deduplicated.
  SHARDS: {
    5001: "HP-Skal.", 5002: "Rüstung", 5003: "MR", 5005: "AS",
    5007: "Fähigkeits-Tempo", 5008: "Adaptive Kraft", 5010: "Tempo",
    5011: "HP", 5013: "Zähigkeit",
  },
  SHARD_ROWS: [
    [5008, 5005, 5007],
    [5008, 5010, 5001],
    [5011, 5013, 5001],
  ],
  // Official Data Dragon file names. Rune shards no longer need the unversioned
  // raw.communitydragon fallback. The source canary checks all nine URLs against
  // the DDragon CDN.
  SHARD_ICON_FILES: {
    5001: "StatModsHealthPlusIcon.png",
    5002: "StatModsArmorIcon.png",
    5003: "StatModsMagicResIcon.png",
    5005: "StatModsAttackSpeedIcon.png",
    5007: "StatModsCDRScalingIcon.png",
    5008: "StatModsAdaptiveForceIcon.png",
    5010: "StatModsMovementSpeedIcon.png",
    5011: "StatModsHealthScalingIcon.png",
    5013: "StatModsTenacityIcon.png",
  },
  // Removed or renamed runes stay in the local match history. Data Dragon still
  // serves their images, but they are no longer in the current runesReforged index.
  // This small compatibility map prevents empty icons without mapping old IDs
  // onto new runes.
  LEGACY_RUNES: {
    8120: { icon: "perk-images/Styles/Domination/DarkHarvest/DarkHarvest.png", name: "Dark Harvest", tree: 8100 },
    8136: { icon: "perk-images/Styles/Domination/HailOfBlades/HailOfBlades.png", name: "Hail of Blades", tree: 8100 },
    8123: { icon: "perk-images/Styles/Domination/TasteOfBlood/GreenTerror_TasteOfBlood.png", name: "Taste of Blood", tree: 8100 },
    8138: { icon: "perk-images/Styles/Domination/EyeballCollection/EyeballCollection.png", name: "Eyeball Collection", tree: 8100 },
    8142: { icon: "perk-images/Styles/Domination/RelentlessHunter/RelentlessHunter.png", name: "Relentless Hunter", tree: 8100 },
    8146: { icon: "perk-images/Styles/Domination/UltimateHunter/UltimateHunter.png", name: "Ultimate Hunter", tree: 8100 },
  },

  async loadMeta() {
    const loc = this.requestedLocale();
    const version = await this.loadVersion();
    if (loc !== this.requestedLocale()) return;
    const key = `${version}:${loc}`;
    this._metaDesiredKey = key;
    if (this.metaVersion === version && this.metaLocaleFile === loc && this.champs && this.runes && this.spells) {
      this.metaStatus = { ...this.metaStatus, state: this.versionStatus?.state === "stale" ? "stale" : "available" };
      return;
    }
    if (this._metaLoading && this._metaLoadingKey === key) return this._metaLoading;
    if (this._metaFailedKey === key && Date.now() < (this._metaFailedUntil || 0)) {
      if (this.metaVersion && this.metaLocaleFile === loc) return;
      throw this._metaError;
    }
    const task = (async () => {
      // On cold start, try at most the direct manifest predecessor.
      // All three categories must come from the same patch and locale.
      const previous = !this.metaVersion && this.versions?.find(candidate => candidate !== version);
      const candidates = previous ? [version, previous] : [version];
      let currentError;
      for (const candidate of candidates) {
        try {
          const jobs = [
            ["champs", this.fetchJson(`https://ddragon.leagueoflegends.com/cdn/${candidate}/data/${loc}/championFull.json`)],
            ["runes", this.fetchJson(`https://ddragon.leagueoflegends.com/cdn/${candidate}/data/${loc}/runesReforged.json`)],
            ["spells", this.fetchJson(`https://ddragon.leagueoflegends.com/cdn/${candidate}/data/${loc}/summoner.json`)],
          ];
          const settled = await Promise.allSettled(jobs.map(([, promise]) => promise));
          const failures = [];
          let retryAt = 0;
          const next = {};
          settled.forEach((result, index) => {
            const kind = jobs[index][0];
            if (result.status === "rejected") {
              failures.push(`${kind}: ${result.reason}`);
              retryAt = Math.max(retryAt, result.reason?.retryAt || 0);
              return;
            }
            const data = result.value;
            if (data?.version && data.version !== candidate) {
              failures.push(`${kind}: Assetversion stimmt nicht überein`);
              return;
            }
            if (kind === "champs") {
              if (!data?.data || typeof data.data !== "object") {
                failures.push("champs: data-Objekt fehlt");
                return;
              }
              const champs = {};
              for (const c of Object.values(data.data)) {
                const id = Number(c.key);
                if (!Number.isInteger(id) || !c.id || !c.name) continue;
                const abilities = {};
                ["Q", "W", "E", "R"].forEach((key, abilityIndex) => {
                  const file = c.spells?.[abilityIndex]?.image?.full;
                  if (typeof file === "string" && file) abilities[key] = file;
                });
                champs[id] = {
                  slug: c.id,
                  name: c.name,
                  title: c.title,
                  blurb: c.blurb,
                  tags: c.tags || [],
                  info: c.info || null,
                  stats: c.stats || null,
                  abilities,
                };
              }
              if (Object.keys(champs).length) next.champs = champs;
              else failures.push("champs: leere Champion-Liste");
            } else if (kind === "runes") {
              if (!Array.isArray(data) || !data.length) {
                failures.push("runes: leere Baum-Liste");
                return;
              }
              const runes = {};
              next.runeTrees = data;
              for (const tree of data) {
                runes[tree.id] = { icon: tree.icon, name: tree.name };
                for (const slot of tree.slots || []) {
                  for (const rune of slot.runes || []) {
                    runes[rune.id] = { icon: rune.icon, name: rune.name, tree: tree.id };
                  }
                }
              }
              for (const [id, legacy] of Object.entries(this.LEGACY_RUNES)) {
                if (!runes[id]) runes[id] = legacy;
              }
              next.runes = runes;
            } else if (kind === "spells") {
              if (!data?.data || typeof data.data !== "object") {
                failures.push("spells: data-Objekt fehlt");
                return;
              }
              const spells = {};
              for (const spell of Object.values(data.data)) {
                const id = Number(spell.key);
                const img = spell.image?.full;
                if (Number.isInteger(id) && img) spells[id] = { img, name: spell.name };
              }
              if (Object.keys(spells).length) next.spells = spells;
              else failures.push("spells: leere Zauberliste");
            }
          });
          if (this._metaDesiredKey !== key || this.version !== version || this.requestedLocale() !== loc) return;
          if (failures.length) {
            const error = new Error(failures.join(" | "));
            error.retryAt = retryAt;
            throw error;
          }
          // Never mix languages or patches, even when some fetches failed.
          this.champs = next.champs;
          this.runes = next.runes;
          this.runeTrees = next.runeTrees;
          this.spells = next.spells;
          this._champIndex = null;
          this.metaVersion = candidate;
          this.metaLocaleFile = loc;
          const fallback = candidate !== version;
          this.metaStatus = { state: fallback || this.versionStatus?.state === "stale" ? "stale" : "available", version: candidate, locale: loc, loadedAt: Date.now(), ...(fallback ? { error: String(currentError) } : {}) };
          this._metaError = fallback ? currentError : null;
          this._metaFailedKey = fallback ? key : null;
          this._metaFailedUntil = fallback ? Math.max(Date.now() + this.REVALIDATE_BACKOFF_MS, currentError?.retryAt || 0) : 0;
          return;
        } catch (error) {
          if (this._metaDesiredKey !== key || this.version !== version || this.requestedLocale() !== loc) return;
          currentError ||= error;
        }
      }
      throw currentError;
    })().catch(error => {
      if (this._metaDesiredKey !== key || this.version !== version || this.requestedLocale() !== loc) return;
      this._metaError = error;
      this._metaFailedKey = key;
      this._metaFailedUntil = Math.max(Date.now() + this.REVALIDATE_BACKOFF_MS, error.retryAt || 0);
      this.metaStatus = { ...this.metaStatus, state: this.metaVersion ? "stale" : "unavailable", error: String(error) };
      throw error;
    }).finally(() => {
      if (this._metaLoading === task) this._metaLoading = null;
    });
    this._metaLoading = task;
    this._metaLoadingKey = key;
    return task;
  },

  // Resolve a champion by numeric ID (this.champs), or null.
  // JADE special-mode matches (gameMode JADE, queueId 4310) report championIds
  // with a +60000 offset (seen in the user DB: 60015 = Sivir, 60081 = Ezreal).
  // Data Dragon does not know these IDs. The offset covers a second champion
  // rotation, so the base ID (id - 60000) is used for the name and icon.
  champById(championId) {
    const id = Number(championId);
    if (Number.isInteger(id) && this.champs?.[id]) return this.champs[id];
    if (Number.isInteger(id) && id >= 60000 && id <= 60999) {
      const base = this.champs?.[id - 60000];
      if (base) return base;
    }
    return null;
  },

  champIconUrl(championId) {
    const c = this.champById(championId);
    const version = this.metaVersion || this.version;
    return c && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/champion/${c.slug}.png`
      : null;
  },

  // Ability icons come only from championFull.json. Many champions use internal
  // file names (NautilusAnchorDrag.png instead of NautilusQ.png). A guessed slug
  // would end as a 403 or broken image.
  abilityIconUrl(championOrId, key) {
    const champion = championOrId && typeof championOrId === "object"
      ? championOrId
      : this.champById(championOrId);
    const file = champion?.abilities?.[String(key || "").toUpperCase()];
    const version = this.metaVersion || this.version;
    return file && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/spell/${file}`
      : null;
  },

  runeIconUrl(runeId) {
    const r = this.runes?.[runeId];
    return r ? `https://ddragon.leagueoflegends.com/cdn/img/${r.icon}` : null;
  },

  // Stat shard icons live on the official Data Dragon CDN, even though
  // runesReforged does not index them. Null means the UI shows a text fallback.
  runeShardIconUrl(id) {
    const file = this.SHARD_ICON_FILES[id];
    return file
      ? `https://ddragon.leagueoflegends.com/cdn/img/perk-images/StatMods/${file}`
      : null;
  },

  spellIconUrl(spellId) {
    const s = this.spells?.[spellId];
    const version = this.metaVersion || this.version;
    return s && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/spell/${s.img}`
      : null;
  },

  // One ID contract for search, imports, recommendations, and live purchase targets.
  // sourcePatch is statistics provenance and must never be treated as assetVersion.
  itemAvailability(id, context, purpose = "recommendation") {
    const deny = (reason, acquisition = "unavailable") => ({ legal: false, acquisition, reason });
    const ctx = context && ["RIFT", "ARAM", "MAYHEM", "ARENA"].includes(context.mode)
      ? context : this.normalizeContext(context || {});
    const map = { RIFT: 11, ARAM: 12, MAYHEM: 12, ARENA: 30 }[ctx.mode];
    if (!map) return deny("unknown-mode");
    if (ctx.mapId != null && ctx.mapId !== map) return deny("context-map-mismatch");
    if (!["shop", "recommendation", "target"].includes(purpose)) return deny("unknown-purpose");
    const item = this.items?.[id];
    if (!item) return deny("unknown-item");
    const acquisition = item.acquisition || "unavailable";
    const version = ctx.assetVersion || this.itemVersion || this.version;
    if (!version || item.assetVersion !== version || (this.itemVersion && item.assetVersion !== this.itemVersion)) return deny("asset-version-mismatch", acquisition);
    if (item.maps?.[String(map)] !== true) return deny("map-not-proven", acquisition);
    if ((ctx.mode === "MAYHEM" || ctx.mode === "ARENA") && (!item.provenance?.variantKnown || !item.provenance?.catalog)) return deny("variant-unverified", acquisition);
    if (item.modeVariant === "project_jade" || ["project_jade", "jade", "league_classic"].includes(String(ctx.modeVariant || "").toLowerCase())) return deny("unsupported-variant", acquisition);
    if (item.requiredAlly) return deny("ally-restriction-unverified", acquisition);
    if (item.requiredChampion) {
      const champ = this.champs?.[ctx.championId];
      if (!champ || this.normalize(champ.slug) !== this.normalize(String(item.requiredChampion))) return deny("champion-restriction", acquisition);
    }
    if (item.consumable && purpose !== "shop") return deny("consumable", acquisition);
    if (acquisition === "arena-offer") return ctx.mode === "ARENA" && purpose === "recommendation"
      ? { legal: true, acquisition, reason: "arena-offer-not-direct-purchase" } : deny("not-direct-purchase", acquisition);
    if (acquisition === "transformation") {
      if (purpose !== "recommendation") return deny("not-direct-purchase", acquisition);
      if (!item.specialRecipe || !this.itemAvailability(item.specialRecipe, ctx, "shop").legal) return deny("transformation-base-unavailable", acquisition);
      return { legal: true, acquisition, reason: "transformation" };
    }
    if (acquisition !== "purchase" || !item.purchasable || !item.inStore) return deny("not-purchasable", acquisition);
    return { legal: true, acquisition, reason: "direct-purchase" };
  },
  itemAllowed(id, context, purpose = "recommendation") {
    return this.itemAvailability(id, context, purpose).legal;
  },

  // Without a context, historic gold math stays callable. Known offers and
  // transformations are never purchase targets, even then.
  canPriceItem(id, context) {
    if (context !== undefined) return this.itemAllowed(id, context, "target");
    const item = this.items?.[id];
    return !!item && !item.consumable && (!item.acquisition || item.acquisition === "purchase");
  },

  COMPLETE_MIN_GOLD: 2200,
  searchItems(query, limit = 400, context) {
    if (!this.items) return [];
    const q = this.normalize(query || "");
    const out = [];
    for (const [id, it] of Object.entries(this.items)) {
      if (!this.itemAllowed(id, context, "shop") || it.consumable) continue;
      if (q) {
        if (!this.normalize(it.name).includes(q)) continue;
      } else if (!(it.final && it.gold >= this.COMPLETE_MIN_GOLD)) continue;
      out.push({ id: Number(id), name: it.name, gold: it.gold, final: it.final, acquisition: it.acquisition });
    }
    out.sort((a, b) => (a.final === b.final ? b.gold - a.gold || a.id - b.id : a.final ? -1 : 1));
    return out.slice(0, limit);
  },

  // Builds v2: several named builds per champion, plus a default scope.
  //   { default: Container, perChamp: { [championId]: Container } }
  //   Container = { builds: [{ name, items:[id], off:[posIdx] }], active }
  // off = deselected positions (indices into items, so duplicates such as two
  // Long Swords can be toggled one by one).
  // A corrupt stored value is removed and the fallback is used.
  readJSON(key, fallback) {
    const s = AppStorage.getItem(key);
    if (s == null) return fallback;
    try {
      const v = JSON.parse(s);
      return v == null ? fallback : v;
    } catch {
      AppStorage.removeItem(key);
      return fallback;
    }
  },

  getBuilds() {
    const v2 = this.readJSON("builds_v2", null);
    if (v2) return v2;
    return this._migrateBuilds();
  },

  _migrateBuilds() {
    const mkContainer = (name, items, off) => ({
      builds: [{ name, items: items || [], off: off || [] }],
      active: 0,
    });
    const v1 = this.readJSON("builds_v1", null);
    if (v1) {
      const out = { default: mkContainer("Standard", v1.default, v1.offDefault), perChamp: {} };
      for (const [cid, items] of Object.entries(v1.perChamp || {})) {
        out.perChamp[cid] = mkContainer("Build 1", items, v1.offPerChamp?.[cid]);
      }
      return out;
    }
    // Oldest format: a single build
    const legacy = this.readJSON("build", []);
    return { default: mkContainer("Standard", legacy, []), perChamp: {} };
  },

  saveBuilds(builds) {
    AppStorage.setItem("builds_v2", JSON.stringify(builds));
  },

  // Get a scope's container (builds[] + active), creating it if needed.
  // scope: { type:"default" } | { type:"champ", id }
  scopeContainer(scope, builds) {
    builds = builds || this.getBuilds();
    if (scope.type === "champ") {
      if (!builds.perChamp[scope.id]) {
        builds.perChamp[scope.id] = { builds: [{ name: "Build 1", items: [], off: [] }], active: 0 };
      }
      return builds.perChamp[scope.id];
    }
    return builds.default;
  },

  // At most one build per champion can be the favorite. The live tab and the gold
  // overlay prefer it (spec: "only this build"). The favorite flag is the single
  // source of truth, even when the build has no items. Otherwise an empty favorite
  // could not be unset.
  getFavoriteBuild(champId) {
    const c = this.getBuilds().perChamp[champId];
    if (!c) return null;
    const i = c.builds.findIndex((b) => b.fav);
    return i >= 0 ? { build: c.builds[i], index: i } : null;
  },

  // Set a build as the exclusive favorite and make it active. index < 0 clears
  // the favorite for this champion.
  setFavorite(champId, index) {
    const builds = this.getBuilds();
    const c = this.scopeContainer({ type: "champ", id: champId }, builds);
    c.builds.forEach((b, i) => (b.fav = i === index));
    if (index >= 0) c.active = index;
    this.saveBuilds(builds);
  },

  toggleFavorite(champId, index) {
    const fav = this.getFavoriteBuild(champId);
    this.setFavorite(champId, fav && fav.index === index ? -1 : index);
  },

  // Build steps manually marked as done (per match). Needed because the live API
  // does not report the dedicated boots slot, so boots stay invisible to us even
  // after they are bought.
  getSkips() {
    return this.readJSON("skips_v1", []);
  },

  addSkip(id) {
    const s = this.getSkips();
    s.push(id);
    AppStorage.setItem("skips_v1", JSON.stringify(s));
  },

  clearSkips() {
    AppStorage.removeItem("skips_v1");
  },

  // Build without the skipped steps. Each skip consumes exactly one matching
  // occurrence. Duplicates in the build are otherwise kept.
  effectiveBuild(build) {
    const counts = this.ownedCounts(this.getSkips());
    const result = [];
    for (const id of build) {
      if (counts[id] > 0) counts[id]--;
      else result.push(id);
    }
    return result;
  },

  // "build" follows the build order. "manual" follows an item the player clicked,
  // because the live API does not report shop selections.
  getTargetMode() {
    return AppStorage.getItem("targetMode_v1") || "build";
  },

  setTargetMode(mode) {
    AppStorage.setItem("targetMode_v1", mode);
  },

  // Optional global keys to cycle the companion item target. Empty means unbound
  // on purpose. The config itself triggers no in-game action.
  getBuildHotkeys() {
    const raw = this.readJSON("buildHotkeys_v1", {});
    const previous = typeof raw?.previous === "string" ? raw.previous : "";
    const next = typeof raw?.next === "string" ? raw.next : "";
    return { previous, next: next === previous && next ? "" : next };
  },

  setBuildHotkeys(config) {
    const previous = typeof config?.previous === "string" ? config.previous : "";
    const next = typeof config?.next === "string" && config.next !== previous ? config.next : "";
    AppStorage.setItem("buildHotkeys_v1", JSON.stringify({ previous, next }));
  },

  // Overlay item display: "name" (item name) or "icon" (item image only).
  getOverlayItemMode() {
    return AppStorage.getItem("overlayItemMode_v1") || "name";
  },

  setOverlayItemMode(mode) {
    AppStorage.setItem("overlayItemMode_v1", mode);
  },

  // Default stacking order in the overlay, top to bottom. nameKey is an i18n key.
  // The overlay (move-mode placeholders) and the main window (visibility settings)
  // share this list. Panel IDs match the DOM IDs in overlay.html.
  OVERLAY_PANELS: [
    { id: "panel", nameKey: "overlay.panel.items" },
    { id: "skills", nameKey: "overlay.panel.skills" },
    { id: "itemdiff", nameKey: "overlay.panel.itemdiff" },
    { id: "wards", nameKey: "overlay.panel.wards" },
    { id: "timers", nameKey: "overlay.panel.timers" },
    // Inhibitor counts render in the minimap (#inhibitor-timers) and the timeline
    // (#timers), not in a movable panel. movable:false keeps it in the hold registry only.
    { id: "inhibitors", nameKey: "overlay.panel.inhibitors", movable: false },

    { id: "jungler", nameKey: "jungle.panel.title" },
    // Static route panel. Defaults to hold-on-Tab like the other panels.
    { id: "jungle-route", nameKey: "jungleRoute.title" },
  ],

  // Clamp a panel position to the visible area. The monitor or resolution can
  // change between launches, and a saved panel could otherwise end up off-screen.
  clampPanelPos(x, y, panelW, panelH, viewW, viewH) {
    const maxX = Math.max(0, viewW - panelW);
    const maxY = Math.max(0, viewH - panelH);
    return {
      x: Math.max(0, Math.min(x, maxX)),
      y: Math.max(0, Math.min(y, maxY)),
    };
  },

  // Read a panel's hold-to-show config from the overlayHold_v1 object.
  // A missing or corrupt entry defaults to hold on Tab. The user asked for that default.
  holdConfigFor(all, panelId) {
    const e = all && all[panelId];
    const mode = e && e.mode === "always" ? "always" : "hold";
    const key = e && typeof e.key === "string" && e.key ? e.key : "Tab";
    return { mode, key };
  },

  // Final hold visibility for a panel. "always" stays visible. Otherwise the panel
  // shows only while its key is held. Callers combine this with data-driven
  // visibility (the renderers' hidden attribute).
  panelHoldVisible(cfg, downKeys) {
    return cfg.mode === "always" || downKeys.has(cfg.key);
  },

  // Distinct keys that any panel in hold mode currently needs.
  distinctHoldKeys(all, panelIds) {
    const keys = new Set();
    for (const id of panelIds) {
      const c = this.holdConfigFor(all, id);
      if (c.mode === "hold") keys.add(c.key);
    }
    return [...keys];
  },

  // Shared poll list for hold-to-show and item-target hotkeys. The backend reads
  // only global key state and sends back edges.
  distinctMonitoredKeys(allHold, panelIds, hotkeys) {
    const keys = new Set(this.distinctHoldKeys(allHold, panelIds));
    if (hotkeys?.previous) keys.add(hotkeys.previous);
    if (hotkeys?.next) keys.add(hotkeys.next);
    return [...keys];
  },

  // Mayhem tier overlay toggle (default off), shared by the main window and the overlay.
  getMayhemEnabled() {
    return AppStorage.getItem("mayhemTier_v1") === "1";
  },
  setMayhemEnabled(on) {
    AppStorage.setItem("mayhemTier_v1", on ? "1" : "0");
  },
  // Item progress overlay (default on; "0" turns it off). #panel was the only module
  // without a toggle, which caused a state-flow bug.
  getItemProgressEnabled() {
    return AppStorage.getItem("itemProgress_v1") !== "0";
  },
  setItemProgressEnabled(on) {
    AppStorage.setItem("itemProgress_v1", on ? "1" : "0");
  },
  // Objective and death timer overlay (default on; "0" turns it off).
  getTimersEnabled() {
    return AppStorage.getItem("timers_v1") !== "0";
  },
  setTimersEnabled(on) {
    AppStorage.setItem("timers_v1", on ? "1" : "0");
  },
  // Inhibitor timer toggle (default on; "0" turns it off). When the value is missing,
  // the backend derives it from timers_v1 during migration v11 and on every import.
  // This getter deliberately never reads timers_v1.
  getInhibitorsEnabled() {
    return AppStorage.getItem("inhibitors_v1") !== "0";
  },
  setInhibitorsEnabled(on) {
    AppStorage.setItem("inhibitors_v1", on ? "1" : "0");
  },
  // Skill order overlay (default on).
  getSkillsEnabled() {
    return AppStorage.getItem("skills_v1") !== "0";
  },
  setSkillsEnabled(on) {
    AppStorage.setItem("skills_v1", on ? "1" : "0");
  },
  // Item value difference overlay (default on).
  getItemDiffEnabled() {
    return AppStorage.getItem("itemdiff_v1") !== "0";
  },
  setItemDiffEnabled(on) {
    AppStorage.setItem("itemdiff_v1", on ? "1" : "0");
  },
  // Control ward counter (default off; only "1" turns it on). A missing or corrupt
  // value stays off.
  getWardsEnabled() {
    return AppStorage.getItem("wards_v1") === "1";
  },
  setWardsEnabled(on) {
    AppStorage.setItem("wards_v1", on ? "1" : "0");
  },
  // Static jungle route (default off; only "1" turns it on). Owned by the frontend and
  // kept separate from jungleTracker_v1, which tracks enemy junglers.
  getJungleRouteEnabled() {
    return AppStorage.getItem("jungleRoute_v1") === "1";
  },
  setJungleRouteEnabled(on) {
    AppStorage.setItem("jungleRoute_v1", on ? "1" : "0");
  },
  // The live client reports Mayhem as KIWI and Arena as CHERRY (queues 2400 and 1740).
  // ARAM stays because the client still reports Mayhem as ARAM in champ select.
  augmentMode(gameMode) {
    const context = this.normalizeContext(typeof gameMode === "object" ? gameMode : { gameMode });
    return context.augmentsApplicable ? context.mode.toLowerCase() : null;
  },
  mayhemMode(gameMode) {
    return this.augmentMode(gameMode) != null;
  },
  // Maps a champion name or slug to its numeric ID. The live client sends the display
  // name ("Miss Fortune") and Data Dragon sends the slug ("MissFortune"). normalize()
  // strips spaces, apostrophes and dots so both forms, and localized names, map to the
  // same key. The index is memoized and rebuilt when champs reloads (locale change).
  champId(key) {
    if (!this.champs || key == null) return null;
    if (this._champIndex == null || this._champIndexFor !== this.champs) {
      this._champIndexFor = this.champs;
      this._champIndex = {};
      for (const [id, c] of Object.entries(this.champs)) {
        this._champIndex[this.normalize(c.name)] = Number(id);
        this._champIndex[this.normalize(c.slug)] = Number(id);
      }
    }
    const v = this._champIndex[this.normalize(String(key))];
    return v == null ? null : v;
  },

  // Skill order per champion, used by the skill order overlay. The main window saves the full
  // 18-level order when a recommendation loads. The overlay reads it by champion ID.
  getSkillOrder(champId, context) {
    if (champId == null) return null;
    const all = this.readJSON("skillOrder_v1", {});
    const entry = all[champId];
    if (!entry) return null;
    if (context && (entry.context?.mode !== context.mode || entry.context?.modeVariant !== context.modeVariant)) return null;
    return entry;
  },
  setSkillOrder(champId, data) {
    if (champId == null || !data) return;
    const all = this.readJSON("skillOrder_v1", {});
    all[champId] = data;
    AppStorage.setItem("skillOrder_v1", JSON.stringify(all));
  },

  getFlexTarget() {
    return this.readJSON("flexTarget_v1", null);
  },

  setFlexTarget(id) {
    if (id == null) AppStorage.removeItem("flexTarget_v1");
    else AppStorage.setItem("flexTarget_v1", JSON.stringify(id));
  },

  // Resolve the display target: the manual target while it is unowned, otherwise the
  // next whole item in the build order.
  resolveTarget(build, ownedIds, context) {
    if (this.getTargetMode() === "manual") {
      const ft = this.getFlexTarget();
      if (ft != null && this.canPriceItem(ft, context)) {
        const counts = this.ownedCounts(ownedIds);
        for (const id of ownedIds) this.creditTree(id, counts);
        if (!(counts[ft] > 0)) return ft;
      }
    }
    const t = this.nextTargets(build, ownedIds, context);
    return t.final ?? t.step;
  },

  // Open, enabled build entries in saved order. Completed items credit their recipe
  // components, as nextTargets() does. Duplicate item IDs are merged because a manual
  // target is stored by ID, not by build position.
  remainingBuildTargets(build, ownedIds, context) {
    const counts = this.ownedCounts(ownedIds);
    for (const id of ownedIds) this.creditTree(id, counts);
    const seen = new Set();
    const out = [];
    for (const id of build) {
      if (!this.canPriceItem(id, context)) continue;
      if (counts[id] > 0) {
        counts[id]--;
        continue;
      }
      if (!seen.has(id)) {
        seen.add(id);
        out.push(id);
      }
    }
    return out;
  },

  // Cycle the target forward or backward. With no manual target set, the normal companion
  // target is the starting point. This is pure with respect to the selection. The caller
  // persists it only during a match.
  cycleBuildTarget(build, ownedIds, currentTarget, direction, context) {
    const targets = this.remainingBuildTargets(build, ownedIds, context);
    if (!targets.length) return null;
    const step = direction < 0 ? -1 : 1;
    const index = targets.indexOf(currentTarget);
    if (index < 0) return step < 0 ? targets[targets.length - 1] : targets[0];
    return targets[(index + step + targets.length) % targets.length];
  },

  // The player's own pick from champ select, written by the main window.
  getCurrentChamp() {
    return this.readJSON("currentChamp", null);
  },

  setCurrentChamp(champ) {
    AppStorage.setItem("currentChamp", JSON.stringify(champ));
  },

  // Active build container. Use the champion build when the pick is known and, in game,
  // the live champion matches it. Otherwise use the default build.
  // Returns { list, off, champActive, champId }. list is the saved order. off holds the
  // deselected indices into list, so duplicate items such as two Long Swords toggle separately.
  activeBuildSource(liveChampName) {
    const builds = this.getBuilds();
    const cur = this.getCurrentChamp();
    if (cur && (!liveChampName || liveChampName === cur.name)) {
      const c = builds.perChamp[cur.id];
      // A favorite takes priority over the active build.
      const fav = this.getFavoriteBuild(cur.id);
      const b = fav ? fav.build : c && c.builds[c.active];
      if (b && b.items.length) {
        return { list: b.items, off: b.off || [], champActive: true, champId: cur.id, fav: !!fav };
      }
    }
    const d = builds.default.builds[builds.default.active];
    return {
      list: d ? d.items : [],
      off: d ? d.off || [] : [],
      champActive: false,
      champId: null,
    };
  },

  // Active build for the gold logic, with deselected positions and per-match skipped steps removed.
  getBuild(liveChampName, context) {
    const src = this.activeBuildSource(liveChampName);
    return this.effectiveBuild(src.list.filter((_, i) => !src.off.includes(i)))
      .filter(id => this.itemAllowed(id, context, "target"));
  },

  // Parses a LoL item set JSON export: [{ title, associatedChampions, blocks: [{ items: [{ id, count }] }] }].
  // Keeps the full purchase order, including component items. Consumables (potions, wards)
  // and free trinkets are dropped.
  // Returns { ids, champions, title }, or null when the text is not an item set JSON.
  parseItemSet(text, context) {
    let data;
    try {
      // Tolerate surrounding quotes that some copy sources add.
      data = JSON.parse(text.replace(/^["']+|["']+$/g, ""));
    } catch {
      return null;
    }
    const sets = Array.isArray(data) ? data : [data];
    const ids = [];
    const champions = [];
    let title = null;
    for (const set of sets) {
      if (!Array.isArray(set?.blocks)) continue;
      title ??= set.title || null;
      for (const c of set.associatedChampions || []) champions.push(c);
      for (const block of set.blocks) {
        for (const entry of block.items || []) {
          const it = this.items?.[entry.id];
          // Drop items that cannot be bought, consumables, free trinkets, and starter items
          // (Doran's, potions, wards: marked final but under 500 gold). Real components such
          // as swords still build further and stay in.
          if (!it || !this.itemAllowed(entry.id, context, "recommendation") || it.consumable || !it.gold) continue;
          if (it.final && it.gold < 500) continue;
          for (let i = 0; i < (entry.count || 1); i++) ids.push(Number(entry.id));
        }
      }
    }
    return ids.length ? { ids, champions, title } : null;
  },

  matchItem(line, context) {
    const n = this.normalize(String(line || ""));
    if (!n || !this.items) return null;
    // An explicit ID is never replaced by a mode alias with the same name.
    if (/^\d+$/.test(n)) return this.itemAllowed(Number(n), context) ? Number(n) : null;
    const matches = [];
    for (const [id, item] of Object.entries(this.items)) {
      if (!this.itemAllowed(id, context)) continue;
      const name = this.normalize(item.name);
      if (name === n || name.includes(n) || n.includes(name)) matches.push({ id: Number(id), exact: name === n, length: name.length });
    }
    matches.sort((a, b) => Number(b.exact) - Number(a.exact) || a.length - b.length);
    if (!matches.length || (matches[1] && matches[0].exact === matches[1].exact && matches[0].length === matches[1].length)) return null;
    return matches[0].id;
  },

  ownedCounts(ownedIds) {
    const counts = {};
    for (const id of ownedIds) counts[id] = (counts[id] || 0) + 1;
    return counts;
  },

  // Value of components already owned in the recipe tree. Each one counts once.
  componentDiscount(itemId, owned) {
    let sum = 0;
    for (const c of this.items[itemId]?.from || []) {
      if (owned[c] > 0) {
        owned[c]--;
        sum += this.items[c]?.gold || 0;
      } else {
        sum += this.componentDiscount(c, owned);
      }
    }
    return sum;
  },

  // Credit a finished item's recipe tree. Owning the finished item completes its component
  // steps in the buy order, because components leave the inventory when crafted.
  creditTree(id, counts) {
    for (const c of this.items[id]?.from || []) {
      counts[c] = (counts[c] || 0) + 1;
      this.creditTree(c, counts);
    }
  },

  nextBuildItem(build, ownedIds, context) {
    return this.nextTargets(build, ownedIds, context).step;
  },

  // Next open buy step (which may be a component) and next whole item. Returning both
  // allows backport planning. final equals step when the next step is itself a whole item.
  nextTargets(build, ownedIds, context) {
    const counts = this.ownedCounts(ownedIds);
    for (const id of ownedIds) this.creditTree(id, counts);
    let step = null;
    let final = null;
    for (const id of build) {
      if (!this.canPriceItem(id, context)) continue;
      if (counts[id] > 0) {
        counts[id]--;
        continue;
      }
      if (step == null) step = id;
      if (this.items[id]?.final) {
        final = id;
        break;
      }
    }
    return { step, final };
  },

  // Direct components of an item that are still missing. Components already owned, or built
  // into a finished item, are excluded.
  missingComponents(itemId, ownedIds, context) {
    if (!this.canPriceItem(itemId, context)) return [];
    const counts = this.ownedCounts(ownedIds);
    for (const id of ownedIds) this.creditTree(id, counts);
    const out = [];
    for (const c of this.items[itemId]?.from || []) {
      if (counts[c] > 0) counts[c]--;
      else out.push(c);
    }
    return out;
  },

  // Net cost of an item after subtracting owned components.
  // Deliberately does not call creditTree(). The shop discounts only components physically
  // in the inventory. A component built into another finished item must be bought again.
  // creditTree() implements nextTargets() progress (the step is done), not cost. Do not make
  // the two match here.
  netCost(itemId, ownedIds, context) {
    if (this.items?.[itemId] && !this.canPriceItem(itemId, context)) return null;
    return (
      (this.items[itemId]?.gold || 0) -
      this.componentDiscount(itemId, this.ownedCounts(ownedIds))
    );
  },

  missingGold(itemId, ownedIds, currentGold, context) {
    const cost = this.netCost(itemId, ownedIds, context);
    return cost == null ? null : cost - currentGold;
  },

  // Component gold for the live card, the settings preview, and the in-game overlay. All three
  // use this one logic. Direct components of the target item are priced cheapest first against
  // a simulated gold pool. Each buyable component draws from the pool, so every row carries its
  // own real gold shortfall (missing) instead of the item total. goldBefore is the pool level
  // this row was priced against, used for the progress bar.
  componentGoldRows(targetId, ownedIds, gold, context) {
    const item = this.items?.[targetId];
    if (!this.canPriceItem(targetId, context)) return [];
    const owned = this.ownedCounts(ownedIds);
    let purse = Math.max(0, Number(gold) || 0);
    const ids = [...(item.from || [])].sort(
      (a, b) => this.netCost(a, ownedIds) - this.netCost(b, ownedIds)
    );
    const rows = [];
    for (const id of ids) {
      const component = this.items[id];
      if (!component || !this.canPriceItem(id, context)) continue;
      const alreadyOwned = (owned[id] || 0) > 0;
      if (alreadyOwned) owned[id]--;
      // Buildable sub-components are finite too. One owned item may not discount two sibling
      // recipes at once.
      const cost = alreadyOwned ? 0 : Math.max(0,
        (Number(component.gold) || 0) - this.componentDiscount(id, owned));
      const affordable = alreadyOwned || purse >= cost;
      const missing = affordable ? 0 : Math.max(0, cost - purse);
      const goldBefore = purse;
      if (!alreadyOwned && affordable) purse -= cost;
      rows.push({
        id,
        name: component.name,
        gold: Number(component.gold) || cost,
        cost,
        owned: alreadyOwned,
        affordable,
        missing,
        goldBefore,
      });
    }
    return rows;
  },

  // Heuristic only. The backend supplies rough team-composition counts and lane matchup
  // verdicts. Everything here is defensive: if a value is missing or broken, the section is
  // hidden rather than guessed.
  // Keys double as i18n suffixes ("trait.<key>"). This is an array, not an object, so the order stays fixed.
  DRAFT_TRAITS: ["engage", "frontline", "peel", "scaling", "burst"],

  // Revealed champions on a team. Returns 0 for a missing team object or non-numeric values.
  draftTeamKnown(teamObj) {
    return Number(teamObj?.known) || 0;
  },

  // Revealed picks the backend cannot name yet. A value above 0 shows a small hint in the UI.
  draftTeamUnknown(teamObj) {
    return Number(teamObj?.unknown) || 0;
  },

  // Trait rows for a team as [{ key, count }] in DRAFT_TRAITS order. Returns null for a missing
  // team object, and the caller hides the column. A count of 0 is real data (no engage champions),
  // so its row stays. Only a fully missing column is removed.
  draftTraitRows(teamObj) {
    if (!teamObj || typeof teamObj !== "object") return null;
    return this.DRAFT_TRAITS.map((key) => ({ key, count: Number(teamObj[key]) || 0 }));
  },

  // Maps a verdict to the CSS class for the matchup chip. An unknown verdict is neutral.
  matchupVerdictClass(verdict) {
    if (verdict === "FAVORED") return "verdict-favored";
    if (verdict === "UNFAVORED") return "verdict-unfavored";
    return "verdict-even";
  },

  // Normalizes the backend response. Returns a clean object, or null when the section should be hidden:
  //   - missing or malformed intel: null
  //   - no matchups and 0 known champions on both teams: null
  // Matchups without a championId or verdict are dropped.
  normalizeDraftIntel(intel) {
    if (!intel || typeof intel !== "object") return null;
    const ally = intel.ally && typeof intel.ally === "object" ? intel.ally : null;
    const enemy = intel.enemy && typeof intel.enemy === "object" ? intel.enemy : null;
    const matchups = (Array.isArray(intel.matchups) ? intel.matchups : []).filter(
      (m) => m && m.championId != null && typeof m.verdict === "string"
    );
    const allyKnown = this.draftTeamKnown(ally);
    const enemyKnown = this.draftTeamKnown(enemy);
    if (matchups.length === 0 && allyKnown === 0 && enemyKnown === 0) return null;
    return {
      heuristic: !!intel.heuristic,
      ally,
      enemy,
      matchups,
      allyKnown,
      enemyKnown,
      warnings: Array.isArray(intel.warnings)
        ? intel.warnings.filter((w) => typeof w === "string" && w)
        : [],
    };
  },

  // Position values follow the champ-select event ("top"/"jungle"/"middle"/"bottom"/"utility").
  // They are empty in blind pick and ARAM. An unknown position returns null or [], which hides
  // the block. Missing enemyTraits count as 0.
  DRAFT_POSITIONS: ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"],

  // Reads a trait count. A missing team object or non-numeric value counts as 0.
  draftTraitCount(traits, key) {
    return Number(traits && traits[key]) || 0;
  },

  // Summoner trinket recommendation. Returns { trinket, reasonKey }, or null when the position
  // is missing or unknown. Fixed table:
  //   utility → Sweeper (vision control, clear the enemy support's wards)
  //   jungle  → Sweeper (clear enemy wards before ganks and objectives)
  //   lane against heavy burst (enemy.burst ≥ 2) → Sweeper after the laning phase
  //   otherwise lane → Yellow trinket (standard lane vision)
  trinketAdvice(position, enemyTraits) {
    const pos = this.normalizeRole(position);
    if (!this.DRAFT_POSITIONS.includes(pos)) return null;
    if (pos === "SUPPORT") return { trinket: "sweeper", reasonKey: "draft.trinket.reason.visionControl" };
    if (pos === "JUNGLE") return { trinket: "sweeper", reasonKey: "draft.trinket.reason.jungleTracking" };
    if (this.draftTraitCount(enemyTraits, "burst") >= 2) {
      return { trinket: "sweeper", reasonKey: "draft.trinket.reason.burstSwap" };
    }
    return { trinket: "yellow", reasonKey: "draft.trinket.reason.standard" };
  },

  // Per-role ward tips as i18n keys, three per role. They are general map positions, not
  // champion-specific advice.
  WARD_TIPS: {
    TOP: ["draft.ward.top.riverBush", "draft.ward.top.triBush", "draft.ward.top.flank"],
    JUNGLE: ["draft.ward.jungle.buffEntrances", "draft.ward.jungle.objectivePits", "draft.ward.jungle.crossmap"],
    MID: ["draft.ward.middle.sideBushes", "draft.ward.middle.riverEntrances", "draft.ward.middle.roamTracking"],
    ADC: ["draft.ward.bottom.riverBush", "draft.ward.bottom.triBush", "draft.ward.bottom.dragonSetup"],
    SUPPORT: ["draft.ward.utility.laneBushes", "draft.ward.utility.riverControl", "draft.ward.utility.roamCoverage"],
  },

  // Ward tips for a position: the static role list, plus one defensive tip when the enemy team
  // has heavy engage (enemy.engage ≥ 2). Duplicates are removed in order and the list is capped
  // at 4. An empty or unknown position returns [], which hides the block.
  wardTips(position, enemyTraits) {
    const pos = this.normalizeRole(position);
    const base = this.WARD_TIPS[pos];
    if (!base) return [];
    const tips = [...base];
    if (this.draftTraitCount(enemyTraits, "engage") >= 2) {
      tips.push("draft.ward.engage.defensive");
    }
    return [...new Set(tips)].slice(0, 4);
  },

  // Level-by-level lane plan (18 levels, heuristic only). It is built from the full skill order
  // (Q/W/E/R across 18 levels) and the aggregated early and late advantage (−1|0|1, sign across
  // all matchups). Each entry is { level, advantage, spike, actionKey }.
  //   advantage: levels 1–8 use earlyAdv, 12–18 use lateAdv. Levels 9–11 are a transition and
  //              give 0, unless both phases share the same sign, in which case that sign is used.
  //   spike:     ult levels 6, 11 and 16, but only where the skill order really puts R. Also the
  //              level where the first basic skill reaches rank 5 (usually 9). Never guessed.
  //   actionKey: a fixed table keyed by phase, spike and advantage.
  // A missing or unusable skill order returns null, which hides the section.
  PLAN_SKILL_KEYS: ["Q", "W", "E", "R"],

  generateLevelPlan(skillOrder, earlyAdv, lateAdv) {
    if (!Array.isArray(skillOrder) || skillOrder.length < 18) return null;
    const order = skillOrder.slice(0, 18);
    if (!order.every((k) => this.PLAN_SKILL_KEYS.includes(k))) return null;

    const sign = (n) => (n > 0 ? 1 : n < 0 ? -1 : 0);
    const early = sign(earlyAdv);
    const late = sign(lateAdv);

    // Ult levels count as spikes only where R is really placed. The level where the first basic
    // skill reaches rank 5 also counts.
    const spikes = new Set();
    for (const lvl of [6, 11, 16]) if (order[lvl - 1] === "R") spikes.add(lvl);
    const counts = { Q: 0, W: 0, E: 0 };
    let firstMaxLevel = 0;
    for (let i = 0; i < 18; i++) {
      const k = order[i];
      if (k === "R") continue;
      counts[k] = (counts[k] || 0) + 1;
      if (!firstMaxLevel && counts[k] >= 5) firstMaxLevel = i + 1;
    }
    if (firstMaxLevel) spikes.add(firstMaxLevel);

    const plan = [];
    for (let level = 1; level <= 18; level++) {
      const phase = level <= 8 ? "early" : level <= 11 ? "mid" : "late";
      let advantage;
      if (phase === "early") advantage = early;
      else if (phase === "late") advantage = late;
      else advantage = early !== 0 && early === late ? early : 0; // Transition
      const spike = spikes.has(level);
      const ult = order[level - 1] === "R";
      plan.push({ level, advantage, spike, actionKey: this.planActionKey(phase, spike, ult, advantage) });
    }
    return plan;
  },

  // Fixed action table. Spike levels take priority (ult versus skill max). Otherwise the advice
  // is generic per phase, chosen by advantage. Nothing is champion-specific (8 keys).
  planActionKey(phase, spike, ult, advantage) {
    if (spike) return ult ? "draft.plan.action.spikeUlt" : "draft.plan.action.spikePower";
    if (phase === "early") {
      return advantage > 0 ? "draft.plan.action.earlyAggro" : advantage < 0 ? "draft.plan.action.earlySafe" : "draft.plan.action.earlyFarm";
    }
    if (phase === "mid") return "draft.plan.action.midRotate";
    return advantage < 0 ? "draft.plan.action.lateDefensive" : "draft.plan.action.lateGroup";
  },

  // Averages early and late advantage across all matchups and reduces each to a sign (−1|0|1).
  // No matchups returns { earlyAdv: 0, lateAdv: 0 }.
  aggregateMatchupAdv(matchups) {
    const list = Array.isArray(matchups) ? matchups : [];
    if (list.length === 0) return { earlyAdv: 0, lateAdv: 0 };
    const sum = (sel) => list.reduce((a, m) => a + (Number(m && m[sel]) || 0), 0);
    const sign = (n) => (n > 0 ? 1 : n < 0 ? -1 : 0);
    return { earlyAdv: sign(sum("early")), lateAdv: sign(sum("late")) };
  },

  // Heuristic game prediction from the trait counts. Early comes from engage plus burst, late
  // from scaling. Returns { early: -1|0|1, late: -1|0|1, tipKey }, or null when either team has
  // no known champions, because the comparison would not hold up.
  gamePrediction(ally, enemy) {
    if (this.draftTeamKnown(ally) === 0 || this.draftTeamKnown(enemy) === 0) return null;
    const c = (t, k) => this.draftTraitCount(t, k);
    const sign = (n) => (n > 0 ? 1 : n < 0 ? -1 : 0);
    const early = sign(c(ally, "engage") + c(ally, "burst") - c(enemy, "engage") - c(enemy, "burst"));
    const late = sign(c(ally, "scaling") - c(enemy, "scaling"));
    let tipKey;
    if (early > 0 && late < 0) tipKey = "draft.pred.tip.endEarly";
    else if (early < 0 && late > 0) tipKey = "draft.pred.tip.scaleSafe";
    else if (early > 0 || late > 0) tipKey = "draft.pred.tip.pressLead";
    else if (early < 0 || late < 0) tipKey = "draft.pred.tip.playCareful";
    else tipKey = "draft.pred.tip.even";
    return { early, late, tipKey };
  },
};
