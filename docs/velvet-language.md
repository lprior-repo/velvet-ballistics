# The Flowlang Specification

Language edition 2.0

This document defines the language. [The Formal Foundation](flowlang-formal.md) is its second part. It gives the language a mathematical meaning and proves the guarantees, on paper and not by machine. [Flowlang status](flowlang-status.md) records what the tools in this repository implement.

## Contents

- [Introduction](#introduction)<br>[Principles](#principles)
- [Notation](#notation)
- [Source code representation](#source-code-representation)<br>[Source limits](#source-limits)
- [Lexical elements](#lexical-elements)<br>[Comments](#comments) · [Tokens](#tokens) · [Reserved words](#reserved-words) · [Layout](#layout)
- [Program structure](#program-structure)<br>[Ordering and omission](#ordering-and-omission) · [Graphs](#graphs) · [Slots](#slots) · [Routes](#routes) · [Derived facts](#derived-facts) · [Names and units](#names-and-units) · [Functions](#functions) · [Modules](#modules) · [Assertions](#assertions) · [Triggers](#triggers)
- [Canonical form](#canonical-form)
- [Types](#types)<br>[Kinds and their values](#kinds-and-their-values) · [Custom types](#custom-types) · [Predeclared types](#predeclared-types) · [The value lattice](#the-value-lattice) · [Meet rules](#meet-rules) · [Records](#records) · [Text patterns](#text-patterns) · [Defaults](#defaults) · [Type declarations](#type-declarations) · [Host types and effective types](#host-types-and-effective-types) · [Explicit bounds](#explicit-bounds) · [Deciding inclusion](#deciding-inclusion) · [Joining control paths](#joining-control-paths) · [Logical size](#logical-size) · [Decoding JSON](#decoding-json) · [Encoding JSON](#encoding-json)
- [Constants](#constants)
- [Expressions](#expressions)<br>[Grammar of expressions](#grammar-of-expressions) · [Names in scope](#names-in-scope) · [Interpolation](#interpolation) · [Records, lists and tuples](#records-lists-and-tuples) · [Comprehensions](#comprehensions) · [Pipelines](#pipelines) · [Claims](#claims) · [Typing](#typing) · [Evaluation](#evaluation) · [Operators](#operators) · [Context values](#context-values) · [Cost](#cost)
- [Matching](#matching)<br>[Patterns](#patterns) · [Clauses and guards](#clauses-and-guards) · [Coverage](#coverage)
- [Built-in functions](#built-in-functions)<br>[General](#general) · [Numbers](#numbers) · [Lists](#lists) · [Folds](#folds) · [Functions that take a body](#functions-that-take-a-body) · [Dictionaries](#dictionaries) · [Text](#text) · [Encoding, hashing and JSON](#encoding-hashing-and-json) · [Time functions](#time-functions) · [Transformations](#transformations)
- [States](#states)<br>[Common parts](#common-parts) · [States that move on](#states-that-move-on) · [Case](#case) · [Wait](#wait) · [Task](#task) · [HTTP](#http) · [Parallel](#parallel) · [Map](#map) · [Reduce](#reduce) · [Loop](#loop) · [Call](#call) · [Ask](#ask) · [Event](#event) · [Observe](#observe)
- [Execution](#execution)<br>[Runs](#runs) · [Steps](#steps) · [Waiting](#waiting) · [Deadlines](#deadlines) · [Cancellation](#cancellation) · [Evaluation and commit](#evaluation-and-commit)
- [Effects](#effects)<br>[Operation identity](#operation-identity) · [Intent and outcome](#intent-and-outcome) · [Repeating an effect](#repeating-an-effect) · [Unresolved effects](#unresolved-effects)
- [Errors](#errors)<br>[Error names](#error-names) · [Hard faults](#hard-faults) · [Propagation](#propagation)
- [Durability](#durability)<br>[History](#history) · [Late writes](#late-writes) · [Resume](#resume) · [Redrive](#redrive)
- [The engine](#the-engine)<br>[Engine requirements](#engine-requirements) · [Simulation](#simulation)
- [The host contract](#the-host-contract)<br>[Limits](#limits) · [Grants](#grants) · [Conditions on the program](#conditions-on-the-program) · [Public data](#public-data) · [Program identity](#program-identity)
- [Verification](#verification)<br>[Admission](#admission) · [Verification conditions](#verification-conditions) · [Symbolic values](#symbolic-values) · [Facts about results](#facts-about-results) · [Merging facts](#merging-facts) · [Accumulators and carries](#accumulators-and-carries) · [Maps of any size](#maps-of-any-size) · [Budgets](#budgets) · [The logic](#the-logic) · [Certificates](#certificates) · [Determinism](#determinism) · [Theorems](#theorems) · [Evidence](#evidence) · [When the check runs](#when-the-check-runs) · [Diagnostics](#diagnostics)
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
- [Appendix J: Moving to Flow](#appendix-j-moving-to-flow)
- [Appendix K: Instructions for an agent](#appendix-k-instructions-for-an-agent)
- [Appendix L: Gleam parity](#appendix-l-gleam-parity)

## Introduction

Flowlang, or Flow for short, is a language for workflows. It replaces YAML as the source language of this engine. [Appendix J](#appendix-j-moving-to-flow) maps the old notations to this one. A program is one text file with the suffix `.vl`. It describes a graph of typed states that compute values, choose paths, wait, call services, fan out over collections and end in a result or a failure.

Flow has five parts.

- **States** control execution. They cover the work of every state in the [Amazon States Language](https://states-language.net/spec.html), waiting included, and each has an exact bound. [Appendix A](#appendix-a-step-functions-parity) maps every ASL construct and lists the few that Flow leaves out.
- **[Flow expressions](#expressions)** compute on data. They are pure and total. Types form a lattice in the manner of [CUE](https://cuelang.org/docs/concept/the-logic-of-cue/), and comprehensions, interpolation and modules follow it too. Operators follow [CEL](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md), and folds follow [Dhall](https://docs.dhall-lang.org/references/Built-in-types.html).
- **[Matching](#matching)** is the only way to choose. Custom types, patterns and exhaustive `case` come from [Gleam](https://tour.gleam.run/), and Flow applies them to data, to the outcome of every operation and to every set of errors. There is no null, no exception and no catch-all over a closed type.
- **[Verification](#verification)** decides whether a program may run. A checker generates proof obligations from the program and discharges them with a pinned build of Z3. A small separate kernel then checks each proof. A program with one undischarged obligation does not run.
- **[The compiler](#the-compiler)** is the only way from a source file to something an engine will execute. The engineering rules of [Tiger Style](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md) are compile errors here. [Appendix H](#appendix-h-tiger-style) traces each one.

There is one language and one [runtime](#execution). A run that finishes in a millisecond and a run that waits a year for an answer follow the same rules.

The author of a program is not trusted. The author may be a language model. A **host**, which is trusted, supplies a [host contract](#the-host-contract) that fixes what the program may receive, return, call and spend. Nothing written in a program can widen the contract.

This is a complete program. It divides two numbers and returns zero when the divisor is not positive.

```vl
vl 2.0 divide within:2s bytes:4096 on:manual
graph main(#request) -> #quotient
  requires in.value>=0
  ensures out<=in.value
  // A divisor of zero or less has no quotient here.
  guard: case in.divisor
    ..0 -> end 0
    1.. -> calculate
  calculate -> end div_floor(in.value,by:in.divisor)
    never in.divisor==0
```

The division is legal because the only way into `calculate` is the clause `1..`, which carries the fact `in.divisor>=1`. If the first pattern were `..-1`, the compiler would refuse the program twice over: with `E_CASE` and the missing pattern `0`, and, once `0` was sent to `calculate`, with `E_DIV_ZERO`. `E_ASSERT` would join it, because the `never` line would be false. The `requires`, `ensures` and `never` lines are [assertions](#assertions). The checker proves each of them, and a program without them does not compile. The types `#request` and `#quotient` come from the host, whose `#request` never has a negative `value`.

### Principles

Every rule in this document serves one of these.

1. **One spelling.** For each thing that can be said there is one way to say it and one layout for it.
2. **Write what was decided, derive what follows.** The author writes each bound, time limit, error, authority and claim. The compiler derives everything that those determine, such as which slots a state reads, and [shows it](#derived-facts). Nothing is silently assumed.
3. **Every case, by name.** A choice covers what can happen, and the compiler knows what can happen.
4. **Proved or refused.** There are no warnings, no suppressions and no second way in.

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

Production names in lower case are **tokens**, and the productions of a token match characters with nothing between them. Production names in `CamelCase` match a sequence of tokens. Terminals stand between double quotes or back quotes. [Layout](#layout) says where a space stands between two tokens. Three tokens describe line structure: `nl` is the end of a line, `i1` the end of a line and two spaces, and `i2` the end of a line and four spaces.

[Appendix E](#appendix-e-complete-grammar) collects every production. The word **must** states a requirement. A program that breaks one is refused with the named code. Every code is an error. Flow has no warnings.

## Source code representation

Source text is Unicode encoded in UTF-8, with no byte order mark. Text is not normalized. Two strings are equal only when their scalar values are equal.

```ebnf
unicode_char = /* any Unicode scalar value except U+0000…U+001F and U+007F */ .
lower        = "a" … "z" .
upper        = "A" … "Z" .
digit        = "0" … "9" .
nonzero      = "1" … "9" .
nl           = "\n" .
i1           = "\n  " .
i2           = "\n    " .
```

1. Every line ends with LF, including the last. CR, tabs and every other control character are forbidden.
2. Blank lines and trailing spaces are forbidden.
3. A line is indented by zero, two or four spaces, and the indentation is part of the syntax. A declaration or a `graph` line starts in the first column, what belongs to it starts after two spaces, and what belongs to a state starts after four.
4. A line is never continued. There is no way to break one.

Text that breaks a rule of this section or of [Layout](#layout) and can still be read is `E_FORMAT`, and [Canonical form](#canonical-form) says how to repair it. Anything else that does not match the grammar is `E_SYNTAX`. Bytes that are not UTF-8 are `E_UTF8`.

### Source limits

A checker tests each limit before it allocates. A host may lower a limit and cannot raise one. Excess is `E_SIZE`. A graph is the unit that a person reads, so it fits on one screen in both directions. Work that needs more lines is split into graphs. A line that needs more columns is split into functions, constants, slots or smaller types.

| Measure | Maximum |
| --- | ---: |
| Source bytes, comments included | 1,048,576 |
| Columns on one line, in Unicode scalar values | 100 |
| Columns on a line that declares a constant, a type pattern or an import | 1,024 |
| Lines in one graph, comments excluded | 70 |
| Lines in one function, comments excluded | 70 |
| Graphs | 256 |
| States across all graphs | 4,096 |
| Levels of graph ownership, counting the root | 16 |
| Declarations of each kind, those of modules included | 256 |
| Modules, counting those that modules import | 32 |
| Levels of import, and of calls between functions | 16 |
| Fields in one record, or slots written by one route | 64 |
| Branches, retriers or clauses on one state or `case` | 64 |
| Subjects of one `case` | 8 |
| Nesting depth of a type after expansion, and of a pattern | 16 |
| Operators, calls and comprehensions on one path of an expression tree | 32 |
| Nested parentheses | 16 |
| Tokens in one expression | 256 |
| Bytes in one numeric token | 64 |

A type pattern is a type declaration whose whole type is `string` with bounds and one [text pattern](#text-patterns).

## Lexical elements

### Comments

A comment is a whole line that consists of zero, two or four spaces, `//`, one space and text.

1. Comments may appear anywhere after the first line. The first line is always the header. A comment has the indentation of the line below it.
2. A `//` after other text and a block comment are errors.
3. The **canonical source** is the file with every comment line removed, LF included. Parsing, [identity](#program-identity), approval and proof all use the canonical source.
4. Diagnostics count lines in the file as written.
5. The rules about comments apply to the file as written, when `flow check` or `flow build` reads it. A later re-check uses the canonical source, which has none.
6. A comment that contains the word `TODO`, `FIXME`, `HACK` or `XXX` is `E_DEBT`. Unfinished work does not compile.

A comment has no other effect. No tool may treat its words as evidence of what a reviewer approved. Use comments to say why.

### Tokens

```ebnf
name           = lower { lower | digit | "_" } .
constructor    = upper { upper | lower | digit } .
type_name      = "#" name [ "." name ] .
unsigned       = "0" | nonzero { digit } .
positive       = nonzero { digit } .
decimal        = unsigned "." digit { digit } .
duration       = positive ( "s" | "m" | "h" | "d" ) .
factor         = positive [ "." digit [ digit ] ] .
status         = ( "3" | "4" | "5" ) digit digit .
digest         = /* exactly 64 characters, each a digit or one of a … f */ .
text           = `"` { text_char | escape } `"` .
text_char      = /* any unicode_char except U+0022 and U+005C */ .
escape         = `\` ( `\` | `"` | "n" | "r" | "t" ) .
template       = `"` { text_char | escape | hole } `"` .
hole           = `\(` /* an Expr that contains no quotation mark */ `)` .
```

A `name` and a `constructor` have at most 64 bytes, and a `name` does not end in an underscore. Where several tokens match, the longest is taken. Of equal ones the grammar takes the one it can use.

```ebnf
Signed        = "0" | [ "-" ] positive .
SignedDecimal = [ "-" ] decimal .
```

A sign is a token of its own, so `a-5` is a subtraction. `-0` does not exist.

**Durations.** `90s`, `5m`, `12h` and `2d` are whole numbers of seconds, minutes of 60 seconds, hours of 60 minutes and days of 24 hours. A duration is written in the largest unit that divides it, so `60s` is not canonical and `1m` is.

**Templates.** `"exports/\(in.day).csv"` is a text with the value of an expression in it, as in CUE. A `template` has at least one hole. See [Interpolation](#interpolation).

### Reserved words

These words cannot name a graph, a state, a slot, a constant, a function, a module or anything that an expression binds. A record field may have any name.

```text
as ask batch call carry case ctx each end err event expect fail false fn for from graph
http if import in index item let loop map module never null observe out parallel raise rate
read reduce requires ensures assert res retry rows task true unit vl wait write
```

A constructor or an error set must not be called `Ok`, `Error`, `Some` or `None`, and a type must not be called `#option`, `#result` or `#problem`. Those are [predeclared](#predeclared-types). Breaking a rule in this section is `E_SYNTAX`.

### Layout

One space stands in these places, and nowhere else outside a text or a comment.

1. On each side of `->`.
2. After a reserved word of the grammar that is not the last on its line. A label such as `for:`, the `event` of a trigger, and the values `in`, `res`, `err`, `ctx`, `item`, `index`, `batch`, `carry`, `out`, `true`, `false`, `null` and `unit` are not such words.
3. Between two tokens that the grammar puts side by side with no punctuation, as in `retry Timeout max:3` and `fail Declined "No answer."`.
4. After the colon of a state or a branch.
5. Before the `{` of a `case`.

Commas, colons, semicolons, operators and brackets have no space of their own. `in.total_cents-in.tax_cents` and `{id:o.id,total_cents:0}` are the only spellings of what they say.

## Program structure

```ebnf
SourceFile  = Program | Module .
Program     = "vl" "2.0" name "within" ":" duration "bytes" ":" positive "on" ":" Trigger
              { nl Import } { nl Declaration } nl Graph { nl Graph } nl .
Declaration = TypeDecl | ErrorDecl | ConstDecl | Function .
Graph       = "graph" name "(" GraphType ")" "->" GraphType [ "fails" ":" Codes ]
              { i1 Requires } { i1 Ensures } i1 State { i1 State } .
GraphType   = TypeRef | Kind | SizedInt .
State       = name ( "->" Route { i2 Check } | ":" Operation ) .
Operation   = Case | Wait | Task | Http | Parallel | Map | Reduce | Loop | Call | Ask | Event
            | Observe .
```

| Header | Meaning | Limits |
| --- | --- | --- |
| `vl 2.0` | The language and the edition of this specification that the file is written for | Exactly this. Any other edition is `E_PROFILE`. |
| A name | The program's name | |
| `within` | The deadline of a run, from its accepted start | Within the host's limit |
| `bytes` | The largest [logical size](#logical-size) of any one value | Within the host's limit |
| `on` | The [trigger](#triggers) | The one in the host contract |

No other notation in this repository begins with `vl `, so the first three bytes decide what a file is. [Compatibility](#compatibility) lists the others.

### Ordering and omission

1. Declarations stand in this order: imports, types, error sets, constants, functions, graphs. Within each of the first five they are sorted by strictly increasing ASCII bytes of their names.
2. Record fields, the slots of a route, the codes of an error set and the names after `needs` are sorted in the same way. A duplicate is `E_DUPLICATE`. A wrong order is `E_FORMAT`.
3. Clauses, retriers, branches, subjects and list items keep the order the author wrote.
4. Labels stand in the order of the grammar.
5. **What is not written is not there.** No construct has a value that it takes when the author says nothing. A state without a `retry` line makes one attempt. A `map` that does not say `lost` tolerates no lost item. An operation whose grant needs a capability, a heartbeat or a body and whose line has none is refused. Where a limit must exist, leaving it out is `E_SYNTAX`.
6. **Nothing is unused.** A type, constant, function, error set, slot, import or bound name that nothing reads is `E_UNUSED`. `_` stands where a name is not wanted.

### Graphs

A graph is a unit of control with one input, one result, a set of errors and one start state, which is its first. Its states form a directed acyclic graph through their routes.

1. Every route must name a state in the same graph, or it is `E_TARGET`.
2. A cycle of any length is `E_CYCLE`. Repetition is written with [`loop`](#loop), [`map`](#map) or [`reduce`](#reduce).
3. Every state must be reachable from the first, or it is `E_ORPHAN`.
4. Every path ends in `end`, `fail` or `raise`.
5. The first graph is the **root**. Every other graph is used by exactly one branch, `each` line or loop. A second use is `E_OWNER` and no use is `E_ORPHAN`. Graphs therefore form a tree, and a graph cannot invoke itself.
6. A state name is unique in its graph and a graph name is unique in its file.

A child graph sees only the value passed to it. That value is its `in`. It cannot read its parent's slots. Its result and its errors are the only things that return.

**Errors of a graph.** `fails` lists exactly the [errors](#error-names) with which the graph can end: every code after `fail` in it, and every code that reaches a `raise`. A missing or surplus code is `E_FAILS`. A graph that cannot fail has no `fails`. The state that runs a graph must [handle every one](#outcomes), so an error that is added in a child stops the build until each parent says what to do about it.

### Slots

A **slot** is an immutable variable of one graph invocation. A [route](#routes) writes it, and later states read it by its name.

1. A slot is written at most once on any path. Writing one that exists is `E_SETS`.
2. Every expression in a state reads the slots as they were when the state was entered. In `-> next(seen_count:in.count,total_count:seen_count+1)`, `seen_count` is the old one, or an unknown name.
3. All the slots of a route become visible together when the route commits.
4. A slot is **live** at a state if that state, or one that can follow it, reads it. Where paths meet, every path must carry every live slot, with [compatible](#typing) types, or it is `E_JOIN`. The slot's type after the meeting point is the [join](#joining-control-paths) of the incoming types. A missing slot never becomes an empty value.
5. A slot is dropped where it is no longer live. Writing a slot that is not live at the target is `E_UNUSED`.

Slots, constants, functions, bound names and modules share one namespace, and no name hides another.

### Routes

A route is how a state is left.

```ebnf
Route = name [ "(" Field { "," Field } ")" ] | "end" Expr | "fail" constructor Expr | "raise" .
Field = name ":" [ Expr ] .
```

| Route | Effect |
| --- | --- |
| `pay` | Enters state `pay` |
| `pay(amount_cents:in.cents,approved:true)` | Writes the slots and enters state `pay` |
| `end E` | Ends the graph with result `E` |
| `fail Declined E` | Ends the graph with the error `Declined` and the cause `E`, a `string` of at most 256 bytes |
| `raise` | Ends the graph with the error that this clause is handling, its code and cause unchanged. Allowed only on a clause that names errors. |

**Short fields.** `name:` with no expression means `name:name`. It is the only spelling of that, in routes, records, constructors and labelled arguments. `name:name` is `E_FORMAT`.

### Derived facts

The compiler derives the following and the source does not state them. `flow show` prints them for each state, and the [artifact](#the-compiler) holds them, so that a reviewer sees what an author did not have to write.

| Derived | From |
| --- | --- |
| What each state reads and writes, and which slots are live in it | The expressions and routes |
| The type and the proved range of every slot and bound name | [Typing](#typing) and [facts](#facts-about-results) |
| The errors that each operation can end in | Its kind, its grant and the graphs it runs |
| Which graph uses which, and the root | The states |
| The credential, the origin, whether an operation mutates and whether it is deduplicated | The grant |
| The identity under which each `map` unit and called run is recorded | The names of the graphs and states |
| The worst case of every resource | [Budgets](#budgets) |

### Names and units

1. A declared name has at least two characters. One letter is allowed only for a name bound inside an expression or a pattern. A shorter name is `E_NAME`.
2. A numeric name ends in its unit, as `latency_seconds` and `total_cents` do. `min` or `max` may follow, as in `latency_seconds_max`, so that related names sort together. The rule covers every slot, constant, parameter, record field, constructor field and dictionary field of kind `int` or `float` that the source declares or writes. A missing unit is `E_UNIT`.
3. The units are the words in this table and those that the host contract adds. Names from a host type and names fixed by a built-in are exempt. An outside name that does not fit is given a [wire name](#records), as in `price_cents@"price":#cents`.

| Measure | Words |
| --- | --- |
| Count and place | `count`, `index`, `number`, `id`, `rank`, `version`, `seed` |
| Size | `bytes`, `chars`, `items`, `pages` |
| Time | `seconds`, `minutes`, `hours`, `days`, `year`, `month`, `day`, `hour`, `minute`, `second`, `weekday` |
| Money | `cents` |
| Scale | `percent`, `ratio`, `points` |
| Network | `port`, `status` |

An index, a count and a size are different things. The suffix makes a mixture visible, and the [range proofs](#verification-conditions) catch the error that remains.

### Functions

A function names a pure computation. It cannot perform an effect, read a slot or read `in` of a graph.

```ebnf
Function = "fn" name "(" Param { "," Param } ")" "->" GraphType
           { i1 Requires } { i1 Ensures } i1 "end" Expr .
Param    = name ":" GraphType .
```

```vl decl
#amount:int&>=0&<=1000000
fn net_cents(gross_cents:#amount,tax_cents:#amount) -> #amount
  requires gross_cents>=tax_cents
  ensures out<=gross_cents
  end gross_cents-tax_cents
```

1. A call gives the first argument without a label and every other with its parameter's name, in the order of the declaration: `net_cents(in.gross_cents,tax_cents:in.tax_cents)`.
2. A function may call functions declared in its file or in an imported module. A function that reaches itself through any path is `E_CYCLE`, so every call unfolds to a finite expression.
3. A function is checked once, for arbitrary arguments of its parameter types that meet its `requires`. Each call must prove the types and the `requires`, and may then use the result type and the `ensures`.
4. A function is not a value. It cannot be passed, stored or returned, and it has no type parameters.

### Modules

A module is a file of declarations that other files can import. The idea is CUE's package. What is pinned is the content, by digest, and not a version.

```ebnf
Module = "vl" "2.0" "module" name { nl Import } nl Declaration { nl Declaration } nl .
Import = "import" name "sha256" ":" digest .
```

```vl module
vl 2.0 module shop
#cents:int&>=0&<=1000000
#gross:int&>=0&<=1250000
#line:{cents:#cents,sku:string&len<=32}
Unavailable:500..599|Socket|Timeout
fn with_tax(net_cents:#cents,rate_percent:uint8) -> #gross
  requires rate_percent<=25
  ensures out>=net_cents
  end net_cents+div_ceil(net_cents*rate_percent,by:100)
```

1. `import shop sha256:…` gives the digest of the module's canonical source, and `shop` must be the name in that module's header. Nothing chooses a version, and nothing is fetched by name.
2. The importing file writes the module's name before each thing it uses: `#shop.line`, `shop.with_tax(…)`, `shop.Unavailable`, `shop.limit_cents`. What a module imports is not visible through it.
3. The host contract lists the digests of the modules that it accepts and supplies their bytes. An import that is not on the list, or whose bytes have another digest or name, is `E_IMPORT`. The compiler uses no network.
4. A module has no graphs, no effects and no trigger, and everything in it can be used from outside. Nothing in a module is `E_UNUSED`. A module is checked as strictly as a program, each time it is used.
5. A digest covers the digests inside the module, so a program's own digest fixes every byte it depends on, and a cycle of imports cannot be written.

### Assertions

An assertion states what must be true at a point. The checker proves it for every input, and the runtime tests it again on every run.

```ebnf
Requires = "requires" Expr .
Ensures  = "ensures" Expr .
Check    = ( "assert" | "never" ) Expr .
Expect   = "expect" Expr .
```

| Line | Where | Reads | Meaning |
| --- | --- | --- | --- |
| `requires` | After a `graph` or `fn` line | The input or the parameters | True of every input |
| `ensures` | After `requires` | Also `out` | True of every result, which is `out` |
| `assert` | First under a state | As an expression of that state | True whenever the state is entered |
| `never` | First under a state | As an expression of that state | False whenever the state is entered |
| `expect` | Before the outcomes of `task`, `http`, `call`, `ask` and `event` | Also `res` | True of a result that the program accepts |

All five may read constants. They are evaluated in order, the host's conditions first, and each may rely on those before it. An assertion is an expression like any other, so it must itself be proved to have a value.

1. **`requires`.** Every state that runs the graph, and every call of the function, must prove it for the value it passes. Inside, it is a premise. At the root, the host's input type and [conditions](#conditions-on-the-program) must imply it, or the contract must permit the program to refuse input. Then an input that makes it false is refused with `E_INPUT`, and no run starts.
2. **`ensures`.** Every `end` must prove it. The state that ran the graph may use it as a premise about the result.
3. **`assert` and `never`.** These are proved on each path into the state, with the facts of that path, before the facts of several paths are [merged](#merging-facts). Once proved, they are premises for what follows in the state. They are how an author says what different paths have in common.
4. **`expect`.** Nothing about an outside answer can be proved, so this is a test. The runtime makes it when a successful result arrives, after the result has been checked against its type. If it is false, the operation ends in the ordinary error `Unexpected`, which goes to its clause and never to a retry. If it is true, it is a premise on every `Ok` clause. Use `expect` for what the service promised and a [guard](#clauses-and-guards) for what the program decides.
5. An assertion of the first four kinds that cannot be proved is `E_ASSERT`. If one is false while the program runs, the engine or the machine is broken, and the run ends with the [hard fault](#hard-faults) `AssertFailed`.

**Density.** These counts are the least that compiles. A host may ask for more. Too few is `E_DENSITY`. A type is **unrestricted** if it equals its [kind form](#typing), as `unit`, `bool`, a type of constructors without payloads and a record of those do. Nothing that can be false is true of all its values, so nothing is asked about it.

1. Every graph has at least one `requires`, unless its input type is unrestricted. It has at least one `ensures`, unless its result type is unrestricted. A function has at least one `ensures` under the same condition.
2. Every graph has at least one `never` in one of its states. Both the space that is expected and the space that is not are asserted.
3. A graph with `n` states has at least `n/2` assertions of all kinds, rounded up, and never fewer than two.
4. A graph whose input type is unrestricted is exempt from rule 2. For rule 3, its `n` counts only the states that read `in` or a slot, `n/2` is rounded down and there is no least number.
5. An `Ok` clause that reads `res`, or that has a pattern, needs an `expect` that reads `res`, in the five kinds of state that accept one.

**What counts.** Only the program's own lines count, and only these: a `requires` that reads `in`, an `ensures` that reads `out`, an `expect` that reads `res`, and an `assert` or `never` that reads `in` or a slot. Lines of one graph that make the same claim count once. Two claims are the same if they are equal in this form: `never` is written as the `assert` of its negation, `a>b` as `b<a`, `a>=b` as `b<=a`, and the operands of `==`, `!=`, `&&`, `||`, `+` and `*` are in ASCII order.

**Substance.** An assertion that cannot be false says nothing. The checker asks for values of the [kind forms](#typing) of everything it reads that would make it false. If there are none, as for `true`, `in.seen_count==in.seen_count` or `len(in.rows)>=0`, it is `E_VACUOUS`. Repeating a bound that the type already gives is allowed, because the runtime's second test has a use.

**One claim on each line.** `&&` at the top of an assertion and `||` at the top of a `never` are `E_SPLIT`. So is a `case` with a `bool` result at the top of either, since it can spell both. The top of `let x=a;b` is the top of `b`. Write two lines, so that a refusal names the part that failed. Write an implication as `!a||b`.

```vl state
charge: case total_cents
  assert total_cents<=in.limit_cents
  never total_cents<0
  0 -> end in.limit_cents
  1.. -> send(left_cents:in.limit_cents-total_cents)
```

### Triggers

The header says what starts a run.

```ebnf
Trigger = "manual" | "webhook" | "cron" "(" text ")" | "event" "(" text ")" .
```

| Trigger | What starts a run |
| --- | --- |
| `on:manual` | Nothing automatic. An authorized caller starts each run. |
| `on:cron("0 * * * *")` | Each UTC minute that matches the schedule |
| `on:event("github.pull_request")` | Each accepted event whose type is exactly this text, of 1–256 bytes |
| `on:webhook` | Each accepted request at an endpoint the host assigns |

1. The trigger is a request. The host contract must carry the same trigger with the same text, or the program is refused with `E_TRIGGER`.
2. An adapter outside the run receives the tick, event or request and builds the root input under the host's trigger contract. The input is validated like any other. If it is invalid, no run starts.
3. Each occurrence has a stable identity. The host starts at most one run for each. For a schedule the identity is the scheduled minute.
4. Occurrences are independent and their runs may overlap. A minute that passes while the adapter is down is skipped.
5. An expression cannot read the trigger. An authorized caller may start any admitted program directly, whatever its trigger.

A `cron` text has five fields separated by one space, for minute (0–59), hour (0–23), day of month (1–31), month (1–12) and day of week (0–6, Sunday is 0). A field is a comma-separated list of parts. A part is `*`, a number or an ascending range such as `9-17`. A `*` or a range may end in a step such as `/15`, counted from the start of the range. If neither day field is exactly `*`, a day matches when either does. Otherwise both must. A malformed schedule, or one that can never match, is `E_TRIGGER`.

## Canonical form

A sequence of tokens has one layout. `flow fmt` computes it, and the checker refuses every other with `E_FORMAT`. A source is canonical when formatting it gives the same bytes.

The formatter reads a **loose** text. In it, spaces, tabs and blank lines may appear between tokens, sorted parts may be in any order and redundant parentheses are allowed. Every other rule of the grammar holds. The formatter then applies these steps in order.

1. **Layout.** It writes the spacing, indentation and line ends of [Layout](#layout) and the grammar.
2. **Sorting.** It sorts the parts that [Ordering and omission](#ordering-and-omission) calls sorted.
3. **Graphs.** The root graph is first. Every other graph follows the graph that uses it, in order of use, with the graphs below it before the next one.
4. **States.** The start state is first. Each later place goes to a state all of whose incoming edges come from states already placed. Among several, the one that became ready first goes first. States that one state makes ready are taken in the order of its clauses. Every edge therefore points down the page.
5. **Types.** In a meet the order is the kind, name or constructor, then `==`, `>=`, `>`, `<=`, `<` and `!=` bounds, then `len` bounds in the same order, then patterns. Equal operators and the alternatives of a join are sorted by ASCII bytes, without regard to `*`.
6. **Parentheses.** Inside an expression, a pattern or a type it keeps only those that change the parse.
7. **Calls.** A call whose first argument is itself a call, a comprehension or a pipeline is written as a [pipeline](#pipelines), and no other call is.
8. **Conditions.** `!` is not applied to a comparison, to another `!`, to `&&` or to `||`. `!(a<b)` becomes `a>=b`, and `!(a||b)` becomes `!a&&!b`. Nothing is compared with `true` or `false`.
9. **Short forms.** `name:name` becomes `name:`. A template without a hole becomes a text. A duration takes its largest unit. A decimal has no trailing zero except directly after the point, so `1.50` becomes `1.5`.
10. **Comments.** A comment is a sentence that begins with a capital letter or a digit and ends with `.`, `:` or `?`. The formatter changes its spacing only, and a comment moves with the line below it.

The formatter never changes a name, adds or removes a line that is not blank, breaks a line or alters what a program means. Formatting twice gives the result of formatting once. It has no options.

Names, clauses, branches and the order of operands remain the author's. They carry meaning, so different choices are different programs.

## Types

A type is a set of values, and a value is a type with one member. Types form a lattice, as in [CUE](https://github.com/cue-lang/cue/blob/master/doc/ref/spec.md). Flow takes CUE's operators and spelling wherever a type can stay finite and decidable, and adds the custom types of [Gleam](https://tour.gleam.run/data-types/custom-types/). [Appendix G](#appendix-g-cue-parity) and [Appendix L](#appendix-l-gleam-parity) compare them feature by feature.

A type constrains one value. An [assertion](#assertions) relates several. There is no other schema or validation language.

```ebnf
TypeDecl    = type_name [ "(" type_name { "," type_name } ")" ] ":" Type .
TypeRef     = type_name [ "(" Type { "," Type } ")" ] .
Type        = Alternative { "|" Alternative } .
Alternative = [ "*" ] Meet .
Meet        = TypeTerm { "&" TypeTerm } .
TypeTerm    = "_|_" | "_" | Kind | SizedInt | LiteralType | Bound | LengthBound | TextPattern
            | RecordType | ListType | DictType | TupleType | Variant | TypeRef
            | "(" Type ")" .
Kind        = "bool" | "int" | "float" | "string" | "bytes" | "instant" | "null" | "unit" .
SizedInt    = "int8" | "int16" | "int32" | "int64" | "uint8" | "uint16" | "uint32" | "rune" .
LiteralType = SignedDecimal | Signed | text | "true" | "false" .
Bound       = RelOp ( SignedDecimal | Signed | text | ConstRef ) .
LengthBound = "len" RelOp ( unsigned | ConstRef ) .
ConstRef    = name [ "." name ] .
TextPattern = ( "=~" | "!~" ) text .
RecordType  = "{" [ "..." | Member { "," Member } [ "," "..." ] ] "}" .
Member      = TypeRef "..." | FieldType .
FieldType   = name [ "?" | "!" ] [ "@" text ] ":" Type .
ListType    = "[" "..." Type "]" .
DictType    = "{" "[" Type "]" ":" Type "}" .
TupleType   = "#(" Type { "," Type } ")" .
Variant     = constructor [ "@" text ] [ "(" ( Type | FieldType { "," FieldType } ) ")" ] .
RelOp       = "==" | "!=" | "<=" | ">=" | "<" | ">" .
```

`&` binds more tightly than `|`.

```vl types
#address:{city:string&len<=80,street:string&len<=200}
#money:{cents:int&>=0&<=1000000}
#order:{id:string&len<=40&=~"[A-Z0-9\\-]+",lines:[...#order_line]&len>=1&len<=100,to:#address}
#order_line:{#money...,sku:string&len<=32}
#order_page:#page(#order)
#page(#row):{next_page?:string&len<=200,rows:[...#row]&len<=100}
#payment:Card(last_digits:string&=~"\\d{4}")|Cash|Transfer(string&len<=34)
#port:*8080|int&>=1&<=65535
#radius:int&>0&<=1000
#scores:{[string&=~"[a-z]{1,20}"]:int&>=0&<=100}&len<=50
#shape:Circle(#radius)|Square(#radius)
#window:{hi_seconds:int32&>=lo_seconds,lo_seconds:int32&>=0}
```

A `#order` has an `id` of capital letters, digits and hyphens and 1–100 lines. An `#order_line` has the fields of `#money` and a `sku`. `#page` takes a type and gives a page of rows of it. A `#payment` is one of three alternatives, and only two carry data. A `#port` is 8080 unless the data says otherwise. `#scores` maps up to 50 names to numbers. A `#window` never ends before it starts.

### Kinds and their values

| Kind | Values |
| --- | --- |
| `bool` | `true` and `false` |
| `int` | Signed 64-bit integers, −2⁶³ through 2⁶³−1 |
| `float` | Finite IEEE 754 binary64 numbers. Negative zero is stored as zero. |
| `string` | Unicode text |
| `bytes` | Binary data |
| `instant` | Whole UTC seconds from `0001-01-01T00:00:00Z` through `9999-12-31T23:59:59Z`. No leap seconds. |
| `null` | The JSON value `null`, for data from outside that has one |
| `unit` | The single value `unit`, used where there is nothing to say |
| record | Named fields |
| `[...T]` | A finite sequence of `T` |
| `{[K]:T}` | A finite map from `string` keys in `K` to `T`, held in increasing key order |
| `#(T,...)` | Values at 2–64 fixed positions |
| A constructor | The value `C`, or `C(x)` with a payload |

The sized integers are names for bounded `int` types, as in CUE. `int8`, `int16`, `int32` and `int64` are signed. `uint8`, `uint16` and `uint32` are not. `rune` is `int&>=0&<=1114111`.

Every value, slot, field, argument and result has a type that is known before the program runs. There is no `any` and no untyped value, and no cast. Kinds are disjoint. An `int` is never a `float`, `null` is not `None`, and a missing field is neither. No conversion is implicit.

### Custom types

A custom type is a join of **constructors**, as `#shape` is. A constructor is a name with a capital letter. It carries nothing, one value, or named fields.

```text
Cash                                    no payload
Circle(#radius)                         one value
Card(last_digits:string&=~"\\d{4}")     a payload that is a record with these fields
```

1. A constructor is declared by the type declaration of which it is an alternative. A second declaration is `E_DUPLICATE` and a use without one is `E_UNKNOWN`. Elsewhere in a type it may stand only in a meet with a type that has it, as in `#payment&(Card(_)|Cash)`. Where the host and the source both declare the type, the two are [met](#host-types-and-effective-types).
2. The value is written as the type is: `Cash`, `Circle(3)`, `Card(last_digits:"4242")`. Two values of a custom type are equal if their constructors and payloads are.
3. The set of constructors in a type is **closed**. Every [`case`](#matching) over the type must name each of them.
4. A join mixes constructors with nothing else, and it has at most one record, one list, one dictionary and one tuple among its alternatives. `Circle(#radius)|int` and `{a:int8}|{b:int8}` are `E_TYPE`. Give each alternative a constructor.
5. Use constructors for alternatives that the program reasons about, and [literals](#the-value-lattice) such as `"apac"|"emea"` where the text itself is the data.

### Predeclared types

```vl types
#option(#value):None|Some(#value)
#problem:{cause:string&len<=256,code:string&len<=64}
#result(#value,#error):Error(#error)|Ok(#value)
```

`#option` is the type of something that may be absent, and `#result` of something that may have failed. There is no null reference and no exception. Nothing absent can be used before a `case` has shown that it is present. `#problem` describes an [error](#error-values).

### The value lattice

Types are ordered by inclusion. `A ⊑ B` holds when every value of `A` is a value of `B`.

| Element | Written | Meaning |
| --- | --- | --- |
| Top | `_` | Every value |
| Bottom | `_\|_` | No value |
| Meet, or unification | `A&B` | The values in both. The greatest lower bound. |
| Join, or disjunction | `A\|B` | The values in either. The least upper bound. |
| Literal | `3`, `"us"`, `true` | The one value |

Meet and join are commutative, associative and idempotent, and each distributes over the other. `_` is the identity of meet and `_|_` is the identity of join. The order in which constraints are written or combined never changes the result. These are laws of the sets of values. Under a [default](#defaults) each of the two operators keeps the first three laws, and neither distributes over the other.

One use of `&` is not an intersection of values. A dictionary type met with a record type [constrains the record's fields](#meet-rules), although a dictionary and a record are values of different kinds. Before anything else is computed, names are replaced by their types and joins are moved outward. Every operand of a meet is then gathered, the host's included. The records among them are met, and after that each dictionary type is applied to the result and removed. So the order does not matter, also when one of the records is open. The laws above, and absorption (`A|(A&B)` is `A`), hold of what is left.

Types are compared by their values. `{a!:T}`, `{a:T}` with a default and `{a:T}` contain the same values. They differ only in what [decoding](#defaults) does when `a` is absent.

A declared type, a slot, a graph input or a graph result must not be bottom. A program that makes one is refused with `E_BOTTOM`. An optional field whose type is bottom is a field that must be absent. A list whose element type is bottom is the empty list, if its length allows zero.

A join of constructors is a **closed** type, and so are `bool`, a join of literals, an `int` and a join of kinds. Its members can be listed or divided into finitely many parts, and [coverage](#coverage) uses that.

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
| Two equal constructors | The constructor with the payloads met. Bottom if that is bottom. |
| Two different constructors | Bottom |
| Two [records](#records) | Field by field, as that section defines |
| Different kinds | Bottom |

A meet of two custom types therefore keeps the constructors that both have, and `#payment&(Card(_)|Cash)` is a `#payment` that is not a transfer.

A bound applies to the kind it is met with. `int&>=0` is an integer bound and `instant&>="2027-01-01T00:00:00Z"` a time bound. A bound, length bound or pattern on a kind it cannot apply to is `E_TYPE`. A length bound applies to `string` and `bytes` (bytes), lists (items) and dictionaries (entries). `<`, `<=`, `>` and `>=` on a `string` use the order of Unicode scalar values, so the texts that satisfy one form a regular language.

A name in a bound is a [sibling field](#records) or a constant. In a length bound it is a constant, an `int` of at least 0.

### Records

A record type is **closed** unless it ends in `...`. A closed record has exactly the fields it names. An open record may have others.

| Meet of | Result |
| --- | --- |
| Closed and closed | Closed, with each common field met. A required field that the other side lacks gives bottom. An optional one is dropped. |
| Closed and open | Closed. Common fields are met. A required field of the open side that the closed side lacks gives bottom. An optional one is dropped. |
| Open and open | Open, with the union of the fields |

An open type and `_` are constraints and never the type of a value. Every input, result and slot must have a closed type once the host's type is met. Otherwise it is `E_TYPE`. An unknown field in data is therefore always an error and never ignored.

**Optional and required fields.** A record value holds a value for each field that is present. `name?:T` is a field that may be absent. Reading it gives an `#option(T)`, which is `Some(x)` if the field is present and `None` if not. Writing `Some(x)` makes it present and `None` makes it absent. `name!:T` is a field that the data itself must supply, so a [default](#defaults) never fills it. A plain `name:T` must have a value, from the data or from a default.

These hold as constraints on data, which is the sense in which CUE orders them.

```text
{a!:T} ⊑ {a:T} ⊑ {a?:T}
{a?:T}&{a:U} = {a:T&U}        {a!:T}&{a?:U} = {a!:T&U}        {a!:T}&{a:U} = {a!:T&U}
```

**Embedding.** `{#money...,sku:string&len<=32}` has every field of `#money` and the field `sku`. As in CUE, `...` after a name takes the fields and not the closedness. An embedded type must be a record. A field that appears twice is met. Embeddings come before fields and are sorted.

**Wire names.** `user_id@"userId":int` is a field called `user_id` in expressions and `userId` in JSON. Without `@` the two are the same. A constructor may have one too, as in `Card@"card"(…)`. Two fields or constructors with one wire name are `E_DUPLICATE`, and types with different wire names for one field have a bottom meet.

**References to siblings.** A name in a bound, such as `>=lo_seconds`, is a field of the innermost record that encloses it, if that record has one, and otherwise a constant. If both exist it is `E_SHADOW`. If neither does it is `E_UNKNOWN`. The name is resolved where the bound is written, and again in a record that embeds it. Neither field may be optional, and both must be `int` or both `instant`. Two fields may bound each other. Nothing is computed from a sibling, so this is a constraint and not a cycle. In `#window` above, `hi_seconds` is at least `lo_seconds` in every value.

### Text patterns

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
2. `⟨V,D⟩&⟨W,E⟩ = ⟨V&W,D&E⟩` and `⟨V,D⟩&⟨W⟩ = ⟨V&W,D&W⟩`. `⟨V,D⟩|⟨W,E⟩ = ⟨V|W,D|E⟩` and `⟨V,D⟩|⟨W⟩ = ⟨V|W,D⟩`. `*⟨V⟩` is `⟨V,V⟩` and `*⟨V,D⟩` is `⟨V,D⟩`. In a join where some alternative has a `*`, one without a `*` first loses any default of its own. These are CUE's rules U0–U2, D0–D2 and M0–M3. They are applied to the type as written. Joins are moved outward only to compute `V`, because the default part does not distribute: `(*1|2)&(*3|1)` has the empty default, and `(*1|2)&*3|(*1|2)&1` the default 1.
3. A default applies only if `D` is exactly one value after every meet, the host's included. A marked type whose `D` is empty or has several values is refused with `E_DEFAULT`.
4. Defaults act in one place, the type of a required field. Anywhere else, as in the items of a list or an optional field, the type `⟨V,D⟩` means `V`, and a `*` written there directly is `E_DEFAULT`. When JSON or adapter data is [decoded](#decoding-json) into a record and a required field is absent, its default is used.
5. Defaults never act on a program. A record expression must write every field, and a `None` for an optional one. A `null`, an empty text or a value of the wrong type is never replaced.

A default can only choose a value that the host already allows, so it cannot grant anything.

### Type declarations

`#name:T` names a type. A name may be used before its declaration. A reference that reaches itself through any path is `E_CYCLE`, so every type expands to a finite tree. An undeclared name is `E_UNKNOWN`.

**Parameters.** `#page(#row):T` declares a type with parameters, as a generic type in Gleam. `#page(#order)` is `T` with `#order` in place of `#row`. The number of arguments must match, or it is `E_TYPE`. A declaration with parameters is not a type by itself, and every type is fully applied before anything is checked. A parameter that `T` does not use is `E_UNUSED`.

### Host types and effective types

A host contract names types of its own. Where a name is declared by the host and by the source, the two are met.

```text
effective(T) = host(T) ⊓ source(T)
```

1. A name declared on one side only has that side's type. The root graph's input and result types must be names that the host declares.
2. A source bound, length bound or literal that admits a value the host excludes is `E_WIDEN`. If the host allows 1–60, then `int&>=5&<=15` is accepted and `int&>=5&<=90` is refused. Flow never clips a request to fit.
3. An unstated bound adds no restriction and is not a widening.
4. A source field that a closed host record does not have is `E_WIDEN`. To restrict some fields and leave the rest, write an open record: `#request:{divisor:int&>=1,...}`.
5. A run's input is validated against the effective type. A program may not refuse an input that the host allows. If the root's effective input type is smaller than the host's, or a root `requires` excludes some of it, the program is refused with `E_NARROW`, unless the contract [permits it](#conditions-on-the-program).

The effective type is never larger than the host's type. That is a property of meet, not a check that could be forgotten.

### Explicit bounds

Everything has a limit, and the limit is written down.

1. Every `string`, `bytes`, list and dictionary in a declared type or a claim has a finite greatest length. It comes from a `len` bound, or from a pattern or literals that allow only finitely many texts.
2. Every `int` and `float` has a finite least and greatest value. A sized integer and a literal have both. `instant` has the range of its kind.
3. The rule applies to the effective type, so the host's bound counts. A type that still lacks a bound is `E_UNBOUNDED`. The header's `bytes` is a ceiling and not a substitute.

A plain `int`, such as the result of `len`, may appear inside an expression. It needs a bound when it is stored in a declared place.

### Deciding inclusion

`A ⊑ B` is decided, not approximated. Both types expand to finite trees. Joins are moved outward until each side is a union of join-free types, with at most 256 alternatives. A join of literals of one kind, and of ranges of one kind, counts as one alternative, so the type of `err.code` on `300..599` is one. The checker then asks whether a value of `A` exists outside every alternative of `B`. Each numeric, length and sibling bound becomes a linear constraint on integers. A list or dictionary needs one arbitrary element for each alternative of `B`, because one bad element is enough to leave a type. Text patterns and orders are decided by automata and floating-point bounds by interval comparison. A length bound on a text is compared with the set of byte lengths that the automaton accepts, and one on a dictionary also with the number of texts in `K` if that is finite, since keys differ. What remains is a [verification condition](#verification-conditions) in linear integer arithmetic. More than 256 alternatives is `E_UNPROVED`. A type is bottom when it is included in `_|_`, which is decided in the same way.

### Joining control paths

Where control paths meet, a slot's type is the join of its incoming types, taken member by member. It contains every incoming type and may contain more: `{a:1,b:1}` and `{a:2,b:2}` give `{a:1|2,b:1|2}`. A [sibling bound](#records) is kept if every incoming type has it. The types must be [compatible](#typing), or `E_JOIN` results. [Merging facts](#merging-facts) says what stays known about the value.

A type may be a join of several kinds, such as `int|string` or `string|null`. A value of such a type supports `==`, `!=`, [`as`](#general) and a `case` over its [kinds](#patterns), and nothing else.

### Logical size

The header's `bytes` and every other byte limit count logical bytes.

| Value | Logical bytes |
| --- | --- |
| `bool`, `null`, `unit` | 1 |
| `int`, `float`, `instant` | 8 |
| `string`, `bytes` | 4 plus the content bytes |
| record, tuple | The sum of the members |
| `list` | 4 plus the sum of the items |
| `dict` | 4 plus the sum of the keys and values |
| constructor | 2 plus the payload, if any |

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
| `#option(T)` | `null` for `None`, otherwise `T`. For an optional field, absence is `None` and a `null` must be allowed by `T`. |
| Any other constructor | Without a payload, a string that is its wire name. With one, an object with exactly one key, its wire name. |

For a join of kinds the JSON value's own kind selects the alternative. If two alternatives accept one JSON value with different meanings, such as `string|instant`, decoding into the type is `E_TYPE`. Data that does not fit is rejected whole. It is never repaired, truncated or partly accepted. `#option(T)` where `T` itself accepts `null` is ambiguous in the same way and is refused with `E_TYPE` where it would be decoded or encoded.

### Encoding JSON

Encoding is the inverse of decoding and gives one text for one value. [`to_json`](#encoding-hashing-and-json), the adapters and the writers use it.

1. There is no space outside strings. Keys are wire names, in ASCII order. An absent optional field is left out.
2. In a string, `"` and `\` are escaped with a backslash, and LF, CR and tab are written `\n`, `\r` and `\t`. Every other character below U+0020 is `\u` and four lower-case hexadecimal digits. Nothing else is escaped.
3. An `int` is its shortest decimal spelling. A `float` is the spelling of [`float_text`](#numbers).
4. The longest form of a type is computed from its bounds. A text of `p` bytes has at most `6p+2`.

## Constants

```ebnf
ConstDecl = name ":" Expr .
```

A constant is a name with one value, as a concrete field is in CUE: `regions:["apac","emea","us"]`. Its expression may use literals, functions and other constants, written before or after it. A constant that needs its own value is `E_CYCLE`. The checker evaluates it, and the cost counts toward the [checker fuel](#determinism). Every proof that its operations need is made on the values themselves. Its type is the one that [Typing](#typing) infers for the value written out as literals, so `regions` has type `[..."apac"|"emea"|"us"]&len==3`. An undefined name is `E_UNKNOWN`.

## Expressions

The data language of Flow is called **Flow expressions**. It computes a value from values and does nothing else.

1. **Pure.** An expression cannot perform I/O, read a clock, draw randomness, change a value or call a host function.
2. **Total.** Evaluating an expression of an admitted program always yields a value of its type. Every operation that is undefined for some operands needs a [proof](#verification-conditions) that those operands cannot occur, or returns an `#option` or a `#result`.
3. **Deterministic.** The same operands give the same bytes on every machine.
4. **Bounded.** There is no recursion and no unbounded iteration. Every list has a maximum length, so every expression has a maximum cost that is known before the run.
5. **Closed.** Every function is a built-in or is declared in a file whose bytes are fixed. There are no function values and no dynamic evaluation.

Time, identifiers and randomness enter a program only through [`observe`](#observe), which records them.

### Grammar of expressions

```ebnf
Expr        = Let | PipeExpr { "&" ClaimType } .
Let         = "let" Pattern "=" Expr ";" Expr .
ClaimType   = TypeRef | Kind | "(" Type ")" .
PipeExpr    = OrExpr { "|>" Invocation } .
OrExpr      = AndExpr { "||" AndExpr } .
AndExpr     = CompareExpr { "&&" CompareExpr } .
CompareExpr = SumExpr [ RelOp SumExpr ] .
SumExpr     = ProductExpr { ( "+" | "-" ) ProductExpr } .
ProductExpr = UnaryExpr { ( "*" | "/" | "%" ) UnaryExpr } .
UnaryExpr   = ( "!" | "-" ) UnaryExpr | PostfixExpr .
PostfixExpr = Primary { "." name | "[" Expr "]" } .
Primary     = decimal | unsigned | text | template | "true" | "false" | "null" | "unit" | name
            | Invocation | Construct | RecordExpr | DictExpr | ListExpr | TupleExpr | CaseExpr
            | "(" Expr ")" .
Invocation  = name [ "." name ] "(" [ Argument { "," Argument } ] ")" .
Argument    = name ":" [ Expr ] | Lambda | TypeRef | Expr .
Lambda      = ( name | "(" name "," name ")" ) "->" Expr .
Construct   = constructor [ "(" ( Expr | Field { "," Field } ) ")" ] .
RecordExpr  = "{" [ RecordItem { "," RecordItem } ] "}" .
RecordItem  = ".." Expr | Field .
DictExpr    = "{" ( Entry { "," Entry } | Comprehension "->" Entry ) "}" .
Entry       = "(" Expr ")" ":" Expr .
ListExpr    = "[" [ ListItem { "," ListItem } | Comprehension "->" Expr ] "]" .
ListItem    = [ ".." ] Expr .
TupleExpr   = "#(" Expr { "," Expr } ")" .
```

From strongest to weakest, precedence is postfix, unary, product, sum, one comparison, `&&`, `||`, `|>` and `&`. Binary operators associate to the left. Comparisons do not chain. A `name` directly followed by `(` is a call of a [built-in](#built-in-functions) or a [declared function](#functions). An unknown one is `E_UNKNOWN`. A `Lambda` or a `TypeRef` may stand only where a built-in's signature has one.

A `let` takes the whole expression after its `;`, so its body ends where the text around it does.

There is no conditional operator. A `case` over a `bool` is the one way to choose.

### Names in scope

| Name | Meaning | Where |
| --- | --- | --- |
| `in` | The input of this graph | Everywhere in a graph |
| `out` | The result | In `ensures` |
| `res` | The successful result of the state's operation | In `expect` and on `Ok` clauses |
| `err` | The [error](#error-values) being handled | On clauses that name errors |
| `item`, `index` | The current item and its zero-based position | In the `each` line of [`map`](#map) and [`reduce`](#reduce) |
| `batch`, `index` | The current batch and the position of its first item | In the `each` line of a `map` with a `batch` line |
| `carry` | The value carried between rounds | In the `each` line of `reduce`, the `until` of [`loop`](#loop) and its `LoopLimit` clause |
| `ctx` | [Context values](#context-values) | Everywhere in a state |
| Any other name | A slot, constant, parameter, or a name that a pattern, comprehension or lambda binds | In the body it introduces, for a bound name |

1. A bound name must not repeat a name already in scope, or it is `E_SHADOW`. Separate bodies may reuse a name.
2. Reading a name that is not in scope is `E_SCOPE`.
3. What a name is bound to is outside the scope of that name.

### Interpolation

`"\(e)"` is a text with the value of `e` in it, as in CUE. `e` is a `string`, which is inserted as it is, an `int`, which is inserted as its shortest decimal spelling, or a `bool`. Any other kind is `E_TYPE`. Use [`fixed`](#numbers), [`instant_text`](#time-functions) or another function to say how it is spelled. An expression in a hole contains no quotation mark. Interpolation is the only way to join texts, apart from [`join`](#text) for a list of them.

```vl expr
"/pr/\(in.pr_number)/files"
"\(in.last_name), \(in.first_name)"
```

### Records, lists and tuples

```vl expr
{..in.defaults,retry_count:3}
[..in.tags,"new"]
[..in.left_rows,..in.right_rows]
#(in.total_cents,"ok")
{("apac"):1,("emea"):2}
```

1. `{..r,a:e}` has the fields of `r`, and `a` with the value `e` whether or not `r` had it. The new type must be [compatible](#typing) with that of a field it replaces. An optional field of `r` stays optional, and `e` is then an `#option`. Spreads come first. Two spreads that both have a field are `E_DUPLICATE`.
2. `[..xs,e]` is the items of `xs` followed by `e`. A spread may stand anywhere in a list.
3. `{(k):e}` is a dictionary. Its keys are texts, and the parentheses are CUE's mark of a computed field. A record's fields are fixed by its type and can never be computed. Keys in one expression that are not distinct literals are `E_KEYS`.
4. A tuple is taken apart by a pattern. It has no other operation but `==`.
5. `{}` is the empty record, or the empty dictionary where a dictionary is expected.

### Comprehensions

A comprehension builds a list or a dictionary from others, as in CUE. It is the only way to map, filter and flatten.

```ebnf
Comprehension = ForClause { ForClause | IfClause | LetClause } .
ForClause     = "for" [ ( name | "_" ) "," ] Pattern "in" Expr .
IfClause      = "if" Expr .
LetClause     = "let" Pattern "=" Expr .
```

```vl expr
[for o in in.orders if o.open -> o.id]
[for i,o in in.orders -> {position_index:i,sku:o.sku}]
[for g in in.groups for r in g.rows let net_cents=r.cents-g.fee_cents if net_cents>0 -> net_cents]
{for k,v in in.labels if starts_with(k,"app/") -> (k):v}
[for #(a,b) in zip(in.left_rows,in.right_rows) -> a==b]
```

1. Clauses nest from left to right. For each choice of items that passes every `if`, the part after `->` gives one item or one entry. The order of the result is the order of the sources.
2. `for x in xs` takes each item of a list. `for i,x in xs` also binds its zero-based position. `for k,x in d` takes each entry of a dictionary in key order. With a dictionary both names must be written, and `_` stands for one that is not wanted.
3. The patterns of `for` and `let` must be **irrefutable**: alone they [cover](#coverage) the type. An item that does not match is never skipped in silence. Use `case` in the body, or an `if`.
4. **Distinct keys.** The keys of a dictionary comprehension must be distinct by construction. That is so if it has one `for` clause and the key is the first name of `for k,x in d`, the item of `unique(xs)` or of a constant list of distinct literals, or the `k` of `distinct_by(xs,x -> k)` written on the same item. Anything else is `E_KEYS`. Where keys can repeat, [`group_by`](#lists) keeps every item.

### Pipelines

`x|>f(a)` means `f(x,a)`, as in Gleam. The left side becomes the first argument.

```vl expr
[for l in in.lines -> l.cents]|>sum()
in.people|>sort_by(p -> p.last_name)|>reverse()
distinct_by(in.tags,t -> lower(t))|>slice(from:0,to:5)|>join(",")
```

[Canonical form](#canonical-form) decides between the two spellings. A first argument that is itself a call, a comprehension or a pipeline is piped, and any other is written inside the parentheses. Nested calls therefore always read from left to right. The second example above is not canonical for that reason. Its one spelling is `sort_by(in.people,p -> p.last_name)|>reverse()`.

### Claims

`e&#total` is CUE's unification of a value with a type. In CUE a value outside the type gives bottom. Here the checker must prove that this cannot happen, so a claim never changes a value and never converts it. It gives `e` the static type `#total`. What was proved before stays known.

```vl expr
[for l in in.lines -> l.cents]|>sum()&#total
```

### Typing

The checker gives every expression one **static type**. The type decides which operators and functions apply, and a mistake is `E_TYPE`. Beside the type the checker carries [facts](#facts-about-results), such as the range of an integer, and the facts decide the proofs.

**Kind forms.** The kind form `U(T)` of a type is `T` with every literal, bound, length bound and pattern replaced by its kind, every `!` and default dropped and equal alternatives merged. Constructors stay, with the kind forms of their payloads. `U(int&>=0&<=9)` is `int`, `U("a"|"b")` is `string`, `U({xs:[...int8]&len<=9})` is `{xs:[...int]}` and `U(Circle(#radius)|Cash)` is `Cash|Circle(int)`.

- `S` **fits** `T` when `U(S) ⊑ U(T)`. An `int` fits `int|string`, `{a:int}` fits `{a?:int}` and `None` fits `#option(int)`.
- `S` and `T` are **compatible** if one is `_|_`, or if all of these hold. The kinds in one are among the kinds in the other, where all constructors are one kind. Records in both have compatible common fields, and a field that one lacks is optional in the other. Tuples in both have one length and compatible members. Lists and dictionaries in both have compatible items. A constructor in both has compatible payloads, or none in either. So `S` and `T` are compatible whenever one fits the other, and `{a:None}` and `{a:Some(1)}` are too.
- Several types are compatible if every two of them are. The order of clauses or paths never decides it. Their join is the union, in which records, tuples, lists, dictionaries and payloads are joined member by member, so that they stay one.

**Expected types.** Some places say what type they want: a claim, a graph's input or result, a parameter and a field of an operation that the contract types. An expression `e` is checked against an expected type `T` as follows.

1. A record expression must have exactly the fields of `T`, and each member is checked against its field. Against an optional field `a?:F` the member is checked against `#option(F)`. A missing field is `E_TYPE` and an unknown one `E_UNKNOWN`.
2. The items of a list, and the body of a comprehension, are checked against the item type of `T`. The payload of a constructor is checked against its payload in `T`.
3. A `case` and a `let` pass `T` on to their clauses and body.
4. If `T` is a join, rules 1–3 use the one alternative whose kind, and for a record whose field names, agree with `e`. With none or several, rule 5 applies.
5. Any other expression has its type inferred. The inferred type must fit `T`, and the [type goal](#verification-conditions) proves that the value is in `T`.

**Inference.** Without an expected type, the type comes from the parts.

| Expression | Static type |
| --- | --- |
| A literal | Its literal type. `null` and `unit` are kinds. |
| A template | `string` |
| `in`, `out`, `res`, `err`, `item`, `batch`, `carry`, `ctx.x`, a parameter | The type declared for it |
| A constant | The type of its [value](#constants) |
| `index` | `int`, from 0 to one less than `max` |
| A slot | The [join](#joining-control-paths) of what the routes write |
| A bound name | The type of the part of the subject where it stands. A position that `for` binds is `int&>=0`. |
| The accumulator of a fold | `T` if the seed is `e&#T`. Otherwise the [kind form](#typing) of the seed's type, which the body must fit. A seed such as `None` or `[]` therefore needs a claim. |
| Arithmetic | `int` or `float`. Both operands must be of that kind. `a%b` has type `int&>=0`. |
| A comparison, `!`, `&&`, `\|\|` | `bool`. The operands of `==` and `!=` must be compatible. |
| `r.name` | The field's type `F`, or `#option(F)` if it is optional. A constructor has no fields until a pattern has opened it. |
| `xs[i]` | The item type |
| `{a:e,...}`, `#(e,...)` | A closed record or a tuple with the inferred types, no field optional |
| `C`, `C(e)` | That constructor alone, with the inferred payload, which must fit its declaration |
| `[e1,...,en]` | `[...T]&len==n`, where `T` is the join of the item types, which must be compatible. `T` is `_\|_` for `[]`, so `[]` fits every list. A spread adds the length of its list. |
| `[for ... -> e]` | `[...T]`, where `T` is the type of `e`. With one `for` and no `if` it has the length bounds of its source, and otherwise only a greatest length, the product of those of its sources. |
| `{for ... -> (k):e}` | `{[K]:T}`, where `K` and `T` are the types of `k` and `e` |
| `case ... {...}` | The join of the clauses, which must be compatible |
| `let p=a;b` | The type of `b` |
| `e&T` | `T`, if the type of `e` fits it |
| A call | As its table or declaration says. A type variable that several operands share is the join of their types, which must be compatible. |

Two expressions depend on the type expected where they stand: a record with a field that is optional there, where `None` leaves the field out, and `{}`. `{a:None}` without an expected type is a record whose field `a` holds `None`. Nothing else depends on its place.

### Evaluation

Operands, arguments and members are evaluated from left to right. `&&` and `||` evaluate the right side only when the left side does not decide the result. A `case` evaluates its subjects, then guards in order until one clause is chosen, and only the body of that clause. Order is not observable except through [cost](#cost), because evaluation has no effects and cannot fail.

**Guards are premises.** When the checker proves something about an operand, it assumes the conditions under which that operand is evaluated.

| Expression, with `in.d` in −10..10 | Verdict |
| --- | --- |
| `div_floor(in.n,by:in.d)` | Refused, `E_DIV_ZERO` |
| `in.d!=0&&div_floor(in.n,by:in.d)>1` | Accepted |
| `case in.d {0 -> 0;..-1\|1.. -> div_floor(in.n,by:in.d)}` | Accepted |

### Operators

| Operator | Operands | Result | Must be proved |
| --- | --- | --- | --- |
| `+` `-` `*` | Two `int` | `int` | The result fits 64 bits |
| `+` `-` `*` `/` | Two `float` | `float` | The result is finite. A divisor is not zero. |
| `%` | Two `int` | `int` | The divisor is not zero |
| `-x` | `int` or `float` | Same | The result fits |
| `==` `!=` | Two values of compatible types | `bool` | |
| `<` `<=` `>` `>=` | Two `int`, `float`, `string`, `bytes`, `instant` or `bool` | `bool` | |
| `!` `&&` `\|\|` | `bool` | `bool` | |
| `xs[i]` | A list and an `int` | The item | `0 <= i` and `i < len(xs)` |
| `r.name` | A record | The field | The field exists, by type |
| `e&T` | A value and a type | The value | It is in `T` |

`/` divides floats only. An integer division names its rounding: [`div_exact`, `div_floor` or `div_ceil`](#numbers). `a%b` is the Euclidean remainder `r`, with `a = b*q + r` for some integer `q` and `0 <= r < |b|`.

| `a` | `b` | `div_floor(a,by:b)` | `div_ceil(a,by:b)` | `a%b` |
| ---: | ---: | ---: | ---: | ---: |
| 7 | 3 | 2 | 3 | 1 |
| −7 | 3 | −3 | −2 | 2 |
| 7 | −3 | −3 | −2 | 1 |
| −7 | −3 | 2 | 3 | 2 |

Each floating-point operation rounds separately to nearest, ties to even. Results are never fused or computed at higher precision. A result of negative zero is zero. There is no infinity, no NaN and no floating-point `%`.

Equality compares structure. Text compares by Unicode scalar value, bytes as unsigned numbers, and `false` is before `true`. Integer magnitudes above 2⁶³−1 are invalid, except that `-9223372036854775808` is the smallest `int`.

### Context values

| Name | Type | Meaning |
| --- | --- | --- |
| `ctx.run.id` | `string&len>=1&len<=128` | The run's identity |
| `ctx.run.redrives` | `int&>=0&<=65535` | How many [redrives](#redrive) led to this run |
| `ctx.flow.name` | `string&len>=2&len<=64` | The name in the header |
| `ctx.flow.deployment` | `string&len>=1&len<=128` | The [deployment's](#program-identity) identity |
| `ctx.step.name` | `string&len>=2&len<=64` | The name of the current state |
| `ctx.step.retry_count` | `int&>=0&<=6500` | On an outcome clause, the number of retries that the operation used. Elsewhere 0. |

There are no other context values. In particular there is no start time or entry time, and a callback ticket cannot be read. Use [`observe`](#observe) for the time.

### Cost

Every evaluation is charged in abstract work units, and the worst case is [proved](#budgets) to fit the run's budget before it starts.

Let `W(v)` be the length of the [canonical encoding](#appendix-f-canonical-encoding) of a value. Let `L` be the sum of `W` over the direct operands and the result of one operation.

```text
cost of an operator, constructor, selection or built-in = 1 + L + surcharge
cost of a comprehension, a fold or a function that takes a body =
                     1 + L + one unit per item visited + each evaluation of the body
```

The [built-in tables](#built-in-functions) give the surcharges. A branch that is not evaluated is not charged, but the most expensive one is reserved.

## Matching

Matching takes a value apart and chooses by what it finds. Flow has one construct for it, `case`, which has two forms. In an expression it chooses a value. As a [state](#case) it chooses a route. The [outcomes](#outcomes) of every operation are the clauses of a `case` over its result. All three use the same patterns and the same rule: what can happen is covered, and nothing else is written.

```ebnf
CaseExpr = "case" Expr { "," Expr } "{" Arm { ";" Arm } "}" .
Arm      = Pattern { "," Pattern } [ "if" Expr ] "->" Expr .
```

```vl expr
case in.shape {Circle(r) -> 3*r*r;Square(s) -> s*s}
case in.size {"large" -> 3;"medium"|"small" -> 1}
case in.score_points {..49 -> "fail";50..89 -> "pass";90.. -> "merit"}
case in.paid,in.shipped {true,true -> "done";true,false -> "pack";false,_ -> "wait"}
case in.tags {[] -> "none";[only] -> only;[first,..] -> "\(first) and others"}
case in.key {"app/\(rest)" -> rest;other -> other}
```

### Patterns

```ebnf
Pattern      = PatternAs { "|" PatternAs } .
PatternAs    = PatternTerm [ "as" name ] .
PatternTerm  = "_" | name [ "&" Kind ] | LiteralPat | RangePat | template | constructor
             | constructor "(" ( Pattern | FieldPats ) ")" | "{" [ FieldPats ] "}"
             | "#(" Pattern { "," Pattern } ")" | ListPat | "(" Pattern ")" .
LiteralPat   = Signed | text | "true" | "false" | "null" | "unit" .
RangePat     = Signed ".." [ Signed ] | ".." Signed .
FieldPats    = FieldPat { "," FieldPat } [ "," ".." ] .
FieldPat     = name ":" [ Pattern ] .
ListPat      = "[" [ Pattern { "," Pattern } [ "," ".." [ name ] ] ] "]" .
```

| Pattern | Matches | Binds |
| --- | --- | --- |
| `_` | Every value | |
| `x` | Every value | `x` |
| `x&int` | In a join of kinds, a value of that kind | `x`, with that kind |
| `3`, `"us"`, `true`, `null` | That value | |
| `2..5`, `1..`, `..0` | An `int` from 2 through 5, at least 1, at most 0 | |
| `"app/\(rest)"` | A text that begins with what stands before the hole and ends with what stands after it, and is at least as long as both | `rest`, the text between |
| `Cash` | That constructor, without a payload | |
| `Circle(p)` | That constructor, if its payload matches `p` | What `p` binds |
| `Card(last_digits:d)` | That constructor, if each named field matches | What the fields bind |
| `{id:x,total_cents:0,..}` | A record whose named fields match. `..` says that it has others, and must be written if it does. | What the fields bind |
| `#(p,q)` | A tuple, position by position | What the parts bind |
| `[]`, `[p,q]` | A list of exactly that length whose items match | What the parts bind |
| `[p,..]`, `[p,..rest]` | A list of at least that length whose first items match | `rest`, the remaining items |
| `p\|q` | A value that `p` or `q` matches | What both bind |
| `p as x` | What `p` matches | `x`, the whole, and what `p` binds |

1. A pattern must be able to match its subject: each constructor, field and literal must be in the subject's static type. Otherwise it is `E_TYPE`.
2. A field pattern `id:` with no pattern means `id:id` and binds `id`.
3. The sides of `|` must bind the same names, with compatible types. Alternatives may be nested, which Gleam does not allow.
4. A name is bound once in a pattern. Two values are compared with a guard.
5. In a pattern, a `template` has exactly one hole, and the hole holds one name that is not yet bound, or `_`.
6. There are no patterns for `float`, `instant`, `bytes` and dictionaries except `_` and a name. Compare them in a guard.
7. A literal or range pattern over an `int` gives both ends inclusive, and the first must not exceed the second.

### Clauses and guards

A clause has one pattern for each subject, perhaps a guard, and a body. Clauses are tried in order. The first whose patterns all match and whose guard is true is taken.

1. A **guard** is a `bool` expression after `if`. It can read everything in scope and what the patterns bind.
2. A clause with a guard never counts as covering anything, even if the guard is always true. The value that fails every guard must be matched by a clause without one.
3. In the body, the patterns and the guard are premises, and so is the fact that no earlier clause matched. Under those premises a guard, and every clause of a `case` state, must be [able to be taken](#verification-conditions), or it is `E_DEAD`.
4. `&&`, `||` or a `bool` `case` at the [top](#assertions) of a guard or of a `bool` subject of a `case` state is `E_SPLIT`. Write a subject for each condition. The compiler then shows for each combination what happens.

### Coverage

The clauses of a `case` must be **exhaustive**: every value of the subjects' static types is matched by a clause without a guard. They must be free of **redundancy**: no clause, and no side of a `|`, is completely covered by earlier clauses without guards. Flow goes further than Gleam and makes both of these errors, and it adds a third: a **wildcard**, which is `_` or a bare name, must not stand for constructors that were left out.

These are decided on types and patterns alone, before any proof, by the algorithm below. It is the usefulness algorithm of Maranget, which Gleam's compiler also builds on, with intervals and regular languages added.

**Parts.** Each type divides into parts.

| Type | Parts | Closed |
| --- | --- | --- |
| `bool`, `null`, `unit` | The values | Yes |
| A join of literals | The literals | Yes |
| A join of constructors | One for each constructor, with its payload as the one argument | Yes |
| A join of kinds | One for each kind, with the value as its argument | Yes |
| `int` | The pieces into which the ends of all literal and range patterns in the column cut the type's numbers, which need not be one interval | Yes |
| A record | One, with the fields as arguments in ASCII order. An optional field is an `#option`. | Yes |
| A tuple | One, with the members as arguments | Yes |
| A list, `m` being the longest fixed part among the list patterns of the column | One for each length from 0 through `m`, with the items as arguments, and one for every greater length, with the first `m` items and the rest | Yes, without the parts that the type's length bounds exclude, and with only length 0 left if the item type is bottom |
| `string` | The literal and template patterns in the column, each a regular language, and the rest | No |
| `float`, `instant`, `bytes`, dictionary | One, without arguments | Yes |

A literal, range, template or list pattern over a join of kinds stands for the part of its own kind, with itself as the argument.

[Sibling bounds](#records) are not considered: a record's fields count as independent. A part without values is left out.

**Matrix.** Write the clauses without guards as the rows of a matrix `P`, one column for each subject, after every `|` has been split into rows of its own and every `p as x` replaced by `p`. Let `q` be a row of patterns. `useful(P,q)` says whether some value is matched by `q` and by no row of `P`.

```text
useful(P, q), with no columns  = P has no rows

useful(P, q), first column of type T:
  Σ = the parts of T that a pattern in the first column of P or q names
  if Σ is empty:
      useful(default(P), rest of q)
  else:
      for each part c of T that the first pattern of q can match, in order:
          if useful(specialize(c, P), specialize(c, q)) then true
      false

specialize(c, row) = the row with its first pattern replaced by the patterns of the
                     arguments of c, or by one _ for each argument if that pattern is a
                     wildcard. No row if the pattern cannot match c.
default(P)         = the rows of P whose first pattern is a wildcard, without that column
```

For a `string` column, a part is a regular language: a cell of the partition that the languages of the patterns in the column generate inside the language of the type. Empty cells are left out. The last cell is what no pattern but a wildcard matches.

1. **Exhaustive.** With `P` holding every clause without a guard, `useful(P,(_,…,_))` must be false. Otherwise it is `E_CASE`.
2. **No redundancy.** For each row `q` in order, guarded clauses included, with `P` holding the earlier rows without guards, `useful(P,q)` must be true. Otherwise it is `E_REDUNDANT`.
3. **No catch-all.** For this rule, `P` holds the guarded clauses too. Wherever the algorithm splits a column of a closed type, every part that the type allows must be named by some row that is still in the matrix. A part that only wildcards match is `E_WILDCARD`. A wildcard in a column where no row names a part says that the value does not matter there, as in `false,_`, and is allowed. Only `string` is open, and only there may a wildcard mean "anything else".

**The missing case.** When rule 1 or 3 fails, the compiler reports a pattern that is not handled. It is built on the way back from the recursion: for the first part in the order of the table that leads to failure, the part's constructor is applied to the patterns found for its arguments, and a column that was not split gives `_`. An integer piece is shown as a range, and the rest of a `string` as `_`. The finding carries up to 16 such patterns, in order.

```text
case in.payment,in.paid {Cash,_ -> 1;Card(last_digits:_),true -> 2}

E_CASE  need: Card(last_digits:_),false
E_CASE  need: Transfer(_),_
```

**Termination and cost.** Each call lowers the number of patterns in the matrix that are not wildcards, or keeps it and removes a column, so the algorithm [ends](flowlang-formal.md#soundness-and-completeness). The checker counts the calls. More than 65,536 for one `case` is `E_UNPROVED`, and the author divides the `case`.

**Types and facts.** Coverage asks what the types allow, and [liveness](#verification-conditions) refuses what the facts exclude. Where the facts exclude a part that the type allows, give the subject a narrower type with a [claim](#claims), as in `case in.n&(int&>=5&<=10)`. For two subjects that depend on each other, match one and claim the other in its clauses. For an operation, write `Ok` alone and match the value in the next state.

Adding a constructor to a type, a code to an error set or a value to a join of literals therefore breaks every `case` that looks at it, in the file and in every module that uses it, until each has said what the new one means.

## Built-in functions

The catalog is closed. A host cannot add to it. Each function is total on operands that satisfy the "Must be proved" column. A function with nothing in that column accepts every value of its types.

`T`, `U`, `K` and `E` stand for any types. `n` is the number of items in `xs`, `w` the largest `W` of an item, and `p` and `q` the byte lengths of the first and second text. "—" means no surcharge. Result lengths are exact upper bounds that the checker uses.

**Labels.** Where a signature shows `label:`, the call must write it, in that place. Elsewhere a label is not allowed. Either mistake is `E_LABEL`. An argument has a label wherever its place alone does not say what it is.

### General

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `as(e:T,#U)` → `#option(U)` | `Some(e)` if `e` is in `U`, otherwise `None` | | `W(e)` |
| `or_default(o:#option(T),e:T)` → `T` | The payload, or `e` if absent. `e` is evaluated only then. | | — |
| `oks(xs:[...#result(T,E)])` → `[...T]` | The payloads of the successes, in order | | `n` |
| `errors(xs:[...#result(T,E)])` → `[...E]` | The payloads of the failures, in order | | `n` |

### Numbers

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `abs(x:N)` → `N` | Absolute value | It fits | — |
| `min(a:N,b:N)`, `max(a:N,b:N)` → `N` | The lesser or greater | | — |
| `clamp(x:N,min:N,max:N)` → `N` | `x` held to that range | `min <= max` | — |
| `div_exact(a:int,by:int)` → `int` | `a` divided by `by` | `by != 0`, the remainder is zero and the result fits | — |
| `div_floor(a:int,by:int)`, `div_ceil(a:int,by:int)` → `int` | The quotient rounded down, or up | `by != 0` and the result fits | — |
| `pow(a:int,exponent:int)` → `int` | `a` to that power. `pow(a,exponent:0)` is 1. | `0 <= exponent <= 63` and the result fits | 64 |
| `sqrt(x:float)` → `float` | Correctly rounded square root | `x >= 0.0` | 64 |
| `to_float(i:int)` → `float` | The nearest `float`, ties to even | | — |
| `floor(x:float)`, `ceil(x:float)`, `round(x:float)` → `int` | The integer below, above or nearest. `round` takes ties to even. | The result fits | — |
| `round_to(x:float,places:int)` → `float` | `x` rounded to that many decimal places, ties to even on the exact value | `-15 <= places <= 15` and the result is finite | 64 |
| `radix(i:int,base:int)` → `string&len<=65` | Spelling in that base, with digits `0-9a-z` and a leading `-` if negative | `2 <= base <= 36` | 64 |
| `fixed(x:float,places:int)` → `string&len<=330` | Decimal spelling with exactly that many places, no exponent | `0 <= places <= 15` | 330 |
| `float_text(x:float)` → `string&len<=32` | Shortest spelling that decodes to `x` | | 64 |
| `parse_int(s:string)` → `#option(int)` | The value, if `s` is a decimal `int` with no leading zero or plus | | — |
| `parse_float(s:string)` → `#option(float)` | The value, if `s` is a finite JSON number | | — |
| `mix(seed:int,index:int)` → `int&>=0` | A well-spread number from two numbers. The first 8 bytes of SHA-256 over the canonical encoding of the list of the two, with the top bit cleared. | | 64 |

`N` is `int` or `float`, the same throughout a call.

### Lists

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `len(xs)` → `int&>=0` | The number of items, or of entries in a dictionary | | — |
| `get(xs:[...T],i:int)` → `#option(T)` | The item at `i`, or `None` outside the list | | — |
| `last(xs)` → `#option(T)` | The last item | | — |
| `set_at(xs,index:int,item:T)` → `[...T]` | `xs` with that item replaced | `0 <= index < len(xs)` | — |
| `slice(xs,from:int,to:int)` → `[...T]` | Items `from` up to but not including `to`. Both are first clamped to `0..len(xs)`. Empty if `to <= from`. | | — |
| `contains(xs,e:T)` → `bool` | Whether an item equals `e` | | `n·(1+2w)` |
| `index_of(xs,e:T)` → `#option(int&>=0)` | The position of the first item equal to `e` | | `n·(1+2w)` |
| `reverse(xs)` → `[...T]` | The items in reverse | | `n` |
| `unique(xs)` → `[...T]` | The first of each group of equal items | | `n·(n−1)/2·(1+2w)` |
| `sort(xs)` → `[...T]` | Increasing order, stable | | `n·⌈log₂(n+1)⌉·(1+2w)` |
| `zip(xs:[...T],ys:[...U])` → `[...#(T,U)]` | Pairs, up to the shorter length | | `n` |
| `range(from:int,to:int,step:int)` → `[...int]` | `from`, `from+step`, and so on, stopping before `to`. Empty if `step` points away. | `step != 0` | 1 per item |
| `partition(xs,size:int)` → `[...[...T]]` | Chunks of that size in order. The last may be shorter. | `size >= 1` | `n` |
| `sum(xs:[...N])` → `N` | The total, from first to last. 0 for `[]`. | Every partial total fits | `n` |
| `average(xs:[...float])` → `#option(float)` | The sum divided by the number of items, or `None` for `[]` | Every partial total is finite | `n` |
| `min_of(xs:[...N])`, `max_of(xs:[...N])` → `#option(N)` | The least or greatest, or `None` for `[]` | | `n` |

`sort_by`, `sort_desc_by` and `group_by` have the surcharge of `sort` on their keys. `distinct_by` has the surcharge of `unique` on its keys. `sum` of an empty list takes its kind from the item type, and a list whose item type is `_|_` is `E_TYPE` there.

### Folds

```vl expr
fold(in.xs,0,(total,x) -> x-total)
fold_right(in.xs,0,(total,x) -> x-total)
```

| Form | Order | On `[1,2]` with seed 0 and body `x-total` |
| --- | --- | --- |
| `fold(xs,seed,(total,x) -> body)` | From first to last | `2-(1-0)` is 1 |
| `fold_right(xs,seed,(total,x) -> body)` | From last to first. The fold of Dhall. | `1-(2-0)` is −1 |

```text
fold([],z)       = z        fold(h::t,z)       = fold(t, body[x=h, total=z])
fold_right([],z) = z        fold_right(h::t,z) = body[x=h, total=fold_right(t,z)]
```

These two show the order only. No bound holds for `x-total` in every round, so a checker refuses them with `E_UNPROVED` until the body is clamped.

The body runs once for each item. Its type must [fit](#typing) the accumulator's type. The [accumulator rule](#accumulators-and-carries) says how that type is found.

### Functions that take a body

These take a list and an expression with a name for the item. Items are visited from first to last.

| Form | Result | On an empty list |
| --- | --- | --- |
| `all(xs,x -> p)` | Whether `p` is true for every item. Stops at the first false. | `true` |
| `any(xs,x -> p)` | Whether `p` is true for some item. Stops at the first true. | `false` |
| `count(xs,x -> p)` | The number of items where `p` is true, an `int&>=0` | `0` |
| `sort_by(xs,x -> k)` | The items in increasing order of `k`. Equal keys keep their order. | `[]` |
| `sort_desc_by(xs,x -> k)` | The items in decreasing order of `k`. Equal keys keep their order. | `[]` |
| `group_by(xs,x -> k)` | A dictionary from each text key `k` to the list of its items, in order | The empty dictionary |
| `distinct_by(xs,x -> k)` | The first item for each distinct `k`, in order | `[]` |
| `min_by(xs,x -> k)`, `max_by(xs,x -> k)` | `#option` of the first item with the least or greatest `k` | `None` |

`p` is `bool`. A sort key is any kind that `<` accepts. To sort by two keys, sort by the second and then by the first.

### Dictionaries

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `get(d:{[K]:T},k:string)` → `#option(T)` | The value at `k` | | `1+2w` |
| `put(d,key:K,value:T)` → `{[K]:T}` | `d` with that entry set | | `n` |
| `without(d,k:string)` → `{[K]:T}` | `d` without `k` | | `n` |
| `merge(l,over:r)` → `{[K]:T}` | The union, with `r` winning. Not recursive. | | `n` |
| `to_dict(r)` → `{[string]:T}` | A record's fields by name. `T` is the join of the field types, which must be of one kind. | | `n` |

Keys, values and filtered entries are [comprehensions](#comprehensions).

### Text

Positions and lengths count Unicode scalar values unless a row says bytes.

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `join(xs:[...string],sep:string)` → `string` | The texts with `sep` between them | | — |
| `text_len(s)` → `int&>=0` | The number of scalar values | | — |
| `substring(s,from:int,to:int)` → `string` | Scalars `from` up to but not including `to`, clamped like `slice` | | — |
| `upper(s)`, `lower(s)` → `string&len<=3p` | Unicode 16.0 full case mapping, with no locale | | — |
| `trim(s)` → `string` | `s` without spaces, tabs, LF and CR at either end | | — |
| `squeeze(s)` → `string` | `s` with each run of those characters replaced by one space | | — |
| `pad_left(s,to:int,with:string)`, `pad_right(s,to:int,with:string)` → `string` | `s` padded to `to` scalars with a one-scalar literal | `0 <= to` | `to` |
| `starts_with(s,t)`, `ends_with(s,t)` → `bool` | Whether `t` is at that end | | — |
| `includes(s,t)` → `bool` | Whether `t` occurs in `s` | | `(p+1)·(q+1)` |
| `before(s,t)`, `after(s,t)` → `#option(string)` | The text before or after the first `t`, or `None` if `t` does not occur | | `(p+1)·(q+1)` |
| `replace(s,find:string,with:string,count:int)` → `string` | The first `count` separate occurrences replaced, from left to right | `find` is not empty and `count >= 0` | `(p+1)·(q+1)` |
| `split(s,any_of:string)` → `[...string]` | `s` split at every scalar that occurs in the second text. Empty pieces are kept. | It is not empty | `(p+1)·(q+1)` |
| `split_text(s,at:string)` → `[...string]` | `s` split at every occurrence of the whole text. Empty pieces are kept. | It is not empty | `(p+1)·(q+1)` |
| `glob(s,g)` → `bool` | Whether `g` matches all of `s`. `*` matches any run of scalars. `\` escapes `*` and `\`. Any other use of `\` matches itself. | | `(p+1)·(q+1)` |
| `matches(s,P)` → `bool` | Whether the [pattern](#text-patterns) `P` matches all of `s` | | `p` |
| `find_all(s,P,count:int)` → `[...{end_index:int,start_index:int,text:string}]` | The first `count` matches of `P`, as below | `count >= 0` | `(p+1)²` |
| `replace_matches(s,P,with:string,count:int)` → `string` | Those matches replaced | `count >= 0` | `(p+1)²` |
| `split_matches(s,P)` → `[...string]` | The pieces of `s` between all matches | | `(p+1)²` |

`P` must be a text literal. Matches are found from left to right. At each position the longest match wins. Matches do not overlap, and a pattern that matches the empty text is `E_PATTERN` in the last three functions. There are no capture groups.

### Encoding, hashing and JSON

| Signature | Result | Surcharge |
| --- | --- | --- |
| `utf8(s:string)` → `bytes` | The UTF-8 bytes of `s` | — |
| `text(b:bytes)` → `#result(string,string)` | The text, or `Error("InvalidUtf8")` | — |
| `bytes_len(b)` → `int&>=0` | The bytes in a `bytes` or a `string` | — |
| `encode64(b:bytes)` → `string` | Padded standard Base64 | — |
| `decode64(s:string)` → `#result(bytes,string)` | The bytes, or `Error("InvalidBase64")` for anything but the canonical spelling | — |
| `hex(b:bytes)` → `string`, `unhex(s:string)` → `#result(bytes,string)` | Lower-case hexadecimal, and its inverse or `Error("InvalidHex")` | — |
| `uri_component(s:string)` → `string` | Percent-encoding of every byte except `A-Z a-z 0-9 - _ . ! ~ * ' ( )` | — |
| `uri_text(s:string)` → `string` | The same, also leaving `; / ? : @ & = + $ , #` | — |
| `uri_decode(s:string)` → `#result(string,string)` | The decoded text, or `Error("InvalidUri")` | — |
| `hash(b:bytes,with:a)` → `string` | The digest in lower-case hexadecimal. `a` is one of the literals `"md5"`, `"sha1"`, `"sha256"`, `"sha384"` and `"sha512"`. | `8·len(b)` |
| `to_json(e:T)` → `string` | The [JSON form](#encoding-json) of `e` | — |
| `parse_json(s:string,#T)` → `#result(T,string)` | The [decoded](#decoding-json) value, or `Error("InvalidJson")` if `s` is not JSON, or `Error("InvalidValue")` if it does not fit `T` | `W(T)` at its maximum |

None of these has anything to prove. `md5` and `sha1` exist for interoperability and give no security.

### Time functions

| Signature | Result | Must be proved |
| --- | --- | --- |
| `parse_instant(s:string)` → `#option(instant)` | The instant, if `s` is a valid `YYYY-MM-DDTHH:MM:SSZ` | |
| `instant_text(t:instant)` → `string&len==20` | That spelling | |
| `epoch_seconds(t:instant)` → `int` | Seconds since 1970-01-01T00:00:00Z | |
| `from_epoch(i:int)` → `instant` | The inverse | The result is an `instant` |
| `add_seconds(t:instant,i:int)` → `instant` | `t` moved by `i` seconds | The result is an `instant` |
| `seconds_between(from:instant,to:instant)` → `int` | `to` minus `from` | |
| `date_parts(t:instant)` → `{day:int,hour:int,minute:int,month:int,second:int,weekday:int,year:int}` | UTC calendar fields. Sunday is weekday 0. | |
| `from_parts(r:{day:int,hour:int,minute:int,month:int,second:int,year:int})` → `#option(instant)` | The instant, if the fields name a real one | |

These have a surcharge of 32. There are no time zones. A fixed offset is `add_seconds`.

### Transformations

Together these cover the work that a query language usually does. Each line is one complete expression.

```vl expr
[for o in in.orders if o.open -> {id:o.id,total_cents:[for l in o.lines -> l.cents]|>sum()}]
[for k,g in group_by(in.orders,o -> o.region) -> {order_count:len(g),region:k}]
[for p in sort_by(in.people,p -> p.first)|>sort_by(p -> p.last) -> "\(p.last), \(p.first)"]
{for k,v in in.labels if starts_with(k,"app/") -> (k):v}
{..in.defaults,retry_count:3}
distinct_by(in.tags,t -> lower(t))|>slice(from:0,to:5)|>join(",")
get(in.prices,in.sku)|>or_default(0)
case parse_json(in.body,#order) {Error(_) -> None;Ok(o) -> Some(o.id)}
[for i,card in in.deck -> {card:,rank:mix(seed:in.seed,index:i)}]|>sort_by(e -> e.rank)
```

The last line shuffles `in.deck` using a seed that an [`observe`](#observe) state recorded.

## States

A state either moves on at once or performs one operation. A state that moves on is a name, `->` and a [route](#routes). One that performs an operation is a name, `:` and the operation.

| State | Purpose | Operation leaves the run | Can suspend | Retriers |
| --- | --- | --- | --- | --- |
| [A route](#states-that-move-on) | Compute, then continue, end or fail | | | |
| [`case`](#case) | Choose a path | | | |
| [`wait`](#wait) | Wait for a time | | Yes | |
| [`task`](#task) | Call an action or hand work to a worker | Yes | Yes | Allowed |
| [`http`](#http) | Call an HTTPS endpoint | Yes | Yes | Allowed |
| [`parallel`](#parallel) | Run different graphs at once | | Yes | Allowed |
| [`map`](#map) | Run one graph for each item, concurrently | With a reader or writer | Yes | Allowed |
| [`reduce`](#reduce) | Run one graph for each item, in order, carrying a value | With a reader | Yes | Allowed |
| [`loop`](#loop) | Run one graph until a test passes, with a ceiling | | Yes | Allowed |
| [`call`](#call) | Run another workflow | Yes | Yes | Allowed |
| [`ask`](#ask) | Wait for a person's answer | Yes | Yes | |
| [`event`](#event) | Wait for an outside event | Yes | Yes | |
| [`observe`](#observe) | Record a time, an identifier or a random number | | | |

The lines under a state stand in this order: [assertions](#assertions), the lines of its own kind, [retriers](#retry), `expect` lines and [outcomes](#outcomes). Every operation but `case` and `wait` has outcomes.

### Common parts

```ebnf
Args     = "(" [ Expr ] ")" .
Needs    = "needs" ":" name { "," name } .
Within   = "within" ":" Duration .
Duration = duration | "(" Expr ")" .
Quantity = positive | "(" Expr ")" .
```

**Computed limits.** A `Duration` or a `Quantity` may be an `int` expression in parentheses, in seconds for a `Duration`. It is evaluated once, when the state is entered. The checker must prove that it is at least 1 and at most the host's ceiling for that field. Budgets reserve its proved maximum.

**Time limits.** `within` is the time for one attempt. Every operation that leaves the run must write it.

**Capabilities.** `needs` names the exact capabilities that the host contract requires for the operation at this state. A difference in either direction is `E_GRANT`. Writing a capability does not grant it. An operation that needs none has no `needs`, and its grant must say so.

**Frozen requests.** The parts of an operation are evaluated once, before the first attempt. Every retry sends the same bytes.

**Empty arguments.** `()` is used exactly where the contract's argument type is `unit`.

#### Error values

An **ordinary error** has a **code** and a cause. On the clause that handles it, it is `err`.

| Field | Meaning |
| --- | --- |
| `err.code` | The [error name](#error-names), as a `string`. An HTTP status is its three digits. Its type is the join of the codes on the clause. |
| `err.cause` | Public text. The runtime cuts a longer one after the last whole character within 256 bytes. |

#### Error sets

```ebnf
Codes     = Code { "|" Code } .
Code      = constructor | status [ ".." status ] | name "." constructor .
ErrorDecl = constructor ":" Codes .
```

`Lost:500..599|Socket|Timeout` declares an **error set**, a name for the codes on the right. Where a code may stand, the name of a set may stand, and means its members. Sets may use sets. A name that reaches itself is `E_CYCLE`. A set must not have the name of a code.

1. A code matches exactly. `502..504` matches the HTTP statuses from 502 through 504.
2. Codes are sorted in ASCII order. They must not repeat or overlap, also after every set is replaced by its members, or it is `E_ERRORS`.
3. There is no code that means "every error". The set of errors of an operation is closed and known, so the program names them.

#### Retry

```ebnf
Retry = "retry" Codes "max" ":" positive "wait" ":" duration "factor" ":" factor
        "cap" ":" duration "jitter" ":" ( "none" | "full" ) .
Rate  = "rate" Codes "max" ":" positive "wait" ":" duration .
```

| Label | Meaning | Limits |
| --- | --- | --- |
| `max` on `retry` | The number of extra attempts this rule allows | 1–100 |
| `wait` on `retry` | The delay before the first retry | Up to `cap` |
| `factor` | The factor applied to the delay after each retry | 1–100, two decimals |
| `cap` | The longest delay | Up to the root deadline |
| `jitter` | `none` waits the exact delay. `full` waits a whole number of seconds drawn uniformly from 0 through the delay, and the draw is recorded. | |
| `max` on `rate` | The number of rate-limit waits allowed | 1–100 |
| `wait` on `rate` | The delay after a rate-limit error | Up to the root deadline |

The delay before retry `k`, counting from 1, is exact.

```text
delay(k)  = min(cap, floor(wait × factor^(k−1)))
max_sends = 1 + sum of max over the retriers + max of the rate line
```

1. When an attempt ends in an ordinary error, the `rate` line is tested first. If it matches, it alone applies. When its waits are spent, control goes to the outcomes.
2. Otherwise the first retrier that matches applies. Each retrier has its own count for one entry of the state. When the one that matches is spent, control goes to the outcomes, and later retriers are not tried.
3. Each code must be one that the operation can end in. A retrier that earlier ones fully cover is `E_ERRORS`, and so is `Unexpected` or a hard fault on either line.
4. An operation that changes something outside the run may be attempted again only as [Effects](#effects) allows.
5. The attempt's time limit starts again for each attempt. Delays count toward every enclosing deadline.
6. On `parallel`, `map`, `reduce` and `loop`, a retrier runs the whole operation again from fresh children. Each repeat is a new set of operations with new identities, so the host contract must allow repeats at that state if any state below it can change something outside the run. Otherwise it is `E_REPEAT`. These states have no `rate` line.

#### Outcomes

The result of an operation is a closed type: `Ok` with a value, or one of its errors. The lines that end an operation are the clauses of a `case` over it.

```ebnf
Outcomes = i2 Success { i2 Success } { i2 Failure } .
Success  = "Ok" [ "(" Pattern ")" ] [ "if" Expr ] "->" Route .
Failure  = Codes "->" Route .
```

1. **Success.** The `Ok` clauses are tried in order. `Ok` alone matches every result, and `res` is the result. `Ok(p)` matches where the [pattern](#patterns) does. The `Ok` clauses together must [cover](#coverage) the result type, under every rule of [Matching](#matching). A pattern that is only a name or `_` is `E_FORMAT`, because `Ok` alone says it.
2. **Failure.** Every error that the operation can end in must be on exactly one clause. One that is missing is `E_UNHANDLED`, one that appears twice is `E_ERRORS`, and one that cannot occur is `E_ERRORS`. The finding lists the missing codes. Order has no meaning, and these clauses are sorted by their first code.
3. The errors that an operation can end in are those in the **Errors** paragraph of its kind and those that its grant, its graphs or the called workflow declare. A code added to a contract or to a child therefore stops the build until the program says what to do about it.
4. Any route may be taken after an error. The graph goes on, if the slots agree where paths meet, or it ends. Only these clauses read `err`. To keep part of it for a later state, write a slot.
5. A handled error is over when its route commits. The graph has then not failed. Its parent sees a success, and an enclosing `map` does not count a failure.
6. The clause taken and the error are recorded, so replay takes the same path without calling the service again.

### States that move on

**Purpose.** Compute slots, and continue, end the graph or fail, without effects. These are the `Pass`, `Succeed` and `Fail` states of ASL.

**Grammar.** `name "->" Route`, in [Program structure](#program-structure).

**Static rules.** For `end`, the value must be proved to be in the graph's result type. For `fail`, the cause must be proved to have at most 256 bytes, and the code must be in `fails`. At the root every code in `fails` must be one that the host contract lists as public, or it is `E_ERRORS`. `raise` cannot stand here, because no error is being handled.

**Execution.** Evaluate the expressions of the route from left to right and commit once. If the root ends, the run ends as `succeeded`. If the root fails, the run ends as `failed`, with the code and the cause.

**Errors.** None.

**Example.**

```vl state
total -> route(amount_cents:[for l in in.lines -> l.cents]|>sum()&#total)
```

```vl state
finish -> end {label:,line_count:len(in.lines)}
```

```vl state
refuse -> fail OutOfStock "No warehouse holds \(in.sku)."
```

### Case

**Purpose.** Choose one of several routes.

**Grammar.**

```ebnf
Case   = "case" Expr { "," Expr } { i2 Check } i2 Clause { i2 Clause } .
Clause = Pattern { "," Pattern } [ "if" Expr ] "->" Route .
```

**Static rules.** Those of [Matching](#matching). Each clause is a line.

**Execution.** Evaluate the subjects, and take the route of the first clause that matches.

**Errors.** None. There is always a match.

**Example.**

```vl state
size: case line_count
  never line_count<0
  ..100 -> end "small"
  101..1000 -> end "medium"
  1001.. -> end "large"
```

```vl state
ready: case in.paid,in.stock_count>0
  true,true -> ship
  true,false -> fail OutOfStock "Paid, and nothing to send."
  false,_ -> remind
```

### Wait

**Purpose.** Suspend until a duration passes or a time arrives.

**Grammar.**

```ebnf
Wait = "wait" ( "for" ":" Duration | "until" ":" Expr ) "->" Route { i2 Check } .
```

| Label | Type | Limits |
| --- | --- | --- |
| `for` | A duration | At most the root deadline, proved. A computed one may be 0. |
| `until` | `instant` | |

**Execution.** Record the wake time and suspend. Wake at the first recorded time that is not before the wake time, then take the route. A wake time in the past wakes at once. A restart keeps the recorded wake time. What a suspended run costs is in [Waiting](#waiting).

**Errors.** None. If an enclosing deadline comes first, that deadline applies.

**Example.**

```vl state
cool: wait until:in.release_at -> ship
```

```vl state
pause: wait for:(in.delay_seconds) -> check
```

### Task

**Purpose.** Ask an action to do something and use its result. An action is a service adapter, a job or a pool of workers that the host contract names.

**Grammar.**

```ebnf
Task = "task" ( "req" | "sync" | "token" | "worker" ) name Args [ Needs ] Within
       [ "beat" ":" Duration ] { i2 Check } { i2 Retry } [ i2 Rate ] { i2 Expect } Outcomes .
```

| Mode | What completes an attempt |
| --- | --- |
| `req` | The adapter's immediate response |
| `sync` | The final result of a job that the adapter started. If the attempt ends first, the adapter is asked to cancel the job, within a bound. |
| `token` | An authenticated callback that presents the attempt's ticket |
| `worker` | A worker that polled for the work and returns a result |

`beat` is the longest time between heartbeats. Without it the action sends none.

**Static rules.**

1. The action and this state must have a grant that matches on mode, capabilities and types, or it is `E_GRANT`.
2. `beat` must be proved shorter than `within`, or it is `E_TIMEOUT`. It must be written exactly when the contract asks the action for heartbeats.
3. The program cannot read the ticket. The adapter receives it separately.
4. `res` has the action's declared result type.

**Execution.** Record the intent, then dispatch. In the modes `sync`, `token` and `worker` the run suspends.

In `worker` mode the request joins the action's queue. A worker outside the run authenticates and polls. It receives the arguments, a ticket for this attempt and the deadline. One attempt is given to one worker. The worker then sends heartbeats, a result or an error. A worker that is silent for longer than `beat` loses the ticket.

A ticket works once. It is bound to the run, the state, the attempt and the deadline. Completion, timeout, retry and cancellation each revoke it. A late, repeated or foreign use is refused and changes nothing.

A heartbeat moves the heartbeat deadline only. It never extends `within`. At most one in each second is recorded. Another in the same second would change nothing, and it is accepted without a record. So an attempt has at most as many heartbeat records as `within` has seconds, and the [budget](#budgets) reserves them.

**Errors.** `DataLimit`, `Socket`, `TaskFailed`, `Timeout`, `HeartbeatTimeout` if there is a `beat`, `Unexpected` if there is an `expect` line or a condition of the host on the result, and the codes that the contract declares for the action.

**Example.**

```vl state
sign: task token notary({document:in.document}) needs:sign within:1h beat:5m
  retry HeartbeatTimeout|Timeout max:2 wait:10s factor:2 cap:1m jitter:full
  expect bytes_len(res.signature)>=64
  Ok -> store(signature:res.signature)
  DataLimit|HeartbeatTimeout|Socket|TaskFailed|Timeout|Unexpected -> raise
```

### HTTP

**Purpose.** Call an HTTPS endpoint directly.

**Grammar.**

```ebnf
Http   = "http" Method name "(" Expr [ "," "body" ":" Expr ] [ "," "headers" ":" Expr ]
         [ "," "query" ":" Expr ] ")" [ Needs ] Within
         { i2 Check } { i2 Retry } [ i2 Rate ] { i2 Expect } Outcomes .
Method = "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE" .
```

| Part | Type | Limits |
| --- | --- | --- |
| The method | | One the contract allows for the target |
| The name | A target alias. The contract fixes its HTTPS origin and its credential. | |
| The first argument, the path | `string` | Starts with `/`. No query, fragment, `//`, `.` or `..` segment. In the contract's path type. |
| `body` | The contract's body type | The contract fixes JSON or form encoding, and how form arrays are written |
| `headers`, `query` | Records | The contract maps each field to its wire name |
| `within` | Time for one attempt | At most 60 s |

**Static rules.**

1. The path must be proved to be in the contract's path type. Text that came from data needs a [pattern](#text-patterns) that excludes `/`, `?` and `#`, or [`uri_component`](#encoding-hashing-and-json).
2. A body, a query or headers must be written exactly when the contract declares a type for them.
3. A header in the following table is `E_HEADER`. Names compare without regard to case.
4. Every method but `GET`, `HEAD` and `OPTIONS` counts as changing something. So does a `GET` that the contract marks so.

| Match | Forbidden headers |
| --- | --- |
| Exact | `Authorization`, `Proxy-Authorization`, `Cookie`, `Host`, `User-Agent`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `Upgrade`, `TE`, `Trailer`, `Origin`, `Referer` |
| Prefix | `X-Forwarded-`, `Sec-Fetch-`, `Sec-CH-UA-` |

**Execution.** The adapter adds the credential, sends the request and follows no redirect. The program never sees the credential. Statuses 200–299 succeed, and `res` is the decoded response in the contract's result type. A final status from 300 through 599 is an error whose code is the status. Any other answer is `TaskFailed`.

**Errors.** `300..599`, `DataLimit`, `Socket`, `TaskFailed`, `Timeout` and, as for a task, `Unexpected`.

**Example.**

```vl state
fetch: http GET reviews("/pr/\(in.pr_number)") needs:read within:15s
  retry 502..504|Socket max:2 wait:1s factor:2 cap:4s jitter:full
  rate 429 max:2 wait:5s
  expect res.pr_number==in.pr_number
  Ok -> classify(line_count:res.line_count)
  300..499|DataLimit|TaskFailed|Unexpected -> raise
  500..599|Socket|Timeout -> classify(line_count:0)
```

### Parallel

**Purpose.** Run different graphs at the same time and join their results.

**Grammar.**

```ebnf
Parallel = "parallel" { i2 Check } i2 Branch i2 Branch { i2 Branch } { i2 Retry } Outcomes .
Branch   = name ":" name Args .
```

A branch has a name that is unique in the state, a graph that only this branch uses and that graph's input. There are 2–64 branches. `res` is a record with one field for each branch.

**Execution.**

1. Evaluate every argument in order on the same slots. Then start the branches.
2. The state succeeds when every branch has.
3. If a branch fails, cancel the branches after it in order and start no more. Wait for the branches before it. The error reported is that of the earliest failed branch, whatever the order of completion.

**Errors.** Every code that the branches' graphs declare in `fails`.

**Example.**

```vl state
enrich: parallel
  address: lookup_address(in.customer)
  credit: lookup_credit(in.customer)
  retry Lost max:1 wait:5s factor:1 cap:5s jitter:none
  Ok -> decide(address:res.address,credit:res.credit)
  Lost|TaskFailed -> raise
```

### Map

**Purpose.** Run one graph for each item of a collection, many at a time, and keep the results in order.

**Grammar.**

```ebnf
Map    = "map" ( "lanes" | "runs" ) "max" ":" positive "at_once" ":" Quantity
         [ "lost" ":" Quantity ] [ "lost_percent" ":" Quantity ] { i2 Check }
         Source [ i2 Batch ] i2 Each [ i2 Write ] { i2 Retry } Outcomes .
Source = i2 "from" Expr | i2 "read" name Args [ Needs ] Within [ i2 Rows ] .
Rows   = "rows" ( "object" | "listing" | "athena" | "inventory" ) Format .
Format = "json" "(" TypeRef "," "at" ":" text ")" | "jsonl" "(" TypeRef ")"
       | "parquet" "(" TypeRef ")"
       | "csv" "(" TypeRef "," "header" ":" ( "first" | "[" text { "," text } "]" ) ","
         "delimiter" ":" ( "comma" | "pipe" | "semicolon" | "space" | "tab" ) ")" .
Batch  = "batch" Quantity "bytes" ":" Quantity .
Each   = "each" name "(" Expr ")" .
Write  = "write" name Args [ Needs ] Within [ ( "json" | "jsonl" ) ":"
         ( "full" | "compact" | "flat" ) ] .
```

| Part | Meaning | Limits |
| --- | --- | --- |
| `lanes`, `runs` | `lanes` runs items inside this run. `runs` gives each unit a run of its own. | |
| `max` | The most items the map accepts | 1–1,000,000 |
| `at_once` | The most units in progress at once | 1–10,000, and at most `max` |
| `lost` | The number of failed items tolerated | 1 through `max` |
| `lost_percent` | The percentage of failed items tolerated | 1–100 |
| `from` | A list in memory. Its length must be proved at most `max`. | |
| `read` | A reader alias, its arguments and its time limit | |
| `rows` | Where the rows are, their format and the declared type of a row. Without it, the reader returns items in the type that the contract declares. | |
| `batch` | The most items, and the most logical bytes, that are given to one unit together | |
| `each` | The graph to run, which only this state uses, and its input. The input reads `item` and `index`, or `batch` and `index` if there is a `batch` line. | |
| `write` | A writer alias, its arguments, its time limit and the format and shape of what it writes. Without a format the contract fixes it. Without the line, the results are collected in `res`. | |

**Static rules.**

1. To map over a dictionary, use `[for k,x in d -> {key:k,value:x}]`.
2. `batch` is a list of 1 to the given number of items.
3. Let `R` be the graph's result type. Without `lost` and `lost_percent`, the collected result is `[...R]`. With either, it is `[...#result(R,#problem)]`, even when nothing fails.
4. With a writer, `res` is the receipt type that the contract declares.
5. Each row is [decoded](#decoding-json) into the declared row type.
6. The budget of a unit of `runs` comes from the host contract, not from this run.

| `rows` | The reader supplies |
| --- | --- |
| `object` | One object, whose rows are the items |
| `listing` | A list of objects. The rows of all of them, in listing order, are the items. |
| `athena` | An Athena `UNLOAD` manifest, whose data objects hold the rows |
| `inventory` | An Amazon S3 inventory manifest. Each inventory row is an item. The format must be `csv`. |

For `json`, `at` is an RFC 6901 pointer to an array or an object in the document, and `""` is the document itself. An object gives items `{key,value}` in document order. For `csv`, every cell is text, and a field of the row type is decoded from the cell of the same wire name as if it were JSON of its kind. An empty cell is `None` for an `#option` or an optional field, and empty text for a `string`. A missing column, an extra column or a cell that does not fit is an invalid row.

**Execution.**

1. **Read.** Take the list, or pin an immutable snapshot of the source and count its items. More than `max` items, an invalid row or a source that cannot be pinned is `ReadFailed`. An empty collection runs no units and succeeds with an empty result.
2. **Batch.** Fill each batch in order while both limits allow. An item that exceeds the bytes alone is `DataLimit`. A batch is never empty and never split. A batch or an unbatched item is a **unit**.
3. **Dispatch.** Evaluate the input of each unit in order, and start units in order, with at most `at_once` started and not yet committed.
4. **Commit.** Commit results in order, whatever the order of completion. A finished unit waits for the units before it and keeps its place in `at_once`.
5. **Tolerate.** When a failed unit commits, add its item count to `F`. Units commit in order, so the unit at which a map stops does not depend on which finished first. With `N` items in all, the map stops with `TooManyLost` as soon as one of the tests that are written holds. Equality is tolerated.

   ```text
   F > lost        100 × F > lost_percent × N
   ```

   If neither label is written, the first failed unit stops the map with the unit's own error.
6. **Write.** A writer stages results privately and publishes once, all or nothing. If publication fails, the error is `WriteFailed`, and nothing is visible.

When the map stops, no unit starts, running units are cancelled and nothing is published. Effects that finished units had outside the run remain.

| Shape | What is written for each unit, in order |
| --- | --- |
| `full` | A record with the unit's position, identity, input, status, start and end times, and its result or problem |
| `compact` | The result, or the problem of a failed unit |
| `flat` | As `compact`, with a result that is a list written as its items |

**Errors.** `DataLimit` with a `read` or a `batch` line, `ReadFailed` with `read`, `WriteFailed` with `write`, and `TooManyLost` with `lost` or `lost_percent`. Without those two, also every code in the `fails` of the graph and, for `runs`, `ChildEnded` and `ChildRefused`.

**Example.**

```vl state
score: map runs max:500000 at_once:1000 lost:500 lost_percent:1
  read exports({key:"scores/\(in.day).csv"}) needs:read within:1m
  rows object csv(#score_row,header:first,delimiter:comma)
  batch 100 bytes:65536
  each score_batch({day:in.day,first_index:index,rows:batch})
  write archive({prefix:in.day}) needs:write within:2m jsonl:flat
  Ok -> finish(receipt:res)
  DataLimit|ReadFailed|WriteFailed -> raise
  TooManyLost -> fail BadExport "Too many rows could not be scored."
```

### Reduce

**Purpose.** Run one graph for each item, in order, where each step receives the result of the step before. Use it when a step needs an effect or a service result. For a computation alone, use [`fold`](#folds).

**Grammar.**

```ebnf
Reduce = "reduce" Expr "max" ":" positive { i2 Check } Source i2 Each { i2 Retry } Outcomes .
```

The expression is the first carried value. `max` is the most items, 1–1,000,000. The source is that of a [`map`](#map). The input on the `each` line reads `carry`, `item` and `index`.

**Static rules.** The type of `carry` is the graph's result type, `R`. The first value must be proved to be in `R`. `res` has type `R`. The [accumulator rule](#accumulators-and-carries) applies.

**Execution.**

1. Read the source as a `map` does. Evaluate the first value once.
2. For each item in order, evaluate the input, run the graph and make its result the new `carry`. Commit each step before the next begins.
3. Succeed with the last `carry`. With no items that is the first value.

One step runs at a time. Nothing is reordered, skipped or tolerated.

**Errors.** `DataLimit` and `ReadFailed` with a `read` line, and every code in the `fails` of the graph, from the first step that fails.

**Example.**

```vl state
post: reduce 0 max:12
  from entries
  each post_entry({balance_cents:carry,entry:item})
  Ok -> end res
  Lost|Rejected -> raise
```

### Loop

**Purpose.** Run one graph repeatedly until a test passes, with a fixed ceiling.

**Grammar.**

```ebnf
Loop = "loop" name "(" Expr ")" "until" ":" Expr "max" ":" positive { i2 Check } { i2 Retry }
       Outcomes .
```

The name is a graph that only this state uses, and the argument is the first carried value. `until` is a `bool` that reads `carry`. `max` is the most rounds, 1 through the host's loop ceiling.

**Static rules.** The graph's input and result types must be the same type `A`, which is the type of `carry` and of `res`. The first value must be proved to be in `A` and to meet the graph's `requires`. So must every value with which another round begins: for an arbitrary result of the graph that meets its `ensures` and fails `until`, the `requires` is a goal.

**Execution.**

1. Evaluate the first value.
2. Spend one round and run the graph with `carry` as its input. The spent round is recorded first, so no restart gives back a round whose effects can have been seen.
3. Make the result the new `carry` and evaluate `until`. If it is true, succeed with `carry`.
4. If rounds remain, repeat from step 2. Otherwise the error is `LoopLimit`.

The graph always runs at least once. The test comes after the round.

On a clause that names `LoopLimit` alone, `carry` is the value of the last round. A program that can use an unfinished answer says so there.

**Errors.** `LoopLimit`, and every code in the `fails` of the graph.

**Example.**

```vl state
poll: loop poll_once({done:false,job:in.job}) until:carry.done max:30
  Ok -> end res.job
  LoopLimit -> fail StillRunning "Job \(carry.job.id) did not finish."
  Lost -> raise
```

### Call

**Purpose.** Run another workflow.

**Grammar.**

```ebnf
Call = "call" ( "sync" | "start" ) name Args [ Needs ] Within
       { i2 Check } { i2 Retry } [ i2 Rate ] { i2 Expect } Outcomes .
```

| Part | Meaning | Limits |
| --- | --- | --- |
| `sync`, `start` | `sync` runs the other workflow and uses its result. `start` starts it and goes on. | A mode that the host grants |
| The name | A workflow alias. The contract binds it to one deployment. | |
| `within` | For `sync`, the time for the called run to finish. For `start`, the time for it to be accepted. | |

**Static rules.**

1. Calls between deployments must not form a cycle, and a chain of `sync` calls is at most 16 deep. The host contract establishes both, or the program is refused with `E_CYCLE`.
2. With `sync`, `res` has the called workflow's result type. With `start`, `res` is `{run:string&len>=1&len<=128}`, the identity of the new run.

**Execution.** The called run has its own identity, input validation, history, deadline and budget. Its identity is this state's [operation key](#operation-identity) with the number of called runs of this state that have already ended. A lost response, a `Socket` error or a restart therefore finds the same run and never starts a second one. With `sync`, a retry after the called run has ended starts a new run, which needs the same permission as a [repeat](#retry). `Timeout` of a `sync` call first cancels the called run and waits for its end. With `start`, every attempt has the same identity, so a retry finds the run that an earlier attempt may have started.

| | `sync` | `start` |
| --- | --- | --- |
| Succeeds when | The called run succeeds | The called run is accepted |
| If this run is cancelled or times out | The called run is cancelled | The called run continues |
| If the called run ends as `failed` | Its own code and cause | No effect here |
| If it ends as `cancelled` or `faulted` | As [Propagation](#propagation) says | No effect here |

**Errors.** `ChildRefused` if the called workflow does not accept the run, `DataLimit`, `Socket`, `Timeout` and, as for a task, `Unexpected`. With `sync`, also `ChildEnded` and the public codes of the called workflow, which the contract lists.

**Example.**

```vl state
bill: call sync billing({cents:total_cents,customer:in.customer}) needs:run within:10m
  expect res.cents==total_cents
  Ok -> ship(invoice:res.invoice)
  CardDeclined -> end Unpaid
  ChildEnded|ChildRefused|DataLimit|Socket|Timeout|Unexpected -> raise
```

### Ask

**Purpose.** Suspend until a person answers.

**Grammar.**

```ebnf
Ask = "ask" name "(" Expr ")" [ Needs ] Within { i2 Check } { i2 Expect } Outcomes .
```

The name is a role alias in the contract, which says who may answer. The argument is what the person is shown, in the contract's question type. `within` is how long to wait.

**Static rules.** `res` has the answer type that the contract declares for the role at this state.

**Execution.** Evaluate the argument once and record the open request with its deadline. The run suspends. An adapter outside the run shows the request to people who hold the role, as often as it likes. An answer is accepted only if all of these hold.

1. The request is open and its deadline has not come.
2. The host has authenticated a person, and the person holds the role.
3. The grant is still in force.
4. The answer fits the answer type.

Any other answer is refused and changes nothing. The first accepted answer closes the request. A "no" is an answer and takes an `Ok` clause. The answer of a model, a service account or the workflow itself is not a person's answer, and the host must not accept it.

The record holds a public identity for the person who answered. The program cannot read it. Replay uses the recorded answer and never asks again. A restart leaves an open request open, with its deadline unchanged.

**Errors.** `Timeout` and, as for a task, `Unexpected`.

**Example.**

```vl state
approve: ask release_owner({pr_number:in.pr_number}) needs:approve within:1d
  expect res.pr_number==in.pr_number
  Ok({approved:true,..}) -> release
  Ok({approved:false,..}) -> end Held
  Timeout -> end Held
  Unexpected -> raise
```

### Event

**Purpose.** Suspend until a matching event arrives from outside. When this workflow itself calls the service that will answer, use a [`task`](#task) in `token` mode.

**Grammar.**

```ebnf
Event = "event" name Args [ Needs ] Within { i2 Check } { i2 Expect } Outcomes .
```

The name is an event alias in the contract. It stands for one kind of event from one source. The argument is the **key**, which says which event of that kind: a `string` of 1–256 bytes, or nothing if the contract says that any event will do. `within` is how long to wait.

**Static rules.** `res` has the payload type that the contract declares for the alias.

**Execution.** Evaluate the key once, record the open wait and suspend.

1. An event matches if its tenant and alias are the same and its key has the same bytes. There are no patterns.
2. Only an event accepted after the wait is recorded can match. An earlier event is not kept. If the event could come first, open the wait in a branch of a [`parallel`](#parallel) before the step that causes it.
3. An event goes to every open wait that it matches. A wait takes the first event that matches and closes.
4. An event whose payload does not fit the payload type is refused at the edge and matches nothing.
5. The adapter authenticates the source. A workflow cannot send an event to itself or to another run.

**Errors.** `Timeout` and, as for a task, `Unexpected`.

**Example.**

```vl state
deployed: event deploy_finished(in.sha) needs:read within:1h
  expect res.sha==in.sha
  Ok -> end res.outcome
  Timeout|Unexpected -> raise
```

### Observe

**Purpose.** Bring one fact that is not determined by the input into the run, and record it.

**Grammar.**

```ebnf
Observe = "observe" ( "time" | "uuid" | "random" ) { i2 Check } Outcomes .
```

| Fact | Type of `res` | Value |
| --- | --- | --- |
| `time` | `instant` | The current UTC time in whole seconds |
| `uuid` | `string&len==36` | A random version 4 UUID in lower case |
| `random` | `int&>=0` | A uniform number from 0 through 2⁶³−1 |

**Static rules.** The host contract must permit this fact at this state, or it is `E_GRANT`.

**Execution.** Obtain the fact once, record it and continue. Replay uses the record. This is the only source of time, identity and randomness. To get many random numbers from one observation, use [`mix`](#numbers).

**Errors.** `TaskFailed` if the fact cannot be obtained.

**Example.**

```vl state
draw: observe random
  Ok -> announce(winner_index:res%100)
  TaskFailed -> raise
```

## Execution

There is one runtime. What a program does, how it waits, what is recorded and what survives a crash are the same for every program. A program cannot ask for a faster or a weaker kind of execution, and neither can a contract.

### Runs

A **run** is one execution of one admitted program on one input. It is in exactly one of these statuses.

| Status | Meaning | Final |
| --- | --- | --- |
| `running` | It has work in progress or is [waiting](#waiting) | |
| `succeeded` | The root graph ended with a result | Yes |
| `failed` | The root graph ended with an error | Yes |
| `cancelled` | An authorized caller cancelled it | Yes |
| `faulted` | A [hard fault](#hard-faults) ended it | Yes |

A final status never changes. A caller starts a run with an input and may give it a name. Within a deployment, the same name with the same input finds the existing run, and the same name with another input is refused.

Each graph invocation has its own frame, which holds its input, its slots, its current state and its counters. An invocation is identified by its **path**: the states and the branch, unit and round numbers that lead to it from the root.

### Steps

Execution proceeds in steps. A step reads the frame as it was, checks authority, budget and [assertions](#assertions), computes, and commits its record and its successor state together or not at all. Two steps of different branches or units may run in any order, because neither can see the other.

Given the same program, contract, input and recorded observations, the sequence of states, the values, the charges and the operations requested are the same on every implementation. Elapsed time and the order in which services answer are observations. They are recorded and replayed. [Schedules](flowlang-formal.md#schedules) proves that the order of independent steps does not change the outcome of a `parallel` or a `map`, and names the three ways in which it still can: a hard fault, a mutation that cannot be settled and a deadline.

### Waiting

Waiting works as it does in the Amazon States Language. A run that waits is **suspended**. It holds its recorded state and its reserved memory, and no thread, worker or connection. It may wait for as long as its deadline allows, and restarts and new versions of the engine do not disturb it.

| What is waited for | Written | Wakes on |
| --- | --- | --- |
| A duration | `wait for:` | The recorded wake time |
| A time | `wait until:` | The recorded wake time |
| A job that a service runs | `task sync` | The job's final result, seen by the adapter |
| A callback | `task token` | An accepted use of the ticket |
| A worker | `task worker` | The worker's result |
| A run of another workflow | `call sync` | That run's final status |
| A person | `ask` | The first accepted answer |
| An outside event | `event` | The first match |
| The next attempt | `retry`, `rate` | The recorded end of the delay |

1. Every wait has a deadline that is written in the program. An operation's own deadline ends it in `Timeout`, which a clause handles. The run's deadline ends the run.
2. What ends a wait is recorded once. Of two things that could end it, the first recorded one counts and the other changes nothing.
3. A wait is registered in the history before anything outside can answer it, so no answer is lost between the two.
4. `beat` watches a `task`. Each accepted heartbeat is recorded and moves the heartbeat deadline.
5. Time spent stopped counts. A run that wakes after its deadline has lost.
6. An engine may run a program that cannot wait in whatever way is fastest. Nobody can tell from its results or its history.

### Deadlines

1. Time is counted in whole seconds, and the time that a run records never goes back. If the machine's clock does, the last recorded time is used until the clock has passed it. The run's deadline is the header's `within` after its accepted start.
2. Every other deadline is the sooner of its own and those of everything that encloses it.
3. A deadline excludes its own instant. A result that arrives at the same second as the deadline has lost.
4. The run's deadline ends the run as `faulted` with `RunTimeout`. No clause sees it and no retry extends it. If the engine is stopped at that second, the first step after the restart records it.
5. Time spent stopped or restarting counts.

Events that wait to be handled and carry the same second are handled in this order: hard fault, cancellation, the run's deadline, attempt timeout, heartbeat expiry, the end of a wait, everything else. Within one rank the recorded order of arrival decides.

### Cancellation

Cancelling a run revokes its tickets, closes its open waits and requests, and cancels its branches, its units and the runs it started with `call sync`. Jobs started in `sync` mode are asked to stop, within a bound. Cancelling cannot undo an effect that has happened.

Branches and units are also cancelled when a sibling fails. In each case the mutations they had in flight are [settled](#unresolved-effects) within the contract's limit for cleanup.

- **The run goes on.** The error of the `parallel` or `map` is not offered to a retrier or a clause until every cancelled child is settled. If one cannot be, the run ends as `faulted` with `Indeterminate`.
- **The run has ended.** Its status does not change. What could not be settled stays in the history as unresolved, and a [redrive](#redrive) must settle it first.

### Evaluation and commit

The slots of a route and its target are one step. If the state's operation succeeded and the step has committed, the operation is never performed again.

## Effects

An **effect** is an operation that leaves the run: a `task`, `http`, `call`, reader, writer, `ask` or `event`. The host contract says for each whether it **mutates**, that is, changes something outside.

### Operation identity

Every effect has an **operation key**. It is the [canonical encoding](#appendix-f-canonical-encoding) of this list.

```text
[tenant, deployment, run, path, state, role, operation, ordinal]
```

`path` is the invocation path, which includes the attempt number of every enclosing repeat. `role` tells apart the operations of one state. It is `read`, `write`, `unit` or `main`. `operation` is the kind of effect. `ordinal` counts the staged units of a writer and is otherwise zero. The attempt number of the effect itself is not in the key. Every attempt of a mutation sends the key and the same argument bytes.

An effect that does not mutate is sent without its key. A crash can lose a record that it was computed from, such as a random number that had not been made durable, and the effect is then sent again with [other arguments](flowlang-formal.md#replay). A service that matched the two by their key would answer the wrong question.

### Intent and outcome

1. Before an attempt is dispatched, its key, arguments and attempt number are recorded as an **intent**, under the rule for [late writes](#late-writes). A recorded intent spends one send, whether or not the request left the machine.
2. An outcome counts only when it is recorded. The first outcome recorded for an attempt that is still live is the outcome.
3. An intent without a recorded outcome is **unresolved**. That happens when an attempt ends in `Timeout`, `HeartbeatTimeout` or `Socket`, or is cancelled after its dispatch. It also happens after a crash, to an attempt that nobody can answer any more. It shows that a request may have been sent. It shows nothing about what the service did.
4. In the modes `sync`, `token` and `worker`, and for `call sync`, the adapter reports that the request was **accepted**, and that is a record. An accepted attempt, an `ask` and an `event` stay open through a crash, with their deadlines, because their answer can still come.
5. An attempt of a mutation that was neither accepted nor answered before a crash ends in `Socket`, and a writer's in `WriteFailed`. It is then treated like any other attempt with that error.

### Repeating an effect

| Effect | Retry |
| --- | --- |
| Does not mutate | Allowed |
| Mutates, and the contract guarantees deduplication by key | Allowed |
| Mutates, without that guarantee | Not allowed. A `retry` or `rate` line is `E_IDEM`. |

Deduplication means that the service performs the operation at most once for a key, returns the outcome of that one performance to every repeat, whether it was good or bad, and keeps that record for as long as the run could still repeat it. An answer that says that the operation was not performed is no such outcome, and a later attempt may perform it. An HTTP method proves nothing about deduplication. The author does not claim it. The contract grants it, and `flow show` prints which row applies.

### Unresolved effects

An effect that does not mutate needs no settling. Its error goes to the retry rules at once, and it may be sent again within its allowance. For a mutation:

1. With deduplication, a matching retrier may send it again without asking, because the service returns the first outcome for the key.
2. In every other case, and when the retries are spent, the mutation is **settled** before its error reaches a clause. The runtime asks the adapter about the key.

| Answer | Meaning | What follows |
| --- | --- | --- |
| `Final(outcome)` | The operation was performed or refused, with this outcome | The outcome is recorded as if it had arrived in time |
| `Accepted` | After a crash, in the modes that can be accepted: the work is in progress | The attempt stays open, with its old deadlines |
| `NoEffect` | No attempt so far has had or can have an effect | The error applies and the retry rules decide |
| `Pending`, or no answer | Not settled | Ask again, within the contract's bound |
| Anything else, or the bound is reached | Unknown | The run ends as `faulted` with `Indeterminate` |

A mutation whose outcome is unknown is never treated as handled, and without deduplication it is never sent again. A clause for `Timeout`, `HeartbeatTimeout` or `Socket` after a mutation therefore runs only when it is known that nothing happened.

An outcome that is known is not unresolved, even if it is bad. If a mutation succeeded and its answer then fails its type or an `expect`, the error is `TaskFailed` or `Unexpected`. It happened, it is not sent again, and the clause is told so by the code. A retrier on `TaskFailed` for a mutation is therefore allowed only with deduplication, like every other.

## Errors

### Error names

These are the built-in ordinary errors.

| Name | Raised when |
| --- | --- |
| `ChildEnded` | A called run, or the run of a unit, was cancelled, or ended in `RunTimeout`, `Revoked` or `BudgetSpent` |
| `ChildRefused` | A called workflow or a unit's run was not accepted |
| `DataLimit` | External data, or an item alone in its batch, exceeded its size bound |
| `HeartbeatTimeout` | No heartbeat came within `beat` |
| `LoopLimit` | A `loop` used every round |
| `ReadFailed` | A source could not be pinned or read within its time limit, was too long or held an invalid row |
| `Socket` | The connection failed or broke before a final status |
| `TaskFailed` | The service reported a failure that has no declared code, or returned data that does not fit its declared type |
| `Timeout` | An attempt, an `ask` or an `event` reached its deadline |
| `TooManyLost` | A `map` lost more items than it tolerates |
| `Unexpected` | A result failed an `expect` line or a condition of the host |
| `WriteFailed` | A writer failed or reached its time limit, and it is settled that it published nothing |
| `300`–`599` | An HTTP status, by number |

A host contract may declare further codes for an action or a workflow, and a program introduces a code of its own by writing it after `fail`. Neither may repeat a name in this table or in the next, and a name in `fail` must not be one that the contract declares for an operation with another meaning.

There is no error for a failed expression, a missing field, an unmatched clause or a wrong type. An admitted program cannot produce one.

### Hard faults

A hard fault ends the run. No retry, clause or tolerance applies to it.

| Fault | Cause |
| --- | --- |
| `RunTimeout` | The run's deadline passed |
| `Cancelled` | An authorized cancellation. The status is `cancelled`. |
| `Revoked` | A grant the run depends on was withdrawn |
| `BudgetSpent` | A counter reached a host limit that the proof does not cover, such as the number of restarts |
| `Indeterminate` | The outcome of a mutation cannot be established |
| `Diverged` | Replay or stored state does not match the record |
| `AssertFailed` | A proved assertion was false at run time |

A hard fault has no place in an error set. Naming one is `E_ERRORS`. A program cannot continue past a fault whose consequences it cannot know.

### Propagation

1. An ordinary error is offered to `rate`, then to the retriers, then to the one clause that names it, in the state where it happened.
2. The route of that clause continues the graph or ends it.
3. A graph that ends with an error raises that error, with its code and cause, at the state that ran it. In a `map` that tolerates lost items it counts as a failed unit.
4. A hard fault in a child graph is a hard fault of the run that holds it. A unit of a `map runs` and a called run are runs of their own. If one ends as `cancelled`, or as `faulted` with `RunTimeout`, `Revoked` or `BudgetSpent`, its parent sees `ChildEnded` with the name of the fault as the cause. If it ends with `Indeterminate`, `Diverged` or `AssertFailed`, the parent ends with the same fault, because what the child did is not known.
5. At the root, the run ends as `failed`, with the code and the cause.

## Durability

### History

A run's **history** is an append-only sequence of records. It begins with the identities of the program, the contract and the checker, and with the input. Each step, observation, intent, outcome, timer, ticket, accepted answer and terminal status is one record. The run's state is a function of its history and of nothing else.

An implementation may store snapshots and may discard records that a snapshot covers, if replay from the snapshot gives the same state and the same decisions.

### Late writes

An engine may keep records in memory and write them in groups, under one rule. **Before anything outside the run can depend on a record, that record and every earlier record of the run must be durable.** These things outside depend on a record: a mutation that is sent, a ticket, a question or an open wait that someone can answer, a called run, a run that is suspended, and a result or status that is given to anyone.

1. After a crash, a run continues from its last durable record. What came after it is done again. That is only computation, observations and effects that do not mutate. Nobody outside has seen anything of it, except a request that changes nothing.
2. An effect that does not mutate may be sent again by a crash, so the checker reserves it once for each start that the contract's restart limit allows.
3. Charges are a function of the history. Work that a crash makes the engine do again is not charged again. The physical work of a run is at most its proved work, times one plus the limit on restarts.

### Resume

After a restart, an implementation reads the history, [re-checks admission](#when-the-check-runs), takes exclusive ownership of the run, settles [unresolved effects](#unresolved-effects) and continues. Recorded results are used and never requested again. Deadlines, spent attempts, spent rounds and charges keep their values. At most one owner can extend a history.

### Redrive

A redrive continues work that ended in `failed`, `cancelled` or `faulted`. A final status never changes, so a redrive starts a **successor run**.

1. The successor has the same program, contract identity and input as its predecessor, and its own identity. `ctx.run.redrives` is one greater.
2. It begins with the predecessor's history up to the states that did not complete. A state is **complete** if its route committed and was not the `fail` or `raise` through which the run failed. Complete states, branches, units and rounds keep their results and are not run again.
3. Each state that did not complete is entered again with the slots it had, with fresh attempts and fresh retry counts. In a `reduce` or a `loop` that is the step or round that did not complete.
4. The successor has a new deadline, `within` after its own start, and a new budget.
5. Every mutation that the predecessor sent in a state that is not complete must first be settled under its old key, also if its outcome was recorded. If the answer is an outcome, the state uses it, sends nothing and does not retry. Only `NoEffect` lets it send again. If one cannot be settled, the redrive is refused. So a payment that went through and then failed its `expect` is not made twice.
6. A state that only moves on gives the same route again. To change what happens, change the program or the input and start a new run.

The contract says who may redrive, within how many seconds and how many times. A redrive outside those limits, or of a `succeeded` run, is refused with `E_REDRIVE`.

## The engine

An engine that runs Flow must be built like this. The requirements follow the design of the [runtime contract](../velvet-ballistics-MASTER.md) in this repository. They are requirements and not measurements.

### Engine requirements

1. **Numbers and not names.** The engine executes the plan in the artifact. States, slots, constants and operations are indexes into fixed tables. It reads no source, and it looks up no name while it executes a step.
2. **Hot and cold apart.** What every step needs is kept small and together. Names, source positions, messages and other data for people are stored apart and are not touched by a successful step.
3. **Everything is reserved first.** Admission of a run reserves its slots, stacks, timers, queue places, in-flight operations and history buffers, at the sizes that the checker [proved](#budgets). If one cannot be reserved, the run does not start and the answer is `E_CAPACITY`.
4. **No allocation after that.** Executing a run neither allocates nor frees memory. Space belongs to the run until it ends and is then reused.
5. **Every queue is bounded.** A full queue refuses or suspends. It does not grow, drop or overwrite a record.
6. **One owner.** A run belongs to one shard at a time. No other thread reads or writes its state.
7. **Run until something outside is needed.** Steps that only compute execute one after another without a thread, a task or a context switch for each. Calls to services happen elsewhere and never block the shard.
8. **Work in batches.** The engine takes events, dispatches requests and writes history in bounded batches, at its own pace. An outside event is queued and never handled in place. Group writes must keep the order that [Effects](#effects) and [Late writes](#late-writes) require.
9. **Waiting is free of workers.** A suspended run holds its reserved state and no thread.
10. **Assertions stay on.** Assertions are evaluated in production, and their cost is in the budget.
11. **Tested at both ends.** State is checked before it is written and after it is read. Padding and unused bytes are zero.
12. **Independent work side by side.** An engine should execute independent branches and units on as many lanes as `at_once` and the contract allow.
13. **No claim without a measurement.** A statement about speed must come with a benchmark that others can repeat, including the program, the machine, the latency distribution and the number of allocations. A change meant to improve speed shows the numbers before and after.

The compiler knows from the source which programs can never suspend and which never mutate. An engine may use that to choose a faster plan. It may not use it to change a result, a record or an error.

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

The **host contract** is the trusted half of a deployment. The host writes it, or a tool the host trusts. The author of a program never supplies it, and a checker must obtain it through a channel that the author cannot write to. This specification defines its content. Its file format belongs to the implementation.

| Part | Content |
| --- | --- |
| Identity | Tenant, deployment and the accepted checker identities |
| Program | The canonical source bytes that it approves for running. They may be absent while a program is being written. |
| Modules | The digest and the bytes of every [module](#modules) that a program may import |
| Conditions | What the program must require, ensure and keep. See [Conditions on the program](#conditions-on-the-program). |
| Names | Words added to the [units](#names-and-units), and an assertion density above the least |
| Types | Named types, in the language of [Types](#types). The input and result types of the root graph. |
| Trigger | The permitted [trigger](#triggers) and how its adapter builds the input |
| Grants | For each operation at each state: the alias, its mode, its capabilities, argument and result types, declared errors, credential, origin and methods, path type, limits for `within`, `beat` and `at_once`, whether it sends heartbeats, whether it mutates and whether it deduplicates |
| Flows | For each workflow alias, the deployment it names, the modes allowed and the codes it can fail with |
| People and events | For each role, who may answer and the answer type. For each event alias, the source and payload type. |
| Permissions | The states that may observe `time`, `uuid` or `random`, and the composite states that may [repeat](#retry) effects |
| Error codes | The codes that the root may fail with |
| Limits | The ceilings in the next table |
| Redrive | Who, how soon and how often |

### Limits

| Limit | Limit |
| --- | --- |
| Source bytes | Physical sends |
| Checker fuel and solver resource | Adapter operations, lookups included |
| Work units for a run | Child runs |
| The header's `bytes` | Bytes of output |
| Memory | The run's deadline |
| Concurrent lanes | Loop rounds |
| Operations in progress | Restarts of a run |
| History records | Work and time for cleanup |
| History bytes | Accepted events |

Every limit must be present. Zero disables the resource.

### Grants

1. An operation is matched as a whole against one grant for its state. Parts of two grants never combine. No match is `E_GRANT`.
2. A grant for a state that does not exist, or that the program does not use, is `E_GRANT` too, so the contract and the program describe the same thing.
3. Authority is checked when an operation is dispatched, when its result arrives and when a run resumes. A question to an adapter about a key, and a request to stop, belong to the intent that they concern. They are allowed after its grant is withdrawn, since otherwise nothing could be settled.

### Conditions on the program

The easiest way past a proof is to weaken what is proved. These parts of the contract are therefore out of the author's reach.

1. **Root conditions.** The contract may state `requires` and `ensures` conditions for the root graph, in the language of [assertions](#assertions). Its `requires` is tested on the input at the start of a run and is then a premise. Every success of the root must prove its `ensures`. If one cannot be proved, the program is refused with `E_ASSERT`. The program's own lines add to these and replace none.
2. **Operation conditions.** A grant may state a condition over `args`, which the program must prove before it uses the operation. It may state one over `args` and `res`, which the runtime tests as it does an `expect`.
3. **Kept assertions.** The contract may list assertions that a person has approved, each by graph, state, line kind and text. The program must contain every one, or it is refused with `E_RATCHET`. An author can add assertions and cannot quietly remove one.
4. **Whole input.** The contract may permit the program to refuse some of the input that it allows. Without that permission it is `E_NARROW`.
5. **Separate hands.** The author of a program must not be able to write, approve or select its contract. A model may draft a contract. A person approves it, and the host records who did. A change to the contract and a change to the program are two approvals.

### Public data

Every value in a program is public to the people who can read its history. A host type may be marked `derived` or `secret`. A program that uses such a type anywhere is refused with `E_SECRET`. Secrets reach a service only through a credential alias, which the adapter resolves. Programs cannot read a secret, test it, measure it or learn whether it exists.

### Program identity

A **deployment** binds five things.

1. The canonical source bytes.
2. The host contract.
3. The checker identity.
4. The adapter and worker identities that the contract names.
5. The [evidence](#evidence).

Identity is by bytes. Two programs that mean the same and differ in one byte are different programs, and approval of one is not approval of the other. Changing any of the five makes a new deployment. A run is pinned to the deployment it started with. A host may point an alias at a new deployment. Runs that have started do not move.

## Verification

A program runs only if a checker has proved that it cannot go wrong in the ways listed here. The proof is made for every input that the types allow, not for samples.

### Admission

The checker applies these phases in order. The first phase that fails decides the [diagnostic](#diagnostics).

| Phase | Decides | By |
| --- | --- | --- |
| 0. Framing | Bytes in the file and on a line, encoding, edition and checker identity | Checker |
| 1. Grammar | The file as a [loose text](#canonical-form) matches `SourceFile`. Imports by digest. The other source limits, duplicates, names and single claims. | Checker |
| 2. Structure | Targets, acyclic graphs, ownership, reachability, assertion density and [canonical form](#canonical-form) | Checker |
| 3. Data | Scope, types, labels, bounds, units, slots, unused names and the [coverage](#coverage) of every `case` and every `Ok` | Checker |
| 4. Authority | Grants, capabilities, triggers, repeats, the errors of every operation and graph, and public data | Checker |
| 5. Proof | Every [verification condition](#verification-conditions) | Z3 and the [kernel](#certificates), on goals the checker generates |
| 6. Evidence | The plan to be run is the program that was checked | Checker |
| 7. Start | The input fits its effective type. Grants are still in force. Capacity is available. | Runtime |

In phase 7 an input that does not fit its type, or that a root `requires` excludes, is `E_INPUT`, a withdrawn grant is `E_REVOKED` and missing capacity is `E_CAPACITY`. In each case no run starts.

Phases 0–6 depend only on the canonical source, the contract and the checker identity, apart from the [rules about comments](#comments).

### Verification conditions

The checker visits every state once, in [canonical order](#canonical-form), with the facts that hold on entry. Where edges meet it [merges](#merging-facts) their facts, so the work grows with the size of the program and not with the number of paths. At each point below it emits one **goal**: a set of premises and a conclusion. A conclusion with `&&` at the top is one goal for each side.

| Condition | Goal at each place | Refusal |
| --- | --- | --- |
| Overflow | The result of every integer operation is an `int`. The result of every float operation is finite. | `E_OVERFLOW` |
| Division | Every divisor is not zero. The remainder of every `div_exact` is zero, which is `E_RANGE`. | `E_DIV_ZERO` |
| Index | `0 <= i < len(xs)` for every `xs[i]` and `set_at` | `E_INDEX` |
| Operand | The "Must be proved" column of every other built-in | `E_RANGE` |
| Type | Every value is in the type of the place that receives it: a claim, a parameter, an argument, an input, a result, a cause and a computed limit | `E_RANGE` |
| Merge | Where paths meet, every live slot is carried and the types are compatible, which the checker decides from the types | `E_JOIN` |
| Coverage | Decided from types and patterns by [Coverage](#coverage), without a goal | `E_CASE`, `E_REDUNDANT`, `E_WILDCARD` |
| Liveness | The `requires` and the input type of each graph and function can hold together. Every clause of a `case` state, every guard of any `case` and every `Ok` clause after its `expect` lines can be reached. | `E_DEAD` |
| Size | Every value, intermediate ones included, fits the header's `bytes` | `E_LIMIT` |
| Count | Every list in `from` fits `max`. Every window fits `at_once`. | `E_LIMIT` |
| Time limits | `beat` is less than `within`, and every limit is within its ceiling | `E_TIMEOUT` |
| Budget | The [worst case](#budgets) of each resource is within the contract's limit | `E_WORK` |
| Termination | Every loop and reduce has a counter that starts at its ceiling and falls by one each round | `E_UNPROVED` |
| Assertion | Every `requires` where the graph or function is used, every `ensures` at each `end`, every `assert` and the negation of every `never` on each edge into its state, and every condition of the host | `E_ASSERT` |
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
| list, dictionary | One integer variable for the length, and the symbols of one arbitrary item |
| constructor types | One integer variable for the constructor, and the symbols of each payload |

1. Two reads of one immutable value have the same symbols, also after it is copied into a slot, a field or an argument, or bound by a pattern. The same expression on the same values has the same symbols, and `==` on a value and itself is true. Two calls of a service have different symbols. So do two items of a list: `xs[i]`, `xs[j]`, the items of a list pattern and the item that a comprehension binds each have symbols of their own, which share only the facts that hold of every item. Only the same index expression gives the same symbols. The distinct texts of all literals in one script are numbered together in sorted order, so that joins of literals can be compared.
2. The result of a service, a source, a person or a child graph is an arbitrary value of its declared type. The only other premises are the `expect` lines that were tested, the conditions that the host contract gives for the operation, and the `ensures` lines that were proved. Two more come from the execution rules of [`map`](#map): a collected result has one item for each unit, so at most `max`, and exactly the length of the list in `from` if there is no `batch` line. A batch has from 1 to its greatest number of items.
3. A child graph and a function are checked once, for an arbitrary value of their input types that meets their `requires`. Where they are used, the checker uses the result type and the `ensures`. For a `reduce` or `loop` it also uses the constants between which each integer of the result differs from the integer that the child received as `carry`, where such constants can be proved in the child.

**Conditional facts.** Some symbols stand for a thing that need not exist: the arbitrary item of a list that may be empty, the payload of a constructor that may not be the one, and the quotient, remainder or product of an operation that a guard may skip. Every premise about such a symbol is an implication. Its left side says that the thing exists: the length is at least 1, the constructor is that one, the guard holds. Without this, the facts about an item of type `_|_` or about a division that is not made would contradict each other and [prove anything](flowlang-formal.md#from-values-to-symbols).

**No circles.** A goal is never a premise of itself. Its premises are the facts that arise before it in the order of evaluation, and goals at earlier places, which must be proved as well. In particular, that a result fits `int` is not assumed when that is the goal.

**Conditions.** On each clause, and in each operand that a guard protects, what was matched is a premise and so is the fact that no earlier clause matched. A pattern is a condition on the symbols: a constructor fixes the alternative, a literal or a range bounds the integer, a list pattern bounds the length, and a text pattern narrows the language. A clause for an error carries the facts that held when the state was entered, and nothing about the operation.

**Arithmetic outside the logic.** A product of two variables becomes a fresh variable between the least and greatest products of their bounds. Division by a constant becomes a fresh quotient and remainder with the defining equations. Division by a variable becomes a fresh quotient and remainder, where the quotient is zero or has the sign that the operands give, and its magnitude is at most that of the dividend. These replace an exact value by a range that contains it. They can cause a refusal and never an acceptance that is wrong.

**Floating point.** Goals about `float` values are decided by interval arithmetic with the exact rounding of binary64. They are not sent to Z3. A guard that compares a `float` with a constant narrows the interval where the guard holds. For a total of `k` floats of magnitude at most `m`, every partial total has a magnitude of at most `k·m·(1+2⁻³²)`, for `k` up to 2²⁰. A longer one is `E_RANGE`.

**Text.** A goal that a text is in a type is two goals. One compares byte lengths. The other asks whether the regular language that represents the text is included in the type's patterns and literals, and it is decided by automata. A literal represents itself, a template joins the languages of its parts, an `int` in it represents its spelling, and a built-in without a rule represents every text within its length. A guard that is `matches`, or that compares a text with a literal, narrows the language where it holds.

**Guards on text and floats.** In a guard, and in the fact that an earlier clause did not match, every `!` is first moved inward until it stands before single tests. A single test or its negation narrows the language or interval to exactly the values that pass it. `&&` is then intersection and `||` is union. A test that says nothing about the value leaves it as it was, and so does its negation. Complementing the result of several tests instead would be wrong, because that result may be larger than the exact set. If a route leaves a language or an interval empty, the route is dead, and it is `E_DEAD`. In a script, each test on text or floats is a Boolean variable, fixed to true or false where the language or interval decides it.

**Other tests.** A test that none of these rules can express, such as `contains`, becomes a fresh Boolean variable. The same test on the same values has the same variable.

### Facts about results

These are the facts that a checker uses about the result `r` of a comprehension or a built-in function. It uses no others, so that two checkers accept the same programs. `n` is `len(xs)`, `p`, `q` and `u` are the byte lengths of the first, second and third text, `k` is the last integer operand, and `|r|` is the length of `r` in bytes. Where a product has two unknown factors, the rule for [arithmetic outside the logic](#symbolic-values) applies. "Item facts" are the type, bounds and lengths known of every item.

| Expression | Facts |
| --- | --- |
| A comprehension | With one `for` and no `if`, `n` items. Each `if` makes the least number 0. Further `for` clauses multiply the least and the greatest lengths. The item is the body at an arbitrary choice that passes every `if`. A position is in `0..n-1`. |
| A list expression | The sum of the lengths of its spreads and the number of its other items. An item fact is kept if it holds of everything that went in. |
| `partition`, `unique`, `distinct_by` | At most `n` items, and at least one if `n >= 1`. Item facts are kept. Chunks have 1 to `k` items. If `k` is a literal, there are `⌈n/k⌉` chunks. |
| `sort`, `sort_by`, `sort_desc_by`, `reverse`, `set_at` | `n` items. Item facts are kept, for `set_at` if the new item has them. |
| `all`, `any` | `bool`. Where `all(xs,x -> p)` is true, or `any(xs,x -> !p)` is false, `p` holds of every item of `xs`. |
| `count` | `0..n` |
| `oks`, `errors` | At most `n` items each, and `n` together. The payload facts are kept. |
| `group_by` | At most `n` entries, and at least one if `n >= 1`. Each list has 1 to `n` items. Item facts are kept. |
| `min_by`, `max_by`, `last` | `Some` exactly if `n >= 1`. The payload has the item facts. |
| `get(xs,i)`, `index_of` | `Some` exactly if `0 <= i < n`; with a payload in `0..n-1` |
| `zip` | The lesser length. Item facts are kept. |
| `slice` | `max(0,min(to,n)-max(from,0))` items. Item facts are kept. |
| `range` | With a literal `step`, exactly `max(0,⌈(to-from)/step⌉)` items. Otherwise at most `abs(to-from)`. Every item lies from `from` to `to`, and does not equal `to`. |
| `sum` of `int` | With every item in `a..b`, from `n·a` to `n·b`. Partial totals lie between `min(0,n·a)` and `max(0,n·b)`. |
| `min_of`, `max_of`, `average` | `Some` exactly if `n >= 1`. The payload is between the least and the greatest item. For `average` it is between `a-m·2⁻³²` and `b+m·2⁻³²`, rounded outward, where the items are in `a..b` and `m` is the greater magnitude, because rounding can carry an average [out of the range](flowlang-formal.md#result-facts) of its items. More than 2²⁰ items is `E_RANGE`. |
| `put`, `without`, `to_dict`, `merge` | `len(d)` or one more; `len(d)` or one fewer; from the number of required fields to the number of all fields; from the greater length to the sum of the lengths |
| `as`, `or_default` | The payload of `as` has the facts of `e` and those of `U`. `or_default` is the payload or `e`, one case each. |
| `abs`, `min`, `max`, `clamp`, `seconds_between`, `add_seconds`, `epoch_seconds`, `from_epoch` | Exact, by cases |
| `%`, `div_floor`, `div_ceil`, `div_exact` | As [arithmetic outside the logic](#symbolic-values) says |
| `pow(a,b)` | Exact for literals. Otherwise `0..M` if `a >= 0` and `-M..M` if not, where `M` is the greatest magnitude of `a`, at least 1, to the greatest `b`. |
| `sqrt`, `to_float`, `floor`, `ceil`, `round`, `round_to` | The function at both ends of the interval. Each is monotonic. |
| `parse_int`, `parse_float`, `mix` | The range of the result type |
| A template | `\|r\|` is the sum of the parts. An `int` has 1–20 bytes and a `bool` 4–5. |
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
| `radix`, `fixed`, `float_text`, `instant_text` | The length in the function's own table |
| `to_json` | `\|r\|` is at most the longest [JSON form](#encoding-json) of any value of the type |
| `parse_json(s,#T)` | The payload of `Ok` is an arbitrary value of `T` |
| `date_parts` | `month` in 1..12, `day` in 1..31, `hour` in 0..23, `minute` and `second` in 0..59, `weekday` in 0..6, `year` in 1..9999 |

### Merging facts

A state with one incoming edge keeps every fact of that edge. At a state with several, each slot gets fresh symbols, and the checker finds what is known about them in this order.

1. **Ranges.** Each integer, length and interval gets the least lower bound and the greatest upper bound that any edge gives. A language becomes the union of the languages.
2. **Shared facts.** Each fact known on any edge is a candidate, in the order of the edges and then in the order in which the facts arose. Slots in it are replaced by the fresh symbols. It is kept if a goal proves it on every other edge. Otherwise it is dropped.
3. **Assertions.** Each `assert` and `never` of the state is a goal on **every** edge, with the facts of that edge and the values that its route writes. The start of a graph is an edge into its first state. Once proved on all, it is a fact of the state.

A dropped fact is not an error in itself. A later goal that needed it fails, and the author states it as an `assert` at the meeting point, adds a `case` after it, or makes a [claim](#claims). In the first [worked program](#a-refund-with-approval) one path reaches `pay` with `approved` false and a small amount, and the other with `approved` true and a large one. No fact of either holds on the other. `assert approved||due_cents<=5000` holds on both, and after it the state knows it.

### Accumulators and carries

A fold, a `reduce` and a `loop` need a fact that holds before every round. The checker finds it in a fixed way. It tries these rules in order for each integer, length, list and text that the accumulator holds. A `bool`, a constructor, and an alternative of a join of literals need no rule, because they can only have the values of their type.

1. **Claimed.** If the seed is `e&#T`, the accumulator has type `T`. For a `loop` or `reduce` it has the declared type of `carry`. The goals are that the seed is in `T` and that the body maps `T` into `T`.
2. **Counted.** Let `k` be the number of rounds done. If the body adds to the value an amount that the facts put between constants `a` and `b`, for an arbitrary item and an arbitrary value of the accumulator's [kind form](#typing), then the value is between `seed + k·a` and `seed + k·b`, with `k` at most the greatest number of rounds less one when a round begins. The goal is the same as in rule 1, with this fact as a further premise. The same rule applies to the byte length of a text and to the length of a list or dictionary. A fact about the items of a list is kept if it holds of the seed's items and a goal proves it for every item of the body's result, with the premise that it holds for every item of the accumulator.
3. **Floating point.** A `float` uses rule 1 only.

If no rule succeeds, the program is refused with `E_UNPROVED`. The author can claim a tighter type, change the computation or clamp the value.

For example, `fold(xs,0,(total,x) -> total+x.score_points)` with at most 100 scores in 0..100 satisfies rule 2 with `a = 0` and `b = 100`. The total is within 0..10000, and no sample was run to learn that.

### Maps of any size

A `map` is checked with one arbitrary item at an arbitrary position. Its obligations do not grow with the number of items. The checker relies on these facts, which the execution rules for [`map`](#map) establish and a runtime must preserve.

- Each item is in exactly one unit, and units are in order.
- The units are at all times divided into not started, in progress, finished and waiting, and committed. The committed units are a prefix.
- In progress and waiting together never exceed `at_once`. Units start in order, so the oldest uncommitted unit always has a place and the map can always proceed.
- The failure count is the sum over the committed prefix.

### Budgets

The checker computes an upper bound for each resource in the contract's limits, in exact integers. It uses proved maxima for every length, count and computed limit. The comparison with the contract is a goal like any other.

| Construct | Additive resources, such as work, sends and history | Resources held at once, such as memory and lanes |
| --- | --- | --- |
| Sequence | The sum | The largest step, with everything still live |
| `case` and outcomes | The guards, then the costliest route | The largest route |
| An effect | One attempt times `max_sends`, with waits, heartbeats and lookups | One attempt, held until it is settled |
| `parallel` | The sum of the branches and the join | The sum of the branches, with the join |
| `map` | Reading, `max` times selection and processing, and writing | `at_once` times one unit, with the committed results |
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

A liveness goal is asked about ranges that contain the exact values. It can miss a dead route or an empty assertion and never refuses one that can be taken. [Coverage](#coverage) says what to write where the types demand a clause that the facts exclude.

Every other answer refuses the program. That includes `unknown`, a resource limit, a crash, no answer and output that is not exactly one of the two words. For a proof goal, `sat` refuses with the code of its condition and may give a counterexample. `unknown` refuses with `E_UNPROVED`.

Premises that contradict each other prove anything. That is why [liveness](#verification-conditions) is asked where an author could introduce a contradiction: in a `requires`, a guard or an `expect`. Without it, `expect res.seen_count<0` on a count would make every claim after it provable.

### Certificates

Z3 is a large program, so its word is not enough. For every goal the compiler also makes a **certificate**, and a small program called the **kernel** checks it.

| Answer | Certificate |
| --- | --- |
| `unsat` | A finite tree. Each inner node splits on a Boolean variable or a linear inequality `e <= 0` of the script, or on `x <= k` and `x >= k+1` for an integer `x`. An equation counts as two inequalities. A leaf is one of two things. It names an assertion that the choices on the way to it make false. Or it gives a whole-number weight of at least 0 to each inequality that holds there, so that the weighted sum is a constant `c <= 0` with `c` at least 1. |
| `sat` | A value for every variable of the script |

1. The kernel reads a script and its certificate, does exact integer arithmetic and answers yes or no. It does not search and shares no code with Z3.
2. A goal is proved only when Z3 gives the accepted answer and the kernel accepts the certificate. A missing or refused certificate is `E_UNPROVED`.
3. A tree [always exists](flowlang-formal.md#certificates), because every variable in a script has finite bounds, which the script states. One larger than the checker fuel allows is `E_UNPROVED`. How the compiler finds a tree is not specified, because the kernel does not trust it. The method must be deterministic, and it is part of the checker identity.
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

5. **Resource limit.** The solver is stopped by `rlimit`, which counts its own steps and not time. The same binary with the same script is expected to spend the same count everywhere. The re-check records it, and a different answer is refused. The timeout value above turns the wall-clock timeout off. If a watchdog ends the process because of elapsed time, there is no verdict, and the program is not admitted until the check is run again.
6. **Fuel.** The checker counts its own steps, goals and bytes against the contract's checker fuel. Running out is `E_UNPROVED`.

### Theorems

[The Formal Foundation](flowlang-formal.md) defines a core calculus, translates every construct of this specification into it, and states and proves these results. The proofs are written for a reader. No machine has checked them. Each carries its status there, and the [assumptions](flowlang-formal.md#trust-assumptions) they rest on are listed.

| Result | What it says |
| --- | --- |
| [Lattice laws](flowlang-formal.md#lattice-laws) | Types are a bounded distributive lattice, and the [meet rules](#meet-rules) compute it |
| [Coverage](flowlang-formal.md#soundness-and-completeness) | A `case` that is accepted has a clause for every value, and the algorithm ends |
| [Expressions](flowlang-formal.md#meaning-of-expressions) | Every expression has one value, and it is in its type |
| [Preservation](flowlang-formal.md#preservation) and [progress](flowlang-formal.md#progress) | Every state a run reaches is well typed, and a run that has not ended can always go on |
| [Termination](flowlang-formal.md#termination) and [resources](flowlang-formal.md#resources) | A run ends after a number of steps that is known before it starts, within its reserves |
| [Replay](flowlang-formal.md#replay) and [schedules](flowlang-formal.md#schedules) | The history determines the run, and the order of independent work does not change what it gives, with the exceptions named there |
| [Effects](flowlang-formal.md#effects) and [authority](flowlang-formal.md#authority) | No mutating operation happens twice, and nothing leaves the run without a grant |
| [Goals](flowlang-formal.md#from-values-to-symbols), [merging](flowlang-formal.md#merging) and [certificates](flowlang-formal.md#certificates) | What the kernel accepts is true of every run. Z3 is not trusted for this. |
| [Admission](flowlang-formal.md#soundness-of-admission) | An admitted program has all of these properties |

Some things that one would like to be true are not. [Statements that are false](flowlang-formal.md#statements-that-are-false) lists them.

### Evidence

A successful check produces a record.

| Field | Content |
| --- | --- |
| Identities | Digests of the canonical source and the contract, and the checker identity |
| Goals | For each goal in order: its condition, its place in the source, the digest of its script, the answer, the `rlimit` count spent and the [certificate](#certificates) |
| Budgets | The proved worst case of every resource |
| Plan | The digest of the checked program in the form that the runtime executes |

Evidence records a check. It is not permission to skip one.

### When the check runs

The complete check, phases 0–6, runs at each of these points.

1. When a deployment is created.
2. Before every start of a run.
3. Before every resume and every redrive.

At points 2 and 3 the checker generates every goal again, compares the scripts' digests with the evidence, runs Z3 again, compares the answers and has the kernel check every certificate again. Any difference is `E_EVIDENCE`, and nothing runs. An implementation may keep the result of a check in memory for the life of the process that made it, if the source, the contract and the checker are the very bytes that process checked and nothing outside it can write to them. It must not accept a stored result from a disk, a network or another process.

### Diagnostics

A refusal produces findings on the standard output. Each is one JSON object on one line, in ASCII, of at most 1,024 bytes, with these keys in this order.

```json
{"edition":"2.0","code":"E_DIV_ZERO","at":"main.calculate","line":9,"column":20,"field":"end","rule":"divisor","need":"in.divisor!=0","fix":"add_guard"}
```

| Key | Content |
| --- | --- |
| `code` | A code of [Appendix C](#appendix-c-diagnostic-codes) |
| `at` | The graph and the state |
| `line`, `column` | The place in the file as written, in bytes, counted from one |
| `field`, `rule` | The field and the rule it breaks |
| `need` | The fact that must hold there, as a Flow expression or type. For a coverage error, one [missing pattern](#coverage), or the missing codes. |
| `fix` | The kind of edit that can supply it, from the table below |

An unknown part is `"-"`. The first failing phase decides. Its findings are listed by position and then by code, and at most 64 of them. A counterexample, if the host has allowed a channel for it, is a value of the graph's input type.

| `fix` | The author may |
| --- | --- |
| `correct` | Correct the text, name or reference |
| `format` | Run `flow fmt` |
| `rename` | Choose a name that obeys the rule |
| `split` | Divide a line, an expression or a graph |
| `add_guard` | Test the condition before this point, with a `case` or a guard |
| `add_bound` | Write or tighten a type |
| `add_clause` | Say what happens in the case that `need` names |
| `add_assertion` | State more about the graph, with substance |
| `restore` | Put back what was removed |
| `remove` | Delete the unused part |
| `reduce` | Do less work, or reserve less |
| `fit_contract` | Change the program to fit the contract. The contract is not the author's to change. |
| `ask_host` | Nothing. Stop and report. |

A diagnostic never contains input data, a secret or a text literal of the source, except a literal of a type in a missing pattern. It never offers to widen a limit, to weaken an assertion or to remove an obligation, and a checker never edits a program.

## The compiler

`flow` is the command that compiles Flow. An engine executes only what `flow build` has written, and there is no second path. A tool, an editor or a model that wants to run a program must satisfy the compiler first.

| Command | Does |
| --- | --- |
| `flow fmt FILE` | Writes the [canonical form](#canonical-form) of a loose text to the standard output |
| `flow check FILE --contract CONTRACT` | Applies phases 0–6 of [admission](#admission) and writes findings. Produces nothing that can run. |
| `flow build FILE --contract CONTRACT --out ARTIFACT` | Applies the same phases. On success it writes the artifact. |
| `flow verify ARTIFACT --contract CONTRACT` | Makes the check again from the source inside the artifact, as an engine does before a run |
| `flow show FILE --contract CONTRACT` | Prints the [derived facts](#derived-facts) of a program that passes, state by state, in the order of the source |
| `flow explain CODE` | Prints the rule behind a code and a program that breaks it |

| Exit code | Meaning |
| ---: | --- |
| 0 | Accepted. For `fmt`, `show` and `explain`, done. |
| 1 | Refused. Findings are on the standard output. |
| 2 | The command line is wrong |
| 3 | A file or the contract is missing, unreadable or not valid |
| 4 | No verdict. The solver, the kernel or the machine failed. |

1. An **artifact** holds the canonical source, the modules it uses, the digests of the contract and the checker identity, the plan, the derived facts and the [evidence](#evidence). It is written whole or not at all. Any exit code but 0 leaves no artifact.
2. The commands take the arguments in the table and no others. No option, environment variable or configuration file skips a phase, accepts an unproved goal or changes a severity. Exit code 4 is not a pass.
3. The contract is an argument because the host chooses it. An engine uses its own copy, so a program built against another contract is refused with `E_EVIDENCE`.
4. A program can be checked and built before anyone approves it. It runs only after the host has put its exact bytes in the contract, as [The host contract](#the-host-contract) requires.
5. A result depends only on the bytes of the source, the contract and the checker. The same input gives the same output, byte for byte.

[Appendix K](#appendix-k-instructions-for-an-agent) is the loop that an automated author follows.

## Strictness

This chapter collects what stops an author from getting a program past the rules without obeying them. The author is assumed to be capable, fast and indifferent to intent, as a language model may be.

1. **The grammar is closed.** Every byte of a program is matched by a production. An unknown word, label, option or function is an error. There is no extension point, plug-in or pragma, and no import except of bytes that the host has accepted by digest.
2. **There are no suppressions.** No annotation, comment, flag, option or environment variable turns off a check, lowers its severity or marks something as trusted. An `allow`, `ignore`, `assume`, `unsafe`, `any`, `panic` or `todo` does not exist in the language.
3. **There are no warnings.** A program is admitted or refused. Style, size, names and dead weight are rules like any other.
4. **A claim is an obligation.** `e&#T`, declared types, `fails`, `needs` and assertions are things the checker must prove or match exactly. Nothing the author writes becomes a premise without a proof or, for `expect`, a test at run time.
5. **Nothing happens by default.** What is not written is not there, and what must exist cannot be left out. What the compiler derives is [shown](#derived-facts), is recorded in the artifact and can never add authority, attempts or time. An absent grant, an absent limit or an absent answer is a refusal. Data defaults can only choose a value the host allows.
6. **Narrowing only.** A source type is met with the host's type. No syntax joins a source type to a host type, so no program can widen its input, its result or a service's contract.
7. **The author supplies one file.** The contract, grants, limits, credentials, modules, checker identity and evidence come from the host. A program cannot name, include or influence them, apart from the digest of a module that the host already accepts. Evidence that comes with a program is ignored.
8. **Exact bytes.** Approval is for the canonical source bytes. Any change, however small, needs approval and a check again.
9. **Checked again, every time.** The check runs before every start, resume and redrive. A stored verdict is never enough.
10. **Nothing runs without passing.** There is no mode, environment or entry point that executes a program that has not been admitted under its contract. That includes test runs, previews and dry runs.
11. **Doubt refuses.** An unknown answer, a limit, a missing file or a mismatch is a refusal. There is no fallback to a weaker check.
12. **No catch-all.** A wildcard over a closed type, an "every error" code and an `else` do not exist. Every constructor, every code, every range of an integer and every combination of subjects is named by some clause or refused as missing. What a new alternative means is decided by a person or a model that was made to look, and not by an old default.
13. **No dead cases.** A clause that can never be taken is an error, by [coverage](#coverage) where types decide it and by [liveness](#the-logic) where facts do. Since liveness is asked about ranges, a dead guard can escape it.
14. **No lost data.** A dictionary key cannot silently replace another, a comprehension cannot silently skip an item that does not match, a `map` loses no item unless the program says how many, and a source longer than `max` is an error and not a shorter source.
15. **Effects are visible.** Everything that leaves the run is a state of its own, with its capabilities, its time limit and its errors written out. An expression cannot perform an effect.
16. **Silence is detected.** Every slot, type, constant, function, import and bound name must be read, so a forgotten value is an error. An input field that no state reads is not an error. `flow show` lists what is read.
17. **Diagnostics do not teach evasion.** A finding gives the missing fact and the kind of edit that can supply it. It never offers a way to remove the rule.
18. **Contracts are out of reach.** Conditions, approved assertions and the whole input come from the [host contract](#conditions-on-the-program). Weakening what is proved is refused like failing to prove it.
19. **Two checkers.** A proof counts when Z3 finds it and the [kernel](#certificates) confirms it.

### What the guarantee covers

If a program is admitted and the runtime, the adapters and the host meet their obligations, then for every input of the effective type:

- every expression yields a value of its type, with no overflow, division by zero, bad index or missing case
- every run ends in a final status, does no step of its work at or after its deadline, and stays within its proved budget
- every operation the run performs is one that the contract grants at that state
- no operation that mutates is sent again without deduplication or an answer that it had no effect. A `parallel`, `map`, `reduce` or `loop` that the contract lets repeat performs new operations.
- every ordinary error that no retry absorbs takes the one clause that names it.

[Soundness of admission](flowlang-formal.md#soundness-of-admission) states this exactly and proves it from the [assumptions](flowlang-formal.md#trust-assumptions). That proof is on paper.

### What the guarantee does not cover

- **Intent.** The checker proves that a program is safe under its contract. It does not prove that the program does what someone wanted. A program that returns `"declined"` for every request can be admitted. A stronger contract narrows this gap. Review closes more of it.
- **Weak assertions.** The density rules count claims and refuse empty and repeated ones. They cannot tell a useful claim from one that restates a type. Root conditions, kept assertions and review do that.
- **Refusal by failure.** A program may send any input to a `fail` route, with a code that the contract lists. `E_NARROW` covers types and `requires` only. A host that wants an answer for some input must say so in a root `ensures`, and limit the codes.
- **Empty handling.** The compiler makes a program name every error. It cannot make the route it chose a wise one. `-> end Done` after `Timeout` compiles. Review reads the error clauses for that reason, and each is a line of its own.
- **A weak contract.** If the host grants too much or declares a type that is too wide, the checker enforces the host's mistake.
- **The world outside.** A service can break its contract, a person can answer wrongly and a credential can be stolen. Responses are checked against their types and not against the truth.
- **The trusted base.** The guarantee rests on the part of the checker that generates goals, on the kernel, on the runtime, on the adapters and on the machines they run on. An error in one of them can break it. An error in Z3 alone cannot, for the goals that have certificates. Re-checking detects changed files and does not detect an error in the checker itself.
- **Success.** A proof of termination does not promise a good result or a fast one. A run may end in `Timeout`.
- **Physical side channels.** Timing, power and shared hardware are outside this specification.

## Conformance

### Checkers

A conforming checker:

1. admits a program only if it satisfies every rule of this specification under the given contract
2. refuses every other program with the code that this specification assigns, apart from the freedom in [What an implementation chooses](#what-an-implementation-chooses)
3. generates the goals of [Verification](#verification-conditions), sends them to the Z3 build in its identity under the rules of [Determinism](#determinism), and accepts only the stated answers
4. has no option that accepts a program it would otherwise refuse
5. names the edition it implements and refuses every other
6. offers the commands, findings and exit codes of [The compiler](#the-compiler).

A tool that checks some phases and not others must say so, and must not call its result admission.

### Runtimes

A conforming runtime:

1. executes only admitted programs and runs the check at the [required points](#when-the-check-runs)
2. follows [Execution](#execution), [Effects](#effects), [Errors](#errors) and [Durability](#durability) exactly, for every program alike
3. validates all external data against its declared type before the program can see it
4. enforces every limit while running, even though the checker has proved it
5. preserves the order of `map` results and the facts in [Maps of any size](#maps-of-any-size)
6. dispatches no effect before its intent is recorded, and keeps the rule for [late writes](#late-writes)
7. meets the [engine requirements](#engine-requirements) and passes [simulation](#simulation).

### Hosts

A conforming host keeps the contract where the author cannot write it and has a person [approve](#conditions-on-the-program) it, authenticates people, workers and event sources, and protects stored histories from change.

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

The first bytes of a file decide what it is, permanently. This edition reinterprets none of the older notations. Their bytes, meaning and identity do not change, and no tool may turn one into another on its own, because that makes a different program.

| First line begins | Notation | Defined in |
| --- | --- | --- |
| `vl 2.0 ` | Flow, this edition | This document |
| `wf v=1 name=` | Flow, edition 1.5, spelled out | [Legacy forms](velvet-1/legacy-forms.md#flow-edition-15) |
| `flow name(` | Dense Flow of edition 1.5, or a plan | [Legacy forms](velvet-1/legacy-forms.md#part-l--legacy-dense-flow) |
| `wf name=` | Compact programs | [Legacy forms](velvet-1/legacy-forms.md#part-a--compact-programs) |

A later edition will begin with `vl ` and another number. A tool must refuse an edition that it does not implement. Drafts of this document used the header `wf v=1 edition=1.6`. No tool ever accepted it, and it is `E_PROFILE`.

[Appendix J](#appendix-j-moving-to-flow) shows how to move a program to this edition. The result is a new program and needs a new approval.

## Appendix A: Step Functions parity

These tables list every state, field, error name, context field and intrinsic function of the [Amazon States Language](https://states-language.net/spec.html) and of [AWS Step Functions](https://docs.aws.amazon.com/step-functions/latest/dg/concepts-amazon-states-language.html), and the Flow construct that does the same work. **Excluded** marks what Flow leaves out on purpose, with the reason.

### States in ASL

| ASL state | Flow |
| --- | --- |
| Pass | `-> next(slot:value)` |
| Task | [`task`](#task), [`http`](#http), [`call`](#call) |
| Choice | [`case`](#case), or the clauses of any operation |
| Wait | [`wait`](#wait) |
| Succeed | `-> end value` |
| Fail | `-> fail Code "cause"` |
| Parallel | [`parallel`](#parallel) |
| Map, inline | [`map lanes`](#map) |
| Map, distributed | [`map runs`](#map) |

[`reduce`](#reduce), [`loop`](#loop), [`ask`](#ask), [`event`](#event) and [`observe`](#observe) have no ASL state of their own.

### State machine fields

| ASL field | Flow |
| --- | --- |
| `Comment` | A [comment](#comments) |
| `StartAt` | The first graph, and the first state of each graph |
| `States` | The states of a [graph](#graphs) |
| `Version` | `vl 2.0` |
| `TimeoutSeconds` | `within` in the header |
| `QueryLanguage` | Excluded. There is one expression language. |

### Fields common to several states

| ASL field | Flow |
| --- | --- |
| `Type` | The word after the state's name |
| `Next` | The name on a [route](#routes) |
| `End` | `end` on a route |
| `InputPath`, `Parameters`, `Arguments` | The arguments of the operation, written as an expression over `in` and the slots |
| `ResultSelector`, `ResultPath`, `OutputPath`, `Output` | Expressions over `res` in a route |
| `Result` | A literal in a route |
| `Assign` | The slots of a route |
| `Retry`, `Catch` | [Retriers](#retry) and [outcomes](#outcomes) |

### Retry and Catch fields

| ASL field | Flow |
| --- | --- |
| `ErrorEquals` | The codes after `retry` or at the start of a clause |
| `IntervalSeconds` | `wait` |
| `MaxAttempts` | `max`. For 0, leave the retrier out. |
| `BackoffRate` | `factor`, to two decimals |
| `MaxDelaySeconds` | `cap` |
| `JitterStrategy` `FULL`, `NONE` | `jitter:full`, `jitter:none` |
| `Next` in a catcher | The route of the clause, to any state |
| `Assign`, `Output`, `ResultPath` in a catcher | The slots of that route, reading `err` |

### Task fields

| ASL field or pattern | Flow |
| --- | --- |
| `Resource` | The alias, bound by the contract |
| `Credentials` | The credential in the grant |
| `TimeoutSeconds`, `TimeoutSecondsPath` | `within`, as a duration or a [computed limit](#common-parts) |
| `HeartbeatSeconds`, `HeartbeatSecondsPath` | `beat`, likewise |
| Request response | `task req` |
| Run a job, `.sync` and `.sync:2` | `task sync` |
| Wait for a callback, `.waitForTaskToken` | `task token` |
| Activities, `GetActivityTask`, `SendTaskSuccess`, `SendTaskFailure`, `SendTaskHeartbeat` | `task worker`, and the ticket rules of [`task`](#task) |
| `startExecution` | `call start` |
| `startExecution.sync`, `startExecution.sync:2` | `call sync` |
| HTTP task: `ApiEndpoint` | The target alias and the path |
| HTTP task: `Method`, `Headers`, `QueryParameters`, `RequestBody` | The method, `headers`, `query`, `body` |
| HTTP task: `Authentication`, `InvocationConfig`, `ConnectionArn` | The credential in the grant |
| HTTP task: `Transform`, `RequestBodyEncoding`, `RequestEncodingOptions`, `ArrayFormat` | The body encoding in the contract for the target |

### Choice fields and operators

| ASL | Flow |
| --- | --- |
| `Choices` | The clauses of a `case` |
| `Default` | Excluded. Name the remaining cases. Over text, `_` is the last clause. |
| `Condition`, `Variable` | The subjects |
| `And`, `Or`, `Not` | Several subjects, `\|` between patterns, and `&&`, `\|\|`, `!` inside an expression |
| `StringEquals`, `StringEqualsPath`, `NumericEquals`, `NumericEqualsPath`, `BooleanEquals`, `BooleanEqualsPath`, `TimestampEquals`, `TimestampEqualsPath` | `==` |
| `StringLessThan`, `StringLessThanPath`, `NumericLessThan`, `NumericLessThanPath`, `TimestampLessThan`, `TimestampLessThanPath` | `<` |
| `StringGreaterThan`, `StringGreaterThanPath`, `NumericGreaterThan`, `NumericGreaterThanPath`, `TimestampGreaterThan`, `TimestampGreaterThanPath` | `>` |
| `StringLessThanEquals`, `StringLessThanEqualsPath`, `NumericLessThanEquals`, `NumericLessThanEqualsPath`, `TimestampLessThanEquals`, `TimestampLessThanEqualsPath` | `<=` |
| `StringGreaterThanEquals`, `StringGreaterThanEqualsPath`, `NumericGreaterThanEquals`, `NumericGreaterThanEqualsPath`, `TimestampGreaterThanEquals`, `TimestampGreaterThanEqualsPath` | `>=` |
| `StringMatches` | [`glob`](#text), `matches`, or a text pattern such as `"app/\(rest)"` |
| `IsPresent` | `Some(_)` and `None` over an optional field |
| `IsNull` | The pattern `null` |
| `IsNumeric`, `IsString`, `IsBoolean` | The patterns `x&int`, `x&float`, `x&string`, `x&bool`, over a join of kinds |
| `IsTimestamp` | `parse_instant(s)!=None` |

### Wait fields

| ASL field | Flow |
| --- | --- |
| `Seconds`, `SecondsPath` | `wait for:` |
| `Timestamp`, `TimestampPath` | `wait until:` |
| `Error`, `ErrorPath` of Fail | The code after `fail`. It is written and not computed, so that the errors of a graph are known. To pass an error on, `raise`. |
| `Cause`, `CausePath` of Fail | The expression after the code |

### Parallel and Map fields

| ASL field | Flow |
| --- | --- |
| `Branches` | The branch lines |
| `Items`, `ItemsPath` | `from`. For an object, a comprehension over its entries. |
| `ItemReader`, its `Resource`, `Arguments` and `Parameters` | `read` |
| `ReaderConfig`, `InputType` `JSON`, `JSONL`, `CSV`, `PARQUET` | `rows object json(…)`, `jsonl(…)`, `csv(…)`, `parquet(…)` |
| `InputType` `MANIFEST` with `ManifestType` `ATHENA_DATA`, `S3_INVENTORY` | `rows athena`, `rows inventory` |
| `Transformation` `LOAD_AND_FLATTEN`, `NONE` | `rows listing`, or no `rows` line for the listing itself |
| `CSVHeaderLocation` `FIRST_ROW`, `GIVEN`, and `CSVHeaders` | `header:first`, `header:["a","b"]` |
| `CSVDelimiter` `COMMA`, `PIPE`, `SEMICOLON`, `SPACE`, `TAB` | `delimiter:` |
| `ItemsPointer` | `at:` of `json` |
| `MaxItems`, `MaxItemsPath` | `max`, which is a promise and refuses a longer source. To take only the first items, use `slice`, or a reader argument. |
| `ItemSelector`, and `Parameters` of a Map | The input on the `each` line |
| `ItemBatcher`, `MaxItemsPerBatch`, `MaxItemsPerBatchPath` | `batch` |
| `MaxInputBytesPerBatch`, `MaxInputBytesPerBatchPath` | `bytes` on the `batch` line |
| `BatchInput` | The other fields of the input on the `each` line |
| `ItemProcessor`, `Iterator` | The graph on the `each` line |
| `ProcessorConfig`, `Mode` `INLINE`, `DISTRIBUTED` | `map lanes`, `map runs` |
| `ExecutionType` `STANDARD`, `EXPRESS` | `map runs`, `map lanes`. See [Exclusions](#exclusions). |
| `MaxConcurrency`, `MaxConcurrencyPath` | `at_once`. There is no value for "unlimited". |
| `ToleratedFailureCount`, `ToleratedFailureCountPath` | `lost` |
| `ToleratedFailurePercentage`, `ToleratedFailurePercentagePath` | `lost_percent` |
| `ResultWriter`, its `Resource`, `Arguments` and `Parameters` | `write` |
| `WriterConfig`, `Transformation` `NONE`, `COMPACT`, `FLATTEN`, with `OutputType` `JSON`, `JSONL` | `json:full`, `jsonl:compact`, `jsonl:flat` and so on |
| `Label` | The names of the graph and the state |

### Error names in ASL

| ASL error | Flow |
| --- | --- |
| `States.ALL` | Excluded. The errors are known, so a clause or an [error set](#error-sets) names them. |
| `States.Timeout` | `Timeout` for a state. `RunTimeout` for the run, which cannot be handled. |
| `States.HeartbeatTimeout` | `HeartbeatTimeout` |
| `States.TaskFailed` | `TaskFailed`, which matches only itself |
| `States.Permissions` | `E_GRANT` before the run, `Revoked` during it. A refusal by the service is a code that the contract declares. |
| `States.BranchFailed` | The branch's own code |
| `States.ExceedToleratedFailureThreshold` | `TooManyLost` |
| `States.ItemReaderFailed` | `ReadFailed` |
| `States.ResultWriterFailed` | `WriteFailed` |
| `States.DataLimitExceeded` | `DataLimit` |
| `States.Http.Socket` | `Socket` |
| `States.Http.StatusCode.NNN` | The status, such as `503` or `500..599` |
| `States.NoChoiceMatched` | Cannot occur. A `case` is exhaustive. |
| `States.QueryEvaluationError`, `States.ParameterPathFailure`, `States.ResultPathMatchFailure`, `States.IntrinsicFailure` | Cannot occur. The checker proves every expression total. |
| `States.Runtime` | Cannot occur in an admitted program. A damaged record is `Diverged`. |
| Names that a service or `Fail` defines | Codes that the contract declares, or that a graph lists in `fails` |

### Context object and reserved variables

| ASL | Flow |
| --- | --- |
| `$states.input` | `in` and the slots |
| `$states.result` | `res` |
| `$states.errorOutput`, with `Error` and `Cause` | `err.code` and `err.cause` |
| `Execution.Id`, `Execution.Name` | `ctx.run.id` |
| `Execution.Input` | `in` of the root graph, passed on as an argument where it is needed |
| `Execution.StartTime`, `State.EnteredTime`, `Execution.RedriveTime` | `observe time` at the point that needs it |
| `Execution.RoleArn` | Excluded. Authority is not data. |
| `Execution.RedriveCount` | `ctx.run.redrives` |
| `State.Name`, `State.RetryCount` | `ctx.step.name`, `ctx.step.retry_count` |
| `StateMachine.Id`, `StateMachine.Name` | `ctx.flow.deployment`, `ctx.flow.name` |
| `Task.Token` | The adapter of a `task token` receives it. The program cannot read it, so it cannot leak it. |
| `Map.Item.Index`, `Map.Item.Value`, `Map.Item.Key` | `index`, `item`, and a field of `item` from a comprehension |
| `Map.Item.Source` | A field of the item type that the reader's contract declares |
| Variables | Slots |

### Intrinsic functions

| ASL intrinsic | Flow |
| --- | --- |
| `States.Format` | `"…\(e)…"` |
| `States.StringToJson` | `parse_json`, into a declared type |
| `States.JsonToString` | `to_json` |
| `States.Array` | A list expression |
| `States.ArrayPartition` | `partition` |
| `States.ArrayContains` | `contains` |
| `States.ArrayRange` | `range`. Its end is not included, so add one step. |
| `States.ArrayGetItem` | `get`, a list pattern, or `xs[i]` with a proof |
| `States.ArrayLength` | `len` |
| `States.ArrayUnique` | `unique` |
| `States.Base64Encode`, `States.Base64Decode` | `utf8(s)\|>encode64()`, `decode64` and then `text` |
| `States.Hash` | `hash` |
| `States.JsonMerge` | `{..a,b:1}` for records, `merge` for dictionaries. Like the intrinsic, both are shallow. |
| `States.MathRandom` | `observe random` and `%`, or `mix` from a seed |
| `States.MathAdd` | `+` |
| `States.StringSplit` | `split` |
| `States.UUID` | `observe uuid` |

### Service features

| Step Functions feature | Flow |
| --- | --- |
| Execution name as idempotency key | The run's name. See [Runs](#runs). |
| Waiting for up to a year without a worker | [Waiting](#waiting) |
| Execution history and replay after failure | [Durability](#durability) |
| Redrive | [Redrive](#redrive) |
| Stop an execution | [Cancellation](#cancellation) |
| Nested executions | [`call`](#call) |
| Versions and aliases | [Deployments](#program-identity) |
| Schedules and event rules that start executions | [Triggers](#triggers) |
| Direct service integrations | Actions that the contract declares. This specification names no service. |
| `ValidateStateMachineDefinition` | [Admission](#admission) |
| Variables and JSONata | Slots and [Flow expressions](#expressions) |
| Standard and Express workflows | One [runtime](#execution) |

### Exclusions

| Left out | Reason | Use instead |
| --- | --- | --- |
| A `Next` that goes back to an earlier state | Nothing bounds the number of rounds | `loop`, `map`, `reduce` or a retry |
| The at-least-once rule of Express workflows | A mutation could happen twice without a record | Nothing. The one runtime groups its [writes](#late-writes) and keeps the effect rules. |
| Unlimited concurrency | It has no budget | `at_once` with a number |
| Running without a timeout | It has no end | `within` is required everywhere |
| `Default` and `States.ALL` | A new case would be handled by an old guess | Clauses that name every case |
| JSONPath, `QueryLanguage` and dynamic paths | A second language, without static types | Flow expressions |
| Dynamic `Resource` | The called service would not be known before the run | One state for each service, behind a `case` |
| A computed `Error` in `Fail` | The errors of a graph would not be known | One `fail` for each code |
| Catching a run's own timeout, or a fault of the engine | The state after the fault is not known | A shorter `within` on the state |
| More than 1,000,000 items in one `map` | The limit of this edition. AWS accepts more from an object store. | A `map` over objects whose units each `map` over rows |
| `TestState` and mocked integrations | A tool and not a language feature. Nothing executes without [admission](#strictness). | [Simulation](#simulation) |

## Appendix B: JSONata parity

These tables list every function of [JSONata](https://docs.jsonata.org/overview.html) and every function that Step Functions adds to it.

### JSONata functions

| JSONata | Flow |
| --- | --- |
| `$string(x)` | `"\(x)"`, `float_text` or `to_json`. Indented output is excluded, because it has no meaning for a program. |
| `$length` | `text_len` |
| `$substring(s,start,length)` | `substring(s,from:a,to:a+n)`. For a start counted from the end, subtract from `text_len(s)`. |
| `$substringBefore`, `$substringAfter` | `before`, `after`, which say `None` if the text is not there |
| `$uppercase`, `$lowercase` | `upper`, `lower` |
| `$trim` | `squeeze(s)\|>trim()` |
| `$pad` | `pad_right`, and `pad_left` for a negative width |
| `$contains` | `includes`. For a pattern, `find_all(s,P,count:1)!=[]`. |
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
| `$random` | `observe random`. For a seed, `mix`. |
| `$formatNumber` | `fixed`, `"\(i)"`, `pad_left`. Picture strings are excluded. |
| `$formatBase` | `radix` |
| `$formatInteger`, `$parseInteger` | `"\(i)"` and `parse_int`. Words, Roman numerals and picture strings are excluded, because they depend on a locale. |
| `$sum`, `$max`, `$min`, `$average` | `sum`, `max_of`, `min_of`, `average` |
| `$boolean` | Excluded. There is no truthiness. Write the comparison. |
| `$not` | `!` |
| `$exists` | `Some(_)` and `None` |
| `$count` | `len` |
| `$append` | `[..xs,..ys]` |
| `$sort` | `sort`, `sort_by`, `sort_desc_by` |
| `$reverse` | `reverse` |
| `$shuffle` | The last line of [Transformations](#transformations), with a recorded seed |
| `$distinct` | `unique`, `distinct_by` |
| `$zip` | `zip`. For more lists, zip again. |
| `$keys`, `$lookup` | `[for k,_ in d -> k]`, `get`. For a record, apply `to_dict` first. |
| `$spread` | `[for k,x in d -> {key:k,value:x}]` |
| `$merge` | `merge`, or `fold` over a list of dictionaries |
| `$sift` | `{for k,x in d if p -> (k):x}` |
| `$each` | `[for k,x in d -> e]` |
| `$error` | `fail` |
| `$assert` | [`assert`](#assertions) for a proof, `expect` for a result, or a `case` with a clause that fails |
| `$type` | A `case` over the kinds |
| `$now`, `$millis` | `observe time`. Times are whole seconds. |
| `$fromMillis` | `from_epoch`, `instant_text`, `date_parts`. Picture strings are excluded. Build other formats with a template and `pad_left`. |
| `$toMillis` | `parse_instant`, `epoch_seconds`, `from_parts` |
| `$map`, `$filter`, `$reduce` | A comprehension, `fold`. For the index, `for i,x in xs`. |
| `$single` | `case [for x in xs if p -> x] {[only] -> Some(only);[]\|[_,_,..] -> None}` |
| `$partition`, `$range`, `$hash`, `$uuid` | `partition`, `range` with an end that is not included, `hash`, `observe uuid` |

### JSONata operators

| JSONata | Flow |
| --- | --- |
| `a.b` | `a.b` |
| `xs.b` over a list | `[for x in xs -> x.b]` |
| `xs[p]`, `xs[0]`, `xs[-1]` | `[for x in xs if p -> x]`, `get(xs,0)`, `last(xs)` |
| `xs^(k)`, `xs^(>k)` | `sort_by(xs,x -> k)`, `sort_desc_by(xs,x -> k)` |
| `xs{k: v}` | `group_by(xs,x -> k)` |
| `*` | `[for _,x in d -> x]`. On a record, name the fields. |
| `**`, `%` | Excluded. The type gives the path, and a name binds the parent. |
| `#$i`, `@$x` | The names that `for` binds |
| `[1..5]` | `range(from:1,to:6,step:1)` |
| `&` | `"\(a)\(b)"` |
| `+ - * / %` | The same. `/` is for floats. Integers use `div_exact`, `div_floor` or `div_ceil`. |
| `= != < <= > >=` | `== != < <= > >=` |
| `and`, `or` | `&&`, `\|\|` |
| `x in xs` | `contains(xs,x)` |
| `p ? a : b`, `a ?: b`, `a ?? b` | `case p {true -> a;false -> b}`, `or_default` |
| `$x := e; ...` | `let x=e;...`, or a slot |
| `~> \| path \| update \|` | `[for x in xs -> {..x,a:e}]` |
| `~>` | `\|>` |
| `function($x){...}` | [`fn`](#functions). Function values, partial application and recursion are excluded, because they could hide an unbounded computation. |
| `/regex/` | A [pattern](#text-patterns) in a text literal |
| A missing value that disappears, and a list of one that becomes its item | Excluded. They change a result's type without notice. |

## Appendix C: Diagnostic codes

Every code is an error, reported in the phase shown, in whatever order an implementation computes. The last column is the `fix` that a [finding](#diagnostics) gives.

| Code | Phase | Meaning | Fix |
| --- | ---: | --- | --- |
| `E_PROFILE` | 0 | The edition or the checker identity is not accepted | `correct` |
| `E_SIZE` | 0, 1 | A source limit is exceeded | `split` |
| `E_UTF8` | 0 | The bytes are not valid UTF-8 | `correct` |
| `E_DEBT` | 0 | A comment marks unfinished work | `remove` |
| `E_SYNTAX` | 1 | The text does not match the grammar | `correct` |
| `E_IMPORT` | 1 | A module is not one that the contract supplies, or its name or digest differs | `fit_contract` |
| `E_DUPLICATE` | 1 | A name, field, constructor or entry appears twice | `correct` |
| `E_NAME` | 1 | A declared name is too short | `rename` |
| `E_SPLIT` | 1 | A condition or an assertion makes more than one claim | `split` |
| `E_TARGET` | 2 | A route or a use of a graph that does not exist | `correct` |
| `E_CYCLE` | 2 | A cycle of states, graphs, error sets or called workflows, or among types, constants and functions together | `correct` |
| `E_OWNER` | 2 | A graph has more than one user | `correct` |
| `E_ORPHAN` | 2 | A state or graph cannot be reached | `remove` |
| `E_DENSITY` | 2 | A graph or function has too few assertions | `add_assertion` |
| `E_FORMAT` | 2 | The text is not in canonical form | `format` |
| `E_UNKNOWN` | 3 | An unknown type, constructor, name, field or function | `correct` |
| `E_SCOPE` | 3 | A name is read where it is not in scope | `correct` |
| `E_SHADOW` | 3 | A bound name repeats a live one | `rename` |
| `E_LABEL` | 3 | An argument lacks its label, or has one where there is none | `correct` |
| `E_TYPE` | 3 | A value, pattern or type of the wrong kind, or an open type where a closed one is needed | `correct` |
| `E_BOTTOM` | 3 | A type has no values | `add_bound` |
| `E_UNBOUNDED` | 3 | A declared type has no written limit | `add_bound` |
| `E_UNIT` | 3 | A numeric name has no unit | `rename` |
| `E_UNUSED` | 3 | Something declared, written or bound is never read | `remove` |
| `E_WIDEN` | 3 | The source asks for more than the host's type allows | `fit_contract` |
| `E_PATTERN` | 3 | A text pattern is malformed, too large or matches the empty text where it must not | `correct` |
| `E_DEFAULT` | 3 | A default is missing or ambiguous after meet, or stands where none can act | `correct` |
| `E_KEYS` | 3 | The keys of a dictionary expression may repeat | `correct` |
| `E_CASE` | 3 | A `case`, the `Ok` clauses or a pattern that must be irrefutable leaves a value unmatched. `need` is the missing pattern. | `add_clause` |
| `E_WILDCARD` | 3 | A wildcard stands for constructors, values or ranges that no clause names. `need` is the first of them. | `add_clause` |
| `E_REDUNDANT` | 3 | Earlier clauses already match everything that this clause or alternative matches | `remove` |
| `E_SETS` | 3 | A slot is written twice on one path | `correct` |
| `E_JOIN` | 3 | Paths that meet carry different live slots or incompatible types | `correct` |
| `E_GRANT` | 4 | No single grant covers the operation, or a grant has no use | `fit_contract` |
| `E_TRIGGER` | 4 | The trigger is malformed, or the contract does not carry the same one | `fit_contract` |
| `E_SECRET` | 4 | A program uses a type that is not public | `fit_contract` |
| `E_HEADER` | 4 | A forbidden HTTP header | `correct` |
| `E_IDEM` | 4 | A mutation could be repeated without deduplication | `fit_contract` |
| `E_REPEAT` | 4 | A composite state repeats mutations without permission | `fit_contract` |
| `E_ERRORS` | 4 | A code that cannot occur there, a hard fault, a code named twice, or a retrier that can never match | `correct` |
| `E_UNHANDLED` | 4 | An error that the operation can end in has no clause. `need` lists the missing codes. | `add_clause` |
| `E_FAILS` | 4 | `fails` is not exactly the set of errors that the graph ends with | `correct` |
| `E_RATCHET` | 4 | An assertion that the contract keeps is missing | `restore` |
| `E_ASSERT` | 5 | An assertion may be false | `add_guard` |
| `E_VACUOUS` | 5 | An assertion cannot be false | `add_assertion` |
| `E_NARROW` | 5 | The program refuses an input that the host allows | `restore` |
| `E_OVERFLOW` | 5 | A number may not fit | `add_guard` |
| `E_DIV_ZERO` | 5 | A divisor may be zero | `add_guard` |
| `E_INDEX` | 5 | An index may be out of range | `add_guard` |
| `E_RANGE` | 5 | A value may be outside its type or an operand outside its range | `add_guard` |
| `E_DEAD` | 5 | A clause or a guard can never be taken, or a `requires` contradicts the input type. If [coverage](#coverage) demands the clause, narrow the subject with a claim. | `remove` |
| `E_LIMIT` | 5 | A value, list or window may exceed its bound | `add_bound` |
| `E_TIMEOUT` | 5 | A time limit may exceed its ceiling, or `beat` may not be shorter than `within` | `add_bound` |
| `E_WORK` | 5 | The worst case exceeds the budget | `reduce` |
| `E_UNPROVED` | 5 | The checker could not decide within its rules and limits | `add_bound` |
| `E_EVIDENCE` | 6 | The evidence does not match the program, the contract or the check | `ask_host` |
| `E_INPUT` | 7 | The input is not in its effective type, or a root `requires` excludes it | `fit_contract` |
| `E_REVOKED` | 7 | A grant is no longer in force | `ask_host` |
| `E_CAPACITY` | 7 | The runtime cannot reserve what the run needs | `ask_host` |
| `E_REDRIVE` | 7 | The run may not be redriven | `ask_host` |

## Appendix D: Worked programs

### A refund with approval

A shop asks for a refund. Small refunds go through. Larger ones wait up to a day for a support lead, and silence counts as a no. The payment service is called with retries and deduplication. Afterwards the ledger workflow is started and the customer is told, both at once.

```vl
vl 2.0 refund within:2d bytes:65536 on:event("shop.refund_requested")
#cents:int&>=0&<=1000000
#line:{cents:#cents,sku:string&len<=32}
#order_id:string&=~"[A-Z0-9]{1,40}"
#outcome:Declined|Refunded
#posting:{cents:#total,order:#order_id}
#refund:{lines:[...#line]&len>=1&len<=100,order:#order_id}
#total:int&>=0&<=100000000
Calling:DataLimit|Socket|TaskFailed|Timeout
// The root graph. Money moves in one state only.
graph main(#refund) -> #outcome fails:PaymentLost|Unexpected
  requires len(in.lines)>=1
  add -> route(due_cents:[for l in in.lines -> l.cents]|>sum()&#total)
  route: case due_cents
    ..5000 -> pay(approved:false)
    5001.. -> approve
  approve: ask support_lead({cents:due_cents,order:in.order}) needs:approve within:1d
    never due_cents<=5000
    expect res.order==in.order
    Ok({approved:true,..}) -> pay(approved:true)
    Ok({approved:false,..}) -> end Declined
    Timeout -> end Declined
    Unexpected -> raise
  pay: http POST payments("/refunds",body:{cents:due_cents,order:in.order}) needs:refund within:20s
    assert approved||due_cents<=5000
    retry 502..504|Socket|Timeout max:3 wait:2s factor:1.5 cap:10s jitter:full
    rate 429 max:3 wait:5s
    expect res.cents==due_cents
    Ok -> tell
    300..599|Calling|Unexpected -> lost(code:err.code)
  tell: parallel
    ledger: post({cents:due_cents,order:in.order})
    mail: notify(in.order)
    Ok -> end Refunded
    // The money has moved. A failed mail does not change that.
    Calling|ChildRefused -> end Refunded
  lost: task req page({code:,order:in.order}) needs:page within:10s
    Ok -> fail PaymentLost "The refund was not confirmed."
    Calling -> fail PaymentLost "The refund was not confirmed, and nobody was told."
graph post(#posting) -> unit fails:ChildRefused|DataLimit|Socket|Timeout
  requires in.cents<=100000000
  begin: call start ledger(in) needs:run within:10s
    never in.cents<0
    Ok -> end unit
    ChildRefused|DataLimit|Socket|Timeout -> raise
graph notify(#order_id) -> unit fails:Calling
  requires bytes_len(in)>=1
  send: task req send_mail({order:in}) needs:mail within:10s
    never bytes_len(in)>40
    Ok -> end unit
    Calling -> raise
```

What the checker proves and why it holds:

| Obligation | Reason |
| --- | --- |
| The sum in `add` does not overflow and is a `#total` | At most 100 lines of at most 1,000,000 cents |
| `route` covers every amount, and both clauses can be taken | The ranges meet at 5,000, and the sum may be 0 and may be 100,000,000 |
| A person is asked only above 5,000 | The clause `5001..`, which the `never` in `approve` repeats |
| Money moves only if it is approved or small | The `assert` in `pay`, which holds on each of the two ways in |
| The amount refunded is the amount asked for | Not provable. It is tested by the `expect` in `pay`, and a difference goes to `lost`. |
| `pay` receives `approved` on every path, and `tell` need not | The slot is live in `pay` and nowhere after it |
| `pay` may be retried | The contract guarantees deduplication for `payments` |
| `send` is not retried | The mail service does not deduplicate. A retrier here would be `E_IDEM`. |
| Every error goes somewhere | Each state names each of its codes, and the three graphs list what they let out |
| Every path ends | No cycles, and every wait has a deadline |

If the machine stops after the payment was sent and before its answer was recorded, the runtime asks the adapter about the operation's key. It does not send the payment again without an answer.

### A nightly import

Each night a schedule starts a run over a CSV export. Rows are checked in batches of 50, each batch in a run of its own. Up to one percent of the rows may be lost to failed batches. The totals for each region are then posted to a ledger one after another, because each posting needs the balance that the one before it returned.

```vl
vl 2.0 nightly within:4h bytes:67108864 on:cron("30 2 * * *")
#amount:int&>=-1000000&<=1000000
#balance:int&>=-1000000000000000&<=1000000000000000
#entry:{region:#region,sum_cents:#grand}
#grand:int&>=-5000000000000&<=5000000000000
#job:{day:string&=~"\\d{4}-\\d{2}-\\d{2}"}
#part:int&>=-50000000&<=50000000
#parts:[...#sums]&len<=100000
#posting:{balance_cents:#balance,entry:#entry}
#region:"apac"|"emea"|"us"
#report:{balance_cents:#balance,lost_count:int&>=0&<=100000}
#row:{amount_cents@"amount":#amount,region:#region}
#rows:[...#row]&len>=1&len<=50
#sums:{apac_cents:#part,emea_cents:#part,us_cents:#part}
Posting:DataLimit|Socket|TaskFailed|Timeout|Unexpected
regions:["apac","emea","us"]
fn grand_cents(parts:#parts,region:#region) -> #grand
  ensures out<=5000000000000
  end [for p in parts -> part_cents(p,region:)]|>sum()
fn part_cents(sums:#sums,region:#region) -> #part
  ensures out>=-50000000
  end case region {"apac" -> sums.apac_cents;"emea" -> sums.emea_cents;"us" -> sums.us_cents}
fn sum_of(rows:#rows,region:#region) -> #part
  ensures out<=50000000
  end [for r in rows if r.region==region -> r.amount_cents]|>sum()
fn tally_of(rows:#rows) -> #sums
  ensures out.apac_cents<=50000000
  end let [a,b,c]=[for g in regions -> sum_of(rows,region:g)];{apac_cents:a,emea_cents:b,us_cents:c}
graph main(#job) -> #report fails:BadExport|Posting|ReadFailed
  requires bytes_len(in.day)==10
  ensures out.lost_count<=100000
  import_rows: map runs max:100000 at_once:500 lost_percent:1
    read exports({key:"exports/\(in.day).csv"}) needs:read within:1m
    rows object csv(#row,header:first,delimiter:comma)
    batch 50 bytes:65536
    each tally(batch)
    Ok -> total(lost_count:errors(res)|>len(),parts:oks(res))
    DataLimit|ReadFailed -> raise
    TooManyLost -> fail BadExport "More than one percent of the rows failed."
  total -> post(entries:[for g in regions -> {region:g,sum_cents:grand_cents(parts,region:g)}])
    never len(parts)>100000
  post: reduce 0 max:3
    assert len(entries)==3
    from entries
    each book({balance_cents:carry,entry:item})
    Ok -> end {balance_cents:res,lost_count:}
    Posting -> raise
graph tally(#rows) -> #sums
  requires len(in)<=50
  ensures out.us_cents<=50000000
  add -> end tally_of(in)
    never len(in)>50
graph book(#posting) -> #balance fails:Posting
  requires in.entry.sum_cents<=5000000000000
  ensures out>=-1000000000000000
  write_entry: task req post_entry(in) needs:post within:30s
    never in.balance_cents<-1000000000000000
    retry Socket|Timeout max:5 wait:1s factor:2 cap:30s jitter:full
    expect res.balance_cents==in.balance_cents+in.entry.sum_cents
    Ok -> end res.balance_cents
    Posting -> raise
```

| Obligation | Reason |
| --- | --- |
| The object key is in the reader's path type | `in.day` matches `\d{4}-\d{2}-\d{2}`, so the key cannot contain `..` or an extra `/` |
| A regional sum in `tally` is a `#part` | At most 50 rows of at most 1,000,000 either way |
| `tally` cannot fail, so it has no `fails` | It only computes |
| The sum in `grand_cents` is a `#grand` | At most 100,000 units of at most 50,000,000, which is 5 × 10¹² |
| The collected results fit the header's `bytes` | At most 100,000 results of at most 330 logical bytes, a `#problem` being the largest |
| `entries` has three items | The comprehension has one `for` and no `if`, and `regions` has three items |
| The `case` in `part_cents` is complete | `#region` has three literals and there are three clauses |
| The ledger added what it was sent | Not provable. The `expect` in `write_entry` compares the new balance with the old one. |
| The import is bounded | At most 100,000 units, 500 at once, whatever the export holds |

An invalid row fails the read with `ReadFailed`, because it means the export is not what was agreed. A batch whose run fails adds its rows to the count that `lost_percent` is tested on. `lost_count` in the report is the number of such batches. A fourth region in the host's `#region` would stop the build at `part_cents`, with the missing pattern in the finding.

## Appendix E: Complete grammar

Every production of this specification, in one place. `SourceFile` is the start symbol for a file after [comment lines](#comments) are removed, and `pattern` for the content of a [text pattern](#text-patterns).

```ebnf
unicode_char = /* any Unicode scalar value except U+0000…U+001F and U+007F */ .
lower        = "a" … "z" .
upper        = "A" … "Z" .
digit        = "0" … "9" .
nonzero      = "1" … "9" .
nl           = "\n" .
i1           = "\n  " .
i2           = "\n    " .

name           = lower { lower | digit | "_" } .
constructor    = upper { upper | lower | digit } .
type_name      = "#" name [ "." name ] .
unsigned       = "0" | nonzero { digit } .
positive       = nonzero { digit } .
decimal        = unsigned "." digit { digit } .
duration       = positive ( "s" | "m" | "h" | "d" ) .
factor         = positive [ "." digit [ digit ] ] .
status         = ( "3" | "4" | "5" ) digit digit .
digest         = /* exactly 64 characters, each a digit or one of a … f */ .
text           = `"` { text_char | escape } `"` .
text_char      = /* any unicode_char except U+0022 and U+005C */ .
escape         = `\` ( `\` | `"` | "n" | "r" | "t" ) .
template       = `"` { text_char | escape | hole } `"` .
hole           = `\(` /* an Expr that contains no quotation mark */ `)` .

Signed        = "0" | [ "-" ] positive .
SignedDecimal = [ "-" ] decimal .

SourceFile  = Program | Module .
Program     = "vl" "2.0" name "within" ":" duration "bytes" ":" positive "on" ":" Trigger
              { nl Import } { nl Declaration } nl Graph { nl Graph } nl .
Declaration = TypeDecl | ErrorDecl | ConstDecl | Function .
Graph       = "graph" name "(" GraphType ")" "->" GraphType [ "fails" ":" Codes ]
              { i1 Requires } { i1 Ensures } i1 State { i1 State } .
GraphType   = TypeRef | Kind | SizedInt .
State       = name ( "->" Route { i2 Check } | ":" Operation ) .
Operation   = Case | Wait | Task | Http | Parallel | Map | Reduce | Loop | Call | Ask | Event
            | Observe .

Route = name [ "(" Field { "," Field } ")" ] | "end" Expr | "fail" constructor Expr | "raise" .
Field = name ":" [ Expr ] .

Function = "fn" name "(" Param { "," Param } ")" "->" GraphType
           { i1 Requires } { i1 Ensures } i1 "end" Expr .
Param    = name ":" GraphType .

Module = "vl" "2.0" "module" name { nl Import } nl Declaration { nl Declaration } nl .
Import = "import" name "sha256" ":" digest .

Requires = "requires" Expr .
Ensures  = "ensures" Expr .
Check    = ( "assert" | "never" ) Expr .
Expect   = "expect" Expr .

Trigger = "manual" | "webhook" | "cron" "(" text ")" | "event" "(" text ")" .

TypeDecl    = type_name [ "(" type_name { "," type_name } ")" ] ":" Type .
TypeRef     = type_name [ "(" Type { "," Type } ")" ] .
Type        = Alternative { "|" Alternative } .
Alternative = [ "*" ] Meet .
Meet        = TypeTerm { "&" TypeTerm } .
TypeTerm    = "_|_" | "_" | Kind | SizedInt | LiteralType | Bound | LengthBound | TextPattern
            | RecordType | ListType | DictType | TupleType | Variant | TypeRef
            | "(" Type ")" .
Kind        = "bool" | "int" | "float" | "string" | "bytes" | "instant" | "null" | "unit" .
SizedInt    = "int8" | "int16" | "int32" | "int64" | "uint8" | "uint16" | "uint32" | "rune" .
LiteralType = SignedDecimal | Signed | text | "true" | "false" .
Bound       = RelOp ( SignedDecimal | Signed | text | ConstRef ) .
LengthBound = "len" RelOp ( unsigned | ConstRef ) .
ConstRef    = name [ "." name ] .
TextPattern = ( "=~" | "!~" ) text .
RecordType  = "{" [ "..." | Member { "," Member } [ "," "..." ] ] "}" .
Member      = TypeRef "..." | FieldType .
FieldType   = name [ "?" | "!" ] [ "@" text ] ":" Type .
ListType    = "[" "..." Type "]" .
DictType    = "{" "[" Type "]" ":" Type "}" .
TupleType   = "#(" Type { "," Type } ")" .
Variant     = constructor [ "@" text ] [ "(" ( Type | FieldType { "," FieldType } ) ")" ] .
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

ConstDecl = name ":" Expr .

Expr        = Let | PipeExpr { "&" ClaimType } .
Let         = "let" Pattern "=" Expr ";" Expr .
ClaimType   = TypeRef | Kind | "(" Type ")" .
PipeExpr    = OrExpr { "|>" Invocation } .
OrExpr      = AndExpr { "||" AndExpr } .
AndExpr     = CompareExpr { "&&" CompareExpr } .
CompareExpr = SumExpr [ RelOp SumExpr ] .
SumExpr     = ProductExpr { ( "+" | "-" ) ProductExpr } .
ProductExpr = UnaryExpr { ( "*" | "/" | "%" ) UnaryExpr } .
UnaryExpr   = ( "!" | "-" ) UnaryExpr | PostfixExpr .
PostfixExpr = Primary { "." name | "[" Expr "]" } .
Primary     = decimal | unsigned | text | template | "true" | "false" | "null" | "unit" | name
            | Invocation | Construct | RecordExpr | DictExpr | ListExpr | TupleExpr | CaseExpr
            | "(" Expr ")" .
Invocation  = name [ "." name ] "(" [ Argument { "," Argument } ] ")" .
Argument    = name ":" [ Expr ] | Lambda | TypeRef | Expr .
Lambda      = ( name | "(" name "," name ")" ) "->" Expr .
Construct   = constructor [ "(" ( Expr | Field { "," Field } ) ")" ] .
RecordExpr  = "{" [ RecordItem { "," RecordItem } ] "}" .
RecordItem  = ".." Expr | Field .
DictExpr    = "{" ( Entry { "," Entry } | Comprehension "->" Entry ) "}" .
Entry       = "(" Expr ")" ":" Expr .
ListExpr    = "[" [ ListItem { "," ListItem } | Comprehension "->" Expr ] "]" .
ListItem    = [ ".." ] Expr .
TupleExpr   = "#(" Expr { "," Expr } ")" .

Comprehension = ForClause { ForClause | IfClause | LetClause } .
ForClause     = "for" [ ( name | "_" ) "," ] Pattern "in" Expr .
IfClause      = "if" Expr .
LetClause     = "let" Pattern "=" Expr .

CaseExpr = "case" Expr { "," Expr } "{" Arm { ";" Arm } "}" .
Arm      = Pattern { "," Pattern } [ "if" Expr ] "->" Expr .

Pattern      = PatternAs { "|" PatternAs } .
PatternAs    = PatternTerm [ "as" name ] .
PatternTerm  = "_" | name [ "&" Kind ] | LiteralPat | RangePat | template | constructor
             | constructor "(" ( Pattern | FieldPats ) ")" | "{" [ FieldPats ] "}"
             | "#(" Pattern { "," Pattern } ")" | ListPat | "(" Pattern ")" .
LiteralPat   = Signed | text | "true" | "false" | "null" | "unit" .
RangePat     = Signed ".." [ Signed ] | ".." Signed .
FieldPats    = FieldPat { "," FieldPat } [ "," ".." ] .
FieldPat     = name ":" [ Pattern ] .
ListPat      = "[" [ Pattern { "," Pattern } [ "," ".." [ name ] ] ] "]" .

Args     = "(" [ Expr ] ")" .
Needs    = "needs" ":" name { "," name } .
Within   = "within" ":" Duration .
Duration = duration | "(" Expr ")" .
Quantity = positive | "(" Expr ")" .

Codes     = Code { "|" Code } .
Code      = constructor | status [ ".." status ] | name "." constructor .
ErrorDecl = constructor ":" Codes .

Retry = "retry" Codes "max" ":" positive "wait" ":" duration "factor" ":" factor
        "cap" ":" duration "jitter" ":" ( "none" | "full" ) .
Rate  = "rate" Codes "max" ":" positive "wait" ":" duration .

Outcomes = i2 Success { i2 Success } { i2 Failure } .
Success  = "Ok" [ "(" Pattern ")" ] [ "if" Expr ] "->" Route .
Failure  = Codes "->" Route .

Case   = "case" Expr { "," Expr } { i2 Check } i2 Clause { i2 Clause } .
Clause = Pattern { "," Pattern } [ "if" Expr ] "->" Route .

Wait = "wait" ( "for" ":" Duration | "until" ":" Expr ) "->" Route { i2 Check } .

Task = "task" ( "req" | "sync" | "token" | "worker" ) name Args [ Needs ] Within
       [ "beat" ":" Duration ] { i2 Check } { i2 Retry } [ i2 Rate ] { i2 Expect } Outcomes .

Http   = "http" Method name "(" Expr [ "," "body" ":" Expr ] [ "," "headers" ":" Expr ]
         [ "," "query" ":" Expr ] ")" [ Needs ] Within
         { i2 Check } { i2 Retry } [ i2 Rate ] { i2 Expect } Outcomes .
Method = "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE" .

Parallel = "parallel" { i2 Check } i2 Branch i2 Branch { i2 Branch } { i2 Retry } Outcomes .
Branch   = name ":" name Args .

Map    = "map" ( "lanes" | "runs" ) "max" ":" positive "at_once" ":" Quantity
         [ "lost" ":" Quantity ] [ "lost_percent" ":" Quantity ] { i2 Check }
         Source [ i2 Batch ] i2 Each [ i2 Write ] { i2 Retry } Outcomes .
Source = i2 "from" Expr | i2 "read" name Args [ Needs ] Within [ i2 Rows ] .
Rows   = "rows" ( "object" | "listing" | "athena" | "inventory" ) Format .
Format = "json" "(" TypeRef "," "at" ":" text ")" | "jsonl" "(" TypeRef ")"
       | "parquet" "(" TypeRef ")"
       | "csv" "(" TypeRef "," "header" ":" ( "first" | "[" text { "," text } "]" ) ","
         "delimiter" ":" ( "comma" | "pipe" | "semicolon" | "space" | "tab" ) ")" .
Batch  = "batch" Quantity "bytes" ":" Quantity .
Each   = "each" name "(" Expr ")" .
Write  = "write" name Args [ Needs ] Within [ ( "json" | "jsonl" ) ":"
         ( "full" | "compact" | "flat" ) ] .

Reduce = "reduce" Expr "max" ":" positive { i2 Check } Source i2 Each { i2 Retry } Outcomes .

Loop = "loop" name "(" Expr ")" "until" ":" Expr "max" ":" positive { i2 Check } { i2 Retry }
       Outcomes .

Call = "call" ( "sync" | "start" ) name Args [ Needs ] Within
       { i2 Check } { i2 Retry } [ i2 Rate ] { i2 Expect } Outcomes .

Ask = "ask" name "(" Expr ")" [ Needs ] Within { i2 Check } { i2 Expect } Outcomes .

Event = "event" name Args [ Needs ] Within { i2 Check } { i2 Expect } Outcomes .

Observe = "observe" ( "time" | "uuid" | "random" ) { i2 Check } Outcomes .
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
| `0c` | A constructor with a payload | The constructor's name as a `string`, then the payload |
| `0d` | A constructor without one | The constructor's name as a `string` |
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
| Unification `&`, disjunction `\|` | The same, in types | Commutative, associative and idempotent |
| A value unified with a type | [`e&#T`](#claims) | CUE gives bottom if it does not fit. Flow proves that it does. |
| Defaults `*` | The same pairs and rewrite rules | They act on incoming data only. [Defaults](#defaults) |
| `null`, `bool`, `int`, `float`, `string`, `bytes` | The same names | `int` is 64 bits and `float` is binary64. CUE keeps arbitrary precision, whose cost has no bound. |
| `number` | Excluded | Write `int\|float`. Arithmetic needs one kind. |
| `int8` … `uint32`, `rune` | The same | `int64` is the whole of `int`. Wider and unsigned 64-bit types do not fit it. |
| Bounds `>=0&<=10`, `!="x"` | The same | |
| `=~"re"`, `!~"re"` | The same | They match the whole text. CUE matches anywhere in it. |
| `len(x)`, `strings.MaxRunes`, `list.MaxItems` | `len<=10` | One spelling for every length. Text counts bytes. |
| Structs `{a:T}` | Records | |
| A field with a concrete value, `limit: 10` | A [constant](#constants), `limit_count:10` | Its type is inferred, and it may stand in a bound |
| Definitions `#Name` | `#name` | Names are in lower case. Capitals are constructors. |
| Closed structs, `close` | Every record is closed | CUE closes definitions. In Flow every type is treated as one. |
| Open structs, `...` | `{a:T,...}` | A constraint and never the type of a value |
| `...T` for the remaining fields | Excluded | CUE's own document marks it as not implemented. Use a dictionary. |
| Optional field `a?:T` | The same | Read as `option(T)` |
| Required field `a!:T` | The same spelling | In CUE a plain field in another operand satisfies it. In Flow only data does, because a Flow type is never the data itself. |
| Pattern constraint `{[P]:T}` | A dictionary, or a constraint met with a record | One pattern for each type. With several, the type of an entry would depend on its key. |
| Embedding, `#Base...` | `{#base...,b:T}` | Of a record, in a type. In a value, `{..base,b:e}`. An embedding without `...` is excluded, because a closed one allows no more fields. |
| Lists `[...T]` | The same | The length needs a bound |
| `[A,B]` | A tuple, `#(A,B)` | A tuple and a list are different kinds |
| `[A,...T]` | Excluded as a type | Put a tuple and a list in a record. As a pattern, `[a,..rest]`. |
| References to fields | A sibling or a constant in a bound | A reference that computes, such as `a: b+1`, belongs in an expression, which can be proved total |
| The same field given twice | `E_DUPLICATE` in one file | The host's and the source's declaration of one name do unify |
| Comprehensions `for`, `if`, `let` | [Comprehensions](#comprehensions), for lists and dictionaries | Bounded by their sources. Excluded in types, which must expand to a fixed tree, and for records, whose fields are fixed. The `else` clause is a `case` in the body. |
| Two identifiers in `for` | The same | The index of a list or the key of a dictionary |
| Dynamic fields `(k): v` | The same, in a dictionary | Excluded for records, because the set of fields would depend on data. Keys must be [distinct by construction](#comprehensions), where CUE unifies the values of a repeated one. |
| Interpolation `"\(x)"` | [The same](#interpolation) | Floats and bytes must say how they are spelled. Multiline and raw texts are excluded as second spellings. |
| `let` clauses | `let x=e;…` | |
| Aliases `~(X)`, `self` | Excluded | A declared name does the same |
| Hidden fields `_a`, `_#A` | Excluded | Nothing is hidden from the reader |
| `and`, `or` | `all`, `any`, or `&` and `\|` in a type | |
| `matchN`, `matchIf`, function validators | Excluded | Conditions between fields are [assertions](#assertions) or a custom type |
| `div`, `mod`, `quo`, `rem` and the packages of functions | [Built-in functions](#built-in-functions) | The catalog is closed, and `div_floor` and the others name the rounding |
| `error(...)` with a message | `fail` in a state | An expression cannot fail |
| Attributes `@go(...)` | `@"wire"` only | An annotation that a tool may read and the language ignores can hide meaning |
| Reference and structural cycles | `E_CYCLE` | CUE allows some. Every Flow type is finite. |
| Packages and imports | [Modules](#modules) | A module is one file, so that an import is one digest. Everything in it can be used. |
| Module versions and minimal version selection | Excluded | A digest names one content. A version that a tool selects would let the program change without its bytes changing. |
| Registries | Excluded | The host supplies the bytes. The compiler has no network. |
| `cue fmt`, `cue vet`, `cue export` | `flow fmt`, `flow check`, `flow show` | |
| Number forms `1_000`, `10Ki`, `0x1F` | Excluded | Each number has one spelling |
| Incomplete values | Excluded | Every expression has a value |
| Optional commas and free layout | Excluded | There is [one form](#canonical-form) |

## Appendix H: Tiger Style

[Tiger Style](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md) is how TigerBeetle is written. This table goes through it. A **rule** stops compilation. An **engine** entry binds whoever builds the runtime. **No** marks what has no meaning for a workflow or cannot be decided by a compiler, with the reason.

### Safety

| Principle | Kind | In Flow |
| --- | --- | --- |
| Simple, explicit control flow | Rule | A graph is acyclic and every edge points down the page. `E_CYCLE`, `E_FORMAT`. |
| No recursion | Rule | Graphs form a tree, types are finite, functions unfold and calls between flows have no cycle. `E_OWNER`, `E_CYCLE`. |
| Few abstractions | Rule | The states and built-ins are a closed list. A function is an abbreviation and not a value. `E_SYNTAX`, `E_UNKNOWN`. |
| A limit on everything | Rule and engine | Written bounds on types, collections, loops, retries, time and budget. `E_UNBOUNDED`, `E_LIMIT`, `E_WORK`, `E_TIMEOUT`. Bounded queues in the engine. |
| A loop that cannot end is asserted | No | No loop without an end can be written |
| Explicitly sized types | Rule | `int` is 64 bits everywhere, with sized names for less |
| Assert arguments, results and invariants | Rule | `requires`, `ensures`, `assert`. `E_ASSERT`. |
| At least two assertions for each function | Rule | The function is a graph. `E_DENSITY`. |
| Pair assertions | Rule and engine | A caller and a graph both hold to `requires`. A bound in a type is tested again by an assertion. Every assertion is proved and then tested. The engine checks data before writing and after reading. |
| A true assertion as documentation | Rule | Allowed if it could be false for some value of its kinds. `E_VACUOUS`. |
| Split compound assertions | Rule | `E_SPLIT` |
| Assert an implication | Rule | `!a\|\|b` |
| Assert relations of constants | Rule | An assertion may read constants, and it is proved before anything runs |
| Assert the positive and the negative space | Rule | A `never` in every graph. `E_DENSITY`. |
| Test exhaustively, valid and invalid | Engine | [Simulation](#simulation). For the program itself a proof covers every input. |
| Crash on a broken assertion | Engine | The hard fault `AssertFailed` |
| All memory reserved at the start | Engine | [Engine requirements](#engine-requirements) 3 and 4. The sizes come from the proof. |
| Smallest scope, fewest variables | Rule | A graph sees its input only, a slot is written once and dropped where it is no longer live, and nothing is unused. `E_SCOPE`, `E_SETS`, `E_UNUSED`. |
| 70 lines for a function | Rule | 70 lines for a graph. `E_SIZE`. |
| Control flow in the parent, pure leaves | Rule | States choose and expressions compute. An expression cannot have an effect. |
| Every warning, at the strictest setting | Rule | There are only errors |
| Do not act directly on outside events | Engine | Engine requirement 8 |
| Split compound conditions | Rule | `E_SPLIT`. A `case` takes several subjects instead, and every combination is covered. |
| Every `if` considers its `else` | Rule | There is no `if`. Every `case` is exhaustive without an `else`. `E_CASE`, `E_WILDCARD`, `E_DEAD`. |
| State invariants positively | Rule | `!` on a comparison is not canonical. `E_FORMAT`. |
| Handle every error | Rule | Every code by name. `E_UNHANDLED`. |
| Always say why | No | A compiler cannot tell a reason from filler, and required filler hides real reasons. Comments are there for it, and a person reads them. |
| Pass options explicitly | Rule | Nothing is assumed for what is not written, and what must exist is required. `E_SYNTAX`, `E_GRANT`. |
| No technical debt | Rule | `E_DEBT`, `E_UNUSED`, `E_REDUNDANT`, `E_DEAD`. No warnings to postpone. |

### Performance

| Principle | Kind | In Flow |
| --- | --- | --- |
| Sketch the cost of network, disk, memory and CPU first | Rule | The checker computes the worst case of sends, history, memory and work, and the contract limits each. `E_WORK`. |
| Slowest resource first | Engine | The order in which to optimize. It is advice and nothing can test it. |
| Control plane and data plane apart | Engine | Engine requirements 1, 2 and 8 |
| Batch | Engine | Engine requirement 8. `batch` in a `map`. |
| Predictable work for the CPU | Engine | Engine requirements 1, 6 and 7 |
| Do not depend on the compiler's optimizer, extract hot loops | No | These concern the engine's own source code |

### Developer experience

| Principle | Kind | In Flow |
| --- | --- | --- |
| The right nouns and verbs | No | Taste cannot be decided. A reviewer judges names. |
| `snake_case` | Rule | The only spelling a name can have. `E_SYNTAX`. |
| No abbreviations | Rule, in part | No one-letter names. `E_NAME`. A compiler does not know which words are short forms. |
| Units and qualifiers last | Rule | `E_UNIT` |
| Related names of equal length, prefixes for helpers, callbacks last | No | There are no helpers or callbacks, and alignment does not change a canonical line |
| Important things first | Rule | The root graph first, the start state first. `E_FORMAT`. |
| One meaning for a name | Rule | `E_SHADOW`, `E_DUPLICATE` |
| Named arguments | Rule | Every argument whose place does not explain it has a mandatory label. `E_LABEL`. |
| Descriptive commit messages | No | History of the repository and not of the program |
| Comments are sentences | Rule | `E_FORMAT` |
| No duplicates or aliases of a variable | Rule, in part | A slot is written once and cannot go out of date |
| Pass large values by reference, build in place | Engine | The engine's own source code |
| Check close to use | Rule | The facts of a guard hold only on its own edge, and grants are checked again at dispatch |
| Simple result types | Rule, in part | No `null` in place of an absent value. `#option` and `#result` must be taken apart. |
| Run to completion, so that preconditions still hold | Rule and engine | Slots never change, so what held on entry holds after any suspension |
| Buffer bleeds | Engine | Engine requirement 11. In the language, every encoding has [one form](#appendix-f-canonical-encoding). |
| Index, count and size are different | Rule | `E_UNIT`, `E_INDEX` |
| Show how a division rounds | Rule | `/` does not apply to integers. `E_TYPE`. |
| Use the formatter | Rule | `E_FORMAT` |
| Four spaces of indentation | No | Flow has two levels, of two and four spaces |
| 100 columns | Rule | `E_SIZE`, for every line but one that holds a constant, a pattern or a digest |
| Braces on `if` | No | There is no block syntax to forget |
| No dependencies | Rule | No plug-ins or host functions. An import is bytes that the host has accepted by digest. `E_IMPORT`. |
| One small toolbox | Rule | One command, `flow` |

## Appendix I: Ideas from Rattle, Blood and Lean

Flow takes the following from three languages that make a compiler the judge of code it did not write. The descriptions are of their public documents as read on 2027-01-01.

| Source | There | In Flow |
| --- | --- | --- |
| [Rattle](https://github.com/anthropics/rattle) | Functions carry `requires` and `ensures`, and a build fails while a proof is missing | [`requires` and `ensures`](#assertions) on every graph |
| Rattle | Its [threat model](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md) asks people to review the contracts, and its instructions for agents forbid weakening one to get a pass | The host owns the contract, and `E_NARROW` and `E_RATCHET` refuse the weakening. See [Conditions on the program](#conditions-on-the-program). |
| Rattle | Proof generation is not trusted, because a checker checks its output. The front end that produces the goals is trusted, and the document says so. | The [kernel](#certificates), and the same admission about the goal generator |
| Rattle | Programs can be built without proofs, with no guarantee | No such build |
| Rattle | A contract can say less than it seems to | `E_VACUOUS` catches one form of it. Review remains for the rest. |
| [Blood](https://github.com/anomalyco/blood) | A function lists the services it `needs` and the errors it `fails` with, and an error that is not named does not compile | `needs` on operations and `fails` on graphs, both exact. Every error has a clause, or `E_UNHANDLED`. |
| Blood | Its compiler's own verifier has no `assume` operation and no flag to go without proof | The same rule, in [Strictness](#strictness) |
| Blood | Types restricted by `where` | Bounds in [types](#types), which are proved and not tested on assignment |
| Blood | A checker prints findings as JSON for tools | [Diagnostics](#diagnostics), in one format only |
| Blood | Tests run under a seed that replays a failure | [Simulation](#simulation) |
| [Lean](https://lean-lang.org/doc/reference/latest/ValidatingProofs/) | A small kernel checks terms that large tactics produce | The kernel checks certificates that Z3 leads to |
| Lean | `sorry` stands for a missing proof, and a command lists the axioms a theorem rests on | Nothing stands for a missing proof, and an author cannot state an axiom |
| Lean | For a proof that may mean to deceive, the statement is written separately in a trusted place and compared | The contract is that statement. A program is always treated as if it might deceive. |

Flow's proofs are smaller than those of Rattle or Lean. It has no proof language, and the author writes no proofs. It proves what its [conditions](#verification-conditions) list, in linear arithmetic and regular languages. That the method itself is sound is [proved on paper](flowlang-formal.md#soundness-of-admission) and not in Lean, and [what a mechanization needs](flowlang-formal.md#mechanization) is written down. In return the answer is always found or refused without help.

## Appendix J: Moving to Flow

### From the spelled-out form

The older spelled-out form writes what the compiler can derive, and a word for what is absent. These two programs do the same work, first in edition 1.5 and then in this one. Both choose between a small and a large amount, have a support lead answer for the large one through a callback, call the payment service with retries and a rate limit, and page someone if it does not confirm.

```text
wf v=1 name=refund to=172800s max_bytes=65536 root=main
graph main input=refund result=outcome start=route
node route kind=choice uses=[in.cents] sets=[]
  when cond=(in.cents<=5000) set=[] next=small
  else set=[] next=approve
node small kind=pass uses=[] sets=[approved]
  pass set=[approved=true] next=gate
node approve kind=task uses=[in] sets=[approved]
  invoke mode=token act=support_lead caps=[approve] to=86400s hb=none idem=none token=ctx.task.token args=in
  retry none
  ok set=[approved=res.approved] next=gate
  err on=[*] class=approval next=stop
node gate kind=choice uses=[approved] sets=[]
  when cond=(v.approved) set=[] next=pay
  else set=[] succeed="declined"
node pay kind=http uses=[in] sets=[]
  http m=POST target=payments path="/refunds" caps=[refund] secret=payments_key to=20s hb=none idem=logical hdr={} qry={} body=in
  retry on=[502..504,Socket,Timeout] max=3 int=2s bo=2 cap=10s jit=full
  ratelimit on=[429] wait=5s max_waits=3
  ok set=[] succeed="refunded"
  err on=[*] class=payments next=lost
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
node lost kind=report_fail uses=[in.order] sets=[]
  report target=oncall caps=[page] to=10s value={code=err.code,order=in.order}
```

```vl
vl 2.0 refund within:2d bytes:65536 on:manual
Calling:DataLimit|Socket|TaskFailed|Timeout
graph main(#refund) -> #outcome fails:Calling|PaymentLost|Unexpected
  requires in.cents>=1
  ensures out=="declined"||out=="refunded"
  route: case in.cents
    ..5000 -> pay
    5001.. -> approve
  approve: task token support_lead(in) needs:approve within:1d
    never in.cents<=5000
    expect res.order==in.order
    Ok({approved:true,..}) -> pay
    Ok({approved:false,..}) -> end "declined"
    Calling|Unexpected -> raise
  pay: http POST payments("/refunds",body:in) needs:refund within:20s
    retry 502..504|Socket|Timeout max:3 wait:2s factor:2 cap:10s jitter:full
    rate 429 max:3 wait:5s
    Ok -> end "refunded"
    300..599|Calling -> lost(code:err.code)
  lost: task req page({code:,order:in.order}) needs:page within:10s
    Ok -> fail PaymentLost "The payment service did not confirm the refund."
    Calling -> fail PaymentLost "The refund was not confirmed, and nobody was told."
```

| | Spelled out | This edition |
| --- | ---: | ---: |
| Lines | 25 | 22 |
| Bytes | 1,233 | 992 |
| Longest line | 129 | 84 |
| States | 7 | 4 |
| Assertions | 0 | 4 |
| Clauses that catch every error | 2 | 0 |

The first version also leaves open what the second must decide. Its handlers catch `[*]`, so the program does not say that a refused answer and a lost payment are different. Its `else` takes whatever the first condition did not. In the second version each error has a clause, each amount has a range, and the signature says what can come out.

| Edition 1.5 | This edition |
| --- | --- |
| `wf v=1 name=N to=5s max_bytes=B root=G` | `vl 2.0 N within:5s bytes:B on:manual` |
| `graph G input=A result=B start=S` | `graph G(#a) -> #b fails:…`, with `S` first |
| `node N kind=K uses=[…] sets=[…]` | `N: K …`. Reads, writes and slot types are [derived](#derived-facts). |
| `v.total_cents`, `c.limit_cents` | `total_cents`, `limit_cents` |
| `pass set=[x_count=1] next=N` | `-> N(x_count:1)` |
| `when cond=(…)`, `else` | The clauses of a [`case`](#case), one for each possibility |
| `invoke mode=req act=A caps=[c] to=5s hb=none idem=logical token=none args=E` | `task req A(E) needs:c within:5s` |
| `retry on=[…] max=2 int=1s bo=2 cap=4s jit=full` | `retry … max:2 wait:1s factor:2 cap:4s jitter:full` |
| `ratelimit on=[429] wait=5s max_waits=2` | `rate 429 max:2 wait:5s` |
| `ok set=[…] next=N`, `err on=[*] class=C next=N` | `Ok -> N(…)`, and a clause that names each error |
| `report_fail` | A `task` whose clauses all `fail` |
| `selector`, `batcher input`, `processor` | One `each` line with one expression |
| `exhausted=return` | `LoopLimit -> end carry` |
| `ifelse`, `match_option`, `match_result`, `tag`, `payload` | `case` |
| `xs.map(x,e)`, `xs.filter(x,p)` | `[for x in xs if p -> e]` |
| `a/b` on integers | `div_exact`, `div_floor` or `div_ceil` |
| An arithmetic fault at run time raises `QueryEval` | The checker proves that it cannot happen |
| No assertions | At least the [density](#assertions) of this edition |

### From YAML

Flow replaces YAML. YAML takes no new features and is retired when an engine runs Flow. Until then YAML is what runs, as [Flowlang status](flowlang-status.md) records. The YAML constructs are defined in the [runtime contract](../velvet-ballistics-MASTER.md).

| YAML | Flow |
| --- | --- |
| `version`, `name` | `vl 2.0` and the name after it |
| `when: manual`, `schedule`, `event`, `webhook` | `on:` |
| `inputs` | The root graph's input type |
| `vars` | Constants |
| `secrets` | A credential in the contract. A program cannot hold a secret. |
| `result` | The root graph's result type and its `end` |
| `examples` | None. A program holds no fixtures. Tests belong to the host. |
| `set`, `save` | The slots of a [route](#routes) |
| `do`, `run` | [`task`](#task), [`http`](#http) or [`call`](#call) |
| `choose` | [`case`](#case) |
| `for_each` | [`map lanes`](#map). `at_once` keeps its name. |
| `together` | [`parallel`](#parallel) |
| `collect` | A `map` or `reduce` with a `read` line, which reads the pages, or a [`loop`](#loop) that carries a cursor |
| `reduce` | [`reduce`](#reduce), or `fold` when a step has no effect |
| `repeat` | [`loop`](#loop) |
| `wait` | [`wait`](#wait), or [`event`](#event) |
| `ask` | [`ask`](#ask) |
| `finish` | `end`, or `fail` |
| `try_again` | [Retriers](#retry) |
| `on_error` | The error clauses of an operation. In YAML the handler is a step that also runs after a success if the order of steps reaches it. In Flow only an error leads to it. |
| `then`, and the order of steps | The name on a route. Order decides nothing. |
| `if` on a step | A `case` before it |
| `$input.x`, `$vars.x` | `in.x`, `x` |
| `$step_id.x` | A slot, `x`, written by that step |
| `$loop_name.x` | `item`, `index` or `carry` |
| `$error.x` | `err.code` and `err.cause`. YAML reserves the name and does not implement it. |
| `$attempt.x`, `$total.x` | `ctx.step.retry_count`, `carry` |
| `and`, `or`, `not` | `&&`, `\|\|`, `!` |
| `length`, `empty`, `append`, `append_if` | `len`, the pattern `[]`, `[..xs,e]`, a `case` |
| `contains`, `starts_with`, `ends_with`, `merge`, `sum`, `unique` | The same names |
| `has`, `exists`, `count` | `get(d,k)!=None`, `any`, and `len` or `count` |

To move a workflow:

1. The host writes the contract: types, grants, limits and conditions. YAML files have most of this nowhere, so it is new work and a person must approve it.
2. Write the program from the table and bring it through the compiler.
3. Run both on the same recorded inputs, with services that are simulated, and compare the results.
4. Point the alias at the new deployment. Runs that have started in YAML end in YAML.

No tool converts a file unseen. A YAML file does not say what its types, limits and errors are, and a converter that guessed would invent them.

## Appendix K: Instructions for an agent

This is the whole procedure for an automated author. It adds no rule.

1. Read the host contract. You cannot change it, and another contract does not help, because the engine uses its own.
2. Write one `.vl` file. Begin each graph with its errors, `requires` and `ensures`. State what must be true before you write the states that make it true.
3. Run `flow fmt FILE` and replace the file with the output.
4. Run `flow check FILE --contract CONTRACT`. On exit code 1, take the first finding. Go to its `line`, make the fact in `need` true and use the kind of edit in `fix`. Then return to step 3.
5. If `fix` is `add_clause`, decide what the case in `need` means. Do not send it to the nearest route that compiles.
6. If a finding says `ask_host`, or a `need` cannot be made true, stop. Report the finding and the reason. Never remove an assertion, widen a type, handle an error in order to ignore it or split a program to hide a cost. The compiler refuses most of these, and a person sees the rest.
7. Run `flow build FILE --contract CONTRACT --out ARTIFACT`. The work is done when it exits with 0, and not before. Exit code 4 means that nothing was decided. Run it again, and report it if it stays.
8. Report the result to the person who approves it: what the program does, each `expect`, each error clause that does not `raise` or `fail`, and the output of `flow show`. Those are the places where the proof ends and the outside world begins.

## Appendix L: Gleam parity

[Gleam](https://tour.gleam.run/) is the model for choosing. This table goes through its language tour. **Stricter** marks where Flow refuses what Gleam accepts, and **excluded** what Flow leaves out, with the reason.

| Gleam | Flow | Notes |
| --- | --- | --- |
| Custom types and constructors | [The same](#custom-types), `Circle(#radius)\|Square(#radius)` | A join in the lattice, so a contract can narrow one by removing constructors |
| Records with labelled fields, accessors | Records, and constructors with fields | **Stricter.** A constructor's fields can be read only after a pattern has opened it, also if every variant has the field. |
| Record update `Teacher(..t, room: 6)` | `{..t,room_number:6}` | |
| Generic custom types | [Type parameters](#type-declarations) | Applied in full before checking |
| Recursive custom types | Excluded | Values would have no greatest size. A tree is a list of nodes with indexes. |
| Opaque types | Excluded | They keep an invariant by hiding how a value is made. In Flow the invariant is in the type, where the compiler proves it and a reader sees it. |
| `Result(value, error)`, no exceptions | `#result(T,E)`, and the [outcome](#outcomes) of every operation | **Stricter.** An outcome cannot be ignored, where Gleam gives a warning. |
| `Nil`, no null | `unit`, `#option` | `null` exists only as data from outside |
| `case` with exhaustive patterns | [`case`](#matching) | The same algorithm, for states, outcomes and errors as well as values |
| Unreachable clauses | `E_REDUNDANT` | **Stricter.** An error, where Gleam warns |
| Missing patterns in the message | `need` in the [finding](#diagnostics) | |
| `_` and a variable as the last clause | For text only | **Stricter.** `E_WILDCARD` over a closed type. A new constructor then stops the build. |
| Literal, constructor, tuple, record and list patterns | The same | |
| Ranges of integers | `1..9`, `10..` | Gleam has none. They make an `int` a closed type. |
| String prefix patterns `"a" <> rest` | `"a\(rest)"` | Also a suffix |
| Several subjects | The same | |
| Alternatives `\|` | The same | Also nested, which Gleam does not allow |
| `as` in patterns | The same | |
| Guards with `if` | The same | Any total expression. A guarded clause covers nothing, as in Gleam, and a guard that cannot be true is `E_DEAD`. |
| Spread of fields `..` in a pattern | The same | Must be written if fields are left out |
| `let` with a pattern | The same | The pattern must be irrefutable |
| Type inference, static types | [Typing](#typing) | Declarations are always annotated |
| Immutability | The same | |
| Functions | [`fn`](#functions) | Annotated, without recursion, with assertions |
| Labelled arguments | The same | **Stricter.** A label is mandatory where it is declared. |
| Label shorthand `name:` | The same | **Stricter.** It is the only spelling. |
| Pipelines `\|>` | The same | **Stricter.** [Canonical form](#canonical-form) says when a call is piped. |
| Anonymous functions | `x -> e`, as the argument of a built-in | |
| Functions as values, captures `f(_, 1)` | Excluded | A function value would hide which code runs and what it costs |
| Generic functions | Excluded | Write the function for the type it is used with. The built-ins are generic. |
| Recursion and tail calls | Excluded | `fold`, comprehensions and [`loop`](#loop), which have a greatest number of rounds |
| `use` | Excluded | It passes the rest of a block as a function value. Nested results are taken apart with `case`. |
| Modules, imports | [Modules](#modules) | By digest. Names are always qualified, so a reader sees where each comes from. |
| `pub` | Excluded | Everything in a module can be used |
| Type aliases | `#name:T` | |
| Blocks `{ }` | `let x=e;…` | |
| Separate operators for `Int` and `Float` | One operator for two operands of one kind | No conversion is implicit |
| Dividing by zero gives 0 | `E_DIV_ZERO` | **Stricter.** The checker proves that it cannot happen. |
| Integers of any size | 64 bits, with overflow proved absent | A value of any size has no greatest cost |
| `todo`, `panic`, `let assert`, `assert` in programs | Excluded | Nothing may stop a program halfway. `assert` in Flow is proved before the run. |
| `@external` | Excluded | Nothing could be proved about foreign code. Services are [effects](#effects). |
| `@deprecated` | Excluded | There are no warnings |
| Bit arrays | Excluded | `bytes` with `hex`, `encode64` and `hash`. Binary formats belong in an adapter. |
| Documentation comments | [Comments](#comments) | |
| `gleam format` | `flow fmt` | **Stricter.** Text in any other form does not compile. |

Gleam decides coverage for values. Flow uses the same decision for control. The outcome of a service, the answer of a person, the errors of a child graph and the last round of a loop are all matched like a constructor, so a workflow has no path that its author did not name.
