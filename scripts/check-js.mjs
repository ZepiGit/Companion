import { readdirSync } from "node:fs";
import { relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const root = fileURLToPath(new URL("../", import.meta.url));
const uiDirectory = resolve(root, "ui");
function javascriptFiles(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = resolve(directory, entry.name);
    if (entry.isDirectory()) return javascriptFiles(path);
    return entry.isFile() && /\.(?:js|mjs)$/.test(entry.name) ? [path] : [];
  });
}

const files = [
  ...javascriptFiles(uiDirectory),
  ...javascriptFiles(resolve(root, "tools", "preview")),
  ...javascriptFiles(resolve(root, "tools", "oracle")),
  ...javascriptFiles(resolve(root, "tools", "locale")),
  ...javascriptFiles(resolve(root, "tests", "preview")),
  resolve(root, "vite.config.mjs"),
  resolve(root, "playwright.config.js"),
].sort();

const failures = [];

for (const file of files) {
  const displayPath = relative(root, file);
  console.log(`Checking ${displayPath}`);

  const result = spawnSync(process.execPath, ["--check", file], {
    stdio: "inherit",
  });

  if (result.error) {
    console.error(`Could not check ${displayPath}: ${result.error.message}`);
    failures.push(displayPath);
  } else if (result.status !== 0) {
    failures.push(displayPath);
  }
}

if (failures.length > 0) {
  console.error(
    `JavaScript syntax check failed for ${failures.length}/${files.length} files: ${failures.join(", ")}`,
  );
  process.exit(1);
}

console.log(`JavaScript syntax check passed for ${files.length} files.`);
