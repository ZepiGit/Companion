//! The document and the window geometry of the desktop shell. Kept out of
//! `host.rs` (which is Windows-only) so the content-security policy and the
//! window size are testable on every platform.

/// The window the shell opens: the design's 3:2 base size.
pub const WINDOW_WIDTH: f64 = 1080.0;
pub const WINDOW_HEIGHT: f64 = 720.0;

pub fn index_html() -> String {
    r#"<!DOCTYPE html>
<html lang="en" data-theme="terminal" data-variant="terminal" data-tight="1">
    <head>
        <title>LoL Companion</title>
        <meta content="text/html;charset=utf-8" http-equiv="Content-Type">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <meta charset="UTF-8">
        <!-- The CSP D-35 promised: the Tauri config's policy, ported. Only
             the five image hosts the cache allowlist names, no remote
             scripts, no plugins, no foreign frames. `unsafe-inline` for
             styles is rsx's inline style attributes.
             `script-src 'unsafe-inline' 'unsafe-eval'` and the `ws://127.0.0.1:*`
             connect source are what dioxus-desktop 0.7.10 itself needs (its
             `protocol.rs` `module_loader` appends two inline
             `<script type="module">` blocks whose first block embeds the
             per-instance edits path `ws://127.0.0.1:{port}/{id}/{key}`, so a
             nonce or hash cannot be precomputed; `document::eval` compiles a
             `new AsyncFunction` in `query.rs`). No remote script source, no
             remote connect host was added; the webview still talks only to
             itself, the local edits port and the allowlisted image hosts. -->
        <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data: https://ddragon.leagueoflegends.com https://raw.communitydragon.org https://blitz-cdn.blitz.gg https://blitz-cdn-plain.blitz.gg https://cdn.communitydragon.org; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:* https://ddragon.leagueoflegends.com https://raw.communitydragon.org; object-src 'none'; base-uri 'self'; frame-ancestors 'self'">
    </head>
    <body>
        <div id="dioxus-root"></div>
    </body>
</html>"#
        .to_string()
}
