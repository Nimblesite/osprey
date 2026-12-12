# osprey: flavor=python
# osprey: namespace=jinja2
# osprey: module=Filters
"""Filters, tests and methods of the chat-template subset, over `Value`.

`apply_filter` answers `x | name(args)`, `apply_test` answers `x is name(args)`
(and `selectattr`/`rejectattr`/`map`/`select`/`reject` internals), and
`call_method` answers `x.name(args)`. Names and semantics follow Jinja 3.1.6;
`tojson` follows transformers' override (json.dumps with ensure_ascii=False).
"""

from jinja2.Value import halt, map_indexed
from jinja2 import Value as V

__all__ = ["apply_filter", "apply_test", "call_method"]


def arg(args, i):
    """Argument `i`, or `none` when absent."""
    return unwrap_or(listGet(args, i), V.none())


def drop(xs, n):
    """`xs[n:]`."""
    return V.slice_list(xs, V.Slice(start=n, stop=len(xs), step=1, has_start=True, has_stop=True, has_step=True))


def kw_at(kwargs, i):
    """Keyword argument `i`, or a nameless `none` pair when absent."""
    return unwrap_or(listGet(kwargs, i), V.KwVal(name="", value=V.none()))


def has_kw(kwargs, name):
    """Whether `kwargs` holds `name`."""
    return fold(range(len(kwargs)), False, lambda acc, i: acc or kw_at(kwargs, i).name == name)


def kw_get(kwargs, name):
    """The value of keyword `name`, or `none` when absent."""
    return fold(range(len(kwargs)), V.none(), lambda acc, i: kw_at(kwargs, i).value if kw_at(kwargs, i).name == name else acc)


def string_map(v, op):
    """A string filter: `op` applied to the text, any other value unchanged."""
    if v.kind == "string":
        return V.text(op(v.sval))
    else:
        return v


def trim_text(s):
    """`s` without its surrounding ASCII whitespace."""
    return trim(s)


def upper_text(s):
    """`s` in ASCII uppercase."""
    return toUpperCase(s)


def lower_text(s):
    """`s` in ASCII lowercase."""
    return toLowerCase(s)


def f_trim(v):
    """`|trim`: strip ASCII whitespace; undefined stays undefined (renders empty)."""
    return string_map(v, trim_text)


def f_upper(v):
    """`|upper`: ASCII uppercase."""
    return string_map(v, upper_text)


def f_lower(v):
    """`|lower`: ASCII lowercase."""
    return string_map(v, lower_text)


def f_capitalize(v):
    """`|capitalize`: ASCII capitalize."""
    return string_map(v, V.capitalize)


def f_length(v):
    """`|length`: codepoints for strings, elements for lists/dicts, 0 for undefined."""
    match v.kind:
        case "string":
            return V.int_(V.str_len(v.sval))
        case "list":
            return V.int_(len(v.elems))
        case "dict":
            return V.int_(len(v.keys))
        case _:
            return V.int_(0)


def f_tojson(v, kwargs):
    """`|tojson`: transformers' json.dumps override."""
    indent = kw_get(kwargs, "indent")
    n = 0 if indent.kind == V.K_NONE else indent.ival
    return V.text(V.json_text(v, n))


def f_join(v, args):
    """`|join(sep)`: concatenate the elements' text with `sep` (default "")."""
    sep = "" if len(args) == 0 else arg(args, 0).sval
    elems = iterable_elements(v)
    return V.text(join(map_indexed(elems, lambda i: V.concat_text(unwrap_or(listGet(elems, i), V.none()))), sep))


def f_replace(v, args):
    """`|replace(old, new)`: replace every occurrence."""
    if v.kind == V.K_STRING:
        return V.text(unwrap_or(replace(v.sval, arg(args, 0).sval, arg(args, 1).sval), v.sval))
    else:
        return v


def param(args, kwargs, i, name, fallback):
    """Parameter `name` at position `i`: its keyword, else its positional
    argument, else `fallback`, as Jinja2 binds a filter's signature."""
    if has_kw(kwargs, name):
        return kw_get(kwargs, name)
    else:
        return arg(args, i) if len(args) > i else fallback


def f_default(v, args, kwargs):
    """`|default(default_value='', boolean=false)`: the default when the value is
    undefined (or falsy when `boolean`), else the value itself."""
    d = param(args, kwargs, 0, "default_value", V.text(""))
    boolean = V.truthy(param(args, kwargs, 1, "boolean", V.bool_(False)))
    if boolean:
        return d if not V.truthy(v) else v
    else:
        return d if v.kind == V.K_UNDEFINED else v


def edge_element(v, elems, i, none_text, empty_text):
    """Element `i` of a sequence filter's elements, which must be non-empty and not `none`."""
    if v.kind == V.K_NONE:
        return halt(none_text)
    elif len(elems) == 0:
        return V.undefined(empty_text)
    else:
        return unwrap_or(listGet(elems, i), V.none())


def f_first(v):
    """`|first`: the first element or character; undefined when empty."""
    return edge_element(v, iterable_elements(v), 0, "'NoneType' object is not iterable", "No first item, sequence was empty.")


def f_last(v):
    """`|last`: the last element or character; undefined when empty."""
    elems = iterable_elements(v)
    return edge_element(v, elems, len(elems) - 1, "'NoneType' object is not reversible", "No last item, sequence was empty.")


def f_list(v):
    """`|list`: a string's characters, a dict's keys, else the elements."""
    return V.list_(iterable_elements(v))


def f_string(v):
    """`|string`: soft_str — the text form of the value."""
    return V.text(V.concat_text(v))


def f_items(v):
    """`|items`: a dict's (key, value) pairs. Undefined yields none, as Jinja's
    `do_items` does; anything that is not a mapping is the same TypeError."""
    if v.kind == V.K_UNDEFINED:
        return V.list_([])
    elif v.kind == "dict":
        return V.list_(pairs_of(v))
    else:
        return halt("Can only get item pairs from a mapping.")


def iterable_elements(v):
    """The values `for`/`map`/`join`/`list`/`first`/`last` iterate: list elements,
    typed dict keys, string characters, or nothing."""
    match v.kind:
        case "list":
            return v.elems
        case "dict":
            return v.keys
        case "string":
            return V.char_values(v.sval)
        case _:
            return []


def pairs_of(v):
    """A dict's `(key, value)` pair values."""
    return map_indexed(v.keys, lambda i: V.typed_pair(unwrap_or(listGet(v.keys, i), V.none()), unwrap_or(listGet(v.vals, i), V.none())))


def select_or_reject(v, args, lookup_attr, keep):
    """The shared body of select/selectattr (keep) and reject/rejectattr (not keep)."""
    elems = iterable_elements(v)
    return select_values(elems, args, lookup_attr, keep, 0, [])


def select_values(elems, args, lookup_attr, keep, i, chosen):
    """Stop on a failed predicate instead of treating it as false."""
    if i >= len(elems):
        return V.list_(chosen)
    else:
        item = arg(elems, i)
        decision = select_keep(item, args, lookup_attr)
        if V.is_error(decision):
            return decision
        else:
            selected = listAppend(chosen, item) if keep == V.truthy(decision) else chosen
            return select_values(elems, args, lookup_attr, keep, i + 1, selected)


def select_keep(item, args, lookup_attr):
    """Whether one item survives: its (attribute's) test, or its truthiness."""
    if V.is_error(item):
        return item
    elif lookup_attr:
        return select_test(V.attr_get(item, arg(args, 0).sval), args, 1)
    else:
        return select_test(item, args, 0)


def select_test(sub, args, off):
    """Apply the test named at `off` (or truthiness when absent) to `sub`."""
    if len(args) > off:
        testname = arg(args, off).sval
        return dynamic_lookup(apply_test(testname, sub, drop(args, off + 1)), "test", testname)
    else:
        return sub if V.is_error(sub) else V.bool_(V.truthy(sub))


def dynamic_lookup(result, kind, name):
    """Runtime lookup diagnostics follow Jinja's exception wording."""
    missing = "No " + kind + " named '" + name + "'"
    return halt(missing + ".") if V.is_error(result) and result.sval == missing else result


def list_result(values, i):
    """A mapped error remains an error rather than becoming a list element."""
    if i >= len(values):
        return V.list_(values)
    else:
        item = arg(values, i)
        return item if V.is_error(item) else list_result(values, i + 1)


def f_map(v, args, kwargs):
    """`|map`: `map(attribute=...)`, or `map('filter', *args)` per element."""
    elems = iterable_elements(v)
    if len(args) == 0 and has_kw(kwargs, "attribute"):
        attr = kw_get(kwargs, "attribute").sval
        default = kw_get(kwargs, "default")
        return list_result(mapList(elems, lambda item: attr_default(item, attr, default)), 0)
    else:
        name = arg(args, 0).sval
        rest = drop(args, 1)
        return list_result(mapList(elems, lambda item: dynamic_lookup(apply_filter(name, item, rest, kwargs), "filter", name)), 0)


def attr_default(item, attr, default):
    """`item.attr`, or `default` when the attribute is absent."""
    r = item if V.is_error(item) else V.attr_get(item, attr)
    if r.kind == V.K_UNDEFINED:
        return default
    else:
        return r


def apply_filter(name, value, args, kwargs):
    """Preserve evaluation errors through every subsequent filter.

    # Examples
    ```osprey
    from jinja2 import Value
    def show():
        xs = Value.list_([Value.text("a"), Value.text("b")])
        print(f"{Value.concat_text(apply_filter(\"upper\", Value.text(\"hi\"), [], []))} {Value.concat_text(apply_filter(\"length\", xs, [], []))} {Value.concat_text(apply_filter(\"join\", xs, [Value.text(\"-\")], []))} {Value.concat_text(apply_filter(\"default\", Value.undefined(\"u\"), [Value.text(\"d\")], []))} {apply_filter(\"nope\", Value.int_(1), [], []).sval} {apply_filter(\"upper\", Value.halt(\"x\"), [], []).sval}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    HI 2 a-b d No filter named 'nope' x
    ```
    """
    return value if V.is_error(value) else dispatch_filter(name, value, args, kwargs)


def dispatch_filter(name, value, args, kwargs):
    """Apply the named filter to a value that has not already failed."""
    match name:
        case "trim":
            return f_trim(value)
        case "upper":
            return f_upper(value)
        case "lower":
            return f_lower(value)
        case "capitalize":
            return f_capitalize(value)
        case "length":
            return f_length(value)
        case "count":
            return f_length(value)
        case "tojson":
            return f_tojson(value, kwargs)
        case "join":
            return f_join(value, args)
        case "replace":
            return f_replace(value, args)
        case "default":
            return f_default(value, args, kwargs)
        case "d":
            return f_default(value, args, kwargs)
        case "first":
            return f_first(value)
        case "last":
            return f_last(value)
        case "list":
            return f_list(value)
        case "string":
            return f_string(value)
        case "safe":
            return value
        case "items":
            return f_items(value)
        case "selectattr":
            return select_or_reject(value, args, True, True)
        case "rejectattr":
            return select_or_reject(value, args, True, False)
        case "select":
            return select_or_reject(value, args, False, True)
        case "reject":
            return select_or_reject(value, args, False, False)
        case "map":
            return f_map(value, args, kwargs)
        case _:
            return halt("No filter named '" + name + "'")


def apply_test(name, value, args):
    """Preserve evaluation errors rather than converting them into predicates.

    # Examples
    ```osprey
    from jinja2 import Value
    def show():
        d = Value.dict_(["k"], [Value.int_(1)])
        print(f"{apply_test(\"defined\", Value.undefined(\"u\"), []).bval} {apply_test(\"none\", Value.none(), []).bval} {apply_test(\"eq\", Value.int_(1), [Value.int_(1)]).bval} {apply_test(\"mapping\", d, []).bval} {apply_test(\"nope\", Value.int_(1), []).sval}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    false true true true No test named 'nope'
    ```
    """
    return value if V.is_error(value) else dispatch_test(name, value, args)


def dispatch_test(name, value, args):
    """Apply the named test to a value that has not already failed."""
    match name:
        case "defined":
            return V.bool_(value.kind != V.K_UNDEFINED)
        case "undefined":
            return V.bool_(value.kind == V.K_UNDEFINED)
        case "none":
            return V.bool_(value.kind == V.K_NONE)
        case "string":
            return V.bool_(value.kind == V.K_STRING)
        case "number":
            return V.bool_(V.is_number(value))
        case "integer":
            return V.bool_(value.kind == V.K_INT)
        case "float":
            return V.bool_(value.kind == V.K_FLOAT)
        case "boolean":
            return V.bool_(value.kind == V.K_BOOL)
        case "equalto":
            return V.bool_(V.equal(value, arg(args, 0)))
        case "eq":
            return V.bool_(V.equal(value, arg(args, 0)))
        case "==":
            return V.bool_(V.equal(value, arg(args, 0)))
        case "ne":
            return V.bool_(not V.equal(value, arg(args, 0)))
        case "!=":
            return V.bool_(not V.equal(value, arg(args, 0)))
        case "in":
            return V.bool_(V.contains(arg(args, 0), value))
        case "mapping":
            return V.bool_(value.kind == V.K_DICT)
        case "iterable":
            return V.bool_(value.kind == V.K_LIST or value.kind == V.K_DICT or value.kind == V.K_STRING)
        case "sequence":
            return V.bool_(value.kind == V.K_LIST or value.kind == V.K_STRING)
        case "sameas":
            return V.bool_(V.equal(value, arg(args, 0)))
        case "true":
            return V.bool_(value.kind == V.K_BOOL and value.bval)
        case "false":
            return V.bool_(value.kind == V.K_BOOL and not value.bval)
        case _:
            return halt("No test named '" + name + "'")


def call_method(obj, name, args):
    """Apply a method to a value (string and dict methods of the subset).

    # Examples
    ```osprey
    from jinja2 import Value
    def show():
        d = Value.dict_(["k"], [Value.int_(1)])
        print(f"[{Value.concat_text(call_method(Value.text(\"  a b \"), \"strip\", []))}] {Value.concat_text(call_method(Value.text(\"a,b\"), \"split\", [Value.text(\",\")]))} {Value.concat_text(call_method(d, \"get\", [Value.text(\"k\")]))} {call_method(Value.int_(1), \"upper\", []).sval}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [a b] ['a', 'b'] 1 method `upper` is not supported on this value
    ```
    """
    if obj.kind == "string":
        return str_method(obj, name, args)
    elif obj.kind == "dict":
        return dict_method(obj, name, args)
    else:
        return halt("method `" + name + "` is not supported on this value")


def str_method(obj, name, args):
    """String methods: strip, split, startswith, endswith, lower, upper, ..."""
    s = obj.sval
    match name:
        case "strip":
            return V.text(trim(s))
        case "lstrip":
            return V.text(trimStart(s))
        case "rstrip":
            return V.text(trimEnd(s))
        case "split":
            if len(args) == 0:
                return V.list_(map_indexed(V.str_split(s), lambda i: V.text(unwrap_or(listGet(V.str_split(s), i), ""))))
            else:
                return V.list_(map_indexed(V.str_split_sep(s, arg(args, 0).sval), lambda i: V.text(unwrap_or(listGet(V.str_split_sep(s, arg(args, 0).sval), i), ""))))
        case "startswith":
            return V.bool_(startsWith(s, arg(args, 0).sval))
        case "endswith":
            return V.bool_(endsWith(s, arg(args, 0).sval))
        case "lower":
            return V.text(toLowerCase(s))
        case "upper":
            return V.text(toUpperCase(s))
        case "capitalize":
            return V.text(V.capitalize(s))
        case "replace":
            return V.text(unwrap_or(replace(s, arg(args, 0).sval, arg(args, 1).sval), s))
        case _:
            return halt("method `" + name + "` is not supported on strings")


def dict_method(obj, name, args):
    """Dict methods: items, keys, values, get."""
    match name:
        case "items":
            return V.list_(pairs_of(obj))
        case "keys":
            return V.list_(obj.keys)
        case "values":
            return V.list_(obj.vals)
        case "get":
            r = V.dict_get(obj, arg(args, 0))
            if r.kind == V.K_UNDEFINED and len(args) > 1:
                return arg(args, 1)
            else:
                return r
        case _:
            return halt("method `" + name + "` is not supported on dicts")
