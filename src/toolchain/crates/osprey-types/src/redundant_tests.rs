//! Tests for [TYPE-ANNOTATION-REDUNDANT].
//!
//! Every assertion here pins the exact diagnostic text, not a substring: the
//! message names the declaration and prints the type the reader would get by
//! deleting the annotation, and a message that stops being that precise is a
//! regression even when it still contains the word "redundant".

use crate::redundant::{redundant_annotations, TypeWarning, REDUNDANT_ANNOTATION};
use crate::testutil::parses;

use osprey_ast::Position;
use osprey_syntax::Flavor;

/// Parse under `flavor` and collect the redundancy warnings. A snippet that
/// does not parse fails the test rather than scoring as "no warnings".
pub(crate) fn warnings(flavor: Flavor, src: &str) -> Vec<TypeWarning> {
    redundant_annotations(&parses(flavor, src))
}

/// The warning messages under `flavor`, in report order.
pub(crate) fn messages(flavor: Flavor, src: &str) -> Vec<String> {
    warnings(flavor, src)
        .into_iter()
        .map(|w| w.message)
        .collect()
}

/// Assert the exact set of messages `flavor` reports for `src`, in order.
pub(crate) fn reports(flavor: Flavor, src: &str, expected: &[&str]) {
    assert_eq!(messages(flavor, src), expected, "\n{src}");
}

/// Assert `src` is clean under `flavor` — every annotation in it is earning
/// its place, or there are none.
pub(crate) fn silent(flavor: Flavor, src: &str) {
    reports(flavor, src, &[]);
}

const GREET: &str = "fn greet(name: string) -> string = \"hi \" + name\n";

#[test]
fn a_redundant_parameter_and_return_are_both_named_exactly() {
    reports(
        Flavor::Default,
        GREET,
        &[
            "The type `string` on parameter `name` of `greet` is not needed because Osprey already infers it. Remove it.",
            "The return type `string` on `greet` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn an_unannotated_function_reports_nothing() {
    silent(Flavor::Default, "fn greet(name) = \"hi \" + name\n");
}

#[test]
fn every_warning_carries_the_configurable_rule_identifier() {
    let raised = warnings(Flavor::Default, GREET);
    assert_eq!(raised.len(), 2, "{raised:?}");
    assert!(
        raised.iter().all(|w| w.rule == REDUNDANT_ANNOTATION),
        "{raised:?}"
    );
    assert_eq!(REDUNDANT_ANNOTATION, "redundant-annotation");
}

#[test]
fn a_warning_points_at_the_declaration_it_came_from() {
    let raised = warnings(Flavor::Default, &format!("\n\n{GREET}"));
    assert_eq!(
        raised.first().map(|w| w.position),
        Some(Some(Position { line: 3, column: 3 })),
        "{raised:?}"
    );
}

#[test]
fn a_redundant_let_annotation_is_reported_by_name() {
    reports(
        Flavor::Default,
        "let n: int = 42\n",
        &["The type `int` on `n` is not needed because Osprey already infers it. Remove it."],
    );
}

#[test]
fn an_empty_literal_annotation_is_load_bearing_and_kept() {
    silent(Flavor::Default, "let xs: List<int> = []\n");
}

#[test]
fn a_redundant_lambda_parameter_is_reported_against_the_lambda() {
    reports(
        Flavor::Default,
        "let exclaim = fn(s: string) => s + \"!\"\nlet r = exclaim(\"hi\")\n",
        &[
            "The type `string` on parameter `s` of `<lambda>` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn an_extern_declaration_is_never_reported() {
    // Implements [TYPE-ANNOTATION-REDUNDANT]: an `extern` has no body to infer
    // from, so its types are its declaration and can never be redundant.
    silent(
        Flavor::Default,
        "extern fn osprey_ffi_cell() -> Ptr\nlet c = osprey_ffi_cell()\n",
    );
}

#[test]
fn record_field_declarations_are_never_reported() {
    silent(
        Flavor::Default,
        "type Point = { x: int, y: int }\nlet p = Point { x: 1, y: 2 }\n",
    );
}

#[test]
fn an_ill_typed_program_reports_no_redundancy() {
    // Inference over a rejected program is a best-effort shape, so no
    // comparison against it would be trustworthy. The type errors come first.
    silent(
        Flavor::Default,
        "fn inc(x: int) -> int = x + 1\nlet r = inc(\"not an int\")\n",
    );
}

#[test]
fn a_redundant_generic_signature_reports_only_what_can_go_together() {
    // `-> T` is what keeps the declared binder `T` in use once `x: T` goes, so
    // the two cannot both be deleted and only the first is reported.
    reports(
        Flavor::Default,
        "fn identity<T>(x: T) -> T = x\nlet i = identity(42)\n",
        &[
            "The type `T` on parameter `x` of `identity` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn a_result_returning_annotation_that_matches_inference_is_still_redundant() {
    reports(
        Flavor::Default,
        "fn twice(n: int) -> Result<int, ArithFault> = checkedMul(n, 2)\n",
        &[
            "The type `int` on parameter `n` of `twice` is not needed because Osprey already infers it. Remove it.",
            "The return type `Result<int, ArithFault>` on `twice` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn a_return_annotation_naming_the_wrong_error_type_is_a_type_error_not_a_warning() {
    // `checkedMul` yields `Result<int, ArithFault>`. Naming `int` instead is a
    // mismatch the checker rejects, and a rejected program raises no warnings.
    silent(
        Flavor::Default,
        "fn twice(n: int) -> Result<int, int> = checkedMul(n, 2)\n",
    );
}

#[test]
fn each_flavor_reports_the_lines_that_flavor_lets_you_delete() {
    // Both surfaces agree the annotation is redundant and agree on the type
    // inference derives. They differ in how many warnings that is, because
    // they differ in how many things there are to delete: Default writes the
    // parameter and the return separately and either can go on its own, while
    // ML writes one header line that goes as a whole.
    reports(
        Flavor::Default,
        GREET,
        &[
            "The type `string` on parameter `name` of `greet` is not needed because Osprey already infers it. Remove it.",
            "The return type `string` on `greet` is not needed because Osprey already infers it. Remove it.",
        ],
    );
    reports(
        Flavor::Ml,
        "greet : string -> string\ngreet name = \"hi \" + name\n",
        &["The type signature on `greet` is not needed because Osprey already infers `(string) -> string`. Remove it."],
    );
}

#[test]
fn an_ml_module_body_repeating_its_signature_is_still_redundant() {
    // The `signature` block is the module's contract and is never reported.
    // A member that WRITES the same type again is judged like any other
    // function: signature elaboration marks the types it supplies
    // ([MODULES-SIGNATURE]), so a written duplicate is distinguishable from
    // the copy the compiler pushed onto an unannotated member.
    reports(
        Flavor::Ml,
        "signature Api\n    shout : string -> string\n\nmodule M : Api\n    shout : string -> string\n    shout s = s + \"!\"\n",
        &["The type signature on `shout` is not needed because Osprey already infers `(string) -> string`. Remove it."],
    );
}

#[test]
fn a_module_member_annotation_that_is_not_its_contract_is_still_reported() {
    // The carve-out is exactly the contract, not the whole module. A private
    // helper the signature never mentions is judged like any other function.
    reports(
        Flavor::Ml,
        "signature Api\n    shout : string -> string\n\nmodule M : Api\n    louder : string -> string\n    louder s = s + \"!!\"\n    shout s = louder s\n",
        &[
            "The type signature on `louder` is not needed because Osprey already infers `(string) -> string`. Remove it.",
        ],
    );
}

#[test]
fn a_signature_block_alone_reports_nothing() {
    silent(
        Flavor::Ml,
        "signature Api\n    shout : string -> string\n\nmodule M : Api\n    shout s = s + \"!\"\n",
    );
}

#[test]
fn two_redundant_functions_are_reported_in_source_order() {
    reports(
        Flavor::Default,
        "fn first(a: string) -> string = a + \"1\"\nfn second(b: string) -> string = b + \"2\"\n",
        &[
            "The type `string` on parameter `a` of `first` is not needed because Osprey already infers it. Remove it.",
            "The return type `string` on `first` is not needed because Osprey already infers it. Remove it.",
            "The type `string` on parameter `b` of `second` is not needed because Osprey already infers it. Remove it.",
            "The return type `string` on `second` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn a_nested_block_binding_is_reached() {
    reports(
        Flavor::Default,
        "fn run() -> string = {\n  let greeting: string = \"hi\"\n  greeting\n}\n",
        &[
            "The return type `string` on `run` is not needed because Osprey already infers it. Remove it.",
            "The type `string` on `greeting` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn only_the_redundant_parameter_of_a_pair_is_reported() {
    // `label` is pinned by `+`; `count` only by `toString`, which takes any,
    // so its annotation is the thing keeping the signature concrete.
    reports(
        Flavor::Default,
        "fn tag(label: string, count: int) -> string = label + toString(count)\n",
        &[
            "The type `string` on parameter `label` of `tag` is not needed because Osprey already infers it. Remove it.",
            "The return type `string` on `tag` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn a_nominal_record_parameter_annotation_is_kept_but_its_return_is_not() {
    // Erasing `p: Point` leaves a structural row that only needs an `x`, which
    // is a MORE GENERAL signature than the one written — so the parameter
    // annotation is doing work. The return type is derived either way.
    reports(
        Flavor::Default,
        "type Point = { x: int, y: int }\nfn px(p: Point) -> int = p.x\nlet v = px(Point { x: 1, y: 2 })\n",
        &["The return type `int` on `px` is not needed because Osprey already infers it. Remove it."],
    );
}

#[test]
fn a_union_typed_signature_is_reported_with_its_union_name() {
    reports(
        Flavor::Default,
        "type Color = Red | Green | Blue\nfn name(c: Color) -> string = match c {\n  Red => \"red\"\n  Green => \"green\"\n  Blue => \"blue\"\n}\nlet n = name(Red)\n",
        &[
            "The type `Color` on parameter `c` of `name` is not needed because Osprey already infers it. Remove it.",
            "The return type `string` on `name` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn a_higher_order_parameter_annotation_is_judged_like_any_other() {
    let raised = messages(
        Flavor::Default,
        "fn twice(f: (int) -> int, x: int) -> int = f(f(x))\nfn inc(n: int) -> int = wrapAdd(n, 1)\nlet r = twice(inc, 1)\n",
    );
    assert!(
        raised.contains(
            &"The type `int` on parameter `x` of `twice` is not needed because Osprey already infers it. Remove it."
                .to_string()
        ),
        "{raised:?}"
    );
}

#[test]
fn a_mutable_binding_annotation_is_reported_like_an_immutable_one() {
    reports(
        Flavor::Default,
        "effect State { set: fn(int) -> Unit }\nfn main() -> Unit = {\n  mut cell: int = 0\n  handle State {\n      set value => { cell = value }\n  }\n  perform State.set(1)\n}\n",
        &[
            "The return type `Unit` on `main` is not needed because Osprey already infers it. Remove it.",
            "The type `int` on `cell` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn an_ml_lambda_parameter_is_reported_against_the_lambda() {
    reports(
        Flavor::Ml,
        "exclaim = \\(s: string) => s + \"!\"\nr = exclaim \"hi\"\n",
        &[
            "The type `string` on parameter `s` of `<lambda>` is not needed because Osprey already infers it. Remove it.",
        ],
    );
}

#[test]
fn a_namespaced_function_is_reported_by_its_source_name_not_its_symbol() {
    reports(
        Flavor::Ml,
        "namespace tax\n\nrate : string -> string\nrate band = band + \"%\"\n",
        &["The type signature on `rate` is not needed because Osprey already infers `(string) -> string`. Remove it."],
    );
}

#[test]
fn every_message_names_a_type_and_never_leaks_a_type_variable() {
    // `t0`-style inference variables are internal. A warning that printed one
    // would be telling the reader to write a type they cannot spell.
    let raised = messages(Flavor::Default, GREET);
    assert_ne!(raised, Vec::<String>::new());
    for message in &raised {
        assert!(
            message.starts_with("The ")
                && message.contains(" is not needed because Osprey already infers "),
            "message does not open with what is redundant: {message}"
        );
        assert!(
            message.ends_with(" Remove it."),
            "message does not close with the fix: {message}"
        );
        assert!(
            !message.contains("`t0`") && !message.contains("`t1`"),
            "message leaked an inference variable: {message}"
        );
    }
}

#[test]
fn an_ml_signature_never_shifts_a_later_annotation_onto_the_wrong_declaration() {
    // An ML signature line is several annotation slots. Proofs cut the
    // program to the declarations an erasure touches (#467); a cut that
    // counted grouped sites instead of slots addressed every later
    // annotation to the wrong declaration and called a load-bearing one
    // redundant: without `float32`, `returnsFloat32` returns `float`.
    silent(
        Flavor::Ml,
        "narrow : float32 -> float32\nnarrow x = x + 0.0\nreturnsFloat32 : Unit -> float32\nreturnsFloat32 () = 0.5\nquarter : Unit -> float16\nquarter () = 0.25\n",
    );
}

/// An `any` annotation asks for an erased value, which codegen lowers as a
/// box: it is never reported, even where inference would also reach `any`
/// (a lambda over an `any` argument, a parameter an `any` return pins).
#[test]
fn any_annotations_request_erasure_and_are_never_redundant() {
    silent(
        Flavor::Default,
        "fn isInside<T>(v: any, _like: T) = (|u: any| => match u {\n    _x: T => \"the type\"\n    _ => \"another\"\n})(v)\n\
         fn eraseInner(x: any) -> Result<any, string> = Success { value: x }\n\
         fn keepAll(xs: List<any>) -> List<any> = xs\n\
         print(\"${isInside(1, 2)} ${eraseInner(3)} ${keepAll([])}\")\n",
    );
}

const TYPED_LITERALS: &str = "interface Point {
  readonly x: int;
  readonly y: int;
}
interface Segment {
  readonly from: Point;
  readonly to: Point;
}
function sum(p: Point) {
  return satAdd(p.x, p.y);
}
function origin(): Point {
  return { x: 0, y: 0 };
}
function chosen(flag): Point {
  return flag ? { x: 1, y: 2 } : { x: 3, y: 4 };
}
interface Box<T> {
  readonly value: T;
}
function go() {
  const b: Box<int> = { value: 9 };
  const a: Point = { x: 1, y: 2 };
  const s: Segment = { from: { x: 3, y: 4 }, to: { x: 5, y: 6 } };
  const named = { x: 7, y: 8 } satisfies Point;
  return [sum(a), sum(s.from), sum(origin()), sum(chosen(true)), sum(named), b.value];
}
";

/// [TYPE-RECORD-CONTEXT] A TypeScript literal is the record its annotation
/// names, so the annotation is load-bearing: deleting it breaks the program.
#[test]
fn a_typescript_annotation_that_names_a_literals_record_is_needed() {
    let errors = |src: &str| crate::check_program(&parses(Flavor::TypeScript, src));
    assert_eq!(errors(TYPED_LITERALS), []);
    for (annotated, bare) in [
        ("const a: Point =", "const a ="),
        ("const s: Segment =", "const s ="),
        ("function origin(): Point", "function origin()"),
        ("} satisfies Point;", "};"),
    ] {
        let stripped = TYPED_LITERALS.replace(annotated, bare);
        assert_ne!(stripped, TYPED_LITERALS);
        assert!(!errors(&stripped).is_empty(), "{bare} still checks");
    }
    for needed in ["`a`", "`b`", "`s`", "`origin`", "`chosen`"] {
        let raised = messages(Flavor::TypeScript, TYPED_LITERALS);
        assert!(!raised.iter().any(|m| m.contains(needed)), "{raised:?}");
    }
}

/// [TYPE-RECORD-CONTEXT] The built-in `HttpResponse` is a declared context like
/// a program's own record, for a return type and a binding, in both flavors.
#[test]
fn a_literal_takes_the_built_in_response_type_from_its_context() {
    const FIELDS: &str = r#"{ status: 200, headers: "", contentType: "text/plain", streamFd: -1, isComplete: true, partialBody: "hi" }"#;
    for (flavor, source) in [
        (
            Flavor::Default,
            format!("fn reply() -> HttpResponse = {FIELDS}\nfn code() = {{\n    let r: HttpResponse = {FIELDS}\n    r\n}}\n"),
        ),
        (
            Flavor::TypeScript,
            format!("function reply(): HttpResponse {{\n  return {FIELDS};\n}}\nfunction code() {{\n  const r: HttpResponse = {FIELDS};\n  return r;\n}}\n"),
        ),
    ] {
        assert_eq!(crate::check_program(&parses(flavor, &source)), [], "{source}");
        silent(flavor, &source);
        let short = source.replace(", partialBody: \"hi\"", "");
        assert_ne!(crate::check_program(&parses(flavor, &short)), []);
    }
}
