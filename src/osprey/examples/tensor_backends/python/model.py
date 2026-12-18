# osprey: flavor=python
# osprey: namespace=tensors
# osprey: module=Model
"""A model written once against `tensors.Backends.Tensor`: it never names a buffer type."""
from tensors.Backends import Tensor

__all__ = ["add_f", "at", "plus"]


def add_f(a, x):
    """Two elements to one by addition."""
    return a + x


def at(m, i):
    """Element `i` of tensor `m`."""
    return perform(Tensor.get(m, i))


def plus(a, b):
    """`a` and `b` added element by element, or the handler's reason."""
    return perform(Tensor.zip_with(a, b, add_f))
