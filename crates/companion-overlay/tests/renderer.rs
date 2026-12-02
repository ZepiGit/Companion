//! The renderer contract: the default, the `--renderer` spellings and the
//! classification of a glow failure. The frame loop in `main.rs` only wires
//! these; the decision itself is pinned here, because nothing else checks that
//! glow stays the default and that a wgpu retry is not attempted after a winit
//! failure.
//!
//! The glow-positive side (`Glutin`/`NoGlutinConfigs`/`OpenGL`) cannot be
//! constructed from outside: glutin's `Error::new` is crate-private and
//! `egui_glow::PainterError` has no public constructor. Its `matches!` arms
//! are the ones the old `main.rs` shipped unchanged; the negativ side and the
//! choice are what a red build could realistically break.

use companion_overlay::renderer::{is_glow_initialisation_error, RendererChoice};

#[test]
fn glow_is_the_default_and_the_only_transparent_path() {
    assert_eq!(RendererChoice::default(), RendererChoice::Glow);
    assert_eq!(
        RendererChoice::default().into_eframe(),
        eframe::Renderer::Glow
    );
    assert_eq!(RendererChoice::Wgpu.into_eframe(), eframe::Renderer::Wgpu);
}

#[test]
fn the_renderer_flag_accepts_exactly_the_two_documented_spellings() {
    assert_eq!(RendererChoice::parse("glow"), Some(RendererChoice::Glow));
    assert_eq!(RendererChoice::parse("wgpu"), Some(RendererChoice::Wgpu));
    assert_eq!(RendererChoice::parse("Glow"), None);
    assert_eq!(RendererChoice::parse("vulkan"), None);
    assert_eq!(RendererChoice::parse(""), None);
    assert_eq!(RendererChoice::Glow.name(), "glow");
    assert_eq!(RendererChoice::Wgpu.name(), "wgpu");
}

#[test]
fn a_failure_before_the_renderer_never_earns_a_wgpu_retry() {
    // The event loop fails before any renderer exists; a retry would try to
    // rebuild it and hit winit's recreation guard. `AppCreation` is the one
    // non-renderer variant a test can build without private constructors.
    let error = eframe::Error::AppCreation(Box::new(std::io::Error::other("no window")));
    assert!(!is_glow_initialisation_error(&error));
}
