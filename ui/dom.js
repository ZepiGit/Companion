// DOM and format helpers. They depend only on `document`, not on app state.
// Classic script loaded before main.js, so the functions are globals. Shared
// by all renderers.

const $ = (id) => document.getElementById(id);
function providerDiagnosticText(value) {
  // Replace only known provider names. Status, error cause and retry hints
  // stay visible. The original diagnostics stay in the console.
  const text = String(value);
  const label = typeof I18N !== "undefined" ? I18N.t("builds.origin.meta") : "Statistics";
  return text.replace(/\b(?:op\.?gg|u\.gg|blitz(?:\.gg)?|mobalytics(?:\.gg)?|lolalytics(?:\.com)?|deeplol(?:\.gg)?|probuildstats(?:\.com)?|parse\.bot)\b/gi, label);
}

// The original error stays available, but not as the main message, which may
// mix languages.
function providerDiagnostic(error) {
  const details = el("details", "data-provenance");
  details.append(el("summary", "", I18N.t("state.diagnostics")), el("pre", "provider-diagnostic", String(error)));
  return details;
}

// Log to the #log element if it exists, otherwise to the console. Used by all
// app windows (main, overlay, loadscreen).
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

// Remote images can fail at app start, before the CDN metadata request is
// ready. Each image gets one cache-busting retry, then src is removed and the
// image is hidden. Never set src="": Chromium resolves it to the document URL
// and reloads the page.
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
  // Same source and already loaded: skip. Setting src again would make the
  // browser decode the image on every render tick. Failed images stay hidden
  // and take the full path again on the next tick.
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

// Inline SVG icon built with createElementNS, not innerHTML. Color and stroke
// come from CSS (currentColor). The icon is decorative, so it is aria-hidden.
// shapes is an array of { tag, attrs }.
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

  // I18N is optional. dom.js also runs in windows without i18n.js (loadscreen),
  // and possibly before i18n.js loads, so access it defensively and fall back
  // to English.
  const hasI18n = typeof I18N !== "undefined";
  let lang = hasI18n ? I18N.getLang() : "en";
  // Easter egg: Intl has no baguette, so format in English and baguettify.
  const fr = lang === "fr";
  if (fr) lang = "en";
  let rtf;
  try {
    rtf = new Intl.RelativeTimeFormat(lang, { numeric: "auto" });
  } catch {
    rtf = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  }

  let out;
  if (sec < 60) out = rtf.format(-sec, "second");
  else if (min < 60) out = rtf.format(-min, "minute");
  else if (h < 24) out = rtf.format(-h, "hour");
  else out = rtf.format(-days, "day");

  return fr && hasI18n ? I18N.baguettify(out) : out;
}

// Level grid for Q, W, E and R across levels 1-18. Used by recommendations
// and ProBuild details.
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

// Pad the skill order to 18 levels. R is fixed at levels 6, 11 and 16. The
// basic skills come from the provider order, and missing slots are filled
// from the max priority. Some providers return only about 16 levels.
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

// One block for loading, empty, error and unavailable states, instead of
// silently hidden areas. Styled by .state-card in style.css.
//   kind:     "loading" | "nodata" | "unavailable" | "needs-context" | "error"
//   titleKey: i18n key of the status label (usually "state.<kind>")
//   bodyKey:  optional i18n key of a one-sentence explanation
//   action:   optional { labelKey, onClick }, shown as a .mini button
// data-i18n on the label, body and button lets a language switch update them.
// The initial text comes from I18N.t(). If i18n is not loaded yet, the key
// itself is shown.
function stateCard(kind, titleKey, bodyKey, action) {
  const card = el("div", `state-card state-card--${kind}`);
  card.setAttribute("role", kind === "error" ? "alert" : "status");
  // Use a typeof guard, not window.I18N. A top-level const in a classic script
  // is a global binding, not a window property. The loadscreen does not load
  // i18n.js, so t() falls back to the key there.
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
