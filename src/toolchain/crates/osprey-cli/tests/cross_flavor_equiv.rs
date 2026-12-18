//! Cross-flavor equivalence ([FLAVOR-CURRY], [FLAVOR-LAYER],
//! [FLAVOR-LOWER-CONTRACT],
//! docs/specs/language/0023-LanguageFlavors.md). ML **curries by default** and offers a
//! second *uncurried* surface, so it mirrors BOTH Default function forms at the
//! canonical AST (modulo source positions). Three buckets pin the boundary:
//!
//! 1. ML curried `add x y = …` (sugar for `add = \x -> \y -> …`) ≡ Default
//!    *explicit-curry* `fn add(x) = fn(y) => …` — a one-parameter
//!    [`Stmt::Function`] whose body is an [`Expr::Lambda`].
//! 2. ML uncurried `add (x, y) = …` ≡ Default *multi-parameter* `fn add(x, y)` —
//!    one flat two-parameter [`Stmt::Function`], the `(int, int) -> int` shape.
//! 3. The two are NOT interchangeable: ML curried `add x y` differs from Default
//!    multi-parameter `fn add(x, y)`. Currying is a real semantic difference, not
//!    a spelling — each ML surface form mirrors its own Default twin and no other.

use osprey_syntax::{parse_program_with_flavor, Flavor};

#[path = "common/effect_execution.rs"]
mod effect_execution;
#[path = "../../testkit.rs"]
mod testkit;

/// The canonical AST as a debug string with every source `Position { … }`
/// payload scrubbed, so structural equality ignores spans.
fn canonical(src: &str, flavor: Flavor) -> String {
    let parsed = parse_program_with_flavor(src, flavor);
    assert!(
        parsed.errors.is_empty(),
        "unexpected {flavor} syntax errors: {:?}",
        parsed.errors
    );
    osprey_ast::canonical::without_positions(&parsed.program)
}

/// Default and ML spellings that must (or must not) lower to the same
/// canonical AST: `(default, ml, equal, why)`.
const CANONICAL_PAIRS: [(&str, &str, bool, &str); 4] = [
    // A `///`-documented Default function and its `(** … *)` ML twin lower to
    // the SAME DocComment: the doc body markup is flavor-neutral, only the
    // sigil differs ([DOC-MODEL], [DOC-ATTACH], [DOC-BODY-MARKDOWN],
    // [DOC-SECTIONS], [DOC-SIGIL-DEFAULT], [DOC-SIGIL-ML], [FLAVOR-BOUNDARY]).
    // Both are curried single-param functions so the whole AST matches.
    (
        "/// Doubles `x`.\n///\n/// # Returns\n/// twice x\nfn dbl(x) = fn(y) => x + y\n",
        "(** Doubles `x`.\n\n    # Returns\n    twice x *)\ndbl x y = x + y\n",
        true,
        "a documented function must lower to an identical DocComment in both flavors",
    ),
    // ML curries by default, so the multi-binding `add x y = …` IS the Default
    // explicit-curry chain: Function { params: [x] } returning Lambda { [y] }.
    (
        "fn add(x) = fn(y) => x + y\n",
        "add x y = x + y\n",
        true,
        "curried ML multi-binding must equal Default explicit-curry",
    ),
    // ML's uncurried surface `add (x, y) = …` is one flat two-parameter
    // Function, the mirror twin of every multi-parameter Default function.
    (
        "fn add(x, y) = x + y\n",
        "add (x, y) = x + y\n",
        true,
        "ML uncurried tuple binding must equal Default multi-param",
    ),
    // Currying is a real semantic difference, not a spelling: the curried ML
    // chain never lowers to the two-parameter Default form.
    (
        "fn add(x, y) = x + y\n",
        "add x y = x + y\n",
        false,
        "Default multi-param must NOT equal the curried ML multi-binding",
    ),
];

#[test]
fn flavor_spellings_lower_to_the_expected_canonical_ast() {
    for (default, ml, equal, why) in CANONICAL_PAIRS {
        let same = canonical(default, Flavor::Default) == canonical(ml, Flavor::Ml);
        assert_eq!(same, equal, "{why}:\n{default}\n{ml}");
    }
}

/// [TYPE-RECORD-UPDATE] Qualification and type application construct even when
/// the last segment is lowercase; `_` is a type name only in this context.
#[test]
fn record_heads_lower_identically_across_flavors() {
    for (head, variant) in [
        ("_", "TypeConstructor"),
        ("Ids::id", "TypeConstructor"),
        ("box<int>", "TypeConstructor"),
        ("Point", "TypeConstructor"),
        ("point", "Update"),
        ("_point", "Update"),
    ] {
        let default = canonical(&format!("let value = {head} {{ x: 1 }}\n"), Flavor::Default);
        let ml = canonical(&format!("value = {head}(x = 1)\n"), Flavor::Ml);
        assert!(default.contains(variant), "{head}: {default}");
        assert_eq!(default, ml, "record head {head}");
    }
}

/// [FLAVOR-PYTHON-TYPING] Inferred Python-flavor values use the same native ABI.
#[test]
fn python_hm_inference_executes_polymorphism_and_constrained_closures() {
    let source = r#"from typing import Callable
def identity(x):
    return x
def constly(value):
    return lambda ignored: value
held: Callable[[str], int] = constly(9)
def apply(callback: Callable[[str], int]):
    return callback("nested")
nested: Callable[[Callable[[str], int]], int] = apply
alias = identity
def parsed(text):
    match parseInt(text):
        case Success(value=value):
            return value
        case Error(message=message):
            return 0
def split_rows(text, separator):
    return split(text, separator)
def kept(text, separator):
    match split_rows(text, separator):
        case Success(value=parts):
            return Success(value=join(filterList(parts, lambda part: part != ""), ":"))
        case Error(message=message):
            return Error(message=message)
numbers = [alias(7), held("ignored")]
words = {"answer": alias("seven")}
print(f"{numbers[0]}:{numbers[1]}:{words["answer"]}:{identity(True)}:{parsed("42")}:{parsed("bad")}:{nested(held)}:{kept("a,,b", ",")}:{kept("x", "")}")
"#;
    effect_execution::assert_flavored_output(
        "python_hm",
        "py",
        source,
        "Success(7):Success(9):Success(seven):true:42:0:9:Success(a:b):Error(split: separator must not be empty)\n",
    );
}

const NAMED_PATTERN_ALIAS_PROGRAM: &str = r#"class Issue:
    issues: list[str]
def combine(first, rest):
    match rest:
        case Issue(issues=issues):
            match first:
                case Issue(issues=earlier):
                    return join(listConcat(earlier, issues), ":")
class Pair:
    first: str
    second: str
def siblings(items):
    match items:
        case [Issue(issues=left), Issue(issues=right)]:
            return join(listConcat(left, right), ":")
        case _:
            return "different"
def retained(issues, item):
    match item:
        case Issue(issues=alias):
            callback = lambda suffix: join(listConcat(listConcat(issues, alias), [suffix]), ":")
            return callback("tail")
def reordered(pair):
    match pair:
        case Pair(second=right, first=left):
            return left + ":" + right
def partial(pair):
    match pair:
        case Pair(second=right):
            return right
def result_alias(value, result):
    match result:
        case Success(value=inside):
            return value + ":" + inside
        case Error(message=inside):
            return value + ":error:" + inside
def ignored(item):
    match item:
        case Issue(issues=_):
            return "ignored"
def callable_packet(result):
    match result:
        case Success(value=message):
            return message("call")
        case Error(message=value):
            return len(value)
class Packet:
    payload: str
def packet(result):
    match result:
        case Success(value=message):
            return message.payload
        case Error(message=value):
            return value
def main():
    left = Issue(issues=["left"])
    right = Issue(issues=["right"])
    pair = Pair(first="first", second="second")
    print(f"{combine(left, right)}:{combine(right, left)}|{siblings([left, right])}|{siblings([right, left])}|{siblings([])}|{retained(["outer"], right)}|{reordered(pair)}|{partial(pair)}|{result_alias("outer", Success(value="inner"))}|{result_alias("outer", Error(message="bad"))}|{ignored(left)}|{packet(Success(value=Packet(payload="packet")))}:{packet(Error(message="refused"))}|{callable_packet(Success(value=lambda word: len(word)))}:{callable_packet(Error(message="denied"))}")
"#;

/// [FLAVOR-PYTHON-CLASS], [PATTERN-RESULT-BINDERS]: labels never bind hidden names.
#[test]
fn python_named_pattern_aliases_preserve_nested_and_sibling_values() {
    effect_execution::assert_flavored_output(
        "python_pattern_alias",
        "py",
        NAMED_PATTERN_ALIAS_PROGRAM,
        "left:right:right:left|left:right|right:left|different|outer:right:tail|first:second|second|outer:inner|outer:error:bad|ignored|packet:refused|4:6\n",
    );
    for (extension, source) in [
        (
            "osp",
            r#"type Packet = { payload: string }
fn packet(result) = match result {
    Success { message } => message.payload
    Error { value } => value
}
print(packet(Success { value: Packet { payload: "packet" } }) + ":" + packet(Error { message: "refused" }))
"#,
        ),
        (
            "osp",
            r#"type Packet = { payload: string }
fn packet(result) = match result {
    Success(found) => found.payload
    Error(reason) => reason
}
print(packet(Success { value: Packet { payload: "packet" } }) + ":" + packet(Error { message: "refused" }))
"#,
        ),
        (
            "ospml",
            r#"type Packet =
    payload : string
packet result = match result
    Success message => message.payload
    Error value => value
print (packet (Success(value = Packet(payload = "packet"))) + ":" + packet (Error(message= "refused")))
"#,
        ),
    ] {
        effect_execution::assert_flavored_output(
            "result_role",
            extension,
            source,
            "packet:refused\n",
        );
    }
    for (name, source, diagnostic) in [
        (
            "unknown_field",
            "class Item:\n    value: int\ndef read(item):\n    match item:\n        case Item(missing=other):\n            return other\nprint(read(Item(value=1)))\n",
            "`Item` has no field `missing`. Use one of its fields: `value`.",
        ),
        (
            "duplicate_field",
            "class Item:\n    value: int\ndef read(item):\n    match item:\n        case Item(value=left, value=right):\n            return left + right\nprint(read(Item(value=1)))\n",
            "The pattern names the field `value` more than once. Keep only one.",
        ),
        (
            "result_field",
            "def read(item):\n    match item:\n        case Success(message=other):\n            return other\n        case Error:\n            return 0\nprint(read(Success(value=1)))\n",
            "expected pattern field `value`",
        ),
    ] {
        for memory in ["gc", "arc"] {
            let output = effect_execution::execute(name, "py", source, memory)
                .expect("run rejected pattern");
            assert!(
                !output.status.success(),
                "{name}/{memory} accepted an invalid pattern"
            );
            assert!(
                output.stdout.is_empty(),
                "{name}/{memory} ran invalid source"
            );
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(diagnostic),
                "{name}/{memory}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

const CONDITIONAL_DECL_CASES: &[(&str, &str, &str)] = &[
    (
        "cond_decl_default_if",
        "osp",
        r#"fn pick(n) = if n > 0 {
    let doubled = wrapMul(n, 2)
    doubled
} else if n == 0 {
    let zero = 0
    zero
} else {
    let adjusted = wrapSub(n, 2)
    adjusted
}
print("${toString(pick(3))}|${toString(pick(0))}|${toString(pick(-2))}")
"#,
    ),
    (
        "cond_decl_default_ternary",
        "osp",
        r#"fn pick(n) = n > 0 ? {
    let doubled = wrapMul(n, 2)
    doubled
} : (n == 0 ? {
    let zero = 0
    zero
} : {
    let adjusted = wrapSub(n, 2)
    adjusted
})
print("${toString(pick(3))}|${toString(pick(0))}|${toString(pick(-2))}")
"#,
    ),
    (
        "cond_decl_ml_two_way",
        "ospml",
        r#"pick n =
    if n > 0 =>
        doubled = wrapMul (n, 2)
        doubled
    else if n == 0 =>
        zero = 0
        zero
    else
        adjusted = wrapSub (n, 2)
        adjusted
print "${toString (pick 3)}|${toString (pick 0)}|${toString (pick (-2))}"
"#,
    ),
    (
        "cond_decl_ml_multi_way",
        "ospml",
        r#"pick n = if
    n > 0 =>
        doubled = wrapMul (n, 2)
        doubled
    n == 0 =>
        zero = 0
        zero
    else =>
        adjusted = wrapSub (n, 2)
        adjusted
print "${toString (pick 3)}|${toString (pick 0)}|${toString (pick (-2))}"
"#,
    ),
    (
        "cond_decl_python",
        "py",
        r#"def pick(n: int) -> int:
    if n > 0:
        doubled = wrapMul(n, 2)
        return doubled
    elif n == 0:
        zero = 0
        return zero
    else:
        adjusted = wrapSub(n, 2)
        return adjusted
print(f"{pick(3)}|{pick(0)}|{pick(-2)}")
"#,
    ),
    (
        "cond_decl_typescript",
        "ts",
        r"function pick(n) {
    if (n > 0) {
        const doubled = wrapMul(n, 2);
        return doubled;
    } else if (n === 0) {
        const zero = 0;
        return zero;
    } else {
        const adjusted = wrapSub(n, 2);
        return adjusted;
    }
}
console.log(`${pick(3)}|${pick(0)}|${pick(-2)}`);
",
    ),
    (
        "cond_decl_dart",
        "dart",
        r"int pick(int n) {
  if (n > 0) {
    final doubled = wrapMul(n, 2);
    return doubled;
  } else if (n == 0) {
    final zero = 0;
    return zero;
  } else {
    final adjusted = wrapSub(n, 2);
    return adjusted;
  }
}
void main() {
  print('${pick(3)}|${pick(0)}|${pick(-2)}');
}
",
    ),
];

/// #530 [GRAMMAR-IF-ELSE] [FLAVOR-ML-IF]: declarations inside conditional
/// branches behave identically across every flavor and spelling on one golden.
#[test]
fn conditional_branch_declarations_agree_across_all_flavors() {
    for &(name, extension, source) in CONDITIONAL_DECL_CASES {
        effect_execution::assert_flavored_output(name, extension, source, "6|0|-4\n");
    }
}
