//! The name order of the WebView. The sorted champion lists of the old UI call
//! `localeCompare` without a locale, so their order follows the default locale
//! of the WebView, which the model cannot know. The app lets the WebView sort
//! the names of each catalog once, with that very call, and hands the answer to
//! the model as a rank table (`NameRanks`). Until the answer is in the model
//! sorts by its root order.

use std::future::Future;

use companion_core::champs_model::NameRanks;

use super::StateCell;

/// The script the WebView runs: the names sorted with `localeCompare` and no
/// locale argument, the call the old lists make.
fn script(names: &[String]) -> String {
    format!(
        "const names = {}; return names.slice().sort((a, b) => a.localeCompare(b));",
        serde_json::to_string(names).expect("names serialize")
    )
}

/// The names in the WebView's order; `None` when it cannot answer (no
/// document, a failing script, an answer of another shape).
pub async fn sorted_by_webview(names: &[String]) -> Option<Vec<String>> {
    let answer = dioxus::document::eval(&script(names)).await.ok()?;
    serde_json::from_value(answer).ok()
}

/// One sort of a catalog: waits for the answer and applies it under the number
/// the request carried. An answer of an older catalog is dropped by the table.
pub async fn run_name_order(
    cell: &impl StateCell<NameRanks>,
    seq: u64,
    answer: impl Future<Output = Option<Vec<String>>>,
) {
    if let Some(order) = answer.await {
        cell.with_state(|ranks| ranks.apply(seq, order));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::task::{Context, Poll, Waker};

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_script_sorts_with_localecompare_and_no_locale() {
        let script = script(&strings(&["Aatrox", "Cho'Gath", "Zoë"]));
        assert!(
            script.contains("a.localeCompare(b)"),
            "the comparator is the bare call of the old lists: {script}"
        );
        assert!(
            !script.contains("Intl") && !script.contains("locales"),
            "no locale is passed: {script}"
        );
        assert!(
            script.contains(r#"["Aatrox","Cho'Gath","Zoë"]"#),
            "{script}"
        );
        assert!(script.contains("return "), "the sorted names come back");
    }

    #[test]
    fn the_script_carries_awkward_names_as_data() {
        let script = script(&strings(&[r#"Q"uote"#, "back\\slash", "line\nbreak"]));
        assert!(
            script.contains(r#"["Q\"uote","back\\slash","line\nbreak"]"#),
            "{script}"
        );
    }

    /// A future that is pending until `release` is called, then yields `value`.
    struct Parked {
        value: RefCell<Option<Option<Vec<String>>>>,
        released: std::rc::Rc<std::cell::Cell<bool>>,
    }

    impl Future for &Parked {
        type Output = Option<Vec<String>>;

        fn poll(self: std::pin::Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
            if self.released.get() {
                Poll::Ready(self.value.borrow_mut().take().expect("polled once"))
            } else {
                Poll::Pending
            }
        }
    }

    fn parked(value: Option<Vec<String>>) -> (Parked, std::rc::Rc<std::cell::Cell<bool>>) {
        let released = std::rc::Rc::new(std::cell::Cell::new(false));
        (
            Parked {
                value: RefCell::new(Some(value)),
                released: released.clone(),
            },
            released,
        )
    }

    fn poll_to_end<F: Future>(future: F) -> F::Output {
        let mut cx = Context::from_waker(Waker::noop());
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return output;
            }
        }
    }

    #[test]
    fn the_answer_of_an_older_catalog_is_dropped_after_the_newer_one() {
        let cell = RefCell::new(NameRanks::default());
        // Catalog one asks; its answer is held back.
        let first_names = strings(&["Aatrox", "Ahri"]);
        let first = cell.with_state(|ranks| ranks.request(&first_names));
        let (held, release_first) = parked(Some(strings(&["Ahri", "Aatrox"])));
        let mut older = std::pin::pin!(run_name_order(&cell, first, &held));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            older.as_mut().poll(&mut cx).is_pending(),
            "the answer is on its way"
        );

        // The language switches: catalog two asks and is answered at once.
        let second_names = strings(&["Ahri", "Zoë"]);
        let second = cell.with_state(|ranks| ranks.request(&second_names));
        poll_to_end(run_name_order(
            &cell,
            second,
            std::future::ready(Some(strings(&["Zoë", "Ahri"]))),
        ));

        // Now the old answer arrives.
        release_first.set(true);
        poll_to_end(older);
        let ranks = cell.borrow();
        assert_eq!(ranks.rank("Zoë"), Some(0), "the newer table stands");
        assert_eq!(ranks.rank("Ahri"), Some(1));
        assert_eq!(ranks.rank("Aatrox"), None, "nothing of the older answer");
    }

    #[test]
    fn a_webview_without_an_answer_leaves_the_table_alone() {
        let cell = RefCell::new(NameRanks::default());
        let names = strings(&["Ahri"]);
        let seq = cell.with_state(|ranks| ranks.request(&names));
        poll_to_end(run_name_order(&cell, seq, std::future::ready(None)));
        assert_eq!(cell.borrow().rank("Ahri"), None);
    }
}
