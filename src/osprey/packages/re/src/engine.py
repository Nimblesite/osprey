# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Engine
"""The backtracking matcher over a compiled program.

`run` executes the instruction program against a code-point list with CPython's
leftmost-first, greedy/lazy semantics. The matcher is a backtracking VM: `step`
advances the program counter and `backtrack` resumes the most recent `split`
alternative. Alternatives live in an explicit heap list (`frames`), while VM
steps use native recursion; long inputs can exhaust the native stack because
tail-call optimization is not implemented. `endpos` constrains the
accept position: -1 for match/search, the string length for fullmatch, and the
lookbehind position for its fixed-width sub-run. Captures are saved as code
point spans in `saves` (slot 2*i is group i's start, 2*i+1 its end, -1 means
the group did not participate).
"""

from re import Program, Unicode

__all__ = ["run", "Hit"]


class Hit:
    """A successful match: the end position and the capture slots."""
    pos: int
    saves: list[int]
    lastindex: int


class Frame:
    """A backtracking alternative: resume at `pc`/`pos` with these saves."""
    pc: int
    pos: int
    saves: list[int]
    lastindex: int


def run(prog, cps, n, start, endpos):
    """Run the main program from `start`, requiring end at `endpos` (-1 = any).

    # Examples
    ```osprey
    from re import Unicode
    from re import Parser

    def described(result, show):
        match result:
            case Success(value=value):
                return show(value)
            case Error(message=message):
                return "error " + message if message != "" else "no match"

    def same(text):
        return text

    def show():
        cps = Unicode.code_points("ab")
        shown = lambda hit: f"ends at {hit.pos} saves {toString(hit.saves)} lastindex {hit.lastindex}"
        match Parser.compile_pattern("(a)b", 0):
            case Success(value=prog):
                hit = described(run(prog, cps, 2, 0, -1), shown)
                short = described(run(prog, cps, 2, 0, 1), shown)
                elsewhere = described(run(prog, cps, 2, 1, -1), shown)
                print(f"{hit} | {short} | {elsewhere}")
            case Error(message=message):
                print(message)
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ends at 2 saves [-1, -1, 0, 1] lastindex 1 | no match | no match
    ```
"""
    saves = toList(map(range(2 * prog.groups + 2), lambda _: -1))
    return step(prog, cps, n, "match", endpos, 0, start, saves, [], 0)


def code_at(code, pc):
    """Instruction `pc`, or a harmless `match` past the end."""
    return unwrap_or(listGet(code, pc), Program.ins("match"))


def step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex) -> Result[Hit, str]:
    """Advance the VM recursively, preserving the current capture state."""
    ins = code_at(prog.code, pc)
    op = ins.op
    if op == acc_op:
        return backtrack(prog, cps, n, acc_op, endpos, frames) if endpos >= 0 and pos != endpos else Success(value=Hit(pos=pos, saves=saves, lastindex=lastindex))
    elif op == "lit":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, pos < n and lit_hit(ins, Unicode.at(cps, pos)), 1)
    elif op == "any":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, pos < n and any_hit(ins, Unicode.at(cps, pos)), 1)
    elif op == "class":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, pos < n and class_hit(ins, Unicode.at(cps, pos)), 1)
    elif op == "split":
        return step(prog, cps, n, acc_op, endpos, ins.a, pos, saves, listAppend(frames, Frame(pc=ins.b, pos=pos, saves=saves, lastindex=lastindex)), lastindex)
    elif op == "jmp":
        return step(prog, cps, n, acc_op, endpos, ins.a, pos, saves, frames, lastindex)
    elif op == "save":
        return step(prog, cps, n, acc_op, endpos, pc + 1, pos, set_slot(saves, ins.a, pos), frames, intDiv(ins.a, 2) if ins.a % 2 == 1 else lastindex)
    else:
        return assertion_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, ins)


def assertion_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, ins):
    op = ins.op
    if op == "bol":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, bol_hit(ins, cps, pos), 0)
    elif op == "eol":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, eol_hit(ins, cps, n, pos), 0)
    elif op == "a_start":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, pos == 0, 0)
    elif op == "wb":
        return guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, wb_hit(ins, cps, n, pos), 0)
    elif op == "backref":
        return backref_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex)
    elif op == "lookahead":
        return lookahead_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex)
    elif op == "lookbehind" or op == "lookbehind_not":
        return lookbehind_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex)
    elif op == "atomic":
        return atomic_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex)
    else:
        return backtrack(prog, cps, n, acc_op, endpos, frames)


def guarded_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex, matched, width):
    if matched:
        return step(prog, cps, n, acc_op, endpos, pc + 1, pos + width, saves, frames, lastindex)
    else:
        return backtrack(prog, cps, n, acc_op, endpos, frames)


def backtrack(prog, cps, n, acc_op, endpos, frames):
    """Resume the most recent alternative, or fail when none remain."""
    if len(frames) == 0:
        return Error(message="")
    else:
        f = unwrap_or(listGet(frames, len(frames) - 1), Frame(pc=0, pos=0, saves=[], lastindex=0))
        return step(prog, cps, n, acc_op, endpos, f.pc, f.pos, f.saves, drop_last(frames), f.lastindex)


def drop_last(xs):
    """The list without its last element."""
    return toList(map(range(len(xs) - 1), lambda i: unwrap_or(listGet(xs, i), Frame(pc=0, pos=0, saves=[], lastindex=0))))


def set_slot(saves, k, v):
    """`saves` with slot `k` replaced by `v`."""
    return toList(map(range(len(saves)), lambda i: v if i == k else unwrap_or(listGet(saves, i), 0)))


def lit_hit(ins, cp):
    """Whether `cp` matches a literal (with IGNORECASE folding)."""
    if ins.b == 1:
        return cp == ins.a or Unicode.fold_lower(cp) == ins.a or Unicode.fold_upper(cp) == ins.a
    else:
        return cp == ins.a


def any_hit(ins, cp):
    """Whether `cp` matches `.` (newline only when DOTALL)."""
    return ins.a == 1 or cp != 10


def class_hit(ins, cp):
    """Whether `cp` matches a class (negate and IGNORECASE applied)."""
    hit = class_match(ins.ranges, cp, ins.b)
    return not hit if ins.a == 1 else hit


def class_match(ranges, cp, icase):
    """Whether any class piece matches `cp` (or its case folds)."""
    if icase == 1:
        lower = Unicode.fold_lower(cp)
        other = Unicode.next_case(lower)
        folded = piece_hit(ranges, lower, 0) or piece_hit(ranges, Unicode.fold_upper(cp), 0)
        shared = piece_hit(ranges, other, 0) or piece_hit(ranges, Unicode.next_case(other), 0)
        return piece_hit(ranges, cp, 0) or folded or shared
    else:
        return piece_hit(ranges, cp, 0)


def piece_hit(ranges, cp, i):
    """Whether class piece `i` matches `cp`."""
    if i >= len(ranges):
        return False
    else:
        p = unwrap_or(listGet(ranges, i), [0, 0, 0])
        hit = piece_match(unwrap_or(listGet(p, 0), 0), unwrap_or(listGet(p, 1), 0), unwrap_or(listGet(p, 2), 0), cp)
        return hit or piece_hit(ranges, cp, i + 1)


def piece_match(code, lo, hi, cp):
    """One class piece: a range, or a digit/word/space category."""
    if code == 0:
        return cp >= lo and cp <= hi
    elif code == 1:
        return Unicode.is_digit(cp)
    elif code == -1:
        return not Unicode.is_digit(cp)
    elif code == 2:
        return Unicode.is_word(cp)
    elif code == -2:
        return not Unicode.is_word(cp)
    elif code == 3:
        return Unicode.is_space(cp)
    else:
        return not Unicode.is_space(cp)


def bol_hit(ins, cps, pos):
    """Whether `^` matches at `pos`."""
    return pos == 0 or (ins.a == 1 and Unicode.at(cps, pos - 1) == 10)


def eol_hit(ins, cps, n, pos):
    """Whether `$` or `\\Z` matches at `pos`."""
    if pos == n:
        return True
    elif Unicode.at(cps, pos) == 10 and ins.b == 0:
        return ins.a == 1 or pos == n - 1
    else:
        return False


def wb_hit(ins, cps, n, pos):
    """Whether `\\b` (a=1) or `\\B` (a=0) matches at `pos`."""
    before = pos > 0 and Unicode.is_word(Unicode.at(cps, pos - 1))
    after = pos < n and Unicode.is_word(Unicode.at(cps, pos))
    boundary = before != after
    return boundary if ins.a == 1 else not boundary


def backref_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex):
    """A `\\1`-style backreference. A group that has not matched fails it, as
    CPython's `GROUPREF` does."""
    start = Unicode.at(saves, 2 * ins.a)
    end = Unicode.at(saves, 2 * ins.a + 1)
    if start < 0 or end < 0:
        return backtrack(prog, cps, n, acc_op, endpos, frames)
    elif compare_span(cps, n, pos, start, end - start, ins.b):
        return step(prog, cps, n, acc_op, endpos, pc + 1, pos + end - start, saves, frames, lastindex)
    else:
        return backtrack(prog, cps, n, acc_op, endpos, frames)


def compare_span(cps, n, pos, start, left, icase):
    """Whether cps[pos:pos+left] equals cps[start:start+left], case-folded when
    `icase` is 1."""
    if left == 0:
        return True
    elif pos >= n or start >= n:
        return False
    elif same_cp(Unicode.at(cps, pos), Unicode.at(cps, start), icase):
        return compare_span(cps, n, pos + 1, start + 1, left - 1, icase)
    else:
        return False


def same_cp(a, b, icase):
    """Whether two code points are equal, or equal once lowercased under IGNORECASE."""
    return a == b or (icase == 1 and Unicode.fold_lower(a) == Unicode.fold_lower(b))


def fail_assertion(sub, prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex):
    """A negated assertion: fail on a match, continue past it on no match."""
    match sub:
        case Success():
            return backtrack(prog, cps, n, acc_op, endpos, frames)
        case Error:
            return step(prog, cps, n, acc_op, endpos, pc + 1, pos, saves, frames, lastindex)


def pass_assertion(sub, prog, cps, n, acc_op, endpos, pc, pos, frames):
    """A positive assertion: continue past it on a match, else backtrack.
    The sub-pattern's captures carry on past it, as CPython keeps them."""
    match sub:
        case Success(value=value):
            return step(prog, cps, n, acc_op, endpos, pc + 1, pos, value.saves, frames, value.lastindex)
        case Error:
            return backtrack(prog, cps, n, acc_op, endpos, frames)


def lookahead_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex):
    """A `(?=...)` / `(?!...)` assertion (captures propagate)."""
    sub = step(prog, cps, n, "acc", -1, ins.a, pos, saves, [], lastindex)
    if ins.b == 1:
        return fail_assertion(sub, prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex)
    else:
        return pass_assertion(sub, prog, cps, n, acc_op, endpos, pc, pos, frames)


def atomic_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex):
    """An atomic group or possessive repeat: take its first match and drop the
    alternatives inside it, so later failures never re-enter it."""
    match step(prog, cps, n, "acc", -1, ins.a, pos, saves, [], lastindex):
        case Success(value=value):
            return step(prog, cps, n, acc_op, endpos, pc + 1, value.pos, value.saves, frames, value.lastindex)
        case Error:
            return backtrack(prog, cps, n, acc_op, endpos, frames)


def lookbehind_step(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, lastindex):
    """A `(?<=...)` / `(?<!...)` fixed-width assertion; a positive one keeps its captures."""
    negate = 1 if ins.op == "lookbehind_not" else 0
    if pos < ins.b:
        if negate == 1:
            return step(prog, cps, n, acc_op, endpos, pc + 1, pos, saves, frames, lastindex)
        else:
            return backtrack(prog, cps, n, acc_op, endpos, frames)
    else:
        return lookbehind_run(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, negate, lastindex)


def lookbehind_run(prog, cps, n, acc_op, endpos, pc, pos, saves, frames, ins, negate, lastindex):
    """Run the lookbehind sub-pattern against the fixed-width prefix."""
    sub = step(prog, cps, n, "acc", pos, ins.a, pos - ins.b, saves, [], lastindex)
    if negate == 1:
        return fail_assertion(sub, prog, cps, n, acc_op, endpos, pc, pos, saves, frames, lastindex)
    else:
        return pass_assertion(sub, prog, cps, n, acc_op, endpos, pc, pos, frames)
