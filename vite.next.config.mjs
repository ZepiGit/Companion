import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

// Serves the staged Dioxus web build (dist-next/, scripts/next-build.mjs) on
// port 5174 for the Playwright project family "next". The routes below make
// /?preview=<scenario> work: the preview bootstrap (fixtures.js +
// mock-bootstrap.js) is injected before the app, and the paths the mock
// fetches (/tests/fixtures/…, /assets/…) resolve.
const port = Number(process.env.NEXT_PORT || process.env.VITE_PORT || 5174);
const root = resolve(process.env.NEXT_DIST_DIR || "dist-next");
const previewRoot = fileURLToPath(new URL("./tools/preview/", import.meta.url));
// The mock's /tests/fixtures/ URL maps to the checked-in item fixtures, which
// live in the core crate's test folder.
const fixturesRoot = fileURLToPath(new URL("./crates/companion-core/tests/fixtures/", import.meta.url));
// The shell's own images and fonts, now beside the app crate. dx copies the
// assets folder into its build when it knows them; this fallback serves the
// ones it does not.
const uiAssetsRoot = fileURLToPath(new URL("./crates/companion-app/assets/", import.meta.url));
// Mount-gate tokens, one per served index.html (see configureServer below).
let mountGateCounter = 0;

const pathnameOf = (request) => new URL(request.url || "/", "http://preview.local").pathname;

function respond(response, type, body) {
  response.statusCode = 200;
  if (type) response.setHeader("Content-Type", type);
  response.setHeader("Cache-Control", "no-store");
  response.end(body);
}

function previewOnlyRoutes() {
  const routes = new Map([
    ["/dev/preview-runtime.js", { files: ["fixtures.js", "mock-bootstrap.js"], type: "text/javascript; charset=utf-8" }],
    ["/dev-preview.html", { file: "dev-preview.html", type: "text/html; charset=utf-8" }],
    ["/favicon.ico", { type: "image/x-icon", empty: true }],
    // pet-bond.spec.js seeds petBond_v1 by rewriting this response. The web
    // build never executes it; the hook reads the store the rewrite filled.
    ["/ui/pet.js", { type: "text/javascript; charset=utf-8", empty: true }],
  ]);

  return {
    name: "lolcompanion-next-preview-routes",
    apply: "serve",
    configureServer(server) {
      // Mount gate: the wasm app mounts asynchronously, so the window load
      // event fires while #tabs-nav and friends do not exist yet. The old UI
      // built its DOM synchronously, and the Live Suite's bare page.evaluate
      // calls after goto() rely on that. A stylesheet that resolves only when
      // the mounted app reports readiness keeps the load event waiting — with
      // one token per page load, so repeated gotos gate each on their own
      // mount. An app that never mounts fails loudly through the goto timeout.
      const mountGates = new Map();
      server.middlewares.use((request, response, next) => {
        const url = new URL(request.url || "/", "http://preview.local");
        if (url.pathname === "/dev/mount-gate.css") {
          const gate = url.searchParams.get("gate");
          if (gate == null) return next();
          response.statusCode = 200;
          response.setHeader("Content-Type", "text/css; charset=utf-8");
          response.setHeader("Cache-Control", "no-store");
          // Hold the response open until this page's app reports the mount.
          mountGates.set(gate, response);
          // A page that navigates away or panics before it mounts never
          // reports; its closed connection releases the gate. Only this
          // response's own entry goes, never a newer one for the same gate.
          response.on("close", () => {
            if (mountGates.get(gate) === response) mountGates.delete(gate);
          });
          return;
        }
        if (url.pathname === "/dev/mount-ready") {
          const gate = url.searchParams.get("gate");
          // The app reports readiness through an image beacon; a completed
          // 200 image request never shows up as requestfailed in the suite's
          // runtime failure collector.
          respond(response, "image/png", "");
          const pending = gate != null ? mountGates.get(gate) : undefined;
          if (pending) {
            mountGates.delete(gate);
            // Let the beacon response settle before the stylesheet completes:
            // a request still in flight when the load event fires gets
            // aborted by Chromium right afterwards (net::ERR_ABORTED), which
            // the suite's runtime failure collector would flag.
            setTimeout(() => pending.end(""), 150);
          }
          return;
        }
        next();
      });
      server.middlewares.use(async (request, response, next) => {
        const pathname = pathnameOf(request);
        // The mock fetches its item metadata by absolute path
        // (/tests/fixtures/items-preview-16.18.1.json).
        if (pathname.startsWith("/tests/fixtures/")) {
          try {
            const file = resolve(fixturesRoot, pathname.slice("/tests/fixtures/".length));
            if (!file.startsWith(fixturesRoot)) return next();
            respond(response, "application/json; charset=utf-8", await readFile(file));
          } catch (error) {
            next(error);
          }
          return;
        }
        const route = routes.get(pathname);
        if (!route) return next();
        try {
          if (route.empty) {
            respond(response, route.type, undefined);
          } else if (route.files) {
            const parts = await Promise.all(route.files.map((file) => readFile(`${previewRoot}${file}`)));
            respond(response, route.type, Buffer.concat(parts.map((part, index) => index ? Buffer.concat([Buffer.from("\n"), part]) : part)));
          } else {
            respond(response, route.type, await readFile(`${previewRoot}${route.file}`));
          }
        } catch (error) {
          next(error);
        }
      });
      // Fallback for the assets the shell references but the dx build does
      // not contain (brand mark, fonts): dx owns dist-next/assets, so this hook
      // runs after vite's own static middleware and only serves what is left
      // under /assets/.
      return () => {
        server.middlewares.use(async (request, response, next) => {
          const pathname = pathnameOf(request);
          if (!pathname.startsWith("/assets/")) return next();
          try {
            const file = resolve(uiAssetsRoot, pathname.slice("/assets/".length));
            if (!file.startsWith(uiAssetsRoot) || !existsSync(file)) return next();
            respond(response, file.endsWith(".svg") ? "image/svg+xml" : null, await readFile(file));
          } catch (error) {
            next(error);
          }
        });
      };
    },
  };
}

export default defineConfig({
  root,
  appType: "mpa",
  server: {
    host: process.env.VITE_HOST || "127.0.0.1",
    port,
    strictPort: true,
    // A rebuild keeps every file name (dx writes no content hash), so a cached
    // copy would be the previous build — `npm run dev` rebuilds in place.
    headers: { "Cache-Control": "no-store" },
  },
  plugins: [
    previewOnlyRoutes(),
    {
      name: "lolcompanion-next-preview-bootstrap",
      apply: "serve",
      transformIndexHtml: {
        order: "pre",
        handler() {
          // The web build's template loads fixtures.js and
          // mock-bootstrap.js BEFORE the app, so window.__TAURI__ exists when
          // WebMockBackend invokes and /?preview=<scenario> works.
          // The mount-gate stylesheet (see configureServer) keeps the load
          // event waiting until the mounted app reports readiness, with a
          // fresh token per served page.
          return [
            {
              tag: "script",
              attrs: { src: "/dev/preview-runtime.js" },
              injectTo: "head-prepend",
            },
            {
              tag: "link",
              attrs: { rel: "stylesheet", "data-mount-gate": "", href: `/dev/mount-gate.css?gate=${(mountGateCounter += 1)}` },
              injectTo: "head",
            },
          ];
        },
      },
    },
  ],
});
