// Build 201-Reparatur: Champs-Detailseite als Continuous Scroll, ProBuilds-
// Listen-Toggle, zweistufiger Mode-Selektor, Alt-Modus-Varianten + Overview-Refresh
// und variantensichere Dropdowns. Jede Spec deckt genau einen der im Plan
// (local://build-201-champs-repair-plan.md) benannten Nutzer-Bugs ab.
import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "./live-suite.fixture.js";

async function expectStableScreenshot(page, name) {
  await page.addStyleTag({ content: `
    *, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }
    img, #dev-preview-badge, [id$="-updated"] { visibility: hidden !important; }
    /* Begleiter (pet.js): Position, Tageszeit und Sternfeld sind nicht deterministisch. */
    #pet-sky, #pet-layer { display: none !important; }
  ` });
  await page.waitForTimeout(300);
  await expect(page).toHaveScreenshot(name, { animations: "disabled", fullPage: true });
}

// Live-Erkennung befüllt den Browse-Scope nicht. Die echte Suche setzt den
// gewünschten Champion genauso wie eine bewusste Nutzer-Auswahl.
async function browseChampion(page, name) {
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#rec-champ").fill(name);
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: name }).click();
  await expect(page.locator("#rec-champion-name")).toHaveText(name);
  await expect(page.locator("#rec-content")).toBeVisible();
}

async function openChampsDetail(page) {
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await browseChampion(page, "Ahri");
}

// Vier Karten mit vier Namen beweisen NOCH KEINE vier Builds: buildProfileKeys
// vergibt jedes Profil höchstens einmal, also bekämen auch vier Permutationen
// desselben Itembilds vier verschiedene Namen. Erst die Item-Mengen je Karte
// belegen echte Vielfalt — sortiert verglichen, damit eine reine
// Reihenfolge-Änderung als dasselbe Itembild zählt.
async function expectDistinctVariantItemSets(page, expected) {
  const sets = await page.locator("#rec-variants-list .build-variant").evaluateAll((cards) =>
    cards.map((card) => [...card.querySelectorAll("img.rec-item-icon")]
      .map((img) => /(\d+)\.png$/.exec(img.getAttribute("src") || "")?.[1] || img.getAttribute("alt") || "")
      .sort()
      .join(",")),
  );
  expect(sets).toHaveLength(expected);
  expect(sets.filter((set) => set.length > 0)).toHaveLength(expected);
  expect(new Set(sets).size).toBe(expected);
}

// Wartet, bis das Ziel (teilweise) im Viewport steht — scrollIntoView läuft
// ohne reduced-motion smooth, deshalb pollen statt einmal messen.
async function expectInViewport(page, selector) {
  await expect
    .poll(async () => {
      const box = await page.locator(selector).boundingBox();
      if (!box) return false;
      const viewport = page.viewportSize();
      return box.y < viewport.height && box.y + box.height > 0;
    }, { message: `${selector} not scrolled into viewport` })
    .toBe(true);
}

test("Champs-Detailseite ist eine durchgehende Seite mit Scroll-Shortcuts", async ({ page }) => {
  await openChampsDetail(page);

  // Alle Sektionen gleichzeitig sichtbar — kein exklusiver View-Gate mehr.
  for (const selector of ["#sec-runes", "#rec-spells", "#rec-variants-sec", "#rec-starter", "#rec-completed", "#rec-probuilds", "#sec-matchups"]) {
    await expect(page.locator(selector)).toBeVisible();
  }

  // Alle Koordinaten im selben Layout lesen: die asynchrone Detail-Navigation
  // verschiebt die Karten gemeinsam und darf keine gemischten Messstände liefern.
  const [runesY, probuildsY, matchupsY] = await page.evaluate(() =>
    ["sec-runes", "rec-probuilds", "sec-matchups"].map((id) =>
      document.getElementById(id).getBoundingClientRect().y),
  );
  expect(runesY).toBeLessThan(probuildsY);
  expect(probuildsY).toBeLessThan(matchupsY);

  // Jeder Nav-Button bringt sein Ziel in den Viewport.
  await page.locator("#champion-view-matchups").click();
  await expectInViewport(page, "#sec-matchups");
  await expect(page.locator("#champion-view-matchups")).toHaveAttribute("aria-current", "page");
  await page.locator("#champion-view-runes").click();
  await expectInViewport(page, "#sec-runes");
  await page.locator("#champion-view-build").click();
  await expectInViewport(page, "#champion-build-panel");

  // Nur Trends bleibt eine exklusive Ansicht (Panel-Tausch) …
  await page.locator("#champion-view-trends").click();
  await expect(page.locator("#champion-build-panel")).toBeHidden();
  await expect(page.locator("#champion-trends-panel")).toBeVisible();

  // … und Build stellt die Continuous-Seite wieder her.
  await page.locator("#champion-view-build").click();
  await expect(page.locator("#champion-build-panel")).toBeVisible();
  await expect(page.locator("#champion-trends-panel")).toBeHidden();
  await expect(page.locator("#sec-runes")).toBeVisible();
  await expect(page.locator("#sec-matchups")).toBeVisible();

  // Bewusste neue Baseline der Continuous-Seite.
  await expectStableScreenshot(page, "champs-continuous-ahri.png");
});

test("Runen-Board zeigt Primär-, Sekundär- und Stat-Auswahl vollständig und eindeutig", async ({ page }) => {
  await openChampsDetail(page);

  const board = page.locator("#rec-runes .rune-page.blitz").first();
  await expect(board.locator(".rune-board.primary .rune-option.is-selected")).toHaveCount(4);
  await expect(board.locator(".rune-board.secondary .rune-option.is-selected")).toHaveCount(2);
  await expect(board.locator(".rune-shards .rune-shard-row")).toHaveCount(3);
  await expect(board.locator(".rune-shards .rune-shard-option")).toHaveCount(9);
  await expect(board.locator(".rune-shards .rune-shard-option.is-selected")).toHaveCount(3);
  // Haken/Marker ist zusätzlich zur Farbe sichtbar (kein Color-only-State).
  await expect(board.locator(".rune-option.is-selected .rune-selected-mark")).toHaveCount(6);
  await expect(board.locator(".rune-shard-option.is-selected .rune-selected-mark")).toHaveCount(3);
});

test("Auto-Import übergibt die normalisierte 4+2+3-Runenseite an die LCU-Grenze", async ({ page }) => {
  await openChampsDetail(page);
  await page.locator("#btn-auto-import").click();

  await expect.poll(() => page.evaluate(() =>
    window.previewRuntime.invokeCalls.filter((call) => call.command === "import_runes").length
  )).toBe(1);
  const args = await page.evaluate(() =>
    window.previewRuntime.invokeCalls.find((call) => call.command === "import_runes").args
  );
  expect(args.primaryStyle).toBe(8100);
  expect(args.subStyle).toBe(8000);
  expect(args.perks).toEqual([8112, 8126, 8137, 8135, 8009, 8014, 5005, 5008, 5011]);
});

test("Data-Dragon-Manifest liefert Ability-Dateien und kein Renderer erzeugt leere src", async ({ page }) => {
  await openChampsDetail(page);
  const nautilusQ = await page.evaluate(() =>
    LolData.abilityIconUrl(LolData.champs[111], "Q")
  );
  expect(nautilusQ).toMatch(/\/img\/spell\/NautilusAnchorDrag\.png$/);
  await expect(page.locator("#rec-content img[src='']")).toHaveCount(0);
});

test("Nautilus Skill-Order lädt alle vier manifestierten Ability-Icons", async ({ page }) => {
  await page.goto("/?preview=champ-select-nautilus");
  await expect(page.locator("#champ")).toHaveText("Nautilus");
  await expect(page.locator("#draft-trinket-advice .draft-trinket-name")).toBeVisible();
  await expect(page.locator("#draft-ward-tips .draft-ward-tip")).toHaveCount(3);
  await browseChampion(page, "Nautilus");
  await expect(page.locator("#rec-skills .loadout-skill-grid .g-head:not(.champ)")).toHaveCount(4);

  const files = await page.locator("#rec-skills .loadout-skill-grid .g-head:not(.champ)").evaluateAll((images) =>
    images.map((image) => ({ file: new URL(image.src).pathname.split("/").pop(), width: image.naturalWidth }))
  );
  expect(files).toEqual([
    { file: "NautilusAnchorDrag.png", width: 1 },
    { file: "NautilusPiercingGaze.png", width: 1 },
    { file: "NautilusSplashZone.png", width: 1 },
    { file: "NautilusGrandLine.png", width: 1 },
  ]);
});

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`Terminal-Layout hält Runen und Items bei ${viewport.width}px räumlich getrennt`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openChampsDetail(page);

    const geometry = await page.evaluate(() => {
      const visible = (node) => node instanceof HTMLElement && node.offsetParent !== null;
      const runes = [...document.querySelectorAll("#rec-runes .rune-board img, #rec-runes .rune-shards img")].filter(visible);
      const items = [...document.querySelectorAll("#rec-variants-list .rec-item-icon, #rec-starter .rec-item-icon, #rec-completed .rec-item-icon")].filter(visible);
      const intersections = [];
      for (const rune of runes) {
        const a = rune.getBoundingClientRect();
        for (const item of items) {
          const b = item.getBoundingClientRect();
          const width = Math.min(a.right, b.right) - Math.max(a.left, b.left);
          const height = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
          if (width > 2 && height > 2) intersections.push({ width, height });
        }
      }
      const sections = [
        document.querySelector("#sec-runes"),
        document.querySelector("#rec-spells")?.closest(".rec-section"),
        document.querySelector("#rec-variants-sec"),
        document.querySelector("#rec-starter")?.closest(".rec-section"),
        document.querySelector("#rec-completed")?.closest(".rec-section"),
        document.querySelector("#rec-skills")?.closest(".rec-section"),
      ].filter(visible);
      const sectionIntersections = [];
      sections.forEach((section, index) => {
        const a = section.getBoundingClientRect();
        for (const other of sections.slice(index + 1)) {
          const b = other.getBoundingClientRect();
          const width = Math.min(a.right, b.right) - Math.max(a.left, b.left);
          const height = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
          if (width > 2 && height > 2) sectionIntersections.push({ width, height });
        }
      });
      // Jedes Item-Icon bleibt innerhalb seiner eigenen Sektion.
      const escapedItems = items.filter((item) => {
        const section = item.closest(".rec-section")?.getBoundingClientRect();
        if (!section) return true;
        const box = item.getBoundingClientRect();
        return box.left < section.left - 1 || box.right > section.right + 1
          || box.top < section.top - 1 || box.bottom > section.bottom + 1;
      }).length;
      const right = document.querySelector(".champs-right");
      return {
        intersections,
        sectionIntersections,
        escapedItems,
        overflow: right.scrollWidth > right.clientWidth + 2,
      };
    });
    expect(geometry.intersections).toEqual([]);
    expect(geometry.sectionIntersections).toEqual([]);
    expect(geometry.escapedItems).toBe(0);
    expect(geometry.overflow).toBe(false);
  });
}

test("ProBuilds zeigen 6 Zeilen und expandieren per Toggle auf alle 15", async ({ page }) => {
  await openChampsDetail(page);

  const rows = page.locator("#rec-probuilds .pb-row:visible");
  const toggle = page.locator("#rec-probuilds-toggle");
  await expect(rows).toHaveCount(6);
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");

  await toggle.click();
  await expect(rows).toHaveCount(15);
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#rec-probuilds")).toHaveClass(/is-expanded/);
  const scroll = await page.locator("#rec-probuilds").evaluate((node) => ({
    overflowY: getComputedStyle(node).overflowY,
    scrollable: node.scrollHeight > node.clientHeight,
  }));
  expect(scroll.overflowY).toBe("auto");
  expect(scroll.scrollable).toBe(true);

  // Collapse: zurück auf 6, Scrollposition zurückgesetzt.
  await page.locator("#rec-probuilds").evaluate((node) => { node.scrollTop = 120; });
  await toggle.click();
  await expect(rows).toHaveCount(6);
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  expect(await page.locator("#rec-probuilds").evaluate((node) => node.scrollTop)).toBe(0);
});

test("Runen-Tabs zeigen auch ohne Statistik genau eine Seite", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await expect.poll(() => page.evaluate(() => typeof window.renderRunesInto)).toBe("function");

  const state = await page.evaluate(() => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    window.renderRunesInto(container, {
      runePages: [
        { runes: [], secondary: [], shards: [] },
        { runes: [], secondary: [], shards: [] },
      ],
    });
    return {
      pages: container.querySelectorAll(".rune-page.blitz").length,
      visiblePages: container.querySelectorAll(".rune-page.blitz:not([hidden])").length,
      tabs: container.querySelectorAll(".rune-combos .loadout-keychip").length,
    };
  });

  expect(state).toEqual({ pages: 1, visiblePages: 1, tabs: 2 });
});

test("Mode-Selektor: Rift + Obergruppe, Untermodi erst nach Auswahl", async ({ page }) => {
  await page.goto("/?preview=dashboard");
  await expect.poll(() => page.evaluate(() => typeof window.onAppModeChange)).toBe("function");
  await page.locator('.tab[data-tab="recs"]').click();

  // Initial: nur Rift + Obergruppe sichtbar, die drei Untermodi hidden.
  await expect(page.locator('.mode-btn[data-mode="rift"]')).toBeVisible();
  await expect(page.locator("#mode-alt-toggle")).toBeVisible();
  for (const mode of ["aram", "mayhem", "arena"]) {
    await expect(page.locator(`.mode-btn[data-mode="${mode}"]`)).toBeHidden();
  }

  // Obergruppe wählt ARAM und öffnet die Gruppe.
  await page.locator("#mode-alt-toggle").click();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "aram");
  await expect(page.locator("#mode-alt-options")).toBeVisible();
  await expect(page.locator("#mode-alt-toggle")).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#champion-view-matchups")).toBeHidden();
  await expect(page.locator("#sec-matchups")).toBeHidden();
  await expect(page.locator('.rec-section[data-elem="probuilds"]')).toBeHidden();
  await expect(page.locator("#rec-probuilds")).toBeEmpty();

  // Mayhem: Gruppe bleibt offen, Overview wechselt auf den Augment-Hub.
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "mayhem");
  await expect(page.locator("#mode-alt-options")).toBeVisible();
  await expect(page.locator("#ov-mayhem-host")).toBeVisible();

  // Rift schließt die Gruppe, Tier-Liste kehrt zurück.
  await page.locator('.mode-btn[data-mode="rift"]').click();
  await expect(page.locator("#mode-alt-options")).toBeHidden();
  await expect(page.locator("#ov-tiers-host")).toBeVisible();
});

test("Belegte Build-Varianten bleiben klickbar; Mayhem-Teildaten erfinden keine Builds", async ({ page }) => {
  await openChampsDetail(page);

  // Rift: Runen-Board UND Varianten (Mock: zwei Core-Zeilen); die erste ist gewählt.
  await expect(page.locator("#rec-runes .rune-page").first()).toBeVisible();
  const variants = page.locator("#rec-variants-list .build-variant");
  await expect(variants).toHaveCount(2);
  await expectDistinctVariantItemSets(page, 2);
  await expect(variants.first()).toHaveAttribute("aria-pressed", "true");
  await expect(variants.nth(1)).toHaveAttribute("aria-pressed", "false");

  // Klick wählt eine andere Variante — genau eine ist gedrückt.
  await variants.nth(1).click();
  await expect(variants.nth(1)).toHaveAttribute("aria-pressed", "true");
  await expect(variants.first()).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator('#rec-variants-list .build-variant[aria-pressed="true"]')).toHaveCount(1);

  // Nutzerentscheid 2026-09-01: ARAM zeigt keine Runensektion, die Varianten bleiben.
  await page.locator("#mode-alt-toggle").click();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "aram");
  await expect(page.locator("#sec-runes")).toBeHidden();
  await expect(variants).toHaveCount(4);
  await expect(page.locator("#rec-variants-list .build-variant-name")).toHaveText(["Build 1", "Build 2", "Build 3", "Build 4"]);
  await expectDistinctVariantItemSets(page, 4);
  await expect(page.locator("#rec-variants-list .arrow")).not.toHaveCount(0);
  await expect(page.locator("#champion-view-matchups")).toBeHidden();
  await expect(page.locator('.rec-section[data-elem="probuilds"]')).toBeHidden();
  await expect(page.locator("#champion-view-runes")).toHaveText("Variants");
  await expect(page.locator("#champion-view-runes")).toHaveAttribute("aria-controls", "rec-variants-sec");
  await expect(page.locator(".tier-list-meta")).toContainText("ARAM");
  // Der gebrowste ARAM-Modus verändert nicht die erkannte Rift-Partie.
  await page.locator('.tab[data-tab="live"]').click();
  await expect(page.locator("#live-runes-card")).toBeVisible();
  await page.locator('.tab[data-tab="recs"]').click();

  // Mayhem liefert hier nur Item-Tiers: kein Classic-Fallback und keine
  // erfundene Build-Reihenfolge, während die belegte Teilsektion nutzbar bleibt.
  // Strukturell quellenlose Sektionen werden versteckt (Nutzerbefund
  // 2026-09-24/25) statt „No Data Yet“-Karten zu malen; die Herkunft bleibt
  // im aufklappbaren „Data status“.
  await page.locator('.mode-btn[data-mode="mayhem"]').click();
  await expect(variants).toHaveCount(0);
  await expect(page.locator("#sec-runes")).toBeHidden();
  for (const elem of ["variants", "starter", "spells", "skills"]) {
    await expect(page.locator(`.rec-section[data-elem="${elem}"]`)).toBeHidden();
  }
  for (const selector of ["#rec-variants-list", "#rec-starter", "#rec-spells", "#rec-skills"]) {
    await expect(page.locator(selector)).toBeEmpty();
  }
  // Published Item Tiers behalten Tier-Sortierung und denselben Scroll-Port.
  await expect(page.locator("#rec-completed .rec-item-tiers-scroll")).toBeVisible();
  await expect(page.locator("#rec-completed .rec-item-tier-heading .tier-badge")).toHaveText(["S", "B"]);
  await expect(page.locator("#rec-completed .rec-item-tier-group .item-line")).toHaveCount(2);
  await expect(page.locator('#rec-completed img[src$="/3089.png"]')).toHaveCount(1);
  await expect(page.locator('#rec-completed img[src$="/3031.png"]')).toHaveCount(1);
  await expect(page.locator("#rec-completed .settings-hint")).toContainText("not purchase frequency or a build order");
  await expect(page.locator("#rec-completed .arrow")).toHaveCount(0);
  await expect(page.locator("#rec-act-save")).toBeHidden();
  await expect(page.locator("#rec-adopt")).toBeHidden();
  await page.locator('.mode-btn[data-mode="arena"]').click();
  await expect(variants).toHaveCount(4);
  await expect(page.locator("#rec-variants-list .build-variant-name")).toHaveText(["Build 1", "Build 2", "Build 3", "Build 4"]);
  await expectDistinctVariantItemSets(page, 4);
  await expect(page.locator("#rec-variants-list .arrow")).not.toHaveCount(0);
  // Arena: Prismatic-Items laufen in der Completed-Sektion mit (Fixture 447100).
  await expect(page.locator('#rec-completed img[src*="447100"]')).toHaveCount(1);
});

// Layout-Gates der neuen Oberflächen in beiden verbindlichen Fenstergrößen
// (AGENTS.md: Untergrenze 1080×720, OP.GG-Referenz 1568×1029).
for (const viewport of [
  { name: "minimum", width: 1080, height: 720 },
  { name: "native", width: 1568, height: 1029 },
]) {
  test(`Continuous-Seite, Modusgruppe und App-Settings ohne Overflow (${viewport.name})`, async ({ page }) => {
    await page.setViewportSize({ width: viewport.width, height: viewport.height });
    await openChampsDetail(page);
    await page.locator("#mode-alt-toggle").click();
    await expect(page.locator("#mode-alt-options")).toBeVisible();
    await page.locator('.tab[data-tab="settings"]').click();
    await page.locator("#subtab-btn-app").click();
    await expect(page.locator("#rec-region")).toBeVisible();

    const layout = await page.evaluate(() => ({
      document: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
      body: [document.body.scrollWidth, document.body.clientWidth],
    }));
    expect(layout.document[0], "document overflow").toBeLessThanOrEqual(layout.document[1]);
    expect(layout.body[0], "body overflow").toBeLessThanOrEqual(layout.body[1]);

  });
}

test("Champs-Continuous-Seite bleibt frei von WCAG-Verstößen", async ({ page }) => {
  await openChampsDetail(page);
  // Auf das Champs-Panel gescoped: der verlassene Live-Tab bleibt während
  // seiner display-Transition (allow-discrete) kurz im Renderbaum und würde
  // sonst mitgescannt.
  const results = await new AxeBuilder({ page })
    .include("#tab-recs")
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
});

test("Live-Board bleibt frei von WCAG-Verstößen", async ({ page }) => {
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(page.locator("#tab-live")).toBeVisible();
  const results = await new AxeBuilder({ page })
    .include("#tab-live")
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
});

// Phase 5: Erststart-Onboarding — Overlay mit Sprache/Region, Fokus
// gefangen, Escape und beide Knöpfe setzen onboarded_v1 und schließen endgültig.
test("Erststart-Onboarding erscheint einmalig und merkt sich den Abschluss", async ({ page }) => {
  await page.goto("/?preview=onboarding");
  const overlay = page.locator("#onboarding-overlay");
  await expect(overlay).toBeVisible();
  await expect(overlay).toHaveAttribute("aria-modal", "true");

  // Zwei Entscheidungen: Sprache und Region — Terminal ist das feste Design.
  await expect(page.locator("#onboarding-lang")).toBeVisible();
  await expect(page.locator(".onboarding-theme")).toHaveCount(0);
  await expect(page.locator("#onboarding-region")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "terminal");

  // Region-Auswahl landet im Storage und in der Settings-Auswahl.
  await page.locator("#onboarding-region").selectOption("EUW");
  await expect(page.locator("#rec-region")).toHaveValue("EUW");

  // Abschluss setzt den Key; das Overlay verschwindet dauerhaft.
  await page.locator("#onboarding-done").click();
  await expect(overlay).toHaveCount(0);
  const stored = await page.evaluate(() => AppStorage.getItem("onboarded_v1"));
  expect(stored).toBe("1");

  // Alle anderen Szenarien zeigen es nie.
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#onboarding-overlay")).toHaveCount(0);
});

// Phase 4: Vor dem eigenen Pick zeigt der Live-Tab den Pick-Advisor mit
// gereihten Vorschlägen; Klick auf eine Zeile lädt den Champion und wechselt
// in die Champions-Ansicht. Nach dem Pick verschwindet der Advisor.
test("Pick-Advisor erscheint vor dem eigenen Pick und lädt den Klick-Champion", async ({ page }) => {
  await page.goto("/?preview=champ-select-prepick");
  const advisor = page.locator("#sec-pick-advisor");
  await expect(advisor).toBeVisible();

  // Drei Fixture-Vorschläge, absteigend — Ahri führt mit vollem Balken.
  const rows = page.locator(".pick-advisor-row");
  await expect(rows).toHaveCount(3);
  await expect(rows.first().locator(".pick-advisor-name")).toHaveText("Ahri");
  const firstFill = await rows.first().locator(".pick-advisor-fill").evaluate((el) => el.style.width);
  expect(firstFill).toBe("100%");
  // Heuristik-Chips: FAVORED (Zeile 1) und UNFAVORED (Zeile 3).
  await expect(rows.first().locator(".state-chip")).toHaveText(/Favored|Im Vorteil/);

  // Klick übernimmt den Vorschlag: Champions-Tab aktiv, Ahri geladen.
  await rows.first().click();
  await expect(page.locator("#tab-recs")).toBeVisible();
  await expect(page.locator("#rec-champ")).toHaveValue("Ahri");

  // Nach eigenem Pick (Ahri-Szenario) ist der Advisor versteckt.
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(page.locator("#sec-pick-advisor")).toBeHidden();
});

// P1-Slice 1: Das Draft-Board ist DIE Champ-Select-Fläche im Live-Tab. Vor dem
// Pick trägt es Gegner-Leiste + Advisor, nach dem Pick die Lane-Zeile mit
// op.gg-Winrate und Heuristik-Verdikt; Draft-Analyse und Lobby-Scout existieren
// nirgends sonst mehr (kein zweiter Informationsort im Champions-Tab).
test("Draft-Board verdichtet Champ Select auf eine Fläche im Live-Tab", async ({ page }) => {
  await page.goto("/?preview=champ-select-prepick");
  const board = page.locator("#live-draft");
  await expect(board).toBeVisible();
  await expect(page.locator("#sec-pick-advisor")).toBeVisible();
  // Vor dem Pick: beide bekannten Gegner als Kontext, ohne Winrate (kein
  // eigener Pick → nichts erfinden), keine Lane-Zeile, kein „Keine Partie".
  await expect(page.locator("#draft-enemies .draft-enemy")).toHaveCount(2);
  await expect(page.locator("#draft-enemies .draft-wr")).toHaveCount(0);
  await expect(page.locator("#draft-lane")).toBeHidden();
  await expect(page.locator("#live-empty")).toBeHidden();

  // Nach dem Pick: Lane-Zeile „Ahri vs Yasuo" mit Winrate + Spielen aus der
  // op.gg-Antwort und dem Heuristik-Verdikt aus draft_intel; die Gegner-Leiste
  // schweigt, weil sie nur die Lane-Zeile wiederholen würde.
  await page.goto("/?preview=champ-select-ahri");
  await expect(page.locator("#champ")).toHaveText("Ahri");
  await expect(board).toBeVisible();
  await expect(page.locator("#sec-pick-advisor")).toBeHidden();
  const lane = page.locator("#draft-lane");
  await expect(lane).toBeVisible();
  await expect(lane.locator(".draft-lane-side")).toHaveCount(2);
  await expect(lane.locator(".draft-lane-side.opp .draft-lane-name")).toHaveText("Yasuo");
  await expect(lane.locator(".draft-lane-side.opp .draft-wr-pct")).toHaveText("53.6%");
  await expect(lane.locator(".draft-lane-side.opp .draft-wr-games")).toContainText("6,280");
  await expect(lane.locator(".draft-lane-side.opp .verdict-chip")).toHaveText(/Favored|Im Vorteil/);
  await expect(page.locator("#draft-enemies-wrap")).toBeHidden();
  await expect(page.locator("#draft-board-tag")).toHaveText("Mid · Emerald+");
  // Team-Comp (Warnung aus dem Backend + Trait-Vergleich), Trinket und der
  // 18-Level-Plan sitzen im selben Board — und das Live-Board (Runen) darunter.
  await expect(page.locator("#draft-comp-warnings .comp-warning")).toHaveCount(1);
  await expect(page.locator("#draft-traits .draft-trait-cell")).toHaveCount(5);
  await expect(page.locator("#draft-trinket")).toBeVisible();
  await expect(page.locator("#draft-trinket-advice .draft-trinket-name")).toBeVisible();
  await expect(page.locator("#draft-ward-tips .draft-ward-tip")).toHaveCount(3);
  await expect(page.locator(".draft-plan-cell")).toHaveCount(18);
  await expect(page.locator("#live-runes-card")).toBeVisible();
  const boardBottom = await board.evaluate((el) => el.getBoundingClientRect().bottom);
  const runesTop = await page.locator("#live-runes-card").evaluate((el) => el.getBoundingClientRect().top);
  expect(runesTop).toBeGreaterThanOrEqual(boardBottom);
  // Kein zweiter Informationsort: der Champions-Tab kennt weder Draft-Analyse
  // noch Lobby-Scout noch „Deine Gegner" mehr.
  await expect(page.locator("#tab-recs #sec-draft-intel, #tab-recs #sec-lobby-scout, #tab-recs #col-enemies")).toHaveCount(0);
});

// Bot-Duo + Lobby-Scout: die Lane-Zeile zeigt beide Bot-Gegner; Lulus Winrate
// steht in der Fixture NUR in der vollen Lane-Liste (matchups) — genau der
// Fall, der vorher an der Top/Bottom-8-Kappung scheiterte. Der Scout rendert
// den Fixture-Mitspieler mit Rang · Winrate und Top-Mastery (i18n, kein
// Rohtext).
test("Draft-Board zeigt Bot-Duo mit Winrate aus der vollen Lane-Liste und den Lobby-Scout", async ({ page }) => {
  await page.goto("/?preview=champ-select-jinx");
  await expect(page.locator("#champ")).toHaveText("Jinx");
  const opp = page.locator("#draft-lane .draft-lane-side.opp");
  await expect(opp).toHaveCount(2);
  await expect(opp.nth(0).locator(".draft-lane-name")).toHaveText("Caitlyn");
  await expect(opp.nth(0).locator(".draft-wr-pct")).toHaveText("46.8%");
  await expect(opp.nth(0).locator(".verdict-chip")).toHaveText(/Unfavored|Im Nachteil/);
  await expect(opp.nth(1).locator(".draft-lane-name")).toHaveText("Lulu");
  await expect(opp.nth(1).locator(".draft-wr-pct")).toHaveText("50.3%");
  await expect(page.locator("#draft-board-tag")).toHaveText("ADC · Emerald+");
  await expect(page.locator("#draft-trinket-advice .draft-trinket-name")).toBeVisible();
  await expect(page.locator("#draft-ward-tips .draft-ward-tip")).toHaveCount(3);

  const scout = page.locator("#sec-lobby-scout .scout-row");
  await expect(scout).toHaveCount(1);
  await expect(scout.locator(".scout-name")).toHaveText("Thresh");
  await expect(scout.locator(".scout-stat")).toHaveText("GOLD II · 55.0%");
  await expect(scout.locator(".scout-mastery")).toContainText("Thresh");
  await expect(scout.locator(".scout-mastery")).toContainText("7");
});

// Phasengebunden: läuft ein Spiel, verschwindet das Draft-Board und das
// Live-Board (Next buy) übernimmt; ohne Champ Select bleibt es aus.
test("Draft-Board bleibt außerhalb des Champ Selects unsichtbar", async ({ page }) => {
  await page.goto("/?preview=ingame-mid");
  await expect(page.locator("#live-card")).toBeVisible();
  await expect(page.locator("#live-draft")).toBeHidden();
  await page.goto("/?preview=dashboard");
  await expect(page.locator("#live-empty")).toBeVisible();
  await expect(page.locator("#live-draft")).toBeHidden();
});

// Die Live-Karte zeigt genau die drei beobachteten SelectionState-Karten,
// nicht eine zusätzlich erfundene globale/Champion-Angebotsliste.
test("ARAM-Mayhem Live-Card zeigt beobachtete Karten und geschlossene Quellenherkunft", async ({ page }) => {
  await page.goto("/?preview=ingame-aram-mayhem");
  await expect(page.locator("#live-mayhem")).toBeVisible();
  const rows = page.locator("#live-mayhem-list .maug-row");
  await expect(rows).toHaveCount(3);
  await expect(rows.locator(".maug-name")).toHaveText([
    "Preview first augment", "Preview second augment", "Preview third augment",
  ]);
  await expect(rows.locator(".tier-badge")).toHaveText(["S", "B", "A"]);
  await expect(rows.locator("button")).toHaveCount(0);
  const provenance = page.locator("#live-mayhem-list .data-provenance");
  await expect(provenance).not.toHaveAttribute("open", "");
  await provenance.locator("summary").click();
  await expect(provenance).toHaveAttribute("open", "");
  await expect(provenance).toContainText("blitz.gg");
  await expect(provenance).toContainText("16.20");
  const scopes = await page.evaluate(() => ({
    champion: I18N.t("overlay.augments.championTierShort"),
    mode: I18N.t("overlay.augments.modeTierShort"),
  }));
  await expect(provenance).toContainText(scopes.champion);
  await expect(rows.nth(1)).toContainText(scopes.mode);
  await expect(provenance).toContainText(/Base tier|Basis-Tier|Tier base|기본 티어/);
});

for (const viewport of [{ width: 1080, height: 720 }, { width: 1568, height: 1029 }]) {
  test(`Mayhem item tiers form compact wrapping icon rows at ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await openChampsDetail(page);
    await page.locator("#mode-alt-toggle").click();
    await page.locator('.mode-btn[data-mode="mayhem"]').click();
    const tiers = page.locator("#rec-completed .rec-item-tiers-scroll");
    await expect(tiers).toBeVisible();
    await page.evaluate(() => {
      const items = Object.entries(LolData.items).filter(([id, item]) =>
        item.final && !item.consumable && item.gold >= 2000 && LolData.itemAllowed(Number(id), lastRec.context, "recommendation")).slice(0, 15);
      const itemRecommendations = items.map(([id], index) => ({
        id: Number(id), tier: ["S", "A", "B", "C", "D"][index % 5], metric: "provider-tier", source: "preview-fixture",
      }));
      renderRecommendations({ ...lastRec, itemRecommendations }, lastRecChampObj);
    });
    await tiers.scrollIntoViewIfNeeded();
    await expect(tiers.locator(".rec-item-tier-heading .tier-badge")).toHaveText(["S", "A", "B", "C", "D"]);
    await expect(tiers.locator(".item-line")).toHaveCount(15);
    const geometry = await tiers.evaluate(port => {
      const failures = [];
      for (const group of port.querySelectorAll(".rec-item-tier-group")) {
        const label = group.querySelector(".rec-item-tier-heading").getBoundingClientRect();
        const icons = [...group.querySelectorAll(".item-line")].map(item => item.getBoundingClientRect());
        if (icons.some(icon => icon.left < label.right || Math.abs(icon.top - icons[0].top) > 1)) failures.push("tier icons are not on one row beside label");
      }
      return { failures, height: port.clientHeight, content: port.scrollHeight, overflow: port.scrollWidth > port.clientWidth + 1 };
    });
    expect(geometry.failures).toEqual([]);
    expect(geometry.height).toBe(geometry.content);
    expect(geometry.height).toBeLessThan(380);
    expect(geometry.overflow).toBe(false);

    const item = tiers.locator(".item-line").first();
    await tiers.focus();
    await page.keyboard.press("Tab");
    await expect(item).toBeFocused();
    expect(await item.getAttribute("title")).toMatch(/.+ · Tier S · \d+/);
    await expect(item).toHaveAttribute("aria-label", await item.getAttribute("title"));
    expect(await item.evaluate(node => getComputedStyle(node).outlineStyle)).not.toBe("none");
    await page.keyboard.press("Tab");
    await expect(tiers.locator(".item-line").nth(1)).toBeFocused();
    await page.waitForFunction(() => !document.getElementById("app-loading-screen"));
    const accessibility = await new AxeBuilder({ page }).include("#rec-completed")
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
    expect(accessibility.violations).toEqual([]);

    // A narrower card wraps icons locally, never stretching the page.
    await tiers.evaluate(port => { port.style.width = "160px"; });
    const wrapped = await tiers.locator(".rec-item-tier-items").first().evaluate(row => ({
      tops: [...row.children].map(item => item.getBoundingClientRect().top),
      overflow: row.scrollWidth > row.clientWidth + 1,
    }));
    expect(new Set(wrapped.tops).size).toBeGreaterThan(1);
    expect(wrapped.overflow).toBe(false);
  });
}
