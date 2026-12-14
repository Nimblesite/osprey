//! `osprey <file> --ast-json` prints the canonical AST and comments of one
//! source file exactly as a checker receives them in `module.ast`
//! ([VERIFY-EMBEDDING-AST]): one JSON line, the same tree for every flavor.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test assertions: a failed scratch write or a missing element is a test failure, not a production panic"
)]

use super::testkit;

use serde_json::Value;
use std::process::Command;

fn run(name: &str, file: &str, text: &str, extra: &[&str]) -> (Option<i32>, String, String) {
    let dir = testkit::scratch_dir(&format!("ast_json_{name}")).expect("scratch dir");
    let path = dir.join(file);
    std::fs::write(&path, text).expect("write module");
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&path)
        .arg("--ast-json")
        .args(extra)
        .output()
        .expect("run osprey");
    drop(std::fs::remove_dir_all(&dir));
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn exported(name: &str, file: &str, text: &str) -> Value {
    let (code, stdout, stderr) = run(name, file, text, &[]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout.matches('\n').count(), 1, "one line: {stdout}");
    serde_json::from_str(&stdout).expect("one JSON object")
}

/// `tree` with every source coordinate dropped.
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
fn ast_json_mode_prints_one_tree_for_every_flavor_with_comments_and_positions() {
    let default = exported(
        "default",
        "a.osp",
        "// @law double(n) == n + n\nfn double(n) = n * 2\n",
    );
    let statements = default["program"]["statements"]
        .as_array()
        .expect("statements");
    assert_eq!(statements.len(), 1);
    assert_eq!(statements[0]["kind"], "Function");
    assert_eq!(statements[0]["name"], "double");
    assert_eq!(statements[0]["position"]["line"], 2);
    assert_eq!(statements[0]["body"]["op"], "*");
    assert_eq!(
        default["comments"],
        serde_json::json!([{ "line": 1, "column": 0, "text": "// @law double(n) == n + n" }])
    );
    let others = [
        (
            "ml",
            "a.ospml",
            "// @law double(n) == n + n\ndouble (n) = n * 2\n",
            "// @law double(n) == n + n",
        ),
        (
            "python",
            "a.py",
            "# @law double(n) == n + n\ndef double(n):\n    return n * 2\n",
            "# @law double(n) == n + n",
        ),
        (
            "typescript",
            "a.ts",
            "// @law double(n) == n + n\nfunction double(n) {\n  return n * 2;\n}\n",
            "// @law double(n) == n + n",
        ),
    ];
    for (name, file, text, comment) in others {
        let ast = exported(name, file, text);
        assert_eq!(
            placeless(&ast["program"]),
            placeless(&default["program"]),
            "{name}"
        );
        assert_eq!(ast["comments"][0]["text"], comment, "{name}");
        assert_eq!(ast["comments"][0]["line"], 1, "{name}");
    }
}

#[test]
fn ast_json_mode_honours_the_flavor_flag_and_refuses_what_it_cannot_parse() {
    let (code, stdout, stderr) = run("flag", "a.txt", "double (n) = n * 2\n", &["--flavor", "ml"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let ast: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(ast["program"]["statements"][0]["name"], "double");
    let (code, stdout, stderr) = run("broken", "b.osp", "fn = = =\n", &[]);
    assert_eq!(code, Some(1));
    assert_eq!(stdout, "", "no tree for a module that does not parse");
    assert!(stderr.contains("b.osp:1:0: "), "{stderr}");
    let missing = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .args(["/no/such/osprey_ast_json_missing.osp", "--ast-json"])
        .output()
        .expect("run osprey");
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr)
        .contains("cannot read /no/such/osprey_ast_json_missing.osp"));
}
