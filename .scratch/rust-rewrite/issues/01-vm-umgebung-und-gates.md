# 01 — VM-Umgebung und Gates-Skript
Status: resolved
Blocked by: –
Phase: P0
Type: task

## Ziel
Auf dieser Linux-VM laufen Rust-Builds nativ und als Windows-Cross-Check, dazu Node-Tests und Playwright; `scripts/gates.sh` bündelt alle Gates.

## Lies zuerst
- `.scratch/rust-rewrite/spec.md` (Abschnitte „Regeln für den Worker", „Befehle")
- `package.json` (Skripte), `src-tauri/rust-toolchain.toml`, `.github/workflows/verify.yml`

## Ändere/Erzeuge
- `scripts/gates.sh` (neu, ausführbar)
- `CHANGELOG.md` (neuer oberster Block `## [Unveröffentlicht — Rust-Rewrite Phase 0: Fundament] - 2026-11-11`, Zeile „Branch `rewrite/p0-fundament`, nicht gepusht.")

## Schritte
1. Systempakete (sudo läuft ohne Passwort): `sudo apt-get update && sudo apt-get install -y build-essential pkg-config libssl-dev mingw-w64 mesa-vulkan-drivers`.
2. Rust-Targets für die gepinnte Toolchain: `export PATH="$HOME/.cargo/bin:$PATH"; rustup target add --toolchain 1.99.1 x86_64-pc-windows-gnu wasm32-unknown-unknown`.
3. Node: `npm ci` an der Repo-Wurzel, dann `npx playwright install --with-deps chromium`.
4. Verlinke die vorhandenen Werkzeuge nach `~/.cargo/bin/`: `~/tools/deny/cargo-deny-0.20.2-x86_64-unknown-linux-musl/cargo-deny` und `~/tools/audit/cargo-audit-x86_64-unknown-linux-musl-v0.23.0/cargo-audit` (`ln -sf`).
5. Lege `scripts/gates.sh` mit diesem Inhalt an und mache es ausführbar:

```bash
#!/usr/bin/env bash
# Local gates for the Rust rewrite. Usage: scripts/gates.sh <rust|win|js|live|supply|all>
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# Cargo runs from the workspace root once it exists, from src-tauri before that.
if [ -f "$ROOT/Cargo.toml" ]; then CARGO_DIR="$ROOT"; else CARGO_DIR="$ROOT/src-tauri"; fi
# Crates that build and test natively on Linux. Each ticket that adds one extends this list.
NEUTRAL_CRATES=()

stage_rust() {
  (cd "$CARGO_DIR" && cargo fmt --all -- --check)
  if [ "${#NEUTRAL_CRATES[@]}" -gt 0 ]; then
    local pk=(); for c in "${NEUTRAL_CRATES[@]}"; do pk+=(-p "$c"); done
    (cd "$CARGO_DIR" && cargo clippy --locked "${pk[@]}" --all-targets -- -D warnings)
    (cd "$CARGO_DIR" && cargo test --locked "${pk[@]}")
  fi
}
stage_win() {
  (cd "$CARGO_DIR" && cargo clippy --locked --workspace --target x86_64-pc-windows-gnu --all-targets --all-features -- -D warnings)
}
stage_js() { (cd "$ROOT" && npm test); }
stage_live() { (cd "$ROOT" && npm run test:hmr && npm run test:ui); }
stage_supply() { (cd "$CARGO_DIR" && cargo deny check && cargo audit --ignore RUSTSEC-2026-0459); }

case "${1:-all}" in
  rust) stage_rust ;;
  win) stage_win ;;
  js) stage_js ;;
  live) stage_live ;;
  supply) stage_supply ;;
  all) stage_rust; stage_win; stage_js; stage_live; stage_supply ;;
  *) echo "usage: $0 <rust|win|js|live|supply|all>" >&2; exit 2 ;;
esac
```

6. Führe aus und notiere Exit-Code und letzte Ausgabezeilen unter `## Answer`: `scripts/gates.sh rust`, `scripts/gates.sh win`, `scripts/gates.sh js`, `scripts/gates.sh supply`.
7. Schlägt `win` fehl, lies die erste Fehlermeldung, behebe eine fehlende Systemvoraussetzung (Paket, Linker-Einstellung) und dokumentiere sie. Ändere dafür keinen Quellcode unter `src-tauri/src/`.

## Orakel
`scripts/gates.sh rust`, `win`, `js` und `supply` enden jeweils mit Exit 0. Mutationsprobe: `scripts/gates.sh nope` endet mit Exit 2 und der Usage-Zeile.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh supply`

## Fertig, wenn
- `gcc --version`, `x86_64-w64-mingw32-gcc --version`, `cargo deny --version`, `cargo audit --version` laufen.
- `rustup target list --installed --toolchain 1.99.1` nennt beide Targets.
- Die vier Stufen sind grün, oder ein rotes Gate ist mit Ursache dokumentiert und `Status: blocked` gesetzt.
- `scripts/gates.sh` ist committet (`chore: add local gates script`), CHANGELOG ergänzt.

## Grenzen
Kein Quellcode unter `src-tauri/src/` oder `ui/`. Die Stufe `live` läuft in Ticket 02.

## Answer

**Setup (Schritte 1–4).**

- apt (build-essential, pkg-config, libssl-dev, mingw-w64, mesa-vulkan-drivers): Exit 0. `gcc (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0`, `x86_64-w64-mingw32-gcc (GCC) 13-win32`, `pkg-config 1.8.1`.
- `rustup target add --toolchain 1.99.1 x86_64-pc-windows-gnu wasm32-unknown-unknown`: Exit 0 (`info: downloading 2 components`). `rustup target list --installed --toolchain 1.99.1`: `wasm32-unknown-unknown`, `x86_64-pc-windows-gnu`, `x86_64-unknown-linux-gnu`.
- `npm ci`: Exit 0. `npx playwright install --with-deps chromium`: Exit 0 (Chrome Headless Shell 151.0.7922.34, chromium-headless-shell v1234 in `~/.cache/ms-playwright`).
- Symlinks: `~/.cargo/bin/cargo-deny -> ~/tools/deny/cargo-deny-0.20.2-x86_64-unknown-linux-musl/cargo-deny`, `~/.cargo/bin/cargo-audit -> ~/tools/audit/cargo-audit-x86_64-unknown-linux-musl-v0.23.0/cargo-audit`. `cargo deny --version` → `cargo-deny 0.20.2`, `cargo audit --version` → `cargo-audit-audit 0.23.0`.

**Gates (Schritt 6), `scripts/gates.sh <stufe>`:**

| Stufe | Exit | Letzte Ausgabezeilen |
|---|---|---|
| `rust` | 0 | (leer — `cargo fmt --all -- --check` ohne Befund) |
| `win` | 0 | `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 1m 55s` (volles Cross-Clippy über `--workspace --target x86_64-pc-windows-gnu`) |
| `js` | 0 | `tests 709, pass 709, fail 0, duration_ms 13059` |
| `supply` | 0 | `warning: 7 allowed warnings found` (u. a. glib RUSTSEC-2024-0429, RUSTSEC-2025-0098; Ignores laut `deny.toml`) |

`win` war beim ersten Versuch grün — keine Systemvoraussetzung nachzurüsten, kein Quellcode angefasst.

**Orakel/Mutationsprobe.**

- `scripts/gates.sh nope` → Exit 2, Ausgabe `usage: ./scripts/gates.sh <rust|win|js|live|supply|all>`.
- Mutationsprobe: `exit 2` in der Usage-Zeile temporär auf `exit 0` geändert → `nope` lief Exit 0 (Orakel rot, falsche Stufennamen würden stillschweigend durchgehen). Zurückgesetzt → `nope` wieder Exit 2 mit Usage-Zeile.

**Offen bis Push:** nichts — dieses Ticket berührt keine Windows-Laufzeiteigenschaften; die Stufe `live` bleibt Ticket 02.
