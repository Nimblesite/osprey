# Traits and higher kinds (proposal)

**Status: proposal.** Nothing here is built. It reverses [TYPE-CONSTRAINTS](../../specs/language/0004-TypeSystem.md#built-in-constraints--type-constraints) ("Osprey has no type classes"). Because the repository is in stabilization mode, building it needs the user's go-ahead.

## The idea in one paragraph

Users write `trait` and `impl`, and a trait is pure by default. Underneath, the CST lowers `trait` to a `static effect` and `impl` to a file-scope `handle static`. No new AST node is needed, and traits and effects share one machine: an operation, an implementation and evidence passed by the compiler. They differ only in how that evidence is found. An effect's handler comes from the nearest enclosing `handle`; a trait's implementation comes from the type of the value. Static discharge ([STAGE-LOWER](../../specs/language/0017-AlgebraicEffects.md#handlers-are-lowering-passes--stage-lower)) already turns static effects into direct calls, so traits get monomorphization for free. The proof kernel only ever sees ordinary records and calls. From Haskell we take higher kinds, superclasses, default methods, associated types, return-type dispatch, deriving and laws. From Rust we take the `trait`/`impl` syntax and its coherence rules, including the orphan rule.

## Declaring a trait — [TRAIT-DECL]

```osprey
trait Show<T> {
    show: fn(T) -> string
}

trait Eq<T> {
    equals: fn(T, T) -> bool
}
```

- [TRAIT-DECL-LOWER] The CST lowers `trait X<T> { … }` to `static effect X<T> { … }` (`Stmt::Effect` with `Stage::Static`). Users never see the word "effect" for a trait.
- [TRAIT-DECL-PURE] A trait operation's effect row is closed and empty (`![]`) unless the trait writes one. An implementation that mutates, performs I/O or performs any effect is rejected. Calling a trait operation adds nothing to the caller's row. This purity is a guarantee checked by the compiler, not just a naming convention. A trait whose operations must be effectful says so in the operation's type, for example `traverse` in [TRAIT-ROWS].
- [TRAIT-DECL-DISTINCT] `effect` keeps its meaning: an operation whose implementation the surrounding `handle` chooses, which may do anything its row allows. A `trait` is an operation whose implementation the type chooses, which is pure unless declared otherwise. The two share a representation, not a keyword.

## Implementing a trait — [TRAIT-IMPL]

```osprey
type User = { name: string, age: int }

impl Show<User> {
    show u => "${u.name} (${u.age})"
}

impl Show<List<T>> where Show<T> {
    show xs => "[" + join(map(xs, show), ", ") + "]"
}
```

- [TRAIT-IMPL-LOWER] The CST lowers `impl X<T> { arms }` to a file-scope `handle static X<T> { arms }`. Today a file-scope `handle` is an error ([EFFECTS-HANDLE-REST](../../specs/language/0017-AlgebraicEffects.md#handling-the-rest-of-a-block-effects-handle-rest)). Only `impl` produces the file-scope form, and a written file-scope `handle` stays an error.
- [TRAIT-IMPL-CONTEXT] `where Show<T>` makes this implementation depend on another one, like Haskell's `instance Show a => Show [a]` and Rust's `impl<T: Show> Show for Vec<T>`.
- [TRAIT-IMPL-RULES] The existing static-handler rules apply unchanged. Every operation must be covered ([STAGE-STATIC-TOTAL]). Operations are value operations, so they return exactly once ([STAGE-STATIC-TAIL]). There is no runtime dispatch residue ([STAGE-RESIDUE]).

## One implementation per type — [TRAIT-COHERENCE]

- [TRAIT-COHERENCE-UNIQUE] A program has at most one implementation per trait instantiation. `Show<User>` can be implemented once. `Show<Order>` and `Show<List<T>>` are separate instantiations with implementations of their own. A second `Show<User>` anywhere in the program is a compile error that names both sites.
- [TRAIT-COHERENCE-ORPHAN] An implementation must be declared in the module that declares the trait or in the module that declares the outermost type (Rust's orphan rule). This keeps uniqueness checkable one module at a time, so adding an import can never change which implementation runs.
- [TRAIT-COHERENCE-NO-LOCAL] A local `handle` or `handler` for a trait is an error. This keeps the promise in [TYPE-CONSTRAINTS] that no value's meaning depends on which implementation is in scope. If you need to swap behaviour per call site, use a plain effect; that is exactly what plain effects are for.
- [TRAIT-COHERENCE-OVERLAP] Overlapping implementations are rejected (for example, `Show<List<T>>` together with `Show<List<int>>`). There are no `OVERLAPPING` pragmas and no specialization.

## Calling trait operations — [TRAIT-CALL]

- [TRAIT-CALL-PLAIN] A trait operation is called like a function: `show(user)`. Uniform call syntax also gives `user.show()`. There is no `perform`, because a trait operation can neither suspend nor abort, and it performs nothing.
- [TRAIT-CALL-CONSTRAINT] A generic function that calls `show` gets the constraint `Show` on that type variable. The constraint is inferred and shown on hover exactly the way `printable` is shown today: `describe : (Show) -> string`. Exported signatures and module signatures may write it explicitly: `fn describe<T: Show>(x: T) -> string`.
- [TRAIT-CALL-RETURN] Dispatch uses the type that inference settles on, including when that type appears only in the result. So `let n: Option<int> = pure(3)` and `let m: Map<string, int> = empty()` work. Haskell supports this; Rust traits cannot express `pure` at all.
- [TRAIT-CALL-AMBIGUOUS] A type that is never settled (`show(empty())`) is an error asking for an annotation. There are no defaulting rules.

## Higher kinds — [TRAIT-HKT]

```osprey
trait Mappable<F<_>> {
    map: fn<A, B>(F<A>, fn(A) -> B) -> F<B>
}

trait Chainable<M<_>>: Mappable<M> {
    pure: fn<A>(A) -> M<A>
    flatMap: fn<A, B>(M<A>, fn(A) -> M<B>) -> M<B>
}

impl Mappable<Option> {
    map o, f => match o { Some { value } => Some { value: f(value) }, None => None }
}

impl Mappable<Result<_, E>> {
    map r, f => match r { Success { value } => Success { value: f(value) }, Error { message } => Error { message } }
}
```

- [TRAIT-HKT-PARAM] `F<_>` declares a parameter of kind `Type -> Type`, and `F<_, _>` one of kind `Type -> Type -> Type`. Kinds are inferred and default to `Type`; they are never written anywhere else.
- [TRAIT-HKT-OP-POLY] An operation may quantify its own type variables (`fn<A, B>`), independently of the effect's parameters. This is rank-1 polymorphism per operation, and it is needed for `map`.
- [TRAIT-HKT-HOLE] `Result<_, E>` partially applies a constructor at the position of the hole. When an unknown head `F<A>` is unified with `Result<int, E>`, the single coherent implementation for the head `Result` decides where the hole is. This avoids Haskell's "only the last parameter" restriction and Scala's guesswork with type lambdas. With no implementation for the head, the unification is an error. With exactly one, there is nothing to choose.
- [TRAIT-HKT-TYPES] Code change: `osprey-types/src/ty.rs` gains an application whose head can be a variable. Today `Type::Con { name: String, args }` cannot express `F<A>`.
- [TRAIT-HKT-NAMES] The prelude names the traits after what they do, so application developers never meet category-theory vocabulary: `Mappable` (Functor), `Chainable` (Monad), `Combinable` (Semigroup), `Empty` (Monoid's identity), `Foldable`, `Traversable`. Hover can mention the Haskell name for readers who know it.

## Haskell features included

- [TRAIT-SUPER] **Superclasses.** `trait Ord<T>: Eq<T> { … }`. Implementing `Ord<User>` requires `Eq<User>`, and a constraint `Ord` provides `equals` as well.
- [TRAIT-DEFAULT] **Default operations.** An operation may have a body in the declaration: `notEquals: fn(T, T) -> bool = |a, b| => !equals(a, b)`. An implementation may override it. A cycle of defaults with no override is an error that names the operations needed to break it (Haskell's `MINIMAL`, checked rather than optional).
- [TRAIT-ASSOC] **Associated types.** `trait Collection<C> { type Item; insert: fn(C, Item) -> C }`. Each implementation fixes `Item`. The construct reuses the abstract and manifest `type` items of module signatures ([MODULES-SIGNATURE](../../specs/language/0025-ModulesAndNamespaces.md#signatures-modules-signature)). This replaces multi-parameter classes with functional dependencies.
- [TRAIT-MULTI] **Several parameters.** `trait Convert<From, To>` is allowed. Every parameter must be settled at the call site; there are no functional dependencies.
- [TRAIT-DERIVE] **Deriving.** `type User = { … } derive Show, Eq, Ord, Hash` is a compile-time macro ([spec 0056](../../specs/language/0056-Metaprogramming.md)). It expands to ordinary `impl` declarations, so the AST gains no deriving node. `derive Show via int` on an opaque type reuses its representation's implementation explicitly (Haskell's `DerivingVia`). Haskell's `GeneralizedNewtypeDeriving` and its roles are left out.
- [TRAIT-LAWS] **Laws, proved.** A trait declares laws as contracts on its operations ([VERIFY-EFFECTS-ANYWHERE](../../specs/language/0058-ContractsAndVerifiedCode.md)): `@law map(x, |a| => a) == x` and `@law map(map(x, f), g) == map(x, |a| => g(f(a)))`. Under the `contracts` discipline, every implementation's laws must be proved by the proof kernel, and the build fails otherwise. Under `hm`, each law runs as a generated property test with many input permutations. Every prelude implementation is kernel-proved. No mainstream language checks type-class laws; Osprey would prove them.

## One underlying system — [TRAIT-EVIDENCE]

- [TRAIT-EVIDENCE-RECORD] A constraint elaborates to a hidden evidence parameter. That parameter is the existing `instance E` capability ([EFFECTS-INSTANCE](../../specs/language/0017-AlgebraicEffects.md#scope-composition-and-instances)), a record of the operations. For an effect, the evidence comes from the enclosing `handle`. For a trait, the compiler builds it from the coherent implementation for the type. This is Haskell's dictionary passing and Koka's evidence passing (Xie and Leijen, *Generalized Evidence Passing for Effect Handlers*, ICFP 2021) in one mechanism.
- [TRAIT-EVIDENCE-DISCHARGE] Static discharge specializes the evidence away wherever the type is known. Where it is not known (polymorphic recursion, or a closure stored with a constraint), the evidence stays an ordinary record of closures. [STAGE-RESIDUE] already permits that, and it never involves handler lookup.
- [TRAIT-EVIDENCE-BUILTIN] The closed built-in constraints become prelude traits, and the special cases in `osprey-types/src/builtin_constraints/` are deleted:

  | Today | After |
  | --- | --- |
  | `printable` | `Show` |
  | `comparable` | `Eq` and `Ord` |
  | `sortable` | `Ord` |
  | `sized` | `Sized` |
  | `number` | `Num` |

  `Num` generalizes like any other trait. This removes the rule that a definition using `number` is fixed to one numeric type per program.
- [TRAIT-EVIDENCE-PROOF] Evidence passing produces ordinary records and calls, which `ir_lean` already translates. Traits add no new construct to the proof kernel. The proof-coverage floor must not drop.

## Effects inside trait operations — [TRAIT-ROWS]

`traverse: fn<A, B, e>(T<A>, fn(A) -> F<B> !e) -> F<T<B>> !e` needs row polymorphism ([EFFECTS-ROW-POLY](../../specs/language/0017-AlgebraicEffects.md#effectful-function-types-effects-row-poly)). Its delivery is still open in [the effects plan](../safety/algebraic-effects-and-structured-concurrency.md#scoped-row-polymorphism). [STAGE-STATIC-MONOTONE] needs one amendment: the effects of a callback passed to a static operation belong to the caller's row, not to the arm. An arm that performs anything of its own is still rejected.

## Flavors — [TRAIT-FLAVORS]

Every flavor lowers to the same `static effect` and file-scope `handle static`, with no new AST node per flavor:

| Flavor | Trait | Implementation |
| --- | --- | --- |
| ML | layout `trait` | layout `impl` |
| Python | `class Show(Protocol[T])` | `@impl(Show[User])` |
| TypeScript | `interface Show<T>` | `implements Show<User>` |
| Dart | `abstract interface class` | `implements` on a sealed or plain class |

## AST and type-system changes required

> ⚠️ **For implementers: minimize AST changes. Do most of the work in the CSTs.** Parse every new form into each flavor's CST (`osprey-syntax/src/{default,ml,python,typescript,dart}`). Desugar it while lowering, through shared helpers in `osprey-syntax/src/desugar.rs`, into AST nodes that already exist. Add an AST field only when type checking or codegen cannot work without it, and say in the commit why desugaring could not do the job. These CST desugarings need no AST change:
>
> - **Defaults [TRAIT-DEFAULT]:** copied into each implementation that leaves the operation out, as an ordinary handler arm.
> - **Deriving [TRAIT-DERIVE]:** generated `impl` declarations.
> - **Superclasses [TRAIT-SUPER]:** become the implementation's `where` context.
> - **Flavor spellings [TRAIT-FLAVORS]:** `Protocol`, `interface`/`implements` and `@impl` lower to `static effect` and `handle static`.
> - **The `_` hole [TRAIT-HKT-HOLE]:** a plain `TypeExpr` name.
>
> The list below is the ceiling, not the target.

These are core-language changes; no flavor is involved.

1. Type parameters accept kinds (`F<_>`) and bounds (`T: Show`).
2. An effect declaration accepts a superclass list (`: Eq<T>`), operation defaults (`= expr`) and associated `type` items.
3. `impl` lowers to a file-scope `handle static`, which gets a meaning.
4. `Type` gets an application whose head is a variable, along with kind inference.

In `osprey-ast/src/model.rs` that comes to about six new fields and at most one new node:

- `TypeParam`: a kind arity and bounds.
- `EffectOperation`: its own type parameters and an optional default body.
- `Stmt::Effect`: superclasses and associated types.
- `TypeExpr`: nothing new; the `_` hole is a name.
- One file-scope implementation statement, unless the file-scope `handle static` can reuse the existing `Handler` node.

The bigger change is to the pipeline, not the AST. Today `Stage::Static` effects are rewritten away *before* type checking. Dispatch by type needs inferred types, so trait discharge has to run after inference.

## Delivery checklist

- [ ] Spec: new section in [spec 0004](../../specs/language/0004-TypeSystem.md) replacing [TYPE-CONSTRAINTS]; amend [EFFECTS-HANDLE-REST] and [STAGE-STATIC-MONOTONE] in spec 0017.
- [ ] [TRAIT-DECL], [TRAIT-IMPL], [TRAIT-COHERENCE]: reserve `trait` and `impl` (lexer and CST only, [spec 0002](../../specs/language/0002-LexicalStructure.md)), lower them, enforce [TRAIT-DECL-PURE], global static handlers, orphan and overlap checks. E2E corpus in Default and ML, plus `failscompilation/` cases for duplicates, orphans and local handles.
- [ ] [TRAIT-CALL]: inferred constraints, written bounds, return-type dispatch, ambiguity errors (diagnostics in every flavor).
- [ ] [TRAIT-EVIDENCE]: elaborate constraints to `instance` evidence, then discharge it; IR identical to hand-written monomorphic code where the types are known.
- [ ] [TRAIT-EVIDENCE-BUILTIN]: port `printable`, `comparable`, `sortable`, `sized` and `number` to prelude traits, then delete `builtin_constraints/`.
- [ ] [TRAIT-HKT]: type application with a variable head, kinds, per-operation quantification, hole resolution through coherence.
- [ ] [TRAIT-SUPER], [TRAIT-DEFAULT], [TRAIT-ASSOC], [TRAIT-MULTI].
- [ ] [TRAIT-DERIVE] as a macro, including `via`.
- [ ] [TRAIT-LAWS]: kernel proofs for every prelude implementation, and generated property tests under `hm`.
- [ ] [TRAIT-ROWS], after [EFFECTS-ROW-POLY] lands.
- [ ] [TRAIT-FLAVORS]: Python, TypeScript and Dart lowerings, with diagnostics tested in every flavor.
