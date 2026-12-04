const { readFileSync } = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "../../../../osprey/examples/llms/gpt2/python");
const read = file => readFileSync(path.join(root, file), "utf8");
const required = (source, pattern) => {
  const text = source.match(pattern)?.[0];
  if (!text) throw new Error(`GPT-2 excerpt moved: ${pattern}`);
  return text.trimEnd();
};
module.exports = () => {
  const tensor = read("backends.py");
  const gpu = read("gpu.py");
  return {
    gpuProduct: required(gpu, /^    def mat_mul\(a, b, rows, inner, cols\):\n.*$/m).replace(/^    /gm, ""),
    tensor: `@static_effect\nclass Tensor[B]:\n${tensor.split("\n").filter(line => /^    def (build|get|mat_mul|load|device)\(/.test(line)).join("\n")}`,
  };
};
