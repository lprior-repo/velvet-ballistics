# Flowlang status

[The Flowlang Specification](velvet-language.md) defines the language. This page says what `main` does. No tool in this repository is a conforming checker or runtime for edition 1.6 yet. Nothing runs a Flow program. The `flow` command, its compiler, its formatter, its proof kernel and both runtimes are specified and not built.

## By file

| You have | What the code does |
| --- | --- |
| A `wf v=1 edition=1.6` file | Every command refuses it. |
| A `wf v=1` file without an edition, which is [edition 1.5](velvet-1/legacy-forms.md#flow-edition-15) | `velvet-compiler structural` checks grammar, graph shape, `uses` and `sets`. No tool proves it. Nothing runs it. |
| A [dense Flow](velvet-1/legacy-forms.md#part-l--legacy-dense-flow) file | `velvet-compiler` proves it against a host contract and writes evidence. `expand` prints its edition 1.5 form. Nothing runs it. |
| A [plan](velvet-1/legacy-forms.md#part-p--plans) | `velvet-compiler` proves it against a host contract and writes evidence. Nothing runs it. |
| A [compact program](velvet-1/legacy-forms.md#part-a--compact-programs) | The `velvet` command checks it and runs it. |
| A YAML workflow | The runtime runs it. The [runtime contract](../velvet-ballistics-MASTER.md) describes it. Flow replaces YAML, and YAML is retired once Flow runs. [Moving from YAML](velvet-language.md#appendix-j-moving-from-yaml) maps one to the other. |

## By chapter

| Specification | On `main` |
| --- | --- |
| [Source](velvet-language.md#source-code-representation) and [grammar](velvet-language.md#appendix-e-complete-grammar) | Edition 1.5 only. No comments, types, triggers, assertions, runtime or edition field. |
| [Canonical form](velvet-language.md#canonical-form) | No formatter. Edition 1.5 files must already be exact. |
| [Assertions](velvet-language.md#assertions), [names and units](velvet-language.md#names-and-units) and the other rules from [Tiger Style](velvet-language.md#appendix-h-tiger-style) | None as rules for a program |
| [Types](velvet-language.md#types) | No `type` declarations. The dense checker knows intervals, lengths, label unions and closed records from the contract. No CUE syntax, patterns, open records, embedding, defaults or dictionaries. |
| [Expressions](velvet-language.md#expressions) and [built-ins](velvet-language.md#built-in-functions) | Checked and never evaluated for Flow. The checker knows the edition 1.5 operators, collection methods and functions, and none of the 1.6 additions. |
| [States](velvet-language.md#states) | The checker knows the twelve edition 1.5 kinds. `reduce`, `call`, `ask` and `event` do not exist, nor does `worker` mode or a fallback handler. No kind runs. |
| [Execution](velvet-language.md#execution), [effects](velvet-language.md#effects) and [durability](velvet-language.md#durability) | Nothing for Flow. The YAML runtime has its own journal and recovery. |
| [Runtime profiles](velvet-language.md#runtime-profiles) | Neither exists. The YAML runtime already has parts that the [engine requirements](velvet-language.md#engine-requirements) ask for: numeric tables, a budget computed before a run, pooled frames, bounded queues and shards that own their runs. Nobody has checked it against those requirements. |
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
