use super::load_and_check;

/// [FLAVOR-DART-PARTS]
#[test]
fn dart_parts_share_the_owner_imports_and_private_scope() -> Result<(), String> {
    let files = [
            ("osprey.toml", r#"[project]
name = "split_library"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/owner.dart", "lib/a.dart", "lib/b.dart", "lib/prefix.dart"]
[modules]
allow_wildcard_imports = true
"#),
            ("lib/owner.dart", "library split;\nimport 'prefix.dart';\npart 'b.dart';\npart 'a.dart';\nString describe() => prefix() + _shared();"),
            ("lib/a.dart", "part of split;\nString _word() => 'library';"),
            ("lib/b.dart", "part of 'owner.dart';\nString _shared() => prefix() + _word();"),
            ("lib/prefix.dart", "String prefix() => 'part:';"),
            ("lib/main.dart", "import 'owner.dart' show describe;\nvoid main() { print(describe()); }"),
    ];
    load_and_check("dart_parts", &files)?;

    let mut invalid = files;
    let Some(part) = invalid.iter_mut().find(|(path, _)| *path == "lib/b.dart") else {
        return Err("missing test part".to_owned());
    };
    *part = ("lib/b.dart", "part of 'owner.dart';\nbool unsupported(Object value) => value is Stream;\nString _shared() => _word();");
    let failure = load_and_check("dart_part_diagnostic", &invalid)
        .err()
        .ok_or("expected an unsupported runtime type test")?;
    let normalized = failure.replace("\\\\", "/");
    if !normalized.contains("lib/b.dart\"), line: Some(2)")
        || !normalized.contains("FLAVOR-DART-RUNTIME-TYPE")
    {
        return Err(failure);
    }
    part_of_wrong_owner(invalid)
}

fn part_of_wrong_owner<const N: usize>(mut files: [(&str, &str); N]) -> Result<(), String> {
    let Some(part) = files.iter_mut().find(|(path, _)| *path == "lib/b.dart") else {
        return Err("missing test part".to_owned());
    };
    *part = (
        "lib/b.dart",
        "part of 'prefix.dart';\nString _shared() => _word();",
    );
    let failure = load_and_check("dart_part_wrong_owner", &files)
        .err()
        .ok_or("expected part ownership mismatch")?;
    if !failure.contains("part must declare this library as its owner") {
        return Err(failure);
    }
    Ok(())
}
