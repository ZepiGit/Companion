// LolData uses the real Data Dragon data, and the embedded fallback applies only
// when the CDN is unreachable, since otherwise icon URLs break and gold
// calculations use wrong prices.
(function lolDataFallback() {
  if (typeof LolData === "undefined") return;
  const fb = window.__LOLDATA_FALLBACK__;
  if (!fb) return;

  function applyMeta() {
    if (!LolData.champs) LolData.champs = fb.champs;
    if (!LolData.runes) LolData.runes = fb.runes;
    if (!LolData.spells) LolData.spells = fb.spells;
    if (!LolData.version) LolData.version = fb.patch;
  }

  function applyItems() {
    if (LolData.items) return;
    LolData.items = fb.items;
    LolData.nameIndex = {};
    for (const id of Object.keys(fb.items)) {
      const it = fb.items[id];
      if (it.purchasable) LolData.nameIndex[LolData.normalize(it.name)] = Number(id);
    }
    if (!LolData.version) LolData.version = fb.patch;
  }

  const realLoadMeta = LolData.loadMeta.bind(LolData);
  LolData.loadMeta = async function loadMetaWithFallback() {
    try {
      await realLoadMeta();
    } catch (error) {
      console.warn("[standalone] Data Dragon meta offline, Fallback aktiv", error);
    }
    applyMeta();
  };

  const realLoad = LolData.load.bind(LolData);
  LolData.load = function loadWithFallback(onReady, onError) {
    try {
      realLoad(
        () => { applyItems(); if (onReady) onReady(); },
        (error) => {
          console.warn("[standalone] Data Dragon items offline, Fallback aktiv", error);
          applyItems();
          if (onReady) onReady(); else if (onError) onError(error);
        }
      );
    } catch (error) {
      applyItems();
      if (onReady) onReady();
    }
  };

  // Safety net in case the CDN hangs instead of failing.
  setTimeout(() => { applyMeta(); applyItems(); }, 4000);
})();
