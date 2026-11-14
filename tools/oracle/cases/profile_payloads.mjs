// Recorded payloads of the profile commands for the roundtrip tests of
// companion-ipc: the preview fixtures that stand in for get_profile,
// get_profile_stats, get_rank_history and get_season_ranks, plus the storage
// seeds of the saved-profile scenario (own account, favorites, recent
// accounts and the profile snapshots the old UI wrote). Each case records one
// fixture, so a change of tools/preview/fixtures.js shows up as a diverging
// golden case and the typed payloads in crates/companion-ipc must keep
// reproducing the recorded JSON.
//
// fixtures.js is a browser IIFE that only assigns
// window.__LOLCOMPANION_PREVIEW_FIXTURES__ and stamps Date.now() into some
// fields; the pinned clock keeps the recording byte-stable (see load-ui.mjs).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "../load-ui.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

const fixtureSandbox = { window: {}, console, Date: FixedDate };
vm.createContext(fixtureSandbox);
vm.runInContext(readFileSync(join(ROOT, "tools", "preview", "fixtures.js"), "utf8"), fixtureSandbox, {
  filename: "tools/preview/fixtures.js",
});
const fixtures = fixtureSandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__;

FixedDate.__profileFixture = (name) => {
  const value = name.startsWith("seed:") ? fixtures.storageSeeds[name.slice(5)] : fixtures[name];
  if (value === undefined) throw new Error(`profile_payloads oracle: unknown fixture ${name}`);
  return JSON.parse(JSON.stringify(value));
};

const c = (id, name) => ({ id, fn: "Date.__profileFixture", args: [name] });

export default {
  module: "profile_payloads",
  scripts: [],
  cases: [
    c("own-profile", "ownProfile"),
    c("profile-stats", "profileStats"),
    c("rank-history-solo", "rankHistorySolo"),
    c("season-ranks", "seasonRanks"),
    c("saved-profile-seed", "seed:saved-profile"),
  ],
};
