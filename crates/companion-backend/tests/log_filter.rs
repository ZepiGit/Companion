//! The shell filters diagnostics by target. Code that moved into this crate
//! logs under `companion_backend::…` instead of the old `lol_companion::…`, so
//! the default filter must name the new prefix or those lines vanish.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use companion_backend::LOG_DIRECTIVE;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{EnvFilter, Layer};

struct Count(Arc<AtomicUsize>);

impl<S: Subscriber> Layer<S> for Count {
    fn on_event(&self, _event: &Event<'_>, _ctx: Context<'_, S>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Number of events that survive `filter`: one info and one debug line per
/// target the backend modules log under.
fn delivered(filter: &str) -> (usize, usize) {
    let info = Arc::new(AtomicUsize::new(0));
    let debug = Arc::new(AtomicUsize::new(0));
    for (level, counter) in [(Level::INFO, &info), (Level::DEBUG, &debug)] {
        let subscriber = tracing_subscriber::registry()
            .with(EnvFilter::new(filter))
            .with(Count(counter.clone()));
        tracing::subscriber::with_default(subscriber, || {
            // The targets of the modules that log: augment_provider, events,
            // storage.
            match level {
                Level::INFO => {
                    tracing::info!(target: "companion_backend::augment_provider", "x");
                    tracing::info!(target: "companion_backend::events", "x");
                    tracing::info!(target: "companion_backend::storage", "x");
                }
                _ => {
                    tracing::debug!(target: "companion_backend::augment_provider", "x");
                }
            }
        });
    }
    (info.load(Ordering::SeqCst), debug.load(Ordering::SeqCst))
}

/// The filter the shell starts with when `RUST_LOG` is unset.
fn shell_default() -> String {
    format!("off,lol_companion=info,lol_companion::game_config=warn,{LOG_DIRECTIVE}")
}

#[test]
fn the_shell_default_lets_backend_info_lines_through() {
    assert_eq!(
        delivered(&shell_default()),
        (3, 0),
        "info from every backend module passes, debug does not (same level as before the move)"
    );
}

#[test]
fn the_old_default_dropped_them() {
    assert_eq!(
        delivered("off,lol_companion=info,lol_companion::game_config=warn"),
        (0, 0)
    );
}
