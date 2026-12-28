import Lean
import sorted_map
/-! [MATH-CODE-TREE-AGREES] Writes the Rust program that asks the Rust generated from a tree source what Lean answers.

`#tree_agree MODULE to FILE renaming "Lean=Rust,…"` samples inputs for every definition of MODULE, has Lean compute each
answer, and writes a `main` that calls the generated function on the same inputs and compares. Types, constructors and
parameters come from Lean's environment, never from the generator's own reading of the source: where the two differ, the
Rust does not compile or does not agree.

`Map T none` is a `BTreeMap` in Rust. Lean's answer is written down in the order it has, and the Rust that reads it stops
when that is not the order of a `BTreeMap`. With `unsorted` or `repeated` keys the samples are entries that no `Map` holds:
Lean has to refuse each one, and the run says how many it refused. -/
open Lean Meta Elab Command

namespace TreeAgree

/-- In what order the entries of a map are given to Lean. It takes only the first. -/
inductive Keys where | sorted | unsorted | repeated
deriving BEq

structure Cfg where
  keys : Keys
  names : List (String × String)

def spelled (name : String) : String :=
  String.join (name.toList.map fun c => if c.isUpper then "_" ++ c.toLower.toString else c.toString)
    |> fun out => if out.startsWith "_" && !name.startsWith "_" then out.drop 1 else out

def variant (name : String) : String := name.capitalize

def last (name : Name) : String := (name.componentsRev.headD .anonymous).toString (escape := false)

def rustName (cfg : Cfg) (name : Name) : String := (cfg.names.lookup (last name)).getD (last name)

/-- A repeatable number for place `i` of `seed`. -/
def mixed (seed i : Nat) : Nat :=
  let h := (seed * 6364136223846793005 + i * 1442695040888963407 + 1013904223) % 18446744073709551616
  (h ^^^ (h >>> 31)) * 2685821657736338717 % 18446744073709551616 >>> 9

def words : Array Nat := #[0, 1, 2, 3, 7, 4294967294, 4294967295]
/-- Bit patterns of `Int64`: small ones, both ends and the sign's neighbours. -/
def numbers : Array Nat := #[0, 1, 9, 10, 42, 9223372036854775807, 9223372036854775808, 9223372036854775809, 18446744073709551606, 18446744073709551615]
def texts : Array String := #["==", "!=", "<", "<=", ">", ">=", "a", "b", "any", "", "B", "a b", "9", "10", "é", "\uffff", "𝒳"]

inductive Shape where
  | word | number | flag | text
  | list (item : Expr) | map (value : Expr) | option (item : Expr) | pair (a b : Expr)
  | own (info : InductiveVal)
  | function (from_ to : Expr)

def shape (type : Expr) : MetaM Shape := do
  let type ← whnfR type
  if type.isArrow then return .function type.bindingDomain! type.bindingBody!
  match type.getAppFnArgs with
  | (``UInt32, _) => return .word
  | (``Int64, _) => return .number
  | (``Bool, _) => return .flag
  | (``String, _) => return .text
  | (``List, #[item]) => return .list item
  | (``Map, #[value, _]) => return .map value
  | (``Option, #[item]) => return .option item
  | (``Prod, #[a, b]) => return .pair a b
  | (name, _) => match (← getEnv).find? name with
    | some (.inductInfo info) => return .own info
    | _ => throwError "no sample for {type}"

def fields (made : Name) : MetaM (Array (Name × Expr)) := do
  forallTelescope (← getConstInfo made).type fun all _ => all.mapM fun x => return (← x.fvarId!.getUserName, ← inferType x)

/-- The entries in the order of their names, the first of each name. -/
def sorted (entries : List (String × α)) : List (String × α) :=
  let first := entries.foldl (fun kept entry => if kept.any (·.1 == entry.1) then kept else kept ++ [entry]) []
  (first.toArray.qsort fun a b => a.1 < b.1).toList

def keyed (cfg : Cfg) (entries : List (String × Expr)) : List (String × Expr) :=
  match cfg.keys with
  | .sorted => sorted entries
  | .unsorted => (sorted entries).reverse
  | .repeated => entries ++ entries.take 1

/-- What Lean says of entries that no `Map` holds: `sample` stops with this. -/
def noMap : String := "no `Map` holds these entries"

/-- The `Map` of `entries` as they are. Lean's kernel decides for each whether it may stand there. -/
def mapOf (value : Expr) (entries : List (String × Expr)) : MetaM Expr := do
  let name := mkConst ``String
  let after := fun (last : String) => mkAppOptM ``some #[name, mkStrLit last]
  let start ← mkAppOptM ``none #[name]
  let befores ← entries.mapM fun (last, _) => after last
  let last := befores.getLast?.getD start
  (entries.zip (start :: befores)).foldrM (init := mkApp2 (mkConst ``Map.empty) value last) fun ((key, held), before) rest => do
    let behind ← mkDecide (mkApp2 (mkConst ``Behind) before (mkStrLit key))
    unless (← ofExceptKernelException (Kernel.whnf (← getEnv) {} behind)).isConstOf ``true do throwError noMap
    let proof ← mkDecideProof (mkApp2 (mkConst ``Behind) before (mkStrLit key))
    return mkAppN (mkConst ``Map.entry) #[value, before, mkStrLit key, held, proof, rest]

/-- A value of `type`. Below `deep` levels it holds as little as its type allows. -/
partial def sample (cfg : Cfg) (type : Expr) (seed deep : Nat) : MetaM Expr := do
  let pick := mixed seed 0
  let size := if deep == 0 then 0 else pick % 5
  let part := fun (type : Expr) (i : Nat) => sample cfg type (mixed seed (i + 1)) (deep - 1)
  match ← shape type with
  | .word => return mkApp (mkConst ``UInt32.ofNat) (mkNatLit words[pick % words.size]!)
  | .number => return mkApp (mkConst ``Int64.ofBitVec) (mkApp2 (mkConst ``BitVec.ofNat) (mkNatLit 64) (mkNatLit numbers[pick % numbers.size]!))
  | .flag => return mkConst (if pick % 2 == 0 then ``true else ``false)
  | .text => return mkStrLit texts[pick % texts.size]!
  | .list item => mkListLit item (← (List.range size).mapM (part item))
  | .map value =>
    let entries ← (List.range size).mapM fun i => return (texts[mixed seed (i + 50) % texts.size]!, ← part value i)
    mapOf value (keyed cfg entries)
  | .option item => if size == 0 then mkAppOptM ``none #[item] else mkAppM ``some #[← part item 0]
  | .pair a b => mkAppM ``Prod.mk #[← part a 0, ← part b 1]
  | .function _ to => throwError "a function that answers {to} is an argument only"
  | .own info =>
    -- The constructors that hold no value of a tree, when there is no room for one.
    let small ← info.ctors.filterM fun made => do
      let parts ← fields made
      return !parts.any fun (_, type) => type.getUsedConstants.any fun name => info.all.contains name
    let made := if deep == 0 && !small.isEmpty then small else info.ctors
    let made := made[pick % made.length]!
    return mkAppN (mkConst made) (← (← fields made).zipIdx.mapM fun ((_, type), i) => part type i)

partial def rustType (cfg : Cfg) (type : Expr) : MetaM String := do
  match ← shape type with
  | .word => return "u32"
  | .number => return "i64"
  | .flag => return "bool"
  | .text => return "String"
  | .list item => return s!"Vec<{← rustType cfg item}>"
  | .map value => return s!"BTreeMap<String, {← rustType cfg value}>"
  | .option item => return s!"Option<{← rustType cfg item}>"
  | .pair a b => return s!"({← rustType cfg a}, {← rustType cfg b})"
  | .own info => return rustName cfg info.name
  | .function .. => throwError "a function stands in no value"

partial def listed (value : Expr) : MetaM (List Expr) := do
  match (← whnfR value).getAppFnArgs with
  | (``List.cons, #[_, first, rest]) => return first :: (← listed rest)
  | (``List.nil, _) => return []
  | _ => throwError "no list: {value}"

/-- The entries of a map, in the order Lean has them. -/
partial def entriesOf (value : Expr) : MetaM (List (String × Expr)) := do
  match (← whnfR value).getAppFnArgs with
  | (``Map.entry, #[_, _, name, value, _, rest]) =>
    let .lit (.strVal name) ← whnfR name | throwError "no name: {name}"
    return (name, value) :: (← entriesOf rest)
  | (``Map.empty, _) => return []
  | _ => throwError "no map: {value}"

/-- The signed number that an `Int64` holds. -/
def signed (value : Expr) : MetaM Int := do
  let bits ← mkAppM ``BitVec.toNat #[← mkAppM ``Int64.toBitVec #[value]]
  let some n ← evalNat (← whnfD bits) | throwError "no number: {value}"
  return (BitVec.ofNat 64 n).toInt

def number (value : Expr) : MetaM Nat := do
  let some n ← evalNat (← whnfD (← mkAppM ``UInt32.toNat #[value])) | throwError "no word: {value}"
  return n

def quoted (text : String) : String := s!"t({text.quote})"

/-- `value`, a tree of constructors, as Rust writes it. -/
partial def rustValue (cfg : Cfg) (type value : Expr) : MetaM String := do
  match ← shape type with
  | .word => return toString (← number value)
  | .number => return toString (← signed value)
  | .flag => return toString ((← whnfR value).isConstOf ``true)
  | .text => match ← whnfR value with
    | .lit (.strVal text) => return quoted text
    | _ => throwError "no text: {value}"
  | .list item => return s!"vec![{", ".intercalate (← (← listed value).mapM (rustValue cfg item))}]"
  | .map held =>
    let shown ← (← entriesOf value).mapM fun (name, value) => return s!"({quoted name}, {← rustValue cfg held value})"
    return s!"in_order(vec![{", ".intercalate shown}])"
  | .option item => match (← whnfR value).getAppFnArgs with
    | (``some, #[_, value]) => return s!"Some({← rustValue cfg item value})"
    | _ => return "None"
  | .pair a b => match (← whnfR value).getAppFnArgs with
    | (``Prod.mk, #[_, _, x, y]) => return s!"({← rustValue cfg a x}, {← rustValue cfg b y})"
    | _ => throwError "no pair: {value}"
  | .function .. => throwError "a function stands in no value"
  | .own info =>
    let value ← whnfR value
    let made := value.getAppFn.constName!
    let parts ← (← fields made).zipIdx.mapM fun ((name, type), i) => do
      let text ← rustValue cfg type (value.getArg! i)
      let boxed := (← shape type) matches .own _
      return (spelled (toString name.eraseMacroScopes), if boxed then s!"Box::new({text})" else text)
    let path := s!"{rustName cfg info.name}::{variant (last made)}"
    return match parts.toList with
      | [] => path
      | [(_, one)] => s!"{path}({one})"
      | all => s!"{path} \{ {", ".intercalate (all.map fun (name, text) => s!"{name}: {text}")} }"

/-- One argument: what Lean is given, the Rust that makes it, and how Rust hands it over. -/
structure Given where
  lean : Expr
  setup : String
  handed : String
  closure : Bool

def argument (cfg : Cfg) (type : Expr) (seed place : Nat) : MetaM Given := do
  let deep := 1 + mixed seed 7 % 3
  match ← shape type with
  | .function from_ to => do
    unless (← shape from_) matches .word do throwError "only functions of a word are sampled"
    let all ← (List.range 3).mapM fun i => sample cfg to (mixed seed (i + 20)) 1
    let table ← mkListLit to all
    let lean ← withLocalDeclD `n from_ fun n => do
      let index ← mkAppM ``HMod.hMod #[← mkAppM ``UInt32.toNat #[n], mkNatLit 3]
      mkLambdaFVars #[n] (← mkAppM ``List.getD #[table, index, all[0]!])
    let shown ← all.mapM (rustValue cfg to)
    let row := s!"let f{place}: Vec<{← rustType cfg to}> = vec![{", ".intercalate shown}];"
    return ⟨lean, row, s!"&mut |n: u32| f{place}[(n % 3) as usize].clone()", true⟩
  | _ =>
    let value ← sample cfg type seed deep
    return ⟨value, s!"let a{place}: {← rustType cfg type} = {← rustValue cfg type value};", s!"a{place}.give()", false⟩

/-- The definitions of `module` that compute something, in the order of their names. -/
def definitions (module : Name) : MetaM (List Name) := do
  let env ← getEnv
  let some index := env.getModuleIdx? module | throwError "{module} is not imported"
  let all ← env.header.moduleData[index.toNat]!.constNames.toList.filterM fun name => do
    let some (.defnInfo info) := env.find? name | return false
    -- What Lean writes beside a definition stands below the name of something else, or is a match.
    if name.isInternalDetail || isMatcherCore env name || env.isProjectionFn name || (← isInstance name) then return false
    if env.contains name.getPrefix || isAuxRecursor env name || isNoConfusion env name then return false
    forallTelescope info.type fun _ result => return !(← whnfR result).isSort && !(← isProp result)
  return all.mergeSort (·.toString ≤ ·.toString)

/-- A map as Lean's own term: the proofs in it are decided again. -/
def mapExpr [ToExpr α] {before : Option String} (map : Map α before) : Expr :=
  match map with
  | .empty => mkApp2 (mkConst ``Map.empty) (toTypeExpr α) (toExpr before)
  | .entry name value _ rest =>
    let behind := mkApp2 (mkConst ``Behind) (toExpr before) (toExpr name)
    let instance_ := mkApp2 (mkConst ``instDecidableBehind) (toExpr before) (toExpr name)
    let proof := mkApp3 (mkConst ``of_decide_eq_true) behind instance_ (mkApp2 (mkConst ``Eq.refl [1]) (mkConst ``Bool) (mkConst ``true))
    mkAppN (mkConst ``Map.entry) #[toTypeExpr α, toExpr before, toExpr name, toExpr value, proof, mapExpr rest]

instance [ToExpr α] : ToExpr (Map α before) where
  toExpr := mapExpr
  toTypeExpr := mkApp2 (mkConst ``Map) (toTypeExpr α) (toExpr before)

/-- What Lean's compiled code answers to each of `calls`, a few at a time: many calls on trees at once keep the compiler busy for
minutes. -/
unsafe def answers (calls : List Expr) : MetaM (List Expr) := do
  if calls.length > 4 then return (← answers (calls.take 4)) ++ (← answers (calls.drop 4))
  let shown ← calls.mapM fun call => mkAppM ``toExpr #[call]
  evalExpr (List Expr) (mkApp (mkConst ``List [0]) (mkConst ``Expr)) (← mkListLit (mkConst ``Expr) shown)

/-- A definition about the rest of a map, asked about a whole one: what it stands behind is `none`. -/
partial def whole (type : Expr) : MetaM Expr := do
  match type with
  | .forallE _ kind body .implicit => whole (body.instantiate1 (← mkAppOptM ``none #[some kind.appArg!]))
  | .forallE name kind body info => return .forallE name kind (← whole body) info
  | other => return other

def applied (name : Name) (implicit : Nat) (given : Array Expr) : MetaM Expr := do
  if implicit == 0 then return mkAppN (mkConst name) given
  mkAppM name given

unsafe def program (cfg : Cfg) (module : Name) (samples : Nat) : MetaM String := do
  let mut out := ""
  let mut calls := ""
  let mut refused := 0
  for name in ← definitions module do
    let info ← getConstInfo name
    let (types, result) ← forallTelescope (← whole info.type) fun params result =>
      return (← params.mapM inferType, result)
    let implicit := info.type.getForallBinderNames.length - types.size
    let rust := spelled (last name)
    let tried ← (List.range (if types.isEmpty then 1 else samples)).mapM fun i => do
      try
        return some (← types.zipIdx.mapM fun (type, place) =>
          argument cfg type (mixed (mixed i (hash name.toString).toNat) (place + 100)) place)
      catch why =>
        unless (← why.toMessageData.toString) == noMap && cfg.keys != .sorted do throw why
        return none
    let cases := tried.filterMap id
    refused := refused + tried.length - cases.length
    let found ← answers (← cases.mapM fun given => applied name implicit (given.map (·.lean)))
    let blocks ← (cases.zip found).mapM fun (given, answer) => do
      let (closures, plain) := given.toList.partition (·.closure)
      let handed := ", ".intercalate ((plain ++ closures).map (·.handed))
      let setup := "\n    ".intercalate (given.toList.map (·.setup))
      let shown ← given.toList.mapM fun one => return toString (← ppExpr one.lean)
      let asked := (" ".intercalate shown).replace "\n" " "
      return s!"  \{\n    {setup}\n    asked.check({(last name).quote}, {asked.quote}, {rust}({handed}), {← rustValue cfg result answer});\n  }\n"
    out := out ++ s!"fn check_{rust}(asked: &mut Asked) \{\n{String.join blocks}}\n"
    calls := calls ++ s!"  check_{rust}(&mut asked);\n"
  if cfg.keys != .sorted then
    if refused == 0 then throwError "every sample was a `Map`: this run says nothing about names in that order"
    logInfo m!"Lean refuses {refused} samples: no `Map` holds names in that order"
  return out ++ s!"fn main() -> std::process::ExitCode \{\n  let mut asked = Asked::default();\n{calls}  asked.answer()\n}\n"

syntax (name := treeAgree) "#tree_agree " ident ident num " to " str " renaming " str : command

@[command_elab treeAgree] unsafe def elabTreeAgree : CommandElab
  | `(#tree_agree $module $keys $samples to $file renaming $pairs) => do
    let env ← getEnv
    -- Every inductive type outside Lean's own that the module may speak of learns to show its values.
    for (_, data) in env.header.moduleNames.zip env.header.moduleData do
      if data.constNames.contains module.getId || !(← own module.getId data) then continue
      for name in data.constNames do
        if let some (.inductInfo info) := env.find? name then
          if info.all.head? == some name && info.numParams + info.numIndices == 0 && !(← liftTermElabM (isPropFormerType info.type)) then
            let names := info.all.toArray.map mkCIdent
            elabCommand (← `(deriving instance Lean.ToExpr for $[$names],*))
    let names := (pairs.getString.splitOn ",").filterMap fun pair => match pair.splitOn "=" with
      | [lean, rust] => some (lean, rust)
      | _ => none
    let keys ← match keys.getId with
      | `sorted => pure Keys.sorted
      | `unsorted => pure Keys.unsorted
      | `repeated => pure Keys.repeated
      | other => throwError "keys are sorted, unsorted or repeated, not {other}"
    let text ← liftTermElabM (program ⟨keys, names⟩ module.getId samples.getNat)
    IO.FS.writeFile file.getString text
  | _ => throwUnsupportedSyntax
where
  /-- Whether `data` is one of the sources: it holds the module asked for, or the module imports it and it is not Lean's. -/
  own (module : Name) (data : ModuleData) : CommandElabM Bool := do
    let env ← getEnv
    let some index := env.getModuleIdx? module | throwError "{module} is not imported"
    let asked := env.header.moduleData[index.toNat]!
    let mine := asked.imports.map (·.module) |>.push module
    return mine.any fun name => name.getRoot != `Init && name.getRoot != `Lean && name.getRoot != `Std &&
      (env.getModuleIdx? name).any fun index => env.header.moduleData[index.toNat]!.constNames == data.constNames

end TreeAgree
