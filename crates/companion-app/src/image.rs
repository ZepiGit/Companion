//! A remote image with a fallback source (`imgEl`/`setImgSrc` of ui/dom.js),
//! shared by every tab: the primary URL first, then the fallback, then the
//! image hides itself.
//! Every https source gets one more try after 700 ms with a cache-buster
//! before the next source takes over: a CDN that answered with an error once
//! is usually fine a moment later.
//! New profile icons can be a patch ahead of Data Dragon, so the CDragon path
//! is only an image fallback; identity and icon id come from the local client
//! alone. The images never ask for `src=""`: an empty source would make the
//! browser reload the page, so a source-less image carries no `src` at all
//! and is hidden.

use std::cell::Cell;
use std::rc::Rc;

use companion_core::shell::TabId;
use dioxus::prelude::*;

/// Pause before the one retry of a failed https source
/// (`IMG_RETRY_DELAY_MS` of ui/dom.js).
pub(crate) const RETRY_DELAY_MS: u64 = 700;

/// Query parameter that makes the retry a different cache entry.
const RETRY_PARAM: &str = "_lolc_retry";

/// The distinct non-empty sources in order (`setImgSrc` filters and dedupes).
fn image_sources(primary: Option<&str>, fallback: Option<&str>) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for source in [primary, fallback].into_iter().flatten() {
        let source = source.trim();
        if !source.is_empty() && !sources.iter().any(|known| known == source) {
            sources.push(source.to_owned());
        }
    }
    sources
}

/// `imageRetryUrl`: the source with `_lolc_retry=1` set the way
/// `URL.searchParams.set` does — an existing parameter is replaced in place
/// and its repeats are dropped, everything else stays as written. A bare host
/// gets the root path that `new URL().href` adds.
pub(crate) fn retry_url(source: &str) -> String {
    let (without_fragment, fragment) = match source.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (source, None),
    };
    let (base, query) = without_fragment
        .split_once('?')
        .unwrap_or((without_fragment, ""));
    let mut base = base.to_owned();
    if let Some((_, authority_and_path)) = base.split_once("://") {
        if !authority_and_path.contains('/') {
            base.push('/');
        }
    }
    let marker = format!("{RETRY_PARAM}=1");
    let mut pairs: Vec<&str> = Vec::new();
    let mut set = false;
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let name = pair.split_once('=').map_or(pair, |(name, _)| name);
        if name != RETRY_PARAM {
            pairs.push(pair);
        } else if !set {
            pairs.push(&marker);
            set = true;
        }
    }
    if !set {
        pairs.push(&marker);
    }
    let mut url = format!("{base}?{}", pairs.join("&"));
    if let Some(fragment) = fragment {
        url.push('#');
        url.push_str(fragment);
    }
    url
}

/// What the `img` shows for the current attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Load this URL.
    Source(String),
    /// The failed source waits for its retry: no `src` and not hidden, as the
    /// old UI leaves the element between `removeAttribute("src")` and the timer.
    Pending,
    /// Every source failed: hidden and `img-missing`.
    Missing,
    /// There was never a source.
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    First,
    Waiting,
    Retried,
}

/// The attempts of one image over its sources (`sourceIndex` and `retried` of
/// `setImgSrc`). The state belongs to the list of sources it was made for, and
/// every start over counts a generation (`__lolcImageGeneration`): a timer of
/// an earlier generation is a stale one, even when the same source is back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Attempt {
    sources: Vec<String>,
    index: usize,
    stage: Stage,
    generation: u64,
}

impl Attempt {
    pub fn new(sources: Vec<String>) -> Self {
        Self {
            sources,
            index: 0,
            stage: Stage::First,
            generation: 0,
        }
    }

    /// A fresh first attempt over `sources`, one generation later: whatever
    /// this attempt had failed or was still waiting for no longer counts.
    pub fn restarted(&self, sources: Vec<String>) -> Self {
        Self {
            generation: self.generation + 1,
            ..Self::new(sources)
        }
    }

    pub fn sources(&self) -> &[String] {
        &self.sources
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn shown(&self) -> Shown {
        let Some(source) = self.sources.get(self.index) else {
            return if self.sources.is_empty() {
                Shown::Empty
            } else {
                Shown::Missing
            };
        };
        match self.stage {
            Stage::First => Shown::Source(source.clone()),
            Stage::Waiting => Shown::Pending,
            Stage::Retried => Shown::Source(retry_url(source)),
        }
    }

    /// The shown source failed to load. `true` means an https source gets its
    /// one retry: the caller waits [`RETRY_DELAY_MS`] and calls
    /// [`Attempt::retry_due`]. `false` means the attempt already moved to the
    /// next source or to `Missing`.
    pub fn failed(&mut self) -> bool {
        if self.index >= self.sources.len() || self.stage == Stage::Waiting {
            return false;
        }
        if self.stage == Stage::First && self.sources[self.index].starts_with("https://") {
            self.stage = Stage::Waiting;
            return true;
        }
        self.index += 1;
        self.stage = Stage::First;
        false
    }

    /// The timer of a retry ran out. Only the attempt that started it takes
    /// the retry URL: the same generation, the same index, still waiting.
    pub fn retry_due(&mut self, generation: u64, index: usize) -> bool {
        if self.generation != generation || self.index != index || self.stage != Stage::Waiting {
            return false;
        }
        self.stage = Stage::Retried;
        true
    }
}

/// One `img`. A source that fails to load is retried once after
/// [`RETRY_DELAY_MS`] with a cache-buster (https only), then skipped for the
/// next one; when none is left the image hides and carries `img-missing`. The
/// state belongs to the list of sources: a new icon id (a different URL)
/// starts a new generation, and a source that comes back after a detour does
/// not inherit what happened to it before. `on_load` and `on_error` report
/// every load and every failed load of the element, retries included, for a
/// parent that follows the image (the hero's `has-bg`).
#[component]
pub fn FallbackImg(
    id: Option<String>,
    class: String,
    title: String,
    /// The alternative text when it differs from the title: a decorative
    /// image keeps its tooltip but reads as nothing (`alt=""`).
    alt: Option<String>,
    primary: Option<String>,
    fallback: Option<String>,
    /// An inline style the old renderer sets on the element.
    style: Option<String>,
    /// `loading="lazy"` of the long grids: the browser fetches the image when
    /// it comes near the viewport.
    loading: Option<String>,
    on_load: Option<EventHandler<()>>,
    on_error: Option<EventHandler<()>>,
) -> Element {
    let sources = image_sources(primary.as_deref(), fallback.as_deref());
    let mut stored = use_signal(|| Attempt::new(sources.clone()));
    let replaced = stored.peek().sources() != sources.as_slice();
    if replaced {
        let next = stored.peek().restarted(sources);
        stored.set(next);
    }
    let tab = try_consume_context::<TabId>()
        .map(|tab| (tab, consume_context::<crate::state::AppState>().active_tab));
    let is_visible = move || tab.is_none_or(|(tab, active)| *active.read() == tab);
    let visible = is_visible();
    let timer = use_hook(|| Rc::new(Cell::new(None::<dioxus::core::Task>)));
    if !visible || replaced {
        if let Some(task) = timer.take() {
            task.cancel();
        }
    }
    // Queue the retry with the error event, not in a child mounted a render later.
    // Reopening a tab resumes a pending attempt with a fresh delay.
    let schedule_retry = move || {
        if timer.get().is_some() || !is_visible() {
            return;
        }
        let attempt = stored.peek();
        let generation = attempt.generation();
        let index = attempt.index;
        let running = timer.clone();
        timer.set(Some(spawn(async move {
            if is_visible() {
                sleep_ms(RETRY_DELAY_MS).await;
                if is_visible() {
                    stored.write().retry_due(generation, index);
                }
            }
            running.set(None);
        })));
    };
    let shown = stored.read().shown();
    if shown == Shown::Pending {
        schedule_retry();
    }
    let class = if shown == Shown::Missing {
        format!("{class} img-missing")
    } else {
        class
    };
    let hidden = matches!(shown, Shown::Missing | Shown::Empty);
    let src = match shown {
        Shown::Source(url) if visible => Some(url),
        _ => None,
    };
    let failed = move |_| {
        if stored.write().failed() {
            schedule_retry();
        }
        if let Some(on_error) = on_error {
            on_error.call(());
        }
    };
    let loaded = move |_| {
        if let Some(on_load) = on_load {
            on_load.call(());
        }
    };
    rsx! {
        img {
            id,
            class: if class.is_empty() { None } else { Some(class.clone()) },
            title: if title.is_empty() { None } else { Some(title.clone()) },
            alt: alt.unwrap_or_else(|| title.clone()),
            decoding: "async",
            style,
            loading,
            src,
            hidden,
            onload: loaded,
            onerror: failed,
        }
    }
}

/// A timer through the document: the web view of the desktop shell and the
/// browser both have `setTimeout`, so no timer crate is needed. `false`
/// means the eval failed and nothing waited: a loop ends there instead of
/// spinning on a page that cannot answer; a one-shot wait ignores it.
pub(crate) async fn sleep_ms(ms: u64) -> bool {
    // Dropping a Rust task alone does not clear a webview timeout.
    struct Cancel<F: FnOnce()>(Option<F>);
    impl<F: FnOnce()> Drop for Cancel<F> {
        fn drop(&mut self) {
            if let Some(cancel) = self.0.take() {
                cancel();
            }
        }
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let document = dioxus::document::document();
    let mut guard = Cancel(Some(move || {
        let _ = document.eval(format!("window.__companionTimeouts?.get({id})?.();"));
    }));
    let result = dioxus::document::eval(&format!(
        "const timers = window.__companionTimeouts ??= new Map();
        await new Promise(resolve => {{
          const timer = setTimeout(resolve, {ms});
          timers.set({id}, () => {{ clearTimeout(timer); resolve(); }});
        }});
        timers.delete({id}); return 0;"
    ))
    .await
    .is_ok();
    guard.0 = None;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom_tests::{wait_immediate, Page};

    /// A wait the page cannot run (here: no renderer answers the eval)
    /// reports it, so a loop over it ends instead of spinning.
    #[test]
    fn a_wait_the_page_cannot_run_reports_that_nothing_waited() {
        crate::builds::in_runtime(|| assert!(!wait_immediate(sleep_ms(1000))));
    }

    #[test]
    fn sources_are_trimmed_deduplicated_and_ordered() {
        assert_eq!(
            image_sources(Some(" https://a "), Some("https://a")),
            ["https://a"],
            "the same URL twice is one source"
        );
        assert_eq!(image_sources(Some(""), Some("https://b")), ["https://b"]);
        assert_eq!(
            image_sources(Some("https://a"), Some("https://b")),
            ["https://a", "https://b"]
        );
        assert!(
            image_sources(None, Some("  ")).is_empty(),
            "no source, no src attribute"
        );
    }

    fn attempt(primary: &str, fallback: Option<&str>) -> Attempt {
        Attempt::new(image_sources(Some(primary), fallback))
    }

    /// The timer of the attempt's own generation and index runs out.
    fn timer_fires(attempt: &mut Attempt, index: usize) -> bool {
        let generation = attempt.generation();
        attempt.retry_due(generation, index)
    }

    fn src(url: &str) -> Shown {
        Shown::Source(url.to_owned())
    }

    #[test]
    fn the_retry_url_sets_one_cache_buster_and_keeps_the_rest() {
        assert_eq!(
            retry_url("https://cdn.example/a.png"),
            "https://cdn.example/a.png?_lolc_retry=1"
        );
        assert_eq!(
            retry_url("https://cdn.example/a.png?v=3"),
            "https://cdn.example/a.png?v=3&_lolc_retry=1"
        );
        assert_eq!(
            retry_url("https://cdn.example/a.png?_lolc_retry=1&v=3"),
            "https://cdn.example/a.png?_lolc_retry=1&v=3",
            "`searchParams.set` replaces the parameter instead of repeating it"
        );
        assert_eq!(
            retry_url("https://cdn.example/a.png?_lolc_retry=0&v=3&_lolc_retry=2"),
            "https://cdn.example/a.png?_lolc_retry=1&v=3",
            "a repeated parameter collapses into the first position"
        );
        assert_eq!(
            retry_url("https://cdn.example/a.png#frag"),
            "https://cdn.example/a.png?_lolc_retry=1#frag",
            "the query goes in front of the fragment"
        );
        assert_eq!(
            retry_url("https://cdn.example"),
            "https://cdn.example/?_lolc_retry=1",
            "a bare host gets the root path, like `new URL().href`"
        );
    }

    #[test]
    fn the_first_attempt_shows_the_primary_source() {
        let attempt = attempt("https://a/1.png", Some("https://b/1.png"));
        assert_eq!(attempt.shown(), src("https://a/1.png"));
    }

    #[test]
    fn a_failed_first_attempt_waits_and_then_retries_with_the_cache_buster() {
        let mut attempt = attempt("https://a/1.png", Some("https://b/1.png"));
        assert!(
            attempt.failed(),
            "an https source is retried once: the caller starts the 700 ms timer"
        );
        assert_eq!(
            attempt.shown(),
            Shown::Pending,
            "the src is removed while waiting"
        );
        assert!(timer_fires(&mut attempt, 0));
        assert_eq!(attempt.shown(), src("https://a/1.png?_lolc_retry=1"));
    }

    #[test]
    fn a_failed_retry_hands_over_to_the_fallback_and_then_hides() {
        let mut attempt = attempt("https://a/1.png", Some("https://b/1.png"));
        assert!(attempt.failed());
        assert!(timer_fires(&mut attempt, 0));
        assert!(
            !attempt.failed(),
            "the retry failed: no second retry, on to the fallback"
        );
        assert_eq!(
            attempt.shown(),
            src("https://b/1.png"),
            "the fallback starts with its plain URL"
        );
        assert!(attempt.failed(), "the fallback is retried once as well");
        assert!(timer_fires(&mut attempt, 1));
        assert_eq!(attempt.shown(), src("https://b/1.png?_lolc_retry=1"));
        assert!(!attempt.failed());
        assert_eq!(attempt.shown(), Shown::Missing, "nothing left: it hides");
        assert!(!attempt.failed(), "a hidden image cannot fail again");
        assert_eq!(attempt.shown(), Shown::Missing);
    }

    #[test]
    fn a_source_that_is_not_https_skips_the_retry() {
        let mut attempt = attempt("http://a/1.png", Some("https://b/1.png"));
        assert!(!attempt.failed(), "only https sources are retried");
        assert_eq!(attempt.shown(), src("https://b/1.png"));
        let mut relative = Attempt::new(image_sources(Some("/img/a.png"), None));
        assert!(!relative.failed());
        assert_eq!(relative.shown(), Shown::Missing);
    }

    #[test]
    fn a_timer_of_a_replaced_source_never_overwrites_the_new_one() {
        // The first image failed and waits; the sources change meanwhile and
        // the new image fails and waits as well.
        let mut old = attempt("https://a/1.png", None);
        assert!(old.failed());
        let old_generation = old.generation();
        let mut replaced = old.restarted(image_sources(Some("https://c/2.png"), None));
        assert!(replaced.failed());
        assert!(
            !replaced.retry_due(old_generation, 0),
            "the timer of the old source does not apply"
        );
        assert_eq!(
            replaced.shown(),
            Shown::Pending,
            "the new source keeps waiting for its own timer"
        );
        assert!(timer_fires(&mut replaced, 0));
        assert_eq!(replaced.shown(), src("https://c/2.png?_lolc_retry=1"));
    }

    #[test]
    fn a_late_timer_changes_nothing_once_the_attempt_moved_on() {
        let mut attempt = attempt("https://a/1.png", Some("https://b/1.png"));
        let generation = attempt.generation();
        assert!(attempt.failed());
        assert!(attempt.retry_due(generation, 0));
        assert!(!attempt.failed());
        assert!(
            !attempt.retry_due(generation, 0),
            "the timer of index 0 fired twice: ignored"
        );
        assert_eq!(attempt.shown(), src("https://b/1.png"));
        assert!(
            !attempt.retry_due(generation, 1),
            "a timer needs an attempt that is waiting"
        );
        assert_eq!(attempt.shown(), src("https://b/1.png"));
    }

    #[test]
    fn a_timer_of_an_earlier_round_of_the_same_source_does_not_apply() {
        // The source fails and waits, goes away and comes back before the
        // pause is over, and fails again: only its own, newer timer counts.
        let mut first = attempt("https://a/1.png", None);
        assert!(first.failed());
        let old_generation = first.generation();
        let detour = first.restarted(image_sources(Some("https://b/1.png"), None));
        let mut back = detour.restarted(image_sources(Some("https://a/1.png"), None));
        assert_eq!(
            back.shown(),
            src("https://a/1.png"),
            "the returning source starts over"
        );
        assert!(back.failed());
        assert!(
            !back.retry_due(old_generation, 0),
            "the timer of the first round does not cut the new pause short"
        );
        assert_eq!(back.shown(), Shown::Pending);
        assert!(timer_fires(&mut back, 0));
        assert_eq!(back.shown(), src("https://a/1.png?_lolc_retry=1"));
    }

    type Source = Rc<Cell<Option<Signal<String>>>>;

    /// One image whose primary source the test switches from outside, the way
    /// a parent does when the shown account changes.
    fn image_page(first: &str) -> (Page, Source) {
        let handle: Source = Rc::default();
        let first = first.to_owned();
        let page = Page::new({
            let handle = handle.clone();
            move || {
                let source = use_signal(|| first.clone());
                handle.set(Some(source));
                rsx! {
                    FallbackImg { class: "pic".to_owned(), title: String::new(), primary: Some(source()) }
                }
            }
        });
        (page, handle)
    }

    fn switch_to(page: &mut Page, handle: &Source, url: &str) {
        let mut source = handle.get().expect("the page rendered once");
        page.update(|| source.set(url.to_owned()));
    }

    #[test]
    fn an_image_that_returns_to_a_failed_source_loads_it_again() {
        let (mut page, handle) = image_page("https://a/1.png");
        assert!(page.html().contains(r#"src="https://a/1.png""#));
        page.fire_image("error", 0);
        assert!(
            page.html()
                .contains(r#"src="https://a/1.png?_lolc_retry=1""#),
            "the retry runs once the pause is over: {}",
            page.html()
        );
        page.fire_image("error", 0);
        let missing = page.html();
        assert!(missing.contains("img-missing") && !missing.contains("src="));

        switch_to(&mut page, &handle, "https://b/1.png");
        let other = page.html();
        assert!(other.contains(r#"src="https://b/1.png""#), "{other}");
        assert!(!other.contains("img-missing"), "{other}");

        switch_to(&mut page, &handle, "https://a/1.png");
        let again = page.html();
        assert!(
            again.contains(r#"src="https://a/1.png""#),
            "a source that comes back starts over: {again}"
        );
        assert!(!again.contains("img-missing"), "{again}");
    }

    #[test]
    fn an_inactive_tab_has_no_remote_source_or_retry_until_reopened() {
        let handle = Rc::new(Cell::new(None));
        let mut page = Page::new({
            let handle = handle.clone();
            move || {
                let state = use_context_provider(crate::state::AppState::new);
                use_context_provider(|| TabId::Settings);
                handle.set(Some(state.active_tab));
                rsx! {FallbackImg {class:String::new(),title:String::new(),primary:"https://a/1.png".to_owned()}}
            }
        });
        let mut tab = handle.get().unwrap();
        assert!(!page.html().contains("src="));
        page.update(|| tab.set(TabId::Settings));
        assert!(page.html().contains("https://a/1.png"));
        page.update(|| tab.set(TabId::Live));
        page.fire_image("error", 0);
        assert!(!page.html().contains("src="));
        page.update(|| tab.set(TabId::Settings));
        page.update(|| tab.set(TabId::Live));
        page.run_effects();
        assert!(!page.html().contains("src="));
        page.update(|| tab.set(TabId::Settings));
        assert!(
            !page.html().contains("src="),
            "leaving during the delay must not spend the retry while hidden"
        );
        page.run_effects();
        assert!(page.html().contains("_lolc_retry=1"));
    }

    #[test]
    fn an_image_without_a_source_has_nothing_to_retry() {
        let mut attempt = Attempt::new(Vec::new());
        assert_eq!(attempt.shown(), Shown::Empty);
        assert!(!attempt.failed());
        assert_eq!(attempt.shown(), Shown::Empty);
    }

    /// `imgEl` leaves `src` off an image without a URL — an empty source would
    /// reload the page — and hides it; the title becomes the alternative text
    /// and an image without a class carries no `class` attribute.
    #[test]
    fn a_source_less_image_renders_no_src_hides_itself_and_keeps_the_alt() {
        let page = Page::new(|| {
            rsx! {
                FallbackImg { class: String::new(), title: "Icon".to_owned(), primary: None }
            }
        });
        let html = page.html();
        assert!(
            !html.contains("src="),
            "a source-less image has no src attribute: {html}"
        );
        assert!(html.contains("hidden"), "it hides itself: {html}");
        assert!(
            !html.contains("img-missing"),
            "an image that was never sourced is not the broken-glyph state: {html}"
        );
        assert!(
            html.contains(r#"alt="Icon""#),
            "the title is the alternative text: {html}"
        );
        assert!(
            !html.contains("class="),
            "an empty class leaves the attribute off: {html}"
        );
    }
}
