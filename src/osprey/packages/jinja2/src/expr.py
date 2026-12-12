# osprey: flavor=python
# osprey: namespace=jinja2
# osprey: module=Expr
"""The expression engine: tokenizes a Jinja expression and evaluates it over an
`Env`, with Jinja 3.1.6 operator precedence, short-circuiting `and`/`or` that
return their operands, `is` tests, `|` filters and string/dict method calls.

Filters, tests and methods live in `Filters`; this module parses and dispatches.
"""

from jinja2.Value import halt, map_indexed
from jinja2 import Value as V
from jinja2 import Filters as F
from jinja2 import Render as R

__all__ = ["eval_expr", "type_name"]


class Tok:
    """One lexed expression token."""
    kind: str
    sval: str
    ival: int
    fval: float


class P:
    """An evaluation position: the value and the next token index."""
    value: V.Value
    next: int


class T:
    """A scan step: the token and the next byte index."""
    tok: Tok
    next: int


class Args:
    """A parsed argument list."""
    args: list[V.Value]
    kwargs: list[V.KwVal]
    next: int
    error: str


def end_tok():
    """The end-of-input token."""
    return Tok(kind="end", sval="", ival=0, fval=0.0)


def tok(toks, i):
    """Token `i`, or end-of-input past the list."""
    return unwrap_or(listGet(toks, i), end_tok())


def is_op(t, s):
    """Whether `t` is operator `s`."""
    return t.kind == "op" and t.sval == s


def is_name(t, s):
    """Whether `t` is the name `s`."""
    return t.kind == "name" and t.sval == s


def byte(s, i):
    """The byte at `i`, or 0 past the end."""
    return unwrap_or(byteAt(s, i), 0)


def is_digit(b):
    """Whether byte `b` is an ASCII digit."""
    return b >= 48 and b <= 57


def is_ident_start(b):
    """Whether byte `b` can start an identifier."""
    return (b >= 97 and b <= 122) or (b >= 65 and b <= 90) or b == 95


def is_ident_char(b):
    """Whether byte `b` can continue an identifier."""
    return is_ident_start(b) or is_digit(b)


def is_ws(b):
    """Whether byte `b` is expression whitespace."""
    return b == 32 or b == 9 or b == 10 or b == 13


def tokenize(s):
    """Tokenize an expression string."""
    return tokenize_from(s, 0, [])


def tokenize_from(s, i, acc):
    """The tokenizing scan."""
    if i >= length(s):
        return listAppend(acc, end_tok())
    else:
        b = byte(s, i)
        if is_digit(b):
            t = scan_number(s, i)
            return tokenize_from(s, t.next, listAppend(acc, t.tok))
        elif is_ident_start(b):
            t = scan_ident(s, i)
            return tokenize_from(s, t.next, listAppend(acc, t.tok))
        elif b == 34 or b == 39:
            t = scan_string(s, i, b)
            return tokenize_from(s, t.next, listAppend(acc, t.tok))
        elif is_ws(b):
            return tokenize_from(s, i + 1, acc)
        else:
            t = scan_op(s, i)
            return tokenize_from(s, t.next, listAppend(acc, t.tok))


def run_while(s, j, pred):
    """The first byte from `j` that fails `pred`."""
    if pred(byte(s, j)):
        return run_while(s, j + 1, pred)
    else:
        return j


def digits(s, j):
    """Consume ASCII digits from `j`."""
    return run_while(s, j, is_digit)


def is_exp_byte(b):
    """Whether a byte is an `e`/`E` exponent marker."""
    return b == 101 or b == 69


def exponent(s, j):
    """Consume an `e`/`E` exponent from `j` (at the `e`)."""
    return digits(s, exp_mantissa(s, j + 1))


def exp_mantissa(s, k):
    """The first mantissa digit after an exponent sign, if any."""
    if byte(s, k) == 43 or byte(s, k) == 45:
        return k + 1
    else:
        return k


class Num:
    """A scanned number: its end byte and whether it was a float."""
    end: int
    is_f: bool


def scan_num(s, i):
    """Scan the number starting at `i`, reporting its end and floatness."""
    j = digits(s, i)
    if byte(s, j) == 46 and is_digit(byte(s, j + 1)):
        k = digits(s, j + 1)
        return exponent_or(s, k, True)
    elif is_exp_byte(byte(s, j)):
        return Num(end=exponent(s, j), is_f=True)
    else:
        return Num(end=j, is_f=False)


def exponent_or(s, k, is_f):
    """Whether an exponent follows at `k`, extending the number."""
    if is_exp_byte(byte(s, k)):
        return Num(end=exponent(s, k), is_f=True)
    else:
        return Num(end=k, is_f=is_f)


def scan_number(s, i):
    """A number token at `i`."""
    n = scan_num(s, i)
    text = unwrap_or(substring(s, i, n.end), "0")
    if n.is_f:
        return T(tok=Tok(kind="float", sval="", ival=0, fval=unwrap_or(parseFloat(text), 0.0)), next=n.end)
    else:
        return T(tok=Tok(kind="int", sval="", ival=unwrap_or(parseInt(text), 0), fval=0.0), next=n.end)


def scan_ident(s, i):
    """An identifier token at `i`."""
    j = ident_end(s, i)
    return T(tok=Tok(kind="name", sval=unwrap_or(substring(s, i, j), ""), ival=0, fval=0.0), next=j)


def ident_end(s, j):
    """The byte after the identifier starting at `j`."""
    return run_while(s, j, is_ident_char)


def scan_string(s, i, quote):
    """A string literal at `i` (the opening quote), decoded, and the byte after it.
    One fold over the body's bytes, so a long literal costs no stack."""
    st = fold(range(length(s) - i - 1), Text(pos=i + 1, acc="", done=False), lambda state, _k: string_step(s, state, quote))
    return T(tok=Tok(kind="string", sval=st.acc, ival=0, fval=0.0), next=st.pos)


def string_step(s, st, quote):
    """Decode one byte of a string body: a codepoint, an escape, or the closing quote."""
    if st.done:
        return st
    else:
        c = byte(s, st.pos)
        if c == quote:
            return Text(pos=st.pos + 1, acc=st.acc, done=True)
        elif c == 92:
            return Text(pos=st.pos + 2, acc=st.acc + escaped(byte(s, st.pos + 1), s, st.pos + 1), done=False)
        else:
            cp = unwrap_or(codePointAt(s, st.pos), c)
            return Text(pos=st.pos + unwrap_or(codePointWidth(cp), 1), acc=st.acc + unwrap_or(fromCodePoint(cp), ""), done=False)


def escaped(e, s, at_byte):
    """The character one backslash escape spells."""
    if e == 110:
        return "\n"
    elif e == 114:
        return "\r"
    elif e == 116:
        return "\t"
    elif e == 98:
        return "\b"
    elif e == 102:
        return "\f"
    elif e == 118:
        return "\x0b"
    elif e == 92:
        return "\\"
    elif e == 39:
        return "'"
    elif e == 34:
        return "\""
    else:
        return unwrap_or(substring(s, at_byte, at_byte + 1), "")


def scan_op(s, i):
    """An operator token at `i` (longest match first)."""
    two = unwrap_or(substring(s, i, i + 2), "")
    if two == "//" or two == "==" or two == "!=" or two == ">=" or two == "<=" or two == "**":
        return T(tok=Tok(kind="op", sval=two, ival=0, fval=0.0), next=i + 2)
    else:
        one = unwrap_or(substring(s, i, i + 1), "")
        return T(tok=Tok(kind="op", sval=one, ival=0, fval=0.0), next=i + 1)


def eval_expr(s, env):
    """Evaluate the whole expression string over `env`.

    # Examples
    ```osprey
    from jinja2 import Value
    def show():
        ctx = {"name": Value.text("ada"), "ok": Value.bool_(True), "a": Value.int_(1), "c": Value.int_(2)}
        env = Value.Env(frames=[ctx], macros=[])
        print(f"{Value.concat_text(eval_expr(\"1 + 2 * 3\", env))} {Value.concat_text(eval_expr(\"name | upper\", env))} {Value.concat_text(eval_expr(\"a if ok else c\", env))} [{eval_expr(\"1 +\", env).sval}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    7 ADA 1 [unexpected token `` in expression]
    ```
    """
    toks = tokenize(s)
    p = eval_condexpr(toks, 0, env)
    if tok(toks, p.next).kind != "end":
        return halt("unexpected token `" + tok(toks, p.next).sval + "` in expression")

    else:
        return p.value


def eval_condexpr(toks, i, env):
    """`a if c else b` (loosest precedence)."""
    p1 = eval_or(toks, i, env)
    if is_name(tok(toks, p1.next), "if"):
        test = eval_or(toks, p1.next + 1, env)
        if is_name(tok(toks, test.next), "else"):
            other = eval_condexpr(toks, test.next + 1, env)
            return P(value=p1.value if V.truthy(test.value) else other.value, next=other.next)
        else:
            return P(value=halt("expected 'else' in conditional expression"), next=test.next)

    else:
        return p1


def eval_or(toks, i, env):
    """`a or b`: the first truthy operand, or the last."""
    return eval_short(toks, i, env, "or", eval_and, True)


def eval_and(toks, i, env):
    """`a and b`: the first falsy operand, or the last."""
    return eval_short(toks, i, env, "and", eval_not, False)


def eval_short(toks, i, env, word, operand, keep_truthy):
    """`operand (word operand)*`, keeping the left operand when its truthiness
    equals `keep_truthy` and the last otherwise."""
    p = operand(toks, i, env)
    if is_name(tok(toks, p.next), word):
        q = eval_short(toks, p.next + 1, env, word, operand, keep_truthy)
        return P(value=p.value if V.truthy(p.value) == keep_truthy else q.value, next=q.next)
    else:
        return p


def eval_not(toks, i, env):
    """`not x`."""
    if is_name(tok(toks, i), "not"):
        p = eval_not(toks, i + 1, env)
        return P(value=V.bool_(not V.truthy(p.value)), next=p.next)
    else:
        return eval_compare(toks, i, env)


def eval_compare(toks, i, env):
    """`a == b`, `a < b`, `a in b`, `a not in b`, left-to-right."""
    p = eval_math1(toks, i, env)
    return compare_chain(toks, p.next, env, p.value)


def compare_chain(toks, i, env, left):
    """Collect comparison operands."""
    t = tok(toks, i)
    if is_op(t, "==") or is_op(t, "!=") or is_op(t, "<") or is_op(t, "<=") or is_op(t, ">") or is_op(t, ">=") or is_name(t, "in"):
        q = eval_math1(toks, i + 1, env)
        return compare_chain(toks, q.next, env, compare_op(t, left, q.value))
    elif is_name(t, "not") and is_name(tok(toks, i + 1), "in"):
        q = eval_math1(toks, i + 2, env)
        return compare_chain(toks, q.next, env, V.bool_(not V.contains(q.value, left)))
    else:
        return P(value=left, next=i)


def le(left, right):
    """`left <= right`."""
    return V.less(left, right) or V.equal(left, right)


def compare_op(t, a, b):
    """One comparison operator."""
    if is_op(t, "=="):
        return V.bool_(V.equal(a, b))
    elif is_op(t, "!="):
        return V.bool_(not V.equal(a, b))
    elif is_op(t, ">") or is_op(t, ">="):
        return ordered(t, b, a)
    elif is_op(t, "<") or is_op(t, "<="):
        return ordered(t, a, b)
    else:
        return V.bool_(V.contains(b, a))


def ordered(t, low, high):
    """`low < high`, or `<=` when `t` is spelled with `=`."""
    return V.bool_(le(low, high) if is_op(t, "<=") or is_op(t, ">=") else V.less(low, high))


def eval_math1(toks, i, env):
    """`a + b`, `a - b`."""
    return eval_binary(toks, i, env, eval_concat, lambda t: is_op(t, "+") or is_op(t, "-"))


def eval_concat(toks, i, env):
    """`a ~ b`: string concatenation with coercion."""
    return eval_binary(toks, i, env, eval_math2, lambda t: is_op(t, "~"))


def eval_math2(toks, i, env):
    """`a * b`, `a / b`, `a // b`, `a % b`."""
    return eval_binary(toks, i, env, eval_unary, lambda t: is_op(t, "*") or is_op(t, "/") or is_op(t, "//") or is_op(t, "%"))


def eval_binary(toks, i, env, operand, accepts):
    """Parse the first operand and fold one left-associative precedence level."""
    p = operand(toks, i, env)
    return binary_chain(toks, p.next, env, p.value, operand, accepts)


def binary_chain(toks, i, env, left, operand, accepts):
    """Every arithmetic level advances through exactly the operand it parsed."""
    t = tok(toks, i)
    if accepts(t):
        q = operand(toks, i + 1, env)
        return binary_chain(toks, q.next, env, arithmetic_value(t.sval, left, q.value), operand, accepts)
    else:
        return P(value=left, next=i)


def arithmetic_value(op, a, b):
    """Apply one already accepted arithmetic or concatenation operator."""
    match op:
        case "+":
            return add(a, b)
        case "-":
            return sub(a, b)
        case "*":
            return mul(a, b)
        case "/":
            return truediv(a, b)
        case "//":
            return floordiv(a, b)
        case "%":
            return mod(a, b)
        case "~":
            return V.text(V.concat_text(a) + V.concat_text(b))
        case _:
            return halt("unsupported arithmetic operator")


def eval_unary(toks, i, env):
    """Unary `-`/`+`, then postfix and filter/test."""
    t = tok(toks, i)
    if is_op(t, "-"):
        p = eval_unary_no_filter(toks, i + 1, env)
        v = neg(p.value)
        p2 = eval_postfix(toks, p.next, env, v)
        return eval_filter(toks, p2.next, env, p2.value)
    elif is_op(t, "+"):
        p = eval_unary_no_filter(toks, i + 1, env)
        p2 = eval_postfix(toks, p.next, env, p.value)
        return eval_filter(toks, p2.next, env, p2.value)
    else:
        p = eval_primary(toks, i, env)
        p2 = eval_postfix(toks, p.next, env, p.value)
        return eval_filter(toks, p2.next, env, p2.value)


def eval_unary_no_filter(toks, i, env):
    """Unary minus/plus without the filter level (Jinja's `Neg` operand)."""
    t = tok(toks, i)
    if is_op(t, "-"):
        p = eval_unary_no_filter(toks, i + 1, env)
        return P(value=neg(p.value), next=p.next)
    elif is_op(t, "+"):
        return eval_unary_no_filter(toks, i + 1, env)
    else:
        p = eval_primary(toks, i, env)
        return eval_postfix(toks, p.next, env, p.value)


def eval_primary(toks, i, env):
    """A literal, name, parenthesised expression, list or dict."""
    t = tok(toks, i)
    if t.kind == "int":
        return P(value=V.int_(t.ival), next=i + 1)
    elif t.kind == "float":
        return P(value=V.float_(t.fval), next=i + 1)
    elif t.kind == "string":
        return P(value=V.text(t.sval), next=i + 1)
    elif t.kind == "name":
        if t.sval == "true" or t.sval == "True" or t.sval == "false" or t.sval == "False":
            return P(value=V.bool_(t.sval == "true" or t.sval == "True"), next=i + 1)
        elif t.sval == "none" or t.sval == "None":
            return P(value=V.none(), next=i + 1)
        elif is_global(t.sval):
            return P(value=V.func(t.sval), next=i + 1)
        else:
            return P(value=V.lookup(env, t.sval), next=i + 1)
    elif is_op(t, "("):
        return eval_paren(toks, i, env)
    elif is_op(t, "["):
        return eval_list(toks, i, env)
    elif is_op(t, "{"):
        return eval_dict(toks, i, env)
    else:
        return P(value=halt("unexpected token `" + t.sval + "` in expression"), next=i + 1)



def is_global(name):
    """Whether `name` is a built-in function, not a context lookup."""
    return name == "raise_exception" or name == "namespace" or name == "dict" or name == "range" or name == "strftime_now"


def eval_paren(toks, i, env):
    """A parenthesised expression, or a parenthesised tuple of them."""
    p = eval_condexpr(toks, i + 1, env)
    if is_op(tok(toks, p.next), ","):
        return paren_tail(toks, p.next, env, [p.value])
    elif is_op(tok(toks, p.next), ")"):
        return P(value=p.value, next=p.next + 1)
    else:
        return P(value=halt("expected ')' in expression"), next=p.next)


def paren_tail(toks, i, env, acc):
    """Collect the elements of a parenthesised tuple after the first."""
    if is_op(tok(toks, i), ","):
        if is_op(tok(toks, i + 1), ")"):
            return P(value=V.list_(acc), next=i + 2)
        else:
            p = eval_condexpr(toks, i + 1, env)
            return paren_tail(toks, p.next, env, listAppend(acc, p.value))
    elif is_op(tok(toks, i), ")"):
        return P(value=V.list_(acc), next=i + 1)
    else:
        return P(value=halt("expected ')' in expression"), next=i)



def eval_list(toks, i, env):
    """A `[...]` list literal."""
    if is_op(tok(toks, i + 1), "]"):
        return P(value=V.list_([]), next=i + 2)
    else:
        p = eval_condexpr(toks, i + 1, env)
        return list_tail(toks, p.next, env, [p.value])


def list_tail(toks, i, env, acc):
    """Collect list elements after the first."""
    t = tok(toks, i)
    if is_op(t, ","):
        p = eval_condexpr(toks, i + 1, env)
        return list_tail(toks, p.next, env, listAppend(acc, p.value))
    elif is_op(t, "]"):
        return P(value=V.list_(acc), next=i + 1)
    else:
        return P(value=halt("expected ',' or ']' in list"), next=i)



def eval_dict(toks, i, env):
    """A `{...}` dict literal."""
    if is_op(tok(toks, i + 1), "}"):
        return P(value=V.dict_([], []), next=i + 2)
    else:
        pk = eval_condexpr(toks, i + 1, env)
        if is_op(tok(toks, pk.next), ":"):
            pv = eval_condexpr(toks, pk.next + 1, env)
            return dict_tail(toks, pv.next, env, [pk.value], [pv.value])
        else:
            return P(value=halt("expected ':' in dict literal"), next=pk.next)


def dict_tail(toks, i, env, keys, vals):
    """Collect dict pairs after the first."""
    t = tok(toks, i)
    if is_op(t, ","):
        if is_op(tok(toks, i + 1), "}"):
            return P(value=V.typed_dict(keys, vals), next=i + 2)
        else:
            pk = eval_condexpr(toks, i + 1, env)
            if is_op(tok(toks, pk.next), ":"):
                pv = eval_condexpr(toks, pk.next + 1, env)
                return dict_tail(toks, pv.next, env, listAppend(keys, pk.value), listAppend(vals, pv.value))
            else:
                return P(value=halt("expected ':' in dict literal"), next=pk.next)
    elif is_op(t, "}"):
        return P(value=V.typed_dict(keys, vals), next=i + 1)
    else:
        return P(value=halt("expected ',' or '}' in dict"), next=i)



def eval_postfix(toks, i, env, obj):
    """Attribute, subscript and call suffixes."""
    t = tok(toks, i)
    if is_op(t, "."):
        nxt = tok(toks, i + 1)
        after = tok(toks, i + 2)
        if nxt.kind == "name" and is_op(after, "("):
            p = parse_call_args(toks, i + 3, env)
            if p.error != "":
                return P(value=halt(p.error), next=p.next)
            else:
                return eval_postfix(toks, p.next, env, F.call_method(obj, nxt.sval, p.args))
        elif nxt.kind == "name":
            return eval_postfix(toks, i + 2, env, V.attr_get(obj, nxt.sval))
        elif nxt.kind == "int":
            return eval_postfix(toks, i + 2, env, V.dict_get(obj, V.int_(nxt.ival)))
        else:
            return P(value=halt("expected attribute name after '.'"), next=i + 1)

    elif is_op(t, "["):
        return eval_subscript(toks, i + 1, env, obj)
    else:
        return call_or(toks, i, env, obj, eval_postfix)


def call_or(toks, i, env, obj, cont):
    """`obj(...)` continuing with `cont`, or `obj` when no `(` follows."""
    if is_op(tok(toks, i), "("):
        return call_then(toks, i, env, obj, cont)
    else:
        return P(value=obj, next=i)


def call_then(toks, i, env, callee, cont):
    """A call `callee(...)` whose arguments are parsed at `i`, continuing with `cont`."""
    return call_args(toks, i, env, lambda p: cont(toks, p.next, env, call_value(env, callee, p.args, p.kwargs)))


def call_args(toks, i, env, then):
    """A parenthesised argument list at `i`, then `then` on the parse, or the
    call's own error."""
    p = parse_call_args(toks, i + 1, env)
    return P(value=halt(p.error), next=p.next) if p.error != "" else then(p)


def eval_subscript(toks, i, env, obj):
    """`obj[i]` or `obj[a:b:c]`; `i` is just after the `[`."""
    if is_op(tok(toks, i), ":"):
        sl = V.Slice(start=0, stop=0, step=1, has_start=False, has_stop=False, has_step=False)
        return slice_rest(toks, i + 1, env, obj, sl)
    else:
        p = eval_condexpr(toks, i, env)
        if is_op(tok(toks, p.next), ":"):
            sl = V.Slice(start=int_of(p.value), stop=0, step=1, has_start=True, has_stop=False, has_step=False)
            return slice_rest(toks, p.next + 1, env, obj, sl)
        elif is_op(tok(toks, p.next), "]"):
            return eval_postfix(toks, p.next + 1, env, V.dict_get(obj, p.value))
        else:
            return P(value=halt("expected ']' or ':' after subscript"), next=p.next)



def slice_rest(toks, i, env, obj, sl):
    """After the first `:` of a slice."""
    t = tok(toks, i)
    if is_op(t, ":"):
        return slice_step(toks, i + 1, env, obj, sl)
    elif is_op(t, "]"):
        return eval_postfix(toks, i + 1, env, apply_slice(obj, sl))
    else:
        p = eval_condexpr(toks, i, env)
        sl2 = V.Slice(start=sl.start, stop=int_of(p.value), step=sl.step, has_start=sl.has_start, has_stop=True, has_step=sl.has_step)
        if is_op(tok(toks, p.next), ":"):
            return slice_step(toks, p.next + 1, env, obj, sl2)
        else:
            return close_slice(toks, p.next, env, obj, sl2, "expected ':' or ']' in slice")



def slice_step(toks, i, env, obj, sl):
    """After the second `:` of a slice."""
    if is_op(tok(toks, i), "]"):
        return eval_postfix(toks, i + 1, env, apply_slice(obj, sl))
    else:
        p = eval_condexpr(toks, i, env)
        sl2 = V.Slice(start=sl.start, stop=sl.stop, step=int_of(p.value), has_start=sl.has_start, has_stop=sl.has_stop, has_step=True)
        return close_slice(toks, p.next, env, obj, sl2, "expected ']' after slice step")


def close_slice(toks, i, env, obj, sl, missing):
    """Apply `sl` at the `]` closing a slice, or fail with `missing`."""
    if is_op(tok(toks, i), "]"):
        return eval_postfix(toks, i + 1, env, apply_slice(obj, sl))
    else:
        return P(value=halt(missing), next=i)



def int_of(v):
    """A slice bound as an int (0 for non-integers)."""
    if v.kind == V.K_INT:
        return v.ival
    else:
        return 0


def apply_slice(obj, sl):
    """Slice a list or string."""
    if obj.kind == V.K_LIST:
        return V.list_(V.slice_list(obj.elems, sl))
    elif obj.kind == V.K_STRING:
        return V.text(V.slice_str(obj.sval, sl))
    else:
        return V.none()


def parse_call_args(toks, i, env):
    """Arguments inside `(...)`; `i` is just after the `(`."""
    if is_op(tok(toks, i), ")"):
        return Args(args=[], kwargs=[], next=i + 1, error="")
    else:
        return call_args_loop(toks, i, env, [], [], False)


def call_args_loop(toks, i, env, args, kwargs, need_comma):
    """Collect call arguments until `)`."""
    t = tok(toks, i)
    if is_op(t, ")"):
        return Args(args=args, kwargs=kwargs, next=i + 1, error="")
    elif need_comma and is_op(t, ","):
        return call_args_loop(toks, i + 1, env, args, kwargs, False)
    elif need_comma:
        return Args(args=[], kwargs=[], next=i, error=halt("expected ',' in argument list").sval)

    elif t.kind == "name" and is_op(tok(toks, i + 1), "="):
        p = eval_condexpr(toks, i + 2, env)
        return call_args_loop(toks, p.next, env, args, listAppend(kwargs, V.KwVal(name=t.sval, value=p.value)), True)
    else:
        p = eval_condexpr(toks, i, env)
        return call_args_loop(toks, p.next, env, listAppend(args, p.value), kwargs, True)


def eval_filter(toks, i, env, obj):
    """The postfix loop for `| filter`, `is test`, and calls."""
    t = tok(toks, i)
    if is_op(t, "|"):
        nxt = tok(toks, i + 1)
        if nxt.kind == "name":
            nm = dotted_name(toks, i + 2, nxt.sval)
            a = parse_filter_args(toks, nm.next, env)
            if a.error != "":
                return P(value=halt(a.error), next=a.next)
            else:
                return eval_filter(toks, a.next, env, F.apply_filter(nm.name, obj, a.args, a.kwargs))
        else:
            return P(value=halt("expected filter name after '|'"), next=i + 1)

    elif is_name(t, "is"):
        return eval_test(toks, i + 1, env, obj)
    else:
        return call_or(toks, i, env, obj, eval_filter)


def parse_filter_args(toks, j, env):
    """Filter arguments: `(...)` or none."""
    if is_op(tok(toks, j), "("):
        return parse_call_args(toks, j + 1, env)
    else:
        return Args(args=[], kwargs=[], next=j, error="")


def eval_test(toks, i, env, obj):
    """`is [not] test [args]`; `i` is just after `is`."""
    return eval_test_at(toks, i, env, obj, False)


def eval_test_at(toks, j, env, obj, negated):
    """The body of `eval_test`, threading the optional `not` flag."""
    if is_name(tok(toks, j), "not"):
        return eval_test_at(toks, j + 1, env, obj, True)
    else:
        name_tok = tok(toks, j)
        if name_tok.kind != "name":
            return P(value=halt("expected test name after 'is'"), next=j)

        else:
            nm = dotted_name(toks, j + 1, name_tok.sval)
            a = parse_test_args(toks, nm.next, env)
            if a.error != "":
                return P(value=halt(a.error), next=a.next)
            else:
                result = F.apply_test(nm.name, obj, a.args)
                final = V.bool_(not V.truthy(result)) if negated and not V.is_error(result) else result
                return eval_filter(toks, a.next, env, final)


def parse_test_args(toks, j, env):
    """Test arguments: `(...)` or a single bare primary (a keyword is never one)."""
    t = tok(toks, j)
    if is_op(t, "("):
        return parse_call_args(toks, j + 1, env)
    elif t.kind == "name" and is_keyword(t.sval):
        return Args(args=[], kwargs=[], next=j, error="")
    elif t.kind == "name" or t.kind == "string" or t.kind == "int" or t.kind == "float" or is_op(t, "(") or is_op(t, "[") or is_op(t, "{"):
        p = eval_primary(toks, j, env)
        p2 = eval_postfix(toks, p.next, env, p.value)
        return Args(args=[p2.value], kwargs=[], next=p2.next, error="")
    else:
        return Args(args=[], kwargs=[], next=j, error="")


def is_keyword(word):
    """Whether a bare name is a template keyword, which cannot be a test argument."""
    return word == "and" or word == "or" or word == "not" or word == "if" or word == "else" or word == "in" or word == "is"


class Text:
    """A string literal scan: the byte to read next, the decoded text, and whether
    the closing quote was passed."""
    pos: int
    acc: str
    done: bool


class Name:
    """A dotted name: its text and the next token index."""
    name: str
    next: int


def dotted_name(toks, j, name):
    """Collect a possibly dotted name starting at token `j`."""
    if is_op(tok(toks, j), "."):
        return dotted_name(toks, j + 2, name + "." + tok(toks, j + 1).sval)
    else:
        return Name(name=name, next=j)


def type_name(v):
    """A value's Python type name, for error messages.

    # Examples
    ```osprey
    from jinja2 import Value
    def show():
        print(f"{type_name(Value.text(\"a\"))} {type_name(Value.int_(1))} {type_name(Value.float_(1.0))} {type_name(Value.list_([]))} {type_name(Value.dict_([], []))} {type_name(Value.none())} {type_name(Value.undefined(\"u\"))}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    str int float list dict NoneType Undefined
    ```
    """
    match v.kind:
        case "string":
            return "str"
        case "int":
            return "int"
        case "float":
            return "float"
        case "list":
            return "list"
        case "dict":
            return "dict"
        case "bool":
            return "bool"
        case "none":
            return "NoneType"
        case _:
            return "Undefined"


def operand_error(a, b):
    """The fault Value when `a` or `b` is undefined or already an error, else `none`."""
    e = undefined_error(a)
    return undefined_error(b) if e.kind == "none" else e


def undefined_error(v):
    """The fault Value when `v` is undefined or already an error, else `none`."""
    if v.kind == "undefined":
        return halt("'" + v.sval + "' is undefined")
    elif V.is_error(v):
        return v
    else:
        return V.none()


def add(a, b):
    """`a + b`."""
    e = operand_error(a, b)
    if e.kind == "none":
        return add_ok(a, b)
    else:
        return e


def add_ok(a, b):
    """`a + b` on non-undefined operands."""
    if a.kind == V.K_STRING and b.kind == V.K_STRING:
        return V.text(a.sval + b.sval)
    elif a.kind == V.K_STRING:
        return concat_fault(b)
    elif b.kind == V.K_STRING:
        return concat_fault(a)
    else:
        return bin_num(a, b, lambda x, y: x + y, lambda x, y: x + y, "+")


def concat_fault(v):
    """CPython's str-concatenation type error for the offending operand."""
    return halt("can only concatenate str (not \"" + type_name(v) + "\") to str")


def sub(a, b):
    """`a - b`."""
    e = operand_error(a, b)
    if e.kind == "none":
        return bin_num(a, b, lambda x, y: x - y, lambda x, y: x - y, "-")
    else:
        return e


def mul(a, b):
    """`a * b`."""
    e = operand_error(a, b)
    if e.kind == "none":
        return bin_num(a, b, lambda x, y: x * y, lambda x, y: x * y, "*")
    else:
        return e


def truediv(a, b):
    """`a / b`: always a float."""
    e = operand_error(a, b)
    if e.kind == "none":
        if V.is_number(a) and V.is_number(b):
            return V.float_(V.num_of(a) / V.num_of(b))
        else:
            return halt("unsupported operand type(s) for /")
    else:
        return e


def floordiv(a, b):
    """`a // b`: Python floor division."""
    e = operand_error(a, b)
    if e.kind == "none":
        if a.kind == V.K_INT and b.kind == V.K_INT:
            return V.int_(V.py_floordiv(a.ival, b.ival))
        else:
            return halt("unsupported operand type(s) for //")
    else:
        return e


def mod(a, b):
    """`a % b`: Python modulo."""
    e = operand_error(a, b)
    if e.kind == "none":
        if a.kind == V.K_INT and b.kind == V.K_INT:
            return V.int_(V.py_mod(a.ival, b.ival))
        else:
            return halt("unsupported operand type(s) for %")
    else:
        return e


def bin_num(a, b, ifun, ffun, op):
    """Numeric binary operation with int/float promotion."""
    if a.kind == V.K_INT and b.kind == V.K_INT:
        return V.int_(ifun(a.ival, b.ival))
    elif V.is_number(a) and V.is_number(b):
        return V.float_(ffun(V.num_of(a), V.num_of(b)))
    else:
        return halt("unsupported operand type(s) for " + op + ": '" + type_name(a) + "' and '" + type_name(b) + "'")


def neg(v):
    """Unary minus."""
    e = undefined_error(v)
    if e.kind != "none":
        return e
    elif v.kind == V.K_INT:
        return V.int_(0 - v.ival)
    elif v.kind == V.K_FLOAT:
        return V.float_(0.0 - v.fval)
    else:
        return halt("bad operand type for unary -: '" + type_name(v) + "'")



def call_value(env, callee, args, kwargs):
    """Call a global function, or expand the macro `callee` names."""
    if callee.kind == V.K_FUNC:
        return call_global(callee.sval, args, kwargs)
    elif callee.kind == V.K_MACRO:
        return R.expand_macro(env, callee.sval, args, kwargs)
    else:
        return halt("'" + V.concat_text(callee) + "' is not callable")



def call_global(name, args, kwargs):
    """Dispatch a built-in function."""
    match name:
        case "raise_exception":
            return halt(arg0(args).sval)

        case "namespace":
            return kwargs_dict(kwargs)
        case "dict":
            return kwargs_dict(kwargs)
        case "range":
            return range_value(args)
        case "strftime_now":
            return halt("strftime_now is not available in the Osprey port")

        case _:
            return halt("Unknown function '" + name + "'")



def arg0(args):
    """Argument 0, or `none` when absent."""
    return unwrap_or(listGet(args, 0), V.none())


def kwarg_at(kwargs, i):
    """Keyword argument `i`, or an empty one past the end."""
    return unwrap_or(listGet(kwargs, i), V.KwVal(name="", value=V.none()))


def kwargs_dict(kwargs):
    """A dict Value from keyword arguments."""
    keys = map_indexed(kwargs, lambda i: kwarg_at(kwargs, i).name)
    vals = map_indexed(kwargs, lambda i: kwarg_at(kwargs, i).value)
    return V.dict_(keys, vals)


def range_value(args):
    """Render Python's one-, two- and three-argument integer ranges."""
    start = arg0(args).ival if len(args) >= 2 else 0
    stop = unwrap_or(listGet(args, 1), V.int_(start)).ival if len(args) >= 2 else arg0(args).ival
    step = unwrap_or(listGet(args, 2), V.int_(1)).ival
    if step == 0:
        return halt("range() arg 3 must not be zero")
    else:
        return V.list_(range_from(start, stop, step, []))


def range_from(i, stop, step, acc):
    """Collect values before the exclusive bound in the step's direction."""
    if (step > 0 and i >= stop) or (step < 0 and i <= stop):
        return acc
    else:
        return range_from(satAdd(i, step), stop, step, listAppend(acc, V.int_(i)))
