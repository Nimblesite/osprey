use crate::arc::{with_thread_gc_mode, with_thread_ownership};
use crate::compile_program;

fn compile_source(source: &str) -> String {
    let parsed = osprey_syntax::parse_program_for_path("listlit_test.osp", source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    compile_program(&parsed.program).expect("program compiles")
}

fn function_body<'a>(ir: &'a str, header: &str) -> &'a str {
    let (_, rest) = ir.split_once(header).expect("missing function");
    rest.split_once("\n}\n").map_or(rest, |(body, _)| body)
}

#[test]
fn nested_list_tables_stream_without_range_loops_or_per_row_slots() {
    let rows = (0..20)
        .map(|i| format!("[{}, {}]", i * 2, i * 2 + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "let table = [{rows}]\n\
         fn count() -> int = listLength(table)\n\
         print(toString(count()))\n"
    );
    let ir = compile_source(&source);
    let main = function_body(&ir, "define i32 @main()");
    assert!(
        !main.contains("alloca i64"),
        "nested list table must not emit range-copy loops:\n{main}"
    );
    assert!(
        !main.contains("@osp_alloc_tagged"),
        "nested list table must not allocate throwaway flat list headers:\n{main}"
    );
    let arc_slots = main.matches(" = alloca i8*").count();
    assert!(
        arc_slots <= 6,
        "expected O(1) ARC slots for 20-row nested table, got {arc_slots}:\n{main}"
    );
}

#[test]
fn abort_exit_releases_are_branchless_in_arc_and_omitted_in_gc() {
    let source = "effect Fail { control abort fail: fn(int) -> int }\n\
                  fn risky(n: int) -> string !Fail = {\n\
                      let a = \"a=${n}\"\n\
                      let b = \"b=${n}\"\n\
                      match n < 0 { true => \"${perform Fail.fail(n)}\" false => \"${a}:${b}\" }\n\
                  }\n\
                  fn main() -> Unit = {\n\
                      let out = {\n\
                          handle Fail { fail c => \"f=${c}\" }\n\
                          match try risky(1) { Success { value } => value Error { message: _ } => \"e\" }\n\
                      }\n\
                      print(out)\n\
                  }\n";
    let arc_ir = compile_source(source);
    let arc_risky = function_body(&arc_ir, "define internal i8* @risky(");
    let (_, arc_abort) = arc_risky
        .split_once("__abort.exit:")
        .expect("risky has __abort.exit");
    assert!(
        arc_abort.contains("call void @osp_release("),
        "ARC abort exit must release live slots:\n{arc_abort}"
    );
    assert!(
        !arc_abort.contains("icmp ne i8*"),
        "abort exit must stay branchless (no per-slot null diamonds):\n{arc_abort}"
    );

    let gc_ir = with_thread_gc_mode(|| compile_source(source));
    let gc_risky = function_body(&gc_ir, "define internal i8* @risky(");
    let (_, gc_abort) = gc_risky
        .split_once("__abort.exit:")
        .expect("gc risky has __abort.exit");
    assert!(
        !gc_abort.contains("@osp_release("),
        "GC abort exit must omit no-op releases:\n{gc_abort}"
    );
    assert!(
        gc_abort.contains("store i8* null, i8** %arc.s"),
        "GC abort exit must still clear spill slots for conservative stack scanning:\n{gc_abort}"
    );
}

#[test]
fn nested_list_of_lists_still_enforces_ownership_second_owner_refusal() {
    let source = "fn main() -> Unit = {\n\
                      let s = \"v=${1}\"\n\
                      let rows = [[s], [s]]\n\
                      print(toString(listLength(rows)))\n\
                  }\n";
    let parsed = osprey_syntax::parse_program_for_path("own_nested.osp", source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let res = with_thread_ownership(|| compile_program(&parsed.program));
    assert!(
        res.is_err(),
        "ownership mode must still refuse duplicating `s` across nested rows"
    );
}
