// Builds the two shipped Windows executables and refreshes the live folder in
// %OUT% through scripts/launch-latest.ps1. Both are release builds: the app
// embeds its assets and never loads a dev server, and the overlay runs as its
// own process beside it.
//
// companion-app keeps its own workspace. Building it from its own directory is
// what makes its .cargo/config.toml apply: it redirects the target dir to the
// repo root, so the exe lands in <repo>/target/release and the launcher's
// search roots find it.
import { spawnSync } from "node:child_process";
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");

function run(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

run("cargo", ["build", "--locked", "--release", "-p", "companion-overlay"], root);
run("cargo", ["build", "--locked", "--release"], resolve(root, "crates/companion-app"));
run("pwsh", ["-NoProfile", "-File", resolve(root, "scripts/launch-latest.ps1"), "-Sync"], root);
