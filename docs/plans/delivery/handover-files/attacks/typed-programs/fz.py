import random,sys,subprocess,os,re,collections
seed,n=int(sys.argv[1]),int(sys.argv[2]); R=random.Random(seed)
D=f'/tmp/atk/r{seed}'; os.makedirs(D,exist_ok=True)
S='/home/user/osprey'; GEN=os.environ.get('GEN','/tmp/atk/trees'); LIB='/tmp/atk/lib'
ENV=dict(os.environ,ELAN_TOOLCHAIN='leanprover/lean4:v4.25.0',LEAN_PATH=D+':'+LIB)
COERCE=float(os.environ.get('COERCE','0.06'))
L=lambda t:('L',t); M=lambda t:('M',t); O=lambda t:('O',t); P=lambda a,b:('P',a,b)
def ty(t,at=False):
    if isinstance(t,str): return {'W':'UInt32','B':'Bool','S':'String','T':'Tr'}[t]
    k=t[0]
    s={'L':lambda:'List '+ty(t[1],1),'M':lambda:'Map '+ty(t[1],1)+' none','O':lambda:'Option '+ty(t[1],1),'P':lambda:ty(t[1],1)+' × '+ty(t[2],1),'F':lambda:' → '.join(ty(x,1) for x in t[1]+(t[2],))}[k]()
    return f'({s})' if at else s
TREE='''inductive Tr where
  | leaf (n : UInt32)
  | bare
  | text (s : String)
  | node (name : String) (one : Tr) (two : Tr)
  | many (tag : UInt32) (kids : List Tr)
  | rows (fields : List (String × Tr)) (last : Option UInt32)
deriving DecidableEq, Repr
'''.replace('DecidableEq, Repr','BEq')
CON=[('leaf',['W']),('bare',[]),('text',['S']),('node',['S','T','T']),('many',['W',L('T')]),('rows',[L(P('S','T')),O('W')])]
BASE=['B','B','W','T','T','T','B','S','T',L('W'),L('S'),L('T'),L(P('S','W')),L(P('S','W')),L(P('S','T')),L(P('S',L('W'))),M('W'),M('W'),M('S'),M('T'),M(L('W')),O('W'),O('S'),O('T'),O(P('S','W')),P('S','W'),P('W','S'),P(L('W'),M('W')),P('B',O('S')),L(L('W')),L(M('W')),O(M('W')),O(L(P('S','W'))),L(O('W')),M(M('W')),M(L(P('S','W'))),O('B'),L('B')]
rt=lambda:R.choice(BASE)
c=[0]
def nm(p='v'): c[0]+=1; return f'{p}{c[0]}'
def fty():
    a=tuple(R.choice(['W','W','W','S',L('W'),'B',P('S','W'),M('W'),L(P('S','W'))]) for _ in range(R.choice([1,1,1,2])))
    return ('F',a,rt())
def pick(env,t):
    v=[a for a,b in env if b==t]; return R.choice(v) if v else None
H=[]
def call(env,d,t):
    o=[(h,a) for h,a,r in H if r==t]+[(q,list(u[1])) for q,u in env if u[0]=='F' and u[2]==t]
    if not o: return None
    h,a=R.choice(o); return f"({h} "+' '.join(arg(u,env,d-1) for u in a)+')'
def arg(u,env,d):
    if u[0]=='F':
        f=pick(env,u)
        if f and R.random()<.5: return f
        if R.random()<.05:
            z=[h for h,a,r in H if tuple(a)==u[1] and r==u[2]]
            if z: return R.choice(z)
        ns=[nm('z') for _ in u[1]]
        return f"(fun {' '.join(ns)} => {ex(u[2],env+list(zip(ns,u[1])),max(d,1))})"
    return ex(u,env,d)
def coerced(t,env,d):
    if t[0]=='M': return ex(L(P('S',t[1])),env,d)
    if t[0]=='O': return ex(t[1],env,d)
def ex(t,env,d):
    if t[0] in 'MO' and len(t)>1 and R.random()<COERCE: return coerced(t,env,d)
    r=R.random(); v=pick(env,t)
    if v and (d<=0 or r<.35): return v
    if d>0:
        if r<.45:
            x=call(env,d,t)
            if x: return x
        if r<.52: return f"(if {ex('B',env,d-1)} then {ex(t,env,d-1)} else {ex(t,env,d-1)})"
        if r<.58:
            u=rt(); a=nm(); return f"(let {a} := {ex(u,env,d-1)}; {ex(t,env+[(a,u)],d-1)})"
        if r<.72:
            m=match(env,d-1,lambda e:ex(t,e,d-1))
            if m: return m
    if t=='W': return str(R.choice([0,1,2,3,7,4294967295]))
    if t=='S':
        if d>0:
            k=R.random()
            if k<.6: return f"({ex('S',env,d-1)} ++ {ex('S',env,d-1)})"
            return f"(toString {ex(R.choice(['W','B','S']),env,d-1)})"
        return R.choice(['"a"','"b"','"{x}"','""','"any"'])
    if t=='B':
        if d>0:
            k=R.randrange(8)
            if k<=1:
                u=rt(); return f"({ex(u,env,d-1)} {R.choice(['==','!='])} {ex(u,env,d-1)})" if 'M' not in str(u) else 'true'
            if k==2: return f"(!{ex('B',env,d-1)})"
            if k<=4: return f"({ex('B',env,d-1)} {R.choice(['&&','||'])} {ex('B',env,d-1)})"
            u=L(R.choice(['W','S',P('S','W'),O('W'),L('W')])); l=pick(env,u)
            if l:
                return R.choice([lambda:f"({l}.contains {ex(u[1],env,d-1)})",lambda:f"{l}.isEmpty"])()
        return R.choice(['true','false'])
    if t=='T':
        n,f=R.choice(CON if d>0 else CON[:2])
        return f"(.{n} "+' '.join(ex(u,env,d-1) for u in f)+')' if f else '.'+n
    k=t[0]
    if k=='O':
        if d>0 and R.random()<.4:
            m=pick(env,M(t[1]))
            if m: return f"({m}.lookup {ex('S',env,d-1)})"
        return R.choice(['none',f"(some {ex(t[1],env,d-1)})"])
    if k=='P': return f"({ex(t[1],env,d-1)}, {ex(t[2],env,d-1)})"
    if k=='M': return R.choice(['.empty','[]' if R.random()<.3 else '.empty',f"(.entry {ex('S',env,0)} {ex(t[1],env,d-1)} trivial .empty)"])
    if k=='L':
        if d>0 and R.random()<.45: return f"({ex(t,env,d-1)} ++ {ex(t,env,d-1)})"
        if d>0 and R.random()<.2: return f"({ex(t[1],env,d-1)} :: {ex(t,env,d-1)})"
        return '['+', '.join(ex(t[1],env,d-1) for _ in range(R.randrange(3)))+']'
    raise Exception(t)
def pat(u,depth=1):
    if R.random()<.12: return '_',[]
    if u[0]=='P' and depth and R.random()<.6:
        a,x=pat(u[1],depth-1); b,y=pat(u[2],depth-1); return f'({a}, {b})',x+y
    a=nm(); return a,[(a,u)]
def match(env,d,body,only=None):
    m=match_(env,d,body,only)
    if m and R.random()<.3: m=m.replace(' | ','\n'+' '*R.choice([4,6,8])+'| ')
    return m
def match_(env,d,body,only=None):
    c_=[(q,u) for q,u in env if (u in('W','S','B','T') or u[0] in 'LMOP') and (not only or q==only)]
    if not c_: return None
    q,u=R.choice(c_)
    t_=[x for x in c_ if x[1]=='T']
    if t_ and R.random()<.35: q,u=R.choice(t_)
    if not only and R.random()<.25:
        u=rt(); q=ex(u,env,min(d,1))
    env=[e for e in env if e[0]!=q] if R.random()<.5 else env
    k=u[0]
    if R.random()<.12 and u!='B': a=nm(); return f"(match {q} with | {a} => {body(env+[(a,u)])})"
    if u=='S' and R.random()<.4: a=nm(); return f"(match {q} with | \"a\" => {body(env)} | {a} => {body(env+[(a,'S')])})"
    if u=='W' and R.random()<.4: a=nm(); return f"(match {q} with | 1 => {body(env)} | {a} => {body(env+[(a,'W')])})"
    if k=='L' and R.random()<.4:
        a,x=pat(u[1]); a2,x2=pat(u[1]); b=nm(); z=nm()
        o=R.random()
        if o<.35: return f"(match {q} with | {a} :: {a2} :: {b} => {body(env+x+x2+[(b,u)])} | {z} => {body(env+[(z,u)])})"
        if o<.7: return f"(match {q} with | {a} :: [] => {body(env+x)} | _ => {body(env)})"
        return f"(match {q} with | [] => {body(env)} | {z} => {body(env+[(z,u)])})"
    if u=='W': return f"(match {q} with | 0 => {body(env)} | 7 => {body(env)} | _ => {body(env)})"
    if u=='S': return f"(match {q} with | \"a\" => {body(env)} | _ => {body(env)})"
    if u=='B': return f"(match {q} with | true => {body(env)} | false => {body(env)})"
    if u[0]=='O' and R.random()<.3: a=nm(); return f"(match {q} with | none => {body(env)} | {a} => {body(env+[(a,u)])})"
    if u=='T':
        s=[]
        for n,f in CON:
            if s and R.random()<.4: continue
            ps=[pat(x) for x in f]; s.append(f"| .{n} "+' '.join(p for p,_ in ps)+" => "+body(env+sum((e for _,e in ps),[])))
        return f"(match {q} with {' '.join(s)} | _ => {body(env)})"
    if k=='P':
        a,x=pat(u[1]); b,y=pat(u[2]); return f"(match {q} with | ({a}, {b}) => {body(env+x+y)})"
    if k=='O':
        a,x=pat(u[1]); return f"(match {q} with | none => {body(env)} | some {a} => {body(env+x)})"
    a,x=pat(u[1])
    if k=='L':
        b=nm(); return f"(match {q} with | [] => {body(env)} | {a} :: {b} => {body(env+x+[(b,u)])})"
    n_,b=nm(),nm(); a,x=pat(u[1])
    return f"(match {q} with | .empty => {body(env)} | .entry {n_} {a} _ _ => {body(env+x+[(n_,'S')])})"
def head(name,ps,r,imp=''): return f"def {name}{imp} "+' '.join(f'({q} : {ty(u)})' for q,u in ps)+f" : {ty(r)} :="
def params(k):
    return [(nm('p'),fty() if R.random()<.25 else rt()) for _ in range(k)]
def plain(name):
    ps=sorted(params(R.randrange(1,4)),key=lambda x:x[1][0]!='F'); r=rt()
    return f"{head(name,ps,r)} {ex(r,ps,R.choice([1,2,2,3]))}\n",[u for _,u in ps],r
def const(name):
    r=rt(); return f"{head(name,[],r)} {ex(r,[],2)}\n",None,r
def walk(name):
    ps=sorted(params(R.randrange(0,3)),key=lambda x:x[1][0]!='F'); i=rt(); r=rt()
    xs=nm('xs'); lt=L(i); al=ps+[(xs,lt)]
    a,e=pat(i); rest=nm('rest')
    def rec(env): return '('+name+' '+' '.join(q if (R.random()<.6 or u[0]=='F') else ex(u,env,1) for q,u in ps)+' '+rest+')'
    def step(env,d):
        k=R.random()
        if d<=0 or k<.12: return rec(env) if R.random()<.8 else ex(r,env,1)
        if k<.5 and (r in('S','B') or r[0]=='L'):
            t=step(env,d-1)
            if r=='B': return f"({ex('B',env,1)} {R.choice(['||','&&'])} {t})"
            if r!='S' and R.random()<.6: return f"({ex(r[1],env,1)} :: {t})"
            return f"({ex(r,env,1)} ++ {t})"
        if k<.65: return f"(if {ex('B',env,1)} then {step(env,d-1)} else {step(env,d-1)})"
        if k<.75: u=rt(); z=nm(); return f"(let {z} := {ex(u,env,1)}; {step(env+[(z,u)],d-1)})"
        return match(env,1,lambda e_:step(e_,d-1)) or rec(env)
    return f"{head(name,al,r)}\n  match {xs} with\n  | [] => {ex(r,ps,1)}\n  | {a} :: {rest} => {step(ps+e,R.randrange(1,4))}\n",[u for _,u in al],r
def mapwalk(name):
    ps=sorted(params(R.randrange(0,3)),key=lambda x:x[1][0]!='F'); i=rt()
    m=nm('m'); n_,v,b,rest=nm(),nm(),nm(),nm('rest'); env=ps+[(n_,'S'),(v,i)]
    keep=R.random()<.6; r=M(rt()) if keep else rt()
    a=lambda:' '.join(q if (R.random()<.7 or u[0]=='F') else ex(u,env,1) for q,u in ps)
    if keep:
        rs=ty(r).replace(' none',' before') if 0 else 'Map '+ty(r[1],1)+' before'
        st=f".entry {n_} {ex(r[1],env,2)} {b} ({name} {a()} {rest})"
        base='.empty'
    else:
        rs=ty(r); g=f"({name} {a()} {rest})"; base=ex(r,ps,1)
        st=f"(if {ex('B',env,1)} then {ex(r,env,1)} else {g})"
        if r=='S' or r[0]=='L': st=R.choice([st,f"({ex(r,env,1)} ++ {g})"])
        if r=='B': st=R.choice([st,f"({ex(r,env,1)} && {g})"])
        if r[0]=='L': st=R.choice([st,f"({ex(r[1],env,1)} :: {g})"])
    h=' '.join(f'({q} : {ty(u)})' for q,u in ps)
    return f"def {name} {{before : Option String}} {h} ({m} : Map {ty(i,1)} before) : {rs} :=\n  match {m} with\n  | .empty => {base}\n  | .entry {n_} {v} {b} {rest} => {st}\n",[u for _,u in ps]+[M(i)],r
def tree(name):
    ps=sorted(params(R.randrange(0,2)),key=lambda x:x[1][0]!='F'); r=rt(); t=nm('t')
    go=lambda x,env:f"({name} "+' '.join(q if (R.random()<.7 or u[0]=='F') else ex(u,env,1) for q,u in ps)+f" {x})"
    x,y,s=nm(),nm(),nm(); env=ps+[(s,'S')]; z,w=nm(),nm(); e2=env+[(z,r),(w,r)]
    n=nm()
    return f"{head(name,ps+[(t,'T')],r)}\n  match {t} with\n  | .node {s} {x} {y} => (let {z} := {go(x,env)}; (let {w} := {go(y,env)}; {ex(r,e2,2)}))\n  | .leaf {n} => {ex(r,ps+[(n,'W')],2)}\n  | _ => {ex(r,ps,1)}\n",[u for _,u in ps]+['T'],r
def loop(name):
    ps=params(R.randrange(1,4)); ps=[(q,u) for q,u in ps if u[0]!='F'] or [(nm('p'),L('W'))]; i=rt(); r=rt(); xs=nm('xs')
    al=ps[:]; al.insert(R.randrange(len(ps)+1),(xs,L(i))); a,e=pat(i); rest=nm('rest')
    def st(env,d):
        k=R.random()
        if d<=0 or k<.3:
            return '('+name+' '+' '.join(rest if q==xs else q if R.random()<.4 else ex(u,env,2) for q,u in al)+')' if R.random()<.75 else ex(r,env,1)
        if k<.55: return f"(if {ex('B',env,1)} then {st(env,d-1)} else {st(env,d-1)})"
        if k<.7: u=rt(); z=nm(); return f"(let {z} := {ex(u,env,1)}; {st(env+[(z,u)],d-1)})"
        return match(env,1,lambda e_:st(e_,d-1)) or st(env,0)
    base=ex(r,ps,1)
    return f"{head(name,al,r)}\n  match {xs} with\n  | [] => {base}\n  | {a} :: {rest} => {st(ps+e,2)}\n",[u for _,u in al],r
KINDS=[plain,plain,plain,const,walk,walk,mapwalk,mapwalk,tree,loop]
why=collections.Counter(); why_ex={}
def gen(path):
    return subprocess.run([GEN,'-',path],capture_output=True,text=True)
HEAD='import sorted_map\nnamespace Fz\n\n'+TREE+'\n'
defs=[]; tried=0; accepted=0
BARE=float(os.environ.get('BARE','.35'))
def bare(s):
    # take some parentheses away: both read what is left, Lean says whether it is anything
    st=[];pairs=[]
    q=False
    for i_,ch in enumerate(s):
        if ch=='"': q=not q
        if q: continue
        if ch=='(': st.append(i_)
        elif ch==')': pairs.append((st.pop(),i_))
    body_=s.index(':=')
    pairs=[(a,b) for a,b in pairs if a>body_]
    out=list(s)
    for a,b in R.sample(pairs,min(len(pairs),R.choice([1,1,2,3]))): out[a]=' ' ; out[b]=' '
    return ''.join(out)
def leanbad(ds):
    """names Lean refuses"""
    t=HEAD; at={}
    for nme,s in ds:
        for k in range(s.count('\n')+1): at[t.count('\n')+1+k]=nme
        t+=s+'\n'
    open(D+'/One.lean','w').write(t+'end Fz\n')
    r=subprocess.run(['lean',D+'/One.lean'],capture_output=True,text=True,env=ENV,timeout=900)
    return {at.get(int(m[1])) for m in re.finditer(r'One\.lean:(\d+):\d+: error',r.stdout)},r.stdout
uses=lambda s,x:re.search(r'\b'+x+r'\b',s)
def dropdeps(ds,bad):
    bad=set(bad); out=[]
    for nme,s in ds:
        if nme in bad or any(uses(s,b) for b in bad): bad.add(nme)
        else: out.append((nme,s))
    return out
leanrefused=0; notrust=collections.OrderedDict()
def rustc(ds):
    global notrust
    while True:
        open(D+'/Fz.lean','w').write(HEAD+'\n'.join(s for _,s in ds)+'\nend Fz\n')
        g=gen(D+'/Fz.lean')
        if g.returncode: print('GEN',g.stderr[:400]); sys.exit(9)
        rust='#![allow(warnings)]\nuse std::collections::BTreeMap;\n'+g.stdout; open(D+'/g.rs','w').write(rust)
        r=subprocess.run(['rustc','--edition','2021','--crate-type','lib','--emit=metadata','--error-format=short','-o',D+'/g.rmeta',D+'/g.rs'],capture_output=True,text=True)
        if r.returncode==0: return ds
        cur={};f=None;lines=rust.split('\n')
        for i,l in enumerate(lines,1):
            m=re.match(r'pub\(crate\) fn (\w+)',l); f=m[1] if m else f; cur[i]=f
        new=set()
        for m in re.finditer(r'g\.rs:(\d+):\d+: error(?:\[(\w+)\])?: (.*)',r.stderr):
            fn=cur[int(m[1])]
            if fn and fn not in notrust: notrust[fn]=((m[2] or 'syntax')+' '+m[3][:140],dict(ds)[fn],lines[int(m[1])-1].strip()[:200]); new.add(fn)
        if not new: print(r.stderr[:1500]); sys.exit(8)
        ds=dropdeps(ds,new)
i=0
for rnd in range(6):
    batch=[]
    while len(batch)<n//6 and tried<n*40:
        nme=f'd{i}'; i+=1; tried+=1
        try: s,a,r=R.choice(KINDS)(nme)
        except RecursionError: continue
        if len(s)>900: continue
        if R.random()<BARE: s=bare(s)
        # what the generator says of this one, with only what it needs
        need=[]; 
        want=set(re.findall(r'\bd\d+\b',s))
        for q,z in reversed(defs+batch):
            if q in want: want|=set(re.findall(r'\bd\d+\b',z)); need.insert(0,(q,z))
        open(D+'/one.lean','w').write(HEAD+'\n'.join(z for _,z in need)+s+'end Fz\n')
        g=gen(D+'/one.lean')
        if g.returncode:
            w=re.sub(r'`[^`]*`','_',g.stderr).strip()[-120:]; why[w]+=1; continue
        batch.append((nme,s)); accepted+=1; H.append((nme,a or [],r))
    bad,o=leanbad(defs+batch); before=len(defs)+len(batch)
    if None in bad: print(o[:1500]); sys.exit(7)
    if rnd==0 and os.environ.get('SHOW'): print('\n'.join(l for l in o.split('\n') if 'error' in l)[:3000])
    ds=dropdeps(defs+batch,bad); leanrefused+=before-len(ds)
    defs=rustc(ds); live={q for q,_ in defs}; H[:]=[h for h in H if h[0] in live]
print(f'seed {seed}: tried {tried}, generator took {accepted}, Lean refused {leanrefused}, not Rust {len(notrust)}, left {len(defs)}')
if os.environ.get('WHY'):
    for k,v in why.most_common(25): print('  ',v,k)
cls=collections.defaultdict(list)
for f,(m,d,l) in notrust.items(): cls[re.sub(r'`[^`]*`','_',m)].append((len(d),d,l,m))
for k,v in sorted(cls.items(),key=lambda x:-len(x[1])):
    v.sort(); print('== NOT RUST',len(v),v[0][3]); print(v[0][1].strip()); print('   rust:',v[0][2])
sys.stdout.flush()
