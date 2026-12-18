//! Every analysis reads an object literal as the record its context declares,
//! exactly as `--check` does. [TYPE-RECORD-CONTEXT] (#614)

use super::{checked, run_in, temp_project, TestResult};
use std::fs;
use std::path::Path;

/// One declaration per context that gives a bare literal its record type.
const CONTEXTS: [(&str, &str, &str); 6] = [
    ("return", "fn made() -> Case = { name: \"a\", size: 1 }", "made().size"),
    ("list", "fn made() -> List<Case> = [{ name: \"a\", size: 1 }, { name: \"b\", size: 2 }]", "listLength(made())"),
    ("binding", "fn made() = {\n    let one: Case = { name: \"a\", size: 1 }\n    one.size\n}", "made()"),
    ("parameter", "fn sized(one: Case) = one.size\nfn made() = sized({ name: \"a\", size: 1 })", "made()"),
    ("field", "type Suite = { title: string, cases: List<Case> }\nfn made() -> Suite = { title: \"t\", cases: [{ name: \"a\", size: 1 }] }", "listLength(made().cases)"),
    ("method", "fn grow(one, by) = wrapAdd(one.size, by)\nfn made() -> Case = { name: \"a\", size: 1.twice() }\nfn twice(n) = wrapMul(n, 2)", "made().size"),
];

fn write_project(root: &Path, declaration: &str, result: &str) -> TestResult {
    fs::create_dir_all(root.join("src"))?;
    fs::write(
        root.join("osprey.toml"),
        "[project]\nname = \"app\"\nsource_roots = [\"src\"]\nentry = \"src/main.osp\"\n",
    )?;
    let source = format!(
        "namespace app;\n\ntype Case = {{ name: string, size: int }}\n\n{declaration}\n\n\
         fn spare() = {{\n    let idle = 4\n    5\n}}\n\nfn main() = print(\"${{{result}}} ${{spare()}}\")\n"
    );
    fs::write(root.join("src/main.osp"), source)?;
    Ok(())
}

#[test]
fn a_project_that_compiles_has_a_source_graph_and_its_unused_warnings() -> TestResult {
    for (context, declaration, result) in CONTEXTS {
        let (root, _) = temp_project(&format!("contextual_{context}"));
        write_project(&root, declaration, result)?;
        let check = checked(run_in(&root, &[".", "--check"]));
        let warnings = format!("{}{}", check.stdout, check.stderr);
        assert!(
            warnings.contains("The variable `idle` is never used"),
            "{context}: {warnings}"
        );
        let graph = checked(run_in(&root, &[".", "--source-graph", "--no-warnings"]));
        let graph: serde_json::Value = serde_json::from_str(&graph.stdout)?;
        let names: Vec<_> = graph
            .get("declarations")
            .and_then(serde_json::Value::as_array)
            .ok_or("declarations")?
            .iter()
            .filter_map(|entry| entry.get("name").and_then(serde_json::Value::as_str))
            .collect();
        for name in ["app::Case", "app::made", "app::spare", "app::main"] {
            assert!(names.contains(&name), "{context}: {names:?} lacks {name}");
        }
        fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn a_source_graph_failure_reads_like_the_compilers() -> TestResult {
    let (root, _) = temp_project("contextual_failure");
    for (declaration, result) in [
        (
            "fn made() -> Case = { name: \"a\", extra: 1 }",
            "made().size",
        ),
        ("fn made() -> Case = { name: 1, size: 1 }", "made().size"),
        ("fn made() -> int = missing + 1", "made()"),
    ] {
        write_project(&root, declaration, result)?;
        let check = run_in(&root, &[".", "--check", "--no-warnings"]);
        let graph = run_in(&root, &[".", "--source-graph", "--no-warnings"]);
        assert_eq!(
            (check.code, graph.code),
            (Some(1), Some(1)),
            "{declaration}"
        );
        assert!(graph.stdout.is_empty(), "{}", graph.stdout);
        assert!(graph.stderr.contains("main.osp:5:"), "{}", graph.stderr);
        assert!(!graph.stderr.contains("TypeError"), "{}", graph.stderr);
        for line in graph.stderr.lines() {
            assert!(
                check.stderr.contains(line),
                "{line}\n--check:\n{}",
                check.stderr
            );
        }
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

/// The same contexts in the flavors other than Default: an annotated
/// binding, a list of records, a declared parameter (ML) and a declared
/// return type (TypeScript). Each flavor prints, checks and graphs alike.
const FLAVORS: [(&str, &str, &str, [&str; 3]); 2] = [
    (
        "main.ospml",
        "type Case =\n    name : string\n    size : int\n\none : Case\none = { name = \"a\", size = 1 }\n\n\
         many : List<Case>\nmany = [{ name = \"b\", size = 2 }, { size = 3, name = \"c\" }]\n\n\
         sized (c : Case) = c.size\n\nprint \"${one.size} ${listLength many} ${sized { name = \"d\", size = 4 }}\"\n",
        "1 2 4",
        ["Case", "one", "many"],
    ),
    (
        "main.ts",
        "interface Case {\n  readonly name: string;\n  readonly size: int;\n}\n\n\
         function made(): Case {\n  return { name: \"a\", size: 1 };\n}\n\n\
         const many: List<Case> = [{ name: \"b\", size: 2 }, { size: 3, name: \"c\" }];\n\n\
         print(`${made().size} ${listLength(many)}`);\n",
        "1 2",
        ["Case", "made", "many"],
    ),
];

#[test]
fn every_flavor_reads_a_contextual_record_alike_in_check_run_and_source_graph() -> TestResult {
    for (entry, source, printed, declared) in FLAVORS {
        let (root, _) = temp_project(&format!("contextual_flavor_{entry}"));
        fs::create_dir_all(root.join("src"))?;
        fs::write(
            root.join("osprey.toml"),
            format!(
                "[project]\nname = \"app\"\nsource_roots = [\"src\"]\nentry = \"src/{entry}\"\n"
            ),
        )?;
        fs::write(root.join("src").join(entry), source)?;
        let check = checked(run_in(&root, &[".", "--check", "--no-warnings"]));
        assert!(check.stdout.contains("ok ("), "{entry}: {}", check.stdout);
        let ran = checked(run_in(&root, &[&format!("src/{entry}"), "--run"]));
        assert_eq!(ran.stdout.trim_end(), printed, "{entry}");
        let graph = checked(run_in(&root, &[".", "--source-graph", "--no-warnings"]));
        let graph: serde_json::Value = serde_json::from_str(&graph.stdout)?;
        let names: Vec<_> = graph
            .get("declarations")
            .and_then(serde_json::Value::as_array)
            .ok_or("declarations")?
            .iter()
            .filter_map(|entry| entry.get("name").and_then(serde_json::Value::as_str))
            .collect();
        for name in declared {
            assert!(names.contains(&name), "{entry}: {names:?} lacks {name}");
        }
        fs::remove_dir_all(root)?;
    }
    Ok(())
}
