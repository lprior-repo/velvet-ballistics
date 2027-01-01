# Velvet 1.5 · Compiler verification record

**Decision — keep execution disabled for the general language.** The Rust compiler can reject a workflow, derive static evidence and check a submitted derivation against trusted inputs. Its evidence is useful for review. It does not establish the safety of an executor.

Read the [language specification](../velvet-language.md) alongside this record. In the repository, run `bash scripts/check-velvet-native.sh` from the root. The gate requires the Rust workspace toolchain, Bash, jq, ripgrep, Verus and Z3. The compiler and proof generator themselves use only Rust's standard library.

## What passed

| Check | Result | What a failure would mean |
| --- | ---: | --- |
| New compiler tests | 53 passed | A checked property or regression changed |
| Existing compiler library and command tests | 815 + 1 passed | A previous compiler path regressed |
| Expanded source corpus | 48 exact verdicts | A valid input failed or a rejection had the wrong code |
| Dense examples and plans | 19 regenerated and verified | The source and host no longer yield matching evidence |
| Independent arithmetic reader | 934 implications accepted | A scale, weight, premise order or residual failed |
| Z3 audit | 934 satisfiable contexts and 934 unsatisfiable violations | A premise set was inconsistent or a conclusion did not follow |
| Corruption controls | 19 altered arithmetic streams refused | A reader ignored trailing data |
| Verus with cheating disabled | 18 verified, zero errors | A selected contract or proof failed |
| Portable solver controls | 10 laws and 3 expected counterexamples | A law failed or a deliberately weakened check passed |

The native gate also checks formatting, Clippy with warnings denied, production source sizes, fixture parity and the exact count of solver answers. The combined Moon task runs the existing compact checks first. These counts describe the checked corpus, not a success rate on unseen programs.

## What changed under review

Three independent agent reviews covered expressions, workflow lowering and plan operators. Eight additional synthetic review requests through the router produced four usable responses. The other four contributed no evidence. Judges proposed counterexamples. Only a reproducible check can affect acceptance.

| Attempt | Required behavior |
| --- | --- |
| Give an imported workflow too little fuel, then wrap it in a larger plan | Refuse at the child boundary and charge child work to the parent |
| Hide an unapproved operation through a pipeline or conflicting grant | Resolve the operation and check the host grant after lowering |
| Use a composite value in a literal HTTP path | Reject the path before dispatch can be considered |
| Supply a wait or timeout outside its representation | Reject before conversion |
| Shadow a binding or use an incomplete version token | Reject the source |
| Replay evidence against a changed input or append bytes | Reject the entire artifact |
| Omit the final equality round of a fixed point | Reject the insufficient round ceiling |

Small-domain searches complemented these tests. The affine experiment examined 32,805 systems. Of the 8,152 accepted systems, none had a counterexample in the checked domain. Other checks covered 125,250 partition calculations, 2,560 snapshot choices and 3,920 operator pairs. Finite experiments do not establish a universal theorem.

## How to interpret the proofs

The generator chooses obligations from the typed graph. It checks a representative item or induction step, then composes costs using cardinalities and concurrency ceilings. This keeps the proof for a large map independent of the number of actual input rows. A submitted proof cannot select its own host, source or goal file. The verifier rebuilds those inputs to arithmetic replay from the trusted pair.

Verus checks the production policy module in `crates/velvet_compiler/src/proof/policy.rs`. Nine executable helpers cover scaling, subtraction, acceptance, edges, quorum, spending, transitions, limits and sharing. Supporting mathematical results cover nonnegative weighted sums, implication under premise correspondence, bounded rounds, settled quorum, snapshot selection and ordered credit. The verification count includes proof work. It does not count verified compiler modules.

The price contract for the impact plan bounds estimated memory, journal volume and elapsed time under explicit host assumptions. A price must include cancellation, retries and cleanup where applicable. The gate checks the arithmetic. It does not measure a deployment.

## Remaining proof obligations

| Gap | What would close it |
| --- | --- |
| Source to goal completeness | A mechanized refinement from parsing and lowering through every success and error successor to a complete set of verification conditions. Today a missing condition can survive regeneration and both arithmetic audits. |
| Implementation correspondence | Connect every concrete primitive and certificate decoder to the proved mathematical relations, including overflow and resource failure paths. The current Verus target covers selected functions. |
| Invariant expressiveness | Check arbitrary D7 invariant tables and their initiation, preservation and exit obligations. The current wire subset requires an empty table and derives supported invariants internally. |
| Confidentiality | Prove information flow through control, errors and effects before allowing secret-bearing payloads in this profile. Current inputs are assumed public. |
| Physical bounds and recovery | Establish host price bounds and verify scheduling, durability, service behavior and replay against an implementation. No general executor was built in this phase. |

A rejected proof can still describe a safe program. The generator deliberately stops on an unsupported invariant, overflow, exhausted budget or failure to find an integer witness. It has no permissive fallback.

The engineering rules apply bounded inputs, explicit budgets, checked arithmetic, safe Rust, short functions and warning-free builds. Production modules are limited to 300 lines and the source check targets 60 lines per function. The compiler allocates bounded collections. No claim of heap-free operation, complete Holzmann compliance or end-to-end compiler correctness follows from these checks.
