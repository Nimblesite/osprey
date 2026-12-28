use super::*;
use crate::testutil::bad;

/// Parses `source` and infers it, returning the published `ProgramTypes`.
fn infer(source: &str) -> crate::info::ProgramTypes {
    infer_program(&parse_program(source).program)
}

#[test]
fn testing_builtins_typecheck_and_reject_bad_arity() {
    // [TESTING-BUILTINS] all assertion schemes accept the documented shapes.
    ok("test(\"adds\", fn() => expect(1 + 1, 2))\n\
        test(\"labeled\", fn() => check(\"sum\", 4, 2 + 2))\n\
        test(\"predicates\", fn() => {\n\
          expectTrue(2 < 3)\n\
          expectFalse(3 < 2)\n\
          checkTrue(\"ordered\", 4 <= 4)\n\
          checkFalse(\"different\", 4 == 5)\n\
          expectAll([true, 2 < 3, 4 == 4])\n\
          checkAll(\"batch\", [true, 5 != 6])\n\
        })\n");
    bad_with(
        "expect(1)\n",
        "This call passes 1 argument, but the function takes 2. Pass exactly 2.",
    );
    bad_with("expectTrue(1)\n", "do not match");
    bad_with(
        "checkFalse(true)\n",
        "This call passes 1 argument, but the function takes 2. Pass exactly 2.",
    );
    bad_with("expectAll([true, 1])\n", "do not match");
    ok("checkAll(\"batch\", [true])\n");
    // A non-string test name must not typecheck.
    drop(bad("test(42, fn() => expect(1, 1))\n"));
}

#[test]
fn testing_builtins_are_shadowable_but_others_stay_reserved() {
    // [TESTING-SHADOWING] a user test/expect/check replaces the built-in;
    // every other built-in still rejects redefinition.
    ok("fn check(t: int) -> int = wrapAdd(t, 1)\n\
        fn expect(a: int) -> int = a\n\
        fn test(x: int) -> int = x\n\
        let r = check(expect(test(1)))\n");
    bad_with("fn range(t: int) -> int = t\n", "cannot redefine built-in");
}

#[test]
fn receiver_directed_size_builtins_reject_unsupported_types() {
    // [BUILTIN-COLLECTION-LENGTH] [BUILTIN-COLLECTION-ISEMPTY]
    ok("let xs = [1, 2]\n\
        let scores = { \"alice\": 1 }\n\
        let a = length(\"abc\")\n\
        let b = xs.length()\n\
        let c = scores |> isEmpty\n");
    ok("fn has_bytes(source) = length(source) > 0 && byteLength(source) > 0\n");
    for source in [
        "let n = length(42)\n",
        "let n = isEmpty(false)\n",
        "type R = { value: int }\nlet n = length(R { value: 1 })\n",
        "let n = isEmpty(fn(x) => x)\n",
    ] {
        bad_with(source, "works only on `string`, `List` and `Map` values");
    }
}

#[test]
fn string_conversion_builtins_reject_runtime_handles() {
    // [BUILTIN-PRINT] [BUILTIN-TOSTRING]
    ok("fn noop() -> Unit = sleep(0)\n\
        let a = print(1)\n\
        let b = print(1.5)\n\
        let c = print(true)\n\
        let d = print(\"text\")\n\
        let e = print(noop())\n\
        let f = toString(intDiv(4, 2))\n\
        extern fn textResult() -> Result<string, string>\n\
        let g = print(textResult())\n\
        type R = { value: int }\n\
        let h = toString(R { value: 1 })\n\
        let i = print([1, 2])\n\
        extern fn listed() -> Result<List<int>, R>\n\
        let j = print(listed())\n");
    for source in [
        "type R = { run: fn(int) -> int }\nlet s = toString(R { run: fn(x) => x })\n",
        "let s = print([fn(x) => x + 1])\n",
        "let m = { \"one\": 1 }\nlet s = toString(m)\n",
        "let s = print(fn(x) => x)\n",
        "let s = toString(range(0, 2))\n",
        "let s = print(spawn 1)\n",
        "let c = Channel(1)\nlet s = toString(c)\n",
        "extern fn raw() -> Ptr\nlet s = print(raw())\n",
        "extern fn bad() -> Result<Map<string, int>, string>\nlet s = toString(bad())\n",
        "extern fn bad() -> Result<int, List<Ptr>>\nlet s = print(bad())\n",
    ] {
        bad_with(
            source,
            "a field that can be, such as a number, string or bool.",
        );
    }
}

#[test]
fn runtime_callbacks_use_their_exact_function_types() {
    ok(
        "fn event(pid: int, kind: int, data: string) -> Unit = print(data)\n\
        let process = spawnProcess(\"echo ok\", event)\n\
        let argv = spawnArgv(\"echo\", [\"ok\"], \"\", [\"null\", \"pipe\", \"pipe\"], event)\n\
        fn request(method: string, path: string, headers: string, body: string) -> HttpResponse = HttpResponse { status: 200, headers: headers, contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: body }\n\
        let listening = httpListen(1, request)\n",
    );
    bad_with(
        "fn wrong(pid: int) -> Unit = print(pid)\n\
         let process = spawnProcess(\"echo no\", wrong)\n",
        "These two functions take different numbers of parameters:",
    );
    // [BUILTIN-PROCESS-SPAWN-ARGV] Its callback is the fifth parameter.
    bad_with(
        "fn wrong(pid: int) -> Unit = print(pid)\n\
         let process = spawnArgv(\"echo\", [\"no\"], \"\", [], wrong)\n",
        "These two functions take different numbers of parameters:",
    );
    bad_with(
        "fn wrong(method: string, path: string, headers: string, body: string) = body\n\
         let listening = httpListen(1, wrong)\n",
        "do not match",
    );
}

#[test]
fn declared_typaram_functions_generalize_regardless_of_binding_direction() {
    // Regression lock for the builtin binder-id collision: builtin schemes
    // quantify hand-written Var(0)/Var(1); when the fresh supply also
    // handed out those ids, a var-var unification routed through them made
    // `TypeEnv::free_vars` resolve THROUGH a builtin's binder, and
    // `fn identity<T>(x) -> T = x` silently lost its polymorphism (the
    // failure depended on which side of the unification held the typaram
    // var). All three annotation spellings must stay polymorphic across
    // two instantiations. See `builtins::RESERVED_SCHEME_VARS`.
    ok("fn id1<T>(x: T) -> T = x\n\
        print(\"${id1(5)} ${id1(\"hi\")}\")\n");
    ok("fn id2<T>(x: T) = x\n\
        print(\"${id2(5)} ${id2(\"hi\")}\")\n");
    ok("fn id3<T>(x) -> T = x\n\
        print(\"${id3(5)} ${id3(\"hi\")}\")\n");
    // The HOF shape that first exposed it: a generic fn passed by name to
    // an inferred HOF, applied at two different instantiations.
    ok("fn identity<T>(x: T) -> T = x\n\
        fn apply(f, x) = f(x)\n\
        print(\"${apply(identity, 5)} ${apply(identity, \"hi\")}\")\n");
}

#[test]
fn checker_rejects_each_rule_violation_with_its_pinned_wording() {
    // Each snippet breaks one rule; the loop pins the exact diagnostic the
    // checker must report for it.
    for (source, needle) in [
        // A lambda body runs when called, not where it is written, so the
        // arm's continuation is not live inside it ([EFFECTS-RESUME]).
        (
            "effect E { control op: fn() -> int }\n\
          fn go() -> int !E = perform E.op()\n\
          let r = {\n\
              handle E {\n\
                  op => {\n\
                      let f = |x| => resume(x)\n\
                      f(9)\n\
                  }\n\
              }\n\
              go()\n\
          }\n",
            "a lambda body and a `spawn` body run elsewhere, so they cannot resume",
        ),
        (
            "fn main() -> Unit = {\n  neverDeclared = 100\n}\n",
            "assignment to undeclared `neverDeclared`",
        ),
        (
            "fn validate(value) = true\n\
          type Item = { value: int } where validate\n",
            "validated record `where` is not supported",
        ),
    ] {
        bad_with(source, needle);
    }
}

#[test]
fn extern_declarations_register_signatures() {
    // An `extern fn` exercises `collect_extern`, `record_fn_params` over
    // `ExternParameter`, and the published signature used at the call site.
    ok("extern fn c_add(a: int, b: int) -> int\n\
        fn use_it() -> int = c_add(1, 2)\n");
    // An extern with no declared return type defaults to Unit.
    ok("extern fn c_log(msg: string)\n\
        fn use_log() -> Unit = c_log(\"x\")\n");
}

#[test]
fn infer_program_publishes_functions_and_unions() {
    let info = infer(
        "type Color = Red | Green\n\
         fn dbl(x: int) -> int = x * 2\n\
         let g = fn(n) => n + 1\n\
         let n = dbl(21)\n",
    );
    // Resolved function signatures and union tags are published.
    assert!(info.functions.contains_key("dbl"));
    assert_eq!(
        info.unions.get("Color").map(Vec::len),
        Some(2),
        "Color variants published"
    );
    // The lambda's resolved type is published keyed by source position.
    assert!(!info.lambdas.is_empty(), "lambda type published");
    // The unannotated `let n = dbl(21)` resolves to `int`, published by
    // position. Implements [LSP-HOVER-VARIABLES]
    assert!(
        info.lets.values().any(|t| t.to_string() == "int"),
        "let type published: {:?}",
        info.lets
    );
}

/// Two functions a frontend made at one place: the backend finds a function's
/// type by its place, so where the two differ it finds an open one and refuses.
#[test]
fn functions_of_different_types_at_one_place_have_no_type_there() {
    let places = |second: &str| {
        let source = format!("let a = fn(n: int) => n + 1\nlet b = {second}\n");
        let mut program = parse_program(&source).program;
        for statement in &mut program.statements {
            if let Stmt::Let {
                value: Expr::Lambda { position, .. },
                ..
            } = statement
            {
                *position = Some(osprey_ast::Position { line: 1, column: 8 });
            }
        }
        let shown = infer_program(&program);
        let types: Vec<_> = shown.lambdas.values().map(ToString::to_string).collect();
        types
    };
    assert_eq!(places("fn(n: int) => n * 2"), ["(int) -> int"]);
    let shared = places("fn(s: string) => s");
    assert_eq!(shared.len(), 1, "{shared:?}");
    assert!(!shared.concat().contains("->"), "{shared:?}");
}

/// #340: a generic constructor written without its arguments takes fresh ones
/// wherever it is written (a parameter, a return, a function type, a type
/// argument), so each use instantiates it. Nullary, a `Fiber`
/// carried no result type and codegen could not lay the program out.
#[test]
fn constructors_written_without_arguments_take_fresh_ones() {
    let info = infer(
        "fn work() = 7\n\
         fn first(fib: Fiber) = await(fib)\n\
         fn through(f: fn(Fiber) -> int, fib: Fiber) = f(fib)\n\
         fn many(fibers: List<Fiber>) = listLength(fibers)\n\
         fn spawned() -> Fiber = spawn work()\n\
         let a = first(spawn work())\n\
         let b = through(first, spawn work())\n\
         let d = many([spawn work()])\n\
         let e = first(spawned())\n",
    );
    let ints = info
        .lets
        .values()
        .filter(|t| t.to_string() == "int")
        .count();
    assert_eq!(ints, 4, "every use reads an int: {:?}", info.lets);
    for name in ["first", "through", "many", "spawned"] {
        let shown = info
            .functions
            .get(name)
            .map_or_else(String::new, |(params, ret)| {
                let params: Vec<String> = params.iter().map(ToString::to_string).collect();
                format!("{} -> {ret}", params.join(", "))
            });
        assert!(
            shown.contains("Fiber<"),
            "{name} keeps a fiber argument: {shown}"
        );
    }
}

#[test]
fn conflicting_effect_site_keys_are_dropped() {
    // Two sites sharing one (line, column) key with DIFFERENT resolutions
    // (string-interpolation fragments re-parse at fragment-relative
    // positions) must both be dropped; agreeing duplicates are kept.
    // Implements [EFFECTS-GENERIC-INSTANTIATION].
    use crate::info::PerformSite;
    use crate::ty::Type;
    let site = |t: Type| PerformSite {
        op: crate::info::OpType {
            params: Vec::new(),
            ret: t.clone(),
            mode: osprey_ast::OperationMode::default(),
        },
        effect_args: vec![t],
    };
    let entries = vec![
        ((1, 0), site(Type::int())),
        ((1, 0), site(Type::string())),
        ((1, 0), site(Type::int())),
        ((2, 4), site(Type::bool())),
        ((3, 1), site(Type::unit())),
        ((3, 1), site(Type::unit())),
    ];
    let out = crate::check::dedupe_sites(entries.into_iter());
    assert!(!out.contains_key(&(1, 0)), "conflicted key must be dropped");
    assert!(out.contains_key(&(2, 4)));
    assert!(out.contains_key(&(3, 1)), "agreeing duplicates are kept");
}

#[test]
fn single_variant_same_name_type_is_a_record() {
    // `type Foo = Foo` is the single-variant record form (`is_record`); using
    // the bare name is a record value, and `infer_program` publishes it.
    let info = infer("type Foo = Foo\nlet x = Foo\n");
    let foo = info.ctors.get("Foo").expect("Foo ctor published");
    assert!(foo.owner_is_record);
}

#[test]
fn duplicate_definitions_are_rejected_in_every_declaration_order() {
    // A second declaration must not silently republish a different ABI under
    // one symbol: fn→extern and extern→fn agree, and a repeated extern is a
    // duplicate too.
    for source in [
        "extern fn dup() -> Unit\nfn dup() = 1\n",
        "fn dup() = 1\nextern fn dup() -> Unit\n",
        "extern fn dup() -> Unit\nextern fn dup() -> int\n",
    ] {
        let errs = check(source);
        let duplicates = errs
            .iter()
            .filter(|e| e.message == "duplicate definition `dup`")
            .count();
        assert_eq!(duplicates, 1, "{source}: {errs:?}");
    }
    let clean = check("extern fn first() -> Unit\nfn second() = 1\n");
    assert!(clean.is_empty(), "distinct names must typecheck: {clean:?}");
}
