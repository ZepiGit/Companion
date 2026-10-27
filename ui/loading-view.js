// Loading overview for the live tab. It uses the same `loading-screen` payload as the
// native loadscreen overlay, but renders it as a readable two-team list in the live tab.
// Activation is fully independent: the loading phase must be active (payload) AND the
// live tab's own switch (get_loadscreen_live_enabled, default false) must be on. The
// native overlay window (loadscreen_on / #ls-toggle) is not affected.
(() => {
  let host = null;
  let snapshot = null;      // last accepted active payload
  let generation = -1;
  let revision = -1;
  let ended = false;        // terminal latch: active:false seen for this generation
  let enabled = false;      // own live switch (native settings.json)
  let inited = false;
  let renderSeq = 0;        // async meta loads may write only the latest render pass
  let metaLoading = false;
  let lastVisible = false;

  const t = (key) => (typeof I18N !== "undefined" && typeof I18N.t === "function" ? I18N.t(key) : key);
  const finite = (v) => typeof v === "number" && Number.isFinite(v) && v >= 0;
  const fieldOn = (key) => AppStorage.getItem(`lsField_${key}`) !== "0";

  const ROLE_LABEL = {
    TOP: "tiers.role.top", JUNGLE: "tiers.role.jungle", JGL: "tiers.role.jungle",
    MIDDLE: "tiers.role.mid", MID: "tiers.role.mid",
    BOTTOM: "tiers.role.adc", BOT: "tiers.role.adc", ADC: "tiers.role.adc",
    UTILITY: "tiers.role.support", SUPPORT: "tiers.role.support", SUP: "tiers.role.support",
  };

  // Only placeable rows count: team 1|2, slot 0-4. For duplicate slots (a broken
  // fetch) the first entry wins. Nothing is guessed.
  function validPlayers(list) {
    const seen = new Set();
    const out = [];
    for (const p of (Array.isArray(list) ? list : [])) {
      if (!p || (p.team !== 1 && p.team !== 2)) continue;
      if (!Number.isInteger(p.slot) || p.slot < 0 || p.slot > 4) continue;
      const key = `${p.team}-${p.slot}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(p);
    }
    return out;
  }

  function ownTeam(players) {
    const own = players.filter((p) => p.self === true);
    return own.length === 1 ? own[0].team : null;
  }

  function results(p) {
    return Array.isArray(p.recentResults) && p.recentResults.length
      && p.recentResults.every((v) => v && typeof v.win === "boolean")
      ? p.recentResults.slice(0, 10) : null;
  }

  function formText(p) {
    const run = results(p);
    if (run) return `${run.filter((v) => v.win).length}/${run.length}`;
    if (!Number.isInteger(p.recentGames) || p.recentGames <= 0) return null;
    if (!finite(p.recentWinRate) || p.recentWinRate > 1) return null;
    return `${Math.round(p.recentWinRate * p.recentGames)}/${p.recentGames}`;
  }

  function rankText(p) {
    if (p.bot || typeof p.tier !== "string" || p.tier === "NONE" || p.tier === "") {
      if (!p.bot && typeof p.prevTier === "string" && p.prevTier && p.prevTier !== "NONE") {
        return { text: `${t("loadingView.rankPrevSeason")} ${t(`profile.tier.${p.prevTier}`)}`, cls: "lv-rank--prev" };
      }
      return null;
    }
    const tierName = t(`profile.tier.${p.tier}`);
    if (tierName === `profile.tier.${p.tier}`) return null; // unknown tier: claim nothing
    const apex = ["MASTER", "GRANDMASTER", "CHALLENGER"].includes(p.tier);
    const div = apex ? "" : ` ${p.division ?? ""}`.trim();
    const lp = Number.isInteger(p.lp) && p.lp >= 0 ? ` · ${p.lp} LP` : "";
    return { text: `${tierName}${div ? ` ${div}` : ""}${lp}`, cls: "lv-rank--placed" };
  }

  function recentChips(p) {
    const run = results(p);
    if (!run) return null;
    const wrap = el("div", "lv-recent");
    wrap.setAttribute("role", "img");
    const seq = run.map((v) => t(v.win ? "loadingView.win" : "loadingView.loss")).join(" ");
    wrap.setAttribute("aria-label", `${t("loadingView.recent")}: ${seq}`);
    for (const v of run) {
      wrap.appendChild(el("span", `lv-res ${v.win ? "win" : "loss"}`, v.win ? "W" : "L"));
    }
    return wrap;
  }

  function statCell(field, labelKey, value, cls) {
    const cell = el("div", `lv-stat${cls ? ` ${cls}` : ""}`);
    cell.dataset.field = field;
    cell.appendChild(el("span", "lv-stat-label", t(labelKey)));
    cell.appendChild(el("span", "lv-stat-val", value));
    cell.title = t(labelKey);
    cell.dataset.i18nTitle = labelKey;
    return cell;
  }

  function playerRow(p, champUrl, champName) {
    const row = el("div", `lv-row${p.self === true ? " lv-row--self" : ""}`);

    const icon = el("div", "lv-icon");
    if (champUrl) icon.appendChild(imgEl(champUrl, "", champName || p.name || ""));
    row.appendChild(icon);

    const main = el("div", "lv-main");
    const nameLine = el("div", "lv-name-line");
    nameLine.appendChild(el("span", "lv-name", p.name || t("loadingView.unknownName")));
    if (p.bot === true) {
      const badge = el("span", "lv-bot-badge", t("loadingView.bot"));
      badge.dataset.i18n = "loadingView.bot";
      nameLine.appendChild(badge);
    }
    main.appendChild(nameLine);
    if (champName) main.appendChild(el("div", "lv-champion", champName));
    const rank = rankText(p);
    if (rank && fieldOn("rank")) main.appendChild(el("div", `lv-rank ${rank.cls}`, rank.text));
    row.appendChild(main);

    const stats = el("div", "lv-stats");
    // Role: the backend supplies the assigned position. Unknown strings are not
    // shown, and no lane is guessed.
    if (fieldOn("role")) {
      const roleKey = ROLE_LABEL[String(p.mainRole || "").toUpperCase()];
      if (roleKey) {
        stats.appendChild(statCell("role", "settings.ls.role", t(roleKey)));
      }
    }
    if (fieldOn("champwr") && Number.isInteger(p.champGames) && p.champGames > 0
      && Number.isInteger(p.champWins) && p.champWins >= 0 && p.champWins <= p.champGames) {
      const wr = Math.round((p.champWins / p.champGames) * 100);
      stats.appendChild(statCell("champwr", "settings.ls.champwr", `${wr}% · ${p.champGames}`, wr >= 50 ? "lv-stat--good" : "lv-stat--bad"));
    }
    const form = fieldOn("form") ? formText(p) : null;
    if (form) {
      const w = Number(form.split("/")[0]);
      const n = Number(form.split("/")[1]);
      stats.appendChild(statCell("form", "settings.ls.form", form, w * 2 > n ? "lv-stat--good" : "lv-stat--bad"));
    }
    const k = p.champKda;
    if (fieldOn("kda") && k && finite(k.k) && finite(k.d) && finite(k.a)) {
      const ratio = k.d === 0 ? (k.k + k.a > 0 ? "∞" : "0.0") : ((k.k + k.a) / k.d).toFixed(1);
      stats.appendChild(statCell("kda", "settings.ls.kda", `${k.k.toFixed(1)} / ${k.d.toFixed(1)} / ${k.a.toFixed(1)} (${ratio})`));
    }
    if (Number.isInteger(p.masteryPoints) && p.masteryPoints > 0) {
      const m = p.masteryPoints;
      const text = m >= 1_000_000 ? `${(m / 1_000_000).toFixed(1)} M` : m >= 1_000 ? `${Math.round(m / 1000)} k` : String(m);
      stats.appendChild(statCell("mastery", "loadingView.mastery", text));
    }
    if (stats.childElementCount) row.appendChild(stats);
    else row.appendChild(el("div", "lv-stats lv-stats--empty"));

    const chips = fieldOn("form") ? recentChips(p) : null;
    if (chips) row.appendChild(chips);
    return row;
  }

  function teamBlock(team, players, isOwn) {
    const block = el("section", `lv-team${isOwn ? " lv-team--own" : ""}`);
    const head = el("div", "lv-team-head");
    const label = el("span", "lv-team-label");
    if (isOwn !== null) {
      label.textContent = t(isOwn ? "loadingView.ownTeam" : "loadingView.enemyTeam");
      label.dataset.i18n = isOwn ? "loadingView.ownTeam" : "loadingView.enemyTeam";
    } else {
      label.textContent = t(team === 1 ? "loadingView.blueSide" : "loadingView.redSide");
      label.dataset.i18n = team === 1 ? "loadingView.blueSide" : "loadingView.redSide";
    }
    head.appendChild(label);
    head.appendChild(el("span", "lv-team-count", `${players.length}`));
    block.appendChild(head);

    const rows = el("div", "lv-rows");
    for (const p of players) {
      const champ = LolData.champById(p.championId);
      rows.appendChild(playerRow(p, LolData.champIconUrl(p.championId), champ?.name));
    }
    block.appendChild(rows);
    return block;
  }

  function render() {
    if (!host || !host.isConnected) return;
    const seq = ++renderSeq;
    const visible = snapshot?.active === true;
    if (!visible) return;

    const players = validPlayers(snapshot.players);
    const frag = document.createDocumentFragment();

    const head = el("div", "lv-head");
    const title = el("h2", "lv-title");
    title.appendChild(el("span", null, t("loadingView.title")));
    const titleSpan = title.firstChild;
    titleSpan.dataset.i18n = "loadingView.title";
    head.appendChild(title);
    const prov = el("span", "lv-prov");
    let provText = t("loadingView.provenance");
    if (snapshot.mode) provText += ` · ${snapshot.mode}`;
    prov.textContent = provText;
    prov.title = t("loadingView.provenance");
    prov.dataset.i18nTitle = "loadingView.provenance";
    head.appendChild(prov);
    frag.appendChild(head);

    // Roster still loading: show an honest loading state instead of invented rows.
    if (!players.length) {
      frag.appendChild(stateCard("loading", "loadingView.loadingRoster", "loadingView.loadingRosterBody"));
      host.replaceChildren(frag);
      return;
    }

    const own = ownTeam(players);
    const teamIds = own === 1 ? [1, 2] : own === 2 ? [2, 1] : [1, 2];
    const teams = el("div", "lv-teams");
    for (const team of teamIds) {
      const roster = players.filter((p) => p.team === team)
        .sort((a, b) => a.slot - b.slot);
      teams.appendChild(teamBlock(team, roster, own === null ? null : team === own));
    }
    frag.appendChild(teams);
    host.replaceChildren(frag);

    // Champion icons need Data Dragon. Render once more after the load.
    if (typeof LolData !== "undefined" && LolData.champById && !LolData.champs && !metaLoading) {
      metaLoading = true;
      LolData.loadMeta().then(() => {
        if (seq === renderSeq && snapshot?.active) render();
      }).catch(() => { /* without icons, name and stats stay readable */ })
        .finally(() => { metaLoading = false; });
    }
  }

  function sync() {
    if (!host) host = document.getElementById("live-loading");
    if (!host) return false;
    const visible = enabled && snapshot?.active === true;
    host.hidden = !visible;
    document.body.classList.toggle("loading-stats-active", visible);
    // Render only while the live tab is visible. Otherwise the 4 Hz background syncs
    // would rebuild a hidden DOM. This check is inline instead of liveTabVisible():
    // loading-view.js loads before tab-router.js, and the early enabled callback can
    // run before that function is defined.
    const tabVisible = !document.hidden && document.getElementById("tab-live")?.classList.contains("active");
    if (visible && tabVisible) render();
    if (visible !== lastVisible) {
      lastVisible = visible;
      window.dispatchEvent(new CustomEvent("loading-view:visibility-changed", { detail: { visible } }));
    }
    return visible;
  }

  function receive(payload) {
    if (!payload || typeof payload.active !== "boolean") return;
    if (!Number.isSafeInteger(payload.generation) || payload.generation < 1) return;
    if (!Number.isSafeInteger(payload.revision) || payload.revision < 1) return;
    if (payload.generation < generation) return;
    if (payload.generation === generation && (ended || payload.revision <= revision)) return;
    if (payload.generation > generation) { revision = -1; ended = false; }
    generation = payload.generation;
    revision = payload.revision;
    ended = ended || !payload.active;
    snapshot = payload.active
      ? {
        active: true, generation, revision,
        mode: typeof payload.mode === "string" ? payload.mode : null,
        mapId: Number.isInteger(payload.mapId) ? payload.mapId : null,
        players: Array.isArray(payload.players) ? payload.players : [],
      }
      : null;
    sync();
  }

  window.LoadingView = {
    init() {
      if (inited) return;
      inited = true;
      host = document.getElementById("live-loading");
      if (!host) return;
      const tauri = window.__TAURI__;
      if (!tauri?.core?.invoke || !tauri?.event?.listen) return; // Browser preview: no native sources
      tauri.event.listen("loading-screen", (event) => receive(event.payload))
        .then(() => tauri.core.invoke("replay_runtime_snapshot"))
        .catch((error) => console.warn("LoadingView subscription failed", error));
      // Own switch: native settings.json (default false), not an AppStorage key.
      tauri.core.invoke("get_loadscreen_live_enabled")
        .then((on) => { enabled = on === true; sync(); })
        .catch(() => { enabled = false; });
      window.addEventListener("loading-view:enabled-changed", (event) => {
        enabled = event?.detail?.enabled === true;
        sync();
      });
    },
    isVisible() {
      return enabled && snapshot?.active === true;
    },
    sync() {
      return sync();
    },
  };

  // Field toggles and language changes: redraw the visible view at once.
  AppStorage.addEventListener("change", (event) => {
    if (event.key?.startsWith("lsField_") || event.key === "uiLang_v1") {
      if (enabled && snapshot?.active) render();
    }
  });
})();


// Manual calibration is a local display setting only. It reads neither game pixels
// nor client storage, and it moves no League window.
(() => {
  const on = document.getElementById("ls-calibration-on");
  if (!on) return;
  const fields = ["scale", "x", "y"];
  const inputs = Object.fromEntries(fields.map(key => [key, document.getElementById(`ls-calibration-${key}`)]));
  const preview = document.getElementById("ls-calibration-preview");
  const draw = () => {
    const c = LolData.loadingCalibration();
    on.checked = c.enabled;
    for (const key of fields) {
      inputs[key].value = c[key];
      document.getElementById(`ls-calibration-${key}-value`).textContent = `${c[key]}%`;
    }
    const NS = "http://www.w3.org/2000/svg";
    preview.replaceChildren();
    const scale = c.enabled ? c.scale / 100 : 1;
    const x = c.enabled ? c.x * 3.2 : 0;
    const y = c.enabled ? c.y * 1.8 : 0;
    for (let row = 0; row < 2; row++) for (let column = 0; column < 5; column++) {
      const rect = document.createElementNS(NS, "rect");
      rect.setAttribute("x", String((160 + (39.5 + column * 49.375 - 160) * scale) + x));
      rect.setAttribute("y", String((90 + ([11.375,98.75][row] - 90) * scale) + y));
      rect.setAttribute("width", String(42.125 * scale));
      rect.setAttribute("height", String(62.75 * scale));
      rect.setAttribute("fill", "none");
      rect.setAttribute("stroke", "var(--line-strong)");
      preview.appendChild(rect);
      const track = document.createElementNS(NS,"rect");
      for (const attr of ["x","y","height"]) track.setAttribute(attr,rect.getAttribute(attr));
      track.setAttribute("width",String(6.5*scale));
      track.setAttribute("fill","var(--text)");
      preview.appendChild(track);
    }
  };
  const save = () => {
    AppStorage.setItem("loadingCalibration_v1", JSON.stringify({enabled:on.checked, ...Object.fromEntries(fields.map(key=>[key,Number(inputs[key].value)]))}));
    draw();
  };
  on.addEventListener("change",save);
  for (const key of fields) inputs[key].addEventListener("input",save);
  document.getElementById("ls-calibration-reset").addEventListener("click",()=>{AppStorage.removeItem("loadingCalibration_v1");draw();});
  AppStorage.addEventListener("change",event=>{if(event.key==="loadingCalibration_v1")draw();});
  draw();
})();
