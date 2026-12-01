//! The overlay window and the loading-screen window as the window logic sees
//! them, and the overlay process's copy of both.
//!
//! `overlay_window` and the Win32 layer (`companion-win`) decide when the
//! overlay is shown, placed, made interactive or put back on top; they act
//! through [`OverlayWindows`]. Two renderers stand behind it. While the webview
//! renderer is active, the shell implements the trait over its own window.
//! Once the overlay process paints (`overlayRenderer_v1 = "native"`), the same
//! calls go to [`NativeWindows`]: it keeps the state of both windows, and the
//! overlay host sends every change to the child as a `Window` message. The
//! child applies a message as a whole (rect, visibility, click-through) and
//! re-asserts its hardening and the topmost band each time, so no anchor
//! window has to be mirrored.

use crate::host::{LoadingTarget, LoadingTargetProbe, LoadscreenWindow};
use companion_ipc::protocol::{Message, WindowRect, WindowTarget};
use futures_util::future::Either;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::watch;

/// The overlay window operations the window logic needs. Each method is one
/// window call of the renderer behind it, made in the caller's order; no
/// decision lives in an implementation.
pub trait OverlayWindows: Send + Sync {
    /// Whether the overlay window exists.
    fn exists(&self) -> bool;
    /// `None` when the state cannot be read.
    fn is_visible(&self) -> Option<bool>;
    /// Outer position and size in physical pixels, as the anchor mirror read
    /// them; `None` when they cannot be read.
    fn outer_position(&self) -> Option<(i32, i32)>;
    fn outer_size(&self) -> Option<(u32, u32)>;
    fn set_position(&self, x: i32, y: i32);
    fn set_size(&self, width: u32, height: u32);
    /// An unfocusable window never takes focus away from the game.
    fn set_focusable(&self, focusable: bool);
    /// While on, clicks pass through to the window below.
    fn set_ignore_cursor_events(&self, ignore: bool);
    fn show(&self);
    fn hide(&self);
    /// Takes the overlay out of the topmost band and puts it back on top: the
    /// game render window makes itself topmost and would cover it.
    fn reassert_topmost(&self);
    /// Move mode takes input; otherwise clicks pass through and focus is never
    /// taken.
    fn set_interactive(&self, interactive: bool) {
        self.set_focusable(interactive);
        self.set_ignore_cursor_events(!interactive);
    }
    /// Win32 handle of the overlay or the loading-screen window, for the
    /// hardening and the fullscreen check. `None` when this side does not own
    /// the window.
    fn hwnd(&self, target: WindowTarget) -> Option<isize>;
    /// Bounds (x, y, width, height in physical px) of the primary monitor, the
    /// overlay's place while League is not found.
    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)>;
}

/// One window of the overlay process as the window logic last left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowState {
    pub visible: bool,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub focusable: bool,
    pub ignore_cursor_events: bool,
}

impl WindowState {
    /// The child takes input only while the window may take focus and lets no
    /// click through. The window logic sets both together (move mode), and the
    /// loading screen always passes clicks through.
    pub fn interactive(&self) -> bool {
        self.focusable && !self.ignore_cursor_events
    }

    /// The `Window` message that puts the child's window into this state.
    pub fn message(&self, target: WindowTarget) -> Message {
        Message::Window {
            target,
            visible: self.visible,
            rect: WindowRect {
                x: self.x,
                y: self.y,
                width: self.width,
                height: self.height,
            },
            interactive: self.interactive(),
        }
    }

    /// Hidden, unfocusable, at the size the shell configures for the window
    /// (`tauri.conf.json`), until the window logic first places it.
    fn hidden(width: u32, height: u32) -> Self {
        Self {
            visible: false,
            x: 0,
            y: 0,
            width,
            height,
            focusable: false,
            ignore_cursor_events: false,
        }
    }
}

/// A shell window's state as the anchor mirror read it: visibility, outer
/// position and size, and whether it takes input (the overlay in move mode;
/// the loading screen never). `None` when the geometry cannot be read, like an
/// anchor the mirror skipped.
pub(crate) fn shell_state(
    visible: Option<bool>,
    position: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    interactive: bool,
) -> Option<WindowState> {
    let (x, y) = position?;
    let (width, height) = size?;
    Some(WindowState {
        visible: visible.unwrap_or(false),
        x,
        y,
        width,
        height,
        focusable: interactive,
        ignore_cursor_events: !interactive,
    })
}

/// One window of the overlay process. Every change of its state reaches the
/// overlay host's session; a session that starts later gets the current state
/// first.
pub struct NativeWindow {
    state: watch::Sender<WindowState>,
}

impl NativeWindow {
    fn new(initial: WindowState) -> Self {
        Self {
            state: watch::Sender::new(initial),
        }
    }

    /// The state the window logic last left the window in.
    pub fn state(&self) -> WindowState {
        *self.state.borrow()
    }

    /// Applies `change` and notifies the session only when the state changed,
    /// like the per-change messages the child got before.
    fn update(&self, change: impl FnOnce(&mut WindowState)) {
        self.state.send_if_modified(|state| {
            let before = *state;
            change(state);
            *state != before
        });
    }
}

impl OverlayWindows for NativeWindow {
    /// The window logic always has the overlay process's window to act on; a
    /// child that is not connected yet gets the state when its session starts.
    fn exists(&self) -> bool {
        true
    }

    fn is_visible(&self) -> Option<bool> {
        Some(self.state().visible)
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        let state = self.state();
        Some((state.x, state.y))
    }

    fn outer_size(&self) -> Option<(u32, u32)> {
        let state = self.state();
        Some((state.width, state.height))
    }

    fn set_position(&self, x: i32, y: i32) {
        self.update(|state| {
            state.x = x;
            state.y = y;
        });
    }

    fn set_size(&self, width: u32, height: u32) {
        self.update(|state| {
            state.width = width;
            state.height = height;
        });
    }

    fn set_focusable(&self, focusable: bool) {
        self.update(|state| state.focusable = focusable);
    }

    fn set_ignore_cursor_events(&self, ignore: bool) {
        self.update(|state| state.ignore_cursor_events = ignore);
    }

    fn show(&self) {
        self.update(|state| state.visible = true);
    }

    fn hide(&self) {
        self.update(|state| state.visible = false);
    }

    /// The child re-asserts the topmost band with every message it applies, so
    /// the current state goes out again even when nothing changed.
    fn reassert_topmost(&self) {
        self.state.send_modify(|_| {});
    }

    /// The child owns its windows; their handles are not known on this side.
    fn hwnd(&self, _target: WindowTarget) -> Option<isize> {
        None
    }

    /// There is no monitor API here; the switch asks the shell.
    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        None
    }
}

/// Both windows of the overlay process, and whether the window logic drives
/// them. Inactive until the overlay host starts the native renderer; until then
/// every call goes to the shell's windows, exactly as before.
pub struct NativeWindows {
    active: AtomicBool,
    pub overlay: NativeWindow,
    pub loadscreen: NativeWindow,
}

impl Default for NativeWindows {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            overlay: NativeWindow::new(WindowState::hidden(1920, 1080)),
            loadscreen: NativeWindow::new(WindowState::hidden(800, 600)),
        }
    }
}

/// The `Window` messages for the overlay host's session.
pub type WindowMessages = Pin<Box<dyn futures_util::Stream<Item = Message> + Send>>;

impl NativeWindows {
    /// From now on the window logic drives the overlay process's windows. The
    /// switch is one-way: the renderer is chosen once per launch.
    pub fn activate(&self) {
        self.active.store(true, Ordering::Release);
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// Takes over the shell windows' current state and sends it right away
    /// (the child re-asserts topmost with it), then lets the window logic drive
    /// the overlay process's windows, as [`NativeWindows::activate`]. A window
    /// given as `None` keeps its state.
    pub fn activate_with(&self, overlay: Option<WindowState>, loadscreen: Option<WindowState>) {
        for (window, state) in [(&self.overlay, overlay), (&self.loadscreen, loadscreen)] {
            if let Some(state) = state {
                window.state.send_modify(|current| *current = state);
            }
        }
        self.activate();
    }

    /// Every change of either window from now on, as the `Window` message the
    /// child applies, starting with the current state of both. Changes that
    /// follow each other faster than the session sends collapse into the
    /// latest state, which is what the child shows anyway.
    pub fn messages(&self) -> WindowMessages {
        let mut overlay = self.overlay.state.subscribe();
        let mut loadscreen = self.loadscreen.state.subscribe();
        overlay.mark_changed();
        loadscreen.mark_changed();
        Box::pin(futures_util::stream::unfold(
            (overlay, loadscreen),
            |(mut overlay, mut loadscreen)| async move {
                let target = {
                    let overlay_changed = std::pin::pin!(overlay.changed());
                    let loadscreen_changed = std::pin::pin!(loadscreen.changed());
                    match futures_util::future::select(overlay_changed, loadscreen_changed).await {
                        Either::Left((changed, _)) => {
                            changed.ok()?;
                            WindowTarget::Overlay
                        }
                        Either::Right((changed, _)) => {
                            changed.ok()?;
                            WindowTarget::Loadscreen
                        }
                    }
                };
                let state = match target {
                    WindowTarget::Overlay => *overlay.borrow_and_update(),
                    WindowTarget::Loadscreen => *loadscreen.borrow_and_update(),
                };
                Some((state.message(target), (overlay, loadscreen)))
            },
        ))
    }
}

/// The overlay window the window logic acts on: the shell's window while the
/// webview renderer is active, the overlay process's window once it paints.
/// The choice is made when the switch is built, so one batch of calls never
/// splits between the two.
pub(crate) struct OverlaySwitch<'a> {
    pub(crate) shell: &'a dyn OverlayWindows,
    pub(crate) native: Option<&'a NativeWindow>,
}

impl OverlaySwitch<'_> {
    fn active(&self) -> &dyn OverlayWindows {
        match self.native {
            Some(native) => native,
            None => self.shell,
        }
    }
}

impl OverlayWindows for OverlaySwitch<'_> {
    fn exists(&self) -> bool {
        self.active().exists()
    }
    fn is_visible(&self) -> Option<bool> {
        self.active().is_visible()
    }
    fn outer_position(&self) -> Option<(i32, i32)> {
        self.active().outer_position()
    }
    fn outer_size(&self) -> Option<(u32, u32)> {
        self.active().outer_size()
    }
    fn set_position(&self, x: i32, y: i32) {
        self.active().set_position(x, y);
    }
    fn set_size(&self, width: u32, height: u32) {
        self.active().set_size(width, height);
    }
    fn set_focusable(&self, focusable: bool) {
        self.active().set_focusable(focusable);
    }
    fn set_ignore_cursor_events(&self, ignore: bool) {
        self.active().set_ignore_cursor_events(ignore);
    }
    fn show(&self) {
        self.active().show();
    }
    fn hide(&self) {
        self.active().hide();
    }
    fn reassert_topmost(&self) {
        self.active().reassert_topmost();
    }
    fn set_interactive(&self, interactive: bool) {
        self.active().set_interactive(interactive);
    }
    fn hwnd(&self, target: WindowTarget) -> Option<isize> {
        self.active().hwnd(target)
    }
    /// The monitor layout is not window state; only the shell can read it.
    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        self.shell.primary_monitor()
    }
}

/// The loading-screen window counterpart of [`OverlaySwitch`]. The probe looks
/// for the game's window, not one of ours, so it always stays with the shell.
pub(crate) struct LoadscreenSwitch<'a> {
    pub(crate) shell: &'a dyn LoadscreenWindow,
    pub(crate) native: Option<&'a NativeWindow>,
}

impl LoadscreenWindow for LoadscreenSwitch<'_> {
    fn probe_loading_target(&self, previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        self.shell.probe_loading_target(previous)
    }
    fn exists(&self) -> bool {
        match self.native {
            Some(native) => native.exists(),
            None => self.shell.exists(),
        }
    }
    fn outer_position(&self) -> Option<(i32, i32)> {
        match self.native {
            Some(native) => {
                let state = native.state();
                Some((state.x, state.y))
            }
            None => self.shell.outer_position(),
        }
    }
    fn inner_size(&self) -> Option<(u32, u32)> {
        match self.native {
            Some(native) => {
                let state = native.state();
                Some((state.width, state.height))
            }
            None => self.shell.inner_size(),
        }
    }
    fn outer_size(&self) -> Option<(u32, u32)> {
        match self.native {
            Some(native) => native.outer_size(),
            None => self.shell.outer_size(),
        }
    }
    fn is_visible(&self) -> Option<bool> {
        match self.native {
            Some(native) => native.is_visible(),
            None => self.shell.is_visible(),
        }
    }
    fn set_position(&self, x: i32, y: i32) {
        match self.native {
            Some(native) => native.set_position(x, y),
            None => self.shell.set_position(x, y),
        }
    }
    fn set_size(&self, width: u32, height: u32) {
        match self.native {
            Some(native) => native.set_size(width, height),
            None => self.shell.set_size(width, height),
        }
    }
    fn set_ignore_cursor_events(&self, ignore: bool) {
        match self.native {
            Some(native) => native.set_ignore_cursor_events(ignore),
            None => self.shell.set_ignore_cursor_events(ignore),
        }
    }
    fn show(&self) -> Result<(), String> {
        match self.native {
            Some(native) => {
                native.show();
                Ok(())
            }
            None => self.shell.show(),
        }
    }
    fn hide(&self) {
        match self.native {
            Some(native) => native.hide(),
            None => self.shell.hide(),
        }
    }
    fn reassert_topmost(&self) {
        match self.native {
            Some(native) => native.reassert_topmost(),
            None => self.shell.reassert_topmost(),
        }
    }
    /// The child hardens its window again with every message it applies, so
    /// there is nothing to reassert from here.
    fn reassert_hardening(&self) {
        if self.native.is_none() {
            self.shell.reassert_hardening();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::{FakeHost, FakeWindow, Log};
    use crate::host::{Handle, RectPx};
    use crate::overlay_window;
    use companion_ipc::protocol::{ClientSession, ServerSession, WindowStream};
    use futures_util::{FutureExt, StreamExt};
    use serde_json::{json, Value};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};

    const MONITOR: RectPx = RectPx {
        left: -2560,
        top: 0,
        right: 0,
        bottom: 1440,
    };
    const PRIMARY: (i32, i32, u32, u32) = (0, 0, 1920, 1080);
    /// A message that does not come within this time never comes; the test
    /// fails instead of hanging.
    const WAIT: std::time::Duration = std::time::Duration::from_secs(2);

    async fn next_message(messages: &mut WindowMessages) -> Message {
        tokio::time::timeout(WAIT, messages.next())
            .await
            .expect("a window message arrives in time")
            .expect("the stream stays open")
    }

    /// A fake shell with League in front, on a known monitor, during a game.
    struct Shell {
        app: Handle,
        host_log: Log,
        overlay_log: Log,
        shell_overlay: Arc<Mutex<Option<WindowState>>>,
        monitor: Arc<Mutex<Option<RectPx>>>,
    }

    fn shell(native: bool) -> Shell {
        shell_with(native, FakeWindow::default())
    }

    fn shell_with(native: bool, loadscreen: FakeWindow) -> Shell {
        let (mut host, host_log) = FakeHost::new(loadscreen);
        host.foreground.store(true, Ordering::Release);
        *host.monitor.lock().unwrap() = Some(MONITOR);
        host.overlay.primary = Some(PRIMARY);
        let overlay_log = host.overlay.log.clone();
        let shell_overlay = host.overlay.state.clone();
        let monitor = host.monitor.clone();
        let app = Handle::new(host, tokio::runtime::Handle::current());
        app.backend().state.in_game.store(true, Ordering::Release);
        if native {
            app.backend().native_windows.activate();
        }
        Shell {
            app,
            host_log,
            overlay_log,
            shell_overlay,
            monitor,
        }
    }

    fn calls(log: &Log) -> Vec<String> {
        log.lock().unwrap().clone()
    }

    /// The fields of a `Window` message, comparable.
    fn window(message: &Message) -> (WindowTarget, bool, WindowRect, bool) {
        match message {
            Message::Window {
                target,
                visible,
                rect,
                interactive,
            } => (*target, *visible, *rect, *interactive),
            other => panic!("not a window message: {other:?}"),
        }
    }

    /// What the removed anchor mirror read from the shell's overlay window and
    /// sent to the child: visibility and outer geometry of the window, and
    /// interactivity from the move-mode flag.
    fn mirrored(shell: &Shell) -> (WindowTarget, bool, WindowRect, bool) {
        let anchor = shell
            .shell_overlay
            .lock()
            .unwrap()
            .expect("the anchor was placed");
        (
            WindowTarget::Overlay,
            anchor.visible,
            WindowRect {
                x: anchor.x,
                y: anchor.y,
                width: anchor.width,
                height: anchor.height,
            },
            shell
                .app
                .backend()
                .state
                .overlay_move_mode
                .load(Ordering::Acquire),
        )
    }

    fn native_overlay(shell: &Shell) -> (WindowTarget, bool, WindowRect, bool) {
        window(
            &shell
                .app
                .backend()
                .native_windows
                .overlay
                .state()
                .message(WindowTarget::Overlay),
        )
    }

    /// The steps the window logic takes over a session: a game in front, move
    /// mode on and off, a topmost reassert, the game ending, then a preview
    /// while League is gone (primary monitor fallback).
    fn run_scenario(shell: &Shell, mut after_each: impl FnMut(&str)) {
        let app = &shell.app;
        let state = app.backend().state;
        overlay_window::show_overlay(app);
        after_each("show in game");
        state.set_overlay_move(true);
        overlay_window::show_overlay(app);
        overlay_window::set_overlay_interactive(app);
        after_each("move mode on");
        state.set_overlay_move(false);
        overlay_window::set_overlay_interactive(app);
        after_each("move mode off");
        overlay_window::assert_overlay_on_top(app);
        after_each("topmost reassert");
        state.in_game.store(false, Ordering::Release);
        overlay_window::hide_overlay(app);
        after_each("game over");
        *shell.monitor.lock().unwrap() = None;
        state.set_overlay_preview(true);
        overlay_window::show_overlay(app);
        after_each("preview without League");
    }

    #[tokio::test]
    async fn the_webview_renderer_gets_the_shell_window_calls_in_their_old_order() {
        let shell = shell(false);
        overlay_window::show_overlay(&shell.app);
        assert_eq!(
            calls(&shell.overlay_log),
            [
                "set_position(-2560,0)",
                "set_size(2560,1440)",
                "set_focusable(false)",
                "show",
                "set_ignore_cursor_events(true)",
            ]
        );
        assert_eq!(
            calls(&shell.host_log).last().map(String::as_str),
            Some("host.reassert_hardening"),
            "the hardening runs after the window change, on the UI thread"
        );
        let native = shell.app.backend().native_windows;
        assert_eq!(
            native.overlay.state(),
            WindowState::hidden(1920, 1080),
            "the overlay process's window stays untouched"
        );

        overlay_window::set_overlay_interactive(&shell.app);
        overlay_window::assert_overlay_on_top(&shell.app);
        overlay_window::hide_overlay(&shell.app);
        assert_eq!(
            calls(&shell.overlay_log)[5..],
            [
                "set_focusable(false)",
                "set_ignore_cursor_events(true)",
                "reassert_topmost",
            ],
            "hide is a no-op while the overlay should be visible, as before"
        );
    }

    #[tokio::test]
    async fn the_native_renderer_takes_every_window_call_and_the_shell_window_none() {
        let shell = shell(true);
        run_scenario(&shell, |_| {});
        assert_eq!(
            calls(&shell.overlay_log),
            ["primary_monitor"],
            "only the monitor lookup still asks the shell"
        );
        assert!(shell.shell_overlay.lock().unwrap().is_none());
        assert_eq!(
            native_overlay(&shell),
            (
                WindowTarget::Overlay,
                true,
                WindowRect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                false,
            )
        );
    }

    /// The overlay process gets, after every step, the window the anchor mirror
    /// would have sent: same rect, visibility and interactivity. The child adds
    /// topmost and NOACTIVATE from `interactive` on every message, as before.
    #[tokio::test]
    async fn the_overlay_process_gets_the_window_states_the_anchor_mirror_sent() {
        let webview = shell(false);
        let native = shell(true);
        let mut expected = Vec::new();
        run_scenario(&webview, |step| {
            expected.push((step.to_owned(), mirrored(&webview)))
        });
        let mut actual = Vec::new();
        run_scenario(&native, |step| {
            actual.push((step.to_owned(), native_overlay(&native)))
        });
        assert_eq!(actual, expected);
        assert!(
            expected.iter().any(|(_, window)| window.3) && expected.iter().any(|(_, w)| !w.1),
            "the scenario covers an interactive and a hidden window"
        );
    }

    #[tokio::test]
    async fn a_changed_window_goes_out_once_and_a_topmost_reassert_goes_out_again() {
        let shell = shell(true);
        let mut messages = shell.app.backend().native_windows.messages();
        let first = window(&next_message(&mut messages).await);
        let second = window(&next_message(&mut messages).await);
        // A session starts from the current state of both windows: hidden and
        // click-through, as the anchors were before the window logic placed
        // them (the mirror sent their move-mode flag, off at that point).
        assert_eq!(
            [first, second],
            [
                (
                    WindowTarget::Overlay,
                    false,
                    WindowRect {
                        x: 0,
                        y: 0,
                        width: 1920,
                        height: 1080,
                    },
                    false,
                ),
                (
                    WindowTarget::Loadscreen,
                    false,
                    WindowRect {
                        x: 0,
                        y: 0,
                        width: 800,
                        height: 600,
                    },
                    false,
                ),
            ]
        );
        assert!(messages.next().now_or_never().is_none());

        overlay_window::show_overlay(&shell.app);
        let shown = window(&next_message(&mut messages).await);
        assert_eq!((shown.0, shown.1), (WindowTarget::Overlay, true));
        while let Some(Some(message)) = messages.next().now_or_never() {
            assert_eq!(window(&message), shown, "only the final state follows");
        }

        overlay_window::show_overlay(&shell.app);
        assert!(
            messages.next().now_or_never().is_none(),
            "an unchanged window sends nothing"
        );
        overlay_window::assert_overlay_on_top(&shell.app);
        assert_eq!(
            window(&next_message(&mut messages).await),
            shown,
            "the child re-asserts topmost on the resent state"
        );
    }

    #[tokio::test]
    async fn the_loading_screen_follows_the_switch_and_the_probe_stays_with_the_shell() {
        for native in [false, true] {
            let log = Log::default();
            let (host, _) = FakeHost::new(FakeWindow {
                log: log.clone(),
                ..FakeWindow::default()
            });
            let app = Handle::new(host, tokio::runtime::Handle::current());
            if native {
                app.backend().native_windows.activate();
            }
            let w = app.loadscreen_window();
            let _ = w.probe_loading_target(None);
            w.set_position(-1280, 40);
            w.set_size(1280, 720);
            w.set_ignore_cursor_events(true);
            w.show().unwrap();
            w.reassert_topmost();
            w.reassert_hardening();
            let loadscreen = app.backend().native_windows.loadscreen.state();
            if native {
                assert_eq!(calls(&log), ["probe_loading_target"]);
                assert_eq!(w.outer_position(), Some((-1280, 40)));
                assert_eq!(w.inner_size(), Some((1280, 720)));
                assert_eq!(w.is_visible(), Some(true));
                assert_eq!(
                    window(&loadscreen.message(WindowTarget::Loadscreen)),
                    (
                        WindowTarget::Loadscreen,
                        true,
                        WindowRect {
                            x: -1280,
                            y: 40,
                            width: 1280,
                            height: 720,
                        },
                        false,
                    )
                );
            } else {
                assert_eq!(
                    calls(&log),
                    [
                        "probe_loading_target",
                        "set_position(-1280,40)",
                        "set_size(1280,720)",
                        "set_ignore_cursor_events(true)",
                        "show",
                        "reassert_topmost",
                        "reassert_hardening",
                    ]
                );
                assert_eq!(loadscreen, WindowState::hidden(800, 600));
            }
        }
    }

    #[tokio::test]
    async fn only_the_shell_windows_have_handles_and_the_monitor_comes_from_the_shell() {
        let webview = shell(false);
        let windows = webview.app.overlay_windows();
        assert_eq!(windows.hwnd(WindowTarget::Overlay), Some(1));
        assert_eq!(windows.hwnd(WindowTarget::Loadscreen), Some(2));
        drop(windows);
        let native = shell(true);
        let windows = native.app.overlay_windows();
        assert_eq!(windows.hwnd(WindowTarget::Overlay), None);
        assert_eq!(windows.hwnd(WindowTarget::Loadscreen), None);
        assert_eq!(windows.primary_monitor(), Some(PRIMARY));
    }

    /// The real path to the child: the overlay host hands `messages()` to
    /// `serve_with_windows`, and the overlay process reads them from its
    /// session's window stream.
    #[tokio::test]
    async fn window_changes_reach_the_overlay_process_over_a_session() {
        let shell = shell(true);
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let windows = shell.app.backend().native_windows.messages();
        tokio::spawn(async move {
            let session = ServerSession::new(server_io).await.unwrap();
            session
                .serve_with_windows(
                    |_cmd: String, _args: Value| async { Ok::<_, String>(json!({})) },
                    futures_util::stream::pending(),
                    windows,
                )
                .await
        });
        let client = ClientSession::new(client_io).await.unwrap();
        let mut stream = client.windows().unwrap();
        async fn next(stream: &mut WindowStream) -> (WindowTarget, bool, WindowRect, bool) {
            let message = tokio::time::timeout(WAIT, stream.next())
                .await
                .expect("a window message arrives in time")
                .expect("the session stays open")
                .expect("the message decodes");
            (
                message.target,
                message.visible,
                message.rect,
                message.interactive,
            )
        }
        assert_eq!(next(&mut stream).await.0, WindowTarget::Overlay);
        assert_eq!(next(&mut stream).await.0, WindowTarget::Loadscreen);

        overlay_window::show_overlay(&shell.app);
        let mut shown = next(&mut stream).await;
        while !shown.1 {
            shown = next(&mut stream).await;
        }
        assert_eq!(
            shown,
            (
                WindowTarget::Overlay,
                true,
                WindowRect {
                    x: -2560,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                false,
            )
        );
        shell
            .app
            .backend()
            .state
            .in_game
            .store(false, Ordering::Release);
        overlay_window::hide_overlay(&shell.app);
        assert!(!next(&mut stream).await.1);
    }

    /// The delayed switch from the webview to the native renderer: the overlay
    /// already shows on the League monitor left of the primary one, and the
    /// loading screen is up. The child gets exactly that state (what the anchor
    /// mirror sent when its session started), before the shell's windows are
    /// hidden, and the window logic drives the child from then on.
    #[tokio::test]
    async fn switching_to_the_native_renderer_hands_over_the_windows_as_they_are() {
        let shell = shell_with(
            false,
            FakeWindow {
                position: Some((-2400, 100)),
                size: Some((1600, 900)),
                visible: Some(true),
                ..FakeWindow::default()
            },
        );
        overlay_window::show_overlay(&shell.app);
        let mirror = mirrored(&shell);
        let native = shell.app.backend().native_windows;
        let mut messages = native.messages();
        next_message(&mut messages).await;
        next_message(&mut messages).await;

        shell.app.activate_native_windows().unwrap();

        assert!(native.is_active());
        let overlay = window(&next_message(&mut messages).await);
        assert_eq!(overlay, mirror);
        assert_eq!(
            overlay,
            (
                WindowTarget::Overlay,
                true,
                WindowRect {
                    x: -2560,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                false,
            )
        );
        assert_eq!(
            window(&next_message(&mut messages).await),
            (
                WindowTarget::Loadscreen,
                true,
                WindowRect {
                    x: -2400,
                    y: 100,
                    width: 1600,
                    height: 900,
                },
                false,
            )
        );
        // Read first, hidden afterwards: the shell windows are hidden now, the
        // child got them visible.
        assert_eq!(
            calls(&shell.overlay_log).last().map(String::as_str),
            Some("hide")
        );
        assert!(!shell.shell_overlay.lock().unwrap().unwrap().visible);
        let host_calls = calls(&shell.host_log);
        assert_eq!(
            host_calls[host_calls.len() - 2..],
            ["run_on_main_thread", "hide"],
            "the switch runs on the UI thread and hides the loading screen last"
        );

        // The window logic now drives the child: a topmost reassert resends the
        // handed-over state and leaves the shell window alone.
        let before = calls(&shell.overlay_log).len();
        overlay_window::assert_overlay_on_top(&shell.app);
        assert_eq!(window(&next_message(&mut messages).await), mirror);
        assert_eq!(calls(&shell.overlay_log).len(), before);
        // A second switch reads the now hidden shell windows no more.
        shell.app.activate_native_windows().unwrap();
        assert!(messages.next().now_or_never().is_none());
        assert_eq!(native_overlay(&shell), mirror);
    }

    /// Move mode at the moment of the switch: the child takes the overlay over
    /// interactive, as the mirror sent it from the move-mode flag.
    #[tokio::test]
    async fn a_switch_during_move_mode_hands_over_an_interactive_overlay() {
        let shell = shell(false);
        shell.app.backend().state.set_overlay_move(true);
        overlay_window::show_overlay(&shell.app);
        overlay_window::set_overlay_interactive(&shell.app);
        let mirror = mirrored(&shell);
        assert!(mirror.3);
        shell.app.activate_native_windows().unwrap();
        assert_eq!(native_overlay(&shell), mirror);
        assert_eq!(
            shell.app.backend().native_windows.loadscreen.state(),
            WindowState::hidden(800, 600),
            "an unreadable loading screen keeps its hidden default"
        );
    }
}
