#!/usr/bin/env python3
"""Code-linked checks for `src/osprey/packages/overwatch/src/score_math.lean` ([MATH-CODE]).

Checks only the actual Lean source compiled into `overwatch::ScoreMath` by `osprey-math`:
  [A] `osprey math` generates every `def` in `score_math.lean` and executed `.ospml` files call `ScoreMath::*`
  [B] Lean 4.25.0 checks `proofs/ScoreMathProofs.lean` directly importing `score_math`; `#print axioms`
      confirms zero `sorryAx` and zero custom axioms
  [C] Live source mutations of `src/score_math.lean` cause Lean 4.25.0 to reject `ScoreMathProofs.lean`
  [D] Bit-exact Lean 4.25.0 vs compiled native Osprey ARC differential execution across all 8 functions
  [E] AST-extracted Z3 real-arithmetic checks parsed directly from `src/score_math.lean` (zero hand-written
      SMT copies), plus live source mutations falsified by Z3 (`sat`). Note: models `Float` as exact `Real`,
      not IEEE-754 binary64 rounding.

What this does not prove: anything about the surrounding `.ospml` engine, extractor, index, or detection accuracy.
"""
import os
import re
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[5]
OSPREY_BIN = Path(
    os.environ.get(
        "OSPREY_BIN",
        str(ROOT / "target/release/osprey")
        if (ROOT / "target/release/osprey").exists()
        else str(ROOT / "target/debug/osprey"),
    )
)
LEAN_BIN = Path(os.environ.get("LEAN_BIN", str(Path.home() / ".elan/bin/lean")))
if not LEAN_BIN.exists():
    found = shutil.which("lean")
    if found:
        LEAN_BIN = Path(found)

OW_SRC = ROOT / "src/osprey/packages/overwatch/src"
OW_PROOFS = ROOT / "src/osprey/packages/overwatch/proofs"
SCORE_MATH = OW_SRC / "score_math.lean"
SCORE_PROOFS = OW_PROOFS / "ScoreMathProofs.lean"


def run_cmd(cmd: list[str], cwd: Path = ROOT, env: dict | None = None, check: bool = True) -> subprocess.CompletedProcess:
    full_env = {**os.environ, **(env or {})}
    res = subprocess.run(cmd, cwd=cwd, env=full_env, capture_output=True, text=True, timeout=300)
    if check and res.returncode != 0:
        raise SystemExit(f"FAIL: {' '.join(cmd)}\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}")
    return res


def compile_and_run_kv(proj_dir: Path, name: str, roots: list[str], ns: str, osp_lines: list[str], bin_name: str) -> dict[str, str]:
    proj_dir.mkdir(parents=True, exist_ok=True)
    (proj_dir / "osprey.toml").write_text(
        f'[project]\nname = "{name}"\n'
        f'source_roots = [".", {", ".join(roots)}]\n'
        f'default_namespace = "{ns}"\nentry = "main.ospml"\n'
    )
    (proj_dir / "main.ospml").write_text("\n".join(osp_lines) + "\n")
    bin_path = proj_dir / bin_name
    run_cmd([str(OSPREY_BIN), str(proj_dir), "--compile", "--memory=arc", "--no-warnings", "-o", str(bin_path)])
    out_lines = run_cmd([str(bin_path)]).stdout.strip().splitlines()
    return dict(line.split("=", 1) for line in out_lines)


def gate_a_math_code_and_linkage() -> None:
    print("=== [A/E] Lean 4 [MATH-CODE] generation + active call-site linkage ===")
    gen = run_cmd([str(OSPREY_BIN), "math", str(SCORE_MATH)]).stdout
    defs = re.findall(r"^def\s+([A-Za-z0-9_]+)\s+", SCORE_MATH.read_text(), re.M)
    if not defs:
        raise SystemExit(f"FAIL: {SCORE_MATH} defines zero functions")
    for d in defs:
        if f"export {d}" not in gen:
            raise SystemExit(f"FAIL: osprey math did not export `{d}` from {SCORE_MATH}")
    callers = [
        OW_SRC / "score.ospml",
        ROOT / "src/osprey/packages/overwatch/ui/src/model.ospml",
        ROOT / "src/osprey/packages/overwatch/ui/src/signals.ospml",
        ROOT / "src/osprey/packages/overwatch/ui/src/view.ospml",
    ]
    caller_text = "\n".join(p.read_text() for p in callers if p.exists())
    called = [d for d in defs if f"ScoreMath::{d}" in caller_text]
    if not called:
        raise SystemExit("FAIL: zero definitions of ScoreMath called in executed Overwatch .ospml files")
    print(f"PASS [A/E]: score_math.lean -> {len(defs)} exported defs ({len(called)} directly invoked via ScoreMath::)")


def compile_score_math_olean(out_dir: Path, src: Path = SCORE_MATH) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    run_cmd([str(LEAN_BIN), "-o", str(out_dir / "score_math.olean"), str(src)], cwd=src.parent, env={"LEAN_PATH": str(out_dir)})


def gate_b_lean_proofs_and_axioms(work: Path) -> Path:
    print("=== [B/E] Lean 4.25.0 proof check of ScoreMathProofs.lean + #print axioms audit ===")
    if not LEAN_BIN.exists():
        raise SystemExit("FAIL: Lean 4.25.0 binary not found (~/.elan/bin/lean)")
    ver = run_cmd([str(LEAN_BIN), "--version"]).stdout.strip()
    if "4.25.0" not in ver:
        raise SystemExit(f"FAIL: expected Lean 4.25.0, got: {ver}")
    print(f"  toolchain: {ver}")

    olean_dir = work / "oleans"
    compile_score_math_olean(olean_dir)
    run_cmd([str(LEAN_BIN), "-o", str(olean_dir / "ScoreMathProofs.olean"), str(SCORE_PROOFS)], env={"LEAN_PATH": str(olean_dir)})
    print("  PASS ScoreMathProofs.lean checked by Lean 4.25.0")

    theorems = [f"overwatch.ScoreMathProofs.{m.group(1)}" for m in re.finditer(r"^theorem\s+([A-Za-z0-9_']+)", SCORE_PROOFS.read_text(), re.M)]
    audit_file = work / "axiom_audit.lean"
    audit_file.write_text("import ScoreMathProofs\n" + "\n".join(f"#print axioms {t}" for t in theorems) + "\n")
    res = run_cmd([str(LEAN_BIN), str(audit_file)], env={"LEAN_PATH": str(olean_dir)})

    allowed = {"propext", "Classical.choice", "Quot.sound"}
    axiom_free = 0
    for line in res.stdout.splitlines():
        if "sorryAx" in line or "sorry" in line:
            raise SystemExit(f"FAIL: sorryAx detected in axiom audit: {line}")
        if "does not depend on any axioms" in line:
            axiom_free += 1
        elif "depends on axioms:" in line:
            m = re.search(r"depends on axioms: \[(.*)\]", line)
            axs = {a.strip() for a in m.group(1).split(",") if a.strip()} if m else {"UNKNOWN"}
            extra = axs - allowed
            if extra:
                raise SystemExit(f"FAIL: forbidden custom axiom(s) {extra}: {line}")

    if len(theorems) < 9:
        raise SystemExit(f"FAIL: expected >= 9 code-linked ScoreMath theorems, found {len(theorems)}")
    print(f"PASS [B/E]: {len(theorems)} code-linked Lean 4.25.0 theorems verified (0 sorryAx, 0 custom axioms; {axiom_free} axiom-free)")
    return olean_dir


def gate_c_live_source_mutation_falsification(work: Path) -> None:
    print("=== [C/E] Live source-mutation falsification on ACTUAL executed score_math.lean ===")
    mutants = [
        ("score_math_drop_aside_upper", "else if w > 460 then 460 else w", "else w"),
        ("score_math_drop_aside_lower", "if w < 270 then 270", "if w < 270 then w"),
        ("score_math_drop_window_cap", "else if span > cap then cap else span", "else span"),
    ]
    orig = SCORE_MATH.read_text()
    for name, old_snip, new_snip in mutants:
        mdir = work / f"mut_{name}"
        mdir.mkdir(parents=True, exist_ok=True)
        if old_snip not in orig:
            raise SystemExit(f"FAIL: mutation target snippet not found in {SCORE_MATH} for {name}")
        mut_file = mdir / SCORE_MATH.name
        mut_file.write_text(orig.replace(old_snip, new_snip, 1))
        compile_score_math_olean(mdir / "oleans", src=mut_file)
        res = run_cmd([str(LEAN_BIN), str(SCORE_PROOFS)], env={"LEAN_PATH": str(mdir / "oleans")}, check=False)
        if res.returncode == 0:
            raise SystemExit(f"FAIL: Lean 4.25.0 FAILED to reject broken mutant `{name}`!")
        print(f"  CAUGHT mutant `{name}` -> Lean 4.25.0 rejected (exit={res.returncode})")
    print(f"PASS [C/E]: {len(mutants)}/{len(mutants)} source mutations on score_math.lean rejected by Lean 4.25.0")


def gate_d_bit_exact_lean_vs_osprey_oracle(work: Path, olean_dir: Path) -> None:
    print("=== [D/E] Bit-exact Lean 4.25.0 vs compiled Osprey execution oracle ===")
    cases = [
        ("clamp01_neg", "overwatch.ScoreMath.clamp01 (-0.5)", "ScoreMath::clamp01 (-0.5)", "float"),
        ("clamp01_mid", "overwatch.ScoreMath.clamp01 0.42", "ScoreMath::clamp01 0.42", "float"),
        ("clamp01_hi", "overwatch.ScoreMath.clamp01 2.75", "ScoreMath::clamp01 2.75", "float"),
        ("combined_mid", "overwatch.ScoreMath.combinedScore 0.6 0.9 0.35", "ScoreMath::combinedScore (0.6, 0.9, 0.35)", "float"),
        ("pairScore_floor", "overwatch.ScoreMath.pairScore 0.72 0.10 0.35", "ScoreMath::pairScore (0.72, 0.10, 0.35)", "float"),
        ("pairScore_boost", "overwatch.ScoreMath.pairScore 0.72 0.85 0.35", "ScoreMath::pairScore (0.72, 0.85, 0.35)", "float"),
        ("bandCode_clean", "overwatch.ScoreMath.bandCode 0.30 0.42 0.52", "ScoreMath::bandCode (0.30, 0.42, 0.52)", "int"),
        ("bandCode_review", "overwatch.ScoreMath.bandCode 0.45 0.42 0.52", "ScoreMath::bandCode (0.45, 0.42, 0.52)", "int"),
        ("bandCode_high", "overwatch.ScoreMath.bandCode 0.85 0.55 0.80", "ScoreMath::bandCode (0.85, 0.55, 0.80)", "int"),
        ("bandCode_inv", "overwatch.ScoreMath.bandCode 0.65 0.70 0.30", "ScoreMath::bandCode (0.65, 0.70, 0.30)", "int"),
        ("earlyStop_t", "overwatch.ScoreMath.shouldEarlyStop 0.41 0.42", "ScoreMath::shouldEarlyStop (0.41, 0.42)", "bool"),
        ("earlyStop_f", "overwatch.ScoreMath.shouldEarlyStop 0.42 0.42", "ScoreMath::shouldEarlyStop (0.42, 0.42)", "bool"),
        ("scorePermille", "overwatch.ScoreMath.scorePermille 0.8425", "ScoreMath::scorePermille 0.8425", "int"),
        ("clampAsideWidth_lo", "overwatch.ScoreMath.clampAsideWidth 120", "ScoreMath::clampAsideWidth 120", "int"),
        ("clampAsideWidth_hi", "overwatch.ScoreMath.clampAsideWidth 900", "ScoreMath::clampAsideWidth 900", "int"),
        ("clampWindowLines_lo", "overwatch.ScoreMath.clampWindowLines 1 80", "ScoreMath::clampWindowLines (1, 80)", "int"),
        ("clampWindowLines_hi", "overwatch.ScoreMath.clampWindowLines 100 18", "ScoreMath::clampWindowLines (100, 18)", "int"),
    ]

    lean_driver = [
        "import score_math",
        'def showF (x : Float) : String := if x.isNaN then "nan" else toString x.toBits',
        "def main : IO Unit := do",
    ]
    for name, expr, _, kind in cases:
        if kind == "float":
            lean_driver.append(f'  IO.println ("{name}=" ++ showF ({expr}))')
        else:
            lean_driver.append(f'  IO.println ("{name}=" ++ toString ({expr}))')
    lean_src = work / "oracle_lean.lean"
    lean_src.write_text("\n".join(lean_driver) + "\n")
    lean_out = run_cmd([str(LEAN_BIN), "--run", str(lean_src)], env={"LEAN_PATH": str(olean_dir)}).stdout.strip().splitlines()
    lean_map = dict(line.split("=", 1) for line in lean_out)

    osp_lines = ["namespace oracle", "import overwatch::ScoreMath", "main () ="]
    for name, _, expr, _ in cases:
        osp_lines.append(f'    print "{name}=${{toString ({expr})}}"')
    osp_lines.append("    0")
    osp_map = compile_and_run_kv(work / "oracle_osp", "score-math-oracle", [f'"{SCORE_MATH.resolve()}"'], "oracle", osp_lines, "oracle_bin")

    for name, _, _, kind in cases:
        lv = lean_map[name]
        ov = osp_map[name]
        if kind == "float":
            fval = float(ov)
            obits = "nan" if fval != fval else str(struct.unpack(">Q", struct.pack(">d", fval))[0])
            if lv != obits:
                raise SystemExit(f"FAIL oracle mismatch on `{name}`: Lean bits={lv} vs Osprey={ov} (bits={obits})")
        elif lv != ov:
            raise SystemExit(f"FAIL oracle mismatch on `{name}`: Lean={lv} vs Osprey={ov}")
    print(f"PASS [D/E]: {len(cases)}/{len(cases)} bit-exact matches between Lean 4.25.0 and compiled Osprey ARC binary")


def translate_lean_expr_to_smt(expr: str) -> str:
    tokens = re.findall(r"<=|>=|==|!=|&&|\|\||[()!+\-*/<>]|-?\d+\.\d+|-?\d+|[A-Za-z_][A-Za-z0-9_]*", expr)
    pos = 0

    def peek() -> str | None:
        return tokens[pos] if pos < len(tokens) else None

    def consume(expected: str | None = None) -> str:
        nonlocal pos
        tok = tokens[pos]
        if expected is not None and tok != expected:
            raise ValueError(f"Expected {expected}, got {tok}")
        pos += 1
        return tok

    def parse_expr() -> str:
        if peek() == "if":
            consume("if")
            c = parse_or()
            consume("then")
            t = parse_expr()
            consume("else")
            e = parse_expr()
            return f"(ite {c} {t} {e})"
        return parse_or()

    def parse_left_assoc(sub, ops_map: dict[str, str]) -> str:
        left = sub()
        while peek() in ops_map:
            smt_op = ops_map[consume()]
            right = sub()
            left = f"({smt_op} {left} {right})"
        return left

    def parse_or() -> str:
        return parse_left_assoc(parse_and, {"||": "or"})

    def parse_and() -> str:
        return parse_left_assoc(parse_cmp, {"&&": "and"})

    def parse_cmp() -> str:
        left = parse_add()
        if peek() in ("<", "<=", ">", ">=", "==", "!="):
            op = consume()
            right = parse_add()
            if op == "==":
                return f"(= {left} {right})"
            if op == "!=":
                return f"(not (= {left} {right}))"
            return f"({op} {left} {right})"
        return left

    def parse_add() -> str:
        return parse_left_assoc(parse_mul, {"+": "+", "-": "-"})

    def parse_mul() -> str:
        return parse_left_assoc(parse_unary, {"*": "*", "/": "/"})

    def parse_unary() -> str:
        if peek() == "!":
            consume("!")
            return f"(not {parse_unary()})"
        if peek() == "-":
            consume("-")
            return f"(- {parse_unary()})"
        return parse_app()

    def parse_atom() -> str:
        tok = peek()
        if tok == "(":
            consume("(")
            inner = parse_expr()
            consume(")")
            return inner
        if tok is None:
            raise ValueError("Unexpected EOF")
        consume()
        if tok.startswith("-") and tok[1:2].isdigit():
            return f"(- {tok[1:]})"
        return tok

    def parse_app() -> str:
        head = parse_atom()
        args = []
        stop = {None, ")", "then", "else", "+", "-", "*", "/", "<", "<=", ">", ">=", "==", "!=", "&&", "||"}
        while peek() not in stop:
            args.append(parse_atom())
        if not args:
            return head
        if head == "max":
            return f"(max_r {args[0]} {args[1]})"
        if head == "min":
            return f"(min_r {args[0]} {args[1]})"
        return f"({head} {' '.join(args)})"

    return parse_expr()


def extract_lean_defs_to_smt(lean_text: str, keep_names: set[str]) -> str:
    blocks = re.findall(r"^def\s+([A-Za-z0-9_]+)\s+([^\n]+)\s*:\s*(Float|Int64|Bool)\s*:=\s*(.*?)(?=\n\n|\n/--|\nend\b|\Z)", lean_text, re.S | re.M)
    type_map = {"Float": "Real", "Int64": "Int", "Bool": "Bool"}
    smt_defs = [
        "(define-fun max_r ((a Real) (b Real)) Real (ite (>= a b) a b))",
        "(define-fun min_r ((a Real) (b Real)) Real (ite (<= a b) a b))",
    ]
    extracted = set()
    for name, params_raw, ret_ty, body_raw in blocks:
        if name not in keep_names:
            continue
        extracted.add(name)
        params = []
        for grp in re.findall(r"\(([^)]+)\)", params_raw):
            names_part, ty_part = grp.split(":", 1)
            smt_ty = type_map[ty_part.strip()]
            for p in names_part.split():
                params.append(f"({p.strip()} {smt_ty})")
        lines = [ln.strip() for ln in body_raw.strip().splitlines() if ln.strip() and not ln.strip().startswith("--")]
        lets = []
        expr_lines = []
        for ln in lines:
            m = re.match(r"^let\s+([A-Za-z0-9_]+)\s*:=\s*(.+)$", ln)
            if m:
                lets.append((m.group(1), translate_lean_expr_to_smt(m.group(2))))
            else:
                expr_lines.append(ln)
        smt_body = translate_lean_expr_to_smt(" ".join(expr_lines))
        for var, val in reversed(lets):
            smt_body = f"(let (({var} {val})) {smt_body})"
        smt_defs.append(f"(define-fun {name} ({' '.join(params)}) {type_map[ret_ty]} {smt_body})")
    missing = keep_names - extracted
    if missing:
        raise SystemExit(f"FAIL: failed to auto-extract Lean defs {missing}")
    return "\n".join(smt_defs)


Z3_PROPERTIES = """
(push)
(declare-const x Real)
(assert (not (and (<= 0.0 (clamp01 x)) (<= (clamp01 x) 1.0) (= (clamp01 (clamp01 x)) (clamp01 x)))))
(check-sat)
(pop)

(push)
(declare-const x Real) (declare-const y Real)
(assert (<= x y))
(assert (not (<= (clamp01 x) (clamp01 y))))
(check-sat)
(pop)

(push)
(declare-const s Real) (declare-const l Real) (declare-const a Real)
(assert (not (and (<= 0.0 (combinedScore s l a)) (<= (combinedScore s l a) 1.0))))
(check-sat)
(pop)

(push)
(declare-const sim Real) (declare-const lit Real) (declare-const alpha Real)
(assert (not (and (<= 0.0 (pairScore sim lit alpha)) (<= (pairScore sim lit alpha) 1.0) (<= (clamp01 sim) (pairScore sim lit alpha)))))
(check-sat)
(pop)

(push)
(declare-const s1 Real) (declare-const s2 Real) (declare-const l Real) (declare-const a Real)
(assert (<= s1 s2))
(assert (not (<= (pairScore s1 l a) (pairScore s2 l a))))
(check-sat)
(pop)

(push)
(declare-const s Real) (declare-const l1 Real) (declare-const l2 Real) (declare-const a Real)
(assert (<= l1 l2))
(assert (not (<= (pairScore s l1 a) (pairScore s l2 a))))
(check-sat)
(pop)

(push)
(declare-const s1 Real) (declare-const s2 Real) (declare-const rev Real) (declare-const hi Real)
(assert (<= s1 s2))
(assert (not (and (<= 0 (bandCode s1 rev hi)) (<= (bandCode s1 rev hi) 2) (<= (bandCode s1 rev hi) (bandCode s2 rev hi)))))
(check-sat)
(pop)

(push)
(declare-const s1 Real) (declare-const s2 Real) (declare-const rev Real) (declare-const hi Real)
(assert (<= s2 s1))
(assert (shouldEarlyStop s1 rev))
(assert (not (= (bandCode s2 rev hi) 0)))
(check-sat)
(pop)
"""


def gate_e_auto_extracted_z3(work: Path) -> None:
    print("=== [E/E] Auto-extracted AST-to-Z3 real-arithmetic checks + live source mutations ===")
    orig = SCORE_MATH.read_text()
    keep = {"clamp01", "combinedScore", "pairScore", "bandCode", "shouldEarlyStop"}
    smt_checks = f"(set-logic ALL)\n{extract_lean_defs_to_smt(orig, keep)}\n{Z3_PROPERTIES}"
    smt_file = work / "auto_extracted_score_math.smt2"
    smt_file.write_text(smt_checks)
    out = run_cmd(["z3", str(smt_file)]).stdout.strip().splitlines()
    if out != ["unsat"] * 8:
        raise SystemExit(f"FAIL: auto-extracted Z3 check failed: {out}\nSMT:\n{smt_checks}")

    z3_mutants = [
        ("clamp01_drop_upper", "else if x > 1.0 then 1.0 else x", "else x"),
        ("pairScore_drop_max", "combinedScore c (max c l) alpha", "combinedScore c l alpha"),
        ("bandCode_drop_hi_guard", "let hi := max (clamp01 highThresh) rev", "let hi := clamp01 highThresh"),
    ]
    for name, old_snip, new_snip in z3_mutants:
        if old_snip not in orig:
            raise SystemExit(f"FAIL: Z3 mutation target missing for {name}")
        mut_smt = f"(set-logic ALL)\n{extract_lean_defs_to_smt(orig.replace(old_snip, new_snip, 1), keep)}\n{Z3_PROPERTIES}"
        mf = work / f"z3_mut_{name}.smt2"
        mf.write_text(mut_smt)
        mout = run_cmd(["z3", str(mf)]).stdout.strip().splitlines()
        if "sat" not in mout:
            raise SystemExit(f"FAIL: Z3 did not find counterexample for mutant `{name}`: {mout}")
        print(f"  CAUGHT Z3 mutant `{name}` (sat counterexample)")

    print("PASS [E/E]: 8/8 AST-extracted Z3 real-arithmetic properties unsat + 3/3 source mutations falsified")


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="osprey_overwatch_proofs_") as tmp:
        work = Path(tmp)
        gate_a_math_code_and_linkage()
        olean_dir = gate_b_lean_proofs_and_axioms(work)
        gate_c_live_source_mutation_falsification(work)
        gate_d_bit_exact_lean_vs_osprey_oracle(work, olean_dir)
        gate_e_auto_extracted_z3(work)
    print("\nall 5 code-linked ScoreMath checks passed")


if __name__ == "__main__":
    main()
