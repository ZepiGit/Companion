// The native renderer switch. With overlayRenderer_v1 === "native" the webview
// pages must stop before they render anything, because the overlay process
// paints instead. The default (no key, or any other value) renders as before.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const read = (rel) => readFileSync(new URL(`../${rel}`, import.meta.url), "utf8");

function storage(value) {
  return {
    getItem(key) {
      return key === "overlayRenderer_v1" ? value : null;
    },
    setItem() {},
    addEventListener() {},
    removeEventListener() {},
  };
}

// Enough of the page's neighbours for the default branch to run to completion.
// The native branch must not touch any of it; `touched` records who was called.
// A stand-in for the panel modules. Only `create` matters, and only so the
// default branch can finish; the native branch must never reach one.
function moduleStub(name, touched) {
  return new Proxy(
    {},
    { get: (_target, prop) => (..._args) => (touched.push(`${name}.${String(prop)}`), moduleStub(name, touched)) },
  );
}

function overlaySandbox(value) {
  const touched = [];
  const element = new Proxy(
    {},
    {
      get: (_target, prop) => {
        if (prop === "style") return {};
        if (prop === "dataset") return {};
        if (prop === "classList") return { add() {}, remove() {}, toggle() {} };
        if (prop === "addEventListener" || prop === "removeEventListener") return () => {};
        if (prop === "setAttribute" || prop === "removeAttribute" || prop === "appendChild") return () => {};
        return () => element;
      },
    },
  );
  const sandbox = {
    touched,
    window: {
      __TAURI__: { event: { listen: () => touched.push("listen") }, core: { invoke() {} } },
      overlayControl: { isEnabled: () => false, onChange() {} },
      MinimapTimers: moduleStub("minimap", touched),
      MinimapGeometry: moduleStub("geometry", touched),
      JungleRoute: moduleStub("route", touched),
      JungleTracker: moduleStub("jungle", touched),
      jungleTracker: moduleStub("jungleController", touched),
      AugmentSelection: moduleStub("augments", touched),
      InhibitorTimers: moduleStub("inhibitors", touched),
      AramHealTimers: moduleStub("aram", touched),
      ItemDiff: moduleStub("itemdiff", touched),
      WardCounter: moduleStub("wards", touched),
      addEventListener() {},
      innerWidth: 1920,
      innerHeight: 1080,
    },
    document: {
      documentElement: { dataset: {}, style: { setProperty() {} } },
      getElementById: () => (touched.push("dom"), element),
      addEventListener() {},
    },
    AppStorage: storage(value),
    LolData: {
      load: () => touched.push("load"),
      OVERLAY_PANELS: [],
      readJSON: () => ({}),
      getJungleRouteEnabled: () => false,
      items: null,
    },
    performance: { now: () => 0 },
    console,
    setTimeout,
    clearTimeout,
    requestAnimationFrame: () => 0,
    cancelAnimationFrame() {},
  };
  sandbox.globalThis = sandbox;
  return sandbox;
}

function loadscreenSandbox(value) {
  const touched = [];
  const sandbox = {
    touched,
    window: {
      __TAURI__: {
        event: { listen: (name) => (touched.push(name), Promise.resolve()) },
        core: { invoke: () => Promise.resolve() },
      },
      overlayControl: { isEnabled: () => false, onChange() {} },
      addEventListener() {},
      innerWidth: 2560,
      innerHeight: 1440,
    },
    document: {
      documentElement: { dataset: {}, style: { setProperty() {} } },
      getElementById: () => (touched.push("dom"), { hidden: false, replaceChildren() {}, dataset: {} }),
    },
    AppStorage: storage(value),
    console,
    requestAnimationFrame: () => 0,
    cancelAnimationFrame() {},
  };
  sandbox.globalThis = sandbox;
  return sandbox;
}

function load(source, sandbox) {
  vm.runInContext(read(source), vm.createContext(sandbox), { filename: source });
  return sandbox;
}

test("overlay.js renders by default and renders nothing when the renderer is native", () => {
  assert.match(
    read("overlay.js"),
    /AppStorage\.getItem\("overlayRenderer_v1"\) === "native"/,
    "overlay.js checks the native renderer switch",
  );

  const rendered = load("overlay.js", overlaySandbox(null));
  assert.ok(rendered.touched.includes("load"), "the default renderer starts the overlay page");
  assert.ok(rendered.touched.includes("dom"), "the default renderer reads the DOM");

  const skipped = load("overlay.js", overlaySandbox("native"));
  assert.deepEqual(skipped.touched, [], "the native renderer renders nothing in the webview");
});

test("loadscreen.js renders by default and renders nothing when the renderer is native", () => {
  assert.match(
    read("loadscreen.js"),
    /AppStorage\.getItem\("overlayRenderer_v1"\) === "native"/,
    "loadscreen.js checks the native renderer switch",
  );

  const rendered = load("loadscreen.js", loadscreenSandbox("webview"));
  assert.deepEqual(rendered.touched, ["dom", "loading-screen"], "the default renderer subscribes");

  const skipped = load("loadscreen.js", loadscreenSandbox("native"));
  assert.deepEqual(skipped.touched, [], "the native renderer renders nothing in the webview");
});
