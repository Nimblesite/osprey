//! Documentation examples use the ordinary compiler gates and backends.
//! Implements [DOC-DOCTEST-HARNESS].

use crate::project::CompilationInput;
use crate::{native_executable, report_type_errors, sandbox, target_error, Cli};
use osprey_ast::DocExample;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Output};

/// Gate the example on the program the checker reads, then run the one the
/// backend lowers.
pub(super) fn check(
    cli: &Cli,
    input: &CompilationInput,
    backend: osprey_ast::Program,
    example: &DocExample,
) -> Result<(), String> {
    if report_type_errors(input, cli.warnings, &cli.memory) != 0 {
        return Err("documentation example failed compilation".into());
    }
    let input = CompilationInput::script(
        input.display_path(),
        input.source().to_string(),
        super::synthesize::reachable(backend, &["main".to_owned()].into()),
    );
    let native_probe = example.native_only && cli.target.is_wasm_module();
    validate(cli, &input, native_probe)?;
    if !example.run || native_probe {
        return Ok(());
    }
    let (mut command, temporary) = executable(cli, &input)?;
    if let Some((variable, _)) = crate::invocation::exit_audit(&cli.memory) {
        let _ = command.env(variable, "1");
    }
    let output = super::process::capture(&mut command);
    if let Some(path) = temporary {
        crate::native::remove_temporary(&path);
    }
    compare(&output?, example, &cli.memory)
}

fn validate(cli: &Cli, input: &CompilationInput, native_probe: bool) -> Result<(), String> {
    let violations = sandbox::violations(input.program(), cli.policy);
    if !violations.is_empty() {
        return Err(violations.join("\n"));
    }
    if native_probe {
        return require_capability_refusal(cli, input);
    }
    if target_error(cli, input).is_some() {
        return Err("documentation example failed compilation".into());
    }
    Ok(())
}

fn require_capability_refusal(cli: &Cli, input: &CompilationInput) -> Result<(), String> {
    let Err(reason) = crate::target_capabilities::validate(input.program(), cli.target) else {
        return Err("this example is portable; remove `native` from its code fence".into());
    };
    eprintln!(
        "{}: native example confirmed: {reason}",
        input.display_path()
    );
    Ok(())
}

fn executable(cli: &Cli, input: &CompilationInput) -> Result<(Command, Option<PathBuf>), String> {
    if cli.target.is_wasm_module() {
        return wasm_executable(cli, input);
    }
    if !cli.target.is_executable() {
        return Err(format!(
            "runnable doctests require native or wasm32, found {}",
            cli.target.name
        ));
    }
    let (path, temporary) =
        native_executable(input, crate::native::NativeOptions::from_cli(cli)).map_err(failed)?;
    let mut command = Command::new(&path);
    crate::toolchain::ends_with_this_process(&mut command);
    crate::toolchain::runner_alive().map_err(|error| error.to_string())?;
    Ok((command, temporary.then_some(path)))
}

fn wasm_executable(
    cli: &Cli,
    input: &CompilationInput,
) -> Result<(Command, Option<PathBuf>), String> {
    let path = std::env::temp_dir().join(format!(
        "{}.wasm",
        crate::scratch_stem(input.display_path())
    ));
    crate::wasm::build(cli.target, input.debug_path(), input.program(), &path).map_err(failed)?;
    let runner = crate::toolchain::tool("OSPREY_WASM_RUN", "wasmtime");
    let mut command = Command::new(runner);
    let _ = command.arg(&path);
    Ok((command, Some(path)))
}

fn failed(_: ExitCode) -> String {
    "documentation example could not be compiled".into()
}

fn compare(output: &Output, example: &DocExample, memory: &str) -> Result<(), String> {
    if !output.status.success() {
        return Err(format!(
            "example exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let expected = expected_bytes(example)?;
    let stdout = text_stdout(&output.stdout);
    if stdout != expected {
        return Err(format!(
            "stdout mismatch\nexpected: {:?}\nactual: {:?}",
            String::from_utf8_lossy(&expected),
            String::from_utf8_lossy(&stdout)
        ));
    }
    check_arc(&output.stderr, memory)
}

/// The example's stdout as the text it printed: a Windows program's stdout is in text mode, so
/// the C runtime writes each `\n` as `\r\n`, which the stated output never carries.
fn text_stdout(stdout: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(stdout.len());
    for (at, byte) in stdout.iter().enumerate() {
        let crlf = cfg!(windows) && *byte == b'\r' && stdout.get(at + 1) == Some(&b'\n');
        if !crlf {
            text.push(*byte);
        }
    }
    text
}

fn expected_bytes(example: &DocExample) -> Result<Vec<u8>, String> {
    match example.expected_output.as_deref() {
        Some("") => Ok(Vec::new()),
        Some(text) => Ok(format!("{text}\n").into_bytes()),
        None => Err("runnable documentation example has no expected output".into()),
    }
}

fn check_arc(stderr: &[u8], memory: &str) -> Result<(), String> {
    let Some((_, prefix)) = crate::invocation::exit_audit(memory) else {
        return Ok(());
    };
    let text = String::from_utf8_lossy(stderr);
    let counts: Vec<_> = text
        .lines()
        .filter_map(|line| {
            line.strip_prefix(prefix)?
                .split_once(" live objects")
                .map(|(count, _)| count)
        })
        .collect();
    if counts.as_slice() != ["0"] {
        return Err(format!(
            "expected one {memory} exit sentinel with zero live objects: {text}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{check_arc, expected_bytes};
    use osprey_ast::DocExample;

    #[test]
    fn arc_requires_one_zero_object_exit_record() {
        assert!(check_arc(b"[osp-arc] exit: 0 live objects\n", "arc").is_ok());
        for stderr in [
            "",
            "ordinary output\n",
            "[osp-arc] exit: 1 live objects\n",
            "[osp-arc] exit: 0 live objects\n[osp-arc] exit: 0 live objects\n",
            "[osp-arc] exit: unknown live objects\n",
        ] {
            assert!(check_arc(stderr.as_bytes(), "arc").is_err(), "{stderr}");
        }
        let owned = b"[osp-ownership] exit: 0 live objects, 0 KiB (+0 immortal)\n";
        assert!(check_arc(owned, "ownership").is_ok());
        // The ownership runtime is not ARC's: an ARC record never satisfies it.
        assert!(check_arc(b"[osp-arc] exit: 0 live objects\n", "ownership").is_err());
        assert!(check_arc(b"", "default").is_ok());
        assert!(check_arc(b"", "gc").is_ok());
    }

    #[test]
    fn expected_output_preserves_empty_and_unicode_whitespace() {
        for (output, bytes) in [
            ("", b"".as_slice()),
            ("hello \t", b"hello \t\n"),
            ("naïve\nsecond", "naïve\nsecond\n".as_bytes()),
        ] {
            let example = DocExample {
                code: String::new(),
                expected_output: Some(output.into()),
                run: true,
                native_only: false,
                flavor: None,
                twin: false,
            };
            assert_eq!(expected_bytes(&example).as_deref(), Ok(bytes));
        }
        let example = DocExample {
            code: String::new(),
            expected_output: None,
            run: true,
            native_only: false,
            flavor: None,
            twin: false,
        };
        assert!(expected_bytes(&example).is_err());
    }
}
