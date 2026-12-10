//! #499: a project's debug metadata names each file as the editor spells it.
//! A source root reached through `..` or a symlinked folder (macOS `/var` and
//! `/tmp`) must not be resolved, because LLDB matches breakpoint paths
//! literally. Implements [DEBUGGER-SOURCE-MAP].

#![cfg(unix)]

use super::{compile_debug_artifact, DebugTestResult};
use std::fs;

const FIXTURES: [(&str, &str, &str); 2] = [
    (
        "osp",
        "import billing::Tax::{add}\nfn main() = {\n    let start = 41\n    print(add(start))\n}\n",
        "namespace billing;\n\nmodule Tax {\n    export fn add(n) = {\n        let bumped = satAdd(n, 1)\n        bumped\n    }\n}\n",
    ),
    (
        "ospml",
        "import billing::Tax\nmain () =\n    start = 41\n    print (Tax::add start)\n",
        "namespace billing\n\nmodule Tax\n    export add n =\n        bumped = satAdd n 1\n        bumped\n",
    ),
];

#[cfg(unix)]
#[test]
fn project_debug_paths_keep_symlinks_and_fold_parent_roots() -> DebugTestResult {
    for (extension, main, module) in FIXTURES {
        let real = std::env::temp_dir().join(format!(
            "osprey-debug-paths-{}-{extension}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&real));
        fs::create_dir_all(real.join("app"))?;
        fs::create_dir_all(real.join("shared"))?;
        let linked = real.with_extension("link");
        drop(fs::remove_file(&linked));
        std::os::unix::fs::symlink(&real, &linked)?;
        fs::write(real.join("app").join(format!("main.{extension}")), main)?;
        fs::write(real.join("shared").join(format!("tax.{extension}")), module)?;
        fs::write(
            real.join("app/osprey.toml"),
            format!("[project]\nname = \"app\"\nsource_roots = [\".\", \"../shared\"]\nentry = \"main.{extension}\"\n"),
        )?;
        for selected in [linked.join("app"), linked.join("app/osprey.toml")] {
            let binary = real.join("debug.exe");
            let result = compile_debug_artifact(&selected, &binary, "dwarf")?;
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let ir = fs::read_to_string(binary.with_extension("exe.ll"))?;
            let files: Vec<&str> = ir
                .lines()
                .filter(|line| line.contains("!DIFile("))
                .collect();
            for (name, folder) in [
                (format!("main.{extension}"), "app"),
                (format!("tax.{extension}"), "shared"),
            ] {
                let expected = format!(
                    "!DIFile(filename: \"{name}\", directory: \"{}\")",
                    linked.join(folder).display()
                );
                assert!(
                    files.iter().any(|line| line.ends_with(&expected)),
                    "{expected} in {files:?}"
                );
            }
            assert!(
                files
                    .iter()
                    .all(|line| !line.contains("/../") && !line.contains("/./")),
                "{files:?}"
            );
            assert_eq!(
                std::process::Command::new(&binary).output()?.stdout,
                b"42\n"
            );
        }
        drop(fs::remove_file(&linked));
        drop(fs::remove_dir_all(&real));
    }
    Ok(())
}
