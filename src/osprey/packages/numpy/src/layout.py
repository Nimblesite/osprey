# osprey: flavor=python
# osprey: namespace=numpy
# osprey: module=Layout
"""The pure shape and index engine every module of the port shares.

Sizes, row-major strides, broadcasting, axis normalisation and the arithmetic
that maps an output index to a source offset, plus the three gather engines
that build one buffer over an output index space while reading their operands
at broadcast or permuted offsets — the single construction path the port's
performance rule requires. Validation guards perform `Errors.ValueError` with
numpy's message text; everything else is pure list arithmetic.
"""
from typing import Callable

from numpy import Errors, Storage

__all__ = [
    "flat_size", "strides_of", "offset_of", "coords_of", "ravel_index",
    "broadcast_two", "broadcast_shapes", "broadcast_strides", "compatible",
    "normalize_axis", "normalize_axes", "resolve_reshape", "drop_at",
    "second_dim", "diag_extent",
    "insert_at", "set_at", "permuted", "swap_perm", "moveaxis_perm",
    "axis_of", "contains", "map_indexed",
]


def map_indexed(xs, read):
    """`xs` rebuilt with its indices: element `i` of the result is `read(i)`.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{map_indexed([10, 20, 30], lambda i: i * 2)} {map_indexed([5, 6], lambda i: unwrap_or(listGet([9, 8], i), 0))} {map_indexed([], lambda i: i)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [0, 2, 4] [9, 8] []
    Success(0)
    ```
    """
    return toList(map(range(len(xs)), read))


def flat_size(shape):
    """The number of elements a shape holds: the product of its dimensions,
    1 for rank 0.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{flat_size([2, 3, 4])} {flat_size([5])} {flat_size([])} {flat_size([2, 0, 5])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    24 5 1 0
    Success(0)
    ```
    """
    return fold(range(len(shape)), 1, lambda acc, d: acc * unwrap_or(listGet(shape, d), 1))


def second_dim(shape):
    """The extent of the second axis, 0 when the shape has none.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{second_dim([2, 3])} {second_dim([4])} {second_dim([])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3 0 0
    Success(0)
    ```
    """
    return unwrap_or(listGet(shape, 1), 0)


def diag_extent(shape):
    """The diagonal length of the first two axes.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{diag_extent([2, 3])} {diag_extent([4, 2, 5])} {diag_extent([3])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    2 2 0
    Success(0)
    ```
    """
    m = unwrap_or(listGet(shape, 0), 0)
    n = second_dim(shape)
    return m if m < n else n


def strides_of(shape):
    """Row-major strides: the element count one step along each dimension
    moves. The stride of the last dimension is 1; a rank-0 shape has none.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{strides_of([2, 3, 4])} {strides_of([5])} {strides_of([])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [12, 4, 1] [1] []
    Success(0)
    ```
    """
    return map_indexed(shape, lambda d: fold(range(d + 1, len(shape)), 1, lambda acc, k: acc * unwrap_or(listGet(shape, k), 1)))


def offset_of(i, shape, strides):
    """The flat offset of output index `i` over `shape`, given strides that
    may be permuted or zero (broadcast): the sum of each dimension's
    coordinate times its stride.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{offset_of(7, [2, 3], [3, 1])} {offset_of(5, [2, 3], [0, 1])} {offset_of(3, [2, 2], [1, 2])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1 2 3
    Success(0)
    ```
    """
    coordinates = coords_of(i, shape)
    return fold(range(len(shape)), 0, lambda acc, d: acc + unwrap_or(listGet(coordinates, d), 0) * unwrap_or(listGet(strides, d), 0))


def coords_of(i, shape):
    """The coordinates of flat index `i` over `shape` (unravel).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{coords_of(7, [2, 3, 4])} {coords_of(5, [3])} {coords_of(0, [])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [0, 1, 3] [2] []
    Success(0)
    ```
    """
    return map_indexed(shape, lambda d: (i // unwrap_or(listGet(strides_of(shape), d), 1)) % unwrap_or(listGet(shape, d), 1))


def ravel_index(coords, shape):
    """The flat index of `coords` over `shape` (ravel).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{ravel_index([0, 1, 3], [2, 3, 4])} {ravel_index([2], [3])} {ravel_index([], [])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    7 2 0
    Success(0)
    ```
    """
    return fold(range(len(shape)), 0, lambda acc, d: acc + unwrap_or(listGet(coords, d), 0) * unwrap_or(listGet(strides_of(shape), d), 0))


def dim_from_right(shape, k):
    """The k-th dimension of a shape counted from the right, 1 past its rank
    (the missing dimensions of a broadcast operand)."""
    return unwrap_or(listGet(shape, len(shape) - 1 - k), 1)


def mergeable(x, y):
    """One broadcast dimension pair: equal sizes, or one of them is 1."""
    return x == y or x == 1 or y == 1


def merged_dim(x, y, a, b):
    """One broadcast dimension after its guard: a 1 stretches to the other,
    and equal sizes pass through."""
    _g = Errors.require(mergeable(x, y), Errors.broadcast_failed(a, b))
    return y if x == 1 else x


def broadcast_two(a, b):
    """numpy's broadcast of two shapes, failing with the two-operand message
    binary operations print.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_ints(lambda: broadcast_two([2, 1], [1, 3]))} {Errors.checked_ints(lambda: broadcast_two([2, 1], [2]))} {Errors.checked_ints(lambda: broadcast_two([2, 3], [4]))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([2, 3]) Success([2, 2]) Failure(operands could not be broadcast together with shapes (2,3) (4,) )
    Success(0)
    ```
    """
    rank = len(a) if len(a) > len(b) else len(b)
    return toList(map(range(rank), lambda d: merged_dim(dim_from_right(a, rank - 1 - d), dim_from_right(b, rank - 1 - d), a, b)))


def compatible(a, b):
    """Whether two shapes broadcast (numpy's rule), without numpy's error.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{compatible([2, 1], [1, 3])} {compatible([2, 3], [4])} {compatible([], [2])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true false true
    Success(0)
    ```
    """
    rank = len(a) if len(a) > len(b) else len(b)
    return fold(range(rank), True, lambda ok, k: ok and mergeable(dim_from_right(a, k), dim_from_right(b, k)))


def clash_at(running, shape, k):
    """Whether dimension `k` counted from the right clashes between shapes."""
    x = dim_from_right(running, k)
    y = dim_from_right(shape, k)
    return x != y and x != 1 and y != 1


def first_setter(shapes, j, k):
    """The first shape before `j` holding a size other than 1 at dimension
    `k` from the right: the shape numpy's broadcast message names."""
    return fold(range(j), j, lambda first, t: t if first == j and dim_from_right(unwrap_or(listGet(shapes, t), []), k) != 1 else first)


def mismatch_text(running, shape, shapes, j):
    """np.broadcast_shapes' error text: the most significant clashing
    dimension, the first earlier shape that set it, and the offender."""
    rank = len(running) if len(running) > len(shape) else len(shape)
    k = fold(range(rank), -1, lambda worst, t: t if clash_at(running, shape, t) else worst)
    i = first_setter(shapes, j, k)
    return "shape mismatch: objects cannot be broadcast to a single shape.  Mismatch is between arg " + toString(i) + " with shape " + Errors.tuple_text(unwrap_or(listGet(shapes, i), [])) + " and arg " + toString(j) + " with shape " + Errors.tuple_text(shape)


def merge_into(running, shape, shapes, j):
    """One np.broadcast_shapes fold step: merge `shape` into `running`, or
    perform numpy's multi-operand message."""
    _g = Errors.require(compatible(running, shape), mismatch_text(running, shape, shapes, j))
    return broadcast_two(running, shape)


def broadcast_shapes(shapes):
    """np.broadcast_shapes over a list of shapes: a left fold that stops at
    the first shape that cannot join, with numpy's multi-operand error.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_ints(lambda: broadcast_shapes([[2, 1], [1, 3]]))} {Errors.checked_ints(lambda: broadcast_shapes([[1], [3, 1], [2]]))} {Errors.checked_ints(lambda: broadcast_shapes([[2], [3]]))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([2, 3]) Success([3, 2]) Failure(shape mismatch: objects cannot be broadcast to a single shape.  Mismatch is between arg 0 with shape (2,) and arg 1 with shape (3,))
    Success(0)
    ```
    """
    first = unwrap_or(listGet(shapes, 0), [])
    return fold(range(1, len(shapes)), first, lambda running, j: merge_into(running, unwrap_or(listGet(shapes, j), []), shapes, j))


def broadcast_strides(shape, out_shape):
    """The strides of `shape` right-aligned inside `out_shape`: zero along the
    dimensions it broadcasts, so a gather repeats its elements there.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{broadcast_strides([3, 1], [2, 3, 4])} {broadcast_strides([2, 3], [2, 3])} {broadcast_strides([1], [4])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [0, 1, 0] [3, 1] [0]
    Success(0)
    ```
    """
    inner = strides_of(shape)
    gap = len(out_shape) - len(shape)
    return map_indexed(out_shape, lambda d: 0 if d < gap or unwrap_or(listGet(shape, d - gap), 1) == 1 else unwrap_or(listGet(inner, d - gap), 0))


def normalize_axis(axis, span, prefix):
    """Normalises a possibly-negative axis against `span` valid dimensions
    (`span` is ndim for existing axes, ndim + 1 where an axis may be
    inserted), failing with numpy's AxisError text.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_int(lambda: normalize_axis(-1, 3, ""))} {Errors.checked_int(lambda: normalize_axis(1, 3, ""))} {Errors.checked_int(lambda: normalize_axis(3, 3, "axis1: "))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(2) Success(1) Failure(axis1: : axis 3 is out of bounds for array of dimension 3)
    Success(0)
    ```
    """
    _g = Errors.require(axis >= 0 - span and axis < span, Errors.axis_out_of_bounds(axis, span, prefix))
    return axis if axis >= 0 else axis + span


def axis_of(a, axis):
    """A reduction's normalised axis, with numpy's 0-d exception: axis 0 or
    -1 of a rank-0 array is the array itself, not an error.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_int(lambda: axis_of([2, 3], -1))} {Errors.checked_int(lambda: axis_of([], 0))} {Errors.checked_int(lambda: axis_of([], 1))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(1) Success(0) Failure(axis 1 is out of bounds for array of dimension 0)
    Success(0)
    ```
    """
    if len(a) == 0:
        _g = Errors.require(axis == 0 or axis == -1, Errors.axis_out_of_bounds(axis, 0, ""))
        return 0
    else:
        return normalize_axis(axis, len(a), "")


def contains(xs, x):
    """Whether `x` appears in `xs`.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{contains([1, 2], 2)} {contains([1, 2], 3)} {contains([], 0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true false false
    Success(0)
    ```
    """
    return fold(range(len(xs)), False, lambda found, i: found or unwrap_or(listGet(xs, i), 0) == x)


def has_repeats(xs):
    """Whether any value appears twice."""
    return fold(range(len(xs)), False, lambda bad, i: bad or contains(drop_at(xs, i), unwrap_or(listGet(xs, i), 0)))


def normalize_axes(axes, ndim):
    """Normalises a transpose axis list: every axis in range, none repeated,
    and one per dimension, with numpy's transpose messages.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_ints(lambda: normalize_axes([-1, 0], 2))} {Errors.checked_ints(lambda: normalize_axes([1], 2))} {Errors.checked_ints(lambda: normalize_axes([1, 1], 2))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([1, 0]) Failure(axes don't match array) Failure(repeated axis in transpose)
    Success(0)
    ```
    """
    _g = Errors.require(len(axes) == ndim, "axes don't match array")
    normed = map_indexed(axes, lambda i: normalize_axis(unwrap_or(listGet(axes, i), 0), ndim, ""))
    _g2 = Errors.require(not has_repeats(normed), "repeated axis in transpose")
    return normed


def drop_at(xs, i):
    """`xs` without its `i`-th element.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{drop_at([1, 2, 3], 1)} {drop_at([1, 2, 3], 0)} {drop_at([1, 2, 3], 2)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1, 3] [2, 3] [1, 2]
    Success(0)
    ```
    """
    return fold(range(len(xs)), [], lambda acc, d: acc if d == i else listAppend(acc, unwrap_or(listGet(xs, d), 0)))


def insert_at(xs, i, x):
    """`xs` with `x` inserted at position `i`.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{insert_at([1, 3], 1, 2)} {insert_at([1, 2], 2, 9)} {insert_at([], 0, 7)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1, 2, 3] [1, 2, 9] [7]
    Success(0)
    ```
    """
    return fold(range(len(xs) + 1), [], lambda acc, d: listAppend(acc, x) if d == i else listAppend(acc, unwrap_or(listGet(xs, d if d < i else d - 1), 0)))


def set_at(xs, i, x):
    """`xs` with its `i`-th element replaced by `x`.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{set_at([1, 2, 3], 1, 9)} {set_at([1, 2, 3], 0, 0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1, 9, 3] [0, 2, 3]
    Success(0)
    ```
    """
    return map_indexed(xs, lambda d: x if d == i else unwrap_or(listGet(xs, d), 0))


def permuted(shape, axes):
    """The output shape of a transpose: shape[axes[0]], shape[axes[1]], ...

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{permuted([2, 3, 4], [2, 0, 1])} {permuted([2, 3], [1, 0])}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [4, 2, 3] [3, 2]
    Success(0)
    ```
    """
    return mapList(axes, lambda a: unwrap_or(listGet(shape, a), 0))


def swap_perm(ndim, a, b):
    """The axis permutation swapaxes applies.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{swap_perm(3, 0, 2)} {swap_perm(4, 1, 2)} {swap_perm(2, 0, 0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [2, 1, 0] [0, 2, 1, 3] [0, 1]
    Success(0)
    ```
    """
    return toList(map(range(ndim), lambda d: a if d == b else (b if d == a else d)))


def moved_axis(position, sources, dests, free_axes, free_positions):
    """The source axis landing at `position` under moveaxis: a destination's
    moved source, else the next unlisted axis in order."""
    d = fold(range(len(dests)), -1, lambda found, t: t if found < 0 and unwrap_or(listGet(dests, t), 0) == position else found)
    if d >= 0:
        return unwrap_or(listGet(sources, d), 0)
    else:
        r = fold(range(len(free_positions)), -1, lambda found, t: t if found < 0 and unwrap_or(listGet(free_positions, t), 0) == position else found)
        return unwrap_or(listGet(free_axes, r), 0)


def moveaxis_perm(ndim, sources, dests):
    """The axis permutation moveaxis applies, validated: moved axes land on
    their destinations and the rest keep their relative order, with numpy's
    AxisError and repeat messages.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_ints(lambda: moveaxis_perm(3, [0], [2]))} {Errors.checked_ints(lambda: moveaxis_perm(4, [0, 2], [3, 1]))} {Errors.checked_ints(lambda: moveaxis_perm(3, [0], [0, 1]))} {Errors.checked_ints(lambda: moveaxis_perm(3, [0, 0], [1, 2]))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([1, 2, 0]) Success([1, 2, 3, 0]) Failure(`source` and `destination` arguments must have the same number of elements) Failure(repeated axis in `source` argument)
    Success(0)
    ```
    """
    _g = Errors.require(len(sources) == len(dests), "`source` and `destination` arguments must have the same number of elements")
    normed_sources = map_indexed(sources, lambda i: normalize_axis(unwrap_or(listGet(sources, i), 0), ndim, "source"))
    normed_dests = map_indexed(dests, lambda i: normalize_axis(unwrap_or(listGet(dests, i), 0), ndim, "destination"))
    _g2 = Errors.require(not has_repeats(normed_sources), "repeated axis in `source` argument")
    _g3 = Errors.require(not has_repeats(normed_dests), "repeated axis in `destination` argument")
    return moveaxis_target(ndim, normed_sources, normed_dests)


def moveaxis_target(ndim, sources, dests):
    """The validated moveaxis permutation over normalised axes."""
    free_positions = filterList(toList(map(range(ndim), lambda p: p)), lambda p: not contains(dests, p))
    free_axes = filterList(toList(map(range(ndim), lambda a: a)), lambda a: not contains(sources, a))
    return toList(map(range(ndim), lambda p: moved_axis(p, sources, dests, free_axes, free_positions)))


def first_negative(xs):
    """The index of the first negative element, -1 when there is none."""
    return fold(range(len(xs)), -1, lambda found, i: i if found < 0 and unwrap_or(listGet(xs, i), 0) < 0 else found)


def negative_count(xs):
    """How many elements are negative."""
    return fold(range(len(xs)), 0, lambda count, i: count + (1 if unwrap_or(listGet(xs, i), 0) < 0 else 0))


def known_product(requested):
    """The product of a requested shape's non-negative dimensions."""
    return fold(range(len(requested)), 1, lambda acc, d: acc * (1 if unwrap_or(listGet(requested, d), 0) < 0 else unwrap_or(listGet(requested, d), 1)))


def resolve_reshape(size, requested):
    """Resolves numpy's reshape of `size` elements into `requested`: at most
    one negative dimension is the unknown, and the rest must divide `size`
    exactly. Fails with numpy's three reshape messages.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{Errors.checked_ints(lambda: resolve_reshape(6, [2, -1]))} {Errors.checked_ints(lambda: resolve_reshape(6, [3, 2]))} {Errors.checked_ints(lambda: resolve_reshape(6, [2, 4]))} {Errors.checked_ints(lambda: resolve_reshape(6, [-1, -1]))} {Errors.checked_ints(lambda: resolve_reshape(6, [2, -1, 5]))}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([2, 3]) Success([3, 2]) Failure(cannot reshape array of size 6 into shape (2,4)) Failure(can only specify one unknown dimension) Failure(cannot reshape array of size 6 into shape (2,newaxis,5))
    Success(0)
    ```
    """
    unknown = first_negative(requested)
    known = known_product(requested)
    _g = Errors.require(negative_count(requested) <= 1, "can only specify one unknown dimension")
    if unknown < 0:
        _g2 = Errors.require(known == size, Errors.reshape_failed(size, requested))
        return requested
    else:
        _g3 = Errors.require(known != 0 and size % known == 0, Errors.reshape_unknown_text(size, requested, unknown))
        return set_at(requested, unknown, size // known)
