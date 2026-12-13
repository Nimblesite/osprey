//! End-to-end pins for [ERR-MODEL-GAPS-GPU], [GPU-KERNEL-FAILURE], and
//! [ARITH-DEVICE-RECOVERY]: combinator backend aborts cross `try` untouched,
//! run `finally` cleanup once, never fall back to host, and leak zero objects;
//! kernel `Arith` faults return `Success(Error(ArithFault))` with identical
//! lowest-index kind ordering and local recovery on host and device.

use super::{device, program, run_with_memory, ARC_CLEAN};

const GPU_DECLINED: &str = "@osprey_gpu_declined";

const BACKEND_ABORT_DEFAULT: &str = r#"
fn selectBackend(work) = {
    handle GpuBackend { fail fault => Error { message: fault } }
    match try { work() } finally { print("cleanup") } {
        Success { value } => Success { value: value }
        Error { message: error } => Success { value: "arith:${error.kind}" }
    }
}
fn describe(res) = match res {
    Success { value } => "ok:${value}"
    Error { message: GpuBackendFault { operation, message } } => "backend:${operation}:${message}"
}
fn main() = {
    let label = "tag"
    let hostOnly = fn(v) => match label == "tag" { true => wrapAdd(v, 10) false => 0 }
    match toGpu([1, 2]) {
        Success { value: xs } => {
            print(describe(selectBackend(fn() => match gpuMap(xs, hostOnly) {
                Success { value: ys } => "${gpuGet(ys, 0) ?: -1},${gpuGet(ys, 1) ?: -1}"
                Error { message: error } => "kernel:${error.kind}"
            })))
            print(describe(selectBackend(fn() => match gpuMap(xs, fn(v) => wrapAdd(v, 1)) {
                Success { value: ys } => "${gpuGet(ys, 0) ?: -1},${gpuGet(ys, 1) ?: -1}"
                Error { message: error } => "kernel:${error.kind}"
            })))
        }
        Error { message: msg } => print("upload:${msg}")
    }
}
"#;

const BACKEND_ABORT_ML: &str = r#"
selectBackend work =
    handle GpuBackend
        fail fault => Error(message = fault)
    res =
        try
            work ()
        finally
            print "cleanup"
    match res
        Success value => Success(value = "${value}")
        Error error => Success(value = "arith:${error.kind}")
describe res = match res
    Success value => "ok:${value}"
    Error (GpuBackendFault(operation = operation, message = message)) => "backend:${operation}:${message}"
formatOut res = match res
    Success ys => "${gpuGet (ys, 0) ?: -1},${gpuGet (ys, 1) ?: -1}"
    Error error => "kernel:${error.kind}"
main () =
    label = "tag"
    hostOnly = \v => match label == "tag"
        true => wrapAdd (v, 10)
        false => 0
    match toGpu [1, 2]
        Success xs =>
            a = describe (selectBackend (\() => formatOut (gpuMap (xs, hostOnly))))
            print a
            b = describe (selectBackend (\() => formatOut (gpuMap (xs, \v => wrapAdd (v, 1)))))
            print b
        Error msg => print "upload:${msg}"
"#;

const KERNEL_FAULT_ORDER_DEFAULT: &str = r#"
fn lane(x) = match x == 0 {
    true => intDiv(10, x)
    false => x * 9223372036854775807
}
fn recover(x) = match try intDiv(12, x) {
    Success { value } => value
    Error { message: error } => match error.kind {
        DivideByZero => 100
        Overflow => 200
        RemainderByZero => 300
    }
}
fn runOrder(xs) = {
    handle GpuBackend { fail fault => "backend:${fault.operation}:${fault.message}" }
    let outer = try match toGpu(xs) {
        Success { value: buf } => match gpuMap(buf, lane) {
            Success { value: _ } => "inner-ok"
            Error { message: error } => "inner-${error.kind}"
        }
        Error { message: msg } => "upload:${msg}"
    }
    match outer {
        Success { value } => "outer-ok:${value}"
        Error { message: error } => "outer-err:${error.kind}"
    }
}
fn main() = {
    print(runOrder([0, 2]))
    print(runOrder([2, 0]))
    handle GpuBackend { fail fault => print("backend:${fault.operation}:${fault.message}") }
    match toGpu([3, 0, -4]) {
        Success { value: buf } => match gpuMap(buf, recover) {
            Success { value: out } => match fromGpu(out) {
                Success { value: vs } => print(join(mapList(vs, toString), ","))
                Error { message: msg } => print("read:${msg}")
            }
            Error { message: error } => print("rec:${error.kind}")
        }
        Error { message: msg } => print("up:${msg}")
    }
}
"#;

const KERNEL_FAULT_ORDER_ML: &str = r#"
lane x = match x == 0
    true => intDiv (10, x)
    false => x * 9223372036854775807
recover x = match try (intDiv (12, x))
    Success value => value
    Error error => match error.kind
        DivideByZero => 100
        Overflow => 200
        RemainderByZero => 300
runOrder xs =
    handle GpuBackend
        fail fault => "backend:${fault.operation}:${fault.message}"
    outer = try
        match toGpu xs
            Success buf => match gpuMap (buf, lane)
                Success _ => "inner-ok"
                Error error => "inner-${error.kind}"
            Error msg => "upload:${msg}"
    match outer
        Success value => "outer-ok:${value}"
        Error error => "outer-err:${error.kind}"
main () =
    print (runOrder [0, 2])
    print (runOrder [2, 0])
    handle GpuBackend
        fail fault => print "backend:${fault.operation}:${fault.message}"
    match toGpu [3, 0, -4]
        Success buf => match gpuMap (buf, recover)
            Success out => match fromGpu out
                Success vs => print (join (mapList (vs, toString), ","))
                Error msg => print "read:${msg}"
            Error error => print "rec:${error.kind}"
        Error msg => print "up:${msg}"
"#;

fn check_backend_abort_lines(ext: &str, backend: &str, memory: &str, stdout: &str) {
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "{ext} {backend} {memory}: {stdout}");
    let Ok([first_cleanup, first_out, second_cleanup, second_out]) =
        <[&str; 4]>::try_from(lines.as_slice())
    else {
        return;
    };
    assert_eq!(
        first_cleanup, "cleanup",
        "{ext} {backend} {memory}: {stdout}"
    );
    assert_eq!(
        second_cleanup, "cleanup",
        "{ext} {backend} {memory}: {stdout}"
    );
    match backend {
        "host" => {
            assert_eq!(first_out, "ok:11,12");
            assert_eq!(second_out, "ok:2,3");
        }
        "invalid" => {
            assert!(
                first_out.starts_with("backend:gpuMap:") && first_out.contains("unknown backend"),
                "{stdout}"
            );
            assert!(
                second_out.starts_with("backend:gpuMap:") && second_out.contains("unknown backend"),
                "{stdout}"
            );
        }
        "metal" => {
            assert!(
                first_out.starts_with("backend:gpuMap:")
                    && first_out.contains("a selected device cannot run it"),
                "{stdout}"
            );
            assert_eq!(second_out, "ok:2,3");
        }
        other => assert_eq!(other, "host", "unexpected backend {other}"),
    }
}

#[test]
fn gpu_backend_aborts_cross_try_run_cleanup_once_and_never_retry_on_host() {
    let backends: &[&str] = if cfg!(target_os = "macos") {
        &["host", "invalid", "metal"]
    } else {
        &["host", "invalid"]
    };
    for (ext, source) in [
        ("backend_abort.osp", BACKEND_ABORT_DEFAULT),
        ("backend_abort.ospml", BACKEND_ABORT_ML),
    ] {
        let path = program(ext, ext, source).expect("write backend abort fixture");
        for memory in ["gc", "arc", "ownership"] {
            for &backend in backends {
                let (code, stdout, stderr) = run_with_memory(&path, backend, memory);
                assert_eq!(code, Some(0), "{ext} {backend} {memory}: {stderr}");
                check_backend_abort_lines(ext, backend, memory, &stdout);
                if memory == "arc" {
                    assert_eq!(stderr.matches(ARC_CLEAN).count(), 1, "{stderr}");
                }
            }
        }
        std::fs::remove_file(path).expect("remove backend abort fixture");
    }
}

#[test]
fn kernel_fault_orders_outer_success_failure_and_local_recovery_match_host_and_device() {
    let expected = "outer-ok:inner-DivideByZero\nouter-ok:inner-Overflow\n4,100,-3\n";
    let backends: &[&str] = if cfg!(target_os = "macos") {
        &["host", "metal"]
    } else {
        &["host"]
    };
    for (ext, source) in [
        ("kernel_fault_order.osp", KERNEL_FAULT_ORDER_DEFAULT),
        ("kernel_fault_order.ospml", KERNEL_FAULT_ORDER_ML),
    ] {
        let path = program(ext, ext, source).expect("write kernel fault order fixture");
        let ir = device::llvm(&path);
        assert!(
            !ir.contains(GPU_DECLINED),
            "{ext}: kernel declined device form"
        );
        for memory in ["gc", "arc", "ownership"] {
            for &backend in backends {
                let (code, stdout, stderr) = run_with_memory(&path, backend, memory);
                assert_eq!(code, Some(0), "{ext} {backend} {memory}: {stderr}");
                assert_eq!(stdout, expected, "{ext} {backend} {memory}: {stderr}");
                if memory == "arc" {
                    assert_eq!(stderr.matches(ARC_CLEAN).count(), 1, "{stderr}");
                }
            }
        }
        std::fs::remove_file(path).expect("remove kernel fault order fixture");
    }
}

/// Regression for abort-handler / fused-try frame exit memory safety:
/// a borrowed value leaving `handle` retains under ARC (no double-free, 0 live
/// objects) and a lent/mixed Result escaping its `handle` frame is refused by
/// `--memory=ownership` rather than compiled into a use-after-free.
#[test]
fn abort_handler_frame_exit_preserves_arc_and_rejects_ownership_uaf() {
    let borrow_src = "effect E { control abort fail: fn() -> never }\n\
        fn borrowThrough(s: string) = {\n    handle E { fail => \"failed\" }\n    s\n}\n\
        fn main() = {\n    let x = \"${100 + 23}\"\n    let y = borrowThrough(x)\n    print(\"${x}|${y}\")\n}\n";
    let path = program("borrow_abort", "osp", borrow_src).expect("write borrow fixture");
    let (code, stdout, stderr) = run_with_memory(&path, "host", "arc");
    assert_eq!(code, Some(0), "arc: {stderr}");
    assert_eq!(stdout, "123|123\n");
    assert_eq!(stderr.matches(ARC_CLEAN).count(), 1, "arc: {stderr}");
    let ir = std::process::Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(super::repo())
        .arg(&path)
        .args(["--llvm", "--memory=arc"])
        .output()
        .expect("emit arc IR");
    assert!(
        String::from_utf8_lossy(&ir.stdout).contains("call void @osp_retain("),
        "borrowed parameter escaping abort handler must retain under ARC"
    );
    std::fs::remove_file(path).expect("remove borrow fixture");

    let uaf_src = "fn selectEscaping(work) = {\n    handle GpuBackend { fail fault => Error { message: fault } }\n    let res = try { work() } finally { print(\"cleanup\") }\n    match res {\n        Success { value } => Success { value: value }\n        Error { message: error } => Success { value: \"arith:${error.kind}\" }\n    }\n}\nfn main() = match selectEscaping(fn() => \"${11},${12}\") {\n    Success { value } => print(\"ok:${value}\")\n    Error { message: error } => print(error.operation)\n}\n";
    let uaf_path = program("uaf_abort", "osp", uaf_src).expect("write uaf fixture");
    let (arc_code, arc_out, arc_err) = run_with_memory(&uaf_path, "host", "arc");
    assert_eq!(arc_code, Some(0), "arc uaf: {arc_err}");
    assert_eq!(arc_out, "cleanup\nok:11,12\n");
    assert_eq!(arc_err.matches(ARC_CLEAN).count(), 1, "arc uaf: {arc_err}");
    let (own_code, _, own_err) = run_with_memory(&uaf_path, "host", "ownership");
    assert_ne!(
        own_code,
        Some(0),
        "ownership must refuse returning a lent Result whose backing local dies at handle exit"
    );
    assert!(
        own_err.contains("ownership")
            || own_err.contains("second owner")
            || own_err.contains("borrows"),
        "expected ownership rejection, got: {own_err}"
    );
    std::fs::remove_file(uaf_path).expect("remove uaf fixture");
}
