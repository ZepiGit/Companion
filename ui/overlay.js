// Overlay: the next full item and its open components, each with a gold
// progress bar against current gold. Used to plan backports.
// Click-through, no focus. Renders only on "live" events.

// The native overlay process paints instead. Stop before the first DOM read or
// listener, so this webview never draws a second overlay on top of it.
if (AppStorage.getItem("overlayRenderer_v1") === "native") {
  // Nothing follows: the page stays blank on purpose.
} else {

/** @type {import('@tauri-apps/api/event').listen} */
const { listen } = window.__TAURI__.event;
/** @type {import('@tauri-apps/api/core').invoke} */
const { invoke } = window.__TAURI__.core;
const panel = document.getElementById("panel");
const overlaysAllowed = () => window.overlayControl?.isEnabled() === true;
document.documentElement.dataset.overlayEnabled = String(overlaysAllowed());
let nextItemCheck = 0; // Next live tick checks again only after the backoff.
// Catalog callbacks can fire before the end of this file (stub or cache), so
// draw nothing until overlayReady is set. The code at the bottom catches up.
let overlayReady = false;
// Evidence state for the inhibitor and relic layers. Declared at the top
// because live and relic callbacks can fire before the rest of the file runs.
const EVIDENCE_TTL_MS = 1200;
let lastLiveAt = -Infinity;      // performance.now() at the last live event
let liveClockBackwards = false;  // The game clock of this session ran backwards
let evidenceTimer = null;        // One expiry scheduler for both streams
let relicSnapshot = null;        // Last accepted authoritative snapshot
let relicAt = -Infinity;         // performance.now() when a NEW revision was accepted
let relicHighwater = -1;         // Highest accepted revision across all sessions
let relicHydration = 0, relicUnlisten = null, relicDisposed = false;
const minimapController = window.MinimapTimers.create();
// Static jungle route (jungle-route.js). It is created here so that exactly one
// instance and its hosts exist before a replayable live or master listener can
// fire. The route is a public recommendation with target times (Blitz
// junglePaths). It is not camp progress and never shows "done" or "current".
// There is deliberately no game or native data source for it.
const jungleRoute = window.JungleRoute.create({ fetchRoute: (args) => invoke("get_jungle_route", args) });
// The integration tests address the one controller by name. It stays a window
// property so the native-renderer block below does not hide it from them.
window.jungleRoute = jungleRoute;
const jungleRouteHost = document.getElementById("jungle-route");
const jungleRouteLayer = document.getElementById("jungle-route-minimap");
// Session, off, master and reset must also be handled while the overlay is
// hidden. Call this before every hidden return, and synchronously before render
// when the master or opt-in setting changes.
function observeJungleRoute() {
  jungleRoute.observe(lastLive, { enabled: LolData.getJungleRouteEnabled(), masterEnabled: overlaysAllowed() });
}
let minimapView = null;
let lastNativeMinimapFrame = null;
function renderMinimapTimers() {
  minimapView?.render();
  renderObservedMinimapLayers();
}
// Jungle tracker (jungle-tracker.js): panel and heatmap. It is the only consumer of the language.
let junglePanel = null;
let jungleHeat = null;
function renderJungle() { junglePanel?.render(); jungleHeat?.render(); }

// The one-time startup fetch can end without item data when the CDN or
// CDragon is down. In game, retry only after the version and item cooldown has
// passed. load() deduplicates and prevents network calls on every tick.
LolData.load(onCatalogReady);

// Item catalog (re)loaded: redraw every panel that depends on it.
function onCatalogReady() {
  if (!overlayReady) return;
  render(lastLive);
  renderItemValue(lastLive);
  renderWards(lastLive);
}

// Game language from the backend (LCU). Reload the DB when it changes.
listen("locale", (e) => LolData.setLocale(e.payload.locale, onCatalogReady));

// Opacity from the settings slider in the main window.
function applyOpacity() {
  const pct = Number(AppStorage.getItem("overlayOpacity_v1") || 55);
  // The terminal plate is a dark background, not glass. The slider only sets
  // opacity. It is a CSS variable so all four panels match. The background used
  // to be an inline style on #panel only.
  const alpha = Math.min(0.96, Math.max(0.5, 0.55 + (pct / 100) * 0.4));
  document.documentElement.style.setProperty("--ov-plate", `rgba(2, 3, 5, ${alpha.toFixed(2)})`);
}
applyOpacity();
AppStorage.addEventListener("change", applyOpacity);

// Panel positions. Each panel can be moved on its own. During a game the
// overlay is a full-size click-through surface, and the panels sit absolutely
// positioned inside it. Positions (CSS px) are stored per panel in SQLite. Only
// real DOM panels can be moved or get hold attributes. Hold-only entries
// (movable:false, for example inhibitors) have no element of their own.
const MOVABLE_PANELS = LolData.OVERLAY_PANELS.filter((p) => p.movable !== false);
const PANEL_IDS = MOVABLE_PANELS.map((p) => p.id);
const POS_KEY = "overlayPanelPos_v1";
const PANEL_GAP = 4; // Old stack gap (var(--s-1))
// Move mode is on. Read by the pointer handlers and the hold gating, so it is
// declared before both. The "move-mode" listener below sets it.
let moving = false;

function readPanelPos() {
  return LolData.readJSON(POS_KEY, {});
}
function savePanelPos(pos) {
  AppStorage.setItem(POS_KEY, JSON.stringify(pos));
}

// Apply positions. A saved position is clamped to the viewport, because the
// monitor or resolution may have changed. A panel that was never moved gets a
// default stack: starts at 62 % width and 8 px from the top, with the old 4 px
// gap. The default height is the measured panel height. Hidden panels get a
// nominal height so the stack does not overlap.
// Each panel has an anchor at its HUD source. Anchors are fractions of the
// 1920x1080 reference, so they fit any resolution. They apply only to panels
// that were never moved. Saved positions still win.
const PANEL_ANCHOR = {
  timers: { fx: 40 / 1920, fy: 240 / 1080 },     // Timeline, left edge
  itemdiff: { fx: 62 / 1920, fy: 168 / 1080 },   // Below the scoreboard
  // Companion's own default anchor, bottom left next to the chat. It is not a
  // pixel position copied from another overlay.
  wards: { fx: 220 / 1920, fy: 684 / 1080 },
  skills: { fx: 640 / 1920, fy: 846 / 1080 },    // Above the skill bar
  panel: { fx: 1054 / 1920, fy: 766 / 1080 },    // Above the item slots
  jungler: { fx: 0.37, fy: 0.2 },                // Enemy jungler, top center
};

function applyPanelPositions() {
  const saved = readPanelPos();
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const startX = Math.round(vw * 0.62);
  let stackY = 8;
  for (const id of PANEL_IDS) {
    const el = document.getElementById(id);
    const w = el.offsetWidth || 160;
    const h = el.offsetHeight || 60;
    const s = saved[id];
    let p;
    if (s && typeof s.x === "number" && typeof s.y === "number") {
      p = LolData.clampPanelPos(s.x, s.y, w, h, vw, vh);
    } else {
      const a = PANEL_ANCHOR[id];
      p = a
        ? LolData.clampPanelPos(Math.round(vw * a.fx), Math.round(vh * a.fy), w, h, vw, vh)
        : LolData.clampPanelPos(startX, stackY, w, h, vw, vh);
      if (!a) stackY += h + PANEL_GAP;
    }
    el.style.left = `${p.x}px`;
    el.style.top = `${p.y}px`;
  }
}

// Clamping can move panels when the window gets smaller.
window.addEventListener("resize", applyPanelPositions);

// Pointer drag per panel, active only in move mode. setPointerCapture keeps the
// pointer on the panel even when it briefly leaves the panel.
for (const p of MOVABLE_PANELS) {
  const el = document.getElementById(p.id);
  let drag = null;
  el.addEventListener("pointerdown", (ev) => {
    if (!moving) return;
    const rect = el.getBoundingClientRect();
    drag = { dx: ev.clientX - rect.left, dy: ev.clientY - rect.top };
    el.setPointerCapture(ev.pointerId);
    ev.preventDefault();
  });
  el.addEventListener("pointermove", (ev) => {
    if (!drag) return;
    const pos = LolData.clampPanelPos(
      ev.clientX - drag.dx,
      ev.clientY - drag.dy,
      el.offsetWidth,
      el.offsetHeight,
      window.innerWidth,
      window.innerHeight
    );
    el.style.left = `${pos.x}px`;
    el.style.top = `${pos.y}px`;
  });
  const endDrag = (ev) => {
    if (!drag) return;
    drag = null;
    try { el.releasePointerCapture(ev.pointerId); } catch {}
    // Save the position on release, in px from the style.
    const pos = readPanelPos();
    pos[p.id] = { x: parseFloat(el.style.left) || 0, y: parseFloat(el.style.top) || 0 };
    savePanelPos(pos);
  };
  el.addEventListener("pointerup", endDrag);
  el.addEventListener("pointercancel", endDrag);
}

// Hold to show: a panel is visible only while its key is held. The baseline is
// no keys held, because the backend reports only edges and after a config
// change everything is up. A panel is visible when the data allows it (hidden,
// set by the renderers) AND (mode "always" OR the key is held). The second
// condition is applied with data-holdhidden, so the renderers stay untouched.
const downKeys = new Set();
function applyHoldVisibility() {
  if (moving) return; // In move mode the gating does not matter. Everything is visible.
  const cfg = LolData.readJSON("overlayHold_v1", {});
  for (const p of MOVABLE_PANELS) {
    const el = document.getElementById(p.id);
    // #timers has two row groups with their own hold: timers (dragon, baron,
    // respawns) and inhibitors (inhibitor rows). The panel may appear as soon as
    // either hold is open. timerRowsData() decides which rows each group shows.
    // All other panels use their own hold.
    const show = p.id === "timers"
      ? LolData.panelHoldVisible(LolData.holdConfigFor(cfg, "timers"), downKeys)
        || LolData.panelHoldVisible(LolData.holdConfigFor(cfg, "inhibitors"), downKeys)
      : LolData.panelHoldVisible(LolData.holdConfigFor(cfg, p.id), downKeys);
    if (show) el.removeAttribute("data-holdhidden");
    else el.setAttribute("data-holdhidden", "");
  }
  renderTimers(lastLive); // Row groups follow their hold key immediately (key-down/up)
  renderMinimapTimers();
  junglePanel?.render(); // When hold-hidden, stop the one-second refresh.
}
listen("global-key", (e) => {
  const { key, down } = e.payload || {};
  if (!key) return;
  if (down) downKeys.add(key);
  else downKeys.delete(key);
  applyHoldVisibility();
});
// Mirror a hold setting change from the main window at once. The backend resets
// its global key polling on set_monitored_keys and reports the baseline "no keys
// held". Clear our down set to match. Otherwise a key that is held now would
// stay stuck, because no further down or up event will arrive for it.
AppStorage.addEventListener("change", (e) => {
  if (e.key === "overlayHold_v1") {
    downKeys.clear();
    applyHoldVisibility();
  }
  renderMinimapTimers();
});

// Drag mode: the main window toggles "move-mode". The window itself is no
// longer dragged, because it covers the whole screen. Each panel is moved on
// its own (see the pointer handlers above). Empty panels get a named placeholder,
// so there is something to grab.
listen("move-mode", (e) => {
  moving = overlaysAllowed() && !!e.payload.on;
  document.body.classList.toggle("moving", moving);
  if (moving) {
    // Clear the real route before the placeholder is added. The placeholder then
    // belongs to the shared positioning system, and the route renderer leaves it alone.
    renderJungleRoute();
    for (const p of MOVABLE_PANELS) {
      const el = document.getElementById(p.id);
      if (!el.childElementCount) {
        el.dataset.placeholder = "1";
        const hint = document.createElement("div");
        hint.className = "op-move-hint";
        hint.textContent = `⠿ ${I18N.t(p.nameKey)}`;
        el.appendChild(hint);
      }
    }
    applyPanelPositions();
    renderJungle(); // Edit mode hides the heatmap at once
    renderMinimapTimers(); // No observed numbers in move mode
  } else {
    // Remove the placeholders so the renderers can take over cleanly.
    for (const p of MOVABLE_PANELS) {
      const el = document.getElementById(p.id);
      if (el.dataset.placeholder) {
        delete el.dataset.placeholder;
        el.innerHTML = "";
      }
    }
    // Then restore the real content and the hold gating. The renderers were
    // disabled in move mode.
    renderAllPanels(lastLive);
    applyHoldVisibility();
  }
});

// One row: the item (name or icon, depending on the setting), a bar for gold
// progress toward the net cost, and the remaining gold.
// done means the component is already owned or built into an item.
// row() builds a new row. updateRowContent() updates an existing row in place
// (same row, same item). Gold rises almost every tick, so only the bar width,
// the gold text and the "ready" class change. The DOM skeleton (icon or name,
// bar) stays the same. render() below decides whether updateRowContent() is
// enough or a full rebuild is needed. This avoids layout thrash, since the
// overlay sits on top of the running game.
function updateRowContent(div, cost, currentGold, done) {
  const missing = cost - currentGold;
  const ready = done || missing <= 0;
  const frac = done ? 1 : cost > 0 ? Math.max(0, Math.min(1, currentGold / cost)) : 1;
  div.classList.toggle("ready", ready);
  div.querySelector(".fill").style.width = `${Math.round(frac * 100)}%`;
  // Delta format, as in the live card and preview, for example "−201 g".
  div.querySelector(".gold").textContent = done
    ? "✓"
    : ready
      ? I18N.t("live.buyable")
      : `−${Math.ceil(missing).toLocaleString(I18N.getLang())} g`;
}

function row(id, name, cost, currentGold, isComp, done) {
  const iconMode = LolData.getOverlayItemMode() === "icon";
  const div = document.createElement("div");
  div.className = `orow${isComp ? " comp" : ""}${iconMode ? " icon-mode" : ""}`;

  let n;
  const url = iconMode ? (LolData.iconUrl(id) || LolData.itemIconUrl(id)) : null;
  if (url) {
    n = document.createElement("img");
    n.className = "icon";
    n.alt = name;
    n.title = name;
    n.decoding = "async";
    let retried = false;
    n.addEventListener("error", () => {
      if (!retried) {
        retried = true;
        const retry = new URL(url);
        retry.searchParams.set("_lolc_retry", "1");
        n.src = retry.href;
        return;
      }
      const fallback = document.createElement("span");
      fallback.className = "name";
      fallback.textContent = name;
      n.replaceWith(fallback);
    });
    n.src = url;
  } else {
    n = document.createElement("span");
    n.className = "name";
    n.textContent = name;
  }
  const bar = document.createElement("div");
  bar.className = "bar";
  const fill = document.createElement("div");
  fill.className = "fill";
  bar.appendChild(fill);
  const g = document.createElement("span");
  g.className = "gold";

  div.append(n, bar, g);
  updateRowContent(div, cost, currentGold, done);
  return div;
}

let lastLive = null;
// Shape key of the last rendered rows: target item, components and the
// icon or name mode. If it is unchanged between two ticks, the rows are updated
// in place instead of rebuilding panel.innerHTML. This is the change check
// before a re-render.
let lastRowShape = null;

function render(p) {
  if (moving) return; // Move mode shows placeholders. Do not render over them.
  if (!overlaysAllowed() || !p || !p.inGame || !LolData.items) {
    panel.hidden = true;
    lastRowShape = null;
    return;
  }
  // Show the item progress module only when it is enabled (Settings > Overlay >
  // Modules). It used to be the only panel without an enable switch, so it
  // always rendered.
  if (!LolData.getItemProgressEnabled()) {
    panel.hidden = true;
    lastRowShape = null;
    return;
  }
  const owned = p.items || [];
  const context = LolData.normalizeContext(p);
  const build = LolData.getBuild(p.champion, context);
  const candidate = LolData.resolveTarget(build, owned, context);
  const target = candidate != null && LolData.itemAvailability(candidate, context, "target").legal ? candidate : null;

  if (target == null) {
    if (build.length === 0) {
      // A saved build can be only unverified, not gone, when the mode is unknown
      // or item metadata is missing.
      const hasSavedBuild = LolData.activeBuildSource(p.champion).list.length > 0;
      const reason = context.mode === "UNKNOWN" ? "live.buildContextUnknown"
        : hasSavedBuild ? "live.buildUnverified" : "live.noBuild";
      panel.hidden = false;
      const text = `${Math.floor(p.gold)} G — ${I18N.t(reason)}`;
      if (lastRowShape === reason && panel.firstChild) {
        panel.firstChild.textContent = text;
      } else {
        panel.innerHTML = "";
        const div = document.createElement("div");
        div.className = "orow";
        div.textContent = text;
        panel.appendChild(div);
        lastRowShape = reason;
      }
    } else {
      // The build is fully bought
      panel.innerHTML = "";
      panel.hidden = true;
      lastRowShape = null;
    }
    return;
  }

  panel.hidden = false;
  // Show every direct component. Owned ones get a check mark, so the recipe
  // reads as a whole.
  // Count only items the player physically has. A component already built into
  // a DIFFERENT finished item is not available for this target, because the shop
  // requires buying it again. creditTree() used to show a check mark here, while
  // the target row prices the component correctly.
  // Components use the shared gold-budget logic in shared.js. The cheapest
  // comes first, affordable ones consume the budget, and each row shows its own
  // shortfall instead of being checked against the full gold.
  const compRows = LolData.componentGoldRows(target, owned, p.gold, context);
  const iconMode = LolData.getOverlayItemMode() === "icon";
  const shape = `${target}|${compRows.map((r) => r.id).join(",")}|${iconMode ? 1 : 0}`;

  if (shape === lastRowShape && panel.children.length === compRows.length + 1) {
    // Same target and components as the last tick. Update only the numbers and
    // bars of the existing rows. No DOM rebuild.
    updateRowContent(panel.children[0], LolData.netCost(target, owned, context), p.gold, false);
    compRows.forEach((r, i) => {
      updateRowContent(panel.children[i + 1], r.owned ? 0 : r.cost, r.goldBefore, r.owned);
    });
    return;
  }

  panel.innerHTML = "";
  panel.appendChild(
    row(target, LolData.items[target]?.name || `Item ${target}`, LolData.netCost(target, owned, context), p.gold, false, false)
  );
  for (const r of compRows) {
    panel.appendChild(
      row(r.id, r.name || `Item ${r.id}`, r.owned ? 0 : r.cost, r.goldBefore, true, r.owned)
    );
  }
  lastRowShape = shape;
}

// Objective and death timers (read-only).
// Source: allgamedata events (dragon, baron, inhibitors) and allPlayers.respawnTimer.
// Remaining time is computed live against gameTime, using fixed respawn durations.
// Nothing is estimated. Without an event or a respawnTimer there is no row.
// Only modes with a clear two-team objective model (Summoner's Rift and ARAM).
// Arena (CHERRY, four teams per round) and special modes would distort the
// death-timer colors and the objective logic, so the overlay is off there.
const TIMER_MODES = new Set(["CLASSIC", "ARAM", "KIWI"]);

// Compute row data without touching the DOM. `key` identifies a row across
// ticks (an objective or a dead player). renderTimers() uses it to tell two
// cases apart. If only the remaining time changes (every second, as a
// countdown does), the DOM stays. If the set of rows changes (a new death, a
// respawn, an objective kill), the DOM is rebuilt.
// The #timers axis is one shared panel (position and drag belong to `timers`).
// Each row group depends only on its own switch and hold. Inhibitor rows need
// neither timers_v1 nor the timer hold, and timer rows need neither
// inhibitors_v1 nor the inhibitor hold.
function timerRowsData(p) {
  const legacy = LolData.getTimersEnabled() && timersHoldVisible()
    ? window.MinimapTimers.timerRowsData(p)
    : [];
  const objectives = legacy.filter((r) => !r.sep && r.kind !== "death");
  const deaths = legacy.filter((r) => r.kind === "death");
  // Inhibitor remaining time comes only from the inhibitor model (deadline and
  // ceil are applied there). Here it is only displayed. Map, session and
  // freshness gates are the same as for the layer.
  const team = (t) => I18N.t(t === "ORDER" ? "minimap.blue" : "minimap.red");
  const inhibitors = (LolData.getInhibitorsEnabled() && inhibitorsHoldVisible() ? inhibitorTimers(p) : []).map((timer) => ({
    key: "inhib:" + timer.key, anchorKey: timer.anchorKey, source: "live",
    cls: timer.remaining <= 30 ? "soon" : "", ico: "🚧",
    lbl: `${I18N.t("minimap.inhibitor")} ${team(timer.team)} ${I18N.t("overlay.timer.lane." + timer.lane)}`,
    val: timer.label, rem: timer.remaining, kind: "obj", markerKind: "inhibitor",
    expiresAtGameTime: timer.expiresAtGameTime,
  }));
  const rows = [...objectives, ...inhibitors];
  if (deaths.length && rows.length) rows.push({ key: "sep", sep: true });
  return [...rows, ...deaths];
}

// Objective and death timers as a time axis.
// At rest, a 1 px line with markers: "now" at the bottom, the future above.
// A marker opens into a row only for an event (an objective under 30 s, or a
// death timer). Everything else stays a marker with a short time label. Nothing
// is estimated: the row data comes unchanged from timerRowsData().
const AXIS = { refH: 1080, h: 561, horizon: 360, rowH: 26 };

function axisGeom() {
  const s = window.innerHeight / AXIS.refH;
  return {
    h: Math.max(180, Math.round(AXIS.h * s)),
    rowH: Math.max(20, Math.round(AXIS.rowH * s)),
    gap: Math.max(3, Math.round(4 * s)),
  };
}
// Remaining time to y on the axis: 0 s at the bottom, horizon (baron respawn) at the top.
function axisY(rem, h) {
  const t = Math.min(Math.max(rem || 0, 0), AXIS.horizon) / AXIS.horizon;
  return Math.round(h * (1 - t));
}
// An event needs a decision now. Everything else is state.
function isEvent(r) {
  return r.kind === "death" || (r.rem != null && r.rem <= 30);
}
function byRem(a, b) {
  return (a.rem || 0) - (b.rem || 0);
}
function mkEl(tag, cls, text) {
  const n = document.createElement(tag);
  n.className = cls;
  if (text != null) n.textContent = text;
  return n;
}

// Event rows stack from the bottom up, so several deaths do not overlap. The
// marker stays at the middle of the row.
function placeEvents(events, g) {
  let floor = g.h;
  return events.map((r) => {
    const y = Math.max(0, Math.min(axisY(r.rem, g.h), floor - g.rowH));
    // The gap applies between two rows only. The lowest row may sit on the
    // "now" marker, otherwise the edges would touch.
    floor = y - g.gap;
    return { r, y };
  });
}

// Nodes from the last build. The one-second tick only changes text and top,
// with no DOM rebuild during the game.
let lastTimerKeys = null;
let lastAxis = null;

function renderTimers(p) {
  if (moving) return; // Move mode shows placeholders. Do not render over them.
  const box = document.getElementById("timers");
  const clear = () => {
    box.hidden = true;
    box.innerHTML = "";
    lastTimerKeys = null;
    lastAxis = null;
  };
  if (!overlaysAllowed() || !p || !p.inGame || (!LolData.getTimersEnabled() && !LolData.getInhibitorsEnabled()) || !TIMER_MODES.has(p.gameMode)) return clear();

  const rows = timerRowsData(p).filter((r) => !r.sep);
  if (!rows.length) return clear();

  const g = axisGeom();
  const events = rows.filter(isEvent).sort(byRem);
  const quiets = rows.filter((r) => !isEvent(r)).sort(byRem);
  // The key also encodes the state (tick or row). If a marker opens, the
  // structure changes, which is more than a number update.
  const keys = rows.map((r) => `${r.key}:${isEvent(r) ? "e" : "q"}`);
  const sameShape =
    lastTimerKeys &&
    lastAxis &&
    keys.length === lastTimerKeys.length &&
    keys.every((k, i) => k === lastTimerKeys[i]);

  if (sameShape) {
    placeEvents(events, g).forEach(({ r, y }, i) => {
      const n = lastAxis.events[i];
      if (!n) return;
      n.row.className = "tmx-row" + (r.cls ? " " + r.cls : "");
      n.row.style.top = `${y}px`;
      n.row.style.height = `${g.rowH}px`;
      n.mark.className = "tmx-mark" + (r.cls ? " " + r.cls : "");
      n.mark.style.top = `${y + Math.round(g.rowH / 2)}px`;
      n.val.textContent = r.val;
    });
    quiets.forEach((r, i) => {
      const n = lastAxis.quiets[i];
      if (!n) return;
      const y = axisY(r.rem, g.h);
      n.mark.style.top = `${y}px`;
      n.text.style.top = `${y}px`;
      n.text.textContent = `${r.val} ${String(r.lbl).toUpperCase()}`;
    });
    box.hidden = false;
    return;
  }

  box.innerHTML = "";
  const ax = mkEl("div", "tmx");
  ax.style.height = `${g.h}px`;
  ax.appendChild(mkEl("span", "tmx-line"));
  for (const f of [0.25, 0.5, 0.75]) {
    const t = mkEl("span", "tmx-grid");
    t.style.top = `${Math.round(g.h * f)}px`;
    ax.appendChild(t);
  }
  ax.appendChild(mkEl("span", "tmx-now"));
  // Fixed scale marker, not a panel title. The axis has no header.
  ax.appendChild(mkEl("span", "tmx-nowlbl", I18N.t("overlay.timers.now")));

  const built = { events: [], quiets: [] };
  for (const r of quiets) {
    const y = axisY(r.rem, g.h);
    const mark = mkEl("span", "tmx-mark");
    mark.style.top = `${y}px`;
    const text = mkEl("span", "tmx-quiet", `${r.val} ${String(r.lbl).toUpperCase()}`);
    text.style.top = `${y}px`;
    ax.appendChild(mark);
    ax.appendChild(text);
    built.quiets.push({ mark, text });
  }
  for (const { r, y } of placeEvents(events, g)) {
    const mark = mkEl("span", "tmx-mark" + (r.cls ? " " + r.cls : ""));
    mark.style.top = `${y + Math.round(g.rowH / 2)}px`;
    const row = mkEl("div", "tmx-row" + (r.cls ? " " + r.cls : ""));
    row.style.top = `${y}px`;
    // Height equals the stack step. The row must not grow on its own, or the
    // edges collide and the marker is no longer centered on the row.
    row.style.height = `${g.rowH}px`;
    row.appendChild(mkEl("span", "tmx-lbl", r.lbl));
    const val = mkEl("span", "tmx-val", r.val);
    row.appendChild(val);
    ax.appendChild(mark);
    ax.appendChild(row);
    built.events.push({ row, mark, val });
  }

  box.appendChild(ax);
  box.hidden = false;
  lastTimerKeys = keys;
  lastAxis = built;
}

// Skill order (read-only). Which skill comes next? Compares the player's own
// Q/W/E/R levels (from allgamedata) with the full order saved in the main window.
// Without a saved order nothing is shown, because nothing is guessed.
const SK_CAP = { Q: 5, W: 5, E: 5, R: 3 };
// Only data that affects the render. A new recommendation must show up at once,
// even without a level-up. Gold and other live values do not rebuild the skills.
let lastSkillsSig = null;
function renderSkills(p) {
  if (moving) return; // Move mode shows placeholders. Do not render over them.
  const box = document.getElementById("skills");
  const champId = p && p.inGame && LolData.champs ? LolData.champId(p.champion) : null;
  const so = champId != null ? LolData.getSkillOrder(champId, LolData.normalizeContext(p)) : null;
  if (!overlaysAllowed() || !p || !p.inGame || !LolData.getSkillsEnabled() || !p.abilities || !so || !so.order || !so.order.length) {
    box.hidden = true;
    box.innerHTML = "";
    lastSkillsSig = null;
    return;
  }
  const a = p.abilities;
  const spent = (a.Q || 0) + (a.W || 0) + (a.E || 0) + (a.R || 0);
  // At level 18 (all points spent) there is no next skill.
  const maxedOut = spent >= so.order.length;
  const next = maxedOut ? null : so.order[spent];
  // Invalid or empty entry (gap in the order): do not guess, hide the panel.
  if (!maxedOut && !"QWER".includes(next)) {
    box.hidden = true;
    box.innerHTML = "";
    lastSkillsSig = null;
    return;
  }
  const sig = JSON.stringify([champId, a.Q || 0, a.W || 0, a.E || 0, a.R || 0, so.order]);
  if (sig === lastSkillsSig) {
    box.hidden = false;
    return;
  }
  lastSkillsSig = sig;
  box.innerHTML = "";
  const title = document.createElement("div");
  title.className = "op-title";
  title.textContent = I18N.t("overlay.panel.skills");
  box.appendChild(title);
  const keys = document.createElement("div");
  keys.className = "sk-keys";
  for (const k of ["Q", "W", "E", "R"]) {
    const cell = document.createElement("div");
    const maxed = (a[k] || 0) >= SK_CAP[k];
    cell.className = "sk-key" + (k === next ? " next" : "") + (maxed ? " max" : "");
    cell.textContent = k;
    keys.appendChild(cell);
  }
  box.appendChild(keys);
  const lbl = document.createElement("div");
  lbl.className = "sk-next";
  if (maxedOut) {
    lbl.textContent = I18N.t("overlay.skillsMaxed");
  } else {
    const b = document.createElement("b");
    b.textContent = next;
    lbl.append(I18N.t("overlay.skillsNext"), b);
  }
  box.appendChild(lbl);
  box.hidden = false;
}

// Item value comparison (read-only, item-diff.js). The module recomputes and
// redraws everything: inventory values, team totals, kills and pair rows. There
// is no sum cache in front of it, so a slot, kill, language or catalog change is
// visible even when the sum stays the same. The function keeps its old name and
// is now only an adapter around ItemDiff.
function renderItemValue(p) {
  if (moving) return; // Move mode shows placeholders. Do not render over them.
  const box = document.getElementById("itemdiff");
  if (!overlaysAllowed() || !p || !p.inGame || !LolData.getItemDiffEnabled() || !TIMER_MODES.has(p.gameMode)) {
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  const wasHidden = box.hidden;
  window.ItemDiff.render(box, window.ItemDiff.compute(p, LolData.items));
  if (wasHidden && !box.hidden) applyPanelPositions(); // Re-clamp the fixed width
}

// Control wards (read-only, ward-counter.js). Observation runs independently of
// the display. The live listener updates wardState on EVERY event, including
// when the panel is hidden, off, in move mode or the master switch is off. This
// renderer only reads the state and never changes it.
let wardState = null;
function renderWards(p) {
  if (moving) return; // Move mode shows placeholders. Do not render over them.
  const box = document.getElementById("wards");
  if (!overlaysAllowed() || !p || p.inGame !== true || !LolData.getWardsEnabled()) {
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  const wasHidden = box.hidden;
  window.WardCounter.render(box, wardState);
  if (wasHidden && !box.hidden) applyPanelPositions();
}

// Re-evaluate all four panels, on a backend tick or when the window comes back
// from the background. Each function runs its own change check to decide
// whether a DOM update is needed at all.
function renderAllPanels(p) {
  render(p);
  renderSkills(p);
  renderItemValue(p);
  renderWards(p);
  renderTimers(p);
  renderMinimapTimers();
  renderJungle();
}

listen("live", (e) => {
  const previous = lastLive;
  lastLive = e.payload;
  lastLiveAt = performance.now();
  // A game clock that runs backwards within one session is not valid evidence.
  liveClockBackwards = !!(previous && lastLive && previous.sessionKey === lastLive.sessionKey
    && Number.isFinite(previous.gameTime) && Number.isFinite(lastLive.gameTime) && lastLive.gameTime < previous.gameTime);
  // Observation runs independently of the display, before any gate.
  wardState = window.WardCounter.update(wardState, lastLive);
  minimapController.observe(lastLive);
  observeJungleRoute(); // Session, off and reset are handled even when hidden.
  scheduleEvidenceExpiry();
  const needsEvidence = !LolData.items || ["partial", "unavailable", "stale"].includes(LolData.itemStatus?.state);
  const nextAttempt = Math.max(
    !LolData.version || LolData.versionStatus?.state === "stale" ? LolData._versionNextCheck || 0 : 0,
    LolData.itemStatus?.state === "stale" ? 0 : LolData._itemNextCheck || 0,
    LolData._itemFailedKey === `${LolData.version}:${LolData.requestedLocale()}` ? LolData._itemFailedUntil || 0 : 0,
  );
  if (lastLive?.inGame && needsEvidence && Date.now() >= Math.max(nextAttempt, nextItemCheck)) {
    nextItemCheck = Date.now() + LolData.REVALIDATE_BACKOFF_MS;
    LolData.load(onCatalogReady);
  }
  // The window is hidden (for example minimized), so skip the render work. The
  // next tick after it becomes visible, or the visibilitychange handler below,
  // catches up.
  if (document.hidden) return;
  renderAllPanels(lastLive);
});

// The window is visible again. Show the current state now, instead of waiting up
// to 1 s for the next backend tick.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) renderAllPanels(lastLive);
  else renderJungleRoute(); // Hidden: clear the route at once, not after the origin refresh.
});

// An overlay switch changed in the main window. Mirror it at once.
AppStorage.addEventListener("change", (e) => {
  if (e.key === "timers_v1") { renderTimers(lastLive); renderMinimapTimers(); }
  if (e.key === "inhibitors_v1") { renderTimers(lastLive); renderMinimapTimers(); }
  if (e.key === "minimapCalibration_v1") renderMinimapTimers();
  if (e.key === "skills_v1" || e.key === "skillOrder_v1") renderSkills(lastLive);
  if (e.key === "itemdiff_v1") renderItemValue(lastLive);
  if (e.key === "wards_v1") renderWards(lastLive);
  // The opt-in was confirmed in the main window. Observe first, then draw.
  if (e.key === "jungleRoute_v1") { observeJungleRoute(); renderMinimapTimers(); }
  // The backend owns this value. The event only signals to fetch the
  // authoritative snapshot again.
  if (e.key === "relicTracker_v1") refreshRelicSnapshot();
  // Language change in the main window: data-i18n nodes and dynamic text.
  if (e.key === "uiLang_v1") I18N.apply();
  if (e.key === "itemProgress_v1") render(lastLive);
});

// The display setting (name or icon) changed in the main window. Redraw at once.
AppStorage.addEventListener("change", (e) => {
  if (e.key === "overlayItemMode_v1") render(lastLive);
});

// Augment tiers over the selection cards. The backend (augment_overlay.rs)
// measures the three cards in the game window and returns their frames in client
// pixels, plus the screen position of the client area. This code only places
// them: screen pixels minus the origin of this overlay window, divided by its
// scale. AugmentSelection checks freshness, generation and revision. A stale
// snapshot is hidden.
const augmentBadges = document.getElementById("augment-badges");
const augmentSelection = window.AugmentSelection.create({ enabled: overlaysAllowed() });
let overlayOrigin = null;
let originSequence = 0;
let lastBadgeSig = null;
async function refreshOverlayOrigin() {
  const seq = ++originSequence;
  const win = window.__TAURI__.window?.getCurrentWindow?.();
  try {
    // Use the client origin, not the window frame. CSS pixels follow the webview
    // DPI, never the zoom of the main window or a HUD font size.
    const [position, scale] = await Promise.all([win?.innerPosition?.(), win?.scaleFactor?.()]);
    if (seq !== originSequence) return;
    const cssScale = window.devicePixelRatio || scale;
    overlayOrigin = position && Number.isFinite(position.x) && Number.isFinite(position.y) && Number.isFinite(cssScale) && cssScale > 0
      ? { x: position.x, y: position.y, scale: cssScale } : null;
  } catch {
    if (seq !== originSequence) return;
    overlayOrigin = null;
  }
  renderAugmentBadges();
  renderMinimapTimers();
  renderJungle();
}

function renderAugmentBadges() {
  const snapshot = augmentSelection.get();
  if (!overlaysAllowed() || document.hidden || moving || !overlayOrigin || !LolData.getMayhemEnabled() || !augmentSelection.isVisible() || !snapshot?.geometry) {
    if (!augmentBadges.hidden) augmentBadges.hidden = true;
    augmentBadges.replaceChildren();
    lastBadgeSig = null;
    return;
  }

  // The backend reports at 4 Hz. An unchanged state is not rebuilt.
  const viewport = { width: window.innerWidth, height: window.innerHeight };
  // Mode, numeric tier id and pick rate belong to the signature. A change in any
  // of them must redraw, even when the label stays the same.
  const sig = JSON.stringify([
    overlayOrigin,
    viewport,
    snapshot.mode,
    snapshot.championName,
    snapshot.geometry.gameClientRectPx,
    snapshot.choices.map((c) => [c.cardRectPx, augmentSelection.rating(c), c.rating?.scope, c.rating?.tierId ?? null, c.rating?.pickRate ?? null]),
  ]);
  if (sig !== lastBadgeSig) {
    lastBadgeSig = sig;
    // The only badge source is the checked module (augment-selection.js). An
    // unrated slot returns null and gets no plate.
    const options = { origin: overlayOrigin, viewport, ratingLabel: (choice) => augmentSelection.rating(choice), t: (key) => I18N.t(key) };
    augmentBadges.replaceChildren(...snapshot.choices.map((choice) => window.AugmentSelection.renderBadge(snapshot, choice, options)).filter(Boolean));
  }
  augmentBadges.dataset.session = snapshot.matchSessionId;
  augmentBadges.dataset.offer = `${snapshot.offerId}:${snapshot.offerRevision}`;
  augmentBadges.dataset.clientRect = JSON.stringify(snapshot.geometry.gameClientRectPx);
  augmentBadges.hidden = augmentBadges.childElementCount === 0;
}

// Language change: redraw the text. Never reset state (ward history, relic
// snapshot and calibration draft are kept).
function onI18nApply() {
  lastBadgeSig = null;
  renderAugmentBadges();
  if (!overlayReady) return;
  renderItemValue(lastLive);
  renderWards(lastLive);
  // The axis structure cache must not keep old labels.
  lastTimerKeys = null;
  lastAxis = null;
  renderTimers(lastLive);
  renderMinimapTimers();
}

augmentSelection.onChange(() => {
  // Hide at once when the evidence has expired. Fresh, unchanged cards stay
  // visible during the async position or DPI refresh, instead of flickering at 4 Hz.
  const snapshot = augmentSelection.get();
  const previousSession = augmentBadges.dataset.session;
  const previousGeometry = augmentBadges.dataset.clientRect;
  const currentGeometry = JSON.stringify(snapshot?.geometry?.gameClientRectPx ?? null);
  const previousOffer = augmentBadges.dataset.offer;
  if (!augmentSelection.isVisible() || (previousSession && previousSession !== snapshot?.matchSessionId)
      || (previousGeometry && previousGeometry !== currentGeometry)
      || (previousOffer && previousOffer !== `${snapshot?.offerId}:${snapshot?.offerRevision}`)) {
    augmentBadges.hidden = true;
    augmentBadges.replaceChildren();
    lastBadgeSig = null;
  }
  // With a known origin, re-rendering the badges is enough. The two async window
  // IPC calls (innerPosition and scaleFactor) are skipped for each 4 Hz snapshot.
  // Geometry and DPI changes now arrive as events (see below).
  if (overlayOrigin) renderAugmentBadges();
  else refreshOverlayOrigin();
});
augmentSelection.connect(
  (callback) => listen("augment-selection", callback),
  () => invoke("get_augment_selection_snapshot")
);
AppStorage.addEventListener("change", (e) => {
  if (e.key === "mayhemTier_v1") renderAugmentBadges();
});
window.addEventListener("resize", refreshOverlayOrigin);
document.addEventListener("visibilitychange", refreshOverlayOrigin);
window.overlayControl?.onChange((snapshot) => {
  const allowed = overlaysAllowed();
  document.documentElement.dataset.overlayEnabled = String(allowed);
  if (!allowed) {
    moving = false;
    document.body.classList.remove("moving");
    downKeys.clear();
    for (const p of MOVABLE_PANELS) {
      const box = document.getElementById(p.id);
      if (box.dataset.placeholder) { delete box.dataset.placeholder; box.replaceChildren(); }
    }
  }
  augmentSelection.setEnabled(allowed, snapshot !== null);
  observeJungleRoute(); // Master off clears the route and generation at once. Master on starts without a live tick.
  renderAllPanels(lastLive);
  applyHoldVisibility();
  renderAugmentBadges();
});
listen("move-mode", refreshOverlayOrigin);
// Track window geometry and DPI through events (Tauri 2 window API). Real move
// and scale events replace the origin poll on each snapshot.
const overlayWindow = window.__TAURI__?.window?.getCurrentWindow?.();
overlayWindow?.onMoved?.(() => refreshOverlayOrigin());
overlayWindow?.onScaleChanged?.(() => refreshOverlayOrigin());
window.addEventListener("pagehide", () => { originSequence++; augmentSelection.dispose(); });
refreshOverlayOrigin();

// Observed minimap layers: inhibitors (live) and heal relics (capture). New
// inhibitor and relic values stay in the window layer, so they do not get the
// wrong native provenance. The native frame below still holds only the legacy
// objective and manual jungle markers.
const inhibHost = document.getElementById("inhibitor-timers");
const healHost = document.getElementById("aram-heal-timers");
const RELIC_STATUSES = new Set(["off", "waiting", "needs_calibration", "tracking", "unavailable"]);
const RELIC_STATES = new Set(["present", "absent", "unknown"]);
const RELIC_KEYS = ["schemaVersion", "sessionKey", "revision", "status", "reason", "relics", "observedAtUnixMs"].sort().join();
const RELIC_ROW_KEYS = ["id", "state", "pickupGameTime", "nextSpawnGameTime", "assumption"].sort().join();

// Remaining lifetime (ms) of an evidence value, or null. The value is fresh only
// when both the monotonic age and the Unix age are between 0 and 1200 ms. A
// future time, null or NaN is invalid. It is never counted up locally, and a
// later timeout does not renew it.
function evidenceRemainingMs(receivedAt, observedAtUnixMs) {
  if (typeof observedAtUnixMs !== "number" || !Number.isFinite(observedAtUnixMs)) return null;
  const monotonic = performance.now() - receivedAt, unix = Date.now() - observedAtUnixMs;
  if (!(monotonic >= 0 && monotonic <= EVIDENCE_TTL_MS && unix >= 0 && unix <= EVIDENCE_TTL_MS)) return null;
  return Math.min(EVIDENCE_TTL_MS - monotonic, EVIDENCE_TTL_MS - unix);
}
// Function declarations are hoisted. renderTimers can run from early master or
// hold callbacks, before this section.
function liveRemainingMs() { return lastLive ? evidenceRemainingMs(lastLiveAt, lastLive.observedAtUnixMs) : null; }
function relicRemainingMs() { return relicSnapshot ? evidenceRemainingMs(relicAt, relicSnapshot.observedAtUnixMs) : null; }

// One scheduler for both streams. It plans the earliest expiry of the evidence
// that is still fresh, then only the next later one. It never runs on a 1 ms
// interval.
function scheduleEvidenceExpiry() {
  clearTimeout(evidenceTimer);
  evidenceTimer = null;
  if (relicDisposed) return;
  const pending = [liveRemainingMs(), relicRemainingMs()].filter((ms) => ms !== null);
  if (!pending.length) return;
  evidenceTimer = setTimeout(() => {
    evidenceTimer = null;
    renderTimers(lastLive); // New inhibitor axis rows disappear with their expiry.
    renderMinimapTimers();  // This schedules the next later expiry itself.
  }, Math.floor(Math.min(...pending)) + 1);
}

// mapNumber is the raw map gate. The geometry key stays unchanged. No number
// coercion, no string "12" and no mapId fallback.
function liveMapAllowed(p, map) {
  return typeof p?.mapNumber === "number" && p.mapNumber === map && p.mapId === p.mapNumber;
}
function healContextAllowed(p) {
  return liveMapAllowed(p, 12) && ["ARAM", "KIWI"].includes(p.gameMode)
    && [450, 720, 2400, 3270].includes(p.queueId) && p.mapTerrain === "Default";
}
function inhibContextAllowed(p) {
  if (liveMapAllowed(p, 11)) {
    return p.gameMode === "CLASSIC" && [400, 420, 430, 440, 490, 700].includes(p.queueId) && p.mapTerrain === "Default";
  }
  return healContextAllowed(p);
}
// Shared live gates for both new paths: the timeline and the layer.
function liveEvidenceAllowed(p) {
  return !!p && p === lastLive && p.inGame === true && overlaysAllowed()
    && typeof p.sessionKey === "string" && p.sessionKey !== ""
    && Number.isSafeInteger(p.gameId) && p.gameId > 0
    && typeof p.gameTime === "number" && Number.isFinite(p.gameTime) && p.gameTime >= 0
    && p.hud?.gameForeground === true && !liveClockBackwards && liveRemainingMs() !== null;
}
// The only call to the inhibitor model. The timeline and the layer share the result.
function inhibitorTimers(p) {
  if (!liveEvidenceAllowed(p) || !inhibContextAllowed(p)) return [];
  return window.InhibitorTimers.model(p, p.gameTime);
}

function validRelicSnapshot(s) {
  if (!s || typeof s !== "object" || Array.isArray(s) || Object.keys(s).sort().join() !== RELIC_KEYS) return false;
  const nullableNumber = (v) => v === null || (typeof v === "number" && Number.isFinite(v));
  if (s.schemaVersion !== 1 || !Number.isSafeInteger(s.revision) || s.revision < 0 || !RELIC_STATUSES.has(s.status)) return false;
  if (!(s.sessionKey === null || typeof s.sessionKey === "string") || !(s.reason === null || typeof s.reason === "string")) return false;
  if (!nullableNumber(s.observedAtUnixMs) || !Array.isArray(s.relics) || s.relics.length !== 4) return false;
  return s.relics.every((row, i) => row && typeof row === "object" && !Array.isArray(row)
    && Object.keys(row).sort().join() === RELIC_ROW_KEYS && row.id === `heal:${i + 1}` && RELIC_STATES.has(row.state)
    && nullableNumber(row.pickupGameTime) && nullableNumber(row.nextSpawnGameTime)
    && (row.assumption === null || row.assumption === "wiki-beam-2.5s"));
}
// One accept function for both the event and the getter. Only a higher revision
// replaces the state. A duplicate or an older response does not renew the
// arrival age.
function acceptRelicSnapshot(s) {
  if (relicDisposed || !validRelicSnapshot(s) || s.revision <= relicHighwater) return false;
  relicHighwater = s.revision;
  relicSnapshot = s;
  relicAt = performance.now();
  renderMinimapTimers();
  return true;
}
// Listener first, then getter. This also handles the signal from relicTracker_v1
// (backend-owned).
function refreshRelicSnapshot() {
  if (relicDisposed || !relicUnlisten) return;
  const hydration = ++relicHydration;
  Promise.resolve().then(() => invoke("get_relic_timers_snapshot")).then((snapshot) => {
    if (!relicDisposed && hydration === relicHydration) acceptRelicSnapshot(snapshot);
  }).catch(() => {}); // On error the state stays unknown. Never guess the opt-in.
}
(async () => {
  try {
    const unlisten = await listen("relic-timers", (e) => acceptRelicSnapshot(e.payload));
    if (relicDisposed) { unlisten?.(); return; }
    relicUnlisten = typeof unlisten === "function" ? unlisten : () => {};
  } catch { return; }
  refreshRelicSnapshot();
})();

function timersHoldVisible() {
  return LolData.panelHoldVisible(LolData.holdConfigFor(LolData.readJSON("overlayHold_v1", {}), "timers"), downKeys);
}

function inhibitorsHoldVisible() {
  return LolData.panelHoldVisible(LolData.holdConfigFor(LolData.readJSON("overlayHold_v1", {}), "inhibitors"), downKeys);
}

// Apply DPI exactly once. The host carries only the desktop translation.
// Geometry and features return client-local CSS pixels, so do not divide again
// and do not add 12.
function placeMinimapHost(host, p) {
  const client = p.hud?.gameClientRectPx, o = overlayOrigin;
  if (!client || ![client.x, client.y, client.width, client.height].every(Number.isFinite)) return false;
  host.style.left = `${(client.x - o.x) / o.scale}px`;
  host.style.top = `${(client.y - o.y) / o.scale}px`;
  host.style.width = `${client.width / o.scale}px`;
  host.style.height = `${client.height / o.scale}px`;
  return true;
}

// Extension point for further layers.
function renderObservedMinimapLayers() {
  if (!overlayReady) return;
  const p = lastLive, o = overlayOrigin;
  const base = !moving && !document.hidden && !!o && Number.isFinite(o.x) && Number.isFinite(o.y)
    && Number.isFinite(o.scale) && o.scale > 0 && liveEvidenceAllowed(p);
  const geometry = () => window.MinimapGeometry.resolveGeometry(p, LolData.readJSON("minimapCalibration_v1", {}), { dpi: o.scale });
  // The inhibitor layer follows inhibitors_v1 and the `inhibitors` hold, not timers_v1.
  let inhibGeometry = null;
  if (base && inhibitorsHoldVisible() && LolData.getInhibitorsEnabled() && inhibContextAllowed(p) && placeMinimapHost(inhibHost, p)) inhibGeometry = geometry();
  if (inhibGeometry) window.InhibitorTimers.render(inhibHost, inhibitorTimers(p), inhibGeometry);
  else window.InhibitorTimers.render(inhibHost, [], null);
  // The heal relic follows only the confirmed backend status (opt-in), not
  // timers_v1. It does use the same timers hold.
  let healGeometry = null;
  if (base && timersHoldVisible() && healContextAllowed(p) && relicRemainingMs() !== null && placeMinimapHost(healHost, p)) healGeometry = geometry();
  if (healGeometry) window.AramHealTimers.render(healHost, window.AramHealTimers.model(relicSnapshot, p), healGeometry);
  else window.AramHealTimers.render(healHost, [], null);
  renderJungleRoute();
  scheduleEvidenceExpiry();
}

// The route has its own panel and minimap layer. It is visible only when the
// master switch and the opt-in are confirmed, the window is visible, live
// context is fresh on a numerically consistent Map11, the game is in the
// foreground, move mode is off, and the route hold is satisfied. The 1200 ms
// freshness is cleared by scheduleEvidenceExpiry. The controller also checks
// the source and arrival ages. There is no own timer or rAF, no target-time
// update, and no route markers in the native frame (see onFrame below).
function renderJungleRoute() {
  if (!overlayReady) return;
  const p = lastLive, o = overlayOrigin;
  const visible = overlaysAllowed() && LolData.getJungleRouteEnabled() && !document.hidden && !moving
    && liveEvidenceAllowed(p) && liveMapAllowed(p, 11)
    && LolData.panelHoldVisible(LolData.holdConfigFor(LolData.readJSON("overlayHold_v1", {}), "jungle-route"), downKeys);
  const originValid = !!o && Number.isFinite(o.x) && Number.isFinite(o.y) && Number.isFinite(o.scale) && o.scale > 0;
  // The gate runs before geometry. Only the real number 11 with mapId equal to
  // mapNumber passes. The profile key stays mapId. Geometry stays client-local.
  let geometry = null;
  if (visible && originValid && typeof p.mapNumber === "number" && p.mapNumber === 11 && p.mapId === p.mapNumber) {
    geometry = window.MinimapGeometry.resolveGeometry(p, LolData.readJSON("minimapCalibration_v1", {}), { dpi: o.scale });
  }
  const wasHidden = jungleRouteHost.hidden;
  window.JungleRoute.render(jungleRouteHost, jungleRouteLayer, jungleRoute.get(), {
    live: p, geometry, origin: originValid ? o : null, visible, moving, t: (key) => I18N.t(key),
  });
  if (wasHidden && !jungleRouteHost.hidden) applyPanelPositions(); // Clamp again with the measured height.
}

minimapView = window.MinimapTimers.createView({
  controller: minimapController,
  layer: document.getElementById("minimap-timers"), tool: document.getElementById("minimap-tool"),
  getLive: () => lastLive, getOrigin: () => overlayOrigin,
  isMoving: () => moving,
  isEnabled: () => overlaysAllowed() && LolData.getTimersEnabled(),
  // Calibration in move mode is allowed on purpose, even without the timer or capture opt-in.
  isCalibrationEnabled: () => overlaysAllowed(),
  holdVisible: timersHoldVisible,
  finish: () => invoke("set_overlay_move_mode", { enable: false }).catch(error => log(String(error))),
  onFrame: frame => {
    // Pass on only the evidence the backend issued. The output path must not
    // renew a timestamp or game context on its own.
    const evidenceBinding = lastLive?.evidenceBinding;
    if (!evidenceBinding) { lastNativeMinimapFrame = null; return; }
    const payload = { evidenceBinding, markers: frame.markers.map(({ xPx, yPx, text, remainingSeconds, source, kind }) =>
      ({ xPx, yPx, text, remainingSeconds, source, kind })) };
    const signature = JSON.stringify(payload);
    if (signature === lastNativeMinimapFrame) return;
    lastNativeMinimapFrame = signature;
    invoke("publish_native_overlay_minimap", { frame: payload }).catch(() => { lastNativeMinimapFrame = null; });
  },
});
renderMinimapTimers();
window.addEventListener("pagehide", () => {
  // Release our own resources. Late listeners and getters stay silent.
  relicDisposed = true;
  relicHydration++;
  relicUnlisten?.();
  relicUnlisten = null;
  clearTimeout(evidenceTimer);
  evidenceTimer = null;
  minimapController.observe(null);
  // Invalidate the generation first, so late get_jungle_route responses stay silent.
  jungleRouteUnsubscribe();
  jungleRoute.dispose();
});

// Enemy jungler. Visible when the master switch and tracker opt-in are on, the
// panel's hold allows it, and move mode is off (edit mode hides the heatmap).
// Speech happens only here (the single consumer), and only for reason
// "appeared". The main window never speaks.
if (window.JungleTracker && window.jungleTracker) {
  const tracker = window.JungleTracker, controller = window.jungleTracker;
  const speech = tracker.createSpeech({
    synth: window.speechSynthesis,
    Utterance: window.SpeechSynthesisUtterance,
    getLang: () => I18N.getLang(),
  });
  junglePanel = tracker.createPanelView({
    node: document.getElementById("jungler"),
    controller, speech,
    // Hold-hidden counts as not allowed. No one-second refresh while hidden.
    isAllowed: () => overlaysAllowed() && !document.getElementById("jungler").hasAttribute("data-holdhidden"),
    isMoving: () => moving,
    iconUrl: (id) => LolData.champIconUrl?.(id) ?? null,
  });
  jungleHeat = tracker.createHeatmapView({
    layer: document.getElementById("jungler-heatmap"),
    canvas: document.getElementById("jungler-heatmap-canvas"),
    respawn: document.getElementById("jungler-heatmap-respawn"),
    chip: document.getElementById("jungler-heatmap-chip"),
    tag: document.getElementById("jungler-heatmap-tag"),
    controller,
    getOrigin: () => overlayOrigin,
    isMoving: () => moving,
    isAllowed: overlaysAllowed,
  });
  // The controller can hydrate before overlay.js finishes loading.
  speech.consider(controller.get(), { source: "snapshot" });
  controller.onSnapshot((snapshot, source) => {
    speech.consider(snapshot, { source, allowed: overlaysAllowed() });
  });
  controller.onChange(renderJungle);
  speech.onState(renderJungle);
  window.addEventListener("pagehide", () => { junglePanel.dispose(); jungleHeat.dispose(); });
  renderJungle();
}

// Set the initial state. Place each panel at its saved or default position, and
// apply the hold gating. By default every panel is hidden until its key is held.
applyPanelPositions();
applyHoldVisibility();
// All hosts and state are initialized from here on. A catalog callback that fired
// early is replayed now.
overlayReady = true;
// Route changes (response, reset, timeout) are drawn through the shared minimap
// path. They are subscribed only now, because all hosts and state exist.
const jungleRouteUnsubscribe = jungleRoute.onChange(renderObservedMinimapLayers);
if (LolData.items) onCatalogReady();
renderMinimapTimers();
} // end of the webview renderer; the native renderer returned above
