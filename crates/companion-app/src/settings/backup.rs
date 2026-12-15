//! The settings backup card: export all stored settings as a JSON file and
//! import one again, merging by default and replacing only after an explicit
//! confirmation. The files are produced and consumed by the page (a download
//! anchor and a file input), the content and the mode by the backend's
//! `export_settings` / `import_settings`; the backend leaves the Riot API key
//! out of the export. The mode and the status texts are
//! `companion_core::settings_model`.

use std::future::Future;

use dioxus::html::FileData;
use dioxus::prelude::*;
use serde_json::{json, Value};

use companion_core::i18n::Lang;
use companion_core::settings_model::{
    export_filename, exported_status, failed_backup_status, import_args, import_mode,
    imported_status, js_string, BackupStatus,
};
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;

use super::{
    browser_confirm, join_card_text, js_string_literal, text, Card, CardCtx, SettingsSignals,
};
use crate::state::AppState;

/// The searchable text of the card.
pub fn card_text(ctx: &CardCtx) -> String {
    let t = |key| text(ctx.lang, key);
    join_card_text(&[
        &t("settings.backup.title"),
        &t("settings.backup.hint"),
        &t("notes.backupHint"),
        &t("settings.backup.export"),
        &t("settings.backup.import"),
        &ctx.backup_status,
    ])
}

/// Saves `content` as a download named by the UTC date of today.
async fn download(content: &str) -> Result<(), String> {
    let stamp = match dioxus::document::eval("return new Date().toISOString();").await {
        Ok(Value::String(stamp)) => stamp,
        Ok(other) => return Err(js_string(&other)),
        Err(error) => return Err(error.to_string()),
    };
    let script = format!(
        r#"const blob = new Blob([{content}], {{ type: "application/json" }});
const url = URL.createObjectURL(blob);
const anchor = document.createElement("a");
anchor.href = url;
anchor.download = {name};
document.body.appendChild(anchor);
anchor.click();
anchor.remove();
URL.revokeObjectURL(url);
return true;"#,
        content = js_string_literal(content),
        name = js_string_literal(&export_filename(&stamp)),
    );
    dioxus::document::eval(&script)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// What the two flows need from the page around them: the language, the
/// confirmation and download of the browser, the status line, and the counter
/// that decides which action may write it.
pub trait BackupSurface {
    fn lang(&self) -> Lang;
    /// Starts an action and invalidates every older one; the number it
    /// returns travels with the action.
    fn begin(&self) -> u64;
    fn is_current(&self, seq: u64) -> bool;
    fn show(&self, status: BackupStatus);
    fn confirm(&self, message: &str) -> impl Future<Output = bool>;
    fn download(&self, content: &str) -> impl Future<Output = Result<(), String>>;
    /// The import wrote the stored settings in one go, without a change
    /// event per key: the page's mirror of the storage takes them over, or
    /// the next edit would save the settings of before the import over them.
    fn settings_imported(&self) -> impl Future<Output = ()>;
}

/// The file of one import. Every import owns the handle it was started with,
/// so a second pick cannot swap the file under a running one.
pub trait PickedFile {
    fn read_text(&self) -> impl Future<Output = Result<String, String>>;
}

/// One export. The download is the work the click asked for and happens even
/// when a newer action took over the status line meanwhile; only the status
/// is withheld then.
pub async fn export<B: Backend, S: BackupSurface>(backend: &B, surface: &S) {
    let seq = surface.begin();
    let status = match backend.invoke(CommandName::ExportSettings, json!({})).await {
        Err(error) => failed_backup_status(surface.lang(), &error),
        Ok(answer) => {
            let content = match answer {
                Value::String(content) => content,
                other => js_string(&other),
            };
            match surface.download(&content).await {
                Ok(()) => exported_status(surface.lang()),
                Err(error) => failed_backup_status(surface.lang(), &error),
            }
        }
    };
    if surface.is_current(seq) {
        surface.show(status);
    }
}

/// One import of a picked file. The confirmed write is sent once whatever
/// happens to the status line; the counter only gates what is shown. Every
/// import that wrote hands the stored settings to the page, the late ones
/// too: the storage changed either way.
pub async fn import<B: Backend, S: BackupSurface, F: PickedFile>(
    backend: &B,
    surface: &S,
    file: &F,
) {
    let seq = surface.begin();
    // Merge is the safe default; replace only after the user confirmed.
    let mode = import_mode(
        surface
            .confirm(&text(surface.lang(), "settings.backup.replacePrompt"))
            .await,
    );
    let status = match file.read_text().await {
        Err(error) => failed_backup_status(surface.lang(), &error),
        Ok(file_text) => match backend
            .invoke(CommandName::ImportSettings, import_args(&file_text, mode))
            .await
        {
            Ok(response) => {
                surface.settings_imported().await;
                imported_status(surface.lang(), &response)
            }
            Err(error) => failed_backup_status(surface.lang(), &error),
        },
    };
    if surface.is_current(seq) {
        surface.show(status);
    }
}

/// The card's page: language from the app state, the status line and the
/// counter as signals of the settings tab.
struct PageSurface {
    state: AppState,
    signals: SettingsSignals,
}

impl BackupSurface for PageSurface {
    fn lang(&self) -> Lang {
        self.state.lang()
    }

    fn begin(&self) -> u64 {
        let mut seq = self.signals.backup_seq;
        let issued = seq.write().begin();
        issued
    }

    fn is_current(&self, seq: u64) -> bool {
        self.signals.backup_seq.peek().is_current(seq)
    }

    fn show(&self, status: BackupStatus) {
        let mut slot = self.signals.backup_status;
        slot.set(Some(status));
    }

    async fn confirm(&self, message: &str) -> bool {
        browser_confirm(message).await
    }

    async fn download(&self, content: &str) -> Result<(), String> {
        download(content).await
    }

    async fn settings_imported(&self) {
        self.state.reload_storage().await;
    }
}

/// A file of the page's file input.
struct DomFile(FileData);

impl PickedFile for DomFile {
    async fn read_text(&self) -> Result<String, String> {
        self.0
            .read_string()
            .await
            .map_err(|error| error.to_string())
    }
}

#[component]
pub fn BackupCard(hidden: bool) -> Element {
    let state = use_context::<AppState>();
    let signals = use_context::<SettingsSignals>();
    let lang = state.lang();
    let status = signals.backup_status.read().clone();
    let export_state = state.clone();
    let import_state = state.clone();

    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.backup.title", {text(lang, "settings.backup.title").as_ref()} }
            p { class: "settings-hint", "data-i18n": "settings.backup.hint", {text(lang, "settings.backup.hint").as_ref()} }
            p { class: "settings-hint", "data-i18n": "notes.backupHint", {text(lang, "notes.backupHint").as_ref()} }
            div { class: "settings-actions settings-control-block",
                button {
                    r#type: "button",
                    id: "settings-export",
                    class: "btn secondary",
                    "data-i18n": "settings.backup.export",
                    onclick: move |_| {
                        let state = export_state.clone();
                        dioxus::core::spawn_forever(async move {
                            let backend = state.backend();
                            export(&*backend, &PageSurface { state, signals }).await;
                        });
                    },
                    {text(lang, "settings.backup.export").as_ref()}
                }
                button {
                    r#type: "button",
                    id: "settings-import",
                    class: "btn secondary",
                    "data-i18n": "settings.backup.import",
                    onclick: move |_| {
                        let _ = dioxus::document::eval(
                            r#"document.getElementById("settings-import-file")?.click();"#,
                        );
                    },
                    {text(lang, "settings.backup.import").as_ref()}
                }
                span {
                    id: "settings-backup-status",
                    class: "status-text",
                    role: "status",
                    aria_live: "polite",
                    style: status.as_ref().map(|status| format!("color: {}", status.color())),
                    {status.as_ref().map(|status| status.text.clone()).unwrap_or_default()}
                }
            }
            input {
                r#type: "file",
                id: "settings-import-file",
                accept: "application/json,.json",
                hidden: true,
                onchange: move |event| {
                    // The file is taken from this very event, so the import
                    // keeps it however the input changes afterwards.
                    let Some(file) = event.files().into_iter().next() else {
                        return;
                    };
                    // Let the same file be picked again.
                    let _ = dioxus::document::eval(
                        r#"const input = document.getElementById("settings-import-file"); if (input) input.value = "";"#,
                    );
                    let state = import_state.clone();
                    dioxus::core::spawn_forever(async move {
                        let backend = state.backend();
                        import(&*backend, &PageSurface { state, signals }, &DomFile(file)).await;
                    });
                },
            }
        }
    }
}
