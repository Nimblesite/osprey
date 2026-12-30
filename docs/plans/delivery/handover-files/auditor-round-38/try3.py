exec(open('/tmp/ag3/r38/try2.py').read().split("C={")[0])
import itertools
C={}
vals=['7','2.5','"w"','true','[7]','["w"]']
for i,(k,other,b) in enumerate(itertools.product(['"s"','3','["q"]'],['true','"t"','[1]'],vals)):
    C[f'v{i}']=G.replace('"s"',k)%'[x]'+V%('S([x])',other,b)
sh=lambda v:v[1:-1] if v[0]=='"' else v
want={f'v{i}':f'["[[{b}]] [{k}]"] [[{o}]] [{k}]' for i,(k,o,b) in enumerate(itertools.product(['"s"','3','["q"]'],['true','"t"','[1]'],vals))}
def go(n):
    open(D+n+'.osp','w').write(C[n]+'\n'); r=[]
    for m in('gc','arc'):
        x=subprocess.run([O,D+n+'.osp','--run','--quiet','--memory='+m],capture_output=True,text=True,timeout=60); r+=[x.returncode,x.stdout.strip()[:120] or x.stderr[-110:]]
    return n,r
bad=0
with ThreadPoolExecutor(4) as ex:
    for n,r in ex.map(go,C):
        if any(c!=0 or o.replace('\\"','"')!=want[n] for c,o in zip(r[::2],r[1::2])):
            bad+=1; print(n,r,want[n])
print(bad,'of',len(C),'programs wrong')
