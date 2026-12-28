//! Pattern tests: constructors, variants, results and exhaustiveness.

use crate::testutil::{bad_with, check, ok};

/// The destructure fixture's shared head: a one-field record constructor.
const WRAP_HEAD: &str = "type Wrap = Wrap { value: int }\n";

#[test]
fn positional_constructor_destructures_fields() {
    // A slot holds a pattern typed at the slot's type, nested to any depth
    // ([PATTERN-NESTED]).
    ok(&format!(
        "{WRAP_HEAD}fn unwrap(w: Wrap) -> int = match w {{\n\
          Wrap(v) => v\n\
        }}\n"
    ));
    ok(&format!(
        "{WRAP_HEAD}type Box = Box {{ item: Wrap }}\n\
          fn deep(b: Box) -> int = match b {{\n\
            Box(Wrap(v)) => v\n\
          }}\n"
    ));
    let tree = "type Tree = Leaf | Node(Tree, Tree)\nfn f(t) = match t {\n";
    for (arms, expected) in [
        // A value no arm reaches is shown as a pattern.
        (
            "  Node(Leaf, _) => 1\n  Node(Node(_, _), Leaf) => 2\n  Leaf => 0\n",
            "This match has no arm for `Node(Node(_, _), Node(_, _))`. Add an arm for it, or a `_` arm.",
        ),
        // An arm the earlier arms already cover is unreachable.
        (
            "  Node(_, _) => 1\n  Node(Leaf, Leaf) => 2\n  Leaf => 0\n",
            "This match arm can never run because earlier arms already cover every value `Node(Leaf, Leaf)` matches. Remove it.",
        ),
    ] {
        let errs = check(&format!("{tree}{arms}}}\n"));
        assert!(errs.iter().any(|e| e.message == expected), "{errs:?}");
    }
    // A nested slot is typed at its own type.
    assert!(
        !check(&format!("{tree}  Node(1, _) => 1\n  _ => 0\n}}\n")).is_empty(),
        "an int pattern in a Tree slot must be rejected"
    );
}

#[test]
fn record_constructor_pattern_unifies_owner() {
    // A `Ctor { fields }` pattern over a record type ties the discriminant to
    // the record owner type.
    ok("type Point = { x: int, y: int }\n\
        fn getx(p: Point) -> int = match p {\n\
          Point { x, y } => x\n\
        }\n");
}

#[test]
fn bare_result_variant_bindings_match_the_builtin() {
    // `Success`/`Error` as bare bindings over a real Result match the builtin
    // variants and bind nothing.
    ok("fn truthy(r: Result<int, string>) -> int = match r {\n\
          Success => 1\n\
          Error { message: _ } => 0\n\
        }\n");
}

#[test]
fn nullary_union_variant_bindings_unify_and_are_exhaustive() {
    // No catch-all: each nullary binding is a variant, exercising both the
    // binding-unify path and exhaustiveness via `pattern_ctor_name`.
    ok("type Color = Red | Green | Blue\n\
        fn name(c: Color) -> string = match c {\n\
          Red => \"r\"\n\
          Green => \"g\"\n\
          Blue => \"b\"\n\
        }\n");
}

#[test]
fn non_exhaustive_union_reports_missing_variants() {
    let errs = check(
        "type Color = Red | Green | Blue\n\
         fn name(c: Color) -> string = match c {\n\
           Red => \"r\"\n\
           Green => \"g\"\n\
         }\n",
    );
    assert!(errs
        .iter()
        .any(|e| e.message.contains("has no arm for") && e.message.contains("Blue")));
}

/// `describe` matching `arms` over a union with a positional, a named and
/// a nullary variant.
fn describe_shape(arms: &str) -> String {
    format!(
        "type Shape = Circle(int) | Square {{ side: int }} | Dot\n\
         fn describe(s) = match s {{\n{arms}}}\n"
    )
}

// A bare variant name selects that variant whether or not it carries a
// payload — what ML's `Circle =>` and codegen's `pattern_ctor` already do.
// The checker read a bare *payload* variant as a variable binding, so the
// arm covered no variant, repeated none, and left the scrutinee untyped
// ([TYPE-MATCH-EXHAUSTIVE]).
#[test]
fn bare_payload_variant_arms_cover_their_variants() {
    ok(&describe_shape(
        "Circle => \"circle\"\nSquare => \"square\"\nDot => \"dot\"\n",
    ));
}

#[test]
fn bare_payload_variant_arm_leaves_the_others_missing() {
    // Accepted without a diagnostic, `describe(Dot)` runs off the last arm
    // into codegen's `unreachable`.
    bad_with(
        &describe_shape("Circle => \"circle\"\n"),
        "This match on `Shape` has no arm for Square, Dot. Add the missing arms, or a `_` arm.",
    );
}

#[test]
fn bare_payload_variant_arm_repeated_is_unreachable() {
    bad_with(
        &describe_shape("Circle => \"circle\"\nCircle => \"again\"\n_ => \"other\"\n"),
        "This match arm can never run because an earlier arm already matches `Circle`. Remove it.",
    );
}

#[test]
fn bare_payload_variant_arm_ties_the_scrutinee_to_its_union() {
    // Accepted without a diagnostic, `describe(7)` reaches clang as
    // `bitcast i8* 7 to i64*`.
    let src =
        describe_shape("Circle => \"circle\"\n_ => \"other\"\n") + "let wrong = describe(7)\n";
    bad_with(
        &src,
        "The types `Shape` and `int` do not match. Change one side so both have the same type.",
    );
}

#[test]
fn an_uppercase_name_is_a_case_and_a_lowercase_one_binds() {
    // [PATTERN-CASE-NAMES] No type has a case `X`, so nothing can match it.
    bad_with(
        "fn f(v) = match v {\n\
          X => 1\n\
        }\n",
        "`X` is not a known constructor, so this pattern can never match. Check its spelling, or declare a type with the variant `X`.",
    );
    ok("fn f(v) = match v {\n\
          x => x\n\
        }\n");
    // An uppercase name that IS a real variant of the union is fine.
    ok("type Color = Red | Green\n\
        fn g(c: Color) -> int = match c {\n\
          Red => 1\n\
          Green => 2\n\
        }\n");
}

#[test]
fn result_pattern_with_an_unknown_field_binds_a_fresh_var() {
    // `Success { value, surplus }` binds the canonical `value` to the
    // success payload and a fresh var for a LATER, non-role field — the
    // first binder is the payload by role, whatever it is spelled
    // [FLAVOR-ML-MATCH].
    ok("fn f(r: Result<int, string>) -> int = match r {\n\
          Success { value, surplus } => value\n\
          Error { message: message } => 0\n\
        }\n");
}

#[test]
fn renamed_result_binders_bind_the_payload_by_role() {
    // `Success { renamed }` binds the success payload under `renamed`,
    // exactly as `Success { value }` binds it under `value`, so a generic
    // callee reached through the renamed binder keeps its element type
    // (#283). A fresh-variable binding instead left the callee's `T`
    // unconstrained and codegen refused the closure as still generic.
    let parsed = osprey_syntax::parse_program_with_flavor(
        "type Evidence = { evidenceId: string }\n\
         type Section = { records: List<Evidence> }\n\
         type Focus = { picked: string }\n\
         fn find<T>(xs: List<T>, p: fn(T) -> bool) -> Result<T, string> = match xs {\n\
             [] => Error { message: \"missing\" }\n\
             [head, ...tail] => match p(head) {\n\
                 true => Success { value: head }\n\
                 false => find(tail, p)\n\
             }\n\
         }\n\
         fn detail(focus: Focus) -> Result<Evidence, string> =\n\
             match Success { value: Section { records: [Evidence { evidenceId: \"a\" }] } } {\n\
                 Error { message: message } => Error { message: \"no section\" }\n\
                 Success { section } => match find(section.records, fn(record) => record.evidenceId == focus.picked) {\n\
                     Success { record } => Success { value: record }\n\
                     Error { message: message } => Error { message: \"not found\" }\n\
                 }\n\
             }\n",
        osprey_syntax::Flavor::Default,
    );
    let types = crate::infer_program(&parsed.program);
    let lambdas: Vec<String> = types.lambdas.values().map(ToString::to_string).collect();
    assert!(!lambdas.is_empty(), "the closure survives inference");
    assert!(
        types.lambdas.values().all(|ty| !crate::has_type_var(ty)),
        "every residual lambda is concrete: {lambdas:?}"
    );
}

#[test]
fn unknown_constructor_pattern_is_an_error_but_binds_fields() {
    bad_with(
        "fn f(v) = match v {\n\
           Bogus { a, b } => a\n\
           _ => 0\n\
         }\n",
        "`Bogus` is not a known constructor, so this pattern can never match. Check its spelling, or declare a type with the variant `Bogus`.",
    );
}

#[test]
fn list_patterns_bind_head_tail_and_prefix() {
    ok("fn classify(xs) = match xs {\n\
          [] => \"empty\"\n\
          [single] => \"one\"\n\
          [head, ...tail] => \"many\"\n\
        }\n");
}

#[test]
fn structural_pattern_over_a_record_value_binds_field_types() {
    // Matching a record *value* (not a nominal annotation) makes the
    // discriminant a real `Type::Record`, so structural binding reads the
    // field's declared type.
    ok("type Point = { x: int, y: int }\n\
        fn sum() -> int = match Point { x: 1, y: 2 } {\n\
          { x, y } => x + y\n\
        }\n");
}

#[test]
fn type_annotated_pattern_binds_the_named_type() {
    ok("fn f(v) = match v {\n\
          n: Int => n\n\
          _ => 0\n\
        }\n");
}

#[test]
fn nullary_record_owner_pattern_unifies() {
    // `type Foo = Foo` is a nullary record constructor; matching it ties the
    // discriminant to the empty-record owner type (`ctor_owner_ty`'s
    // record arm).
    ok("type Foo = Foo\n\
        fn f(x: Foo) -> int = match x {\n\
          Foo => 1\n\
        }\n");
}

#[test]
fn result_owner_constructor_pattern_autowraps_payload() {
    // A `Success { value }` pattern over a non-Result discriminant auto-wraps
    // it as the success payload, and `Error { message: message }` binds a string.
    ok("fn f(n: int) -> int = match n {\n\
          Success { value } => value\n\
          Error { message: message } => 0\n\
        }\n");
}

#[test]
fn result_is_not_a_boolean_condition_and_bool_matches_stay_exhaustive() {
    let condition_errors = check("fn f(r: Result<int, string>) -> int = r ? 1 : 0\n");
    assert!(condition_errors
        .iter()
        .any(|e| e.message.contains("Result") && e.message.contains("bool")));

    bad_with(
        "let x = match true { true => 1 }\n",
        "This match on `bool` must cover both",
    );
}

#[test]
fn bare_result_annotation_uses_the_no_args_unwrap_fallback() {
    // A bare `Result` annotation (no type args) is still a Result; matching a
    // A literal cannot directly match a Result wrapper.
    bad_with(
        "fn f(r: Result) -> int = match r {\n\
           0 => 0\n\
           _ => 1\n\
         }\n",
        "Result",
    );
}

#[test]
fn lowercase_binding_is_a_legal_catch_all() {
    // A genuine lower-case variable binding still absorbs the remaining
    // variants, keeping a partial union match legal.
    ok("type Color = Red | Green | Blue\n\
        fn name(c: Color) -> string = match c {\n\
          Red => \"r\"\n\
          other => \"?\"\n\
        }\n");
}

#[test]
fn misspelled_uppercase_variant_is_not_a_catch_all() {
    // `Bleu` is not a `Color` variant: it must be reported rather than
    // silently absorbing the missing variants as a catch-all.
    bad_with(
        "type Color = Red | Green | Blue\n\
         fn name(c: Color) -> string = match c {\n\
           Red => \"r\"\n\
           Bleu => \"?\"\n\
         }\n",
        "Bleu",
    );
}

#[test]
fn arm_after_a_catch_all_is_unreachable() {
    bad_with(
        "type Color = Red | Green | Blue\n\
         fn name(c: Color) -> string = match c {\n\
           Red => \"r\"\n\
           _ => \"?\"\n\
           Green => \"g\"\n\
         }\n",
        "can never run",
    );
}

#[test]
fn duplicate_variant_arm_is_unreachable() {
    let errs = check(
        "type Color = Red | Green | Blue\n\
         fn name(c: Color) -> string = match c {\n\
           Red => \"r\"\n\
           Green => \"g\"\n\
           Red => \"r2\"\n\
           Blue => \"b\"\n\
         }\n",
    );
    assert!(
        errs.iter()
            .any(|e| e.message.contains("can never run") && e.message.contains("Red")),
        "expected a duplicate-variant unreachable error: {errs:?}"
    );
}

#[test]
fn top_level_list_or_open_row_and_nested_any_matches_enforce_exhaustiveness() {
    // OF-16 (#553): top-level List matches, nested Result/bool/any elements,
    // literal or-patterns, and refutable open rows must reject missing arms.
    for (source, expected) in [
        (
            "fn badStrList(xs: List<string>) -> string = match xs {\n  [] => \"empty\"\n  [a, b, ..._] => a + \":\" + b\n}\n",
            "`[_]`",
        ),
        (
            "fn badSingleEmpty(xs: List<string>) -> string = match xs {\n  [] => \"empty\"\n}\n",
            "`[_, ..._]`",
        ),
        (
            "fn badSingleCons(xs: List<int>) -> int = match xs {\n  [a, ..._] => a\n}\n",
            "`[]`",
        ),
        (
            "fn badTwo(xs: List<int>) -> int = match xs {\n  [] => 0\n  [a] => a\n}\n",
            "`[_, _, ..._]`",
        ),
        (
            "fn badNestedBool(xs: List<bool>) -> int = match xs {\n  [] => 0\n  [true, ..._] => 1\n  [_, true, ..._] => 2\n}\n",
            "`[false]`",
        ),
        (
            "fn badResList(xs: List<Result<int, ArithFault>>) -> int = match xs {\n  [] => 0\n  [Success { value }, ..._] => value\n}\n",
            "Error",
        ),
        (
            "fn badAnyList(xs: List<any>) -> string = match xs {\n  [] => \"empty\"\n  [n: int, ..._] => toString(n)\n}\n",
            "`[_, ..._]`",
        ),
        (
            "fn badAnyListBool(xs: List<any>) -> int = match xs {\n  [] => 0\n  [true, ..._] => 1\n  [false, ..._] => 2\n}\n",
            "`[_, ..._]`",
        ),
        (
            "fn badAnyOpt(x: Option<any>) -> string = match x {\n  None => \"none\"\n  Some { value: n: int } => toString(n)\n}\n",
            "Some",
        ),
        (
            "fn badAnyOptBool(x: Option<any>) -> int = match x {\n  None => 0\n  Some { value: true } => 1\n  Some { value: false } => 2\n}\n",
            "Some",
        ),
        (
            "type Box<T> = Box { v: T }\nfn badAnyBox(b: Box<any>) -> int = match b {\n  Box { v: n: int } => n\n}\n",
            "Box",
        ),
        (
            "fn badResAnyBool(r: Result<any, string>) -> int = match r {\n  Success { value: true } => 1\n  Success { value: false } => 2\n  Error { message: _ } => 3\n}\n",
            "Success { value: _ }",
        ),
        (
            "fn badOrInt(n: int) -> string = match n {\n  1 | 2 => \"small\"\n}\n",
            "does not cover every value",
        ),
        (
            "fn badOrStr(s: string) -> int = match s {\n  \"a\" | \"b\" => 1\n}\n",
            "does not cover every value",
        ),
        (
            "type Rec = { a: int, b: int }\nfn badOpenRow(r: Rec) -> int = match r {\n  { a: 1, .. } => 1\n}\n",
            "no arm",
        ),
        (
            "fn redundantList(xs: List<int>) -> int = match xs {\n  [] => 0\n  [a, ..._] => a\n  [x] => x\n}\n",
            "can never run",
        ),
    ] {
        bad_with(source, expected);
    }
    crate::testutil::catches_implicitly("fn badResListWild(xs: List<Result<int, ArithFault>>) -> int = match xs {\n  [] => 0\n  [Success { value }, ..._] => value\n  _ => 0\n}\n", 1);
    // Exhaustive controls stay accepted across every form.
    ok("type Rec = { a: int, b: int }\n\
        fn listBoth(xs: List<string>) -> string = match xs {\n  [] => \"empty\"\n  [h, ..._] => h\n}\n\
        fn listReversed(xs: List<int>) -> int = match xs {\n  [h, ..._] => h\n  [] => 0\n}\n\
        fn listLengths(xs: List<int>) -> int = match xs {\n  [] => 0\n  [a] => a\n  [a, b, ..._] => wrapAdd(a, b)\n}\n\
        fn listBool(xs: List<bool>) -> int = match xs {\n  [] => 0\n  [true, ..._] => 1\n  [false, ..._] => 2\n}\n\
        fn listRes(xs: List<Result<int, ArithFault>>) -> int = match xs {\n  [] => 0\n  [Success { value }, ..._] => value\n  [Error { message: _ }, ..._] => -1\n}\n\
        fn listAny(xs: List<any>) -> string = match xs {\n  [] => \"empty\"\n  [n: int, ..._] => toString(n)\n  [_, ..._] => \"other\"\n}\n\
        fn orInt(n: int) -> string = match n {\n  1 | 2 => \"small\"\n  _ => \"other\"\n}\n\
        fn openRow(r: Rec) -> int = match r {\n  { a: 1, .. } => 1\n  { a, .. } => a\n}\n");
}

#[test]
fn constructor_pattern_rejects_unknown_fields_and_extra_positional_slots() {
    // #578: reading or binding a field a variant does not declare must fail
    // during --check across named shorthand, named alias, nullary variant, and
    // TypeScript switch cases, never slipping through to a codegen crash.
    bad_with(
        "type Signal = Replied | Failed { error: string }\n\
         fn why(s: Signal) -> string = match s {\n\
           Replied => \"ok\"\n\
           Failed { message } => message\n\
         }\n",
        "`Failed` has no field `message`. Use one of its fields: `error`.",
    );
    bad_with(
        "type Signal = Replied | Failed { error: string }\n\
         fn why(s: Signal) -> string = match s {\n\
           Replied => \"ok\"\n\
           Failed { message: m } => m\n\
         }\n",
        "`Failed` has no field `message`. Use one of its fields: `error`.",
    );
    bad_with(
        "type Signal = Replied | Failed { error: string }\n\
         fn why(s: Signal) -> string = match s {\n\
           Replied { error } => error\n\
           Failed { error } => error\n\
         }\n",
        "`Replied` has no fields, so it has no field `error`. Remove the `error` field.",
    );
    bad_with(
        "type Pair = Pair(int, string)\n\
         fn firstOf(p: Pair) -> int = match p {\n\
           Pair(a, _, _) => a\n\
         }\n",
        "`Pair` has 2 fields, but this pattern binds 3. Remove the extra field pattern.",
    );
    // Valid controls: named fields, aliases, positional fields, `Ctor { _ }`.
    ok("type Signal = Replied | Failed { error: string }\n\
        type Pair = Pair(int, string)\n\
        fn why(s: Signal) -> string = match s {\n\
          Replied => \"ok\"\n\
          Failed { error } => error\n\
        }\n\
        fn whyAlias(s: Signal) -> string = match s {\n\
          Replied => \"ok\"\n\
          Failed { error: msg } => msg\n\
        }\n\
        fn firstOf(p: Pair) -> int = match p {\n\
          Pair(a, _) => a\n\
        }\n");
    ok("module Geo {\n\
          export type Edge = Line { length: int } | Arc { sweep: int }\n\
          export fn edgeName(e) = match e {\n\
            Line { _ } => \"line\"\n\
            Arc { sweep } => \"arc ${sweep}\"\n\
          }\n\
        }\n\
        type Shape = Circle { radius: int } | Box { wide: int, tall: int }\n\
        fn shapeName(s: Shape) -> string = match s {\n\
          Circle { _ } => \"circle\"\n\
          Box { _ } => \"box\"\n\
        }\n");
}
