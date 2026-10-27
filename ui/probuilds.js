// ProBuilds view: the latest pro matches of a champion. Self-contained: it reads
// only the passed `pb` object and the globals (dom.js, LolData). Classic script,
// loaded before main.js.

function renderProBuilds(pb, targetId) {
  const wrap = $(targetId || "rec-probuilds");
  if (!wrap) return;
  wrap.innerHTML = "";
  // Escape closes the open card. Register once: re-renders keep this listener,
  // which reads the DOM live. It acts only when a card is open, so the profile
  // overlay's Escape handler in main.js still runs, without stopPropagation.
  if (!renderProBuilds._escBound) {
    renderProBuilds._escBound = true;
    document.addEventListener("keydown", (ev) => {
      if (ev.key !== "Escape") return;
      const open = document.querySelector(".pb-row.open");
      if (open && open._collapse) open._collapse();
    });
  }
  // Render every pro match the backend sends (capped at 15). Only the first
  // 6 rows show initially; the static list toggle (#rec-probuilds-toggle /
  // #builds-probuilds-toggle) expands the rest.
  const rows = [];
  for (const m of (pb.matches || [])) {
    const row = el("div", `pb-row ${m.win ? "win" : "loss"}`);

    // Header: W/L, pro, KDA, opponent, items, time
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
    // Saving as favourite also activates the build in the Live tab.
    // The button sits beside the role="button" header, not inside it: nested
    // interactive controls are not allowed (WCAG), so a focusable button cannot
    // live inside a widget-role element.
    const favBtn = el("button", "pb-fav", "★ Favorit");
    favBtn.title = "Diesen Build als Favorit speichern und im Live-Tab nutzen";
    favBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      saveProAsFavorite(m);
    });
    const top = el("div", "pb-top");
    top.append(head, favBtn);
    row.appendChild(top);

    const detail = el("div", "pb-detail");
    detail.hidden = true;
    row.appendChild(detail);

    // Header as a button: focusable with Tab, activated with Enter or Space.
    head.tabIndex = 0;
    head.setAttribute("role", "button");
    head.setAttribute("aria-expanded", "false");

    // Collapses this card. Other code calls it too (accordion, Escape).
    row._collapse = () => {
      detail.hidden = true;
      row.classList.remove("open");
      head.setAttribute("aria-expanded", "false");
    };
    // Toggles the detail. Opening one card collapses the others (accordion).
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
    // Enter or Space toggles the card, but only when the header itself has focus,
    // not the favourite button inside it.
    head.addEventListener("keydown", (ev) => {
      if (ev.target !== head) return;
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        toggleDetail();
      }
    });
    // A click anywhere in the expanded details collapses the card again. The
    // header is often scrolled out of view once the card is open.
    detail.addEventListener("click", () => row._collapse());

    // Rows from the 7th on start hidden; the toggle below reveals them.
    row.hidden = rows.length >= 6;
    rows.push(row);
    wrap.appendChild(row);
  }
  // Wire the static list toggle of the target surface. onclick is assigned, not
  // added: each re-render replaces the old handler and resets the state to collapsed.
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

  const spellsSec = el("div", "pbd-block");
  spellsSec.appendChild(el("div", "item-group-label", "Beschwörerzauber"));
  const sp = el("div", "spell-row");
  (m.spells || []).forEach((id) =>
    sp.appendChild(imgEl(LolData.spellIconUrl(id), "spell-icon", LolData.spells?.[id]?.name))
  );
  spellsSec.appendChild(sp);
  detail.appendChild(spellsSec);

  // Item path: purchases in chronological order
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

  if (m.skillOrder?.length) {
    const skSec = el("div", "pbd-block");
    skSec.appendChild(el("div", "item-group-label", "Skill-Reihenfolge"));
    skSec.appendChild(skillMatrix(m.skillOrder));
    detail.appendChild(skSec);
  }

  const mins = Math.floor((m.durationSec || 0) / 60);
  detail.appendChild(
    el(
      "div",
      "stat",
      `${mins} Min · ${m.cs} CS · ${(m.gold || 0).toLocaleString("de-DE")} Gold`
    )
  );
}
