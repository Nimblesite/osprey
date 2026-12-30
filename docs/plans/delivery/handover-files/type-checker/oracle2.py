import sys
sys.argv=[sys.argv[0]]+sys.argv[1:]
exec(open('/tmp/atk/oracle.py').read().split("bad=0")[0])
def run(path):
    res={}
    for line in open(path):
        name,mode,rest=line.rstrip("\n").split(" ",2)
        s,tt,p=name.split("-"); a,b=tt.split("_")
        parts=[x for x in rest.split("|") if x]
        if "Osprey" in rest: res[(name,mode)]="refused"; continue
        leak = mode=="arc" and not any("exit: 0 live objects" in x for x in parts)
        dt = a  # type the definition was built with
        def bb(t):
            # shapes whose value is fixed by the definition
            if s in ("konst","mk","applyMk"): return base(s,a)
            return base(s,t)
        if R[a] is None or R[b] is None: res[(name,mode)]="LEAK" if leak else "unchecked"; continue
        A,B=bb(a),bb(b)
        sep="," if p=="mapped" else " "
        exp={"top":f"{A} {B}","twofn":f"{A} {B}","local":f"{A} {B}","param":f"{A} {B}","localparam":f"{A} {B} {B} {B}","lamparam":f"{A} {B} {B} {B}","mapped":f"{A} {B}"}[p]
        res[(name,mode)]= "ok" if parts and parts[0]==exp and not leak else "BAD "+rest
    return res
new=run('m2/new_out.txt'); old=run('m2/old_out.txt')
from collections import Counter
c=Counter()
for k in sorted(new):
    o=old[k].split()[0]; n=new[k].split()[0]
    c[(o,n)]+=1
    if n in("BAD","LEAK") or (o=="ok" and n!="ok"): print(k,"old:",old[k][:80],"| new:",new[k][:160])
for k,v in sorted(c.items()): print("old",k[0],"-> new",k[1],":",v)
