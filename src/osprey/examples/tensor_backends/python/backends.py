# osprey: flavor=python
# osprey: namespace=tensors
# osprey: module=Backends
"""The tensor operations a model performs; `Cpu` and `Gpu` answer them.
Implements [STAGE-BACKEND], [FLAVOR-PYTHON-GPU].
"""
from typing import Callable

__all__ = ["Combine", "Tensor"]

type Combine = Callable[[float32, float32], float32]
"""Two elements to one: the step of a `zip_with`."""


@static_effect
class Tensor[B]:
    """Read one element, or combine two buffers element by element. `B` is the
    representation the installed handler picks."""
    def get(b: B, i: int) -> float32:
        """Element `i` of `b`."""
        ...

    def zip_with(a: B, b: B, combine: Combine) -> Result[B, str]:
        """`a` and `b` combined element by element, or the reason they cannot be."""
        ...
