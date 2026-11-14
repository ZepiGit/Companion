//! The game-config card: the only writer of the League `game.cfg` on the app
//! side. Check, apply-borderless and restore run exclusively after a click of
//! their own button; the restore asks first. The flow is a plain async
//! function over the `Backend` seam and a small surface (status line,
//! dialogs), so the click-flow tests run it against fakes without a browser.
//! The decisions (status texts, tones, the busy gate) come from
//! `companion_core::settings_model`.

use std::future::Future;

use companion_core::i18n::{t, Lang};
use companion_core::settings_model::{
    apply_status, busy_status, check_step, failed_status, found_status, restored_status, BusyGate,
    CheckStep, ConfigStatus,
};
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use serde_json::{json, Value};

/// The three buttons of the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigAction {
    Check,
    Apply,
    Restore,
}

/// What the flow needs from the page around it: the current language, the
/// status line with the busy state of the three buttons, and the two browser
/// dialogs.
pub trait ConfigSurface {
    fn lang(&self) -> Lang;
    /// Shows a status; `busy` locks the three buttons and marks the line busy.
    fn show(&self, status: &ConfigStatus, busy: bool);
    fn confirm(&self, message: &str) -> impl Future<Output = bool>;
    fn alert(&self, message: &str) -> impl Future<Output = ()>;
}

/// Runs one click. An action while another runs is ignored; the restore asks
/// first and sends nothing when the user cancels. Apply and restore repeat
/// their final status in a dialog, like the old UI.
pub async fn run_action<B: Backend, S: ConfigSurface>(
    backend: &B,
    surface: &S,
    gate: &BusyGate,
    action: ConfigAction,
) {
    if gate.is_busy() {
        return;
    }
    if action == ConfigAction::Restore
        && !surface
            .confirm(&t("fullscreen.restoreConfirm", surface.lang()))
            .await
    {
        return;
    }
    if !gate.try_enter() {
        return;
    }
    surface.show(&busy_status(), true);
    let status = match action {
        ConfigAction::Check => check(backend).await,
        ConfigAction::Apply => apply(backend).await,
        ConfigAction::Restore => restore(backend).await,
    };
    gate.leave();
    surface.show(&status, false);
    if action != ConfigAction::Check {
        surface.alert(&status.render(surface.lang())).await;
    }
}

async fn call<B: Backend>(backend: &B, cmd: CommandName) -> Result<Value, String> {
    backend.invoke(cmd, json!({})).await
}

async fn check<B: Backend>(backend: &B) -> ConfigStatus {
    match call(backend, CommandName::CheckGameConfig).await {
        Err(error) => failed_status(error),
        Ok(answer) => match check_step(&answer) {
            CheckStep::Done(status) => status,
            // The window mode is asked only after an explicit `true`.
            CheckStep::AskMode => match call(backend, CommandName::GetGameWindowMode).await {
                Ok(mode) => found_status(&mode),
                Err(error) => failed_status(error),
            },
        },
    }
}

async fn apply<B: Backend>(backend: &B) -> ConfigStatus {
    match call(backend, CommandName::SetBorderlessWindowed).await {
        Ok(answer) => apply_status(&answer),
        Err(error) => failed_status(error),
    }
}

async fn restore<B: Backend>(backend: &B) -> ConfigStatus {
    match call(backend, CommandName::RestoreGameConfig).await {
        Ok(_) => restored_status(),
        Err(error) => failed_status(error),
    }
}
