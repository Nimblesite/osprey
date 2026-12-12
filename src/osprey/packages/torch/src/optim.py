# osprey: flavor=python
# osprey: namespace=torch
# osprey: module=Optim
"""torch.optim: SGD, Adam, AdamW, RMSprop and Adagrad over parameter lists.

Parameters and gradients are `numpy.Array.NDArray[B]` tensors, one per
parameter in `named_parameters()` order. A step is a pure function returning
the updated parameters and the updated state, because values are immutable and
in-place mutation is unspellable [PORT-SCOPE]. Each update follows torch's
float64 element order exactly — the same scalar products, divisions and
additions in the same sequence — so parameters match torch's after any number
of steps at rtol 1e-12.
"""
from numpy import Array, Errors, Host
from torch import Tensor

__all__ = [
    "SgdState", "StepResult", "AdamState", "RmspropState", "AdagradState", "ClipResult", "sgd",
    "adam", "adamw", "rmsprop", "adagrad", "clip_grad_norm_", "clip_grad_value_",
]

class SgdState[B]:
    """SGD's momentum buffer per parameter, empty until the first step."""
    buffers: list[Array.NDArray[B]]

class StepResult[B, S]:
    """An optimizer step: the updated parameters and the optimizer's new state."""
    params: list[Array.NDArray[B]]
    state: S

class AdamState[B]:
    """Adam's moments per parameter, the amsgrad maximum, and the step count
    (0 before the first step, as torch counts)."""
    exp_avg: list[Array.NDArray[B]]
    exp_avg_sq: list[Array.NDArray[B]]
    max_exp_avg_sq: list[Array.NDArray[B]]
    step: int

class RmspropState[B]:
    """RMSprop's running square average, centered gradient average and
    momentum buffer, empty until the first step."""
    square_avg: list[Array.NDArray[B]]
    grad_avg: list[Array.NDArray[B]]
    buffers: list[Array.NDArray[B]]

class AdagradState[B]:
    """Adagrad's running gradient-square sum, empty until the first step."""
    sum: list[Array.NDArray[B]]
    step: int

class ClipResult[B]:
    """clip_grad_norm_'s result: the (possibly scaled) gradients and the total
    norm torch returns."""
    grads: list[Array.NDArray[B]]
    total_norm: float

def param_at(values, i):
    """The `i`th tensor of a per-parameter list, or the empty tensor numpy's
    validated access needs."""
    return unwrap_or(listGet(values, i), Array.empty())

def grad_at(grads, p, i, weight_decay):
    """The `i`th gradient with torch's L2 weight decay added, `g += wd * p`,
    left alone when there is no decay."""
    g = param_at(grads, i)
    return Array.add(g, Tensor.scale(p, weight_decay)) if weight_decay != 0.0 else g

def square(x):
    """The elementwise square, `x * x`."""
    return Array.multiply(x, x)

def moment(values, p, i):
    """One per-parameter optimizer buffer: zero before the first step, when the
    state list is still empty."""
    return Array.zeros_like(p) if len(values) == 0 else param_at(values, i)

def average(values, p, i, x, beta):
    """One exponential-average buffer after this step, `beta * prev + (1 - beta)
    * x`, zero before the first step."""
    return Array.add(Tensor.scale(moment(values, p, i), beta), Tensor.scale(x, Tensor.one_minus(beta)))

def sqrt_eps(x, eps):
    """`sqrt(x) + eps`, the denominator the adaptive methods divide by."""
    return Tensor.add_scalar(Array.sqrt(x), eps)

def descend(p, d, lr):
    """One gradient-descent step, `p - lr * d`."""
    return Array.add(p, Tensor.scale(d, 0.0 - lr))

def append_if(cond, xs, x):
    """`xs + [x]` only when `cond` holds; torch keeps no unused buffers."""
    return listAppend(xs, x) if cond else xs

def sgd(params, grads, state, lr, momentum, dampening, nesterov, weight_decay):
    """torch.optim.SGD.step: weight decay is L2 (`grad += wd * p`), momentum
    updates a buffer `buf = momentum * buf + (1 - dampening) * grad`, Nesterov
    adds `momentum * buf` on top, and `p -= lr * d`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        p = [Array.array1([1.0, -2.0, 0.5, 3.0]), Array.array1([-0.5, 1.5, 2.5])]
        g = [Array.array1([0.1, 0.2, -0.3, 0.4]), Array.array1([0.05, -0.15, 0.25])]
        momentum = sgd(p, g, SgdState(buffers=[]), 0.1, 0.9, 0.0, False, 0.0)
        print(f"{Array.tolist(unwrap_or(listGet(momentum.params, 0), Array.empty()))} {len(momentum.state.buffers)}")
        plain = sgd(p, g, SgdState(buffers=[]), 0.1, 0.0, 0.0, False, 0.0)
        print(f"{Array.tolist(unwrap_or(listGet(plain.params, 0), Array.empty()))} {len(plain.state.buffers)}")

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
    [0.99, -2.02, 0.53, 2.96] 2
    [0.99, -2.02, 0.53, 2.96] 0
    ```
    """
    start = StepResult(params=[], state=SgdState(buffers=[]))
    return fold(range(len(params)), start, lambda a, i: sgd_param(a, i, params, grads, state, lr, momentum, dampening, nesterov, weight_decay))

def sgd_param(a, i, params, grads, state, lr, momentum, dampening, nesterov, weight_decay):
    """One SGD parameter update, in torch's element order. torch keeps no
    momentum buffer when momentum is 0."""
    p = param_at(params, i)
    d = grad_at(grads, p, i, weight_decay)
    if momentum == 0.0:
        return StepResult(params=listAppend(a.params, descend(p, d, lr)), state=a.state)
    else:
        buf = d if len(state.buffers) == 0 else Array.add(Tensor.scale(unwrap_or(listGet(state.buffers, i), d), momentum), Tensor.scale(d, Tensor.one_minus(dampening)))
        d2 = Array.add(d, Tensor.scale(buf, momentum)) if nesterov else buf
        return StepResult(params=listAppend(a.params, descend(p, d2, lr)), state=SgdState(buffers=listAppend(a.state.buffers, buf)))

def adam(params, grads, state, lr, beta1, beta2, eps, weight_decay, amsgrad):
    """torch.optim.Adam.step: L2 weight decay on the gradient, moment decay,
    bias correction, and `p -= (lr / bc1) * (m / denom)`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        p = [Array.array1([1.0, -2.0, 0.5, 3.0]), Array.array1([-0.5, 1.5, 2.5])]
        g = [Array.array1([0.1, 0.2, -0.3, 0.4]), Array.array1([0.05, -0.15, 0.25])]
        fresh = AdamState(exp_avg=[], exp_avg_sq=[], max_exp_avg_sq=[], step=0)
        r = adam(p, g, fresh, 0.1, 0.9, 0.999, 1e-08, 0.0, False)
        print(f"{Array.tolist(unwrap_or(listGet(r.params, 0), Array.empty()))} {r.state.step}")
        ams = adam(p, g, fresh, 0.1, 0.9, 0.999, 1e-08, 0.0, True)
        print(f"{len(ams.state.max_exp_avg_sq)}")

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
    [0.900000009999999, -2.099999995, 0.5999999966666668, 2.9000000025] 1
    2
    ```
    """
    return adam_step(params, grads, state, lr, beta1, beta2, eps, weight_decay, amsgrad, False)

def adam_step(params, grads, state, lr, beta1, beta2, eps, weight_decay, amsgrad, decoupled):
    """Shared moment and bias-correction update; decay placement stays explicit."""
    t = state.step + 1
    bc1 = Tensor.one_minus(Tensor.pow_f(beta1, t))
    bc2 = Tensor.one_minus(Tensor.pow_f(beta2, t))
    step_size = lr / bc1
    start = StepResult(params=[], state=AdamState(exp_avg=[], exp_avg_sq=[], max_exp_avg_sq=[], step=t))
    return fold(range(len(params)), start, lambda a, i: adam_param(a, i, params, grads, state, beta1, beta2, eps, weight_decay, amsgrad, step_size, bc2, lr, decoupled))

def adam_param(a, i, params, grads, state, beta1, beta2, eps, weight_decay, amsgrad, step_size, bc2, lr, decoupled):
    """One Adam/AdamW update, retaining each algorithm's decay placement."""
    p = param_at(params, i)
    g = param_at(grads, i) if decoupled else grad_at(grads, p, i, weight_decay)
    m0 = moment(state.max_exp_avg_sq, p, i)
    m = average(state.exp_avg, p, i, g, beta1)
    s = average(state.exp_avg_sq, p, i, square(g), beta2)
    mx = Array.maximum(m0, s) if amsgrad else s
    denom = Tensor.add_scalar(Tensor.div_scalar(Array.sqrt(mx), sqrt(bc2)), eps)
    base = Tensor.scale(p, 1.0 - lr * weight_decay) if decoupled else p
    p2 = descend(base, Array.divide(m, denom), step_size)
    prev = a.state
    return StepResult(params=listAppend(a.params, p2), state=AdamState(exp_avg=listAppend(prev.exp_avg, m), exp_avg_sq=listAppend(prev.exp_avg_sq, s), max_exp_avg_sq=append_if(amsgrad, prev.max_exp_avg_sq, mx), step=prev.step))

def adamw(params, grads, state, lr, beta1, beta2, eps, weight_decay, amsgrad):
    """torch.optim.AdamW.step: decoupled weight decay — `p *= 1 - lr * wd`
    before the Adam update, which uses the raw gradient.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        p = [Array.array1([1.0, -2.0, 0.5, 3.0]), Array.array1([-0.5, 1.5, 2.5])]
        g = [Array.array1([0.1, 0.2, -0.3, 0.4]), Array.array1([0.05, -0.15, 0.25])]
        fresh = AdamState(exp_avg=[], exp_avg_sq=[], max_exp_avg_sq=[], step=0)
        r = adamw(p, g, fresh, 0.1, 0.9, 0.999, 1e-08, 0.1, False)
        print(f"{Array.tolist(unwrap_or(listGet(r.params, 0), Array.empty()))} {r.state.step}")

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
    [0.890000009999999, -2.079999995, 0.5949999966666668, 2.8700000025] 1
    ```
    """
    return adam_step(params, grads, state, lr, beta1, beta2, eps, weight_decay, amsgrad, True)

def rmsprop(params, grads, state, lr, alpha, eps, weight_decay, momentum, centered):
    """torch.optim.RMSprop.step: running square average `alpha * sq + (1-alpha)
    * g^2`, optional centered variance, optional momentum, L2 weight decay.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        p = [Array.array1([1.0, -2.0, 0.5, 3.0]), Array.array1([-0.5, 1.5, 2.5])]
        g = [Array.array1([0.1, 0.2, -0.3, 0.4]), Array.array1([0.05, -0.15, 0.25])]
        none = RmspropState(square_avg=[], grad_avg=[], buffers=[])
        r = rmsprop(p, g, none, 0.1, 0.99, 1e-08, 0.0, 0.9, False)
        print(f"{Array.tolist(unwrap_or(listGet(r.params, 0), Array.empty()))} {len(r.state.buffers)}")
        centered = rmsprop(p, g, none, 0.1, 0.99, 1e-08, 0.0, 0.0, True)
        print(f"{len(centered.state.buffers)} {len(centered.state.grad_avg)}")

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
    [9.999990003839443e-07, -2.9999995000002495, 1.4999996666667772, 2.000000249999938] 2
    0 2
    ```
    """
    start = StepResult(params=[], state=RmspropState(square_avg=[], grad_avg=[], buffers=[]))
    return fold(range(len(params)), start, lambda a, i: rmsprop_param(a, i, params, grads, state, lr, alpha, eps, weight_decay, momentum, centered))

def rmsprop_param(a, i, params, grads, state, lr, alpha, eps, weight_decay, momentum, centered):
    """One RMSprop parameter update, in torch's element order."""
    p = param_at(params, i)
    g = grad_at(grads, p, i, weight_decay)
    sq = average(state.square_avg, p, i, square(g), alpha)
    ga = average(state.grad_avg, p, i, g, alpha) if centered else moment(state.grad_avg, p, i)
    avg = sqrt_eps(Array.subtract(sq, square(ga)), eps) if centered else sqrt_eps(sq, eps)
    buf0 = moment(state.buffers, p, i)
    moving = momentum > 0.0
    buf = Array.add(Tensor.scale(buf0, momentum), Array.divide(g, avg)) if moving else buf0
    p2 = descend(p, buf, lr) if moving else descend(p, Array.divide(g, avg), lr)
    prev = a.state
    return StepResult(params=listAppend(a.params, p2), state=RmspropState(square_avg=listAppend(prev.square_avg, sq), grad_avg=append_if(centered, prev.grad_avg, ga), buffers=append_if(moving, prev.buffers, buf)))

def adagrad(params, grads, state, lr, lr_decay, weight_decay, eps):
    """torch.optim.Adagrad.step: running gradient-square sum, and
    `p -= (lr / (1 + (step - 1) * lr_decay)) * (g / (sqrt(sum) + eps))`.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        p = [Array.array1([1.0, -2.0, 0.5, 3.0]), Array.array1([-0.5, 1.5, 2.5])]
        g = [Array.array1([0.1, 0.2, -0.3, 0.4]), Array.array1([0.05, -0.15, 0.25])]
        r = adagrad(p, g, AdagradState(sum=[], step=0), 0.1, 0.0, 0.01, 1e-10)
        print(f"{Array.tolist(unwrap_or(listGet(r.params, 0), Array.empty()))} {r.state.step} {len(r.state.sum)}")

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
    [0.9000000000909091, -2.0999999999444445, 0.5999999999661016, 2.900000000023256] 1 2
    ```
    """
    t = state.step + 1
    clr = lr / (1.0 + toFloat(t - 1) * lr_decay)
    start = StepResult(params=[], state=AdagradState(sum=[], step=t))
    return fold(range(len(params)), start, lambda a, i: adagrad_param(a, i, params, grads, state, clr, weight_decay, eps))

def adagrad_param(a, i, params, grads, state, clr, weight_decay, eps):
    """One Adagrad parameter update, in torch's element order."""
    p = param_at(params, i)
    g = grad_at(grads, p, i, weight_decay)
    s = Array.add(moment(state.sum, p, i), square(g))
    std = sqrt_eps(s, eps)
    p2 = descend(p, Array.divide(g, std), clr)
    return StepResult(params=listAppend(a.params, p2), state=AdagradState(sum=listAppend(a.state.sum, s), step=a.state.step))

def clip_grad_norm_(grads, max_norm, norm_type):
    """torch.nn.utils.clip_grad_norm_: scale every gradient by
    `max_norm / (total_norm + 1e-6)` when that coefficient is below 1, and
    return the new gradients with torch's total norm. `norm_type` is 2.0 or
    +inf (torch's Lp and infinity cases).

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        g = [Array.array1([0.1, 0.2, -0.3, 0.4]), Array.array1([0.05, -0.15, 0.25])]
        small = clip_grad_norm_(g, 0.5, 2.0)
        print(f"{small.total_norm} {Array.tolist(unwrap_or(listGet(small.grads, 0), Array.empty()))}")
        big = clip_grad_norm_([Array.array1([3.0, 4.0])], 10.0, 2.0)
        print(f"{big.total_norm} {Array.tolist(unwrap_or(listGet(big.grads, 0), Array.empty()))}")
        _odd = clip_grad_norm_(g, 0.5, 1.0).total_norm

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
    0.6224949798994367 [0.08032180385819909, 0.16064360771639818, -0.24096541157459728, 0.32128721543279637]
    5.0 [3.0, 4.0]
    error: only L2 and infinity gradient norms are implemented
    ```
    """
    total = total_norm(grads, norm_type)
    coef = max_norm / (total + 0.000001)
    clipped = mapList(grads, lambda g: Tensor.scale(g, coef)) if coef < 1.0 else grads
    return ClipResult(grads=clipped, total_norm=total)

def total_norm(grads, norm_type):
    """The supported L2 and infinity gradient norms; reject other orders."""
    inf = exp(1000.0)
    _ = Errors.require(norm_type == 2.0 or norm_type == inf, "only L2 and infinity gradient norms are implemented")
    if norm_type == inf:
        return foldList(grads, 0.0 - inf, lambda acc, g: acc if acc >= max_abs(g) else max_abs(g))
    else:
        return sqrt(foldList(grads, 0.0, lambda acc, g: acc + param_norm_sq(g)))

def max_abs(g):
    """The largest absolute element of a gradient, torch's infinity norm."""
    return Array.max(Array.absolute(g))

def param_norm_sq(g):
    """The square of a parameter's L2 norm, `sqrt(sum(x^2))^2`, as torch's
    clip_grad_norm_ sums it."""
    n = sqrt(Array.sum(square(g)))
    return n * n

def clip_grad_value_(grads, clip_value):
    """torch.nn.utils.clip_grad_value_: clamp every gradient element to
    `[-clip_value, clip_value]`, returning the new gradients.

    # Examples
    ```osprey native
    from numpy import Array, Errors, Host

    def work():
        print(f"{Array.tolist(unwrap_or(listGet(clip_grad_value_([Array.array1([3.0, -4.0, 0.5])], 2.0), 0), Array.empty()))}")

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
    [2.0, -2.0, 0.5]
    ```
    """
    return mapList(grads, lambda g: Array.clip(g, 0.0 - clip_value, clip_value))
