# Building Flowlang 1.6

`spec.md` in this directory is the only source of truth. Where this guide and the spec differ, the spec wins. Read the sections your lane names in full, plus "Notation", "Diagnostics", "Appendix C" and "Appendix E".

## Rules for every lane

1. Edit only the files your lane owns. Put submodules in a directory of the same name, such as `src/syntax/lexer.rs`. Do not edit `ast.rs`, `diag.rs`, `lib.rs`, `Cargo.toml`, or anything outside `crates/flowlang`, `crates/flow_kernel` and `docs/flowlang`. If a shared file needs a change, say exactly which in your final report.
2. Keep each file under 1,000 lines. Workspace lints forbid `unwrap`, `expect`, `panic`, indexing, string slicing, `as` casts and unchecked arithmetic, in tests too. Use `get`, `checked_*`, `try_from` and tests that return `Result`. Never add `allow`.
3. Never stub, weaken or skip a rule to make something pass. Unfinished work goes in the final report as a list. Do not claim that something works unless a test you ran shows it.
4. Input is hostile. Check every limit before allocating, bound recursion, and return a finding instead of crashing.
5. Tests: at least one accepting and one refusing case for each rule and each diagnostic code in your sections, with the expected values taken from the spec text and not from your output.
6. Output must be deterministic. Use `BTreeMap`, never iterate a `HashMap`, and read no clock, environment or locale.
7. Finish with `cargo fmt`, `cargo clippy -p flowlang -p flow-kernel --all-targets -- -D warnings` and `cargo test -p flowlang -p flow-kernel` all passing. Commit on the branch you are on. Do not push, merge, rebase or switch branches, and do not touch `/home/lewis/src/Velvet`.
8. Final report: public API as built, test count, spec rules not covered, and problems found in the spec.

## Interfaces between lanes

Lanes run at the same time, so these signatures are fixed. Adding functions is fine.

```text
syntax::frame(bytes: &[u8]) -> Phase<Source>            phase 0 for the file: size, line length, UTF-8, controls, comments, edition
syntax::parse(source: &Source) -> Phase<Program>        phase 1, accepts loose text
syntax::parse_type(text: &str) -> Phase<Type>           one type, for the contract and tests
syntax::parse_expr(text: &str) -> Phase<Expr>           one expression
syntax::parse_error_codes(text: &str) -> Phase<Errors>
syntax::strip_comments(text: &str) -> String            canonical source from canonical text
Source { text: String, comments: Vec<Comment> }

format::canonicalize(program: Program) -> Program       steps 2 to 8 on the tree
format::print(program: &Program) -> String              layout, with comments
format::expr(e: &Expr) -> String                        canonical spelling, also used for `need`
format::ty(t: &Type) -> String
format::check(source: &Source, program: &Program) -> Phase<()>   E_FORMAT

pattern::Lang                                            a regular language over Unicode scalar values
  parse(&str), literal(&str), any(), none(), byte_len(lo: u64, hi: Option<u64>), order(RelOp, &str)
  and(&self,&Self), or, not, concat                      -> Result<Lang, LangError>
  is_empty(), contains(&str), is_subset(&self,&Self) -> Result<bool, LangError>
  byte_lengths() -> (u64, Option<u64>)                   least and greatest accepted byte length
  count_up_to(limit: u64) -> Option<u64>                 number of texts if finite and within limit
LangError { Syntax, TooLarge }                           E_PATTERN, E_UNPROVED after a meet or union

ty::Types                                                resolved declarations, host met with source
  resolve(host: &[TypeDecl], source: &[TypeDecl]) -> Phase<Types>
  get(&self, name: &str) -> Option<&Ty>
  lower(&self, t: &ast::Type) -> Phase<Ty>               an annotation
Ty: meet, join, kind_form, fits, compatible, is_subset, is_bottom, is_closed, is_bounded, contains(&Value), default_value()

value::Value: logical_size() -> u64, encode() -> Vec<u8>, decode(&[u8]) -> Result<Value, DecodeError>   (W, Appendix F)
json::decode(text: &str, ty: &Ty, undeclared: Undeclared) -> Result<Decoded, JsonError>
json::encode(v: &Value, ty: &Ty) -> Result<String, JsonError>
json::longest(ty: &Ty) -> Option<u64>

builtins::SIGNATURES                                     one table: name, parameter types, result type, proof duty
builtins::call(name: &str, args: &[Value], types: &[Ty]) -> Result<Value, EvalError>
eval::Env                                                in, out, v, c, res, err, ctx, item, index, carry and bound names
eval::eval(e: &Expr, env: &Env) -> Result<Value, EvalError>   counts cost as the spec says

contract::Contract, contract::parse(bytes: &[u8]) -> Phase<Contract>   JSON file format, documented in docs/flowlang/contract.md
structure::check(p: &Program, density: &Density) -> Phase<Structure>   phase 2, and the graph tree, canonical order and claim counts

proof::lia::{Term, Formula, Script}                      builder that prints the script text below
proof::solver::{find, ask}                               pinned Z3 process, one per goal
proof::certify::{unsat_tree, sat_model}                  deterministic certificate search
flow_kernel::check(script: &str, expected: Answer, certificate: &str) -> Result<(), Refusal>
flow_kernel::text::decide(goal: &str) -> Result<bool, Refusal>
flow_kernel::float::decide(goal: &str) -> Result<bool, Refusal>
```

## Script and certificate text

All three are ASCII S-expressions. The kernel has its own reader. Nothing is shared with `flowlang`.

**Script.** The option lines of "Determinism", `(set-logic QF_LIA)`, `(declare-const NAME Int|Bool)`, `(assert F)` and one final `(check-sat)`.

```text
F = true | false | NAME | (not F) | (and F F...) | (or F F...) | (=> F F)
  | (<= T T) | (< T T) | (>= T T) | (> T T) | (= T T)
T = NATURAL | (- NATURAL) | NAME | (+ T T...) | (- T T) | (* K T)      K = NATURAL | (- NATURAL)
```

The reader turns `(= a b)` into `(and (<= a b) (<= b a))`, and every comparison into `e <= 0` over integers, so `a < b` is `a-b+1 <= 0` and the negation of `e <= 0` is `1-e <= 0`. Arithmetic is exact. A kernel that uses `i128` refuses on overflow.

**Certificate for `sat`.** `(model (NAME VALUE)...)`, one entry for every declared constant in order. The kernel evaluates every assertion.

**Certificate for `unsat`.** A tree.

```text
TREE = (bool NAME TREE TREE)        left assumes NAME, right assumes (not NAME)
     | (le T K TREE TREE)           left assumes T <= K, right assumes T >= K+1, for any linear T
     | (leaf (REF WEIGHT)...)       a contradiction
REF  = pN                           the Nth assumption on the path from the root, from 0
     | aN                           the Nth assertion of the script, from 0
     | aN.M                         the Mth conjunct of it, after simplification
```

Simplification is the same in both programs. It pushes `not` down to the atoms, replaces a Boolean or an atom that the path decides, replaces an atom with no variables by `true` or `false`, drops neutral members, and splices a conjunction inside a conjunction into it, in order. `M` counts the members of that flat conjunction from 0. A `pN` always stands for the inequality of that assumption itself and is never simplified.

Kernel limits: 16 MiB for a script or a certificate, 1,048,576 nodes, 65,536 members in a list, depth 128 for a formula and 4,096 for a tree, and one step counter over the whole check that refuses with `TooLarge`. Reserved words of SMT-LIB, `true` and `false` included, are not names.

At a leaf the kernel simplifies each assertion it refers to under the Boolean assumptions of the path, and an atom that equals a path assumption or its negation counts as true or false. The result must be one inequality `e <= 0`, or `false`, which counts as `1 <= 0`. Weights are natural numbers. The weighted sum must be `c <= 0` with every variable cancelled and `c >= 1`. Anything else is refused.

**Text goal.** `(subset L L)` or `(empty L)`, with `L = (any) | (none) | (lit S) | (pat S) | (len LO HI|inf) | (order OP S) | (and L L...) | (or L L...) | (not L) | (cat L L...)`. `S` is a string in double quotes, and every byte outside printable ASCII, and `"` and `\`, is written `\xHH` over its UTF-8.

**Float goal.** `(within E LO HI)`, `(nonzero E)` or `(finite E)`, with `E = (iv LO HI) | (add E E) | (sub E E) | (mul E E) | (div E E) | (neg E) | (abs E) | (min E E) | (max E E) | (sqrt E) | (sum E COUNT)`. Endpoints are 16 hexadecimal digits of binary64. `sum` uses the bound in "Symbolic values".

## Wave 2

Wave 2 starts when wave 1 is merged. `typed.rs` is the shared interface. Phases 4 to 6 walk `ast::Program` for control flow and find typed expressions by `typed::Place`.

```text
data::check(p: &Program, s: &Structure, c: &Contract) -> Phase<TypedProgram>              phase 3
authority::check(p, s, t: &TypedProgram, c) -> Phase<Authority>                           phase 4; Authority maps each operation state to its one grant
proof::sym::{Sym, Store}                     symbols of a value, one fresh set per read rule 1 of "Symbolic values"
proof::expr::eval(e: &Typed, st: &mut Store) -> Sym      symbolic evaluation; emits the goals of operators, built-ins and macros
proof::flow::goals(p, s, t, a: &Authority, c) -> Phase<Vec<Goal>>     walks states in canonical order, merges, child summaries, liveness, substance
proof::budget::bounds(...) -> Phase<Budget>               worst case of each limit, and its goals
proof::discharge(goals: Vec<Goal>, how: Build | Recheck(&Evidence)) -> Phase<Vec<Proved>>
Goal { condition: Code, at, span, field, rule, need, body: Script(Script, Answer) | Text(String) | Float(String) }
artifact::{Artifact, write, read, verify}                 phase 6, written to a temporary file and renamed
```

Goal order, symbol names and script bytes depend on nothing but the canonical source and the contract.

## Conformance corpus

The corpus is written from the spec alone, before the checker works, so that it tests the checker and not the reverse. Authors do not read, run or compile any Rust code. Each area owns one directory, `crates/flowlang/tests/corpus/AREA/`, and edits nothing else.

**Programs.** `NAME.vl` files, and a `cases.json` with one entry for each:

```json
{"file":"guard-removed.vl","contract":"base.json","expect":"E_DIV_ZERO","at":"calculate","line":12,"spec":"Operators","why":"the guard no longer excludes zero"}
```

`expect` is `admit` or the one code the spec assigns. `at` and `line` are left out for `admit`. `spec` is the heading that decides the case. Contracts follow the draft in `/home/lewis/src/Velvet-flow/contract/docs/flowlang/contract.md`, which may still change, so share as few contract files as possible between cases.

1. Every refusing program is an accepted program with one small change, and the accepted one is in the corpus too. Nothing else may be wrong with it, or a checker could refuse it for another reason.
2. Each program is complete, canonical and has the assertions that the density rule asks for, unless the case is about exactly that.
3. Each rule, each row of a table and each stated limit in the area has a case. A limit has two: at the limit, and one past it.
4. Copy no answer from an implementation. If the spec does not decide a case, leave it out and list it in the final report.

**Values.** Where an area tests expressions, `values.json` holds entries such as `{"expr":"div_floor(in.a,in.b)","in":{"type":"{a:int,b:int}","json":{"a":-7,"b":2}},"type":"int","json":-4,"spec":"Operators"}`. `"refuse":"E_..."` replaces `json` where the checker must refuse. `cost` is added where the spec gives one.

**Runs.** Where an area tests execution, `runs.json` holds the program, the contract, the input, the outcome of each request in order, and the expected states, requests and result.

## Rulings

Points that the spec leaves open, decided once for every lane. The evaluator, the budget and the corpus all follow them.

1. **Items of a result.** In the cost of a macro or fold, "one unit per item of its result" counts the items of a `list` and the entries of a `dict`. Every other result adds 0, including `option`, records and tuples. An item is visited once its body has started, so `all`, `exists` and `exists_one` charge only up to the item where they stop.
2. **No overhead.** A literal, a `let` and a `case` cost nothing beyond the parts that are evaluated.
3. **Conditional.** `p?a:b` is an operator: `1 + W(p) + W(selected) + W(result)`, plus the cost of evaluating `p` and the selected side. The budget reserves the dearer side.
4. **Short circuit.** `&&` and `||` cost `1 + W` of each operand that was evaluated `+ W(result)`. `or_default` follows the same rule: `W(e)` counts only if `e` was evaluated.
5. **Work of a state.** Work units count evaluated expressions only. A state, a route and a round add none of their own. `cleanup_work` is a separate limit and is never part of the comparison with `work_units`.

**Sources for the corpus.** Authors may use the whole spec, the contract format in `contract.md`, and these rulings. The sections named in a task say where its cases come from, not what may be read. "Undecided" means that none of the three sources gives an answer. Such a point removes one case, never an area. Where only engine bytes or history bytes are open, set those limits generously in the contract and test the others.

**More rulings.**

6. **Codes of built-in duties.** In a "Must be proved" column, "fits" and "finite" are `E_OVERFLOW`, a zero divisor is `E_DIV_ZERO`, an index is `E_INDEX`, and everything else is `E_RANGE`. So `abs` of the smallest `int` is `E_OVERFLOW`.
7. **Several findings.** Where one change breaks several rules of one phase, `expect` in `cases.json` is a list of codes in source order, as in the Introduction, where a weaker guard gives both `E_ASSERT` and `E_DIV_ZERO`.
8. **Whole and part.** A state that reads `in` and also `in.a` lists both in `uses`. They are distinct paths.
9. **Typed evaluation.** A run evaluates `typed::Typed`, through `eval::typed(e: &Typed, env: &Env) -> Result<Value, EvalError>`, which shares its operators, macros and cost with `eval::eval`. For `sum` it passes the static result type as `types[0]`, because an empty list does not say whether its total is `0` or `0.0`.
10. **Pattern positions.** A single-character part is one position. `*`, `+` and `?` add none of their own. `{m}` is `m` copies, `{m,n}` is `n` copies and `{m,}` is `m+1` copies.
11. **Assertion counts.** After the findings, `flow check` and `flow build` write one more line to standard output once phase 2 has passed: `{"counts":[{"graph":"main","states":3,"requires":1,"ensures":1,"expect":0,"assert":2}]}`, with graphs in canonical order. `states` is the `n` of the density rule, and `assert` includes `never`. Lines that make the same claim count once.
12. **One automaton.** `pattern::Lang` is the only automaton in `flowlang`. The kernel has its own, and nothing else does.

13. **Three sizes.** They are different and must not be mixed. The logical size (spec "Logical size") serves `max_bytes` and the byte limits. The size of `W` (Appendix F) serves cost. The longest JSON form (spec "Encoding JSON") serves `to_json`. In `relations.json` the operations are `size_logical`, `size_w` and `size`, in that order. Each gives the greatest size of any value of the type in `left`, or null if there is none.
14. **JSON form of a float.** The checker uses 32 bytes, the bound that `float_text` declares. Whether a float reaches it is not decided by the spec, so the corpus has no exact JSON size for a type that contains a float.
15. **Open types in inclusion.** Inclusion compares sets of values, and an open record may hold other fields. So `{a:int,...}` is not included in `{a:int}`, and `{a:int}` is included in `{a:int,...}`. That an open type cannot be the type of a slot, input or result is a separate rule, `E_TYPE`. In `relations.json`, `includes` means `left` is included in `right`.
16. **Cost of a path.** The grammar reads `in.a` as a name and one selector, and each costs 1. So `in.a` costs 2, `c.rate` 2, `err.code` 2 and `ctx.run.id` 3, whatever node a typed tree uses for it. The cost is always 1 for the name plus 1 for each `.field`.
17. **Cost of assertions.** Assertions are evaluated in production and are part of `work_units`: every `requires` at the start of its graph, every `ensures` at each success, and every `assert`, `never` and `expect` at its state. The `requires` and `ensures` that the contract states for the root are evaluated too, and are charged even where the program has the same line. So `divide` with its example contract costs at most 166: `requires` 2·22, the guard 22, `never` 22, `div_floor` 32, `ensures` 2·23.

**No false text.** What you read on screen can pass through a secret filter that prints two asterisks, the word redacted and two asterisks in place of a value. That text is never in the spec. Never write it into a file.

## Titania, models and proofs

Tests and the corpus are not enough for a checker that others trust. Every lane works with Titania, and the design and the decisions that matter are modelled or proved.

**Titania.** Before each commit run `titania-check tiger --staged`. It must report nothing for the files you own. Do not change its policy, and do not add exceptions. Code written before this rule is cleaned by the lane that owns it: `flow_kernel` first, then `proof`, `eval` and `builtins`, then the rest. The whole of both crates must be clean before the work is done. Keep decisions in small pure functions and I/O at the edge, because the proofs need that too.

`scripts/check-flowlang-titania.sh` runs the fast checks and then Titania's compiler lints on both crates. The compiler lints stop at the first crate that fails, so `flowlang` is checked only once `flow_kernel` is clean.

**Who proves what.**

| Tool | Subject | Place |
| --- | --- | --- |
| TLA+ (TLC) | Behaviour over time: runs, steps, retries, deadlines, cancellation, effects, crashes, resume, redrive, evidence checks | `specs/flowlang/` |
| Verus | Correct for all inputs: the kernel accepts no wrong certificate, the worst case of a budget covers every route, merged facts are sound | `verification/verus/flowlang/` |
| Flux | Bounds in the types: limits, counters, lengths, indexes, fuel | `verification/flux/flowlang/` |
| Kani | The compiled code for bounded inputs: no panic or overflow, numeric built-ins, codecs, readers | `verification/kani/flowlang/` |

**Rules for a model or a proof.**

1. It is about production code. Verus, Flux and Kani roots include the production file with `#[path]`, as `verification/verus/action_bounds.rs` does. A copy of the code proves nothing. Annotations in production files stand behind `cfg_attr`, as in `crates/vb_core/src/budget/dimension.rs`, and add no dependency.
2. No `assume`, `admit`, `external_body`, `trusted`, `ignore`, stub or disabled check. If something cannot be proved, say so in the report. Do not weaken the statement until it passes.
3. State the property from the spec, with its heading, before looking at the code. If the code does not satisfy it, that is a bug in the code: report it to the lane that owns the file, with the counterexample.
4. Every proof is shown to be able to fail. Keep a few planted faults for each, and a script that checks that the tool refuses every one of them. Kani harnesses have `kani::cover!` for the cases that matter. Every TLA+ action must occur, and every invariant must fail for a planted fault.
5. Record the bounds. TLC and Kani show a property only within the bounds that were run, and the report says so in those words.
6. One proof job at a time in a lane, with a limit on memory: `systemd-run --user --scope --collect -p MemoryMax=16G -p MemorySwapMax=0 COMMAND`. The wrappers put jobs in a shared queue, so a quiet tool is usually waiting. Do not kill or go around it. TLC runs with at most 4 workers.
7. Each lane has one script, `scripts/check-flowlang-NAME.sh`, which runs everything from a clean state and fails if a tool is missing. The main session connects these scripts to Moon.
8. Lanes that own production code help: when a prover asks for a decision to be moved into a small pure file, do it, with no change in behaviour.
