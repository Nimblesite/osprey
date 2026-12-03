//! An unhandled effect at the program entry is reported on the statement it
//! enters through, in every flavor, including an entry gathered into a `main`
//! (TypeScript's top-level statements, or a declared `main`) (#402).

use osprey_syntax::{parse_program_with_flavor, Flavor};

/// The line of the one unhandled-effect diagnostic `source` raises.
fn entry_line(flavor: Flavor, source: &str) -> Option<u32> {
    let parsed = parse_program_with_flavor(source, flavor);
    assert!(parsed.errors.is_empty(), "{flavor}: {:?}", parsed.errors);
    let errors = crate::check_program(&parsed.program);
    let entry: Vec<_> = errors
        .iter()
        .filter(|error| error.message.contains("at program entry"))
        .collect();
    assert_eq!(entry.len(), 1, "{flavor}: {errors:?}");
    entry
        .first()
        .and_then(|error| error.position)
        .map(|at| at.line)
}

#[test]
fn an_unhandled_entry_effect_names_its_statement_in_every_flavor() {
    let misplaced = [
        (Flavor::Default, "fn add(a, b) = a + b\nlet one = 1\nprint(\"${add(one, 2)}\")\n", 3),
        (Flavor::Default, "fn add(a, b) = a + b\nfn main() = {\n    let one = 1\n    print(\"${add(one, 2)}\")\n}\n", 4),
        (Flavor::Ml, "add a b = a + b\nlet one = 1\nprint \"${add one 2}\"\n", 3),
        (Flavor::Python, "# osprey: flavor=python\ndef add(a, b):\n    return a + b\none = 1\nprint(f\"{add(one, 2)}\")\n", 5),
        (Flavor::TypeScript, "// osprey: flavor=typescript\nfunction add(a, b) {\n  return a + b;\n}\nconst one = 1;\nprint(`${add(one, 2)}`);\n", 6),
    ]
    .into_iter()
    .filter(|(flavor, source, line)| entry_line(*flavor, source) != Some(*line))
    .map(|(flavor, source, _)| format!("{flavor} at {:?}: {source}", entry_line(flavor, source)))
    .collect::<Vec<_>>();
    assert!(misplaced.is_empty(), "{misplaced:#?}");
}
