# 11 — The native minimap TTL (1200 ms) is shorter than a normal live-poll cycle, so markers drop out
Status: resolved
Severity: medium
Kind: bug
Confidence: likely
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/native_overlay_bridge.rs:19, 54-62, 180-197; crates/companion-backend/src/live_client.rs:38, 235, 328
- What: Evidence counts as fresh only while `now - observed_at_unix_ms < 1200`, and each frame is tied to one observation, because `record` clears `frame` whenever the binding changes. The live loop takes the next observation only after `sleep(1s)` plus the next `allgamedata` request, JSON parse and processing. `observed_at` is stamped after the fetch. That leaves 200 ms of slack, minus the overlay's publish round trip. Once a cycle goes past that, `frame()` sees stale evidence, wipes `MinimapState`, and the 250 ms pipe tick sends `minimap_frame: None`. The overlay process has a matching expiry render (`bridge_frame.rs` docs), so both renderers blank the markers.
- Trigger: In game when `allgamedata` is slow, for example in late game when the event list is large or during heavy CPU load in team fights. Each poll over about 1.2 s end to end makes the timer markers flicker off until the next live event and republish.
- Fix sketch: Derive the TTL from the poll cadence with real headroom (for example 2× the 1 s interval, ≈2500 ms). Or stamp `observed_at` before the request and measure the TTL from the sleep start.

## Comments

- 2026-12-03 — fixed: Shared root cause with 14: fixed-period live poll. The native bridge TTL stays 1200 ms (wire contract in native-overlay model.h).
