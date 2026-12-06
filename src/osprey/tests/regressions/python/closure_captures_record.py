# osprey: flavor=python
"""A record built in each iteration of a fused `map` loop and read through a
lambda that captures it leaked under ARC: the captured owner was registered in
the frame beneath the innermost one, which inside a loop body with no
statement frame is the function frame, so every iteration overwrote the
previous record's slot and all but the last were never released. Owners now
register in the innermost scope frame, the loop body, which releases them per
iteration. Found by the @osprey/tokenizers port suite. [GC-ARC-PERCEUS]

`pair` is generic, so each call inlines its body into the caller. The
caller's last read of `response` was the call itself, and a lambda built in
the inlined body took `response` as that last use: the lambda freed it, and
the body read `response.parts` from freed memory (0, garbage, or SIGSEGV;
the @osprey/pydantic-ai `Direct.events_of` example). An inlined body no
longer moves its caller's bindings."""


class Rec:
    xs: list[int]


def f(r):
    return toList(map(range(len(r.xs)), lambda i: unwrap_or(listGet(r.xs, i), 0)))


class Part:
    content: str


class Resp:
    parts: list[Part]


def apply(read):
    return read(0)


def pair(response):
    first = apply(lambda i: unwrap_or(listGet(response.parts, i), Part(content="")).content)
    starts = toList(map(range(len(response.parts)), lambda i: unwrap_or(listGet(response.parts, i), Part(content=""))))
    ends = toList(map(range(len(response.parts)), lambda i: unwrap_or(listGet(response.parts, i), Part(content=""))))
    return f"{first} {len(starts)} {len(ends)} {len(response.parts)} {len(listConcat(starts, ends))}"


def show(parts):
    response = Resp(parts=parts)
    return pair(response)


def main():
    count = toString(len(toList(map(range(13), lambda _i: f(Rec(xs=[1, 2, 3]))))))
    one = show([Part(content="a")])
    three = show([Part(content="b"), Part(content="c"), Part(content="d")])
    return print(f"{count}\n{one}\n{three}\n{show([Part(content="e"), Part(content="f")])}")
