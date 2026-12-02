//! Which eframe backend paints the overlay, and when a glow failure is worth
//! a wgpu retry. Lives in the lib so the choice and the retry rule are
//! testable without an event loop (the bin only wires them).

/// Which rendering backend eframe should use. Parsed from `--renderer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RendererChoice {
    /// Default: the only eframe backend that gets per-pixel alpha from Windows
    /// (ticket 08 measured the window as transparent through this path).
    #[default]
    Glow,
    /// Documented fallback and the CI's renderer. Its HWND surface composites
    /// opaquely, so it cannot deliver the transparency promise.
    Wgpu,
}

impl RendererChoice {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "wgpu" => Some(Self::Wgpu),
            "glow" => Some(Self::Glow),
            _ => None,
        }
    }

    /// The spelling the reports use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Glow => "glow",
            Self::Wgpu => "wgpu",
        }
    }

    pub fn into_eframe(self) -> eframe::Renderer {
        match self {
            Self::Wgpu => eframe::Renderer::Wgpu,
            Self::Glow => eframe::Renderer::Glow,
        }
    }
}

/// Whether `error` is glow failing to build its GL context or its painter: the
/// only glow failure a wgpu attempt can still solve. `Winit` and
/// `WinitEventLoop` happen before any renderer exists, and a failed event loop
/// cannot be rebuilt (`EventLoopError::RecreationAttempt`, winit
/// `event_loop.rs:119`), so those are returned unchanged.
pub fn is_glow_initialisation_error(error: &eframe::Error) -> bool {
    matches!(
        error,
        eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..) | eframe::Error::OpenGL(_)
    )
}
