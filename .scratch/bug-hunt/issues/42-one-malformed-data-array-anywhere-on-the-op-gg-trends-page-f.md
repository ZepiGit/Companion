# 42 — One malformed `"data":[` array anywhere on the op.gg Trends page fails the whole page
Status: resolved
Severity: low
Kind: bug (parsing robustness)
Confidence: likely
Slice: BackendProviders
Type: task

- Location: `recommendations/trends.rs:116` (`let (end, array) = json_array_at(payload, start)?;`), together with the blanket `\"` → `"` replace at `:246`
- What: `data_arrays` scans every `"data"` key in the RSC payload. Any array that fails the bracket scan or serde (for example a string containing an escaped quote: `\\\"` turns into `\\"` after the replace and breaks the string) aborts the entire parse with `?`. That happens even if the three trend series were already collected or come later. Selection already tolerates bad series (`filter_map(... .ok())`), but collection does not.
- Trigger: op.gg adds any unrelated `"data":[…]` block containing escaped quotes to the trends page.
- Fix sketch: In `data_arrays`, skip an array that fails (move `from` past the marker and `continue`) instead of returning the error.

## Comments

- 2026-12-03 — fixed: data_arrays skips undecodable blocks.
