//! A bare value is a `Success` only where the `Result` is written.
//! [TYPE-GENERICS-NO-WRAP]
//!
//! Every way to put a value beside a `Result` that a type parameter stands for
//! is one program for each kind of value, so no error hides another. With the
//! bare value the program is refused once, at that place, with that message;
//! with the value wrapped it is accepted.
use super::accepted;
use osprey_syntax::Flavor::{self, Default, Ml};

const TYPES: &str = "type Two<T> = { first: T, second: T }\n\
     type Held<T> = Kept { value: T, beside: T } | Lost\n\
     type Person = { name: string, age: int }\n\
     fn some<T>(x: T) -> Result<T, string> = Success { value: x }\n\
     fn pair(a, b) = [a, b]\n\
     fn grown(xs, x) = listAppend(xs, x)\n\
     fn twice(xs, x) = grown(grown(xs, x), x)\n\
     fn chosen(c, seed, next) = if c { seed } else { next(seed) }\n";

/// A value and the type a message shows for it.
const VALUES: &[(&str, &str)] = &[
    ("5", "int"),
    ("-9223372036854775807", "int"),
    ("1.5", "float"),
    ("\"\"", "string"),
    ("\"h\u{e9}llo\"", "string"),
    ("true", "bool"),
    ("[1, 2]", "List<int>"),
    ("[\"a\"]", "List<string>"),
    (
        "Person { name: \"A\", age: 1 }",
        "{ age: int, name: string }",
    ),
];

/// Every place a value meets results that a type parameter stands for. `{r}`
/// is a result of the value and `{v}` the value itself.
const PLACES: &[(&str, &str)] = &[
    ("listAppend", "listAppend([{r}], {v})"),
    ("listAppend to many", "listAppend([{r}, {r}, {r}], {v})"),
    ("listPrepend", "listPrepend([{r}], {v})"),
    ("mapSet", "mapSet({\"a\": {r}}, \"b\", {v})"),
    ("mapSet over a key", "mapSet({\"a\": {r}}, \"a\", {v})"),
    ("through a function", "grown([{r}], {v})"),
    ("through two functions", "twice([{r}], {v})"),
    ("the second argument", "pair({r}, {v})"),
    ("named arguments", "pair(a: {r}, b: {v})"),
    ("a callback's answer", "chosen(false, {r}, fn(_r) => {v})"),
    ("a record's second field", "Two { first: {r}, second: {v} }"),
    ("a case's field", "Kept { value: {r}, beside: {v} }"),
];

/// The same where the bare value comes first, so it decides the type and the
/// result after it is what does not fit.
const FIRST: &[(&str, &str)] = &[
    ("the first argument", "pair({v}, {r})"),
    ("the first named argument", "pair(b: {r}, a: {v})"),
    ("a record's first field", "Two { first: {v}, second: {r} }"),
    ("a case's first field", "Kept { value: {v}, beside: {r} }"),
];

/// The message and line of every error in `source`.
fn found(name: &str, flavor: Flavor, source: &str) -> Vec<(u32, String)> {
    let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
    assert!(
        parsed.errors.is_empty(),
        "{name}: {:?}\n{source}",
        parsed.errors
    );
    osprey_types::check_program(&parsed.program)
        .into_iter()
        .map(|error| (error.position.map_or(0, |at| at.line), error.message))
        .collect()
}

fn needs(shown: &str) -> String {
    format!(
        "This needs a `Result<{shown}, string>`, but it is given a bare `{shown}`. \
         Wrap the value: `Success {{ value: ... }}`."
    )
}

/// The type of a record may be shown by its fields, so only the shape is fixed.
fn decodes(error: &str) -> bool {
    error.starts_with("The types `")
        && error
            .contains("do not match. Decode the `Result` with `match` or `?:` before using it as `")
}

#[test]
fn a_bare_value_beside_a_result_is_refused_and_a_wrapped_one_is_not() {
    let line = u32::try_from(TYPES.lines().count()).expect("a short prelude") + 1;
    for (value, shown) in VALUES {
        for (place, form) in PLACES.iter().chain(FIRST) {
            let name = format!("{place} with {value}");
            let result = format!("some({value})");
            let program = |given: &str| {
                let made = form.replace("{r}", &result).replace("{v}", given);
                format!("{TYPES}let made = {made}\n")
            };
            let wrapped = format!("Success {{ value: {value} }}");
            accepted(&name, Default, &program(&wrapped));
            accepted(&name, Default, &program("Error { message: \"no\" }"));
            let source = program(value);
            let errors = found(&name, Default, &source);
            if PLACES.contains(&(*place, *form)) {
                assert_eq!(errors, [(line, needs(shown))], "{name}\n{source}");
            } else {
                assert!(
                    matches!(&errors[..], [(at, error)] if *at == line && decodes(error)),
                    "{name}: {errors:#?}\n{source}"
                );
            }
        }
    }
}

const ML: &str = "some<T> : T -> Result T string\n\
     some x = Success (value = x)\n\
     grown (xs, x) = listAppend (xs, x)\n";

#[test]
fn the_ml_flavor_refuses_the_same_values() {
    for (value, shown) in [
        ("5", "int"),
        ("1.5", "float"),
        ("\"\"", "string"),
        ("true", "bool"),
    ] {
        for form in [
            "listAppend ([some {v}], {x})",
            "listPrepend ([some {v}], {x})",
            "grown ([some {v}], {x})",
        ] {
            let program = |given: &str| {
                let made = form.replace("{v}", value).replace("{x}", given);
                format!("{ML}made = {made}\n")
            };
            let wrapped = program(&format!("Success (value = {value})"));
            accepted(form, Ml, &wrapped);
            let errors = found(form, Ml, &program(value));
            assert_eq!(errors, [(4, needs(shown))], "{form} with {value}");
        }
    }
}

/// `expect` compares a bare value as its `Success`, on the expected side alone.
#[test]
fn expect_takes_a_bare_value_only_as_the_expected_one() {
    for (value, _) in VALUES {
        let some = format!("{TYPES}expect(some({value}), {value})\n");
        accepted(value, Default, &some);
        let turned = format!("{TYPES}expect({value}, some({value}))\n");
        let errors = found(value, Default, &turned);
        assert!(
            matches!(&errors[..], [(_, error)] if decodes(error)),
            "{value}: {errors:#?}"
        );
    }
}
