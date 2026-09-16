import { expect, test } from "./live-suite.fixture.js";
import { readFile } from "node:fs/promises";
import { join } from "node:path";

const configPath = join(process.cwd(), "src-tauri", "tauri.conf.json");

test("Tauri development config keeps Vite HMR reachable", async () => {
  const config = JSON.parse(await readFile(configPath, "utf8"));
  const connectSources = config.app.security.csp
    .match(/connect-src\s+([^;]+)/)?.[1]
    .split(/\s+/) || [];

  expect(config.build.devUrl).toBe("http://127.0.0.1:5173");
  expect(config.build.beforeDevCommand).toContain("--port 5173");
  expect(connectSources).toContain("ws://127.0.0.1:5173");
  expect(connectSources).toContain("ws://localhost:5173");
});

test("collection image proxy data URIs are allowed only in img-src", async () => {
  const config = JSON.parse(await readFile(configPath, "utf8"));
  const csp = config.app.security.csp;
  const imageSources = csp.match(/img-src\s+([^;]+)/)?.[1].split(/\s+/) || [];
  const connectSources = csp.match(/connect-src\s+([^;]+)/)?.[1].split(/\s+/) || [];

  expect(imageSources).toContain("data:");
  expect(connectSources).not.toContain("data:");
});

test("shipped UI fonts are local and CSP does not trust remote font hosts", async () => {
  const config = JSON.parse(await readFile(configPath, "utf8"));
  const tokens = await readFile(join(process.cwd(), "ui", "tokens.css"), "utf8");

  expect(tokens).not.toContain("fonts.googleapis.com");
  expect(tokens).not.toContain("fonts.gstatic.com");
  expect(tokens).toContain('system-ui, "Segoe UI", sans-serif');
  expect(config.app.security.csp).not.toContain("fonts.googleapis.com");
  expect(config.app.security.csp).not.toContain("fonts.gstatic.com");
});
