import subprocess,re,os,sys
R='/tmp/atk/sig'; T='src/toolchain/benchmarks/proof/tools/'
C=[l for l in open('/tmp/atk/collect.log') if l.startswith('COPY')][-1].split()[1]+'/osprey'
def h(text):
    t=''.join(l.rstrip()+'\n' for l in text.splitlines() if l.rstrip())
    return subprocess.run(['git','-C',R,'hash-object','--stdin'],input=t,capture_output=True,text=True).stdout.strip()
def proof(ptext):
    files=[None]; out=[]
    i=0
    while i<len(files):
        t=ptext if files[i] is None else open(f'{R}/{files[i]}').read(); i+=1
        for m in re.findall(r'^import (.*)$',t,re.M):
            f=T+m.strip().replace('.','/')+'.lean'
            if os.path.isfile(f'{R}/{f}') and f not in files and not f.endswith('EmittedOperators.lean'): files.append(f)
        out.append(t if t.endswith('\n') else t+'\n')
    open('/tmp/atk/cat.lean','w').write(''.join(out))
    return subprocess.run([R+'/target/release/proof-coverage','code-hash','/tmp/atk/cat.lean'],capture_output=True,text=True,cwd=R).stdout.strip()
code=h(open(C+'/target/proof/compiled/operators-ir-lean/emitted/EmittedOperatorsMod.lean').read())
if __name__=='__main__':
    print('clean',proof(open('/tmp/atk/clean.lean').read()),'want 167d02c4'); print('code',code,'want c92ff133'); print('now',proof(open(R+'/'+T+'EmittedOperators.lean').read()))
