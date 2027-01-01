# [IR-LEAN-POISON] LLVM IR as MLIR's generic syntax, with no promise lost.
#
# MLIR's importer keeps `nsw`, `nuw`, `inbounds` and the like, and `ir_lean`
# carries them into Lean. It drops `samesign` on a comparison and the metadata
# on a load without a word, and keeps the range a function gives for its own
# answer where no instruction sees it. Each is spelled out here as a call to a
# marker function before the import, and anything else that would be lost stops
# the gate. The calling gate has set mlir_bin.

# ensure_ir_lean OSPREY DEST: reuse a prebuilt ir_lean binary when CI staged one, or compile it once.
ensure_ir_lean() {
  local osprey=$1 dest=$2
  if [ -n "${IR_LEAN_BIN:-}" ] && [ -x "$IR_LEAN_BIN" ]; then
    ln -sf "$IR_LEAN_BIN" "$dest"
  else
    "$osprey" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$dest"
  fi
}

# read_functions GATE: `functions`, the ones that compiled-proofs.txt names for the gate. The gate proves those, and
# MutantKit is to judge the same ones, so there is one list. The gate has set root.
read_functions() {
  read -ra functions <<< "$(awk -F' [|] ' -v gate="$1" '$1 == gate {print $4}' "$root/scripts/proof/compiled-proofs.txt")"
  [ ${#functions[@]} -gt 0 ] || { echo "compiled-proofs.txt names no functions for $1" >&2; return 1; }
}

# Rewrite `samesign`, `!range`, `zext nneg` and the range on a `define` as marker
# calls. Each call stands for its first operand and is poison where the promise is
# broken, so what used that operand uses the call. Refuse what has no meaning in
# the Lean subset. `!noundef` needs nothing: the Lean memory faults on a word
# nothing wrote. `!prof` and `!dbg` do not change an answer. What a parameter
# promises binds the caller and is left to the theorem.
#
# Three things cannot be checked in one run, so each is taken out and NAMED as a
# `declare void @osprey.assumed.<name>()`, which ir_lean writes into its header:
#   strict_aliasing  `!tbaa`: the backend may take it that accesses of unrelated
#                    C types never touch the same bytes. True while the C obeys
#                    strict aliasing, which nothing here checks.
#   loops_end        `!llvm.loop` with `mustprogress`: a loop with no side effect
#                    that never ends is undefined. A theorem says nothing about a
#                    run that does not end. The other loop hints steer the
#                    optimiser alone; any hint not listed stops the gate.
#   one_thread       a thread-local global is one cell, and nobody else writes to
#                    memory read as `volatile` or atomic: the run is one thread's.
spell_promises() {
  awk '
    function refuse(why) { print "ir-import: line " FNR ": " why ": " $0 > "/dev/stderr"; refused = 1; exit 1 }
    # The marker `name` on the operand `first`, bound to `to`; `more` are its other operands.
    function mark(to, name, type, first, more) {
      kinds[name "." type] = "declare " type " @osprey.promise." name "." type "(" type (name == "range" ? ", " type : "") ", " type ")"
      print "  " to " = call " type " @osprey.promise." name "." type "(" type " " first more ")"
    }
    # Refuse the loop metadata `node` unless every hint in it is one known here.
    function loop_hints(node,    body, count, item, i, name) {
      if (!(node in tuple)) refuse("loop metadata that is not a list")
      body = tuple[node]; count = split(body, item, /, /)
      for (i = 1; i <= count; i++) {
        if (item[i] == node) continue
        name = (item[i] in tuple) ? tuple[item[i]] : ""
        if (name !~ /^!"llvm\.loop\.(mustprogress|unroll\.disable|unroll\.runtime\.disable|isvectorized|peeled\.count)"(, i32 [0-9]+)?$/)
          refuse("a loop hint with no known meaning")
        if (name == "!\"llvm.loop.mustprogress\"") assumed["loops_end"] = 1
      }
    }
    BEGIN {
      smallest["i8"] = "-128"; smallest["i16"] = "-32768"
      smallest["i32"] = "-2147483648"; smallest["i64"] = "-9223372036854775808"
    }
    FNR == NR {
      if ($0 ~ /^![0-9]+ = (distinct )?!\{.*\}$/) {
        body = $0; sub(/^![0-9]+ = (distinct )?!\{/, "", body); sub(/\}$/, "", body); tuple[$1] = body
      }
      if ($0 ~ /^![0-9]+ = !\{i[0-9]+ -?[0-9]+, i[0-9]+ -?[0-9]+\}$/) {
        ends = $0; sub(/^[^{]*\{i[0-9]+ /, "", ends); sub(/\}$/, "", ends)
        split(ends, end, /, i[0-9]+ /); low[$1] = end[1]; high[$1] = end[2]
      }
      next
    }
    / @llvm\.threadlocal\.address/ || /^  .*(load|store) (volatile|atomic) / || /^  .*(cmpxchg|atomicrmw) / { assumed["one_thread"] = 1 }
    /^ .*, !tbaa ![0-9]+/ { gsub(/, !tbaa ![0-9]+/, ""); assumed["strict_aliasing"] = 1 }
    /^ .*, !llvm\.loop ![0-9]+/ {
      node = $0; sub(/^.*, !llvm\.loop /, "", node); sub(/[^!0-9].*$/, "", node)
      loop_hints(node); sub(/, !llvm\.loop ![0-9]+/, "")
    }
    / = zext nneg / {
      line = $0; sub(/^.* = zext nneg /, "", line); split(line, word, " "); type = word[1]; value = word[2]
      if (!(type in smallest) || word[3] != "to" || word[4] !~ /^i[0-9]+,?$/) refuse("zext nneg of something other than a whole word")
      name = $1; kept = "%osprey.nneg." FNR
      # From 0 up to, but not with, the smallest word: exactly the words that are not negative.
      mark(kept, "range", type, value, ", " type " 0, " type " " smallest[type])
      rest = $0; sub(/^.* = zext nneg i[0-9]+ [^ ]+ /, "", rest)
      print "  " name " = zext " type " " kept " " rest
      next
    }
    / nneg / { refuse("nneg on something other than zext") }
    / = icmp samesign / {
      line = $0; sub(/^.* = icmp samesign /, "", line); split(line, word, " "); type = word[2]
      if (type !~ /^i[0-9]+$/) refuse("samesign on something that is not an integer")
      kept = "%osprey.samesign." FNR; rest = line; sub(/^[a-z]+ i[0-9]+ /, "", rest); split(rest, operand, /, /)
      mark(kept, "samesign", type, operand[1], ", " type " " operand[2])
      print "  " $1 " = icmp " word[1] " " type " " kept ", " operand[2]
      next
    }
    /^define / {
      range = $0; sub(/@.*$/, "", range); answers = ""
      if (range ~ /[ ]range\(/) {
        if (range !~ /[ ]range\(i[0-9]+ -?[0-9]+, -?[0-9]+\)/) refuse("a range that is not one pair of integers")
        sub(/^.*[ ]range\(/, "", range); sub(/\).*$/, "", range); split(range, given, /,? /)
        answers = given[1]; from = given[2]; to = given[3]
      }
    }
    / call .*[ ]range\(/ || / call range\(/ { refuse("a range on the answer of a call") }
    /^  ret / && answers != "" {
      kept = "%osprey.answer." FNR; sub(/,$/, "", $3)
      mark(kept, "range", answers, $3, ", " answers " " from ", " answers " " to)
      print "  ret " answers " " kept
      next
    }
    / = load .*, !range ![0-9]+/ {
      node = $0; sub(/^.*, !range /, "", node); sub(/[^!0-9].*$/, "", node)
      type = $4; sub(/,$/, "", type); sub(/, !range ![0-9]+/, "")
      if (!(node in low) || type !~ /^i[0-9]+$/) refuse("a range that is not one pair of integers")
      name = $1; kept = "%osprey.range." FNR; sub(/%[^ ]+ = /, kept " = "); print
      mark(name, "range", type, kept, ", " type " " low[node] ", " type " " high[node])
      next
    }
    /^ .*, ![a-z]/ {
      rest = $0; gsub(/, !(prof|dbg|noundef) ![0-9]+/, "", rest)
      if (rest ~ /, ![a-z][a-z0-9._]* ![0-9]+/) refuse("metadata the importer would drop")
    }
    { print }
    END {
      if (refused) exit 1
      for (kind in kinds) print kinds[kind]
      count = split("loops_end one_thread strict_aliasing", order, " ")
      for (i = 1; i <= count; i++) if (order[i] in assumed) print "declare void @osprey.assumed." order[i] "()"
    }
  ' "$1" "$1"
}

# import_ir <file.ll> <out.mlir>: what `ir_lean` reads. `<out.mlir>.ll` is the
# IR with its promises spelled out.
import_ir() {
  spell_promises "$1" > "$2.ll" || return 1
  "$mlir_bin/mlir-translate" --import-llvm "$2.ll" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$2"
}
