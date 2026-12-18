# osprey: flavor=python
"""[AST-COMPARE-MAP] Builds the data behind the AST comparison map.

Reads Osprey's AST and the four generated models in docs/designs/ast-comparison, files every
declaration and every variant of a split union under the concept that claims it in concepts.txt,
and runs each probe through the Osprey compiler to prove what the concept's Osprey line says.
Writes target/ast-map/data.js for the viewer and the tables in the comparison README.
Any node no concept claims, node two concepts claim, line that matches no node or probe the
compiler answers differently is a problem, and the last line counts them.
Run: make ast-map (osprey scripts/ast-compare/map/ast-map.py --run)
"""

CONCEPTS = "scripts/ast-compare/map/concepts.txt"
MODELS = "docs/designs/ast-comparison"
OUT = "target/ast-map"
COMPILER = "\"${OSPREY_BIN:-osprey}\""
LANGS = ["osprey", "python", "typescript", "csharp", "rust"]
TITLES = ["Osprey", "Python", "TypeScript", "C#", "Rust"]
BUILTIN = ["String", "Int", "Float", "Bool", "List", "Option", "Map"]
PUNCTUATION = ["<", ">", ",", "{", "}"]
MARKS = ["=", "~", "!"]
NEWLINE = "\n"


class Unit:
    name: str
    key: str
    form: str
    at: int
    loc: int
    fields: int
    option: int
    lists: int
    variants: int
    refs: list[str]


class Scan:
    done: list[Unit]
    decl: Unit
    part: Unit
    depth: int
    split: bool
    line: int


class Rule:
    tongue: str
    mode: str
    core: str
    pattern: str
    home: str
    mark: str


class Entry:
    role: str
    owner: str
    id: str
    body: str


class Spec:
    entries: list[Entry]
    rules: list[Rule]
    feature: str
    concept: str
    errors: list[str]


class Best:
    points: int
    winner: str
    clash: bool


class Node:
    lang: str
    unit: Unit
    topic: str
    twice: bool


class Proof:
    probe: Entry
    ok: bool
    tree: str
    note: str


def ignore(_handle, _kind, _text):
    pass


def text(path):
    return unwrap_or(readFile(path), "")


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = awaitProcess(handle)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def word(ws, index):
    return unwrap_or(listGet(ws, index), "")


def rule(lang, mark, concept, pattern):
    front = startsWith(pattern, "*")
    back = endsWith(pattern, "*")
    core = drop(take(pattern, len(pattern) - (1 if back else 0)), 1 if front else 0)
    mode = "infix" if front and back else ("suffix" if front else ("prefix" if back else "exact"))
    return Rule(tongue=lang, mode=mode, core=core, pattern=pattern, home=concept, mark=mark)


def noted(spec, kind, owner, id, body):
    entries = listAppend(spec.entries, Entry(role=kind, owner=owner, id=id, body=body))
    return Spec(entries=entries, rules=spec.rules, feature=spec.feature, concept=spec.concept, errors=spec.errors)


def opened(spec, kind, id, title):
    owner = "" if kind == "feature" else spec.feature
    entries = listAppend(spec.entries, Entry(role=kind, owner=owner, id=id, body=title))
    feature = id if kind == "feature" else spec.feature
    return Spec(entries=entries, rules=spec.rules, feature=feature, concept=id, errors=spec.errors)


def claims(spec, ws, head, mark):
    marked = head == "osprey"
    names = listDrop(ws, 2 if marked else 1)
    if not listContains(LANGS, head) or (marked and not listContains(MARKS, mark)):
        return Spec(entries=spec.entries, rules=spec.rules, feature=spec.feature, concept=spec.concept, errors=listAppend(spec.errors, f"concepts.txt: cannot read the line starting `{head} {mark}`"))
    else:
        rules = mapList(names, lambda n: rule(head, mark if marked else "=", spec.concept, n))
        return Spec(entries=spec.entries, rules=listConcat(spec.rules, rules), feature=spec.feature, concept=spec.concept, errors=spec.errors)


def read(spec, line):
    t = trim(line)
    ws = words(t)
    head = word(ws, 0)
    second = word(ws, 1)
    if t == "" or startsWith(t, "#"):
        return spec
    elif head == "feature" or head == "concept":
        return opened(spec, head, second, drop(t, len(head) + len(second) + 2))
    elif head == "about":
        return noted(spec, "about", spec.feature, "", drop(t, 6))
    elif head == "tag":
        return noted(spec, "tag", spec.concept, second, "")
    elif head == "probe":
        return noted(spec, f"probe-{word(ws, 2)}", spec.concept, second, drop(t, len(second) + len(word(ws, 2)) + 8))
    else:
        return claims(spec, ws, head, second)


def blank(name, key, kind, at):
    return Unit(name=name, key=key, form=kind, at=at, loc=0, fields=0, option=0, lists=0, variants=0, refs=[])


def count(body, mark):
    return len(unwrap_or(split(body, mark), [])) - 1


def type_words(t):
    tail = listDrop(unwrap_or(split(t, " = " if startsWith(t, "alias ") else ": "), []), 1)
    plain = foldList(PUNCTUATION, join(tail, " "), lambda acc, mark: unwrap_or(replace(acc, mark, " "), acc))
    return filterList(words(plain), lambda w: not listContains(BUILTIN, w))


def grown(unit, t, variants):
    refs = foldList(type_words(t), unit.refs, lambda acc, w: acc if listContains(acc, w) else listAppend(acc, w))
    return Unit(name=unit.name, key=unit.key, form=unit.form, at=unit.at, loc=unit.loc + 1, fields=unit.fields + count(t, ": "), option=unit.option + count(t, ": Option<"), lists=unit.lists + count(t, ": List<"), variants=unit.variants + variants, refs=refs)


def keyed(name, strip):
    return name if strip == "" else unwrap_or(replace(name, strip, ""), name)


def declared(scan, t, at, splits, strip):
    ws = words(t)
    spelled = word(ws, 1)
    name = take(spelled, unwrap_or(indexOf(spelled, "<"), len(spelled)))
    unit = grown(blank(name, keyed(name, strip), word(ws, 0), at), t, 0)
    done = scan.done if scan.decl.name == "" else listAppend(scan.done, scan.decl)
    return Scan(done=done, decl=unit, part=unit, depth=1 if endsWith(t, "{") else 0, split=listContains(splits, name), line=at)


def parted(scan, t, at, strip):
    name = f"{scan.decl.name}.{word(words(t), 0)}"
    unit = grown(blank(name, keyed(name, strip), "variant", at), t, 1)
    if endsWith(t, "{"):
        return Scan(done=scan.done, decl=scan.decl, part=unit, depth=2, split=True, line=at)
    else:
        return Scan(done=listAppend(scan.done, unit), decl=scan.decl, part=scan.part, depth=1, split=True, line=at)


def member(scan, t, at, strip):
    if t == "}":
        return Scan(done=scan.done, decl=grown(scan.decl, t, 0), part=scan.part, depth=0, split=scan.split, line=at)
    elif scan.split:
        return parted(scan, t, at, strip)
    else:
        variants = 1 if scan.decl.form == "union" else 0
        return Scan(done=scan.done, decl=grown(scan.decl, t, variants), part=scan.part, depth=2 if endsWith(t, "{") else 1, split=False, line=at)


def nested(scan, t, at):
    if not scan.split:
        return Scan(done=scan.done, decl=grown(scan.decl, t, 0), part=scan.part, depth=1 if t == "}" else 2, split=False, line=at)
    elif t == "}":
        return Scan(done=listAppend(scan.done, grown(scan.part, t, 0)), decl=scan.decl, part=scan.part, depth=1, split=True, line=at)
    else:
        return Scan(done=scan.done, decl=scan.decl, part=grown(scan.part, t, 0), depth=2, split=True, line=at)


def step(scan, raw, splits, strip):
    t = trim(raw)
    at = scan.line + 1
    if t == "" or startsWith(t, "#") or startsWith(t, "@") or t == "typeDiagram":
        return Scan(done=scan.done, decl=scan.decl, part=scan.part, depth=scan.depth, split=scan.split, line=at)
    elif scan.depth == 0:
        return declared(scan, t, at, splits, strip)
    elif scan.depth == 1:
        return member(scan, t, at, strip)
    else:
        return nested(scan, t, at)


def model(lang):
    return "src/toolchain/schemas/ast.td" if lang == "osprey" else f"{MODELS}/{lang}.td"


def units(lang, rules):
    dotted = filterList(rules, lambda r: r.tongue == lang and contains(r.pattern, "."))
    splits = mapList(dotted, lambda r: take(r.pattern, unwrap_or(indexOf(r.pattern, "."), 0)))
    empty = blank("", "", "", 0)
    start = Scan(done=[], decl=empty, part=empty, depth=0, split=False, line=0)
    strip = "Syntax" if lang == "csharp" else ""
    end = foldList(lines(text(model(lang))), start, lambda scan, raw: step(scan, raw, splits, strip))
    return listAppend(end.done, end.decl)


def score(r, key):
    if r.mode == "exact":
        return 1000 if r.core == key else -1
    elif r.mode == "prefix":
        return len(r.core) if startsWith(key, r.core) else -1
    elif r.mode == "suffix":
        return len(r.core) if endsWith(key, r.core) else -1
    else:
        return len(r.core) if contains(key, r.core) else -1


def better(best, r, key):
    points = score(r, key)
    if points > best.points:
        return Best(points=points, winner=r.home, clash=False)
    elif points == best.points and points >= 0 and r.home != best.winner:
        return Best(points=points, winner=best.winner, clash=True)
    else:
        return best


def filed(lang, rules, unit):
    best = foldList(rules, Best(points=-1, winner="", clash=False), lambda acc, r: better(acc, r, unit.key))
    return Node(lang=lang, unit=unit, topic=best.winner, twice=best.clash)


def nodes_of(lang, rules):
    found = units(lang, rules)
    own = filterList(rules, lambda r: r.tongue == lang and r.mark != "~")
    return mapList(found, lambda unit: filed(lang, own, unit))


def idle(r, nodes):
    return not foldList(nodes, False, lambda hit, n: hit or (n.lang == r.tongue and score(r, n.unit.key) >= 0))


def filing_problems(rules, nodes):
    lost = mapList(filterList(nodes, lambda n: n.topic == ""), lambda n: f"{n.lang}: no concept claims {n.unit.key}")
    twice = mapList(filterList(nodes, lambda n: n.twice), lambda n: f"{n.lang}: more than one concept claims {n.unit.key}")
    dead = mapList(filterList(rules, lambda r: idle(r, nodes)), lambda r: f"{r.tongue}: `{r.pattern}` under concept {r.home} matches no node")
    return listConcat(listConcat(lost, twice), dead)


def extension(flavor):
    match flavor:
        case "python":
            return "py"
        case "typescript":
            return "ts"
        case "ml":
            return "ospml"
        case _:
            return "osp"


def prove(index, probe):
    base = f"{OUT}/probes/{index}"
    path = f"{base}.{extension(probe.id)}"
    code = unwrap_or(replace(probe.body, "\\n", NEWLINE), probe.body)
    match writeFile(path, code + NEWLINE):
        case Success():
            status = run(f"{COMPILER} {path} --ast-json --flavor {probe.id} > {base}.json 2> {base}.err")
            said = join(mapList(lines(text(f"{base}.err")), trim), " ")
            return Proof(probe=probe, ok=status == 0, tree=text(f"{base}.json"), note=drop(said, unwrap_or(indexOf(said, ": "), -2) + 2))
        case Error(message=problem):
            return Proof(probe=probe, ok=False, tree="", note=problem)


def proofs(entries):
    probes = filterList(entries, lambda e: startsWith(e.role, "probe-"))
    indices = toList(map(range(0, len(probes)), lambda i: i))
    return mapList(indices, lambda i: prove(i, unwrap_or(listGet(probes, i), Entry(role="", owner="", id="", body=""))))


def kinds(rules, concept, dead):
    mine = filterList(rules, lambda r: r.tongue == "osprey" and r.home == concept and contains(r.pattern, ".") and (r.mark == "!") == dead)
    return mapList(mine, lambda r: drop(r.pattern, unwrap_or(indexOf(r.pattern, "."), 0) + 1))


def shows(proof, kind):
    return proof.ok and contains(proof.tree, f"\"kind\":\"{kind}\"")


def proof_problem(rules, proof):
    wanted = kinds(rules, proof.probe.owner, False)
    label = f"probe {proof.probe.owner}/{proof.probe.id}"
    if proof.ok != (proof.probe.role == "probe-ok"):
        return [f"{label}: Osprey {'accepts' if proof.ok else 'rejects'} it, concepts.txt says the opposite. {proof.note}"]
    elif proof.ok and len(wanted) > 0 and not foldList(wanted, False, lambda hit, k: hit or shows(proof, k)):
        return [f"{label}: its tree holds none of the Osprey nodes the concept names"]
    else:
        return []


def unproven(rules, found, concept):
    mine = filterList(found, lambda p: p.probe.owner == concept)
    missing = filterList(kinds(rules, concept, False), lambda k: not foldList(mine, False, lambda hit, p: hit or shows(p, k)))
    alive = filterList(kinds(rules, concept, True), lambda k: foldList(mine, len(mine) == 0, lambda hit, p: hit or shows(p, k)))
    return listConcat(mapList(missing, lambda k: f"concept {concept}: no probe compiles to the Osprey node {k}"), mapList(alive, lambda k: f"concept {concept}: {k} is marked `!` but a probe compiles to it, or no probe was run"))


def proof_problems(spec, found):
    each = foldList(found, [], lambda acc, p: listConcat(acc, proof_problem(spec.rules, p)))
    concepts = filterList(spec.entries, lambda e: e.role == "concept")
    return foldList(concepts, each, lambda acc, c: listConcat(acc, unproven(spec.rules, found, c.id)))


def quoted(body):
    slashed = unwrap_or(replace(body, "\\", "\\\\"), body)
    escaped = unwrap_or(replace(slashed, "\"", "\\\""), slashed)
    return "\"" + unwrap_or(replace(escaped, NEWLINE, "\\n"), escaped) + "\""


def node_json(n):
    u = n.unit
    return f"{{\"l\":{quoted(n.lang)},\"n\":{quoted(u.name)},\"k\":{quoted(u.form)},\"c\":{quoted(n.topic)},\"at\":{u.at},\"loc\":{u.loc},\"f\":{u.fields},\"r\":[{join(mapList(u.refs, quoted), ',')}]}}"


def proof_json(p):
    code = unwrap_or(replace(p.probe.body, "\\n", NEWLINE), p.probe.body)
    return f"{{\"flavor\":{quoted(p.probe.id)},\"ok\":{'true' if p.ok else 'false'},\"code\":{quoted(code)},\"note\":{quoted(p.note)}}}"


def tag(spec, concept):
    return word(mapList(filterList(spec.entries, lambda e: e.role == "tag" and e.owner == concept), lambda e: e.id), 0)


def status(spec, nodes, concept):
    """native: a live Osprey node exists; lowered: other Osprey nodes carry it; missing: neither."""
    dead = mapList(filterList(spec.rules, lambda r: r.home == concept and r.mark == "!"), lambda r: r.pattern)
    live = filterList(nodes, lambda n: n.lang == "osprey" and n.topic == concept and not listContains(dead, n.unit.key))
    lowered = len(filterList(spec.rules, lambda r: r.home == concept and r.mark == "~")) > 0
    return "native" if len(live) > 0 else ("lowered" if lowered else "missing")


def concept_json(spec, nodes, found, c):
    via = filterList(spec.rules, lambda r: r.home == c.id and r.mark == "~")
    dead = filterList(spec.rules, lambda r: r.home == c.id and r.mark == "!")
    mine = filterList(found, lambda p: p.probe.owner == c.id)
    return f"{{\"id\":{quoted(c.id)},\"f\":{quoted(c.owner)},\"title\":{quoted(c.body)},\"tag\":{quoted(tag(spec, c.id))},\"status\":{quoted(status(spec, nodes, c.id))},\"via\":[{join(mapList(via, lambda r: quoted(r.pattern)), ',')}],\"dead\":[{join(mapList(dead, lambda r: quoted(r.pattern)), ',')}],\"probes\":[{join(mapList(mine, proof_json), ',')}]}}"


def feature_json(spec, f):
    about = filterList(spec.entries, lambda e: e.role == "about" and e.owner == f.id)
    return f"{{\"id\":{quoted(f.id)},\"title\":{quoted(f.body)},\"about\":{quoted(word(mapList(about, lambda e: e.body), 0))}}}"


def data(spec, nodes, found):
    features = mapList(filterList(spec.entries, lambda e: e.role == "feature"), lambda f: feature_json(spec, f))
    concepts = mapList(filterList(spec.entries, lambda e: e.role == "concept"), lambda c: concept_json(spec, nodes, found, c))
    langs = mapList(toList(map(range(0, len(LANGS)), lambda i: i)), lambda i: f"{{\"id\":{quoted(word(LANGS, i))},\"title\":{quoted(word(TITLES, i))},\"model\":{quoted(model(word(LANGS, i)))}}}")
    return f"window.AST_MAP = {{\n\"langs\":[{join(langs, ',')}],\n\"features\":[\n{join(features, ',' + NEWLINE)}],\n\"concepts\":[\n{join(concepts, ',' + NEWLINE)}],\n\"nodes\":[\n{join(mapList(nodes, node_json), ',' + NEWLINE)}]\n}};\n"


def total(nodes, lang, pick):
    return foldList(filterList(nodes, lambda n: n.lang == lang), 0, lambda acc, n: acc + pick(n.unit))


def share(part, whole):
    return "0%" if whole == 0 else f"{(100 * part + whole // 2) // whole}%"


def kind_count(nodes, lang, kind):
    return len(filterList(nodes, lambda n: n.lang == lang and n.unit.form == kind))


def shape_row(nodes, index):
    lang = word(LANGS, index)
    fields = total(nodes, lang, lambda u: u.fields)
    cells = [word(TITLES, index), f"{kind_count(nodes, lang, 'type')}", f"{kind_count(nodes, lang, 'union')}", f"{total(nodes, lang, lambda u: u.variants)}", f"{kind_count(nodes, lang, 'alias')}", f"{total(nodes, lang, lambda u: u.loc)}", f"{fields}", share(total(nodes, lang, lambda u: u.option), fields), share(total(nodes, lang, lambda u: u.lists), fields)]
    return f"| {join(cells, ' | ')} |"


def shape_table(nodes):
    head = "| AST | type | union | union variants | alias | lines | fields | Option fields | List fields |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- |\n"
    return head + join(mapList(toList(map(range(0, len(LANGS)), lambda i: i)), lambda i: shape_row(nodes, i)), NEWLINE)


def cell(spec, nodes, feature, lang):
    concepts = mapList(filterList(spec.entries, lambda e: e.role == "concept" and e.owner == feature), lambda e: e.id)
    mine = filterList(nodes, lambda n: n.lang == lang and listContains(concepts, n.topic))
    return "" if len(mine) == 0 else f"{len(mine)} / {foldList(mine, 0, lambda acc, n: acc + n.unit.loc)}"


def feature_table(spec, nodes):
    head = f"| Feature | {join(TITLES, ' | ')} |\n| --- | --- | --- | --- | --- | --- |\n"
    features = filterList(spec.entries, lambda e: e.role == "feature")
    return head + join(mapList(features, lambda f: f"| {f.body} | {join(mapList(LANGS, lambda lang: cell(spec, nodes, f.id, lang)), ' | ')} |"), NEWLINE)


def listed(spec, nodes, wanted):
    concepts = filterList(spec.entries, lambda e: e.role == "concept" and tag(spec, e.id) == "" and status(spec, nodes, e.id) == wanted)
    return join(mapList(concepts, lambda e: e.body), ", ")


def osprey_notes(spec, nodes):
    return f"- **Osprey has a node for:** {listed(spec, nodes, 'native')}.\n- **Osprey has no node and compiles it to other nodes:** {listed(spec, nodes, 'lowered')}.\n- **Osprey has no node for:** {listed(spec, nodes, 'missing')}."


def between(doc, name, body):
    begin = f"<!-- {name}:begin -->"
    end = f"<!-- {name}:end -->"
    before = word(unwrap_or(split(doc, begin), []), 0)
    after = word(unwrap_or(split(doc, end), []), 1)
    return f"{before}{begin}\n{body}\n{end}{after}" if contains(doc, begin) and contains(doc, end) else doc


def saved(path, body):
    match writeFile(path, body):
        case Success():
            return []
        case Error(message=problem):
            return [f"cannot write {path}: {problem}"]


def build():
    spec = foldList(lines(text(CONCEPTS)), Spec(entries=[], rules=[], feature="", concept="", errors=[]), read)
    nodes = foldList(LANGS, [], lambda acc, lang: listConcat(acc, nodes_of(lang, spec.rules)))
    found = proofs(spec.entries)
    readme = f"{MODELS}/README.md"
    tables = between(between(between(text(readme), "stats", shape_table(nodes)), "features", feature_table(spec, nodes)), "osprey", osprey_notes(spec, nodes))
    problems = listConcat(listConcat(listConcat(spec.errors, filing_problems(spec.rules, nodes)), proof_problems(spec, found)), listConcat(saved(f"{OUT}/data.js", data(spec, nodes, found)), saved(readme, tables)))
    summary = f"{len(nodes)} nodes filed under {len(filterList(spec.entries, lambda e: e.role == 'concept'))} concepts, {len(found)} probes run, {len(problems)} problems"
    return join(listAppend(problems, summary), NEWLINE)


match attempt(build):
    case Success(value=report):
        print(report)
    case Error(message=_):
        print("an arithmetic fault stopped the build, 1 problems")
