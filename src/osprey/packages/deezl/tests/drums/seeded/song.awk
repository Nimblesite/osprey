# Seeded program generator for the drum machine. Prints one program. Vary: tempo, swing, patterns, tracks, grid length,
# step characters, play counts and order. Extremes are drawn on purpose. Mutations break a valid program in a named way.
function pick(list, count) { return list[1 + int(rand() * count)] }
function steps(len,    s, j, r) {
  s = ""
  for (j = 0; j < len; j++) { r = rand(); s = s (r < 0.45 ? "." : (r < 0.8 ? "x" : "X")) }
  return s
}
BEGIN {
  srand(seed)
  split("kick snare hat clap", drums, " ")
  split("1 2 3 4 8 16 32", lens, " ")
  r = rand()
  # a high tempo keeps the sound short: a step is 661500 / tempo samples
  tempo = r < 0.05 ? 60 : (r < 0.2 ? 300 + int(rand() * 700) : 2000 + int(rand() * 20000))
  swing = rand() < 0.1 ? (rand() < 0.5 ? 0 : 100) : int(rand() * 101)
  np = 1 + int(rand() * 3)
  for (p = 1; p <= np; p++) {
    len = int(rand() * 3) == 0 ? pick(lens, 7) : (2 + int(rand() * 15))
    nt = 1 + int(rand() * 4)
    pname[p] = "pat" p
    body[p] = ""
    for (t = 1; t <= nt; t++) {
      drum = drums[1 + ((t - 1 + int(rand() * 4)) % 4)]
      body[p] = body[p] "    " drum "  " steps(len) "\n"
    }
  }
  nplay = 1 + int(rand() * 4)
  for (k = 1; k <= nplay; k++) {
    p = 1 + int(rand() * np); times = rand() < 0.1 ? 3 : 1 + int(rand() * 2)
    play[k] = pname[p] " " times
  }
  printf "tempo %d\nswing %d\n", tempo, swing
  for (p = 1; p <= np; p++) printf "pattern %s {\n%s}\n", pname[p], body[p]
  for (k = 1; k <= nplay; k++) printf "play %s\n", play[k]
}
