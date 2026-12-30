# The Auditor's open rows, for the plan

Last tested: PR 970 at d0cf8fae, 30 December 2026. Paste this whole: the Mac can't read the project folder. Nothing merges while rows 81, 65 and 90 are open.

## Row 81, critical: issue 995, memory safety

Broken: a value is read as another type. A generic function whose lambda returns `[x]` is called with `[x]` through a second lambda, once by `mapList` and once directly at another type.

`u1.osp`:

```osprey
fn S(a) = {
    let g = fn(x) => [x]
    "${g(a)} ${g("s")}"
}
fn V(b) = {
    let r = fn(x) => S([x])
    "${mapList([b], r)} ${r(true)}"
}
print(V(2.5))
```

- Command: `osprey u1.osp --run --quiet`, also with `--memory=arc`
- Prints: `["[[4612811918334230528]] [\"s\"]"] [[true]] ["s"]`
- Should print: `["[[2.5]] [\"s\"]"] [[true]] ["s"]`

### The 36 wrong programs

Every one is this program, with the K, D and B of its line put in:

```osprey
fn S(a) = {
    let g = fn(x) => [x]
    "${g(a)} ${g(K)}"
}
fn V(b) = {
    let r = fn(x) => S([x])
    "${mapList([b], r)} ${r(D)}"
}
print(V(B))
```

K is one of `"s"`, `3`, `["q"]`; D one of `true`, `"t"`, `[1]`; B one of `7`, `2.5`, `"w"`, `true`, `[7]`, `["w"]`. That makes 54 programs. The other 18 are right and have to stay right. Long numbers that differ from run to run are memory addresses. `\"` is shown as `"` here.

| Name | K | D | B | Printed, gc | Printed, arc | Should print |
|---|---|---|---|---|---|---|
| v1 | `"s"` | `true` | `2.5` | `["[[4612811918334230528]] ["s"]"] [[true]] ["s"]` | `["[[4612811918334230528]] ["s"]"] [[true]] ["s"]` | `["[[2.5]] ["s"]"] [[true]] ["s"]` |
| v2 | `"s"` | `true` | `"w"` | `["[[94803041837056]] ["s"]"] [[true]] ["s"]` | `["[[94871923081216]] ["s"]"] [[true]] ["s"]` | `["[["w"]] ["s"]"] [[true]] ["s"]` |
| v4 | `"s"` | `true` | `[7]` | `["[[140209373448016]] ["s"]"] [[true]] ["s"]` | `["[[93922590942272]] ["s"]"] [[true]] ["s"]` | `["[[[7]]] ["s"]"] [[true]] ["s"]` |
| v5 | `"s"` | `true` | `["w"]` | `["[[139953091643216]] ["s"]"] [[true]] ["s"]` | `["[[94245167346752]] ["s"]"] [[true]] ["s"]` | `["[[["w"]]] ["s"]"] [[true]] ["s"]` |
| v7 | `"s"` | `"t"` | `2.5` | `["[[4612811918334230528]] ["s"]"] [["t"]] ["s"]` | `["[[4612811918334230528]] ["s"]"] [["t"]] ["s"]` | `["[[2.5]] ["s"]"] [["t"]] ["s"]` |
| v9 | `"s"` | `"t"` | `true` | `["[[1]] ["s"]"] [["t"]] ["s"]` | `["[[1]] ["s"]"] [["t"]] ["s"]` | `["[[true]] ["s"]"] [["t"]] ["s"]` |
| v10 | `"s"` | `"t"` | `[7]` | `["[[140314124404560]] ["s"]"] [["t"]] ["s"]` | `["[[94757941138496]] ["s"]"] [["t"]] ["s"]` | `["[[[7]]] ["s"]"] [["t"]] ["s"]` |
| v11 | `"s"` | `"t"` | `["w"]` | `["[[140375718102864]] ["s"]"] [["t"]] ["s"]` | `["[[94264958645312]] ["s"]"] [["t"]] ["s"]` | `["[[["w"]]] ["s"]"] [["t"]] ["s"]` |
| v13 | `"s"` | `[1]` | `2.5` | `["[[4612811918334230528]] ["s"]"] [[[1]]] ["s"]` | `["[[4612811918334230528]] ["s"]"] [[[1]]] ["s"]` | `["[[2.5]] ["s"]"] [[[1]]] ["s"]` |
| v14 | `"s"` | `[1]` | `"w"` | `["[[94836899721216]] ["s"]"] [[[1]]] ["s"]` | `["[[94705074769920]] ["s"]"] [[[1]]] ["s"]` | `["[["w"]] ["s"]"] [[[1]]] ["s"]` |
| v15 | `"s"` | `[1]` | `true` | `["[[1]] ["s"]"] [[[1]]] ["s"]` | `["[[1]] ["s"]"] [[[1]]] ["s"]` | `["[[true]] ["s"]"] [[[1]]] ["s"]` |
| v17 | `"s"` | `[1]` | `["w"]` | `["[[139832406312784]] ["s"]"] [[[1]]] ["s"]` | `["[[94578784310336]] ["s"]"] [[[1]]] ["s"]` | `["[[["w"]]] ["s"]"] [[[1]]] ["s"]` |
| v19 | `3` | `true` | `2.5` | `["[[4612811918334230528]] [3]"] [[true]] [3]` | `["[[4612811918334230528]] [3]"] [[true]] [3]` | `["[[2.5]] [3]"] [[true]] [3]` |
| v20 | `3` | `true` | `"w"` | `["[[94318012809216]] [3]"] [[true]] [3]` | `["[[94674427191296]] [3]"] [[true]] [3]` | `["[["w"]] [3]"] [[true]] [3]` |
| v22 | `3` | `true` | `[7]` | `["[[140328861206352]] [3]"] [[true]] [3]` | `["[[94495409022016]] [3]"] [[true]] [3]` | `["[[[7]]] [3]"] [[true]] [3]` |
| v23 | `3` | `true` | `["w"]` | `["[[140023771449168]] [3]"] [[true]] [3]` | `["[[94557649536064]] [3]"] [[true]] [3]` | `["[[["w"]]] [3]"] [[true]] [3]` |
| v25 | `3` | `"t"` | `2.5` | `["[[4612811918334230528]] [3]"] [["t"]] [3]` | `["[[4612811918334230528]] [3]"] [["t"]] [3]` | `["[[2.5]] [3]"] [["t"]] [3]` |
| v27 | `3` | `"t"` | `true` | `["[[1]] [3]"] [["t"]] [3]` | `["[[1]] [3]"] [["t"]] [3]` | `["[[true]] [3]"] [["t"]] [3]` |
| v28 | `3` | `"t"` | `[7]` | `["[[140373806810960]] [3]"] [["t"]] [3]` | `["[[93916719223872]] [3]"] [["t"]] [3]` | `["[[[7]]] [3]"] [["t"]] [3]` |
| v29 | `3` | `"t"` | `["w"]` | `["[[140581599299408]] [3]"] [["t"]] [3]` | `["[[94187750716480]] [3]"] [["t"]] [3]` | `["[[["w"]]] [3]"] [["t"]] [3]` |
| v31 | `3` | `[1]` | `2.5` | `["[[4612811918334230528]] [3]"] [[[1]]] [3]` | `["[[4612811918334230528]] [3]"] [[[1]]] [3]` | `["[[2.5]] [3]"] [[[1]]] [3]` |
| v32 | `3` | `[1]` | `"w"` | `["[[94465664598016]] [3]"] [[[1]]] [3]` | `["[[93871028973568]] [3]"] [[[1]]] [3]` | `["[["w"]] [3]"] [[[1]]] [3]` |
| v33 | `3` | `[1]` | `true` | `["[[1]] [3]"] [[[1]]] [3]` | `["[[1]] [3]"] [[[1]]] [3]` | `["[[true]] [3]"] [[[1]]] [3]` |
| v35 | `3` | `[1]` | `["w"]` | `["[[140291777496912]] [3]"] [[[1]]] [3]` | `["[[94313389253696]] [3]"] [[[1]]] [3]` | `["[[["w"]]] [3]"] [[[1]]] [3]` |
| v37 | `["q"]` | `true` | `2.5` | `["[[4612811918334230528]] [["q"]]"] [[true]] [["q"]]` | `["[[4612811918334230528]] [["q"]]"] [[true]] [["q"]]` | `["[[2.5]] [["q"]]"] [[true]] [["q"]]` |
| v38 | `["q"]` | `true` | `"w"` | `["[[94767749259264]] [["q"]]"] [[true]] [["q"]]` | `["[[94583751254016]] [["q"]]"] [[true]] [["q"]]` | `["[["w"]] [["q"]]"] [[true]] [["q"]]` |
| v40 | `["q"]` | `true` | `[7]` | `["[[139682321844048]] [["q"]]"] [[true]] [["q"]]` | `["[[94375104767040]] [["q"]]"] [[true]] [["q"]]` | `["[[[7]]] [["q"]]"] [[true]] [["q"]]` |
| v41 | `["q"]` | `true` | `["w"]` | `["[[140112048588624]] [["q"]]"] [[true]] [["q"]]` | `["[[94784876807232]] [["q"]]"] [[true]] [["q"]]` | `["[[["w"]]] [["q"]]"] [[true]] [["q"]]` |
| v43 | `["q"]` | `"t"` | `2.5` | `["[[4612811918334230528]] [["q"]]"] [["t"]] [["q"]]` | `["[[4612811918334230528]] [["q"]]"] [["t"]] [["q"]]` | `["[[2.5]] [["q"]]"] [["t"]] [["q"]]` |
| v45 | `["q"]` | `"t"` | `true` | `["[[1]] [["q"]]"] [["t"]] [["q"]]` | `["[[1]] [["q"]]"] [["t"]] [["q"]]` | `["[[true]] [["q"]]"] [["t"]] [["q"]]` |
| v46 | `["q"]` | `"t"` | `[7]` | `["[[140705965016912]] [["q"]]"] [["t"]] [["q"]]` | `["[[94610914808896]] [["q"]]"] [["t"]] [["q"]]` | `["[[[7]]] [["q"]]"] [["t"]] [["q"]]` |
| v47 | `["q"]` | `"t"` | `["w"]` | `["[[140134832031568]] [["q"]]"] [["t"]] [["q"]]` | `["[[94559865308224]] [["q"]]"] [["t"]] [["q"]]` | `["[[["w"]]] [["q"]]"] [["t"]] [["q"]]` |
| v49 | `["q"]` | `[1]` | `2.5` | `["[[4612811918334230528]] [["q"]]"] [[[1]]] [["q"]]` | `["[[4612811918334230528]] [["q"]]"] [[[1]]] [["q"]]` | `["[[2.5]] [["q"]]"] [[[1]]] [["q"]]` |
| v50 | `["q"]` | `[1]` | `"w"` | `["[[93899491995648]] [["q"]]"] [[[1]]] [["q"]]` | `["[[94783437357056]] [["q"]]"] [[[1]]] [["q"]]` | `["[["w"]] [["q"]]"] [[[1]]] [["q"]]` |
| v51 | `["q"]` | `[1]` | `true` | `["[[1]] [["q"]]"] [[[1]]] [["q"]]` | `["[[1]] [["q"]]"] [[[1]]] [["q"]]` | `["[[true]] [["q"]]"] [[[1]]] [["q"]]` |
| v53 | `["q"]` | `[1]` | `["w"]` | `["[[140002003109712]] [["q"]]"] [[[1]]] [["q"]]` | `["[[94184399098944]] [["q"]]"] [[[1]]] [["q"]]` | `["[[["w"]]] [["q"]]"] [[[1]]] [["q"]]` |

Done when all 54 print the right answer under gc and arc, as a test in the repository that was red first.

## Row 65, high: issue 992, the deadline

Broken: [ERR-DEADLINE] in `docs/specs/language/0011-LightweightFibersAndConcurrency.md` says that a normal return at tick 9 survives a cleanup that ends at tick 10. Spec and proof agree, the code doesn't, so the compiler gets fixed.

`d1.osp`:

```osprey
fn cleaned(n) = try {
    n
} finally {
    sleep(120)
    print("cleaned")
}
fn text(r) = match r {
    Success { value } => "${value}"
    Error { message: DeadlineExceeded } => "late"
}
print(text(await(spawn(deadline: 60) cleaned(5))))
```

- Command: `osprey d1.osp --run --quiet --memory=gc`, then `arc`, then `ownership`
- Prints: `cleaned`, then `late`
- Should print: `cleaned`, then `5`

## Row 90, high: three signed theorems

`negationFits_iff`, `buffer_holds_every_cell` and `shift_reached` did not hold up on d0cf8fae.

- Command: `scripts/proof/compiled-proofs.sh --verdict`, after every share of `--judge` has run
- Printed: exit 1, with "1 of 2 agents have signed it" for the first two and "no break changes the answer for an ordinary input" for `shift_reached`
- Should print: exit 0, with all three as COUNTS
- cc40b760 on `claude/project-thread-oz2r1b` signs all three again. The Auditor ran `check-signatures.sh` on it: all three are good, each with two agents and different breaks. Merge it; the full verdict on the merged commit still has to run
- Not judged by the Auditor: the eight theorems of `EmittedFlagConstants` and `EmittedFlagConstantsWasm`, and `win_mode_every`. The next finished run's verdict decides.

## Row 91, low: a note silences another theorem

`noted` in `scripts/proof/compiled-proofs.sh` compares only the last part of a name. In one counting file:

```lean
/-- Mine. -/
theorem useful.beside : True := trivial

/-- CONSTRUCTED, NOT YET PROVEN. -/
theorem other.beside : True := trivial
```

- With MutantKit passing `useful.beside`, which nobody signed, the verdict says "pass, not counted yet" and is green
- It should be red: "its beside does not hold up: nobody signed it". Without the second theorem it is
- Fix: compare whole names, and plant this case in `source-breaks.sh`

## Row 92, low: refused programs

Both are refused with "Osprey cannot compile this code yet":

```osprey
fn S(a) = {
    let same = fn(x) => x
    let al = same
    "${al(a)} ${al(3)}"
}
print(S("w"))
```

should print `w 3`, and

```osprey
fn id(x) = x
fn compose(f, g) = fn(x) => f(g(x))
fn T(p) = {
    let it = compose(id, id)
    "${it(p)} ${it([1.5])}"
}
print(T([7]))
```

should print `[7] [1.5]`. 0.51.2 printed `[7] [4609434218613702656]` for the second one, so refusing it is better than before. Support them or log an issue.

## Row 84, low: authors of a moved file

A remark put behind every line of a moved file washes its author out of the author check. ProofGuard.md states this limit. Nothing to do unless the owner wants it closed.
