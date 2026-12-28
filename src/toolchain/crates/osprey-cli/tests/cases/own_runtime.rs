//! A compiler links the C runtime of its own release, wherever it runs from
//! [FFI-LINK-OWN-RUNTIME]: what it accepts, what it refuses and in which words,
//! and where it looks.

use super::launcher::repo_root;
use super::{finished, Scratch};
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../common/installed.rs"]
mod installed;

const EXE: &str = std::env::consts::EXE_SUFFIX;

/// One runtime archive, the flags that choose it, and a program that needs it.
#[derive(Clone, Copy, Debug)]
struct Runtime {
    archive: &'static str,
    flags: &'static [&'static str],
    source: &'static str,
}

const HELLO: &str = "print(\"own runtime\")\n";
const PRINTED: &str = "own runtime\n";
const HTTP: &str = "print(match httpCreateClient(\"http://127.0.0.1:1/\", 10) {\n    \
                    Success { value } => \"own runtime\"\n    Error { message } => message\n})\n";

const fn runtime(
    archive: &'static str,
    flags: &'static [&'static str],
    source: &'static str,
) -> Runtime {
    Runtime {
        archive,
        flags,
        source,
    }
}

const NATIVE: [Runtime; 6] = [
    runtime("libfiber_runtime_gc.a", &["--memory=gc"], HELLO),
    runtime("libfiber_runtime_arc.a", &["--memory=arc"], HELLO),
    runtime(
        "libfiber_runtime_ownership.a",
        &["--memory=ownership"],
        HELLO,
    ),
    runtime("libhttp_runtime_gc.a", &["--memory=gc"], HTTP),
    runtime("libhttp_runtime_arc.a", &["--memory=arc"], HTTP),
    runtime("libhttp_runtime_ownership.a", &["--memory=ownership"], HTTP),
];

/// The runner with the WASI toolchain is the Linux one.
#[cfg(target_os = "linux")]
const WASM: &[Runtime] = &[
    runtime(
        "libosprey_runtime_wasm_arc.a",
        &["--target=wasm32", "--memory=arc"],
        HELLO,
    ),
    runtime(
        "libosprey_runtime_wasm_ownership.a",
        &["--target=wasm32", "--memory=ownership"],
        HELLO,
    ),
    runtime(
        "osprey_runtime_wasm_arc.wasm",
        &["--target=wasm32-direct", "--memory=arc"],
        HELLO,
    ),
    runtime(
        "osprey_runtime_wasm_ownership.wasm",
        &["--target=wasm32-direct", "--memory=ownership"],
        HELLO,
    ),
];
#[cfg(not(target_os = "linux"))]
const WASM: &[Runtime] = &[];

fn runtimes() -> impl Iterator<Item = Runtime> {
    NATIVE.into_iter().chain(WASM.iter().copied())
}

/// A compiler installed in a folder of its own with every archive beside it.
struct Installed {
    scratch: Scratch,
    compiler: PathBuf,
}

/// The checkout's own copy of an archive.
fn built(runtime: Runtime) -> PathBuf {
    let bin = repo_root().join("src/toolchain/compiler/bin");
    bin.join(runtime.archive)
}

fn put(archive: &Path, bytes: impl AsRef<[u8]>) {
    // The copy beside the compiler may be a link to the checkout's archive.
    drop(std::fs::remove_file(archive));
    std::fs::write(archive, bytes).expect("archive");
}

impl Installed {
    fn new(name: &str) -> Self {
        Self::at(name, "installed")
    }

    fn at(name: &str, folder: &str) -> Self {
        let mut scratch = Scratch::new(name);
        // Messages name the real folder, and a Mac's temporary one is a link.
        scratch.0 = osprey_project::paths::canonical_or_given(&scratch.0);
        let home = scratch.0.join(folder);
        std::fs::create_dir_all(&home).expect("folder");
        let compiler = home.join(format!("osprey{EXE}"));
        installed::install(&compiler).expect("installed compiler");
        let installation = Self { scratch, compiler };
        runtimes().for_each(|runtime| installation.restore(runtime));
        installation
    }

    fn beside(&self, runtime: Runtime) -> PathBuf {
        self.compiler.with_file_name(runtime.archive)
    }

    fn restore(&self, runtime: Runtime) {
        let (built, beside) = (built(runtime), self.beside(runtime));
        drop(std::fs::remove_file(&beside));
        let copied = std::fs::copy(&built, &beside);
        assert!(copied.is_ok(), "{}: {copied:?}", built.display());
    }

    fn folder(&self, name: &str) -> PathBuf {
        let path = self.scratch.0.join(name);
        std::fs::create_dir_all(&path).expect("folder");
        path
    }

    fn out(&self) -> PathBuf {
        self.scratch.0.join(format!("out{EXE}"))
    }

    fn build(&self, runtime: Runtime) -> Command {
        self.build_with(&self.compiler, runtime)
    }

    fn build_with(&self, compiler: &Path, runtime: Runtime) -> Command {
        let source = self.scratch.write("program.osp", runtime.source);
        drop(std::fs::remove_file(self.out()));
        let mut command = Command::new(compiler);
        let _ = command
            .arg(source)
            .args(["--compile", "--quiet", "--no-warnings"])
            .args(runtime.flags)
            .arg("-o")
            .arg(self.out())
            .env_remove("OSPREY_RUNTIME_DIR")
            .current_dir(&self.scratch.0);
        command
    }

    /// The build says nothing, and its program runs, or is a wasm module.
    fn assert_links(&self, command: &mut Command, what: &str) {
        let (code, stdout, stderr) = finished(command);
        let said = (code, stdout.as_str(), stderr.as_str());
        assert_eq!(said, (Some(0), "", ""), "{what}");
        let program = std::fs::read(self.out()).expect("built program");
        if program.starts_with(b"\0asm") {
            assert!(what.contains("wasm"), "{what}");
            return;
        }
        let (code, stdout, stderr) = finished(&mut Command::new(self.out()));
        let ran = (code, stdout.as_str(), stderr.as_str());
        assert_eq!(ran, (Some(0), PRINTED, ""), "{what}");
    }

    /// The build fails with exactly `message` and leaves no program.
    fn assert_refused(&self, command: &mut Command, message: &str) {
        let (code, stdout, stderr) = finished(command);
        let said = (code, stdout.as_str(), stderr.as_str());
        assert_eq!(said, (Some(1), "", format!("{message}\n").as_str()));
        assert!(!self.out().exists(), "a refused runtime was linked");
    }
}

/// The whole message about the archive at `path`.
fn foreign(path: &Path, theirs: &str) -> String {
    let own = installed::own_version();
    format!(
        "error: the C runtime {} {theirs}, but this compiler is Osprey {own}. Reinstall Osprey, \
         or in a checkout rebuild the runtime with OSPREY_VERSION={own}",
        path.display()
    )
}

/// Archives that are not this compiler's, and what is said of each.
fn strangers() -> Vec<(Vec<u8>, String)> {
    let own = installed::own_version();
    let unnamed = "names no Osprey version";
    let stamped = |version: &str| {
        let theirs = format!("is from Osprey {version}");
        (installed::runtime_of(version).into_bytes(), theirs)
    };
    let mut strangers = vec![
        stamped("0.51.2"),
        stamped("99.0.0"),
        stamped(&format!("{own}0")),
        stamped(&format!("{own}-rc.1")),
        stamped(&format!(" {own}")),
        stamped(own.get(1..).expect("a version")),
        stamped(""),
    ];
    let named = installed::runtime_of(own);
    let cut_short = named.trim_end().to_owned();
    for unstamped in [
        Vec::new(),
        b"!<arch>\n".to_vec(),
        vec![0; 4096],
        cut_short.into_bytes(),
        b"osprey-runtime-version=\xff\xfe\n".to_vec(),
        named.to_uppercase().into_bytes(),
    ] {
        strangers.push((unstamped, unnamed.to_owned()));
    }
    strangers
}

#[test]
fn an_archive_of_another_release_or_of_none_is_refused_by_name() {
    let installed = Installed::new("foreign_runtime");
    // Inside a checkout that has the right archives, and outside one.
    let folders = [repo_root(), installed.scratch.0.clone()];
    for runtime in runtimes() {
        let beside = installed.beside(runtime);
        for (at, (bytes, theirs)) in strangers().into_iter().enumerate() {
            put(&beside, bytes);
            let mut command = installed.build(runtime);
            let folder = folders.get(at % 2).expect("folder");
            installed.assert_refused(command.current_dir(folder), &foreign(&beside, &theirs));
        }
        installed.restore(runtime);
        installed.assert_links(&mut installed.build(runtime), runtime.archive);
    }
}

#[test]
fn an_archive_that_cannot_be_read_or_linked_stops_the_build() {
    let installed = Installed::new("broken_runtime");
    for runtime in runtimes() {
        let beside = installed.beside(runtime);
        // Named for this release and nothing else: the linker's own complaint.
        put(&beside, installed::runtime_of(installed::own_version()));
        let (code, stdout, stderr) = finished(&mut installed.build(runtime));
        assert_eq!(
            (code, stdout.as_str()),
            (Some(1), ""),
            "{runtime:?}: {stderr}"
        );
        assert!(stderr.contains("error:"), "{runtime:?}: {stderr}");
        assert!(!installed.out().exists(), "{runtime:?}");
        std::fs::remove_file(&beside).expect("archive");
        std::fs::create_dir(&beside).expect("a folder with the archive's name");
        let (code, stdout, stderr) = finished(&mut installed.build(runtime));
        assert_eq!(
            (code, stdout.as_str()),
            (Some(1), ""),
            "{runtime:?}: {stderr}"
        );
        let expected = format!("error: cannot read {}: ", beside.display());
        assert!(stderr.starts_with(&expected), "{runtime:?}: {stderr}");
        assert_eq!(stderr.lines().count(), 1, "{runtime:?}: {stderr}");
        assert!(!installed.out().exists(), "{runtime:?}");
        std::fs::remove_dir(&beside).expect("folder");
        // Gone, the checkout this compiler was built in has one.
        installed.assert_links(&mut installed.build(runtime), runtime.archive);
        installed.restore(runtime);
    }
}

#[test]
fn a_compiler_run_inside_another_checkout_links_its_own_runtime() {
    let installed = Installed::new("own_runtime");
    // Every folder the working directory used to be searched for: a foreign
    // archive in one of them must be neither linked nor complained about.
    for place in [
        "checkout/work/here",
        "checkout/work/here/src/toolchain/compiler/bin",
        "checkout/work/here/src/toolchain/compiler/lib",
        "checkout/work/here/bin",
        "checkout/work/here/lib",
        "checkout/work/bin",
        "checkout/bin",
    ] {
        let place = installed.folder(place);
        for runtime in runtimes() {
            put(
                &place.join(runtime.archive),
                installed::runtime_of("0.51.2"),
            );
        }
    }
    for runtime in runtimes() {
        for folder in ["checkout/work/here", "checkout/work", "checkout"] {
            let mut command = installed.build(runtime);
            let _ = command.current_dir(installed.folder(folder));
            installed.assert_links(&mut command, runtime.archive);
        }
    }
}

/// Installed the way a release or Homebrew lays it out, in a folder with a
/// space and letters past ASCII, and started through a link.
#[test]
fn a_compiler_finds_its_runtime_whatever_its_folder_is_called() {
    let installed = Installed::at("odd folders", "Program Files/žluťoučký 🐦/bin");
    let prefix = installed.scratch.0.join("Program Files/žluťoučký 🐦");
    let mut started_as = vec![installed.compiler.clone()];
    #[cfg(unix)]
    {
        let link = installed.folder("links").join("osprey");
        std::os::unix::fs::symlink(&installed.compiler, &link).expect("link");
        let second = installed.folder("more links").join("osp");
        std::os::unix::fs::symlink(&link, &second).expect("link to a link");
        started_as.extend([link, second]);
    }
    for folder in ["bin", "lib"] {
        for runtime in runtimes() {
            let home = prefix.join(folder);
            std::fs::create_dir_all(&home).expect("folder");
            drop(std::fs::remove_file(installed.beside(runtime)));
            let archive = home.join(runtime.archive);
            for compiler in &started_as {
                // The archive there is the one that counts: a foreign one is refused.
                put(&archive, installed::runtime_of("0.51.2"));
                let mut command = installed.build_with(compiler, runtime);
                let refusal = foreign(&archive, "is from Osprey 0.51.2");
                installed.assert_refused(&mut command, &refusal);
                put(&archive, std::fs::read(built(runtime)).expect("archive"));
                let mut command = installed.build_with(compiler, runtime);
                installed.assert_links(&mut command, runtime.archive);
            }
        }
    }
}

#[test]
fn a_named_runtime_folder_comes_first_and_still_has_to_match() {
    let installed = Installed::new("named_runtime");
    let kit = installed.folder("a kit/žlutý");
    let file = installed.scratch.write("a file", "");
    let empty = installed.folder("empty");
    let missing = installed.scratch.0.join("missing");
    let old = installed::runtime_of("0.51.2");
    for runtime in runtimes() {
        let named = |folder: &Path| {
            let mut command = installed.build(runtime);
            let _ = command.env("OSPREY_RUNTIME_DIR", folder);
            command
        };
        let (beside, carried) = (installed.beside(runtime), kit.join(runtime.archive));
        // A foreign archive in the named folder is refused, not passed over.
        put(&carried, &old);
        let theirs = "is from Osprey 0.51.2";
        installed.assert_refused(&mut named(&kit), &foreign(&carried, theirs));
        // A relative name counts from the working directory.
        let relative = Path::new("a kit").join("žlutý");
        let shown = relative.join(runtime.archive);
        installed.assert_refused(&mut named(&relative), &foreign(&shown, theirs));
        // No folder, none there, a file, or one without the archive: the usual
        // places, and never the working directory for an empty name.
        put(&installed.scratch.0.join(runtime.archive), &old);
        for passed_over in [Path::new(""), &missing, &file, &empty] {
            let what = format!("{} for {passed_over:?}", runtime.archive);
            installed.assert_links(&mut named(passed_over), &what);
        }
        // The named folder's archive wins over the one beside the compiler,
        // and nothing is said of the other.
        put(&carried, std::fs::read(built(runtime)).expect("archive"));
        put(&beside, &old);
        for folder in [&kit, &relative] {
            installed.assert_links(&mut named(folder), runtime.archive);
        }
        installed.assert_refused(&mut named(&empty), &foreign(&beside, theirs));
        installed.restore(runtime);
    }
}
