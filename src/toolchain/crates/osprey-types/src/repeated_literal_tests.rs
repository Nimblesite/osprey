//! Assertions for [TYPE-WARNINGS-REPEATED-LITERAL]: a string or list literal of 12 or
//! more characters written 3 or more times in one file is a warning, in
//! every flavor, once per literal, at its first use.

use crate::{repeated_literals, REPEATED_LITERAL};
use osprey_syntax::Flavor;

fn warned(flavor: Flavor, source: &str) -> Vec<(String, u32)> {
    crate::lint_test_support::warned(flavor, source, repeated_literals, REPEATED_LITERAL)
}

#[test]
fn a_long_string_written_three_times_names_a_constant_when_borrowed() {
    let source = "fn a(s) = s == \"connection refused\"\nfn b(s) = s == \"connection refused\"\nfn c(s) = s == \"connection refused\"\nfn d(s) = s == \"connection refused\"\n";
    assert_eq!(
        warned(Flavor::Default, source),
        [(
            "The literal `\"connection refused\"` is written 4 times in this file. Name it once as a constant and use that.".to_owned(),
            1
        )]
    );
}

#[test]
fn returned_or_passed_literals_suggest_a_zero_argument_function() {
    let returned = "fn a() = \"connection refused\"\nfn b() = \"connection refused\"\nfn c() = \"connection refused\"\n";
    let passed = "fn use_it(s) = s\nfn a() = use_it(\"connection refused\")\nfn b() = use_it(\"connection refused\")\nfn c() = use_it(\"connection refused\")\n";
    let expected = "The literal `\"connection refused\"` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned();
    assert_eq!(warned(Flavor::Default, returned), [(expected.clone(), 1)]);
    assert_eq!(warned(Flavor::Default, passed), [(expected, 2)]);
}

#[test]
fn short_rare_and_distinct_literals_are_quiet() {
    // 11 characters is below the threshold; two uses are below the count;
    // literals that differ by one character are different literals; a
    // pattern literal is not an expression and cannot be a constant.
    let source = "fn a() = \"eleven char\"\nfn b() = \"eleven char\"\nfn c() = \"eleven char\"\nfn d() = \"written twice only\"\nfn e() = \"written twice only\"\nfn f() = \"almost the same 1\"\nfn g() = \"almost the same 2\"\nfn h() = \"almost the same 3\"\nfn k(s) = match s { \"pattern literal!\" => 1 \"pattern literal?\" => 2 _ => 0 }\nfn m(s) = match s { \"pattern literal!\" => 1 _ => 0 }\nfn n(s) = match s { \"pattern literal!\" => 1 _ => 0 }\n";
    assert_eq!(warned(Flavor::Default, source), Vec::<(String, u32)>::new());
}

#[test]
fn a_repeated_list_literal_warns_beside_its_strings() {
    let source = "fn a() = [100, 200, 300, 400]\nfn b() = [100, 200, 300, 400]\nfn c() = [100, 200, 300, 400]\nfn d() = [\"left-column\", \"right-column\"]\nfn e() = [\"left-column\", \"right-column\"]\nfn f() = [\"left-column\", \"right-column\"]\nfn g() = [x, 2, 3, 4, 5, 6]\nfn h() = [x, 2, 3, 4, 5, 6]\nfn i() = [x, 2, 3, 4, 5, 6]\n";
    assert_eq!(
        warned(Flavor::Default, source),
        [
            ("The literal `[100, 200, 300, 400]` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned(), 1),
            ("The literal `[\"left-column\", \"right-column\"]` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned(), 4),
            ("The literal `\"right-column\"` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned(), 4),
        ]
    );
}

#[test]
fn ml_and_python_report_the_same_literal() {
    let ml = "a () = \"connection refused\"\nb () = \"connection refused\"\nc () = \"connection refused\"\n";
    let python = "# osprey: flavor=python\ndef a():\n    return \"connection refused\"\n\n\ndef b():\n    return \"connection refused\"\n\n\ndef c():\n    return \"connection refused\"\n";
    let expected = "The literal `\"connection refused\"` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned();
    assert_eq!(warned(Flavor::Ml, ml), [(expected.clone(), 1)]);
    assert_eq!(warned(Flavor::Python, python), [(expected, 2)]);
}

#[test]
fn a_very_long_literal_is_shortened_in_the_message() {
    let text = "a sentence long enough that the warning must not quote all of it";
    let source = format!("fn a() = \"{text}\"\nfn b() = \"{text}\"\nfn c() = \"{text}\"\n");
    assert_eq!(
        warned(Flavor::Default, &source),
        [(
            "The literal `\"a sentence long enough that the…` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned(),
            1
        )]
    );
}

/// The spec counts literals "as written": the names of functions and keywords, and the words of `assert`, are the
/// compiler's or are no strings, so only the strings of the program count.
#[test]
fn clojure_counts_the_strings_of_the_program_and_not_the_words_the_compiler_adds() {
    let quiet = "(ns long-space-name)\n(defn long-function [x] x)\n(println (long-function 1) (long-function 2) (long-function 3))\n(println (map long-function [1]) (map long-function [2]) (map long-function [3]))\n(assert (= 1 1))\n(assert (= 2 2) \"two\")\n(assert (= 3 3))\n(println (:connection-refused {:connection-refused 1}) (get {} :connection-refused))\n(println 'connection-refused 'connection-refused 'connection-refused)\n";
    let warned = |source| {
        let own =
            |program: &_| repeated_literals(&crate::bundled::own_code(program, Flavor::Clojure));
        crate::lint_test_support::warned(Flavor::Clojure, source, own, REPEATED_LITERAL)
    };
    assert_eq!(warned(quiet), Vec::<(String, u32)>::new());
    let written = "(assert true \"connection refused\")\n(assert true \"connection refused\")\n(println \"connection refused\" :connection-refused)\n";
    assert_eq!(
        warned(written),
        [("The literal `\"connection refused\"` is written 3 times in this file. Name it once in a zero-argument function and call that.".to_owned(), 1)]
    );
}
