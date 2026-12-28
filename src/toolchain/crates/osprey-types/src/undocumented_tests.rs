//! Assertions for [DOC-EXPORT-REQUIRED] and [DOC-EXPORT-EXAMPLE-REQUIRED]: an
//! exported declaration without a documentation comment, or a callable one
//! whose comment shows no example, is a warning in both flavors.

use crate::{documentation_warnings, UNDOCUMENTED_EXPORT, UNEXAMPLED_EXPORT};
use osprey_syntax::{parse_program_with_flavor, Flavor};

/// The messages `rule` raises for `source`, each one positioned.
fn raised(flavor: Flavor, source: &str, rule: &str) -> Vec<String> {
    let parsed = parse_program_with_flavor(source, flavor);
    assert!(parsed.errors.is_empty(), "{source}\n{:?}", parsed.errors);
    documentation_warnings(&parsed.program, flavor)
        .into_iter()
        .filter(|warning| warning.rule == rule)
        .inspect(|warning| assert!(warning.position.is_some(), "{warning:?}"))
        .map(|warning| warning.message)
        .collect()
}

/// The first sentence of each message `rule` raises: what is missing.
fn issues(flavor: Flavor, source: &str, rule: &str) -> Vec<String> {
    raised(flavor, source, rule)
        .into_iter()
        .map(|message| match message.split_once(". ") {
            Some((what, _)) => format!("{what}."),
            None => message,
        })
        .collect()
}

fn messages(flavor: Flavor, source: &str) -> Vec<String> {
    issues(flavor, source, UNDOCUMENTED_EXPORT)
}

fn unexampled(flavor: Flavor, source: &str) -> Vec<String> {
    issues(flavor, source, UNEXAMPLED_EXPORT)
}

#[test]
fn every_callable_default_export_needs_an_example() {
    let source = "/// Shapes.\nmodule Shapes {\n    /// A shape.\n    export type Shape = Dot | Circle { r: int }\n    /// Logging.\n    export effect Log {\n        /// Writes a line.\n        write: fn(string) -> Unit\n        /// Flushes.\n        ///\n        /// # Examples\n        /// ```osprey\n        /// print(1)\n        /// ```\n        flush: fn() -> Unit\n    }\n    /// One.\n    export let unit = 1\n    /// Area of a shape.\n    export fn area(s) = 0\n    /// Twice.\n    ///\n    /// # Examples\n    /// ```osprey\n    /// print(twice(2))\n    /// ```\n    /// ```output\n    /// 4\n    /// ```\n    export fn twice(x) = x * 2\n    /// Prose only.\n    ///\n    /// # Examples\n    /// Call it with a number.\n    export fn prose(x) = x\n    /// Inner.\n    export module Inner {\n        /// One.\n        export fn one() = 1\n    }\n    /// Private.\n    fn hidden() = 0\n}\n";
    assert_eq!(
        unexampled(Flavor::Default, source),
        [
            "The exported operation `Shapes::Log.write` has no example.",
            "The exported value `Shapes::unit` has no example.",
            "The exported function `Shapes::area` has no example.",
            "The exported function `Shapes::prose` has no example.",
            "The exported function `Shapes::Inner::one` has no example.",
        ]
    );
}

#[test]
fn an_undocumented_export_is_reported_only_as_undocumented() {
    let source = "namespace demo\n\nmodule Api\n    export double x = x * 2\n";
    let parsed = parse_program_with_flavor(source, Flavor::Ml);
    let rules: Vec<&str> = documentation_warnings(&parsed.program, Flavor::Ml)
        .iter()
        .map(|warning| warning.rule)
        .collect();
    assert_eq!(rules, [UNDOCUMENTED_EXPORT, UNDOCUMENTED_EXPORT]);
}

#[test]
fn an_ml_export_with_an_example_is_quiet() {
    let source = "(** The arithmetic API. *)\nmodule Api\n    (** Twice `x`.\n    # Examples\n    ```osprey\n    print \"${Api::double 2}\"\n    ```\n    *)\n    export double x = x * 2\n    (** Thrice `x`. *)\n    export triple x = x * 3\n";
    assert_eq!(
        unexampled(Flavor::Ml, source),
        ["The exported function `Api::triple` has no example."]
    );
}

#[test]
fn an_undocumented_ml_export_is_named_with_its_module() {
    let source = "namespace demo\n\nmodule Api\n    export double x = x * 2\n";
    assert_eq!(
        messages(Flavor::Ml, source),
        [
            "The module `Api` exports code but has no doc comment.",
            "The exported function `Api::double` has no doc comment.",
        ]
    );
}

#[test]
fn documented_exports_and_private_items_are_quiet() {
    let source = "(** The arithmetic API. *)\nmodule Api\n    (** Twice `x`. *)\n    export double x = x * 2\n    helper x = x\n";
    assert_eq!(messages(Flavor::Ml, source), Vec::<String>::new());
}

#[test]
fn an_inner_module_comment_documents_the_module() {
    let source = "module Api {\n    //! The arithmetic API.\n    /// Twice `x`.\n    export fn double(x) = x * 2\n}\n";
    assert_eq!(messages(Flavor::Default, source), Vec::<String>::new());
}

#[test]
fn every_kind_of_default_export_needs_documentation() {
    let source = "/// Shapes.\nmodule Shapes {\n    export type Shape = Dot | Circle { r: int }\n    export effect Log { write: fn(string) -> Unit }\n    export let unit = 1\n    /// Area of a shape.\n    export fn area(s) = 0\n    export module Inner {\n        /// One.\n        export fn one() = 1\n    }\n}\n";
    assert_eq!(
        messages(Flavor::Default, source),
        [
            "The exported type `Shapes::Shape` has no doc comment.",
            "The exported effect `Shapes::Log` has no doc comment.",
            "The exported value `Shapes::unit` has no doc comment.",
            "The exported module `Shapes::Inner` has no doc comment.",
        ]
    );
}

#[test]
fn a_module_without_exports_needs_no_documentation() {
    let source = "module Internal {\n    fn helper(x) = x\n}\n";
    assert_eq!(messages(Flavor::Default, source), Vec::<String>::new());
}

/// Each documentation warning names what is missing, then tells the reader
/// how to add it in their own flavor's doc comment ([DOC-EXPORT-REQUIRED],
/// [DOC-EXPORT-EXAMPLE-REQUIRED]).
#[test]
fn a_documentation_warning_says_how_to_fix_it_in_each_flavor() {
    for (flavor, undocumented, unexampled, comment) in [
        (Flavor::Default, "/// Api.\nmodule Api {\n    export fn twice(x) = x * 2\n}\n", "/// Api.\nmodule Api {\n    /// Twice.\n    export fn twice(x) = x * 2\n}\n", "`///` doc comment"),
        (Flavor::Ml, "(** Api. *)\nmodule Api\n    export twice x = x * 2\n", "(** Api. *)\nmodule Api\n    (** Twice. *)\n    export twice x = x * 2\n", "`(** ... *)` doc comment"),
        (Flavor::Python, "# osprey: namespace=demo\n# osprey: module=Api\n\"\"\"Api.\"\"\"\n__all__ = [\"twice\"]\n\ndef twice(x):\n    return x * 2\n", "# osprey: namespace=demo\n# osprey: module=Api\n\"\"\"Api.\"\"\"\n__all__ = [\"twice\"]\n\ndef twice(x):\n    \"\"\"Twice.\"\"\"\n    return x * 2\n", "docstring"),
        (Flavor::TypeScript, "// osprey: namespace=demo\n// osprey: module=Api\n/** Api. */\nimport { cents } from \"./units\";\n\nexport function twice(x) {\n  return x * 2;\n}\n", "// osprey: namespace=demo\n// osprey: module=Api\n\n/**\n * Api.\n */\n\n/** Twice. */\nexport function twice(x) {\n  return x * 2;\n}\n", "`/** ... */` doc comment"),
    ] {
        assert_eq!(
            raised(flavor, undocumented, UNDOCUMENTED_EXPORT),
            [format!("The exported function `Api::twice` has no doc comment. Give it a {comment} that says what it is for.")],
            "{flavor}"
        );
        assert_eq!(
            raised(flavor, unexampled, UNEXAMPLED_EXPORT),
            [format!("The exported function `Api::twice` has no example. Add a `# Examples` section to its {comment} with an ```osprey block that uses it and an ```output block showing what it prints.")],
            "{flavor}"
        );
    }
}

/// A fence with nothing in it, or only blank lines, shows nothing; one more
/// fence that shows something is enough ([DOC-EXPORT-EXAMPLE-REQUIRED]).
#[test]
fn an_empty_example_is_no_example() {
    let missing = "The exported function `Api::twice` has no example.";
    let full = "/// ```osprey\n/// print(1)\n/// ```\n";
    for (fences, expected) in [
        (String::new(), vec![missing]),
        ("/// ```osprey\n/// ```\n".to_owned(), vec![missing]),
        (
            "/// ```osprey\n///\n///   \n/// ```\n".to_owned(),
            vec![missing],
        ),
        ("/// ```osprey\n/// ```\n".repeat(2), vec![missing]),
        (
            "/// ```text\n/// twice(2)\n/// ```\n".to_owned(),
            vec![missing],
        ),
        ("/// ```output\n/// 4\n/// ```\n".to_owned(), vec![missing]),
        (full.to_owned(), vec![]),
        (format!("/// ```osprey\n/// ```\n{full}"), vec![]),
        (format!("{full}/// ```osprey\n/// ```\n"), vec![]),
    ] {
        let source = format!(
            "/// Api.\nmodule Api {{\n/// Twice.\n/// # Examples\n{fences}export fn twice(x) = x\n}}\n"
        );
        assert_eq!(unexampled(Flavor::Default, &source), expected, "{source}");
    }
}
