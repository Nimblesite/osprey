//! Focused ownership regressions for generic values under ARC.

#[path = "common/launcher.rs"]
mod launcher;
use launcher::osprey as launcher;

use std::io;
use std::path::PathBuf;
use std::process::Output;

#[path = "common/effect_execution.rs"]
mod effect_execution;

/// Asserts `output` succeeded and printed exactly `expected`.
fn assert_stdout(output: &Output, expected: &str, context: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{context}: {stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert_eq!(stdout, expected, "{context} stdout");
}

/// Asserts `output` exited with no live owners left, when `memory` is ARC.
fn assert_clean_arc(memory: &str, output: &Output) {
    if memory == "arc" {
        effect_execution::runtime_output::assert_clean(
            &String::from_utf8_lossy(&output.stderr),
            memory,
        );
    }
}

const STATIC_FINALIZERS: &str = r#"
static effect Config { number: fn() -> int }
effect Log { note: fn(string) -> Unit }
fn recording(work) = {
    mut trace = ""
    handle Log { note text => { trace = "${trace}${text}" } }
    let answer = work()
    "${answer}|${trace}"
}
fn exercise() = {
    let policy = handler static Config {
        number => 7
        return value => { perform Log.note("R")
wrapAdd(value, 1) }
        finally => perform Log.note("F")
    }
    let first = policy(fn() => { perform Log.note("B")
perform Config.number() })
    let second = policy(fn() => { perform Log.note("C")
99 })
    let plain = { handle static Config { number => 5
finally => perform Log.note("F") }
perform Log.note("D")
perform Config.number() }
    "${first}|${second}|${plain}"
}
fn main() = print(recording(exercise))
"#;

const ABANDONED_OWNERS: &str = r#"
effect Stop { control halt: fn(string) -> int }
type Payload = { items: List<string> }

fn abandoned(outer) = {
    let owned = mapList([1, 2, 3], fn(n) => "item:${n}")
    let original = Payload { items: outer }
    let owner = match listLength(owned) == 3 { true => Payload { items: owned } false => original }
    let capture = fn() => join(owner.items, ",")
    let message = "${capture()}:${listLength(outer)}"
    let answer = perform Stop.halt(message)
    print("unreachable:${capture()}:${message}")
    answer
}

let outer = mapList(["a", "b"], fn(s) => "${s}!")
let stopping = handler Stop {
    halt message => length(message)
    finally => print("finalized:${join(outer, ",")}")
}
let answer = stopping(fn() => abandoned(outer))
print("${answer}:${join(outer, ",")}")
"#;

const MIXED_MATCH_OWNERS: &str = r#"
type Node = Node { text: string }
fn choose(fresh, old) = match fresh {
    true => Node { text: "fresh:${42}" }
    false => old
}
fn nested(fresh, old) = match fresh { true => match fresh { true => old false => choose(true, old) } false => choose(false, old) }
fn wrappedChoice(fresh, old) = match fresh { true => Success { value: choose(true, Node { text: "unused" }) } false => old }
fn resultText(result) = match result { Success { value } => value.text Error { message: message } => message }
type Viewed = { text: string }
fn erasedChoice(fresh, old: any) = match fresh { true => Viewed { text: "fresh:${42}" } false => old }
fn erasedText(value: any) = match value { { text } => text _ => "unexpected erased shape" }
fn repeated(which, old) = match which { 0 => old 1 => old _ => Node { text: "fresh:${42}" } }
fn discard(old) = match repeated(1, old) { Node { text } => byteLength(text) }
fn repeatedLifetime(n) = {
    let base = Node { text: "base:${n}" }
    let size = discard(base)
    let replacement = Node { text: "replacement:${n}" }
    "${base.text}|${replacement.text}|${size}"
}
fn exercise() = {
    let old = Node { text: "outer:${7}" }
    let alias = old
    let first = nested(false, old)
    let second = choose(true, old)
    let wrapped = nested(true, old)
    let last = fold(range(0, 10000), old, fn(current, index) => choose(index % 2 == 0, current))
    let kept = Success { value: old }
    let boxed = Viewed { text: old.text }
    "${first.text}|${second.text}|${wrapped.text}|${last.text}|${alias.text}|${resultText(wrappedChoice(true, kept))}|${resultText(wrappedChoice(false, kept))}|${erasedText(erasedChoice(true, boxed))}|${erasedText(erasedChoice(false, boxed))}"
}
print("${exercise()}|${repeatedLifetime(7)}")
"#;

const ABANDONED_CONSTRUCTOR: &str = r#"
effect Stop { control halt: fn(int) -> int }
type Hold<T> = Holding { a: T, z: int }
fn make() = Holding { a: "owned:${42}", z: perform Stop.halt(7) }
let stopping = handler Stop { halt value => value }
let answer = stopping(fn() => match make() { Holding { a, z } => satAdd(length(a), z) })
print(answer)
"#;

/// Every generic-value ownership case keeps its exact output under GC and ARC.
#[test]
fn generic_ownership_cases_keep_their_values_under_gc_and_arc() {
    for (name, source, expected) in [
        ("static_finalizers", STATIC_FINALIZERS, "8|100|5|BRFCRFDF\n"),
        (
            "abandoned_owners",
            ABANDONED_OWNERS,
            "finalized:a!,b!\n22:a!,b!\n",
        ),
        (
            "mixed_match_owners",
            MIXED_MATCH_OWNERS,
            "outer:7|fresh:42|outer:7|fresh:42|outer:7|fresh:42|outer:7|fresh:42|outer:7|base:7|replacement:7|6\n",
        ),
        ("abandoned_constructor", ABANDONED_CONSTRUCTOR, "7\n"),
    ] {
        effect_execution::assert_flavored_output(name, "osp", source, expected);
    }
}

/// [GC-ARC-PERCEUS] A `Result` carrying a manifest record whose `Maybe`
/// publication holds a `Names::Key` read from a shipped `osprey.toml`.
/// The `Maybe::Present` payload is a generic variant slot: codegen boxes the
/// publication pointer into an `i64` field and leaves that raw block unmarked,
/// so the publication owner is released while the box still holds its address.
/// GC is the clean control; ARC prints the freed metadata instead of the key.
const PORT_IDENTITY_PROJECT: &str = r#"[project]
name = "port-identities"
source_roots = ["src"]
entry = "src/main.osp"
"#;

const PORT_IDENTITIES_EXPECTED: &str = "@osprey/flash-attn\n@osprey/rouge-score\n";

const PORT_IDENTITY_SOURCES: [(&str, &str); 5] = [
    (
        "names.osp",
        r#"namespace probe;
module Names {
    export type Key = { scope: string, name: string }

    fn split(body) = match indexOf(body, "/") {
        Success { value } => Success { value: Key { scope: take(body, value), name: drop(body, satAdd(value, 1)) } }
        Error { message: _ } => Error { message: "name.missing-slash" }
    }

    export fn parse(text) = match startsWith(text, "@") {
        false => Error { message: "name.missing-at" }
        true => split(drop(text, 1))
    }

    export fn display(key) = "@${key.scope}/${key.name}"
}
"#,
    ),
    (
        "maybe.osp",
        r"namespace probe;
module Maybe {
    export type Maybe<T> = Present { value: T } | Absent

    export fn some(value) = Present { value: value }

    export fn fold(maybe, absent, present) = match maybe {
        Present { value } => present(value)
        Absent => absent
    }
}
",
    ),
    (
        "model.osp",
        r"namespace probe;
import probe::Names
import probe::Maybe
module Model {
    export type Publication = { package: Names::Key }
    export type Manifest = { publication: Maybe::Maybe<Publication> }
}
",
    ),
    (
        "manifest.osp",
        r#"namespace probe;
import probe::Names
import probe::Maybe
import probe::Model
module Manifest {
    export type Problem = { code: string }
    export type Verdict = Accepted { manifest: Model::Manifest } | Rejected { problem: Problem }

    fn after(text, marker) = match indexOf(text, marker) {
        Success { value } => Success { value: drop(text, satAdd(value, byteLength(marker))) }
        Error { message: _ } => Error { message: "manifest.package.missing" }
    }

    fn quoted(text) = match indexOf(text, "\"") {
        Success { value } => take(text, value)
        Error { message: _ } => text
    }

    fn withKey(text) = match Names::parse(quoted(text)) {
        Success { value } => Accepted { manifest: Model::Manifest { publication: Maybe::some(Model::Publication { package: value }) } }
        Error { message: message } => Rejected { problem: Problem { code: message } }
    }

    export fn parse(text) = match after(text, "[package]\nname = \"") {
        Success { value } => withKey(value)
        Error { message: message } => Rejected { problem: Problem { code: message } }
    }

    export fn accepted(verdict) = match verdict {
        Accepted { manifest } => Success { value: manifest }
        Rejected { problem } => Error { message: problem.code }
    }
}
"#,
    ),
    (
        "main.osp",
        r#"namespace probe;
import probe::Manifest
import probe::Model
import probe::Names
import probe::Maybe

fn publicationKey(m) = Maybe::fold(m.publication, "none", fn(p) => Names::display(p.package))

fn identityOf(text) = match Manifest::accepted(Manifest::parse(text)) {
    Success { value } => publicationKey(value)
    Error { message: message } => message
}

fn main() = {
    print(identityOf(readFile("src/osprey/packages/flash_attn/osprey.toml") ?: ""))
    print(identityOf(readFile("src/osprey/packages/rouge_score/osprey.toml") ?: ""))
}
"#,
    ),
];

/// A project directory removed when the test ends, pass or fail.
struct TempProject(PathBuf);

impl Drop for TempProject {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// A throwaway project directory named for `name` and this process.
fn temp_project(name: &str) -> TempProject {
    TempProject(std::env::temp_dir().join(format!("osprey_{name}_{}", std::process::id())))
}

fn port_identity_project() -> io::Result<TempProject> {
    let root = temp_project("port_identities");
    std::fs::create_dir_all(root.0.join("src"))?;
    std::fs::write(root.0.join("osprey.toml"), PORT_IDENTITY_PROJECT)?;
    for (name, source) in PORT_IDENTITY_SOURCES {
        std::fs::write(root.0.join("src").join(name), source)?;
    }
    Ok(root)
}

#[test]
fn dynamically_read_port_manifests_keep_their_publication_keys_under_arc() -> io::Result<()> {
    let root = port_identity_project()?;
    for memory in ["gc", "arc"] {
        let mut command = launcher();
        let _ = command
            .arg(&root.0)
            .args(["--run", "--quiet", &format!("--memory={memory}")]);
        effect_execution::runtime_environment(&mut command, memory);
        let output = command.output()?;
        let context =
            format!("{memory} released a Maybe publication payload before Names::display read it");
        assert_stdout(&output, PORT_IDENTITIES_EXPECTED, &context);
        assert_clean_arc(memory, &output);
    }
    Ok(())
}

#[test]
fn generic_effect_result_promotion_retains_adapted_wrapper_under_arc() -> io::Result<()> {
    let source = r"
effect Source<T> {
    take: fn() -> Result<T, string>
}

fn checked() !Source<int> = perform Source.take()

let observed = {
    handle Source {
        take => 40 + 2
    }
    checked()
}

print(toString(observed))
";

    let output = effect_execution::execute("generic_effect_result", "osp", source, "arc")?;

    assert_stdout(&output, "Success(42)\n", "arc generic effect result");
    assert_clean_arc("arc", &output);
    Ok(())
}

const VIEW_AND_RODATA_SAFETY: &str = r#"
fn readCurried(xs: List<int>) -> fn(int) -> int = fn(n: int) => wrapAdd(listLength(xs), n)
fn captureTail(xs: List<int>) -> fn(int) -> int = match xs {
    [] => fn(n: int) => n
    [_, ...rest] => readCurried(rest)
}
fn staticText() -> string = "hi"
fn viaParam(staticText: fn() -> string) -> string = staticText()
fn pairLen(xs: List<int>, acc: int) -> int = match xs {
    [] => acc
    [h, ...rest] => pairLen(rest, wrapAdd(wrapAdd(acc, h), listLength(xs)))
}
fn stopAt(xs: List<int>, k: int) -> int = match xs {
    [] => 0
    [_, ...rest] => match k == 0 {
        true => wrapAdd(wrapMul(listLength(xs), 100), listLength(rest))
        false => stopAt(rest, wrapSub(k, 1))
    }
}
fn twoWay(xs: List<int>, step: bool, acc: int) -> int = match xs {
    [] => acc
    [h, ...rest] => match step {
        true => twoWay(rest, false, wrapAdd(acc, h))
        false => twoWay(xs, true, wrapAdd(acc, 100))
    }
}
fn leakViaParamName(xs: List<int>, y: int) -> List<int> = match xs {
    y => y
}
fn callerLeak(xs: List<int>) -> List<int> = match xs {
    [] => []
    [_, ...rest] => leakViaParamName(rest, 0)
}
fn main() = {
    let f = captureTail([10, 20, 30, 40])
    let s = viaParam(fn() => "dyn:${42}")
    let leaked = callerLeak([7, 8, 9])
    let head = match leaked { [] => 0  [h, ..._] => h }
    print("${f(5)}|${s}|${pairLen([10, 20, 30, 40], 0)}|${stopAt([1, 2, 3, 4], 2)}|${twoWay([1, 2, 3], true, 0)}|${head}:${listLength(leaked)}")
}
"#;

#[test]
fn partial_app_views_shadowed_rodata_and_aliasing_tco_are_memory_safe() -> io::Result<()> {
    for memory in ["gc", "arc"] {
        let output =
            effect_execution::execute("view_rodata_safety", "osp", VIEW_AND_RODATA_SAFETY, memory)?;
        assert_stdout(&output, "8|dyn:42|110|201|206|8:2\n", memory);
        assert_clean_arc(memory, &output);
    }
    Ok(())
}
