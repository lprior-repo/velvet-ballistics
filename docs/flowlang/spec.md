# The Flowlang Specification

Language edition 1.6

This document defines the language. [Flowlang status](flowlang-status.md) records what the tools in this repository implement.

## Contents

- [Introduction](#introduction)
- [Notation](#notation)
- [Source code representation](#source-code-representation)<br>[Source limits](#source-limits)
- [Lexical elements](#lexical-elements)<br>[Comments](#comments) · [Tokens](#tokens) · [Reserved names](#reserved-names)
- [Program structure](#program-structure)<br>[Ordering and omission](#ordering-and-omission) · [Graphs](#graphs) · [Slots](#slots) · [Declared reads and writes](#declared-reads-and-writes) · [Names and units](#names-and-units) · [Assertions](#assertions) · [Routes](#routes) · [Triggers](#triggers)
- [Canonical form](#canonical-form)
- [Types](#types)<br>[Kinds and their values](#kinds-and-their-values) · [The value lattice](#the-value-lattice) · [Meet rules](#meet-rules) · [Records](#records) · [Patterns](#patterns) · [Defaults](#defaults) · [Type declarations](#type-declarations) · [Host types and effective types](#host-types-and-effective-types) · [Explicit bounds](#explicit-bounds) · [Deciding inclusion](#deciding-inclusion) · [Joining control paths](#joining-control-paths) · [Logical size](#logical-size) · [Decoding JSON](#decoding-json) · [Encoding JSON](#encoding-json)
- [Constants](#constants)
- [Expressions](#expressions)<br>[Grammar of expressions](#grammar-of-expressions) · [Names in scope](#names-in-scope) · [Typing](#typing) · [Evaluation](#evaluation) · [Operators](#operators) · [Case](#case) · [Folds](#folds) · [Macros](#macros) · [Context values](#context-values) · [Cost](#cost)
- [Built-in functions](#built-in-functions)<br>[General](#general) · [Numbers](#numbers) · [Lists](#lists) · [Dictionaries and records](#dictionaries-and-records) · [Text](#text) · [Encoding, hashing and JSON](#encoding-hashing-and-json) · [Time functions](#time-functions) · [Transformations](#transformations)
- [States](#states)<br>[Common clauses](#common-clauses) · [Pass](#pass) · [Choice](#choice) · [Wait](#wait) · [Succeed](#succeed) · [Fail](#fail) · [Task](#task) · [HTTP](#http) · [Parallel](#parallel) · [Map](#map) · [Reduce](#reduce) · [Loop](#loop) · [Call](#call) · [Ask](#ask) · [Event](#event) · [Observe](#observe) · [Report_fail](#report_fail)
- [Execution](#execution)<br>[Runs](#runs) · [Steps](#steps) · [Deadlines](#deadlines) · [Cancellation](#cancellation) · [Evaluation and commit](#evaluation-and-commit)
- [Effects](#effects)<br>[Operation identity](#operation-identity) · [Intent and outcome](#intent-and-outcome) · [Repeating an effect](#repeating-an-effect) · [Unresolved effects](#unresolved-effects)
- [Errors](#errors)<br>[Error names](#error-names) · [Hard faults](#hard-faults) · [Propagation](#propagation)
- [Durability](#durability)<br>[History](#history) · [Resume](#resume) · [Redrive](#redrive)
- [Runtime profiles](#runtime-profiles)<br>[The workflow runtime](#the-workflow-runtime) · [The DAG runtime](#the-dag-runtime) · [Engine requirements](#engine-requirements) · [Simulation](#simulation)
- [The host contract](#the-host-contract)<br>[Limits](#limits) · [Grants](#grants) · [Conditions on the program](#conditions-on-the-program) · [Public data](#public-data) · [Sensitive data](#sensitive-data) · [Program identity](#program-identity) · [Approval](#approval)
- [Verification](#verification)<br>[Admission](#admission) · [Verification conditions](#verification-conditions) · [Symbolic values](#symbolic-values) · [Facts about results](#facts-about-results) · [Merging facts](#merging-facts) · [Accumulators and carries](#accumulators-and-carries) · [Maps of any size](#maps-of-any-size) · [Budgets](#budgets) · [The logic](#the-logic) · [Certificates](#certificates) · [Determinism](#determinism) · [Evidence](#evidence) · [When the check runs](#when-the-check-runs) · [Diagnostics](#diagnostics)
- [The compiler](#the-compiler)
- [Strictness](#strictness)<br>[What the guarantee covers](#what-the-guarantee-covers) · [What the guarantee does not cover](#what-the-guarantee-does-not-cover)
- [Conformance](#conformance)<br>[Checkers](#checkers) · [Runtimes](#runtimes) · [Hosts](#hosts) · [What an implementation chooses](#what-an-implementation-chooses)
- [Compatibility](#compatibility)
- [Appendix A: Step Functions parity](#appendix-a-step-functions-parity)
- [Appendix B: JSONata parity](#appendix-b-jsonata-parity)
- [Appendix C: Diagnostic codes](#appendix-c-diagnostic-codes)
- [Appendix D: Worked programs](#appendix-d-worked-programs)
- [Appendix E: Complete grammar](#appendix-e-complete-grammar)
- [Appendix F: Canonical encoding](#appendix-f-canonical-encoding)
- [Appendix G: CUE parity](#appendix-g-cue-parity)
- [Appendix H: Tiger Style](#appendix-h-tiger-style)
- [Appendix I: Ideas from Rattle, Blood and Lean](#appendix-i-ideas-from-rattle-blood-and-lean)
- [Appendix J: Moving from YAML](#appendix-j-moving-from-yaml)
- [Appendix K: Instructions for an agent](#appendix-k-instructions-for-an-agent)

## Introduction

Flowlang, or Flow for short, is a language for workflows. It replaces YAML as the source language of this engine. [Appendix J](#appendix-j-moving-from-yaml) maps the old language to the new one. A program is one text file with the suffix `.vl`. It describes a graph of typed states that compute values, choose paths, wait, call services, fan out over collections and end in a result or a failure.

Flow has four parts.

- **States** control execution. They cover the work of every state in the [Amazon States Language](https://states-language.net/spec.html), and each has an exact bound. [Appendix A](#appendix-a-step-functions-parity) maps every ASL construct and lists the few that Flow leaves out.
- **[Flow expressions](#expressions)** compute on data. They are pure and total. Types form a lattice in the manner of [CUE](https://cuelang.org/docs/concept/the-logic-of-cue/), operators and macros follow [CEL](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md), and folds follow [Dhall](https://docs.dhall-lang.org/references/Built-in-types.html).
- **[Verification](#verification)** decides whether a program may run. A checker generates proof obligations from the program and discharges them with a pinned build of Z3, which runs only in `flow check` and `flow build`. A small separate kernel then checks each proof. Before a start, resume or redrive, and in `flow verify`, the checker generates every goal again, compares script digests, decides text and float goals again and has the kernel check every certificate again. Z3 does not run there, because its answer is not trusted without a certificate. A program with one undischarged obligation does not run.
- **[The compiler](#the-compiler)** is the only way from a source file to something an engine will execute. The engineering rules of [Tiger Style](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md) are compile errors here. [Appendix H](#appendix-h-tiger-style) traces each one.

A program runs on one of two [runtimes](#runtime-profiles). One is for acyclic work at high volume and the other for work that waits.

The author of a program is not trusted. The author may be a language model. A **host**, which is trusted, supplies a [host contract](#the-host-contract) that fixes what the program may receive, return, call and spend. Nothing written in a program can widen the contract.

This is a complete program. It divides two numbers and returns zero when the divisor is not positive.

```vl
wf v=1 edition=1.6 name=divide runtime=dag to=2s max_bytes=4096 root=main
trigger kind=manual
graph main input=#request result=#quotient start=guard
  requires cond=(in.value>=0)
  ensures cond=(out<=in.value)
node guard kind=choice uses=[in.divisor] sets=[]
// A divisor of zero or less has no quotient here.
  when cond=(in.divisor<=0) set=[] succeed=0
  else set=[] next=calculate
node calculate kind=succeed uses=[in.divisor,in.value] sets=[]
  never cond=(in.divisor==0)
  succeed out=div_floor(in.value,in.divisor)
```

The division is legal because the only edge into `calculate` carries the fact `in.divisor>0`. If the guard tested `in.divisor<0` instead, the checker would refuse the program with `E_ASSERT` for the `never` line and `E_DIV_ZERO` for the division. The `requires`, `ensures` and `never` lines are [assertions](#assertions). The checker proves each of them, and a program without them does not compile. The types `#request` and `#quotient` come from the host, whose `#request` never has a negative `value`.

## Notation

The syntax is given in Extended Backus-Naur Form, in the notation that the [Go specification](https://go.dev/ref/spec#Notation) uses.

```text
Syntax      = { Production } .
Production  = production_name "=" [ Expression ] "." .
Expression  = Term { "|" Term } .
Term        = Factor { Factor } .
Factor      = production_name | token [ "…" token ] | Group | Option | Repetition .
Group       = "(" Expression ")" .
Option      = "[" Expression "]" .
Repetition  = "{" Expression "}" .
```

`|` separates alternatives, `()` groups, `[]` marks an optional part and `{}` marks a part repeated zero or more times. `a … b` is any one character from `a` through `b`.

Terminals stand between double quotes or back quotes and match byte for byte. **Spaces inside a terminal are part of it.** Nothing is skipped between terminals, so `"  pass"` is two spaces and then four letters. Production names in lower case are tokens. A token takes the longest match.

[Appendix E](#appendix-e-complete-grammar) collects every production. The word **must** states a requirement. A program that breaks one is refused with the named code. Every code is an error. Flow has no warnings.

## Source code representation

Source text is Unicode encoded in UTF-8, with no byte order mark. Text is not normalized. Two strings are equal only when their scalar values are equal.

```ebnf
newline      = "\n" .
unicode_char = /* any Unicode scalar value except U+0000…U+001F and U+007F */ .
lower        = "a" … "z" .
upper        = "A" … "Z" .
digit        = "0" … "9" .
nonzero      = "1" … "9" .
```

1. Every line ends with LF, including the last. CR, tabs and every other control character are forbidden.
2. Blank lines and trailing spaces are forbidden.
3. Indentation is part of the syntax. A clause line starts with exactly two spaces. Every other line starts in the first column.
4. One space separates fields. No other space may appear outside a string literal or a comment.

Each rule leaves one layout for one sequence of tokens, so a reviewer and a checker read the same program. Text that breaks one of them and can still be read is `E_FORMAT`, and [Canonical form](#canonical-form) says how to repair it. Anything else that does not match the grammar is `E_SYNTAX`. Bytes that are not UTF-8 are `E_UTF8`.

### Source limits

A checker tests each limit before it allocates. A host may lower a limit and cannot raise one. Excess is `E_SIZE`. A graph is the unit that a person reads, so it fits on one screen. Work that needs more lines is split into graphs, and an expression that needs more tokens is split into slots.

| Measure | Maximum |
| --- | ---: |
| Source bytes, comments included | 1,048,576 |
| Bytes on one line, including LF | 256 |
| Lines in one graph, comments excluded | 70 |
| Graphs | 256 |
| States across all graphs | 4,096 |
| Levels of graph ownership, counting the root | 16 |
| Type declarations | 256 |
| Constants | 256 |
| Fields in one record | 64 |
| Entries in one `uses`, `sets` or `set` list | 64 |
| Branches, choice arms, retriers or handlers on one state | 64 |
| Nesting depth of a type after expansion | 16 |
| Operators and calls on one path of an expression tree | 32 |
| Nested parentheses | 16 |
| Tokens in one expression | 128 |
| Bytes in one numeric token | 64 |

## Lexical elements

### Comments

A comment is a whole line whose first two bytes are `//`.

1. Comments may appear anywhere after the header, including between the clause lines of one state. The header is always the first line.
2. An indented `//`, a `//` after other text and a block comment are errors.
3. The **canonical source** is the file with every comment line removed, LF included. Parsing, [identity](#program-identity), approval and proof all use the canonical source.
4. Diagnostics count lines in the file as written.
5. The rules about comments apply to the file as written, when `flow check` or `flow build` reads it. A later re-check uses the canonical source, which has none.
6. A comment that contains the word `TODO`, `FIXME`, `HACK` or `XXX` is `E_DEBT`. Unfinished work does not compile.

A comment has no other effect. No tool may treat its words as evidence of what a reviewer approved. Use comments to say why.

### Tokens

```ebnf
name           = lower { lower | digit | "_" } .
type_name      = "#" name .
unsigned       = "0" | nonzero { digit } .
positive       = nonzero { digit } .
signed         = "0" | [ "-" ] positive .
decimal        = unsigned "." digit { digit } .
signed_decimal = [ "-" ] decimal .
seconds        = positive "s" .
span           = positive ( "ms" | "s" ) .
factor         = positive [ "." digit [ digit ] ] .
text           = `"` { text_char | escape } `"` .
text_char      = /* any unicode_char except U+0022 and U+005C */ .
escape         = `\` ( `\` | `"` | "n" | "r" | "t" ) .
error_code     = upper { upper | lower | digit | "_" } | status [ ".." status ] .
status         = ( "1" | "2" | "3" | "4" | "5" ) digit digit .
```

A `name` has at most 64 bytes and does not end in two underscores. A `type_name` is a `#` and a `name`, as a definition is in CUE. An `error_code` has at most 64 bytes.

A `seconds` token is a number of whole seconds. A `span` is a positive number with the unit `ms` or `s`. Whole seconds are written with `s`, so `1000ms` is `E_FORMAT`. A `factor` is a positive decimal with at most two digits after the point.

### Reserved names

| Names | Cannot be used as |
| --- | --- |
| `true`, `false`, `null`, `unit`, `none` | Any declared name |
| `in`, `out`, `v`, `c`, `res`, `err`, `ctx`, `item`, `index`, `carry` | A slot or a bound name |
| `problem` | A type name |

A name has no meaning outside its namespace. A graph, a state, a type, a constant and a slot may share a spelling. Breaking a rule in this section is `E_SYNTAX`.

## Program structure

```ebnf
SourceFile = Header Trigger { TypeDecl } { ConstDecl } Graph { Graph } .
Header     = "wf v=1 edition=1.6 name=" name " runtime=" ( "dag" | "workflow" ) " to=" seconds
             " max_bytes=" positive " root=" name newline .
Graph      = "graph " name " input=" type_name " result=" type_name " start=" name newline
             Requires { Requires } { Ensures } State { State } .
State      = "node " name " kind=" ( Pass | Choice | Wait | Succeed | Fail | Task | Http
           | Parallel | Map | Reduce | Loop | Call | Ask | Event | Observe | ReportFail ) .
Uses       = " uses=" Contracts " sets=" Contracts newline { Assertion } .
Contracts  = "[" [ Contract { "," Contract } ] "]" .
Contract   = name { "." name } [ ":(" Type ")" ] .
```

| Header field | Meaning | Limits |
| --- | --- | --- |
| `v=1` | The source family. Always 1. | |
| `edition` | The edition of this specification the file is written for | Exactly `1.6`. Any other value is `E_PROFILE`. |
| `name` | The program's name | |
| `runtime` | The [runtime profile](#runtime-profiles) it is written for | The one in the host contract, or it is `E_RUNTIME` |
| `to` | The deadline of a run, in seconds from its accepted start | Within the host's limit |
| `max_bytes` | The largest [logical size](#logical-size) of any one value | Within the host's limit |
| `root` | The graph that runs first | |

Declarations appear in the order of the `SourceFile` production. Nothing is imported, included, generated or conditionally compiled.

### Ordering and omission

1. `uses`, `sets`, `set` and `caps` entries, record fields, type declarations and constant declarations must be sorted by strictly increasing ASCII bytes. A duplicate is `E_DUPLICATE`. A wrong order is `E_FORMAT`.
2. Arms, branches, retriers, handlers and list items keep the order the author wrote, and that order has meaning. [Case arms](#case) and [error lists](#matching-errors) are sorted, and a wrong order there is `E_CASE` and `E_FORMAT`.
3. Fields appear in the order of the grammar. Every field of a clause line is mandatory. A missing or unknown field is `E_SYNTAX`.
4. Nothing is left to a default. Where a state does not use retries, a rate limit, a decoder or an encoder, its line says `none`, and a program without a trigger says `kind=manual`.
5. Nothing is unused. A type, a constant, a slot or a `let` name that nothing reads is `E_UNUSED`.

### Graphs

A graph is a unit of control with one input, one result and one start state. Its states form a directed acyclic graph through their `next` edges.

1. Every `next` must name a state in the same graph, or it is `E_TARGET`.
2. A cycle of any length is `E_CYCLE`. Repetition is written with [`loop`](#loop), [`map`](#map) or [`reduce`](#reduce).
3. Every state must be reachable from `start`, or it is `E_ORPHAN`.
4. Every path ends in a success or a failure.
5. `root` names a graph that no state uses. Every other graph is used by exactly one branch, processor or loop. A second use is `E_OWNER` and no use is `E_ORPHAN`. Graphs therefore form a tree, and a graph cannot invoke itself.
6. A state name is unique in its graph and a graph name is unique in its file.

A child graph sees only the value passed to it. That value is its `in`. It cannot read its parent's slots. Its result is the only data that returns.

### Slots

A **slot** is an immutable variable of one graph invocation, read as `v.name`.

1. A state writes slots through `set=[...]` on an exit that ends in `next`. Each slot is written once on any path. Writing a slot that exists is `E_SETS`.
2. Every expression in a state reads the slots as they were when the state was entered. `set=[seen_count=in.count,total_count=v.seen_count+1]` cannot read the new `seen_count`.
3. All assignments of an exit become visible together when the exit commits.
4. Where two edges meet, each must carry the same slot names, and each slot must have compatible types on every edge. The slot's type after the meeting point is the [join](#joining-control-paths) of the incoming types. To bring an `int` and a `string` together, annotate the slot as `int|string` on both. A mismatch is `E_JOIN`. A missing slot never becomes `null`.

### Declared reads and writes

`uses` lists exactly what a state reads and `sets` lists exactly what it writes.

| Read in the state | Entry in `uses` |
| --- | --- |
| `in` as a whole | `in` |
| `in.user.name` | `in.user.name` |
| `in.rows[0].id` | `in.rows` |
| `v.user.name` | `user` |
| `c.limit_cents`, `res`, `err`, `ctx`, `item`, `index`, `carry` or a bound name | No entry |

An `in` path is the longest run of `.name` selections directly after `in`. Each distinct path is listed once. A missing or surplus entry is `E_USES`.

`sets` lists the slots that every `next` exit of the state writes. Each such exit must write all of them. An exit that ends in `succeed` or `fail` writes none. A mismatch is `E_SETS`.

An entry may carry a [type](#types) in parentheses. In `uses` it is a claim that every value arriving there is in that type. In `sets` it is a claim that every value written is. Both are obligations to be proved. Neither is an assumption, and neither converts a value.

### Names and units

1. A declared name has at least two characters. One letter is allowed only for a name bound inside an expression. A shorter name is `E_NAME`.
2. A numeric name ends in its unit, as `latency_seconds` and `total_cents` do. `min` or `max` may follow, as in `latency_seconds_max`, so that related names sort together. The rule covers every slot, constant, record field and dictionary field of kind `int` or `float` that the source declares or writes. A missing unit is `E_UNIT`.
3. The units are the words in this table and those that the host contract adds. Names from a host type and names fixed by a built-in are exempt. An outside name that does not fit is given a [wire name](#records), as in `price_cents@"price":#cents`.

| Measure | Words |
| --- | --- |
| Count and place | `count`, `index`, `number`, `id`, `rank`, `version`, `seed` |
| Size | `bytes`, `chars`, `items`, `pages` |
| Time | `seconds`, `millis`, `minutes`, `hours`, `days`, `year`, `month`, `day`, `hour`, `minute`, `second`, `weekday` |
| Money | `cents` |
| Scale | `percent`, `ratio`, `points` |
| Network | `port`, `status` |

4. A numeric expression has the unit word that its name ends in, before any `min` or `max`, or else no unit. Literals, exempt names and results of functions not listed have none. Names from a host type and names fixed by a built-in keep their exemption: they need no suffix and have no unit. `+`, `-`, `%`, comparisons, conditional and case arms, `min`, `max` and `clamp` need one unit, or none on one side, and keep it. `*`, `/` and integer division by a value with no unit keep its unit. Two units give none. `abs`, `sum`, `min_of`, `max_of`, `average` and rounding keep the unit. Storing in a name needs the same unit or none. Otherwise the program is `E_UNIT`. To drop a unit, use the built-in `bare(x:N)`, which gives the same number with no unit; its result equals `x`.

An index, a count and a size are different things. Rule 4 refuses a mixture of their units, and the [range proofs](#verification-conditions) catch the error that remains.

### Assertions

An assertion states what must be true at a point. The checker proves it for every input, and the runtime tests it again on every run.

```ebnf
Requires  = "  requires cond=(" Expr ")" newline .
Ensures   = "  ensures cond=(" Expr ")" newline .
Assertion = ( "  assert" | "  never" ) " cond=(" Expr ")" newline .
Expect    = "  expect cond=(" Expr ")" newline .
```

| Line | Where | Reads | Meaning |
| --- | --- | --- | --- |
| `requires` | After a `graph` line | `in`, `c` | True of every input to the graph |
| `ensures` | After `requires` | `in`, `out`, `c` | True of every result, which is `out` |
| `assert` | After a `node` line | As an expression of that state | True whenever the state is entered |
| `never` | After a `node` line | As an expression of that state | False whenever the state is entered |
| `expect` | Before `ok` in `task`, `http`, `call`, `ask` and `event` | Also `res` | True of a result that the program accepts |

1. **`requires`.** Every state that runs the graph must prove it for the value it passes. Inside the graph it is a premise. At the root, the host's input type and [conditions](#conditions-on-the-program) must imply it, or the contract must permit the program to refuse input.
2. **`ensures`.** Every exit that succeeds must prove it. The state that ran the graph may use it as a premise about the result.
3. **`assert` and `never`.** These are proved from the facts on the paths into the state. Once proved, they are premises for what follows in the state.
4. **`expect`.** Nothing about an outside answer can be proved, so this is a test. The runtime makes it when a successful result arrives, after the result has been checked against its type. If it is false, the operation ends in the ordinary error `Unexpected`, which goes to the handlers and never to a retry. If it is true, it is a premise on the `ok` line.
5. An assertion of the first four kinds that cannot be proved is `E_ASSERT`. If one is false while the program runs, the engine or the machine is broken, and the run ends with the [hard fault](#hard-faults) `AssertFailed`.

**Density.** These counts are the least that compiles. A host may ask for more. Too few is `E_DENSITY`. A type is **unrestricted** if it equals its [kind form](#typing), as `unit`, `bool` and a record of those do. Nothing that can be false is true of all its values, so nothing is asked about it.

1. Every graph has at least one `requires`, unless its input type is unrestricted. It has at least one `ensures`, unless its result type is unrestricted.
2. Every graph has at least one `never` in one of its states. Both the space that is expected and the space that is not are asserted.
3. A graph with `n` states has at least `n/2` assertions of all kinds, rounded up, and never fewer than two.
4. A graph whose input type is unrestricted is exempt from rule 2. For rule 3, its `n` counts only the states whose `uses` is not empty, `n/2` is rounded down and there is no least number.
5. An `ok` line that reads `res` needs an `expect` that reads `res`, in the five kinds of state that accept one.

**What counts.** Only the program's own lines count, and only these: a `requires` that reads `in`, an `ensures` that reads `out`, an `expect` that reads `res`, and an `assert` or `never` that reads `in` or a slot. Lines of one graph that make the same claim count once. Two claims are the same if they are equal in this form: `never` is written as the `assert` of its negation, `a>b` as `b<a`, `a>=b` as `b<=a`, and the operands of `==`, `!=`, `&&`, `||`, `+` and `*` are in ASCII order. An assertion that the declared types alone imply is **redundant**. It counts for density, and the evidence and output of `flow check` and `flow build` give each graph's number of redundant and other assertions, which are not findings and do not change the exit code.

**Substance.** An assertion that cannot be false says nothing. The checker asks for values of the [kind forms](#typing) of everything it reads that would make it false. If there are none, as for `true`, `in.n_count==in.n_count` or `len(in.rows)>=0`, it is `E_VACUOUS`. Repeating a bound that the type already gives is allowed, because the runtime's second test has a use.

**One claim on each line.** `&&` at the top of an assertion and `||` at the top of a `never` are `E_SPLIT`. So is a conditional with a `bool` result at the top of either, since it can spell both. The top of `let(x,a,b)` is the top of `b`. Write two lines, so that a refusal names the part that failed. Write an implication as `!a||b`.

```vl state
node charge kind=pass uses=[in.limit_cents,total_cents] sets=[left_cents:(int&>=0&<=1000000)]
  assert cond=(v.total_cents<=in.limit_cents)
  never cond=(v.total_cents==0)
  pass set=[left_cents=in.limit_cents-v.total_cents] next=send
```

### Routes

An exit from a state is a route.

```ebnf
Route   = " set=[" [ Binding { "," Binding } ] "]" Exit .
Binding = name "=" Expr .
Exit    = " next=" name | " succeed=" Expr | " fail=" Expr " cause=" Expr .
```

| Exit | Effect |
| --- | --- |
| `next=N` | Commits the assignments and enters state `N` |
| `succeed=E` | Ends the graph with result `E`. The `set` list must be empty. |
| `fail=E cause=F` | Ends the graph with a declared failure, as [`fail`](#fail) does. The `set` list must be empty. |

### Triggers

One line says what starts a run.

```ebnf
Trigger = "trigger kind=manual" newline
        | "trigger kind=schedule cron=" text newline
        | "trigger kind=event type=" text newline
        | "trigger kind=webhook" newline .
```

| Line | What starts a run |
| --- | --- |
| `kind=manual` | Nothing automatic. An authorized caller starts each run. |
| `kind=schedule cron="0 * * * *"` | Each UTC minute that matches the schedule |
| `kind=event type="github.pull_request"` | Each accepted event whose type is exactly this text, of 1–256 bytes |
| `kind=webhook` | Each accepted request at an endpoint the host assigns |

1. The line is a request. The host contract must carry the same trigger with the same text, or the program is refused with `E_TRIGGER`.
2. An adapter outside the run receives the tick, event or request and builds the root input under the host's trigger contract. The input is validated like any other. If it is invalid, no run starts.
3. Each occurrence has a stable identity. The host starts at most one run for each. For a schedule the identity is the scheduled minute.
4. Occurrences are independent and their runs may overlap. A minute that passes while the adapter is down is skipped.
5. An expression cannot read the trigger. An authorized caller may start any admitted program directly, whatever its trigger.

A `cron` text has five fields separated by one space, for minute (0–59), hour (0–23), day of month (1–31), month (1–12) and day of week (0–6, Sunday is 0). A field is a comma-separated list of parts. A part is `*`, a number or an ascending range such as `9-17`. A `*` or a range may end in a step such as `/15`, counted from the start of the range. If neither day field is exactly `*`, a day matches when either does. Otherwise both must. A malformed schedule, or one that can never match, is `E_TRIGGER`.

## Canonical form

A sequence of tokens has one layout. `flow fmt` computes it, and the checker refuses every other with `E_FORMAT`. A source is canonical when formatting it gives the same bytes.

The formatter reads a **loose** text. In it, spaces, tabs and blank lines may appear between tokens, sorted parts may be in any order and redundant parentheses are allowed. Every other rule of the grammar holds. The formatter then applies these steps in order.

1. **Layout.** It writes the spacing, indentation and line ends of the [grammar](#appendix-e-complete-grammar).
2. **Sorting.** It sorts the parts that [Ordering and omission](#ordering-and-omission) calls sorted.
3. **Graphs.** The root graph is first. Every other graph follows the graph that uses it, in order of use, with the graphs below it before the next one.
4. **States.** The start state is first. Each later place goes to a state all of whose incoming edges come from states already placed. Among several, the one that became ready first goes first. States that one state makes ready are taken in the order of its exits. Every edge therefore points down the page.
5. **Types.** In a meet the order is the kind or name, then `==`, `>=`, `>`, `<=`, `<` and `!=` bounds, then `len` bounds in the same order, then patterns. Equal operators and the alternatives of a join are sorted by ASCII bytes, without regard to `*`.
6. **Parentheses.** Inside an expression or a type it keeps only those that change the parse.
7. **Conditions.** `!` is not applied to a comparison, to another `!`, to `&&` or to `||`. `!(a<b)` becomes `a>=b`, and `!(a||b)` becomes `!a&&!b`. Nothing is compared with `true` or `false`.
8. **Numbers.** A decimal has no trailing zero except directly after the point, so `1.50` becomes `1.5`. A span that is a whole number of seconds is written with `s`, so `1000ms` becomes `1s`.
9. **Comments.** A comment is `//`, one space and a sentence that begins with a capital letter or a digit and ends with `.`, `:` or `?`, in at most 100 bytes. The formatter changes its spacing only, and a comment moves with the line below it.

The formatter never changes a name, adds or removes a line that is not blank, or alters what a program means. Formatting twice gives the result of formatting once. It has no options.

Names, arms, branches, handlers and the order of operands remain the author's. They carry meaning, so different choices are different programs.

## Types

A type is a set of values, and a value is a type with one member. Types form a lattice, as in [CUE](https://github.com/cue-lang/cue/blob/master/doc/ref/spec.md). Flow takes CUE's operators and spelling wherever a type can stay finite and decidable. [Appendix G](#appendix-g-cue-parity) compares the two feature by feature.

A type constrains one value. An [assertion](#assertions) relates several. There is no other schema or validation language.

```ebnf
TypeDecl    = type_name ":" Type newline .
Type        = Alternative { "|" Alternative } .
Alternative = [ "*" ] Meet .
Meet        = TypeTerm { "&" TypeTerm } .
TypeTerm    = "_|_" | "_" | Kind | SizedInt | LiteralType | Bound | LengthBound | TextPattern
            | RecordType | ListType | DictType | TupleType | OptionType | ResultType
            | VariantType | type_name | "(" Type ")" .
Kind        = "bool" | "int" | "float" | "string" | "bytes" | "instant" | "null" | "unit" .
SizedInt    = "int8" | "int16" | "int32" | "int64" | "uint8" | "uint16" | "uint32" | "rune" .
LiteralType = signed_decimal | signed | text | "true" | "false" .
Bound       = RelOp ( signed_decimal | signed | text | name ) .
LengthBound = "len" RelOp unsigned .
TextPattern = ( "=~" | "!~" ) text .
RecordType  = "{" [ "..." | Member { "," Member } [ ",..." ] ] "}" .
Member      = type_name "..." | FieldType .
FieldType   = name [ "?" | "!" ] [ "@" text ] ":" Type .
ListType    = "[..." Type "]" .
DictType    = "{[" Type "]:" Type "}" .
TupleType   = "[" Type { "," Type } "]" .
OptionType  = "option(" Type ")" .
ResultType  = "result(" Type "," Type ")" .
VariantType = "variant(" name ":" Type { "," name ":" Type } ")" .
RelOp       = "==" | "!=" | "<=" | ">=" | "<" | ">" .
```

`&` binds more tightly than `|`.

```vl types
#money:{cents:int&>=0&<=1000000}
#order:{id:string&len<=40&=~"[A-Z0-9\\-]+",lines:[...#order_line]&len>=1&len<=100,note?:string&len<=500}
#order_line:{#money...,sku:string&len<=32}
#port:*8080|int&>=1&<=65535
#radius:int&>0&<=1000
#scores:{[string&=~"[a-z]{1,20}"]:int&>=0&<=100}&len<=50
#shape:variant(circle:#radius,square:#radius)
#window:{hi_seconds:int32&>=lo_seconds,lo_seconds:int32&>=0}
```

A `#order` has an `id` of capital letters, digits and hyphens, 1–100 lines and perhaps a note. An `#order_line` has the fields of `#money` and a `sku`. A `#port` is 8080 unless the data says otherwise. `#scores` maps up to 50 names to numbers. A `#window` never ends before it starts.

### Kinds and their values

| Kind | Values |
| --- | --- |
| `bool` | `true` and `false` |
| `int` | Signed 64-bit integers, −2⁶³ through 2⁶³−1 |
| `float` | Finite IEEE 754 binary64 numbers. Negative zero is stored as zero. |
| `string` | Unicode text |
| `bytes` | Binary data |
| `instant` | Whole UTC seconds from `0001-01-01T00:00:00Z` through `9999-12-31T23:59:59Z`. No leap seconds. |
| `null` | The JSON value `null` |
| `unit` | The single value `unit`, used where there is nothing to say |
| record | Named fields |
| `[...T]` | A finite sequence of `T` |
| `{[K]:T}` | A finite map from `string` keys in `K` to `T`, held in increasing key order |
| `[T,...]` | Values at 1–64 fixed positions |
| `option(T)` | `none()` or `some(x)` with `x` in `T` |
| `result(T,E)` | `ok(x)` with `x` in `T`, or `error(y)` with `y` in `E` |
| `variant(a:T,...)` | One of 1–64 named alternatives with its payload |

The sized integers are names for bounded `int` types, as in CUE. `int8`, `int16`, `int32` and `int64` are signed. `uint8`, `uint16` and `uint32` are not. `rune` is `int&>=0&<=1114111`.

Every value, slot, field, argument and result has a type that is known before the program runs. There is no `any` and no untyped value, and no cast. Kinds are disjoint. An `int` is never a `float`, `null` is not `none()`, and a missing field is neither. No conversion is implicit.

### The value lattice

Types are ordered by inclusion. `A ⊑ B` holds when every value of `A` is a value of `B`.

| Element | Written | Meaning |
| --- | --- | --- |
| Top | `_` | Every value |
| Bottom | `_\|_` | No value |
| Meet, or unification | `A&B` | The values in both. The greatest lower bound. |
| Join, or disjunction | `A\|B` | The values in either. The least upper bound. |
| Literal | `3`, `"us"`, `true` | The one value |

Meet and join are commutative, associative and idempotent, and each distributes over the other. `_` is the identity of meet and `_|_` is the identity of join. The order in which constraints are written or combined never changes the result.

One use of `&` is not an intersection of values. A dictionary type met with a record type [constrains the record's fields](#meet-rules), although a dictionary and a record are values of different kinds. Before anything else is computed, joins are moved outward and every dictionary type in a meet with a record is applied to that record and removed. This step is commutative and associative. The laws above, and absorption (`A|(A&B)` is `A`), then hold of what is left.

Types are compared by their values. `{a!:T}`, `{a:T}` with a default and `{a:T}` contain the same values. They differ only in what [decoding](#defaults) does when `a` is absent.

A declared type, a slot, a graph input or a graph result must not be bottom. A program that makes one is refused with `E_BOTTOM`. An optional field whose type is bottom is a field that must be absent. A list whose element type is bottom is the empty list, if its length allows zero.

### Meet rules

| Operands | Meet |
| --- | --- |
| Two numeric or instant bounds of one kind | The intersection, which may be a union of intervals when `!=` is used |
| Two length bounds | The intersection of the length intervals |
| Two text patterns | The texts that match both |
| Literal and any type | The literal if it is a member, otherwise bottom |
| Two lists | The meet of the element types and of the lengths |
| Two dictionaries | The meet of the key types, of the value types and of the lengths |
| A record and a dictionary type `{[K]:T}` | The record with `T` met into every field. Bottom if the name of a required field is not in `K`. An optional field whose name is not in `K` is dropped. A length bound counts the fields that are present, and must hold for every choice of optional fields. This is CUE's pattern constraint on a closed struct. |
| Two tuples of one length | The meet position by position |
| Two options, or two results | The meet of the payloads. An impossible payload removes that alternative. |
| Two variants | The common alternatives, with their payloads met |
| Two [records](#records) | Field by field, as that section defines |
| Different kinds | Bottom |

A bound applies to the kind it is met with. `int&>=0` is an integer bound and `instant&>="2027-01-01T00:00:00Z"` a time bound. A bound, length bound or pattern on a kind it cannot apply to is `E_TYPE`. A length bound applies to `string` and `bytes` (bytes), `list` (items) and `dict` (entries). `<`, `<=`, `>` and `>=` on a `string` use the order of Unicode scalar values, so the texts that satisfy one form a regular language.

### Records

A record type is **closed** unless it ends in `...`. A closed record has exactly the fields it names. An open record may have others.

| Meet of | Result |
| --- | --- |
| Closed and closed | Closed, with each common field met. A required field that the other side lacks gives bottom. An optional one is dropped. |
| Closed and open | Closed. Common fields are met. A required field of the open side that the closed side lacks gives bottom. An optional one is dropped. |
| Open and open | Open, with the union of the fields |

An open type and `_` are constraints and never the type of a value. Every input, result and slot must have a closed type once the host's type is met. Otherwise it is `E_TYPE`. An unknown field in data is therefore an error, and is never ignored unless the grant says `drop` for that data ([Decoding JSON](#decoding-json)).

**Optional and required fields.** A record value holds a value for each field that is present. `name?:T` is a field that may be absent. Reading it gives an `option(T)`, which is `some(x)` if the field is present and `none()` if not. Writing `some(x)` makes it present and `none()` makes it absent. `name!:T` is a field that the data itself must supply, so a [default](#defaults) never fills it. A plain `name:T` must have a value, from the data or from a default.

These hold as constraints on data, which is the sense in which CUE orders them.

```text
{a!:T} ⊑ {a:T} ⊑ {a?:T}
{a?:T}&{a:U} = {a:T&U}        {a!:T}&{a?:U} = {a!:T&U}        {a!:T}&{a:U} = {a!:T&U}
```

**Embedding.** `{#money...,sku:string&len<=32}` has every field of `#money` and the field `sku`. As in CUE, `...` after a name takes the fields and not the closedness. An embedded type must be a record. A field that appears twice is met. Embeddings come before fields and are sorted.

**Wire names.** `user_id@"userId":int` is a field called `user_id` in expressions and `userId` in JSON. Without `@` the two are the same. Two fields with one wire name are `E_DUPLICATE`, and records with different wire names for a field have a bottom meet.

**References to siblings.** A name in a bound, such as `>=lo_seconds`, is a field of the innermost record that encloses it. The name is resolved where the bound is written, and again in a record that embeds it. A type whose bound names a field that no enclosing record has is `E_UNKNOWN`. Neither field may be optional, and both must be `int` or both `instant`. Two fields may bound each other. Nothing is computed from a sibling, so this is a constraint and not a cycle. In `#window` above, `hi_seconds` is at least `lo_seconds` in every value.

### Patterns

A pattern describes a regular language. It always matches the whole text.

```ebnf
pattern     = branch { "|" branch } .
branch      = { piece } .
piece       = unit_match [ "*" | "+" | "?" | "{" unsigned [ "," [ unsigned ] ] "}" ] .
unit_match  = "." | class | "(" pattern ")" | pattern_esc | pattern_char .
class       = "[" [ "^" ] class_item { class_item } "]" .
class_item  = class_char [ "-" class_char ] | pattern_esc .
pattern_esc = `\` ( "d" | "w" | "s" | `\` | "." | "*" | "+" | "?" | "(" | ")" | "[" | "]"
            | "{" | "}" | "|" | "^" | "-" ) .
pattern_char = /* any unicode_char except . * + ? ( ) [ ] { } | \ */ .
class_char   = /* any unicode_char except ] \ ^ - */ .
```

`.` is any one Unicode scalar value, LF included. A class is any one of its items, or with `^` any one scalar that is not among them. `a-z` is every scalar from `a` to `z`, and a range that descends is `E_PATTERN`. `\d` is an ASCII digit, `\w` an ASCII letter, digit or underscore, and `\s` a space, tab, LF or CR. `{m}` is exactly `m` repetitions, `{m,}` at least `m` and `{m,n}` from `m` to `n`, with `m <= n`. Repetition counts are at most 1,000. Text that does not match `pattern` is `E_PATTERN`. Inside a Flow text literal a backslash is written `\\`.

Unlike in CUE, `^` and `$` are never needed, because a match is always of the whole text. There are no anchors, back references, look-around, capture groups or flags. Because every pattern denotes a regular language, emptiness, intersection and inclusion are decidable, and a checker decides them by automaton construction. Two limits keep that work small. A pattern has at most 4,096 positions, which are its single-character parts after every counted repetition is written out. Its subset construction reaches at most 4,096 states, before any minimization. More is `E_PATTERN`. A meet or union of patterns that passes the second limit is `E_UNPROVED`.

### Defaults

`*` marks one alternative of a join as the default. `*8080|int&>=1&<=65535` is a port that is 8080 when data does not give one.

1. A marked type is a pair `⟨V,D⟩`, where `V` is the type and `D ⊑ V` its default part. A type with no mark is `⟨V⟩` and has no default part, which is not the same as the empty one, `⟨V,_|_⟩`.
2. `⟨V,D⟩&⟨W,E⟩ = ⟨V&W,D&E⟩` and `⟨V,D⟩&⟨W⟩ = ⟨V&W,D&W⟩`. `⟨V,D⟩|⟨W,E⟩ = ⟨V|W,D|E⟩` and `⟨V,D⟩|⟨W⟩ = ⟨V|W,D⟩`. `*⟨V⟩` is `⟨V,V⟩` and `*⟨V,D⟩` is `⟨V,D⟩`. In a join where some alternative has a `*`, one without a `*` first loses any default of its own. These are CUE's rules U0–U2, D0–D2 and M0–M3.
3. A default applies only if `D` is exactly one value after every meet, the host's included. A marked type whose `D` is empty or has several values is refused with `E_DEFAULT`.
4. Defaults act in one place, the type of a required field. Anywhere else, as in the items of a list or an optional field, the type `⟨V,D⟩` means `V`, and a `*` written there directly is `E_DEFAULT`. When JSON or adapter data is [decoded](#decoding-json) into a record and a required field is absent, its default is used.
5. Defaults never act on a program. A record expression must write every field, and a `none()` for an optional one. A `null`, an empty text or a value of the wrong type is never replaced.

A default can only choose a value that the host already allows, so it cannot grant anything.

### Type declarations

`#name:T` names a type. A name may be used before its declaration. A reference that reaches itself through any path is `E_CYCLE`, so every type expands to a finite tree. An undeclared name is `E_UNKNOWN`.

One type is predeclared. It describes an [error](#error-values).

```vl types
#problem:{cause:string&len<=256,class:string&len<=64,code:string&len<=64,origin:string&len<=64}
```

### Host types and effective types

A host contract names types of its own. Where a name is declared by the host and by the source, the two are met. The host contract takes the place of an import.

```text
effective(T) = host(T) ⊓ source(T)
```

1. A name declared on one side only has that side's type. The root graph's `input` and `result` names must be declared by the host.
2. A source bound, length bound or literal that admits a value the host excludes is `E_WIDEN`. If the host allows 1–60, then `int&>=5&<=15` is accepted and `int&>=5&<=90` is refused. Flow never clips a request to fit.
3. An unstated bound adds no restriction and is not a widening.
4. A source field that a closed host record does not have is `E_WIDEN`. To restrict some fields and leave the rest, write an open record: `#request:{divisor:int&>=1,...}`.
5. A run's input is validated against the effective type. A program may not refuse an input that the host allows. If the root's effective input type is smaller than the host's, or a root `requires` excludes some of it, the program is refused with `E_NARROW`, unless the contract [permits it](#conditions-on-the-program).

The effective type is never larger than the host's type. That is a property of meet, not a check that could be forgotten.

### Explicit bounds

Everything has a limit, and the limit is written down.

1. Every `string`, `bytes`, list and dictionary in a declared type or an annotation has a finite greatest length. It comes from a `len` bound, or from a pattern or literals that allow only finitely many texts.
2. Every `int` and `float` has a finite least and greatest value. A sized integer and a literal have both. `instant` has the range of its kind.
3. The rule applies to the effective type, so the host's bound counts. A type that still lacks a bound is `E_UNBOUNDED`. `max_bytes` is a ceiling and not a substitute.

A plain `int`, such as the result of `len`, may appear inside an expression. It needs a bound when it is stored in a declared place.

### Deciding inclusion

`A ⊑ B` is decided, not approximated. Both types expand to finite trees. Joins are moved outward until each side is a union of join-free types, with at most 256 alternatives. The checker then asks whether a value of `A` exists outside every alternative of `B`. Each numeric, length and sibling bound becomes a linear constraint on integers. A list or dictionary needs one arbitrary element for each alternative of `B`, because one bad element is enough to leave a type. Text patterns and orders are decided by automata and floating-point bounds by interval comparison. A length bound on a text is compared with the set of byte lengths that the automaton accepts, and one on a dictionary also with the number of texts in `K` if that is finite, since keys differ. What remains is a [verification condition](#verification-conditions) in linear integer arithmetic. More than 256 alternatives is `E_UNPROVED`. A type is bottom when it is included in `_|_`, which is decided in the same way.

### Joining control paths

Where control paths meet, a slot's type is the join of its incoming types. The types must be [compatible](#typing), or `E_JOIN` results. [Merging facts](#merging-facts) says what stays known about the value.

A declared type may be a join of several kinds, such as `int|string` or `string|null`. A value of such a type supports `==`, `!=`, [`kind`](#general) and [`as`](#general) and nothing else. Use `as` to recover one kind.

### Logical size

`max_bytes` and every byte limit count logical bytes.

| Value | Logical bytes |
| --- | --- |
| `bool`, `null`, `unit` | 1 |
| `int`, `float`, `instant` | 8 |
| `string`, `bytes` | 4 plus the content bytes |
| record, tuple | The sum of the members |
| `list` | 4 plus the sum of the items |
| `dict` | 4 plus the sum of the keys and values |
| `option`, `result`, `variant` | 2 plus the payload, if any |

### Decoding JSON

Decoding turns JSON text into a value of a declared type. It happens for a run's input, for adapter data and in [`parse_json`](#encoding-hashing-and-json).

| Type | JSON |
| --- | --- |
| `bool`, `null` | The same JSON value |
| `int` | A number with no fraction and no exponent, in range |
| `float` | Any number, rounded to nearest with ties to even. An overflow is invalid. |
| `string` | A string. Unpaired surrogates are invalid. |
| `bytes` | A string of canonical padded Base64 |
| `instant` | A string `YYYY-MM-DDTHH:MM:SSZ` |
| `unit` | `null` |
| record, `dict` | An object. A repeated key is invalid. |
| `list`, `tuple` | An array |
| `option(T)` | `null` for `none()`, otherwise `T`. For an optional field, absence is `none()` and a `null` must be allowed by `T`. |
| `result`, `variant` | An object with exactly one key, the alternative's name |

For a join of kinds the JSON value's own kind selects the alternative. If two alternatives accept one JSON value with different meanings, such as `string|instant`, decoding into the type is `E_TYPE`. Data that does not fit is rejected whole. It is never repaired, truncated or partly accepted, except that a grant of `drop` removes undeclared members first. `option(T)` where `T` itself accepts `null` is ambiguous in the same way and is refused with `E_TYPE` where it would be decoded or encoded.

For data from a service, source, event or person, the grant says `drop` or `refuse`, and must say one. With `drop`, undeclared members are removed before decoding, and their number and first 16 names are recorded. With `refuse`, they are rejected. Missing or wrong members are refused under either grant. Run input and `parse_json` always refuse undeclared members.

### Encoding JSON

Encoding is the inverse of decoding and gives one text for one value. [`to_json`](#encoding-hashing-and-json), the adapters and the writers use it.

1. There is no space outside strings. Keys are wire names, in ASCII order. An absent optional field is left out.
2. In a string, `"` and `\` are escaped with a backslash, and LF, CR and tab are written `\n`, `\r` and `\t`. Every other character below U+0020 is `\u` and four lower-case hexadecimal digits. Nothing else is escaped.
3. An `int` is its shortest decimal spelling. A `float` is the spelling of [`float_text`](#numbers).
4. The longest form of a type is computed from its bounds. A text of `p` bytes has at most `6p+2`.

## Constants

```ebnf
ConstDecl = "const " name "=" Expr newline .
```

A constant is a pure expression over literals and other constants, written before or after it. A constant that needs its own value is `E_CYCLE`. The checker evaluates it, and the cost counts toward the [checker fuel](#determinism). Every proof that its operations need is made on the values themselves. Its type is the one that [Typing](#typing) infers for the value written out as literals, so `["apac","emea"]` has type `[..."apac"|"emea"]&len==2`. Read it as `c.name`. An undefined constant is `E_UNKNOWN`.

## Expressions

The data language of Flow is called **Flow expressions**. It computes a value from values and does nothing else.

1. **Pure.** An expression cannot perform I/O, read a clock, draw randomness, change a value or call a host function.
2. **Total.** Evaluating an expression of an admitted program always yields a value of its type. Every operation that is undefined for some operands needs a [proof](#verification-conditions) that those operands cannot occur, or returns an `option` or a `result`.
3. **Deterministic.** The same operands give the same bytes on every machine.
4. **Bounded.** There is no recursion and no unbounded iteration. Every list has a maximum length, so every expression has a maximum cost that is known before the run.
5. **Closed.** There are no user-defined functions, function values, modules or dynamic evaluation. Repeated work belongs in a [graph](#graphs).

Time, identifiers and randomness enter a program only through [`observe`](#observe), which records them.

### Grammar of expressions

```ebnf
Expr        = OrExpr [ "?" Expr ":" Expr ] .
OrExpr      = AndExpr { "||" AndExpr } .
AndExpr     = CompareExpr { "&&" CompareExpr } .
CompareExpr = SumExpr [ RelOp SumExpr ] .
SumExpr     = ProductExpr { ( "+" | "-" ) ProductExpr } .
ProductExpr = UnaryExpr { ( "*" | "/" | "%" ) UnaryExpr } .
UnaryExpr   = ( "!" | "-" ) UnaryExpr | PostfixExpr .
PostfixExpr = Primary { Selector | Index | Macro } .
Selector    = "." name .
Index       = "[" Expr "]" .
Macro       = "." macro_name "(" name "," Expr ")" .
macro_name  = "all" | "count" | "distinct_by" | "exists" | "exists_one" | "filter" | "flat_map"
            | "group_by" | "map" | "max_by" | "min_by" | "sort_by" | "sort_desc_by" .
Primary     = Literal | Let | Fold | Case | Invocation | TypeArg | RecordExpr | ListExpr
            | "(" Expr ")" | name .
Literal     = decimal | unsigned | text | "true" | "false" | "null" | "unit" .
Let         = "let(" name "," Expr "," Expr ")" .
Fold        = ( "fold(" | "foldl(" ) Expr "," Expr "," name "," name "," Expr ")" .
Case        = "case(" Expr "," Arm { "," Arm } ")" .
Arm         = CasePattern ":" Expr .
CasePattern = text | name [ "(" name ")" ] .
Invocation       = name "(" [ Expr { "," Expr } ] ")" .
TypeArg     = type_name .
RecordExpr  = "{" [ Binding { "," Binding } ] "}" .
ListExpr    = "[" [ Expr { "," Expr } ] "]" .
```

From strongest to weakest, precedence is postfix, unary, product, sum, one comparison, `&&`, `||` and the conditional. Binary operators associate to the left and the conditional to the right. Comparisons do not chain.

`.` and a `macro_name` directly followed by `(` is a macro. Without the `(` it is a field of that name. A `name` directly followed by `(` is a [built-in function](#built-in-functions). An unknown one is `E_UNKNOWN`. `let`, `fold`, `foldl` and `case` are syntax and not functions. A `TypeArg` may appear only where a built-in's signature has one.

### Names in scope

| Name | Meaning | Where |
| --- | --- | --- |
| `in` | The input of this graph | Everywhere in a state, and in `requires` and `ensures` |
| `v.name` | A slot | Everywhere in a state. `v` alone is invalid. |
| `c.name` | A constant | Everywhere. `c` alone is invalid. |
| `out` | The result of this graph | In `ensures` |
| `res` | The successful result of the state's operation | On the `ok` line |
| `err` | The [error](#error-values) being handled | In a state that only handlers lead to |
| `item`, `index` | The current item and its zero-based position | In the selector of [`map`](#map) and [`reduce`](#reduce) |
| `carry` | The value carried between rounds | In the `until` of [`loop`](#loop) and the selector of `reduce` |
| `ctx` | [Context values](#context-values) | Everywhere in a state |
| Any other name | A name bound by a macro, `let`, a fold or a case arm | In the body it introduces |

1. A bound name must not repeat a name already in scope, or it is `E_SHADOW`. Separate bodies may reuse a name.
2. Reading a name that is not in scope is `E_SCOPE`.
3. The list, the seed and the bound value are outside the scope of the names they feed.

```vl expr
in.groups.map(group,group.rows.filter(row,row.score>=group.limit))
let(net,in.gross-in.tax,net>0?net:0)
```

### Typing

The checker gives every expression one **static type**. The type decides which operators and functions apply, and a mistake is `E_TYPE`. Beside the type the checker carries [facts](#facts-about-results), such as the range of an integer, and the facts decide the proofs.

**Kind forms.** The kind form `U(T)` of a type is `T` with every literal, bound, length bound and pattern replaced by its kind, every `!` and default dropped and equal alternatives merged. `U(int&>=0&<=9)` is `int`, `U("a"|"b")` is `string` and `U({xs:[...int8]&len<=9})` is `{xs:[...int]}`.

- `S` **fits** `T` when `U(S) ⊑ U(T)`. An `int` fits `int|string`, and `{a:int}` fits `{a?:int}`.
- `S` and `T` are **compatible** when one fits the other. Their join is `S|T`.

**Expected types.** Some places say what type they want: an annotated slot, a graph's input or result, a field of an operation that the contract types, and the second argument of `check`. An expression `e` is checked against an expected type `T` as follows.

1. A record expression must have exactly the fields of `T`, and each member is checked against its field. Against an optional field `a?:F` the member is checked against `option(F)`. A missing field is `E_TYPE` and an unknown one `E_UNKNOWN`.
2. The items of a list expression are checked against the item type of `T`. The payload of `some`, `ok`, `error` and `variant` is checked against the payload type.
3. A conditional, a `case` and a `let` pass `T` on to their branches, arms and body. A `map` macro whose expected type is `[...F]` checks its body against `F`.
4. If `T` is a join, rules 1–3 use the one alternative whose kind, and for a record whose field names, agree with `e`. With none or several, rule 5 applies.
5. Any other expression has its type inferred. The inferred type must fit `T`, and the [type goal](#verification-conditions) proves that the value is in `T`.

**Inference.** Without an expected type, the type comes from the parts.

| Expression | Static type |
| --- | --- |
| A literal | Its literal type. `null` and `unit` are kinds. |
| `in`, `out`, `res`, `err`, `item`, `carry`, `c.x`, `ctx.x` | The type declared for it |
| `index` | `int`, from 0 to one less than `max_items` |
| `v.x` | The annotation where the slot was written, or else the inferred type of what was written |
| A bound name | The type of the item, payload or value it is bound to |
| Arithmetic | `int` or `float`. Both operands must be of that kind. |
| A comparison, `!`, `&&`, `\|\|` | `bool`. The operands of `==` and `!=` must be compatible. |
| `r.name` | The field's type `F`, or `option(F)` if it is optional. If `r` is a join of records, every alternative must have the field, and the types must be compatible. |
| `xs[i]`, `t[0]` | The item type, or the type at that position |
| `{a=e,...}` | A closed record with the inferred types, no field optional |
| `[e1,...,en]` with `n >= 1` | `[...T]&len==n`, where `T` is the join of the item types, which must be compatible |
| `p?a:b`, `case(...)` | The join of the branches, which must be compatible. If some branch has no type without context, it is checked against the join of the others. |
| `let(x,a,b)` | The type of `b` |
| A built-in, macro or fold | As its table says. A type variable that several operands share is the join of their types, which must be compatible. |

`[]`, `none()`, `ok`, `error` and `variant` have no type of their own. Where no rule gives them one, they are `E_TYPE`.

An annotation changes the static type and loses no fact. After `sets=[total_cents:(#total)]` the slot has type `#total`, and a closer range that was proved stays known.

### Evaluation

Operands, arguments and members are evaluated from left to right. `&&` and `||` evaluate the right side only when the left side does not decide the result. A conditional and a `case` evaluate only the selected branch. Order is not observable except through [cost](#cost), because evaluation has no effects and cannot fail.

**Guards are premises.** When the checker proves something about an operand, it assumes the conditions under which that operand is evaluated.

| Expression, with `in.d` in −10..10 | Verdict |
| --- | --- |
| `div_floor(in.n,in.d)` | Refused, `E_DIV_ZERO` |
| `in.d==0?0:div_floor(in.n,in.d)` | Accepted |
| `in.d!=0&&div_floor(in.n,in.d)>1` | Accepted |
| `in.d!=0` tested by a `choice` arm that leads to a state with `div_floor(in.n,in.d)` | Accepted |

### Operators

| Operator | Operands | Result | Must be proved |
| --- | --- | --- | --- |
| `+` `-` `*` | Two `int` | `int` | The result fits 64 bits |
| `+` `-` `*` `/` | Two `float` | `float` | The result is finite. A divisor is not zero. |
| `%` | Two `int` | `int` | The divisor is not zero |
| `-x` | `int` or `float` | Same | The result fits |
| `==` `!=` | Two values of one kind, or a type and a member kind of a join | `bool` | |
| `<` `<=` `>` `>=` | Two `int`, `float`, `string`, `bytes`, `instant` or `bool` | `bool` | |
| `!` `&&` `\|\|` | `bool` | `bool` | |
| `p?a:b` | `bool`, and two values of compatible types | The join | |
| `xs[i]` | A list and an `int` | The item | `0 <= i` and `i < len(xs)` |
| `t[0]` | A tuple and an integer literal | The member | The literal is in range |
| `r.name` | A record | The field | The field exists, by type |

`/` divides floats only. An integer division names its rounding: [`div_exact`, `div_floor` or `div_ceil`](#numbers). `a%b` is the Euclidean remainder `r`, with `a = b*q + r` for some integer `q` and `0 <= r < |b|`.

| `a` | `b` | `div_floor(a,b)` | `div_ceil(a,b)` | `a%b` |
| ---: | ---: | ---: | ---: | ---: |
| 7 | 3 | 2 | 3 | 1 |
| −7 | 3 | −3 | −2 | 2 |
| 7 | −3 | −3 | −2 | 1 |
| −7 | −3 | 2 | 3 | 2 |

Each floating-point operation rounds separately to nearest, ties to even. Results are never fused or computed at higher precision. There is no infinity, no NaN and no floating-point `%`.

Equality compares structure. Text compares by Unicode scalar value, bytes as unsigned numbers, and `false` is before `true`. Integer magnitudes above 2⁶³−1 are invalid, except that `-9223372036854775808` is the smallest `int`.

### Case

`case` chooses by the alternative of a value and binds its payload.

```vl expr
case(in.shape,circle(r):3*r*r,square(s):s*s)
case(get(in.scores,0),none:0,some(score):score)
case(v.size,"large":3,"medium":2,"small":1)
```

| Subject | Arms, in this order |
| --- | --- |
| `bool` | `false`, `true` |
| A join of text literals | Every literal, in ASCII order |
| `option(T)` | `none`, `some(x)` |
| `result(T,E)` | `error(y)`, `ok(x)` |
| `variant(...)` | Every alternative by name with a binder, in ASCII order |

The arms must cover the subject exactly. A missing, repeated, extra or unsorted arm is `E_CASE`. There is no wildcard, so adding an alternative to a type breaks every `case` that does not handle it. All arms have compatible types.

### Folds

```vl expr
fold(in.xs,0,total,x,x-total)
foldl(in.xs,0,total,x,x-total)
```

| Form | Order | On `[1,2]` with seed 0 and body `x-total` |
| --- | --- | --- |
| `fold(xs,seed,total,x,body)` | From last to first. The right fold of Dhall. | `1-(2-0)` is −1 |
| `foldl(xs,seed,total,x,body)` | From first to last | `2-(1-0)` is 1 |

```text
fold([],z)     = z        fold(h::t,z)  = body[x=h, total=fold(t,z)]
foldl([],z)    = z        foldl(h::t,z) = foldl(t, body[x=h, total=z])
```

These two show the order only. No bound holds for `x-total` in every round, so a checker refuses them with `E_UNPROVED` until the body is clamped.

The body runs once for each item. Its type must [fit](#typing) the accumulator's type. The [accumulator rule](#accumulators-and-carries) says how that type is found.

### Macros

A macro takes the list on its left, binds each item to a name and evaluates a body. Items are visited from first to last.

| Form | Result | On an empty list |
| --- | --- | --- |
| `xs.filter(x,p)` | The items where `p` is true, in order | `[]` |
| `xs.map(x,e)` | `e` for each item, in order | `[]` |
| `xs.flat_map(x,e)` | The lists `e`, joined end to end | `[]` |
| `xs.all(x,p)` | Whether `p` is true for every item. Stops at the first false. | `true` |
| `xs.exists(x,p)` | Whether `p` is true for some item. Stops at the first true. | `false` |
| `xs.exists_one(x,p)` | Whether `p` is true for exactly one item. Stops at a second. | `false` |
| `xs.count(x,p)` | The number of items where `p` is true | `0` |
| `xs.sort_by(x,k)` | The items in increasing order of `k`. Equal keys keep their order. | `[]` |
| `xs.sort_desc_by(x,k)` | The items in decreasing order of `k`. Equal keys keep their order. | `[]` |
| `xs.group_by(x,k)` | A `dict` from each text key `k` to the list of its items, in order | The empty `dict` |
| `xs.distinct_by(x,k)` | The first item for each distinct `k`, in order | `[]` |
| `xs.min_by(x,k)`, `xs.max_by(x,k)` | `option` of the first item with the least or greatest `k` | `none()` |

`p` is `bool`. A sort key is any kind that `<` accepts. To sort by two keys, sort by the second and then by the first. To read positions, use `enumerate(xs)`.

### Context values

| Name | Type | Meaning |
| --- | --- | --- |
| `ctx.run.id` | `string&len>=1&len<=128` | The run's identity |
| `ctx.run.origin` | `string&len>=1&len<=128` | The identity of the first run in a chain of [redrives](#redrive). The run itself if it was never redriven. |
| `ctx.run.redrives` | `int&>=0&<=65535` | How many [redrives](#redrive) led to this run |
| `ctx.flow.name` | `string&len>=2&len<=64` | The `name` in the header |
| `ctx.flow.deployment` | `string&len>=1&len<=128` | The [deployment's](#program-identity) identity |
| `ctx.step.name` | `string&len>=2&len<=64` | The name of the current state |
| `ctx.step.retry_count` | `int&>=0&<=6500` | On an `ok` line, the number of retries that the operation used. Elsewhere 0. |
| `ctx.task.token` | | Permitted only in the `token` field of [`task`](#task) |

There are no other context values. In particular there is no start time or entry time. Use [`observe`](#observe).

### Cost

Every evaluation is charged in abstract work units, and the worst case is [proved](#budgets) to fit the run's budget before it starts.

Let `W(v)` be the length of the [canonical encoding](#appendix-f-canonical-encoding) of a value. Values are shared, not copied, so a name, a selection, an index, `len`, `some`, `ok`, `error`, `is_some` and `is_ok` cost 1 whatever their size. Let `L` be the sum of `W` over the direct operands and the result of one operator or built-in.

```text
cost of a name, selection, index, len, some, ok, error, is_some or is_ok = 1
cost of a record, list or tuple constructor = 1 + its number of members
cost of a macro or fold = 1 + one unit per item visited + one unit per item of its result + each evaluation of the body
cost of any other operator or built-in = 1 + L + surcharge
```

The [built-in tables](#built-in-functions) give the surcharges. A branch that is not evaluated is not charged, but the most expensive one is reserved.

## Built-in functions

The catalog is closed. A host cannot add to it. Each function is total on operands that satisfy the "Must be proved" column. A function with nothing in that column accepts every value of its types.

`T`, `U`, `K` and `E` stand for any types. `n` is the number of items in `xs`, `w` the largest `W` of an item, and `p` and `q` the byte lengths of the first and second text. "—" means no surcharge. Result lengths are exact upper bounds that the checker uses.

### General

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `check(e:T,#U)` → `U` | `e`, unchanged | `e` is in `U` | — |
| `as(e:T,#U)` → `option(U)` | `some(e)` if `e` is in `U`, otherwise `none()` | | `W(e)` |
| `kind(e:T)` → `string` | The name of its kind: a `Kind` token, or `"record"`, `"list"`, `"dict"`, `"tuple"`, `"option"`, `"result"` or `"variant"` | | — |
| `format(t,e1,...)` → `string` | The literal `t` with each `{}` replaced in order. `{{` and `}}` are braces. Operands are `string`, `int` or `bool`, and there must be one for each `{}`, or it is `E_TYPE`. | | — |
| `some(e:T)` → `option(T)` | `e` as a present value | | — |
| `none()` → `option(T)` | The absent value. `T` comes from the context. | | — |
| `is_some(o)` → `bool` | Whether `o` is present | | — |
| `or_default(o:option(T),e:T)` → `T` | The payload, or `e` if absent. `e` is evaluated only then. | | — |
| `ok(e:T)`, `error(e:E)` → `result(T,E)` | A success or an error. The other type comes from the context. | | — |
| `is_ok(r)` → `bool` | Whether `r` is a success | | — |
| `tuple(e1,...)` → `[T1,...]` | The values at fixed positions, 1–64 of them | | — |
| `variant(k,e)` | The alternative named by the literal text `k` with payload `e` | | — |

`check` is a claim and never a conversion. It gives a seed, a slot or an argument a smaller type than inference finds.

`none()`, `ok`, `error` and `variant` take their type from the context, as [Typing](#typing) says.

### Numbers

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `abs(x:N)` → `N` | Absolute value | It fits | — |
| `min(a:N,b:N)`, `max(a:N,b:N)` → `N` | The lesser or greater | | — |
| `clamp(x:N,lo:N,hi:N)` → `N` | `x` held to `lo..hi` | `lo <= hi` | — |
| `div_exact(a:int,b:int)` → `int` | `a` divided by `b` | `b != 0`, the remainder is zero and the result fits | — |
| `div_floor(a:int,b:int)`, `div_ceil(a:int,b:int)` → `int` | The quotient rounded down, or up | `b != 0` and the result fits | — |
| `pow(a:int,b:int)` → `int` | `a` to the power `b`. `pow(a,0)` is 1. | `0 <= b <= 63` and the result fits | 64 |
| `sqrt(x:float)` → `float` | Correctly rounded square root | `x >= 0.0` | 64 |
| `to_float(i:int)` → `float` | The nearest `float`, ties to even | | — |
| `floor(x:float)`, `ceil(x:float)`, `round(x:float)` → `int` | The integer below, above or nearest. `round` takes ties to even. | The result fits | — |
| `round_to(x:float,d:int)` → `float` | `x` rounded to `d` decimal places, ties to even on the exact value | `-15 <= d <= 15` and the result is finite | 64 |
| `decimal(i:int)` → `string&len<=20` | Shortest decimal spelling | | — |
| `radix(i:int,b:int)` → `string&len<=65` | Spelling in base `b`, with digits `0-9a-z` and a leading `-` if negative | `2 <= b <= 36` | 64 |
| `fixed(x:float,d:int)` → `string&len<=330` | Decimal spelling with exactly `d` places, no exponent | `0 <= d <= 15` | 330 |
| `float_text(x:float)` → `string&len<=32` | Shortest spelling that decodes to `x` | | 64 |
| `parse_int(s:string)` → `option(int)` | The value, if `s` is a decimal `int` with no leading zero or plus | | — |
| `parse_float(s:string)` → `option(float)` | The value, if `s` is a finite JSON number | | — |
| `mix(seed:int,i:int)` → `int&>=0` | A well-spread number from two numbers. The first 8 bytes of SHA-256 over the canonical encoding of `[seed,i]`, with the top bit cleared. | | 64 |
| `bare(x:N)` → `N` | The same number with no unit. It equals `x` exactly. | | — |

`N` is `int` or `float`, the same throughout a call.

### Lists

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `len(xs)` → `int` | The number of items, or of entries in a `dict` | | — |
| `get(xs:[...T],i:int)` → `option(T)` | The item at `i`, or `none()` outside the list | | — |
| `first(xs)`, `last(xs)` → `option(T)` | The item at an end | | — |
| `only(xs)` → `option(T)` | The item, if there is exactly one | | — |
| `append(xs,e:T)` → `[...T]` | `xs` with `e` after it | | — |
| `extend(xs,ys)` → `[...T]` | `xs` followed by `ys` | | — |
| `set_at(xs,i:int,e:T)` → `[...T]` | `xs` with item `i` replaced | `0 <= i < len(xs)` | — |
| `slice(xs,lo:int,hi:int)` → `[...T]` | Items `lo` up to but not including `hi`. Both are first clamped to `0..len(xs)`. Empty if `hi <= lo`. | | — |
| `contains(xs,e:T)` → `bool` | Whether an item equals `e` | | `n·(1+2w)` |
| `index_of(xs,e:T)` → `option(int)` | The position of the first item equal to `e` | | `n·(1+2w)` |
| `reverse(xs)` → `[...T]` | The items in reverse | | `n` |
| `flatten(xs:[...[...T]])` → `[...T]` | The inner lists joined. One level only. | | `n` |
| `unique(xs)` → `[...T]` | The first of each group of equal items | | `n·(n−1)/2·(1+2w)` |
| `sort(xs)` → `[...T]` | Increasing order, stable | | `n·⌈log₂(n+1)⌉·(1+2w)` |
| `zip(xs:[...T],ys:[...U])` → `[...[T,U]]` | Pairs, up to the shorter length | | `n` |
| `enumerate(xs)` → `[...{index:int,item:T}]` | Each item with its position | | `n` |
| `range(lo:int,hi:int,step:int)` → `[...int]` | `lo`, `lo+step`, and so on, stopping before `hi`. Empty if `step` points away. | `step != 0` | 1 per item |
| `partition(xs,k:int)` → `[...[...T]]` | Chunks of `k` in order. The last may be shorter. | `k >= 1` | `n` |
| `sum(xs:[...N])` → `N` | The total, from first to last. 0 for `[]`. | Every partial total fits | `n` |
| `average(xs:[...float])` → `option(float)` | `sum` divided by `len`, or `none()` for `[]` | Every partial total is finite | `n` |
| `min_of(xs:[...N])`, `max_of(xs:[...N])` → `option(N)` | The least or greatest, or `none()` for `[]` | | `n` |

The macros `sort_by`, `sort_desc_by` and `group_by` have the surcharge of `sort` on their keys. `distinct_by` has the surcharge of `unique` on its keys.

### Dictionaries and records

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `get(d:{[K]:T},k:string)` → `option(T)` | The value at `k` | | `1+2w` |
| `has(d,k:string)` → `bool` | Whether `k` is present | | `1+2w` |
| `keys(d)` → `[...K]`, `values(d)` → `[...T]` | Keys or values in key order | | `n` |
| `entries(d)` → `[...{key:K,value:T}]` | Entries in key order | | `n` |
| `from_entries(xs:[...{key:K,value:T}])` → `{[K]:T}` | The entries as a dictionary. The last entry wins for a repeated key. | | As `sort` |
| `put(d,k:K,e:T)` → `{[K]:T}` | `d` with `k` set to `e` | | `n` |
| `without(d,k:string)` → `{[K]:T}` | `d` without `k` | | `n` |
| `merge(l,r)` | For dictionaries, the union, with `r` winning. For records, the union of the fields, with `r` winning where both have one of the same kind. Not recursive. | | `n` |
| `to_dict(r)` → `{[string]:T}` | A record's fields by name. `T` is the join of the field types, which must be of one kind. | | `n` |

### Text

Positions and lengths count Unicode scalar values unless a row says bytes.

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `concat(s1,s2,...)` → `string` | The texts joined end to end, two or more | | — |
| `join(xs:[...string],sep:string)` → `string` | The texts with `sep` between them | | — |
| `text_len(s)` → `int` | The number of scalar values | | — |
| `substring(s,lo:int,hi:int)` → `string` | Scalars `lo` up to but not including `hi`, clamped like `slice` | | — |
| `upper(s)`, `lower(s)` → `string&len<=3p` | Unicode 16.0 full case mapping, with no locale | | — |
| `trim(s)` → `string` | `s` without spaces, tabs, LF and CR at either end | | — |
| `squeeze(s)` → `string` | `s` with each run of those characters replaced by one space | | — |
| `pad_left(s,k:int,ch:string)`, `pad_right(s,k:int,ch:string)` → `string` | `s` padded to `k` scalars with the one-scalar literal `ch` | `0 <= k` | `k` |
| `starts_with(s,t)`, `ends_with(s,t)` → `bool` | Whether `t` is at that end | | — |
| `includes(s,t)` → `bool` | Whether `t` occurs in `s` | | `(p+1)·(q+1)` |
| `before(s,t)`, `after(s,t)` → `string` | The text before or after the first `t`, or `s` if `t` does not occur | | `(p+1)·(q+1)` |
| `replace(s,t,u,k:int)` → `string` | The first `k` separate occurrences of `t` replaced by `u`, from left to right | `t` is not empty and `k >= 0` | `(p+1)·(q+1)` |
| `split(s,d)` → `[...string]` | `s` split at every scalar that occurs in `d`. Empty pieces are kept. | `d` is not empty | `(p+1)·(q+1)` |
| `split_text(s,t)` → `[...string]` | `s` split at every occurrence of the whole text `t`. Empty pieces are kept. | `t` is not empty | `(p+1)·(q+1)` |
| `glob(s,g)` → `bool` | Whether `g` matches all of `s`. `*` matches any run of scalars. `\` escapes `*` and `\`. Any other use of `\` matches itself. | | `(p+1)·(q+1)` |
| `matches(s,P)` → `bool` | Whether the [pattern](#patterns) `P` matches all of `s` | | `p` |
| `find_all(s,P,k:int)` → `[...{end:int,start:int,text:string}]` | The first `k` matches of `P`, as below | `k >= 0` | `(p+1)²` |
| `replace_matches(s,P,u,k:int)` → `string` | Those matches replaced by `u` | `k >= 0` | `(p+1)²` |
| `split_matches(s,P)` → `[...string]` | The pieces of `s` between all matches | | `(p+1)²` |

`P` must be a text literal. Matches are found from left to right. At each position the longest match wins. Matches do not overlap, and a pattern that matches the empty text is `E_PATTERN` in the last three functions. There are no capture groups.

### Encoding, hashing and JSON

| Signature | Result | Surcharge |
| --- | --- | --- |
| `utf8(s:string)` → `bytes` | The UTF-8 bytes of `s` | — |
| `text(b:bytes)` → `result(string,string)` | The text, or `error("InvalidUtf8")` | — |
| `bytes_len(b)` → `int` | The bytes in a `bytes` or a `string` | — |
| `encode64(b:bytes)` → `string` | Padded standard Base64 | — |
| `decode64(s:string)` → `result(bytes,string)` | The bytes, or `error("InvalidBase64")` for anything but the canonical spelling | — |
| `hex(b:bytes)` → `string`, `unhex(s:string)` → `result(bytes,string)` | Lower-case hexadecimal, and its inverse or `error("InvalidHex")` | — |
| `uri_component(s:string)` → `string` | Percent-encoding of every byte except `A-Z a-z 0-9 - _ . ! ~ * ' ( )` | — |
| `uri_text(s:string)` → `string` | The same, also leaving `; / ? : @ & = + $ , #` | — |
| `uri_decode(s:string)` → `result(string,string)` | The decoded text, or `error("InvalidUri")` | — |
| `hash(a,b:bytes)` → `string` | The digest in lower-case hexadecimal. `a` is one of the literals `"md5"`, `"sha1"`, `"sha256"`, `"sha384"` and `"sha512"`. | `8·len(b)` |
| `to_json(e:T)` → `string` | The [JSON form](#encoding-json) of `e` | — |
| `parse_json(s:string,#T)` → `result(T,string)` | The [decoded](#decoding-json) value, or `error("InvalidJson")` if `s` is not JSON, or `error("InvalidValue")` if it does not fit `T` | `W(T)` at its maximum |

None of these has anything to prove. `md5` and `sha1` exist for interoperability and give no security.

### Time functions

| Signature | Result | Must be proved |
| --- | --- | --- |
| `parse_instant(s:string)` → `option(instant)` | The instant, if `s` is a valid `YYYY-MM-DDTHH:MM:SSZ` | |
| `instant_text(t:instant)` → `string&len==20` | That spelling | |
| `epoch_seconds(t:instant)` → `int` | Seconds since 1970-01-01T00:00:00Z | |
| `from_epoch(i:int)` → `instant` | The inverse | The result is an `instant` |
| `add_seconds(t:instant,i:int)` → `instant` | `t` moved by `i` seconds | The result is an `instant` |
| `seconds_between(a:instant,b:instant)` → `int` | `b` minus `a` | |
| `date_parts(t:instant)` → `{day:int,hour:int,minute:int,month:int,second:int,weekday:int,year:int}` | UTC calendar fields. Sunday is weekday 0. | |
| `from_parts(r:{day:int,hour:int,minute:int,month:int,second:int,year:int})` → `option(instant)` | The instant, if the fields name a real one | |

These have a surcharge of 32. There are no time zones. A fixed offset is `add_seconds`.

### Transformations

The library covers the work that a query language usually does. Each line is one complete expression.

```vl expr
in.orders.filter(o,o.status=="open").map(o,{id=o.id,total_cents=sum(o.lines.map(l,l.cents))})
entries(in.orders.group_by(o,o.region)).map(g,{count=len(g.value),region=g.key})
in.people.sort_by(p,p.first).sort_by(p,p.last).map(p,concat(p.last,", ",p.first))
from_entries(entries(in.labels).filter(e,starts_with(e.key,"app/")))
merge(in.defaults,{retry_count=3})
join(slice(in.tags.distinct_by(t,lower(t)),0,5),",")
or_default(get(in.prices,in.sku),0)
case(parse_json(in.body,#order),error(e):{id="",valid=false},ok(o):{id=o.id,valid=true})
enumerate(in.deck).sort_by(e,mix(v.seed,e.index)).map(e,e.item)
```

The last line shuffles `in.deck` using a seed that an `observe` state recorded.

## States

There are sixteen kinds of state.

| Kind | Purpose | Operation leaves the run | Retry | Handlers |
| --- | --- | --- | --- | --- |
| [`pass`](#pass) | Compute and continue | | | |
| [`choice`](#choice) | Choose a path | | | |
| [`wait`](#wait) | Wait for a time | | | |
| [`succeed`](#succeed) | End the graph with a result | | | |
| [`fail`](#fail) | End the graph with a failure | | | |
| [`task`](#task) | Call an action or hand work to a worker | Yes | Required | Required |
| [`http`](#http) | Call an HTTPS endpoint | Yes | Required | Required |
| [`parallel`](#parallel) | Run different graphs at once | | Required | Required |
| [`map`](#map) | Run one graph for each item, concurrently | With a source or sink | Required | Required |
| [`reduce`](#reduce) | Run one graph for each item, in order, carrying a value | With a source | Required | Required |
| [`loop`](#loop) | Run one graph until a test passes, with a ceiling | | Required | Required |
| [`call`](#call) | Run another workflow | Yes | Required | Required |
| [`ask`](#ask) | Wait for a person's answer | Yes | | Required |
| [`event`](#event) | Wait for an outside event | Yes | | Required |
| [`observe`](#observe) | Record a time, an identifier or a random number | | | Required |
| [`report_fail`](#report_fail) | Report an error and end in failure | Yes | | |

Each section below has the same parts. The field table lists the fields of the clause lines. A field is required unless the table says otherwise. Every state also has the `uses` and `sets` fields of [Declared reads and writes](#declared-reads-and-writes).

### Common clauses

```ebnf
Names    = "[" [ name { "," name } ] "]" .
Quantity = positive | "(" Expr ")" .
Count    = unsigned | "(" Expr ")" .
Duration = span | "(" Expr ")s" | "(" Expr ")ms" .
```

**Time.** A [`span`](#tokens) is a time in milliseconds or seconds. Deadlines are counted in milliseconds. An `instant` stays whole seconds.

**Computed limits.** A `Quantity`, `Count` or `Duration` may be an `int` expression in parentheses, with the suffix `s` or `ms` for a `Duration`. It is evaluated once, when the state is entered. The checker must prove that it is at least 1 (at least 0 for a `Count`, and at least 1 ms for a `Duration`) and at most the host's ceiling for that field. Budgets reserve its proved maximum.

**Capabilities.** `caps` names the exact capabilities that the host contract requires for the operation at this state. A difference in either direction is `E_GRANT`. Writing a capability does not grant it.

**Frozen requests.** The fields of an operation are evaluated once, before the first attempt. Every retry sends the same bytes.

#### Error values

An **ordinary error** is a value of type `#problem`.

| Field | Meaning |
| --- | --- |
| `code` | The [error name](#error-names). An HTTP status is its three digits. |
| `origin` | The code that a child graph or called run declared. Otherwise the same as `code`. |
| `cause` | Public text. The runtime cuts a longer one after the last whole character within 256 bytes. |
| `class` | The `class` on the handler line that matched. `ordinary` before one matches. |

#### Matching errors

```ebnf
Errors = "[*]" | "[" error_code { "," error_code } "]" .
```

1. A code matches exactly. `502..504` matches the HTTP statuses from 502 through 504.
2. `*` matches every ordinary error. It stands alone in its list.
3. Codes in a list are sorted in ASCII order. They must not repeat or overlap. Each must be a code that the **Errors** paragraph of this state's kind lists or that the host contract declares for this operation.
4. In one list of retriers or handlers, an entry that an earlier entry fully covers can never match and is `E_ERRORS`.

#### Retry

```ebnf
Retry     = Repeat RateLimit .
Repeat    = "  retry none" newline | Retrier { Retrier } .
Retrier   = "  retry on=" Errors " max=" positive " int=" span " bo=" factor
            " cap=" span " jit=" ( "none" | "full" ) newline .
RateLimit = "  ratelimit none" newline
          | "  ratelimit on=" Errors " wait=" span " max_waits=" positive " jit=" ( "none" | "full" ) newline .
```

| Field | Meaning | Limits |
| --- | --- | --- |
| `on` | The errors this rule matches | |
| `max` | The number of extra attempts this rule allows | 1–100 |
| `int` | The delay before the first retry. A `span`. | Up to `cap` |
| `bo` | The factor applied to the delay after each retry | 1–100, two decimals |
| `cap` | The longest delay. A `span`. | Up to the root deadline |
| `wait` | The delay after a rate-limit error. A `span`. | Up to the root deadline |
| `max_waits` | The number of rate-limit waits allowed | 1–100 |
| `jit` | `none` waits the exact delay. `full` waits a whole number of milliseconds drawn uniformly from 0 through the delay, and the draw is recorded. On a `ratelimit` line, `full` adds a draw from 0 through `wait`, in whole milliseconds, and the draw is recorded. | |

The delay before retry `k`, counting from 1, is exact before any `jit` draw.

```text
delay(k)  = min(cap, floor(int × bo^(k−1)))
max_sends = 1 + sum of max over the retriers + max_waits
```

Budgets reserve the longest delay that a rule can produce.

1. When an attempt ends in an ordinary error, the `ratelimit` line is tested first. If it matches, it alone applies. Its delay is `wait` with any draw added, or the delay that the service asks for if that is longer, up to the contract's ceiling. When its waits are spent, control goes to the handlers.
2. Otherwise the first retrier that matches applies. Each retrier has its own count for one entry of the state. When the one that matches is spent, control goes to the handlers, and later retriers are not tried.
3. An operation that changes something outside the run may be attempted again only as [Effects](#effects) allows. `Uncertain` is never retried. On a `retry` or `ratelimit` line it is `E_ERRORS`, and `*` does not match it.
4. The attempt timeout starts again for each attempt. Delays count toward every enclosing deadline.
5. On `parallel`, `map`, `reduce` and `loop`, the `Repeat` lines run the whole operation again from fresh children. Each repeat is a new set of operations with new identities, so the host contract must allow repeats at that state if any state below it can change something outside the run. Otherwise it is `E_REPEAT`.

#### Outcomes

```ebnf
Outcomes = "  ok" Route newline Handler { Handler } .
Handler  = "  err on=" Errors " class=" name " next=" name newline .
```

1. The `ok` route is taken after the operation succeeds. Only its expressions can read `res`.
2. Handlers are tried in order after retries are spent. The first match is taken. The last handler must be `on=[*]`, so every ordinary error has somewhere to go. Its absence is `E_HANDLER`. The last handler covers the built-in errors only. Every code that the host contract declares for the operation must also be named on an earlier `err` line, or it is `E_UNHANDLED`. A code added to the contract therefore stops the build until the program says what to do about it. Where the grant permits `Uncertain` for the operation, it must be named on an earlier `err` line too, or it is `E_UNHANDLED`. For a mutation, the mutation is settled before a handler is chosen, as [Unresolved effects](#unresolved-effects) says.
3. A handler leads to a `pass`, `succeed`, `fail` or `report_fail` state. Any other target is `E_HANDLER`. To continue after an error, lead to a `pass` state that supplies values of the types the success path would have supplied, and go on from there.
4. The state a handler leads to sees the slots that existed when the failing state was entered, and `err`.
5. A state that reads `err` must have only handler edges. `report_fail` must too.
6. A handled error is over when the handling state's own route commits. The graph has then not failed. Its parent sees a success, and an enclosing `map` does not count a failure.
7. The choice of handler and the error are recorded, so replay takes the same path without calling the service again.

### Pass

**Purpose.** Compute slots or a result without effects.

**Grammar.**

```ebnf
Pass = "pass" Uses "  pass" Route newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| Route | [Route](#routes) | Any exit |

**Static rules.** None beyond those for routes.

**Execution.** Evaluate the assignments in order, then the exit. Commit once.

**Errors.** None.

**Example.**

```vl state
node total kind=pass uses=[in.lines] sets=[amount_cents:(int&>=0&<=100000000)]
  pass set=[amount_cents=sum(in.lines.map(l,l.cents))] next=route
```

### Choice

**Purpose.** Choose one of several routes.

**Grammar.**

```ebnf
Choice = "choice" Uses When { When } "  else" Route newline .
When   = "  when cond=(" Expr ")" Route newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `cond` | `bool` | 1–64 `when` lines |
| `else` | Route | Required, last |

**Static rules.**

1. Every route, the `else` route included, must be reachable for some input the types allow. A route that can never be taken is `E_DEAD`.
2. A route's target and expressions are checked under the facts that its condition is true and every earlier condition is false.
3. `&&`, `||` or a conditional at the [top](#assertions) of a condition is `E_SPLIT`. Two arms may lead to one state, and an arm may lead to another `choice`, so nothing is lost. In return, rule 1 shows for each simple condition that it can be true and can be false.

**Execution.** Evaluate the conditions in order and take the route of the first that is true. Otherwise take `else`.

**Errors.** None. There is always a match.

**Example.**

```vl state
node size kind=choice uses=[line_count] sets=[]
  never cond=(v.line_count<0)
  when cond=(v.line_count<=100) set=[] succeed="small"
  when cond=(v.line_count<=1000) set=[] succeed="medium"
  else set=[] succeed="large"
```

### Wait

**Purpose.** Suspend until a duration passes or a time arrives.

**Grammar.**

```ebnf
Wait = "wait" Uses "  wait " ( "dur=" Expr | "until=" Expr ) " next=" name newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `dur` | `int` seconds | 0 through the root deadline, proved |
| `until` | `instant` | |
| `next` | A state | |

**Static rules.** `sets` must be empty.

**Execution.** Record the wake time and suspend. The run holds no worker while it waits. Wake at the first recorded time that is not before the wake time. A wake time in the past wakes at once. A restart keeps the recorded wake time.

**Errors.** None. If an enclosing deadline comes first, that deadline applies.

**Example.**

```vl state
node cool kind=wait uses=[in.release_at] sets=[]
  wait until=in.release_at next=ship
```

### Succeed

**Purpose.** End the graph with a result.

**Grammar.**

```ebnf
Succeed = "succeed" Uses "  succeed out=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `out` | The graph's result type | |

**Static rules.** `sets` must be empty. `out` must be proved to be in the graph's result type.

**Execution.** Evaluate `out` and end this graph invocation. If it is the root, the run ends as `succeeded`.

**Errors.** None.

**Example.**

```vl state
node finish kind=succeed uses=[label] sets=[]
  succeed out=v.label
```

### Fail

**Purpose.** End the graph with a declared failure.

**Grammar.**

```ebnf
Fail = "fail" Uses "  fail err=" Expr " cause=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `err` | `string` | A code that the host contract lists as public, or `err.code` |
| `cause` | `string&len<=256` | Public. A sensitive value here is `E_SECRET`. |

**Static rules.** `sets` must be empty. `err` must be proved to be one of the permitted codes.

**Execution.** Evaluate both fields and end this graph invocation in failure. A parent graph receives `ChildFailed` with this code as its `origin` and this cause. If the graph is the root, the run ends as `failed`.

**Errors.** The declared failure itself.

**Example.**

```vl state
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

### Task

**Purpose.** Ask an action to do something and use its result. An action is a service adapter, a job or a pool of workers that the host contract names.

**Grammar.**

```ebnf
Task = "task" Uses "  invoke mode=" ( "req" | "sync" | "token" | "worker" ) " act=" name
       " caps=" Names " to=" Duration " hb=" ( "none" | Duration )
       " idem=" ( "none" | "logical" ) " token=" ( "none" | "ctx.task.token" )
       " args=" Expr newline Retry { Expect } Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `mode` | How the action completes, as below | A mode that the host grants for `act` |
| `act` | An action alias in the host contract | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | Time for one attempt | 1 ms through the contract's ceiling |
| `hb` | Longest time between heartbeats, or `none` | Shorter than `to` |
| `idem` | Whether repeats are deduplicated | See [Effects](#effects) |
| `token` | The callback ticket | `ctx.task.token` exactly when `mode` is `token` |
| `args` | The action's argument type | |

| `mode` | What completes an attempt |
| --- | --- |
| `req` | The adapter's immediate response |
| `sync` | The final result of a job that the adapter started. If the attempt ends first, the adapter is asked to cancel the job, within a bound. |
| `token` | An authenticated callback that presents the attempt's ticket |
| `worker` | A worker that polled for the work and returns a result |

**Static rules.**

1. The pair of `act` and this state must have a grant that matches on mode, capabilities and types, or it is `E_GRANT`.
2. `hb` must be proved shorter than `to`, or it is `E_TIMEOUT`. `hb` is allowed only if the contract allows heartbeats.
3. `token` and `mode` must agree, or it is `E_TOKEN`. The ticket cannot appear in `args` or in any other expression. The adapter receives it separately.
4. `res` has the action's declared result type.

**Execution.** Record the intent, then dispatch. In `token` and `worker` mode the run suspends and holds no worker of its own.

In `worker` mode the request joins the action's queue. A worker outside the run authenticates and polls. It receives the arguments, a ticket for this attempt and the deadline. One attempt is given to one worker. The worker then sends heartbeats, a result or an error. A worker that is silent for longer than `hb` loses the ticket.

A ticket works once. It is bound to the run, the state, the attempt and the deadline. Completion, timeout, retry and cancellation each revoke it. A late, repeated or foreign use is refused and changes nothing.

A heartbeat moves the heartbeat deadline only. It never extends `to`.

**Errors.** `Timeout`, `HbTimeout`, `Socket`, `TaskFailed`, `DataLimit`, `Unexpected`, `Uncertain` where the grant permits it, and the codes that the contract declares for the action.

**Example.**

```vl state
node sign kind=task uses=[in.document] sets=[signature]
  invoke mode=token act=notary caps=[sign] to=3600s hb=300s idem=logical token=ctx.task.token args={document=in.document}
  retry on=[HbTimeout,Timeout] max=2 int=10s bo=2 cap=60s jit=full
  ratelimit none
  expect cond=(bytes_len(res.signature)>=64)
  ok set=[signature=res.signature] next=store
  err on=[*] class=notary next=stop
```

### HTTP

**Purpose.** Call an HTTPS endpoint directly.

**Grammar.**

```ebnf
Http = "http" Uses "  http m=" ( "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE" )
       " target=" name " path=" Expr " caps=" Names " secret=" name " to=" Duration
       " hb=none idem=" ( "none" | "logical" ) " hdr=" Expr " qry=" Expr " body=" Expr
       newline Retry { Expect } Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `m` | The method | One the contract allows for `target` |
| `target` | A target alias. The contract fixes its HTTPS origin. | |
| `path` | `string` | Starts with `/`. No query, fragment, `//`, `.` or `..` segment. In the contract's path type. Public: a sensitive value here is `E_SECRET`. |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `secret` | A credential alias, or `none` | The one the contract binds to `target` |
| `to` | Time for one attempt | 1 ms–60 s |
| `idem` | See [Effects](#effects) | |
| `hdr`, `qry` | Records of header and query fields | The contract maps each field to its wire name |
| `body` | The contract's body type, or `null` | The contract fixes JSON or form encoding, and how form arrays are written |

**Static rules.**

1. The path must be proved to be in the contract's path type. Text that came from data needs a [pattern](#patterns) that excludes `/`, `?` and `#`, or [`uri_component`](#encoding-hashing-and-json).
2. A header in the following table is `E_HEADER`. Names compare without regard to case.
3. Every method but `GET`, `HEAD` and `OPTIONS` counts as changing something. So does a `GET` that the contract marks so.
4. A grant may list statuses outside 200–299 as answers, each with a body type. Then `res` is a `variant` with `ok` for 200–299 and `s404`, `s409` and so on for the others. A listed status takes the `ok` line and is no error.

| Match | Forbidden headers |
| --- | --- |
| Exact | `Authorization`, `Proxy-Authorization`, `Cookie`, `Host`, `User-Agent`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `Upgrade`, `TE`, `Trailer`, `Origin`, `Referer` |
| Prefix | `X-Forwarded-`, `Sec-Fetch-`, `Sec-CH-UA-` |

**Execution.** The adapter adds the credential, sends the request and follows no redirect. The program never sees the credential. Statuses 200–299 succeed, and `res` is the response in the contract's result type. Decoding follows [Decoding JSON](#decoding-json). A status that rule 4 lists as an answer takes the `ok` line. A grant may map named response headers to fields of the result. Every other final status is an error whose code is the status.

**Errors.** HTTP statuses 100–599 other than 200–299 and those the grant lists as answers, `Socket`, `Timeout`, `TaskFailed`, `DataLimit`, `Unexpected` and `Uncertain` where the grant permits it.

**Example.**

```vl state
node fetch kind=http uses=[in.pr:(int&>0&<=10000000)] sets=[line_count:(int&>=0&<=1000000)]
  http m=GET target=reviews path=concat("/pr/",decimal(in.pr)) caps=[read] secret=bot to=15s hb=none idem=none hdr={} qry={} body=null
  retry on=[502..504,Socket] max=2 int=1s bo=2 cap=4s jit=full
  ratelimit on=[429] wait=5s max_waits=2 jit=full
  expect cond=(res.pr==in.pr)
  ok set=[line_count=res.lines] next=classify
  err on=[500..599,Socket,Timeout] class=upstream next=assume
  err on=[*] class=refused next=stop
```

### Parallel

**Purpose.** Run different graphs at the same time and join their results.

**Grammar.**

```ebnf
Parallel = "parallel" Uses Branch Branch { Branch } "  join " ( "list" | "record" | "first" ) " fail=" ( "fast" | "settle" ) newline Repeat Outcomes .
Branch   = "  branch id=" name " graph=" name " arg=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `id` | The branch's name, unique in the state | 2–64 branches |
| `graph` | A graph that only this branch uses | |
| `arg` | That graph's input type | |
| `join` | `list`, `record` or `first` | |
| `fail` | `fast` or `settle` | |

**Static rules.** With `join list` every branch graph must have the same result type, and `res` is a list of the results in branch order. With `join record` the types may differ, and `res` is a record with one field for each `id`. With `join first` every branch graph has one result type, which is the type of `res`. `join first` needs `fail=settle`, or the program is `E_SYNTAX`.

**Execution.**

1. Evaluate every `arg` in order on the same slots. Then start the branches.
2. With `join list` or `join record`, the state succeeds when every branch has. With `join first`, `res` is the result of the first branch recorded as succeeded, and the other branches are cancelled.
3. With `fail=fast`, the first failure in recorded order cancels every other branch and is reported. With `fail=settle`, a failure cancels nothing. Every branch runs to its end, and then the earliest failed branch in source order is reported. With `join first`, only the first success cancels the others. The state fails only if every branch fails, and the earliest in source order is reported.
4. The order in which branches finish is an observation. It is recorded and replayed.

**Errors.** `ChildFailed`, with the branch's own code as `err.origin`.

**Example.**

```vl state
node enrich kind=parallel uses=[in.customer] sets=[address,credit]
  branch id=address graph=lookup_address arg=in.customer
  branch id=credit graph=lookup_credit arg=in.customer
  join record fail=fast
  retry on=[ChildFailed] max=1 int=5s bo=1 cap=5s jit=none
  ok set=[address=res.address,credit=res.credit] next=decide
  err on=[*] class=enrich next=stop
```

### Map

**Purpose.** Run one graph for each item of a collection, many at a time, and keep the results in order.

**Grammar.**

```ebnf
Map       = "map" Uses "  map mode=" ( "lane" | "child_run" ) " label=" name " max_items=" positive
            " conc=" Quantity " tol_cnt=" Count " tol_pct=" Count newline
            Source Selection Batcher Processor Sink Repeat Outcomes .
Source    = "  items value=" Expr newline | Reader Decode .
Reader    = "  source id=" name " caps=" Names " to=" Duration " args=" Expr newline .
Decode    = "  decode none" newline
          | "  decode from=" ( "object" | "listing" | "athena" | "inventory" ) " format=" Format
            " type=" type_name newline .
Format    = "json pointer=" text | "jsonl" | "parquet"
          | "csv header=" ( "first" | "[" text { "," text } "]" )
            " delim=" ( "comma" | "pipe" | "semicolon" | "space" | "tab" ) .
Selection = "  selector value=" Expr newline .
Batcher   = "  batcher none" newline
          | "  batcher max_items=" Quantity " max_bytes=" Quantity " input=" Expr newline .
Processor = "  processor graph=" name newline .
Sink      = "  sink collect" newline
          | "  sink id=" name " caps=" Names " to=" Duration " args=" Expr newline Encode .
Encode    = "  encode none" newline
          | "  encode format=" ( "json" | "jsonl" ) " shape=" ( "full" | "compact" | "flat" ) newline .
```

| Line and field | Type | Limits |
| --- | --- | --- |
| `map mode` | `lane` runs items inside this run. `child_run` gives each unit a run of its own. | |
| `label` | A name for the map, unique in the program | 1–40 bytes |
| `max_items` | The most items the map accepts | 1–1,000,000 |
| `conc` | The most units in progress at once. A unit frees its place when its outcome is recorded. | 1–10,000, and at most `max_items` |
| `tol_cnt` | The number of failed items tolerated | 0 through `max_items` |
| `tol_pct` | The percentage of failed items tolerated | 0–100 |
| `items value` | `[...T]` | |
| `source` | A reader alias, its capabilities, its time limit and its arguments | |
| `decode` | `none`, or where the rows are, their format and the declared type of a row. | |
| `selector value` | The value made from each item. Reads `item` and `index`. | |
| `batcher` | `none`, or the most items and logical bytes in a batch, and a value shared by every batch | |
| `processor graph` | A graph that only this state uses | |
| `sink` | `collect`, or a writer alias with its arguments | |
| `encode` | `none`, or the format and shape of the written results. | |

**Static rules.**

1. The length of `items value` must be proved at most `max_items`. To map over a dictionary, use `entries`.
2. Without a batcher, the processor's input type must accept the selector's value. With one, it must accept `{input:I,items:[...T]}`, where `I` is the type of `input` and `T` that of the selector.
3. Let `R` be the processor's result type. If `tol_cnt` and `tol_pct` are both the literal `0`, the collected result is `[...R]`. Otherwise it is `[...result(R,#problem)]`, even when nothing fails.
4. With a writer, `res` is the receipt type that the contract declares.
5. With `decode none`, the reader returns items in the type that the contract declares. Otherwise `type` is a declared type and each row is [decoded](#decoding-json) into it.
6. The budget of a `child_run` unit comes from the host contract, not from this run.

| `decode from` | The reader supplies |
| --- | --- |
| `object` | One object, whose rows are the items |
| `listing` | A list of objects. The rows of all of them, in listing order, are the items. |
| `athena` | An Athena `UNLOAD` manifest, whose data objects hold the rows |
| `inventory` | An Amazon S3 inventory manifest. Each inventory row is an item. `format` must be `csv`. |

For `json`, `pointer` is an RFC 6901 pointer to an array or an object in the document, and `""` is the document itself. An object gives items `{key,value}` in document order. For `csv`, every cell is text, and a field of the row type is decoded from the cell of the same wire name as if it were JSON of its kind ([Decoding JSON](#decoding-json)). An empty cell is `none()` for an `option` or an optional field, and empty text for a `string`. A missing column, an extra column or a cell that does not fit is an invalid row.

**Execution.**

1. **Read.** Take the list, or pin an immutable snapshot of the source and count its items. More than `max_items` items, an invalid row or a source that cannot be pinned is `ReaderFail`. An empty collection runs no units and succeeds with an empty result.
2. **Select.** Evaluate the selector once for each item, in order.
3. **Batch.** Fill each batch in order while both limits allow. An item that exceeds `max_bytes` alone is `DataLimit`. A batch is never empty and never split. A batch or an unbatched item is a **unit**.
4. **Dispatch.** Start units in order, with at most `conc` units in progress. A unit frees its place when its outcome is recorded.
5. **Commit.** Record each outcome when it arrives, whatever the order of completion. A unit does not wait for the units before it. Results are kept by position, and `res` and what a writer publishes are in item order.
6. **Tolerate.** Tolerance is tested at each recorded outcome, in recorded order, and the order is replayed. When a failed unit's outcome is recorded, add its item count to `F`. With `N` items in all, the map stops with `ExceedTol` as soon as the following holds. Equality is tolerated. To use one test alone, set the other to its greatest value.

   ```text
   F > tol_cnt  or  100 × F > tol_pct × N
   ```

7. **Write.** A `collect` sink returns the list, in item order. A writer stages results privately and publishes once, in item order, all or nothing. If publication fails, the error is `WriterFail`, and nothing is visible. If its outcome cannot be settled, the error is `Uncertain`, where the grant permits it.

When the map stops, no unit starts, running units are cancelled and nothing is published. Effects that finished units had outside the run remain.

| `encode shape` | What is written for each unit, in order |
| --- | --- |
| `full` | A record with the unit's position, identity, input, status, start and end times, and its result or problem |
| `compact` | The result, or the problem of a failed unit |
| `flat` | As `compact`, with a result that is a list written as its items |

With `encode none` the writer receives `compact` values and its contract fixes the format.

**Errors.** `ReaderFail`, `WriterFail`, `ExceedTol`, `DataLimit` and `Uncertain` from a writer, where the grant permits it. A unit whose run is not accepted is a failed unit with the code `ChildRefused`. With `ExceedTol`, `err.origin` is the code of the first recorded failure.

**Example.**

```vl state
node score kind=map uses=[in.day] sets=[receipt]
  map mode=child_run label=scores max_items=500000 conc=1000 tol_cnt=500 tol_pct=1
  source id=exports caps=[read] to=60s args={key=concat("scores/",in.day,".csv")}
  decode from=object format=csv header=first delim=comma type=#score_row
  selector value={row=item,row_index=index}
  batcher max_items=100 max_bytes=65536 input={day=in.day}
  processor graph=score_batch
  sink id=archive caps=[write] to=120s args={prefix=in.day}
  encode format=jsonl shape=flat
  retry none
  ok set=[receipt=res] next=finish
  err on=[ExceedTol] class=quality next=stop
  err on=[*] class=batch next=stop
```

### Reduce

**Purpose.** Run one graph for each item, in order, where each step receives the result of the step before. Use it when a step needs an effect or a service result. For a computation alone, use [`foldl`](#folds).

**Grammar.**

```ebnf
Reduce = "reduce" Uses "  reduce label=" name " max_items=" positive " init=" Expr newline
         Source Selection Processor Repeat Outcomes .
```

| Line and field | Type | Limits |
| --- | --- | --- |
| `label` | A name, unique in the program | 1–40 bytes |
| `max_items` | The most items the state accepts | 1–1,000,000 |
| `init` | The first carried value | |
| Source | As for [`map`](#map) | |
| `selector value` | The processor's input. Reads `carry`, `item` and `index`. | |
| `processor graph` | A graph that only this state uses | |

**Static rules.** The type of `carry` is the processor's result type, `R`. `init` must be proved to be in `R`. `res` has type `R`. The [accumulator rule](#accumulators-and-carries) applies.

**Execution.**

1. Read the source as a `map` does. Evaluate `init` once.
2. For each item in order, evaluate the selector, run the processor and make its result the new `carry`. Commit each step before the next begins.
3. Succeed with the last `carry`. With no items that is `init`.

One step runs at a time. Nothing is reordered, skipped or tolerated.

**Errors.** `ReaderFail`, `DataLimit` and `ChildFailed` from the first step that fails.

**Example.**

```vl state
node post kind=reduce uses=[entries] sets=[]
  reduce label=ledger max_items=12 init=0
  items value=v.entries
  selector value={balance_cents=carry,entry=item}
  processor graph=post_entry
  retry none
  ok set=[] succeed=res
  err on=[*] class=ledger next=stop
```

### Loop

**Purpose.** Run one graph repeatedly until a test passes, with a fixed ceiling.

**Grammar.**

```ebnf
Loop = "loop" Uses "  loop max=" positive " init=" Expr " graph=" name " until=(" Expr
       ") exhausted=" ( "fail" | "return" ) newline Repeat Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `max` | The most rounds | 1 through the host's loop ceiling |
| `init` | The first carried value | |
| `graph` | A graph that only this state uses | |
| `until` | `bool`, reading `carry` | |
| `exhausted` | What to do when no round passes the test | `return` needs the host's permission for this state, or it is `E_GRANT` |

**Static rules.** The graph's input and result types must be the same type `A`, which is the type of `carry` and of `res`. `init` must be proved to be in `A`.

**Execution.**

1. Evaluate `init`.
2. Spend one round and run the graph with `carry` as its input. The spent round is recorded first, so a restart cannot win it back.
3. Make the result the new `carry` and evaluate `until`. If it is true, succeed with `carry`.
4. If rounds remain, repeat from step 2. Otherwise `fail` raises `LoopLimit`, and `return` succeeds with `carry`.

The graph always runs at least once. The test comes after the round.

**Errors.** `LoopLimit`, and `ChildFailed` from a round that fails.

**Example.**

```vl state
node poll kind=loop uses=[in.job] sets=[]
  loop max=30 init={done=false,job=in.job} graph=poll_once until=(carry.done) exhausted=fail
  retry none
  ok set=[] succeed=res.job
  err on=[*] class=poll next=stop
```

### Call

**Purpose.** Run another workflow.

**Grammar.**

```ebnf
Call = "call" Uses "  call mode=" ( "wait" | "start" ) " flow=" name " caps=" Names
       " to=" Duration " args=" Expr newline Retry { Expect } Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `mode` | `wait` runs the other workflow and uses its result. `start` starts it and goes on. | A mode that the host grants for `flow` |
| `flow` | A workflow alias. The contract binds it to one deployment. | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | For `wait`, the time for the called run to finish. For `start`, the time for it to be accepted. | |
| `args` | The called workflow's input type | |

**Static rules.**

1. Calls between deployments must not form a cycle, and a chain of `wait` calls is at most 16 deep. The host contract establishes both, or the program is refused with `E_CYCLE`.
2. With `wait`, `res` has the called workflow's result type. With `start`, `res` is `{run:string&len>=1&len<=128}`, the identity of the new run.

**Execution.** The called run has its own identity, input validation, history, deadline and budget. Its identity is this state's [operation key](#operation-identity) with the number of called runs of this state that have already ended. A redrive goes on counting from where its predecessor stopped. A lost response, a `Socket` error or a restart therefore finds the same run and never starts a second one. A retry after `ChildFailed` or `Timeout` starts a new run, which needs the same permission as a [repeat](#retry).

| | `wait` | `start` |
| --- | --- | --- |
| Succeeds when | The called run succeeds | The called run is accepted |
| If this run is cancelled or times out | The called run is cancelled | The called run continues |
| If the called run ends as `failed` | `ChildFailed`, with its code as `err.origin` | No effect here |
| If it ends as `cancelled` or `faulted` | As [Propagation](#propagation) says | No effect here |

**Errors.** `ChildRefused` if the called workflow does not accept the run, `ChildFailed`, `Timeout`, `Socket`, `DataLimit`, `Unexpected` and `Uncertain` where the grant permits it.

**Example.**

```vl state
node bill kind=call uses=[in.customer,total_cents] sets=[invoice]
  call mode=wait flow=billing caps=[run] to=600s args={cents=v.total_cents,customer=in.customer}
  retry none
  ratelimit none
  expect cond=(res.cents==v.total_cents)
  ok set=[invoice=res.invoice] next=ship
  err on=[*] class=billing next=stop
```

### Ask

**Purpose.** Suspend until a person answers.

**Grammar.**

```ebnf
Ask = "ask" Uses "  ask role=" name " caps=" Names " to=" Duration " value=" Expr newline { Expect } Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `role` | A role alias in the contract. It names who may answer. | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | How long to wait | |
| `value` | What the person is shown | The contract's question type. Sensitive only where the contract marks the question as accepting it. |

**Static rules.** `res` has the answer type that the contract declares for `role` at this state.

**Execution.** Evaluate `value` once and record the open request with its deadline. The run suspends and holds no worker. An adapter outside the run shows the request to people who hold the role, as often as it likes. An answer is accepted only if all of these hold.

1. The request is open and its deadline has not come.
2. The host has authenticated a person, and the person holds the role.
3. The grant is still in force.
4. The answer fits the answer type.

Any other answer is refused and changes nothing. The first accepted answer closes the request. A "no" is an answer and takes the `ok` line. The answer of a model, a service account or the workflow itself is not a person's answer, and the host must not accept it.

The record holds a public identity for the person who answered. The program cannot read it. Replay uses the recorded answer and never asks again. A restart leaves an open request open, with its deadline unchanged.

**Errors.** `Timeout` and `Unexpected`.

**Example.**

```vl state
node approve kind=ask uses=[in.number] sets=[approved]
  ask role=release_owner caps=[approve] to=86400s value={pr_number=in.number}
  expect cond=(res.pr_number==in.number)
  ok set=[approved=res.approved] next=gate
  err on=[*] class=approval next=stop
```

### Event

**Purpose.** Suspend until a matching event arrives from outside. When this workflow itself calls the service that will answer, use a [`task`](#task) with `mode=token`.

**Grammar.**

```ebnf
Event = "event" Uses "  event name=" name " caps=" Names " to=" Duration " since=" ( "run" | "wait" ) " key=" Expr newline { Expect } Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `name` | An event alias in the contract. It names one kind of event from one source. | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | How long to wait | |
| `since` | `wait` or `run` | |
| `key` | Which event of that kind | `string` of 1–256 bytes, or `unit` if the contract says any event will do. Public: a sensitive value here is `E_SECRET`. |

**Static rules.** `res` has the payload type that the contract declares for `name`. With `since=run`, the grant must keep events for at least the `to` of the run, which is in the header, and state the greatest number kept, or the program is `E_GRANT`.

**Execution.** Evaluate `key` once, record the open wait and suspend.

1. An event matches if its tenant and alias are the same and its key has the same bytes. There are no patterns.
2. With `since=wait`, only an event accepted after the wait is recorded can match, and an earlier event is not kept. With `since=run`, an event accepted since the origin run started can also match, because the adapter keeps it durably.
3. An event goes to every open wait that it matches. A wait takes the earliest matching event that no earlier wait of the same run on the same alias took, and closes.
4. When the store is full, an event that arrives is refused at the edge and the source is told.
5. An event whose payload does not fit the payload type is refused at the edge and matches nothing.
6. The adapter authenticates the source. A workflow cannot send an event to itself or to another run.

**Errors.** `Timeout` and `Unexpected`.

**Example.**

```vl state
node deployed kind=event uses=[in.sha] sets=[]
  event name=deploy_finished caps=[read] to=3600s since=run key=in.sha
  expect cond=(res.sha==in.sha)
  ok set=[] succeed=res.status
  err on=[*] class=deploy next=stop
```

### Observe

**Purpose.** Bring one fact that is not determined by the input into the run, and record it.

**Grammar.**

```ebnf
Observe = "observe" Uses "  observe kind=" ( "time" | "uuid" | "random" ) newline Outcomes .
```

| `kind` | Type of `res` | Value |
| --- | --- | --- |
| `time` | `instant` | The current UTC time in whole seconds |
| `uuid` | `string&len==36` | A random version 4 UUID in lower case |
| `random` | `int&>=0` | A uniform number from 0 through 2⁶³−1 |

**Static rules.** The host contract must permit this kind at this state, or it is `E_GRANT`.

**Execution.** Obtain the fact once, record it and continue. Replay uses the record. This is the only source of time, identity and randomness. To get many random numbers from one observation, use [`mix`](#numbers).

**Errors.** `TaskFailed` if the fact cannot be obtained.

**Example.**

```vl state
node draw kind=observe uses=[] sets=[winner_index:(int&>=0&<=99)]
  observe kind=random
  ok set=[winner_index=res%100] next=announce
  err on=[*] class=random next=stop
```

### Report_fail

**Purpose.** Send one report about an error and then end the graph in that error.

**Grammar.**

```ebnf
ReportFail = "report_fail" Uses "  report target=" name " caps=" Names " to=" Duration
             " value=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `target` | A reporter alias in the contract | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | Time for the one attempt | |
| `value` | The contract's report type | Sensitive only where the contract marks the report as accepting it. |

**Static rules.** Only handler edges may lead here. `sets` must be empty.

**Execution.** Send the report once, without retry. Then end the graph in the original error, whether the report was delivered or not. Delivery is recorded separately.

**Errors.** The original error. A failure to report never replaces it.

**Example.**

```vl state
node alarm kind=report_fail uses=[in.order] sets=[]
  report target=oncall caps=[page] to=10s value={code=err.code,order=in.order}
```

## Execution

### Runs

A **run** is one execution of one admitted program on one input. It is in exactly one of these statuses.

| Status | Meaning | Final |
| --- | --- | --- |
| `running` | It has work in progress or is suspended | |
| `succeeded` | The root graph returned a result | Yes |
| `failed` | The root graph ended in a `fail` or `report_fail` state or a `fail=` exit | Yes |
| `cancelled` | An authorized caller cancelled it | Yes |
| `faulted` | A [hard fault](#hard-faults) ended it | Yes |

A final status never changes. A caller starts a run with an input and may give it a name. Within a deployment, the same name with the same input finds the existing run, and the same name with another input is refused.

Each graph invocation has its own frame, which holds its input, its slots, its current state and its counters. An invocation is identified by its **path**: the states and the branch, unit and round numbers that lead to it from the root.

### Steps

Execution proceeds in steps. A step reads the frame as it was, checks authority, budget and [assertions](#assertions), computes, and commits its record and its successor state together or not at all. Two steps of different branches or units may run in any order, because neither can see the other.

Given the same program, contract, input and recorded observations, the sequence of states, the values, the charges and the operations requested are the same on every implementation. Elapsed time, the order in which services answer and the order in which branches and units arrive are observations. They are recorded and replayed.

### Deadlines

1. Deadlines are counted in milliseconds, and the time that a run records never goes back. If the machine's clock does, the last recorded time is used until the clock has passed it. The run's deadline is `to` seconds after its accepted start.
2. Every other deadline is the sooner of its own and those of everything that encloses it.
3. A deadline excludes its own instant. A result that arrives at the same millisecond as the deadline has lost.
4. The run's deadline ends the run as `faulted` with `RunTimeout`. No handler sees it and no retry extends it.
5. Time spent stopped or restarting counts.

Events that carry the same millisecond are handled in this order: hard fault, cancellation, the run's deadline, attempt timeout, heartbeat expiry, the end of a wait, everything else. Within one rank the recorded order of arrival decides.

### Cancellation

Cancelling a run revokes its tickets, closes its open waits and requests, and cancels its branches, its units and the runs it started with `mode=wait`. Jobs started in `sync` mode are asked to stop, within a bound. Cancelling cannot undo an effect that has happened.

Branches and units are also cancelled when a sibling fails, except for a `parallel` with `fail=settle`. With `fail=fast`, the first failure in recorded order cancels every other branch. With `fail=settle`, every branch runs to its end, and the earliest failed branch in source order is reported. With `join first`, the first success cancels the others. In each case the mutations they had in flight are [settled](#unresolved-effects) within the contract's limit for cleanup.

- **The run goes on.** The `parallel` or `map` does not take its `ok` line, and its error is not offered to a retrier or a handler, until every cancelled child is settled. If one cannot be, the run ends as `faulted` with `Indeterminate`, unless the grant permits `Uncertain` for it. Then that is recorded as its outcome and the run goes on.
- **The run has ended.** Its status does not change. What could not be settled stays in the history as unresolved, and a [redrive](#redrive) must settle it first.

### Evaluation and commit

A route's assignments and its exit are one step. If the state's operation succeeded and the step has committed, the operation is never performed again.

## Effects

An **effect** is an operation that leaves the run: a `task`, `http`, `call`, reader, writer, `ask`, `event` or report. The host contract says for each whether it **mutates**, that is, changes something outside.

### Operation identity

Every effect has an **operation key**. It is the [canonical encoding](#appendix-f-canonical-encoding) of this list.

```text
[tenant, deployment, origin, path, state, role, operation, ordinal]
```

`origin` is the identity of the first run in a chain of [redrives](#redrive). For a run that is not a redrive it is the run itself. A redrive therefore sends the same key as its predecessor, and a service that deduplicates recognizes it. `path` is the invocation path, which includes the attempt number of every enclosing repeat. A redrive goes on counting repeats where its predecessor stopped. `role` tells apart the operations of one state. It is `source`, `sink`, `unit` or `main`. `operation` is the kind of effect. `ordinal` counts the staged units of a writer and is otherwise zero. The attempt number of the effect itself is not in the key. Every attempt sends the key and the same argument bytes, also after a redrive.

### Intent and outcome

1. Before an attempt is dispatched, its key, arguments and attempt number are recorded as an **intent**. The record is durable before the dispatch, except as the [`dag` runtime](#the-dag-runtime) allows for effects that do not mutate. A recorded intent spends one send, whether or not the request left the machine.
2. An outcome counts only when it is recorded. The first outcome recorded for an attempt that is still live is the outcome.
3. An intent without a recorded outcome is **unresolved**. That happens after a crash. It also happens when an attempt ends in `Timeout`, `HbTimeout` or `Socket`, or is cancelled after its dispatch. It shows that a request may have been sent. It shows nothing about what the service did.

### Repeating an effect

| Effect | `idem` | Retry |
| --- | --- | --- |
| Does not mutate | `none` | Allowed |
| Mutates, and the contract guarantees deduplication by key | `logical` | Allowed |
| Mutates, without that guarantee | `none` | Not allowed. A retrier or `ratelimit` line is `E_IDEM`. |

Deduplication means that the service performs the operation at most once for a key. Once it has performed it, every repeat gets the recorded outcome. An attempt that had no effect is not kept as the outcome of the key, so a repeat may perform the operation. The service keeps its record for as long as the run or a permitted redrive could repeat the key. A service that answers every repeat with an earlier failure does not meet this rule, and a grant must not claim that it does. Any other value of `idem` is `E_IDEM`. An HTTP method proves nothing about deduplication.

### Unresolved effects

An effect that does not mutate needs no settling. Its error goes to the retry rules at once, and it may be sent again within its allowance. For a mutation:

1. With `idem=logical`, a matching retrier may send it again without asking, because the service performs the operation at most once for the key.
2. In every other case, and when the retries are spent, the mutation is **settled** before its error reaches a handler. The runtime asks the adapter about the key.

| Answer | Meaning | What follows |
| --- | --- | --- |
| `Final(outcome)` | The operation was performed or refused, with this outcome | The outcome is recorded as if it had just arrived. A success takes the `ok` line, with its `expect` lines. |
| `NoEffect` | No attempt so far has had or can have an effect | The error applies and the retry rules decide |
| `Pending` | Not settled | Ask again, within the contract's bound |
| Anything else, or `Pending` at the end of the bound | Unknown | The run ends as `faulted` with `Indeterminate`. If the grant permits `Uncertain`, that ordinary error goes to the handlers instead. |

A mutation whose outcome is unknown is never treated as if nothing had happened, and without deduplication it is never sent again. A handler for `Timeout`, `HbTimeout` or `Socket` after a mutation therefore runs only when it is known that nothing happened.

`Uncertain` is for an operation whose loss or repetition the host can bear, such as a mail. The contract permits it for each grant. It is never retried, and a program must name it on an `err` line before `[*]`, or it is `E_UNHANDLED`.

An authorized person may find out what happened to an operation that ended in `Indeterminate` and record its outcome. The record names the person. It settles the operation for a [redrive](#redrive) and does not change the status of the run that has ended.

An outcome that is known is not unresolved, even if it is bad. If a mutation succeeded and its answer then fails its type or an `expect`, the error is `TaskFailed` or `Unexpected`. It happened, it is not sent again, and the handler is told so by the code. A retrier on `TaskFailed` for a mutation is therefore allowed only with `idem=logical`, like every other. If the operation was performed, such a retry gets the same answer again.

## Errors

### Error names

These are the built-in ordinary errors.

| Name | Raised when |
| --- | --- |
| `Timeout` | An attempt, an `ask` or an `event` reached its deadline |
| `HbTimeout` | No heartbeat came within `hb` |
| `Socket` | The connection failed or broke before a final status |
| `Uncertain` | A mutation's outcome stayed unknown after settling, and the grant permits it. It occurs only on `task`, `http`, `call` and a `map` writer. |
| `TaskFailed` | The service reported a failure that has no declared code, or returned data that does not fit its declared type |
| `DataLimit` | External data, or an item alone in its batch, exceeded its size bound |
| `ReaderFail` | A source could not be pinned or read within its `to`, was too long or held an invalid row |
| `WriterFail` | A writer failed or reached its `to`, and it is settled that it published nothing |
| `ExceedTol` | A `map` exceeded its tolerated failures |
| `LoopLimit` | A `loop` with `exhausted=fail` used every round |
| `Unexpected` | A result failed an `expect` line or a condition of the host |
| `ChildFailed` | A child graph or a called run ended in failure |
| `ChildRefused` | A called workflow or a unit's run was not accepted |
| `100`–`599` | An HTTP status, by number |

A host contract may declare further names for an action. They must match `error_code`, and they must not repeat a name in this table or in the next.

There is no error for a failed expression, a missing field, an unmatched choice or a wrong type. An admitted program cannot produce one.

### Hard faults

A hard fault ends the run. No retry, handler or tolerance applies to it.

| Fault | Cause |
| --- | --- |
| `RunTimeout` | The run's deadline passed |
| `Cancelled` | An authorized cancellation. The status is `cancelled`. |
| `Revoked` | A grant the run depends on was withdrawn |
| `BudgetSpent` | A counter reached a host limit that the proof does not cover, such as the number of restarts |
| `Indeterminate` | The outcome of a mutation cannot be established |
| `Diverged` | Replay or stored state does not match the record |
| `AssertFailed` | A proved assertion was false at run time |

Naming a hard fault in an `on=` list is `E_ERRORS`. So are `Unexpected` and `Uncertain` on a `retry` or `ratelimit` line, where `*` matches neither. This differs from a language in which a wildcard can catch everything. A program cannot continue past a fault whose consequences it cannot know.

### Propagation

1. An ordinary error is offered to `ratelimit`, then to the retriers, then to the handlers of the state where it happened.
2. The state a handler leads to ends the graph in failure, or supplies a fallback and goes on.
3. A graph that ends in failure raises `ChildFailed` at the state that ran it, with the child's `code` as `origin` and the child's `cause`. In a `map`, it counts as a failed unit.
4. A hard fault in a child graph is a hard fault of the run that holds it. A unit of a `child_run` map and a called run are runs of their own. If one ends as `cancelled`, or as `faulted` with `RunTimeout`, `Revoked` or `BudgetSpent`, its parent sees `ChildFailed` with the name of the fault as `origin`. If it ends with `Indeterminate`, `Diverged` or `AssertFailed`, the parent ends with the same fault, because what the child did is not known.
5. At the root, the run ends as `failed`, with the last `code` and `cause`.

## Durability

### History

A run's **history** is an append-only sequence of records. It begins with the identities of the program, the contract and the checker, and with the input. Each step, observation, intent, outcome, timer, ticket, accepted answer and terminal status is one record, written before anything can depend on it. The [`dag` runtime](#the-dag-runtime) has a looser rule for the time of writing. The run's state is a function of its history and of nothing else.

An implementation may store snapshots and may discard records that a snapshot covers, if replay from the snapshot gives the same state and the same decisions.

### Resume

After a restart, an implementation reads the history, [re-checks admission](#when-the-check-runs), takes exclusive ownership of the run, settles [unresolved effects](#unresolved-effects) and continues. The re-check generates every goal again, compares script digests, decides text and float goals again, and has the kernel check every certificate again. Z3 does not run, because its answer is not trusted without a certificate. A run may resume under another accepted checker identity if a build under that identity admits the same bytes and gives an equal plan digest. Recorded results are used and never requested again. Deadlines, spent attempts, spent rounds and charges keep their values. At most one owner can extend a history.

### Redrive

A redrive continues work that ended in `failed`, `cancelled` or `faulted` on the [`workflow`](#the-workflow-runtime) runtime. A final status never changes, so a redrive starts a **successor run**.

1. The successor has the same program, contract identity and input as its predecessor, and its own identity. `ctx.run.redrives` is one greater. `ctx.run.origin` is the same.
2. It begins with the predecessor's history up to the states that are entered again. Completed states, branches, units and rounds keep their results and are not run again.
3. After `cancelled` or `faulted`, the states that did not complete are entered again.
4. After `failed`, the successor goes back along the recorded path from the exit that failed to the nearest handler edge, and enters again the state whose error took that edge. What followed the edge is dropped. If that error is a `ChildFailed`, the same rule finds the state in each child that failed, and the state outside it is not started afresh.
5. A state that is entered again has the slots it had, with fresh attempts and fresh retry counts. In a `reduce` or a `loop` that is the step or round that did not complete. An operation that had recorded an intent keeps its key and its argument bytes. A `call` whose run ended without success starts another run, which needs the permission of a [repeat](#retry).
6. Every mutation the predecessor left unresolved must first be settled under its key. If the answer is an outcome, the state uses it and sends nothing.
7. The successor has a new deadline of `to` seconds and a new budget.

A redrive is refused with `E_REDRIVE` in each of these cases.

- The run failed without a handler edge, in a failure that the program chose. To change that, change the program or the input and start a new run.
- A mutation other than a report was performed after the handler edge.
- The state to be entered again performed its mutation and then ended in `TaskFailed` or `Unexpected`. The operation has happened, and a repeat would bring the same answer.
- A mutation cannot be settled, and no person has recorded its outcome.

The contract says who may redrive, within how many seconds and how many times. A redrive outside those limits, or of a `succeeded` run, is refused with the same code.

## Runtime profiles

There is one language and one compiler. An admitted program runs on one of two runtimes. The header names the one it is written for, and the host contract names the one it may use. If the two differ, or a state is not allowed in the profile, the program is refused with `E_RUNTIME`. An author can therefore state a need and cannot grant it.

| State | `dag` | `workflow` |
| --- | --- | --- |
| `pass`, `choice`, `succeed`, `fail`, `report_fail`, `observe` | Yes | Yes |
| `http` | Yes | Yes |
| `task` | `mode=req` | Every mode |
| `parallel`, `reduce` | Yes | Yes |
| `map` | `mode=lane` | Every mode |
| `wait`, `ask`, `event`, `loop`, `call` | No | Yes |

Everything else in this specification applies to both: types, proofs, grants, effect rules, budgets, assertions and deadlines.

### The workflow runtime

The `workflow` runtime is for work that outlives a process. A run may wait for a time, a person, an event, a worker or another run. It is suspended while it waits, and [Durability](#durability) applies in full.

### The DAG runtime

The `dag` runtime is for acyclic work at high volume that starts, computes, calls services and ends. Nothing in it waits for a person, an event or a chosen time. The only delays are those of a retry or a rate limit.

Its history may be written later than in the other runtime, under one rule. **Before a mutation or a report is sent, and before the run's result is given to anyone, every earlier record of the run and the intent itself must be durable.** Between those points records may be kept in memory and written in groups.

1. After a crash, a run continues from its last durable record. What came after it is done again. That is only computation, observations and effects that do not mutate, and nobody outside has seen their results.
2. A mutation is settled as [Effects](#effects) requires.
3. Sends that do not mutate may be repeated by a crash, so the checker reserves them once for each start that the contract's restart limit allows.
4. There is no redrive. A caller starts a new run.

### Engine requirements

An engine for either profile must be built like this. The requirements follow the design of the [runtime contract](../velvet-ballistics-MASTER.md) in this repository. They are requirements and not measurements.

1. **Numbers and not names.** The engine executes the plan in the artifact. States, slots, constants and operations are indexes into fixed tables. It reads no source, and it looks up no name while it executes a step.
2. **Hot and cold apart.** What every step needs is kept small and together. Names, source positions, messages and other data for people are stored apart and are not touched by a successful step.
3. **Everything is reserved first.** Admission of a run reserves its slots, stacks, timers, queue places, in-flight operations and history buffers, at the sizes that the checker [proved](#budgets). If one cannot be reserved, the run does not start and the answer is `E_CAPACITY`.
4. **No allocation after that.** Executing a run neither allocates nor frees memory. Space belongs to the run until it ends and is then reused.
5. **Every queue is bounded.** A full queue refuses or suspends. It does not grow, drop or overwrite a record.
6. **One owner.** A run belongs to one shard at a time. No other thread reads or writes its state.
7. **Run until something outside is needed.** Steps that only compute execute one after another without a thread, a task or a context switch for each. Calls to services happen elsewhere and never block the shard.
8. **Work in batches.** The engine takes events, dispatches requests and writes history in bounded batches, at its own pace. An outside event is queued and never handled in place. Group writes must keep the order that [Effects](#effects) and the profile require.
9. **Waiting is free of workers.** A suspended run holds its reserved state and no thread.
10. **Assertions stay on.** Assertions are evaluated in production, and their cost is in the budget.
11. **Tested at both ends.** State is checked before it is written and after it is read. Padding and unused bytes are zero.
12. **No claim without a measurement.** A statement about speed must come with a benchmark that others can repeat, including the program, the profile, the durability setting, the machine, the latency distribution and the number of allocations. A change meant to improve speed shows the numbers before and after.

On the `dag` profile an engine should execute independent branches and units on as many lanes as `conc` and the contract allow, and should join small units into batches before it dispatches them.

### Simulation

A conforming engine must be able to run in a **simulator**, in which time, storage, network, scheduling and randomness all come from one seed. The same seed gives the same history, byte for byte.

The simulator must inject, at every point where they can occur:

- a crash before, during and after each write
- lost, torn and corrupted writes
- lost, late, repeated and reordered answers, callbacks and timers
- a service that fails, hangs or breaks its contract
- full queues and exhausted reserves
- cancellation, revocation and restart.

After each run it checks that the history is allowed by this specification, that no mutation was sent twice without deduplication, that every limit held, and that a simple reference interpreter computes the same result from the same observations. A failure is reported with its seed. Programs that must be refused and inputs that must be rejected are tested as thoroughly as valid ones.

## The host contract

The **host contract** is the trusted half of a deployment. The host writes it, or a tool the host trusts. The author of a program never supplies it, and a checker must obtain it through a channel that the author cannot write to. This specification defines its content. Its file format belongs to the implementation, which must document it, validate it before use, and refuse unknown, missing or repeated parts with `E_CONTRACT`.

| Part | Content |
| --- | --- |
| Identity | Tenant, deployment and the accepted checker identities |
| Runtime | The [profile](#runtime-profiles) the program may use |
| Conditions | What the program must require, ensure and keep. See [Conditions on the program](#conditions-on-the-program). |
| Names | Words added to the [units](#names-and-units), and an assertion density above the least |
| Types | Named types, in the language of [Types](#types), each marked `public`, `sensitive` or `secret`. The input and result types of the root graph. |
| Trigger | The permitted [trigger](#triggers) and how its adapter builds the input |
| Grants | For each operation, the states that may use it, and: the alias, its mode, its capabilities, argument and result types, declared errors, credential alias, origin and methods, path type, limits for `to`, `hb` and `conc`, whether it mutates, whether it permits `Uncertain`, whether it deduplicates as [Effects](#effects) defines it, any statuses outside 200-299 that it takes as answers with their body types, any response headers it maps to fields of the result, and whether undeclared members of its data are dropped or refused |
| Flows | For each `flow` alias, the deployment it names and the modes allowed |
| People and events | For each `role`, who may answer, the answer type and whether it may see sensitive values. For each event alias, the source, payload type, keeping time and greatest count. |
| Permissions | The states that may observe `time`, `uuid` or `random`, the loops that may use `exhausted=return`, and the composite states that may [repeat](#retry) effects |
| Error codes | The codes that `fail` may declare in public |
| Limits | The ceilings in the next table |
| Redrive | Who, how soon and how often |

### Limits

| Limit | Limit |
| --- | --- |
| Source bytes | Physical sends |
| Checker fuel and solver resource | Adapter operations, lookups included |
| Work units for a run | Child runs |
| `max_bytes` | Bytes of output |
| Memory | The run's deadline |
| Concurrent lanes | Loop rounds |
| Operations in progress | Restarts of a run |
| History records | Work and time for cleanup |
| History bytes | Accepted events |
| Kept events | Longest service-requested delay |
| Retention of sensitive data | |

Every limit must be present. Zero disables the resource.

### Grants

1. An operation is matched as a whole against one grant for its state. Parts of two grants never combine. No match is `E_GRANT`.
2. A grant for a state that does not exist, or that the program does not use, is `E_GRANT` too, so the contract and the program describe the same thing.
3. Authority is checked when an operation is dispatched, when its result arrives and when a run resumes.
4. A grant says the states it is for, as `graph.state`, or says that any state may use it. It must say one.
5. For data from a service, source, event or person, the grant says `drop` or `refuse`, and must say one. With `drop`, undeclared members are removed before decoding, and their number and first 16 names are recorded. Missing or wrong members are refused. Run input and `parse_json` always refuse.

### Conditions on the program

The easiest way past a proof is to weaken what is proved. These parts of the contract are therefore out of the author's reach.

1. **Root conditions.** The contract may state `requires` and `ensures` conditions for the root graph, in the language of [assertions](#assertions). Its `requires` is tested on the input at the start of a run and is then a premise. Every success of the root must prove its `ensures`. If one cannot be proved, the program is refused with `E_ASSERT`. The program's own lines add to these and replace none.
2. **Operation conditions.** A grant may state a condition over `args`, which the program must prove before it uses the operation. It may state one over `args` and `res`, which the runtime tests as it does an `expect`.
3. **Kept assertions.** The contract may list assertions that a person has approved, each by graph, state, line kind and text. The program must contain every one, or it is refused with `E_RATCHET`. An author can add assertions and cannot quietly remove one.
4. **Whole input.** The contract may permit the program to refuse some of the input that it allows. Without that permission it is `E_NARROW`.
5. **Separate hands.** The author of a program must not be able to write, approve or select its contract. A model may draft a contract. A person approves it, and the host records who did. A change to the contract and a change to the program each need their own [approval](#approval).

### Public data

Everyone who can read the history of a run can read every value of a `public` type in it. A host type is marked `public`, `sensitive` or `secret`. A program that uses a `secret` type anywhere is refused with `E_SECRET`. Secrets reach a service only through a credential alias, which the adapter resolves. Programs cannot read a secret, test it, measure it or learn whether it exists.

### Sensitive data

A program may hold `sensitive` values, and what is computed from one is sensitive too. A sensitive value may reach only an argument, question, report or result that the contract marks as accepting it, else the program is refused with `E_SECRET`. It never reaches a `cause`, an event `key`, a path or a run name. A condition may read one, and the path taken is then visible, which is a stated limit. The engine encrypts sensitive values in the history under a key of the run, and shows them only to the roles that the contract names. Diagnostics never hold them. The contract gives a retention time. After it, or after an authorized erasure of a finished run, the key is destroyed. Public values, statuses and digests stay. The run can then be neither replayed nor redriven.

### Program identity

A **deployment** binds five things.

1. The canonical source bytes.
2. The host contract.
3. The checker identity.
4. The adapter and worker identities that the contract names.
5. The [evidence](#evidence).

Identity is by bytes. Two programs that mean the same and differ in one byte are different programs, and approval of one is not approval of the other. Changing any of the five makes a new deployment. Approval is not one of the five. See [Approval](#approval). A run is pinned to the deployment it started with. A host may point an alias at a new deployment. Runs that have started do not move.

### Approval

An **approval** is a separate record signed by the host. It holds the digest of the canonical source, the digest of the contract, who approved and when. A program is built first and approved after. Approval changes neither digest, so the built artifact stays valid. A start or redrive without a matching approval is refused with `E_APPROVAL`. Withdrawing an approval stops later starts and redrives. It does not stop runs in progress.

## Verification

A program runs only if a checker has proved that it cannot go wrong in the ways listed here. The proof is made for every input that the types allow, not for samples.

### Admission

The checker applies these phases in order. The first phase that fails decides the [diagnostic](#diagnostics).

| Phase | Decides | By |
| --- | --- | --- |
| 0. Framing | Bytes in the file and on a line, encoding, edition, checker identity and the parts of the [host contract](#the-host-contract), which are refused with `E_CONTRACT` | Checker |
| 1. Grammar | The file as a [loose text](#canonical-form) matches `SourceFile`. The other source limits, duplicates, names and single claims. | Checker |
| 2. Structure | Targets, acyclic graphs, ownership, reachability, handlers, assertion density and [canonical form](#canonical-form) | Checker |
| 3. Data | Scope, types, bounds, units (`E_UNIT`), records, patterns, `uses`, `sets`, unused names and `case` coverage | Checker |
| 4. Authority | Grants, capabilities, triggers, tokens, repeats, error lists and public data | Checker |
| 5. Proof | Every [verification condition](#verification-conditions) | Z3 and the [kernel](#certificates) at build. Later checks use the kernel alone, on goals the checker generates. |
| 6. Evidence | The plan to be run is the program that was checked | Checker |
| 7. Start | The input fits its effective type. Grants are still in force. Capacity is available. A matching [approval](#approval) exists. | Runtime |

In phase 7 an input that does not fit is `E_INPUT`, a withdrawn grant is `E_REVOKED`, missing capacity is `E_CAPACITY`, and no matching approval is `E_APPROVAL`. In each case no run starts.

Phases 0–6 depend only on the canonical source, the contract and the checker identity, apart from the [rules about comments](#comments).

### Verification conditions

The checker visits every state once, in [canonical order](#canonical-form), with the facts that hold on entry. Where edges meet it [merges](#merging-facts) their facts, so the work grows with the size of the program and not with the number of paths. At each point below it emits one **goal**: a set of premises and a conclusion. A conclusion with `&&` at the top is one goal for each side.

| Condition | Goal at each place | Refusal |
| --- | --- | --- |
| Overflow | The result of every integer operation is an `int`. The result of every float operation is finite. | `E_OVERFLOW` |
| Division | Every divisor is not zero. The remainder of every `div_exact` is zero, which is `E_RANGE`. | `E_DIV_ZERO` |
| Index | `0 <= i < len(xs)` for every `xs[i]` and `set_at` | `E_INDEX` |
| Operand | The "Must be proved" column of every other built-in | `E_RANGE` |
| Type | Every value is in the type of the place that receives it: an annotated slot or read, an argument, an input, a result, a `check` and a configured limit | `E_RANGE` |
| Merge | Where paths meet, the slot names agree and the types are compatible, which the checker decides from the types | `E_JOIN` |
| Exhaustiveness | Every alternative that the type of a `case` subject allows has an arm. The checker decides this from the type. | `E_CASE` |
| Liveness | The `requires` and the input type of each graph can hold together. Every route of a `choice`, each side of a conditional and every `ok` line after its `expect` lines can be reached. | `E_DEAD` |
| Size | Every value, intermediate ones included, fits `max_bytes` | `E_LIMIT` |
| Count | Every list fits `max_items`. Every window fits `conc`. | `E_LIMIT` |
| Time limits | `hb < to`, and every limit is within its ceiling | `E_TIMEOUT` |
| Budget | The [worst case](#budgets) of each resource is within the contract's limit | `E_WORK` |
| Termination | Every loop and reduce has a counter that starts at its ceiling and falls by one each round | `E_UNPROVED` |
| Assertion | Every `requires` at each state that runs the graph, every `ensures` at each success, every `assert` and the negation of every `never` at its state, and every condition of the host | `E_ASSERT` |
| Substance | Each assertion can be false for some values of the kinds it reads | `E_VACUOUS` |
| Whole input | Every input that the host allows is in the root's effective input type and meets its `requires` | `E_NARROW` |

There is no goal for arithmetic that an author believes cannot happen. If the facts do not rule it out, the program must.

### Symbolic values

The checker represents each value by the symbols that matter for the goals.

| Value | Symbols and facts |
| --- | --- |
| `int`, `instant` | One integer variable with the bounds of its type |
| `bool` | One Boolean variable |
| A join of literals | One integer variable that ranges over the sorted literals |
| `string`, `bytes` | One integer variable for the byte length. The text itself is represented by a regular language that contains it. |
| `float` | An interval of binary64 endpoints. It has no solver variable. |
| record, tuple | The symbols of each member |
| `list`, `dict` | One integer variable for the length, and the symbols of one arbitrary item |
| `option`, `result`, `variant` | One integer variable for the alternative, and the symbols of each payload |

1. Two reads of one immutable value have the same symbols, also after it is copied into a slot, a field or an argument. The same expression on the same values has the same symbols, and `==` on a value and itself is true. Two calls of a service have different symbols. So do two items of a list: `xs[i]`, `xs[j]`, `first(xs)` and the item that a macro binds each have symbols of their own, which share only the facts that hold of every item. Only the same index expression gives the same symbols. The distinct texts of all literals in one script are numbered together in sorted order, so that joins of literals can be compared.
2. The result of a service, a source, a person or a child graph is an arbitrary value of its declared type. The only other premises are the `expect` lines that were tested, the conditions that the host contract gives for the operation, and the `ensures` lines that were proved. Two more come from the execution rules of [`map`](#map): a collected result has one item for each unit, so at most `max_items`, and exactly the length of `items value` if there is no batcher. A batch has from 1 to its `max_items` items.
3. A child graph is checked once, for an arbitrary value of its input type that meets its `requires`. At the state that runs it, the checker uses its result type and its `ensures`. For a `reduce` or `loop` it also uses the constants between which each integer of the result differs from the integer that the child received as `carry`, where such constants can be proved in the child.

**Conditions.** On each route, in each arm, and in each operand that a guard protects, the guard is a premise and so are the negations of the earlier guards. An `err` line carries the facts that held when the state was entered, and nothing about the operation.

**Arithmetic outside the logic.** A product of two variables becomes a fresh variable between the least and greatest products of their bounds. Division by a constant becomes a fresh quotient and remainder with the defining equations. Division by a variable becomes a fresh quotient and remainder, where the quotient has the sign that the operands give and is no larger than the dividend, or one away from zero for a rounding away from it. These replace an exact value by a range that contains it. They can cause a refusal and never an acceptance that is wrong.

**Floating point.** Goals about `float` values are decided by interval arithmetic with the exact rounding of binary64. They are not sent to Z3. A guard that compares a `float` with a constant narrows the interval where the guard holds. For a total of `k` floats of magnitude at most `m`, every partial total has a magnitude of at most `k·m·(1+2⁻³²)`, for `k` up to 2²⁰. A longer one is `E_RANGE`.

**Text.** A goal that a text is in a type is two goals. One compares byte lengths. The other asks whether the regular language that represents the text is included in the type's patterns and literals, and it is decided by automata. A literal represents itself, `decimal` represents its spelling, `concat` joins languages, and a built-in without a rule represents every text within its length. A guard that is `matches`, or that compares a text with a literal, narrows the language where it holds.

**Guards on text and floats.** A guard built with `!`, `&&` and `||` narrows a language or an interval by complement, intersection and union. A part that says nothing about the value leaves it as it was. If a route leaves a language or an interval empty, the route is dead, and it is `E_DEAD`. In a script, each test on text or floats is a Boolean variable, fixed to true or false where the language or interval decides it.

**Other tests.** A test that none of these rules can express, such as `contains`, becomes a fresh Boolean variable. The same test on the same values has the same variable.

### Facts about results

These are the facts that a checker uses about the result `r` of a macro or a built-in function. It uses no others, so that two checkers accept the same programs. `n` is `len(xs)`, `p`, `q` and `u` are the byte lengths of the first, second and third text, `k` is the last integer operand, and `|r|` is the length of `r` in bytes. Where a product has two unknown factors, the rule for [arithmetic outside the logic](#symbolic-values) applies. "Item facts" are the type, bounds and lengths known of every item.

| Expression | Facts |
| --- | --- |
| `filter`, `partition`, `unique`, `distinct_by` | At most `n` items, and at least one if `n >= 1`, which `filter` does not promise. Item facts are kept. After `filter(x,p)`, `p` holds of every item. Chunks have 1 to `k` items. If `k` is a literal, there are `⌈n/k⌉` chunks. |
| `map`, `enumerate` | `n` items. The item is the body at an arbitrary item. `index` is in `0..n-1`. |
| `flat_map`, `flatten` | From `n` times the least inner length to `n` times the greatest. Item facts of the inner lists are kept. |
| `sort`, `sort_by`, `sort_desc_by`, `reverse` | `n` items. Item facts are kept. |
| `all`, `exists`, `exists_one` | `bool`. Where `xs.all(x,p)` is true, or `xs.exists(x,!p)` is false, `p` holds of every item of `xs`. |
| `count` | `0..n` |
| `group_by` | At most `n` entries, and at least one if `n >= 1`. Each list has 1 to `n` items. Item facts are kept. |
| `min_by`, `max_by`, `first`, `last` | `some` exactly if `n >= 1`. The payload has the item facts. |
| `get(xs,i)`, `only`, `index_of` | `some` exactly if `0 <= i < n`; exactly if `n == 1`; with a payload in `0..n-1` |
| `append`, `extend`, `set_at`, `zip` | `n+1`, the sum of the lengths, `n`, and the lesser length. An item fact is kept if it holds of everything that went in. |
| `slice(xs,lo,hi)` | `max(0,min(hi,n)-max(lo,0))` items. Item facts are kept. |
| `range(lo,hi,step)` | With a literal `step`, exactly `max(0,⌈(hi-lo)/step⌉)` items. Otherwise at most `abs(hi-lo)`. Every item lies from `lo` to `hi`, and does not equal `hi`. |
| `sum` of `int` | With every item in `a..b`, from `n·a` to `n·b`. Partial totals lie between `min(0,n·a)` and `max(0,n·b)`. |
| `min_of`, `max_of`, `average` | `some` exactly if `n >= 1`. The payload is between the least and the greatest item, and for `average` the interval is rounded outward. |
| `get(d,k)`, `has`, `keys`, `values`, `entries` | `get` is `some` exactly if `has` is true. The lists have `len(d)` items. |
| `from_entries`, `put`, `without`, `to_dict` | At most `n` entries; `len(d)` or one more; `len(d)` or one fewer; the number of fields |
| `merge` of dictionaries | From the greater length to the sum of the lengths |
| `check`, `as`, `or_default` | `check` keeps the facts of `e`. The payload of `as` has the facts of `e` and those of `U`. `or_default` is the payload or `e`, one case each. |
| `abs`, `min`, `max`, `clamp`, `seconds_between`, `add_seconds`, `epoch_seconds`, `from_epoch` | Exact, by cases |
| `bare(x)` | Exact: the result equals `x`, with no unit |
| `%`, `div_floor`, `div_ceil`, `div_exact` | As [arithmetic outside the logic](#symbolic-values) says |
| `pow(a,b)` | Exact for literals. Otherwise `0..M` if `a >= 0` and `-M..M` if not, where `M` is the greatest magnitude of `a`, at least 1, to the greatest `b`. |
| `sqrt`, `to_float`, `floor`, `ceil`, `round`, `round_to` | The function at both ends of the interval. Each is monotonic. |
| `parse_int`, `parse_float`, `mix` | The range of the result type |
| `concat`, `format` | `\|r\|` is the sum of the parts. An `int` has 1–20 bytes and a `bool` 4–5. |
| `join(xs,sep)` | `\|r\|` is at most `n` times the longest item, plus `n` times `q` |
| `text_len`, `bytes_len` | From `⌈p/4⌉` to `p`; exactly `p` |
| `substring`, `trim`, `squeeze`, `before`, `after` | `\|r\|` is at most `p` |
| `upper`, `lower`, `uri_component`, `uri_text` | `\|r\|` is at most `3p` |
| `pad_left`, `pad_right` | `\|r\|` is from `p` to `p+4k` |
| `replace`, `replace_matches` | `\|r\|` is at most `p+u·min(k,p)` |
| `split`, `split_text`, `split_matches` | From 1 to `p+1` items, each of at most `p` bytes |
| `find_all` | At most `min(k,p)` items, with `0 <= start < end <= p` and a text of at most `p` bytes |
| `utf8`, `text`, `encode64`, `hex` | `\|r\|` is `p`, `p`, `4·⌈p/3⌉` and `2p` |
| `decode64`, `unhex`, `uri_decode` | `\|r\|` is at most `3·⌊p/4⌋`, exactly half of `p`, and at most `p` |
| `hash` | `\|r\|` is 32, 40, 64, 96 or 128, by algorithm |
| `decimal`, `radix`, `fixed`, `float_text`, `instant_text` | The length in the function's own table |
| `to_json` | `\|r\|` is at most the longest [JSON form](#encoding-json) of any value of the type |
| `parse_json(s,#T)` | The payload of `ok` is an arbitrary value of `T` |
| `date_parts` | `month` in 1..12, `day` in 1..31, `hour` in 0..23, `minute` and `second` in 0..59, `weekday` in 0..6, `year` in 1..9999 |
| `is_some`, `is_ok`, `kind` | Decided by the alternative |

### Merging facts

A state with one incoming edge keeps every fact of that edge. At a state with several, each slot gets fresh symbols, and the checker finds what is known about them in this order.

1. **Ranges.** Each integer, length and interval gets the least lower bound and the greatest upper bound that any edge gives. A language becomes the union of the languages.
2. **Shared facts.** Each fact known on any edge is a candidate, in the order of the edges and then in the order in which the facts arose. Slots in it are replaced by the fresh symbols. It is kept if a goal proves it on every other edge. Otherwise it is dropped.

A dropped fact is not an error in itself. A later goal that needed it fails, and the author adds an `assert` in the states before the meeting point, a `choice` after it, or an annotation.

### Accumulators and carries

A fold, a `reduce` and a `loop` need a fact that holds before every round. The checker finds it in a fixed way. It tries these rules in order for each integer, length, list and text that the accumulator holds. A `bool`, and an alternative of a join, needs no rule, because it can only have the values of its type.

1. **Claimed.** If the seed is `check(e,#T)`, the accumulator has type `T`. For a `loop` or `reduce` it has the declared type of `carry`. The goals are that the seed is in `T` and that the body maps `T` into `T`.
2. **Counted.** Let `k` be the number of rounds done. If the body adds to the value an amount that the facts put between constants `a` and `b`, for an arbitrary item and an arbitrary value of the accumulator's [kind form](#typing), then the value is between `seed + k·a` and `seed + k·b`, with `k` at most the greatest number of rounds less one when a round begins. The goal is the same as in rule 1, with this fact as a further premise. The same rule applies to the byte length of a text and to the length of a list or dictionary. Whatever holds of the seed's items and of every item that the body adds holds of every item.
3. **Floating point.** A `float` uses rule 1 only.

If no rule succeeds, the program is refused with `E_UNPROVED`. The author can supply a tighter type with `check`, change the computation or clamp the value.

For example, `foldl(xs,0,total,x,total+x.score)` with at most 100 scores in 0..100 satisfies rule 2 with `a = 0` and `b = 100`. The total is within 0..10000, and no sample was run to learn that.

### Maps of any size

A `map` is checked with one arbitrary item at an arbitrary position. Its obligations do not grow with the number of items. The checker relies on these facts, which the execution rules for [`map`](#map) establish and a runtime must preserve.

- Each item is in exactly one unit, and units are in order.
- The units are at all times divided into not started, in progress and recorded.
- In progress never exceeds `conc`. A unit frees its place when its outcome is recorded, and it does not wait for earlier units.
- Outcomes are recorded in any order. Results are kept by position, so `res` and what a writer publishes are in item order.
- Tolerance is decided at each recorded outcome, in recorded order, and replayed.
- The failure count is the sum over the recorded outcomes.

### Budgets

The checker computes an upper bound for each resource in the contract's limits, in exact integers. It uses proved maxima for every length, count and computed limit. The comparison with the contract is a goal like any other.

| Construct | Additive resources, such as work, sends and history | Resources held at once, such as memory and lanes |
| --- | --- | --- |
| Sequence | The sum | The largest step, with everything still live |
| `choice` and handlers | The guards, then the costliest route | The largest route |
| An effect | One attempt times `max_sends`, with waits at their longest, including jitter and any delay the service asks for, heartbeats and lookups | One attempt, held until it is settled |
| `parallel` | The sum of the branches and the join. A cancelled branch counts in full. | The sum of the branches, with the join, until each branch is settled or cancelled |
| `map` | Reading, `max_items` times selection and processing, and writing | `conc` times one unit, with every result kept by position, up to `max_items` |
| `reduce`, `loop` | Rounds times one round | One round |
| A repeat | The whole operation times one plus the sum of `max` | One operation |

Cleanup, cancellation and the final record have a reserve that nothing else may use.

### The logic

Every goal sent to Z3 is a closed script in the SMT-LIB 2.6 language. Its logic is `QF_LIA`: quantifier-free linear arithmetic over the integers, with Boolean structure. The checker eliminates lists, records, text, floats and products as [described](#symbolic-values) before it writes the script. Validity in this logic is decidable.

To prove a conclusion, the script asserts the premises and the negation of the conclusion.

| Goal | Accepted answer | Meaning |
| --- | --- | --- |
| Proof | `unsat` | No value breaks the conclusion |
| Liveness, and the substance of an assertion | `sat` | Some value reaches the route, or makes the assertion false |

A liveness goal is asked about ranges that contain the exact values. It can miss a dead route or an empty assertion and never refuses a good one.

Every other answer refuses the program. That includes `unknown`, a resource limit, a crash, no answer and output that is not exactly one of the two words. For a proof goal, `sat` refuses with the code of its condition and may give a counterexample. `unknown` refuses with `E_UNPROVED`.

Premises that contradict each other prove anything. That is why [liveness](#verification-conditions) is asked where an author could introduce a contradiction: in a `requires`, a condition or an `expect`. Without it, `expect cond=(res.count<0)` on a count would make every claim after it provable.

### Certificates

Z3 is a large program, so its word is not enough. For every goal the compiler also makes a **certificate**, and a small program called the **kernel** checks it.

| Answer | Certificate |
| --- | --- |
| `unsat` | A finite tree. Each inner node splits on a Boolean variable or a linear inequality of the script, or on `x <= k` and `x >= k+1` for an integer `x`. Each leaf lists a whole-number weight for each premise, written as `e <= 0` or `e == 0`. A weight on an inequality must not be negative. The premises of that leaf, each multiplied by its weight and added up, give `0 <= -1`. |
| `sat` | A value for every variable of the script |

1. The kernel reads a script and its certificate, does exact integer arithmetic and answers yes or no. It does not search and shares no code with Z3.
2. At build, a goal is proved only when Z3 gives the accepted answer and the kernel accepts the certificate. At every later check, the kernel alone must accept the recorded certificate. A missing or refused certificate is `E_UNPROVED` at build and `E_EVIDENCE` later.
3. A tree always exists, because every variable in a script has finite bounds, which the script states. One larger than the checker fuel allows is `E_UNPROVED`. How the compiler finds a tree is not specified, because the kernel does not trust it. The method must be deterministic, and it is part of the checker identity.
4. Goals about text and floats are decided without Z3 and have no certificate. The kernel contains a second implementation of both decisions and repeats them. The two must agree.

The kernel does not check that the goals are the right ones. The part of the checker that reads the source and generates the goals remains [trusted](#what-the-guarantee-does-not-cover).

### Determinism

The same program, contract and checker identity give the same verdict everywhere. These rules make that so.

1. **Checker identity.** The checker identity is a record of the edition, the version and build digest of the checker and of the kernel, the exact Z3 version and the digest of the Z3 binary. Changing any of them makes a new identity. A host lists the identities it accepts.
2. **Scripts.** The goals, their order, the names of their symbols and the bytes of their scripts are functions of the canonical source and the contract.
3. **Process.** Each goal runs in a new solver process with no state from another goal. The process has no network, no files and one thread.
4. **Options.** Every script begins with these lines.

   ```text
   (set-option :auto_config false)
   (set-option :smt.random_seed 0)
   (set-option :sat.random_seed 0)
   (set-option :parallel.enable false)
   (set-option :timeout 4294967295)
   (set-option :rlimit 20000000)
   (set-logic QF_LIA)
   ```

   The script then declares its symbols, asserts the premises and the negated conclusion, and ends with one `(check-sat)`. The values for a `sat` certificate come from a second script, which adds `(set-option :produce-models true)` and asks for every variable. Its output is not trusted and decides nothing by itself.

5. **Resource limit.** The solver is stopped by `rlimit`, which counts its own steps and not time. The same binary with the same script is expected to spend the same count everywhere. The build records it. Later checks run no solver and do not compare it. The timeout value above turns the wall-clock timeout off. If a watchdog ends the process because of elapsed time, there is no verdict, and the program is not admitted until the check is run again.
6. **Fuel.** The checker counts its own steps, goals and bytes against the contract's checker fuel. Running out is `E_UNPROVED`.

### Evidence

A successful check produces a record.

| Field | Content |
| --- | --- |
| Identities | Digests of the canonical source and the contract, and the checker identity |
| Goals | For each goal in order: its condition, its place in the source, the digest of its script, the answer and the `rlimit` count spent at build, and the [certificate](#certificates) |
| Budgets | The proved worst case of every resource |
| Assertions | For each graph, the number of redundant assertions, which the declared types alone imply, and the number of other assertions. These are not findings and do not change the exit code. |
| Plan | The digest of the checked program in the form that the runtime executes |

Evidence records a check. It is not permission to skip one.

### When the check runs

The complete check, phases 0–6, runs at each of these points.

1. When a deployment is created.
2. Before every start of a run.
3. Before every resume and every redrive.

At point 1, Z3 runs and its answers are recorded with the certificates. At points 2 and 3 the checker generates every goal again, compares the scripts' digests with the evidence, decides the text and float goals again and has the kernel check every certificate again. Z3 does not run, because its answer is not trusted without a certificate. Any difference is `E_EVIDENCE`, and nothing runs. An implementation may keep the result of a check in memory for the life of the process that made it, if the source, the contract and the checker are the very bytes that process checked and nothing outside it can write to them. It must not accept a stored result from a disk, a network or another process. A resume may use another accepted checker identity if a build under that identity admits the same bytes and gives an equal plan digest. The evidence of that build is then the one compared.

### Diagnostics

A refusal produces findings on the standard output. Each is one JSON object on one line, in ASCII, of at most 1,024 bytes, with these keys in this order.

```json
{"edition":"1.6","code":"E_DIV_ZERO","at":"main.calculate","line":12,"column":34,"field":"out","rule":"divisor","need":"in.divisor!=0","fix":"add_guard"}
```

| Key | Content |
| --- | --- |
| `code` | A code of [Appendix C](#appendix-c-diagnostic-codes) |
| `at` | The graph and the state |
| `line`, `column` | The place in the file as written, in bytes, counted from one |
| `field`, `rule` | The field and the rule it breaks |
| `need` | The fact that must hold there, as a Flow expression or type |
| `fix` | The kind of edit that can supply it, from the table below |

An unknown part is `"-"`. The first failing phase decides. Its findings are listed by position and then by code, and at most 64 of them. A counterexample, if the host has allowed a channel for it, is a value of the graph's input type, with every sensitive value left out.

| `fix` | The author may |
| --- | --- |
| `correct` | Correct the text, name or reference |
| `format` | Run `flow fmt` |
| `rename` | Choose a name that obeys the rule |
| `split` | Divide a line, an expression or a graph |
| `add_guard` | Test the condition before this point, with a `choice`, a conditional or a `case` |
| `add_bound` | Write or tighten a type |
| `add_handler` | Say what happens in this case |
| `add_assertion` | State more about the graph, with substance |
| `restore` | Put back what was removed |
| `remove` | Delete the unused part |
| `reduce` | Do less work, or reserve less |
| `fit_contract` | Change the program to fit the contract. The contract is not the author's to change. |
| `ask_host` | Nothing. Stop and report. |

A diagnostic never contains a text literal of the source, input data, a secret or a sensitive value. It never offers to widen a limit, to weaken an assertion or to remove an obligation, and a checker never edits a program.

## The compiler

`flow` is the command that compiles Flow. An engine executes only what `flow build` has written, and there is no second path. A tool, an editor or a model that wants to run a program must satisfy the compiler first.

| Command | Does |
| --- | --- |
| `flow fmt FILE` | Writes the [canonical form](#canonical-form) of a loose text to the standard output |
| `flow contract CONTRACT` | Validates the format of the [host contract](#the-host-contract) and refuses unknown, missing or repeated parts with `E_CONTRACT`. Does nothing else. |
| `flow check FILE --contract CONTRACT` | Applies phases 0–6 of [admission](#admission) and writes findings and the assertion counts. Produces nothing that can run. |
| `flow build FILE --contract CONTRACT --out ARTIFACT` | Applies the same phases and writes the same findings and assertion counts. On success it writes the artifact. |
| `flow verify ARTIFACT --contract CONTRACT` | Makes the check again from the source inside the artifact, as an engine does before a run. It runs the kernel, not Z3. |
| `flow explain CODE` | Prints the rule behind a code and a program that breaks it |

| Exit code | Meaning |
| ---: | --- |
| 0 | Accepted. For `fmt` and `explain`, done. |
| 1 | Refused. Findings are on the standard output. |
| 2 | The command line is wrong |
| 3 | A file or the contract is missing, unreadable or not valid, including a contract refused with `E_CONTRACT` |
| 4 | No verdict. The solver, the kernel or the machine failed. |

1. An **artifact** holds the canonical source, the digests of the contract and the checker identity, the plan and the [evidence](#evidence). It is written whole or not at all. Any exit code but 0 leaves no artifact.
2. The commands take the arguments in the table and no others. No option, environment variable or configuration file skips a phase, accepts an unproved goal or changes a severity. Exit code 4 is not a pass.
3. The contract is an argument because the host chooses it. An engine uses its own copy, so a program built against another contract is refused with `E_EVIDENCE`.
4. A program can be checked and built before anyone approves it. It runs only after the host has approved its exact bytes, as [The host contract](#the-host-contract) requires.
5. A result depends only on the bytes of the source, the contract and the checker. The same input gives the same output, byte for byte.

[Appendix K](#appendix-k-instructions-for-an-agent) is the loop that an automated author follows.

## Strictness

This chapter collects what stops an author from getting a program past the rules without obeying them. The author is assumed to be capable, fast and indifferent to intent, as a language model may be.

1. **The grammar is closed.** Every byte of a program is matched by a production. An unknown word, field, option or function is an error. There is no extension point, plug-in, include or pragma.
2. **There are no suppressions.** No annotation, comment, flag, option or environment variable turns off a check, lowers its severity or marks something as trusted. An `allow`, `ignore`, `assume`, `unsafe`, `any` or `todo` does not exist in the language.
3. **There are no warnings.** A program is admitted or refused. Style, size, names and dead weight are rules like any other.
4. **A claim is an obligation.** Types on reads and writes, `check`, `sets` and assertions are things the checker must prove. Nothing the author writes becomes a premise without a proof or, for `expect`, a test at run time.
5. **No default grants anything.** What is not used says `none`. An absent grant, an absent limit or an absent answer is a refusal. Data defaults can only choose a value the host allows.
6. **Narrowing only.** A source type is met with the host's type. No syntax joins a source type to a host type, so no program can widen its input, its result or a service's contract.
7. **The author supplies one file.** The contract, grants, limits, credentials, checker identity and evidence come from the host. A program cannot name, include or influence them. Evidence that comes with a program is ignored.
8. **Exact bytes.** Approval is for the canonical source bytes and the contract's digest. Any change, however small, to either needs approval again and a check again.
9. **Checked again, every time.** The check runs before every start, resume and redrive. Z3 does not run again, but the kernel checks every certificate. A stored verdict is never enough.
10. **Nothing runs without passing.** There is no mode, environment or entry point that executes a program that has not been admitted under its contract. That includes test runs, previews and dry runs.
11. **Doubt refuses.** An unknown answer, a limit, a missing file or a mismatch is a refusal. There is no fallback to a weaker check.
12. **Every path is covered.** Errors must have handlers and `case` must cover every alternative. A route that the checker can show to be dead is an error. Since [liveness](#the-logic) is asked about ranges, a dead route can escape it.
13. **Effects are visible.** Everything that leaves the run is a state of its own, with its capabilities written out. An expression cannot perform an effect.
14. **Silence is detected.** `uses` and `sets` must match exactly, and every slot, type and constant must be read, so a forgotten value is an error. An input field that no state reads is not an error. It shows in the `uses` lists.
15. **Diagnostics do not teach evasion.** A finding gives the missing fact and the kind of edit that can supply it. It never offers a way to remove the rule.
16. **Contracts are out of reach.** Conditions, approved assertions and the whole input come from the [host contract](#conditions-on-the-program). Weakening what is proved is refused like failing to prove it.
17. **Two checkers.** A proof counts when Z3 finds it at build and the [kernel](#certificates) confirms it at build and at every later check.

### What the guarantee covers

If a program is admitted and the runtime, the adapters and the host meet their obligations, then for every input of the effective type:

- every expression yields a value of its type, with no overflow, division by zero, bad index or missing case
- every run ends in a final status, within its deadline and its proved budget
- every operation the run performs is one that the contract grants at that state
- a mutation is sent again only under the same key with deduplication, after it is known to have had no effect, or as a repeat that the contract permits
- every ordinary error is handled, or ends the graph that had it.

### What the guarantee does not cover

- **Intent.** The checker proves that a program is safe under its contract. It does not prove that the program does what someone wanted. A program that returns `"declined"` for every request can be admitted. A stronger contract narrows this gap. Review closes more of it.
- **Sensitive values in conditions.** A condition may read a sensitive value. The path taken may then reveal it, and nothing in the guarantee hides that.
- **Weak assertions.** The density rules count claims and refuse empty and repeated ones. They cannot tell a useful claim from one that restates a type. Root conditions, kept assertions and review do that.
- **Refusal by failure.** A program may send any input to a `fail` state, with a code that the contract lists. `E_NARROW` covers types and `requires` only. A host that wants an answer for some input must say so in a root `ensures`, and limit the codes.
- **A weak contract.** If the host grants too much or declares a type that is too wide, the checker enforces the host's mistake.
- **The world outside.** A service can break its contract, a person can answer wrongly and a credential can be stolen. Responses are checked against their types and not against the truth.
- **The trusted base.** The guarantee rests on the part of the checker that generates goals, on the kernel, on the runtime, on the adapters and on the machines they run on. An error in one of them can break it. An error in Z3 alone cannot, for the goals that have certificates, because the kernel checks each one at build and again at every later check. Re-checking detects changed files and does not detect an error in the checker itself.
- **Success.** A proof of termination does not promise a good result or a fast one. A run may end in `Timeout`.
- **Physical side channels.** Timing, power and shared hardware are outside this specification.

## Conformance

### Checkers

A conforming checker:

1. admits a program only if it satisfies every rule of this specification under the given contract
2. refuses every other program with the code that this specification assigns, apart from the freedom in [What an implementation chooses](#what-an-implementation-chooses)
3. generates the goals of [Verification](#verification-conditions), sends them at build to the Z3 build in its identity under the rules of [Determinism](#determinism), accepts only the stated answers, and at every later check has the kernel check every certificate without Z3
4. has no option that accepts a program it would otherwise refuse
5. names the edition it implements and refuses every other
6. offers the commands, findings and exit codes of [The compiler](#the-compiler).

A tool that checks some phases and not others must say so, and must not call its result admission.

### Runtimes

A conforming runtime:

1. executes only admitted programs and runs the check at the [required points](#when-the-check-runs)
2. follows [Execution](#execution), [Effects](#effects), [Errors](#errors) and [Durability](#durability) exactly
3. validates all external data against its declared type before the program can see it
4. enforces every limit while running, even though the checker has proved it
5. preserves the order of `map` results and the facts in [Maps of any size](#maps-of-any-size)
6. dispatches no effect before its intent is recorded, and no mutation before that record is durable
7. names the [profiles](#runtime-profiles) it implements and refuses programs for the others
8. meets the [engine requirements](#engine-requirements) and passes [simulation](#simulation).

### Hosts

A conforming host keeps the contract where the author cannot write it, has a person [approve](#approval) each program with a record the host signs, authenticates people, workers and event sources, and protects stored histories from change.

### What an implementation chooses

This specification fixes what a program means, and when it is right. It leaves the following to an implementation, which must document each choice. A change to one that affects a verdict changes the checker identity.

| Choice | What may differ between two conforming tools |
| --- | --- |
| The file format of the [host contract](#the-host-contract) | A contract for one tool must be converted for another |
| The bytes of an [artifact](#the-compiler), a plan, a history and [evidence](#evidence) | Each belongs to the identity that made it. None is exchanged. |
| The text of the [scripts](#the-logic) and the search for [certificates](#certificates) | Whether a hard goal is proved within the limits, or is `E_UNPROVED` |
| The bytes of memory and history that the engine needs for each construct | Whether a program near its limit is `E_WORK`. The [rules for adding them up](#budgets) are fixed. |
| The steps that checker fuel counts | Whether a very large program is `E_UNPROVED` |

Two conforming checkers that both admit a program agree on its meaning. Two that give different verdicts must differ for a reason in this table, and then one of them refuses with `E_WORK` or `E_UNPROVED`. Any other difference is an error in a checker or in this specification.

## Compatibility

A file whose header has no `edition` field is written for edition 1.5, permanently. Its bytes, its meaning and its identity do not change, and this edition does not reinterpret it. Its grammar and rules are in [Legacy forms](velvet-1/legacy-forms.md#flow-edition-15). A tool must not add or remove the field on its own, because that makes a different program.

To move a 1.5 file to this edition, add ` edition=1.6` after `v=1`, make the changes below and have the result approved as a new program.

| Edition 1.5 | Edition 1.6 |
| --- | --- |
| `map(xs,x+1)`, `filter(xs,x>0)` | `xs.map(x,x+1)`, `xs.filter(x,x>0)` |
| `fold(xs,z,x+a)`, with fixed names | `fold(xs,z,a,x,x+a)` |
| `ifelse(p,a,b)` | `p?a:b` |
| `match_option(o,n,s)`, `match_result(r,s,f)` | `case` |
| `xs.size()` | `len(xs)` |
| `tag(t)`, `payload(t,k)` | `case` |
| An arithmetic fault at run time raises `QueryEval` | The checker proves that it cannot happen |
| `at(t,i)` | `t[i]` |
| A route that can never be taken is allowed | `E_DEAD` |
| `hb` on `http` may be a time | `hb=none` |
| At most 10 operators on one path of an expression | At most 32 |
| `err` has `cause`, `class` and `code` | Also `origin` |
| A `sink id=...` line without `args` | `args` is required |
| A `child_run` map cannot read its parent | The selector, the batch input and the arguments are values from the parent |
| `a/b` on integers | `div_exact`, `div_floor` or `div_ceil` |
| Optional `ratelimit`, `join record` and retriers on composite states | Each line is written, with `none` or a `join` line with its `fail=` where there is nothing to say |
| A `ratelimit` line without `jit=` | The line ends in `jit=none` or `jit=full` |
| `join list` and `join record` without `fail=` | Each join line has `fail=fast` or `fail=settle`. `join first` needs `fail=settle`. |
| No assertions | At least the [density](#assertions) of this edition |
| No runtime in the header | `runtime=dag` or `runtime=workflow` |
| Any order of states, short names, numbers without a unit, unused slots | [Canonical form](#canonical-form), [names and units](#names-and-units), `E_UNUSED` |
| `&&` and `\|\|` at the top of a `when` | `E_SPLIT` |
| Lines up to 16,384 bytes, graphs of any length | 256 bytes, and 70 lines in a graph |
| No comments, types, triggers, `reduce`, `call`, `ask`, `event` or `worker` mode | Added |
| A handler leads to `fail` or `report_fail` | Also to `pass` and `succeed` |

Other notations that share the `.vl` suffix are described in [Legacy forms](velvet-1/legacy-forms.md). None of them is Flow.

## Appendix A: Step Functions parity

These tables list every state, field, error name, context field and intrinsic function of the [Amazon States Language](https://states-language.net/spec.html) and of [AWS Step Functions](https://docs.aws.amazon.com/step-functions/latest/dg/concepts-amazon-states-language.html), and the Flow construct that does the same work. **Excluded** marks what Flow leaves out on purpose, with the reason.

### States

| ASL state | Flow |
| --- | --- |
| Pass | [`pass`](#pass) |
| Task | [`task`](#task), [`http`](#http), [`call`](#call) |
| Choice | [`choice`](#choice) |
| Wait | [`wait`](#wait) |
| Succeed | [`succeed`](#succeed), or `succeed=` on a route |
| Fail | [`fail`](#fail), or `fail=` on a route |
| Parallel | [`parallel`](#parallel) |
| Map, inline | [`map`](#map) with `mode=lane` |
| Map, distributed | [`map`](#map) with `mode=child_run` |

[`reduce`](#reduce), [`loop`](#loop), [`ask`](#ask), [`event`](#event), [`observe`](#observe) and [`report_fail`](#report_fail) have no ASL state of their own.

### State machine fields

| ASL field | Flow |
| --- | --- |
| `Comment` | A [comment](#comments) |
| `StartAt` | `root` in the header and `start` on a `graph` line |
| `States` | The `node` lines of a [graph](#graphs) |
| `Version` | `v=1` and `edition` |
| `TimeoutSeconds` | `to` in the header |
| `QueryLanguage` | Excluded. There is one expression language. |

### Fields common to several states

| ASL field | Flow |
| --- | --- |
| `Type` | `kind` |
| `Next` | `next=` on a [route](#routes) |
| `End` | `succeed=` on a route |
| `InputPath`, `Parameters`, `Arguments` | `args`, `arg`, `path`, `hdr`, `qry`, `body`, `value` or `key`, written as an expression over `in` and `v` |
| `ResultSelector`, `ResultPath`, `OutputPath`, `Output` | Expressions over `res` in `set` or `succeed` |
| `Result` | A literal in a `pass` route |
| `Assign` | `set=[...]` |
| `Retry`, `Catch` | [Retry](#retry) and [Outcomes](#outcomes) |

### Retry and Catch fields

| ASL field | Flow |
| --- | --- |
| `ErrorEquals` | `on=[...]` |
| `IntervalSeconds` | `int`, a `span` such as `2s` or `500ms` |
| `MaxAttempts` | `max`. For 0, leave the retrier out or write `retry none`. |
| `BackoffRate` | `bo`, to two decimals |
| `MaxDelaySeconds` | `cap`, a `span` |
| `JitterStrategy` `FULL`, `NONE` | `jit=full`, `jit=none` |
| `Next` in a catcher | `next` on an `err` line, to a `pass`, `succeed`, `fail` or `report_fail` state |
| `Assign`, `Output`, `ResultPath` in a catcher | `set` or `succeed` in that state, reading `err` |

### Task fields

| ASL field or pattern | Flow |
| --- | --- |
| `Resource` | `act`, `target` or `flow`, bound by the contract |
| `Credentials` | The credential alias in the grant, or `secret` on `http` |
| `TimeoutSeconds`, `TimeoutSecondsPath` | `to`, as a `span` or a [computed limit](#common-clauses) |
| `HeartbeatSeconds`, `HeartbeatSecondsPath` | `hb`, likewise |
| Request response | `mode=req` |
| Run a job, `.sync` and `.sync:2` | `mode=sync` |
| Wait for a callback, `.waitForTaskToken` | `mode=token` |
| Activities, `GetActivityTask`, `SendTaskSuccess`, `SendTaskFailure`, `SendTaskHeartbeat` | `mode=worker`, and the ticket rules of [`task`](#task) |
| `startExecution` | `call` with `mode=start` |
| `startExecution.sync`, `startExecution.sync:2` | `call` with `mode=wait` |
| HTTP task: `ApiEndpoint` | `target` and `path` |
| HTTP task: `Method`, `Headers`, `QueryParameters`, `RequestBody` | `m`, `hdr`, `qry`, `body` |
| HTTP task: `Authentication`, `InvocationConfig`, `ConnectionArn` | `secret` |
| HTTP task: `Transform`, `RequestBodyEncoding`, `RequestEncodingOptions`, `ArrayFormat` | The body encoding in the contract for `target` |

### Choice fields and operators

| ASL | Flow |
| --- | --- |
| `Choices` | `when` lines |
| `Default` | `else` |
| `Condition`, `Variable` | `cond` |
| `And`, `Or`, `Not` | `&&`, `\|\|`, `!` |
| `StringEquals`, `StringEqualsPath`, `NumericEquals`, `NumericEqualsPath`, `BooleanEquals`, `BooleanEqualsPath`, `TimestampEquals`, `TimestampEqualsPath` | `==` |
| `StringLessThan`, `StringLessThanPath`, `NumericLessThan`, `NumericLessThanPath`, `TimestampLessThan`, `TimestampLessThanPath` | `<` |
| `StringGreaterThan`, `StringGreaterThanPath`, `NumericGreaterThan`, `NumericGreaterThanPath`, `TimestampGreaterThan`, `TimestampGreaterThanPath` | `>` |
| `StringLessThanEquals`, `StringLessThanEqualsPath`, `NumericLessThanEquals`, `NumericLessThanEqualsPath`, `TimestampLessThanEquals`, `TimestampLessThanEqualsPath` | `<=` |
| `StringGreaterThanEquals`, `StringGreaterThanEqualsPath`, `NumericGreaterThanEquals`, `NumericGreaterThanEqualsPath`, `TimestampGreaterThanEquals`, `TimestampGreaterThanEqualsPath` | `>=` |
| `StringMatches` | [`glob`](#text), or `matches` for a pattern |
| `IsPresent` | `is_some` on an optional field |
| `IsNull` | `x==null` |
| `IsNumeric`, `IsString`, `IsBoolean` | [`kind`](#general), on a join of kinds |
| `IsTimestamp` | `is_some(parse_instant(s))` |

### Wait and Fail fields

| ASL field | Flow |
| --- | --- |
| `Seconds`, `SecondsPath` | `wait dur=` |
| `Timestamp`, `TimestampPath` | `wait until=` |
| `Error`, `ErrorPath` | `err` |
| `Cause`, `CausePath` | `cause` |

### Parallel and Map fields

| ASL field | Flow |
| --- | --- |
| `Branches` | `branch` lines. `fail=fast` is the ASL behaviour: the first recorded failure cancels the other branches. |
| `Items`, `ItemsPath` | `items value=`. Use `entries` for an object. |
| `ItemReader`, its `Resource`, `Arguments` and `Parameters` | `source` |
| `ReaderConfig`, `InputType` `JSON`, `JSONL`, `CSV`, `PARQUET` | `decode from=object format=` |
| `InputType` `MANIFEST` with `ManifestType` `ATHENA_DATA`, `S3_INVENTORY` | `decode from=athena`, `decode from=inventory` |
| `Transformation` `LOAD_AND_FLATTEN`, `NONE` | `decode from=listing`, or `decode none` for the listing itself |
| `CSVHeaderLocation` `FIRST_ROW`, `GIVEN`, and `CSVHeaders` | `header=first`, `header=["a","b"]` |
| `CSVDelimiter` `COMMA`, `PIPE`, `SEMICOLON`, `SPACE`, `TAB` | `delim=` |
| `ItemsPointer` | `pointer=` |
| `MaxItems`, `MaxItemsPath` | `max_items`, which is a promise and refuses a longer source. To take only the first items, use `slice`, or a reader argument. |
| `ItemSelector`, and `Parameters` of a Map | `selector value=` |
| `ItemBatcher`, `MaxItemsPerBatch`, `MaxItemsPerBatchPath` | `batcher max_items=` |
| `MaxInputBytesPerBatch`, `MaxInputBytesPerBatchPath` | `batcher max_bytes=` |
| `BatchInput` | `batcher input=` |
| `ItemProcessor`, `Iterator` | `processor graph=` |
| `ProcessorConfig`, `Mode` `INLINE`, `DISTRIBUTED` | `mode=lane`, `mode=child_run` |
| `ExecutionType` `STANDARD` | `mode=child_run` |
| `ExecutionType` `EXPRESS` | `mode=lane`. See [Exclusions](#exclusions). |
| `MaxConcurrency`, `MaxConcurrencyPath` | `conc`. A unit frees its place when its outcome is recorded. There is no value for "unlimited". |
| `ToleratedFailureCount`, `ToleratedFailureCountPath` | `tol_cnt` |
| `ToleratedFailurePercentage`, `ToleratedFailurePercentagePath` | `tol_pct`. Both tests always apply. Where a state machine sets one only, give the other its greatest value, `max_items` or `100`. |
| `ResultWriter`, its `Resource`, `Arguments` and `Parameters` | `sink`. What it publishes is in item order. |
| `WriterConfig`, `Transformation` `NONE`, `COMPACT`, `FLATTEN` | `encode shape=full`, `compact`, `flat` |
| `OutputType` `JSON`, `JSONL` | `encode format=` |
| `Label` | `label` |

### Error names in ASL

| ASL error | Flow |
| --- | --- |
| `States.ALL` | `*`. It never matches a [hard fault](#hard-faults). |
| `States.Timeout` | `Timeout` for a state. `RunTimeout` for the run, which cannot be caught. |
| `States.HeartbeatTimeout` | `HbTimeout` |
| `States.TaskFailed` | `TaskFailed`. It matches only itself, and not `Uncertain`. For its use as a wildcard, write `*` after a `Timeout` line. |
| `States.Permissions` | `E_GRANT` before the run, `Revoked` during it. A refusal by the service is an error name that the contract declares. |
| `States.BranchFailed` | `ChildFailed` |
| `States.ExceedToleratedFailureThreshold` | `ExceedTol`. Its `err.origin` is the code of the first recorded failure. |
| `States.ItemReaderFailed` | `ReaderFail` |
| `States.ResultWriterFailed` | `WriterFail` |
| `States.DataLimitExceeded` | `DataLimit` |
| `States.Http.Socket` | `Socket` |
| `States.Http.StatusCode.NNN` | The status, such as `503` or `500..599`. A status that the grant lists as an answer is no error, and takes the `ok` line. |
| `States.NoChoiceMatched` | Cannot occur. `else` is required. |
| `States.QueryEvaluationError`, `States.ParameterPathFailure`, `States.ResultPathMatchFailure`, `States.IntrinsicFailure` | Cannot occur. The checker proves every expression total. |
| `States.Runtime` | Cannot occur in an admitted program. A damaged record is `Diverged`. |
| Names that a service or `Fail` defines | Error codes that the contract declares |

### Context object and reserved variables

| ASL | Flow |
| --- | --- |
| `$states.input` | `in` and the slots |
| `$states.result` | `res` |
| `$states.errorOutput`, with `Error` and `Cause` | `err.code` and `err.cause` |
| `Execution.Id`, `Execution.Name` | `ctx.run.id` |
| `Execution.Input` | `in` of the root graph, passed on as an argument where it is needed |
| `Execution.StartTime`, `State.EnteredTime`, `Execution.RedriveTime` | `observe kind=time` at the point that needs it |
| `Execution.RoleArn` | Excluded. Authority is not data. |
| `Execution.RedriveCount` | `ctx.run.redrives` |
| `State.Name` | `ctx.step.name` |
| `State.RetryCount` | `ctx.step.retry_count` |
| `StateMachine.Id`, `StateMachine.Name` | `ctx.flow.deployment`, `ctx.flow.name` |
| `Task.Token` | `ctx.task.token` |
| `Map.Item.Index`, `Map.Item.Value` | `index`, `item` |
| `Map.Item.Key` | `item.key`, after `entries` |
| `Map.Item.Source` | A field of the item type that the reader's contract declares |
| Variables | Slots |

### Intrinsic functions

| ASL intrinsic | Flow |
| --- | --- |
| `States.Format` | `format` |
| `States.StringToJson` | `parse_json`, into a declared type |
| `States.JsonToString` | `to_json` |
| `States.Array` | A list expression |
| `States.ArrayPartition` | `partition` |
| `States.ArrayContains` | `contains` |
| `States.ArrayRange` | `range`. Its end is not included, so add one step. |
| `States.ArrayGetItem` | `get`, or `xs[i]` with a proof |
| `States.ArrayLength` | `len` |
| `States.ArrayUnique` | `unique` |
| `States.Base64Encode`, `States.Base64Decode` | `encode64(utf8(s))`, `decode64` and then `text` |
| `States.Hash` | `hash` |
| `States.JsonMerge` | `merge`. Like the intrinsic, it is shallow. |
| `States.MathRandom` | `observe kind=random` and `%`, or `mix` from a seed |
| `States.MathAdd` | `+` |
| `States.StringSplit` | `split` |
| `States.UUID` | `observe kind=uuid` |

### Service features

| Step Functions feature | Flow |
| --- | --- |
| Execution name as idempotency key | The run's name. See [Runs](#runs). |
| Execution history and replay after failure | [Durability](#durability) |
| Redrive | [Redrive](#redrive). It enters the failed state again, as Step Functions does. |
| Stop an execution | [Cancellation](#cancellation) |
| Nested executions | [`call`](#call) |
| Versions and aliases | [Deployments](#program-identity) |
| Schedules and event rules that start executions | [Triggers](#triggers) |
| Direct service integrations | Actions that the contract declares. This specification names no service. |
| `ValidateStateMachineDefinition` | [Admission](#admission) |
| Variables and JSONata | Slots and [Flow expressions](#expressions) |

### Exclusions

| Left out | Reason | Use instead |
| --- | --- | --- |
| A `Next` that goes back to an earlier state | Nothing bounds the number of rounds | `loop`, `map`, `reduce` or a retry |
| A `Catch` that leads straight to any state | The state would see slots that may not exist | A `pass` state that supplies them |
| The at-least-once rule of Express workflows | A mutation could happen twice without a record | `runtime=dag`, which is also for short work at high volume and keeps the effect rules |
| Unlimited concurrency | It has no budget | `conc` with a number |
| Running without a timeout | It has no end | `to` is required everywhere |
| JSONPath, `QueryLanguage` and dynamic paths | A second language, without static types | Flow expressions |
| Dynamic `Resource` | The called service would not be known before the run | One state for each service, behind a `choice` |
| Catching a run's own timeout, or a fault of the engine | The state after the fault is not known | A shorter `to` on the state |
| More than 1,000,000 items in one `map` | The limit of this edition. AWS accepts more from an object store. | A `map` over objects whose units each `map` over rows |
| `TestState` and mocked integrations | A tool and not a language feature. Nothing executes without [admission](#strictness). | |

## Appendix B: JSONata parity

These tables list every function of [JSONata](https://docs.jsonata.org/overview.html) and every function that Step Functions adds to it.

### Functions

| JSONata | Flow |
| --- | --- |
| `$string(x)` | `decimal`, `float_text` or `to_json`. Indented output is excluded, because it has no meaning for a program. |
| `$length` | `text_len` |
| `$substring(s,start,length)` | `substring(s,start,start+length)`. For a start counted from the end, subtract from `text_len(s)`. |
| `$substringBefore`, `$substringAfter` | `before`, `after` |
| `$uppercase`, `$lowercase` | `upper`, `lower` |
| `$trim` | `trim(squeeze(s))` |
| `$pad` | `pad_right`, and `pad_left` for a negative width |
| `$contains` | `includes`. For a pattern, `len(find_all(s,P,1))>0`. |
| `$split` | `split_text`, `split_matches`. For a limit, `slice` the result. |
| `$join` | `join` |
| `$match` | `find_all`. Capture groups are excluded. |
| `$replace` | `replace`, `replace_matches`. `$1` in a replacement is excluded with the groups. |
| `$eval` | **Excluded.** It runs text as code, so nothing could be proved about it. Use `parse_json` for data. |
| `$parse` | `parse_json` |
| `$base64encode`, `$base64decode` | `encode64`, `decode64` |
| `$encodeUrlComponent`, `$encodeUrl` | `uri_component`, `uri_text` |
| `$decodeUrlComponent`, `$decodeUrl` | `uri_decode`. It decodes every escape, also for `$decodeUrl`. |
| `$number` | `parse_int`, `parse_float`, `to_float` |
| `$abs`, `$floor`, `$ceil` | `abs`, `floor`, `ceil` |
| `$round` | `round`, `round_to`. Both round halves to even, as JSONata does. |
| `$power` | `pow` for integers. Fractional powers are excluded, because libraries do not agree on their last bits. |
| `$sqrt` | `sqrt` |
| `$random` | `observe kind=random`. For a seed, `mix`. |
| `$formatNumber` | `fixed`, `decimal`, `pad_left`. Picture strings are excluded. |
| `$formatBase` | `radix` |
| `$formatInteger`, `$parseInteger` | `decimal` and `parse_int`. Words, Roman numerals and picture strings are excluded, because they depend on a locale. |
| `$sum`, `$max`, `$min`, `$average` | `sum`, `max_of`, `min_of`, `average` |
| `$boolean` | Excluded. There is no truthiness. Write the comparison. |
| `$not` | `!` |
| `$exists` | `is_some`, `has` |
| `$count` | `len` |
| `$append` | `extend`, `append` |
| `$sort` | `sort`, `sort_by`, `sort_desc_by` |
| `$reverse` | `reverse` |
| `$shuffle` | `enumerate(xs).sort_by(e,mix(seed,e.index)).map(e,e.item)`, with a recorded seed |
| `$distinct` | `unique`, `distinct_by` |
| `$zip` | `zip`. For more lists, zip again. |
| `$keys`, `$lookup` | `keys`, `get`. For a record, apply `to_dict` first. |
| `$spread` | `entries` |
| `$merge` | `merge`. For a list, `foldl(ds,ds[0],acc,d,merge(acc,d))`. |
| `$sift` | `from_entries(entries(d).filter(e,p))` |
| `$each` | `entries(d).map(e,f)` |
| `$error` | `fail` |
| `$assert` | [`assert`](#assertions) for a proof, `expect` for a result, or a `choice` that leads to `fail` |
| `$type` | `kind` |
| `$now`, `$millis` | `observe kind=time`. Times are whole seconds. |
| `$fromMillis` | `from_epoch`, `instant_text`, `date_parts`. Picture strings are excluded. Build other formats with `format` and `pad_left`. |
| `$toMillis` | `parse_instant`, `epoch_seconds`, `from_parts` |
| `$map`, `$filter`, `$reduce` | `.map`, `.filter`, `foldl`. For the index, use `enumerate`. |
| `$single` | `only(xs.filter(x,p))` |
| `$partition`, `$range`, `$hash`, `$uuid` | `partition`, `range` with an end that is not included, `hash`, `observe kind=uuid` |

### Operators

| JSONata | Flow |
| --- | --- |
| `a.b` | `a.b` |
| `xs.b` over a list | `xs.map(x,x.b)` |
| `xs[p]`, `xs[0]`, `xs[-1]` | `xs.filter(x,p)`, `first(xs)`, `last(xs)` |
| `xs^(k)`, `xs^(>k)` | `xs.sort_by(x,k)`, `xs.sort_desc_by(x,k)` |
| `xs{k: v}` | `xs.group_by(x,k)` |
| `*` | `values(d)`. On a record, name the fields. |
| `**`, `%` | Excluded. The type gives the path, and a name binds the parent. |
| `#$i`, `@$x` | `enumerate`, and the names that macros bind |
| `[1..5]` | `range(1,6,1)` |
| `&` | `concat` |
| `+ - * / %` | The same. `/` is for floats. Integers use `div_exact`, `div_floor` or `div_ceil`. |
| `= != < <= > >=` | `== != < <= > >=` |
| `and`, `or` | `&&`, `\|\|` |
| `x in xs` | `contains(xs,x)` |
| `p ? a : b`, `a ?: b`, `a ?? b` | `p?a:b`, `or_default` |
| `$x := e; ...` | `let(x,e,...)`, or a slot |
| `~> \| path \| update \|` | `xs.map(x,merge(x,{...}))` |
| `~>` | Nested calls, or macros one after another |
| `function($x){...}`, partial application, recursion | Excluded. A function value could hide an unbounded computation. Use macros, folds and graphs. |
| `/regex/` | A [pattern](#patterns) in a text literal |
| A missing value that disappears, and a list of one that becomes its item | Excluded. They change a result's type without notice. |

## Appendix C: Diagnostic codes

Every code is an error, reported in the phase shown, in whatever order an implementation computes. The last column is the `fix` that a [finding](#diagnostics) gives.

| Code | Phase | Meaning | Fix |
| --- | ---: | --- | --- |
| `E_CONTRACT` | 0 | The host contract is not valid | `ask_host` |
| `E_PROFILE` | 0 | The edition or the checker identity is not accepted | `correct` |
| `E_SIZE` | 0, 1 | A source limit is exceeded | `split` |
| `E_UTF8` | 0 | The bytes are not valid UTF-8 | `correct` |
| `E_DEBT` | 0 | A comment marks unfinished work | `remove` |
| `E_SYNTAX` | 1 | The text does not match the grammar | `correct` |
| `E_DUPLICATE` | 1 | A name, field or entry appears twice | `correct` |
| `E_NAME` | 1 | A declared name is too short | `rename` |
| `E_SPLIT` | 1 | A condition or an assertion makes more than one claim | `split` |
| `E_TARGET` | 2 | A reference to a state or graph that does not exist | `correct` |
| `E_CYCLE` | 2 | A cycle of states, graphs, types, constants or called workflows | `correct` |
| `E_OWNER` | 2 | A graph has more than one user | `correct` |
| `E_ORPHAN` | 2 | A state or graph cannot be reached | `remove` |
| `E_HANDLER` | 2 | No final `err on=[*]`, or a handler leads to a kind that cannot receive it, or a normal edge leads to a state that reads `err` | `add_handler` |
| `E_DENSITY` | 2 | A graph has too few assertions | `add_assertion` |
| `E_FORMAT` | 2 | The text is not in canonical form | `format` |
| `E_UNKNOWN` | 3 | An unknown type, constant, field, sibling or function | `correct` |
| `E_SCOPE` | 3 | A name is read where it is not in scope | `correct` |
| `E_SHADOW` | 3 | A bound name repeats a live one | `rename` |
| `E_TYPE` | 3 | A value or type of the wrong kind, an open type where a closed one is needed, or a type that cannot be determined | `correct` |
| `E_BOTTOM` | 3 | A type has no values | `add_bound` |
| `E_UNBOUNDED` | 3 | A declared type has no written limit | `add_bound` |
| `E_UNIT` | 3 | A numeric name has no unit, or two different units meet | `rename` |
| `E_UNUSED` | 3 | A type, constant, slot or `let` name is never read | `remove` |
| `E_WIDEN` | 3 | The source asks for more than the host's type allows | `fit_contract` |
| `E_PATTERN` | 3 | A pattern is malformed, too large or matches the empty text where it must not | `correct` |
| `E_DEFAULT` | 3 | A default is missing or ambiguous after meet, or stands where none can act | `correct` |
| `E_CASE` | 3 | The arms of a `case` do not cover its subject exactly | `correct` |
| `E_USES` | 3 | `uses` differs from what the state reads | `correct` |
| `E_SETS` | 3 | `sets` differs from what the state writes, or a slot is written twice | `correct` |
| `E_JOIN` | 3 | Paths that meet carry different slots or kinds | `correct` |
| `E_GRANT` | 4 | No single grant covers the operation, or a grant has no use | `fit_contract` |
| `E_TRIGGER` | 4 | The trigger is malformed, or the contract does not carry the same one | `fit_contract` |
| `E_SECRET` | 4 | A program uses a secret type, or a sensitive value reaches a place that does not accept one | `fit_contract` |
| `E_HEADER` | 4 | A forbidden HTTP header | `correct` |
| `E_TOKEN` | 4 | The ticket is missing, misplaced or not allowed in this mode | `correct` |
| `E_IDEM` | 4 | A mutation could be repeated without deduplication, or `idem` is wrong | `fit_contract` |
| `E_REPEAT` | 4 | A composite state repeats mutations without permission | `fit_contract` |
| `E_ERRORS` | 4 | An error list names an unknown code or a hard fault, overlaps, or has an entry that can never match | `correct` |
| `E_UNHANDLED` | 4 | An error that the contract declares, or a permitted `Uncertain`, is not named by a handler | `add_handler` |
| `E_RUNTIME` | 4 | The program and the contract name different runtimes, or the runtime does not allow a state | `fit_contract` |
| `E_RATCHET` | 4 | An assertion that the contract keeps is missing | `restore` |
| `E_ASSERT` | 5 | An assertion may be false | `add_guard` |
| `E_VACUOUS` | 5 | An assertion cannot be false | `add_assertion` |
| `E_NARROW` | 5 | The program refuses an input that the host allows | `restore` |
| `E_OVERFLOW` | 5 | A number may not fit | `add_guard` |
| `E_DIV_ZERO` | 5 | A divisor may be zero | `add_guard` |
| `E_INDEX` | 5 | An index may be out of range | `add_guard` |
| `E_RANGE` | 5 | A value may be outside its type or an operand outside its range | `add_guard` |
| `E_DEAD` | 5 | A route, an `ok` line or a side of a conditional can never be taken, or a `requires` contradicts the input type | `remove` |
| `E_LIMIT` | 5 | A value, list or window may exceed its bound | `add_bound` |
| `E_TIMEOUT` | 5 | A time limit may exceed its ceiling, or `hb` may not be shorter than `to` | `add_bound` |
| `E_WORK` | 5 | The worst case exceeds the budget | `reduce` |
| `E_UNPROVED` | 5 | The checker could not decide within its rules and limits | `add_bound` |
| `E_EVIDENCE` | 6 | The evidence does not match the program, the contract or the check | `ask_host` |
| `E_APPROVAL` | 7 | No approval matches the program and the contract | `ask_host` |
| `E_INPUT` | 7 | The input is not in its effective type | `fit_contract` |
| `E_REVOKED` | 7 | A grant is no longer in force | `ask_host` |
| `E_CAPACITY` | 7 | The runtime cannot reserve what the run needs | `ask_host` |
| `E_REDRIVE` | 7 | The run may not be redriven | `ask_host` |

## Appendix D: Worked programs

### A refund with approval

A shop asks for a refund. Small refunds go through. Larger ones wait up to a day for a support lead, and silence counts as a no. The payment service is called with retries and deduplication. Afterwards the ledger workflow is started and the customer is told, both at once. If the ledger workflow does not start, a person is paged. A lost mail is let go.

```vl
wf v=1 edition=1.6 name=refund runtime=workflow to=172800s max_bytes=65536 root=main
trigger kind=event type="shop.refund_requested"
#cents:int&>=0&<=1000000
#line:{cents:#cents,sku:string&len<=32}
#nothing:unit
#order_id:string&=~"[A-Z0-9]{1,40}"
#outcome:"declined"|"refunded"
#posting:{cents:#total,order:#order_id}
#refund:{lines:[...#line]&len>=1&len<=100,order:#order_id}
#total:int&>=0&<=100000000
// The root graph. Each state does one thing.
graph main input=#refund result=#outcome start=add
  requires cond=(len(in.lines)>=1)
  ensures cond=(out=="declined"||out=="refunded")
node add kind=pass uses=[in.lines] sets=[amount_cents:(#total)]
  pass set=[amount_cents=sum(in.lines.map(l,l.cents))] next=route
node route kind=choice uses=[amount_cents] sets=[]
  when cond=(v.amount_cents<=5000) set=[] next=small
  else set=[] next=approve
node small kind=pass uses=[amount_cents] sets=[approved:(bool)]
  never cond=(v.amount_cents>5000)
  pass set=[approved=true] next=gate
node approve kind=ask uses=[amount_cents,in.order] sets=[approved:(bool)]
  assert cond=(v.amount_cents>5000)
  ask role=support_lead caps=[approve] to=86400s value={cents=v.amount_cents,order=in.order}
  expect cond=(res.order==in.order)
  ok set=[approved=res.approved] next=gate
  err on=[Timeout] class=expired next=expire
  err on=[*] class=approval next=stop
node expire kind=pass uses=[] sets=[approved:(bool)]
  pass set=[approved=false] next=gate
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
node gate kind=choice uses=[approved] sets=[]
  when cond=(v.approved) set=[] next=pay
  else set=[] succeed="declined"
node pay kind=http uses=[amount_cents,approved,in.order] sets=[]
  assert cond=(v.approved)
  http m=POST target=payments path="/refunds" caps=[refund] secret=payments_key to=20s hb=none idem=logical hdr={} qry={} body={cents=v.amount_cents,order=in.order}
  retry on=[502..504,Socket,Timeout] max=3 int=2s bo=1.5 cap=10s jit=full
  ratelimit on=[429] wait=5s max_waits=3 jit=full
  expect cond=(res.cents==v.amount_cents)
  ok set=[] next=tell
  err on=[*] class=payments next=alarm
node tell kind=parallel uses=[amount_cents,in.order] sets=[]
  branch id=ledger graph=post arg={cents=v.amount_cents,order=in.order}
  branch id=mail graph=notify arg=in.order
  join list fail=settle
  retry none
  ok set=[] succeed="refunded"
  err on=[*] class=followup next=alarm
// The refund or its ledger entry is missing, and a person must look.
node alarm kind=report_fail uses=[in.order] sets=[]
  report target=oncall caps=[page] to=10s value={code=err.origin,order=in.order}
graph post input=#posting result=#nothing start=begin
  requires cond=(in.cents<=100000000)
node begin kind=call uses=[in,in.cents] sets=[]
  never cond=(in.cents<0)
  call mode=start flow=ledger caps=[run] to=10s args=in
  retry on=[Socket] max=3 int=2s bo=2 cap=10s jit=full
  ratelimit none
  ok set=[] succeed=unit
  err on=[*] class=ledger next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph notify input=#order_id result=#nothing start=send
  requires cond=(bytes_len(in)>=1)
node send kind=task uses=[in] sets=[]
  never cond=(bytes_len(in)>40)
  invoke mode=req act=send_mail caps=[mail] to=10s hb=none idem=none token=none args={order=in}
  retry none
  ratelimit none
  ok set=[] succeed=unit
  err on=[Uncertain] class=mail next=skipped
  err on=[*] class=mail next=skipped
// A lost mail does not undo a refund. The history keeps the error.
node skipped kind=succeed uses=[] sets=[]
  succeed out=unit
```

What the checker proves and why it holds:

| Obligation | Reason |
| --- | --- |
| The sum in `add` does not overflow and is a `#total` | At most 100 lines of at most 1,000,000 cents |
| Both routes of `route` can be taken | `amount_cents` may be 0 and may be 100,000,000 |
| A person is asked only above 5,000, and nothing above 5,000 goes through `small` | The condition of `route`, which the `assert` and the `never` repeat |
| Money moves only with approval | `gate` is the one way into `pay`, and its condition is the `assert` there |
| The amount refunded is the amount asked for | Not provable. It is tested by the `expect` in `pay`, and a difference goes to `alarm`. |
| `gate` receives `approved` on every path | `small`, `approve` and `expire` each write it, and `amount_cents` exists on all three |
| `pay` may be retried | `idem=logical`, and the contract guarantees deduplication for `payments` |
| `send` is not retried | The mail service does not deduplicate. A retrier here would be `E_IDEM`. The contract permits `Uncertain`, so a mail without an answer does not fault a run whose money has moved. |
| `begin` may be retried | After a `Socket` error the repeat finds the same run |
| A missing ledger entry is noticed | `fail=settle` lets both branches finish. If `post` fails, `tell` leads to `alarm`. |
| Every path ends | No cycles, and every wait has a deadline |

`stop` and `alarm` are separate because `approved` exists on the way to one and not to the other. If no attempt to pay brings an answer, the runtime asks the adapter about the operation's key before it chooses a handler. If the payment was made, the run goes on to `tell`. It does not send the payment again without an answer. A [redrive](#redrive) of a run that failed in `tell` keeps the payment and the mail and repeats only the ledger branch.

### A nightly import

Each night a schedule starts a run over a CSV export. Rows are checked in batches of 50, each batch in a run of its own. Up to one percent of the rows may be lost to failed batches. The totals for each region are then posted to a ledger one after another, because each posting needs the balance that the one before it returned.

```vl
wf v=1 edition=1.6 name=nightly runtime=workflow to=14400s max_bytes=67108864 root=main
trigger kind=schedule cron="30 2 * * *"
#amount:int&>=-1000000&<=1000000
#balance:int&>=-1000000000000000&<=1000000000000000
#batch:{input:unit,items:[...#row]&len>=1&len<=50}
#entry:{region:#region,sum_cents:#grand}
#grand:int&>=-5000000000000&<=5000000000000
#job:{day:string&=~"\\d{4}-\\d{2}-\\d{2}"}
#part:int&>=-50000000&<=50000000
#posting:{balance_cents:#balance,entry:#entry}
#region:"apac"|"emea"|"us"
#report:{balance_cents:#balance,failed_batch_count:int&>=0&<=100000}
#row:{amount_cents@"amount":#amount,region:#region}
#sums:{apac_cents:#part,emea_cents:#part,us_cents:#part}
const regions=["apac","emea","us"]
graph main input=#job result=#report start=import
  requires cond=(bytes_len(in.day)==10)
  ensures cond=(out.failed_batch_count<=100000)
node import kind=map uses=[in.day] sets=[failed_batch_count,parts]
  map mode=child_run label=rows max_items=100000 conc=500 tol_cnt=100000 tol_pct=1
  source id=exports caps=[read] to=60s args={key=concat("exports/",in.day,".csv")}
  decode from=object format=csv header=first delim=comma type=#row
  selector value=item
  batcher max_items=50 max_bytes=65536 input=unit
  processor graph=tally
  sink collect
  retry none
  ok set=[failed_batch_count=res.count(r,!is_ok(r)),parts=res.flat_map(r,case(r,error(e):[],ok(s):[s]))] next=total
  err on=[*] class=import next=stop
node total kind=pass uses=[parts] sets=[entries:([...#entry]&len==3)]
  never cond=(len(v.parts)>100000)
  pass set=[entries=c.regions.map(g,{region=g,sum_cents=sum(v.parts.map(p,case(g,"apac":p.apac_cents,"emea":p.emea_cents,"us":p.us_cents)))})] next=post
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
node post kind=reduce uses=[entries,failed_batch_count] sets=[]
  assert cond=(len(v.entries)==3)
  reduce label=ledger max_items=3 init=0
  items value=v.entries
  selector value={balance_cents=carry,entry=item}
  processor graph=book
  retry none
  ok set=[] succeed={balance_cents=res,failed_batch_count=v.failed_batch_count}
  err on=[*] class=ledger next=halt
node halt kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph tally input=#batch result=#sums start=add
  requires cond=(len(in.items)>=1)
  ensures cond=(out.us_cents<=50000000)
node add kind=succeed uses=[in.items] sets=[]
  never cond=(len(in.items)>50)
  succeed out=let(by,c.regions.map(g,sum(in.items.filter(r,r.region==g).map(r,r.amount_cents))),{apac_cents=by[0],emea_cents=by[1],us_cents=by[2]})
graph book input=#posting result=#balance start=write
  requires cond=(in.entry.sum_cents<=5000000000000)
  ensures cond=(out>=-1000000000000000)
node write kind=task uses=[in,in.balance_cents,in.entry.sum_cents] sets=[]
  never cond=(in.balance_cents<-1000000000000000)
  invoke mode=req act=post_entry caps=[post] to=30s hb=none idem=logical token=none args=in
  retry on=[Socket,Timeout] max=5 int=1s bo=2 cap=30s jit=full
  ratelimit none
  expect cond=(res.balance_cents==in.balance_cents+in.entry.sum_cents)
  ok set=[] succeed=res.balance_cents
  err on=[*] class=ledger next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

| Obligation | Reason |
| --- | --- |
| The object key is in the reader's path type | `in.day` matches `\d{4}-\d{2}-\d{2}`, so the key cannot contain `..` or an extra `/` |
| A regional sum in `tally` is a `#part` | At most 50 rows of at most 1,000,000 either way |
| `by[0]`, `by[1]` and `by[2]` are in range | `map` keeps the length, and `c.regions` has three items |
| The sum in `total` does not overflow | At most 100,000 units of at most 50,000,000, which is 5 × 10¹² |
| The collected results fit `max_bytes` | At most 100,000 results of at most 466 logical bytes, a `#problem` being the largest |
| `entries` has three items and each `sum_cents` is a `#grand` | `map` keeps the length, and the sum above is within the bounds of `#grand` |
| The `case` over `g` is complete | `#region` has three literals and there are three arms |
| The ledger added what it was sent | Not provable. The `expect` in `write` compares the new balance with the old one. |
| The import is bounded | At most 100,000 units, 500 at once, whatever the export holds |

An invalid row fails the read with `ReaderFail`, because it means the export is not what was agreed. A batch whose run fails adds its rows to the count that `tol_pct` is tested on. `failed_batch_count` in the report is the number of such batches. The money is not clamped. A clamp would make the proof pass with narrower types and would hide a wrong total, so the types are wide enough for the worst case.

## Appendix E: Complete grammar

Every production of this specification, in one place. `SourceFile` is the start symbol for a program after [comment lines](#comments) are removed, and `pattern` for the content of a [pattern](#patterns).

```ebnf
newline      = "\n" .
unicode_char = /* any Unicode scalar value except U+0000…U+001F and U+007F */ .
lower        = "a" … "z" .
upper        = "A" … "Z" .
digit        = "0" … "9" .
nonzero      = "1" … "9" .

name           = lower { lower | digit | "_" } .
type_name      = "#" name .
unsigned       = "0" | nonzero { digit } .
positive       = nonzero { digit } .
signed         = "0" | [ "-" ] positive .
decimal        = unsigned "." digit { digit } .
signed_decimal = [ "-" ] decimal .
seconds        = positive "s" .
span           = positive ( "ms" | "s" ) .
factor         = positive [ "." digit [ digit ] ] .
text           = `"` { text_char | escape } `"` .
text_char      = /* any unicode_char except U+0022 and U+005C */ .
escape         = `\` ( `\` | `"` | "n" | "r" | "t" ) .
error_code     = upper { upper | lower | digit | "_" } | status [ ".." status ] .
status         = ( "1" | "2" | "3" | "4" | "5" ) digit digit .

SourceFile = Header Trigger { TypeDecl } { ConstDecl } Graph { Graph } .
Header     = "wf v=1 edition=1.6 name=" name " runtime=" ( "dag" | "workflow" ) " to=" seconds
             " max_bytes=" positive " root=" name newline .
Graph      = "graph " name " input=" type_name " result=" type_name " start=" name newline
             Requires { Requires } { Ensures } State { State } .
State      = "node " name " kind=" ( Pass | Choice | Wait | Succeed | Fail | Task | Http
           | Parallel | Map | Reduce | Loop | Call | Ask | Event | Observe | ReportFail ) .
Uses       = " uses=" Contracts " sets=" Contracts newline { Assertion } .
Contracts  = "[" [ Contract { "," Contract } ] "]" .
Contract   = name { "." name } [ ":(" Type ")" ] .

Route   = " set=[" [ Binding { "," Binding } ] "]" Exit .
Binding = name "=" Expr .
Exit    = " next=" name | " succeed=" Expr | " fail=" Expr " cause=" Expr .

Requires  = "  requires cond=(" Expr ")" newline .
Ensures   = "  ensures cond=(" Expr ")" newline .
Assertion = ( "  assert" | "  never" ) " cond=(" Expr ")" newline .
Expect    = "  expect cond=(" Expr ")" newline .

Trigger = "trigger kind=manual" newline
        | "trigger kind=schedule cron=" text newline
        | "trigger kind=event type=" text newline
        | "trigger kind=webhook" newline .

TypeDecl    = type_name ":" Type newline .
Type        = Alternative { "|" Alternative } .
Alternative = [ "*" ] Meet .
Meet        = TypeTerm { "&" TypeTerm } .
TypeTerm    = "_|_" | "_" | Kind | SizedInt | LiteralType | Bound | LengthBound | TextPattern
            | RecordType | ListType | DictType | TupleType | OptionType | ResultType
            | VariantType | type_name | "(" Type ")" .
Kind        = "bool" | "int" | "float" | "string" | "bytes" | "instant" | "null" | "unit" .
SizedInt    = "int8" | "int16" | "int32" | "int64" | "uint8" | "uint16" | "uint32" | "rune" .
LiteralType = signed_decimal | signed | text | "true" | "false" .
Bound       = RelOp ( signed_decimal | signed | text | name ) .
LengthBound = "len" RelOp unsigned .
TextPattern = ( "=~" | "!~" ) text .
RecordType  = "{" [ "..." | Member { "," Member } [ ",..." ] ] "}" .
Member      = type_name "..." | FieldType .
FieldType   = name [ "?" | "!" ] [ "@" text ] ":" Type .
ListType    = "[..." Type "]" .
DictType    = "{[" Type "]:" Type "}" .
TupleType   = "[" Type { "," Type } "]" .
OptionType  = "option(" Type ")" .
ResultType  = "result(" Type "," Type ")" .
VariantType = "variant(" name ":" Type { "," name ":" Type } ")" .
RelOp       = "==" | "!=" | "<=" | ">=" | "<" | ">" .

pattern     = branch { "|" branch } .
branch      = { piece } .
piece       = unit_match [ "*" | "+" | "?" | "{" unsigned [ "," [ unsigned ] ] "}" ] .
unit_match  = "." | class | "(" pattern ")" | pattern_esc | pattern_char .
class       = "[" [ "^" ] class_item { class_item } "]" .
class_item  = class_char [ "-" class_char ] | pattern_esc .
pattern_esc = `\` ( "d" | "w" | "s" | `\` | "." | "*" | "+" | "?" | "(" | ")" | "[" | "]"
            | "{" | "}" | "|" | "^" | "-" ) .
pattern_char = /* any unicode_char except . * + ? ( ) [ ] { } | \ */ .
class_char   = /* any unicode_char except ] \ ^ - */ .

ConstDecl = "const " name "=" Expr newline .

Expr        = OrExpr [ "?" Expr ":" Expr ] .
OrExpr      = AndExpr { "||" AndExpr } .
AndExpr     = CompareExpr { "&&" CompareExpr } .
CompareExpr = SumExpr [ RelOp SumExpr ] .
SumExpr     = ProductExpr { ( "+" | "-" ) ProductExpr } .
ProductExpr = UnaryExpr { ( "*" | "/" | "%" ) UnaryExpr } .
UnaryExpr   = ( "!" | "-" ) UnaryExpr | PostfixExpr .
PostfixExpr = Primary { Selector | Index | Macro } .
Selector    = "." name .
Index       = "[" Expr "]" .
Macro       = "." macro_name "(" name "," Expr ")" .
macro_name  = "all" | "count" | "distinct_by" | "exists" | "exists_one" | "filter" | "flat_map"
            | "group_by" | "map" | "max_by" | "min_by" | "sort_by" | "sort_desc_by" .
Primary     = Literal | Let | Fold | Case | Invocation | TypeArg | RecordExpr | ListExpr
            | "(" Expr ")" | name .
Literal     = decimal | unsigned | text | "true" | "false" | "null" | "unit" .
Let         = "let(" name "," Expr "," Expr ")" .
Fold        = ( "fold(" | "foldl(" ) Expr "," Expr "," name "," name "," Expr ")" .
Case        = "case(" Expr "," Arm { "," Arm } ")" .
Arm         = CasePattern ":" Expr .
CasePattern = text | name [ "(" name ")" ] .
Invocation       = name "(" [ Expr { "," Expr } ] ")" .
TypeArg     = type_name .
RecordExpr  = "{" [ Binding { "," Binding } ] "}" .
ListExpr    = "[" [ Expr { "," Expr } ] "]" .

Names    = "[" [ name { "," name } ] "]" .
Quantity = positive | "(" Expr ")" .
Count    = unsigned | "(" Expr ")" .
Duration = span | "(" Expr ")s" | "(" Expr ")ms" .

Errors = "[*]" | "[" error_code { "," error_code } "]" .

Retry     = Repeat RateLimit .
Repeat    = "  retry none" newline | Retrier { Retrier } .
Retrier   = "  retry on=" Errors " max=" positive " int=" span " bo=" factor
            " cap=" span " jit=" ( "none" | "full" ) newline .
RateLimit = "  ratelimit none" newline
          | "  ratelimit on=" Errors " wait=" span " max_waits=" positive " jit=" ( "none" | "full" ) newline .

Outcomes = "  ok" Route newline Handler { Handler } .
Handler  = "  err on=" Errors " class=" name " next=" name newline .

Pass = "pass" Uses "  pass" Route newline .

Choice = "choice" Uses When { When } "  else" Route newline .
When   = "  when cond=(" Expr ")" Route newline .

Wait = "wait" Uses "  wait " ( "dur=" Expr | "until=" Expr ) " next=" name newline .

Succeed = "succeed" Uses "  succeed out=" Expr newline .

Fail = "fail" Uses "  fail err=" Expr " cause=" Expr newline .

Task = "task" Uses "  invoke mode=" ( "req" | "sync" | "token" | "worker" ) " act=" name
       " caps=" Names " to=" Duration " hb=" ( "none" | Duration )
       " idem=" ( "none" | "logical" ) " token=" ( "none" | "ctx.task.token" )
       " args=" Expr newline Retry { Expect } Outcomes .

Http = "http" Uses "  http m=" ( "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE" )
       " target=" name " path=" Expr " caps=" Names " secret=" name " to=" Duration
       " hb=none idem=" ( "none" | "logical" ) " hdr=" Expr " qry=" Expr " body=" Expr
       newline Retry { Expect } Outcomes .

Parallel = "parallel" Uses Branch Branch { Branch } "  join " ( "list" | "record" | "first" ) " fail=" ( "fast" | "settle" ) newline Repeat Outcomes .
Branch   = "  branch id=" name " graph=" name " arg=" Expr newline .

Map       = "map" Uses "  map mode=" ( "lane" | "child_run" ) " label=" name " max_items=" positive
            " conc=" Quantity " tol_cnt=" Count " tol_pct=" Count newline
            Source Selection Batcher Processor Sink Repeat Outcomes .
Source    = "  items value=" Expr newline | Reader Decode .
Reader    = "  source id=" name " caps=" Names " to=" Duration " args=" Expr newline .
Decode    = "  decode none" newline
          | "  decode from=" ( "object" | "listing" | "athena" | "inventory" ) " format=" Format
            " type=" type_name newline .
Format    = "json pointer=" text | "jsonl" | "parquet"
          | "csv header=" ( "first" | "[" text { "," text } "]" )
            " delim=" ( "comma" | "pipe" | "semicolon" | "space" | "tab" ) .
Selection = "  selector value=" Expr newline .
Batcher   = "  batcher none" newline
          | "  batcher max_items=" Quantity " max_bytes=" Quantity " input=" Expr newline .
Processor = "  processor graph=" name newline .
Sink      = "  sink collect" newline
          | "  sink id=" name " caps=" Names " to=" Duration " args=" Expr newline Encode .
Encode    = "  encode none" newline
          | "  encode format=" ( "json" | "jsonl" ) " shape=" ( "full" | "compact" | "flat" ) newline .

Reduce = "reduce" Uses "  reduce label=" name " max_items=" positive " init=" Expr newline
         Source Selection Processor Repeat Outcomes .

Loop = "loop" Uses "  loop max=" positive " init=" Expr " graph=" name " until=(" Expr
       ") exhausted=" ( "fail" | "return" ) newline Repeat Outcomes .

Call = "call" Uses "  call mode=" ( "wait" | "start" ) " flow=" name " caps=" Names
       " to=" Duration " args=" Expr newline Retry { Expect } Outcomes .

Ask = "ask" Uses "  ask role=" name " caps=" Names " to=" Duration " value=" Expr newline { Expect } Outcomes .

Event = "event" Uses "  event name=" name " caps=" Names " to=" Duration " since=" ( "run" | "wait" ) " key=" Expr newline { Expect } Outcomes .

Observe = "observe" Uses "  observe kind=" ( "time" | "uuid" | "random" ) newline Outcomes .

ReportFail = "report_fail" Uses "  report target=" name " caps=" Names " to=" Duration
             " value=" Expr newline .
```

## Appendix F: Canonical encoding

`W` is the canonical encoding of a value. It defines [cost](#cost), [operation keys](#operation-identity) and [`mix`](#numbers). Each value has one encoding. It begins with a one-byte tag. Numbers are big-endian. Lengths and counts are unsigned 32-bit integers.

| Tag, in hexadecimal | Value | Following bytes |
| --- | --- | --- |
| `00`, `01`, `02`, `03` | `null`, `false`, `true`, `unit` | None |
| `04` | `int` | Eight bytes, two's complement |
| `05` | `float` | Eight bytes, binary64 |
| `06` | `instant` | Eight bytes, seconds since 1970-01-01T00:00:00Z |
| `07` | `string` | Byte length, then UTF-8 |
| `08` | `bytes` | Byte length, then the bytes |
| `09` | `list` | Count, then each item |
| `0a` | tuple | Count, then each member |
| `0b` | record | Count, then each field name as a `string` and its value, in ASCII order of names |
| `0c` | `variant` | The alternative's name as a `string`, then the payload |
| `0d` | `none()` | None |
| `0e`, `0f`, `10` | `some`, `ok`, `error` | The payload |
| `11` | An administrative number, never part of a program's data | Eight bytes, unsigned |
| `12` | `dict` | Count, then each key and its value, in order of keys |

For example, `[1]` is `09 00 00 00 01 04 00 00 00 00 00 00 00 01`, which is 14 bytes. A decoder accepts exactly this form and refuses trailing bytes, other orders and duplicate keys.

## Appendix G: CUE parity

The [CUE specification](https://github.com/cue-lang/cue/blob/master/doc/ref/spec.md) is the model for Flow's types. This table goes through it. **Excluded** marks what Flow leaves out, with the reason.

| CUE | Flow | Notes |
| --- | --- | --- |
| Top `_`, bottom `_\|_` | The same | `_` cannot be the type of a value. Bottom in a program is an error before the run. |
| Values are types | The same | |
| Subsumption `⊑` | The same | [Decided](#deciding-inclusion) exactly |
| Unification `&`, disjunction `\|` | The same | Commutative, associative and idempotent |
| Defaults `*` | The same pairs and rewrite rules | They act on incoming data only. [Defaults](#defaults) |
| `null`, `bool`, `int`, `float`, `string`, `bytes` | The same names | `int` is 64 bits and `float` is binary64. CUE keeps arbitrary precision, whose cost has no bound. |
| `number` | Excluded | Write `int\|float`. Arithmetic needs one kind. |
| `int8` … `uint32`, `rune` | The same | `int64` is the whole of `int`. Wider and unsigned 64-bit types do not fit it. |
| Bounds `>=0&<=10`, `!="x"` | The same | |
| `=~"re"`, `!~"re"` | The same | They match the whole text. CUE matches anywhere in it. |
| `len(x)`, `strings.MaxRunes`, `list.MaxItems` | `len<=10` | One spelling for every length. Text counts bytes. |
| Structs `{a:T}` | Records | |
| Definitions `#Name` | `#name` | Names are in lower case |
| Closed structs, `close` | Every record is closed | CUE closes definitions. In Flow every type is treated as one. |
| Open structs, `...` | `{a:T,...}` | A constraint and never the type of a value |
| `...T` for the remaining fields | Excluded | CUE's own document marks it as not implemented. Use a dictionary. |
| Optional field `a?:T` | The same | Read as `option(T)` |
| Required field `a!:T` | The same spelling | In CUE a plain field in another operand satisfies it. In Flow only data does, because a Flow type is never the data itself. |
| Pattern constraint `{[P]:T}` | A dictionary, or a constraint met with a record | One pattern for each type. With several, the type of an entry would depend on its key. |
| Embedding, `#Base...` | `{#base...,b:T}` | Of a record, in a type. An embedding without `...` is excluded, because a closed one allows no more fields. |
| Lists `[...T]` | The same | The length needs a bound |
| `[A,B]` | A tuple | A tuple and a list are different kinds |
| `[A,...T]` | Excluded | Put a tuple and a list in a record |
| References to fields | A sibling in a bound | A reference that computes, such as `a: b+1`, belongs in an expression, which can be proved total |
| The same field given twice | `E_DUPLICATE` in one file | The host's and the source's declaration of one name do unify |
| `for`, `if` and `let` in structs | Excluded in types | A type must expand to a fixed tree. In expressions, use [macros](#macros), a conditional and `let`. |
| Dynamic fields, interpolation | Excluded | The set of fields would depend on data. Use a dictionary and `format`. |
| Aliases `~(X)`, `self` | Excluded | A declared name does the same |
| Hidden fields `_a`, `_#A` | Excluded | Nothing is hidden from the reader |
| `and`, `or`, `matchN`, `matchIf`, function validators | Excluded | Write `&` or `\|`. Conditions between fields are [assertions](#assertions) or a `variant`. |
| `div`, `mod` and the other functions | [Built-in functions](#built-in-functions) | The catalog is closed |
| Attributes `@go(...)` | `@"wire"` only | An annotation that a tool may read and the language ignores can hide meaning |
| Reference and structural cycles | `E_CYCLE` | CUE allows some. Every Flow type is finite. |
| Packages, modules and imports | Excluded | One file, no dependencies. Shared types come from the host contract by name. |
| Incomplete values | Excluded | Every expression has a value |
| Optional commas and free layout | Excluded | There is [one form](#canonical-form) |

Flow adds `instant`, `unit`, `option`, `result` and `variant`, which give `case` a closed set of alternatives to cover.

## Appendix H: Tiger Style

[Tiger Style](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md) is how TigerBeetle is written. This table goes through it. A **rule** stops compilation. An **engine** entry binds whoever builds a runtime. **No** marks what has no meaning for a workflow or cannot be decided by a compiler, with the reason.

### Safety

| Principle | Kind | In Flow |
| --- | --- | --- |
| Simple, explicit control flow | Rule | A graph is acyclic and every edge points down the page. `E_CYCLE`, `E_FORMAT`. |
| No recursion | Rule | Graphs form a tree, types are finite and calls between flows have no cycle. `E_OWNER`, `E_CYCLE`. |
| Few abstractions | Rule | The states and functions are a closed list. `E_SYNTAX`, `E_UNKNOWN`. |
| A limit on everything | Rule and engine | Written bounds on types, collections, loops, retries, time and budget. `E_UNBOUNDED`, `E_LIMIT`, `E_WORK`, `E_TIMEOUT`. Bounded queues in the engine. |
| A loop that cannot end is asserted | No | No loop without an end can be written |
| Explicitly sized types | Rule | `int` is 64 bits everywhere, with sized names for less |
| Assert arguments, results and invariants | Rule | `requires`, `ensures`, `assert`. `E_ASSERT`. |
| At least two assertions for each function | Rule | The function is a graph. `E_DENSITY`. Redundant assertions count. For each graph, `flow check` and `flow build` report how many are redundant and how many are not. |
| Pair assertions | Rule and engine | A caller and a graph both hold to `requires`. A bound in a type is tested again by an assertion. Every assertion is proved and then tested. The engine checks data before writing and after reading. |
| A true assertion as documentation | Rule | Allowed if it could be false for some value of its kinds. `E_VACUOUS`. An assertion that the declared types alone imply is redundant. It is allowed and reported, not refused. |
| Split compound assertions | Rule | `E_SPLIT` |
| Assert an implication | Rule | `!a\|\|b` |
| Assert relations of constants | Rule | An assertion may read `c`, and it is proved before anything runs |
| Assert the positive and the negative space | Rule | A `never` in every graph. `E_DENSITY`. |
| Test exhaustively, valid and invalid | Engine | [Simulation](#simulation). For the program itself a proof covers every input. |
| Crash on a broken assertion | Engine | The hard fault `AssertFailed` |
| All memory reserved at the start | Engine | [Engine requirements](#engine-requirements) 3 and 4. The sizes come from the proof. |
| Smallest scope, fewest variables | Rule | A graph sees its input only, slots cannot be reassigned and nothing is unused. `E_SCOPE`, `E_SETS`, `E_UNUSED`. |
| 70 lines for a function | Rule | 70 lines for a graph. `E_SIZE`. |
| Control flow in the parent, pure leaves | Rule | States choose and expressions compute. An expression cannot have an effect. |
| Every warning, at the strictest setting | Rule | There are only errors |
| Do not act directly on outside events | Engine | Engine requirement 8 |
| Split compound conditions | Rule | `E_SPLIT` on `when` |
| Every `if` considers its `else` | Rule | `else` is required, `case` is exhaustive and every arm can be taken. `E_CASE`, `E_DEAD`. |
| State invariants positively | Rule | `!` on a comparison is not canonical. `E_FORMAT`. |
| Handle every error | Rule | `on=[*]` last and every declared code by name. `E_HANDLER`, `E_UNHANDLED`. |
| Always say why | No | A compiler cannot tell a reason from filler, and required filler hides real reasons. Comments are there for it, and a person reads them. |
| Pass options explicitly | Rule | No optional fields. What is not used says `none`. `E_SYNTAX`. |
| No technical debt | Rule | `E_DEBT`, `E_UNUSED`, `E_DEAD`. No warnings to postpone. |

### Performance

| Principle | Kind | In Flow |
| --- | --- | --- |
| Sketch the cost of network, disk, memory and CPU first | Rule | The checker computes the worst case of sends, history, memory and work, and the contract limits each. `E_WORK`. |
| Slowest resource first | Engine | The order in which to optimize. It is advice and nothing can test it. |
| Control plane and data plane apart | Engine | Engine requirements 1, 2 and 8 |
| Batch | Engine | Engine requirement 8. `batcher` in a `map`. |
| Predictable work for the CPU | Engine | Engine requirements 1, 6 and 7 |
| Do not depend on the compiler's optimizer, extract hot loops | No | These concern the engine's own source code |

### Developer experience

| Principle | Kind | In Flow |
| --- | --- | --- |
| The right nouns and verbs | No | Taste cannot be decided. A reviewer judges names. |
| `snake_case` | Rule | The only spelling a name can have. `E_SYNTAX`. |
| No abbreviations | Rule, in part | No one-letter names. `E_NAME`. A compiler does not know which words are short forms. The fixed fields of Flow, such as `hb` and `bo`, keep the short names of edition 1.5 and are defined once each. |
| Units and qualifiers last | Rule | `E_UNIT`, which also checks that two different units do not meet. |
| Related names of equal length, prefixes for helpers, callbacks last | No | There are no helpers or callbacks, and alignment does not change a canonical line |
| Important things first | Rule | The root graph first, the start state first. `E_FORMAT`. |
| One meaning for a name | Rule | `E_SHADOW`, `E_DUPLICATE` |
| Named arguments | Rule | `args` is a record, and every field is written by name |
| Descriptive commit messages | No | History of the repository and not of the program |
| Comments are sentences | Rule | `E_FORMAT` |
| No duplicates or aliases of a variable | Rule, in part | A slot is written once and cannot go out of date. A copy is allowed, because two paths that meet must supply the same slot. |
| Pass large values by reference, build in place | Engine | The engine's own source code |
| Check close to use | Rule | The facts of a guard hold only on its own edge, and grants are checked again at dispatch |
| Simple result types | Rule, in part | No `null` in place of an absent value. `option` and `result` must be taken apart. |
| Run to completion, so that preconditions still hold | Rule and engine | Slots never change, so what held on entry holds after any suspension |
| Buffer bleeds | Engine | Engine requirement 11. In the language, every encoding has [one form](#appendix-f-canonical-encoding). |
| Index, count and size are different | Rule | `E_UNIT`, `E_INDEX` |
| Show how a division rounds | Rule | `/` does not apply to integers. `E_TYPE`. |
| Use the formatter | Rule | `E_FORMAT` |
| Four spaces of indentation | No | Flow has one level, of two spaces |
| 100 columns | Rule, in part | For comments. A clause is one line so that a finding and a review point at one thing, and its length is limited by the limits on expressions and by 256 bytes. |
| Braces on `if` | No | There is no block syntax to forget |
| No dependencies | Rule | No imports, plug-ins or host functions. `E_SYNTAX`. |
| One small toolbox | Rule | One command, `flow` |

## Appendix I: Ideas from Rattle, Blood and Lean

Flow takes the following from three languages that make a compiler the judge of code it did not write. The descriptions are of their public documents as read on 2027-01-01.

| Source | There | In Flow |
| --- | --- | --- |
| [Rattle](https://github.com/anthropics/rattle) | Functions carry `requires` and `ensures`, and a build fails while a proof is missing | [`requires` and `ensures`](#assertions) on every graph |
| Rattle | Its [threat model](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md) asks people to review the contracts, and its instructions for agents forbid weakening one to get a pass | The host owns the contract, and `E_NARROW` and `E_RATCHET` refuse the weakening. See [Conditions on the program](#conditions-on-the-program). |
| Rattle | Proof generation is not trusted, because a checker checks its output. The front end that produces the goals is trusted, and the document says so. | The [kernel](#certificates), and the same admission about the goal generator. Before a start, resume or redrive, every goal is generated again, and Z3 does not run, because its answer is not trusted without a certificate. |
| Rattle | Programs can be built without proofs, with no guarantee | No such build |
| Rattle | A contract can say less than it seems to | `E_VACUOUS` catches one form of it. Review remains for the rest. |
| [Blood](https://github.com/anomalyco/blood) | A function lists the services it `needs` and the errors it `fails` with, and an error that is not named does not compile | `caps` and grants for services. Every declared error is named by a handler, or `E_UNHANDLED`. |
| Blood | Its compiler's own verifier has no `assume` operation and no flag to go without proof | The same rule, in [Strictness](#strictness) |
| Blood | Types restricted by `where` | Bounds in [types](#types), which are proved and not tested on assignment |
| Blood | A checker prints findings as JSON for tools | [Diagnostics](#diagnostics), in one format only |
| Blood | Tests run under a seed that replays a failure | [Simulation](#simulation) |
| [Lean](https://lean-lang.org/doc/reference/latest/ValidatingProofs/) | A small kernel checks terms that large tactics produce | The kernel checks certificates that Z3 leads to. Before a start, resume or redrive, the kernel checks every certificate again. |
| Lean | `sorry` stands for a missing proof, and a command lists the axioms a theorem rests on | Nothing stands for a missing proof, and an author cannot state an axiom |
| Lean | For a proof that may mean to deceive, the statement is written separately in a trusted place and compared | The contract is that statement. A program is always treated as if it might deceive. |

Flow's proofs are smaller than those of Rattle or Lean. It has no proof language, and the author writes no proofs. It proves what its [conditions](#verification-conditions) list, in linear arithmetic and regular languages. In return the answer is always found or refused without help.

## Appendix J: Moving from YAML

Flowlang replaces YAML. YAML takes no new features and is retired when an engine runs Flow. Until then YAML is what runs, as [Flowlang status](flowlang-status.md) records. The YAML constructs are defined in the [runtime contract](../velvet-ballistics-MASTER.md).

| YAML | Flow |
| --- | --- |
| `version` | `wf v=1 edition=1.6` |
| `name` | `name` in the header |
| `when: manual`, `schedule`, `event`, `webhook` | `trigger kind=...` |
| `inputs` | The root graph's input type |
| `vars` | `const` |
| `secrets` | A credential alias in the contract. A program cannot hold a secret. |
| `result` | The root graph's result type and its `succeed` |
| `examples` | None. A program holds no fixtures. Tests belong to the host. |
| `set`, `save` | [`pass`](#pass) |
| `do`, `run` | [`task`](#task), [`http`](#http) or [`call`](#call) |
| `choose` | [`choice`](#choice) |
| `for_each` | [`map`](#map) with `mode=lane`. `at_once` is `conc`. |
| `together` | [`parallel`](#parallel) |
| `collect` | A `map` or `reduce` with a `source`, which reads the pages, or a [`loop`](#loop) that carries a cursor |
| `reduce` | [`reduce`](#reduce), or `foldl` when a step has no effect |
| `repeat` | [`loop`](#loop) |
| `wait` | [`wait`](#wait), or [`event`](#event) |
| `ask` | [`ask`](#ask) |
| `finish` | [`succeed`](#succeed), or [`fail`](#fail) |
| `try_again` | [Retriers](#retry) |
| `on_error` | `err` lines. In YAML the handler is a step that also runs after a success if the order of steps reaches it. In Flow only an error leads to it. |
| `then`, and the order of steps | `next` on every exit. Order decides nothing. |
| `if` on a step | A `choice` before it |
| `$input.x`, `$vars.x` | `in.x`, `c.x` |
| `$step_id.x` | A slot, `v.x`, written by that step |
| `$loop_name.x` | `item`, `index` or `carry` |
| `$error.x` | `err.code`, `err.cause`, `err.class` and `err.origin`. YAML reserves the name and does not implement it. |
| `$attempt.x`, `$total.x` | `ctx.step.retry_count`, `carry` |
| `and`, `or`, `not` | `&&`, `\|\|`, `!` |
| `length`, `empty`, `append_if` | `len`, `len(xs)==0`, `p?append(xs,e):xs` |
| `contains`, `starts_with`, `ends_with`, `has`, `append`, `merge`, `sum`, `unique` | The same names |
| `exists`, `count` | `is_some` or `.exists(x,p)`, and `len` or `.count(x,p)` |

To move a workflow:

1. The host writes the contract: types, grants, limits, runtime and conditions. YAML files have most of this nowhere, so it is new work. `flow contract CONTRACT` checks its form.
2. Write the program from the table and bring it through the compiler.
3. Run both on the same recorded inputs, with services that are simulated, and compare the results.
4. A person approves the program and the contract, as a separate record (see [Approval](#approval)). Then point the alias at the new deployment. Runs that have started in YAML end in YAML.

No tool converts a file unseen. A YAML file does not say what its types, limits and errors are, and a converter that guessed would invent them.

## Appendix K: Instructions for an agent

This is the whole procedure for an automated author. It adds no rule.

1. Read the host contract. You cannot change it, and another contract does not help, because the engine uses its own. `flow contract CONTRACT` is the host's tool, and it checks the contract's form.
2. Write one `.vl` file. Begin each graph with its `requires` and `ensures`. State what must be true before you write the states that make it true. Never pad with redundant assertions, since the counts are reported.
3. Run `flow fmt FILE` and replace the file with the output.
4. Run `flow check FILE --contract CONTRACT`. On exit code 1, take the first finding. Go to its `line`, make the fact in `need` true and use the kind of edit in `fix`. Then return to step 3.
5. If a finding says `ask_host`, or a `need` cannot be made true, stop. Report the finding and the reason. Never remove an assertion, widen a type, catch an error in order to ignore it or split a program to hide a cost. The compiler refuses most of these, and a person sees the rest.
6. Run `flow build FILE --contract CONTRACT --out ARTIFACT`. The work is done when it exits with 0, and not before. Approval comes after the build. It changes neither digest, so the artifact stays valid. Exit code 4 means that nothing was decided. Run it again, and report it if it stays.
7. Report the result to the person who approves it: what the program does, each `expect`, each handler that gives up, and each handler for `Uncertain`. Those are the places where the proof ends and the outside world begins.
