//! Shared `#[cfg(test)]` helpers for the type-checker unit tests.
//!
//! Every test module parses a snippet (asserting it is syntactically valid),
//! runs [`check_program`](crate::check::check_program), and asserts on the
//! resulting diagnostics. These helpers hoist that boilerplate so each module
//! re-uses one canonical copy via `use crate::testutil::*;`.

use crate::check::check_program;
use crate::error::TypeError;
use osprey_ast::{Program, Stmt};
use osprey_syntax::{parse_program_with_flavor, Flavor};

/// Parse `src` under `flavor`, failing the test if the snippet does not parse:
/// a program that never reaches the checker (or analyzer) must not be scored
/// as "no diagnostics".
/// A per-flavor fixture table has no TypeScript column yet
/// ([FLAVOR-TS-EFFECTS]); reaching one is a test bug.
pub(crate) fn no_typescript_fixture() -> ! {
    panic!("this fixture has no TypeScript-flavor spelling yet ([FLAVOR-TS-EFFECTS])")
}

pub(crate) fn parses(flavor: Flavor, src: &str) -> Program {
    let parsed = parse_program_with_flavor(src, flavor);
    assert!(
        parsed.errors.is_empty(),
        "{flavor} flavor rejected the snippet at parse time: {:?}\n{src}",
        parsed.errors
    );
    parsed.program
}

/// Parse under `flavor` + type-check, returning the diagnostics.
pub(crate) fn typecheck(flavor: Flavor, src: &str) -> Vec<TypeError> {
    check_program(&parses(flavor, src))
}

/// Parse + type-check a Default-flavor snippet, returning the diagnostics.
pub(crate) fn check(src: &str) -> Vec<TypeError> {
    typecheck(Flavor::Default, src)
}

/// Parse + type-check, asserting the snippet is well-typed (no diagnostics).
pub(crate) fn ok(src: &str) {
    accepts(Flavor::Default, src);
}

/// Parse + type-check, asserting at least one type error is reported.
pub(crate) fn bad(src: &str) -> Vec<TypeError> {
    let errs = check(src);
    assert!(!errs.is_empty(), "expected a type error, got none");
    errs
}

/// `src` beside its diagnostics — the shared body of [`accepts`] and
/// [`rejects`], which print the snippet when the count surprises them.
fn checked(flavor: Flavor, src: impl AsRef<str>) -> (String, Vec<TypeError>) {
    let src = src.as_ref().to_string();
    let errs = typecheck(flavor, &src);
    (src, errs)
}

/// Assert `src` is accepted whole under `flavor`: parsed AND well-typed.
pub(crate) fn accepts(flavor: Flavor, src: impl AsRef<str>) {
    let (src, errs) = checked(flavor, src);
    assert!(
        errs.is_empty(),
        "{flavor}: unexpected type errors: {errs:?}\n{src}"
    );
}

/// Assert the CHECKER rejects `src` with a diagnostic containing `needle`. A
/// rejection for any other reason — a syntax error included — fails the test,
/// so a feature that is merely unparseable can never masquerade as checked.
pub(crate) fn rejects_with(flavor: Flavor, src: impl AsRef<str>, needle: impl AsRef<str>) {
    let (src, needle) = (src.as_ref(), needle.as_ref());
    let errs = typecheck(flavor, src);
    assert!(
        errs.iter().any(|e| e.message.contains(needle)),
        "{flavor}: expected a diagnostic containing {needle:?}, got {errs:?}\n{src}"
    );
}

/// Assert a Default-flavor snippet is rejected with a diagnostic containing
/// `needle` — the `bad(…)` plus `errs.iter().any(…)` pair these modules would
/// otherwise repeat once per case.
pub(crate) fn bad_with(src: &str, needle: &str) {
    rejects_with(Flavor::Default, src, needle);
}

/// Assert a Default-flavor snippet is well-typed and warns, for `arms` of its
/// arms, that they catch a failure without naming it ([ERR-MATCH]).
pub(crate) fn catches_implicitly(src: &str, arms: usize) {
    ok(src);
    let program = parses(Flavor::Default, src);
    let found = crate::check_and_publish(&program, &[]).map(|checked| {
        let warnings = checked.implicit_failures().iter();
        warnings
            .filter(|w| w.message.contains("without explicitly handling it"))
            .count()
    });
    assert_eq!(found, Ok(arms), "{src}");
}

/// Assert the PARSER rejects `src` with a syntax error containing `needle`. The
/// frontend is where some spellings are refused outright (a variance marker at
/// a call site, an empty type-argument list), so [`rejects_with`] cannot express
/// them: it requires a clean parse.
pub(crate) fn parse_rejects_with(flavor: Flavor, src: impl AsRef<str>, needle: impl AsRef<str>) {
    let (src, needle) = (src.as_ref(), needle.as_ref());
    let parsed = parse_program_with_flavor(src, flavor);
    assert!(
        parsed.errors.iter().any(|e| e.message.contains(needle)),
        "{flavor}: expected a syntax error containing {needle:?}, got {:?}\n{src}",
        parsed.errors
    );
}

/// Assert the CHECKER rejects `src`, whatever the wording. Used where the claim
/// is that a relation does NOT hold, and pinning one sentence would over-specify
/// which of several true diagnostics must be the one reported.
pub(crate) fn rejects(flavor: Flavor, src: impl AsRef<str>) {
    let (src, errs) = checked(flavor, src);
    assert!(
        !errs.is_empty(),
        "{flavor}: expected a type error, got none\n{src}"
    );
}

/// The call-site arity contract's exact wording ([GENERICS-CTOR-ARITY]).
pub(crate) fn fn_arity_message(name: &str, declared: usize, written: usize) -> String {
    arity_message("function", name, declared, written)
}

/// The construction-site arity wording ([GENERICS-CTOR-ARITY]).
pub(crate) fn ctor_arity_message(name: &str, declared: usize, written: usize) -> String {
    arity_message("constructor", name, declared, written)
}

/// The effect-row instantiation arity wording ([EFFECTS-GENERIC-DECL]).
pub(crate) fn effect_arity_message(name: &str, declared: usize, written: usize) -> String {
    arity_message("effect", name, declared, written)
}

/// "The function `f` takes 1 type argument, but 2 were given. Pass exactly 1."
fn arity_message(kind: &str, name: &str, declared: usize, written: usize) -> String {
    let noun = if declared == 1 {
        "type argument"
    } else {
        "type arguments"
    };
    let given = if written == 1 { "was" } else { "were" };
    format!(
        "The {kind} `{name}` takes {declared} {noun}, but {written} {given} given. Pass exactly {declared}."
    )
}

/// The declaration-site variance diagnostic, from
/// `src/osprey/examples/failscompilation/variance_out_in_input_position.ospo`. `kind` is
/// `field` for a type declaration and `operation` for an effect declaration
/// ([TYPE-VARIANCE-POSITIONS], [EFFECTS-GENERIC-DECL]).
pub(crate) fn variance_position_message(
    param: &str,
    marker: &str,
    position: &str,
    kind: &str,
    name: &str,
    owner: &str,
) -> String {
    format!(
        "The type parameter `{param}` is declared `{marker} {param}`, but it is used in \
         {position} position in {kind} `{name}` of `{owner}`. Change the marker to match how \
         `{param}` is used, or remove it."
    )
}

/// One `#[test]` per spec sentence, without one hand-written wrapper per
/// sentence. Every row keeps its own name, its own doc comment and its own
/// test binary entry — only the `#[test] fn … { verb(Flavor::…, …) }` scaffold
/// is written once here instead of once per case. `verb` is any assertion
/// above, so a row reads as the claim it pins:
///
/// ```ignore
/// spec_cases! {
///     /// A written argument pins the callee's binder.
///     pins_a_binder: accepts(Default, format!("{IDENTITY}print(\"${{identity<int>(5)}}\")"));
///     /// The swapped twin must not check.
///     swapped_is_rejected: rejects_with(Default, SWAPPED, "do not match");
/// }
/// ```
macro_rules! spec_cases {
    ($(
        $(#[$meta:meta])*
        $name:ident: $verb:ident($flavor:ident, $($arg:expr_2021),+ $(,)?);
    )*) => {
        $(
            $(#[$meta])*
            #[test]
            fn $name() {
                crate::testutil::$verb(osprey_syntax::Flavor::$flavor, $($arg),+);
            }
        )*
    };
}
pub(crate) use spec_cases;

/// The same collapse for assertions that take no flavor — a module's own
/// helpers, say. A row is one or more calls, so a case that pins a claim in
/// both directions keeps both assertions in one test:
///
/// ```ignore
/// plain_cases! {
///     /// `List<out T>` accepts its own element type.
///     list_accepts_the_identical_element: flows(BUILTINS, "List<int>", "listInt()");
///     /// …and refuses the coercion either way.
///     list_refuses_the_coercion: blocked(B, "List<Result<int, E>>", "listInt()"),
///                                blocked(B, "List<int>", "listRes()");
/// }
/// ```
macro_rules! plain_cases {
    ($(
        $(#[$meta:meta])*
        $name:ident: $($verb:ident($($arg:expr_2021),* $(,)?)),+ ;
    )*) => {
        $(
            $(#[$meta])*
            #[test]
            fn $name() {
                $($verb($($arg),*);)+
            }
        )*
    };
}
pub(crate) use plain_cases;

/// Bind `value` to `name`. A hand-built expression under test must be bound
/// rather than left in statement position, where its value would be
/// discarded and rejected by [BLOCK-DISCARD].
pub(crate) fn bind(name: &str, value: osprey_ast::Expr) -> Stmt {
    Stmt::Let {
        name: name.into(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: None,
    }
}
