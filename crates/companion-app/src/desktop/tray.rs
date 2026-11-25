//! What a tray click does. The icon and the menu live in the Windows entry;
//! this only names the two menu entries and maps their ids.

/// Menu id of "Anzeigen".
pub const MENU_SHOW: &str = "show";
/// Menu id of "Beenden".
pub const MENU_QUIT: &str = "quit";

/// A tray action the shell acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    /// Show the window and focus it.
    Show,
    /// Run the quit sequence.
    Quit,
}

/// `id` is the menu entry that was chosen.
pub fn tray_action(id: &str) -> Option<TrayAction> {
    match id {
        MENU_SHOW => Some(TrayAction::Show),
        MENU_QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}
