// Overlay: nächstes ganzes Item plus dessen offene Komponenten, jeweils mit
// Fortschrittsbalken gegen das aktuelle Gold — für die Backport-Planung.
// Click-through, kein Fokus — rendert ausschließlich auf "live"-Events.

/** @type {import('@tauri-apps/api/event').listen} */
const { listen } = window.__TAURI__.event;
/** @type {import('@tauri-apps/api/core').invoke} */
const { invoke } = window.__TAURI__.core;
const panel = document.getElementById("panel");

LolData.load();

// ---- Mayhem-Augment-Tiers (read-only; ARAM Mayhem / Arena) ----------------
// Daten sind beim App-Start vorgeladen; hier nur lesen + anzeigen.
let mayhemData = null;
function loadMayhem() {
  invoke("get_mayhem_tiers")
    .then((d) => {
      mayhemData = d;
      renderMayhem(lastLive);
    })
    .catch(() => {});
}
loadMayhem();
listen("mayhem-tiers", loadMayhem);

// Signatur der zuletzt gebauten Augment-Liste — ändert sich nur, wenn Tier-
// Daten neu laden oder der Spieler ein Augment wegklickt, NICHT bei jedem
// 1-Sekunden-"live"-Tick. Ohne diesen Check würde das Overlay dieselben 5
// Zeilen jede Sekunde neu aufbauen, obwohl sich nichts ändert.
let lastMayhemSig = null;
function renderMayhem(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
  const box = document.getElementById("mayhem");
  const on = LolData.getMayhemEnabled();
  if (!p || !p.inGame || !on || !LolData.mayhemMode(p.gameMode) || !mayhemData) {
    box.hidden = true;
    box.innerHTML = "";
    lastMayhemSig = null;
    return;
  }
  const mode = LolData.augmentMode(p.gameMode);
  const augs = LolData.augmentsFor(mayhemData, p.gameMode, 5);
  if (!augs.length) {
    box.hidden = true;
    lastMayhemSig = null;
    return;
  }
  const sig = `${p.gameMode}|${augs.map((a) => `${a.tier}:${a.name}`).join(",")}`;
  if (sig === lastMayhemSig) {
    box.hidden = false;
    return;
  }
  lastMayhemSig = sig;
  box.innerHTML = "";
  const title = document.createElement("div");
  title.className = "mh-title";
  title.textContent = mode === "arena"
    ? I18N.t("overlay.augments.arena")
    : I18N.t("overlay.augments.mayhem");
  box.appendChild(title);

  // Search input for manual augment selection
  const search = document.createElement("input");
  search.type = "text";
  search.id = "aug-search";
  search.placeholder = I18N.t("mayhem.search");
  search.autocomplete = "off";
  search.spellcheck = false;
  search.style.cssText = "pointer-events: auto; background: var(--bg-3, #1d1d28); color: var(--text); border: 1px solid var(--line); border-radius: var(--r-sm, 6px); width: 100%; box-sizing: border-box; padding: 4px 6px; margin-bottom: 5px; outline: none; font-size: var(--fs-xs, 11px);";
  
  const resultsBox = document.createElement("div");
  resultsBox.id = "aug-results";

  const renderList = (filterStr = "") => {
    resultsBox.innerHTML = "";
    const filterLower = filterStr.toLowerCase();
    
    // If searching, search the entire tier list for this game mode.
    // If not searching, just show the recommended augments.
    let augList = [];
    if (filterLower.length > 0) {
      const allAugs = (mode === "arena" ? mayhemData.arena : mayhemData.aram) || [];
      augList = allAugs.filter(a => a.name.toLowerCase().includes(filterLower)).slice(0, 5);
    } else {
      augList = augs;
    }

    // Keine Treffer → ruhiger Hinweis statt leerer Fläche unter dem Suchfeld.
    if (!augList.length) {
      const empty = document.createElement("div");
      empty.className = "mh-empty";
      empty.textContent = I18N.t("mayhem.empty");
      resultsBox.appendChild(empty);
      return;
    }

    for (const a of augList) {
      const row = document.createElement("div");
      row.className = "maug";
      row.style.pointerEvents = "auto";
      row.style.cursor = "pointer";
      const badge = document.createElement("span");
      badge.className = `tier-badge t-${a.tier}`;
      badge.textContent = a.tier;
      const name = document.createElement("span");
      name.className = "mh-name";
      name.textContent = a.name;
      row.append(badge, name);
      
      // Allow clicking to manually "take" the augment or simulate interaction
      row.addEventListener("click", () => {
        let taken = LolData.getMayhemTaken();
        if (!taken.includes(a.name)) {
          taken.push(a.name);
          AppStorage.setItem("mayhemTaken_v1", JSON.stringify(taken));
        }
      });
      
      resultsBox.appendChild(row);
    }
  };

  search.addEventListener("input", (e) => renderList(e.target.value));
  // Stop propagation so typing in the overlay doesn't trigger other hotkeys if focused
  search.addEventListener("keydown", (e) => e.stopPropagation());

  box.appendChild(search);
  box.appendChild(resultsBox);
  renderList("");
  
  box.hidden = false;
}

// Toggle/weggeklickte Augmente werden im Hauptfenster geändert → live spiegeln
AppStorage.addEventListener("change", (e) => {
  if (e.key === "mayhemTier_v1" || e.key === "mayhemTaken_v1") renderMayhem(lastLive);
});

// Spielsprache vom Backend (LCU) — DB bei Wechsel neu laden
listen("locale", (e) => LolData.setLocale(e.payload.locale));

// Deckkraft aus den Einstellungen (Hauptfenster-Schieberegler).
// Vorschau und natives Overlay verwenden bewusst dieselbe shared.js-Logik.
function applyOpacity() {
  const pct = Number(AppStorage.getItem("overlayOpacity_v1") || 55);
  // Terminal-Plate (Konzept 2d): dunkler Grund statt Glas — der Regler
  // steuert nur die Deckkraft. Als CSS-Variable, damit alle fünf Panels
  // gleich aussehen (früher lag hier ein Inline-Background nur auf #panel).
  const alpha = Math.min(0.96, Math.max(0.5, 0.55 + (pct / 100) * 0.4));
  document.documentElement.style.setProperty("--ov-plate", `rgba(2, 3, 5, ${alpha.toFixed(2)})`);
}
applyOpacity();
AppStorage.addEventListener("change", applyOpacity);
new MutationObserver(applyOpacity).observe(document.documentElement, {
  attributes: true,
  attributeFilter: ["data-theme"],
});

// ---- Panel-Positionen (jedes Panel einzeln frei verschiebbar) -------------
// Overlay ist ingame eine vollflächige Klick-durch-Fläche; die Panels liegen
// absolut positioniert darin. Positionen (CSS-px) je Panel in SQLite.
const PANEL_IDS = LolData.OVERLAY_PANELS.map((p) => p.id);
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
  skills: { fx: 640 / 1920, fy: 846 / 1080 },    // über der Fähigkeitenleiste
  panel: { fx: 1054 / 1920, fy: 766 / 1080 },    // über den Item-Slots
  mayhem: { fx: 640 / 1920, fy: 806 / 1080 },    // über der Skill-Zeile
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
for (const p of LolData.OVERLAY_PANELS) {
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
  for (const p of LolData.OVERLAY_PANELS) {
    const el = document.getElementById(p.id);
    const show = LolData.panelHoldVisible(LolData.holdConfigFor(cfg, p.id), downKeys);
    if (show) el.removeAttribute("data-holdhidden");
    else el.setAttribute("data-holdhidden", "");
  }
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
});

// Drag-Modus: das Hauptfenster togglt "move-mode". Anders als früher ziehen
// wir nicht mehr das Fenster (das ist jetzt vollflächig), sondern die Panels
// einzeln (siehe Pointer-Handler oben). Leere Panels bekommen einen
// benannten Platzhalter, damit sie greifbar sind.
listen("move-mode", (e) => {
  moving = !!e.payload.on;
  document.body.classList.toggle("moving", moving);
  if (moving) {
    for (const p of LolData.OVERLAY_PANELS) {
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
  } else {
    // Platzhalter wieder entfernen, damit die Renderer sauber übernehmen …
    for (const p of LolData.OVERLAY_PANELS) {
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
  if (!p || !p.inGame || !LolData.items) {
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
  const build = LolData.getBuild(p.champion);
  const target = LolData.resolveTarget(build, owned);

  if (target == null) {
    if (build.length === 0) {
      // Kein Build importiert: Gold zeigen, damit klar ist dass Overlay lebt
      panel.hidden = false;
      const text = `${Math.floor(p.gold)} G — ${I18N.t("live.noBuild")}`;
      if (lastRowShape === "nobuild" && panel.firstChild) {
        panel.firstChild.textContent = text;
      } else {
        panel.innerHTML = "";
        const div = document.createElement("div");
        div.className = "orow";
        div.textContent = text;
        panel.appendChild(div);
        lastRowShape = "nobuild";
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
  const compRows = LolData.componentGoldRows(target, owned, p.gold);
  const iconMode = LolData.getOverlayItemMode() === "icon";
  const shape = `${target}|${compRows.map((r) => r.id).join(",")}|${iconMode ? 1 : 0}`;

  if (shape === lastRowShape && panel.children.length === compRows.length + 1) {
    // Gleiches Ziel + gleiche Komponenten wie im letzten Tick — nur Zahlen/
    // Balken der bestehenden Zeilen anfassen, kein DOM-Neubau.
    updateRowContent(panel.children[0], LolData.netCost(target, owned), p.gold, false);
    compRows.forEach((r, i) => {
      updateRowContent(panel.children[i + 1], r.owned ? 0 : r.cost, r.goldBefore, r.owned);
    });
    return;
  }

  panel.innerHTML = "";
  panel.appendChild(
    row(target, LolData.items[target]?.name || `Item ${target}`, LolData.netCost(target, owned), p.gold, false, false)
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
const RESPAWN = { DragonKill: 300, BaronKill: 360, InhibKilled: 300 };
function fmtClock(s) {
  s = Math.max(0, Math.round(s));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
// Nur Modi mit klarer 2-Team-/Objektiv-Semantik (Summoner's Rift + ARAM).
// Arena (CHERRY, 4 Teams/Runden) und Sondermodi würden Death-Timer-Farben und
// Objektiv-Logik verfälschen → Overlay dort aus.
const TIMER_MODES = new Set(["CLASSIC", "ARAM"]);

// Zeilen-Daten berechnen, OHNE das DOM anzufassen. `key` identifiziert eine
// Zeile über mehrere Ticks hinweg (Objektiv bzw. toter Spieler), damit
// renderTimers() unterscheiden kann: ändert sich nur die Restzeit (jede
// Sekunde, per Definition eines Countdowns) oder die ganze Zusammensetzung
// (neuer Tod, Respawn, Objektiv-Kill) — nur Letzteres braucht einen DOM-Neubau.
function timerRowsData(p) {
  const now = p.gameTime || 0;
  const rows = [];

  // Jeweils das jüngste Event seiner Art behalten (Inhib pro Position).
  const latest = {};
  for (const e of p.events || []) {
    const key = e.name === "InhibKilled" ? `Inhib:${e.inhib}` : e.name;
    if (!latest[key] || e.time > latest[key].time) latest[key] = e;
  }
  const objRow = (e, dur, ico, lbl, key) => {
    const rem = e.time + dur - now;
    if (rem > 0) rows.push({ key, cls: rem <= 30 ? "soon" : "", ico, lbl, val: fmtClock(rem), rem, kind: "obj" });
  };
  if (latest.DragonKill) {
    // Elder respawnt in 6 min, Elementardrachen in 5 min.
    const elder = latest.DragonKill.dragon === "Elder";
    objRow(latest.DragonKill, elder ? 360 : RESPAWN.DragonKill, "🐉", elder ? "Elder" : "Drache", "obj:Dragon");
  }
  if (latest.BaronKill) objRow(latest.BaronKill, RESPAWN.BaronKill, "👑", "Baron", "obj:Baron");
  for (const key in latest) {
    if (!key.startsWith("Inhib:")) continue;
    const e = latest[key];
    const side = /T1/.test(e.inhib) ? "Blau" : "Rot";
    const m = /([LCR])\d*$/.exec(e.inhib || "");
    const lane = m ? { L: "Top", C: "Mid", R: "Bot" }[m[1]] : "";
    objRow(e, RESPAWN.InhibKilled, "🚧", `Inhib ${side} ${lane}`.trim(), `obj:${key}`);
  }

  // Death-Timer: tote Spieler, nach Team gefärbt. Eigenes Team kommt direkt
  // vom Backend (me_player) — kein fehleranfälliges Champion-Matching.
  const myTeam = p.team || null;
  const dead = (p.players || []).filter((x) => x.respawn > 0).sort((a, b) => b.respawn - a.respawn);
  if (dead.length && rows.length) rows.push({ key: "sep", sep: true });
  for (const x of dead) {
    const cls = myTeam ? (x.team === myTeam ? "ally" : "enemy") : "";
    rows.push({ key: `dead:${x.team}:${x.champion}`, cls, ico: "💀", lbl: x.champion || "?", val: fmtClock(x.respawn), rem: x.respawn, kind: "death" });
  }
  return rows;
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
  if (!p || !p.inGame || !LolData.getTimersEnabled() || !TIMER_MODES.has(p.gameMode)) return clear();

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
// Signatur der zuletzt gezeigten Skill-Order — ändert sich nur beim Level-up
// (alle paar Ticks), nicht bei jedem 1-Sekunden-"live"-Event.
let lastSkillsSig = null;
function renderSkills(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
  const box = document.getElementById("skills");
  const champId = p && p.inGame && LolData.champs ? LolData.champId(p.champion) : null;
  const so = champId != null ? LolData.getSkillOrder(champId) : null;
  if (!p || !p.inGame || !LolData.getSkillsEnabled() || !p.abilities || !so || !so.order || !so.order.length) {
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
  const sig = `${champId}|${spent}|${a.Q || 0}|${a.W || 0}|${a.E || 0}|${a.R || 0}`;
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
    lbl.textContent = "Alle Skills maximiert";
  } else {
    const b = document.createElement("b");
    b.textContent = next;
    lbl.append("Als Nächstes: ", b);
  }
  box.appendChild(lbl);
  box.hidden = false;
}

// ---- Item-Wert-Differenz (read-only) --------------------------------------
// Summe des getragenen Item-Golds je Team (aus allgamedata price-Feldern).
// Nur in Modi mit klaren 2 Teams (Summoner's Rift + ARAM).
function fmtGold(n) {
  return n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n);
}
function ivRow(cls, lbl, val) {
  const div = document.createElement("div");
  div.className = "ivrow" + (cls ? " " + cls : "");
  const l = document.createElement("span");
  l.textContent = lbl;
  const v = document.createElement("span");
  v.className = "iv-val";
  v.textContent = val;
  div.append(l, v);
  return div;
}
// Signatur der zuletzt gezeigten Gold-Summen — ändert sich nur, wenn
// irgendwer im Spiel ein Item kauft/verkauft, nicht bei jedem Tick.
let lastItemValueSig = null;
function renderItemValue(p) {
  if (moving) return; // Move-Modus zeigt Platzhalter — Renderer nicht dazwischenfunken
  const box = document.getElementById("itemdiff");
  if (!p || !p.inGame || !LolData.getItemDiffEnabled() || !TIMER_MODES.has(p.gameMode) || !p.team) {
    box.hidden = true;
    box.innerHTML = "";
    lastItemValueSig = null;
    return;
  }
  let ally = 0;
  let enemy = 0;
  for (const x of p.players || []) {
    if (x.team === p.team) ally += x.itemGold || 0;
    else enemy += x.itemGold || 0;
  }
  if (!ally && !enemy) {
    box.hidden = true;
    box.innerHTML = "";
    lastItemValueSig = null;
    return;
  }
  const sig = `${ally}|${enemy}`;
  if (sig === lastItemValueSig) {
    box.hidden = false;
    return;
  }
  lastItemValueSig = sig;
  const diff = ally - enemy;
  box.innerHTML = "";
  const title = document.createElement("div");
  title.className = "op-title";
  title.textContent = I18N.t("overlay.panel.itemdiff");
  box.appendChild(title);
  box.appendChild(ivRow("ally", "Team", `${fmtGold(ally)} ₲`));
  box.appendChild(ivRow("enemy", I18N.t("banner.enemy"), `${fmtGold(enemy)} ₲`));
  box.appendChild(ivRow(diff >= 0 ? "ally diff" : "enemy diff", "Δ", `${diff >= 0 ? "+" : "−"}${fmtGold(Math.abs(diff))} ₲`));
  box.hidden = false;
}

// Alle fünf Panels neu auswerten (Backend-Tick oder Rückkehr aus dem
// Hintergrund) — jede Funktion entscheidet selbst per Änderungs-Check, ob ein
// DOM-Update überhaupt nötig ist.
function renderAllPanels(p) {
  render(p);
  renderSkills(p);
  renderItemValue(p);
  renderTimers(p);
  renderMayhem(p);
}

listen("live", (e) => {
  lastLive = e.payload;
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
});

// Overlay-Schalter im Hauptfenster geändert → sofort spiegeln
AppStorage.addEventListener("change", (e) => {
  if (e.key === "timers_v1") renderTimers(lastLive);
  if (e.key === "skills_v1") renderSkills(lastLive);
  if (e.key === "itemdiff_v1") renderItemValue(lastLive);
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
const augmentSelection = window.AugmentSelection.create();
let overlayOrigin = { x: 0, y: 0, scale: window.devicePixelRatio || 1 };
let lastBadgeSig = null;

async function refreshOverlayOrigin() {
  const win = window.__TAURI__.window?.getCurrentWindow?.();
  try {
    const [position, scale] = await Promise.all([win?.outerPosition?.(), win?.scaleFactor?.()]);
    overlayOrigin = {
      x: Number(position?.x) || 0,
      y: Number(position?.y) || 0,
      scale: Number(scale) || window.devicePixelRatio || 1,
    };
  } catch {
    overlayOrigin = { x: 0, y: 0, scale: window.devicePixelRatio || 1 };
  }
  lastBadgeSig = null;
  renderAugmentBadges();
}

function augmentBadge(snapshot, choice) {
  const rect = choice.cardRectPx;
  const client = snapshot.geometry.gameClientRectPx;
  const left = (client.x + rect.x + rect.width / 2 - overlayOrigin.x) / overlayOrigin.scale;
  const top = (client.y + rect.y - overlayOrigin.y) / overlayOrigin.scale;
  const label = augmentSelection.rating(choice);
  const rated = label !== "–";
  const badge = document.createElement("div");
  badge.className = rated ? "aug-badge" : "aug-badge unrated";
  badge.dataset.slot = String(choice.slot);
  badge.style.left = `${left}px`;
  badge.style.top = `${top}px`;
  // Wie bei Blitz steht der Champion über dem Tier, wenn die Bewertung von
  // seiner Tierseite kommt; sonst ehrlich als allgemeines Modus-Tier.
  const scope = document.createElement("span");
  scope.className = "aug-badge-scope";
  scope.textContent = rated && choice.rating?.scope === "champion"
    ? snapshot.championName || ""
    : I18N.t("overlay.augments.general");
  if (rated) badge.appendChild(scope);
  const row = document.createElement("span");
  row.className = "aug-badge-tier";
  row.appendChild(document.createTextNode(I18N.t("overlay.augments.tier")));
  const tier = document.createElement("span");
  tier.className = rated ? `tier-badge t-${label}` : "tier-badge";
  tier.textContent = label;
  row.appendChild(tier);
  badge.appendChild(row);
  return badge;
}

function renderAugmentBadges() {
  const snapshot = augmentSelection.get();
  if (!LolData.getMayhemEnabled() || !augmentSelection.isVisible() || !snapshot?.geometry) {
    if (!augmentBadges.hidden) augmentBadges.hidden = true;
    augmentBadges.replaceChildren();
    lastBadgeSig = null;
    return;
  }
  // show_overlay verschiebt das Fenster auf den League-Monitor, ohne dass ein
  // resize feuert: beim Einblenden den Ursprung frisch lesen.
  if (augmentBadges.hidden) refreshOverlayOrigin();
  // Das Backend meldet mit 4 Hz; derselbe Stand wird nicht neu gebaut.
  const sig = JSON.stringify([
    overlayOrigin,
    snapshot.geometry.gameClientRectPx,
    snapshot.choices.map((c) => [c.cardRectPx, augmentSelection.rating(c), c.rating?.scope]),
  ]);
  if (sig !== lastBadgeSig) {
    lastBadgeSig = sig;
    augmentBadges.replaceChildren(...snapshot.choices.map((choice) => augmentBadge(snapshot, choice)));
  }
  augmentBadges.hidden = false;
}

augmentSelection.onChange(renderAugmentBadges);
augmentSelection.connect(
  (callback) => listen("augment-selection", callback),
  () => invoke("get_augment_selection_snapshot")
);
AppStorage.addEventListener("change", (e) => {
  if (e.key === "mayhemTier_v1") renderAugmentBadges();
});
window.addEventListener("resize", refreshOverlayOrigin);
refreshOverlayOrigin();

// Startzustand herstellen: Panels an ihre (gespeicherte oder Default-)Position
// setzen und das Hold-Gating anwenden (Default: alle Panels Tab-gated, also bis
// Tab gedrückt wird ausgeblendet).
applyPanelPositions();
applyHoldVisibility();
