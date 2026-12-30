import itertools, os, sys
out = sys.argv[1]
vals = {"int":"7","float":"1.5","str":'"s"',"bool":"true","lf":"[1.5]","ls":'["a","b"]',"li":"[1,2]","rec":'P { n: 2.5, t: "r" }', "nest":"[[1.5]]"}
PRE = r'''type P = { n: float, t: string }
effect Reader { name: fn() -> string }
fn id(x) = x
fn reading(person) = handler Reader { name => person }
fn konst(a) = fn(b) => a
fn mk(v) = fn() => v
fn compose(f, g) = fn(x) => f(g(x))
fn twice(f) = fn(x) => f(f(x))
fn lift(f) = fn(xs) => mapList(xs, f)
fn pick(c, a, b) = match c { true => a false => b }
fn withH(h, body) = h(body)
fn tell() = perform Reader.name()
fn show(a) = "${a}"
fn apply(f, x) = f(x)
'''

import itertools
PRE2 = PRE + "type H<T> = { f: fn(T) -> T }\n"
defs = {"alias":"id","lam":"fn(x) => id(x)","compose":"compose(id, id)","twice":"twice(id)","pick":"pick(true, id, id)","idOfFn":"id(fn(x) => x)","mkCall":"mk(id)()", "konstCall":"konst(id)(0)", "applyId":"apply(id, id)"}
uses = {
 "direct": ("", "it({V})"),
 "map": ("", "mapList([{V}], it)"),
 "apply": ("", "apply(it, {V})"),
 "rec": ("", "H { f: it }.f({V})"),
 "ret": ("fn get() = it\n", "get()({V})"),
 "thunk": ("", "apply(fn(u) => it({V}), 0)"),
 "nested": ("fn inner(x) = it(x)\nfn outer(x) = inner(x)\n", "outer({V})"),
 "fold": ("", "foldList([{V}], {V}, fn(acc, x) => it(x))"),
 "match": ("", "match true { true => it({V}) false => it({V}) }"),
 "twiceit": ("", "twice(it)({V})"),
 "composeit": ("", "compose(it, it)({V})"),
}
pairs=[("float",None),("str",None),("lf",None),("float","str"),("int","float"),("str","lf"),("float","float")]
for (dn,d),(un,(aux,u)),(vn,(aux2,u2)),(a,b) in itertools.product(defs.items(), uses.items(), uses.items(), pairs):
    if b is None and un!=vn: continue
    if b is not None and un>vn: continue
    body = f'let it = {d}\n{aux}{aux2 if aux2!=aux else ""}'
    if b is None:
        body += f'fn r() = {{\n    let v = {u.replace("{V}",vals[a])}\n    "${{v}}"\n}}\nprint(r())\n'
    else:
        body += f'fn r() = {{\n    let v = {u.replace("{V}",vals[a])}\n    let w = {u2.replace("{V}",vals[b])}\n    "${{v}} ${{w}}"\n}}\nprint(r())\n'
    open(os.path.join(out, f"{dn}-{a}_{b}-{un}_{vn}.osp"),"w").write(PRE2+body)
