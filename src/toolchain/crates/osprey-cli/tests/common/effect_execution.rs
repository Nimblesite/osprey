//! Shared runtime and ownership assertions for effect-contract tests.

use std::process::Command;

#[path = "runtime_output.rs"]
pub(crate) mod runtime_output;
pub(crate) use runtime_output::{assert_run, runtime_environment};

pub(crate) fn execute(
    name: &str,
    extension: &str,
    source: &str,
    memory: &str,
) -> std::io::Result<std::process::Output> {
    // One directory for every test of this process, never cleared: parallel
    // tests write into it together and each removes its own file.
    let directory =
        std::env::temp_dir().join(format!("osprey_effect_execution_{}", std::process::id()));
    std::fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{name}_{memory}.{extension}"));
    std::fs::write(&path, source)?;
    let output = execute_path(&path, memory);
    drop(std::fs::remove_file(&path));
    output
}

pub(crate) fn execute_path(
    path: &std::path::Path,
    memory: &str,
) -> std::io::Result<std::process::Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osprey"));
    let _ = command
        .arg(path)
        .args(["--run", &format!("--memory={memory}")]);
    runtime_environment(&mut command, memory);
    command.output()
}

pub(crate) fn assert_flavored_output(name: &str, extension: &str, source: &str, expected: &str) {
    for memory in ["gc", "arc"] {
        let result = execute(name, extension, source, memory);
        assert!(result.is_ok(), "compiler execution failed: {result:?}");
        let Ok(output) = result else { return };
        assert_run(
            &output,
            expected,
            &format!("{name}/{extension}/{memory}"),
            memory,
        );
    }
}
