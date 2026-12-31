use std::path::Path;

use super::{launcher, runtime_output};

/// Runs a Dart file or project under GC and ARC: both print `expected`, and ARC frees every object.
pub(crate) fn assert_prints(target: &Path, expected: &str, label: &str) -> std::io::Result<()> {
    for memory in ["gc", "arc"] {
        let mut command = launcher::osprey();
        let _ = command
            .arg(target)
            .args(["--run", "--quiet", &format!("--memory={memory}")]);
        runtime_output::runtime_environment(&mut command, memory);
        let label = format!("{label} under {memory}");
        runtime_output::assert_run(&command.output()?, &format!("{expected}\n"), &label, memory);
    }
    Ok(())
}
