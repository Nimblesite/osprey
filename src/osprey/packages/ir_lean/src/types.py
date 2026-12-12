# osprey: flavor=python
# osprey: namespace=ir_lean
# osprey: module=Types
"""Names and types as Lean text ([IR-LEAN-TRANSLATE]).

A function's values and blocks are numbered in order of first definition; the
Lean semantics looks registers up by number. A type or a name the subset has
no form for is an `Error` naming it, never a guess.
"""

from xdsl import Ir

__all__ = ["Scope", "ty", "reg", "regs", "block", "collect"]


class Scope:
    """What one function's operations can name: its values, the values that
    are integer constants, its blocks, the module's defined functions, and its
    module-level globals."""
    values: dict[str, int]
    consts: dict[str, int]
    blocks: dict[str, int]
    funcs: dict[str, int]
    globals: dict[str, int]


def collect(items, convert, i, acc):
    """`convert` applied to every item from index `i`, stopping at the first failure.

    # Examples
    ```osprey
    from ir_lean import Types

    def show():
        match andThen(Types.collect(["a", "b"], lambda s: Success(value=s + "!"), 0, []), lambda texts: Success(value=join(texts, " "))):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    a! b!
    ```
    """
    match listGet(items, i):
        case Success(value=item):
            return andThen(convert(item), lambda text: collect(items, convert, wrapAdd(i, 1), listAppend(acc, text)))
        case Failure:
            return Success(value=acc)


def each(items, convert) -> Result[str, str]:
    """`[a, b, ...]`: every item converted, as a Lean list."""
    return andThen(collect(items, convert, 0, []), lambda texts: Success(value="[" + join(texts, ", ") + "]"))


def ty(attr) -> Result[str, str]:
    """A type as a Lean `LlvmSubset.Ty` term.

    # Examples
    ```osprey
    from ir_lean import Types
    from xdsl import Ir

    def show():
        match Types.ty(Ir.LLVMStructType(struct_name="", elements=[Ir.IntegerType(width=64), Ir.LLVMPointerType()])):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)
        match Types.ty(Ir.UnregisteredAttr(text="f32")):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    (.struct [(.int 64), .ptr])
    type f32 is outside the subset
    ```
    """
    match attr:
        case Ir.IntegerType(width=width):
            return Success(value=f"(.int {width})")
        case Ir.LLVMPointerType():
            return Success(value=".ptr")
        case Ir.LLVMStructType(elements=elements):
            return andThen(each(elements, ty), lambda fields: Success(value=f"(.struct {fields})"))
        case Ir.LLVMArrayType(size=size, elt=elt):
            return andThen(ty(elt), lambda inner: Success(value=f"(.array {size} {inner})"))
        case Ir.UnregisteredAttr(text=text):
            return Success(value=".f64") if text == "f64" else Failure(error=f"type {text} is outside the subset")
        case _:
            return Failure(error="an attribute that is not a first-class type")


def numbered(table, name, kind):
    """The number `table` gives `name`, or why it does not."""
    match mapGet(table, name):
        case Success(value=number):
            return Success(value=toString(number))
        case Failure:
            return Failure(error=f"{kind} {name} is not defined in this function")


def reg(scope, name) -> Result[str, str]:
    """The number of the value `name`.

    # Examples
    ```osprey
    from ir_lean import Types

    def show():
        scope = Types.Scope(values=mapSet(mapSet(mapSet({}, "%a", 0), "%b", 1), "%0", 2), consts={}, blocks=mapSet({}, "^bb1", 0), funcs={}, globals={})
        match Types.reg(scope, "%b"):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)
        match Types.reg(scope, "%z"):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1
    value %z is not defined in this function
    ```
    """
    return numbered(scope.values, name, "value")


def regs(scope, names) -> Result[str, str]:
    """`[n, ...]`: the numbers of the values `names`.

    # Examples
    ```osprey
    from ir_lean import Types

    def show():
        scope = Types.Scope(values=mapSet(mapSet(mapSet({}, "%a", 0), "%b", 1), "%0", 2), consts={}, blocks=mapSet({}, "^bb1", 0), funcs={}, globals={})
        match Types.regs(scope, ["%0", "%a"]):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [2, 0]
    ```
    """
    return each(names, lambda name: reg(scope, name))


def block(scope, name) -> Result[str, str]:
    """The number of the block `name`.

    # Examples
    ```osprey
    from ir_lean import Types

    def show():
        scope = Types.Scope(values=mapSet(mapSet(mapSet({}, "%a", 0), "%b", 1), "%0", 2), consts={}, blocks=mapSet({}, "^bb1", 0), funcs={}, globals={})
        match Types.block(scope, "^bb1"):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)
        match Types.block(scope, "^bb9"):
            case Success(value=text):
                print(text)
            case Failure(error=m):
                print(m)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0
    block ^bb9 is not defined in this function
    ```
    """
    return numbered(scope.blocks, name, "block")
