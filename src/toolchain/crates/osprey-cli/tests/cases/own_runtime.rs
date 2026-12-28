//! What ends up in a binary: the compiler's own runtime wherever it runs from
//! [FFI-LINK-OWN-RUNTIME], and nothing that differs between two builds
//! [TESTING-NATIVE-REPEATABLE].

use super::launcher::repo_root;
use super::{finished, osprey, Scratch};
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../common/installed.rs"]
mod installed;

const MEMORIES: [&str; 3] = ["gc", "arc", "ownership"];
const EXE: &str = std::env::consts::EXE_SUFFIX;

fn archive(kind: &str, memory: &str) -> String {
    format!("lib{kind}_runtime_{memory}.a")
}

/// An installed compiler with this checkout's runtime archives beside it.
fn installation(scratch: &Scratch) -> PathBuf {
    let home = folder(scratch, "installed");
    let compiler = home.join(format!("osprey{EXE}"));
    installed::install(&compiler).expect("installed compiler");
    for name in MEMORIES.map(|memory| archive("fiber", memory)) {
        let built = repo_root().join("src/toolchain/compiler/bin").join(&name);
        let copied = std::fs::copy(&built, home.join(&name));
        assert!(copied.is_ok(), "{}: {copied:?}", built.display());
    }
    compiler
}

fn folder(scratch: &Scratch, name: &str) -> PathBuf {
    let path = scratch.0.join(name);
    std::fs::create_dir_all(&path).expect("folder");
    path
}

fn compile(compiler: Command, memory: &str, source: &Path, out: &Path) -> Command {
    let mut command = compiler;
    let _ = command
        .arg(source)
        .args(["--compile", "--quiet", &format!("--memory={memory}"), "-o"])
        .arg(out);
    command
}

fn assert_builds_and_prints(command: &mut Command, program: &Path, printed: &str) {
    let (code, _, stderr) = finished(command);
    assert_eq!(code, Some(0), "{stderr}");
    let (code, stdout, stderr) = finished(&mut Command::new(program));
    assert_eq!((code, stdout.as_str()), (Some(0), printed), "{stderr}");
}

#[test]
fn a_compiler_run_inside_another_checkout_links_its_own_runtime() {
    let scratch = Scratch::new("own_runtime");
    let compiler = installation(&scratch);
    let source = scratch.write("hello.osp", "print(\"own runtime\")\n");
    let checkout = folder(&scratch, "checkout/work/here");
    // Every folder the working directory used to be searched for: a foreign
    // archive in one of them must be neither linked nor complained about.
    for place in [
        "checkout/work/here/src/toolchain/compiler/bin",
        "checkout/work/here/src/toolchain/compiler/lib",
        "checkout/work/here/bin",
        "checkout/work/bin",
        "checkout/bin",
    ] {
        let place = folder(&scratch, place);
        for memory in MEMORIES {
            let foreign = installed::runtime_of("0.51.2");
            std::fs::write(place.join(archive("fiber", memory)), foreign).expect("foreign");
        }
    }
    for memory in MEMORIES {
        let out = scratch.0.join(format!("hello_{memory}{EXE}"));
        let mut command = compile(Command::new(&compiler), memory, &source, &out);
        assert_builds_and_prints(command.current_dir(&checkout), &out, "own runtime\n");
    }
}

#[test]
fn a_runtime_of_another_release_beside_the_compiler_is_refused_by_name() {
    let scratch = Scratch::new("foreign_runtime");
    let compiler = installation(&scratch);
    let source = scratch.write("hello.osp", "print(\"never built\")\n");
    let (own, http) = (installed::own_version(), "http://127.0.0.1:1/");
    let served = scratch.write(
        "served.osp",
        &format!("print(httpCreateClient(\"{http}\", 10) ?: 0)\n"),
    );
    for memory in MEMORIES {
        let out = scratch.0.join(format!("out_{memory}{EXE}"));
        let beside = compiler.with_file_name(archive("fiber", memory));
        for (stamp, named) in [
            (installed::runtime_of("0.51.2"), "is from Osprey 0.51.2"),
            ("!<arch>\n".to_owned(), "names no Osprey version"),
        ] {
            std::fs::write(&beside, stamp).expect("another release's archive");
            let mut command = compile(Command::new(&compiler), memory, &source, &out);
            let (code, _, stderr) = finished(command.current_dir(&scratch.0));
            assert_eq!(code, Some(1), "{stderr}");
            for words in [
                &archive("fiber", memory),
                named,
                &format!("is Osprey {own}"),
            ] {
                assert!(stderr.contains(words), "{words}: {stderr}");
            }
            assert!(!out.exists(), "a refused runtime was linked");
        }
        // The archive beside the compiler is the one it looks at, for HTTP too.
        let beside = compiler.with_file_name(archive("http", memory));
        std::fs::write(&beside, installed::runtime_of("0.51.2")).expect("foreign HTTP archive");
        let mut command = compile(Command::new(&compiler), memory, &served, &out);
        let (code, _, stderr) = finished(command.current_dir(&scratch.0));
        assert_eq!(code, Some(1), "{stderr}");
        assert!(stderr.contains(&archive("http", memory)), "{stderr}");
    }
}

#[test]
fn a_named_runtime_folder_comes_first_and_still_has_to_match() {
    let scratch = Scratch::new("named_runtime");
    let compiler = installation(&scratch);
    let source = scratch.write("hello.osp", "print(\"named runtime\")\n");
    let (empty, kit) = (folder(&scratch, "empty"), folder(&scratch, "kit"));
    let foreign = installed::runtime_of("0.51.2");
    for memory in MEMORIES {
        let name = archive("fiber", memory);
        let out = scratch.0.join(format!("named_{memory}{EXE}"));
        let build = |named: &Path| {
            let mut command = compile(Command::new(&compiler), memory, &source, &out);
            let _ = command.env("OSPREY_RUNTIME_DIR", named).current_dir(&kit);
            command
        };
        // A foreign archive in the named folder is refused, not passed over.
        std::fs::write(kit.join(&name), &foreign).expect("foreign");
        let (code, _, stderr) = finished(&mut build(&kit));
        assert_eq!(code, Some(1), "{stderr}");
        assert!(
            stderr.contains(&kit.join(&name).display().to_string()),
            "{stderr}"
        );
        // No folder, or one without the archive: the compiler's own, never the working directory's.
        for named in [Path::new(""), &empty] {
            assert_builds_and_prints(&mut build(named), &out, "named runtime\n");
        }
        // The named folder's archive wins over the one beside the compiler.
        let beside = compiler.with_file_name(&name);
        let _ = std::fs::copy(&beside, kit.join(&name)).expect("the kit's own archive");
        std::fs::write(&beside, &foreign).expect("foreign");
        assert_builds_and_prints(&mut build(&kit), &out, "named runtime\n");
    }
}

#[test]
fn two_builds_of_one_program_are_the_same_byte_for_byte() {
    let scratch = Scratch::new("repeatable");
    let source = scratch.write("main.osp", "let xs = [1, 2, 3]\nprint(\"${xs}\")\n");
    for memory in MEMORIES {
        // One file name in two folders: a Mac signs a program with its file name.
        let builds = ["first", "second"].map(|name| {
            let out = folder(&scratch, &format!("{memory}/{name}")).join(format!("main{EXE}"));
            assert_builds_and_prints(
                &mut compile(osprey(), memory, &source, &out),
                &out,
                "[1, 2, 3]\n",
            );
            std::fs::read(&out).expect("built program")
        });
        assert!(
            builds[0] == builds[1],
            "two --memory={memory} builds differ"
        );
    }
}

#[test]
fn builds_at_the_same_time_keep_their_files_apart() {
    let scratch = Scratch::new("at_once");
    let builds = ["a", "b", "c", "d"].map(|name| {
        let home = folder(&scratch, name);
        let source = home.join("main.osp");
        std::fs::write(&source, format!("print(\"program {name}\")\n")).expect("source");
        let out = home.join(format!("main{EXE}"));
        let running = compile(osprey(), "gc", &source, &out).spawn();
        (name, out, running.expect("compiler starts"))
    });
    for (name, out, mut running) in builds {
        assert!(running.wait().expect("compiler ends").success(), "{name}");
        let (code, stdout, stderr) = finished(&mut Command::new(&out));
        let printed = format!("program {name}\n");
        assert_eq!((code, stdout), (Some(0), printed), "{stderr}");
    }
}
