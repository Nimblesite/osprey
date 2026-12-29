//! A value read before its record is known, in a slot written with an `any`
//! inside ([TYPE-ANY-INSIDE], docs/specs/language/0004-TypeSystem.md).
//!
//! The programs run in `any_in_late_reads.test.osp`. These state which are
//! accepted and which are not, one at a time.

use crate::testutil::{accepts, rejects};
use osprey_syntax::Flavor;

const TYPES: &str = "type Job = { prompt: List<int> }\n\
    type Boxed = { prompt: List<any> }\n\
    type Held<T> = { items: List<T> }\n\
    let job = Job { prompt: [1, 2] }\n\
    fn erased(x: any) -> any = x\n\
    fn spelled(ids: List<any>) = join(mapList(ids, toString), \" \")\n\
    fn total(ids: List<int>) = foldList(ids, 0, max)\n";

/// Check each of `bodies` after [`TYPES`].
fn each(check: fn(Flavor, String), bodies: &[&str]) {
    for body in bodies {
        check(Flavor::Default, format!("{TYPES}{body}\n"));
    }
}

#[test]
fn a_late_read_is_converted_by_a_written_slot() {
    each(
        accepts,
        &[
            "fn f(j) = spelled(j.prompt)\nprint(f(job))",
            "let f = fn(j) => spelled(j.prompt)\nprint(f(job))",
            "fn f(j) = \"${spelled(j.prompt)} ${total(j.prompt)}\"\nprint(f(job))",
            "fn f(j) = join(mapList(j.prompt, toString), \" \")\nprint(f(job))",
            "fn f(j) -> List<any> = j.prompt\nprint(spelled(f(job)))",
            "fn f(j) = Boxed { prompt: j.prompt }\nprint(spelled(f(job).prompt))",
            "fn f(rows) = spelled(rows[0] ?: [])\nprint(f([[1]]))",
            "fn f(j) = spelled(j.prompt)\nprint(f(Boxed { prompt: [erased(1)] }))",
        ],
    );
}

#[test]
fn a_late_read_is_not_converted_where_nothing_is_written() {
    each(
        rejects,
        &[
            "fn f(xs, j) = listAppend(xs, j.prompt)\nprint(\"${f([[erased(1)]], job)}\")",
            "fn f(j) = [[erased(1)], j.prompt]\nprint(\"${f(job)}\")",
            "fn f(j) = total(j.prompt)\nprint(\"${f(Boxed { prompt: [erased(1)] })}\")",
            "fn f(j) = [Held { items: [erased(1)] }, Held { items: j.prompt }]\nprint(\"${f(job)}\")",
            "fn f(j) = join(mapList(j.prompt, toString), \" \")\nprint(f({ prompt: [{ x: 1 }] }))",
            "fn f(j) = spelled(j.prompt)\nprint(f({ prompt: \"text\" }))",
        ],
    );
}

/// What no call decides takes the type of its slot, as it did before.
#[test]
fn a_read_that_nothing_decides_takes_the_type_of_its_slot() {
    each(
        accepts,
        &[
            "fn f(j) = spelled(j.prompt)\nprint(\"unused\")",
            "fn f(rows) = spelled(rows[0] ?: [])\nprint(f([]))",
            "fn f(rows) = mapList(rows, fn(j) => spelled(j.prompt))\nprint(\"${f([])}\")",
        ],
    );
}
