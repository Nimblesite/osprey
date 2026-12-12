# osprey: flavor=python
# osprey: namespace=numpy
# osprey: module=Storage
"""The buffer dialect every numpy array computes through.

`Array.NDArray` holds its elements in a `B` and never names the buffer type:
`Host.on_host` answers every `Buffer` operation with host list code and
`Device.on_gpu` with the GPU surface, so the handler a program installs decides
where the arithmetic runs. Both interpretations accumulate reductions in
element order from the seed and products in `k` order from 0.0, so they agree
bit for bit. Implements [PORT-DEVICE], [FLAVOR-PYTHON-GPU], [GPU-DEVICE].
"""
from typing import Callable
from numpy import Errors

__all__ = [
    "Buffer", "built", "reduced", "at", "length_of", "lift", "lower", "add_f", "mul_f",
    "max_f", "min_f", "infinity", "not_a_number",
]


@static_effect
class Buffer[B]:
    """The buffer operations the port needs: build a buffer of `size` elements
    from an index function, read and measure one, combine two elementwise,
    reduce one to a scalar, multiply two row-major matrices (each an `Error`
    when the runtime cannot run the kernel or an operand's length disagrees
    with the stated shape), lift and lower host lists, and say which
    interpretation is answering. `B` is the representation the installed
    handler picks."""
    def build(size: int, kernel: Callable[[int], float]) -> Result[B, str]:
        """Builds a buffer of `size` elements, element `i` given by `kernel(i)`, or an Error when the runtime cannot run it.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            squares = Storage.built(perform(Storage.Buffer.build(4, lambda i: toFloat(i) * toFloat(i))))
            print(f"{Storage.lower(squares)} {perform(Storage.Buffer.build(-1, lambda _i: 0.0))}")

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        [0.0, 1.0, 4.0, 9.0] Failure(Storage.Buffer.build: a negative element count)
        Success(0)
        ```
        """
        ...
    def get(buffer: B, index: int) -> float:
        """Reads `buffer`'s element at `index`.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            b = Storage.lift([4.0, 5.0, 6.0])
            print(f"{perform(Storage.Buffer.get(b, 1))} {perform(Storage.Buffer.get(b, 0))}")

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        5.0 4.0
        Success(0)
        ```
        """
        ...
    def length(buffer: B) -> int:
        """The element count of `buffer`.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            print(f"{perform(Storage.Buffer.length(Storage.lift([1.0, 2.0, 3.0])))} {perform(Storage.Buffer.length(Storage.lift([])))}")

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        3 0
        Success(0)
        ```
        """
        ...
    def zip_with(a: B, b: B, combine: Callable[[float, float], float]) -> Result[B, str]:
        """Combines two buffers elementwise with `combine`, as long as the shorter one; an Error when the kernel cannot run.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            print(f"{perform(Storage.Buffer.zip_with(Storage.lift([1.0, 2.0]), Storage.lift([10.0, 20.0]), Storage.add_f))} {perform(Storage.Buffer.zip_with(Storage.lift([1.0, 2.0]), Storage.lift([10.0, 20.0, 30.0]), Storage.mul_f))}")

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        Success([11.0, 22.0]) Success([10.0, 40.0])
        Success(0)
        ```
        """
        ...
    def reduce(buffer: B, seed: float, combine: Callable[[float, float], float]) -> Result[float, str]:
        """Folds `combine` over `buffer` from `seed` in element order; an Error when the kernel cannot run.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            print(f"{perform(Storage.Buffer.reduce(Storage.lift([1.0, 2.0, 3.0, 4.0]), 0.0, Storage.add_f))} {perform(Storage.Buffer.reduce(Storage.lift([1.0, 2.0, 3.0, 4.0]), 1.0, Storage.mul_f))}")

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        Success(10.0) Success(24.0)
        Success(0)
        ```
        """
        ...
    def mat_mul(a: B, b: B, rows: int, inner: int, cols: int) -> Result[B, str]:
        """The row-major `rows` x `cols` product of two buffers sharing `inner` elements, or the product-length error when an operand disagrees with its shape.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            a = Storage.lift([1.0, 2.0, 3.0, 4.0])
            print(f"{perform(Storage.Buffer.mat_mul(a, Storage.lift([5.0, 6.0, 7.0, 8.0]), 2, 2, 2))} {perform(Storage.Buffer.mat_mul(Storage.lift([1.0, 2.0, 3.0]), a, 2, 2, 2))}")

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        Success([19.0, 22.0, 43.0, 50.0]) Failure(gpuMatMul: left operand: has 3 elements, the stated shape needs 4)
        Success(0)
        ```
        """
        ...
    def from_list(values: list[float]) -> Result[B, str]:
        """Lifts a host list of doubles into a buffer; an Error when the transfer fails.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            print(perform(Storage.Buffer.from_list([1.5, 2.5])))

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        Success([1.5, 2.5])
        Success(0)
        ```
        """
        ...
    def to_list(buffer: B) -> Result[list[float], str]:
        """Lowers a buffer into a host list of doubles; an Error when the transfer fails.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            print(perform(Storage.Buffer.to_list(Storage.lift([1.5, 2.5]))))

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        Success([1.5, 2.5])
        Success(0)
        ```
        """
        ...
    def device() -> str:
        """Which interpretation answers: `host`, or the GPU backend executing the kernels.

        # Examples
        ```osprey native
        from numpy import Errors, Host, Storage

        def work():
            print(perform(Storage.Buffer.device()))

        match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
            case Success(_):
                pass
            case Failure(error=e):
                print(e)
        ```
        ```output
        host
        Success(0)
        ```
        """
        ...


def built(result):
    """Use a successful build or leave the checked region with its reason.

    The raising policy never resumes: the final expression only supplies the
    abandoned branch's buffer type — an empty upload, itself collapsed here —
    as in Linalg.product_data.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Errors.checked_values(lambda: Storage.lower(Storage.built(Success(value=[1.0, 2.0]))))} {Errors.checked_values(lambda: Storage.lower(Storage.built(Failure(error="upload failed"))))}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([1.0, 2.0]) Failure(upload failed)
    Success(0)
    ```
    """
    match result:
        case Success(value=value):
            return value
        case Failure(error=message):
            _g = Errors.fail(message)
            return lift([])


def reduced(result):
    """Use a successful reduction or leave the checked region with its reason.

    The raising policy never resumes: the final expression only supplies the
    abandoned branch's float type, as in Linalg.product_data.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Errors.checked_float(lambda: Storage.reduced(Success(value=2.5)))} {Errors.checked_float(lambda: Storage.reduced(Failure(error="kernel failed")))}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(2.5) Failure(kernel failed)
    Success(0)
    ```
    """
    match result:
        case Success(value=value):
            return value
        case Failure(error=message):
            _g = Errors.fail(message)
            return 0.0


def at(buffer, index):
    """Reads one element of a buffer.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        b = Storage.lift([4.0, 5.0, 6.0])
        print(f"{Storage.at(b, 1)} {Storage.at(b, 2)}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    5.0 6.0
    Success(0)
    ```
    """
    return perform(Buffer.get(buffer, index))


def length_of(buffer):
    """The element count of a buffer.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Storage.length_of(Storage.lift([1.0, 2.0, 3.0]))} {Storage.length_of(Storage.lift([]))}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3 0
    Success(0)
    ```
    """
    return perform(Buffer.length(buffer))


def lift(values):
    """Lifts a host list of doubles into a buffer, or leaves the checked region
    with the runtime's reason.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        b = Storage.lift([4.0, 5.0, 6.0])
        print(f"{Storage.length_of(b)} {Storage.lower(b)} {Storage.length_of(Storage.lift([]))}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3 [4.0, 5.0, 6.0] 0
    Success(0)
    ```
    """
    return built(perform(Buffer.from_list(values)))


def lower(buffer):
    """Lowers a buffer into a host list of doubles.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(Storage.lower(Storage.lift([1.5, 2.5])))

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1.5, 2.5]
    Success(0)
    ```
    """
    match perform(Buffer.to_list(buffer)):
        case Success(value=value):
            return value
        case Failure(error=message):
            _g = Errors.fail(message)
            return []


def add_f(a, b):
    """Addition as a combine kernel.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Storage.add_f(1.0, 2.0)} {Storage.add_f(-1.5, 0.5)}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3.0 -1.0
    Success(0)
    ```
    """
    return a + b


def mul_f(a, b):
    """Multiplication as a combine kernel.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Storage.mul_f(3.0, 4.0)} {Storage.mul_f(-1.0, 0.5)}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    12.0 -0.5
    Success(0)
    ```
    """
    return a * b


def max_f(a, b):
    """np.maximum's kernel: NaN wins, else the larger.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Storage.max_f(1.0, 2.0)} {Storage.max_f(2.0, 1.0)} {Storage.max_f(Storage.not_a_number(), 2.0)}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    2.0 2.0 nan
    Success(0)
    ```
    """
    return a if a != a else (b if b != b else (b if b > a else a))


def min_f(a, b):
    """np.minimum's kernel: NaN wins, else the smaller.

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Storage.min_f(1.0, 2.0)} {Storage.min_f(2.0, 1.0)} {Storage.min_f(2.0, Storage.not_a_number())}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1.0 1.0 nan
    Success(0)
    ```
    """
    return a if a != a else (b if b != b else (b if b < a else a))


def infinity():
    """IEEE positive infinity (the flavor has no infinity literal).

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        print(f"{Storage.infinity()} {Storage.infinity() > 1.0e308}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    inf true
    Success(0)
    ```
    """
    return exp(1000.0)


def not_a_number():
    """IEEE NaN (the flavor has no NaN literal).

    # Examples
    ```osprey native
    from numpy import Errors, Host, Storage

    def work():
        nan = Storage.not_a_number()
        print(f"{nan} {nan == nan}")

    match attempt(lambda: print(Host.on_host(lambda: Errors.checked(work)))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    nan false
    Success(0)
    ```
    """
    return infinity() - infinity()
