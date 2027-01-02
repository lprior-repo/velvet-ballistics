# Flowlang status

[The Flowlang Specification](velvet-language.md) defines the language. This page says what `main` does. No tool in this repository is a conforming checker or runtime for edition 2.0 yet. Nothing runs a Flow program. [The Formal Foundation](flowlang-formal.md) proves properties of the language on paper. No machine has checked those proofs, and no code is claimed to follow them. The `flow` command, its compiler, its formatter, its proof kernel and the runtime are specified and not built.

## By file

| You have | What the code does |
| --- | --- |
| A `vl 2.0` file | Every command refuses it. The header, the grammar and everything after them are new in this specification. |
| A `wf v=1 edition=1.6` file | Every command refuses it. It is the spelling of a withdrawn draft. |
| A `wf v=1` file without an edition, which is [edition 1.5](velvet-1/legacy-forms.md#flow-edition-15) | `velvet-compiler structural` checks grammar, graph shape, `uses` and `sets`. No tool proves it. Nothing runs it. |
| A [dense Flow](velvet-1/legacy-forms.md#part-l--legacy-dense-flow) file | `velvet-compiler` proves it against a host contract and writes evidence. `expand` prints its edition 1.5 form. Nothing runs it. |
| A [plan](velvet-1/legacy-forms.md#part-p--plans) | `velvet-compiler` proves it against a host contract and writes evidence. Nothing runs it. |
| A [compact program](velvet-1/legacy-forms.md#part-a--compact-programs) | The `velvet` command checks it and runs it. |
| A YAML workflow | The runtime runs it. The [runtime contract](../velvet-ballistics-MASTER.md) describes it. Flow replaces YAML, and YAML is retired once Flow runs. [Moving from YAML](velvet-language.md#from-yaml) maps one to the other. |

## By chapter

| Specification | On `main` |
| --- | --- |
| [Source](velvet-language.md#source-code-representation) and [grammar](velvet-language.md#appendix-e-complete-grammar) | No parser for edition 2.0. The parsers here read edition 1.5, dense Flow and plans, which have no comments, types, triggers or assertions. |
| [Canonical form](velvet-language.md#canonical-form) | No formatter. Edition 1.5 files must already be exact. |
| [Derived facts](velvet-language.md#derived-facts) | The dense expander derives `uses` and `sets`. Nothing derives slot liveness, error sets or credentials, and nothing prints them. |
| [Functions](velvet-language.md#functions) and [modules](velvet-language.md#modules) | None |
| [Assertions](velvet-language.md#assertions), [names and units](velvet-language.md#names-and-units) and the other rules from [Tiger Style](velvet-language.md#appendix-h-tiger-style) | None as rules for a program |
| [Types](velvet-language.md#types) | No `type` declarations. The dense checker knows intervals, lengths, label unions and closed records from the contract. No CUE syntax, text patterns, open records, embedding, defaults, dictionaries, custom types or type parameters. |
| [Expressions](velvet-language.md#expressions) and [built-ins](velvet-language.md#built-in-functions) | Checked and never evaluated for Flow. The checker knows the edition 1.5 operators, collection methods and functions. Comprehensions, interpolation, pipelines, labels and claims do not exist. |
| [Matching](velvet-language.md#matching) and [coverage](velvet-language.md#coverage) | The dense checker requires `match_option` and `match_result` to handle both sides and every `choice` to have an `else`. There are no patterns, no coverage algorithm and no missing pattern in a diagnostic. |
| [States](velvet-language.md#states) | The checker knows the twelve edition 1.5 kinds in their old spelling. `reduce`, `call`, `ask` and `event` do not exist, nor does `worker` mode, a clause that continues after an error, or an exact error set. No kind runs. |
| [Execution](velvet-language.md#execution), [effects](velvet-language.md#effects) and [durability](velvet-language.md#durability) | Nothing for Flow. The YAML runtime has its own journal and recovery. |
| [One runtime](velvet-language.md#execution) and [waiting](velvet-language.md#waiting) | None for Flow. The YAML runtime already has parts that the [engine requirements](velvet-language.md#engine-requirements) ask for: numeric tables, a budget computed before a run, pooled frames, bounded queues and shards that own their runs. Nobody has checked it against those requirements. |
| [Simulation](velvet-language.md#simulation) | Nothing for Flow |
| [Host contract](velvet-language.md#the-host-contract) | The JSON formats `vl-proof-1` for dense Flow and `vl-plan-1.5` for plans. Neither holds conditions on the program or kept assertions. |
| [Verification](velvet-language.md#verification) | A different method. The dense checker searches for arithmetic witnesses itself and replays them. It does not run Z3. The `smt` commands print goals, and `scripts/check-velvet-native.sh` has Z3 audit them in the test gate. There is no separate [kernel](velvet-language.md#certificates). |
| [Evidence and re-check](velvet-language.md#evidence) | `verify` rebuilds a dense proof and compares it. Nothing checks at the start of a run, because there is no run. |
| [Diagnostics](velvet-language.md#diagnostics) | A bare code without a position, a needed fact or a fix. Several codes differ from the specification's. |
| [The compiler](velvet-language.md#the-compiler) | No `flow` command. Nothing writes an artifact from Flow. |

## What `PASS` means

`structural` prints `PASS` for files that are wrong. It does not check types, ranges, permissions or cost. It also accepts an undefined constant, `res` or `err` where neither exists, a normal edge into `report_fail`, a repeated error code and a nested collection method that rebinds `x`. Treat `PASS` as a grammar and graph check and never as admission.

## Known limits of the dense checker

- It wants a proof for every operand, including one that `&&`, `||` or `?:` would skip.
- It refuses arithmetic that might overflow or divide by zero, even where a handler would catch the fault in edition 1.5.
- The `space` it reports is the contract's `max_bytes` ceiling and not a computed total.
- Its evidence does not record which build of the checker produced it.
