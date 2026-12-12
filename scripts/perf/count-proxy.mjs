// A forwarding HTTP proxy that only counts. HTTPS goes through CONNECT as an
// opaque tunnel (no TLS interception), so the numbers are the bytes on the
// wire: TLS records, compressed bodies, handshakes. Plain-HTTP requests are
// forwarded and counted the same way. Used by desktop.mjs through
// HTTPS_PROXY / HTTP_PROXY (the backend's reqwest) and --proxy-server
// (WebView2).
import http from "node:http";
import net from "node:net";

export function startCountingProxy() {
  const hosts = new Map();
  let phase = "boot";
  const entry = (host) => {
    const key = `${phase}\t${host}`;
    let row = hosts.get(key);
    if (!row) {
      row = { phase, host, tunnels: 0, requests: 0, up: 0, down: 0, firstAt: Date.now(), lastAt: 0 };
      hosts.set(key, row);
    }
    return row;
  };
  let lastActivity = Date.now();

  const server = http.createServer((req, res) => {
    // Absolute-form request of a plain-HTTP fetch.
    let target;
    try {
      target = new URL(req.url);
    } catch {
      res.writeHead(400).end();
      return;
    }
    const row = entry(target.host);
    row.requests += 1;
    const upstream = http.request(
      { host: target.hostname, port: target.port || 80, method: req.method, path: target.pathname + target.search, headers: req.headers },
      (answer) => {
        res.writeHead(answer.statusCode ?? 502, answer.headers);
        answer.on("data", (chunk) => {
          row.down += chunk.length;
          row.lastAt = lastActivity = Date.now();
        });
        answer.pipe(res);
      },
    );
    upstream.on("error", () => res.writeHead(502).end());
    req.on("data", (chunk) => (row.up += chunk.length));
    req.pipe(upstream);
  });

  server.on("connect", (req, client, head) => {
    const [host, port] = req.url.split(":");
    const row = entry(req.url);
    row.tunnels += 1;
    const upstream = net.connect(Number(port) || 443, host, () => {
      client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
      if (head?.length) upstream.write(head);
      upstream.pipe(client);
      client.pipe(upstream);
    });
    upstream.on("data", (chunk) => {
      row.down += chunk.length;
      row.lastAt = lastActivity = Date.now();
    });
    client.on("data", (chunk) => {
      row.up += chunk.length;
      row.lastAt = lastActivity = Date.now();
    });
    const close = () => {
      upstream.destroy();
      client.destroy();
    };
    upstream.on("error", close);
    client.on("error", close);
    upstream.on("close", close);
    client.on("close", close);
  });

  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      resolve({
        port: server.address().port,
        setPhase(next) {
          phase = next;
        },
        quietFor() {
          return Date.now() - lastActivity;
        },
        rows() {
          return [...hosts.values()].map((row) => ({ ...row }));
        },
        reset() {
          hosts.clear();
          lastActivity = Date.now();
        },
        close() {
          return new Promise((done) => server.close(() => done()));
        },
      });
      server.unref();
    });
  });
}
