//! The canonical AST a version 3 request carries ([VERIFY-EMBEDDING-AST]):
//! one tree for every flavor, positions and comments beside it, and nothing
//! at all when the module is written in the checker's own language.

use super::super::protocol::Request;
use super::temp_project;
use crate::SourceFile;
use osprey_syntax::Flavor;
use serde_json::Value;
use std::path::PathBuf;

/// The same two functions in each flavor, under one leading comment.
const FLAVORS: [(Flavor, &str, &str, &str); 4] = [
    (
        Flavor::Default,
        "a.osp",
        "// @requires n > 0",
        "// @requires n > 0\nfn double(n) = n * 2\nfn add(a, b) = double(a) + b\n",
    ),
    (
        Flavor::Ml,
        "a.ospml",
        "// @requires n > 0",
        "// @requires n > 0\ndouble (n) = n * 2\nadd (a, b) = double (a) + b\n",
    ),
    (
        Flavor::Python,
        "a.py",
        "# @requires n > 0",
        "# @requires n > 0\ndef double(n):\n    return n * 2\n\n\ndef add(a, b):\n    return double(a) + b\n",
    ),
    (
        Flavor::TypeScript,
        "a.ts",
        "// @requires n > 0",
        "// @requires n > 0\nfunction double(n) {\n  return n * 2;\n}\nfunction add(a, b) {\n  return double(a) + b;\n}\n",
    ),
];

fn module(flavor: Flavor, path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: PathBuf::from(path),
        flavor,
        source: text.to_string(),
        program: osprey_syntax::parse_program_with_flavor(text, flavor).program,
        discipline: None,
    }
}

/// The `module` object of the request line written for `text`.
fn requested(flavor: Flavor, path: &str, text: &str) -> Value {
    let config = temp_project("canonical-ast");
    let request = Request::new(&module(flavor, path, text), &config, Vec::new());
    let line = request.to_line().expect("request line");
    let parsed: Value = serde_json::from_str(&line).expect("one JSON object");
    assert_eq!(parsed["version"], 3, "{line}");
    parsed["module"].clone()
}

/// `tree` with every source coordinate dropped, so trees written at
/// different places compare equal exactly when they mean the same.
fn placeless(tree: &Value) -> Value {
    match tree {
        Value::Object(fields)
            if fields.len() == 2
                && fields.contains_key("line")
                && fields.contains_key("column") =>
        {
            Value::Null
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), placeless(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(placeless).collect()),
        other => other.clone(),
    }
}

#[test]
fn every_flavor_exports_the_same_canonical_ast_with_its_own_comments_and_positions() {
    let expected = placeless(&requested(Flavor::Default, "a.osp", FLAVORS[0].3)["ast"]["program"]);
    let statements = expected["statements"].as_array().expect("statements");
    assert_eq!(statements.len(), 2);
    assert_eq!(statements[0]["kind"], "Function");
    assert_eq!(statements[0]["name"], "double");
    assert_eq!(statements[0]["body"]["kind"], "Binary");
    assert_eq!(statements[0]["body"]["op"], "*");
    assert_eq!(
        statements[0]["body"]["left"],
        serde_json::json!({"kind": "Identifier", "_0": "n"})
    );
    assert_eq!(
        statements[0]["body"]["right"],
        serde_json::json!({"kind": "Integer", "_0": 2})
    );
    assert_eq!(statements[1]["name"], "add");
    assert_eq!(
        statements[1]["parameters"].as_array().map(Vec::len),
        Some(2)
    );
    for (flavor, path, comment, text) in FLAVORS {
        let module = requested(flavor, path, text);
        let ast = &module["ast"];
        assert_eq!(
            placeless(&ast["program"]),
            expected,
            "{flavor} lowers to the one canonical tree"
        );
        assert_eq!(
            ast["comments"],
            serde_json::json!([{"line": 1, "column": 0, "text": comment}]),
            "{flavor}"
        );
        let first = &ast["program"]["statements"][0]["position"];
        assert_eq!(
            first["line"], 2,
            "{flavor} keeps where `double` was written: {first}"
        );
        assert!(first["column"].is_u64(), "{flavor}: {first}");
        assert_eq!(module["source"], text, "{flavor} still carries its source");
    }
}

#[test]
fn the_export_is_deterministic_and_follows_the_source() {
    let (flavor, path, _, text) = FLAVORS[0];
    let first = requested(flavor, path, text);
    assert_eq!(
        first,
        requested(flavor, path, text),
        "equal sources give equal requests"
    );
    let edited = text.replace("n * 2", "n * 3");
    let second = requested(flavor, path, &edited);
    assert_ne!(first["ast"]["program"], second["ast"]["program"]);
    assert_eq!(
        second["ast"]["program"]["statements"][0]["body"]["right"]["_0"],
        3
    );
    let moved = format!("\n{text}");
    let third = requested(flavor, path, &moved);
    assert_eq!(
        placeless(&third["ast"]["program"]),
        placeless(&first["ast"]["program"])
    );
    assert_eq!(third["ast"]["comments"][0]["line"], 2);
    assert_eq!(
        third["ast"]["program"]["statements"][0]["position"]["line"],
        3
    );
}

#[test]
fn a_module_in_the_checkers_own_language_carries_no_ast() {
    let cases = [
        (
            Flavor::Ml,
            "p.ospml",
            "// osprey: types=bounded\ntheory ∀ x, x = x := by rfl ((\n",
        ),
        (Flavor::Default, "p.osp", "fn broken( = \n"),
        (Flavor::Python, "p.py", "def broken(:\n"),
    ];
    for (flavor, path, text) in cases {
        let module = requested(flavor, path, text);
        assert_eq!(
            module["ast"],
            Value::Null,
            "{flavor}: a syntax error exports no tree"
        );
        assert_eq!(
            module["source"], text,
            "{flavor}: the checker still gets the text"
        );
    }
}

#[test]
fn strings_escapes_and_nested_nodes_survive_the_encoding() {
    let text = "fn greet(name) = \"hi \\\"${name}\\\"\\n\\t\\\\ é\"\nlet xs = [1, -2, 3]\nlet f = 1.5\nlet ok = true\n";
    let program = requested(Flavor::Default, "s.osp", text)["ast"]["program"].clone();
    let statements = program["statements"].as_array().expect("statements");
    assert_eq!(statements.len(), 4, "{program}");
    let rendered = program.to_string();
    for needle in [
        "hi \\\"",
        "\\\\ é",
        "\"kind\":\"Float\"",
        "1.5",
        "\"kind\":\"Bool\"",
        "true",
        "\"kind\":\"List\"",
    ] {
        assert!(rendered.contains(needle), "{needle} in {rendered}");
    }
}

/// [TYPES-DISCIPLINE-PROTOCOL-AST]: members keep schema order, so a walk in
/// member order visits a call's callee before its arguments.
#[test]
fn the_request_line_keeps_each_node_in_source_order() {
    for (flavor, path, _, text) in FLAVORS {
        let config = temp_project("canonical-ast-order");
        let request = Request::new(&module(flavor, path, text), &config, Vec::new());
        let line = request.to_line().expect("request line");
        let (_, rest) = line.split_once("{\"kind\":\"Call\"").expect("a call");
        let callee = rest.find("\"function\":").expect("callee");
        let arguments = rest.find("\"arguments\":").expect("arguments");
        let left = line.find("\"left\":").expect("left");
        let right = line.find("\"right\":").expect("right");
        assert!(callee < arguments, "{flavor}: callee first in {rest}");
        assert!(left < right, "{flavor}: left operand first in {line}");
        assert!(
            rest.starts_with(",\"function\""),
            "{flavor}: kind leads a node"
        );
    }
}

/// Reads any JSON document, refusing an object that repeats a member name,
/// as a checker's strict decoder does.
struct Unique;

impl<'de> serde::de::DeserializeSeed<'de> for Unique {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for Unique {
    type Value = ();

    fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("any JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        while items.next_element_seed(Unique)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut members: A) -> Result<(), A::Error> {
        let mut seen = std::collections::BTreeSet::new();
        while let Some(name) = members.next_key::<String>()? {
            if !seen.insert(name.clone()) {
                return Err(serde::de::Error::custom(format!(
                    "repeated member `{name}`"
                )));
            }
            members.next_value_seed(Unique)?;
        }
        Ok(())
    }
}

/// [TYPES-DISCIPLINE-PROTOCOL-AST]: a strict JSON reader accepts every
/// request, so no node repeats a member name: a `module` statement has its
/// own `kind` field beside the variant tag.
#[test]
fn no_node_of_the_request_repeats_a_member_name() {
    use serde::de::DeserializeSeed as _;
    let text = "namespace demo\n\nmodule Rate\n    export scale (p, total) = intDiv (total * p, 100)\n\nsignature Shape\n    area : (int) -> int\n";
    let config = temp_project("canonical-ast-unique");
    let request = Request::new(&module(Flavor::Ml, "m.ospml", text), &config, Vec::new());
    let line = request.to_line().expect("request line");
    let mut reader = serde_json::Deserializer::from_str(&line);
    assert_eq!(
        Unique.deserialize(&mut reader).map_err(|e| e.to_string()),
        Ok(()),
        "{line}"
    );
    for needle in [
        "\"kind\":\"Module\"",
        "\"variant_kind\":{\"kind\":\"Plain\"}",
    ] {
        assert!(line.contains(needle), "{needle} in {line}");
    }
}

/// One program with a record, an effect, a `match`, a `perform` and a
/// handler, written in each flavor that can say it.
const RICH_DEFAULT: &str = "type Point = { x: int, y: int }\n\neffect Meter {\n    read: fn(int) -> int\n}\n\nfn grade(n) = match n >= 50 {\n    true => \"pass\"\n    false => \"fail\"\n}\n\nfn shifted(p, by) = Point { x: p.x + by, y: p.y }\n\nfn metered(n) = perform Meter.read(n) + 1\n\nfn doubled(n) = {\n    handle Meter {\n        read amount => amount * 2\n    }\n    metered(n)\n}\n";
const RICH_ML: &str = "type Point =\n    x : int\n    y : int\n\neffect Meter\n    read : int => int\n\ngrade n =\n    match n >= 50\n        true => \"pass\"\n        false => \"fail\"\n\nshifted (p, by) = Point(x = p.x + by, y = p.y)\n\nmetered n = perform Meter.read n + 1\n\ndoubled n =\n    handle Meter\n        read amount => amount * 2\n    metered n\n";
const RICH_PYTHON: &str = "# osprey: flavor=python\nclass Point:\n    x: int\n    y: int\n\n\n@effect\nclass Meter:\n    def read(amount: int) -> int: ...\n\n\ndef grade(n):\n    match n >= 50:\n        case True:\n            return \"pass\"\n        case False:\n            return \"fail\"\n\n\ndef shifted(p, by):\n    return Point(x=p.x + by, y=p.y)\n\n\ndef metered(n):\n    return perform(Meter.read(n)) + 1\n\n\ndef doubled(n):\n    @handler(Meter)\n    class twice:\n        def read(amount):\n            return amount * 2\n\n    with twice:\n        return metered(n)\n";
const RICH_TYPESCRIPT: &str = "interface Point {\n  readonly x: int;\n  readonly y: int;\n}\n\nfunction grade(n) {\n  return n >= 50 ? \"pass\" : \"fail\";\n}\n\nfunction shifted(p, by) {\n  return { x: p.x + by, y: p.y };\n}\n";

#[derive(serde::Deserialize)]
struct RawLine {
    module: RawModule,
}

#[derive(serde::Deserialize)]
struct RawModule {
    ast: Box<serde_json::value::RawValue>,
}

/// The `ast` member exactly as the request line spells it, with each
/// `{"line":…,"column":…}` replaced by `null` and nothing else touched.
fn raw_placeless(flavor: Flavor, path: &str, text: &str) -> String {
    let config = temp_project("canonical-raw");
    let line = Request::new(&module(flavor, path, text), &config, Vec::new())
        .to_line()
        .expect("request line");
    let raw: RawLine = serde_json::from_str(&line).expect("one JSON object");
    let mut rest = raw.module.ast.get();
    let mut out = String::new();
    while let Some((before, after)) = rest.split_once("{\"line\":") {
        let (_, tail) = after.split_once('}').expect("a position closes");
        out.push_str(before);
        out.push_str("null");
        rest = tail;
    }
    out + rest
}

fn statements(flavor: Flavor, path: &str, text: &str) -> Vec<Value> {
    let program = placeless(&requested(flavor, path, text)["ast"]["program"]);
    program["statements"]
        .as_array()
        .expect("statements")
        .clone()
}

/// The first node of `kind` under `tree`, searched in member order.
fn first<'tree>(tree: &'tree Value, kind: &str) -> Option<&'tree Value> {
    match tree {
        Value::Object(fields) if fields.get("kind").and_then(Value::as_str) == Some(kind) => {
            Some(tree)
        }
        Value::Object(fields) => fields.values().find_map(|value| first(value, kind)),
        Value::Array(items) => items.iter().find_map(|item| first(item, kind)),
        _ => None,
    }
}

#[test]
fn a_record_an_effect_a_match_and_a_handler_lower_to_one_tree_in_every_flavor() {
    let expected = statements(Flavor::Default, "r.osp", RICH_DEFAULT);
    let shape: Vec<_> = expected
        .iter()
        .map(|statement| (statement["kind"].as_str(), statement["name"].as_str()))
        .collect();
    assert_eq!(
        shape,
        vec![
            (Some("Type"), Some("Point")),
            (Some("Effect"), Some("Meter")),
            (Some("Function"), Some("grade")),
            (Some("Function"), Some("shifted")),
            (Some("Function"), Some("metered")),
            (Some("Function"), Some("doubled")),
        ]
    );
    assert_eq!(expected[1]["operations"][0]["name"], "read");
    assert_eq!(expected[2]["body"]["kind"], "Match");
    assert_eq!(expected[3]["body"]["kind"], "TypeConstructor");
    assert_eq!(
        first(&expected[4], "Perform").map(|node| &node["effect"]),
        Some(&Value::from("Meter"))
    );
    let handler = first(&expected[5], "Handler").expect("the handler");
    assert_eq!(handler["arms"][0]["operation"], "read");

    // ML: the whole program, compared as the bytes of the request line.
    assert_eq!(statements(Flavor::Ml, "r.ospml", RICH_ML), expected);
    assert_eq!(
        raw_placeless(Flavor::Ml, "r.ospml", RICH_ML),
        raw_placeless(Flavor::Default, "r.osp", RICH_DEFAULT),
        "the ML and Default request lines differ only in positions"
    );

    // Python: everything but the handler, which Python names as a value;
    // the handler it installs has the same effect and arms.
    let python = statements(Flavor::Python, "r.py", RICH_PYTHON);
    assert_eq!(python.len(), 6);
    assert_eq!(python[..5], expected[..5], "record, effect, match, perform");
    let named = first(&python[5], "Handler").expect("Python's handler");
    assert_eq!(named["effect"], handler["effect"]);
    assert_eq!(named["arms"], handler["arms"]);
    assert_eq!(
        first(&python[5], "Let").map(|node| &node["name"]),
        Some(&Value::from("twice"))
    );

    // TypeScript has no effects: its record and its conditional are the same.
    let typescript = statements(Flavor::TypeScript, "r.ts", RICH_TYPESCRIPT);
    assert_eq!(typescript.len(), 3);
    assert_eq!(typescript[0], expected[0], "interface = record type");
    assert_eq!(typescript[1], expected[2], "`?:` = a match on a boolean");
    assert!(
        first(&typescript[2], "Object").is_some(),
        "an object literal"
    );
}

/// A discipline marker selects a checker and adds nothing to the tree: the
/// request of a marked module carries the AST of the same module unmarked, in
/// every flavor ([TYPES-DISCIPLINE-SELECT]). A request with no AST leaves a
/// checker nothing to check.
#[test]
fn a_discipline_marker_parses_in_every_flavor_and_adds_nothing_to_the_tree() {
    for (flavor, path, comment, body) in FLAVORS {
        let prefix = comment.split('@').next().expect("comment marker");
        let marked = format!("{prefix}osprey: types=bounded\n{body}");
        assert_eq!(
            osprey_syntax::discipline_marker(&marked),
            Some("bounded"),
            "{path}"
        );
        let errors = osprey_syntax::parse_program_with_flavor(&marked, flavor).errors;
        assert!(errors.is_empty(), "{path}: {errors:?}");
        let with = requested(flavor, path, &marked);
        assert!(with["ast"].is_object(), "{path} carries an AST: {with}");
        let without = requested(flavor, path, body);
        assert_eq!(
            placeless(&with["ast"]["program"]),
            placeless(&without["ast"]["program"]),
            "{path}: the marker is not a declaration"
        );
    }
    for (flavor, text) in [
        (Flavor::TypeScript, "// osprey: types=\nconst x = 1;\n"),
        (
            Flavor::TypeScript,
            "// osprey: types=two words\nconst x = 1;\n",
        ),
        (
            Flavor::Python,
            "# osprey: flavor=python\n# osprey: types=\nx = 1\n",
        ),
        (
            Flavor::TypeScript,
            "// osprey: kind=bounded\nconst x = 1;\n",
        ),
    ] {
        let errors = osprey_syntax::parse_program_with_flavor(text, flavor).errors;
        let message = errors.first().map(|error| error.message.as_str());
        assert_eq!(
            message,
            Some("This `osprey:` directive is unknown or malformed. Use `flavor=`, `namespace=`, `module=` or `types=` with a valid value."),
            "{text}"
        );
    }
}
