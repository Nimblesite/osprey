# osprey: flavor=python
# [MEM-REFUSED-STOP] The Python twin of shapes.osp: the same cases and answers.


class Who:
    name: str
    tags: list[str]


class Desk:
    who: Who
    seat: int
    height: float
    free: bool


@union
class Shape:
    class Dot:
        pass

    class Line:
        label: str
        next: Shape

    class Group:
        parts: list[Shape]
        by: Who


def person(name, tags):
    return Who(name=f"{name}!", tags=tags)


def desk(name, seat):
    return Desk(who=person(name, [f"x{name}", "", "日"]), seat=seat, height=0.5, free=True)


def listed(items):
    return "[" + join(mapList(items, lambda item: f'"{item}"'), ", ") + "]"


def told(who):
    return who.name + listed(who.tags)


def shown(d):
    free = "true" if d.free else "false"
    return f"{told(d.who)} {d.seat} {d.height} {free}"


def moved(d):
    return Desk(who=person(reverse(d.who.name), ["new"]), seat=wrapAdd(d.seat, 1), height=d.height, free=d.free)


def line(n):
    return Dot() if n == 0 else Line(label=f"n{n}", next=line(wrapSub(n, 1)))


def labels(shape):
    match shape:
        case Dot():
            return "."
        case Line(label=label, next=rest):
            return f"{label}>{labels(rest)}"
        case Group(parts=parts, by=by):
            return f"{told(by)}({join(mapList(parts, labels), ' ')})"


def group(parts):
    return Group(parts=parts, by=person("é", []))


def ages():
    return {"é": "e-acute", "b": "bee", "": "empty"}


def at_key(d, key):
    return f'{unwrap_or(mapGet(d, key), "none")}'


def count(d):
    return f'{mapLength(d)}:{at_key(d, "é")}:{at_key(d, "")}:{at_key(d, "zz")}'


def changed(d):
    return mapRemove(mapSet(d, "zz", "last"), "é")


def seated(name):
    staff = {"日": desk("a", 1), "": desk("", 0)}
    match mapGet(staff, name):
        case Success(value=value):
            return shown(value)
        case Error(message=_):
            return f"nobody at {name}"


def desks(names):
    return join(mapList(names, lambda name: shown(desk(name, byteLength(name)))), "; ")


def adder(who):
    return lambda more: f"{who.name}{more}"


def times(text, n):
    return unwrap_or(repeat(text, n), "no text")


def ends(text):
    return f"{byteLength(text)} {take(text, 2)} {drop(text, 4995)}"


def answer(at):
    match at:
        case "record":
            return shown(desk("é", 7))
        case "record of empty parts":
            return told(Who(name="", tags=[]))
        case "record at the largest number":
            return shown(desk("", 9223372036854775807))
        case "record changed":
            return shown(moved(desk("ab", -1)))
        case "union of none":
            return labels(line(0))
        case "union of one":
            return labels(line(1))
        case "union of many":
            return labels(line(12))
        case "union in a union":
            return labels(group([line(2), Dot(), group([]), group([line(1)])]))
        case "map":
            return count(ages())
        case "map of none":
            return f'{mapLength(mapRemove({"a": "b"}, "a"))}'
        case "map changed":
            return count(changed(ages()))
        case "map of records":
            return f'{seated("日")}; {seated("")}; {seated("é")}'
        case "list of records":
            return desks(["a", "", "日é"])
        case "list of no records":
            return f"<{desks([])}>"
        case "list of lists":
            return "[" + join(mapList([["a", "日"], [], [""]], listed), ", ") + "]"
        case "closure":
            return join(mapList(["", "日"], adder(person("w", []))), ",")
        case "text of 0":
            return f'<{times("日", 0)}>'
        case "text of 1":
            return f'<{times("日", 1)}>'
        case "text past a page":
            return ends(times("日é", 1000))
        case _:
            return "no such case"


print(answer(unwrap_or(listGet(args(), 0), "")))
