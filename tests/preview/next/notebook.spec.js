import { bootedApp, expect, test } from "../live-suite.fixture.js";

// The champion notebook (champs/detail/notes.rs) and its draft summary
// (live/draft/note_summary.rs) against the preview mock: edit/save/display
// on the champion page persists championNotes_v1 through the write queue,
// and the same document renders as the read-only summary in the draft
// board of the champ-select-ahri scenario (own Ahri, enemy Yasuo 157).

async function openAhri(page) {
  await bootedApp(page, "champ-select-ahri&pet=off");
  await page.locator('.tab[data-tab="recs"]').click();
  await page.locator("#champs-view-details").click();
  await page.locator("#rec-champ").fill("Ahri");
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: "Ahri" }).first().click();
  await expect(page.locator("#rec-content")).toBeVisible();
  await expect(page.locator("#champion-notes")).toBeVisible();
}

const storedNotes = (page) =>
  page.evaluate(async () => (await window.__TAURI__.core.invoke("storage_initialize", {}))["championNotes_v1"] ?? null);

// Picks a champion through the search box the way openAhri does, for the
// switch-retention case.
async function pickChampion(page, name) {
  await page.locator("#rec-champ").fill(name);
  await page.locator("#rec-champ-ac .champ-ac-opt").filter({ hasText: name }).first().click();
  await expect(page.locator("#champion-notes")).toBeVisible();
  await expect(page.locator("#rec-champion-head")).toContainText(name);
}

// Makes the mock refuse championNotes_v1 writes until the flag drops, the
// way a rolled-back queue write refuses them (see pet-bond-store.spec.js).
async function refuseNoteWrites(page) {
  await page.evaluate(() => {
    window.__refuseNotes = true;
    const core = window.__TAURI__.core;
    const original = core.invoke.bind(core);
    core.invoke = async (command, args) => {
      if (command === "storage_set" && args?.key === "championNotes_v1" && window.__refuseNotes) throw new Error("refused");
      return original(command, args);
    };
  });
}

const REFUSED = { type: "console.error", message: "storage write storage_set failed: refused" };

test("the notebook editor saves general and matchup texts and displays them", async ({ page }) => {
  await openAhri(page);
  await expect(page.locator("#note-new")).toBeVisible();

  await page.locator("#note-new").click();
  await page.locator("#note-build").fill("Preview build: Luden's into Horizon Focus");
  await page.locator("#note-strategy").fill("Preview strategy: trade on charm windows");
  await page.locator("#note-save").click();

  const notes = page.locator("#champion-notes");
  await expect(notes.locator(".notes-text").filter({ hasText: "Preview build: Luden's into Horizon Focus" })).toBeVisible();
  await expect(notes.locator(".notes-text").filter({ hasText: "Preview strategy: trade on charm windows" })).toBeVisible();
  await expect.poll(() => storedNotes(page)).toContain("Preview build: Luden's into Horizon Focus");

  // A matchup note against Yasuo (157) lands beside the general texts.
  await page.locator("#note-matchup-new").click();
  await page.locator("#note-enemy-select").selectOption("157");
  await page.locator("#note-matchup-text").fill("Respect the wind wall at level 6");
  await page.locator("#note-matchup-save").click();
  await expect(notes.locator(".notes-matchup .notes-text").filter({ hasText: "Respect the wind wall" })).toBeVisible();

  // Editing the general draft replaces the displayed build text.
  await page.locator("#note-edit").click();
  await page.locator("#note-build").fill("Preview build: Stormsurge into Shadow Flame");
  await page.locator("#note-save").click();
  await expect(notes.locator(".notes-text").filter({ hasText: "Preview build: Stormsurge into Shadow Flame" })).toBeVisible();
  await expect.poll(() => storedNotes(page)).toContain("Preview build: Stormsurge into Shadow Flame");
});

// A rolled-back write must not close the form or lose the draft: the
// stored text stands beside the localized error, and a retry after the
// refusal saves the same draft.
test("a refused notebook write keeps the draft beside the stored note and a retry saves it", async ({ page, runtimeFailures }) => {
  await openAhri(page);
  const notes = page.locator("#champion-notes");

  await page.locator("#note-new").click();
  await page.locator("#note-build").fill("Stored build line");
  await page.locator("#note-save").click();
  await expect(notes.locator(".notes-text").filter({ hasText: "Stored build line" })).toBeVisible();
  await expect.poll(() => storedNotes(page)).toContain("Stored build line");

  await refuseNoteWrites(page);
  await page.locator("#note-edit").click();
  await page.locator("#note-build").fill("Draft that must survive");
  await runtimeFailures.expect(REFUSED, async () => {
    await page.locator("#note-save").click();
  });

  // The form stays open with the draft, the stored text stands beside the
  // error, and nothing of the draft reached the store.
  await expect(page.locator("#note-build")).toBeVisible();
  await expect(page.locator("#note-build")).toHaveValue("Draft that must survive");
  await expect(notes.locator(".notes-error").filter({ hasText: "could not be saved" })).toBeVisible();
  await expect(notes.locator(".notes-text").filter({ hasText: "Stored build line" })).toBeVisible();
  expect(await storedNotes(page)).not.toContain("Draft that must survive");

  await page.evaluate(() => { window.__refuseNotes = false; });
  await page.locator("#note-save").click();
  await expect(page.locator("#note-build")).toBeHidden();
  await expect(notes.locator(".notes-text").filter({ hasText: "Draft that must survive" })).toBeVisible();
  await expect.poll(() => storedNotes(page)).toContain("Draft that must survive");
});

// Drafts belong to their champion: switching away and back restores the
// general draft at the next opening and reopens the matchup form with its
// enemy and text.
test("switching champions keeps the general and matchup drafts", async ({ page }) => {
  await openAhri(page);

  await page.locator("#note-new").click();
  await page.locator("#note-build").fill("Ahri draft build");
  await pickChampion(page, "Garen");
  await expect(page.locator("#note-build")).toBeHidden();
  await pickChampion(page, "Ahri");
  await page.locator("#note-new").click();
  await expect(page.locator("#note-build")).toHaveValue("Ahri draft build");
  await page.locator("#note-cancel").click();

  await page.locator("#note-matchup-new").click();
  await page.locator("#note-enemy-select").selectOption("157");
  await page.locator("#note-matchup-text").fill("Ahri matchup draft");
  await pickChampion(page, "Garen");
  await expect(page.locator("#note-matchup-text")).toBeHidden();
  await pickChampion(page, "Ahri");
  await expect(page.locator("#note-matchup-text")).toBeVisible();
  await expect(page.locator("#note-matchup-text")).toHaveValue("Ahri matchup draft");
  await expect(page.locator("#note-enemy-select")).toHaveValue("157");
});

// Cancel is the explicit discard — for the general draft, a fresh matchup
// and an edited one — and deletes remove their note only after the
// confirmation step.
test("cancel discards drafts and confirmed deletes remove the notes", async ({ page }) => {
  await openAhri(page);
  const notes = page.locator("#champion-notes");

  await page.locator("#note-new").click();
  await page.locator("#note-build").fill("Keep this build");
  await page.locator("#note-save").click();
  await expect(notes.locator(".notes-text").filter({ hasText: "Keep this build" })).toBeVisible();

  await page.locator("#note-edit").click();
  await page.locator("#note-build").fill("Discard this edit");
  await page.locator("#note-cancel").click();
  await expect(page.locator("#note-build")).toBeHidden();
  await expect(notes.locator(".notes-text").filter({ hasText: "Keep this build" })).toBeVisible();
  await expect(notes.locator(".notes-text").filter({ hasText: "Discard this edit" })).toHaveCount(0);
  await page.locator("#note-edit").click();
  await expect(page.locator("#note-build")).toHaveValue("Keep this build");
  await page.locator("#note-cancel").click();

  await page.locator("#note-matchup-new").click();
  await page.locator("#note-matchup-text").fill("Temp matchup");
  await page.locator("#note-matchup-cancel").click();
  await expect(page.locator("#note-matchup-text")).toBeHidden();
  await page.locator("#note-matchup-new").click();
  await expect(page.locator("#note-matchup-text")).toHaveValue("");
  await page.locator("#note-matchup-cancel").click();

  await page.locator("#note-matchup-new").click();
  await page.locator("#note-enemy-select").selectOption("157");
  await page.locator("#note-matchup-text").fill("Delete this matchup");
  await page.locator("#note-matchup-save").click();
  const row = notes.locator(".notes-matchup").filter({ hasText: "Delete this matchup" });
  await expect(row).toBeVisible();
  await row.locator(".btn-row button").filter({ hasText: "Delete" }).click();
  await row.locator(".btn-row button").filter({ hasText: "Delete" }).click();
  await expect(row).toBeHidden();

  await page.locator("#note-delete").click();
  await expect(page.locator("#note-delete-confirm")).toBeVisible();
  await page.locator("#note-delete-confirm").click();
  await expect(page.locator("#note-new")).toBeVisible();
  await expect.poll(async () => (await storedNotes(page)) ?? "").not.toContain("Keep this build");
});

// The rail's digit shortcuts are for the shell, never for a textarea the
// user is writing in.
test("digits typed into a notebook textarea do not switch rail tabs", async ({ page }) => {
  await openAhri(page);
  await page.locator("#note-new").click();
  await page.locator("#note-build").click();
  await page.keyboard.type("123456");
  await expect(page.locator("#note-build")).toHaveValue("123456");
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
});

test("the draft board summarises the stored note and jumps into the editor", async ({ page }) => {
  // Seed the notebook document before boot, the way storage_initialize
  // would hand it to the app on a real install.
  await page.addInitScript(() => {
    let installed;
    Object.defineProperty(window, "__TAURI__", {
      configurable: true,
      get: () => installed,
      set(value) {
        const invoke = value.core.invoke;
        value.core.invoke = (command, args) => {
          if (command !== "storage_initialize") return invoke(command, args);
          return invoke(command, args).then((snapshot) => ({
            ...snapshot,
            championNotes_v1: JSON.stringify({
              103: {
                build: "First build line\nSecond build line behind the summary",
                strategy: "Draft strategy text",
                matchups: { 157: "Matchup text against Yasuo" },
              },
            }),
          }));
        };
        installed = value;
      },
    });
  });
  await bootedApp(page, "champ-select-ahri&pet=off");

  const summary = page.locator("#draft-notes");
  await expect(summary).toBeVisible();
  await expect(summary.locator(".notes-summary-line").first()).toContainText("First build line");
  // Each note renders a summary line plus its full text behind the details;
  // the matchup appears exactly once as a summary line.
  await expect(summary.locator(".notes-summary-line", { hasText: "Matchup text against Yasuo" })).toHaveCount(1);

  // The full text sits behind the native details; opening it reveals line two.
  await expect(summary.locator(".notes-summary-details .notes-text").first()).toBeHidden();
  await summary.locator(".notes-summary-details summary").first().click();
  await expect(summary.locator(".notes-summary-details .notes-text").first()).toContainText("Second build line behind the summary");

  // The edit button jumps to the notebook editor of the own champion.
  await page.locator("#draft-notes-edit").click();
  await expect(page.locator("#tab-recs")).toHaveClass(/active/);
  await expect(page.locator("#champs-view-details")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#champion-details-panel")).toBeVisible();
  await expect(page.locator("#champion-notes")).toBeVisible();
  await expect(page.locator("#champion-notes .notes-text").filter({ hasText: "Draft strategy text" })).toBeVisible();
});
