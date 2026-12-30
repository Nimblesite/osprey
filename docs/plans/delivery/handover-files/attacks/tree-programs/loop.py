import subprocess,re,sys,os,collections
# drop functions whose Rust does not compile, recording the first message of each, until the rest compiles
D=sys.argv[1]; S='/home/user/osprey'; GEN=os.environ.get('GEN',S+'/target/debug/examples/trees')
env=dict(os.environ,ELAN_TOOLCHAIN='leanprover/lean4:v4.25.0')
src=open(D+'/Fz.lean').read()
head='namespace Fz\n\n'; body=src[len(head):src.rindex('end Fz')]
defs=[x for x in re.split(r'(?m)^(?=def )',body) if x.strip()]
name=lambda d:d.split()[1]
bad=collections.OrderedDict()
for _ in range(40):
    open(D+'/Fz.lean','w').write(head+''.join(defs)+'end Fz\n')
    g=subprocess.run([GEN,'-',D+'/Fz.lean'],capture_output=True,text=True)
    if g.returncode: print('GEN',g.stderr[:300]); sys.exit(9)
    rust='#![allow(warnings)]\nuse std::collections::BTreeMap;\n'+g.stdout
    open(D+'/g.rs','w').write(rust)
    r=subprocess.run(['rustc','--edition','2021','--crate-type','lib','--emit=metadata','--error-format=short','-o',D+'/g.rmeta',D+'/g.rs'],capture_output=True,text=True)
    if r.returncode==0: break
    lines=rust.split('\n'); cur={}
    f=None
    for i,l in enumerate(lines,1):
        m=re.match(r'pub\(crate\) fn (\w+)',l)
        if m: f=m[1]
        cur[i]=f
    new=set()
    for m in re.finditer(r'g\.rs:(\d+):\d+: error(?:\[(\w+)\])?: (.*)',r.stderr):
        fn=cur[int(m[1])]
        if fn and fn not in bad: bad[fn]=((m[2] or 'syntax')+' '+m[3][:110],next(d for d in defs if name(d)==fn),lines[int(m[1])-1].strip()[:160]); new.add(fn)
    if not new: print(r.stderr[:1500]); break
    dead=set(new)
    while True:
        more={name(d) for d in defs if name(d) not in dead and any(re.search(r'\b'+x+r'\b',d) for x in dead)}
        if not more: break
        dead|=more
    defs=[d for d in defs if name(d) not in dead]
cls=collections.defaultdict(list)
for f,(m,d,l) in bad.items(): cls[re.sub(r'`[^`]*`','_',m)].append((len(d),d,l,m))
print('not Rust:',len(bad),'kept:',len(defs))
for k,v in sorted(cls.items(),key=lambda x:-len(x[1])):
    v.sort(); print('==',len(v),v[0][3]); print(v[0][1].strip()); print('   rust:',v[0][2])
