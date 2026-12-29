//! A Python `-> None` decides what `return None` answers: `Unit` with it,
//! `Option.None` without it ([FLAVOR-PYTHON-FUNCTIONS]). So it is reported as
//! redundant only where no `return None` read it ([TYPE-ANNOTATION-REDUNDANT],
//! #989). Each case is also run without its annotation, which shows whether a
//! reader who follows the advice still has the same program.

use super::effect_execution::execute;
use std::process::Command;

/// What `source` prints under `memory`.
fn printed(name: &str, source: &str, memory: &str) -> Result<String, String> {
    let output = execute(name, "py", source, memory).map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!("{output:?}"));
    }
    String::from_utf8(output.stdout).map_err(|error| error.to_string())
}

/// Every warning of the annotation analyser on `source`.
fn advice(name: &str, source: &str) -> std::io::Result<String> {
    let path = std::env::temp_dir().join(format!("osprey_none_{}_{name}.py", std::process::id()));
    std::fs::write(&path, source)?;
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&path)
        .arg("--analyse")
        .output();
    std::fs::remove_file(&path)?;
    let output = output?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

/// `body` as the function `subject`, called on 1 and on 0.
fn program(answer: &str, body: &str) -> String {
    format!(
        "# osprey: flavor=python\ndef subject(n){answer}:\n{body}\n\nprint(f\"{{subject(1)}} {{subject(0)}}\")\n"
    )
}

fn case(name: &str, answer: &str, body: &str, needed: bool) -> Result<(), String> {
    let (written, erased) = (program(answer, body), program("", body));
    let warnings = advice(name, &written).map_err(|error| error.to_string())?;
    let reported = warnings.contains("on `subject` is not needed");
    assert_eq!(reported, !needed, "{name}: {warnings}");
    for memory in ["gc", "arc"] {
        let (before, after) = (
            printed(name, &written, memory)?,
            printed(name, &erased, memory)?,
        );
        assert_eq!(
            before == after,
            !needed,
            "{name}/{memory}: {before:?} {after:?}"
        );
    }
    Ok(())
}

#[test]
fn an_annotation_that_return_none_reads_is_kept() -> Result<(), String> {
    case("plain", " -> None", "    print(n)\n    return None", true)?;
    case(
        "every_branch",
        " -> None",
        "    if n > 0:\n        return None\n    else:\n        return None",
        true,
    )?;
    case(
        "matched",
        " -> None",
        "    match n:\n        case 1:\n            print(n)\n            return None\n        case _:\n            return None",
        true,
    )
}

#[test]
fn an_annotation_that_says_what_is_inferred_is_still_reported() -> Result<(), String> {
    case("no_return", " -> None", "    print(n)", false)?;
    case("bare_return", " -> None", "    print(n)\n    return", false)?;
    case("called", " -> None", "    return print(n)", false)?;
    case("number", " -> int", "    print(n)\n    return 7", false)?;
    case(
        "bare_branches",
        " -> None",
        "    if n > 0:\n        return\n    else:\n        return",
        false,
    )
}

/// One function's `return None` says nothing about another's annotation.
#[test]
fn each_function_is_judged_by_its_own_returns() -> std::io::Result<()> {
    let source = "# osprey: flavor=python\ndef kept(n) -> None:\n    print(n)\n    return None\n\n\
        def loud(n) -> None:\n    print(n)\n\nprint(f\"{kept(1)} {loud(2)}\")\n";
    let warnings = advice("both", source)?;
    assert!(warnings.contains("on `loud` is not needed"), "{warnings}");
    assert!(!warnings.contains("`kept`"), "{warnings}");
    assert!(warnings.contains("1 warning"), "{warnings}");
    Ok(())
}
