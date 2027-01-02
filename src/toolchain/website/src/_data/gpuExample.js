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

// Apple M4 Max, 16 October 2026. Seconds including weight loading, median of three runs.
const timings = [
  { task: "Train the LLM: one step", cpu: 25.2, metal: 7.6, opencl: 7.8 },
  { task: "Generate text: 20 tokens", cpu: 6.5, metal: 6.9, opencl: 6.8 },
];

module.exports = () => ({ tensor, gpuProduct, timings });
