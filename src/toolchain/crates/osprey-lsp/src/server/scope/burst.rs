//! Documents waiting for a burst of saves to settle [LSP-DIAGNOSTICS-SCOPE]:
//! checking a project on every save of a burst kept the server busy with
//! answers the next save replaced (#384).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long the files must stay unchanged before they are checked.
const QUIET: Duration = Duration::from_millis(300);
/// The longest a document waits while changes keep arriving.
const LONGEST: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub(super) struct Burst {
    documents: VecDeque<String>,
    /// When the first and the latest change arrived.
    span: Option<(Instant, Instant)>,
}

impl Burst {
    pub(super) fn hold(&mut self, documents: impl IntoIterator<Item = String>, now: Instant) {
        for uri in documents {
            if !self.documents.contains(&uri) {
                self.documents.push_back(uri);
            }
            self.span = Some((self.span.map_or(now, |(first, _)| first), now));
        }
    }

    pub(super) fn len(&self) -> usize {
        self.documents.len()
    }

    pub(super) fn retain(&mut self, keep: impl Fn(&String) -> bool) {
        self.documents.retain(keep);
        if self.documents.is_empty() {
            self.span = None;
        }
    }

    /// When the held documents are due; `None` when nothing is held.
    pub(super) fn due(&self) -> Option<Instant> {
        let (first, latest) = self.span?;
        Some((latest + QUIET).min(first + LONGEST))
    }

    /// The held documents once they are due, else none.
    pub(super) fn settled(&mut self, now: Instant) -> VecDeque<String> {
        if self.due().is_none_or(|due| now < due) {
            return VecDeque::new();
        }
        self.span = None;
        std::mem::take(&mut self.documents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [String; 0] = [];

    fn held(burst: &mut Burst, now: Instant) -> Vec<String> {
        burst.settled(now).into()
    }

    #[test]
    fn a_burst_waits_for_quiet_but_never_past_the_longest_wait() {
        let start = Instant::now();
        let mut burst = Burst::default();
        assert_eq!((burst.due(), burst.len()), (None, 0));
        assert_eq!(held(&mut burst, start + LONGEST), NONE);
        burst.hold(["b".to_string(), "a".to_string()], start);
        burst.hold(["b".to_string()], start + QUIET / 2);
        assert_eq!(burst.len(), 2, "a repeated save holds its file once");
        assert_eq!(held(&mut burst, start + QUIET), NONE, "still settling");
        assert_eq!(held(&mut burst, start + QUIET * 3 / 2), ["b", "a"]);
        assert_eq!((burst.due(), burst.len()), (None, 0));
        let mut now = start;
        while now < start + LONGEST {
            assert_eq!(held(&mut burst, now), NONE);
            burst.hold(["c".to_string()], now);
            now += QUIET / 2;
        }
        assert_eq!(burst.due(), Some(start + LONGEST));
        assert_eq!(held(&mut burst, start + LONGEST), ["c"]);
        burst.hold(Vec::new(), now);
        assert_eq!(burst.due(), None, "a change that affects nothing waits");
    }

    #[test]
    fn retaining_nothing_clears_the_burst_span() {
        let start = Instant::now();
        let mut burst = Burst::default();
        burst.hold(["a".to_string()], start);
        burst.retain(|_| false);
        assert_eq!((burst.due(), burst.len()), (None, 0));
        burst.hold(["b".to_string()], start + LONGEST);
        assert_eq!(burst.due(), Some(start + LONGEST + QUIET));
        assert_eq!(held(&mut burst, start + LONGEST), NONE);
        assert_eq!(held(&mut burst, start + LONGEST + QUIET), ["b"]);
        burst.hold(["c".to_string(), "d".to_string()], start);
        burst.retain(|uri| uri == "d");
        assert_eq!(burst.due(), Some(start + QUIET));
        assert_eq!(held(&mut burst, start + QUIET), ["d"]);
    }
}
