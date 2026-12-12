# osprey: flavor=python
# osprey: namespace=numpy
# osprey: module=Errors
"""numpy's ValueError as an Osprey effect, with numpy's exact message text.

CPython raises `ValueError` for shape and value errors; the port performs
`ValueError.fail` instead, and a caller's `checked` computation sees the same
message text in an `Error` that `str(exception)` printed in CPython. The
`checked` functions each take a computation returning one concrete type: a
`with` suite is a closure whose result type must be concrete to compile, and
the compiler does not yet accept type parameters on functions (see the port's
README). Implements [PORT-SCOPE]'s Result-instead-of-exception rule.
"""
from typing import Callable

from numpy import Layout

__all__ = [
    "ValueError", "raising", "fail", "require", "checked", "checked_float",
    "checked_int", "checked_bool", "checked_values", "checked_ints", "shape_text",
    "tuple_text", "broadcast_failed", "axis_out_of_bounds", "reshape_failed",
    "reshape_unknown_text", "broadcast_to_failed", "concat_dims_failed",
    "concat_size_failed", "squeeze_failed", "stack_shape_failed",
    "matmul_mismatch", "index_out_of_bounds", "negative_dimensions",
    "linspace_samples", "moveaxis_len", "need_one_array", "inhomogeneous",
    "broadcast_to_dims", "aligned_failed", "product_lengths",
]


@effect
class ValueError:
    """The shape and value error numpy raises, performed instead of raised:
    its control operation abandons the failing computation and answers the
    surrounding `checked` region with the message."""
    @control
    def fail(message: str) -> int:
        """Performs the ValueError carrying `message`: the surrounding `raising` or `checked` region answers with it.

        # Examples
        ```osprey native
        from numpy import Errors

        def work():
            print(f"{Errors.checked_int(lambda: fail("bad shape"))} {Errors.checked_int(lambda: require(2 < 1, "two is not less than one"))} {Errors.checked_int(lambda: require(1 < 2, "never"))}")

        match attempt(lambda: print(Errors.checked(work))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        Failure(bad shape) Failure(two is not less than one) Success(0)
        Success(0)
        ```
        """
        ...


@handler(ValueError)
class raising:
    """The ValueError policy: answer `fail` with an Error carrying numpy's
    message text, which a `checked` region turns into a Result.

    # Examples
    ```osprey native
    from numpy import Errors

    def guarded(flag):
        with Errors.raising:
            return Success(value=Errors.require(flag, "flag must hold"))

    def work():
        print(f"{guarded(True)} {guarded(False)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(0) Failure(flag must hold)
    Success(0)
    ```
    """
    def fail(message):
        return Failure(error=message)


def checked(work: Callable[[], None]) -> Result[None, str]:
    """Runs a Unit computation under the ValueError policy.

    # Examples
    ```osprey native
    from numpy import Errors

    def square(a):
        _ = Errors.require(a > 0, "must be positive")
        print(f"{a} squared is {a * a}")

    def work():
        print(f"{Errors.checked(lambda: square(3))} {Errors.checked(lambda: square(0))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3 squared is 9
    Success(0) Failure(must be positive)
    Success(0)
    ```
    """
    with raising:
        return Success(value=work())


def checked_float(work: Callable[[], float]) -> Result[float, str]:
    """Runs a float computation under the ValueError policy.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_float(lambda: 1.5)} {Errors.checked_float(lambda: toFloat(Errors.require(False, "not a number")) + 1.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(1.5) Failure(not a number)
    Success(0)
    ```
    """
    with raising:
        return Success(value=work())


def checked_int(work: Callable[[], int]) -> Result[int, str]:
    """Runs an int computation under the ValueError policy.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_int(lambda: 7)} {Errors.checked_int(lambda: Errors.require(2 < 1, "no"))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(7) Failure(no)
    Success(0)
    ```
    """
    with raising:
        return Success(value=work())


def checked_bool(work: Callable[[], bool]) -> Result[bool, str]:
    """Runs a bool computation under the ValueError policy.

    # Examples
    ```osprey native
    from numpy import Errors

    def positive(a):
        _ = Errors.require(a != 0, "zero has no sign")
        return a > 0

    def work():
        print(f"{Errors.checked_bool(lambda: positive(3))} {Errors.checked_bool(lambda: positive(0))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(true) Failure(zero has no sign)
    Success(0)
    ```
    """
    with raising:
        return Success(value=work())


def checked_values(work: Callable[[], list[float]]) -> Result[list[float], str]:
    """Runs a float-list computation under the ValueError policy.

    # Examples
    ```osprey native
    from numpy import Errors

    def squares(xs):
        _ = Errors.require(len(xs) > 0, "empty input")
        return mapList(xs, lambda x: toFloat(x) * toFloat(x))

    def work():
        print(f"{Errors.checked_values(lambda: squares([1, 2]))} {Errors.checked_values(lambda: squares([]))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([1.0, 4.0]) Failure(empty input)
    Success(0)
    ```
    """
    with raising:
        return Success(value=work())


def checked_ints(work: Callable[[], list[int]]) -> Result[list[int], str]:
    """Runs an int-list computation under the ValueError policy.

    # Examples
    ```osprey native
    from numpy import Errors

    def shape_of(xs, rows):
        _ = Errors.require(len(xs) % rows == 0, "rows must divide the elements")
        return [rows, len(xs) // rows]

    def work():
        print(f"{Errors.checked_ints(lambda: shape_of([1.0, 2.0, 3.0, 4.0], 2))} {Errors.checked_ints(lambda: shape_of([1.0, 2.0, 3.0], 2))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([2, 2]) Failure(rows must divide the elements)
    Success(0)
    ```
    """
    with raising:
        return Success(value=work())


def fail(message):
    """Performs the ValueError carrying `message`. Its int result is the
    abandon's declared type; the computation never resumes past it.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_int(lambda: fail("bad shape"))} {Errors.checked_float(lambda: toFloat(fail("x")) + 1.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Failure(bad shape) Failure(x)
    Success(0)
    ```
    """
    return perform(ValueError.fail(message))


def require(cond, message):
    """The guard every validation shares: 0 when `cond` holds, else the
    ValueError carrying `message`. Bind the result to `_` at the call site —
    a failed guard abandons the computation before the binding happens.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_int(lambda: require(1 < 2, "never"))} {Errors.checked_int(lambda: require(2 < 1, "two is not less than one"))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(0) Failure(two is not less than one)
    Success(0)
    ```
    """
    return 0 if cond else fail(message)


def product_lengths(side, has, needs):
    """The error a row-major product gives when the `side` operand ("left" or
    "right") holds `has` elements but its stated shape needs `needs`. The text
    is the GPU runtime's own `gpuMatMul` error, so both interpretations fail
    alike.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[product_lengths("left", 3, 4)]} {[product_lengths("right", 6, 9)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["gpuMatMul: left operand: has 3 elements, the stated shape needs 4"] ["gpuMatMul: right operand: has 6 elements, the stated shape needs 9"]
    Success(0)
    ```
    """
    return f"gpuMatMul: {side} operand: has {has} elements, the stated shape needs {needs}"


def shape_repr(shape, sep):
    """A parenthesised shape with `sep` between its dimensions and a trailing
    comma when it has exactly one."""
    inner = join(mapList(shape, lambda d: toString(d)), sep)
    return "(" + inner + ("," if len(shape) == 1 else "") + ")"


def shape_text(shape):
    """numpy's compact shape text: "(2,3)", "(4,)" for one dimension, "()" for
    none — the form the broadcast and reshape messages print.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[shape_text([2, 3])]} {[shape_text([4])]} {[shape_text([])]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["(2,3)"] ["(4,)"] ["()"]
    Success(0)
    ```
    """
    return shape_repr(shape, ",")


def tuple_text(shape):
    """Python's tuple repr of a shape: "(2, 3)", "(4,)", "()" — the form
    np.broadcast_shapes' message prints.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[tuple_text([2, 3])]} {[tuple_text([4])]} {[tuple_text([])]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["(2, 3)"] ["(4,)"] ["()"]
    Success(0)
    ```
    """
    return shape_repr(shape, ", ")


def broadcast_failed(a, b):
    """numpy's two-operand broadcast error text (note the trailing space).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[broadcast_failed([2, 3], [4])]} {[broadcast_failed([], [2, 2])]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["operands could not be broadcast together with shapes (2,3) (4,) "] ["operands could not be broadcast together with shapes () (2,2) "]
    Success(0)
    ```
    """
    return "operands could not be broadcast together with shapes " + shape_text(a) + " " + shape_text(b) + " "


def axis_out_of_bounds(axis, span, prefix):
    """numpy's AxisError text for `axis` against `span` dimensions, with
    numpy's role prefix ("source: ", "axis1: ") when one applies.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[axis_out_of_bounds(5, 2, "")]} {[axis_out_of_bounds(-3, 2, "source: ")]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["axis 5 is out of bounds for array of dimension 2"] ["source: : axis -3 is out of bounds for array of dimension 2"]
    Success(0)
    ```
    """
    return (prefix + ": " if prefix != "" else "") + f"axis {axis} is out of bounds for array of dimension {span}"


def reshape_failed(size, shape):
    """numpy's reshape error text.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[reshape_failed(6, [2, 4])]} {[reshape_failed(2, [2, 2])]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["cannot reshape array of size 6 into shape (2,4)"] ["cannot reshape array of size 2 into shape (2,2)"]
    Success(0)
    ```
    """
    return f"cannot reshape array of size {size} into shape {shape_text(shape)}"


def dim_text(d):
    """One requested reshape dimension: negative ones print as `newaxis`, else the number."""
    return "newaxis" if d < 0 else toString(d)


def reshape_unknown_text(size, requested, unknown):
    """numpy's reshape error text when the unknown dimension cannot resolve:
    a leading unknown disappears from the text, any other prints as
    `newaxis`, and a lone dimension prints without a trailing comma.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[reshape_unknown_text(6, [2, -1, 5], 1)]} {[reshape_unknown_text(6, [-1, 4], 0)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["cannot reshape array of size 6 into shape (2,newaxis,5)"] ["cannot reshape array of size 6 into shape (4)"]
    Success(0)
    ```
    """
    dims = requested if unknown != 0 else drop_first(requested)
    inner = join(Layout.map_indexed(dims, lambda d: dim_text(unwrap_or(listGet(dims, d), 0))), ",")
    return f"cannot reshape array of size {size} into shape ({inner})"


def drop_first(xs):
    """`xs` without its first element."""
    return toList(map(range(1, len(xs)), lambda d: unwrap_or(listGet(xs, d), 0)))


def broadcast_to_failed(original, requested):
    """np.broadcast_to's error text (note the two spaces before `and`).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[broadcast_to_failed([2, 1], [3, 5])]} {[broadcast_to_failed([3], [2])]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["operands could not be broadcast together with remapped shapes [original->remapped]: (2,1)  and requested shape (3,5)"] ["operands could not be broadcast together with remapped shapes [original->remapped]: (3,)  and requested shape (2,)"]
    Success(0)
    ```
    """
    gap = len(requested) - len(original)
    remapped = listConcat(toList(map(range(gap), lambda _: 1)), original)
    return "operands could not be broadcast together with remapped shapes [original->remapped]: " + shape_text(remapped) + "  and requested shape " + shape_text(requested)


def arrays_have(i, has_i, j, has_j):
    """numpy's shared mismatch clause: what the arrays at index `i` and `j` each have."""
    return f"the array at index {i} has {has_i} and the array at index {j} has {has_j}"


def concat_dims_failed(i, nd_i, j, nd_j):
    """np.concatenate's ndim mismatch error text.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[concat_dims_failed(0, 2, 1, 3)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["all the input arrays must have same number of dimensions, but the array at index 0 has 2 dimension(s) and the array at index 1 has 3 dimension(s)"]
    Success(0)
    ```
    """
    return "all the input arrays must have same number of dimensions, but " + arrays_have(i, f"{nd_i} dimension(s)", j, f"{nd_j} dimension(s)")


def concat_size_failed(d, i, s_i, j, s_j):
    """np.concatenate's non-axis size mismatch error text.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[concat_size_failed(1, 0, 3, 1, 4)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["all the input array dimensions except for the concatenation axis must match exactly, but along dimension 1, the array at index 0 has size 3 and the array at index 1 has size 4"]
    Success(0)
    ```
    """
    return f"all the input array dimensions except for the concatenation axis must match exactly, but along dimension {d}, " + arrays_have(i, f"size {s_i}", j, f"size {s_j}")


def squeeze_failed():
    """np.squeeze's error text for a non-singleton selected axis.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[squeeze_failed()]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["cannot select an axis to squeeze out which has size not equal to one"]
    Success(0)
    ```
    """
    return "cannot select an axis to squeeze out which has size not equal to one"


def stack_shape_failed():
    """np.stack's error text for mismatched input shapes.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[stack_shape_failed()]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["all input arrays must have the same shape"]
    Success(0)
    ```
    """
    return "all input arrays must have the same shape"


def matmul_mismatch(k_b, k_a):
    """np.matmul's core-dimension mismatch error text.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[matmul_mismatch(4, 3)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["matmul: Input operand 1 has a mismatch in its core dimension 0, with gufunc signature (n?,k),(k,m?)->(n?,m?) (size 4 is different from 3)"]
    Success(0)
    ```
    """
    return f"matmul: Input operand 1 has a mismatch in its core dimension 0, with gufunc signature (n?,k),(k,m?)->(n?,m?) (size {k_b} is different from {k_a})"


def index_out_of_bounds(index, axis, size):
    """np.take's IndexError text (folded into the ValueError effect).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[index_out_of_bounds(5, 0, 3)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["index 5 is out of bounds for axis 0 with size 3"]
    Success(0)
    ```
    """
    return f"index {index} is out of bounds for axis {axis} with size {size}"


def negative_dimensions():
    """np.eye's error text for a negative dimension.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[negative_dimensions()]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["negative dimensions are not allowed"]
    Success(0)
    ```
    """
    return "negative dimensions are not allowed"


def linspace_samples(num):
    """np.linspace's error text for a negative sample count.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[linspace_samples(-1)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["Number of samples, -1, must be non-negative."]
    Success(0)
    ```
    """
    return f"Number of samples, {num}, must be non-negative."


def moveaxis_len():
    """np.moveaxis's error text for mismatched source/destination counts.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[moveaxis_len()]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["`source` and `destination` arguments must have the same number of elements"]
    Success(0)
    ```
    """
    return "`source` and `destination` arguments must have the same number of elements"


def need_one_array(op):
    """The error np.concatenate/stack print for an empty input tuple.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[need_one_array("concatenate")]} {[need_one_array("stack")]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["need at least one array to concatenate"] ["need at least one array to stack"]
    Success(0)
    ```
    """
    return f"need at least one array to {op}"


def inhomogeneous(level, shape):
    """np.asarray's error text for a ragged nested list.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[inhomogeneous(1, [2])]} {[inhomogeneous(2, [2, 1])]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["setting an array element with a sequence. The requested array has an inhomogeneous shape after 1 dimensions. The detected shape was (2,) + inhomogeneous part."] ["setting an array element with a sequence. The requested array has an inhomogeneous shape after 2 dimensions. The detected shape was (2, 1) + inhomogeneous part."]
    Success(0)
    ```
    """
    return f"setting an array element with a sequence. The requested array has an inhomogeneous shape after {level} dimensions. The detected shape was {tuple_text(shape)} + inhomogeneous part."


def broadcast_to_dims():
    """np.broadcast_to's error text when the input has more dimensions than
    the requested shape.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[broadcast_to_dims()]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["input operand has more dimensions than allowed by the axis remapping"]
    Success(0)
    ```
    """
    return "input operand has more dimensions than allowed by the axis remapping"


def aligned_failed(a_shape, b_shape, ka, a_axis, kb, b_axis):
    """np.dot/np.inner's contraction mismatch error text.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{[aligned_failed([2, 3], [4, 5], 3, 1, 4, 0)]} {[aligned_failed([2], [3], 2, 0, 3, 0)]}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["shapes (2,3) and (4,5) not aligned: 3 (dim 1) != 4 (dim 0)"] ["shapes (2,) and (3,) not aligned: 2 (dim 0) != 3 (dim 0)"]
    Success(0)
    ```
    """
    return f"shapes {shape_text(a_shape)} and {shape_text(b_shape)} not aligned: {ka} (dim {a_axis}) != {kb} (dim {b_axis})"
