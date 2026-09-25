export const interactionManifest = Object.freeze([
  { key: "window-controls", selector: "#window-minimize, #window-maximize, #window-close", count: 3, coverage: "static", reason: "Native window effects are Integration-worktree-only; labels and disabled preview state are asserted." },
  { key: "skip-links", selector: "a.skip-link", count: 2, coverage: "automated" },
  { key: "status-actions", selector: "#update-badge, #overlay-hint-badge", count: 2, coverage: "automated", reason: "Profil sitzt in der Icon-Rail; Update- und Overlay-Hinweise bleiben in der Kontextleiste." },
  { key: "main-tabs", selector: ".tab[data-tab]", count: 5, coverage: "automated", reason: "Rail nach D1 (Handoff §1): Live · Champs · Builds · Profile · Settings in jedem Modus." },
  { key: "mode-switch", selector: ".mode-btn[data-mode]", count: 4, coverage: "automated", reason: "Rift / ARAM / Mayhem / Arena — Mode-Matrix; steuert seit D1 den Champions-Overview-Inhalt (Tier-Liste ↔ Mayhem-Hub). Zweistufig seit Build 201: die drei Alt-Modi liegen in der hidden Gruppe #mode-alt-options." },
  { key: "mode-alt-toggle", selector: "#mode-alt-toggle", count: 1, coverage: "automated", reason: "Obergruppe ARAM & Arena — wählt ARAM und blendet die drei Untermodi ein; Rift klappt zu." },
  { key: "customize", selector: "#customize-btn, #close-drawer-btn, #layout-reset", count: 3, coverage: "automated" },
  { key: "preflight-change", selector: ".preflight-action", count: 1, coverage: "static", reason: "Handoff §8 (Audit 47b): Change-Aktion der Hold-Warnzeile — scrollt zur Hold-to-Show-Karte und fokussiert deren erstes Control; erscheint nur, wenn mindestens ein Panel im Hold-Modus ist." },
  { key: "customize-card-tools", selector: ".card-move-btn, .card-remove-btn", count: 18, coverage: "static", reason: "Edit-Modus-Werkzeuge je Dashboard-Karte (6 Karten × ▲/▼/✕; Live Purchases ist entfallen); nur im Edit-Modus sichtbar. Layout-/Hidden-Persistenz ist über die Storage-Keys in released-interactions abgedeckt; der Undo-Toast ist transient." },
  { key: "rec-actions", selector: "#rec-act-save, #rec-act-live, #rec-act-overlay", count: 3, coverage: "node", reason: "Aktionsleiste über der Empfehlung: Save proxied den #rec-adopt-Handler (adoptBuild, released-interactions), Use-in-Live/Overlay-Settings sind Tab-Wechsel über switchTab/Subtab-Klick." },
  { key: "live-actions", selector: "#live-act-save, #live-act-overlay", count: 2, coverage: "node", reason: "Live-Variante der Aktionsleiste; Save nutzt adoptBuild mit erstem Core (nur sichtbar bei normaler Empfehlung mit Core), Overlay-Knopf springt zu Settings→General." },
  { key: "live-progression", selector: "#next-skip", count: 1, coverage: "node", reason: "Build progression and owned-item calculations are covered by released interaction and level-plan tests." },
  { key: "recommendation-search", selector: "#rec-champ, .dd-btn, [data-pos], #btn-auto-import, #qp-toggle", count: 12, coverage: "node", reason: "Recommendation rendering/import contracts are covered by released-interactions and feature-regressions Node tests. Provider-/Quellen-Dropdowns sind entfallen (automatische Auswahl); .dd-btn ist nur noch das Rang-Dropdown." },
  { key: "live-recovery", selector: "#live-browse-champions, #live-open-builds", count: 2, coverage: "automated", reason: "Refined-Leerzustand des Live-Tabs ohne Partie: Sprung zu Champs bzw. Builds (preview.spec)." },
  { key: "champs-customize", selector: "#champs-customize-btn, #rec-toggles input[data-elem], .card-hide-btn", count: 17, coverage: "node", reason: "Champs-Customize: Edit-Modus-Knopf, ✕ je Sektion (8) und Restore-Schalter (8) schreiben recElem_<elem>_v1; applyElementVisibility-Verträge in feature-regressions/customize (Node)." },
  { key: "quick-pick-favorites", selector: ".qp-star", count: 5, coverage: "static", reason: "Favoriten-Stern je Quick-Pick-Kachel. Rendern erst, seit die dashboard-Fixture ein eigenes Profil liefert (Top-5-Mastery → 5 Kacheln); der Toggle schreibt nur den Favoriten-Storage-Key (released-interactions), keine Navigation." },
  { key: "probuilds-toggles", selector: "#rec-probuilds-toggle, #builds-probuilds-toggle", count: 2, coverage: "automated", reason: "Listen-Expand/Collapse der ProBuilds (6 → alle, max. 15) auf Champs- und Builds-Oberfläche." },
  { key: "champion-views", selector: "[data-champion-view], #rec-adopt", count: 5, coverage: "automated", reason: "Build/Runes/Matchups sind Scroll-Shortcuts über der durchgehenden Champion-Seite, nur Trends tauscht das Panel — Playwright deckt Anker-Sprünge + Trends-Swap ab; Adoption bleibt in released-interactions (Node)." },
  { key: "build-editor", selector: "#build-champ, #build-new, #build-rename, #build-delete, #item-search, #search-clear, input[name='tmode'], #build-input, #build-import, #builds-pro-import, #build-set-live", count: 12, coverage: "node", reason: "Build CRUD, search, import, ProBuild-Import, and target mode contracts are covered by released-interactions Node tests." },
  { key: "settings-navigation", selector: "#subtab-btn-overlay, #subtab-btn-appear, #subtab-btn-app", count: 3, coverage: "automated", reason: "Redesign-2026-IA: Overlay · Appearance · App (Recommendations ist mit der automatischen Provider-Auswahl entfallen)." },
  { key: "settings-search", selector: "#settings-search, #settings-search-clear", count: 2, coverage: "node", reason: "Refined: Kartenfilter im aktiven Settings-Untertab (MutationObserver-Sync, released-interactions)." },
  { key: "motion-settings", selector: "#anim-toggle", count: 1, coverage: "node", reason: "Animationen an/aus (uiAnim_v1 → .no-anim); Terminal ist das feste Design, Paletten/Varianten sind entfernt (theme-tokens + released-interactions)." },
  { key: "layout-settings", selector: "#autoscale-toggle", count: 1, coverage: "automated", reason: "Fensterskalierung (uiAutoscale_v1 → data-autoscale + CSS zoom); preview.spec schaltet sie um und prüft Attribut, Storage-Key und zoom. Tight ist fix im Markup." },
  { key: "pet-settings", selector: "#pet-on, input[name='petfreq'], #pet-bubbles, #pet-e1, #pet-e4, #pet-e5, #pet-e6, #pet-horizon, #pet-reduce", count: 11, coverage: "automated", reason: "Ambient-Begleiter (pet.js, Handoff WP3) hängt seine Karte selbst in Settings › Appearance; preview.spec schaltet ihn aus/ein und prüft petSettings_v1 sowie den LoLPet-Modus." },
  { key: "pet-interactions", selector: "#pet-touch, [data-pet-grass]", count: 3, coverage: "automated", reason: "Nur freie lokale Trefferflächen; Gras-Auswahl, Pointer Capture und Tastatur in pet-bond.spec.js, Grafik-Layer bleibt durchklickbar." },
  { key: "overlay-settings", selector: "#build-hotkey-previous, #build-hotkey-next, #hk-cycle-prev, #hk-cycle-next, #ov-alpha, input[name='ovitem'], #ov-move, #ov-preview, select.hold-mode, select.hold-key, #consum-toggle, #item-progress-toggle, #mayhem-toggle, #timers-toggle, #skills-toggle, #itemdiff-toggle", count: 22, coverage: "node", reason: "Settings persistence, item-target preview cycling and native overlay command contracts are covered by browser/Node tests; real Win32 effects remain manual. Das alte separate Augmentpanel samt zwei Hold-Controls ist entfernt; SelectionState-Badges besitzen keinen eigenen Hold-Selektor." },
  { key: "loadscreen-settings", selector: "#ls-toggle, #ls-live-toggle, #ls-live-only-toggle, .ls-field", count: 8, coverage: "node", reason: "Overlay-Schalter, Live-Tab-Schalter (set_loadscreen_live_enabled) und Feldauswahl; Serialisierung in Storage-Tests, settings-previews.spec prüft Tastaturbedienung und Bildunterschrift." },
  { key: "loadscreen-calibration", selector: "#ls-calibration-on, #ls-calibration-scale, #ls-calibration-x, #ls-calibration-y, #ls-calibration-reset", count: 5, coverage: "node", reason: "Kalibriertes Laderaster für abweichende Fensterformate (loadingCalibration_v1); Grenzen und Fail-closed-Geometrie in shared/loadscreen Node-Tests." },
  { key: "general-settings", selector: "#ui-lang, #check-game-config, #apply-borderless, #restore-config, #rec-region", count: 5, coverage: "node", reason: "Language, region and game-config commands have deterministic Node/Rust coverage; filesystem effects remain native-only." },
  { key: "settings-backup", selector: "#settings-export, #settings-import, #settings-import-file", count: 3, coverage: "node", reason: "Export/import roundtrip and payload validation are covered by Rust storage tests; the file picker itself is native." },
  { key: "native-disclosures", selector: "#app-log-details summary, .import-box > summary, .loading-calibration > summary", count: 3, coverage: "automated", reason: "Native details summaries are keyboard-accessible. Settings log is closed by default and tested with Enter in all UI languages; import and calibration disclosures retain native semantics." },
  { key: "external-repository-link", selector: "a[href='https://github.com/ZepiGit/LoLCompanion']", count: 1, coverage: "static", reason: "External navigation is not followed by autonomous tests." },
  { key: "tier-controls", selector: ".seg-icon-btn, #tier-search", count: 10, coverage: "node", reason: "Roving tier controls and filters are covered by feature regression tests." },
  { key: "mayhem-controls", selector: "#mayhem-search, #mayhem-champ, #mayhem-champ-clear", count: 3, coverage: "node", reason: "Mayhem filtering and autocomplete contracts are covered by feature regression tests." },
  { key: "mayhem-augment-cards", selector: ".aug-card", count: 12, coverage: "automated", reason: "Augment deep-dive cards from the preloaded global ARAM pool (mock get_mayhem_tiers, 12 Einträge > Scroll-Cap 10); the deep-dive modal itself is covered by modal-controls and the interaction contract." },
  { key: "modal-controls", selector: "#close-deep-dive, #close-fullscreen-warning", count: 2, coverage: "automated" },
]);

// ── Profil v2 (OpenDesign f87cb27d) ─────────────────────────────────────────
// Der Haupt-Scan oben läuft gegen das initiale Dashboard-DOM; der Profil-Tab
// rendert erst beim Öffnen. Diese Einträge prüft profile-v2-contract.spec.js
// nach Navigation (Overview → Match-Detail → Sammlung) mit exakten Counts
// gegen die dashboard-Fixture (8 Matches, Detail für gameId 9_000_001,
// 6 Skins / 11 Katalog-Einträge, 9 Champions im Preview-Katalog).
export const profileInteractionManifest = Object.freeze({
  overview: Object.freeze([
    { key: "profile-subtabs", selector: ".profile-subtab", count: 3, coverage: "automated", reason: "Uebersicht/Champion-Pool/Sammlung — der LP-Tab ist mit dem Endstand entfallen (Contract V4)." },
    { key: "most-played-queues", selector: ".profile-segment-btn", count: 2, coverage: "automated", reason: "Solo/Duo- und Flex-Tab der Meistgespielt-Karte (roving tablist)." },
    { key: "history-filter", selector: "#history-queue, .history-sync", count: 2, coverage: "automated", reason: "Queue-Auswahl + Synchronisieren der Historie (Design-Queue-Leiste)." },
    { key: "recap-trend-champs", selector: ".recap-champ", count: 3, coverage: "node", reason: "Top-3-Recap-Kacheln öffnen Champion+Trends (released-interactions deckt die Navigation)." },
    { key: "match-rows", selector: ".match-row.expandable", count: 8, coverage: "automated", reason: "Aufklappbare Match-Zeilen der Fixture (role=button, aria-expanded)." },
    { key: "profile-search-trigger", selector: ".profile-name-search", count: 1, coverage: "automated", reason: "Name öffnet die Beschwörer-Suche (bestehendes Muster, unverändert)." },
  ]),
  matchDetail: Object.freeze([
    { key: "player-icon-toggles", selector: ".md-player-icon-btn", count: 10, coverage: "automated", reason: "Champ-Icon je Spieler klappt die pd-Runen-Leiste auf (Contract V2: Icon = Toggle)." },
    { key: "player-profile-links", selector: ".md-player-name-btn", count: 9, coverage: "automated", reason: "Name öffnet das Fremdprofil — 10 Spieler minus die eigene Du-Zeile." },
  ]),
  pool: Object.freeze([
    { key: "pool-rows", selector: ".champ-pool-row", count: 4, coverage: "automated", reason: "Champion-Pool-Zeilen (role=button, aria-expanded) — klicken/Enter klappen das Detailpanel auf; vier unterschiedliche Champions der queueübergreifend aggregierten profileStats-Fixture." },
  ]),
  collection: Object.freeze([
    { key: "collection-segments", selector: ".col-seg button", count: 6, coverage: "automated", reason: "4 Kategorien + 2 Gruppierungs-Chips (aria-pressed)." },
    { key: "collection-champ-chips", selector: ".col-champ", count: 26, coverage: "automated", reason: "Chip 'Alle' + 25 Champions des Preview-Katalogs (Tier-Top-20-Fixture, Draft- und Loading-Roster, Nautilus aus der Ability-Asset-Regression); Besitzlose gedämpft, trotzdem wählbar." },
    { key: "collection-search", selector: ".col-search", count: 1, coverage: "automated", reason: "Debouncete Suche über Skins/Champions." },
    { key: "collection-show-all", selector: ".col-switch", count: 1, coverage: "automated", reason: "Schalter 'Alle Skins anzeigen' (aria-pressed, lädt den Katalog nach)." },
    { key: "collection-previews", selector: ".col-preview", count: 6, coverage: "automated", reason: "'Splash ansehen' je besessener Skin-Karte — öffnet die Lightbox." },
  ]),
  lightbox: Object.freeze([
    { key: "collection-lightbox-close", selector: ".col-lb-close", count: 1, coverage: "automated", reason: "Schließen-Knopf der Splash-Vorschau (Fokusziel; ESC/Backdrop schließen ebenfalls)." },
  ]),
});
