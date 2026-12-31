use std::path::Path;

/// Whether `osprey --check` passes `target` with `options`, and everything it said.
pub(crate) fn check(target: &Path, options: &[&str]) -> std::io::Result<(bool, String)> {
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(target)
        .arg("--check")
        .args(options)
        .output()?;
    let text =
        String::from_utf8_lossy(&run.stderr).into_owned() + &String::from_utf8_lossy(&run.stdout);
    Ok((run.status.success(), text))
}
