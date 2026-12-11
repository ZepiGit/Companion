//! Window chrome settings: the animation switch (`uiAnim_v1` → the no-anim
//! class on <html>) and the autoscale (`uiAutoscale_v1` and the `?scale=0|1`
//! override → `data-autoscale` plus the CSS zoom fit). The elements are <html>
//! and <body> attributes that only the document can carry, so the application
//! goes through `document::eval`, mirroring ui/theme.js and the inline script
//! of ui/index.html.

use dioxus::prelude::*;

use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::{anim_enabled, autoscale_enabled, autoscale_zoom};

use crate::state::AppState;

/// Mirrors the selected mode onto `<body data-mode>` (tab-router.js sets
/// `document.body.dataset.mode` at start and on every mode switch); the
/// stylesheet keys the mode specific visibility on it.
pub(crate) fn use_body_mode(state: &AppState) {
    let state = state.clone();
    use_effect(move || {
        let mode = state.mode();
        spawn(async move {
            let _ = dioxus::document::eval(&format!(
                "document.body.dataset.mode = \"{}\";",
                mode.as_str()
            ))
            .await;
        });
    });
}

/// The `?scale=0|1` query flag of the page (theme.js `urlFlag`). The theme and
/// the autoscale switch of the settings both derive the effective value from
/// it, as `autoscaleOn()` feeds both in the old UI. The page's query does not
/// change while the app runs, so it is read once, by [`use_theme`].
#[derive(Clone, Copy)]
pub struct ScaleOverride {
    /// `None` while the page has not answered yet, then `Some(flag)` with the
    /// flag itself `None` when the query carries no override.
    flag: Signal<Option<Option<bool>>>,
}

impl ScaleOverride {
    fn pending() -> Self {
        Self {
            flag: Signal::new(None),
        }
    }

    /// An override that has already been read from the page. Test
    /// scaffolding: production reads the flag from the page itself.
    #[cfg(any(test, feature = "test-support"))]
    pub fn read(flag: Option<bool>) -> Self {
        Self {
            flag: Signal::new(Some(flag)),
        }
    }

    /// The flag once the page answered; reactive, so a reader re-runs on it.
    pub(crate) fn resolved(&self) -> Option<Option<bool>> {
        *self.flag.read()
    }

    /// The override as far as it is known: until the page answered there is
    /// none.
    pub(crate) fn flag(&self) -> Option<bool> {
        self.resolved().flatten()
    }
}

/// Registers the use_effect that re-applies the theme on every store change:
/// boot, own writes and foreign `app-storage-changed` events all move the
/// prefs signal. The store values are read synchronously inside the effect —
/// only synchronous reads register the effect's signal dependency, a spawned
/// task inherits no reactive context — and the derived inputs travel into the
/// application task as owned values. Nothing is applied before the page
/// reported its `?scale` flag, so the first application already carries the
/// effective value.
pub(crate) fn use_theme(state: &AppState) {
    let scale = use_context_provider(ScaleOverride::pending);
    use_hook(|| {
        let mut slot = scale.flag;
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
            slot.set(Some(url_flag));
        })
    });

    let state = state.clone();
    use_effect(move || {
        let Some(url_flag) = scale.resolved() else {
            return;
        };
        let prefs = state.prefs();
        let (anim_on, autoscale_stored) = {
            let store = prefs.read();
            (
                anim_enabled(store.get(PrefKeys::UI_ANIM_V1)),
                store.get(PrefKeys::UI_AUTOSCALE_V1).map(str::to_owned),
            )
        };
        spawn(async move {
            let autoscale_on = autoscale_enabled(url_flag, autoscale_stored.as_deref());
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

/// Keeps `<html lang>` in step with the effective UI language. The old
/// `I18N.apply()` wrote it on every switch (ui/i18n.js:60); the static
/// `lang="en"` in both indexes made `:lang()` selectors wrong and gave screen
/// readers an English voice for German text.
pub(crate) fn use_html_lang(state: &crate::state::AppState) {
    let state = state.clone();
    use_effect(move || {
        let code = state.lang().code();
        let quoted = serde_json::to_string(code).expect("language code serializes");
        // The eval runs on its own; nothing to await here.
        let _ = dioxus::document::eval(&format!("document.documentElement.lang = {quoted};"));
    });
}
