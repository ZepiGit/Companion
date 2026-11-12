// Terminal track (concept 2a, spindle): a data track on the left artwork edge
// of each client card. Data lifetime and native window visibility are separate.
(() => {
  // The native overlay process paints the loading screen. Stop before the first
  // DOM read or listener, so this webview never draws a second one on top of it.
  if (AppStorage.getItem("overlayRenderer_v1") === "native") return;
  const stage = document.getElementById("stage");
  if (!stage) return;
  const tauri = window.__TAURI__;
  const CARD = { w: 337, art: 502, gapX: 58, left: 316, top1: 91, top2: 790, baseW: 2560, baseH: 1440 };
  const ROLE = { TOP: "T", JUNGLE: "J", JGL: "J", MIDDLE: "M", MID: "M", BOTTOM: "B", BOT: "B", ADC: "B", UTILITY: "S", SUPPORT: "S", SUP: "S" };
  const TIER = { IRON: "I", BRONZE: "B", SILVER: "S", GOLD: "G", PLATINUM: "P", EMERALD: "E", DIAMOND: "D", MASTER: "M", GRANDMASTER: "GM", CHALLENGER: "C" };
  const DIV = { I: "1", II: "2", III: "3", IV: "4", NA: "" };
  const APEX = ["MASTER", "GRANDMASTER", "CHALLENGER"];
  const finite = (v) => typeof v === "number" && Number.isFinite(v) && v >= 0;
  const fieldOn = (key) => AppStorage.getItem(`lsField_${key}`) !== "0";
  const t = (key) => typeof I18N !== "undefined" ? I18N.t(key) : key;
  let snapshot = null;
  let generation = -1;
  let revision = -1;
  let ended = false;
  let hasRenderedGeneration = false;
  let resizeFrame = 0;

  function clear() {
    stage.hidden = true;
    stage.replaceChildren();
  }

  function rankShort(p) {
    if (p.bot || typeof p.tier !== "string") return null;
    // Unranked players show the dash from the reference design whenever the
    // field is on. Only unknown tiers return null.
    if (p.tier === "NONE" || p.tier === "") return "–";
    if (!TIER[p.tier]) return null;
    return TIER[p.tier] + (APEX.includes(p.tier) ? "" : (DIV[p.division] ?? ""));
  }

  function results(p) {
    return Array.isArray(p.recentResults) && p.recentResults.length && p.recentResults.every((v) => v && typeof v.win === "boolean")
      ? p.recentResults.slice(0, 10).map((v) => v.win) : null;
  }

  function form(p) {
    const run = results(p);
    if (run) return `${run.filter(Boolean).length}/${run.length}`;
    if (!Number.isInteger(p.recentGames) || p.recentGames <= 0 || !finite(p.recentWinRate) || p.recentWinRate > 1) return null;
    return `${Math.round(p.recentWinRate * p.recentGames)}/${p.recentGames}`;
  }

  function track(p, isLane) {
    const fields = [];
    const add = (cls, key, value) => {
      if (value == null) return;
      const node = el("span", `f ${cls}`, value);
      node.title = t(key);
      node.dataset.i18nTitle = key;
      fields.push(node);
    };
    if (fieldOn("role")) add("f-role", "settings.ls.role", ROLE[String(p.mainRole || "").toUpperCase()]);
    if (fieldOn("rank")) add("f-rank", "settings.ls.rank", rankShort(p));
    if (fieldOn("champwr") && Number.isInteger(p.champGames) && p.champGames > 0 && Number.isInteger(p.champWins) && p.champWins >= 0 && p.champWins <= p.champGames) {
      add("f-wr", "settings.ls.champwr", `${Math.round(p.champWins / p.champGames * 100)}%`);
    }
    if (fieldOn("form")) add("f-form", "settings.ls.form", form(p));
    const k = p.champKda;
    if (fieldOn("kda") && k && finite(k.k) && finite(k.d) && finite(k.a)) {
      add("f-kda", "settings.ls.kda", k.d === 0 ? (k.k + k.a > 0 ? "∞" : "0.0") : ((k.k + k.a) / k.d).toFixed(1));
    }
    if (!fields.length) return null;
    const trk = el("div", `trk${isLane ? " lane" : ""}`);
    trk.dataset.team = String(p.team);
    trk.dataset.slot = String(p.slot);
    trk.append(el("span", "trk-bg"), el("span", "trk-edge"));
    if (isLane) trk.appendChild(el("span", "trk-tick"));
    fields.forEach((node, i) => {
      if (i) trk.appendChild(el("span", "f rule"));
      trk.appendChild(node);
    });
    const run = fieldOn("form") ? results(p) : null;
    if (run) {
      const glyphs = el("span", "f f-run", run.map((won) => won ? "+" : ".").join(""));
      glyphs.setAttribute("aria-label", `${t("loadingView.recent")}: ${run.map((won) => t(won ? "loadingView.win" : "loadingView.loss")).join(", ")}`);
      trk.append(el("span", "f f-gap"), glyphs);
    }
    return trk;
  }

  function layout(players) {
    // A guessed grid would be riskier than no track. Use only the verified 16:9
    // geometry, and allow for rounding to whole window pixels.
    const { innerWidth: width, innerHeight: height } = window;
    const calibration = LolData.loadingCalibration();
    if (width <= 0 || height <= 0) return null;
    if (!calibration.enabled && Math.abs(width - height * CARD.baseW / CARD.baseH) > 2) return null;
    if (snapshot.mode && !["CLASSIC", "ARAM", "ARURF", "URF", "ONEFORALL", "JADE"].includes(snapshot.mode)) return null;
    if (players.length !== 10 || players.some((p) => !p || ![1, 2].includes(p.team) || !Number.isInteger(p.slot) || p.slot < 0 || p.slot > 4)) return null;
    const teams = [1, 2].map((team) => players.filter((p) => p.team === team));
    if (teams.some((team) => team.length !== 5 || new Set(team.map((p) => p.slot)).size !== 5)) return null;
    // The own team's client card is always at the top, even on the red side.
    const self = players.find((p) => p.self === true);
    if (!self || players.filter((p) => p.self === true).length !== 1) return null;
    const scale = calibration.enabled ? Math.min(width / CARD.baseW, height / CARD.baseH) * calibration.scale / 100 : height / CARD.baseH;
    const originX = calibration.enabled ? (width - CARD.baseW * scale) / 2 + width * calibration.x / 100 : 0;
    const top = calibration.enabled ? (height - CARD.baseH * scale) / 2 + height * calibration.y / 100 : 0;
    return { scale, top, left: originX + CARD.left * scale, pitch: (CARD.w + CARD.gapX) * scale, teamOrder: [self.team, self.team === 1 ? 2 : 1] };
  }

  function render() {
    stage.dataset.loadingReason = snapshot?.reason || "";
    if (window.overlayControl?.isEnabled() !== true) {
      if (snapshot?.active) stage.dataset.loadingReason = "disabled";
      return clear();
    }
    if (!snapshot?.active) return clear();
    if (["disabled", "liveOnly", "notForeground"].includes(snapshot.reason)
      || (snapshot.presentation !== "visible" && snapshot.reason !== "unsupportedLayout")) return clear();
    const players = snapshot.players;
    const L = layout(players);
    if (!L) {
      const calibration = LolData.loadingCalibration();
      const unsupportedGeometry = window.innerWidth <= 0 || window.innerHeight <= 0
        || (!calibration.enabled && Math.abs(window.innerWidth - window.innerHeight * CARD.baseW / CARD.baseH) > 2);
      stage.dataset.loadingReason = unsupportedGeometry ? "unsupportedLayout"
        : players.length < 10 ? "rosterPending"
        : players.filter((p) => p?.self === true).length === 0 ? "identityPending" : "unsupportedLayout";
      return clear();
    }
    // Geometry or calibration can be corrected locally before the next backend
    // snapshot. This diagnostic value never changes the session.
    if (snapshot.reason === "unsupportedLayout") stage.dataset.loadingReason = "";
    const me = players.find((p) => p.self === true);
    const myRole = ROLE[String(me.mainRole || "").toUpperCase()];
    const opponents = myRole ? players.filter((p) => p.team !== me.team && ROLE[String(p.mainRole || "").toUpperCase()] === myRole) : [];
    const lane = opponents.length === 1 ? opponents[0] : null;
    const nodes = [];
    document.documentElement.style.setProperty("--s", String(L.scale));
    for (const p of players) {
      const trk = track(p, p === lane);
      if (!trk) continue;
      const row = L.teamOrder.indexOf(p.team);
      trk.style.left = `${L.left + p.slot * L.pitch + L.scale}px`;
      trk.style.top = `${L.top + ([CARD.top1, CARD.top2][row] + 4) * L.scale}px`;
      trk.style.height = `${CARD.art * L.scale}px`;
      // Incremental stats updates must not fly in again each time.
      if (hasRenderedGeneration) { trk.style.animation = "none"; trk.style.opacity = "1"; }
      else trk.style.animationDelay = `${(row * 5 + p.slot) * 45}ms`;
      nodes.push(trk);
    }
    stage.replaceChildren(...nodes);
    stage.hidden = nodes.length === 0;
    if (nodes.length) hasRenderedGeneration = true;
  }

  function receive(payload) {
    if (!payload || typeof payload.active !== "boolean" || !Number.isSafeInteger(payload.generation) || payload.generation < 0 || payload.generation < generation) return;
    if (!Number.isSafeInteger(payload.revision) || payload.revision < 1) return;
    if (payload.generation === generation && (ended || payload.revision <= revision)) return;
    if (payload.generation > generation) { revision = -1; ended = false; hasRenderedGeneration = false; }
    generation = payload.generation;
    revision = payload.revision;
    ended = ended || !payload.active;
    if (ended) hasRenderedGeneration = false;
    snapshot = { ...payload, reason: payload.reason ?? null,
      lifecycle: payload.lifecycle ?? (payload.active ? "loading" : "ended"),
      presentation: payload.presentation ?? (payload.active ? "visible" : "hidden"),
      players: payload.active && Array.isArray(payload.players) ? payload.players : [] };
    render();
  }

  AppStorage.addEventListener("change", (event) => {
    if (event.key?.startsWith("lsField_") || event.key === "uiLang_v1" || event.key === "loadingCalibration_v1") render();
  });
  window.overlayControl?.onChange(render);
  window.addEventListener("resize", () => {
    cancelAnimationFrame(resizeFrame);
    resizeFrame = requestAnimationFrame(render);
  });
  // Replay only after the listener is registered. The SQLite boot and an
  // already running loading screen must not lose the initial event.
  if (tauri?.event?.listen) {
    tauri.event.listen("loading-screen", (event) => receive(event.payload))
      .then(() => tauri.core?.invoke("replay_runtime_snapshot"))
      .catch((error) => console.warn("Loading overlay subscription failed", error));
  }
})();
