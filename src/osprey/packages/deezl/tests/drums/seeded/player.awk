# Independent oracle for the drum machine. It reads the program text itself and renders the samples from the
# sound formulas written out here, never from Deezl's output or the Osprey support code.
# Prints one sample per line with %.17g. Usage: awk -f oracle.awk program.drums
function noise(n,    h) { h = n * 1103515245 + 12345; return (h % 65536) / 65536.0 }
function ring(name) { return name == "kick" ? 26460 : name == "snare" ? 13230 : name == "hat" ? 3528 : 11025 }
function sound(name, t, n,    pi2) {
  pi2 = 6.283185307179586
  if (name == "kick") return sin(pi2 * (50.0 * t + 110.0 * (1.0 - exp(-30.0 * t)) / 30.0)) * exp(-8.0 * t)
  if (name == "snare") return 0.5 * sin(pi2 * 180.0 * t) * exp(-25.0 * t) + 0.5 * noise(n) * exp(-15.0 * t)
  if (name == "hat") return 0.35 * (noise(n) - noise(n - 1)) * exp(-60.0 * t)
  return 0.6 * noise(n) * exp(-35.0 * t)
}
function renderBar(p,    m, r, j, c, level, start, n, t, acc, out, step, L, bar) {
  step = int(44100 * 15 / tempo); L = patLen[p]; bar = L * step
  for (m = 0; m < bar; m++) {
    acc = 0
    for (r = 1; r <= patRows[p]; r++) {
      name = patName[p, r]; grid = patGrid[p, r]
      for (j = 0; j < L; j++) {
        c = substr(grid, j + 1, 1)
        level = c == "x" ? 1 : c == "X" ? 2 : 0
        if (level == 0) continue
        start = (j % 2 == 0) ? j * step : j * step + int(swing * step / 100)
        n = m - start
        if (n < 0) continue

        if (n >= ring(name)) continue
        acc += (level == 2 ? 1.6 : 1.0) * sound(name, n / 44100, n)
      }
    }
    out = acc > 1 ? 1 : (acc < -1 ? -1 : acc)
    bar_s[m] = out
  }
  return bar
}
/^tempo / { tempo = $2 }
/^swing / { swing = $2 }
/^pattern / { p = $2; inpat = 1; patRows[p] = 0; patLen[p] = -1; next }
inpat && /^}/ { inpat = 0; next }
inpat && NF == 2 { r = ++patRows[p]; patName[p, r] = $1; patGrid[p, r] = $2; if (patLen[p] < 0) patLen[p] = length($2); next }
/^play / { plays[++np] = $2; times[np] = $3 }
END {
  for (k = 1; k <= np; k++) {
    p = plays[k]; bar = renderBar(p)
    for (rep = 0; rep < times[k]; rep++) for (m = 0; m < bar; m++) printf "%.17g\n", bar_s[m]
  }
}
