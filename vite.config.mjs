import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const port = Number(process.env.VITE_PORT || process.env.PORT || 5173);
const previewRoot = fileURLToPath(new URL("./tools/preview/", import.meta.url));
const e2e = process.env.LOLCOMPANION_E2E === "1";

function previewOnlyRoutes() {
  const routes = new Map([
    ["/dev/preview-runtime.js", { files: ["fixtures.js", "mock-bootstrap.js"], type: "text/javascript; charset=utf-8" }],
    ["/dev-preview.html", { file: "dev-preview.html", type: "text/html; charset=utf-8" }],
    ["/favicon.ico", { type: "image/x-icon", empty: true }],
    ["/was%20wird/was%20wird.jpg", { file: "../../was wird/was wird.jpg", type: "image/jpeg" }],
  ]);

  return {
    name: "lolcompanion-preview-only-routes",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const pathname = new URL(request.url || "/", "http://preview.local").pathname;
        const route = routes.get(pathname);
        if (!route) return next();
        try {
          response.statusCode = 200;
          response.setHeader("Content-Type", route.type);
          response.setHeader("Cache-Control", "no-store");
          if (route.empty) {
            response.end();
          } else if (route.files) {
            const parts = await Promise.all(route.files.map((file) => readFile(`${previewRoot}${file}`)));
            response.end(Buffer.concat(parts.map((part, index) => index ? Buffer.concat([Buffer.from("\n"), part]) : part)));
          } else {
            response.end(await readFile(`${previewRoot}${route.file}`));
          }
        } catch (error) {
          next(error);
        }
      });
    },
  };
}

export default defineConfig({
  root: resolve(process.env.VITE_UI_ROOT || "ui"),
  appType: "mpa",
  server: {
    host: process.env.VITE_HOST || "127.0.0.1",
    port,
    // Quelltextänderungen dürfen laufende UI-Tests nicht auf den Bootscreen zurücksetzen.
    hmr: !e2e,
    watch: e2e ? null : {
      usePolling: Boolean(process.env.VITE_USE_POLLING),
      interval: 100,
    },
    strictPort: true,
  },
  preview: {
    port,
  },
  plugins: [
    previewOnlyRoutes(),
    {
      name: "lolcompanion-preview-bootstrap",
      apply: "serve",
      transformIndexHtml: {
        order: "pre",
        handler() {
          return [{
            tag: "script",
            attrs: { src: "/dev/preview-runtime.js" },
            injectTo: "head-prepend",
          }];
        },
      },
    },
  ],
});
