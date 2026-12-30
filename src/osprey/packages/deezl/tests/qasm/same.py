# osprey: flavor=python
"""same EXPECTED GOT: prints how the results of a circuit differ, and nothing when they agree: the same results with the same chances, but for
two millionths. A result with a chance of less than that may be missing on one side. Why there is no such circuit is worded freely."""

ROOM = 2


def part(row, mark, at):
    return unwrap_or(listGet(unwrap_or(split(row, mark), []), at), "")


def bits(row):
    return trim(unwrap_or(substring(row, 0, max(0, wrapSub(length(row), 9))), ""))


def chance(row):
    """The number with six decimals at the end of a line, in millionths, or -1."""
    word = unwrap_or(substring(row, max(0, wrapSub(length(row), 8)), length(row)), "")
    fits = length(part(word, ".", 0)) == 1 and length(part(word, ".", 1)) == 6
    return unwrap_or(parseInt(unwrap_or(replace(word, ".", ""), "")), -1) if fits else -1


def read(path):
    rows = lines(unwrap_or(readFile(path), ""))
    return foldList(rows, {}, lambda found, row: mapSet(found, bits(row), chance(row)))


def is_circuit(found):
    return mapLength(found) > 0 and foldList(mapValues(found), True, lambda fine, one: fine and one >= 0)


def differs(want, got, key):
    return abs(wrapSub(unwrap_or(mapGet(want, key), 0), unwrap_or(mapGet(got, key), 0))) > ROOM


def answer(want, got):
    if is_circuit(want) and is_circuit(got):
        wrong = filterList(mapKeys(mapMerge(want, got)), lambda key: differs(want, got, key))
        return join(mapList(listTake(wrong, 5), lambda key: f"{key}: {unwrap_or(mapGet(want, key), 0)} millionths expected, {unwrap_or(mapGet(got, key), 0)} printed"), "\n")
    else:
        return "" if is_circuit(want) == is_circuit(got) else "one side has no such circuit"


def told():
    return answer(read(unwrap_or(listGet(args(), 0), "")), read(unwrap_or(listGet(args(), 1), "")))


match attempt(told):
    case Success(value=found):
        if found != "":
            print(found)
    case Error(message=_):
        print("a sum that is too large stopped the comparison")
