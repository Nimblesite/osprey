//! [CI-CODE-RULES] Whether two functions are alike enough to be one under two names.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The words of a function, each as a hash, in order. What it calls its parameters doesn't matter.
#[derive(Debug, Clone, Default)]
pub(crate) struct Words(Vec<u64>);

impl Words {
    /// The words of a function, from its `head` with the parameters and the result, and its `body`.
    pub(crate) fn of(head: &str, body: &str) -> Self {
        let inside: BTreeSet<&str> = words(body).collect();
        let shared: BTreeSet<&str> = words(head).filter(|word| inside.contains(word)).collect();
        let all = words(head).chain(words(body));
        let mut hashes: Vec<u64> = all
            .map(|word| hash(if shared.contains(word) { "" } else { word }))
            .collect();
        hashes.sort_unstable();
        Self(hashes)
    }

    /// Whether the two share half of their words or more.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        let both = self.0.len().saturating_add(other.0.len());
        both > 0 && self.shared(other).saturating_mul(4) >= both
    }

    fn shared(&self, other: &Self) -> usize {
        let mut left = other.0.iter().peekable();
        let found = self.0.iter().filter(|word| {
            while left.next_if(|other| other < word).is_some() {}
            left.next_if_eq(word).is_some()
        });
        found.count()
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|sign: char| !sign.is_alphanumeric() && sign != '_')
        .filter(|word| !word.is_empty())
}

fn hash(word: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    word.hash(&mut hasher);
    hasher.finish()
}
