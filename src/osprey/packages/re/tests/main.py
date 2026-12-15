# osprey: flavor=python
"""@osprey/re's suite: the port against CPython's verdicts.

Every case in `re_expected.Expected` was computed by CPython 3.12's own `re`
(src/osprey/packages/re/oracle/re.cpython) and is string-encoded with `\\x1f` between fields and
`\\x1e` inside a field. Each check below decodes one case and compares the
port's answer with the oracle's, through `testing.Check.strictly` so an
integer fault stops the suite.
"""
from re import Api, Builder, Charset, Engine, Escapes, Flags, Parser, Program, Tables, Unicode, Width
from re_expected import Expected
from testing import Check

SEP = "\x1f"
SEP2 = "\x1e"
COMPILE_ERROR = "compile error"
"""What a pattern the engine refuses compiles to."""

def f(xs, i):
    """Element `i` of a string list, or "" past the end."""
    return unwrap_or(listGet(xs, i), "")


def fields(s):
    """A SEP-joined string as its fields."""
    return unwrap_or(split(s, SEP), [])


def int_of(s):
    """A decimal string as an int."""
    return unwrap_or(parseInt(s), 0)


def run_op(op, pattern, text, flags):
    """The port's match/search/fullmatch verdict for one operation."""
    if op == "match":
        return Api.match(pattern, text, flags)
    elif op == "search":
        return Api.search(pattern, text, flags)
    else:
        return Api.fullmatch(pattern, text, flags)


class Call:
    """The leading fields every regex case carries: its pattern, flags, text and the
    encoded verdict the oracle recorded."""
    pattern: str
    flags: int
    text: str
    enc: list[str]


def call_of(case, start, enc_at):
    """The pattern, flags and text a case carries from `start` on, and the encoded
    verdict at `enc_at` — later for the operations that take a count."""
    return Call(pattern=f(case, start), flags=int_of(f(case, start + 1)), text=f(case, start + 2), enc=fields(f(case, enc_at)))


def ran(tag, detail, result, step):
    """`step` applied to the operation's verdict, or the one failure a refused call reports."""
    match result:
        case Success(value=value):
            return step(value)
        case Error(message=message):
            return [Check.failed(tag, detail + ": " + message)]


def match_case(case):
    """One match/search/fullmatch case: a list of assertions."""
    op = f(case, 0)
    c = call_of(case, 1, 4)
    return ran(op + " " + c.pattern, COMPILE_ERROR, run_op(op, c.pattern, c.text, c.flags),
               lambda value: match_verdict(op, c.pattern, c.text, value, c.enc))


def match_verdict(op, pattern, text, mr, enc):
    """A list of assertions for one match verdict."""
    name = op + " " + pattern + " / " + text
    if f(enc, 0) == "0":
        return [Check.equal(name, mr.kind, "none")]
    elif mr.kind != "some":
        return [Check.failed(name, "expected a match")]
    else:
        return match_body(name, mr.match, enc)


def match_body(name, m, enc):
    """Assertions for a Match's span, groups and named groups."""
    span = [Check.equal(name + ".start", m.start, int_of(f(enc, 1))),
            Check.equal(name + ".end", m.end, int_of(f(enc, 2))),
            Check.equal(name + ".lastindex", Api.lastindex(m), int_of(f(enc, 3)))]
    ng = int_of(f(enc, 4))
    groups = toList(map(range(1, ng + 1), lambda i: group_check(name, m, i, f(enc, 5 + 2 * (i - 1)), f(enc, 6 + 2 * (i - 1)))))
    nn = int_of(f(enc, 5 + 2 * ng))
    named = toList(map(range(1, nn + 1), lambda j: named_check(name, m, enc, ng, j)))
    return listConcat(span, listConcat(groups, named))


def group_check(name, m, i, present, want):
    """One group's text against the oracle."""
    got = Api.group(m, i)
    label = name + ".g" + toString(i)
    match got:
        case Success(value=value):
            return Check.equal(label, value, want) if present == "1" else Check.failed(label + ".none", "unexpected participating group")
        case Error(message=message):
            return Check.failed(label, "expected a participating group: " + message) if present == "1" else Check.equal(label + ".none", message, "")


def named_check(name, m, enc, ng, j):
    """One named group's text against the oracle's groupdict."""
    base = 5 + 2 * ng + 1 + 3 * (j - 1)
    gname = f(enc, base)
    want = f(enc, base + 2)
    gd = Api.groupdict(m, "")
    got = unwrap_or(mapGet(gd, gname), "")
    return Check.equal(name + "." + gname, got, want)


def findall_case(case):
    """One findall case: a list of assertions."""
    c = call_of(case, 0, 3)
    return ran("findall " + c.pattern, COMPILE_ERROR, Api.findall(c.pattern, c.text, c.flags),
               lambda value: findall_verdict(c.pattern, c.text, value, c.enc))


def findall_verdict(pattern, text, fr, enc):
    """Assertions for a FindallResult."""
    name = "findall " + pattern + " / " + text
    kind = f(enc, 0)
    n = int_of(f(enc, 1))
    if kind == "2":
        return [Check.equal(name + ".kind", fr.kind, "rows"), Check.equal(name + ".count", len(fr.rows), n)] + rows_ok(fr, enc, 2, n)
    else:
        return [Check.equal(name + ".kind", fr.kind, "texts"), Check.equal(name + ".count", len(fr.texts), n)] + texts_ok(fr, enc, 2, n, name)


def texts_ok(fr, enc, start, n, name):
    """Assertions for a flat findall text list."""
    return toList(map(range(n), lambda i: Check.equal(name + ".t" + toString(i), unwrap_or(listGet(fr.texts, i), ""), f(enc, start + i))))


def rows_ok(fr, enc, start, n):
    """Assertions for a many-group findall result."""
    return fold(range(n), [], lambda acc, i: listConcat(acc, row_ok(fr, enc, start, i)))


def row_ok(fr, enc, start, i):
    """Assertions for one findall row against its SEP2-encoded pairs."""
    cell = f(enc, start + i)
    pair = unwrap_or(split(cell, SEP2), [])
    ng = intDiv(len(pair), 2)
    got = unwrap_or(listGet(fr.rows, i), [])
    return toList(map(range(ng), lambda g: Check.equal("row" + toString(i) + "g" + toString(g), unwrap_or(listGet(got, g), ""), f(pair, ng + g))))


def finditer_case(case):
    """One finditer case: a list of assertions."""
    c = call_of(case, 0, 3)
    return ran("finditer " + c.pattern, COMPILE_ERROR, Api.finditer(c.pattern, c.text, c.flags),
               lambda value: finditer_verdict(c.pattern, c.text, value, c.enc))


def finditer_verdict(pattern, text, matches, enc):
    """The match count, then each Match's span and groups."""
    n = int_of(f(enc, 0))
    return [Check.equal("finditer " + pattern + " / " + text + ".count", len(matches), n)] + iter_ok(matches, enc, n)


def iter_ok(matches, enc, n):
    """Assertions for each finditer Match's span and groups."""
    return iter_checks(matches, enc, n, 0, 1, [])


def iter_checks(matches, enc, n, i, offset, acc):
    """Consume each variable-length match from the oracle's flat field stream."""
    if i == n:
        return acc
    else:
        ng = int_of(f(enc, offset + 4))
        nn = int_of(f(enc, offset + 5 + 2 * ng))
        end = offset + 6 + 2 * ng + 3 * nn
        checks = iter_match(matches, enc, i, offset, end)
        return iter_checks(matches, enc, n, i + 1, end, listConcat(acc, checks))


def iter_match(matches, enc, i, offset, end):
    """Assertions for one finditer Match against its encoded verdict."""
    m = unwrap_or(listGet(matches, i), Api.Match(start=0, end=0, text="", group_texts=[""], group_set=[False], names=[""], lastindex=0))
    sub = toList(map(range(offset, end), lambda j: f(enc, j)))
    return match_body("finditer" + toString(i), m, sub)


def split_case(case):
    """One split case: a list of assertions."""
    c = call_of(case, 0, 4)
    maxsplit = int_of(f(case, 3))
    return ran("split " + c.pattern, COMPILE_ERROR, Api.split(c.pattern, c.text, maxsplit, c.flags),
               lambda value: split_verdict(c.pattern, c.text, value, c.enc))


def split_verdict(pattern, text, parts, enc):
    """The element count, then each element."""
    n = int_of(f(enc, 0))
    return [Check.equal("split " + pattern + " / " + text + ".count", len(parts), n)] + split_ok(parts, enc, n)


def split_ok(got, enc, n):
    """Assertions for each split element."""
    return toList(map(range(n), lambda i: Check.equal("split" + toString(i), unwrap_or(listGet(got, i), ""), f(unwrap_or(split(f(enc, 1 + i), SEP2), []), 1))))


def sub_case(case):
    """One sub case: a list of assertions."""
    c = call_of(case, 0, 4)
    return ran("sub " + c.pattern, "error", Api.sub(c.pattern, f(case, 1), c.text, int_of(f(case, 3)), c.flags),
               lambda value: [Check.equal("sub " + c.pattern + " / " + c.text, value, f(case, 5))])


def subn_case(case):
    """One subn case: a list of assertions."""
    c = call_of(case, 0, 4)
    return ran("subn " + c.pattern, "error", Api.subn(c.pattern, f(case, 1), c.text, int_of(f(case, 3)), c.flags),
               lambda value: subn_verdict(c.pattern, c.text, value, f(case, 5), int_of(f(case, 6))))


def subn_verdict(pattern, text, value, want, wantn):
    """The replaced text and the replacement count."""
    return [Check.equal("subn " + pattern + " / " + text, value.text, want),
            Check.equal("subn " + pattern + ".n", value.count, wantn)]


def escape_case(case):
    """One escape case: a list of assertions."""
    return [Check.equal("escape " + f(case, 0), Api.escape(f(case, 0)), f(case, 1))]


def op_result(op, pattern, repl, text):
    """The port's verdict for one call, reduced to its failure message ("" when it ran)."""
    if op == "findall":
        return message_of(Api.findall(pattern, text, 0))
    elif op == "finditer":
        return message_of(Api.finditer(pattern, text, 0))
    elif op == "split":
        return message_of(Api.split(pattern, text, 0, 0))
    elif op == "sub":
        return message_of(Api.sub(pattern, repl, text, 0, 0))
    elif op == "subn":
        return message_of(Api.subn(pattern, repl, text, 0, 0))
    else:
        return message_of(run_op(op, pattern, text, 0))


def message_of(result):
    """A refused call's message, or "" for one that ran."""
    match result:
        case Error(message=message):
            return message
        case Success(value=_value):
            return ""


def op_error_case(case):
    """One call CPython refuses: the port must refuse it with CPython's exact message."""
    name = "op_error " + f(case, 0) + " " + f(case, 1) + " / " + f(case, 2)
    return [Check.equal(name, op_result(f(case, 0), f(case, 1), f(case, 2), f(case, 3)), f(case, 4))]


def group_case(case):
    """One `group(m, i)` verdict: the text, an unset group, or CPython's IndexError message."""
    name = "group " + f(case, 0) + " / " + f(case, 1) + " #" + f(case, 2)
    enc = fields(f(case, 3))
    return success_checks(name, Api.search(f(case, 0), f(case, 1), 0),
                          lambda result: group_verdict(name, Api.group(result.match, int_of(f(case, 2))), enc))


def group_verdict(name, got, enc):
    """CPython's None is the port's empty Error; its IndexError is the port's named Error."""
    match got:
        case Success(value=value):
            return [Check.equal(name + ".kind", "1", f(enc, 0)), Check.equal(name + ".text", value, f(enc, 1))]
        case Error(message=message):
            want = "" if f(enc, 0) == "0" else f(enc, 1)
            return [Check.equal(name + ".kind", "error" if message != "" else "0", f(enc, 0)), Check.equal(name + ".message", message, want)]


def error_case(case):
    """One compile-error case: the port must return CPython's exact message."""
    pattern = f(case, 0)
    match Api.compile(pattern, int_of(f(case, 1))):
        case Error(message=message):
            return [Check.equal("error " + pattern, message, f(case, 2))]
        case Success(value=_value):
            return [Check.failed("error " + pattern, "compiled but should fail")]


def cases_for(constant, check):
    """Every case of one constant, flattened into assertions."""
    return fold(range(len(constant)), [], lambda acc, i: listConcat(acc, check(unwrap_or(listGet(constant, i), []))))


def instruction_text(code):
    """Instruction addresses pin fragment relocation independently of matching."""
    return join(mapList(code, lambda ins: f"{ins.op}:{ins.a}:{ins.b}"), ";")


def builder_cases():
    body = [Program.ins_lit(97, 0)]
    return [
        Check.equal("builder.plus.targets", instruction_text(Builder.repeat_frag(body, 1, -1, True)), "lit:97:0;split:2:4;lit:97:0;jmp:1:0"),
        Check.equal("builder.alt.targets", instruction_text(Builder.alt_frag(body, body)), "split:1:3;lit:97:0;jmp:4:0;lit:97:0"),
        Check.equal("builder.count.targets", instruction_text(Builder.repeat_frag(body, 2, 3, True)), "lit:97:0;lit:97:0;split:3:4;lit:97:0"),
        Check.equal("builder.sub_run_frag", instruction_text(Builder.sub_run_frag("atomic", body, 0)), "atomic:2:0;jmp:4:0;lit:97:0;acc:0:0"),
        Check.equal("builder.sub_run_frag.nested", instruction_text(Builder.sub_run_frag("lookahead", Builder.repeat_frag(body, 0, -1, True), 1)), "lookahead:2:1;jmp:6:0;split:3:5;lit:97:0;jmp:2:0;acc:0:0"),
        Check.equal("builder.sub_run_frag.empty", instruction_text(Builder.sub_run_frag("lookbehind", [], 0)), "lookbehind:2:0;jmp:3:0;acc:0:0"),
    ]


def unicode_cases():
    cps = Unicode.code_points("Aé😀")
    return [
        Check.ints_equal("unicode.code_points", cps, [65, 233, 128512]),
        Check.equal("unicode.text_of", Unicode.text_of(cps, 1, 3), "é😀"),
        Check.equal("unicode.at", Unicode.at(cps, 2), 128512),
        Check.equal("unicode.at_str", Unicode.at_str(["é"], 0), "é"),
        Check.equal("unicode.utf8_of", Unicode.utf8_of(128512), "😀"),
        Check.equal("unicode.fold_lower", Unicode.fold_lower(65), 97),
        Check.equal("unicode.fold_upper", Unicode.fold_upper(97), 65),
        Check.equal("unicode.is_digit", Unicode.is_digit(1633), True),
        Check.equal("unicode.is_word", Unicode.is_word(26085), True),
        Check.equal("unicode.is_space", Unicode.is_space(160), True),
        Check.equal("unicode.is_newline", Unicode.is_newline(10), True),
        Check.equal("unicode.non_digit", Unicode.is_digit(65), False),
    ]


def ring_closes(pair):
    """Whether the shared-uppercase ring through `pair` returns to its start."""
    start = Unicode.at(pair, 0)
    second = Unicode.next_case(Unicode.at(pair, 1))
    return Unicode.at(pair, 1) != start and (second == start or Unicode.next_case(second) == start)


def next_case_cases():
    """The rings of two and three in CPython's `_casefix`, and a letter in none."""
    open_rings = fold(range(len(Tables.NEXT_CASE)), 0, lambda n, i: n if ring_closes(unwrap_or(listGet(Tables.NEXT_CASE, i), [])) else n + 1)
    return [
        Check.equal("tables.NEXT_CASE.pairs", len(Tables.NEXT_CASE), 50),
        Check.equal("tables.NEXT_CASE.open_rings", open_rings, 0),
        Check.ints_equal("unicode.next_case.pair", [Unicode.next_case(115), Unicode.next_case(383)], [383, 115]),
        Check.ints_equal("unicode.next_case.three", [Unicode.next_case(837), Unicode.next_case(953), Unicode.next_case(8126)], [953, 8126, 837]),
        Check.ints_equal("unicode.next_case.alone", [Unicode.next_case(97), Unicode.next_case(83), Unicode.next_case(0)], [97, 83, 0]),
    ]


def table_cases():
    return [
        Check.equal("tables.DIGITS", Unicode.in_ranges(Tables.DIGITS, 1633), True),
        Check.equal("tables.WORDS", Unicode.in_ranges(Tables.WORDS, 26085), True),
        Check.equal("tables.SPACES", Unicode.in_ranges(Tables.SPACES, 160), True),
        Check.ints_equal("tables.LOWER", unwrap_or(listGet(Tables.LOWER, 0), []), [65, 97]),
        Check.ints_equal("tables.UPPER", unwrap_or(listGet(Tables.UPPER, 0), []), [97, 65]),
    ]


def program_cases():
    lit = Program.Ins(op="lit", a=97, b=0, ranges=[])
    jump = Program.ins_a("jmp", 0)
    return [
        Check.equal("program.concat", instruction_text(Program.concat([lit], [jump])), "lit:97:0;jmp:1:0"),
        Check.equal("program.shift", instruction_text(Program.shift([Program.ins_ab("split", 1, 2)], 3)), "split:4:5"),
        Check.equal("program.append_match", instruction_text(Program.append_match([lit])), "lit:97:0;match:0:0"),
        Check.equal("charset.cat_code", Charset.cat_code(100), 1),
        Check.equal("charset.cat_code_none", Charset.cat_code(65), 0),
        Check.equal("flags.is_alpha", Flags.is_alpha(97), True),
        Check.equal("flags.is_alpha_digit", Flags.is_alpha(48), False),
        Check.equal("program.pair_value", Program.pair_value([7, 9]), 7),
        Check.equal("program.pair_next", Program.pair_next([7, 9], 0), 9),
        Check.equal("program.pair_next_fallback", Program.pair_next([7], 4), 4),
        Check.equal("program.read_name", Program.read_name([97, 98, 62, 99], 0, 4, 62).name, "ab"),
        Check.equal("program.read_name_next", Program.read_name([97, 98, 62, 99], 0, 4, 62).next, 2),
        Check.equal("program.ins_class", instruction_text([Program.ins_class(1, 0, [Program.range_piece(97, 122)])]), "class:1:0"),
        Check.ints_equal("program.range_piece", Program.range_piece(97, 122), [0, 97, 122]),
        Check.ints_equal("program.cat_piece", Program.cat_piece(-2), [-2, 0, 0]),
        Check.equal("program.at", Program.at([], 0), 0),
        Check.equal("program.has", Program.has(10, Program.I_BIT), True),
        Check.equal("program.add_bit", Program.add_bit(2, Program.M_BIT), 10),
        Check.equal("program.drop_bits", Program.drop_bits(10, Program.I_BIT), 8),
    ]


def flag_cases():
    flags = [Api.IGNORECASE, Api.MULTILINE, Api.DOTALL, Api.VERBOSE, Api.I, Api.M, Api.S, Api.X]
    bits = [Program.I_BIT, Program.M_BIT, Program.S_BIT, Program.X_BIT]
    scanned = Flags.scan_global_flags(Unicode.code_points("(?im)a"), 0, 6, 0)
    return listConcat([
        Check.ints_equal("api.flags", flags, [2, 8, 16, 64, 2, 8, 16, 64]),
        Check.ints_equal("program.flags", bits, [2, 8, 16, 64]),
        Check.ints_equal("flags.scan_global_flags", scanned, [10, 5]),
        Check.equal("flags.flag_bit", Flags.flag_bit(120), 64),
        Check.ints_equal("flags.LOCALE_FLAG", [Flags.LOCALE_FLAG, Flags.flag_bit(Flags.LOCALE_FLAG)], [76, 0]),
    ], success_checks("flags.parse_flag_group", Flags.parse_flag_group(Unicode.code_points("(?i:a)"), 0, 6), flag_group_checks))


def flag_group_checks(value):
    want = Flags.FlagGroup(kind="scoped", add=2, dele=0, next=4)
    return [Check.equal("flags.kind", value.kind, want.kind), Check.equal("flags.next", value.next, want.next), Check.equal("flags.add", value.add, want.add), Check.equal("flags.dele", value.dele, want.dele)]


def success_checks(name, result, checks):
    match result:
        case Success(value=value):
            return checks(value)
        case Error(message=message):
            return [Check.failed(name, message)]


def reference_text(gid, behind, flags):
    """What `group_ref` makes of group `gid`, with group 1 closed and 2 open."""
    gs = Program.GState(names={}, count=2, group_names=["", "", ""], widths={"1": 1}, behind=behind)
    match Escapes.group_ref(gs, gid, 6, 8, flags):
        case Success(value=value):
            return instruction_text(value.frag) + f" next {value.next} groups {value.gs.count}"
        case Error(message=message):
            return message


def reference_cases():
    """`group_ref` and `valid_name` over every state they tell apart."""
    names = mapList(["year", "_1", "A9_z", "1st", "a-b", "", "a b", "é"], lambda name: toString(Parser.valid_name(name)))
    return [
        Check.equal("escapes.group_ref.closed", reference_text(1, -1, 0), "backref:1:0 next 8 groups 2"),
        Check.equal("escapes.group_ref.ignorecase", reference_text(1, -1, Program.I_BIT), "backref:1:1 next 8 groups 2"),
        Check.equal("escapes.group_ref.open", reference_text(2, -1, 0), "cannot refer to an open group at position 6"),
        Check.equal("escapes.group_ref.before_lookbehind", reference_text(1, 1, 0), "backref:1:0 next 8 groups 2"),
        Check.equal("escapes.group_ref.same_lookbehind", reference_text(1, 0, 0), "cannot refer to group defined in the same lookbehind subpattern at position 8"),
        Check.equal("parser.valid_name", join(names, " "), "true true true false false false false false"),
    ]


def parser_cases():
    gs = Program.GState(names={}, count=0, group_names=[""], widths={}, behind=-1)
    escaped = success_checks("escapes.parse_escape", Escapes.parse_escape([92, 100], 0, 2, 0, gs), parsed_escape_checks)
    literal = [Check.equal("escapes.lit_frag", instruction_text([Escapes.lit_frag(97, 0)]), "lit:97:0"), Check.equal("escapes.cat_frag", instruction_text([Escapes.cat_frag(1)]), "class:0:0")]
    compiled = success_checks("parser.compile_pattern", Parser.compile_pattern("a", 0), compiled_checks)
    return listConcat(listConcat(escaped, literal), compiled)


def parsed_escape_checks(value):
    want = Program.PRes(frag=[Program.ins_class(0, 0, [Program.cat_piece(1)])], next=2, gs=Program.GState(names={}, count=0, group_names=[""], widths={}, behind=-1))
    name = Program.NameRead(name="digit", next=2)
    return [Check.equal("escapes.fragment", instruction_text(value.frag), instruction_text(want.frag)), Check.equal("escapes.next", value.next, name.next), Check.equal("escapes.groups", value.gs.count, want.gs.count)]


def compiled_checks(prog):
    pat = Api.Pattern(prog=prog, pattern="a", flags=0)
    none = Api.MatchResult(kind="none", match=Api.Match(start=0, end=0, text="", group_texts=[""], group_set=[False], names=[""], lastindex=0))
    subn = Api.SubnResult(text="x", count=1)
    return listConcat([
        Check.equal("parser.literal", instruction_text(pat.prog.code), "lit:97:0;match:0:0"),
        Check.equal("program.groups_len", Program.groups_len(prog), 2),
        Check.equal("api.MatchResult", none.kind, "none"),
        Check.equal("api.SubnResult", subn.count, 1),
        Check.equal("api.purge", Api.purge(), 0),
    ], success_checks("engine.run", Engine.run(prog, [97], 1, 0, -1), hit_checks))


def hit_checks(value):
    want = Engine.Hit(pos=1, saves=[-1, -1], lastindex=0)
    return [Check.equal("engine.Hit.pos", value.pos, want.pos), Check.equal("engine.Hit.lastindex", value.lastindex, want.lastindex), Check.ints_equal("engine.Hit.saves", value.saves, want.saves)]


def charset_cases():
    decoded = success_checks("charset.escape_cp", Charset.escape_cp([92, 110], 0, 2), lambda value: [Check.ints_equal("charset.newline", value, [10, 2])])
    parsed = success_checks("charset.parse_class", Charset.parse_class([91, 97, 93], 0, 3, 0), lambda value: [Check.equal("charset.class.next", value.next, 3), Check.equal("charset.class.code", instruction_text([value.ins]), "class:0:0")])
    return listConcat(listConcat(decoded, parsed), [
        Check.ints_equal("charset.parse_hex", Charset.parse_hex([52, 49], 0, 2, 2), [65, 2, 2]),
        Check.equal("charset.single_cp", Charset.single_cp([[0, 97, 97]]), 97),
        Check.equal("charset.is_octal.before_zero", Charset.is_octal(47), False),
        Check.equal("charset.is_octal.zero", Charset.is_octal(48), True),
        Check.equal("charset.is_octal.three", Charset.is_octal(51), True),
        Check.equal("charset.is_octal.seven", Charset.is_octal(55), True),
        Check.equal("charset.is_octal.eight", Charset.is_octal(56), False),
        Check.equal("charset.is_octal.non_ascii_digit", Charset.is_octal(1632), False),
        Check.equal("width.frag_width", Width.frag_width([Program.ins_lit(97, 0), Program.ins_lit(98, 0)], {}), 2),
    ])


def helper_cases():
    return listConcat(listConcat(unicode_cases(), table_cases()), listConcat(listConcat(program_cases(), flag_cases()), listConcat(listConcat(parser_cases(), reference_cases()), listConcat(charset_cases(), next_case_cases()))))


def semantic_span(name, pattern, text, start, end):
    """The CPython reference matches these patterns at the stated spans."""
    return success_checks(name, Api.search(pattern, text, 0), lambda result: [Check.equal(name + ".kind", result.kind, "some"), Check.ints_equal(name + ".span", Api.span(result.match), [start, end])])


def lookbehind_cases():
    """Fixed-width alternatives, escapes, named groups and zero-width assertions."""
    return foldList([
        semantic_span("width.alternatives", "(?<=([a-b]{2}|cd))x", "abx", 2, 3),
        semantic_span("width.escape", "(?<=\\d{2})x", "12x", 2, 3),
        semantic_span("width.named_lookahead", "(?<=(?P<p>a)(?:b)(?=x)(?#width))x", "abx", 2, 3),
        semantic_span("flags.verbose_octal", "(?x) [\\101-\\103] # comment\n (?#inline) (?i:a) (?-i:b)", "AAb", 0, 3),
        semantic_span("charset.literal_escape", "[\\t\\n]", "\t", 0, 1),
        semantic_span("width.nested_lookahead", "(?<=ab(?=x))x", "abx", 2, 3),
        semantic_span("charset.octal_range", "[\\101-\\103]", "B", 0, 1),
        semantic_span("charset.single_octal", "[\\7]", Unicode.utf8_of(7), 0, 1),
    ], [], listConcat)


def octal_errors():
    cases = [["[\\400]", "0", "octal escape value \\400 outside of range 0-0o377 at position 1"], ["[\\777]", "0", "octal escape value \\777 outside of range 0-0o377 at position 1"]]
    return cases_for(cases, error_case)


def group_default_checks(result):
    return [Check.equal("api.optional_match", result.kind, "some"), Check.equal("api.groups_default", join(Api.groups(result.match, "missing"), ","), "a,missing")]


def invalid_sub_pattern():
    match Api.sub("[", "", "abc", 0, 0):
        case Error(message=message):
            return [Check.equal("api.sub_invalid_pattern", message, "unterminated character set at position 0")]
        case Success(value=_):
            return [Check.failed("api.sub_invalid_pattern", "accepted invalid pattern")]


def capture_api_cases():
    groups = success_checks("api.groups", Api.search("(a)(b)?", "a", 0), group_default_checks)
    replacement = success_checks("api.numeric_template", Api.sub("(a)", "[\\g<1>]", "a a", 0, 0), lambda value: [Check.equal("api.numeric_template", value, "[a] [a]")])
    return listConcat(listConcat(groups, replacement), invalid_sub_pattern())


def all_cases():
    """Every assertion, grouped by operation."""
    helpers = listConcat(helper_cases(), listConcat(lookbehind_cases(), capture_api_cases()))
    matches = listConcat(listConcat(builder_cases(), helpers), cases_for(Expected.MATCH, match_case))
    findalls = cases_for(Expected.FINDALL, findall_case)
    finditers = cases_for(Expected.FINDITER, finditer_case)
    splits = cases_for(Expected.SPLIT, split_case)
    subs = cases_for(Expected.SUB, sub_case)
    subns = cases_for(Expected.SUBN, subn_case)
    escapes = cases_for(Expected.ESCAPE, escape_case)
    errors = listConcat(listConcat(cases_for(Expected.ERRORS, error_case), octal_errors()),
                        listConcat(cases_for(Expected.OP_ERRORS, op_error_case), cases_for(Expected.GROUPS, group_case)))
    return listConcat(listConcat(listConcat(matches, findalls), listConcat(finditers, splits)), listConcat(listConcat(subs, subns), listConcat(escapes, errors)))


def main():
    return Check.run(all_cases)
