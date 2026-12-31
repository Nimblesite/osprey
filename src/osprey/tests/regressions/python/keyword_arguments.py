# osprey: flavor=python
"""Python runs the arguments of a call as they are written and gives each to the
parameter it names, for a function, a record and a lambda alike
[FLAVOR-PYTHON-FUNCTIONS] (#913). The golden is the output of CPython."""

class Pair:
    left: str
    right: str

def say(text):
    print(text)
    return text

def show(text):
    print(text)

def named(y, z):
    return y + "/" + z

def three(a, b, c):
    return a + b + c

def glue(self, y, z):
    return self + y + z

late = lambda one, two: one + "-" + two

def main():
    show(named(z=say("first"), y=say("second")))
    show(named(y=say("third"), z=say("fourth")))
    show(three(say("a"), c=say("c"), b=say("b")))
    show(three("p", c="r", b=say("q")))
    f = lambda a, b: a + b
    show(f(b="1", a="2"))
    show(f("1", b="2"))
    show(f(b=say("inner b"), a=say("inner a")))
    show(late(two=say("two"), one=say("one")))
    pair = Pair(right=say("right"), left=say("left"))
    show(pair.left + pair.right)
    show((lambda p, q: p + q)(q="Q", p="P"))
