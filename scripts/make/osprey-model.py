# osprey: flavor=python
"""[VERIFY-TCB-LEDGER] [TYPES-DISCIPLINE-PROTOCOL] Prints an Osprey ML module
with exported record types and strict Result-returning JSON encode/decode codecs
generated from a typeDiagram schema (.td).
Run: osprey scripts/make/osprey-model.py --run -- <schema.td> <namespace> <module>
"""

ML_KEYWORDS = [
    "module", "signature", "type", "effect", "import", "namespace", "export",
    "handle", "handler", "match", "in", "as", "state", "opaque", "mut",
    "extern", "spawn", "perform", "resume", "mask", "instance", "await",
    "yield", "send", "recv", "select", "true", "false",
]


class Field:
    json_key: str
    field_name: str
    ty: str
    optional: bool
    defaulted: bool


class RecordDef:
    name: str
    doc: str
    fields: list[Field]


class ParseState:
    scope: str
    skip: bool
    doc: str
    defaulted: bool
    current_name: str
    current_doc: str
    current_fields: list[Field]
    records: list[RecordDef]


class HelperDef:
    name: str
    deps: list[str]
    lines: list[str]


def part(text, index):
    return unwrap_or(listGet(unwrap_or(split(text, ": "), []), index), "")


def clean_key(raw):
    return unwrap_or(replace(f"{raw}:", "_:", ""), raw) if endsWith(raw, "_") else raw


def safe_field(key):
    return f"{key}_" if listContains(ML_KEYWORDS, key) else key


def inner_of(td, prefix_len):
    return drop(unwrap_or(substring(td, 0, satSub(length(td), 1)), ""), prefix_len)


def map_parts(td):
    return unwrap_or(split(inner_of(td, 4), ", "), [])


def scalar_osprey_type(td):
    match td:
        case "Int" | "U32" | "U64" | "Usize":
            return "int"
        case "Float":
            return "float"
        case "Bool":
            return "bool"
        case "String" | "Json":
            return "string"
        case _:
            return td


def osprey_type(td):
    if startsWith(td, "Option<") and endsWith(td, ">"):
        return f"Option<{osprey_type(inner_of(td, 7))}>"
    elif startsWith(td, "List<") and endsWith(td, ">"):
        return f"List<{osprey_type(inner_of(td, 5))}>"
    elif startsWith(td, "Map<") and endsWith(td, ">"):
        halves = map_parts(td)
        k = osprey_type(unwrap_or(listGet(halves, 0), "String"))
        v = osprey_type(unwrap_or(listGet(halves, 1), "String"))
        return f"Map<{k}, {v}>"
    else:
        return scalar_osprey_type(td)


def parse_struct_line(st, t):
    if t == "}":
        rec = RecordDef(name=st.current_name, doc=st.current_doc, fields=st.current_fields)
        return ParseState(scope="top", skip=False, doc="", defaulted=False, current_name="", current_doc="", current_fields=[], records=listAppend(st.records, rec))
    else:
        key = clean_key(part(t, 0))
        fty = part(t, 1)
        is_opt = startsWith(fty, "Option<") and endsWith(fty, ">")
        fld = Field(json_key=key, field_name=safe_field(key), ty=fty, optional=is_opt, defaulted=st.defaulted)
        return ParseState(scope="struct", skip=False, doc="", defaulted=False, current_name=st.current_name, current_doc=st.current_doc, current_fields=listAppend(st.current_fields, fld), records=st.records)


def parse_body_line(st, t):
    if t == "":
        return ParseState(scope=st.scope, skip=False, doc="", defaulted=False, current_name=st.current_name, current_doc=st.current_doc, current_fields=st.current_fields, records=st.records)
    elif startsWith(t, "#: attr serde(default)"):
        return ParseState(scope=st.scope, skip=st.skip, doc=st.doc, defaulted=True, current_name=st.current_name, current_doc=st.current_doc, current_fields=st.current_fields, records=st.records)
    elif startsWith(t, "#:"):
        return st
    elif startsWith(t, "#"):
        note = trim(drop(t, 1))
        combined = note if st.doc == "" else f"{st.doc} {note}"
        return ParseState(scope=st.scope, skip=st.skip, doc=combined, defaulted=st.defaulted, current_name=st.current_name, current_doc=st.current_doc, current_fields=st.current_fields, records=st.records)
    elif startsWith(t, "@skipTargets"):
        return ParseState(scope=st.scope, skip=True, doc="", defaulted=False, current_name=st.current_name, current_doc=st.current_doc, current_fields=st.current_fields, records=st.records)
    elif st.skip or startsWith(t, "alias "):
        return ParseState(scope=st.scope, skip=False, doc="", defaulted=False, current_name=st.current_name, current_doc=st.current_doc, current_fields=st.current_fields, records=st.records)
    elif st.scope == "top" and startsWith(t, "type "):
        name = trim(unwrap_or(replace(unwrap_or(replace(t, "type ", ""), t), "{", ""), t))
        return ParseState(scope="struct", skip=False, doc="", defaulted=False, current_name=name, current_doc=st.doc, current_fields=[], records=st.records)
    elif st.scope == "struct":
        return parse_struct_line(st, t)
    else:
        return st


def parse_line(st, raw):
    t = trim(raw)
    if st.scope == "header":
        if t == "typeDiagram":
            return ParseState(scope="top", skip=False, doc="", defaulted=False, current_name="", current_doc="", current_fields=[], records=st.records)
        else:
            return st
    else:
        return parse_body_line(st, t)


def scalar_encode_expr(td, expr):
    match td:
        case "Int" | "U32" | "U64" | "Usize":
            return f"JsonInt {expr}"
        case "Float":
            return f"JsonFloat {expr}"
        case "Bool":
            return f"JsonBool {expr}"
        case "String":
            return f"JsonString {expr}"
        case "Json":
            return f"encodeRaw {expr}"
        case _:
            return f"toJson{td} {expr}"


def encode_expr(td, expr):
    if startsWith(td, "Option<") and endsWith(td, ">"):
        inner = inner_of(td, 7)
        return f"encodeOpt ({expr}, \\v => {encode_expr(inner, 'v')})"
    elif startsWith(td, "List<") and endsWith(td, ">"):
        inner = inner_of(td, 5)
        return f"JsonArray (mapList ({expr}, \\v => {encode_expr(inner, 'v')}))"
    elif startsWith(td, "Map<") and endsWith(td, ">"):
        v = unwrap_or(listGet(map_parts(td), 1), "String")
        return f"encodeMap ({expr}, \\v => {encode_expr(v, 'v')})"
    else:
        return scalar_encode_expr(td, expr)


def scalar_decode_fn(td):
    match td:
        case "Int" | "U32" | "U64" | "Usize":
            return "decInt"
        case "Float":
            return "decFloat"
        case "Bool":
            return "decBool"
        case "String":
            return "decString"
        case "Json":
            return "decRaw"
        case _:
            return f"fromJson{td}"


def decode_fn(td):
    if startsWith(td, "List<") and endsWith(td, ">"):
        inner = inner_of(td, 5)
        return f"\\j => decList (j, {decode_fn(inner)})"
    elif startsWith(td, "Map<") and endsWith(td, ">"):
        v = unwrap_or(listGet(map_parts(td), 1), "String")
        return f"\\j => decMap (j, {decode_fn(v)})"
    else:
        return scalar_decode_fn(td)


def scalar_default_expr(td):
    match td:
        case "Int" | "U32" | "U64" | "Usize":
            return "0"
        case "Float":
            return "0.0"
        case "Bool":
            return "false"
        case _:
            return "\"\""


def default_expr(td):
    if startsWith(td, "List<"):
        return "[]"
    elif startsWith(td, "Map<"):
        return "[=>]"
    else:
        return scalar_default_expr(td)


def key_ref(key, shared):
    return f"key_{safe_field(key)}" if listContains(shared, key) else f"\"{key}\""


def field_decode_expr(f, shared):
    k = key_ref(f.json_key, shared)
    if f.optional:
        inner = inner_of(f.ty, 7)
        return f"optField (doc, {k}, {decode_fn(inner)})"
    elif f.defaulted:
        return f"defField (doc, {k}, {decode_fn(f.ty)}, {default_expr(f.ty)})"
    else:
        return f"reqField (doc, {k}, {decode_fn(f.ty)})"


def emit_chain(rec, idx, indent, shared):
    if idx >= listLength(rec.fields):
        assigns = mapList(rec.fields, lambda f: f"{f.field_name} = f_{f.field_name}")
        return [f"{indent}Success(value = {rec.name}({join(assigns, ', ')}))"]
    else:
        f = unwrap_or(listGet(rec.fields, idx), Field(json_key="", field_name="", ty="", optional=False, defaulted=False))
        head = [
            f"{indent}match {field_decode_expr(f, shared)}",
            f"{indent}    Error message => Error(message = message)",
            f"{indent}    Success f_{f.field_name} =>",
        ]
        return listConcat(head, emit_chain(rec, satAdd(idx, 1), f"{indent}        ", shared))


ERR_PASS = "        Error message => Error(message = message)"


def emit_record(rec, shared):
    doc_line = f"    (** {rec.doc} *)" if rec.doc != "" else f"    (** `{rec.name}` record. *)"
    field_lines = mapList(rec.fields, lambda f: f"        {f.field_name} : {osprey_type(f.ty)}")
    enc_members = mapList(rec.fields, lambda f: f"JsonMember({key_ref(f.json_key, shared)}, {encode_expr(f.ty, f'value.{f.field_name}')})")
    enc_body = f"    export toJson{rec.name} value = JsonObject [{join(enc_members, ', ')}]"
    dec_lines = listConcat([f"    (** Decode `{rec.name}` from `Json`. *)", f"    export fromJson{rec.name} doc ="], emit_chain(rec, 0, "        ", shared))
    enc_str = [
        f"    (** Encode `{rec.name}` to compact JSON text. *)",
        f"    export encode{rec.name} value = jsonEncode (toJson{rec.name} value)",
        "",
        f"    (** Decode `{rec.name}` from JSON text. *)",
        f"    export decode{rec.name} text = match jsonDecode text",
        f"        Success doc => fromJson{rec.name} doc",
        ERR_PASS,
    ]
    return listConcat(
        [doc_line, f"    export type {rec.name} ="],
        listConcat(field_lines, listConcat(["", f"    (** Encode `{rec.name}` to `Json`. *)", enc_body, ""], listConcat(dec_lines, listConcat([""], enc_str)))),
    )


HELPER_DEFS = [
    HelperDef(name="encodeOpt", deps=[], lines=[
        "    encodeOpt (opt, enc) = match opt",
        "        Some v => enc v",
        "        None => JsonNull",
    ]),
    HelperDef(name="encodeRaw", deps=[], lines=[
        "    encodeRaw raw = jsonDecode raw ?: JsonNull",
    ]),
    HelperDef(name="encodeMapEntry", deps=[], lines=[
        "    encodeMapEntry (entries, enc, acc, key) = match mapGet (entries, key)",
        "        Success v => listAppend (acc, JsonMember(key, enc v))",
        "        Error _ => acc",
    ]),
    HelperDef(name="encodeMap", deps=["encodeMapEntry"], lines=[
        "    encodeMap (entries, enc) = JsonObject (foldList (mapKeys entries, [], \\(acc, k) => encodeMapEntry (entries, enc, acc, k)))",
    ]),
    HelperDef(name="decInt", deps=[], lines=[
        "    decInt j = jsonInt j",
    ]),
    HelperDef(name="decFloat", deps=[], lines=[
        "    decFloat j = match jsonFloat j",
        "        Success v => Success(value = v)",
        "        Error _ => match jsonInt j",
        "            Success n => Success(value = toFloat n)",
        "            Error message => Error(message = message)",
    ]),
    HelperDef(name="decBool", deps=[], lines=[
        "    decBool j = jsonBool j",
    ]),
    HelperDef(name="decString", deps=[], lines=[
        "    decString j = jsonText j",
    ]),
    HelperDef(name="decRaw", deps=[], lines=[
        "    decRaw j = jsonEncode j",
    ]),
    HelperDef(name="stepList", deps=[], lines=[
        "    stepList (itemDec, acc, item) = match acc",
        ERR_PASS,
        "        Success xs => match itemDec item",
        "            Error message => Error(message = message)",
        "            Success v => Success(value = listAppend (xs, v))",
    ]),
    HelperDef(name="decList", deps=["stepList"], lines=[
        "    decList (j, itemDec) = match j",
        "        JsonArray items => foldList (items, Success(value = []), \\(acc, item) => stepList (itemDec, acc, item))",
        "        _ => Error(message = \"expected JSON array\")",
    ]),
    HelperDef(name="stepMap", deps=[], lines=[
        "    stepMap (valDec, acc, m) = match acc",
        ERR_PASS,
        "        Success mp => match m",
        "            JsonMember k v => match valDec v",
        "                Error message => Error(message = message)",
        "                Success decoded => Success(value = mapSet (mp, k, decoded))",
    ]),
    HelperDef(name="decMap", deps=["stepMap"], lines=[
        "    decMap (j, valDec) = match j",
        "        JsonObject members => foldList (members, Success(value = [=>]), \\(acc, m) => stepMap (valDec, acc, m))",
        "        _ => Error(message = \"expected JSON object\")",
    ]),
    HelperDef(name="reqField", deps=[], lines=[
        "    reqField (doc, key, dec) = match jsonField (doc, key)",
        "        Error _ => Error(message = \"missing field `\" + key + \"`\")",
        "        Success j => match dec j",
        "            Success v => Success(value = v)",
        "            Error message => Error(message = \"field `\" + key + \"`: \" + message)",
    ]),
    HelperDef(name="optField", deps=[], lines=[
        "    optField (doc, key, dec) = match jsonField (doc, key)",
        "        Error _ => Success(value = None)",
        "        Success j => match j",
        "            JsonNull => Success(value = None)",
        "            _ => match dec j",
        "                Success v => Success(value = Some(value = v))",
        "                Error message => Error(message = \"field `\" + key + \"`: \" + message)",
    ]),
    HelperDef(name="defField", deps=[], lines=[
        "    defField (doc, key, dec, fallback) = match jsonField (doc, key)",
        "        Error _ => Success(value = fallback)",
        "        Success j => match j",
        "            JsonNull => Success(value = fallback)",
        "            _ => match dec j",
        "                Success v => Success(value = v)",
        "                Error message => Error(message = \"field `\" + key + \"`: \" + message)",
    ]),
]


def needed_helpers(body_text):
    direct = mapList(filterList(HELPER_DEFS, lambda h: contains(body_text, h.name)), lambda h: h.name)
    with_deps = foldList(HELPER_DEFS, direct, lambda acc, h: listConcat(acc, h.deps) if listContains(direct, h.name) else acc)
    selected = filterList(HELPER_DEFS, lambda h: listContains(with_deps, h.name))
    return foldList(selected, [], lambda acc, h: listConcat(acc, listConcat(h.lines, [""])))


def shared_keys(records):
    all_keys = foldList(records, [], lambda acc, r: listConcat(acc, mapList(r.fields, lambda f: f.json_key)))
    return foldList(all_keys, [], lambda acc, k: listAppend(acc, k) if not listContains(acc, k) and listLength(filterList(all_keys, lambda x: x == k)) >= 2 else acc)


def key_const_lines(shared):
    return [] if listLength(shared) == 0 else listConcat(mapList(shared, lambda k: f"    key_{safe_field(k)} = \"{k}\""), [""])


def render(schema, ns, mod, source):
    start = ParseState(scope="header", skip=False, doc="", defaulted=False, current_name="", current_doc="", current_fields=[], records=[])
    parsed = foldList(lines(source), start, parse_line)
    shared = shared_keys(parsed.records)
    rec_blocks = foldList(parsed.records, [], lambda acc, r: listConcat(acc, listConcat(emit_record(r, shared), [""])))
    body_text = join(rec_blocks, "\n")
    helper_lines = listConcat(key_const_lines(shared), needed_helpers(body_text))
    header = [
        f"// @generated by scripts/make/osprey-model.py from {schema}. Do not edit: run `make models`.",
        f"namespace {ns}",
        "",
        f"(** Generated types and JSON codecs from `{schema}`. *)",
        f"module {mod}",
    ]
    all_lines = listConcat(header, listConcat(helper_lines, rec_blocks))
    return trim(join(all_lines, "\n"))


schema = unwrap_or(listGet(args(), 0), "")
ns = unwrap_or(listGet(args(), 1), "model")
mod = unwrap_or(listGet(args(), 2), "Model")
match readFile(schema):
    case Success(value=source):
        print(render(schema, ns, mod, source))
    case Error(message=problem):
        print(f"error: cannot read {schema}: {problem}")
