import sys
from collections import Counter
R={"int":"7","float":"1.5","str":"s","lf":"[1.5]"};L=dict(R);L["str"]='"s"'
def cls(path):
    res={}
    for line in open(path):
        name,mode,rest=line.rstrip("\n").split(" ",2)
        d,tt,uu=name.split("-");a,b=tt.split("_");u,u2=uu.split("_")
        parts=[x for x in rest.split("|") if x]
        if "Osprey" in rest or "error" in rest: res[(name,mode)]="refused";continue
        e=lambda t,u:(f"[{L[t]}]" if u=="map" else R[t])
        exp=e(a,u)+("" if b=="None" else " "+e(b,u2))
        leak=mode=="arc" and not any("exit: 0 live objects" in x for x in parts)
        res[(name,mode)]="ok" if parts and parts[0]==exp and not leak else ("LEAK " if parts and parts[0]==exp else "BAD ")+rest
    return res
new=cls("m3/new.txt");old=cls("m3/old.txt");c=Counter()
for k in sorted(new):
    o=old[k].split()[0];n=new[k].split()[0];c[(o,n)]+=1
    if n in("BAD","LEAK") or(o=="ok" and n!="ok"):print(k,old[k][:80],"|",new[k][:200])
for k,v in sorted(c.items()):print(k,v)
