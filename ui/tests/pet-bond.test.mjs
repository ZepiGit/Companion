import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const source = readFileSync(new URL("../pet.js", import.meta.url), "utf8");
const domSource = readFileSync(new URL("../dom.js", import.meta.url), "utf8");
const bond = (mealsAccepted = 0, firstTouch = false) => ({ schemaVersion: 1, mealsAccepted, firstTouch, milestones: {} });

function boot(t, { saved = null, reduced = true, degraded = false, failure = false, scale = 1, realObserver = false } = {}) {
  const dom = new JSDOM('<!doctype html><main id="main"><button id="control">Control</button></main><div id="subtab-appear" hidden></div>', {
    url: "https://tauri.localhost/?pethour=12", runScripts: "outside-only", pretendToBeVisual: true,
  });
  const w = dom.window;
  t.after(() => { w.LoLPet?.destroy?.(); w.close(); });
  let now = 1000, id = 0, hidden = false, obstacle = { x: 200, y: 100, w: 80, h: 40 };
  const frames = new Map(), timers = new Map(), values = new Map(), changes = new w.EventTarget();
  values.set("petSettings_v1", JSON.stringify({ on: true, e1: false, e4: false, e5: true, e6: false, horizon: false, reduce: reduced ? "on" : "off" }));
  if (saved !== null) values.set("petBond_v1", typeof saved === "string" ? saved : JSON.stringify(saved));
  let pending = [], writes = 0;
  const emit = (key, oldValue, newValue) => { const e = new w.Event("change"); Object.assign(e, { key, oldValue, newValue }); changes.dispatchEvent(e); };
  w.AppStorage = {
    isDegraded: degraded, getItem: (key) => values.get(key) ?? null,
    setItem(key, value) { const old = values.get(key) ?? null; values.set(key, value); pending.push({ key, old, value }); writes++; emit(key, old, value); },
    addEventListener: (...args) => changes.addEventListener(...args), removeEventListener: (...args) => changes.removeEventListener(...args),
    async flush() { const jobs = pending; pending = []; if (failure) { for (const j of jobs) { if (j.old === null) values.delete(j.key); else values.set(j.key, j.old); emit(j.key, j.value, j.old); } throw new Error("disk full"); } },
  };
  const rect = (x, y, width, height) => ({ x, y, left: x, top: y, right: x + width, bottom: y + height, width, height });
  Object.defineProperties(w.HTMLElement.prototype, {
    clientWidth: { get() { return this.id === "pet-layer" ? 480 : 0; } },
    clientHeight: { get() { return this.id === "pet-layer" ? 320 : 0; } },
  });
  w.HTMLElement.prototype.getBoundingClientRect = function () {
    return this.id === "control" ? rect(obstacle.x * scale, obstacle.y * scale, obstacle.w * scale, obstacle.h * scale) : rect(0, 0, 480 * scale, 320 * scale);
  };
  w.HTMLElement.prototype.setPointerCapture = function (pointerId) { this.capture = pointerId; };
  w.HTMLElement.prototype.hasPointerCapture = function (pointerId) { return this.capture === pointerId; };
  w.HTMLElement.prototype.releasePointerCapture = function () { this.capture = null; };
  Object.defineProperty(w.document, "readyState", { get: () => "complete" });
  Object.defineProperty(w.document, "hidden", { get: () => hidden });
  w.HTMLCanvasElement.prototype.getContext = () => null;
  const RealMutationObserver = w.MutationObserver;
  if (!realObserver) w.MutationObserver = class { observe() {} disconnect() {} };
  w.ResizeObserver = class { observe() {} disconnect() {} };
  w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
  w.Math.random = () => 0.5;
  w.performance.now = () => now;
  w.requestAnimationFrame = (cb) => { const n = ++id; frames.set(n, cb); return n; };
  w.cancelAnimationFrame = (n) => frames.delete(n);
  w.setTimeout = (cb, delay) => { const n = ++id; timers.set(n, { cb, at: now + delay }); return n; };
  w.clearTimeout = (n) => timers.delete(n);
  w.setInterval = (cb, delay) => { const n = ++id; timers.set(n, { cb, at: now + delay, interval: delay }); return n; };
  w.clearInterval = (n) => timers.delete(n);
  vm.runInContext(domSource, dom.getInternalVMContext());
  vm.runInContext(source, dom.getInternalVMContext());
  const state = () => w.LoLPet.state();
  async function advance(seconds) {
    for (let i = 0; i < seconds * 20; i++) {
      now += 50;
      for (const [n, timer] of [...timers]) if (timer.at <= now) { timers.delete(n); if (timer.interval) timers.set(n, { ...timer, at: now + timer.interval }); timer.cb(); }
      const jobs = [...frames.values()]; frames.clear(); for (const cb of jobs) cb(now);
      await Promise.resolve(); await Promise.resolve();
      assert.ok(frames.size <= 1, "single animation owner");
    }
  }
  const grass = () => w.document.querySelector("[data-pet-grass]:not([hidden])");
  const pet = () => w.document.getElementById("pet-touch");
  const clickGrass = () => { assert.ok(grass(), "available grass control"); grass().click(); };
  const offer = () => { clickGrass(); pet().click(); };
  const pointer = (target, type, x, y, pointerId = 1, extra = {}) => {
    const e = new w.Event(type, { bubbles: true, cancelable: true });
    Object.assign(e, { clientX: x * scale, clientY: y * scale, pointerId, pointerType: "mouse", button: 0, isPrimary: pointerId === 1, ...extra }); target.dispatchEvent(e);
  };
  // Counts every DOM write under the pet's own layers: attributes, text and child list through a real
  // observer (identical values included) plus inline-style assignments (jsdom drops identical ones from records).
  const watchWrites = () => {
    let count = 0; const mo = new RealMutationObserver((records) => { count += records.length; });
    for (const id of ["pet-layer", "pet-interactions"]) mo.observe(w.document.getElementById(id), { subtree: true, attributes: true, characterData: true, childList: true });
    const proto = Object.getPrototypeOf(w.document.body.style);
    for (const prop of ["left", "top", "width", "height", "transform", "opacity", "display"]) {
      const d = Object.getOwnPropertyDescriptor(proto, prop); if (!d?.set) continue;
      Object.defineProperty(proto, prop, { ...d, set(value) { count++; d.set.call(this, value); } });
    }
    return () => { count += mo.takeRecords().length; const n = count; count = 0; return n; };
  };
  return { w, state, advance, grass, pet, offer, clickGrass, pointer, values, frames, timers, watchWrites, writes: () => writes,
    hide(v) { hidden = v; w.document.dispatchEvent(new w.Event("visibilitychange")); },
    cover() { const s = state(); obstacle = { x: s.x - 60, y: s.y - 60, w: 120, h: 120 }; w.LoLPet.rebuild(); },
    remount() { w.LoLPet.destroy(); vm.runInContext(source, dom.getInternalVMContext()); },
  };
}

for (const [meals, touch, expected] of [[0, false, "stranger"], [1, false, "skeptical"], [3, false, "familiar"], [6, false, "tame"], [12, false, "tame"], [12, true, "connected"]]) {
  test(`bond ${meals}/${touch} loads as ${expected} without writing`, (t) => {
    const h = boot(t, { saved: bond(meals, touch) });
    assert.equal(h.state().bond.stage, expected); assert.equal(h.writes(), 0);
  });
}

test("selection and first bite work with reduced motion; no automatic touch on unlock", async (t) => {
  const h = boot(t, { saved: bond(5) });
  assert.equal(h.w.document.querySelector("#pet-layer").style.pointerEvents, "none");
  assert.equal(h.pet().closest('[aria-hidden="true"]'), null);
  h.offer(); assert.equal(h.state().bond.mealsAccepted, 5);
  await h.advance(0.15); assert.equal(h.state().bond.mealsAccepted, 5);
  await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 6); assert.equal(h.state().bond.firstTouch, false);
  assert.equal(JSON.parse(h.values.get("petBond_v1")).mealsAccepted, 6);
  h.pet().click(); await h.advance(0.25);
  assert.equal(h.state().bond.firstTouch, true);
  assert.equal(h.w.document.querySelectorAll(".pet-heart").length, 1, "quiet heart, not moving particles");
  assert.equal(h.frames.size, 0);
});

test("cancel, invalid drop and second pointer preserve the same grass", async (t) => {
  const h = boot(t), node = h.grass(), id = node.dataset.foodId;
  h.pointer(node, "pointerdown", 8, 172);
  h.pointer(node, "pointermove", 80, 80, 2);
  assert.equal(h.state().input, "pressed");
  h.pointer(node, "pointermove", 90, 80);
  h.pointer(node, "pointerup", 90, 80);
  assert.equal(h.state().bond.mealsAccepted, 0); assert.equal(h.grass().dataset.foodId, id);
  h.clickGrass(); h.w.document.dispatchEvent(new h.w.KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  assert.equal(h.state().input, "none"); assert.equal(h.grass().dataset.foodId, id);
  await h.advance(2); assert.equal(h.writes(), 0);
});

test("captured drop commits once despite duplicate release/capture/click events and scaling", async (t) => {
  const h = boot(t, { saved: bond(5), scale: 1.4 }), node = h.grass();
  const { x, y } = h.state();
  h.pointer(node, "pointerdown", 8, 172); h.pointer(node, "pointermove", x, y - 7);
  h.pointer(node, "pointerup", x, y - 7); h.pointer(node, "lostpointercapture", x, y - 7);
  h.pointer(node, "pointerup", x, y - 7); node.click(); h.pet().click();
  await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 6); assert.equal(h.state().bond.firstTouch, false); assert.equal(h.writes(), 1);
});

test("abort before bite returns grass; hide after commit keeps progress", async (t) => {
  const h = boot(t); const id = h.grass().dataset.foodId;
  h.offer(); await h.advance(0.15); h.hide(true); await h.advance(10);
  assert.equal(h.state().bond.mealsAccepted, 0); assert.equal(h.writes(), 0);
  h.hide(false); assert.equal(h.grass().dataset.foodId, id);
  h.offer(); await h.advance(1.2); assert.equal(h.state().bond.mealsAccepted, 1);
  h.hide(true); await h.advance(10); h.hide(false);
  assert.equal(h.state().bond.mealsAccepted, 1); assert.equal(h.state().input, "none");
});

test("an unrelated queued storage failure cannot roll back an acknowledged pet write", async (t) => {
  const h = boot(t);
  const flush = h.w.AppStorage.flush;
  h.w.AppStorage.flush = async () => { await flush(); throw new Error("other-key failed"); };
  h.offer(); await h.advance(3);
  assert.equal(JSON.parse(h.values.get("petBond_v1")).mealsAccepted, 1);
  assert.equal(h.state().bond.mealsAccepted, 1);
  assert.equal(h.state().food.length, 0);
});

test("failed persistence returns food without awarding trust", async (t) => {
  const h = boot(t, { failure: true }); const id = h.grass().dataset.foodId;
  h.offer(); await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 0); assert.equal(h.grass().dataset.foodId, id);
  assert.equal(h.state().storage, "error");
});

for (const raw of ['{"schemaVersion":99,"mealsAccepted":77}', '{broken', '{"schemaVersion":1,"mealsAccepted":-1}']) {
  test(`invalid or newer bond is never overwritten: ${raw}`, async (t) => {
    const h = boot(t, { saved: raw }); h.offer(); await h.advance(3);
    assert.equal(h.values.get("petBond_v1"), raw); assert.equal(h.writes(), 0); assert.equal(h.state().storage, "invalid");
  });
}

test("food regrows only during active visible time and meal cooldown keeps extra food", async (t) => {
  const h = boot(t); h.hide(true); await h.advance(150); h.hide(false);
  assert.equal(h.state().food.length, 1);
  await h.advance(60); assert.equal(h.state().food.length, 2);
  h.offer(); await h.advance(3); const id = h.grass().dataset.foodId;
  h.offer(); await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 1); assert.equal(h.grass().dataset.foodId, id);
  assert.ok(h.state().food.length <= 2);
});

test("covering a static pet cancels its interaction before the first bite", async (t) => {
  const h = boot(t); h.offer(); h.cover(); await h.advance(2);
  assert.equal(h.state().bond.mealsAccepted, 0); assert.equal(h.state().input, "none");
});

test("in-game suspension cancels pending food without resetting the relationship", async (t) => {
  const h = boot(t, { saved: bond(3) }); h.offer(); await h.advance(.1);
  h.w.LoLPet.setMatchActive(true); await h.advance(65);
  assert.equal(h.state().mode, "off"); assert.equal(h.state().input, "none");
  assert.equal(h.state().bond.mealsAccepted, 3); assert.equal(h.writes(), 0);
  h.w.LoLPet.setMatchActive(false); assert.equal(h.state().food.length, 1);
  h.offer(); await h.advance(3); assert.equal(h.state().bond.mealsAccepted, 4);
});

test("page mutations during a match measure nothing while the pet is off", async (t) => {
  const h = boot(t, { realObserver: true });
  h.w.LoLPet.setMatchActive(true); await h.advance(1);
  // Invalid geometry, as when the layer has no size: before the fix every mutation re-ran start() and measured the page.
  Object.defineProperty(h.w.document.getElementById("pet-layer"), "clientWidth", { value: 0 });
  h.w.LoLPet.measure();
  let rects = 0; const real = h.w.HTMLElement.prototype.getBoundingClientRect;
  h.w.HTMLElement.prototype.getBoundingClientRect = function () { rects++; return real.call(this); };
  for (let i = 0; i < 5; i++) { h.w.document.getElementById("main").append(h.w.document.createTextNode(`tick ${i}`)); await Promise.resolve(); await h.advance(1); }
  assert.equal(rects, 0); assert.equal(h.state().mode, "off");
});

test("degraded storage keeps session trust and exposes its nonpersistent status", async (t) => {
  const h = boot(t, { degraded: true }); h.offer(); await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 1); assert.equal(h.state().storage, "memory");
});

test("holding food freezes an animated pet despite nearby mouse movement", async (t) => {
  const h = boot(t, { reduced: false }); await h.advance(3); h.clickGrass();
  const before = h.state();
  h.w.dispatchEvent(new h.w.MouseEvent("mousemove", { clientX: before.x, clientY: before.y, bubbles: true }));
  await h.advance(5);
  assert.equal(h.state().x, before.x); assert.equal(h.state().y, before.y);
  assert.equal(h.state().input, "selected");
  h.w.document.dispatchEvent(new h.w.KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  assert.equal(h.state().input, "none");
});

test("invitation touch waits for its pending milestone write rather than discarding the click", async (t) => {
  const h = boot(t, { saved: bond(6), reduced: false }); await h.advance(3);
  h.pet().focus(); await h.advance(92);
  const s = h.state(); h.w.dispatchEvent(new h.w.MouseEvent("mousemove", { clientX: s.x + 35, clientY: s.y - 7, bubbles: true }));
  await h.advance(2);
  let release;
  const flush = h.w.AppStorage.flush;
  h.w.AppStorage.flush = async () => { await new Promise((resolve) => { release = resolve; }); await flush(); };
  h.pet().blur(); await h.advance(.1);
  assert.equal(h.state().activity, "invitation");
  h.pet().click(); assert.equal(h.state().activity, "petting");
  h.w.AppStorage.flush = flush; release(); await h.advance(.3);
  assert.equal(h.state().bond.firstTouch, true);
  assert.equal(h.writes(), 2);
});

test("touch cooldown does not queue more reactions or writes", async (t) => {
  const h = boot(t, { saved: bond(6) });
  for (let i = 0; i < 15; i++) h.pet().click();
  await h.advance(.2); assert.equal(h.writes(), 1);
  await h.advance(1.2); h.pet().click(); assert.equal(h.state().activity, "idle");
  await h.advance(2); assert.equal(h.state().activity, "idle"); assert.equal(h.writes(), 1);
});

for (const key of ["reduce", "bubbles", "e1", "e4", "e6", "horizon"]) {
  test(`${key} changes presentation without hiding grass, moving the pet or cancelling feeding`, async (t) => {
    const h = boot(t), ids = h.state().food.map((food) => food.id), before = h.state();
    h.offer(); await h.advance(.2);
    h.w.document.getElementById(`pet-${key}`).click();
    assert.equal(h.state().activity, "feeding");
    assert.equal(h.state().x, before.x); assert.equal(h.state().y, before.y);
    assert.deepEqual(h.state().food.map((food) => food.id), ids);
    assert.equal(h.grass()?.dataset.foodId, ids[0]);
    await h.advance(3); assert.equal(h.state().bond.mealsAccepted, 1);
  });
}

test("motion roundtrips preserve grass positions and remaining spawn interval", async (t) => {
  const h = boot(t); await h.advance(20);
  const before = JSON.stringify(h.state().food), origin = h.state();
  for (let i = 0; i < 8; i++) {
    h.w.document.getElementById("pet-reduce").click();
    assert.equal(JSON.stringify(h.state().food), before);
    assert.equal(h.state().x, origin.x); assert.equal(h.state().y, origin.y);
    assert.equal(h.state().op, 1);
    assert.ok(h.grass());
  }
  await h.advance(39); assert.equal(h.state().food.length, 1);
  await h.advance(2); assert.equal(h.state().food.length, 2);
});

test("decorative settings leave a held pointer and its reserved grass intact", async (t) => {
  const h = boot(t), node = h.grass();
  h.pointer(node, "pointerdown", 8, 172); h.pointer(node, "pointermove", 45, 90);
  for (const key of ["bubbles", "e1", "e4", "e6", "horizon", "reduce"]) h.w.document.getElementById(`pet-${key}`).click();
  assert.equal(h.state().input, "dragging"); assert.equal(node.capture, 1);
  h.pointer(node, "pointerup", h.state().x, h.state().y - 7); await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 1);
});

test("greens off returns the same reserved tuft while unrelated toggles do not restore consumed grass", async (t) => {
  const h = boot(t), id = h.grass().dataset.foodId;
  h.clickGrass(); h.w.document.getElementById("pet-e5").click();
  assert.equal(h.state().input, "none"); assert.equal(h.grass(), null);
  h.w.document.getElementById("pet-e5").click(); assert.equal(h.grass().dataset.foodId, id);
  h.offer(); await h.advance(3); assert.equal(h.state().food.length, 0);
  for (const key of ["bubbles", "e1", "e4", "e6", "horizon", "reduce"]) h.w.document.getElementById(`pet-${key}`).click();
  assert.equal(h.state().food.length, 0);
});

test("grass stays visible during an ambient absence and selecting it invites the pet back", async (t) => {
  const h = boot(t, { reduced: false }); await h.advance(3);
  const id = h.grass().dataset.foodId;
  for (let i = 0; i < 1600 && h.state().phase !== "off"; i++) await h.advance(.05);
  assert.equal(h.state().phase, "off"); assert.equal(h.grass().dataset.foodId, id);
  h.clickGrass(); h.w.LoLPet.rebuild(); await h.advance(1.5);
  assert.equal(h.state().input, "selected"); assert.equal(h.pet().hidden, false);
  h.pet().click(); await h.advance(3); assert.equal(h.state().bond.mealsAccepted, 1);
});

test("pointer capture can invite an absent pet and survives an unrelated layout rebuild", async (t) => {
  const h = boot(t, { reduced: false }), node = h.grass();
  assert.equal(h.state().phase, "off");
  h.pointer(node, "pointerdown", 8, 172); h.pointer(node, "pointermove", 60, 80);
  assert.equal(h.state().input, "dragging"); h.w.LoLPet.rebuild();
  assert.equal(h.state().input, "dragging"); await h.advance(1.5);
  h.pointer(node, "pointerup", h.state().x, h.state().y - 7); await h.advance(3);
  assert.equal(h.state().bond.mealsAccepted, 1);
});

test("motion reduction during an invited entry settles safely without losing selected food", async (t) => {
  const h = boot(t, { reduced: false }); h.clickGrass();
  h.w.document.getElementById("pet-reduce").click(); h.w.LoLPet.rebuild();
  assert.equal(h.state().input, "selected"); assert.equal(h.state().op, 1);
  h.pet().click(); await h.advance(3); assert.equal(h.state().bond.mealsAccepted, 1);
});

test("remount removes timers and controls, reloads bond but never resumes a gesture", async (t) => {
  const h = boot(t, { saved: bond(6) }); h.pet().click(); await h.advance(2.1); h.clickGrass();
  h.remount();
  assert.equal(h.w.document.querySelectorAll("#pet-interactions").length, 1);
  assert.equal(h.state().input, "none"); assert.equal(h.state().bond.firstTouch, true);
  h.w.LoLPet.destroy(); assert.equal(h.frames.size, 0); assert.equal(h.timers.size, 0);
  assert.equal(h.w.document.querySelectorAll("#pet-layer, #pet-interactions, #pet-sky").length, 0);
});

test("an unchanged frame writes nothing to the pet layers, while real changes still do", async (t) => {
  const h = boot(t), id = h.grass().dataset.foodId;
  let seq = 0; h.w.I18N = { t: (key) => `${seq}:${key}`, getLang: () => "en" };
  await h.advance(1);
  const drain = h.watchWrites(); await h.advance(1);
  assert.equal(drain(), 0, "idle quiet-clock frames repeat identical values");
  h.clickGrass(); assert.ok(drain() > 0);
  assert.equal(h.grass().getAttribute("aria-pressed"), "true"); assert.equal(h.grass().dataset.foodId, id);
  assert.equal(h.pet().getAttribute("aria-label"), "0:pet.offer");
  await h.advance(0.5); drain(); await h.advance(1);
  assert.equal(drain(), 0, "selected state is stable once the sprite has switched");
  seq = 1; await h.advance(0.2);
  assert.equal(h.pet().getAttribute("aria-label"), "1:pet.offer", "locale change reaches the label on the next frame");
  h.w.document.dispatchEvent(new h.w.KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  assert.equal(h.grass().getAttribute("aria-pressed"), "false"); assert.equal(h.pet().getAttribute("aria-label"), "1:pet.touch");
});
