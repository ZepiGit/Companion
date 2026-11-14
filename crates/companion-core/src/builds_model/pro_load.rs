//! The load chain of the pro builds card (`loadBuildsProbuilds` of
//! ui/main.js): one request per champion, a memo so a re-render never fetches
//! again, and a sequence number so only the newest answer renders.

use crate::sequence::LoadSequence;

/// What the card shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ProView<T> {
    /// The card is not on the page: outside Rift, or without a champion.
    #[default]
    Hidden,
    Loading,
    Ready(T),
    Failed(String),
}

/// What the page shows right now, which an answer is checked against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub champion: Option<i64>,
    pub rift: bool,
}

/// The card's state machine, generic over the response it holds.
#[derive(Debug, Clone, Default)]
pub struct ProLoad<T> {
    seq: LoadSequence,
    memo: Option<(i64, T)>,
    view: ProView<T>,
}

impl<T: Clone> ProLoad<T> {
    pub fn view(&self) -> &ProView<T> {
        &self.view
    }

    /// Brings the card in line with the page. `Some(seq)` means a fetch for
    /// `champion` has to start and its answer must carry that number.
    pub fn sync(&mut self, champion: Option<i64>, rift: bool) -> Option<u64> {
        if !rift {
            // Leaving Rift supersedes whatever is in flight; the memo stays.
            self.seq.begin();
            self.view = ProView::Hidden;
            return None;
        }
        let Some(champion) = champion else {
            // Without a champion the memo goes, so coming back to the same
            // champion fetches fresh data.
            self.memo = None;
            self.view = ProView::Hidden;
            return None;
        };
        if let Some((memo_champion, value)) = &self.memo {
            if *memo_champion == champion {
                self.view = ProView::Ready(value.clone());
                return None;
            }
        }
        self.view = ProView::Loading;
        Some(self.seq.begin())
    }

    /// Takes the answer of request `seq` for `champion`. `false` means it was
    /// dropped: a newer request or a mode change superseded it, or the page
    /// no longer shows that champion in Rift. Both answers, success and
    /// failure, are judged the same way.
    pub fn arrive(
        &mut self,
        seq: u64,
        champion: i64,
        shown: Shown,
        result: Result<T, String>,
    ) -> bool {
        if !self.seq.is_current(seq) || !shown.rift || shown.champion != Some(champion) {
            return false;
        }
        match result {
            Ok(value) => {
                self.memo = Some((champion, value.clone()));
                self.view = ProView::Ready(value);
            }
            // A failure is shown but never memoised: the next sync retries.
            Err(error) => {
                self.memo = None;
                self.view = ProView::Failed(error);
            }
        }
        true
    }
}

/// The provider names `providerDiagnosticText` hides, each with its optional
/// suffix, in the order the JS pattern lists them.
const PROVIDER_NAMES: [&[&str]; 8] = [
    &["op.gg", "opgg"],
    &["u.gg"],
    &["blitz.gg", "blitz"],
    &["mobalytics.gg", "mobalytics"],
    &["lolalytics.com", "lolalytics"],
    &["deeplol.gg", "deeplol"],
    &["probuildstats.com", "probuildstats"],
    &["parse.bot"],
];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `providerDiagnosticText` of ui/dom.js: replaces the known statistics
/// provider names (case-insensitive, whole words) with the neutral `label`;
/// status, cause and retry hints stay visible.
pub fn provider_diagnostic_text(text: &str, label: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let boundary_before = at == 0 || !is_word(chars[at - 1]);
        let matched = boundary_before
            .then(|| {
                PROVIDER_NAMES.iter().find_map(|variants| {
                    variants.iter().find_map(|name| {
                        let len = name.chars().count();
                        let end = at + len;
                        let candidate = chars.get(at..end)?;
                        let same = candidate
                            .iter()
                            .zip(name.chars())
                            .all(|(a, b)| a.to_ascii_lowercase() == b);
                        let boundary_after = chars.get(end).is_none_or(|c| !is_word(*c));
                        (same && boundary_after).then_some(len)
                    })
                })
            })
            .flatten();
        match matched {
            Some(len) => {
                out.push_str(label);
                at += len;
            }
            None => {
                out.push(chars[at]);
                at += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIFT: bool = true;

    fn shown(champion: i64) -> Shown {
        Shown {
            champion: Some(champion),
            rift: RIFT,
        }
    }

    #[test]
    fn the_first_sync_fetches_and_the_answer_renders() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("a fetch starts");
        assert_eq!(card.view(), &ProView::Loading);
        assert!(card.arrive(seq, 131, shown(131), Ok("matches")));
        assert_eq!(card.view(), &ProView::Ready("matches"));
    }

    #[test]
    fn a_synced_champion_renders_from_the_memo_without_a_fetch() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        card.arrive(seq, 131, shown(131), Ok("matches"));
        assert_eq!(card.sync(Some(131), RIFT), None);
        assert_eq!(card.view(), &ProView::Ready("matches"));
    }

    #[test]
    fn a_newer_request_drops_the_older_success_and_failure() {
        let mut card = ProLoad::<&str>::default();
        let old_ok = card.sync(Some(131), RIFT).expect("fetch");
        let old_err = card.sync(Some(222), RIFT).expect("fetch");
        let new = card.sync(Some(131), RIFT).expect("fetch");
        assert!(!card.arrive(old_ok, 131, shown(131), Ok("stale")));
        assert!(!card.arrive(old_err, 222, shown(131), Err("stale".to_owned())));
        assert_eq!(
            card.view(),
            &ProView::Loading,
            "stale answers change nothing"
        );
        assert!(card.arrive(new, 131, shown(131), Ok("fresh")));
        assert_eq!(card.view(), &ProView::Ready("fresh"));
    }

    #[test]
    fn an_answer_for_a_champion_the_page_left_is_dropped() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        // The scope moved to another champion without a new request.
        assert!(!card.arrive(seq, 131, shown(222), Ok("stale")));
        assert!(!card.arrive(
            seq,
            131,
            Shown {
                champion: None,
                rift: RIFT
            },
            Err("stale".to_owned())
        ));
        assert_eq!(card.view(), &ProView::Loading);
    }

    #[test]
    fn leaving_rift_hides_the_card_and_invalidates_the_request() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        assert_eq!(card.sync(Some(131), false), None);
        assert_eq!(card.view(), &ProView::Hidden);
        let aram = Shown {
            champion: Some(131),
            rift: false,
        };
        assert!(
            !card.arrive(seq, 131, aram, Ok("late")),
            "the mode left Rift"
        );
        assert!(
            !card.arrive(seq, 131, shown(131), Ok("late")),
            "even back in Rift the superseded request stays dropped"
        );
    }

    #[test]
    fn the_memo_survives_a_trip_through_another_mode() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        card.arrive(seq, 131, shown(131), Ok("matches"));
        card.sync(Some(131), false);
        assert_eq!(card.sync(Some(131), RIFT), None);
        assert_eq!(card.view(), &ProView::Ready("matches"));
    }

    #[test]
    fn no_champion_hides_the_card_and_forgets_the_memo() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        card.arrive(seq, 131, shown(131), Ok("matches"));
        assert_eq!(card.sync(None, RIFT), None);
        assert_eq!(card.view(), &ProView::Hidden);
        assert!(
            card.sync(Some(131), RIFT).is_some(),
            "back on the same champion fetches fresh data"
        );
    }

    #[test]
    fn a_failure_shows_and_is_not_memoised() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        assert!(card.arrive(seq, 131, shown(131), Err("down".to_owned())));
        assert_eq!(card.view(), &ProView::Failed("down".to_owned()));
        assert!(
            card.sync(Some(131), RIFT).is_some(),
            "the next sync retries"
        );
    }

    #[test]
    fn another_champion_replaces_the_memo() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        card.arrive(seq, 131, shown(131), Ok("diana"));
        let seq = card.sync(Some(222), RIFT).expect("fetch");
        assert_eq!(card.view(), &ProView::Loading);
        card.arrive(seq, 222, shown(222), Ok("jinx"));
        assert!(
            card.sync(Some(131), RIFT).is_some(),
            "Jinx's memo does not serve Diana"
        );
    }

    #[test]
    fn a_failure_drops_the_memo_of_the_champion_before() {
        let mut card = ProLoad::<&str>::default();
        let seq = card.sync(Some(131), RIFT).expect("fetch");
        card.arrive(seq, 131, shown(131), Ok("diana"));
        let seq = card.sync(Some(222), RIFT).expect("fetch");
        card.arrive(seq, 222, shown(222), Err("down".to_owned()));
        assert!(
            card.sync(Some(131), RIFT).is_some(),
            "going back fetches fresh data, like the old page that cleared its memo on an error"
        );
    }
}
