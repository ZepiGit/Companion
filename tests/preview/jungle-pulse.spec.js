import { expect, test } from './live-suite.fixture.js';

// The MIA pulse animates only the opacity of a pseudo-element with a fixed shadow,
// which keeps it compositor-friendly.

const GLOW = 'rgba(255, 59, 71, 0.45) 0px 0px 14px 0px';
const DANGER = '.ov-jungler--danger';

// The page rebuilds the jungler card about every half second, and a node that has
// already been replaced computes every style as "". So each read looks up the
// current card and reads its styles in the same task, where no rebuild can run
// in between: the first match, as `locator(DANGER).first()` would resolve it.
async function pulse(page) {
  return page.evaluate((selector) => {
    const el = document.querySelector(selector);
    if (!el) throw new Error(`no ${selector} in the page`);
    const after = getComputedStyle(el, '::after');
    const animations = document.getAnimations().filter((a) => a.effect?.target === el && a.effect.pseudoElement === '::after');
    return {
      animationName: after.animationName,
      duration: after.animationDuration,
      direction: after.animationDirection,
      iterations: after.animationIterationCount,
      opacity: after.opacity,
      boxShadow: after.boxShadow,
      position: getComputedStyle(el).position,
      ownAnimation: getComputedStyle(el).animationName,
      pointerEvents: after.pointerEvents,
      animatedProperties: [...new Set(animations.flatMap((a) => a.effect.getKeyframes().flatMap((k) => Object.keys(k))))]
        .filter((key) => !['offset', 'easing', 'composite', 'computedOffset'].includes(key)),
    };
  }, DANGER);
}

test('overlay MIA danger glow pulses opacity of ::after with the fixed shadow', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto('/overlay.html?preview=ingame-jungler&jungle=mia&pet=off');
  await expect(page.locator(DANGER).first()).toBeVisible();
  const state = await pulse(page);
  expect(state.animationName).toBe('jungle-pulse');
  expect(state.duration).toBe('1s');
  expect(state.direction).toBe('alternate');
  expect(state.iterations).toBe('infinite');
  expect(state.boxShadow).toBe(GLOW);
  expect(state.position).toBe('relative');
  expect(state.ownAnimation).toBe('none');
  expect(state.pointerEvents).toBe('none');
  expect(state.animatedProperties).toEqual(['opacity']);
});

// `.no-anim` is deliberately out of scope for the overlay. There only reduced motion applies.
test('overlay reduced motion shows no glow: animation none, base opacity 0', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto('/overlay.html?preview=ingame-jungler&jungle=mia&pet=off');
  await expect(page.locator(DANGER).first()).toBeVisible();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const reduced = await pulse(page);
  expect(reduced.animationName).toBe('none');
  expect(reduced.opacity).toBe('0');
  expect(reduced.boxShadow).toBe(GLOW);
});

test('main window status card shares the pulse and shows no glow under .no-anim', async ({ page }) => {
  await page.setViewportSize({ width: 1568, height: 1029 });
  await page.goto('/?preview=ingame-jungler&jungle=mia&pet=off');
  await page.locator('.tab[data-tab="live"]').click();
  await expect(page.locator(`#jungle-live-body ${DANGER}`)).toBeVisible();
  const live = await pulse(page);
  expect(live.animationName).toBe('jungle-pulse');
  expect(live.animatedProperties).toEqual(['opacity']);
  await page.evaluate(() => document.documentElement.classList.add('no-anim'));
  const noAnim = await pulse(page);
  expect(noAnim.animationName).toBe('none');
  expect(noAnim.opacity).toBe('0');
});
