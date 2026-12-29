//! What the scan worked out, for when it is asked again
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_later::Uses;
use super::alias_summaries::Effects;

/// What is asked again and again, and was worked out before.
#[derive(Default)]
pub(super) struct Memo {
    /// What the last calls did, for when things are held the same way again.
    pub(super) effects: Effects,
    /// Which names each piece of the program uses.
    pub(super) uses: Uses,
    /// What the scan did so far, for the test that nothing is done twice.
    #[cfg(test)]
    pub(super) work: Work,
}

/// The work of a scan: each function scanned and each literal run, in order.
#[cfg(test)]
#[derive(Debug, Default)]
pub(super) struct Work {
    pub(super) scans: Vec<usize>,
    /// By the site of the literal.
    pub(super) runs: Vec<usize>,
}
