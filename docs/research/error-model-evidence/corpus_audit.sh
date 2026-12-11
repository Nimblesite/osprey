#!/usr/bin/env bash
# Reproducible empirical audit of error & effect patterns across src/osprey/
set -euo pipefail
repo="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
cd "$repo"

count_src() {
  local dir="$1" pat="$2"
  grep -rn --include="*.osp" --include="*.ospml" --include="*.py" --include="*.ts" -E "$pat" "$dir" 2>/dev/null | wc -l | tr -d ' '
}

echo "=== Reproducible Corpus Audit (src/osprey: .osp, .ospml, .py, .ts only) ==="
echo "handle/handler Arith sites:              $(count_src src/osprey 'handl(e|er)\s+(static\s+)?Arith')"
echo "handle/handler Arith files:              $(grep -rnl --include='*.osp' --include='*.ospml' --include='*.py' --include='*.ts' -E 'handl(e|er)\s+(static\s+)?Arith' src/osprey 2>/dev/null | wc -l | tr -d ' ')"
echo "Arith arms returning literal 0/0.0/lhs:  $(count_src src/osprey '(overflow|divideByZero|remainderByZero)[^=]*=>\s*(0(\.0)?|lhs|l)\b')"
echo "Arith arms returning wrapped:            $(count_src src/osprey 'overflow[^=]*=>\s*wrapped\b')"
echo "Result ?: (all):                         $(count_src src/osprey '\?:')"
echo "Result ?: 0 or Error => 0:               $(count_src src/osprey 'Error.*=>\s*0(\.0)?\b|\?:\s*0(\.0)?\b')"
echo "Result ?: \"\":                            $(count_src src/osprey '\?:\s*""')"
echo "use ... <- flat bindings:                $(count_src src/osprey '\buse\s+.*<-')"
echo "andThen calls:                           $(count_src src/osprey '\bandThen\b')"
echo "control ops declared:                    $(count_src src/osprey '^\s*control\s+(abort\s+|once\s+|many\s+)?[a-zA-Z_][a-zA-Z0-9_]*\s*:')"
echo "control abort ops declared:              $(count_src src/osprey '^\s*control\s+abort\s+')"
echo "--- Production packages only (src/osprey/packages) ---"
echo "packages/ handle/handler Arith:          $(count_src src/osprey/packages 'handl(e|er)\s+(static\s+)?Arith')"
echo "packages/ Result ?: (all):               $(count_src src/osprey/packages '\?:')"
echo "packages/ Result ?: 0 or Error => 0:     $(count_src src/osprey/packages 'Error.*=>\s*0(\.0)?\b|\?:\s*0(\.0)?\b')"
echo "packages/ Error match arms:              $(count_src src/osprey/packages 'Error\s*[\{_]')"
echo "packages/ non-literal intDiv sites:      $(grep -rn --include='*.osp' --include='*.ospml' -E '\bintDiv\b' src/osprey/packages 2>/dev/null | grep -vE 'intDiv[^,\n]*[ ,]+[0-9]+\)?' | wc -l | tr -d ' ')"
