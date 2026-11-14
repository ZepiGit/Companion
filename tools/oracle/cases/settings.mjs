// Golden cases for the `settings_model` module of companion-core: the two
// settings behaviours of ui/main.js whose logic is not a one-liner.
//
//   gameConfig  the real click handlers of the config writer (the block
//               between "---- Overlay Settings: game config ----" and
//               "---- Accessibility: Keyboard shortcuts help", the same anchors
//               ui/tests/game-config.test.mjs uses) on minimal fake elements:
//               status text and colour, the invoke order, confirm and alert
//               traffic, and the shared busy state.
//   subtabs     the settings sub-tab block (from "Design and general companion
//               behavior have their own tabs" up to LolData.load): the saved
//               tab with its v2/v1 migration, the roving keyboard handling and
//               the persisted choice.
//
// Both blocks run in a private sandbox per case with the real ui/i18n.js, so
// the recorded texts are the dictionary's. The language is the case input
// (uiLang_v1 in the sandbox store). Rejections of `invoke` are plain strings,
// the shape Tauri rejects with for a Rust Err(String).
//
// Bridge op (tests/settings_model.rs dispatches on the case spec):
//   { op: "gameConfig", lang, answers, confirm, clicks, relang }
//   { op: "subtabs", seed, steps }

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const CASES_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(CASES_DIR, "..", "..", "..", "ui");
const I18N_SOURCE = readFileSync(join(UI_DIR, "i18n.js"), "utf8");
const MAIN_SOURCE = readFileSync(join(UI_DIR, "main.js"), "utf8");

function between(source, startMarker, endMarker) {
  const start = source.indexOf(startMarker);
  const end = source.indexOf(endMarker, start);
  if (start < 0 || end < 0) throw new Error(`block markers not found: ${startMarker}`);
  return source.slice(start, end);
}

const gameConfigSource = between(
  MAIN_SOURCE,
  "// ---- Overlay Settings: game config ----",
  "// ---- Accessibility: Keyboard shortcuts help",
);
const subtabSource = between(
  MAIN_SOURCE,
  "// Design and general companion behavior have their own tabs.",
  "\nLolData.load(",
);

function makeStore(seed = {}) {
  const store = { ...seed };
  return {
    store,
    AppStorage: {
      getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
      setItem: (key, value) => {
        store[key] = String(value);
      },
      removeItem: (key) => {
        delete store[key];
      },
    },
  };
}

function makeSandbox(extra, seed) {
  const { store, AppStorage } = makeStore(seed);
  const sandbox = {
    AppStorage,
    navigator: { language: "en_US" },
    console,
    Date: FixedDate,
    ...extra,
  };
  vm.createContext(sandbox);
  vm.runInContext(`${I18N_SOURCE}\nglobalThis.I18N = I18N;`, sandbox, { filename: "ui/i18n.js" });
  return { sandbox, store };
}

function makeAttrs() {
  const attrs = {};
  return {
    attrs,
    setAttribute: (name, value) => {
      attrs[name] = String(value);
    },
    getAttribute: (name) => (name in attrs ? attrs[name] : null),
    removeAttribute: (name) => {
      delete attrs[name];
    },
    hasAttribute: (name) => name in attrs,
  };
}

function makeButton() {
  const listeners = {};
  return {
    ...makeAttrs(),
    disabled: false,
    listeners,
    addEventListener: (type, handler) => {
      (listeners[type] ||= []).push(handler);
    },
  };
}

async function runGameConfig(spec) {
  const buttons = {
    check: makeButton(),
    apply: makeButton(),
    restore: makeButton(),
  };
  const status = { ...makeAttrs(), textContent: "", style: { color: "" } };
  const calls = [];
  const confirms = [];
  const alerts = [];
  let busy = null;
  const ariaOf = () => [buttons.check, buttons.apply, buttons.restore].map((b) => b.hasAttribute("aria-busy"));
  const invoke = (command) => {
    calls.push(command);
    if (!busy) {
      busy = {
        status: status.textContent,
        disabled: [buttons.check, buttons.apply, buttons.restore].map((b) => b.disabled),
        buttonAria: ariaOf(),
        statusAria: status.hasAttribute("aria-busy"),
      };
    }
    const answer = (spec.answers || {})[command];
    if (answer && "reject" in answer) return Promise.reject(answer.reject);
    return Promise.resolve(answer && "value" in answer ? answer.value : null);
  };
  const { sandbox } = makeSandbox(
    {
      checkGameConfigBtn: buttons.check,
      applyBorderlessBtn: buttons.apply,
      restoreConfigBtn: buttons.restore,
      configStatus: status,
      invoke,
      alert: (message) => alerts.push(message),
      confirm: (message) => {
        confirms.push(message);
        return spec.confirm !== false;
      },
    },
    { uiLang_v1: spec.lang },
  );
  vm.runInContext(gameConfigSource, sandbox, { filename: "ui/main.js#game-config" });

  const initial = {
    role: status.getAttribute("role"),
    live: status.getAttribute("aria-live"),
    text: status.textContent,
    calls: calls.length,
  };
  // Every click fires synchronously, like a burst of user clicks before the
  // first command settles; the handlers decide through the shared busy state.
  const pending = (spec.clicks || []).map((name) => buttons[name].listeners.click[0]());
  await Promise.all(pending);
  const relang = [];
  for (const lang of spec.relang || []) {
    sandbox.AppStorage.setItem("uiLang_v1", lang);
    vm.runInContext("renderGameConfigStatus()", sandbox);
    relang.push({ lang, status: status.textContent, calls: calls.length });
  }
  return {
    initial,
    calls,
    confirms,
    alerts,
    busy,
    status: status.textContent,
    color: status.style.color,
    after: {
      disabled: [buttons.check, buttons.apply, buttons.restore].map((b) => b.disabled),
      buttonAria: ariaOf(),
      statusAria: status.hasAttribute("aria-busy"),
    },
    relang,
  };
}

function runSubtabs(spec) {
  const names = ["overlay", "appear", "app"];
  let activeElement = null;
  const classes = (node) => ({
    toggle(name, on) {
      node.classOn[name] = on;
    },
  });
  const btns = names.map((name) => {
    const node = {
      ...makeAttrs(),
      dataset: { subtab: name },
      classOn: {},
      tabIndex: 0,
      focus: () => {
        activeElement = node;
      },
    };
    node.classList = classes(node);
    return node;
  });
  const panels = names.map((name) => {
    const node = { id: `subtab-${name}`, hidden: false, classOn: {} };
    node.classList = classes(node);
    return node;
  });
  const listeners = {};
  const nav = {
    querySelectorAll: () => btns,
    addEventListener: (type, handler) => {
      listeners[type] = handler;
    },
  };
  const document = {
    get activeElement() {
      return activeElement;
    },
    querySelectorAll: (selector) => (selector === ".subtab-panel" ? panels : []),
  };
  const { sandbox, store } = makeSandbox(
    { document, $: (id) => (id === "settings-subtabs" ? nav : null) },
    spec.seed || {},
  );
  vm.runInContext(subtabSource, sandbox, { filename: "ui/main.js#subtabs" });

  const snap = () => ({
    active: btns.filter((b) => b.classOn.active).map((b) => b.dataset.subtab),
    selected: btns.map((b) => b.getAttribute("aria-selected")),
    tabIndex: btns.map((b) => b.tabIndex),
    hidden: panels.map((p) => p.hidden),
    stored: Object.prototype.hasOwnProperty.call(store, "settingsSubtab_v3") ? store.settingsSubtab_v3 : null,
    focused: activeElement ? activeElement.dataset.subtab : null,
  });
  const snapshots = [snap()];
  for (const step of spec.steps || []) {
    if (step.op === "focus") {
      btns[names.indexOf(step.name)].focus();
    } else if (step.op === "click") {
      const btn = btns[names.indexOf(step.name)];
      listeners.click({ target: { closest: () => btn } });
    } else if (step.op === "key") {
      let prevented = false;
      listeners.keydown({ key: step.key, repeat: !!step.repeat, preventDefault: () => (prevented = true) });
      snapshots.push({ ...snap(), prevented });
      continue;
    }
    snapshots.push(snap());
  }
  return snapshots;
}

FixedDate.__settingsOracle = (spec) => (spec.op === "gameConfig" ? runGameConfig(spec) : runSubtabs(spec));

const LANGS = ["en", "de", "es", "ko", "fr"];
const found = { check_game_config: { value: true } };
const gameConfig = [];
const add = (id, spec) => gameConfig.push({ id, fn: "Date.__settingsOracle", args: [{ op: "gameConfig", ...spec }] });

add("initial-status-is-empty-and-live", { lang: "en", clicks: [] });
for (const [label, mode] of [
  ["fullscreen", 0], ["windowed", 1], ["borderless", 2],
  ["null", null], ["string-two", "2"], ["three", 3], ["true", true], ["float-one", 1.0],
]) {
  add(`check-mode-${label}`, {
    lang: "en",
    clicks: ["check"],
    answers: { ...found, get_game_window_mode: { value: mode } },
  });
}
add("check-config-missing", { lang: "en", clicks: ["check"], answers: { check_game_config: { value: false } } });
add("check-non-boolean-string", { lang: "en", clicks: ["check"], answers: { check_game_config: { value: "yes" } } });
add("check-non-boolean-null", { lang: "en", clicks: ["check"], answers: { check_game_config: { value: null } } });
add("check-non-boolean-number", { lang: "en", clicks: ["check"], answers: { check_game_config: { value: 7 } } });
add("check-first-command-rejects", { lang: "en", clicks: ["check"], answers: { check_game_config: { reject: "game.cfg not found" } } });
add("check-mode-command-rejects", {
  lang: "en",
  clicks: ["check"],
  answers: { ...found, get_game_window_mode: { reject: "WindowMode missing" } },
});
for (const [label, value] of [["true", true], ["false", false], ["null", null]]) {
  add(`apply-${label}`, { lang: "en", clicks: ["apply"], answers: { set_borderless_windowed: { value } } });
}
add("apply-rejects", { lang: "en", clicks: ["apply"], answers: { set_borderless_windowed: { reject: "read-only" } } });
add("restore-confirmed", { lang: "de", clicks: ["restore"], confirm: true });
add("restore-cancelled", { lang: "de", clicks: ["restore"], confirm: false });
add("restore-rejects", { lang: "en", clicks: ["restore"], confirm: true, answers: { restore_game_config: { reject: "no backup" } } });
add("busy-serializes-a-click-burst", {
  lang: "en",
  clicks: ["apply", "check", "restore", "apply"],
  answers: { set_borderless_windowed: { value: true } },
});
add("busy-burst-with-restore-first", {
  lang: "en",
  clicks: ["restore", "apply", "check"],
  confirm: true,
});
add("language-refresh-retranslates-the-stored-status", {
  lang: "en",
  clicks: ["check"],
  answers: { ...found, get_game_window_mode: { value: 1 } },
  relang: ["de", "es", "ko", "fr", "en"],
});
for (const lang of LANGS) {
  add(`apply-applied-in-${lang}`, { lang, clicks: ["apply"], answers: { set_borderless_windowed: { value: true } } });
}

const subtabs = [];
const addSubtab = (id, spec) => subtabs.push({ id, fn: "Date.__settingsOracle", args: [{ op: "subtabs", ...spec }] });

addSubtab("default-is-overlay", { seed: {}, steps: [] });
for (const name of ["overlay", "appear", "app"]) {
  addSubtab(`saved-${name}`, { seed: { settingsSubtab_v3: name }, steps: [] });
}
addSubtab("saved-unknown-falls-back", { seed: { settingsSubtab_v3: "bogus" }, steps: [] });
addSubtab("saved-empty-string-is-no-choice", { seed: { settingsSubtab_v3: "", settingsSubtab_v2: "design" }, steps: [] });
addSubtab("v2-design-migrates-to-appear", { seed: { settingsSubtab_v2: "design" }, steps: [] });
addSubtab("v2-general-migrates-to-overlay", { seed: { settingsSubtab_v2: "general" }, steps: [] });
addSubtab("v2-unknown-falls-through-to-v1", { seed: { settingsSubtab_v2: "other", settingsSubtab_v1: "general" }, steps: [] });
addSubtab("v1-general-migrates-to-appear", { seed: { settingsSubtab_v1: "general" }, steps: [] });
addSubtab("v1-champions-migrates-to-overlay", { seed: { settingsSubtab_v1: "champions" }, steps: [] });
addSubtab("v1-overlay-stays-overlay", { seed: { settingsSubtab_v1: "overlay" }, steps: [] });
addSubtab("v1-unknown-falls-back", { seed: { settingsSubtab_v1: "mystery" }, steps: [] });
addSubtab("v3-wins-over-legacy", { seed: { settingsSubtab_v3: "app", settingsSubtab_v2: "design" }, steps: [] });
addSubtab("click-selects-and-persists", { seed: {}, steps: [{ op: "click", name: "app" }, { op: "click", name: "appear" }] });
addSubtab("arrow-right-wraps-and-focuses", {
  seed: { settingsSubtab_v3: "app" },
  steps: [{ op: "focus", name: "app" }, { op: "key", key: "ArrowRight" }, { op: "key", key: "ArrowRight" }],
});
addSubtab("arrow-left-wraps", {
  seed: {},
  steps: [{ op: "focus", name: "overlay" }, { op: "key", key: "ArrowLeft" }, { op: "key", key: "ArrowLeft" }],
});
addSubtab("home-and-end-jump-to-the-edges", {
  seed: { settingsSubtab_v3: "appear" },
  steps: [{ op: "focus", name: "appear" }, { op: "key", key: "End" }, { op: "key", key: "Home" }],
});
addSubtab("auto-repeat-is-ignored", {
  seed: {},
  steps: [{ op: "focus", name: "overlay" }, { op: "key", key: "ArrowRight", repeat: true }],
});
addSubtab("other-keys-are-ignored", {
  seed: {},
  steps: [{ op: "focus", name: "overlay" }, { op: "key", key: "ArrowDown" }, { op: "key", key: "a" }],
});
addSubtab("keys-without-focus-on-a-subtab-are-ignored", {
  seed: {},
  steps: [{ op: "key", key: "ArrowRight" }],
});

export default {
  module: "settings",
  scripts: [],
  cases: [...gameConfig, ...subtabs],
};
