// osprey: flavor=typescript
// [ARITH-CHECKED] every flavor lowers `try` and `?:` to the same thing
// [PROBE-EXPECT] run: 5 -1 6
const share = (a, b: int) => attempt(() => intDiv(a, b));
const bump = (a, b) => unwrapOr(attempt(() => a + b), -1);
print(`${unwrapOr(share(10, 2), -1)} ${unwrapOr(share(10, 0), -1)} ${bump(3, 3)}`);
