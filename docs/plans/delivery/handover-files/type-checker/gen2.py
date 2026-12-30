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
# shape: (definition of binding `it` given value V, use expression given V)
shapes = {
 "handler": ('reading("Ada")', 'it(fn() => {V})'),
 "handlerTell": ('reading("Ada")', 'it(fn() => [show({V}), tell()])'),
 "konst": ('konst({V})', 'it(0)'),
 "konstArg": ('konst("k")', 'it({V})'),
 "mk": ('mk({V})', 'it()'),
 "mkfn": ('mk(fn(x) => x)', 'apply(it(), {V})'),
 "compose": ('compose(id, id)', 'it({V})'),
 "composeShow": ('compose(show, id)', 'it({V})'),
 "twice": ('twice(id)', 'it({V})'),
 "lift": ('lift(id)', 'it([{V}])'),
 "liftShow": ('lift(show)', 'it([{V}])'),
 "pick": ('pick(true, id, id)', 'it({V})'),
 "alias": ('id', 'it({V})'),
 "lam": ('fn(x) => id(x)', 'it({V})'),
 "lamlist": ('fn(x) => [id(x)]', 'it({V})'),
 "withH": ('fn(body) => withH(reading("Z"), body)', 'it(fn() => {V})'),
 "idOfFn": ('id(fn(x) => x)', 'it({V})'),
 "idOfHandler": ('id(reading("Q"))', 'it(fn() => {V})'),
 "applyMk": ('apply(mk, {V})', 'it()'),
}

import itertools
pairs=[("float","str"),("int","float"),("str","lf"),("float","rec"),("li","lf"),("bool","nest"),("float","float")]
def U(u,t): return u.replace("{V}",vals[t])
places2 = {
 "top": lambda d,u,a,b: f'let it = {d}\nfn r() = "${{{U(u,a)}}} ${{{U(u,b)}}}"\nprint(r())\n',
 "twofn": lambda d,u,a,b: f'let it = {d}\nfn r1() = {{\n    let v = {U(u,a)}\n    "${{v}}"\n}}\nfn r2() = {{\n    let v = {U(u,b)}\n    "${{v}}"\n}}\nprint("${{r1()}} ${{r2()}}")\n',
 "local": lambda d,u,a,b: f'fn r() = {{\n    let it = {d}\n    let v = {U(u,a)}\n    let w = {U(u,b)}\n    "${{v}} ${{w}}"\n}}\nprint(r())\n',
 "param": lambda d,u,a,b: f'let it = {d}\nfn r(p) = {{\n    let v = {u.replace("{V}","p")}\n    "${{v}}"\n}}\nprint("${{r({vals[a]})}} ${{r({vals[b]})}}")\n',
 "localparam": lambda d,u,a,b: f'fn r(p) = {{\n    let it = {d}\n    let v = {u.replace("{V}","p")}\n    let w = {U(u,b)}\n    "${{v}} ${{w}}"\n}}\nprint("${{r({vals[a]})}} ${{r({vals[b]})}}")\n',
 "lamparam": lambda d,u,a,b: f'let it = {d}\nfn r(p) = {{\n    let g = fn(q) => {u.replace("{V}","q")}\n    "${{g(p)}} ${{g({vals[b]})}}"\n}}\nprint("${{r({vals[a]})}} ${{r({vals[b]})}}")\n',
 "mapped": lambda d,u,a,b: f'let it = {d}\nfn r(ps) = join(mapList(ps, fn(p) => "${{{u.replace("{V}","p")}}}"), ",")\nprint("${{r([{vals[a]}])}} ${{r([{vals[b]}])}}")\n',
}
for (s,(d,u)),(a,b),(p,mk) in itertools.product(shapes.items(), pairs, places2.items()):
    if "{V}" in d: d2=d.replace("{V}",vals[a])
    else: d2=d
    open(os.path.join(out, f"{s}-{a}_{b}-{p}.osp"),"w").write(PRE + mk(d2,u,a,b))
