# awk -v near=N -f numbers.awk EXPECTED GOT: the same count of numbers, each within `near` of the expected one, or within
# that share of it when it is large.
function size(x) { return x < 0 ? -x : x }
{ sub(/^.*= /, "") }
FNR == NR { want[FNR] = $1; wanted = FNR; next }
{ got = FNR; if (size($1 - want[FNR]) > near * (size(want[FNR]) > 1 ? size(want[FNR]) : 1) && !far++) first = FNR }
END { if (got != wanted || far) { printf "%d numbers expected, %d printed, %d of them far off, the first on line %d\n", wanted, got, far, first; exit 1 } }
