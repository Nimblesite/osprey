use super::{assert_accepted, assert_rejected_with};
use crate::testutil::{accepts, rejects_with};
use osprey_syntax::Flavor;
use std::fmt::Write as _;

// ---------- GPU kernel purity [GPU-KERNEL-PURE], [STAGE-GPU-LEGAL] ----------
// (docs/specs/runtime/0034-GPUComputation.md, docs/specs/language/0017-AlgebraicEffects.md)
//
// Staging generalised the rule from "empty row" to "empty DYNAMIC row", so the
// rejection names what is left to answer at the boundary rather than calling
// the kernel impure: a kernel MAY perform a static effect and still be legal.
// The fail-closed message for an unprovable callback is unchanged
// ([STAGE-GPU-DIAG]).
//
// Fallible GPU producers return `Result` ([FAILURE-EXPLICIT]), so each fixture
// uploads its sources through a `match`: the success payload is the buffer the
// combinator consumes, and every `Error` is reported rather than replaced by a
// placeholder buffer.

#[test]
fn gpu_kernels_must_be_pure_even_under_a_matching_handler() {
    // A handler makes an effect dischargeable on the host; a kernel body still
    // cannot leave the device to reach it, so the map kernel is rejected.
    let steps = [
        ("buffer", "toGpu([1, 2])"),
        ("mapped", "gpuMap(buffer, loud)"),
    ];
    assert_rejected_with(
        &logging_program(
            "fn loud(x) = { perform Log.write(\"saw\")\nx }",
            &steps,
            "print(gpuLength(mapped))",
        ),
        &[DYNAMIC_KERNEL_ERROR],
    );
    assert_rejected_with(
        &logging_program(
            "extern fn wait_foreign(x: int) -> int\nfn loud(x) = wait_foreign(x)",
            &steps,
            "print(gpuLength(mapped))",
        ),
        &["cannot prove that this GPU kernel terminates"],
    );
}

#[test]
fn gpu_fold_combine_kernels_are_purity_checked_too() {
    let steps = [
        ("buffer", "toGpu([1, 2])"),
        ("folded", "gpuFold(buffer, 0, noisyAdd)"),
    ];
    assert_rejected_with(
        &logging_program(
            "fn noisyAdd(acc, x) = { perform Log.write(\"step\")\nwrapAdd(acc, x) }",
            &steps,
            "print(folded)",
        ),
        &[DYNAMIC_KERNEL_ERROR],
    );
}

#[test]
fn unprovable_gpu_kernels_fail_closed() {
    // A kernel received as a bare function parameter has unknown effects at
    // the combinator call site: rejected rather than assumed pure.
    let steps = [("buffer", "toGpu([1])"), ("mapped", "gpuMap(buffer, f)")];
    assert_rejected_with(
        &format!(
            "effect Noise {{ blip: fn() -> Unit }}\nfn runIt(f) = {{\n{}\n}}\nfn main() = runIt(|x| => x)\n",
            gpu_chain(Flavor::Default, &steps, "print(gpuLength(mapped))", 0),
        ),
        &["cannot prove GPU kernel pure"],
    );
}

#[test]
fn pure_gpu_kernels_are_accepted_beside_declared_effects() {
    let steps = [
        ("buffer", "toGpu([1, 2])"),
        ("mapped", "gpuMap(buffer, square)"),
        ("folded", "gpuFold(mapped, 0, |a, x| => wrapAdd(a, x))"),
    ];
    assert_accepted(&logging_program(
        "fn square(x) = wrapMul(x, x)",
        &steps,
        "perform Log.write(\"host ${folded}\")",
    ));
}

/// A Default program whose `Log` handler makes host discharge available around
/// the upload chain, so a kernel's own dynamic effects are the only thing left
/// to diagnose at the combinator.
fn logging_program(kernel: &str, steps: &[(&str, &str)], tail: &str) -> String {
    format!(
        "effect Log {{ write: fn(string) -> Unit }}\n{kernel}\nfn main() = {{\nhandle Log {{\nwrite m => print(m)\n}}\nhandle GpuBackend {{\nfail fault => print(fault)\n}}\n{}\n}}\n",
        gpu_chain(Flavor::Default, steps, tail, 0),
    )
}

const DYNAMIC_KERNEL_ERROR: &str =
    "This `kernel` body performs Log.write, which can only happen at run time, not inside a kernel. Move that work outside the kernel.";

/// A GPU combinator under test: the source list each buffer is uploaded from
/// (bound as `b0`, `b1`, …) and the per-flavor call consuming those buffers.
type Combinator = (
    &'static [&'static str],
    &'static str,
    &'static str,
    &'static str,
);

fn kernel_call(row: &Combinator, flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => {
            crate::testutil::no_typescript_fixture()
        }
        Flavor::Default => row.1,
        Flavor::Ml => row.2,
        Flavor::Python => row.3,
    }
}

/// [STAGE-GPU-LEGAL] Host discharge cannot legalize a dynamic kernel read.
#[test]
fn every_gpu_combinator_checks_transitive_effects_in_all_flavors() {
    for combinator in &COMBINATORS {
        for flavor in [Flavor::Default, Flavor::Ml, Flavor::Python] {
            rejects_with(
                flavor,
                transitive_kernel(flavor, combinator, true),
                DYNAMIC_KERNEL_ERROR,
            );
            accepts(flavor, transitive_kernel(flavor, combinator, false));
        }
    }
}

fn transitive_kernel(flavor: Flavor, combinator: &Combinator, dynamic: bool) -> String {
    let body = kernel_leaf(flavor, dynamic);
    // Python nests the chain inside both handlers' `with` suites.
    let indent = match flavor {
        Flavor::Python => 12,
        _ => 4,
    };
    let chain = sources_chain(
        flavor,
        combinator.0,
        kernel_call(combinator, flavor),
        unit_tail(flavor),
        indent,
    );
    match flavor {
        Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => crate::testutil::no_typescript_fixture(),
        Flavor::Default => {
            format!(
                "effect Log {{ write: fn(string) -> Unit }}\nfn third(x) = {body}\nfn second(x) = third(x)\nfn first(x) = second(x)\nfn main() = {{\n handle Log {{ write m => print(m) }}\n handle GpuBackend {{ fail fault => print(fault) }}\n {chain}\n perform Log.write(\"host\")\n}}"
            )
        }
        Flavor::Ml => {
            format!(
                "effect Log\n    write : string => Unit\nthird x = {body}\nsecond x = third x\nfirst x = second x\nmain () =\n    handle Log\n        write m => print m\n    handle GpuBackend\n        fail fault => print fault\n{chain}    perform Log.write \"host\"\n"
            )
        }
        Flavor::Python => format!(
            "@effect\nclass Log:\n    def write(message: str) -> None: ...\n@handler(Log)\nclass Logging:\n    def write(message):\n        print(message)\n@handler(GpuBackend)\nclass HandleGpu:\n    def fail(fault):\n        print(fault)\ndef third(x):\n    {body}\ndef second(x):\n    return third(x)\ndef first(x):\n    return second(x)\ndef main():\n    with Logging:\n        with HandleGpu:\n{chain}            perform(Log.write(\"host\"))\n"
        ),
    }
}

fn kernel_leaf(flavor: Flavor, dynamic: bool) -> &'static str {
    match (flavor, dynamic) {
        (Flavor::TypeScript | Flavor::Dart | Flavor::Clojure, _) => {
            crate::testutil::no_typescript_fixture()
        }
        (Flavor::Default | Flavor::Ml, false) => "x",
        (Flavor::Python, false) => "return x",
        (Flavor::Default, true) => "{ perform Log.write(\"saw\")\n x }",
        (Flavor::Ml, true) => "\n    perform Log.write \"saw\"\n    x",
        (Flavor::Python, true) => "perform(Log.write(\"saw\"))\n    return x",
    }
}

const COMBINATORS: [Combinator; 5] = [
    (
        &["[1]"],
        "gpuMap(b0, fn(x) => first(x))",
        "gpuMap b0 (\\x => first x)",
        "gpuMap(b0, lambda x: first(x))",
    ),
    (
        &["[1]"],
        "gpuFilter(b0, fn(x) => first(x) > 0)",
        "gpuFilter b0 (\\x => first x > 0)",
        "gpuFilter(b0, lambda x: first(x) > 0)",
    ),
    (
        &["[1]", "[2]"],
        "gpuZipWith(b0, b1, fn(x, y) => wrapAdd(first(x), y))",
        "gpuZipWith (b0, b1, \\(x, y) => wrapAdd (first x) y)",
        "gpuZipWith(b0, b1, lambda x, y: wrapAdd(first(x), y))",
    ),
    (
        &["[1]"],
        "gpuFold(b0, 0, fn(x, y) => wrapAdd(first(x), y))",
        "gpuFold (b0, 0, \\(x, y) => wrapAdd (first x) y)",
        "gpuFold(b0, 0, lambda x, y: wrapAdd(first(x), y))",
    ),
    (
        &["[1]"],
        "gpuScan(b0, 0, fn(x, y) => wrapAdd(first(x), y))",
        "gpuScan (b0, 0, \\(x, y) => wrapAdd (first x) y)",
        "gpuScan(b0, 0, lambda x, y: wrapAdd(first(x), y))",
    ),
];

/// [STAGE-GPU-DIAG] Unknown callbacks fail closed for every combinator.
#[test]
fn every_gpu_combinator_rejects_unprovable_callbacks_in_both_flavors() {
    for combinator in &UNKNOWN_CALLBACKS {
        for flavor in [Flavor::Default, Flavor::Ml, Flavor::Python] {
            rejects_with(
                flavor,
                unknown_callback_program(flavor, combinator),
                "cannot prove GPU kernel pure",
            );
        }
    }
}

fn unknown_callback_program(flavor: Flavor, combinator: &Combinator) -> String {
    let chain = sources_chain(
        flavor,
        combinator.0,
        kernel_call(combinator, flavor),
        unit_tail(flavor),
        4,
    );
    match flavor {
        Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => {
            crate::testutil::no_typescript_fixture()
        }
        Flavor::Default => format!("fn run(f) = {{\n{chain}}}\n"),
        Flavor::Ml => format!("run f =\n{chain}"),
        Flavor::Python => format!("def run(f):\n{chain}    return 0\n"),
    }
}

const UNKNOWN_CALLBACKS: [Combinator; 5] = [
    (&["[1]"], "gpuMap(b0, f)", "gpuMap b0 f", "gpuMap(b0, f)"),
    (
        &["[1]"],
        "gpuFilter(b0, f)",
        "gpuFilter b0 f",
        "gpuFilter(b0, f)",
    ),
    (
        &["[1]", "[2]"],
        "gpuZipWith(b0, b1, f)",
        "gpuZipWith (b0, b1, f)",
        "gpuZipWith(b0, b1, f)",
    ),
    (
        &["[1]"],
        "gpuFold(b0, 0, f)",
        "gpuFold (b0, 0, f)",
        "gpuFold(b0, 0, f)",
    ),
    (
        &["[1]"],
        "gpuScan(b0, 0, f)",
        "gpuScan (b0, 0, f)",
        "gpuScan(b0, 0, f)",
    ),
];

/// [ERR-MODEL-GAPS-GPU] / [GPU-KERNEL-FAILURE] Builtin kernels have their `Arith`
/// row handled by the combinator (returning `Result<_, ArithFault>`) and require `GpuBackend.fail`.
#[test]
fn scalar_builtin_kernels_handle_arith_and_require_gpu_backend() {
    for (flavor, sources, call) in [
        (Flavor::Default, &["[-1]"][..], "gpuMap(b0, abs)"),
        (Flavor::Ml, &["[-1]"][..], "gpuMap b0 abs"),
        (
            Flavor::Default,
            &["[1]", "[0]"][..],
            "gpuZipWith(b0, b1, intDiv)",
        ),
        (
            Flavor::Ml,
            &["[1]", "[0]"][..],
            "gpuZipWith (b0, b1, intDiv)",
        ),
    ] {
        let unhandled = scalar_kernel_program(flavor, sources, call, false);
        rejects_with(
            flavor,
            &unhandled,
            "Nothing handles `GpuBackend.fail` at program entry",
        );
        accepts(flavor, scalar_kernel_program(flavor, sources, call, true));
    }
}

fn scalar_kernel_program(
    flavor: Flavor,
    sources: &[&str],
    call: &str,
    handle_backend: bool,
) -> String {
    let chain = sources_chain(flavor, sources, call, unit_tail(flavor), 4);
    match (flavor, handle_backend) {
        (Flavor::TypeScript | Flavor::Dart | Flavor::Clojure, _) => {
            crate::testutil::no_typescript_fixture()
        }
        (Flavor::Default, false) => format!("fn main() = {{\n{chain}}}\n"),
        (Flavor::Default, true) => format!(
            "fn main() = {{\n    handle GpuBackend {{ fail fault => print(fault) }}\n{chain}}}\n"
        ),
        (Flavor::Ml, false) => format!("main () =\n{chain}"),
        (Flavor::Ml, true) => {
            format!("main () =\n    handle GpuBackend\n        fail fault => print fault\n{chain}")
        }
        (Flavor::Python, _) => format!("def main():\n{chain}"),
    }
}

/// [ERR-MODEL-GAPS-GPU] / [GPU-KERNEL-FAILURE] Combinators handle kernel `Arith`,
/// require `GpuBackend.fail`, keep outer operand `Arith`, and obey `[ERR-FIBER]`.
#[test]
fn every_gpu_combinator_handles_kernel_arith_and_requires_gpu_backend() {
    for combinator in &ARITHMETIC_KERNELS {
        for flavor in [Flavor::Default, Flavor::Ml, Flavor::Python] {
            rejects_with(
                flavor,
                arithmetic_program(flavor, combinator, false, ""),
                "Nothing handles `GpuBackend.fail` at program entry",
            );
            accepts(flavor, arithmetic_program(flavor, combinator, true, "0"));
            rejects_with(
                flavor,
                arithmetic_program(flavor, combinator, true, "bump(1)"),
                "Arith.overflow",
            );
        }
    }
    assert_rejected_with(
        "fn main() = {\n    handle GpuBackend { fail fault => print(fault) }\n    let f = spawn match toGpu([1]) { Success { value: b } => match gpuMap(b, fn(x) => x + 1) { Success { value: _ } => 0 Error { message: _ } => 1 } Error { message: _ } => 2 }\n    print(await f)\n}\n",
        &["GpuBackend.fail"],
    );
}

fn arithmetic_program(
    flavor: Flavor,
    combinator: &Combinator,
    wrapped: bool,
    after: &str,
) -> String {
    let indent = match (flavor, wrapped) {
        (Flavor::Python, true) => 8,
        _ => 4,
    };
    let chain = sources_chain(
        flavor,
        combinator.0,
        kernel_call(combinator, flavor),
        unit_tail(flavor),
        indent,
    );
    match (flavor, wrapped) {
        (Flavor::TypeScript | Flavor::Dart | Flavor::Clojure, _) => crate::testutil::no_typescript_fixture(),
        (Flavor::Default, false) => format!("fn main() = {{\n{chain}}}\n"),
        (Flavor::Default, true) => format!(
            "fn bump(n) = n + 1\nfn main() = {{\n    handle GpuBackend {{ fail fault => print(fault) }}\n{chain}    let _ = {after}\n}}\n"
        ),
        (Flavor::Ml, false) => format!("main () =\n{chain}"),
        (Flavor::Ml, true) => format!(
            "bump n = n + 1\nmain () =\n    handle GpuBackend\n        fail fault => print fault\n{chain}    _ = {after}\n"
        ),
        (Flavor::Python, false) => format!("def main():\n{chain}"),
        (Flavor::Python, true) => format!(
            "@handler(GpuBackend)\nclass HandleGpu:\n    def fail(fault):\n        print(fault)\ndef bump(n):\n    return n + 1\ndef main():\n    with HandleGpu:\n{chain}        _ = {after}\n"
        ),
    }
}

const ARITHMETIC_KERNELS: [Combinator; 5] = [
    (
        &["[1]"],
        "gpuMap(b0, fn(x) => x + 1)",
        "gpuMap b0 (\\x => x + 1)",
        "gpuMap(b0, lambda x: x + 1)",
    ),
    (
        &["[1]"],
        "gpuFilter(b0, fn(x) => x + 1 > 0)",
        "gpuFilter b0 (\\x => x + 1 > 0)",
        "gpuFilter(b0, lambda x: x + 1 > 0)",
    ),
    (
        &["[1]"],
        "gpuFold(b0, 0, fn(x, y) => x + y)",
        "gpuFold (b0, 0, \\(x, y) => x + y)",
        "gpuFold(b0, 0, lambda x, y: x + y)",
    ),
    (
        &["[1]"],
        "gpuScan(b0, 0, fn(x, y) => x + y)",
        "gpuScan (b0, 0, \\(x, y) => x + y)",
        "gpuScan(b0, 0, lambda x, y: x + y)",
    ),
    (
        &["[1]", "[2]"],
        "gpuZipWith(b0, b1, fn(x, y) => x + y)",
        "gpuZipWith (b0, b1, \\(x, y) => x + y)",
        "gpuZipWith(b0, b1, lambda x, y: x + y)",
    ),
];

// ---------- Fixture builders [FAILURE-EXPLICIT] ----------

/// The fixtures here assert typing and effect rows, not output, so a chain ends
/// in a Unit statement instead of a fabricated value.
fn unit_tail(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => {
            crate::testutil::no_typescript_fixture()
        }
        Flavor::Default | Flavor::Python => "print(0)",
        Flavor::Ml => "print 0",
    }
}

/// Upload each source into `b0`, `b1`, … then run `call` on those buffers,
/// binding its payload to `mapped` and finishing with `tail`. Default and ML
/// spell a leading `let result = ` at the call site; Python assigns inside the
/// innermost success suite because its `match` is a statement.
fn sources_chain(
    flavor: Flavor,
    sources: &[&str],
    call: &str,
    tail: &str,
    indent: usize,
) -> String {
    let uploads = sources
        .iter()
        .enumerate()
        .map(|(index, source)| (format!("b{index}"), format!("toGpu({source})")))
        .chain([("mapped".to_string(), call.to_string())]);
    let steps: Vec<(String, String)> = uploads.collect();
    gpu_chain(flavor, &steps, tail, indent)
}

/// Nest one `match` per fallible step, binding each success payload to the
/// step's name and reporting every failure; `tail` runs after the last step.
fn gpu_chain<Name: AsRef<str>, Step: AsRef<str>>(
    flavor: Flavor,
    steps: &[(Name, Step)],
    tail: &str,
    indent: usize,
) -> String {
    match flavor {
        Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => {
            crate::testutil::no_typescript_fixture()
        }
        Flavor::Default => default_chain(steps, tail),
        Flavor::Ml => ml_chain(steps, tail, indent),
        Flavor::Python => python_chain(steps, tail, indent),
    }
}

/// Default is whitespace-insensitive, so one line per nesting level is enough.
fn default_chain<Name: AsRef<str>, Step: AsRef<str>>(steps: &[(Name, Step)], tail: &str) -> String {
    let mut opened = String::new();
    for (name, step) in steps {
        write!(
            opened,
            "match {} {{ Success {{ {} }} => {{ ",
            step.as_ref(),
            name.as_ref()
        )
        .unwrap_or_default();
    }
    let closed = " } Error { message: message } => print(message) }".repeat(steps.len());
    format!("{opened}{tail}{closed}")
}

/// ML nests each `match` in the previous level's success arm, one level of four
/// spaces per upload, so the reported failures close in reverse order.
fn ml_chain<Name: AsRef<str>, Step: AsRef<str>>(
    steps: &[(Name, Step)],
    tail: &str,
    indent: usize,
) -> String {
    let pad = |depth: usize| " ".repeat(indent + 4 * depth);
    let mut out = String::new();
    let mut arm = pad(0);
    for (index, (name, step)) in steps.iter().enumerate() {
        writeln!(out, "{arm}match {}", step.as_ref()).unwrap_or_default();
        arm = format!("{}Success {} => ", pad(index + 1), name.as_ref());
    }
    writeln!(out, "{arm}{tail}").unwrap_or_default();
    for depth in (1..=steps.len()).rev() {
        writeln!(out, "{}Error message => print message", pad(depth)).unwrap_or_default();
    }
    out
}

/// Python's `match` is a statement: each level contributes a `match`/`case`
/// pair, the payload is assigned in the innermost suite, and two lines per
/// level close the reported failures.
fn python_chain<Name: AsRef<str>, Step: AsRef<str>>(
    steps: &[(Name, Step)],
    tail: &str,
    indent: usize,
) -> String {
    let pad = |depth: usize| " ".repeat(indent + 4 * depth);
    let mut out = String::new();
    for (index, (name, step)) in steps.iter().enumerate() {
        writeln!(out, "{}match {}:", pad(2 * index), step.as_ref()).unwrap_or_default();
        writeln!(
            out,
            "{}case Success(value={}):",
            pad(2 * index + 1),
            name.as_ref()
        )
        .unwrap_or_default();
    }
    writeln!(out, "{}{tail}", pad(2 * steps.len())).unwrap_or_default();
    for index in (0..steps.len()).rev() {
        writeln!(out, "{}case Error(message=message):", pad(2 * index + 1)).unwrap_or_default();
        writeln!(out, "{}print(message)", pad(2 * index + 2)).unwrap_or_default();
    }
    out
}
