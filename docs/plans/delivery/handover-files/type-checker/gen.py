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
places = {
 "top1": lambda d,u: f'let it = {d}\nfn r() = {{\n    let v = {u}\n    "${{v}}"\n}}\nprint(r())\n',
 "top2": lambda d,u: f'let it = {d}\nfn r() = {{\n    let v = {u}\n    let w = {u}\n    "${{v}} ${{w}}"\n}}\nprint(r())\n',
 "topdirect": lambda d,u: f'let it = {d}\nprint("${{{u}}}")\n',
 "local": lambda d,u: f'fn r() = {{\n    let it = {d}\n    let v = {u}\n    "${{v}}"\n}}\nprint(r())\n',
 "generic": lambda d,u: f'fn r(z) = {{\n    let it = {d}\n    let v = {u}\n    "${{v}} ${{z}}"\n}}\nprint("${{r(1)}} ${{r("z")}}")\n',
 "inlam": lambda d,u: f'let it = {d}\nlet run = fn(z) => {{\n    let v = {u}\n    "${{v}} ${{z}}"\n}}\nprint(run(3))\n',
 "alias2": lambda d,u: f'let it0 = {d}\nlet it = it0\nfn r() = {{\n    let v = {u}\n    "${{v}}"\n}}\nprint(r())\n',
 "unusedsib": lambda d,u: f'let never = {d}\nlet it = {d}\nfn r() = {{\n    let v = {u}\n    "${{v}}"\n}}\nprint(r())\n',
}
for (s,(d,u)),(t,v),(p,mk) in itertools.product(shapes.items(), vals.items(), places.items()):
    open(os.path.join(out, f"{s}-{t}-{p}.osp"),"w").write(PRE + mk(d.replace("{V}",v), u.replace("{V}",v)))
