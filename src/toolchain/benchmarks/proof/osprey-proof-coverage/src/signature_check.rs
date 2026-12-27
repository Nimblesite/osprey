//! [PROOF-GUARD-SIGNED] The check that a signer runs before a push: what a complete run would say of
//! each of these signatures, by the same code.

use crate::gates;
use crate::signatures::{Book, Counted};
use std::path::Path;

/// `ok` or `REJECTED` for each line of the list whose text is one of `lines`, and whether all hold.
///
/// # Errors
/// When a line is no signature, or a file or a piece of evidence cannot be read.
pub fn of(repo: &Path, lines: &str) -> Result<(String, bool), String> {
    let gates = gates::load(repo)?;
    let counted = Counted::load(repo, &gates)?;
    let mut shown = String::new();
    let mut hold = true;
    for one in Book::parsed(lines)? {
        let (file, theorem) = one.theorem.split_once('#').unwrap_or_default();
        let standing = counted.standing(file, theorem)?;
        let mine = format!("{}: ", one.signer);
        let void = standing.rejected.iter().find_map(|r| r.strip_prefix(&mine));
        let signed = standing.signed.contains(&one.signer);
        let other = || standing.why.join("; ");
        let verdict = match void {
            Some(why) => format!("REJECTED {theorem} by {}: {why}", one.signer),
            None if signed => format!("ok {theorem}"),
            None => format!("REJECTED {theorem} by {}: {}", one.signer, other()),
        };
        hold = hold && void.is_none() && signed;
        shown.push_str(&verdict);
        shown.push('\n');
    }
    Ok((shown, hold))
}
