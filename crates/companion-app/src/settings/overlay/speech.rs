//! Whether this window can speak. The jungle callout slider and its hint
//! follow it (`speechAvailable` of the tracker binder): both the web build and
//! the desktop webview answer the same probe, and anything but a plain yes —
//! no document, a failed script, a foreign reply — counts as "cannot speak".

use dioxus::document;
use serde_json::Value;

use super::runtime::OverlayHandle;

/// The capability test of the old page: the synthesis object and the
/// utterance constructor must both exist.
pub const PROBE_SCRIPT: &str = r#"
dioxus.send(
  typeof window.speechSynthesis !== "undefined" &&
  typeof window.SpeechSynthesisUtterance === "function"
);
"#;

/// The probe's reply as a capability. Only `true` is a yes.
pub fn available(reply: Option<&Value>) -> bool {
    matches!(reply, Some(Value::Bool(true)))
}

/// Asks the webview and publishes the answer to the cards. Until it arrives
/// the cards assume there is no speech.
pub async fn detect(overlay: &OverlayHandle) {
    let mut eval = document::eval(PROBE_SCRIPT);
    let reply = eval.recv::<Value>().await.ok();
    let speaks = available(reply.as_ref());
    overlay.set_facts(|facts| facts.speech = speaks);
    overlay.notify();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_plain_yes_counts() {
        assert!(available(Some(&json!(true))));
        for reply in [
            json!(false),
            json!(null),
            json!("true"),
            json!(1),
            json!({}),
        ] {
            assert!(!available(Some(&reply)), "{reply}");
        }
        assert!(!available(None), "a failed probe cannot speak");
    }

    #[test]
    fn the_probe_checks_the_synthesis_and_the_utterance_like_the_old_page() {
        assert!(PROBE_SCRIPT.contains(r#"typeof window.speechSynthesis !== "undefined""#));
        assert!(PROBE_SCRIPT.contains(r#"typeof window.SpeechSynthesisUtterance === "function""#));
        assert_eq!(PROBE_SCRIPT.matches("dioxus.send(").count(), 1);
    }

    #[test]
    fn the_cards_assume_no_speech_until_the_probe_answers() {
        assert!(!super::super::runtime::Facts::default().speech);
    }
}
