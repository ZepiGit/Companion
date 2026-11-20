// Lists every old overlay test case, mechanically, and checks that
// docs/OVERLAY_TESTS.md maps each one exactly once.
//
//   node tools/oracle/overlay-test-inventory.mjs           print the inventory and its count
//   node tools/oracle/overlay-test-inventory.mjs --check   compare with docs/OVERLAY_TESTS.md, exit 1 on drift
//
// The inventory is what the test runners themselves report, not a reading of
// the sources: Playwright lists its cases (`--list`, nothing is run and no
// server starts), node:test runs the three integration files and reports every
// case it ran. Loops and describe blocks therefore count as the runners count
// them.
//
// Scope: every case of the overlay specs below. Mixed specs contribute only
// cases that open `overlay.html` or `loadscreen.html` (own body or a named
// module constant). The shared axe scan is split to those two routes; cases
// that also boot the main window, and source-contract cases, stay out.

import { existsSync, readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const DOC = join(ROOT, "docs", "OVERLAY_TESTS.md");

const WHOLE_SPECS = [
  "overlay-w2.spec.js",
  "jungle-route.spec.js",
  "minimap-timers.spec.js",
  "jungle-pulse.spec.js",
  "overlay-control.spec.js",
];
const MIXED_SPECS = [
  "preview.spec.js",
  "responsive.spec.js",
  "augment-source.spec.js",
  "runtime-contract.spec.js",
  "interaction-contract.spec.js",
];
const NODE_FILES = [
  "overlay-w2-integration.test.mjs",
  "overlay-w3-integration.test.mjs",
  "overlay-w2-contracts.test.mjs",
];
const OVERLAY_PAGE = /\b(?:overlay|loadscreen)\.html\b/;
// These two do not open a page. They still pin the payloads and commands the
// overlay consumes, so a missing title fails the check instead of dropping them.
const OVERLAY_CONTRACTS = {
  "runtime-contract.spec.js": [
    "all catalog live/loading fixtures and standalone payloads retain the complete producer shape",
    "browser and standalone execute the same relic, route and idle selection contracts",
  ],
};

function run(command, args) {
  const result = spawnSync(command, args, { cwd: ROOT, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 });
  if (result.error) throw result.error;
  return result;
}

// Playwright's own list of the cases, with the titles of their describe blocks.
function playwrightCases() {
  const files = [...WHOLE_SPECS, ...MIXED_SPECS].map((name) => `tests/preview/${name}`);
  const npx = process.platform === "win32" ? "npx.cmd" : "npx";
  const result = run(npx, ["playwright", "test", "--list", "--reporter=json", ...files]);
  if (result.status !== 0) {
    throw new Error(`playwright --list failed (${result.status}):\n${result.stderr}`);
  }
  const report = JSON.parse(result.stdout);
  const cases = [];
  const walk = (suite, path) => {
    for (const spec of suite.specs || []) {
      for (const _entry of spec.tests || [spec]) {
        cases.push({ file: spec.file, line: spec.line, title: [...path, spec.title].join(" › ") });
      }
    }
    for (const child of suite.suites || []) {
      // The file suite carries the file name as its title; describe blocks
      // carry their own.
      const title = child.title && !child.title.endsWith(".js") ? [...path, child.title] : path;
      walk(child, title);
    }
  };
  for (const suite of report.suites) walk(suite, []);
  return cases;
}

// A top-level statement starts in column 0 with anything but a closing bracket.
const statementStart = (line) => /^[^\s})\]]/.test(line);

// Module-level `const NAME = …` declarations of a spec, by name: from the
// declaration to the next top-level statement.
function moduleConstants(source) {
  const constants = new Map();
  const text = source.split("\n");
  text.forEach((line, index) => {
    const match = /^const\s+([A-Za-z_$][\w$]*)\s*=/.exec(line);
    if (!match) return;
    let end = index + 1;
    while (end < text.length && !statementStart(text[end])) end++;
    constants.set(match[1], text.slice(index, end).join("\n"));
  });
  return constants;
}

// The source of the `test(…)` call that starts on `line` (1-based): up to the
// first later line at the same indentation that closes it.
function caseBody(text, line) {
  const start = line - 1;
  const indent = /^\s*/.exec(text[start])[0].length;
  let end = start + 1;
  while (end < text.length) {
    const own = /^\s*/.exec(text[end])[0].length;
    if (own === indent && /^\s*[})]/.test(text[end])) break;
    end++;
  }
  return text.slice(start, end + 1).join("\n");
}

// Whether the Playwright case at `line` opens an overlay page, and nothing else.
// A body that also names a main-window route (`/?preview=`) is a main-window
// case that happens to visit an overlay page; it is not an overlay case.
function opensOverlayPage(source, line) {
  const body = caseBody(source.split("\n"), line);
  const named = [...moduleConstants(source)].filter(([name]) => new RegExp(`\\b${name.replace(/\$/g, "\\$")}\\b`).test(body));
  const scope = [body, ...named.map(([, declaration]) => declaration)].join("\n");
  return OVERLAY_PAGE.test(scope) && !/\b\/\?preview=/.test(scope);
}

const decode = (text) => text
  .replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");

// node:test runs each file and reports every case it ran.
function nodeCases(name) {
  const result = run(process.execPath, ["--test", "--test-reporter=junit", `ui/tests/${name}`]);
  const names = [...result.stdout.matchAll(/<testcase name="([^"]*)"/g)].map((match) => decode(match[1]));
  if (result.status !== 0 || names.length === 0) {
    throw new Error(`node --test ui/tests/${name} failed (${result.status}):\n${result.stderr}`);
  }
  return names.map((title) => ({ file: `ui/tests/${name}`, title }));
}

function inventory() {
  const cases = [];
  const listed = playwrightCases();
  for (const name of [...WHOLE_SPECS, ...MIXED_SPECS]) {
    const ofFile = listed.filter((entry) => entry.file === name);
    if (ofFile.length === 0) throw new Error(`playwright listed no case of ${name}`);
    const source = readFileSync(join(ROOT, "tests", "preview", name), "utf8");
    for (const entry of ofFile) {
      const contracted = (OVERLAY_CONTRACTS[name] ?? []).includes(entry.title);
      if (MIXED_SPECS.includes(name) && !opensOverlayPage(source, entry.line) && !contracted) continue;
      cases.push({ file: `tests/preview/${name}`, title: entry.title });
    }
  }
  for (const name of NODE_FILES) cases.push(...nodeCases(name));
  return cases;
}

// The table rows of the document: `| file | title | new test | … |`.
function documentRows() {
  const rows = [];
  for (const line of readFileSync(DOC, "utf8").split("\n")) {
    if (!line.startsWith("| `")) continue;
    // `\|` inside a cell is an escaped pipe of the title.
    const cells = line.slice(1, -1).split(/(?<!\\)\|/).map((cell) => cell.trim().replace(/\\\|/g, "|"));
    rows.push(cells);
  }
  return rows;
}

const key = ({ file, title }) => `${file}\u0000${title}`;
const unquote = (cell) => cell.replace(/^`|`$/g, "");

const cases = inventory();
if (!process.argv.includes("--check")) {
  for (const entry of cases) console.log(`${entry.file}\t${entry.title}`);
  console.log(`${cases.length} old overlay test cases`);
  process.exit(0);
}

const failures = [];
const rows = documentRows();
const expected = new Map();
for (const entry of cases) expected.set(key(entry), (expected.get(key(entry)) || 0) + 1);
const seen = new Map();
rows.forEach((cells, index) => {
  if (cells.length < 3 || cells.some((cell) => cell.length === 0)) {
    failures.push(`row ${index + 1} has an empty cell: ${cells.join(" | ")}`);
    return;
  }
  const entry = { file: unquote(cells[0]), title: cells[1] };
  seen.set(key(entry), (seen.get(key(entry)) || 0) + 1);
});
for (const [entry, count] of expected) {
  const found = seen.get(entry) || 0;
  if (found !== count) failures.push(`${entry.replace("\u0000", " :: ")} has ${found} row(s), the runners report ${count}`);
}
for (const [entry] of seen) {
  if (!expected.has(entry)) failures.push(`${entry.replace("\u0000", " :: ")} is no old overlay test case`);
}
// Every new test the table names exists: a Rust test function
// (`file.rs::module::name`, the last part a `fn`, the others names in the
// same file) or a Playwright case (`file.spec.js` › „title“).
const sources = new Map();
const source = (path) => {
  if (!sources.has(path)) {
    const full = join(ROOT, path);
    sources.set(path, existsSync(full) ? readFileSync(full, "utf8") : null);
  }
  return sources.get(path);
};
for (const cells of rows) {
  const cell = cells[2] || "";
  for (const [, path, parts] of cell.matchAll(/`((?:crates|tests)\/[\w./-]+\.rs)::([\w:]+)`/g)) {
    const text = source(path);
    const names = parts.split("::");
    const fn = names.pop();
    if (text === null) failures.push(`${path} does not exist`);
    else if (!new RegExp(`\\bfn ${fn}\\b`).test(text)) failures.push(`${path} has no fn ${fn}`);
    else for (const name of names) if (!new RegExp(`\\b${name}\\b`).test(text)) failures.push(`${path} has no ${name}`);
  }
  for (const [, path, title] of cell.matchAll(/`(tests\/preview\/[\w./-]+\.spec\.js)` › „([^“]+)“/g)) {
    const text = source(path);
    if (text === null) failures.push(`${path} does not exist`);
    else if (!text.includes(`"${title}"`)) failures.push(`${path} has no case "${title}"`);
  }
}
if (failures.length > 0) {
  console.error(`overlay-test-inventory --check failed:\n  ${failures.join("\n  ")}`);
  process.exit(1);
}
console.log(`overlay-test-inventory ok (${cases.length} old cases, ${rows.length} rows)`);
