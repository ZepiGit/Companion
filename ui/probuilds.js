// ProBuilds-Ansicht: letzte Profi-Matches eines Champions. In sich
// geschlossen — liest nur das übergebene `pb`-Objekt + Globals (dom.js,
// LolData). Klassisches Skript, vor main.js geladen.

function renderProBuilds(pb, targetId) {
  const wrap = $(targetId || "rec-probuilds");
  if (!wrap) return;
  wrap.innerHTML = "";
  // Escape schließt die aktuell offene Karte. Nur einmal registrieren (bei
  // erneutem Render bleibt der Listener bestehen, er liest den DOM live).
  // Reagiert ausschließlich, wenn wirklich eine Karte offen ist — so bleibt
  // der Escape-Handler des Profil-Overlays (main.js) unberührt, ohne stopPropagation.
  if (!renderProBuilds._escBound) {
    renderProBuilds._escBound = true;
    document.addEventListener("keydown", (ev) => {
      if (ev.key !== "Escape") return;
      const open = document.querySelector(".pb-row.open");
      if (open && open._collapse) open._collapse();
    });
  }
  // Alle gelieferten Profi-Matches rendern (Backend deckelt auf 15);
  // initial sind nur 6 Zeilen sichtbar, der statische Listen-Toggle
  // (#rec-probuilds-toggle / #builds-probuilds-toggle) expandiert auf alle.
  const rows = [];
  for (const m of (pb.matches || [])) {
    const row = el("div", `pb-row ${m.win ? "win" : "loss"}`);

    // Kopfzeile: W/L, Pro, KDA, Gegner, Items, Zeit
    const head = el("div", "pb-head");
    head.appendChild(el("span", `pb-badge ${m.win ? "win" : "loss"}`, m.win ? "S" : "N"));

    const who = el("div", "pb-who");
    who.appendChild(el("span", "pb-name", m.name));
    who.appendChild(el("span", "pb-team", [m.team, m.league].filter(Boolean).join(" · ")));
    head.appendChild(who);

    head.appendChild(
      el("span", "pb-kda", `${m.kills}/${m.deaths}/${m.assists}`)
    );

    if (m.opponentChampionId) {
      const vs = el("span", "pb-vs");
      vs.append("vs ");
      vs.appendChild(
        imgEl(LolData.champIconUrl(m.opponentChampionId), "pb-vs-icon",
          LolData.champs?.[m.opponentChampionId]?.name)
      );
      head.appendChild(vs);
    }

    const items = el("div", "pb-items");
    for (const id of (m.finalBuild || []).slice(0, 7)) {
      items.appendChild(imgEl(
        LolData.iconUrl(id) || LolData.itemIconUrl(id),
        "pb-item",
        LolData.items?.[id]?.name || `Item ${id}`
      ));
    }
    head.appendChild(items);
    head.appendChild(el("span", "pb-time", timeAgo(m.timestamp)));
    // Als Favorit speichern → aktiviert den Build automatisch im Live-Tab.
    // Bewusst NEBEN der role="button"-Kopfzeile (nested-interactive, WCAG):
    // ein fokussierbarer Button darf nicht in einem Widget-Role-Element liegen.
    const favBtn = el("button", "pb-fav", "★ Favorit");
    favBtn.title = "Diesen Build als Favorit speichern und im Live-Tab nutzen";
    favBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      saveProAsFavorite(m);
    });
    const top = el("div", "pb-top");
    top.append(head, favBtn);
    row.appendChild(top);

    // Detailbereich (Klick): Runen, Spells, Item-Pfad, Skill-Order
    const detail = el("div", "pb-detail");
    detail.hidden = true;
    row.appendChild(detail);

    // Kopfzeile als Schaltfläche: per Tab fokussierbar, per Enter/Leertaste bedienbar
    head.tabIndex = 0;
    head.setAttribute("role", "button");
    head.setAttribute("aria-expanded", "false");

    // Einklappen dieser Karte — auch von außen aufrufbar (Accordion, Escape)
    row._collapse = () => {
      detail.hidden = true;
      row.classList.remove("open");
      head.setAttribute("aria-expanded", "false");
    };
    // Auf-/Zuklappen; beim Öffnen alle anderen offenen Karten einklappen (Accordion)
    const toggleDetail = () => {
      const open = detail.hidden;
      if (open) {
        if (!detail.childElementCount) buildProDetail(detail, m);
        wrap.querySelectorAll(".pb-row.open").forEach((other) => {
          if (other !== row) other._collapse();
        });
      }
      detail.hidden = !open;
      row.classList.toggle("open", open);
      head.setAttribute("aria-expanded", open ? "true" : "false");
    };
    head.addEventListener("click", toggleDetail);
    // Tastatur: Enter/Leertaste klappt auf/zu — nur wenn die Kopfzeile selbst
    // fokussiert ist, nicht der darin liegende Favorit-Button.
    head.addEventListener("keydown", (ev) => {
      if (ev.target !== head) return;
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        toggleDetail();
      }
    });
    // Klick irgendwo in den ausgeklappten Details klappt ebenfalls wieder ein —
    // die Kopfzeile ist nach dem Ausklappen oft aus dem Blickfeld gescrollt.
    detail.addEventListener("click", () => row._collapse());

    // Ab Zeile 7 initial versteckt — der Toggle unten blendet sie ein.
    row.hidden = rows.length >= 6;
    rows.push(row);
    wrap.appendChild(row);
  }
  // Statischen Listen-Toggle der Ziel-Oberfläche verdrahten. onclick als
  // Zuweisung: jede Neu-Renderung ersetzt den alten Handler und setzt den
  // Zustand auf eingeklappt zurück.
  const toggle = $(targetId === "builds-probuilds" ? "builds-probuilds-toggle" : "rec-probuilds-toggle");
  if (toggle) {
    let expanded = false;
    const applyExpanded = () => {
      rows.forEach((row, index) => { if (index >= 6) row.hidden = !expanded; });
      wrap.classList.toggle("is-expanded", expanded);
      toggle.setAttribute("aria-expanded", expanded ? "true" : "false");
      const [labelExpand, labelCollapse] = toggle.children;
      if (labelExpand) labelExpand.hidden = expanded;
      if (labelCollapse) labelCollapse.hidden = !expanded;
      if (!expanded) wrap.scrollTop = 0;
    };
    toggle.hidden = rows.length <= 6;
    toggle.onclick = () => {
      expanded = !expanded;
      applyExpanded();
    };
    applyExpanded();
  }
  if (!(pb.matches || []).length) {
    wrap.appendChild(el("div", "rec-empty", I18N.t("builds.proEmpty")));
  }
}

function buildProDetail(detail, m) {
  // Runen
  const runesSec = el("div", "pbd-block");
  runesSec.appendChild(el("div", "item-group-label", "Runen"));
  const page = el("div", "rune-page");
  const prim = el("div", "rune-row");
  (m.runes?.primary || []).forEach((id, i) =>
    prim.appendChild(
      imgEl(LolData.runeIconUrl(id), i === 0 ? "rune-icon keystone" : "rune-icon", LolData.runes?.[id]?.name)
    )
  );
  const sec = el("div", "rune-row");
  (m.runes?.secondary || []).forEach((id) =>
    sec.appendChild(imgEl(LolData.runeIconUrl(id), "rune-icon", LolData.runes?.[id]?.name))
  );
  (m.runes?.shards || []).forEach((id) => {
    const sUrl = LolData.runeShardIconUrl(id);
    const sLabel = LolData.SHARDS[id] || `Shard ${id}`;
    sec.appendChild(sUrl ? imgEl(sUrl, "shard-icon", sLabel) : el("span", "shard", sLabel));
  });
  page.append(prim, sec);
  runesSec.appendChild(page);
  detail.appendChild(runesSec);

  // Beschwörerzauber
  const spellsSec = el("div", "pbd-block");
  spellsSec.appendChild(el("div", "item-group-label", "Beschwörerzauber"));
  const sp = el("div", "spell-row");
  (m.spells || []).forEach((id) =>
    sp.appendChild(imgEl(LolData.spellIconUrl(id), "spell-icon", LolData.spells?.[id]?.name))
  );
  spellsSec.appendChild(sp);
  detail.appendChild(spellsSec);

  // Item-Pfad (chronologische Käufe)
  if (m.itemPath?.length) {
    const pathSec = el("div", "pbd-block");
    pathSec.appendChild(el("div", "item-group-label", "Item-Pfad"));
    const pr = el("div", "icon-row pb-path");
    m.itemPath.forEach((id, i) => {
      if (i > 0) pr.appendChild(el("span", "arrow", "→"));
      pr.appendChild(imgEl(
        LolData.iconUrl(id) || LolData.itemIconUrl(id),
        "pb-item",
        LolData.items?.[id]?.name || `Item ${id}`
      ));
    });
    pathSec.appendChild(pr);
    detail.appendChild(pathSec);
  }

  // Skill-Order
  if (m.skillOrder?.length) {
    const skSec = el("div", "pbd-block");
    skSec.appendChild(el("div", "item-group-label", "Skill-Reihenfolge"));
    skSec.appendChild(skillMatrix(m.skillOrder));
    detail.appendChild(skSec);
  }

  // Match-Fakten
  const mins = Math.floor((m.durationSec || 0) / 60);
  detail.appendChild(
    el(
      "div",
      "stat",
      `${mins} Min · ${m.cs} CS · ${(m.gold || 0).toLocaleString("de-DE")} Gold`
    )
  );
}
