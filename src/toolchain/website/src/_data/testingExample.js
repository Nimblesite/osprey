// The Testing guide quotes the runnable example project whole, so the page never drifts from it.
const { readFileSync } = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "../../../../osprey/examples/testing");
const read = file => readFileSync(path.join(root, file), "utf8").trimEnd();
module.exports = () => ({
  source: read("src/checkout.osp"),
  tests: read("tests/checkout.test.osp"),
  manifest: read("tests/osprey.toml"),
});
