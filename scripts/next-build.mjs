// Builds the Dioxus web shell (Ticket 09) and stages it as dist-next/.
// dx 0.7 always writes the web build to
// target/dx/<bin target>/<profile>/<platform>/public; the bin target is
// lol-companion (Cargo.toml [[bin]], Ticket 63);
// the [application].out_dir Dioxus.toml key is only honoured by `dx bundle`,
// so the staging copy happens here.
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, rmSync } from "node:fs";
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const appDir = resolve(root, "crates/companion-app");
const publicDir = resolve(root, "target/dx/lol-companion/debug/web/public");
const outDir = resolve(root, process.env.NEXT_DIST_DIR || "dist-next");

const result = spawnSync("dx", ["build", "--platform", "web"], {
  cwd: appDir,
  stdio: "inherit",
  // npm scripts run under cmd.exe on Windows, where dx is dx.cmd.
  shell: process.platform === "win32",
});
if (result.status !== 0) process.exit(result.status ?? 1);

if (!existsSync(publicDir)) {
  console.error(`next:build: dx output not found at ${publicDir}`);
  process.exit(1);
}

rmSync(outDir, { recursive: true, force: true });
cpSync(publicDir, outDir, { recursive: true });
console.log(`next:build staged ${publicDir} -> ${outDir}`);
