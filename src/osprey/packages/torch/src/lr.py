# osprey: flavor=python
# osprey: namespace=torch
# osprey: module=LR
"""torch.optim.lr_scheduler: StepLR, MultiStepLR, ExponentialLR, LambdaLR and
LinearLR as pure functions.

torch's schedulers are stateful objects wrapping an optimizer; the port spells
each as a function of the step count (`last_epoch`) and the scheduler's
hyperparameters, returning the learning rate torch's `get_lr()` would produce
at that step. The step count is the number of scheduler steps taken, starting
at 0, exactly as torch increments `last_epoch` on each `step()`.
"""
from torch import Tensor

__all__ = [
    "step_lr", "multi_step_lr", "exponential_lr", "lambda_lr", "linear_lr",
]


def step_lr(base_lr, step, step_size, gamma):
    """StepLR: `base_lr * gamma ** (step // step_size)`.

    # Examples
    ```osprey
    def show():
        print(f"{step_lr(0.1, 2, 3, 0.5)} {step_lr(0.1, 3, 3, 0.5)} {step_lr(0.1, 7, 3, 0.5)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.1 0.05 0.025
    ```
    """
    return base_lr * Tensor.pow_f(gamma, intDiv(step, step_size))


def multi_step_lr(base_lr, step, milestones, gamma):
    """MultiStepLR: `base_lr * gamma ** k` where `k` is the count of
    milestones at or below `step` (torch's `bisect_right`).

    # Examples
    ```osprey
    def show():
        print(f"{multi_step_lr(0.1, 5, [3, 6], 0.5)} {multi_step_lr(0.1, 6, [3, 6], 0.5)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.05 0.025
    ```
    """
    k = foldList(milestones, 0, lambda n, m: n + 1 if m <= step else n)
    return base_lr * Tensor.pow_f(gamma, k)


def exponential_lr(base_lr, step, gamma):
    """ExponentialLR: `base_lr * gamma ** step`.

    # Examples
    ```osprey
    def show():
        print(f"{exponential_lr(0.1, 0, 0.5)} {exponential_lr(0.1, 3, 0.5)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.1 0.0125
    ```
    """
    return base_lr * Tensor.pow_f(gamma, step)


def lambda_lr(base_lr, step, lr_lambda):
    """LambdaLR: `base_lr * lr_lambda(step)` with the caller's factor
    function.

    # Examples
    ```osprey
    def show():
        print(f"{lambda_lr(0.1, 0, lambda s: toFloat(s) + 1.0)} {lambda_lr(0.1, 2, lambda s: toFloat(s) + 1.0)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.1 0.30000000000000004
    ```
    """
    return base_lr * lr_lambda(step)


def linear_lr(initial_lr, step, start_factor, end_factor, total_iters):
    """LinearLR: `initial_lr * start_factor` at step 0, then each step up to
    `total_iters` multiplies by torch's factor
    `1 + (end - start) / (total * start + (step - 1) * (end - start))`,
    plateauing at `initial_lr * end_factor` past `total_iters`.

    # Examples
    ```osprey
    def show():
        print(f"{linear_lr(1.0, 0, 1.0, 3.0, 2)} {linear_lr(1.0, 1, 1.0, 3.0, 2)} {linear_lr(1.0, 2, 1.0, 3.0, 2)} {linear_lr(1.0, 5, 1.0, 3.0, 2)}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1.0 2.0 3.0 3.0
    ```
    """
    n = step if step < total_iters else total_iters
    d = end_factor - start_factor
    return fold(range(1, n + 1), initial_lr * start_factor, lambda acc, k: acc * (1.0 + d / (toFloat(total_iters) * start_factor + toFloat(k - 1) * d)))
