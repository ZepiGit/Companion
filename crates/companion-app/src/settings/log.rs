//! The diagnostic log of the settings tab (`#log` inside the technical-details
//! disclosure): `window.log` of ui/dom.js, newest line on top and cut at a
//! size limit. The handle is a context of the app shell, so every surface
//! can write a line.

use dioxus::prelude::*;

use companion_core::settings_model::push_log_line;

#[derive(Clone, Copy)]
pub struct DiagLog {
    text: Signal<String>,
}

/// Registers the log context for the whole app. Called once by the shell.
pub fn provide_diagnostic_log() {
    use_context_provider(|| DiagLog {
        text: Signal::new(String::new()),
    });
}

impl DiagLog {
    /// Adds a line with a time label that is already known: the web build's
    /// `window.log` reads the clock itself and cannot wait for the document.
    pub fn push_with_time(&self, line: &str, time: &str) {
        let mut text = self.text;
        let next = push_log_line(&text.peek(), time, line);
        text.set(next);
    }

    /// The log text, newest line first.
    pub fn text(&self) -> String {
        self.text.read().clone()
    }

    /// Adds a line stamped with the page's local time. The time comes from
    /// the document (`toLocaleTimeString`), so the line lands once that
    /// answered.
    pub fn push(&self, line: &str) {
        let mut text = self.text;
        let line = line.to_owned();
        spawn(async move {
            let time = match dioxus::document::eval("return new Date().toLocaleTimeString();").await
            {
                Ok(serde_json::Value::String(time)) => time,
                _ => String::new(),
            };
            let next = push_log_line(&text.peek(), &time, &line);
            text.set(next);
        });
    }
}
