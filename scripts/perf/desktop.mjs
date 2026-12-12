// Measures the shipped desktop exe end to end: start-up, network bytes,
// idle cost and tab-switch latency. Each run starts the exe as its own
// instance (COMPANION_DATA_DIR scopes the single-instance mutex and pipe), so
// a Companion that is already running is neither touched nor counted.
//
//   node scripts/perf/desktop.mjs --exe <path> --label <name>
//        [--runs 4] [--idle 30] [--cycles 5] [--ledger <file.jsonl>]
//
// Run 1 starts on an empty profile (cold: first start, onboarding, empty
// caches); runs 2..N reuse it (warm: the normal start). The overlay process
// is off (COMPANION_OVERLAY=off): it is measured on its own.
//
// What a record holds (all times in ms from the spawn of the exe):
//   cdp      the WebView2 browser answers (window and webview exist)
//   nav      the document's navigation start
//   fcp      first contentful paint
//   ready    the boot screen starts to fade (storage snapshot is in)
//   settled  the last network byte before 3 s of silence
//   net      bytes and connections per host, split boot / idle / interact
//   idle     CPU ms per second and private/working-set MB of the process
//            tree over --idle seconds
//   tabs     click -> panel active -> next frame, per tab, every cycle
//   shutdown WM_CLOSE until the process is gone
import { spawn, execFileSync } from "node:child_process";
import { appendFileSync, mkdirSync, mkdtempSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { chromium } from "@playwright/test";
import { startCountingProxy } from "./count-proxy.mjs";

const here = import.meta.dirname;
const args = Object.fromEntries(
  process.argv
    .slice(2)
    .reduce((pairs, arg, i, all) => (arg.startsWith("--") ? [...pairs, [arg.slice(2), all[i + 1]]] : pairs), []),
);
const exe = resolve(args.exe ?? "target/release/lol-companion.exe");
const label = args.label ?? "unlabelled";
const runs = Number(args.runs ?? 4);
const idleSeconds = Number(args.idle ?? 30);
const cycles = Number(args.cycles ?? 5);
const ledger = resolve(args.ledger ?? ".scratch/perf-hillclimb/ledger.jsonl");
const profile = args.profile ? resolve(args.profile) : mkdtempSync(join(tmpdir(), `companion-perf-${label}-`));
// Further WebView2 switches for an experiment, e.g. "--disable-gpu"; the
// record carries them, so the ledger says what ran.
const extraArgs = args["extra-args"] ?? "";
const TABS = ["recs", "builds", "profile", "settings", "live"];

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function procTree(pid) {
  const out = execFileSync(
    "pwsh",
    ["-NoProfile", "-NonInteractive", "-File", join(here, "proc-tree.ps1"), "-Root", String(pid)],
    { encoding: "utf8" },
  );
  const rows = JSON.parse(out.trim() || "[]");
  return Array.isArray(rows) ? rows : [rows];
}

async function waitForCdp(port, deadline) {
  while (Date.now() < deadline) {
    try {
      const answer = await fetch(`http://127.0.0.1:${port}/json/version`);
      if (answer.ok) return Date.now();
    } catch {}
    await sleep(10);
  }
  throw new Error("CDP endpoint never answered");
}

async function appPage(browser, deadline) {
  while (Date.now() < deadline) {
    for (const context of browser.contexts()) {
      const page = context.pages()[0];
      if (page) return page;
    }
    await sleep(10);
  }
  throw new Error("no page");
}

// Runs in the page: where the boot screen stands, plus the paint timings.
const PROBE = () => {
  const loader = document.getElementById("app-loading-screen");
  const root = document.querySelector(".companion-root");
  if (loader && !window.__perfObserver) {
    window.__perfObserver = new MutationObserver(() => {
      if (window.__perfReady === undefined && loader.classList.contains("fade-out")) {
        window.__perfReady = performance.now();
      }
    });
    window.__perfObserver.observe(loader, { attributes: true, attributeFilter: ["class"] });
  }
  const fcp = performance.getEntriesByName("first-contentful-paint")[0];
  return {
    origin: performance.timeOrigin,
    now: performance.now(),
    fcp: fcp ? fcp.startTime : null,
    readyAt: window.__perfReady ?? null,
    state: !root ? "none" : !loader ? "gone" : loader.classList.contains("fade-out") ? "fading" : "shown",
  };
};

const SWITCH = async (tab) => {
  const button = document.getElementById(`tab-${tab}-btn`);
  const panel = document.getElementById(`tab-${tab}`);
  const start = performance.now();
  button.click();
  await new Promise((done) => {
    if (panel.classList.contains("active")) return done();
    const observer = new MutationObserver(() => {
      if (panel.classList.contains("active")) {
        observer.disconnect();
        done();
      }
    });
    observer.observe(panel, { attributes: true, attributeFilter: ["class"] });
  });
  const dom = performance.now() - start;
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  return { dom, frame: performance.now() - start };
};

async function oneRun(proxy, run) {
  const cdpPort = 9400 + Math.floor(Math.random() * 500);
  proxy.reset();
  proxy.setPhase("boot");
  const proxyUrl = `http://127.0.0.1:${proxy.port}`;
  const env = {
    ...process.env,
    COMPANION_DATA_DIR: profile,
    COMPANION_OVERLAY: "off",
    HTTPS_PROXY: proxyUrl,
    HTTP_PROXY: proxyUrl,
    NO_PROXY: "127.0.0.1,localhost",
    // wry's own default arguments stay, so the measured webview behaves like
    // the shipped one; the debugging port and the proxy come on top.
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=${cdpPort} --proxy-server=${proxyUrl} ${extraArgs}`.trim(),
  };
  const spawnAt = Date.now();
  const child = spawn(exe, [], { env, stdio: "ignore" });
  const exited = new Promise((done) => child.on("exit", () => done(Date.now())));
  // The file name only: the ledger is checked in, and the path says nothing
  // the label and size do not.
  const record = { label, run, kind: run === 1 ? "cold" : "warm", exe: basename(exe), exeBytes: statSync(exe).size, extraArgs, at: new Date().toISOString() };
  let browser;
  try {
    const deadline = spawnAt + 60_000;
    record.cdp = (await waitForCdp(cdpPort, deadline)) - spawnAt;
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${cdpPort}`);
    const page = await appPage(browser, deadline);
    // What the webview itself loads (images, fonts): per host, bytes on the
    // wire as Chromium counts them and how many came from its cache.
    const webview = new Map();
    const pending = new Map();
    const netSession = await page.context().newCDPSession(page);
    // The first remote image the page asks for: image URLs carry the patch,
    // so this is when the catalogs are in and content can show.
    let firstImageAt = null;
    netSession.on("Network.requestWillBeSent", (event) => {
      if (firstImageAt === null && event.type === "Image" && /^https:/.test(event.request.url)) {
        firstImageAt = Math.round(event.wallTime * 1000);
      }
    });
    netSession.on("Network.responseReceived", (event) => {
      pending.set(event.requestId, { url: event.response.url, type: event.type, cached: event.response.fromDiskCache || event.response.fromMemoryCache || false });
    });
    netSession.on("Network.loadingFinished", (event) => {
      const request = pending.get(event.requestId);
      if (!request) return;
      pending.delete(event.requestId);
      let host;
      try {
        host = new URL(request.url).host;
      } catch {
        host = request.url.slice(0, 40);
      }
      const key = `${host}\t${request.type}`;
      const row = webview.get(key) ?? { host, type: request.type, count: 0, cached: 0, bytes: 0 };
      row.count += 1;
      row.cached += request.cached ? 1 : 0;
      row.bytes += event.encodedDataLength;
      webview.set(key, row);
    });
    await netSession.send("Network.enable").catch(() => {});
    let probe;
    let firstSeen = null;
    while (Date.now() < deadline) {
      probe = await page.evaluate(PROBE).catch(() => null);
      if (probe && (probe.state === "fading" || probe.state === "gone")) {
        firstSeen ??= probe;
        if (probe.readyAt !== null || probe.state === "gone" || Date.now() - spawnAt > 50_000) break;
        if (probe.now - firstSeen.now > 200) break;
      }
      await sleep(5);
    }
    record.nav = Math.round(probe.origin - spawnAt);
    record.fcp = probe.fcp === null ? null : Math.round(probe.origin + probe.fcp - spawnAt);
    const readyNow = probe.readyAt ?? firstSeen.now;
    record.readyExact = probe.readyAt !== null;
    record.ready = Math.round(probe.origin + readyNow - spawnAt);

    // Network settle: 3 s without a byte, at least 5 s after ready.
    while (Date.now() - spawnAt < 90_000) {
      if (proxy.quietFor() >= 3000 && Date.now() - spawnAt > record.ready + 5000) break;
      await sleep(100);
    }
    const bootRows = proxy.rows().filter((row) => row.phase === "boot");
    record.settled = Math.max(record.ready, ...bootRows.map((row) => row.lastAt - spawnAt));

    proxy.setPhase("idle");
    const before = procTree(child.pid);
    const idleFrom = Date.now();
    await sleep(idleSeconds * 1000);
    const after = procTree(child.pid);
    const span = (Date.now() - idleFrom) / 1000;
    const byPid = new Map(before.map((row) => [row.pid, row]));
    const cpu = after.reduce((sum, row) => sum + (byPid.has(row.pid) ? row.cpu - byPid.get(row.pid).cpu : 0), 0);
    const mb = (bytes) => Math.round((bytes / 1048576) * 10) / 10;
    record.idle = {
      seconds: Math.round(span),
      cpuMsPerS: Math.round((cpu / span) * 1000 * 100) / 100,
      privateMB: mb(after.reduce((sum, row) => sum + row.priv, 0)),
      wsMB: mb(after.reduce((sum, row) => sum + row.ws, 0)),
      mainPrivateMB: mb(after.find((row) => row.pid === child.pid)?.priv ?? 0),
      processes: after.length,
      privateDeltaMB: mb(after.reduce((sum, row) => sum + row.priv, 0) - before.reduce((sum, row) => sum + row.priv, 0)),
      byRole: Object.values(
        after.reduce((roles, row) => {
          const role = (roles[row.role] ??= { role: row.role, cpuMsPerS: 0, privateMB: 0, count: 0 });
          role.cpuMsPerS += byPid.has(row.pid) ? ((row.cpu - byPid.get(row.pid).cpu) / span) * 1000 : 0;
          role.privateMB += row.priv / 1048576;
          role.count += 1;
          return roles;
        }, {}),
      ).map((role) => ({ ...role, cpuMsPerS: Math.round(role.cpuMsPerS * 100) / 100, privateMB: Math.round(role.privateMB * 10) / 10 })),
    };

    proxy.setPhase("interact");
    const skip = page.locator("#onboarding-skip");
    if (await skip.isVisible().catch(() => false)) {
      await skip.click();
      await sleep(500);
    }
    const session = await page.context().newCDPSession(page);
    const heap = await session.send("Runtime.getHeapUsage").catch(() => null);
    record.dom = await page.evaluate(() => ({
      nodes: document.getElementsByTagName("*").length,
      htmlBytes: document.documentElement.outerHTML.length,
      images: document.images.length,
      perTab: Object.fromEntries(
        [...document.querySelectorAll(".tab-panel")].map((panel) => [panel.id, panel.getElementsByTagName("*").length]),
      ),
    }));
    record.heapMB = heap ? Math.round((heap.usedSize / 1048576) * 10) / 10 : null;
    const tabs = Object.fromEntries(TABS.map((tab) => [tab, []]));
    for (let cycle = 0; cycle < cycles; cycle++) {
      for (const tab of TABS) {
        tabs[tab].push(await page.evaluate(SWITCH, tab));
        await sleep(150);
      }
    }
    record.tabs = Object.fromEntries(
      Object.entries(tabs).map(([tab, samples]) => [
        tab,
        { frame: samples.map((sample) => Math.round(sample.frame * 10) / 10), dom: samples.map((sample) => Math.round(sample.dom * 10) / 10) },
      ]),
    );
    await sleep(1000);
    record.net = proxy.rows().map(({ phase, host, tunnels, requests, up, down }) => ({ phase, host, tunnels, requests, up, down }));
    record.webview = [...webview.values()];
    record.firstImage = firstImageAt === null ? null : firstImageAt - spawnAt;
  } catch (error) {
    record.error = String(error?.stack ?? error);
  } finally {
    // The titlebar's close button is the user's quit path (flush, tray, exit).
    const closeAt = Date.now();
    await browser?.contexts()[0]?.pages()[0]?.evaluate(() => document.getElementById("window-close")?.click()).catch(() => {});
    await browser?.close().catch(() => {});
    const gone = await Promise.race([exited, sleep(10_000).then(() => null)]);
    if (gone === null) {
      try {
        execFileSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
      } catch {}
      record.shutdown = null;
      await exited;
    } else {
      record.shutdown = gone - closeAt;
    }
  }
  return record;
}

function median(values) {
  const sorted = values.filter((value) => typeof value === "number").sort((a, b) => a - b);
  if (!sorted.length) return null;
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

function summarize(records) {
  const line = (record) => {
    const bytes = (phase) => (record.net ?? []).filter((row) => row.phase === phase).reduce((sum, row) => sum + row.up + row.down, 0);
    const tabFrames = Object.values(record.tabs ?? {}).flatMap((tab) => tab.frame);
    return {
      run: `${record.run}/${record.kind}`,
      cdp: record.cdp,
      fcp: record.fcp,
      ready: record.ready,
      settled: record.settled,
      bootKB: Math.round(bytes("boot") / 1024),
      idleKB: Math.round(bytes("idle") / 1024),
      cpuMsPerS: record.idle?.cpuMsPerS,
      privMB: record.idle?.privateMB,
      tabMedian: median(tabFrames),
      tabMax: tabFrames.length ? Math.max(...tabFrames) : null,
      nodes: record.dom?.nodes,
      shutdown: record.shutdown,
      error: record.error ? record.error.split("\n")[0] : undefined,
    };
  };
  console.table(records.map(line));
}

const proxy = await startCountingProxy();
mkdirSync(dirname(ledger), { recursive: true });
const records = [];
for (let run = 1; run <= runs; run++) {
  const record = await oneRun(proxy, run);
  records.push(record);
  appendFileSync(ledger, JSON.stringify(record) + "\n");
  await sleep(3000);
}
await proxy.close();
console.log(`profile: ${profile}`);
summarize(records);
