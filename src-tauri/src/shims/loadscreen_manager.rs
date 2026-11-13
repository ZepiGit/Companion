//! Loading-screen session logic, moved to `companion-backend`. The shell calls
//! keep their `AppHandle` signatures; each wrapper hands the managed backend
//! handle to the moved function.
use crate::host::handle;
use companion_backend::state::Lcu;
use tauri::AppHandle;

pub(crate) use companion_backend::loadscreen_manager::enabled;

pub(crate) fn finish_loading(app: &AppHandle) {
    companion_backend::loadscreen_manager::finish_loading(&handle(app));
}

pub(crate) fn start_loading(app: &AppHandle, lcu: &Lcu) {
    companion_backend::loadscreen_manager::start_loading(&handle(app), lcu);
}

pub(crate) fn sync_window(app: &AppHandle) {
    companion_backend::loadscreen_manager::sync_window(&handle(app));
}

pub(crate) fn replay_loading_screen(app: &AppHandle) {
    companion_backend::loadscreen_manager::replay_loading_screen(&handle(app));
}
