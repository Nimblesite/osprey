// [MEM-REUSE-RECORD] TypeScript twin of record.osp: one step replaces a record.
// Run as `record <variant> <steps>`.
interface State {
  readonly count: int;
  readonly total: int;
}

function bump(s): State {
  return { ...s, count: wrapAdd(s.count, 1) };
}

function named(s, n) {
  return n === 0 ? s : named(bump(s), wrapSub(n, 1));
}

function shared(s, n, seen) {
  if (n === 0) return wrapAdd(seen, s.count);
  const before = s;
  const after = bump(s);
  return shared(after, wrapSub(n, 1), wrapAdd(seen, wrapSub(after.count, before.count)));
}

const show = (s: State) => `${s.count} ${s.total}`;

const variant = unwrapOr(listGet(args(), 0), "");
const steps = unwrapOr(parseInt(unwrapOr(listGet(args(), 1), "0")), 0);
const start: State = { count: 0, total: 7 };
print(variant === "named" ? show(named(start, steps)) : variant === "shared" ? `${shared(start, steps, 0)}` : "unknown variant");
