import subprocess,sys,os
R="/home/user/osprey/";T="src/toolchain/benchmarks/proof/tools/";B="scripts/proof/proof-guard/signed-breaks/rmp6zk-"
S="session_01Rmp6ZK4jnCoqEhf9fHiKDX"
D=[a for a in sys.argv[2:]]; M=eval(open("/tmp/machine").read()) if os.path.exists("/tmp/machine") else {}
def h(x):
    ls=[l.rstrip() for l in x.split("\n")]; ls=[l for l in ls if l]
    return subprocess.run(["git","hash-object","--stdin"],input="".join(l+"\n" for l in ls),capture_output=True,text=True,cwd=R).stdout.strip()
def claim(p,t):
    for d in D:
        f=f"{d}/{p}.answer"
        if os.path.exists(f):
            for l in open(f):
                c=l.rstrip("\n").split("\t")
                if c[0]=="claim" and c[1]==t: return h(c[2]),h(c[3])
    return None
flags=[
("equal_every","sameAsFalse(i1)","flags-same-as-false-asks-for-true","1","flags-everything-is-same-as-false","1",
 "an equality test against a constant that the compiler can see is folded to the right branch, for both constants and both sides of the sign",
 "it runs the instructions the compiler wrote, for each of the two values a flag has, against what equality means"),
("unequal_every","trueOtherThan(i1)","flags-nothing-differs-from-true","0","flags-true-other-than-is-same-as","1",
 "asking whether a flag differs from a written true or false gives yes only for the opposite flag",
 "two values are all there are, so running the emitted instructions on both leaves no case out"),
("and_every","falseAnd(i1)","flags-false-and-lets-the-other-through","1","flags-false-and-is-always-true","0",
 "a conjunction with a written constant never becomes true by itself, and never loses a true pair",
 "the four emitted bodies are compared with the truth table of and, not with another piece of the compiler"),
("or_every","orFalse(i1)","flags-or-false-is-always-true","0","flags-or-false-is-never-true","1",
 "a disjunction with a written constant keeps the other operand, unless the constant is true already",
 "whichever shortcut the compiler takes for the constant, its instructions are run and held to the truth table of or")]
wasm={"equal_every":("the WebAssembly build decides an equality with a written flag as the language says, on either side","these are the instructions of the module made for the browser, translated on their own, and both flags are tried"),
"unequal_every":("in a browser build, unlike a written flag means exactly the other flag and nothing else","the subject is the code for wasm32 and not the native one, and a flag has no third value"),
"and_every":("a page that joins a condition to a written constant with and takes the branch the source asks for","the wasm32 bodies are executed by the library's rules for each instruction and compared with the operator's table"),
"or_every":("a page that joins a condition to a written constant with or neither drops a true one nor invents one","each body from the wasm32 module gives its table for both flags, so a wrong fold would show")}
rows=[
("ChannelRulesProofs","runtime.ChannelRulesProofs.buffer_holds_every_cell","runtime.ChannelRules.bufferBytes","channel-bytes-for-one-cell-less","37","channel-bytes-stop-at-a-page","5000",
 "a program that makes a channel for n values gets eight bytes for each of them, so the last put stays inside the memory",
 "the size is compared with plain multiplication of whole numbers, and which capacities are let through is stated beside it"),
("DivisorMathProofs","codegen.DivisorMathProofs.zero_check_exact","codegen.DivisorMath.mayBeZero","divisor-even-ones-may-be-zero","6","divisor-only-looks-at-32-bits","12884901888",
 "the branch for a zero divisor goes away only for divisors with which every one of the four operations is exact",
 "exact is spelled out as quotient times divisor plus remainder in whole numbers, and a kept branch has to be one that can be taken"),
("FoldMathProofs","types.FoldMathProofs.sumFits_iff","types.FoldMath.sumFits","fold-sum-second-limit-from-a","9000000000000000000 200000000000000000","fold-sum-small-only","5000000 3",
 "adding two written numbers while compiling reports an overflow when the true sum is past 64 bits and at no other time",
 "the right side adds in whole numbers that have no end, so wrapping cannot hide on it"),
("FoldMathProofs","types.FoldMathProofs.differenceFits_iff","types.FoldMath.differenceFits","fold-difference-asks-the-sum","9000000000000000000 300000000000000000","fold-difference-signs-differ-is-refused","300 -7",
 "a subtraction of two constants is refused by the compiler exactly for a result that no int can hold",
 "both directions are claimed, so refusing a good pair is as wrong as letting a bad pair pass"),
("FoldMathProofs","types.FoldMathProofs.productFits_iff","types.FoldMath.productFits","fold-product-remainder-ignored","12 4611686018427387950","fold-product-32-bit-factors","3000000000 7",
 "constants are multiplied during compilation only where the wrapped answer is the real product",
 "the code divides the wrapped product back, and the claim is about the unbounded product, which are different ways to know"),
("FoldMathProofs","types.FoldMathProofs.negationFits_iff","types.FoldMath.negationFits","fold-negation-odd-only","46","fold-negation-only-of-32-bits","-5000000000",
 "a minus sign before a constant is folded for each int but the lowest one, whose opposite does not exist",
 "the lowest int is not named in the claim: it follows from asking whether the opposite lies in range"),
("IntervalMathProofs","bounded.IntervalMathProofs.cappedProduct_held","bounded.IntervalMath.cappedProduct","interval-product-past-the-end-is-zero","5000000000000 7000000000000","interval-product-held-at-32-bits","70000 70000",
 "an end of a range that is multiplied beyond int stops at the nearest int and never comes back from the other side",
 "the exact product is clamped by a definition that knows no overflow, and the shipped rule has to equal it for each pair"),
("WaitRulesProofs","runtime.WaitRulesProofs.cutoff_never_wraps","runtime.WaitRules.cutoffMs","wait-cutoff-in-ten-millisecond-steps","12345 678","wait-long-budget-is-cut-to-a-minute","100000 90000",
 "a fiber that may wait for some milliseconds is stopped after that many, even when the clock is near its last value",
 "it gives the exact moment as a sum of whole numbers, with the failed clock and the empty budget named apart"),
("EmittedHostRules","EmittedHostRules.win_mode_every","EmittedHostRt.osp_win_mode_bits","host-only-the-owner-writes-a-file","0 0","host-read-only-is-not-seen","1 0",
 "a program on Windows reads a file mode that says who may read, write or open the path, as its two attributes tell",
 "the mode is put together from the three rights for three groups, and the compiled function is run on all four cases"),
]
for w in ("","Wasm"):
    p="EmittedFlagConstants"+w
    for t,f,b,i,l,li,a,v in flags:
        if w: a,v=wasm[t]
        rows.append((p,f"{p}.{t}",f"EmittedFlagConstants{w}Mod.«{f}»",b,i,l,li,a,v))
for p,t,f,b,i,l,li,a,v in rows:
    if sys.argv[1] not in ("all",p): continue
    c=claim(p,t)
    if not c: print("MISSING",t,file=sys.stderr); continue
    line=f"{T}{p}.lean#{t} | {f} | {S} | {c[0]} | {c[1]} | {B}{b}.patch | {i} | lazy: {B}{l}.patch {li} | given: none | proves: {a} | valid: {v}"
    if p in M: line+=f" | machine: {M[p]}"
    print(line)
