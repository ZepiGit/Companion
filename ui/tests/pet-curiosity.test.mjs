import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";
import { JSDOM } from "jsdom";

const source = readFileSync(new URL("../pet.js", import.meta.url), "utf8");

// Wie die bestehenden Browser-Skript-Tests: echte IIFE im jsdom-Kontext.
// Nur Layout und Zeit sind synthetisch; Planer, Raster und Posen laufen unverändert.
function boot(t, { settings = {}, reduced = false, query = "", noAnim = false } = {}) {
  const dom = new JSDOM('<!doctype html><main id="main"><button id="control">Control</button></main>', {
    url: `https://tauri.localhost/?pethour=12${query}`, runScripts: "outside-only", pretendToBeVisual: true,
  });
  t.after(() => dom.window.close());
  const w = dom.window;
  let now = 1000, nextId = 1, random = 0.5, hidden = false;
  const frames = new Map(), timers = new Map();
  const rect = (x, y, width, height) => ({ x, y, left: x, top: y, right: x + width, bottom: y + height, width, height });
  let obstacle = rect(200, 100, 80, 40), geometryReads = 0;
  Object.defineProperties(w.HTMLElement.prototype, {
    clientWidth: { get() { return this.id === "pet-layer" ? 480 : 0; } },
    clientHeight: { get() { return this.id === "pet-layer" ? 320 : 0; } },
  });
  w.HTMLElement.prototype.getBoundingClientRect = function () {
    geometryReads++;
    return this.id === "control" ? obstacle : rect(0, 0, 480, 320);
  };
  Object.defineProperty(w.document, "readyState", { get: () => "complete" });
  Object.defineProperty(w.document, "hidden", { get: () => hidden });
  w.document.documentElement.classList.toggle("no-anim", noAnim);
  w.HTMLCanvasElement.prototype.getContext = () => null;
  w.MutationObserver = class { observe() {} disconnect() {} };
  w.ResizeObserver = class { observe() {} disconnect() {} };
  w.matchMedia = () => ({ matches: reduced, addEventListener() {} });
  w.Math.random = () => random;
  w.requestAnimationFrame = (cb) => { const id = nextId++; frames.set(id, cb); return id; };
  w.cancelAnimationFrame = (id) => frames.delete(id);
  w.setTimeout = (cb, delay) => { const id = nextId++; timers.set(id, { cb, at: now + delay }); return id; };
  w.clearTimeout = (id) => timers.delete(id);
  w.setInterval = () => nextId++;
  w.localStorage.setItem("petSettings_v1", JSON.stringify({ e1: false, e4: false, e5: false, e6: false, horizon: false, ...settings }));
  w.AppStorage = { getItem: (key) => w.localStorage.getItem(key), setItem: (key, value) => w.localStorage.setItem(key, value), flush: async () => {} };
  vm.runInContext(readFileSync(new URL("../dom.js", import.meta.url), "utf8"), dom.getInternalVMContext());
  vm.runInContext(source, dom.getInternalVMContext(), { filename: "pet.js" });
  const pet = w.document.querySelector("#pet-layer > div:has(> i[data-k])");
  assert.ok(pet, "real pet sprite mounted");
  const sprite = () => pet.querySelector("i").dataset.k;
  const state = () => w.LoLPet.state();
  function step() {
    now += 50;
    for (const [id, timer] of [...timers]) if (timer.at <= now) { timers.delete(id); timer.cb(); }
    const pending = [...frames.values()]; frames.clear();
    for (const cb of pending) cb(now);
    assert.ok(frames.size <= 1, "at most one animation loop");
  }
  function until(predicate, seconds = 8) {
    for (let i = 0; i < seconds * 20; i++) { if (predicate()) return; step(); }
    assert.ok(predicate(), `condition not reached; sprite=${sprite()}, phase=${state().phase}`);
  }
  function enter() {
    until(() => sprite().startsWith("walk"));
    until(() => sprite() === "idle0");
    assert.equal(state().phase, "in");
  }
  return {
    w, pet, sprite, state, frames, timers, step, until, enter,
    geometryReads: () => geometryReads,
    random: (value) => { random = value; },
    advance: (seconds) => { for (let i = 0; i < seconds * 20; i++) step(); },
    hide: (value) => { hidden = value; w.document.dispatchEvent(new w.Event("visibilitychange")); },
    coverPet: () => { const s = state(); obstacle = rect(s.x - 60, s.y - 60, 120, 120); w.LoLPet.rebuild(); },
  };
}

for (const [name, random, expected, duration] of [
  ["looks both ways and gives a short wave", 0.88, ["curious", "wave1", "wave0", "idle0"], 2.6],
  ["briefly inspects its spot and settles", 0.99, ["curious", "inspect", "curious", "idle0"], 2.3],
]) {
  test(`Scuttler ${name} without leaving its safe footprint`, (t) => {
    const h = boot(t); h.enter(); h.random(random);
    h.until(() => h.sprite() === "curious", 2);
    const origin = h.state(), samples = [], signs = new Set();
    for (let i = 0; i < (duration - 0.05) * 20; i++) {
      samples.push(h.sprite());
      const s = h.state();
      assert.equal(s.x, origin.x); assert.equal(s.y, origin.y);
      assert.equal(s.layer, "fg"); assert.equal(s.op, 1);
      assert.ok(h.pet.style.transform.startsWith(`translate(${(s.x - 12).toFixed(1)}px, ${(s.y - 14).toFixed(1)}px)`), "no hop offset");
      signs.add(Math.sign(Number(/scaleX\(([^)]+)\)/.exec(h.pet.style.transform)[1])));
      h.step();
    }
    let at = 0;
    for (const pose of samples) if (pose === expected[at]) at++;
    assert.equal(at, expected.length, `expected pose sequence ${expected}, got ${[...new Set(samples)]}`);
    if (name.startsWith("looks")) assert.equal(signs.size, 2, "looks in both directions");
    assert.equal(h.w.document.querySelector("#pet-layer").style.pointerEvents, "none");
    assert.equal(h.w.document.querySelector("#pet-layer").getAttribute("aria-hidden"), "true");
  });
}

test("curiosity freezes while hidden and resumes on the same animation loop", (t) => {
  const h = boot(t); h.enter(); h.random(0.99); h.until(() => h.sprite() === "curious", 2);
  const before = h.pet.style.transform, sprite = h.sprite(), budget = h.state().budget.vis;
  h.hide(true); h.advance(10);
  assert.equal(h.frames.size, 0); assert.equal(h.sprite(), sprite);
  assert.equal(h.pet.style.transform, before); assert.equal(h.state().budget.vis, budget);
  h.hide(false); assert.equal(h.frames.size, 1);
  h.until(() => h.sprite() === "inspect", 2);
});

test("hidden pet defers geometry and rechecks newly covering controls before resuming", (t) => {
  const h = boot(t); h.enter();
  h.w.dispatchEvent(new h.w.Event("resize"));
  h.hide(true);
  const reads = h.geometryReads();
  h.coverPet();
  h.w.dispatchEvent(new h.w.Event("resize"));
  h.advance(1);
  assert.equal(h.geometryReads(), reads, "hidden updates must not read layout");
  h.hide(false);
  assert.ok(h.geometryReads() > reads, "resume must refresh collision geometry");
  assert.equal(h.state().phase, "off");
  assert.equal(h.state().op, 0, "newly covered position must fail closed before animation");
});

for (const [name, options, mode] of [
  ["disabled setting", { settings: { on: false } }, "off"],
  ["URL opt-out", { query: "&pet=off" }, "off"],
  ["system reduced motion", { reduced: true }, "static"],
  ["explicit reduced motion", { settings: { reduce: "on" } }, "static"],
  ["global animations disabled", { noAnim: true }, "static-quiet"],
]) test(`${name} prevents curiosity animation`, (t) => {
  const h = boot(t, options), sprite = h.sprite();
  h.random(0.99); h.advance(20);
  assert.equal(h.state().mode, mode); assert.equal(h.frames.size, 0); assert.equal(h.sprite(), sprite);
  assert.equal(h.state().op, mode === "off" ? 0 : 1);
});

test("a newly covering control interrupts curiosity and hides the pet when no escape is free", (t) => {
  const h = boot(t); h.enter(); h.random(0.99); h.until(() => h.sprite() === "curious", 2);
  h.coverPet();
  assert.equal(h.state().phase, "off"); assert.equal(h.state().op, 0);
});

for (const [freq, target] of [["rare", 0.45], ["normal", 0.65], ["often", 0.8]]) {
  test(`curiosity retains the ${freq} presence budget and eventually exits`, (t) => {
    const h = boot(t, { settings: { freq } }); h.enter(); h.random(0.99);
    h.until(() => h.sprite() === "curious", 2);
    h.until(() => h.state().phase === "off", 70);
    assert.equal(h.frames.size, 0);
    // Eintritt nutzt den kontrollierten Zufallswert 0.5: Ziel 47.5 s.
    const budget = h.state().budget;
    const elapsedOff = budget.off - 47.5 * (1 - target) / target *
      (1 + ((budget.vis + budget.behind) / (budget.vis + budget.behind + 1.5) - target) * 3);
    assert.ok(Math.abs(elapsedOff - 1.5) < 0.3, `frequency budget drift: ${elapsedOff}`);
  });
}
