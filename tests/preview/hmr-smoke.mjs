import { spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { cp, mkdtemp, readFile, realpath, rm, symlink, writeFile } from "node:fs/promises";
import { createServer as createNetServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { chromium } from "@playwright/test";

const repoRoot = resolve(import.meta.dirname, "..", "..");
const sourceUi = join(repoRoot, "ui");
const viteCli = join(repoRoot, "node_modules", "vite", "bin", "vite.js");
const viteConfig = join(repoRoot, "vite.config.mjs");
const watchedFiles = ["style.css", "index.html", "main.js"];
const HMR_TIMEOUT_MS = 5_000;

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function digest(content) {
  return createHash("sha256").update(content).digest("hex");
}

async function reservePort() {
  const server = createNetServer();
  await new Promise((resolveListen, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolveListen);
  });
  const address = server.address();
  const port = typeof address === "object" && address ? address.port : 0;
  await new Promise((resolveClose, reject) => server.close((error) => error ? reject(error) : resolveClose()));
  assert(port > 0, "Failed to reserve a unique HMR port");
  return port;
}

async function waitForServer(url, process, logs) {
  const deadline = Date.now() + 20_000;
  while (Date.now() < deadline) {
    if (process.exitCode !== null) throw new Error(`Vite exited before readiness (${process.exitCode})\n${logs.join("")}`);
    try {
      const response = await fetch(url);
      if (response.ok) return;
    } catch {}
    await new Promise((resolveWait) => setTimeout(resolveWait, 100));
  }
  throw new Error(`Vite did not become ready at ${url}\n${logs.join("")}`);
}

async function waitFor(page, predicate, label, argument) {
  const started = performance.now();
  try {
    await page.waitForFunction(predicate, argument, { timeout: HMR_TIMEOUT_MS });
  } catch (error) {
    const diagnostics = await page.evaluate(async () => ({
      bodyProof: getComputedStyle(document.body).getPropertyValue("--hmr-proof"),
      links: [...document.querySelectorAll('link[rel="stylesheet"]')].map((link) => ({ href: link.href, sheet: Boolean(link.sheet) })),
      fetchedTail: await fetch("/style.css", { cache: "no-store" }).then((response) => response.text()).then((text) => text.slice(-150)),
      loadCount: sessionStorage.getItem("hmr-load-count"),
      cssUpdates: window.__hmrCssUpdates,
    }));
    throw new Error(`${label} did not apply. Browser: ${JSON.stringify(diagnostics)}\nServer:\n${serverLogs.join("")}`, { cause: error });
  }
  const elapsed = Math.round(performance.now() - started);
  assert(elapsed <= HMR_TIMEOUT_MS, `${label} exceeded ${HMR_TIMEOUT_MS}ms (${elapsed}ms)`);
  return elapsed;
}

async function loadCount(page) {
  return Number(await page.evaluate(() => sessionStorage.getItem("hmr-load-count")));
}

// realpath ist PFLICHT, nicht Kosmetik: Auf dem GitHub-Runner heißt der
// Benutzer "runneradmin", also liefert TEMP den 8.3-Kurznamen
// C:\Users\RUNNER~1\AppData\Local\Temp. Vite prüft die angeforderte Datei
// gegen server.fs.allow; sobald Kurz- und Langform aufeinandertreffen, greift
// der Präfix-Vergleich nicht und der Dev-Server antwortet auf index.html mit
// 403 "outside of Vite serving allow list" — die Seite bleibt leer, der
// Preview-Runtime bootet nie, und der Smoke wartete bis 2026-09-01 stumm 30 s
// auf ein Badge, das nicht kommen konnte. Lokal fällt das nie auf: kurze
// Benutzernamen werden gar nicht erst verkürzt.
const tempRoot = await realpath(await mkdtemp(join(tmpdir(), "lolcompanion-hmr-")));
const tempUi = join(tempRoot, "ui");
const sourceContents = new Map();
const sourceDigests = new Map();
const timings = [];
const serverLogs = [];
const runtimeFailures = [];
let viteProcess;
let browser;

try {
  for (const file of watchedFiles) {
    const content = await readFile(join(sourceUi, file), "utf8");
    sourceContents.set(file, content);
    sourceDigests.set(file, digest(content));
  }
  await cp(sourceUi, tempUi, { recursive: true });
  await cp(viteConfig, join(tempRoot, "vite.config.mjs"));
  await cp(join(repoRoot, "tools", "preview"), join(tempRoot, "tools", "preview"), { recursive: true });
  await symlink(join(repoRoot, "node_modules"), join(tempRoot, "node_modules"), "junction");
  const port = await reservePort();
  const baseURL = `http://127.0.0.1:${port}`;

  viteProcess = spawn(process.execPath, [viteCli, "--config", viteConfig, "--host", "127.0.0.1", "--port", String(port), "--strictPort"], {
    cwd: repoRoot,
    env: { ...process.env, VITE_PORT: String(port), VITE_UI_ROOT: tempUi, VITE_USE_POLLING: "1", FORCE_COLOR: "0" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  viteProcess.stdout.on("data", (chunk) => serverLogs.push(chunk.toString()));
  viteProcess.stderr.on("data", (chunk) => serverLogs.push(chunk.toString()));
  await waitForServer(`${baseURL}/dev-preview.html`, viteProcess, serverLogs);

  browser = await chromium.launch();
  const page = await browser.newPage();
  await page.addInitScript(() => {
    const count = Number(sessionStorage.getItem("hmr-load-count") || "0") + 1;
    sessionStorage.setItem("hmr-load-count", String(count));
    const OriginalWebSocket = window.WebSocket;
    window.__hmrCssUpdates = [];
    window.WebSocket = class extends OriginalWebSocket {
      constructor(...args) {
        super(...args);
        this.addEventListener("message", (event) => {
          try {
            const message = JSON.parse(String(event.data));
            const paths = message.type === "update"
              ? message.updates.filter((update) => update.type === "css-update").map((update) => update.path)
              : [];
            window.__hmrCssUpdates.push(...paths);
          } catch {}
        });
      }
    };
  });
  page.on("console", (message) => {
    if (message.type() === "error") runtimeFailures.push(`console.error: ${message.text()}`);
  });
  page.on("pageerror", (error) => runtimeFailures.push(`pageerror: ${error.message}`));
  page.on("requestfailed", (request) => runtimeFailures.push(`requestfailed: ${request.url()} (${request.failure()?.errorText || "unknown"})`));
  page.on("response", (response) => {
    if (response.status() >= 400) runtimeFailures.push(`http ${response.status()}: ${response.url()}`);
  });

  await page.goto(`${baseURL}/?preview=dashboard`, { waitUntil: "networkidle" });
  // Einzige Wartestelle des Smokes OHNE Diagnose — und ausgerechnet die erste,
  // also die, die auf einem fremden Runner zuerst umfällt. Bisher meldete ein
  // CI-Fehlschlag nur „waiting for locator('#dev-preview-badge')" und ließ
  // offen, ob /dev/preview-runtime.js 404te, ob fixtures.js/mock-bootstrap.js
  // beim Parsen warfen oder ob die Seite gar nicht bootete. Genau das machte
  // die Ausfälle seit 2026-08-25 unauswertbar. Der Badge stammt aus
  // mock-bootstrap.js, das Vite als konkatenierte Route ausliefert.
  try {
    await page.locator("#dev-preview-badge").waitFor();
  } catch (error) {
    const diagnostics = await page.evaluate(async () => {
      let runtime;
      try {
        const response = await fetch("/dev/preview-runtime.js", { cache: "no-store" });
        const body = await response.text();
        runtime = { status: response.status, bytes: body.length, head: body.slice(0, 160) };
      } catch (fetchError) {
        runtime = { fetchError: String(fetchError) };
      }
      return {
        readyState: document.readyState,
        runtimeScriptTag: Boolean(document.querySelector('script[src="/dev/preview-runtime.js"]')),
        fixtureCatalog: typeof window.__LOLCOMPANION_PREVIEW_FIXTURES__,
        tauriShim: Boolean(window.__TAURI_INTERNALS__ || window.__TAURI__),
        previewScenario: document.documentElement.dataset.preview ?? null,
        bodyChildren: document.body ? document.body.children.length : -1,
        runtime,
      };
    }).catch((probeError) => ({ probeFailed: String(probeError) }));
    throw new Error(
      `Preview-Runtime hat kein #dev-preview-badge gerendert.\nBrowser: ${JSON.stringify(diagnostics)}\n`
      + `Runtime-Fehler:\n${runtimeFailures.join("\n") || "(keine)"}\nServer:\n${serverLogs.join("")}`,
      { cause: error },
    );
  }
  assert((await page.locator('link[rel="stylesheet"]').evaluateAll((links) => links.map((link) => link.href))).some((href) => href.includes("/style.css")), "style.css is not loaded in the page");
  assert(await loadCount(page) === 1, "Initial document load count was not one");
  await page.evaluate(() => { window.__hmrSentinel = "survives-css"; });
  const cssProof = randomUUID();

  const cssPath = join(tempUi, "style.css");
  await new Promise((resolveWait) => setTimeout(resolveWait, 1_100));
  await writeFile(cssPath, `${sourceContents.get("style.css")}\nhtml body { --hmr-proof: \"${cssProof}\"; }\n`);
  timings.push(["CSS update", await waitFor(page, () => window.__hmrCssUpdates.filter((path) => path.includes("style.css")).length >= 1, "CSS HMR")]);
  assert(await page.evaluate(() => window.__hmrSentinel) === "survives-css", "CSS update reloaded the document instead of applying HMR");
  assert(await loadCount(page) === 1, "CSS update unexpectedly reloaded the document");
  await writeFile(cssPath, sourceContents.get("style.css"));
  timings.push(["CSS restore", await waitFor(page, () => window.__hmrCssUpdates.filter((path) => path.includes("style.css")).length >= 2, "CSS restoration")]);

  const htmlPath = join(tempUi, "index.html");
  const htmlProof = sourceContents.get("index.html").replace("<title>LoL Companion</title>", "<title>LoL Companion HMR HTML</title>");
  assert(htmlProof !== sourceContents.get("index.html"), "HTML proof marker could not be inserted");
  const htmlLoadsBefore = await loadCount(page);
  await writeFile(htmlPath, htmlProof);
  timings.push(["HTML reload", await waitFor(page, () => document.title === "LoL Companion HMR HTML", "HTML reload")]);
  assert(await loadCount(page) > htmlLoadsBefore, "HTML update did not reload the document");
  await writeFile(htmlPath, sourceContents.get("index.html"));
  timings.push(["HTML restore", await waitFor(page, () => document.title === "LoL Companion", "HTML restoration")]);

  const jsPath = join(tempUi, "main.js");
  const jsLoadsBefore = await loadCount(page);
  await writeFile(jsPath, `${sourceContents.get("main.js")}\ndocument.documentElement.dataset.hmrJsProof = "updated";\n`);
  timings.push(["JavaScript reload", await waitFor(page, () => document.documentElement.dataset.hmrJsProof === "updated", "JavaScript reload")]);
  assert(await loadCount(page) > jsLoadsBefore, "JavaScript update did not reload the document");
  await writeFile(jsPath, sourceContents.get("main.js"));
  timings.push(["JavaScript restore", await waitFor(page, () => !document.documentElement.dataset.hmrJsProof, "JavaScript restoration")]);

  for (const file of watchedFiles) {
    assert(await readFile(join(tempUi, file), "utf8") === sourceContents.get(file), `${file} was not restored in the temporary root`);
    assert(digest(await readFile(join(sourceUi, file), "utf8")) === sourceDigests.get(file), `${file} changed in the repository source root`);
  }
  assert(runtimeFailures.length === 0, `Runtime failures during HMR smoke:\n${runtimeFailures.join("\n")}`);

  console.log(`HMR smoke passed on isolated port ${port}.`);
  for (const [label, elapsed] of timings) console.log(`- ${label}: ${elapsed}ms`);
  console.log("- Repository sources unchanged; temporary sources restored.");
} finally {
  if (browser) await browser.close();
  if (viteProcess && viteProcess.exitCode === null) {
    viteProcess.kill();
    await Promise.race([
      new Promise((resolveExit) => viteProcess.once("exit", resolveExit)),
      new Promise((resolveWait) => setTimeout(resolveWait, 5_000)),
    ]);
  }
  await rm(tempRoot, { recursive: true, force: true });
}
