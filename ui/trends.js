// Champion Trends -----------------------------------------------------------
//
// Eigener, kleiner Controller statt einer zweiten Frontend-Bibliothek: Die App
// bleibt Vanilla JS, nutzt aber das bereits gebündelte Chart.js für Tooltips,
// Skalierung und responsive Canvas-Größen. Der Backend-Vertrag ist vollständig
// normalisiert; in diesem Modul gibt es keine provider-spezifische Logik.
(function () {
  "use strict";

  const VALID_ROLES = new Set(["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"]);
  const VALID_POSITIONS = new Set([...VALID_ROLES, "ARAM", "MAYHEM", "ARENA"]);
  const VALID_TIERS = new Set(["all", "gold", "platinum", "emerald", "diamond", "master", "grandmaster", "challenger"]);
  const ROLE_LABELS = { TOP: "Top", JUNGLE: "Jungle", MID: "Mid", ADC: "ADC", SUPPORT: "Support" };
  const TIER_LABELS = {
    all: null,
    gold: "Gold+",
    platinum: "Platinum+",
    emerald: "Emerald+",
    diamond: "Diamond+",
    master: "Master+",
    grandmaster: "Grandmaster",
    challenger: "Challenger",
  };
  const METRICS = [
    { key: "winRate", labelKey: "trends.winRate", color: "#c8aa6e" },
    { key: "pickRate", labelKey: "trends.pickRate", color: "#52b6e8" },
    { key: "banRate", labelKey: "trends.banRate", color: "#d86c76" },
  ];
  const charts = [];
  let context = null;
  let requestId = 0;
  let descriptionId = 0;

  const text = (key) => (typeof I18N !== "undefined" && I18N.t ? I18N.t(key) : key);
  const number = (value) => typeof value === "number" && Number.isFinite(value) ? value : null;
  const rate = (value) => number(value) != null && value >= 0 && value <= 100 ? value : null;
  const percent = (value) => rate(value) == null ? "—" : `${value.toFixed(2)}%`;
  const template = (key, values) => Object.entries(values).reduce(
    (result, [name, value]) => result.replaceAll(`{${name}}`, String(value)),
    text(key),
  );

  function tierLabel(tier) {
    return tier === "all" ? text("champions.tier.all") : (TIER_LABELS[tier] || TIER_LABELS.emerald);
  }

  function ordinal(value) {
    const n = number(value);
    if (n == null || n <= 0) return "—";
    const mod100 = n % 100;
    const suffix = mod100 >= 11 && mod100 <= 13 ? "th" : ({ 1: "st", 2: "nd", 3: "rd" }[n % 10] || "th");
    return `${n}${suffix}`;
  }

  function destroyCharts() {
    while (charts.length) charts.pop().destroy();
  }

  function root() { return $("champion-trends-content"); }
  function panel() { return $("champion-trends-panel"); }
  function buildPanel() { return $("champion-build-panel"); }
  function isActive() { return panel() && !panel().hidden; }

  // Referenz-Layout: die Tier-Liste (Overview) lebt PERMANENT in der linken
  // Spalte — "Overview" ist kein umschaltbarer View-Zustand mehr. Die Detail-
  // Tabs rechts wechseln nur zwischen Build/Runes/Matchups/Trends.
  function refreshOverview() {
    if (typeof window.renderChampionOverview === "function") window.renderChampionOverview();
  }

  function setActiveView(view) {
    document.querySelectorAll("#champion-detail-tabs [data-champion-view]").forEach((tab) => {
      const active = tab.dataset.championView === view;
      tab.classList.toggle("active", active);
      if (active) tab.setAttribute("aria-current", "page");
      else tab.removeAttribute("aria-current");
      if (tab.dataset.championView === "trends") {
        tab.setAttribute("aria-expanded", active ? "true" : "false");
      }
    });
  }

  function showBuild(view = "build", focusId = null) {
    requestId += 1;
    destroyCharts();
    buildPanel().hidden = false;
    panel().hidden = true;
    panel().setAttribute("aria-busy", "false");
    setActiveView(view);
    if (/^#\/champions\/\d+\/trends\//i.test(window.location.hash)) {
      history.replaceState(null, "", "#/champions");
    }
    if (focusId) {
      const behavior = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ? "auto" : "smooth";
      $(focusId)?.scrollIntoView({ block: "start", behavior });
    }
  }

  function normalizeContext(next) {
    const id = Number(next?.championId);
    const champ = LolData.champs?.[id];
    if (!id || !champ) return null;
    const position = LolData.normalizeRole(next.position || "AUTO");
    const storedTier = String(next.tier || AppStorage.getItem("recTier_v1") || "emerald").toLowerCase();
    const laneContext = VALID_ROLES.has(position) || position === "AUTO";
    const normalized = LolData.normalizeContext({ ...next, championId: id,
      gameMode: next.gameMode || (laneContext ? "CLASSIC" : position),
      mapId: next.mapId ?? (laneContext ? 11 : null), position });
    return {
      ...normalized,
      name: next.name || champ.name,
      slug: champ.slug,
      position: normalized.mode === "RIFT" ? position : normalized.mode,
      region: String(next.region || AppStorage.getItem("recRegion_v1") || "GLOBAL").toUpperCase(),
      tier: VALID_TIERS.has(storedTier) ? storedTier : "emerald",
    };
  }

  function sameContext(left, right) {
    return Boolean(
      left
      && right
      && left.championId === right.championId
      && left.slug === right.slug
      && left.position === right.position
      && left.mode === right.mode
      && left.modeVariant === right.modeVariant
      && left.queueId === right.queueId
      && left.region === right.region
      && left.tier === right.tier,
    );
  }

  function defaultContext() {
    const needle = LolData.normalize($("rec-champ")?.value || "");
    const found = Object.entries(LolData.champs || {}).find(([, champ]) => LolData.normalize(champ.name) === needle);
    if (!found) return null;
    const activeRole = document.querySelector(".pos-tab.active")?.dataset.pos || "AUTO";
    return normalizeContext({ championId: Number(found[0]), position: activeRole });
  }

  function renderMessage(kind, message, { retry = false, diagnostic = null } = {}) {
    const container = root();
    destroyCharts();
    container.textContent = "";
    const box = el("div", `trends-state ${kind}`);
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", kind === "error" ? "assertive" : "polite");
    box.appendChild(el("p", "trends-state-title", message));
    if (diagnostic != null) {
      const details = el("details", "data-provenance");
      details.append(el("summary", "", text("state.diagnostics")), el("pre", "provider-diagnostic", String(diagnostic)));
      box.appendChild(details);
    }
    if (retry) {
      const button = el("button", "btn trends-retry", text("trends.retry"));
      button.type = "button";
      button.addEventListener("click", load);
      box.appendChild(button);
    }
    container.appendChild(box);
    panel()?.setAttribute("aria-busy", kind === "loading" ? "true" : "false");
  }

  function rankTone(rank, population) {
    if (!population || number(rank) == null || rank <= 0) return "neutral";
    const percentile = Number(rank) / Number(population);
    if (percentile <= 0.33) return "good";
    if (percentile >= 0.67) return "bad";
    return "neutral";
  }

  function latest(points) { return Array.isArray(points) ? points[points.length - 1] : null; }

  function metricSummaryCard(metric, data) {
    const series = data.metrics?.[metric.key] || [];
    const current = latest(series);
    const card = el("div", "trends-summary-card");
    card.appendChild(el("span", "trends-summary-label", text(metric.labelKey)));
    const value = el("strong", "trends-summary-value", percent(current ? current.rate : data.summary?.[metric.key]));
    const delta = number(data.summary?.rankDelta?.[metric.key]);
    const improved = Number.isFinite(delta) && delta < 0;
    const declined = Number.isFinite(delta) && delta > 0;
    const count = Number.isFinite(delta) ? Math.abs(Math.trunc(delta)) : 0;
    const labelKey = delta == null ? "trends.rankUnavailable" : improved ? "trends.rankImproved" : declined ? "trends.rankDeclined" : "trends.rankUnchanged";
    const label = template(labelKey, { count });
    const arrow = el(
      "span",
      `trends-summary-arrow ${improved ? "up" : declined ? "down" : "neutral"}`,
      improved ? `▲ ${count}` : declined ? `▼ ${count}` : "—",
    );
    arrow.title = label;
    arrow.setAttribute("aria-label", label);
    value.appendChild(arrow);
    card.appendChild(value);
    return card;
  }

  // Chart.js besitzt in diesem Bundle kein DataLabels- oder Annotation-Plugin.
  // Die zwei kleinen lokalen Plugins halten die Ranglabels und die 50%-Linie
  // dennoch canvas-nativ, tooltip-kompatibel und ohne Zusatzabhängigkeit.
  const trendMarkers = {
    id: "lolCompanionTrendMarkers",
    afterDatasetsDraw(chart) {
      const points = chart.data.datasets[0]?.trendPoints || [];
      const meta = chart.getDatasetMeta(0);
      const ctx = chart.ctx;
      ctx.save();
      ctx.font = "600 10px system-ui, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "bottom";
      ctx.fillStyle = "#a9a39a";
      meta.data.forEach((point, index) => {
        const rank = points[index]?.rank;
        if (number(rank) != null && rank > 0 && rate(points[index]?.rate) != null) ctx.fillText(ordinal(rank), point.x, point.y - 8);
      });
      ctx.restore();
    },
    beforeDatasetsDraw(chart) {
      if (!chart.options.plugins?.lolCompanionBaseline) return;
      const y = chart.scales.y.getPixelForValue(50);
      const { left, right } = chart.chartArea;
      const ctx = chart.ctx;
      ctx.save();
      ctx.strokeStyle = "rgba(223, 218, 208, .55)";
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(left, y);
      ctx.lineTo(right, y);
      ctx.stroke();
      ctx.restore();
    },
  };

  function makeTrendChart({ title, metric, points, population, gameLength = false, daily = false }) {
    const card = el("section", "trend-chart-card");
    const heading = el("div", "trend-chart-heading");
    heading.appendChild(el("h3", "trend-chart-title", title));
    const current = latest(points);
    if (current) {
      const currentData = el("div", "trend-chart-current");
      if (number(current.rank) != null && current.rank > 0) {
        const rank = el("strong", `trend-rank ${rankTone(current.rank, population)}`, ordinal(current.rank));
        currentData.append(rank, document.createTextNode(population ? ` / ${population}` : ""));
      }
      currentData.appendChild(el("span", "trend-current-rate", percent(current.rate)));
      heading.appendChild(currentData);
    }
    card.appendChild(heading);
    const canvasWrap = el("div", "trend-canvas-wrap");
    const canvas = document.createElement("canvas");
    canvas.height = 205;
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", title);
    const description = el("ul", "trend-chart-data sr-only");
    description.id = `trend-chart-description-${++descriptionId}`;
    points.forEach((point) => {
      const label = gameLength
        ? (Number(point.game_length) === 0 ? "0-25" : Number(point.game_length) >= 40 ? "40+" : `${point.game_length}-${Number(point.game_length) + 5}`)
        : point.version;
      const average = point.average != null ? `, ${text("trends.championAverage")} ${percent(point.average)}` : "";
      const rank = number(point.rank) != null && point.rank > 0 ? `, #${point.rank}` : "";
      description.appendChild(el("li", "", `${label}: ${percent(point.rate)}${rank}${average}`));
    });
    canvas.setAttribute("aria-describedby", description.id);
    canvasWrap.appendChild(canvas);
    card.appendChild(canvasWrap);
    card.appendChild(description);

    if (!window.Chart) return card;
    const colors = getComputedStyle(document.documentElement);
    const muted = colors.getPropertyValue("--muted").trim() || "#a9a39a";
    const grid = colors.getPropertyValue("--line-soft").trim() || "rgba(255,255,255,.10)";
    const labels = points.map((point) => gameLength
      ? (Number(point.game_length) === 0 ? "0-25" : Number(point.game_length) >= 40 ? "40+" : `${point.game_length}-${Number(point.game_length) + 5}`)
      : point.version);
    const rates = points.map((point) => rate(point.rate)).filter((value) => value != null);
    const observedMin = rates.length ? Math.min(...rates) : 0;
    const observedMax = rates.length ? Math.max(...rates) : 100;
    const chart = new Chart(canvas.getContext("2d"), {
      type: "line",
      data: {
        labels,
        datasets: [{
          label: metric.label,
          data: points.map((point) => rate(point.rate)),
          spanGaps: false,
          trendPoints: points,
          borderColor: metric.color,
          backgroundColor: `${metric.color}20`,
          borderWidth: 2,
          pointRadius: 3.5,
          pointHoverRadius: 5.5,
          pointBackgroundColor: metric.color,
          fill: true,
          tension: 0.28,
        }],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        interaction: { mode: "index", intersect: false },
        layout: { padding: { top: gameLength ? 12 : 22, right: 8, left: 2 } },
        scales: {
          x: { ticks: { color: muted, maxRotation: 0, font: { size: 10 } }, grid: { display: false },
            title: { display: !gameLength, text: text(daily ? "trends.date" : "trends.patch"), color: muted } },
          y: {
            ticks: { color: muted, callback: (value) => `${value}%`, font: { size: 10 } },
            grid: { color: grid },
            min: gameLength ? 0 : Math.max(0, Math.floor(observedMin - 2)),
            max: gameLength ? 100 : Math.min(100, Math.ceil(observedMax + 2)),
            grace: "3%",
          },
        },
        plugins: {
          legend: { display: false },
          lolCompanionBaseline: gameLength,
          tooltip: {
            backgroundColor: "#171519",
            titleColor: "#f5f1e9",
            bodyColor: "#d1cbc1",
            callbacks: {
              label(item) {
                const point = points[item.dataIndex] || {};
                const rank = number(point.rank) != null && point.rank > 0 ? ` · ${ordinal(point.rank)}` : "";
                return `${metric.label}: ${percent(point.rate)}${rank}`;
              },
              afterLabel(item) {
                const point = points[item.dataIndex] || {};
                return point.average != null ? `${text("trends.championAverage")}: ${percent(point.average)}` : "";
              },
            },
          },
        },
      },
      plugins: [trendMarkers],
    });
    charts.push(chart);
    return card;
  }

  function renderTrends(data) {
    if (!data || !data.metrics || !Array.isArray(data.gameLength)) throw new Error(text("trends.invalid"));
    const activeMetrics = METRICS.filter((metric) => Array.isArray(data.metrics[metric.key]) && data.metrics[metric.key].length);
    if (!activeMetrics.length && !data.gameLength.length) return renderMessage("unavailable", text("trends.unavailable"));

    const container = root();
    destroyCharts();
    container.textContent = "";
    const header = el("header", "trends-header");
    const champ = el("div", "trends-champion");
    champ.appendChild(imgEl(LolData.champIconUrl(context.championId), "trends-champion-icon", context.name));
    const copy = el("div", "trends-champion-copy");
    copy.appendChild(el("h2", "trends-title", `${context.name} ${text("champions.view.trends")}`));
    const automaticContext = template("trends.autoContext", { tier: tierLabel(data.context?.tier || data.tier || context.tier) });
    const modeLabel = context.mode === "RIFT" ? (ROLE_LABELS[data.position] || ROLE_LABELS[context.position]) : LolData.modeLabel(context.mode);
    const details = [modeLabel, automaticContext, data.context?.region || data.region || context.region];
    if (data.patch) details.push(`${text("trends.patch")} ${data.patch}`);
    if (data.seriesKind === "daily") details.push(text("trends.daily"));
    copy.appendChild(el("p", "trends-context", details.filter(Boolean).join(" · ")));
    champ.appendChild(copy);
    header.appendChild(champ);
    // Handoff §8 (Audit P43): keine Provider-Nennung außerhalb der Settings.
    const source = el("span", "tag origin", text(data.stale ? "trends.stale" : "trends.updated"));
    header.appendChild(source);
    container.appendChild(header);

    const summaries = el("div", "trends-summary-grid");
    activeMetrics.forEach((metric) => summaries.appendChild(metricSummaryCard(metric, data)));
    container.appendChild(summaries);

    const role = modeLabel;
    for (const metric of activeMetrics) {
      container.appendChild(makeTrendChart({
        title: `${role} ${context.name} ${text(metric.labelKey)}`,
        metric: { ...metric, label: text(metric.labelKey) },
        points: data.metrics?.[metric.key] || [],
        population: number(data.population),
        daily: data.seriesKind === "daily",
      }));
    }
    if (data.gameLength.length) container.appendChild(makeTrendChart({
      title: `${role} ${context.name} ${text("trends.byGameLength")}`,
      metric: { label: text("trends.winRate"), color: "#9b7cff" },
      points: data.gameLength || [],
      population: Number(data.population || 0),
      gameLength: true,
    }));
  }

  function routeFor(next) {
    return `#/champions/${next.championId}/trends/${next.position.toLowerCase()}?region=${encodeURIComponent(next.region)}&tier=${encodeURIComponent(next.tier)}`;
  }

  async function load() {
    const id = ++requestId;
    const next = context || defaultContext();
    if (!next) return renderMessage("empty", text("trends.empty"));
    context = next;
    if (!VALID_POSITIONS.has(next.position)) {
      return renderMessage("empty", text("trends.notRanked"));
    }
    renderMessage("loading", text("trends.loading"));
    try {
      const data = await invoke("fetch_champion_trends", {
        championId: next.championId,
        slug: next.slug,
        position: next.position,
        tier: next.tier,
        region: next.region || (typeof AppStorage !== "undefined" ? AppStorage.getItem("recRegion_v1") : null) || "GLOBAL",
      });
      if (id !== requestId || !isActive()) return;
      if (!sameContext(next, context)) return;
      if ((data.championId != null && data.championId !== next.championId)
          || (data.mode && data.mode !== next.mode)
          || (next.mode !== "RIFT" && !data.mode)
          || (next.mode === "RIFT" && data.position && data.position !== next.position)) {
        throw new Error(text("trends.invalid"));
      }
      const status = data.status || data.sections?.trends?.status;
      if (status === "unavailable" || status === "not-applicable") {
        return renderMessage("unavailable", text("trends.unavailable"));
      }
      if (status === "error") return renderMessage("error", text("trends.failed"), { retry: true });
      renderTrends(data);
      panel()?.setAttribute("aria-busy", "false");
    } catch (error) {
      if (id !== requestId || !isActive()) return;
      console.warn("Champion trends:", error);
      renderMessage("error", text("trends.failed"), { retry: true, diagnostic: error });
    }
  }

  function openTrends({ replaceRoute = false } = {}) {
    context = context || defaultContext();
    buildPanel().hidden = true;
    panel().hidden = false;
    setActiveView("trends");
    if (context && VALID_POSITIONS.has(context.position) && (replaceRoute || window.location.hash !== routeFor(context))) {
      history.replaceState(null, "", routeFor(context));
    } else if (context && !VALID_POSITIONS.has(context.position) && /^#\/champions\/\d+\/trends\//i.test(window.location.hash)) {
      history.replaceState(null, "", "#/champions");
    }
    load();
  }

  function setContext(next) {
    const normalized = normalizeContext(next);
    if (!normalized) {
      context = null; requestId += 1;
      if (isActive()) renderMessage("empty", text("trends.empty"));
      return;
    }
    const changed = !sameContext(context, normalized);
    context = normalized;
    if (isActive() && changed) openTrends({ replaceRoute: true });
  }

  async function restoreRoute() {
    const match = window.location.hash.match(/^#\/champions\/(\d+)\/trends\/(top|jungle|mid|adc|support|aram|mayhem|arena)(?:\?([^#]*))?$/i);
    if (!match) return;
    await LolData.loadMeta();
    const id = Number(match[1]);
    const champ = LolData.champs?.[id];
    if (!champ) return;
    const params = new URLSearchParams(match[3] || "");
    const role = match[2].toUpperCase();
    context = normalizeContext({ championId: id, position: role, tier: params.get("tier") || undefined, region: params.get("region") || undefined });
    if (typeof window.switchTab === "function") window.switchTab("recs");
    if (typeof window.setRecPos === "function") window.setRecPos(role, false);
    if (typeof window.selectChampion === "function" && $("rec-champ")?.value !== champ.name) {
      window.selectChampion(id, champ.name);
    }
    openTrends();
  }

  function init() {
    document.querySelectorAll("#champion-detail-tabs [data-champion-view]").forEach((tab) => {
      tab.addEventListener("click", () => {
        const view = tab.dataset.championView;
        if (view === "trends") return openTrends({ replaceRoute: true });
        // Ziel steht am Tab (aria-controls): in Alt-Modi zeigt der Runen-
        // Shortcut auf die Build-Varianten, weil es dort keine Runen gibt.
        showBuild(view, tab.getAttribute("aria-controls") || "champion-build-panel");
      });
    });
    window.addEventListener("hashchange", restoreRoute);
    restoreRoute().catch(() => {});
  }

  // Aktivierung des Champions-Tabs (tab-router): die permanent sichtbare
  // linke Spalte (Tier-Liste bzw. Mayhem-Hub) frisch zeichnen; die rechte
  // Detail-View bleibt, wie der Nutzer sie verlassen hat.
  function onChampsActivated() {
    refreshOverview();
  }
  window.onChampsTabActivated = onChampsActivated;

  window.ChampionTrends = { init, isActive, open: openTrends, setContext, showBuild, refreshOverview };
  init();
})();
