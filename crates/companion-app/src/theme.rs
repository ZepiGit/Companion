//! Window chrome settings (Ticket 46): the animation switch (`uiAnim_v1` → the
//! no-anim class on <html>) and the autoscale (`uiAutoscale_v1` and the
//! `?scale=0|1` override → `data-autoscale` plus the CSS zoom fit). The
//! elements are <html> and <body> attributes that only the document can carry,
//! so the application goes through `document::eval`, mirroring ui/theme.js and
//! the inline script of ui/index.html.

use dioxus::prelude::*;

use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::{anim_enabled, autoscale_enabled, autoscale_zoom};

use crate::state::AppState;

/// Registers the use_effect that re-applies the theme on every store change:
/// boot, own writes and foreign `app-storage-changed` events all move the
/// prefs signal. The `?scale=0|1` query flag is read once per application, as
/// theme.js's urlFlag does.
pub fn use_theme(state: &AppState) {
    let state = state.clone();
    use_effect(move || {
        let state = state.clone();
        spawn(async move {
            // theme.js urlFlag: only "0" and "1" are flags, everything else is
            // no override. Null is the JS shape of the absent flag.
            let url_flag = match dioxus::document::eval(
                r#"return (() => {
    const value = new URLSearchParams(location.search).get("scale");
    return value === "0" ? false : value === "1" ? true : null;
})()"#,
            )
            .await
            {
                Ok(serde_json::Value::Bool(flag)) => Some(flag),
                _ => None,
            };
            let (anim_on, autoscale_on) = {
                let store = state.prefs();
                let prefs = store.read();
                (
                    anim_enabled(prefs.get(PrefKeys::UI_ANIM_V1)),
                    autoscale_enabled(url_flag, prefs.get(PrefKeys::UI_AUTOSCALE_V1)),
                )
            };
            // The zoom needs the viewport; autoscale_zoom pins the formula the
            // fit script below also runs on every resize event.
            let zoom = if autoscale_on {
                match dioxus::document::eval("return [window.innerWidth, window.innerHeight];")
                    .await
                {
                    Ok(serde_json::Value::Array(size)) if size.len() == 2 => {
                        let width = size[0].as_f64().unwrap_or(1080.0);
                        let height = size[1].as_f64().unwrap_or(720.0);
                        autoscale_zoom(width, height)
                    }
                    _ => autoscale_zoom(1080.0, 720.0),
                }
            } else {
                1.0
            };
            let script = format!(
                r#"(() => {{
    const root = document.documentElement;
    root.classList.toggle("no-anim", {no_anim});
    root.dataset.autoscale = "{autoscale}";
    root.style.zoom = "{zoom}";
    if (!window.__companionFit) {{
        // ui/index.html:18-46 — the zoom formula stays in the DOM layer for
        // resize events; companion_core::shell::autoscale_zoom pins it in tests.
        window.__companionFit = function () {{
            if (root.dataset.autoscale !== "1") {{ root.style.zoom = ""; return; }}
            const w = window.innerWidth, hgt = window.innerHeight;
            const z = (w / 1080) * 0.4 + (hgt / 720) * 0.6;
            root.style.zoom = String(Math.max(1, Math.round(Math.min(2, w / 1080, z) * 100) / 100));
        }};
        window.addEventListener("resize", window.__companionFit);
    }}
}})();"#,
                no_anim = !anim_on,
                autoscale = if autoscale_on { "1" } else { "0" },
                zoom = if autoscale_on {
                    format!("{zoom:.2}")
                } else {
                    String::new()
                },
            );
            let _ = dioxus::document::eval(&script).await;
        });
    });
}
