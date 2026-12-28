//! Two builds of one program are the same byte for byte
//! [TESTING-NATIVE-REPEATABLE]: for each kind of program, flavor, memory mode
//! and target, from another folder, with another environment, at another time,
//! and beside other builds.

use super::launcher::{osprey, repo_root};
use super::{finished, Scratch};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

const EXE: &str = std::env::consts::EXE_SUFFIX;

/// A program by its file name, and what it prints.
const PROGRAMS: [(&str, &str, &str); 12] = [
    ("list.osp", "let xs = [1, 2, 3]\nprint(\"${xs}\")\nprint(foldList(xs, 0, |sum, x| => wrapAdd(sum, x)))\n", "[1, 2, 3]\n6\n"),
    ("map.osp", "let ages = { \"ada\": 36, \"héllo 🐦\": 7 }\nprint(mapLength(ages))\nprint(toUpperCase(\"text\"))\n", "2\nTEXT\n"),
    ("record.osp", "type Shape = Dot | Box { side: float }\nfn area(shape) = match shape {\n    Box { side } => side * side\n    Dot => 0.0\n}\nprint(area(Box { side: 1.5 }))\nprint(Dot)\n", "2.25\nDot\n"),
    ("effect.osp", "effect Ask { get: fn() -> int }\nfn twice() -> int ![Ask] = wrapMul(perform Ask.get(), 2)\nlet answer = {\n    handle Ask {\n        get => 21\n    }\n    twice()\n}\nprint(answer)\n", "42\n"),
    ("fiber.osp", "let one = spawn 40\nlet two = spawn 2\nprint(wrapAdd(await(one), await(two)))\n", "42\n"),
    ("http.osp", "print(match httpCreateClient(\"http://127.0.0.1:1/\", 10) {\n    Success { value } => \"client\"\n    Error { message } => message\n})\n", "client\n"),
    ("ffi.osp", "// @link: m\nextern fn cbrt(x: float) -> float ![]\nprint(cbrt(0.0))\n", "0.0\n"),
    ("empty.osp", "", ""),
    ("ml.ospml", "double x = wrapMul (x, 2)\nprint (double 21)\n", "42\n"),
    ("python.py", "# osprey: flavor=python\ndef double(x: int) -> int:\n    return wrapMul(x, 2)\nprint(double(21))\n", "42\n"),
    ("script.ts", "function double(x: int): int { return wrapMul(x, 2); }\nprint(double(21));\n", "42\n"),
    ("dart.dart", "int twice(int x) => x * 2;\nvoid main() { print(twice(21)); }\n", "42\n"),
];

/// A project of several files, with an effect and a type of its own.
const PROJECT: [(&str, &str); 4] = [
    ("osprey.toml", "[project]\nname = \"several\"\nroot = \"app\"\nsource = \"src\"\nentry = \"src/main.osp\"\n"),
    ("src/main.osp", "namespace app;\nimport app::Sums\nimport app::Words\nprint(Words::said(Sums::total([1, 2, 3])))\n"),
    ("src/sums.osp", "namespace app;\nmodule Sums {\n    export fn total(xs: List<int>) = foldList(xs, 0, |sum, x| => wrapAdd(sum, x))\n}\n"),
    ("src/words.osp", "namespace app;\nmodule Words {\n    export fn said(n: int) = \"total ${n}\"\n}\n"),
];
const PROJECT_PRINTS: &str = "total 6\n";

/// The options that make one binary different from another on purpose.
#[derive(Clone, Copy)]
struct Mode {
    name: &'static str,
    flags: &'static [&'static str],
    runs: bool,
}

const fn native(name: &'static str, flags: &'static [&'static str]) -> Mode {
    Mode {
        name,
        flags,
        runs: true,
    }
}

const NATIVE: [Mode; 3] = [
    native("gc", &["--memory=gc"]),
    native("arc", &["--memory=arc"]),
    native("ownership", &["--memory=ownership"]),
];

/// The linker on a Mac records where the object file stood, and only there.
#[cfg(target_os = "linux")]
const TRACED: [Mode; 2] = [
    native("debug", &["--debug"]),
    native("profile", &["--profile"]),
];

/// The runner with the WASI toolchain is the Linux one.
#[cfg(target_os = "linux")]
const WASM: [Mode; 4] = [
    wasm("wasm_arc", &["--target=wasm32", "--memory=arc"]),
    wasm("wasm_ownership", &["--target=wasm32", "--memory=ownership"]),
    wasm("direct_arc", &["--target=wasm32-direct", "--memory=arc"]),
    wasm(
        "direct_ownership",
        &["--target=wasm32-direct", "--memory=ownership"],
    ),
];

#[cfg(target_os = "linux")]
const fn wasm(name: &'static str, flags: &'static [&'static str]) -> Mode {
    Mode {
        name,
        flags,
        runs: false,
    }
}

/// One program in two folders, to be built once in each.
struct Build {
    program: &'static str,
    printed: &'static str,
    mode: Mode,
}

impl Build {
    fn out(&self, home: &Path) -> PathBuf {
        let folder = home.join("out").join(self.program).join(self.mode.name);
        std::fs::create_dir_all(&folder).expect("output folder");
        folder.join(format!("built{EXE}"))
    }

    /// Build the copy under `source` into `home`, and read what was written.
    fn bytes(
        &self,
        source: &Path,
        home: &Path,
        prepare: &(impl Fn(&mut Command) + Sync),
    ) -> Vec<u8> {
        let out = self.out(home);
        let mut command = osprey();
        let _ = command
            .arg(source.join(self.program))
            .args(["--compile", "--quiet", "--no-warnings"])
            .args(self.mode.flags)
            .arg("-o")
            .arg(&out);
        prepare(&mut command);
        let (code, stdout, stderr) = finished(&mut command);
        let what = format!("{} {}", self.program, self.mode.name);
        assert_eq!(
            (code, stdout.as_str(), stderr.as_str()),
            (Some(0), "", ""),
            "{what}"
        );
        if self.mode.runs {
            let mut built = Command::new(&out);
            let (code, stdout, stderr) = finished(built.current_dir(home));
            let ran = (code, stdout.as_str(), stderr.as_str());
            assert_eq!(ran, (Some(0), self.printed, ""), "{what}");
        }
        std::fs::read(&out).expect("built program")
    }
}

/// Every program, and the project, in the folder `name`.
fn sources(scratch: &Scratch, name: &str) -> PathBuf {
    let home = scratch.0.join(name);
    std::fs::create_dir_all(home.join("project/src")).expect("folder");
    for (file, text, _) in PROGRAMS {
        std::fs::write(home.join(file), text).expect("source");
    }
    for (file, text) in PROJECT {
        std::fs::write(home.join("project").join(file), text).expect("source");
    }
    home
}

/// Every wanted program in every mode. The Dart flavor's own library shares
/// values, which `--memory=ownership` refuses.
fn each(modes: &[Mode], wanted: impl Fn(&str) -> bool) -> Vec<Build> {
    let programs = PROGRAMS.map(|(program, _, printed)| (program, printed));
    let programs = programs.into_iter().chain([("project", PROJECT_PRINTS)]);
    programs
        .filter(|(program, _)| wanted(program))
        .flat_map(|(program, printed)| {
            let supported =
                move |mode: &&Mode| !(program == "dart.dart" && mode.name.contains("ownership"));
            modes.iter().filter(supported).map(move |mode| Build {
                program,
                printed,
                mode: *mode,
            })
        })
        .collect()
}

/// Build all of `builds` under `home`, four at a time.
fn build_all(
    builds: &[Build],
    source: &Path,
    home: &Path,
    prepare: &(impl Fn(&mut Command) + Sync),
) -> Vec<Vec<u8>> {
    let share = builds.len().div_ceil(4).max(1);
    std::thread::scope(|threads| {
        let running: Vec<_> = builds
            .chunks(share)
            .map(|share| {
                threads.spawn(move || {
                    let built = share.iter().map(|build| build.bytes(source, home, prepare));
                    built.collect::<Vec<_>>()
                })
            })
            .collect();
        let done = running
            .into_iter()
            .map(|share| share.join().expect("builds"));
        done.flatten().collect()
    })
}

fn seconds() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.expect("clock").as_secs()
}

/// Build everything twice: in the checkout as it is, then in a folder with
/// another name, at a later second, with another user, language, time zone and
/// temporary folder. When `moved`, the source is an older copy in that folder too.
fn assert_repeatable(name: &str, builds: &[Build], moved: bool) {
    let scratch = Scratch::new(name);
    let here = sources(&scratch, "here");
    let began = seconds();
    let first = build_all(builds, &here, &here, &|_: &mut Command| {});
    while seconds() == began {
        std::thread::yield_now();
    }
    let there = sources(&scratch, "over there/žluťoučký 🐦");
    let temporary = scratch.0.join("another temporary folder");
    std::fs::create_dir_all(&temporary).expect("folder");
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for (file, _, _) in PROGRAMS {
        let source = std::fs::File::options().write(true).open(there.join(file));
        source
            .expect("source")
            .set_modified(old)
            .expect("an old source");
    }
    let second = build_all(
        builds,
        if moved { &there } else { &here },
        &there,
        &|command: &mut Command| {
            let _ = command.current_dir(&there).env("TZ", "Asia/Shanghai");
            for (variable, value) in [
                ("LANG", "cs_CZ.UTF-8"),
                ("LC_ALL", "C"),
                ("USER", "someone"),
            ] {
                let _ = command.env(variable, value);
            }
            for variable in ["TMPDIR", "TMP", "TEMP"] {
                let _ = command.env(variable, &temporary);
            }
        },
    );
    let differ: Vec<_> = builds
        .iter()
        .zip(first.iter().zip(&second))
        .filter(|(_, (first, second))| first != second)
        .map(|(build, (first, second))| {
            let at = first.iter().zip(second.iter()).position(|(a, b)| a != b);
            format!("{} {} at byte {at:?}", build.program, build.mode.name)
        })
        .collect();
    assert_eq!(differ, Vec::<String>::new());
    assert!(
        first.iter().all(|bytes| bytes.len() > 1000),
        "a binary is empty"
    );
    let left = std::fs::read_dir(&temporary).expect("folder");
    assert_eq!(left.count(), 0, "a build left its temporary files");
}

#[test]
fn native_builds_of_every_kind_of_program_are_repeatable() {
    assert_repeatable("repeat_native", &each(&NATIVE, |_| true), true);
}

#[cfg(target_os = "linux")]
#[test]
fn debug_and_profile_builds_are_repeatable_off_a_mac() {
    // A debugger finds the source by the path written in the program.
    let wanted = |program: &str| ["list.osp", "fiber.osp", "project"].contains(&program);
    assert_repeatable("repeat_traced", &each(&TRACED, wanted), false);
}

#[cfg(target_os = "linux")]
#[test]
fn wasm_modules_of_every_kind_of_program_are_repeatable() {
    // A wasm module links no C library and opens no socket.
    let wanted = |program: &str| !["ffi.osp", "http.osp"].contains(&program);
    assert_repeatable("repeat_wasm", &each(&WASM, wanted), true);
}

/// A program that differs has to give another binary, or equal bytes say nothing.
#[test]
fn different_programs_and_memory_modes_give_different_binaries() {
    let scratch = Scratch::new("repeat_differs");
    let home = sources(&scratch, "here");
    let builds = each(&NATIVE, |program| {
        program == "list.osp" || program == "map.osp"
    });
    let built = build_all(&builds, &home, &home, &|_: &mut Command| {});
    let named = builds.iter().zip(&built);
    for (at, (build, bytes)) in named.enumerate() {
        let others = built.iter().skip(at + 1);
        let same = others.filter(|other| *other == bytes).count();
        assert_eq!(same, 0, "{} {}", build.program, build.mode.name);
    }
}

/// Builds that share a source name and a temporary folder, at the same time,
/// each get their own program, the one a build alone gives.
#[test]
fn builds_at_the_same_time_keep_their_files_apart() {
    let scratch = Scratch::new("at_once");
    let start = |name: &str, at: usize| {
        let home = scratch.0.join(name).join(at.to_string());
        std::fs::create_dir_all(&home).expect("folder");
        let source = home.join("main.osp");
        std::fs::write(&source, format!("print(\"program {name}\")\n")).expect("source");
        let out = home.join(format!("main{EXE}"));
        let mut command = osprey();
        let _ = command
            .arg(source)
            .args(["--compile", "--quiet", "-o"])
            .arg(&out);
        (
            out,
            command
                .current_dir(repo_root())
                .spawn()
                .expect("compiler starts"),
        )
    };
    let names = ["a", "b", "c", "d"];
    let running: Vec<_> = names
        .iter()
        .flat_map(|name| [0, 1].map(|at| (name, start(name, at))))
        .collect();
    let mut built = Vec::new();
    for (name, (out, mut running)) in running {
        assert!(running.wait().expect("compiler ends").success(), "{name}");
        let (code, stdout, stderr) = finished(&mut Command::new(&out));
        let ran = (code, stdout, stderr);
        assert_eq!(ran, (Some(0), format!("program {name}\n"), String::new()));
        built.push((name, std::fs::read(&out).expect("built program")));
    }
    for (name, bytes) in &built {
        let (out, mut alone) = start(name, 2);
        assert!(alone.wait().expect("compiler ends").success(), "{name}");
        assert!(
            *bytes == std::fs::read(&out).expect("built program"),
            "{name}"
        );
    }
}
