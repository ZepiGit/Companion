// Some asset paths are built at runtime, such as `assets/ranks/${tier}.svg` for
// rank crests. A plain text replacement in the generator cannot match those, so
// this shim maps them when img.src is set. Without it, rank crests and provider
// icons stay broken images.
(function standaloneAssetShim() {
  const map = window.__STANDALONE_ASSETS__;
  if (!map) return;

  const resolve = (value) => {
    if (typeof value !== "string" || !value) return value;
    if (map[value]) return map[value];
    // Also handle "./assets/..." and leading slashes.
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
