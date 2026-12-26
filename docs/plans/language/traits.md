# Traits and container traits (proposal)

**Status: proposal.** Nothing here is built. It reverses [TYPE-CONSTRAINTS](../../specs/language/0004-TypeSystem.md#built-in-constraints--type-constraints) ("Osprey has no type classes"). Because the repository is in stabilization mode, building it needs the user's go-ahead.

## The idea in one paragraph

**In plain English:** Today you cannot write one function that works on "anything printable" or "anything mappable" unless the compiler already knows the trick. Traits let you name such an ability, say how each type provides it, and write generic code against it.

Users write `trait` and `impl`, and a trait is pure by default. Underneath, the CST lowers `trait` to a `static effect` and `impl` to a file-scope `handle static`. No new AST node is needed, and traits and effects share one machine: an operation, an implementation and evidence passed by the compiler. They differ only in how that evidence is found. An effect's handler comes from the nearest enclosing `handle`; a trait's implementation comes from the type of the value. Static discharge ([STAGE-LOWER](../../specs/language/0017-AlgebraicEffects.md#handlers-are-lowering-passes--stage-lower)) already turns static effects into direct calls, so traits get monomorphization for free. The proof kernel only ever sees ordinary records and calls. From Haskell we take container traits (which Haskell calls higher-kinded types), superclasses, default methods, associated types, return-type dispatch, deriving and laws. From Rust we take the `trait`/`impl` syntax and its coherence rules, including the orphan rule.

## Declaring a trait — [TRAIT-DECL]

**In plain English:** A trait is a named list of functions that a type can promise to provide, such as "can be turned into text". Declaring it provides nothing yet; it only states the promise.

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

**In plain English:** An `impl` is one type keeping the promise: here is how a `User` is turned into text. A generic type can keep it on condition that its contents do.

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
- [TRAIT-IMPL-TERMINATION] Every constraint in a `where` clause must be on a type strictly smaller than the implementation's head: in practice, on a type variable of the head. `impl Show<List<T>> where Show<List<List<T>>>` is rejected. This is what makes the search for an implementation always finish.
- [TRAIT-IMPL-RULES] The existing static-handler rules apply unchanged. Every operation must be covered ([STAGE-STATIC-TOTAL]). Operations are value operations, so they return exactly once ([STAGE-STATIC-TAIL]). There is no runtime dispatch residue ([STAGE-RESIDUE]).

## One function, one keyword — [TRAIT-FN]

**In plain English:** Most traits are a single function. Put `trait` in front of it and the function is the trait. Its body is the answer for every type, and `impl fn` gives one type its own.

```osprey
trait fn describe<T>(x: T) -> string = "something"

impl fn describe(u: User) -> string = u.name
impl fn describe<T>(xs: List<T>) -> string = "[" + join(map(xs, describe), ", ") + "]"
```

This mirrors [`effect fn`](../../specs/language/0017-AlgebraicEffects.md#effect-functions-effects-fn). In both, the body is the default. A `handle` replaces an effect function for a scope; an `impl` replaces a trait function for a type.

- [TRAIT-FN-DECLARE] `trait fn f<T, …>(params) -> R = body` is `trait f<T> { f: fn(params) -> R = body }`. The **first** type parameter is the trait's; the others belong to the operation. A trait over several types, or with several operations, uses the block. The type parameter is written, never guessed: from `trait fn width(n: int) -> int` nothing can tell `T -> int` from `T -> T`, and a guess made from all implementations together would change when somebody adds one.
- [TRAIT-FN-IMPL] `impl fn f(params) -> R = body` is `impl f<X> { f params => body }`, where `X` comes from matching the written types against the declaration. Every place where `T` stands has its type written. No match, or two different types for `T`, is an error that shows both signatures.
- [TRAIT-FN-ABSTRACT] Without a body, a type without an `impl` has no answer, and calling the function on it is an error.
- [TRAIT-FN-BODY] With a body, every type satisfies the trait. An `impl` for a type comes before the body, whatever file it is in.
- [TRAIT-FN-WAIT] Generic code never settles on the body. A call on an open type variable keeps the constraint, so `fn twice(x) = describe(x) + describe(x)` asks its caller. Settling early would make `twice(user)` say "something" while `describe(user)` says the user's name.
- [TRAIT-FN-WHOLE] When there is a body, an `impl` covers every instance of its outermost type: `List<T>`, not `List<int>`. Otherwise a call on `List<T>` could be answered neither by the `impl` nor by the body. An unmet `where` clause is an error and never falls back to the body. Rust's [specialization](https://rust-lang.github.io/rfcs/1210-impl-specialization.html) allows finer overlaps and is still unstable, because its type checker and code generator [can pick different implementations](https://aturon.github.io/tech/2017/07/08/lifetime-dispatch/).
- [TRAIT-FN-TERMINATION] A body or an `impl` may ask for a trait at its own type, at a type inside it, or at a type written without variables. `trait fn show<T>(x: T) -> string = show([x])` is refused: it needs `List<T>`, then `List<List<T>>`, without end. The rule holds for every trait the body asks for, not only its own, because two bodies can grow a type by turns.

## One implementation per type — [TRAIT-COHERENCE]

**In plain English:** For a given trait and a given type there is exactly one implementation in the whole program. `show(user)` therefore means the same thing everywhere, and no import or local block can change it.

- [TRAIT-COHERENCE-UNIQUE] A program has at most one implementation per trait instantiation. `Show<User>` can be implemented once. `Show<Order>` and `Show<List<T>>` are separate instantiations with implementations of their own. A second `Show<User>` anywhere in the program is a compile error that names both sites.
- [TRAIT-COHERENCE-ORPHAN] An implementation must be declared in the module that declares the trait or in the module that declares the outermost type (Rust's orphan rule). This keeps uniqueness checkable one module at a time, so adding an import can never change which implementation runs.
- [TRAIT-COHERENCE-NO-LOCAL] A local `handle` or `handler` for a trait is an error. This keeps the promise in [TYPE-CONSTRAINTS] that no value's meaning depends on which implementation is in scope. If you need to swap behaviour per call site, use a plain effect; that is exactly what plain effects are for.
- [TRAIT-COHERENCE-OVERLAP] Overlapping implementations are rejected (for example, `Show<List<T>>` together with `Show<List<int>>`). There are no `OVERLAPPING` pragmas and no specialization.

## Calling trait operations — [TRAIT-CALL]

**In plain English:** You call a trait function like any other function, and the compiler picks the implementation from the types involved. If it cannot tell which type you mean, it asks instead of guessing.

- [TRAIT-CALL-PLAIN] A trait operation is called like a function: `show(user)`. Uniform call syntax also gives `user.show()`. There is no `perform`, because a trait operation can neither suspend nor abort, and it performs nothing.
- [TRAIT-CALL-CONSTRAINT] A generic function that calls `show` gets the constraint `Show` on that type variable. The constraint is inferred and shown on hover exactly the way `printable` is shown today: `describe : (Show) -> string`. Exported signatures and module signatures may write it explicitly: `fn describe<T: Show>(x: T) -> string`.
- [TRAIT-CALL-RETURN] Dispatch uses the type that inference settles on, including when that type appears only in the result. So `let n: Option<int> = pure(3)` and `let m: Map<string, int> = empty()` work. Haskell supports this; Rust traits cannot express `pure` at all.
- [TRAIT-CALL-AMBIGUOUS] A type that is never settled (`show(empty())`) is an error asking for an annotation. There are no defaulting rules.

## Container traits — [TRAIT-CONTAINER]

**In plain English:** Some abilities belong to a container shape, not to a finished type: "you can map over it" is true of `Option`, `List` and `Result` whatever they hold. A container trait is a trait about the container itself, so `map` is written once for all of them.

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

- [TRAIT-CONTAINER-WORDING] **Friendly words in everything a user reads.** Docs, the website, diagnostics, hover text and release notes say **container trait** for a trait like `Mappable`, **container parameter** for `F<_>`, and **hole** for the `_`. The words "higher-kinded", "kind", "type constructor", "functor" and "monad" never appear in a diagnostic or in a guide's main text; a guide may mention the Haskell name once, in a note for readers who already know it. The academic terms stay in compiler source, in the evidence and soundness sections of this plan, and in citations.
- [TRAIT-CONTAINER-PARAM] `F<_>` declares a container parameter: a generic type still waiting for one type argument, such as `Option` or `List`. `F<_, _>` waits for two. Nothing else is ever written: the compiler works out the number of holes of every other parameter by itself. (Compiler authors: this is kind `Type -> Type`, with kinds inferred and defaulting to `Type`.)
- [TRAIT-CONTAINER-OP-POLY] An operation may quantify its own type variables (`fn<A, B>`), independently of the effect's parameters. This is rank-1 polymorphism per operation, and it is needed for `map`.
- [TRAIT-CONTAINER-HOLE] `Result<_, E>` partially applies a constructor at the position of the hole. When an unknown head `F<A>` is unified with `Result<int, E>`, the single coherent implementation for the head `Result` decides where the hole is. This avoids Haskell's "only the last parameter" restriction and Scala's guesswork with type lambdas. With no implementation for the head, the unification is an error. With exactly one, there is nothing to choose. Two rules keep this deterministic. First, two implementations of one trait for the same head constructor overlap even when their holes are in different positions (`Mappable<Result<_, E>>` and `Mappable<Result<V, _>>`), so [TRAIT-COHERENCE-OVERLAP] rejects the pair. Second, the equation `F<A> = Result<int, E>` is deferred until a trait constraint on `F` is known; with no such constraint, or with two traits that put the hole in different positions, it is the ambiguity error of [TRAIT-CALL-AMBIGUOUS].
- [TRAIT-CONTAINER-TYPES] Code change: `osprey-types/src/ty.rs` gains an application whose head can be a variable. Today `Type::Con { name: String, args }` cannot express `F<A>`.
- [TRAIT-CONTAINER-NAMES] The prelude names the traits after what they do, so application developers never meet category-theory vocabulary: `Mappable` (Functor), `Chainable` (Monad), `Combinable` (Semigroup), `Empty` (Monoid's identity), `Foldable`, `Traversable`. Hover can mention the Haskell name for readers who know it.

## Haskell features included

**In plain English:** These are the conveniences that make traits pleasant to use: one trait requiring another, ready-made default functions, a type chosen by each implementation, generated implementations, and rules every implementation must provably obey.

- [TRAIT-SUPER] **Superclasses.** `trait Ord<T>: Eq<T> { … }`. Implementing `Ord<User>` requires `Eq<User>`, and a constraint `Ord` provides `equals` as well.
  - [TRAIT-SUPER-NOT-SUBTYPING] **This is not subtyping and not inheritance.** A superclass relates two *constraints*, never two *types*: `Ord<T>: Eq<T>` reads "an `Ord` implementation for `T` requires an `Eq` implementation for `T`". No type becomes usable where another is expected, the type checker gains no subsumption rule, nothing is inherited or overridden, and there is no runtime dispatch. `User` is still only a `User`.
  - [TRAIT-SUPER-LOWER] Superclasses never reach the AST. The CST rewrites `trait Ord<T>: Eq<T>` in two places: every `impl Ord<X>` gains `where Eq<X>`, and every written bound `T: Ord` becomes `T: Ord + Eq`. Inferred constraints need nothing, because a function that calls both `compare` and `equals` infers both constraints by itself.
- [TRAIT-DEFAULT] **Default operations.** An operation may have a body in the declaration: `notEquals: fn(T, T) -> bool = |a, b| => !equals(a, b)`. An implementation may override it. A cycle of defaults with no override is an error that names the operations needed to break it (Haskell's `MINIMAL`, checked rather than optional). A default obeys [TRAIT-FN-TERMINATION].
- [TRAIT-ASSOC] **Associated types.** `trait Collection<C> { type Item; insert: fn(C, Item) -> C }`. Each implementation fixes `Item`. The construct reuses the abstract and manifest `type` items of module signatures ([MODULES-SIGNATURE](../../specs/language/0025-ModulesAndNamespaces.md#signatures-modules-signature)). This replaces multi-parameter classes with functional dependencies.
- [TRAIT-MULTI] **Several parameters.** `trait Convert<From, To>` is allowed. Every parameter must be settled at the call site; there are no functional dependencies.
- [TRAIT-DERIVE] **Deriving.** `type User = { … } derive Show, Eq, Ord, Hash` is a compile-time macro ([spec 0056](../../specs/language/0056-Metaprogramming.md)). It expands to ordinary `impl` declarations, so the AST gains no deriving node. `derive Show via int` on an opaque type reuses its representation's implementation explicitly (Haskell's `DerivingVia`). Haskell's `GeneralizedNewtypeDeriving` and its roles are left out.
- [TRAIT-LAWS] **Laws, proved.** A trait declares laws as contracts on its operations ([VERIFY-EFFECTS-ANYWHERE](../../specs/language/0058-ContractsAndVerifiedCode.md)): `@law map(x, |a| => a) == x` and `@law map(map(x, f), g) == map(x, |a| => g(f(a)))`. Under the `contracts` discipline, every implementation's laws must be proved by the proof kernel, and the build fails otherwise. Under `hm`, each law runs as a generated property test with many input permutations. Every prelude implementation must be kernel-proved. No mainstream language checks type-class laws; Osprey would prove them.

## One underlying system — [TRAIT-EVIDENCE]

**In plain English:** Under the hood a trait and an effect are the same thing: a small record of functions that the compiler passes along for you. The only difference is where the record comes from: the surrounding `handle` for an effect, the type for a trait.

- [TRAIT-EVIDENCE-RECORD] A constraint elaborates to a hidden evidence parameter. That parameter is the existing `instance E` capability ([EFFECTS-INSTANCE](../../specs/language/0017-AlgebraicEffects.md#scope-composition-and-instances)), a record of the operations. For an effect, the evidence comes from the enclosing `handle`. For a trait, the compiler builds it from the coherent implementation for the type. This is Haskell's dictionary passing and Koka's evidence passing ([Xie and Leijen 2021](#references)) in one mechanism.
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

**In plain English:** Trait functions are pure, but some take a callback that is not, such as "do this I/O for each element". This section says how the callback's side effects are charged to the caller, not to the trait.

`traverse: fn<A, B, e>(T<A>, fn(A) -> F<B> !e) -> F<T<B>> !e` needs row polymorphism ([EFFECTS-ROW-POLY](../../specs/language/0017-AlgebraicEffects.md#effectful-function-types-effects-row-poly)). Its delivery is still open in [the effects plan](../safety/algebraic-effects-and-structured-concurrency.md#scoped-row-polymorphism). [STAGE-STATIC-MONOTONE] needs one amendment: the effects of a callback passed to a static operation belong to the caller's row, not to the arm. An arm that performs anything of its own is still rejected.

## Flavors — [TRAIT-FLAVORS]

**In plain English:** Python, TypeScript and Dart users write traits in the syntax they already know. All of it becomes the same thing inside the compiler.

Every flavor lowers to the same `static effect` and file-scope `handle static`, with no new AST node per flavor:

| Flavor | Trait | Implementation |
| --- | --- | --- |
| ML | layout `trait` | layout `impl` |
| Python | `class Show(Protocol[T])` | `@impl(Show[User])` |
| TypeScript | `interface Show<T>` | `implements Show<User>` |
| Dart | `abstract interface class` | `implements` on a sealed or plain class |

## AST and type-system changes required

**In plain English:** This is the bill: what the compiler's internal tree and type checker must learn. Almost everything is handled by rewriting syntax before it reaches the tree, so the tree barely changes.

> ⚠️ **For implementers: minimize AST changes. Do most of the work in the CSTs.** Parse every new form into each flavor's CST (`osprey-syntax/src/{default,ml,python,typescript,dart}`). Desugar it while lowering, through shared helpers in `osprey-syntax/src/desugar.rs`, into AST nodes that already exist. Add an AST field only when type checking or codegen cannot work without it, and say in the commit why desugaring could not do the job. These CST desugarings need no AST change:
>
> - **Defaults [TRAIT-DEFAULT]:** copied into each implementation that leaves the operation out, as an ordinary handler arm.
> - **Deriving [TRAIT-DERIVE]:** generated `impl` declarations.
> - **Superclasses [TRAIT-SUPER]:** become the implementation's `where` context and extra written bounds ([TRAIT-SUPER-LOWER]). They are constraints between constraints, not subtyping; ❌ any subtype or inheritance field in the AST.
> - **Flavor spellings [TRAIT-FLAVORS]:** `Protocol`, `interface`/`implements` and `@impl` lower to `static effect` and `handle static`.
> - **The `_` hole [TRAIT-CONTAINER-HOLE]:** a plain `TypeExpr` name.
>
> The list below is the ceiling, not the target.

These are core-language changes; no flavor is involved.

1. Type parameters accept holes (`F<_>`) and bounds (`T: Show`).
2. An effect declaration accepts operation defaults (`= expr`) and associated `type` items. Superclass lists (`: Eq<T>`) exist only in the CST ([TRAIT-SUPER-LOWER]).
3. `impl` lowers to a file-scope `handle static`, which gets a meaning.
4. `Type` gets an application whose head is a variable, along with inference of each parameter's number of holes (kind inference).

In `osprey-ast/src/model.rs` that comes to about five new fields and at most one new node:

- `TypeParam`: a hole count and bounds.
- `EffectOperation`: its own type parameters and an optional default body.
- `Stmt::Effect`: associated types. Superclasses add nothing ([TRAIT-SUPER-LOWER]).
- `TypeExpr`: nothing new; the `_` hole is a name.
- One file-scope implementation statement, unless the file-scope `handle static` can reuse the existing `Handler` node.

The bigger change is to the pipeline, not the AST. Today `Stage::Static` effects are rewritten away *before* type checking. Dispatch by type needs inferred types, so trait discharge has to run after inference.

## Why these choices: the published evidence

**In plain English:** none of the load-bearing ideas here are new. Each one was published, peer reviewed and shipped in a real compiler years ago; this table says which paper backs which rule, and the last rows say honestly which parts are ours alone.

| Choice in this proposal | What the literature established | Source |
| --- | --- | --- |
| A constraint becomes a hidden record parameter ([TRAIT-EVIDENCE-RECORD]) | Type classes compile to ordinary functions that take a dictionary of methods. The translation is type preserving and has a complete formal static semantics. | [Wadler and Blott 1989](#references); [Hall et al. 1996](#references) |
| Effects and traits share that record ([TRAIT-EVIDENCE]) | Effect handlers compile to *evidence* passed down to the operation, the same shape as a dictionary. An operation whose handler resumes once in tail position runs in place as a plain call, with no continuation captured. Handlers can equally be passed as capabilities. | [Xie et al. 2020](#references); [Xie and Leijen 2021](#references); [Brachthäuser et al. 2020](#references) |
| `effect`, `perform` and `handle` are the base layer | Operations with handlers are the standard account of algebraic effects, and handlers are implementable efficiently. | [Plotkin and Power 2003](#references); [Plotkin and Pretnar 2009](#references); [Kammar et al. 2013](#references) |
| One implementation per type, no local override ([TRAIT-COHERENCE]) | A program's meaning must not depend on how the type checker solved a constraint (*coherence*). It holds when resolution is unambiguous; it has been proved for a calculus with superclasses. Local or explicitly passed implementations break it: two `Set<T>` values built under different orderings corrupt each other. | [Jones 1994](#references); [Bottu et al. 2019](#references); [Winant and Devriese 2018](#references); [Kiselyov and Shan 2004](#references) |
| Not Scala-style implicits or ML-style functors | Implicits buy flexibility by giving up global uniqueness; modular type classes need explicit scoping of instances to stay coherent. Both put the burden on the reader of the call site. | [Oliveira et al. 2010](#references); [Dreyer et al. 2007](#references) |
| Orphan rule ([TRAIT-COHERENCE-ORPHAN]) | Uniqueness can be checked one crate at a time only if an implementation must live with its trait or its type. This is a language-design record, not a peer-reviewed paper. | [Rust RFC 1023 and RFC 2451](#references) |
| No overlap, smaller `where` constraints ([TRAIT-COHERENCE-OVERLAP], [TRAIT-IMPL-TERMINATION]) | Overlap makes resolution depend on which instances are visible; unrestricted contexts make it loop. Simple syntactic conditions restore termination. | [Peyton Jones et al. 1997](#references); [Sulzmann et al. 2007](#references) |
| Container parameters ([TRAIT-CONTAINER-PARAM]), known in the literature as higher-kinded types | Classes over type constructors keep type inference decidable and principal when a constructor variable only ever unifies with a (partially applied) named constructor, which needs first-order unification only. Full type-level lambdas would need higher-order unification, which is undecidable. | [Jones 1995](#references); [Goldfarb 1981](#references); [Moors et al. 2008](#references) |
| Associated types instead of functional dependencies ([TRAIT-ASSOC], [TRAIT-MULTI]) | Associated types express the same programs as functional dependencies, with a type-preserving translation and decidable inference, and read as ordinary type members. | [Chakravarty et al. 2005a](#references); [Chakravarty et al. 2005b](#references) |
| `derive … via` ([TRAIT-DERIVE]) | Reusing the implementation of a type with the same representation is sound and subsumes most ad-hoc deriving mechanisms. | [Blöndal et al. 2018](#references) |
| Laws proved, not documented ([TRAIT-LAWS]) | Proof assistants already package a class's laws as proof fields beside its operations. | [Sozeau and Oury 2008](#references) |
| Pure by default ([TRAIT-DECL-PURE]) | Laws are equations, and equations only mean something for code without side effects; purity is also what gives "free theorems" about generic code. | [Wadler 1989](#references) |
| Effectful callbacks ([TRAIT-ROWS]) | Row-polymorphic effect types let one signature serve pure and effectful callbacks. | [Leijen 2014](#references); [Leijen 2017](#references) |
| **Ours:** one keyword that makes a function the trait and its default ([TRAIT-FN]) | Defaults that a more specific implementation replaces exist in Rust's unstable specialization. Limiting them to one body for all types and whole outermost types is ours. Nothing in this repository proves it yet. | — |
| **Ours:** the `Result<_, E>` hole found through the unique implementation ([TRAIT-CONTAINER-HOLE]) | No precedent we know of. Haskell fixes the hole to the last parameter; Scala needs type lambdas. Nothing proves it yet. | — |
| **Ours:** `trait` as surface syntax for a static effect | The equivalence is implied by the evidence-passing papers but, to our knowledge, no language exposes it this way. Nothing proves the equivalence yet. | — |

## References

**In plain English:** the papers and design records cited above, so every claim can be checked at its source.

- Blöndal, B., Löh, A. and Scott, R. (2018). *Deriving Via: or, How to Turn Hand-Written Instances into an Anti-Pattern.* Haskell Symposium.
- Bottu, G.-J., Xie, N., Marntirosian, K. and Schrijvers, T. (2019). *Coherence of Type Class Resolution.* Proceedings of the ACM on Programming Languages 3 (ICFP).
- Brachthäuser, J. I., Schuster, P. and Ostermann, K. (2020). *Effects as Capabilities: Effect Handlers and Lightweight Effect Polymorphism.* Proceedings of the ACM on Programming Languages 4 (OOPSLA).
- Chakravarty, M. M. T., Keller, G., Peyton Jones, S. and Marlow, S. (2005a). *Associated Types with Class.* POPL.
- Chakravarty, M. M. T., Keller, G. and Peyton Jones, S. (2005b). *Associated Type Synonyms.* ICFP.
- Dreyer, D., Harper, R., Chakravarty, M. M. T. and Keller, G. (2007). *Modular Type Classes.* POPL.
- Goldfarb, W. D. (1981). *The Undecidability of the Second-Order Unification Problem.* Theoretical Computer Science 13.
- Hall, C. V., Hammond, K., Peyton Jones, S. L. and Wadler, P. L. (1996). *Type Classes in Haskell.* ACM Transactions on Programming Languages and Systems 18(2).
- Jones, M. P. (1994). *Qualified Types: Theory and Practice.* Cambridge University Press.
- Jones, M. P. (1995). *A System of Constructor Classes: Overloading and Implicit Higher-Order Polymorphism.* Journal of Functional Programming 5(1). First presented at FPCA 1993.
- Kammar, O., Lindley, S. and Oury, N. (2013). *Handlers in Action.* ICFP.
- Kiselyov, O. and Shan, C. (2004). *Functional Pearl: Implicit Configurations, or Type Classes Reflect the Values of Types.* Haskell Workshop.
- Leijen, D. (2014). *Koka: Programming with Row Polymorphic Effect Types.* MSFP.
- Leijen, D. (2017). *Type Directed Compilation of Row-Typed Algebraic Effects.* POPL.
- Moors, A., Piessens, F. and Odersky, M. (2008). *Generics of a Higher Kind.* OOPSLA.
- Oliveira, B. C. d. S., Moors, A. and Odersky, M. (2010). *Type Classes as Objects and Implicits.* OOPSLA.
- Peyton Jones, S., Jones, M. and Meijer, E. (1997). *Type Classes: An Exploration of the Design Space.* Haskell Workshop.
- Plotkin, G. and Power, J. (2003). *Algebraic Operations and Generic Effects.* Applied Categorical Structures 11.
- Plotkin, G. and Pretnar, M. (2009). *Handlers of Algebraic Effects.* ESOP.
- Rust RFC 1023, *Rebalancing Coherence*, and RFC 2451, *Re-Rebalancing Coherence*. Language design records, not peer reviewed.
- Sozeau, M. and Oury, N. (2008). *First-Class Type Classes.* TPHOLs.
- Sulzmann, M., Duck, G. J., Peyton Jones, S. and Stuckey, P. J. (2007). *Understanding Functional Dependencies via Constraint Handling Rules.* Journal of Functional Programming 17(1).
- Wadler, P. (1989). *Theorems for Free!* FPCA.
- Wadler, P. and Blott, S. (1989). *How to Make Ad-Hoc Polymorphism Less Ad Hoc.* POPL.
- Winant, T. and Devriese, D. (2018). *Coherent Explicit Dictionary Application for Haskell.* Haskell Symposium.
- Xie, N., Brachthäuser, J. I., Hillerström, D., Schuster, P. and Leijen, D. (2020). *Effect Handlers, Evidently.* Proceedings of the ACM on Programming Languages 4 (ICFP).
- Xie, N. and Leijen, D. (2021). *Generalized Evidence Passing for Effect Handlers: Efficient Compilation of Effect Handlers to C.* Proceedings of the ACM on Programming Languages 5 (ICFP).

## Delivery checklist

**In plain English:** The work, in order, as boxes to tick. Nothing is ticked because nothing is built.

- [ ] Spec: new section in [spec 0004](../../specs/language/0004-TypeSystem.md) replacing [TYPE-CONSTRAINTS]; amend [EFFECTS-HANDLE-REST] and [STAGE-STATIC-MONOTONE] in spec 0017.
- [ ] [TRAIT-DECL], [TRAIT-IMPL], [TRAIT-COHERENCE]: reserve `trait` and `impl` (lexer and CST only, [spec 0002](../../specs/language/0002-LexicalStructure.md)), lower them, enforce [TRAIT-DECL-PURE], global static handlers, orphan and overlap checks. E2E corpus in Default and ML, plus `failscompilation/` cases for duplicates, orphans and local handles.
- [ ] [TRAIT-FN]: `trait fn` and `impl fn`, lowered to the block forms in the CST. ML accepts `trait x = …` today as a function named `trait`, so `trait` and `impl` are reserved there first. Check: rejected programs for a guessed type parameter, an `impl` for `List<int>` beside a body, an unmet `where`, and a body that grows its type, alone and by turns with another; a generic function that gives the `impl`'s answer.
- [ ] [TRAIT-CALL]: inferred constraints, written bounds, return-type dispatch, ambiguity errors (diagnostics in every flavor).
- [ ] [TRAIT-EVIDENCE]: elaborate constraints to `instance` evidence, then discharge it; IR identical to hand-written monomorphic code where the types are known.
- [ ] [TRAIT-EVIDENCE-BUILTIN]: port `printable`, `comparable`, `sortable`, `sized` and `number` to prelude traits, then delete `builtin_constraints/`.
- [ ] [TRAIT-CONTAINER]: [TRAIT-CONTAINER-WORDING] in every diagnostic and guide, type application with a variable head, hole counts, per-operation quantification, hole resolution through coherence.
- [ ] [TRAIT-SUPER], [TRAIT-DEFAULT], [TRAIT-ASSOC], [TRAIT-MULTI].
- [ ] [TRAIT-DERIVE] as a macro, including `via`.
- [ ] [TRAIT-LAWS]: kernel proofs for every prelude implementation, and generated property tests under `hm`.
- [ ] Soundness: prove that an answer given in generic code is the answer at every instance ([TRAIT-FN-WAIT]), that the search meets finitely many goals ([TRAIT-FN-TERMINATION]), and resolution, purity and elaboration on the shipped passes, or on the IR they emit ([TRAIT-EVIDENCE-PROOF]).
- [ ] [TRAIT-ROWS], after [EFFECTS-ROW-POLY] lands.
- [ ] [TRAIT-FLAVORS]: Python, TypeScript and Dart lowerings, with diagnostics tested in every flavor.
