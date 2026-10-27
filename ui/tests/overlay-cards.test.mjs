import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { runInContext } from "node:vm";
import { JSDOM } from "jsdom";

const read = name => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
const source = Object.fromEntries(["dom.js", "shared.js", "i18n.js", "overlay-control.js", "jungle-tracker.js", "overlay-cards.js", "overlay-cards.css"].map(name => [name, read(name)]));
const prefix = "settings.overlay.cards.";
// The production dictionary lives in i18n.js. These entries are added to it for this test.
const translations = {
  customize: ["Customize", "Anpassen", "Personalizar", "사용자 지정"],
  enabled: ["Enabled", "Aktiviert", "Activado", "활성화됨"],
  disabled: ["Disabled", "Deaktiviert", "Desactivado", "비활성화됨"],
  busy: ["Saving…", "Wird gespeichert…", "Guardando…", "저장 중…"],
  unknown: ["Unknown", "Unbekannt", "Desconocido", "알 수 없음"],
  failed: ["Could not save setting.", "Diese Einstellung konnte nicht gespeichert werden.", "No se pudo guardar este ajuste.", "이 설정을 저장하지 못했습니다."],
  itemsDescription: ["Shows your next item target and the gold still needed.", "Zeigt dein nächstes Itemziel und das noch fehlende Gold.", "Muestra tu próximo objeto objetivo y el oro que falta.", "다음 목표 아이템과 아직 필요한 골드를 표시합니다."],
  skillsDescription: ["Shows the recommended order for leveling your abilities.", "Zeigt die empfohlene Reihenfolge zum Steigern deiner Fähigkeiten.", "Muestra el orden recomendado para subir tus habilidades.", "스킬 레벨을 올리는 추천 순서를 표시합니다."],
  itemdiffDescription: ["Compares the item gold of both teams.", "Vergleicht das Itemgold beider Teams.", "Compara el oro en objetos de ambos equipos.", "양 팀의 아이템 골드를 비교합니다."],
  timersDescription: ["Shows dragon, Baron and champion respawn timers from live game data.", "Zeigt Drachen-, Baron- und Champion-Respawn-Timer aus den Live-Spieldaten.", "Muestra temporizadores de dragón, Barón y reaparición de campeones con datos de la partida.", "실시간 게임 데이터로 드래곤, 바론, 챔피언 부활 타이머를 표시합니다."],
  inhibitorsDescription: ["Shows inhibitor respawn countdowns on the minimap and in the timeline from live game events.", "Zeigt Inhibitor-Respawn-Countdowns auf der Minimap und in der Zeitachse aus Live-Spielereignissen.", "Muestra cuentas atrás de reaparición de inhibidores en el minimapa y en la línea de tiempo a partir de eventos de la partida.", "실시간 게임 이벤트를 바탕으로 미니맵과 타임라인에 억제기 재생성 카운트다운을 표시합니다."],
  augmentsDescription: ["Uses screen capture to show tier badges above observed augment choices.", "Zeigt per Bildschirmaufnahme Tier-Badges über erkannten Augment-Angeboten.", "Usa captura de pantalla para mostrar niveles sobre las opciones de aumentos observadas.", "화면 캡처로 관찰된 증강 선택지 위에 티어 배지를 표시합니다."],
  loadscreenDescription: ["Shows player statistics while the match is loading.", "Zeigt Spielerstatistiken, während die Partie lädt.", "Muestra estadísticas de jugadores mientras se carga la partida.", "게임을 불러오는 동안 플레이어 통계를 표시합니다."],
  junglerDescription: ["Estimates the enemy jungler's position from visible sightings after you opt in to screen capture.", "Schätzt nach deiner Freigabe zur Bildschirmaufnahme die Position des gegnerischen Junglers aus sichtbaren Sichtungen.", "Estima la posición del jungla rival a partir de avistamientos visibles tras autorizar la captura de pantalla.", "화면 캡처에 동의하면 화면에 보인 정보를 바탕으로 적 정글러의 위치를 추정합니다."],
  junglerIllustration: ["Top center panel with the last sighting; dashed estimated area on the minimap. An estimate, not a live position.", "Panel oben Mitte mit der letzten Sichtung; gestrichelter geschätzter Bereich auf der Minimap. Eine Schätzung, keine Live-Position.", "Panel arriba en el centro con el último avistamiento; área estimada discontinua en el minimapa. Estimación, no posición en vivo.", "위쪽 중앙 패널에 마지막 목격, 미니맵에 점선 추정 영역. 추정이며 실시간 위치가 아닙니다."],
};
const languages = ["en", "de", "es", "ko"];
const dictionary = Object.fromEntries(Object.entries(translations).map(([key, values]) => [prefix + key, Object.fromEntries(languages.map((lang, i) => [lang, values[i]]))]));
// Fullscreen info card copy in en, de, es and ko.
const fullscreenTranslations = {
  description: ["Companion draws in separate windows; windowed or borderless mode is recommended.", "Companion zeichnet in eigenen Fenstern; Fenster- oder Randlosmodus wird empfohlen.", "Companion se dibuja en ventanas independientes; se recomienda el modo ventana o sin bordes.", "Companion은 별도 창에 표시됩니다. 창 모드나 테두리 없는 모드를 권장합니다."],
  limit: ["Exclusive fullscreen can hide these windows. Native rendering in League is not supported by this feature.", "Exklusives Vollbild kann diese Fenster verdecken. Diese Funktion unterstützt keine native Darstellung in League.", "La pantalla completa exclusiva puede ocultar estas ventanas. Esta función no admite renderizado nativo en League.", "독점 전체 화면에서는 이 창이 가려질 수 있습니다. 이 기능은 League 내부 렌더링을 지원하지 않습니다."],
  preview: ["Not in the game: Companion draws in its own windows on top. Exclusive fullscreen can hide them. Not proof of fullscreen support.", "Nicht im Spiel: Companion zeichnet in eigenen Fenstern darüber. Exklusives Vollbild kann sie verdecken. Kein Vollbild-Funktionsnachweis.", "No en el juego: Companion dibuja en ventanas propias encima. La pantalla completa exclusiva puede ocultarlas. No prueba compatibilidad.", "게임 내부가 아님: Companion은 위에 별도 창으로 표시합니다. 독점 전체 화면에서는 가려질 수 있으며 지원을 증명하지 않습니다."],
  restart: ["Borderless and restore actions modify the existing game config only after your click. Restart League for changes to take effect.", "Randlos und Wiederherstellen ändern die vorhandene Spielkonfiguration nur nach deinem Klick. League neu starten, damit Änderungen wirksam werden.", "Las acciones de modo sin bordes y restauración cambian la configuración solo tras pulsarlas. Reinicia League para aplicar los cambios.", "버튼을 눌러야 테두리 없는 모드 설정이나 복원으로 게임 설정이 변경됩니다. 적용하려면 League를 다시 시작하세요."],
};
Object.assign(dictionary, Object.fromEntries(Object.entries(fullscreenTranslations).map(([key, values]) =>
  [`fullscreen.${key}`, Object.fromEntries(languages.map((lang, i) => [lang, values[i]]))])));
const ids = ["items", "skills", "itemdiff", "timers", "inhibitors", "augments", "loadscreen", "jungler", "wards", "aram-heal", "jungle-route"];
const anchorIds = ["items", "skills", "itemdiff", "timers", "inhibitors", "augments", "loadscreen", "jungler", "wards", "aramHeal", "jungleRoute"];
const toggleIds = ["item-progress-toggle", "skills-toggle", "itemdiff-toggle", "timers-toggle", "inhibitors-toggle", "mayhem-toggle", "ls-toggle", "jungle-enabled", "wards-toggle", "relic-enabled", "jungle-route-toggle"];
const captionIds = ["item-progress-preview-caption", "skills-preview-caption", "itemdiff-preview-caption", "timers-preview-caption", "inhibitors-preview-caption", "mayhem-preview-caption", "ls-preview-caption", "jungle-preview-caption", "wards-preview-caption", "relic-preview-caption", "jungle-route-preview-caption"];
const holdPanels = ["panel", "skills", "itemdiff", "timers", "inhibitors", "jungler", "wards", "jungle-route"];
const tick = async () => { for (let i = 0; i < 25; i++) await Promise.resolve(); };
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
function harness(initial = {}) {
  const dom = new JSDOM('<!doctype html><html lang="en"><body><div id="overlay-cards-host"></div></body></html>', { runScripts: "outside-only" });
  const w = dom.window, doc = w.document, storageEvents = new w.EventTarget();
  const values = new Map(Object.entries(initial)), queue = [];
  const calls = [], writes = [], logs = [], cycles = [];
  let flushImpl = async () => {}, overrideInvoke = null, inGame = false, fullscreen = false;
  let inlineCount = 0, controlCount = 0, flushCount = 0, forbidden = 0;
  function change(key, oldValue, newValue) {
    const event = new w.Event("change"); Object.assign(event, { key, oldValue, newValue }); storageEvents.dispatchEvent(event);
  }
  w.AppStorage = {
    getItem: key => values.get(key) ?? null,
    setItem(key, value) {
      const oldValue = values.get(key) ?? null;
      values.set(key, String(value)); queue.push({ key, oldValue, value: String(value) }); writes.push([key, String(value)]);
      change(key, oldValue, String(value));
    },
    removeItem(key) { const oldValue = values.get(key) ?? null; values.delete(key); change(key, oldValue, null); },
    addEventListener: (...args) => storageEvents.addEventListener(...args),
    removeEventListener: (...args) => storageEvents.removeEventListener(...args),
    async flush() {
      flushCount++;
      const pending = queue.splice(0);
      try { await flushImpl(); }
      catch (error) {
        for (const entry of pending.reverse()) {
          if (values.get(entry.key) !== entry.value) continue;
          if (entry.oldValue === null) values.delete(entry.key); else values.set(entry.key, entry.oldValue);
          change(entry.key, entry.value, entry.oldValue);
        }
        throw error;
      }
    },
  };
  for (const name of ["fetch", "setInterval", "requestAnimationFrame"]) w[name] = () => { forbidden++; throw new Error(`Unexpected ${name}`); };
  w.speechSynthesis = { speak() { forbidden++; }, cancel() { forbidden++; } };
  const evaluate = code => runInContext(code, dom.getInternalVMContext());
  evaluate(source["dom.js"]);
  evaluate(source["shared.js"] + "\nwindow.testLolData = LolData;");
  evaluate(source["i18n.js"] + "\nwindow.testI18n = I18N;");
  Object.assign(w.testI18n.DICT, dictionary);
  evaluate(source["overlay-control.js"]);
  w.overlayControl = w.OverlayControl.create();
  w.overlayControl.accept({ enabled: true, revision: 0 });
  const jungleListeners = new Set();
  const jungle = {
    snapshot: { config: { enabled: false, heatmapEnabled: true, calloutsEnabled: true, lostAfterSeconds: 15 }, status: "disabled", sessionKey: null },
    pending: false, error: null, saves: [],
    get() { return this.snapshot; }, getError: () => null,
    getConfigError() { return this.error; }, isPending() { return this.pending; },
    effectiveConfig() { return this.snapshot?.config ?? null; },
    isGameLive: () => false,
    onChange(callback) { jungleListeners.add(callback); return () => jungleListeners.delete(callback); },
    emit() { for (const callback of jungleListeners) callback(); },
    async setConfig(patch) {
      this.saves.push(patch); this.snapshot = { ...this.snapshot, config: { ...this.snapshot.config, ...patch } }; this.emit(); return this.snapshot;
    },
  };
  w.jungleTracker = jungle;
  const eventListeners = new Map();
  let listenerAdds = 0, listenerRemovals = 0;
  const ctx = {
    invoke(command, args) {
      calls.push({ command, args });
      if (overrideInvoke) {
        const result = overrideInvoke(command, args);
        if (result !== undefined) return result;
      }
      const defaults = { get_loadscreen_enabled: true, get_loadscreen_live_enabled: true, get_loadscreen_live_only_enabled: true };
      if (command === "set_overlay_control") return Promise.resolve({ enabled: args.enabled, revision: w.overlayControl.get().revision + 1 });
      return Promise.resolve(defaults[command]);
    },
    async listen(event, callback) {
      listenerAdds++;
      const set = eventListeners.get(event) || new Set(); set.add(callback); eventListeners.set(event, set);
      return () => { listenerRemovals++; set.delete(callback); };
    },
    getInGame: () => inGame, getFullscreenHint: () => fullscreen,
    renderInlinePreview: () => { inlineCount++; }, cycleSettingsPreview: direction => cycles.push(direction),
    log: value => logs.push(value), onControlStateChanged: () => { controlCount++; },
  };
  evaluate(source["overlay-cards.js"]);
  const cards = w.OverlayCards, host = doc.getElementById("overlay-cards-host");
  return {
    dom, w, doc, host, cards, ctx, values, calls, writes, logs, cycles, jungle, jungleListeners,
    get flushCount() { return flushCount; }, get forbidden() { return forbidden; },
    get inlineCount() { return inlineCount; }, get controlCount() { return controlCount; },
    get listenerAdds() { return listenerAdds; }, get listenerRemovals() { return listenerRemovals; },
    setInvoke(fn) { overrideInvoke = fn; }, setFlush(fn) { flushImpl = fn; },
    setGame(value) { inGame = value; }, setFullscreen(value) { fullscreen = value; },
    remote(key, value) { const old = values.get(key) ?? null; if (value === null) values.delete(key); else values.set(key, value); change(key, old, value); },
    emit(event, payload) { for (const callback of eventListeners.get(event) || []) callback({ payload }); },
    count(command) { return calls.filter(call => call.command === command).length; },
    click(id) { doc.getElementById(id).click(); },
    change(id, checked) { const input = doc.getElementById(id); input.checked = checked; input.dispatchEvent(new w.Event("change", { bubbles: true })); },
    mount() { cards.mount(host); }, async bind() { const result = cards.bind(ctx); await tick(); return result; },
    close() { w.dispatchEvent(new w.Event("pagehide")); w.close(); },
  };
}
function extension(h, id, extra = {}) {
  let enabled = false;
  return {
    id, titleKey: "overlay.panel.items", descriptionKey: prefix + "itemsDescription", toggleId: `${id}-toggle`,
    renderPreview(target, helpers) { target.appendChild(helpers.svgEl("0 0 280 120", [])); },
    readEnabled: () => enabled,
    writeEnabled: async value => { enabled = value; return enabled; }, ...extra,
  };
}
function assertUnique(doc) {
  const all = [...doc.querySelectorAll("[id]")].map(node => node.id);
  assert.equal(new Set(all).size, all.length, "all IDs are unique");
}

test("the five-method API mounts eleven synchronous cards without side effects or hidden legacy hosts", () => {
  const h = harness();
  try {
    assert.deepEqual(Object.keys(h.cards).sort(), ["bind", "define", "list", "mount", "refresh"]);
    assert.equal(h.host.children.length, 0);
    h.jungle.get = () => { throw new Error("Mount may not read native snapshots"); };
    h.jungle.isPending = () => { throw new Error("Mount may not inspect native pending state"); };
    h.cards.refresh();
    h.mount(); h.mount(); h.cards.refresh();
    assert.deepEqual(Array.from(h.cards.list(), def => def.id), ids);
    assert.equal(h.host.children[0].id, "overlay-globals");
    const grid = h.doc.getElementById("overlay-card-grid");
    assert.deepEqual(Array.from(grid.querySelectorAll(':scope > :not([data-overlay-info="true"])'), root => root.dataset.overlayCard), ids);
    assert.deepEqual(Array.from(grid.children, root => root.dataset.overlayCard), [...ids, "fullscreen"]);
    assert.equal(h.doc.querySelectorAll(".overlay-globals").length, 1);
    assertUnique(h.doc);
    for (const id of ["overlay-module-toggles", "overlay-hold-rows", "consum-toggle"]) assert.equal(h.doc.getElementById(id), null);
    for (const id of ["ls-calibration-on", "ls-calibration-scale", "ls-calibration-x", "ls-calibration-y", "ls-calibration-scale-value", "ls-calibration-x-value", "ls-calibration-y-value", "ls-calibration-preview", "ls-calibration-reset", "jungle-enabled-hint", "jungle-status", "jungle-heatmap", "jungle-callouts", "jungle-lost-after", "jungle-open-minimap", "jungle-detect", "jungle-calibration-status", "jungle-proposal", "jungle-proposal-text", "jungle-confirm", "jungle-discard"]) assert.ok(h.doc.getElementById(id), id);
    assert.equal(h.doc.querySelectorAll(".ls-field").length, 5);
    assert.equal(h.doc.getElementById("jungle-proposal").hidden, true);
    for (const def of h.cards.list()) def.renderPreview(h.doc.createElement("div"), { el: h.w.el, svgEl: h.w.svgEl, t: key => h.w.testI18n.t(key) });
    assert.equal(h.calls.length, 0); assert.equal(h.writes.length, 0); assert.equal(h.flushCount, 0); assert.equal(h.forbidden, 0);
    assert.throws(() => h.cards.mount(h.doc.createElement("div")), /already have a host/);
  } finally { h.close(); }
});

const fullscreenProxyIds = ["fullscreen-check", "fullscreen-apply-borderless", "fullscreen-restore"];
const fullscreenTargetIds = ["check-game-config", "apply-borderless", "restore-config"];
function legacyConfig(h) {
  const clicks = [];
  const targets = fullscreenTargetIds.map(id => {
    const target = h.doc.createElement("button"); target.id = id; target.type = "button";
    target.addEventListener("click", () => clicks.push(id)); h.doc.body.appendChild(target);
    return target;
  });
  const status = h.doc.createElement("span"); status.id = "config-status"; h.doc.body.appendChild(status);
  return { clicks, targets, status };
}

test("fullscreen is one terminal info artifact, never a module, hold or disclosure, even after late route definition", async () => {
  const h = harness();
  try {
    h.mount(); h.mount();
    const info = h.doc.getElementById("overlay-card-fullscreen"), grid = info.parentElement;
    assert.equal(h.doc.querySelectorAll('section.card.overlay-card[data-overlay-info="true"]').length, 1);
    assert.equal(info.dataset.overlayCard, "fullscreen"); assert.equal(grid.lastElementChild, info);
    assert.equal(info.getAttribute("aria-labelledby"), info.querySelector("h3").id);
    assert.equal(info.querySelector("h3").textContent, h.w.testI18n.t("settings.windowMode.fullscreen"));
    for (const key of ["description", "limit", "restart"]) {
      const label = info.querySelector(`[data-i18n="fullscreen.${key}"]`);
      assert.equal(label.textContent, fullscreenTranslations[key][0]);
      assert.equal(label.closest("[hidden], .overlay-card-details"), null);
    }
    const svg = info.querySelector("figure.settings-preview svg");
    assert.equal(svg.getAttribute("aria-hidden"), "true"); assert.equal(svg.getAttribute("focusable"), "false");
    assert.ok(svg.classList.contains("overlay-card-illustration"));
    assert.equal(svg.querySelectorAll("rect").length, 13);
    assert.equal(info.querySelector("figure button, figure input, figure a, figure [tabindex]"), null);
    assert.equal(info.querySelector('input, [role="switch"], [id*="toggle"], .hold-row, .overlay-card-customize, .overlay-card-details'), null);
    assert.equal(h.doc.getElementById("overlay-card-ult"), null);
    assert.deepEqual(Array.from(h.cards.list(), def => def.id), ids);
    assert.equal(h.cards.list().length, 11); assert.equal(grid.children.length, 12);
    assert.equal(info.previousElementSibling.dataset.overlayCard, "jungle-route");
    // Exactly eleven card switches, one per CardDef.toggleId; master and detail controls are not counted.
    for (const def of h.cards.list()) assert.equal(h.doc.querySelectorAll(`#${def.toggleId}`).length, 1, def.toggleId);
    assert.equal(h.doc.querySelectorAll(".hold-row").length, 8);
    assert.equal(h.doc.querySelectorAll(".overlay-card-customize").length, 11);
    const live = info.querySelector("#fullscreen-action-status");
    assert.equal(live.textContent, ""); assert.equal(live.getAttribute("role"), "status");
    assert.equal(live.getAttribute("aria-live"), "polite");
    fullscreenProxyIds.forEach((id, i) => {
      const proxy = h.doc.getElementById(id);
      assert.equal(proxy.tagName, "BUTTON"); assert.equal(proxy.type, "button");
      assert.ok(proxy.classList.contains("btn")); assert.ok(proxy.classList.contains(i === 1 ? "primary" : "secondary"));
      assert.equal(proxy.disabled, true);
    });
    assert.equal(h.doc.getElementById("fullscreen-apply-borderless").getAttribute("aria-describedby"), "fullscreen-restart fullscreen-limit");
    assert.equal(h.doc.getElementById("fullscreen-restore").getAttribute("aria-describedby"), "fullscreen-restart");
    await h.bind();
    const summary = h.doc.getElementById("overlay-preflight-modules").children[1];
    assert.equal(summary.textContent, h.w.testI18n.t("settings.preflight.modules").replace("{n}", "6"));
    // A later definition still lands before the info card; the info card never counts as a module.
    h.cards.define(extension(h, "late-extra", { readEnabled: () => true }));
    h.mount(); h.cards.refresh();
    assert.equal(h.cards.list().length, 12); assert.equal(grid.children.length, 13);
    assert.equal(grid.lastElementChild, info); assert.equal(info.previousElementSibling.dataset.overlayCard, "late-extra");
    assert.equal(summary.textContent, h.w.testI18n.t("settings.preflight.modules").replace("{n}", "7"));
    assert.equal(h.doc.querySelectorAll(".hold-row").length, 8);
    assertUnique(h.doc);
  } finally { h.close(); }
});

test("fullscreen passive lifecycle is inert; only explicit native-button activation reaches its exact legacy action", async () => {
  const h = harness(), legacy = legacyConfig(h);
  try {
    h.w.confirm = () => { throw new Error("Only the legacy restore handler may confirm"); };
    let restores = 0;
    legacy.targets[2].addEventListener("click", () => { restores++; });
    h.mount(); await h.bind();
    const proxies = fullscreenProxyIds.map(id => h.doc.getElementById(id));
    for (const lang of [...languages, "fr"]) {
      h.w.testI18n.setLang(lang); h.cards.refresh(); h.mount();
    }
    h.change("overlay-master-toggle", false); await tick();
    assert.equal(h.doc.getElementById("overlay-card-fullscreen").hidden, false);
    assert.ok(proxies.every(proxy => !proxy.disabled), "master never gates config opt-in");
    h.change("overlay-master-toggle", true); await tick();
    h.click("ov-preview"); await tick(); h.click("ov-move"); await tick();
    h.setFullscreen(true); h.setGame(true); h.cards.refresh();
    assert.deepEqual(legacy.clicks, []);
    const writes = h.writes.length, calls = h.calls.length;
    // jsdom does not emulate the browser's default Enter/Space action. The explicit
    // click below follows that key sequence. Real key presses are not covered here.
    proxies.forEach((proxy, i) => {
      proxy.focus();
      if (i > 0) {
        const key = i === 1 ? "Enter" : " ";
        proxy.dispatchEvent(new h.w.KeyboardEvent("keydown", { key, bubbles: true }));
        proxy.dispatchEvent(new h.w.KeyboardEvent("keyup", { key, bubbles: true }));
        assert.equal(legacy.clicks.length, i, "no custom key handler duplicates native activation");
      }
      proxy.click();
      assert.deepEqual(legacy.clicks, fullscreenTargetIds.slice(0, i + 1));
      assert.equal(h.doc.activeElement, proxy);
    });
    assert.equal(restores, 1); assert.equal(h.calls.length, calls); assert.equal(h.writes.length, writes);
    assert.equal(h.count("check_game_config"), 0); assert.equal(h.count("set_borderless_windowed"), 0);
    assert.equal(h.count("restore_game_config"), 0); assert.equal(h.count("get_native_overlay_status"), 0);
    assert.equal(h.forbidden, 0);
  } finally { h.close(); }
});

test("fullscreen proxies mirror only safe status and disabled state and recheck the legacy target at click time", async () => {
  const h = harness(), legacy = legacyConfig(h);
  try {
    legacy.targets[1].disabled = true; legacy.targets[2].remove();
    legacy.status.textContent = "Existing config status";
    h.mount(); await h.bind();
    const [check, apply, restore] = fullscreenProxyIds.map(id => h.doc.getElementById(id));
    const mirror = h.doc.getElementById("fullscreen-action-status");
    assert.equal(check.disabled, false); assert.equal(apply.disabled, true); assert.equal(restore.disabled, true);
    apply.click(); restore.click(); assert.deepEqual(legacy.clicks, []);
    assert.equal(mirror.textContent, "Existing config status");
    legacy.targets[1].disabled = false; legacy.targets[1].setAttribute("aria-busy", "true");
    legacy.status.firstChild.data = "Literal <img src=x onerror=alert(1)>";
    legacy.status.setAttribute("aria-busy", "true"); legacy.status.setAttribute("onclick", "alert(1)");
    await tick();
    assert.equal(apply.disabled, false); assert.equal(apply.getAttribute("aria-busy"), "true");
    assert.equal(mirror.textContent, legacy.status.textContent); assert.equal(mirror.children.length, 0);
    assert.equal(mirror.getAttribute("aria-busy"), "true"); assert.equal(mirror.getAttribute("onclick"), null);
    const nested = h.doc.createElement("strong"); nested.textContent = "New child status";
    legacy.status.replaceChildren(nested); await tick();
    assert.equal(mirror.textContent, "New child status"); assert.equal(mirror.children.length, 0);
    legacy.targets[1].removeAttribute("aria-busy"); legacy.status.removeAttribute("aria-busy"); await tick();
    assert.equal(apply.hasAttribute("aria-busy"), false); assert.equal(mirror.hasAttribute("aria-busy"), false);
    legacy.targets[0].disabled = true; check.click();
    assert.deepEqual(legacy.clicks, []); assert.equal(check.disabled, true);
    legacy.targets[0].disabled = false; await tick(); legacy.targets[0].remove(); check.click();
    assert.deepEqual(legacy.clicks, []); assert.equal(check.disabled, true);
    legacy.targets[1].disabled = true; await tick();
    assert.equal(apply.disabled, true);
    legacy.status.remove(); h.cards.refresh(); assert.equal(mirror.textContent, "");
    assert.equal(h.writes.length, 0);
  } finally { h.close(); }
});

test("fullscreen rebind owns one listener per proxy and one observer over the four sources, then pagehide disconnects", async () => {
  const h = harness(), legacy = legacyConfig(h);
  try {
    h.mount();
    const proxies = fullscreenProxyIds.map(id => h.doc.getElementById(id));
    const listeners = new Set();
    for (const proxy of proxies) {
      const add = proxy.addEventListener.bind(proxy), remove = proxy.removeEventListener.bind(proxy);
      proxy.addEventListener = (type, listener, ...args) => { if (type === "click") listeners.add(listener); add(type, listener, ...args); };
      proxy.removeEventListener = (type, listener, ...args) => { if (type === "click") listeners.delete(listener); remove(type, listener, ...args); };
    }
    const NativeObserver = h.w.MutationObserver, observers = [];
    h.w.MutationObserver = class extends NativeObserver {
      constructor(callback) { super(callback); this.targets = []; this.disconnected = false; observers.push(this); }
      observe(target, options) { this.targets.push(target.id); super.observe(target, options); }
      disconnect() { this.disconnected = true; super.disconnect(); }
    };
    await h.bind(); h.mount(); h.cards.refresh();
    assert.equal(listeners.size, 3); assert.equal(observers.length, 1);
    assert.deepEqual(observers[0].targets, [...fullscreenTargetIds, "config-status"]);
    await h.bind(); await h.bind();
    assert.equal(listeners.size, 3); assert.equal(observers.length, 3);
    assert.equal(observers.filter(observer => !observer.disconnected).length, 1);
    legacy.status.textContent = "Active owner"; await tick();
    const mirror = h.doc.getElementById("fullscreen-action-status");
    assert.equal(mirror.textContent, "Active owner");
    for (const proxy of proxies) proxy.click();
    assert.deepEqual(legacy.clicks, fullscreenTargetIds);
    // A mutation delivery already queued must not paint after pagehide either.
    legacy.status.textContent = "At disposal";
    h.w.dispatchEvent(new h.w.Event("pagehide"));
    const disposedText = mirror.textContent;
    legacy.status.textContent = "After disposal"; await tick();
    assert.equal(mirror.textContent, disposedText);
    assert.equal(listeners.size, 0); assert.ok(observers.every(observer => observer.disconnected));
    for (const proxy of proxies) {
      assert.equal(proxy.disabled, true);
      proxy.dispatchEvent(new h.w.MouseEvent("click", { bubbles: true }));
    }
    assert.deepEqual(legacy.clicks, fullscreenTargetIds);
    legacy.targets[0].click(); assert.equal(legacy.clicks.length, 4, "legacy listener is not owned or removed by the card");
  } finally { h.close(); }
});

test("fullscreen texts use the real en/de/es/ko and French-transform mechanism without replacing nodes or focus", async () => {
  const h = harness(), legacy = legacyConfig(h);
  try {
    h.mount(); await h.bind();
    const info = h.doc.getElementById("overlay-card-fullscreen"), check = h.doc.getElementById("fullscreen-check");
    check.focus(); legacy.status.textContent = "Main-owned status"; await tick();
    for (const lang of [...languages, "fr"]) {
      h.w.testI18n.setLang(lang); h.cards.refresh();
      for (const label of info.querySelectorAll("[data-i18n]")) {
        const key = label.dataset.i18n;
        assert.ok(h.w.testI18n.DICT[key], key); assert.notEqual(label.textContent, key);
        assert.equal(label.textContent, h.w.testI18n.t(key));
        if (key.startsWith("fullscreen.")) {
          const copy = fullscreenTranslations[key.slice("fullscreen.".length)];
          assert.equal(label.textContent, lang === "fr" ? h.w.testI18n.baguettify(copy[0]) : copy[languages.indexOf(lang)]);
        }
      }
      assert.equal(h.doc.getElementById("fullscreen-action-status").textContent, "Main-owned status");
      assert.equal(h.doc.getElementById(info.id), info); assert.equal(h.doc.activeElement, check);
    }
    assert.deepEqual(legacy.clicks, []); assert.equal(h.writes.filter(([key]) => key !== "uiLang_v1").length, 0);
  } finally { h.close(); }
});

test("every card provides named native switches, decorative previews, captions and complete disclosures", () => {
  const h = harness();
  try {
    h.mount();
    ids.forEach((id, i) => {
      const root = h.doc.querySelector(`[data-overlay-card="${id}"]`);
      assert.equal(root.tagName, "SECTION"); assert.ok(root.classList.contains("card"));
      assert.equal(root.children[0].tagName, "FIGURE"); assert.equal(root.children[1].tagName, "H2");
      assert.equal(root.children[2].className, "overlay-card-description");
      const svg = root.querySelector("figure svg");
      assert.equal(svg.getAttribute("viewBox"), "0 0 280 120");
      assert.equal(svg.getAttribute("aria-hidden"), "true"); assert.equal(svg.getAttribute("focusable"), "false");
      assert.equal(root.querySelector("figure input, figure button, figure a, figure [tabindex]"), null);
      // Every preview opens with the anchor text and the sample tag, in this order.
      assert.equal(svg.children[0].localName, "text"); assert.equal(svg.children[0].dataset.i18n, `settings.preview.anchor.${anchorIds[i]}`);
      assert.equal(svg.children[1].localName, "text"); assert.equal(svg.children[1].dataset.i18n, "settings.preview.sampleTag");
      assert.ok(root.querySelector(`#${captionIds[i]}`));
      const input = h.doc.getElementById(toggleIds[i]);
      assert.equal(input.type, "checkbox"); assert.equal(input.getAttribute("role"), "switch");
      assert.ok(root.querySelector(`label[for="${input.id}"]`));
      assert.equal(input.getAttribute("aria-labelledby"), root.querySelector("h2").id);
      for (const reference of input.getAttribute("aria-describedby").split(" ")) assert.ok(h.doc.getElementById(reference), reference);
      assert.notEqual(input.getAttribute("aria-checked"), "mixed");
      const customize = root.querySelector(".overlay-card-customize");
      assert.equal(customize.type, "button"); assert.equal(customize.getAttribute("aria-expanded"), "false");
      assert.equal(h.doc.getElementById(customize.getAttribute("aria-controls")).hidden, true);
      assert.equal(root.querySelector(".overlay-card-status").getAttribute("role"), "status");
    });
    const augment = h.doc.querySelector('[data-overlay-card="augments"] figure');
    const badges = [...augment.querySelectorAll("text")].filter(node => /^[SABCD–]$/.test(node.textContent));
    assert.equal(augment.querySelectorAll("text").length, 7);
    assert.deepEqual(badges.map(node => node.textContent), ["S", "S", "A"]);
    assert.deepEqual(badges.map(node => node.getAttribute("y")), ["99", "99", "99"]);
    assert.deepEqual(badges.map(node => node.getAttribute("x")), ["114", "172", "230"]);
    assert.deepEqual(badges.map(node => node.getAttribute("class")), ["preview-tier-s", "preview-tier-s", "preview-tier-a"]);
    assert.doesNotMatch(augment.querySelector("svg").textContent, /\bWR\b|\bPR\b|%/);
    const loadscreenSvg = h.doc.querySelector('[data-overlay-card="loadscreen"] figure svg');
    const slots = [...loadscreenSvg.querySelectorAll("rect")];
    assert.equal(slots.length, 16);
    for (const slot of slots) assert.ok(Number(slot.getAttribute("x")) + Number(slot.getAttribute("width")) <= 276);
    const accentLines = [...loadscreenSvg.querySelectorAll("line")];
    assert.equal(accentLines.length, 10);
    assert.ok(accentLines.every(node => node.getAttribute("class") === "preview-accent"));
    assert.deepEqual([...loadscreenSvg.querySelectorAll("text:not([data-i18n])")].map(node => node.textContent), ["M", "E2", "54%", "3/5", "3.4", "+.++."]);
    assert.equal(h.doc.querySelectorAll("#overlay-inline-preview").length, 1);
    assert.ok(h.doc.getElementById("overlay-inline-preview").closest(".overlay-card-details"));
    assert.ok(!h.doc.getElementById("jungle-enabled-hint").closest(".overlay-card-details"));
    assert.ok(!h.doc.getElementById("jungle-status").closest(".overlay-card-details"));
  } finally { h.close(); }
});

test("define accepts extensions at both lifetimes, rejects duplicates, and disposes exactly one subscription", async () => {
  const h = harness();
  try {
    let subscriptions = 0, disposals = 0;
    const custom = extension(h, "custom", { subscribe() { subscriptions++; return () => { disposals++; }; } });
    h.cards.define(custom); h.mount();
    assert.equal(h.doc.getElementById("overlay-card-custom-customize"), null);
    assert.equal(h.doc.getElementById("overlay-card-custom-details"), null);
    assert.equal(subscriptions, 0);
    const snapshot = h.cards.list(); snapshot.pop(); assert.equal(h.cards.list().length, ids.length + 1);
    assert.throws(() => h.cards.define(custom), /Duplicate/);
    assert.throws(() => h.cards.define(extension(h, "different", { toggleId: custom.toggleId })), /Duplicate/);
    assert.throws(() => h.cards.define({ id: "invalid" }), /Invalid/);
    await h.bind(); assert.equal(subscriptions, 1);
    h.click("overlay-card-items-customize");
    const oldRoot = h.doc.getElementById("overlay-card-items"), oldDetails = h.doc.getElementById("overlay-card-items-details");
    let laterSubscriptions = 0;
    h.cards.define(extension(h, "later", {
      renderDetails(target) { target.appendChild(h.doc.createElement("input")); },
      subscribe() { laterSubscriptions++; return () => {}; },
    }));
    assert.equal(laterSubscriptions, 1);
    assert.equal(h.doc.getElementById("overlay-card-items"), oldRoot);
    assert.equal(oldDetails.hidden, false);
    assert.equal(h.doc.querySelectorAll('[data-overlay-card="later"]').length, 1);
    h.change("later-toggle", true); await tick(); assert.equal(h.doc.getElementById("later-toggle").checked, true);
    h.cards.bind(h.ctx); await tick();
    assert.equal(subscriptions, 2); assert.equal(disposals, 1);
    // Exactly three native listeners per binding: move-mode, plus the relic consumer's
    // relic-timers and live listeners (live feeds the TTL status text).
    assert.equal(h.listenerAdds - h.listenerRemovals, 3);
    assert.equal(h.count("get_relic_timers_snapshot"), 2, "one hydration per binding, listener first");
    assert.equal(h.count("set_monitored_keys"), 1);
    assert.equal(h.count("set_augment_overlay_enabled"), 1);
    assert.equal(h.count("get_loadscreen_enabled"), 1);
    assert.equal(h.count("get_loadscreen_live_enabled"), 1);
    const writesBefore = h.writes.length;
    h.change("skills-toggle", false); await tick();
    assert.equal(h.writes.length - writesBefore, 1, "only the replacement DOM binder writes");
    h.w.dispatchEvent(new h.w.Event("pagehide"));
    assert.equal(disposals, 2); assert.equal(h.listenerAdds, h.listenerRemovals);
    assert.equal(h.jungleListeners.size, 0);
    assert.equal(h.doc.getElementById("overlay-card-items-details"), oldDetails);
  } finally { h.close(); }
});

test("immediate rebind dispatches deferred native initialization only through the current context", async () => {
  const h = harness();
  try {
    h.mount();
    const oldCalls = [], currentCalls = [];
    const context = calls => ({ ...h.ctx, invoke(command, args) {
      calls.push(command); return h.ctx.invoke(command, args);
    } });
    h.cards.bind(context(oldCalls));
    h.cards.bind(context(currentCalls));
    await tick();
    assert.deepEqual(oldCalls, []);
    for (const command of ["set_monitored_keys", "get_loadscreen_enabled", "get_loadscreen_live_enabled", "get_loadscreen_live_only_enabled", "set_augment_overlay_enabled"]) {
      assert.equal(currentCalls.filter(value => value === command).length, 1, command);
    }
    assert.equal(h.doc.getElementById("ls-toggle").disabled, false);
    assert.equal(h.doc.getElementById("ls-live-toggle").disabled, false);
  } finally { h.close(); }
});

test("a live write abandoned by rebind cannot lock the replacement owner's live controls", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const pending = deferred();
    h.setInvoke(command => command === "set_loadscreen_live_enabled" ? pending.promise : undefined);
    h.change("ls-live-toggle", false);
    assert.equal(h.doc.getElementById("ls-live-toggle").disabled, true);
    h.setInvoke(() => undefined);
    h.cards.bind(h.ctx); pending.resolve(); await tick();
    const live = h.doc.getElementById("ls-live-toggle");
    assert.equal(live.disabled, false); assert.equal(live.checked, true, "replacement rehydrates the authoritative value");
    assert.ok(h.count("get_loadscreen_live_enabled") >= 2);
    // A late success lands only after the replacement's hydration completes.
    const late = deferred();
    h.setInvoke(command => command === "set_loadscreen_live_enabled" ? late.promise : undefined);
    h.change("ls-live-toggle", false);
    h.setInvoke(() => undefined);
    h.cards.bind(h.ctx); await tick();
    late.resolve(); await tick();
    assert.equal(live.disabled, false); assert.equal(live.checked, true);
  } finally { h.close(); }
});

test("augment native rejection never rolls back a later foreign confirmation of the same value", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const pending = deferred();
    h.setInvoke(command => command === "set_augment_overlay_enabled" ? pending.promise : undefined);
    h.change("mayhem-toggle", true); await tick();
    h.remote("mayhemTier_v1", h.values.get("mayhemTier_v1"));
    pending.reject(new Error("capture denied")); await tick();
    assert.equal(h.doc.getElementById("mayhem-toggle").checked, true);
    assert.match(h.doc.getElementById("overlay-card-augments-status").textContent, /Could not save/);
  } finally { h.close(); }
});

test("authoritative subscription during a rejected write reconciles confirmed state and retains the failure", async () => {
  const h = harness();
  try {
    let value = false, notify;
    const pending = deferred();
    h.cards.define(extension(h, "racing", {
      readEnabled: () => value, writeEnabled: () => pending.promise,
      subscribe(callback) { notify = callback; return () => {}; },
    }));
    h.mount(); await h.bind(); h.change("racing-toggle", true);
    value = true; notify(); pending.reject(new Error("write failed")); await tick();
    const toggle = h.doc.getElementById("racing-toggle"), status = h.doc.getElementById("overlay-card-racing-status");
    assert.equal(toggle.checked, true); assert.equal(toggle.disabled, false);
    assert.match(status.textContent, /Enabled.*Could not save/);
    h.cards.refresh(); assert.equal(toggle.checked, true); assert.match(status.textContent, /Could not save/);
    notify(); assert.doesNotMatch(status.textContent, /Could not save/);
  } finally { h.close(); }
});

test("late native unlisten handles are disposed after pagehide without disposing shared controllers", async () => {
  const h = harness();
  try {
    const listener = deferred(); let disposals = 0;
    h.ctx.listen = () => listener.promise;
    h.mount(); h.cards.bind(h.ctx);
    h.w.dispatchEvent(new h.w.Event("pagehide"));
    listener.resolve(() => { disposals++; }); await tick();
    // move-mode, plus relic-timers and live from the heal card consumer: every late registration is disposed.
    assert.equal(disposals, 3);
    assert.equal(h.count("get_relic_timers_snapshot"), 0, "no hydration after pagehide");
    assert.equal(h.jungleListeners.size, 0);
    assert.equal(h.w.overlayControl.accept({ enabled: false, revision: 1 }), true, "the cards do not dispose the shared controller");
  } finally { h.close(); }
});

test("switch writes stay confirmed while busy, suppress double-change and roll back with persistent translated error", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const pending = deferred(); h.setFlush(() => pending.promise);
    const toggle = h.doc.getElementById("item-progress-toggle"), status = h.doc.getElementById("overlay-card-items-status");
    h.change(toggle.id, false);
    assert.equal(toggle.checked, true); assert.equal(toggle.disabled, true); assert.equal(toggle.getAttribute("aria-busy"), "true");
    assert.match(status.textContent, /Saving/);
    h.change(toggle.id, false); assert.equal(h.writes.filter(([key]) => key === "itemProgress_v1").length, 1);
    pending.reject(new Error("write denied")); await tick();
    assert.equal(toggle.checked, true); assert.equal(toggle.disabled, false); assert.equal(toggle.hasAttribute("aria-busy"), false);
    assert.match(status.textContent, /Could not save/);
    h.cards.refresh(); assert.match(status.textContent, /Could not save/);
    h.remote("uiLang_v1", "de"); assert.match(status.textContent, /konnte nicht gespeichert/);
    h.setFlush(async () => {}); h.change(toggle.id, false); await tick();
    assert.equal(toggle.checked, false); assert.doesNotMatch(status.textContent, /konnte nicht/);
    h.remote("itemProgress_v1", "1"); assert.equal(toggle.checked, true);
    assert.equal(h.values.get("itemProgress_v1"), "1");
  } finally { h.close(); }
});

test("extension setters confirm actual booleans, reject void results, and null is disabled unknown", async () => {
  const h = harness();
  try {
    let value = false, bad = false;
    h.cards.define(extension(h, "actual", { readEnabled: () => value, async writeEnabled() { value = false; return bad ? undefined : false; } }));
    h.cards.define(extension(h, "unknown", { readEnabled: () => null }));
    h.mount(); await h.bind();
    h.change("actual-toggle", true); await tick(); assert.equal(h.doc.getElementById("actual-toggle").checked, false);
    bad = true; h.change("actual-toggle", true); await tick();
    assert.match(h.doc.getElementById("overlay-card-actual-status").textContent, /Could not save/);
    const unknown = h.doc.getElementById("unknown-toggle");
    assert.equal(unknown.checked, false); assert.equal(unknown.disabled, true);
    assert.match(h.doc.getElementById("overlay-card-unknown-status").textContent, /Unknown/);
    assert.equal(unknown.hasAttribute("aria-checked"), false);
  } finally { h.close(); }
});

test("loadscreen getter failure remains unknown and live settings are a rollback-safe two-control transaction", async () => {
  const h = harness();
  try {
    h.setInvoke(command => command === "get_loadscreen_enabled" ? Promise.reject(new Error("offline")) : undefined);
    h.mount(); await h.bind();
    assert.equal(h.doc.getElementById("ls-toggle").checked, false); assert.equal(h.doc.getElementById("ls-toggle").disabled, true);
    assert.match(h.doc.getElementById("overlay-card-loadscreen-status").textContent, /Unknown.*Could not save/);
    const events = []; h.w.addEventListener("loading-view:enabled-changed", event => events.push(event.detail.enabled));
    const pending = deferred();
    h.setInvoke(command => command === "set_loadscreen_live_enabled" ? pending.promise : undefined);
    h.change("ls-live-toggle", false);
    assert.equal(h.doc.getElementById("ls-live-toggle").checked, true);
    assert.equal(h.doc.getElementById("ls-live-toggle").disabled, true);
    assert.equal(h.doc.getElementById("ls-live-only-toggle").disabled, true);
    h.change("ls-live-only-toggle", false); assert.equal(h.count("set_loadscreen_live_only_enabled"), 0);
    pending.reject(new Error("failed")); await tick();
    assert.equal(h.doc.getElementById("ls-live-toggle").checked, true);
    assert.equal(h.doc.getElementById("ls-live-only-toggle").checked, true); assert.deepEqual(events, []);
    h.setInvoke(null); h.change("ls-live-toggle", false); await tick();
    assert.equal(h.doc.getElementById("ls-live-only-toggle").checked, false);
    assert.equal(h.doc.getElementById("ls-live-only-toggle").disabled, true); assert.deepEqual(events, [false]);
    h.cards.bind(h.ctx); await tick();
    assert.equal(h.doc.getElementById("ls-toggle").checked, true); assert.equal(h.doc.getElementById("ls-toggle").disabled, false);
    h.change("ls-toggle", false); await tick(); assert.equal(h.doc.getElementById("ls-toggle").checked, false);
    assert.deepEqual(events, [false], "loadscreen window is not the live-page switch");
  } finally { h.close(); }
});

test("master changes never overwrite module choices and stale actions cannot revive UI after a revision change", async () => {
  const h = harness();
  try {
    h.mount(); const handle = await h.bind();
    const pending = deferred(); h.setInvoke(command => command === "preview_overlay" ? pending.promise : undefined);
    const action = handle.changeAction("preview");
    assert.equal(handle.canChangeAction("move"), false);
    h.w.overlayControl.accept({ enabled: false, revision: 4 });
    pending.resolve(); await action;
    assert.equal(h.doc.getElementById("ov-preview").textContent, h.w.testI18n.t("settings.preview"));
    assert.equal(h.doc.getElementById("ov-preview").disabled, true);
    assert.equal(h.writes.length, 0); assert.equal(h.doc.getElementById("item-progress-toggle").disabled, false);
    h.setInvoke(null); h.change("overlay-master-toggle", true); await tick();
    assert.equal(h.count("set_overlay_control"), 1); assert.equal(h.writes.length, 0);
    h.setGame(true); h.cards.refresh();
    assert.equal(handle.canChangeAction("preview"), false); assert.equal(handle.canChangeAction("move"), true);
    assert.equal(h.doc.getElementById("ov-preview").disabled, true);
    h.emit("move-mode", { on: true }); assert.equal(h.doc.getElementById("ov-move").textContent, h.w.testI18n.t("settings.moveSave"));
    await handle.changeAction("preview"); assert.equal(h.count("preview_overlay"), 1);
    await handle.changeAction("move"); assert.equal(h.count("set_overlay_move_mode"), 1);
  } finally { h.close(); }
});

test("eight distributed hold rows keep defaults, monitoring unions and hotkey conflict semantics", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    // Ward and inhibitor each get exactly one hold pair from the registry; heal has none and uses the timers hold.
    const panels = holdPanels;
    const rows = [...h.doc.querySelectorAll(".hold-row")]; assert.equal(rows.length, 8);
    assert.deepEqual(rows.map(row => row.dataset.panel), panels);
    rows.forEach((row, i) => {
      assert.equal(row.querySelector(".hold-mode").value, "hold");
      assert.equal(row.querySelector(".hold-key").value, "Tab");
      assert.equal(row.querySelector(".hold-key").getAttribute("aria-labelledby"), `hold-label-${panels[i]}`);
    });
    for (const id of ["augments", "loadscreen", "aram-heal"]) assert.equal(h.doc.querySelector(`[data-overlay-card="${id}"] .hold-row`), null);
    assert.deepEqual(Array.from(h.calls.find(call => call.command === "set_monitored_keys").args.keys), ["Tab"]);
    const previous = h.doc.getElementById("build-hotkey-previous"), next = h.doc.getElementById("build-hotkey-next");
    previous.value = "X"; previous.dispatchEvent(new h.w.Event("change")); await tick();
    next.value = "X"; next.dispatchEvent(new h.w.Event("change")); await tick();
    assert.equal(previous.value, ""); assert.equal(next.value, "X");
    assert.equal(h.doc.getElementById("build-hotkeys-status").textContent, h.w.testI18n.t("settings.hotkeys.conflict"));
    assert.deepEqual(Array.from(h.calls.filter(call => call.command === "set_monitored_keys").at(-1).args.keys), ["Tab", "X"]);
    const mode = rows[0].querySelector(".hold-mode"); mode.value = "always"; mode.dispatchEvent(new h.w.Event("change")); await tick();
    assert.equal(rows[0].querySelector(".hold-key").disabled, true);
    assert.equal(JSON.parse(h.values.get("overlayHold_v1")).panel.mode, "always");
    assert.ok([...next.options].some(option => option.value === "F12")); assert.ok([...next.options].some(option => option.value === "Z"));
    h.click("hk-cycle-prev"); h.click("hk-cycle-next"); assert.deepEqual(h.cycles, [-1, 1]);
    h.click("overlay-preflight-change"); assert.equal(h.doc.activeElement, mode);
    assert.equal(h.doc.getElementById("overlay-card-items-details").hidden, false);
    h.remote("overlayHold_v1", JSON.stringify({ panel: { mode: "hold", key: "C" } }));
    await tick();
    assert.equal(rows[0].querySelector(".hold-key").value, "C");
    assert.ok(Array.from(h.calls.filter(call => call.command === "set_monitored_keys").at(-1).args.keys).includes("C"));
  } finally { h.close(); }
});

test("JungleTracker remains the sole writer and checkbox owner while cards show confirmed pending/error state", async () => {
  const h = harness();
  let settings;
  try {
    h.mount();
    const originalAdd = h.w.addEventListener;
    h.w.addEventListener = undefined; h.w.eval(source["jungle-tracker.js"]); h.w.addEventListener = originalAdd;
    h.w.jungleTracker = h.jungle;
    await h.bind();
    settings = h.w.JungleTracker.bindSettings(h.doc, {
      controller: h.jungle, speechAvailable: () => false, canOpenMinimap: () => true,
      getInGame: () => false, storage: { read: () => ({}), write() {}, flush: async () => {} },
    });
    h.change("jungle-enabled", true); await tick(); assert.equal(h.jungle.saves.length, 1);
    h.change("jungle-heatmap", false); await tick(); assert.equal(h.jungle.saves.length, 2);
    h.change("jungle-callouts", true); await tick(); assert.equal(h.jungle.saves.length, 3);
    assert.equal(h.doc.getElementById("jungle-lost-after").disabled, true, "speech-unavailable guard is owned by the real binder");
    h.jungle.snapshot.config.enabled = false; h.jungle.pending = true; h.jungle.emit();
    assert.match(h.doc.getElementById("overlay-card-jungler-status").textContent, /Saving.*Disabled/);
    assert.equal(h.doc.getElementById("jungle-settings").getAttribute("aria-busy"), "true");
    h.jungle.pending = false; h.jungle.error = "denied"; h.jungle.emit();
    assert.match(h.doc.getElementById("overlay-card-jungler-status").textContent, /Disabled.*Could not save/);
    h.jungle.snapshot = null; h.jungle.emit();
    assert.equal(h.doc.getElementById("jungle-enabled").disabled, true);
    assert.match(h.doc.getElementById("overlay-card-jungler-status").textContent, /Unknown/);
    assert.equal(h.writes.some(([key]) => key === "jungleTracker_v1"), false);
    settings.dispose(); settings = null;
  } finally { settings?.dispose(); h.close(); }
});

test("augment capture synchronizes once in bind, writes after flush only, and reports native failure", async () => {
  const h = harness();
  try {
    h.mount(); assert.equal(h.count("set_augment_overlay_enabled"), 0);
    await h.bind(); assert.equal(h.count("set_augment_overlay_enabled"), 1);
    assert.equal(h.calls.find(call => call.command === "set_augment_overlay_enabled").args.enabled, false);
    const pending = deferred(); h.setFlush(() => pending.promise);
    h.change("mayhem-toggle", true);
    assert.equal(h.count("set_augment_overlay_enabled"), 1);
    assert.equal(h.doc.getElementById("mayhem-toggle").checked, false);
    pending.resolve(); await tick(); assert.equal(h.count("set_augment_overlay_enabled"), 2);
    assert.equal(h.doc.getElementById("mayhem-toggle").checked, true);
    h.setFlush(async () => {});
    h.setInvoke(command => command === "set_augment_overlay_enabled" ? Promise.reject(new Error("capture denied")) : undefined);
    h.change("mayhem-toggle", false); await tick();
    assert.match(h.doc.getElementById("overlay-card-augments-status").textContent, /Could not save/);
    assert.equal(h.doc.getElementById("mayhem-toggle").checked, true);
    const before = h.count("set_augment_overlay_enabled"); h.cards.refresh(); h.click("overlay-card-augments-customize");
    assert.equal(h.count("set_augment_overlay_enabled"), before);
    const notified = h.controlCount; h.remote("mayhemTier_v1", "1"); assert.ok(h.controlCount > notified);
    assert.doesNotMatch(h.doc.getElementById("overlay-card-augments-status").textContent, /Could not save/);
  } finally { h.close(); }
});

test("disclosure focus, language refresh and search-hidden state preserve all existing nodes", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const button = h.doc.getElementById("overlay-card-items-customize"), details = h.doc.getElementById("overlay-card-items-details");
    const root = h.doc.getElementById("overlay-card-items"), mode = details.querySelector(".hold-mode");
    button.click(); mode.focus(); assert.equal(button.getAttribute("aria-expanded"), "true");
    mode.dispatchEvent(new h.w.KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    assert.equal(details.hidden, true); assert.equal(h.doc.activeElement, button);
    button.click(); mode.focus(); button.click(); assert.equal(h.doc.activeElement, button);
    // Native buttons supply Enter/Space activation in a browser; jsdom has no default key activation.
    assert.equal(button.tagName, "BUTTON"); assert.equal(button.type, "button");
    button.click(); root.hidden = true;
    for (const lang of [...languages, "fr"]) {
      h.remote("uiLang_v1", lang); h.cards.refresh();
      assert.equal(h.doc.getElementById(root.id), root); assert.equal(h.doc.getElementById(details.id), details);
      assert.equal(root.hidden, true); assert.equal(details.hidden, false);
      assert.equal(button.textContent, h.w.testI18n.t(prefix + "customize"));
      for (const label of h.host.querySelectorAll("[data-i18n]")) {
        assert.ok(h.w.testI18n.DICT[label.dataset.i18n], label.dataset.i18n);
        assert.notEqual(label.textContent, label.dataset.i18n);
      }
    }
    h.setFullscreen(true); h.cards.refresh();
    assert.equal(h.doc.getElementById("overlay-preflight-fullscreen").children[1].textContent, h.w.testI18n.t("settings.preflight.fullscreenWarn"));
    assertUnique(h.doc);
  } finally { h.close(); }
});

test("detail controls preserve keys, defaults and remote hydration without taking over loading calibration", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const opacity = h.doc.getElementById("ov-alpha");
    assert.equal(opacity.value, "55"); assert.equal(opacity.min, "10"); assert.equal(opacity.max, "100"); assert.equal(opacity.step, "5");
    const previewCount = h.inlineCount;
    opacity.value = "75"; opacity.dispatchEvent(new h.w.Event("input")); await tick();
    assert.equal(h.values.get("overlayOpacity_v1"), "75");
    assert.equal(h.doc.getElementById("ov-alpha-val").textContent, "75"); assert.ok(h.inlineCount > previewCount);
    const icon = h.doc.querySelector('input[name="ovitem"][value="icon"]');
    icon.checked = true; icon.dispatchEvent(new h.w.Event("change")); await tick();
    assert.equal(h.values.get("overlayItemMode_v1"), "icon");
    const field = h.doc.querySelector('.ls-field[data-field="rank"]');
    assert.equal(field.checked, true); field.checked = false; field.dispatchEvent(new h.w.Event("change")); await tick();
    assert.equal(h.values.get("lsField_rank"), "0");
    h.remote("lsField_rank", "1"); assert.equal(field.checked, true);
    h.remote("overlayItemMode_v1", "name"); assert.equal(icon.checked, false);
    h.remote("overlayOpacity_v1", "35"); assert.equal(opacity.value, "35");
    const before = h.writes.length;
    h.change("ls-calibration-on", true);
    h.doc.getElementById("ls-calibration-scale").dispatchEvent(new h.w.Event("input"));
    h.click("ls-calibration-reset");
    assert.equal(h.writes.length, before, "only loading-view may bind calibration writes");
    assert.equal(h.values.has("loadingCalibration_v1"), false);
    const scale = h.doc.getElementById("ls-calibration-scale");
    assert.deepEqual([scale.min, scale.max, scale.step], ["25", "200", "1"]);
    for (const axis of ["x", "y"]) {
      const input = h.doc.getElementById(`ls-calibration-${axis}`);
      assert.deepEqual([input.min, input.max, input.step], ["-50", "50", "0.5"]);
    }
  } finally { h.close(); }
});

test("preflight counts the registry, including loadscreen, jungle and later definitions but never unknown", async () => {
  const h = harness();
  try {
    h.jungle.snapshot.config.enabled = true;
    h.cards.define(extension(h, "enabled-extra", { readEnabled: () => true }));
    h.cards.define(extension(h, "unknown-extra", { readEnabled: () => null }));
    h.mount(); await h.bind();
    const summary = h.doc.getElementById("overlay-preflight-modules").children[1];
    assert.equal(summary.textContent, h.w.testI18n.t("settings.preflight.modules").replace("{n}", "8"));
    h.cards.define(extension(h, "another", { readEnabled: () => true }));
    assert.equal(summary.textContent, h.w.testI18n.t("settings.preflight.modules").replace("{n}", "9"));
    assert.equal(h.doc.getElementById("ov-btn-row").parentElement.id, "overlay-globals");
    assert.equal(h.doc.getElementById("overlay-preflight").querySelector("section"), null);
  } finally { h.close(); }
});

test("route card: default off, broken values off, static preview, one Tab-hold pair, no provider/live access", async () => {
  const h = harness();
  try {
    const def = h.cards.list().find(d => d.id === "jungle-route");
    assert.deepEqual({ id: def.id, titleKey: def.titleKey, descriptionKey: def.descriptionKey, toggleId: def.toggleId },
      { id: "jungle-route", titleKey: "jungleRoute.title", descriptionKey: "jungleRoute.description", toggleId: "jungle-route-toggle" });
    assert.equal(def.readEnabled(), false, "missing preference stays off");
    for (const broken of ["", "true", "on", "0", "2", "yes"]) { h.values.set("jungleRoute_v1", broken); assert.equal(def.readEnabled(), false, broken); }
    h.values.set("jungleRoute_v1", "1"); assert.equal(def.readEnabled(), true);
    h.values.delete("jungleRoute_v1");
    h.mount();
    const root = h.doc.getElementById("overlay-card-jungle-route");
    const svg = root.querySelector("figure svg");
    const circles = [...svg.querySelectorAll("circle")], lines = [...svg.querySelectorAll("line")];
    assert.equal(circles.length, 3); assert.equal(lines.length, 2);
    // Only token classes and no hard-coded colors; the start circle uses the accent.
    assert.deepEqual(circles.map(c => c.getAttribute("class")), ["preview-accent", "preview-outline", "preview-outline"]);
    assert.ok(circles.every(c => !c.hasAttribute("stroke")));
    assert.deepEqual([...svg.querySelectorAll("text:not([data-i18n])")].map(n => n.textContent), ["1", "2", "3", "1", "2", "3"]);
    assert.equal(svg.querySelectorAll("text").length, 10);
    assert.doesNotMatch(svg.textContent, /%|:|\bWR\b|done|✓/i, "no percentages, clock or completion");
    const caption = h.doc.getElementById("jungle-route-preview-caption");
    assert.equal(caption.querySelector('[data-i18n="settings.preview.illustrative"]').textContent, h.w.testI18n.t("settings.preview.illustrative"));
    assert.equal(caption.querySelector('[data-i18n="settings.preview.jungleRoute"]').textContent, h.w.testI18n.t("settings.preview.jungleRoute"));
    assert.equal(caption.querySelector('[data-i18n="jungleRoute.static"]'), null);
    assert.equal(caption.closest("[hidden]"), null);
    const details = h.doc.getElementById("overlay-card-jungle-route-details");
    assert.equal(details.querySelectorAll(".hold-row").length, 1);
    assert.equal(details.querySelectorAll(".hold-mode").length, 1); assert.equal(details.querySelectorAll(".hold-key").length, 1);
    assert.equal(details.querySelector(".hold-row").dataset.panel, "jungle-route");
    assert.equal(details.querySelector(".hold-mode").value, "hold"); assert.equal(details.querySelector(".hold-key").value, "Tab");
    assert.equal(details.querySelector('[id*="calib"], [id*="minimap"]'), null, "no new calibration controls");
    await h.bind();
    assert.equal(h.doc.getElementById("jungle-route-toggle").checked, false);
    assert.equal(h.doc.getElementById("jungle-route-toggle").disabled, false);
    h.cards.refresh(); def.renderPreview(h.doc.createElement("div"), { el: h.w.el, svgEl: h.w.svgEl, t: key => h.w.testI18n.t(key) }); def.readEnabled();
    assert.equal(h.calls.filter(c => c.command === "get_jungle_route").length, 0);
    assert.equal(h.forbidden, 0);
    assert.equal(h.writes.filter(([key]) => key === "jungleRoute_v1").length, 0, "mount/bind/refresh never write the opt-in");
  } finally { h.close(); }
});

test("route switch confirms only after flush, stays busy, rolls back on flush reject and follows remote changes", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const toggle = h.doc.getElementById("jungle-route-toggle"), status = h.doc.getElementById("overlay-card-jungle-route-status");
    const pending = deferred(); h.setFlush(() => pending.promise);
    h.change(toggle.id, true);
    assert.equal(toggle.checked, false, "no optimistic success while saving");
    assert.equal(toggle.disabled, true); assert.equal(toggle.getAttribute("aria-busy"), "true");
    assert.match(status.textContent, /Saving/);
    // A busy state locks only its own switch.
    assert.equal(h.doc.getElementById("wards-toggle").disabled, false);
    h.change(toggle.id, true);
    assert.equal(h.writes.filter(([key]) => key === "jungleRoute_v1").length, 1, "double change suppressed");
    pending.reject(new Error("disk full")); await tick();
    assert.equal(h.values.has("jungleRoute_v1"), false, "storage rollback restores the missing value");
    assert.equal(toggle.checked, false); assert.equal(toggle.disabled, false);
    assert.match(status.textContent, /Could not save/);
    h.setFlush(async () => {});
    h.change(toggle.id, true); await tick();
    assert.equal(h.values.get("jungleRoute_v1"), "1"); assert.equal(toggle.checked, true);
    assert.doesNotMatch(status.textContent, /Could not save/);
    h.remote("jungleRoute_v1", "0"); assert.equal(toggle.checked, false);
    h.remote("jungleRoute_v1", "1"); assert.equal(toggle.checked, true);
    h.remote("jungleRoute_v1", "garbage"); assert.equal(toggle.checked, false);
    assert.equal(h.calls.filter(c => c.command === "get_jungle_route").length, 0, "the card never fetches a route");
    // The hold pair writes only overlayHold_v1['jungle-route'].
    const mode = h.doc.querySelector('#overlay-card-jungle-route-details .hold-mode');
    mode.value = "always"; mode.dispatchEvent(new h.w.Event("change")); await tick();
    assert.deepEqual(JSON.parse(h.values.get("overlayHold_v1"))["jungle-route"], { mode: "always", key: "Tab" });
    assert.equal(h.doc.querySelector('#overlay-card-jungle-route-details .hold-key').disabled, true);
    // pagehide drops the storage subscription; later remote changes no longer reach the switch.
    h.remote("jungleRoute_v1", "1"); assert.equal(toggle.checked, true);
    h.w.dispatchEvent(new h.w.Event("pagehide"));
    h.remote("jungleRoute_v1", "0"); assert.equal(toggle.checked, true);
  } finally { h.close(); }
});

test("inhibitor card: own switch default on, mount writes nothing, switch writes only inhibitors_v1 after flush", async () => {
  const h = harness();
  try {
    const def = h.cards.list().find(d => d.id === "inhibitors");
    assert.deepEqual({ id: def.id, titleKey: def.titleKey, descriptionKey: def.descriptionKey, toggleId: def.toggleId },
      { id: "inhibitors", titleKey: "overlay.panel.inhibitors", descriptionKey: prefix + "inhibitorsDescription", toggleId: "inhibitors-toggle" });
    assert.equal(def.readEnabled(), true, "missing inhibitors_v1 means on");
    h.values.set("timers_v1", "0");
    assert.equal(def.readEnabled(), true, "the getter never falls back to timers_v1");
    h.values.delete("timers_v1");
    h.mount(); await h.bind();
    const toggle = h.doc.getElementById("inhibitors-toggle"), timers = h.doc.getElementById("timers-toggle");
    assert.equal(toggle.checked, true); assert.equal(toggle.disabled, false);
    assert.equal(h.writes.filter(([key]) => key === "inhibitors_v1").length, 0, "mount/bind never write the inhibitor switch");
    const details = h.doc.getElementById("overlay-card-inhibitors-details");
    assert.equal(details.querySelectorAll(".hold-row").length, 1);
    assert.equal(details.querySelector(".hold-row").dataset.panel, "inhibitors");
    assert.equal(details.querySelector("#minimap-mode"), null, "calibration stays on the timers card");
    // In the browser, Space or a click fires exactly one change event.
    toggle.focus(); h.change(toggle.id, false); await tick();
    assert.deepEqual(h.writes.filter(([key]) => key === "inhibitors_v1" || key === "timers_v1"), [["inhibitors_v1", "0"]]);
    assert.equal(h.values.get("timers_v1") ?? null, null, "timers_v1 stays untouched");
    assert.equal(toggle.checked, false);
    h.change(timers.id, false); await tick();
    assert.equal(h.values.get("timers_v1"), "0");
    assert.equal(h.values.get("inhibitors_v1"), "0", "the timers switch never changes inhibitors_v1");
    h.change(toggle.id, true); await tick();
    assert.equal(h.values.get("inhibitors_v1"), "1");
    assert.equal(h.values.get("timers_v1"), "0", "the inhibitor switch never changes timers_v1");
    assert.equal(h.forbidden, 0);
  } finally { h.close(); }
});

test("inhibitor card: remote change updates only the inhibitor card, flush rejection rolls back", async () => {
  const h = harness();
  try {
    h.mount(); await h.bind();
    const toggle = h.doc.getElementById("inhibitors-toggle"), timers = h.doc.getElementById("timers-toggle");
    h.remote("inhibitors_v1", "0");
    assert.equal(toggle.checked, false); assert.equal(timers.checked, true);
    h.remote("inhibitors_v1", "1");
    assert.equal(toggle.checked, true);
    h.remote("timers_v1", "0");
    assert.equal(timers.checked, false); assert.equal(toggle.checked, true);
    const pending = deferred(); h.setFlush(() => pending.promise);
    h.change(toggle.id, false);
    assert.equal(toggle.checked, true, "no optimistic success while saving");
    assert.equal(toggle.disabled, true);
    pending.reject(new Error("write denied")); await tick();
    assert.equal(toggle.checked, true); assert.equal(toggle.disabled, false);
    assert.equal(h.values.has("inhibitors_v1"), true);
    assert.equal(h.values.get("inhibitors_v1"), "1", "rollback restores the confirmed value");
  } finally { h.close(); }
});

test("inhibitor and timer illustrations: terminal token classes only, timers card has no inhibitor row", () => {
  const h = harness();
  try {
    h.mount();
    const inhibitorSvg = h.doc.querySelector("#overlay-card-inhibitors figure svg");
    assert.ok(inhibitorSvg.children.length > 0);
    for (const child of inhibitorSvg.children) {
      const classes = child.getAttribute("class").split(/\s+/).filter(name => name.startsWith("preview-"));
      assert.equal(classes.length, 1, child.outerHTML);
      for (const forbidden of ["style", "fill", "stroke"]) assert.equal(child.hasAttribute(forbidden), false, `${forbidden} on ${child.outerHTML}`);
    }
    assert.deepEqual([...inhibitorSvg.querySelectorAll("text")].map(node => node.textContent).filter(value => /^\d+:\d\d$/.test(value)), ["0:28", "4:12"]);
    assert.equal(inhibitorSvg.querySelectorAll("text").length, 6);
    const timerSvg = h.doc.querySelector("#overlay-card-timers figure svg");
    assert.equal(timerSvg.querySelector('[data-i18n="settings.preview.inhibitor"]'), null);
    assert.deepEqual([...timerSvg.querySelectorAll("text")].map(node => node.textContent).filter(value => /^\d+:\d\d$/.test(value)), ["1:24", "3:10", "0:18"]);
    assert.equal(timerSvg.querySelectorAll("line").length, 3);
  } finally { h.close(); }
});

test("all twelve previews use token classes only and stay inside the 276 x 116 safe area", () => {
  const h = harness();
  try {
    h.mount();
    const svgs = [...h.doc.querySelectorAll(".overlay-card > figure.settings-preview > svg")];
    assert.equal(svgs.length, 12);
    for (const svg of svgs) {
      for (const child of svg.children) {
        const classes = (child.getAttribute("class") || "").split(/\s+/).filter(name => name.startsWith("preview-"));
        assert.equal(classes.length, 1, child.outerHTML);
        assert.notEqual(classes[0], "preview-line", child.outerHTML);
        for (const forbidden of ["style", "fill", "stroke", "stroke-dasharray"]) assert.equal(child.hasAttribute(forbidden), false, `${forbidden} on ${child.outerHTML}`);
      }
      for (const rect of svg.querySelectorAll("rect")) {
        const [x, y, width, height] = ["x", "y", "width", "height"].map(name => Number(rect.getAttribute(name)));
        assert.ok(x >= 0 && y >= 0 && x + width <= 276 && y + height <= 116, rect.outerHTML);
      }
    }
  } finally { h.close(); }
});

test("jungler preview shows an estimate area only, never a discrete observed position", () => {
  const h = harness();
  try {
    h.mount();
    const svg = h.doc.querySelector('[data-overlay-card="jungler"] figure svg');
    assert.equal(svg.querySelectorAll("path.preview-estimate").length, 1);
    assert.equal(svg.querySelectorAll("circle.preview-accent-fill").length, 0);
    assert.equal(svg.querySelector('[data-i18n="settings.preview.legend.lastSeen"]'), null);
  } finally { h.close(); }
});

test("CSS contract stays module-scoped, square, responsive, contrast-safe and focusable", () => {
  const css = source["overlay-cards.css"];
  assert.match(css, /#overlay-card-grid\s*\{[^}]*display:\s*grid;[^}]*grid-template-columns:\s*repeat\(2,\s*minmax\(0,\s*1fr\)\)/);
  assert.match(css, /@media\s*\(max-width:\s*899px\)[\s\S]*#overlay-card-grid\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/);
  assert.match(css, /\.overlay-card-details\[hidden\][\s\S]*\.overlay-card\[hidden\]\s*\{\s*display:\s*none\s*!important/);
  assert.match(css, /:focus-visible\s*\{\s*outline:\s*2px solid var\(--accent\);\s*outline-offset:\s*2px/);
  assert.match(css, /min-height:\s*24px/); assert.match(css, /height:\s*24px/);
  assert.match(css, /border:\s*1px solid var\(--off\)/);
  assert.match(css, /width:\s*100%;[\s\S]*height:\s*auto/);
  assert.doesNotMatch(css, /:root|linear-gradient|box-shadow:(?!\s*none)|border-radius:\s*[1-9]|@keyframes|animation:/);
  assert.doesNotMatch(source["overlay-cards.js"], /innerHTML|window\.I18N|setInterval|setTimeout|\.fetch\(/);
  assert.match(css, /\.preview-frame\s*\{\s*fill:\s*none;\s*stroke:\s*var\(--muted\);\s*stroke-width:\s*1\.5;/);
  assert.match(css, /\.preview-label\s*\{\s*font-size:\s*10px;\s*fill:\s*var\(--muted\);/);
  assert.match(css, /\.preview-estimate\s*\{[^}]*stroke-dasharray:\s*3 3/);
  assert.doesNotMatch(css, /\.preview-line\b/);
  assert.doesNotMatch(css, /\.preview-tier-[sa]-outline\b/);
  for (const suffix of Object.keys(translations)) for (const lang of languages) assert.ok(dictionary[prefix + suffix][lang]);
  const luminance = hex => {
    const c = hex.match(/\w\w/g).map(value => parseInt(value, 16) / 255).map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
    return c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
  };
  for (const color of ["FFFFFF", "8c8c8c", "848484", "FF4444", "e6e6e6", "b4b4b4", "8a8a8a", "767676"]) assert.ok((luminance(color) + 0.05) / 0.05 >= 4.5, `${color} on black`);
});
