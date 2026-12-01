// The single-file build has no server, so every local file of the app
// (`assets/brand-mark.svg`, `assets/ranks/<tier>.svg`, the two Terminal fonts)
// travels as a data URI instead. The generator can rewrite the paths it sees in
// the source text; paths the UI builds at runtime (rank crests, the titlebar
// mark Dioxus writes straight into the DOM) only meet the map when the
// attribute is set. Hence a shim and not a text replacement — the same pattern
// the pre-cutover build used for the JS shell.
(function standaloneAssetShim() {
  "use strict";

  const map = window.__STANDALONE_ASSETS__;
  if (!map) return;

  // Maps both `assets/x` and `./assets/x` / `/assets/x` spellings.
  const resolve = (value) => {
    if (typeof value !== "string" || !value) return value;
    if (map[value]) return map[value];
    const trimmed = value.replace(/^\.?\//, "");
    return map[trimmed] || value;
  };

  // The stylesheet carries the @font-face rules with the font files' relative
  // paths. A data URI there keeps the Terminal font in the standalone page.
  const rewriteCss = (text) => {
    for (const [path, uri] of Object.entries(map)) text = text.split(path).join(uri);
    return text;
  };

  const srcDescriptor = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src");
  if (srcDescriptor && srcDescriptor.set) {
    Object.defineProperty(HTMLImageElement.prototype, "src", {
      configurable: true,
      enumerable: srcDescriptor.enumerable,
      get() { return srcDescriptor.get.call(this); },
      set(value) { srcDescriptor.set.call(this, resolve(value)); },
    });
  }

  const setAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) {
    if (this instanceof HTMLImageElement && String(name).toLowerCase() === "src") {
      return setAttribute.call(this, name, resolve(value));
    }
    return setAttribute.call(this, name, value);
  };

  // Dioxus writes the app stylesheet once through `dangerous_inner_html`.
  const innerHtml = Object.getOwnPropertyDescriptor(Element.prototype, "innerHTML");
  if (innerHtml && innerHtml.set) {
    Object.defineProperty(Element.prototype, "innerHTML", {
      configurable: true,
      enumerable: innerHtml.enumerable,
      get() { return innerHtml.get.call(this); },
      set(value) {
        const style = this.tagName === "STYLE" && typeof value === "string";
        innerHtml.set.call(this, style ? rewriteCss(value) : value);
      },
    });
  }

  // Layer backgrounds are built at runtime too (`style.backgroundImage`).
  const setProperty = CSSStyleDeclaration.prototype.setProperty;
  CSSStyleDeclaration.prototype.setProperty = function (property, value, priority) {
    return setProperty.call(this, property, resolve(value), priority);
  };
})();
