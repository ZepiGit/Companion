// Erststart-Onboarding: ein einziges Overlay für Sprache und Datenregion.
// Terminal ist das feste Design und braucht keine Auswahl. Danach wird `onboarded_v1` gesetzt und das Overlay
// erscheint nie wieder (Skip setzt den Key ebenfalls: kein Nag-Screen).
//
// Eine scrollbare Karte mit zwei Blöcken statt einer Wizard-State-Machine —
// die Sprache wirkt sofort, die Region beim nächsten Datenabruf,
// „Los geht's" schließt nur. Das hält den Code klein und den Nutzer schnell
// im Produkt.
//
// Läuft NUR im Hauptfenster (storage.js-ENTRYPOINTS "main"); Overlay und
// Loadscreen laden dieses Skript nicht.
(function onboarding() {
  const KEY = "onboarded_v1";
  if (typeof AppStorage === "undefined" || AppStorage.getItem(KEY) === "1") return;

  const t = (key) => (typeof I18N !== "undefined" ? I18N.t(key) : key);
  const make = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  };

  const overlay = make("div", "onboarding-overlay");
  overlay.id = "onboarding-overlay";
  overlay.setAttribute("role", "dialog");
  overlay.setAttribute("aria-modal", "true");
  overlay.setAttribute("aria-labelledby", "onboarding-title");

  const card = make("div", "onboarding-card card");
  const title = make("h2", "onboarding-title", t("onboarding.title"));
  title.id = "onboarding-title";
  card.appendChild(title);
  card.appendChild(make("p", "settings-hint", t("onboarding.intro")));

  // ── Sprache: wirkt sofort und übersetzt das Overlay gleich mit. ──
  const langBlock = make("div", "onboarding-block");
  // Accessible Name für die Combobox (WCAG 4.1.2): die sichtbare h3-Überschrift
  // wird per id verknüpft — ohne den verkündeten Screenreadern nur „combobox“.
  const langTitle = make("h3", "onboarding-block-title", t("settings.language"));
  langTitle.id = "onboarding-lang-title";
  langBlock.appendChild(langTitle);
  const langSelect = document.createElement("select");
  langSelect.id = "onboarding-lang";
  langSelect.className = "lang-select";
  langSelect.setAttribute("aria-labelledby", "onboarding-lang-title");
  if (typeof I18N !== "undefined") {
    for (const lang of I18N.LANGS) {
      const option = document.createElement("option");
      option.value = lang.code;
      option.textContent = `${lang.flag} ${lang.name}`;
      langSelect.appendChild(option);
    }
    langSelect.value = I18N.getLang();
    langSelect.addEventListener("change", () => {
      I18N.setLang(langSelect.value);
      retranslate();
    });
  }
  langBlock.appendChild(langSelect);
  card.appendChild(langBlock);

  // Datenregion bleibt unabhängig vom festen Terminal-Design wählbar.
  const regionBlock = make("div", "onboarding-block");
  const regionTitle = make("h3", "onboarding-block-title", t("settings.region"));
  regionTitle.id = "onboarding-region-title";
  regionBlock.appendChild(regionTitle);
  regionBlock.appendChild(make("p", "settings-hint", t("settings.regionHint")));
  const regionSelect = document.createElement("select");
  regionSelect.id = "onboarding-region";
  regionSelect.className = "lang-select";
  regionSelect.setAttribute("aria-labelledby", "onboarding-region-title");
  const source = document.getElementById("rec-region");
  const regions = source
    ? [...source.options].map((option) => [option.value, option.textContent])
    : [["GLOBAL", "Global (All Regions)"]];
  for (const [value, label] of regions) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = label;
    regionSelect.appendChild(option);
  }
  regionSelect.value = AppStorage.getItem("recRegion_v1") || "GLOBAL";
  regionSelect.addEventListener("change", () => {
    AppStorage.setItem("recRegion_v1", regionSelect.value);
    // Die Settings-Auswahl mitziehen, damit beide Oberflächen übereinstimmen.
    if (source) source.value = regionSelect.value;
  });
  regionBlock.appendChild(regionSelect);
  card.appendChild(regionBlock);

  // ── Abschluss: beide Wege setzen den Key (kein wiederkehrender Nag). ──
  const actions = make("div", "onboarding-actions");
  const skip = document.createElement("button");
  skip.type = "button";
  skip.id = "onboarding-skip";
  skip.className = "btn secondary";
  skip.textContent = t("onboarding.skip");
  const done = document.createElement("button");
  done.type = "button";
  done.id = "onboarding-done";
  done.className = "btn primary";
  done.textContent = t("onboarding.done");
  actions.append(skip, done);
  card.appendChild(actions);

  overlay.appendChild(card);
  document.body.appendChild(overlay);

  // Sprachwechsel im Overlay: eigene Beschriftungen nachziehen (die globale
  // I18N.apply() erreicht nur data-i18n-Knoten des statischen Markups).
  function retranslate() {
    title.textContent = t("onboarding.title");
    card.querySelector(".settings-hint").textContent = t("onboarding.intro");
    const titles = card.querySelectorAll(".onboarding-block-title");
    if (titles[0]) titles[0].textContent = t("settings.language");
    if (titles[1]) titles[1].textContent = t("settings.region");
    skip.textContent = t("onboarding.skip");
    done.textContent = t("onboarding.done");
    // Regions-Optionslabels ebenfalls neu einsammeln: sie wurden beim Build
    // aus #rec-region kopiert und blieben sonst in der alten Sprache stehen,
    // obwohl der Nutzer mitten im Overlay die Sprache gewechselt hat.
    if (source) {
      const fresh = [...source.options].map((option) => [option.value, option.textContent]);
      for (let index = 0; index < fresh.length && index < regionSelect.options.length; index += 1) {
        regionSelect.options[index].textContent = fresh[index][1];
      }
    }
  }

  function close() {
    AppStorage.setItem(KEY, "1");
    overlay.remove();
    document.removeEventListener("keydown", onKeydown);
  }

  function onKeydown(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    }
    // Fokusfalle: solange das Overlay steht, bleibt Tab darin.
    if (event.key !== "Tab") return;
    const focusables = overlay.querySelectorAll("button, select");
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    // Backdrop-Klick o. Ä. setzt activeElement auf body — ohne dieses Abfangen
    // liefe Tab ins Haupt-UI HINTER dem modalen Overlay (aria-modal bricht
    // sonst sein Versprechen). Fokus zurück in den Dialog ziehen.
    if (!overlay.contains(document.activeElement)) {
      event.preventDefault();
      first.focus();
      return;
    }
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  skip.addEventListener("click", close);
  done.addEventListener("click", close);
  document.addEventListener("keydown", onKeydown);
  done.focus();
})();
