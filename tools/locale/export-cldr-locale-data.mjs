// Generates the locale data of the application-locale resolution
// (crates/companion-core/src/overlay/app_locale/data.rs):
//
//   node tools/locale/export-cldr-locale-data.mjs [--cldr DIR]          write data.rs
//   node tools/locale/export-cldr-locale-data.mjs [--cldr DIR] --check  compare, exit 1 on divergence
//
// The CLDR tables come from three files of unicode-org/cldr at CLDR_COMMIT:
// common/supplemental/supplementalMetadata.xml (the alias rules),
// common/supplemental/supplementalData.xml (parentLocales) and
// common/supplemental/likelySubtags.xml. With --cldr DIR they are read from
// DIR (same file names), otherwise downloaded at the pinned commit. The
// output is formatted with rustfmt, so a rerun reproduces it byte for byte.
//
// The alias rules are split as ICU4X splits them for LocaleCanonicalizer
// (provider/source/src/locale/aliases.rs): rules whose type or replacement
// is no valid language identifier are dropped; language rules with variants
// are ordered by the number of their subtags, then alphabetically (UTS #35
// Annex C). The likely-subtag tables are restricted to the languages of
// EDGE_LOCALES and of their parent `no`: only a language of a shipped
// locale can reach one, so the likely subtags of any other language cannot
// change a resolution.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const OUTPUT = join(ROOT, "crates", "companion-core", "src", "overlay", "app_locale", "data.rs");
const CLDR_COMMIT = "b54de1a9906cdd59095d8a5535d8397d78938286";
const CLDR_FILES = ["supplementalMetadata.xml", "supplementalData.xml", "likelySubtags.xml"];

// The display languages of Microsoft Edge on Windows, as documented in
// https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-languages
// (MicrosoftDocs/Edge-Enterprise, edgeenterprise/microsoft-edge-supported-languages.md
// at 76844e8037a562830bed88251bdc4c96b85554bb), in the order of the table:
// [documented code, BCP 47 tag]. The tag is the code, except for the United
// States English row (`en`), which is Chromium's `en-US`, and Valencian,
// documented as `ca-Es-VALENCIA` (BCP 47 case: `ca-ES-valencia`).
const EDGE_DOCUMENTED = [
  ["af", "af"], ["sq", "sq"], ["am", "am"], ["ar", "ar"], ["as", "as"], ["az", "az"],
  ["bn-IN", "bn-IN"], ["eu", "eu"], ["bs", "bs"], ["bg", "bg"], ["ca", "ca"],
  ["zh-CN", "zh-CN"], ["zh-TW", "zh-TW"], ["hr", "hr"], ["cs", "cs"], ["da", "da"],
  ["nl", "nl"], ["en-GB", "en-GB"], ["en", "en-US"], ["et", "et"], ["fil", "fil"],
  ["fi", "fi"], ["fr-CA", "fr-CA"], ["fr", "fr"], ["gl", "gl"], ["ka", "ka"], ["de", "de"],
  ["el", "el"], ["gu", "gu"], ["he", "he"], ["hi", "hi"], ["hu", "hu"], ["is", "is"],
  ["id", "id"], ["ga", "ga"], ["it", "it"], ["ja", "ja"], ["kn", "kn"], ["kk", "kk"],
  ["km", "km"], ["kok", "kok"], ["ko", "ko"], ["lo", "lo"], ["lv", "lv"], ["lt", "lt"],
  ["lb", "lb"], ["mk", "mk"], ["ms", "ms"], ["ml", "ml"], ["mt", "mt"], ["mi", "mi"],
  ["mr", "mr"], ["ne", "ne"], ["nb", "nb"], ["nn", "nn"], ["or", "or"], ["fa", "fa"],
  ["pl", "pl"], ["pt-BR", "pt-BR"], ["pt-PT", "pt-PT"], ["pa", "pa"], ["quz", "quz"],
  ["ro", "ro"], ["ru", "ru"], ["gd", "gd"], ["sr-Cyrl-BA", "sr-Cyrl-BA"],
  ["sr-Cyrl-RS", "sr-Cyrl-RS"], ["sr-Latn-RS", "sr-Latn-RS"], ["sk", "sk"], ["sl", "sl"],
  ["es-MX", "es-MX"], ["es", "es"], ["sv", "sv"], ["ta", "ta"], ["tt", "tt"], ["te", "te"],
  ["th", "th"], ["tr", "tr"], ["uk", "uk"], ["ur", "ur"], ["ug", "ug"],
  ["ca-Es-VALENCIA", "ca-ES-valencia"], ["vi", "vi"], ["cy", "cy"],
];
// "Microsoft Edge supports 84 display languages on Windows".
const EDGE_COUNT = 84;

const args = process.argv.slice(2);
const CHECK = args.includes("--check");
const cldrIndex = args.indexOf("--cldr");
const CLDR_DIR = cldrIndex >= 0 ? args[cldrIndex + 1] : null;
if (cldrIndex >= 0 && !CLDR_DIR) {
  console.error("--cldr needs a directory");
  process.exit(2);
}

async function cldrFile(name) {
  if (CLDR_DIR) return readFileSync(join(CLDR_DIR, name), "utf8");
  const url = `https://raw.githubusercontent.com/unicode-org/cldr/${CLDR_COMMIT}/common/supplemental/${name}`;
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return response.text();
}

const withoutComments = (xml) => xml.replace(/<!--[\s\S]*?-->/g, "");

// Every `<element a="…" b="…"/>` of the document as an attribute object.
function elements(xml, name) {
  const pattern = new RegExp(`<${name}\\s([^>]*?)/?>`, "g");
  return [...xml.matchAll(pattern)].map(([, attributes]) =>
    Object.fromEntries([...attributes.matchAll(/([\w:]+)="([^"]*)"/g)].map(([, key, value]) => [key, value])),
  );
}

const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

// A Unicode language identifier as ICU4X parses one (`_` or `-` between
// subtags): language (2–3 letters; ICU4X has no longer ones), optional script, optional
// region, variants; null where it is none. Subtags in canonical case,
// variants sorted.
function languageIdentifier(text) {
  const parts = text.split(/[-_]/);
  const language = parts.shift().toLowerCase();
  if (!/^[a-z]{2,3}$/.test(language)) return null;
  let script = null;
  let region = null;
  if (parts.length && /^[a-z]{4}$/i.test(parts[0])) {
    script = parts[0][0].toUpperCase() + parts[0].slice(1).toLowerCase();
    parts.shift();
  }
  if (parts.length && /^(?:[a-z]{2}|[0-9]{3})$/i.test(parts[0])) {
    region = parts.shift().toUpperCase();
  }
  const variants = parts.map((part) => part.toLowerCase());
  if (!variants.every((variant) => /^(?:[a-z0-9]{5,8}|[0-9][a-z0-9]{3})$/.test(variant))) return null;
  if (new Set(variants).size !== variants.length) return null;
  variants.sort(compare);
  return { language, script, region, variants };
}

const identifierText = ({ language, script, region, variants }) =>
  [language, script, region, ...variants].filter(Boolean).join("-");

const isScript = (text) => /^[A-Za-z]{4}$/.test(text);
const isRegion = (text) => /^(?:[A-Za-z]{2}|[0-9]{3})$/.test(text);
const isVariant = (text) => /^(?:[a-z0-9]{5,8}|[0-9][a-z0-9]{3})$/i.test(text);

function aliases(metadata) {
  const languageVariants = [];
  const signLanguages = new Map();
  const languages = new Map();
  for (const { type, replacement } of elements(metadata, "languageAlias")) {
    const from = languageIdentifier(type);
    const to = languageIdentifier(replacement);
    if (!from || !to) continue;
    const hasVariants = from.variants.length > 0;
    if (!from.script && !from.region && hasVariants) {
      languageVariants.push([from, to]);
    } else if (!from.script && !from.region && from.language !== "und") {
      languages.set(from.language, identifierText(to));
    } else if (
      from.language === "sgn" &&
      !from.script &&
      from.region &&
      !hasVariants &&
      to.language !== "und" &&
      !to.script &&
      !to.region &&
      to.variants.length === 0
    ) {
      signLanguages.set(from.region, to.language);
    } else {
      // ICU4X refuses data with such a rule; so does this port.
      throw new Error(`languageAlias ${type} -> ${replacement} fits no rule class`);
    }
  }
  const size = (id) => id.variants.length + (id.language !== "und") + !!id.script + !!id.region;
  languageVariants.sort(
    ([a], [b]) =>
      size(b) - size(a) ||
      compare(a.language, b.language) ||
      compare(a.script ?? "", b.script ?? "") ||
      compare(a.region ?? "", b.region ?? "") ||
      compare(a.variants.join("-"), b.variants.join("-")),
  );

  const scripts = new Map();
  for (const { type, replacement } of elements(metadata, "scriptAlias")) {
    if (isScript(type) && isScript(replacement)) scripts.set(type, replacement);
  }

  const territories = new Map();
  const complexTerritories = new Map();
  for (const { type, replacement } of elements(metadata, "territoryAlias")) {
    if (!isRegion(type)) continue;
    if (isRegion(replacement)) {
      territories.set(type.toUpperCase(), replacement.toUpperCase());
    } else {
      const regions = replacement.split(" ").filter(isRegion);
      // An empty list changes nothing in ICU4X either.
      if (regions.length) complexTerritories.set(type.toUpperCase(), regions);
    }
  }

  const variants = new Map();
  for (const { type, replacement } of elements(metadata, "variantAlias")) {
    if (isVariant(replacement)) variants.set(type.toLowerCase(), replacement.toLowerCase());
  }
  return { languageVariants, signLanguages, languages, scripts, territories, complexTerritories, variants };
}

function parentLocales(data) {
  const block = data.match(/<parentLocales>([\s\S]*?)<\/parentLocales>/);
  if (!block) throw new Error("no parentLocales without component");
  const parents = [];
  for (const { parent, locales } of elements(block[1], "parentLocale")) {
    const children = locales.split(/\s+/).filter(Boolean).map((child) => child.replace(/_/g, "-"));
    if (parent === "root") {
      // Language-script locales whose script is not the likely one: the
      // fallback goes to the root for every language-script locale anyway.
      for (const child of children) {
        const id = languageIdentifier(child);
        if (!id?.script || id.region || id.variants.length) throw new Error(`root parent of ${child}`);
      }
      continue;
    }
    parents.push([parent.replace(/_/g, "-"), children]);
  }
  return parents.sort(([a], [b]) => compare(a, b));
}

function likelySubtags(likely, languages) {
  const entries = elements(likely, "likelySubtag").map(({ from, to }) => [
    languageIdentifier(from),
    languageIdentifier(to),
  ]);
  const own = new Map();
  for (const [from, to] of entries) {
    if (from && languages.has(from.language) && !from.script && !from.region) {
      own.set(from.language, [to.script, to.region]);
    }
  }
  const missing = [...languages].filter((language) => !own.has(language));
  if (missing.length) throw new Error(`no likely subtags for ${missing.join(", ")}`);
  const regional = [];
  const scriptRegions = [];
  for (const [from, to] of entries) {
    if (!from || !languages.has(from.language)) continue;
    if (to.language !== from.language) throw new Error(`likely subtags change ${from.language}`);
    if (from.region && !from.script && to.script !== own.get(from.language)[0]) {
      regional.push([from.language, from.region, to.script]);
    }
    if (from.script && !from.region) scriptRegions.push([from.language, from.script, to.region]);
  }
  const byFirstTwo = (a, b) => compare(a[0], b[0]) || compare(a[1], b[1]);
  return {
    own: [...own].map(([language, [script, region]]) => [language, script, region]).sort(byFirstTwo),
    regional: regional.sort(byFirstTwo),
    scriptRegions: scriptRegions.sort(byFirstTwo),
  };
}

const quote = (text) => JSON.stringify(text);
const list = (items) => `&[${items.map(quote).join(", ")}]`;

function rust({ edge, alias, parents, likely }) {
  const table = (doc, name, type, rows) =>
    `${doc}\npub(super) const ${name}: [${type}; ${rows.length}] = [\n${rows.map((row) => `    ${row},\n`).join("")}];\n`;
  const pairs = (map) => [...map].sort(([a], [b]) => compare(a, b)).map(([a, b]) => `(${quote(a)}, ${quote(b)})`);
  return [
    `//! Locale data of [\`super\`], generated by tools/locale/export-cldr-locale-data.mjs from`,
    `//! CLDR (unicode-org/cldr at \`${CLDR_COMMIT}\`) and from Microsoft's list of the`,
    `//! display languages of Edge. Regenerate instead of editing.`,
    ``,
    `/// The CLDR commit of the tables.`,
    `pub(super) const CLDR_COMMIT: &str = ${quote(CLDR_COMMIT)};`,
    ``,
    `/// The display languages of Microsoft Edge on Windows`,
    `/// (<https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-languages>),`,
    `/// as BCP 47 tags in ascending order: the documented United States English`,
    `/// \`en\` is Chromium's \`en-US\`, the documented \`ca-Es-VALENCIA\` is`,
    `/// \`ca-ES-valencia\`.`,
    `pub const EDGE_LOCALES: [&str; ${edge.length}] = [${edge.map(quote).join(", ")}];`,
    ``,
    table(
      `/// \`languageAlias\` rules of a language (or \`und\`) with variants, most subtags\n/// first: (language, variants, replacement).`,
      "LANGUAGE_VARIANT_ALIASES",
      "(&str, &[&str], &str)",
      alias.languageVariants.map(
        ([from, to]) => `(${quote(from.language)}, ${list(from.variants)}, ${quote(identifierText(to))})`,
      ),
    ),
    table(
      `/// \`languageAlias\` rules \`sgn-<region>\`: (region, sign language).`,
      "SIGN_LANGUAGE_ALIASES",
      "(&str, &str)",
      pairs(alias.signLanguages),
    ),
    table(
      `/// \`languageAlias\` rules of a bare language: (language, replacement), by\n/// language.`,
      "LANGUAGE_ALIASES",
      "(&str, &str)",
      pairs(alias.languages),
    ),
    table(`/// \`scriptAlias\`: (script, replacement).`, "SCRIPT_ALIASES", "(&str, &str)", pairs(alias.scripts)),
    table(
      `/// \`territoryAlias\` with one replacement: (region, replacement), by region.`,
      "TERRITORY_ALIASES",
      "(&str, &str)",
      pairs(alias.territories),
    ),
    table(
      `/// \`territoryAlias\` with several replacements, the first the default:\n/// (region, replacements), by region.`,
      "COMPLEX_TERRITORY_ALIASES",
      "(&str, &[&str])",
      [...alias.complexTerritories].sort(([a], [b]) => compare(a, b)).map(([a, b]) => `(${quote(a)}, ${list(b)})`),
    ),
    table(`/// \`variantAlias\`: (variant, replacement).`, "VARIANT_ALIASES", "(&str, &str)", pairs(alias.variants)),
    table(
      `/// \`parentLocales\` (supplementalData.xml) without the root rule: (parent,\n/// children).`,
      "PARENT_LOCALES",
      "(&str, &[&str])",
      parents.map(([parent, children]) => `(${quote(parent)}, ${list(children)})`),
    ),
    table(
      `/// Likely script and region of a language (\`<likelySubtag from="xx" …>\`):\n/// (language, script, region), by language.`,
      "LIKELY_SUBTAGS",
      "(&str, &str, &str)",
      likely.own.map((row) => `(${row.map(quote).join(", ")})`),
    ),
    table(
      `/// Regions in which a language is written in another script than its own\n/// (\`<likelySubtag from="xx_RR" …>\`): (language, region, script).`,
      "REGIONAL_SCRIPTS",
      "(&str, &str, &str)",
      likely.regional.map((row) => `(${row.map(quote).join(", ")})`),
    ),
    table(
      `/// Likely region of a language in a script (\`<likelySubtag from="xx_Ssss" …>\`):\n/// (language, script, region).`,
      "SCRIPT_REGIONS",
      "(&str, &str, &str)",
      likely.scriptRegions.map((row) => `(${row.map(quote).join(", ")})`),
    ),
  ].join("\n");
}

function rustfmt(source) {
  const result = spawnSync("rustfmt", ["--edition", "2021", "--emit", "stdout", "--quiet"], {
    cwd: ROOT,
    input: source,
    encoding: "utf8",
  });
  if (result.error || result.status !== 0) {
    throw new Error(`rustfmt failed: ${result.error?.message ?? result.stderr}`);
  }
  return result.stdout;
}

const [metadata, data, likely] = (await Promise.all(CLDR_FILES.map(cldrFile))).map(withoutComments);

if (EDGE_DOCUMENTED.length !== EDGE_COUNT) {
  throw new Error(`${EDGE_DOCUMENTED.length} Edge languages, documented are ${EDGE_COUNT}`);
}
const alias = aliases(metadata);
const edge = EDGE_DOCUMENTED.map(([, tag]) => tag).sort(compare);
// The languages of the shipped locales after canonicalization (`quz` is
// `qu`), and `no`, the CLDR parent of nb and nn.
const languages = new Set(["no"]);
for (const tag of edge) {
  const language = languageIdentifier(tag).language;
  const replaced = alias.languages.get(language);
  languages.add(replaced ? languageIdentifier(replaced).language : language);
}
const text = rustfmt(
  rust({ edge, alias, parents: parentLocales(data), likely: likelySubtags(likely, languages) }),
);

if (CHECK) {
  let current = "";
  try {
    current = readFileSync(OUTPUT, "utf8");
  } catch {
    // A missing file diverges.
  }
  if (current !== text) {
    console.error(`${OUTPUT} is out of date; run node tools/locale/export-cldr-locale-data.mjs`);
    process.exit(1);
  }
  console.log("app_locale/data.rs is up to date");
} else {
  writeFileSync(OUTPUT, text);
  console.log(`wrote ${OUTPUT}`);
}
