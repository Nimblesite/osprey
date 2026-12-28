# osprey: flavor=python
"""Loaded translation use cases for @osprey/ir-lean ([IR-LEAN-TRANSLATE],
[PROOF-COVERAGE-IR]): every operation and terminator the LlvmSubset models,
each refusal the translator names, the module's function selection, declared
externs, signature names and coverage rows. Each case is MLIR generic syntax as
`mlir-translate --import-llvm | mlir-opt --mlir-print-op-generic` prints the
compiler's own IR, and each expectation is what the translator prints for it;
the IR to Lean proof gates (`scripts/proof/*-ir-lean.sh`) check that output
against Osprey's proof kernel."""
from ir_lean import Emit, Floats, Ops, Promises, Types
from ir_lean_expected import Expected
from xdsl import Ir

HEADER = ["import ", "/-!", "namespace ", "open ", "end "]
"""The lines every module prints the same way, left out of each expectation."""


def kept(line):
    """Whether `line` says something about this module."""
    return line != "" and not foldList(HEADER, False, lambda hit, prefix: hit or startsWith(line, prefix))


def translated(source, wanted, allow, measure):
    """The module's Lean (or its coverage rows) without the fixed header lines, one ` | ` per line."""
    match Emit.coverage(source, wanted, allow) if measure else Emit.lean_module(source, "T", wanted, allow):
        case Success(value=text):
            return join(filterList(unwrap_or(split(text, "\n"), []), kept), " | ")
        case Error(message=message):
            return f"error {message}"


def shown(result):
    """A translator result as text: its value, or `error` and the reason."""
    match result:
        case Success(value=value):
            return f"{value}"
        case Error(message=message):
            return f"error {message}"


def operation(name, results, operands, types):
    """A bare operation with no properties whose operands and results all have `types`."""
    return Ir.Operation(name=name, results=results, operands=operands, successors=[], properties=[], attributes=[], regions=[], operand_types=types, result_types=types, line=7)


def scope():
    """Two values and one block, for calling the translator's parts directly."""
    return Types.Scope(values=mapSet(mapSet({}, "%a", 0), "%r", 1), consts={}, places={}, blocks=mapSet({}, "^next", 0), funcs={}, globals={})


def direct_cases():
    """The translator's parts on inputs a reader never produces, and unreadable input."""
    expect(translated("not mlir at all", [], False, False), "error line 1: expected an operation name in generic form, found 'not'")
    expect(translated("not mlir at all", [], False, True), "error line 1: expected an operation name in generic form, found 'not'")
    expect(shown(Ops.instr(scope(), operation("llvm.add", ["%r"], ["%a"], [Ir.IntegerType(width=64)]))), "error operand 1 is missing")
    expect(shown(Ops.instr(scope(), operation("llvm.add", ["%r"], ["%a", "%a"], []))), "error type 0 is missing")
    expect(shown(Ops.instr(scope(), operation("llvm.mlir.addressof", [], [], []))), "error operand 0 is missing")
    expect(shown(Ops.instr(scope(), operation("llvm.mlir.zero", ["%r"], [], []))), "error a zero of an aggregate type")
    expect(shown(Ops.term(scope(), operation("llvm.br", [], [], []))), "error operand 0 is missing")
    expect(shown(Ops.term(scope(), operation("llvm.return", [], ["%a"], []))), ret(0))
    expect(shown(Ops.term(scope(), operation("llvm.unreachable", [], [], []))), ".unreachable")
    expect(Ops.is_term(operation("llvm.switch", [], [], [])), True)
    expect(Ops.is_term(operation("llvm.store", [], [], [])), False)
    expect(shown(Types.ty(Ir.LLVMArrayType(size=3, elt=Ir.LLVMStructType(struct_name="", elements=[Ir.IntegerType(width=1)])))), "(.array 3 (.struct [(.int 1)]))")
    expect(shown(Types.ty(Ir.LLVMArrayType(size=3, elt=Ir.UnregisteredAttr(text="f32")))), "error type f32 is outside the subset")
    expect(shown(Types.ty(Ir.LLVMStructType(struct_name="", elements=[Ir.IntegerType(width=8), Ir.UnregisteredAttr(text="bf16")]))), "error type bf16 is outside the subset")
    expect(shown(Types.ty(Ir.UnitAttr())), "error an attribute that is not a first-class type")
    expect(shown(Types.regs(scope(), ["%a", "%missing", "%r"])), "error value %missing is not defined in this function")
    expect(shown(Types.block(scope(), "^next")), "0")
    expect(translated('"builtin.module"() ({ "llvm.func"() <{function_type = !llvm.func<i64 (i64)>, sym_name = "f"}> ({ ^bb0(%a: i64): }) : () -> () }) : () -> ()', [], False, False), "-- @f: REFUSED: block ^bb0 is empty | def fn0 : Func := ⟨[]⟩ | def module : Module := ⟨[fn0]⟩ | def «f» : Nat := 0 | def «f(i64)» : Nat := 0")
    expect(translated('"builtin.module"() ({ "llvm.func"() <{function_type = !llvm.func<i64 (i64)>, sym_name = "ext"}> : () -> () "llvm.func"() <{function_type = !llvm.func<i64 (i64)>, sym_name = "f"}> ({ ^bb0(%a: i64): "llvm.return"(%a) : (i64) -> () }) : () -> () }) : () -> ()', [], True, False), "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | def module : Module := ⟨[fn0]⟩ | def «f» : Nat := 0 | def «f(i64)» : Nat := 0 | def «ext» : Nat := 1")
    expect(listContains(Ops.EXTERNS, "osprey_list_try_get"), True)
    expect(listContains(Ops.EXTERNS, "osprey_list_append_take_owned"), True)
    expect(listContains(Ops.EXTERNS, "osprey_list_append_take_owned_cursor"), True)
    expect(listContains(Ops.EXTERNS, "osprey_list_read_chunk"), True)
    expect(listContains(Ops.EXTERNS, "osp_reuse"), True)
    expect(listContains(Ops.EXTERNS, "osp_reuse_copy"), False)
    return expect(len(Ops.EXTERNS), 29)


def not_integer():
    return "a constant that is not an integer"


def sprintf_shape():
    return "sprintf is only supported as (ptr, ptr, i64)"


RET = '"llvm.return"(%0) : (i64) -> ()'
"""Every single-function case returns its first result."""
PAIR = ["i64 (i64, i64)", "%a: i64, %b: i64", "i64,i64"]
"""The usual signature: two i64 parameters %a and %b."""
CALL = "CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>"
"""The properties every `llvm.call` the compiler emits carries before its callee."""


def func(name, sig, args, body):
    """One `llvm.func` whose entry block takes `args` and runs `body`."""
    return '"llvm.func"() <{function_type = !llvm.func<' + sig + '>, sym_name = "' + name + '"}> ({ ^bb0(' + args + "): " + body + " }) : () -> ()"


def declare(name):
    """A bodyless `llvm.func` declaration of `name`."""
    return '"llvm.func"() <{function_type = !llvm.func<i64 (i64)>, linkage = #llvm.linkage<external>, sym_name = "' + name + '", sym_visibility = "private"}> ({ }) : () -> ()'


def module(funcs):
    """A module holding `funcs`."""
    return '"builtin.module"() ({ ' + join(funcs, " ") + " }) : () -> ()"


def lean(body, shape):
    """The translation of one function `f` with signature `shape` running `body`."""
    return translated(module([func("f", unwrap_or(listGet(shape, 0), ""), unwrap_or(listGet(shape, 1), ""), body)]), [], False, False)


def names(spelled):
    """The module and name lines of a one-function module whose signature is spelled `spelled`."""
    return f"def module : Module := ⟨[fn0]⟩ | def «f» : Nat := 0 | def «f({spelled})» : Nat := 0"


def accepted(params, instrs, term, shape):
    """What a translated function `f` prints."""
    return f"/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[{params}], [{join(instrs, ', |     ')}], |     {term}⟩]⟩ | " + names(unwrap_or(listGet(shape, 2), ""))


def refused(reason, shape):
    """What a refused function `f` prints."""
    return f"-- @f: REFUSED: line 1: {reason} | def fn0 : Func := ⟨[]⟩ | " + names(unwrap_or(listGet(shape, 2), ""))


def each(items, actual, wanted):
    """Every item's translation against its expectation, all at once."""
    return expect(join(mapList(items, actual), "\n"), join(mapList(items, wanted), "\n"))


def ret(n):
    """A return of value number `n`."""
    return f".ret (some {n})"


def part(row, i):
    """Column `i` of a table row."""
    return unwrap_or(listGet(row, i), "")


def cast_shape(row):
    """The signature of a function that casts its one parameter as `row` says."""
    return [part(row, 2) + " (" + part(row, 1) + ")", "%a: " + part(row, 1), part(row, 5)]


def compare(n):
    """A function comparing its parameters under predicate number `n`."""
    return lean('%0 = "llvm.icmp"(%a, %b) <{predicate = ' + toString(n) + ' : i64}> : (i64, i64) -> i1 "llvm.return"(%0) : (i1) -> ()', PAIR)


POINTER = ["ptr (ptr)", "%p: !llvm.ptr", "ptr"]
"""A function from an address to an address."""
READER = ["i64 (ptr)", "%p: !llvm.ptr", "ptr"]
"""A function from an address to a number."""
RMW = ["i64 (ptr, i64)", "%p: !llvm.ptr, %v: i64", "ptr,i64"]
"""A pointer and the value an atomicrmw combines into it."""


def atomic(n):
    """A function doing atomicrmw operation number `n`."""
    return lean('%0 = "llvm.atomicrmw"(%p, %v) <{alignment = 8 : i64, bin_op = ' + toString(n) + ' : i64, ordering = 6 : i64}> : (!llvm.ptr, i64) -> i64 ' + RET, RMW)


def copied_cases():
    """An argument passed as a copy: the callee may write to it and the caller must not see that."""
    reason = "an argument passed as a copy (byval) is outside the subset"
    each(["llvm.byval", "llvm.inalloca", "llvm.preallocated"], lambda kind: lean('%0 = "llvm.call"(%p) <{arg_attrs = [{llvm.align = 8 : i64, ' + kind + ' = i64}], ' + CALL + ', callee = @f}> : (!llvm.ptr) -> i64 ' + RET, READER), lambda _: refused(reason, READER))
    expect(join(mapList([Ir.ArrayAttr(data=[Ir.UnitAttr()]), Ir.UnitAttr()], lambda attrs: shown(Promises.shared(promising("call", "arg_attrs", attrs)))), "|"), "|")
    kept_apart = '"llvm.func"() <{arg_attrs = [{}, {llvm.byval = i64}], function_type = !llvm.func<i64 (i64, ptr)>, sym_name = "f"}> ({ ^bb0(%a: i64, %p: !llvm.ptr): "llvm.return"(%a) : (i64) -> () }) : () -> ()'
    expect(translated(module([kept_apart]), [], False, False), "-- @f: REFUSED: " + reason + " | def fn0 : Func := ⟨[]⟩ | " + names("i64,ptr"))


def binary_cases():
    """Every binary operation, then one outside the subset."""
    kinds = ["add", "sub", "mul", "and", "or", "xor", "shl", "lshr", "ashr", "srem", "udiv", "urem"]
    each(kinds, lambda k: lean('%0 = "llvm.' + k + '"(%a, %b) : (i64, i64) -> i64 ' + RET, PAIR), lambda k: accepted("0, 1", [f".bin 2 .{k} (.int 64) 0 1"], ret(2), PAIR))
    expect(lean('%0 = "llvm.sdiv"(%a, %b) : (i64, i64) -> i64 ' + RET, PAIR), accepted("0, 1", [".bin 2 .sdiv (.int 64) 0 1"], ret(2), PAIR))
    expect(lean('%0 = "llvm.sdiv"(%a, %b) <{isExact}> : (i64, i64) -> i64 ' + RET, PAIR), refused("a sdiv with isExact is outside the subset", PAIR))
    expect(lean('%0 = "llvm.lshr"(%a, %b) <{isExact}> : (i64, i64) -> i64 ' + RET, PAIR), refused("a lshr with isExact is outside the subset", PAIR))
    expect(lean('%0 = "llvm.ashr"(%a, %b) <{isExact}> : (i64, i64) -> i64 ' + RET, PAIR), refused("a ashr with isExact is outside the subset", PAIR))
    expect(lean('%0 = "llvm.udiv"(%a, %b) <{isExact}> : (i64, i64) -> i64 ' + RET, PAIR), refused("a udiv with isExact is outside the subset", PAIR))
    expect(lean('%0 = "llvm.intr.uadd.sat"(%a, %b) : (i64, i64) -> i64 ' + RET, PAIR), accepted("0, 1", [".bin 2 .uaddSat (.int 64) 0 1"], ret(2), PAIR))
    return expect(lean('%0 = "llvm.intr.ushl.sat"(%a, %b) : (i64, i64) -> i64 ' + RET, PAIR), refused("operation llvm.intr.ushl.sat is outside the subset", PAIR))


def flagged(kind, number):
    """A function doing the binary operation `kind` with overflow flags `number`."""
    return lean('%0 = "llvm.' + kind + '"(%a, %b) <{overflowFlags = ' + toString(number) + " : i32}> : (i64, i64) -> i64 " + RET, PAIR)


def narrowed(number):
    """A function truncating its i64 parameter with overflow flags `number`."""
    return lean('%0 = "llvm.trunc"(%a) <{overflowFlags = ' + toString(number) + ' : i32}> : (i64) -> i8 "llvm.return"(%0) : (i8) -> ()', NARROW)


NARROW = ["i8 (i64)", "%a: i64", "i64"]
"""A function from i64 to i8."""
RETURN_A = '"llvm.return"(%a) : (i64) -> ()'
"""Returns the first parameter."""
WRAPS = ["", "true false", "false true", "true true"]
"""How the Lean text spells overflow flags 0 to 3: `nsw` first, then `nuw`."""


def promise_cases():
    """[IR-LEAN-POISON] A flag reaches the Lean instruction or the operation is refused."""
    each(["add", "sub", "mul", "shl"], lambda k: flagged(k, 0), lambda k: accepted("0, 1", [f".bin 2 .{k} (.int 64) 0 1"], ret(2), PAIR))
    forEachList([1, 2, 3], lambda n: each(["add", "sub", "mul", "shl"], lambda k: flagged(k, n), lambda k: accepted("0, 1", [f".binNoWrap 2 .{k} {part(WRAPS, n)} (.int 64) 0 1"], ret(2), PAIR)))
    each([1, 2, 3], narrowed, lambda n: accepted("0", [f".truncNoWrap 1 {part(WRAPS, n)} (.int 64) 0 (.int 8)"], ret(1), NARROW))
    expect(narrowed(0), accepted("0", [".cast 1 .trunc (.int 64) 0 (.int 8)"], ret(1), NARROW))
    expect(flagged("xor", 1), refused("a xor that promises not to wrap is outside the subset", PAIR))
    expect(flagged("add", 4), refused("overflow flags 4 are outside the subset", PAIR))
    expect(lean('%0 = "llvm.or"(%a, %b) <{isDisjoint}> : (i64, i64) -> i64 ' + RET, PAIR), accepted("0, 1", [".orDisjoint 2 (.int 64) 0 1"], ret(2), PAIR))
    expect(lean('%0 = "llvm.xor"(%a, %b) <{isDisjoint}> : (i64, i64) -> i64 ' + RET, PAIR), refused("a xor with isDisjoint is outside the subset", PAIR))
    expect(lean('%c = "llvm.trunc"(%a) : (i64) -> i32 %0 = "llvm.zext"(%c) <{nonNeg}> : (i32) -> i64 ' + RET, PAIR), refused("a zext with nonNeg is outside the subset", PAIR))
    expect(address_flags(0), accepted("0", [".gep 1 (.int 64) 0 [.const 1]"], ret(1), POINTER))
    each([3, 7], address_flags, lambda _n: accepted("0", [".gepInbounds 1 (.int 64) 0 [.const 1]"], ret(1), POINTER))
    each([1, 2, 4], address_flags, lambda n: refused(f"address flags {n} are outside the subset", POINTER))
    expect(field("!llvm.struct<(i64, ptr)>", "0, 1"), global_field("(.struct [(.int 64), .ptr]) 0 [.const 0, .const 1]"))
    expect(field("i8", "8"), global_field("(.int 8) 0 [.const 8]"))
    expect(lean(marked("samesign.i64", "%a, %b", "(i64, i64)") + RET, PAIR), accepted("0, 1", [".sameSign 2 (.int 64) 0 1"], ret(2), PAIR))
    limits = '%l = "llvm.mlir.constant"() <{value = -2 : i64}> : () -> i64 %h = "llvm.mlir.constant"() <{value = 5 : i64}> : () -> i64 '
    expect(lean(limits + marked("range.i64", "%a, %l, %h", "(i64, i64, i64)") + RET, PAIR), accepted("0, 1", [".const 2 (-2)", ".const 3 5", ".inRange 4 (.int 64) 0 (-2) 5"], ret(4), PAIR))
    expect(lean(marked("range.i64", "%a, %a, %b", "(i64, i64, i64)") + RETURN_A, PAIR), refused("a range whose ends are not constants", PAIR))
    expect(lean(marked("later.i64", "%a", "(i64)") + RETURN_A, PAIR), refused("promise later is outside the subset", PAIR))
    return expect(translated(module([declare("osprey.promise.samesign.i64"), declare("ext"), func("f", part(PAIR, 0), part(PAIR, 1), marked("samesign.i64", "%a, %b", "(i64, i64)") + RET)]), [], True, True), "IR-LEAN-COVERAGE\t1\t1\tf\tf(i64,i64)")


def address_flags(number):
    """A function stepping its pointer by one word with `noWrapFlags` `number`."""
    return lean('%0 = "llvm.getelementptr"(%p) <{elem_type = i64, noWrapFlags = ' + toString(number) + ' : i32, rawConstantIndices = array<i32: 1>}> : (!llvm.ptr) -> !llvm.ptr "llvm.return"(%0) : (!llvm.ptr) -> ()', POINTER)


def field(elem, at):
    """A function answering an `inbounds` address into the global `g`, a struct of a word and a pointer."""
    glob = '"llvm.mlir.global"() <{sym_name = "g", global_type = !llvm.struct<(i64, ptr)>}> ({}) : () -> () '
    return translated(module([glob + func("f", "ptr ()", "", '%g = "llvm.mlir.addressof"() <{global_name = @g}> : () -> !llvm.ptr %0 = "llvm.getelementptr"(%g) <{elem_type = ' + elem + ", noWrapFlags = 3 : i32, rawConstantIndices = array<i32: " + at + '>}> : (!llvm.ptr) -> !llvm.ptr "llvm.return"(%0) : (!llvm.ptr) -> ()')]), [], False, False)


def global_field(address):
    """What `field` prints when its address, after the global's type, is `address`."""
    return "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[], [.const 0 65536, |     .gepInGlobal 1 (.struct [(.int 64), .ptr]) " + address + "], |     .ret (some 1)⟩]⟩ | def module : Module := ⟨[fn0]⟩ | def «f» : Nat := 0 | def «f()» : Nat := 0 | abbrev «global:g» : Int := 65536"


def marked(name, arguments, types):
    """A marker call as `scripts/proof/ir-import.sh` writes it, binding `%0`."""
    return '%0 = "llvm.call"(' + arguments + ") <{" + CALL + ", callee = @osprey.promise." + name + "}> : " + types + " -> i64 "


def cast_cases():
    """Every cast, each between the types the compiler casts between."""
    casts = [["bitcast", "!llvm.ptr", "!llvm.ptr", ".ptr", ".ptr", "ptr"], ["ptrtoint", "!llvm.ptr", "i64", ".ptr", "(.int 64)", "ptr"], ["inttoptr", "i64", "!llvm.ptr", "(.int 64)", ".ptr", "i64"], ["zext", "i1", "i64", "(.int 1)", "(.int 64)", "i1"], ["sext", "i8", "i64", "(.int 8)", "(.int 64)", "i8"], ["trunc", "i64", "i32", "(.int 64)", "(.int 32)", "i64"]]
    return each(casts, lambda c: lean('%0 = "llvm.' + part(c, 0) + '"(%a) : (' + part(c, 1) + ") -> " + part(c, 2) + ' "llvm.return"(%0) : (' + part(c, 2) + ") -> ()", cast_shape(c)), lambda c: accepted("0", [f".cast 1 .{part(c, 0)} {part(c, 3)} 0 {part(c, 4)}"], ret(1), cast_shape(c)))


def icmp_cases():
    """Every predicate the subset names, one past them, and none."""
    predicates = ["eq", "ne", "slt", "sle", "sgt", "sge", "ult", "ule", "ugt", "uge"]
    each(toList(range(0, 10)), compare, lambda n: accepted("0, 1", [f".icmp 2 .{unwrap_or(listGet(predicates, n), '')} (.int 64) 0 1"], ret(2), PAIR))
    expect(compare(10), refused("an icmp whose predicate 10 is outside the subset", PAIR))
    fpair = ["f64 (f64, f64)", "%a: f64, %b: f64", "other,other"]
    expect(lean('%0 = "llvm.fcmp"(%a, %b) <{predicate = 1 : i64}> : (f64, f64) -> i1 %1 = "llvm.frem"(%a, %b) : (f64, f64) -> f64 "llvm.return"(%1) : (f64) -> ()', fpair), accepted("0, 1", [".fcmp 2 .oeq .f64 0 1", ".frem 3 .f64 0 1"], ret(3), fpair))
    f32pair = ["f32 (f32, f32)", "%a: f32, %b: f32", "other,other"]
    expect(lean('%0 = "llvm.fcmp"(%a, %b) <{predicate = 1 : i64}> : (f32, f32) -> i1 "llvm.return"(%a) : (f32) -> ()', f32pair), refused("fcmp is only supported on f64", f32pair))
    expect(lean('%0 = "llvm.frem"(%a, %b) : (f32, f32) -> f32 "llvm.return"(%a) : (f32) -> ()', f32pair), refused("frem is only supported on f64", f32pair))
    return expect(lean('%0 = "llvm.icmp"(%a, %b) : (i64, i64) -> i1 "llvm.return"(%a) : (i64) -> ()', PAIR), refused("an icmp without a predicate", PAIR))


def constant_cases():
    """Integer, zero and address constants, and the constants outside the subset."""
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 7 : i64}> : () -> i64 %1 = "llvm.mlir.constant"() <{value = -3 : i64}> : () -> i64 %2 = "llvm.mlir.constant"() <{value = 0 : i32}> : () -> i32 "llvm.return"(%1) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 7", ".const 3 (-3)", ".const 4 0"], ret(3), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 0.000000e+00 : f64}> : () -> f64 %1 = "llvm.mlir.constant"() <{value = -0.000000e+00 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 0", ".const 3 (-9223372036854775808)"], ret(0), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 1.5 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 5.000000e+00 : f64}> : () -> f64 %1 = "llvm.mlir.constant"() <{value = 2.000000e+00 : f64}> : () -> f64 %2 = "llvm.mlir.constant"() <{value = 1.000000e+00 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 4617315517961601024", ".const 3 4611686018427387904", ".const 4 4607182418800017408"], ret(0), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = -2.000000e+00 : f64}> : () -> f64 %1 = "llvm.mlir.constant"() <{value = 1.250000e+02 : f64}> : () -> f64 %2 = "llvm.mlir.constant"() <{value = 9.007199254740991e+15 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 (-4611686018427387904)", ".const 3 4638496509959077888", ".const 4 4845873199050653695"], ret(0), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 1.250000e+01 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 9.007199254740992e+15 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 1.000000e+300 : f64}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = 0.0 : f32}> : () -> f32 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = "x"}> : () -> i64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() <{value = "x"}> : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.constant"() : () -> f64 "llvm.return"(%a) : (i64) -> ()', PAIR), refused(not_integer(), PAIR))
    expect(lean('%0 = "llvm.mlir.zero"() : () -> !llvm.ptr %1 = "llvm.mlir.zero"() : () -> i64 %2 = "llvm.mlir.zero"() : () -> f64 "llvm.return"(%1) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 0", ".const 3 0", ".const 4 0"], ret(3), PAIR))
    expect(lean('%0 = "llvm.mlir.zero"() : () -> !llvm.struct<(i64, i64)> "llvm.return"(%a) : (i64) -> ()', PAIR), refused("a zero of an aggregate type", PAIR))
    expect(lean('%0 = "llvm.mlir.addressof"() <{global_name = @g}> : () -> !llvm.ptr "llvm.return"(%a) : (i64) -> ()', PAIR), refused("symbol @g is not declared in this module", PAIR))
    expect(lean('%0 = "llvm.mlir.addressof"() : () -> !llvm.ptr "llvm.return"(%a) : (i64) -> ()', PAIR), refused("an addressof without global_name", PAIR))
    expect(lean('%0 = "llvm.mlir.addressof"() <{global_name = @f}> : () -> !llvm.ptr "llvm.return"(%a) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 0"], ret(0), PAIR))
    return expect(translated('"builtin.module"() ({ "llvm.mlir.global"() <{sym_name = "g", global_type = i64}> ({}) : () -> () "llvm.func"() <{function_type = !llvm.func<i64 (i64)>, sym_name = "f"}> ({ ^bb0(%a: i64): %0 = "llvm.mlir.addressof"() <{global_name = @g}> : () -> !llvm.ptr "llvm.return"(%a) : (i64) -> () }) : () -> () }) : () -> ()', [], False, False), "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[0], [.const 1 65536], |     .ret (some 0)⟩]⟩ | def module : Module := ⟨[fn0]⟩ | def «f» : Nat := 0 | def «f(i64)» : Nat := 0 | abbrev «global:g» : Int := 65536")


def memory_cases():
    """Allocation, stores, loads and address arithmetic, with every refusal."""
    one = '%c = "llvm.mlir.constant"() <{value = 1 : i32}> : () -> i32 '
    pointer = ["i64 (ptr)", part(POINTER, 1), "ptr"]
    expect(lean(one + '%p = "llvm.alloca"(%c) <{alignment = 8 : i64, elem_type = i64}> : (i32) -> !llvm.ptr "llvm.store"(%a, %p) <{alignment = 8 : i64, ordering = 0 : i64}> : (i64, !llvm.ptr) -> () %0 = "llvm.load"(%p) <{alignment = 8 : i64, ordering = 0 : i64}> : (!llvm.ptr) -> i64 ' + RET, PAIR), accepted("0, 1", [".const 2 1", ".alloca 3 (.int 64)", ".store (.int 64) 0 3", ".load 4 (.int 64) 3"], ret(4), PAIR))
    expect(lean(one + '%p = "llvm.alloca"(%c) <{alignment = 8 : i64, elem_type = !llvm.struct<(i64, i8, ptr)>}> : (i32) -> !llvm.ptr %q = "llvm.alloca"(%c) <{alignment = 8 : i64, elem_type = !llvm.array<4 x i64>}> : (i32) -> !llvm.ptr "llvm.return"(%a) : (i64) -> ()', PAIR), accepted("0, 1", [".const 2 1", ".alloca 3 (.struct [(.int 64), (.int 8), .ptr])", ".alloca 4 (.array 4 (.int 64))"], ret(0), PAIR))
    each(["2", "%a"], lambda count: lean(('%c = "llvm.mlir.constant"() <{value = 2 : i32}> : () -> i32 %p = "llvm.alloca"(%c)' if count == "2" else '%p = "llvm.alloca"(%a)') + ' <{alignment = 8 : i64, elem_type = i64}> : (' + ("i32" if count == "2" else "i64") + ') -> !llvm.ptr "llvm.return"(%a) : (i64) -> ()', PAIR), lambda _count: refused("an alloca whose element count is not the constant 1", PAIR))
    expect(lean('%0 = "llvm.load"(%p) <{alignment = 8 : i64, ordering = 0 : i64}> : (!llvm.ptr) -> f32 "llvm.return"(%p) : (!llvm.ptr) -> ()', pointer), refused("type f32 is outside the subset", pointer))
    expect(lean('%0 = "llvm.load"(%p) <{alignment = 8 : i64, ordering = 0 : i64}> : (!llvm.ptr) -> f64 "llvm.return"(%p) : (!llvm.ptr) -> ()', pointer), accepted("0", [".load 1 .f64 0"], ret(0), pointer))
    wide = ["ptr (ptr, i128)", "%p: !llvm.ptr, %w: i128", "ptr,i128"]
    each(["i128", "i24"], lambda t: lean('"llvm.store"(%w, %p) <{alignment = 8 : i64, ordering = 0 : i64}> : (' + t + ', !llvm.ptr) -> () "llvm.return"(%p) : (!llvm.ptr) -> ()', wide), lambda t: refused(f"an {t} in memory is outside the subset", wide))
    each(["!llvm.array<2 x i128>", "!llvm.struct<(i64, i128)>"], lambda t: lean('%0 = "llvm.getelementptr"(%p) <{elem_type = ' + t + ', noWrapFlags = 0 : i32, rawConstantIndices = array<i32: 1>}> : (!llvm.ptr) -> !llvm.ptr "llvm.return"(%0) : (!llvm.ptr) -> ()', wide), lambda _t: refused("an i128 in memory is outside the subset", wide))
    expect(lean('%0 = "llvm.add"(%w, %w) : (i128, i128) -> i128 "llvm.return"(%p) : (!llvm.ptr) -> ()', wide), accepted("0, 1", [".bin 2 .add (.int 128) 1 1"], ret(0), wide))
    indexed = ["ptr (ptr, i32)", "%p: !llvm.ptr, %i: i32", "ptr,i32"]
    expect(lean('%0 = "llvm.getelementptr"(%p, %i) <{elem_type = !llvm.struct<(i64, i8, ptr)>, noWrapFlags = 0 : i32, rawConstantIndices = array<i32: -2147483648, 1>}> : (!llvm.ptr, i32) -> !llvm.ptr %1 = "llvm.getelementptr"(%p) <{elem_type = i64, noWrapFlags = 0 : i32, rawConstantIndices = array<i32: -3>}> : (!llvm.ptr) -> !llvm.ptr "llvm.return"(%0) : (!llvm.ptr) -> ()', indexed), accepted("0, 1", [".gep 2 (.struct [(.int 64), (.int 8), .ptr]) 0 [.reg 1, .const 1]", ".gep 3 (.int 64) 0 [.const (-3)]"], ret(2), indexed))
    expect(lean('%0 = "llvm.getelementptr"(%p) <{elem_type = i64, noWrapFlags = 0 : i32}> : (!llvm.ptr) -> !llvm.ptr "llvm.return"(%0) : (!llvm.ptr) -> ()', pointer), refused("a getelementptr without rawConstantIndices", pointer))
    slot = one + '%p = "llvm.alloca"(%c) <{alignment = 8 : i64, elem_type = i64}> : (i32) -> !llvm.ptr '
    expect(lean(slot + '"llvm.intr.lifetime.start"(%p) <{size = 8 : i64}> : (!llvm.ptr) -> () "llvm.intr.lifetime.end"(%p) <{size = 8 : i64}> : (!llvm.ptr) -> () %0 = "llvm.intr.threadlocal.address"(%p) : (!llvm.ptr) -> !llvm.ptr ' + RET, PAIR), accepted("0, 1", [".const 2 1", ".alloca 3 (.int 64)", ".lifetime 3 8 true", ".lifetime 3 8 false", ".cast 4 .bitcast .ptr 3 .ptr"], ret(4), PAIR))
    expect(lean(slot + '"llvm.intr.lifetime.start"(%p) : (!llvm.ptr) -> () ' + RET, PAIR), refused("a lifetime marker that names no size", PAIR))
    noted = Emit.lean_module(module([func("f", "i32 ()", "", one + '"llvm.return"(%c) : (i32) -> ()'), declare("osprey.assumed.loops_end")]), "T", [], True)
    return expect([contains(shown(noted), "ASSUMED, not checked (scripts/proof/ir-import.sh): loops_end."), contains(shown(noted), "«osprey.assumed")], [True, False])


def overflow_cases():
    """Checked arithmetic and both fields of its result, `smax`, and malformed field reads."""
    pair = '%s = "llvm.intr.sadd.with.overflow"(%a, %b) : (i64, i64) -> !llvm.struct<(i64, i1)> '
    each(["sadd", "ssub", "smul"], lambda k: lean('%s = "llvm.intr.' + k + '.with.overflow"(%a, %b) : (i64, i64) -> !llvm.struct<(i64, i1)> %0 = "llvm.extractvalue"(%s) <{position = array<i64: 0>}> : (!llvm.struct<(i64, i1)>) -> i64 %1 = "llvm.extractvalue"(%s) <{position = array<i64: 1>}> : (!llvm.struct<(i64, i1)>) -> i1 ' + RET, PAIR), lambda k: accepted("0, 1", [f".ovf 2 .{k} (.int 64) 0 1", ".extract 3 2 0", ".extract 4 2 1"], ret(3), PAIR))
    expect(lean('%0 = "llvm.intr.smax"(%a, %b) : (i64, i64) -> i64 ' + RET, PAIR), accepted("0, 1", [".bin 2 .smax (.int 64) 0 1"], ret(2), PAIR))
    expect(lean('%0 = "llvm.intr.umax"(%a, %b) : (i64, i64) -> i64 %1 = "llvm.intr.umin"(%a, %b) : (i64, i64) -> i64 ' + RET, PAIR), accepted("0, 1", [".bin 2 .umax (.int 64) 0 1", ".bin 3 .umin (.int 64) 0 1"], ret(2), PAIR))
    expect(lean(pair + '%0 = "llvm.extractvalue"(%s) : (!llvm.struct<(i64, i1)>) -> i64 ' + RET, PAIR), refused("an extractvalue without position", PAIR))
    return expect(lean(pair + '%0 = "llvm.extractvalue"(%s) <{position = array<i64>}> : (!llvm.struct<(i64, i1)>) -> i64 ' + RET, PAIR), refused("an extractvalue with empty position", PAIR))


def aggregate_cases():
    """A word and its flags, filled field by field from an undefined struct, and every struct that is not that."""
    pair = "!llvm.struct<(i64, i1)>"
    start = lambda kind, type_: '%s = "llvm.mlir.' + kind + '"() : () -> ' + type_ + " "
    fill = lambda type_, at: '%t = "llvm.insertvalue"(%s, %a)' + at + " : (" + type_ + ", i64) -> " + type_ + " "
    first = " <{position = array<i64: 0>}>"
    each(["undef", "poison"], lambda kind: lean(start(kind, pair) + fill(pair, first) + '%0 = "llvm.extractvalue"(%t) <{position = array<i64: 0>}> : (' + pair + ") -> i64 " + RET, PAIR), lambda _: accepted("0, 1", [".undef 2", ".insert 3 2 0 0", ".extract 4 3 0"], ret(4), PAIR))
    expect(lean(start("undef", pair) + fill(pair, "") + RET, PAIR), refused("an insertvalue without position", PAIR))
    unfit = ["i64", "!llvm.struct<(i64)>", "!llvm.struct<(i64, i64)>", "!llvm.struct<(i64, i1, i8)>", "!llvm.struct<(i1, i1)>", "!llvm.struct<(ptr, i1)>", "!llvm.struct<(i64, ptr)>"]
    each(unfit, lambda type_: lean(start("undef", type_) + RET, PAIR), lambda _: refused("an undefined value that is not a word and its flags", PAIR))
    checked = '%s = "llvm.intr.sadd.with.overflow"(%a, %b) : (i64, i64) -> !llvm.struct<(i64, i1)> '
    return expect(lean(checked + fill("!llvm.struct<(i64, i64)>", first) + RET, PAIR), refused("an insertvalue into something that is not a word and its flags", PAIR))


def select_cases():
    """`select` and every `atomicrmw` operation, with the one outside the subset."""
    choice = ["i64 (i1, i64, i64)", "%c: i1, %a: i64, %b: i64", "i1,i64,i64"]
    expect(lean('%0 = "llvm.select"(%c, %a, %b) <{fastmathFlags = #llvm.fastmath<none>}> : (i1, i64, i64) -> i64 ' + RET, choice), accepted("0, 1, 2", [".select 3 0 1 2"], ret(3), choice))
    each([0, 1, 2], atomic, lambda n: accepted("0, 1", [f".atomicrmw 2 .{unwrap_or(listGet(['xchg', 'add', 'sub'], n), '')} (.int 64) 0 1"], ret(2), RMW))
    return expect(atomic(3), refused("an atomicrmw whose operation is not xchg, add or sub", RMW))


def call(callee, arg, result):
    """An `llvm.call` of `callee` with one argument, binding `result` when it is not empty."""
    bound = "" if result == "" else result + " = "
    returns = "()" if result == "" else ("!llvm.ptr" if callee == "osp_alloc" else "i64")
    return bound + '"llvm.call"(' + arg + ") <{" + CALL + ", callee = @" + callee + ", operandSegmentSizes = array<i32: 1, 0>}> : (" + ("!llvm.ptr" if arg == "%1" else "i64") + ") -> " + returns + " "


def call_cases():
    """Calls to defined functions, modelled and unmodelled externs, through a pointer, and declared functions."""
    g = func("g", "i64 (i64)", "%x: i64", '"llvm.return"(%x) : (i64) -> ()')
    f = func("f", part(PAIR, 0), part(PAIR, 1), call("g", "%a", "%0") + call("osp_alloc", "%a", "%1") + call("osp_release", "%1", "") + RET)
    expect(translated(module([g, f]), [], False, False), "/-- `@g` -/ | def fn0 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | /-- `@f` -/ | def fn1 : Func := ⟨[ |   ⟨[0, 1], [.call (some 2) (.fn 0) [0], |     .call (some 3) (.ext .osp_alloc) [0], |     .call none (.ext .osp_release) [3]], |     .ret (some 2)⟩]⟩ | def module : Module := ⟨[fn0, fn1]⟩ | def «g» : Nat := 0 | def «f» : Nat := 1 | def «g(i64)» : Nat := 0 | def «f(i64,i64)» : Nat := 1")
    expect(lean(call("printf", "%a", "%0") + RET, PAIR), refused("extern @printf has no model in LlvmSubset.Ext", PAIR))
    pointer = ["i64 (ptr, i64)", "%t: !llvm.ptr, %a: i64", "ptr,i64"]
    expect(lean('%0 = "llvm.call"(%t, %a) <{' + CALL + ', operandSegmentSizes = array<i32: 2, 0>}> : (!llvm.ptr, i64) -> i64 ' + RET, pointer), accepted("0, 1", [".call (some 2) (.reg 0) [1]"], ret(2), pointer))
    declared = module([declare("ext"), declare("osp_alloc"), func("f", part(PAIR, 0), part(PAIR, 1), call("ext", "%a", "%0") + RET)])
    expect(translated(declared, [], False, False), refused("extern @ext has no model in LlvmSubset.Ext", PAIR))
    expect(translated(declared, [], True, False), accepted("0, 1", [".call (some 2) (.fn 1) [0]"], ret(2), PAIR) + " | def «ext» : Nat := 1")
    sp_sig = ["i32 (ptr, ptr, i64)", "%buf: !llvm.ptr, %fmt: !llvm.ptr, %n: i64", "ptr,ptr,i64"]
    ret_i32 = '"llvm.return"(%0) : (i32) -> ()'
    expect(lean('%0 = "llvm.call"(%buf, %fmt, %n) <{' + CALL + ', callee = @sprintf, operandSegmentSizes = array<i32: 3, 0>}> : (!llvm.ptr, !llvm.ptr, i64) -> i32 ' + ret_i32, sp_sig), accepted("0, 1, 2", [".call (some 3) (.ext .sprintf_i64) [0, 1, 2]"], ret(3), sp_sig))
    expect(lean('%0 = "llvm.call"(%buf, %fmt) <{' + CALL + ', callee = @sprintf, operandSegmentSizes = array<i32: 2, 0>}> : (!llvm.ptr, !llvm.ptr) -> i32 ' + ret_i32, sp_sig), refused(sprintf_shape(), sp_sig))
    expect(lean('%0 = "llvm.call"(%n, %fmt, %n) <{' + CALL + ', callee = @sprintf, operandSegmentSizes = array<i32: 3, 0>}> : (i64, !llvm.ptr, i64) -> i32 ' + ret_i32, sp_sig), refused(sprintf_shape(), sp_sig))
    sp_bad = ["i32 (ptr, ptr, i32)", "%buf: !llvm.ptr, %fmt: !llvm.ptr, %n: i32", "ptr,ptr,i32"]
    expect(lean('%0 = "llvm.call"(%buf, %fmt, %n) <{' + CALL + ', callee = @sprintf, operandSegmentSizes = array<i32: 3, 0>}> : (!llvm.ptr, !llvm.ptr, i32) -> i32 ' + ret_i32, sp_bad), refused(sprintf_shape(), sp_bad))
    ro_mod = module(['"llvm.mlir.global"() <{constant, global_type = !llvm.array<5 x i8>, sym_name = ".str.0", value = "%lld\\00"}> ({ }) : () -> ()', '"llvm.mlir.global"() <{constant, global_type = !llvm.array<1 x i8>, sym_name = ".str.empty", value = dense<0> : tensor<1xi8>}> ({ }) : () -> ()', '"llvm.mlir.global"() <{constant, global_type = i64, sym_name = ".num.0", value = 7 : i64}> ({ }) : () -> ()', '"llvm.mlir.global"() <{constant, global_type = !llvm.array<3 x i8>, sym_name = ".str.unused", value = "hi\\00"}> ({ }) : () -> ()', func("f", "ptr ()", "", '%0 = "llvm.mlir.addressof"() <{global_name = @".str.0"}> : () -> !llvm.ptr %1 = "llvm.mlir.addressof"() <{global_name = @".str.empty"}> : () -> !llvm.ptr %2 = "llvm.mlir.addressof"() <{global_name = @".num.0"}> : () -> !llvm.ptr "llvm.return"(%0) : (!llvm.ptr) -> ()')])
    expect(translated(ro_mod, [], False, False), '/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[], [.const 0 65536, |     .const 1 131072, |     .const 2 196608], |     .ret (some 0)⟩]⟩ | def module : Module := ⟨[fn0]⟩ | def rodata : List (Int × List Nat) := [(65536, [37, 108, 108, 100]), (131072, [])] | def «f» : Nat := 0 | def «f()» : Nat := 0 | abbrev «global:.str.0» : Int := 65536 | abbrev «global:.str.empty» : Int := 131072 | abbrev «global:.num.0» : Int := 196608 | abbrev «global:.str.unused» : Int := 262144')
    six_adds = '%0 = "llvm.add"(%a, %b) : (i64, i64) -> i64 %1 = "llvm.add"(%0, %b) : (i64, i64) -> i64 %2 = "llvm.add"(%1, %b) : (i64, i64) -> i64 %3 = "llvm.add"(%2, %b) : (i64, i64) -> i64 %4 = "llvm.add"(%3, %b) : (i64, i64) -> i64 %5 = "llvm.add"(%4, %b) : (i64, i64) -> i64 "llvm.return"(%5) : (i64) -> ()'
    return expect(lean(six_adds, PAIR), "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[0, 1], (List.append [.bin 2 .add (.int 64) 0 1, |     .bin 3 .add (.int 64) 2 1, |     .bin 4 .add (.int 64) 3 1] [.bin 5 .add (.int 64) 4 1, |     .bin 6 .add (.int 64) 5 1, |     .bin 7 .add (.int 64) 6 1]), |     .ret (some 7)⟩]⟩ | " + names("i64,i64"))


def terminator_cases():
    """Every terminator, with arguments where it passes them, and every malformed block."""
    expect(lean('"llvm.return"() : () -> ()', ["void ()", "", ""]), accepted("", [], ".ret none", ["", "", ""]))
    single = ["i64 (i64)", "%a: i64", "i64"]
    expect(lean('"llvm.br"(%a)[^bb1] : (i64) -> () ^bb1(%x: i64): "llvm.return"(%x) : (i64) -> ()', single), "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[0], [], |     .br 1 [0]⟩, |   ⟨[1], [], |     .ret (some 1)⟩]⟩ | " + names("i64"))
    choice = ["i64 (i1, i64, i64)", "%c: i1, %a: i64, %b: i64", "i1,i64,i64"]
    expect(lean('"llvm.cond_br"(%c, %a, %b)[^bb1, ^bb2] <{operandSegmentSizes = array<i32: 1, 1, 1>}> : (i1, i64, i64) -> () ^bb1(%x: i64): "llvm.return"(%x) : (i64) -> () ^bb2(%y: i64): "llvm.return"(%y) : (i64) -> ()', choice), "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[0, 1, 2], [], |     .condBr 0 1 [1] 2 [2]⟩, |   ⟨[3], [], |     .ret (some 3)⟩, |   ⟨[4], [], |     .ret (some 4)⟩]⟩ | " + names("i1,i64,i64"))
    flag = ["i64 (i1, i64)", "%c: i1, %a: i64", "i1,i64"]
    expect(lean('"llvm.cond_br"(%c)[^bb1, ^bb1] : (i1) -> () ^bb1: "llvm.return"(%a) : (i64) -> ()', flag), refused("a cond_br without operandSegmentSizes", flag))
    selector = ["i64 (i32, i64)", "%s: i32, %a: i64", "i32,i64"]
    expect(lean('"llvm.switch"(%s, %a, %a)[^bb1, ^bb2, ^bb3] <{case_operand_segments = array<i32: 1, 0>, case_values = dense<[1, -2]> : vector<2xi32>, operandSegmentSizes = array<i32: 1, 1, 1>}> : (i32, i64, i64) -> () ^bb1(%x: i64): "llvm.return"(%x) : (i64) -> () ^bb2(%y: i64): "llvm.return"(%y) : (i64) -> () ^bb3: "llvm.unreachable"() : () -> ()', selector), "/-- `@f` -/ | def fn0 : Func := ⟨[ |   ⟨[0, 1], [], |     .switch 0 1 [1] [(1, 2, [1]), ((-2), 3, [])]⟩, |   ⟨[2], [], |     .ret (some 2)⟩, |   ⟨[3], [], |     .ret (some 3)⟩, |   ⟨[], [], |     .unreachable⟩]⟩ | " + names("i32,i64"))
    expect(lean('"llvm.switch"(%s)[^bb1] <{operandSegmentSizes = array<i32: 1, 0, 0>}> : (i32) -> () ^bb1: "llvm.return"(%a) : (i64) -> ()', selector), refused("a switch without case_values", selector))
    expect(lean('"llvm.return"(%a) : (i64) -> () "llvm.return"(%b) : (i64) -> ()', PAIR), refused("terminator llvm.return is not the last operation of its block", PAIR))
    expect(lean('%0 = "llvm.add"(%a, %b) : (i64, i64) -> i64', PAIR), refused("a block ends in llvm.add, which is not a terminator", PAIR))
    expect(lean('%0 = "llvm.add"(%a, %zz) : (i64, i64) -> i64 ' + RET, PAIR), refused("value %zz is not defined in this function", PAIR))
    return expect(lean('"llvm.br"()[^nowhere] : () -> ()', single), refused("block ^nowhere is not defined in this function", single))


def module_cases():
    """Function selection by prefix, signature names, and coverage rows."""
    same = RETURN_A
    expect(translated(module([func("keep_one", "i64 (i64)", "%a: i64", same), func("drop", "i64 (i64)", "%a: i64", same), func("keep_two", at(POINTER, 0), at(POINTER, 1), '"llvm.return"(%p) : (!llvm.ptr) -> ()')]), ["keep"], False, False), "/-- `@keep_one` -/ | def fn0 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | -- @drop: not requested | def fn1 : Func := ⟨[]⟩ | /-- `@keep_two` -/ | def fn2 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | def module : Module := ⟨[fn0, fn1, fn2]⟩ | def «keep_one» : Nat := 0 | def «drop» : Nat := 1 | def «keep_two» : Nat := 2 | def «keep_one(i64)» : Nat := 0 | def «drop(i64)» : Nat := 1 | def «keep_two(ptr)» : Nat := 2")
    expect(translated(module([func("id$mono", "i64 (i64)", "%a: i64", same), func("twin", "i64 (i64)", "%a: i64", same), func("other", "i64 (i64)", "%a: i64", same), func("nothing", "void ()", "", '"llvm.return"() : () -> ()')]), [], False, False), "/-- `@id$mono` -/ | def fn0 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | /-- `@twin` -/ | def fn1 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | /-- `@other` -/ | def fn2 : Func := ⟨[ |   ⟨[0], [], |     .ret (some 0)⟩]⟩ | /-- `@nothing` -/ | def fn3 : Func := ⟨[ |   ⟨[], [], |     .ret none⟩]⟩ | def module : Module := ⟨[fn0, fn1, fn2, fn3]⟩ | def «id$mono» : Nat := 0 | def «twin» : Nat := 1 | def «other» : Nat := 2 | def «nothing» : Nat := 3 | def «id(i64)» : Nat := 0 | def «twin(i64)» : Nat := 1 | def «other(i64)» : Nat := 2 | def «nothing()» : Nat := 3")
    return expect(translated(module([func("good", part(PAIR, 0), part(PAIR, 1), '%0 = "llvm.add"(%a, %b) : (i64, i64) -> i64 %k = "llvm.mlir.constant"() <{value = 1 : i64}> : () -> i64 ' + RET), func("bad", "i64 (i64)", "%a: i64", '%0 = "llvm.intr.ushl.sat"(%a, %a) : (i64, i64) -> i64 "llvm.return"(%0) : (i64) -> ()'), func("skipped", "f64 (f64)", "%a: f64", '"llvm.return"(%a) : (f64) -> ()')]), ["good", "bad"], False, True), "IR-LEAN-COVERAGE\t2\t1\tgood\tgood(i64,i64) | IR-LEAN-COVERAGE\t2\t0\tbad\tbad(i64) | IR-LEAN-COVERAGE\t1\t0\tskipped\tskipped(other)")


def at(items, i):
    """Item `i` of `items`, or empty text."""
    return unwrap_or(listGet(items, i), "")


def read_row(row):
    """A coverage row as the oracle spells it: instruction count, symbol and signature."""
    cells = unwrap_or(split(row, "\t"), [])
    return at(cells, 1) + "\t" + at(cells, 3) + "\t" + at(cells, 4)


def rows(source):
    """Every defined function's row, as the translator reads `source`."""
    match Emit.coverage(source, [], False):
        case Success(value=text):
            return join(mapList(unwrap_or(split(text, "\n"), []), read_row), "\n")
        case Error(message=message):
            return f"error {message}"


def symbol_line(line):
    """The symbol a `def «symbol» : Nat` line names, or empty text for any other line."""
    return at(unwrap_or(split(at(unwrap_or(split(line, "«"), []), 1), "»"), []), 0) if startsWith(line, "def «") else ""


def declared_names(source):
    """The declared externs the translator numbers after the module's defined functions."""
    match Emit.lean_module(source, "T", [], True):
        case Success(value=text):
            named = mapList(unwrap_or(split(text, "\n"), []), symbol_line)
            return join(filterList(named, lambda name: name != "" and not contains(name, "(") and not contains(rows(source), "\t" + name + "\t")), ",")
        case Error(message=message):
            return f"error {message}"


def oracle_cases():
    """Every module the oracle read: the same functions, instruction counts, signatures and declarations."""
    indices = toList(range(0, len(Expected.MODULES)))
    forEachList(indices, lambda i: expect(rows(at(Expected.MODULES, i)), at(Expected.ROWS, i)))
    return forEachList(indices, lambda i: expect(declared_names(at(Expected.MODULES, i)), at(Expected.DECLARED, i)))


def promising(kind, name, value):
    """An operation of `kind` on `f64` whose only property is `name`."""
    return Ir.Operation(name="llvm." + kind, results=["%r"], operands=["%a"], successors=[], properties=[Ir.NamedAttr(name=name, value=value)], attributes=[], regions=[], operand_types=[], result_types=[Ir.UnregisteredAttr(text="f64")], line=7)


def part_cases():
    """Each promise, each type in memory and each float constant, read without a module around it."""
    number = lambda value: Ir.IntegerAttr(value=value, type=Ir.IntegerType(width=32))
    wraps = lambda flags: shown(Promises.wrapping(promising("add", "overflowFlags", number(flags)), "add"))
    expect(join(mapList([0, 1, 2, 3, 4], wraps), "|"), "| true false| false true| true true|error overflow flags 4 are outside the subset")
    expect(shown(Promises.wrapping(promising("xor", "overflowFlags", number(1)), "xor")), "error a xor that promises not to wrap is outside the subset")
    stays = lambda flags: shown(Promises.inbounds(promising("getelementptr", "noWrapFlags", number(flags))))
    expect(join(mapList([0, 3, 7, 2], stays), "|"), "false|true|true|error address flags 2 are outside the subset")
    expect(Promises.disjoint(promising("or", "isDisjoint", Ir.UnitAttr())), True)
    expect(Promises.disjoint(promising("add", "isDisjoint", Ir.UnitAttr())), False)
    unmeant = lambda name: shown(Promises.broken(promising("lshr", name, Ir.UnitAttr()), "lshr"))
    expect(join(mapList(["linkage", "isExact", "nonNeg", "fastmathFlags"], unmeant), "|"), "false|error a lshr with isExact is outside the subset|error a lshr with nonNeg is outside the subset|error a lshr with fast-math flags is outside the subset")
    relaxed = lambda text: shown(Promises.broken(promising("frem", "fastmathFlags", Ir.UnregisteredAttr(text=text)), "frem"))
    expect(join(mapList(["#llvm.fastmath<none>", "#llvm.fastmath<nnan>"], relaxed), "|"), "false|error a frem with fast-math flags is outside the subset")
    expect(join(mapList(["osprey.promise.range.i32", "osprey.promise", "osp_retain"], Promises.marker), "|"), "range||")
    record = lambda width: shown(Types.stored(Ir.LLVMStructType(struct_name="", elements=[Ir.LLVMPointerType(), Ir.IntegerType(width=width)])))
    expect(join(mapList([32, 24, 128], record), "|"), "(.struct [.ptr, (.int 32)])|error an i24 in memory is outside the subset|error an i128 in memory is outside the subset")
    expect(Floats.is_f64_type(Ir.UnregisteredAttr(text="f32")), False)
    constant = lambda name, value: shown(Floats.constant_bits(promising("mlir.constant", name, value)))
    constants = [constant("value", Ir.UnregisteredAttr(text="2.000000e+00")), constant("value", number(2)), constant("linkage", number(2))]
    return expect(join(constants, "|"), "4611686018427387904|error a constant that is not an integer|error a constant that is not an integer")


def letters():
    """Three items for `collect` to convert."""
    return ["a", "b", "c"]


def collect_cases():
    """`collect` converts every item in order from its start index and stops at the first failure."""
    bang = lambda s: Success(value=s + "!")
    expect(shown(andThen(Types.collect(letters(), bang, 0, []), lambda texts: Success(value=join(texts, " ")))), "a! b! c!")
    expect(shown(andThen(Types.collect(letters(), bang, 1, ["x"]), lambda texts: Success(value=join(texts, " ")))), "x b! c!")
    expect(shown(andThen(Types.collect([], bang, 0, []), lambda texts: Success(value=join(texts, " ")))), "")
    refuse = lambda s: Error(message="no " + s) if s == "b" else Success(value=s)
    return expect(shown(andThen(Types.collect(letters(), refuse, 0, []), lambda texts: Success(value=join(texts, " ")))), "error no b")


def bits(text):
    """`Floats.whole_bits` of `text` as text: the word, or `error` and the reason."""
    match Floats.whole_bits(text):
        case Success(value=word):
            return f"{word}"
        case Error(message=message):
            return f"error {message}"


def whole_bits_cases():
    """Whole-number literals in every spelling read as their exact bits; every other literal is refused."""
    words = ["5.000000e+00", "1.500000e+01", "-1.500000e+01", "3", "1.000000e+02", "1.0", "- 0.000000e+00", "0.000000e+00", "9.007199254740991e+15"]
    expect(join(mapList(words, bits), " "), "4617315517961601024 4624633867356078080 -4598738169498697728 4613937818241073152 4636737291354636288 4607182418800017408 -9223372036854775808 0 4845873199050653695")
    refusals = ["1.5", "1.000000e-01", "-1.000000e-01", "2.500000e-01", "1.0eX", "12345678901234567", "1.0e-20", "1.000000e+16", "abc", "9.007199254740992e+15"]
    return forEachList(refusals, lambda text: expect(bits(text), "error a constant that is not an integer"))


def main():
    test("binary operations translate as the proof gates check them, one outside the subset refused", binary_cases)
    test("an argument passed as a copy refuses the function and the call", copied_cases)
    test("every promise the compiler makes reaches the Lean instruction or refuses the operation", promise_cases)
    test("every cast translates with its source and target types", cast_cases)
    test("every icmp predicate translates; an unknown or missing one is refused", icmp_cases)
    test("integer, zero, whole-number float and address constants translate; other float and aggregate constants are refused", constant_cases)
    test("allocation, stores, loads and address arithmetic translate, with every refusal named", memory_cases)
    test("checked arithmetic, its result fields and smax translate; malformed field reads are refused", overflow_cases)
    test("a word and its flags are filled field by field; every other undefined struct is refused", aggregate_cases)
    test("select and every modelled atomicrmw translate; other read-modify-writes are refused", select_cases)
    test("calls to defined functions, modelled externs, pointers and declared functions translate", call_cases)
    test("every terminator translates with its arguments; malformed blocks and names are refused", terminator_cases)
    test("function selection, signature names and coverage rows", module_cases)
    test("the translator's parts and unreadable input", direct_cases)
    test("each promise, each type in memory and each float constant, read without a module", part_cases)
    test("collect converts in order and stops at the first failure", collect_cases)
    test("whole-number float literals read as their exact bits; every other literal is refused", whole_bits_cases)
    return test("the real xDSL reader sees the same functions, counts, signatures and declarations", oracle_cases)
