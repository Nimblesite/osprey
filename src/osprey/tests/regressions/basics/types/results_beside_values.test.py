# osprey: flavor=python
# [TYPE-GENERICS-NO-WRAP] Python twin of results_beside_values.test.osp (#933).

def whole(x):
    if x > 0:
        return Success(value=x)
    else:
        return Error(message="low")

def written(x: int) -> Result[int, str]:
    return x

def told(r: Result[int, str]):
    return f"{r}"

def kept():
    check("literal", "[Success(1), Error(low)]", f"{[whole(1), whole(0)]}")
    check("appended", "[Success(1), Error(low)]", f"{listAppend([whole(1)], whole(0))}")
    check("prepended", "[Error(low), Success(1)]", f"{listPrepend([whole(1)], whole(0))}")
    check("from none", "[Success(9)]", f"{listAppend([], whole(9))}")
    check("wrapped", "[Success(1), Success(5)]", f"{listAppend([whole(1)], Success(value=5))}")
    check("in a map", "1", f"{mapLength(mapSet({}, 'a', whole(1)))}")

def wrapped():
    check("return", "Success(5)", f"{written(5)}")
    check("negative", "Success(-1)", f"{written(-1)}")
    check("parameter", "Success(5) Error(low)", f"{told(5)} {told(whole(0))}")

test("a list keeps each result it is given", kept)
test("a bare value is wrapped where the result is written", wrapped)
