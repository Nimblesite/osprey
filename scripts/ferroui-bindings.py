#!/usr/bin/env python3
"""Lays FerroUI's own Osprey bindings into @osprey/ferroui and declares the rest of its C ABI [FERROUI-RAW].

FerroUI generates Osprey bindings for its C ABI (bindings/osprey, docs/osprey.md of FerroUI). The package takes
them as they are, from the FerroUI revision in scripts/ferroui-capi-version:

- full/abi.osp, full/objects.osp and full/views.osp, in files of at most 480 lines (src/abi_01.osp and on) that
  each import the names they use: a consumer's `[modules]` rules apply to them, and Osprey Native's forbid wildcards;
- runtime/core.osp and runtime/runtime.osp, kept in the package with their lints fixed (src/core.osp,
  src/runtime.osp), so this script only checks that upstream still has them.

FerroUI's generator leaves out what Osprey 0.29 could not call: result pointers, buffers, UTF-16, a string that can
be NULL and the 490 `ferro_type_*` registrations a trimmed library needs. Osprey's `Ptr` and named-function
parameters reach all of them, so src/capi.osp declares each one, and the package declares every function of
`ferroui.h` exactly once.

    python3 scripts/ferroui-bindings.py [--source DIR]          # write the package's generated files
    python3 scripts/ferroui-bindings.py --check [--source DIR]  # fail when they are stale or the ABI is incomplete
"""

import argparse
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PACKAGE = ROOT / "src/osprey/packages/ferroui/src"
COPIED = ["abi.osp", "objects.osp", "views.osp"]
KEPT = ["core.osp", "runtime.osp"]
HEADER = "src/FerroUI.CApi/include/ferroui.h"

# The Osprey type of each C type of ferroui.h an extern takes or returns.
SCALARS = {
    "int64_t": "int",
    "FerroHandle": "int",
    "int32_t": "int32",
    "FerroStatus": "int32",
    "double": "float",
    "bool": "bool",
}
CALLBACKS = {
    "FerroAnimationFn": "fn(int, int) -> int",
    "FerroStartFn": "fn(int) -> int",
    "FerroAssetFn": "fn(int, string, int, int) -> int32",
    "FerroAssetDoneFn": "fn(int, int, int32) -> int",
    "FerroPostFn": "fn(int) -> int",
    "FerroWakeFn": "fn(int) -> Unit",
    "FerroClockFn": "fn(int) -> int",
    "FerroTimerFn": "fn(int, int) -> int",
    "FerroEventFn": "fn(int, int, int) -> int",
    "FerroEventDataFn": "fn(Ptr, int, int) -> int",
    "FerroEventValuesFn": "fn(int, int, Ptr, int) -> int",
    "FerroPostDataFn": "fn(Ptr) -> Unit",
    "FerroReleaseFn": "fn(Ptr) -> Unit",
    "FerroReleaseDataFn": "fn(Ptr) -> Unit",
    "FerroCreateFn": "fn(Ptr, int) -> int32",
    "FerroLayoutFn": "fn(Ptr, int, float, float, Ptr, Ptr) -> int32",
    "FerroRenderFn": "fn(Ptr, int, int) -> int32",
    "FerroNotifyFn": "fn(Ptr, int, int) -> int32",
    "FerroPointerFn": "fn(Ptr, int, int32, float, float, int) -> int32",
    "FerroKeyFn": "fn(Ptr, int, int32, int, int) -> int32",
    "FerroInputFn": "fn(Ptr, int, int32) -> int32",
    "FerroAutomationFn": "fn(Ptr, int, int32, float) -> int32",
    "FerroTemplateFn": "fn(int, int, int) -> int",
    "FerroChildrenFn": "fn(int, int) -> int",
    "FerroCommandFn": "fn(int, int) -> int",
    "FerroLogFn": "fn(int, int, string, string) -> int",
    "FerroCompletionFn": "fn(int, int, int32) -> int",
    "FerroCompletionDataFn": "fn(Ptr, int, int32) -> int",
    "FerroProgressFn": "fn(int, int, float) -> int",
}


def osprey_type(c_type: str, result: bool) -> str:
    """The Osprey spelling of `c_type`. A `const char *` result can be NULL, which an Osprey string cannot hold."""
    c_type = c_type.strip()
    if c_type == "const char *" and not result:
        return "string"
    if "*" in c_type:
        return "Ptr"
    if c_type in SCALARS:
        return SCALARS[c_type]
    if c_type in CALLBACKS:
        return CALLBACKS[c_type]
    raise SystemExit(f"ferroui.h uses {c_type!r}, which this script does not map yet")


def camel(name: str) -> str:
    head, *rest = name.split("_")
    return head + "".join(word.capitalize() for word in rest)


def prototypes(header: str) -> list[tuple[str, str, list[tuple[str, str]], list[str]]]:
    """Every function of the header: its result, name, parameters and the comment above it."""
    found = []
    pattern = re.compile(r"((?:[ \t]*//[^\n]*\n)*)([A-Za-z_][\w \*]*?\**)\s*\b(ferro_\w+)\s*\(([^;{]*?)\)\s*;")
    for comment, result, name, params in pattern.findall(header):
        args = []
        for param in (p.strip() for p in params.replace("\n", " ").split(",")):
            if param and param != "void":
                kind, arg = re.match(r"(.*?)(\w+)$", param).groups()
                args.append((kind.strip(), arg))
        doc = [line.strip()[2:].strip() for line in comment.splitlines() if line.strip()]
        found.append((result.strip(), name, args, doc))
    return found


def declared(text: str) -> set[str]:
    return set(re.findall(r"^extern fn (ferro_\w+)\(", text, re.MULTILINE))


def namespace_names(text: str) -> set[str]:
    """The functions, externs, types and union members `namespace ferroui` declares in `text`."""
    names = set(re.findall(r"^(?:extern )?fn (\w+)", text, re.MULTILINE)) | set(re.findall(r"^type (\w+)", text, re.MULTILINE))
    for members in re.findall(r"^type \w+ = (.*)$", text, re.MULTILINE):
        names |= set(re.findall(r"(?:^|\|)\s*(\w+)", members))
    return names


def explicit(text: str, names: set[str]) -> str:
    """`text` whose `import ferroui::` names exactly the ones of `names` it uses: a function where it is called, a type anywhere."""
    used = sorted(names & set(re.findall(r"(?<![\w.])([A-Z]\w*|[a-z_]\w*(?=\())", re.sub(r"//.*|\"[^\"\n]*\"", "", IMPORT.split(text)[-1]))))
    return IMPORT.sub(f"import ferroui::{{{', '.join(used)}}}\n\n" if used else "", text)


def complement(header: str, have: set[str], revision: str) -> str:
    lines = [
        f"// @generated by scripts/ferroui-bindings.py from ferroui.h of FerroUI {revision}: do not edit.",
        "//",
        "// The functions of FerroUI's C ABI that FerroUI's generated abi.osp leaves out, because Osprey 0.29 could",
        "// not pass what they take or return: result pointers (pass an `osprey_ffi_cell()`), buffers and UTF-16",
        "// (`Ptr`), a `const char *` result that can be NULL (`Ptr`, test it with `osprey_ffi_is_null`), data",
        "// callbacks, and the registration of each class for a library trimmed to one application. With",
        "// abi.osp they declare every function of ferroui.h once [FERROUI-RAW].",
        "",
        "namespace ferroui;",
        "",
    ]
    for result, name, args, doc in prototypes(header):
        if name in have:
            continue
        params = ", ".join(f"{camel(arg)}: {osprey_type(kind, False)}" for kind, arg in args)
        returns = "" if result == "void" else f" -> {osprey_type(result, True)}"
        lines += [f"// {line}" if line else "//" for line in doc]
        lines.append(f"extern fn {name}({params}){returns}")
    return "\n".join(lines) + "\n"


IMPORT = re.compile(r"^import ferroui::.*\n\n", re.M)
# One declaration: the comment above it, its first line, and what belongs to it (indented, closing or blank lines).
BLOCK = re.compile(r"(?://.*\n)*(?!//).*\n(?:(?:[ }].*)?\n)*")


def parts(path: pathlib.Path, text: str, names: set[str], limit: int = 480) -> dict[pathlib.Path, str]:
    """`text` as one file, or as `<stem>_NN.osp` files of at most `limit` lines, each importing what it uses of `names`."""
    if text.count("\n") <= limit:
        return {path: text}
    top, rest = re.match(r"(.*?^namespace \w+;\n\n(?:import ferroui::[^\n]*\n\n)?)(.*)", text, re.S | re.M).groups()
    bodies = [""]
    for block in BLOCK.findall(rest):
        if (bodies[-1] + block + top).count("\n") > limit:
            bodies.append("")
        bodies[-1] += block
    foreign = names - namespace_names(rest)
    return {path.with_stem(f"{path.stem}_{i:02}"): explicit(top + body.strip("\n") + "\n", foreign) for i, body in enumerate(bodies, 1)}


TESTS_DIR = ROOT / "src/osprey/packages/ferroui/tests"
# Constructors that require an active desktop windowing platform (IWindowingPlatform) and cannot run under headless ferro_init().
HEADLESS_SKIP_CTORS = {"embeddableControlRoot", "window"}


def enum_variants(abi_text: str) -> dict[str, list[str]]:
    """Map every enum type name in abi.osp to its ordered variant names."""
    result: dict[str, list[str]] = {}
    for name, body in re.findall(r"^type (\w+) = (.*)$", abi_text, re.MULTILINE):
        variants = [v.strip() for v in body.split("|") if v.strip()]
        if variants:
            result[name] = variants
    return result


def default_arg(param_type: str, enums: dict[str, list[str]]) -> str:
    t = param_type.strip()
    if t in REACH_DEFAULTS:
        return REACH_DEFAULTS[t]
    if t in enums:
        return f"ferroui::{enums[t][0]}"
    if t.startswith("List<Attr<"):
        return "[]"
    if t.startswith("List<Element<"):
        return "[]"
    if t == "M":
        return "0"
    raise SystemExit(f"all_bindings generator: unhandled parameter type {t!r}")


def chunked_functions(prefix: str, stmts: list[str], chunk_size: int = 14, depth: int = 0, total: int | None = None) -> list[str]:
    count = len(stmts) if total is None else total
    if len(stmts) <= chunk_size:
        return [f"fn {prefix}() = {{", *[f"    {s}" for s in stmts], f"    {count}", "}"]
    lines: list[str] = []
    groups = [stmts[i : i + chunk_size] for i in range(0, len(stmts), chunk_size)]
    tag = f"{prefix}_{depth}" if depth else prefix
    for i, group in enumerate(groups):
        lines += [f"fn {tag}_{i}() = {{", *[f"    {s}" for s in group], "    0", "}"]
    calls = [f"let _ = {tag}_{i}()" for i in range(len(groups))]
    if len(calls) > chunk_size:
        return lines + chunked_functions(prefix, calls, chunk_size, depth + 1, count)
    return lines + [f"fn {prefix}() = {{", *[f"    {c}" for c in calls], f"    {count}", "}"]


REACH_DEFAULTS = {"int": "0", "int32": "toInt32(0)", "float": "0.0", "bool": "false", "string": '""',
                  "Ptr": "ferroui::osprey_ffi_null()"}
REACH_RESULTS = {"int": "0", "int32": "toInt32(0)", "Unit": "ferroui::nothing()"}


def reach_externs(texts: list[str]) -> tuple[list[str], list[str]]:
    """Every `ferro_*` extern called once, never run, so its declaration reaches the emitted IR for the ABI check.

    Each callback type gets one named stub, since Osprey passes a callback to C only as a named function."""
    stubs: dict[str, str] = {}
    stmts: list[str] = []
    externs = sorted(set(m for text in texts for m in re.findall(r"^extern fn (ferro_\w+)\((.*)\) -> \S+(?: !\[\])?$", text, re.M)))
    for name, raw in externs:
        args = []
        for param in re.split(r",\s*(?![^()]*\))", raw) if raw else []:
            pname, ptype = [part.strip() for part in param.split(":", 1)]
            if ptype.startswith("fn("):
                if ptype not in stubs:
                    inner, result = re.match(r"fn\((.*)\) -> (\w+)", ptype).groups()
                    params = ", ".join(f"_a{i}: {kind.strip()}" for i, kind in enumerate(inner.split(",")))
                    stubs[ptype] = f"fn reachCallback{len(stubs)}({params}) = {REACH_RESULTS[result]}"
                args.append(f"{pname}: reachCallback{list(stubs).index(ptype)}")
            else:
                args.append(f"{pname}: {REACH_DEFAULTS[ptype]}")
        stmts.append(f"let _ = ferroui::{name}({', '.join(args)})")
    return list(stubs.values()), stmts


def generate_all_bindings_test(abi_text: str, objects_text: str, views_text: str, capi_text: str) -> str:
    enums = enum_variants(abi_text)
    abi_stmts: list[str] = []
    for fn_name in re.findall(r"^fn (\w+)\(\) =", abi_text, re.MULTILINE):
        abi_stmts.append(f"let _ = ferroui::{fn_name}()")
    for enum_name, variants in sorted(enums.items()):
        fn_name = enum_name[0].lower() + enum_name[1:] + "Value"
        for variant in variants:
            abi_stmts.append(f"let _ = ferroui::{fn_name}(value: ferroui::{variant})")
    for entry in re.findall(r"^extern fn (ferro_type_\w+)\(\) -> int", abi_text + "\n" + capi_text, re.MULTILINE):
        abi_stmts.append(f"let _ = ferroui::{entry}()")
    abi_stmts.append("let _ = reachAbi(enabled: false)")
    stubs, reach_stmts = reach_externs([abi_text, capi_text])

    # Parse each `// <name>(params) -> ...:` doc block directly above its `fn <name>(`.
    sig_re = re.compile(r"// (\w+)\(([^)]*)\) -> [^:]+:")
    def collect_calls(ns: str, text: str, release_ctors: bool) -> list[str]:
        lines_list = text.splitlines()
        seen: set[str] = set()
        stmts: list[str] = []
        doc_buf: list[str] = []
        for line in lines_list:
            if line.startswith("//"):
                doc_buf.append(line[2:].strip())
                continue
            m = re.match(r"^fn (\w+)\(", line)
            if m:
                fn_name = m.group(1)
                doc = "// " + " ".join(doc_buf)
                doc_buf = []
                if fn_name in seen or (release_ctors and fn_name in HEADLESS_SKIP_CTORS):
                    continue
                sm = sig_re.search(doc)
                if not sm or sm.group(1) != fn_name:
                    continue
                seen.add(fn_name)
                raw_params = sm.group(2)
                params = [p.strip() for p in raw_params.split(",") if p.strip()]
                args: list[str] = []
                for p in params:
                    pname, ptype = [part.strip() for part in p.split(":", 1)]
                    val = "999999" if pname == "key" else default_arg(ptype, enums)
                    args.append(f"{pname}: {val}")
                call = f"{ns}::{fn_name}({', '.join(args)})"
                if release_ctors and not params:
                    stmts.append(f"let _ = ferroui::ferro_release(object: {call})")
                else:
                    stmts.append(f"let _ = {call}")
            else:
                doc_buf = []
        return stmts

    obj_stmts = collect_calls("ferroobjects", objects_text, release_ctors=True)
    view_stmts = collect_calls("ferroviews", views_text, release_ctors=False)
    lines = [
        "// @generated by scripts/ferroui-bindings.py: exercises every generated binding across abi.osp,",
        "// capi.osp (all ferro_type_* entries), objects.osp, and views.osp against headless libferroui_capi.",
        "",
        "namespace allbindings;",
        "",
    ]
    lines += chunked_functions("exerciseAbi", abi_stmts)
    lines.append("")
    lines += chunked_functions("exerciseObjects", obj_stmts)
    lines.append("")
    lines += chunked_functions("exerciseViews", view_stmts)
    lines.append("")
    lines.append("// Every ferroui.h function, never run: its declaration reaches the IR for scripts/tests/ferroui_abi.py.")
    lines += stubs
    lines += chunked_functions("reachAll", reach_stmts)
    lines.append("fn reachAbi(enabled) = match enabled {")
    lines.append("    true => reachAll()")
    lines.append("    false => 0")
    lines.append("}")
    lines.append("")
    return "\n".join(lines)


def check_declared_once(header: str) -> int:
    functions = [name for _, name, _, _ in prototypes(header)]
    counts: dict[str, int] = {}
    for path in sorted(PACKAGE.glob("*.osp")):
        for name in re.findall(r"^extern fn (ferro_\w+)\(", path.read_text(), re.MULTILINE):
            counts[name] = counts.get(name, 0) + 1
    missing = [name for name in functions if counts.get(name, 0) != 1]
    if missing:
        print(f"not declared exactly once: {', '.join(missing)}", file=sys.stderr)
        return 1
    print(f"@osprey/ferroui declares all {len(functions)} functions of ferroui.h once")
    return 0


def c11_bools(name: str, text: str) -> str:
    """Lower upstream's Osprey 0.29 `int8` bool shims to native `bool` so every extern matches Clang's C11 `i1` ABI."""
    if name == "abi.osp":
        return re.sub(r"\bint8\b", "bool", text)
    if name == "objects.osp":
        text = text.replace("value ? toInt8(1) : toInt8(0)", "value")
        text = text.replace("fallback: toInt8(0)) != toInt8(0)", "fallback: false)")
    return text


# The calls of the C ABI that may never return: the main loop runs until the application quits, and pumping or
# running the queue drains it again whenever a callback reposts. Every other returns once its work is done, or calls
# back only into a named Osprey function that Osprey checks itself ([FFI-CALLBACKS]).
RUNS_FOREVER = {"ferro_app_run", "ferro_app_pump", "ferro_run_jobs"}


def terminating(text: str) -> str:
    """Declare every extern but RUNS_FOREVER `![]`, so a C callback may call it and still provably terminate."""
    def mark(line: re.Match) -> str:
        return line[0] if line[1] in RUNS_FOREVER else line[0] + " ![]"
    return re.sub(r"^extern fn (ferro_\w+)\(.*\)(?: -> \S+)?$", mark, text, flags=re.MULTILINE)


def split_match_block(match: re.Match) -> str:
    name, body = match.group(1), match.group(2)
    arms = [line for line in body.splitlines() if line.strip()]
    if len(arms) <= 15:
        return match.group(0)
    chunks, rest = [], arms
    while len(rest) > 15:
        chunks.append(rest[:14])
        rest = rest[14:]
    chunks.append(rest)
    out: list[str] = []
    for i, chunk in enumerate(chunks):
        fn = name if i == 0 else f"{name}_{i}"
        body_arms = [*chunk, f"    _ => {name}_{i + 1}(value)"] if i + 1 < len(chunks) else [*chunk[:-1], re.sub(r"^(\s*)\S+(\s*=>)", r"\1_\2", chunk[-1])]
        out.append("\n".join([f"fn {fn}(value) = match value {{", *body_arms, "}"]))
    return "\n\n".join(out)


def split_long_matches(name: str, text: str) -> str:
    """Keep generated enum match helpers under 20 lines so every generated function keeps [CI-CODE-RULES]."""
    if name != "abi.osp":
        return text
    return re.sub(r"^fn (\w+)\(value\) = match value \{\n((?:[ \t]+[^\n]+\n)+)\}", split_match_block, text, flags=re.M)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--source", type=pathlib.Path, default=pathlib.Path.home() / ".cache/osprey/ferroui-src")
    parser.add_argument("--header", type=pathlib.Path, help="Verify 100%% ferroui.h completeness against this header without needing --source")
    parser.add_argument("--check", action="store_true")
    options = parser.parse_args()
    if options.header:
        return check_declared_once(options.header.read_text())
    pinned = (ROOT / "scripts/ferroui-capi-version").read_text().strip()
    revision = subprocess.run(["git", "-C", str(options.source), "rev-parse", "HEAD"], capture_output=True, text=True,
                              check=True).stdout.strip()
    if revision != pinned:
        raise SystemExit(f"{options.source} is at {revision}, not the pinned {pinned}: run scripts/fetch-ferroui-capi.sh")
    bindings = options.source / "bindings/osprey"
    header = (options.source / HEADER).read_text()
    wanted = {name: split_long_matches(name, terminating(c11_bools(name, (bindings / "full" / name).read_text()))) for name in COPIED}
    for name in KEPT:
        if not (bindings / "runtime" / name).is_file():
            raise SystemExit(f"FerroUI no longer has runtime/{name}: take its successor into the package")
    have = set().union(*(declared(text) for text in wanted.values()), *(declared((PACKAGE / name).read_text()) for name in KEPT))
    wanted["capi.osp"] = terminating(complement(header, have, pinned))
    names = namespace_names(wanted["abi.osp"] + wanted["capi.osp"] + (PACKAGE / "core.osp").read_text())
    test = generate_all_bindings_test(wanted["abi.osp"], wanted["objects.osp"], wanted["views.osp"], wanted["capi.osp"])
    files = {path: text for name, whole in wanted.items() for path, text in parts(PACKAGE / name, whole, names).items()}
    files |= parts(TESTS_DIR / "all_bindings.osp", test, names)
    there = {path for folder in (PACKAGE, TESTS_DIR) for path in folder.glob("*.osp") if path.read_text().startswith("// @generated")}
    stale = sorted({path for path, text in files.items() if path not in there or path.read_text() != text} | (there - set(files)))
    named = ", ".join(str(path.relative_to(PACKAGE.parent)) for path in stale)
    if options.check and stale:
        print(f"stale: {named} (run python3 scripts/ferroui-bindings.py)", file=sys.stderr)
        return 1
    for path in stale:
        path.write_text(files[path]) if path in files else path.unlink()
    return check_declared_once(header)


if __name__ == "__main__":
    sys.exit(main())
