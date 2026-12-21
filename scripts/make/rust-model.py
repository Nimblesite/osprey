# osprey: flavor=python
"""[TARGET-STAGES-MODELS] Prints the Rust model a typeDiagram schema declares,
generated line by line. The conventions it reads are listed at the top of
src/toolchain/schemas/ast.td.
Run: make models (osprey scripts/make/rust-model.py --run -- <schema.td>)
"""

BASE_DERIVES = "Debug, Clone, PartialEq"
FIELD = "    "
NESTED = "        "


class State:
    out: list[str]
    scope: str
    derives: str
    visibility: str
    skip: bool
    attrs: list[str]


class Tokens:
    out: list[str]
    pair: bool


def word(token):
    match token:
        case "Int":
            return "i64"
        case "Float":
            return "f64"
        case "Bool":
            return "bool"
        case "U32":
            return "u32"
        case "U64":
            return "u64"
        case "Usize":
            return "usize"
        case "Map":
            return "std::collections::BTreeMap"
        case "Json":
            return "super::tree::Tree"
        case "List":
            return "Vec"
        case _:
            return token


def token(acc, t):
    """`Pair<A, B>` is the tuple `(A, B)`: its brackets become parentheses."""
    if t == "Pair":
        return Tokens(out=acc.out, pair=True)
    elif acc.pair and t == "<":
        return Tokens(out=listAppend(acc.out, "("), pair=True)
    elif acc.pair and t == ">":
        return Tokens(out=listAppend(acc.out, ")"), pair=False)
    else:
        return Tokens(out=listAppend(acc.out, word(t)), pair=acc.pair)


def spaced(text, mark):
    return unwrap_or(replace(text, mark, f" {mark} "), text)


def rust_type(written):
    marked = spaced(spaced(spaced(written, "<"), ">"), ",")
    tokens = filterList(unwrap_or(split(marked, " "), []), lambda t: t != "")
    joined = join(foldList(tokens, Tokens(out=[], pair=False), token).out, "")
    return unwrap_or(replace(joined, ",", ", "), joined)


def part(text, index):
    return unwrap_or(listGet(unwrap_or(split(text, ": "), []), index), "")


def field(indent, visibility, line):
    name = part(line, 0)
    plain = unwrap_or(replace(f"{name}:", "_:", ""), name) if endsWith(name, "_") else name
    return f"{indent}{visibility}{plain}: {rust_type(part(line, 1))},"


def positional(line):
    """`Name { _0: A, _1: B }` is the tuple variant `Name(A, B)`."""
    halves = unwrap_or(split(line, " { "), [])
    name = unwrap_or(listGet(halves, 0), "")
    inner = unwrap_or(replace(unwrap_or(listGet(halves, 1), ""), " }", ""), "")
    slots = mapList(unwrap_or(split(inner, ", _"), []), lambda slot: rust_type(part(slot, 1)))
    return f"{FIELD}{name}({join(slots, ', ')}),"


def emit(state, lines, scope):
    return State(out=listConcat(state.out, lines), scope=scope, derives="", visibility="pub ", skip=False, attrs=[])


def keep(state, lines):
    return State(out=listConcat(state.out, lines), scope=state.scope, derives=state.derives, visibility=state.visibility, skip=state.skip, attrs=state.attrs)


def indent(state):
    return NESTED if state.scope == "variant" else (FIELD if state.scope == "struct" or state.scope == "enum" else "")


def declaration(state, keyword, t, scope):
    name = unwrap_or(replace(unwrap_or(replace(t, f"{keyword} ", ""), t), " {", ""), t)
    rust = "struct" if scope == "struct" else "enum"
    derive = [f"#[derive({BASE_DERIVES}{state.derives})]"]
    return emit(state, listConcat(listConcat(derive, state.attrs), [f"pub {rust} {name} {{"]), scope)


def directive(state, t):
    if startsWith(t, "#: derive "):
        extra = unwrap_or(replace(drop(t, 10), " ", ", "), "")
        return State(out=state.out, scope=state.scope, derives=f", {extra}", visibility=state.visibility, skip=False, attrs=state.attrs)
    elif startsWith(t, "#: attr ") and state.scope == "top":
        attrs = listAppend(state.attrs, f"#[{drop(t, 8)}]")
        return State(out=state.out, scope=state.scope, derives=state.derives, visibility=state.visibility, skip=False, attrs=attrs)
    elif startsWith(t, "#: attr "):
        return keep(state, [f"{indent(state)}#[{drop(t, 8)}]"])
    elif t == "#: crate":
        return State(out=state.out, scope=state.scope, derives=state.derives, visibility="pub(crate) ", skip=False, attrs=state.attrs)
    else:
        return keep(state, [f"{indent(state)}#[default]"])


def close(state):
    if state.scope == "variant":
        return emit(state, [f"{FIELD}}},"], "enum")
    else:
        return emit(state, ["}"], "top")


def member(state, t):
    if state.scope == "struct":
        return emit(state, [field(FIELD, state.visibility, t)], "struct")
    elif state.scope == "variant":
        return emit(state, [field(NESTED, "", t)], "variant")
    elif endsWith(t, "{"):
        return emit(state, [f"{FIELD}{t}"], "variant")
    elif contains(t, "{"):
        return emit(state, [positional(t)], "enum")
    else:
        return emit(state, [f"{FIELD}{t},"], "enum")


def header(state, t):
    if t == "typeDiagram":
        return emit(state, [], "top")
    else:
        return keep(state, [f"//!{drop(t, 1)}"])


def body(state, t):
    if t == "":
        return keep(state, [""])
    elif startsWith(t, "#:"):
        return directive(state, t)
    elif startsWith(t, "#"):
        return keep(state, [f"{indent(state)}///{drop(t, 1)}"])
    elif startsWith(t, "@skipTargets(rust)"):
        return State(out=state.out, scope=state.scope, derives="", visibility="pub ", skip=True, attrs=[])
    elif state.skip:
        return emit(state, [], "top")
    elif state.scope == "top" and startsWith(t, "type "):
        return declaration(state, "type", t, "struct")
    elif state.scope == "top" and startsWith(t, "union "):
        return declaration(state, "union", t, "enum")
    elif t == "}":
        return close(state)
    else:
        return member(state, t)


def step(state, line):
    t = trim(line)
    return header(state, t) if state.scope == "header" else body(state, t)


def model(schema, source):
    banner = f"// @generated by scripts/make/rust-model.py from {schema}. Do not edit: run `make models`."
    start = State(out=[banner], scope="header", derives="", visibility="pub ", skip=False, attrs=[])
    return join(foldList(lines(source), start, step).out, "\n")


schema = unwrap_or(listGet(args(), 0), "")
match readFile(schema):
    case Success(value=source):
        print(model(schema, source))
    case Error(message=problem):
        print(f"error: cannot read {schema}: {problem}")
