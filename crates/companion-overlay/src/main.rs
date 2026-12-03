//! Thin development binary: `companion-overlay.exe` for local runs.
//!
//! The whole command-line surface lives in the library
//! (`companion_overlay::cli`), because the single shipped Windows exe serves
//! the same CLI as the `overlay` subcommand of `lol-companion.exe`. This bin
//! exists so dev builds and CI can start the overlay without the app shell;
//! it stays console-subsystem so its reports land in the calling terminal.

fn main() -> eframe::Result<()> {
    companion_overlay::cli::run(std::env::args().skip(1))
}
