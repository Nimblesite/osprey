//! Public CLI E2E journeys covering effect-boundary analysis, forwarded C-callback
//! registrars, optional function-typed field rows, namespace annotation slicing,
//! and capability escape propagation ([ERR-FIBER], [FFI-CALLBACKS],
//! [EFFECTS-FIELD-ROWS], [EFFECTS-INSTANCE], [TYPE-ANNOTATION-REDUNDANT]).

use super::run_source;

const REGISTRAR_HEADER: &str = "\
effect Ping { control ping: fn() -> int }
extern fn registerCb(cb: fn() -> int) -> int
extern fn registerList(cb: fn() -> List<int>) -> int
extern fn extDivergingList() -> List<int>
extern fn extTotalList() -> List<int> ![]
fn badCb() = perform Ping.ping()
fn goodCb() = 7
";

const REJECTED_REGISTRAR_CASES: [(&str, &str, &str); 7] = [
    (
        "registrar_named_bad",
        "let r = registerCb(cb: badCb)\n",
        "Ping.ping",
    ),
    (
        "registrar_block_alias_bad",
        "fn install(reg, cb) = { let f = reg\n let _ = 1\n f(cb) }\n\
         let r = install(registerCb, badCb)\n",
        "Ping.ping",
    ),
    (
        "registrar_nested_hop_bad",
        "fn hop2(reg, cb) = reg(cb)\n\
         fn hop1(reg, cb) = hop2(reg, cb)\n\
         let r = hop1(registerCb, badCb)\n",
        "Ping.ping",
    ),
    (
        "registrar_lambda_bad",
        "let r = (fn(reg) => reg(badCb))(registerCb)\n",
        "Ping.ping",
    ),
    (
        "registrar_module_path_bad",
        "module Hooks { export fn install(reg, cb) = reg(cb) }\n\
         let r = Hooks::install(registerCb, badCb)\n",
        "Ping.ping",
    ),
    (
        "registrar_deep_chain_and_dynamic",
        "fn h9(r, c) = r(c)\nfn h8(r, c) = h9(r, c)\nfn h7(r, c) = h8(r, c)\n\
         fn h6(r, c) = h7(r, c)\nfn h5(r, c) = h6(r, c)\nfn h4(r, c) = h5(r, c)\n\
         fn h3(r, c) = h4(r, c)\nfn h2(r, c) = h3(r, c)\nfn h1(r, c) = h2(r, c)\n\
         fn dynApply(f, r, c) = f(r, c)\n\
         let a = h1(registerCb, badCb)\n\
         let b = dynApply(fn(r, c) => r(c), registerCb, badCb)\n",
        "cannot be tracked",
    ),
    (
        "registrar_extern_div_list",
        "let r = registerList(extDivergingList)\n",
        "may run forever",
    ),
];

const PURE_REGISTRAR_CONTROLS: &str = "\
module Hooks {
  export fn install(cb) = registerCb(cb)
}
fn pureList() = [1, 2]
fn main() = {
  let a = registerCb(cb: goodCb)
  let b = Hooks::install(goodCb)
  let c = registerList(pureList)
  print(\"${a}:${b}:${c}\")
}
";

const OPTIONAL_FIELD_ROW_RUN: &str = "\
type Hook = { step: Option<fn(int) -> int> ![] }
type Switch = { run: fn(int) -> int ![] }
fn pick(flag: bool) = Switch { run: if flag { fn(x) => wrapAdd(x, 1) } else { fn(x) => wrapAdd(x, 2) } }
fn main() = {
    let hooks = map(range(0, 2), fn(i) => if i == 0 {
        Hook { step: Some { value: fn(x) => wrapAdd(x, 40) } }
    } else {
        Hook { step: None }
    })
    let total = fold(hooks, 0, fn(acc, h) => match h.step {
        Some { value: f } => wrapAdd(acc, f(2))
        None => acc
    })
    let picked = wrapAdd(pick(true).run(10), pick(false).run(10))
    print(\"${total}:${picked}\")
}
";

const OPTIONAL_FIELD_ROW_BAD: &str = "\
effect Alarm { ring: fn() -> int }
type Hook = { step: Option<fn(int) -> int> ![] }
let bad = Hook { step: Some { value: fn(x) => wrapAdd(x, perform Alarm.ring()) } }
";

const NAMESPACE_REDUNDANT: &str = "\
namespace Demo {
    fn greet(name: string) -> string = \"hi \" + name
    fn other(n) = wrapAdd(n, 1)
    let answer = greet(\"world\")
}
";

const CAPABILITY_ESCAPE_CASES: [(&str, &str); 2] = [
    (
        "cap_escape_type_apply",
        "effect Tag { tag: fn() -> int }\n\
         fn id<T>(x: T) -> T = x\n\
         let leak = { handle Tag as cap { tag => 1 }\n id<any>(cap) }\n",
    ),
    (
        "cap_escape_perform",
        "effect Tag { tag: fn() -> int }\n\
         effect Sink { put: fn(any) -> int }\n\
         let _ = { handle Sink { put _ => 0 }\n\
                   handle Tag as cap { tag => 1 }\n\
                   perform Sink.put(cap) }\n",
    ),
];

#[test]
fn forwarded_and_named_c_callback_registrars_enforce_boundary_rules() {
    for (name, body, expected) in REJECTED_REGISTRAR_CASES {
        let source = format!("{REGISTRAR_HEADER}{body}");
        run_source(name, &source, &["--check"]).expect_rejected(&[expected]);
    }
}

#[test]
fn direct_and_qualified_c_callback_registrars_accept_pure_total_callbacks() {
    let source = format!("{REGISTRAR_HEADER}{PURE_REGISTRAR_CONTROLS}");
    run_source("registrar_pure_controls", &source, &["--check"]).expect_stdout(0, &[], &[]);
    let total_ext = format!("{REGISTRAR_HEADER}let r = registerList(extTotalList)\n");
    let out = run_source("registrar_extern_total_list", &total_ext, &["--check"]);
    assert!(
        !out.stderr.contains("may run forever"),
        "total extern callback must not report div: {}",
        out.stderr
    );
}

#[test]
fn optional_field_rows_and_joined_closure_fields_run_and_reject_soundly() {
    run_source(
        "optional_field_row_run",
        OPTIONAL_FIELD_ROW_RUN,
        &["--run", "--quiet"],
    )
    .expect_stdout(0, &["42:23\n"], &[]);
    run_source(
        "optional_field_row_bad",
        OPTIONAL_FIELD_ROW_BAD,
        &["--check"],
    )
    .expect_rejected(&["The field `step` of `Hook` allows only the effects ![]"]);
}

#[test]
fn namespace_redundant_annotations_and_capability_escapes_report_via_cli() {
    run_source(
        "namespace_redundant",
        NAMESPACE_REDUNDANT,
        &["--check", "--warnings-as-errors"],
    )
    .expect_rejected(&["is not needed because Osprey already infers it"]);
    for (name, source) in CAPABILITY_ESCAPE_CASES {
        run_source(name, source, &["--check"]).expect_rejected(&["cap"]);
    }
}
