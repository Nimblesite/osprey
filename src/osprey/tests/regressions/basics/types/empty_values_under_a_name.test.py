# osprey: flavor=python
# [TYPE-GENERICS-EMPTY] Python twin of empty_values_under_a_name.test.osp,
# sharing its golden (#942).

class Person:
    name: str
    age: int

words = []
table = {}
failed = Error(message="failed")

def made():
    return []

def whole(x) -> Result[int, str]:
    return Success(value=x)

def reason(r):
    match r:
        case Success(value=value):
            return value + ""
        case Error(message=message):
            return message

def lists():
    check("text", "no", unwrap_or(listGet(words, 0), "no"))
    check("numbers", "7 2.5 True", f"{unwrap_or(listGet(words, 0), 7)} {unwrap_or(listGet(words, 9), 2.5)} True")
    check("record", "Ann 3", f"{unwrap_or(listGet(words, 0), Person(name='Ann', age=3)).name} {unwrap_or(listGet(words, 1), Person(name='Ann', age=3)).age}")
    check("nested", "[[]] [[], [1]]", f"{listAppend(words, [])} {listAppend(listAppend(words, []), [1])}")
    check("result", "[Success(1)]", f"{listAppend(words, whole(1))}")
    grown = listAppend(words, "x")
    more = listAppend(words, 7)
    check("the name stays empty", "[] 0 1 1", f"{words} {len(words)} {len(grown)} {len(more)}")
    check("returned", "t 5 1", f"{unwrap_or(listGet(made(), 0), 't')} {unwrap_or(listGet(made(), 0), 5)} {len(listAppend(made(), 1.5))}")
    larger = mapSet(table, "k", 1.5)
    check("map", "0 1 1.5 gone 4", f"{mapLength(table)} {mapLength(larger)} {unwrap_or(mapGet(larger, 'k'), 0.0)} {unwrap_or(mapGet(table, 'k'), 'gone')} {unwrap_or(mapGet(table, 'k'), 4)}")

def errors():
    check("each type", "z 4 1.5 A", f"{unwrap_or(failed, 'z')} {unwrap_or(failed, 4)} {unwrap_or(failed, 1.5)} {unwrap_or(failed, Person(name='A', age=1)).name}")
    check("in a list", "[Success(1), Error(failed)]", f"{[whole(1), failed]}")
    check("text", "failed", reason(failed))

test("an empty list or map is of the type each use gives it", lists)
test("a bare error or success is of the type each use gives it", errors)
