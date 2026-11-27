// Static file server for the Dioxus web build (Ticket 09).
//
// Serves dist-next/ on port 5174 for the Playwright project family "app". Plain
// node:http instead of vite: the dx build output is self-contained (wasm + JS
// glue), and Chromium rejects WebAssembly unless it is served with the
// application/wasm MIME type.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize, resolve, sep } from "node:path";

const root = resolve(process.argv[2] ?? "dist-next");
const port = Number(process.env.NEXT_PORT || process.argv[3] || 5174);

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".ico": "image/x-icon",
};

const server = createServer(async (req, res) => {
  try {
    const url = new URL(req.url ?? "/", "http://localhost");
    let pathname = decodeURIComponent(url.pathname);
    if (pathname.endsWith("/")) pathname += "index.html";
    // Restrict responses to the served directory (path traversal guard).
    const file = normalize(join(root, pathname));
    if (file !== root && !file.startsWith(root + sep)) throw new Error("forbidden");
    const body = await readFile(file);
    res.writeHead(200, {
      "Content-Type": MIME[extname(file).toLowerCase()] ?? "application/octet-stream",
      "Cache-Control": "no-store",
    });
    res.end(body);
  } catch {
    res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
    res.end("not found");
  }
});

server.listen(port, "127.0.0.1", () => {
  console.log(`next-preview serving ${root} on http://127.0.0.1:${port}`);
});
