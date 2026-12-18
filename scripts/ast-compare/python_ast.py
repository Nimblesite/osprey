"""Emits CPython's AST as typeDiagram from the running interpreter's own `ast`
module (`_fields`, `_field_types`), then verifies it: every node that `ast.parse`
produces for every file of the interpreter's standard library must be declared,
with each field present and each value of the declared shape. A list the parser
fills with None where `_field_types` says it cannot is emitted as List<Option<T>>.
Usage: python3 -I python_ast.py <out.td>"""
import ast
import pathlib
import sys
import types
import typing

KEYWORDS = {"type", "union", "untagged", "alias", "function", "async", "typeDiagram"}
SCALARS = {str: "String", int: "Int", object: "Constant", bool: "Bool", float: "Float"}
DEPRECATED = {"Num", "Str", "Bytes", "NameConstant", "Ellipsis", "Index", "ExtSlice", "Suite", "AugLoad", "AugStore", "Param"}


def name(n):
    return f"{n}_" if n in KEYWORDS else n


def td_type(t, nullable_items=False):
    if isinstance(t, types.UnionType) or typing.get_origin(t) is typing.Union:
        inner = [a for a in typing.get_args(t) if a is not type(None)]
        return f"Option<{td_type(inner[0])}>"
    if typing.get_origin(t) is list:
        item = td_type(typing.get_args(t)[0])
        return f"List<Option<{item}>>" if nullable_items else f"List<{item}>"
    return SCALARS.get(t) or name(t.__name__)


def node_classes():
    seen, todo = [], [ast.AST]
    while todo:
        for sub in todo.pop(0).__subclasses__():
            if sub.__module__ == "ast" and sub.__name__ not in DEPRECATED and sub not in seen:
                seen.append(sub)
                todo.append(sub)
    return seen


WIDENED = set()


def decl(cls, classes):
    subs = [c for c in classes if c.__base__ is cls]
    if subs:
        return [f"union {name(cls.__name__)} {{"] + [variant(c) for c in subs] + ["}"]
    if cls.__base__ is not ast.AST:
        return []
    return [f"type {name(cls.__name__)} {{"] + fields(cls, "  ") + ["}"]


def fields(cls, indent):
    return [f"{indent}{name(f)}: {td_type(cls._field_types[f], (cls, f) in WIDENED)}" for f in cls._fields]


def variant(cls):
    body = fields(cls, "    ")
    return f"  {cls.__name__}" if not body else "\n".join([f"  {cls.__name__} {{"] + body + ["  }"])


def emit(path, classes):
    header = [
        f"# CPython {sys.version.split()[0]} `ast` module, read from the running interpreter.",
        "# Source: https://github.com/python/cpython/blob/main/Parser/Python.asdl (PSF License Version 2,",
        "# Copyright (c) 2001 Python Software Foundation). Generated; do not edit.",
        "typeDiagram",
        "",
        "# Any Python constant: None, bool, int, float, complex, str, bytes or Ellipsis.",
        "alias Constant = String",
    ]
    body = ["\n".join(decl(c, classes)) for c in classes if decl(c, classes)]
    pathlib.Path(path).write_text("\n".join(header) + "\n\n" + "\n\n".join(body) + "\n")


def check_value(value, t, where):
    origin, args = typing.get_origin(t), typing.get_args(t)
    if isinstance(t, types.UnionType) or origin is typing.Union:
        if value is None:
            return
        return check_value(value, [a for a in args if a is not type(None)][0], where)
    if origin is list:
        assert isinstance(value, list), where
        return [WIDENED.add(where[1]) if v is None else check_value(v, args[0], where) for v in value]
    if t is object:
        return
    assert isinstance(value, t), f"{where[0]}: {type(value).__name__} is not {t}"


def verify(classes):
    declared = {c for c in classes if not c.__subclasses__() or c.__base__ is ast.AST}
    files = nodes = 0
    for path in pathlib.Path(ast.__file__).parent.rglob("*.py"):
        try:
            tree = ast.parse(path.read_bytes(), str(path))
        except (SyntaxError, ValueError):
            continue
        files += 1
        for node in ast.walk(tree):
            nodes += 1
            cls = type(node)
            assert cls in classes and (cls in declared or cls.__subclasses__() == []), f"{path}: {cls.__name__} undeclared"
            for f in cls._fields:
                check_value(getattr(node, f), cls._field_types[f], (f"{path}: {cls.__name__}.{f}", (cls, f)))
    return files, nodes


classes = node_classes()
files, nodes = verify(classes)
emit(sys.argv[1], classes)
widened = ", ".join(sorted(f"{c.__name__}.{f}" for c, f in WIDENED))
print(f"python: {len(classes)} classes; verified {nodes} nodes from {files} stdlib files; lists holding None: {widened}")
