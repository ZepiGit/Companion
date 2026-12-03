#!/usr/bin/env node
// Builds the single-file standalone page from the Dioxus web build.
//
// The pre-cutover generator inlined ui/**. After the cutover the app is a WASM
// bundle: the page carries the build's shell, the wasm-bindgen glue with its
// snippet modules, the wasm itself as base64, the shell's local files as data
// URIs, and two preview-oracle data sets, so the file opens from `file://`
// without a server (the oracle of ticket 64).
//
//   node scripts/build-standalone.mjs           build once
//   node scripts/build-standalone.mjs --check   exit 1 when the file is stale
//
// The page carries a hash of all inputs (`data-source-hash` on <html>), so
// staleness is checked instead of guessed. Sources: dist-next/ (npm run
// next:build), tools/standalone/{backend,asset-shim}.js, the preview oracle
// and fixtures the preview server plays in, and this script.

import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = resolve(repo, process.env.NEXT_DIST_DIR || "dist-next");
const outFile = join(repo, "lolcompanion_app.html");

if (!existsSync(join(dist, "index.html"))) {
  console.error(`build-standalone: no ${join(dist, "index.html")} — run npm run next:build first`);
  process.exit(1);
}

const read = (path) => readFileSync(path, "utf8");
const readBin = (path) => readFileSync(path);

// The preview data the page boots with: the exported runtime oracle (static
// meta, jungle routes, the scenario event lists) and the fixture catalog the
// preview server itself uses (profile, history, collection).
const RUNTIME_FILE = join(repo, "crates/companion-core/tests/fixtures/preview-runtime.json");
const ITEMS_FILE = join(repo, "crates/companion-core/tests/fixtures/item-db-preview-16.18.1.json");
const FIXTURES_FILE = join(repo, "tools/preview/fixtures.js");
const BACKEND_FILE = join(repo, "tools/standalone/backend.js");
const SHIM_FILE = join(repo, "tools/standalone/asset-shim.js");
const ASSETS_DIR = join(repo, "crates/companion-app/assets");

const MIME = {
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".ico": "image/x-icon",
  ".ttf": "font/ttf",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
};

const CLOSE = "</" + "script>";
// A literal "</script" inside a script body would close the tag early.
const escapeScript = (code) => code.split("</" + "script").join("<\\/" + "script");
const tag = (code, attrs = "") => "<script" + (attrs ? " " + attrs : "") + ">\n" + escapeScript(code) + "\n" + CLOSE;

// The name a file has in the hash and in the sort order: repo-relative with
// "/", so one checkout gives the same answer from Windows and from WSL.
const portable = (path) => relative(repo, path).split(sep).join("/");

// Every file below a directory, for the inventory and the assets. Sorted by the
// portable spelling: "\" and "/" order differently against other characters,
// so the native paths would sort differently per platform.
function walkFiles(root) {
  const out = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else out.push(path);
    }
  };
  walk(root);
  return out
    .map((path) => [portable(path), path])
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([, path]) => path);
}

function assetInventory() {
  return walkFiles(ASSETS_DIR).filter((path) => !path.endsWith(".css") && !path.endsWith(".md"));
}

function distInventory() {
  return walkFiles(dist);
}

function sourceInventory() {
  return [
    ...distInventory(),
    ...assetInventory(),
    RUNTIME_FILE,
    ITEMS_FILE,
    FIXTURES_FILE,
    BACKEND_FILE,
    SHIM_FILE,
    fileURLToPath(import.meta.url),
  ];
}

function sourceHash() {
  const hash = createHash("sha256");
  for (const path of sourceInventory()) {
    // NUL ends the name (no path holds one) and the length bounds the bytes,
    // so no name or content can run into the next file's.
    const bytes = readBin(path);
    hash.update(`${portable(path)}\0${bytes.length}\0`);
    hash.update(bytes);
  }
  return hash.digest("hex").slice(0, 16);
}

// Every local file of the shell as a data URI. The UI builds some of the paths
// at runtime, so the page maps them in a shim (tools/standalone/asset-shim.js).
function assetUris() {
  const map = {};
  for (const path of assetInventory()) {
    const mime = MIME[path.slice(path.lastIndexOf("."))] || "application/octet-stream";
    // assets/ranks/gold.svg, the spelling the app's img and CSS use.
    map["assets/" + relative(ASSETS_DIR, path).split(sep).join("/")] =
      "data:" + mime + ";base64," + readBin(path).toString("base64");
  }
  return map;
}

// ---- the wasm build ------------------------------------------------------

// dx emits the entry module with relative imports into wasm/snippets/. An
// inline module script on file:// cannot fetch relatives, so every imported
// module is inlined here: each one gets its own closure (the snippets declare
// the same helper names), exports are lifted to what the entry imports.
function bundleGlue(wasmDir) {
  const entry = join(wasmDir, "lol-companion.js");
  if (!existsSync(entry)) {
    throw new Error(`build-standalone: ${relative(repo, entry)} missing — run npm run next:build first`);
  }
  const source = read(entry);
  const importRe = /^import\s+(?:\*\s+as\s+(\w+)|\{([^}]*)\})\s+from\s+(["'])([^"']+)\3;?\s*$/gm;
  const modules = new Map();
  for (const match of source.matchAll(importRe)) {
    const [, namespace, named, , specifier] = match;
    const path = resolve(dirname(entry), specifier);
    if (!existsSync(path)) {
      throw new Error(`build-standalone: import ${specifier} of the wasm glue is missing (dx output changed?)`);
    }
    const module = modules.get(path) || { bindings: new Set(), namespaces: new Set() };
    if (namespace) module.namespaces.add(namespace);
    for (const binding of (named || "").split(",").map((part) => part.trim()).filter(Boolean)) {
      module.bindings.add(binding.split(/\s+as\s+/).pop());
    }
    modules.set(path, module);
  }

  // The module declarations come first: the entry binds its imports at the
  // top (and names the snippet namespace inside `__wbg_get_imports`), so a
  // binding declared after the body would sit in its temporal dead zone.
  const modulesCode = [];
  const glueCode = source.replace(importRe, "");
  let index = 0;
  for (const [path, module] of modules) {
    index += 1;
    const name = `__standaloneModule${index}`;
    // ESM exports do not survive inside a classic body: named declarations
    // lose the keyword, an export list is dropped wherever it sits (the
    // dioxus snippets keep theirs at the end of one long line).
    // Every export of the module, not just the entry's named imports: the
    // wasm import map hands the whole module in as its namespace, so the
    // object must carry exports the entry never names. One read feeds both.
    const moduleSource = read(path);
    const body = moduleSource
      .replace(/^\s*export\s+(?:async\s+)?(function|class|const|let|var)\s+/gm, "$1 ")
      .replace(/export\s*\{[^}]*\}\s*;?/g, "");
    const exports = new Set(module.bindings);
    for (const match of moduleSource.matchAll(/export\s+(?:async\s+)?(?:function|class|const|let|var)\s+([A-Za-z_$][\w$]*)/g)) {
      exports.add(match[1]);
    }
    // The module's own export lists — the entry's (outer `source`) name
    // different bindings and would leave module declarations out.
    for (const list of moduleSource.matchAll(/export\s*\{([^}]*)\}/g)) {
      for (const entry of list[1].split(",").map((part) => part.trim()).filter(Boolean)) {
        exports.add(entry.split(/\s+as\s+/).shift());
      }
    }
    const values = [...exports].join(", ");
    modulesCode.push(
      `const ${name} = (() => {\n${body}\nreturn { ${values} };\n})();`,
      ...(module.bindings.size ? [`const { ${[...module.bindings].join(", ")} } = ${name};`] : []),
      ...(module.namespaces.size ? [...module.namespaces].map((ns) => `const ${ns} = ${name};`) : []),
    );
  }

  // The entry loads its wasm by URL; the standalone has the bytes in the page.
  const initRe = /__wbg_init\(\{module_or_path: "([^"]+)"\}\)/;
  const init = glueCode.match(initRe);
  if (!init) {
    throw new Error("build-standalone: the glue's wasm load call is missing (dx output changed?)");
  }
  const patchedGlue = glueCode.replace(initRe, "__wbg_init({module_or_path: window.__STANDALONE_WASM_RESPONSE__()})");
  return { code: [...modulesCode, patchedGlue].join("\n"), wasmPath: resolve(dist, init[1].replace(/^\//, "")) };
}

// ---- assembling the page -------------------------------------------------

function build() {
  const hash = sourceHash();
  const { code: glue, wasmPath } = bundleGlue(join(dist, "wasm"));
  if (!existsSync(wasmPath)) {
    throw new Error(`build-standalone: ${relative(repo, wasmPath)} missing`);
  }
  const wasmBuffer = readBin(wasmPath);
  const wasmBase64 = wasmBuffer.toString("base64");

  const index = read(join(dist, "index.html"));
  const htmlOpen = index.match(/<html[^>]*>/)?.[0];
  const head = index.match(/<head>([\s\S]*?)<\/head>/)?.[1];
  const body = index.match(/<body>([\s\S]*?)<\/body>/)?.[1];
  if (!htmlOpen || head == null || body == null) {
    throw new Error("build-standalone: dist-next/index.html is not the dx shape");
  }
  const loaderRe = /<script[^>]*src="[^"]*lol-companion\.js"[^>]*>\s*<\/script>/;
  if (!loaderRe.test(body) && !loaderRe.test(head)) {
    throw new Error("build-standalone: no wasm loader in the dx index");
  }
  const cleanedHead = head.replace(loaderRe, "");
  const cleanedBody = body.replace(loaderRe, "");
  const rootTag = htmlOpen.replace(
    /<html/,
    `<html data-standalone="app" data-source-hash="${hash}"`,
  );

  const runtime = JSON.parse(read(RUNTIME_FILE));
  const items = JSON.parse(read(ITEMS_FILE));
  const assets = JSON.stringify(assetUris());
  const fixtures = read(FIXTURES_FILE);
  const shim = read(SHIM_FILE);
  const backend = read(BACKEND_FILE);

  const scripts = [
    // The wasm bytes as base64: a script body of plain text, never executed.
    `<${"script"} type="text/plain" id="standalone-wasm">${wasmBase64}</${"script"}>`,
    // The asset map and the loader the glue calls instead of fetching.
    tag(
      `window.__STANDALONE_ASSETS__ = ${assets};\n` +
      `window.__STANDALONE_WASM_RESPONSE__ = function () {\n` +
      `  const base64 = document.getElementById("standalone-wasm").textContent.trim();\n` +
      `  const binary = atob(base64);\n` +
      `  const bytes = new Uint8Array(binary.length);\n` +
      `  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);\n` +
      `  return new Response(bytes, { headers: { "Content-Type": "application/wasm" } });\n` +
      `};`,
    ),
    tag(`window.__STANDALONE_RUNTIME__ = ${JSON.stringify(runtime).split("</").join("<\\/")};`),
    tag(`window.__STANDALONE_ITEMS__ = ${JSON.stringify(items).split("</").join("<\\/")};`),
    // The preview fixture catalog (profile, history, collection) the mock uses.
    tag(fixtures),
    tag(shim),
    tag(backend),
    // The app itself: an inline module, so no relative import survives.
    tag(glue, 'type="module"'),
  ].join("\n");

  const banner =
    "<!-- Generiert von scripts/build-standalone.mjs aus dist-next/ + tools/standalone/ —\n" +
    "     nicht von Hand editieren. Entry: app | Quell-Hash: " + hash + "\n" +
    "     Neu bauen: npm run standalone -->";

  return {
    hash,
    html: [
      "<!DOCTYPE html>",
      banner,
      rootTag,
      "<head>" + cleanedHead + "</head>",
      "<body>" + cleanedBody + scripts + "</body>",
      "</html>",
      "",
    ].join("\n"),
    wasmBytes: wasmBuffer.length,
  };
}

function check() {
  const hash = sourceHash();
  if (!existsSync(outFile)) {
    console.error(`standalone missing: ${relative(repo, outFile)} (npm run standalone)`);
    return 1;
  }
  const head = read(outFile).slice(0, 1200);
  if (!head.includes(`data-source-hash="${hash}"`)) {
    console.error(`standalone is stale (hash ${hash}): npm run standalone`);
    return 1;
  }
  console.log(`standalone is current (hash ${hash}).`);
  return 0;
}

if (process.argv.includes("--check")) {
  process.exit(check());
}

const built = build();
writeFileSync(outFile, built.html, "utf8");
console.log(JSON.stringify({
  file: relative(repo, outFile),
  hash: built.hash,
  bytes: Buffer.byteLength(built.html),
  wasmBytes: built.wasmBytes,
}, null, 2));
