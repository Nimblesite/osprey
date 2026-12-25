// Read the ownership code out of freshly compiled LLVM IR and print it as the Lean module OwnershipCode, in the
// words of OwnershipSteps.lean [MEM-OWNERSHIP-STATIC-VERIFICATION]. This file translates the complete reachable
// paths of the owned scalar list regressions: the Boolean parameter has two inhabitants, so it specializes both,
// resolving each phi by its actual predecessor. An unknown instruction stops it.
import { readFileSync } from 'node:fs'
import { liveAccounting, reclaimPrefix } from './live-accounting.mjs'
import { bodyPaths, popBody } from './worklist-drain.mjs'
import { childDrop, growthBytes, worklistPush } from './child-drop.mjs'
import { collisionRanges, retainedSlot, writtenSlot } from './list-slot.mjs'
import { mapMissFrame } from './map-miss.mjs'
import { resultMatch } from './result-take.mjs'
import { pairConstructor, pairWalk } from './record-ownership.mjs'
import { blocks as llvmBlocks, compatibilityReturns, nullDrop, operand as get, selectedPhi, runtimeReturns, tracePointer } from './runtime-returns.mjs'
const [source, irFile, listFile, mapFile, stringFile, heapFile, walkFile, hamtFile] = process.argv.slice(2)
const src = readFileSync(source, 'utf8').split('\n')
const ir = readFileSync(irFile, 'utf8')
function define(map, key, value = map.size) {
  if (map.has(key)) throw Error('duplicate definition ' + key)
  map.set(key, value)
  return value
}
function blocks(name, conditional) {
  const sig = 'i8\\* %\\$p0, i64 %\\$p1' + (conditional ? ', i1 %\\$p2' : '')
  const pattern = new RegExp('^define internal i8\\* @' + name + '\\$mono\\d+\\(' + sig + '\\) #\\d+ \\{\\n([^}]+)\\n\\}$', 'gm')
  const bodies = [...ir.matchAll(pattern)]
  if (bodies.length !== 1) throw Error('expected one specialization of ' + name)
  return llvmBlocks(bodies[0][1].split('\n').map(line => line.trim()))
}
const option = value => value === null ? 'none' : '(some ' + value + ')'
function instruction({ regs, slots, contents, bits, code }, line, previous) {
  let m
  if ((m = /^(%arc\.s\d+) = alloca i8\*$/.exec(line))) code.push('.reserve ' + define(slots, m[1]))
  else if ((m = /^store i8\* (null|%[\w$]+), i8\*\* (%arc\.s\d+)$/.exec(line))) {
    const v = m[1] === 'null' ? null : get(regs, m[1])
    contents.set(m[2], v)
    code.push('.store ' + get(slots, m[2]) + ' ' + option(v))
  } else if ((m = /^(%r\d+) = load i8\*, i8\*\* (%arc\.s\d+)$/.exec(line))) {
    const loaded = get(contents, m[2])
    define(regs, m[1], loaded)
    code.push('.load ' + get(slots, m[2]) + ' ' + option(loaded))
  } else if ((m = /^(%r\d+) = call i8\* @osprey_list_append_of\(i8\* (%[\w$]+), i64 %\$p1, i32 0\)$/.exec(line))) {
    code.push('.append ' + get(regs, m[2]) + ' ' + define(regs, m[1]))
  } else if ((m = /^(%r\d+) = call i8\* @osprey_list_append_take\(i8\* (%[\w$]+), i64 %\$p1, i32 0\)$/.exec(line))) {
    // The consuming append derives the new version, then frees its source: the
    // runtime's copy path does exactly that, and its in-place path returns the
    // same list where that free would have reclaimed the source's own blocks.
    const from = get(regs, m[2])
    code.push('.append ' + from + ' ' + define(regs, m[1]), '.free ' + option(from))
  } else if ((m = /^call void @osp_ownership_free\(i8\* (%[\w$]+)\)$/.exec(line))) {
    const reg = get(regs, m[1])
    code.push('.free ' + option(reg))
  }
  else if ((m = /^(%r\d+) = zext i1 (0|1|%\$p2) to i64$/.exec(line))) define(bits, m[1], get(bits, m[2]))
  else if ((m = /^(%r\d+) = icmp eq i64 (%r\d+), (%r\d+)$/.exec(line))) define(bits, m[1], get(bits, m[2]) === get(bits, m[3]))
  else if ((m = /^(%r\d+) = icmp ne i8\* (%r\d+), null$/.exec(line))) define(bits, m[1], get(regs, m[2]) !== null)
  else if ((m = /^(%r\d+) = (phi .+)$/.exec(line))) define(regs, m[1], selectedPhi(m[2], regs, previous))
  else throw Error('unsupported LLVM instruction: ' + line)
}
function trace(body, enabled) {
  const regs = new Map([['%$p0', 0]])
  const slots = new Map()
  const bits = new Map([['0', false], ['1', true], ['%$p2', enabled]])
  const code = []
  const state = { regs, slots, contents: new Map(), bits, code }
  return tracePointer(body, (line, prev) => instruction(state, line, prev), reg => get(bits, reg),
    reg => '[' + [...code, '.ret ' + get(regs, reg)].join(', ') + ']')
}
for (const definition of ['type Pair = { left: Box, right: Box }', 'fn pairUp(left, right) = Pair { left: left, right: right }', 'fn grow(xs, x) = listAppend(xs, x)', 'fn growWhen(xs, x, enabled) = if enabled { listAppend(xs, x) } else { xs }']) {
  if (!src.includes(definition)) throw Error('unsupported source: ' + definition)
}
const conditional = blocks('growWhen', true)
const list = runtimeReturns(listFile, 'osp_alloc_tagged_noinit')
const map = runtimeReturns(mapFile, 'osp_alloc_tagged_noinit')
const strings = runtimeReturns(stringFile, 'osp_alloc_string')
const renderer = runtimeReturns(irFile, 'osp_string_show', strings('osp_string_show'))
const heap = readFileSync(heapFile, 'utf8')
const listIR = readFileSync(listFile, 'utf8')
const hamt = readFileSync(hamtFile, 'utf8')
const walk = readFileSync(walkFile, 'utf8')
const stringOps = 'concat take drop substring to_upper to_lower trim_start trim_end trim reverse replace repeat pad_start pad_end from_codepoint'.split(' ')

// Each definition of the module: what it is, its signature, and what the IR says.
const definitions = [
  ['Whether the free entry returns before any heap operation, for a null pointer and for any other.',
    'immediateDropReturn (isNull : Bool) : Bool :=', '  ' + nullDrop(heapFile)],
  ['The body of `grow`.', 'emitted : List Instr :=', '  ' + trace(blocks('grow', false), false)],
  ['The path of `growWhen` for each value of its Boolean.', 'conditional (enabled : Bool) : List Instr :=',
    '  if enabled then ' + trace(conditional, true) + '\n  else ' + trace(conditional, false)],
  ['What `osprey_list_append_of` returns.', 'appendReturns : Origin :=', '  ' + list('osprey_list_append_of')],
  ['What `osprey_list_prepend_of` returns.', 'prependReturns : Origin :=', '  ' + list('osprey_list_prepend_of')],
  ['What `osprey_map_set_of` returns.', 'mapSetReturns : Origin :=', '  ' + map('osprey_map_set_of')],
  ['What the renderer of an erased string returns.', 'stringRenderReturns : Origin :=', '  ' + renderer('osp.any.str.string')],
  ['What each `osp_string_…` operation returns.', 'stringOpReturns : StringOp → Origin',
    stringOps.map(op => '  | .«' + op + '» => ' + strings('osp_string_' + op)).join('\n')],
  ['The layout word of `pairUp` and its writes of the two children, by word and newest first. The constructor owns '
    + 'both arguments and the allocator returns fresh storage.', 'emittedPair (left right : α) : Nat × List (Nat × α) :=', pairConstructor(ir)],
  ['The layout word and the walk that frees such a record.', 'pairWalk : Nat × List WalkEvent :=', pairWalk(walk)],
  ['What `arc_drop_child` does with a child, by the state its header holds, or none for a pointer the heap does not know.',
    'emittedChildDrop (child : α) : Option Nat → List (HeaderEffect α)', childDrop(heap)],
  ['The push of the worklist: the new depth, the byte offset written and the pointer stored there, or none where the '
    + 'buffer has to grow.', 'emittedPush (top cap child : Nat) : Option (Nat × Nat × Nat) :=', worklistPush(heap)],
  ['The size of the next worklist buffer in bytes, or none where the size would lose a bit.',
    'emittedGrowth (capacity : Nat) : Option Nat :=', growthBytes(walk)],
  ['The depth and the body handed to the dispatcher by one turn of the drain loop.',
    'emittedPop (depth : Nat) (memory : Nat → α) : Nat × α :=', popBody(heap)],
  ['Every path through the body dispatcher.', 'emittedBodyPaths : List (List BodyEvent) :=', bodyPaths(heap)],
  ['The live counters after a debit.', 'emittedDebit (tracking : Bool) (objects bytes size : BitVec 64) : BitVec 64 × BitVec 64 :=',
    liveAccounting(heap, 'arc_live_dec')],
  ['The live counters after a reclaim, and the (byte offset, value) of its first store into the header.',
    'emittedReclaimPrefix (tracking : Bool) (objects bytes : BitVec 64) (header : Nat → BitVec 32) :\n'
    + '    (BitVec 64 × BitVec 64) × Nat × BitVec 32 :=', reclaimPrefix(heap)],
  ['The live counters and the peak after a credit.',
    'emittedCredit (tracking : Bool) (objects bytes size peak : BitVec 64) : BitVec 64 × BitVec 64 × BitVec 64 :=',
    liveAccounting(heap, 'arc_live_inc')],
  ['The `Error` arm of `missing`, with and without a message.', 'emittedResultTake (present : Bool) : List ResultEvent :=',
    resultMatch(ir, src.join('\n'), 'missing')],
  ['The arms of `missingKept`.', 'emittedResultBorrow (success present : Bool) : List ResultEvent :=',
    resultMatch(ir, src.join('\n'), 'missingKept')],
  ['Whether `osp_release_unique` and `osp_collect` return at once.', 'compatibilityReturns : Bool × Bool :=', compatibilityReturns(heap)],
  ['After a recursive map removal that found nothing: what the enclosing frame releases, and what it returns.',
    'emittedMissFrame (_parent _child : Option Nat) : List (Option Nat) × Option Nat :=', mapMissFrame(hamt)],
  ['The slots retained by one turn of the loop that copies a list node.',
    'emittedSlotRetains (i slot : Fin 32) : List (Fin 32) :=', retainedSlot(listIR)],
  ['The byte offset and the value of the last store into the copied list node.',
    'emittedSlotWrite (slot : Fin 32) (_value : BitVec 64) : Nat × BitVec 64 :=', writtenSlot(listIR)],
  ['The words retained in a copied map collision: how many at the front, then where the rest starts and how many follow.',
    'emittedCollisionRanges (count atSlot : Fin 4294967296) : Fin 4294967296 × Option (Nat × Nat) :=', collisionRanges(hamt)],
  ['The byte offset and the value of the last store into the copied map collision.',
    'emittedCollisionWrite (slot : Fin 4294967296) (_value : BitVec 64) : Nat × BitVec 64 :=', writtenSlot(hamt, true)],
]
process.stdout.write(`import OwnershipSteps
/-! Generated by scripts/proof/ownership-lowering.mjs from freshly compiled LLVM IR. Do not edit. -/
namespace OwnershipCode
open OwnershipSteps
${definitions.map(([says, signature, body]) => `\n/-- ${says} -/\ndef ${signature}\n${body}\n`).join('')}
end OwnershipCode
`)
