//! The ML half of **call-site type application** ([TYPE-GENERICS-APPLY],
//! docs/specs/language/0004-TypeSystem.md; spelling in [FLAVOR-ML-GENERICS],
//! docs/specs/language/0024-MLFlavorSyntax.md).
//!
//! Both surfaces lower to the same canonical node ([FLAVOR-BOUNDARY]), so every
//! Default assertion in `generics_apply_tests.rs` has a twin here and the two
//! flavors must agree down to the diagnostic sentence.

use crate::testutil::{fn_arity_message, spec_cases};

/// The ML twin of `IDENTITY`: the binder lives on the signature line.
const ML_IDENTITY: &str = "identity<T> : T -> T\nidentity x = x\n";
/// The ML twin of `PICK`.
const ML_PICK: &str = "pick<T, U> : (T, U) -> T\npick (first, second) = first\n";

fn ml_binding(prefix: &str, binding: &str, value: &str) -> String {
    format!("{prefix}{binding} = {value}\nprint \"${{{binding}}}\"")
}

/// An ML program: the `identity` signature followed by `body`, with no brace escaping.
fn identity_program(body: &str) -> String {
    format!("{ML_IDENTITY}{body}")
}

/// Pins `identity<call>` in a `pinned` binding — this file's dominant call shape.
fn pinned_identity(call: &str) -> String {
    ml_binding(ML_IDENTITY, "pinned", &format!("identity{call}"))
}

spec_cases! {
    /// "Call-site type arguments attach to the callee name and precede the
    /// juxtaposed argument: `identity<int> 5`."
    ml_type_application_pins_a_binder: accepts(Ml, pinned_identity("<int> 5"));

    /// The ML twin of the no-parameter-position case.
    ml_type_application_pins_a_binder_no_argument_mentions: accepts(Ml, r#"empty<T> : Unit -> List<T>
empty () = []
held = empty<int> ()
print "${length held}""#);

    /// Parenthesised ML argument tuples take type arguments too.
    ml_type_application_binds_binders_positionally: accepts(Ml, ml_binding(ML_PICK, "kept", r#"pick<int, string> (1, "two")"#));

    /// The swapped ML twin must be rejected.
    ml_swapped_type_arguments_are_rejected: rejects_with(Ml, ml_binding(ML_PICK, "kept", r#"pick<string, int> (1, "two")"#), "do not match");

    /// The arity contract lives in the shared core, so ML reports the same
    /// sentence as Default ([FLAVOR-BOUNDARY]).
    ml_type_application_arity_is_checked: rejects_with(Ml, pinned_identity("<int, string> 5"), fn_arity_message("identity", 1, 2));

    /// "A binding without a signature cannot declare function type parameters" —
    /// and so cannot be applied at a call site either.
    ml_a_binding_without_a_signature_takes_no_type_arguments: rejects_with(Ml, ml_binding("plain x = x\n", "pinned", "plain<int> 5"), fn_arity_message("plain", 0, 1));

    /// A nested ML type argument closes with `>>` here too.
    ml_a_type_argument_may_itself_be_generic: accepts(Ml, identity_program(r#"held = identity<List<int>> [1, 2]
print "${length held}""#));

    /// The ML control: `<` stays comparison under layout juxtaposition.
    ml_a_comparison_is_not_type_application: accepts(Ml, r#"lower (a, b) = a < b
flag = lower (1, 2)
print "${toString flag}""#);

    /// The ML gap rule matches Default's: `identity <int> 5` is not application.
    ml_a_gap_before_the_angle_is_not_type_application: rejects_with(Ml, pinned_identity(" <int> 5"), "`int` is not defined here. Check its spelling, or define or import it before this line.");

    /// ML variance markers are declaration-site only, at the call site as well.
    ml_a_variance_marker_at_a_call_site_is_rejected: rejects_with(Ml, pinned_identity("<out int> 5"), "unknown type `out`");

    /// Curry-by-default: the written arguments attach to the callee name, so a
    /// curried application takes them exactly once, at the front.
    ml_type_application_survives_curried_application: accepts(Ml, ml_binding("pick<T, U> : T -> U -> T\npick first second = first\n", "kept", r#"pick<int, string> 1 "two""#));

    /// The ML twin of the value-argument contradiction.
    ml_type_application_contradicting_the_value_argument_is_rejected: rejects_with(Ml, pinned_identity(r#"<int> "text""#), "The types `int` and `string` do not match");

    /// The ML twin of the expected-type contradiction, pinned by a signature.
    ml_type_application_contradicting_the_expected_type_is_rejected: rejects_with(Ml, identity_program(&ml_binding("pinned : string\n", "pinned", "identity<int> 5")), "do not match");

    /// The ML twin of "too few type arguments".
    ml_too_few_type_arguments_are_rejected_by_count: rejects_with(Ml, ml_binding(ML_PICK, "kept", r#"pick<int> (1, "two")"#), fn_arity_message("pick", 2, 1));

    /// The ML twin of the lambda rule: `\x => x` declares no binder.
    ml_a_lambda_binding_takes_no_type_arguments: rejects_with(Ml, ml_binding("f = \\x => x\n", "pinned", "f<int> 5"), fn_arity_message("f", 0, 1));

    /// A declared record is a type argument in ML too.
    ml_a_declared_record_may_be_a_type_argument: accepts(Ml, format!(
        "type Box T =\n    value : T\n{ML_IDENTITY}{}", r#"held = identity<Box<int>> (Box(value = 7))
print "${held.value}""#));

    /// A function type is a type argument in ML too.
    ml_a_function_type_may_be_a_type_argument: accepts(Ml, identity_program(r#"double n = wrapMul (n, 2)
f = identity<(int) -> int> double
print "${f 21}""#));

    /// Two written instantiations of one ML binding coexist.
    ml_two_written_instantiations_coexist: accepts(Ml, identity_program(r#"n = identity<int> 5
s = identity<string> "os"
print "${n} ${s}""#));

    /// Written arguments do not excuse a wrong value argument: applying `Unit`
    /// where `int` was pinned still fails. Curry-by-default reports it as the
    /// missing argument, which is what the written `<int>` failed to supply.
    ml_writing_type_arguments_does_not_excuse_the_value_argument: rejects_with(Ml, pinned_identity("<int> ()"), "This call passes 0 arguments, but the function takes 1. Pass exactly 1.");

    /// A pipe target has no juxtaposed argument, so it is not an application site.
    ml_type_arguments_in_a_pipe_target_are_rejected: parse_rejects_with(Ml, ml_binding(ML_IDENTITY, "pinned", r"5 |> identity<int>"), "A pipe target cannot take type arguments. Apply them where the function is called, as in `f<T> x`.");

    /// An undeclared type name is not a type argument.
    ml_an_undeclared_type_argument_is_rejected: rejects_with(Ml, pinned_identity("<Nope> 5"), "unknown type `Nope`");

    /// An empty argument list is not a type list in ML either.
    ml_an_empty_type_argument_list_is_rejected: parse_rejects_with(Ml, pinned_identity("<> 5"), "Osprey did not expect `>` in this type. Remove it, or check the code just before it.");

    /// Type application inside a lambda body and a match arm.
    ml_type_application_works_inside_lambdas_and_match_arms: accepts(Ml, identity_program(r#"wrap = \n => identity<int> n
chosen = match wrap 1
    1 => identity<string> "one"
    _ => identity<string> "other"
print "${chosen}""#));

    /// Call-site application coexists with an inferred generic effect in ML too.
    ml_type_application_coexists_with_generic_effect_instantiation: accepts(Ml, format!(
        "effect Stash T\n    take : Unit => T\n{ML_IDENTITY}{}", r#"main () =
    held =
        handle Stash
            take => identity<int> 9
        perform Stash.take ()
    print "${held}""#));
}
