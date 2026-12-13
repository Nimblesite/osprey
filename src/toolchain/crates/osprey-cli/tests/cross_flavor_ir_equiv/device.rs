//! Structural conformance for [GPU-BACKEND-DEVICE]: every extracted kernel
//! also has a device form, every launch site asks the device first, and a
//! kernel the device dialect cannot express declines by name — identically in
//! both flavors.

use super::debug::lambda_debug_ir;
use super::Flavor;

/// The program's device kernels, decoded from the module constant the launch
/// sites hand the runtime.
fn kernel_source(ir: &str) -> String {
    let Some(start) = ir.find("@osprey.gpu.kernels = private unnamed_addr constant") else {
        return String::new();
    };
    let body = ir.get(start..).unwrap_or_default();
    let Some(open) = body.find("c\"") else {
        return String::new();
    };
    let escaped = body.get(open + 2..).unwrap_or_default();
    let mut text = String::new();
    let mut chars = escaped.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => {
                let code: String = chars.by_ref().take(2).collect();
                if let Ok(byte) = u8::from_str_radix(&code, 16) {
                    text.push(char::from(byte));
                }
            }
            other => text.push(other),
        }
    }
    text.trim_end_matches('\0').to_string()
}

fn count(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

/// The reasons every declined launch site hands `osprey_gpu_declined`.
fn declined_reasons(ir: &str) -> Vec<String> {
    let mut reasons = Vec::new();
    for line in ir.lines() {
        let Some(rest) = line.split("@.str.").nth(1) else {
            continue;
        };
        if !line.contains("private unnamed_addr constant") {
            continue;
        }
        let Some(open) = rest.find("c\"") else {
            continue;
        };
        let text = rest.get(open + 2..).unwrap_or_default();
        if text.contains("has no device form")
            || text.contains("no device representation")
            || text.contains("device cannot")
            || text.contains("host lowering")
        {
            reasons.push(text.trim_end_matches("\\00\"").to_string());
        }
    }
    reasons
}

/// Both flavors of a kernel workload over every shape the emitter lowers: a
/// capturing lambda with a `fold` over a `range`, a boolean `match`, a
/// `gpuGet ?: default` gather, a named function kernel, a builtin kernel, a
/// zip and a fold.
const DEVICE_KERNELS: [(&str, Flavor); 2] = [
    (
        "let width = 4\nlet widthF = 4.0\nfn at(m, i) = gpuGet(m, i) ?: 0.0\nfn addF(a, x) = a + x\nfn sumRange(x, start, n) = range(start, start + n) |> fold(0.0, fn(a, i) => a + at(x, i))\nfn main() = {\n    handle GpuBackend { fail fault => fault.message }\n    try {\n    match toGpu(range(0, 16)) {\n        Success { value } => {\n            let seeds = value\n            match gpuMap(seeds, fn(i) => toFloat(i) / widthF - 1.5) {\n                Success { value } => {\n                    let xs = value\n                    match gpuMap(xs, exp) {\n                        Success { value } => {\n                            let es = value\n                            match gpuZipWith(xs, es, addF) {\n                                Success { value } => {\n                                    let zs = value\n                                    let peak = fn(r) => match at(zs, r * width) > 0.0 { true => at(zs, r * width) * 2.0  false => 0.0 }\n                                    match toGpu(range(0, 4)) {\n                                        Success { value } => {\n                                            let rows = value\n                                            match gpuMap(rows, fn(r) => sumRange(zs, r * width, width) / widthF) {\n                                                Success { value } => {\n                                                    let means = value\n                                                    match gpuMap(rows, peak) {\n                                                        Success(_) => {\n                                                            match toGpu(range(0, 5)) {\n                                                                Success { value } => {\n                                                                    let counts = value\n                                                                    match gpuMap(counts, fn(i) => intDiv(i * 7, 2) % 5 + abs(0 - i)) {\n                                                                        Success(_) => {\n                                                                            toString(gpuFold(means, 0.0, addF))\n                                                                        }\n                                                                        Error { message: error } => toString(error)\n                                                                    }\n                                                                }\n                                                                Error { message: message } => message\n                                                            }\n                                                        }\n                                                        Error { message: error } => toString(error)\n                                                    }\n                                                }\n                                                Error { message: error } => toString(error)\n                                            }\n                                        }\n                                        Error { message: message } => message\n                                    }\n                                }\n                                Error { message: error } => toString(error)\n                            }\n                        }\n                        Error { message: error } => toString(error)\n                    }\n                }\n                Error { message: error } => toString(error)\n            }\n        }\n        Error { message: message } => message\n    }\n} ?: \"arith\"\n}\n",
        Flavor::Default,
    ),
    (
        "width = 4\nwidthF = 4.0\nat (m, i) = gpuGet (m, i) ?: 0.0\naddF (a, x) = a + x\nsumRange (x, start, n) = range (start, start + n) |> fold (0.0, \\(a, i) => a + at (x, i))\nmain () =\n    handle GpuBackend\n        fail fault => fault.message\n    peaks = try\n        match toGpu (range (0, 16))\n            Success seeds =>\n                match gpuMap seeds (\\i => toFloat i / widthF - 1.5)\n                    Success xs =>\n                        match gpuMap xs exp\n                            Success es =>\n                                match gpuZipWith (xs, es, addF)\n                                    Success zs =>\n                                        peak = \\r => match at (zs, r * width) > 0.0\n                                            true => at (zs, r * width) * 2.0\n                                            false => 0.0\n                                        match toGpu (range (0, 4))\n                                            Success rows =>\n                                                match gpuMap rows (\\r => sumRange (zs, r * width, width) / widthF)\n                                                    Success means =>\n                                                        match gpuMap rows peak\n                                                            Success _ =>\n                                                                match toGpu (range (0, 5))\n                                                                    Success counts =>\n                                                                        match gpuMap counts (\\i => intDiv (i * 7, 2) % 5 + abs (0 - i))\n                                                                            Success _ =>\n                                                                                toString (gpuFold (means, 0.0, addF))\n                                                                            Error error => toString error\n                                                                    Error message => message\n                                                            Error error => toString error\n                                                    Error error => toString error\n                                            Error message => message\n                                    Error error => toString error\n                            Error error => toString error\n                    Error error => toString error\n            Error message => message\n    peaks ?: \"arith\"\n",
        Flavor::Ml,
    ),
];

/// [GPU-BACKEND-DEVICE] Every launch site in the workload has a device kernel.
#[test]
fn every_launch_site_has_a_device_kernel_in_both_flavors() -> Result<(), String> {
    let mut sources = Vec::new();
    for (source, flavor) in DEVICE_KERNELS {
        let ir = lambda_debug_ir(source, flavor)?;
        assert_eq!(
            count(&ir, "call i32 @osprey_gpu_launch("),
            7,
            "{flavor:?}: seven launch sites"
        );
        assert_eq!(
            count(&ir, "call i32 @osprey_gpu_declined("),
            0,
            "{flavor:?}: {:?}",
            declined_reasons(&ir)
        );
        let kernels = kernel_source(&ir);
        assert_eq!(
            count(&kernels, "kernel void osprey_kernel_"),
            7,
            "{flavor:?}"
        );
        assert_device_dialect(&kernels, flavor);
        sources.push(kernels);
    }
    assert_eq!(
        sources.first(),
        sources.get(1),
        "twins must emit the same device source"
    );
    Ok(())
}

/// The emitted dialect: checked integer helpers, binary64 library calls, the
/// in-order fold loop, the bounds-checked gather, the two entry shapes.
fn assert_device_dialect(kernels: &str, flavor: Flavor) {
    for needle in [
        "osprey_fdiv(from_long(",
        "osprey_mul(",
        "osprey_div(",
        "osprey_rem(",
        "osprey_abs(",
        "exp64(",
        "add64(",
        "sub64(",
        "multiply64(",
        "lt64(",
        "for (long ",
        "ulong lane = GPU_INDEX;\n  if (lane >= count) return;\n  ulong gid = base + lane;",
        "GPU_PRIVATE ulong *fault = &lane_fault;",
        "if (lane_fault) { osprey_publish_fault(device_fault, lane, lane_fault); return; }",
        "if (GPU_INDEX != 0) return;",
        "GPU_GLOBAL const ulong *u",
        "_len) {",
        "out[gid] = ",
    ] {
        assert!(
            kernels.contains(needle),
            "{flavor:?}: missing `{needle}` in\n{kernels}"
        );
    }
}

/// [GPU-BACKEND-DEVICE] Shapes the dialect cannot express decline by name,
/// including captured strings inside otherwise supported scan/filter shapes.
#[test]
fn kernels_without_a_device_form_decline_by_name_in_both_flavors() -> Result<(), String> {
    for (source, flavor) in [
        (
            "fn main() = {\n    handle GpuBackend { fail _ => 0 }\n    let label = \"x\"\n    let tag = fn(v) => match label == \"x\" { true => v  false => 0.0 }\n    match toGpu([1.0, 2.0]) {\n        Success { value } => {\n            let xs = value\n            match gpuMap(xs, tag) {\n                Success(_) => {\n                    match gpuScan(xs, 0.0, fn(a, v) => match label == \"x\" { true => a + v false => a }) {\n                        Success(_) => {\n                            match gpuFilter(xs, fn(v) => match label == \"x\" { true => v > 1.0 false => false }) {\n                                Success(_) => 0\n                                Error { message: _ } => 0\n                            }\n                        }\n                        Error { message: _ } => 0\n                    }\n                }\n                Error { message: _ } => 0\n            }\n        }\n        Error { message: _ } => 0\n    }\n}\n",
            Flavor::Default,
        ),
        (
            "main () =\n    handle GpuBackend\n        fail _ => 0\n    label = \"x\"\n    tag = \\v => match label == \"x\"\n        true => v\n        false => 0.0\n    scan = \\(a, v) => match label == \"x\"\n        true => a + v\n        false => a\n    keep = \\v => match label == \"x\"\n        true => v > 1.0\n        false => false\n    match toGpu [1.0, 2.0]\n        Success xs =>\n            match gpuMap xs tag\n                Success _ =>\n                    match gpuScan (xs, 0.0, scan)\n                        Success _ =>\n                            match gpuFilter xs keep\n                                Success _ => 0\n                                Error _ => 0\n                        Error _ => 0\n                Error _ => 0\n        Error _ => 0\n",
            Flavor::Ml,
        ),
    ] {
        let ir = lambda_debug_ir(source, flavor)?;
        assert_eq!(count(&ir, "call i32 @osprey_gpu_launch("), 0, "{flavor:?}");
        assert_eq!(
            count(&ir, "call i32 @osprey_gpu_declined("),
            3,
            "{flavor:?}"
        );
        let reasons = declined_reasons(&ir).join("\n");
        assert!(
            reasons.contains("gpuMap kernel: the kernel captures `label`"),
            "{flavor:?}: {reasons}"
        );
        assert!(
            reasons.contains("Scan kernel: the kernel captures `label`"),
            "{flavor:?}: {reasons}"
        );
        assert!(
            reasons.contains("Filter kernel: the kernel captures `label`"),
            "{flavor:?}: {reasons}"
        );
        assert!(
            !ir.contains("@osprey.gpu.kernels ="),
            "{flavor:?}: no kernel source without a device kernel"
        );
    }
    Ok(())
}

/// [GPU-KERNEL-EXTRACT] A kernel that reduces through a higher-order helper,
/// handing it a lambda over the kernel's own index, keeps its device form in
/// every flavor. The Python GPT-2 port spells every row reduction this way
/// (`add_all(WIDTH, lambda c: ...)`), and on Metal/OpenCL each such kernel
/// declined with "a function value has no device form".
#[test]
fn kernels_reducing_through_higher_order_helpers_keep_their_device_form() -> Result<(), String> {
    let mut sources = Vec::new();
    for (source, flavor) in [
        (
            "fn addAll(size, valueAt) = range(0, size) |> fold(0.0, fn(acc, i) => acc + valueAt(i))\nfn main() = {\n    handle GpuBackend { fail _ => 0 }\n    match toGpu(range(0, 4)) {\n        Success { value } => match gpuMap(value, fn(r) => addAll(3, fn(c) => toFloat(c) * toFloat(r))) {\n            Success(_) => 0\n            Error { message: _ } => 0\n        }\n        Error { message: _ } => 0\n    }\n}\n",
            Flavor::Default,
        ),
        (
            "addAll (size, valueAt) = range (0, size) |> fold (0.0, \\(acc, i) => acc + valueAt i)\nmain () =\n    handle GpuBackend\n        fail _ => 0\n    match toGpu (range (0, 4))\n        Success rows =>\n            match gpuMap rows (\\r => addAll (3, \\c => toFloat c * toFloat r))\n                Success _ => 0\n                Error _ => 0\n        Error _ => 0\n",
            Flavor::Ml,
        ),
        (
            "def add_all(size, value_at):\n    return fold(range(size), 0.0, lambda acc, i: acc + value_at(i))\n\n\n@handler(GpuBackend)\nclass _gpu_backend:\n    def fail(fault):\n        return 0\n\n\ndef main():\n    with _gpu_backend:\n        match toGpu(range(0, 4)):\n            case Success(value=rows):\n                match gpuMap(rows, lambda r: add_all(3, lambda c: toFloat(c) * toFloat(r))):\n                    case Success(value=_):\n                        return 0\n                    case Error(message=_):\n                        return 0\n            case Error(message=_):\n                return 0\n",
            Flavor::Python,
        ),
    ] {
        let ir = lambda_debug_ir(source, flavor)?;
        assert_eq!(
            count(&ir, "call i32 @osprey_gpu_declined("),
            0,
            "{flavor:?}: {:?}",
            declined_reasons(&ir)
        );
        assert_eq!(count(&ir, "call i32 @osprey_gpu_launch("), 1, "{flavor:?}");
        let kernels = kernel_source(&ir);
        assert!(
            kernels.contains("for (long "),
            "{flavor:?}: the helper's fold loop\n{kernels}"
        );
        sources.push(kernels);
    }
    assert!(
        sources.windows(2).all(|pair| pair.first() == pair.last()),
        "every flavor must emit the same device source"
    );
    Ok(())
}

/// [GPU-KERNEL-EXTRACT] A kernel passed through a static handler arm's
/// binding (`let f = addF`, or a let-bound lambda) keeps its device form.
#[test]
fn kernels_bound_through_handler_arms_keep_their_device_form() -> Result<(), String> {
    for (source, flavor) in [
        (
            "static effect Tensor<B> {\n    build: fn(int, fn(int) -> float) -> Result<B, string>\n    reduce: fn(B, float, fn(float, float) -> float) -> Result<float, string>\n}\nfn onGpu(work) = {\n    handle static Tensor<GpuBuffer<float>> {\n        build n f => {\n            handle GpuBackend { fail fault => Error { message: fault.message } }\n            match toGpu(range(0, n)) {\n                Success { value } => mapError(gpuMap(value, f), fn(e) => toString(e))\n                Error { message: message } => Error { message: message }\n            }\n        }\n        reduce b seed f => {\n            handle GpuBackend { fail fault => Error { message: fault.message } }\n            mapError(b |> gpuFold(seed, f), fn(e) => toString(e))\n        }\n    }\n    work()\n}\nfn addF(a, x) = a + x\nfn total(b) = perform Tensor.reduce(b, 0.0, addF)\nfn squares(n) = perform Tensor.build(n, fn(i) => toFloat(i * i))\nfn run() = try {\n    match squares(4) {\n        Success { value } => total(value)\n        Error { message: message } => Error { message: message }\n    }\n} ?: Error { message: \"arith\" }\nfn main() = onGpu(run)\n",
            Flavor::Default,
        ),
        (
            "static effect Tensor B\n    build : (int, (int) -> float) => Result<B, string>\n    reduce : (B, float, (float, float) -> float) => Result<float, string>\n\nonGpu work =\n    handle static Tensor<GpuBuffer<float>>\n        build n f =>\n            handle GpuBackend\n                fail fault => Error(message = fault.message)\n            match toGpu (range (0, n))\n                Success xs => mapError (gpuMap xs f, \\e => toString e)\n                Error message => Error(message = message)\n        reduce b seed f =>\n            handle GpuBackend\n                fail fault => Error(message = fault.message)\n            mapError (b |> gpuFold seed f, \\e => toString e)\n    work ()\n\naddF (a, x) = a + x\ntotal b = perform Tensor.reduce b 0.0 addF\nsquares n = perform Tensor.build n (\\i => toFloat (i * i))\nrun () =\n    res = try\n        match squares 4\n            Success xs => total xs\n            Error message => Error(message = message)\n    res ?: Error(message = \"arith\")\n\nmain () = onGpu run\n",
            Flavor::Ml,
        ),
    ] {
        let ir = lambda_debug_ir(source, flavor)?;
        assert_eq!(
            count(&ir, "call i32 @osprey_gpu_declined("),
            0,
            "{flavor:?}: {:?}",
            declined_reasons(&ir)
        );
        assert_eq!(count(&ir, "call i32 @osprey_gpu_launch("), 2, "{flavor:?}");
        let kernels = kernel_source(&ir);
        assert!(
            kernels.contains("acc = add64(p0, p1);"),
            "{flavor:?}: the named fold combine\n{kernels}"
        );
        assert!(
            kernels.contains("osprey_mul(p0, p0, fault)"),
            "{flavor:?}: the let-bound map lambda\n{kernels}"
        );
    }
    Ok(())
}

/// A program mapping `[1, 2]` with `kernel`, where `add` reads the global `bias`.
fn shadowing_program(flavor: Flavor, kernel: &str, helpers: &str) -> String {
    match flavor {
        Flavor::Ml => format!(
            "bias = 10\nadd x = wrapAdd x bias\n{helpers}\nrun () =\n    handle GpuBackend\n        fail fault => print fault.message\n    match toGpu [1, 2]\n        Success value => match gpuMap value ({kernel})\n            Success mapped => print \"${{gpuLength mapped}}\"\n            Error fault => print (toString fault)\n        Error message => print message\nrun ()\n"
        ),
        _ => format!(
            "let bias = 10\nfn add(x) = wrapAdd(x, bias)\n{helpers}\nfn main() = {{\n    handle GpuBackend {{ fail fault => print(fault.message) }}\n    match toGpu([1, 2]) {{\n        Success {{ value }} => match gpuMap(value, {kernel}) {{\n            Success {{ value }} => print(\"${{gpuLength(value)}}\")\n            Error {{ message: error }} => print(toString(error))\n        }}\n        Error {{ message: message }} => print(message)\n    }}\n}}\n"
        ),
    }
}

/// [GPU-KERNEL-EXTRACT] A named helper is defined at module scope, so the names in
/// its body mean what they mean there. Inlined into a kernel, `add`'s `bias` stayed
/// the global when the caller also bound a `bias`: as the kernel's parameter, a local
/// or a helper's parameter. Metal answered 2 for element 1 where the host answers 11.
#[test]
fn a_callers_binding_never_shadows_a_name_in_a_helper_it_inlines() -> Result<(), String> {
    let rebound = [
        (Flavor::Default, "fn(x) => add(x)", ""),
        (Flavor::Ml, "\\x => add x", ""),
        (Flavor::Default, "fn(bias) => add(bias)", ""),
        (Flavor::Ml, "\\bias => add bias", ""),
        (Flavor::Default, "fn(x) => { let bias = x\n add(bias) }", ""),
        (
            Flavor::Ml,
            "\\x =>\n            bias = x\n            add bias",
            "",
        ),
        (
            Flavor::Default,
            "fn(x) => outer(x)",
            "fn outer(bias) = add(bias)",
        ),
        (Flavor::Ml, "\\x => outer x", "outer bias = add bias"),
        (
            Flavor::Default,
            "fn(bias) => outer(bias)",
            "fn outer(y) = add(y)",
        ),
        (Flavor::Ml, "\\bias => outer bias", "outer y = add y"),
    ];
    let mut wrong = Vec::new();
    for (flavor, kernel, helpers) in rebound {
        let ir = lambda_debug_ir(&shadowing_program(flavor, kernel, helpers), flavor)?;
        assert_eq!(
            count(&ir, "call i32 @osprey_gpu_declined("),
            0,
            "{kernel}: {:?}",
            declined_reasons(&ir)
        );
        let kernels = kernel_source(&ir);
        let answer = kernels
            .lines()
            .find(|line| line.contains("out[gid] = "))
            .unwrap_or_default();
        if !answer.contains("+ (ulong)(((long)10))") {
            wrong.push(format!("{flavor:?} {kernel}: {answer}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "`add` must add the global 10:\n{}",
        wrong.join("\n")
    );
    Ok(())
}

/// [FLAVOR-PYTHON-BOUNDARY] Preserve the host launch and extracted device code.
#[test]
fn flat_device_map_matches_across_three_flavors() -> Result<(), String> {
    let ir = super::flat_triple(
        "device-map",
        [
            "fn twice(values) = gpuMap(values, fn(x) => x * 2.0)\nfn run() = match toGpu([1.0, 3.0]) { Success { value } => match twice(value) { Success { value: _ } => 0  Error { message: _ } => 0 } Error { message: _ } => 0 }\n",
            "twice values = gpuMap (values, \\x => x * 2.0)\nrun () = match toGpu [1.0, 3.0]\n    Success value => match twice value\n        Success _ => 0\n        Error _ => 0\n    Error _ => 0\n",
            "def twice(values):\n    return gpuMap(values, lambda x: x * 2.0)\ndef run():\n    match toGpu([1.0, 3.0]):\n        case Success(value=value):\n            match twice(value):\n                case Success(value=_):\n                    return 0\n                case Error(message=_):\n                    return 0\n        case Error(message=_):\n            return 0\n",
        ],
    )?;
    assert_eq!(count(&ir, "call i32 @osprey_gpu_launch("), 1);
    assert_ne!(kernel_source(&ir), "");
    Ok(())
}
