# Velvet qa1 gate design note

This note covers the first compact program, the qa1 gate. It is a test profile of the `velvet` command and is not Flow. [The Flowlang Specification](velvet-language.md) defines the language for new workflows. [Legacy forms](velvet-1/legacy-forms.md#part-a--compact-programs) defines the compact programs. Where this note differs from it, that document wins.

The qa1 profile has a closed Boolean input schema and a fixed host contract.

## Generation contract

The host owns the input types, allowed outcomes, available actions, resource ceiling and policy. The agent chooses a program within that boundary. The decoder supplies fixed fields and masks impossible continuations. The checker independently validates the completed bytes before admission. An agent cannot amend the contract to make its own proposal pass.

The compiler entry point is `vb_compile::vl::compile(&[u8]) -> Result<Gate, String>`. Check the source once, keep the immutable Gate and call `decide(row)` for each input. Only the compiler constructs a Gate. The CLI recompiles on every invocation. No new persisted record IDs or external actions.

```text
wf name=qa1 to=1s max_bytes=1024 start=g
node g kind=choice uses=[] sets=[]
  when cond=(in.clean&&(in.owner||in.review)&&in.tests) succeed=true
  else succeed=false
```

The four inputs are host facts. They do not count as workflow variables in uses. Only the condition varies. The grammar supplies every fixed byte including the final LF. A host can prefill the common prefix. If the application already knows which of the two policies to use, select it directly and skip model inference.

## Exact result for qa1

Define c, o, r, t as clean, owner approval, reviewer approval and passing tests. For every input the host requires

```text
(c ∧ t ∧ r) ⇒ allow ⇒ (c ∧ t ∧ (o ∨ r))
```

Only c=t=o=true and r=false distinguishes the upper and lower bounds. Every other row is fixed. Thus exactly two truth tables satisfy the policy. This is an illustrative host policy, not an adopted Titania rule.

A clause is one positive input or a parenthesized disjunction of distinct sorted inputs. Conjoin distinct clauses in lexical order of their bare names joined by a vertical bar. Reject a clause if another clause is its subset. There are 15 nonempty subsets of four inputs and 32,767 nonempty families of those subsets. Removing redundant families leaves 166 canonical programs. The syntax excludes constants, negation, effects and cycles.

The test enumerates those families, checks distinct truth tables, compares all 2,656 program/input pairs against the core and reconstructs gate.gbnf from the admitted programs. The table index is c + 2o + 4r + 8t. Z3 separately checks that masks a000 and a800 are feasible and a third mask is impossible, even allowing arbitrary deterministic Boolean functions. A changed approval rule must update the reviewed policy, solver model and grammar together.

```sh
d=crates/vb_compile/examples/dense
cargo build --locked -p vb_compile --bin velvet
target/debug/velvet check "$d/gate.vl"
target/debug/velvet run "$d/gate.vl" 11
bash scripts/check-velvet-vl.sh
z3 "$d/contract.smt2"
```

Expected output is mask a800, allow=true, a passing gate, then sat, sat, unsat. Dropping the approval clause yields E_UNSAFE with clean=true owner=false review=false tests=true. Requiring owner instead of review wrongly blocks a required approval.

The compiler validates the source truth table first. It constructs typed WorkflowSource parts directly and calls compile_source. It runs each row in a fresh frame with a two-step budget and rejects a mismatch, extra node, incomplete step count or non-clean result. The workflow header is fixed and source reads are capped at 1,024 bytes. It does not enforce a production wall timeout or runtime memory limit. The SMT model concerns the policy. It does not prove the Rust parser, lowering, engine or correctness of host facts. The grammar is compared bytewise in tests and has not been exercised in an inference engine.

## Power of Ten and TigerStyle in Velvet

This maps [Holzmann’s Power of Ten](https://spinroot.com/gerard/pdf/P10.pdf) and [TigerStyle](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md) to the current profile. The first column describes the rule. The second identifies what a .vl program can do. The third identifies the independent implementation checks and remaining review.

| Rule | Compiler and workflow | Implementation evidence or gap |
| --- | --- | --- |
| 1. Simple control flow | A single total choice has two terminal outcomes. Calls, jumps, cycles and recursion are unrepresentable. | The decision path has no calls or loops. Rust rejects unconditional recursion. No whole-engine call graph proof. |
| 2. Bounded loops | At most 1,024 source bytes, 160 normalized bytes, six clauses, four alternatives per clause, 16 input rows and two steps per row. | The reader uses a 1,025-byte buffer and checks the extra byte. Test every accepted program. Blocking I/O still needs an external deadline. |
| 3. Allocation discipline | Admission may allocate. The executable decision is a private u16 table. | The lookup compiles separately with no_std, uses no allocator and checks row bounds before shifting. Compiler memory and the general engine are outside this claim. |
| 4. Small functions | The profile has one node and one expression. | The Moon task checks formatted profile Rust for 25 lines per function, 300 per file and 100 columns. The source scan is a formatting heuristic. |
| 5. Assertions | The policy has required and forbidden rows. Check both before lowering, then check engine agreement on every row. | Admission and lookup each have at least two failure guards. Test all 65,536 masks and every u8 row on admitted masks. No repository-wide assertion density claim. |
| 6. Narrow scope | Only four read-only host facts. No variable writes, captured state or implicit names. | The Gate field and constructor are private to the compiler implementation. |
| 7. Check failures | Every choice is total. Invalid input, compile errors and engine faults return errors. | Check reads, writes, flushes and engine results. Forbid unused must-use results. |
| 8. Limit preprocessing | No agent macros, includes or conditional compilation. | Review Rust macros separately. The checker does not expand arbitrary agent code. |
| 9. Restrict pointers | No address values, indirect dispatch or agent callbacks. | Unsafe Rust is forbidden in the new modules. No pointer audit of dependencies. |
| 10. Strict analysis | A caller cannot obtain the checked decision after an admission failure. | Moon ci depends on velvet-vl. It runs formatting, warnings-as-errors, scoped pedantic Clippy, compiler tests, Z3 and executable checks. A daily runner has not been configured. |

**Expansion invariant.** For each new workflow primitive, reject unknown or overflowing worst-case bounds before lowering. Track steps, live bytes, fan-out, action attempts and wait time separately. Sum sequential work and use branch maxima for exclusive choices. Sum parallel work and account for simultaneous live memory. Require finite loop visits and include retry and error paths. Compare the lowered costs independently and charge actual work at runtime. These are future obligations for general workflows. The review profile now implements a fixed local Map and counted loop. General composition remains pending.

## Production sequence

| Order | Change | Acceptance test |
| --- | --- | --- |
| 1 | Expand the Velvet frontend to general choice, pass, succeed and fail. Generate parser tables and GBNF from a single grammar with explicit whitespace and per-kind clauses. Retain the direct typed lowering already used for qa1. | Reject wrong clause order, missing else, empty nodes, unbound reads, duplicate fields and orphan nodes. Run the grammar against the actual target decoder. |
| 2 | Issue a host schema per tool. Compute reads, definite writes, taint, path effects and outcome coverage. Keep exact uses and sets in canonical bytes. Derive fixed fields in the host. | A write on just one predecessor cannot satisfy a read after the join. A hidden capability or unhandled failure stops admission. |
| 3 | Extend finite verification to bounded integers and closed records. Bind evidence to the exact graph, host policy, schema, limits and checker versions. | Reject overflow, stale evidence and solver unknown. Mutate an emitted comparison and require a concrete counterexample. Replay it on the runtime. |
| 4 | Add one mock action with explicit timeout, capabilities, retry policy and final error arm. | Denied actions never dispatch. A mutation retry requires a stable logical operation key and a host contract supporting deduplication. No waiver exists. |
| 5 | Add waits, bounded cycles, token callbacks, parallel and map incrementally. | Every cycle consumes a bounded resource or strictly decreases a well-founded rank on all relevant paths. Test restart, cancellation, sibling isolation and stale tickets before each feature ships. |

## Amendments to the supplied strict draft

- Use retry none or the ordered retry clause. Make it mandatory in the node-specific grammar. A generic list of arbitrary clauses cannot enforce this.
- A bound such as counter<N is a predicate. Prove a nonnegative rank and strict decrease on each cycle, including paths that reset counters. A path to an exit alone cannot establish termination.
- Require typed error recovery. Never repair a rejection by widening capabilities, declassifying a secret or changing the contract. Return a witness if no safe mechanical edit exists.
- Define header maps, records, namespace references and error context precisely. The supplied PR example mixes colon and equals field separators. Reserve generated identifiers and pin field order. Separate secrets from random and time labels.
- Preserve existing journal 57 and IPC 22. Keep JSON conversions outside the engine. Resolve the specified 78-byte header layout before changing persisted bytes.
- Measure tokens per accepted workflow and failed repairs on named tokenizers. Do not assume every verb is one token. Syntax constraints cannot prove intent.

## Design sources

[Rattle’s threat model](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md) motivates independent contract ownership and an explicit list of trusted components. [Blood](https://github.com/anomalyco/blood) informs explicit service requirements and exhaustive checking of finite models. [Gleam’s exhaustive cases](https://tour.gleam.run/flow-control/case-expressions/) inform coverage checks. The policy-specific grammar and comparison against Velvet execution are design choices for this prototype.
