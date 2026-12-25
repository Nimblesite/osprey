# [IR-LEAN-POISON] LLVM IR as MLIR's generic syntax, with no promise lost.
#
# MLIR's importer keeps `nsw`, `nuw`, `inbounds` and the like, and `ir_lean`
# carries them into Lean. It drops `samesign` on a comparison and the metadata
# on a load without a word, and keeps the range a function gives for its own
# answer where no instruction sees it. Each is spelled out here as a call to a
# marker function before the import, and anything else that would be lost stops
# the gate. The calling gate has set mlir_bin.

# Rewrite `samesign`, `!range` and the range on a `define` as marker calls. Each
# call stands for its first operand and is poison where the promise is broken, so
# what used that operand uses the call. Refuse what has no meaning in the Lean
# subset. `!noundef` needs nothing: the Lean memory faults on a word nothing
# wrote. `!tbaa`, `!prof` and `!dbg` do not change an answer. What a parameter
# promises binds the caller and is left to the theorem.
spell_promises() {
  awk '
    function refuse(why) { print "ir-import: line " FNR ": " why ": " $0 > "/dev/stderr"; refused = 1; exit 1 }
    # The marker `name` on the operand `first`, bound to `to`; `more` are its other operands.
    function mark(to, name, type, first, more) {
      kinds[name "." type] = "declare " type " @osprey.promise." name "." type "(" type (name == "range" ? ", " type : "") ", " type ")"
      print "  " to " = call " type " @osprey.promise." name "." type "(" type " " first more ")"
    }
    FNR == NR {
      if ($0 ~ /^![0-9]+ = !\{i[0-9]+ -?[0-9]+, i[0-9]+ -?[0-9]+\}$/) {
        ends = $0; sub(/^[^{]*\{i[0-9]+ /, "", ends); sub(/\}$/, "", ends)
        split(ends, end, /, i[0-9]+ /); low[$1] = end[1]; high[$1] = end[2]
      }
      next
    }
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
      rest = $0; gsub(/, !(tbaa|prof|dbg|noundef) ![0-9]+/, "", rest)
      if (rest ~ /, ![a-z][a-z0-9._]* ![0-9]+/) refuse("metadata the importer would drop")
    }
    { print }
    END { if (!refused) for (kind in kinds) print kinds[kind] }
  ' "$1" "$1"
}

# import_ir <file.ll> <out.mlir>: what `ir_lean` reads. `<out.mlir>.ll` is the
# IR with its promises spelled out.
import_ir() {
  spell_promises "$1" > "$2.ll" || return 1
  "$mlir_bin/mlir-translate" --import-llvm "$2.ll" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$2"
}
