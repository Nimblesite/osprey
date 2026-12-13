# osprey: flavor=python
# osprey: namespace=numpy
# osprey: module=Device
"""The GPU interpretation of `Storage.Buffer`: every operation is a kernel, a
product or a transfer of the GPU surface — the CuPy equivalent, with device
placement decided by the handler rather than a duplicate API. Kernels run on
Metal or OpenCL when `OSPREY_GPU` selects a device and on the host backend
otherwise, with the same bytes either way [GPU-BACKEND-HOST]. Implements
[PORT-DEVICE], [GPU-DEVICE], [FLAVOR-PYTHON-GPU].
"""
from numpy import Storage

__all__ = ["on_gpu"]


def answered(result):
    """Keep a successful GPU value or translate its runtime error into text."""
    match result:
        case Success(value=value):
            return Success(value=value)
        case Failure(error=message):
            return Failure(error=toString(message))


@handler(GpuBackend)
class _gpu_backend:
    """Turn a typed backend abort into the Buffer arm's `Failure` message."""

    def fail(fault):
        return Failure(error=f"{fault.operation}: {fault.message}")


@static_handler(Storage.Buffer[GpuBuffer[float]])
class on_gpu:
    """GPU buffers, and `device` reports which backend executes them. The
    bytes are the same whichever backend `OSPREY_GPU` selects, so the values
    an example prints do not depend on it.

    # Examples
    ```osprey native
    from numpy import Device, Errors, Storage

    def work():
        b = Storage.lift([4.0, 5.0, 6.0])
        print(f"{Storage.lower(b)} {Storage.at(b, 1)} {Storage.length_of(b)} {perform(Storage.Buffer.reduce(b, 0.0, Storage.add_f))}")

    match attempt(lambda: print(Device.on_gpu(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [4.0, 5.0, 6.0] 5.0 3 Success(15.0)
    Success(0)
    ```
    """
    def build(n, f):
        with _gpu_backend:
            return andThen(gpuIota(n), lambda v: answered(gpuMap(v, f)))

    def get(b, i):
        return unwrap_or(gpuGet(b, i), 0.0)

    def length(b):
        return gpuLength(b)

    def zip_with(a, b, f):
        with _gpu_backend:
            return answered(gpuZipWith(a, b, f))

    def reduce(b, seed, f):
        with _gpu_backend:
            return answered(gpuFold(b, seed, f))

    def mat_mul(a, b, rows, inner, cols):
        return answered(gpuMatMul(a, b, rows, inner, cols))

    def from_list(xs):
        return answered(toGpu(xs))

    def to_list(b):
        return answered(fromGpu(b))

    def device():
        return gpuDevice()
