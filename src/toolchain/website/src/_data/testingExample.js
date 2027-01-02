// The Testing guide quotes its runnable examples from one source, so the page and its Playground links never drift.
const { readFileSync } = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "../../../../osprey/examples/testing");
const read = file => readFileSync(path.join(root, file), "utf8").trimEnd();

const basic = `fn shippingCents(orderCents) =
    if orderCents < 0 { Error { message: "negative total" } }
    else if orderCents >= 5000 { Success { value: 0 } }
    else { Success { value: 795 } }

test("orders of 5000 cents or more ship free", fn() => {
    expect(shippingCents(5000), Success { value: 0 })
    expect(shippingCents(8500), Success { value: 0 })
})

test("smaller orders pay flat-rate shipping", fn() => {
    expect(shippingCents(2499), Success { value: 795 })
})

test("negative totals return an error", fn() => {
    expectError(shippingCents(-100), "negative total")
})`;

const basicMl = `shippingCents orderCents =
    match orderCents < 0
        true => Error(message = "negative total")
        false => match orderCents >= 5000
            true => Success(value = 0)
            false => Success(value = 795)

test "orders of 5000 cents or more ship free" (\\() =>
    expect (shippingCents 5000) (Success(value = 0))
    expect (shippingCents 8500) (Success(value = 0)))

test "smaller orders pay flat-rate shipping" (\\() =>
    expect (shippingCents 2499) (Success(value = 795)))

test "negative totals return an error" (\\() =>
    expectError (shippingCents (-100)) "negative total")`;

const playgroundLink = (flavor, code) => `/playground/#${flavor}/${encodeURIComponent(`${code}\n`)}`;

module.exports = () => ({
  basic,
  basicMl,
  basicPlayground: playgroundLink("osp", basic),
  basicMlPlayground: playgroundLink("ml", basicMl),
  source: read("src/checkout.osp"),
  tests: read("tests/checkout.test.osp"),
  manifest: read("tests/osprey.toml"),
});
