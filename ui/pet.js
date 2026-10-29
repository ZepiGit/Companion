// Pixel pet for the main window only. Local relationship, voluntary interaction.
// Measures the real DOM occupancy (text, icons, controls, chrome, popovers), builds
// a 4 px grid, finds paths with A*, and never lets the crawler walk over content.
// Read-only toward League: no game data, no automation.
// Debug: ?pet=debug (occupancy map, path, HUD) · ?pet=off · ?pethour=2
(function () {
  "use strict";
  if (window.LoLPet) return;
  const q = new URLSearchParams(location.search);
  const DEBUG = q.get("pet") === "debug";
  const HOUR_OVERRIDE = q.has("pethour") ? Number(q.get("pethour")) : null;
  const KEY = "petSettings_v1";
  const BOND_KEY = "petBond_v1";
  const BOND_SCHEMA = 1;
  const DEF = { on: true, freq: "normal", bubbles: true, e1: true, e4: true, e5: true, e6: true, horizon: true, reduce: "auto" };
  const freshBond = () => ({ schemaVersion: BOND_SCHEMA, mealsAccepted: 0, firstTouch: false, milestones: { firstMeal: false, firstTouch: false, invitation: false } });
  // The loader provides AppStorage even when degraded, so no second browser store is used.
  const memory = new Map();
  const store = window.AppStorage || { isDegraded: true, getItem: (key) => memory.get(key) ?? null, setItem: (key, value) => memory.set(key, value), flush: async () => {} };
  let S = (() => { try { return { ...DEF, ...JSON.parse(store.getItem(KEY) || "{}") }; } catch { return { ...DEF }; } })();
  let storageStatus = store.isDegraded ? "memory" : "ready", bondWritable = true, writingBond = false, currentBondWrite = Promise.resolve();
  function readBond() {
    try {
      const value = store.getItem(BOND_KEY);
      if (value === null) return freshBond();
      const raw = JSON.parse(value);
      if (!raw || raw.schemaVersion !== BOND_SCHEMA || !Number.isSafeInteger(raw.mealsAccepted) || raw.mealsAccepted < 0 || typeof raw.firstTouch !== "boolean" || !raw.milestones || typeof raw.milestones !== "object" || Array.isArray(raw.milestones)) throw new Error("Unbekannte Erinnerung");
      for (const value of Object.values(raw.milestones)) if (typeof value !== "boolean") throw new Error("Ungültiger Meilenstein");
      return { ...raw, milestones: { ...freshBond().milestones, ...raw.milestones } };
    } catch { bondWritable = false; storageStatus = "invalid"; return freshBond(); }
  }
  let BOND = readBond();
  if (q.get("pet") === "off") S.on = false;
  const save = () => { try { store.setItem(KEY, JSON.stringify(S)); } catch (error) { console.warn("Begleiter-Einstellungen konnten nicht gespeichert werden", error); } };
  const bondStage = () => BOND.mealsAccepted >= 12 && BOND.firstTouch ? "connected" : BOND.mealsAccepted >= 6 ? "tame" : BOND.mealsAccepted >= 3 ? "familiar" : BOND.mealsAccepted >= 1 ? "skeptical" : "stranger";
  const bondStageLabel = () => t("pet.bond." + bondStage());
  const FEED_COOLDOWN = 30, TOUCH_COOLDOWN = 2;
  let destroyed = false, matchActive = false;
  const cleanup = [];
  const listenOn = (target, type, fn, options) => { target.addEventListener(type, fn, options); cleanup.push(() => target.removeEventListener(type, fn, options)); };

  // The pet.* keys live in ui/i18n.js. `const I18N` is not window.I18N, hence the typeof check.
  // Thought bubbles (THOUGHTS) stay DE/EN; other languages fall back to EN.
  const t = (k) => (typeof I18N !== "undefined" ? I18N.t(k) : k);
  const lang = () => (typeof I18N !== "undefined" ? I18N.getLang() : "en");

  const THOUGHTS = [
    { ctx: "quiet", de: "schön ruhig hier", en: "nice and quiet", g: "~" }, { ctx: "quiet", de: "kurze Pause", en: "tiny break", g: "…" }, { ctx: "quiet", de: "ich bin klein", en: "I am small", g: "·" }, { ctx: "quiet", de: "guter Platz", en: "good spot", g: "*" },
    { ctx: "quiet", de: "was liest du da?", en: "what are you reading?", g: "?" }, { ctx: "quiet", de: "bist du noch da?", en: "still there?", g: "?" }, { ctx: "quiet", de: "welcher Tag ist heute?", en: "what day is it?", g: "?" }, { ctx: "quiet", de: "summ summ", en: "hum hum", g: "~" },
    { ctx: "cheeky", de: "Mann, der ist echt schlecht in LoL", en: "Man this guy sucks at LoL", g: "…" },
    { ctx: "icon", de: "so viele Kästchen", en: "so many little boxes", g: "!" }, { ctx: "icon", de: "glitzert das?", en: "is that sparkly?", g: "?" }, { ctx: "icon", de: "hm, ein Bild", en: "hm, a picture", g: "·" }, { ctx: "icon", de: "darf ich gucken?", en: "may I look?", g: "?" }, { ctx: "icon", de: "was ist das?", en: "what's that?", g: "?" }, { ctx: "icon", de: "das leuchtet", en: "it glows", g: "!" },
    { ctx: "peek", de: "psst", en: "psst", g: "…" }, { ctx: "peek", de: "sieht mich wer?", en: "anyone see me?", g: "?" }, { ctx: "peek", de: "gut versteckt", en: "well hidden", g: "·" }, { ctx: "peek", de: "hihi", en: "hehe", g: "~" }, { ctx: "peek", de: "bin unsichtbar", en: "I'm invisible", g: "…" },
    { ctx: "cursor", de: "hallo, Cursor", en: "hello, cursor", g: "!" }, { ctx: "cursor", de: "du bist groß", en: "you are big", g: "!" }, { ctx: "cursor", de: "huch", en: "eek", g: "!" }, { ctx: "cursor", de: "hallo du", en: "hello you", g: "~" }, { ctx: "cursor", de: "nicht anfassen?", en: "no touching?", g: "?" },
    { ctx: "enter", de: "hallo!", en: "hello!", g: "!" }, { ctx: "enter", de: "da bin ich", en: "here I am", g: "·" }, { ctx: "enter", de: "bin wieder da", en: "I'm back", g: "~" }, { ctx: "enter", de: "Krabbelzeit", en: "crawl o'clock", g: "*" },
    { ctx: "exit", de: "bis gleich", en: "see you soon", g: "~" }, { ctx: "exit", de: "kurz weg", en: "be right back", g: "…" }, { ctx: "exit", de: "tschüss", en: "bye", g: "·" }, { ctx: "exit", de: "muss los", en: "gotta go", g: "!" },
    { ctx: "night", de: "spät noch wach?", en: "up late?", g: "?" }, { ctx: "night", de: "z…", en: "z…", g: "z" }, { ctx: "night", de: "die Sterne…", en: "the stars…", g: "·" }, { ctx: "night", de: "schlafenszeit?", en: "bedtime?", g: "?" },
    { ctx: "morning", de: "guten Morgen", en: "good morning", g: "~" }, { ctx: "morning", de: "früh heute", en: "early today", g: "·" },
    { ctx: "evening", de: "schöner Abend", en: "lovely evening", g: "~" }, { ctx: "evening", de: "es wird dunkel", en: "getting dark", g: "…" },
    { ctx: "plant", de: "mmh, Grünzeug", en: "mm, greens", g: "*" }, { ctx: "plant", de: "knabber knabber", en: "nibble nibble", g: "~" },
    { ctx: "rest", de: "gemütlich", en: "cozy", g: "~" }, { ctx: "rest", de: "kurz ausruhen", en: "resting a bit", g: "…" }, { ctx: "rest", de: "hmm~", en: "hmm~", g: "~" },
    { ctx: "firefly", de: "ein Lichtlein!", en: "a little light!", g: "!" }, { ctx: "firefly", de: "warte auf mich", en: "wait for me", g: "…" },
    { ctx: "poop", de: "ups", en: "oops", g: "…" }, { ctx: "poop", de: "hihi, ein Geschenk", en: "hehe, a gift", g: "~" }, { ctx: "poop", de: "das war ich nicht", en: "wasn't me", g: "·" },
  ];

  // Sprite compositor: 24 × 14 px, anchored at the feet center, facing left.
  const PW = 24, PH = 14;
  const COL = { "#": "#0b0b0b", o: "#ececec", "+": "#c3c3c3", "-": "#8c8c8c", w: "#ffffff", e: "#0b0b0b", ":": "#3c3c3c", ";": "#6f6f6f" };
  const SHELL = [[6, 4, "############"], [5, 5, "#oooooooooooo#"], [4, 6, "#oooooooooooooo#"], [3, 7, "#ooooooo+++++++++#"], [3, 8, "#oo+++++++++++++++#"], [3, 9, "#-----------------#"], [4, 10, "##################"]];
  const EYES = {
    open: [[5, 0, "##"], [10, 0, "##"], [4, 1, "#ew#"], [9, 1, "#ew#"], [5, 2, "##"], [10, 2, "##"], [6, 3, "#"], [11, 3, "#"]],
    wide: [[4, 0, "#ww#"], [9, 0, "#ww#"], [4, 1, "#ew#"], [9, 1, "#ew#"], [5, 2, "##"], [10, 2, "##"], [6, 3, "#"], [11, 3, "#"]],
    half: [[5, 1, "##"], [10, 1, "##"], [4, 2, "#e-#"], [9, 2, "#e-#"], [6, 3, "#"], [11, 3, "#"]],
    closed: [[4, 2, "####"], [9, 2, "####"], [6, 3, "#"], [11, 3, "#"]],
    curious: [[5, 0, "##"], [4, 1, "#ew#"], [5, 2, "##"], [6, 3, "#"], [10, 2, "##"], [9, 3, "#ew#"]],
    wink: [[10, 0, "##"], [4, 1, "####"], [9, 1, "#ew#"], [10, 2, "##"], [6, 2, "#"], [6, 3, "#"], [11, 3, "#"]],
  };
  const CLAW = {
    down: [[1, 6, "##"], [0, 7, "#oo"], [0, 8, "#oo"], [1, 9, "##"]],
    forward: [[0, 5, "##"], [0, 6, "#o"], [0, 7, "#oo"], [0, 8, "#oo"], [0, 9, "##"]],
    up: [[1, 2, "##"], [0, 3, "#oo#"], [1, 4, "#o#"], [2, 5, "#oo"], [3, 6, "##"]],
    shy: [[4, 0, "##"], [3, 1, "#oo#"], [3, 2, "#oo#"], [4, 3, "##"], [4, 4, "#"], [4, 5, "#"]],
  };
  const LEGSETS = { stand: [[-1, 0, 1], [0, 0, 0]], walk0: [[-2, 1, 0], [1, -1, 1]], walk1: [[-1, 0, 1], [0, 0, 0]], walk2: [[0, -1, 2], [-1, 1, -1]], walk3: [[-1, 0, 1], [0, 0, 0]] };
  function legs(kind) {
    const near = [6, 11, 16], far = [8, 13, 18], px = [];
    if (kind === "tucked") { far.forEach((bx) => px.push([bx, 11, ";"])); near.forEach((bx, i) => { px.push([bx, 11, ":"]); px.push([bx + (i - 1), 12, ":"]); }); return px; }
    if (kind === "rest") { near.forEach((bx, i) => { px.push([bx - 2 + (i - 1), 13, ":"]); px.push([bx + 1 + (i - 1), 13, ":"]); }); return px; }
    const [n, f] = LEGSETS[kind] || LEGSETS.stand;
    far.forEach((bx, i) => { px.push([bx, 11, ";"]); px.push([bx + f[i], 12, ";"]); });
    near.forEach((bx, i) => { const dx = n[i]; px.push([bx, 11, ":"]); px.push([bx + Math.round(dx / 2), 12, ":"]); px.push([bx + dx, 13, ":"]); });
    return px;
  }
  const POSES = {
    idle0: { eyes: "open", claw: "down", legs: "stand", dy: 0 }, idle1: { eyes: "open", claw: "down", legs: "stand", dy: 1 }, blink: { eyes: "closed", claw: "down", legs: "stand", dy: 0 },
    walk0: { eyes: "open", claw: "down", legs: "walk0", dy: 0 }, walk1: { eyes: "open", claw: "down", legs: "walk1", dy: 1 }, walk2: { eyes: "open", claw: "down", legs: "walk2", dy: 0 }, walk3: { eyes: "open", claw: "down", legs: "walk3", dy: 1 },
    inspect: { eyes: "open", claw: "forward", legs: "stand", dy: 0 }, curious: { eyes: "curious", claw: "down", legs: "stand", dy: 0 },
    happy0: { eyes: "open", claw: "up", legs: "stand", dy: 0 }, happy1: { eyes: "open", claw: "down", legs: "stand", dy: 1 }, wave0: { eyes: "open", claw: "up", legs: "stand", dy: 0 }, wave1: { eyes: "open", claw: "forward", legs: "stand", dy: 0 },
    shy: { eyes: "half", claw: "shy", legs: "stand", dy: 0 }, clean0: { eyes: "wink", claw: "up", legs: "stand", dy: 0 }, clean1: { eyes: "wink", claw: "shy", legs: "stand", dy: 0 },
    rest0: { eyes: "half", claw: "down", legs: "rest", dy: 2 }, rest1: { eyes: "half", claw: "down", legs: "rest", dy: 3 }, sleep0: { eyes: "closed", claw: "down", legs: "rest", dy: 2 }, sleep1: { eyes: "closed", claw: "down", legs: "rest", dy: 3 },
    startled: { eyes: "wide", claw: "up", legs: "tucked", dy: 0 }, nibble0: { eyes: "half", claw: "forward", legs: "stand", dy: 1 }, nibble1: { eyes: "half", claw: "down", legs: "stand", dy: 1 },
  };
  const FRAMES = {};
  function frame(key) {
    if (FRAMES[key]) return FRAMES[key];
    const p = POSES[key] || POSES.idle0, map = new Map(), put = (x, y, c) => { if (x >= 0 && x < PW && y >= 0 && y < PH) map.set(y * PW + x, c); };
    legs(p.legs).forEach(([x, y, c]) => put(x, y, c));
    [SHELL, EYES[p.eyes], CLAW[p.claw]].forEach((parts) => parts.forEach(([x0, y0, s]) => { for (let i = 0; i < s.length; i++) if (s[i] !== " ") put(x0 + i, y0 + p.dy, s[i]); }));
    return (FRAMES[key] = [...map.entries()].map(([k, c]) => `${k % PW}px ${Math.floor(k / PW)}px 0 0 ${COL[c]}`).join(","));
  }

  // Droppings sprite, 10 × 7. It lands only on the enemy champion (name or icon) and animates very subtly.
  const POOP = ["    ##    ", "   #oo#   ", "  #o+oo#  ", " #oooooo# ", "#oo+ooooo#", "#ooooo+oo#", " ######## "];
  const POOP_COL = { "#": "#2a1a0e", o: "#7a4a22", "+": "#a8703a" };
  const poopShadow = () => { const out = []; POOP.forEach((row, y) => { for (let x = 0; x < row.length; x++) if (row[x] !== " ") out.push(`${x}px ${y}px 0 0 ${POOP_COL[row[x]]}`); }); return out.join(","); };

  const L = {};
  function mount() {
    const st = document.createElement("style"); st.textContent = "@keyframes pet-glow{0%,100%{opacity:.3}50%{opacity:1}}@keyframes pet-stink{0%{transform:translateY(0);opacity:0}25%{opacity:.55}100%{transform:translateY(-6px);opacity:0}}"; document.head.appendChild(st);
    const sky = document.createElement("div"); sky.id = "pet-sky"; sky.setAttribute("aria-hidden", "true"); sky.style.cssText = "position:fixed;inset:0;z-index:0;pointer-events:none;overflow:hidden;"; document.body.insertBefore(sky, document.body.firstChild);
    // The backdrop sits above the body grid but below #main. #main gets position: relative
    // (no z-index), so all of its content, including text outside cards, paints above the backdrop in DOM order.
    const mainEl = document.getElementById("main"); if (mainEl && getComputedStyle(mainEl).position === "static") mainEl.style.position = "relative";
    const horizon = document.createElement("canvas"); horizon.style.cssText = "position:absolute;inset:0;width:100%;height:100%;image-rendering:pixelated;display:block;"; sky.appendChild(horizon);
    const tint = document.createElement("div"); tint.style.cssText = "position:absolute;inset:0;"; sky.appendChild(tint);
    const layer = document.createElement("div"); layer.id = "pet-layer"; layer.setAttribute("aria-hidden", "true"); layer.style.cssText = "position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:60;";
    const niche = document.createElement("div"); niche.style.cssText = "position:absolute;left:0;top:0;width:24px;height:16px;display:none;background:rgba(255,255,255,.05);border:1px solid rgba(255,255,255,.16);border-bottom:none;border-radius:12px 12px 0 0;";
    const plant = document.createElement("div"); plant.style.cssText = "position:absolute;left:0;top:0;width:1px;height:1px;display:none;box-shadow:4px 0 0 0 #8c8c8c,4px 1px 0 0 #8c8c8c,3px 2px 0 0 #8c8c8c,5px 2px 0 0 #6f6f6f,3px 3px 0 0 #8c8c8c,5px 3px 0 0 #6f6f6f,1px 4px 0 0 #6f6f6f,3px 4px 0 0 #8c8c8c,6px 4px 0 0 #6f6f6f,1px 5px 0 0 #6f6f6f,3px 5px 0 0 #8c8c8c,6px 5px 0 0 #6f6f6f,2px 6px 0 0 #6f6f6f,4px 6px 0 0 #8c8c8c,6px 6px 0 0 #6f6f6f,2px 7px 0 0 #3c3c3c,4px 7px 0 0 #3c3c3c,6px 7px 0 0 #3c3c3c;";
    const fly = document.createElement("div"); // display:none, not visibility:hidden: a hidden element still ticks its glow animation on the main thread every frame.
    fly.style.cssText = "position:absolute;left:0;top:0;width:2px;height:2px;background:#fff;display:none;animation:pet-glow 1.6s ease-in-out infinite;";
    const pet = document.createElement("div"); pet.style.cssText = "position:absolute;left:0;top:0;width:24px;height:14px;will-change:transform;opacity:0;";
    const px = document.createElement("i"); px.style.cssText = "position:absolute;left:0;top:0;width:1px;height:1px;display:block;background:transparent;"; pet.appendChild(px);
    const bubble = document.createElement("div"); bubble.style.cssText = "position:absolute;left:0;top:0;display:none;font-size:10px;line-height:13px;color:#0f0f0f;background:#ececec;border:1px solid #0b0b0b;box-shadow:0 0 0 1px #ececec;border-radius:50%;padding:7px 16px;max-width:128px;text-wrap:pretty;white-space:normal;";
    const hearts = document.createElement("div"); hearts.id = "pet-hearts"; hearts.setAttribute("aria-hidden", "true"); hearts.style.cssText = "position:absolute;inset:0;pointer-events:none;overflow:hidden;";
    const status = el("div", "sr-only"); status.id = "pet-status"; status.setAttribute("role", "status"); status.setAttribute("aria-live", "polite");
    const poop = document.createElement("div"); poop.style.cssText = "position:absolute;left:0;top:0;width:10px;height:7px;display:none;transition:opacity 1.4s ease;";
    const pp = document.createElement("i"); pp.style.cssText = "position:absolute;left:0;top:0;width:1px;height:1px;display:block;box-shadow:" + poopShadow() + ";"; poop.appendChild(pp);
    [[3, 0], [6, 1.3]].forEach(([x, delay]) => { const w = document.createElement("i"); w.style.cssText = `position:absolute;left:${x}px;top:-2px;width:1px;height:1px;display:block;background:#9a9a9a;animation:pet-stink 2.6s ease-out ${delay}s infinite;`; poop.appendChild(w); });
    layer.append(niche, plant, fly, hearts, poop, pet, bubble);
    const interactions = el("div"); interactions.id = "pet-interactions"; interactions.style.cssText = "position:fixed;inset:0;z-index:60;pointer-events:none;";
    const touch = el("button", "pet-target"); touch.id = "pet-touch"; touch.type = "button"; touch.hidden = true;
    const foodButtons = [0, 1].map((slot) => { const button = el("button", "pet-target pet-grass-target"); button.type = "button"; button.dataset.petGrass = String(slot); button.hidden = true; return button; });
    const plant2 = plant.cloneNode(false); layer.insertBefore(plant2, plant);
    const cue = el("div", "pet-cue"); cue.setAttribute("aria-hidden", "true"); cue.hidden = true; layer.appendChild(cue);
    const instructions = el("p", "sr-only", t("pet.instructions")); instructions.id = "pet-instructions";
    [...foodButtons, touch].forEach((button) => button.setAttribute("aria-describedby", instructions.id));
    interactions.append(...foodButtons, touch, instructions, status);
    document.body.appendChild(interactions);
    st.textContent += `
      #pet-interactions .pet-target{position:absolute;left:0;top:0;pointer-events:auto;touch-action:none;background:transparent;border:0;border-radius:0;padding:0;margin:0;min-width:0;min-height:0;box-shadow:none;transition:none;color:var(--text);cursor:pointer;-webkit-app-region:no-drag;}
      #pet-interactions .pet-target[hidden]{display:none!important;}
      #pet-interactions .pet-target:hover{background:transparent;filter:none;}
      #pet-interactions .pet-target:focus:not(:focus-visible){outline:none;}
      #pet-interactions .pet-target:focus-visible{outline:1px dashed var(--text);outline-offset:1px;}
      #pet-interactions .pet-grass-target{cursor:grab;}
      #pet-interactions .pet-grass-target[aria-pressed=true]{cursor:grabbing;}
      #pet-layer .pet-heart{position:absolute;width:1px;height:1px;pointer-events:none;}
      #pet-layer .pet-cue{position:absolute;width:20px;height:3px;border:1px solid #8c8c8c;border-top:0;pointer-events:none;}
      #pet-layer .pet-cue[data-ready=true]{border-color:#ececec;}
      #pet-status{pointer-events:none;}
    `;
    Object.assign(L, { style: st, interactions, touch, foodButtons, plants: [plant, plant2], cue, instructions });
    if (DEBUG) {
      const cv = document.createElement("canvas"); cv.style.cssText = "position:absolute;left:0;top:0;"; layer.appendChild(cv); L.canvas = cv;
      const hud = document.createElement("div"); hud.style.cssText = "position:absolute;right:8px;bottom:8px;max-width:360px;font:10px/1.4 Consolas,monospace;color:#ddd;background:rgba(0,0,0,.72);border:1px dashed #666;padding:6px 8px;white-space:pre-wrap;"; layer.appendChild(hud); L.hud = hud;
    }
    document.body.appendChild(layer);
    Object.assign(L, { sky, tint, horizon, layer, niche, plant, fly, pet, px, bubble, poop, hearts, status });
  }

  // Occupancy, read from the DOM.
  const CELL = 4, HARD_M = 2, SOFT_M = 6, QUIET_M = 12;
  const CTRL = "button,input,select,textarea,a,summary,[role=tab],[role=button],[role=radio],[role=option],[role=menuitem],label.switch-row,.qp-tile,.dd-btn";
  const MEDIA = "img,svg,canvas,video,progress";
  const POPOVER = ".champ-ac,.dd-list,.dashboard-toast,.tier-tooltip,[role=tooltip]";
  const MODAL = ".modal-backdrop,.customize-drawer,.side-drawer,[role=dialog],[aria-modal=true]";
  const inter = (a, b) => { if (!b) return a; const x0 = Math.max(a.x, b.x), y0 = Math.max(a.y, b.y), x1 = Math.min(a.x + a.w, b.x + b.w), y1 = Math.min(a.y + a.h, b.y + b.h); return x1 > x0 && y1 > y0 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null; };
  const hit = (a, b) => a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
  const grow = (r, m) => ({ x: r.x - m, y: r.y - m, w: r.w + 2 * m, h: r.h + 2 * m });
  let G = null, M = null, lastMeasureMs = 0;

  function measure() {
    const t0 = performance.now(); const layer = L.layer;
    const W = layer.clientWidth, H = layer.clientHeight; const k = layer.getBoundingClientRect().width / W || 1; L.k = k;
    const cv = (r) => ({ x: r.left / k, y: r.top / k, w: r.width / k, h: r.height / k });
    const hard = [], cards = [], media = []; let modal = false, dragging = false;
    const main = document.getElementById("main"); const mainR = main ? cv(main.getBoundingClientRect()) : { x: 72, y: 97, w: W - 72, h: H - 97 };
    const railEl = document.querySelector(".nav-rail"); const railR = railEl ? cv(railEl.getBoundingClientRect()) : { x: 0, y: 44, w: 72, h: H - 44 };
    const range = document.createRange(); const view = { x: 0, y: 0, w: W, h: H };
    if (main && main.scrollHeight > main.clientHeight + 1) hard.push({ x: mainR.x + mainR.w - 12, y: mainR.y, w: 12, h: mainR.h });
    const walk = (el, clip) => {
      if (el === L.layer || el === L.sky || el === L.interactions || el.id === "app-loading-screen") return;
      if (el.hidden || el.classList.contains("sr-only")) return;
      const cs = getComputedStyle(el); if (cs.display === "none" || cs.visibility === "hidden") return;
      const r = cv(el.getBoundingClientRect()); if (r.w <= 0 && r.h <= 0 && !el.childElementCount) return;
      const fixed = cs.position === "fixed"; const c = inter(r, fixed ? view : clip); if (!c && !el.childElementCount) return;
      if (el.classList.contains("dragging")) dragging = true;
      if (el.matches(MODAL)) { if (c) { hard.push(grow(c, 8)); modal = true; } return; }
      if (el.matches(POPOVER)) { if (c) hard.push(grow(c, 8)); return; }
      if (el.id === "window-titlebar") { hard.push(r); return; }
      if (el.matches(MEDIA)) { if (c) { hard.push(c); media.push(c); } return; }
      if (el.matches(CTRL)) { if (c) hard.push(grow(c, el.matches(".tab") ? 4 : 8)); return; }
      if (el.classList.contains("card") && c && c.h >= 40 && r.y >= mainR.y - 1) cards.push({ ...c, el });
      let childClip = fixed ? view : clip; if (cs.overflow !== "visible" && !(cs.overflowX === "visible" && cs.overflowY === "visible")) childClip = inter(r, childClip) || { x: 0, y: 0, w: 0, h: 0 };
      for (const n of el.childNodes) {
        if (n.nodeType === 3) {
          if (!/\S/.test(n.nodeValue)) continue;
          range.selectNodeContents(n);
          // jsdom (used by the Node tests) has no Range.getClientRects.
          const rects = typeof range.getClientRects === "function" ? range.getClientRects() : [];
          for (const rr of rects) { const tr = inter(cv(rr), childClip); if (tr) hard.push(tr); }
        }
        else if (n.nodeType === 1) walk(n, childClip);
      }
    };
    // Without layout (minimized window, jsdom) there is nothing to measure. The DOM walk
    // would only cost time, and G.valid stays false below anyway.
    if (W > 0 && H > 0) for (const n of document.body.children) walk(n, view);
    const settingsTab = document.querySelector('.nav-rail .tab[data-tab="settings"]'); const stR = settingsTab ? cv(settingsTab.getBoundingClientRect()) : { x: 8, y: H - 70, w: 56, h: 55 };
    const niche = { x: Math.round(railR.x + (railR.w - 24) / 2), y: Math.round(stR.y - 16 - 16), w: 24, h: 16 };
    const plant = { x: Math.round(mainR.x + 4), y: Math.round(mainR.y + mainR.h * 0.55), w: 8, h: 8 };
    G = { W, H, mainR, railR, hard, cards, media, modal, dragging, niche, plant, poopTarget: poopTarget(cv) };
    M = buildGrid(G);
    G.nicheOk = M.count(niche.x, niche.y, niche.w, niche.h) === 0 && M.walkAt(niche.x + 12, niche.y + 16);
    G.plantOk = M.count(plant.x - 4, plant.y - 4, plant.w + 8, plant.h + 8) === 0 && M.walkAt(plant.x + 4, plant.y - 1);
    lastMeasureMs = performance.now() - t0;
    G.valid = W > 0 && H > 0 && M.walkList.length > 0;
    return G;
  }
  // Enemy champion in the context bar: the name ("... vs Caitlyn"), or without lane text, the last enemy icon in the VS chips.
  function poopTarget(cv) {
    const vs = document.getElementById("champ-vs");
    if (vs && !vs.hidden && vs.offsetParent) { for (const n of vs.childNodes) { if (n.nodeType !== 3) continue; const m = /\bvs\s+/i.exec(n.nodeValue); if (!m) continue; const rg = document.createRange(); rg.setStart(n, m.index + m[0].length); rg.setEnd(n, n.nodeValue.length); const r = rg.getBoundingClientRect(); if (r.width > 4) { const c = cv(r); return { x: c.x + c.w / 2, y: c.y, w: c.w, kind: "name" }; } } }
    const mu = document.getElementById("banner-matchup"); if (mu && !mu.hidden && mu.offsetParent) { const imgs = mu.querySelectorAll(".mu-side:last-child img, img"); const img = imgs[imgs.length - 1]; if (img) { const c = cv(img.getBoundingClientRect()); if (c.w > 8) return { x: c.x + c.w / 2, y: c.y, w: c.w, kind: "icon" }; } }
    return null;
  }
  function buildGrid(g) {
    const gw = Math.ceil(g.W / CELL), gh = Math.ceil(g.H / CELL), hard = new Uint8Array(gw * gh);
    g.hard.forEach((r) => { const x0 = Math.max(0, Math.floor(r.x / CELL)), x1 = Math.min(gw, Math.ceil((r.x + r.w) / CELL)), y0 = Math.max(0, Math.floor(r.y / CELL)), y1 = Math.min(gh, Math.ceil((r.y + r.h) / CELL)); for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) hard[y * gw + x] = 1; });
    const Sw = gw + 1, sat = new Int32Array(Sw * (gh + 1));
    for (let y = 1; y <= gh; y++) { let row = 0; for (let x = 1; x <= gw; x++) { row += hard[(y - 1) * gw + (x - 1)]; sat[y * Sw + x] = sat[(y - 1) * Sw + x] + row; } }
    const m = { gw, gh };
    m.count = (x, y, w, h) => { const x0 = Math.max(0, Math.floor(x / CELL)), y0 = Math.max(0, Math.floor(y / CELL)), x1 = Math.min(gw, Math.ceil((x + w) / CELL)), y1 = Math.min(gh, Math.ceil((y + h) / CELL)); if (x1 <= x0 || y1 <= y0) return 0; return sat[y1 * Sw + x1] - sat[y0 * Sw + x1] - sat[y1 * Sw + x0] + sat[y0 * Sw + x0]; };
    const walk = new Uint8Array(gw * gh), cost = new Uint8Array(gw * gh), walkList = [], quietList = [];
    for (let cy = 0; cy < gh; cy++) for (let cx = 0; cx < gw; cx++) {
      const ax = cx * CELL + 2, ay = Math.min(g.H, cy * CELL + CELL); if (ax - 12 < 0 || ax + 12 > g.W || ay - 14 < 0) continue;
      if (m.count(ax - 12 - HARD_M, ay - 14 - HARD_M, 24 + 2 * HARD_M, 14 + HARD_M + 1)) continue;
      const i = cy * gw + cx; walk[i] = 1; walkList.push(i);
      const soft = m.count(ax - 12 - SOFT_M, ay - 14 - SOFT_M, 24 + 2 * SOFT_M, 14 + 2 * SOFT_M) > 0; cost[i] = soft ? 3 : 1;
      if (!soft && m.count(ax - 12 - QUIET_M, ay - 14 - QUIET_M, 24 + 2 * QUIET_M, 14 + 2 * QUIET_M) === 0) quietList.push(i);
    }
    m.walk = walk; m.cost = cost; m.walkList = walkList; m.quietList = quietList;
    m.anchor = (i) => ({ x: (i % gw) * CELL + 2, y: Math.min(g.H, Math.floor(i / gw) * CELL + CELL) });
    m.cellOf = (x, y) => { const cx = Math.floor(x / CELL), cy = Math.floor((y - 1) / CELL); return cx < 0 || cy < 0 || cx >= gw || cy >= gh ? -1 : cy * gw + cx; };
    m.walkAt = (x, y) => { const i = m.cellOf(x, y); return i >= 0 && walk[i] === 1; };
    m.edges = { bottom: [], left: [], right: [] };
    for (let cx = 0; cx < gw; cx++) { const i = (gh - 1) * gw + cx; if (walk[i]) m.edges.bottom.push(i); }
    for (let cy = 0; cy < gh; cy++) { const iL = cy * gw + 3; if (walk[iL]) m.edges.left.push(iL); const iR = cy * gw + (gw - 4); if (walk[iR]) m.edges.right.push(iR); }
    m.lookouts = []; g.media.forEach((b) => { if (b.y < g.mainR.y || b.w < 16 || b.h < 16) return; [{ ax: b.x - 18, face: "R" }, { ax: b.x + b.w + 18, face: "L" }].forEach((o) => { const i = m.cellOf(o.ax, b.y + b.h); if (i >= 0 && walk[i]) m.lookouts.push({ i, face: o.face }); }); });
    m.hides = []; g.cards.forEach((c) => { if (c.y < g.mainR.y + 2 || c.w < 60) return;
      for (let ax = c.x + 20; ax <= c.x + c.w - 20; ax += 12) { const i = m.cellOf(ax, c.y - 1); if (i >= 0 && walk[i]) m.hides.push({ i, card: c, side: "top" }); }
      for (let ay = c.y + 30; ay <= c.y + c.h - 2; ay += 16) { let i = m.cellOf(c.x - 13, ay); if (i >= 0 && walk[i]) m.hides.push({ i, card: c, side: "left" }); i = m.cellOf(c.x + c.w + 13, ay); if (i >= 0 && walk[i]) m.hides.push({ i, card: c, side: "right" }); } });
    return m;
  }
  function astar(from, to) {
    const { gw, gh, walk, cost } = M; if (from < 0 || to < 0 || !walk[from] || !walk[to]) return null; if (from === to) return [from];
    const N = gw * gh, g = new Float32Array(N).fill(Infinity), prev = new Int32Array(N).fill(-1), closed = new Uint8Array(N), fs = new Float32Array(N);
    const tx = to % gw, ty = Math.floor(to / gw); const h = (i) => { const dx = Math.abs(i % gw - tx), dy = Math.abs(Math.floor(i / gw) - ty); return Math.max(dx, dy) + 0.4142 * Math.min(dx, dy); };
    const heap = []; const push = (i) => { heap.push(i); let k = heap.length - 1; while (k > 0) { const p = (k - 1) >> 1; if (fs[heap[p]] <= fs[heap[k]]) break; [heap[p], heap[k]] = [heap[k], heap[p]]; k = p; } };
    const pop = () => { const top = heap[0], last = heap.pop(); if (heap.length) { heap[0] = last; let k = 0; for (;;) { const l = 2 * k + 1, r = l + 1; let m = k; if (l < heap.length && fs[heap[l]] < fs[heap[m]]) m = l; if (r < heap.length && fs[heap[r]] < fs[heap[m]]) m = r; if (m === k) break; [heap[m], heap[k]] = [heap[k], heap[m]]; k = m; } } return top; };
    g[from] = 0; fs[from] = h(from); push(from); let steps = 0;
    while (heap.length && steps++ < 120000) {
      const cur = pop(); if (cur === to) break; if (closed[cur]) continue; closed[cur] = 1; const cx = cur % gw, cy = Math.floor(cur / gw);
      for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) { if (!dx && !dy) continue; const nx = cx + dx, ny = cy + dy; if (nx < 0 || ny < 0 || nx >= gw || ny >= gh) continue; const n = ny * gw + nx; if (!walk[n] || closed[n]) continue;
        if (dx && dy && (!walk[cy * gw + nx] || !walk[ny * gw + cx])) continue;
        const ng = g[cur] + cost[n] * (dx && dy ? 1.4142 : 1); if (ng < g[n]) { g[n] = ng; prev[n] = cur; fs[n] = ng + h(n); push(n); } }
    }
    if (prev[to] < 0) return null; const path = []; for (let i = to; i >= 0; i = prev[i]) { path.push(i); if (i === from) break; } return path.reverse();
  }
  const lineFree = (p, q2) => { const d = Math.hypot(q2.x - p.x, q2.y - p.y), n = Math.max(1, Math.ceil(d / 2)); for (let k = 1; k < n; k++) { const f = k / n; if (!M.walkAt(p.x + (q2.x - p.x) * f, p.y + (q2.y - p.y) * f)) return false; } return true; };
  const pathPoints = (cells) => { const pts = cells.map((i) => M.anchor(i)), out = [pts[0]]; let a = 0; while (a < pts.length - 1) { let b = Math.min(pts.length - 1, a + 40); while (b > a + 1 && !lineFree(pts[a], pts[b])) b--; out.push(pts[b]); a = b; } return out; };
  const nearestWalkable = (x, y, r) => { let best = -1, bd = Infinity; for (let dy = -r; dy <= r; dy += CELL) for (let dx = -r; dx <= r; dx += CELL) { const i = M.cellOf(x + dx, y + dy); if (i >= 0 && M.walk[i]) { const d = dx * dx + dy * dy; if (d < bd) { bd = d; best = i; } } } return best; };

  const s = { x: 0, y: 0, face: "L", layer: "fg", phase: "off", plan: [], cur: null, t: 0, last: 0, raf: 0, offTimer: 0, op: 0, hop: 0, flipT: 0, sprite: "idle0", inTarget: 45, inElapsed: 0, lastHide: -99, lastThought: -99, lastReact: -99, lastPoop: -60, lastAct: "", budget: { vis: 0, behind: 0, off: 0 }, simTime: 0, hideCard: null, hideSide: null, sessionStart: Date.now() };
  let cursor = null, fly = null, curPath = null, bubbleTimer = 0, paused = false;
  const log = []; const logMsg = (m) => { log.unshift(new Date().toLocaleTimeString("de-DE", { hour12: false }) + " " + m); if (log.length > 6) log.pop(); if (DEBUG) console.debug("[pet]", m); };
  const rnd = (a, b) => a + Math.random() * (b - a), pick = (a) => a[Math.floor(Math.random() * a.length)];
  const hourNow = () => { if (HOUR_OVERRIDE != null) return HOUR_OVERRIDE; const d = new Date(); return d.getHours() + d.getMinutes() / 60; };
  const daypart = () => { const h = hourNow(); return h >= 22 || h < 5 ? "night" : h < 9 ? "dawn" : h < 18 ? "day" : "dusk"; };
  const budgetTarget = () => ({ rare: 0.45, normal: 0.65, often: 0.8 })[S.freq] || 0.65;
  const speed = () => { const dp = daypart(); return 44 * (dp === "night" ? 0.8 : dp === "dusk" ? 0.9 : 1); };
  const tired = () => daypart() === "night" || Date.now() - s.sessionStart > 90 * 60000;
  const reducedMotion = () => S.reduce === "on" || (S.reduce === "auto" && matchMedia("(prefers-reduced-motion: reduce)").matches);
  const animOff = () => document.documentElement.classList.contains("no-anim");
  const mode = () => (!S.on || matchActive ? "off" : animOff() ? "static-quiet" : reducedMotion() ? "static" : "normal");

  const R = { food: [], nextFood: 1, spawn: 0, spawnAt: 60, input: null, action: null, active: 0,
    lastMeal: -Infinity, lastTouch: -Infinity, lastInvite: 0, approachArmed: true, suppressUntil: 0,
    timer: 0, lastClock: 0, hearts: [], message: "", hiddenAt: 0, reunion: false, focused: false, initialFood: false, arriving: false };
  if (Number.isFinite(BOND.lastMealAt)) R.lastMeal = -Math.max(0, (Date.now() - BOND.lastMealAt) / 1000);
  const bodyBox = () => ({ x: s.x - 12, y: s.y - 14, w: 24, h: 14 });
  function habitatAvailable() {
    return !destroyed && !matchActive && S.on && !paused && !document.hidden && G?.valid && !G.modal && !G.dragging;
  }
  function available() {
    return habitatAvailable() && s.op > 0 && s.layer === "fg" && M.walkAt(s.x, s.y);
  }
  function freeBox(box) {
    return G && box.x >= 0 && box.y >= 0 && box.x + box.w <= G.W && box.y + box.h <= G.H && M.count(box.x, box.y, box.w, box.h) === 0;
  }
  function targetBox(x, y) {
    const sizes = matchMedia("(pointer: coarse)").matches ? [44, 36, 28, 24] : [32, 28, 24];
    return sizes.map((size) => ({ x: Math.max(0, Math.min(G.W - size, x - size / 2)), y: Math.max(0, Math.min(G.H - size, y - size / 2)), w: size, h: size })).find(freeBox) || null;
  }
  const containsPoint = (box, x, y) => box && x >= box.x && x <= box.x + box.w && y >= box.y && y <= box.y + box.h;
  function announce(key) {
    R.message = key;
    if (L.status) L.status.textContent = t(key);
    refreshBondText();
  }
  function refreshBondText() {
    if (destroyed || !L.touch) return;
    L.touch.setAttribute("aria-label", t(R.input ? "pet.offer" : "pet.touch"));
    L.foodButtons.forEach((button) => button.setAttribute("aria-label", t("pet.grass")));
    L.instructions.textContent = t("pet.instructions");
    if (L.bondText) L.bondText.textContent = `${t("pet.bond.label")}: ${bondStageLabel()} · ${t("pet.meals").replace("{n}", BOND.mealsAccepted)}`;
    if (L.memoryText) {
      const keys = [BOND.mealsAccepted > 0 && "meal", BOND.firstTouch && "touch", BOND.milestones.invitation && "invitation"].filter(Boolean);
      L.memoryText.textContent = keys.length ? `${t("pet.milestones")}: ${keys.map((key) => t("pet.milestone." + key)).join(" · ")}` : "";
      L.memoryText.hidden = !keys.length;
    }
    if (L.notice) {
      const key = storageStatus === "invalid" ? "pet.invalidBond" : storageStatus === "error" ? "pet.storageError" : storageStatus === "memory" ? "pet.memoryOnly" : R.message;
      L.notice.textContent = key ? t(key) : "";
      L.notice.hidden = !key;
    }
  }
  async function persistBond(next) {
    if (!bondWritable || writingBond) return false;
    writingBond = true;
    let finished; currentBondWrite = new Promise((resolve) => { finished = resolve; });
    const serialized = JSON.stringify(next);
    try {
      store.setItem(BOND_KEY, serialized);
      try { await store.flush(); }
      catch (error) {
        // flush covers all keys. AppStorage rolls back only the key that failed.
        if (store.getItem(BOND_KEY) !== serialized) throw error;
      }
      BOND = next;
      storageStatus = store.isDegraded ? "memory" : "ready";
      return true;
    } catch (error) {
      storageStatus = "error";
      if (!destroyed) announce("pet.storageError");
      console.warn("Begleiter-Erinnerung nicht gespeichert", error);
      return false;
    } finally { writingBond = false; finished(); if (!destroyed) refreshBondText(); }
  }
  function stopIdle() {
    s.plan = []; s.cur = null; s.hop = 0; s.flipT = 0; curPath = null; hideBubble();
  }
  function ensureFood() {
    if (!S.e5 || R.initialFood || !habitatAvailable()) return;
    R.food.push({ id: String(R.nextFood++), slot: 0, reserved: false, pos: null });
    R.initialFood = true; R.spawn = 0;
  }
  function foodPosition(food) {
    if (food.pos && targetBox(food.pos.x + 4, food.pos.y + 4)) return food.pos;
    const base = G.plant;
    const candidates = [{ x: base.x + food.slot * 40, y: base.y }];
    for (const i of M.quietList) {
      const a = M.anchor(i);
      if (a.x >= G.mainR.x && a.y >= G.mainR.y && a.x < G.mainR.x + 90) candidates.push({ x: a.x - 4, y: a.y - 8 });
    }
    food.pos = candidates.find((p) => targetBox(p.x + 4, p.y + 4) && !hit(grow({ ...p, w: 8, h: 8 }, 14), bodyBox()) && R.food.every((other) => other === food || !other.pos || Math.hypot(other.pos.x - p.x, other.pos.y - p.y) >= 36)) || null;
    return food.pos;
  }
  // The frame loop re-applies the same values every frame and an identical DOM write still dirties
  // style. Attributes are compared with the live DOM, styles with the last value written here
  // (browsers re-serialize inline values, so reading them back would rarely match).
  const setAttr = (node, name, value) => { if (node.getAttribute(name) !== value) node.setAttribute(name, value); };
  const setHidden = (node, value) => { if (node.hidden !== value) node.hidden = value; };
  const cssSeen = new WeakMap();
  const setCss = (node, prop, value) => {
    let seen = cssSeen.get(node); if (!seen) cssSeen.set(node, seen = {});
    if (seen[prop] !== value) { seen[prop] = value; node.style[prop] = value; }
  };
  // The targets follow the pet every frame. A transform moves them without the layout pass that left/top
  // re-run each frame. Snapping to the zoomed pixel grid (the root's inline zoom; L.k is rounded through
  // clientWidth) keeps the focus outline as crisp as a pixel-snapped left/top box, and the hit area moves
  // by at most half a zoomed pixel.
  const snap = (v) => { const z = Number(document.documentElement.style.zoom) || 1; return Math.round(v * z) / z; };
  function placeButton(button, box, visible) {
    setHidden(button, !visible || !box);
    if (button.hidden) return;
    setCss(button, "transform", `translate(${snap(box.x)}px, ${snap(box.y)}px)`);
    setCss(button, "width", `${box.w}px`); setCss(button, "height", `${box.h}px`);
  }
  function renderInteraction() {
    if (!L.touch || destroyed) return;
    const active = available(), habitat = habitatAvailable(), box = active ? targetBox(s.x, s.y - 7) : null;
    placeButton(L.touch, box, active);
    setAttr(L.touch, "aria-label", t(R.input ? "pet.offer" : "pet.touch"));
    setAttr(L.touch, "aria-busy", String(Boolean(R.action)));
    L.plants.forEach((plant, slot) => {
      const food = R.food.find((f) => f.slot === slot), button = L.foodButtons[slot];
      const pos = food && G?.valid ? foodPosition(food) : null;
      const visible = habitat && S.e5 && pos && !food.consumed;
      setCss(plant, "display", visible ? "block" : "none");
      placeButton(button, pos ? targetBox(pos.x + 4, pos.y + 4) : null, visible);
      if (!food || !pos) return;
      setAttr(button, "data-food-id", food.id);
      setAttr(button, "aria-pressed", String(R.input?.food === food));
      let x = pos.x, y = pos.y;
      if (R.input?.food === food && R.input.kind === "dragging") { x = R.input.x - 4; y = R.input.y - 4; }
      else if (R.action?.food === food) { x = s.x + (s.face === "L" ? -13 : 5); y = s.y - 7; }
      setCss(plant, "transform", `translate(${Math.round(x)}px, ${Math.round(y)}px)`);
      setCss(plant, "opacity", food.reserved ? ".8" : "1");
    });
    setHidden(L.cue, !(active && (R.input || R.action?.kind === "invitation")));
    if (!L.cue.hidden) {
      setCss(L.cue, "left", `${Math.round(s.x - 10)}px`); setCss(L.cue, "top", `${Math.round(s.y + 2)}px`);
      setAttr(L.cue, "data-ready", String(Boolean(R.input && containsPoint(box, R.input.x, R.input.y))));
    }
  }
  function releaseInput() {
    const input = R.input; R.input = null;
    if (!input) return;
    if (input.food && !R.action) input.food.reserved = false;
    if (input.pointerId != null && input.button?.hasPointerCapture?.(input.pointerId)) input.button.releasePointerCapture(input.pointerId);
  }
  function cancelInteraction(message = false) {
    const action = R.action; R.arriving = false;
    releaseInput();
    if (action) {
      action.cancelled = true;
      if (!action.pending) { if (action.food && !action.committed) action.food.reserved = false; R.action = null; }
    }
    R.hearts = []; L.hearts?.replaceChildren();
    if (message) announce("pet.cancelled");
    renderInteraction();
  }
  function selectFood(food) {
    if (!habitatAvailable() || !S.e5 || R.action || writingBond || !food || food.reserved) return;
    const ready = available();
    releaseInput();
    if (ready) stopIdle();
    else if (s.phase === "off" && mode() === "normal") {
      clearTimeout(s.offTimer); s.offTimer = 0; s.plan = []; s.cur = null; s.last = 0;
      R.arriving = true; planEnter(); if (!s.raf) s.raf = requestAnimationFrame(tick);
    }
    food.reserved = true; R.input = { kind: "selected", food, x: food.pos?.x || 0, y: food.pos?.y || 0 };
    if (ready) s.sprite = "curious";
    announce("pet.selected"); paint(0);
  }
  function offerFood() {
    if (!available() || !R.input || R.action || writingBond) return;
    if (!bondWritable) { releaseInput(); announce("pet.invalidBond"); renderInteraction(); return; }
    if (R.active - R.lastMeal < FEED_COOLDOWN) { releaseInput(); announce("pet.full"); renderInteraction(); return; }
    const food = R.input.food;
    R.action = { kind: "feeding", food, elapsed: 0, bite: BOND.mealsAccepted >= 6 ? .45 : BOND.mealsAccepted >= 3 ? .65 : BOND.mealsAccepted ? .8 : .95, duration: 2.1, committed: false, pending: false, cancelled: false };
    releaseInput(); stopIdle(); s.sprite = "curious"; paint(0);
  }
  async function commitBite(action) {
    if (action !== R.action || action.pending || action.committed || action.cancelled) return;
    action.pending = true;
    const next = { ...BOND, mealsAccepted: BOND.mealsAccepted + 1, lastMealAt: Date.now(), milestones: { ...BOND.milestones, firstMeal: true } };
    const saved = await persistBond(next);
    action.pending = false;
    if (saved) {
      action.committed = true; action.food.consumed = true;
      R.food = R.food.filter((food) => food !== action.food); R.lastMeal = R.active;
      if (!destroyed) announce(next.mealsAccepted === 6 ? "pet.invite" : store.isDegraded ? "pet.memoryOnly" : "pet.accepted");
    } else { action.food.reserved = false; action.cancelled = true; }
    if (action.cancelled || destroyed) { if (R.action === action) R.action = null; }
    if (!destroyed) renderInteraction();
  }
  function spawnHearts(first) {
    const quietMotion = mode() !== "normal", count = quietMotion ? 1 : first ? 3 : 1 + Math.floor(Math.random() * 3);
    const rows = [" ## ## ", "#######", "#######", " ##### ", "  ###  ", "   #   "];
    const shadow = rows.flatMap((row, y) => [...row].flatMap((c, x) => c === "#" ? [`${x}px ${y}px 0 0 ${y < 2 ? "#ffb5b5" : "#e88491"}`] : [])).join(",");
    for (let i = 0; i < count && R.hearts.length < 6; i++) {
      const x = Math.round(s.x - 3 + (i - (count - 1) / 2) * 9), y = Math.round(s.y - 23);
      if (!freeBox({ x, y: y - (quietMotion ? 0 : 8), w: 7, h: quietMotion ? 7 : 15 })) continue;
      const node = el("i", "pet-heart"); node.style.boxShadow = shadow; node.style.opacity = "0";
      L.hearts.appendChild(node); R.hearts.push({ node, x, y, age: -i * .12, quiet: quietMotion });
    }
  }
  async function requestTouch() {
    if (!available()) return;
    if (R.action?.kind === "invitation") {
      const invitation = R.action;
      invitation.kind = "petting"; invitation.pending = true;
      await currentBondWrite;
      invitation.pending = false;
      if (R.action !== invitation) return;
      R.action = null;
      if (invitation.cancelled || !available()) return;
    }
    if (writingBond) return;
    if (R.action || R.active - R.lastTouch < TOUCH_COOLDOWN) return;
    if (R.input) { offerFood(); return; }
    R.lastTouch = R.active;
    if (BOND.mealsAccepted < 6) { stopIdle(); R.action = { kind: "shy", elapsed: 0, duration: .85 }; s.sprite = "shy"; announce("pet.shy"); paint(0); return; }
    if (!bondWritable) { announce("pet.invalidBond"); return; }
    stopIdle();
    const first = !BOND.firstTouch, action = { kind: "petting", elapsed: 0, duration: 1.1, pending: first, cancelled: false };
    R.action = action;
    if (first && !await persistBond({ ...BOND, firstTouch: true, milestones: { ...BOND.milestones, firstTouch: true } })) { if (R.action === action) R.action = null; return; }
    action.pending = false;
    if (destroyed || action.cancelled) { if (R.action === action) R.action = null; return; }
    spawnHearts(first); if (first) announce("pet.petted"); paint(0);
  }
  function updateRelationship(dt) {
    if (!available()) { renderInteraction(); return; }
    R.active += dt;
    ensureFood();
    if (S.e5 && R.food.length < 2) {
      R.spawn += dt;
      if (R.spawn >= R.spawnAt) {
        const slot = [0, 1].find((v) => !R.food.some((f) => f.slot === v));
        R.food.push({ id: String(R.nextFood++), slot, reserved: false, pos: null });
        R.spawn = 0; R.spawnAt = rnd(45, 75);
      }
    }
    for (const heart of [...R.hearts]) {
      heart.age += dt;
      if (heart.age >= .95) { heart.node.remove(); R.hearts.splice(R.hearts.indexOf(heart), 1); continue; }
      const age = Math.max(0, heart.age);
      heart.node.style.transform = `translate(${heart.x}px, ${Math.round(heart.y - (heart.quiet ? 0 : age * 8))}px)`;
      heart.node.style.opacity = heart.age < 0 ? "0" : String(heart.quiet ? 1 : Math.min(1, (.95 - age) * 4));
    }
    const action = R.action;
    if (action) {
      if (!action.pending) action.elapsed += dt;
      if (action.kind === "feeding") {
        if (action.elapsed >= action.bite && !action.committed && !action.pending) void commitBite(action);
        s.sprite = action.elapsed < .18 ? "curious" : action.elapsed < action.bite ? "inspect" : action.elapsed < 1.7 ? (mode() === "normal" ? spriteFor("nibble", action.elapsed) : "nibble0") : "rest0";
      } else s.sprite = action.kind === "petting" ? (mode() === "normal" ? spriteFor("happy", action.elapsed) : "clean0") : action.kind === "shy" ? "shy" : "curious";
      if (action.elapsed >= action.duration && !action.pending) {
        if (action.food && !action.committed) action.food.reserved = false;
        R.action = null; s.sprite = mode() === "normal" ? "idle0" : "rest0";
      }
    } else if (R.input) {
      setFace(R.input.x < s.x ? "L" : "R"); s.sprite = BOND.mealsAccepted >= 3 ? "inspect" : "curious";
    } else if (R.reunion && BOND.mealsAccepted >= 6) {
      R.reunion = false; stopIdle(); R.action = { kind: "greeting", elapsed: 0, duration: 1.1 }; announce("pet.reunion");
    }
    renderInteraction();
  }
  function startQuietClock() {
    clearTimeout(R.timer); R.timer = 0; R.lastClock = performance.now();
    if (destroyed || paused || !S.on || mode() === "off" || mode() === "normal") return;
    const run = () => {
      R.timer = 0;
      if (destroyed || paused || !S.on || mode() === "off" || mode() === "normal") return;
      const now = performance.now(), dt = Math.min(.25, (now - R.lastClock) / 1000); R.lastClock = now;
      updateRelationship(dt); paint(0); R.timer = setTimeout(run, 100);
    };
    R.timer = setTimeout(run, 100);
  }
  function wireInteraction() {
    const coords = (e) => ({ x: e.clientX / (L.k || 1), y: e.clientY / (L.k || 1) });
    L.foodButtons.forEach((button, slot) => {
      listenOn(button, "pointerdown", (e) => {
        if (e.button !== 0 || e.isPrimary === false || R.input?.pointerId != null || R.action || !habitatAvailable()) return;
        const food = R.food.find((f) => f.slot === slot); if (!food) return;
        R.suppressUntil = 0; selectFood(food); if (!R.input) return;
        Object.assign(R.input, { kind: "pressed", pointerId: e.pointerId, button, origin: coords(e), ...coords(e) });
        try { button.setPointerCapture?.(e.pointerId); } catch { cancelInteraction(); }
        e.stopPropagation();
      });
      listenOn(button, "pointermove", (e) => {
        const input = R.input; if (!input || input.pointerId !== e.pointerId) return;
        if (e.buttons === 0) { cancelInteraction(); return; }
        Object.assign(input, coords(e));
        if (Math.hypot(input.x - input.origin.x, input.y - input.origin.y) > 5) input.kind = "dragging";
        renderInteraction();
      });
      listenOn(button, "pointerup", (e) => {
        const input = R.input; if (!input || input.pointerId !== e.pointerId) return;
        Object.assign(input, coords(e)); const dragging = input.kind === "dragging";
        // Finish before releasing. After that, lostpointercapture no longer counts as a cancel.
        input.pointerId = null; R.suppressUntil = performance.now() + 350;
        if (dragging) {
          if (containsPoint(targetBox(s.x, s.y - 7), input.x, input.y)) offerFood();
          else cancelInteraction(true);
        } else input.kind = "selected";
        if (button.hasPointerCapture?.(e.pointerId)) button.releasePointerCapture(e.pointerId);
        renderInteraction(); e.stopPropagation();
      });
      for (const type of ["pointercancel", "lostpointercapture"]) listenOn(button, type, (e) => { if (R.input?.pointerId === e.pointerId) cancelInteraction(); });
      listenOn(button, "click", (e) => {
        e.stopPropagation(); if (performance.now() < R.suppressUntil) return;
        const food = R.food.find((f) => f.slot === slot); if (R.input?.food === food) cancelInteraction(true); else selectFood(food);
      });
    });
    listenOn(L.touch, "pointerdown", (e) => { if (e.isPrimary === false || e.button !== 0 || R.input?.pointerId != null) return; R.suppressUntil = 0; R.focused = true; });
    listenOn(L.touch, "click", (e) => { e.stopPropagation(); R.focused = false; if (performance.now() >= R.suppressUntil && R.input?.pointerId == null) void requestTouch(); });
    listenOn(L.touch, "focus", () => { R.focused = true; });
    listenOn(L.touch, "blur", () => { R.focused = false; });
    listenOn(document, "keydown", (e) => {
      if (e.key === "Escape" && (R.input || R.action?.kind === "feeding" && !R.action.committed)) { e.preventDefault(); cancelInteraction(true); }
      if ((e.key === "Enter" || e.key === " ") && L.interactions.contains(e.target)) R.suppressUntil = 0;
    });
    listenOn(window, "blur", () => { R.focused = false; cancelInteraction(); });
    listenOn(window, "pagehide", destroy);
  }

  function planNext() {
    if (!M) return;
    if (s.phase === "off") { planEnter(); return; }
    const here = M.cellOf(s.x, s.y);
    if (s.layer === "fg" && !(here >= 0 && M.walk[here])) { const n = nearestWalkable(s.x, s.y, 40); if (n >= 0) { s.plan.push({ t: "move", pts: [{ x: s.x, y: s.y }, M.anchor(n)], sp: 90 }); return; } failClosed("Position nicht mehr begehbar"); return; }
    if (s.inElapsed >= s.inTarget) { planExit(); return; }
    const dp = daypart(); const hideDue = s.simTime - s.lastHide > 32;
    const w = [["roam", 5], ["lookout", dp === "dawn" ? 5 : 3], ["hide", M.hides.length ? (hideDue ? 8 : 0.5) : 0], ["groom", dp === "dusk" ? 2 : 1], ["rest", tired() ? 4 : 1], ["think", 2]];
    if (S.e5 && R.food.some((food) => food.pos && !food.reserved)) w.push(["plant", 1]); if (S.e4 && G.nicheOk) w.push(["niche", tired() ? 3 : 1]); if (fly) w.push(["firefly", 3]);
    if (G.poopTarget && !poop.at && s.simTime - s.lastPoop > 120) w.push(["poop", 1.2]);
    // Short gestures stay inside the already checked free footprint. The presence budget is unchanged.
    if (s.layer === "fg") w.push(["greet", 1], ["inspectSpot", 1]);
    const f = w.filter(([k, v]) => v > 0 && k !== s.lastAct); const tot = f.reduce((a, [, v]) => a + v, 0); let r = Math.random() * tot, act = f[0][0]; for (const [k, v] of f) { r -= v; if (r <= 0) { act = k; break; } }
    s.lastAct = act; planActivity(act);
  }
  function planActivity(act) {
    const here = M.cellOf(s.x, s.y), dp = daypart();
    const go = (i, after) => { const cells = astar(here, i); if (!cells) return false; s.plan.push({ t: "move", pts: pathPoints(cells), sp: speed() }); if (after) s.plan.push(...after); return true; };
    const nearQuiet = (maxD) => { let best = -1, bd = Infinity; const Lq = M.quietList; for (let k = 0; k < 60 && Lq.length; k++) { const i = pick(Lq); const a = M.anchor(i); const d = Math.hypot(a.x - s.x, a.y - s.y); if (d > 30 && d < maxD && d < bd) { bd = d; best = i; } } return best; };
    switch (act) {
      case "greet": s.plan.push({ t: "face", face: "L" }, { t: "pose", pose: "curious", d: 0.5 }, { t: "face", face: "R" }, { t: "pose", pose: "curious", d: 0.5 }, { t: "pose", pose: "wave", d: 0.8 }, { t: "pose", pose: "idle", d: 0.8 }); return;
      case "inspectSpot": s.plan.push({ t: "pose", pose: "curious", d: 0.4 }, { t: "pose", pose: "inspect", d: 0.8 }, { t: "pose", pose: "curious", d: 0.4 }, { t: "pose", pose: "idle", d: 0.7 }); return;
      case "roam": for (let k = 0; k < 8; k++) { const i = pick(M.walkList); const p = M.anchor(i); const d = Math.hypot(p.x - s.x, p.y - s.y); if (d < 60 || d > 420) continue; if (go(i, [{ t: "pose", pose: "idle", d: rnd(0.6, 1.6) }])) return; } break;
      case "lookout": for (let k = 0; k < 8 && M.lookouts.length; k++) { const o = pick(M.lookouts); const p = M.anchor(o.i); if (Math.hypot(p.x - s.x, p.y - s.y) < 40) continue; if (go(o.i, [{ t: "face", face: o.face }, { t: "pose", pose: "inspect", d: rnd(1.2, 2.2), think: "icon" }])) return; } break;
      case "hide": for (let k = 0; k < 8 && M.hides.length; k++) { const h = pick(M.hides); if (go(h.i, hideSequence(h))) { s.lastHide = s.simTime; return; } } break;
      case "groom": s.plan.push({ t: "pose", pose: "clean", d: 1.4 }, { t: "pose", pose: "happy", d: 0.7 }); return;
      case "rest": { const qi = nearQuiet(180); if (qi >= 0 && go(qi, [{ t: "pose", pose: dp === "night" ? "sleep" : "rest", d: rnd(3, 6), think: dp === "night" ? "night" : "rest" }])) return; s.plan.push({ t: "pose", pose: "rest", d: 2.5 }); return; }
      case "think": { const qi = nearQuiet(260); if (qi >= 0 && go(qi, [{ t: "pose", pose: "idle", d: 0.5 }, { t: "pose", pose: "idle", d: 2.2, think: "quiet" }])) return; break; }
      case "plant": { const e = R.food.find((food) => food.pos && !food.reserved)?.pos; if (!e) break; const i = M.cellOf(e.x + 4, e.y - 1); if (i >= 0 && M.walk[i] && go(i, [{ t: "face", face: "L" }, { t: "pose", pose: "inspect", d: 1.2 }])) return; break; }
      case "niche": { const e = G.niche; const i = M.cellOf(e.x + 12, e.y + 16); if (i >= 0 && M.walk[i] && go(i, [{ t: "face", face: "R" }, { t: "pose", pose: dp === "night" ? "sleep" : "rest", d: rnd(4, 7), think: dp === "night" ? "night" : "rest" }])) return; break; }
      case "firefly": if (fly) { const i = nearestWalkable(fly.x - 20, fly.y + 12, 40); if (i >= 0 && go(i, [{ t: "face", face: "R" }, { t: "pose", pose: "curious", d: 1.5, think: "firefly" }])) return; } break;
      case "poop": { const tg = G.poopTarget; if (!tg) break; let best = -1, bd = Infinity; for (let dy = 12; dy <= 110; dy += 4) for (let dx = -40; dx <= 40; dx += 4) { const i = M.cellOf(tg.x + dx, tg.y + dy); if (i >= 0 && M.walk[i]) { const d = dx * dx + dy * dy; if (d < bd) { bd = d; best = i; } } }
        if (best >= 0 && go(best, [{ t: "face", face: M.anchor(best).x < tg.x ? "R" : "L" }, { t: "pose", pose: "inspect", d: 0.9 }, { t: "pose", pose: "nibble", d: 1.3 }, { t: "decide", fn: () => placePoop() }, { t: "pose", pose: "happy", d: 0.7, think: "poop" }])) { s.lastPoop = s.simTime; return; } break; }
    }
    s.plan.push({ t: "pose", pose: "idle", d: 1.0 });
  }
  function hideSequence(h) {
    const c = h.card, Sq = [], a = M.anchor(h.i);
    const deep = (side, p) => side === "top" ? { x: p.x, y: c.y + 20 } : side === "left" ? { x: c.x + 22, y: p.y } : { x: c.x + c.w - 22, y: p.y };
    const inside = deep(h.side, a); let pos = inside;
    Sq.push({ t: "pose", pose: "curious", d: 0.6 }, { t: "move", pts: [a, inside], sp: 40, layer: "bg", card: c, side: h.side, note: "Eintauchen hinter Karte (" + h.side + ")" }, { t: "pose", pose: "idle", d: 0.6, layer: "bg" });
    const n = 2 + Math.floor(Math.random() * 3), yMax = c.y + c.h - 4;
    for (let k = 0; k < n; k++) {
      pos = h.side === "top" ? { x: Math.min(c.x + c.w - 20, Math.max(c.x + 20, pos.x + rnd(-90, 90))), y: pos.y } : { x: pos.x, y: Math.min(yMax, Math.max(c.y + 30, pos.y + rnd(-60, 60))) };
      Sq.push({ t: "move", pts: [null, pos], sp: 50, layer: "bg" });
      const depth = 4 + Math.floor(Math.random() * 5);
      const peek = h.side === "top" ? { x: pos.x, y: c.y + 14 - depth } : h.side === "left" ? { x: c.x + 12 - depth, y: pos.y } : { x: c.x + c.w - 12 + depth, y: pos.y };
      const vis = h.side === "top" ? { x: peek.x - 12, y: c.y - depth, w: 24, h: depth } : h.side === "left" ? { x: c.x - depth, y: peek.y - 14, w: depth, h: 14 } : { x: c.x + c.w, y: peek.y - 14, w: depth, h: 14 };
      if (M.count(vis.x, vis.y, vis.w, vis.h) > 0 || vis.x < 0 || vis.x + vis.w > G.W || vis.y < G.mainR.y) { Sq.push({ t: "pose", pose: "idle", d: 0.5, layer: "bg" }); continue; }
      Sq.push({ t: "move", pts: [null, peek], sp: 30, layer: "bg" }, { t: "face", face: h.side === "left" ? "L" : h.side === "right" ? "R" : null }, { t: "pose", pose: "peek", d: rnd(0.9, 1.8), think: k === n - 1 ? "peek" : null, layer: "bg" }, { t: "move", pts: [null, pos], sp: 50, layer: "bg" }, { t: "pose", pose: "idle", d: rnd(0.3, 0.8), layer: "bg" });
    }
    const outs = M.hides.filter((o) => o.card === c); const out = outs.length ? pick(outs) : h; const oa = M.anchor(out.i), oin = deep(out.side, oa);
    Sq.push({ t: "move", pts: [null, oin], sp: 50, layer: "bg" }, { t: "move", pts: [oin, oa], sp: 35, layer: "bg", side: out.side, toFg: true, note: "Auftauchen (" + out.side + ")" }, { t: "pose", pose: "curious", d: 0.8 });
    return Sq;
  }
  const edgeOff = (side, a) => side === "bottom" ? { x: a.x, y: G.H + 18 } : side === "left" ? { x: -14, y: a.y } : { x: G.W + 14, y: a.y };
  function planEnter() {
    if (G.modal || paused) { s.plan.push({ t: "off", d: 2 }); return; }
    const E = M.edges, have = ["bottom", "left", "right"].filter((k) => E[k].length); if (!have.length) { s.plan.push({ t: "off", d: 4, note: "kein freier Randpunkt" }); return; }
    const wsum = { bottom: 0.5, left: 0.3, right: 0.2 }; let side = have[0], r = Math.random() * have.reduce((a, k) => a + wsum[k], 0); for (const k of have) { r -= wsum[k]; if (r <= 0) { side = k; break; } }
    const a = M.anchor(pick(E[side])), off = edgeOff(side, a);
    s.x = off.x; s.y = off.y; s.layer = "fg"; s.op = 1; s.phase = "in"; s.inElapsed = 0; s.inTarget = rnd(35, 60); s.lastHide = s.simTime - 10; setFace(side === "left" ? "R" : "L");
    s.plan.push({ t: "move", pts: [off, a], sp: speed() }, { t: "pose", pose: "idle", d: 0.8, think: "enter" });
    logMsg("Eintritt " + side + " · Ziel " + Math.round(s.inTarget) + " s");
  }
  function planExit() {
    const E = M.edges, here = M.cellOf(s.x, s.y);
    const cands = [...E.bottom.map((i) => ["bottom", i]), ...E.left.map((i) => ["left", i]), ...E.right.map((i) => ["right", i])];
    cands.sort((p, q2) => { const a = M.anchor(p[1]), b = M.anchor(q2[1]); return Math.hypot(a.x - s.x, a.y - s.y) - Math.hypot(b.x - s.x, b.y - s.y); });
    for (const [side, i] of cands.slice(0, 10)) { const cells = astar(here, i); if (!cells) continue; const a = M.anchor(i), off = edgeOff(side, a);
      s.plan.push({ t: "move", pts: pathPoints(cells), sp: speed() }, { t: "pose", pose: "idle", d: 0.6, think: "exit" }, { t: "move", pts: [a, off], sp: speed() }, { t: "off", d: offDuration(), note: "Austritt " + side }); return; }
    failClosed("kein Ausgang erreichbar");
  }
  function offDuration() { const b = s.budget, tgt = budgetTarget(), tot = b.vis + b.behind + b.off, base = s.inTarget * (1 - tgt) / tgt; if (tot < 30) return base; const pctIn = (b.vis + b.behind) / tot; return Math.max(3, base * (1 + (pctIn - tgt) * 3)); }
  function reactTo(cx) {
    if (!available() || R.input || R.action || R.focused || !R.approachArmed || s.simTime - s.lastReact < 3) return false;
    R.approachArmed = false; s.lastReact = s.simTime; stopIdle(); setFace(cx < s.x ? "L" : "R");
    if (BOND.mealsAccepted >= 3) s.plan.push({ t: "pose", pose: "curious", d: .7 });
    else {
      s.plan.push({ t: "pose", pose: "shy", d: .25 });
      const distance = BOND.mealsAccepted ? 6 : 10, x = s.x + (cx < s.x ? distance : -distance);
      if (M.walkAt(x, s.y) && lineFree({ x: s.x, y: s.y }, { x, y: s.y })) s.plan.push({ t: "move", pts: [{ x: s.x, y: s.y }, { x, y: s.y }], sp: 28 });
      s.plan.push({ t: "pose", pose: "curious", d: .4 });
    }
    return true;
  }
  function failClosed(why) { cancelInteraction(); clearTimeout(s.offTimer); s.offTimer = 0; s.plan = [{ t: "off", d: 2.5 }]; s.cur = null; s.phase = "off"; s.op = 0; s.layer = "fg"; s.hideCard = null; hideBubble(); curPath = null; drawOverlay(); paint(0); logMsg("Fail-closed: " + why); }

  function tick(now) {
    s.raf = 0;
    if (destroyed || paused || mode() !== "normal") return;
    if (!s.last) s.last = now; const dt = Math.min(0.05, (now - s.last) / 1000); s.last = now;
    s.simTime += dt;
    const cls = s.phase === "off" || s.op === 0 ? "off" : s.layer === "bg" && coveredFrac() > 0.85 ? "behind" : "vis"; s.budget[cls] += dt; if (s.phase === "in" && !R.input && !R.action) s.inElapsed += dt;
    updateRelationship(dt);
    if ((!R.input && !R.action && !R.focused) || (R.input && !available())) {
      let guard = 0; while (!s.cur && guard++ < 10) { if (!s.plan.length) planNext(); s.cur = s.plan.shift() || null; if (s.cur) startAction(s.cur); }
      if (s.cur && s.cur.t === "off") {
        const d = s.cur.d; s.budget.off += d; s.cur = null;
        s.offTimer = setTimeout(() => { s.offTimer = 0; s.last = 0; if (!destroyed && mode() === "normal" && !paused) s.raf = requestAnimationFrame(tick); }, d * 1000); return;
      }
      if (s.cur) stepAction(s.cur, dt);
      if (R.arriving && available()) { R.arriving = false; stopIdle(); }
    }
    if (cursor) {
      const distance = Math.hypot(cursor.x - s.x, cursor.y - (s.y - 7));
      if (distance > 40) R.approachArmed = true;
      if (cursor.safe && now - cursor.at < 500 && cursor.approaching && distance < 24) reactTo(cursor.x);
      if (cursor.safe && distance < 55 && now - cursor.at > 1800 && BOND.mealsAccepted >= 6 && R.active - R.lastInvite > 90 && !R.action && !R.input && !R.focused && available()) {
        R.lastInvite = R.active; stopIdle(); R.action = { kind: "invitation", elapsed: 0, duration: 2.5 }; announce("pet.invite");
        if (!BOND.milestones.invitation) void persistBond({ ...BOND, milestones: { ...BOND.milestones, invitation: true } });
      }
    }
    if (fly) stepFly(dt);
    paint(dt); if (DEBUG) hud();
    if (!s.raf) s.raf = requestAnimationFrame(tick);
  }
  function startAction(a) { s.t = 0;
    switch (a.t) {
      case "move": if (a.pts[0] === null) a.pts[0] = { x: s.x, y: s.y }; a.segs = []; a.L = 0; for (let k = 1; k < a.pts.length; k++) { const d = Math.hypot(a.pts[k].x - a.pts[k - 1].x, a.pts[k].y - a.pts[k - 1].y); a.segs.push(d); a.L += d; } a.s = 0; if (a.layer) s.layer = a.layer; if (a.card) { s.hideCard = a.card; } if (a.side) s.hideSide = a.side; curPath = a.pts; drawOverlay(); if (a.note) logMsg(a.note); break;
      case "face": setFace(a.face); s.cur = null; break;
      case "decide": a.fn(); s.cur = null; break;
      case "off": s.phase = "off"; s.op = 0; s.layer = "fg"; s.hideCard = null; hideBubble(); curPath = null; drawOverlay(); paint(0); logMsg((a.note ? a.note + " · " : "") + "draußen " + Math.round(a.d) + " s"); break;
      case "pose": if (a.layer) s.layer = a.layer; if (a.think) think(a.think); break;
    } }
  function stepAction(a, dt) { s.t += dt;
    switch (a.t) {
      case "move": { a.s += a.sp * dt; let rem = a.s, k = 0; while (k < a.segs.length && rem > a.segs[k]) { rem -= a.segs[k]; k++; }
        if (k >= a.segs.length) { const e = a.pts[a.pts.length - 1]; s.x = e.x; s.y = e.y; if (a.toFg) { s.layer = "fg"; s.hideCard = null; } s.cur = null; break; }
        const p = a.pts[k], q2 = a.pts[k + 1], f = a.segs[k] ? rem / a.segs[k] : 1; s.x = p.x + (q2.x - p.x) * f; s.y = p.y + (q2.y - p.y) * f; if (Math.abs(q2.x - p.x) > 2) setFace(q2.x > p.x ? "R" : "L"); s.sprite = "walk" + (Math.floor(a.s / 5) % 4); break; }
      case "pose": s.sprite = spriteFor(a.pose, s.t); if (s.t >= a.d) s.cur = null; break;
      case "hop": s.sprite = "startled"; s.hop = -6 * Math.sin(Math.PI * Math.min(1, s.t / a.d)); if (s.t >= a.d) { s.hop = 0; s.cur = null; } break;
      default: s.cur = null;
    } }
  function spriteFor(p, tt) { const f = (per) => Math.floor(tt / per) % 2;
    switch (p) { case "idle": return tt % 3.4 > 3.2 ? "blink" : f(0.8) ? "idle1" : "idle0"; case "inspect": return tt % 2.6 > 2.45 ? "blink" : "inspect"; case "curious": return "curious"; case "happy": return f(0.16) ? "happy0" : "happy1"; case "wave": return f(0.25) ? "wave0" : "wave1"; case "shy": return "shy"; case "clean": return f(0.3) ? "clean0" : "clean1"; case "rest": return f(1.1) ? "rest1" : "rest0"; case "sleep": return f(1.3) ? "sleep1" : "sleep0"; case "nibble": return f(0.3) ? "nibble0" : "nibble1"; case "peek": return f(0.9) ? "curious" : "idle0"; default: return "idle0"; } }
  function setFace(f) { if (f && f !== s.face) { s.face = f; s.flipT = mode() === "normal" ? 0.3 : 0; } }
  function coveredFrac() { const c = s.hideCard; if (!c) return 0; const r = { x: s.x - 12, y: s.y - 14, w: 24, h: 14 }; const ix = Math.max(0, Math.min(r.x + r.w, c.x + c.w) - Math.max(r.x, c.x)), iy = Math.max(0, Math.min(r.y + r.h, c.y + c.h) - Math.max(r.y, c.y)); return (ix * iy) / (r.w * r.h); }
  function paint(dt) {
    const el = L.pet; if (s.flipT > 0) s.flipT = Math.max(0, s.flipT - dt);
    const sign = s.face === "L" ? 1 : -1, p = s.flipT > 0 ? 1 - s.flipT / 0.3 : 1; let sx = sign * (2 * p - 1); if (Math.abs(sx) < 0.05) sx = sx < 0 ? -0.05 : 0.05;
    const bx = s.x - 12, by = s.y - 14 + s.hop;
    setCss(el, "transform", `translate(${bx.toFixed(1)}px, ${by.toFixed(1)}px) scaleX(${sx.toFixed(3)})`); setCss(el, "opacity", String(s.op));
    let clip = "none"; const c = s.hideCard;
    if (s.layer === "bg" && c) { const side = s.hideSide; if (side === "top") clip = `inset(0 0 ${Math.max(0, by + 14 - c.y).toFixed(1)}px 0)`; else if (side === "left") clip = `inset(0 ${Math.max(0, bx + 24 - c.x).toFixed(1)}px 0 0)`; else clip = `inset(0 0 0 ${Math.max(0, c.x + c.w - bx).toFixed(1)}px)`; }
    if (el.dataset.clip !== clip) { el.dataset.clip = clip; el.style.clipPath = clip; }
    if (L.px.dataset.k !== s.sprite) { L.px.dataset.k = s.sprite; L.px.style.boxShadow = frame(s.sprite); }
    renderInteraction();
  }

  const quiet = () => M.count(s.x - 12 - QUIET_M, s.y - 14 - QUIET_M, 24 + 2 * QUIET_M, 14 + 2 * QUIET_M) === 0;
  function poseFirst() { const pose = pick(["happy", "wave", "curious", "clean", "shy"]); s.plan.unshift({ t: "pose", pose, d: pose === "clean" ? 1.2 : 0.9 }); }
  function think(ctx) {
    if (s.op === 0 || (s.simTime - s.lastThought < 8 && ctx !== "cursor")) return;
    const dp = daypart(); let c = ctx;
    if (ctx === "quiet") { const r = Math.random(); c = r < 0.08 ? "cheeky" : r < 0.45 ? (dp === "night" ? "night" : dp === "dawn" ? "morning" : dp === "dusk" ? "evening" : "quiet") : "quiet"; }
    const pool = THOUGHTS.filter((th) => th.ctx === c); if (!pool.length) return; const th = pick(pool);
    const r = Math.random(), type = !S.bubbles ? "B4" : r < 0.45 ? "B2" : r < 0.75 ? "B3" : "B4"; s.lastThought = s.simTime;
    if (type === "B4") { poseFirst(); return; }
    if (!quiet()) { poseFirst(); return; }
    showBubble(th, type);
  }
  function showBubble(th, type) {
    const el = L.bubble; if (G.modal) return false; const lg = lang(), text = th[lg] || th.en;
    el.innerHTML = ""; const body = document.createElement("div"); body.style.cssText = "display:flex;gap:5px;align-items:baseline;justify-content:center;text-align:center;";
    if (type === "B3") { const b = document.createElement("b"); b.textContent = th.g; body.appendChild(b); } const tsp = document.createElement("span"); tsp.textContent = text; body.appendChild(tsp); el.appendChild(body);
    el.style.display = "block"; el.style.visibility = "hidden"; const w = el.offsetWidth, h = el.offsetHeight, hx = s.x, hy = s.y - 14;
    const cands = [0, -28, 28, -56, 56].map((dx) => ({ x: Math.round(hx + dx - w / 2), y: Math.round(hy - 16 - h), w, h }));
    cands.push({ x: Math.round(hx + 22), y: Math.round(hy - h / 2), w, h }, { x: Math.round(hx - 22 - w), y: Math.round(hy - h / 2), w, h });
    const ok = (r) => r.x >= 2 && r.y >= 2 && r.x + r.w <= G.W - 2 && r.y + r.h <= G.H - 2 && M.count(r.x - 2, r.y - 2, r.w + 4, r.h + 4) === 0;
    const r = cands.find(ok); if (!r) { el.style.display = "none"; poseFirst(); return false; }
    const bx = r.x + r.w / 2, by = r.y + r.h; [[2, 0.18], [3, 0.48], [4, 0.8]].forEach(([sz, f]) => { const d = document.createElement("i"); const px = hx + (bx - hx) * f, py = hy - 2 + (by + 2 - (hy - 2)) * f; d.style.cssText = `position:absolute;width:${sz}px;height:${sz}px;border-radius:50%;background:#ececec;border:1px solid #0b0b0b;left:${(px - r.x - sz / 2).toFixed(1)}px;top:${(py - r.y - sz / 2).toFixed(1)}px;`; el.appendChild(d); });
    el.style.transform = `translate(${r.x}px, ${r.y}px)`; el.style.visibility = "visible"; clearTimeout(bubbleTimer); bubbleTimer = setTimeout(hideBubble, rnd(2, 4) * 1000);
    logMsg("Gedanke (" + type + "): " + text); return true;
  }
  function hideBubble() { L.bubble.style.display = "none"; clearTimeout(bubbleTimer); }

  // Rift horizon: a pixel skyline of three parallax silhouettes plus a sparse starfield.
  // One pixel is 2 CSS px. It is drawn only on free areas (cards and hard content are cut out).
  // Windows light up only at dusk and night. The generator is seeded, so redraws stay stable.
  const HZ = 2;
  function mulberry(a) { return () => { a |= 0; a = (a + 0x6D2B79F5) | 0; let t2 = Math.imul(a ^ (a >>> 15), 1 | a); t2 = (t2 + Math.imul(t2 ^ (t2 >>> 7), 61 | t2)) ^ t2; return ((t2 ^ (t2 >>> 14)) >>> 0) / 4294967296; }; }
  function drawHorizon() {
    const cv = L.horizon; if (!cv) return; const ctx = cv.getContext("2d"); if (!ctx) return;
    if (!(S.on && !matchActive && S.horizon && G && G.valid)) { cv.width = 1; cv.height = 1; ctx.clearRect(0, 0, 1, 1); return; }
    const cw = Math.ceil(G.W / HZ), ch = Math.ceil(G.H / HZ); if (cv.width !== cw || cv.height !== ch) { cv.width = cw; cv.height = ch; }
    ctx.clearRect(0, 0, cw, ch); const dp = daypart(), night = dp === "night" || dp === "dusk";
    const acc = (getComputedStyle(document.documentElement).getPropertyValue("--accent") || "#ff4444").trim() || "#ff4444";
    const top = Math.floor(G.mainR.y / HZ), x0 = Math.floor(G.mainR.x / HZ);
    // Starfield: denser toward the bottom, sparser by day. Accent pixels only at night.
    const rs = mulberry(9137), n = Math.floor(((cw - x0) * (ch - top)) / (dp === "day" ? 1400 : dp === "night" ? 520 : 900));
    for (let i = 0; i < n; i++) { const x = x0 + Math.floor(rs() * (cw - x0)), y = top + Math.floor(rs() * (ch - top)); if (rs() > 0.25 + 0.75 * ((y - top) / (ch - top))) continue; const v = rs(); ctx.globalAlpha = v < 0.05 ? (night ? 0.5 : 0) : 1; ctx.fillStyle = v < 0.05 ? acc : v < 0.32 ? "#3a3a3a" : "#1e1e1e"; if (ctx.globalAlpha) ctx.fillRect(x, y, 1, 1); }
    ctx.globalAlpha = 1;
    // Three silhouettes along the bottom edge: darker means farther back.
    [{ base: 6, col: "#0e0e0e", step: 11, min: 6, max: 34, win: false, seed: 400 }, { base: 3, col: "#151515", step: 8, min: 5, max: 24, win: false, seed: 477 }, { base: 0, col: "#1f1f1f", step: 6, min: 4, max: 16, win: true, seed: 554 }].forEach((Ly) => {
      const r = mulberry(Ly.seed), baseY = ch - Ly.base;
      for (let x = x0; x < cw; x += Ly.step) { const h = Ly.min + Math.floor(r() * (Ly.max - Ly.min)), w = Ly.step - 1; ctx.fillStyle = Ly.col; ctx.fillRect(x, baseY - h, w, ch - (baseY - h)); if (r() < 0.22) ctx.fillRect(x + Math.floor(w / 2), baseY - h - 4, 1, 4);
        if (Ly.win && h > 6 && r() < 0.5) { const lit = night; ctx.fillStyle = lit ? acc : "#2a2a2a"; ctx.globalAlpha = lit ? 0.55 : 1; ctx.fillRect(x + 1, baseY - h + 2, 1, 1); if (r() < 0.4) ctx.fillRect(x + w - 2, baseY - h + 5, 1, 1); ctx.globalAlpha = 1; } }
    });
    // Cut out cards in full and hard content plus 2 px, so the backdrop never touches content.
    const cut = (rc, m) => ctx.clearRect(Math.floor((rc.x - m) / HZ), Math.floor((rc.y - m) / HZ), Math.ceil((rc.w + 2 * m) / HZ) + 1, Math.ceil((rc.h + 2 * m) / HZ) + 1);
    G.cards.forEach((c) => cut(c, 0)); G.hard.forEach((h) => cut(h, 2));
  }

  function updateAmbient() {
    const dp = daypart(), sky = L.tint, m = mode(); sky.innerHTML = ""; drawHorizon();
    if (G) L.sky.style.clipPath = `inset(${Math.round(G.mainR.y)}px 0 0 ${Math.round(G.mainR.x)}px)`;
    if (S.e1 && S.on && G && m !== "off") {
      const mr = G.mainR; const add = (css) => { const d = document.createElement("div"); d.style.cssText = css; sky.appendChild(d); };
      if (dp === "night") { add("position:absolute;inset:0;background:rgba(0,0,0,.28);"); let n = 0; for (let k = 0; k < 400 && n < 10; k++) { const i = pick(M.walkList); if (i == null) break; const a = M.anchor(i); const x = a.x + Math.round(rnd(-8, 8)), y = a.y - 8 + Math.round(rnd(-4, 4)); if (M.count(x - 6, y - 6, 12, 12) === 0) { add(`position:absolute;left:${x}px;top:${y}px;width:1px;height:1px;background:#d0d0d0;opacity:${(0.3 + (n % 3) * 0.15).toFixed(2)};`); n++; } } }
      if (dp === "dawn") add(`position:absolute;left:${mr.x}px;top:${mr.y}px;width:${mr.w}px;height:60px;background:linear-gradient(rgba(255,255,255,.06),transparent);`);
      if (dp === "dusk") add(`position:absolute;left:${mr.x}px;top:${mr.y + mr.h - 80}px;width:${mr.w}px;height:80px;background:linear-gradient(transparent,rgba(0,0,0,.35));`);
    }
    const showNiche = S.on && S.e4 && G && G.nicheOk && m !== "off"; L.niche.style.display = showNiche ? "block" : "none"; if (showNiche) L.niche.style.transform = `translate(${G.niche.x}px, ${G.niche.y}px)`;
    ensureFood(); renderInteraction();
    const wantFly = S.on && S.e6 && G && dp === "night" && m === "normal" && !G.modal && !paused;
    if (wantFly && !fly) { const a = M.anchor(pick(M.quietList.length ? M.quietList : M.walkList)); fly = { x: a.x, y: a.y - 20, tgt: null }; L.fly.style.display = "block"; }
    if (!wantFly && fly) { fly = null; L.fly.style.display = "none"; }
  }
  function stepFly(dt) { const f = fly; if (!f.tgt) { const a = M.anchor(pick(M.quietList.length ? M.quietList : M.walkList)); f.tgt = { x: a.x, y: a.y - 20 }; }
    const dx = f.tgt.x - f.x, dy = f.tgt.y - f.y, d = Math.hypot(dx, dy); if (d < 2) { f.tgt = null; return; } const v = 14 * dt; f.x += (dx / d) * v; f.y += (dy / d) * v + Math.sin(s.simTime * 3) * 0.3; L.fly.style.transform = `translate(${f.x.toFixed(1)}px, ${f.y.toFixed(1)}px)`; }

  // Droppings sit on top of the enemy name or icon for 25–45 s, then fade out.
  const poop = { at: null, timer: 0 };
  function placePoop() { const tg = G && G.poopTarget; if (!tg || mode() !== "normal") return; poop.at = tg; positionPoop(); const el = L.poop; el.style.display = "block"; el.style.opacity = "1"; clearTimeout(poop.timer); poop.timer = setTimeout(removePoop, rnd(25, 45) * 1000); logMsg("Häufchen auf Gegner-" + (tg.kind === "name" ? "Name" : "Icon")); }
  function positionPoop() { const tg = poop.at; if (!tg) return; L.poop.style.transform = `translate(${Math.round(tg.x - 5)}px, ${Math.round(tg.y - 5)}px)`; }
  function removePoop() { const el = L.poop; clearTimeout(poop.timer); if (!poop.at) return; el.style.opacity = "0"; poop.timer = setTimeout(() => { el.style.display = "none"; poop.at = null; }, 1500); }
  function syncPoop() { if (!poop.at) return; const tg = G.poopTarget; if (!tg || tg.kind !== poop.at.kind || mode() !== "normal") { clearTimeout(poop.timer); L.poop.style.display = "none"; poop.at = null; return; } poop.at = tg; positionPoop(); }

  function rebuild(why, opts = {}) {
    // Hidden windows need no collision map. When one becomes visible again, it is fully
    // re-measured before the next animation frame.
    if (paused) return;
    // Off (match active or pet disabled): no measuring. Reactivation re-measures fully
    // through apply, then start().
    if (mode() === "off") return;
    const wasBg = s.layer === "bg", prevCard = s.hideCard; measure();
    if (R.arriving) {
      const entry = [s.cur, ...s.plan].find((action) => action?.t === "move");
      const target = entry?.pts.at(-1);
      if (!target || !M.walkAt(target.x, target.y)) { failClosed("Eintrittsfläche nicht mehr frei"); }
    }
    if (R.input || R.action) { if (!habitatAvailable() || (!available() && !R.arriving) || opts.exitNow) cancelInteraction(); }
    if (!G.valid) { retryLater(); return; }
    if (s.phase === "static" && s.op === 0) { applyStatic(); updateAmbient(); drawOverlay(); return; }
    if (G.modal && s.phase === "in") failClosed("Modal/Drawer offen");
    if (opts.exitNow && s.phase === "in") { failClosed(why); }
    else if (s.phase === "in" && !R.arriving) {
      if (wasBg && prevCard) { const nc = G.cards.find((c) => c.el === prevCard.el); if (!nc || Math.abs(nc.x - prevCard.x) > 1 || Math.abs(nc.y - prevCard.y) > 1 || Math.abs(nc.w - prevCard.w) > 1) failClosed(why + " — Versteck verändert"); else s.hideCard = nc; }
      else { const i = M.cellOf(s.x, s.y); if (!(i >= 0 && M.walk[i])) { s.plan = []; s.cur = null; hideBubble(); const n = nearestWalkable(s.x, s.y, 40); if (n >= 0) s.plan.push({ t: "move", pts: [{ x: s.x, y: s.y }, M.anchor(n)], sp: 90, note: "Huscher zur nächsten freien Zelle" }); else failClosed(why); } }
      if (G.dragging && s.phase === "in") failClosed("Karte wird verschoben");
    }
    if (s.phase === "static" && (!available() || !M.walkAt(s.x, s.y))) applyStatic();
    syncPoop(); updateAmbient(); drawOverlay(); if (DEBUG) hud();
  }
  let measureTimer = 0, settleTimer = 0; const schedule = (why, opts) => { clearTimeout(measureTimer); if (paused) return; measureTimer = setTimeout(() => { if (G) rebuild(why, opts); }, 120); };
  // Layout still empty (loader, minimized window, hidden shell): wait briefly, then measure again.
  let retries = 0, retryTimer = 0; const retryLater = () => { clearTimeout(retryTimer); if (retries++ > 40) return; retryTimer = setTimeout(() => start(), 250 * Math.min(4, retries)); };
  function start() {
    if (destroyed) return;
    if (paused) { s.needsStart = true; return; }
    s.needsStart = false;
    cancelInteraction(); clearTimeout(R.timer); R.timer = 0;
    cancelAnimationFrame(s.raf); clearTimeout(s.offTimer); s.offTimer = 0; s.raf = 0; hideBubble(); measure(); const m = mode(); syncPoop();
    if (!G.valid) { s.op = 0; paint(0); retryLater(); return; }
    retries = 0;
    if (m === "normal") { s.phase = "off"; s.op = 0; s.layer = "fg"; s.hideCard = null; s.plan = [{ t: "off", d: 1.5 }]; s.cur = null; s.last = 0; paint(0); if (!paused) s.raf = requestAnimationFrame(tick); }
    else if (m === "off") { s.phase = "off"; s.op = 0; paint(0); }
    else { s.phase = "static"; applyStatic(); if (m === "static" && S.bubbles) { const th = pick(THOUGHTS.filter((x) => x.ctx === "rest")); showBubble(th, "B2"); } }
    updateAmbient(); drawOverlay(); startQuietClock(); refreshBondText(); if (DEBUG) hud();
  }
  function applyStatic() { const e = G.niche; let cell = M.cellOf(e.x + 12, e.y + 16); if (!(cell >= 0 && M.walk[cell])) cell = M.edges.left[M.edges.left.length - 1] ?? M.edges.bottom[0] ?? -1; if (cell < 0) { s.op = 0; paint(0); return; } const a = M.anchor(cell); s.x = a.x; s.y = a.y; s.face = "R"; s.flipT = 0; s.layer = "fg"; s.hideCard = null; s.op = 1; s.sprite = "rest0"; s.hop = 0; s.plan = []; s.cur = null; paint(0); }
  function drawOverlay() { const cv = L.canvas; if (!cv || !M) return; cv.width = G.W; cv.height = G.H; const ctx = cv.getContext("2d"); ctx.clearRect(0, 0, G.W, G.H);
    ctx.fillStyle = "rgba(120,200,255,0.16)"; for (const i of M.walkList) if (M.cost[i] === 1) ctx.fillRect((i % M.gw) * CELL, Math.floor(i / M.gw) * CELL, CELL, CELL); ctx.fillStyle = "rgba(120,200,255,0.06)"; for (const i of M.walkList) if (M.cost[i] === 3) ctx.fillRect((i % M.gw) * CELL, Math.floor(i / M.gw) * CELL, CELL, CELL);
    ctx.strokeStyle = "rgba(255,255,255,0.22)"; ctx.lineWidth = 1; G.hard.forEach((r) => ctx.strokeRect(r.x + 0.5, r.y + 0.5, r.w, r.h));
    if (curPath && s.phase === "in") { ctx.strokeStyle = "rgba(255,255,255,0.85)"; ctx.setLineDash([3, 3]); ctx.beginPath(); curPath.forEach((p, k) => (k ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y))); ctx.stroke(); ctx.setLineDash([]); const e = curPath[curPath.length - 1]; ctx.strokeRect(e.x - 3, e.y - 3, 6, 6); } }
  function hud() { const b = s.budget, tot = b.vis + b.behind + b.off || 1; const cur = s.cur; const name = s.phase === "off" ? "draußen" : s.phase === "static" ? "statisch" : cur ? (cur.t === "pose" ? cur.pose : cur.t) : "—";
    L.hud.textContent = `PET DEBUG · ${mode()} · ${daypart()} · ${name} · ${s.layer}\nin-App ${Math.round(100 * (b.vis + b.behind) / tot)} % (Ziel ${Math.round(budgetTarget() * 100)}) · sichtbar ${Math.round(100 * b.vis / tot)} · verdeckt ${Math.round(100 * b.behind / tot)}\nMessung ${lastMeasureMs.toFixed(1)} ms · hart ${G.hard.length} · begehbar ${M.walkList.length} · Karten ${G.cards.length} · Verstecke ${M.hides.length}\nRand u/l/r ${M.edges.bottom.length}/${M.edges.left.length}/${M.edges.right.length} · Nische ${G.nicheOk ? "ok" : "–"} · Grün ${G.plantOk ? "ok" : "–"} · k ${L.k.toFixed(2)}\n` + log.join("\n"); }

  function wire() {
    const main = document.getElementById("main");
    listenOn(window, "resize", () => { cancelInteraction(); schedule("Resize"); });
    if (main) {
      const ro = new ResizeObserver(() => schedule("Layout")); ro.observe(main); cleanup.push(() => ro.disconnect());
      listenOn(main, "transitionend", (e) => { if (e.target.classList && (e.target.classList.contains("tab-panel") || e.target.classList.contains("subtab-panel"))) schedule("Panel-Transition beendet"); });
      let lastTop = main.scrollTop;
      listenOn(main, "scroll", () => {
        const dy = main.scrollTop - lastTop; lastTop = main.scrollTop; if (!G || !dy) return;
        cancelInteraction();
        if (s.phase === "in" && s.x >= G.mainR.x && s.y >= G.mainR.y) {
          s.y -= dy;
          s.plan.forEach((a) => { if (a.pts) a.pts.forEach((p) => { if (p) p.y -= dy; }); });
          if (s.cur?.pts) s.cur.pts.forEach((p) => { if (p) p.y -= dy; });
          if (s.hideCard) s.hideCard = { ...s.hideCard, y: s.hideCard.y - dy };
          if (s.y < G.mainR.y - 2 || s.y > G.H + 2) failClosed("aus dem Scrollbereich");
          hideBubble();
        }
        schedule("Scroll");
      }, { passive: true });
    }
    const mo = new MutationObserver((recs) => {
      let tab = false, relevant = false;
      for (const r of recs) {
        const tg = r.target;
        if ([L.layer, L.sky, L.interactions].some((node) => node === tg || node.contains(tg))) continue;
        relevant = true;
        if (r.type === "attributes" && r.attributeName === "class" && tg.classList?.contains("tab-panel")) tab = true;
      }
      // Off (match active or pet disabled) needs no geometry; reactivation re-measures through start().
      if (!relevant || destroyed || mode() === "off") return;
      if (tab) cancelInteraction();
      if (!G?.valid) { start(); return; }
      if (tab && s.phase === "in" && s.x >= G.mainR.x && s.y >= G.mainR.y) schedule("Tabwechsel", { exitNow: true }); else schedule("Mutation");
      if (tab) { clearTimeout(settleTimer); settleTimer = setTimeout(() => rebuild("Panelwechsel abgeschlossen"), 650); }
    });
    mo.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["hidden", "class", "style", "aria-expanded", "open"] });
    cleanup.push(() => mo.disconnect());
    const rootObserver = new MutationObserver(() => { if (mode() !== (s._mode || "")) applyMotion(); else schedule("Root-Attribut"); });
    rootObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "style", "data-theme", "data-variant", "data-tight", "data-autoscale"] });
    cleanup.push(() => rootObserver.disconnect());
    listenOn(window, "mousemove", (e) => {
      const k = L.k || 1, x = e.clientX / k, y = e.clientY / k;
      const safe = !e.target?.closest?.(CTRL + "," + MODAL) || L.interactions.contains(e.target);
      const approaching = cursor && Math.hypot(x - s.x, y - (s.y - 7)) < Math.hypot(cursor.x - s.x, cursor.y - (s.y - 7));
      cursor = { x, y, at: performance.now(), safe, approaching };
    }, { passive: true });
    listenOn(document, "visibilitychange", () => {
      paused = document.hidden;
      if (paused) {
        R.hiddenAt = performance.now(); cancelInteraction();
        cancelAnimationFrame(s.raf); clearTimeout(s.offTimer); s.offTimer = 0;
        clearTimeout(measureTimer); clearTimeout(settleTimer); clearTimeout(retryTimer); clearTimeout(R.timer); R.timer = 0;
        s.raf = 0; hideBubble();
      } else {
        R.reunion = performance.now() - R.hiddenAt >= 30000; s.last = 0;
        if (s.needsStart || !G?.valid) start(); else rebuild("Sichtbarkeit zurück");
        if (mode() === "normal" && !s.raf) s.raf = requestAnimationFrame(tick);
        startQuietClock();
      }
    });
    const motion = matchMedia("(prefers-reduced-motion: reduce)"), motionChanged = () => applyMotion();
    motion.addEventListener?.("change", motionChanged); cleanup.push(() => motion.removeEventListener?.("change", motionChanged));
    const ambientTimer = setInterval(() => { if (G && !paused && S.on) updateAmbient(); }, 60000);
    cleanup.push(() => clearInterval(ambientTimer));
    wireInteraction();
  }
  function destroy() {
    if (destroyed) return;
    cancelInteraction(); destroyed = true;
    cancelAnimationFrame(s.raf);
    [s.offTimer, measureTimer, settleTimer, retryTimer, bubbleTimer, poop.timer, R.timer].forEach(clearTimeout);
    cleanup.splice(0).forEach((fn) => fn());
    [L.layer, L.sky, L.interactions, L.style, document.getElementById("pet-settings-card")].forEach((node) => node?.remove());
    delete window.LoLPet;
  }

  function buildSettingsCard() {
    const host = document.getElementById("subtab-appear"); if (!host || document.getElementById("pet-settings-card")) return;
    const card = document.createElement("section"); card.className = "card"; card.id = "pet-settings-card";
    const h2 = document.createElement("h2"); h2.dataset.i18n = "pet.title"; h2.textContent = t("pet.title");
    const hint = document.createElement("p"); hint.className = "settings-hint"; hint.dataset.i18n = "pet.hint"; hint.textContent = t("pet.hint");
    const toggle = (key, i18n, get, set) => { const l = document.createElement("label"); l.className = "switch-row"; const cb = document.createElement("input"); cb.type = "checkbox"; cb.id = "pet-" + key; cb.setAttribute("role", "switch"); cb.checked = get(); cb.addEventListener("change", () => { set(cb.checked); save(); apply(key); }); const sp = document.createElement("span"); sp.dataset.i18n = i18n; sp.textContent = t(i18n); l.append(cb, " ", sp); return l; };
    const master = toggle("on", "pet.on", () => S.on, (v) => { S.on = v; }); master.classList.add("settings-control-block");
    const row = document.createElement("div"); row.className = "mode-row"; const lab = document.createElement("span"); lab.className = "mode-label"; lab.dataset.i18n = "pet.freq"; lab.textContent = t("pet.freq"); row.appendChild(lab);
    ["rare", "normal", "often"].forEach((v) => { const l = document.createElement("label"); const r = document.createElement("input"); r.type = "radio"; r.name = "petfreq"; r.value = v; r.checked = S.freq === v; r.addEventListener("change", () => { if (r.checked) { S.freq = v; save(); } }); const sp = document.createElement("span"); sp.dataset.i18n = "pet.freq." + v; sp.textContent = t("pet.freq." + v); l.append(r, " ", sp); row.appendChild(l); });
    const grid = document.createElement("div"); grid.className = "toggle-grid"; grid.style.marginTop = "10px";
    grid.append(toggle("bubbles", "pet.bubbles", () => S.bubbles, (v) => { S.bubbles = v; }), toggle("e1", "pet.e1", () => S.e1, (v) => { S.e1 = v; }), toggle("e4", "pet.e4", () => S.e4, (v) => { S.e4 = v; }), toggle("e5", "pet.e5", () => S.e5, (v) => { S.e5 = v; }), toggle("e6", "pet.e6", () => S.e6, (v) => { S.e6 = v; }), toggle("horizon", "pet.horizon", () => S.horizon, (v) => { S.horizon = v; }), toggle("reduce", "pet.reduce", reducedMotion, (v) => { S.reduce = v ? "on" : "off"; }));
    const foot = document.createElement("p"); foot.className = "settings-hint"; foot.dataset.i18n = "pet.footer"; foot.textContent = t("pet.footer");
    const instructions = el("p", "settings-hint", t("pet.instructions")); instructions.dataset.i18n = "pet.instructions";
    const bondText = el("p", "settings-hint"), memoryText = el("p", "settings-hint"), notice = el("p", "settings-hint");
    bondText.id = "pet-bond-summary"; memoryText.id = "pet-memories"; notice.id = "pet-notice";
    Object.assign(L, { bondText, memoryText, notice });
    card.append(h2, hint, master, row, grid, instructions, bondText, memoryText, notice, foot); host.appendChild(card);
    refreshBondText();
  }
  function applyMotion() {
    const next = mode(), previous = s._mode; s._mode = next;
    const checkbox = document.getElementById("pet-reduce"); if (checkbox) checkbox.checked = reducedMotion();
    if (next === previous) return;
    if (next === "off" || previous === "off" || !G?.valid) { start(); return; }
    if (paused) { s.needsStart = true; return; }
    cancelAnimationFrame(s.raf); clearTimeout(s.offTimer); clearTimeout(R.timer);
    s.raf = 0; s.offTimer = 0; R.timer = 0; s.last = 0;
    const stay = s.op > 0 && s.layer === "fg" && M.walkAt(s.x, s.y);
    stopIdle();
    if (next === "normal") {
      if (stay) { s.phase = "in"; s.sprite = "idle0"; }
      else { s.phase = "off"; s.op = 0; }
      s.raf = requestAnimationFrame(tick);
    } else {
      R.arriving = false; s.phase = "static";
      if (stay) s.sprite = "rest0";
      else applyStatic();
      // Running hearts stay visible but stop moving.
      R.hearts.forEach((heart) => { heart.quiet = true; });
      startQuietClock();
    }
    updateAmbient(); paint(0);
  }
  function apply(key) {
    if (key === "reduce") { applyMotion(); return; }
    if (!key || key === "on") { s._mode = mode(); start(); return; }
    if (key === "bubbles" && !S.bubbles) hideBubble();
    if (key === "e4" && !S.e4 && s.lastAct === "niche" && !R.input && !R.action) stopIdle();
    if (key === "e6" && !S.e6 && s.lastAct === "firefly" && !R.input && !R.action) stopIdle();
    if (key === "e5" && !S.e5 && (R.input || R.action?.kind === "feeding")) cancelInteraction();
    if (!paused) updateAmbient();
  }

  function setMatchActive(value) {
    const next = Boolean(value); if (matchActive === next) return;
    matchActive = next; apply();
  }
  function boot() {
    if (destroyed) return;
    matchActive = Boolean(typeof lastLive !== "undefined" && lastLive?.inGame) || (typeof lastPhase !== "undefined" && ["GameStart", "InProgress", "Reconnect"].includes(lastPhase));
    mount(); buildSettingsCard(); wire(); s._mode = mode(); start();
  }
  if (document.readyState === "loading") listenOn(document, "DOMContentLoaded", boot, { once: true }); else boot();
  window.LoLPet = { measure: () => (measure(), G), state: () => ({ phase: s.phase, layer: s.layer, x: s.x, y: s.y, op: s.op, mode: mode(), budget: { ...s.budget }, hard: G && G.hard.length, walkable: M && M.walkList.length, hides: M && M.hides.length, edges: M && { b: M.edges.bottom.length, l: M.edges.left.length, r: M.edges.right.length }, measureMs: lastMeasureMs, log: [...log], bond: { ...BOND, milestones: { ...BOND.milestones }, stage: bondStage() }, food: R.food.map(({ id, slot, reserved, pos }) => ({ id, slot, reserved, pos: pos && { ...pos } })), input: R.input?.kind || "none", activity: R.action?.kind || "idle", storage: storageStatus }), settings: () => ({ ...S }), rebuild: () => rebuild("manuell"), refresh: refreshBondText, setMatchActive, destroy };
})();
