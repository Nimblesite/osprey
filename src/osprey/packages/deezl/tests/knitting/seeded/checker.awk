# An independent checker for the knitting language, written without Deezl or Osprey.
# Stitches: k, p, sl take 1 and leave 1; yo takes 0 and leaves 1; k2tog, ssk take 2 and leave 1;
# sk2p takes 3 and leaves 1; kfb takes 1 and leaves 2. A count repeats a stitch; a group in brackets repeats its
# stitches; a repeat in stars runs "to end" (whole repeats only, as many as the needle allows) or a number of times.
# Exit codes: 0 valid (prints the expected lines), 2 malformed or unknown stitch, 3 a row takes the wrong count,
# 4 row numbers are not 1, 2, 3 in order, 5 a row with no stitches, 6 a row before the cast on.
function tokenise(s,   n, i, c, cur) {
    n = 0; cur = ""
    for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (c ~ /[a-z0-9]/) { cur = cur c; continue }
        if (cur != "") { n++; T[n] = cur; cur = "" }
        if (c == "(" || c == ")" || c == "*" || c == "," || c == ":") { n++; T[n] = c }
        else if (c != " " && c != "\t") { n++; T[n] = "?" c }
    }
    if (cur != "") { n++; T[n] = cur }
    NT = n; P = 1
}
function bad() { exit 2 }
function isnum(t) { return t ~ /^[0-9]+$/ }
function tookOf(w) {
    if (w == "k" || w == "p" || w == "sl" || w == "kfb") return 1
    if (w == "yo") return 0
    if (w == "k2tog" || w == "ssk") return 2
    if (w == "sk2p") return 3
    return -1
}
function madeOf(w) { return (w == "kfb") ? 2 : 1 }
function join(a, b) { return (a == "") ? b : (b == "") ? a : a " " b }
function rep(s, k,   out, i) {
    out = ""
    if (s == "") return ""
    for (i = 0; i < k; i++) out = join(out, s)
    return out
}
function took(s,   n, parts, i, t) {
    if (s == "") return 0
    n = split(s, parts, " "); t = 0
    for (i = 1; i <= n; i++) t += tookOf(parts[i])
    return t
}
function made(s,   n, parts, i, t) {
    if (s == "") return 0
    n = split(s, parts, " "); t = 0
    for (i = 1; i <= n; i++) t += madeOf(parts[i])
    return t
}
# one item: WORD [NUM], or ( items ) NUM
function item(   w, k, body) {
    if (P > NT) bad()
    if (T[P] == "(") {
        P++; body = items_until(")")
        if (P > NT || T[P] != ")") bad()
        P++
        if (P > NT || !isnum(T[P])) bad()
        k = T[P] + 0; P++
        return rep(body, k)
    }
    w = T[P]
    if (tookOf(w) < 0) bad()
    P++; k = 1
    if (P <= NT && isnum(T[P])) { k = T[P] + 0; P++ }
    return rep(w, k)
}
# comma separated items, up to (not including) the closing token
function items_until(ender,   out, part) {
    out = ""
    while (P <= NT && T[P] != ender) {
        if (T[P] == "*") bad()
        part = item()
        out = join(out, part)
        if (P <= NT && T[P] == ",") { P++; if (P > NT || T[P] == ender) bad() }
        else if (P <= NT && T[P] != ender) bad()
    }
    if (out == "") bad()
    return out
}
# the row body: segments separated by commas; a star segment is a repeat
function row_body(   nseg, body, k, type) {
    nseg = 0
    while (P <= NT) {
        if (T[P] == "*") {
            P++; body = items_until("*")
            if (P > NT || T[P] != "*") bad()
            P++
            if (P <= NT && T[P] == "to") {
                if (P + 1 > NT || T[P + 1] != "end") bad()
                P += 2; type = "R"
            } else if (P <= NT && isnum(T[P])) {
                k = T[P] + 0; P++
                if (P > NT || T[P] != "times") bad()
                P++; type = "F"; body = rep(body, k)
            } else bad()
        } else { body = item(); type = "F" }
        nseg++; SEGTYPE[nseg] = type; SEGW[nseg] = body
        if (P <= NT) { if (T[P] != ",") bad(); P++; if (P > NT) bad() }
    }
    return nseg
}
BEGIN { FS = "\n"; needle = -1; prev = 0; expect = 1 }
/^[ \t]*$/ { next }
/^[ \t]*\/\// { next }
{
    tokenise($0)
    if (NT == 0) next
    if (T[1] == "cast") {
        if (NT != 3 || T[2] != "on" || !isnum(T[3])) bad()
        needle = T[3] + 0; next
    }
    if (T[1] != "row") bad()
    if (needle < 0) exit 6
    if (NT < 4 || !isnum(T[2]) || T[3] != ":") bad()
    num = T[2] + 0
    if (num != prev + 1) { exit 4 }
    prev = num
    P = 4
    if (P > NT) exit 5
    nseg = row_body()
    fixed = 0; unit = 0
    for (s = 1; s <= nseg; s++) {
        if (SEGTYPE[s] == "F") fixed += took(SEGW[s]); else unit += took(SEGW[s])
    }
    count = (unit == 0) ? 0 : int((needle - fixed) / unit)
    words = ""
    for (s = 1; s <= nseg; s++) {
        if (SEGTYPE[s] == "F") words = join(words, SEGW[s])
        else words = join(words, rep(SEGW[s], count))
    }
    if (took(words) != needle) { printf "Row %d works %d stitches, but the row before leaves %d on the needle. Work exactly the stitches on the needle.\n", num, took(words), needle; stopped = 1; exit 3 }
    printf "row %d: %s = %d stitches on the needle\n", num, words, made(words)
    needle = made(words)
}
END { if (!stopped && (prev > 0 || needle >= 0)) printf "finished with %d stitches on the needle\n", needle }
