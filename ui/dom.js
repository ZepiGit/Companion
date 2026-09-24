// Reine DOM-/Format-Helfer — keine App-State-Abhängigkeit, nur `document`.
// Klassisches Skript (gemeinsamer Scope, kein Build-Step): vor main.js geladen,
// damit die Funktionen als Globals bereitstehen. Geteilt von allen Renderern.

const $ = (id) => document.getElementById(id);
// Globale Logging-Funktion für alle App-Fenster (main, overlay, loadscreen).
// Schreibt in das Log-Element (#log), falls vorhanden; sonst Console-Fallback.
function providerDiagnosticText(value) {
  // Nur bekannte Anbieternamen neutralisieren, nie Status, Fehlerursache oder
  // Retry-Hinweise verschlucken. Originaldiagnosen bleiben in der Konsole.
  const text = String(value);
  const label = typeof I18N !== "undefined" ? I18N.t("builds.origin.meta") : "Statistics";
  return text.replace(/\b(?:op\.?gg|u\.gg|blitz(?:\.gg)?|mobalytics(?:\.gg)?|lolalytics(?:\.com)?|deeplol(?:\.gg)?|probuildstats(?:\.com)?|parse\.bot)\b/gi, label);
}

// Originalfehler bleiben unverändert verfügbar, aber nicht als gemischtsprachige Hauptmeldung.
function providerDiagnostic(error) {
  const details = el("details", "data-provenance");
  details.append(el("summary", "", I18N.t("state.diagnostics")), el("pre", "provider-diagnostic", String(error)));
  return details;
}

window.log = function log(line) {
  const logEl = document.getElementById("log");
  if (logEl) {
    const t = new Date().toLocaleTimeString();
    const visibleLine = providerDiagnosticText(line);
    if (visibleLine !== String(line)) console.log(`[LOG] ${line}`);
    logEl.textContent = `[${t}] ${visibleLine}\n` + logEl.textContent;
    if (logEl.textContent.length > 8000) {
      logEl.textContent = logEl.textContent.slice(0, 6000);
    }
  } else {
    console.log(`[LOG] ${line}`);
  }
};


function el(tag, cls, text) {
  const d = document.createElement(tag);
  if (cls) d.className = cls;
  if (text != null) d.textContent = text;
  return d;
}

// Remote Bilder koennen beim App-Start kurz vor dem CDN-Metadaten-Request
// eintreffen. Pro Bildelement gibt es deshalb genau EINEN Cache-brechenden Retry; ein
// dauerhafter Fehler entfernt `src` und blendet das Bild aus. `src=""` ist
// ausdruecklich verboten: Chromium interpretiert es als aktuelle Dokument-URL
// und zeigte dadurch Broken-Image-Glyphen bzw. lud die ganze Seite erneut.
const IMG_RETRY_DELAY_MS = 700;

function imageRetryUrl(source) {
  try {
    const retry = new URL(source, document.baseURI);
    retry.searchParams.set("_lolc_retry", "1");
    return retry.href;
  } catch {
    return source;
  }
}

function setImgSrc(image, url, fallbackUrl) {
  const generation = (image.__lolcImageGeneration || 0) + 1;
  image.__lolcImageGeneration = generation;
  const sources = [url, fallbackUrl]
    .map((source) => (typeof source === "string" ? source.trim() : ""))
    .filter((source, index, all) => source && all.indexOf(source) === index);
  if (!sources.length) {
    image.removeAttribute("src");
    image.hidden = true;
    return image;
  }
  // Gleiche Quelle und bereits geladen: kein erneutes src-Setzen — der
  // Browser würde sonst (Re-)Decode und onloads je Render-Tick neu fahren.
  // Fehlgeschlagene Bilder bleiben hidden und probieren den nächsten Tick
  // wieder den vollen Pfad (Retry-Logik unten unangetastet).
  if (!image.hidden && image.complete && image.getAttribute("src") === sources[0]) return image;

  let sourceIndex = 0;
  let retried = false;
  const markMissing = () => {
    image.removeAttribute("src");
    image.hidden = true;
    image.classList.add("img-missing");
  };
  image.onload = () => {
    if (image.__lolcImageGeneration !== generation) return;
    image.hidden = false;
    image.classList.remove("img-missing");
  };
  image.onerror = () => {
    if (image.__lolcImageGeneration !== generation) return;
    const source = sources[sourceIndex];
    if (source.startsWith("https://") && !retried) {
      retried = true;
      image.removeAttribute("src");
      setTimeout(() => {
        if (image.__lolcImageGeneration === generation) image.src = imageRetryUrl(source);
      }, IMG_RETRY_DELAY_MS);
      return;
    }
    sourceIndex += 1;
    retried = false;
    if (sourceIndex < sources.length) {
      image.removeAttribute("src");
      image.src = sources[sourceIndex];
      return;
    }
    markMissing();
  };
  image.hidden = false;
  image.src = sources[0];
  return image;
}

function imgEl(url, cls, title, fallbackUrl) {
  const i = document.createElement("img");
  if (cls) i.className = cls;
  if (title) i.title = title;
  i.alt = title || "";
  i.decoding = "async";
  return setImgSrc(i, url, fallbackUrl);
}

// Inline-SVG-Icon ohne innerHTML: baut ein <svg> mit beliebigen Formen
// (circle/path/…) über createElementNS. Farbe/Strichstärke kommen aus dem CSS
// (currentColor) — dekorativ, daher aria-hidden. `shapes` = [{ tag, attrs }].
function svgEl(viewBox, shapes, cls, size) {
  const NS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", viewBox);
  if (size) {
    svg.setAttribute("width", size);
    svg.setAttribute("height", size);
  }
  if (cls) svg.setAttribute("class", cls);
  svg.setAttribute("aria-hidden", "true");
  for (const s of shapes) {
    const node = document.createElementNS(NS, s.tag);
    for (const [k, v] of Object.entries(s.attrs)) node.setAttribute(k, v);
    svg.appendChild(node);
  }
  return svg;
}

function pct(x) {
  return `${(x * 100).toFixed(1)}%`;
}

function fmtTime(seconds) {
  const m = Math.floor(seconds / 60);
  const s = Math.floor(seconds % 60).toString().padStart(2, "0");
  return `${m}:${s}`;
}

function timeAgo(ts) {
  const diff = Date.now() - ts;
  const sec = Math.floor(diff / 1000);
  const min = Math.floor(sec / 60);
  const h = Math.floor(min / 60);
  const days = Math.floor(h / 24);

  // I18N ist optional: dom.js läuft auch in Fenstern ohne i18n.js (Loadscreen)
  // und ggf. vor i18n.js — Zugriff daher defensiv, Fallback "en".
  const hasI18n = typeof I18N !== "undefined";
  let lang = hasI18n ? I18N.getLang() : "en";
  const fr = lang === "fr"; // Easter Egg: Intl kennt kein Baguette → EN + baguettify
  if (fr) lang = "en";
  let rtf;
  try {
    rtf = new Intl.RelativeTimeFormat(lang, { numeric: "auto" });
  } catch {
    rtf = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  }

  // Gröbste passende Einheit (Sekunden < Minuten < Stunden < Tage) wie bisher
  let out;
  if (sec < 60) out = rtf.format(-sec, "second");
  else if (min < 60) out = rtf.format(-min, "minute");
  else if (h < 24) out = rtf.format(-h, "hour");
  else out = rtf.format(-days, "day");

  return fr && hasI18n ? I18N.baguettify(out) : out;
}

// Level-Matrix Q–R × 1–18 (Empfehlungen + ProBuild-Details)
function skillMatrix(order) {
  const matrix = el("div", "skill-matrix");
  for (const key of ["Q", "W", "E", "R"]) {
    const row = el("div", "sm-row");
    row.appendChild(el("span", `sm-key sk-${key}`, key));
    for (let lvl = 0; lvl < 18; lvl++) {
      const taken = order[lvl] === key;
      row.appendChild(
        el("span", `sm-cell${taken ? ` on sk-${key}` : ""}`, taken ? String(lvl + 1) : "")
      );
    }
    matrix.appendChild(row);
  }
  return matrix;
}

// Skill-Order auf volle 18 Level bringen: R liegt auf 6/11/16, die Basis-
// Skills kommen aus der Provider-Reihenfolge; fehlende Slots werden aus der
// Max-Priorität aufgefüllt. Manche Provider liefern nur ~16 Level.
function fullSkillOrder(order, priority) {
  order = (order || []).filter(Boolean);
  const hasFullR = order.filter((k) => k === "R").length >= 3;
  if (order.length >= 18 && hasFullR) return order.slice(0, 18);
  const basics = order.filter((k) => k !== "R");
  const prio = (priority || []).filter((k) => k !== "R");
  const caps = { Q: 5, W: 5, E: 5 };
  const taken = { Q: 0, W: 0, E: 0 };
  let bi = 0;
  const nextBasic = () => {
    while (bi < basics.length) {
      const k = basics[bi++];
      if (taken[k] < (caps[k] || 5)) { taken[k]++; return k; }
    }
    for (const k of prio) if (taken[k] < (caps[k] || 5)) { taken[k]++; return k; }
    return "";
  };
  const out = [];
  for (let lvl = 1; lvl <= 18; lvl++) {
    out.push(lvl === 6 || lvl === 11 || lvl === 16 ? "R" : nextBasic());
  }
  return out;
}

// ── State-Card ─────────────────────────────────────────────────────────────
// EIN Zustands-Block für Lade-/Leer-/Fehler-/Nicht-verfügbar-Zustände statt
// stiller [hidden]-Flächen (CSS: .state-card in style.css).
//   kind:     "loading" | "nodata" | "unavailable" | "needs-context" | "error"
//   titleKey: i18n-Key des Status-Labels (meist "state.<kind>")
//   bodyKey:  i18n-Key der Ein-Satz-Erklärung (optional, feature-spezifisch)
//   action:   optional { labelKey, onClick } → .mini-Button als Ausweg
// data-i18n auf Label/Body/Button → Sprachwechsel übersetzt live nach; der
// Initialtext kommt aus I18N.t() (Fallback: der Key selbst, falls i18n noch
// nicht geladen ist — praktisch nie, stateCard läuft erst zur Laufzeit).
function stateCard(kind, titleKey, bodyKey, action) {
  const card = el("div", `state-card state-card--${kind}`);
  card.setAttribute("role", kind === "error" ? "alert" : "status");
  // typeof-Guard statt window.I18N: `const I18N` (classic script) landet als
  // Binding im globalen Scope, aber NICHT als window-Property. Der Loadscreen
  // lädt kein i18n.js — dort fällt t() auf den Key zurück.
  const t = (k) => (typeof I18N !== "undefined" && typeof I18N.t === "function" ? I18N.t(k) : k);
  const label = el("span", "state-card-label", t(titleKey));
  label.dataset.i18n = titleKey;
  card.appendChild(label);
  if (bodyKey) {
    const body = el("p", "state-card-body", t(bodyKey));
    body.dataset.i18n = bodyKey;
    card.appendChild(body);
  }
  if (action && typeof action.onClick === "function") {
    const btn = el("button", "mini", t(action.labelKey));
    btn.dataset.i18n = action.labelKey;
    btn.addEventListener("click", action.onClick);
    card.appendChild(btn);
  }
  return card;
}
