//! Debug archives for the Apple slices, against the stub tools. [IOS-TARGET-DEBUG]
use super::{fails, Fixture};
use std::fs;
use std::process::Command;

/// The Apple slices, which share one debug contract. [IOS-TARGET-DEBUG]
const APPLE: [&str; 3] = ["ios", "ios-sim", "macos"];

/// One program in both flavors: a parameter, a binding on its own line and an export.
const DEBUG_SOURCES: [(&str, &str); 2] = [
    (
        "app.osp",
        "fn answer(seed: int) = {\n    let widened = satAdd(seed, 40)\n    satAdd(widened, 2)\n}\n",
    ),
    (
        "app.ospml",
        "answer : int -> int\nanswer seed =\n    widened = satAdd seed 40\n    satAdd widened 2\n",
    ),
];

/// What one stubbed Apple build handed to clang and published.
struct AppleBuild {
    clang: Vec<String>,
    ir: String,
    header: String,
}

/// Build `file` for `target` with `flags`, `OSPREY_DEBUG_OPT` set to `override_opt`.
fn apple_build(
    fixture: &Fixture,
    file: &str,
    target: &str,
    flags: &[&str],
    override_opt: Option<&str>,
) -> std::io::Result<AppleBuild> {
    let log = fixture.0.join("tools.log");
    drop(fs::remove_file(&log));
    let mut command = Command::new(env!("CARGO_BIN_EXE_osprey"));
    let _ = command
        .current_dir(&fixture.0)
        .args([file, "--compile", &format!("--target={target}")])
        .args(flags)
        .env("OSPREY_XCRUN", fixture.0.join("xcrun"))
        .env("MOBILE_SDK", fixture.0.join("sdk"))
        .env("MOBILE_TOOL_LOG", &log)
        .env("MOBILE_IR", fixture.0.join("emitted.ll"))
        .env_remove("MOBILE_FAIL_TOOL")
        .env_remove("OSPREY_DEBUG_OPT")
        .env_remove("OSPREY_OPT");
    if let Some(level) = override_opt {
        let _ = command.env("OSPREY_DEBUG_OPT", level);
    }
    let output = command.output()?;
    assert!(
        output.status.success(),
        "[IOS-TARGET-DEBUG] {target} {file} {flags:?} must build: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tools = fs::read_to_string(&log)?;
    let clang = tools
        .lines()
        .skip_while(|line| *line != "clang")
        .take_while(|line| *line != "libtool")
        .map(str::to_string)
        .collect();
    Ok(AppleBuild {
        clang,
        ir: fs::read_to_string(fixture.0.join("emitted.ll"))?,
        header: fs::read_to_string(fixture.0.join("out.h"))?,
    })
}

fn debug_sources(name: &str) -> std::io::Result<Fixture> {
    let fixture = Fixture::new(name)?;
    for (file, source) in DEBUG_SOURCES {
        fs::write(fixture.0.join(file), source)?;
    }
    Ok(fixture)
}

impl AppleBuild {
    fn optimization(&self) -> Vec<&str> {
        self.clang
            .iter()
            .filter(|flag| flag.starts_with("-O"))
            .map(String::as_str)
            .collect()
    }

    fn has(&self, flag: &str) -> bool {
        self.clang.iter().any(|seen| seen == flag)
    }

    /// The DWARF the spec requires: source file, functions, bindings and lines.
    fn assert_source_metadata(&self, file: &str, label: &str) {
        for expected in [
            "!llvm.dbg.cu".to_string(),
            "!\"Debug Info Version\"".into(),
            "!\"Dwarf Version\"".into(),
            "distinct !DICompileUnit(".into(),
            format!("!DIFile(filename: \"{file}\""),
            "!DISubprogram(name: \"answer\"".into(),
            "!DILocalVariable(name: \"seed\", arg: 1".into(),
            "!DILocalVariable(name: \"widened\"".into(),
            "!DILocation(line: ".into(),
        ] {
            assert!(self.ir.contains(&expected), "{label}: no {expected}");
        }
    }
}

/// `--debug` gives every Apple slice native debug policy: DWARF, frame pointers and `-O0`, with the
/// same C header as a release build, which itself keeps `-O2` and no metadata. [IOS-TARGET-DEBUG]
#[test]
fn apple_debug_archives_carry_source_metadata_in_both_flavors() -> std::io::Result<()> {
    let fixture = debug_sources("apple-debug")?;
    for target in APPLE {
        for (file, _) in DEBUG_SOURCES {
            let label = format!("{target} {file}");
            let debug = apple_build(&fixture, file, target, &["--debug", "-o", "out.a"], None)?;
            assert!(debug.has("-g"), "{label}: {:?}", debug.clang);
            assert!(debug.has("-fno-omit-frame-pointer"), "{label}");
            assert_eq!(debug.optimization(), ["-O0"], "{label}");
            debug.assert_source_metadata(file, &label);
            assert!(debug.ir.contains("define i64 @osprey_answer("), "{label}");

            let release = apple_build(&fixture, file, target, &["-o", "out.a"], None)?;
            assert_eq!(release.optimization(), ["-O2"], "{label}");
            assert!(!release.has("-g"), "{label}");
            assert!(!release.ir.contains("!llvm.dbg.cu"), "{label}");
            assert_eq!(debug.header, release.header, "{label}");
        }
    }
    Ok(())
}

/// Every debug modifier means for an archive what [DEBUGGER-BUILD-OPTIONS] says it means natively.
#[test]
fn apple_debug_archives_honour_every_debug_modifier() -> std::io::Result<()> {
    let fixture = debug_sources("apple-debug-options")?;
    for target in APPLE {
        for (file, _) in DEBUG_SOURCES {
            for (flags, level, expected, metadata) in [
                (&["--debug"][..], Some("-O1"), "-O1", true),
                (&["--debug-opt=none"][..], Some("-O1"), "-O0", true),
                (&["--debug-info=dwarf"][..], None, "-O0", true),
                (&["--debug-info=none"][..], None, "-O0", false),
                (&["--debug-memory=off"][..], None, "-O0", true),
                (&["--debug-preserve-symbols"][..], None, "-O0", true),
            ] {
                let label = format!("{target} {file} {flags:?} {level:?}");
                let args = [flags, &["-o", "out.a"]].concat();
                let built = apple_build(&fixture, file, target, &args, level)?;
                assert_eq!(built.optimization(), [expected], "{label}");
                assert!(built.has("-fno-omit-frame-pointer"), "{label}");
                assert_eq!(built.has("-g"), metadata, "{label}");
                assert_eq!(built.ir.contains("!llvm.dbg.cu"), metadata, "{label}");
            }
            let kept = fixture.0.join("out.a.ll");
            drop(fs::remove_file(&kept));
            let args = ["--debug-out", "out.a", "--debug-preserve-ir"];
            let built = apple_build(&fixture, file, target, &args, None)?;
            assert_eq!(fs::read_to_string(&kept)?, built.ir, "{target} {file}");
            assert!(fixture.0.join("out.a").exists(), "{target} {file}");
        }
    }
    Ok(())
}

/// `--check` and `--llvm` take the same flags as `--compile`; the slices and flags that still cannot
/// be debugged say so and name what can. [IOS-TARGET-OPTIONS] [DEBUGGER-BUILD]
#[test]
fn debug_modes_agree_and_refusals_name_the_targets_that_can_be_debugged() -> std::io::Result<()> {
    let fixture = debug_sources("apple-debug-modes")?;
    let osprey = |file: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_osprey"))
            .current_dir(&fixture.0)
            .arg(file)
            .args(args)
            .output()
    };
    for (file, _) in DEBUG_SOURCES {
        for target in APPLE.map(|name| format!("--target={name}")) {
            let checked = osprey(file, &["--debug", "--check", &target])?;
            assert!(checked.status.success(), "{file} {target}: {checked:?}");
            let shown = osprey(file, &["--debug", "--llvm", &target])?;
            assert!(shown.status.success(), "{file} {target}: {shown:?}");
            let ir = String::from_utf8_lossy(&shown.stdout);
            assert!(ir.contains("!DISubprogram(name: \"answer\""), "{target}");
            fails(
                &osprey(file, &["--profile", "--compile", &target])?,
                "--profile",
            );
        }
        for name in ["android-arm64", "android-x64", "wasm32", "wasm32-direct"] {
            fails(
                &osprey(file, &["--debug", "--compile", &format!("--target={name}")])?,
                &format!(
                    "`--debug` does not work with `--target={name}`. Use `--target=native`, `ios`, `ios-sim` or `macos`, or remove `--debug`."
                ),
            );
        }
    }
    Ok(())
}
