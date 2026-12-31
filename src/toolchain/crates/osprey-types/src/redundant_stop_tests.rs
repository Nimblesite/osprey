//! A search beside an editor uses one thread and ends when its answer is no
//! longer wanted: counted in function bodies inferred, never in time.
//! Implements [ANALYZER-STOP].

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::check::LATE_TRIAL_BODY_CHECKS;

/// Independent annotations that must stay beside ones that can go. Every trial
/// that infers the whole program infers `late_trial_body` too.
fn checked() -> crate::CheckedProgram {
    let functions = (0..6).map(|n| {
        format!(
            "fn need{n}(x: int) = 0\nfn spare{n}(x: string) -> string = \"a\" + x\nfn late_trial_body() -> int = need{n}(1)\n"
        )
        .replace("late_trial_body", if n == 5 { "late_trial_body" } else { "other" })
        .replace("other", &format!("other{n}"))
    });
    let parsed = osprey_syntax::parse_program(&functions.collect::<String>());
    assert_eq!(parsed.errors, Vec::new());
    crate::check_and_publish(&parsed.program).expect("the fixture checks")
}

fn bodies() -> usize {
    LATE_TRIAL_BODY_CHECKS.with(std::cell::Cell::get)
}

#[test]
fn a_search_nobody_stops_reports_what_the_full_search_reports() {
    let checked = checked();
    let full = checked.redundant_annotation_sites_owned(|_| true, &|_| false);
    assert!(full.len() >= 6, "{full:?}");
    let here = std::thread::current().id();
    let elsewhere = AtomicBool::new(false);
    let watch = || {
        let _ = elsewhere.fetch_or(std::thread::current().id() != here, Ordering::Relaxed);
        false
    };
    let until = checked.redundant_annotation_sites_until(|_| true, &|_| false, &watch);
    assert_eq!(until, Some(full));
    assert!(
        !elsewhere.load(Ordering::Relaxed),
        "a search beside an editor must use the calling thread alone"
    );
}

/// How often a search nobody stops asks: once for each body it infers.
fn polls(checked: &crate::CheckedProgram) -> usize {
    let asked = AtomicUsize::new(0);
    let count = || {
        let _ = asked.fetch_add(1, Ordering::Relaxed);
        false
    };
    let found = checked.redundant_annotation_sites_until(|_| true, &|_| false, &count);
    assert!(found.is_some());
    asked.into_inner()
}

/// Wherever the stop lands, no body is inferred after it and nothing is reported.
#[test]
fn a_stopped_search_infers_nothing_more_and_reports_nothing() {
    let checked = checked();
    let before = bodies();
    let asked = polls(&checked);
    assert!(bodies() > before, "the fixture must exercise its marker");
    assert!(asked > 20, "asked {asked} times: once per body inferred");
    for limit in 0..asked {
        assert_stops_at(&checked, limit);
    }
}

fn assert_stops_at(checked: &crate::CheckedProgram, limit: usize) {
    let polls = AtomicUsize::new(0);
    let at_stop = AtomicUsize::new(usize::MAX);
    // `true` once only: a stop stays a stop whatever is answered later.
    let stop = || {
        let now = polls.fetch_add(1, Ordering::Relaxed) == limit;
        if now {
            at_stop.store(bodies(), Ordering::Relaxed);
        }
        now
    };
    let found = checked.redundant_annotation_sites_until(|_| true, &|_| false, &stop);
    assert_eq!(found, None, "stopped at poll {limit}");
    assert_eq!(bodies(), at_stop.into_inner(), "work after poll {limit}");
}
