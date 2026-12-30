import random,sys,os
# program generator + independent evaluator. Values: ('i',n) ('f',x) ('s',t) ('l',[..]) ('b',bool)
def txt(v,q=False):
    k,x=v
    if k=='s': return '"'+x+'"' if q else x
    if k=='l': return "["+", ".join(txt(y,True) for y in x)+"]"
    if k=='b': return "true" if x else "false"
    return str(x)
def lit(v):
    k,x=v
    if k=='s': return '"'+x+'"'
    if k=='l': return "["+", ".join(lit(y) for y in x)+"]"
    return txt(v)
CONST=[('i',3),('f',2.5),('s','s'),('l',[('i',4)]),('l',[('s','q')]),('b',True),('l',[('f',0.5)])]
class G:
    def __init__(s,seed):
        s.r=random.Random(seed); s.V=[]; s.T=[]; s.n=0
    def name(s,p): s.n+=1; return f"{p}{s.n}"
    # expression producing a value over env (name->fn(env)->value); returns (code, eval, prelude lines)
    def val(s,env,d,pre):
        r=s.r
        c=r.random()
        if d<=0 or c<.45:
            if r.random()<.75: n=r.choice(env); return n,(lambda e,n=n:e[n])
            v=r.choice(CONST); return lit(v),(lambda e,v=v:v)
        if c<.6:
            a,ea=s.val(env,d-1,pre); return f"[{a}]",(lambda e:('l',[ea(e)]))
        if not s.V: return s.val(env,0,pre)
        f,ef=r.choice(s.V)
        a,ea=s.val(env,d-1,pre);b,eb=s.val(env,d-1,pre)
        return s.route(f,a,b,pre),(lambda e:ef(ea(e),eb(e)))
    def route(s,f,a,b,pre):
        r=s.r;c=r.randrange(9)
        if c<3: return f"{f}({a}, {b})"
        n=s.name("k")
        if c==3: pre.append(f"let {n} = fn(x, y) => {f}(x, y)"); return f"{n}({a}, {b})"
        if c==4: pre.append(f"let {n} = {f}"); return f"{n}({a}, {b})"
        if c==5: pre.append(f"let {n} = keep({a})"); return f"{f}({n}(), {b})"
        if c==6: pre.append(f"let {n} = Held {{ one: {a}, two: {b} }}"); return f"{f}({n}.one, {n}.two)"
        if c==7: return f"apply({f}, {a}, {b})"
        pre.append(f"let {n} = fn() => {f}({a}, {b})"); return f"{n}()"
    def text(s,env,d,pre):
        r=s.r; parts=[];ev=[]
        for _ in range(r.randint(1,3)):
            if s.T and r.random()<.6:
                f,ef=r.choice(s.T);a,ea=s.val(env,1,pre);b,eb=s.val(env,1,pre)
                if r.random()<.2:
                    parts.append("${join(mapList(["+a+"], fn(x) => "+f+"(x, "+b+")), \"\")}")
                else: parts.append("${"+s.route(f,a,b,pre)+"}")
                ev.append(lambda e,ef=ef,ea=ea,eb=eb:ef(ea(e),eb(e)))
            else:
                a,ea=s.val(env,d,pre); parts.append("${"+a+"}"); ev.append(lambda e,ea=ea:txt(ea(e)))
        return '"'+"|".join(parts)+'"',(lambda e:"|".join(x(e) for x in ev))
    def prog(s):
        out=['type Held<A, B> = { one: A, two: B }','fn keep(v) = fn() => v','fn apply(f, x, y) = f(x, y)'];r=s.r
        for i in range(r.randint(3,6)):
            istext=r.random()<.6; f=("t" if istext else "v")+str(i); pre=[]
            c,ev=(s.text if istext else s.val)(["a","b"],2,pre)
            body="{\n"+"".join("    "+p+"\n" for p in pre)+"    "+c+"\n}"
            out.append(f"fn {f}(a, b) = {body}")
            (s.T if istext else s.V).append((f,lambda x,y,ev=ev:ev({"a":x,"b":y})))
        exp=[]
        for f,ef in s.T+s.V:
            for _ in range(2):
                x,y=r.choice(CONST),r.choice(CONST)
                out.append(f'print("${{{f}({lit(x)}, {lit(y)})}}")'); v=ef(x,y); exp.append(v if isinstance(v,str) else txt(v))
        return "\n".join(out)+"\n","\n".join(exp)+"\n"
d=sys.argv[1]; os.makedirs(d,exist_ok=True)
for i in range(int(sys.argv[2]),int(sys.argv[3])):
    p,e=G(i).prog(); open(f"{d}/{i}.osp","w").write(p); open(f"{d}/{i}.exp","w").write(e)
