# osprey: flavor=python
"""[VERIFY-EMBEDDING-AST] Prints the Rust JSON encoder of every type a
typeDiagram schema declares: one `ToJson` impl per type, so the exported
canonical AST gains a node the moment the schema does. A struct is an object
of its fields; a union variant is an object whose `kind` is the variant name,
so a variant's own field named `kind` is written `variant_kind`: no object
repeats a member name.
Run: make models (osprey scripts/make/rust-model-json.py --run -- <schema.td>)
"""

INDENT = "            "


class State:
    out: list[str]
    scope: str
    name: str
    variant: str
    fields: list[str]
    skip: bool


def name_of(line):
    """The field or slot name of `name: Type`; a trailing `_` is dropped."""
    name = unwrap_or(listGet(unwrap_or(split(line, ": "), []), 0), "")
    return unwrap_or(replace(f"{name}:", "_:", ""), name) if endsWith(name, "_") else name


def declared(t, keyword):
    return unwrap_or(replace(unwrap_or(replace(t, f"{keyword} ", ""), t), " {", ""), t)


def pairs(fields, prefix):
    return join(mapList(fields, lambda f: f'("{f}", {prefix}{f})'), ", ")


def slot(name):
    """The binding of tuple slot `_0`: `a0`, since `_0` reads as unused."""
    return unwrap_or(replace(name, "_", "a"), name)


def struct_impl(name, fields):
    return [
        f"impl ToJson for crate::{name} {{",
        "    fn to_json(&self, out: &mut String) {",
        f"        object(out, None, &[{pairs(fields, '&self.')}]);",
        "    }",
        "}",
        "",
    ]


def enum_head(name):
    return [
        "// One arm per line: the match stays as long as the union has variants.",
        "#[rustfmt::skip]",
        f"impl ToJson for crate::{name} {{",
        "    fn to_json(&self, out: &mut String) {",
        "        match self {",
    ]


def tagged(field):
    """The member name of a variant's field: `kind` is the tag's own name."""
    return "variant_kind" if field == "kind" else field


def named_arm(variant, fields):
    members = join(mapList(fields, lambda f: f'("{tagged(f)}", {f})'), ", ")
    return f'{INDENT}Self::{variant} {{ {join(fields, ", ")} }} => object(out, Some("{variant}"), &[{members}]),'


def unit_arm(variant):
    return f'{INDENT}Self::{variant} => object(out, Some("{variant}"), &[]),'


def positional_arm(line):
    """`Name { _0: A, _1: B }` is the tuple variant `Name(a0, a1)`."""
    halves = unwrap_or(split(line, " { "), [])
    variant = unwrap_or(listGet(halves, 0), "")
    inner = unwrap_or(replace(unwrap_or(listGet(halves, 1), ""), " }", ""), "")
    slots = mapList(unwrap_or(split(inner, ", "), []), name_of)
    bound = join(mapList(slots, lambda s: f'("{s}", {slot(s)})'), ", ")
    return f'{INDENT}Self::{variant}({join(mapList(slots, slot), ", ")}) => object(out, Some("{variant}"), &[{bound}]),'


def at(state, lines, scope):
    return State(out=listConcat(state.out, lines), scope=scope, name=state.name, variant=state.variant, fields=state.fields, skip=False)


def open_type(state, t, keyword, scope, lines):
    return State(out=listConcat(state.out, lines), scope=scope, name=declared(t, keyword), variant="", fields=[], skip=False)


def with_field(state, t):
    return State(out=state.out, scope=state.scope, name=state.name, variant=state.variant, fields=listAppend(state.fields, name_of(t)), skip=False)


def open_variant(state, t):
    variant = unwrap_or(replace(t, " {", ""), t)
    return State(out=state.out, scope="variant", name=state.name, variant=variant, fields=[], skip=False)


def close(state):
    if state.scope == "struct":
        return at(state, struct_impl(state.name, state.fields), "top")
    elif state.scope == "variant":
        return at(state, [named_arm(state.variant, state.fields)], "enum")
    else:
        return at(state, ["        }", "    }", "}", ""], "top")


def member(state, t):
    if state.scope == "struct" or state.scope == "variant":
        return with_field(state, t)
    elif endsWith(t, "{"):
        return open_variant(state, t)
    elif contains(t, "{"):
        return at(state, [positional_arm(t)], "enum")
    else:
        return at(state, [unit_arm(t)], "enum")


def body(state, t):
    if t == "" or startsWith(t, "#"):
        return state
    elif startsWith(t, "@skipTargets(rust)"):
        return State(out=state.out, scope=state.scope, name=state.name, variant=state.variant, fields=state.fields, skip=True)
    elif state.skip:
        return at(state, [], "top")
    elif state.scope == "top" and startsWith(t, "type "):
        return open_type(state, t, "type", "struct", [])
    elif state.scope == "top" and startsWith(t, "union "):
        return open_type(state, t, "union", "enum", enum_head(declared(t, "union")))
    elif t == "}":
        return close(state)
    else:
        return member(state, t)


def step(state, line):
    t = trim(line)
    if state.scope == "header":
        return at(state, [], "top") if t == "typeDiagram" else state
    else:
        return body(state, t)


def encoder(schema, source):
    banner = [
        f"// @generated by scripts/make/rust-model-json.py from {schema}. Do not edit: run `make models`.",
        "//! The JSON encoding of every canonical AST node ([VERIFY-EMBEDDING-AST]).",
        "",
        "use crate::to_json::{object, ToJson};",
        "",
    ]
    start = State(out=banner, scope="header", name="", variant="", fields=[], skip=False)
    return join(foldList(lines(source), start, step).out, "\n")


schema = unwrap_or(listGet(args(), 0), "")
match readFile(schema):
    case Success(value=source):
        print(encoder(schema, source))
    case Error(message=problem):
        print(f"error: cannot read {schema}: {problem}")
