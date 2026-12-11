// Shared reads for the Node contract specs: the repository root and a
// UTF-8 file read below it. Kept out of the Playwright fixture, whose
// module graph Playwright loads without import.meta support.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

export const repo = resolve(import.meta.dirname, "../..");
export const read = (path) => readFileSync(resolve(repo, path), "utf8");
