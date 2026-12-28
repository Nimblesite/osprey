# osprey: flavor=python
# [FLAVOR-PYTHON-FAMILY-TEST] Python twin of family_questions.test.osp. CPython
# gives the same answers, except for `split`, which has a `Result` here.
from typing import Any


class Point:
    x: int
    items: list[int]


@union
class Shape:
    class Dot:
        pass

    class Line:
        length: int


def half(n) -> int:
    return n


def asked(value):
    return f"{isinstance(value, list)} {isinstance(value, dict)} {callable(value)}"


def unknown(value: Any):
    return asked(value)


def kind(value: Any):
    if isinstance(value, list):
        return "list"
    elif isinstance(value, dict):
        return "map"
    else:
        return "other"


def a_list():
    return "true false false"


def a_map():
    return "false true false"


def a_function():
    return "false false true"


def no_family():
    return "false false false"


def known_types():
    check("list", a_list(), asked([1]))
    check("empty list", a_list(), asked([]))
    check("list of lists", a_list(), asked([["é"], []]))
    check("list of functions", a_list(), asked([half]))
    check("map", a_map(), asked({"日": 1}))
    check("empty map", a_map(), asked({}))
    check("map of lists", a_map(), asked({"": [1]}))
    check("function", a_function(), asked(half))
    check("lambda", a_function(), asked(lambda n: n + 1))
    check("least int", no_family(), asked(0 - 9223372036854775807))
    check("float", no_family(), asked(0.5))
    check("bool", no_family(), asked(True))
    check("empty text", no_family(), asked(""))
    check("text that looks like a list", no_family(), asked("[1]"))
    check("record that holds a list", no_family(), asked(Point(x=1, items=[1])))
    check("union", no_family(), asked(Line(length=1)))
    check("result of a list", no_family(), asked(split("a,b", ",")))


def unknown_types():
    check("list", a_list(), unknown([1]))
    check("map", a_map(), unknown({"日": 1}))
    check("function", a_function(), unknown(half))
    check("text", no_family(), unknown("[1]"))
    check("record", no_family(), unknown(Point(x=1, items=[])))


def branches():
    check("kinds", "list map other", f'{kind([])} {kind({})} {kind("")}')
    check("not", "false", f"{not isinstance([1], list)}")
    check("and", "true", f"{isinstance([1], list) and not isinstance([1], dict)}")
    check("or", "true", f"{isinstance([1], dict) or isinstance([1], list)}")
    check("answer of an answer", "false", f"{isinstance(isinstance([1], list), list)}")


test("a value of a known type says which family it is", known_types)
test("a value of an unknown type says the same", unknown_types)
test("the answer decides a branch and joins other conditions", branches)
