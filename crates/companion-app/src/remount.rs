//! Building a view anew where the old UI builds it anew.
//!
//! The old UI rebuilds a view by clearing its container and creating new DOM
//! (`renderProfile`, `renderSubview`, `renderContent`, …): new elements, new
//! images with a fresh load attempt, new snapshots of the catalog, no state left
//! over. In Dioxus that is a remount: the component tree below the view is
//! dropped and created again, so its hooks run again.
//!
//! A `key` does that only for a node that stands in a list, an `if` or a
//! `match` arm — the places where the renderer diffs a fragment. A keyed
//! component that is the root of another component, or a plain child of an
//! element, keeps its state when the key changes, and nothing says so. [`Remount`]
//! makes the rule independent of where it stands: use it wherever a rebuild is
//! meant, and keep plain keys for the identity of list items.

use dioxus::prelude::*;

/// Mounts its children anew whenever `epoch` changes: the hooks below run
/// again, images start a fresh attempt, snapshots are taken again. The children
/// are the ones of the render that changes the epoch and keep their state
/// through every other render.
#[component]
pub fn Remount<E: ToString + Clone + PartialEq + 'static>(epoch: E, children: Element) -> Element {
    let epoch = epoch.to_string();
    rsx! {
        // A key separates the nodes of a list, so the epoch is a list of one.
        for epoch in [epoch] {
            Fragment { key: "{epoch}", {children.clone()} }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::dom_tests::Page;
    use crate::image::FallbackImg;

    /// Where the keyed node stands.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Place {
        /// The root of a component.
        Root,
        /// A plain child of an element.
        Child,
        /// A `match` arm inside an element.
        MatchArm,
        /// An `if` inside an element.
        If,
    }

    /// How the rebuild is asked for.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum How {
        PlainKey,
        Helper,
    }

    /// Counts its own mounts: a hook runs once per mount.
    #[component]
    fn Counter(mounts: Rc<Cell<u32>>, label: String) -> Element {
        use_hook(|| mounts.set(mounts.get() + 1));
        rsx! { span { "{label}" } }
    }

    type Handle = Rc<Cell<Option<(Signal<u64>, Signal<String>)>>>;

    /// A page that shows a counter at `place`, rebuilt by `how` when the epoch
    /// changes; the label is another input that may change without a rebuild.
    fn page(place: Place, how: How) -> (Page, Rc<Cell<u32>>, Handle) {
        let mounts: Rc<Cell<u32>> = Rc::default();
        let handle: Handle = Rc::default();
        let page = Page::new({
            let (mounts, handle) = (mounts.clone(), handle.clone());
            move || {
                let epoch = use_signal(|| 0u64);
                let label = use_signal(|| "a".to_owned());
                handle.set(Some((epoch, label)));
                let (n, label) = (epoch(), label());
                let mounts = mounts.clone();
                let shown = Some(1);
                match (place, how) {
                    (Place::Root, How::PlainKey) => {
                        rsx! { Counter { key: "{n}", mounts, label } }
                    }
                    (Place::Root, How::Helper) => {
                        rsx! { Remount { epoch: n, Counter { mounts, label } } }
                    }
                    (Place::Child, How::PlainKey) => {
                        rsx! { div { Counter { key: "{n}", mounts, label } } }
                    }
                    (Place::Child, How::Helper) => {
                        rsx! { div { Remount { epoch: n, Counter { mounts, label } } } }
                    }
                    (Place::MatchArm, How::PlainKey) => rsx! { div {
                        match shown { Some(_) => rsx! { Counter { key: "{n}", mounts, label } }, None => rsx! {} }
                    } },
                    (Place::MatchArm, How::Helper) => rsx! { div {
                        match shown { Some(_) => rsx! { Remount { epoch: n, Counter { mounts, label } } }, None => rsx! {} }
                    } },
                    (Place::If, How::PlainKey) => rsx! { div {
                        if shown.is_some() { Counter { key: "{n}", mounts, label } }
                    } },
                    (Place::If, How::Helper) => rsx! { div {
                        if shown.is_some() { Remount { epoch: n, Counter { mounts, label } } }
                    } },
                }
            }
        });
        (page, mounts, handle)
    }

    fn mounts_after_epoch_change(place: Place, how: How) -> (u32, u32) {
        let (mut page, mounts, handle) = page(place, how);
        let before = mounts.get();
        let (mut epoch, _) = handle.get().expect("rendered");
        page.update(|| epoch.set(1));
        (before, mounts.get())
    }

    #[test]
    fn the_helper_mounts_anew_wherever_it_stands() {
        for place in [Place::Root, Place::Child, Place::MatchArm, Place::If] {
            assert_eq!(
                mounts_after_epoch_change(place, How::Helper),
                (1, 2),
                "{place:?}"
            );
        }
    }

    #[test]
    fn a_plain_key_only_counts_in_a_fragment_and_not_at_the_root_or_as_a_child() {
        // The rule the helper exists for: the same key rebuilds in a `match` arm
        // or an `if`, and silently keeps the state at the root of a component
        // or as the child of an element.
        assert_eq!(
            mounts_after_epoch_change(Place::MatchArm, How::PlainKey),
            (1, 2)
        );
        assert_eq!(mounts_after_epoch_change(Place::If, How::PlainKey), (1, 2));
        assert_eq!(
            mounts_after_epoch_change(Place::Root, How::PlainKey),
            (1, 1)
        );
        assert_eq!(
            mounts_after_epoch_change(Place::Child, How::PlainKey),
            (1, 1)
        );
    }

    #[test]
    fn any_other_render_keeps_the_state_below_the_helper() {
        for place in [Place::Root, Place::Child, Place::MatchArm, Place::If] {
            let (mut page, mounts, handle) = page(place, How::Helper);
            let (_, mut label) = handle.get().expect("rendered");
            page.update(|| label.set("b".to_owned()));
            assert_eq!(mounts.get(), 1, "{place:?}: a new input is not a new mount");
            assert!(
                page.html().contains(">b<"),
                "{place:?}: but it arrives: {}",
                page.html()
            );
        }
    }

    #[test]
    fn the_epoch_may_be_any_printable_value_and_the_same_value_is_no_rebuild() {
        let mounts: Rc<Cell<u32>> = Rc::default();
        let handle: Rc<Cell<Option<Signal<&'static str>>>> = Rc::default();
        let mut page = Page::new({
            let (mounts, handle) = (mounts.clone(), handle.clone());
            move || {
                let code = use_signal(|| "en");
                handle.set(Some(code));
                let mounts = mounts.clone();
                rsx! { Remount { epoch: code(), Counter { mounts, label: "a".to_owned() } } }
            }
        });
        let mut code = handle.get().expect("rendered");
        page.update(|| code.set("en"));
        assert_eq!(mounts.get(), 1, "the same value");
        page.update(|| code.set("de"));
        assert_eq!(mounts.get(), 2, "another value");
    }

    #[test]
    fn an_image_that_gave_up_gets_a_fresh_attempt_when_the_epoch_changes_and_not_before() {
        let handle: Rc<Cell<Option<Signal<u64>>>> = Rc::default();
        let mut page = Page::new({
            let handle = handle.clone();
            move || {
                let epoch = use_signal(|| 0u64);
                handle.set(Some(epoch));
                rsx! {
                    Remount { epoch: epoch(),
                        FallbackImg { class: "pic".to_owned(), title: String::new(), primary: Some("https://cdn.example/a.png".to_owned()) }
                    }
                }
            }
        });
        for _ in 0..2 {
            page.fire_image("error", 0);
        }
        assert!(page.html().contains("img-missing"), "{}", page.html());
        // The same epoch again: the attempt is not started over.
        let mut epoch = handle.get().expect("rendered");
        page.update(|| epoch.set(0));
        assert!(page.html().contains("img-missing"));
        // A new epoch is a new image.
        page.update(|| epoch.set(1));
        let fresh = page.html();
        assert!(
            fresh.contains(r#"src="https://cdn.example/a.png""#) && !fresh.contains("img-missing"),
            "{fresh}"
        );
    }
}
