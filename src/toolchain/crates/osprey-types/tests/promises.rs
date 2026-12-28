//! What the checker promises about an accepted program, attacked from outside:
//! each table is a family of programs that try to break one promise, and each
//! family has twins that keep it and must stay accepted.
#[path = "promises/capabilities.rs"]
mod capabilities;
#[path = "promises/case_names.rs"]
mod case_names;
#[path = "promises/daemon_token.rs"]
mod daemon_token;
#[path = "promises/empty_rows.rs"]
mod empty_rows;
#[path = "promises/loops.rs"]
mod loops;
#[path = "promises/matches.rs"]
mod matches;
#[path = "promises/pipelines.rs"]
mod pipelines;
#[path = "promises/recursion.rs"]
mod recursion;
#[path = "promises/resume_once.rs"]
mod resume_once;
#[path = "promises/undecided_names.rs"]
mod undecided_names;
#[path = "promises/wrapping.rs"]
mod wrapping;

use osprey_syntax::Flavor;

/// Every error the checker reports for `source`, which must parse: a program
/// refused for its spelling says nothing about the promise.
fn errors(name: &str, flavor: Flavor, source: &str) -> Vec<String> {
    let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
    assert!(
        parsed.errors.is_empty(),
        "{name} does not parse: {:?}\n{source}",
        parsed.errors
    );
    osprey_types::check_program(&parsed.program)
        .into_iter()
        .map(|error| error.message)
        .collect()
}

/// A few of many programs, enough to see what is wrong with them.
fn some(programs: &[String]) -> String {
    programs
        .iter()
        .take(8)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

fn accepted(name: &str, flavor: Flavor, source: &str) {
    let found = errors(name, flavor, source);
    assert!(found.is_empty(), "{name} is refused: {found:#?}\n{source}");
}

/// `source` is refused, and for one of `reasons`.
fn refused(name: &str, flavor: Flavor, source: &str, reasons: &[&str]) {
    let found = errors(name, flavor, source);
    assert!(
        found
            .iter()
            .any(|error| reasons.iter().any(|reason| error.contains(reason))),
        "{name} is not refused for {reasons:?}: {found:#?}\n{source}"
    );
}
