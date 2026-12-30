//! Reads that need no block of the heap: file-scope tables of integers
//! [BUILTIN-LIST-CONSTANT] and texts matched as they come [BUILTIN-STRING-FUSED].
use super::*;

/// The body of `pick`, which reads `table` at an index it is given.
fn pick(table: &str) -> (String, String) {
    let ir = module(&format!(
        "let table = {table}\n\
         fn pick(i: int) -> int = listGet(table, i) ?: -7\n\
         print(\"${{pick(length(\"ab\"))}}\")\n"
    ));
    let body = function_body(&ir, "@pick(i64");
    (ir, body)
}

/// The width of a table is the narrowest that holds its least and its greatest
/// element, and an index past either end takes the other arm: one unsigned test.
#[test]
fn a_constant_list_is_a_table_of_the_narrowest_width() {
    for (table, width, count) in [
        ("[127, -128, 3]", "i8", 3),
        ("[128]", "i16", 1),
        ("[-129, 5]", "i16", 2),
        ("[32767, -32768]", "i16", 2),
        ("[32768, 0]", "i32", 2),
        ("[2147483647, -2147483648]", "i32", 2),
        ("[2147483648]", "i64", 1),
        ("[-2147483649, 1, 2]", "i64", 3),
    ] {
        let (ir, body) = pick(table);
        let data = format!("@osp.t.table = private unnamed_addr constant [{count} x {width}] [");
        shows(&ir, &[&data]);
        shows(
            &body,
            &[&format!(", {count}\n"), &format!("load {width}, ")],
        );
        assert_calls(&body, "icmp ult i64 ", 1);
        for heavy in ["@osprey_list", "@osp_retain", "call "] {
            assert_calls(&body, heavy, 0);
        }
    }
}

/// Only a list of integer literals that nothing can change or shadow is a table.
#[test]
fn any_other_list_is_read_as_a_list() {
    for src in [
        "let n = length(\"ab\")\nlet table = [1, n]\nfn pick(i: int) -> int = listGet(table, i) ?: 0\nprint(\"${pick(0)}\")\n",
        "let table = [\"a\", \"b\"]\nfn pick(i: int) -> string = listGet(table, i) ?: \"\"\nprint(pick(0))\n",
        "let table = [1, 2]\nfn pick(table: List<int>, i: int) -> int = listGet(table, i) ?: 0\nprint(\"${pick([3], 0)}\")\n",
        "mut table = [1, 2]\nfn pick(i: int) -> int = listGet(table, i) ?: 0\ntable = [3]\nprint(\"${pick(0)}\")\n",
    ] {
        assert_calls(&module(src), "@osp.t.", 0);
    }
}

/// A matched `substring` or `replace` branches on the runtime's answer: no
/// `Result` is made, and the reason is there only for an arm that reads it.
#[test]
fn a_matched_text_makes_no_result() {
    for (call, entry, reason) in [
        (
            "substring(s, 1, 2)",
            "@osp_string_substring(",
            "substring: index out of range",
        ),
        (
            "replace(s, \"a\", \"b\")",
            "@osp_string_replace(",
            "replace: needle must not be empty",
        ),
    ] {
        let elvis = module(&format!(
            "fn cut(s: string) -> string = {call} ?: \"none\"\nprint(cut(\"abc\"))\n"
        ));
        let read = module(&format!(
            "fn cut(s: string) -> string = match {call} {{\n Success {{ value }} => value\n Error {{ message }} => message\n}}\nprint(cut(\"abc\"))\n"
        ));
        for ir in [&elvis, &read] {
            let body = function_body(ir, "@cut(i8*");
            assert_calls(&body, entry, 1);
            assert_calls(&body, "@osp_alloc", 0);
            assert_calls(&body, "icmp ne i8* ", 1);
        }
        assert_calls(&elvis, reason, 0);
        assert_calls(&read, reason, 1);
    }
}

fn reads_without_a_result(body: &str, entry: &str) {
    let ir = module(&format!(
        "fn look(s: string, i: int) -> int = {body}\nprint(\"${{look(\"abc\", 1)}}\")\n"
    ));
    let body = function_body(&ir, "@look(i8*");
    assert_calls(&body, entry, 1);
    assert_calls(&body, "@osp_alloc", 0);
}

/// So does a matched `byteAt`, `codePointAt` or `codePointWidth`: a scan of a
/// text looks at every byte, and must not allocate for each.
#[test]
fn a_matched_cursor_makes_no_result() {
    for (call, entry) in [
        ("byteAt(s, i)", "@osp_string_byte_at("),
        ("codePointAt(s, i)", "@osp_string_codepoint_at("),
        ("codePointWidth(i)", "@osp_string_codepoint_width("),
    ] {
        reads_without_a_result(&format!("{call} ?: 0 - 1"), entry);
        reads_without_a_result(&format!("match {call} {{\n Success {{ value }} => value\n Error {{ message }} => length(message)\n}}"), entry);
    }
    let kept = module("fn look(s: string) = byteAt(s, 1)\nprint(\"${look(\"abc\") ?: 0}\")\n");
    assert_calls(&function_body(&kept, "@look(i8*"), "@osp_alloc", 1);
}
