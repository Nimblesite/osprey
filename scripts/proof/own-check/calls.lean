-- Used by own-check.test.sh, to test the tool. It proves nothing about Osprey.
namespace demo.Calls
inductive Op | enter | leave
structure State where
  timed : Bool
  open' : Int
  cutoff : Int
deriving DecidableEq
def step (s : State) : Op → State
  | .enter => { s with open' := s.open' + 1 }
  | .leave => { s with open' := s.open' - 1 }
def ends (s : State) (now : Int) : Bool := s.timed && s.open' == 0 && s.cutoff ≤ now
def opened : List (Op × Int) → Int
  | [] => 0
  | (.enter, _) :: rest => opened rest + 1
  | (.leave, _) :: rest => opened rest - 1
end demo.Calls
