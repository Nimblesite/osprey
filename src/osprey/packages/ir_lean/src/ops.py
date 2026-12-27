# osprey: flavor=python
# osprey: namespace=ir_lean
# osprey: module=Ops
"""One LLVM-dialect operation as a Lean `LlvmSubset.Instr` or `Term`
([IR-LEAN-TRANSLATE]).

The table follows `xdsl/dialects/llvm.py`: operand order, property names
(`elem_type`, `rawConstantIndices`, `predicate`, `callee`) and the `icmp`
predicate numbering are the dialect's. An operation, an extern or a constant
the Lean semantics has no meaning for is an `Error` naming it.
"""

from ir_lean import Floats, Promises, Types
from xdsl import Ir

__all__ = ["instr", "term", "is_term", "EXTERNS"]

EXTERNS = ["osp_alloc", "osp_alloc_tagged", "osp_alloc_tagged_noinit", "osp_ownership_free", "osp_retain", "osp_release", "osp_release_unique", "osprey_list_append_of", "osprey_list_append_take", "osprey_list_append_take_owned", "osprey_list_append_take_owned_cursor", "osprey_list_read_chunk", "osprey_list_length", "osprey_list_in_bounds", "osprey_list_get", "osp_prof_boot", "osp_mem_boot", "osprey_list_empty", "osprey_list_elem_managed", "osprey_list_builder_new_of", "osprey_list_builder_push_borrowed", "osprey_list_builder_push_of", "osprey_list_builder_seal", "osprey_list_try_get", "osp_strlen", "osp_string_compare", "osp_string_concat", "osp_string_concat_parts"]
"""The runtime entry points `LlvmSubset.Ext` models. The two lists change together.

# Examples
```osprey
from ir_lean import Ops

print(f"{len(Ops.EXTERNS)} {unwrap_or(listGet(Ops.EXTERNS, 0), \"?\")}")
```
```output
28 osp_alloc
```
"""

CASTS = ["bitcast", "ptrtoint", "inttoptr", "zext", "sext", "trunc"]
BINARY = ["add", "sub", "mul", "and", "or", "xor", "shl", "srem", "sdiv", "udiv", "urem", "lshr", "ashr"]
PREDICATES = ["eq", "ne", "slt", "sle", "sgt", "sge", "ult", "ule", "ugt", "uge"]
FPREDICATES = ["ffalse", "oeq", "ogt", "oge", "olt", "ole", "one", "ord", "ueq", "ugt", "uge", "ult", "ule", "une", "uno", "ftrue"]
RMW = ["xchg", "add", "sub"]
"""`llvm.atomicrmw`'s `bin_op` numbers `LlvmSubset.RmwOp` models, in order."""
DYNAMIC_INDEX = -2147483648


def nth(names, i) -> Result[str, str]:
    """Operand, result or successor `i` of an operation."""
    match listGet(names, i):
        case Success(value=name):
            return Success(value=name)
        case Error:
            return Error(message=f"operand {i} is missing")


def operand(scope, op, i):
    """The register number of operand `i`."""
    return andThen(nth(op.operands, i), lambda name: Types.reg(scope, name))


def result(scope, op):
    """The register number of the operation's one result."""
    return andThen(nth(op.results, 0), lambda name: Types.reg(scope, name))


def lean_int(value):
    """An integer as a Lean term; a negative one is parenthesised."""
    return f"({value})" if value < 0 else toString(value)


def constant(scope: Types.Scope, op):
    """`llvm.mlir.constant` with an integer value or a whole-number `f64` value."""
    match Ir.int_attr(op.properties, "value"):
        case Success(value=value):
            return andThen(result(scope, op), lambda d: Success(value=f".const {d} {lean_int(value)}"))
        case Error:
            return andThen(Floats.constant_bits(op), lambda bits: andThen(result(scope, op), lambda d: Success(value=f".const {d} {lean_int(bits)}")))


def scalar(attr):
    """Whether `attr` is a pointer, integer, or `f64` scalar type."""
    match attr:
        case Ir.LLVMPointerType() | Ir.IntegerType():
            return True
        case Ir.UnregisteredAttr(text=text):
            return text == "f64"
        case _:
            return False


def zero(scope: Types.Scope, op: Ir.Operation):
    """`llvm.mlir.zero` of a pointer or an integer: null, or 0."""
    if scalar(unwrap_or(listGet(op.result_types, 0), Ir.UnitAttr())):
        return andThen(result(scope, op), lambda d: Success(value=f".const {d} 0"))
    else:
        return Error(message="a zero of an aggregate type")


def global_addr(scope: Types.Scope, op: Ir.Operation):
    """Distinct address for a module global or function index; refuse unknown symbols."""
    match Ir.symbol_attr(op.properties, "global_name"):
        case Success(value=name):
            match mapGet(scope.globals, name):
                case Success(value=addr):
                    return Success(value=addr)
                case Error:
                    match mapGet(scope.funcs, name):
                        case Success(value=index):
                            return Success(value=index)
                        case Error:
                            return Error(message=f"symbol @{name} is not declared in this module")
        case Error:
            return Error(message="an addressof without global_name")


def addressof(scope, op):
    """`llvm.mlir.addressof`: distinct rodata address for module globals, function index for functions."""
    return andThen(result(scope, op), lambda d: andThen(global_addr(scope, op), lambda addr: Success(value=f".const {d} {lean_int(addr)}")))


def overflow_op(scope: Types.Scope, op: Ir.Operation, kind: str):
    """`llvm.intr.s{add,sub,mul}.with.overflow`: signed arithmetic with overflow flag."""
    return two(scope, op, lambda d: f".ovf {d} .{kind}")


def position(op: Ir.Operation, what: str):
    """The field that `extractvalue` or `insertvalue` names."""
    match Ir.dense_attr(op.properties, "position"):
        case Success(value=pos):
            match listGet(pos, 0):
                case Success(value=i):
                    return Success(value=i)
                case Error:
                    return Error(message=f"{what} with empty position")
        case Error:
            return Error(message=f"{what} without position")


def extractvalue(scope: Types.Scope, op: Ir.Operation):
    """`llvm.extractvalue`: read one field from an aggregate pair."""
    return andThen(position(op, "an extractvalue"), lambda i: andThen(result(scope, op), lambda d: andThen(operand(scope, op, 0), lambda a: Success(value=f".extract {d} {a} {i}"))))


def is_flag(attr) -> bool:
    """Whether `attr` is `i1`."""
    match attr:
        case Ir.IntegerType(width=width):
            return width == 1
        case _:
            return False


def flags_from(elements, i) -> bool:
    """Whether the field at `i` and all after it are flags."""
    match listGet(elements, i):
        case Success(value=field):
            return is_flag(field) and flags_from(elements, wrapAdd(i, 1))
        case Error:
            return True


def flagged(attr) -> bool:
    """Whether `attr` is a struct of one word and then flags, which `LlvmSubset.Val.pair` holds."""
    match attr:
        case Ir.LLVMStructType(elements=elements):
            match unwrap_or(listGet(elements, 0), Ir.UnitAttr()):
                case Ir.IntegerType(width=width):
                    return width > 1 and len(elements) > 1 and flags_from(elements, 1)
                case _:
                    return False
        case _:
            return False


def undef(scope: Types.Scope, op: Ir.Operation):
    """`llvm.mlir.undef` or `llvm.mlir.poison` of a struct that `insertvalue` fills; no other undefined value has a meaning here."""
    if flagged(unwrap_or(listGet(op.result_types, 0), Ir.UnitAttr())):
        return andThen(result(scope, op), lambda d: Success(value=f".undef {d}"))
    else:
        return Error(message="an undefined value that is not a word and its flags")


def insertvalue(scope: Types.Scope, op: Ir.Operation):
    """`llvm.insertvalue`: one more field of a word and its flags."""
    if not flagged(unwrap_or(listGet(op.result_types, 0), Ir.UnitAttr())):
        return Error(message="an insertvalue into something that is not a word and its flags")
    else:
        return andThen(position(op, "an insertvalue"), lambda i: andThen(result(scope, op), lambda d: andThen(operand(scope, op, 0), lambda a: andThen(operand(scope, op, 1), lambda v: Success(value=f".insert {d} {a} {v} {i}")))))


def alloca(scope: Types.Scope, op: Ir.Operation):
    """`llvm.alloca` of one element of `elem_type`."""
    count = andThen(nth(op.operands, 0), lambda name: mapGet(scope.consts, name))
    if unwrap_or(count, 0) != 1:
        return Error(message="an alloca whose element count is not the constant 1")
    else:
        return andThen(result(scope, op), lambda d: andThen(andThen(Ir.get_attr(op.properties, "elem_type"), Types.stored), lambda elem: Success(value=f".alloca {d} {elem}")))


def store(scope: Types.Scope, op: Ir.Operation):
    """`llvm.store value, pointer`."""
    return andThen(Types.at(op.operand_types, 0, Types.stored), lambda t: andThen(operand(scope, op, 0), lambda v: andThen(operand(scope, op, 1), lambda p: Success(value=f".store {t} {v} {p}"))))


def load(scope: Types.Scope, op: Ir.Operation):
    """`llvm.load pointer`."""
    return andThen(result(scope, op), lambda d: andThen(Types.at(op.result_types, 0, Types.stored), lambda t: andThen(operand(scope, op, 0), lambda p: Success(value=f".load {d} {t} {p}"))))


def lifetime(scope, op, starts):
    """`llvm.intr.lifetime.start` and `.end` of a stack slot of `size` bytes."""
    size = unwrap_or(Ir.int_attr(op.properties, "size"), -1)
    if size < 0:
        return Error(message="a lifetime marker that names no size")
    else:
        return andThen(operand(scope, op, 0), lambda p: Success(value=f".lifetime {p} {size} {starts}"))


def thread_local(scope, op):
    """`llvm.intr.threadlocal.address`: the global itself. A run is one thread's,
    which `scripts/proof/ir-import.sh` names as an assumption."""
    return cast(scope, op, lambda d: f".cast {d} .bitcast")


def indices(scope, op, raw, i, dynamic, acc):
    """The `getelementptr` indices: a constant, or the next dynamic operand where the marker stands."""
    match listGet(raw, i):
        case Success(value=index):
            if index == DYNAMIC_INDEX:
                return andThen(operand(scope, op, dynamic), lambda r: indices(scope, op, raw, wrapAdd(i, 1), wrapAdd(dynamic, 1), listAppend(acc, f".reg {r}")))
            else:
                return indices(scope, op, raw, wrapAdd(i, 1), dynamic, listAppend(acc, f".const {lean_int(index)}"))
        case Error:
            return Success(value="[" + join(acc, ", ") + "]")


def address(scope, op, inside):
    """The name of an address instruction. A promise to stay `inbounds` of a
    module global carries the global's type: its Lean address is a plain number."""
    match andThen(nth(op.operands, 0), lambda name: mapGet(scope.places, name)):
        case Success(value=whole):
            return lambda d: f".gepInGlobal {d} {whole}" if inside else f".gep {d}"
        case Error(message=_):
            return lambda d: f".gepInbounds {d}" if inside else f".gep {d}"


def gep(scope: Types.Scope, op: Ir.Operation):
    """`llvm.getelementptr`: base operand, `elem_type`, `rawConstantIndices`."""
    match Ir.dense_attr(op.properties, "rawConstantIndices"):
        case Success(value=raw):
            return andThen(Promises.inbounds(op), lambda inside: andThen(result(scope, op), lambda d: andThen(andThen(Ir.get_attr(op.properties, "elem_type"), Types.stored), lambda elem: andThen(operand(scope, op, 0), lambda base: andThen(indices(scope, op, raw, 0, 1, []), lambda at: Success(value=f"{address(scope, op, inside)(d)} {elem} {base} {at}"))))))
        case Error:
            return Error(message="a getelementptr without rawConstantIndices")


def cast(scope, op, head):
    """A conversion: `head source value target`."""
    return andThen(result(scope, op), lambda d: andThen(Types.at(op.operand_types, 0, Types.ty), lambda source: andThen(operand(scope, op, 0), lambda v: andThen(Types.at(op.result_types, 0, Types.ty), lambda target: Success(value=f"{head(d)} {source} {v} {target}")))))


def two(scope, op, head):
    """`head type left right` for a two-operand operation."""
    return andThen(result(scope, op), lambda d: andThen(Types.at(op.operand_types, 0, Types.ty), lambda t: andThen(operand(scope, op, 0), lambda a: andThen(operand(scope, op, 1), lambda b: Success(value=f"{head(d)} {t} {a} {b}")))))


def cmp_op(scope: Types.Scope, op: Ir.Operation, kind: str, table: List[str]):
    """Compare two operands using a dialect predicate index into `table`."""
    match Ir.int_attr(op.properties, "predicate"):
        case Success(value=number):
            match listGet(table, number):
                case Success(value=pred):
                    return two(scope, op, lambda d: f".{kind} {d} .{pred}")
                case Error:
                    return Error(message=f"an {kind} whose predicate {number} is outside the subset")
        case Error:
            return Error(message=f"an {kind} without a predicate")


def icmp(scope, op):
    """`llvm.icmp` with the dialect's predicate number."""
    return cmp_op(scope, op, "icmp", PREDICATES)


def fcmp(scope, op):
    """`llvm.fcmp` on `f64` operands with the dialect's predicate number."""
    if not Floats.is_f64_type(unwrap_or(listGet(op.operand_types, 0), Ir.UnitAttr())):
        return Error(message="fcmp is only supported on f64")
    else:
        return cmp_op(scope, op, "fcmp", FPREDICATES)


def frem(scope: Types.Scope, op: Ir.Operation):
    """`llvm.frem` on `f64` operands."""
    if not Floats.is_f64_type(unwrap_or(listGet(op.operand_types, 0), Ir.UnitAttr())):
        return Error(message="frem is only supported on f64")
    else:
        return two(scope, op, lambda d: f".frem {d}")


def select(scope: Types.Scope, op: Ir.Operation):
    """`llvm.select condition, whenTrue, whenFalse`."""
    return andThen(result(scope, op), lambda d: andThen(operand(scope, op, 0), lambda c: andThen(operand(scope, op, 1), lambda a: andThen(operand(scope, op, 2), lambda b: Success(value=f".select {d} {c} {a} {b}")))))


def callee(scope, name):
    """A defined function by number, or a modelled runtime entry point by name."""
    match mapGet(scope.funcs, name):
        case Success(value=index):
            return Success(value=f"(.fn {index})")
        case Error:
            return Success(value=f"(.ext .{name})") if listContains(EXTERNS, name) else Error(message=f"extern @{name} has no model in LlvmSubset.Ext")


def is_ptr_type(attr):
    """Whether `attr` is `!llvm.ptr`."""
    match attr:
        case Ir.LLVMPointerType():
            return True
        case _:
            return False


def is_i64_type(attr):
    """Whether `attr` is `i64`."""
    match attr:
        case Ir.IntegerType(width=64):
            return True
        case _:
            return False


def is_sprintf_i64(op: Ir.Operation):
    """Whether `op` is a 3-argument `(ptr, ptr, i64)` call to `@sprintf`."""
    if len(op.operands) != 3 or len(op.operand_types) != 3:
        return False
    else:
        return is_ptr_type(unwrap_or(listGet(op.operand_types, 0), Ir.UnitAttr())) and is_ptr_type(unwrap_or(listGet(op.operand_types, 1), Ir.UnitAttr())) and is_i64_type(unwrap_or(listGet(op.operand_types, 2), Ir.UnitAttr()))


def bound(scope, op, i):
    """Operand `i` of a `range` marker, an integer constant."""
    match andThen(nth(op.operands, i), lambda name: mapGet(scope.consts, name)):
        case Success(value=value):
            return Success(value=lean_int(value))
        case Error(message=_):
            return Error(message="a range whose ends are not constants")


def promise(scope, op, kind):
    """A marker call as its first operand under the promise it spells out ([IR-LEAN-POISON])."""
    if kind == "samesign":
        return two(scope, op, lambda d: f".sameSign {d}")
    elif kind == "range":
        return andThen(result(scope, op), lambda d: andThen(Types.at(op.operand_types, 0, Types.ty), lambda t: andThen(operand(scope, op, 0), lambda v: andThen(bound(scope, op, 1), lambda low: andThen(bound(scope, op, 2), lambda high: Success(value=f".inRange {d} {t} {v} {low} {high}"))))))
    else:
        return Error(message=f"promise {kind} is outside the subset")


def call(scope, op):
    """`llvm.call` of a named callee, or through the function pointer in operand 0."""
    dst = "none" if isEmpty(op.results) else "(some " + unwrap_or(result(scope, op), "0") + ")"
    match Ir.symbol_attr(op.properties, "callee"):
        case Success(value=name):
            if Promises.marker(name) != "":
                return promise(scope, op, Promises.marker(name))
            elif name == "sprintf":
                if is_sprintf_i64(op):
                    return andThen(Types.regs(scope, op.operands), lambda args: Success(value=f".call {dst} (.ext .sprintf_i64) {args}"))
                else:
                    return Error(message="sprintf is only supported as (ptr, ptr, i64)")
            else:
                return andThen(callee(scope, name), lambda target: andThen(Types.regs(scope, op.operands), lambda args: Success(value=f".call {dst} {target} {args}")))
        case Error:
            return andThen(operand(scope, op, 0), lambda target: andThen(Types.regs(scope, segment(op.operands, 1, wrapSub(len(op.operands), 1))), lambda args: Success(value=f".call {dst} (.reg {target}) {args}")))


def atomicrmw(scope: Types.Scope, op: Ir.Operation):
    """`llvm.atomicrmw pointer, operand` with the dialect's `bin_op` number ([IR-LEAN-ATOMIC])."""
    match andThen(Ir.int_attr(op.properties, "bin_op"), lambda number: nth(RMW, number)):
        case Success(value=kind):
            return andThen(result(scope, op), lambda d: andThen(Types.at(op.operand_types, 1, Types.stored), lambda t: andThen(operand(scope, op, 0), lambda p: andThen(operand(scope, op, 1), lambda by: Success(value=f".atomicrmw {d} .{kind} {t} {p} {by}")))))
        case Error:
            return Error(message="an atomicrmw whose operation is not xchg, add or sub")


def plain(scope, op, kind, wraps):
    """An operation of the cast or binary table, with its no-wrap promise when it carries one."""
    if listContains(CASTS, kind):
        return cast(scope, op, lambda d: f".cast {d} .{kind}" if wraps == "" else f".truncNoWrap {d}{wraps}")
    elif listContains(BINARY, kind):
        return two(scope, op, lambda d: f".bin {d} .{kind}" if wraps == "" else f".binNoWrap {d} .{kind}{wraps}")
    else:
        return Error(message=f"operation {op.name} is outside the subset")


def named(scope, op, kind):
    """An operation whose meaning is one of the cast or binary tables."""
    if Promises.disjoint(op):
        return two(scope, op, lambda d: f".orDisjoint {d}")
    else:
        return andThen(Promises.broken(op, kind), lambda _kept: andThen(Promises.wrapping(op, kind), lambda wraps: plain(scope, op, kind, wraps)))


def routed(scope, op, names, steps, otherwise):
    """The first `steps` row whose `names` row names `op.name`, else `otherwise`.

    The two lists run in parallel, one row per operation the subset defines.
    """
    return routedAt(scope, op, names, steps, otherwise, 0)


def routedAt(scope, op, names, steps, otherwise, i) -> Result[str, str]:
    """Row `i` of the dispatch table, or `otherwise` past its end."""
    match listGet(names, i):
        case Success(value=name):
            if op.name == name:
                return unwrap_or(listGet(steps, i), otherwise)(scope, op)
            else:
                return routedAt(scope, op, names, steps, otherwise, wrapAdd(i, 1))
        case Error:
            return otherwise(scope, op)


def memory(scope, op):
    """An operation that is not a constant, a call or a comparison."""
    return routed(scope, op, ["llvm.alloca", "llvm.store", "llvm.load", "llvm.getelementptr", "llvm.extractvalue", "llvm.insertvalue", "llvm.mlir.undef", "llvm.mlir.poison", "llvm.intr.sadd.with.overflow", "llvm.intr.ssub.with.overflow", "llvm.intr.smul.with.overflow", "llvm.intr.smax", "llvm.intr.smin", "llvm.intr.umax", "llvm.intr.umin", "llvm.intr.sadd.sat", "llvm.intr.uadd.sat", "llvm.intr.threadlocal.address", "llvm.intr.lifetime.start", "llvm.intr.lifetime.end"], [alloca, store, load, gep, extractvalue, insertvalue, undef, undef, lambda s, o: overflow_op(s, o, "sadd"), lambda s, o: overflow_op(s, o, "ssub"), lambda s, o: overflow_op(s, o, "smul"), lambda s, o: two(s, o, lambda d: f".bin {d} .smax"), lambda s, o: two(s, o, lambda d: f".bin {d} .smin"), lambda s, o: two(s, o, lambda d: f".bin {d} .umax"), lambda s, o: two(s, o, lambda d: f".bin {d} .umin"), lambda s, o: two(s, o, lambda d: f".bin {d} .saddSat"), lambda s, o: two(s, o, lambda d: f".bin {d} .uaddSat"), thread_local, lambda s, o: lifetime(s, o, "true"), lambda s, o: lifetime(s, o, "false")], lambda scope, op: named(scope, op, drop(op.name, 5)))


def instr(scope, op) -> Result[str, str]:
    """One non-terminator operation as a Lean `Instr`.

    # Examples
    ```osprey
    from ir_lean import Ops, Types
    from xdsl import Ir

    def show():
        scope = Types.Scope(values=mapSet(mapSet(mapSet({}, "%a", 0), "%b", 1), "%0", 2), consts={}, places={}, blocks=mapSet({}, "^bb1", 0), funcs={}, globals={})
        match Ops.instr(scope, Ir.Operation(name="llvm.add", results=["%0"], operands=["%a", "%b"], successors=[], properties=[], attributes=[], regions=[], operand_types=[Ir.IntegerType(width=64), Ir.IntegerType(width=64)], result_types=[Ir.IntegerType(width=64)], line=1)):
            case Success(value=text):
                print(text)
            case Error(message=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    .bin 2 .add (.int 64) 0 1
    ```
    """
    return routed(scope, op, ["llvm.mlir.constant", "llvm.mlir.zero", "llvm.mlir.addressof", "llvm.call", "llvm.icmp", "llvm.fcmp", "llvm.frem", "llvm.select", "llvm.atomicrmw"], [constant, zero, addressof, call, icmp, fcmp, frem, select, atomicrmw], memory)


def is_term(op):
    """Whether `op` ends a block.

    # Examples
    ```osprey
    from ir_lean import Ops
    from xdsl import Ir

    def show():
        print(f"{Ops.is_term(Ir.Operation(name="llvm.return", results=[], operands=[], successors=[], properties=[], attributes=[], regions=[], operand_types=[], result_types=[], line=1))} {Ops.is_term(Ir.Operation(name="llvm.add", results=["%0"], operands=["%a", "%b"], successors=[], properties=[], attributes=[], regions=[], operand_types=[], result_types=[], line=1))}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    true false
    ```
    """
    return op.name == "llvm.return" or op.name == "llvm.br" or op.name == "llvm.cond_br" or op.name == "llvm.switch" or op.name == "llvm.unreachable"


def segment(names, start, count):
    """`count` names from index `start`."""
    return toList(map(range(start, wrapAdd(start, count)), lambda i: unwrap_or(listGet(names, i), "")))


def cond_br(scope, op):
    """`llvm.cond_br`: the condition, then each successor's arguments, split by `operandSegmentSizes`."""
    match Ir.dense_attr(op.properties, "operandSegmentSizes"):
        case Success(value=sizes):
            taken = unwrap_or(listGet(sizes, 1), 0)
            return andThen(operand(scope, op, 0), lambda c: andThen(andThen(nth(op.successors, 0), lambda name: Types.block(scope, name)), lambda t: andThen(Types.regs(scope, segment(op.operands, 1, taken)), lambda ta: andThen(andThen(nth(op.successors, 1), lambda name: Types.block(scope, name)), lambda f: andThen(Types.regs(scope, segment(op.operands, wrapAdd(1, taken), unwrap_or(listGet(sizes, 2), 0))), lambda fa: Success(value=f".condBr {c} {t} {ta} {f} {fa}"))))))
        case Error:
            return Error(message="a cond_br without operandSegmentSizes")


def switch_cases(scope, op, values, segs, i, offset, acc):
    """Build `(caseVal, targetBlock, args)` entries for `llvm.switch`."""
    match listGet(values, i):
        case Success(value=k):
            count = unwrap_or(listGet(segs, i), 0)
            return andThen(andThen(nth(op.successors, wrapAdd(i, 1)), lambda name: Types.block(scope, name)), lambda blk: andThen(Types.regs(scope, segment(op.operands, offset, count)), lambda args: switch_cases(scope, op, values, segs, wrapAdd(i, 1), wrapAdd(offset, count), listAppend(acc, f"({lean_int(k)}, {blk}, {args})"))))
        case Error:
            return Success(value="[" + join(acc, ", ") + "]")


def switch_term(scope, op):
    """`llvm.switch`: selector, default target + args, and case table."""
    match Ir.dense_attr(op.properties, "case_values"):
        case Success(value=values):
            sizes = unwrap_or(Ir.dense_attr(op.properties, "operandSegmentSizes"), [1, 0, 0])
            segs = unwrap_or(Ir.dense_attr(op.properties, "case_operand_segments"), [])
            def_count = unwrap_or(listGet(sizes, 1), 0)
            return andThen(operand(scope, op, 0), lambda v: andThen(andThen(nth(op.successors, 0), lambda name: Types.block(scope, name)), lambda dt: andThen(Types.regs(scope, segment(op.operands, 1, def_count)), lambda da: andThen(switch_cases(scope, op, values, segs, 0, wrapAdd(1, def_count), []), lambda cs: Success(value=f".switch {v} {dt} {da} {cs}")))))
        case Error:
            return Error(message="a switch without case_values")


def term(scope, op) -> Result[str, str]:
    """A terminator as a Lean `Term`.

    # Examples
    ```osprey
    from ir_lean import Ops, Types
    from xdsl import Ir

    def show():
        scope = Types.Scope(values=mapSet(mapSet(mapSet({}, "%a", 0), "%b", 1), "%0", 2), consts={}, places={}, blocks=mapSet({}, "^bb1", 0), funcs={}, globals={})
        match Ops.term(scope, Ir.Operation(name="llvm.return", results=[], operands=["%0"], successors=[], properties=[], attributes=[], regions=[], operand_types=[Ir.IntegerType(width=64)], result_types=[], line=1)):
            case Success(value=text):
                print(text)
            case Error(message=m):
                print(m)
        match Ops.term(scope, Ir.Operation(name="llvm.br", results=[], operands=["%a"], successors=["^bb1"], properties=[], attributes=[], regions=[], operand_types=[], result_types=[], line=1)):
            case Success(value=text):
                print(text)
            case Error(message=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    .ret (some 2)
    .br 0 [0]
    ```
    """
    if op.name == "llvm.return" and isEmpty(op.operands):
        return Success(value=".ret none")
    elif op.name == "llvm.return":
        return andThen(operand(scope, op, 0), lambda v: Success(value=f".ret (some {v})"))
    elif op.name == "llvm.br":
        return andThen(andThen(nth(op.successors, 0), lambda name: Types.block(scope, name)), lambda t: andThen(Types.regs(scope, op.operands), lambda args: Success(value=f".br {t} {args}")))
    elif op.name == "llvm.cond_br":
        return cond_br(scope, op)
    elif op.name == "llvm.switch":
        return switch_term(scope, op)
    else:
        return Success(value=".unreachable")
