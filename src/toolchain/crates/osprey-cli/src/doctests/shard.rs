//! Splitting a run's documented declarations over CI jobs, so a package whose
//! every example compiles a large program spreads over all of them.
//! Implements [DOC-DOCTEST-HARNESS].

use std::env::VarError;

const SHARD_ENV: &str = "OSPREY_DOCTEST_SHARD";

/// The 1-based `(part, parts)` that `OSPREY_DOCTEST_SHARD=part/parts` names;
/// unset runs everything as `(1, 1)`.
pub(super) fn configured() -> Result<(usize, usize), String> {
    match std::env::var(SHARD_ENV) {
        Ok(value) => parse(&value).ok_or_else(|| {
            format!("{SHARD_ENV} must be part/parts with 1 <= part <= parts, not `{value}`")
        }),
        Err(VarError::NotPresent) => Ok((1, 1)),
        Err(VarError::NotUnicode(_)) => Err(format!("{SHARD_ENV} must be valid UTF-8")),
    }
}

fn parse(value: &str) -> Option<(usize, usize)> {
    let (part, parts) = value.split_once('/')?;
    let (part, parts) = (part.parse::<usize>().ok()?, parts.parse::<usize>().ok()?);
    (1..=parts).contains(&part).then_some((part, parts))
}

/// Whether the declaration at `index` belongs to `part` of `parts`: every
/// `parts`-th one from the `part`-th.
pub(super) fn selects((part, parts): (usize, usize), index: usize) -> bool {
    index % parts == part - 1
}
