use crate::arc::with_thread_gc_mode;

fn fn_ir<'a>(ir: &'a str, name: &str) -> &'a str {
    let needle = format!("@{name}(");
    let (_, rest) = ir.split_once(&needle).expect("function symbol");
    let (body, _) = rest.split_once("\n}").expect("function end");
    body
}

#[test]
fn pure_cell_reads_elide_arc_pins_while_mutating_reads_keep_them() {
    let source = "\
effect Reset { reset: fn() -> Unit }
type Box = { label: string, count: int }
mut cell = \"initial\"
mut items = [1, 2, 3]
mut rec = Box { label: \"abc\", count: 42 }
fn doReset() -> Unit !Reset = perform Reset.reset()
fn resetStr(s: string) -> string !Reset = { doReset()\n s }
fn readReset(s: string) -> int !Reset = { doReset()\n length(s) }
fn pureLoop(n: int, acc: int) -> int = match n <= 0 {
    true => acc
    false => pureLoop(wrapSub(n, 1), wrapAdd(wrapAdd(acc, length(cell)), wrapAdd(listLength(items), rec.count)))
}
fn mixedReader() -> int !Reset = {
    let a = length(cell)
    let b = listLength(items)
    let c = rec.count
    let d = length(rec.label)
    let e = if cell == \"initial\" { 1 } else { 0 }
    doReset()
    wrapAdd(wrapAdd(a, b), wrapAdd(wrapAdd(c, d), e))
}
fn hazardReader() -> string !Reset = cell + resetStr(\"!\")
fn hazardFieldArg() -> int !Reset = readReset(rec.label)
fn hazardPipe() -> int !Reset = rec.label |> readReset
fn run() = {
    handle Reset { reset => { cell = \"new\"\n items = [9]\n rec = Box { label: \"z\", count: 0 } } }
    toString(pureLoop(2, 0)) + toString(mixedReader()) + hazardReader() + toString(hazardFieldArg()) + toString(hazardPipe())
}
print(run())
";
    let parsed = osprey_syntax::parse_program_for_path("arc_cell_purity.osp", source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let compile = || crate::compile_program(&parsed.program).expect("compiles");
    let arc = compile();
    let gc = with_thread_gc_mode(compile);

    for name in ["pureLoop", "mixedReader"] {
        let body = fn_ir(&arc, name);
        assert!(
            !body.contains("call void @osp_retain("),
            "{name} must elide ARC pins: {body}"
        );
        assert!(
            !body.contains("call void @osp_release("),
            "{name} must elide ARC releases: {body}"
        );
    }
    let hazard_concat_arc = fn_ir(&arc, "hazardReader");
    assert!(
        hazard_concat_arc.contains("call void @osp_retain(")
            && hazard_concat_arc.contains("call void @osp_release("),
        "hazardReader MUST keep ARC pin across resetStr: {hazard_concat_arc}"
    );
    let hazard_concat_gc = fn_ir(&gc, "hazardReader");
    assert!(
        !hazard_concat_gc.contains("call void @osp_retain("),
        "hazardReader omits no-op cell pin under tracing GC: {hazard_concat_gc}"
    );
    for name in ["hazardFieldArg", "hazardPipe"] {
        let hazard_arc = fn_ir(&arc, name);
        assert!(
            hazard_arc.contains("call void @osp_retain(")
                && hazard_arc.contains("call void @osp_release("),
            "{name} MUST keep ARC pin across effect: {hazard_arc}"
        );
        let hazard_gc = fn_ir(&gc, name);
        assert!(
            !hazard_gc.contains("call void @osp_retain(")
                && !hazard_gc.contains("call void @osp_release("),
            "{name} omits no-op pins under tracing GC: {hazard_gc}"
        );
    }
}

#[test]
fn shadowed_builtin_and_mutual_mutator_keep_arc_pins() {
    let source = "\
effect Reset { reset: fn() -> Unit }
mut cell = \"initial\"
fn doReset() -> Unit !Reset = perform Reset.reset()
fn readReset(s: string) -> int !Reset = { doReset()\n length(s) }
fn mutA(n: int) -> int !Reset = match n <= 0 { true => readReset(cell)\n false => mutB(wrapSub(n, 1)) }
fn mutB(n: int) -> int !Reset = match n <= 0 { true => length(cell)\n false => mutA(wrapSub(n, 1)) }
fn indirectReader(cb: (string) -> int) -> int = cb(cell)
fn shadowedLen() -> int !Reset = {
    let length = readReset
    length(cell)
}
fn run() = {
    handle Reset { reset => { cell = \"next\" } }
    wrapAdd(wrapAdd(mutA(1), mutB(1)), wrapAdd(indirectReader(fn(s) => length(s)), shadowedLen()))
}
print(toString(run()))
";
    let parsed = osprey_syntax::parse_program_for_path("arc_cell_hazards.osp", source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let arc = crate::compile_program(&parsed.program).expect("compiles");
    for name in ["mutA", "indirectReader", "shadowedLen"] {
        let body = fn_ir(&arc, name);
        assert!(
            body.contains("call void @osp_retain(") && body.contains("call void @osp_release("),
            "{name} MUST keep ARC pin: {body}"
        );
    }
}
