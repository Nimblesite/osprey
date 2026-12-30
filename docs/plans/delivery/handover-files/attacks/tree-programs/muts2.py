import subprocess,sys
R='/tmp/atk/osp/'; L=R+'src/toolchain/crates/osprey-lean/src/'
M={
'old_builds':('tree/lists.rs','matches!(op, Op::Cons | Op::Append) || builds(walk, rest)','matches!(op, Op::Cons | Op::Append) && (matches!(rest.as_ref(), Term::Call(..)) || builds(walk, rest))'),
'no_if':('tree/lists.rs','Term::If(_, yes, no) => builds(walk, yes) || builds(walk, no),','Term::If(..) => false,'),
'no_let':('tree/lists.rs','Term::Let(_, _, body) => builds(walk, body),\n        Term::Match','Term::Let(..) => false,\n        Term::Match'),
'no_match':('tree/lists.rs','Term::Match(_, arms) => arms.iter().any(|(_, arm)| builds(walk, arm)),','Term::Match(..) => false,'),
'shr_plain':('c.rs','if (a >= 0) return a >> (b & 63);\\n  return -(int64_t)(~(uint64_t)a >> (b & 63)) - 1;','return a >> (b & 63);'),
'ushr_31':('c.rs','uint64_t b) { return a >> (b & 63); }','uint64_t b) { return a >> (b & 31); }'),
'cast_div':('c.rs','if (b == -1) return @WORD@(','if (b == -1) return (int64_t)('),
'cast_implicit':('c.rs','if (b == -1) return @WORD@(','if (b == -1) return ('),
'no_borrowing':('tree/types.rs','if taken && *held == Held::Value && binds(pattern)','if taken && *held == Held::Value && binds(pattern) && known.is_empty()'),
'no_replaced':('tree/owned.rs','loops::changing(def).unwrap_or_else(|| replaced(def))','loops::changing(def).unwrap_or_else(|| replaced(def).into_iter().skip(9).collect())'),
}
for k in sys.argv[1:] or M:
    f,a,b=M[k]; s=open(L+f).read()
    if s.count(a)!=1: print('?? ',k,s.count(a)); continue
    open(L+f,'w').write(s.replace(a,b))
    r=subprocess.run(['cargo','test','-q','--no-fail-fast','--manifest-path',R+'src/toolchain/Cargo.toml','-p','osprey-lean'],capture_output=True,text=True)
    import re
    o=r.stdout+r.stderr
    print('==',k,'cargo test exit',r.returncode,sorted(set(re.findall(r'^    (\w[\w:]*)$',o,re.M)))[:6],[l for l in o.split('\n') if l.startswith('error')][:2],flush=True)
    if k in('no_let','no_if','no_match','old_builds','no_borrowing','no_replaced'):
        h=subprocess.run(['bash','scripts/proof/tree-holes.sh'],cwd=R,capture_output=True,text=True)
        print('   tree-holes exit',h.returncode,re.findall(r'FAIL \w+',h.stderr),flush=True)
    open(L+f,'w').write(s)
