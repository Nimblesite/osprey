//! Compiled programs whose allocator refuses blocks [MEM-REFUSED-STOP]. A
//! preloaded C library stands in for a machine without memory: it refuses every
//! block of one size, the block at one position in the run, or every block from there on.
use super::{finish, osprey, temp_dir, Out};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(super) const BACKENDS: [&str; 3] = ["gc", "arc", "ownership"];
/// An empty standard input.
const NOTHING: &str = "/dev/null";
/// The status of a run that ended for want of memory.
pub(super) const STOPPED: i32 = 71;
/// The longest text the refused-size cases build: no other block shares its size,
/// and it is too long for a page of the collector.
const LONG_TEXT: usize = 5003;
/// The sizes a block of `LONG_TEXT` bytes and its terminator has, with and
/// without the header of the counting heaps, rounded up or not.
const LONG_TEXT_BLOCKS: std::ops::RangeInclusive<usize> = 5004..=5056;

const REFUSER: &str = r#"
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <unistd.h>
static _Atomic long asked;
static long limit(const char *name) { const char *v = getenv(name); return v ? atol(v) : 0; }
static int refused(size_t n) {
  static long size = -1, at, from;
  if (size < 0) { at = limit("REFUSE_AT"); from = limit("REFUSE_FROM"); size = limit("REFUSE_SIZE"); }
  long nth = atomic_fetch_add(&asked, 1) + 1;
  if (!((size && (long)n == size) || (at && nth == at) || (from && nth >= from))) return 0;
  errno = ENOMEM;
  return 1;
}
void *malloc(size_t n) {
  static void *(*real)(size_t);
  if (!real) real = dlsym(RTLD_NEXT, "malloc");
  return refused(n) ? 0 : real(n);
}
void *realloc(void *p, size_t n) {
  static void *(*real)(void *, size_t);
  if (!real) real = dlsym(RTLD_NEXT, "realloc");
  return refused(n) ? 0 : real(p, n);
}
void *calloc(size_t count, size_t n) {
  static void *(*real)(size_t, size_t);
  static int resolving;
  if (!real && resolving) return 0;
  resolving = 1;
  if (!real) real = dlsym(RTLD_NEXT, "calloc");
  return refused(count * n) ? 0 : real(count, n);
}
void *mmap(void *at, size_t n, int protection, int flags, int file, off_t offset) {
  if ((flags & MAP_ANONYMOUS) && refused(n)) return MAP_FAILED;
  return (void *)syscall(SYS_mmap, at, n, protection, flags, file, offset);
}
int posix_memalign(void **out, size_t align, size_t n) {
  static int (*real)(void **, size_t, size_t);
  if (!real) real = dlsym(RTLD_NEXT, "posix_memalign");
  return refused(n) ? ENOMEM : real(out, align, n);
}
__attribute__((destructor)) static void count(void) {
  if (!getenv("REFUSE_COUNT")) return;
  char text[24];
  int n = 0;
  for (long v = asked; v; v /= 10) text[n++] = (char)('0' + v % 10);
  while (n) (void)!write(2, &text[--n], 1);
}
"#;

pub(super) fn refuser(dir: &Path) -> PathBuf {
    let source = dir.join("refuser.c");
    let library = dir.join("refuser.so");
    let written = std::fs::write(&source, REFUSER);
    assert!(written.is_ok(), "write the refusing allocator: {written:?}");
    let built = finish(
        Command::new("clang")
            .args(["-shared", "-fPIC", "-o"])
            .args([&library, &source])
            .arg("-ldl"),
    );
    assert_eq!(built.code, Some(0), "{}", built.stderr);
    library
}

pub(super) fn build(dir: &Path, name: &str, source: &str, backend: &str) -> PathBuf {
    build_file(dir, &format!("{name}.osp"), source, backend)
}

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

pub(super) fn run(
    program: &Path,
    library: &Path,
    arguments: &[String],
    variables: &[(&str, String)],
    input: &Path,
) -> Out {
    let given = std::fs::File::open(input);
    assert!(given.is_ok(), "{}: {given:?}", input.display());
    let mut command = Command::new(program);
    let _ = command
        .stdin(given.map_or_else(|_| Stdio::null(), Stdio::from))
        .args(arguments)
        .env("LD_PRELOAD", library)
        .env("TMPDIR", "/osprey-refused-scratch/")
        .envs(variables.iter().map(|(name, value)| (name, value)));
    finish(&mut command)
}

/// [MEM-REFUSED-STOP] Status 71 and one exact line, for a real request.
fn stops_cleanly(out: &Out) {
    assert_eq!(out.code, Some(STOPPED), "{}", out.stderr);
    let told = refusal(&out.stderr);
    assert!(
        told.is_some_and(|(operation, bytes)| !operation.is_empty() && bytes > 0),
        "{}",
        out.stderr
    );
}

/// The operation and the bytes of the one line a stopped run may write, or
/// nothing when it wrote anything else.
pub(super) fn refusal(stderr: &str) -> Option<(&str, u64)> {
    let line = stderr.strip_suffix('\n')?;
    let (operation, bytes) = line
        .strip_prefix("osprey: allocation refused: ")?
        .rsplit_once(" request_bytes=")?;
    Some((operation, bytes.parse().ok()?))
}

/// Refuse each block of a run in turn, alone and with every later one. A run is
/// whole or it stops with its status and message after a part of its output;
/// it never ends by a signal, and some refusals reach every backend's heap.
fn sweep(name: &str, source: &str, whole: &str) {
    let dir = temp_dir(name);
    let library = refuser(&dir);
    for backend in BACKENDS {
        let program = build(&dir, name, source, backend);
        let counted = run(
            &program,
            &library,
            &[],
            &[("REFUSE_COUNT", "1".to_owned())],
            Path::new(NOTHING),
        );
        assert_eq!(counted.stdout, whole, "{backend}");
        let blocks: usize = counted.stderr.trim().parse().unwrap_or(0);
        assert!(
            blocks > 0,
            "{backend}: no block count in {}",
            counted.stderr
        );
        for mode in ["REFUSE_AT", "REFUSE_FROM"] {
            let stopped = (1..=blocks)
                .map(|nth| {
                    run(
                        &program,
                        &library,
                        &[],
                        &[(mode, nth.to_string())],
                        Path::new(NOTHING),
                    )
                })
                .filter(|out| out.code != Some(0) || out.stdout != whole)
                .inspect(|out| {
                    stops_cleanly(out);
                    assert!(whole.starts_with(&out.stdout), "{backend}: {}", out.stdout);
                })
                .count();
            // The collector asks again, for less, when one page is refused.
            assert!(
                stopped > 0 || (backend == "gc" && mode == "REFUSE_AT"),
                "{backend} {mode}: none of {blocks} refusals reached the program"
            );
        }
    }
}

/// `source` run with every `LONG_TEXT` block refused, one size at a time. Each
/// run is whole or stops with nothing printed, and at least one was refused.
fn refuse_long_text(name: &str, source: &str, whole: &str, variable: (&str, &str)) {
    let dir = temp_dir(name);
    let library = refuser(&dir);
    for backend in BACKENDS {
        let program = build(&dir, name, source, backend);
        let given = (variable.0, variable.1.to_owned());
        let untouched = run(
            &program,
            &library,
            &[],
            std::slice::from_ref(&given),
            Path::new(NOTHING),
        );
        assert_eq!(untouched.stdout.trim_end(), whole, "{backend}");
        let refused = LONG_TEXT_BLOCKS
            .map(|size| {
                run(
                    &program,
                    &library,
                    &[],
                    &[given.clone(), ("REFUSE_SIZE", size.to_string())],
                    Path::new(NOTHING),
                )
            })
            .filter(|out| out.stdout.trim_end() != whole)
            .inspect(|out| {
                stops_cleanly(out);
                assert_eq!(out.stdout, "", "{backend} {name}");
            })
            .count();
        assert!(
            refused > 0,
            "{backend} {name}: no refusal reached the program"
        );
    }
}

/// Records, unions, lists, sorts, closures and every way of making a text: the
/// run is whole or it stops with its status and message, whichever block is
/// refused, and it never ends by a signal. #947
#[test]
fn a_refused_block_never_crashes_a_compiled_program() {
    const SOURCE: &str = r#"
type Chain = Stop | Link { value: int, next: Chain }
fn grow(n: int, tail: Chain) -> Chain = match n == 0 {
    true => tail
    false => grow(wrapSub(n, 1), Link { value: n, next: tail })
}
fn first(c: Chain) -> int = match c {
    Stop => 0
    Link { value, next } => value
}
fn triple(n: int) = [n, n, n, n, n, n, n, n, n, n, n, n, n, n, n, n, n, n, n, n]
fn adder(n: int) = fn(m: int) => wrapAdd(n, m)
fn texts(s: string) = "${toUpperCase(s)}|${toLowerCase(s)}|${trim(s)}|${reverse(s)}|${take(s, 2)}|${drop(s, 2)}"
fn main() = {
    let add = adder(3)
    print("chain ${toString(first(grow(5, Stop)))} list ${toString(listLength(triple(7)))}")
    print("closure ${toString(add(4))} float ${toString(2.5)} ${toString([1, 2])}")
    print(texts(" Ab c "))
    print("${join(words("x y z"), "-")} ${toString(listLength(lines("p\nq")))}")
    print("sorted ${toString(listSort([3, 1, 2]))}")
}
"#;
    const WHOLE: &str = "chain 1 list 20\nclosure 7 float 2.5 [1, 2]\n AB C | ab c |Ab c| c bA | A|b c \nx-y-z 2\nsorted [1, 2, 3]\n";
    sweep("refused_sweep", SOURCE, WHOLE);
}

/// The system's own limit gives the same answer as a refusing `malloc`. #947
#[test]
fn a_program_past_the_system_limit_stops_with_its_status() {
    const SOURCE: &str = r#"
type Chain = Stop | Link { value: int, next: Chain }
fn grow(n: int, tail: Chain) -> Chain = match n == 0 {
    true => tail
    false => grow(wrapSub(n, 1), Link { value: n, next: tail })
}
fn first(c: Chain) -> int = match c {
    Stop => 0
    Link { value, next } => value
}
fn main() = print("first ${toString(first(grow(5000000, Stop)))}")
"#;
    let dir = temp_dir("refused_limit");
    for backend in BACKENDS {
        let program = build(&dir, "limit", SOURCE, backend);
        let out = finish(
            Command::new("sh")
                .args(["-c", "ulimit -v 160000; exec \"$0\""])
                .arg(&program),
        );
        stops_cleanly(&out);
        assert_eq!(out.stdout, "", "{backend}");
    }
}

/// `osName`, `tempDir`, `args` and `input` have no failure to report, so a
/// refused answer ends the run instead of reaching the program as null. #952
#[test]
fn a_builtin_without_a_failure_stops_when_its_text_is_refused() {
    let source = "fn main() = {\n    print(\"[${osName()}]\")\n    print(\"[${tempDir()}]\")\n    print(\"[${toString(listLength(args()))}]\")\n}\n";
    sweep(
        "refused_host",
        source,
        "[linux]\n[/osprey-refused-scratch]\n[0]\n",
    );
}

/// A key that is there is never reported as missing: a refused copy stops the
/// run. Each real failure has its own reason. #950
#[test]
fn json_get_tells_a_missing_key_from_missing_memory() {
    let source = format!(
        r#"fn show(doc: int, key: string) -> string = match jsonGet(doc, key) {{
    Success {{ value }} => "value of ${{byteLength(value)}}"
    Error {{ message }} => message
}}
fn main() = match jsonParse("{{\"k\":\"{}\",\"o\":[1]}}") {{
    Error {{ message }} => print("parse ${{message}}")
    Success {{ value }} => print("${{show(value, "k")}}; ${{show(value, "zz")}}; ${{show(value, "o")}}; ${{show(99, "k")}}")
}}
"#,
        "h".repeat(LONG_TEXT)
    );
    let whole = format!(
        "value of {LONG_TEXT}; jsonGet: zz: no such key in the document; \
         jsonGet: o: the value is an object or an array; jsonGet: k: invalid document handle"
    );
    refuse_long_text("refused_json_get", &source, &whole, ("OSP_UNUSED", ""));
}

/// `jsonEncode` names the memory, never the text it could not copy. #950
#[test]
fn json_encode_does_not_blame_the_text_for_missing_memory() {
    let dir = temp_dir("refused_encode");
    let library = refuser(&dir);
    let source = "fn main() = match jsonEncode(JsonString(\"plain\")) {\n    Success { value } => print(value)\n    Error { message } => print(message)\n}\n";
    // Ownership refuses the Json codec at compile time.
    for backend in ["gc", "arc"] {
        let program = build(&dir, "encode", source, backend);
        let mut told = 0;
        for at in 1..=60 {
            let out = run(
                &program,
                &library,
                &[],
                &[("REFUSE_AT", at.to_string())],
                Path::new(NOTHING),
            );
            match (out.code, out.stdout.trim_end()) {
                (Some(0), "\"plain\"") => {}
                (Some(0), text) => {
                    assert!(
                        text.ends_with("out of memory"),
                        "{backend} block {at}: {text}"
                    );
                    told += 1;
                }
                _ => stops_cleanly(&out),
            }
        }
        assert!(told > 0, "{backend}: no refusal reached jsonEncode");
    }
}

/// A variable that is set is never reported as unset, nor an index inside a text
/// as outside it. #950
#[test]
fn a_refused_copy_is_never_another_failure() {
    let source = r#"fn show(name: string) -> string = match env(name) {
    Success { value } => match substring(value, 0, 5003) {
        Success { value } => match replace(value, "w", "x") {
            Success { value } => "value of ${byteLength(value)}"
            Error { message } => message
        }
        Error { message } => message
    }
    Error { message } => message
}
fn main() = print("${show("OSP_LONG")}; ${show("OSP_UNSET")}")
"#;
    let long = "v".repeat(LONG_TEXT);
    let whole = "value of 5003; env: variable is not set";
    refuse_long_text("refused_env", source, whole, ("OSP_LONG", &long));
}
