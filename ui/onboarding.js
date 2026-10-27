// First-run onboarding: one overlay for the language and the data region.
// Terminal is the fixed design and needs no choice. Afterwards `onboarded_v1` is set and the overlay never
// reappears. Skip sets the key too, so there is no nag screen.
//
// A scrollable card with two blocks instead of a wizard state machine. The language applies at once, the region
// on the next data fetch, and the done button only closes the overlay.
//
// Runs ONLY in the main window (storage.js ENTRYPOINTS "main"). The overlay and the loading screen do not load it.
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

  const langBlock = make("div", "onboarding-block");
  // Accessible name for the combobox (WCAG 4.1.2). The visible h3 heading is linked by id,
  // so screen readers announce more than "combobox".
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

  // The data region stays selectable regardless of the fixed terminal design.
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
    // Keep the settings selection in sync so both surfaces match.
    if (source) source.value = regionSelect.value;
  });
  regionBlock.appendChild(regionSelect);
  card.appendChild(regionBlock);

  // Both exits set the key, so there is no recurring nag.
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

  // Language change: refresh the overlay's own labels. The global I18N.apply() only reaches
  // data-i18n nodes of the static markup.
  function retranslate() {
    title.textContent = t("onboarding.title");
    card.querySelector(".settings-hint").textContent = t("onboarding.intro");
    const titles = card.querySelectorAll(".onboarding-block-title");
    if (titles[0]) titles[0].textContent = t("settings.language");
    if (titles[1]) titles[1].textContent = t("settings.region");
    skip.textContent = t("onboarding.skip");
    done.textContent = t("onboarding.done");
    // Also re-read the region option labels. They were copied from #rec-region when the overlay was built,
    // and would otherwise stay in the old language after the user switched language inside the overlay.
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
    // Focus trap: while the overlay is open, Tab stays inside it.
    if (event.key !== "Tab") return;
    const focusables = overlay.querySelectorAll("button, select");
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    // A backdrop click or similar sets activeElement to body. Without this guard, Tab would
    // move into the main UI behind the modal overlay, which breaks the promise of aria-modal.
    // Pull focus back into the dialog.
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
