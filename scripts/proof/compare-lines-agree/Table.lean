import LineReader
/-! [INT-COMPARE-CODE] What `LineReader` answers for each line of the file it is given, `register|held|line`, with several values
in `held`. `compare-lines.sh` asks LLVM the same, and the two have to say the same. -/

def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -43, -42, -10, -2, -1, 0, 1, 2, 9, 41, 42, 43,
  9223372036854775806, 9223372036854775807]

def answered (line register held : String) (x : Int64) : String :=
  match LineReader.answer line register held x.toBitVec with
  | none => "?"
  | some true => "1"
  | some false => "0"

def main (args : List String) : IO Unit := do
  for file in args do
    for row in ← IO.FS.lines file do
      if let [register, held, line] := row.splitOn "|" then
        IO.println s!"{line}: {String.join (nums.map (answered line register held))}"
