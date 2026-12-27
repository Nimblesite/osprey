/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-ARC-COUNTERS] [GC-ARC-PERCEUS] The counters of live objects and live bytes.

   NOT THE SHIPPED BUILD. `EmittedArcCounters` is generated on every run by `scripts/proof/arc-ir-lean.sh` from
   `src/toolchain/compiler/runtime/memory_arc.c` with the archive's flags AND INLINING OFF, as the gate's clang
   compiles it. Each statement is about those LLVM instructions of `arc_live_inc` and `arc_live_dec`. In the
   archives the two functions are `static inline` and have no IR of their own: the compiler copies them into
   their callers, and nothing here is about those callers. The Linux and Windows archives are built with GCC.
   The counters run only when `OSPREY_ARC_DEBUG` is set (`g_arc_track`).

   The two functions keep their state in module globals. A state here holds each global as an allocation of its own
   ([IR-LEAN-GLOBALS]): `g_arc_track`, `g_live`, `g_live_bytes` and `g_peak_bytes`.

   What is covered:
   - `arc_live_inc` and `arc_live_dec`, for every word in every counter and every size: the exact word each leaves,
     and that neither writes a word while objects are not counted.
   - Called one after another in any order, the counters are the exact sums modulo `2 ^ 64`. So when every block
     that was counted in is counted out, both are back where they started, whatever happened between.

   What is not: the peak of live bytes over a sequence of calls (`every_trace` leaves it open; only a single
   call's peak is stated), threads (the caller holds the heap lock), and that the runtime calls each counter once
   for each block, which `memory_arc_tests` tests. -/
import LlvmSubset
import LlvmSubset.Counts
import EmittedArcCounters

namespace EmittedArcLiveCounters
open LlvmSubset

/-- One module global: its number from `ir_lean`, its size in bytes and the word it holds. -/
structure Global where
  address : Int
  size : Nat
  word : Val

def Global.blk (g : Global) : Blk := ⟨true, false, g.size, 0, [(0, g.word)], .global, 1, false, [(0, g.size)]⟩

/-- The allocation of global number `n + 1`: the one of `globals` with that number, or one that holds nothing. -/
def globalBlk (globals : List Global) (n : Nat) : Blk :=
  match globals.find? fun g => g.address == Int.ofNat ((n + 1) * 65536) with
  | some g => g.blk
  | none => ⟨true, false, 0, 0, [], .global, 1, false, []⟩

/-- The heap's counters between two calls: whether objects are counted, how many are live, their bytes, and the
    most bytes that were live at once. -/
def counters (track live bytes peak : Int) (log : Log) : St :=
  { St.empty with
    mem := (List.range 4).map (globalBlk
      [⟨EmittedArcCounters.«global:g_arc_track», 1, .int track⟩, ⟨EmittedArcCounters.«global:g_live», 8, .int live⟩,
       ⟨EmittedArcCounters.«global:g_live_bytes», 8, .int bytes⟩, ⟨EmittedArcCounters.«global:g_peak_bytes», 8, .int peak⟩])
    log := log }

/-- The allocation that holds the global `ir_lean` numbered `address`. -/
def blockOf (address : Int) : Nat := (address / 65536).toNat - 1

def track : Nat := blockOf EmittedArcCounters.«global:g_arc_track»
def liveAt : Nat := blockOf EmittedArcCounters.«global:g_live»
def bytesAt : Nat := blockOf EmittedArcCounters.«global:g_live_bytes»
def peakAt : Nat := blockOf EmittedArcCounters.«global:g_peak_bytes»

/-- Run compiled function `index` of `EmittedArcCounters` on `args`. It calls nothing. -/
def run (index : Nat) (args : List Val) : M Val :=
  match EmittedArcCounters.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks (fun _ _ => fault .noFunction) 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

-- A run stops at each of these where it depends on a word that the theorem leaves open.
attribute [local irreducible] asSigned unsigned keeps wrap signedAddFast signedSubFast intLt

/-! ### `arc_live_inc` and `arc_live_dec` -/

/-- Whether `bytes` live bytes are more than the most there were. -/
def newPeak (peak bytes : Int) : Bool := intLt (unsigned 64 peak) (unsigned 64 bytes)

/-- What a counted allocation reads and writes: the switch, both counters, the peak, and the peak again when it rises. -/
def incLog (rises : Bool) : Log :=
  (if rises then [(peakAt, .read peakAt)] else []) ++
    [(peakAt, .read peakAt), (bytesAt, .read bytesAt), (bytesAt, .read bytesAt), (liveAt, .read liveAt),
      (liveAt, .read liveAt), (track, .read track)]

def decLog : Log :=
  [(bytesAt, .read bytesAt), (bytesAt, .read bytesAt), (liveAt, .read liveAt), (liveAt, .read liveAt), (track, .read track)]

/-- `arc_live_inc(n)` while objects are counted, for every word in every counter: one more object, `n` more bytes,
    and the peak follows the bytes when they pass it. -/
theorem inc_exact (live bytes peak n : Int) (log : Log) :
    run EmittedArcCounters.«arc_live_inc» [.int n] (counters 1 live bytes peak log) =
      .ok (.int 0, counters 1 (wrap 64 (live + 1)) (wrap 64 (bytes + n))
        (if newPeak peak (wrap 64 (bytes + n)) then wrap 64 (bytes + n) else peak)
        (incLog (newPeak peak (wrap 64 (bytes + n))) ++ log)) := by
  rw [← signedAddFast_eq_add 65 live 1, ← signedAddFast_eq_add 65 bytes n]
  cases rises : newPeak peak (wrap 64 (signedAddFast 65 bytes n))
  · run_to_word
    rw (config := { transparency := .default }) [show intLt (unsigned 64 peak)
      (unsigned 64 (wrap 64 (signedAddFast 65 bytes n))) = false from rises]
    kernel_rfl
  · run_to_word
    rw (config := { transparency := .default }) [show intLt (unsigned 64 peak)
      (unsigned 64 (wrap 64 (signedAddFast 65 bytes n))) = true from rises]
    kernel_rfl

/-- `arc_live_dec(n)` while objects are counted, for every word: one object and `n` bytes less, the peak kept. -/
theorem dec_exact (live bytes peak n : Int) (log : Log) :
    run EmittedArcCounters.«arc_live_dec» [.int n] (counters 1 live bytes peak log) =
      .ok (.int 0, counters 1 (wrap 64 (live - 1)) (wrap 64 (bytes - n)) peak (decLog ++ log)) := by
  rw [show live - 1 = live + (-1) from rfl, ← signedAddFast_eq_add 65 live (-1), ← signedSubFast_eq_sub 65 bytes n]
  kernel_rfl

/-- While objects are not counted, neither call writes a word. -/
theorem inc_untracked (live bytes peak n : Int) (log : Log) :
    run EmittedArcCounters.«arc_live_inc» [.int n] (counters 0 live bytes peak log) =
      .ok (.int 0, counters 0 live bytes peak ((track, .read track) :: log)) := by kernel_rfl

theorem dec_untracked (live bytes peak n : Int) (log : Log) :
    run EmittedArcCounters.«arc_live_dec» [.int n] (counters 0 live bytes peak log) =
      .ok (.int 0, counters 0 live bytes peak ((track, .read track) :: log)) := by kernel_rfl

/-! ### Any calls, one after another -/

/-- One call of a counter with the size of its block. -/
inductive Call where
  | made (bytes : Int)
  | freed (bytes : Int)

/-- The compiled counters, called in the order of `calls`. -/
def runAll : List Call → St → Except Fault St
  | [], s => .ok s
  | .made n :: rest, s => (run EmittedArcCounters.«arc_live_inc» [.int n] s).bind fun (_, next) => runAll rest next
  | .freed n :: rest, s => (run EmittedArcCounters.«arc_live_dec» [.int n] s).bind fun (_, next) => runAll rest next

/-- The objects `calls` leave live, and their bytes, as plain integers: no word is wrapped here. -/
def netObjects : List Call → Int
  | [] => 0
  | .made _ :: rest => netObjects rest + 1
  | .freed _ :: rest => netObjects rest - 1

def netBytes : List Call → Int
  | [] => 0
  | .made n :: rest => netBytes rest + n
  | .freed n :: rest => netBytes rest - n

private theorem two_wide : 2 ≤ 64 := by decide

/-- A word plus a number, wrapped, is the sum wrapped: wrapping in between changes nothing. -/
theorem wrap_step (a b : Int) : wrap 64 (wrap 64 a + b) = wrap 64 (a + b) := by
  rw [wrap_eq_bmod 64 two_wide, wrap_eq_bmod 64 two_wide, wrap_eq_bmod 64 two_wide]
  exact Int.bmod_add_bmod

/-- The step a call adds, moved behind the steps of the calls after it. -/
private theorem moved (start step : Int) {later : Int} : start + step + later = start + (later + step) := by
  rw [Int.add_assoc, Int.add_comm step later]

theorem word_wraps (v : Int) : IsInt (wrap 64 v) := wrap_range 64 two_wide v

/-- [GC-ARC-PERCEUS] Whatever is allocated and freed, in whatever order and with whatever sizes: the two counters
    are the exact sums, modulo `2 ^ 64`. Nothing is lost between two calls and no call counts twice. -/
theorem every_trace (calls : List Call) :
    ∀ (live bytes peak : Int) (log : Log), IsInt live → IsInt bytes → ∃ (peak' : Int) (log' : Log),
      runAll calls (counters 1 live bytes peak log) =
        .ok (counters 1 (wrap 64 (live + netObjects calls)) (wrap 64 (bytes + netBytes calls)) peak' log') := by
  induction calls with
  | nil =>
    intro live bytes peak log hl hb
    refine ⟨peak, log, ?_⟩
    show Except.ok _ = _
    rw [show live + netObjects [] = live from Int.add_zero live, show bytes + netBytes [] = bytes from Int.add_zero bytes,
      kept hl, kept hb]
  | cons call rest ih =>
    intro live bytes peak log _ _
    cases call with
    | made n =>
      obtain ⟨peak', log', ran⟩ := ih (wrap 64 (live + 1)) (wrap 64 (bytes + n))
        (if newPeak peak (wrap 64 (bytes + n)) then wrap 64 (bytes + n) else peak)
        (incLog (newPeak peak (wrap 64 (bytes + n))) ++ log) (word_wraps _) (word_wraps _)
      refine ⟨peak', log', ?_⟩
      show (run EmittedArcCounters.«arc_live_inc» [.int n] _).bind _ = _
      rw [inc_exact]
      show runAll rest _ = _
      rw [ran, wrap_step, wrap_step]
      rw [moved live 1, moved bytes n]
      rfl
    | freed n =>
      obtain ⟨peak', log', ran⟩ := ih (wrap 64 (live - 1)) (wrap 64 (bytes - n)) peak (decLog ++ log)
        (word_wraps _) (word_wraps _)
      refine ⟨peak', log', ?_⟩
      show (run EmittedArcCounters.«arc_live_dec» [.int n] _).bind _ = _
      rw [dec_exact]
      show runAll rest _ = _
      rw [ran, show live - 1 = live + (-1) from rfl, show bytes - n = bytes + (-n) from Int.sub_eq_add_neg,
        wrap_step, wrap_step]
      rw [moved live (-1), moved bytes (-n), ← Int.sub_eq_add_neg, ← Int.sub_eq_add_neg]
      rfl

/-- [GC-ARC-PERCEUS] When every block that was counted in has been counted out, both counters are back at the words
    they started from: zero, on a heap that started empty. -/
theorem all_freed_is_where_it_started (calls : List Call) (none_left : netObjects calls = 0)
    (no_bytes_left : netBytes calls = 0) {live bytes : Int} (hl : IsInt live) (hb : IsInt bytes) (peak : Int)
    (log : Log) : ∃ (peak' : Int) (log' : Log),
      runAll calls (counters 1 live bytes peak log) = .ok (counters 1 live bytes peak' log') := by
  obtain ⟨peak', log', ran⟩ := every_trace calls live bytes peak log hl hb
  refine ⟨peak', log', ?_⟩
  rw [ran, none_left, no_bytes_left, Int.add_zero, Int.add_zero, kept hl, kept hb]

end EmittedArcLiveCounters
