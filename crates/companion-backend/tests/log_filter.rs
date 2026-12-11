//! The host starts its diagnostics with this crate's filter directive.
//! Code in this crate logs under `companion_backend::…`, so the directive
//! must name that prefix or those lines vanish.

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

#[test]
fn the_directive_lets_backend_info_lines_through() {
    assert_eq!(
        delivered(LOG_DIRECTIVE),
        (3, 0),
        "info from every backend module passes, debug does not"
    );
}
