// Einige Asset-Pfade werden zur Laufzeit zusammengesetzt (z. B.
// rankCrest: `assets/ranks/${tier}.svg`). Reine Textersetzung im Generator
// kann die nicht treffen, deshalb hier ein Mapping beim Setzen von img.src.
// Ohne diesen Shim bleiben Rang-Crests und Provider-Icons tote Bilder.
(function standaloneAssetShim() {
  const map = window.__STANDALONE_ASSETS__;
  if (!map) return;

  const resolve = (value) => {
    if (typeof value !== "string" || !value) return value;
    if (map[value]) return map[value];
    // Auch "./assets/..." und fuehrende Slashes abfangen.
    const trimmed = value.replace(/^\.?\//, "");
    return map[trimmed] || value;
  };

  const descriptor = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src");
  if (descriptor && descriptor.set) {
    Object.defineProperty(HTMLImageElement.prototype, "src", {
      configurable: true,
      enumerable: descriptor.enumerable,
      get() { return descriptor.get.call(this); },
      set(value) { descriptor.set.call(this, resolve(value)); },
    });
  }

  const setAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) {
    if (this instanceof HTMLImageElement && String(name).toLowerCase() === "src") {
      return setAttribute.call(this, name, resolve(value));
    }
    return setAttribute.call(this, name, value);
  };
})();
