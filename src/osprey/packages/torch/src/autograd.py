# osprey: flavor=python
# osprey: namespace=torch
# osprey: module=Autograd
"""torch.autograd as an explicit reverse-mode tape.

Values are immutable, so a differentiable computation appends one `Node` per
operation to a `Tape` and threads it through: each op reads its inputs' values
from the tape, computes the result, and returns the grown tape and the new node
id. `backward` walks the tape in reverse, seeding the loss node with a
cotangent, and accumulates each node's gradient as the sum of its consumers'
contributions, broadcasting every contribution back to the input's shape with
`Tensor.sum_to_size` — exactly torch's accumulation and broadcast-reduction
semantics. `grad` and `vjp` wrap a tape-style function `(tape, id) -> Step`.
"""
from typing import Callable

from numpy import Array, Errors, Host, Linalg, Storage
from torch import Tensor

__all__ = [
    "Tape", "Node", "Grad", "Step", "VJP", "empty", "leaf", "value_of", "backward",
    "grad", "vjp", "add", "sub", "mul", "div", "neg", "exp", "log", "sqrt", "square",
    "tanh", "sigmoid", "relu", "leaky_relu", "gelu", "silu", "sum_all", "sum_axis",
    "mean_all", "mean_axis", "matmul", "softmax", "log_softmax",
]

INV_SQRT_TWO = 0.7071067811865476
INV_SQRT_TWO_PI = 0.3989422804014327


class Tape[B]:
    """The reverse-mode tape: one node per operation, in forward order."""
    nodes: list[Node[B]]


class Node[B]:
    """One tape node: its op tag, input ids, tensors its backward needs, the
    output shape and value, and the axis/param/keep extras reductions and
    parameterised activations use."""
    op: str
    inputs: list[int]
    saved: list[Array.NDArray[B]]
    shape: list[int]
    value: Array.NDArray[B]
    axis: int
    param: float
    keep: bool


class Grad[B]:
    """One backward contribution: to input `pos`, the gradient to accumulate."""
    pos: int
    value: Array.NDArray[B]


class Step[B]:
    """An op's result: the grown tape and the new node's id."""
    tape: Tape[B]
    out: int


class VJP[B]:
    """torch.func.vjp's result: the primal output and the pulled-back
    cotangent."""
    primal: Array.NDArray[B]
    cotangent: Array.NDArray[B]


def empty():
    """An empty tape.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{len(empty().nodes)} {leaf(empty(), Array.array1([1.0])).out}")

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
    0 0
    ```
    """
    return Tape(nodes=[])


def node_at(tape, i):
    """The node at id `i`; the fallback is never read by a valid graph."""
    return unwrap_or(listGet(tape.nodes, i), Node(op="", inputs=[], saved=[], shape=[0], value=Array.empty(), axis=0, param=0.0, keep=False))


def value_of(tape, i):
    """The forward value stored at node id `i`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([2.0, 4.0])
        lx = leaf(empty(), x)
        s = square(lx.tape, lx.out)
        print(f"{s.out} {Array.tolist(value_of(s.tape, s.out))}")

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
    1 [4.0, 16.0]
    ```
    """
    return node_at(tape, i).value


def append(tape, node):
    """Append `node`; its id is its position in the grown tape."""
    return Step(tape=Tape(nodes=listAppend(tape.nodes, node)), out=len(tape.nodes))


def record_value(tape, value, op, inputs, saved_values):
    return append(tape, Node(op=op, inputs=inputs, saved=saved_values, shape=value.shape, value=value, axis=0, param=0.0, keep=False))


def leaf(tape, value):
    """A constant input node: no inputs, no backward contribution.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([2.0, 4.0])
        lx = leaf(empty(), x)
        s = square(lx.tape, lx.out)
        print(f"{lx.out} {s.out} {Array.tolist(value_of(lx.tape, lx.out))} {Array.tolist(value_of(s.tape, s.out))}")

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
    0 1 [2.0, 4.0] [4.0, 16.0]
    ```
    """
    return append(tape, Node(op="leaf", inputs=[], saved=[], shape=value.shape, value=value, axis=0, param=0.0, keep=False))


def in_shape(tape, node, k):
    """The shape of input `k` of `node`."""
    return node_at(tape, unwrap_or(listGet(node.inputs, k), 0)).shape


def saved(node, k):
    """The `k`-th saved tensor of `node`."""
    return unwrap_or(listGet(node.saved, k), Array.empty())


def set_index(xs, i, v):
    """A copy of `xs` with element `i` replaced by `v` (the flavor has no
    list-element update)."""
    return toList(map(range(len(xs)), lambda k: v if k == i else unwrap_or(listGet(xs, k), v)))


def add_grad(grads, c):
    """Accumulate `c` into the gradient of its input: gradients sum over uses."""
    old = unwrap_or(listGet(grads, c.pos), Array.empty())
    return set_index(grads, c.pos, Array.add(old, c.value))


def backward(tape, loss_id, seed):
    """Reverse-mode over `tape`: seed the loss node with `seed` and accumulate
    every node's gradient from its consumers, in reverse order.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([2.0, 4.0])
        lx = leaf(empty(), x)
        s = square(lx.tape, lx.out)
        ones = backward(s.tape, s.out, Array.ones_like(x))
        print(f"{Array.tolist(unwrap_or(listGet(ones, lx.out), Array.empty()))} {Array.tolist(unwrap_or(listGet(ones, s.out), Array.empty()))}")
        half = backward(s.tape, s.out, Array.array1([1.0, 0.5]))
        print(f"{Array.tolist(unwrap_or(listGet(half, lx.out), Array.empty()))}")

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
    [4.0, 8.0] [1.0, 1.0]
    [4.0, 4.0]
    ```
    """
    n = len(tape.nodes)
    init = toList(map(range(n), lambda i: seed if i == loss_id else Array.zeros_like(node_at(tape, i).value)))
    return fold(range(n), init, lambda acc, i: step_backward(tape, acc, n - 1 - i))


def step_backward(tape, grads, i):
    """One node's backward: push its gradient to each input."""
    node = node_at(tape, i)
    g = unwrap_or(listGet(grads, i), Array.empty())
    return foldList(op_backward(tape, node, g), grads, add_grad)


def op_backward(tape, node, g):
    """The per-op backward: a list of input contributions for `node`'s gradient
    `g`, each already broadcast-reduced to its input's shape."""
    match node.op:
        case "leaf":
            return []
        case "add":
            return [Grad(pos=input0(node), value=Tensor.sum_to_size(g, in_shape(tape, node, 0))), Grad(pos=input1(node), value=Tensor.sum_to_size(g, in_shape(tape, node, 1)))]
        case "sub":
            return [Grad(pos=input0(node), value=Tensor.sum_to_size(g, in_shape(tape, node, 0))), Grad(pos=input1(node), value=Tensor.sum_to_size(Array.negative(g), in_shape(tape, node, 1)))]
        case "mul":
            a = saved(node, 0)
            b = saved(node, 1)
            return [Grad(pos=input0(node), value=Tensor.sum_to_size(Tensor.bmul(g, b), in_shape(tape, node, 0))), Grad(pos=input1(node), value=Tensor.sum_to_size(Tensor.bmul(g, a), in_shape(tape, node, 1)))]
        case "div":
            a = saved(node, 0)
            b = saved(node, 1)
            return [Grad(pos=input0(node), value=Tensor.sum_to_size(Tensor.bdiv(g, b), in_shape(tape, node, 0))), Grad(pos=input1(node), value=Tensor.sum_to_size(Array.negative(Tensor.bdiv(Tensor.bmul(g, a), Array.multiply(b, b))), in_shape(tape, node, 1)))]
        case "neg":
            return [Grad(pos=input0(node), value=Array.negative(g))]
        case "exp":
            return [Grad(pos=input0(node), value=Array.multiply(g, node.value))]
        case "log":
            return [Grad(pos=input0(node), value=Array.divide(g, saved(node, 0)))]
        case "sqrt":
            return [Grad(pos=input0(node), value=Array.divide(g, Tensor.scale(node.value, 2.0)))]
        case "square":
            return [Grad(pos=input0(node), value=Array.multiply(Tensor.scale(g, 2.0), saved(node, 0)))]
        case "tanh":
            return [Grad(pos=input0(node), value=Array.multiply(g, Tensor.sub_from(1.0, Array.multiply(node.value, node.value))))]
        case "sigmoid":
            return [Grad(pos=input0(node), value=Array.multiply(g, Array.multiply(node.value, Tensor.sub_from(1.0, node.value))))]
        case "relu":
            return [Grad(pos=input0(node), value=Array.multiply(g, Tensor.gt_zero(node.value)))]
        case "leaky_relu":
            x = saved(node, 0)
            mask = Array.where(Tensor.gt_zero(x), Array.full(x.shape, 1.0), Array.full(x.shape, node.param))
            return [Grad(pos=input0(node), value=Array.multiply(g, mask))]
        case "gelu":
            return deriv_grad(node, g, gelu_deriv)
        case "silu":
            return deriv_grad(node, g, silu_deriv)
        case "sum_all":
            return [Grad(pos=input0(node), value=Tensor.broadcast_to(g, in_shape(tape, node, 0)))]
        case "sum_axis":
            return [Grad(pos=input0(node), value=reduce_grad(tape, node, g))]
        case "mean_all":
            xshape = in_shape(tape, node, 0)
            return [Grad(pos=input0(node), value=Tensor.broadcast_to(Tensor.scale(g, 1.0 / toFloat(Tensor.flat(xshape))), xshape))]
        case "mean_axis":
            scaled = Tensor.scale(g, 1.0 / toFloat(unwrap_or(listGet(in_shape(tape, node, 0), node.axis), 1)))
            return [Grad(pos=input0(node), value=reduce_grad(tape, node, scaled))]
        case "matmul":
            a = saved(node, 0)
            b = saved(node, 1)
            return [Grad(pos=input0(node), value=Linalg.matmul(g, Array.transpose_all(b))), Grad(pos=input1(node), value=Linalg.matmul(Array.transpose_all(a), g))]
        case "softmax":
            go = Array.multiply(g, node.value)
            s = Array.sum_axis(go, node.axis, True)
            return [Grad(pos=input0(node), value=Array.multiply(node.value, Tensor.bsub(g, s)))]
        case "log_softmax":
            s = Array.sum_axis(g, node.axis, True)
            return [Grad(pos=input0(node), value=Tensor.bsub(g, Array.multiply(Array.exp(node.value), s)))]
        case _:
            return []


def input0(node):
    """Input id 0 of `node`."""
    return unwrap_or(listGet(node.inputs, 0), 0)


def input1(node):
    """Input id 1 of `node`."""
    return unwrap_or(listGet(node.inputs, 1), 0)


def deriv_grad(node, g, deriv):
    """An activation's backward: `g` times `deriv` of the saved input."""
    return [Grad(pos=input0(node), value=Array.multiply(g, deriv(saved(node, 0))))]


def reduce_grad(tape, node, gg):
    """A reduction's backward: drop kept axes and broadcast to the input's
    shape."""
    return Tensor.broadcast_to(Array.expand_dims(gg, node.axis) if not node.keep else gg, in_shape(tape, node, 0))


def grad(f, x):
    """torch.func.grad: the gradient of a tape-style function `f` at `x`,
    seeded with a ones cotangent.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def cubed(tape, i):
        s = square(tape, i)
        return mul(s.tape, s.out, i)

    def work():
        x = Array.array1([2.0, 4.0])
        print(f"{Array.tolist(grad(square, x))}")
        triple = grad(cubed, x)
        print(f"{Array.tolist(triple)}")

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
    [4.0, 8.0]
    [12.0, 48.0]
    ```
    """
    s0 = leaf(empty(), x)
    s1 = f(s0.tape, s0.out)
    grads = backward(s1.tape, s1.out, Array.ones_like(value_of(s1.tape, s1.out)))
    return unwrap_or(listGet(grads, s0.out), Array.zeros_like(x))


def vjp(f, x, v):
    """torch.func.vjp: run `f` at `x` and pull back the cotangent `v`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([2.0, 4.0])
        v = vjp(square, x, Array.array1([1.0, 0.5]))
        print(f"{Array.tolist(v.primal)} {Array.tolist(v.cotangent)} {v.primal.shape}")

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
    [4.0, 16.0] [4.0, 4.0] [2]
    ```
    """
    s0 = leaf(empty(), x)
    s1 = f(s0.tape, s0.out)
    grads = backward(s1.tape, s1.out, v)
    return VJP(primal=value_of(s1.tape, s1.out), cotangent=unwrap_or(listGet(grads, s0.out), Array.zeros_like(x)))


# Forward ops ------------------------------------------------------------

def binary(tape, a, b, name, kernel, save):
    """Tape one binary op, saving both operands when the backward formula
    needs them."""
    av = value_of(tape, a)
    bv = value_of(tape, b)
    return record_value(tape, kernel(av, bv), name, [a, b], [av, bv] if save else [])


def add(tape, a, b):
    """Tape add (torch's `+`): broadcasts, backward passes the gradient.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        a = Array.array1([2.0, 4.0])
        b = Array.array1([3.0])
        la = leaf(empty(), a)
        lb = leaf(la.tape, b)
        s = add(lb.tape, la.out, lb.out)
        grads = backward(s.tape, s.out, Array.ones_like(a))
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(unwrap_or(listGet(grads, la.out), Array.empty()))} {Array.tolist(unwrap_or(listGet(grads, lb.out), Array.empty()))}")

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
    [5.0, 7.0] [1.0, 1.0] [2.0]
    ```
    """
    return binary(tape, a, b, "add", Array.add, False)


def sub(tape, a, b):
    """Tape subtract (torch's `-`).

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        a = Array.array1([2.0, 4.0])
        b = Array.array1([3.0])
        la = leaf(empty(), a)
        lb = leaf(la.tape, b)
        s = sub(lb.tape, la.out, lb.out)
        grads = backward(s.tape, s.out, Array.ones_like(a))
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(unwrap_or(listGet(grads, la.out), Array.empty()))} {Array.tolist(unwrap_or(listGet(grads, lb.out), Array.empty()))}")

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
    [-1.0, 1.0] [1.0, 1.0] [-2.0]
    ```
    """
    return binary(tape, a, b, "sub", Array.subtract, False)


def mul(tape, a, b):
    """Tape multiply (torch's `*`): backward is `g * other`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        a = Array.array1([2.0, 4.0])
        b = Array.array1([3.0])
        la = leaf(empty(), a)
        lb = leaf(la.tape, b)
        s = mul(lb.tape, la.out, lb.out)
        grads = backward(s.tape, s.out, Array.ones_like(a))
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(unwrap_or(listGet(grads, la.out), Array.empty()))} {Array.tolist(unwrap_or(listGet(grads, lb.out), Array.empty()))}")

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
    [6.0, 12.0] [3.0, 3.0] [6.0]
    ```
    """
    return binary(tape, a, b, "mul", Array.multiply, True)


def div(tape, a, b):
    """Tape divide (torch's `/`): backward `g / b` and `-g * a / b^2`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        a = Array.array1([2.0, 4.0])
        b = Array.array1([2.0])
        la = leaf(empty(), a)
        lb = leaf(la.tape, b)
        s = div(lb.tape, la.out, lb.out)
        grads = backward(s.tape, s.out, Array.ones_like(a))
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(unwrap_or(listGet(grads, la.out), Array.empty()))} {Array.tolist(unwrap_or(listGet(grads, lb.out), Array.empty()))}")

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
    [1.0, 2.0] [0.5, 0.5] [-1.5]
    ```
    """
    return binary(tape, a, b, "div", Array.divide, True)


def unary(tape, a, name, kernel, save):
    """Tape one elementwise unary op, saving its input when the backward
    formula needs it."""
    av = value_of(tape, a)
    return record_value(tape, kernel(av), name, [a], [av] if save else [])


def neg(tape, a):
    """Tape negative.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([-1.0, 0.0, 4.0])
        lx = leaf(empty(), x)
        s = neg(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(neg, x))}")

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
    [1.0, 0.0, -4.0] [-1.0, -1.0, -1.0]
    ```
    """
    return unary(tape, a, "neg", Array.negative, False)


def exp(tape, a):
    """Tape elementwise exp: backward is `g * out`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([0.0, 1.0])
        lx = leaf(empty(), x)
        s = exp(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(exp, x))}")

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
    [1.0, 2.718281828459045] [1.0, 2.718281828459045]
    ```
    """
    return unary(tape, a, "exp", Array.exp, False)


def log(tape, a):
    """Tape elementwise natural log: backward is `g / a`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([1.0, 4.0])
        lx = leaf(empty(), x)
        s = log(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(log, x))}")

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
    [0.0, 1.3862943611198906] [1.0, 0.25]
    ```
    """
    return unary(tape, a, "log", Array.log, True)


def sqrt(tape, a):
    """Tape elementwise sqrt: backward is `g / (2 * out)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([4.0, 9.0])
        lx = leaf(empty(), x)
        s = sqrt(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(sqrt, x))}")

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
    [2.0, 3.0] [0.25, 0.16666666666666666]
    ```
    """
    return unary(tape, a, "sqrt", Array.sqrt, False)


def square(tape, a):
    """Tape elementwise square: backward is `2 * g * a`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([2.0, 4.0])
        lx = leaf(empty(), x)
        s = square(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(square, x))}")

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
    [4.0, 16.0] [4.0, 8.0]
    ```
    """
    return unary(tape, a, "square", Array.square, True)


def tanh(tape, a):
    """Tape elementwise tanh: backward is `g * (1 - out^2)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([0.0, 1.0])
        lx = leaf(empty(), x)
        s = tanh(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(tanh, x))}")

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
    [0.0, 0.7615941559557649] [1.0, 0.41997434161402614]
    ```
    """
    return unary(tape, a, "tanh", Array.tanh, False)


def sigmoid(tape, a):
    """Tape elementwise sigmoid: backward is `g * out * (1 - out)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([0.0, 2.0])
        lx = leaf(empty(), x)
        s = sigmoid(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(sigmoid, x))}")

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
    [0.5, 0.8807970779778823] [0.25, 0.10499358540350662]
    ```
    """
    return unary(tape, a, "sigmoid", sigmoid_forward, False)


def relu(tape, a):
    """Tape elementwise ReLU: backward is `g * (out > 0)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([-1.0, 0.0, 4.0])
        lx = leaf(empty(), x)
        s = relu(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(relu, x))}")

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
    [0.0, 0.0, 4.0] [0.0, 0.0, 1.0]
    ```
    """
    return unary(tape, a, "relu", relu_forward, False)


def leaky_relu(tape, a, slope):
    """Tape leaky ReLU with negative slope: backward is `g * (x > 0 ? 1 :
    slope)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([-1.0, 0.0, 4.0])
        lx = leaf(empty(), x)
        s = leaky_relu(lx.tape, lx.out, 0.1)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(lambda tape, i: leaky_relu(tape, i, 0.1), x))}")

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
    [-0.1, 0.0, 4.0] [0.1, 0.1, 1.0]
    ```
    """
    av = value_of(tape, a)
    out = Array.where(Tensor.gt_zero(av), av, Tensor.scale(av, slope))
    return append(tape, Node(op="leaky_relu", inputs=[a], saved=[av], shape=out.shape, value=out, axis=0, param=slope, keep=False))


def gelu(tape, a):
    """Tape GELU with torch's default exact forward and backward formulas.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([0.0, 1.0])
        lx = leaf(empty(), x)
        s = gelu(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(gelu, x))}")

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
    [0.0, 0.841344746068543] [0.5, 1.0833154705876864]
    ```
    """
    return unary(tape, a, "gelu", gelu_forward, True)


def silu(tape, a):
    """Tape SiLU (swish): `x * sigmoid(x)`, torch's exact backward.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array1([0.0, 1.0])
        lx = leaf(empty(), x)
        s = silu(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(grad(silu, x))}")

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
    [0.0, 0.7310585786300049] [0.5, 0.9276705118714869]
    ```
    """
    return unary(tape, a, "silu", silu_forward, True)


def all_element(tape, a, name, kernel):
    """Tape a whole-tensor reduction: the output is a rank-0 scalar tensor."""
    out = Array.scalar(kernel(value_of(tape, a)))
    return append(tape, Node(op=name, inputs=[a], saved=[], shape=[], value=out, axis=0, param=0.0, keep=False))


def sum_all(tape, a):
    """Tape sum over every element: the output is a rank-0 scalar tensor.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array2([[1.0, 2.0], [3.0, 4.0]])
        lx = leaf(empty(), x)
        s = sum_all(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {value_of(s.tape, s.out).shape} {Array.tolist(grad(lambda tape, i: sum_all(tape, i), x))}")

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
    [10.0] [] [1.0, 1.0, 1.0, 1.0]
    ```
    """
    return all_element(tape, a, "sum_all", Array.sum)


def axis_reduce(tape, a, axis, keepdims, name, kernel):
    """Tape one axis reduction, keeping the reduced axis when `keepdims`."""
    av = value_of(tape, a)
    ax = norm_axis(axis, len(av.shape))
    out = kernel(av, ax, keepdims)
    return append(tape, Node(op=name, inputs=[a], saved=[], shape=out.shape, value=out, axis=ax, param=0.0, keep=keepdims))


def sum_axis(tape, a, axis, keepdims):
    """Tape sum along `axis`, with torch's keepdims flag.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array2([[1.0, 2.0], [3.0, 4.0]])
        lx = leaf(empty(), x)
        s = sum_axis(lx.tape, lx.out, 1, True)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {value_of(s.tape, s.out).shape} {Array.tolist(grad(lambda tape, i: sum_axis(tape, i, 0, False), x))}")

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
    [3.0, 7.0] [2, 1] [1.0, 1.0, 1.0, 1.0]
    ```
    """
    return axis_reduce(tape, a, axis, keepdims, "sum_axis", Array.sum_axis)


def mean_all(tape, a):
    """Tape mean over every element: the output is a rank-0 scalar tensor.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array2([[1.0, 2.0], [3.0, 4.0]])
        lx = leaf(empty(), x)
        s = mean_all(lx.tape, lx.out)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {value_of(s.tape, s.out).shape} {Array.tolist(grad(lambda tape, i: mean_all(tape, i), x))}")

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
    [2.5] [] [0.25, 0.25, 0.25, 0.25]
    ```
    """
    return all_element(tape, a, "mean_all", Array.mean)


def mean_axis(tape, a, axis, keepdims):
    """Tape mean along `axis`, with torch's keepdims flag.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array2([[1.0, 2.0], [3.0, 4.0]])
        lx = leaf(empty(), x)
        s = mean_axis(lx.tape, lx.out, 0, True)
        print(f"{Array.tolist(value_of(s.tape, s.out))} {value_of(s.tape, s.out).shape} {Array.tolist(grad(lambda tape, i: mean_axis(tape, i, 1, False), x))}")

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
    [2.0, 3.0] [1, 2] [0.5, 0.5, 0.5, 0.5]
    ```
    """
    return axis_reduce(tape, a, axis, keepdims, "mean_axis", Array.mean_axis)


def matmul(tape, a, b):
    """Tape matrix product (torch's `@`): backward is `g @ b^T` and `a^T @ g`
    for 2-D operands.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        a = Array.array2([[1.0, 2.0], [3.0, 4.0]])
        b = Array.array2([[5.0, 6.0], [7.0, 8.0]])
        la = leaf(empty(), a)
        lb = leaf(la.tape, b)
        s = matmul(lb.tape, la.out, lb.out)
        grads = backward(s.tape, s.out, Array.ones_like(a))
        product = value_of(s.tape, s.out)
        print(f"{Array.tolist(product)}")
        pulled = unwrap_or(listGet(grads, la.out), Array.empty())
        print(f"{Array.tolist(pulled)} {Array.tolist(unwrap_or(listGet(grads, lb.out), Array.empty()))}")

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
    [19.0, 22.0, 43.0, 50.0]
    [11.0, 15.0, 11.0, 15.0] [4.0, 4.0, 6.0, 6.0]
    ```
    """
    return binary(tape, a, b, "matmul", Linalg.matmul, True)


def softmax_family(tape, a, dim, name, finish):
    """The shared core of softmax and log_softmax along `dim`: max-subtract,
    exponentiate and sum, then `finish(shifted, e, s)` picks the output."""
    av = value_of(tape, a)
    ax = norm_axis(dim, len(av.shape))
    shifted = Tensor.bsub(av, Array.max_axis(av, ax, True))
    e = Array.exp(shifted)
    out = finish(shifted, e, Array.sum_axis(e, ax, True))
    return append(tape, Node(op=name, inputs=[a], saved=[], shape=out.shape, value=out, axis=ax, param=0.0, keep=False))


def softmax(tape, a, dim):
    """Tape softmax along `dim`: torch's max-subtracted form, backward
    `out * (g - sum(g * out, dim, keepdim))`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array2([[1.0, 1.0], [1.0, 1.0]])
        lx = leaf(empty(), x)
        s = softmax(lx.tape, lx.out, 1)
        grads = backward(s.tape, s.out, Array.array2([[1.0, 0.0], [0.0, 1.0]]))
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(unwrap_or(listGet(grads, lx.out), Array.empty()))}")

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
    [0.5, 0.5, 0.5, 0.5] [0.25, -0.25, -0.25, 0.25]
    ```
    """
    return softmax_family(tape, a, dim, "softmax", lambda _shifted, e, s: Tensor.bdiv(e, s))


def log_softmax(tape, a, dim):
    """Tape log-softmax along `dim`: backward `g - exp(out) * sum(g, dim)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        x = Array.array2([[1.0, 1.0], [1.0, 1.0]])
        lx = leaf(empty(), x)
        s = log_softmax(lx.tape, lx.out, 1)
        grads = backward(s.tape, s.out, Array.array2([[1.0, 0.0], [0.0, 1.0]]))
        print(f"{Array.tolist(value_of(s.tape, s.out))} {Array.tolist(unwrap_or(listGet(grads, lx.out), Array.empty()))}")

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
    [-0.6931471805599453, -0.6931471805599453, -0.6931471805599453, -0.6931471805599453] [0.5, -0.5, -0.5, 0.5]
    ```
    """
    return softmax_family(tape, a, dim, "log_softmax", lambda shifted, _e, s: Tensor.bsub(shifted, Array.log(s)))


# Activation math ----------------------------------------------------------

def relu_forward(x):
    """torch's ReLU: `max(x, 0)`."""
    return Tensor.max_scalar(x, 0.0)


def silu_forward(x):
    """torch's SiLU: `x * sigmoid(x)`."""
    return Array.multiply(x, sigmoid_forward(x))


def sigmoid_forward(x):
    """torch's sigmoid: `1 / (1 + exp(-x))`."""
    return Array.reciprocal(Tensor.add_scalar(Array.exp(Array.negative(x)), 1.0))


def gelu_forward(x):
    """torch's default exact GELU: x times the standard normal CDF."""
    return Array.multiply(x, normal_cdf(x))


def normal_cdf(x):
    """Standard normal probabilities through the scalar erf builtin."""
    buffer = perform(Storage.Buffer.build(Tensor.flat(x.shape), lambda i: 0.5 * (1.0 + erf(Storage.at(x.data, i) * INV_SQRT_TWO))))
    return Array.NDArray(shape=x.shape, data=Storage.built(buffer))


def gelu_deriv(x):
    """The exact GELU derivative: normal CDF plus x times normal density."""
    density = Tensor.scale(Array.exp(Tensor.scale(Array.square(x), -0.5)), INV_SQRT_TWO_PI)
    return Array.add(normal_cdf(x), Array.multiply(x, density))


def silu_deriv(x):
    """torch's SiLU backward: `sig * (1 + x * (1 - sig))`."""
    sig = sigmoid_forward(x)
    return Array.multiply(sig, Tensor.add_scalar(Array.multiply(x, Tensor.sub_from(1.0, sig)), 1.0))


def norm_axis(axis, nd):
    """A possibly-negative axis normalised against `nd` dimensions, without
    numpy's error effect (the port's ops assume a valid axis)."""
    return axis if axis >= 0 else axis + nd
