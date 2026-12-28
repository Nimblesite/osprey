# osprey: flavor=python
# [MEM-REUSE-RECORD] Python twin of record.osp: one step replaces a record.
# Run as `record <variant> <steps>`.
class State:
    count: int
    total: int


def bump(s):
    return update(s, count=wrapAdd(s.count, 1))


def named(s, n):
    if n == 0:
        result = s
    else:
        result = named(bump(s), wrapSub(n, 1))
    return result


def shared(s, n, seen):
    if n == 0:
        result = wrapAdd(seen, s.count)
    else:
        before = s
        after = bump(s)
        result = shared(after, wrapSub(n, 1), wrapAdd(seen, wrapSub(after.count, before.count)))
    return result


def show(s):
    return f"{s.count} {s.total}"


variant = unwrap_or(listGet(args(), 0), "")
steps = unwrap_or(parseInt(unwrap_or(listGet(args(), 1), "0")), 0)
start = State(count=0, total=7)
if variant == "named":
    print(show(named(start, steps)))
elif variant == "shared":
    print(shared(start, steps, 0))
else:
    print("unknown variant")
