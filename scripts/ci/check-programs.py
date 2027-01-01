# osprey: flavor=python
"""[CI-PROGRAMS-COMPILE] Every tracked Osprey program compiles with no error and no
warning, or CI fails: it lowers with --warnings-as-errors, so a `warn` finding
(a dead private member [TYPE-WARNINGS-UNUSED-PRIVATE] included) fails like a
`deny` one, and only an `info` finding passes ([LINT-LEVELS]).

Each tracked osprey.toml with a [project] table is a project, lowered to LLVM IR as a consumer and the
editor see it ([PACKAGE-WORKSPACE]); its --source-graph names its member files.
Every other tracked .osp, .ospml or Python-flavour .py file is a program lowered
on its own, and so is a TypeScript-flavour .ts file: any .ts under src/osprey/
([REPO-ROOT-LAYOUT]) or a marked one elsewhere. A manifest with no [project] table is a
package, not a program: a type discipline's manifest names its checker, which is a project of its own
([TYPES-DISCIPLINE-REGISTRY]). A .d.ts declaration file is never
a program: it serves only the optional tsc lint ([FLAVOR-TS-SELECT]). Files under a project that fails are covered by its FAIL line.
Left out, each checked elsewhere: failscompilation/ (must be rejected: the
book's .expectederror goldens and osprey-cli's examples_compile), and the
registry data (sample-registry/, e2e/consumer/, fixtures/manifests/), which
resolves only through a registry and is built by osprey-packages' _test_registry, and the
prelude error/fault units (errors.osp, arith_fault.osp), which declare the built-in
IndexOutOfBounds, ArithKind, and ArithFault types no program may redeclare and are checked
attached to every program that uses them ([BUILTIN-LIST-GET], [ARITH-EFFECT]), and the error-model
probes (src/toolchain/benchmarks/proof/error-model/probes/): run_probes.sh builds each with
--warnings-as-errors, or has it rejected, as its [PROBE-EXPECT] line says
(make _check_error_model_probes), and the playground's Orrery (src/osprey/examples/wasm/orrery/), whose libraries are
in osprey-native: browser-compiler-smoke.mjs builds it with them on every website build ([FERROUI-WASM-NATIVE]). Osprey code in Markdown is check-snippets.py's. Only tracked files are programs: the split repositories run this over their own
files in their CI ([REPO-SPLIT]). The editor hides the same set: keep `osprey.diagnostics.exclude`
in .vscode/settings.json in step with EXCLUDED.
Run: OSPREY_BIN=<compiler> osprey scripts/ci/check-programs.py --run
CHECK_SINCE=<commit> checks only the projects and files that differ from it: make before-push. CI never sets it.
"""

WORK = "target/check-programs"
COMPILER = "\"${OSPREY_BIN:-target/release/osprey}\""
NEWLINE = "\n"
EXCLUDED = [
    "/failscompilation/",
    "/sample-registry/",
    "/e2e/consumer/",
    "/fixtures/manifests/",
    "/osprey-types/src/prelude/errors.osp",
    "/osprey-types/src/prelude/arith_fault.osp",
    "/src/toolchain/benchmarks/proof/error-model/probes/",
    "/src/osprey/examples/wasm/orrery/",
]
# CIRCUIT BREAKER (#561): these build from a split repository's sources, which CI no longer lays
# until those repositories build with the new error model. Delete this list when #561 closes.
DOWNSTREAM = ["/vscode-extension/test/fixtures/tally/"]
# @osprey/issue-graph runs only on site deploys ([ISSUE-GRAPH-CI]).
SITE_ONLY = ["/packages/issue_graph/"]
MARKERS = ["# osprey: flavor=", "#osprey: flavor=", "// osprey: flavor=", "//osprey: flavor="]
SOURCE_KEY = "\"source\":\""
SOURCES_KEY = "\"sources\":["


class Job:
    path: str
    command: str
    log: str


class Kept:
    segments: list[str]
    skip: int


class Header:
    open: bool
    found: bool


def ignore(_handle, _kind, _text):
    pass


def text(path):
    return unwrap_or(readFile(path), "")


def project_job(index, directory):
    log = f"{WORK}/project-{index}.log"
    graph = f"{COMPILER} '{directory}' --source-graph > {WORK}/graph-{index}.json 2>> {log}"
    return Job(path=directory, command=f"{graph} && {gated(directory, log)}", log=log)


def file_job(index, path):
    log = f"{WORK}/file-{index}.log"
    return Job(path=path, command=gated(path, log), log=log)


def gated(path, log):
    """Lowers `path`: any error or warning fails the job, its diagnostics in `log`."""
    return f"{COMPILER} '{path}' --llvm --quiet --warnings-as-errors > /dev/null 2>> {log}"


def launch(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            return handle
        case Error:
            return -1


def settle(handle):
    code = unwrap_or(awaitProcess(handle), -1) if handle >= 0 else -1
    cleanupProcess(handle)
    return code


def run(command):
    return settle(launch(command))


def job_at(jobs, i):
    return unwrap_or(listGet(jobs, i), Job(path="?", command="false", log=""))


def job_script(kind, i, job):
    """0 once the job's script is written; a script that could not be written leaves no exit code, so its job fails."""
    match writeFile(f"{WORK}/{kind}-{i}.sh", f"{job.command}\necho $? > {WORK}/{kind}-{i}.code\n"):
        case Success():
            return 0
        case Error:
            return 1


def job_code(kind, i):
    return unwrap_or(parseInt(trim(text(f"{WORK}/{kind}-{i}.code"))), -1)


def run_all(kind, jobs, workers):
    """Every job runs as soon as a worker slot frees, never waiting on a batch's slowest
    member; each writes its own exit code, and a job that left none failed."""
    indices = toList(map(range(0, len(jobs)), lambda i: i))
    _scripts = mapList(indices, lambda i: job_script(kind, i, job_at(jobs, i)))
    _pool = run(f"find {WORK} -name '{kind}-*.sh' | xargs -P {workers} -n 1 sh")
    return mapList(indices, lambda i: job_code(kind, i))


def keep(kept, segment):
    if segment == "..":
        return Kept(segments=kept.segments, skip=kept.skip + 1)
    elif kept.skip > 0:
        return Kept(segments=kept.segments, skip=kept.skip - 1)
    else:
        return Kept(segments=listPrepend(kept.segments, segment), skip=0)


def normalize(path):
    segments = filterList(unwrap_or(split(path, "/"), []), lambda s: s != "" and s != ".")
    return join(foldList(listReverse(segments), Kept(segments=[], skip=0), keep).segments, "/")


def after(haystack, key):
    parts = unwrap_or(split(haystack, key), [])
    return toList(map(range(1, len(parts)), lambda i: unwrap_or(listGet(parts, i), "")))


def until(part, mark):
    return take(part, unwrap_or(indexOf(part, mark), 0))


def listed_sources(graph):
    entries = foldList(after(graph, SOURCES_KEY), [], lambda acc, p: listConcat(acc, unwrap_or(split(until(p, "]"), ","), [])))
    return mapList(filterList(entries, lambda e: startsWith(e, "\"")), lambda e: until(drop(e, 1), "\""))


def graph_members(root, index):
    graph = text(f"{WORK}/graph-{index}.json")
    paths = listConcat(mapList(after(graph, SOURCE_KEY), lambda p: until(p, "\"")), listed_sources(graph))
    return mapList(paths, lambda p: drop(normalize(p), len(root)))


def under_any(directories, path):
    return foldList(directories, False, lambda found, d: found or startsWith(path, d + "/"))


def excluded(path):
    return foldList(listConcat(listConcat(EXCLUDED, SITE_ONLY), DOWNSTREAM), False, lambda found, part: found or contains("/" + path, part))


def marked(t):
    return foldList(MARKERS, False, lambda found, m: found or startsWith(t, m))


def scan(header, line):
    """Any flavour marker in the leading comment block, as osprey-syntax's
    flavor_marker reads it, makes a .py an Osprey program: a marker the
    compiler rejects (// osprey: flavor=ml in a .py) must fail, not hide."""
    t = trim(line)
    if not header.open or t == "":
        return header
    elif startsWith(t, "#") or startsWith(t, "//"):
        return Header(open=True, found=header.found or marked(t))
    else:
        return Header(open=False, found=header.found)


def is_program(path):
    if excluded(path):
        return False
    elif endsWith(path, ".py"):
        return foldList(lines(text(path)), Header(open=True, found=False), scan).found
    elif endsWith(path, ".d.ts"):
        return False
    elif endsWith(path, ".ts"):
        return startsWith(path, "src/osprey/") or foldList(lines(text(path)), Header(open=True, found=False), scan).found
    else:
        return True


def describe(job):
    log = trim(text(job.log))
    return f"FAIL {job.path}\n    {unwrap_or(replace(log, NEWLINE, NEWLINE + '    '), log)}\n"


def report(jobs, codes):
    bad = filterList(toList(map(range(0, len(jobs)), lambda i: i)), lambda i: unwrap_or(listGet(codes, i), -1) != 0)
    return join(mapList(bad, lambda i: describe(job_at(jobs, i))), "") + f"{len(jobs)} programs, {len(bad)} failed"


def main_report():
    workers = unwrap_or(parseInt(unwrap_or(env("OSPREY_TEST_JOBS"), "16")), 0)
    if workers < 1:
        return "OSPREY_TEST_JOBS must be a positive integer, 1 failed"
    else:
        setup = run(f"mkdir -p {WORK} && rm -f {WORK}/* && git ls-files '*/osprey.toml' > {WORK}/manifests.txt && git ls-files '*.osp' '*.ospml' '*.py' '*.ts' > {WORK}/sources.txt && pwd > {WORK}/root.txt && {{ [ -z \"$CHECK_SINCE\" ] || git diff --name-only \"$CHECK_SINCE\" > {WORK}/changed.txt; }}")
        return check_all(workers) if setup == 0 else f"setup failed with exit {setup}, 1 failed"


def is_project(manifest):
    return listContains(mapList(lines(text(manifest)), trim), "[project]")


def narrowed(paths, touched):
    """Every path, or with CHECK_SINCE only those that a changed file touches."""
    if unwrap_or(env("CHECK_SINCE"), "") == "":
        return paths
    else:
        changed = lines(text(f"{WORK}/changed.txt"))
        return filterList(paths, lambda p: foldList(changed, False, lambda found, c: found or touched(p, c)))


def check_all(workers):
    root = normalize(trim(text(f"{WORK}/root.txt"))) + "/"
    manifests = filterList(lines(text(f"{WORK}/manifests.txt")), lambda m: not excluded(m) and is_project(m))
    projects = narrowed(mapList(manifests, lambda m: take(m, len(m) - len("/osprey.toml"))), lambda p, c: startsWith(c, p + "/"))
    project_jobs = toList(map(range(0, len(projects)), lambda i: project_job(i, unwrap_or(listGet(projects, i), ""))))
    project_codes = run_all("project", project_jobs, workers)
    indices = toList(map(range(0, len(projects)), lambda i: i))
    members = foldList(indices, [], lambda acc, i: listConcat(acc, graph_members(root, i)))
    failed = mapList(filterList(indices, lambda i: unwrap_or(listGet(project_codes, i), -1) != 0), lambda i: unwrap_or(listGet(projects, i), ""))
    sources = narrowed(lines(text(f"{WORK}/sources.txt")), lambda f, c: f == c)
    files = filterList(sources, lambda f: is_program(f) and not listContains(members, f) and not under_any(failed, f))
    file_jobs = toList(map(range(0, len(files)), lambda i: file_job(i, unwrap_or(listGet(files, i), ""))))
    return report(listConcat(project_jobs, file_jobs), listConcat(project_codes, run_all("file", file_jobs, workers)))


def checked():
    """An arithmetic fault ends the check, and its Error answers the whole run ([ERR-RESULT])."""
    match attempt(main_report):
        case Success(value=report):
            return report
        case Error(message=_):
            return "an arithmetic fault stopped the check, 1 failed"


print(checked())
