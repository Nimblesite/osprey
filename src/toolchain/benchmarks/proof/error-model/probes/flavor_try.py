# osprey: flavor=python
# [ARITH-CHECKED] every flavor lowers `try` and `?:` to the same thing
# [PROBE-EXPECT] run: 5 -1 DivideByZero 6
def share(a, b):
    return attempt(lambda: intDiv(a, b))

def kind(r):
    match r:
        case Success(value):
            return f"{value}"
        case Error(message):
            return f"{message.kind}"

def bump(a, b):
    return unwrap_or(attempt(lambda: a + b), -1)

print(f"{unwrap_or(share(10, 2), -1)} {unwrap_or(share(10, 0), -1)} {kind(share(1, 0))} {bump(3, 3)}")
