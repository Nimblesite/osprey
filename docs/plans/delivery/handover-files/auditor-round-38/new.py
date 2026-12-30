import subprocess,os
from concurrent.futures import ThreadPoolExecutor
O=os.environ.get('O','/tmp/ag3/pg/target/release/osprey')
S='fn S(a) = {\n    let same = fn(x) => x\n    "${same(a)} ${same(3)}"\n}\n'
C=[
('r1',S+'fn T(b) = {\n    let r = fn(x) => S(x)\n    "${r(b)} ${S("s")}"\n}\n','print(T([7]))','[7] 3 s 3'),
('r2',S+'fn T(b) = {\n    let r = fn(x) => S(x)\n    "${r(b)} ${S(2.5)}"\n}\n','print(T(7))\nprint(T("q"))','7 3 2.5 3\nq 3 2.5 3'),
('r3',S+'fn T(b) = {\n    let r = fn(x) => S(x)\n    "${r(true)} ${S([b])}"\n}\n','print(T(1.5))','true 3 [1.5] 3'),
('r4',S+'fn U(c) = {\n    let q = fn(y) => S(y)\n    "${q(c)} ${S([c])}"\n}\nfn T(b) = {\n    let r = fn(x) => U(x)\n    "${r(b)} ${U("s")}"\n}\n','print(T(4))','4 3 [4] 3 s 3 ["s"] 3'),
('r5',S+'fn T(b) = {\n    let r = if true { S } else { S }\n    "${r(b)} ${S("s")}"\n}\n','print(T([7]))','[7] 3 s 3'),
('r6',S+'fn T(b) = match [b] {\n    [h, ...t] => {\n        let r = fn(x) => S(x)\n        "${r(h)} ${r([h])}"\n    }\n    _ => "none"\n}\n','print(T(1.5))','1.5 3 [1.5] 3'),
('r7','type Box<T> = { v: T }\nfn S(a) = {\n    let wrap = fn(x) => Box { v: x }\n    "${wrap(a).v} ${wrap(3).v}"\n}\nfn T(b) = {\n    let r = fn(x) => S(x)\n    "${r(b)} ${S("s")}"\n}\n','print(T([7]))\nprint(T(2.5))','[7] 3 s 3\n2.5 3 s 3'),
('r8',S+'fn T(b) = {\n    let r = fn(x) => S(x)\n    let t = fn(x) => r(x)\n    "${t(b)} ${r("s")} ${S(2.5)}"\n}\n','print(T([7]))','[7] 3 s 3 2.5 3'),
('r9','fn twice(f, a, b) = "${f(a)} ${f(b)}"\nfn S(a) = {\n    let same = fn(x) => x\n    "${same(a)} ${same(3)}"\n}\nfn T(b) = "${twice(S, b, b)} ${twice(S, "s", "t")}"\n','print(T([7]))','[7] 3 [7] 3 s 3 t 3'),
('r10',S+'fn T(b) = {\n    let r = fn(x) => S(x)\n    "${mapList([b, b], r)} ${S("s")}"\n}\n','print(T(1.5))','["1.5 3", "1.5 3"] s 3'),
('r11','fn S(a, n) = if n == 0 { "${a}" } else {\n    let same = fn(x) => x\n    "${same(a)} ${same("k")} ${S(same(a), 0)}"\n}\nfn T(b) = {\n    let r = fn(x) => S(x, 1)\n    "${r(b)} ${S("s", 1)}"\n}\n','print(T([7]))','[7] k [7] s k s'),
('r12',S+'fn T(b) = {\n    let r = fn(x) => S(x)\n    let f = spawn r(b)\n    let g = spawn S("s")\n    "${await(f)} ${await(g)}"\n}\n','print(T(2.5))','2.5 3 s 3'),
('r13','fn pair(a, b) = {\n    let k = fn(x) => fn(y) => x\n    "${k(a)(b)} ${k(b)(a)} ${k(1)("z")}"\n}\nfn T(p, q) = {\n    let r = fn(x) => pair(x, q)\n    "${r(p)} ${pair(q, p)}"\n}\n','print(T([1], 2.5))\nprint(T("w", true))','[1] 2.5 1 2.5 [1] 1\nw true 1 true w 1'),
('r14','fn S(a) = {\n    let same = fn(x) => x\n    let l = [same(a)]\n    let m = [same(2.5)]\n    "${l} ${m}"\n}\nfn T(b) = {\n    let r = fn(x) => S(x)\n    "${r(b)} ${S(7)}"\n}\n','print(T("w"))','["w"] [2.5] [7] [2.5]'),
('r15','let it = (fn(x) => x)\nprint("${it(1.5)} ${it("s")} ${it([2])}")','','1.5 s [2]'),
('r16','fn id(x) = x\nlet it = id(fn(x) => x)\n','print("${it(1.5)}")','1.5'),
('r17','fn id(x) = x\nfn compose(f, g) = fn(x) => f(g(x))\nfn T(p) = {\n    let it = compose(id, id)\n    "${it(p)} ${it([1.5])}"\n}\n','print(T([7]))','[7] [1.5]'),
]
def go(j):
    (n,d,m,w),mem=j; p=f'/tmp/ag3/r38/{n}.osp'
    try: r=subprocess.run([O,p,'--run','--quiet','--memory='+mem],capture_output=True,text=True,timeout=60); return r.returncode,r.stdout.strip(),r.stderr.strip()
    except subprocess.TimeoutExpired: return 'timeout','',''
for c in C: open(f'/tmp/ag3/r38/{c[0]}.osp','w').write(c[1]+c[2]+"\n")
J=[(c,m) for c in C for m in ('gc','arc')]
with ThreadPoolExecutor(4) as ex: R=list(ex.map(go,J))
ok=0
for ((n,d,m,w),mem),(rc,o,e) in zip(J,R):
    if rc==0 and o==w: ok+=1
    else: print(n,mem,'rc',rc,'got',repr(o[:150]),'want',repr(w),repr(e[-260:]))
print(ok,'of',len(J))
