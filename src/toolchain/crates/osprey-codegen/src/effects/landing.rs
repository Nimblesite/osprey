//! Where an abort lands when the function that raises it catches it: the
//! regions open around the code being lowered, innermost last.
use crate::builder::Codegen;
use crate::error::Result;
use std::ops::Range;

/// Code whose aborts land in this function.
#[derive(Clone)]
pub(crate) struct AbortRegion {
    unwind_label: String,
    /// The first owner slot filled inside: the landing releases it and those
    /// after it, and the code there still sees every owner before it.
    first_slot: usize,
}

/// Lower `body` so that an abort in it lands at `landing`, and answer with it
/// the owner slots it filled, which the landing must release.
pub(crate) fn landing_at<T>(
    cg: &mut Codegen,
    landing: &str,
    body: impl FnOnce(&mut Codegen) -> Result<T>,
) -> Result<(T, Range<usize>)> {
    open_landing(cg, landing);
    let out = body(cg);
    let slots = close_landing(cg);
    Ok((out?, slots))
}

/// Aborts raised from here on land at `landing`, until [`close_landing`].
pub(crate) fn open_landing(cg: &mut Codegen, landing: &str) {
    let unwind_label = landing.to_owned();
    let first_slot = cg.arc_slot_count;
    cg.abort.regions.push(AbortRegion {
        unwind_label,
        first_slot,
    });
}

/// Close the innermost region: the owner slots filled in it.
pub(crate) fn close_landing(cg: &mut Codegen) -> Range<usize> {
    let end = cg.arc_slot_count;
    let region = cg.abort.regions.pop();
    region.map_or(end, |region| region.first_slot)..end
}

/// The first owner slot no code can see once an abort raised here has landed:
/// none is visible after one that leaves the function.
pub(crate) fn first_slot_of_landing(cg: &Codegen) -> usize {
    cg.abort
        .regions
        .last()
        .map_or(0, |region| region.first_slot)
}

pub(crate) fn abort_exit_label(cg: &mut Codegen) -> String {
    if let Some(region) = cg.abort.regions.last() {
        return region.unwind_label.clone();
    }
    cg.abort.used_abort_exit = true;
    String::from("__abort.exit")
}
