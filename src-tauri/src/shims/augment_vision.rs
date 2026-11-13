//! Re-export of the augment image analysis, moved to `companion-backend`:
//! `augment_catalog` there builds its name catalog with it. The path stays so
//! the capture, tracker and overlay code keep their imports.
pub use companion_backend::augment_vision::*;
