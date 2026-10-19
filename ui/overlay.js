// Overlay: nächstes ganzes Item plus dessen offene Komponenten, jeweils mit
// Fortschrittsbalken gegen das aktuelle Gold — für die Backport-Planung.
// Click-through, kein Fokus — rendert ausschließlich auf "live"-Events.

/** @type {import('@tauri-apps/api/event').listen} */
const { listen } = window.__TAURI__.event;
/** @type {import('@tauri-apps/api/core').invoke} */
const { invoke } = window.__TAURI__.core;
const panel = document.getElementById("panel");
const overlaysAllowed = () => window.overlayControl?.isEnabled() === true;
document.documentElement.dataset.overlayEnabled = String(overlaysAllowed());
let nextItemCheck = 0; // Live-Tick prüft frühestens wieder nach dem Backoff.
// Katalog-Callbacks können vor dem Ende dieser Datei feuern (Stub/Cache).
// Bis dahin nichts zeichnen; der Abschluss unten holt den Stand nach.
let overlayReady = false;
// Evidenzzustand der neuen Fensterlayer (Inhibitor/Heilrelikt). Oben deklariert,
// weil Live-/Relic-Callbacks vor dem Rest der Datei feuern können.
const EVIDENCE_TTL_MS = 1200;
let lastLiveAt = -Infinity;      // performance.now() beim letzten Live-Eingang
let liveClockBackwards = false;  // Spieluhr derselben Session lief rückwärts
let evidenceTimer = null;        // ein privater Ablauf-Scheduler für beide Ströme
let relicSnapshot = null;        // zuletzt angenommener autoritativer Snapshot
let relicAt = -Infinity;         // performance.now() bei Annahme einer NEUEN Revision
let relicHighwater = -1;         // höchste angenommene Revision über alle Sessions
let relicHydration = 0, relicUnlisten = null, relicDisposed = false;
const minimapController = window.MinimapTimers.create();
// Eigene statische Jungle-Route (jungle-route.js, T3.2; Verdrahtung T3.5).
// Warum hier oben: genau eine Instanz samt Hosts existiert, bevor ein
// replayfähiger Live-/Masterlistener feuern kann. Die Route ist eine öffentliche
// EMPFEHLUNG mit Sollzeiten (Blitz junglePaths) — kein Campfortschritt, nie
// „erledigt/aktuell“; es gibt dafür bewusst keine Spiel-/Nativequelle.
const jungleRoute = window.JungleRoute.create({ fetchRoute: (args) => invoke("get_jungle_route", args) });
const jungleRouteHost = document.getElementById("jungle-route");
const jungleRouteLayer = document.getElementById("jungle-route-minimap");
// Session/Off/Master/Reset auch unsichtbar verarbeiten: vor jedem hidden-Return
// und synchron vor dem Rendern bei Master-/Opt-in-Änderung aufrufen.
function observeJungleRoute() {
  jungleRoute.observe(lastLive, { enabled: LolData.getJungleRouteEnabled(), masterEnabled: overlaysAllowed() });
}
let minimapView = null;
let lastNativeMinimapFrame = null;
function renderMinimapTimers() {
  minimapView?.render();
  renderObservedMinimapLayers();
}
// Jungler-Tracker (jungle-tracker.js): Panel + Heatmap + einziger Sprach-Konsument.
let junglePanel = null;
let jungleHeat = null;
function renderJungle() { junglePanel?.render(); jungleHeat?.render(); }

// Der einmalige Startabruf kann bei CDN-/CDragon-Ausfall ohne Itembeleg enden.
// Im Spiel erst nach dem belegten Version-/Item-Cooldown erneut prüfen;
// load() dedupliziert und verhindert Netzabrufe je Tick.
LolData.load(onCatalogReady);

// Item-Katalog (neu) geladen: alle katalogabhängigen Panels neu zeichnen.
function onCatalogReady() {
  if (!overlayReady) return;
  render(lastLive);
  renderItemValue(lastLive);
  renderWards(lastLive);
}

// Spielsprache vom Backend (LCU) — DB bei Wechsel neu laden.
listen("locale", (e) => LolData.setLocale(e.payload.locale, onCatalogReady));

// Deckkraft aus den Einstellungen (Hauptfenster-Schieberegler).
function applyOpacity() {
  const pct = Number(AppStorage.getItem("overlayOpacity_v1") || 55);
  // Terminal-Plate (Konzept 2d): dunkler Grund statt Glas — der Regler
  // steuert nur die Deckkraft. Als CSS-Variable, damit alle vier Panels
  // gleich aussehen (früher lag hier ein Inline-Background nur auf #panel).
  const alpha = Math.min(0.96, Math.max(0.5, 0.55 + (pct / 100) * 0.4));
  document.documentElement.style.setProperty("--ov-plate", `rgba(2, 3, 5, ${alpha.toFixed(2)})`);
}
applyOpacity();
AppStorage.addEventListener("change", applyOpacity);

// ---- Panel-Positionen (jedes Panel einzeln frei verschiebbar) -------------
// Overlay ist ingame eine vollflächige Klick-durch-Fläche; die Panels liegen
// absolut positioniert darin. Positionen (CSS-px) je Panel in SQLite.
// Nur echte DOM-Panels sind verschieb- und hold-attributierbar; reine
// Hold-Einträge (movable:false, z. B. inhibitors) haben kein eigenes Element.
const MOVABLE_PANELS = LolData.OVERLAY_PANELS.filter((p) => p.movable !== false);
const PANEL_IDS = MOVABLE_PANELS.map((p) => p.id);
const POS_KEY = "overlayPanelPos_v1";
const PANEL_GAP = 4; // alter Stapel-Abstand (var(--s-1))
// Move-Modus aktiv? Von den Pointer-Handlern und dem Hold-Gating gelesen,
// deshalb vor beiden deklariert (gesetzt vom "move-mode"-Listener unten).
let moving = false;

function readPanelPos() {
  return LolData.readJSON(POS_KEY, {});
}
function savePanelPos(pos) {
  AppStorage.setItem(POS_KEY, JSON.stringify(pos));
}

// Positionen anwenden: gespeicherte (in den Viewport geklemmt, weil sich
// Monitor/Auflösung geändert haben kann) oder — für noch nie gezogene Panels —
// ein Default-Stapel ab 62% Breite / 8px oben mit dem alten 4px-Abstand.
// Die Default-Höhe kommt aus der real gemessenen Panel-Höhe; unsichtbare
// Panels bekommen eine Nominalhöhe, damit der Stapel nicht überlappt.
// Anker je Panel (Konzept 2d): jedes Panel steht an der HUD-Quelle, zu der
// es gehört — als Anteil der 1920x1080-Referenz, damit es auf jeder
// Auflösung sitzt. Gilt nur für nie gezogene Panels; gespeicherte
// Positionen gewinnen weiterhin.
const PANEL_ANCHOR = {
  timers: { fx: 40 / 1920, fy: 240 / 1080 },     // Zeitachse, linke Kante
  itemdiff: { fx: 62 / 1920, fy: 168 / 1080 },   // unter dem Scoreboard
  // Eigener Companion-Defaultanker links unten neben dem Chat; keine
  // übernommene Fremdpixelposition.
  wards: { fx: 220 / 1920, fy: 684 / 1080 },
  skills: { fx: 640 / 1920, fy: 846 / 1080 },    // über der Fähigkeitenleiste
  panel: { fx: 1054 / 1920, fy: 766 / 1080 },    // über den Item-Slots
  jungler: { fx: 0.37, fy: 0.2 },                // Gegner-Jungler, oben mittig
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

// Klemmen kann Panels verschieben, wenn das Fenster kleiner wird.
window.addEventListener("resize", applyPanelPositions);

// Pointer-Drag je Panel (nur im Move-Modus aktiv). setPointerCapture hält den
// Zeiger auch dann am Panel, wenn er kurz das Panel verlässt.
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
    // Position beim Loslassen sichern (px aus dem Style).
    const pos = readPanelPos();
    pos[p.id] = { x: parseFloat(el.style.left) || 0, y: parseFloat(el.style.top) || 0 };
    savePanelPos(pos);
  };
  el.addEventListener("pointerup", endDrag);
  el.addEventListener("pointercancel", endDrag);
}

// ---- Hold-to-Show ("Nur anzeigen wenn Taste gedrückt") --------------------
// Baseline: alle Tasten los (Backend meldet nur Flanken, nach (Neu-)Konfig
// ist der Zustand "alle oben"). Sichtbarkeit je Panel = datengetriebene
// Sichtbarkeit (hidden, von den Renderern) UND (Modus "always" ODER Taste
// gedrückt). Zweiteres gaten wir über data-holdhidden, ohne die Renderer
// anzufassen.
const downKeys = new Set();
function applyHoldVisibility() {
  if (moving) return; // im Move-Modus ist das Gating egal (alles sichtbar)
  const cfg = LolData.readJSON("overlayHold_v1", {});
  for (const p of MOVABLE_PANELS) {
    const el = document.getElementById(p.id);
    // #timers trägt zwei Zeilengruppen mit eigenem Hold (timers: Drache/Baron/
    // Respawns, inhibitors: Inhibitorzeilen). Das Panel darf erscheinen, sobald
    // einer der beiden Holds offen ist; welche Zeilen es zeigt, entscheidet
    // timerRowsData() je Gruppe. Alle anderen Panels: eigener Hold wie bisher.
    const show = p.id === "timers"
      ? LolData.panelHoldVisible(LolData.holdConfigFor(cfg, "timers"), downKeys)
        || LolData.panelHoldVisible(LolData.holdConfigFor(cfg, "inhibitors"), downKeys)
      : LolData.panelHoldVisible(LolData.holdConfigFor(cfg, p.id), downKeys);
    if (show) el.removeAttribute("data-holdhidden");
    else el.setAttribute("data-holdhidden", "");
  }
  renderTimers(lastLive); // Zeilengruppen folgen sofort ihrem Hold (Key-down/-up)
  renderMinimapTimers();
  junglePanel?.render(); // Hold-versteckt: Sekundentakt anhalten
}
listen("global-key", (e) => {
  const { key, down } = e.payload || {};
  if (!key) return;
  if (down) downKeys.add(key);
  else downKeys.delete(key);
  applyHoldVisibility();
});
// Hold-Einstellung im Hauptfenster geändert → sofort spiegeln. Das Backend
// setzt seine globale Tastenabfrage bei set_monitored_keys neu auf und meldet die
// Baseline "alle Tasten los"; unseren Down-Set entsprechend leeren, sonst
// bliebe eine gerade gedrückte Taste hängen (kein Down/Up mehr dafür).
AppStorage.addEventListener("change", (e) => {
  if (e.key === "overlayHold_v1") {
    downKeys.clear();
    applyHoldVisibility();
  }
  renderMinimapTimers();
});

// Drag-Modus: das Hauptfenster togglt "move-mode". Anders als früher ziehen
// wir nicht mehr das Fenster (das ist jetzt vollflächig), sondern die Panels
// einzeln (siehe Pointer-Handler oben). Leere Panels bekommen einen
// benannten Platzhalter, damit sie greifbar sind.
listen("move-mode", (e) => {
  moving = overlaysAllowed() && !!e.payload.on;
  document.body.classList.toggle("moving", moving);
  if (moving) {
    // Echte Route vor dem Platzhalter leeren; der Platzhalter gehört danach
    // dem gemeinsamen Positioniersystem (T3.2-Renderer lässt ihn stehen).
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
    renderJungle(); // Edit blendet die Heatmap sofort aus
    renderMinimapTimers(); // keine beobachteten Zahlen im Move-Modus
  } else {
    // Platzhalter wieder entfernen, damit die Renderer sauber übernehmen …
    for (const p of MOVABLE_PANELS) {
      const el = document.getElementById(p.id);
      if (el.dataset.placeholder) {
        delete el.dataset.placeholder;
        el.innerHTML = "";
      }
    }
    // … und den echten Inhalt + das Hold-Gating neu herstellen (die Renderer
    // waren im Move-Modus deaktiviert).
    renderAllPanels(lastLive);
    applyHoldVisibility();
  }
});

// Eine Zeile: Item (Name oder Icon, je nach Einstellung), Balken
// (Gold-Fortschritt Richtung Netto-Kosten), Restgold.
// done = Komponente bereits besessen/verbaut.
// row() baut eine neue Zeile; updateRowContent() aktualisiert eine bestehende
// (gleiche Zeile, gleiches Item) in-place. Das Gold läuft praktisch jeden
// Tick weiter hoch — nur Balkenbreite + Gold-Text + "ready"-Klasse ändern
// sich dabei, das DOM-Grundgerüst (Icon/Name, Balken) bleibt gleich. render()
// unten entscheidet anhand der Item-Zusammensetzung, ob updateRowContent()
// reicht oder ein echter Neubau nötig ist (Layout-Thrash vermeiden — das
// Overlay liegt über dem laufenden Spiel).
function updateRowContent(div, cost, currentGold, done) {
  const missing = cost - currentGold;
  const ready = done || missing <= 0;
  const frac = done ? 1 : cost > 0 ? Math.max(0, Math.min(1, currentGold / cost)) : 1;
  div.classList.toggle("ready", ready);
  div.querySelector(".fill").style.width = `${Math.round(frac * 100)}%`;
  // Handoff §9: Delta-Format wie in Live-Karte/Preview: „−201 g".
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
// Struktur-Schlüssel der zuletzt gerenderten Zeilen (Ziel-Item + Komponenten
// + Icon/Name-Modus). Bleibt er zwischen zwei Ticks gleich, reicht ein
// In-Place-Update der bestehenden Zeilen statt panel.innerHTML komplett neu
// aufzubauen (Spec: Änderungs-Check vor Re-Render).
let lastRowShape = null;

function render(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
  if (!overlaysAllowed() || !p || !p.inGame || !LolData.items) {
    panel.hidden = true;
    lastRowShape = null;
    return;
  }
  // Item-Progress-Modul nur anzeigen, wenn aktiviert (Settings → Overlay →
  // Module). Früher hatte #panel als einziges Panel keinen Enable-Schalter
  // und wurde bedingungslos gerendert — Bild 2 State-Flow-Bug.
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
      // Ein gespeicherter Build kann durch einen unbekannten Modus oder fehlende
      // Item-Metadaten nur unverifiziert sein — nicht verschwunden.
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
      // Build komplett gekauft
      panel.innerHTML = "";
      panel.hidden = true;
      lastRowShape = null;
    }
    return;
  }

  panel.hidden = false;
  // Alle Direkt-Komponenten zeigen — besessene mit Haken, damit das Rezept
  // als Ganzes lesbar bleibt
  // Nur physisch vorhandene Items zählen: eine Komponente, die bereits in
  // einem ANDEREN fertigen Item verbaut ist, steht für dieses Ziel nicht zur
  // Verfügung (der Shop verlangt einen Neukauf). creditTree() zeigte hier
  // fälschlich ✓, während die Zielzeile die Komponente korrekt einpreist.
  // Handoff §9: Komponenten über die geteilte Geldbeutel-Logik (shared.js) —
  // billigste-zuerst, kaufbare verbrauchen den Geldbeutel, jede Zeile zeigt
  // ihr eigenes Defizit (statt jede Komponente gegen das volle Gold).
  const compRows = LolData.componentGoldRows(target, owned, p.gold, context);
  const iconMode = LolData.getOverlayItemMode() === "icon";
  const shape = `${target}|${compRows.map((r) => r.id).join(",")}|${iconMode ? 1 : 0}`;

  if (shape === lastRowShape && panel.children.length === compRows.length + 1) {
    // Gleiches Ziel + gleiche Komponenten wie im letzten Tick — nur Zahlen/
    // Balken der bestehenden Zeilen anfassen, kein DOM-Neubau.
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

// ---- Objektiv- & Death-Timer (read-only) ----------------------------------
// Quelle: allgamedata-Events (Drache/Baron/Inhibitor) + allPlayers.respawnTimer.
// Die Restzeit wird live gegen gameTime gerechnet (fixe Respawn-Dauern) — es
// wird nichts geschätzt: ohne Event/ohne respawnTimer keine Zeile.
// Nur Modi mit klarer 2-Team-/Objektiv-Semantik (Summoner's Rift + ARAM).
// Arena (CHERRY, 4 Teams/Runden) und Sondermodi würden Death-Timer-Farben und
// Objektiv-Logik verfälschen → Overlay dort aus.
const TIMER_MODES = new Set(["CLASSIC", "ARAM", "KIWI"]);

// Zeilen-Daten berechnen, OHNE das DOM anzufassen. `key` identifiziert eine
// Zeile über mehrere Ticks hinweg (Objektiv bzw. toter Spieler), damit
// renderTimers() unterscheiden kann: ändert sich nur die Restzeit (jede
// Sekunde, per Definition eines Countdowns) oder die ganze Zusammensetzung
// (neuer Tod, Respawn, Objektiv-Kill) — nur Letzteres braucht einen DOM-Neubau.
// Die Zeitachse #timers ist ein gemeinsames Panel (Position/Drag = `timers`);
// jede Zeilengruppe hängt nur an ihrem eigenen Schalter und Hold — Inhibitor-
// zeilen brauchen weder timers_v1 noch den Timer-Hold, Timerzeilen weder
// inhibitors_v1 noch den Inhibitor-Hold.
function timerRowsData(p) {
  const legacy = LolData.getTimersEnabled() && timersHoldVisible()
    ? window.MinimapTimers.timerRowsData(p)
    : [];
  const objectives = legacy.filter((r) => !r.sep && r.kind !== "death");
  const deaths = legacy.filter((r) => r.kind === "death");
  // Inhibitor-Restzeit ausschließlich aus dem T2.4-Modell (Deadline + ceil
  // dort); hier nur Darstellung. Map-/Session-/Frische-Gates wie der Layer.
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

// ---- Objektiv-/Death-Timer als Zeitachse (Konzept 2d) ---------------------
// Ruhezustand: ein 1-px-Strich mit Marken — unten "jetzt", nach oben die
// Zukunft. Eine Marke klappt nur bei einem Ereignis zu einer Zeile auf
// (Objektiv unter 30 s oder ein Todes-Timer); alles andere bleibt ein Tick mit
// kleiner Zeitangabe. Es wird weiterhin nichts geschätzt: die Zeilen-Daten
// kommen unverändert aus timerRowsData().
const AXIS = { refH: 1080, h: 561, horizon: 360, rowH: 26 };

function axisGeom() {
  const s = window.innerHeight / AXIS.refH;
  return {
    h: Math.max(180, Math.round(AXIS.h * s)),
    rowH: Math.max(20, Math.round(AXIS.rowH * s)),
    gap: Math.max(3, Math.round(4 * s)),
  };
}
// Restzeit → y auf der Achse: 0 s unten, horizon (Baron-Respawn) oben.
function axisY(rem, h) {
  const t = Math.min(Math.max(rem || 0, 0), AXIS.horizon) / AXIS.horizon;
  return Math.round(h * (1 - t));
}
// Ereignis = jetzt entscheidungsrelevant. Alles andere ist Zustand.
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

// Ereignis-Zeilen stapeln von unten nach oben, damit sie sich bei mehreren
// Toten nicht überlagern; die Marke bleibt auf Zeilenmitte.
function placeEvents(events, g) {
  let floor = g.h;
  return events.map((r) => {
    const y = Math.max(0, Math.min(axisY(r.rem, g.h), floor - g.rowH));
    // Abstand erst zwischen zwei Zeilen — die unterste darf auf der
    // "jetzt"-Marke aufsitzen, sonst stößen die Ränder aneinander.
    floor = y - g.gap;
    return { r, y };
  });
}

// Knoten des letzten Aufbaus — der Sekunden-Tick fasst nur Text und top an,
// kein DOM-Neubau über dem laufenden Spiel.
let lastTimerKeys = null;
let lastAxis = null;

function renderTimers(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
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
  // Der Schlüssel trägt auch den Zustand (Tick oder Zeile) — klappt eine Marke
  // auf, ist das ein Struktur-Wechsel und kein reines Zahlen-Update.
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
  // Fixe Skalen-Marke, kein Panel-Titel: die Achse hat keinen Kopf.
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
    // Höhe == Stapel-Schrittweite: die Zeile darf nicht intrinsisch wachsen,
    // sonst kollidieren die Ränder und die Marke sitzt nicht auf Zeilenmitte.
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

// ---- Skill-Order (read-only) ----------------------------------------------
// Welcher Skill als Nächstes? Eigene Q/W/E/R-Level (aus allgamedata) gegen die
// im Hauptfenster persistierte volle Reihenfolge. Ohne gespeicherte Order keine
// Anzeige — es wird nichts geraten.
const SK_CAP = { Q: 5, W: 5, E: 5, R: 3 };
// Nur renderrelevante Daten: eine neue Empfehlung muss auch ohne Level-up
// sofort sichtbar werden; Gold und andere Live-Werte bauen keine Skills neu.
let lastSkillsSig = null;
function renderSkills(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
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
  // Bei Level 18 (alle Punkte vergeben) gibt es keinen nächsten Skill mehr.
  const maxedOut = spent >= so.order.length;
  const next = maxedOut ? null : so.order[spent];
  // Ungültiger/leerer Eintrag (lückenhafte Order) → nicht raten, ausblenden.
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

// ---- Item-Wert-Vergleich (read-only, item-diff.js) ------------------------
// Inventarwerte, Teamsummen, Kills und Paarzeilen rechnet und zeichnet das
// Modul vollständig neu; kein Summencache davor, damit Slot-/Kill-/Sprach-
// und Katalogwechsel bei gleicher Summe sichtbar werden.
// Bisheriger Aufrufname bleibt; nur noch Adapter um ItemDiff.
function renderItemValue(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
  const box = document.getElementById("itemdiff");
  if (!overlaysAllowed() || !p || !p.inGame || !LolData.getItemDiffEnabled() || !TIMER_MODES.has(p.gameMode)) {
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  const wasHidden = box.hidden;
  window.ItemDiff.render(box, window.ItemDiff.compute(p, LolData.items));
  if (wasHidden && !box.hidden) applyPanelPositions(); // feste Breite neu klemmen
}

// ---- Kontrollaugen (read-only, ward-counter.js) ---------------------------
// Beobachtung läuft unabhängig von Darstellung weiter: wardState schreibt der
// Live-Listener auf JEDEM Event fort (auch verborgen/aus/Move/Master aus).
// Dieser Renderer liest den Zustand nur und ändert ihn nie.
let wardState = null;
function renderWards(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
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

// Alle vier Panels neu auswerten (Backend-Tick oder Rückkehr aus dem
// Hintergrund) — jede Funktion entscheidet selbst per Änderungs-Check, ob ein
// DOM-Update überhaupt nötig ist.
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
  // Rückwärtslaufende Spieluhr derselben Session ist keine gültige Evidenz.
  liveClockBackwards = !!(previous && lastLive && previous.sessionKey === lastLive.sessionKey
    && Number.isFinite(previous.gameTime) && Number.isFinite(lastLive.gameTime) && lastLive.gameTime < previous.gameTime);
  // Beobachtung läuft unabhängig von Darstellung weiter (vor jedem Gate).
  wardState = window.WardCounter.update(wardState, lastLive);
  minimapController.observe(lastLive);
  observeJungleRoute(); // Session/Off/Reset auch verborgen verarbeiten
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
  // Fenster gerade nicht sichtbar (z. B. minimiert) → kein Render-Aufwand;
  // der nächste Tick nach dem Sichtbarwerden (oder visibilitychange unten)
  // holt den aktuellen Stand nach.
  if (document.hidden) return;
  renderAllPanels(lastLive);
});

// Fenster wird wieder sichtbar — sofort aktuellen Stand zeigen statt bis zum
// nächsten Backend-Tick (max. 1 s) zu warten.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) renderAllPanels(lastLive);
  else renderJungleRoute(); // verborgen: Route sofort leeren, nicht erst nach dem Ursprungsrefresh
});

// Overlay-Schalter im Hauptfenster geändert → sofort spiegeln
AppStorage.addEventListener("change", (e) => {
  if (e.key === "timers_v1") { renderTimers(lastLive); renderMinimapTimers(); }
  if (e.key === "inhibitors_v1") { renderTimers(lastLive); renderMinimapTimers(); }
  if (e.key === "minimapCalibration_v1") renderMinimapTimers();
  if (e.key === "skills_v1" || e.key === "skillOrder_v1") renderSkills(lastLive);
  if (e.key === "itemdiff_v1") renderItemValue(lastLive);
  if (e.key === "wards_v1") renderWards(lastLive);
  // Bestätigter Opt-in aus dem Hauptfenster: erst beobachten, dann zeichnen.
  if (e.key === "jungleRoute_v1") { observeJungleRoute(); renderMinimapTimers(); }
  // Backend-owned: nur Signal, den autoritativen Snapshot neu zu holen.
  if (e.key === "relicTracker_v1") refreshRelicSnapshot();
  // Sprachwechsel im Hauptfenster: data-i18n-Knoten und dynamische Texte.
  if (e.key === "uiLang_v1") I18N.apply();
  if (e.key === "itemProgress_v1") render(lastLive);
});

// Anzeige-Einstellung (Name/Icon) im Hauptfenster geändert → sofort neu zeichnen
AppStorage.addEventListener("change", (e) => {
  if (e.key === "overlayItemMode_v1") render(lastLive);
});

// ---- Augment-Tiers über den Auswahlkarten ---------------------------------
// Das Backend (augment_overlay.rs) misst die drei Karten im Spielfenster und
// liefert Kartenrahmen in Client-Pixeln plus die Bildschirmposition des
// Clientbereichs. Hier wird nur positioniert: Bildschirmpixel minus Ursprung
// dieses Overlay-Fensters, geteilt durch dessen Skalierung. Frische, Generation
// und Revision prüft AugmentSelection; ein veralteter Snapshot blendet aus.
const augmentBadges = document.getElementById("augment-badges");
const augmentSelection = window.AugmentSelection.create({ enabled: overlaysAllowed() });
let overlayOrigin = null;
let originSequence = 0;
let lastBadgeSig = null;
async function refreshOverlayOrigin() {
  const seq = ++originSequence;
  const win = window.__TAURI__.window?.getCurrentWindow?.();
  try {
    // Client-Ursprung statt Fensterrahmen; CSS-Pixel folgen der Webview-DPI,
    // niemals dem Zoom des Hauptfensters oder einer HUD-Schriftgröße.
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

  // Das Backend meldet mit 4 Hz; derselbe Stand wird nicht neu gebaut.
  const viewport = { width: window.innerWidth, height: window.innerHeight };
  // Modus, numerische Tier-ID und Pickrate gehören zur Signatur: PR-only-/
  // TierID-only-/Modus-Änderungen müssen auch bei gleichem Label neu zeichnen.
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
    // Einzige Badgequelle ist das geprüfte Modul (augment-selection.js); ein
    // unbewerteter Slot liefert null und erhält keine Platte.
    const options = { origin: overlayOrigin, viewport, ratingLabel: (choice) => augmentSelection.rating(choice), t: (key) => I18N.t(key) };
    augmentBadges.replaceChildren(...snapshot.choices.map((choice) => window.AugmentSelection.renderBadge(snapshot, choice, options)).filter(Boolean));
  }
  augmentBadges.dataset.session = snapshot.matchSessionId;
  augmentBadges.dataset.offer = `${snapshot.offerId}:${snapshot.offerRevision}`;
  augmentBadges.dataset.clientRect = JSON.stringify(snapshot.geometry.gameClientRectPx);
  augmentBadges.hidden = augmentBadges.childElementCount === 0;
}

// Sprachwechsel: Texte neu zeichnen, nie Zustände zurücksetzen (Ward-Verlauf,
// Relic-Snapshot, Kalibrier-Draft bleiben).
function onI18nApply() {
  lastBadgeSig = null;
  renderAugmentBadges();
  if (!overlayReady) return;
  renderItemValue(lastLive);
  renderWards(lastLive);
  // Der Zeitachsen-Strukturcache darf keine alten Labels behalten.
  lastTimerKeys = null;
  lastAxis = null;
  renderTimers(lastLive);
  renderMinimapTimers();
}

augmentSelection.onChange(() => {
  // Bei abgelaufener Evidenz sofort verbergen. Frische, unveränderte Karten
  // bleiben beim asynchronen Positions-/DPI-Refresh sichtbar statt 4 Hz zu blinken.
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
  // Bei bekanntem Ursprung genügt das Badge-Re-Render — die zwei asynchronen
  // Fenster-IPC (innerPosition/scaleFactor) pro 4-Hz-Snapshot entfallen;
  // Geometrie-/DPI-Änderungen kommen jetzt ereignisgetrieben (unten).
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
  observeJungleRoute(); // Master aus löscht Route/Generation sofort, an startet ohne Live-Tick
  renderAllPanels(lastLive);
  applyHoldVisibility();
  renderAugmentBadges();
});
listen("move-mode", refreshOverlayOrigin);
// Fenster-Geometrie/DPI ereignisgetrieben nachziehen (Tauri 2 Window-API):
// ersetzt den Ursprungspoll pro Snapshot durch echte Move-/Scale-Events.
const overlayWindow = window.__TAURI__?.window?.getCurrentWindow?.();
overlayWindow?.onMoved?.(() => refreshOverlayOrigin());
overlayWindow?.onScaleChanged?.(() => refreshOverlayOrigin());
window.addEventListener("pagehide", () => { originSequence++; augmentSelection.dispose(); });
refreshOverlayOrigin();

// ---- Beobachtete Minimap-Layer: Inhibitoren (Live) und Heilrelikte (Capture) -
// Neue Inhibitor-/Reliktzahlen bleiben im Fensterlayer; keine falsche
// Native-Provenienz. Der Native-Frame unten enthält weiterhin nur die
// Legacy-Objective-/manuellen Jungle-Marker.
const inhibHost = document.getElementById("inhibitor-timers");
const healHost = document.getElementById("aram-heal-timers");
const RELIC_STATUSES = new Set(["off", "waiting", "needs_calibration", "tracking", "unavailable"]);
const RELIC_STATES = new Set(["present", "absent", "unknown"]);
const RELIC_KEYS = ["schemaVersion", "sessionKey", "revision", "status", "reason", "relics", "observedAtUnixMs"].sort().join();
const RELIC_ROW_KEYS = ["id", "state", "pickupGameTime", "nextSpawnGameTime", "assumption"].sort().join();

// Restlaufzeit (ms) einer Evidenz oder null. Frisch nur bei monotonem Alter
// UND Unixalter jeweils 0..1200 ms; Zukunft/null/NaN ist ungültig. Es wird
// nie lokal hochgezählt, ein späterer Timeout erneuert nichts.
function evidenceRemainingMs(receivedAt, observedAtUnixMs) {
  if (typeof observedAtUnixMs !== "number" || !Number.isFinite(observedAtUnixMs)) return null;
  const monotonic = performance.now() - receivedAt, unix = Date.now() - observedAtUnixMs;
  if (!(monotonic >= 0 && monotonic <= EVIDENCE_TTL_MS && unix >= 0 && unix <= EVIDENCE_TTL_MS)) return null;
  return Math.min(EVIDENCE_TTL_MS - monotonic, EVIDENCE_TTL_MS - unix);
}
// Funktionsdeklarationen (gehoisted): renderTimers kann über frühe
// Master-/Hold-Callbacks vor diesem Abschnitt laufen.
function liveRemainingMs() { return lastLive ? evidenceRemainingMs(lastLiveAt, lastLive.observedAtUnixMs) : null; }
function relicRemainingMs() { return relicSnapshot ? evidenceRemainingMs(relicAt, relicSnapshot.observedAtUnixMs) : null; }

// Ein Scheduler für beide Ströme: frühesten Ablauf der noch frischen Evidenz
// planen; danach nur den nächsten späteren, nie im 1-ms-Takt.
function scheduleEvidenceExpiry() {
  clearTimeout(evidenceTimer);
  evidenceTimer = null;
  if (relicDisposed) return;
  const pending = [liveRemainingMs(), relicRemainingMs()].filter((ms) => ms !== null);
  if (!pending.length) return;
  evidenceTimer = setTimeout(() => {
    evidenceTimer = null;
    renderTimers(lastLive); // neue Inhibitor-Zeitachsenzeilen verschwinden mit
    renderMinimapTimers();  // plant den nächsten späteren Ablauf selbst
  }, Math.floor(Math.min(...pending)) + 1);
}

// mapNumber ist rohe fachliche Zulassung, der Geometriekey bleibt unverändert.
// Kein Numbercoercion, kein String "12", kein mapId-Fallback.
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
// Gemeinsame Live-Gates beider neuer Pfade (Zeitachse und Layer).
function liveEvidenceAllowed(p) {
  return !!p && p === lastLive && p.inGame === true && overlaysAllowed()
    && typeof p.sessionKey === "string" && p.sessionKey !== ""
    && Number.isSafeInteger(p.gameId) && p.gameId > 0
    && typeof p.gameTime === "number" && Number.isFinite(p.gameTime) && p.gameTime >= 0
    && p.hud?.gameForeground === true && !liveClockBackwards && liveRemainingMs() !== null;
}
// Einziger Aufruf des T2.4-Modells; Zeitachse und Layer teilen dasselbe Ergebnis.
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
// Eine Annahmefunktion für Event und Getter: nur eine größere Revision ersetzt
// den Stand; Duplikat/ältere Antwort erneuert kein Eingangsalter.
function acceptRelicSnapshot(s) {
  if (relicDisposed || !validRelicSnapshot(s) || s.revision <= relicHighwater) return false;
  relicHighwater = s.revision;
  relicSnapshot = s;
  relicAt = performance.now();
  renderMinimapTimers();
  return true;
}
// Listener zuerst, dann Getter. Auch Signal aus relicTracker_v1 (backend-owned).
function refreshRelicSnapshot() {
  if (relicDisposed || !relicUnlisten) return;
  const hydration = ++relicHydration;
  Promise.resolve().then(() => invoke("get_relic_timers_snapshot")).then((snapshot) => {
    if (!relicDisposed && hydration === relicHydration) acceptRelicSnapshot(snapshot);
  }).catch(() => {}); // Fehler: Unknown bleibt Unknown, kein Opt-in geraten.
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

// DPI genau einmal; Host enthält nur Desktoptranslation. Geometrie/Features
// liefern clientlokale CSS-Pixel, deshalb kein zweites Teilen und kein +12.
function placeMinimapHost(host, p) {
  const client = p.hud?.gameClientRectPx, o = overlayOrigin;
  if (!client || ![client.x, client.y, client.width, client.height].every(Number.isFinite)) return false;
  host.style.left = `${(client.x - o.x) / o.scale}px`;
  host.style.top = `${(client.y - o.y) / o.scale}px`;
  host.style.width = `${client.width / o.scale}px`;
  host.style.height = `${client.height / o.scale}px`;
  return true;
}

// Privater Erweiterungspunkt (W3 ergänzt hier weitere Layer).
function renderObservedMinimapLayers() {
  if (!overlayReady) return;
  const p = lastLive, o = overlayOrigin;
  const base = !moving && !document.hidden && !!o && Number.isFinite(o.x) && Number.isFinite(o.y)
    && Number.isFinite(o.scale) && o.scale > 0 && liveEvidenceAllowed(p);
  const geometry = () => window.MinimapGeometry.resolveGeometry(p, LolData.readJSON("minimapCalibration_v1", {}), { dpi: o.scale });
  // Inhibitor folgt inhibitors_v1 und dem Hold `inhibitors` (T5.1), nicht timers_v1.
  let inhibGeometry = null;
  if (base && inhibitorsHoldVisible() && LolData.getInhibitorsEnabled() && inhibContextAllowed(p) && placeMinimapHost(inhibHost, p)) inhibGeometry = geometry();
  if (inhibGeometry) window.InhibitorTimers.render(inhibHost, inhibitorTimers(p), inhibGeometry);
  else window.InhibitorTimers.render(inhibHost, [], null);
  // Heilrelikt folgt nur dem bestätigten Backendstatus (Opt-in), nicht
  // timers_v1, nutzt aber denselben timers-Hold.
  let healGeometry = null;
  if (base && timersHoldVisible() && healContextAllowed(p) && relicRemainingMs() !== null && placeMinimapHost(healHost, p)) healGeometry = geometry();
  if (healGeometry) window.AramHealTimers.render(healHost, window.AramHealTimers.model(relicSnapshot, p), healGeometry);
  else window.AramHealTimers.render(healHost, [], null);
  renderJungleRoute();
  scheduleEvidenceExpiry();
}

// Eigene Route: Panel + Minimaplayer. Sichtbar nur mit bestätigtem Master und
// Opt-in, sichtbarem Fenster, frischem W2-Livekontext auf numerisch konsistenter
// Map11, Spiel im Vordergrund, ohne Move-Modus und mit erfülltem Route-Hold.
// Die 1200-ms-Frische leert über scheduleEvidenceExpiry mit; der Controller
// prüft zusätzlich Quellen- und Ankunftsalter. Kein eigener Timer/rAF, keine
// Sollzeitfortschreibung und keine Routenmarker im Native-Frame (onFrame unten).
function renderJungleRoute() {
  if (!overlayReady) return;
  const p = lastLive, o = overlayOrigin;
  const visible = overlaysAllowed() && LolData.getJungleRouteEnabled() && !document.hidden && !moving
    && liveEvidenceAllowed(p) && liveMapAllowed(p, 11)
    && LolData.panelHoldVisible(LolData.holdConfigFor(LolData.readJSON("overlayHold_v1", {}), "jungle-route"), downKeys);
  const originValid = !!o && Number.isFinite(o.x) && Number.isFinite(o.y) && Number.isFinite(o.scale) && o.scale > 0;
  // Gate vor Geometrie: nur echte Zahl 11 mit mapId === mapNumber; der T1.2-
  // Profilkey bleibt mapId. Geometrie bleibt clientlokal, Umrechnung in T3.2.
  let geometry = null;
  if (visible && originValid && typeof p.mapNumber === "number" && p.mapNumber === 11 && p.mapId === p.mapNumber) {
    geometry = window.MinimapGeometry.resolveGeometry(p, LolData.readJSON("minimapCalibration_v1", {}), { dpi: o.scale });
  }
  const wasHidden = jungleRouteHost.hidden;
  window.JungleRoute.render(jungleRouteHost, jungleRouteLayer, jungleRoute.get(), {
    live: p, geometry, origin: originValid ? o : null, visible, moving, t: (key) => I18N.t(key),
  });
  if (wasHidden && !jungleRouteHost.hidden) applyPanelPositions(); // gemessene Höhe neu klemmen
}

minimapView = window.MinimapTimers.createView({
  controller: minimapController,
  layer: document.getElementById("minimap-timers"), tool: document.getElementById("minimap-tool"),
  getLive: () => lastLive, getOrigin: () => overlayOrigin,
  isMoving: () => moving,
  isEnabled: () => overlaysAllowed() && LolData.getTimersEnabled(),
  // Bewusste Kalibrierung im Move-Modus auch ohne Timer-/Capture-Opt-in.
  isCalibrationEnabled: () => overlaysAllowed(),
  holdVisible: timersHoldVisible,
  finish: () => invoke("set_overlay_move_mode", { enable: false }).catch(error => log(String(error))),
  onFrame: frame => {
    // Nur die vom Backend ausgegebene Evidenz weiterreichen. Die Ausgabe-
    // verbindung darf keinen Zeitstempel oder Spielkontext selbst erneuern.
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
  // Eigene Ressourcen räumen; verspätete Listener/Getter bleiben stumm.
  relicDisposed = true;
  relicHydration++;
  relicUnlisten?.();
  relicUnlisten = null;
  clearTimeout(evidenceTimer);
  evidenceTimer = null;
  minimapController.observe(null);
  // Generation zuerst entwerten: späte get_jungle_route-Antworten bleiben stumm.
  jungleRouteUnsubscribe();
  jungleRoute.dispose();
});

// ---- Gegnerischer Jungler ---------------------------------------------------
// Sichtbarkeit: Master-Schalter, Tracker-Opt-in, Hold-Gating des Panels und
// Move-Modus (Edit blendet die Heatmap aus). Gesprochen wird NUR hier (einziger
// Konsument) und nur bei reason "appeared"; das Hauptfenster spricht nie.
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
    // Hold-versteckt zählt wie nicht erlaubt: kein Sekundentakt im Verborgenen.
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

// Startzustand herstellen: Panels an ihre (gespeicherte oder Default-)Position
// setzen und das Hold-Gating anwenden (Default: alle Panels Tab-gated, also bis
// Tab gedrückt wird ausgeblendet).
applyPanelPositions();
applyHoldVisibility();
// Ab hier sind alle Hosts/Zustände initialisiert; ein früher gefeuerter
// Katalog-Callback wird nachgeholt.
overlayReady = true;
// Routenänderungen (Antwort, Reset, Timeout) zeichnen über den zentralen
// Minimappfad; erst jetzt abonniert, weil alle Hosts/Zustände existieren.
const jungleRouteUnsubscribe = jungleRoute.onChange(renderObservedMinimapLayers);
if (LolData.items) onCatalogReady();
renderMinimapTimers();
