import random,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
O='/tmp/ag3/pg/target/release/osprey'
random.seed(int(sys.argv[1])); N=int(sys.argv[2])
V=[('7','7'),('2.5','2.5'),('"s"','s'),('true','true'),('[7]','[7]'),('["w"]','["w"]'),('[2.5]','[2.5]'),('[[1]]','[[1]]'),('[true]','[true]')]
LV=lambda s: s if s[0] in '[0-9tf' or s[0].isdigit() else '"%s"'%s
def inner(k):
    c=random.choice(V)
    return [('let g = fn(x) => x','"${g(a)} ${g(%s)}"'%c[0],lambda v:f'{v} {c[1]}'),
      ('let g = fn(x) => [x]','"${g(a)} ${g(%s)}"'%c[0],lambda v:f'[{LV(v)}] [{LV(c[1])}]'),
      ('let g = fn(x, y) => [x, x]','"${g(a, 1)} ${g(%s, a)}"'%c[0],lambda v:f'[{LV(v)}, {LV(v)}] [{LV(c[1])}, {LV(c[1])}]'),
      ('let g = fn(x) => fn(y) => x','"${g(a)(1)} ${g(%s)(a)}"'%c[0],lambda v:f'{v} {c[1]}'),
      ('let g = fn(x) => Box { v: x }','"${g(a).v} ${g(%s).v}"'%c[0],lambda v:f'{v} {c[1]}'),
      ('let g = fn(x) => match [x] { [h, ...t] => "${h}"  _ => "none" }','"${g(a)} ${g(%s)}"'%c[0],lambda v:f'{v} {c[1]}'),
    ][k]
def prog():
    fs=['type Box<T> = { v: T }']; depth=random.randint(1,3); funcs=[]
    l,b,f=inner(random.randrange(6)); fs.append('fn f0(a) = {\n    %s\n    %s\n}'%(l,b)); funcs.append(f)
    for i in range(1,depth+1):
        d=random.choice(V); prev=funcs[-1]; p=f'f{i-1}'
        via=random.randrange(5)
        L={0:f'let r = fn(x) => {p}(x)',1:f'let r = fn(x) => {p}(x)\n    let q = fn(x) => r(x)',2:f'let r = fn(x) => {p}(x)',3:f'let r = fn(x) => {p}([x])',4:f'let r = fn(x) => {{\n        let z = x\n        {p}(z)\n    }}'}[via]
        c={0:'r(b)',1:'q(b)',2:'mapList([b], r)',3:'r(b)',4:'r(b)'}[via]
        g={0:lambda v,q=prev:q(v),1:lambda v,q=prev:q(v),2:None,3:lambda v,q=prev:q(f'[{LV(v)}]'),4:lambda v,q=prev:q(v)}[via]
        if via==2: g=lambda v,q=prev:'["%s"]'%q(v).replace('"','\\"')
        mix=random.randrange(3)
        s={0:f'{p}({d[0]})',1:f'{p}([b])',2:f'r({d[0]})'}[mix]
        h={0:lambda v,q=prev,d=d:q(d[1]),1:lambda v,q=prev:q(f'[{LV(v)}]'),2:(lambda v,q=prev,d=d,three=(via==3):q(f'[{LV(d[1])}]' if three else d[1]))}[mix]
        fs.append('fn f%d(b) = {\n    %s\n    "${%s} ${%s}"\n}'%(i,L,c,s)); funcs.append(lambda v,g=g,h=h:g(v)+' '+h(v))
    vs=random.sample(V,2)
    out=[funcs[-1](v[1]) for v in vs]
    return '\n'.join(fs)+'\n'+''.join(f'print(f{depth}({v[0]}))\n' for v in vs),'\n'.join(out)
P=[prog() for _ in range(N)]
def go(i):
    p=f'/tmp/ag3/r38/z{sys.argv[1]}_{i}.osp'; open(p,'w').write(P[i][0]); r=[]
    for m in ('gc','arc'):
        try: x=subprocess.run([O,p,'--run','--quiet','--memory='+m],capture_output=True,text=True,timeout=60); r.append((x.returncode,x.stdout.strip(),x.stderr))
        except subprocess.TimeoutExpired: r.append(('T','',''))
    return r
ok=ref=0; bad=[]
with ThreadPoolExecutor(6) as ex:
    for i,rs in enumerate(ex.map(go,range(N))):
        for m,(rc,o,e) in zip(('gc','arc'),rs):
            if rc==0 and o.replace('\\"','"')==P[i][1].replace('\\"','"'): ok+=1
            elif rc==1 and not o: ref+=1; bad.append((i,m,'REFUSED',e[-160:]))
            else: bad.append((i,m,rc,o,P[i][1],e[-100:]))
print(ok,'right',ref,'refused',2*N-ok-ref,'WRONG'); 
for b in [b for b in bad if b[2]!='REFUSED'][:8]+[b for b in bad if b[2]=='REFUSED'][:6]: print(b)
