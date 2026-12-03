// [MEM-OWNERSHIP-STATIC-VERIFICATION-COMPILER] Interpret the native live counters and peak bytes
// as 64-bit words. Reject unknown instructions and control flow.
import { operand, runtimeCfg } from './runtime-returns.mjs'

const conditional = /^br i1 (%[\w.]+), label %([\w.]+), label %([\w.]+)$/

function accountInstruction(line, cells, values) {
  const load = /^(%[\w.]+) = load i64, ptr @(g_live|g_live_bytes|g_peak_bytes), align 8$/.exec(line)
  const store = /^store i64 (%[\w.]+), ptr @(g_live|g_live_bytes|g_peak_bytes), align 8$/.exec(line)
  const op = /^(%[\w.]+) = (add|sub|icmp ugt) i64 (%[\w.]+), (-?\d+|%[\w.]+)$/.exec(line)
  if (load) values.set(load[1], operand(cells, load[2]))
  else if (store && cells.has(store[2])) cells.set(store[2], operand(values, store[1]))
  else if (op) {
    const right = op[4], negative = right.startsWith('-')
    const operator = op[2] === 'icmp ugt' ? ' > ' : op[2] === 'add' && !negative ? ' + ' : ' - '
    if (negative && op[2] !== 'add') throw Error('unsupported signed counter operand')
    const value = right.startsWith('%') ? operand(values, right) : right.replace(/^-/, '')
    values.set(op[1], '(' + operand(values, op[3]) + operator + value + ')')
  } else throw Error('unsupported accounting instruction: ' + line)
}

function trackedPath(cfg, label, cells, values, seen = []) {
  if (!cfg.has(label) || seen.includes(label)) throw Error('unsupported accounting path')
  const block = cfg.get(label)
  for (const line of block.slice(0, -1)) accountInstruction(line, cells, values)
  const end = block.at(-1)
  if (end === 'ret void') return '(' + [...cells.values()].join(', ') + ')'
  const visit = to => trackedPath(cfg, to, new Map(cells), new Map(values), [...seen, label])
  const br = conditional.exec(end)
  if (br) return '(if ' + operand(values, br[1]) + ' then ' + visit(br[2]) + ' else ' + visit(br[3]) + ')'
  return visit(/^br label %([\w.]+)$/.exec(end)?.[1])
}

export function liveAccounting(ir, name) {
  const { arg: size, cfg, entry } = runtimeCfg(ir, name, 'i64')
  const guard = /^(%[\w.]+) = load i1, ptr @g_arc_track, align 4$/.exec(entry[0])
  const br = conditional.exec(entry[1])
  if (entry.length !== 2 || !guard || !br || guard[1] !== br[1]) throw Error('unsupported tracking switch')
  const cells = new Map([['g_live', 'objects'], ['g_live_bytes', 'bytes']])
  if (name === 'arc_live_inc') cells.set('g_peak_bytes', 'peak')
  const path = label => trackedPath(cfg, label, new Map(cells), new Map([[size, 'size']]))
  return '  if tracking then ' + path(br[2]) + ' else ' + path(br[3])
}

// Reflect the unconditional prefix, up to and including the header state store.
// The header parameter denotes the pointer actually returned by arc_hdr(body).
// The free stores the pooled sentinel first, then debits the live counters on
// the tracking arm alone: the fast arm is taken only when tracking is off, where
// the debit is the identity, so both arms leave the counters as the debit says.
export function reclaimPrefix(ir) {
  const { arg: body, cfg, entry } = runtimeCfg(ir, 'arc_free_or_recycle')
  const lines = [...cfg.values()].flat()
  const def = reg => lines.map(line => line.startsWith(reg + ' = ') ? line.slice(reg.length + 3) : null).find(Boolean)
  const hdr = /^(%[\w.]+) = (?:tail )?call (?:fastcc )?ptr @arc_hdr\(ptr (?:noundef )?(%[\w.]+)\)$/.exec(entry[0])
  const state = /^(%[\w.]+) = getelementptr inbounds (?:nuw )?i8, ptr (%[\w.]+), i64 (\d+)$/.exec(entry[1] ?? '')
  const store = /^store i32 (\d+), ptr (%[\w.]+), align \d+$/.exec(entry[2] ?? '')
  const branch = /^br i1 (%[\w.]+), label %([\w.]+), label %([\w.]+)(?:, !prof !\d+)?$/.exec(entry.at(-1))
  const calls = lines.filter(line => /@arc_live_dec\(/.test(line))
  const debit = /^(?:tail )?call (?:fastcc )?void @arc_live_dec\(i64 (?:noundef )?(%[\w.]+)\)$/.exec(cfg.get(branch?.[2])?.[0] ?? '')
  if (!hdr || hdr[2] !== body || !state || state[2] !== hdr[1] || !store || store[2] !== state[1] ||
      !branch || calls.length !== 1 || !debit) throw Error('unsupported reclamation prefix')
  // The fast arm must be guarded by the tracking flag: it is taken only with tracking off.
  const track = lines.find(line => /^%[\w.]+ = load i1, ptr @g_arc_track, align \d+$/.test(line))?.split(' ')[0]
  const guard = def(branch[1]) ?? ''
  if (!track || !(guard === 'select i1 ' + track + ', i1 true, i1 ' + guard.split(' ').at(-1) || guard.startsWith('or i1 ' + track + ',')))
    throw Error('unsupported reclamation guard')
  // The debited size: the header field the debit's argument was loaded from.
  const widen = /^zext i32 (%[\w.]+) to i64$/.exec(def(debit[1]) ?? '')
  const load = widen && /^load i32, ptr (%[\w.]+), align \d+$/.exec(def(widen[1]) ?? '')
  const size = load && /^getelementptr inbounds (?:nuw )?i8, ptr (%[\w.]+), i64 (\d+)$/.exec(def(load[1]) ?? '')
  if (!size || size[1] !== hdr[1]) throw Error('unsupported reclamation size')
  return '  (if tracking then emittedDebit tracking objects bytes ((header ' + size[2] +
    ').zeroExtend 64) else (objects, bytes), ' + state[3] + ', ' + store[1] + ')'
}
