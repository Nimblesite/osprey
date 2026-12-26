//! [ERR-DEADLINE-RECURSION] Every recursion the checker calls finite ends when
//! it runs. The test writes every small recursive function two grammars give,
//! keeps the ones the shipped checker accepts, runs them all and compares each
//! answer with one worked out here. A checker that accepts one endless
//! function leaves the program running until its time is up.
use crate::bounded_program::run_within_budget;
use crate::integer_walks::{self, Integer, Walk};
use crate::structural_descents::{self, Descent};
use osprey_syntax::Flavor;

/// What the checker says when it cannot tell that a call comes back.
const ENDLESS: &str = "may run forever";

/// What the shipped checker says of `declarations` with `call` spawned without
/// a deadline. Any other complaint means the text is no program.
pub(crate) enum Verdict {
    Ends,
    MayRunForever,
    NotAProgram,
}

pub(crate) fn verdict(declarations: &str, call: &str) -> Verdict {
    let source = format!("{declarations}\nlet running = spawn {call}\n");
    let parsed = osprey_syntax::parse_program_with_flavor(&source, Flavor::Default);
    if !parsed.errors.is_empty() {
        return Verdict::NotAProgram;
    }
    let errors = osprey_types::check_program(&parsed.program);
    if errors.is_empty() {
        Verdict::Ends
    } else if errors.iter().all(|e| e.message.contains(ENDLESS)) {
        Verdict::MayRunForever
    } else {
        Verdict::NotAProgram
    }
}

fn assert_answers(name: &str, source: &str, expected: &str) {
    for memory in ["gc", "arc"] {
        let run = run_within_budget(name, source, &["--run", &format!("--memory={memory}")], &[]);
        assert!(run.is_ok(), "{name}/{memory}: the program did not start");
        let Ok(run) = run else { return };
        assert_eq!(
            run.stopped,
            None,
            "{name}/{memory} never ended: {}",
            run.summary()
        );
        assert_eq!(run.code, Some(0), "{name}/{memory}: {}", run.stderr);
        assert_eq!(run.stdout, expected, "{name}/{memory}");
    }
}

fn assert_walks_reach_their_bounds(ty: &Integer) {
    let (promised, others): (Vec<Walk>, Vec<Walk>) = integer_walks::all(ty)
        .into_iter()
        .partition(Walk::is_promised);
    let accepts = |walk: &Walk| {
        matches!(
            verdict(&walk.declaration(), integer_walks::CALL),
            Verdict::Ends
        )
    };
    // Checked against the written rule too, so a checker that refuses
    // everything does not pass.
    for walk in &promised {
        assert!(accepts(walk), "{} is refused", walk.declaration());
    }
    let accepted: Vec<Walk> = promised
        .into_iter()
        .chain(others.into_iter().filter(accepts))
        .collect();
    let mut answers = String::new();
    for walk in &accepted {
        let total = walk.total();
        assert!(
            total.is_some(),
            "{} is accepted and never ends",
            walk.declaration()
        );
        answers.extend(total.map(|total| format!("{total}\n")));
    }
    assert_answers(
        &format!("walks_{}", ty.name),
        &integer_walks::program(&accepted),
        &answers,
    );
}

/// Steps toward a bound: every comparison, arm, step and way to pass the bound
/// back, for a wide and two narrow integers, from every narrow start.
#[test]
fn an_accepted_walk_over_int8_reaches_its_bound_from_every_start() {
    assert_walks_reach_their_bounds(&integer_walks::INT8);
}

#[test]
fn an_accepted_walk_over_uint8_reaches_its_bound_from_every_start() {
    assert_walks_reach_their_bounds(&integer_walks::UINT8);
}

#[test]
fn an_accepted_walk_over_int_reaches_its_bound() {
    assert_walks_reach_their_bounds(&integer_walks::INT);
}

/// Parts a pattern takes out: every pattern, one inside another, on a list, a
/// tree, a `Result`, a string and a number, with every name in reach passed back.
#[test]
fn an_accepted_descent_takes_a_smaller_part_on_every_call() {
    let mut refused = 0;
    let mut accepted: Vec<Descent> = Vec::new();
    for descent in structural_descents::all() {
        match verdict(&descent.declarations(), &descent.call()) {
            Verdict::Ends => accepted.push(descent),
            Verdict::MayRunForever => refused += 1,
            Verdict::NotAProgram => {}
        }
    }
    assert!(refused > 40, "only {refused} endless descents were tried");
    for (kind, least) in structural_descents::LEAST_ACCEPTED {
        let found = accepted.iter().filter(|d| d.kind() == *kind).count();
        assert!(
            found >= *least,
            "{kind}: {found} descents accepted, {least} end"
        );
    }
    let calls = run_within_budget(
        "descents",
        &structural_descents::program(&accepted),
        &["--run"],
        &[],
    );
    assert!(calls.is_ok(), "the descents did not start");
    let Ok(calls) = calls else { return };
    assert_eq!(
        calls.stopped,
        None,
        "a descent never ended: {}",
        calls.summary()
    );
    assert_eq!(calls.code, Some(0), "{}", calls.stderr);
    let depths: Vec<usize> = calls
        .stdout
        .lines()
        .filter_map(|l| l.parse().ok())
        .collect();
    let sizes = structural_descents::sizes(&accepted);
    assert_eq!(depths.len(), sizes.len());
    for (depth, (size, descent)) in depths.iter().zip(sizes) {
        assert!(
            *depth <= size,
            "{} called itself {depth} times on a value of {size} parts",
            descent.declarations()
        );
    }
}
