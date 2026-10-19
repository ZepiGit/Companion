import { expect, test } from './live-suite.fixture.js';

test('Custom Mayhem uses proven champion and mode basis tiers with an unknown live variant', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto('/overlay.html?preview=ingame-augment-choice');
  await expect(page.locator('#panel')).toBeVisible();
  await page.evaluate(() => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, 'visible', 'mayhem', 4);
    snapshot.queueId = 3270;
    snapshot.modeVariant = null;
    snapshot.gamePatch = '16.20.1';
    snapshot.championName = 'Ahri';
    previewRuntime.emit('augment-selection', snapshot);
  });
  const layer = page.locator('#augment-badges');
  await expect(layer.locator('.tier-badge')).toHaveText(['S', 'B', 'A']);
  await expect(layer.locator('.aug-badge-source')).toHaveText(['Blitz', 'Blitz', 'Blitz']);
  await expect(layer.locator('.aug-badge-context')).toHaveText(['For Ahri', 'General', 'For Ahri']);
  await expect(layer).not.toContainText(/\bWR\b|\bPR\b|%/);
});

test('missing population, wrong patch and explicit unrated choice produce no badge at all', async ({ page }) => {
  await page.goto('/overlay.html?preview=ingame-augment-choice');
  await expect(page.locator('#panel')).toBeVisible();
  await page.evaluate(() => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, 'visible', 'mayhem', 4);
    snapshot.modeVariant = null;
    snapshot.gamePatch = '16.20.1';
    delete snapshot.choices[0].rating.sourcePopulation;
    snapshot.choices[1].rating.sourcePatch = '16.19';
    snapshot.choices[2].rating.label = null;
    snapshot.choices[2].rating.status = 'unavailable';
    previewRuntime.emit('augment-selection', snapshot);
  });
  // Unbewertet heißt: keine Platte, keine „–“-/Unrated-Ersatzplatte (AUG-09).
  await expect(page.locator('#augment-badges .aug-badge')).toHaveCount(0);
  await expect(page.locator('#augment-badges .tier-badge')).toHaveCount(0);
  await expect(page.locator('#augment-badges')).not.toContainText(/–|Unrated|%/);
});

test('an invalid single choice removes only its own slot', async ({ page }) => {
  await page.goto('/overlay.html?preview=ingame-augment-choice');
  await expect(page.locator('#panel')).toBeVisible();
  await page.evaluate(() => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, 'visible', 'mayhem', 4);
    snapshot.modeVariant = null;
    snapshot.gamePatch = '16.20.1';
    snapshot.championName = 'Ahri';
    snapshot.choices[1].rating.sourcePatch = '16.19';
    previewRuntime.emit('augment-selection', snapshot);
  });
  const badges = page.locator('#augment-badges .aug-badge');
  await expect(badges).toHaveCount(2);
  await expect(badges.locator('.tier-badge')).toHaveText(['S', 'A']);
  expect(await badges.evaluateAll(nodes => nodes.map(node => node.dataset.slot))).toEqual(['0', '2']);
  await expect(page.locator('#augment-badges .unrated')).toHaveCount(0);
});

// Testlokale Darstellungswerte; sie belegen weder Anbieterantworten noch echte Pickraten.
const ARENA_PICK_RATE = 0.09594457988939763;
const TURQUOISE = 'rgb(36, 232, 204)', GREY = 'rgb(188, 193, 197)', RED = 'rgb(252, 92, 92)';

test('Arena champion plates show Blitz scope and the pick rate coloured only by the numeric tier id', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto('/overlay.html?preview=ingame-augment-choice');
  await expect(page.locator('#panel')).toBeVisible();
  // Widersprüchliche Buchstaben/IDs beweisen die Bindung: Label S + ID 4 -> rot, Label A + ID 1 -> türkis.
  await page.evaluate(pickRate => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, 'visible', 'arena', 4);
    snapshot.championName = 'Ahri';
    snapshot.choices[0].rating.pickRate = pickRate; snapshot.choices[0].rating.tierId = 4;
    snapshot.choices[1].rating.pickRate = pickRate; snapshot.choices[1].rating.tierId = 1; // Modusrating: nie PR
    snapshot.choices[2].rating.pickRate = pickRate; snapshot.choices[2].rating.tierId = 1;
    window.__arenaPrSnapshot = snapshot;
    previewRuntime.emit('augment-selection', snapshot);
  }, ARENA_PICK_RATE);
  const badges = page.locator('#augment-badges .aug-badge');
  const values = page.locator('#augment-badges .aug-badge-pick-rate-value');
  await expect(badges).toHaveCount(3);
  await expect(badges.locator('.aug-badge-context')).toHaveText(['Blitz · For Ahri', 'General', 'Blitz · For Ahri']);
  await expect(page.locator('#augment-badges .aug-badge-pick-rate')).toHaveText(['Pick Rate 9.59%', 'Pick Rate 9.59%']);
  await expect(values).toHaveText(['9.59%', '9.59%']);
  await expect(badges.nth(1).locator('.aug-badge-source')).toHaveText('Blitz');
  const color = locator => locator.evaluate(node => getComputedStyle(node).color);
  expect(await color(values.nth(0))).toBe(RED);
  expect(await color(values.nth(1))).toBe(TURQUOISE);
  // Tier, Kontext und PR-Label behalten ihre bisherige Farbe; nur der Wert ist gefärbt.
  const neutral = await color(badges.nth(0).locator('.aug-badge-context'));
  expect(await color(badges.nth(0).locator('.aug-badge-pick-rate-label'))).toBe(neutral);
  expect(await color(badges.nth(2).locator('.aug-badge-pick-rate-label'))).toBe(neutral);

  // Cache-Signatur: nur PR/Tier-ID und höhere Revision ändern, Rects/Labels bleiben identisch.
  await page.evaluate(() => {
    const snapshot = window.__arenaPrSnapshot;
    snapshot.revision++; snapshot.ratingRevision++;
    snapshot.choices[0].rating.pickRate = 0.2; snapshot.choices[0].rating.tierId = 3;
    snapshot.choices[2].rating.pickRate = 1; snapshot.choices[2].rating.tierId = null;
    previewRuntime.emit('augment-selection', snapshot);
  });
  await expect(values).toHaveText(['20.00%', '100.00%']);
  expect(await color(values.nth(0))).toBe(GREY);
  expect(await color(values.nth(1))).toBe(neutral);
  await expect(badges.locator('.tier-badge')).toHaveText(['S', 'B', 'A']);

  // Fehlende ID bleibt neutral und wird nicht aus dem Buchstaben ergänzt.
  await page.evaluate(() => {
    const snapshot = window.__arenaPrSnapshot;
    snapshot.revision++;
    delete snapshot.choices[0].rating.tierId;
    snapshot.choices[0].rating.pickRate = 0;
    previewRuntime.emit('augment-selection', snapshot);
  });
  await expect(values.first()).toHaveText('0.00%');
  expect(await color(values.first())).toBe(neutral);

  // Ungültige PR entfernt nur den PR-Knoten; die Tierplatte bleibt gültig.
  await page.evaluate(() => {
    const snapshot = window.__arenaPrSnapshot;
    snapshot.revision++;
    snapshot.choices[0].rating.pickRate = null;
    snapshot.choices[2].rating.pickRate = 1.5;
    previewRuntime.emit('augment-selection', snapshot);
  });
  await expect(badges).toHaveCount(3);
  await expect(page.locator('#augment-badges .aug-badge-pick-rate')).toHaveCount(0);
  await expect(badges.locator('.aug-badge-context')).toHaveText(['For Ahri', 'General', 'For Ahri']);
  await expect(badges.locator('.aug-badge-source')).toHaveText(['Blitz', 'Blitz', 'Blitz']);
  await expect(page.locator('#augment-badges')).not.toContainText('%');

  // Mayhem trägt nie eine PR, selbst mit eingesetztem Testwert.
  await page.evaluate(pickRate => {
    const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, 'visible', 'mayhem', 5);
    snapshot.championName = 'Ahri';
    snapshot.choices.forEach(choice => { choice.rating.pickRate = pickRate; choice.rating.tierId = 1; });
    previewRuntime.emit('augment-selection', snapshot);
  }, ARENA_PICK_RATE);
  await expect(badges).toHaveCount(3);
  await expect(page.locator('#augment-badges .aug-badge-pick-rate')).toHaveCount(0);
  await expect(page.locator('#augment-badges')).not.toContainText(/%|\bPR\b|\bWR\b/);
});

// Erwartungswerte aus derselben belegten Blitz-Formel wie augment-selection.js;
// die Literale selbst sind in ui/tests/augment-badge-layout.test.mjs gepinnt.
const round2 = value => Math.round(value * 100) / 100;
const clamp = (value, min, max) => Math.min(max, Math.max(min, value));
function expectedMetrics(client, scale) {
  const s = clamp(0.5 * (client.width / 3840 + client.height / 2400), 0.4, 1.0);
  const icon = round2(Math.trunc(50 * s) / scale);
  const tierFont = icon;
  const textHeight = round2(0.7 * tierFont);
  const padding = round2(0.7 * textHeight);
  const gap = round2(0.5 * textHeight);
  const contextFont = round2(Math.max(textHeight / 2, 10));
  const contextLine = round2(contextFont * 14 / 12);
  const sourceFont = round2(Math.max(textHeight * 11 / 24, 10));
  const sourceLine = round2(sourceFont * 12 / 11);
  const minWidth = round2(icon + 2 * padding + 3);
  const compactThreshold = round2(minWidth + gap + 65 * contextFont / 12);
  return { icon, tierFont, textHeight, padding, gap, contextFont, contextLine,
    sourceFont, sourceLine, minWidth, compactThreshold };
}
function expectedLayout(client, card, scale, viewport) {
  const metrics = expectedMetrics(client, scale);
  const cardWidth = card.width * client.width / 1920 / scale;
  const cardHeight = card.height * client.height / 1080 / scale;
  const cardTop = (client.y + card.y * client.height / 1080) / scale;
  const cardCenter = (client.x + (card.x + card.width / 2) * client.width / 1920) / scale;
  const first = Math.max(8, cardCenter - cardWidth / 2 + 8);
  const last = Math.min(viewport.width - 8, cardCenter + cardWidth / 2 - 8);
  const maxWidth = round2(last - first);
  const compact = maxWidth < metrics.compactThreshold;
  const content = compact ? metrics.icon : Math.max(metrics.icon, round2(metrics.contextLine + metrics.sourceLine));
  const height = round2(content + 2 * metrics.padding + 2);
  const descBottom = cardTop + 0.85 * cardHeight;
  const clientBottom = (client.y + client.height) / scale;
  const highestTop = Math.max(8, client.y / scale + 8);
  const lowestTop = Math.min(viewport.height, clientBottom) - 8 - height;
  const top = round2(Math.min(lowestTop, Math.max(highestTop, descBottom - 0.2 * height)));
  return { metrics, maxWidth, height, top, compact,
    cardLeft: cardCenter - cardWidth / 2, cardRight: cardCenter + cardWidth / 2,
    cardBottom: cardTop + cardHeight, clientBottom };
}

for (const surface of [{ width: 1080, height: 720, scale: 1 }, { width: 1568, height: 1029, scale: 1.5 }, { width: 1920, height: 1080, scale: 2 }]) {
  test.describe(`augment plate layout at ${surface.width} and ${surface.scale}x DPI`, () => {
    test.use({ viewport: { width: surface.width, height: surface.height }, deviceScaleFactor: surface.scale });
    test('all plates fit their cards and viewport while remaining clickthrough', async ({ page }) => {
      await page.goto('/overlay.html?preview=ingame-augment-choice');
      await expect(page.locator('#panel')).toBeVisible();
      const state = await page.evaluate(({ width, height, scale }) => {
        I18N.setLang('de');
        const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(80, 'visible', 'mayhem', 4);
        snapshot.championName = 'Ahri';
        snapshot.geometry.gameClientRectPx.width = Math.round(width * scale);
        snapshot.geometry.gameClientRectPx.height = Math.round(height * scale);
        window.__badgeLayoutSnapshot = snapshot;
        previewRuntime.emit('augment-selection', snapshot);
        return { client: snapshot.geometry.gameClientRectPx,
          cards: snapshot.choices.map(choice => ({ ...choice.cardRectPx })) };
      }, surface);
      const badges = page.locator('#augment-badges .aug-badge');
      await expect(badges).toHaveCount(3);
      await expect(badges.locator('.aug-badge-context')).toHaveText(['Für Ahri', 'Allgemein', 'Für Ahri']);
      for (let slot = 0; slot < 3; slot++) {
        const badge = badges.nth(slot), box = await badge.boundingBox();
        const expected = expectedLayout(state.client, state.cards[slot], surface.scale, surface);
        expect(box.width).toBeLessThanOrEqual(expected.maxWidth + 0.1);
        expect(box.width).toBeGreaterThanOrEqual(expected.metrics.minWidth - 0.1);
        expect(box.height).toBeCloseTo(expected.height, 1);
        expect(box.x).toBeGreaterThanOrEqual(expected.cardLeft + 7.9);
        expect(box.x + box.width).toBeLessThanOrEqual(expected.cardRight - 7.9);
        expect(box.y).toBeCloseTo(expected.top, 1);
        expect(box.x).toBeGreaterThanOrEqual(8);
        expect(box.x + box.width).toBeLessThanOrEqual(surface.width - 7.9);
        expect(box.y).toBeGreaterThanOrEqual(8);
        expect(box.y + box.height).toBeLessThanOrEqual(Math.min(surface.height, expected.clientBottom) - 8 + 0.5);
        expect(box.y + box.height).toBeLessThanOrEqual(expected.cardBottom - 7.9);
        expect(Math.abs(box.x + box.width / 2 - (expected.cardLeft + expected.cardRight) / 2)).toBeLessThanOrEqual(1);
        expect(await badge.evaluate(node => getComputedStyle(node).pointerEvents)).toBe('none');
        expect(await badge.locator('.tier-badge').evaluate(node => getComputedStyle(node).fontSize))
          .toBe(`${expected.metrics.tierFont}px`);
      }
      await expect(badges.locator('input, button, a')).toHaveCount(0);
      await page.evaluate(() => {
        const snapshot = window.__badgeLayoutSnapshot;
        snapshot.championName = 'Aurelion Sol – deliberately long preview name';
        snapshot.revision++;
        previewRuntime.emit('augment-selection', snapshot);
      });
      const longLabel = badges.first().locator('.aug-badge-context');
      expect(await longLabel.evaluate(node => node.scrollWidth > node.clientWidth)).toBe(true);
      expect(await longLabel.evaluate(node => getComputedStyle(node).textOverflow)).toBe('ellipsis');
      const shifted = await page.evaluate(() => {
        const snapshot = window.__badgeLayoutSnapshot;
        snapshot.geometry.gameClientRectPx.y = -Math.round(220 * devicePixelRatio);
        snapshot.revision++;
        previewRuntime.emit('augment-selection', snapshot);
        return { client: snapshot.geometry.gameClientRectPx,
          cards: snapshot.choices.map(choice => ({ ...choice.cardRectPx })) };
      });
      for (const [slot, badge] of (await badges.all()).entries()) {
        const box = await badge.boundingBox();
        const expected = expectedLayout(shifted.client, shifted.cards[slot], surface.scale, surface);
        expect(box.y).toBeGreaterThanOrEqual(8);
        expect(box.y).toBeCloseTo(expected.top, 1);
        expect(box.y + box.height).toBeLessThanOrEqual(Math.min(surface.height, expected.clientBottom) - 8 + 0.6);
        expect(box.x).toBeGreaterThanOrEqual(expected.cardLeft + 7.9);
        expect(box.x + box.width).toBeLessThanOrEqual(expected.cardRight - 7.9);
      }
    });

    // Die neue PR-Zeile muss in der inhaltsbreiten Platte lesbar bleiben (alle vier
    // Sprachen); max-width kommt aus badgeLayout. Kein Screenshotupdate: ein
    // abgeschnittener Text oder Wert soll hier scheitern.
    test('the pick-rate line keeps label and number visible in every language', async ({ page }) => {
      await page.goto('/overlay.html?preview=ingame-augment-choice');
      await expect(page.locator('#panel')).toBeVisible();
      const expected = { en: 'Pick Rate', de: 'Pickrate', es: 'Selección', ko: '선택률' };
      let revision = 100;
      for (const [lang, label] of Object.entries(expected)) {
        await page.evaluate(({ lang, revision, width, height, scale }) => {
          I18N.setLang(lang);
          const snapshot = __LOLCOMPANION_PREVIEW_FIXTURES__.augmentSelectionSnapshot(revision, 'visible', 'arena', 4);
          snapshot.championName = 'Ahri';
          snapshot.geometry.gameClientRectPx.width = Math.round(width * scale);
          snapshot.geometry.gameClientRectPx.height = Math.round(height * scale);
          snapshot.choices.forEach(choice => { choice.rating.pickRate = 0.09594457988939763; choice.rating.tierId = 2; });
          previewRuntime.emit('augment-selection', snapshot);
        }, { lang, revision: revision++, ...surface });
        const rows = page.locator('#augment-badges .aug-badge:not(.aug-badge--compact) .aug-badge-pick-rate');
        await expect(rows.first()).toHaveText(`${label} 9.59%`);
        for (const row of await rows.all()) {
          const value = await row.locator('.aug-badge-pick-rate-value').boundingBox();
          const copy = await row.locator('xpath=ancestor::*[contains(@class,"aug-badge-copy")][1]').boundingBox();
          expect(value.x + value.width).toBeLessThanOrEqual(copy.x + copy.width + 0.5);
          expect(await row.evaluate(node => node.scrollWidth <= node.parentElement.clientWidth)).toBe(true);
        }
      }
    });
  });
}

test('the Live champion list fetches with unknown variant and labels the Blitz population', async ({ page }) => {
  await page.goto('/?preview=ingame-aram-mayhem&pet=off');
  await expect(page.locator('#live-augments .live-augment-tier')).toHaveText(['S', 'A', 'D']);
  await expect(page.locator('#live-augments-list > .settings-hint')).toHaveText('Blitz · Champion tier');
  const calls = await page.evaluate(() => previewRuntime.invokeCalls.filter(call => call.command === 'fetch_champion_augment_tiers'));
  expect(calls.length).toBeGreaterThan(0);
  expect(calls.at(-1).args.modeVariant).toBeNull();
  await page.evaluate(() => I18N.setLang('de'));
  await expect(page.locator('#live-augments-list > .settings-hint')).toHaveText('Blitz · Champion-Tier');
  await expect(page.locator('#live-augments')).not.toContainText(/\bWR\b|\bPR\b|%/);
});
