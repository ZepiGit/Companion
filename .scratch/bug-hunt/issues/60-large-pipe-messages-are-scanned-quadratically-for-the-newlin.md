# 60 — Large pipe messages are scanned quadratically for the newline and parsed twice
Status: resolved
Severity: low
Kind: perf
Confidence: confirmed (code); real cost depends on reply sizes
Slice: OverlayIpcWin
Type: task

- Location: `crates/companion-ipc/src/protocol/session.rs:1049-1077`; `crates/companion-ipc/src/protocol/codec.rs:106-160`
- What:
  - `next_line` runs `buffer.iter().position(|&b| b == b'\n')` from byte 0 after every 8 KiB read. For a line of length L that is about L²/16 KiB comparisons. A 1 MiB line costs about 64 M comparisons; at the 4 MiB cap it is about 1 G, all on the reader task, so other messages wait behind it.
  - `decode` then parses the whole line twice: once into `Tag` and once into the variant shape.
  - The codec's own comment says lines above the old 64 KiB limit are expected ("larger snapshots the overlay panels need"), for example the `get_item_db`/`get_static_meta` replies.
- Trigger: each catalog load, locale change or catalog retry.
- Fix sketch: keep a `scanned` offset and only search the new bytes (or use `memchr`); read the tag from the same parse, for example through a `Value`/`RawValue` map, instead of parsing twice.

## Comments

- 2026-12-03 — fixed: LineBuffer with searched offset; decode single-parse fast path.
