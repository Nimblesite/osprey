# Agreements of up to 24 clauses, the days on which things happened, and what the rules make of both, worked out here from the
# written rules. nvalid agreements, nbad with a broken rule and nbad with broken words.
function pickp() { return PARTY[1 + int(rand() * NP)] }
function amountv() { r = rand(); return r < 0.1 ? 0 : r < 0.2 ? 1 : int(rand() * 5000) }
function dayv(m) { r = rand(); return r < 0.1 ? 0 : int(rand() * m) }
function add(k, p, q, a, d, t, w, wh, ds, cu, fe, ov) {
  n++; K[n] = k; P[n] = p; Q[n] = q; A[n] = a; D[n] = d; T[n] = t; W[n] = w; WH[n] = wh; DS[n] = ds; CU[n] = cu; FE[n] = fe; OV[n] = ov
}
function text(i) {
  if (K[i] == "pays") return sprintf("%s pays %s %d by day %d", P[i], Q[i], A[i], D[i])
  if (K[i] == "fee") return sprintf("%s pays %s %d by day %d or a late fee of %d", P[i], Q[i], A[i], D[i], FE[i])
  if (K[i] == "despite") return sprintf("%s pays %s %d by day %d despite line %d", P[i], Q[i], A[i], D[i], LN[OV[i]])
  if (K[i] == "delivers") return sprintf("%s delivers %s to %s by day %d", W[i], T[i], WH[i], D[i])
  if (K[i] == "relative") return sprintf("%s pays %s %d within %d days of delivery of %s", P[i], Q[i], A[i], DS[i], T[i])
  if (K[i] == "cut") return sprintf("%s pays %s %d less %d if %s is late", P[i], Q[i], A[i], CU[i], T[i])
  if (K[i] == "notice") return sprintf("%s may end with %d days notice", W[i], DS[i])
  return sprintf("%s must deliver %s to %s", W[i], T[i], WH[i])
}
function isdated(i) { return K[i] == "pays" || K[i] == "fee" || K[i] == "despite" || K[i] == "delivers" }
function deliverof(t,   i) { for (i = 1; i <= n; i++) if (K[i] == "delivers" && T[i] == t) return i; return 0 }
function anydelivery(   i) { for (i = 1; i <= n; i++) if (K[i] == "delivers") return 1; return 0 }
function randelivery(   i, c) { c = 0; for (i = 1; i <= n; i++) if (K[i] == "delivers") C[++c] = i; return C[1 + int(rand() * c)] }
# valid contract: each thing is delivered once, one amount per payer/payee/day, one override per target
function buildvalid(count,   i, r, p, q, a, d, tries, j, tg) {
  for (i = 0; i < count; i++) {
    r = rand()
    if (r < 0.2) {
      p = pickp(); q = pickp(); a = amountv(); d = dayv(400); tries = 0
      while (tries < 50 && ((p SUBSEP q SUBSEP d) in SEEN) && SEEN[p SUBSEP q SUBSEP d] != a) { d++; tries++ }
      SEEN[p SUBSEP q SUBSEP d] = a; add("pays", p, q, a, d, "", "", "", 0, 0, 0, 0)
    } else if (r < 0.3) {
      p = pickp(); q = pickp(); a = amountv(); d = dayv(400); tries = 0
      while (tries < 50 && ((p SUBSEP q SUBSEP d) in SEEN) && SEEN[p SUBSEP q SUBSEP d] != a) { d++; tries++ }
      SEEN[p SUBSEP q SUBSEP d] = a; add("fee", p, q, a, d, "", "", "", 0, 0, dayv(120), 0)
    } else if (r < 0.45 && UN < NT) {
      t = THING[++UN]; add("delivers", "", "", 0, dayv(400), t, pickp(), pickp(), 0, 0, 0, 0)
    } else if (r < 0.55 && anydelivery()) {
      j = randelivery(); add("relative", pickp(), pickp(), amountv(), 0, T[j], "", "", dayv(60), 0, 0, 0)
    } else if (r < 0.65 && anydelivery()) {
      j = randelivery(); add("cut", pickp(), pickp(), amountv(), 0, T[j], "", "", 0, dayv(300), 0, 0)
    } else if (r < 0.75 && NN < 2) {
      NN++; add("notice", "", "", 0, 0, "", pickp(), "", 1 + int(rand() * 20), 0, 0, 0)
    } else if (r < 0.85 && n > 0) {
      tg = 1 + int(rand() * n)
      if (K[tg] == "pays" || K[tg] == "fee" || K[tg] == "delivers") { if (!(tg in OVERRIDDEN)) { OVERRIDDEN[tg] = 1; add("despite", pickp(), pickp(), amountv(), dayv(400), "", "", "", 0, 0, 0, tg) } }
    } else {
      add("pays", pickp(), pickp(), amountv(), dayv(400), "", "", "", 0, 0, 0, 0)
    }
  }
  if (n == 0) add("pays", pickp(), pickp(), amountv(), dayv(400), "", "", "", 0, 0, 0, 0)
}
# line numbers: line 1 is a comment, blank lines come at random
function layout(   i, L) {
  L = 1
  for (i = 1; i <= n; i++) { if (rand() < 0.2) L++; LN[i] = ++L }
  TOTAL = L; TXT[1] = "// generated " seed "/" caseno
  for (i = 1; i <= TOTAL; i++) if (!(i in USED)) TXT[i] = ""
  for (i = 1; i <= n; i++) TXT[LN[i]] = text(i)
}
function addevent(day, t) { ne++; ED[ne] = day; ET[ne] = t }
function addevents(   i, j, tmp, x) {
  ne = 0
  for (i = 1; i <= n; i++) {
    if ((K[i] == "pays" || K[i] == "fee" || K[i] == "despite") && rand() < 0.6) addevent(dayv(D[i] + 15), P[i] " pays " Q[i] " " A[i])
    if (K[i] == "delivers" && rand() < 0.7) addevent(dayv(D[i] + 15), W[i] " delivers " T[i] " to " WH[i])
    if (K[i] == "delivers" && rand() < 0.25) addevent(dayv(D[i] + 30), W[i] " delivers " T[i] " to " WH[i])
    if (K[i] == "relative" && rand() < 0.4) addevent(dayv(80), P[i] " pays " Q[i] " " A[i])
    if (K[i] == "notice" && rand() < 0.5) addevent(dayv(120), W[i] " gives notice")
  }
  for (j = 0; j < int(rand() * 4); j++) addevent(dayv(300), pickp() " pays " pickp() " " amountv())
  for (i = ne; i > 1; i--) { j = 1 + int(rand() * i); tmp = ED[i]; ED[i] = ED[j]; ED[j] = tmp; tmp = ET[i]; ET[i] = ET[j]; ET[j] = tmp }
}
function firstday(t,   i, best) { best = -1; for (i = 1; i <= ne; i++) if (ET[i] == t && (best < 0 || ED[i] < best)) best = ED[i]; return best }
function hasev(t, due,   i) { for (i = 1; i <= ne; i++) if (ET[i] == t && ED[i] <= due) return 1; return 0 }
function anyev(t,   i) { for (i = 1; i <= ne; i++) if (ET[i] == t) return 1; return 0 }
function noticeday(i) { var = firstday(W[i] " gives notice"); return var < 0 ? -1 : var + DS[i] }
function endday(   i, best, d) { best = -1; for (i = 1; i <= n; i++) if (K[i] == "notice") { d = noticeday(i); if (d >= 0 && (best < 0 || d < best)) best = d }; return best }
function overrider(i,   j) { for (j = 1; j <= n; j++) if (K[j] == "despite" && OV[j] == i) return LN[j]; return 0 }
function emit(s) { OUT = OUT s "\n" }
function expectvalid(   i, j, key, dkey, st, due, ov, base, owed, late, dl, f, cnt) {
  OUT = ""; ENDAT = endday()
  for (i = 1; i <= n; i++) {
    ov = overrider(i)
    if (K[i] == "pays" || K[i] == "fee" || K[i] == "despite" || K[i] == "delivers") {
      key = K[i] == "delivers" ? W[i] " delivers " T[i] " to " WH[i] : P[i] " pays " Q[i] " " A[i]
      dutyline(i, key, D[i], "")
    } else if (K[i] == "relative") {
      key = P[i] " pays " Q[i] " " A[i]; j = deliverof(T[i]); dkey = W[j] " delivers " T[j] " to " WH[j]; st = firstday(dkey)
      if (ov) emit("OVERRIDDEN line " LN[i] ": " key " is replaced by line " ov)
      else if (st < 0) emit("OPEN     line " LN[i] ": " key " has no start, because " dkey " never happened")
      else dutyline(i, key, st + DS[i], " (" DS[i] " days after " dkey " on day " st ", line " LN[j] ")")
    } else if (K[i] == "cut") {
      base = P[i] " pays " Q[i]; j = deliverof(T[i]); dkey = W[j] " delivers " T[j] " to " WH[j]; st = firstday(dkey)
      if (ov) emit("OVERRIDDEN line " LN[i] ": " P[i] " pays " Q[i] " " A[i] " less " CU[i] " is replaced by line " ov)
      else if (st < 0) emit("OPEN     line " LN[i] ": nothing owed yet, because " dkey " never happened")
      else {
        late = st > D[j]; owed = late ? A[i] - CU[i] : A[i]
        if (anyev(base " " owed)) emit("PAID     line " LN[i] ": " base " " owed)
        else if (late) emit("OWED     line " LN[i] ": " base " " owed " (" A[i] " less " CU[i] ", because " dkey " was late on day " st ", line " LN[j] ")")
        else emit("OWED     line " LN[i] ": " base " " owed " (" dkey " was on time)")
      }
    } else if (K[i] == "notice") {
      d = noticeday(i)
      if (d < 0) emit("NOTICE   line " LN[i] ": " W[i] " gives no notice")
      else emit("NOTICE   line " LN[i] ": " W[i] " gives notice, so the agreement ends on day " d)
    }
  }
}
# one dated duty: overridden, cancelled, met, or missed (with a late fee when the clause has one)
function dutyline(i, key, due, note,   ov, f) {
  ov = overrider(i)
  if (ov) { emit("OVERRIDDEN line " LN[i] ": " key " is replaced by line " ov); return }
  if (ENDAT >= 0 && due > ENDAT) { emit("CANCELLED line " LN[i] ": " key " by day " due " falls after the agreement ends on day " ENDAT); return }
  if (hasev(key, due)) { emit("MET    line " LN[i] ": " key " by day " due note); return }
  if (K[i] == "fee" && FE[i] > 0) { emit("MISSED line " LN[i] ": " key " by day " due note "\nFEE      line " LN[i] ": " P[i] " pays " Q[i] " " FE[i] " is owed, because " key " was not paid by day " due); return }
  emit("MISSED line " LN[i] ": " key " by day " due note)
}
function expectrefusals(   i, j, c) {
  OUT = ""
  for (i = 1; i <= n; i++) {
    if (K[i] == "bare") emit("Line " LN[i] ": " W[i] " must deliver " T[i] " to " WH[i] ", but no day is set. Give it a deadline.")
    if (K[i] == "relative" && !deliverof(T[i])) emit("Line " LN[i] ": " T[i] " is never delivered, so the payment within " DS[i] " days of it has no start date.")
    if (K[i] == "cut" && !deliverof(T[i])) emit("Line " LN[i] ": " T[i] " is never delivered, so the cut for late delivery has nothing to be late against.")
    for (j = 1; j <= n; j++) if (j != i) {
      if (K[i] == "delivers" && K[j] == "delivers" && T[i] == T[j] && D[i] != D[j]) emit("Line " LN[i] ": " T[i] " is promised with two different deadlines. Keep one delivery day.")
      if (K[i] == "pays" && K[j] == "pays" && P[i] == P[j] && Q[i] == Q[j] && D[i] == D[j] && A[i] != A[j]) emit("Line " LN[i] ": " P[i] " is asked to pay " Q[i] " both " A[i] " and " A[j] " by day " D[i] ". Keep one amount.")
      if (K[i] == "despite" && K[j] == "despite" && OV[i] == OV[j] && A[i] != A[j]) emit("Line " LN[i] ": Two clauses override line " LN[OV[i]] " with different amounts. Keep one override.")
    }
  }
}
function put(file, words) { printf "%s", words > file; close(file) }
function save(name, expected,   dir, written, events, i) {
  dir = sprintf("%s/%04d-%s", out, made++, name); system("mkdir -p " dir)
  for (i = 1; i <= TOTAL; i++) written = written TXT[i] "\n"
  for (i = 1; i <= ne; i++) events = events ED[i] " " ET[i] "\n"
  put(dir "/program", written); put(dir "/input", events); put(dir "/expected", expected)
}
# what the rules say of the agreement that stands: the refusals when there are any, or else what everyone owes
function judged() { layout(); addevents(); expectrefusals(); if (OUT != "") return "refused exactly\n" OUT; expectvalid(); return OUT }
function reset() { delete K; delete P; delete Q; delete A; delete D; delete T; delete W; delete WH; delete DS; delete CU; delete FE; delete OV; delete LN; delete TXT; delete SEEN; delete OVERRIDDEN; delete USED; delete C; n = 0; ne = 0; TOTAL = 0; UN = 0; NN = 0 }
BEGIN {
  srand(seed); NP = split("Ann Bob2 Cy Dana Eli Fay G Hal9", PARTY, " "); NT = split("Logo Guide Keys Score Report Files T1 Vow", THING, " ")
  for (c = 1; c <= nvalid; c++) {
    caseno = c; reset(); buildvalid(c % 10 == 0 ? 12 + int(rand() * 12) : 1 + int(rand() * 6))
    save("agreement", judged())
  }
  for (c = 1; c <= nbad; c++) {
    caseno = c; reset(); buildvalid(2 + int(rand() * 4)); k = c % 6
    if (k == 0) { add("bare", "", "", 0, 0, "", "", "", 0, 0, 0, 0); K[n] = "bare"; W[n] = pickp(); T[n] = THING[1 + int(rand() * NT)]; WH[n] = pickp(); name = "bare" }
    if (k == 1) { add("relative", pickp(), pickp(), amountv(), 0, "Ghost", "", "", dayv(60), 0, 0, 0); name = "ghost-relative" }
    if (k == 2) { add("cut", pickp(), pickp(), amountv(), 0, "Ghost", "", "", 0, dayv(300), 0, 0); name = "ghost-cut" }
    if (k == 3) { if (!anydelivery()) add("delivers", "", "", 0, dayv(300), THING[1 + int(rand() * NT)], pickp(), pickp(), 0, 0, 0, 0); j = randelivery(); add("delivers", "", "", 0, D[j] + 1 + int(rand() * 9), T[j], pickp(), pickp(), 0, 0, 0, 0); name = "two-deadlines" }
    if (k == 4) { i = 1 + int(rand() * n); if (K[i] == "pays") { add("pays", P[i], Q[i], A[i] + 1 + int(rand() * 9), D[i], "", "", "", 0, 0, 0, 0); name = "contradiction" } else { add("pays", pickp(), pickp(), amountv(), 0, "", "", "", 0, 0, 0, 0); K[n] = "bare"; W[n] = pickp(); T[n] = THING[1 + int(rand() * NT)]; WH[n] = pickp(); name = "bare" } }
    if (k == 5) { add("pays", pickp(), pickp(), amountv(), dayv(400), "", "", "", 0, 0, 0, 0); tg = n; add("despite", pickp(), pickp(), amountv(), 0, "", "", "", 0, 0, 0, tg); add("despite", pickp(), pickp(), A[n] + 1, dayv(400), "", "", "", 0, 0, 0, tg); name = "double-override" }
    if (name == "") name = "bare"
    save(name, judged())
    name = ""
  }
  for (c = 1; c <= nbad; c++) {
    caseno = c; reset(); buildvalid(2 + int(rand() * 4)); layout(); addevents()
    tg = 1 + int(rand() * n); pos = LN[tg]; k = c % 4
    if (k == 0 && (K[tg] == "pays" || K[tg] == "fee" || K[tg] == "delivers")) { sub(/ by day /, " ", TXT[pos]); name = "missing-by-day" }
    else if (k == 1 && K[tg] == "pays") { sub(/ [0-9]+ by day/, " x by day", TXT[pos]); name = "word-for-amount" }
    else if (k == 2) { TXT[pos] = TXT[pos] " junk"; name = "junk-word" }
    else { name = "garbage-line"; g = 1 + int(rand() * TOTAL); for (i = TOTAL; i >= g; i--) TXT[i + 1] = TXT[i]; TXT[g] = "@@@ ?!"; TOTAL++; pos = g }
    save(name, "refused\nline " pos "\n")
  }
}
