# osprey: flavor=python
"""Python runs the arguments of a call as they are written and gives each to the
parameter it names, for a function, a record and a lambda alike
[FLAVOR-PYTHON-FUNCTIONS] (#913). The golden is the output of CPython."""

class Pair:
    left: str
    right: str

def say(text: str) -> str:
    print(text)
    return text

def named(y: str, z: str) -> str:
    return y + "/" + z

def three(a: str, b: str, c: str) -> str:
    return a + b + c

def glue(self: str, y: str, z: str) -> str:
    return self + y + z

late = lambda one, two: one + "-" + two

def main() -> None:
    print(named(z=say("first"), y=say("second")))
    print(named(y=say("third"), z=say("fourth")))
    print(three(say("a"), c=say("c"), b=say("b")))
    print(three("p", c="r", b=say("q")))
    f = lambda a, b: a + b
    print(f(b="1", a="2"))
    print(f("1", b="2"))
    print(f(b=say("inner b"), a=say("inner a")))
    print(late(two=say("two"), one=say("one")))
    pair = Pair(right=say("right"), left=say("left"))
    print(pair.left + pair.right)
    print((lambda p, q: p + q)(q="Q", p="P"))
