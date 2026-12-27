/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [GPU-DEVICE-FAULT]
The fault word of a compiled GPU kernel: what a failing lane writes, what the
runtime reads back, and how many lanes one dispatch may run.

The runtime's build writes `gpu_fault_rules_gen.h` from this file. The device
library (`gpu_device_lib.metal`) and `gpu_runtime.c` both call these
definitions, so the shader that packs a word and the host that reads it cannot
disagree. `GpuFaultRulesProofs.lean` is about them.

Not proved: the generator that writes the C (`osprey-lean`), the C and shader
compilers, that the device keeps the smallest word (`atomic_min`), and that the
kernels the compiler emits publish their own lane number.
-/

namespace runtime.GpuFaultRules

/-- The most lanes one dispatch of a kernel that may fail can run: lane numbers
    have 30 bits in the fault word. -/
def chunkMax : Int64 := 1073741823

/-- The fault word of a dispatch in which no lane failed: every bit of 32. -/
def noFault : Int64 := 4294967295

/-- What lane `lane` publishes for a fault of kind `kind` (1, 2 or 3): the lane
    sorts ahead of the kind, so the smallest word is the first failing lane's. -/
def faultWord (lane kind : Int64) : Int64 :=
  lane * 4 + kind

/-- The kind in a fault word. -/
def kindOf (word : Int64) : Int64 :=
  word - (word / 4) * 4

/-- Whether the word says a lane failed. -/
def faulted (word : Int64) : Bool :=
  word != noFault

/-- What a launch answers for a fault word. A dispatch that fails answers -1;
    a kernel's fault answers below that, one number for each kind. -/
def refusal (word : Int64) : Int64 :=
  -1 - kindOf word

/-- How many lanes the dispatch from lane `base` runs, of `count` in all. -/
def chunkLanes (count base : Int64) (mayFail : Bool) : Int64 :=
  let left := count - base
  if mayFail && left > chunkMax then chunkMax else left

end runtime.GpuFaultRules
