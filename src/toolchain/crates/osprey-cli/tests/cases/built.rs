//! A program built under one memory backend, for the tests that run it.
use super::{finish, osprey};
use std::path::{Path, PathBuf};

pub(super) const BACKENDS: [&str; 3] = ["gc", "arc", "ownership"];

/// `file` names the program and, by its extension, its flavor.
pub(super) fn build_file(dir: &Path, file: &str, source: &str, backend: &str) -> PathBuf {
    let path = dir.join(file);
    let program = dir.join(format!("{file}-{backend}"));
    let written = std::fs::write(&path, source);
    assert!(written.is_ok(), "write the program: {written:?}");
    let out = finish(
        osprey()
            .arg(&path)
            .args(["--compile", "--quiet", &format!("--memory={backend}"), "-o"])
            .arg(&program),
    );
    assert_eq!(out.code, Some(0), "{backend} {file}: {}", out.stderr);
    program
}
