# osprey: flavor=python
# osprey: namespace=ir_lean
# osprey: module=Emit
"""A parsed module as a Lean `LlvmSubset.Module` ([IR-LEAN-TRANSLATE]).

Every defined function keeps its position in the module, so a call's
`(.fn n)` means the same function whether or not that function could be
translated. A function with an operation outside the subset becomes the empty
function `⟨[]⟩`, which faults when run, with the reason beside it.
"""

from ir_lean import Ops, Promises, Types
from xdsl import Ir, Lexer, Parser

__all__ = ["lean_module", "coverage"]


class Fn:
    """One defined function: its symbol, its operation and its position."""
    name: str
    op: Ir.Operation
    index: int


class Symbols:
    """A module's defined functions, its callable declarations, its globals,
    and the number each symbol has in the Lean module."""
    fns: list[Fn]
    decls: list[Fn]
    assumed: list[str]
    globs: list[Fn]
    funcs: dict[str, int]
    globals: dict[str, int]
    places: dict[str, str]


def sym_name(op):
    """The `sym_name` of a function or global."""
    return unwrap_or(Ir.string_attr(op.properties, "sym_name"), "")


def body_blocks(op):
    """The blocks of an operation's first region."""
    match listGet(op.regions, 0):
        case Success(value=region):
            return region.blocks
        case Error:
            return []


def defined(op):
    """Whether `op` is an `llvm.func` with a body."""
    return op.name == "llvm.func" and not isEmpty(body_blocks(op))


def module_funcs(module, keep):
    """The module's `llvm.func` operations that `keep` accepts, in order."""
    return foldList(body_blocks(module), [], lambda acc, blk: listConcat(acc, filterList(blk.ops, keep)))


def numbered_fns(ops, offset):
    """`ops` as functions numbered from `offset` in order."""
    return foldList(ops, [], lambda acc, op: listAppend(acc, Fn(name=sym_name(op), op=op, index=wrapAdd(offset, len(acc)))))


def numbered(names, table):
    """`table` with each of `names` given the next free number."""
    return foldList(names, table, lambda acc, name: mapSet(acc, name, len(acc)))


def const_of(op, consts):
    """`consts` with the operation's result, when it is an integer constant."""
    match Ir.int_attr(op.properties, "value"):
        case Success(value=value):
            return mapSet(consts, unwrap_or(listGet(op.results, 0), ""), value) if op.name == "llvm.mlir.constant" else consts
        case Error:
            return consts


def place_of(op, places):
    """`places` with the operation's result, when it is the address of a global."""
    match andThen(Ir.symbol_attr(op.properties, "global_name"), lambda name: mapGet(places, "@" + name)):
        case Success(value=text):
            return mapSet(places, unwrap_or(listGet(op.results, 0), ""), text)
        case Error(message=_):
            return places


def scope_block(scope, blk):
    """`scope` after block `blk`: the block, its arguments and its operations' results."""
    return Types.Scope(values=foldList(blk.ops, numbered(blk.args, scope.values), lambda acc, op: numbered(op.results, acc)), consts=foldList(blk.ops, scope.consts, lambda acc, op: const_of(op, acc)), places=foldList(blk.ops, scope.places, lambda acc, op: place_of(op, acc)), blocks=mapSet(scope.blocks, blk.name, len(scope.blocks)), funcs=scope.funcs, globals=scope.globals)


def scope_of(op, syms):
    """Everything the function `op` can name."""
    return foldList(body_blocks(op), Types.Scope(values={}, consts={}, places=syms.places, blocks={}, funcs=syms.funcs, globals=syms.globals), scope_block)


def located(op, translated) -> Result[str, str]:
    """`translated`, with the operation's line added to a failure."""
    match translated:
        case Success(value=text):
            return Success(value=text)
        case Error(message=message):
            return Error(message=f"line {op.line}: {message}")


def instr_text(scope, op):
    """One operation of a block's body; a terminator there is a failure."""
    if Ops.is_term(op):
        return Error(message=f"line {op.line}: terminator {op.name} is not the last operation of its block")
    else:
        return located(op, andThen(Promises.shared(op), lambda _: Ops.instr(scope, op)))


def end_text(scope, op):
    """A block's last operation, which must be a terminator."""
    if Ops.is_term(op):
        return located(op, Ops.term(scope, op))
    else:
        return Error(message=f"line {op.line}: a block ends in {op.name}, which is not a terminator")


def list_slice(items, start, end):
    """Sublist `items[start..end)`."""
    return toList(map(range(start, end), lambda i: unwrap_or(listGet(items, i), "")))


def lean_list(items, sep):
    """A Lean list literal for `≤ 5` items, or a balanced `List.append` tree of
    `≤ 5`-item chunks so Lean 4 never emits nested `have y :=` let-binders and
    never hits `maxRecDepth` on large blocks."""
    n = len(items)
    if n <= 5:
        return "[" + join(items, sep) + "]"
    else:
        mid = n // 2
        left = lean_list(list_slice(items, 0, mid), sep)
        right = lean_list(list_slice(items, mid, n), sep)
        return f"(List.append {left} {right})"


def body_text(scope, ops):
    """The operations `ops` as a Lean list of `Instr`."""
    return andThen(Types.collect(ops, lambda op: instr_text(scope, op), 0, []), lambda texts: Success(value=lean_list(texts, ",\n    ")))


def block_text(scope, blk):
    """One block as a Lean `Block`: parameters, body, terminator."""
    last = wrapSub(len(blk.ops), 1)
    match listGet(blk.ops, last):
        case Success(value=end):
            return andThen(Types.regs(scope, blk.args), lambda params: andThen(body_text(scope, listTake(blk.ops, last)), lambda instrs: andThen(end_text(scope, end), lambda term: Success(value=f"⟨{params}, {instrs},\n    {term}⟩"))))
        case Error:
            return Error(message=f"block {blk.name} is empty")


def function_text(fn, syms):
    """One function as a Lean `Func`."""
    scope = scope_of(fn.op, syms)
    return andThen(andThen(Promises.shared(fn.op), lambda _: Types.collect(body_blocks(fn.op), lambda blk: block_text(scope, blk), 0, [])), lambda blocks: Success(value=("⟨[\n  " + join(blocks, ",\n  ") + "]⟩") if len(blocks) <= 5 else ("⟨" + lean_list(blocks, ",\n  ") + "⟩")))


def selected(fn, wanted):
    """Whether `fn` is one the caller asked for; an empty request asks for all."""
    return isEmpty(wanted) or foldList(wanted, False, lambda hit, prefix: hit or startsWith(fn.name, prefix))


def definition(fn, syms, wanted):
    """The Lean definition of `fn`: its body, or the empty function with the reason."""
    if not selected(fn, wanted):
        return f"-- @{fn.name}: not requested\ndef fn{fn.index} : Func := ⟨[]⟩"
    else:
        match function_text(fn, syms):
            case Success(value=text):
                return f"/-- `@{fn.name}` -/\ndef fn{fn.index} : Func := {text}"
            case Error(message=message):
                return f"-- @{fn.name}: REFUSED: {message}\ndef fn{fn.index} : Func := ⟨[]⟩"


def spelled(attr):
    """A parameter type as it reads in a signature name."""
    match attr:
        case Ir.IntegerType(width=width):
            return f"i{width}"
        case Ir.LLVMPointerType():
            return "ptr"
        case _:
            return "other"


def signature(fn):
    """`name(types)`: the source name without its `$mono` suffix, and the parameter types."""
    base = unwrap_or(listGet(unwrap_or(split(fn.name, "$mono"), [fn.name]), 0), fn.name)
    match listGet(body_blocks(fn.op), 0):
        case Success(value=entry):
            return base + "(" + join(mapList(entry.arg_types, spelled), ",") + ")"
        case Error:
            return base + "()"


def index_names(fns):
    """`def «name» : Nat`, for each symbol and for each signature only one function has."""
    exact = mapList(fns, lambda fn: f"def «{fn.name}» : Nat := {fn.index}")
    unique = filterList(fns, lambda fn: signature_named(fns, fn))
    return join(listConcat(exact, mapList(unique, lambda fn: f"def «{signature(fn)}» : Nat := {fn.index}")), "\n")


def signature_named(fns, fn):
    """Whether `fn` also gets its signature as a name: no other function shares it."""
    return len(filterList(fns, lambda other: signature(other) == signature(fn))) == 1 and signature(fn) != fn.name


def translated(text):
    """Whether a definition holds a translated body."""
    return startsWith(text, "/--")


def declared(op):
    """Whether `op` is a bodyless `llvm.func` that is neither in `Ops.EXTERNS` nor a marker."""
    return op.name == "llvm.func" and isEmpty(body_blocks(op)) and not listContains(Ops.EXTERNS, sym_name(op)) and Promises.marker(sym_name(op)) == "" and Promises.assumed(sym_name(op)) == ""


def is_global(op):
    """Whether `op` is a named `llvm.mlir.global`."""
    return op.name == "llvm.mlir.global" and sym_name(op) != ""


def numbered_globals(ops):
    """Each module global assigned a distinct 64KiB-spaced non-null rodata address."""
    return foldList(ops, [], lambda acc, op: listAppend(acc, Fn(name=sym_name(op), op=op, index=wrapMul(wrapAdd(len(acc), 1), 65536))))


def symbols(module, allow_declared):
    """The defined functions, callable declarations, globals, and their numbers."""
    fns = numbered_fns(module_funcs(module, defined), 0)
    decls = numbered_fns(module_funcs(module, declared), len(fns)) if allow_declared else []
    globs = numbered_globals(module_funcs(module, is_global))
    funcs = foldList(listConcat(fns, decls), {}, lambda acc, fn: mapSet(acc, fn.name, fn.index))
    globals = foldList(globs, {}, lambda acc, g: mapSet(acc, g.name, g.index))
    places = foldList(globs, {}, lambda acc, g: mapSet(acc, "@" + g.name, unwrap_or(andThen(Ir.get_attr(g.op.properties, "global_type"), Types.stored), "")))
    named = filterList(mapList(module_funcs(module, lambda op: op.name == "llvm.func"), lambda op: Promises.assumed(sym_name(op))), lambda name: name != "")
    return Symbols(fns=fns, decls=decls, assumed=named, globs=globs, funcs=funcs, globals=globals, places=places)


def counted(op):
    """Whether the compiler emitted `op` as an instruction: not a constant or
    an address, which are operands, and not a marker call."""
    return not startsWith(op.name, "llvm.mlir.") and Promises.marker(unwrap_or(Ir.symbol_attr(op.properties, "callee"), "")) == ""


def instructions(fn):
    """How many operations of `fn`'s body are instructions."""
    return foldList(body_blocks(fn.op), 0, lambda n, blk: wrapAdd(n, len(filterList(blk.ops, counted))))


def coverage_row(syms, wanted, fn):
    """`IR-LEAN-COVERAGE`, the instruction count, 1 when translated else 0, the
    symbol, and the signature name when the function has one, tab-separated."""
    done = "1" if translated(definition(fn, syms, wanted)) else "0"
    sig = signature(fn) if signature_named(syms.fns, fn) else ""
    return f"IR-LEAN-COVERAGE\t{instructions(fn)}\t{done}\t{fn.name}\t{sig}"


def coverage(source, wanted, allow_declared) -> Result[str, str]:
    """[PROOF-COVERAGE-IR] One row per defined function: how many instructions
    it has, whether this translation covers it, and its Lean names.

    # Examples
    ```osprey
    from ir_lean import Emit

    def show():
        match Emit.coverage('"builtin.module"() ({ "llvm.func"() <{function_type = !llvm.func<i64 (i64, i64)>, sym_name = "add"}> ({ ^bb0(%arg0: i64, %arg1: i64): %0 = "llvm.add"(%arg0, %arg1) : (i64, i64) -> i64 "llvm.return"(%0) : (i64) -> () }) : () -> () }) : () -> ()', [], False):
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
    IR-LEAN-COVERAGE	2	1	add	add(i64,i64)
    ```
    """
    return andThen(Parser.parse_module(source), lambda module: Success(value=coverage_rows(symbols(module, allow_declared), wanted)))


def coverage_rows(syms, wanted):
    """Every defined function's coverage row, one per line."""
    return join(mapList(syms.fns, lambda fn: coverage_row(syms, wanted, fn)), "\n")


def lean_module(source, namespace, wanted, allow_declared) -> Result[str, str]:
    """The whole module as Lean source in `namespace`.

    # Examples
    ```osprey
    from ir_lean import Emit

    def show():
        match Emit.lean_module('"builtin.module"() ({ "llvm.func"() <{function_type = !llvm.func<i64 (i64, i64)>, sym_name = "add"}> ({ ^bb0(%arg0: i64, %arg1: i64): %0 = "llvm.add"(%arg0, %arg1) : (i64, i64) -> i64 "llvm.return"(%0) : (i64) -> () }) : () -> () }) : () -> ()', "Demo", [], False):
            case Success(value=text):
                print(join(filterList(unwrap_or(split(text, "\\n"), []), lambda line: line != ""), "\\n"))
            case Error(message=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    import LlvmSubset
    /-! Generated by ir_lean. Translated 1 of 1 defined functions. -/
    namespace Demo
    open LlvmSubset
    /-- `@add` -/
    def fn0 : Func := ⟨[
      ⟨[0, 1], [.bin 2 .add (.int 64) 0 1],
        .ret (some 2)⟩]⟩
    def module : Module := ⟨[fn0]⟩
    def «add» : Nat := 0
    def «add(i64,i64)» : Nat := 0
    end Demo
    ```
    """
    return andThen(Parser.parse_module(source), lambda module: Success(value=lean_text(symbols(module, allow_declared), namespace, wanted)))


def string_bytes(text, i, end, acc):
    """Byte values of `text[i..end)` formatted as a Lean `List Nat`."""
    if i >= end:
        return lean_list(acc, ", ")
    else:
        return string_bytes(text, wrapAdd(i, 1), end, listAppend(acc, toString(Lexer.at(text, i))))


def rodata_entry(g, defs_text):
    """`(addr, [bytes...])` for a constant string global referenced in `defs_text`, else empty."""
    if not (contains(defs_text, f" {g.index},") or contains(defs_text, f" {g.index}]") or contains(defs_text, f" {g.index})")):
        return ""
    else:
        match Ir.string_attr(g.op.properties, "value"):
            case Success(value=raw):
                n = len(raw)
                trimmed = wrapSub(n, 1) if n > 0 and Lexer.at(raw, wrapSub(n, 1)) == 0 else n
                return f"({g.index}, {string_bytes(raw, 0, trimmed, [])})"
            case Error:
                match Ir.get_attr(g.op.properties, "value"):
                    case Success(value=Ir.UnregisteredAttr(text=text)):
                        return f"({g.index}, [])" if text == "dense < 0 >" or startsWith(text, "dense<0>") else ""
                    case Success(value=_):
                        return ""
                    case Error(message=_):
                        return ""


def assumption_note(names):
    """A header line naming what the code was translated under, when there is any."""
    return "" if isEmpty(names) else "/-! ASSUMED, not checked (scripts/proof/ir-import.sh): " + join(names, ", ") + ". -/\n"


def lean_text(syms, namespace, wanted):
    """The Lean source for the module whose symbols are `syms`."""
    fns = syms.fns
    decls = syms.decls
    globs = syms.globs
    defs = mapList(fns, lambda fn: definition(fn, syms, wanted))
    defs_joined = join(defs, "\n\n")
    listed = lean_list(mapList(fns, lambda fn: f"fn{fn.index}"), ", ")
    ro_items = filterList(mapList(globs, lambda g: rodata_entry(g, defs_joined)), lambda item: item != "")
    ro_line = "" if isEmpty(ro_items) else "\ndef rodata : List (Int × List Nat) := " + lean_list(ro_items, ", ")
    decl_names = join(mapList(decls, lambda fn: f"def «{fn.name}» : Nat := {fn.index}"), "\n")
    glob_names = join(mapList(globs, lambda g: f"abbrev «global:{g.name}» : Int := {g.index}"), "\n")
    names = index_names(fns) + ("" if isEmpty(decls) else "\n" + decl_names) + ("" if isEmpty(globs) else "\n" + glob_names)
    return f"import LlvmSubset\n/-! Generated by ir_lean. Translated {len(filterList(defs, translated))} of {len(fns)} defined functions. -/\n{assumption_note(syms.assumed)}namespace {namespace}\nopen LlvmSubset\n\n" + defs_joined + f"\n\ndef module : Module := ⟨{listed}⟩{ro_line}\n\n" + names + f"\n\nend {namespace}\n"
