//! The import box of the builds tab: pasted item names (one per line) or a
//! League item-set JSON replace the items of the active build
//! (`parseBuildInput` and the `build-import` handler of ui/main.js). The
//! parsing is `companion_core::builds_model::parse_import`; the export forms
//! (`export_text`, `export_item_set`) live next to it in the model.

use companion_core::builds_model::{parse_import, BuildAction};
use dioxus::prelude::*;

use super::{show_toast, BuildsCtx};
use crate::i18n_ctx;

#[component]
pub fn ImportBox() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let mut text = use_signal(String::new);
    let import_ctx = ctx.clone();
    rsx! {
        details { class: "import-box",
            summary { "data-i18n": "builds.import", {i18n_ctx::tr(lang, "builds.import").as_ref()} }
            textarea {
                id: "build-input",
                rows: "4",
                placeholder: "One item per line",
                value: "{text}",
                oninput: move |event| text.set(event.value()),
            }
            div { class: "btn-row",
                button {
                    id: "build-import",
                    "data-i18n": "builds.importBtn",
                    onclick: move |_| {
                        let ctx = import_ctx.clone();
                        let ids = {
                            let db = ctx.db.read();
                            db.as_ref()
                                .map(|db| parse_import(&db.0, &ctx.item_context(), &text.read()).ids)
                                .unwrap_or_default()
                        };
                        let champion = ctx.champion_id();
                        let (Some(champion), false) = (champion, ids.is_empty()) else {
                            show_toast(ctx.lang(), "builds.importFailed");
                            return;
                        };
                        ctx.dispatch(BuildAction::ImportItems { champion, ids });
                        show_toast(ctx.lang(), "builds.importedToast");
                        text.set(String::new());
                    },
                    {i18n_ctx::tr(lang, "builds.importBtn").as_ref()}
                }
            }
        }
    }
}
