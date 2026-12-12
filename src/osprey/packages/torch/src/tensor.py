# osprey: flavor=python
# osprey: namespace=torch
# osprey: module=Tensor
"""Shared float64 tensor helpers the autograd tape and the optimizers build on.

A torch tensor is a `numpy.Array.NDArray[B]` — a float64 array over the buffer
representation `B` the installed numpy handler picks — so one body computes on
host lists or the GPU by handler [PORT-DEVICE]. This module adds the pieces
numpy does not provide: integer powers, scalar transforms, and `sum_to_size`,
the broadcast reduction torch's autograd applies to every incoming gradient.
Shape, stride and broadcast operations use the shared NumPy implementation.
"""
from numpy import Array, Errors, Host, Layout, Storage

__all__ = [
    "pow_f", "scale", "add_scalar", "sub_scalar", "sub_from", "div_scalar", "max_scalar",
    "one_minus", "flat", "strides", "src_offset", "bcast_shapes2", "combine_op",
    "broadcast_to", "badd", "bsub", "bmul", "bdiv", "bmax", "bmin", "gt_zero",
    "sum_axes", "sum_to_size",
]


def pow_f(base, n):
    """`base` raised to a non-negative integer power, by repeated
    multiplication. Matches CPython's `base ** n` to within a few ulps, well inside the
    1e-12 rtol the optimizers compare at.

    # Examples
    ```osprey
    def show():
        print(f"{pow_f(2.0, 3)} {pow_f(2.0, 0)} {pow_f(0.5, 4)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    8.0 1.0 0.0625
    ```
    """
    return fold(range(n), 1.0, lambda acc, _: acc * base)


flat = Layout.flat_size
"""The number of elements a shape holds (1 for rank 0), the product of
its dimensions.

# Examples
```osprey
def show():
    print(f"{flat([2, 3])} {flat([])} {flat([4])}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
6 1 4
```
"""


strides = Layout.strides_of
"""Row-major strides of a shape.

# Examples
```osprey
def show():
    print(f"{strides([2, 3])} {strides([4])}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[3, 1] [1]
```
"""


def src_offset(i, out_shape, src_shape):
    """A broadcast element's source offset using the shared NumPy layout.

    # Examples
    ```osprey
    def show():
        print(f"{src_offset(4, [2, 3], [1, 3])} {src_offset(3, [2, 3], [3])}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1 0
    ```
    """
    return Layout.offset_of(i, out_shape, Layout.broadcast_strides(src_shape, out_shape))


bcast_shapes2 = Layout.broadcast_two
"""The broadcast of two shapes (right-aligned; assumes they are
compatible, as the port's ops keep them).

# Examples
```osprey
def show():
    print(f"{bcast_shapes2([2, 1], [3])} {bcast_shapes2([1, 4], [2, 1])}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[2, 3] [2, 4]
```
"""


def combine_op(op, x: float, y: float):
    """The elementwise combine selected by an int tag.

    # Examples
    ```osprey
    def show():
        print(f"{toList(map(range(6), lambda op: combine_op(op, 5.0, 2.0)))} {combine_op(9, 5.0, 2.0)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [7.0, 3.0, 10.0, 2.5, 5.0, 2.0] 7.0
    ```
    """
    match op:
        case 0:
            return x + y
        case 1:
            return x - y
        case 2:
            return x * y
        case 3:
            return x / y
        case 4:
            return Storage.max_f(x, y)
        case 5:
            return Storage.min_f(x, y)
        case _:
            return x + y


broadcast_to = Array.broadcast_to
"""Broadcast an array through the shared NumPy shape and stride rules.

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(broadcast_to(Array.array1([3.0]), [2]))} {broadcast_to(Array.array1([3.0]), [2]).shape}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[3.0, 3.0] [2]
```
"""


badd = Array.add
"""Broadcast add.

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(badd(Array.array1([2.0, 4.0]), Array.array1([3.0])))}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[5.0, 7.0]
```
"""


bsub = Array.subtract
"""Broadcast subtract.

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(bsub(Array.array1([2.0, 4.0]), Array.array1([3.0])))}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[-1.0, 1.0]
```
"""


bmul = Array.multiply
"""Broadcast multiply.

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(bmul(Array.array1([2.0, 4.0]), Array.array1([3.0])))}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[6.0, 12.0]
```
"""


bdiv = Array.divide
"""Broadcast divide.

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(bdiv(Array.array1([3.0, 6.0]), Array.array1([2.0])))}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[1.5, 3.0]
```
"""


bmax = Array.maximum
"""Broadcast maximum (NaN wins, as numpy's maximum).

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(bmax(Array.array1([2.0, 4.0]), Array.array1([3.0])))} {Array.tolist(bmax(Array.array1([1.0]), Array.array2([[2.0, 1.0], [0.0, 4.0]])))}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[3.0, 4.0] [2.0, 1.0, 1.0, 4.0]
```
"""


bmin = Array.minimum
"""Broadcast minimum (NaN wins, as numpy's minimum).

# Examples
```osprey native
from numpy import Array, Errors, Host

def work():
    print(f"{Array.tolist(bmin(Array.array1([2.0, 4.0]), Array.array1([3.0])))} {Array.tolist(bmin(Array.array1([1.0]), Array.array2([[2.0, 1.0], [0.0, 4.0]])))}")

def show():
    match Host.on_host(lambda: Errors.checked(work)):
        case Success():
            pass
        case Failure(error=message):
            print(f"error: {message}")
match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[2.0, 3.0] [1.0, 1.0, 0.0, 1.0]
```
"""


def scale(a, c):
    """`a * c`, scaling a tensor by a scalar, without broadcasting a rank-0
    operand (a same-shape fill, which numpy's offset path handles).

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(scale(Array.array1([2.0, 4.0]), 3.0))} {Array.tolist(scale(Array.array1([2.0, 4.0]), 0.5))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [6.0, 12.0] [1.0, 2.0]
    ```
    """
    return Array.multiply(a, Array.full(a.shape, c))


def add_scalar(a, c):
    """`a + c`, elementwise with a scalar, same-shape.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(add_scalar(Array.array1([2.0, 4.0]), 3.0))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [5.0, 7.0]
    ```
    """
    return Array.add(a, Array.full(a.shape, c))


def sub_scalar(a, c):
    """`a - c`, elementwise with a scalar, same-shape.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(sub_scalar(Array.array1([2.0, 4.0]), 3.0))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [-1.0, 1.0]
    ```
    """
    return Array.subtract(a, Array.full(a.shape, c))


def sub_from(c, a):
    """`c - a`, elementwise with a scalar, same-shape.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(sub_from(3.0, Array.array1([2.0, 4.0])))} {Array.tolist(sub_from(0.0, Array.array2([[1.0, 2.0], [3.0, 4.0]])))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1.0, -1.0] [-1.0, -2.0, -3.0, -4.0]
    ```
    """
    return Array.subtract(Array.full(a.shape, c), a)


def max_scalar(a, c):
    """`max(a, c)`, elementwise with a scalar, same-shape.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(max_scalar(Array.array1([2.0, 4.0]), 3.0))} {Array.tolist(max_scalar(Array.array1([-2.0]), 0.0))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [3.0, 4.0] [0.0]
    ```
    """
    return Array.maximum(a, Array.full(a.shape, c))


def div_scalar(a, c):
    """`a / c`, elementwise with a scalar, same-shape (torch's element order
    for Adam's `sqrt(m) / sqrt(bc)`).

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(div_scalar(Array.array1([2.0, 4.0]), 2.0))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1.0, 2.0]
    ```
    """
    return Array.divide(a, Array.full(a.shape, c))


def gt_zero(a):
    """`a > 0` as 0.0/1.0 floats, same-shape.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(gt_zero(Array.array1([-1.0, 0.0, 1.0])))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [0.0, 0.0, 1.0]
    ```
    """
    return Array.greater(a, Array.full(a.shape, 0.0))


def one_minus(x):
    """`1.0 - x`, the scalar helper torch's update formulas spell inline.

    # Examples
    ```osprey
    def show():
        print(f"{one_minus(0.25)} {one_minus(2.0)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.75 -1.0
    ```
    """
    return 1.0 - x


def sum_axes(a, axes):
    """Sum over each axis in `axes`, keeping each axis at size 1, in the
    order given, so the positions of later axes are unchanged.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(sum_axes(Array.array2([[1.0, 2.0], [3.0, 4.0]]), [1]))} {Array.tolist(sum_axes(Array.array2([[1.0, 2.0], [3.0, 4.0]]), [0]))} {sum_axes(Array.array2([[1.0, 2.0], [3.0, 4.0]]), [0]).shape}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [3.0, 7.0] [4.0, 6.0] [1, 2]
    ```
    """
    return foldList(axes, a, lambda acc, ax: Array.sum_axis(acc, ax, True))


def sum_to_size(g, shape):
    """torch's broadcast reduction: sum `g` down to `shape` exactly as
    `torch.autograd.grad` does over broadcast axes. Extra leading gradient
    dimensions are reduced, every axis where `shape` has size 1 but `g` does not is summed
    (keeping the axis), and the result is reshaped to `shape`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(sum_to_size(Array.array2([[1.0, 2.0], [3.0, 4.0]]), [2, 1]))} {Array.tolist(sum_to_size(Array.array2([[1.0, 2.0], [3.0, 4.0]]), [1]))} {Array.tolist(sum_to_size(Array.array2([[1.0, 2.0], [3.0, 4.0]]), [2, 2]))}")

    def show():
        match Host.on_host(lambda: Errors.checked(work)):
            case Success():
                pass
            case Failure(error=message):
                print(f"error: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [3.0, 7.0] [10.0] [1.0, 2.0, 3.0, 4.0]
    ```
    """
    gs = g.shape
    if structuralEquals(gs, shape):
        return g
    else:
        extra = len(gs) - len(shape)
        reduced = fold(range(extra), g, lambda acc, _: Array.sum_axis(acc, 0, False))
        gap = len(shape) - len(reduced.shape)
        padded = fold(range(gap), reduced, lambda acc, _: Array.expand_dims(acc, 0))
        ps = padded.shape
        axes = filterList(toList(map(range(len(shape)), lambda i: i)), lambda i: unwrap_or(listGet(shape, i), 1) == 1 and unwrap_or(listGet(ps, i), 1) != 1)
        return Array.reshape(sum_axes(padded, axes), shape)
