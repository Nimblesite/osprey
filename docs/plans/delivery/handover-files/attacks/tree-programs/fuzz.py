import random,sys,subprocess,os,re
seed=int(sys.argv[1]); n=int(sys.argv[2]); out=sys.argv[3]
R=random.Random(seed); os.makedirs(out,exist_ok=True)
T={'W':'UInt32','B':'Bool','S':'String','LW':'List UInt32','LS':'List String','M':'List (String × UInt32)','P':'String × UInt32','O':'Option UInt32','LB':'List Bool','LP':'List (UInt32 × String)','MM':'List (String × List UInt32)','LLW':'List (List UInt32)'}
def A(t): return '('+T[t]+')' if ' ' in T[t] else T[t]
ITEM={'LW':'W','LS':'S','M':'P','LB':'B','LP':'Q','LLW':'LW'}
c=[0]
def nm(p='v'):
    c[0]+=1; return f'{p}{c[0]}'
def pick(env,t): 
    v=[a for a,b in env if b==t]; return R.choice(v) if v else None
def ex(t,env,d,H=()):
    """closed-off expression of type t, parenthesised if needed"""
    r=R.random()
    v=pick(env,t)
    if v and (d<=0 or r<.4): return v
    if d>0 and r<.52:
        k=R.choice(['if','let','m'])
        if k=='if': return f"(if {ex('B',env,d-1,H)} then {ex(t,env,d-1,H)} else {ex(t,env,d-1,H)})"
        if k=='let':
            u=R.choice(['LW','S','W','LS']); a=nm()
            return f"(let {a} := {ex(u,[] if R.random()<.1 else env,d-1,H) if u!='LS' or 1 else 0}; {ex(t,env+[(a,u)],d-1,H)})"
        o=pick(env,'O')
        if o: a=nm(); return f"(match {o} with | none => {ex(t,env,d-1,H)} | some {a} => {ex(t,env+[(a,'W')],d-1,H)})"
        p=pick(env,'P')
        if p: a,b=nm(),nm(); return f"(match {p} with | ({a}, {b}) => {ex(t,env+[(a,'S'),(b,'W')],d-1,H)})"
    hs=[h for h in H if h[2]==t]
    if hs and d>0 and R.random()<.3:
        h=R.choice(hs); return '('+h[0]+' '+' '.join(ex(u,env,d-1,H) for u in h[1])+')'
    if t=='W': return str(R.choice([0,1,2,3,7]))
    if t=='S':
        if d>0: return R.choice([lambda:f"({ex('S',env,d-1,H)} ++ {ex('S',env,d-1,H)})",lambda:f"(toString {pick(env,'W') or 3})"])()
        return R.choice(['"a"','"b"','"{x}"','""','"any"'])
    if t=='B':
        if d>0:
            k=R.randrange(5)
            if k==0: return f"({ex('W',env,d-1,H)} == {ex('W',env,d-1,H)})"
            if k==1: return f"({ex('S',env,d-1,H)} != {ex('S',env,d-1,H)})"
            if k==2: return f"(!{ex('B',env,d-1,H)})"
            if k==3: return f"({ex('B',env,d-1,H)} {R.choice(['&&','||'])} {ex('B',env,d-1,H)})"
            l=pick(env,'LW')
            if l: return R.choice([f"({l}.contains {ex('W',env,d-1,H)})",f"{l}.isEmpty"])
        return R.choice(['true','false'])
    if t=='O': return R.choice(['none',f"(some {ex('W',env,d-1,H)})"])
    if t=='P': return f"({ex('S',env,d-1,H)}, {ex('W',env,d-1,H)})"
    if t=='Q': return f"({ex('W',env,d-1,H)}, {ex('S',env,d-1,H)})"
    if t=='M': return R.choice(['[]',f"[({ex('S',env,d-1,H)}, {ex('W',env,d-1,H)})]"])
    if t in ITEM:
        if d>0 and R.random()<.5: return f"({ex(t,env,d-1,H)} ++ {ex(t,env,d-1,H)})"
        return '['+', '.join(ex(ITEM[t],env,d-1,H) for _ in range(R.randrange(3)))+']'
    raise Exception(t)
def walkdef(name,H):
    lt=R.choice(['LW','LW','LS','M','M']); rt=R.choice(['LW','LW','S','B','M','M','LS','W','LP','LB','LLW','O'])
    if rt=='M' and R.random()<.8: lt='M'
    ps=[(nm('p'),R.choice(['B','W','S','LW','O','LS','M','W','B'])) for _ in range(R.randrange(1,4))]
    xs=nm('xs'); place=R.randrange(len(ps)+1)
    allp=ps[:]; allp.insert(place,(xs,lt))
    if lt=='M' and R.random()<.5:
        a,b=nm(),nm(); pat=f'({a}, {b})'; ent=[(a,'S'),(b,'W')]
    else: a=nm(); pat=a; ent=[(a,ITEM[lt])]
    rest=nm('rest')
    def rec(env):
        s=[]
        for q,u in allp:
            if q==xs: s.append(rest)
            else: s.append(q if R.random()<.6 else ex(u,env,1,H))
        return '('+name+' '+' '.join(s)+')'
    def entry(env,d):
        # map entry, mostly keeping the name
        p=[x for x,u in env if (x,u) in ent and u=='P']; q=[x for x,u in env if (x,u) in ent and u=='S']
        k=R.random()
        if d>0 and k<.25: return f"(if {ex('B',env,1,H)} then {entry(env,d-1)} else {entry(env,d-1)})"
        if d>0 and k<.35: z=nm(); return f"(let {z} := {ex('W',env,1,H)}; {entry(env+[(z,'W')],d-1)})"
        if k<.42 or not (p or q): return ex('P',env,1,H)
        if p:
            if k<.7: return p[0]
            a,b=nm(),nm(); return f"(match {p[0]} with | ({a}, {b}) => ({a}, {ex('W',env+[(b,'W')],1,H)}))"
        return f"({q[0]}, {ex('W',env,1,H)})"
    def step(env,d,top=False):
        k=R.random()
        if d<=0 or k<.12: return rec(env) if R.random()<.8 else ex(rt,env,1,H)
        if k<.55 and rt not in('W','O'):
            tail=step(env,d-1)
            if rt=='M': return f"({entry(env,1)} :: {tail})"
            if rt=='B': return f"({ex('B',env,1,H)} {R.choice(['||','&&'])} {tail})"
            if rt!='S' and R.random()<.6: return f"({ex(ITEM[rt],env,1,H)} :: {tail})"
            return f"({ex(rt,env,1,H)} ++ {tail})"
        if k<.75: return f"(if {ex('B',env,1,H)} then {step(env,d-1)} else {step(env,d-1)})"
        if k<.88:
            u=R.choice(['LW','S','W','LS','B']); a=nm()
            return f"(let {a} := {ex(u,env,1,H)}; {step(env+[(a,u)],d-1)})"
        o=pick(env,'O'); w=pick(env,'W'); p=pick(env,'P'); s=pick(env,'S'); l=pick([e for e in env if e[0]!=xs],'LW')
        z=[]
        if o:
            a=nm(); z.append(lambda:f"(match {o} with | none => {step(env,d-1)} | some {a} => {step(env+[(a,'W')],d-1)})")
        if w: z.append(lambda:f"(match {w} with | 0 => {step(env,d-1)} | 1 => {step(env,d-1)} | _ => {step(env,d-1)})")
        if s: z.append(lambda:f"(match {s} with | \"a\" => {step(env,d-1)} | _ => {step(env,d-1)})")
        if p:
            a1,b1=nm(),nm(); z.append(lambda:f"(match {p} with | ({a1}, {b1}) => {step(env+[(a1,'S'),(b1,'W')],d-1)})")
        if l:
            a2,b2=nm(),nm(); z.append(lambda:f"(match {l} with | [] => {step(env,d-1)} | {a2} :: {b2} => {step(env+[(a2,'W'),(b2,'LW')],d-1)})")
        return R.choice(z)() if z else rec(env)
    base='[]' if rt=='M' and R.random()<.9 else ex(rt,ps,1,H)
    st=step(ps+ent,R.randrange(1,5))
    return f"def {name} "+' '.join(f'({q} : {T[u]})' for q,u in allp)+f" : {T[rt]} :=\n  match {xs} with\n  | [] => {base}\n  | {pat} :: {rest} => {st}\n",[u for _,u in allp],rt
def helper(name,H):
    ps=[(nm('p'),R.choice(['B','W','S','LW','P','O'])) for _ in range(R.randrange(1,4))]
    rt=R.choice(['LW','S','B','P','P','W'])
    return f"def {name} "+' '.join(f'({q} : {T[u]})' for q,u in ps)+f" : {T[rt]} := {ex(rt,ps,2,H)}\n",[u for _,u in ps],rt
gen=sys.argv[4]; ok=[]; H=[]; why={}
def trial(defs):
    open(out+'/one.lean','w').write('namespace Fz\n\n'+'\n'.join(defs)+'\nend Fz\n')
    r=subprocess.run([gen,'-',out+'/one.lean'],capture_output=True,text=True); return r.returncode==0,r.stderr
hs=[]
for i in range(12):
    s,a,r=helper(f'gh{i}',H)
    if trial(hs+[s])[0]: hs.append(s); H.append((f'gh{i}',a,r))
acc=0
i=0
while acc<n and i<n*20:
    s,a,r=walkdef(f'fw{i}',H); i+=1
    g,e=trial(hs+[s])
    if g: ok.append(s); acc+=1
    else:
        w=re.sub(r'`[^`]*`','_',e)[-110:].strip(); why[w]=why.get(w,0)+1
open(out+'/Fz.lean','w').write('namespace Fz\n\n'+'\n'.join(hs+ok)+'\nend Fz\n')
print('accepted',acc,'of',i,'maps',sum(1 for s in ok if ': List (String × UInt32) :=' in s))
for k,v in sorted(why.items(),key=lambda x:-x[1])[:12]: print(v,k)
