use companion_app::desktop::{boot_failure_text, quit_steps, QuitStep};

#[test]
fn quit_hides_the_window_and_ends_the_tray_and_overlay_before_flushing() {
    let steps = quit_steps();
    for step in [
        QuitStep::HideWindow,
        QuitStep::RemoveTray,
        QuitStep::EndOverlay,
        QuitStep::Flush,
        QuitStep::Exit,
    ] {
        assert_eq!(
            steps.iter().filter(|&&actual| actual == step).count(),
            1,
            "{step:?} must run exactly once"
        );
    }
    assert_eq!(steps.first(), Some(&QuitStep::HideWindow));
    assert_eq!(steps.last(), Some(&QuitStep::Exit));
    let mut tray_removed = false;
    let mut overlay_ended = false;
    let mut flushed = false;
    for step in steps {
        match step {
            QuitStep::HideWindow => {}
            QuitStep::RemoveTray => tray_removed = true,
            QuitStep::EndOverlay => overlay_ended = true,
            QuitStep::Flush => {
                assert!(
                    tray_removed,
                    "the tray must disappear before the cache flush"
                );
                assert!(overlay_ended, "the overlay must end before the cache flush");
                flushed = true;
            }
            QuitStep::Exit => assert!(flushed, "exit must wait for the cache flush"),
        }
    }
}

#[test]
fn boot_failure_dialog_includes_the_error() {
    let error = "WebView2 profile directory could not be created: access denied";
    let text = boot_failure_text(error);
    assert!(text.ends_with(error));
    assert_eq!(text.matches(error).count(), 1);
}

#[test]
fn boot_failure_dialog_explains_the_failure_even_without_error_details() {
    let text = boot_failure_text("");
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("LoL Companion could not start."));
    assert_eq!(lines.next(), Some("LoL Companion konnte nicht starten."));
}
