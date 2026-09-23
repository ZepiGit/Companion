import { expect, test } from "./live-suite.fixture.js";
import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";

const uiRoot = join(process.cwd(), "ui");
const mockPath = join(process.cwd(), "tools", "preview", "mock-bootstrap.js");
const fixturesPath = join(process.cwd(), "tools", "preview", "fixtures.js");

const NATIVE_ONLY_EVENTS = Object.freeze({
  "app-storage-changed": "Emitted by native SQLite storage synchronization; browser storage behavior is covered through invoke cases.",
  "augment-picks": "Emitted once from the native LCU end-of-game block; the Rust parser covers both recorded Arena and Mayhem shapes.",
  "global-key": "Emitted by the native global keyboard hook; browser input must not simulate OS-wide input.",
  locale: "Emitted from LCU region-locale discovery; browser metadata responses are local fixtures.",
  "match-history": "Emitted by native match-history synchronization; browser profile fallback is tested separately.",
  "mayhem-tiers": "Native background refresh; browser commands supply deterministic tier payloads.",
  "move-mode": "Emitted by native Win32 overlay movement; the worker preview must not move real windows.",
  "overlay-hint": "Emitted by native fullscreen detection; browser tests cover the resulting modal directly.",
  summoner: "Emitted after native account detection; the worker preview must not access a real account.",
});

function literals(source, callee) {
  const pattern = new RegExp(`\\b${callee}\\(\\s*[\\\"']([^\\\"']+)[\\\"']`, "g");
  return [...source.matchAll(pattern)].map((match) => match[1]);
}

async function shippedJavaScript() {
  const files = (await readdir(uiRoot)).filter((name) => name.endsWith(".js"));
  return Promise.all(files.map(async (name) => ({ name, source: await readFile(join(uiRoot, name), "utf8") })));
}

test("every shipped invoke has an explicit preview responder", async () => {
  const files = await shippedJavaScript();
  const invoked = [...new Set(files.flatMap(({ source }) => literals(source, "invoke")))].sort();
  const mock = await readFile(mockPath, "utf8");
  const handled = [...new Set([...mock.matchAll(/case\s+[\"']([^\"']+)[\"']/g)].map((match) => match[1]))].sort();

  expect(invoked.length).toBeGreaterThan(30);
  expect(invoked.filter((command) => !handled.includes(command)), "unhandled shipped invokes").toEqual([]);
});

test("every listened event is emitted by a fixture or documented native-only", async () => {
  const files = await shippedJavaScript();
  const listened = [...new Set(files.flatMap(({ source }) => literals(source, "listen")))].sort();
  const fixtures = await readFile(fixturesPath, "utf8");
  const emitted = [...new Set([...fixtures.matchAll(/\[\s*[\"']([^\"']+)[\"']\s*,/g)].map((match) => match[1]))];
  const covered = new Set([...emitted, ...Object.keys(NATIVE_ONLY_EVENTS)]);

  expect(listened.filter((event) => !covered.has(event)), "unclassified listened events").toEqual([]);
  expect(Object.values(NATIVE_ONLY_EVENTS).every((reason) => reason.length >= 30)).toBe(true);
});
