//! A reader that closes early, as `osprey f.osp --llvm | head` does, ends the
//! output and nothing else: no panic, and the command's own exit status (#585).
//! Implements [FAILURE-EXPLICIT].

use crate::{launcher, osprey, Scratch};
use std::process::{Command, Output, Stdio};

const PROGRAM: &str =
    "/// Doubles a number.\nfn double(n: int) = n\nfn main() = print(double(21))\n";

/// The output of `command` once nothing reads its stdout.
fn unread(mut command: Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("osprey starts");
    drop(child.stdout.take());
    child.wait_with_output().expect("osprey ends")
}

fn assert_quiet(args: &[&str], expected: bool) {
    let mut command = osprey();
    let _ = command.args(args).current_dir(launcher::repo_root());
    let output = unread(command);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
    assert!(!stderr.contains("Broken pipe"), "{args:?}: {stderr}");
    assert_eq!(output.status.success(), expected, "{args:?}: {stderr}");
}

#[test]
fn every_printing_mode_survives_a_reader_that_closed() {
    let scratch = Scratch::new("closed_reader");
    let path = scratch.write("closed.osp", PROGRAM);
    let file = path.to_str().expect("utf-8 path");
    for mode in [
        "--ast",
        "--ast-json",
        "--llvm",
        "--symbols",
        "--signature",
        "--deps",
        "--list-tests",
        "--doctests",
        "--check",
    ] {
        assert_quiet(&[file, mode], true);
    }
    for args in [
        &["src/osprey/packages/math", "--source-graph"][..],
        &["--version"],
        &["--version", "--json"],
        &["--hover", "print"],
        &["hunt", "--help"],
    ] {
        assert_quiet(args, true);
    }
}

#[test]
fn a_closed_reader_keeps_the_command_s_own_verdict() {
    let scratch = Scratch::new("closed_verdict");
    let untidy = scratch.write("untidy.osp", "fn   main( ) =   print( 1 )\n");
    let untidy = untidy.to_str().expect("utf-8 path");
    assert_quiet(&["fmt", "--check", untidy], false);
    assert_quiet(&["fmt", untidy], true);
    let broken = scratch.write("broken.osp", "fn main() = print(missing)\n");
    assert_quiet(&[broken.to_str().expect("utf-8 path"), "--llvm"], false);
}

/// Only a closed reader is fine: output lost to a full disk is a failure.
#[cfg(target_os = "linux")]
#[test]
fn output_that_cannot_be_written_is_a_reported_failure() {
    let full = std::fs::File::options()
        .write(true)
        .open("/dev/full")
        .expect("/dev/full");
    let output = osprey()
        .arg("--version")
        .stdout(full)
        .output()
        .expect("osprey runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("cannot write"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}
