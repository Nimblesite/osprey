# osprey: flavor=python
# osprey: namespace=pydantic_ai
# osprey: module=JsonUtil
"""Reading and building `Json` values the way the port's wire code needs.

Not a pydantic_ai module: it stands in for the dict/pydantic_core access the
CPython code does inline (`data.get('x')`, `to_json`, `from_json`).
"""

__all__ = [
    "text_at", "int_at", "float_at", "bool_at", "number", "list_at", "object_at", "member", "obj",
    "encode", "decode", "members_of", "items_of", "of_map", "to_map", "is_null", "has", "jtext", "jint", "member_name", "member_value",
    "rewrap",
]


def rewrap(result, wrap):
    """`result`'s value passed to `wrap`, or its error unchanged.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    def show():
        doubled = JsonUtil.rewrap(Success(value=2), lambda n: n * 3)
        kept = JsonUtil.rewrap(Failure(error="bad"), lambda n: n * 3)
        print(f"{doubled} {kept}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(6) Failure(bad)
    ```
    """
    match result:
        case Success(value=value):
            return Success(value=wrap(value))
        case Failure(error=message):
            return Failure(error=message)


def is_null(value) -> bool:
    """Whether a value is JSON null.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    print(f"{JsonUtil.is_null(JsonNull())} {JsonUtil.is_null(JsonUtil.object_at(JsonUtil.jint(1), "x"))} {JsonUtil.is_null(JsonUtil.jtext("s"))}")
    ```
    ```output
    true true false
    ```
    """
    match value:
        case JsonNull():
            return True
        case _:
            return False


def text_at(value, name, fallback) -> str:
    """`value[name]` as text, `fallback` when absent or not a string.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"t":"x","n":7}'), JsonNull())
    print(f"{JsonUtil.text_at(value, "t", "-")}|{JsonUtil.text_at(value, "n", "-")}|{JsonUtil.text_at(value, "gone", "-")}")
    ```
    ```output
    x|-|-
    ```
    """
    return unwrap_or(jsonText(object_at(value, name)), fallback)


def int_at(value, name, fallback) -> int:
    """`value[name]` as an int, `fallback` when absent or not an integer.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"n":7,"f":2.5}'), JsonNull())
    print(f"{JsonUtil.int_at(value, "n", 0)}|{JsonUtil.int_at(value, "f", 0)}|{JsonUtil.int_at(value, "gone", -1)}")
    ```
    ```output
    7|0|-1
    ```
    """
    return unwrap_or(jsonInt(object_at(value, name)), fallback)


def number(value, fallback) -> float:
    """A JSON number as a float (an integer converts), `fallback` otherwise.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    whole = JsonUtil.number(JsonInt(2), 9.9)
    print(f"{whole} {JsonUtil.number(JsonFloat(1.5), 9.9)} {JsonUtil.number(JsonString("x"), 9.9)}")
    ```
    ```output
    2.0 1.5 9.9
    ```
    """
    match value:
        case JsonInt(i):
            return toFloat(i)
        case JsonFloat(f):
            return f
        case _:
            return fallback


def float_at(value, name, fallback) -> float:
    """`value[name]` as a float (an integer converts), `fallback` otherwise.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"n":7,"f":2.5}'), JsonNull())
    print(f"{JsonUtil.float_at(value, "n", 0.0)}|{JsonUtil.float_at(value, "f", 0.0)}|{JsonUtil.float_at(value, "s", 0.0)}")
    ```
    ```output
    7.0|2.5|0.0
    ```
    """
    return number(object_at(value, name), fallback)


def bool_at(value, name, fallback) -> bool:
    """`value[name]` as a bool, `fallback` when absent or not a boolean.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"b":true,"s":"x"}'), JsonNull())
    print(f"{JsonUtil.bool_at(value, "b", False)}|{JsonUtil.bool_at(value, "s", False)}|{JsonUtil.bool_at(value, "gone", True)}")
    ```
    ```output
    true|false|true
    ```
    """
    return unwrap_or(jsonBool(object_at(value, name)), fallback)


def items_of(value) -> list[Json]:
    """The elements of a JSON array, `[]` for anything else.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    pair = JsonUtil.items_of(JsonArray([JsonInt(1), JsonInt(2)]))
    print(f"{toString(pair)} {toString(JsonUtil.items_of(JsonUtil.jint(1)))} {toString(JsonUtil.items_of(JsonNull()))}")
    ```
    ```output
    [JsonInt(1), JsonInt(2)] [] []
    ```
    """
    match value:
        case JsonArray(items):
            return items
        case _:
            return []


def members_of(value) -> list[JsonMember]:
    """The members of a JSON object, `[]` for anything else.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    members = JsonUtil.members_of(unwrap_or(JsonUtil.decode('{"a":1,"b":2}'), JsonNull()))
    first = unwrap_or(listGet(members, 0), JsonUtil.member("", JsonNull()))
    print(f"{len(members)} {JsonUtil.member_name(first)} {JsonUtil.encode(JsonUtil.member_value(first))} {len(JsonUtil.members_of(JsonArray([])))}")
    ```
    ```output
    2 a 1 0
    ```
    """
    match value:
        case JsonObject(members):
            return members
        case _:
            return []


def list_at(value, name) -> list[Json]:
    """`value[name]` as an array's elements, `[]` when absent.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"l":[1,2],"o":{"x":1}}'), JsonNull())
    print(f"{len(JsonUtil.list_at(value, "l"))}|{len(JsonUtil.list_at(value, "o"))}|{len(JsonUtil.list_at(value, "gone"))}")
    ```
    ```output
    2|0|0
    ```
    """
    return items_of(object_at(value, name))


def object_at(value, name) -> Json:
    """`value[name]`, `JsonNull()` when absent.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"l":[1,2]}'), JsonNull())
    print(f"{JsonUtil.encode(JsonUtil.object_at(value, "l"))} {JsonUtil.is_null(JsonUtil.object_at(value, "gone"))}")
    ```
    ```output
    [1,2] true
    ```
    """
    return unwrap_or(jsonField(value, name), JsonNull())


def has(value, name) -> bool:
    """Whether an object carries a member `name`; a JSON null member is present, an absent one is not.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = unwrap_or(JsonUtil.decode('{"l":[1],"z":null}'), JsonNull())
    print(f"{JsonUtil.has(value, "l")} {JsonUtil.has(value, "z")} {JsonUtil.has(value, "gone")}")
    ```
    ```output
    true true false
    ```
    """
    return len(filterList(members_of(value), lambda m: member_name(m) == name)) > 0


def member(name, value) -> JsonMember:
    """`JsonMember(name, value)`.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    member = JsonUtil.member("k", JsonUtil.jint(1))
    print(f"{JsonUtil.member_name(member)} {JsonUtil.encode(JsonUtil.member_value(member))}")
    ```
    ```output
    k 1
    ```
    """
    return JsonMember(name, value)


def obj(members) -> Json:
    """`JsonObject(members)`.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    print(f"{JsonUtil.encode(JsonUtil.obj([JsonUtil.member("a", JsonUtil.jint(1)), JsonUtil.member("b", JsonUtil.jtext("x"))]))} {JsonUtil.encode(JsonUtil.obj([]))}")
    ```
    ```output
    {"a":1,"b":"x"} {}
    ```
    """
    return JsonObject(members)


def jtext(text) -> Json:
    """`JsonString(text)`.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    text = JsonUtil.jtext("hi")
    print(f"{text} {JsonUtil.encode(text)}")
    ```
    ```output
    JsonString("hi") "hi"
    ```
    """
    return JsonString(text)


def jint(i) -> Json:
    """`JsonInt(i)`.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    n = JsonUtil.jint(3)
    print(f"{n} {JsonUtil.encode(n)}")
    ```
    ```output
    JsonInt(3) 3
    ```
    """
    return JsonInt(i)


def encode(value) -> str:
    """Compact JSON text of a value; an unencodable value spells `null`.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    nested = JsonUtil.obj([JsonUtil.member("a", JsonUtil.jint(1)), JsonUtil.member("b", JsonArray([JsonUtil.jint(2)]))])
    print(f"{JsonUtil.encode(nested)} {JsonUtil.encode(JsonString("x"))} {JsonUtil.encode(JsonNull())}")
    ```
    ```output
    {"a":1,"b":[2]} "x" null
    ```
    """
    return unwrap_or(jsonEncode(value), "null")


def decode(text) -> Result[Json, str]:
    """The value JSON text spells.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    parsed = JsonUtil.rewrap(JsonUtil.decode('{"a":[1]}'), JsonUtil.encode)
    print(f"{parsed}|{JsonUtil.decode('{bad')}")
    ```
    ```output
    Success({"a":[1]})|Failure(jsonDecode: byte 1: expected a string)
    ```
    """
    match jsonDecode(text):
        case Success(value=value):
            return Success(value=value)
        case Failure(error=message):
            return Failure(error=message)


def member_name(m) -> str:
    """The name of an object member.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    print(f"{JsonUtil.member_name(JsonUtil.member("k", JsonUtil.jint(1)))} {JsonUtil.member_name(JsonMember("n", JsonNull()))}")
    ```
    ```output
    k n
    ```
    """
    match m:
        case JsonMember(name, _value):
            return name


def member_value(m) -> Json:
    """The value of an object member.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    print(f"{JsonUtil.encode(JsonUtil.member_value(JsonMember("k", JsonUtil.jint(1))))} {JsonUtil.member_value(JsonMember("z", JsonNull()))}")
    ```
    ```output
    1 JsonNull
    ```
    """
    match m:
        case JsonMember(_name, value):
            return value


def to_map(value) -> dict[str, Json]:
    """A JSON object as a map (a repeated name keeps its last value).

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    value = JsonUtil.obj([JsonUtil.member("a", JsonUtil.jint(1)), JsonUtil.member("b", JsonUtil.jint(2)), JsonUtil.member("a", JsonUtil.jint(3))])
    as_map = JsonUtil.to_map(value)
    print(f"{toString(listSort(mapKeys(as_map)))} {mapGet(as_map, "a")}")
    ```
    ```output
    ["a", "b"] Success(JsonInt(3))
    ```
    """
    empty: dict[str, Json] = {}
    return foldList(members_of(value), empty, lambda acc, m: mapSet(acc, member_name(m), member_value(m)))


def of_map(values) -> Json:
    """A map as a JSON object, one member per entry in the map's iteration order.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil

    print(f"{JsonUtil.encode(JsonUtil.of_map({"b": JsonUtil.jint(2), "a": JsonUtil.jint(1)}))} {JsonUtil.encode(JsonUtil.of_map({}))}")
    ```
    ```output
    {"b":2,"a":1} {}
    ```
    """
    return JsonObject(mapList(mapKeys(values), lambda key: JsonMember(key, unwrap_or(mapGet(values, key), JsonNull()))))
