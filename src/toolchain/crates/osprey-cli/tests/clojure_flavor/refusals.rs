//! What the Clojure flavor refuses, and what it says ([FLAVOR-CLOJURE-REFUSED],
//! [FLAVOR-CLOJURE-ERRORS]): at compile time with the place, or as an error of
//! the running program with Clojure's class for it.
use super::{runs, writes};
use std::io::Result;

/// Forms the flavor does not have, each with the words for it.
const UNSUPPORTED: [(&str, &str); 31] = [
    ("(iterate inc 1)", "`iterate`"),
    ("(cycle [1])", "`cycle`"),
    ("(lazy-seq nil)", "`lazy-seq`"),
    ("(atom 1)", "`atom`"),
    ("(swap! 1 inc)", "`swap!`"),
    ("(volatile! 1)", "`volatile!`"),
    ("(binding [a 1] a)", "`binding`"),
    ("(defmacro m [x] x)", "`defmacro`"),
    ("(defrecord R [a])", "`defrecord`"),
    ("(defprotocol P (f [x]))", "`defprotocol`"),
    ("(defmulti f :a)", "`defmulti`"),
    ("(deftype T [a])", "`deftype`"),
    (r#"(println #"a+")"#, "regular expressions here"),
    (r#"(format "%d" 1)"#, "`format`"),
    (
        "(println 1/2)",
        "ratios, `N` and `M` numbers and radix numbers",
    ),
    (
        "(println 1N)",
        "ratios, `N` and `M` numbers and radix numbers",
    ),
    (
        "(println 1.5M)",
        "ratios, `N` and `M` numbers and radix numbers",
    ),
    ("(sorted-map 1 2)", "`sorted-map`"),
    ("(sorted-set 1)", "`sorted-set`"),
    ("(print 1)", "`print`"),
    ("(pr 1)", "`pr`"),
    (r#"(.toUpperCase "a")"#, "`.toUpperCase`"),
    ("(Math/sqrt 4)", "`Math/sqrt`"),
    ("(println (try 1 (catch Foo e 2)))", "catching `Foo`"),
    ("(ns a (:require [foo.bar :as b]))", "the library `foo.bar`"),
    (
        "(ns a (:import java.util.Date))",
        "this part of `ns`. Use `:require`",
    ),
    ("(println (b/x 1))", "`b/x`"),
    (
        "(println @a)",
        "`@`, because it has no atoms or other mutable references",
    ),
    (
        "(println #'inc)",
        "`#'`, because it has no vars at run time",
    ),
    (
        "(println `(a ~b))",
        "syntax quotes, because it has no macros of your own",
    ),
    (r#"(println #inst "2020")"#, "tagged literals"),
];

/// Mistakes, each with its place and the whole message.
const MISTAKES: [(&str, &str); 31] = [
    ("(range)", "1:0: `range` is called with 0 arguments, but it takes 1, 2 or 3. Pass that many."),
    ("(repeat 1)", "1:0: `repeat` is called with 1 argument, but it takes 2. Pass that many."),
    ("(println 99999999999999999999)", "1:9: The integer literal `99999999999999999999` does not fit in a 64-bit `int`. Use a value in its range."),
    ("(println {:a 1 :a 2})", "1:15: This key is written twice. Remove one of them."),
    ("(println {:a})", "1:9: This map has a key without a value. Write a value after each key."),
    ("(println #{1 1})", "1:13: This value is written twice. Remove one of them."),
    ("(println #{[1 \"a\"] [1 \"a\"]})", "1:19: This value is written twice. Remove one of them."),
    ("(println {[1] :x\n [1] :y})", "2:1: This key is written twice. Remove one of them."),
    ("(println #{{:a #{1}} {:a #{1}}})", "1:21: This value is written twice. Remove one of them."),
    ("(println (inc 1 2))", "1:9: `inc` is called with 2 arguments, but it takes 1. Pass that many."),
    ("(println (missing 1))", "1:9: Clojure cannot find `missing` here. Define it above this line, or check its spelling."),
    ("(println missing)", "1:9: Clojure cannot find `missing` here. Define it above this line, or check its spelling."),
    ("(defn f [a] a) (f)", "1:15: `f` is called with 0 arguments, but it takes 1. Pass that many."),
    ("(defn f [a] a) (defn f [b] b)", "1:21: `f` is defined twice in this file. Rename one of them."),
    ("(def a 1) (def a 2)", "1:15: `a` is defined twice in this file. Rename one of them."),
    ("(let [a] a)", "1:0: Clojure cannot read this form. Write it as `(let [name value] body)`."),
    ("(if)", "1:0: Clojure cannot read this form. Write it as `(if test then else)`."),
    ("(println (loop [i 0] (+ 1 (recur 1))))", "1:26: `recur` is not the last thing its `loop` or function does. Move it to the end of a branch, or call the function by its name."),
    ("(recur 1)", "1:0: `recur` is not the last thing its `loop` or function does. Move it to the end of a branch, or call the function by its name."),
    ("(println (let [x 1] (quote)))", "1:20: Clojure cannot read this form. Write it as `(quote form)`."),
    ("(println 1", "1:0: Osprey cannot read the code near `(println 1"),
    ("(println 1))", "1:11: Osprey cannot read the code near `)`. Check for a missing or extra bracket, comma, operator or keyword."),
    ("(println (try 1 (catch)))", "1:16: Clojure cannot read this form. Write it as `(catch Exception e handler)`."),
    (r#"(println ("a" 1))"#, "1:10: This value is called like a function, and it is not one. Remove the brackets around it, or write a function first."),
    ("(println ^:private x)", "1:9: Clojure cannot find `x` here. Define it above this line, or check its spelling."),
    ("(println (nil 1))", "1:10: This value is called like a function, and it is not one. Remove the brackets around it, or write a function first."),
    ("(println (1 2))", "1:10: This value is called like a function, and it is not one. Remove the brackets around it, or write a function first."),
    ("(fn [a & b & c] a)", "1:0: Clojure cannot read this form. Write it as `(fn [parameters] body)`."),
    ("(case 1 1 2 1 3)", "1:0: Two clauses of this `case` have the same constant. Remove one of them."),
    ("(ns a (:refer-clojure :exclude [first])) (println (first [1]))", "1:50: Clojure cannot find `first` here. Define it above this line, or check its spelling."),
    ("(ns a (:refer-clojure :only [first]))", "1:6: Clojure cannot read this form. Write it as `(:refer-clojure :exclude [name])`."),
];

/// Errors only the running program can find: what it prints before it ends.
const FAILURES: [(&str, &str); 11] = [
    ("(println (+ nil 1))", "Execution error (NullPointerException): nil is not a number: nil"),
    ("(println (let [a 1 b 1] #{a b}))", "Execution error (IllegalArgumentException): Duplicate key: 1"),
    ("(println '{[1] 1 [1] 2})", "Execution error (IllegalArgumentException): Duplicate key: [1]"),
    ("(throw 1)", "Execution error (ClassCastException): An integer is not an exception: 1"),
    ("(first 5)", "Execution error (IllegalArgumentException): Don't know how to create ISeq from: 5"),
    (r#"(println (+ 1 "x"))"#, r#"Execution error (ClassCastException): A string is not a number: "x""#),
    (r#"(throw (ex-info "stop" {:a 1}))"#, "Execution error (ExceptionInfo): stop"),
    ("(println (/ 1 0))", "Execution error (ArithmeticException): Divide by zero"),
    ("(println (/ 1 3))", "Execution error (ArithmeticException): 1/3 is a ratio, which Osprey's Clojure flavor does not have. Divide by a double, or use quot"),
    ("(println (nth [1] 4))", "Execution error (IndexOutOfBoundsException): Index out of bounds"),
    ("(assert false)", "Execution error (AssertionError): Assert failed: false"),
];

#[test]
fn a_form_the_flavor_does_not_have_is_refused_by_name() -> Result<()> {
    for (source, message) in UNSUPPORTED {
        assert_refused(
            source,
            &format!(
                "Osprey's Clojure flavor does not support {message}. Rewrite this code without it."
            ),
        )?;
    }
    Ok(())
}

#[test]
fn a_mistake_is_reported_at_its_place() -> Result<()> {
    for (source, message) in MISTAKES {
        assert_refused(source, message)?;
    }
    Ok(())
}

fn assert_refused(source: &str, message: &str) -> Result<()> {
    let output = writes("refused", source, &["--check"])?;
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{source}: accepted");
    assert!(said.contains(message), "{source}: {said}");
    let errors = said.lines().filter(|line| line.contains("refused.clj:"));
    assert_eq!(
        errors.count(),
        1,
        "one mistake, one error: {source}: {said}"
    );
    Ok(())
}

/// The first form that throws ends the program: nothing after it runs
/// ([FLAVOR-CLOJURE-TOP-LEVEL]).
#[test]
fn an_error_nobody_catches_ends_the_program() -> Result<()> {
    for (source, message) in FAILURES {
        let program = format!("(println :before)\n{source}\n(println :after)\n");
        for memory in super::MODES {
            let output = runs("failed", &program, memory)?;
            let printed = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
            assert_eq!(
                printed,
                format!(":before\n{message}\n"),
                "{source}/{memory}"
            );
            assert_eq!(output.status.code(), Some(1), "{source}/{memory}");
        }
    }
    Ok(())
}
