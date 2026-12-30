import sys,re
R={"int":"7","float":"1.5","str":"s","bool":"true","lf":"[1.5]","ls":'["a", "b"]',"li":"[1, 2]","rec":None,"nest":"[[1.5]]"}
L=dict(R); L["str"]='"s"'
def base(s,t):
    r,l=R[t],L[t]
    if r is None: return None
    q='"'+r.replace('"','\\"')+'"'
    return {"handlerTell":f'[{q}, "Ada"]',"konstArg":"k","lift":f"[{l}]","liftShow":f"[{q}]","lamlist":f"[{l}]"}.get(s,r)
bad=0; ok=0; refused=0
for line in open(sys.argv[1]):
    name,mode,rest=line.rstrip("\n").split(" ",2)
    s,t,p=name.split("-")
    parts=[x for x in rest.split("|") if x]
    if "cannot" in rest or "Osprey" in rest: refused+=1; continue
    b=base(s,t)
    leak = mode=="arc" and not any("exit: 0 live objects" in x for x in parts)
    if b is None:
        if leak: print("LEAK",line.strip()); bad+=1
        continue
    exp={"top2":f"{b} {b}","generic":f"{b} 1 {b} z","inlam":f"{b} 3"}.get(p,b)
    if parts[0]!=exp or leak: print("BAD",name,mode,"expected",exp,"got",rest); bad+=1
    else: ok+=1
print(ok,"ok",bad,"bad",refused,"refused")
