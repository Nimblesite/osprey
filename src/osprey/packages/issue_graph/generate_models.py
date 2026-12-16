# osprey: flavor=python
"""Generates src/models.py from models.td [ISSUE-GRAPH-DATA].

typeDiagram writes CPython dataclasses; an Osprey Python-flavor record is the
same class without the decorator, imports or field defaults. typeDiagram drops
comments, so the `# ...` line above each `type` becomes its docstring here.
Run with `make -C src/osprey/packages/issue_graph models`.
"""

HEADER = "# osprey: flavor=python\n# osprey: namespace=issue_graph\n# osprey: module=Models\n\"\"\"Records generated from models.td by generate_models.py. Do not edit.\"\"\"\n"
NEWLINE = "\n"
DEFAULT = " = field(default_factory=list)"
PENDING = "#pending"


def kept(line):
    return not (startsWith(line, "from ") or startsWith(line, "@dataclass"))


def record_line(line):
    return unwrap_or(replace(line, DEFAULT, ""), line)


def after(line, prefix):
    return drop(line, len(prefix))


def type_name(line):
    return trim(unwrap_or(listGet(unwrap_or(split(after(line, "type "), " "), []), 0), ""))


def doc_step(docs, line):
    """Remembers a `# ...` comment and files it under the `type` that follows."""
    pending = unwrap_or(mapGet(docs, PENDING), "")
    return (mapSet(docs, PENDING, trim(after(line, "#"))) if startsWith(line, "#")
            else mapSet(mapSet(docs, type_name(line), pending), PENDING, "") if startsWith(line, "type ")
            else docs)


def class_name(line):
    return unwrap_or(replace(after(line, "class "), ":", ""), line)


def documented(docs, line):
    doc = unwrap_or(mapGet(docs, class_name(line)), "")
    return f"{line}\n    \"\"\"{doc}\"\"\"" if startsWith(line, "class ") and doc != "" else line


def exports(records):
    names = mapList(filterList(records, lambda line: startsWith(line, "class ")), lambda line: f"\"{class_name(line)}\"")
    return f"__all__ = [{join(names, ', ')}]\n"


def module(text, td):
    docs = foldList(lines(td), {}, doc_step)
    records = mapList(filterList(lines(text), kept), record_line)
    return f"{HEADER}\n{exports(records)}{join(mapList(records, lambda line: documented(docs, line)), NEWLINE)}\n"


def generated(handle):
    return andThen(readFile("models.td"), lambda td: andThen(runStdout(handle), lambda text: writeFile("src/models.py", module(text, td))))


def main():
    match runArgv("typediagram", ["--to", "python", "models.td"], ""):
        case Success(value=handle):
            written = generated(handle)
            freed = runFree(handle)
            print(f"models: {written} {freed}")
        case Error(message=e):
            print(f"models: typediagram did not run: {e}")
