# osprey: flavor=python
# osprey: namespace=ir_lean
# osprey: module=Promises
"""What the compiler promises about an operation ([IR-LEAN-POISON]).

LLVM's flags say that an answer is poison unless something holds: `nsw` and
`nuw` that it fits the word, `inbounds` that an address stays in its
allocation, `exact`, `disjoint` and `nneg` that no bit is lost. A promise is
carried into the Lean instruction, which faults where LLVM's answer is poison,
or the operation is refused. None is ever dropped.
"""

from xdsl import Ir

__all__ = ["wrapping", "inbounds", "disjoint", "broken", "marker", "assumed", "shared"]

NO_WRAP = ["", " true false", " false true", " true true"]
"""The Lean `signed unsigned` arguments for `overflowFlags` 0 to 3: `nsw` is 1, `nuw` 2."""

CAN_CARRY = ["add", "sub", "mul", "shl", "trunc"]
"""The operations whose `nsw` and `nuw` the Lean semantics has a meaning for."""

STAYS_INSIDE = [3, 7]
"""`noWrapFlags` of `inbounds` and `inbounds nuw`. The Lean address is an
offset that never goes below zero, so `inbounds` covers `nuw`."""

REFUSED = ["isExact", "isDisjoint", "nonNeg"]
"""Flags no operation of the subset may carry, but for an `or` with `disjoint`."""

MARKER = "osprey.promise."
"""The prefix of the calls `scripts/proof/ir-import.sh` writes for what the MLIR importer would drop."""


ASSUMED = "osprey.assumed."
"""The prefix of the declarations by which the same script names what it took
out of the code and no run can check."""


def assumed(name):
    """The assumption a declaration names, or empty text for any other symbol.

    # Examples
    ```osprey
    from ir_lean import Promises

    print(f"[{Promises.assumed('osprey.assumed.loops_end')}] [{Promises.assumed('osp_retain')}]")
    ```
    ```output
    [loops_end] []
    ```
    """
    return drop(name, len(ASSUMED)) if startsWith(name, ASSUMED) else ""


def flags(op, name):
    """The integer flags property `name`, 0 when the operation carries none."""
    match Ir.int_attr(op.properties, name):
        case Success(value=number):
            return number
        case Error(message=_):
            return 0


def wrapping(op, kind) -> Result[str, str]:
    """The Lean arguments for `nsw` and `nuw` on the operation `kind`: empty when it carries neither.

    # Examples
    ```osprey
    from ir_lean import Promises
    from xdsl import Ir

    def added(number):
        return Ir.Operation(name="llvm.add", results=[], operands=[], successors=[], properties=[Ir.NamedAttr(name="overflowFlags", value=Ir.IntegerAttr(value=number, type=Ir.IntegerType(width=32)))], attributes=[], regions=[], operand_types=[], result_types=[], line=1)

    print(f"[{Promises.wrapping(added(0), 'add')}] [{Promises.wrapping(added(3), 'add')}] [{Promises.wrapping(added(1), 'xor')}]")
    ```
    ```output
    [Success()] [Success( true true)] [Error(a xor that promises not to wrap is outside the subset)]
    ```
    """
    number = flags(op, "overflowFlags")
    if number == 0 or listContains(CAN_CARRY, kind):
        match listGet(NO_WRAP, number):
            case Success(value=text):
                return Success(value=text)
            case Error(message=_):
                return Error(message=f"overflow flags {number} are outside the subset")
    else:
        return Error(message=f"a {kind} that promises not to wrap is outside the subset")


def inbounds(op) -> Result[bool, str]:
    """Whether a `getelementptr` promises to stay in its allocation.

    # Examples
    ```osprey
    from ir_lean import Promises
    from xdsl import Ir

    def address(number):
        return Ir.Operation(name="llvm.getelementptr", results=[], operands=[], successors=[], properties=[Ir.NamedAttr(name="noWrapFlags", value=Ir.IntegerAttr(value=number, type=Ir.IntegerType(width=32)))], attributes=[], regions=[], operand_types=[], result_types=[], line=1)

    print(f"{Promises.inbounds(address(0))} {Promises.inbounds(address(7))} {Promises.inbounds(address(2))}")
    ```
    ```output
    Success(false) Success(true) Error(address flags 2 are outside the subset)
    ```
    """
    number = flags(op, "noWrapFlags")
    if number == 0:
        return Success(value=False)
    elif listContains(STAYS_INSIDE, number):
        return Success(value=True)
    else:
        return Error(message=f"address flags {number} are outside the subset")


def disjoint(op):
    """Whether an `or` promises that its operands share no bit.

    # Examples
    ```osprey
    from ir_lean import Promises
    from xdsl import Ir

    def joined(names):
        return Ir.Operation(name="llvm.or", results=[], operands=[], successors=[], properties=mapList(names, lambda name: Ir.NamedAttr(name=name, value=Ir.UnitAttr())), attributes=[], regions=[], operand_types=[], result_types=[], line=1)

    print(f"{Promises.disjoint(joined([]))} {Promises.disjoint(joined(['isDisjoint']))}")
    ```
    ```output
    false true
    ```
    """
    return op.name == "llvm.or" and match_attr(op, "isDisjoint")


def fast_math(op):
    """Whether the operation carries a fast-math flag."""
    match Ir.get_attr(op.properties, "fastmathFlags"):
        case Success(value=Ir.UnregisteredAttr(text=text)):
            return not contains(text, "none")
        case Success(value=_):
            return True
        case Error(message=_):
            return False


def broken(op, kind) -> Result[bool, str]:
    """An `Error` naming the first promise of `kind` that the subset has no meaning for.

    # Examples
    ```osprey
    from ir_lean import Promises
    from xdsl import Ir

    def shifted(names):
        return Ir.Operation(name="llvm.lshr", results=[], operands=[], successors=[], properties=mapList(names, lambda name: Ir.NamedAttr(name=name, value=Ir.UnitAttr())), attributes=[], regions=[], operand_types=[], result_types=[], line=1)

    print(f"{Promises.broken(shifted([]), 'lshr')} {Promises.broken(shifted(['isExact']), 'lshr')}")
    ```
    ```output
    Success(false) Error(a lshr with isExact is outside the subset)
    ```
    """
    carried = filterList(REFUSED, lambda name: match_attr(op, name))
    match listGet(carried, 0):
        case Success(value=name):
            return Error(message=f"a {kind} with {name} is outside the subset")
        case Error(message=_):
            return Error(message=f"a {kind} with fast-math flags is outside the subset") if fast_math(op) else Success(value=False)


def match_attr(op, name):
    """Whether the operation has the property or attribute `name`."""
    match Ir.get_attr(op.properties + op.attributes, name):
        case Success(value=_):
            return True
        case Error(message=_):
            return False


def marker(name):
    """The promise a marker call spells out (`samesign`, `range`), or empty text for any other callee.

    # Examples
    ```osprey
    from ir_lean import Promises

    print(f"[{Promises.marker('osprey.promise.samesign.i64')}] [{Promises.marker('osp_retain')}]")
    ```
    ```output
    [samesign] []
    ```
    """
    if startsWith(name, MARKER):
        return unwrap_or(listGet(unwrap_or(split(drop(name, len(MARKER)), "."), []), 0), "")
    else:
        return ""


def copied(attrs) -> bool:
    """Whether a parameter's attributes make the callee work on its own copy of the memory the pointer names."""
    match attrs:
        case Ir.DictionaryAttr(names=names):
            return listContains(names, "llvm.byval") or listContains(names, "llvm.inalloca") or listContains(names, "llvm.preallocated")
        case _:
            return False


def shared(op) -> Result[str, str]:
    """Refuses a function or a call with an argument that is copied: the Lean callee gets the caller's memory.

    # Examples
    ```osprey
    from ir_lean import Promises
    from xdsl import Ir

    def call(promise):
        return Ir.Operation(name="llvm.call", results=[], operands=[], successors=[], properties=[Ir.NamedAttr(name="arg_attrs", value=Ir.ArrayAttr(data=[Ir.DictionaryAttr(names=[promise], values=[Ir.UnitAttr()])]))], attributes=[], regions=[], operand_types=[], result_types=[], line=1)

    print(f"[{Promises.shared(call('llvm.noundef'))}] [{Promises.shared(call('llvm.byval'))}]")
    ```
    ```output
    [Success()] [Error(an argument passed as a copy (byval) is outside the subset)]
    ```
    """
    match Ir.get_attr(op.properties, "arg_attrs"):
        case Success(value=Ir.ArrayAttr(data=data)):
            return Error(message="an argument passed as a copy (byval) is outside the subset") if foldList(data, False, lambda hit, attrs: hit or copied(attrs)) else Success(value="")
        case Success(value=_):
            return Success(value="")
        case Error(message=_):
            return Success(value="")
