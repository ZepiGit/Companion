# 09 — Spike: Dioxus-Shell als Web-Build und Desktop-exe
Status: resolved
Blocked by: 03
Phase: P0
Type: spike

## Ziel
`crates/companion-app` rendert eine Hello-Shell mit der echten Titelleiste: als Web-Build, den Playwright auf der VM testet, und als Desktop-exe mit rahmenlosem Fenster, Tray und Smoke-Modus.

## Lies zuerst
- `ui/index.html:1-110` (Kopf, Titelleiste, Skripte), `ui/window-chrome.js`, `ui/tokens.css`, `ui/themes.css`, `ui/terminal.css` (erste 60 Zeilen)
- `playwright.config.js`, `vite.config.mjs`, `tests/preview/versions.spec.js` (Aufbau eines Specs)
- Doku (Quelle im Answer nennen): Dioxus 0.7 Desktop (`dioxus::desktop::Config`, `WindowBuilder`, `with_decorations(false)`, `trayicon::init_tray_icon`, `WindowCloseBehaviour`, `with_windows_browser_args`), Dioxus 0.7 Web und `dx`-CLI (Installation, `dx build --platform web`), `dioxus-ssr`.

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied `crates/companion-app`)
- `crates/companion-app/Cargo.toml`, `Dioxus.toml`, `src/lib.rs`, `src/main.rs`, `tests/ssr.rs`
- `tests/preview/next/hello.spec.js`, `playwright.config.js` (Projekt `next`), `package.json` (Skripte `next:build`, `next:serve`, `test:next`)
- `scripts/gates.sh` (Stufe `next`; `NEUTRAL_CRATES` um `companion-app`), `.gitignore` (Build-Ausgabe), `CHANGELOG.md`

## Dependencies
`dioxus = "0.7"` mit zielabhängigen Features: `web` für `wasm32`, `desktop` für `cfg(windows)`; ohne Renderer auf Linux. Dev: `dioxus-ssr = "0.7"`. Werkzeug: `dx` in der zur Crate passenden 0.7-Version (nach Doku installieren; Version im Answer notieren).

## Schritte
1. **lib:** Komponente `App` mit der Titelleiste aus `ui/index.html` — gleiche ids und Klassen: `#window-titlebar`, `#patch-pill`, `#window-minimize`, `#window-maximize`, `#window-close` — und einem `<main id="main">` mit dem Text `Companion next`. Das CSS kommt per `include_str!` aus `ui/tokens.css`, `ui/themes.css`, `ui/terminal.css`, `ui/style.css` in ein `<style>`-Element; `data-theme="terminal"` steht am Wurzelelement.
2. **SSR-Test zuerst** (`tests/ssr.rs`): `dioxus_ssr::render` liefert HTML, das `id="window-titlebar"` und `id="window-close"` enthält.
3. **Web-Build:** `npm run next:build` baut nach `dist-next/`; `npm run next:serve` serviert das Verzeichnis auf Port 5174. `hello.spec.js` öffnet die Seite, erwartet `#window-titlebar` sichtbar und den Text `Companion next`. Das Playwright-Projekt `next` nutzt `NEXT_BASE_URL` (Default `http://127.0.0.1:5174`) und läuft nur über `tests/preview/next/`.
4. **Desktop-bin** (`cfg(windows)`): Fenster 1080×720, Mindestgröße 1080×720, ohne Dekoration; Tray-Icon mit Linksklick „Fenster zeigen"; `--smoke` beendet die App 5 Sekunden nach dem ersten Render mit Exit 0; `--remote-debugging-port=<n>` reicht das Argument an WebView2 durch.
5. **D3 prüfen:** Baut der Workspace mit `src-tauri` und `companion-app` zusammen (`scripts/gates.sh win`)? Meldet Cargo einen `links`-Konflikt (zwei Versionen einer nativen Bibliothek), nimm `companion-app` aus dem Workspace (`exclude`) und gib ihm ein eigenes Lockfile; dokumentiere das Ergebnis für D3.
6. Passe `stage_win` in `scripts/gates.sh` an, falls `--all-features` die Features `web` und `desktop` gleichzeitig einschaltet und das nicht baut.

## Orakel
- `cargo test -p companion-app` (SSR) grün; Mutationsprobe: benenne `window-close` um, sieh Test und Spec rot.
- `scripts/gates.sh next` grün auf der VM.
- Windows: „Offen bis Push: `lol-companion.exe --smoke` und CDP-Smoke".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- SSR-Test und `hello.spec.js` sind grün.
- D3 ist unter `## Answer` beantwortet (gemeinsamer Workspace: ja/nein, mit Fehlermeldung bei nein).
- Commit `feat: add the dioxus shell spike with a web preview and desktop smoke mode`.

## Grenzen
Kein Backend, keine Daten. `ui/` bleibt unverändert.

## Answer

**dx-Version:** dx 0.7.10 (`dx --version`), dazu gelocktes `dioxus = 0.7.10`.

**Orakel:** `cargo test -p companion-app` → `test ssr_renders_the_window_chrome_ids ... ok` (1 passed). `scripts/gates.sh next` → `1 passed` (`hello.spec.js`, Projekt `next`, Port 5174, `NEXT_BASE_URL`-Default `http://127.0.0.1:5174`).

**Mutationsprobe** (`id: "window-close"` → `id: "window-close-mutated"`):
- SSR-Test rot: `test ssr_renders_the_window_chrome_ids ... FAILED`
- Playwright-Spec rot: `1 failed [next] › tests/preview/next/hello.spec.js:17` (`#window-close` nie angehängt)
- zurückgestellt: SSR-Test `ok`, danach `scripts/gates.sh next` wieder grün.

**D3 — baut der Workspace mit `src-tauri` und `companion-app` zusammen? NEIN.**
Cargo kann die beiden Graphen nicht gemeinsam auflösen. dioxus-desktop 0.7.10 pinnt wry 0.53.5/tao ^0.34; src-tauri braucht tauri-runtime-wry 2.11.2 (wry ^0.55, tao ^0.35). Die Kette läuft über webkit2gtk-sys, das `links = "web_kit2"` trägt — davon darf nur eine Version im Graph existieren (wry 0.53.5 → webkit2gtk =2.0.1, wry 0.55.1 → webkit2gtk =2.0.2). Der Resolver degradiert stattdessen tauri 2.11.2 → 2.9.5 und tauri-runtime-wry 2.11.2 → 2.9.3, und dieses Paar kompiliert nicht gegen wry 0.53.5. Fehlermeldungen wörtlich:

```
error[E0046]: not all trait items implemented, missing: `eval_script_with_callback`
    --> /home/laptop/.cargo/registry/src/.../tauri-runtime-wry-2.9.3/src/lib.rs:1501:1
error[E0277]: `dyn Fn(Url, NewWindowFeatures) -> NewWindowResponse + Send` cannot be shared between threads safely
    --> /home/laptop/.cargo/registry/src/.../tauri-runtime-wry-2.9.3/src/lib.rs:4680:67
    = help: the trait `Sync` is not implemented for `dyn Fn(Url, NewWindowFeatures) -> NewWindowResponse + Send`
error: could not compile `tauri-runtime-wry` (lib) due to 2 previous errors
```

Gegenprobe (Lock auf tauri-runtime-wry 2.11.2 heben) scheitert am webkit2gtk-Pin, wörtlich:

```
error: failed to select a version for `webkit2gtk` which could resolve this conflict
  previously selected package `webkit2gtk v2.0.1`
    ... which satisfies dependency `webkit2gtk = "=2.0.1"` of package `tauri v2.9.5`
versions that meet the requirements `=2.0.2` are: 2.0.2
```

Umgesetztes Mittel: `exclude = ["crates/companion-app"]` in der Workspace-Wurzel, `[workspace]`-Tabelle im Crate, eigenes `crates/companion-app/Cargo.lock` (dioxus 0.7.10, wry 0.53.5, kein tauri). Danach: `scripts/gates.sh win` grün — src-tauri baut mit tauri 2.11.2/wry 0.55.1, companion-app separat mit wry 0.53.5; `cargo build --locked --target x86_64-pc-windows-gnu -p companion-app` erzeugt `target/x86_64-pc-windows-gnu/debug/companion-app.exe`. Die `Cargo.lock` an der Wurzel bleibt gegenüber HEAD unverändert.

**stage_win / `--all-features`:** Für companion-app kein Problem: `web`/`desktop` sind zielabhängige Dependencies, keine Package-Features — sie können nicht gleichzeitig eingeschaltet werden. `stage_win` prüft companion-app deshalb separat aus seinem eigenen Verzeichnis.

**Doku-Quellen (Dioxus 0.7):**
- https://dioxuslabs.com/learn/0.7/ (llms-full.txt, abgerufen via context7): `dioxus::web::Config::rootname`, `dioxus::desktop::Config::with_root_name`, `LaunchBuilder::new().with_cfg(...).launch(...)`, Feature-Flags `dioxus/web` bzw. `dioxus/desktop`.
- Quellcode der gelockten Crates (exakte Signaturen): `dioxus-desktop-0.7.10/src/config.rs` (`with_close_behaviour(WindowCloseBehaviour::WindowHides)`, `with_custom_index`, `with_root_name`, `with_windows_browser_args(impl ToString)`, `with_tray_icon_show_window_on_click(bool)`), `dioxus-desktop-0.7.10/src/trayicon.rs` (`init_tray_icon(menu: DioxusTrayMenu, icon: Option<DioxusTrayIcon>)`, `default_tray_icon()`), `dioxus-desktop-0.7.10/src/lib.rs` (Re-Exports `WindowBuilder`/`LogicalSize` aus tao), `tao-0.34.8/src/window.rs` (`with_decorations`, `with_inner_size`, `with_min_inner_size`), `dioxus-hooks-0.7.10/src/use_effect.rs` (`use_effect(impl FnMut() + 'static) -> Effect`), `dioxus-0.7.10/Cargo.toml` (Feature `desktop` aktiviert `launch` nicht — daher Feature `launch` ergänzt, nötig für `LaunchBuilder`).

**Zusätzliche Datei (Regel 4):** `crates/companion-app/.cargo/config.toml` — setzt `build.target-dir = "../../target"`, damit der ausgeschlossene Crate keinen zweiten mehr-GB-Target-Baum anlegt und `scripts/next-build.mjs` seinen Pfad `target/dx/companion-app/debug/web/public` unverändert behält.

**Hinweise:** `data-tight="1"` steht zusätzlich zu `data-theme="terminal"` am Wurzelelement bzw. `<html>` (web und desktop), weil terminal.css nur mit `:root[data-theme="terminal"][data-tight="1"]` aktiv wird — identisch zu ui/index.html. Das Tray-Icon nutzt den Dioxus-Default (kein eigenes Icon im Spike). Die gebaute exe heißt aktuell `companion-app.exe`; `lol-companion.exe` ist der Zielname eines späteren Shell-Tickets. `NEUTRAL_CRATES` enthält companion-app nicht mehr: nach dem Exclude schlägt `-p` fehl, die Prüfung läuft über einen eigenen Block in `stage_rust`/`stage_win`.

**Offen bis Push:** `lol-companion.exe --smoke` und CDP-Smoke — `--smoke` (Exit 0, 5 s nach erstem Render) und `--remote-debugging-port`-Weiterleitung an WebView2 sind implementiert und gebaut, aber Laufzeitverhalten (Tray-Linksklick „Fenster zeigen", `WindowCloseBehaviour::WindowHides`, CDP) ist erst auf Windows prüfbar.

**CHANGELOG-Zeile:** - **Dioxus-Shell-Spike (Ticket 09):** `crates/companion-app` rendert die echte Titelleiste (`#window-titlebar`, `#patch-pill`, `#window-minimize`, `#window-maximize`, `#window-close`) mit `<main id="main">` („Companion next") und dem Original-CSS per `include_str!`; der dx-0.7.10-Web-Build liegt unter `dist-next/` und wird auf Port 5174 vom Playwright-Projekt `next` getestet, dazu die Desktop-exe (`cfg(windows)`) mit rahmenlosem 1080×720-Fenster, Tray und `--smoke`/`--remote-debugging-port`. Warum: erster Nachweis, dass die Dioxus-UI dieselben Selektoren wie die Tauri-UI bedient (Strangler-Vorbereitung). Gates: rust, win, next, js grün. D3: Workspace-Build mit src-tauri und companion-app zusammen NEIN (webkit2gtk-sys `links`-Konflikt → tauri-runtime-wry 2.9.3 kompiliert nicht gegen wry 0.53.5); companion-app ist deshalb aus dem Workspace excluded und hat ein eigenes Lockfile.
