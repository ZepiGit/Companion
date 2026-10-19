// Gemeinsame Item-DB + Gold-Logik für Hauptfenster und Overlay.
// AppStorage spiegelt den SQLite-Zustand synchron zwischen allen Fenstern.
const LolData = {
  items: null, // id -> { name, gold, from: [ids], image }
  nameIndex: null, // normalisierter Name -> IDs (Kontext entscheidet, keine Aliase)
  localeFile: null, // aktuell geladene Item-Locale
  metaLocaleFile: null, // aktuell geladene Champion-/Runen-/Spell-Locale
  version: null, // zuletzt ermittelter Data-Dragon-Asset-Patch, KEIN Statistikpatch
  itemVersion: null, // atomar installierter Item-Snapshot
  metaVersion: null, // atomar installierter Champion-/Runen-/Spell-Snapshot

  // Ein gemeinsamer Kalibrierungsvertrag für Settings und Spiel-Fenster.
  loadingCalibration() {
    const value = this.readJSON("loadingCalibration_v1", {});
    const bounded = (key, min, max, fallback) => Number.isFinite(value?.[key]) ? Math.min(max, Math.max(min, value[key])) : fallback;
    return { enabled: value?.enabled === true, scale: bounded("scale", 25, 200, 100), x: bounded("x", -50, 50, 0), y: bounded("y", -50, 50, 0) };
  },

  normalize(s) {
    return s.toLowerCase().replace(/['’\s\-.]/g, "");
  },

  // Provider verwenden für dieselbe Lane verschiedene Namen. Eine gemeinsame
  // Normalisierung verhindert, dass Cache- oder API-Varianten den Rollenfilter
  // umgehen (BOT/BOTTOM = ADC, UTILITY = SUPPORT, MIDDLE = MID).
  normalizeRole(value) {
    const role = String(value || "").trim().toUpperCase();
    if (role === "BOT" || role === "BOTTOM") return "ADC";
    if (role === "UTILITY") return "SUPPORT";
    if (role === "MIDDLE") return "MID";
    return role;
  },

  // Derselbe Vertrag wie game_context.rs; gemeinsame JSON-Fälle prüfen beide.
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

  // Aus den Gegner-Positionen des Champ Select (theirTeam[].assignedPosition,
  // Research R1) das gegnerische Bot-Duo ableiten — schon VOR Spielstart.
  // Eingabe wie das champ-select-Event `enemyPositions`:
  //   [{ championId, name, position }]  (position z. B. BOTTOM/UTILITY/"")
  // Gibt { carry, support, pair } oder null, wenn Carry oder Support fehlen.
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

  // Reine, testbare Sicht auf Matchup-Daten. Counter müssen zur aktiven Lane
  // gehören; für die Botlane werden Duo-Synergien ausschließlich aus echten
  // Support-Einträgen gebildet. ARAM/Arena besitzen keine Lane-Semantik.
  scopeMatchups(data, activeRole) {
    if (!data) return { role: "", synergies: [], favored: [], counters: [], matchups: [] };
    const role = this.normalizeRole(activeRole || data.position);
    const roleMatches = (item) => {
      const itemRole = this.normalizeRole(item?.position || data.position);
      return !role || role === "ARAM" || role === "ARENA" || itemRole === role;
    };
    const favored = (Array.isArray(data.favored) ? data.favored : []).filter(roleMatches);
    const counters = (Array.isArray(data.counters) ? data.counters : []).filter(roleMatches);
    // Volle Lane-Liste (seit dem Draft-Board); ältere Cache-Einträge tragen
    // sie nicht → leer, die Aufrufer fallen dann auf favored/counters zurück.
    const matchups = (Array.isArray(data.matchups) ? data.matchups : []).filter(roleMatches);
    const rawSynergies = Array.isArray(data.synergies) ? data.synergies : [];
    const synergies = role === "ADC"
      ? rawSynergies.filter((item) => this.normalizeRole(item?.position) === "SUPPORT")
      : rawSynergies;
    return { role, synergies, favored, counters, matchups };
  },

  // Winrate-Nachschlagewerk für konkrete Gegner: championId → { winRate, games }.
  // Reihenfolge der Quellen = volle Lane-Liste, dann favored, dann counters;
  // die erste Fundstelle gewinnt. Gegner ohne jeden Eintrag fehlen im Objekt
  // (die UI zeigt „–", nie einen erfundenen Wert). Rein und testbar.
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

  // Lane-Gegner des eigenen Picks aus den Gegner-Positionen des Champ Select
  // (`enemyPositions`, theirTeam[].assignedPosition). Solo-Lanes liefern den
  // Gegner derselben Lane; ADC/Support liefern das gegnerische Bot-Duo (Carry
  // zuerst). Ohne Lane-Semantik (ARAM/Arena, Blind Pick ohne Zuordnung) → [].
  // Rein und testbar; Reihenfolge deterministisch.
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

  // Trait-Vergleich beider Teams für das Draft-Board: eine Zeile je Trait mit
  // beiden Zählern und dem Vorzeichen des Vorsprungs (1 = wir vorn, −1 = Gegner
  // vorn, 0 = gleich). Fehlt ein Team ganz → null (Block ausblenden); ein
  // Zähler 0 ist echte Information und bleibt.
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

  // Riot-Locale (en_GB, de_DE, …) auf verfügbare DB-Sprachen abbilden.
  // Vorerst nur Deutsch/Englisch, weitere Sprachen später.
  mapLocale(riotLocale) {
    const locale = String(riotLocale || "").toLowerCase();
    if (locale.startsWith("de")) return "de_DE";
    if (locale.startsWith("es")) return "es_ES";
    if (locale.startsWith("ko")) return "ko_KR";
    return "en_US";
  },

  // Manifest ist veränderlich; Assets sind nach Patch+Locale unveränderlich.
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

  // Niemals die alte geladene Locale als neuen Wunsch interpretieren.
  requestedLocale() {
    return this.mapLocale(AppStorage.getItem("locale_v1") || navigator.language);
  },
  setLocale(riotLocale, onReady, onError) {
    AppStorage.setItem("locale_v1", riotLocale);
    this.load(onReady, onError);
    this.loadMeta().catch(error => onError?.(error));
  },

  // Zwei optionale, versionierte Kataloge; kein /latest und kein Retry-Timer.
  // Auch Fehler werden pro Patch kurz gehalten, damit Render-Aufrufe keinen Sturm erzeugen.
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
      // Patchgebundene erfolgreiche Belege nicht durch einen temporären Ausfall löschen.
      const plugin = pluginValid ? results[0].value : cached?.value?.plugin || [];
      const catalog = catalogValid ? results[1].value : cached?.value?.catalog || {};
      const complete = plugin.length > 0 && Object.values(catalog).some(row => row?.__type === "ItemData");
      entry.until = Date.now() + (pluginValid && catalogValid ? this.VERSION_TTL_MS : this.REVALIDATE_BACKOFF_MS);
      entry.value = { plugin, catalog, patch, urls, complete, revalidateAt: entry.until };
      return entry.value;
    });
    this._itemEvidence.set(patch, entry);
    // Nur aktive/neuste Snapshots halten; alte IDs bleiben in der Item-DB.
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
      // 16.18: project_jade-Icon/Markup bezeichnet League Classic, NICHT KIWI.
      const jade = /project_jade/i.test(extra?.iconPath || "") || /<jade[a-z]*/i.test(raw.description || "");
      const tags = Array.isArray(raw.tags) ? raw.tags : [];
      const consumable = raw.consumed === true || tags.includes("Consumable");
      const specialRecipe = Number(extra?.specialRecipe) || 0;
      const offer = raw.maps?.["30"] === true && verified && bin.epicness === 9 && bin.mRequiredLevel === 99 && !consumable;
      const inStore = raw.inStore !== false && extra?.inStore !== false;
      const purchasable = raw.gold.purchasable === true && inStore;
      // DD belegt normale Rift-/ARAM-Käufe selbst. Fehlende optionale Kataloge
      // sind kein Gegenbeleg; vorhandene ItemData-Sperren bleiben verbindlich.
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
          // Beim Kaltstart höchstens den direkten Manifest-Vorgänger versuchen;
          // ein bereits geladener guter Snapshot wird bei Ausfall nicht ersetzt.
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
          // Historische IDs bleiben lesbar, sind aber nie neue Shopbelege.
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

  // Item-Icon-URL aus Data Dragon (null wenn DB/Version noch nicht geladen)
  iconUrl(id) {
    const img = this.items?.[id]?.image;
    const version = this.items?.[id]?.assetVersion || this.itemVersion || this.version;
    return img && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/item/${img}`
      : null;
  },

  // Gemeinsame Overlay-Flächenfarbe für Hauptfenster-Vorschau und natives
  // Overlay. Helle Themes brauchen über dem dunklen Spiel mindestens 92 %
  // Deckkraft, damit Text und Symbole WCAG-AA-lesbar bleiben.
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

  // Item-Icon-URL direkt aus der ID (Data-Dragon-Item-Bilder heißen `{id}.png`).
  // Braucht nur den Patch (LolData.version), NICHT die volle Item-DB — damit
  // Match-Details Icons zeigen, auch wenn item.json noch nicht geladen ist.
  itemIconUrl(id) {
    const itemId = Number(id);
    const version = this.items?.[itemId]?.assetVersion || this.itemVersion || this.version;
    return Number.isInteger(itemId) && itemId > 0 && version
      ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/item/${itemId}.png`
      : null;
  },

  // Ein Profil darf nur einmal erscheinen: Die Karten bleiben trotz geteilter
  // Mayhem-Items unterscheidbar und unklassifizierte Daten behalten Build N.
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
            // Magische Items zählen nie zugleich als AD, auch wenn Data Dragon
            // beide Tags trägt — sonst verdrängt AD das spezifischere AP-Profil.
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

  // ---- Empfehlungs-Metadaten (Champions, Runen, Beschwörerzauber) --------
  champs: null, // numerische ID -> { slug, name }
  runes: null, // runeId -> { icon, name }; auch Baum-IDs (8000…)
  runeTrees: null, // rohe runesReforged-Antwort: Baum -> Slots -> Runen (fürs Runen-Board)
  spells: null, // numerische Spell-ID -> { img, name }

  // Stat-Shards stehen nicht in runesReforged. Seit Patch 14.2 hat jede der
  // drei Reihen genau drei Optionen; gleiche IDs in mehreren Reihen sind Teil
  // des Riot-Vertrags und duerfen nicht dedupliziert werden.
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
  // Offizielle Data-Dragon-Dateinamen. Damit brauchen Runen-Shards nicht mehr
  // den unversionierten raw.communitydragon-Fallback; alle neun URLs sind im
  // Quellen-Canary gegen den DDragon-CDN verifiziert.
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
  // Entfernte/umbenannte Runen bleiben in lokaler Match-Historie erhalten.
  // Data Dragon liefert ihre Bilddateien weiterhin, aber nicht mehr im
  // aktuellen runesReforged-Index. Diese kleine Kompatibilitaetskarte verhindert
  // leere Icons, ohne alte IDs semantisch auf neue Runen umzudeuten.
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
      // Nur beim Kaltstart den direkten Manifest-Vorgänger versuchen.
      // Alle drei Kategorien müssen aus demselben Patch und derselben Locale stammen.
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
          // Keine Mischung aus Sprachen/Patches, auch nicht bei Teilausfällen.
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

  // Champion zur numerischen ID auflösen (this.champs) oder null.
  // Sonderfall: JADE-Sondermodus-Matches (gameMode JADE, queueId 4310) liefern
  // championIds mit Offset +60000 (belegt in der Nutzer-DB: 60015 = Sivir,
  // 60081 = Ezreal) — Data Dragon kennt diese IDs nicht. Der Offset deckt eine
  // zweite Champion-Rotation ab; Normalisierung rechnet die Basis-Champion-ID
  // (id − 60000) auf, damit Name und Icon auch dort funktionieren.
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

  // Ability-Bilder kommen ausschliesslich aus championFull.json. Viele reale
  // Champions verwenden interne Dateinamen (NautilusAnchorDrag.png statt
  // NautilusQ.png); ein erratener Slug wuerde als 403/Broken-Image enden.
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

  // Stat-Shard-Icons liegen auf dem offiziellen Data-Dragon-CDN, auch wenn
  // runesReforged sie nicht indiziert. null → Text-Fallback im UI.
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

  // Ein ID-Vertrag für Suche, Imports, Empfehlungen und Live-Kaufziele.
  // sourcePatch ist Statistik-Provenienz; niemals mit assetVersion gleichsetzen.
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

  // Ohne Kontext bleibt reine historische Goldmathe aufrufbar. Bekannte
  // Angebote/Transformationen sind auch dann niemals Kaufziele.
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

  // Builds v2: pro Champion (und Standard) mehrere benannte Builds.
  //   { default: Container, perChamp: { [championId]: Container } }
  //   Container = { builds: [{ name, items:[id], off:[posIdx] }], active }
  // off = abgewählte Positionen (Indizes in items, damit Duplikate wie
  // 2x Langschwert einzeln schaltbar sind).
  // SQLite-JSON robust lesen: ein korrupter Altbestand oder eine manuelle
  // Bearbeitung darf keinen Event-Handler mehr stumm abbrechen —
  // vorher warf JSON.parse ungefangen und der Klick "tat einfach nichts".
  // Korrupte Werte werden entfernt, der Fallback greift.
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
    // ganz altes Single-Build-Format
    const legacy = this.readJSON("build", []);
    return { default: mkContainer("Standard", legacy, []), perChamp: {} };
  },

  saveBuilds(builds) {
    AppStorage.setItem("builds_v2", JSON.stringify(builds));
  },

  // Container (builds[]+active) eines Scopes holen, bei Bedarf anlegen.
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

  // ---- Favoriten ---------------------------------------------------------
  // Genau ein Build pro Champion kann als Favorit markiert sein. Der Favorit
  // wird im Live-Tab und vom Gold-Overlay bevorzugt (Spec: "nur diesen Build").
  // Favorit-Flag ist die einzige Wahrheit (unabhängig davon, ob der Build
  // Items hat) — sonst ließe sich ein leerer Favorit nicht wieder abwählen.
  getFavoriteBuild(champId) {
    const c = this.getBuilds().perChamp[champId];
    if (!c) return null;
    const i = c.builds.findIndex((b) => b.fav);
    return i >= 0 ? { build: c.builds[i], index: i } : null;
  },

  // Build als Favorit setzen (exklusiv) und aktiv machen. index<0 = Favorit
  // für diesen Champion aufheben.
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

  // Manuell als erledigt markierte Build-Schritte (pro Partie). Nötig weil
  // die Live-API den dedizierten Stiefel-Slot nicht meldet — Stiefel sind
  // für uns unsichtbar, obwohl gekauft.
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

  // Build ohne die übersprungenen Schritte (jeder Skip frisst genau ein
  // passendes Vorkommen, Duplikate im Build bleiben sonst erhalten)
  effectiveBuild(build) {
    const counts = this.ownedCounts(this.getSkips());
    const result = [];
    for (const id of build) {
      if (counts[id] > 0) counts[id]--;
      else result.push(id);
    }
    return result;
  },

  // Zielmodus: "build" = feste Reihenfolge, "manual" = vom Spieler
  // angeklicktes Wunsch-Item (Shop-Auswahl meldet die Live-API nicht)
  getTargetMode() {
    return AppStorage.getItem("targetMode_v1") || "build";
  },

  setTargetMode(mode) {
    AppStorage.setItem("targetMode_v1", mode);
  },

  // Optionale globale Tasten zum Wechseln des Companion-Itemziels. Leer =
  // bewusst unbelegt; die Konfiguration löst selbst keinerlei Spielaktion aus.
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

  // Overlay-Item-Anzeige: "name" (Itemname) oder "icon" (nur Item-Bild)
  getOverlayItemMode() {
    return AppStorage.getItem("overlayItemMode_v1") || "name";
  },

  setOverlayItemMode(mode) {
    AppStorage.setItem("overlayItemMode_v1", mode);
  },

  // ---- Overlay-Panels (frei verschiebbar + Hold-to-Show) -----------------
  // Reihenfolge = Default-Stapel im Overlay (oben nach unten). nameKey → i18n,
  // gemeinsam genutzt vom Overlay (Move-Modus-Platzhalter) und vom Hauptfenster
  // (Sichtbarkeits-Einstellungen). Panel-IDs decken sich mit den DOM-IDs in
  // overlay.html.
  OVERLAY_PANELS: [
    { id: "panel", nameKey: "overlay.panel.items" },
    { id: "skills", nameKey: "overlay.panel.skills" },
    { id: "itemdiff", nameKey: "overlay.panel.itemdiff" },
    { id: "wards", nameKey: "overlay.panel.wards" },
    { id: "timers", nameKey: "overlay.panel.timers" },
    // Inhibitor-Zahlen liegen im Minimaplayer #inhibitor-timers und in der
    // Zeitachse #timers, nicht in einem eigenen verschiebbaren Panel;
    // movable:false = nur Hold-Registry (kein gleichnamiges DOM-Element).
    { id: "inhibitors", nameKey: "overlay.panel.inhibitors", movable: false },

    { id: "jungler", nameKey: "jungle.panel.title" },
    // W3: eigene statische Route (Default-Hold Tab wie alle Panels).
    { id: "jungle-route", nameKey: "jungleRoute.title" },
  ],

  // Panel-Position in den sichtbaren Bereich klemmen. Monitor/Auflösung kann
  // zwischen zwei Starts wechseln, sonst läge ein gespeichertes Panel evtl.
  // komplett außerhalb und wäre nicht mehr greifbar.
  clampPanelPos(x, y, panelW, panelH, viewW, viewH) {
    const maxX = Math.max(0, viewW - panelW);
    const maxY = Math.max(0, viewH - panelH);
    return {
      x: Math.max(0, Math.min(x, maxX)),
      y: Math.max(0, Math.min(y, maxY)),
    };
  },

  // Hold-to-Show-Konfig eines Panels aus dem overlayHold_v1-Objekt lesen.
  // DEFAULT (fehlender/kaputter Eintrag): Tab-gated — vom Nutzer ausdrücklich
  // als Standard gewünscht ("standardmäßig Tab").
  holdConfigFor(all, panelId) {
    const e = all && all[panelId];
    const mode = e && e.mode === "always" ? "always" : "hold";
    const key = e && typeof e.key === "string" && e.key ? e.key : "Tab";
    return { mode, key };
  },

  // Endgültige Hold-Sichtbarkeit eines Panels: "always" immer sichtbar, sonst
  // nur solange die zugehörige Taste gedrückt ist. Kombiniert der Aufrufer mit
  // der datengetriebenen Sichtbarkeit (hidden-Attribut der Renderer).
  panelHoldVisible(cfg, downKeys) {
    return cfg.mode === "always" || downKeys.has(cfg.key);
  },

  // Distinkte Tasten, die aktuell irgendein Panel im Hold-Modus braucht.
  distinctHoldKeys(all, panelIds) {
    const keys = new Set();
    for (const id of panelIds) {
      const c = this.holdConfigFor(all, id);
      if (c.mode === "hold") keys.add(c.key);
    }
    return [...keys];
  },

  // Gemeinsame Poll-Liste für Hold-to-Show und Itemziel-Hotkeys. Das Backend
  // liest ausschließlich den globalen Tastenzustand und sendet Flanken zurück.
  distinctMonitoredKeys(allHold, panelIds, hotkeys) {
    const keys = new Set(this.distinctHoldKeys(allHold, panelIds));
    if (hotkeys?.previous) keys.add(hotkeys.previous);
    if (hotkeys?.next) keys.add(hotkeys.next);
    return [...keys];
  },

  // ---- Mayhem-Tier-Overlay (ARAM Mayhem / Arena) -------------------------
  // Schalter (Default AUS), geteilt zwischen Hauptfenster und Overlay.
  getMayhemEnabled() {
    return AppStorage.getItem("mayhemTier_v1") === "1";
  },
  setMayhemEnabled(on) {
    AppStorage.setItem("mayhemTier_v1", on ? "1" : "0");
  },
  // Item-Progress-Overlay (Default AN; "0" schaltet aus). #panel hatte früher
  // als einziges Modul keinen Schalter → Bild 2 State-Flow-Bug.
  getItemProgressEnabled() {
    return AppStorage.getItem("itemProgress_v1") !== "0";
  },
  setItemProgressEnabled(on) {
    AppStorage.setItem("itemProgress_v1", on ? "1" : "0");
  },
  // Objektiv- & Death-Timer-Overlay (Default AN; "0" schaltet aus).
  getTimersEnabled() {
    return AppStorage.getItem("timers_v1") !== "0";
  },
  setTimersEnabled(on) {
    AppStorage.setItem("timers_v1", on ? "1" : "0");
  },
  // Eigener Inhibitor-Timer-Schalter (T5.1, Default AN; "0" schaltet aus).
  // Fehlende Werte leitet das Backend aus timers_v1 ab (Migration v11 und
  // jeder Import); der Getter selbst liest timers_v1 bewusst nie.
  getInhibitorsEnabled() {
    return AppStorage.getItem("inhibitors_v1") !== "0";
  },
  setInhibitorsEnabled(on) {
    AppStorage.setItem("inhibitors_v1", on ? "1" : "0");
  },
  // Skill-Order-Overlay (Default AN).
  getSkillsEnabled() {
    return AppStorage.getItem("skills_v1") !== "0";
  },
  setSkillsEnabled(on) {
    AppStorage.setItem("skills_v1", on ? "1" : "0");
  },
  // Item-Wert-Differenz-Overlay (Default AN).
  getItemDiffEnabled() {
    return AppStorage.getItem("itemdiff_v1") !== "0";
  },
  setItemDiffEnabled(on) {
    AppStorage.setItem("itemdiff_v1", on ? "1" : "0");
  },
  // Kontrollaugen-Zähler (Default AUS; nur "1" schaltet ein). Neue
  // Companion-Präferenz: fehlend oder kaputt bleibt aus.
  getWardsEnabled() {
    return AppStorage.getItem("wards_v1") === "1";
  },
  setWardsEnabled(on) {
    AppStorage.setItem("wards_v1", on ? "1" : "0");
  },
  // Eigene statische Jungle-Route (Default AUS; nur "1" schaltet ein).
  // Frontend-owned, bewusst getrennt von jungleTracker_v1 (Gegnertracker).
  getJungleRouteEnabled() {
    return AppStorage.getItem("jungleRoute_v1") === "1";
  },
  setJungleRouteEnabled(on) {
    AppStorage.setItem("jungleRoute_v1", on ? "1" : "0");
  },
  // Live-Client meldet Mayhem als KIWI und Arena als CHERRY (Mitschnitte
  // 2026-09-23: Queue 2400 bzw. 1740). ARAM bleibt, weil der Client Mayhem
  // im Champ Select noch als ARAM ausgibt.
  augmentMode(gameMode) {
    const context = this.normalizeContext(typeof gameMode === "object" ? gameMode : { gameMode });
    return context.augmentsApplicable ? context.mode.toLowerCase() : null;
  },
  mayhemMode(gameMode) {
    return this.augmentMode(gameMode) != null;
  },
  // Champion-Bezeichner → numerische ID. Robust gegen die verschiedenen Formen:
  // die Live-Client-API liefert den ANZEIGENAMEN ("Miss Fortune"), Data Dragon
  // den Slug ("MissFortune"). normalize() entfernt Leerzeichen/Apostrophe/Punkte,
  // sodass beide Formen (und Lokalisierungs-Eigenheiten) auf denselben Schlüssel
  // fallen. Index wird memoisiert und bei champs-Neuladen (Locale) neu gebaut.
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

  // ---- Skill-Reihenfolge je Champion (fürs Skill-Order-Overlay) ----------
  // Das Hauptfenster persistiert beim Laden einer Empfehlung die volle
  // 18er-Reihenfolge; das Overlay liest sie per Champion-ID. { order, priority }.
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

  // Anzeigeziel auflösen: manuelles Ziel solange unbesessen, sonst
  // nächstes ganzes Item der Build-Reihenfolge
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

  // Noch offene, aktivierte Build-Einträge in gespeicherter Reihenfolge. Bereits
  // gekaufte fertige Items schreiben ihre Rezeptkomponenten wie nextTargets()
  // gut. Gleiche Item-IDs werden dedupliziert, weil ein manuelles Ziel per ID
  // und nicht per Build-Position gespeichert wird.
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

  // Ziel zyklisch vor/zurück wechseln; bei keinem aktuellen manuellen Ziel ist
  // das normale Companion-Ziel der Ausgangspunkt. Reine Funktion bezüglich der
  // Auswahl — Persistenz übernimmt der Aufrufer nur während einer Partie.
  cycleBuildTarget(build, ownedIds, currentTarget, direction, context) {
    const targets = this.remainingBuildTargets(build, ownedIds, context);
    if (!targets.length) return null;
    const step = direction < 0 ? -1 : 1;
    const index = targets.indexOf(currentTarget);
    if (index < 0) return step < 0 ? targets[targets.length - 1] : targets[0];
    return targets[(index + step + targets.length) % targets.length];
  },

  // Im Champ Select gemerkter eigener Pick (vom Hauptfenster geschrieben)
  getCurrentChamp() {
    return this.readJSON("currentChamp", null);
  },

  setCurrentChamp(champ) {
    AppStorage.setItem("currentChamp", JSON.stringify(champ));
  },

  // Aktiver Build-Container: Champ-Build wenn Pick bekannt und (falls im
  // Spiel) der Live-Champion dazu passt — sonst Standard-Build.
  // Rückgabe: { list, off, champActive, champId } — list = gespeicherte
  // Reihenfolge, off = abgewählte Positionen (Indizes in list, damit
  // doppelte Items wie 2x Langschwert einzeln schaltbar sind).
  activeBuildSource(liveChampName) {
    const builds = this.getBuilds();
    const cur = this.getCurrentChamp();
    if (cur && (!liveChampName || liveChampName === cur.name)) {
      const c = builds.perChamp[cur.id];
      // Favorit hat Vorrang vor dem aktiven Build (Spec: "nur diesen Build")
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

  // Aktiver Build für die Gold-Logik: abgewählte Positionen und pro Partie
  // übersprungene Schritte herausgefiltert.
  getBuild(liveChampName, context) {
    const src = this.activeBuildSource(liveChampName);
    return this.effectiveBuild(src.list.filter((_, i) => !src.off.includes(i)))
      .filter(id => this.itemAllowed(id, context, "target"));
  },

  // LoL-Item-Set-JSON (Client-Export): [{ title, associatedChampions,
  // blocks: [{ items: [{ id, count }] }] }]. Übernimmt die komplette
  // Kaufreihenfolge inkl. Teilitems; nur Verbrauchsgüter (Tränke, Wards)
  // und Gratis-Trinkets fliegen raus.
  // Rückgabe: { ids, champions, title } oder null wenn kein Item-Set-JSON.
  parseItemSet(text, context) {
    let data;
    try {
      // Toleranz für umschließende Anführungszeichen aus manchen Copy-Quellen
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
          // Raus: Nicht-Kaufbares, Verbrauchsgüter, Gratis-Trinkets sowie
          // Starter-Items (Dorans, Tränke, Wards: "fertig" aber unter 500 G —
          // echte Komponenten wie Schwerter bauen weiter und bleiben drin)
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
    // Eine ausdrückliche ID wird nie durch den gleichnamigen Modus-Alias ersetzt.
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

  // Wert bereits gekaufter Komponenten im Rezeptbaum (jede nur einmal zählen)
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

  // Rezeptbaum eines Items als Guthaben gutschreiben: wer das fertige Item
  // besitzt, hat dessen Komponenten-Schritte in der Kaufreihenfolge erledigt
  // (Komponenten verschwinden beim Zusammenbau aus dem Inventar).
  creditTree(id, counts) {
    for (const c of this.items[id]?.from || []) {
      counts[c] = (counts[c] || 0) + 1;
      this.creditTree(c, counts);
    }
  },

  nextBuildItem(build, ownedIds, context) {
    return this.nextTargets(build, ownedIds, context).step;
  },

  // Nächster offener Kaufschritt (auch Teilitem) UND nächstes ganzes Item —
  // beides zusammen erlaubt Backport-Planung. final == step wenn der
  // nächste Schritt selbst ein ganzes Item ist.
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

  // Noch fehlende Direkt-Komponenten eines Items — bereits besessene oder
  // in fertige Items verbaute fallen raus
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

  // Netto-Kosten eines Items nach Abzug besessener Komponenten.
  // ABSICHTLICH ohne creditTree(): der Shop rabattiert nur Komponenten, die
  // physisch im Inventar liegen — eine in einem anderen fertigen Item
  // verbaute Komponente muss neu gekauft werden. creditTree() ist die
  // Fortschritts-Semantik von nextTargets() (Schritt erledigt), NICHT die
  // Kosten-Semantik. Die beiden dürfen hier nicht angeglichen werden.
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

  // Komponenten-Gold (Handoff §3/§8/§9) — EINE Logik für Live-Karte, Settings-
  // Preview und In-Game-Overlay: Direkt-Komponenten des Ziel-Items billigste-
  // zuerst gegen einen simulierten Geldbeutel bewerten. Kaufbare Komponenten
  // verbrauchen den Geldbeutel; jede Zeile trägt dadurch ihr eigenes, reales
  // Golddefizit (missing) statt des Item-Totals. goldBefore = Geldbeutelstand,
  // gegen den DIESE Zeile bewertet wurde (für Fortschrittsbalken).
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
      // Auch verbaubare Unterkomponenten sind endlich: derselbe gehaltene
      // Gegenstand darf nicht zwei Schwester-Rezepte gleichzeitig rabattieren.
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

  // ---- Draft-Intelligenz (Team-Traits + Lane-Matchups) -------------------
  // Rein heuristisch; das Backend liefert grobe Team-Zusammensetzungs-Zähler
  // und Lane-Matchup-Verdikte. Alles hier ist defensiv: fehlt/kaputt etwas,
  // wird lieber ausgeblendet als geraten (Prinzip „nie Daten erfinden").
  //
  // Feste Trait-Reihenfolge — steuert Anzeige-Reihenfolge UND i18n-Keys
  // ("trait.<key>"). Bewusst als Array (nicht Objekt-Schlüssel), damit die
  // Reihenfolge deterministisch ist.
  DRAFT_TRAITS: ["engage", "frontline", "peel", "scaling", "burst"],

  // Bekannte (aufgedeckte) Champions eines Teams. Defensiv gegen fehlendes
  // Team-Objekt oder Nicht-Zahlen.
  draftTeamKnown(teamObj) {
    return Number(teamObj?.known) || 0;
  },

  // Aufgedeckte, aber (noch) unbekannte Picks eines Teams (z. B. Backend
  // kennt den Champion-Namen nicht). > 0 → kleiner Hinweis in der UI.
  draftTeamUnknown(teamObj) {
    return Number(teamObj?.unknown) || 0;
  },

  // Geordnete Trait-Zeilen eines Teams: [{ key, count }] in DRAFT_TRAITS-
  // Reihenfolge. Kein Team-Objekt → null (Aufrufer blendet die Spalte aus).
  // Ein Zähler 0 ist ECHTE Info (0 Engage-Champs), kein fehlender Wert — die
  // Zeile bleibt also, nur eine ganz fehlende Spalte verschwindet.
  draftTraitRows(teamObj) {
    if (!teamObj || typeof teamObj !== "object") return null;
    return this.DRAFT_TRAITS.map((key) => ({ key, count: Number(teamObj[key]) || 0 }));
  },

  // Verdikt → CSS-Klasse fürs Matchup-Chip. Unbekanntes Verdikt → neutral.
  matchupVerdictClass(verdict) {
    if (verdict === "FAVORED") return "verdict-favored";
    if (verdict === "UNFAVORED") return "verdict-unfavored";
    return "verdict-even";
  },

  // Backend-Antwort defensiv normalisieren. Gibt ein sauberes Objekt zurück
  // ODER null, wenn die Sektion ausgeblendet werden soll:
  //   - kein/kaputtes intel → null
  //   - keine Matchups UND beide Teams haben 0 bekannte Champs → null
  // Matchups mit fehlender championId oder verdict fliegen raus (defensiv).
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

  // ---- Trinket-Empfehlung + Ward-Tipps (rein heuristisch) ----------------
  // Positionswerte wie im champ-select-Event ("top"/"jungle"/"middle"/
  // "bottom"/"utility"); leer im Blind Pick/ARAM. Alles defensiv: unbekannte
  // Position → null/[] (Block ausgeblendet), fehlende enemyTraits = 0 Zähler.
  DRAFT_POSITIONS: ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"],

  // Trait-Zähler defensiv lesen (fehlendes Team-Objekt/Nicht-Zahl → 0).
  draftTraitCount(traits, key) {
    return Number(traits && traits[key]) || 0;
  },

  // Beschwörer-Trinket-Empfehlung. Rückgabe { trinket, reasonKey } oder null,
  // wenn die Position fehlt/unbekannt ist (Block ausblenden). Simple, feste
  // Tabelle:
  //   utility → Sweeper (Vision-Kontrolle, Wards des Gegner-Supports räumen)
  //   jungle  → Sweeper (Gegner-Wards vor Ganks/Objektiven räumen)
  //   Lane gegen viel Burst (enemy.burst ≥ 2) → nach der Lane-Phase auf Sweeper
  //   sonst Lane → Gelbes Trinket (Standard: eigene Lane-Vision)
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

  // Rollenspezifische Ward-Tipps als i18n-Schlüssel (3 statisch je Rolle). Kein
  // Champion-spezifisches Wissen, nur allgemeingültige Karten-Positionen.
  WARD_TIPS: {
    TOP: ["draft.ward.top.riverBush", "draft.ward.top.triBush", "draft.ward.top.flank"],
    JUNGLE: ["draft.ward.jungle.buffEntrances", "draft.ward.jungle.objectivePits", "draft.ward.jungle.crossmap"],
    MID: ["draft.ward.middle.sideBushes", "draft.ward.middle.riverEntrances", "draft.ward.middle.roamTracking"],
    ADC: ["draft.ward.bottom.riverBush", "draft.ward.bottom.triBush", "draft.ward.bottom.dragonSetup"],
    SUPPORT: ["draft.ward.utility.laneBushes", "draft.ward.utility.riverControl", "draft.ward.utility.roamCoverage"],
  },

  // Ward-Tipps für eine Position: die statische Rollen-Liste plus EIN defensiver
  // Zusatz-Tipp, wenn das Gegnerteam viel Engage hat (enemy.engage ≥ 2).
  // Dedupliziert (Reihenfolge erhalten), auf 4 gekappt. Leere/unbekannte
  // Position → [] (Block ausblenden).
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

  // ---- Level-für-Level Lane-Plan (18 Level, rein heuristisch) -------------
  // Aus der vollen Skill-Reihenfolge (Q/W/E/R × 18) plus dem aggregierten
  // Early-/Late-Vorteil (−1|0|1, Vorzeichen über alle Matchups) einen 18er-Plan
  // ableiten. Jeder Eintrag { level, advantage, spike, actionKey }.
  //   advantage: Level 1–8 → earlyAdv, 12–18 → lateAdv; 9–11 Übergang → 0,
  //              außer beide Phasen stimmen im Vorzeichen überein (dann dieser).
  //   spike:     Ult-Level 6/11/16 — aber nur, wenn die Skill-Order dort
  //              wirklich R legt — plus das Level, auf dem der erste Basis-Skill
  //              Rang 5 erreicht (typischerweise 9). Nie geraten.
  //   actionKey: deterministische Tabelle aus Phase + Spike + Vorteil.
  // Fehlende/unbrauchbare Skill-Order → null (Sektion bleibt aus).
  PLAN_SKILL_KEYS: ["Q", "W", "E", "R"],

  generateLevelPlan(skillOrder, earlyAdv, lateAdv) {
    if (!Array.isArray(skillOrder) || skillOrder.length < 18) return null;
    const order = skillOrder.slice(0, 18);
    if (!order.every((k) => this.PLAN_SKILL_KEYS.includes(k))) return null;

    const sign = (n) => (n > 0 ? 1 : n < 0 ? -1 : 0);
    const early = sign(earlyAdv);
    const late = sign(lateAdv);

    // Spike-Level bestimmen: Ult-Level nur zählen, wenn dort echt R liegt;
    // dazu das Level, auf dem der erste Basis-Skill Rang 5 erreicht.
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
      else advantage = early !== 0 && early === late ? early : 0; // Übergang
      const spike = spikes.has(level);
      const ult = order[level - 1] === "R";
      plan.push({ level, advantage, spike, actionKey: this.planActionKey(phase, spike, ult, advantage) });
    }
    return plan;
  },

  // Deterministische Aktions-Tabelle: Spike-Level dominieren (Ult vs. Skill-Max),
  // sonst phasen-generischer Rat nach Vorteil. Alles allgemeingültig, nichts
  // Champion-spezifisches (8 Schlüssel).
  planActionKey(phase, spike, ult, advantage) {
    if (spike) return ult ? "draft.plan.action.spikeUlt" : "draft.plan.action.spikePower";
    if (phase === "early") {
      return advantage > 0 ? "draft.plan.action.earlyAggro" : advantage < 0 ? "draft.plan.action.earlySafe" : "draft.plan.action.earlyFarm";
    }
    if (phase === "mid") return "draft.plan.action.midRotate";
    return advantage < 0 ? "draft.plan.action.lateDefensive" : "draft.plan.action.lateGroup";
  },

  // Early-/Late-Vorteil über alle Matchups mitteln und auf ein Vorzeichen
  // reduzieren (−1|0|1). Keine Matchups → { earlyAdv: 0, lateAdv: 0 }.
  aggregateMatchupAdv(matchups) {
    const list = Array.isArray(matchups) ? matchups : [];
    if (list.length === 0) return { earlyAdv: 0, lateAdv: 0 };
    const sum = (sel) => list.reduce((a, m) => a + (Number(m && m[sel]) || 0), 0);
    const sign = (n) => (n > 0 ? 1 : n < 0 ? -1 : 0);
    return { earlyAdv: sign(sum("early")), lateAdv: sign(sum("late")) };
  },

  // ---- Game Prediction (rein heuristisch) ---------------------------------
  // Team-Vergleich aus den Trait-Zählern: Early aus Engage+Burst, Late aus
  // Scaling. Rückgabe { early: -1|0|1, late: -1|0|1, tipKey } oder null, wenn
  // eines der Teams 0 bekannte Champs hat (Vergleich wäre nicht belastbar).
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
