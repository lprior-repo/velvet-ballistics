# The Formal Foundation of Flowlang

Language edition 2.0

This document is part of [The Flowlang Specification](velvet-language.md). It gives the language a mathematical meaning and proves what the specification promises. It is normative for the meaning of an admitted program. Where it and the specification disagree, the specification has a defect: a checker must refuse a program whose verdict depends on the difference, and the defect must be corrected in both.

**Nothing here is machine checked.** These are proofs written for a reader, about an abstract model. No tool has verified them, no checker or runtime exists yet that they describe, and a proof about a model says nothing about code that does not follow it. [Mechanization](#mechanization) lists what a Lean development would have to contain.

## Contents

- [Status of each result](#status-of-each-result)
- [Trust assumptions](#trust-assumptions)
- [Notation and values](#notation-and-values)
- [Types as a lattice](#types-as-a-lattice)<br>[Normal types](#normal-types) · [Lattice laws](#lattice-laws) · [Dictionary constraints](#dictionary-constraints) · [Marked types](#marked-types) · [Compatibility and the hull](#compatibility-and-the-hull) · [Deciding inclusion](#deciding-inclusion)
- [The core calculus](#the-core-calculus)<br>[Expressions](#expressions) · [Graphs and operations](#graphs-and-operations)
- [Elaboration](#elaboration)<br>[Programs](#elaborating-programs) · [Expressions](#elaborating-expressions) · [States](#elaborating-states)
- [Coverage](#coverage)<br>[Partitions](#partitions) · [Soundness and completeness](#soundness-and-completeness) · [Wildcards](#wildcards) · [Coverage and liveness together](#coverage-and-liveness-together)
- [Statics](#statics)<br>[Facts](#facts) · [Expression rules](#expression-rules) · [Graph rules](#graph-rules)
- [Meaning of expressions](#meaning-of-expressions)
- [Dynamics of the runtime](#dynamics-of-the-runtime)<br>[Configurations](#configurations) · [Steps of one state](#steps-of-one-state) · [Concurrent steps](#concurrent-steps) · [Steps of the run](#steps-of-the-run) · [Crash, restart and redrive](#crash-restart-and-redrive)
- [Theorems about runs](#theorems-about-runs)<br>[Preservation](#preservation) · [Progress](#progress) · [Termination](#termination) · [Resources](#resources) · [Replay](#replay) · [Schedules](#schedules) · [Effects](#effects) · [Authority](#authority)
- [Verification conditions](#verification-conditions)<br>[From values to symbols](#from-values-to-symbols) · [Result facts](#result-facts) · [Merging](#merging) · [Certificates](#certificates)
- [Soundness of admission](#soundness-of-admission)
- [Statements that are false](#statements-that-are-false)
- [Defects found by formalizing](#defects-found-by-formalizing)
- [Mechanization](#mechanization)

## Status of each result

**Proved** means that a complete argument is written here, for the model defined here. **Sketch** means that the idea is given and named cases are not written out. **Assumed** results are listed under [Trust assumptions](#trust-assumptions).

| Result | Status |
| --- | --- |
| [Theorem 1](#lattice-laws). Types form a bounded distributive lattice | Proved |
| [Lemma 2](#dictionary-constraints). Applying dictionary constraints does not depend on order | Proved |
| [Theorem 3](#marked-types). Algebra of defaults, without distributivity | Proved |
| [Lemma 4](#compatibility-and-the-hull). The hull is an order-independent upper bound | Proved |
| [Theorem 5](#deciding-inclusion). Inclusion is decidable | Proved, given decision procedures for regular languages and linear integer arithmetic |
| [Theorem 6](#soundness-and-completeness). The coverage algorithm terminates, is sound, and is complete without sibling bounds | Proved |
| [Theorem 7](#wildcards). A new alternative cannot be absorbed in silence | Proved |
| [Theorem 8](#meaning-of-expressions). A typed expression has exactly one value, and it is in its type | Proved for the core, given the table of primitives |
| [Theorem 9](#preservation). Preservation | Proved, by cases over every rule of the model |
| [Theorem 10](#progress). Progress | Proved |
| [Theorem 11](#termination). Termination | Proved, under fairness and a clock that advances |
| [Theorem 12](#resources). Resource bounds | Proved for records, sends and the recurrences. The bytes that an engine needs for one construct are parameters, which no one has measured. |
| [Theorem 13](#replay). Deterministic replay | Proved |
| [Theorem 14](#schedules). The outcome of `parallel` and `map` does not depend on the schedule | Proved in the weaker form stated there. The strong form is false. |
| [Theorem 15](#effects). No operation is performed twice | Proved, given truthful adapters |
| [Theorem 16](#authority). No effect without a grant | Proved |
| [Theorem 17](#from-values-to-symbols). Verification conditions are sound | Proved for the representation. The table of [result facts](#result-facts) is proved for the rows that carry an argument. Rows marked as definitions are read off the built-in's definition and were not tested against an implementation. |
| [Theorem 18](#merging). Merging is sound | Proved |
| [Theorem 19](#certificates). Certificates are sound, and one always exists | Proved |
| [Theorem 20](#soundness-of-admission). Admission is sound | Proved from the above and the trust assumptions |
| Automata for text and interval arithmetic for `float` decide what the specification says | Assumed (T2) |
| The checker refuses only bad programs | [False](#statements-that-are-false), and not claimed |

## Trust assumptions

Every theorem about a real run rests on these.

| | Assumption |
| --- | --- |
| T1 | The front end of the checker (parser, elaboration, typing, coverage, generation of goals, budgets) computes what this document and the specification define. |
| T2 | The kernel implements the test of [Certificates](#certificates), with exact integers, and its second implementation of the text and `float` decisions is right wherever both implementations say yes. |
| T3 | The engine takes only the steps of [Dynamics](#dynamics-of-the-runtime). Its storage keeps a prefix of what was written, never changes a record that it reported durable, and lets one owner at a time extend a history. |
| T4 | Adapters tell the truth in `Final` and `NoEffect`, keep their promise of deduplication, send nothing that the engine did not ask for, and authenticate answers. |
| T5 | The contract says what the host means. In particular an operation that changes something outside is marked as mutating. |
| T6 | For termination only: the clock that a run sees passes every bound, a step that stays possible is taken in the end, and a stopped engine is started again. |
| T7 | Distinct byte strings in use do not have equal SHA-256 digests. |

Z3 is not on this list. [Theorem 20](#soundness-of-admission) uses only goals that the kernel accepted, so a wrong `unsat` can at worst fail to get a certificate. A wrong `sat` on a liveness goal can admit a dead clause, which no theorem here excludes.

## Notation and values

`ℤ` is the set of integers and `ℤ₆₄ = {−2⁶³,…,2⁶³−1}`. `𝔽` is the set of finite binary64 numbers with one zero. `𝕋` is the set of texts, which are finite sequences of Unicode scalar values. `|s|` is the number of UTF-8 bytes of `s`. A bar, as in `v̄`, marks a finite sequence. `⊎` is disjoint union. `f : A ⇀ B` is a partial function.

The set `Val` of values is the least set with

```text
v ::= b | n | r | s | y | i | null | unit        b ∈ {true,false}, n ∈ ℤ₆₄, r ∈ 𝔽, s ∈ 𝕋,
                                                 y a byte string, i an instant
    | {l₁=v₁,…,lₖ=vₖ}                            record, a finite map from field names to values
    | [v₁,…,vₖ]                                  list
    | #(v₁,…,vₖ)                                 tuple, 2 ≤ k ≤ 64
    | ⟨s₁↦v₁,…,sₖ↦vₖ⟩                            dictionary, a finite map from texts to values
    | C | C(v)                                   constructor
```

Each form is a **kind**, and all constructors together are one kind. A value has one kind. A record value holds its present fields only: `{}` and `{a=None}` are different values. `size(v)` is the [logical size](velvet-language.md#logical-size) and `W(v)` the [canonical encoding](velvet-language.md#appendix-f-canonical-encoding).

**Lemma 0.** `W` is injective, and no `W(v)` is a proper prefix of a `W(v')`.

*Proof.* By induction on `v` we show that a decoder reading from the start of `W(v)·z`, for any bytes `z`, returns `v` and stops exactly before `z`. The tag fixes the form. Scalars of fixed width are read whole. A text or byte string carries its length first. A list, tuple, record or dictionary carries its count first, and each member is read by the induction hypothesis (names and keys by the case of texts). Records and dictionaries are written in one order, so equal maps have equal encodings. A constructor is a name and, by its tag, a payload or none. Hence `W(v)·z = W(v')·z'` implies `v = v'`. Both claims follow. ∎

## Types as a lattice

### Normal types

Names, parameters, embeddings and constants in bounds are replaced first. The specification makes their dependency graph acyclic, so this ends. What is left is a tree, and a **normal type** is a tuple with at most one component for each kind:

```text
τ ::= (B, N, R, S, Y, I, u, ρ, λ, δ, θ, κ)

B ⊆ {true,false}        N ⊆ ℤ₆₄, a finite union of intervals     R ⊆ 𝔽, a finite union of intervals
S ⊆ 𝕋, regular          Y = byte strings with a length in a finite union of intervals, or ∅
I a finite union of intervals of instants                         u ⊆ {null, unit}
ρ = ∅ or (o, φ, Ψ)      a record: o is open or closed, φ maps every field name to a normal field,
                        Ψ is a finite set of sibling bounds l ⋈ l' with ⋈ one of < <= == != > >=
λ = ∅ or (τ', J)        a list: the item type and a set J of lengths, a finite union of intervals
δ = ∅ or (S', τ', J)    a dictionary: key language, value type, lengths
θ = ∅ or (τ₁,…,τₖ)      a tuple
κ                       a finite map from constructors to "no payload" or a normal type
```

A **normal field** is a subset of `Val ⊎ {⊘}`, given as `τ` (required) or `τ⊘` (optional), where `⊘` stands for absence. In a closed record every name that is not written has the field `{⊘}`. In an open one it has the field `Val ⊎ {⊘}`. This one convention replaces every special rule about missing fields.

That one component for each kind is enough is rule 4 of [Custom types](velvet-language.md#custom-types): a join with two records, two lists, two dictionaries or two tuples is `E_TYPE`. The top type `_` is the only type that is not a tuple of this form. It is added as a greatest element.

The **denotation** `⟦τ⟧ ⊆ Val` is the union of the denotations of the components. For the structured ones:

```text
⟦(o,φ,Ψ)⟧   = { m | for every name l: m(l) ∈ φ(l), reading m(l) = ⊘ if l is absent;
                    and m(l) ⋈ m(l') for every l ⋈ l' in Ψ }
⟦(τ,J)⟧     = { [v₁,…,vₖ] | k ∈ J, every vᵢ ∈ ⟦τ⟧ }
⟦(S,τ,J)⟧   = { ⟨s₁↦v₁,…⟩ with k entries | k ∈ J, every sᵢ ∈ S, every vᵢ ∈ ⟦τ⟧ }
⟦(τ₁,…,τₖ)⟧ = { #(v₁,…,vₖ) | vᵢ ∈ ⟦τᵢ⟧ }
⟦κ⟧         = { C | κ(C) = no payload } ∪ { C(v) | v ∈ ⟦κ(C)⟧ }
```

`A ⊑ B` means `⟦A⟧ ⊆ ⟦B⟧`, and `A ≡ B` means that both hold.

### Lattice laws

**Theorem 1.** Modulo `≡`, types with `&` read as intersection and `|` as union form a bounded distributive lattice with least element `_|_` and greatest element `_`. On types that do not meet a record with a dictionary, the [meet rules](velvet-language.md#meet-rules) compute this intersection.

*Proof.* The map `τ ↦ ⟦τ⟧` is injective modulo `≡` by definition. Subsets of `Val` under `∩` and `∪` are commutative, associative, idempotent, absorptive and distributive, with `∅` and `Val` as bounds, and identities between sets pass to any family of sets closed under the operations used. It remains to show that the meet rules compute `∩`.

Kinds are disjoint, so the intersection of two tuples of components is the tuple of the intersections of components of the same kind, and components of different kinds meet in `∅`. Case by case:

- *Scalars.* The listed classes are closed under finite intersection: unions of intervals, regular languages, and the texts with a byte length in a given set. The last is regular, because an automaton over scalar values can count bytes up to the largest finite end of an interval and stop counting after it.
- *Records.* `m ∈ ⟦ρ₁⟧∩⟦ρ₂⟧` iff `m(l) ∈ φ₁(l)∩φ₂(l)` for every `l` and both sets of sibling bounds hold. So the meet is `(o, φ₁∩φ₂, Ψ₁∪Ψ₂)`. For a name that a closed side does not write, `φ₁(l) = {⊘}`. If the other field is required the intersection is `∅`, and the record is empty. If it is optional the intersection is `{⊘}`, and the field is dropped. If the other side is open and does not write it, it stays `{⊘}`. These are the three rows of the table in [Records](velvet-language.md#records). The result is open exactly if infinitely many names keep `Val ⊎ {⊘}`, which needs both sides open.
- *Lists.* A nonempty `[v̄]` is in both iff its length is in `J₁∩J₂` and every item in `⟦τ₁⟧∩⟦τ₂⟧`. The empty list is in both iff `0 ∈ J₁∩J₂`. So the meet is `(τ₁&τ₂, J₁∩J₂)`, also when `τ₁&τ₂` is empty. Dictionaries are the same, with the key languages intersected.
- *Tuples and constructors.* `∏Aᵢ ∩ ∏Bᵢ = ∏(Aᵢ∩Bᵢ)`, and constructors intersect by name.

The join `A|B` is a union by definition and needs no rule. ∎

The laws are laws of values. They say nothing about defaults, which [Theorem 3](#marked-types) treats, nor about the join that the checker uses where control paths meet, which is a [hull](#compatibility-and-the-hull) and not a union.

### Dictionary constraints

`{[K]:T}&{a:int}` is not an intersection, since a dictionary is never a record. It constrains the record. Write a meet of join-free conjuncts as a finite multiset `M = {ρ₁,…,ρₘ, δ₁,…,δₙ}` with `m ≥ 1`. The rule is:

```text
collect(M) = ρ ◁ δ₁ ◁ … ◁ δₙ                 where ρ = ρ₁ & … & ρₘ
ρ ◁ (S,τ,J) = ρ with, for every name l ≠ "": φ(l) ∩ (⟦τ⟧ ⊎ {⊘})  if l ∈ S
                                              φ(l) ∩ {⊘}           if l ∉ S
              and with the condition that the number of present fields is in J
```

The specification requires the count to hold for every choice of optional fields, so it is a side condition that gives `E_BOTTOM` and not a new component.

**Lemma 2.** `collect(M)` does not depend on the order of `M`.

*Proof.* `ρ₁&…&ρₘ` is an intersection. Each `◁ δ` intersects every field with a set that depends on `δ` and the name only, and intersections of fields commute. The count is tested once on the result. ∎

**The records must be met first.** Applying a constraint to one record and meeting the result with another is a different operation when the first record is open.

```text
({a:int,...} & {["a"|"b"]:int&>=0}) & {a:int,b:int}      wrong order: b keeps the type int
{a:int,...} & {a:int,b:int} & {["a"|"b"]:int&>=0}        collect: b gets int&>=0
```

The specification now says that all conjuncts are gathered before a constraint is applied, the host's included.

**The lattice laws do not extend to this use of `&`.** Let `D` be a dictionary type and `R` a record type. Absorption `D|(D&R) ≡ D` is false, because `D&R` contains records. The law `D|(R&E) ≡ (D|R)&(D|E)` is false as well, because the right side contains `R` constrained by `D`. What holds is that `&` distributes over `|`, by definition, since joins are moved outward first. After every constraint is applied, no conjunct mixes the two kinds and Theorem 1 applies.

### Marked types

A marked type is a pair `⟨V,D⟩` with `V` a type and `D` either a type with `D ⊑ V` or the symbol `–`, for no default. The operations of [Defaults](velvet-language.md#defaults) are

```text
⟨V,D⟩ & ⟨W,E⟩ = ⟨V&W, D∧E⟩    D∧E = D&E,  D∧– = D&W,  –∧E = V&E,  –∧– = –
⟨V,D⟩ | ⟨W,E⟩ = ⟨V|W, D∨E⟩    D∨E = D|E,  D∨– = D,    –∨E = E,    –∨– = –
```

**Theorem 3.** On marked types `&` and `|` are each well defined, commutative, associative and idempotent. Neither distributes over the other.

*Proof.* *Well defined.* `D&E ⊑ V&W`, `D&W ⊑ V&W` and `D|E ⊑ V|W`, so the second part stays below the first.

*Meet.* Let `D⁺ = D` if `D` is a type and `D⁺ = V` if it is `–`. The table gives `(x&y)⁺ = x⁺ & y⁺` in the first three cases: for `D∧–` the value is `D&W = x⁺&y⁺`. In the last case the result is `–`, whose `⁺` is `V&W = x⁺&y⁺`. So `&` acts on triples `(V, D⁺, flag)` as intersection in the first two places and "both are `–`" in the third. Each of the three is commutative, associative and idempotent, and the triple determines the pair.

*Join.* `∨` is the join of types with a new identity `–` added. Adding an identity to a commutative idempotent semigroup keeps its laws.

*Distributivity fails.* Take `x = *1|2 = ⟨1|2, 1⟩`, `y = *3 = ⟨3,3⟩` and `z = 1 = ⟨1,–⟩`. Then `x&(y|z) = ⟨1|2,1⟩&⟨3|1,3⟩ = ⟨1, _|_⟩`, which is `E_DEFAULT`, while `(x&y)|(x&z) = ⟨_|_,_|_⟩|⟨1,1⟩ = ⟨1,1⟩`, which has the default 1. ∎

So "joins are moved outward" must never be applied to marked types. Defaults are computed on the type as written, and the value part is normalized separately. The specification now says so. One more caution concerns notation and not the algebra: in `(*1|2)|*3` the group loses its own default because it has no `*`, and in `*1|2|*3` nothing is lost. Parentheses around a join therefore matter when a `*` is inside.

### Compatibility and the hull

Where paths meet, the checker does not use the union of the types. It joins records, tuples and lists member by member so that they stay one record, tuple or list. Define the **hull** `A ⊔ B` component by component:

- scalar components are united
- `(o₁,φ₁,Ψ₁) ⊔ (o₂,φ₂,Ψ₂) = (closed, l ↦ φ₁(l) ⊔ φ₂(l), Ψ₁∩Ψ₂)`, where a field is absent-able if it is on either side
- `(τ₁,J₁) ⊔ (τ₂,J₂) = (τ₁⊔τ₂, J₁∪J₂)`, and the same for dictionaries
- tuples position by position, and constructors by name
- if one side has no component of a kind, the other side's is taken.

Two types are **compatible**, `A ≈ B`, if one is `_|_`, or if all of the following hold: the kinds of one are among the kinds of the other; if both have a record, each common field is compatible and a field that only one has is optional; if both have tuples, they have one length and compatible members; if both have lists or dictionaries, the items are compatible; and a constructor that both have carries compatible payloads, or none on both sides. A family is compatible if every two members are.

**Lemma 4.** (a) `A ⊑ A⊔B` and `B ⊑ A⊔B`. (b) On closed types of equal tuple lengths `⊔` is commutative, associative and idempotent. (c) If `U(A) ⊑ U(B)` then `A ≈ B`. (d) Whether a family is compatible, and its hull, do not depend on the order of the family.

*Proof.* (a) Induction on types. A record `m ∈ ⟦ρ₁⟧` has each `m(l) ∈ φ₁(l) ⊆ φ₁(l)⊔φ₂(l)` by induction and satisfies `Ψ₁ ⊇ Ψ₁∩Ψ₂`. A list in `⟦(τ₁,J₁)⟧` has its length in `J₁∪J₂` and its items in `⟦τ₁⊔τ₂⟧` by induction. The others are alike. (b) Each component operation is a union, an intersection of finite sets, or the same operation on smaller types. (c) Induction. If `U(A)` is empty, `A` is `_|_`. Otherwise an inclusion forces the kinds of `A` into those of `B`; and for each structured component in both, inclusion of nonempty products is inclusion in every factor, by the argument of [Theorem 5](#deciding-inclusion). A field that only `B` has must admit `⊘`, and one that only `A` has can only be `{⊘}`. (d) Compatibility of a family is a condition on unordered pairs, and the hull is order-free by (b). ∎

**The hull is not the least upper bound.** `{a:1,b:1} ⊔ {a:2,b:2}` contains `{a=1,b=2}`, which is in neither. Every theorem below uses only (a).

**Pairwise compatibility is not transitive.** `int ≈ int|string` and `int|string ≈ string`, but not `int ≈ string`. Joining a family two at a time would accept `int, int|string, string` and refuse `int, string, int|string`. That is why the specification now defines the condition on the whole family.

### Deciding inclusion

**Theorem 5.** `A ⊑ B` is decidable for normal types.

*Proof.* First decide emptiness, by induction on `A`. Scalar components are decidable. A record is empty iff some field is empty or the system `Ψ`, together with the ranges of the fields it names, has no solution in `ℤ`; this is linear integer arithmetic. Sibling bounds relate required `int` or `instant` fields of one record only, so the other fields are independent of them. A list `(τ,J)` is empty iff `J = ∅`, or `⟦τ⟧ = ∅` and `0 ∉ J`. A dictionary `(S,τ,J)` is empty iff no `k ∈ J` satisfies `k ≤ |S|` and (`k = 0` or `⟦τ⟧ ≠ ∅`); `|S|` is computable, and finite or infinite, for a regular `S`. A tuple is empty iff a member is, and constructors iff every payload is.

Now `A ⊑ B` holds iff each component of `A` is included in the component of `B` of its kind, since kinds are disjoint and a normal type has one component for each.

- *Scalars.* Inclusion of unions of intervals and of regular languages is decidable.
- *Records.* Let `X` be the names in `Ψ_A ∪ Ψ_B`. A record type is a product `P × ∏_{l∉X} φ(l)`, where `P ⊆ ℤ^X` is the set of solutions of the ranges and sibling bounds. For nonempty `∏Aᵢ`, `∏Aᵢ ⊆ ∏Bᵢ` iff `Aᵢ ⊆ Bᵢ` for every `i`: given `a ∈ Aᵢ∖Bᵢ`, complete it with members of the other factors. So the question splits into `P_A ⊆ P_B`, which is the validity of a formula of linear integer arithmetic, and one question for each other field. Names that neither side writes need no question, since `A` is closed.
- *Lists.* Let `J'` be `J_A` if `⟦τ_A⟧ ≠ ∅` and `J_A∩{0}` otherwise. Then the inclusion holds iff `J' ⊆ J_B`, and `J' ⊆ {0}` or `τ_A ⊑ τ_B`. If some `v ∈ ⟦τ_A⟧∖⟦τ_B⟧` and some `k ≥ 1` in `J'` exist, the list of `k` copies of `v` is a counterexample.
- *Dictionaries.* Let `J'` be the `k ∈ J_A` with `k ≤ |S_A|` and (`k = 0` or `⟦τ_A⟧ ≠ ∅`). The inclusion holds iff `J' ⊆ J_B`, and `J' ⊆ {0}` or both `S_A ⊆ S_B` and `τ_A ⊑ τ_B`. If a key `s ∈ S_A∖S_B` exists and `k ≥ 1` is in `J'`, take `s` and `k−1` other keys of `S_A`. The case of a bad value is the same.
- *Tuples and constructors* are products and are treated by name. ∎

Because a normal type has one component for each structured kind, the case that the specification prepares for, a list that needs a separate bad item for each of several list alternatives, does not arise.

## The core calculus

The surface language has one spelling for each thing and many things. The core has few things. Every theorem is about the core, and [Elaboration](#elaboration) translates the surface into it.

### Expressions

```text
e ::= x                                 variable: slot, parameter, in, res, err, bound name
    | v                                 value
    | f(e₁,…,eₙ)                        primitive of the closed catalog, operators included
    | h(e₁,…,eₙ)                        declared function
    | {l₁:e₁,…,lⱼ:eⱼ,lⱼ₊₁?:eⱼ₊₁,…}        record; l?:e takes an #option and is absent for None
    | e.l | e.l?                        field that is required; optional field, as an #option
    | #(e₁,…,eₙ) | [e₁,…,eₙ] | C | C(e)
    | let x = e₁ in e₂
    | match e₁,…,eₙ { r₁ … rₘ }           r ::= p₁,…,pₙ if g -> e        g is an expression
    | flat(e₁, i.x. e₂)                 concatenation of the lists e₂ for each item x at position i
    | iter(e₁, e₂, i.x.a. e₃)           left fold over e₁ from e₂
    | (e : τ)                           claim

p ::= _ | x | x:κ | v | n..n' | n.. | ..n | s‹x›s' | C | C(p) | {l₁:p₁,…} | #(p₁,…) 
    | [p₁,…,pₖ] | [p₁,…,pₖ,..x] | p|p' | p as x
```

`κ` is a kind and `s‹x›s'` the text pattern `"s\(x)s'"`. A primitive `f` comes with a table entry `f : (τ₁,…,τₙ | Pre_f) → τ_f` and a function `⟦f⟧` that is defined on every `v̄ ∈ ⟦τ̄⟧` with `Pre_f(v̄)` and gives a value in `⟦τ_f⟧`. The entries are the tables of [Operators](velvet-language.md#operators) and [Built-in functions](velvet-language.md#built-in-functions): `Pre_f` is the column "Must be proved", together with "the result is an `int`" or "is finite" where the table says that the result fits.

### Graphs and operations

```text
G ::= graph (A, R, E, Q, Z, s₀, {s ↦ (K_s, σ_s)})
          A input type, R result type, E error set, Q requires, Z ensures, K_s the checks of state s
σ ::= go ρ                                          leave at once
    | switch ē { p̄ if g -> ρ … }                    case
    | do ω D { c̄ }                                  operation ω, retry policy D, clauses c̄
ρ ::= to s (x₁:e₁,…) | end e | fail C e | raise
c ::= Ok p if g -> ρ | codes -> ρ
D ::= (retriers (codes, max, delay) …, rate line or none)

ω ::= timer(e)                                      wake time
    | ext(α, m, e, w, b, X)                         effect: alias, mode, argument, time limit,
                                                    heartbeat or none, expect lines
    | obs(q)                                        time, uuid or random
    | par(b₁:G₁(e₁),…,bₙ:Gₙ(eₙ))
    | each(S, G, i.y.e, max, c, tol, sink)          source, graph, input, ceiling, at_once,
                                                    tolerance, and a list or a writer
    | seq(S, G, e₀, i.y.a.e, max)
    | rounds(G, e₀, a.g, max)
S ::= list(e) | read(α, e, w, row type), with an optional batch (k, bytes)
```

The grant that matches `ext` at its state fixes a record `gr(α,s)` with the argument type, the result type `τ_α`, the declared codes, and the flags `mutates` and `dedup`.

**Codes of an operation.** `codes(ω)` is the set that the **Errors** paragraph of each kind gives, with the declared codes of the grant and the `E` of each graph that `ω` runs, as that paragraph says. It is finite and computed from the program and the contract alone.

## Elaboration

Elaboration `⟦·⟧` is a total function on texts that pass phases 1–4. It does not choose: each row below has one right side.

### Elaborating programs

| Surface | Core |
| --- | --- |
| Import, type, constant | Replaced by its definition. The graph of their dependencies, functions included, has no cycle. |
| Host and source type of one name | The meet, on gathered conjuncts |
| Error set | The set of its members |
| `fn h(x̄:τ̄) -> τ` with `requires Q̄`, `ensures Z̄`, body `e` | A declared function `h = (x̄:τ̄, Q̄, Z̄, τ, ⟦e⟧)` |
| `graph G(A) -> R fails:E` | `graph(A,R,E,Q̄,Z̄,s₀,…)`, `s₀` the first state. At the root, `Q̄` and `Z̄` begin with the conditions of the contract. |
| Header `within`, `bytes`, `on` | The constants `T_run` and `MAXBYTES`. The trigger has no meaning inside a run. |
| `assert e`, `never e` | The checks `⟦e⟧` and `⟦!e⟧` of `K_s`, in order |

### Elaborating expressions

| Surface | Core |
| --- | --- |
| `a&&b`, `a\|\|b` | `match a {true -> b; false -> false}`, `match a {true -> true; false -> b}` |
| `!a`, operators, `xs[i]` | Primitives |
| `"…\(e)…"` | `concat("…", str(e), "…")` |
| `x\|>f(a)` | `f(x,a)`, labels dropped after checking |
| `{..r,a:e}` | `{l:r.l, …, l'?:r.l'?, …, a:e}`, over the fields of the type of `r`. If `a` is optional in `r` then `a?:e`, with `e` checked against its `#option`. |
| `{a:e,…}` against a type with `a?:F` | `{a?:e,…}` |
| `{a:e,…}` with no expected type, or `a` required there | `{a:e,…}` |
| `{}` | The empty dictionary if the expected type is a dictionary, otherwise the empty record |
| `r.a` | `r.a` or `r.a?`, by the type of `r` |
| `{(k₁):e₁,…}` | `dict([#(k₁,e₁),…])` |
| `[..xs,e,…]` | `append(xs,[e],…)` |
| `[for i,p in e₁ rest -> e]` | `flat(e₁, i.x. let p = x in ⟦rest -> e⟧)` |
| `⟦if c rest -> e⟧`, `⟦let p=a rest -> e⟧`, `⟦-> e⟧` | `match c {true -> ⟦rest -> e⟧; false -> []}`, `let p = a in ⟦rest -> e⟧`, `[e]` |
| `{for … -> (k):e}`, `for k,x in d` | `dict([for … -> #(k,e)])`, and `for #(k,x) in entries(d)` |
| `let p=a;b`, `p` irrefutable | `match a {p -> b}` |
| `case ē {…}` | `match ē {…}`, an absent guard being `true` |
| `e&#T` | `(e : T)` |
| `fold(xs,z,(a,x) -> b)`, `fold_right` | `iter(xs,z,i.x.a.b)`, `iter(reverse(xs),z,i.x.a.b)` |
| `all(xs,x -> p)`, `any(xs,x -> p)` | `iter(xs,true,i.x.a. a && p)`, `iter(xs,false,i.x.a. a \|\| p)`. The cost of stopping early is part of [cost](velvet-language.md#cost) and not of meaning. |
| `count(xs,x -> p)` | `len([for x in xs if p -> x])` |
| `sort_by`, `sort_desc_by`, `group_by`, `distinct_by`, `min_by`, `max_by` | A primitive on `zip(xs,[for x in xs -> k])` |
| `or_default(o,e)` | `match o {Some(x) -> x; None -> e}` |
| Every other built-in | The primitive of its name |

The only translations that depend on a surrounding type are the record with an optional field and `{}`. They must, since `{a:None}` and `{}` are different values. The specification now says so, where it used to deny that any expression depends on its place.

### Elaborating states

| Surface state | Core |
| --- | --- |
| `s -> r` | `go r` |
| `s: case ē` | `switch ē {…}` |
| `s: wait for:e -> r`, `wait until:e -> r` | `do timer(now + e) ∅ {Ok -> r}`, `do timer(e) ∅ {Ok -> r}`. `now` is the recorded second at which the state is entered. |
| `task m a(e) within:w beat:b` | `do ext(a,m,e,w,b,X) D {…}` with `m ∈ {req,sync,token,worker}` |
| `http M a(path,…) within:w` | `do ext(a,req,{method,path,body,headers,query},w,–,X) D {…}` |
| `call sync f(e)`, `call start f(e)` | `do ext(f,sync,e,w,–,X) D {…}`, `do ext(f,req,e,w,–,X) D {…}` |
| `ask role(e)`, `event a(k)` | `do ext(role,token,e,w,–,X) ∅ {…}`, `do ext(a,token,k,w,–,X) ∅ {…}`. Neither mutates or has retriers. |
| `observe q` | `do obs(q) ∅ {…}` |
| `parallel` | `do par(…) D {…}`, with no rate line |
| `map lanes`, `map runs` | `do each(…) D {…}`. For `runs`, `G` is a program of its own and each unit an `ext` of mode `sync` to it. |
| `reduce`, `loop` | `do seq(…) D {…}`, `do rounds(…) D {…}` |
| `read`, `write` lines | The source and the sink of `each` and `seq`. Each is an `ext` of mode `req` with role `read` or `write`. |
| `Ok -> r` | `Ok _ if true -> r` |

These are all the state kinds of the [table of states](velvet-language.md#states).

**Substitution of scope.** Elaboration keeps scopes: a name bound on the surface is bound at the same subterm in the core, and since no name hides another, no capture can occur. We identify core terms up to renaming of bound names.

## Coverage

### Partitions

The algorithm works on a column of patterns over a type `T`. It first drops sibling bounds: `T°` is `T` with every `Ψ` empty, so `⟦T⟧ ⊆ ⟦T°⟧`, and every record of `T°` is a full product of its fields.

A **partition** of `T°` for a finite set `Π` of patterns is a finite family of **parts** `c`, each with argument types `T̄_c` and an injective map `c : ⟦T̄_c⟧ → ⟦T°⟧`, such that

```text
(P1)  ⟦T°⟧ is the disjoint union of the images of the parts
(P2)  for p ∈ Π that is not a wildcard and each part c, either p matches no c(w̄),
      or there are patterns p̄ with: p matches c(w̄) iff p̄ matches w̄
(P3)  every ⟦T̄_c⟧ is nonempty
```

**Lemma 5a.** The table of [Coverage](velvet-language.md#coverage), with empty parts left out, gives a partition.

*Proof.* By the kind of `T`.

- *Literals, `bool`, `null`, `unit`.* One part without arguments for each value. A pattern matches the value or not.
- *Constructors.* `c = C` with the payload type. `C(p)` matches `C(w)` iff `p` matches `w`, and no other constructor.
- *Join of kinds.* One part for each kind, with the value as its argument. `x:κ`, literal, range, template and list patterns match values of one kind only, and there `p̄` is the pattern itself, or `_` for `x:κ`.
- *`int`.* Let `N` be the type's set and cut `ℤ` before and after each literal, before each lower end and after each upper end of a range in `Π`. The nonempty intersections of the finitely many segments with `N` are the parts. Each pattern is a union of segments, so it contains a part or is disjoint from it. This also covers a type with `!=`, whose `N` is not an interval.
- *Records and tuples.* One part whose arguments are the fields of `T°` in order, an optional field as its `#option`. (P1) holds because siblings were dropped. A record pattern with `..` has `_` for what it leaves out.
- *Lists `(τ,J)`, `m` the longest fixed part.* For each `k ≤ m` in `J` the part of length `k` with `k` arguments of type `τ`; and if `J` has a member above `m`, the part of greater lengths with `m` arguments of type `τ` and the rest as a list of lengths `{j−m | j ∈ J, j > m}`. If `⟦τ⟧ = ∅` only length 0 remains. `[p₁,…,pⱼ]` matches exactly length `j`, and `[p₁,…,pⱼ,..x]` every length from `j`, with `p̄ = (p₁,…,pⱼ,_,…,_)`. Since `j ≤ m`, both are uniform on every part.
- *Texts.* The languages `L₁,…,Lₙ` of the patterns in `Π` generate at most `2ⁿ` cells `S ∩ ⋂Lᵢ^±`. The nonempty ones are the parts. Each `Lᵢ` contains a cell or is disjoint from it. For a template `s‹x›s'` the language is `s·𝕋·s'`, which is exactly "begins with `s`, ends with `s'` and is at least as long as both".
- *`float`, `instant`, `bytes`, dictionaries.* One part without arguments. `Π` has only wildcards. ∎

### Soundness and completeness

For a matrix `P` of pattern rows and a row `q` over column types `T̄`, let

```text
U(P,q)  ⟺  there is v̄ ∈ ⟦T̄°⟧ matched by q and by no row of P
```

`useful`, `specialize` and `default` are the functions in [Coverage](velvet-language.md#coverage), after every `|` is split into rows and every `p as x` replaced by `p`. Splitting keeps the set of matched values, because `p|q` matches what `p` or `q` matches, at any depth.

**Theorem 6.** Let every `⟦Tᵢ°⟧` be nonempty. (a) `useful(P,q)` terminates. (b) `useful(P,q) = true` iff `U(P,q)`.

*Proof.* (a) Give a pattern the weight 0 if it is a wildcard, and otherwise 1 plus the weights of its direct subpatterns, with one more for a literal, range, template or list pattern that stands in a column whose type is a join of kinds. The weight of `(P,q)` is the sum over all entries. Order calls by (weight, number of columns), lexicographically.

If `Σ` is empty the call removes a column of wildcards: the weight stays and the columns fall. If `Σ` is not empty, some row has a pattern in the first column that is not a wildcard. In `specialize(c,·)` each row yields at most one row. A row whose first entry is a wildcard gets wildcards, of weight 0. A row whose first entry is `p ≠ _` is dropped, or has `p` replaced by its subpatterns, or, for a join of kinds, by the same pattern in a column of one kind. In each case its weight falls by at least 1. So the total falls. A lexicographic order on `ℕ²` has no infinite descent.

(The specification used to argue that each call "opens one level of a finite type". That is wrong for lists, where the part of greater lengths has the list type again as an argument. The argument above does not use types.)

(b) By induction on the measure.

*No columns.* The only `v̄` is the empty row, and `q` matches it. `U` holds iff `P` has no row.

*`Σ` empty.* Every first entry is a wildcard. Choose `u ∈ ⟦T₁°⟧`. If `v̄'` witnesses `U(default(P),q')`, where `q'` is `q` without its first entry, then `(u,v̄')` witnesses `U(P,q)`. If `(u,v̄')` witnesses `U(P,q)` then `v̄'` witnesses the other, since first entries do not matter. The types of `q'` are nonempty, so the induction hypothesis applies.

*`Σ` not empty.* By (P1), `v̄ = (v₁,v̄')` has `v₁ = c(w̄)` for exactly one part `c` and one `w̄`. By (P2), a row matches `(c(w̄),v̄')` iff its specialization exists and matches `(w̄,v̄')`; for a wildcard entry both sides ask only about `v̄'`. So `U(P,q)` holds iff for some part `c` that `q`'s first entry can match, `U(specialize(c,P),specialize(c,q))`. By (P3) the new columns have nonempty types. The induction hypothesis turns this into what the algorithm computes. ∎

A throwaway program written from the specification's text agreed with a search through all values on about 30,000 small random cases, without texts and sibling bounds. That is a test and adds nothing to the proof, except some trust that the text says what was proved.

**Corollary 6a (soundness of `E_CASE`).** If `useful(P,(_,…,_))` is false for the clauses without guards, then every tuple of values of the subjects' types is matched by a clause without a guard.

*Proof.* `⟦T̄⟧ ⊆ ⟦T̄°⟧`, and by (b) no value of `⟦T̄°⟧` is left. If some `⟦Tᵢ⟧` is empty there is nothing to match. ∎

**Corollary 6b (completeness).** If the subjects' types have no sibling bounds, a refusal with `E_CASE` has a witness: a value of the types that no clause without a guard matches. The same holds for `E_REDUNDANT`, whose refusal means that every value the row matches is matched by an earlier row without a guard.

**With sibling bounds completeness fails.** Over `{hi:int8&>=lo,lo:int8}` the clauses `{hi:_,lo:..0}`, `{hi:1..,lo:1..}` match every value, and the algorithm asks for `{hi:..0,lo:1..}`, which no value satisfies. The refusal is safe and is not exact. [Coverage and liveness together](#coverage-and-liveness-together) says what the author does then.

### Wildcards

Rule 3 of [Coverage](velvet-language.md#coverage) is decided by the recursion below, which visits every part. `P` holds all rows, with and without guards.

```text
named(P), with no columns or no rows = true
named(P), first column of type T:
  Σ empty      → named(default(P))
  Σ not empty  → T is open, or every part c of T is named by the first entry of some row of P
                 and for every part c: named(specialize(c,P))
```

**Theorem 7.** Let a `case` be accepted with a subject column of type `T = κ`, a join of constructors, at a node where the recursion `named` finds `Σ` not empty. Let `T' = T | D(τ)` with `D` a constructor that `T` does not have and `⟦τ⟧` nonempty. Then the same clauses are refused for `T'`. The same holds for a new literal in a join of literals, a new kind in a join of kinds, and a code added to the errors of an operation.

*Proof.* No row names `D`, since a pattern `D(…)` in a column of type `T` was `E_TYPE`. The path to the node exists for `T'` as well, because specialization depends on the rows and parts along it, and these are still there. At the node `Σ` is still not empty and the part `D` is named by no row. So `named` is false, which is `E_WILDCARD`, unless an earlier rule refused the program already. For the errors of an operation there are no wildcards at all: each code must be on exactly one clause. ∎

Where `Σ` is empty the program does not look at the column. Nothing is refused there, and the specification claims nothing.

### Coverage and liveness together

Coverage asks about types. [Liveness](velvet-language.md#verification-conditions) asks about facts. The two can pull apart: with `in.a<=in.b` known, the pair `5..,..4` of a `case in.a,in.b` is demanded by coverage and refused as dead.

**Proposition 7a.** An author can always resolve such a conflict without changing what the program does.

*Proof.* For a `case`, let a part combination be excluded by the facts `Φ`. Split the subjects: match the first alone, and in each branch match the next with a claim `(e : T')`, where `T'` is the type without the parts that the branch's facts exclude for it. The claim's goal is exactly that exclusion, so it is provable whenever the liveness goal found the combination dead. Coverage over `T'` no longer asks for it. For the `Ok` clauses of an operation, write `Ok` alone, which covers every result, and match `res` in a following `case` in the same way, through a slot. ∎

The specification now gives this advice under `E_DEAD`. It is the price of deciding coverage before any proof.

## Statics

### Facts

`Γ` maps variables to normal types. `Φ` is a finite set of **facts**, which are core expressions of type `bool`, and statements `e ∈ τ`. An **environment** `ρ` maps variables to values. `⟦e⟧ρ` is the value of `e`, if it has one, as [Meaning of expressions](#meaning-of-expressions) defines.

```text
ρ ⊨ Γ      every x in Γ has ρ(x) ∈ ⟦Γ(x)⟧
ρ ⊨ Φ      every fact of Φ has a value in ρ, and it is true
Γ;Φ ⊨ ψ    for every ρ with ρ ⊨ Γ and ρ ⊨ Φ: ψ has a value in ρ, and it is true
```

`Γ;Φ ⊨ ψ` is a statement about all environments. A checker cannot decide it in general. It proves instances by the method of [Verification conditions](#verification-conditions), which is sound and not complete.

### Expression rules

`Γ;Φ ⊢ e : τ` says that `e` has type `τ` where the facts `Φ` hold. In each rule, the premises above the line give the conclusion below it.

```text
 x:τ ∈ Γ                 v ∈ ⟦τ⟧                  Γ;Φ ⊢ e : σ    Γ;Φ ⊨ e ∈ τ
────────────── Var     ────────────── Val        ──────────────────────────── Claim
Γ;Φ ⊢ x : τ            Γ;Φ ⊢ v : τ                     Γ;Φ ⊢ (e : τ) : τ

Γ;Φ ⊢ eᵢ : σᵢ    Γ;Φ ⊨ eᵢ ∈ τᵢ    Γ;Φ ⊨ Pre_f(ē)          Γ;Φ ⊢ e : σ    σ ⊑ τ
──────────────────────────────────────────────── Prim     ────────────────────── Sub
         Γ;Φ ⊢ f(e₁,…,eₙ) : τ_f                               Γ;Φ ⊢ e : τ

Γ;Φ ⊢ eᵢ : τᵢ    Γ;Φ ⊢ eⱼ : #option(τⱼ)           Γ;Φ ⊢ e : {…,l:τ,…}     Γ;Φ ⊢ e : {…,l?:τ,…}
───────────────────────────────────── Rec         ─────────────────── Get  ────────────────────── Get?
Γ;Φ ⊢ {l̄ᵢ:ēᵢ, l̄ⱼ?:ēⱼ} : {l̄ᵢ:τ̄ᵢ, l̄ⱼ?:τ̄ⱼ}               Γ;Φ ⊢ e.l : τ           Γ;Φ ⊢ e.l? : #option(τ)

Γ;Φ ⊢ eᵢ : τᵢ                Γ;Φ ⊢ eᵢ : τᵢ   τ̄ compatible            Γ;Φ ⊢ e : τ
──────────────────── Tup    ──────────────────────────────── List   ─────────────────── Con
Γ;Φ ⊢ #(ē) : #(τ̄)           Γ;Φ ⊢ [e₁,…,eₙ] : [...⊔τ̄]&len==n        Γ;Φ ⊢ C(e) : C(τ)

Γ;Φ ⊢ e₁ : σ    Γ,x:σ; Φ, x==e₁ ⊢ e₂ : τ
──────────────────────────────────────── Let
        Γ;Φ ⊢ let x=e₁ in e₂ : τ

Γ;Φ ⊢ ēₛ : σ̄     the rows cover σ̄     bind(p̄ⱼ,σ̄) = Γⱼ     N₁ = ∅     Nⱼ₊₁ = Nⱼ, ¬(ēₛ ∼ p̄ⱼ ∧ gⱼ)
Γ,Γⱼ; Φ,Nⱼ,ēₛ ∼ p̄ⱼ ⊢ gⱼ : bool      Γ,Γⱼ; Φ,Nⱼ,ēₛ ∼ p̄ⱼ,gⱼ ⊢ bⱼ : τⱼ      τ̄ compatible
──────────────────────────────────────────────────────────────────────────────────── Match
                  Γ;Φ ⊢ match ēₛ { p̄ⱼ if gⱼ -> bⱼ } : ⊔τ̄

Γ;Φ ⊢ e₁ : [...σ]&len∈J    Γ,i:int,x:σ; Φ, 0<=i, i<len(e₁), x==e₁[i] ⊢ e₂ : [...τ]&len∈J'
───────────────────────────────────────────────────────────────────────────────── Flat
  Γ;Φ ⊢ flat(e₁,i.x.e₂) : [...τ]&len∈J″        J″ ⊇ every sum of k members of J', k ∈ J

Γ;Φ ⊢ e₁ : [...σ]    Γ;Φ ⊨ e₂ ∈ τ ∧ I(0,e₂)
Γ,i:int,x:σ,a:τ; Φ, 0<=i, i<len(e₁), x==e₁[i], I(i,a) ⊢ e₃ : τ'
Γ,i:int,x:σ,a:τ; Φ, 0<=i, i<len(e₁), x==e₁[i], I(i,a) ⊨ e₃ ∈ τ ∧ I(i+1,e₃)
──────────────────────────────────────────────────────────────────────────── Iter
  Γ;Φ ⊢ iter(e₁,e₂,i.x.a.e₃) : τ        and the fact I(len(e₁),·) holds of it

h = (x̄:τ̄,Q̄,Z̄,τ,e)    Γ;Φ ⊢ eᵢ : σᵢ    Γ;Φ ⊨ eᵢ ∈ τᵢ    Γ;Φ, x̄==ē, Q₁,…,Qⱼ₋₁ ⊨ Qⱼ
────────────────────────────────────────────────────────────────────────── Call
  Γ;Φ ⊢ h(ē) : τ        and the facts Z̄[ē/x̄, h(ē)/out] hold
```

`ē ∼ p̄` is the fact that the patterns match; the names in `Γⱼ` are then equal to the parts they stand for. A fact in `N` or behind a guard is used only where the expression it guards is evaluated.

A declared function is **well formed** if `x̄:τ̄; Q̄ ⊢ e : σ` for some `σ`, `x̄:τ̄; Q̄ ⊨ e ∈ τ`, and `x̄:τ̄; Q̄, out==e ⊨ Zⱼ` for each `j`. Each `Qⱼ` and `Zⱼ` must itself be typable as `bool` under the ones before it, so that an assertion cannot divide by zero.

**What the accumulator rules do.** They choose the `I` and the `τ` of Iter. Rule 1 takes the claimed `τ` and `I = true`. Rule 2 takes `seed + i·a <= x` and `x <= seed + i·b` for an integer `x` of the accumulator, where `a <= body − x <= b` was proved for every accumulator value of the [kind form](velvet-language.md#typing). The goals of Iter then check the choice, so nothing rests on how it was found. Without a claim, `τ` is the kind form of the seed's type. The specification did not say this. Taking the seed's own type would be unsound: in `iter(xs,0,…)` a `case` on the accumulator would be complete with the one pattern `0`.

### Graph rules

A checked graph carries, for each state `s`, the live slots with their types `Σ(s)` and a set of facts `Φ(s)` over `in` and those slots. `Φ(s₀) = Q̄`. Write `Γ_s = (in:A, Σ(s))` and `Φ_s⁺ = Φ(s), K_s`.

Every check `Kⱼ` of `s` is typable under `Γ_s; Φ(s), K₁,…,Kⱼ₋₁`, and it holds on every edge into `s`, as the rule To says. The judgement `Γ;Φ ⊢_c ρ ok` means that a route is well formed in a clause that handles the codes `c`.

```text
for each slot y live at s': ŷ = eᵢ if y is written as eᵢ, and otherwise the slot y itself
Γ;Φ ⊢ ŷ : σ   σ ⊑ Σ(s')(y)     Γ;Φ ⊨ φ[ŷ/y] for φ ∈ Φ(s')     Γ;Φ,K'₁[ŷ/y],… ⊨ K'ⱼ[ŷ/y]
──────────────────────────────────────────────────────────────────────────────── To
                       Γ;Φ ⊢_c to s' (x̄:ē) ok

Γ;Φ ⊢ e : σ    Γ;Φ ⊨ e ∈ R    Γ;Φ, out==e ⊨ Z̄      C ∈ E   Γ;Φ ⊨ e ∈ string&len<=256    ∅ ≠ c ⊆ E
───────────────────────────────────────────── End  ───────────────────────────── Fail  ────────────── Raise
          Γ;Φ ⊢_c end e ok                            Γ;Φ ⊢_c fail C e ok       Γ;Φ ⊢_c raise ok
```

```text
state go ρ:          Γ_s;Φ_s⁺ ⊢_∅ ρ ok
state switch ē {…}:  as Match, with Γ;… ⊢_∅ ρⱼ ok in place of the bodies, and wildcards as in Theorem 7
state do ω D {c̄}:    Γ_s;Φ_s⁺ ⊢ ω ▷ (τ,Φ_ω)
                     the Ok clauses cover τ, and each route is ok under res:τ, Φ_ω, as in Match
                     the codes on the error clauses partition codes(ω)
                     each error route is ok under err:{cause:string&len<=256,code:c}, with Φ_s⁺
                     every code in D is in codes(ω), and the limits of D are those of the specification
```

`Γ;Φ ⊢ ω ▷ (τ,Φ_ω)` gives the type of a success and what is known of it.

| `ω` | Premises | `τ` | `Φ_ω` |
| --- | --- | --- | --- |
| `timer(e)` | `e ∈ instant` | `unit` | `Φ` |
| `ext(α,m,e,w,b,X)` | A grant for `(α,s)` with mode `m`; `e` in its argument type and its condition on `args`; `w` and `b` in their ranges, `b<w`; each `Xⱼ` typable under `res:τ_α` and `X₁…Xⱼ₋₁`; if the operation mutates and lacks `dedup`, `D` is empty | `τ_α` | `Φ`, `X̄`, the grant's condition on `res` |
| `obs(q)` | The contract permits `q` at `s` | By the table of [Observe](velvet-language.md#observe) | `Φ` |
| `par(b̄)` | Each `eᵢ ∈ Aᵢ` and its `Q̄ᵢ` | `{b₁:R₁,…}` | `Φ`, each `Z̄ᵢ` of `res.bᵢ` |
| `each(…)` | The input of the unit in `A` with `Q̄`, for an arbitrary item or batch and position; `1<=c<=max`; a list in `from` has at most `max` items | `[...R]` or `[...#result(R,#problem)]`, or the writer's receipt | `Φ`, `len(res)<=max`, and equal to the length of a list in `from` without `batch`; each item, or each `Ok` payload, satisfies `Z̄` |
| `seq(…)` | `e₀ ∈ R`; for every `a ∈ R` and item, the input in `A` with `Q̄` | `R` | `Φ`, the carry facts |
| `rounds(G,e₀,a.g,max)` | `R ≡ A`; `e₀` satisfies `Q̄`; for `a:R`, `Z̄[a/out]`: `g` is typable, and where `g` is false `a` satisfies `Q̄` again | `R` | `Φ`, `Z̄`, `g[res/a]`, the carry facts |

Two premises of `rounds` are new in the specification: a `requires` of the graph must hold of the first value **and of every value carried into a later round**. The old text asked for the first value only.

A graph is **well formed** if its states are, its routes form an acyclic graph in which every state is reachable, and every graph it runs is. Ownership makes the graphs a tree, so well-formedness is defined by induction on that tree.

## Meaning of expressions

`⟦e⟧ρ` is a partial function, defined by recursion on `e`, where a call of a declared function is its body. That recursion ends because calls do not form a cycle.

```text
⟦x⟧ρ = ρ(x)        ⟦v⟧ρ = v        ⟦(e:τ)⟧ρ = ⟦e⟧ρ if it is in ⟦τ⟧
⟦f(ē)⟧ρ = ⟦f⟧(⟦ē⟧ρ) if Pre_f holds of ⟦ē⟧ρ              ⟦h(ē)⟧ρ = ⟦e_h⟧[x̄ ↦ ⟦ē⟧ρ]
⟦{l̄:ē, l̄'?:ē'}⟧ρ = the record with l = ⟦e⟧ρ, and with l' = v where ⟦e'⟧ρ = Some(v)
⟦r.l⟧ρ = ⟦r⟧ρ(l) if present     ⟦r.l?⟧ρ = Some(⟦r⟧ρ(l)) if present, otherwise None
⟦let x=e₁ in e₂⟧ρ = ⟦e₂⟧ρ[x ↦ ⟦e₁⟧ρ]
⟦match ē {r̄}⟧ρ = ⟦bⱼ⟧(ρ,θⱼ) for the least j such that p̄ⱼ matches ⟦ē⟧ρ with θⱼ and ⟦gⱼ⟧(ρ,θⱼ) = true
⟦flat(e₁,i.x.e₂)⟧ρ = the concatenation of ⟦e₂⟧ρ[i↦k,x↦vₖ] for ⟦e₁⟧ρ = [v₀,…,vₙ₋₁], k = 0,…,n−1
⟦iter(e₁,e₂,i.x.a.e₃)⟧ρ = aₙ, where a₀ = ⟦e₂⟧ρ and aₖ₊₁ = ⟦e₃⟧ρ[i↦k,x↦vₖ,a↦aₖ]
```

Tuples, lists and constructors are built from their members. An expression whose needed part has no value has none. This defines at most one value, which is the third property in [Expressions](velvet-language.md#expressions), determinism: there is nothing to choose, and no clock, order or machine in the definition.

**Theorem 8.** Let every declared function be well formed, `Γ;Φ ⊢ e : τ`, `ρ ⊨ Γ` and `ρ ⊨ Φ`. Then `⟦e⟧ρ` exists, lies in `⟦τ⟧`, and every fact that the rules attach to `e` holds of it.

*Proof.* By induction on the pair (nesting of function calls, derivation). The nesting is finite, since calls form no cycle.

- *Var, Val, Sub.* Immediate from `ρ ⊨ Γ`, from the premise, and from `⟦σ⟧ ⊆ ⟦τ⟧`.
- *Claim.* `⟦e⟧ρ` exists by induction, and the second premise says it is in `⟦τ⟧`.
- *Prim.* The operands have values by induction, which are in the domains and satisfy `Pre_f`, by the premises applied to `ρ`. The table entry gives the rest.
- *Rec, Get, Get?, Tup, List, Con.* The members have values in their types by induction. For an optional field `⟦e'⟧ρ` is `None` or `Some(v)` with `v ∈ ⟦τ⟧`, and the field is absent or `v`. A required field of a record in the type is present. For List, Lemma 4(a) puts each item in the hull.
- *Let.* `ρ[x ↦ ⟦e₁⟧ρ]` satisfies `Γ,x:σ` by induction and the fact `x==e₁`.
- *Match.* The subjects have values `v̄ ∈ ⟦σ̄⟧`. By Corollary 6a some row without a guard matches `v̄`. Let `j` be that row. We show by induction on `k ≤ j` that either a row before `k` is taken, or `Nₖ` holds and row `k` can be tested. `N₁` is empty. If `p̄ₖ` matches with `θₖ`, the environment `(ρ,θₖ)` satisfies `Γₖ`, `Nₖ` and the match, so `gₖ` has a value in `{true,false}` by the outer induction. If it is true, row `k` is taken. Otherwise, or if `p̄ₖ` does not match, `¬(ēₛ∼p̄ₖ ∧ gₖ)` holds and with it `Nₖ₊₁`. Row `j` has no guard, so the search ends at or before it. The body of the row taken is evaluated in an environment that satisfies its premises, has a value in `⟦τₖ⟧` by induction, and hence in the hull.
- *Flat.* For each `k < n` the environment satisfies the premises with `i = k`, so the `k`-th list exists, with items in `⟦τ⟧` and a length in `J'`. The result has the concatenated items, and its length is a sum of `n` members of `J'` with `n ∈ J`. If `n = 0` the second premise is not used, and it may be vacuous.
- *Iter.* By induction on `k ≤ n` we show that `aₖ` exists, `aₖ ∈ ⟦τ⟧` and `I(k,aₖ)`. For `k = 0` this is the second premise. For `k+1`, the environment with `i = k`, `x = vₖ`, `a = aₖ` satisfies the facts of the third and fourth premises. The third gives a value of `e₃` by the outer induction, and the fourth places it in `⟦τ⟧` with `I(k+1,·)`. At `k = n` this is the claim.
- *Call.* The arguments have values in `⟦τ̄⟧` and satisfy `Q̄`, each under the earlier ones. The body is evaluated in an environment that satisfies `x̄:τ̄; Q̄`. Its derivation has a smaller nesting of calls, so `⟦e_h⟧` exists. The function's own goals place it in `⟦τ⟧` and give `Z̄`. ∎

There is no separate statement of preservation and progress for expressions. Theorem 8 is both at once, since evaluation is a total function here and not a sequence of steps.

**Corollary 8a.** No expression of a well-formed program overflows, divides by zero, indexes outside a list, or meets a value that no clause matches, when its environment satisfies its facts. [Preservation](#preservation) shows that at run time it always does.

## Dynamics of the runtime

There is one runtime and one transition system. This section defines it as small steps over recorded history.

### Configurations

```text
K = ⟨D, V, M⟩           D the durable records, V the records not yet durable, M messages in flight
H = D·V                 the history
S = state(H)            the run's state, computed from the history and nothing else
S = (q, t, F, r)        status q, last recorded second t, forest F, restarts r
F : Path ⇀ Frame        Frame = (G, in, s, slots, φ)
```

A path is a sequence of steps `(s, a, k)`: the state, the number `a` of the repeat, and the branch name, unit number or round `k`. The root has the empty path. `F` is closed under prefixes, so it is a tree.

```text
φ ::= enter                            the state is entered and nothing of it has happened
    | timer(w)                         waits for the second w
    | open(n, c̄, d, h, k)              attempt n is in flight; c̄ counts the retries used for each rule;
                                       d its deadline, h the heartbeat deadline or none;
                                       k whether the adapter accepted it
    | settle(n, c̄, ε, j)               a mutation is being settled; ε the provisional error, j lookups made
    | delay(n, c̄, w)                   attempt n+1 starts at the second w
    | kids(a, c̄, χ)                    repeat a of a composite operation, with progress χ
    | sweep(a, c̄, L, ω)                children are cancelled, L the keys still to settle, ω what follows
    | out(ω)                           the operation has the outcome ω
    | ret(ω)                           the graph has ended with the outcome ω
ω ::= ok(v) | err(C, m)
q ::= running | succeeded(v) | failed(C,m) | cancelled | faulted(f)
```

A **step** appends one record and changes the state by `state(H·x) = apply(state(H), x)`. Each rule below says when it is possible and which record it appends. Two kinds of transition append nothing: a dispatch puts a message into `M`, and a flush moves records from `V` to `D`.

Every record carries the second at which it is made. Let `t'` be the larger of `t` and the clock. `T` is the run's deadline, and `dl(π)` the least deadline of the operations that enclose the frame `π`, including `T`. `e` stands for the value of `e` in the frame's environment.

**External and internal.** The records of a run that are not determined by the earlier ones are its **external** records: the input, each recorded second, each answer, acceptance, heartbeat, lookup answer, drawn number, cancellation, revocation and restart, and which frame steps next. All others are **internal**.

**What must be durable.** Call a dispatch **exposed** if its operation mutates, or if somebody outside can answer it later: modes `sync`, `token` and `worker`, `ask`, `event` and called runs. An exposed dispatch needs its intent in `D`. So does suspending the run, and giving a status to anyone.

### Steps of one state

For a frame `π` with `φ` as shown, in a run that is `running` with `t' < T`:

| Rule | In | If | Record, and what follows |
| --- | --- | --- | --- |
| Check | `enter` | Some check of `K_s` is false | `fault(AssertFailed)` |
| Go | `enter`, `go ρ` | | `route`, by the table of routes |
| Switch | `enter`, `switch` | Row `j` is the first that matches | `route` with `ρⱼ` |
| Timer | `enter`, `timer(e)` | | `timer(w)` with `w` the value of `e` |
| Wake | `timer(w)` | `t' ≥ w` | `out(ok(unit))` |
| Observe | `enter`, `obs(q)` | A fact `v` is obtained, or not | `out(ok(v))` or `out(err(TaskFailed,m))` |
| Intent | `enter`, `ext`, or `delay(n,c̄,w)` with `t' ≥ w` | | `intent(key, args, n+1)`. `args` are evaluated at the first attempt only. `open(n+1,c̄,d,h,false)` with `d = min(t'+w_s, dl(π))` and `h = min(t'+b,d)`. |
| Dispatch | `open(n,…)`, no message of attempt `n` was sent since the last start | The grant is in force. If exposed, the intent is in `D`. After a crash only if the operation does not mutate. | No record. The message `(key, args, n)` enters `M`, with its key only if it mutates. |
| Accept | `open(n,…,false)` | The adapter reports that attempt `n` is in progress | `open(n,…,true)` |
| Beat | `open(n,c̄,d,h,k)` with `h` | A heartbeat of attempt `n` arrives at `t' < h`, and no heartbeat was recorded in this second | `h := min(t'+b,d)` |
| Answer | `open(n,…)` | An answer of attempt `n` arrives at `t' < d` and `t' < h`, and the grant is in force | `resolve(ω)`, with `ω` by the table of answers |
| Expire | `open(n,…)` | `t' ≥ d`, or `t' ≥ h` | `resolve(err(Timeout))`, or `resolve(err(HeartbeatTimeout))` |
| Lookup | `settle(n,c̄,ε,j)` | The adapter answers the question about the key | By the table of lookups |
| Clause | `out(ω)` | | `route` with the clause for `ω` |

**Answers.** A success whose data is not in `⟦τ_α⟧` gives `err(TaskFailed)`, or `err(DataLimit)` if it is too large. Otherwise, if an `expect` line or the grant's condition is false it gives `err(Unexpected)`, and if all are true `ok(v)`. An error gives `err(C)` with its declared code, its status, `Socket` or `TaskFailed`.

**`resolve(ω)`** is the next phase after an attempt `n` with counters `c̄`:

```text
resolve(ok(v))    = out(ok(v))
resolve(err(C,m)) = settle(n, c̄, err(C,m), 0)    if the operation mutates, the attempt is unresolved,
                                                 and not (dedup and pick(C,c̄) is a rule)
                  = again(err(C,m))              otherwise
again(err(C,m))   = delay(n, c̄ + 1 at i, t' + delay_i)   if pick(C,c̄) = i
                  = out(err(C,m))                        if pick(C,c̄) = none
pick(C,c̄)         = the rate line if C is on it and it has waits left; none if C is on it and it has none;
                    otherwise the first retrier with C, if it has retries left; otherwise none
```

An attempt is **unresolved** if it ended by Expire, by `Socket`, by a crash or by cancellation after its intent. For a reader the error is `ReadFailed` and for a writer `WriteFailed`, whatever the cause.

**Lookups.** An adapter that does not answer a lookup within the contract's time for cleanup has answered `Pending`. `Final(ω')` gives `again(ω')` or `out(ω')` as an answer that came in time. `NoEffect` gives `again(ε)`. `Accepted`, for the modes `sync`, `token` and `worker` and for `call sync`, when `ε` came from a crash, gives back `open(n,…,true)` with the old deadlines. `Pending` gives `j+1` while `j` is below the contract's bound. Anything else, and the bound, is `fault(Indeterminate)`.

**Routes.** `to s'(x̄:ē)` gives the frame `(G, in, s', slots', enter)`, where `slots'` are the old slots with the new ones, cut down to those live at `s'`. `end e`, `fail C e` and `raise` give `ret(ok(v))`, `ret(err(C,m))` and `ret(ω)` with the error that is handled.

### Concurrent steps

For a composite state, `χ` records what each child did. A child that reaches `ret(ω)` is **finished**, and the step Collect of its parent removes its frame and enters `ω` in `χ`.

| Rule | In | If | Record, and what follows |
| --- | --- | --- | --- |
| Fork | `enter`, `par` | | `kids(0,0̄,χ)`, with a frame `enter` in state `s₀` for each branch, whose inputs are evaluated in order |
| Par-ok | `kids`, `par` | Every branch finished with `ok(vᵢ)` | `out(ok({bᵢ=vᵢ}))` |
| Par-cut | `kids`, `par` | Branch `i` finished with an error, and a branch `j > i` still has a frame | The frames after `i` are removed and marked cancelled. Their open mutations go into `L`. |
| Par-err | `kids`, `par` | Branch `i` finished with `ω` an error, every branch before it with `ok`, none has a frame | `sweep(a,c̄,L,ω)` |
| Open-source | `enter`, `each` or `seq` with `read` | | The reader runs as an `ext`. Its rows are decoded and counted. |
| Unit | `kids`, `each`, next unit `u`, `m` units committed | `u` exists and `u − m < c` | A frame for unit `u`, with its input |
| Commit | `kids`, `each`, `m` units committed | Unit `m` is finished | `m+1`. The result is added, or its items to the failure count. |
| Each-stop | `kids`, `each` | After a commit the tolerance is exceeded, or a unit failed and none is written | Later frames are removed, `sweep(a,c̄,L,ω)` with `TooManyLost`, or the unit's own error |
| Each-end | `kids`, `each` | Every unit is committed | The writer runs as an `ext` of role `write`, if there is one. Then `out(ok(v))`. |
| Round | `kids`, `seq` or `rounds`, `k` rounds done, no child | An item remains, or `k < max` and `k = 0` or the test is false | Round `k+1` is spent, with a child frame for it |
| Round-ok | `kids`, `seq` or `rounds` | The child finished with `ok(a)` | `carry := a`, `k` rounds done |
| Round-end | `kids`, `seq` or `rounds`, no child | No item remains, or the test is true, or `k = max` | `out(ok(carry))`, or `resolve'(err(LoopLimit))` |
| Round-err | `kids`, `seq` or `rounds` | The child finished with an error `ω` | `resolve'(ω)` |
| Sweep | `sweep(a,c̄,L,ω)` | A lookup answers for a key in `L` | `Final` or `NoEffect` removes the key. Otherwise as under Lookups. |
| Swept | `sweep(a,c̄,∅,ω)` | | `resolve'(ω)` |

`resolve'(ω)` is `again(ω)` for a composite: with a retry left it gives `delay`, and after the delay `kids(a+1,c̄,·)` with fresh children, and otherwise `out(ω)`.

### Steps of the run

These are tested before the others, in this order.

| Rule | If | Record |
| --- | --- | --- |
| Fault | A rule above says `fault(f)` | `faulted(f)` |
| Cancel | An authorized cancellation arrives | `cancelled` |
| Deadline | `t' ≥ T` | `faulted(RunTimeout)` |
| Revoke | A grant that the run uses is no longer in force | `faulted(Revoked)` |
| Finish | The root is `ret(ok(v))` or `ret(err(C,m))` | `succeeded(v)` or `failed(C,m)` |
| Flush | `V ≠ ε` | None. A nonempty prefix of `V` moves to `D`. |

After a final status no rule of this section applies to the run, except that lookups for what it left unresolved may be recorded beside the history. They change no status.

### Crash, restart and redrive

```text
Crash:    ⟨D, V, M⟩ → ⟨D, ε, M⟩           and no step is possible until a restart
Restart:  ⟨D, ε, M⟩ → ⟨D·restart, ε, M⟩    after the program is admitted again and the history is owned;
          if there were R restarts already, the record is faulted(BudgetSpent)
```

The step that applies `restart` changes each frame `open(n,c̄,d,h,false)` of a **mutating** operation to `resolve(err(Socket))`, and to `resolve(err(WriteFailed))` for a writer. Every other phase is kept. An accepted attempt in the modes `sync`, `token` and `worker`, an `ask` and an `event` stay open with their deadlines. An attempt that does not mutate may be dispatched again.

`M` survives a crash. What was sent cannot be called back.

A **redrive** of a run that ended in `failed`, `cancelled` or `faulted` builds the first state of a successor. A state of a graph is **complete** in the old run if its route committed and was not the `fail` or `raise` through which the run failed. Complete states keep their records. For each frame that is not complete, each operation key that mutates and has an intent is settled first. `Final(ω)` gives the phase `out(ω)`, after the tests of an answer and with no retry, since the new run has other keys. `NoEffect` gives `enter` with a new key, and anything else refuses the redrive.

## Theorems about runs

Fix an admitted program `P` under a contract `Γ_h`, and an input that passed phase 7. **Reachable** means reachable from `⟨input, ε, ∅⟩` by the transitions above, crashes included.

### Preservation

A state `S` is **well typed**, `⊢ S`, if for every frame `(G,in,s,slots,φ)` of `F`:

1. `in ∈ ⟦A_G⟧` and `in` satisfies `Q̄_G`.
2. `slots` has exactly the slots live at `s`, and `(in,slots) ⊨ Γ_s` and `⊨ Φ(s)` and `⊨ K_s`.
3. In `out(ω)`, and in `settle`, `delay` and `sweep` for the error they hold: the code is in `codes(ω_s)`, and the cause has at most 256 bytes. If `ω = ok(v)` then `v ∈ ⟦τ⟧` and `(in,slots,res=v) ⊨ Φ_ω`, for the `τ` and `Φ_ω` of the operation.
4. In `ret(ok(v))`: `v ∈ ⟦R_G⟧` and `v` satisfies `Z̄_G`. In `ret(err(C,m))`: `C ∈ E_G` and `m` has at most 256 bytes.
5. In `open`, `settle` and `delay`: `c̄` is at most the limits of `D`, and `n = 1 + Σc̄`, or `n = Σc̄ + 1` less the attempt that is still to start in `delay`. Every deadline in the frame is at most `T`.
6. In `kids(a,c̄,χ)`: the children in `F` are units, branches or rounds that `χ` lists as running; every result in `χ` satisfies 4 for its graph; for `each`, started units are a prefix `0..u−1`, committed ones a prefix `0..m−1`, and `0 ≤ u − m ≤ c`; for `seq` and `rounds`, at most one child runs, `k ≤ max`, and `carry ∈ ⟦R⟧` with `Z̄` once `k ≥ 1`.

**Theorem 9 (preservation).** Every reachable state is well typed.

*Proof.* *Start.* The root frame has the input, which phase 7 found in the effective type and which satisfies `Q̄`. The state is `s₀` with no slots, and `Φ(s₀) = Q̄`. The checks of `s₀` hold by the goals of well-formedness, whose only entry to `s₀` is the start of the graph.

*Step.* Assume `⊢ S` and let a rule append `x`. Flush, Dispatch and Crash are considered last. In the other cases we examine what the rule writes; all other frames are unchanged and stay well typed.

- *Check.* By 2, `K_s` holds of the frame, and by Theorem 8 each check has a value. So the rule is never possible in the model. It exists for a broken machine.
- *Go, Switch, Clause.* We show that the chosen route gives a well-typed frame. The facts of its clause hold: for Go they are `Φ_s⁺`, from 2. For Switch, the chosen row exists by Corollary 6a, and its match, its guard and `Nⱼ` hold by the argument for Match in Theorem 8. For Clause with `ok(v)`, 3 gives `v ∈ ⟦τ⟧` and `Φ_ω`, and the `Ok` rows cover `τ`. With `err(C,m)`, 3 gives `C ∈ codes(ω_s)`, and the error clauses partition that set, so exactly one names `C`. Now the route rule applies to an environment that satisfies its premises. *To:* by Theorem 8 each new value is in `⟦σ⟧ ⊆ ⟦Σ(s')(y)⟧`, and the old slots that stay live are too. The facts `Φ(s')` and the checks `K_{s'}` hold by the last two premises. That is 2 for the new frame. *End:* 4 by the premises. *Fail:* 4. *Raise:* `c ⊆ E` and the cause is unchanged.
- *Timer, Wake, Observe.* The value of `unit`, or a fact of the type in the table. `TaskFailed` is in `codes(obs)`. A wake second may exceed `T`; 5 speaks of deadlines only.
- *Intent.* `args` have a value in the argument type by Theorem 8. `c̄` is unchanged, `n+1` is as in 5, and `d ≤ dl(π) ≤ T`.
- *Accept, Beat.* `h ≤ d` is kept.
- *Answer, Expire, Lookup.* `ok(v)` arises only after `v ∈ ⟦τ_α⟧` was tested, and the `expect` lines and the grant's condition. Those tests have values, by Theorem 8, since the `Xⱼ` are typable for an arbitrary `res : τ_α` under the earlier ones. So `Φ_ω` holds. An error code is one of the table of answers, and each of these is in `codes(ω_s)`: an answer with a code that the grant does not declare is `TaskFailed`. `again` increases a counter only if `pick` found one below its limit, so 5 holds.
- *Fork, Unit, Round.* The child's input is in `⟦A⟧` and satisfies `Q̄`, by the premises of `ω ▷`. For a unit the item is an arbitrary one of the source, whose rows were decoded into the row type. For a round, 6 gives `carry ∈ ⟦R⟧` and, for `k ≥ 1`, `Z̄`; the test was false; so the premise of `rounds` gives `Q̄`. For `k = 0` it is the premise about `e₀`. Unit keeps `u − m ≤ c`, by its condition.
- *Par-ok, Commit, Round-ok, Each-end, Round-end.* The results satisfy `R` and `Z̄` by 4 for the child. Collected lists have one entry for each unit, so `len(res) ≤ max`, and the number of units is the number of items without `batch`. For `rounds`, Round-end with `ok` happens when the test is true, so `g[res/a]` holds. The carry facts are an instance of Iter, by the induction on rounds in Theorem 8.
- *Par-cut, Par-err, Each-stop, Round-err, Swept.* The error is the child's, whose code is in its `E ⊆ codes(ω_s)`, or `TooManyLost`, which is there exactly if a tolerance is written. Par-cut keeps 6, since it removes frames and marks them.
- *Restart.* `resolve(err(Socket))` has a code that every mutating `ext` has in its `codes`, and `WriteFailed` is in those of a writer.
- *Redrive.* The first state of a successor consists of results that were well typed in the predecessor and of frames in `enter` with the slots they had.

*Flush, Dispatch, Crash.* `state` is a function of `H`. Flush and Dispatch do not change `H`. A crash replaces `H = D·V` by `D`, which was the history of an earlier reachable state, since records are appended one at a time and flushed in order. That state is well typed. ∎

### Progress

**Theorem 10 (progress).** In every reachable configuration whose status is `running` and that has not crashed, either a rule that needs nothing from outside is possible now, or there is a second `w ≤ T` such that one is possible as soon as the clock shows `w`.

*Proof.* If `t' ≥ T`, Deadline is possible. Otherwise take a frame `π` of `F` without children. `F` is finite and not empty, since the root is removed only by a final status. By Theorem 9 and Theorem 8 every expression that a rule evaluates has a value.

- `enter`: Go, Switch, Timer, Observe, Intent, Fork, Open-source, Unit, Each-end, Round or Round-end, by the kind of state. Switch finds a row by Corollary 6a.
- `timer(w)`, `delay(·,·,w)`: Wake or Intent at `w`, or Deadline at `T` if `T ≤ w`.
- `open(·,·,d,h,·)`: Expire at `min(d,h) ≤ T`.
- `settle`, `sweep` with `L ≠ ∅`: a lookup is answered, or counts as `Pending` after the contract's time. If that passes `T`, Deadline comes first.
- `sweep` with `L = ∅`: Swept. `out(ω)`: Clause, since exactly one clause fits.
- `ret(ω)`: at the root, Finish. Below it, the parent is in `kids`, and it collects the result.
- `kids`, with no child frame. *`par`:* every branch is finished or cancelled. If all are `ok`, Par-ok. Otherwise let `i` be the first branch that finished with an error. Cancelled branches come after a branch that failed, so every branch before `i` is finished with `ok`, and Par-err is possible. *`each`:* if a unit `m` exists that is not committed and was started, it has no frame, so it is finished, and Commit is possible. If it was not started then, since units start in order, `u = m`, and `u − m = 0 < c`, so Unit is possible. If no unit is left, Each-end. *`seq`, `rounds`:* Round if its condition holds, and otherwise Round-end, whose condition is the complement. ∎

Two things make the `each` case work, and both are rules of the language: units commit in order, and `c ≥ 1` counts started units that are not committed. There is no lock and no shared pool that a unit waits for while it holds a place, because the engine reserves what a run needs before it starts.

### Termination

For a state `s` let `reps(s) = 1 + Σ max` over its retriers and rate line. Let `Λ` be the contract's bound on lookups for a key and `R` its bound on restarts. Define by recursion on the tree of graphs

```text
N(G) = Σ_s N(s)          N(go) = N(switch) = 1      N(timer) = 3      N(obs) = 2
N(ext)    = 1 + reps · (4 + w + Λ)                   w the time limit in seconds, 0 without beat
N(par)    = 1 + reps · (4 + Σᵢ (N(Gᵢ) + 2))
N(each)   = 1 + reps · (6 + N(read) + N(write) + max · (N(G) + 4))
N(seq)    = N(rounds) = 1 + reps · (6 + N(read) + max · (N(G) + 4))
N_P       = 3 + R + (Λ + 2) · N(G_root)
```

**Theorem 11 (termination).** (a) Every reachable history has at most `N_P` records. (b) Every sequence of transitions has at most `3·(R+1)·(N_P+1)` members. (c) Under T6 every run reaches a final status. Its last step before the final record is made at a second before `T`, and the final record is made no later than the first step at or after `T`.

*Proof.* (a) Assign to each record what it is about: the path, the state, the attempt or repeat number, and the kind of event. We show that no such label is used twice in a history, and count labels. The routes of a graph are acyclic, so one invocation enters a state at most once. A path names one invocation: branch names and unit numbers differ among siblings, rounds and repeats are numbered upwards. Attempts are numbered upwards, and there are at most `reps(s)`, by 5 of Theorem 9. An attempt has one intent, at most one acceptance, one record that ends it, and one record for the end of its settling, and at most `Λ` lookups. Its heartbeats are recorded in different seconds from its start to `d`, of which there are at most `w`. For composites, each child adds its start, its finish and, in `each`, its commit, and a repeat adds its own bookkeeping, for which the constants allow. By induction on the tree of graphs a root invocation has at most `N(G_root)` such records. Sweeps add at most `Λ+1` records for each key, and there are no more keys than intents. Restarts, the input and the final status add `R + 3`.

(b) Each rule except Flush, Dispatch, Crash and Restart appends a record. Between two crashes `H` only grows, so there are at most `N_P` such steps. Each nonempty flush moves at least one record, so there are at most `N_P`. An attempt is dispatched at most once between two starts, so there are at most `N_P` dispatches. There are at most `R+1` restarts that matter, since the one after the bound gives a final status.

(c) By (b) the run makes finitely many transitions. Suppose none is final. After the last, either the engine is stopped, and T6 starts it again, which is a transition; or by Theorem 10 a rule becomes possible at some second, the clock reaches it, and by T6 a possible step is taken. Both contradict "last". While `t' < T` the steps before the end are made, and at `t' ≥ T` only the rules of the run apply, each of which is final. ∎

**What is not true.** "Every run ends within its deadline" is false as a statement about wall-clock time. An engine that is switched off at the deadline records the final status when it is switched on again. The specification now says what (c) says.

### Resources

Let `C⁺` stand for an additive resource and `C^` for one that is held. The recurrences are the [table of budgets](velvet-language.md#budgets):

```text
C⁺(G) = max over paths of Σ C⁺(s)          C^(G) = max over paths of max (C^(s) + slots(s))
C⁺(s) = reps · C⁺(one repeat)              C^(s) = C^(one repeat)
par:  C⁺ = join + Σ C⁺(Gᵢ)                  C^ = join + Σ C^(Gᵢ)
each: C⁺ = read + write + max · (unit + C⁺(G))        C^ = results + c · (unit + C^(G))
seq, rounds: C⁺ = read + max · (round + C⁺(G))        C^ = carry + round + C^(G)
```

The leaves are parameters: the bytes, units or sends of one step, as functions of the proved maxima of sizes.

**Theorem 12.** In every reachable state the amount charged of an additive resource is at most `C⁺(G_root)`, and the amount held is at most `C^(G_root)`, if the leaves bound one step. In particular the sends of one operation key are at most `reps(s)` intents, and an intent is sent once if the operation mutates and at most `R+1` times if not.

*Proof.* Additive: induction on the tree of graphs, and inside a graph on the path taken. One invocation follows one path, so the maximum over paths bounds its sum. `par` runs every branch at most once in a repeat, `each` at most `max` units, `seq` and `rounds` at most `max` rounds, by 6 of Theorem 9 and the rule Unit, which runs no unit that is not in the source. The number of repeats is at most `reps`, by 5.

Held: at any moment a frame is in one state. Its children are all branches, or at most `c` started and uncommitted units, by `u − m ≤ c`, or one round. A new repeat starts after Swept, which needs every child frame of the old one to be gone and every key settled. So two repeats never hold anything at once. Results wait in `χ`, for which `results` is reserved.

Sends: an intent is recorded for each attempt, and Theorem 15 below counts the dispatches. ∎

**What is charged and what is done.** The charge is a function of the history, so a crash gives back the charges of the records it lost. The work itself was done. The physical work of a run is therefore at most `(R+1)·C⁺`, and the specification now says this, since it used to claim the proved budget for all work.

**Heartbeats.** Without the condition "no heartbeat was recorded in this second" the theorem is false: a worker could send heartbeats without end and each was a record. The rule is new in the specification.

### Replay

**Theorem 13 (deterministic replay).** (a) `state(H)` is a function. (b) Let two executions of `P` on any two conforming engines have the same sequence of external records. Then they have the same history, and so the same states, values, intents and charges. (c) After a crash and restart, the engine is in the state of a prefix of the old history, with the restart applied. No record that was made known to anyone outside is lost.

*Proof.* (a) `state` is the fold of `apply`, and `apply` is a function.

(b) By induction on the position. The state before it is the same by (a). If the next record is external it is the same by assumption. Otherwise the external sequence tells which frame steps and at which second. For a frame in a given phase, the conditions of the rules exclude each other: Go, Switch and the rest differ by the kind of state, Accept, Beat, Answer and Expire by the message and by `t' < min(d,h)`, and in `kids` the conditions of the rules are disjoint apart from Unit and Commit, or Collect of two children, which the choice of step decides. So one rule applies. The record it appends is computed from the state by expressions, whose values are unique, and by `pick`, `min` and the other functions above.

(c) A crash leaves `D`, a prefix of `H`. Exposed dispatches, a suspension and a reported status need their records in `D`, and with them every earlier record, since a flush moves a prefix. ∎

What a crash can lose was seen by nobody except through a dispatch that does not mutate. Such a dispatch may be made again with **other arguments**: a number drawn after the last flush can be drawn again. This is harmless only if the service does not use the operation key to match it with the first. The specification used to send the key with every attempt and to promise the same bytes for the same key. That was false for this case, and now only mutations carry their key.

### Schedules

**Theorem 14.** Let a composite state be `par`, or `each`, and let each child `i` be such that its own answers, recorded seconds and facts lead it to the outcome `ωᵢ` when it is allowed to finish. Suppose that no hard fault happens, that the run's deadline does not pass, and that every key that must be settled is settled. Then the outcome of the state does not depend on the order in which the steps of different children are taken.

*Proof.* Children share no data. A frame reads its own `in`, slots and phase, and writes its own phase and children. So each child that is not cancelled reaches `ωᵢ`.

*`par`.* If every `ωᵢ` is `ok`, no branch is cancelled and the outcome is the record of the results. Otherwise let `j` be the least index with an error. Par-cut for a branch `i` cancels only branches after `i`, and only an `i` with an error has one, so `i ≥ j`, and `j` and all before it are never cancelled. They finish. Par-err needs every branch before the reported one to have finished with `ok`, so it reports `j` and no other.

*`each`.* Units commit in order, so after `m` commits the failure count is `Σ_{i<m, ωᵢ error} items(i)`, which depends on `m` only. The state stops at the least `m` at which a tolerance is exceeded, or with no tolerance at the first error. No unit before that is cancelled, because units are only cancelled by stopping. ∎

**The strong form is false.** "The same input gives the same result under every schedule" fails in three ways, which no rule can remove without a cost that the language does not want to pay.

1. A branch that would end in a hard fault may be cancelled first, by an earlier branch that fails, or not. The run is `failed` in one schedule and `faulted` in the other.
2. Cancelling a child may leave a mutation to settle. Whether one is open depends on the schedule, and settling may fail.
3. Time is shared. A child that is slowed by another may meet its own deadline.

Each of these is in the recorded history, so Theorem 13 still holds.

### Effects

**Lemma 15a.** Two intents of one execution have the same operation key only if they are attempts of one activation of one operation. Their arguments are then the same bytes.

*Proof.* The key is the encoding of a list, which is injective by Lemma 0. It holds the run, the path, the state, the role, the operation and an ordinal. The path includes every repeat number. A state is entered at most once in an invocation, as in Theorem 11, and role, operation and ordinal tell apart the operations of one state. The arguments are evaluated at the first attempt and read from its record afterwards. For a mutation that record is durable before the first dispatch, so no crash loses it after a dispatch. ∎

**Theorem 15 (no operation twice).** Assume T3, T4 and T5. In an execution with any number of crashes, and in all its redrives:

(a) Without `dedup`, a mutating operation key is dispatched at most once.
(b) With `dedup`, it is performed at most once.
(c) If a clause or a retry rule without `dedup` receives `Timeout`, `HeartbeatTimeout`, `Socket` or `WriteFailed` from a mutation, then no attempt of it had or will have an effect.

*Proof.* (a) Without `dedup` the program has no retrier or rate line, or it was refused with `E_IDEM`. So `pick` is always `none`, no phase `delay` arises, and there is one intent for each key in one run. Dispatch for a mutation needs the intent in `D` and no message since the last start. If a crash follows the intent, Restart changes the phase to `resolve(err(Socket))`, which is `settle`, since `pick` is `none`; an accepted attempt stays `open`, and Dispatch excludes mutations after a crash. From `settle` no rule leads back to a dispatch: `Final` gives `out`, `NoEffect` gives `again(ε) = out(ε)`, and `Accepted` gives an accepted `open`. So there is at most one message. Another owner cannot add one, because T3 lets one owner extend the history and the intent must be in it.

A redrive is a new run with new keys. For each key of the old run that is not in a complete state it first asks the adapter. `Final` reuses the outcome and dispatches nothing. `NoEffect` means that the old message has no effect, now or later, and the operation is dispatched under a new key. So across runs at most one of the keys has an effect.

(b) Every message of a key carries the same arguments, by Lemma 15a, and T4 says that the service performs the operation once for a key.

(c) These errors of a mutation are unresolved, so `resolve` gives `settle`. The error reaches `again`, and with `pick = none` a clause, only after `NoEffect`, which by T4 means what is claimed. ∎

**What this does not say.** A composite state with a retrier runs fresh children, whose mutations are new operations with new keys. The contract must [permit this](velvet-language.md#retry) for the state. A `loop` or a `map` performs a mutation once for each round or unit, by design. And with `dedup`, a retry after an error that the service recorded as the operation's outcome gets the same error again.

**The old rule for redrives broke (a).** A `pay` whose answer arrived and failed its `expect` has a known outcome. It was therefore not "unresolved", the run failed, and a redrive would have entered `pay` again and paid twice. The rule now covers every mutation outside a complete state, resolved or not.

### Authority

**Theorem 16 (no effect without a grant).** In every execution, every message in `M` belongs to an operation `(α,s)` for which the contract has one grant with that mode, those capabilities and a path, method and argument type that admit the message, and the grant was in force when the message was sent. Every observation is of a fact that the contract permits at that state.

*Proof.* Messages enter `M` by Dispatch only. It acts on a phase `open`, which only Intent creates, in a state `do ext(α,m,…)`, or in the source or sink of an `each` or `seq`. The premise of `ext ▷` requires the grant, matched as a whole, and places the arguments in its argument type; Theorem 8 makes this true of the value sent. Dispatch tests that the grant is in force. Expressions send nothing: their meaning is a function into `Val`, and the definition has no clause that mentions `M`. Observe is the only rule that obtains a fact, and the premise of `obs ▷` is the permission. ∎

Two kinds of message are not operations of the program: a question about a key, and a request to stop a job or a called run. They belong to the intent they concern and are allowed after its grant is withdrawn. Without this, revoking a grant would make every open mutation of a run impossible to settle. The specification now says so. A called run acts under its own contract, which this theorem covers when it is applied to that run.

## Verification conditions

The rules above have premises of the form `Γ;Φ ⊨ ψ`. For each, the checker writes a script over integers and Booleans. This section says why an accepted script implies the premise.

### From values to symbols

Each program point has a finite set of symbols, as the table in [Symbolic values](velvet-language.md#symbolic-values) gives them. For an environment `ρ` at that point, an assignment `μ` **represents** `ρ` if:

1. the symbol of an `int` or `instant` has its value, and a `bool` symbol its truth value
2. the symbol of a join of literals has the number of its literal, a constructor symbol the number of its constructor, and a length symbol the length
3. if a list or dictionary is not empty, the symbols of its arbitrary item represent **some** item of it, and the same for an arbitrary position
4. if a constructor has a payload, the symbols of that payload, under that constructor's number, represent it
5. the symbol of a fresh quantity (a product, quotient, remainder or opaque test) has the value of that quantity, if the expression is evaluated in `ρ`.

Symbols that 3–5 do not fix are unconstrained by `ρ`: the item of an empty list, the payload of a constructor that is not there, and a quotient that is not computed.

**The guard rule.** A premise about a symbol of kind 3, 4 or 5 is written as an implication `g => φ`, where `g` is the condition under which the symbol is fixed: the length is at least 1; the constructor symbol has that number; the conjunction of the guards under which the expression is evaluated.

The specification did not state this rule, and without it the method is unsound. Three programs that it would have admitted:

```text
xs : [...int&>=5&<=3]                 the item facts 5<=x<=3 are false, so every goal after xs is proved
o  : #option(int&>=5&<=3)             the same for the payload, although o is None
in.d != 0 && div_floor(in.n,by:in.d) > 1
                                      the remainder facts 0<=r<|d| are false at d=0, so the script
                                      "proves" in.d != 0 for everything that follows
```

**Lemma 17a.** For every `ρ` with `ρ ⊨ Γ` and `ρ ⊨ Φ`, and every choice of an item in each nonempty list, there is a `μ` that represents `ρ` with this choice, satisfies every premise of the script, and gives every translated test of `Φ` and of the goal its truth value in `ρ`.

*Proof.* Fix the symbols of 1–5 as the conditions say and the others arbitrarily within the bounds that the script declares for them, which are nonempty, since a symbol without a guard has the range of its kind. We check the premises by their origin.

- *Bounds of types.* True of values in `⟦Γ(x)⟧`. For items and payloads they are implications, true by 3 and 4, or with a false left side.
- *Linear terms.* `+`, `-`, negation, multiplication by a literal and comparison of integers are translated to themselves. The value of a term in the script is the exact integer, and it equals the machine's value because the overflow goal of that operation is proved before the result is used.
- *Products.* For `x ∈ [a,b]`, `y ∈ [c,d]` the product `x·y` is linear in `x` for fixed `y`, so it takes its extremes at the ends of `x`; each of those is linear in `y`. So `xy` lies between the least and greatest of `ac, ad, bc, bd`.
- *Quotients and remainders.* The defining equation `n = d·q + r` with the side conditions of the rounding is true where the operation is evaluated, which is the guard. For a literal `d` the equation is linear. For a variable `d`, `|q| ≤ |n|`, since `|d| ≥ 1`: a quotient rounded towards zero has `|q| ≤ |n|/|d|`, and if it is rounded away then `n ≠ 0` and `|d| ≥ 2`, so `|q| < |n|/|d| + 1 ≤ |n|/2 + 1`, and the integer `|q|` is at most `|n|`.
- *Opaque tests* (`contains`, text and `float` tests that are not decided). A fresh Boolean with the test's value. The same test on the same values has the same value, so sharing the symbol is right. Two items of one list have separate symbols, except where the same index expression is used.
- *Facts about a whole list*, such as "`p` holds of every item". They hold of the chosen item.
- *Facts of calls, child graphs and services.* Theorem 8 and Theorem 9 give the types, the `ensures` and the tested `expect` lines.
- *Guards, matches and their negations.* Boolean structure is translated as it is, and the atoms have their values, so a negation is right as well. An atom that is approximated is a fresh symbol with the exact truth value. It is never a weaker test, whose negation would be too strong. ∎

**Languages and intervals.** A text is represented by a regular language that contains it and a `float` by an interval. These are upper approximations, and a complement of an upper approximation is not one. So `!(matches(s,P) && c)`, where nothing is known of `c`, must leave the language of `s` alone, and must not narrow it to the complement of `P`. The specification now requires negations to be moved inward to single tests before a language or an interval is narrowed, with a test that says nothing leaving it alone in both polarities. For a single test, narrowing by the exact set or its exact complement is right. Conjunction is intersection and disjunction is union, which keep upper approximations.

**Theorem 17 (soundness of goals).** Let a script assert the premises of `Γ;Φ ⊨ ψ` and the negation of `ψ`. If it is unsatisfiable, then `Γ;Φ ⊨ ψ`. If the goal is about "every item" or "every position", the conclusion holds of each.

*Proof.* Suppose `ρ ⊨ Γ`, `ρ ⊨ Φ`, and `ψ` is not true in `ρ`. That `ψ` has a value follows from the goals for its own subexpressions. If `ψ` speaks of an item, choose an item for which it fails. By Lemma 17a some `μ` satisfies the premises and gives `ψ` the value false, so it satisfies the script. ∎

**No goal is its own premise.** A goal is proved from facts that arise before it in the order of evaluation: declarations, guards, earlier bindings, and goals at earlier places. Proved goals may be used later. Since the order is well founded, if every goal is accepted then all are true, by induction along it. In particular the bounds of a result are not a premise of its own overflow goal.

**The converse is false.** A script may be satisfiable although the goal holds: products lose the relation between factors, items of one list share no identity, and texts keep only a language. The checker then refuses a correct program. `in.a*in.a>=0` for `in.a` in −3..3 is an example. This is a limit that the specification states and not an error.

### Result facts

The table [Facts about results](velvet-language.md#facts-about-results) is a list of premises. Each row must be true of the function that it names. Rows not listed here restate the definition of the built-in, such as `zip` or `count`, or the length in its signature.

| Row | Argument |
| --- | --- |
| A comprehension | `flat` of Theorem 8. With one `for` and no `if`, every inner list has one item, so the length is `n`. An `if` makes it 0 or 1. |
| `partition` | `⌈n/k⌉` chunks, which is at least 1 for `n ≥ 1` and at most `n`. All but the last have `k` items. |
| `unique`, `distinct_by`, `group_by` | The first item is always kept, and no item is kept twice. |
| `oks`, `errors` | Each item is in exactly one of the two. |
| `slice` | After clamping, `from' = min(max(from,0),n)` and `to' = min(max(to,0),n)`, and the length is `max(0,to'−from')`. If `from > n` or `to < 0` then `min(to,n)−max(from,0) < 0` and both are 0. Otherwise the two differences are equal, or both are at most 0. |
| `range` | The items are `from + j·step` for `0 ≤ j` while they are before `to`, which is `j < (to−from)/step`. |
| `sum` of `int` | A partial total of `j` items is between `j·a` and `j·b` with `0 ≤ j ≤ n`, and `j·a ≥ min(0,n·a)`. |
| `sum` of `float` | Lemma 17b |
| `average` | Lemma 17b. **The old fact, "between the least and the greatest item", is false.** Three items `0.1` have the sum `0.30000000000000004` and the average `0.10000000000000002`. |
| `to_dict` | One entry for each field that is present. With optional fields that is a range and not "the number of fields", which the table used to say. |
| `put`, `without`, `merge` | A dictionary has one entry for a key. |
| `pow` | For `a ≥ 0`, `0 ≤ aᵇ ≤ max(a,1)^b`, which grows with `b`. In general `\|aᵇ\| = \|a\|^b`. |
| `sqrt`, `to_float`, `floor`, `ceil`, `round`, `round_to` | Each is a monotonic real function followed by a monotonic rounding. |
| `text_len`, `bytes_len` | A scalar value has 1 to 4 bytes in UTF-8. |
| `upper`, `lower` | At most `3p`. This is a property of tables. A script confirmed it for every scalar value with Unicode 15.1. **It was not checked with 16.0**, which the specification names. |
| `uri_component`, `uri_text` | A byte becomes 1 or 3 bytes. |
| `replace`, `replace_matches` | At most `min(k,p)` separate nonempty occurrences, each adding at most `u` bytes. |
| `split`, `split_text`, `split_matches`, `find_all` | At most `p` separate separators or matches, each not empty. |
| `encode64`, `decode64`, `hex`, `unhex`, `uri_decode` | Counting bytes in groups. Padding only shortens `decode64`. |
| `join` | `n` items and `n−1` separators. |

**Lemma 17b.** Let `x₁,…,x_k` be binary64 numbers with `|xᵢ| ≤ m` and `k ≤ 2²⁰`, and let `ŝⱼ` be the partial totals, each rounded to nearest. If `k·m·(1+2⁻³²)` is at most the greatest finite number, then every `ŝⱼ` is finite with `|ŝⱼ| ≤ j·m·(1+2⁻³²)`. If all `xᵢ` are in `[a,b]` with `m = max(|a|,|b|)`, the average `fl(ŝ_k/k)` is in the interval from `a − m·2⁻³²` to `b + m·2⁻³²`, rounded outward.

*Proof.* Let `u = 2⁻⁵³`. An addition that does not overflow satisfies `fl(x+y) = (x+y)(1+δ)` with `|δ| ≤ u`, and this includes subnormal results, which are exact. We claim `|ŝⱼ| ≤ j·m·(1+u)^(j−1)`. For `j = 1`, `ŝ₁ = x₁`. If it holds for `j−1`, the exact sum `ŝⱼ₋₁ + xⱼ` is at most `(j−1)m(1+u)^(j−2) + m ≤ j·m·(1+u)^(j−2)` in magnitude, and the rounding adds one factor. Now `(1+u)^(j−1) ≤ exp(2²⁰·2⁻⁵³) = exp(2⁻³³) < 1 + 2⁻³²`. So every exact sum is below the greatest finite number, and its rounding is finite.

For the average let `sⱼ` be the exact total and `eⱼ = |ŝⱼ − sⱼ|`. Then `eⱼ ≤ eⱼ₋₁ + u·j·m·(1+2⁻³²)`, and `e_k ≤ u·m·(1+2⁻³²)·k(k+1)/2`. So `|ŝ_k/k − s_k/k| ≤ m·2⁻⁵³·(2²⁰+1)/2·(1+2⁻³²) < m·2⁻³²`, with `s_k/k ∈ [a,b]`. Rounding to nearest is monotonic, so the rounded quotient stays within the interval rounded outward. ∎

### Merging

At a state `s'` with incoming edges `1,…,k`, edge `i` has an environment type `Γᵢ`, facts `Φᵢ` and for each live slot `y` a value `ŷᵢ`. The checker builds `Σ(s')` and `Φ(s')` in three parts:

1. types by the hull, and ranges, lengths, intervals and languages by the union or convex hull over the edges
2. each fact `φ` known on edge `i` and written over slots that live on, if it is proved on every other edge
3. each check of `s'`, which is proved **on every edge, with the facts and values of that edge**.

**Theorem 18.** The premises of the rule To hold for every edge into `s'`.

*Proof.* (1) `ŷᵢ ∈ ⟦σᵢ⟧ ⊆ ⟦⊔σ⟧` by Lemma 4(a), and a range that contains each edge's range contains its value. (2) `φ[ŷᵢ/y]` is in `Φᵢ`, and for the other edges it was proved. (3) By the goals, each check under the checks before it. ∎

**Part 3 is new.** The specification used to prove the checks of a state after the merge. Then the first worked program is refused. Its state `pay` has the edges `approved=false, due_cents<=5000` and `approved=true, due_cents>=5001`. No fact of one edge holds on the other, so the merge keeps neither, and nothing proves `approved||due_cents<=5000`, which holds on both. Proved on each edge, it does, and it is then a fact that the merged state has. An `assert` at a meeting point is how an author says what the paths have in common. The cost is one goal for each check and edge.

### Certificates

A script is a finite set of assertions over Boolean variables and integer variables. Its atoms are Boolean variables and linear inequalities `e <= 0` with integer coefficients. An equation is two inequalities. Every integer variable `x` has asserted bounds `lo <= x <= hi`.

A **certificate** is a finite binary tree. An inner node carries an atom of the script or `x <= k`. Its left branch assumes the atom and its right branch the negation, where the negation of `e <= 0` is `1−e <= 0`. A leaf is one of two things:

- **(B)** the number of an assertion that is false by evaluating its Boolean structure, with the value of each atom that the branch assumed, and with no atom used that was not assumed
- **(F)** for each inequality `eᵢ <= 0` that the branch assumed or that is itself an assertion, a whole weight `wᵢ ≥ 0`, such that `Σ wᵢ·eᵢ` is a constant `c ≥ 1`.

**Theorem 19.** (a) If a certificate is accepted, the script is unsatisfiable. (b) Every unsatisfiable script has a certificate. (c) The test uses only additions, multiplications and comparisons of integers, and its time is linear in the number of integer operations that the tree writes down.

*Proof.* (a) Suppose `μ` satisfies the script. Walk down from the root, taking the branch whose assumption `μ` satisfies. One always exists: over the integers, `e <= 0` or `1−e <= 0`. At the leaf `μ` satisfies every assumption of the branch and every assertion. At (B) the assertion is false under `μ`. At (F), `0 ≥ Σ wᵢ·eᵢ(μ) = c ≥ 1`. Both are contradictions.

(b) Split first on every atom of the script, then, for each integer variable, on `x <= k` for `k = lo, lo+1, …, hi−1`. Consider a leaf. If the assumed values make some assertion false, use (B). Otherwise all assertions are true under the assumed values of the atoms. The splits leave for each variable a single value `x = kₓ`, as `x−kₓ <= 0` and `kₓ−x <= 0`, or an immediate contradiction between two of them or with a bound, whose sum is a constant of at least 1. If in the point `k̄` every assumed atom had its assumed value, the point and the Boolean values would satisfy the script. So some assumed `e <= 0` is violated: `e(k̄) = c ≥ 1`. With `e = Σ aₓ·x + b`, add to `e` the inequality `kₓ−x <= 0` with weight `aₓ` for `aₓ ≥ 0`, and `x−kₓ <= 0` with weight `−aₓ` for `aₓ < 0`. The sum is the constant `Σ aₓ·kₓ + b = c`.

(c) By inspection. ∎

The tree of (b) is useless in practice and shows only that failure to find one is a matter of effort. Two corrections to the specification come from writing this down. A leaf could only hold weights, which cannot refute a Boolean assertion, so most certificates did not exist in that format. And the weighted sum was required to be `0 <= -1` exactly, where whole weights may give only `0 <= -3`.

## Soundness of admission

**Theorem 20.** Assume T1–T5 and T7. Let `flow build` accept `P` under the contract `Γ_h`, and let a run of `P` start on an input that passed phase 7. Then in every execution, with any number of crashes and every order of steps:

1. every expression that is evaluated has a value of its type, and no check fails
2. every state is well typed, and a result given to anyone is in the result type and satisfies the `ensures` of the root, the host's included
3. the run makes at most `3·(R+1)·(N_P+1)` transitions, its charges and holdings are within the contract's limits, and with T6 it reaches a final status as Theorem 11 says
4. every message and every observation is one that the contract grants at its state
5. no mutating operation is performed twice, and no error clause is reached by `Timeout`, `HeartbeatTimeout`, `Socket` or `WriteFailed` of a mutation that had an effect, if it has no deduplication
6. the history determines the run.

*Proof.* `P` passed phases 1–4, so by T1 it elaborates to a core program in which scopes, types, coverage, ownership, acyclicity, the partition of error codes, grants and `E_IDEM` are as the rules ask. It passed phase 5. Each remaining premise `Γ;Φ ⊨ ψ` of the rules was a goal. If it was about integers, the kernel accepted a certificate. By T2 the certificate meets the definition, so by Theorem 19(a) the script is unsatisfiable, and by Theorem 17 the premise holds. What Z3 answered is not used. If it was about texts or floats, both implementations accepted it, and T2 gives the premise. Merges give the premises of To by Theorem 18. So `P` is well formed. The engine executes this program and no other, by phase 6 and T7, and by T3 it takes only the steps of the model.

Now 1 is Theorem 8 with Theorem 9. 2 is Theorem 9, at Finish. 3 is Theorem 11 and Theorem 12 with the budget goals. 4 is Theorem 16. 5 is Theorem 15. 6 is Theorem 13. ∎

The theorem is about safety under the contract. It does not say that the program is useful or that its assertions say enough. [What the guarantee does not cover](velvet-language.md#what-the-guarantee-does-not-cover) lists the rest.

## Statements that are false

Each of these is easy to believe, and some were written in an earlier text. The right column is what holds.

| False | True |
| --- | --- |
| The join of types at a meeting point is the least upper bound | It is an upper bound. Lemma 4 |
| `&` and `\|` distribute for types with defaults | They do for the types without the defaults. Theorem 3 |
| The lattice laws hold of a dictionary met with a record | They hold after the constraint is applied. Lemma 2 |
| An accepted `case` has no clause that cannot be taken | It has none by types. Liveness by facts is asked about ranges, and can miss one. |
| A `case` refused with `E_CASE` has a value that it misses | With sibling bounds it may not. Corollary 6b |
| The checker accepts every safe program | It is sound and not complete. Theorem 17 |
| The result of a run does not depend on the schedule | Without hard faults, late deadlines and failed settling. Theorem 14 |
| A run ends before its deadline | Its work does. Theorem 11(c) |
| The work of a run is within its budget | Its charges are. The physical work is within `R+1` times that. |
| No mutation ever happens twice | No operation does. A composite state that the contract lets repeat performs new ones. Theorem 15 |
| Nothing outside sees what a crash loses | Only a request that does not mutate can have been seen. Theorem 13 |

## Defects found by formalizing

Each was in the specification before this document was written. The rule in the last column is now in it.

| | Defect | Kind | Now |
| ---: | --- | --- | --- |
| 1 | Facts about an item, a payload or a quotient were premises also where the item, payload or quotient does not exist. An empty item type proved anything. | Unsound proof | Such facts are [conditional](velvet-language.md#symbolic-values) |
| 2 | Negated guards could narrow a text or a `float` by the complement of an approximation | Unsound proof | Negation moves to single tests first |
| 3 | `average` was said to lie between the least and the greatest item | False fact | A margin of `m·2⁻³²` |
| 4 | `to_dict` was said to have as many entries as the record type has fields | False fact | From the required fields to all fields |
| 5 | The static type of an accumulator was not fixed. With the seed's type, `case` on it was complete with one literal. | Unsound typing | The kind form of the seed, or a claim |
| 6 | Item facts of a list accumulator were kept if "the items that the body adds" had them, and not tested for a body that changes items | Unsound proof | The body must keep them, as a goal |
| 7 | A `loop` had to prove the graph's `requires` for the first value only | Unsound proof | Also for every carried value |
| 8 | A redrive could perform a mutation again whose outcome was known and had failed an `expect` | Double effect | Every mutation outside a complete state is settled first |
| 9 | A request that does not mutate carried its key and could be sent after a crash with other arguments | Wrong answer | Only mutations carry keys |
| 10 | A crash made every open intent unresolved, also a callback that a person had a day to answer. The run would have ended in `Indeterminate`. | Contradiction | An accepted attempt stays open. Lookups may answer `Accepted`. |
| 11 | `NoEffect` after a crash let "the error" apply, and there was none | Undefined | The error is `Socket`, or `WriteFailed` for a writer |
| 12 | `call start` with a retry after `Timeout` was said both to find the same run and to start a new one | Contradiction | It finds the same run |
| 13 | Heartbeats were recorded without a limit | Unbounded history | One record in a second |
| 14 | Work repeated after a crash was outside every budget | False guarantee | Charges follow the history, with a bound on physical work |
| 15 | The checks of a state were proved after the merge, so the first worked program was refused | Refuses its own example | Proved on each edge |
| 16 | `err.code` over `300..599` has more than 256 alternatives, so the same program met the limit on inclusion | Refuses its own example | Literals of one kind are one alternative |
| 17 | Compatibility was tested on pairs of types, which made the verdict on three paths depend on their order, and refused `{a:None}` beside `{a:Some(1)}` | Order dependence | A condition on the whole family, by members |
| 18 | The laws of the lattice were claimed for marked types, and joins were moved outward with their marks | False law | Defaults are computed on the type as written |
| 19 | A dictionary constraint could be applied before an open record met its host type, and then missed fields | Order dependence | All conjuncts are gathered first |
| 20 | Certificates could not refute Boolean structure and had to sum to exactly −1 | Format without proofs | Two kinds of leaf, and any constant below 0 |
| 21 | "No expression's type depends on where it stands", beside rules by which `{a:None}` and `{}` do | Contradiction | The two exceptions are named |
| 22 | The guarantee said "no mutation is sent again without deduplication", although a contract may permit repeats | False guarantee | It speaks of operations |
| 23 | An input that a root `requires` excludes, with the contract's permission, had no stated fate | Undefined | `E_INPUT`, and no run starts |
| 24 | A lookup after a grant was revoked was not permitted | Cannot settle | Lookups and stop requests follow the intent |
| 25 | Coverage was said to end because types are finite, which its list rule does not respect | Wrong argument | A measure on patterns |
| 26 | Coverage can demand a clause that liveness refuses | No way stated | Narrow the subject with a claim |
| 27 | `sum([])` of a list without an item type had no kind | Undefined | `E_TYPE` |

## Mechanization

Nothing below exists. This is what a Lean 4 development would need, in the order in which the parts depend on each other. The statements are in ordinary notation, to be fixed before any proof is tried.

| Module | Defines | States |
| --- | --- | --- |
| `Value` | `Val`, `W`, `size` | `W v ++ z = W v' ++ z' → v = v' ∧ z = z'` |
| `Ty` | Normal types, `⟦·⟧ : Ty → Set Val`, `meet`, `hull`, `collect`, marked types | `⟦meet a b⟧ = ⟦a⟧ ∩ ⟦b⟧` for types of separate kinds; `⟦a⟧ ⊆ ⟦hull a b⟧`; the laws of Theorem 3 and the counterexample |
| `Incl` | `incl : Ty → Ty → Bool`, over oracles for regular languages and linear arithmetic | `incl a b = true ↔ ⟦a⟧ ⊆ ⟦b⟧` |
| `Pat` | `matches`, `parts`, `useful`, `named` | `useful P q = true ↔ ∃ v̄, v̄ ∈ ⟦T̄°⟧ ∧ matches q v̄ ∧ ∀ r ∈ P, ¬ matches r v̄` |
| `Prim` | Each built-in as a total function on its domain, with the table of facts | `v̄ ∈ dom f → ⟦f⟧ v̄ ∈ ⟦τ_f⟧ ∧ facts f v̄ (⟦f⟧ v̄)`, once for each row |
| `Float` | Lemma 17b over a model of binary64, which exists in published libraries for other provers | `abs ŝⱼ ≤ j·m·(1+2⁻³²)` and the interval of the average |
| `Expr` | The core, `⟦·⟧ : Expr → Env → Option Val`, the typing rules | `Γ;Φ ⊢ e : τ → ρ ⊨ Γ → ρ ⊨ Φ → ∃ v, ⟦e⟧ρ = some v ∧ v ∈ ⟦τ⟧` |
| `Graph` | Well-formed graphs, `codes`, routes | The partition of error codes, and acyclicity as a well-founded order |
| `Run` | Configurations, records, `apply`, the transition relation | `⊢ S₀`; `⊢ S → S ⟶ S' → ⊢ S'`; `running S → ¬ crashed S → ∃ w ≤ T, enabledAt S w` |
| `Term` | The labels of records and `N_P` | `reachable H → length H ≤ N_P`; no execution has more than `3·(R+1)·(N_P+1)` transitions |
| `Effect` | Messages, the adapter as a parameter with axioms T4 | `mutates o → ¬ dedup o → count (sends κ) ≤ 1` |
| `Conf` | Independence of sibling frames | Theorem 14, with its three hypotheses |
| `VC` | Scripts, `represents`, the translation | `unsat (script Γ Φ ψ) → Γ;Φ ⊨ ψ` |
| `Kernel` | The certificate test as a function that can be run | `check s c = true → unsat s`; `unsat s → bounded s → ∃ c, check s c = true` |
| `Admit` | The parts joined | Theorem 20 |

Where the work would be:

1. **`Kernel` is the best first step.** It is small, needs nothing else, and its executable function could be the kernel itself, which would remove most of T2 for integers.
2. **`Prim` is the largest.** There are about a hundred built-ins, and the rows about Unicode case mapping, `float_text` and dates are proofs about tables.
3. **`VC` needs care with item symbols.** Lemma 17a quantifies over a choice of item for each list, nested lists included. The proof here treats nesting by repeating the choice and does not spell out the induction.
4. **T1 would remain** unless the front end were written in Lean as well, or its output were checked against the source for each program. A proof about the core says nothing about a wrong parser.
5. **T3 would remain.** An engine that is fast will not be the Lean relation. The [simulator](velvet-language.md#simulation) compares one with a reference interpreter, and that interpreter could be extracted from `Run`.

What is least certain in this document, in the author's judgment: the constants in `N(·)`, which were chosen generously and not by enumerating records; the interplay of `sweep` with nested composites, where the keys of all descendants are collected at once; the rows of [result facts](#result-facts) marked as definitions; and the claim in Lemma 17a for lists nested in lists.
