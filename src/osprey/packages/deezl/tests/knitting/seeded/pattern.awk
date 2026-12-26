# Writes one seeded knitting pattern whose rows fit.
# Usage: awk -v seed=N -f pattern.awk. Items: plain stitches, counts, groups, repeats to end and N times.
function r(n) { return int(rand() * n) }
# fill(B, depth): comma separated items that take exactly B stitches; sets LM to the stitches they leave
function fill(B, depth,   out, item, t, m, cnt, g, c, inner, sm, choice, word, acc) {
    out = ""; acc = 0
    while (B > 0) {
        choice = r(12); t = 0; m = 1; item = ""
        if (choice == 0 && depth < 2) {
            g = 1 + r(3); if (g > B) g = B
            c = 1 + r(3); if (g * c > B) c = 1
            inner = fill(g, depth + 1); sm = LM
            item = "(" inner ") " c; t = g * c; m = sm * c
        } else if (choice == 1 && B >= 2) { word = "k2tog"; t = 2 }
        else if (choice == 2 && B >= 2) { word = "ssk"; t = 2 }
        else if (choice == 3 && B >= 3) { word = "sk2p"; t = 3 }
        else if (choice == 4) { word = "kfb"; t = 1; m = 2 }
        else if (choice == 5) { word = "sl"; t = 1 }
        else if (choice == 6) { word = "p"; t = 1 }
        else if (choice == 7) { word = "yo"; t = 0 }
        else { word = "k"; t = 1 }
        if (item == "") {
            if (r(4) == 0 && t > 0 && B >= 2 * t) { cnt = 2 + r(2); if (t * cnt > B) cnt = 2; item = word " " cnt; t = t * cnt; m = m * cnt }
            else item = word
        }
        out = (out == "") ? item : out ", " item
        B -= t; acc += m
    }
    LM = acc
    return out
}
BEGIN {
    srand(seed)
    cast = (r(10) == 0) ? 1 + r(2) : (r(6) == 0 ? 100 + r(200) : 1 + r(40))
    rows = 1 + r(6); if (r(10) == 0) rows = 15 + r(15)
    text = "// generated knitting pattern, seed " seed "\n"
    if (r(3) == 0) text = text "\n"
    text = text "cast on " cast "\n"
    needle = cast
    for (k = 1; k <= rows; k++) {
        form = r(3)
        if (form == 0 || needle == 0) { body = fill(needle, 0); made = LM }
        else {
            u = 1 + r(4); c = 1 + r(3)
            if (form == 1 && u * c <= needle) {
                fixed = needle - u * c
                sep = (fixed > 0) ? fill(fixed, 0) ", " : ""; fm = (fixed > 0) ? LM : 0
                unit = fill(u, 0); um = LM
                body = sep "*" unit "* to end"; made = fm + um * c
            } else if (u * c <= needle) {
                fixed = needle - u * c
                sep = (fixed > 0) ? fill(fixed, 0) ", " : ""; fm = (fixed > 0) ? LM : 0
                unit = fill(u, 0); um = LM
                body = sep "*" unit "* " c " times"; made = fm + um * c
            } else { body = fill(needle, 0); made = LM }
        }
        text = text "row " k ": " body "\n"
        if (r(8) == 0) text = text "// a comment between rows\n"
        needle = made
    }
    printf "%s", text
}
