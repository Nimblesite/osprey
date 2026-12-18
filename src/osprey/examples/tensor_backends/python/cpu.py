# osprey: flavor=python
# osprey: namespace=tensors
# osprey: module=Cpu
"""The host-list interpretation of `tensors.Backends.Tensor`. Implements [STAGE-BACKEND]."""
from tensors.Backends import Tensor

__all__ = ["on_lists"]


@static_handler(Tensor[list[float32]])
class on_lists:
    """Every `Tensor` operation answered on host lists."""
    def get(b, i):
        return unwrap_or(listGet(b, i), toFloat32(0.0))

    def zip_with(a, b, f):
        return Success(value=toList(map(range(len(a)), lambda i: f(unwrap_or(listGet(a, i), toFloat32(0.0)), unwrap_or(listGet(b, i), toFloat32(0.0))))))
