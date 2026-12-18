# osprey: flavor=python
# osprey: namespace=tensors
# osprey: module=Gpu
"""The GPU interpretation of `tensors.Backends.Tensor`. Implements [STAGE-BACKEND], [GPU-DEVICE]."""
from tensors.Backends import Tensor

__all__ = ["on_gpu"]


def answered(result):
    """A GPU result, or the runtime's reason as text."""
    match result:
        case Success(value=value):
            return Success(value=value)
        case Error(message=message):
            return Error(message=toString(message))


@handler(GpuBackend)
class _gpu_backend:
    """Turn a typed backend abort into the Tensor arm's `Error` message."""
    def fail(fault):
        return Error(message=f"{fault.operation}: {fault.message}")


@static_handler(Tensor[GpuBuffer[float32]])
class on_gpu:
    """Every `Tensor` operation answered on GPU buffers."""
    def get(b, i):
        return unwrap_or(gpuGet(b, i), toFloat32(0.0))

    def zip_with(a, b, f):
        with _gpu_backend:
            return answered(gpuZipWith(a, b, f))
