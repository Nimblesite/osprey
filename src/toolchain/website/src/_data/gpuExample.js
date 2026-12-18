// Verbatim excerpts from the Python-flavor GPT-2 backend, which lives in
// Nimblesite/osprey-ai (src/osprey/examples/llms/gpt2/python/{backends,gpu}.py).
// Committed here so the docs build without that checkout.
const tensor = `@static_effect
class Tensor[B]:
    def build(size: int, kernel: Kernel) -> Result[B, str]:
    def get(buffer: B, index: int) -> float32:
    def mat_mul(a: B, b: B, rows: int, inner: int, cols: int) -> Result[B, str]:
    def load(path: str, name: str) -> Result[B, str]:
    def device() -> str:`;

const gpuProduct = `def mat_mul(a, b, rows, inner, cols):
    return answered(gpuMatMul(a, b, rows, inner, cols))`;

module.exports = () => ({ tensor, gpuProduct });
